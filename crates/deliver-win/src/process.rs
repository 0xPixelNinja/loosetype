//! The program behind a window.

use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
    TOKEN_QUERY, TokenIntegrityLevel,
};
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::core::{PCWSTR, PWSTR};

pub struct Program {
    pub path: Option<String>,
    /// Windows silently drops keys sent to a program with more rights than ours.
    pub elevated: bool,
}

pub fn inspect(id: u32) -> Program {
    // SAFETY: the handle is checked, and closed below.
    let Ok(process) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) }) else {
        return Program {
            path: None,
            elevated: true,
        };
    };
    let mut name = [0_u16; 1024];
    let mut length = name.len() as u32;
    // SAFETY: `length` is the size of `name`, and the call writes no more than that.
    let path = unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_WIN32,
            PWSTR(name.as_mut_ptr()),
            &mut length,
        )
    }
    .ok()
    .map(|()| String::from_utf16_lossy(&name[..length as usize]));
    // SAFETY: a pseudo handle that needs no closing.
    let own = integrity(unsafe { GetCurrentProcess() });
    let elevated = match (own, integrity(process)) {
        (Some(own), Some(theirs)) => theirs > own,
        _ => true,
    };
    // SAFETY: opened above and not used again.
    let _ = unsafe { CloseHandle(process) };
    Program { path, elevated }
}

fn integrity(process: HANDLE) -> Option<u32> {
    let mut token = HANDLE::default();
    // SAFETY: `token` receives a handle that is closed below.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token) }.ok()?;
    let mut buffer = [0_u64; 64];
    let mut length = 0;
    // SAFETY: the buffer is aligned and its size is passed along.
    let got = unsafe {
        GetTokenInformation(
            token,
            TokenIntegrityLevel,
            Some(buffer.as_mut_ptr().cast()),
            size_of_val(&buffer) as u32,
            &mut length,
        )
    };
    // SAFETY: opened above and not used again.
    let _ = unsafe { CloseHandle(token) };
    got.ok()?;
    // SAFETY: on success the buffer holds this structure, and its SID points into the buffer.
    unsafe {
        let sid = (*buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()).Label.Sid;
        let last = u32::from(*GetSidSubAuthorityCount(sid)).checked_sub(1)?;
        Some(*GetSidSubAuthority(sid, last))
    }
}

/// The name the program gives itself, such as "Google Chrome".
pub fn description(path: &str) -> Option<String> {
    let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let path = PCWSTR(path.as_ptr());
    // SAFETY: a zero-terminated path.
    let size = unsafe { GetFileVersionInfoSizeW(path, None) };
    let mut info = vec![0_u8; size as usize];
    // SAFETY: the buffer has the size passed along.
    unsafe { GetFileVersionInfoW(path, None, size, info.as_mut_ptr().cast()) }.ok()?;
    let languages = query(&info, "\\VarFileInfo\\Translation", 1)?;
    let (language, code_page) = (languages.first()?, languages.get(1)?);
    let block = format!("\\StringFileInfo\\{language:04x}{code_page:04x}\\FileDescription");
    let name = String::from_utf16_lossy(&query(&info, &block, 2)?);
    let name = name.trim_end_matches('\0').trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// One entry of the version information. Windows counts text in characters and the list of
/// languages in bytes; `size` is how many bytes one of them takes.
fn query(info: &[u8], block: &str, size: usize) -> Option<Vec<u16>> {
    let block: Vec<u16> = block.encode_utf16().chain([0]).collect();
    let mut value = std::ptr::null_mut();
    let mut length = 0;
    // SAFETY: `info` was filled by the system, and the block name is zero-terminated.
    let found = unsafe {
        VerQueryValueW(
            info.as_ptr().cast(),
            PCWSTR(block.as_ptr()),
            &mut value,
            &mut length,
        )
    };
    if !found.as_bool() || value.is_null() {
        return None;
    }
    let bytes = length as usize * size;
    let start = value as usize - info.as_ptr() as usize;
    let bytes = info.get(start..start.checked_add(bytes)?)?;
    let (units, _) = bytes.as_chunks::<2>();
    Some(units.iter().map(|unit| u16::from_le_bytes(*unit)).collect())
}
