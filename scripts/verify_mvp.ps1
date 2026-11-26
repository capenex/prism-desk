<#
.SYNOPSIS
    Prism-Desk MVP Windows Automated Gatekeeper & Telemetry Verification Script.

.DESCRIPTION
    Validates a compiled prism-mvp.exe binary against all 5 engineering gates:
      1. Single-file release binary size (KB / MB, gate <= 3.0 MB).
      2. Dynamic DLL import audit via objdump -p (zero 3rd-party runtime DLLs; pure Windows OS system DLLs).
      3. Cold-start liveness, WorkingSet64 / PrivateMemorySize64 (MB), and 2-second idle 0% CPU verification.
      4. PRISM_FORCE_WARP=1 software rasterizer fallback startup & liveness check.
      5. Win32 PrintWindow (PW_RENDERFULLCONTENT = 2) + screen-coords fallback window capture to mvp_capture.png.

.PARAMETER ExePath
    Path to prism-mvp.exe. Defaults to ..\target\release\prism-mvp.exe relative to this script.

.PARAMETER MaxSizeMB
    Maximum allowed executable size in MiB. Defaults to 3.0.

.PARAMETER CapturePath
    Output PNG path for the live window screenshot. Defaults to .\mvp_capture.png in the scripts directory.

.PARAMETER IdleWindowSeconds
    Duration in seconds to measure stationary idle CPU consumption. Defaults to 2.0.
#>
[CmdletBinding()]
param(
    [string]$ExePath = "",
    [double]$MaxSizeMB = 3.0,
    [string]$CapturePath = "",
    [double]$IdleWindowSeconds = 2.0
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$scriptRootDir = Split-Path -Parent $MyInvocation.MyCommand.Definition
if ([string]::IsNullOrWhiteSpace($ExePath)) {
    $ExePath = Join-Path $scriptRootDir "..\target\release\prism-mvp.exe"
}
if ([string]::IsNullOrWhiteSpace($CapturePath)) {
    $CapturePath = Join-Path $scriptRootDir "mvp_capture.png"
}

# ------------------------------------------------------------------------------
# Embedded Win32 Helper: PerMonitorV2 DPI + EnumWindows by PID + PrintWindow(2)
# ------------------------------------------------------------------------------
if (-not ("PrismWin32Gate" -as [type])) {
    Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class PrismWin32Gate
{
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT
    {
        public int Left;
        public int Top;
        public int Right;
        public int Bottom;
        public int Width { get { return Right - Left; } }
        public int Height { get { return Bottom - Top; } }
    }

    private delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [DllImport("user32.dll")]
    private static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);

    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hWnd);

    [DllImport("user32.dll")]
    private static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);

    [DllImport("user32.dll")]
    public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);

    [DllImport("user32.dll")]
    private static extern bool PrintWindow(IntPtr hWnd, IntPtr hdcBlt, uint nFlags);

    [DllImport("user32.dll")]
    private static extern bool ShowWindow(IntPtr hWnd, int nCmdShow);

    [DllImport("user32.dll")]
    private static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    private static extern IntPtr SetProcessDpiAwarenessContext(IntPtr dpiContext);

    [DllImport("dwmapi.dll")]
    private static extern int DwmGetWindowAttribute(IntPtr hwnd, int dwAttribute, out RECT pvAttribute, int cbAttribute);

    private const uint PW_RENDERFULLCONTENT = 2;
    private const int DWMWA_EXTENDED_FRAME_BOUNDS = 9;
    private const int SW_RESTORE = 9;

    public static void EnablePerMonitorV2Dpi()
    {
        try
        {
            // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = -4
            SetProcessDpiAwarenessContext(new IntPtr(-4));
        }
        catch
        {
        }
    }

    public static IntPtr FindVisibleWindowForPid(int targetPid)
    {
        IntPtr bestHwnd = IntPtr.Zero;
        int bestArea = 0;

        EnumWindows((hWnd, lParam) =>
        {
            uint pid = 0;
            GetWindowThreadProcessId(hWnd, out pid);
            if (pid == (uint)targetPid && IsWindowVisible(hWnd))
            {
                RECT rc;
                if (GetWindowRect(hWnd, out rc))
                {
                    int area = Math.Max(0, rc.Width) * Math.Max(0, rc.Height);
                    if (area > bestArea)
                    {
                        bestArea = area;
                        bestHwnd = hWnd;
                    }
                }
            }
            return true;
        }, IntPtr.Zero);

        return bestHwnd;
    }

    public static RECT GetAccurateBounds(IntPtr hWnd)
    {
        RECT dwmRect;
        int hr = DwmGetWindowAttribute(hWnd, DWMWA_EXTENDED_FRAME_BOUNDS, out dwmRect, Marshal.SizeOf(typeof(RECT)));
        if (hr == 0 && dwmRect.Width > 16 && dwmRect.Height > 16)
        {
            return dwmRect;
        }
        RECT winRect;
        GetWindowRect(hWnd, out winRect);
        return winRect;
    }

    private static bool HasVisibleContent(Bitmap bmp)
    {
        int stepX = Math.Max(1, bmp.Width / 32);
        int stepY = Math.Max(1, bmp.Height / 32);
        Color? first = null;
        int nonZeroPixels = 0;
        bool hasVariance = false;

        for (int y = 4; y < bmp.Height - 4; y += stepY)
        {
            for (int x = 4; x < bmp.Width - 4; x += stepX)
            {
                Color c = bmp.GetPixel(x, y);
                if (c.A > 0 && (c.R > 0 || c.G > 0 || c.B > 0))
                {
                    nonZeroPixels++;
                }
                if (!first.HasValue)
                {
                    first = c;
                }
                else if (c.R != first.Value.R || c.G != first.Value.G || c.B != first.Value.B)
                {
                    hasVariance = true;
                }
            }
        }
        return nonZeroPixels > 4 && hasVariance;
    }

    public static string CaptureWindowToPng(IntPtr hWnd, string outputPath, out int width, out int height)
    {
        EnablePerMonitorV2Dpi();
        RECT winRect;
        GetWindowRect(hWnd, out winRect);
        width = Math.Max(1, winRect.Width);
        height = Math.Max(1, winRect.Height);

        using (Bitmap bmp = new Bitmap(width, height, PixelFormat.Format32bppArgb))
        {
            bool pwOk = false;
            using (Graphics g = Graphics.FromImage(bmp))
            {
                IntPtr hdc = g.GetHdc();
                try
                {
                    pwOk = PrintWindow(hWnd, hdc, PW_RENDERFULLCONTENT);
                }
                finally
                {
                    g.ReleaseHdc(hdc);
                }
            }

            if (pwOk && HasVisibleContent(bmp))
            {
                bmp.Save(outputPath, ImageFormat.Png);
                return "PrintWindow(PW_RENDERFULLCONTENT=2)";
            }
        }

        // Fallback: DWM extended frame screen-coordinate capture
        ShowWindow(hWnd, SW_RESTORE);
        SetForegroundWindow(hWnd);
        System.Threading.Thread.Sleep(150);

        RECT bounds = GetAccurateBounds(hWnd);
        width = Math.Max(1, bounds.Width);
        height = Math.Max(1, bounds.Height);

        using (Bitmap screenBmp = new Bitmap(width, height, PixelFormat.Format32bppArgb))
        {
            using (Graphics g = Graphics.FromImage(screenBmp))
            {
                g.CopyFromScreen(bounds.Left, bounds.Top, 0, 0, new Size(width, height), CopyPixelOperation.SourceCopy);
            }
            screenBmp.Save(outputPath, ImageFormat.Png);
            return "CopyFromScreen(DWM_Bounds_Fallback)";
        }
    }
}
"@
}

[PrismWin32Gate]::EnablePerMonitorV2Dpi()

function Write-Section([string]$Title) {
    Write-Host ""
    Write-Host ("=" * 74) -ForegroundColor Cyan
    Write-Host ("  " + $Title) -ForegroundColor Cyan
    Write-Host ("=" * 74) -ForegroundColor Cyan
}

function Write-GateResult([string]$Name, [bool]$Passed, [string]$Detail) {
    $tag = if ($Passed) { "[PASS]" } else { "[FAIL]" }
    $color = if ($Passed) { "Green" } else { "Red" }
    Write-Host ("{0} {1} :: {2}" -f $tag, $Name, $Detail) -ForegroundColor $color
    $script:GateResults += [PSCustomObject]@{
        Gate   = $Name
        Status = if ($Passed) { "PASS" } else { "FAIL" }
        Detail = $Detail
    }
}

function Wait-ForProcessWindow([System.Diagnostics.Process]$Process, [int]$TimeoutMs = 12000) {
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $TimeoutMs) {
        if ($Process.HasExited) {
            return [PSCustomObject]@{ Hwnd = [IntPtr]::Zero; ElapsedMs = $sw.ElapsedMilliseconds }
        }
        $hwnd = [PrismWin32Gate]::FindVisibleWindowForPid($Process.Id)
        if ($hwnd -ne [IntPtr]::Zero) {
            return [PSCustomObject]@{ Hwnd = $hwnd; ElapsedMs = $sw.ElapsedMilliseconds }
        }
        $Process.Refresh()
        if ($Process.MainWindowHandle -ne [IntPtr]::Zero -and [PrismWin32Gate]::IsWindowVisible($Process.MainWindowHandle)) {
            return [PSCustomObject]@{ Hwnd = $Process.MainWindowHandle; ElapsedMs = $sw.ElapsedMilliseconds }
        }
        Start-Sleep -Milliseconds 80
    }
    return [PSCustomObject]@{ Hwnd = [IntPtr]::Zero; ElapsedMs = $sw.ElapsedMilliseconds }
}

function Stop-TestProcess([System.Diagnostics.Process]$Process) {
    if ($null -eq $Process) { return }
    try {
        if (-not $Process.HasExited) {
            $null = $Process.CloseMainWindow()
            if (-not $Process.WaitForExit(800)) {
                Stop-Process -Id $Process.Id -Force -ErrorAction SilentlyContinue
            }
        }
    }
    catch {
        Stop-Process -Id $Process.Id -Force -ErrorAction SilentlyContinue
    }
}

function Resolve-ObjdumpPath {
    $cmd = Get-Command objdump.exe, llvm-objdump.exe -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($null -ne $cmd) {
        return $cmd.Source
    }
    $candidates = @()
    if (-not [string]::IsNullOrWhiteSpace($env:W64DEVKIT_BIN)) {
        $candidates += (Join-Path $env:W64DEVKIT_BIN "objdump.exe")
    }
    $candidates += @(
        "C:\w64devkit\bin\objdump.exe",
        "C:\msys64\mingw64\bin\objdump.exe"
    )
    foreach ($candidate in $candidates) {
        if (Test-Path -LiteralPath $candidate) {
            return $candidate
        }
    }
    return $null
}

$script:GateResults = @()
$projectRoot = (Resolve-Path (Join-Path $scriptRootDir "..")).Path

Write-Section "Prism-Desk MVP Automated Acceptance Suite"
Write-Host ("Target Binary : {0}" -f $ExePath)
Write-Host ("Project Root  : {0}" -f $projectRoot)
Write-Host ("Capture Output: {0}" -f $CapturePath)

if (-not (Test-Path -LiteralPath $ExePath)) {
    Write-Host ""
    Write-Host ("[FATAL] Executable not found at: {0}" -f $ExePath) -ForegroundColor Red
    Write-Host "Build the release binary first (e.g., cargo build --release) and re-run verify_mvp.ps1." -ForegroundColor Yellow
    exit 2
}

$resolvedExe = (Resolve-Path -LiteralPath $ExePath).Path

# ==============================================================================
# Gate 1: Release Single-File Binary Size (<= 3.0 MB)
# ==============================================================================
Write-Section "Gate 1/5 :: Release Single-File Binary Size"
$fileItem = Get-Item -LiteralPath $resolvedExe
$sizeBytes = $fileItem.Length
$sizeKB = [Math]::Round($sizeBytes / 1024.0, 2)
$sizeMB = [Math]::Round($sizeBytes / 1048576.0, 3)
$maxBytes = [long]($MaxSizeMB * 1048576.0)
$sizePassed = ($sizeBytes -gt 0) -and ($sizeBytes -le $maxBytes)

Write-Host ("Exact Size : {0:N0} bytes ({1:F2} KB / {2:F3} MB)" -f $sizeBytes, $sizeKB, $sizeMB)
Write-Host ("Budget Cap : <= {0:F2} MB ({1:N0} bytes)" -f $MaxSizeMB, $maxBytes)
Write-GateResult -Name "1. Binary Size Budget" -Passed $sizePassed -Detail ("{0:F2} KB ({1:F3} MB) vs {2:F1} MB limit" -f $sizeKB, $sizeMB, $MaxSizeMB)

# ==============================================================================
# Gate 2: Dynamic Link Library Dependency Scan (objdump -p)
# ==============================================================================
Write-Section "Gate 2/5 :: PE Dynamic DLL Import Audit (Zero 3rd-Party Runtime)"
$objdumpExe = Resolve-ObjdumpPath
$importedDlls = @()

if ($null -ne $objdumpExe) {
    Write-Host ("Inspector  : {0}" -f $objdumpExe)
    $rawDump = & $objdumpExe -p $resolvedExe 2>&1
    foreach ($line in $rawDump) {
        if ($line -match "^\s*DLL Name:\s*(.+?)\s*$") {
            $importedDlls += $Matches[1].Trim()
        }
    }
}
else {
    Write-Host "Inspector  : objdump not found; falling back to native PE string table scan" -ForegroundColor Yellow
    $rawAscii = [System.Text.Encoding]::ASCII.GetString([System.IO.File]::ReadAllBytes($resolvedExe))
    $importedDlls = [regex]::Matches($rawAscii, "(?i)\b[a-z0-9_\-]+\.dll\b") | ForEach-Object { $_.Value }
}

$importedDlls = @($importedDlls | Sort-Object -Unique)

# Explicit native Windows OS & UCRT / DirectX system DLL allowlist
$allowedSystemDllPatterns = @(
    "^(?i)kernel32\.dll$",
    "^(?i)kernelbase\.dll$",
    "^(?i)ntdll\.dll$",
    "^(?i)user32\.dll$",
    "^(?i)gdi32\.dll$",
    "^(?i)d3d11\.dll$",
    "^(?i)d3dcompiler_47\.dll$",
    "^(?i)dwrite\.dll$",
    "^(?i)dxgi\.dll$",
    "^(?i)d2d1\.dll$",
    "^(?i)dcomp\.dll$",
    "^(?i)dwmapi\.dll$",
    "^(?i)imm32\.dll$",
    "^(?i)uxtheme\.dll$",
    "^(?i)shcore\.dll$",
    "^(?i)shell32\.dll$",
    "^(?i)shlwapi\.dll$",
    "^(?i)ole32\.dll$",
    "^(?i)oleaut32\.dll$",
    "^(?i)combase\.dll$",
    "^(?i)comdlg32\.dll$",
    "^(?i)advapi32\.dll$",
    "^(?i)sechost\.dll$",
    "^(?i)bcrypt\.dll$",
    "^(?i)bcryptprimitives\.dll$",
    "^(?i)rpcrt4\.dll$",
    "^(?i)ws2_32\.dll$",
    "^(?i)userenv\.dll$",
    "^(?i)powrprof\.dll$",
    "^(?i)winmm\.dll$",
    "^(?i)version\.dll$",
    "^(?i)Synchronization\.dll$",
    "^(?i)msvcrt\.dll$",
    "^(?i)ucrtbase\.dll$",
    "^(?i)vcruntime140(_1)?\.dll$",
    "^(?i)api-ms-win-[a-z0-9\-]+\.dll$"
)

# Explicit 3rd-party / bundled runtime blocklist (even if copied into System32)
$forbiddenThirdPartyPatterns = @(
    "^(?i)webview2loader\.dll$",
    "^(?i)msedgewebview2\.dll$",
    "^(?i)libgcc.*\.dll$",
    "^(?i)libstdc\+\+.*\.dll$",
    "^(?i)libwinpthread.*\.dll$",
    "^(?i).*skia.*\.dll$",
    "^(?i).*harfbuzz.*\.dll$",
    "^(?i)sdl[23]?\.dll$",
    "^(?i)glfw3?\.dll$",
    "^(?i)qt[56].*\.dll$"
)

$nonSystemDlls = @()
$sys32Dir = Join-Path $env:SystemRoot "System32"

foreach ($dll in $importedDlls) {
    $isForbidden = $false
    foreach ($pat in $forbiddenThirdPartyPatterns) {
        if ($dll -match $pat) { $isForbidden = $true; break }
    }

    $matchesAllowlist = $false
    foreach ($pat in $allowedSystemDllPatterns) {
        if ($dll -match $pat) { $matchesAllowlist = $true; break }
    }

    $existsInSystem32 = Test-Path -LiteralPath (Join-Path $sys32Dir $dll)

    if ($isForbidden -or (-not $matchesAllowlist -and -not $existsInSystem32)) {
        $nonSystemDlls += $dll
        Write-Host ("  [NON-OS] {0}" -f $dll) -ForegroundColor Red
    }
    else {
        Write-Host ("  [OS-DLL] {0}" -f $dll) -ForegroundColor Gray
    }
}

$dllGatePassed = ($importedDlls.Count -gt 0) -and ($nonSystemDlls.Count -eq 0)
$dllSummary = if ($dllGatePassed) {
    ("{0} native OS DLLs imported, 0 third-party dependencies" -f $importedDlls.Count)
}
else {
    ("Unexpected/3rd-party DLLs: {0}" -f ($nonSystemDlls -join ", "))
}
Write-GateResult -Name "2. Pure OS DLL Dependencies" -Passed $dllGatePassed -Detail $dllSummary

# ==============================================================================
# Gate 3 & Gate 5: Cold-Start Liveness, Memory, 0% Idle CPU & Window Capture
# ==============================================================================
Write-Section "Gate 3/5 & 5/5 :: Cold Start, Memory, 0% Idle CPU & Window Capture"
$hwProc = $null
$captureSaved = $false
$captureMethod = "None"
$capWidth = 0
$capHeight = 0

try {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $resolvedExe
    $psi.WorkingDirectory = $projectRoot
    $psi.UseShellExecute = $false
    $null = $psi.EnvironmentVariables.Remove("PRISM_FORCE_WARP")

    $hwProc = [System.Diagnostics.Process]::Start($psi)
    $winInfo = Wait-ForProcessWindow -Process $hwProc -TimeoutMs 12000
    $coldStartMs = $winInfo.ElapsedMs
    $hwnd = $winInfo.Hwnd

    if ($hwProc.HasExited -or $hwnd -eq [IntPtr]::Zero) {
        $exitInfo = if ($hwProc.HasExited) { "Exited early with code $($hwProc.ExitCode)" } else { "No visible HWND within 12s" }
        Write-GateResult -Name "3. Cold Start, RAM & Idle CPU" -Passed $false -Detail $exitInfo
    }
    else {
        # Allow initial swapchain present & spring settle before sampling stationary idle CPU
        Start-Sleep -Milliseconds 800
        $hwProc.Refresh()

        $wsMB = [Math]::Round($hwProc.WorkingSet64 / 1048576.0, 2)
        $privMB = [Math]::Round($hwProc.PrivateMemorySize64 / 1048576.0, 2)

        $cpuStart = $hwProc.TotalProcessorTime
        $wallTimer = [System.Diagnostics.Stopwatch]::StartNew()
        Start-Sleep -Milliseconds ([int]($IdleWindowSeconds * 1000))
        $wallTimer.Stop()

        $hwProc.Refresh()
        $aliveAfterIdle = -not $hwProc.HasExited
        $cpuEnd = $hwProc.TotalProcessorTime
        $cpuDeltaMs = [Math]::Max(0.0, ($cpuEnd - $cpuStart).TotalMilliseconds)
        $logicalCores = [Math]::Max(1, [Environment]::ProcessorCount)
        $idleCpuPct = [Math]::Round(($cpuDeltaMs / ($wallTimer.Elapsed.TotalMilliseconds * $logicalCores)) * 100.0, 3)
        $singleCorePct = [Math]::Round(($cpuDeltaMs / $wallTimer.Elapsed.TotalMilliseconds) * 100.0, 2)

        $bounds = [PrismWin32Gate]::GetAccurateBounds($hwnd)
        Write-Host ("HWND            : 0x{0:X} ({1}x{2} px, visible in {3} ms)" -f $hwnd.ToInt64(), $bounds.Width, $bounds.Height, $coldStartMs)
        Write-Host ("WorkingSet64    : {0:F2} MB" -f $wsMB)
        Write-Host ("PrivateMemory64 : {0:F2} MB" -f $privMB)
        Write-Host ("Idle CPU ({0:F1}s) : delta = {1:F2} ms ({2:F3}% total CPU / {3:F2}% of 1 core)" -f $IdleWindowSeconds, $cpuDeltaMs, $idleCpuPct, $singleCorePct)

        # Stationary UI loop blocked on GetMessageW / MsgWaitForMultipleObjects consumes ~0 ms (< 1% of 1 core)
        $idleGateOk = $aliveAfterIdle -and ($singleCorePct -le 1.5)
        Write-GateResult -Name "3. Cold Start, RAM & Idle CPU" -Passed $idleGateOk -Detail (
            "Start={0}ms, WS={1:F2}MB, Private={2:F2}MB, IdleCPU={3:F3}% (delta {4:F1}ms/{5:F1}s)" -f $coldStartMs, $wsMB, $privMB, $idleCpuPct, $cpuDeltaMs, $IdleWindowSeconds
        )

        # Gate 5: Capture live hardware window to mvp_capture.png
        $captureDir = Split-Path -Parent $CapturePath
        if ($captureDir -and -not (Test-Path -LiteralPath $captureDir)) {
            $null = New-Item -ItemType Directory -Path $captureDir -Force
        }
        if (Test-Path -LiteralPath $CapturePath) {
            Remove-Item -LiteralPath $CapturePath -Force
        }

        $captureMethod = [PrismWin32Gate]::CaptureWindowToPng($hwnd, $CapturePath, [ref]$capWidth, [ref]$capHeight)
        if (Test-Path -LiteralPath $CapturePath) {
            $capLen = (Get-Item -LiteralPath $CapturePath).Length
            $captureSaved = ($capLen -gt 512)
        }
    }
}
finally {
    Stop-TestProcess -Process $hwProc
}

# ==============================================================================
# Gate 4: PRISM_FORCE_WARP=1 Software Rasterizer Fallback Liveness
# ==============================================================================
Write-Section "Gate 4/5 :: PRISM_FORCE_WARP=1 Software Rasterizer Fallback"
$warpProc = $null
try {
    $warpPsi = New-Object System.Diagnostics.ProcessStartInfo
    $warpPsi.FileName = $resolvedExe
    $warpPsi.WorkingDirectory = $projectRoot
    $warpPsi.UseShellExecute = $false
    $warpPsi.EnvironmentVariables["PRISM_FORCE_WARP"] = "1"

    $warpProc = [System.Diagnostics.Process]::Start($warpPsi)
    $warpWin = Wait-ForProcessWindow -Process $warpProc -TimeoutMs 12000
    Start-Sleep -Milliseconds 700
    $warpProc.Refresh()

    $warpAlive = (-not $warpProc.HasExited) -and ($warpWin.Hwnd -ne [IntPtr]::Zero)
    if ($warpAlive) {
        $warpWsMB = [Math]::Round($warpProc.WorkingSet64 / 1048576.0, 2)
        $warpPrivMB = [Math]::Round($warpProc.PrivateMemorySize64 / 1048576.0, 2)
        Write-Host ("WARP HWND       : 0x{0:X} (visible in {1} ms)" -f $warpWin.Hwnd.ToInt64(), $warpWin.ElapsedMs)
        Write-Host ("WARP Memory     : WS={0:F2} MB, Private={1:F2} MB" -f $warpWsMB, $warpPrivMB)

        # Fallback screenshot capture if Gate 3 hardware swapchain capture did not produce an image
        if (-not $captureSaved) {
            $captureMethod = "WARP+" + [PrismWin32Gate]::CaptureWindowToPng($warpWin.Hwnd, $CapturePath, [ref]$capWidth, [ref]$capHeight)
            if (Test-Path -LiteralPath $CapturePath) {
                $captureSaved = ((Get-Item -LiteralPath $CapturePath).Length -gt 512)
            }
        }

        Write-GateResult -Name "4. PRISM_FORCE_WARP=1 Fallback" -Passed $true -Detail ("Alive & visible in {0}ms (WS={1:F2}MB, Private={2:F2}MB)" -f $warpWin.ElapsedMs, $warpWsMB, $warpPrivMB)
    }
    else {
        $warpErr = if ($warpProc.HasExited) { "Exited with code $($warpProc.ExitCode)" } else { "No visible HWND under WARP mode" }
        Write-GateResult -Name "4. PRISM_FORCE_WARP=1 Fallback" -Passed $false -Detail $warpErr
    }
}
finally {
    Stop-TestProcess -Process $warpProc
}

# Report Gate 5 result after both hardware & WARP capture opportunities
if ($captureSaved -and (Test-Path -LiteralPath $CapturePath)) {
    $capBytes = (Get-Item -LiteralPath $CapturePath).Length
    $capKB = [Math]::Round($capBytes / 1024.0, 1)
    Write-Host ("Screenshot      : {0} ({1}x{2} px, {3:F1} KB via {4})" -f $CapturePath, $capWidth, $capHeight, $capKB, $captureMethod)
    Write-GateResult -Name "5. Window Visual Capture" -Passed $true -Detail ("Saved {0} ({1}x{2}px, {3:F1}KB via {4})" -f $CapturePath, $capWidth, $capHeight, $capKB, $captureMethod)
}
else {
    Write-GateResult -Name "5. Window Visual Capture" -Passed $false -Detail ("Failed to capture non-empty PNG at {0}" -f $CapturePath)
}

# ==============================================================================
# Final Gate Summary
# ==============================================================================
Write-Section "Prism-Desk MVP Verification Summary"
$script:GateResults | Format-Table -AutoSize | Out-String | ForEach-Object { Write-Host $_.TrimEnd() }

$failedGates = @($script:GateResults | Where-Object { $_.Status -ne "PASS" })
if ($failedGates.Count -eq 0) {
    Write-Host ""
    Write-Host "ALL 5 GATES PASSED." -ForegroundColor Green
    exit 0
}
else {
    Write-Host ""
    Write-Host ("{0} GATE(S) FAILED." -f $failedGates.Count) -ForegroundColor Red
    exit 1
}
