//! WinDivert 2.2 x64 ABI boundary. DLL and driver bytes are pinned before loading.
use crate::{probe::ProbeRules, EngineStatus};
use libloading::os::windows::Library;
use sha2::{Digest, Sha256};
use std::{
    ffi::{c_void, CStr, CString},
    fs::{File, OpenOptions},
    io::Read,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
        Arc, Mutex,
    },
    thread::{self, JoinHandle},
    time::Instant,
};
#[cfg(test)]
use taira_protocol::SplitAt;
use taira_protocol::{Phase, Profile};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_IO_PENDING, HANDLE, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::{
        Threading::{CreateEventW, ResetEvent, WaitForSingleObject, INFINITE},
        IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
    },
};
use zeroize::Zeroizing;

const DLL_HASH: &str = "c1e060ee19444a259b2162f8af0f3fe8c4428a1c6f694dce20de194ac8d7d9a2";
const SYS_HASH: &str = "8da085332782708d8767bcace5327a6ec7283c17cfb85e40b03cd2323a90ddc2";
// Only TLS ClientHello candidates. Bulk TLS application data never enters userspace.
pub const FILTER: &str = "outbound and !loopback and !impostor and !fragment and tcp and tcp.DstPort == 443 and tcp.PayloadLength > 5 and tcp.Payload[0] == 22 and tcp.Payload[5] == 1";
/// Fragment continuation bytes have no TLS marker. This mode necessarily sends
/// all outbound TCP/443 data through userspace; normal mode retains FILTER.
pub const REASSEMBLY_FILTER: &str = "outbound and !loopback and !impostor and !fragment and tcp and tcp.DstPort == 443 and (tcp.PayloadLength > 0 or tcp.Syn or tcp.Fin or tcp.Rst)";
const FILE_SHARE_READ: u32 = 0x0000_0001;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0000_0400;
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
type Handle = *mut c_void;
type Open = unsafe extern "system" fn(*const i8, i32, i16, u64) -> Handle;
type RecvEx = unsafe extern "system" fn(
    Handle,
    *mut c_void,
    u32,
    *mut u32,
    u64,
    *mut Address,
    *mut u32,
    *mut OVERLAPPED,
) -> i32;
type Send = unsafe extern "system" fn(Handle, *const c_void, u32, *mut u32, *const Address) -> i32;
type Shutdown = unsafe extern "system" fn(Handle, i32) -> i32;
type Close = unsafe extern "system" fn(Handle) -> i32;
type Checksums = unsafe extern "system" fn(*mut c_void, u32, *mut Address, u64) -> i32;
type SetParam = unsafe extern "system" fn(Handle, i32, u64) -> i32;

#[repr(C, align(8))]
#[derive(Clone, Copy)]
pub(crate) struct Address {
    pub(crate) timestamp: i64,
    pub(crate) flags: u32,
    pub(crate) reserved: u32,
    pub(crate) data: [u8; 64],
}
const _: () = assert!(std::mem::size_of::<Address>() == 80);

pub(crate) struct Api {
    pub(crate) _library: Library,
    // Keep file contents and names locked until after the DLL unloads.
    _verified_files: [File; 2],
    open: Open,
    recv_ex: RecvEx,
    send: Send,
    shutdown: Shutdown,
    close: Close,
    pub(crate) checksums: Checksums,
    set_param: SetParam,
}

pub fn verify_files(directory: &Path) -> Result<(), String> {
    lock_verified_files(directory).map(|_| ())
}

fn lock_verified_files(directory: &Path) -> Result<[File; 2], String> {
    let verify = |name: &str, expected: &str| -> Result<File, String> {
        // Validate the object actually opened, without following its final reparse point.
        // Disallow writes, renames, and deletion between hashing and DLL/driver loading.
        let mut file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(directory.join(name))
            .map_err(|_| format!("{name} was not found. Reinstall the service."))?;
        let meta = file
            .metadata()
            .map_err(|_| format!("{name} could not be read."))?;
        if !meta.is_file()
            || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
            || meta.len() > 10 * 1024 * 1024
        {
            return Err(format!("{name} is not a safe regular file."));
        }
        let mut hash = Sha256::new();
        let mut bytes = [0; 16 * 1024];
        loop {
            let len = file
                .read(&mut bytes)
                .map_err(|_| format!("{name} could not be read."))?;
            if len == 0 {
                break;
            }
            hash.update(&bytes[..len]);
        }
        let hash = format!("{:x}", hash.finalize());
        if hash != expected {
            return Err(format!(
                "{name} failed its integrity check. The engine was not started."
            ));
        }
        Ok(file)
    };
    Ok([
        verify("WinDivert.dll", DLL_HASH)?,
        verify("WinDivert64.sys", SYS_HASH)?,
    ])
}

impl Api {
    pub(crate) fn load(directory: &Path) -> Result<Self, String> {
        let verified_files = lock_verified_files(directory)?;
        // SAFETY: this exact x64 DLL is hash-pinned; only its own directory and System32
        // are searched for dependencies. Installation ACLs disallow user modification.
        unsafe {
            let library = Library::load_with_flags(directory.join("WinDivert.dll"), 0x100 | 0x800)
                .map_err(|_| "The verified WinDivert library could not be loaded.")?;
            macro_rules! symbol {
                ($name:literal, $ty:ty) => {
                    *library
                        .get::<$ty>(concat!($name, "\0").as_bytes())
                        .map_err(|_| "The WinDivert API version is not compatible.")?
                };
            }
            Ok(Self {
                open: symbol!("WinDivertOpen", Open),
                recv_ex: symbol!("WinDivertRecvEx", RecvEx),
                send: symbol!("WinDivertSend", Send),
                shutdown: symbol!("WinDivertShutdown", Shutdown),
                close: symbol!("WinDivertClose", Close),
                checksums: symbol!("WinDivertHelperCalcChecksums", Checksums),
                set_param: symbol!("WinDivertSetParam", SetParam),
                _library: library,
                _verified_files: verified_files,
            })
        }
    }
}

pub(crate) struct Device {
    api: Api,
    handle: usize,
    closed: Mutex<bool>,
}
impl Device {
    /// Opens a network-layer handle with the engine's queue limits; on error nothing stays open.
    pub(crate) fn open(api: Api, filter: &CStr) -> Result<Self, String> {
        // SAFETY: API lifetime outlives the handle; filter is a valid terminated string.
        let handle = unsafe { (api.open)(filter.as_ptr(), 0, 0, 0) };
        if handle as isize == -1 {
            return Err(format!(
                "WinDivert could not start (Windows {}). Check the driver and the rights of the service.",
                std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
            ));
        }
        let device = Device {
            api,
            handle: handle as usize,
            closed: Mutex::new(false),
        };
        // Bound kernel queue memory and latency. Any rejected parameter aborts startup.
        for (param, value) in [(0, 2048), (1, 512), (2, 4 * 1024 * 1024)] {
            // SAFETY: the handle was just opened by this API and is not shared yet.
            if unsafe { (device.api.set_param)(handle, param, value) } == 0 {
                return Err("The WinDivert queue limits could not be set.".into());
            }
        }
        Ok(device)
    }
    pub(crate) fn shutdown(&self) {
        let closed = self.closed.lock().unwrap_or_else(|e| e.into_inner());
        if !*closed {
            // SAFETY: close is serialized by this mutex. RECV shutdown permits queue draining.
            unsafe {
                (self.api.shutdown)(self.handle as Handle, 1);
            }
        }
    }
    fn close(&self) {
        let mut closed = self.closed.lock().unwrap_or_else(|e| e.into_inner());
        if !*closed {
            // SAFETY: only the receive thread (after all I/O) or final Drop closes the handle.
            unsafe {
                (self.api.close)(self.handle as Handle);
            }
            *closed = true;
        }
    }
    pub(crate) fn send(
        &self,
        packet: &mut [u8],
        address: &mut Address,
        checksums_ready: bool,
    ) -> bool {
        let mut sent = 0;
        if checksums_ready {
            // Prepared bytes must survive injection, including opt-in deliberately
            // invalid fake TCP checksums. WinDivert flags prevent offload repair;
            // they do not make an invalid on-wire checksum valid.
            address.flags |= 1 << 22; // TCPChecksum
            if packet[0] >> 4 == 4 {
                address.flags |= 1 << 21;
            } // IPChecksum
        }
        // SAFETY: buffers are valid for the synchronous calls, address matches the x64 ABI,
        // and no send can race the close: closing on drop needs ownership, so no reference is
        // left to send with, and the engine's receive worker, the only thread that sends on the
        // engine's handle, calls `close` itself only after its last send.
        unsafe {
            (checksums_ready
                || (self.api.checksums)(
                    packet.as_mut_ptr().cast(),
                    packet.len() as u32,
                    address,
                    0,
                ) != 0)
                && (self.api.send)(
                    self.handle as Handle,
                    packet.as_ptr().cast(),
                    packet.len() as u32,
                    &mut sent,
                    address,
                ) != 0
                && sent as usize == packet.len()
        }
    }
}
impl Drop for Device {
    fn drop(&mut self) {
        self.close();
    }
}

#[derive(Default)]
struct Stats {
    captured: AtomicU64,
    split: AtomicU64,
    errors: AtomicU64,
    fault: AtomicU32,
    fake_sent: AtomicU64,
    reassembled: AtomicU64,
    first_segment: AtomicU64,
    pending_flows: AtomicU64,
    buffered_bytes: AtomicU64,
}
struct Running {
    device: Arc<Device>,
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
    since: Instant,
}
pub struct Engine {
    directory: PathBuf,
    running: Option<Running>,
    stats: Arc<Stats>,
    probes: Arc<ProbeRules>,
    driver_ready: bool,
}

impl Engine {
    pub fn new(directory: PathBuf) -> Self {
        let driver_ready = verify_files(&directory).is_ok();
        Self {
            directory,
            running: None,
            stats: Arc::new(Stats::default()),
            probes: Arc::default(),
            driver_ready,
        }
    }
    /// Rules for the service's own test connections; they outlive an engine restart.
    pub fn probes(&self) -> Arc<ProbeRules> {
        self.probes.clone()
    }
    pub fn start(&mut self, profile: &Profile) -> Result<(), String> {
        profile.validate()?;
        if self
            .running
            .as_ref()
            .is_some_and(|r| !r.thread.is_finished())
        {
            return Ok(());
        }
        self.stop();
        let api = Api::load(&self.directory).inspect_err(|_| self.driver_ready = false)?;
        self.driver_ready = true;
        let filter = CString::new(if profile.tcp_reassembly {
            REASSEMBLY_FILTER
        } else {
            FILTER
        })
        .expect("static filter has no NUL");
        let device = Arc::new(Device::open(api, &filter)?);
        self.stats = Arc::new(Stats::default());
        let stats = self.stats.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let worker_stop = stop.clone();
        let worker_device = device.clone();
        let profile = *profile;
        let probes = self.probes.clone();
        let thread = thread::Builder::new()
            .name("taira-packets".into())
            .spawn(move || {
                // Catch unwinding so a fault cannot leave a live interception handle in the controller.
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    run(&worker_device, &worker_stop, &stats, profile, probes)
                }));
                if result.is_err() {
                    stats.fault.store(1, Ordering::Release);
                    stats.errors.fetch_add(1, Ordering::Relaxed);
                }
                worker_device.close();
            })
            .map_err(|_| "The packet thread could not start.")?;
        self.running = Some(Running {
            device,
            stop,
            thread,
            since: Instant::now(),
        });
        Ok(())
    }
    /// Also clears a fault: a stopped engine reports `Phase::Stopped` and no message.
    pub fn stop(&mut self) {
        if let Some(running) = self.running.take() {
            running.stop.store(true, Ordering::Release);
            running.device.shutdown();
            let _ = running.thread.join();
        }
        self.stats.fault.store(0, Ordering::Release);
    }
    pub fn status(&self) -> EngineStatus {
        let fault = self.stats.fault.load(Ordering::Acquire);
        let phase = if fault != 0 {
            Phase::Faulted
        } else if self.running.is_some() {
            Phase::Running
        } else {
            Phase::Stopped
        };
        EngineStatus {
            phase,
            captured: self.stats.captured.load(Ordering::Relaxed),
            split: self.stats.split.load(Ordering::Relaxed),
            first_segment: self.stats.first_segment.load(Ordering::Relaxed),
            errors: self.stats.errors.load(Ordering::Relaxed),
            fake_sent: self.stats.fake_sent.load(Ordering::Relaxed),
            reassembled: self.stats.reassembled.load(Ordering::Relaxed),
            pending_flows: self.stats.pending_flows.load(Ordering::Relaxed),
            buffered_bytes: self.stats.buffered_bytes.load(Ordering::Relaxed),
            uptime_seconds: self
                .running
                .as_ref()
                .filter(|_| phase == Phase::Running)
                .map_or(0, |r| r.since.elapsed().as_secs()),
            driver_ready: self.driver_ready,
            message: if fault != 0 {
                Some(
                    "Packet processing failed. Capture was turned off; you can restart the engine."
                        .into(),
                )
            } else {
                None
            },
        }
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        self.stop();
    }
}

pub(crate) fn os_error() -> u32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(1) as u32
}

/// Box keeps every OVERLAPPED output address stable. Drop cancels AND waits
/// before any buffer/event is released, including a panic during expiration.
pub(crate) struct ReceiveOperation<'a> {
    device: &'a Device,
    packet: Zeroizing<Vec<u8>>,
    address: Address,
    overlapped: OVERLAPPED,
    len: u32,
    address_len: u32,
    pending: bool,
}
impl<'a> ReceiveOperation<'a> {
    pub(crate) fn new(device: &'a Device) -> Result<Box<Self>, u32> {
        // SAFETY: null security/name, manual reset event exclusively owned here.
        let event = unsafe { CreateEventW(std::ptr::null(), 1, 0, std::ptr::null()) };
        if event.is_null() {
            return Err(os_error());
        }
        Ok(Box::new(Self {
            device,
            packet: Zeroizing::new(vec![0; crate::packet::MAX_PACKET_LEN]),
            address: Address {
                timestamp: 0,
                flags: 0,
                reserved: 0,
                data: [0; 64],
            },
            overlapped: OVERLAPPED {
                hEvent: event,
                ..unsafe { std::mem::zeroed() }
            },
            len: 0,
            address_len: 80,
            pending: false,
        }))
    }
    pub(crate) fn begin(&mut self) -> Result<(), u32> {
        assert!(!self.pending);
        self.len = 0;
        self.address_len = 80;
        let event = self.overlapped.hEvent;
        self.overlapped = OVERLAPPED {
            hEvent: event,
            ..unsafe { std::mem::zeroed() }
        };
        // SAFETY: Box and Vec are never moved/reallocated until completion.
        // Drop guarantees cancellation is completed before releasing storage.
        unsafe {
            if ResetEvent(event) == 0 {
                return Err(os_error());
            }
            let ok = (self.device.api.recv_ex)(
                self.device.handle as Handle,
                self.packet.as_mut_ptr().cast(),
                self.packet.len() as u32,
                &mut self.len,
                0,
                &mut self.address,
                &mut self.address_len,
                &mut self.overlapped,
            );
            if ok == 0 {
                let error = os_error();
                if error != ERROR_IO_PENDING {
                    return Err(error);
                }
                self.pending = true;
            }
        }
        Ok(())
    }
    fn wait(&mut self, timeout: u32) -> Result<bool, u32> {
        if !self.pending {
            return Ok(true);
        }
        // SAFETY: the event stays open while this operation is alive.
        match unsafe { WaitForSingleObject(self.overlapped.hEvent, timeout) } {
            WAIT_TIMEOUT => return Ok(false),
            WAIT_OBJECT_0 => {}
            _ => return Err(os_error()),
        }
        self.complete()?;
        Ok(true)
    }
    pub(crate) fn pending(&self) -> bool {
        self.pending
    }
    /// Manual-reset completion event; only `begin` resets it.
    pub(crate) fn event(&self) -> HANDLE {
        self.overlapped.hEvent
    }
    /// Collects a pending request once its event is signaled.
    pub(crate) fn complete(&mut self) -> Result<(), u32> {
        // SAFETY: event and request are alive; no receive buffers are accessed
        // until GetOverlappedResult confirms this request has completed.
        unsafe {
            let ok = GetOverlappedResult(
                self.device.handle as Handle,
                &self.overlapped,
                &mut self.len,
                0,
            );
            if ok == 0 {
                let error = os_error();
                // ERROR_IO_INCOMPLETE keeps Drop's cancel-and-wait protection.
                if error != 996 {
                    self.pending = false;
                }
                return Err(error);
            }
            self.pending = false;
        }
        Ok(())
    }
    /// The completed packet and its address, valid until the next `begin`. `None`
    /// while a request is pending or when the driver reported a malformed completion.
    pub(crate) fn received(&mut self) -> Option<(&mut [u8], Address)> {
        let len = self.len as usize;
        if self.pending || self.address_len != 80 || len == 0 || len > self.packet.len() {
            return None;
        }
        Some((&mut self.packet[..len], self.address))
    }
}
impl Drop for ReceiveOperation<'_> {
    fn drop(&mut self) {
        // SAFETY: cancellation alone is not completion. All referenced fields
        // stay alive during this wait, even if a faulty driver delays it.
        unsafe {
            if self.pending {
                CancelIoEx(self.device.handle as Handle, &self.overlapped);
                let mut transferred = 0;
                GetOverlappedResult(
                    self.device.handle as Handle,
                    &self.overlapped,
                    &mut transferred,
                    1,
                );
            }
            CloseHandle(self.overlapped.hEvent);
        }
    }
}

fn update_stats(stats: &Stats, processor: &crate::stream::Processor<Address>) {
    let counters = processor.counters();
    stats.split.store(counters.split, Ordering::Relaxed);
    stats.fake_sent.store(counters.fake_sent, Ordering::Relaxed);
    stats
        .reassembled
        .store(counters.reassembled, Ordering::Relaxed);
    stats
        .first_segment
        .store(counters.first_segment, Ordering::Relaxed);
    stats
        .pending_flows
        .store(processor.pending_flows() as u64, Ordering::Relaxed);
    stats
        .buffered_bytes
        .store(processor.buffered_bytes() as u64, Ordering::Relaxed);
}
fn run(
    device: &Device,
    stop: &AtomicBool,
    stats: &Stats,
    profile: Profile,
    probes: Arc<ProbeRules>,
) {
    let mut processor = crate::stream::Processor::new(profile)
        .expect("validated profile")
        .with_probes(probes);
    let mut receive = match ReceiveOperation::new(device) {
        Ok(receive) => receive,
        Err(error) => {
            stats.fault.store(error, Ordering::Release);
            stats.errors.fetch_add(1, Ordering::Relaxed);
            return;
        }
    };
    let since = Instant::now();
    let now = || since.elapsed().as_millis().min(u64::MAX as u128) as u64;
    let mut send =
        |bytes: &mut [u8], mut address: Address, ready| device.send(bytes, &mut address, ready);
    let result: Result<(), u32> = (|| loop {
        receive.begin()?;
        loop {
            if stop.load(Ordering::Acquire) && !processor.flush(&mut send) {
                return Err(1);
            }
            let wait = processor.wait_ms(now()).unwrap_or(INFINITE);
            if receive.wait(wait)? {
                break;
            }
            if !processor.expire(now(), &mut send) {
                return Err(1);
            }
            update_stats(stats, &processor);
        }
        if receive.address_len != 80
            || receive.len == 0
            || receive.len as usize > receive.packet.len()
        {
            return Err(1);
        }
        let address = receive.address;
        let scope = u64::from_ne_bytes(
            address.data[..8]
                .try_into()
                .expect("network interface indices"),
        );
        let bytes = &mut receive.packet[..receive.len as usize];
        stats.captured.fetch_add(1, Ordering::Relaxed);
        let success = if stop.load(Ordering::Acquire) {
            let flushed = processor.flush(&mut send);
            send(bytes, address, false) && flushed
        } else {
            processor.process(bytes, address, scope, now(), &mut send)
        };
        update_stats(stats, &processor);
        if !success {
            return Err(1);
        }
    })();
    // Cancel any outstanding receive before its buffer leaves scope.
    drop(receive);
    let flushed = processor.flush(&mut send);
    update_stats(stats, &processor);
    let error = match result {
        Err(232) if stop.load(Ordering::Acquire) && flushed => None,
        Err(error) => Some(error),
        Ok(()) if !flushed => Some(1),
        _ => None,
    };
    if let Some(error) = error {
        stats.errors.fetch_add(1, Ordering::Relaxed);
        stats.fault.store(error, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestDirectory(PathBuf);
    impl TestDirectory {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "taira-engine-test-{}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for TestDirectory {
        fn drop(&mut self) {
            // Only files created by this test; never recurse through an unexpected link.
            let _ = std::fs::remove_file(self.0.join("WinDivert.dll"));
            let _ = std::fs::remove_file(self.0.join("WinDivert64.sys"));
            let _ = std::fs::remove_dir(&self.0);
        }
    }

    #[test]
    fn stop_clears_fault() {
        let mut engine = Engine::new(PathBuf::new());
        engine.stats.fault.store(5, Ordering::Release);
        assert_eq!(engine.status().phase, Phase::Faulted);
        engine.stop();
        let status = engine.status();
        assert_eq!(status.phase, Phase::Stopped);
        assert_eq!(status.message, None);
    }

    #[test]
    fn missing_dependencies_are_rejected() {
        let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
        assert!(verify_files(&directory).is_err());
    }

    #[test]
    fn modified_dependency_is_rejected_before_loading() {
        let directory = TestDirectory::new();
        std::fs::write(directory.0.join("WinDivert.dll"), b"modified library").unwrap();
        let error = verify_files(&directory.0).unwrap_err();
        assert!(error.contains("failed its integrity check"));
    }

    #[test]
    #[ignore = "requires verified vendor/windivert files; never opens the driver"]
    fn verified_dependencies_remain_write_and_delete_locked_until_unloaded() {
        let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../vendor/windivert");
        let directory = TestDirectory::new();
        for name in ["WinDivert.dll", "WinDivert64.sys"] {
            std::fs::copy(source.join(name), directory.0.join(name)).unwrap();
        }
        let api = Api::load(&directory.0).unwrap();
        for name in ["WinDivert.dll", "WinDivert64.sys"] {
            let file = directory.0.join(name);
            assert!(OpenOptions::new().write(true).open(&file).is_err());
            assert!(std::fs::remove_file(&file).is_err());
        }
        drop(api);
        for name in ["WinDivert.dll", "WinDivert64.sys"] {
            assert!(OpenOptions::new()
                .write(true)
                .open(directory.0.join(name))
                .is_ok());
        }
    }

    #[test]
    #[ignore = "requires verified vendor/windivert files; never opens the driver"]
    fn official_dll_accepts_filter_and_agrees_with_checksums() {
        let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../vendor/windivert")
            .canonicalize()
            .unwrap();
        let api = Api::load(&directory).unwrap();
        type Compile = unsafe extern "system" fn(
            *const i8,
            i32,
            *mut i8,
            u32,
            *mut *const i8,
            *mut u32,
        ) -> i32;
        let mut error = std::ptr::null();
        let mut pos = 0;
        let compile = unsafe {
            api._library
                .get::<Compile>(b"WinDivertHelperCompileFilter\0")
                .unwrap()
        };
        for filter in [FILTER, REASSEMBLY_FILTER] {
            let filter = CString::new(filter).unwrap();
            let valid = unsafe {
                compile(
                    filter.as_ptr(),
                    0,
                    std::ptr::null_mut(),
                    0,
                    &mut error,
                    &mut pos,
                )
            };
            assert_ne!(valid, 0, "Filter rejected at {pos}");
        }
        for ipv6 in [false, true] {
            let packet = crate::packet::tests::fixture(ipv6);
            let mut fake = Vec::new();
            assert!(crate::packet::checksum_fake_into(&packet, &mut fake));
            let before = fake.clone();
            let ok = unsafe {
                (api.checksums)(
                    fake.as_mut_ptr().cast(),
                    fake.len() as u32,
                    std::ptr::null_mut(),
                    0,
                )
            };
            assert_ne!(ok, 0);
            let tcp = if ipv6 { 40 } else { 20 };
            assert_eq!(before[tcp + 17] ^ fake[tcp + 17], 1);
            fake[tcp + 17] ^= 1;
            assert_eq!(before, fake, "only the checksum bit may differ");
            for split_at in [SplitAt::Sni, SplitAt::Record1] {
                let packet = crate::packet::tests::fixture(ipv6);
                let (mut a, mut b) = (Vec::new(), Vec::new());
                assert!(crate::packet::split_into(&packet, split_at, &mut a, &mut b));
                let mut fake = Vec::new();
                let mut ttl = Vec::new();
                assert!(crate::packet::fake_into(&packet, None, &mut fake));
                assert!(crate::packet::fake_into(&packet, Some(3), &mut ttl));
                for segment in [&mut a, &mut b, &mut fake, &mut ttl] {
                    let expected = segment.clone();
                    let ok = unsafe {
                        (api.checksums)(
                            segment.as_mut_ptr().cast(),
                            segment.len() as u32,
                            std::ptr::null_mut(),
                            0,
                        )
                    };
                    assert_ne!(ok, 0);
                    assert_eq!(*segment, expected);
                }
            }
        }
    }
}
