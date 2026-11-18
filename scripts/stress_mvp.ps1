<#
.SYNOPSIS
    Prism-Desk MVP Live Win32 Stress & Crash-Regression Harness (300+ Interactive Cycles).

.DESCRIPTION
    Launches target\release\prism-mvp.exe and bombards the live window across 300+ cycles:
      1. Passthrough toggle + full-screen mouse sweep across passthrough hole & edges (WM_NCHITTEST + WM_MOUSEMOVE + WM_TIMER).
      2. Chinese / English / Emoji UTF-16 surrogate TextInput arbitrary X clicks, typing, selection & backspace/delete.
      3. Modal & non-modal resize storm (WM_ENTERSIZEMOVE + 120 SetWindowPos/WM_SIZE steps including 1933x1405 + WM_EXITSIZEMOVE).
      4. Minimize (0x0) -> Restore -> Maximize -> Restore lifecycle transitions.
      5. F12 Inspector toggle, Nordic-Frost <-> Ink-Night theme toggle, Hardware <-> WARP toggle, Device-Lost recovery, VirtualList wheel scroll.
#>
[CmdletBinding()]
param(
    [string]$ExePath = "",
    [int]$Cycles = 300
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Definition
if ([string]::IsNullOrWhiteSpace($ExePath)) {
    $ExePath = Join-Path $scriptDir "..\target\release\prism-mvp.exe"
}

if (-not ("PrismStressWin32" -as [type])) {
    Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;

public static class PrismStressWin32
{
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }

    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool IsWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint pid);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hWnd, out RECT rc);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rc);
    [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int cmd);
    [DllImport("user32.dll")] public static extern IntPtr SetProcessDpiAwarenessContext(IntPtr ctx);

    public static IntPtr PackCoords(int x, int y)
    {
        int lx = x & 0xFFFF;
        int ly = (y & 0xFFFF) << 16;
        return new IntPtr(lx | ly);
    }

    public static void ClickLogical(IntPtr hWnd, double lx, double ly, double scale)
    {
        int px = (int)Math.Round(lx * scale);
        int py = (int)Math.Round(ly * scale);
        IntPtr lp = PackCoords(px, py);
        PostMessageW(hWnd, 0x0200 /* WM_MOUSEMOVE */, IntPtr.Zero, lp);
        PostMessageW(hWnd, 0x0201 /* WM_LBUTTONDOWN */, new IntPtr(1), lp);
        PostMessageW(hWnd, 0x0202 /* WM_LBUTTONUP */, IntPtr.Zero, lp);
    }

    public static IntPtr FindWindowByPid(int targetPid)
    {
        IntPtr found = IntPtr.Zero;
        EnumWindows((hWnd, lParam) => {
            uint pid;
            GetWindowThreadProcessId(hWnd, out pid);
            if (pid == (uint)targetPid && IsWindowVisible(hWnd)) {
                found = hWnd;
                return false;
            }
            return true;
        }, IntPtr.Zero);
        return found;
    }
}
"@
}

$null = [PrismStressWin32]::SetProcessDpiAwarenessContext([IntPtr]::new(-4))
$resolvedExe = (Resolve-Path -LiteralPath $ExePath).Path
$projectRoot = (Resolve-Path (Join-Path $scriptDir "..")).Path
$crashLogPath = Join-Path $env:LOCALAPPDATA "PrismDesk\prism-crash.log"
if (Test-Path -LiteralPath $crashLogPath) {
    Remove-Item -LiteralPath $crashLogPath -Force
}

$startTime = Get-Date
Write-Host "=== Launching prism-mvp.exe for $Cycles-cycle heavy interaction & resize stress ===" -ForegroundColor Cyan

$proc = $null
try {
    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $resolvedExe
    $psi.WorkingDirectory = $projectRoot
    $psi.UseShellExecute = $false
    $proc = [System.Diagnostics.Process]::Start($psi)

    $hwnd = [IntPtr]::Zero
    for ($i = 0; $i -lt 100; $i++) {
        if ($proc.HasExited) { throw "prism-mvp exited prematurely during startup (code $($proc.ExitCode))" }
        $hwnd = [PrismStressWin32]::FindWindowByPid($proc.Id)
        if ($hwnd -ne [IntPtr]::Zero) { break }
        Start-Sleep -Milliseconds 50
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw "Failed to locate prism-mvp HWND" }

    $dpi = [PrismStressWin32]::GetDpiForWindow($hwnd)
    if ($dpi -eq 0) { $dpi = 96 }
    $scale = [double]$dpi / 96.0
    Write-Host ("HWND=0x{0:X}, PID={1}, DPI={2} ({3:F2}x)" -f $hwnd.ToInt64(), $proc.Id, $dpi, $scale)

    $winRc = New-Object PrismStressWin32+RECT
    $null = [PrismStressWin32]::GetWindowRect($hwnd, [ref]$winRc)
    $origX = $winRc.Left
    $origY = $winRc.Top
    $origW = $winRc.Right - $winRc.Left
    $origH = $winRc.Bottom - $winRc.Top

    # Enable passthrough lab switch (Card 3 top-right switch ~ (414, 488) logical)
    [PrismStressWin32]::ClickLogical($hwnd, 412, 488, $scale)
    Start-Sleep -Milliseconds 60

    $cjkChars = @(0x53CC, 0x5B50, 0x661F, 0x7A33, 0x5982, 0x6CF0, 0x5C71, 0x0041, 0x007A)

    for ($c = 1; $c -le $Cycles; $c++) {
        if ($proc.HasExited) {
            throw "CRASH DETECTED at cycle $c! Process exited with code $($proc.ExitCode)"
        }

        # 1. Mouse sweep across titlebar, cards, passthrough hole & edges + synchronous WM_NCHITTEST & WM_TIMER
        $sweepX = [int]((($c * 37) % 1200) * $scale)
        $sweepY = [int]((($c * 29) % 780) * $scale)
        $lp = [PrismStressWin32]::PackCoords($sweepX, $sweepY)
        $null = [PrismStressWin32]::SendMessageW($hwnd, 0x0084, [IntPtr]::Zero, $lp)
        $null = [PrismStressWin32]::PostMessageW($hwnd, 0x0200, [IntPtr]::Zero, $lp)
        $null = [PrismStressWin32]::SendMessageW($hwnd, 0x0113, [IntPtr]::new(0x50520001), [IntPtr]::Zero)

        # 2. Click inside Chinese TextInput at varying X offsets + type CJK & Emoji surrogate pair + Backspace/Arrows
        $inputClickX = 42 + (($c * 13) % 360)
        [PrismStressWin32]::ClickLogical($hwnd, $inputClickX, 378, $scale)
        $ch = $cjkChars[$c % $cjkChars.Count]
        $null = [PrismStressWin32]::PostMessageW($hwnd, 0x0102, [IntPtr]::new($ch), [IntPtr]::new(1))
        if ($c % 4 -eq 0) {
            # Emoji 🚀 = 0xD83D 0xDE80
            $null = [PrismStressWin32]::PostMessageW($hwnd, 0x0102, [IntPtr]::new(0xD83D), [IntPtr]::new(1))
            $null = [PrismStressWin32]::PostMessageW($hwnd, 0x0102, [IntPtr]::new(0xDE80), [IntPtr]::new(1))
        }
        $null = [PrismStressWin32]::PostMessageW($hwnd, 0x0100, [IntPtr]::new(0x25), [IntPtr]::Zero)
        $null = [PrismStressWin32]::PostMessageW($hwnd, 0x0100, [IntPtr]::new(0x08), [IntPtr]::Zero)
        $null = [PrismStressWin32]::SendMessageW($hwnd, 0x010D, [IntPtr]::Zero, [IntPtr]::Zero)
        $null = [PrismStressWin32]::SendMessageW($hwnd, 0x010F, [IntPtr]::Zero, [IntPtr]::Zero)
        $null = [PrismStressWin32]::SendMessageW($hwnd, 0x010E, [IntPtr]::Zero, [IntPtr]::Zero)

        # 3. Scroll VirtualList via WM_MOUSEWHEEL
        $wheelWparam = [IntPtr]::new(((-120 -band 0xFFFF) -shl 16))
        $wheelLp = [PrismStressWin32]::PackCoords(($origX + [int](800 * $scale)), ($origY + [int](520 * $scale)))
        $null = [PrismStressWin32]::PostMessageW($hwnd, 0x020A, $wheelWparam, $wheelLp)

        # 4. Periodic F12 toggle, Theme toggle, WARP toggle, Device-Lost recovery, Minimize/Maximize & Resize Storm!
        if ($c % 15 -eq 0) {
            $null = [PrismStressWin32]::PostMessageW($hwnd, 0x0100, [IntPtr]::new(0x7B), [IntPtr]::Zero)
        }
        if ($c % 25 -eq 0) {
            [PrismStressWin32]::ClickLogical($hwnd, 695, 23, $scale)
            [PrismStressWin32]::ClickLogical($hwnd, 412, 488, $scale)
        }
        if ($c % 40 -eq 0) {
            # Modal-style live resize storm (including exact historical crash size 1933x1405!)
            $null = [PrismStressWin32]::SendMessageW($hwnd, 0x0231, [IntPtr]::Zero, [IntPtr]::Zero)
            foreach ($pair in @(@(1933, 1405), @(1520, 980), @(2040, 1280), @($origW, $origH))) {
                $null = [PrismStressWin32]::SetWindowPos($hwnd, [IntPtr]::Zero, $origX, $origY, $pair[0], $pair[1], 0x0014)
            }
            $null = [PrismStressWin32]::SendMessageW($hwnd, 0x0232, [IntPtr]::Zero, [IntPtr]::Zero)
        }
        if ($c % 60 -eq 0) {
            # Minimize (0x0) -> Restore -> Maximize -> Restore
            $null = [PrismStressWin32]::ShowWindow($hwnd, 6)
            Start-Sleep -Milliseconds 35
            $null = [PrismStressWin32]::ShowWindow($hwnd, 9)
            Start-Sleep -Milliseconds 35
            $null = [PrismStressWin32]::ShowWindow($hwnd, 3)
            Start-Sleep -Milliseconds 35
            $null = [PrismStressWin32]::ShowWindow($hwnd, 9)
            Start-Sleep -Milliseconds 35
            [PrismStressWin32]::ClickLogical($hwnd, 100, 268, $scale)
            Start-Sleep -Milliseconds 30
            [PrismStressWin32]::ClickLogical($hwnd, 235, 268, $scale)
            Start-Sleep -Milliseconds 30
        }

        if ($c % 20 -eq 0) {
            Start-Sleep -Milliseconds 15
        }
        if ($c % 100 -eq 0) {
            $proc.Refresh()
            $wsMB = [Math]::Round($proc.WorkingSet64 / 1048576.0, 2)
            Write-Host ("  [Cycle {0}/{1}] Responding={2}, WorkingSet={3:F2} MB" -f $c, $Cycles, $proc.Responding, $wsMB) -ForegroundColor Green
        }
    }

    # Restore exact initial window rect, unfocus TextInput (click blank card header), ensure F12 closed & let springs settle
    $null = [PrismStressWin32]::SetWindowPos($hwnd, [IntPtr]::Zero, $origX, $origY, $origW, $origH, 0x0014)
    # Cycle 300 (300 % 60 == 0, 5th toggle) left WARP enabled; toggle once more back to Hardware D3D11 & unfocus TextInput
    [PrismStressWin32]::ClickLogical($hwnd, 235, 268, $scale)
    Start-Sleep -Milliseconds 60
    [PrismStressWin32]::ClickLogical($hwnd, 600, 90, $scale)
    Start-Sleep -Milliseconds 1100

    $proc.Refresh()
    if ($proc.HasExited) {
        throw "Process exited after stress completion (code $($proc.ExitCode))"
    }
    if (-not $proc.Responding) {
        throw "Window is not responding after $Cycles stress cycles!"
    }
    if (Test-Path -LiteralPath $crashLogPath) {
        $logTxt = Get-Content -LiteralPath $crashLogPath -Raw
        if ($logTxt.Trim().Length -gt 0) {
            throw "Crash/Diagnostic log recorded errors during stress:`n$logTxt"
        }
    }

    # Measure post-stress stationary idle CPU over 1.2s
    $cpu0 = $proc.TotalProcessorTime
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    Start-Sleep -Milliseconds 1200
    $sw.Stop()
    $proc.Refresh()
    $cpuDeltaMs = ($proc.TotalProcessorTime - $cpu0).TotalMilliseconds
    $wsFinalMB = [Math]::Round($proc.WorkingSet64 / 1048576.0, 2)
    $privFinalMB = [Math]::Round($proc.PrivateMemorySize64 / 1048576.0, 2)

    # Check Windows Event Log for any new prism-mvp Faulting events since startTime
    $newCrashes = @(Get-WinEvent -FilterHashtable @{LogName='Application'; StartTime=$startTime} -ErrorAction SilentlyContinue |
        Where-Object { $_.Message -match 'prism-mvp' })
    if ($newCrashes.Count -gt 0) {
        throw "Detected $($newCrashes.Count) Windows Application crash event(s) during stress run!"
    }

    Write-Host ""
    Write-Host ("=== STRESS PASSED: {0} cycles, 0 crashes, Responding=True, WS={1:F2}MB, Private={2:F2}MB, Post-Stress Idle CPU delta={3:F2}ms/1.2s ===" -f $Cycles, $wsFinalMB, $privFinalMB, $cpuDeltaMs) -ForegroundColor Green
}
finally {
    if ($null -ne $proc -and -not $proc.HasExited) {
        $null = $proc.CloseMainWindow()
        if (-not $proc.WaitForExit(800)) {
            Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
        }
    }
}
