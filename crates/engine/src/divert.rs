//! A WinDivert handle for other crates: receive, wait with a signal, send.
//! Every handle loads the DLL through the hash-verifying `Api::load`.
use crate::windivert::{os_error, Address, Api, Device, ReceiveOperation};
use std::{
    ffi::CString,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::Path,
};
use windows_sys::Win32::{
    Foundation::{HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects, WaitForSingleObject},
};

const OUTBOUND: u32 = 1 << 17;
const LOOPBACK: u32 = 1 << 18;
const IPV6: u32 = 1 << 20;
type CompileFilter =
    unsafe extern "system" fn(*const i8, i32, *mut i8, u32, *mut *const i8, *mut u32) -> i32;

/// An open network-layer handle with the engine's queue limits. Only `Drop`
/// closes it, so `send` and `shutdown` never race the close.
pub struct Divert {
    device: Device,
}

impl Divert {
    pub fn open(directory: &Path, filter: &str) -> Result<Self, String> {
        let filter = CString::new(filter).map_err(|_| "The WinDivert filter is invalid.")?;
        let device = Device::open(Api::load(directory)?, &filter)?;
        Ok(Self { device })
    }

    pub fn receiver(&self) -> Result<Receiver<'_>, String> {
        let operation = ReceiveOperation::new(&self.device).map_err(|error| {
            format!("The packet receive event could not be created (Windows {error}).")
        })?;
        Ok(Receiver { operation })
    }

    /// Fills the checksums with the DLL helper, then injects the packet along `route`.
    pub fn send(&self, packet: &mut [u8], route: &Route) -> bool {
        let mut address = route.0;
        self.device.send(packet, &mut address, false)
    }

    /// Stops queuing new packets; packets already queued can still be received.
    pub fn shutdown(&self) {
        self.device.shutdown();
    }
}

/// One reusable receive request whose buffer stays in place while the driver fills it.
pub struct Receiver<'a> {
    operation: Box<ReceiveOperation<'a>>,
}

impl Receiver<'_> {
    /// Starts the next receive; the previous packet is no longer valid.
    pub fn begin(&mut self) -> Result<(), u32> {
        self.operation.begin()
    }

    /// Waits for the started receive, the signal or the timeout. A receive that
    /// `begin` completed synchronously never waits. When both are ready, the
    /// signal wins and the packet stays ready for the next call.
    pub fn wait(&mut self, signal: &Signal, timeout_ms: u32) -> Result<Wake, u32> {
        let pending = self.operation.pending();
        let event = pending.then(|| self.operation.event());
        match wake(signal.handle(), event, timeout_ms)? {
            Wake::Packet => {
                // The receive buffers are not read until `complete` confirms the request.
                if pending {
                    self.operation.complete()?;
                }
                // The engine's receive loop reports a malformed completion with the same code.
                self.operation.received().map(|_| Wake::Packet).ok_or(1)
            }
            other => Ok(other),
        }
    }

    /// The received packet and its route; valid from `Wake::Packet` until the next `begin`.
    pub fn packet(&mut self) -> (&mut [u8], Route) {
        let (packet, address) = self
            .operation
            .received()
            .expect("packet() is valid only after Wake::Packet");
        (packet, Route(address))
    }
}

/// Picks the wake. `received` is the receive event of a pending request; `None`
/// means a completed packet is already in hand, so the signal is only polled.
/// A set signal wins either way: the wait consumes it and the packet stays ready.
fn wake(signal: HANDLE, received: Option<HANDLE>, timeout_ms: u32) -> Result<Wake, u32> {
    const SIGNALED: u32 = WAIT_OBJECT_0;
    const RECEIVED: u32 = WAIT_OBJECT_0 + 1;
    let Some(received) = received else {
        // SAFETY: a zero-timeout wait on an event handle reads no memory.
        return match unsafe { WaitForSingleObject(signal, 0) } {
            WAIT_OBJECT_0 => Ok(Wake::Signal),
            WAIT_TIMEOUT => Ok(Wake::Packet),
            _ => Err(os_error()),
        };
    };
    let handles = [signal, received];
    // SAFETY: the handle array outlives the call; the wait reads no other memory.
    match unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, timeout_ms) } {
        SIGNALED => Ok(Wake::Signal),
        RECEIVED => Ok(Wake::Packet),
        WAIT_TIMEOUT => Ok(Wake::Timeout),
        _ => Err(os_error()),
    }
}

/// Why `Receiver::wait` returned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wake {
    Packet,
    Signal,
    Timeout,
}

/// An auto-reset event: one `set` wakes one wait, and that wake clears it.
pub struct Signal(OwnedHandle);

impl Signal {
    pub fn new() -> Result<Self, String> {
        // SAFETY: null attributes and name create a private auto-reset event, initially unset.
        let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
        if event.is_null() {
            return Err(format!(
                "The signal event could not be created (Windows {}).",
                os_error()
            ));
        }
        // SAFETY: the new handle is valid and nothing else owns it.
        Ok(Self(unsafe { OwnedHandle::from_raw_handle(event) }))
    }

    pub fn set(&self) {
        // SAFETY: the event stays open while `self` is alive.
        unsafe {
            SetEvent(self.handle());
        }
    }

    pub(crate) fn handle(&self) -> HANDLE {
        self.0.as_raw_handle()
    }
}

/// A copy of the captured packet's WINDIVERT_ADDRESS.
#[derive(Clone, Copy)]
pub struct Route(Address);

impl Route {
    /// Interface index (`WINDIVERT_DATA_NETWORK.IfIdx`).
    pub fn interface(&self) -> u32 {
        u32::from_ne_bytes(self.0.data[..4].try_into().expect("interface index"))
    }

    pub fn ipv6(&self) -> bool {
        self.0.flags & IPV6 != 0
    }

    /// The same interface and subinterface, turned inbound.
    pub fn inbound(&self) -> Route {
        let mut address = self.0;
        address.flags &= !(OUTBOUND | LOOPBACK);
        Route(address)
    }
}

/// Checks a network-layer filter with `WinDivertHelperCompileFilter`; never opens the driver.
#[doc(hidden)]
pub fn compile_filter(directory: &Path, filter: &str) -> Result<(), String> {
    let filter = CString::new(filter).map_err(|_| "The WinDivert filter is invalid.")?;
    let api = Api::load(directory)?;
    // SAFETY: the hash-pinned 2.2 x64 DLL exports this helper with this signature.
    let compile = unsafe {
        api._library
            .get::<CompileFilter>(b"WinDivertHelperCompileFilter\0")
            .map_err(|_| "The WinDivert API version is not compatible.")?
    };
    let (mut error, mut position) = (std::ptr::null(), 0);
    // SAFETY: a null object buffer only validates the filter; both outputs are live locals.
    let valid = unsafe {
        compile(
            filter.as_ptr(),
            0,
            std::ptr::null_mut(),
            0,
            &mut error,
            &mut position,
        )
    };
    if valid == 0 {
        return Err(format!(
            "The WinDivert filter is invalid (position {position})."
        ));
    }
    Ok(())
}

/// Fills IP, TCP and UDP checksums with `WinDivertHelperCalcChecksums`; never opens the driver.
#[doc(hidden)]
pub fn helper_checksums(directory: &Path, packet: &mut [u8]) -> Result<(), String> {
    let api = Api::load(directory)?;
    // SAFETY: the buffer is valid for this synchronous call; the address is optional.
    let ok = unsafe {
        (api.checksums)(
            packet.as_mut_ptr().cast(),
            packet.len() as u32,
            std::ptr::null_mut(),
            0,
        )
    };
    if ok == 0 {
        return Err("The checksums could not be calculated.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        path::PathBuf,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::{
        Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT},
        System::Threading::WaitForSingleObject,
    };

    #[test]
    fn inbound_route_keeps_interface_and_clears_direction() {
        let mut address = Address {
            timestamp: 0,
            flags: (1 << 17) | (1 << 18) | (1 << 20),
            reserved: 0,
            data: [0; 64],
        };
        address.data[..8].copy_from_slice(&[7, 0, 0, 0, 3, 0, 0, 0]);
        let route = Route(address).inbound();
        assert_eq!(route.interface(), 7);
        assert!(route.ipv6());
        assert_eq!(route.0.flags & ((1 << 17) | (1 << 18)), 0);
        assert_eq!(&route.0.data[4..8], &[3, 0, 0, 0]);
    }

    #[test]
    fn signal_is_auto_reset() {
        let signal = Signal::new().unwrap();
        signal.set();
        assert_eq!(
            unsafe { WaitForSingleObject(signal.handle(), 0) },
            WAIT_OBJECT_0
        );
        assert_eq!(
            unsafe { WaitForSingleObject(signal.handle(), 0) },
            WAIT_TIMEOUT
        );
    }

    #[test]
    fn set_signal_wins_over_a_completed_pending_receive_once() {
        let signal = Signal::new().unwrap();
        // SAFETY: an unnamed manual-reset event, set like a completed receive.
        let event = unsafe { CreateEventW(std::ptr::null(), 1, 1, std::ptr::null()) };
        assert!(!event.is_null());
        // SAFETY: the new handle is valid and owned only here; it closes on drop.
        let event = unsafe { OwnedHandle::from_raw_handle(event) };
        let received = Some(event.as_raw_handle());
        signal.set();
        assert_eq!(wake(signal.handle(), received, 0), Ok(Wake::Signal));
        assert_eq!(
            unsafe { WaitForSingleObject(event.as_raw_handle(), 0) },
            WAIT_OBJECT_0
        );
        assert_eq!(wake(signal.handle(), received, 0), Ok(Wake::Packet));
    }

    #[test]
    fn synchronous_receive_polls_the_signal_without_waiting() {
        let signal = Signal::new().unwrap();
        let start = Instant::now();
        assert_eq!(wake(signal.handle(), None, 5_000), Ok(Wake::Packet));
        signal.set();
        assert_eq!(wake(signal.handle(), None, 5_000), Ok(Wake::Signal));
        assert_eq!(wake(signal.handle(), None, 5_000), Ok(Wake::Packet));
        assert!(start.elapsed() < Duration::from_secs(1), "waited");
    }

    #[test]
    #[ignore = "requires verified vendor/windivert files; never opens the driver"]
    fn compile_filter_reports_valid_and_invalid_filters() {
        let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../vendor/windivert")
            .canonicalize()
            .unwrap();
        assert!(compile_filter(&directory, crate::windivert::FILTER).is_ok());
        assert!(compile_filter(&directory, "outbound and udp and udp.DstPort == 53").is_ok());
        assert!(compile_filter(&directory, "udp.DstPort ==").is_err());
    }

    #[test]
    #[ignore = "requires verified vendor/windivert files; never opens the driver"]
    fn helper_checksums_restore_cleared_checksums() {
        let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../vendor/windivert")
            .canonicalize()
            .unwrap();
        for ipv6 in [false, true] {
            let valid = crate::packet::tests::fixture(ipv6);
            let tcp = if ipv6 { 40 } else { 20 };
            let mut packet = valid.clone();
            packet[tcp + 16..tcp + 18].fill(0);
            if !ipv6 {
                packet[10..12].fill(0);
            }
            helper_checksums(&directory, &mut packet).unwrap();
            assert_eq!(packet, valid);
        }
    }

    #[test]
    fn handle_can_move_to_another_thread_and_signal_can_be_shared() {
        fn sendable<T: Send>() {}
        fn shared<T: Send + Sync>() {}
        sendable::<Divert>();
        shared::<Signal>();
    }
}
