//! Compares the window with the C sources, and tests the command lines.
//
// This program is free software; you can redistribute it and/or modify
// it under the terms of the GNU General Public License version 2 as
// published by the Free Software Foundation.

use crate::command::{self, Value};
use crate::image;
use crate::options::{Kind, Opt, TOOLS, Tool};
use crate::window::{NOT_DUMPED, NOT_LOADED, USAGE, readable};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

fn source(path: &str) -> String {
    fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path),
    )
    .unwrap()
    // A checkout can have either.
    .replace("\r\n", "\n")
}

/// What follows `start`, up to `end`
fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let text = text
        .split_once(start)
        .unwrap_or_else(|| panic!("{start} is missing"))
        .1;
    text.split_once(end).unwrap().0
}

fn strings(text: &str) -> Vec<&str> {
    text.split('"').skip(1).step_by(2).collect()
}

/// The options that a tool takes, and whether each one has an argument
fn accepted(tool: Tool) -> BTreeMap<String, bool> {
    let (text, long) = match tool {
        Tool::Mkfs => (source("mkfs/f2fs_format_main.c"), false),
        Tool::Inject => (source("fsck/inject.c"), true),
        _ => {
            let text = source("fsck/main.c");
            let (_, options) = text.split_once("void f2fs_parse_options(").unwrap();
            let (_, options) = options
                .split_once(&format!("!strcmp(\"{}\", prog)) {{", tool.name()))
                .unwrap();
            (options.to_string(), tool == Tool::Fsck)
        }
    };
    let long = if long {
        between(&text, "struct option long_opt[] = {", "};").to_string()
    } else {
        String::new()
    };
    let short = between(&text, "option_string = \"", "\"").trim_start_matches(':');
    let mut options = BTreeMap::new();
    for (at, letter) in short.char_indices().filter(|(_, letter)| *letter != ':') {
        options.insert(format!("-{letter}"), short[at + 1..].starts_with(':'));
    }
    for line in long.lines().filter(|line| line.contains('"')) {
        options.insert(
            format!("--{}", strings(line)[0]),
            line.contains("required_argument"),
        );
    }
    options
}

#[test]
fn every_option_is_in_the_window() {
    for tool in TOOLS {
        let mut shown = BTreeMap::new();
        for option in tool.options() {
            for flag in option.flags {
                let argument = match option.kind {
                    Kind::Flag | Kind::ClearLabel => false,
                    // The words of an entry tell.
                    Kind::Choice(entries) => entries.iter().any(|(words, _)| {
                        words.first() == Some(flag) && words.len() == 2
                            || words
                                .first()
                                .is_some_and(|word| word.starts_with(&format!("{flag}=")))
                    }),
                    _ => true,
                };
                assert_eq!(
                    shown.insert(flag.to_string(), argument),
                    None,
                    "{flag} is there twice"
                );
            }
        }
        // These are in the help menu.
        shown.insert("-V".into(), false);
        if matches!(tool, Tool::Mkfs | Tool::Inject) {
            shown.insert("-h".into(), false);
        }
        assert_eq!(shown, accepted(tool), "{}", tool.name());
    }
}

fn find(tool: Tool, flag: &str) -> &'static Opt {
    tool.options()
        .find(|option| option.flags == [flag])
        .unwrap()
}

fn features(tool: Tool) -> &'static [&'static str] {
    let Kind::Features(names) = find(tool, "-O").kind else {
        panic!()
    };
    names
}

#[test]
fn every_feature_is_in_the_window() {
    let header = source("include/f2fs_fs.h");
    let table = between(&header, "#define INIT_FEATURE_TABLE", "{ NULL");
    let known: Vec<_> = table.lines().filter(|line| line.contains('"')).collect();
    let settable: Vec<_> = known
        .iter()
        .filter(|line| line.contains("1}"))
        .map(|line| strings(line)[0])
        .collect();
    assert!(settable.len() < known.len());
    assert_eq!(features(Tool::Mkfs), settable);

    // fsck.f2fs takes all of them, but only acts on these.
    let mount = source("fsck/mount.c");
    let tune = between(
        &mount,
        "static int tune_sb_features(struct f2fs_sb_info *sbi)",
        "\n}",
    );
    let acts_on: Vec<_> = known
        .iter()
        .filter(|line| {
            let name = line
                .split([',', '\t', ' '])
                .find(|word| word.starts_with("F2FS_FEATURE_"))
                .unwrap();
            tune.contains(&format!("c.feature & {name}"))
        })
        .map(|line| strings(line)[0])
        .collect();
    assert_eq!(features(Tool::Fsck), acts_on);
}

#[test]
fn every_encoding_is_in_the_window() {
    let library = source("lib/libf2fs.c");
    let names: Vec<_> = between(&library, "f2fs_encoding_map[] = {", "};\n\n")
        .lines()
        .filter(|line| line.contains(".name"))
        .map(|line| strings(line)[0].to_string())
        .collect();
    let flags = strings(between(&library, "encoding_flags[] = {", "};"));
    for tool in [Tool::Mkfs, Tool::Fsck] {
        let Kind::Choice(entries) = find(tool, "-C").kind else {
            panic!()
        };
        let shown: Vec<_> = entries.iter().skip(1).map(|entry| entry.0[1]).collect();
        for name in &names {
            assert!(shown.contains(&name.as_str()));
            for flag in &flags {
                assert!(
                    shown.contains(&format!("{name}:{flag}").as_str()),
                    "{name}:{flag}"
                );
            }
        }
        for entry in shown {
            let (name, with) = entry.split_once(':').unwrap_or((entry, ""));
            assert!(names.iter().any(|known| known == name));
            assert!(
                with.split(',')
                    .all(|flag| flag.is_empty() || flags.contains(&flag.trim_start_matches("no")))
            );
        }
    }
}

#[test]
fn block_sizes_are_those_of_the_format() {
    let header = source("include/f2fs_fs.h");
    let limit = |name: &str| {
        between(&header, &format!("#define {name}\t"), "\n")
            .trim()
            .parse::<u32>()
            .unwrap()
    };
    let Kind::Choice(entries) = find(Tool::Mkfs, "-b").kind else {
        panic!()
    };
    let shown: Vec<u32> = entries
        .iter()
        .skip(1)
        .map(|entry| entry.0[1].parse().unwrap())
        .collect();
    let mut wanted = vec![limit("F2FS_MIN_BLKSIZE")];
    while wanted.last() < Some(&limit("F2FS_MAX_BLKSIZE")) {
        wanted.push(wanted.last().unwrap() * 2);
    }
    assert_eq!(shown, wanted);
}

fn words(tool: Tool, flag: &str, value: Value) -> Result<String, String> {
    command::words(find(tool, flag), &value).map(|(words, _)| words.join(" "))
}

#[test]
fn values_become_words() {
    let text = |text: &str| Value::Text(text.into());
    assert_eq!(words(Tool::Mkfs, "-f", Value::Flag(true)).unwrap(), "-f");
    assert_eq!(words(Tool::Mkfs, "-f", Value::Flag(false)).unwrap(), "");
    assert_eq!(
        words(Tool::Mkfs, "-l", text("한글 이름")).unwrap(),
        "-l 한글 이름"
    );
    assert_eq!(words(Tool::Mkfs, "-l", text("")).unwrap(), "");
    assert_eq!(
        words(Tool::Fsck, "--fault_type", text("5")).unwrap(),
        "--fault_type=5"
    );
    assert_eq!(
        words(Tool::Fsck, "-O", Value::Features(vec![true, true])).unwrap(),
        "-O encrypt,casefold"
    );
    let files = Value::Files(vec!["b.img".into(), "D:/c.img@c.img".into()]);
    assert_eq!(
        words(Tool::Mkfs, "-c", files).unwrap(),
        "-c b.img -c D:/c.img@c.img"
    );
    let sectors = tool_sectors();
    assert_eq!(
        command::words(sectors, &text("409600")).unwrap(),
        (vec![], Some("409600".into()))
    );

    for (flag, good, bad) in [
        ("-s", &["4", "0"][..], &["4a", "-1", "4 ", "2147483648"][..]),
        ("-o", &["7.5", "5"], &["5%", "7,5", "-1", "."]),
        (
            "-T",
            &["1700000000", "0x65000000", "0", "18446744073709551615"],
            &["0x", "010", "now", "18446744073709551616"],
        ),
        (
            "-R",
            &["0:0", "1000:4294967295"],
            &["root", "0", "0:", ":0", "1:4294967296"],
        ),
    ] {
        for value in good {
            assert!(
                words(Tool::Mkfs, flag, text(value)).is_ok(),
                "{flag} {value}"
            );
        }
        for value in bad {
            assert!(
                words(Tool::Mkfs, flag, text(value)).is_err(),
                "{flag} {value}"
            );
        }
    }
}

fn tool_sectors() -> &'static Opt {
    Tool::Mkfs
        .options()
        .find(|option| matches!(option.kind, Kind::Sectors))
        .unwrap()
}

#[test]
fn quoting_and_splitting() {
    for (word, quoted) in [
        ("disk.img", "disk.img"),
        ("", "\"\""),
        ("my disk.img", "\"my disk.img\""),
        ("a\\", "a\\"),
        ("a b\\", "\"a b\\\\\""),
        ("a\\b c", "\"a\\b c\""),
        ("say \"x\"", "\"say \\\"x\\\"\""),
        ("a\\\"", "\"a\\\\\\\"\""),
    ] {
        assert_eq!(command::quote(word), quoted);
    }
    assert_eq!(
        command::split("  -l \"my label\"  -O x \"\" "),
        ["-l", "my label", "-O", "x", ""]
    );
    assert!(command::split("  ").is_empty());
}

#[test]
fn output_looks_like_in_a_console() {
    assert_eq!(readable(b"a\nb\r\nc\0d"), "a\r\nb\r\nc d");
    assert_eq!(readable(b"/file\x1b[2K\r/other: 5\n"), "/other: 5\r\n");
    assert_eq!(
        readable(b"\r [ - ] 1\r [ * ] 2\nend\r\n"),
        " [ * ] 2\r\nend\r\n"
    );
    assert_eq!(readable("가\n\u{fe}".as_bytes()), "가\r\n\u{fe}");
    assert_eq!(readable(b"\xff\n"), "\u{fffd}\r\n");
}

#[test]
fn sizes() {
    assert_eq!(image::bytes("1024", 1 << 20), Some(1 << 30));
    assert_eq!(image::bytes(" 1.5 ", 1 << 30), Some(3 << 29));
    assert_eq!(image::bytes("0.0001", 1 << 20), None);
    for bad in [
        "",
        "0",
        "-1",
        "1.",
        ".5",
        "1e3",
        "x",
        "99999999999999999999",
        "+1",
    ] {
        assert_eq!(image::bytes(bad, 1 << 20), None, "{bad}");
    }
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let folder = std::env::temp_dir().join(format!("f2fs-gui-{name}-{}", std::process::id()));
        fs::create_dir(&folder).unwrap();
        Folder(folder)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn new_images_do_not_replace_files() {
    let folder = Folder::new("new");
    let path = folder.0.join("new.img");
    image::create(&path, 5 << 30).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().len(), 5 << 30);
    fs::write(folder.0.join("old.img"), "old").unwrap();
    assert!(image::create(&folder.0.join("old.img"), 512).is_err());
    assert_eq!(fs::read(folder.0.join("old.img")).unwrap(), b"old");
}

#[test]
fn tools_run_in_the_folder_of_the_image() {
    let folder = Folder::new("place");
    let path = |name: &str| folder.0.join(name).to_str().unwrap().to_string();
    assert_eq!(
        command::place(&path("a b.img")),
        (Some(folder.0.clone()), "a b.img".into())
    );
    // Nothing that may be a device loses a part of its name.
    for name in [
        r"\\.\PhysicalDrive99",
        r"\\?\Volume{0}\x.img",
        r"\\?\C:\x.img",
        r"\\.\C:",
        "C:",
        r"C:\",
        "NUL",
        &path("a.img:stream"),
        &path("-a.img"),
        &path("missing\\a.img"),
    ] {
        assert_eq!(command::place(name), (None, name.to_string()));
    }

    let file = folder.0.join("b.img");
    assert_eq!(command::additional(&file, Some(&folder.0), false), "b.img");
    assert_eq!(
        command::additional(&file, Some(&folder.0), true),
        "b.img@b.img"
    );
    assert_eq!(
        command::additional(Path::new(r"D:\x\b.img"), Some(&folder.0), true),
        "D:/x/b.img@b.img"
    );
}

#[test]
fn values_of_the_other_tools() {
    let text = |text: &str| Value::Text(text.into());
    for (tool, flag, good, bad) in [
        (
            Tool::Dump,
            "-i",
            &["5", "0x1f", "0"][..],
            &["1f", "0X1f", "010", "-1", "0x", " 5"][..],
        ),
        (
            Tool::Dump,
            "-n",
            &["0~-1", "3~20"],
            &["3", "3~", "~20", "3~-2", "-1~5", "0x1~2"],
        ),
        (
            Tool::Inject,
            "--val",
            &["-1", "0xffffffff", "7"],
            &["--1", "x", "-", "-0x"],
        ),
    ] {
        for value in good {
            assert!(words(tool, flag, text(value)).is_ok(), "{flag} {value}");
        }
        for value in bad {
            assert!(words(tool, flag, text(value)).is_err(), "{flag} {value}");
        }
    }
    let folder = text(" \"C:\\my files\" ");
    assert_eq!(words(Tool::Sload, "-f", folder).unwrap(), "-f C:\\my files");
    assert_eq!(words(Tool::Dump, "-o", text(" ")).unwrap(), "");

    // The label comes after the image, and an empty one is not the same as none.
    let mut options = Tool::Label.options();
    let (label, clear) = (options.next().unwrap(), options.next().unwrap());
    let after = |option, value| command::words(option, &value).unwrap().1;
    assert_eq!(after(label, text("")), None);
    assert_eq!(after(label, text("My label")), Some("My label".into()));
    assert_eq!(after(clear, Value::Flag(false)), None);
    assert_eq!(after(clear, Value::Flag(true)), Some("".into()));
}

#[test]
fn images_only_grow() {
    let folder = Folder::new("grow");
    let path = folder.0.join("a.img");
    fs::write(&path, "some data").unwrap();
    image::enlarge(&path, 5 << 20).unwrap();
    assert_eq!(fs::metadata(&path).unwrap().len(), 5 << 20);
    assert_eq!(&fs::read(&path).unwrap()[..9], b"some data");
    assert!(image::enlarge(&path, 5 << 20).is_err());
    assert!(image::enlarge(&path, 1 << 20).is_err());
    assert_eq!(fs::metadata(&path).unwrap().len(), 5 << 20);
    assert!(image::enlarge(&folder.0.join("missing.img"), 512).is_err());
    assert!(!folder.0.join("missing.img").exists());
}

/// The strings of a C source as they are written there, with neighbours joined
fn literals(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut current: Option<String> = None;
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let quoted = |quote: char| {
            let mut escaped = false;
            1 + rest[1..]
                .find(|letter| {
                    let end = letter == quote && !escaped;
                    escaped = letter == '\\' && !escaped;
                    end
                })
                .unwrap()
        };
        let mut length = first.len_utf8();
        if rest.starts_with("/*") {
            length = rest.find("*/").unwrap() + 2;
        } else if rest.starts_with("//") {
            length = rest.find('\n').unwrap_or(rest.len());
        } else if first == '"' {
            length = quoted('"') + 1;
            current
                .get_or_insert_default()
                .push_str(&rest[1..length - 1]);
        } else if first.is_ascii_alphanumeric() || first == '_' {
            length = rest
                .find(|letter: char| !letter.is_ascii_alphanumeric() && letter != '_')
                .unwrap_or(rest.len());
            match (&mut current, &rest[..length]) {
                (Some(text), "PRIu64") => text.push_str("llu"),
                (Some(text), "PRIx64") => text.push_str("llx"),
                (Some(text), "PRId64") => text.push_str("lld"),
                (Some(text), "PRIu32") => text.push('u'),
                (Some(text), "PRENTPOS") => text.push_str("%s %d"),
                // Nothing in the build for Windows
                (Some(_), "THOUSANDS") => (),
                _ => found.extend(current.take()),
            }
        } else if !first.is_whitespace() && !rest.starts_with("\\\n") {
            if first == '\'' {
                length = quoted('\'') + 1;
            }
            found.extend(current.take());
        }
        rest = &rest[length..];
    }
    found.extend(current);
    found
}

/// The values that printf() fills in
fn values(format: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = format;
    while let Some(start) = rest.find('%') {
        let end = start
            + 2
            + rest[start + 1..]
                .find(|c| "%diouxXcsfgp".contains(c))
                .unwrap();
        found.push(rest[start..end].replace('~', ""));
        rest = &rest[end..];
    }
    found.retain(|value| value != "%%");
    found
}

/// Whether the Korean messages belong to messages that the tools still have
#[test]
fn korean_messages_fit_the_sources() {
    let top = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut sources = BTreeSet::new();
    for folder in ["fsck", "include", "lib", "mkfs", "win32"] {
        for entry in fs::read_dir(top.join(folder)).unwrap() {
            let name = entry.unwrap().file_name().into_string().unwrap();
            if name != "korean.c" && (name.ends_with(".c") || name.ends_with(".h")) {
                sources.extend(literals(&source(&format!("{folder}/{name}"))));
            }
        }
    }
    let korean = source("win32/korean.c");
    let table = |name: &str| {
        let texts = literals(between(&korean, &format!("{name}[][2] = {{"), "\n};"));
        assert!(texts.len() > 20 && texts.len() % 2 == 0);
        texts
            .chunks(2)
            .map(|pair| (pair[0].clone(), pair[1].clone()))
            .collect::<Vec<_>>()
    };
    let messages = table("messages");
    let mut seen = BTreeSet::new();
    for (english, korean) in &messages {
        assert!(seen.insert(english), "twice: {english}");
        // What the macros for messages add
        let known = ["", "[%s:%d] ", "[%s:%4d] ", " --> ", "[ERROR] %s:%d:%s:: "]
            .iter()
            .filter_map(|start| english.strip_prefix(start))
            .any(|text| {
                sources.contains(text)
                    || text
                        .strip_suffix("\\n")
                        .is_some_and(|text| sources.contains(text))
            });
        assert!(known, "not in the sources: {english}");
        assert_eq!(values(english), values(korean), "{english}");
        for end in ["\\n", "[Y/N] ", "[y/n]"] {
            assert_eq!(english.ends_with(end), korean.ends_with(end), "{english}");
        }
        if korean.contains("%~") {
            assert!(values(korean).len() <= 2 && values(korean).iter().all(|value| value == "%s"));
        }
    }
    for (english, _) in table("words") {
        assert!(sources.contains(&english), "not in the sources: {english}");
    }
    // The window looks for these in both languages.
    for text in [USAGE, NOT_DUMPED, NOT_LOADED] {
        let escape = |text: &str| text.replace('\n', "\\n").replace('\t', "\\t");
        let (english, korean) = (escape(text.0), escape(text.1));
        let found = messages
            .iter()
            .filter(|message| message.0.starts_with(&english));
        assert!(found.clone().count() > 0, "{english}");
        for message in found {
            assert!(message.1.starts_with(&korean), "{}", message.1);
        }
    }
}
