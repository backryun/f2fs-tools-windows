# Runs dump, resize, defrag, inject and f2fslabel of Windows and of Linux on
# copies of an image, and compares exit codes, output, every byte of the images,
# and what dump.f2fs writes.
#
# This program is free software; you can redistribute it and/or modify
# it under the terms of the GNU General Public License version 2 as
# published by the Free Software Foundation.
[CmdletBinding()]
param(
    # An image, or one packed as .gz or .xz
    [Parameter(Mandatory)][string]$Image,
    # Folder with the Linux tools, as a path inside WSL
    [Parameter(Mandatory)][string]$LinuxTools,
    # Library made from fixed-time.c, as a path inside WSL
    [Parameter(Mandatory)][string]$FixedTime,
    [string]$Distribution,
    [string]$Tools = (Join-Path $PSScriptRoot '..\build'),
    # Only the cases whose names and arguments match
    [string]$Case = '.',
    [int]$Jobs = 6
)
. (Join-Path $PSScriptRoot 'common.ps1')
$Tools = (Resolve-Path $Tools).ProviderPath
$work = New-WorkFolder 'tools'
$shared = (New-Item -ItemType Directory "$work\shared").FullName
$title = Split-Path -Leaf $Image

$distro = $Distribution ? @('-d', $Distribution) : @()
$script = ConvertTo-WslPath (Join-Path $PSScriptRoot 'linux.sh')
$sharedPath = ConvertTo-WslPath $shared
$imagePath = ConvertTo-WslPath $Image
$linux = Start-ThreadJob -ThrottleLimit 64 {
    wsl.exe @using:distro -- bash $using:script tools $using:LinuxTools $using:sharedPath $using:Jobs $using:imagePath $using:FixedTime 2>&1
    if ($LASTEXITCODE) { throw 'The Linux half failed.' }
}
while (!(Test-Path "$shared\prepared")) {
    if ($linux.State -notin 'NotStarted', 'Running') { Receive-Job $linux; throw 'The Linux half ended early.' }
    Start-Sleep -Milliseconds 200
}

$base = "$shared\base.img"
$stream = [IO.File]::OpenRead($base)
$super = [byte[]]::new(128)
$stream.Position = 1024
$null = $stream.Read($super, 0, 128)
$size = $stream.Length
$stream.Dispose()
$original = [F2fsTestFile]::Hash($base)
$blockSize = 1 -shl [BitConverter]::ToInt32($super, 16)
$blocks = [BitConverter]::ToUInt64($super, 36)
$main = [BitConverter]::ToUInt32($super, 92)
$segment = 512
$sectors = $blocks * $blockSize / 512

# tool; arguments; answers; size of the file
$lines = @(
    'f2fslabel;img;'
    'f2fslabel;img NEW-label;'
    'f2fslabel;img 새이름💾;'
    "f2fslabel;img $('x' * 513);"
    'f2fslabel;img one two;'
    'f2fslabel;-V;'
    'dump.f2fs;-V;'
    'dump.f2fs;img;'
    'dump.f2fs;-i 3 img;n\n'
    'dump.f2fs;-i 0x3 -d 3 img;n\n'
    'dump.f2fs;-r img;n\n'
    'dump.f2fs;-r -N img;'
    'dump.f2fs;-r -y -d 1 img;'
    'dump.f2fs;-r -o out img;y\n'
    'dump.f2fs;-r -f -L -o out img;'
    'dump.f2fs;-r -M img;'
    'dump.f2fs;-n 0~-1 -s 0~-1 -a 0~-1 img;'
    'dump.f2fs;-n 3~20 -s 1~4 -a 2~3 img;'
    'dump.f2fs;-I 3 img;'
    'dump.f2fs;-I 4 img;'
    'dump.f2fs;-b 0 img;'
    "dump.f2fs;-b $main img;"
    "dump.f2fs;-b 0x$('{0:x}' -f ($main + $segment)) -d 1 img;"
    "dump.f2fs;-b $($main + 1) img;"
    "dump.f2fs;-b $($main - 1) img;"
    "dump.f2fs;-b $($main + $segment * 3) -d 1 img;"
    'dump.f2fs;-b 99999999 img;'
    'dump.f2fs;-H img;'
    'dump.f2fs;-i 4 img extra;'
    foreach ($nid in 4..24) { "dump.f2fs;-i $nid -f -d 1 img;"; "dump.f2fs;-i $nid -M img;" }
    'defrag.f2fs;-V;'
    'defrag.f2fs;img;'
    'defrag.f2fs;-d 1 -i img;'
    "defrag.f2fs;-s $main -l $segment -t $($main + 6 * $segment) img;"
    "defrag.f2fs;-s 0x$('{0:x}' -f ($main + 2 * $segment)) -l 0x$('{0:x}' -f ($segment * 3)) -t $($main + 9 * $segment) img;"
    "defrag.f2fs;-i -s $($main + 5 * $segment) -l 64 -t $($main + 5 * $segment - 1) img;"
    "defrag.f2fs;-s $main -l 8 -t $main img;"
    'defrag.f2fs;-s 999999999 img;'
    'defrag.f2fs;-H img;'
    'resize.f2fs;-V;'
    'resize.f2fs;img;n\n'
    'resize.f2fs;img;x\ny\n'
    'resize.f2fs;-F img;'
    "resize.f2fs;-F -t $($sectors * 2) img;"
    foreach ($factor in 1.5, 2, 4, 8) { "resize.f2fs;-F -d 1 img;;$([long]($size * $factor / 2MB) * 2MB)" }
    "resize.f2fs;-F -o 10 img;;$($size * 2)"
    "resize.f2fs;-s -F img;;$($size * 2)"
    "resize.f2fs;-s img;y\n;$($size * 2)"
    "resize.f2fs;-g android img;;$($size * 2)"
    "resize.f2fs;-F -f -t $($sectors * 3) img;;$($size * 4)"
    foreach ($part in 0.9, 0.75, 0.5) { "resize.f2fs;-s -F -t $([long]($sectors * $part / 4096) * 4096) img;" }
    "resize.f2fs;-F -t $([long]($sectors / 2)) img;"
    'inject.f2fs;-V;'
    'inject.f2fs;img;'
    foreach ($help in '--sb 0', '--cp 0', '--nat 0', '--sit 0', '--ssa', '--node', '--dent') { "inject.f2fs;$help -h;" }
    'inject.f2fs;--sb 3 --mb magic --val 1 img;'
    'inject.f2fs;--dry-run --node --mb i_mode --nid 3 --val 1 -d 1 img;'
    Get-Content (Join-Path $PSScriptRoot 'fsck-injections.txt') | ForEach-Object { "inject.f2fs;$_ img;" }
)
$number = 0
$cases = @(foreach ($line in $lines) {
    $number++
    $tool, $arguments, $answers, $newSize = $line.Split(';')
    $name = "$($tool -replace '\.f2fs')-$number"
    if ("$name $arguments" -match $Case) { "$name;$tool;$arguments;$answers;$newSize" }
})
$common = Join-Path $PSScriptRoot 'common.ps1'
$cases | ForEach-Object -ThrottleLimit $Jobs -Parallel {
    . $using:common
    $name, $tool, $arguments, $answers, $size = $_.Split(';')
    $run = [scriptblock]::Create($RunTool)
    $folder = (New-Item -ItemType Directory "$using:work\$name").FullName
    [F2fsTestFile]::Copy($using:base, "$folder\img")
    if ($size) {
        $stream = [IO.File]::OpenWrite("$folder\img")
        $stream.SetLength([long]$size)
        $stream.Dispose()
    }
    $start = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    $exit = & $run "$using:Tools\$tool.exe" $folder $arguments $answers.Replace('\n', "`n") "$using:shared\$name.windows.txt"
    $end = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    $hash = [F2fsTestFile]::Hash("$folder\img")
    Remove-Item "$folder\img"
    $tree = [F2fsTree]::new($folder)
    foreach ($list in 'files', 'links', 'folders', 'zeros') {
        [IO.File]::WriteAllText("$using:shared\$name.windows.$list", $tree.$list -join "`0", [Text.Encoding]::Latin1)
    }
    # The tool has printed the sizes that such files must have.
    $output = [IO.File]::ReadAllText("$using:shared\$name.windows.txt")
    foreach ($large in $tree.LargeSizes) {
        if (!$output.Contains(": $large (bytes)")) { $exit = 'wrong-size' }
    }
    [IO.File]::WriteAllText("$using:shared\$name.windows", "$exit`n$hash`n$start`n$end`n")
}
[IO.File]::WriteAllText("$shared\cases.new", ($cases -join "`n"))
Rename-Item "$shared\cases.new" 'cases'
$linux | Receive-Job -Wait -AutoRemoveJob | Out-Host

function Get-Output([string]$Path) {
    # Linux keeps extended attributes as far as it may, and Windows does not.
    (Get-CleanOutput $Path) `
        -replace '(?m)^(XATTR index |Unknown xattr index |\[dump_xattr\] |Info: The extended attributes of ).*\n' `
        -replace '(?m)^\S*[\\/](\w+)(\.f2fs)?(\.exe)?: ', '$1: ' `
        -replace '(this \w+ into )\S*[\\/](?=\w+/\?)', '$1' `
        -replace '(?m)^\tError: Cannot dump .*: Another name differs only in upper and lower case\n', ''
}
$results = foreach ($case in $cases) {
    $name, $tool, $arguments, $null = $case.Split(";")
    $windows = [IO.File]::ReadAllLines("$shared\$name.windows")
    $reference = [IO.File]::ReadAllLines("$shared\$name.linux")
    $exit = $windows[0] -match "^-?\d+$" ? (Get-Exit $windows[0]) : $windows[0]
    $other = Get-Exit $reference[0] -Linux
    # Windows cannot have two names that only differ in case, and says so.
    $output = [IO.File]::ReadAllText("$shared\$name.windows.txt")
    $twins = [regex]::Matches($output, '(?m)^\tError: Cannot dump (.*): Another name differs only in upper and lower case').ForEach({
        [Text.Encoding]::Latin1.GetString([Text.Encoding]::UTF8.GetBytes($_.Groups[1].Value)) })
    if ($twins) { $exit = $exit -eq '255' -and $output -notmatch '(?m)^\tError: Cannot dump (?!.*: Another name differs)' ? $other : 'error' }
    $onlyLooks = $tool -eq 'dump.f2fs' -or ($tool -eq 'f2fslabel' -and $arguments -ceq 'img')
    $folderMap = $false
    $tree = foreach ($list in 'files', 'links', 'folders') {
        $ours = [Collections.Generic.HashSet[string]]::new([F2fsTree]::Read("$shared\$name.windows.$list"), [StringComparer]::Ordinal)
        $theirs = [Collections.Generic.HashSet[string]]::new([F2fsTree]::Read("$shared\$name.linux.$list"), [StringComparer]::Ordinal)
        $missing = @($theirs.Where({ !$ours.Contains($_) }))
        $more = @($ours.Where({ !$theirs.Contains($_) }))
        # Two mistakes of the original: -M for a folder also writes its files,
        # and without -L a link with a long text becomes a file of zeros.
        if ($arguments -cmatch '-M' -and $missing) { $missing = @(); $folderMap = $true }
        if ($list -eq 'files' -and $missing) {
            $zeros = [Collections.Generic.HashSet[string]]::new([F2fsTree]::Read("$shared\$name.windows.zeros"), [StringComparer]::Ordinal)
            $wrong = @($missing.Where({ $zeros.Contains($_) })).ForEach({ $_.Substring(66) })
            $missing = @($missing.Where({ !$zeros.Contains($_) }))
            $more = @($more.Where({ $_.Substring(66) -cnotin $wrong }))
        }
        $missing = @($missing.Where({ ($_ -split "`t")[0].Split('/')[-1] -cnotin $twins }))
        if ($missing -or $more) { $list }
    }
    [pscustomobject]@{
        Name = $name
        Arguments = $arguments
        Exit = $exit -eq $other ? $exit : "$exit / $other"
        # Those that only look must not change it, even if the original does.
        Image = $windows[1] -ceq ($onlyLooks ? $original : $reference[1])
        Output = ($exit -eq 'crash' -and $other -eq 'crash') -or $folderMap -or
            (Get-Output "$shared\$name.windows.txt") -ceq (Get-Output "$shared\$name.linux.txt")
        Differs = $tree -join ' '
    }
}
$bad = @($results | Where-Object { $_.Exit -match '/' -or !$_.Image -or !$_.Output -or $_.Differs })
$exits = ($results | Group-Object Exit | Sort-Object Name | ForEach-Object { "$($_.Name): $($_.Count)" }) -join ', '
if ($bad) {
    $bad | Format-Table -AutoSize | Out-String -Width 160 | Out-Host
    throw "$title`: $($bad.Count) of $(@($results).Count) cases differ. The outputs are in $shared."
}
[IO.Directory]::Delete("\\?\$work", $true)
"$title`: all $(@($results).Count) cases are the same (exit codes $exits)."
