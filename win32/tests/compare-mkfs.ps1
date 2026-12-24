# Formats image files with the Windows and the Linux mkfs.f2fs, and compares
# exit codes, output and every byte of the images.
#
# This program is free software; you can redistribute it and/or modify
# it under the terms of the GNU General Public License version 2 as
# published by the Free Software Foundation.
[CmdletBinding()]
param(
    # Folder with the Linux mkfs.f2fs, as a path inside WSL
    [Parameter(Mandatory)][string]$LinuxTools,
    [string]$Distribution,
    [string]$Tools = (Join-Path $PSScriptRoot '..\build'),
    # Only the cases whose name matches this pattern
    [string]$Name = '*'
)
. (Join-Path $PSScriptRoot 'common.ps1')
$mkfs = (Resolve-Path (Join-Path $Tools 'mkfs.f2fs.exe')).ProviderPath
$fixed = '-r -T 1700000000 -U 01234567-89ab-cdef-0123-456789abcdef -R 0:0'

$cases = foreach ($line in Get-Content (Join-Path $PSScriptRoot 'mkfs-cases.txt') -Encoding utf8) {
    if (!$line -or $line[0] -eq '#') { continue }
    $title, $files, $arguments = $line.Split(';').Trim()
    $arguments = if ($arguments[0] -eq '!') { $arguments.Substring(1).Trim() } else { "$fixed $arguments" }
    $sizes = if ($arguments.Contains('{b}')) { 4096, 16384 } else { 0 }
    foreach ($size in $sizes) {
        $scaled = $size -ne 16384 ? $files :
            [regex]::Replace($files, '(?<==)\d+', { 4 * [long]$args[0].Value })
        $case = [pscustomobject]@{ Name = $size ? "$title-$size" : $title; Files = $scaled
            Arguments = $arguments.Replace('{b}', $size) }
        if ($case.Name -like $Name) { $case }
    }
}
if (!$cases) { throw "No case matches $Name." }

$work = New-WorkFolder 'mkfs'
$shared = (New-Item -ItemType Directory "$work\shared").FullName
[IO.File]::WriteAllText("$shared\cases", (($cases.ForEach({ "$($_.Name);$($_.Files);$($_.Arguments)" })) -join "`n"))

$distro = $Distribution ? @('-d', $Distribution) : @()
$script = ConvertTo-WslPath (Join-Path $PSScriptRoot 'linux.sh')
$sharedPath = ConvertTo-WslPath $shared
# Large images one after another, to go easy on memory
$jobs = $cases.Files -match '=(\d\d|[5-9])G' ? 1 : 8
$linux = Start-ThreadJob -ThrottleLimit 64 {
    wsl.exe @using:distro -- bash $using:script mkfs $using:LinuxTools $using:sharedPath $using:jobs 2>&1
    if ($LASTEXITCODE) { throw 'The Linux half failed.' }
}

$cases | ForEach-Object -ThrottleLimit $jobs -Parallel {
    $case = $_
    $run = [scriptblock]::Create($using:RunTool)
    $folder = (New-Item -ItemType Directory "$using:work\$($case.Name)").FullName
    $names = foreach ($file in $case.Files.Split(',')) {
        $name, $size = $file.Split('=')
        $size, $fill = $size.Split('/')
        $bytes = if ($size -match '^(\d+)([MG])$') { [long]$Matches[1] * ($Matches[2] -eq 'G' ? 1GB : 1MB) } else { [long]$size }
        $stream = [F2fsTestFile]::Create("$folder\$name", $bytes)
        if ($fill) {
            $block = [byte[]]::new(1MB)
            [Array]::Fill($block, [Convert]::ToByte($fill, 16))
            for ($left = $bytes; $left -gt 0; $left -= $block.Length) {
                $stream.Write($block, 0, [Math]::Min($left, $block.Length))
            }
        }
        $stream.Dispose()
        $name
    }
    $exit = & $run $using:mkfs $folder $case.Arguments '' "$using:shared\$($case.Name).windows.txt"
    $result = @("$exit") + @($names).ForEach({
        [F2fsTestFile]::Hash("$folder\$_")
        Remove-Item "$folder\$_"
    })
    [IO.File]::WriteAllText("$using:shared\$($case.Name).windows", ($result -join "`n") + "`n")
}
$linux | Receive-Job -Wait -AutoRemoveJob | Out-Host

$results = foreach ($case in $cases) {
    $base = "$shared\$($case.Name)"
    $windows = [IO.File]::ReadAllLines("$base.windows")
    $reference = [IO.File]::ReadAllLines("$base.linux")
    [pscustomobject]@{
        Name = $case.Name
        Exit = $windows[0] -eq $reference[0] ? $windows[0] : "$($windows[0]) / $($reference[0])"
        Image = ($windows | Select-Object -Skip 1) -join ' ' -ceq (($reference | Select-Object -Skip 1) -join ' ')
        Output = (Get-CleanOutput "$base.windows.txt") -ceq (Get-CleanOutput "$base.linux.txt")
    }
}
$bad = @($results | Where-Object {
    $_.Exit -match '/' -or ($_.Exit -ne 0) -ne $_.Name.StartsWith('refuse-') -or !$_.Image -or !$_.Output })
$results | Group-Object Exit | ForEach-Object { "{0} cases with exit code {1}" -f $_.Count, $_.Name }
if ($bad) {
    $bad | Format-Table | Out-Host
    throw "$($bad.Count) of $(@($results).Count) cases differ. The outputs are in $shared."
}
Remove-Item -Recurse -Force $work
"All $(@($results).Count) cases are the same."
