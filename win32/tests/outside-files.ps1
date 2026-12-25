# Checks what dump.f2fs and sload.f2fs do with the files outside of an image:
# hostile names and links must not lead dump.f2fs out of its folder, and
# sload.f2fs must leave the image alone if it cannot load everything.
#
# This program is free software; you can redistribute it and/or modify
# it under the terms of the GNU General Public License version 2 as
# published by the Free Software Foundation.
[CmdletBinding()]
param([string]$Tools = (Join-Path $PSScriptRoot '..\build'))
. (Join-Path $PSScriptRoot 'common.ps1')
$Tools = (Resolve-Path $Tools).ProviderPath
$work = New-WorkFolder 'outside'
$failed = 0

function Test-That([string]$Name, [bool]$Good, $Detail = '') {
    if (!$Good) { $script:failed++; Write-Host "FAILED: $Name $Detail" -ForegroundColor Red }
}
function Invoke-Tool([string]$Tool, [string[]]$Arguments) {
    $script:text = & "$Tools\$Tool.exe" @Arguments 2>&1 | Out-String
    $LASTEXITCODE
}
function New-F2fs([string]$Path, [string]$Source, [string[]]$Options = @()) {
    [F2fsTestFile]::Create($Path, 128MB).Dispose()
    $null = Invoke-Tool 'mkfs.f2fs' ($Options + $Path)
    $code = Invoke-Tool 'sload.f2fs' '-f', $Source, $Path
    Test-That "loading of $Source" ($code -eq 0) $text
}
# What is in the work folder besides the images
function Get-Outside { (Get-ChildItem $work -Recurse -Force | Where-Object Name -notlike '*.img').FullName -join "`n" }

try {
    $old = [Console]::OutputEncoding
    [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
    $source = (New-Item -ItemType Directory "$work\source\sub").Parent.FullName
    [IO.File]::WriteAllText("$source\victim", 'new')
    [IO.File]::WriteAllText("$source\sub\inner", 'inner')
    New-F2fs "$work\good.img" $source

    # Links that wait in the target folder
    $target = (New-Item -ItemType Directory "$work\elsewhere").FullName
    $out = (New-Item -ItemType Directory "$work\out1").FullName
    $null = New-Item -ItemType Junction "$out\sub" -Target $target
    $code = Invoke-Tool 'dump.f2fs' '-r', '-f', '-o', $out, "$work\good.img"
    Test-That 'a junction in the way' ($code -eq 255 -and $text -match 'Cannot dump sub: There is a link with this name') $text
    Test-That 'nothing behind the junction' (!(Get-ChildItem $target))
    Test-That 'the other file' ([IO.File]::ReadAllText("$out\victim") -eq 'new')

    # Things of another kind, other upper and lower case, and a file in use
    $out = (New-Item -ItemType Directory "$work\out2\victim").Parent.FullName
    [IO.File]::WriteAllText("$out\sub", 'old')
    $code = Invoke-Tool 'dump.f2fs' '-r', '-f', '-o', $out, "$work\good.img"
    Test-That 'a folder in place of a file' ($code -eq 255 -and $text -match 'Cannot dump victim: ') $text
    Test-That 'a file in place of a folder' ($text -match 'Cannot dump sub: There is something else' -and [IO.File]::ReadAllText("$out\sub") -eq 'old') $text
    $out = (New-Item -ItemType Directory "$work\out3\SUB").Parent.FullName
    [IO.File]::WriteAllText("$out\Victim", 'old')
    $code = Invoke-Tool 'dump.f2fs' '-r', '-f', '-o', $out, "$work\good.img"
    Test-That 'names in other case' ($code -eq 255 -and [regex]::Matches($text, 'differs only in upper and lower case').Count -eq 2 -and
        [IO.File]::ReadAllText("$out\Victim") -eq 'old') $text
    $out = (New-Item -ItemType Directory "$work\out4").FullName
    [IO.File]::WriteAllText("$out\victim", 'old and longer')
    $lock = [IO.File]::Open("$out\victim", 'Open', 'Read', 'None')
    $code = Invoke-Tool 'dump.f2fs' '-r', '-f', '-o', $out, "$work\good.img"
    $lock.Dispose()
    Test-That 'a file in use' ($code -eq 255 -and [IO.File]::ReadAllText("$out\victim") -eq 'old and longer') $text
    $code = Invoke-Tool 'dump.f2fs' '-r', '-f', '-o', $out, "$work\good.img"
    Test-That 'over an older file' ($code -eq 0 -and [IO.File]::ReadAllText("$out\victim") -eq 'new') $text

    # Names that inject.f2fs puts into the image, as nobody could load them. It
    # needs a file whose name is at least as long.
    [IO.File]::WriteAllText("$source\victim-with-a-long-name", 'new')
    New-F2fs "$work\good.img" $source
    $null = Invoke-Tool 'fsck.f2fs' '-t', '-N', "$work\good.img"
    $ino = [regex]::Match($text, 'victim-with-a-long-name <ino = (0x[0-9a-f]+)>').Groups[1].Value
    $sub = [regex]::Match($text, 'sub <ino = (0x[0-9a-f]+)>').Groups[1].Value
    Test-That 'numbers of the files' ($ino -and $sub) $text
    $n = 0
    $names = '../evil', '..\evil', '../../evil', '..\..\evil', '/evil', '\evil', 'C:evil', 'C:\evil', '\\.\NUL', 'NUL', 'CON.txt',
        'victim:evil', '..', '.', '...', 'evil.', 'evil ', '%TEMP%', "\\.\PhysicalDrive99"
    foreach ($name in $names) {
        $n++
        $image = "$work\bad.img"
        [IO.File]::Copy("$work\good.img", $image, $true)
        $code = Invoke-Tool 'inject.f2fs' '--dent', '--mb', 'filename', '--nid', $ino, '--str', $name, $image
        Test-That "a file called $name" ($code -eq 0) $text
        $before = Get-Outside
        $out = "$work\deep\in\here\$n"
        $null = New-Item -ItemType Directory $out
        $code = Invoke-Tool 'dump.f2fs' '-r', '-f', '-o', $out, $image
        $made = [F2fsTree]::new($out)
        $after = (Get-Outside) -split "`n" | Where-Object { $_ -notlike "$work\deep*" -and $_ -notin ($before -split "`n") }
        Test-That "$name stays inside" (!$after) ($after -join ', ')
        # The original leaves out the first two, which each folder has.
        $count = $name -cin '.', '..' ? 2 : 3
        $kept = $name -cin '.', '..' ? 'inner' : $name.Replace('/', "$([char]0xef)$([char]0x80)$([char]0xaf)")
        Test-That "the file called $name" (@($made.Files).Count -eq $count -and ($made.Files -join '|').Contains($kept)) ($made.Files -join '|')
        Test-That "the real files for $name" ((Get-ChildItem -LiteralPath $out -Force | Where-Object { $_.Name -match '[\\/:]|^\.+$' }).Count -eq 0)
    }

    # fsck.f2fs offers to save files that are in no folder any more.
    foreach ($answer in 'n', 'y') {
        [IO.File]::Copy("$work\good.img", $image, $true)
        $code = Invoke-Tool 'inject.f2fs' '--dent', '--mb', 'filename', '--nid', $ino, '--str', '..\..\evil', $image
        $code = Invoke-Tool 'inject.f2fs' '--dent', '--mb', 'd_bitmap', '--nid', $ino, '--val', '0', $image
        Test-That 'a file in no folder' ($code -eq 0) $text
        $out = (New-Item -ItemType Directory "$work\lost-$answer").FullName
        Push-Location $out
        $output = $answer, 'y', 'y' | & "$Tools\fsck.f2fs.exe" -f $image 2>&1 | Out-String
        Pop-Location
        Test-That 'question about lost files' $output.Contains('Do you want to restore lost files into ./lost_found/? [Y/N]') $output
        $saved = @(Get-ChildItem $out -Recurse -File -Force)
        $wanted = $answer -eq 'y' ? "$out\lost_found\victim-with-a-long-name" : ''
        Test-That "lost files after $answer" (($saved.FullName -join '|') -eq $wanted) ($saved.FullName -join '|')
        if ($wanted) { Test-That 'content of the lost file' ([IO.File]::ReadAllText($wanted) -eq 'new') }
    }

    # Folders in folders far beyond 260 characters
    $deep = "\\?\$work\levels"
    $path = $deep
    foreach ($i in 1..1200) { $path += '\0123456789' }
    $null = [IO.Directory]::CreateDirectory($path)
    [IO.File]::WriteAllText("$path\end", 'end')
    New-F2fs "$work\levels.img" "$work\levels"
    $code = Invoke-Tool 'fsck.f2fs' '-f', "$work\levels.img"
    Test-That 'a check of 1200 levels' ($code -eq 0) $code
    $code = Invoke-Tool 'dump.f2fs' '-r', '-f', '-o', "$work\levels2", "$work\levels.img"
    $end = "\\?\$work\levels2" + $path.Substring($deep.Length) + '\end'
    Test-That '1200 levels' ($code -eq 0 -and [IO.File]::Exists($end) -and [IO.File]::ReadAllText($end) -eq 'end') $code
    [IO.Directory]::Delete("\\?\$work\levels2", $true)

    # A junction to a folder above must not be followed.
    $loop = (New-Item -ItemType Directory "$work\loop").FullName
    $null = New-Item -ItemType Junction "$loop\up" -Target $loop
    New-F2fs "$work\loop.img" $loop
    $null = Invoke-Tool 'fsck.f2fs' '-t', '-N', "$work\loop.img"
    Test-That 'a junction is a link' ([regex]::Matches($text, 'ino = ').Count -eq 1) $text

    # A map of a link needs no file, and there is no folder for one.
    $up = [regex]::Match($text, 'up <ino = (0x[0-9a-f]+)>').Groups[1].Value
    $before = Get-Outside
    $code = Invoke-Tool 'dump.f2fs' '-M', '-L', '-i', $up, "$work\loop.img"
    Test-That 'a map of a link' ($up -and $code -eq 0 -and (Get-Outside) -eq $before) "$code $text"

    # What cannot be loaded stops sload.f2fs before it changes the image.
    $before = [F2fsTestFile]::Hash("$work\good.img")
    $long = (New-Item -ItemType Directory "$work\long\sub").FullName
    [IO.File]::WriteAllText("$long\$('가' * 86)", '258 bytes')
    foreach ($case in @("$work\long", 'longer than 255 bytes in UTF-8: 가{86}'), @("$work\missing", 'Cannot read the folder'), @("$source\victim", 'Cannot read the folder')) {
        $code = Invoke-Tool 'sload.f2fs' '-f', $case[0], "$work\good.img"
        Test-That "loading of $($case[0])" ($code -eq 255 -and $text -match $case[1]) "$code $text"
        Test-That "the image after $($case[0])" ([F2fsTestFile]::Hash("$work\good.img") -ceq $before)
    }

    # dump.f2fs never changes the image, not even its date.
    $date = (Get-Item "$work\good.img").LastWriteTimeUtc
    $null = Invoke-Tool 'dump.f2fs' '-r', '-f', '-o', "$work\last", "$work\good.img"
    Test-That 'the image after dump.f2fs' ([F2fsTestFile]::Hash("$work\good.img") -ceq $before -and
        (Get-Item "$work\good.img").LastWriteTimeUtc -eq $date)
} finally {
    [Console]::OutputEncoding = $old
    # .NET 10 (PowerShell 7.6) removes junctions in a folder, but reports an error.
    foreach ($junction in "$work\out1\sub", "$work\loop\up") {
        if (Test-Path $junction) { [IO.Directory]::Delete($junction) }
    }
    [IO.Directory]::Delete("\\?\$work", $true)
}
if ($failed) { throw "$failed checks failed." }
"Files outside of the image were handled as expected ($($names.Count) hostile names)."
