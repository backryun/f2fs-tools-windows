//! From the values of the fields to the command line
//
// This program is free software; you can redistribute it and/or modify
// it under the terms of the GNU General Public License version 2 as
// published by the Free Software Foundation.

use crate::options::{Kind, Opt, Rule, Text};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf, Prefix};

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Flag(bool),
    Text(String),
    Choice(usize),
    /// Which features are on
    Features(Vec<bool>),
    /// Arguments of -c
    Files(Vec<String>),
}

/// The words that an option adds before and after the image.
pub fn words(option: &Opt, value: &Value) -> Result<(Vec<String>, Option<String>), String> {
    let mut before = Vec::new();
    let mut after = None;
    let flag = || option.flags[0].to_string();
    match (&option.kind, value) {
        (Kind::Flag, Value::Flag(true)) => before.push(flag()),
        (Kind::Field(rule), Value::Text(text)) if !text.is_empty() => {
            check(option, *rule, text)?;
            if option.flags[0].starts_with("--") {
                before.push(format!("{}={text}", option.flags[0]));
            } else {
                before.extend([flag(), text.clone()]);
            }
        }
        (Kind::Folder, Value::Text(text)) if !text.trim().is_empty() => {
            // Explorer copies paths with quotation marks.
            before.extend([flag(), text.trim().trim_matches('"').to_string()]);
        }
        (Kind::Sectors, Value::Text(text)) if !text.is_empty() => {
            check(option, Rule::Large, text)?;
            after = Some(text.clone());
        }
        (Kind::Label, Value::Text(text)) if !text.is_empty() => after = Some(text.clone()),
        (Kind::ClearLabel, Value::Flag(true)) => after = Some(String::new()),
        (Kind::Choice(entries), Value::Choice(index)) => {
            before.extend(entries[*index].0.iter().map(|word| word.to_string()));
        }
        (Kind::Features(names), Value::Features(on)) if on.contains(&true) => {
            let on: Vec<_> = names
                .iter()
                .zip(on)
                .filter(|(_, on)| **on)
                .map(|(name, _)| *name)
                .collect();
            before.extend([flag(), on.join(",")]);
        }
        (Kind::Files, Value::Files(files)) => {
            before.extend(files.iter().flat_map(|file| [flag(), file.clone()]));
        }
        _ => {}
    }
    Ok((before, after))
}

fn check(option: &Opt, rule: Rule, text: &str) -> Result<(), String> {
    let number = |text: &str, most: u64| {
        text.bytes().all(|byte| byte.is_ascii_digit())
            && text.parse().is_ok_and(|number: u64| number <= most)
    };
    let hex = |text: &str| match text.strip_prefix("0x") {
        Some(hex) => {
            hex.bytes().all(|byte| byte.is_ascii_hexdigit()) && u64::from_str_radix(hex, 16).is_ok()
        }
        // strtoull() would read a number with a leading zero as octal.
        None => number(text, u64::MAX) && (text == "0" || !text.starts_with('0')),
    };
    let (good, wanted) = match rule {
        Rule::Any => (true, Text("", "")),
        Rule::Number => (
            number(text, i32::MAX as u64),
            Text("a whole number", "0 이상의 정수"),
        ),
        Rule::Large => (
            number(text, i64::MAX as u64),
            Text("a whole number", "0 이상의 정수"),
        ),
        Rule::Decimal => (
            text.bytes()
                .all(|byte| byte.is_ascii_digit() || byte == b'.')
                && text.parse::<f64>().is_ok(),
            Text("a number such as 7.5", "7.5 같은 숫자"),
        ),
        Rule::Time => (
            hex(text),
            Text(
                "seconds, decimal or with 0x",
                "초 단위 숫자(10진수 또는 0x)",
            ),
        ),
        Rule::Hex => (
            hex(text),
            Text(
                "a number, decimal or with 0x",
                "10진수 또는 0x로 시작하는 숫자",
            ),
        ),
        Rule::Signed => (
            hex(text.strip_prefix('-').unwrap_or(text)),
            Text(
                "a number, decimal or with 0x",
                "10진수 또는 0x로 시작하는 숫자",
            ),
        ),
        Rule::Range => (
            text.split_once('~').is_some_and(|(first, last)| {
                let number = |text: &str| !text.is_empty() && number(text, i32::MAX as u64);
                number(first) && (last == "-1" || number(last))
            }),
            Text("a range such as 3~20 or 0~-1", "3~20이나 0~-1 같은 범위"),
        ),
        Rule::Owner => (
            text.split_once(':').is_some_and(|(user, group)| {
                !user.is_empty()
                    && !group.is_empty()
                    && number(user, u32::MAX as u64)
                    && number(group, u32::MAX as u64)
            }),
            Text("uid:gid, such as 0:0", "0:0 같은 uid:gid"),
        ),
    };
    if good {
        return Ok(());
    }
    let title = option.title();
    Err(Text(
        "{title}: {wanted} is needed.",
        "{title}: {wanted}이(가) 필요합니다.",
    )
    .get()
    .replace("{title}", &title)
    .replace("{wanted}", wanted.get()))
}

/// An image as the tools get it: the folder they run in, and its name there.
/// Volumes of several files store these names, so they stay usable when their
/// folder moves.
pub fn place(image: &str) -> (Option<PathBuf>, String) {
    let path = Path::new(image);
    // Everything else goes to the tools as it is, which refuse devices.
    let file = matches!(path.components().next(),
        Some(Component::Prefix(prefix)) if matches!(prefix.kind(), Prefix::Disk(_) | Prefix::UNC(..)));
    if let (true, true, Some(folder), Some(name)) = (
        file,
        path.is_absolute(),
        path.parent(),
        path.file_name().and_then(|name| name.to_str()),
    ) && folder.is_dir()
        && !name.contains(':')
        && !name.starts_with('-')
    {
        return (Some(folder.to_path_buf()), name.to_string());
    }
    (None, image.to_string())
}

/// fsck.f2fs wants the first file of a volume of several files by the same name
/// as when it was formatted. Returns that name if it leads to this file.
pub fn stored_name(folder: &Path, name: &str) -> Option<String> {
    const SUPERBLOCK: u64 = 1024;
    const MAGIC: [u8; 4] = 0xF2F5_2010u32.to_le_bytes();
    const DEVICES: usize = 2201;
    const PATH_LEN: usize = 64;

    let path = folder.join(name);
    if !fs::metadata(&path).ok()?.is_file() {
        return None;
    }
    let mut superblock = [0; DEVICES + PATH_LEN];
    let mut file = File::open(&path).ok()?;
    file.seek(SeekFrom::Start(SUPERBLOCK)).ok()?;
    file.read_exact(&mut superblock).ok()?;
    if superblock[..4] != MAGIC {
        return None;
    }
    let stored = superblock[DEVICES..].split(|byte| *byte == 0).next()?;
    let stored = std::str::from_utf8(stored)
        .ok()
        .filter(|stored| !stored.is_empty())?;
    let same = fs::canonicalize(folder.join(stored)).ok()? == fs::canonicalize(&path).ok()?;
    same.then(|| stored.to_string())
}

/// A file for -c, seen from the folder of the first one. An alias is a file of
/// the same name inside the volume that stands for the whole added file.
pub fn additional(file: &Path, folder: Option<&Path>, alias: bool) -> String {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    // mkfs.f2fs looks for the name after the last slash.
    let path = match folder {
        Some(folder) if file.parent() == Some(folder) => name.to_string(),
        _ => file.to_string_lossy().replace('\\', "/"),
    };
    if alias {
        format!("{path}@{name}")
    } else {
        path
    }
}

/// Splits words at blanks. Quotation marks keep a word together.
pub fn split(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = None;
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                word.get_or_insert_with(String::new);
            }
            c if c.is_whitespace() && !quoted => words.extend(word.take()),
            c => word.get_or_insert_with(String::new).push(c),
        }
    }
    words.extend(word);
    words
}

/// Quotes a word so that a C program gets it back unchanged.
pub fn quote(word: &str) -> String {
    if !word.is_empty() && !word.contains([' ', '\t', '\n', '"']) {
        return word.to_string();
    }
    let mut quoted = String::from('"');
    let mut backslashes = 0;
    for c in word.chars() {
        if c == '\\' {
            backslashes += 1;
            continue;
        }
        // Backslashes only count as something else before a quotation mark.
        quoted.extend(std::iter::repeat_n(
            '\\',
            if c == '"' {
                2 * backslashes + 1
            } else {
                backslashes
            },
        ));
        backslashes = 0;
        quoted.push(c);
    }
    quoted.extend(std::iter::repeat_n('\\', 2 * backslashes));
    quoted.push('"');
    quoted
}
