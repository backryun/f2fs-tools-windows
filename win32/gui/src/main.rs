//! A window for mkfs.f2fs, fsck.f2fs and the other tools. It only starts these
//! programs, which do all the work and refuse everything that is not an image
//! file.
//
// This program is free software; you can redistribute it and/or modify
// it under the terms of the GNU General Public License version 2 as
// published by the Free Software Foundation.
#![windows_subsystem = "windows"]

mod command;
mod image;
mod options;
mod process;
#[cfg(test)]
mod tests;
mod tools;
mod window;

use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;

fn main() {
    const KOREAN: u16 = 0x12;
    let words: Vec<_> = std::env::args().skip(1).collect();
    let korean = match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["--lang", language] => language == "ko",
        _ => unsafe { GetUserDefaultUILanguage() & 0x3ff == KOREAN },
    };
    options::use_korean(korean);
    // For the output of the tools. Nothing else runs yet that could read it.
    unsafe { std::env::set_var("F2FS_LANG", if korean { "ko" } else { "en" }) };
    window::run();
}
