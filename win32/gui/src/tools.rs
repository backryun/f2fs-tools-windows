//! The options of the tools other than mkfs.f2fs and fsck.f2fs
//
// This program is free software; you can redistribute it and/or modify
// it under the terms of the GNU General Public License version 2 as
// published by the Free Software Foundation.

use crate::options::{Kind, NOT_ON_WINDOWS, Rule, Section, Text, missing, opt};

const ANDROID_ONLY: Text = Text("Android builds only", "Android 빌드 전용");
const NO_COMPRESSION: Text = Text("no LZ4 or LZO here", "LZ4, LZO 미포함");

const DEBUG_TIP: Text = Text(
    "Empty: 0. Higher levels print more.",
    "비워 두면 0입니다. 클수록 더 많이 출력합니다.",
);
const HINT_TIP: Text = Text(
    "Accepted, but has no effect on Windows.",
    "받아들이지만 Windows에서는 효과가 없습니다.",
);
const ALL_TIP: Text = Text(
    "First and last number, such as 3~20. 0~-1 is everything. Writes the file into the folder of the image.",
    "처음과 끝 번호입니다. 예: 3~20. 0~-1은 전체입니다. 결과 파일은 이미지가 있는 폴더에 만듭니다.",
);

pub const DUMP: &[Section] = &[
    Section {
        title: Text("Taking files out", "파일 꺼내기"),
        column: 0,
        options: &[
            opt(
                &["-o"],
                Text("Target folder", "꺼낼 폴더"),
                Kind::Folder,
                Text(
                    "Empty: lost_found next to the image. Files that are there already are overwritten.",
                    "비워 두면 이미지 옆의 lost_found입니다. 이미 있는 파일은 덮어씁니다.",
                ),
            ),
            opt(
                &["-i"],
                Text("Inode number", "inode 번호"),
                Kind::Field(Rule::Hex),
                Text(
                    "A file or a folder, as the directory tree of fsck.f2fs shows it. Hexadecimal with 0x.",
                    "꺼낼 파일이나 폴더입니다. fsck.f2fs의 폴더 트리에 나옵니다. 16진수는 0x를 붙입니다.",
                ),
            ),
            opt(
                &["-r"],
                Text("From the root folder", "루트 폴더 전체"),
                Kind::Flag,
                Text("Everything in the volume.", "볼륨의 모든 파일입니다."),
            ),
            opt(
                &["-f"],
                Text("Do not ask", "묻지 않기"),
                Kind::Flag,
                Text("Takes files out without a question.", "묻지 않고 꺼냅니다."),
            ),
            opt(
                &["-y"],
                Text("Answer Yes", "모두 예로 답하기"),
                Kind::Flag,
                Text("The same as -f.", "-f와 같습니다."),
            ),
            opt(
                &["-N"],
                Text("Answer No", "모두 아니요로 답하기"),
                Kind::Flag,
                Text(
                    "Only shows information and takes nothing out.",
                    "정보만 보여 주고 파일은 꺼내지 않습니다.",
                ),
            ),
            opt(
                &["-L"],
                Text("Keep links", "링크 유지"),
                Kind::Flag,
                Text(
                    "Makes symbolic links of WSL. Without this, a link becomes a file with its target as text.",
                    "WSL의 심볼릭 링크로 만듭니다. 끄면 대상 경로가 적힌 파일이 됩니다.",
                ),
            ),
            opt(
                &["-P"],
                Text("Keep owner and mode", "소유자와 권한 유지"),
                Kind::Flag,
                Text(
                    "Stores them in the attributes that WSL uses, where sload.f2fs finds them again.",
                    "WSL이 쓰는 특성에 저장하며, sload.f2fs가 다시 읽을 수 있습니다.",
                ),
            ),
        ],
    },
    Section {
        title: Text("Showing metadata", "메타데이터 보기"),
        column: 1,
        options: &[
            opt(
                &["-b"],
                Text("Block address", "블록 주소"),
                Kind::Field(Rule::Hex),
                Text(
                    "Shows what a block belongs to.",
                    "블록이 어디에 속하는지 보여 줍니다.",
                ),
            ),
            opt(
                &["-I"],
                Text("Scan for inode", "inode 전체 검색"),
                Kind::Field(Rule::Hex),
                Text(
                    "Finds all versions of an inode in the whole image.",
                    "이미지 전체에서 한 inode의 모든 버전을 찾습니다.",
                ),
            ),
            opt(
                &["-n"],
                Text("NAT to dump_nat", "NAT을 dump_nat으로"),
                Kind::Field(Rule::Range),
                ALL_TIP,
            ),
            opt(
                &["-s"],
                Text("SIT to dump_sit", "SIT를 dump_sit으로"),
                Kind::Field(Rule::Range),
                ALL_TIP,
            ),
            opt(
                &["-a"],
                Text("SSA to dump_ssa", "SSA를 dump_ssa로"),
                Kind::Field(Rule::Range),
                ALL_TIP,
            ),
            opt(
                &["-M"],
                Text("Block map", "블록 맵"),
                Kind::Flag,
                Text(
                    "Shows where the data of the inode is.",
                    "inode의 데이터가 있는 블록을 보여 줍니다.",
                ),
            ),
        ],
    },
    Section {
        title: Text("Running", "실행 방식"),
        column: 1,
        options: &[
            opt(
                &["-d"],
                Text("Debug level", "디버그 수준"),
                Kind::Field(Rule::Number),
                DEBUG_TIP,
            ),
            missing(
                &["-S"],
                Text("Sparse mode", "스파스 모드"),
                Kind::Flag,
                NOT_ON_WINDOWS,
            ),
        ],
    },
];

pub const RESIZE: &[Section] = &[
    Section {
        title: Text("Volume size", "볼륨 크기"),
        column: 0,
        options: &[
            opt(
                &["-t"],
                Text("Target sectors", "목표 섹터 수"),
                Kind::Field(Rule::Hex),
                Text(
                    "New size in sectors of 512 bytes. Empty: the size of the image file.",
                    "512바이트 섹터로 센 새 크기입니다. 비워 두면 이미지 파일 크기에 맞춥니다.",
                ),
            ),
            opt(
                &["-o"],
                Text("Overprovision (%)", "예비 공간 (%)"),
                Kind::Field(Rule::Decimal),
                Text(
                    "Space kept free for cleaning. Empty: chosen by resize.f2fs.",
                    "정리 작업에 쓰려고 남겨 두는 공간입니다. 비워 두면 resize.f2fs가 정합니다.",
                ),
            ),
            opt(
                &["-s"],
                Text("Safe resize", "안전 모드"),
                Kind::Flag,
                Text(
                    "Leaves the metadata where it is. Needed to make a volume smaller.",
                    "메타데이터의 위치를 바꾸지 않습니다. 볼륨을 줄이려면 필요합니다.",
                ),
            ),
        ],
    },
    Section {
        title: Text("Running", "실행 방식"),
        column: 1,
        options: &[
            opt(
                &["-g"],
                Text("Android defaults", "Android 기본 설정"),
                Kind::Choice(&[
                    (&[], Text("Off", "사용 안 함")),
                    (&["-g", "android"], Text("android", "android")),
                ]),
                Text(
                    "Settings that Android uses, among them -F.",
                    "-F를 포함해 Android에서 쓰는 설정을 켭니다.",
                ),
            ),
            opt(
                &["-d"],
                Text("Debug level", "디버그 수준"),
                Kind::Field(Rule::Number),
                DEBUG_TIP,
            ),
            opt(
                &["-F"],
                Text("Do not ask", "묻지 않기"),
                Kind::Flag,
                Text("Resizes without a question.", "묻지 않고 크기를 바꿉니다."),
            ),
            opt(
                &["-f"],
                Text("Ignore errors", "오류 무시"),
                Kind::Flag,
                Text(
                    "Goes on after errors. Make a copy of the image first.",
                    "오류가 나도 계속합니다. 먼저 이미지를 복사해 두세요.",
                ),
            ),
            opt(
                &["-H"],
                Text("Write hints", "쓰기 힌트"),
                Kind::Flag,
                HINT_TIP,
            ),
        ],
    },
];

pub const DEFRAG: &[Section] = &[
    Section {
        title: Text("Blocks to move", "옮길 블록"),
        column: 0,
        options: &[
            opt(
                &["-s"],
                Text("Start", "시작"),
                Kind::Field(Rule::Hex),
                Text(
                    "First block address. Empty: the start of the main area.",
                    "첫 블록 주소입니다. 비워 두면 메인 영역의 처음입니다.",
                ),
            ),
            opt(
                &["-l"],
                Text("Length", "길이"),
                Kind::Field(Rule::Hex),
                Text(
                    "Number of blocks. Empty: 512, one segment.",
                    "블록 수입니다. 비워 두면 512블록(세그먼트 하나)입니다.",
                ),
            ),
            opt(
                &["-t"],
                Text("Target", "대상"),
                Kind::Field(Rule::Hex),
                Text(
                    "Block address to move them to. Empty: right after them.",
                    "옮겨 갈 블록 주소입니다. 비워 두면 바로 뒤쪽입니다.",
                ),
            ),
            opt(
                &["-i"],
                Text("Towards the start", "앞쪽으로"),
                Kind::Flag,
                Text(
                    "Looks for free blocks before the target instead of after it.",
                    "빈 블록을 대상의 뒤가 아니라 앞에서 찾습니다.",
                ),
            ),
        ],
    },
    Section {
        title: Text("Running", "실행 방식"),
        column: 1,
        options: &[
            opt(
                &["-d"],
                Text("Debug level", "디버그 수준"),
                Kind::Field(Rule::Number),
                DEBUG_TIP,
            ),
            opt(
                &["-H"],
                Text("Write hints", "쓰기 힌트"),
                Kind::Flag,
                HINT_TIP,
            ),
            missing(
                &["-S"],
                Text("Sparse mode", "스파스 모드"),
                Kind::Flag,
                NOT_ON_WINDOWS,
            ),
        ],
    },
];

pub const SLOAD: &[Section] = &[
    Section {
        title: Text("Loading files", "파일 넣기"),
        column: 0,
        options: &[
            opt(
                &["-f"],
                Text("Source folder", "원본 폴더"),
                Kind::Folder,
                Text(
                    "Its files and folders go into the root folder of the volume. What is there already stays.",
                    "이 폴더 안의 파일과 폴더를 볼륨의 루트 폴더에 넣습니다. 이미 있는 것은 그대로 둡니다.",
                ),
            ),
            opt(
                &["-T"],
                Text("Timestamp", "시각"),
                Kind::Field(Rule::Time),
                Text(
                    "Time for everything that is loaded, in seconds since 1970. Hexadecimal with 0x. Empty: that of each file.",
                    "넣는 모든 파일의 시각이며 1970년부터 센 초입니다. 0x를 붙이면 16진수입니다. 비워 두면 각 파일의 시각을 씁니다.",
                ),
            ),
            opt(
                &["-t"],
                Text("Mount point", "마운트 위치"),
                Kind::Field(Rule::Any),
                Text(
                    "Prefix of the paths in messages. Empty: /.",
                    "메시지에 나오는 경로 앞에 붙습니다. 비워 두면 /입니다.",
                ),
            ),
            opt(
                &["-P"],
                Text("Keep owners", "소유자 유지"),
                Kind::Flag,
                Text(
                    "Takes user and group from the attributes of WSL. Files without them belong to root.",
                    "WSL 특성에 있는 사용자와 그룹을 씁니다. 없는 파일은 root 소유가 됩니다.",
                ),
            ),
        ],
    },
    Section {
        title: Text("Running", "실행 방식"),
        column: 0,
        options: &[
            opt(
                &["-d"],
                Text("Debug level", "디버그 수준"),
                Kind::Field(Rule::Number),
                DEBUG_TIP,
            ),
            missing(
                &["-C"],
                Text("fs_config file", "fs_config 파일"),
                Kind::Field(Rule::Any),
                ANDROID_ONLY,
            ),
            missing(
                &["-p"],
                Text("Product folder", "제품 출력 폴더"),
                Kind::Field(Rule::Any),
                ANDROID_ONLY,
            ),
            missing(
                &["-s"],
                Text("File contexts", "file_contexts"),
                Kind::Field(Rule::Any),
                ANDROID_ONLY,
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
        title: Text("Compression", "압축"),
        column: 1,
        options: &[
            missing(
                &["-c"],
                Text("Compress", "압축 사용"),
                Kind::Flag,
                NO_COMPRESSION,
            ),
            missing(
                &["-r"],
                Text("Read-only", "읽기 전용"),
                Kind::Flag,
                NO_COMPRESSION,
            ),
            missing(
                &["-a"],
                Text("Algorithm", "알고리즘"),
                Kind::Field(Rule::Any),
                NO_COMPRESSION,
            ),
            missing(
                &["-L"],
                Text("Cluster size", "클러스터 크기"),
                Kind::Field(Rule::Number),
                NO_COMPRESSION,
            ),
            missing(
                &["-m"],
                Text("Least saving", "최소 절약"),
                Kind::Field(Rule::Number),
                NO_COMPRESSION,
            ),
            missing(
                &["-i"],
                Text("Only types", "이 확장자만"),
                Kind::Field(Rule::Any),
                NO_COMPRESSION,
            ),
            missing(
                &["-x"],
                Text("Not types", "이 확장자 제외"),
                Kind::Field(Rule::Any),
                NO_COMPRESSION,
            ),
        ],
    },
];

pub const LABEL: &[Section] = &[Section {
    title: Text("Volume label", "볼륨 이름"),
    column: 0,
    options: &[
        opt(
            &[],
            Text("New label", "새 이름"),
            Kind::Label,
            Text(
                "Empty: only show the label that the volume has.",
                "비워 두면 지금 이름을 보여 주기만 합니다.",
            ),
        ),
        opt(
            &[],
            Text("Remove the label", "이름 지우기"),
            Kind::ClearLabel,
            Text(
                "Gives the volume an empty label.",
                "볼륨의 이름을 빈 이름으로 바꿉니다.",
            ),
        ),
    ],
}];

macro_rules! copies {
    ($flag:literal) => {
        Kind::Choice(&[
            (&[], Text("Off", "사용 안 함")),
            (&[$flag, "0"], Text("0: the valid one", "0: 유효한 것")),
            (&[$flag, "1"], Text("1: the first", "1: 첫 번째")),
            (&[$flag, "2"], Text("2: the second", "2: 두 번째")),
        ])
    };
}

const PLACE_TIP: Text = Text(
    "Choose one place. Help shows the members that it has.",
    "한 곳만 고르세요. 그 곳의 멤버 이름은 도움말에 나옵니다.",
);

pub const INJECT: &[Section] = &[
    Section {
        title: Text("Where to break something", "고장 낼 곳"),
        column: 0,
        options: &[
            opt(
                &["--sb"],
                Text("Superblock", "슈퍼블록"),
                copies!("--sb"),
                PLACE_TIP,
            ),
            opt(
                &["--cp"],
                Text("Checkpoint", "체크포인트"),
                copies!("--cp"),
                PLACE_TIP,
            ),
            opt(
                &["--nat"],
                Text("NAT entry", "NAT 항목"),
                copies!("--nat"),
                PLACE_TIP,
            ),
            opt(
                &["--sit"],
                Text("SIT entry", "SIT 항목"),
                copies!("--sit"),
                PLACE_TIP,
            ),
            opt(
                &["--node"],
                Text("Node", "노드"),
                Kind::Flag,
                Text(
                    "The node of the inode number.",
                    "inode 번호로 정한 노드입니다.",
                ),
            ),
            opt(
                &["--dent"],
                Text("Folder entry", "폴더 항목"),
                Kind::Flag,
                Text(
                    "The entry that leads to the inode number.",
                    "inode 번호를 가리키는 항목입니다.",
                ),
            ),
            opt(
                &["--ssa"],
                Text("SSA entry", "SSA 항목"),
                Kind::Flag,
                Text(
                    "The entry of the block address.",
                    "블록 주소로 정한 항목입니다.",
                ),
            ),
            opt(
                &["--nid"],
                Text("Node number", "노드 번호"),
                Kind::Field(Rule::Hex),
                Text(
                    "For NAT, node and folder entries.",
                    "NAT, 노드, 폴더 항목에 씁니다.",
                ),
            ),
            opt(
                &["--blk"],
                Text("Block address", "블록 주소"),
                Kind::Field(Rule::Hex),
                Text("For SIT and SSA entries.", "SIT와 SSA 항목에 씁니다."),
            ),
        ],
    },
    Section {
        title: Text("New value", "새 값"),
        column: 1,
        options: &[
            opt(
                &["--mb"],
                Text("Member", "멤버"),
                Kind::Field(Rule::Any),
                Text(
                    "Name of the value to change, such as i_links. Help shows all of them.",
                    "바꿀 값의 이름입니다. 예: i_links. 전체 목록은 도움말에 나옵니다.",
                ),
            ),
            opt(
                &["--val"],
                Text("Number", "숫자"),
                Kind::Field(Rule::Signed),
                Text("Hexadecimal with 0x.", "16진수는 0x를 붙입니다."),
            ),
            opt(
                &["--str"],
                Text("Text", "문자열"),
                Kind::Field(Rule::Any),
                Text(
                    "For members that are text, such as filename.",
                    "filename처럼 문자열인 멤버에 씁니다.",
                ),
            ),
            opt(
                &["--idx"],
                Text("Index", "순번"),
                Kind::Field(Rule::Hex),
                Text(
                    "Which one, if the member is an array.",
                    "멤버가 배열이면 몇 번째인지 정합니다.",
                ),
            ),
            opt(
                &["--dots"],
                Text("Dot entries", "점 항목"),
                Kind::Choice(&[
                    (&[], Text("Off", "사용 안 함")),
                    (&["--dots", "1"], Text("1: \".\"", "1: \".\"")),
                    (&["--dots", "2"], Text("2: \"..\"", "2: \"..\"")),
                ]),
                Text(
                    "For folder entries: the one for the folder itself or the one above.",
                    "폴더 항목 중 자기 자신이나 상위 폴더를 가리키는 항목입니다.",
                ),
            ),
        ],
    },
    Section {
        title: Text("Running", "실행 방식"),
        column: 1,
        options: &[
            opt(
                &["-d"],
                Text("Debug level", "디버그 수준"),
                Kind::Field(Rule::Number),
                DEBUG_TIP,
            ),
            opt(
                &["--dry-run"],
                Text("Dry run", "모의 실행"),
                Kind::Flag,
                Text("Does not change the image.", "이미지를 바꾸지 않습니다."),
            ),
        ],
    },
];
