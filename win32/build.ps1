# Builds mkfs.f2fs.exe and fsck.f2fs.exe with Visual Studio (MSVC, x64), and
# f2fs-gui.exe with Rust.
#
# This program is free software; you can redistribute it and/or modify
# it under the terms of the GNU General Public License version 2 as
# published by the Free Software Foundation.
[CmdletBinding()]
param(
    [string]$OutDir = (Join-Path $PSScriptRoot 'build'),
    # A Visual Studio folder. The newest one is used by default.
    [string]$VisualStudio,
    # Build only the two command line tools, which does not need Rust.
    [switch]$NoGui
)
$ErrorActionPreference = 'Stop'
$top = Split-Path $PSScriptRoot
$OutDir = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutDir)

if (!$VisualStudio) {
    $vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
    if (Test-Path $vswhere) {
        $VisualStudio = & $vswhere -latest -products * -property installationPath `
            -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64
    }
    if (!$VisualStudio) { throw 'Visual Studio with the C++ x64 tools was not found.' }
}
if (!$NoGui -and !(Get-Command cargo -ErrorAction Ignore)) {
    throw 'Rust (cargo) was not found. Install it, or use -NoGui to build only the command line tools.'
}
$vcvars = Join-Path $VisualStudio 'VC\Auxiliary\Build\vcvars64.bat'
if (!(Test-Path $vcvars)) { throw "$vcvars was not found." }

# As configure.ac does: the date of the last commit, or else the release date.
$version, $date = Get-Content (Join-Path $top 'VERSION') -TotalCount 2
if (Test-Path (Join-Path $top '.git')) {
    $commit = git -C $top log -1 --format=%cs
    if ($LASTEXITCODE -eq 0 -and $commit) { $date = $commit }
}
$major, $minor = $version.Split('.')[0, 1]

$common = 'lib\libf2fs.c', 'lib\libf2fs_io.c', 'lib\libf2fs_zoned.c', 'lib\nls_utf8.c',
    'win32\compat.c', 'win32\getopt.c', 'win32\image.c', 'win32\korean.c'
$programs = [ordered]@{
    'mkfs.f2fs' = 'mkfs\f2fs_format_main.c', 'mkfs\f2fs_format.c', 'mkfs\f2fs_format_utils.c'
    'fsck.f2fs' = @('main', 'fsck', 'dump', 'mount', 'defrag', 'resize', 'node', 'segment', 'dir',
        'sload', 'xattr', 'compress', 'dict', 'mkquota', 'quotaio', 'quotaio_tree', 'quotaio_v2',
        'inject').ForEach({ "fsck\$_.c" }) + 'win32\files.c'
}
# The same program under other names, which are links to it on Linux
$copies = 'dump.f2fs', 'resize.f2fs', 'defrag.f2fs', 'sload.f2fs', 'f2fslabel', 'inject.f2fs'
$compile = @(
    '/nologo', '/c', '/MP', '/std:c17', '/utf-8', '/O2', '/MT', '/GS', '/guard:cf', '/Z7', '/W3'
    # Implicit declarations and mixed pointer types are errors.
    '/we4013', '/we4047', '/we4133'
    # Narrowing, sign and zero-length array remarks about the common code
    '/wd4018', '/wd4146', '/wd4200', '/wd4244', '/wd4267', '/wd4334'
    '/D_CRT_DECLARE_NONSTDC_NAMES=0', '/D_CRT_SECURE_NO_WARNINGS', '/D_WIN32_WINNT=0x0A00'
    "/DF2FS_TOOLS_VERSION=\`"$version\`"", "/DF2FS_TOOLS_DATE=\`"$date\`""
    "/DF2FS_MAJOR_VERSION=$major", "/DF2FS_MINOR_VERSION=$minor"
    '/Iwin32', '/Iinclude', '/FIcompat.h'
)
# Folders in folders take space on the stack, and the default of 1 MB is less
# than what Linux gives.
$link = '/NOLOGO', '/INCREMENTAL:NO', '/OPT:REF', '/OPT:ICF', '/GUARD:CF', '/DEBUG', '/Brepro', '/PDBALTPATH:%_PDB%',
    '/STACK:0x4000000', '/MANIFEST:EMBED', '/MANIFESTINPUT:win32\utf8.manifest', 'bcrypt.lib', 'ntdll.lib'

$objects = Join-Path $OutDir 'obj'
if (Test-Path $objects) { Remove-Item -Recurse -Force $objects }
$null = New-Item -ItemType Directory -Force $objects

# Response files keep cmd.exe away from the quoting.
$compile + "/Fo`"$objects/`"" + $common + $programs.Values.ForEach({ $_ }) |
    Set-Content "$objects\compile.rsp"
$steps = "call `"$vcvars`" >nul 2>nul && cd /d `"$top`" && cl @`"$objects\compile.rsp`""
foreach ($name in $programs.Keys) {
    $link + "/OUT:`"$OutDir\$name.exe`"" + "/PDB:`"$OutDir\$name.pdb`"" +
        ($common + $programs[$name]).ForEach({
            '"{0}\{1}.obj"' -f $objects, [IO.Path]::GetFileNameWithoutExtension($_) }) |
        Set-Content "$objects\$name.rsp"
    $steps += " && link @`"$objects\$name.rsp`""
}
cmd /d /c $steps | Out-Host
if ($LASTEXITCODE) { throw 'The build failed.' }
foreach ($name in $copies) { Copy-Item "$OutDir\fsck.f2fs.exe" "$OutDir\$name.exe" }
$built = @($programs.Keys) + $copies

if (!$NoGui) {
    # Cargo looks for its settings in the current folder.
    Push-Location (Join-Path $PSScriptRoot 'gui')
    try {
        cargo build --release --locked --target-dir (Join-Path $OutDir 'gui') | Out-Host
        if ($LASTEXITCODE) { throw 'The build of the window failed.' }
    } finally { Pop-Location }
    Copy-Item (Join-Path $OutDir 'gui\release\f2fs-gui.exe') $OutDir
    $built += 'f2fs-gui'
}
Get-Item ($built | ForEach-Object { Join-Path $OutDir "$_.exe" })
