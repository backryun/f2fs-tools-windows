//! Every option of the tools: how the window shows it, and what it adds to the
//! command line. The tests compare this with the C sources.
//
// This program is free software; you can redistribute it and/or modify
// it under the terms of the GNU General Public License version 2 as
// published by the Free Software Foundation.

use crate::tools;
use std::sync::atomic::{AtomicBool, Ordering};

static KOREAN: AtomicBool = AtomicBool::new(false);

pub fn use_korean(korean: bool) {
    KOREAN.store(korean, Ordering::Relaxed);
}

pub fn is_korean() -> bool {
    KOREAN.load(Ordering::Relaxed)
}

/// A text in English and Korean
#[derive(Clone, Copy)]
pub struct Text(pub &'static str, pub &'static str);

impl Text {
    pub fn get(self) -> &'static str {
        if is_korean() { self.1 } else { self.0 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Mkfs,
    Fsck,
    Dump,
    Resize,
    Defrag,
    Sload,
    Label,
    Inject,
}

/// In the order of the tabs
pub const TOOLS: [Tool; 8] = [
    Tool::Mkfs,
    Tool::Fsck,
    Tool::Dump,
    Tool::Sload,
    Tool::Resize,
    Tool::Defrag,
    Tool::Label,
    Tool::Inject,
];

/// What a field takes. The tools read numbers with atoi(), which turns a typing
/// mistake into another number without a word.
#[derive(Clone, Copy)]
pub enum Rule {
    Any,
    Number,
    /// Also needs 64 bits
    Large,
    Decimal,
    Time,
    Owner,
    /// Decimal, or hexadecimal with 0x
    Hex,
    /// The same, and it may be negative
    Signed,
    /// From one number to another, where -1 is the end
    Range,
}

pub enum Kind {
    Flag,
    Field(Rule),
    /// The arguments of each entry. The first one adds none.
    Choice(&'static [(&'static [&'static str], Text)]),
    /// Names that are joined with commas
    Features(&'static [&'static str]),
    Files,
    /// A field with a button to choose a folder
    Folder,
    // These are given after the image and not as options.
    Sectors,
    Label,
    ClearLabel,
}

pub struct Opt {
    /// As in the usage text. More than one if a choice stands for several.
    pub flags: &'static [&'static str],
    pub label: Text,
    pub tip: Text,
    pub kind: Kind,
    /// Why it cannot work with image files on Windows
    pub missing: Option<Text>,
}

pub struct Section {
    pub title: Text,
    pub column: usize,
    pub options: &'static [Opt],
}

pub const fn opt(flags: &'static [&'static str], label: Text, kind: Kind, tip: Text) -> Opt {
    Opt {
        flags,
        label,
        tip,
        kind,
        missing: None,
    }
}

pub const fn missing(flags: &'static [&'static str], label: Text, kind: Kind, why: Text) -> Opt {
    Opt {
        flags,
        label,
        tip: why,
        kind,
        missing: Some(why),
    }
}

const DEFAULT: Text = Text("Default", "기본값");
pub const NOT_ON_WINDOWS: Text = Text("not on Windows", "Windows 불가");
const ZONED_ONLY: Text = Text("zoned disks only", "존 방식 디스크 전용");

const ENCODING: &[(&[&str], Text)] = &[
    (&[], Text("Off", "사용 안 함")),
    (&["-C", "utf8"], Text("utf8", "utf8")),
    (&["-C", "utf8:strict"], Text("utf8, strict", "utf8, strict")),
    (
        &["-C", "utf8:hashonly"],
        Text("utf8, hashonly", "utf8, hashonly"),
    ),
    (
        &["-C", "utf8:nohashonly"],
        Text("utf8, nohashonly", "utf8, nohashonly"),
    ),
    (
        &["-C", "utf8:strict,hashonly"],
        Text("utf8, strict, hashonly", "utf8, strict, hashonly"),
    ),
    (
        &["-C", "utf8:strict,nohashonly"],
        Text("utf8, strict, nohashonly", "utf8, strict, nohashonly"),
    ),
];

pub const MKFS: &[Section] = &[
    Section {
        title: Text("Volume", "볼륨"),
        column: 0,
        options: &[
            opt(
                &["-l"],
                Text("Volume label", "볼륨 이름"),
                Kind::Field(Rule::Any),
                Text("Name of the volume.", "볼륨의 이름입니다."),
            ),
            opt(
                &["-U"],
                Text("UUID", "UUID"),
                Kind::Field(Rule::Any),
                Text(
                    "Empty: a random one. Otherwise 01234567-89ab-cdef-0123-456789abcdef.",
                    "비워 두면 임의로 만듭니다. 직접 쓰려면 01234567-89ab-cdef-0123-456789abcdef 형식입니다.",
                ),
            ),
            opt(
                &["-b"],
                Text("Block size", "블록 크기"),
                Kind::Choice(&[
                    (&[], Text("Default (4096)", "기본값 (4096)")),
                    (&["-b", "4096"], Text("4096", "4096")),
                    (&["-b", "8192"], Text("8192", "8192")),
                    (&["-b", "16384"], Text("16384", "16384")),
                ]),
                Text(
                    "Linux only mounts a volume whose block size is the page size of that system.",
                    "Linux는 블록 크기가 그 시스템의 페이지 크기와 같은 볼륨만 마운트합니다.",
                ),
            ),
            opt(
                &[],
                Text("Number of sectors", "섹터 수"),
                Kind::Sectors,
                Text(
                    "Size of the filesystem. Empty: the whole file.",
                    "파일 시스템의 크기입니다. 비워 두면 파일 전체를 씁니다.",
                ),
            ),
            opt(
                &["-w"],
                Text("Sector size", "섹터 크기"),
                Kind::Field(Rule::Number),
                Text(
                    "Bytes per sector for the number of sectors. Empty: 512.",
                    "섹터 수를 셀 때 쓰는 섹터 하나의 바이트 수입니다. 비워 두면 512입니다.",
                ),
            ),
            opt(
                &["-R"],
                Text("Root owner", "루트 소유자"),
                Kind::Field(Rule::Owner),
                Text(
                    "User and group of the root directory as uid:gid. Empty: 0:0.",
                    "루트 폴더의 사용자와 그룹입니다. uid:gid 형식이고, 비워 두면 0:0입니다.",
                ),
            ),
        ],
    },
    Section {
        title: Text("Layout", "배치"),
        column: 0,
        options: &[
            opt(
                &["-s"],
                Text("Segments per section", "섹션당 세그먼트"),
                Kind::Field(Rule::Number),
                Text(
                    "Empty: 1. A segment has 512 blocks.",
                    "비워 두면 1입니다. 세그먼트 하나는 512블록입니다.",
                ),
            ),
            opt(
                &["-z"],
                Text("Sections per zone", "존당 섹션"),
                Kind::Field(Rule::Number),
                Text("Empty: 1.", "비워 두면 1입니다."),
            ),
            opt(
                &["-o"],
                Text("Overprovision (%)", "예비 공간 (%)"),
                Kind::Field(Rule::Decimal),
                Text(
                    "Space kept free for cleaning. Empty: chosen by mkfs.f2fs.",
                    "정리 작업에 쓰려고 남겨 두는 공간입니다. 비워 두면 mkfs.f2fs가 정합니다.",
                ),
            ),
            missing(
                &["-Z"],
                Text("Reserved sections", "예약 섹션"),
                Kind::Field(Rule::Number),
                ZONED_ONLY,
            ),
            opt(
                &["-i"],
                Text("Extended node bitmap", "확장 노드 비트맵"),
                Kind::Flag,
                Text(
                    "Allows more files. The node ratio is 20% by default.",
                    "더 많은 파일을 담을 수 있습니다. 노드 비율은 기본 20%입니다.",
                ),
            ),
            missing(
                &["-m"],
                Text("Zoned device", "존 방식 장치"),
                Kind::Flag,
                ZONED_ONLY,
            ),
        ],
    },
    Section {
        title: Text("File types", "파일 종류"),
        column: 0,
        options: &[
            opt(
                &["-e"],
                Text("Cold extensions", "콜드 확장자"),
                Kind::Field(Rule::Any),
                Text(
                    "More extensions of files that rarely change, such as mp3,gif,mov.",
                    "거의 바뀌지 않는 파일의 확장자를 더합니다. 예: mp3,gif,mov",
                ),
            ),
            opt(
                &["-E"],
                Text("Hot extensions", "핫 확장자"),
                Kind::Field(Rule::Any),
                Text(
                    "More extensions of files that often change, such as db.",
                    "자주 바뀌는 파일의 확장자를 더합니다. 예: db",
                ),
            ),
        ],
    },
    Section {
        title: Text("Features (-O)", "기능 (-O)"),
        column: 1,
        options: &[
            opt(
                &["-O"],
                Text("Features", "기능"),
                Kind::Features(&[
                    "encrypt",
                    "extra_attr",
                    "project_quota",
                    "inode_checksum",
                    "flexible_inline_xattr",
                    "quota",
                    "inode_crtime",
                    "lost_found",
                    "verity",
                    "sb_checksum",
                    "casefold",
                    "compression",
                    "ro",
                    "packed_ssa",
                ]),
                Text("", ""),
            ),
            opt(
                &["-C"],
                Text("Case-insensitive names", "대소문자 무시"),
                Kind::Choice(ENCODING),
                Text(
                    "Encoding for folders that ignore case, with its flags.",
                    "대소문자를 구분하지 않는 폴더에 쓸 인코딩과 그 플래그입니다.",
                ),
            ),
        ],
    },
    Section {
        title: Text("Additional files (-c)", "추가 파일 (-c)"),
        column: 1,
        options: &[opt(
            &["-c"],
            Text("Additional files", "추가 파일"),
            Kind::Files,
            Text(
                "Up to 7 more files that hold the data of the same volume. Their paths of at most 64 bytes are stored in it.",
                "같은 볼륨의 데이터를 나누어 담을 파일을 7개까지 더합니다. 최대 64바이트인 경로가 볼륨 안에 저장됩니다.",
            ),
        )],
    },
    Section {
        title: Text("Formatting", "포맷 방식"),
        column: 1,
        options: &[
            opt(
                &["-t"],
                Text("Discard old data", "이전 데이터 비우기"),
                Kind::Choice(&[
                    (&[], Text("Default (1)", "기본값 (1)")),
                    (&["-t", "1"], Text("1: discard", "1: 비움")),
                    (&["-t", "0"], Text("0: leave it", "0: 그대로 둠")),
                ]),
                Text(
                    "Zeros the old data first. A sparse file also gives its space back.",
                    "이전 데이터를 먼저 0으로 채웁니다. 스파스 파일이면 디스크 공간도 돌려줍니다.",
                ),
            ),
            opt(
                &["-T"],
                Text("Timestamp", "시각"),
                Kind::Field(Rule::Time),
                Text(
                    "Time for everything that is created, in seconds since 1970. Hexadecimal with 0x. Empty: now.",
                    "만들어지는 모든 항목의 시각이며 1970년부터 센 초입니다. 0x를 붙이면 16진수입니다. 비워 두면 현재 시각입니다.",
                ),
            ),
            opt(
                &["-d"],
                Text("Debug level", "디버그 수준"),
                Kind::Field(Rule::Number),
                Text(
                    "Empty: 0. Higher levels print more.",
                    "비워 두면 0입니다. 클수록 더 많이 출력합니다.",
                ),
            ),
            opt(
                &["-a"],
                Text("Heap allocation", "힙 할당"),
                Kind::Choice(&[
                    (&[], DEFAULT),
                    (&["-a", "1"], Text("1", "1")),
                    (&["-a", "0"], Text("0", "0")),
                ]),
                Text(
                    "Deprecated by f2fs-tools. It changes nothing any more.",
                    "f2fs-tools에서 폐기한 옵션이라 이제 아무것도 바꾸지 않습니다.",
                ),
            ),
            missing(
                &["-S"],
                Text("Sparse image size", "스파스 이미지 크기"),
                Kind::Field(Rule::Large),
                NOT_ON_WINDOWS,
            ),
            opt(
                &["-g"],
                Text("Android defaults", "Android 기본 설정"),
                Kind::Choice(&[
                    (&[], Text("Off", "사용 안 함")),
                    (&["-g", "android"], Text("android", "android")),
                ]),
                Text(
                    "Settings and features that Android uses.",
                    "Android에서 쓰는 설정과 기능을 켭니다.",
                ),
            ),
            opt(
                &["-f"],
                Text("Force overwriting", "강제로 덮어쓰기"),
                Kind::Flag,
                Text(
                    "The Windows version does not look for an existing filesystem and always overwrites.",
                    "Windows판은 기존 파일 시스템을 찾지 않고 항상 덮어씁니다.",
                ),
            ),
            opt(
                &["-r"],
                Text("Fixed checkpoint seed", "체크포인트 시드 고정"),
                Kind::Flag,
                Text(
                    "With a fixed UUID and time, the same options always give the same image.",
                    "UUID와 시각까지 고정하면 같은 옵션으로 항상 같은 이미지가 나옵니다.",
                ),
            ),
            opt(
                &["-H"],
                Text("Write hints", "쓰기 힌트"),
                Kind::Flag,
                Text(
                    "Accepted, but has no effect on Windows.",
                    "받아들이지만 Windows에서는 효과가 없습니다.",
                ),
            ),
            opt(
                &["-q"],
                Text("Quiet", "출력 줄이기"),
                Kind::Flag,
                Text("Prints almost nothing.", "거의 아무것도 출력하지 않습니다."),
            ),
        ],
    },
];

pub const FSCK: &[Section] = &[
    Section {
        title: Text("Repairing", "복구"),
        column: 0,
        options: &[
            opt(
                &["-a"],
                Text("Fix what F2FS reported", "F2FS가 보고한 문제만 복구"),
                Kind::Flag,
                Text(
                    "Only checks further, and repairs, if F2FS noted a problem in the volume.",
                    "F2FS가 볼륨에 문제를 기록해 둔 경우에만 더 검사하고 복구합니다.",
                ),
            ),
            opt(
                &["-f"],
                Text("Check and fix everything", "전체 검사 및 복구"),
                Kind::Flag,
                Text("Repairs without asking.", "묻지 않고 복구합니다."),
            ),
            opt(
                &["-y"],
                Text("Fix all the time", "항상 복구"),
                Kind::Flag,
                Text("The same as -f.", "-f와 같습니다."),
            ),
            opt(
                &["-N"],
                Text("Answer No", "모두 아니요로 답하기"),
                Kind::Flag,
                Text(
                    "Asks nothing and takes No as the answer.",
                    "묻지 않고 모두 \"아니요\"로 처리합니다.",
                ),
            ),
            opt(
                &["--dry-run"],
                Text("Dry run", "모의 실행"),
                Kind::Flag,
                Text(
                    "Does not really repair anything.",
                    "실제로는 아무것도 복구하지 않습니다.",
                ),
            ),
            opt(
                &["-p"],
                Text("Preen mode", "간이 검사(preen)"),
                Kind::Choice(&[
                    (&[], Text("Off", "사용 안 함")),
                    (&["-p", "0"], Text("0: same as -a", "0: -a와 같음")),
                    (
                        &["-p", "1"],
                        Text("1: check metadata", "1: 메타데이터 검사"),
                    ),
                    (
                        &["-p", "2"],
                        Text("2: 0, less for old kernels", "2: 0에서 옛 커널용 검사 생략"),
                    ),
                ]),
                Text(
                    "Short checks for use at system start.",
                    "시스템을 시작할 때 쓰는 짧은 검사입니다.",
                ),
            ),
            opt(
                &["-q"],
                Text("Preserve quota limits", "쿼터 제한 유지"),
                Kind::Choice(&[
                    (&[], DEFAULT),
                    (&["-q", "1"], Text("1: preserve", "1: 유지")),
                    (&["-q", "0"], Text("0: do not", "0: 유지 안 함")),
                ]),
                Text(
                    "Whether the limits stay when quota files are rebuilt.",
                    "쿼터 파일을 다시 만들 때 제한 값을 남길지 정합니다.",
                ),
            ),
        ],
    },
    Section {
        title: Text("Output", "출력"),
        column: 0,
        options: &[
            opt(
                &["-l"],
                Text("Superblock, checkpoint", "슈퍼블록, 체크포인트"),
                Kind::Flag,
                Text("Shows the fields of both.", "두 구조의 필드를 보여 줍니다."),
            ),
            opt(
                &["-t"],
                Text("Directory tree", "폴더 트리"),
                Kind::Flag,
                Text(
                    "Shows all folders and files.",
                    "모든 폴더와 파일을 보여 줍니다.",
                ),
            ),
            opt(
                &["-M"],
                Text("File map", "파일 맵"),
                Kind::Flag,
                Text(
                    "Shows where the data of the files is.",
                    "파일 데이터의 위치를 보여 줍니다.",
                ),
            ),
            opt(
                &["-d"],
                Text("Debug level", "디버그 수준"),
                Kind::Field(Rule::Number),
                Text(
                    "Empty: 0. Higher levels print more.",
                    "비워 두면 0입니다. 클수록 더 많이 출력합니다.",
                ),
            ),
        ],
    },
    Section {
        title: Text("Changing the volume", "볼륨 설정 바꾸기"),
        column: 1,
        options: &[
            opt(
                &["-O"],
                Text("Features", "기능"),
                Kind::Features(&["encrypt", "casefold"]),
                Text("", ""),
            ),
            opt(
                &["-C"],
                Text("Case-insensitive names", "대소문자 무시"),
                Kind::Choice(ENCODING),
                Text(
                    "Turns on folders that ignore case in an existing volume.",
                    "이미 있는 볼륨에 대소문자를 구분하지 않는 폴더 기능을 켭니다.",
                ),
            ),
            opt(
                &["--nolinear-lookup"],
                Text("Linear lookup", "순차 이름 검색"),
                Kind::Choice(&[
                    (&[], DEFAULT),
                    (&["--nolinear-lookup=0"], Text("Turn on (=0)", "켜기 (=0)")),
                    (&["--nolinear-lookup=1"], Text("Turn off (=1)", "끄기 (=1)")),
                ]),
                Text(
                    "Search of a folder that ignores case if a name is not found by its hash.",
                    "대소문자를 구분하지 않는 폴더에서 해시로 이름을 못 찾으면 차례로 찾는 기능입니다.",
                ),
            ),
        ],
    },
    Section {
        title: Text("Running", "실행 방식"),
        column: 1,
        options: &[
            opt(
                &["-c"],
                Text("Cache entries", "캐시 항목 수"),
                Kind::Field(Rule::Number),
                Text(
                    "Empty: 0, no cache.",
                    "비워 두면 0이고 캐시를 쓰지 않습니다.",
                ),
            ),
            opt(
                &["-m"],
                Text("Cache hash collisions", "캐시 해시 충돌"),
                Kind::Field(Rule::Number),
                Text(
                    "The most that are allowed. Empty: 16.",
                    "허용할 최대 횟수입니다. 비워 두면 16입니다.",
                ),
            ),
            opt(
                &["--no-kernel-check", "--kernel-check"],
                Text("Kernel check", "커널 확인"),
                Kind::Choice(&[
                    (&[], DEFAULT),
                    (&["--no-kernel-check"], Text("Skip", "건너뛰기")),
                    (&["--kernel-check"], Text("Check", "확인")),
                ]),
                Text(
                    "Whether to check fully after a change of the kernel version.",
                    "커널 버전이 바뀌었을 때 전체 검사를 할지 정합니다.",
                ),
            ),
            opt(
                &["-g"],
                Text("Android defaults", "Android 기본 설정"),
                Kind::Choice(&[
                    (&[], Text("Off", "사용 안 함")),
                    (&["-g", "android"], Text("android", "android")),
                ]),
                Text(
                    "Settings that Android uses, among them -a.",
                    "-a를 포함해 Android에서 쓰는 설정을 켭니다.",
                ),
            ),
            opt(
                &["--debug-cache"],
                Text("Debug the cache", "캐시 디버그"),
                Kind::Flag,
                Text(
                    "Prints what the cache does. Needs cache entries.",
                    "캐시 동작을 출력합니다. 캐시 항목 수를 정해야 합니다.",
                ),
            ),
            opt(
                &["-H"],
                Text("Write hints", "쓰기 힌트"),
                Kind::Flag,
                Text(
                    "Accepted, but has no effect on Windows.",
                    "받아들이지만 Windows에서는 효과가 없습니다.",
                ),
            ),
            missing(
                &["-S"],
                Text("Sparse mode", "스파스 모드"),
                Kind::Flag,
                NOT_ON_WINDOWS,
            ),
        ],
    },
    Section {
        title: Text("Fault injection", "오류 주입"),
        column: 1,
        options: &[
            opt(
                &["--fault_injection"],
                Text("Rate", "주기"),
                Kind::Field(Rule::Number),
                Text(
                    "Pretends that one of this many checks fails, to test fsck.f2fs itself. At least 2.",
                    "이 횟수마다 한 번씩 검사가 실패한 것처럼 만들어 fsck.f2fs를 시험합니다. 2 이상입니다.",
                ),
            ),
            opt(
                &["--fault_type"],
                Text("Types", "종류"),
                Kind::Field(Rule::Number),
                Text(
                    "Sum of: 1 segment type, 2 summary type, 4 summary entry, 8 NAT entry, 16 node block, 32 xattr entry, 64 compression, 128 inode, 256 dentry block, 512 data block, 1024 quota. Empty: all.",
                    "다음 값의 합입니다. 1 세그먼트 종류, 2 요약 종류, 4 요약 항목, 8 NAT 항목, 16 노드 블록, 32 xattr 항목, 64 압축, 128 inode, 256 dentry 블록, 512 데이터 블록, 1024 쿼터. 비워 두면 전부입니다.",
                ),
            ),
        ],
    },
];

impl Tool {
    /// The name of the program
    pub fn name(self) -> &'static str {
        match self {
            Tool::Mkfs => "mkfs.f2fs",
            Tool::Fsck => "fsck.f2fs",
            Tool::Dump => "dump.f2fs",
            Tool::Resize => "resize.f2fs",
            Tool::Defrag => "defrag.f2fs",
            Tool::Sload => "sload.f2fs",
            Tool::Label => "f2fslabel",
            Tool::Inject => "inject.f2fs",
        }
    }

    /// What it does, on its tab
    pub fn title(self) -> Text {
        match self {
            Tool::Mkfs => Text("Format (mkfs)", "포맷 (mkfs)"),
            Tool::Fsck => Text("Check (fsck)", "검사 (fsck)"),
            Tool::Dump => Text("Extract (dump)", "꺼내기 (dump)"),
            Tool::Resize => Text("Resize (resize)", "크기 (resize)"),
            Tool::Defrag => Text("Move blocks (defrag)", "블록 이동 (defrag)"),
            Tool::Sload => Text("Load (sload)", "넣기 (sload)"),
            Tool::Label => Text("Label (f2fslabel)", "이름 (f2fslabel)"),
            Tool::Inject => Text("Break (inject)", "고장 내기 (inject)"),
        }
    }

    /// The button that starts it
    pub fn action(self) -> Text {
        match self {
            Tool::Mkfs => Text("Format", "포맷"),
            Tool::Fsck => Text("Run check", "검사 실행"),
            Tool::Dump => Text("Extract", "꺼내기"),
            Tool::Resize => Text("Resize", "크기 바꾸기"),
            Tool::Defrag => Text("Move blocks", "블록 옮기기"),
            Tool::Sload => Text("Load files", "파일 넣기"),
            Tool::Label => Text("Show or change", "보기 또는 바꾸기"),
            Tool::Inject => Text("Break it", "고장 내기"),
        }
    }

    pub fn sections(self) -> &'static [Section] {
        match self {
            Tool::Mkfs => MKFS,
            Tool::Fsck => FSCK,
            Tool::Dump => tools::DUMP,
            Tool::Resize => tools::RESIZE,
            Tool::Defrag => tools::DEFRAG,
            Tool::Sload => tools::SLOAD,
            Tool::Label => tools::LABEL,
            Tool::Inject => tools::INJECT,
        }
    }

    #[cfg(test)]
    pub fn options(self) -> impl Iterator<Item = &'static Opt> {
        self.sections().iter().flat_map(|section| section.options)
    }
}

impl Opt {
    /// The label with the option as it is written on the command line
    pub fn title(&self) -> String {
        let mut title = self.label.get().to_string();
        if let Some(flag) = self.flags.first() {
            // A pair of options needs one name.
            title += &format!(" ({})", flag.replacen("--no-", "--[no-]", 1));
        }
        if let Some(why) = self.missing {
            title += &format!(", {}", why.get());
        }
        title
    }
}
