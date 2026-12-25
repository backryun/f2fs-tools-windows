# f2fs-tools for Windows

[한국어](README.ko.md)

The programs of f2fs-tools as native Windows programs, built with Visual Studio
(MSVC), and a window for them, written in Rust. The code of the tools is
[f2fs-tools][upstream] with a small set of changes on top; the original
[README](README) describes the tools themselves.

| Program | |
| --- | --- |
| `mkfs.f2fs` | formats an image |
| `fsck.f2fs` | checks and repairs it |
| `dump.f2fs` | takes files out, and shows metadata |
| `sload.f2fs` | puts the files of a folder in |
| `resize.f2fs` | changes the size of the volume |
| `defrag.f2fs` | moves blocks |
| `f2fslabel` | shows or changes the label |
| `inject.f2fs` | breaks a volume on purpose, to test `fsck.f2fs` |
| `f2fs-gui` | a window for all of these |

**Only image files are supported so far.** Disks, volumes and all other devices
are refused before anything is read or written.

[upstream]: https://git.kernel.org/pub/scm/linux/kernel/git/jaegeuk/f2fs-tools.git

## Building

Needed are Visual Studio with the "Desktop development with C++" workload, a
Windows SDK, PowerShell 7, and [Rust](https://rustup.rs) for the window. MinGW,
Cygwin and WSL are not needed.

```powershell
.\win32\build.ps1
```

This puts the programs (x64) into `win32\build`. With `-NoGui` it leaves out the
window, which needs Rust. They only use DLLs that are part of Windows. Version
1903 of Windows 10 or later is needed for file names and labels outside the ANSI
code page.

`mkfs.f2fs.exe` is a program of its own. The others are copies of
`fsck.f2fs.exe`, which goes by its name, as the links on Linux do.

GitHub also builds and tests every push. The programs are attached to the
[runs][runs] for up to 90 days, and can be downloaded after signing in to GitHub.

[runs]: https://github.com/backryun/f2fs-tools-windows/actions/workflows/windows.yml

## The window

`f2fs-gui.exe` runs the tools, which must be in the same folder, and shows their
output. It has a tab for each of them, with a field for every option as it is
written on the command line, and shows the command that it is going to run.

- It creates image files and makes them larger, asks before it formats or breaks
  one, and shows the questions of the tools as buttons.
- Options that cannot work here are shown but disabled: those for sparse images
  of Android (`-S`) and for zoned disks (`-m` and `-Z` of `mkfs.f2fs`), and those
  of `sload.f2fs` for compression and for Android builds.
- `-O` of `fsck.f2fs` has fields for `encrypt` and `casefold`. It accepts the
  other features too, but does nothing with them.
- The tools run in the folder of the image. Additional files (`-c`) from that
  folder are stored without a path, so the folder can be moved as a whole.
- It is in English or Korean, like Windows, and so is the output of the tools in
  it. `--lang en` or `--lang ko` chooses.

## The command line

`mkfs.f2fs` formats an existing file, so create one of the wanted size first:

```powershell
fsutil file createnew disk.img 1073741824
.\win32\build\mkfs.f2fs.exe -l MyLabel -O extra_attr,inode_checksum disk.img
.\win32\build\fsck.f2fs.exe disk.img
```

Options, output and exit codes are those of the Linux tools. Exit codes are
limited to 0-255 as on Linux.

```powershell
.\win32\build\sload.f2fs.exe -f C:\files disk.img
.\win32\build\dump.f2fs.exe -r -f -o C:\out disk.img
```

On the command line, the output stays in English for the sake of scripts, unless
the environment variable `F2FS_LANG` is `ko`. Names of members, lists of metadata
and what `-d` adds are in English in any case.

### Files between Windows and an image

- Names that Windows does not allow, such as `a:b`, `CON` or `end.`, get other
  characters (U+F000 plus the byte), which WSL and Cygwin also use for `:` and the
  like. `sload.f2fs` turns them back, so nothing is lost on the way.
- `dump.f2fs` never writes outside of its folder, whatever the names in the image
  are, and does not follow links in it. What it cannot write, such as a second
  name that differs only in upper and lower case, is reported, and the exit code
  is then 255.
- With `-L`, `dump.f2fs` makes symbolic links of WSL. They need no special rights,
  but other programs cannot open them. With `-P`, it stores owner and mode where
  WSL keeps them with the mount option `metadata`. `sload.f2fs` reads both.
- Files without a mode from WSL get 0644 and folders 0755. Links and junctions of
  Windows are loaded as links and not followed.
- Extended attributes of files are not dumped.

## Differences from the original

- An image that another program has open is refused, in place of the mount check
  of Linux. Partitions and disks are refused, however they are named.
- `mkfs.f2fs` does not look for an existing filesystem (no libblkid), so it
  **overwrites without asking for `-f`**.
- The superblock has no kernel version, as there is no `/proc/version`.
- `-t 1`, the default, zeros the old data. Space is only given back to the
  volume if the image is a sparse file.
- Android sparse images (`-S`) are not available, and `sload.f2fs` cannot
  compress (no LZ4 or LZO). Write hints (`-H`) are accepted without an effect.

These mistakes of the original are not repeated:

- `sload.f2fs` damages files of more than about 3.4 MB in a volume with
  `flexible_inline_xattr`. The fix is in the common code.
- `dump.f2fs` cuts files of 4 GiB and more to the low 32 bits of their size.
- `dump.f2fs` without `-L` writes zeros instead of the target of a long link.
- `dump.f2fs -M` for a folder also writes its files into the current folder.
- `dump.f2fs`, and `f2fslabel` without a new label, correct the superblocks of the
  image if they need it. On Windows they never change it.

Everything specific to Windows is in [win32](win32). Changes elsewhere are kept
small, and also build on Linux.

## Tests

The scripts in [win32/tests](win32/tests) compare the programs with a Linux build
of the same version in WSL. Exit codes, output and every byte of the images must
be the same.

```powershell
$linux = @{ LinuxTools = '/path/in/wsl/sbin'; FixedTime = '/path/in/wsl/fixed-time.so' }
.\win32\tests\compare-mkfs.ps1 -LinuxTools $linux.LinuxTools
.\win32\tests\compare-fsck.ps1 @linux -Image some.img
.\win32\tests\compare-tools.ps1 @linux -Image some.img
.\win32\tests\compare-sload.ps1 @linux
```

The window has its own tests, also without Linux. The first ones compare its
fields with the options in the C sources, so an option that a new version adds
is not forgotten, and the Korean messages with those in the sources. `gui.ps1`
operates the window, changes every field, and formats, checks and repairs images
with it.

```powershell
cargo test --manifest-path win32\gui\Cargo.toml
.\win32\tests\gui.ps1
```

`compare-fsck.ps1` checks and repairs copies of an image that are healthy, that
`inject.f2fs` broke, or that have random changes. `fixed-time.c` tells how to
make the library it needs. `compare-tools.ps1` does the same with the other tools
and also compares the files that `dump.f2fs` writes. `compare-sload.ps1` takes a
folder with difficult names from Linux to Windows and back into an image. The
Linux tools run in a namespace with an empty `/proc/version`, as the images would
differ in the kernel version otherwise.

These do not need Linux. They check that devices are refused, and that hostile
names and links do not lead out of a folder:

```powershell
.\win32\tests\refuse-devices.ps1
.\win32\tests\outside-files.ps1
```

Some broken images make the original code read outside of its buffers. How
`fsck.f2fs` ends then depends on what is in memory, so a case with random changes
or an injected value can differ between the systems, and one of them can crash.
A Linux build with `-fsanitize=address` shows whether a case is one of these.

## Following the original

`master` is the original history, and `windows` has the changes as commits on
top of it. The current base is `d458300e8ec354403b3746dd36f673c731ad6b06`
(1.17.0). To move to a newer version:

```powershell
git fetch upstream
git switch master && git merge --ff-only upstream/master
git switch windows && git rebase master
```

Then build, and run the tests against a Linux build of the new version.

## License

GPL-2.0, with some files also under the LGPL-2.1, as in the original: see
[COPYING](COPYING). The files in `win32` are under the GPL-2.0. Files of the
original that were changed say so at the top. The window also contains
[windows-sys](https://github.com/microsoft/windows-rs) and the Rust standard
library, both used under the MIT license.
