# Checks that all tools refuse everything but regular image files.
#
# No existing disk or volume is named here. The paths are refused by their
# form, before anything is opened, so names that lead nowhere show it as well:
# a tool that did try to open them would report a missing file instead.
#
# This program is free software; you can redistribute it and/or modify
# it under the terms of the GNU General Public License version 2 as
# published by the Free Software Foundation.
[CmdletBinding()]
param([string]$Tools = (Join-Path $PSScriptRoot '..\build'))
. (Join-Path $PSScriptRoot 'common.ps1')
$Tools = (Resolve-Path $Tools).ProviderPath
$run = [scriptblock]::Create($RunTool)
# Every run uses this folder again.
$work = (New-Item -ItemType Directory -Force (Join-Path $Tools 'devices')).FullName
$failed = 0

function New-Image([string]$Path) {
    $stream = [F2fsTestFile]::Create($Path, 64MB)
    $stream.Dispose()
}

function Test-Tool([string]$Tool, [string]$Arguments, [int]$Exit, [string]$Pattern, [string]$Title = $Arguments) {
    $code = & $run "$Tools\$Tool.exe" $work $Arguments '' "$work\out.txt"
    $text = [IO.File]::ReadAllText("$work\out.txt")
    if ($code -ne $Exit -or $text -notmatch $Pattern) {
        $script:failed++
        Write-Host "FAILED: $Tool $Title (exit code $code)`n$text"
    }
}

$others = [ordered]@{
    'dump.f2fs' = '-r -f'; 'resize.f2fs' = '-F'; 'defrag.f2fs' = '-d 0'; 'sload.f2fs' = '-f folder'
    'f2fslabel' = ''; 'inject.f2fs' = '--sb 0 --mb magic --val 0'
}
function Test-Refusal([string]$Path, [string]$Pattern, [string]$Title = $Path) {
    Test-Tool 'mkfs.f2fs' "-f $Path" 255 $Pattern $Title
    Test-Tool 'fsck.f2fs' "-f $Path" 8 $Pattern $Title
    foreach ($tool in $others.Keys) {
        # dump.f2fs only reads, so it does not mind what others do with a file.
        # It also does not look first whether the file is there.
        if ($tool -eq 'dump.f2fs' -and $Title -match '^(busy|missing|img \(read-only)') { continue }
        Test-Tool $tool "$($others[$tool]) $Path $($tool -eq 'f2fslabel' ? 'x' : '')".Trim() 255 $Pattern $Title
    }
}
$null = New-Item -ItemType Directory -Force "$work\folder"

$refused = 'is not a regular file\. Only image files are supported'
# A letter without a drive
$free = [char[]](90..68) | Where-Object { "$_" -notin (Get-PSDrive -PSProvider FileSystem).Name } | Select-Object -First 1
$names = @(
    '\\.\PhysicalDrive99', '//./PhysicalDrive99', '\\?\PhysicalDrive99', '\\.\physicaldrive99', '\/.\PhysicalDrive99'
    "\\.\${free}:", "\\?\${free}:", "\\?\${free}:\", "\\.\${free}:\img", "${free}:", "\??\${free}:", '\??\PhysicalDrive99'
    '\\?\Volume{00000000-0000-0000-0000-000000000000}', '\\?\Volume{00000000-0000-0000-0000-000000000000}\'
    '\\.\Volume{00000000-0000-0000-0000-000000000000}', '\\.\HarddiskVolume999'
    '\\.\GLOBALROOT\Device\Harddisk99\DR99', '\\?\GLOBALROOT\Device\Harddisk99\Partition0'
    '\\.\CdRom99', '\\.\pipe\f2fs-none', '\\.\NUL', 'NUL'
)
foreach ($name in $names) { Test-Refusal $name $refused }
# Neither do dump.f2fs and sload.f2fs use them for files outside of the image.
New-Image "$work\img"
Test-Tool 'mkfs.f2fs' '-f img' 0 'Info: format successful'
foreach ($name in $names | Where-Object { $_ -ne "${free}:" }) {
    Test-Tool 'dump.f2fs' "-r -f -o $name img" 1 'is not the path of a file or folder'
    foreach ($option in '-f', '-p', '-C') { Test-Tool 'sload.f2fs' "$option $name img" 1 'is not the path of a file or folder' }
}
# Windows itself does not open these.
Test-Refusal 'CON' 'Cannot open CON'

# Folders, and links to a folder and to devices, which Windows does not follow
$null = New-Item -ItemType Directory -Force "$work\folder"
if (!(Test-Path "$work\junction")) { $null = New-Item -ItemType Junction "$work\junction" -Target "$work\folder" }
foreach ($name in 'folder', '.', 'junction') { Test-Refusal $name $refused }
foreach ($link in @(@('link-nul', '\\.\NUL'), @('link-drive', '\\.\PhysicalDrive99'))) {
    $found = Get-ChildItem $work -Force | Where-Object Name -eq $link[0]
    if (!$found) { $null = cmd /d /c "mklink `"$work\$($link[0])`" $($link[1])" 2>&1 }
    if ($found -or !$LASTEXITCODE) { Test-Refusal $link[0] "Cannot open $($link[0])" }
    else { Write-Host "Skipped $($link[0]): symbolic links need administrator rights or developer mode." }
}

# Files that are missing, or that another program has open
Test-Refusal 'missing' 'stat failed errno:2'
New-Image "$work\busy"
$writer = [IO.File]::Open("$work\busy", 'Open', 'ReadWrite', 'ReadWrite')
Test-Refusal 'busy' 'is in use by another program'
$writer.Dispose()
$reader = [IO.File]::Open("$work\busy", 'Open', 'Read', 'Read')
Test-Refusal 'busy' 'is in use by another program' 'busy (only read by the other)'
$reader.Dispose()

# A device given with -c must leave the first file as it is.
New-Image "$work\first"
Test-Tool 'mkfs.f2fs' '-f -c \\.\PhysicalDrive99 first' 255 $refused
if ([F2fsTestFile]::UsedBlocks("$work\first").Count) { $failed++; Write-Host 'FAILED: the first file changed' }

# An image can name its further files itself. Put a device there: the path of
# the second one is 2269 bytes into both superblocks.
New-Image "$work\first"
New-Image "$work\second"
Test-Tool 'mkfs.f2fs' '-f -c second first' 0 'Info: format successful'
Test-Tool 'fsck.f2fs' '-f first' 0 'Done: '
$stream = [IO.File]::OpenWrite("$work\first")
foreach ($super in 1024, 5120) {
    $stream.Position = $super + 2269
    $stream.Write([Text.Encoding]::ASCII.GetBytes("\\.\PhysicalDrive99`0"))
}
$stream.Dispose()
Test-Tool 'fsck.f2fs' '-f first' 255 '\\\\\.\\PhysicalDrive99 is not a regular file'
foreach ($tool in $others.Keys) { Test-Tool $tool "$($others[$tool]) first".Trim() 255 '\\\\\.\\PhysicalDrive99 is not a regular file' }

# Forms of a path that do lead to a regular file
$long = (New-Item -ItemType Directory -Force "$work\$('n' * 200)").FullName
$paths = @('img', '.\img', "$work\img", "$($work.Replace('\', '/'))/img", "\\?\$work\img", "$long\$('m' * 100)", '한글.img')
$share = "\\localhost\$($work.Substring(0, 1))`$$($work.Substring(2))\img"
New-Image "$work\img"
New-Image "$long\$('m' * 100)"
New-Image "$work\한글.img"
if (Test-Path $share) { $paths += $share } else { Write-Host 'Skipped the network path, which cannot be opened here.' }
foreach ($path in $paths) {
    Test-Tool 'mkfs.f2fs' "-f $path" 0 'Info: format successful'
    Test-Tool 'fsck.f2fs' "-f $path" 0 'Done: '
    Test-Tool 'f2fslabel' $path 0 'Info: volume label = '
}

# A read-only image can be checked, but neither repaired nor formatted.
$before = [F2fsTestFile]::Hash("$work\img")
Set-ItemProperty "$work\img" IsReadOnly $true
Test-Tool 'fsck.f2fs' 'img' 0 'Done: ' 'img (read-only)'
Test-Tool 'dump.f2fs' '-i 3 -N img' 0 'Done: ' 'img (read-only)'
Test-Tool 'f2fslabel' 'img' 0 'Info: volume label = ' 'img (read-only)'
Test-Refusal 'img' 'Failed to open the device' 'img (read-only)'
Set-ItemProperty "$work\img" IsReadOnly $false
if ([F2fsTestFile]::Hash("$work\img") -ne $before) { $failed++; Write-Host 'FAILED: a read-only image changed' }

# The programs go by their names.
Copy-Item "$Tools\fsck.f2fs.exe" "$work\other.exe"
$code = & $run "$work\other.exe" $work 'img' '' "$work\out.txt"
if ([IO.File]::ReadAllText("$work\out.txt") -notmatch 'Wrong program') {
    $failed++
    Write-Host "FAILED: other.exe ($code)"
}

if ($failed) { throw "$failed checks failed." }
"All paths were handled as expected ($($names.Count) device names)."
