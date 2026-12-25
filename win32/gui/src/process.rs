//! Runs a tool with pipes instead of a console.
//
// This program is free software; you can redistribute it and/or modify
// it under the terms of the GNU General Public License version 2 as
// published by the Free Software Foundation.

use crate::command::quote;
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, Read, Write};
use std::mem;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::ptr;
use std::sync::{Arc, Mutex};
use std::thread;
use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CreateProcessW, GetExitCodeProcess, INFINITE, PROCESS_INFORMATION,
    STARTF_USESTDHANDLES, STARTUPINFOW, TerminateProcess, WaitForSingleObject,
};

/// What the reading thread has got so far
#[derive(Default)]
struct Progress {
    output: Vec<u8>,
    exit_code: Option<u32>,
}

pub struct Running {
    process: Arc<OwnedHandle>,
    input: File,
    progress: Arc<Mutex<Progress>>,
}

pub fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

pub fn start(program: &Path, words: &[String], folder: Option<&Path>) -> io::Result<Running> {
    let (child_input, input) = io::pipe()?;
    let (mut output, child_output) = io::pipe()?;
    let handles = [
        child_input.as_raw_handle(),
        child_output.as_raw_handle(),
        child_output.as_raw_handle(),
    ];
    for handle in handles {
        if unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) } == 0 {
            return Err(io::Error::last_os_error());
        }
    }

    // The C runtime keeps back what goes to a pipe, a question too, until there
    // is a lot of it. It takes over the flags of the files from this block, and
    // sends output at once if they tell of a character device.
    const OPEN: u8 = 0x01;
    const PIPE: u8 = 0x08;
    const DEVICE: u8 = 0x40;
    const TEXT: u8 = 0x80;
    let flags = [
        OPEN | PIPE | TEXT,
        OPEN | DEVICE | TEXT,
        OPEN | DEVICE | TEXT,
    ];
    let mut files = (handles.len() as u32).to_le_bytes().to_vec();
    files.extend(flags);
    files.extend(
        handles
            .iter()
            .flat_map(|handle| (*handle as usize).to_le_bytes()),
    );

    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        dwFlags: STARTF_USESTDHANDLES,
        hStdInput: handles[0],
        hStdOutput: handles[1],
        hStdError: handles[2],
        cbReserved2: files.len() as u16,
        lpReserved2: files.as_mut_ptr(),
        ..unsafe { mem::zeroed() }
    };
    let mut line = quote(&program.to_string_lossy());
    for word in words {
        line += &format!(" {}", quote(word));
    }
    let folder = folder.map(wide);
    let mut created: PROCESS_INFORMATION = unsafe { mem::zeroed() };
    let started = unsafe {
        CreateProcessW(
            wide(program).as_ptr(),
            wide(&line).as_mut_ptr(),
            ptr::null(),
            ptr::null(),
            1,
            CREATE_NO_WINDOW,
            ptr::null(),
            folder
                .as_ref()
                .map_or(ptr::null(), |folder| folder.as_ptr()),
            &startup,
            &mut created,
        )
    };
    if started == 0 {
        return Err(io::Error::last_os_error());
    }
    let process = Arc::new(unsafe { OwnedHandle::from_raw_handle(created.hProcess) });
    drop(unsafe { OwnedHandle::from_raw_handle(created.hThread) });
    // Only the tool may hold the other ends, or the output would never end.
    drop((child_input, child_output));

    let progress = Arc::new(Mutex::new(Progress::default()));
    let running = Running {
        process: process.clone(),
        input: File::from(OwnedHandle::from(input)),
        progress: progress.clone(),
    };
    thread::spawn(move || {
        let mut buffer = vec![0; 1 << 16];
        while let Ok(size @ 1..) = output.read(&mut buffer) {
            progress
                .lock()
                .unwrap()
                .output
                .extend_from_slice(&buffer[..size]);
        }
        let mut code = u32::MAX;
        unsafe {
            WaitForSingleObject(process.as_raw_handle(), INFINITE);
            GetExitCodeProcess(process.as_raw_handle(), &mut code);
        }
        progress.lock().unwrap().exit_code = Some(code);
    });
    Ok(running)
}

impl Running {
    /// The output since the last call, and the exit code after the last of it
    pub fn take(&self) -> (Vec<u8>, Option<u32>) {
        let mut progress = self.progress.lock().unwrap();
        (mem::take(&mut progress.output), progress.exit_code)
    }

    pub fn answer(&mut self, answer: &str) -> io::Result<()> {
        writeln!(self.input, "{answer}")
    }

    pub fn stop(&self) {
        unsafe { TerminateProcess(self.process.as_raw_handle(), 1) };
    }
}
