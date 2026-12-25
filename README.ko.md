# Windows용 f2fs-tools

[English](README.md)

f2fs-tools의 프로그램을 Visual Studio(MSVC)로 빌드한 네이티브 Windows 프로그램과,
이 프로그램들을 쓰는 창입니다. 창은 Rust로 만들었습니다. 도구의 코드는
[f2fs-tools][upstream]에 몇 가지 변경을 더한 것이고, 도구 자체에 대한 설명은
원본의 [README](README)에 있습니다.

| 프로그램 | |
| --- | --- |
| `mkfs.f2fs` | 이미지 포맷 |
| `fsck.f2fs` | 검사와 복구 |
| `dump.f2fs` | 파일 꺼내기, 메타데이터 보기 |
| `sload.f2fs` | 폴더의 파일 넣기 |
| `resize.f2fs` | 볼륨 크기 바꾸기 |
| `defrag.f2fs` | 블록 옮기기 |
| `f2fslabel` | 볼륨 이름 보기, 바꾸기 |
| `inject.f2fs` | `fsck.f2fs`를 시험하려고 볼륨을 일부러 고장 내기 |
| `f2fs-gui` | 위의 도구를 모두 쓰는 창 |

**아직 이미지 파일만 지원합니다.** 디스크와 볼륨을 비롯한 모든 장치는 읽거나 쓰기
전에 거부합니다.

[upstream]: https://git.kernel.org/pub/scm/linux/kernel/git/jaegeuk/f2fs-tools.git

## 빌드

"C++를 사용한 데스크톱 개발" 워크로드를 설치한 Visual Studio, Windows SDK,
PowerShell 7이 필요하고, 창을 빌드하려면 [Rust](https://rustup.rs)도 필요합니다.
MinGW, Cygwin, WSL은 필요 없습니다.

```powershell
.\win32\build.ps1
```

프로그램(x64)은 `win32\build`에 만들어집니다. `-NoGui`를 붙이면 Rust가 필요한 창은
빌드하지 않습니다. Windows에 들어 있는 DLL만 씁니다. ANSI 코드 페이지에 없는 문자를
파일 이름이나 볼륨 이름에 쓰려면 Windows 10 버전 1903 이상이 필요합니다.

`mkfs.f2fs.exe`는 독립된 프로그램입니다. 나머지는 `fsck.f2fs.exe`의 복사본이고,
Linux의 링크처럼 자기 이름을 보고 할 일을 정합니다.

푸시할 때마다 GitHub에서도 빌드하고 테스트합니다. 프로그램은 [실행 결과][runs]에
최대 90일 동안 첨부되며, GitHub에 로그인하면 받을 수 있습니다.

[runs]: https://github.com/backryun/f2fs-tools-windows/actions/workflows/windows.yml

## 창

`f2fs-gui.exe`는 같은 폴더에 있는 도구를 실행하고 그 출력을 보여 줍니다. 도구마다
탭이 하나씩 있고, 모든 옵션의 입력란이 명령줄에서 쓰는 이름과 함께 있습니다. 실행할
명령도 미리 보여 줍니다.

- 이미지 파일을 새로 만들거나 늘릴 수 있습니다. 포맷하거나 고장 내기 전에는 먼저
  묻고, 도구의 질문은 버튼으로 보여 줍니다.
- 여기서 쓸 수 없는 옵션은 꺼진 채로 보입니다. Android 스파스 이미지(`-S`), 존 방식
  디스크(`mkfs.f2fs`의 `-m`과 `-Z`), `sload.f2fs`의 압축과 Android 빌드용 옵션입니다.
- `fsck.f2fs`의 `-O`에는 `encrypt`와 `casefold`만 있습니다. 다른 기능도 받아들이지만
  아무 일도 하지 않습니다.
- 도구는 이미지가 있는 폴더에서 실행됩니다. 같은 폴더의 추가 파일(`-c`)은 경로 없이
  저장되므로 폴더를 통째로 옮길 수 있습니다.
- Windows의 표시 언어에 따라 한국어나 영어로 나옵니다. `--lang ko`나 `--lang en`으로
  직접 고를 수도 있습니다.

## 명령줄

`mkfs.f2fs`는 이미 있는 파일을 포맷하므로, 원하는 크기의 파일을 먼저 만드세요.

```powershell
fsutil file createnew disk.img 1073741824
.\win32\build\mkfs.f2fs.exe -l MyLabel -O extra_attr,inode_checksum disk.img
.\win32\build\fsck.f2fs.exe disk.img
```

옵션, 출력, 종료 코드는 Linux 도구와 같습니다. 종료 코드는 Linux처럼 0-255입니다.

```powershell
.\win32\build\sload.f2fs.exe -f C:\files disk.img
.\win32\build\dump.f2fs.exe -r -f -o C:\out disk.img
```

### 한국어 출력

출력을 읽는 스크립트가 깨지지 않도록 명령줄에서는 영어가 기본입니다. 환경 변수
`F2FS_LANG`을 `ko`로 정하면 한국어로 나옵니다. 창은 한국어로 실행할 때 이 변수를 직접
정합니다.

```powershell
$env:F2FS_LANG = 'ko'
```

`i_links` 같은 멤버 이름과 메타데이터 목록, `-d`로 디버그 수준을 올려야 나오는 내용은
영어로 남습니다.

### Windows와 이미지 사이의 파일

- `a:b`, `CON`, `end.`처럼 Windows에서 쓸 수 없는 이름은 다른 문자(U+F000에 바이트를
  더한 것)로 바꿉니다. WSL과 Cygwin도 `:` 같은 문자에 같은 방식을 씁니다.
  `sload.f2fs`가 원래대로 되돌리므로 잃는 것은 없습니다.
- `dump.f2fs`는 이미지 안의 이름이 어떻든 정해진 폴더 밖에 쓰지 않고, 그 안의 링크도
  따라가지 않습니다. 대소문자만 다른 두 번째 이름처럼 쓸 수 없는 것은 알려 주며,
  이때 종료 코드는 255입니다.
- `-L`을 쓰면 `dump.f2fs`가 WSL의 심볼릭 링크를 만듭니다. 특별한 권한은 필요 없지만
  다른 프로그램에서는 열 수 없습니다. `-P`를 쓰면 WSL이 마운트 옵션 `metadata`로 쓰는
  자리에 소유자와 권한을 저장합니다. `sload.f2fs`는 둘 다 읽습니다.
- WSL의 권한 정보가 없는 파일은 0644, 폴더는 0755가 됩니다. Windows의 링크와 정션은
  따라가지 않고 링크로 넣습니다.
- 파일의 확장 특성은 꺼내지 않습니다.

## 원본과 다른 점

- Linux의 마운트 확인 대신, 다른 프로그램이 열고 있는 이미지를 거부합니다. 파티션과
  디스크는 어떤 이름으로 적어도 거부합니다.
- `mkfs.f2fs`는 기존 파일 시스템이 있는지 확인하지 않습니다(libblkid 없음). 따라서
  **`-f`가 없어도 묻지 않고 덮어씁니다.**
- `/proc/version`이 없으므로 슈퍼블록에 커널 버전이 없습니다.
- 기본값인 `-t 1`은 이전 데이터를 0으로 채웁니다. 이미지가 스파스 파일일 때만 디스크
  공간을 돌려줍니다.
- Android 스파스 이미지(`-S`)는 쓸 수 없고, `sload.f2fs`는 압축하지 못합니다(LZ4, LZO
  없음). 쓰기 힌트(`-H`)는 받아들이지만 효과가 없습니다.

원본의 다음 실수는 고쳤습니다.

- `sload.f2fs`가 `flexible_inline_xattr`를 쓰는 볼륨에서 약 3.4 MB보다 큰 파일을
  망가뜨립니다. 공통 코드에서 고쳤습니다.
- `dump.f2fs`가 4 GiB 이상인 파일의 크기를 아래쪽 32비트로 자릅니다.
- `-L`이 없으면 `dump.f2fs`가 긴 링크의 대상 대신 0을 씁니다.
- 폴더에 `dump.f2fs -M`을 쓰면 그 안의 파일까지 현재 폴더에 씁니다.
- `dump.f2fs`와, 새 이름 없이 실행한 `f2fslabel`이 필요하면 이미지의 슈퍼블록을
  고칩니다. Windows에서는 이미지를 절대 바꾸지 않습니다.

Windows에만 필요한 코드는 모두 [win32](win32)에 있습니다. 다른 곳의 변경은 작게
유지하고, Linux에서도 빌드됩니다.

## 테스트

[win32/tests](win32/tests)의 스크립트는 WSL에서 같은 버전의 Linux 빌드와 비교합니다.
종료 코드와 출력, 이미지의 모든 바이트가 같아야 합니다.

```powershell
$linux = @{ LinuxTools = '/path/in/wsl/sbin'; FixedTime = '/path/in/wsl/fixed-time.so' }
.\win32\tests\compare-mkfs.ps1 -LinuxTools $linux.LinuxTools
.\win32\tests\compare-fsck.ps1 @linux -Image some.img
.\win32\tests\compare-tools.ps1 @linux -Image some.img
.\win32\tests\compare-sload.ps1 @linux
```

창의 테스트에는 Linux가 필요 없습니다. 첫 번째는 입력란과 한국어 메시지를 C 소스와
비교하므로, 새 버전에서 옵션이나 메시지가 바뀌면 알 수 있습니다. `gui.ps1`은 창을
조작해서 모든 입력란을 바꿔 보고, 이미지를 포맷하고 검사하고 복구합니다.

```powershell
cargo test --manifest-path win32\gui\Cargo.toml
.\win32\tests\gui.ps1
```

`compare-fsck.ps1`은 이미지의 복사본을 검사하고 복구합니다. 정상인 것, `inject.f2fs`로
고장 낸 것, 임의로 바꾼 것을 모두 씁니다. 필요한 라이브러리를 만드는 방법은
`fixed-time.c`에 있습니다. `compare-tools.ps1`은 나머지 도구로 같은 일을 하고
`dump.f2fs`가 쓴 파일도 비교합니다. `compare-sload.ps1`은 까다로운 이름이 든 폴더를
Linux에서 Windows로 옮겼다가 다시 이미지에 넣습니다. Linux 도구는 `/proc/version`이 빈
이름공간에서 실행합니다. 그렇지 않으면 이미지의 커널 버전이 달라집니다.

다음 테스트에는 Linux가 필요 없습니다. 장치를 거부하는지, 위험한 이름과 링크가 폴더
밖으로 이어지지 않는지 확인합니다.

```powershell
.\win32\tests\refuse-devices.ps1
.\win32\tests\outside-files.ps1
```

일부 망가진 이미지에서는 원본 코드가 버퍼 밖을 읽습니다. 이때 `fsck.f2fs`의 결과는
메모리에 무엇이 있는지에 따라 달라집니다. 그래서 임의로 바꾸거나 값을 주입한 경우에는
두 시스템의 결과가 다를 수 있고, 한쪽이 비정상 종료할 수도 있습니다. 이런 경우인지는
`-fsanitize=address`로 만든 Linux 빌드로 알 수 있습니다.

## 원본 따라가기

`master`는 원본의 기록이고, `windows`는 그 위에 변경을 커밋으로 얹은 것입니다. 지금의
기준은 `d458300e8ec354403b3746dd36f673c731ad6b06`(1.17.0)입니다. 새 버전으로 옮기려면
이렇게 합니다.

```powershell
git fetch upstream
git switch master && git merge --ff-only upstream/master
git switch windows && git rebase master
```

그런 다음 빌드하고, 새 버전의 Linux 빌드와 비교하는 테스트를 돌리세요.

## 라이선스

원본과 같은 GPL-2.0이고, 일부 파일은 LGPL-2.1도 적용됩니다. [COPYING](COPYING)을
보세요. `win32`의 파일은 GPL-2.0입니다. 원본에서 고친 파일은 맨 위에 그 사실을 적어
두었습니다. 창에는 [windows-sys](https://github.com/microsoft/windows-rs)와 Rust 표준
라이브러리도 들어 있으며, 둘 다 MIT 라이선스로 씁니다.
