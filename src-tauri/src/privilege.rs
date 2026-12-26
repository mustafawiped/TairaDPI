use crate::language::Texts;
use std::{mem::size_of, ptr};
use windows_sys::Win32::{
    Foundation::CloseHandle,
    Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY},
    System::Threading::{GetCurrentProcess, OpenProcessToken},
    UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK},
};

/// The error picks its message, so the caller chooses the language.
pub fn require_standard_user() -> Result<(), fn(&Texts) -> &'static str> {
    // SAFETY: the process pseudo-handle is valid; token is a writable output.
    let mut token = ptr::null_mut();
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return Err(|texts| texts.privilege_unknown);
    }
    let mut elevation = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut length = 0;
    // SAFETY: the token is owned here; the output has the requested exact size.
    let result = unsafe {
        GetTokenInformation(
            token,
            TokenElevation,
            (&mut elevation as *mut TOKEN_ELEVATION).cast(),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut length,
        )
    };
    // SAFETY: OpenProcessToken succeeded and this is its single close.
    unsafe { CloseHandle(token) };
    if result == 0 || length != size_of::<TOKEN_ELEVATION>() as u32 {
        return Err(|texts| texts.privilege_unknown);
    }
    if elevation.TokenIsElevated != 0 {
        return Err(|texts| texts.elevated);
    }
    Ok(())
}

pub fn show_startup_error(message: &str) {
    let message: Vec<u16> = message.encode_utf16().chain(Some(0)).collect();
    let title: Vec<u16> = "TairaDPI".encode_utf16().chain(Some(0)).collect();
    // SAFETY: both strings are NUL-terminated and remain alive during the call.
    unsafe {
        MessageBoxW(
            ptr::null_mut(),
            message.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR,
        )
    };
}
