# Operates f2fs-gui.exe through the messages of its controls: changes every
# field and compares the command line, then formats, checks and repairs images.
# The parts run at the same time, each with its own window.
#
# This program is free software; you can redistribute it and/or modify
# it under the terms of the GNU General Public License version 2 as
# published by the Free Software Foundation.
[CmdletBinding()]
param(
    [string]$Tools = (Join-Path $PSScriptRoot '..\build'),
    [ValidateSet('mkfs', 'fsck', 'others', 'images', 'files', 'tools', 'korean')]
    [string[]]$Part = ('mkfs', 'fsck', 'others', 'images', 'files', 'tools', 'korean')
)
. (Join-Path $PSScriptRoot 'common.ps1')
if (!('F2fsWindow' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
public static class F2fsWindow
{
    delegate bool Visit(IntPtr window, IntPtr data);
    [DllImport("user32")] static extern bool EnumWindows(Visit visit, IntPtr data);
    [DllImport("user32")] static extern bool EnumChildWindows(IntPtr parent, Visit visit, IntPtr data);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr window, StringBuilder name, int size);
    [DllImport("user32")] static extern int GetWindowThreadProcessId(IntPtr window, out int process);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageW(IntPtr window, int message, IntPtr wparam, StringBuilder lparam);
    [DllImport("user32", CharSet = CharSet.Unicode)] static extern IntPtr SendMessageW(IntPtr window, int message, IntPtr wparam, string lparam);
    [DllImport("user32")] public static extern IntPtr SendMessageW(IntPtr window, int message, IntPtr wparam, IntPtr lparam);
    [DllImport("user32")] public static extern bool PostMessageW(IntPtr window, int message, IntPtr wparam, IntPtr lparam);
    [DllImport("user32")] static extern IntPtr GetWindow(IntPtr window, int command);
    [DllImport("user32")] static extern IntPtr GetWindowLongPtrW(IntPtr window, int index);
    [DllImport("user32")] public static extern IntPtr GetParent(IntPtr window);
    [DllImport("user32")] public static extern int GetDlgCtrlID(IntPtr window);
    [DllImport("user32")] public static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32")] public static extern bool IsWindowEnabled(IntPtr window);

    public static string Class(IntPtr window)
    {
        var name = new StringBuilder(100);
        GetClassNameW(window, name, name.Capacity);
        return name.ToString();
    }
    public static IntPtr[] Children(IntPtr parent)
    {
        var found = new List<IntPtr>();
        EnumChildWindows(parent, (window, data) => { found.Add(window); return true; }, IntPtr.Zero);
        return found.ToArray();
    }
    public static IntPtr Top(int process, string name)
    {
        var found = IntPtr.Zero;
        EnumWindows((window, data) => {
            GetWindowThreadProcessId(window, out int owner);
            if (owner != process || !IsWindowVisible(window) || Class(window) != name)
                return true;
            found = window;
            return false;
        }, IntPtr.Zero);
        return found;
    }
    public static string Text(IntPtr window)
    {
        int length = (int)SendMessageW(window, 0x0e, IntPtr.Zero, IntPtr.Zero); // WM_GETTEXTLENGTH
        var text = new StringBuilder(length + 1);
        SendMessageW(window, 0x0d, (IntPtr)text.Capacity, text); // WM_GETTEXT
        return text.ToString();
    }
    public static void SetText(IntPtr window, string text) { SendMessageW(window, 0x0c, IntPtr.Zero, text); } // WM_SETTEXT
    // What a click leads to. BM_CLICK is lost if another window appears meanwhile.
    public static void Click(IntPtr button)
    {
        if (((int)GetWindowLongPtrW(button, -16) & 15) == 3) // BS_AUTOCHECKBOX
            SendMessageW(button, 0xf1, (IntPtr)(1 - (int)SendMessageW(button, 0xf0, IntPtr.Zero, IntPtr.Zero)), IntPtr.Zero); // BM_SETCHECK, BM_GETCHECK
        PostMessageW(GetParent(button), 0x111, (IntPtr)GetDlgCtrlID(button), button); // WM_COMMAND
    }
    // The text of a button, or of the label before any other field
    public static string Name(IntPtr window) { return Text(Class(window) == "Button" ? window : GetWindow(window, 3)); }
    public static string[] Entries(IntPtr list)
    {
        var entries = new string[(int)SendMessageW(list, 0x146, IntPtr.Zero, IntPtr.Zero)]; // CB_GETCOUNT
        for (int index = 0; index < entries.Length; index++)
        {
            var text = new StringBuilder(200);
            SendMessageW(list, 0x148, (IntPtr)index, text); // CB_GETLBTEXT
            entries[index] = text.ToString();
        }
        return entries;
    }
    public static void Select(IntPtr list, int index)
    {
        SendMessageW(list, 0x14e, (IntPtr)index, IntPtr.Zero); // CB_SETCURSEL
        // WM_COMMAND with CBN_SELCHANGE, as after a choice of the user
        SendMessageW(GetParent(list), 0x111, (IntPtr)(GetDlgCtrlID(list) | 1 << 16), list);
    }
    public static void SelectTab(IntPtr tabs, int index) { SendMessageW(tabs, 0x1330, (IntPtr)index, IntPtr.Zero); } // TCM_SETCURFOCUS
}
'@
}
$Tools = (Resolve-Path -LiteralPath $Tools).ProviderPath

if ($Part.Count -gt 1) {
    $script = $PSCommandPath
    $results = $Part | ForEach-Object -ThrottleLimit 7 -Parallel {
        try { & $using:script -Tools $using:Tools -Part $_ } catch { "FAILED $_"; $_.ScriptStackTrace }
    }
    $results
    if ($results -match '^FAIL') { throw 'The window differs from the command line.' }
    Write-Host 'The window does what the command line does.' -ForegroundColor Green
    return
}

$failed = 0
function Test-Equal([string]$Name, $Expected, $Actual) {
    if ("$Expected" -ceq "$Actual") { return }
    $script:failed++
    "FAIL $Name`n  expected: $Expected`n  actual:   $Actual"
}
function Wait-For([scriptblock]$Condition, [string]$What, [int]$Seconds = 10) {
    $end = [DateTime]::Now.AddSeconds($Seconds)
    do {
        $result = & $Condition
        if ($result) { return $result }
        Start-Sleep -Milliseconds 15
    } while ([DateTime]::Now -lt $end)
    throw "Nothing after $Seconds s: $What"
}
$ids = @{ image = 100; tabs = 102; command = 103; run = 104; stop = 105; reset = 106; status = 107; yes = 108; no = 109; log = 110
    size = 120; create = 122; moreSize = 125; enlarge = 127 }
$tabs = 'mkfs', 'fsck', 'dump', 'sload', 'resize', 'defrag', 'label', 'inject'
$programs = $tabs.ForEach({ $_ -eq 'label' ? 'f2fslabel' : "$_.f2fs" })
function Get-Control([string]$Name) {
    if (!$script:controls) {
        $script:controls = @{}
        foreach ($child in [F2fsWindow]::Children($window)) {
            $id = [F2fsWindow]::GetDlgCtrlID($child)
            if ($id) { $script:controls[$id] = $child }
        }
    }
    $script:controls[$ids[$Name]]
}
function Get-Text([string]$Name) { [F2fsWindow]::Text((Get-Control $Name)) }
function Set-Text([string]$Name, [string]$Text) { [F2fsWindow]::SetText((Get-Control $Name), $Text) }
function Choose-Menu([int]$Id) { $null = [F2fsWindow]::PostMessageW($window, 0x111, $Id, 0) } # WM_COMMAND
function Push([string]$Name) { [F2fsWindow]::Click((Get-Control $Name)) }
function Test-Command([string]$Name, [string]$Expected) {
    try { $null = Wait-For { (Get-Text command) -ceq $Expected } '' 3 } catch { }
    Test-Equal $Name $Expected (Get-Text command)
}
# Shows a page and returns its fields.
function Show-Page([string]$Tool) {
    [F2fsWindow]::SelectTab((Get-Control tabs), $tabs.IndexOf($Tool))
    $page = Wait-For { [F2fsWindow]::Children($window) |
        Where-Object { [F2fsWindow]::Class($_) -eq 'F2fsPage' -and [F2fsWindow]::IsWindowVisible($_) } } 'a page'
    $script:fields = [F2fsWindow]::Children($page) | Where-Object { [F2fsWindow]::GetDlgCtrlID($_) -ge 1000 }
}
# By the option in the name, or by the whole name
function Get-Field([string]$Option) {
    $script:fields | Where-Object { $name = [F2fsWindow]::Name($_); $name -ceq $Option -or $name.Contains("($Option)") } |
        Select-Object -First 1
}
function Get-Dialog { Wait-For { $dialog = [F2fsWindow]::Top($process.Id, '#32770'); if ($dialog -ne 0) { $dialog } } 'a dialog' }
function Close-Dialog([IntPtr]$Dialog, [int]$Button) {
    $null = [F2fsWindow]::PostMessageW($Dialog, 0x111, $Button, 0) # WM_COMMAND
    $null = Wait-For { [F2fsWindow]::Top($process.Id, '#32770') -eq 0 } 'the end of a dialog'
}
# Returns the question.
function Answer-Dialog([int]$Button) {
    $dialog = Get-Dialog
    [F2fsWindow]::Children($dialog).ForEach({ [F2fsWindow]::Text($_) }) -join "`n"
    Close-Dialog $dialog $Button
}
function Select-File([string]$Path) {
    $dialog = Get-Dialog
    # The name of the file: 1148 for opening, 1001 for saving
    $name = Wait-For { [F2fsWindow]::Children($dialog) | Where-Object {
        [F2fsWindow]::Class($_) -eq 'Edit' -and [F2fsWindow]::GetDlgCtrlID($_) -in 1148, 1001 } | Select-Object -First 1 } 'the file name'
    # It fills in its own text once more when it is ready.
    Start-Sleep -Milliseconds 700
    [F2fsWindow]::SetText($name, $Path)
    Close-Dialog $dialog 1
}
function Wait-Done { $null = Wait-For { (Get-Text status) -match '\((exit code|종료 코드) ' } 'the end of a tool' 40 }
function Start-Run {
    $null = Wait-For { [F2fsWindow]::IsWindowEnabled((Get-Control run)) } 'the button to start'
    # Not to take the last result for the next one
    Set-Text status ''
    Push run
}
function Start-Check {
    Start-Run
    Wait-Done
}
$yes, $no = 6, 7

function Test-Fields([string]$Tool) {
    # -e and -E are different options.
    $samples = [Collections.Generic.Dictionary[string, string]]::new([StringComparer]::Ordinal)
    foreach ($pair in ('-l', 'My label'), ('-U', '01234567-89ab-cdef-0123-456789abcdef'), ('-R', '1000:1000'),
            ('-o', '7.5'), ('-T', '0x65000000'), ('-e', 'mp3,gif'), ('-E', 'db'), ('-w', '4096')) {
        $samples[$pair[0]] = $pair[1]
    }
    if ($Tool -eq 'dump') {
        foreach ($option in '-n', '-s', '-a') { $samples[$option] = '3~-1' }
        $samples['-o'] = 'C:\my files'
    }
    if ($Tool -eq 'defrag' -or $Tool -eq 'inject') { $samples.Clear() }
    if ($Tool -eq 'defrag') { $samples['-l'] = '0x200' }
    Show-Page $Tool
    Set-Text image (Join-Path $folder 'disk.img')
    $program = "$($programs[$tabs.IndexOf($Tool)]).exe"
    $plain = "$program disk.img"
    Test-Command 'no options' $plain
    $disabled = @()
    $changed = $entered = 0
    foreach ($field in $fields) {
        $name = [F2fsWindow]::Name($field)
        $type = [F2fsWindow]::Class($field)
        if ($type -notin 'Button', 'Edit', 'ComboBox' -or $name -in 'Add…', 'Add as alias…', 'Remove', 'Browse…') { continue }
        $option = if ($name -match '\((-[^)]+)\)') { $Matches[1] }
        if (![F2fsWindow]::IsWindowEnabled($field)) { $disabled += $option; continue }
        $changed++
        if ($type -eq 'Button') {
            [F2fsWindow]::Click($field)
            $words = switch ($name) {
                { $_ -in 'project_quota', 'inode_checksum', 'flexible_inline_xattr', 'inode_crtime', 'compression' } {
                    "-O extra_attr,$name"
                }
                casefold { '-O casefold -C utf8' }
                default { if ($option) { $option } else { "-O $name" } }
            }
            Test-Command $name $(if ($name -eq 'Remove the label') { "$program disk.img `"`"" } else { "$program $words disk.img" })
            $entered++
        } elseif ($type -eq 'Edit') {
            $value = if ($option -and $samples.ContainsKey($option)) { $samples[$option] } else { '5' }
            [F2fsWindow]::SetText($field, $value)
            $word = if ($value.Contains(' ')) { "`"$value`"" } else { $value }
            Test-Command $name $(switch -Wildcard ($name) {
                'Number of sectors' { "$program disk.img 5" }
                'New label' { "$program disk.img 5" }
                'Other arguments' { "$program 5 disk.img" }
                '*(--*' { "$program $option=5 disk.img" }
                default { "$program $option $word disk.img" }
            })
            $entered++
        } else {
            $entries = [F2fsWindow]::Entries($field)
            for ($index = 1; $index -lt $entries.Count; $index++) {
                [F2fsWindow]::Select($field, $index)
                # An entry begins with its value.
                $value = $entries[$index] -replace ', ', ',' -replace '^utf8,', 'utf8:' -replace ':? .*$'
                Test-Command "$name, $($entries[$index])" $(switch ($option) {
                    '--[no-]kernel-check' { "$program --$(if ($entries[$index] -eq 'Skip') { 'no-' })kernel-check disk.img" }
                    '--nolinear-lookup' { "$program --nolinear-lookup=$($index - 1) disk.img" }
                    default { "$program $option $value disk.img" }
                })
                $entered++
            }
        }
        Push reset
        Test-Command "reset after $name" $plain
    }
    $unavailable = @{ mkfs = '-Z -m -S'; fsck = '-S'; dump = '-S'; defrag = '-S'; sload = '-C -p -s -S -c -r -a -L -m -i -x' }
    Test-Equal "$Tool, fields that are not available" $unavailable[$Tool] ($disabled -join ' ')
    if ($Tool -notin 'mkfs', 'fsck') { return "$Tool`: $changed fields, $entered values" }

    # Mistakes
    $number = Get-Field $(if ($Tool -eq 'mkfs') { '-s' } else { '-c' })
    [F2fsWindow]::SetText($number, '4x')
    Test-Command 'not a number' "$([F2fsWindow]::Name($number)): a whole number is needed."
    Test-Equal 'no start with a mistake' $false ([F2fsWindow]::IsWindowEnabled((Get-Control run)))
    Push reset
    Set-Text image 'disk.img'
    Test-Command 'relative path' 'Enter the full path of the image file.'
    Set-Text image "`"$folder\disk.img`""
    Test-Command 'path in quotation marks' $plain
    "$Tool`: $changed fields, $entered values"
}

# Formats, checks and repairs one image.
function Test-Images {
    $path = Join-Path $folder 'disk.img'
    Set-Text size '128'
    Push create
    Select-File $path
    $null = Wait-For { (Get-Text image) -ceq $path } 'the path of the new image'
    Test-Equal 'size of the new image' 128MB (Get-Item -LiteralPath $path).Length


    Show-Page mkfs
    $arguments = '-l', 'GUI 볼륨', '-U', '01234567-89ab-cdef-0123-456789abcdef', '-R', '1000:1000',
        '-O', 'extra_attr,inode_checksum,sb_checksum', '-C', 'utf8:strict', '-T', '1700000000', '-r'
    foreach ($option in '-l', '-U', '-R', '-T') {
        [F2fsWindow]::SetText((Get-Field $option), $arguments[[Array]::IndexOf($arguments, $option) + 1])
    }
    foreach ($option in 'inode_checksum', 'sb_checksum', '-r') { [F2fsWindow]::Click((Get-Field $option)) }
    [F2fsWindow]::Select((Get-Field '-C'), 2)
    Test-Command 'all together' ("mkfs.f2fs.exe $($arguments -join ' ') disk.img".Replace('GUI 볼륨', '"GUI 볼륨"'))
    Start-Run
    Test-Equal 'question names the image' $true (Answer-Dialog $no).Contains($path)
    Test-Equal 'nothing runs after No' '' (Get-Text log)
    Start-Run
    $null = Answer-Dialog $yes
    Wait-Done
    Test-Equal 'result of formatting' 'Formatted (exit code 0)' (Get-Text status)
    Test-Equal 'output of formatting' $true (Get-Text log).Contains('Info: format successful')

    $copy = Join-Path $folder 'copy.img'
    [F2fsTestFile]::Create($copy, 128MB).Dispose()
    $null = & (Join-Path $Tools 'mkfs.f2fs.exe') @arguments $copy
    Test-Equal 'image of the command line' ([F2fsTestFile]::Hash($copy)) ([F2fsTestFile]::Hash($path))

    Show-Page fsck
    [F2fsWindow]::Click((Get-Field '-f'))
    Test-Command 'check everything' 'fsck.f2fs.exe -f disk.img'
    Start-Check
    Test-Equal 'result of a healthy image' 'No errors reported (exit code 0)' (Get-Text status)
    Push reset
    Test-Command 'only check' 'fsck.f2fs.exe disk.img'

    # A wrong link count of the root directory, which is inode 3
    $file = [IO.File]::Open($path, 'Open', 'ReadWrite')
    try {
        $block = [byte[]]::new(4096)
        $file.Position = 0
        $null = $file.Read($block, 0, 4096)
        $file.Position = [long][BitConverter]::ToUInt32($block, 1024 + 92) * 4096 # main_blkaddr
        do { $size = $file.Read($block, 0, 4096) }
        while ($size -eq 4096 -and [BitConverter]::ToUInt64($block, 4096 - 24) -ne 0x300000003)
        Test-Equal 'inode of the root directory' 4096 $size
        $file.Position += 12 - 4096
        $file.WriteByte(9)
    } finally { $file.Dispose() }
    $damaged = [F2fsTestFile]::Hash($path)
    $broken = Join-Path $folder 'broken.img'
    [IO.File]::Copy($path, $broken)
    foreach ($answer in 'no', 'yes') {
        Start-Run
        $null = Wait-For { [F2fsWindow]::IsWindowVisible((Get-Control yes)) } 'the question of fsck.f2fs' 30
        Test-Equal 'question of fsck.f2fs' 'Do you want to fix this partition? [Y/N]' (Get-Text status).Trim()
        Push $answer
        Wait-Done
        Test-Equal 'answer in the output' $true (Get-Text log).Contains("[Y/N] $($answer[0])")
        if ($answer -eq 'no') {
            Test-Equal 'result without a repair' 'Errors were left uncorrected (exit code 4)' (Get-Text status)
            Test-Equal 'image without a repair' $damaged ([F2fsTestFile]::Hash($path))
        } else {
            Test-Equal 'result of a repair' 'Errors were corrected (exit code 1)' (Get-Text status)
        }
    }

    # The same damage again, but stopped at the question
    [IO.File]::Copy($broken, $path, $true)
    Start-Run
    $null = Wait-For { [F2fsWindow]::IsWindowVisible((Get-Control yes)) } 'the question of fsck.f2fs' 30
    Push stop
    $null = Answer-Dialog $no
    Test-Equal 'still asks' $true ([F2fsWindow]::IsWindowVisible((Get-Control yes)))
    Push stop
    $null = Answer-Dialog $yes
    $null = Wait-For { (Get-Text status) -ceq 'Stopped' } 'the end of a stopped tool'
    Test-Equal 'image after a stop' $damaged ([F2fsTestFile]::Hash($path))

    [F2fsWindow]::Click((Get-Field '-f'))
    Test-Command 'check again' 'fsck.f2fs.exe -f disk.img'
    Start-Check
    Test-Equal 'result of a repair without a question' 'Errors were corrected (exit code 1)' (Get-Text status)
    Start-Check
    Test-Equal 'result after the repair' 'No errors reported (exit code 0)' (Get-Text status)
    'images: formatted like the command line, checked, asked, stopped and repaired'
}

# Volumes of two files, and paths that are not files
function Test-Files {
    # Short names, as a stored path has at most 64 bytes
    $folder1 = (New-Item -ItemType Directory (Join-Path $folder 'a')).FullName
    foreach ($name in '1.img', '2.img') { [F2fsTestFile]::Create((Join-Path $folder1 $name), 128MB).Dispose() }
    Show-Page mkfs
    Set-Text image (Join-Path $folder1 '1.img')
    foreach ($case in ('Add as alias…', '-c 2.img@2.img '), ('Add…', '-c 2.img ')) {
        [F2fsWindow]::Click((Get-Field $case[0]))
        Select-File (Join-Path $folder1 '2.img')
        Test-Command $case[0] "mkfs.f2fs.exe $($case[1])1.img"
        if ($case[0] -eq 'Add…') { break }
        Push reset
        Test-Command 'no more files' 'mkfs.f2fs.exe 1.img'
    }
    Start-Run
    Test-Equal 'question names all files' $true (Answer-Dialog $yes).Contains('2.img')
    Wait-Done
    Test-Equal 'result with two files' 'Formatted (exit code 0)' (Get-Text status)

    # They keep working when their folder moves.
    Move-Item -LiteralPath $folder1 (Join-Path $folder 'b')
    Show-Page fsck
    Set-Text image (Join-Path $folder 'b\1.img')
    [F2fsWindow]::Click((Get-Field '-f'))
    Test-Command 'moved files' 'fsck.f2fs.exe -f 1.img'
    Start-Check
    Test-Equal 'result with moved files' 'No errors reported (exit code 0)' (Get-Text status)

    # Formatted with full paths, which fsck.f2fs then wants again
    $first, $second = 'b\1.img', 'b\2.img' | ForEach-Object { Join-Path $folder $_ }
    if ($second.Length -le 64) {
        $null = & (Join-Path $Tools 'mkfs.f2fs.exe') -c $second $first
        Test-Equal 'format with full paths' 0 $LASTEXITCODE
        Set-Text image ''
        Test-Command 'no image' 'Choose an image file first.'
        Set-Text image $first
        Test-Command 'stored path' "fsck.f2fs.exe -f $first"
        Start-Check
        Test-Equal 'result with full paths' 'No errors reported (exit code 0)' (Get-Text status)
    } else {
        "Full paths were not tested, as $folder is too long."
    }

    # fsck.f2fs gets such names unchanged and refuses them. These do not exist.
    $devices = '\\.\PhysicalDrive99', '\\?\Volume{00000000-0000-0000-0000-000000000000}\', '\\.\GLOBALROOT\Device\Nothing'
    foreach ($device in $devices) {
        Set-Text image $device
        Test-Command $device "fsck.f2fs.exe -f $device"
        Start-Check
        Test-Equal "refusal of $device" $true (Get-Text log).Contains('is not a regular file. Only image files are supported on Windows.')
        Test-Equal "result of $device" 'The check could not be done (exit code 8)' (Get-Text status)
    }

    # The help menu, and the output as a file
    $items = for ($tool = 0; $tool -lt $programs.Count; $tool++) {
        , @((211 + $tool), "Usage: $($programs[$tool]) ")
        , @((231 + $tool), "$($programs[$tool]) 1.")
    }
    foreach ($item in $items) {
        $null = Wait-For { [F2fsWindow]::IsWindowEnabled((Get-Control run)) } 'the end of the help'
        Choose-Menu $item[0]
        $null = Wait-For { (Get-Text log).Contains($item[1]) } "the output of menu item $($item[0])"
    }
    $null = Wait-For { [F2fsWindow]::IsWindowEnabled((Get-Control run)) } 'the end of the help'
    $saved = Join-Path $folder 'output.txt'
    Choose-Menu 202
    Select-File $saved
    $null = Wait-For { Test-Path -LiteralPath $saved } 'the saved output'
    Test-Equal 'saved output' (Get-Text log) ([IO.File]::ReadAllText($saved))
    "files: two files, moved files, stored paths, $($devices.Count) device names refused, help, saved output"
}

# One image goes through all the other tools.
function Test-Tools {
    $path = Join-Path $folder 'disk.img'
    $source = (New-Item -ItemType Directory (Join-Path $folder 'source\sub')).Parent.FullName
    [IO.File]::WriteAllText("$source\hello.txt", 'hello')
    [IO.File]::WriteAllBytes("$source\sub\한글 이름.bin", [byte[]](1..200 * 1000))
    [F2fsTestFile]::Create($path, 128MB).Dispose()
    $null = & (Join-Path $Tools 'mkfs.f2fs.exe') $path
    Set-Text image $path

    Show-Page sload
    [F2fsWindow]::Click(($fields | Where-Object { [F2fsWindow]::Name($_) -eq 'Browse…' }))
    Close-Dialog (Get-Dialog) 2
    [F2fsWindow]::SetText((Get-Field '-f'), $source)
    Start-Check
    Test-Equal 'result of loading' 'Loaded (exit code 0)' (Get-Text status)
    [F2fsWindow]::SetText((Get-Field '-f'), "$source\missing")
    Start-Check
    Test-Equal 'result of loading nothing' 'Failed (exit code 255)' (Get-Text status)

    Show-Page dump
    [F2fsWindow]::Click((Get-Field '-r'))
    Start-Run
    $null = Wait-For { [F2fsWindow]::IsWindowVisible((Get-Control yes)) } 'the question of dump.f2fs'
    Test-Equal 'question of dump.f2fs' $true (Get-Text status).StartsWith('Do you want to dump this folder into ')
    Push no
    Wait-Done
    Test-Equal 'result without files' 'Done (exit code 0)' (Get-Text status)
    [F2fsWindow]::Click((Get-Field '-f'))
    [F2fsWindow]::SetText((Get-Field '-o'), (Join-Path $folder 'out'))
    Start-Check
    Test-Equal 'result of dumping' 'Done (exit code 0)' (Get-Text status)
    Test-Equal 'files' ([F2fsTree]::new($source).Files -join '|') ([F2fsTree]::new((Join-Path $folder 'out')).Files -join '|')
    Rename-Item (Join-Path $folder 'out\hello.txt') 'HELLO.txt'
    Start-Check
    Test-Equal 'result with a name in the way' 'Some files are missing (exit code 255)' (Get-Text status)

    Show-Page label
    foreach ($label in 'New 이름', $null, '') {
        if ($label) { [F2fsWindow]::SetText((Get-Field 'New label'), $label) }
        elseif ($null -ne $label) { [F2fsWindow]::Click((Get-Field 'Remove the label')) }
        Start-Check
        Test-Equal 'result of f2fslabel' 'Done (exit code 0)' (Get-Text status)
        $wanted = if ($label) { 'label is changed to New 이름' } elseif ($null -eq $label) { 'label = New 이름' } else { "label is changed to `r`n" }
        Test-Equal $wanted $true (Get-Text log).Contains($wanted)
        Push reset
        Test-Command 'reset of the label' 'f2fslabel.exe disk.img'
    }

    Show-Page resize
    Set-Text moreSize '64'
    Push enlarge
    # The only button of a message has the number for cancelling.
    Test-Equal 'no smaller file' $true (Answer-Dialog 2).Contains('already has 128 MiB')
    Set-Text moreSize '256'
    Push enlarge
    $null = Wait-For { (Get-Text status) -ceq 'Image file enlarged' } 'the larger file'
    Test-Equal 'size of the file' 256MB (Get-Item $path).Length
    Start-Run
    $null = Wait-For { [F2fsWindow]::IsWindowVisible((Get-Control yes)) } 'the question of resize.f2fs'
    Push yes
    Wait-Done
    Test-Equal 'result of resizing' 'Done (exit code 0)' (Get-Text status)
    $stream = [IO.File]::OpenRead($path)
    $super = [byte[]]::new(64)
    $stream.Position = 1024
    $null = $stream.Read($super, 0, 64)
    $stream.Dispose()
    Test-Equal 'size of the volume' (256MB / 4096) ([BitConverter]::ToUInt64($super, 36))

    Show-Page defrag
    Start-Check
    Test-Equal 'result of moving' 'Done (exit code 0)' (Get-Text status)

    Show-Page inject
    [F2fsWindow]::Click((Get-Field '--node'))
    foreach ($pair in ('--mb', 'i_links'), ('--nid', '3'), ('--val', '9')) { [F2fsWindow]::SetText((Get-Field $pair[0]), $pair[1]) }
    Test-Command 'inject' 'inject.f2fs.exe --node --nid=3 --mb=i_links --val=9 disk.img'
    Choose-Menu 218
    $null = Wait-For { (Get-Text log).Contains('i_links: inject inode i_links') } 'the members of a node'
    $before = [F2fsTestFile]::Hash($path)
    Start-Run
    $null = Answer-Dialog $no
    Test-Equal 'nothing broken after No' $before ([F2fsTestFile]::Hash($path))
    Start-Run
    $null = Answer-Dialog $yes
    Wait-Done
    Test-Equal 'result of breaking' 'Done (exit code 0)' (Get-Text status)

    Show-Page fsck
    Start-Run
    $null = Wait-For { [F2fsWindow]::IsWindowVisible((Get-Control yes)) } 'the question of fsck.f2fs'
    Push yes
    Wait-Done
    Test-Equal 'result of the repair' 'Errors were corrected (exit code 1)' (Get-Text status)
    'tools: loaded, dumped, labelled, enlarged, resized, moved, broken and repaired one image'
}

# The output of the tools is in Korean as well, and is still understood.
function Test-Korean {
    $path = Join-Path $folder 'disk.img'
    [F2fsTestFile]::Create($path, 128MB).Dispose()
    $null = & (Join-Path $Tools 'mkfs.f2fs.exe') $path
    $english = & (Join-Path $Tools 'inject.f2fs.exe') --node --mb i_links --nid 3 --val 9 $path
    Test-Equal 'English on the command line' $true (($english -join "`n").Contains('Info: inject inode i_links of nid 3'))
    Set-Text image $path

    Show-Page fsck
    Start-Run
    $null = Wait-For { [F2fsWindow]::IsWindowVisible((Get-Control yes)) } 'the question of fsck.f2fs' 30
    Test-Equal 'question in Korean' '이 볼륨을 복구할까요? [Y/N]' (Get-Text status).Trim()
    Push yes
    Wait-Done
    Test-Equal 'result in Korean' '오류를 고침 (종료 코드 1)' (Get-Text status)
    $log = Get-Text log
    foreach ($text in '실제 링크: ', '[복구] (', '[FSCK] SIT의 유효 블록 비트맵 검사 ', ' [정상]') {
        Test-Equal "$text in the output" $true $log.Contains($text)
    }
    Test-Equal 'nothing in English' '' ([regex]::Matches($log, '(?m)^\s*(Info|Error|\[(ASSERT|FIX|Ok))\b.*') -join "`n")

    # Both are found in the output, and not in the exit code.
    Show-Page dump
    [F2fsWindow]::Click((Get-Field '-r'))
    [F2fsWindow]::Click((Get-Field '-f'))
    [F2fsWindow]::SetText((Get-Field '-o'), (Join-Path $folder 'missing\out'))
    Start-Check
    Test-Equal 'result without a folder' '꺼내지 못한 파일이 있음 (종료 코드 255)' (Get-Text status)
    Show-Page fsck
    [F2fsWindow]::SetText(($fields | Where-Object { [F2fsWindow]::Name($_) -eq '그 밖의 인수' }), '--none')
    Start-Check
    Test-Equal 'result of a wrong option' '옵션이 잘못됨 (종료 코드 1)' (Get-Text status)
    'korean: question, output and results in Korean'
}

$folder = New-WorkFolder 'gui'
$process = Start-Process (Join-Path $Tools 'f2fs-gui.exe') -ArgumentList '--lang', ($Part -eq 'korean' ? 'ko' : 'en') -PassThru
try {
    $window = Wait-For { $found = [F2fsWindow]::Top($process.Id, 'F2fsTools'); if ($found -ne 0) { $found } } 'the window'
    switch ($Part) {
        images { Test-Images }
        files { Test-Files }
        tools { Test-Tools }
        korean { Test-Korean }
        others { foreach ($tool in $tabs[2..7]) { Test-Fields $tool } }
        default { Test-Fields $_ }
    }
    $null = [F2fsWindow]::PostMessageW($window, 0x10, 0, 0) # WM_CLOSE
    Test-Equal 'the window closes' $true $process.WaitForExit(5000)
} finally {
    if (!$process.HasExited) { $process.Kill(); $process.WaitForExit() }
    Remove-Item -Recurse -Force -LiteralPath $folder
}
if ($failed) { throw "$failed checks of $Part" }
