# f2fs-tools for Windows

`mkfs.f2fs` and `fsck.f2fs` as native Windows programs, built with Visual
Studio (MSVC). The code is [f2fs-tools][upstream] with a small set of changes on
top; the original [README](README) describes the tools themselves.

**Only image files are supported so far.** Disks, volumes and all other devices
are refused before anything is read or written.

[upstream]: https://git.kernel.org/pub/scm/linux/kernel/git/jaegeuk/f2fs-tools.git

## Building

Needed are Visual Studio with the "Desktop development with C++" workload, a
Windows SDK, and PowerShell 7. MinGW, Cygwin and WSL are not needed.

```powershell
.\win32\build.ps1
```

This puts `mkfs.f2fs.exe` and `fsck.f2fs.exe` (x64) into `win32\build`. They
only use DLLs that are part of Windows. Version 1903 of Windows 10 or later is
needed for file names and labels outside the ANSI code page.

## Using

`mkfs.f2fs` formats an existing file, so create one of the wanted size first:

```powershell
fsutil file createnew disk.img 1073741824
.\win32\build\mkfs.f2fs.exe -l MyLabel -O extra_attr,inode_checksum disk.img
.\win32\build\fsck.f2fs.exe disk.img
```

Options, output and exit codes are those of the Linux tools. Exit codes are
limited to 0-255 as on Linux.

## Differences from the original

- An image that another program has open is refused, in place of the mount check
  of Linux. Partitions and disks are refused, however they are named.
- `mkfs.f2fs` does not look for an existing filesystem (no libblkid), so it
  **overwrites without asking for `-f`**.
- The superblock has no kernel version, as there is no `/proc/version`.
- `-t 1`, the default, zeros the old data. Space is only given back to the
  volume if the image is a sparse file.
- `fsck.f2fs` does not copy lost files out of the image into `./lost_found`,
  as names inside an image are not safe as Windows paths. Lost files can still
  be moved to `lost+found` inside the image.
- `-H` of `fsck.f2fs` (write hints) and `-S` (Android sparse images) are not
  available.
- `dump`, `defrag`, `resize`, `sload`, `f2fslabel` and `inject` are not built.
  `fsck.f2fs.exe` must keep its name.

Everything specific to Windows is in [win32](win32). Changes elsewhere are kept
small, and also build on Linux.

## Tests

The scripts in [win32/tests](win32/tests) compare the programs with a Linux build
of the same version in WSL. Exit codes, output and every byte of the images must
be the same.

```powershell
.\win32\tests\compare-mkfs.ps1 -LinuxTools /path/in/wsl/sbin
.\win32\tests\compare-fsck.ps1 -LinuxTools /path/in/wsl/sbin -FixedTime /path/in/wsl/fixed-time.so -Image some.img
.\win32\tests\refuse-devices.ps1
```

`compare-fsck.ps1` checks and repairs copies of an image that are healthy, that
`inject.f2fs` broke, or that have random changes. `fixed-time.c` tells how to
make the library it needs. The Linux tools run in a namespace with an empty
`/proc/version`, as the images would differ in the kernel version otherwise.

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
original that were changed say so at the top.
