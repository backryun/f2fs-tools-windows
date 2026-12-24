# Checks and repairs copies of an image with the Windows and the Linux
# fsck.f2fs, and compares exit codes, output and every byte of the images.
# Some copies are healthy, some were broken by inject.f2fs, and some have
# random changes, which are the same for the same seed.
#
# This program is free software; you can redistribute it and/or modify
# it under the terms of the GNU General Public License version 2 as
# published by the Free Software Foundation.
[CmdletBinding()]
param(
    # An image, or one packed as .gz or .xz
    [Parameter(Mandatory)][string]$Image,
    # Folder with the Linux fsck.f2fs and inject.f2fs, as a path inside WSL
    [Parameter(Mandatory)][string]$LinuxTools,
    # Library made from fixed-time.c, as a path inside WSL
    [Parameter(Mandatory)][string]$FixedTime,
    [string]$Distribution,
    [string]$Tools = (Join-Path $PSScriptRoot '..\build'),
    [int]$RandomChanges = 20,
    [int]$Seed = 1,
    [switch]$SkipInjections,
    [int]$Jobs = 6
)
. (Join-Path $PSScriptRoot 'common.ps1')
$fsck = (Resolve-Path (Join-Path $Tools 'fsck.f2fs.exe')).ProviderPath
$work = New-WorkFolder 'fsck'
$shared = (New-Item -ItemType Directory "$work\shared").FullName
$injections = @($SkipInjections ? @() : (Get-Content (Join-Path $PSScriptRoot 'fsck-injections.txt')))
[IO.File]::WriteAllText("$shared\injections", ($injections.ForEach({ "$_`n" }) -join ''))

$distro = $Distribution ? @('-d', $Distribution) : @()
$script = ConvertTo-WslPath (Join-Path $PSScriptRoot 'linux.sh')
$sharedPath = ConvertTo-WslPath $shared
$imagePath = ConvertTo-WslPath $Image
$linux = Start-ThreadJob -ThrottleLimit 64 {
    wsl.exe @using:distro -- bash $using:script fsck $using:LinuxTools $using:sharedPath $using:Jobs $using:imagePath $using:FixedTime 2>&1
    if ($LASTEXITCODE) { throw 'The Linux half failed.' }
}
while (!(Test-Path "$shared\prepared")) {
    if ($linux.State -notin 'NotStarted', 'Running') { Receive-Job $linux; throw 'The Linux half ended early.' }
    Start-Sleep -Milliseconds 200
}

# Random changes go to blocks in use, half of them before the main area.
$base = "$shared\base.img"
$stream = [IO.File]::OpenRead($base)
$super = [byte[]]::new(96)
$stream.Position = 1024
$null = $stream.Read($super, 0, 96)
$blockSize = 1 -shl [BitConverter]::ToInt32($super, 16)
$mainStart = [long][BitConverter]::ToUInt32($super, 92) * $blockSize
$used = [F2fsTestFile]::UsedBlocks($base)
$used = @{ meta = $used.Where({ $_ -lt $mainStart }); main = $used.Where({ $_ -ge $mainStart }) }
$stream.Dispose()

$random = [Random]::new($Seed)
$patches = @(for ($i = 1; $i -le $RandomChanges; $i++) {
    $area = $used[$i % 2 ? 'main' : 'meta']
    $block = $area[$random.Next($area.Count)]
    $lines = switch ($i % 7) {
        # One byte, several in the head of an inode, or in a node footer
        { $_ -le 2 } { ,@($block + $random.Next(4096)) }
        { $_ -in 3, 4 } { ,@(1..3 | ForEach-Object { $block + $random.Next(400) }) }
        5 { ,@($block - $block % $blockSize + $blockSize - 1 - $random.Next(24)) }
        6 { "$block zero-block" }
    }
    $lines = $lines | ForEach-Object { $_ }  | ForEach-Object {
        $_ -is [string] ? $_ : "$_ $([Convert]::ToString((0, 255, $random.Next(256))[$random.Next(3)], 8))" }
    [IO.File]::WriteAllText("$shared\random-$i.patch", (@($lines).ForEach({ "$_`n" }) -join ''))
    "random-$i"
})
$patches += for ($i = 1; $i -le $injections.Count; $i++) {
    if ((Get-Item "$shared\inject-$i.patch").Length) { "inject-$i" }
}

$no = 'n\n' * 8
$cases = @(
    $number = 0
    foreach ($arguments in '-f img', '-a img', 'img', '--dry-run img', '-p img', '-p 1 img', '-p2 img', '-l img',
        '-t -N img', '-M img', '-d 3 -N img', 'img -f -c 1024 --debug-cache', '--kernel-check img',
        '-f --nolinear-lookup=1 img', '-g android img', '-q 0 -f img', '-f -O lost_found img',
        '-S img', 'img extra', '-z img', '-d', '-d x img', '-V', 'missing', '--dry img', '-m 4 -c 2000 img') {
        $number++
        "healthy-$number;;$arguments;$no"
    }
    foreach ($patch in $patches) {
        $number++
        "$patch-repair;$patch.patch;-f img;$no"
        $other = '-a img', 'img', '--dry-run -f img', '-p 1 img', '-d 1 -N img', '-p img'
        $answers = $number % 6 -eq 1 ? 'n\ny\nn\nn\nn\n' : $no
        "$patch-other;$patch.patch;$($other[$number % 6]);$answers"
    }
)
$cases | ForEach-Object -ThrottleLimit $Jobs -Parallel {
    $name, $patch, $arguments, $answers = $_.Split(';')
    $run = [scriptblock]::Create($using:RunTool)
    $folder = (New-Item -ItemType Directory "$using:work\$name").FullName
    [F2fsTestFile]::Copy($using:base, "$folder\img")
    if ($patch) {
        $stream = [IO.File]::OpenWrite("$folder\img")
        foreach ($line in [IO.File]::ReadAllLines("$using:shared\$patch")) {
            $offset, $byte = $line.Split(' ')
            $stream.Position = [long]$offset
            if ($byte -eq 'zero-block') { $stream.Write([byte[]]::new(4096), 0, 4096) }
            else { $stream.WriteByte([Convert]::ToByte($byte, 8)) }
        }
        $stream.Dispose()
    }
    $start = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    $exit = & $run $using:fsck $folder $arguments $answers.Replace('\n', "`n") "$using:shared\$name.windows.txt"
    $end = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    $hash = [F2fsTestFile]::Hash("$folder\img")
    Remove-Item "$folder\img"
    [IO.File]::WriteAllText("$using:shared\$name.windows", "$exit`n$hash`n$start`n$end`n")
}
[IO.File]::WriteAllText("$shared\cases.new", ($cases -join "`n"))
Rename-Item "$shared\cases.new" 'cases'
$linux | Receive-Job -Wait -AutoRemoveJob | Out-Host

# Some changes crash fsck.f2fs itself. The number and the output differ then:
# Linux reports a signal, and Windows an NTSTATUS or 3 for abort().
function Get-Exit([int]$Code, [switch]$Linux) {
    ($Linux ? ($Code -gt 128 -and $Code -lt 160) : ($Code -lt 0 -or $Code -eq 3)) ? 'crash' : "$Code"
}
$results = foreach ($case in $cases) {
    $name = $case.Split(';')[0]
    $windows = [IO.File]::ReadAllLines("$shared\$name.windows")
    $reference = [IO.File]::ReadAllLines("$shared\$name.linux")
    $exit = Get-Exit $windows[0]
    $other = Get-Exit $reference[0] -Linux
    [pscustomobject]@{
        Name = $name
        Exit = $exit -eq $other ? $exit : "$exit / $other"
        Image = $windows[1] -ceq $reference[1]
        Output = ($exit -eq 'crash' -and $other -eq 'crash') -or
            (Get-CleanOutput "$shared\$name.windows.txt") -ceq (Get-CleanOutput "$shared\$name.linux.txt")
    }
}
$title = Split-Path -Leaf $Image
$bad = @($results | Where-Object { $_.Exit -match '/' -or !$_.Image -or !$_.Output })
$exits = ($results | Group-Object Exit | Sort-Object Name | ForEach-Object { "$($_.Name): $($_.Count)" }) -join ', '
if ($bad) {
    $bad | Format-Table | Out-Host
    throw "$title`: $($bad.Count) of $(@($results).Count) cases differ. The outputs are in $shared."
}
Remove-Item -Recurse -Force $work
"$title`: all $(@($results).Count) cases are the same (exit codes $exits)."
