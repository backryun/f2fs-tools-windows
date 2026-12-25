# Shared by the comparison scripts.
#
# This program is free software; you can redistribute it and/or modify
# it under the terms of the GNU General Public License version 2 as
# published by the Free Software Foundation.
$ErrorActionPreference = 'Stop'

function ConvertTo-WslPath([string]$Path) {
    $full = (Resolve-Path -LiteralPath $Path).ProviderPath
    "/mnt/$($full.Substring(0, 1).ToLower())$($full.Substring(2).Replace('\', '/'))"
}

function New-WorkFolder([string]$Name) {
    $folder = Join-Path ([IO.Path]::GetTempPath()) "f2fs-$Name-$([guid]::NewGuid().ToString('N').Substring(0, 8))"
    (New-Item -ItemType Directory $folder).FullName
}

# Everything a tool prints, without what depends on the host or the build
function Get-CleanOutput([string]$Path) {
    $text = [IO.File]::ReadAllText($Path).Replace("`r`n", "`n").Replace("`r", '')
    $text = $text -replace '(Ver: |f2fs(?:label)?(?:\.exe)? )\d+\.\d+\.\d+ \(\d{4}-\d\d-\d\d\)', '$1VERSION'
    $text = $text -replace '(?m)^\S*[\\/](mkfs|fsck)\.f2fs(\.exe)?: ', '$1.f2fs: '
    # Source lines: MSVC counts the last line of a statement, GCC the first.
    $text = $text -replace '(?<=[\[(]\w+): *\d+(?=[\])])', ''
    $text = $text -replace 'Done: [\d.]+ secs', 'Done'
    $text -replace '(?m)^Info: not exist /proc/version!\n', ''
}

# Some images crash the tools themselves. The number and the output differ then:
# Linux reports a signal, and Windows an NTSTATUS or 3 for abort().
function Get-Exit([int]$Code, [switch]$Linux) {
    ($Linux ? ($Code -gt 128 -and $Code -lt 160) : ($Code -lt 0 -or $Code -eq 3)) ? 'crash' : "$Code"
}

# Runs a tool with a script block that is also used in parallel runspaces.
$RunTool = {
    param([string]$Program, [string]$Folder, [string]$Arguments, [string]$Answers, [string]$OutputFile)
    $info = [Diagnostics.ProcessStartInfo]::new($Program)
    $info.WorkingDirectory = $Folder
    foreach ($word in $Arguments -split ' +') { $info.ArgumentList.Add($word) }
    $info.RedirectStandardOutput = $info.RedirectStandardError = $info.RedirectStandardInput = $true
    $info.StandardOutputEncoding = $info.StandardErrorEncoding = [Text.UTF8Encoding]::new($false)
    $process = [Diagnostics.Process]::Start($info)
    try { $process.StandardInput.Write($Answers); $process.StandardInput.Close() } catch [IO.IOException] { }
    $errors = $process.StandardError.ReadToEndAsync()
    $output = $process.StandardOutput.ReadToEnd()
    $process.WaitForExit()
    [IO.File]::WriteAllText($OutputFile, $errors.Result + $output)
    $process.ExitCode
}.ToString()

# Sparse files, so that images take neither time nor space for their zeros
if (!('F2fsTestFile' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using Microsoft.Win32.SafeHandles;
public static class F2fsTestFile
{
    const uint SetSparse = 0x900c4; // FSCTL_SET_SPARSE
    const uint QueryAllocatedRanges = 0x940cf; // FSCTL_QUERY_ALLOCATED_RANGES
    [DllImport("kernel32", SetLastError = true)]
    static extern bool DeviceIoControl(SafeFileHandle file, uint code, IntPtr input, int inputSize,
        IntPtr output, int outputSize, out int returned, IntPtr overlapped);
    [DllImport("kernel32", EntryPoint = "DeviceIoControl", SetLastError = true)]
    static extern bool QueryRanges(SafeFileHandle file, uint code, long[] input, int inputSize,
        [Out] long[] output, int outputSize, out int returned, IntPtr overlapped);

    public static FileStream Create(string path, long length)
    {
        var file = new FileStream(path, FileMode.Create, FileAccess.ReadWrite, FileShare.Read, 1);
        if (!DeviceIoControl(file.SafeFileHandle, SetSparse, IntPtr.Zero, 0, IntPtr.Zero, 0, out _, IntPtr.Zero))
            throw new IOException("Cannot make " + path + " sparse.");
        file.SetLength(length);
        return file;
    }

    public static void Copy(string from, string to)
    {
        using var source = File.OpenRead(from);
        using var target = Create(to, source.Length);
        var buffer = new byte[65536];
        for (long offset = 0; ; )
        {
            int size = source.Read(buffer, 0, buffer.Length);
            if (size == 0)
                break;
            if (buffer.AsSpan(0, size).IndexOfAnyExcept((byte)0) >= 0)
            {
                target.Position = offset;
                target.Write(buffer, 0, size);
            }
            offset += size;
        }
    }

    // Offsets of the 4 KiB blocks that hold anything but zeros
    public static long[] UsedBlocks(string path)
    {
        var used = new System.Collections.Generic.List<long>();
        using var file = File.OpenRead(path);
        var buffer = new byte[4096];
        for (long offset = 0; file.ReadAtLeast(buffer, 4096, false) == 4096; offset += 4096)
            if (buffer.AsSpan().IndexOfAnyExcept((byte)0) >= 0)
                used.Add(offset);
        return used.ToArray();
    }

    // Whether two images with 4 KiB blocks only differ in the times of inodes,
    // which must be in the given range, and in the checksums over them
    public static bool OnlyTimesDiffer(string first, string second, long start, long end)
    {
        using var a = File.OpenRead(first);
        using var b = File.OpenRead(second);
        var x = new byte[4096];
        var y = new byte[4096];
        while (true)
        {
            int size = a.ReadAtLeast(x, 4096, false);
            if (size != b.ReadAtLeast(y, 4096, false))
                return false;
            if (size == 0)
                return true;
            if (x.AsSpan(0, size).SequenceEqual(y.AsSpan(0, size)))
                continue;
            for (int i = 0; i < size; i++)
            {
                if (x[i] == y[i] || i >= 368 && i < 372)
                    continue;
                if (i < 32 || i >= 56)
                    return false;
                foreach (var block in new[] { x, y })
                {
                    long time = BitConverter.ToInt64(block, i & ~7);
                    if (time < start || time > end)
                        return false;
                }
            }
        }
    }

    // SHA-256 of the whole file, without reading the holes from the disk
    public static string Hash(string path)
    {
        using var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read, 1);
        using var hash = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        var zeros = new byte[1 << 20];
        var data = new byte[1 << 20];
        var query = new long[2];
        var range = new long[2];
        long offset = 0;
        while (offset < file.Length)
        {
            query[0] = offset;
            query[1] = file.Length - offset;
            // One range at a time. ERROR_MORE_DATA only says that more follow.
            if (!QueryRanges(file.SafeFileHandle, QueryAllocatedRanges, query, 16, range, 16, out int returned, IntPtr.Zero)
                    && Marshal.GetLastWin32Error() != 234)
                throw new IOException("Cannot get the ranges of " + path);
            long start = returned == 16 ? Math.Max(range[0], offset) : file.Length;
            long end = returned == 16 ? Math.Min(range[0] + range[1], file.Length) : file.Length;
            for (; offset < start; offset += Math.Min(start - offset, zeros.Length))
                hash.AppendData(zeros, 0, (int)Math.Min(start - offset, zeros.Length));
            file.Position = offset;
            while (offset < end)
            {
                int size = file.Read(data, 0, (int)Math.Min(end - offset, data.Length));
                if (size == 0)
                    throw new EndOfStreamException(path);
                hash.AppendData(data, 0, size);
                offset += size;
            }
        }
        return Convert.ToHexString(hash.GetHashAndReset()).ToLowerInvariant();
    }
}
'@
}

# Lists of what is below a folder, like list_tree in linux.sh: one Latin-1
# character per byte, and names with the characters that win32/files.c moved
# back in their places
if (!('F2fsTree' -as [type])) {
    Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.IO;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;
using System.Text.RegularExpressions;
using Microsoft.Win32.SafeHandles;
public class F2fsTree
{
    public List<string> Files = new List<string>(), Links = new List<string>(), Folders = new List<string>();
    // Files of 4 GiB and more
    public List<long> LargeSizes = new List<long>();
    // Small files as they were if they only had zeros
    public List<string> Zeros = new List<string>();
    [DllImport("kernel32", CharSet = CharSet.Unicode)]
    static extern SafeFileHandle CreateFileW(string path, uint access, uint share, IntPtr security, uint create, uint flags, IntPtr template);
    [DllImport("kernel32")]
    static extern bool DeviceIoControl(SafeFileHandle file, uint code, IntPtr input, int inputSize,
        byte[] output, int outputSize, out int returned, IntPtr overlapped);
    static readonly Regex Reserved = new Regex("^(CON|PRN|AUX|NUL|CONIN\\$|CONOUT\\$|(COM|LPT)[0-9\u00b9\u00b2\u00b3]) *([.:]|$)",
        RegexOptions.IgnoreCase | RegexOptions.CultureInvariant);

    public F2fsTree(string folder)
    {
        Folders.Add(".");
        Add(@"\\?\" + folder, ".");
        foreach (var list in new[] { Files, Links, Folders })
            list.Sort(string.CompareOrdinal);
    }
    void Add(string folder, string name)
    {
        foreach (var entry in new DirectoryInfo(folder).EnumerateFileSystemInfos())
        {
            string path = name + "/" + Name(entry.Name);
            if ((entry.Attributes & FileAttributes.ReparsePoint) != 0)
                Links.Add(path + "\t" + Target(folder + @"\" + entry.Name));
            else if ((entry.Attributes & FileAttributes.Directory) != 0)
            {
                Folders.Add(path);
                Add(folder + @"\" + entry.Name, path);
            }
            else
            {
                Files.Add(Hash(folder + @"\" + entry.Name) + "  " + path);
                long length = ((FileInfo)entry).Length;
                if (length <= 16384)
                    Zeros.Add(Convert.ToHexString(SHA256.HashData(new byte[length])).ToLowerInvariant() + "  " + path);
            }
        }
    }
    string Hash(string path)
    {
        using var file = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite, 1);
        using var hash = IncrementalHash.CreateHash(HashAlgorithmName.SHA256);
        // The original cuts off all but the low 32 bits of a size.
        long left = file.Length & 0xffffffff;
        if (left != file.Length)
            LargeSizes.Add(file.Length);
        var data = new byte[1 << 20];
        while (left > 0)
        {
            int size = file.Read(data, 0, (int)Math.Min(left, data.Length));
            if (size == 0)
                throw new EndOfStreamException(path);
            hash.AppendData(data, 0, size);
            left -= size;
        }
        return Convert.ToHexString(hash.GetHashAndReset()).ToLowerInvariant();
    }
    public static string Name(string name)
    {
        var text = name.ToCharArray();
        if (text[0] > 0xf000 && text[0] < 0xf080)
        {
            var plain = (char)(text[0] - 0xf000) + name.Substring(1);
            if (Reserved.IsMatch(plain))
                text[0] = plain[0];
        }
        int last = text.Length - 1;
        if (text[last] == 0xf02e || text[last] == 0xf020)
            text[last] -= (char)0xf000;
        var bytes = new StringBuilder();
        for (int i = 0; i < text.Length; i++)
        {
            int moved = text[i] - 0xf000;
            if (moved > 0 && moved < 0x100 && (moved < 0x20 || moved >= 0x80 || "\"*:<>?|\\".IndexOf((char)moved) >= 0))
                bytes.Append((char)moved);
            else
            {
                int units = char.IsHighSurrogate(text[i]) ? 2 : 1;
                bytes.Append(Encoding.Latin1.GetString(Encoding.UTF8.GetBytes(text, i, units)));
                i += units - 1;
            }
        }
        return bytes.ToString();
    }
    static string Target(string path)
    {
        using var file = CreateFileW(path, 0x80, 7, IntPtr.Zero, 3, 0x02200000, IntPtr.Zero);
        var data = new byte[16384];
        if (!DeviceIoControl(file, 0x900a8, IntPtr.Zero, 0, data, data.Length, out int size, IntPtr.Zero) ||
                BitConverter.ToUInt32(data, 0) != 0xa000001d)
            return "not a link of WSL";
        return Encoding.Latin1.GetString(data, 12, BitConverter.ToUInt16(data, 4) - 4);
    }
    public static string[] Read(string path)
    {
        var text = Encoding.Latin1.GetString(File.ReadAllBytes(path));
        var entries = text.Split('\0', StringSplitOptions.RemoveEmptyEntries);
        Array.Sort(entries, string.CompareOrdinal);
        return entries;
    }
}
'@
}
