<#
.SYNOPSIS
    Gets or sets the Windows "Automatically hide the taskbar" setting cleanly without restarting Explorer.
    Part of StillGuard.
#>
[CmdletBinding(DefaultParameterSetName = "Status")]
param(
    [Parameter(ParameterSetName = "Enable")]
    [switch]$Enable,

    [Parameter(ParameterSetName = "Disable")]
    [switch]$Disable,

    [Parameter(ParameterSetName = "Status")]
    [switch]$Status
)

Set-StrictMode -Version Latest
$ErrorActionPreference = "Stop"

$helperCode = @'
using System;
using System.Runtime.InteropServices;

namespace OledTaskbarHelper
{
    public static class TaskbarApi
    {
        [StructLayout(LayoutKind.Sequential)]
        private struct RECT { public int Left, Top, Right, Bottom; }

        [StructLayout(LayoutKind.Sequential)]
        private struct APPBARDATA
        {
            public int cbSize;
            public IntPtr hWnd;
            public uint uCallbackMessage;
            public uint uEdge;
            public RECT rc;
            public IntPtr lParam;
        }

        [DllImport("shell32.dll")]
        private static extern IntPtr SHAppBarMessage(uint dwMessage, ref APPBARDATA pData);

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern IntPtr FindWindow(string lpClassName, string lpWindowName);

        private const uint ABM_GETSTATE = 0x00000004;
        private const uint ABM_SETSTATE = 0x0000000A;
        private const int ABS_AUTOHIDE = 0x00000001;

        public static bool HasShellTray()
        {
            return FindWindow("Shell_TrayWnd", null) != IntPtr.Zero;
        }

        public static bool GetAutoHideViaApi()
        {
            IntPtr hWnd = FindWindow("Shell_TrayWnd", null);
            var abd = new APPBARDATA { cbSize = Marshal.SizeOf(typeof(APPBARDATA)), hWnd = hWnd };
            return (SHAppBarMessage(ABM_GETSTATE, ref abd).ToInt32() & ABS_AUTOHIDE) != 0;
        }

        public static bool SetAutoHideViaApi(bool enable)
        {
            IntPtr hWnd = FindWindow("Shell_TrayWnd", null);
            if (hWnd == IntPtr.Zero) return false;
            var abd = new APPBARDATA
            {
                cbSize = Marshal.SizeOf(typeof(APPBARDATA)),
                hWnd = hWnd,
                lParam = (IntPtr)(enable ? ABS_AUTOHIDE : 0)
            };
            SHAppBarMessage(ABM_SETSTATE, ref abd);
            return true;
        }
    }
}
'@

if (-not ("OledTaskbarHelper.TaskbarApi" -as [type])) {
    Add-Type -TypeDefinition $helperCode -Language CSharp
}

$RegPath = "HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3"

function Get-TaskbarAutoHideState {
    try {
        $settings = (Get-ItemProperty -Path $RegPath -Name "Settings" -ErrorAction Stop).Settings
        if ($null -ne $settings -and $settings.Length -gt 8) {
            return (($settings[8] -band 0x01) -ne 0)
        }
    }
    catch { }
    if ([OledTaskbarHelper.TaskbarApi]::HasShellTray()) {
        return [OledTaskbarHelper.TaskbarApi]::GetAutoHideViaApi()
    }
    return $false
}

function Set-TaskbarAutoHideState {
    param([bool]$AutoHide)

    $appliedLive = [OledTaskbarHelper.TaskbarApi]::SetAutoHideViaApi($AutoHide)

    try {
        $settings = [byte[]](Get-ItemProperty -Path $RegPath -Name "Settings" -ErrorAction Stop).Settings
        if ($null -ne $settings -and $settings.Length -gt 8) {
            $desiredByte = if ($AutoHide) { [byte]($settings[8] -bor 0x01) } else { [byte]($settings[8] -band 0xFE) }
            if ($settings[8] -ne $desiredByte) {
                $settings[8] = $desiredByte
                Set-ItemProperty -Path $RegPath -Name "Settings" -Value $settings -Type Binary
            }
        }
    }
    catch {
        if (-not $appliedLive) {
            throw "Failed to update taskbar auto-hide setting: $($_.Exception.Message)"
        }
    }
}

if ($Enable) {
    Set-TaskbarAutoHideState -AutoHide $true
    Write-Output "Taskbar auto-hide: ENABLED"
}
elseif ($Disable) {
    Set-TaskbarAutoHideState -AutoHide $false
    Write-Output "Taskbar auto-hide: DISABLED"
}
else {
    return (Get-TaskbarAutoHideState)
}
