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
    $text = $text -replace '(Ver: |f2fs(?:\.exe)? )\d+\.\d+\.\d+ \(\d{4}-\d\d-\d\d\)', '$1VERSION'
    $text = $text -replace '(?m)^\S*[\\/](mkfs|fsck)\.f2fs(\.exe)?: ', '$1.f2fs: '
    # Source lines: MSVC counts the last line of a statement, GCC the first.
    $text = $text -replace '(?<=[\[(]\w+): *\d+(?=[\])])', ''
    $text = $text -replace 'Done: [\d.]+ secs', 'Done'
    $text -replace '(?m)^Info: not exist /proc/version!\n', ''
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
