//! Creates new image files.
//
// This program is free software; you can redistribute it and/or modify
// it under the terms of the GNU General Public License version 2 as
// published by the Free Software Foundation.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::ptr;
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::FSCTL_SET_SPARSE;

/// Never touches a file that exists. The new one takes no space for its zeros
/// where the filesystem has sparse files.
pub fn create(path: &Path, size: u64) -> io::Result<()> {
    let file = OpenOptions::new().write(true).create_new(true).open(path)?;
    set_sparse(&file);
    let result = file.set_len(size);
    drop(file);
    if result.is_err() {
        let _ = fs::remove_file(path);
    }
    result
}

/// Makes an image file larger, and never smaller. The new part takes no space
/// where the filesystem has sparse files.
pub fn enlarge(path: &Path, size: u64) -> io::Result<()> {
    let file = OpenOptions::new().write(true).open(path)?;
    if !file.metadata()?.is_file() || file.metadata()?.len() >= size {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    set_sparse(&file);
    file.set_len(size)
}

fn set_sparse(file: &File) {
    let mut returned = 0;
    unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            FSCTL_SET_SPARSE,
            ptr::null(),
            0,
            ptr::null_mut(),
            0,
            &mut returned,
            ptr::null_mut(),
        );
    }
}

/// Bytes of a size such as "1.5" in the given unit
pub fn bytes(size: &str, unit: u64) -> Option<u64> {
    let digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    let (whole, part) = size.trim().split_once('.').unwrap_or((size.trim(), "0"));
    if whole.is_empty() || part.is_empty() || part.len() > 9 || !digits(whole) || !digits(part) {
        return None;
    }
    let part = part.parse::<u128>().ok()? * unit as u128 / 10u128.pow(part.len() as u32);
    let bytes = whole.parse::<u128>().ok()?.checked_mul(unit as u128)? + part;
    // Whole sectors
    i64::try_from(bytes / 512 * 512)
        .ok()
        .filter(|bytes| *bytes > 0)
        .map(|bytes| bytes as u64)
}
