# Loads folders into images with sload.f2fs of Windows and of Linux, and
# compares the images byte by byte.
#
# The folder is made on Linux, with names that Windows does not allow, random
# bytes in names, links, and owners and modes. It gets to Windows through an
# image: dump.f2fs -L -P takes it out there, and sload.f2fs -P loads it again.
#
# This program is free software; you can redistribute it and/or modify
# it under the terms of the GNU General Public License version 2 as
# published by the Free Software Foundation.
[CmdletBinding()]
param(
    # Folder with the Linux tools, as a path inside WSL
    [Parameter(Mandatory)][string]$LinuxTools,
    # Library made from fixed-time.c, as a path inside WSL
    [Parameter(Mandatory)][string]$FixedTime,
    [string]$Distribution,
    [string]$Tools = (Join-Path $PSScriptRoot '..\build'),
    [int]$Seed = 1,
    [int]$Jobs = 4
)
. (Join-Path $PSScriptRoot 'common.ps1')
$Tools = (Resolve-Path $Tools).ProviderPath
$work = New-WorkFolder 'sload'
$shared = (New-Item -ItemType Directory "$work\shared").FullName

# name; mkfs.f2fs arguments; size; sload.f2fs arguments
$cases = @(
    'plain;;256M;'
    'large-blocks;-b 16384;1G;'
    'features;-O extra_attr,inode_checksum,sb_checksum,inode_crtime,lost_found;256M;'
    'quota;-O extra_attr,project_quota,quota,compression;256M;'
    'fold;-C utf8 -O extra_attr;256M;'
    'read-only;-O ro,extra_attr;256M;'
    'mount-point;;256M;-t /data -d 1'
    'debug;-O extra_attr,inode_checksum;256M;-d 2'
)
# With flexible_inline_xattr the original damages large files, so that is only
# tested on Windows, by taking the files out again.
$flexible = '-q', '-f', '-O', 'extra_attr,inode_checksum,flexible_inline_xattr'
[IO.File]::WriteAllText("$shared\cases", ($cases -join "`n"))
$distro = $Distribution ? @('-d', $Distribution) : @()
$script = ConvertTo-WslPath (Join-Path $PSScriptRoot 'linux.sh')
$sharedPath = ConvertTo-WslPath $shared
$linux = Start-ThreadJob -ThrottleLimit 64 {
    wsl.exe @using:distro -- bash $using:script sload $using:LinuxTools $using:sharedPath $using:Jobs $using:Seed $using:FixedTime 2>&1
    if ($LASTEXITCODE) { throw 'The Linux half failed.' }
}
while (!(Test-Path "$shared\prepared")) {
    if ($linux.State -notin 'NotStarted', 'Running') { Receive-Job $linux; throw 'The Linux half ended early.' }
    Start-Sleep -Milliseconds 200
}

function Get-Output([string]$Path) {
    # The folders have different places, and their sizes are those of the
    # filesystem they are in.
    (Get-CleanOutput $Path) -replace '(?m)^(Info: Create )[\s\S]*? -> ', '$1' -replace '(type=2, .*? size=)\d+', '$1'
}
$common = Join-Path $PSScriptRoot 'common.ps1'
$results = $cases | ForEach-Object -ThrottleLimit $Jobs -Parallel {
    . $using:common
    $name, $format, $size, $arguments = $_.Split(';')
    $folder = (New-Item -ItemType Directory "$using:work\$name").FullName
    $run = [scriptblock]::Create($RunTool)
    $output = "$using:shared\$name.windows.txt"
    $problem = $null

    [F2fsTestFile]::Copy("$using:shared\$name.loaded", "$folder\loaded")
    $exit = & $run "$using:Tools\dump.f2fs.exe" $folder '-r -f -L -P -o tree loaded' '' "$using:shared\$name.dump.txt"
    if ($exit) { $problem = "dump.f2fs ended with $exit" }
    Remove-Item "$folder\loaded"
    # mkfs.f2fs makes this one.
    if ($format -match 'lost_found') { [IO.Directory]::Delete("$folder\tree\lost+found") }

    [F2fsTestFile]::Copy("$using:shared\$name.empty", "$folder\img")
    $start = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    $exit = & $run "$using:Tools\sload.f2fs.exe" $folder "-P -T 1700000000 $arguments -f tree img".Replace('  ', ' ') '' $output
    $end = [DateTimeOffset]::UtcNow.ToUnixTimeSeconds()
    $hash = [F2fsTestFile]::Hash("$folder\img")
    [IO.File]::WriteAllText("$using:shared\$name.windows", "$exit`n$hash`n$start`n$end`n")
    $check = & $run "$using:Tools\fsck.f2fs.exe" $folder '-N img' '' "$using:shared\$name.fsck.txt"
    [pscustomobject]@{
        Name = $name
        Exit = "$exit"
        Fsck = "$check"
        Image = $hash
        Problem = $problem
    }
}

$folder = (New-Item -ItemType Directory "$work\flexible").FullName
[F2fsTestFile]::Create("$folder\img", 256MB).Dispose()
$null = & "$Tools\mkfs.f2fs.exe" @flexible "$folder\img"
$null = & "$Tools\sload.f2fs.exe" -P -f "$work\plain\tree" "$folder\img"
$exits = @($LASTEXITCODE)
$null = & "$Tools\fsck.f2fs.exe" -f "$folder\img"
$exits += $LASTEXITCODE
Push-Location $folder
$null = & "$Tools\dump.f2fs.exe" -r -f -L -P -o tree img
$exits += $LASTEXITCODE
Pop-Location
$before = [F2fsTree]::new("$work\plain\tree")
$after = [F2fsTree]::new("$folder\tree")
$same = $exits -join ' ' -eq '0 0 0'
foreach ($list in 'Files', 'Links', 'Folders') { $same = $same -and ($before.$list -join "`0") -ceq ($after.$list -join "`0") }
if (!$same) { $results = @($results) + [pscustomobject]@{ Name = 'flexible'; Exit = '/'; Problem = "exit codes $($exits -join ', ')" } }

$null = New-Item "$shared\loaded"
$linux | Receive-Job -Wait -AutoRemoveJob | Out-Host
foreach ($result in $results | Where-Object Name -ne 'flexible') {
    $status, $hash = [IO.File]::ReadAllLines("$shared\$($result.Name).linux")
    # 1 is a success too: the check at the end has added something, like quotas.
    if ($result.Exit -ne $status -or $status -notin '0', '1') { $result.Exit += " / $status" }
    $same = $result.Image -ceq $hash
    if (!$same) {
        # The check at the end may have run into the next second.
        $start, $end = [IO.File]::ReadAllLines("$shared\$($result.Name).windows")[2, 3]
        $same = $start -ne $end -and [F2fsTestFile]::OnlyTimesDiffer(
            "$work\$($result.Name)\img", "$shared\$($result.Name).other", $start, $end)
    }
    $result.Image = $same
    $ours, $theirs = 'windows', 'linux' | ForEach-Object { Get-Output "$shared\$($result.Name).$_.txt" }
    $result | Add-Member Output ($ours -ceq $theirs)
}
$bad = @($results | Where-Object { $_.Exit -match '/' -or $_.Fsck -ne '0' -or !$_.Image -or !$_.Output -or $_.Problem })
if ($bad) {
    $bad | Format-Table -AutoSize | Out-String -Width 160 | Out-Host
    throw "$($bad.Count) of $(@($results).Count) folders differ. The outputs are in $shared."
}
[IO.Directory]::Delete("\\?\$work", $true)
"Seed ${Seed}: all $(@($results).Count) images are the same after dump.f2fs and sload.f2fs, and $($before.Files.Count) files with flexible_inline_xattr."
