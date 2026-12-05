//! Empties the Windows DNS client cache, so the names it holds are looked up again.
use libloading::os::windows::{Library, LOAD_LIBRARY_SEARCH_SYSTEM32};

/// `BOOL DnsFlushResolverCache(void)`, exported by dnsapi.dll.
type FlushResolverCache = unsafe extern "system" fn() -> i32;

/// Calls `DnsFlushResolverCache` from System32's dnsapi.dll. False when the DLL or the function
/// cannot be loaded, or the flush fails.
pub(crate) fn flush_resolver_cache() -> bool {
    // SAFETY: only System32 is searched, so this loads the system's own dnsapi.dll and runs only
    // its own load and unload routines. The export takes no arguments and returns a BOOL, and
    // the library stays loaded while it runs.
    unsafe {
        let Ok(library) = Library::load_with_flags("dnsapi.dll", LOAD_LIBRARY_SEARCH_SYSTEM32)
        else {
            return false;
        };
        let Ok(flush) = library.get::<FlushResolverCache>(b"DnsFlushResolverCache\0") else {
            return false;
        };
        flush() != 0
    }
}
