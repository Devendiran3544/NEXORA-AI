# NEXORA AI — Workstation Environment Verifier
# Target: Windows 11 x64 | AMD Ryzen 3 3300U | 12GB RAM

Write-Host "==========================================" -ForegroundColor Cyan
Write-Host "    NEXORA AI Environment Health Check    " -ForegroundColor Cyan
Write-Host "==========================================" -ForegroundColor Cyan

# 1. OS & Architecture
$os = [System.Environment]::OSVersion
Write-Host "[+] OS: $($os.Platform) $($os.VersionString)" -ForegroundColor Green

# 2. CPU Logical Processors
$cores = [System.Environment]::ProcessorCount
Write-Host "[+] CPU Logical Processors: $cores" -ForegroundColor Green

# 3. Memory Profile
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class WinMem {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Auto)]
    public class MEMORYSTATUSEX {
        public uint dwLength = (uint)Marshal.SizeOf(typeof(MEMORYSTATUSEX));
        public uint dwMemoryLoad;
        public ulong ullTotalPhys;
        public ulong ullAvailPhys;
        public ulong ullTotalPageFile;
        public ulong ullAvailPageFile;
        public ulong ullTotalVirtual;
        public ulong ullAvailVirtual;
        public ulong ullAvailExtendedVirtual;
    }
    [DllImport("kernel32.dll", CharSet = CharSet.Auto, SetLastError = true)]
    public static extern bool GlobalMemoryStatusEx([In, Out] MEMORYSTATUSEX lpBuffer);
}
"@
$mem = New-Object WinMem+MEMORYSTATUSEX
if ([WinMem]::GlobalMemoryStatusEx($mem)) {
    $totalGb = [math]::Round($mem.ullTotalPhys / 1GB, 2)
    $availGb = [math]::Round($mem.ullAvailPhys / 1GB, 2)
    Write-Host "[+] Total Usable RAM: $totalGb GB (Available: $availGb GB, Load: $($mem.dwMemoryLoad)%)" -ForegroundColor Green
}

# 4. Developer Tools
function Check-Tool ($name, $cmd, $fallbackPath) {
    try {
        $out = & (Get-Command $cmd -ErrorAction Stop) --version 2>$null
        Write-Host "[+] ${name}: $out" -ForegroundColor Green
        return
    } catch {
        if ($fallbackPath -and (Test-Path $fallbackPath)) {
            $out = & $fallbackPath --version 2>$null
            Write-Host "[+] ${name} (User Path): $out" -ForegroundColor Green
            return
        }
        Write-Host "[-] ${name}: NOT FOUND" -ForegroundColor Yellow
    }
}

Check-Tool "Node.js" "node"
Check-Tool "npm" "npm"
Check-Tool "Git" "git"
Check-Tool "Rust compiler" "rustc"
Check-Tool "Cargo" "cargo"
Check-Tool "Python" "python" "C:\Users\mdev5\AppData\Local\Programs\Python\Python312\python.exe"

Write-Host "==========================================" -ForegroundColor Cyan
