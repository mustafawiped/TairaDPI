//! Safe, allocation-free packet planning; the small WinDivert boundary is Windows-only.
pub mod packet;
pub mod stream;
#[cfg(windows)]
pub mod windivert;
