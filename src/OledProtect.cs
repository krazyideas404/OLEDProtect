// SPDX-License-Identifier: LicenseRef-MITNC-1.0
// StillGuard - Native Windows OLED Panel Protection & Idle Auto-Minimizer
// Zero external dependencies. Compiles with Windows' built-in .NET Framework 4.x csc.exe (C# 5).

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
using System.Web.Script.Serialization;
using System.Windows.Forms;
using Microsoft.Win32;

[assembly: AssemblyTitle("StillGuard")]
[assembly: AssemblyProduct("StillGuard")]
[assembly: AssemblyDescription("Lightweight Windows OLED protection tray app with a pure-black dark UI that auto-minimizes idle apps and auto-hides the taskbar.")]
[assembly: AssemblyVersion("1.2.0.0")]
[assembly: AssemblyFileVersion("1.2.0.0")]

namespace OledProtect
{
    // =========================================================================
    // Configuration Model (persisted to config.json, managed via Settings UI)
    // =========================================================================
    public class AppConfig
    {
        public int idleTimeoutSeconds { get; set; }
        public int pollIntervalSeconds { get; set; }
        public int recheckMinimizeCooldownSeconds { get; set; }
        public double audioPeakThreshold { get; set; }
        public bool showTrayIcon { get; set; }
        public bool logEnabled { get; set; }
        public int maxLogSizeKB { get; set; }

        public bool checkAudioPlayback { get; set; }
        public bool requireVisibleWindowForAudio { get; set; }
        public bool checkGamepadInput { get; set; }
        public bool checkDirectInputControllers { get; set; }
        public bool checkD3DFullscreen { get; set; }
        public bool checkWebcamActive { get; set; }
        public bool checkMicrophoneActive { get; set; }
        public bool checkScreenRecordingAndSharing { get; set; }
        public bool checkPresentationMode { get; set; }
        public bool checkDisplayRequired { get; set; }
        public bool exemptFullscreenVideoPlayersWhenSilent { get; set; }

        public List<string> neverBlockProcesses { get; set; }
        public List<string> ignoreAudioFromProcesses { get; set; }
        public List<string> ignoreMicrophoneFromProcesses { get; set; }
        public List<string> captureRecordingProcesses { get; set; }
        public List<string> screenShareWindowTitlePatterns { get; set; }
        public List<string> browserProcesses { get; set; }
        public List<string> ignoreMusicBrowserTitlePatterns { get; set; }
        public List<string> videoPlayerProcesses { get; set; }
        public List<string> exemptForegroundProcesses { get; set; }
        public List<string> neverMinimizeProcesses { get; set; }

        public static AppConfig CreateDefault()
        {
            return new AppConfig
            {
                idleTimeoutSeconds = 300,
                pollIntervalSeconds = 5,
                recheckMinimizeCooldownSeconds = 60,
                audioPeakThreshold = 0.001,
                showTrayIcon = true,
                logEnabled = true,
                maxLogSizeKB = 512,
                checkAudioPlayback = true,
                requireVisibleWindowForAudio = true,
                checkGamepadInput = true,
                checkDirectInputControllers = true,
                checkD3DFullscreen = true,
                checkWebcamActive = true,
                checkMicrophoneActive = true,
                checkScreenRecordingAndSharing = true,
                checkPresentationMode = false,
                checkDisplayRequired = false,
                exemptFullscreenVideoPlayersWhenSilent = false,
                neverBlockProcesses = new List<string> { "Discord", "DiscordPTB", "DiscordCanary" },
                ignoreAudioFromProcesses = new List<string>
                {
                    "Spotify", "MusicBee", "foobar2000", "iTunes", "AppleMusic", "TIDAL",
                    "AIMP", "Winamp", "Amazon Music", "Qobuz", "Deezer", "YouTube Music",
                    "YouTube Music Desktop App", "ytmdesktop", "SoundCloud", "MediaMonkey",
                    "Clementine", "Strawberry", "Music.UI"
                },
                ignoreMicrophoneFromProcesses = new List<string>
                {
                    "NVIDIA Broadcast", "NVBroadcast", "Krisp", "voicemeeter",
                    "voicemeeterpro", "voicemeeter8", "voicemeeter8x64",
                    "SteelSeriesSonar", "SteelSeriesGG", "ElgatoAudioControlServer", "WaveLink"
                },
                captureRecordingProcesses = new List<string>
                {
                    "obs64", "obs32", "Streamlabs OBS", "Streamlabs Desktop",
                    "XSplit.Core", "bdcam", "CamRecorder", "Loom"
                },
                screenShareWindowTitlePatterns = new List<string>
                {
                    "is sharing your screen", "is sharing a window", "is sharing your window",
                    "You are screen sharing", "Zoom Share Statusbar"
                },
                browserProcesses = new List<string>
                {
                    "chrome", "msedge", "firefox", "brave", "opera", "opera_gx",
                    "vivaldi", "arc", "waterfox", "librewolf", "zen"
                },
                ignoreMusicBrowserTitlePatterns = new List<string>
                {
                    "Discord", "Spotify", "YouTube Music", "SoundCloud", "Apple Music",
                    "TIDAL", "Deezer", "Pandora", "Amazon Music", "Bandcamp", "Mixcloud", "Qobuz"
                },
                videoPlayerProcesses = new List<string>
                {
                    "vlc", "mpv", "mpc-hc64", "mpc-hc", "mpc-be64", "mpc-be",
                    "PotPlayerMini64", "PotPlayerMini", "kodi", "stremio", "Plex",
                    "PlexMediaPlayer", "JellyfinMediaPlayer", "wmplayer", "Video.UI",
                    "Microsoft.Media.Player", "Netflix"
                },
                exemptForegroundProcesses = new List<string>(),
                neverMinimizeProcesses = new List<string>()
            };
        }

        public AppConfig Clone()
        {
            var copy = new AppConfig
            {
                idleTimeoutSeconds = this.idleTimeoutSeconds,
                pollIntervalSeconds = this.pollIntervalSeconds,
                recheckMinimizeCooldownSeconds = this.recheckMinimizeCooldownSeconds,
                audioPeakThreshold = this.audioPeakThreshold,
                showTrayIcon = this.showTrayIcon,
                logEnabled = this.logEnabled,
                maxLogSizeKB = this.maxLogSizeKB,
                checkAudioPlayback = this.checkAudioPlayback,
                requireVisibleWindowForAudio = this.requireVisibleWindowForAudio,
                checkGamepadInput = this.checkGamepadInput,
                checkDirectInputControllers = this.checkDirectInputControllers,
                checkD3DFullscreen = this.checkD3DFullscreen,
                checkWebcamActive = this.checkWebcamActive,
                checkMicrophoneActive = this.checkMicrophoneActive,
                checkScreenRecordingAndSharing = this.checkScreenRecordingAndSharing,
                checkPresentationMode = this.checkPresentationMode,
                checkDisplayRequired = this.checkDisplayRequired,
                exemptFullscreenVideoPlayersWhenSilent = this.exemptFullscreenVideoPlayersWhenSilent,
                neverBlockProcesses = CopyList(this.neverBlockProcesses),
                ignoreAudioFromProcesses = CopyList(this.ignoreAudioFromProcesses),
                ignoreMicrophoneFromProcesses = CopyList(this.ignoreMicrophoneFromProcesses),
                captureRecordingProcesses = CopyList(this.captureRecordingProcesses),
                screenShareWindowTitlePatterns = CopyList(this.screenShareWindowTitlePatterns),
                browserProcesses = CopyList(this.browserProcesses),
                ignoreMusicBrowserTitlePatterns = CopyList(this.ignoreMusicBrowserTitlePatterns),
                videoPlayerProcesses = CopyList(this.videoPlayerProcesses),
                exemptForegroundProcesses = CopyList(this.exemptForegroundProcesses),
                neverMinimizeProcesses = CopyList(this.neverMinimizeProcesses)
            };
            copy.Normalize();
            return copy;
        }

        private static List<string> CopyList(List<string> src)
        {
            return src == null ? new List<string>() : new List<string>(src);
        }

        public void Normalize()
        {
            var d = CreateDefault();
            if (idleTimeoutSeconds < 10) idleTimeoutSeconds = 10;
            if (pollIntervalSeconds < 1) pollIntervalSeconds = 1;
            if (recheckMinimizeCooldownSeconds < 5) recheckMinimizeCooldownSeconds = 5;
            if (audioPeakThreshold <= 0) audioPeakThreshold = 0.001;
            if (maxLogSizeKB < 32) maxLogSizeKB = 512;

            if (neverBlockProcesses == null) neverBlockProcesses = d.neverBlockProcesses;
            if (ignoreAudioFromProcesses == null) ignoreAudioFromProcesses = d.ignoreAudioFromProcesses;
            if (ignoreMicrophoneFromProcesses == null) ignoreMicrophoneFromProcesses = d.ignoreMicrophoneFromProcesses;
            if (captureRecordingProcesses == null) captureRecordingProcesses = d.captureRecordingProcesses;
            if (screenShareWindowTitlePatterns == null) screenShareWindowTitlePatterns = d.screenShareWindowTitlePatterns;
            if (browserProcesses == null) browserProcesses = d.browserProcesses;
            if (ignoreMusicBrowserTitlePatterns == null) ignoreMusicBrowserTitlePatterns = d.ignoreMusicBrowserTitlePatterns;
            if (videoPlayerProcesses == null) videoPlayerProcesses = d.videoPlayerProcesses;
            if (exemptForegroundProcesses == null) exemptForegroundProcesses = new List<string>();
            if (neverMinimizeProcesses == null) neverMinimizeProcesses = new List<string>();
        }
    }

    public class ActiveAudioSessionInfo
    {
        public uint ProcessId;
        public string ProcessName;
        public float PeakLevel;
        public bool IsSystemSounds;
    }

    public class WindowItemInfo
    {
        public IntPtr Handle;
        public uint ProcessId;
        public string ProcessName;
        public string ClassName;
        public string Title;
        public bool HasMinimizeBox;
    }

    public class ForegroundInfo
    {
        public IntPtr Handle;
        public uint ProcessId;
        public string ProcessName;
        public string ClassName;
        public string Title;
        public bool IsFullscreen;
    }

    public class ActivityReport
    {
        public bool IsExemptActive;
        public List<string> Reasons = new List<string>();
        public int NotificationState;
        public uint ExecutionState;
        public ForegroundInfo Foreground;
        public List<WindowItemInfo> VisibleWindows = new List<WindowItemInfo>();
    }

    // =========================================================================
    // Native Windows APIs (Idle, Controllers, WASAPI, Taskbar, DWM Dark Mode)
    // =========================================================================
    public static class NativeApi
    {
        // --- Console Attach (for --dry-run from CLI/bat) ---
        [DllImport("kernel32.dll")]
        public static extern bool AttachConsole(int dwProcessId);

        public const int ATTACH_PARENT_PROCESS = -1;

        // --- High-DPI Awareness (crisp rendering on 1440p/4K OLED displays) ---
        [DllImport("user32.dll")]
        private static extern bool SetProcessDPIAware();

        public static void EnableDpiAwareness()
        {
            try { SetProcessDPIAware(); }
            catch { }
        }

        // --- Native Cue Banner (placeholder text inside dark TextBox controls) ---
        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern IntPtr SendMessage(IntPtr hWnd, int msg, IntPtr wParam, string lParam);

        private const int EM_SETCUEBANNER = 0x1501;

        public static void SetCueBanner(TextBox textBox, string placeholder)
        {
            if (textBox == null || string.IsNullOrEmpty(placeholder)) return;
            Action apply = delegate
            {
                try
                {
                    if (textBox.IsHandleCreated)
                        SendMessage(textBox.Handle, EM_SETCUEBANNER, (IntPtr)1, placeholder);
                }
                catch { }
            };
            if (textBox.IsHandleCreated) apply();
            textBox.HandleCreated += delegate { apply(); };
        }

        // --- Idle Time ---
        [StructLayout(LayoutKind.Sequential)]
        private struct LASTINPUTINFO
        {
            public uint cbSize;
            public uint dwTime;
        }

        [DllImport("user32.dll", SetLastError = true)]
        private static extern bool GetLastInputInfo(ref LASTINPUTINFO plii);

        [DllImport("kernel32.dll")]
        private static extern uint GetTickCount();

        public static double GetInputIdleSeconds()
        {
            var lii = new LASTINPUTINFO { cbSize = (uint)Marshal.SizeOf(typeof(LASTINPUTINFO)) };
            if (!GetLastInputInfo(ref lii))
                return 0.0;
            uint now = GetTickCount();
            uint elapsedMs = unchecked(now - lii.dwTime);
            return elapsedMs / 1000.0;
        }

        // --- XInput Gamepad (Xbox / Steam Input) ---
        [StructLayout(LayoutKind.Sequential)]
        private struct XINPUT_GAMEPAD
        {
            public ushort wButtons;
            public byte bLeftTrigger;
            public byte bRightTrigger;
            public short sThumbLX;
            public short sThumbLY;
            public short sThumbRX;
            public short sThumbRY;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct XINPUT_STATE
        {
            public uint dwPacketNumber;
            public XINPUT_GAMEPAD Gamepad;
        }

        [DllImport("xinput1_4.dll", EntryPoint = "XInputGetState")]
        private static extern uint XInputGetState(uint dwUserIndex, out XINPUT_STATE pState);

        private static readonly XINPUT_GAMEPAD[] _lastXInput = new XINPUT_GAMEPAD[4];
        private static readonly bool[] _xInputInit = new bool[4];

        public static bool HasXInputActivity()
        {
            const int stickDeltaThreshold = 2500;
            const int triggerDeltaThreshold = 20;
            bool active = false;
            try
            {
                for (uint i = 0; i < 4; i++)
                {
                    XINPUT_STATE state;
                    if (XInputGetState(i, out state) == 0)
                    {
                        var cur = state.Gamepad;
                        if (_xInputInit[i])
                        {
                            var prev = _lastXInput[i];
                            bool changed =
                                cur.wButtons != prev.wButtons ||
                                Math.Abs(cur.bLeftTrigger - prev.bLeftTrigger) > triggerDeltaThreshold ||
                                Math.Abs(cur.bRightTrigger - prev.bRightTrigger) > triggerDeltaThreshold ||
                                Math.Abs((int)cur.sThumbLX - (int)prev.sThumbLX) > stickDeltaThreshold ||
                                Math.Abs((int)cur.sThumbLY - (int)prev.sThumbLY) > stickDeltaThreshold ||
                                Math.Abs((int)cur.sThumbRX - (int)prev.sThumbRX) > stickDeltaThreshold ||
                                Math.Abs((int)cur.sThumbRY - (int)prev.sThumbRY) > stickDeltaThreshold;

                            if (changed)
                            {
                                active = true;
                                _lastXInput[i] = cur;
                            }
                        }
                        else
                        {
                            _lastXInput[i] = cur;
                            _xInputInit[i] = true;
                        }
                    }
                    else
                    {
                        _xInputInit[i] = false;
                    }
                }
            }
            catch { }
            return active;
        }

        // --- DirectInput / HID Controllers (PlayStation DualSense/DS4, Switch Pro, Wheels, Flight Sticks) ---
        [StructLayout(LayoutKind.Sequential)]
        private struct JOYINFOEX
        {
            public uint dwSize;
            public uint dwFlags;
            public uint dwXpos;
            public uint dwYpos;
            public uint dwZpos;
            public uint dwRpos;
            public uint dwUpos;
            public uint dwVpos;
            public uint dwButtons;
            public uint dwButtonNumber;
            public uint dwPOV;
            public uint dwReserved1;
            public uint dwReserved2;
        }

        [DllImport("winmm.dll")]
        private static extern uint joyGetNumDevs();

        [DllImport("winmm.dll")]
        private static extern uint joyGetPosEx(uint uJoyID, ref JOYINFOEX pji);

        private const uint JOY_RETURNALL = 0xFF;
        private static readonly JOYINFOEX[] _lastJoy = new JOYINFOEX[16];
        private static readonly bool[] _joyInit = new bool[16];

        public static bool HasDirectInputActivity()
        {
            const long axisDeltaThreshold = 2048;
            bool active = false;
            try
            {
                uint maxDevs = Math.Min(joyGetNumDevs(), 16u);
                uint structSize = (uint)Marshal.SizeOf(typeof(JOYINFOEX));
                for (uint i = 0; i < maxDevs; i++)
                {
                    var cur = new JOYINFOEX { dwSize = structSize, dwFlags = JOY_RETURNALL };
                    if (joyGetPosEx(i, ref cur) == 0)
                    {
                        if (_joyInit[i])
                        {
                            var prev = _lastJoy[i];
                            bool changed =
                                cur.dwButtons != prev.dwButtons ||
                                cur.dwPOV != prev.dwPOV ||
                                Math.Abs((long)cur.dwXpos - (long)prev.dwXpos) > axisDeltaThreshold ||
                                Math.Abs((long)cur.dwYpos - (long)prev.dwYpos) > axisDeltaThreshold ||
                                Math.Abs((long)cur.dwZpos - (long)prev.dwZpos) > axisDeltaThreshold ||
                                Math.Abs((long)cur.dwRpos - (long)prev.dwRpos) > axisDeltaThreshold ||
                                Math.Abs((long)cur.dwUpos - (long)prev.dwUpos) > axisDeltaThreshold ||
                                Math.Abs((long)cur.dwVpos - (long)prev.dwVpos) > axisDeltaThreshold;

                            if (changed)
                            {
                                active = true;
                                _lastJoy[i] = cur;
                            }
                        }
                        else
                        {
                            _lastJoy[i] = cur;
                            _joyInit[i] = true;
                        }
                    }
                    else
                    {
                        _joyInit[i] = false;
                    }
                }
            }
            catch { }
            return active;
        }

        public static bool HasAnyControllerActivity(bool checkXInput, bool checkDirectInput)
        {
            bool a = checkXInput && HasXInputActivity();
            bool b = checkDirectInput && HasDirectInputActivity();
            return a || b;
        }

        // --- Notification / Fullscreen / Power State ---
        [DllImport("shell32.dll")]
        private static extern int SHQueryUserNotificationState(out int pquns);

        public static int GetUserNotificationState()
        {
            int quns = 0;
            try
            {
                if (SHQueryUserNotificationState(out quns) == 0)
                    return quns;
            }
            catch { }
            return 0;
        }

        [DllImport("powrprof.dll", SetLastError = true)]
        private static extern uint CallNtPowerInformation(
            int InformationLevel, IntPtr InputBuffer, uint InputBufferLength,
            out uint OutputBuffer, uint OutputBufferLength);

        public static uint GetSystemExecutionState()
        {
            uint state = 0;
            try
            {
                if (CallNtPowerInformation(16, IntPtr.Zero, 0, out state, 4) == 0)
                    return state;
            }
            catch { }
            return 0;
        }

        // --- Taskbar Auto-Hide ---
        [StructLayout(LayoutKind.Sequential)]
        private struct RECT
        {
            public int Left, Top, Right, Bottom;
        }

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
        private const string StuckRectsSubKey = @"Software\Microsoft\Windows\CurrentVersion\Explorer\StuckRects3";

        public static bool GetTaskbarAutoHide()
        {
            try
            {
                using (var key = Registry.CurrentUser.OpenSubKey(StuckRectsSubKey, false))
                {
                    if (key != null)
                    {
                        var data = key.GetValue("Settings") as byte[];
                        if (data != null && data.Length > 8)
                            return (data[8] & 0x01) != 0;
                    }
                }
            }
            catch { }

            try
            {
                IntPtr hWnd = FindWindow("Shell_TrayWnd", null);
                if (hWnd != IntPtr.Zero)
                {
                    var abd = new APPBARDATA { cbSize = Marshal.SizeOf(typeof(APPBARDATA)), hWnd = hWnd };
                    return (SHAppBarMessage(ABM_GETSTATE, ref abd).ToInt32() & ABS_AUTOHIDE) != 0;
                }
            }
            catch { }
            return false;
        }

        public static void SetTaskbarAutoHide(bool enable)
        {
            try
            {
                IntPtr hWnd = FindWindow("Shell_TrayWnd", null);
                if (hWnd != IntPtr.Zero)
                {
                    var abd = new APPBARDATA
                    {
                        cbSize = Marshal.SizeOf(typeof(APPBARDATA)),
                        hWnd = hWnd,
                        lParam = (IntPtr)(enable ? ABS_AUTOHIDE : 0)
                    };
                    SHAppBarMessage(ABM_SETSTATE, ref abd);
                }
            }
            catch { }

            try
            {
                using (var key = Registry.CurrentUser.OpenSubKey(StuckRectsSubKey, true))
                {
                    if (key != null)
                    {
                        var data = key.GetValue("Settings") as byte[];
                        if (data != null && data.Length > 8)
                        {
                            byte desired = enable ? (byte)(data[8] | 0x01) : (byte)(data[8] & 0xFE);
                            if (data[8] != desired)
                            {
                                data[8] = desired;
                                key.SetValue("Settings", data, RegistryValueKind.Binary);
                            }
                        }
                    }
                }
            }
            catch { }
        }

        // --- Core Audio (WASAPI) ---
        [ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")]
        private class MMDeviceEnumerator { }

        [Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        private interface IMMDeviceEnumerator
        {
            [PreserveSig] int EnumAudioEndpoints(int dataFlow, uint dwStateMask, out IMMDeviceCollection ppDevices);
            [PreserveSig] int GetDefaultAudioEndpoint(int dataFlow, int role, out IMMDevice ppDevice);
        }

        [Guid("0BD7A1BE-7A1A-44DB-8397-CC5392387B5E"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        private interface IMMDeviceCollection
        {
            [PreserveSig] int GetCount(out uint pcDevices);
            [PreserveSig] int Item(uint nDevice, out IMMDevice ppDevice);
        }

        [Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        private interface IMMDevice
        {
            [PreserveSig] int Activate(ref Guid iid, int dwClsCtx, IntPtr pActivationParams, [MarshalAs(UnmanagedType.IUnknown)] out object ppInterface);
        }

        [Guid("77AA99A0-1BD6-484F-8BC7-2C654C9A9B6F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        private interface IAudioSessionManager2
        {
            [PreserveSig] int GetAudioSessionControl(IntPtr AudioSessionGuid, uint StreamFlags, out IntPtr SessionControl);
            [PreserveSig] int GetSimpleAudioVolume(IntPtr AudioSessionGuid, uint StreamFlags, out IntPtr AudioVolume);
            [PreserveSig] int GetSessionEnumerator(out IAudioSessionEnumerator SessionEnum);
        }

        [Guid("E2F5BB11-0570-40CA-ACDD-3AA01277DEE8"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        private interface IAudioSessionEnumerator
        {
            [PreserveSig] int GetCount(out int SessionCount);
            [PreserveSig] int GetSession(int SessionCount, out IAudioSessionControl Session);
        }

        [Guid("F4B1A599-7266-4319-A8CA-E70ACB11E8CD"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        private interface IAudioSessionControl
        {
            [PreserveSig] int GetState(out int pRetVal);
        }

        [Guid("bfb7ff88-7239-4fc9-8fa2-07c950be9c6d"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        private interface IAudioSessionControl2
        {
            [PreserveSig] int GetState(out int pRetVal);
            [PreserveSig] int GetDisplayName([MarshalAs(UnmanagedType.LPWStr)] out string pRetVal);
            [PreserveSig] int SetDisplayName([MarshalAs(UnmanagedType.LPWStr)] string Value, ref Guid EventContext);
            [PreserveSig] int GetIconPath([MarshalAs(UnmanagedType.LPWStr)] out string pRetVal);
            [PreserveSig] int SetIconPath([MarshalAs(UnmanagedType.LPWStr)] string Value, ref Guid EventContext);
            [PreserveSig] int GetGroupingParam(out Guid pRetVal);
            [PreserveSig] int SetGroupingParam(ref Guid Override, ref Guid EventContext);
            [PreserveSig] int RegisterAudioSessionNotification(IntPtr NewNotifications);
            [PreserveSig] int UnregisterAudioSessionNotification(IntPtr NewNotifications);
            [PreserveSig] int GetSessionIdentifier([MarshalAs(UnmanagedType.LPWStr)] out string pRetVal);
            [PreserveSig] int GetSessionInstanceIdentifier([MarshalAs(UnmanagedType.LPWStr)] out string pRetVal);
            [PreserveSig] int GetProcessId(out uint pRetVal);
            [PreserveSig] int IsSystemSoundsSession();
            [PreserveSig] int SetDuckingPreference(bool optOut);
        }

        [Guid("C02216F6-8C67-4B5B-9D00-D008E73E0064"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        private interface IAudioMeterInformation
        {
            [PreserveSig] int GetPeakValue(out float pfPeak);
        }

        private static void SafeRelease(object comObj)
        {
            if (comObj != null && Marshal.IsComObject(comObj))
            {
                try { Marshal.ReleaseComObject(comObj); } catch { }
            }
        }

        public static string GetProcessNameSafe(uint pid)
        {
            if (pid == 0) return "System";
            try
            {
                using (var p = Process.GetProcessById((int)pid))
                    return p.ProcessName;
            }
            catch
            {
                return "pid:" + pid;
            }
        }

        public static List<ActiveAudioSessionInfo> GetActiveAudioSessions()
        {
            var results = new List<ActiveAudioSessionInfo>();
            IMMDeviceEnumerator enumerator = null;
            IMMDeviceCollection devices = null;
            try
            {
                enumerator = (IMMDeviceEnumerator)(new MMDeviceEnumerator());
                if (enumerator.EnumAudioEndpoints(0, 1, out devices) != 0 || devices == null)
                    return results;

                uint deviceCount;
                if (devices.GetCount(out deviceCount) != 0)
                    return results;

                Guid iidMgr = typeof(IAudioSessionManager2).GUID;
                for (uint d = 0; d < deviceCount; d++)
                {
                    IMMDevice device = null;
                    object mgrObj = null;
                    IAudioSessionEnumerator sessionEnum = null;
                    try
                    {
                        if (devices.Item(d, out device) != 0 || device == null) continue;
                        if (device.Activate(ref iidMgr, 23, IntPtr.Zero, out mgrObj) != 0 || mgrObj == null) continue;
                        var mgr = (IAudioSessionManager2)mgrObj;
                        if (mgr.GetSessionEnumerator(out sessionEnum) != 0 || sessionEnum == null) continue;

                        int count;
                        if (sessionEnum.GetCount(out count) != 0) continue;

                        for (int s = 0; s < count; s++)
                        {
                            IAudioSessionControl ctrl = null;
                            try
                            {
                                if (sessionEnum.GetSession(s, out ctrl) != 0 || ctrl == null) continue;
                                int state;
                                if (ctrl.GetState(out state) != 0 || state != 1) continue;

                                var ctrl2 = ctrl as IAudioSessionControl2;
                                uint pid = 0;
                                bool isSys = false;
                                if (ctrl2 != null)
                                {
                                    ctrl2.GetProcessId(out pid);
                                    isSys = (ctrl2.IsSystemSoundsSession() == 0);
                                }

                                float peak = 0.0f;
                                var meter = ctrl as IAudioMeterInformation;
                                if (meter != null) meter.GetPeakValue(out peak);

                                results.Add(new ActiveAudioSessionInfo
                                {
                                    ProcessId = pid,
                                    ProcessName = GetProcessNameSafe(pid),
                                    PeakLevel = peak,
                                    IsSystemSounds = isSys
                                });
                            }
                            finally { SafeRelease(ctrl); }
                        }
                    }
                    finally
                    {
                        SafeRelease(sessionEnum);
                        SafeRelease(mgrObj);
                        SafeRelease(device);
                    }
                }
            }
            catch { }
            finally
            {
                SafeRelease(devices);
                SafeRelease(enumerator);
            }
            return results;
        }

        // --- Window Enumeration, Fullscreen, DWM Dark Chrome, and Minimization ---
        private delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

        [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Auto)]
        private struct MONITORINFO
        {
            public int cbSize;
            public RECT rcMonitor;
            public RECT rcWork;
            public uint dwFlags;
        }

        [DllImport("user32.dll")]
        private static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);
        [DllImport("user32.dll")]
        private static extern IntPtr GetForegroundWindow();
        [DllImport("user32.dll")]
        private static extern bool IsWindowVisible(IntPtr hWnd);
        [DllImport("user32.dll")]
        private static extern bool IsIconic(IntPtr hWnd);
        [DllImport("user32.dll")]
        private static extern IntPtr GetWindow(IntPtr hWnd, uint uCmd);
        [DllImport("user32.dll", SetLastError = true)]
        private static extern int GetWindowLong(IntPtr hWnd, int nIndex);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern int GetWindowText(IntPtr hWnd, StringBuilder lpString, int nMaxCount);
        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern int GetClassName(IntPtr hWnd, StringBuilder lpClassName, int nMaxCount);
        [DllImport("user32.dll")]
        private static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);
        [DllImport("user32.dll")]
        private static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);
        [DllImport("user32.dll")]
        private static extern IntPtr MonitorFromWindow(IntPtr hwnd, uint dwFlags);
        [DllImport("user32.dll", CharSet = CharSet.Auto)]
        private static extern bool GetMonitorInfo(IntPtr hMonitor, ref MONITORINFO lpmi);
        [DllImport("user32.dll")]
        private static extern bool ShowWindowAsync(IntPtr hWnd, int nCmdShow);
        [DllImport("dwmapi.dll")]
        private static extern int DwmGetWindowAttribute(IntPtr hwnd, int dwAttribute, out int pvAttribute, int cbAttribute);
        [DllImport("dwmapi.dll")]
        private static extern int DwmSetWindowAttribute(IntPtr hwnd, int dwAttribute, ref int pvAttribute, int cbAttribute);
        [DllImport("uxtheme.dll", CharSet = CharSet.Unicode)]
        private static extern int SetWindowTheme(IntPtr hWnd, string pszSubAppName, string pszSubIdList);

        public static void ApplyDarkTitleBar(IntPtr hWnd)
        {
            if (hWnd == IntPtr.Zero) return;
            try
            {
                int useDark = 1;
                // 20 = DWMWA_USE_IMMERSIVE_DARK_MODE (Win10 20H1+ / Win11), 19 = older Win10
                if (DwmSetWindowAttribute(hWnd, 20, ref useDark, sizeof(int)) != 0)
                    DwmSetWindowAttribute(hWnd, 19, ref useDark, sizeof(int));

                // Windows 11 22H2+ pure-black OLED title bar & subtle border (safe no-op on Win10)
                int pureBlackCaption = 0x00000000; // COLORREF 0x00BBGGRR
                DwmSetWindowAttribute(hWnd, 35, ref pureBlackCaption, sizeof(int));
                int darkBorder = 0x003A2B22; // #222B3A in 0x00BBGGRR
                DwmSetWindowAttribute(hWnd, 34, ref darkBorder, sizeof(int));
            }
            catch { }
        }

        public static void ApplyDarkScrollbarTheme(IntPtr hWnd)
        {
            if (hWnd == IntPtr.Zero) return;
            try { SetWindowTheme(hWnd, "DarkMode_Explorer", null); }
            catch { }
        }

        private const int GWL_STYLE = -16;
        private const int GWL_EXSTYLE = -20;
        private const int WS_MINIMIZEBOX = 0x00020000;
        private const int WS_EX_TOOLWINDOW = 0x00000080;
        private const int WS_EX_NOACTIVATE = 0x08000000;
        private const uint GW_OWNER = 4;
        private const uint MONITOR_DEFAULTTONEAREST = 2;
        private const int DWMWA_CLOAKED = 14;
        private const int SW_MINIMIZE = 6;

        private static readonly HashSet<string> ShellClasses = new HashSet<string>(StringComparer.OrdinalIgnoreCase)
        {
            "Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd",
            "NotifyIconOverflowWindow", "TopLevelWindowForOverflowXamlIsland",
            "Windows.UI.Core.CoreWindow", "Xaml_WindowedPopupClass",
            "Shell_InputSwitchTopLevelWindow", "EdgeUiInputTopWndClass", "DV2ControlHost"
        };

        private static bool IsWindowCloaked(IntPtr hWnd)
        {
            int cloaked = 0;
            try
            {
                if (DwmGetWindowAttribute(hWnd, DWMWA_CLOAKED, out cloaked, sizeof(int)) == 0)
                    return cloaked != 0;
            }
            catch { }
            return false;
        }

        private static string GetWindowClassSafe(IntPtr hWnd)
        {
            var sb = new StringBuilder(256);
            GetClassName(hWnd, sb, sb.Capacity);
            return sb.ToString();
        }

        private static string GetWindowTitleSafe(IntPtr hWnd)
        {
            var sb = new StringBuilder(512);
            GetWindowText(hWnd, sb, sb.Capacity);
            return sb.ToString();
        }

        public static ForegroundInfo GetForegroundWindowInfo()
        {
            IntPtr hWnd = GetForegroundWindow();
            if (hWnd == IntPtr.Zero) return null;

            uint pid;
            GetWindowThreadProcessId(hWnd, out pid);
            string cls = GetWindowClassSafe(hWnd);
            string title = GetWindowTitleSafe(hWnd);

            bool isFullscreen = false;
            if (!ShellClasses.Contains(cls) && !IsIconic(hWnd) && IsWindowVisible(hWnd))
            {
                RECT rect;
                if (GetWindowRect(hWnd, out rect))
                {
                    IntPtr monitor = MonitorFromWindow(hWnd, MONITOR_DEFAULTTONEAREST);
                    if (monitor != IntPtr.Zero)
                    {
                        var mi = new MONITORINFO { cbSize = Marshal.SizeOf(typeof(MONITORINFO)) };
                        if (GetMonitorInfo(monitor, ref mi))
                        {
                            const int tol = 2;
                            if (rect.Left <= mi.rcMonitor.Left + tol &&
                                rect.Top <= mi.rcMonitor.Top + tol &&
                                rect.Right >= mi.rcMonitor.Right - tol &&
                                rect.Bottom >= mi.rcMonitor.Bottom - tol)
                            {
                                isFullscreen = true;
                            }
                        }
                    }
                }
            }

            return new ForegroundInfo
            {
                Handle = hWnd,
                ProcessId = pid,
                ProcessName = GetProcessNameSafe(pid),
                ClassName = cls,
                Title = title,
                IsFullscreen = isFullscreen
            };
        }

        public static List<WindowItemInfo> GetVisibleAppWindows()
        {
            var list = new List<WindowItemInfo>();
            try
            {
                EnumWindows(delegate(IntPtr hWnd, IntPtr lParam)
                {
                    if (!IsWindowVisible(hWnd) || IsIconic(hWnd)) return true;
                    if (GetWindow(hWnd, GW_OWNER) != IntPtr.Zero) return true;

                    int exStyle = GetWindowLong(hWnd, GWL_EXSTYLE);
                    if ((exStyle & WS_EX_TOOLWINDOW) != 0 || (exStyle & WS_EX_NOACTIVATE) != 0) return true;
                    if (IsWindowCloaked(hWnd)) return true;

                    string cls = GetWindowClassSafe(hWnd);
                    if (ShellClasses.Contains(cls)) return true;

                    string title = GetWindowTitleSafe(hWnd);
                    if (string.IsNullOrWhiteSpace(title)) return true;

                    RECT rect;
                    if (!GetWindowRect(hWnd, out rect) || (rect.Right - rect.Left) <= 1 || (rect.Bottom - rect.Top) <= 1)
                        return true;

                    uint pid;
                    GetWindowThreadProcessId(hWnd, out pid);
                    int style = GetWindowLong(hWnd, GWL_STYLE);

                    list.Add(new WindowItemInfo
                    {
                        Handle = hWnd,
                        ProcessId = pid,
                        ProcessName = GetProcessNameSafe(pid),
                        ClassName = cls,
                        Title = title,
                        HasMinimizeBox = (style & WS_MINIMIZEBOX) != 0
                    });
                    return true;
                }, IntPtr.Zero);
            }
            catch { }
            return list;
        }

        public static string FindVisibleWindowTitleMatching(List<string> patterns)
        {
            if (patterns == null || patterns.Count == 0) return null;
            string matched = null;
            EnumWindows(delegate(IntPtr hWnd, IntPtr lParam)
            {
                if (!IsWindowVisible(hWnd) || IsIconic(hWnd)) return true;
                if (IsWindowCloaked(hWnd)) return true;
                string title = GetWindowTitleSafe(hWnd);
                if (string.IsNullOrWhiteSpace(title)) return true;

                for (int i = 0; i < patterns.Count; i++)
                {
                    string pat = patterns[i];
                    if (!string.IsNullOrEmpty(pat) &&
                        title.IndexOf(pat, StringComparison.OrdinalIgnoreCase) >= 0)
                    {
                        matched = title;
                        return false;
                    }
                }
                return true;
            }, IntPtr.Zero);
            return matched;
        }

        public static bool MinimizeWindow(IntPtr hWnd)
        {
            return ShowWindowAsync(hWnd, SW_MINIMIZE);
        }

        public static bool TryShellMinimizeAll()
        {
            object shell = null;
            try
            {
                Type shellType = Type.GetTypeFromProgID("Shell.Application");
                if (shellType == null) return false;
                shell = Activator.CreateInstance(shellType);
                shellType.InvokeMember("MinimizeAll", BindingFlags.InvokeMethod, null, shell, null);
                return true;
            }
            catch
            {
                return false;
            }
            finally
            {
                SafeRelease(shell);
            }
        }
    }

    // =========================================================================
    // Core Monitoring & Minimization Engine
    // =========================================================================
    public class MonitorEngine
    {
        private readonly string _appDir;
        private readonly string _configPath;
        private readonly string _logPath;
        private DateTime _configLastWrite = DateTime.MinValue;
        public AppConfig Config { get; private set; }

        public DateTime LastMediaOrGamepadTime = DateTime.MinValue;
        public DateTime LastMinimizeTime = DateTime.MinValue;
        public bool HasMinimizedCurrentIdle = false;
        public bool IsManualPaused = false;
        public DateTime PausedUntil = DateTime.MinValue;

        public MonitorEngine(string appDir, string configPath)
        {
            _appDir = appDir;
            _configPath = configPath;
            _logPath = Path.Combine(appDir, "oled_protect.log");
            Config = AppConfig.CreateDefault();
            LoadConfigIfChanged();
        }

        public string AppDir { get { return _appDir; } }
        public string ConfigPath { get { return _configPath; } }
        public string LogPath { get { return _logPath; } }

        public bool LoadConfigIfChanged()
        {
            if (!File.Exists(_configPath))
                return false;

            DateTime mtime = File.GetLastWriteTimeUtc(_configPath);
            if (mtime == _configLastWrite)
                return false;

            try
            {
                string json = File.ReadAllText(_configPath, Encoding.UTF8);
                var ser = new JavaScriptSerializer();
                var parsed = ser.Deserialize<AppConfig>(json);
                if (parsed != null)
                {
                    parsed.Normalize();
                    Config = parsed;
                    _configLastWrite = mtime;
                    return true;
                }
            }
            catch (Exception ex)
            {
                Log("WARN", "Failed to parse config.json: " + ex.Message);
            }
            return false;
        }

        public bool SaveConfig(AppConfig updated)
        {
            try
            {
                updated.Normalize();
                var ser = new JavaScriptSerializer();
                string raw = ser.Serialize(updated);
                string pretty = PrettyPrintJson(raw);
                File.WriteAllText(_configPath, pretty + Environment.NewLine, Encoding.UTF8);
                Config = updated;
                _configLastWrite = File.GetLastWriteTimeUtc(_configPath);
                Log("INFO", "Saved updated config.json from Settings UI.");
                return true;
            }
            catch (Exception ex)
            {
                Log("ERROR", "Failed to save config.json: " + ex.Message);
                return false;
            }
        }

        private static string PrettyPrintJson(string json)
        {
            var sb = new StringBuilder();
            int indent = 0;
            bool inString = false;
            bool escaped = false;

            for (int i = 0; i < json.Length; i++)
            {
                char ch = json[i];
                if (escaped)
                {
                    sb.Append(ch);
                    escaped = false;
                    continue;
                }
                if (ch == '\\' && inString)
                {
                    sb.Append(ch);
                    escaped = true;
                    continue;
                }
                if (ch == '"')
                {
                    inString = !inString;
                    sb.Append(ch);
                    continue;
                }
                if (inString)
                {
                    sb.Append(ch);
                    continue;
                }

                if (ch == '{' || ch == '[')
                {
                    sb.Append(ch);
                    if (i + 1 < json.Length && (json[i + 1] == '}' || json[i + 1] == ']'))
                        continue;
                    indent++;
                    sb.AppendLine();
                    sb.Append(' ', indent * 2);
                }
                else if (ch == '}' || ch == ']')
                {
                    if (i > 0 && (json[i - 1] == '{' || json[i - 1] == '['))
                    {
                        sb.Append(ch);
                        continue;
                    }
                    indent = Math.Max(0, indent - 1);
                    sb.AppendLine();
                    sb.Append(' ', indent * 2);
                    sb.Append(ch);
                }
                else if (ch == ',')
                {
                    sb.Append(ch);
                    sb.AppendLine();
                    sb.Append(' ', indent * 2);
                }
                else if (ch == ':')
                {
                    sb.Append(": ");
                }
                else if (!char.IsWhiteSpace(ch))
                {
                    sb.Append(ch);
                }
            }
            return sb.ToString();
        }

        public void Log(string level, string message)
        {
            if (Config != null && !Config.logEnabled) return;
            try
            {
                long maxBytes = (Config != null ? Config.maxLogSizeKB : 512) * 1024L;
                if (File.Exists(_logPath))
                {
                    var fi = new FileInfo(_logPath);
                    if (fi.Length > maxBytes)
                    {
                        string oldPath = _logPath + ".old";
                        if (File.Exists(oldPath)) File.Delete(oldPath);
                        File.Move(_logPath, oldPath);
                    }
                }
                string line = string.Format("[{0:yyyy-MM-dd HH:mm:ss}] [{1}] {2}{3}",
                    DateTime.Now, level, message, Environment.NewLine);
                File.AppendAllText(_logPath, line, Encoding.UTF8);
            }
            catch { }
        }

        public static bool NameInList(string name, List<string> list)
        {
            if (string.IsNullOrWhiteSpace(name) || list == null) return false;
            string cleanName = name.EndsWith(".exe", StringComparison.OrdinalIgnoreCase)
                ? name.Substring(0, name.Length - 4) : name;

            for (int i = 0; i < list.Count; i++)
            {
                string item = list[i];
                if (string.IsNullOrWhiteSpace(item)) continue;
                string cleanItem = item.EndsWith(".exe", StringComparison.OrdinalIgnoreCase)
                    ? item.Substring(0, item.Length - 4) : item;
                if (string.Equals(cleanName, cleanItem, StringComparison.OrdinalIgnoreCase))
                    return true;
            }
            return false;
        }

        private static bool TitleMatchesAny(string title, List<string> patterns)
        {
            if (string.IsNullOrWhiteSpace(title) || patterns == null) return false;
            for (int i = 0; i < patterns.Count; i++)
            {
                string p = patterns[i];
                if (!string.IsNullOrWhiteSpace(p) &&
                    title.IndexOf(p, StringComparison.OrdinalIgnoreCase) >= 0)
                    return true;
            }
            return false;
        }

        private static HashSet<string> GetRunningProcessNames()
        {
            var set = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            try
            {
                foreach (var p in Process.GetProcesses())
                {
                    try { set.Add(p.ProcessName); }
                    catch { }
                    finally { p.Dispose(); }
                }
            }
            catch { }
            return set;
        }

        private static List<string> GetActiveConsentStoreApps(string capability, List<string> ignoreList, ref HashSet<string> runningCache)
        {
            var active = new List<string>();
            string subKeyPath = @"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\" + capability;
            try
            {
                using (var baseKey = Registry.CurrentUser.OpenSubKey(subKeyPath, false))
                {
                    if (baseKey == null) return active;
                    foreach (string name in baseKey.GetSubKeyNames())
                    {
                        if (string.Equals(name, "NonPackaged", StringComparison.OrdinalIgnoreCase))
                        {
                            using (var npKey = baseKey.OpenSubKey(name, false))
                            {
                                if (npKey == null) continue;
                                foreach (string npName in npKey.GetSubKeyNames())
                                {
                                    using (var appKey = npKey.OpenSubKey(npName, false))
                                    {
                                        if (appKey == null) continue;
                                        if (!IsConsentKeyActive(appKey)) continue;

                                        string[] parts = npName.Split('#');
                                        string exe = parts[parts.Length - 1];
                                        if (exe.EndsWith(".exe", StringComparison.OrdinalIgnoreCase))
                                            exe = exe.Substring(0, exe.Length - 4);

                                        if (NameInList(exe, ignoreList)) continue;
                                        if (runningCache == null) runningCache = GetRunningProcessNames();
                                        if (runningCache.Contains(exe))
                                            active.Add(exe);
                                    }
                                }
                            }
                        }
                        else
                        {
                            using (var appKey = baseKey.OpenSubKey(name, false))
                            {
                                if (appKey == null) continue;
                                if (!IsConsentKeyActive(appKey)) continue;

                                bool ignored = false;
                                if (ignoreList != null)
                                {
                                    for (int i = 0; i < ignoreList.Count; i++)
                                    {
                                        string ign = ignoreList[i];
                                        if (!string.IsNullOrWhiteSpace(ign) &&
                                            name.IndexOf(ign, StringComparison.OrdinalIgnoreCase) >= 0)
                                        {
                                            ignored = true;
                                            break;
                                        }
                                    }
                                }
                                if (!ignored) active.Add(name);
                            }
                        }
                    }
                }
            }
            catch { }
            return active;
        }

        private static bool IsConsentKeyActive(RegistryKey key)
        {
            object startObj = key.GetValue("LastUsedTimeStart");
            object stopObj = key.GetValue("LastUsedTimeStop");
            if (startObj == null || stopObj == null) return false;
            try
            {
                long start = Convert.ToInt64(startObj);
                long stop = Convert.ToInt64(stopObj);
                return start > 0 && stop == 0;
            }
            catch
            {
                return false;
            }
        }

        public ActivityReport EvaluateActivity()
        {
            return EvaluateActivity(Config);
        }

        public ActivityReport EvaluateActivity(AppConfig cfg)
        {
            var report = new ActivityReport();
            report.VisibleWindows = NativeApi.GetVisibleAppWindows();
            var neverBlock = cfg.neverBlockProcesses;
            HashSet<string> runningProcs = null;

            // 1. Audible playback from visible non-music, non-blocked apps
            if (cfg.checkAudioPlayback)
            {
                var sessions = NativeApi.GetActiveAudioSessions();
                foreach (var s in sessions)
                {
                    if (s.IsSystemSounds) continue;
                    if (s.PeakLevel < (float)cfg.audioPeakThreshold) continue;
                    if (NameInList(s.ProcessName, neverBlock)) continue;
                    if (NameInList(s.ProcessName, cfg.ignoreAudioFromProcesses)) continue;

                    var procWindows = report.VisibleWindows
                        .Where(w => string.Equals(w.ProcessName, s.ProcessName, StringComparison.OrdinalIgnoreCase))
                        .ToList();

                    if (cfg.requireVisibleWindowForAudio && procWindows.Count == 0)
                        continue;

                    if (NameInList(s.ProcessName, cfg.browserProcesses) && procWindows.Count > 0)
                    {
                        bool hasNonMusicWin = procWindows.Any(w => !TitleMatchesAny(w.Title, cfg.ignoreMusicBrowserTitlePatterns));
                        if (!hasNonMusicWin)
                            continue;
                    }

                    report.Reasons.Add(string.Format("Audio({0}:{1:F3})", s.ProcessName, s.PeakLevel));
                }
            }

            // 2. Fullscreen Direct3D (games) / optional Presentation Mode
            report.NotificationState = NativeApi.GetUserNotificationState();
            if (cfg.checkD3DFullscreen && report.NotificationState == 3)
                report.Reasons.Add("D3DFullscreen");
            if (cfg.checkPresentationMode && report.NotificationState == 4)
                report.Reasons.Add("PresentationMode");

            // 3. Active Webcam & Microphone (calls / meetings, never blocked by Discord or mic utilities)
            if (cfg.checkWebcamActive)
            {
                var cams = GetActiveConsentStoreApps("webcam", neverBlock, ref runningProcs);
                foreach (var c in cams) report.Reasons.Add("Webcam(" + c + ")");
            }
            if (cfg.checkMicrophoneActive)
            {
                var micIgnore = new List<string>(cfg.ignoreMicrophoneFromProcesses);
                micIgnore.AddRange(neverBlock);
                var mics = GetActiveConsentStoreApps("microphone", micIgnore, ref runningProcs);
                foreach (var m in mics) report.Reasons.Add("Mic(" + m + ")");
            }

            // 4. Screen Recording / Window Sharing
            if (cfg.checkScreenRecordingAndSharing)
            {
                if (cfg.captureRecordingProcesses != null && cfg.captureRecordingProcesses.Count > 0)
                {
                    if (runningProcs == null) runningProcs = GetRunningProcessNames();
                    foreach (var procName in cfg.captureRecordingProcesses)
                    {
                        if (string.IsNullOrWhiteSpace(procName)) continue;
                        string clean = procName.EndsWith(".exe", StringComparison.OrdinalIgnoreCase)
                            ? procName.Substring(0, procName.Length - 4) : procName;
                        if (NameInList(clean, neverBlock)) continue;
                        if (runningProcs.Contains(clean))
                            report.Reasons.Add("Recording(" + clean + ")");
                    }
                }

                string shareTitle = NativeApi.FindVisibleWindowTitleMatching(cfg.screenShareWindowTitlePatterns);
                if (!string.IsNullOrWhiteSpace(shareTitle))
                    report.Reasons.Add("ScreenShare");
            }

            // 5. Optional explicit foreground exemptions
            report.Foreground = NativeApi.GetForegroundWindowInfo();
            if (report.Foreground != null && !NameInList(report.Foreground.ProcessName, neverBlock))
            {
                if (NameInList(report.Foreground.ProcessName, cfg.exemptForegroundProcesses))
                {
                    report.Reasons.Add("ExemptFg(" + report.Foreground.ProcessName + ")");
                }
                else if (cfg.exemptFullscreenVideoPlayersWhenSilent &&
                         report.Foreground.IsFullscreen &&
                         NameInList(report.Foreground.ProcessName, cfg.videoPlayerProcesses))
                {
                    report.Reasons.Add("FullscreenVideo(" + report.Foreground.ProcessName + ")");
                }
            }

            // 6. Optional DisplayRequired check (off by default)
            report.ExecutionState = NativeApi.GetSystemExecutionState();
            if (cfg.checkDisplayRequired && ((report.ExecutionState & 0x2) != 0))
                report.Reasons.Add("DisplayRequired");

            report.IsExemptActive = report.Reasons.Count > 0;
            return report;
        }

        public int MinimizeAllApps()
        {
            var visible = NativeApi.GetVisibleAppWindows();
            var targets = visible.Where(w => !NameInList(w.ProcessName, Config.neverMinimizeProcesses)).ToList();
            if (targets.Count == 0) return 0;

            int count = 0;
            if (Config.neverMinimizeProcesses.Count == 0)
            {
                if (NativeApi.TryShellMinimizeAll())
                    count = targets.Count;

                Thread.Sleep(150);
                var remaining = NativeApi.GetVisibleAppWindows();
                foreach (var w in remaining)
                {
                    if (w.HasMinimizeBox)
                    {
                        NativeApi.MinimizeWindow(w.Handle);
                        if (count == 0) count++;
                    }
                }
            }
            else
            {
                foreach (var w in targets)
                {
                    if (w.HasMinimizeBox && NativeApi.MinimizeWindow(w.Handle))
                        count++;
                }
            }
            return count;
        }

        public string Tick()
        {
            if (LoadConfigIfChanged())
            {
                Log("INFO", string.Format("Reloaded config.json (idleTimeout={0}s, poll={1}s)",
                    Config.idleTimeoutSeconds, Config.pollIntervalSeconds));
            }

            DateTime now = DateTime.Now;

            if (IsManualPaused)
            {
                if (PausedUntil != DateTime.MinValue && now >= PausedUntil)
                {
                    IsManualPaused = false;
                    PausedUntil = DateTime.MinValue;
                    Log("INFO", "Pause timer expired; protection resumed.");
                }
                else
                {
                    int minsLeft = PausedUntil != DateTime.MinValue
                        ? (int)Math.Ceiling((PausedUntil - now).TotalMinutes) : 0;
                    return string.Format("Paused ({0}m left)", minsLeft);
                }
            }

            double inputIdle = NativeApi.GetInputIdleSeconds();

            if (NativeApi.HasAnyControllerActivity(Config.checkGamepadInput, Config.checkDirectInputControllers))
            {
                LastMediaOrGamepadTime = now;
            }

            if (inputIdle < Math.Max(3, Config.pollIntervalSeconds))
            {
                if (HasMinimizedCurrentIdle)
                {
                    HasMinimizedCurrentIdle = false;
                    Log("INFO", "User activity detected; reset idle state.");
                }
            }

            var activity = EvaluateActivity();
            if (activity.IsExemptActive)
            {
                LastMediaOrGamepadTime = now;
                HasMinimizedCurrentIdle = false;
                string summary = string.Join(", ", activity.Reasons.Take(2).ToArray());
                return "Exempt (" + summary + ")";
            }

            double mediaIdle = LastMediaOrGamepadTime == DateTime.MinValue
                ? double.MaxValue
                : (now - LastMediaOrGamepadTime).TotalSeconds;

            double effectiveIdle = Math.Min(inputIdle, mediaIdle);

            if (effectiveIdle >= Config.idleTimeoutSeconds)
            {
                double sinceMin = LastMinimizeTime == DateTime.MinValue
                    ? double.MaxValue
                    : (now - LastMinimizeTime).TotalSeconds;

                if (!HasMinimizedCurrentIdle || sinceMin >= Config.recheckMinimizeCooldownSeconds)
                {
                    int minimized = MinimizeAllApps();
                    if (minimized > 0)
                    {
                        LastMinimizeTime = now;
                        HasMinimizedCurrentIdle = true;
                        Log("INFO", string.Format("Idle for {0:F0}s -> minimized {1} window(s).", effectiveIdle, minimized));
                        return "Protected (apps minimized)";
                    }
                    HasMinimizedCurrentIdle = true;
                    return "Protected (desktop clear)";
                }
                return "Protected (apps minimized)";
            }

            return string.Format("Active (idle {0:F0}s / {1}s)", effectiveIdle, Config.idleTimeoutSeconds);
        }
    }

    // =========================================================================
    // OLED Theme Palette, Typography & Anti-Aliased Vector Icons
    // =========================================================================
    // Fuses Apple Music's desktop layout (floating rounded panes, top-left
    // pill search, segmented controls, "Now Protecting" capsule, vector icons)
    // with Discord & Spotify's pure-black OLED aesthetic (#000000 outer gutters,
    // moody top gradient glows, inset hover pills, and Discord unsaved bar).
    internal static class OledTheme
    {
        public static readonly Color PureBlack = Color.FromArgb(0, 0, 0);
        public static readonly Color SidebarBg = Color.FromArgb(13, 15, 20);
        public static readonly Color StageBg = Color.FromArgb(12, 14, 19);
        public static readonly Color Surface = Color.FromArgb(20, 24, 33);
        public static readonly Color SurfaceHover = Color.FromArgb(28, 34, 48);
        public static readonly Color SurfaceElevated = Color.FromArgb(27, 33, 46);
        public static readonly Color SegmentTrack = Color.FromArgb(16, 20, 28);
        public static readonly Color SegmentActive = Color.FromArgb(37, 46, 65);
        public static readonly Color Hover = Color.FromArgb(38, 47, 66);
        public static readonly Color Border = Color.FromArgb(34, 41, 56);
        public static readonly Color BorderSubtle = Color.FromArgb(27, 33, 47);
        public static readonly Color BorderHighlight = Color.FromArgb(48, 58, 79);
        public static readonly Color TopSpecular = Color.FromArgb(18, 255, 255, 255);

        // Lush Spotify-emerald meets StillGuard OLED-teal primary accent
        public static readonly Color Accent = Color.FromArgb(29, 216, 156);
        public static readonly Color AccentHover = Color.FromArgb(52, 232, 174);
        public static readonly Color AccentDark = Color.FromArgb(16, 168, 120);
        public static readonly Color AccentSoft = Color.FromArgb(16, 43, 37);
        public static readonly Color AccentGlow = Color.FromArgb(55, 29, 216, 156);

        // Subtle Discord Blurple secondary accent for metadata & info tags
        public static readonly Color Blurple = Color.FromArgb(114, 137, 218);
        public static readonly Color BlurpleSoft = Color.FromArgb(25, 29, 54);

        public static readonly Color TextPrimary = Color.FromArgb(241, 245, 249);
        public static readonly Color TextSecondary = Color.FromArgb(154, 167, 186);
        public static readonly Color TextMuted = Color.FromArgb(100, 116, 139);

        public static readonly Color Success = Color.FromArgb(34, 197, 94);
        public static readonly Color SuccessSoft = Color.FromArgb(17, 43, 29);
        public static readonly Color Warning = Color.FromArgb(245, 158, 11);
        public static readonly Color WarningSoft = Color.FromArgb(47, 35, 14);
        public static readonly Color Danger = Color.FromArgb(244, 63, 94);
        public static readonly Color DangerSoft = Color.FromArgb(51, 21, 30);

        // Moody Spotify / Apple Music per-page atmospheric top header glows
        public static readonly Color[] PageHeaderGlows = new Color[]
        {
            Color.FromArgb(13, 41, 35),  // Protection & Timer (OLED emerald-teal)
            Color.FromArgb(21, 25, 52),  // Smart Exemptions (Discord indigo)
            Color.FromArgb(14, 34, 46),  // App Rules (Deep cyan-slate)
            Color.FromArgb(34, 21, 48),  // Media & Browsers (Apple Music plum)
            Color.FromArgb(21, 28, 42),  // System & Logging (Graphite blue)
            Color.FromArgb(13, 39, 29),  // Live Diagnostics (Live pulse green)
            Color.FromArgb(22, 27, 48)   // Global Search Results
        };

        public static readonly string DisplayFontFamily = ResolveFont("Segoe UI Variable Display", "Segoe UI");
        public static readonly string TextFontFamily = ResolveFont("Segoe UI Variable Text", "Segoe UI");

        private static string ResolveFont(string preferred, string fallback)
        {
            try
            {
                var families = FontFamily.Families;
                for (int i = 0; i < families.Length; i++)
                {
                    if (string.Equals(families[i].Name, preferred, StringComparison.OrdinalIgnoreCase))
                        return preferred;
                }
            }
            catch { }
            return fallback;
        }

        public static GraphicsPath CreateRoundedRectPath(Rectangle rect, int radius)
        {
            var path = new GraphicsPath();
            if (rect.Width <= 0 || rect.Height <= 0)
            {
                path.AddRectangle(new Rectangle(rect.X, rect.Y, Math.Max(1, rect.Width), Math.Max(1, rect.Height)));
                return path;
            }
            if (radius <= 0)
            {
                path.AddRectangle(rect);
                return path;
            }
            int d = Math.Min(radius * 2, Math.Min(rect.Width, rect.Height));
            if (d <= 0)
            {
                path.AddRectangle(rect);
                return path;
            }
            path.AddArc(rect.X, rect.Y, d, d, 180, 90);
            path.AddArc(rect.Right - d, rect.Y, d, d, 270, 90);
            path.AddArc(rect.Right - d, rect.Bottom - d, d, d, 0, 90);
            path.AddArc(rect.X, rect.Bottom - d, d, d, 90, 90);
            path.CloseFigure();
            return path;
        }
    }

    internal enum OledIconKind
    {
        None = 0,
        Shield,
        Sparkles,
        AppsGrid,
        MediaPlay,
        Gear,
        Pulse,
        Search,
        Pause,
        Play,
        Minimize,
        Refresh,
        Reset,
        Check,
        ClearX
    }

    internal static class OledVectors
    {
        public static void DrawIcon(Graphics g, OledIconKind kind, Rectangle r, Color color, float strokeWidth)
        {
            if (kind == OledIconKind.None || r.Width <= 2 || r.Height <= 2) return;
            var oldSmooth = g.SmoothingMode;
            g.SmoothingMode = SmoothingMode.AntiAlias;

            float x = r.X;
            float y = r.Y;
            float w = r.Width;
            float h = r.Height;
            float cx = x + w * 0.5f;
            float cy = y + h * 0.5f;

            using (var pen = new Pen(color, strokeWidth))
            using (var brush = new SolidBrush(color))
            {
                pen.StartCap = LineCap.Round;
                pen.EndCap = LineCap.Round;
                pen.LineJoin = LineJoin.Round;

                switch (kind)
                {
                    case OledIconKind.Shield:
                        using (var p = new GraphicsPath())
                        {
                            p.AddLines(new PointF[]
                            {
                                new PointF(cx, y + h * 0.08f),
                                new PointF(x + w * 0.88f, y + h * 0.24f),
                                new PointF(x + w * 0.84f, y + h * 0.58f),
                                new PointF(cx, y + h * 0.92f),
                                new PointF(x + w * 0.16f, y + h * 0.58f),
                                new PointF(x + w * 0.12f, y + h * 0.24f)
                            });
                            p.CloseFigure();
                            g.DrawPath(pen, p);
                        }
                        g.DrawLines(pen, new PointF[]
                        {
                            new PointF(x + w * 0.34f, y + h * 0.50f),
                            new PointF(x + w * 0.46f, y + h * 0.62f),
                            new PointF(x + w * 0.68f, y + h * 0.38f)
                        });
                        break;

                    case OledIconKind.Sparkles:
                        using (var p = new GraphicsPath())
                        {
                            p.AddLines(new PointF[]
                            {
                                new PointF(cx, y + h * 0.10f),
                                new PointF(cx + w * 0.12f, cy - h * 0.12f),
                                new PointF(x + w * 0.90f, cy),
                                new PointF(cx + w * 0.12f, cy + h * 0.12f),
                                new PointF(cx, y + h * 0.90f),
                                new PointF(cx - w * 0.12f, cy + h * 0.12f),
                                new PointF(x + w * 0.10f, cy),
                                new PointF(cx - w * 0.12f, cy - h * 0.12f)
                            });
                            p.CloseFigure();
                            g.DrawPath(pen, p);
                        }
                        break;

                    case OledIconKind.AppsGrid:
                        float gap = w * 0.14f;
                        float cell = (w * 0.76f - gap) * 0.5f;
                        float ox = x + w * 0.12f;
                        float oy = y + h * 0.12f;
                        for (int gy = 0; gy < 2; gy++)
                        {
                            for (int gx = 0; gx < 2; gx++)
                            {
                                var rc = new Rectangle(
                                    (int)Math.Round(ox + gx * (cell + gap)),
                                    (int)Math.Round(oy + gy * (cell + gap)),
                                    Math.Max(3, (int)Math.Round(cell)),
                                    Math.Max(3, (int)Math.Round(cell)));
                                using (var cp = OledTheme.CreateRoundedRectPath(rc, 2))
                                    g.DrawPath(pen, cp);
                            }
                        }
                        break;

                    case OledIconKind.MediaPlay:
                        g.DrawEllipse(pen, x + w * 0.08f, y + h * 0.08f, w * 0.84f, h * 0.84f);
                        g.FillPolygon(brush, new PointF[]
                        {
                            new PointF(x + w * 0.42f, y + h * 0.32f),
                            new PointF(x + w * 0.72f, cy),
                            new PointF(x + w * 0.42f, y + h * 0.68f)
                        });
                        break;

                    case OledIconKind.Gear:
                        g.DrawEllipse(pen, x + w * 0.31f, y + h * 0.31f, w * 0.38f, h * 0.38f);
                        float rIn = w * 0.32f;
                        float rOut = w * 0.44f;
                        for (int a = 0; a < 8; a++)
                        {
                            double rad = a * Math.PI / 4.0;
                            float cos = (float)Math.Cos(rad);
                            float sin = (float)Math.Sin(rad);
                            g.DrawLine(pen, cx + cos * rIn, cy + sin * rIn, cx + cos * rOut, cy + sin * rOut);
                        }
                        break;

                    case OledIconKind.Pulse:
                        g.DrawLines(pen, new PointF[]
                        {
                            new PointF(x + w * 0.08f, cy),
                            new PointF(x + w * 0.28f, cy),
                            new PointF(x + w * 0.40f, y + h * 0.18f),
                            new PointF(x + w * 0.56f, y + h * 0.82f),
                            new PointF(x + w * 0.70f, cy),
                            new PointF(x + w * 0.92f, cy)
                        });
                        break;

                    case OledIconKind.Search:
                        float d = w * 0.58f;
                        g.DrawEllipse(pen, x + w * 0.10f, y + h * 0.10f, d, d);
                        g.DrawLine(pen, x + w * 0.59f, y + h * 0.59f, x + w * 0.88f, y + h * 0.88f);
                        break;

                    case OledIconKind.Pause:
                        float bw = Math.Max(2f, w * 0.20f);
                        g.FillRectangle(brush, x + w * 0.24f, y + h * 0.18f, bw, h * 0.64f);
                        g.FillRectangle(brush, x + w * 0.56f, y + h * 0.18f, bw, h * 0.64f);
                        break;

                    case OledIconKind.Play:
                        g.FillPolygon(brush, new PointF[]
                        {
                            new PointF(x + w * 0.26f, y + h * 0.18f),
                            new PointF(x + w * 0.82f, cy),
                            new PointF(x + w * 0.26f, y + h * 0.82f)
                        });
                        break;

                    case OledIconKind.Minimize:
                        g.DrawLine(pen, x + w * 0.18f, y + h * 0.74f, x + w * 0.82f, y + h * 0.74f);
                        g.DrawLine(pen, cx, y + h * 0.22f, cx, y + h * 0.56f);
                        g.DrawLines(pen, new PointF[]
                        {
                            new PointF(x + w * 0.34f, y + h * 0.42f),
                            new PointF(cx, y + h * 0.58f),
                            new PointF(x + w * 0.66f, y + h * 0.42f)
                        });
                        break;

                    case OledIconKind.Refresh:
                        g.DrawArc(pen, x + w * 0.14f, y + h * 0.14f, w * 0.72f, h * 0.72f, 35, 295);
                        g.DrawLines(pen, new PointF[]
                        {
                            new PointF(x + w * 0.68f, y + h * 0.16f),
                            new PointF(x + w * 0.86f, y + h * 0.22f),
                            new PointF(x + w * 0.78f, y + h * 0.40f)
                        });
                        break;

                    case OledIconKind.Reset:
                        g.DrawArc(pen, x + w * 0.14f, y + h * 0.14f, w * 0.72f, h * 0.72f, -155, 295);
                        g.DrawLines(pen, new PointF[]
                        {
                            new PointF(x + w * 0.14f, y + h * 0.18f),
                            new PointF(x + w * 0.16f, y + h * 0.40f),
                            new PointF(x + w * 0.36f, y + h * 0.34f)
                        });
                        break;

                    case OledIconKind.Check:
                        g.DrawLines(pen, new PointF[]
                        {
                            new PointF(x + w * 0.18f, y + h * 0.52f),
                            new PointF(x + w * 0.42f, y + h * 0.76f),
                            new PointF(x + w * 0.84f, y + h * 0.26f)
                        });
                        break;

                    case OledIconKind.ClearX:
                        g.DrawLine(pen, x + w * 0.24f, y + h * 0.24f, x + w * 0.76f, y + h * 0.76f);
                        g.DrawLine(pen, x + w * 0.76f, y + h * 0.24f, x + w * 0.24f, y + h * 0.76f);
                        break;
                }
            }

            g.SmoothingMode = oldSmooth;
        }
    }

    internal class DarkMenuColorTable : ProfessionalColorTable
    {
        public override Color MenuBorder { get { return OledTheme.Border; } }
        public override Color MenuItemBorder { get { return OledTheme.AccentDark; } }
        public override Color MenuItemSelected { get { return OledTheme.Hover; } }
        public override Color MenuItemSelectedGradientBegin { get { return OledTheme.Hover; } }
        public override Color MenuItemSelectedGradientEnd { get { return OledTheme.Hover; } }
        public override Color ToolStripDropDownBackground { get { return OledTheme.Surface; } }
        public override Color ImageMarginGradientBegin { get { return OledTheme.Surface; } }
        public override Color ImageMarginGradientMiddle { get { return OledTheme.Surface; } }
        public override Color ImageMarginGradientEnd { get { return OledTheme.Surface; } }
        public override Color SeparatorDark { get { return OledTheme.Border; } }
        public override Color SeparatorLight { get { return OledTheme.Surface; } }
        public override Color CheckBackground { get { return OledTheme.AccentDark; } }
        public override Color CheckSelectedBackground { get { return OledTheme.Accent; } }
    }

    internal class DarkMenuRenderer : ToolStripProfessionalRenderer
    {
        public DarkMenuRenderer() : base(new DarkMenuColorTable())
        {
            RoundedEdges = false;
        }

        protected override void OnRenderItemText(ToolStripItemTextRenderEventArgs e)
        {
            e.TextColor = e.Item.Enabled ? OledTheme.TextPrimary : OledTheme.TextMuted;
            base.OnRenderItemText(e);
        }

        protected override void OnRenderArrow(ToolStripArrowRenderEventArgs e)
        {
            e.ArrowColor = OledTheme.TextPrimary;
            base.OnRenderArrow(e);
        }
    }

    // =========================================================================
    // Dual Hover Help Manager (Instant Explainer Pill + Frosted Dark ToolTip)
    // =========================================================================
    internal sealed class HoverHelpManager : IDisposable
    {
        private sealed class HelpEntry
        {
            public string Title;
            public string Body;
        }

        private readonly ToolTip _toolTip;
        private readonly Dictionary<Control, HelpEntry> _entries = new Dictionary<Control, HelpEntry>();
        private readonly Action<string, string> _onHoverChanged;
        private readonly Func<int, int> _scale;
        private readonly Font _tipTitleFont;
        private readonly Font _tipBodyFont;

        public HoverHelpManager(Action<string, string> onHoverChanged, Func<int, int> scale)
        {
            _onHoverChanged = onHoverChanged;
            _scale = scale;
            _tipTitleFont = new Font(OledTheme.TextFontFamily, 9.2f, FontStyle.Bold);
            _tipBodyFont = new Font(OledTheme.TextFontFamily, 8.6f, FontStyle.Regular);

            _toolTip = new ToolTip
            {
                OwnerDraw = true,
                InitialDelay = 260,
                ReshowDelay = 100,
                AutoPopDelay = 20000,
                ShowAlways = true
            };
            _toolTip.Popup += OnToolTipPopup;
            _toolTip.Draw += OnToolTipDraw;
        }

        public void Register(Control root, string title, string explanation, bool recursive)
        {
            if (root == null) return;
            var entry = new HelpEntry { Title = title, Body = explanation };
            AttachSingle(root, entry);
            if (recursive)
                AttachChildren(root, entry);
        }

        public void NotifyInlineHover(string title, string explanation)
        {
            if (_onHoverChanged != null)
                _onHoverChanged(title, explanation);
        }

        private void AttachChildren(Control parent, HelpEntry entry)
        {
            foreach (Control child in parent.Controls)
            {
                AttachSingle(child, entry);
                if (child.HasChildren)
                    AttachChildren(child, entry);
            }
        }

        private void AttachSingle(Control ctrl, HelpEntry entry)
        {
            _entries[ctrl] = entry;
            _toolTip.SetToolTip(ctrl, entry.Body);
            ctrl.MouseEnter += delegate
            {
                if (_onHoverChanged != null)
                    _onHoverChanged(entry.Title, entry.Body);
            };
        }

        private void OnToolTipPopup(object sender, PopupEventArgs e)
        {
            HelpEntry entry;
            if (e.AssociatedControl == null || !_entries.TryGetValue(e.AssociatedControl, out entry))
                return;

            int maxTextW = _scale(330);
            Size titleSz = TextRenderer.MeasureText(
                entry.Title, _tipTitleFont, new Size(maxTextW - _scale(14), 4000),
                TextFormatFlags.WordBreak | TextFormatFlags.TextBoxControl);
            Size bodySz = TextRenderer.MeasureText(
                entry.Body, _tipBodyFont, new Size(maxTextW, 4000),
                TextFormatFlags.WordBreak | TextFormatFlags.TextBoxControl);

            int contentW = Math.Max(titleSz.Width + _scale(14), bodySz.Width);
            int w = Math.Max(_scale(200), Math.Min(maxTextW, contentW) + _scale(28));
            int h = titleSz.Height + bodySz.Height + _scale(26);
            e.ToolTipSize = new Size(w, h);
        }

        private void OnToolTipDraw(object sender, DrawToolTipEventArgs e)
        {
            HelpEntry entry = null;
            if (e.AssociatedControl != null)
                _entries.TryGetValue(e.AssociatedControl, out entry);

            string title = entry != null ? entry.Title : "StillGuard";
            string body = entry != null ? entry.Body : e.ToolTipText;

            Rectangle b = e.Bounds;
            var g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;

            using (var bg = new SolidBrush(Color.FromArgb(16, 20, 29)))
            using (var border = new Pen(OledTheme.BorderHighlight, 1f))
            using (var topBar = new SolidBrush(OledTheme.Accent))
            using (var dotBrush = new SolidBrush(OledTheme.Accent))
            {
                g.FillRectangle(bg, b);
                g.FillRectangle(topBar, b.X, b.Y, b.Width, _scale(2));
                g.DrawRectangle(border, b.X, b.Y, b.Width - 1, b.Height - 1);

                int padX = _scale(14);
                int padY = _scale(10);
                int textW = Math.Max(40, b.Width - padX * 2);

                int dotSz = _scale(6);
                g.FillEllipse(dotBrush, b.X + padX, b.Y + padY + _scale(5), dotSz, dotSz);

                Size titleSz = TextRenderer.MeasureText(
                    title, _tipTitleFont, new Size(textW - _scale(12), 4000),
                    TextFormatFlags.WordBreak | TextFormatFlags.TextBoxControl);

                var titleRect = new Rectangle(b.X + padX + _scale(12), b.Y + padY, textW - _scale(12), titleSz.Height + _scale(2));
                TextRenderer.DrawText(g, title, _tipTitleFont, titleRect,
                    OledTheme.TextPrimary, TextFormatFlags.WordBreak | TextFormatFlags.TextBoxControl);

                var bodyRect = new Rectangle(
                    b.X + padX,
                    titleRect.Bottom + _scale(5),
                    textW,
                    Math.Max(16, b.Height - (titleRect.Bottom - b.Y) - _scale(10)));
                TextRenderer.DrawText(g, body, _tipBodyFont, bodyRect,
                    OledTheme.TextSecondary, TextFormatFlags.WordBreak | TextFormatFlags.TextBoxControl);
            }
        }

        public void Dispose()
        {
            _toolTip.Dispose();
            _tipTitleFont.Dispose();
            _tipBodyFont.Dispose();
        }
    }

    // =========================================================================
    // Apple Music x Discord x Spotify Custom Anti-Aliased Controls
    // =========================================================================

    /// <summary>
    /// Anti-aliased rounded floating surface panel (Spotify floating panes &amp;
    /// Apple Music / Discord rounded cards) with optional moody top gradient glow.
    /// </summary>
    internal sealed class OledRoundedContainer : Panel
    {
        public int CornerRadius { get; set; }
        public Color OuterBackColor { get; set; }
        public Color FillColor { get; set; }
        public Color BorderColor { get; set; }
        public bool ShowTopSpecular { get; set; }
        public bool UseHeaderGlow { get; set; }
        public Color HeaderGlowColor { get; set; }
        public int HeaderGlowHeight { get; set; }

        public OledRoundedContainer()
        {
            DoubleBuffered = true;
            SetStyle(
                ControlStyles.AllPaintingInWmPaint |
                ControlStyles.UserPaint |
                ControlStyles.OptimizedDoubleBuffer |
                ControlStyles.ResizeRedraw |
                ControlStyles.SupportsTransparentBackColor, true);
            CornerRadius = 12;
            OuterBackColor = OledTheme.PureBlack;
            FillColor = OledTheme.Surface;
            BorderColor = OledTheme.Border;
            ShowTopSpecular = true;
            UseHeaderGlow = false;
            HeaderGlowColor = OledTheme.PageHeaderGlows[0];
            HeaderGlowHeight = 130;
            BackColor = OledTheme.Surface;
        }

        protected override void OnPaintBackground(PaintEventArgs e)
        {
            // Paint entirely inside OnPaint for zero flicker on rounded edges
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            g.Clear(OuterBackColor);

            var rect = new Rectangle(0, 0, Width - 1, Height - 1);
            if (rect.Width <= 1 || rect.Height <= 1) return;

            using (var path = OledTheme.CreateRoundedRectPath(rect, CornerRadius))
            {
                using (var fill = new SolidBrush(FillColor))
                    g.FillPath(fill, path);

                if (UseHeaderGlow && HeaderGlowHeight > 4 && Width > 4)
                {
                    var state = g.Save();
                    g.SetClip(path);
                    int glowH = Math.Min(Height, HeaderGlowHeight);
                    var glowRect = new Rectangle(0, 0, Width, glowH);
                    using (var grad = new LinearGradientBrush(glowRect, HeaderGlowColor, FillColor, LinearGradientMode.Vertical))
                        g.FillRectangle(grad, glowRect);
                    g.Restore(state);
                }

                if (ShowTopSpecular && CornerRadius >= 6 && Width > CornerRadius * 2 + 4)
                {
                    using (var specPen = new Pen(OledTheme.TopSpecular, 1f))
                        g.DrawLine(specPen, CornerRadius, 1, Width - CornerRadius - 1, 1);
                }

                if (BorderColor != Color.Empty)
                {
                    using (var border = new Pen(BorderColor, 1f))
                        g.DrawPath(border, path);
                }
            }
        }
    }

    internal enum PillButtonStyle
    {
        Secondary = 0,
        Primary,
        AccentSoft,
        Danger,
        Ghost
    }

    /// <summary>
    /// Crisp anti-aliased rounded pill button (zero clunky Win32 borders or focus rects).
    /// </summary>
    internal sealed class OledPillButton : Control
    {
        private bool _hovered;
        private bool _pressed;
        private bool _active;

        public PillButtonStyle Style { get; set; }
        public OledIconKind IconKind { get; set; }
        public int CornerRadius { get; set; }
        public Color OuterBackColor { get; set; }

        public bool Active
        {
            get { return _active; }
            set { if (_active != value) { _active = value; Invalidate(); } }
        }

        public OledPillButton()
        {
            SetStyle(
                ControlStyles.AllPaintingInWmPaint |
                ControlStyles.UserPaint |
                ControlStyles.OptimizedDoubleBuffer |
                ControlStyles.ResizeRedraw |
                ControlStyles.Selectable |
                ControlStyles.SupportsTransparentBackColor, true);
            Cursor = Cursors.Hand;
            CornerRadius = 9;
            Style = PillButtonStyle.Secondary;
            OuterBackColor = OledTheme.StageBg;
            BackColor = OledTheme.SurfaceElevated;
            ForeColor = OledTheme.TextPrimary;
            Font = new Font(OledTheme.TextFontFamily, 8.8f, FontStyle.Bold);
        }

        protected override void OnMouseEnter(EventArgs e)
        {
            base.OnMouseEnter(e);
            _hovered = true;
            Invalidate();
        }

        protected override void OnMouseLeave(EventArgs e)
        {
            base.OnMouseLeave(e);
            _hovered = false;
            _pressed = false;
            Invalidate();
        }

        protected override void OnMouseDown(MouseEventArgs e)
        {
            base.OnMouseDown(e);
            if (e.Button == MouseButtons.Left)
            {
                _pressed = true;
                Focus();
                Invalidate();
            }
        }

        protected override void OnMouseUp(MouseEventArgs e)
        {
            base.OnMouseUp(e);
            _pressed = false;
            Invalidate();
        }

        protected override void OnKeyDown(KeyEventArgs e)
        {
            base.OnKeyDown(e);
            if (e.KeyCode == Keys.Space || e.KeyCode == Keys.Enter)
            {
                e.Handled = true;
                OnClick(EventArgs.Empty);
            }
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;

            Color bgClear = Parent != null ? Parent.BackColor : OuterBackColor;
            g.Clear(bgClear);

            Color fill;
            Color border;
            Color fg;

            if (Style == PillButtonStyle.Primary)
            {
                fill = _pressed ? OledTheme.AccentDark : (_hovered ? OledTheme.AccentHover : OledTheme.Accent);
                border = fill;
                fg = OledTheme.PureBlack;
            }
            else if (Style == PillButtonStyle.AccentSoft || _active)
            {
                fill = _hovered ? Color.FromArgb(20, 56, 48) : OledTheme.AccentSoft;
                border = _hovered ? OledTheme.Accent : OledTheme.AccentDark;
                fg = OledTheme.Accent;
            }
            else if (Style == PillButtonStyle.Danger)
            {
                fill = _hovered ? OledTheme.DangerSoft : OledTheme.SurfaceElevated;
                border = _hovered ? OledTheme.Danger : OledTheme.Border;
                fg = _hovered ? Color.FromArgb(254, 202, 202) : OledTheme.TextSecondary;
            }
            else if (Style == PillButtonStyle.Ghost)
            {
                fill = _hovered ? OledTheme.Hover : bgClear;
                border = _hovered ? OledTheme.Border : bgClear;
                fg = _hovered ? OledTheme.TextPrimary : OledTheme.TextSecondary;
            }
            else
            {
                fill = _pressed ? OledTheme.Surface : (_hovered ? OledTheme.Hover : OledTheme.SurfaceElevated);
                border = _hovered ? OledTheme.BorderHighlight : OledTheme.Border;
                fg = OledTheme.TextPrimary;
            }

            var rc = new Rectangle(1, 1, Width - 3, Height - 3);
            if (rc.Width <= 2 || rc.Height <= 2) return;

            int radius = CornerRadius < 0 ? rc.Height / 2 : CornerRadius;
            using (var path = OledTheme.CreateRoundedRectPath(rc, radius))
            using (var fillBrush = new SolidBrush(fill))
            using (var borderPen = new Pen(border, 1f))
            {
                g.FillPath(fillBrush, path);
                g.DrawPath(borderPen, path);
            }

            string caption = (Text ?? "").Replace("&&", "&");
            bool hasIcon = IconKind != OledIconKind.None;
            bool hasText = caption.Length > 0;

            if (hasIcon && !hasText)
            {
                int iconSz = Math.Min(rc.Width, rc.Height) - 10;
                iconSz = Math.Max(10, Math.Min(16, iconSz));
                var ir = new Rectangle((Width - iconSz) / 2, (Height - iconSz) / 2, iconSz, iconSz);
                OledVectors.DrawIcon(g, IconKind, ir, fg, 1.6f);
            }
            else if (hasIcon && hasText)
            {
                int iconSz = 13;
                int gap = 6;
                Size txtSz = TextRenderer.MeasureText(caption, Font);
                int totalW = iconSz + gap + txtSz.Width;
                int startX = Math.Max(8, (Width - totalW) / 2);
                var ir = new Rectangle(startX, (Height - iconSz) / 2, iconSz, iconSz);
                OledVectors.DrawIcon(g, IconKind, ir, fg, 1.6f);
                var tr = new Rectangle(ir.Right + gap - 2, 0, Math.Max(10, Width - ir.Right - gap), Height);
                TextRenderer.DrawText(g, caption, Font, tr, fg,
                    TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.NoPrefix | TextFormatFlags.EndEllipsis);
            }
            else if (hasText)
            {
                TextRenderer.DrawText(g, caption, Font, rc, fg,
                    TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPrefix | TextFormatFlags.EndEllipsis);
            }
        }
    }

    /// <summary>
    /// Apple Music sidebar navigation pill with custom vector icon, Discord-style
    /// active left accent bar, and optional count badge.
    /// </summary>
    internal sealed class OledNavPill : Control
    {
        private bool _active;
        private bool _hovered;
        private string _badgeText;
        private readonly Font _fontRegular;
        private readonly Font _fontBold;
        private readonly Font _badgeFont;
        private readonly Func<int, int> _scale;

        public OledIconKind IconKind { get; set; }

        public bool Active
        {
            get { return _active; }
            set { if (_active != value) { _active = value; Invalidate(); } }
        }

        public string BadgeText
        {
            get { return _badgeText; }
            set { if (_badgeText != value) { _badgeText = value; Invalidate(); } }
        }

        public OledNavPill(string label, OledIconKind icon, Font regular, Font bold, Font badgeFont, Func<int, int> scale)
        {
            SetStyle(
                ControlStyles.AllPaintingInWmPaint |
                ControlStyles.UserPaint |
                ControlStyles.OptimizedDoubleBuffer |
                ControlStyles.ResizeRedraw |
                ControlStyles.Selectable |
                ControlStyles.SupportsTransparentBackColor, true);
            Text = label;
            IconKind = icon;
            _fontRegular = regular;
            _fontBold = bold;
            _badgeFont = badgeFont;
            _scale = scale;
            Cursor = Cursors.Hand;
            BackColor = OledTheme.SidebarBg;
        }

        protected override void OnMouseEnter(EventArgs e)
        {
            base.OnMouseEnter(e);
            _hovered = true;
            Invalidate();
        }

        protected override void OnMouseLeave(EventArgs e)
        {
            base.OnMouseLeave(e);
            _hovered = false;
            Invalidate();
        }

        protected override void OnKeyDown(KeyEventArgs e)
        {
            base.OnKeyDown(e);
            if (e.KeyCode == Keys.Space || e.KeyCode == Keys.Enter)
            {
                e.Handled = true;
                OnClick(EventArgs.Empty);
            }
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;

            Color parentBg = Parent != null ? Parent.BackColor : OledTheme.SidebarBg;
            g.Clear(parentBg);

            var pillRect = new Rectangle(1, 1, Width - 3, Height - 3);
            if (_active || _hovered)
            {
                Color bg = _active ? OledTheme.AccentSoft : Color.FromArgb(24, 29, 41);
                using (var path = OledTheme.CreateRoundedRectPath(pillRect, _scale(9)))
                using (var fill = new SolidBrush(bg))
                    g.FillPath(fill, path);

                if (_active)
                {
                    // Subtle Discord active left indicator pill
                    int barH = Math.Max(_scale(14), pillRect.Height - _scale(14));
                    var barRect = new Rectangle(pillRect.X + _scale(3), pillRect.Y + (pillRect.Height - barH) / 2, _scale(3), barH);
                    using (var bp = OledTheme.CreateRoundedRectPath(barRect, _scale(2)))
                    using (var bb = new SolidBrush(OledTheme.Accent))
                        g.FillPath(bb, bp);
                }
            }

            int iconSz = _scale(15);
            var iconRect = new Rectangle(_scale(13), (Height - iconSz) / 2, iconSz, iconSz);
            Color iconColor = _active ? OledTheme.Accent : (_hovered ? OledTheme.TextPrimary : OledTheme.TextMuted);
            OledVectors.DrawIcon(g, IconKind, iconRect, iconColor, 1.65f);

            int rightLimit = Width - _scale(10);
            if (!string.IsNullOrEmpty(_badgeText))
            {
                Size bsz = TextRenderer.MeasureText(_badgeText, _badgeFont);
                int bw = Math.Max(_scale(24), bsz.Width + _scale(10));
                int bh = _scale(19);
                var bRect = new Rectangle(rightLimit - bw, (Height - bh) / 2, bw, bh);
                using (var bp = OledTheme.CreateRoundedRectPath(bRect, bh / 2))
                using (var bb = new SolidBrush(_active ? Color.FromArgb(20, 62, 53) : OledTheme.SurfaceElevated))
                    g.FillPath(bb, bp);
                TextRenderer.DrawText(g, _badgeText, _badgeFont, bRect,
                    _active ? OledTheme.Accent : OledTheme.TextMuted,
                    TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPrefix);
                rightLimit = bRect.Left - _scale(6);
            }

            int textX = iconRect.Right + _scale(10);
            var textRect = new Rectangle(textX, 0, Math.Max(20, rightLimit - textX), Height);
            TextRenderer.DrawText(g, Text, _active ? _fontBold : _fontRegular, textRect,
                _active ? OledTheme.TextPrimary : (_hovered ? OledTheme.TextPrimary : OledTheme.TextSecondary),
                TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix);
        }
    }

    /// <summary>
    /// Authentic Apple Music segmented pill control with smooth active segment pill
    /// and per-segment hover explanation feedback.
    /// </summary>
    internal sealed class OledSegmentedControl : Control
    {
        private string[] _labels = new string[0];
        private string[] _tooltips;
        private int _selectedIndex = 0;
        private int _hoverIndex = -1;
        private readonly Func<int, int> _scale;
        private readonly Font _fontNormal;
        private readonly Font _fontActive;

        public event EventHandler SelectedIndexChanged;
        public Action<int, string, string> SegmentHovered;

        public int SelectedIndex
        {
            get { return _selectedIndex; }
            set
            {
                int clamped = _labels.Length == 0 ? -1 : Math.Max(-1, Math.Min(_labels.Length - 1, value));
                if (_selectedIndex == clamped) return;
                _selectedIndex = clamped;
                Invalidate();
                if (SelectedIndexChanged != null) SelectedIndexChanged(this, EventArgs.Empty);
            }
        }

        public OledSegmentedControl(string[] labels, string[] tooltips, Func<int, int> scale)
        {
            SetStyle(
                ControlStyles.AllPaintingInWmPaint |
                ControlStyles.UserPaint |
                ControlStyles.OptimizedDoubleBuffer |
                ControlStyles.ResizeRedraw |
                ControlStyles.Selectable |
                ControlStyles.SupportsTransparentBackColor, true);
            _labels = labels ?? new string[0];
            _tooltips = tooltips;
            _scale = scale;
            _fontNormal = new Font(OledTheme.TextFontFamily, 8.4f, FontStyle.Regular);
            _fontActive = new Font(OledTheme.TextFontFamily, 8.4f, FontStyle.Bold);
            Cursor = Cursors.Hand;
            BackColor = OledTheme.Surface;
        }

        public void SetLabels(string[] labels)
        {
            _labels = labels ?? new string[0];
            Invalidate();
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                _fontNormal.Dispose();
                _fontActive.Dispose();
            }
            base.Dispose(disposing);
        }

        private int HitTestIndex(int x)
        {
            if (_labels.Length == 0 || Width <= 4) return -1;
            int pad = _scale(3);
            int innerW = Math.Max(1, Width - pad * 2);
            int idx = (int)((x - pad) / (double)innerW * _labels.Length);
            if (idx < 0 || idx >= _labels.Length) return -1;
            return idx;
        }

        protected override void OnMouseMove(MouseEventArgs e)
        {
            base.OnMouseMove(e);
            int idx = HitTestIndex(e.X);
            if (idx != _hoverIndex)
            {
                _hoverIndex = idx;
                Invalidate();
                if (idx >= 0 && SegmentHovered != null)
                {
                    string tip = (_tooltips != null && idx < _tooltips.Length) ? _tooltips[idx] : null;
                    SegmentHovered(idx, _labels[idx], tip);
                }
            }
        }

        protected override void OnMouseLeave(EventArgs e)
        {
            base.OnMouseLeave(e);
            if (_hoverIndex != -1)
            {
                _hoverIndex = -1;
                Invalidate();
            }
        }

        protected override void OnMouseDown(MouseEventArgs e)
        {
            base.OnMouseDown(e);
            if (e.Button == MouseButtons.Left)
            {
                Focus();
                int idx = HitTestIndex(e.X);
                if (idx >= 0) SelectedIndex = idx;
            }
        }

        protected override void OnKeyDown(KeyEventArgs e)
        {
            base.OnKeyDown(e);
            if (_labels.Length == 0) return;
            if (e.KeyCode == Keys.Left)
            {
                SelectedIndex = Math.Max(0, (_selectedIndex <= 0 ? 0 : _selectedIndex - 1));
                e.Handled = true;
            }
            else if (e.KeyCode == Keys.Right)
            {
                SelectedIndex = Math.Min(_labels.Length - 1, _selectedIndex + 1);
                e.Handled = true;
            }
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;

            Color bgClear = Parent != null ? Parent.BackColor : OledTheme.Surface;
            g.Clear(bgClear);

            var trackRect = new Rectangle(0, 0, Width - 1, Height - 1);
            if (trackRect.Width <= 4 || trackRect.Height <= 4) return;

            using (var trackPath = OledTheme.CreateRoundedRectPath(trackRect, _scale(10)))
            using (var trackBrush = new SolidBrush(OledTheme.SegmentTrack))
            using (var trackBorder = new Pen(OledTheme.Border, 1f))
            {
                g.FillPath(trackBrush, trackPath);
                g.DrawPath(trackBorder, trackPath);
            }

            if (_labels.Length == 0) return;

            int pad = _scale(3);
            float segW = (Width - pad * 2) / (float)_labels.Length;
            int segH = Height - pad * 2;

            for (int i = 0; i < _labels.Length; i++)
            {
                int sx = (int)Math.Round(pad + i * segW);
                int sw = Math.Max(4, (int)Math.Round(pad + (i + 1) * segW) - sx);
                var segRect = new Rectangle(sx, pad, sw, segH);
                bool active = (i == _selectedIndex);
                bool hover = (i == _hoverIndex && !active);

                if (active)
                {
                    using (var sp = OledTheme.CreateRoundedRectPath(segRect, _scale(7)))
                    using (var fill = new SolidBrush(OledTheme.SegmentActive))
                    using (var border = new Pen(OledTheme.AccentDark, 1f))
                    {
                        g.FillPath(fill, sp);
                        g.DrawPath(border, sp);
                    }
                }
                else if (hover)
                {
                    using (var sp = OledTheme.CreateRoundedRectPath(segRect, _scale(7)))
                    using (var fill = new SolidBrush(Color.FromArgb(24, 30, 42)))
                        g.FillPath(fill, sp);
                }

                Color fg = active ? OledTheme.Accent : (hover ? OledTheme.TextPrimary : OledTheme.TextSecondary);
                TextRenderer.DrawText(g, _labels[i], active ? _fontActive : _fontNormal, segRect, fg,
                    TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix);
            }
        }
    }

    /// <summary>
    /// Apple Music rounded pill search input with hand-drawn magnifying glass icon
    /// and automatic click-to-clear "x" button.
    /// </summary>
    internal sealed class OledSearchBox : Panel
    {
        private readonly TextBox _textBox;
        private readonly OledPillButton _clearBtn;
        private readonly Func<int, int> _scale;
        private bool _focused;

        public event EventHandler SearchTextChanged;
        public event EventHandler EnterPressed;
        public event EventHandler EscapePressed;

        public string SearchText
        {
            get { return _textBox.Text; }
            set { _textBox.Text = value ?? ""; }
        }

        public TextBox InnerTextBox { get { return _textBox; } }
        public Color OuterBackColor { get; set; }

        public OledSearchBox(string placeholder, bool showSearchIcon, Color outerBg, Func<int, int> scale)
        {
            _scale = scale;
            OuterBackColor = outerBg;
            DoubleBuffered = true;
            SetStyle(
                ControlStyles.AllPaintingInWmPaint |
                ControlStyles.UserPaint |
                ControlStyles.OptimizedDoubleBuffer |
                ControlStyles.ResizeRedraw |
                ControlStyles.SupportsTransparentBackColor, true);
            BackColor = OledTheme.SurfaceElevated;

            int leftPad = showSearchIcon ? S(30) : S(12);
            Padding = new Padding(leftPad, S(7), S(28), S(6));

            _textBox = new TextBox
            {
                Dock = DockStyle.Fill,
                BackColor = OledTheme.SurfaceElevated,
                ForeColor = OledTheme.TextPrimary,
                BorderStyle = BorderStyle.None,
                Font = new Font(OledTheme.TextFontFamily, 9.1f)
            };
            NativeApi.SetCueBanner(_textBox, placeholder);
            _textBox.GotFocus += delegate { _focused = true; Invalidate(); };
            _textBox.LostFocus += delegate { _focused = false; Invalidate(); };
            _textBox.TextChanged += delegate
            {
                _clearBtn.Visible = _textBox.Text.Length > 0;
                if (SearchTextChanged != null) SearchTextChanged(this, EventArgs.Empty);
            };
            _textBox.KeyDown += delegate(object s, KeyEventArgs e)
            {
                if (e.KeyCode == Keys.Enter)
                {
                    e.SuppressKeyPress = true;
                    if (EnterPressed != null) EnterPressed(this, EventArgs.Empty);
                }
                else if (e.KeyCode == Keys.Escape && _textBox.Text.Length > 0)
                {
                    e.SuppressKeyPress = true;
                    _textBox.Clear();
                    if (EscapePressed != null) EscapePressed(this, EventArgs.Empty);
                }
            };

            _clearBtn = new OledPillButton
            {
                Text = "",
                IconKind = OledIconKind.ClearX,
                Style = PillButtonStyle.Ghost,
                CornerRadius = -1,
                Size = new Size(S(20), S(20)),
                Anchor = AnchorStyles.Top | AnchorStyles.Right,
                Visible = false,
                OuterBackColor = OledTheme.SurfaceElevated,
                BackColor = OledTheme.SurfaceElevated
            };
            _clearBtn.Click += delegate
            {
                _textBox.Clear();
                _textBox.Focus();
            };

            SizeChanged += delegate
            {
                _clearBtn.Location = new Point(Width - S(25), (Height - _clearBtn.Height) / 2);
            };
            Click += delegate { _textBox.Focus(); };

            Controls.Add(_textBox);
            Controls.Add(_clearBtn);
            Tag = showSearchIcon;
        }

        private int S(int px) { return _scale(px); }

        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            g.Clear(OuterBackColor);

            var rc = new Rectangle(0, 0, Width - 1, Height - 1);
            if (rc.Width <= 2 || rc.Height <= 2) return;

            using (var path = OledTheme.CreateRoundedRectPath(rc, S(10)))
            using (var fill = new SolidBrush(OledTheme.SurfaceElevated))
            using (var border = new Pen(_focused ? OledTheme.Accent : OledTheme.Border, 1f))
            {
                g.FillPath(fill, path);
                g.DrawPath(border, path);
            }

            if (Tag is bool && (bool)Tag)
            {
                int sz = S(13);
                var ir = new Rectangle(S(11), (Height - sz) / 2, sz, sz);
                OledVectors.DrawIcon(g, OledIconKind.Search, ir,
                    _focused ? OledTheme.Accent : OledTheme.TextMuted, 1.55f);
            }
        }
    }

    /// <summary>
    /// Apple Music "Now Playing"-style live protection capsule in the header bar,
    /// displaying live status, idle progress scrubber, and quick Pause / Minimize controls.
    /// </summary>
    internal sealed class NowProtectingCapsule : Panel
    {
        private readonly Func<int, int> _scale;
        private readonly Label _titleLbl;
        private readonly Label _subLbl;
        private readonly OledPillButton _pauseBtn;
        private readonly OledPillButton _minBtn;
        private Color _dotColor = OledTheme.Success;
        private double _progressRatio = 0.0;

        public Color GradientTopColor { get; set; }
        public Color GradientBottomColor { get; set; }

        public OledPillButton PauseButton { get { return _pauseBtn; } }
        public OledPillButton MinimizeButton { get { return _minBtn; } }

        public NowProtectingCapsule(Func<int, int> scale, Action onPauseToggle, Action onMinimizeNow)
        {
            _scale = scale;
            GradientTopColor = OledTheme.StageBg;
            GradientBottomColor = OledTheme.StageBg;
            DoubleBuffered = true;
            SetStyle(
                ControlStyles.AllPaintingInWmPaint |
                ControlStyles.UserPaint |
                ControlStyles.OptimizedDoubleBuffer |
                ControlStyles.ResizeRedraw |
                ControlStyles.SupportsTransparentBackColor, true);
            BackColor = OledTheme.Surface;
            Size = new Size(S(316), S(50));

            _minBtn = new OledPillButton
            {
                Text = "",
                IconKind = OledIconKind.Minimize,
                Style = PillButtonStyle.Secondary,
                CornerRadius = S(8),
                Size = new Size(S(30), S(28)),
                Location = new Point(Width - S(39), S(10)),
                Anchor = AnchorStyles.Top | AnchorStyles.Right,
                OuterBackColor = OledTheme.Surface
            };
            _minBtn.Click += delegate { if (onMinimizeNow != null) onMinimizeNow(); };

            _pauseBtn = new OledPillButton
            {
                Text = "",
                IconKind = OledIconKind.Pause,
                Style = PillButtonStyle.Secondary,
                CornerRadius = S(8),
                Size = new Size(S(30), S(28)),
                Location = new Point(Width - S(74), S(10)),
                Anchor = AnchorStyles.Top | AnchorStyles.Right,
                OuterBackColor = OledTheme.Surface
            };
            _pauseBtn.Click += delegate { if (onPauseToggle != null) onPauseToggle(); };

            _titleLbl = new Label
            {
                Text = "Monitoring OLED",
                Location = new Point(S(24), S(7)),
                Size = new Size(Width - S(104), S(18)),
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.TextPrimary,
                Font = new Font(OledTheme.TextFontFamily, 8.8f, FontStyle.Bold),
                AutoEllipsis = true
            };

            _subLbl = new Label
            {
                Text = "Scanning live activity...",
                Location = new Point(S(24), S(25)),
                Size = new Size(Width - S(104), S(16)),
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.TextMuted,
                Font = new Font(OledTheme.TextFontFamily, 7.9f),
                AutoEllipsis = true
            };

            Controls.Add(_titleLbl);
            Controls.Add(_subLbl);
            Controls.Add(_pauseBtn);
            Controls.Add(_minBtn);
        }

        private int S(int px) { return _scale(px); }

        public void UpdateStatus(string primary, string secondary, Color dotColor, double progressRatio, bool isPaused)
        {
            _titleLbl.Text = primary;
            _subLbl.Text = secondary;
            _dotColor = dotColor;
            _progressRatio = Math.Max(0.0, Math.Min(1.0, progressRatio));
            _pauseBtn.IconKind = isPaused ? OledIconKind.Play : OledIconKind.Pause;
            _pauseBtn.Active = isPaused;
            _pauseBtn.Invalidate();
            Invalidate();
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;

            if (Width > 1 && Height > 1 && GradientTopColor != GradientBottomColor)
            {
                using (var bgGrad = new LinearGradientBrush(
                    new Rectangle(0, 0, Width, Height),
                    GradientTopColor, GradientBottomColor, LinearGradientMode.Vertical))
                {
                    g.FillRectangle(bgGrad, 0, 0, Width, Height);
                }
            }
            else
            {
                Color bgClear = Parent != null ? Parent.BackColor : OledTheme.StageBg;
                g.Clear(bgClear);
            }

            var rc = new Rectangle(0, 0, Width - 1, Height - 1);
            if (rc.Width <= 4 || rc.Height <= 4) return;

            using (var path = OledTheme.CreateRoundedRectPath(rc, S(11)))
            {
                using (var fill = new SolidBrush(OledTheme.Surface))
                    g.FillPath(fill, path);

                // Subtle Apple Music scrubber bar along the bottom edge of the capsule
                var state = g.Save();
                g.SetClip(path);
                int barH = Math.Max(2, S(3));
                int barY = Height - barH - 1;
                using (var track = new SolidBrush(OledTheme.BorderSubtle))
                    g.FillRectangle(track, 1, barY, Width - 2, barH);
                int fillW = (int)Math.Round((Width - 2) * _progressRatio);
                if (fillW > 0)
                {
                    using (var prog = new SolidBrush(_dotColor))
                        g.FillRectangle(prog, 1, barY, fillW, barH);
                }
                g.Restore(state);

                using (var border = new Pen(OledTheme.BorderHighlight, 1f))
                    g.DrawPath(border, path);
            }

            // Glowing live indicator dot
            int dotSz = S(8);
            int dotX = S(10);
            int dotY = S(12);
            using (var glow = new SolidBrush(Color.FromArgb(60, _dotColor)))
            using (var dot = new SolidBrush(_dotColor))
            {
                g.FillEllipse(glow, dotX - S(2), dotY - S(2), dotSz + S(4), dotSz + S(4));
                g.FillEllipse(dot, dotX, dotY, dotSz, dotSz);
            }
        }
    }

    /// <summary>
    /// Smooth anti-aliased pill toggle switch styled like Apple / Discord / Spotify settings.
    /// </summary>
    internal sealed class OledToggleSwitch : Control
    {
        private bool _checked;
        private bool _hovered;

        public event EventHandler CheckedChanged;

        public bool Checked
        {
            get { return _checked; }
            set
            {
                if (_checked == value) return;
                _checked = value;
                Invalidate();
                if (CheckedChanged != null) CheckedChanged(this, EventArgs.Empty);
            }
        }

        public OledToggleSwitch(int width, int height)
        {
            SetStyle(
                ControlStyles.AllPaintingInWmPaint |
                ControlStyles.UserPaint |
                ControlStyles.OptimizedDoubleBuffer |
                ControlStyles.ResizeRedraw |
                ControlStyles.Selectable |
                ControlStyles.SupportsTransparentBackColor, true);
            Size = new Size(width, height);
            Cursor = Cursors.Hand;
            BackColor = OledTheme.Surface;
        }

        protected override void OnClick(EventArgs e)
        {
            base.OnClick(e);
            Focus();
            Checked = !Checked;
        }

        protected override void OnKeyDown(KeyEventArgs e)
        {
            base.OnKeyDown(e);
            if (e.KeyCode == Keys.Space || e.KeyCode == Keys.Enter)
            {
                e.Handled = true;
                Checked = !Checked;
            }
        }

        protected override void OnMouseEnter(EventArgs e)
        {
            base.OnMouseEnter(e);
            _hovered = true;
            Invalidate();
        }

        protected override void OnMouseLeave(EventArgs e)
        {
            base.OnMouseLeave(e);
            _hovered = false;
            Invalidate();
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;

            Color parentBg = Parent != null ? Parent.BackColor : OledTheme.Surface;
            g.Clear(parentBg);

            var trackRect = new Rectangle(1, 1, Width - 3, Height - 3);
            int radius = trackRect.Height / 2;

            Color trackColor = _checked
                ? (_hovered ? OledTheme.AccentHover : OledTheme.Accent)
                : (_hovered ? Color.FromArgb(52, 62, 82) : Color.FromArgb(40, 48, 66));
            Color borderColor = _checked
                ? trackColor
                : (_hovered ? OledTheme.TextMuted : OledTheme.Border);

            using (var path = OledTheme.CreateRoundedRectPath(trackRect, radius))
            using (var trackBrush = new SolidBrush(trackColor))
            using (var borderPen = new Pen(borderColor, 1f))
            {
                g.FillPath(trackBrush, path);
                g.DrawPath(borderPen, path);
            }

            int pad = Math.Max(3, trackRect.Height / 7);
            int knobSize = trackRect.Height - pad * 2;
            int knobX = _checked
                ? (trackRect.Right - pad - knobSize)
                : (trackRect.X + pad);
            int knobY = trackRect.Y + pad;

            Color knobColor = _checked ? Color.White : Color.FromArgb(208, 218, 232);
            using (var knobBrush = new SolidBrush(knobColor))
            {
                g.FillEllipse(knobBrush, knobX, knobY, knobSize, knobSize);
            }
        }
    }

    /// <summary>
    /// Smooth Spotify-style horizontal range slider with glowing thumb halo.
    /// </summary>
    internal sealed class OledSlider : Control
    {
        private int _min = 1;
        private int _max = 120;
        private int _step = 1;
        private int _value = 5;
        private bool _dragging;
        private bool _hovered;

        public event EventHandler ValueChanged;

        public int Minimum { get { return _min; } set { _min = value; Invalidate(); } }
        public int Maximum { get { return _max; } set { _max = Math.Max(_min + 1, value); Invalidate(); } }
        public int Step { get { return _step; } set { _step = Math.Max(1, value); } }

        public int Value
        {
            get { return _value; }
            set
            {
                int clamped = Math.Max(_min, Math.Min(_max, value));
                if (_step > 1)
                {
                    int offset = clamped - _min;
                    clamped = _min + ((offset + _step / 2) / _step) * _step;
                    clamped = Math.Max(_min, Math.Min(_max, clamped));
                }
                if (_value == clamped) return;
                _value = clamped;
                Invalidate();
                if (ValueChanged != null) ValueChanged(this, EventArgs.Empty);
            }
        }

        public OledSlider()
        {
            SetStyle(
                ControlStyles.AllPaintingInWmPaint |
                ControlStyles.UserPaint |
                ControlStyles.OptimizedDoubleBuffer |
                ControlStyles.ResizeRedraw |
                ControlStyles.Selectable |
                ControlStyles.SupportsTransparentBackColor, true);
            Cursor = Cursors.Hand;
            BackColor = OledTheme.Surface;
        }

        private void UpdateValueFromX(int mouseX)
        {
            int pad = Height / 2;
            int usable = Math.Max(1, Width - pad * 2);
            double ratio = (mouseX - pad) / (double)usable;
            if (ratio < 0.0) ratio = 0.0;
            if (ratio > 1.0) ratio = 1.0;
            Value = _min + (int)Math.Round(ratio * (_max - _min));
        }

        protected override void OnMouseDown(MouseEventArgs e)
        {
            base.OnMouseDown(e);
            if (e.Button == MouseButtons.Left)
            {
                Focus();
                _dragging = true;
                UpdateValueFromX(e.X);
            }
        }

        protected override void OnMouseMove(MouseEventArgs e)
        {
            base.OnMouseMove(e);
            if (_dragging) UpdateValueFromX(e.X);
        }

        protected override void OnMouseUp(MouseEventArgs e)
        {
            base.OnMouseUp(e);
            _dragging = false;
            Invalidate();
        }

        protected override void OnMouseEnter(EventArgs e)
        {
            base.OnMouseEnter(e);
            _hovered = true;
            Invalidate();
        }

        protected override void OnMouseLeave(EventArgs e)
        {
            base.OnMouseLeave(e);
            _hovered = false;
            Invalidate();
        }

        protected override void OnKeyDown(KeyEventArgs e)
        {
            base.OnKeyDown(e);
            if (e.KeyCode == Keys.Left || e.KeyCode == Keys.Down)
            {
                Value -= _step;
                e.Handled = true;
            }
            else if (e.KeyCode == Keys.Right || e.KeyCode == Keys.Up)
            {
                Value += _step;
                e.Handled = true;
            }
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;

            Color parentBg = Parent != null ? Parent.BackColor : OledTheme.Surface;
            g.Clear(parentBg);

            int pad = Height / 2;
            int trackH = Math.Max(5, Height / 4);
            int trackY = (Height - trackH) / 2;
            int trackW = Math.Max(10, Width - pad * 2);

            double ratio = (_max > _min) ? (_value - _min) / (double)(_max - _min) : 0.0;
            int fillW = Math.Max(trackH, (int)Math.Round(ratio * trackW));
            int thumbCx = pad + (int)Math.Round(ratio * trackW);
            int thumbCy = Height / 2;
            int thumbR = (_dragging || _hovered) ? Math.Max(7, Height / 3) : Math.Max(6, (Height / 3) - 1);

            var bgTrack = new Rectangle(pad, trackY, trackW, trackH);
            using (var bgPath = OledTheme.CreateRoundedRectPath(bgTrack, trackH / 2))
            using (var bgBrush = new SolidBrush(Color.FromArgb(40, 49, 68)))
                g.FillPath(bgBrush, bgPath);

            if (ratio > 0.0)
            {
                var fillTrack = new Rectangle(pad, trackY, Math.Min(trackW, fillW), trackH);
                using (var fillPath = OledTheme.CreateRoundedRectPath(fillTrack, trackH / 2))
                using (var fillBrush = new SolidBrush(_hovered || _dragging ? OledTheme.AccentHover : OledTheme.Accent))
                    g.FillPath(fillBrush, fillPath);
            }

            if (_hovered || _dragging)
            {
                using (var haloBrush = new SolidBrush(OledTheme.AccentGlow))
                {
                    int haloR = thumbR + 4;
                    g.FillEllipse(haloBrush, thumbCx - haloR, thumbCy - haloR, haloR * 2, haloR * 2);
                }
            }

            using (var thumbBrush = new SolidBrush(Color.White))
            using (var thumbPen = new Pen(OledTheme.Accent, 1.5f))
            {
                g.FillEllipse(thumbBrush, thumbCx - thumbR, thumbCy - thumbR, thumbR * 2, thumbR * 2);
                g.DrawEllipse(thumbPen, thumbCx - thumbR, thumbCy - thumbR, thumbR * 2, thumbR * 2);
            }
        }
    }

    /// <summary>
    /// Setting row inside an Apple Music / Discord rounded card. Paints an inset
    /// rounded hover pill so row highlights never break the parent card's corners,
    /// plus supports a brief search-jump focus ring.
    /// </summary>
    internal sealed class SettingRowCard : Panel
    {
        private bool _hovered;
        private bool _searchHighlighted;
        private bool _drawBottomDivider = true;

        public bool DrawBottomDivider
        {
            get { return _drawBottomDivider; }
            set { _drawBottomDivider = value; Invalidate(); }
        }

        public SettingRowCard()
        {
            DoubleBuffered = true;
            SetStyle(
                ControlStyles.AllPaintingInWmPaint |
                ControlStyles.UserPaint |
                ControlStyles.OptimizedDoubleBuffer |
                ControlStyles.ResizeRedraw |
                ControlStyles.SupportsTransparentBackColor, true);
            BackColor = OledTheme.Surface;
        }

        public void FlashSearchHighlight()
        {
            _searchHighlighted = true;
            ApplyRowBg(OledTheme.SurfaceHover);
            var t = new System.Windows.Forms.Timer { Interval = 1300 };
            t.Tick += delegate
            {
                t.Stop();
                t.Dispose();
                if (!IsDisposed)
                {
                    _searchHighlighted = false;
                    ApplyRowBg(_hovered ? OledTheme.SurfaceHover : OledTheme.Surface);
                }
            };
            t.Start();
        }

        public void WireHoverEvents()
        {
            AttachHoverRecursive(this);
        }

        private void AttachHoverRecursive(Control ctrl)
        {
            ctrl.MouseEnter += delegate { SetHovered(true); };
            ctrl.MouseLeave += delegate
            {
                if (!ClientRectangle.Contains(PointToClient(Control.MousePosition)))
                    SetHovered(false);
            };
            foreach (Control child in ctrl.Controls)
                AttachHoverRecursive(child);
        }

        private void SetHovered(bool hovered)
        {
            if (_hovered == hovered) return;
            _hovered = hovered;
            ApplyRowBg((_hovered || _searchHighlighted) ? OledTheme.SurfaceHover : OledTheme.Surface);
        }

        private void ApplyRowBg(Color childBg)
        {
            // Keep own BackColor matching active fill so child controls calling Parent.BackColor match seamlessly
            BackColor = childBg;
            UpdateChildBackColors(this, childBg);
            Invalidate();
        }

        private static void UpdateChildBackColors(Control parent, Color bg)
        {
            foreach (Control child in parent.Controls)
            {
                if (child is Label || child is FlowLayoutPanel || child is Panel)
                {
                    if (!(child.Tag is string && ((string)child.Tag) == "preserve_bg"))
                    {
                        child.BackColor = bg;
                        UpdateChildBackColors(child, bg);
                    }
                }
                else if (child is OledToggleSwitch || child is OledSlider || child is OledSegmentedControl || child is OledPillButton)
                {
                    child.Invalidate();
                }
            }
        }

        protected override void OnPaint(PaintEventArgs e)
        {
            var g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.Clear(OledTheme.Surface);

            if (_hovered || _searchHighlighted)
            {
                var inset = new Rectangle(6, 2, Math.Max(10, Width - 12), Math.Max(10, Height - 4));
                using (var path = OledTheme.CreateRoundedRectPath(inset, 9))
                using (var fill = new SolidBrush(OledTheme.SurfaceHover))
                {
                    g.FillPath(fill, path);
                    if (_searchHighlighted)
                    {
                        using (var ring = new Pen(OledTheme.Accent, 1.4f))
                            g.DrawPath(ring, path);
                    }
                }
            }

            if (_drawBottomDivider && !_hovered && !_searchHighlighted)
            {
                using (var pen = new Pen(OledTheme.BorderSubtle, 1f))
                    g.DrawLine(pen, 18, Height - 1, Width - 18, Height - 1);
            }
        }
    }

    // =========================================================================
    // Visual App & Keyword Picker (Apple Music Row Polish + Live Running Pills)
    // =========================================================================
    internal sealed class AppRulePicker : Panel
    {
        private readonly bool _includeRunningApps;
        private readonly HashSet<string> _selectedSet;
        private readonly HashSet<string> _knownEntries;
        private readonly OledSearchBox _filterBox;
        private readonly OledPillButton _activeOnlyBtn;
        private readonly Label _countBadge;
        private readonly ListBox _listBox;
        private readonly OledSearchBox _customBox;
        private readonly Func<int, int> _scale;
        private readonly Action _onChanged;
        private List<RuleItem> _visibleItems = new List<RuleItem>();
        private List<RuleItem> _allItems = new List<RuleItem>();
        private bool _activeOnly = false;
        private int _hoveredIndex = -1;

        private sealed class RuleItem
        {
            public string Value;
            public string RunningTitle;
            public bool IsRunning;
        }

        public int SelectedCount { get { return _selectedSet.Count; } }

        public AppRulePicker(
            string headerDescription,
            string placeholderAdd,
            List<string> initialSelected,
            bool includeRunningApps,
            HoverHelpManager help,
            Func<int, int> scale,
            Action onChanged)
        {
            _includeRunningApps = includeRunningApps;
            _scale = scale;
            _onChanged = onChanged;
            _selectedSet = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            _knownEntries = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

            if (initialSelected != null)
            {
                foreach (var s in initialSelected)
                {
                    string clean = CleanEntry(s);
                    if (!string.IsNullOrEmpty(clean))
                    {
                        _selectedSet.Add(clean);
                        _knownEntries.Add(clean);
                    }
                }
            }

            Dock = DockStyle.Fill;
            BackColor = OledTheme.StageBg;
            Padding = new Padding(0);

            // Description rounded banner card
            var descCard = new OledRoundedContainer
            {
                Dock = DockStyle.Top,
                Height = S(46),
                CornerRadius = S(10),
                OuterBackColor = OledTheme.StageBg,
                FillColor = OledTheme.Surface,
                BorderColor = OledTheme.Border,
                ShowTopSpecular = true,
                Padding = new Padding(S(14), S(8), S(14), S(8))
            };
            var descLbl = new Label
            {
                Text = headerDescription,
                Dock = DockStyle.Fill,
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.TextSecondary,
                Font = new Font(OledTheme.TextFontFamily, 8.7f),
                TextAlign = ContentAlignment.MiddleLeft
            };
            descCard.Controls.Add(descLbl);

            // Rounded search + filter + refresh toolbar
            var toolbar = new Panel
            {
                Dock = DockStyle.Top,
                Height = S(46),
                BackColor = OledTheme.StageBg,
                Padding = new Padding(0, S(8), 0, S(6))
            };

            _filterBox = new OledSearchBox(
                _includeRunningApps ? "Search apps or running windows..." : "Filter keywords...",
                true, OledTheme.StageBg, scale);
            _filterBox.Dock = DockStyle.Fill;
            _filterBox.SearchTextChanged += delegate { ApplyFilter(); };

            var rightButtons = new FlowLayoutPanel
            {
                Dock = DockStyle.Right,
                AutoSize = true,
                AutoSizeMode = AutoSizeMode.GrowAndShrink,
                WrapContents = false,
                BackColor = OledTheme.StageBg,
                Padding = new Padding(S(8), 0, 0, 0)
            };

            _countBadge = new Label
            {
                AutoSize = false,
                Size = new Size(S(80), S(32)),
                TextAlign = ContentAlignment.MiddleCenter,
                BackColor = OledTheme.StageBg,
                ForeColor = OledTheme.Accent,
                Font = new Font(OledTheme.TextFontFamily, 8.3f, FontStyle.Bold),
                Margin = new Padding(0, 0, S(6), 0)
            };
            _countBadge.Paint += delegate(object s, PaintEventArgs e)
            {
                e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
                e.Graphics.Clear(OledTheme.StageBg);
                var rc = new Rectangle(0, S(3), _countBadge.Width - 1, _countBadge.Height - S(6));
                using (var p = OledTheme.CreateRoundedRectPath(rc, rc.Height / 2))
                using (var b = new SolidBrush(OledTheme.AccentSoft))
                    e.Graphics.FillPath(b, p);
                TextRenderer.DrawText(e.Graphics, _countBadge.Text, _countBadge.Font, rc,
                    OledTheme.Accent, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
            };

            _activeOnlyBtn = new OledPillButton
            {
                Text = "Selected Only",
                Size = new Size(S(108), S(32)),
                CornerRadius = S(9),
                Style = PillButtonStyle.Secondary,
                OuterBackColor = OledTheme.StageBg,
                Margin = new Padding(0, 0, S(6), 0)
            };
            _activeOnlyBtn.Click += delegate
            {
                _activeOnly = !_activeOnly;
                _activeOnlyBtn.Active = _activeOnly;
                ApplyFilter();
            };

            rightButtons.Controls.Add(_countBadge);
            rightButtons.Controls.Add(_activeOnlyBtn);

            if (_includeRunningApps)
            {
                var refreshBtn = new OledPillButton
                {
                    Text = "Refresh",
                    IconKind = OledIconKind.Refresh,
                    Size = new Size(S(94), S(32)),
                    CornerRadius = S(9),
                    Style = PillButtonStyle.Secondary,
                    OuterBackColor = OledTheme.StageBg,
                    Margin = new Padding(0)
                };
                refreshBtn.Click += delegate { ReloadEntries(); };
                help.Register(refreshBtn, "Refresh Running Apps",
                    "Re-scans all currently open windows and active Windows audio sessions so you can check or uncheck any running app with one click.",
                    false);
                rightButtons.Controls.Add(refreshBtn);
            }

            help.Register(_filterBox, "Search & Filter",
                "Type any part of an app name, window title, or keyword to quickly narrow down the list below.",
                true);
            help.Register(_activeOnlyBtn, "Selected Only Filter",
                "Toggle between showing only your currently enabled items or the full list including detected running apps.",
                false);

            toolbar.Controls.Add(_filterBox);
            toolbar.Controls.Add(rightButtons);

            // Bottom "Add custom item" rounded pill bar
            var addBar = new Panel
            {
                Dock = DockStyle.Bottom,
                Height = S(44),
                BackColor = OledTheme.StageBg,
                Padding = new Padding(0, S(8), 0, 0)
            };

            _customBox = new OledSearchBox(placeholderAdd, false, OledTheme.StageBg, scale);
            _customBox.Dock = DockStyle.Fill;
            _customBox.EnterPressed += delegate { AddCustomEntry(); };

            var addBtnWrap = new Panel
            {
                Dock = DockStyle.Right,
                Width = S(132),
                Padding = new Padding(S(8), 0, 0, 0),
                BackColor = OledTheme.StageBg
            };
            var addBtn = new OledPillButton
            {
                Text = "+ Add & Enable",
                Dock = DockStyle.Fill,
                CornerRadius = S(10),
                Style = PillButtonStyle.Primary,
                OuterBackColor = OledTheme.StageBg
            };
            addBtn.Click += delegate { AddCustomEntry(); };
            addBtnWrap.Controls.Add(addBtn);

            help.Register(_customBox, "Add Custom Entry",
                _includeRunningApps
                    ? "Enter a Windows process name (for example 'Spotify' or 'vlc'; '.exe' is removed automatically) and press Enter to add and enable it."
                    : "Enter a window title keyword or phrase (case-insensitive) and press Enter to add and enable it.",
                true);
            help.Register(addBtn, "Add & Enable Entry",
                "Adds the typed name to this rule list and checks it immediately. Remember to click Save Changes when finished.",
                false);

            addBar.Controls.Add(_customBox);
            addBar.Controls.Add(addBtnWrap);

            // Rounded card container wrapping owner-drawn list
            var listFrame = new OledRoundedContainer
            {
                Dock = DockStyle.Fill,
                CornerRadius = S(12),
                OuterBackColor = OledTheme.StageBg,
                FillColor = OledTheme.Surface,
                BorderColor = OledTheme.Border,
                ShowTopSpecular = true,
                Padding = new Padding(S(6), S(6), S(6), S(6))
            };

            _listBox = new ListBox
            {
                Dock = DockStyle.Fill,
                DrawMode = DrawMode.OwnerDrawFixed,
                ItemHeight = S(38),
                IntegralHeight = false,
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.TextPrimary,
                BorderStyle = BorderStyle.None,
                Font = new Font(OledTheme.TextFontFamily, 9.2f)
            };
            _listBox.HandleCreated += delegate { NativeApi.ApplyDarkScrollbarTheme(_listBox.Handle); };
            _listBox.DrawItem += OnDrawItem;
            _listBox.MouseMove += OnListMouseMove;
            _listBox.MouseLeave += delegate
            {
                if (_hoveredIndex != -1)
                {
                    _hoveredIndex = -1;
                    _listBox.Invalidate();
                }
            };
            _listBox.MouseClick += OnListMouseClick;
            _listBox.KeyDown += delegate(object s, KeyEventArgs e)
            {
                if (e.KeyCode == Keys.Space && _listBox.SelectedIndex >= 0)
                {
                    e.Handled = true;
                    ToggleItemAt(_listBox.SelectedIndex);
                }
            };

            help.Register(_listBox, "Interactive Rule List",
                _includeRunningApps
                    ? "Click any row to toggle whether this rule applies to that app. Apps with a green 'Running' badge are currently open on your PC. Unchecked items that are not running are removed automatically on Save."
                    : "Click any row to enable or disable that keyword pattern. Unchecked keywords are removed when you click Save Changes.",
                false);

            listFrame.Controls.Add(_listBox);

            var topSpacer = new Panel { Dock = DockStyle.Top, Height = S(2), BackColor = OledTheme.StageBg };

            Controls.Add(listFrame);
            Controls.Add(addBar);
            Controls.Add(toolbar);
            Controls.Add(topSpacer);
            Controls.Add(descCard);

            ReloadEntries();
        }

        private int S(int px) { return _scale(px); }

        private string CleanEntry(string raw)
        {
            if (string.IsNullOrWhiteSpace(raw)) return "";
            string s = raw.Trim();
            if (_includeRunningApps && s.EndsWith(".exe", StringComparison.OrdinalIgnoreCase))
                s = s.Substring(0, s.Length - 4);
            return s.Trim();
        }

        public void SetSelectedItems(List<string> items)
        {
            _selectedSet.Clear();
            _knownEntries.Clear();
            if (items != null)
            {
                foreach (var s in items)
                {
                    string clean = CleanEntry(s);
                    if (!string.IsNullOrEmpty(clean))
                    {
                        _selectedSet.Add(clean);
                        _knownEntries.Add(clean);
                    }
                }
            }
            ReloadEntries();
        }

        private void AddCustomEntry()
        {
            string clean = CleanEntry(_customBox.SearchText);
            if (string.IsNullOrEmpty(clean)) return;
            _selectedSet.Add(clean);
            _knownEntries.Add(clean);
            _customBox.SearchText = "";
            ReloadEntries();
            if (_onChanged != null) _onChanged();
        }

        public void ReloadEntries()
        {
            var runningMap = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
            if (_includeRunningApps)
            {
                foreach (var w in NativeApi.GetVisibleAppWindows())
                {
                    if (string.IsNullOrWhiteSpace(w.ProcessName)) continue;
                    if (!runningMap.ContainsKey(w.ProcessName))
                    {
                        string shortTitle = w.Title.Length > 38 ? w.Title.Substring(0, 38) + "..." : w.Title;
                        runningMap[w.ProcessName] = shortTitle;
                    }
                }
                foreach (var a in NativeApi.GetActiveAudioSessions())
                {
                    if (!a.IsSystemSounds && !string.IsNullOrWhiteSpace(a.ProcessName) && !runningMap.ContainsKey(a.ProcessName))
                        runningMap[a.ProcessName] = "Playing Audio";
                }
            }

            var seen = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
            var list = new List<RuleItem>();

            foreach (var sel in _selectedSet.OrderBy(x => x, StringComparer.OrdinalIgnoreCase))
            {
                if (!seen.Add(sel)) continue;
                string runTitle;
                bool isRun = runningMap.TryGetValue(sel, out runTitle);
                list.Add(new RuleItem { Value = sel, IsRunning = isRun, RunningTitle = runTitle });
            }

            foreach (var known in _knownEntries.OrderBy(x => x, StringComparer.OrdinalIgnoreCase))
            {
                if (!seen.Add(known)) continue;
                string runTitle;
                bool isRun = runningMap.TryGetValue(known, out runTitle);
                list.Add(new RuleItem { Value = known, IsRunning = isRun, RunningTitle = runTitle });
            }

            if (_includeRunningApps)
            {
                foreach (var kv in runningMap.OrderBy(k => k.Key, StringComparer.OrdinalIgnoreCase))
                {
                    if (!seen.Add(kv.Key)) continue;
                    list.Add(new RuleItem { Value = kv.Key, IsRunning = true, RunningTitle = kv.Value });
                }
            }

            _allItems = list;
            ApplyFilter();
        }

        private void ApplyFilter()
        {
            string q = (_filterBox.SearchText ?? "").Trim();
            _visibleItems = new List<RuleItem>();
            foreach (var item in _allItems)
            {
                bool isChecked = _selectedSet.Contains(item.Value);
                if (_activeOnly && !isChecked) continue;
                if (q.Length > 0)
                {
                    bool hitVal = item.Value.IndexOf(q, StringComparison.OrdinalIgnoreCase) >= 0;
                    bool hitTitle = item.RunningTitle != null && item.RunningTitle.IndexOf(q, StringComparison.OrdinalIgnoreCase) >= 0;
                    if (!hitVal && !hitTitle) continue;
                }
                _visibleItems.Add(item);
            }

            _listBox.BeginUpdate();
            _listBox.Items.Clear();
            for (int i = 0; i < _visibleItems.Count; i++)
                _listBox.Items.Add(_visibleItems[i]);
            _listBox.EndUpdate();

            _countBadge.Text = _selectedSet.Count == 1 ? "1 active" : (_selectedSet.Count + " active");
            _countBadge.Invalidate();
        }

        private void OnListMouseMove(object sender, MouseEventArgs e)
        {
            int idx = _listBox.IndexFromPoint(e.Location);
            if (idx != _hoveredIndex)
            {
                _hoveredIndex = idx;
                _listBox.Cursor = idx >= 0 ? Cursors.Hand : Cursors.Default;
                _listBox.Invalidate();
            }
        }

        private void OnListMouseClick(object sender, MouseEventArgs e)
        {
            int idx = _listBox.IndexFromPoint(e.Location);
            if (idx >= 0) ToggleItemAt(idx);
        }

        private void ToggleItemAt(int index)
        {
            if (index < 0 || index >= _visibleItems.Count) return;
            var item = _visibleItems[index];
            if (_selectedSet.Contains(item.Value))
                _selectedSet.Remove(item.Value);
            else
                _selectedSet.Add(item.Value);

            _countBadge.Text = _selectedSet.Count == 1 ? "1 active" : (_selectedSet.Count + " active");
            _countBadge.Invalidate();
            _listBox.Invalidate(_listBox.GetItemRectangle(index));
            if (_onChanged != null) _onChanged();
        }

        private void OnDrawItem(object sender, DrawItemEventArgs e)
        {
            if (e.Index < 0 || e.Index >= _visibleItems.Count) return;
            var item = _visibleItems[e.Index];
            bool isChecked = _selectedSet.Contains(item.Value);
            bool isHover = (e.Index == _hoveredIndex);

            var g = e.Graphics;
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;

            using (var bgBrush = new SolidBrush(OledTheme.Surface))
                g.FillRectangle(bgBrush, e.Bounds);

            if (isHover)
            {
                var pill = new Rectangle(e.Bounds.X + S(2), e.Bounds.Y + S(2), e.Bounds.Width - S(4), e.Bounds.Height - S(4));
                using (var pp = OledTheme.CreateRoundedRectPath(pill, S(8)))
                using (var pb = new SolidBrush(OledTheme.SurfaceHover))
                    g.FillPath(pb, pp);
            }
            else
            {
                using (var divPen = new Pen(OledTheme.BorderSubtle, 1f))
                    g.DrawLine(divPen, e.Bounds.X + S(12), e.Bounds.Bottom - 1, e.Bounds.Right - S(12), e.Bounds.Bottom - 1);
            }

            // Rounded modern checkbox
            int boxSize = S(18);
            var boxRect = new Rectangle(
                e.Bounds.X + S(12),
                e.Bounds.Y + (e.Bounds.Height - boxSize) / 2,
                boxSize,
                boxSize);

            using (var boxPath = OledTheme.CreateRoundedRectPath(boxRect, S(5)))
            {
                if (isChecked)
                {
                    using (var fill = new SolidBrush(OledTheme.Accent))
                        g.FillPath(fill, boxPath);
                    OledVectors.DrawIcon(g, OledIconKind.Check,
                        new Rectangle(boxRect.X + S(2), boxRect.Y + S(2), boxRect.Width - S(4), boxRect.Height - S(4)),
                        OledTheme.PureBlack, Math.Max(2f, S(2)));
                }
                else
                {
                    using (var fill = new SolidBrush(OledTheme.SurfaceElevated))
                    using (var border = new Pen(isHover ? OledTheme.TextSecondary : OledTheme.BorderHighlight, 1.2f))
                    {
                        g.FillPath(fill, boxPath);
                        g.DrawPath(border, boxPath);
                    }
                }
            }

            // Right-side "Running" pill + window title
            int rightLimit = e.Bounds.Right - S(12);
            if (item.IsRunning)
            {
                using (var badgeFont = new Font(OledTheme.TextFontFamily, 7.8f, FontStyle.Bold))
                using (var titleFont = new Font(OledTheme.TextFontFamily, 8.2f, FontStyle.Regular))
                {
                    string badgeText = "Running";
                    Size badgeSz = TextRenderer.MeasureText(badgeText, badgeFont);
                    int pillW = badgeSz.Width + S(16);
                    int pillH = S(21);
                    var pillRect = new Rectangle(rightLimit - pillW, e.Bounds.Y + (e.Bounds.Height - pillH) / 2, pillW, pillH);

                    using (var pillPath = OledTheme.CreateRoundedRectPath(pillRect, pillH / 2))
                    using (var pillBg = new SolidBrush(OledTheme.SuccessSoft))
                    using (var dotBrush = new SolidBrush(OledTheme.Success))
                    {
                        g.FillPath(pillBg, pillPath);
                        int dotSz = S(6);
                        g.FillEllipse(dotBrush, pillRect.X + S(7), pillRect.Y + (pillH - dotSz) / 2, dotSz, dotSz);
                    }
                    var badgeTextRect = new Rectangle(pillRect.X + S(14), pillRect.Y, pillRect.Width - S(16), pillRect.Height);
                    TextRenderer.DrawText(g, badgeText, badgeFont, badgeTextRect,
                        OledTheme.Success, TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.NoPadding);

                    rightLimit = pillRect.Left - S(10);

                    if (!string.IsNullOrEmpty(item.RunningTitle))
                    {
                        int availTitleW = Math.Min(S(210), Math.Max(0, rightLimit - (boxRect.Right + S(160))));
                        if (availTitleW > S(50))
                        {
                            var winRect = new Rectangle(rightLimit - availTitleW, e.Bounds.Y, availTitleW, e.Bounds.Height);
                            TextRenderer.DrawText(g, item.RunningTitle, titleFont, winRect,
                                OledTheme.TextMuted,
                                TextFormatFlags.VerticalCenter | TextFormatFlags.Right | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix);
                            rightLimit = winRect.Left - S(10);
                        }
                    }
                }
            }

            int textX = boxRect.Right + S(12);
            var labelRect = new Rectangle(textX, e.Bounds.Y, Math.Max(40, rightLimit - textX), e.Bounds.Height);
            using (var nameFont = new Font(OledTheme.TextFontFamily, 9.3f, isChecked ? FontStyle.Bold : FontStyle.Regular))
            {
                TextRenderer.DrawText(g, item.Value, nameFont, labelRect,
                    isChecked ? OledTheme.TextPrimary : OledTheme.TextSecondary,
                    TextFormatFlags.VerticalCenter | TextFormatFlags.Left | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix);
            }
        }

        public List<string> GetSelectedItems()
        {
            return _selectedSet.OrderBy(x => x, StringComparer.OrdinalIgnoreCase).ToList();
        }
    }

    // =========================================================================
    // Apple Music x Discord x Spotify Pure-Black OLED Settings Window
    // =========================================================================
    // Visual architecture:
    //   - Outer pure #000000 OLED canvas with Spotify-style 10px pure-black gutters
    //   - Left floating rounded Apple Music sidebar (brand + global search pill +
    //     vector-icon nav pills with Discord active indicator + shield status card)
    //   - Right floating rounded stage with moody per-page atmospheric top glow,
    //     Apple Music hero header + live "Now Protecting" capsule with scrubber bar,
    //     rounded Discord setting cards with inset hover pills, instant hover
    //     explainer card + dark floating tooltips, and Discord unsaved-changes bar.
    internal sealed class SettingsForm : Form
    {
        private sealed class SearchEntry
        {
            public string Title;
            public string Subtitle;
            public string Explanation;
            public int PageIndex;
            public string PageName;
            public SettingRowCard TargetRow;
            public Panel ScrollHost;
        }

        private readonly MonitorEngine _engine;
        private readonly float _dpiScale;
        private readonly HoverHelpManager _help;
        private AppConfig _working;
        private bool _taskbarAutoHide;
        private bool _isDirty;
        private bool _loadingUi;

        // Cached fonts (disposed cleanly on Form dispose)
        private readonly Font _navFontRegular;
        private readonly Font _navFontBold;
        private readonly Font _badgeFont;
        private readonly Font _heroTitleFont;
        private readonly Font _heroSubFont;
        private readonly Font _footerFontRegular;
        private readonly Font _footerFontBold;

        // Floating main surfaces & header elements
        private readonly OledRoundedContainer _stagePane;
        private readonly Panel _heroHeader;
        private readonly NowProtectingCapsule _nowCapsule;
        private readonly OledSearchBox _globalSearchBox;
        private readonly List<OledNavPill> _navPills = new List<OledNavPill>();
        private readonly List<Panel> _pages = new List<Panel>();
        private readonly List<SearchEntry> _searchIndex = new List<SearchEntry>();
        private Panel _searchResultsPage;
        private Panel _searchResultsStack;
        private bool _inSearchMode;

        private string _heroTitleText = "";
        private string _heroSubtitleText = "";
        private readonly string[] _pageTitles = new string[]
        {
            "Protection & Timer",
            "Smart Exemptions",
            "App Rules",
            "Media & Browsers",
            "System & Logging",
            "Live Diagnostics"
        };
        private readonly string[] _pageSubtitles = new string[]
        {
            "Control idle timeout, Windows taskbar auto-hide, and background sweep timing.",
            "Choose which active videos, games, calls, and recording sessions pause OLED minimization.",
            "Visually select running or installed apps for every protection rule — no JSON editing.",
            "Customize music browser tabs, web browsers, dedicated video players, and screen-share banners.",
            "Manage system tray visibility, activity logging, and quick maintenance shortcuts.",
            "Inspect real-time idle progress, active exemptions, and visible windows on this PC."
        };
        private int _activePageIndex = -1;

        // Hover Explainer & Discord-style Unsaved Changes Footer
        private readonly Label _hoverTitleLbl;
        private readonly Label _hoverBodyLbl;
        private readonly OledRoundedContainer _footerBar;
        private readonly Label _footerStatusLbl;
        private readonly OledPillButton _saveBtn;
        private readonly OledPillButton _cancelBtn;
        private readonly Label _sidebarSummaryTitle;
        private readonly Label _sidebarSummarySub;

        // Page 0: Protection & Timer
        private OledSlider _idleSlider;
        private Label _idleValuePill;
        private OledSegmentedControl _idlePresetSeg;
        private readonly int[] _idlePresets = new int[] { 2, 5, 10, 15, 30 };
        private OledToggleSwitch _swTaskbar;
        private OledSlider _pollSlider;
        private Label _pollValuePill;
        private OledSlider _cooldownSlider;
        private Label _cooldownValuePill;

        // Page 1: Smart Exemptions
        private OledToggleSwitch _swAudioPlayback;
        private OledToggleSwitch _swRequireVisibleAudio;
        private OledToggleSwitch _swSilentFullscreenVideo;
        private OledSegmentedControl _audioSensSeg;
        private readonly double[] _audioSensValues = new double[] { 0.0005, 0.001, 0.005, 0.02 };
        private OledToggleSwitch _swD3DFullscreen;
        private OledToggleSwitch _swXInput;
        private OledToggleSwitch _swDirectInput;
        private OledToggleSwitch _swWebcam;
        private OledToggleSwitch _swMicrophone;
        private OledToggleSwitch _swRecordingShare;
        private OledToggleSwitch _swPresentationMode;
        private OledToggleSwitch _swDisplayRequired;

        // Page 2: App Rules
        private AppRulePicker _pickerNeverBlock;
        private AppRulePicker _pickerMusicApps;
        private AppRulePicker _pickerRecordingApps;
        private AppRulePicker _pickerNeverMinimize;
        private AppRulePicker _pickerMicUtilities;
        private AppRulePicker _pickerExemptFg;
        private OledSegmentedControl _appSubSeg;
        private readonly List<AppRulePicker> _appSubPickers = new List<AppRulePicker>();
        private readonly string[] _appSubTitles = new string[]
        {
            "Never Block", "Music Apps", "Recording", "Never Minimize", "Mic Utilities", "Focused Exempt"
        };

        // Page 3: Media & Browsers
        private AppRulePicker _pickerMusicKeywords;
        private AppRulePicker _pickerBrowsers;
        private AppRulePicker _pickerVideoPlayers;
        private AppRulePicker _pickerScreenSharePatterns;
        private OledSegmentedControl _mediaSubSeg;
        private readonly List<AppRulePicker> _mediaSubPickers = new List<AppRulePicker>();
        private readonly string[] _mediaSubTitles = new string[]
        {
            "Music Tabs", "Browsers", "Video Players", "Screen Share"
        };

        // Page 4: System & Logging
        private OledToggleSwitch _swTrayIcon;
        private OledToggleSwitch _swLogEnabled;
        private OledSegmentedControl _logSizeSeg;
        private readonly int[] _logSizeValues = new int[] { 128, 256, 512, 1024, 2048 };

        // Page 5: Live Diagnostics
        private readonly System.Windows.Forms.Timer _diagTimer;
        private Label _diagStateVal;
        private Label _diagIdleVal;
        private Panel _diagIdleBarFill;
        private Panel _diagIdleBarTrack;
        private Label _diagTaskbarVal;
        private Label _diagExemptVal;
        private Label _diagFgVal;
        private Label _diagWindowsVal;
        private Label _diagWouldMinVal;
        private Label _diagWindowsListVal;

        public SettingsForm(MonitorEngine engine, Icon appIcon)
        {
            _engine = engine;
            _engine.LoadConfigIfChanged();
            _working = _engine.Config.Clone();
            _taskbarAutoHide = NativeApi.GetTaskbarAutoHide();

            using (Graphics g = Graphics.FromHwnd(IntPtr.Zero))
                _dpiScale = Math.Max(1.0f, g.DpiX / 96f);

            AutoScaleMode = AutoScaleMode.None;
            DoubleBuffered = true;
            KeyPreview = true;
            Text = "StillGuard — OLED Panel Protection";
            Size = new Size(S(1040), S(720));
            MinimumSize = new Size(S(900), S(620));
            StartPosition = FormStartPosition.CenterScreen;
            BackColor = OledTheme.PureBlack;
            ForeColor = OledTheme.TextPrimary;
            Font = new Font(OledTheme.TextFontFamily, 9f);
            Padding = new Padding(S(10));
            if (appIcon != null) Icon = appIcon;

            Action applyDarkChrome = delegate
            {
                if (IsHandleCreated)
                {
                    NativeApi.ApplyDarkTitleBar(Handle);
                    NativeApi.ApplyDarkScrollbarTheme(Handle);
                }
            };
            HandleCreated += delegate { applyDarkChrome(); };
            Load += delegate { applyDarkChrome(); };

            _help = new HoverHelpManager(UpdateHoverExplainer, S);
            _navFontRegular = new Font(OledTheme.TextFontFamily, 9.2f, FontStyle.Regular);
            _navFontBold = new Font(OledTheme.TextFontFamily, 9.2f, FontStyle.Bold);
            _badgeFont = new Font(OledTheme.TextFontFamily, 7.6f, FontStyle.Bold);
            _heroTitleFont = new Font(OledTheme.DisplayFontFamily, 17f, FontStyle.Bold);
            _heroSubFont = new Font(OledTheme.TextFontFamily, 8.9f, FontStyle.Regular);
            _footerFontRegular = new Font(OledTheme.TextFontFamily, 8.6f, FontStyle.Regular);
            _footerFontBold = new Font(OledTheme.TextFontFamily, 8.7f, FontStyle.Bold);

            // -----------------------------------------------------------------
            // 1. Left Floating Rounded Sidebar (Apple Music x Spotify)
            // -----------------------------------------------------------------
            var sidebarPane = new OledRoundedContainer
            {
                Dock = DockStyle.Left,
                Width = S(244),
                CornerRadius = S(14),
                OuterBackColor = OledTheme.PureBlack,
                FillColor = OledTheme.SidebarBg,
                BorderColor = OledTheme.Border,
                ShowTopSpecular = true,
                Padding = new Padding(S(14), S(16), S(14), S(14))
            };

            // Brand header with custom anti-aliased shield icon
            var brandPanel = new Panel
            {
                Dock = DockStyle.Top,
                Height = S(52),
                BackColor = OledTheme.SidebarBg
            };
            var brandIconBox = new Panel
            {
                Location = new Point(S(2), S(6)),
                Size = new Size(S(34), S(34)),
                BackColor = OledTheme.SidebarBg
            };
            brandIconBox.Paint += delegate(object s, PaintEventArgs e)
            {
                e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
                e.Graphics.Clear(OledTheme.SidebarBg);
                var r = new Rectangle(0, 0, brandIconBox.Width - 1, brandIconBox.Height - 1);
                using (var p = OledTheme.CreateRoundedRectPath(r, S(10)))
                using (var bg = new SolidBrush(OledTheme.AccentSoft))
                using (var border = new Pen(OledTheme.AccentDark, 1f))
                {
                    e.Graphics.FillPath(bg, p);
                    e.Graphics.DrawPath(border, p);
                }
                OledVectors.DrawIcon(e.Graphics, OledIconKind.Shield,
                    new Rectangle(S(7), S(7), brandIconBox.Width - S(14), brandIconBox.Height - S(14)),
                    OledTheme.Accent, 1.8f);
            };
            var brandTitle = new Label
            {
                Text = "StillGuard",
                Location = new Point(S(44), S(3)),
                AutoSize = true,
                BackColor = OledTheme.SidebarBg,
                ForeColor = OledTheme.TextPrimary,
                Font = new Font(OledTheme.DisplayFontFamily, 12.5f, FontStyle.Bold)
            };
            var brandSub = new Label
            {
                Text = "OLED Panel Protection",
                Location = new Point(S(45), S(26)),
                AutoSize = true,
                BackColor = OledTheme.SidebarBg,
                ForeColor = OledTheme.TextMuted,
                Font = new Font(OledTheme.TextFontFamily, 8f)
            };
            brandPanel.Controls.Add(brandIconBox);
            brandPanel.Controls.Add(brandTitle);
            brandPanel.Controls.Add(brandSub);

            // Apple Music-style top-left Global Settings Search Pill
            var searchHost = new Panel
            {
                Dock = DockStyle.Top,
                Height = S(44),
                BackColor = OledTheme.SidebarBg,
                Padding = new Padding(0, S(6), 0, S(6))
            };
            _globalSearchBox = new OledSearchBox("Search settings...", true, OledTheme.SidebarBg, S);
            _globalSearchBox.Dock = DockStyle.Fill;
            _globalSearchBox.SearchTextChanged += delegate { OnGlobalSearchChanged(); };
            _help.Register(_globalSearchBox, "Quick Settings Search",
                "Type any keyword (such as 'Discord', 'taskbar', 'controller', 'webcam', or 'OBS') to instantly find and jump to any StillGuard setting.",
                true);
            searchHost.Controls.Add(_globalSearchBox);

            // Sidebar bottom OLED Shield summary card
            var sidebarFooterCard = new OledRoundedContainer
            {
                Dock = DockStyle.Bottom,
                Height = S(58),
                CornerRadius = S(11),
                OuterBackColor = OledTheme.SidebarBg,
                FillColor = OledTheme.Surface,
                BorderColor = OledTheme.BorderSubtle,
                ShowTopSpecular = true,
                Padding = new Padding(S(12), S(9), S(12), S(9))
            };
            _sidebarSummaryTitle = new Label
            {
                Text = "OLED Guard Ready",
                Location = new Point(S(12), S(9)),
                Size = new Size(S(190), S(19)),
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.Accent,
                Font = new Font(OledTheme.TextFontFamily, 8.6f, FontStyle.Bold),
                AutoEllipsis = true
            };
            _sidebarSummarySub = new Label
            {
                Text = "5 min idle • Taskbar auto-hide",
                Location = new Point(S(12), S(29)),
                Size = new Size(S(190), S(18)),
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.TextMuted,
                Font = new Font(OledTheme.TextFontFamily, 8f),
                AutoEllipsis = true
            };
            sidebarFooterCard.Controls.Add(_sidebarSummaryTitle);
            sidebarFooterCard.Controls.Add(_sidebarSummarySub);
            _help.Register(sidebarFooterCard, "Active OLED Protection Profile",
                "Quick summary of your current StillGuard idle timeout and Windows taskbar auto-hide configuration.",
                true);

            // Sidebar navigation pills
            var navFlow = new FlowLayoutPanel
            {
                Dock = DockStyle.Fill,
                FlowDirection = FlowDirection.TopDown,
                WrapContents = false,
                AutoScroll = true,
                BackColor = OledTheme.SidebarBg,
                Padding = new Padding(0, S(4), 0, S(4))
            };
            navFlow.HandleCreated += delegate { NativeApi.ApplyDarkScrollbarTheme(navFlow.Handle); };

            AddNavSectionHeader(navFlow, "GENERAL");
            AddNavItem(navFlow, 0, "Protection & Timer", OledIconKind.Shield,
                "Set how quickly StillGuard protects your OLED screen, toggle Windows taskbar auto-hide, and tune background check timing.");
            AddNavItem(navFlow, 1, "Smart Exemptions", OledIconKind.Sparkles,
                "Control which activities (videos with audio, games, controllers, calls, recording) automatically pause OLED minimization.");

            AddNavSectionHeader(navFlow, "APPS & RULES");
            AddNavItem(navFlow, 2, "App Rules", OledIconKind.AppsGrid,
                "Visually pick running or installed apps for Never Block, Music Apps, Recording, Never Minimize, Mic Utilities, and Focused Exemptions.");
            AddNavItem(navFlow, 3, "Media & Browsers", OledIconKind.MediaPlay,
                "Customize music browser tab keywords, recognized web browsers, dedicated video players, and screen-share window patterns.");

            AddNavSectionHeader(navFlow, "SYSTEM");
            AddNavItem(navFlow, 4, "System & Logging", OledIconKind.Gear,
                "Manage tray icon visibility, diagnostic log file rotation, and quick utilities like opening the log or restoring defaults.");
            AddNavItem(navFlow, 5, "Live Diagnostics", OledIconKind.Pulse,
                "Inspect live idle countdown, active exemption reasons, foreground window detection, and visible windows right now.");

            sidebarPane.Controls.Add(navFlow);
            sidebarPane.Controls.Add(searchHost);
            sidebarPane.Controls.Add(brandPanel);
            sidebarPane.Controls.Add(sidebarFooterCard);

            // Pure-black Spotify gutter between floating sidebar and main stage
            var gutter = new Panel
            {
                Dock = DockStyle.Left,
                Width = S(10),
                BackColor = OledTheme.PureBlack
            };

            // -----------------------------------------------------------------
            // 2. Right Floating Rounded Main Stage (Apple Music x Spotify x Discord)
            // -----------------------------------------------------------------
            _stagePane = new OledRoundedContainer
            {
                Dock = DockStyle.Fill,
                CornerRadius = S(14),
                OuterBackColor = OledTheme.PureBlack,
                FillColor = OledTheme.StageBg,
                BorderColor = OledTheme.Border,
                ShowTopSpecular = true,
                UseHeaderGlow = true,
                HeaderGlowColor = OledTheme.PageHeaderGlows[0],
                HeaderGlowHeight = S(115),
                Padding = new Padding(S(24), S(16), S(24), S(14))
            };

            // Hero Header: Apple Music airy title painted directly onto atmospheric gradient + "Now Protecting" capsule
            _heroHeader = new Panel
            {
                Dock = DockStyle.Top,
                Height = S(78),
                BackColor = OledTheme.StageBg
            };

            _nowCapsule = new NowProtectingCapsule(
                S,
                delegate { ToggleManualPauseFromUi(); },
                delegate { TriggerMinimizeNowFromUi(); });
            _nowCapsule.Anchor = AnchorStyles.Top | AnchorStyles.Right;
            _nowCapsule.Location = new Point(_heroHeader.Width - _nowCapsule.Width, S(10));
            _help.Register(_nowCapsule, "Live Protection Capsule",
                "Shows StillGuard's live OLED monitoring status and idle scrubber bar in real time. Use the quick buttons to pause for 1 hour or minimize open windows immediately.",
                false);
            _help.Register(_nowCapsule.PauseButton, "Pause / Resume Protection",
                "Temporarily pauses OLED auto-minimization for 1 hour (or resumes immediately if currently paused).",
                false);
            _help.Register(_nowCapsule.MinimizeButton, "Minimize All Windows Now",
                "Immediately sweeps and minimizes open windows (excluding your Never Minimize list) to test OLED desktop protection.",
                false);

            _heroHeader.Paint += delegate(object s, PaintEventArgs e)
            {
                if (_heroHeader.Width <= 4 || _heroHeader.Height <= 4) return;
                using (var grad = new LinearGradientBrush(
                    new Rectangle(0, 0, _heroHeader.Width, _heroHeader.Height),
                    _stagePane.HeaderGlowColor, OledTheme.StageBg, LinearGradientMode.Vertical))
                {
                    e.Graphics.FillRectangle(grad, 0, 0, _heroHeader.Width, _heroHeader.Height);
                }
                int textW = Math.Max(S(180), _nowCapsule.Left - S(16));
                var titleRect = new Rectangle(0, S(6), textW, S(34));
                var subRect = new Rectangle(S(1), S(42), textW, S(22));
                TextRenderer.DrawText(e.Graphics, _heroTitleText, _heroTitleFont, titleRect,
                    OledTheme.TextPrimary, TextFormatFlags.Left | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix);
                TextRenderer.DrawText(e.Graphics, _heroSubtitleText, _heroSubFont, subRect,
                    OledTheme.TextSecondary, TextFormatFlags.Left | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix);
                using (var line = new Pen(OledTheme.BorderSubtle, 1f))
                    e.Graphics.DrawLine(line, 0, _heroHeader.Height - 1, _heroHeader.Width, _heroHeader.Height - 1);
            };
            _heroHeader.SizeChanged += delegate
            {
                _nowCapsule.Location = new Point(Math.Max(S(240), _heroHeader.Width - _nowCapsule.Width), S(10));
                _heroHeader.Invalidate();
            };
            _heroHeader.Controls.Add(_nowCapsule);

            // Instant Hover Explainer Pill Card (above footer)
            var hoverSpacer = new Panel { Dock = DockStyle.Bottom, Height = S(8), BackColor = OledTheme.StageBg };
            var hoverCard = new OledRoundedContainer
            {
                Dock = DockStyle.Bottom,
                Height = S(56),
                CornerRadius = S(11),
                OuterBackColor = OledTheme.StageBg,
                FillColor = Color.FromArgb(16, 20, 29),
                BorderColor = OledTheme.Border,
                ShowTopSpecular = false,
                Padding = new Padding(S(16), S(8), S(16), S(8))
            };
            var hoverAccentDot = new Panel
            {
                Location = new Point(S(14), S(13)),
                Size = new Size(S(7), S(7)),
                BackColor = Color.FromArgb(16, 20, 29)
            };
            hoverAccentDot.Paint += delegate(object s, PaintEventArgs e)
            {
                e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
                e.Graphics.Clear(Color.FromArgb(16, 20, 29));
                using (var b = new SolidBrush(OledTheme.Accent))
                    e.Graphics.FillEllipse(b, 0, 0, hoverAccentDot.Width - 1, hoverAccentDot.Height - 1);
            };
            _hoverTitleLbl = new Label
            {
                Text = "HOVER ANY SETTING FOR DETAILS",
                Location = new Point(S(27), S(8)),
                Size = new Size(S(640), S(17)),
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                BackColor = Color.FromArgb(16, 20, 29),
                ForeColor = OledTheme.Accent,
                Font = new Font(OledTheme.TextFontFamily, 8.1f, FontStyle.Bold),
                AutoEllipsis = true
            };
            _hoverBodyLbl = new Label
            {
                Text = "Move your cursor over any switch, slider, segmented preset, or rule to see a plain-English explanation of what it does.",
                Location = new Point(S(14), S(27)),
                Size = new Size(S(660), S(20)),
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                BackColor = Color.FromArgb(16, 20, 29),
                ForeColor = OledTheme.TextSecondary,
                Font = new Font(OledTheme.TextFontFamily, 8.4f),
                AutoEllipsis = true
            };
            hoverCard.SizeChanged += delegate
            {
                _hoverTitleLbl.Width = Math.Max(S(160), hoverCard.Width - S(42));
                _hoverBodyLbl.Width = Math.Max(S(160), hoverCard.Width - S(28));
            };
            hoverCard.Controls.Add(hoverAccentDot);
            hoverCard.Controls.Add(_hoverTitleLbl);
            hoverCard.Controls.Add(_hoverBodyLbl);

            // Discord-style Floating Unsaved Changes / Action Footer Pill
            var footerSpacer = new Panel { Dock = DockStyle.Bottom, Height = S(8), BackColor = OledTheme.StageBg };
            _footerBar = new OledRoundedContainer
            {
                Dock = DockStyle.Bottom,
                Height = S(54),
                CornerRadius = S(12),
                OuterBackColor = OledTheme.StageBg,
                FillColor = OledTheme.Surface,
                BorderColor = OledTheme.Border,
                ShowTopSpecular = true,
                Padding = new Padding(S(14), S(10), S(14), S(10))
            };

            var resetBtn = new OledPillButton
            {
                Text = "Reset Defaults",
                IconKind = OledIconKind.Reset,
                Dock = DockStyle.Left,
                Width = S(132),
                CornerRadius = S(9),
                Style = PillButtonStyle.Danger,
                OuterBackColor = OledTheme.Surface
            };
            resetBtn.Click += delegate { OnResetDefaultsClick(); };
            _help.Register(resetBtn, "Reset to Recommended Defaults",
                "Loads StillGuard's OLED-safe defaults (5-minute timeout, Discord never blocks, music apps minimize). Changes are only committed when you click Save Changes.",
                false);

            _footerStatusLbl = new Label
            {
                Text = "All changes saved  •  Hot-reloads live",
                Location = new Point(S(158), S(17)),
                Size = new Size(S(260), S(20)),
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.TextMuted,
                Font = new Font(OledTheme.TextFontFamily, 8.6f, FontStyle.Regular),
                AutoEllipsis = true
            };

            var rightActions = new FlowLayoutPanel
            {
                Dock = DockStyle.Right,
                AutoSize = true,
                AutoSizeMode = AutoSizeMode.GrowAndShrink,
                WrapContents = false,
                BackColor = OledTheme.Surface,
                Padding = new Padding(0)
            };

            _cancelBtn = new OledPillButton
            {
                Text = "Close",
                Size = new Size(S(92), S(34)),
                CornerRadius = S(9),
                Style = PillButtonStyle.Secondary,
                OuterBackColor = OledTheme.Surface,
                Margin = new Padding(0, 0, S(8), 0)
            };
            _cancelBtn.Click += delegate { Close(); };
            _help.Register(_cancelBtn, "Close / Cancel (Esc)",
                "Closes the Settings window without saving any unsaved edits.",
                false);

            _saveBtn = new OledPillButton
            {
                Text = "Save Changes",
                IconKind = OledIconKind.Check,
                Size = new Size(S(136), S(34)),
                CornerRadius = S(9),
                Style = PillButtonStyle.Primary,
                OuterBackColor = OledTheme.Surface,
                Margin = new Padding(0)
            };
            _saveBtn.Click += delegate { OnSaveClick(); };
            _help.Register(_saveBtn, "Save & Apply Changes (Ctrl+S)",
                "Saves all changes to config.json, applies Windows taskbar auto-hide immediately, and hot-reloads the running StillGuard tray monitor without restarting.",
                false);

            rightActions.Controls.Add(_cancelBtn);
            rightActions.Controls.Add(_saveBtn);

            _footerBar.Controls.Add(_footerStatusLbl);
            _footerBar.Controls.Add(resetBtn);
            _footerBar.Controls.Add(rightActions);

            // Main page host
            var contentHost = new Panel
            {
                Dock = DockStyle.Fill,
                BackColor = OledTheme.StageBg,
                Padding = new Padding(0, S(12), 0, S(2))
            };

            _pages.Add(BuildProtectionTimerPage());
            _pages.Add(BuildSmartExemptionsPage());
            _pages.Add(BuildAppRulesPage());
            _pages.Add(BuildMediaBrowsersPage());
            _pages.Add(BuildSystemLoggingPage());
            _pages.Add(BuildLiveDiagnosticsPage());
            _searchResultsPage = BuildSearchResultsPage();

            for (int i = 0; i < _pages.Count; i++)
            {
                _pages[i].Dock = DockStyle.Fill;
                _pages[i].Visible = false;
                contentHost.Controls.Add(_pages[i]);
            }
            _searchResultsPage.Dock = DockStyle.Fill;
            _searchResultsPage.Visible = false;
            contentHost.Controls.Add(_searchResultsPage);

            _stagePane.Controls.Add(contentHost);
            _stagePane.Controls.Add(_heroHeader);
            _stagePane.Controls.Add(hoverSpacer);
            _stagePane.Controls.Add(hoverCard);
            _stagePane.Controls.Add(footerSpacer);
            _stagePane.Controls.Add(_footerBar);

            Controls.Add(_stagePane);
            Controls.Add(gutter);
            Controls.Add(sidebarPane);

            SyncControlsFromConfig();
            SelectPage(0);

            _diagTimer = new System.Windows.Forms.Timer { Interval = 2000 };
            _diagTimer.Tick += delegate { RefreshLiveStatus(); };
            _diagTimer.Start();
            RefreshLiveStatus();

            KeyDown += delegate(object s, KeyEventArgs e)
            {
                if (e.Control && e.KeyCode == Keys.S)
                {
                    e.Handled = true;
                    e.SuppressKeyPress = true;
                    OnSaveClick();
                }
                else if (e.KeyCode == Keys.Escape)
                {
                    if (_inSearchMode)
                    {
                        _globalSearchBox.SearchText = "";
                        e.Handled = true;
                        return;
                    }
                    e.Handled = true;
                    Close();
                }
            };

            FormClosing += OnFormClosingCheckDirty;
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                if (_diagTimer != null)
                {
                    _diagTimer.Stop();
                    _diagTimer.Dispose();
                }
                if (_help != null) _help.Dispose();
                if (_navFontRegular != null) _navFontRegular.Dispose();
                if (_navFontBold != null) _navFontBold.Dispose();
                if (_badgeFont != null) _badgeFont.Dispose();
                if (_heroTitleFont != null) _heroTitleFont.Dispose();
                if (_heroSubFont != null) _heroSubFont.Dispose();
                if (_footerFontRegular != null) _footerFontRegular.Dispose();
                if (_footerFontBold != null) _footerFontBold.Dispose();
            }
            base.Dispose(disposing);
        }

        private int S(int px) { return (int)Math.Round(px * _dpiScale); }

        private static Color BlendColor(Color a, Color b, double t)
        {
            if (t < 0.0) t = 0.0;
            if (t > 1.0) t = 1.0;
            int r = (int)Math.Round(a.R + (b.R - a.R) * t);
            int g = (int)Math.Round(a.G + (b.G - a.G) * t);
            int bl = (int)Math.Round(a.B + (b.B - a.B) * t);
            return Color.FromArgb(r, g, bl);
        }

        private void ApplyHeroHeader(string title, string subtitle, Color glowColor)
        {
            _heroTitleText = title;
            _heroSubtitleText = subtitle;
            _stagePane.HeaderGlowColor = glowColor;

            double topT = _heroHeader.Height > 0 ? (_nowCapsule.Top / (double)_heroHeader.Height) : 0.13;
            double botT = _heroHeader.Height > 0 ? (_nowCapsule.Bottom / (double)_heroHeader.Height) : 0.77;
            _nowCapsule.GradientTopColor = BlendColor(glowColor, OledTheme.StageBg, topT);
            _nowCapsule.GradientBottomColor = BlendColor(glowColor, OledTheme.StageBg, botT);

            _heroHeader.Invalidate();
            _nowCapsule.Invalidate();
            _stagePane.Invalidate();
        }

        private void UpdateHoverExplainer(string title, string body)
        {
            if (string.IsNullOrWhiteSpace(title)) return;
            _hoverTitleLbl.Text = title.ToUpperInvariant();
            _hoverBodyLbl.Text = body ?? "";
        }

        private void MarkDirty()
        {
            if (_loadingUi) return;
            UpdateSidebarSummary();
            if (!_isDirty)
            {
                _isDirty = true;
                _footerBar.BorderColor = OledTheme.Warning;
                _footerBar.Invalidate();
                _footerStatusLbl.Text = "Careful — you have unsaved changes!";
                _footerStatusLbl.ForeColor = OledTheme.Warning;
                _footerStatusLbl.Font = _footerFontBold;
                _cancelBtn.Text = "Discard";
                _cancelBtn.Invalidate();
            }
        }

        private void ClearDirtyUi()
        {
            _isDirty = false;
            _footerBar.BorderColor = OledTheme.Border;
            _footerBar.Invalidate();
            _footerStatusLbl.Text = "All changes saved  •  Hot-reloads live";
            _footerStatusLbl.ForeColor = OledTheme.TextMuted;
            _footerStatusLbl.Font = _footerFontRegular;
            _cancelBtn.Text = "Close";
            _cancelBtn.Invalidate();
        }

        private void UpdateSidebarSummary()
        {
            int mins = Math.Max(1, (int)Math.Round(_working.idleTimeoutSeconds / 60.0));
            _sidebarSummaryTitle.Text = _engine.IsManualPaused ? "OLED Guard Paused" : "OLED Guard Active";
            _sidebarSummaryTitle.ForeColor = _engine.IsManualPaused ? OledTheme.Warning : OledTheme.Accent;
            _sidebarSummarySub.Text = string.Format("{0} min idle  •  Taskbar {1}",
                mins, _taskbarAutoHide ? "Auto-Hide" : "Always On");

            if (_navPills.Count >= 4)
            {
                int appRulesTotal =
                    (_working.neverBlockProcesses != null ? _working.neverBlockProcesses.Count : 0) +
                    (_working.ignoreAudioFromProcesses != null ? _working.ignoreAudioFromProcesses.Count : 0) +
                    (_working.captureRecordingProcesses != null ? _working.captureRecordingProcesses.Count : 0) +
                    (_working.neverMinimizeProcesses != null ? _working.neverMinimizeProcesses.Count : 0) +
                    (_working.ignoreMicrophoneFromProcesses != null ? _working.ignoreMicrophoneFromProcesses.Count : 0) +
                    (_working.exemptForegroundProcesses != null ? _working.exemptForegroundProcesses.Count : 0);

                int mediaTotal =
                    (_working.ignoreMusicBrowserTitlePatterns != null ? _working.ignoreMusicBrowserTitlePatterns.Count : 0) +
                    (_working.browserProcesses != null ? _working.browserProcesses.Count : 0) +
                    (_working.videoPlayerProcesses != null ? _working.videoPlayerProcesses.Count : 0) +
                    (_working.screenShareWindowTitlePatterns != null ? _working.screenShareWindowTitlePatterns.Count : 0);

                _navPills[2].BadgeText = appRulesTotal.ToString();
                _navPills[3].BadgeText = mediaTotal.ToString();
            }
        }

        private void ToggleManualPauseFromUi()
        {
            if (_engine.IsManualPaused)
            {
                _engine.IsManualPaused = false;
                _engine.PausedUntil = DateTime.MinValue;
                _engine.Log("INFO", "User resumed protection from Settings capsule.");
            }
            else
            {
                _engine.IsManualPaused = true;
                _engine.PausedUntil = DateTime.Now.AddHours(1);
                _engine.Log("INFO", "User paused protection for 1 hour from Settings capsule.");
            }
            UpdateSidebarSummary();
            RefreshLiveStatus();
        }

        private void TriggerMinimizeNowFromUi()
        {
            int count = _engine.MinimizeAllApps();
            _engine.Log("INFO", string.Format("Manual Minimize All from Settings -> {0} window(s).", count));
            UpdateHoverExplainer("OLED Desktop Sweep Complete",
                count > 0
                    ? string.Format("Minimized {0} open window(s). Pair with a pure-black (#000000) desktop wallpaper for true OLED pixel rest.", count)
                    : "Your desktop is already clear (no eligible open windows to minimize).");
            RefreshLiveStatus();
        }

        // ---------------------------------------------------------------------
        // Sidebar Navigation & Global Search (Apple Music Style)
        // ---------------------------------------------------------------------
        private void AddNavSectionHeader(FlowLayoutPanel host, string text)
        {
            var lbl = new Label
            {
                Text = text,
                AutoSize = false,
                Size = new Size(S(212), S(24)),
                BackColor = OledTheme.SidebarBg,
                ForeColor = OledTheme.TextMuted,
                Font = new Font(OledTheme.TextFontFamily, 7.6f, FontStyle.Bold),
                TextAlign = ContentAlignment.BottomLeft,
                Padding = new Padding(S(10), 0, 0, S(3)),
                Margin = new Padding(0, S(8), 0, S(2))
            };
            host.Controls.Add(lbl);
        }

        private void AddNavItem(FlowLayoutPanel host, int pageIndex, string label, OledIconKind icon, string tooltipBody)
        {
            var pill = new OledNavPill(label, icon, _navFontRegular, _navFontBold, _badgeFont, S)
            {
                Size = new Size(S(214), S(38)),
                Margin = new Padding(0, S(2), 0, S(2))
            };
            pill.Click += delegate
            {
                if (_inSearchMode) _globalSearchBox.SearchText = "";
                SelectPage(pageIndex);
            };
            _help.Register(pill, label, tooltipBody, false);
            _navPills.Add(pill);
            host.Controls.Add(pill);
        }

        private void SelectPage(int index)
        {
            if (index < 0 || index >= _pages.Count) return;
            _inSearchMode = false;
            _searchResultsPage.Visible = false;
            _activePageIndex = index;

            for (int i = 0; i < _pages.Count; i++)
            {
                bool active = (i == index);
                _pages[i].Visible = active;
                _navPills[i].Active = active;
            }

            ApplyHeroHeader(_pageTitles[index], _pageSubtitles[index], OledTheme.PageHeaderGlows[index]);

            if (index == 5) RefreshLiveStatus();
        }

        private Panel BuildSearchResultsPage()
        {
            var scroll = CreateScrollablePage(out _searchResultsStack);
            return scroll;
        }

        private void OnGlobalSearchChanged()
        {
            string q = (_globalSearchBox.SearchText ?? "").Trim();
            if (q.Length == 0)
            {
                if (_inSearchMode)
                    SelectPage(Math.Max(0, _activePageIndex));
                return;
            }

            _inSearchMode = true;
            for (int i = 0; i < _pages.Count; i++)
            {
                _pages[i].Visible = false;
                _navPills[i].Active = false;
            }

            ApplyHeroHeader(
                "Search Settings",
                string.Format("Showing settings matching \"{0}\" — click any result to jump straight to it.", q),
                OledTheme.PageHeaderGlows[6]);

            _searchResultsStack.SuspendLayout();
            _searchResultsStack.Controls.Clear();

            var matches = new List<SearchEntry>();
            for (int i = 0; i < _searchIndex.Count; i++)
            {
                var item = _searchIndex[i];
                if ((item.Title != null && item.Title.IndexOf(q, StringComparison.OrdinalIgnoreCase) >= 0) ||
                    (item.Subtitle != null && item.Subtitle.IndexOf(q, StringComparison.OrdinalIgnoreCase) >= 0) ||
                    (item.Explanation != null && item.Explanation.IndexOf(q, StringComparison.OrdinalIgnoreCase) >= 0) ||
                    (item.PageName != null && item.PageName.IndexOf(q, StringComparison.OrdinalIgnoreCase) >= 0))
                {
                    matches.Add(item);
                }
            }

            int y = 0;
            var card = CreateSectionGroup(_searchResultsStack,
                matches.Count == 1 ? "1 Matching Setting" : (matches.Count + " Matching Settings"), ref y);

            if (matches.Count == 0)
            {
                var emptyRow = CreateSizedRow(card, S(68), new Padding(S(16), S(12), S(16), S(12)));
                var emptyLbl = new Label
                {
                    Text = "No matching settings found. Try searching for 'idle', 'taskbar', 'video', 'controller', 'webcam', or 'Discord'.",
                    Location = new Point(S(18), S(24)),
                    Size = new Size(emptyRow.Width - S(36), S(24)),
                    Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                    BackColor = OledTheme.Surface,
                    ForeColor = OledTheme.TextMuted,
                    Font = new Font(OledTheme.TextFontFamily, 9f)
                };
                emptyRow.Controls.Add(emptyLbl);
                card.Controls.Add(emptyRow);
            }
            else
            {
                for (int i = 0; i < matches.Count; i++)
                {
                    var match = matches[i];
                    var row = CreateSizedRow(card, S(64), new Padding(S(16), S(10), S(16), S(10)));
                    row.Cursor = Cursors.Hand;

                    var pageTag = new Label
                    {
                        Text = match.PageName,
                        Size = new Size(S(126), S(24)),
                        Location = new Point(row.Width - S(142), S(20)),
                        Anchor = AnchorStyles.Top | AnchorStyles.Right,
                        TextAlign = ContentAlignment.MiddleCenter,
                        BackColor = OledTheme.BlurpleSoft,
                        ForeColor = OledTheme.Blurple,
                        Font = new Font(OledTheme.TextFontFamily, 8f, FontStyle.Bold),
                        Tag = "preserve_bg",
                        Cursor = Cursors.Hand
                    };

                    var tLbl = new Label
                    {
                        Text = match.Title,
                        Location = new Point(S(18), S(11)),
                        Size = new Size(row.Width - S(176), S(20)),
                        Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                        BackColor = OledTheme.Surface,
                        ForeColor = OledTheme.TextPrimary,
                        Font = new Font(OledTheme.TextFontFamily, 9.6f, FontStyle.Bold),
                        AutoEllipsis = true,
                        Cursor = Cursors.Hand
                    };
                    var sLbl = new Label
                    {
                        Text = match.Subtitle,
                        Location = new Point(S(18), S(33)),
                        Size = new Size(row.Width - S(176), S(19)),
                        Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                        BackColor = OledTheme.Surface,
                        ForeColor = OledTheme.TextSecondary,
                        Font = new Font(OledTheme.TextFontFamily, 8.5f),
                        AutoEllipsis = true,
                        Cursor = Cursors.Hand
                    };

                    EventHandler jump = delegate
                    {
                        _globalSearchBox.SearchText = "";
                        SelectPage(match.PageIndex);
                        if (match.ScrollHost != null && match.TargetRow != null)
                        {
                            match.ScrollHost.ScrollControlIntoView(match.TargetRow);
                            match.TargetRow.FlashSearchHighlight();
                        }
                    };
                    row.Click += jump;
                    tLbl.Click += jump;
                    sLbl.Click += jump;
                    pageTag.Click += jump;

                    row.Controls.Add(tLbl);
                    row.Controls.Add(sLbl);
                    row.Controls.Add(pageTag);
                    card.Controls.Add(row);
                    _help.Register(row, match.Title, match.Explanation, true);
                }
            }

            FinalizeSectionGroup(card, ref y);
            _searchResultsStack.ResumeLayout();
            _searchResultsPage.Visible = true;
            _stagePane.Invalidate(true);
        }

        // ---------------------------------------------------------------------
        // Shared Scrollable Page & Rounded Card Factory Helpers
        // ---------------------------------------------------------------------
        private Panel CreateScrollablePage(out Panel stackHost)
        {
            var scroll = new Panel
            {
                AutoScroll = true,
                BackColor = OledTheme.StageBg
            };
            scroll.HandleCreated += delegate { NativeApi.ApplyDarkScrollbarTheme(scroll.Handle); };

            var inner = new Panel
            {
                Location = new Point(0, 0),
                Width = S(680),
                Height = S(200),
                BackColor = OledTheme.StageBg,
                Padding = new Padding(0, 0, S(12), S(16))
            };
            scroll.Controls.Add(inner);

            Action resizeInner = delegate
            {
                int targetW = Math.Max(S(480), scroll.ClientSize.Width - S(4));
                if (inner.Width != targetW)
                {
                    inner.Width = targetW;
                    int cardW = Math.Max(S(440), targetW - inner.Padding.Horizontal);
                    foreach (Control c in inner.Controls)
                    {
                        if (c is Panel) c.Width = cardW;
                    }
                }
            };
            scroll.SizeChanged += delegate { resizeInner(); };
            scroll.Layout += delegate { resizeInner(); };

            stackHost = inner;
            return scroll;
        }

        private OledRoundedContainer CreateSectionGroup(Panel stackHost, string sectionTitle, ref int yCursor)
        {
            if (yCursor > 0) yCursor += S(16);

            var secLbl = new Label
            {
                Text = sectionTitle.ToUpperInvariant(),
                Location = new Point(S(4), yCursor),
                AutoSize = true,
                BackColor = OledTheme.StageBg,
                ForeColor = OledTheme.TextMuted,
                Font = new Font(OledTheme.TextFontFamily, 7.9f, FontStyle.Bold)
            };
            stackHost.Controls.Add(secLbl);
            yCursor += S(23);

            var groupCard = new OledRoundedContainer
            {
                Location = new Point(0, yCursor),
                Width = Math.Max(S(480), stackHost.Width - stackHost.Padding.Horizontal),
                Height = S(40),
                CornerRadius = S(13),
                OuterBackColor = OledTheme.StageBg,
                FillColor = OledTheme.Surface,
                BorderColor = OledTheme.Border,
                ShowTopSpecular = true,
                Padding = new Padding(1, S(6), 1, S(6))
            };
            stackHost.Controls.Add(groupCard);
            return groupCard;
        }

        private void FinalizeSectionGroup(OledRoundedContainer groupCard, ref int yCursor)
        {
            int rowY = S(6);
            int innerW = Math.Max(S(440), groupCard.Width - 2);
            for (int i = 0; i < groupCard.Controls.Count; i++)
            {
                var row = groupCard.Controls[i];
                row.Location = new Point(1, rowY);
                row.Width = innerW;
                row.Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right;
                rowY += row.Height;

                var cardRow = row as SettingRowCard;
                if (cardRow != null)
                {
                    cardRow.DrawBottomDivider = (i < groupCard.Controls.Count - 1);
                    cardRow.WireHoverEvents();
                }
            }
            groupCard.Height = rowY + S(6);
            yCursor += groupCard.Height;
            if (groupCard.Parent != null)
                groupCard.Parent.Height = yCursor + S(20);
        }

        private SettingRowCard CreateSizedRow(Panel groupCard, int height, Padding padding)
        {
            return new SettingRowCard
            {
                Width = Math.Max(S(480), groupCard.Width - 2),
                Height = height,
                Padding = padding
            };
        }

        private void RegisterSearchable(int pageIndex, Panel scrollHost, SettingRowCard row, string title, string subtitle, string explanation)
        {
            _searchIndex.Add(new SearchEntry
            {
                Title = title.Replace("&&", "&"),
                Subtitle = subtitle,
                Explanation = explanation,
                PageIndex = pageIndex,
                PageName = _pageTitles[pageIndex],
                TargetRow = row,
                ScrollHost = scrollHost
            });
        }

        private Label CreateInfoBadge()
        {
            var badge = new Label
            {
                Text = "?",
                Size = new Size(S(16), S(16)),
                TextAlign = ContentAlignment.MiddleCenter,
                BackColor = OledTheme.SurfaceElevated,
                ForeColor = OledTheme.Blurple,
                Font = new Font(OledTheme.TextFontFamily, 7.3f, FontStyle.Bold),
                Tag = "preserve_bg",
                Cursor = Cursors.Help
            };
            badge.Paint += delegate(object s, PaintEventArgs e)
            {
                e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
                Color bg = badge.Parent != null ? badge.Parent.BackColor : OledTheme.Surface;
                e.Graphics.Clear(bg);
                using (var fill = new SolidBrush(OledTheme.BlurpleSoft))
                using (var pen = new Pen(OledTheme.BorderHighlight, 1f))
                {
                    e.Graphics.FillEllipse(fill, 0, 0, badge.Width - 1, badge.Height - 1);
                    e.Graphics.DrawEllipse(pen, 0, 0, badge.Width - 1, badge.Height - 1);
                }
                TextRenderer.DrawText(e.Graphics, "?", badge.Font, badge.ClientRectangle,
                    OledTheme.Blurple, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
            };
            return badge;
        }

        private SettingRowCard AddToggleRow(
            int pageIndex,
            Panel scrollHost,
            Panel groupCard,
            string title,
            string subtitle,
            string hoverExplanation,
            out OledToggleSwitch toggleSwitch,
            Action<bool> onChanged)
        {
            var row = CreateSizedRow(groupCard, S(66), new Padding(S(18), S(10), S(18), S(10)));

            var sw = new OledToggleSwitch(S(46), S(24));
            sw.Anchor = AnchorStyles.Top | AnchorStyles.Right;
            sw.Location = new Point(row.Width - S(18) - sw.Width, S(21));

            var titleLbl = new Label
            {
                Text = title,
                Location = new Point(S(18), S(12)),
                AutoSize = true,
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.TextPrimary,
                Font = new Font(OledTheme.TextFontFamily, 9.6f, FontStyle.Bold),
                Cursor = Cursors.Hand
            };

            var infoBadge = CreateInfoBadge();
            infoBadge.Location = new Point(titleLbl.Right + S(6), S(14));
            titleLbl.SizeChanged += delegate { infoBadge.Location = new Point(titleLbl.Right + S(6), S(14)); };

            var subLbl = new Label
            {
                Text = subtitle,
                Location = new Point(S(18), S(35)),
                Size = new Size(row.Width - S(102), S(20)),
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.TextSecondary,
                Font = new Font(OledTheme.TextFontFamily, 8.5f),
                AutoEllipsis = true,
                Cursor = Cursors.Hand
            };

            EventHandler toggleClick = delegate { sw.Checked = !sw.Checked; };
            row.Click += toggleClick;
            titleLbl.Click += toggleClick;
            subLbl.Click += toggleClick;

            sw.CheckedChanged += delegate
            {
                if (_loadingUi) return;
                if (onChanged != null) onChanged(sw.Checked);
                MarkDirty();
            };

            row.Controls.Add(titleLbl);
            row.Controls.Add(infoBadge);
            row.Controls.Add(subLbl);
            row.Controls.Add(sw);
            groupCard.Controls.Add(row);

            _help.Register(row, title.Replace("&&", "&"), hoverExplanation, true);
            RegisterSearchable(pageIndex, scrollHost, row, title, subtitle, hoverExplanation);
            toggleSwitch = sw;
            return row;
        }

        private SettingRowCard AddSliderRow(
            int pageIndex,
            Panel scrollHost,
            Panel groupCard,
            string title,
            string subtitle,
            string hoverExplanation,
            int min,
            int max,
            int step,
            out OledSlider slider,
            out Label valuePill,
            Func<int, string> formatValue,
            Action<int> onChanged)
        {
            var row = CreateSizedRow(groupCard, S(96), new Padding(S(18), S(10), S(18), S(10)));

            var titleLbl = new Label
            {
                Text = title,
                Location = new Point(S(18), S(11)),
                AutoSize = true,
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.TextPrimary,
                Font = new Font(OledTheme.TextFontFamily, 9.6f, FontStyle.Bold)
            };

            var infoBadge = CreateInfoBadge();
            infoBadge.Location = new Point(titleLbl.Right + S(6), S(13));
            titleLbl.SizeChanged += delegate { infoBadge.Location = new Point(titleLbl.Right + S(6), S(13)); };

            var pill = new Label
            {
                Text = formatValue(min),
                Size = new Size(S(88), S(26)),
                Anchor = AnchorStyles.Top | AnchorStyles.Right,
                Location = new Point(row.Width - S(106), S(10)),
                TextAlign = ContentAlignment.MiddleCenter,
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.Accent,
                Font = new Font(OledTheme.TextFontFamily, 8.8f, FontStyle.Bold),
                Tag = "preserve_bg"
            };
            pill.Paint += delegate(object s, PaintEventArgs e)
            {
                e.Graphics.SmoothingMode = SmoothingMode.AntiAlias;
                Color bg = pill.Parent != null ? pill.Parent.BackColor : OledTheme.Surface;
                e.Graphics.Clear(bg);
                var rc = new Rectangle(0, 0, pill.Width - 1, pill.Height - 1);
                using (var p = OledTheme.CreateRoundedRectPath(rc, rc.Height / 2))
                using (var b = new SolidBrush(OledTheme.AccentSoft))
                using (var pen = new Pen(OledTheme.AccentDark, 1f))
                {
                    e.Graphics.FillPath(b, p);
                    e.Graphics.DrawPath(pen, p);
                }
                TextRenderer.DrawText(e.Graphics, pill.Text, pill.Font, rc,
                    OledTheme.Accent, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
            };

            var subLbl = new Label
            {
                Text = subtitle,
                Location = new Point(S(18), S(34)),
                Size = new Size(row.Width - S(134), S(18)),
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.TextSecondary,
                Font = new Font(OledTheme.TextFontFamily, 8.5f),
                AutoEllipsis = true
            };

            var minusBtn = new OledPillButton
            {
                Text = "−",
                Size = new Size(S(28), S(26)),
                CornerRadius = S(8),
                Style = PillButtonStyle.Secondary,
                Location = new Point(S(18), S(58))
            };
            var plusBtn = new OledPillButton
            {
                Text = "+",
                Size = new Size(S(28), S(26)),
                CornerRadius = S(8),
                Style = PillButtonStyle.Secondary,
                Anchor = AnchorStyles.Top | AnchorStyles.Right,
                Location = new Point(row.Width - S(46), S(58))
            };

            var sl = new OledSlider
            {
                Minimum = min,
                Maximum = max,
                Step = step,
                Location = new Point(S(54), S(58)),
                Size = new Size(row.Width - S(108), S(26)),
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right
            };

            sl.ValueChanged += delegate
            {
                pill.Text = formatValue(sl.Value);
                pill.Invalidate();
                if (_loadingUi) return;
                if (onChanged != null) onChanged(sl.Value);
                MarkDirty();
            };

            minusBtn.Click += delegate { sl.Value = Math.Max(min, sl.Value - step); };
            plusBtn.Click += delegate { sl.Value = Math.Min(max, sl.Value + step); };

            row.Controls.Add(titleLbl);
            row.Controls.Add(infoBadge);
            row.Controls.Add(pill);
            row.Controls.Add(subLbl);
            row.Controls.Add(minusBtn);
            row.Controls.Add(sl);
            row.Controls.Add(plusBtn);
            groupCard.Controls.Add(row);

            _help.Register(row, title, hoverExplanation, true);
            RegisterSearchable(pageIndex, scrollHost, row, title, subtitle, hoverExplanation);
            slider = sl;
            valuePill = pill;
            return row;
        }

        private SettingRowCard AddSegmentedRow(
            int pageIndex,
            Panel scrollHost,
            Panel groupCard,
            string title,
            string subtitle,
            string hoverExplanation,
            string[] labels,
            string[] segmentTooltips,
            out OledSegmentedControl segControl,
            Action<int> onPick)
        {
            var row = CreateSizedRow(groupCard, S(98), new Padding(S(18), S(10), S(18), S(10)));

            var titleLbl = new Label
            {
                Text = title,
                Location = new Point(S(18), S(11)),
                AutoSize = true,
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.TextPrimary,
                Font = new Font(OledTheme.TextFontFamily, 9.6f, FontStyle.Bold)
            };
            var infoBadge = CreateInfoBadge();
            infoBadge.Location = new Point(titleLbl.Right + S(6), S(13));
            titleLbl.SizeChanged += delegate { infoBadge.Location = new Point(titleLbl.Right + S(6), S(13)); };

            var subLbl = new Label
            {
                Text = subtitle,
                Location = new Point(S(18), S(33)),
                Size = new Size(row.Width - S(36), S(18)),
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.TextSecondary,
                Font = new Font(OledTheme.TextFontFamily, 8.5f),
                AutoEllipsis = true
            };

            var seg = new OledSegmentedControl(labels, segmentTooltips, S)
            {
                Location = new Point(S(18), S(56)),
                Size = new Size(row.Width - S(36), S(32)),
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right
            };
            seg.SelectedIndexChanged += delegate
            {
                if (_loadingUi || seg.SelectedIndex < 0) return;
                if (onPick != null) onPick(seg.SelectedIndex);
                MarkDirty();
            };
            seg.SegmentHovered = delegate(int idx, string segLbl, string segTip)
            {
                _help.NotifyInlineHover(title + "  •  " + segLbl, string.IsNullOrEmpty(segTip) ? hoverExplanation : segTip);
            };

            row.Controls.Add(titleLbl);
            row.Controls.Add(infoBadge);
            row.Controls.Add(subLbl);
            row.Controls.Add(seg);
            groupCard.Controls.Add(row);

            _help.Register(row, title, hoverExplanation, true);
            RegisterSearchable(pageIndex, scrollHost, row, title, subtitle, hoverExplanation);
            segControl = seg;
            return row;
        }

        private SettingRowCard AddActionRow(
            int pageIndex,
            Panel scrollHost,
            Panel groupCard,
            string title,
            string subtitle,
            string buttonText,
            OledIconKind icon,
            string hoverExplanation,
            PillButtonStyle btnStyle,
            Action onClick)
        {
            var row = CreateSizedRow(groupCard, S(66), new Padding(S(18), S(10), S(18), S(10)));

            var btn = new OledPillButton
            {
                Text = buttonText,
                IconKind = icon,
                Style = btnStyle,
                CornerRadius = S(9),
                Size = new Size(S(152), S(32)),
                Anchor = AnchorStyles.Top | AnchorStyles.Right,
                Location = new Point(row.Width - S(170), S(17))
            };
            btn.Click += delegate { if (onClick != null) onClick(); };

            var titleLbl = new Label
            {
                Text = title,
                Location = new Point(S(18), S(12)),
                AutoSize = true,
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.TextPrimary,
                Font = new Font(OledTheme.TextFontFamily, 9.6f, FontStyle.Bold)
            };
            var infoBadge = CreateInfoBadge();
            infoBadge.Location = new Point(titleLbl.Right + S(6), S(14));
            titleLbl.SizeChanged += delegate { infoBadge.Location = new Point(titleLbl.Right + S(6), S(14)); };

            var subLbl = new Label
            {
                Text = subtitle,
                Location = new Point(S(18), S(35)),
                Size = new Size(row.Width - S(204), S(20)),
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.TextSecondary,
                Font = new Font(OledTheme.TextFontFamily, 8.5f),
                AutoEllipsis = true
            };

            row.Controls.Add(titleLbl);
            row.Controls.Add(infoBadge);
            row.Controls.Add(subLbl);
            row.Controls.Add(btn);
            groupCard.Controls.Add(row);

            _help.Register(row, title, hoverExplanation, true);
            RegisterSearchable(pageIndex, scrollHost, row, title, subtitle, hoverExplanation);
            return row;
        }

        // ---------------------------------------------------------------------
        // Page 0: Protection & Timer
        // ---------------------------------------------------------------------
        private Panel BuildProtectionTimerPage()
        {
            Panel stack;
            var scroll = CreateScrollablePage(out stack);
            int y = 0;

            var gMain = CreateSectionGroup(stack, "OLED Screen Protection", ref y);

            AddSliderRow(
                0, scroll, gMain,
                "Idle Timeout",
                "Minimize open windows automatically after this period of inactivity.",
                "How long your PC must have zero mouse, keyboard, controller, or exempt media activity before StillGuard minimizes all open windows to prevent static OLED burn-in. Default: 5 minutes.",
                1, 120, 1,
                out _idleSlider, out _idleValuePill,
                delegate(int m) { return m == 1 ? "1 min" : (m + " min"); },
                delegate(int m)
                {
                    _working.idleTimeoutSeconds = m * 60;
                    UpdateIdlePresetHighlight();
                });

            AddSegmentedRow(
                0, scroll, gMain,
                "Quick Idle Presets",
                "Pick a recommended OLED burn-in protection timeout in one click.",
                "Apple-style segmented shortcuts for the Idle Timeout slider above. 2–5 min maximizes OLED longevity; 10–15 min suits long reading sessions.",
                new string[] { "2 min", "5 min (Default)", "10 min", "15 min", "30 min" },
                new string[]
                {
                    "Aggressive OLED protection — clears static windows after 2 minutes of inactivity.",
                    "Recommended balance — protects your OLED panel after 5 minutes away without interrupting brief pauses.",
                    "Relaxed protection — waits 10 minutes before minimizing open windows.",
                    "Extended reading timeout — waits 15 minutes before minimizing open windows.",
                    "Long timeout — waits 30 minutes of complete inactivity before minimizing."
                },
                out _idlePresetSeg,
                delegate(int idx)
                {
                    int mins = _idlePresets[idx];
                    _working.idleTimeoutSeconds = mins * 60;
                    _idleSlider.Value = mins;
                });

            AddToggleRow(
                0, scroll, gMain,
                "Auto-Hide Windows Taskbar",
                "Automatically hides the Windows taskbar when your pointer leaves the screen edge.",
                "Eliminates the #1 cause of OLED monitor burn-in: the static Windows taskbar, Start button, pinned icons, and clock. StillGuard toggles this natively without restarting Explorer and backs up your pre-install state for clean undo.",
                out _swTaskbar,
                delegate(bool v) { _taskbarAutoHide = v; });

            AddActionRow(
                0, scroll, gMain,
                "Test OLED Desktop Clear",
                "Immediately minimize open windows (respecting your Never Minimize list).",
                "Minimize All Now", OledIconKind.Minimize,
                "Runs StillGuard's window sweep right now so you can verify how cleanly your desktop clears (excluding any apps you added to Never Minimize).",
                PillButtonStyle.AccentSoft,
                delegate { TriggerMinimizeNowFromUi(); });

            FinalizeSectionGroup(gMain, ref y);

            var gTiming = CreateSectionGroup(stack, "Background Sweep Timing", ref y);

            AddSliderRow(
                0, scroll, gTiming,
                "Background Check Interval",
                "How frequently StillGuard polls idle time, audio playback, and controller input.",
                "Controls how often StillGuard evaluates idle time, WASAPI audio, controllers, webcam, and mic status. Default is 5 seconds — responsive while using virtually 0% CPU.",
                1, 30, 1,
                out _pollSlider, out _pollValuePill,
                delegate(int s) { return s + " sec"; },
                delegate(int s) { _working.pollIntervalSeconds = s; });

            AddSliderRow(
                0, scroll, gTiming,
                "Re-Minimize Cooldown",
                "Minimum wait before minimizing again if a popup appears while you stay away.",
                "After StillGuard minimizes your windows, it waits at least this many seconds before running another sweep if a background notification or popup restores a window while you remain idle. Default: 60 seconds.",
                10, 300, 10,
                out _cooldownSlider, out _cooldownValuePill,
                delegate(int s) { return s + " sec"; },
                delegate(int s) { _working.recheckMinimizeCooldownSeconds = s; });

            FinalizeSectionGroup(gTiming, ref y);
            return scroll;
        }

        private void UpdateIdlePresetHighlight()
        {
            int mins = (int)Math.Round(_working.idleTimeoutSeconds / 60.0);
            int hit = -1;
            for (int i = 0; i < _idlePresets.Length; i++)
            {
                if (_idlePresets[i] == mins) { hit = i; break; }
            }
            bool prev = _loadingUi;
            _loadingUi = true;
            _idlePresetSeg.SelectedIndex = hit;
            _loadingUi = prev;
        }

        // ---------------------------------------------------------------------
        // Page 1: Smart Exemptions
        // ---------------------------------------------------------------------
        private Panel BuildSmartExemptionsPage()
        {
            Panel stack;
            var scroll = CreateScrollablePage(out stack);
            int y = 0;

            var gMedia = CreateSectionGroup(stack, "Video & Audible Playback", ref y);

            AddToggleRow(
                1, scroll, gMedia,
                "Keep Open for Videos with Sound",
                "Pause auto-minimize while a visible video player or browser plays audible audio.",
                "Uses Windows Core Audio (WASAPI) across all active output devices to detect real audio output. Muted or paused videos still minimize after the idle timeout, and music apps or Discord never block minimization.",
                out _swAudioPlayback,
                delegate(bool v) { _working.checkAudioPlayback = v; });

            AddToggleRow(
                1, scroll, gMedia,
                "Require Visible Window for Audio",
                "Ignore audio coming from hidden or already-minimized background apps.",
                "When ON (recommended), an app producing sound only pauses OLED protection if it currently has a visible, non-minimized window on your screen. Background sound effects or minimized apps will not prevent minimization.",
                out _swRequireVisibleAudio,
                delegate(bool v) { _working.requireVisibleWindowForAudio = v; });

            AddToggleRow(
                1, scroll, gMedia,
                "Keep Muted Fullscreen Video Players Open",
                "Prevent dedicated video players (VLC, mpv, Plex, etc.) from minimizing when fullscreen even if silent.",
                "When ON, any app in your Dedicated Video Players list stays open while fullscreen even if paused or muted. Leave OFF (default) if you want paused movies to minimize after your idle timeout to avoid burn-in.",
                out _swSilentFullscreenVideo,
                delegate(bool v) { _working.exemptFullscreenVideoPlayersWhenSilent = v; });

            AddSegmentedRow(
                1, scroll, gMedia,
                "Audio Detection Sensitivity",
                "Minimum audio peak level needed to count a visible window as actively playing video.",
                "Controls the WASAPI peak meter threshold. Default (0.001) catches quiet movie dialogue while ignoring silent audio streams. Raise to Medium or Low if faint background hum keeps your screen from minimizing.",
                new string[] { "High (0.0005)", "Default (0.001)", "Medium (0.005)", "Low (0.02)" },
                new string[]
                {
                    "Most sensitive — detects very quiet audio scenes, though faint hiss on some streams may keep windows open.",
                    "Recommended default — reliably detects movies and streams while ignoring silent/paused players.",
                    "Moderate threshold — ignores low ambient noise and requires clearly audible playback.",
                    "Strict threshold — only louder audio playback pauses OLED auto-minimization."
                },
                out _audioSensSeg,
                delegate(int idx) { _working.audioPeakThreshold = _audioSensValues[idx]; });

            FinalizeSectionGroup(gMedia, ref y);

            var gGaming = CreateSectionGroup(stack, "Gaming & Controllers", ref y);

            AddToggleRow(
                1, scroll, gGaming,
                "Fullscreen Direct3D Games",
                "Keep exclusive fullscreen Direct3D games open automatically.",
                "Queries Windows' SHQueryUserNotificationState API for active exclusive fullscreen Direct3D games so StillGuard never minimizes your game during cutscenes, loading screens, or lobbies.",
                out _swD3DFullscreen,
                delegate(bool v) { _working.checkD3DFullscreen = v; });

            AddToggleRow(
                1, scroll, gGaming,
                "Xbox && XInput Controllers",
                "Detect button presses, triggers, and thumbstick movement on XInput gamepads.",
                "Monitors up to 4 connected Xbox or Steam Input controllers via XInput. Includes deadzone filtering so minor analog stick drift resting on your desk will never defeat OLED protection.",
                out _swXInput,
                delegate(bool v) { _working.checkGamepadInput = v; });

            AddToggleRow(
                1, scroll, gGaming,
                "PlayStation, Switch && USB Controllers",
                "Detect DualSense, DualShock 4, Switch Pro, steering wheels, and flight sticks.",
                "Uses Windows multimedia joystick APIs (winmm.dll) to detect non-XInput controllers, racing wheels, and HOTAS sticks with analog deadzone filtering so desk drift never blocks protection.",
                out _swDirectInput,
                delegate(bool v) { _working.checkDirectInputControllers = v; });

            FinalizeSectionGroup(gGaming, ref y);

            var gCalls = CreateSectionGroup(stack, "Calls, Recording & Screen Sharing", ref y);

            AddToggleRow(
                1, scroll, gCalls,
                "Active Webcam Protection",
                "Pause auto-minimize while a video call or camera app is actively using your webcam.",
                "Reads Windows' CapabilityAccessManager ConsentStore to detect live webcam usage (Zoom, Microsoft Teams, Google Meet, etc.). Apps in your Never Block list (such as Discord) are ignored.",
                out _swWebcam,
                delegate(bool v) { _working.checkWebcamActive = v; });

            AddToggleRow(
                1, scroll, gCalls,
                "Active Microphone Protection",
                "Pause auto-minimize while a call app is actively using your microphone.",
                "Detects live microphone usage for calls and meetings while ignoring always-on audio utilities (NVIDIA Broadcast, Krisp, Voicemeeter, Sonar, WaveLink) and apps in your Never Block list.",
                out _swMicrophone,
                delegate(bool v) { _working.checkMicrophoneActive = v; });

            AddToggleRow(
                1, scroll, gCalls,
                "Screen Recording && Screen Sharing",
                "Pause auto-minimize while capture studios run or a screen-sharing banner is visible.",
                "Checks your Recording Apps list (e.g., OBS Studio, Streamlabs, XSplit, Loom) and visible screen-sharing banners (e.g., Chrome/Edge/Zoom sharing indicators) so active recordings and demos stay undisturbed.",
                out _swRecordingShare,
                delegate(bool v) { _working.checkScreenRecordingAndSharing = v; });

            FinalizeSectionGroup(gCalls, ref y);

            var gAdv = CreateSectionGroup(stack, "Advanced Windows Signals (Optional)", ref y);

            AddToggleRow(
                1, scroll, gAdv,
                "Respect Windows Presentation Mode",
                "Pause auto-minimize while Windows Presentation Mode is active.",
                "Optional: defers minimization when Windows reports Presentation Mode (QUNS_PRESENTATION_MODE). Off by default so regular desktop use stays protected.",
                out _swPresentationMode,
                delegate(bool v) { _working.checkPresentationMode = v; });

            AddToggleRow(
                1, scroll, gAdv,
                "Respect 'Keep Display Awake' Requests",
                "Honor apps that hold Windows' ES_DISPLAY_REQUIRED power flag.",
                "Optional (OFF by default): pauses auto-minimize whenever any app tells Windows not to turn off the display. Leave OFF unless needed, because some launchers and browsers hold this flag indefinitely even when idle.",
                out _swDisplayRequired,
                delegate(bool v) { _working.checkDisplayRequired = v; });

            FinalizeSectionGroup(gAdv, ref y);
            return scroll;
        }

        private void UpdateAudioSensHighlight()
        {
            int best = 1;
            double bestDiff = double.MaxValue;
            for (int i = 0; i < _audioSensValues.Length; i++)
            {
                double diff = Math.Abs(_working.audioPeakThreshold - _audioSensValues[i]);
                if (diff < bestDiff) { bestDiff = diff; best = i; }
            }
            bool prev = _loadingUi;
            _loadingUi = true;
            _audioSensSeg.SelectedIndex = best;
            _loadingUi = prev;
        }

        // ---------------------------------------------------------------------
        // Page 2: App Rules (Apple Music Segmented Switcher + Visual Picker)
        // ---------------------------------------------------------------------
        private Panel BuildAppRulesPage()
        {
            var container = new Panel { BackColor = OledTheme.StageBg };

            string[] subHelps = new string[]
            {
                "Apps in Never Block (like Discord) will never prevent OLED protection across audio, mic, webcam, or foreground checks.",
                "Music players whose audio is ignored for OLED blocking so their static window hides while your music keeps playing.",
                "Capture and streaming apps (like OBS Studio) that automatically pause auto-minimize while running.",
                "Apps excluded from minimization — they stay visible while all other windows minimize on idle.",
                "Always-on audio/mic utilities (like NVIDIA Broadcast, Krisp, Voicemeeter) ignored by active-microphone detection.",
                "Apps that pause auto-minimize whenever they are the active foreground window on your desktop."
            };

            var segHost = new Panel
            {
                Dock = DockStyle.Top,
                Height = S(42),
                BackColor = OledTheme.StageBg,
                Padding = new Padding(0, 0, 0, S(8))
            };
            _appSubSeg = new OledSegmentedControl(_appSubTitles, subHelps, S)
            {
                Dock = DockStyle.Fill,
                BackColor = OledTheme.StageBg
            };
            _appSubSeg.SelectedIndexChanged += delegate { SelectAppSubTab(_appSubSeg.SelectedIndex); };
            _appSubSeg.SegmentHovered = delegate(int idx, string lbl, string tip)
            {
                _help.NotifyInlineHover("App Rule  •  " + lbl, tip);
            };
            _help.Register(_appSubSeg, "App Rule Categories",
                "Switch between StillGuard's 6 app-level rule categories. Hover any segment to see what that rule does.",
                false);
            segHost.Controls.Add(_appSubSeg);

            var pickerHost = new Panel
            {
                Dock = DockStyle.Fill,
                BackColor = OledTheme.StageBg
            };

            _pickerNeverBlock = new AppRulePicker(
                "Checked apps NEVER block OLED auto-minimize — even while playing sound, using your microphone/webcam, or focused. Example: Discord.",
                "Add app name that should never block (e.g. Discord)...",
                _working.neverBlockProcesses, true, _help, S,
                delegate { _working.neverBlockProcesses = _pickerNeverBlock.GetSelectedItems(); MarkDirty(); UpdateSubTabCounts(); });

            _pickerMusicApps = new AppRulePicker(
                "Checked music apps still minimize when you go idle while your music keeps playing seamlessly in the background.",
                "Add music player process (e.g. Spotify, foobar2000)...",
                _working.ignoreAudioFromProcesses, true, _help, S,
                delegate { _working.ignoreAudioFromProcesses = _pickerMusicApps.GetSelectedItems(); MarkDirty(); UpdateSubTabCounts(); });

            _pickerRecordingApps = new AppRulePicker(
                "Checked capture & streaming apps pause auto-minimize whenever they are running so recordings are never interrupted.",
                "Add recording app process (e.g. obs64, Loom)...",
                _working.captureRecordingProcesses, true, _help, S,
                delegate { _working.captureRecordingProcesses = _pickerRecordingApps.GetSelectedItems(); MarkDirty(); UpdateSubTabCounts(); });

            _pickerNeverMinimize = new AppRulePicker(
                "Checked apps remain open on your screen while StillGuard minimizes every other window. Use sparingly on OLED monitors.",
                "Add app that should stay visible...",
                _working.neverMinimizeProcesses, true, _help, S,
                delegate { _working.neverMinimizeProcesses = _pickerNeverMinimize.GetSelectedItems(); MarkDirty(); UpdateSubTabCounts(); });

            _pickerMicUtilities = new AppRulePicker(
                "Always-on microphone filters & mixers ignored by the active-mic check so they never permanently disable OLED protection.",
                "Add mic utility process (e.g. NVIDIA Broadcast, Krisp)...",
                _working.ignoreMicrophoneFromProcesses, true, _help, S,
                delegate { _working.ignoreMicrophoneFromProcesses = _pickerMicUtilities.GetSelectedItems(); MarkDirty(); UpdateSubTabCounts(); });

            _pickerExemptFg = new AppRulePicker(
                "Checked apps pause auto-minimize whenever they are your active focused foreground window (even without input or audio).",
                "Add always-exempt foreground app...",
                _working.exemptForegroundProcesses, true, _help, S,
                delegate { _working.exemptForegroundProcesses = _pickerExemptFg.GetSelectedItems(); MarkDirty(); UpdateSubTabCounts(); });

            _appSubPickers.Add(_pickerNeverBlock);
            _appSubPickers.Add(_pickerMusicApps);
            _appSubPickers.Add(_pickerRecordingApps);
            _appSubPickers.Add(_pickerNeverMinimize);
            _appSubPickers.Add(_pickerMicUtilities);
            _appSubPickers.Add(_pickerExemptFg);

            for (int i = 0; i < _appSubPickers.Count; i++)
            {
                _appSubPickers[i].Visible = false;
                pickerHost.Controls.Add(_appSubPickers[i]);
            }

            // Index App Rule categories into global search
            _searchIndex.Add(new SearchEntry { Title = "Never Block Apps (Discord)", Subtitle = "Apps that never stop OLED auto-minimize", Explanation = subHelps[0], PageIndex = 2, PageName = _pageTitles[2] });
            _searchIndex.Add(new SearchEntry { Title = "Music Apps (Spotify, Apple Music)", Subtitle = "Music players that minimize while playing", Explanation = subHelps[1], PageIndex = 2, PageName = _pageTitles[2] });
            _searchIndex.Add(new SearchEntry { Title = "Recording & Capture Apps (OBS)", Subtitle = "Capture studios that pause auto-minimize", Explanation = subHelps[2], PageIndex = 2, PageName = _pageTitles[2] });
            _searchIndex.Add(new SearchEntry { Title = "Never Minimize Apps", Subtitle = "Apps kept open when everything else minimizes", Explanation = subHelps[3], PageIndex = 2, PageName = _pageTitles[2] });
            _searchIndex.Add(new SearchEntry { Title = "Always-On Mic Utilities", Subtitle = "NVIDIA Broadcast, Krisp, Voicemeeter exclusions", Explanation = subHelps[4], PageIndex = 2, PageName = _pageTitles[2] });

            container.Controls.Add(pickerHost);
            container.Controls.Add(segHost);
            SelectAppSubTab(0);
            return container;
        }

        private void SelectAppSubTab(int index)
        {
            if (index < 0 || index >= _appSubPickers.Count) return;
            for (int i = 0; i < _appSubPickers.Count; i++)
                _appSubPickers[i].Visible = (i == index);
        }

        // ---------------------------------------------------------------------
        // Page 3: Media & Browsers (Apple Music Segmented Switcher)
        // ---------------------------------------------------------------------
        private Panel BuildMediaBrowsersPage()
        {
            var container = new Panel { BackColor = OledTheme.StageBg };

            string[] subHelps = new string[]
            {
                "Window title words (case-insensitive) that identify browser music tabs or web Discord so they still minimize while playing audio.",
                "Browser executable names whose window titles StillGuard checks for music tab keywords.",
                "Standalone media players recognized by the optional 'Keep Muted Fullscreen Video Players Open' setting.",
                "Window title text phrases that signal an active screen-sharing session so StillGuard keeps your screen visible."
            };

            var segHost = new Panel
            {
                Dock = DockStyle.Top,
                Height = S(42),
                BackColor = OledTheme.StageBg,
                Padding = new Padding(0, 0, 0, S(8))
            };
            _mediaSubSeg = new OledSegmentedControl(_mediaSubTitles, subHelps, S)
            {
                Dock = DockStyle.Fill,
                BackColor = OledTheme.StageBg
            };
            _mediaSubSeg.SelectedIndexChanged += delegate { SelectMediaSubTab(_mediaSubSeg.SelectedIndex); };
            _mediaSubSeg.SegmentHovered = delegate(int idx, string lbl, string tip)
            {
                _help.NotifyInlineHover("Media & Browsers  •  " + lbl, tip);
            };
            _help.Register(_mediaSubSeg, "Media & Browser Rules",
                "Customize browser music tab detection, recognized browsers, video players, and screen-share window titles.",
                false);
            segHost.Controls.Add(_mediaSubSeg);

            var pickerHost = new Panel
            {
                Dock = DockStyle.Fill,
                BackColor = OledTheme.StageBg
            };

            _pickerMusicKeywords = new AppRulePicker(
                "Browser window titles containing any checked keyword (e.g. Spotify, YouTube Music, Discord) still minimize when idle instead of blocking OLED protection.",
                "Add browser music keyword (e.g. SoundCloud, Tidal)...",
                _working.ignoreMusicBrowserTitlePatterns, false, _help, S,
                delegate { _working.ignoreMusicBrowserTitlePatterns = _pickerMusicKeywords.GetSelectedItems(); MarkDirty(); UpdateSubTabCounts(); });

            _pickerBrowsers = new AppRulePicker(
                "Web browsers inspected against your Music Tab Keywords list so music tabs minimize while video tabs (YouTube, Twitch, Netflix) stay open.",
                "Add browser process name (e.g. chrome, firefox, brave)...",
                _working.browserProcesses, true, _help, S,
                delegate { _working.browserProcesses = _pickerBrowsers.GetSelectedItems(); MarkDirty(); UpdateSubTabCounts(); });

            _pickerVideoPlayers = new AppRulePicker(
                "Dedicated video players recognized when 'Keep Muted Fullscreen Video Players Open' is enabled under Smart Exemptions.",
                "Add video player process (e.g. vlc, mpv, Plex)...",
                _working.videoPlayerProcesses, true, _help, S,
                delegate { _working.videoPlayerProcesses = _pickerVideoPlayers.GetSelectedItems(); MarkDirty(); UpdateSubTabCounts(); });

            _pickerScreenSharePatterns = new AppRulePicker(
                "Visible window title text that indicates you are actively sharing your screen (e.g. browser or Zoom sharing indicator bars).",
                "Add screen-share window title phrase...",
                _working.screenShareWindowTitlePatterns, false, _help, S,
                delegate { _working.screenShareWindowTitlePatterns = _pickerScreenSharePatterns.GetSelectedItems(); MarkDirty(); UpdateSubTabCounts(); });

            _mediaSubPickers.Add(_pickerMusicKeywords);
            _mediaSubPickers.Add(_pickerBrowsers);
            _mediaSubPickers.Add(_pickerVideoPlayers);
            _mediaSubPickers.Add(_pickerScreenSharePatterns);

            for (int i = 0; i < _mediaSubPickers.Count; i++)
            {
                _mediaSubPickers[i].Visible = false;
                pickerHost.Controls.Add(_mediaSubPickers[i]);
            }

            _searchIndex.Add(new SearchEntry { Title = "Music Tab Keywords", Subtitle = "Browser tab titles ignored for audio blocking", Explanation = subHelps[0], PageIndex = 3, PageName = _pageTitles[3] });
            _searchIndex.Add(new SearchEntry { Title = "Recognized Web Browsers", Subtitle = "Chrome, Edge, Firefox, Brave, Opera, Arc", Explanation = subHelps[1], PageIndex = 3, PageName = _pageTitles[3] });
            _searchIndex.Add(new SearchEntry { Title = "Dedicated Video Players", Subtitle = "VLC, mpv, PotPlayer, Plex, Netflix", Explanation = subHelps[2], PageIndex = 3, PageName = _pageTitles[3] });
            _searchIndex.Add(new SearchEntry { Title = "Screen Share Phrases", Subtitle = "Window title indicators for active screen shares", Explanation = subHelps[3], PageIndex = 3, PageName = _pageTitles[3] });

            container.Controls.Add(pickerHost);
            container.Controls.Add(segHost);
            SelectMediaSubTab(0);
            return container;
        }

        private void SelectMediaSubTab(int index)
        {
            if (index < 0 || index >= _mediaSubPickers.Count) return;
            for (int i = 0; i < _mediaSubPickers.Count; i++)
                _mediaSubPickers[i].Visible = (i == index);
        }

        private void UpdateSubTabCounts()
        {
            var appLabels = new string[_appSubTitles.Length];
            for (int i = 0; i < _appSubTitles.Length && i < _appSubPickers.Count; i++)
                appLabels[i] = string.Format("{0} ({1})", _appSubTitles[i], _appSubPickers[i].SelectedCount);
            _appSubSeg.SetLabels(appLabels);

            var mediaLabels = new string[_mediaSubTitles.Length];
            for (int i = 0; i < _mediaSubTitles.Length && i < _mediaSubPickers.Count; i++)
                mediaLabels[i] = string.Format("{0} ({1})", _mediaSubTitles[i], _mediaSubPickers[i].SelectedCount);
            _mediaSubSeg.SetLabels(mediaLabels);

            UpdateSidebarSummary();
        }

        // ---------------------------------------------------------------------
        // Page 4: System & Logging
        // ---------------------------------------------------------------------
        private Panel BuildSystemLoggingPage()
        {
            Panel stack;
            var scroll = CreateScrollablePage(out stack);
            int y = 0;

            var gSys = CreateSectionGroup(stack, "Tray & Activity Logging", ref y);

            AddToggleRow(
                4, scroll, gSys,
                "Show System Tray Icon",
                "Display StillGuard's monitor icon in the Windows notification area.",
                "Shows a dark-teal monitor icon in your Windows system tray for one-click status, 1-hour pause, taskbar auto-hide toggle, and quick access to Settings. Restart StillGuard after changing this setting.",
                out _swTrayIcon,
                delegate(bool v) { _working.showTrayIcon = v; });

            AddToggleRow(
                4, scroll, gSys,
                "Enable Activity Logging",
                "Record lightweight minimization and status events to oled_protect.log.",
                "Writes timestamped entries whenever StillGuard minimizes idle windows, reloads settings, or pauses/resumes. Useful for verifying behavior and troubleshooting.",
                out _swLogEnabled,
                delegate(bool v) { _working.logEnabled = v; });

            AddSegmentedRow(
                4, scroll, gSys,
                "Maximum Log File Size",
                "Automatically rotates the log file once it reaches this size limit.",
                "Keeps disk usage minimal by automatically archiving oled_protect.log to oled_protect.log.old once the size cap is reached. Default: 512 KB.",
                new string[] { "128 KB", "256 KB", "512 KB (Default)", "1 MB", "2 MB" },
                new string[]
                {
                    "Compact log cap (128 KB) before automatic rotation.",
                    "Small log cap (256 KB) before automatic rotation.",
                    "Recommended default (512 KB) — retains weeks of lightweight status logs.",
                    "Larger log history (1024 KB) before automatic rotation.",
                    "Extended troubleshooting history (2048 KB) before automatic rotation."
                },
                out _logSizeSeg,
                delegate(int idx) { _working.maxLogSizeKB = _logSizeValues[idx]; });

            FinalizeSectionGroup(gSys, ref y);

            var gUtil = CreateSectionGroup(stack, "Quick Shortcuts", ref y);

            AddActionRow(
                4, scroll, gUtil,
                "Open Activity Log",
                "View recent StillGuard minimization events and status logs in Notepad.",
                "Open Log File", OledIconKind.Pulse,
                "Opens oled_protect.log in Notepad so you can inspect recent auto-minimize timestamps and configuration reloads.",
                PillButtonStyle.Secondary,
                delegate
                {
                    try
                    {
                        if (!File.Exists(_engine.LogPath))
                            _engine.Log("INFO", "Activity log opened from StillGuard Settings.");
                        Process.Start("notepad.exe", "\"" + _engine.LogPath + "\"");
                    }
                    catch (Exception ex)
                    {
                        MessageBox.Show("Could not open log file: " + ex.Message, "StillGuard", MessageBoxButtons.OK, MessageBoxIcon.Warning);
                    }
                });

            AddActionRow(
                4, scroll, gUtil,
                "Open StillGuard Folder",
                "Open the portable installation directory containing scripts and settings.",
                "Open Folder", OledIconKind.AppsGrid,
                "Opens StillGuard's folder in Windows File Explorer so you can run Install.bat, Uninstall.bat, or CheckStatus.bat directly.",
                PillButtonStyle.Secondary,
                delegate
                {
                    try { Process.Start("explorer.exe", "\"" + _engine.AppDir + "\""); }
                    catch (Exception ex)
                    {
                        MessageBox.Show("Could not open folder: " + ex.Message, "StillGuard", MessageBoxButtons.OK, MessageBoxIcon.Warning);
                    }
                });

            FinalizeSectionGroup(gUtil, ref y);
            return scroll;
        }

        private void UpdateLogSizeHighlight()
        {
            int best = 2;
            int bestDiff = int.MaxValue;
            for (int i = 0; i < _logSizeValues.Length; i++)
            {
                int diff = Math.Abs(_working.maxLogSizeKB - _logSizeValues[i]);
                if (diff < bestDiff) { bestDiff = diff; best = i; }
            }
            bool prev = _loadingUi;
            _loadingUi = true;
            _logSizeSeg.SelectedIndex = best;
            _loadingUi = prev;
        }

        // ---------------------------------------------------------------------
        // Page 5: Live Diagnostics Dashboard
        // ---------------------------------------------------------------------
        private Panel BuildLiveDiagnosticsPage()
        {
            Panel stack;
            var scroll = CreateScrollablePage(out stack);
            int y = 0;

            var gLive = CreateSectionGroup(stack, "Real-Time OLED Protection Monitor (Auto-Updates Every 2s)", ref y);

            AddDiagMetricRow(gLive, "Protection State",
                "Shows whether StillGuard is actively counting down, paused, or currently exempt due to media, gaming, calls, or recording.",
                out _diagStateVal);

            var idleRow = CreateSizedRow(gLive, S(70), new Padding(S(18), S(10), S(18), S(10)));
            var idleTitle = new Label
            {
                Text = "Idle Timer Progress",
                Location = new Point(S(18), S(11)),
                AutoSize = true,
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.TextPrimary,
                Font = new Font(OledTheme.TextFontFamily, 9.3f, FontStyle.Bold)
            };
            _diagIdleVal = new Label
            {
                Text = "0s / 300s",
                Location = new Point(idleRow.Width - S(200), S(11)),
                Size = new Size(S(182), S(20)),
                Anchor = AnchorStyles.Top | AnchorStyles.Right,
                TextAlign = ContentAlignment.MiddleRight,
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.Accent,
                Font = new Font(OledTheme.TextFontFamily, 9f, FontStyle.Bold)
            };
            _diagIdleBarTrack = new Panel
            {
                Location = new Point(S(18), S(42)),
                Size = new Size(idleRow.Width - S(36), S(10)),
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                BackColor = OledTheme.SurfaceElevated,
                Tag = "preserve_bg"
            };
            _diagIdleBarFill = new Panel
            {
                Location = new Point(0, 0),
                Size = new Size(0, S(10)),
                BackColor = OledTheme.Accent,
                Tag = "preserve_bg"
            };
            _diagIdleBarTrack.Controls.Add(_diagIdleBarFill);
            idleRow.Controls.Add(idleTitle);
            idleRow.Controls.Add(_diagIdleVal);
            idleRow.Controls.Add(_diagIdleBarTrack);
            gLive.Controls.Add(idleRow);
            _help.Register(idleRow, "Idle Timer Progress",
                "Visualizes your current keyboard/mouse idle duration against your configured Idle Timeout. When full (and no exemptions are active), StillGuard minimizes open windows.",
                true);

            AddDiagMetricRow(gLive, "Active Exemptions Right Now",
                "Lists any live audio streams, fullscreen Direct3D games, webcam/mic calls, or recording sessions currently preventing minimization.",
                out _diagExemptVal);

            AddDiagMetricRow(gLive, "Windows Taskbar Auto-Hide",
                "Reports the live Windows taskbar auto-hide setting currently applied to your desktop.",
                out _diagTaskbarVal);

            AddDiagMetricRow(gLive, "Foreground Window",
                "Shows the currently focused application and whether it covers the full monitor (fullscreen).",
                out _diagFgVal);

            AddDiagMetricRow(gLive, "Would Minimize Right Now?",
                "Evaluates whether StillGuard would trigger minimization right now based on your current idle time, exemptions, and open windows.",
                out _diagWouldMinVal);

            FinalizeSectionGroup(gLive, ref y);

            var gWin = CreateSectionGroup(stack, "Detected Visible Application Windows", ref y);

            AddDiagMetricRow(gWin, "Open Window Count",
                "Number of visible, non-minimized top-level application windows that StillGuard tracks for OLED protection.",
                out _diagWindowsVal);

            var listRow = CreateSizedRow(gWin, S(132), new Padding(S(18), S(10), S(18), S(10)));
            _diagWindowsListVal = new Label
            {
                Location = new Point(S(18), S(10)),
                Size = new Size(listRow.Width - S(36), S(112)),
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.TextSecondary,
                Font = new Font("Consolas", 8.5f),
                Text = "Scanning..."
            };
            listRow.Controls.Add(_diagWindowsListVal);
            gWin.Controls.Add(listRow);
            _help.Register(listRow, "Visible Windows List",
                "Preview of visible windows currently detected on your monitors. Any app in your Never Minimize list will be skipped when StillGuard sweeps your desktop.",
                true);

            AddActionRow(
                5, scroll, gWin,
                "Refresh Diagnostics Now",
                "Re-scan active audio, windows, and exemptions immediately.",
                "Refresh Now", OledIconKind.Refresh,
                "Forces an immediate refresh of the live diagnostic snapshot above.",
                PillButtonStyle.Secondary,
                delegate { RefreshLiveStatus(); });

            FinalizeSectionGroup(gWin, ref y);
            return scroll;
        }

        private void AddDiagMetricRow(Panel groupCard, string label, string hoverExplanation, out Label valueLabel)
        {
            var row = CreateSizedRow(groupCard, S(48), new Padding(S(18), S(8), S(18), S(8)));
            var nameLbl = new Label
            {
                Text = label,
                Location = new Point(S(18), S(14)),
                AutoSize = true,
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.TextPrimary,
                Font = new Font(OledTheme.TextFontFamily, 9.1f, FontStyle.Bold)
            };
            var valLbl = new Label
            {
                Text = "—",
                Location = new Point(S(230), S(14)),
                Size = new Size(row.Width - S(248), S(20)),
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                TextAlign = ContentAlignment.MiddleRight,
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.TextSecondary,
                Font = new Font(OledTheme.TextFontFamily, 9f),
                AutoEllipsis = true
            };
            row.Controls.Add(nameLbl);
            row.Controls.Add(valLbl);
            groupCard.Controls.Add(row);
            _help.Register(row, label, hoverExplanation, true);
            valueLabel = valLbl;
        }

        private void RefreshLiveStatus()
        {
            try
            {
                double idleSec = NativeApi.GetInputIdleSeconds();
                var report = _engine.EvaluateActivity(_working);
                bool tb = NativeApi.GetTaskbarAutoHide();
                int timeoutSec = Math.Max(10, _working.idleTimeoutSeconds);
                double ratio = Math.Min(1.0, Math.Max(0.0, idleSec / (double)timeoutSec));

                // Update Apple Music top-right "Now Protecting" capsule
                string primary;
                Color dot;
                if (_engine.IsManualPaused)
                {
                    primary = "Protection Paused";
                    dot = OledTheme.Warning;
                }
                else if (report.IsExemptActive)
                {
                    string firstReason = report.Reasons.Count > 0 ? report.Reasons[0] : "Activity";
                    primary = "Exempt  •  " + firstReason;
                    dot = OledTheme.Warning;
                }
                else
                {
                    primary = string.Format("Monitoring  •  Idle {0:F0}s / {1}s", idleSec, timeoutSec);
                    dot = OledTheme.Accent;
                }
                string secondary = string.Format("Taskbar {0}  •  {1} window{2}",
                    tb ? "Auto-Hide ON" : "Always On",
                    report.VisibleWindows.Count,
                    report.VisibleWindows.Count == 1 ? "" : "s");
                _nowCapsule.UpdateStatus(primary, secondary, dot, ratio, _engine.IsManualPaused);

                if (_activePageIndex != 5) return;

                _diagStateVal.Text = _engine.IsManualPaused
                    ? "Paused manually"
                    : (report.IsExemptActive ? "Exempt (Activity Detected)" : "Active (Monitoring)");
                _diagStateVal.ForeColor = report.IsExemptActive || _engine.IsManualPaused ? OledTheme.Warning : OledTheme.Success;

                _diagIdleVal.Text = string.Format("{0:F0}s / {1}s ({2:F1} min)", idleSec, timeoutSec, timeoutSec / 60.0);
                _diagIdleBarFill.Width = (int)Math.Round(_diagIdleBarTrack.Width * ratio);

                _diagExemptVal.Text = report.Reasons.Count > 0
                    ? string.Join(", ", report.Reasons.ToArray())
                    : "None — ready to protect when idle";
                _diagExemptVal.ForeColor = report.Reasons.Count > 0 ? OledTheme.Warning : OledTheme.Success;

                _diagTaskbarVal.Text = tb ? "Enabled (ON)" : "Disabled (OFF)";
                _diagTaskbarVal.ForeColor = tb ? OledTheme.Success : OledTheme.TextSecondary;

                if (report.Foreground != null)
                {
                    _diagFgVal.Text = string.Format("{0}{1} — {2}",
                        report.Foreground.ProcessName,
                        report.Foreground.IsFullscreen ? " [Fullscreen]" : "",
                        report.Foreground.Title);
                }
                else
                {
                    _diagFgVal.Text = "Desktop / None";
                }

                bool wouldMin = !report.IsExemptActive && idleSec >= timeoutSec && report.VisibleWindows.Count > 0;
                _diagWouldMinVal.Text = wouldMin ? "Yes (Ready to minimize)" : "No";
                _diagWouldMinVal.ForeColor = wouldMin ? OledTheme.Accent : OledTheme.TextSecondary;

                _diagWindowsVal.Text = report.VisibleWindows.Count + " visible window(s)";

                var sb = new StringBuilder();
                int shown = 0;
                foreach (var w in report.VisibleWindows.Take(6))
                {
                    string t = w.Title.Length > 58 ? w.Title.Substring(0, 58) + "..." : w.Title;
                    sb.AppendFormat("• [{0}]  {1}{2}", w.ProcessName, t, Environment.NewLine);
                    shown++;
                }
                if (report.VisibleWindows.Count > shown)
                    sb.AppendFormat("  ... and {0} more window(s)", report.VisibleWindows.Count - shown);
                if (shown == 0)
                    sb.Append("Desktop is currently clear (no visible app windows).");

                _diagWindowsListVal.Text = sb.ToString();
            }
            catch { }
        }

        // ---------------------------------------------------------------------
        // Sync Between AppConfig <-> UI Controls, Save, Reset, Dirty Prompt
        // ---------------------------------------------------------------------
        private void SyncControlsFromConfig()
        {
            _loadingUi = true;
            try
            {
                int idleMins = Math.Max(1, Math.Min(120, (int)Math.Round(_working.idleTimeoutSeconds / 60.0)));
                _idleSlider.Value = idleMins;
                _idleValuePill.Text = idleMins == 1 ? "1 min" : (idleMins + " min");
                _idleValuePill.Invalidate();
                UpdateIdlePresetHighlight();

                _swTaskbar.Checked = _taskbarAutoHide;

                int poll = Math.Max(1, Math.Min(30, _working.pollIntervalSeconds));
                _pollSlider.Value = poll;
                _pollValuePill.Text = poll + " sec";
                _pollValuePill.Invalidate();

                int cd = Math.Max(10, Math.Min(300, _working.recheckMinimizeCooldownSeconds));
                _cooldownSlider.Value = cd;
                _cooldownValuePill.Text = cd + " sec";
                _cooldownValuePill.Invalidate();

                _swAudioPlayback.Checked = _working.checkAudioPlayback;
                _swRequireVisibleAudio.Checked = _working.requireVisibleWindowForAudio;
                _swSilentFullscreenVideo.Checked = _working.exemptFullscreenVideoPlayersWhenSilent;
                UpdateAudioSensHighlight();

                _swD3DFullscreen.Checked = _working.checkD3DFullscreen;
                _swXInput.Checked = _working.checkGamepadInput;
                _swDirectInput.Checked = _working.checkDirectInputControllers;
                _swWebcam.Checked = _working.checkWebcamActive;
                _swMicrophone.Checked = _working.checkMicrophoneActive;
                _swRecordingShare.Checked = _working.checkScreenRecordingAndSharing;
                _swPresentationMode.Checked = _working.checkPresentationMode;
                _swDisplayRequired.Checked = _working.checkDisplayRequired;

                _pickerNeverBlock.SetSelectedItems(_working.neverBlockProcesses);
                _pickerMusicApps.SetSelectedItems(_working.ignoreAudioFromProcesses);
                _pickerRecordingApps.SetSelectedItems(_working.captureRecordingProcesses);
                _pickerNeverMinimize.SetSelectedItems(_working.neverMinimizeProcesses);
                _pickerMicUtilities.SetSelectedItems(_working.ignoreMicrophoneFromProcesses);
                _pickerExemptFg.SetSelectedItems(_working.exemptForegroundProcesses);

                _pickerMusicKeywords.SetSelectedItems(_working.ignoreMusicBrowserTitlePatterns);
                _pickerBrowsers.SetSelectedItems(_working.browserProcesses);
                _pickerVideoPlayers.SetSelectedItems(_working.videoPlayerProcesses);
                _pickerScreenSharePatterns.SetSelectedItems(_working.screenShareWindowTitlePatterns);
                UpdateSubTabCounts();

                _swTrayIcon.Checked = _working.showTrayIcon;
                _swLogEnabled.Checked = _working.logEnabled;
                UpdateLogSizeHighlight();
                UpdateSidebarSummary();
            }
            finally
            {
                _loadingUi = false;
            }
        }

        private void OnResetDefaultsClick()
        {
            var res = MessageBox.Show(
                "Reset all StillGuard timers, smart exemptions, and app lists to their recommended OLED-safe defaults?\n\nYou can still review changes before clicking Save Changes.",
                "Reset StillGuard Settings",
                MessageBoxButtons.YesNo,
                MessageBoxIcon.Question);
            if (res != DialogResult.Yes) return;

            _working = AppConfig.CreateDefault();
            _taskbarAutoHide = true;
            SyncControlsFromConfig();
            MarkDirty();
            UpdateHoverExplainer("Defaults Loaded",
                "Recommended OLED-safe defaults have been loaded into the editor. Click 'Save Changes' to commit them.");
        }

        private void OnSaveClick()
        {
            _working.neverBlockProcesses = _pickerNeverBlock.GetSelectedItems();
            _working.ignoreAudioFromProcesses = _pickerMusicApps.GetSelectedItems();
            _working.captureRecordingProcesses = _pickerRecordingApps.GetSelectedItems();
            _working.neverMinimizeProcesses = _pickerNeverMinimize.GetSelectedItems();
            _working.ignoreMicrophoneFromProcesses = _pickerMicUtilities.GetSelectedItems();
            _working.exemptForegroundProcesses = _pickerExemptFg.GetSelectedItems();
            _working.ignoreMusicBrowserTitlePatterns = _pickerMusicKeywords.GetSelectedItems();
            _working.browserProcesses = _pickerBrowsers.GetSelectedItems();
            _working.videoPlayerProcesses = _pickerVideoPlayers.GetSelectedItems();
            _working.screenShareWindowTitlePatterns = _pickerScreenSharePatterns.GetSelectedItems();

            NativeApi.SetTaskbarAutoHide(_taskbarAutoHide);

            if (_engine.SaveConfig(_working))
            {
                ClearDirtyUi();
                DialogResult = DialogResult.OK;
                Close();
            }
            else
            {
                MessageBox.Show(
                    "Could not save config.json. Please verify write permissions for the StillGuard folder.",
                    "StillGuard",
                    MessageBoxButtons.OK,
                    MessageBoxIcon.Error);
            }
        }

        private void OnFormClosingCheckDirty(object sender, FormClosingEventArgs e)
        {
            if (!_isDirty || DialogResult == DialogResult.OK) return;
            var res = MessageBox.Show(
                "You have unsaved changes. Save them before closing?",
                "StillGuard — Unsaved Changes",
                MessageBoxButtons.YesNoCancel,
                MessageBoxIcon.Question);

            if (res == DialogResult.Cancel)
            {
                e.Cancel = true;
            }
            else if (res == DialogResult.Yes)
            {
                e.Cancel = true;
                OnSaveClick();
            }
        }
    }

    // =========================================================================
    // Application Entry Point & System Tray Host
    // =========================================================================
    internal static class Program
    {
        private const string MutexName = @"Local\OledIdleProtect_SingleInstance";

        [STAThread]
        private static int Main(string[] args)
        {
            NativeApi.EnableDpiAwareness();

            bool dryRun = false;
            bool noTray = false;
            bool openSettings = false;
            string appDir = AppDomain.CurrentDomain.BaseDirectory;
            string configPath = Path.Combine(appDir, "config.json");

            for (int i = 0; i < args.Length; i++)
            {
                string a = args[i];
                if (a.Equals("--dry-run", StringComparison.OrdinalIgnoreCase) ||
                    a.Equals("--status", StringComparison.OrdinalIgnoreCase) ||
                    a.Equals("-DryRun", StringComparison.OrdinalIgnoreCase))
                {
                    dryRun = true;
                }
                else if (a.Equals("--no-tray", StringComparison.OrdinalIgnoreCase) ||
                         a.Equals("-NoTray", StringComparison.OrdinalIgnoreCase))
                {
                    noTray = true;
                }
                else if (a.Equals("--settings", StringComparison.OrdinalIgnoreCase) ||
                         a.Equals("--ui", StringComparison.OrdinalIgnoreCase) ||
                         a.Equals("-Settings", StringComparison.OrdinalIgnoreCase))
                {
                    openSettings = true;
                }
                else if ((a.Equals("--config", StringComparison.OrdinalIgnoreCase) ||
                          a.Equals("-ConfigPath", StringComparison.OrdinalIgnoreCase)) && i + 1 < args.Length)
                {
                    configPath = args[++i];
                }
            }

            var engine = new MonitorEngine(appDir, configPath);

            if (dryRun)
            {
                NativeApi.AttachConsole(NativeApi.ATTACH_PARENT_PROCESS);
                RunDryDiagnostics(engine);
                return 0;
            }

            if (openSettings)
            {
                Application.EnableVisualStyles();
                Application.SetCompatibleTextRenderingDefault(false);
                using (var icon = CreateTrayIcon())
                using (var form = new SettingsForm(engine, icon))
                {
                    Application.Run(form);
                }
                return 0;
            }

            bool createdNew;
            using (var mutex = new Mutex(true, MutexName, out createdNew))
            {
                if (!createdNew)
                {
                    engine.Log("INFO", "Another instance of StillGuard is already running. Exiting duplicate.");
                    return 0;
                }

                string pidFile = Path.Combine(appDir, "oled_protect.pid");
                try { File.WriteAllText(pidFile, Process.GetCurrentProcess().Id.ToString(), Encoding.ASCII); }
                catch { }

                bool useTray = !noTray && engine.Config.showTrayIcon;
                engine.Log("INFO", string.Format("StillGuard started (idleTimeout={0}s, poll={1}s, tray={2})",
                    engine.Config.idleTimeoutSeconds, engine.Config.pollIntervalSeconds, useTray));

                try
                {
                    if (useTray)
                    {
                        RunWithTray(engine);
                    }
                    else
                    {
                        while (true)
                        {
                            try { engine.Tick(); }
                            catch (Exception ex) { engine.Log("ERROR", "Tick error: " + ex.Message); }
                            Thread.Sleep(engine.Config.pollIntervalSeconds * 1000);
                        }
                    }
                }
                finally
                {
                    try { if (File.Exists(pidFile)) File.Delete(pidFile); } catch { }
                    try { mutex.ReleaseMutex(); } catch { }
                }
            }

            return 0;
        }

        private static void RunDryDiagnostics(MonitorEngine engine)
        {
            double inputIdle = NativeApi.GetInputIdleSeconds();
            bool controller = NativeApi.HasAnyControllerActivity(engine.Config.checkGamepadInput, engine.Config.checkDirectInputControllers);
            var report = engine.EvaluateActivity();
            bool taskbarAutoHide = NativeApi.GetTaskbarAutoHide();

            Console.WriteLine("=== StillGuard Diagnostics (Dry Run) ===");
            Console.WriteLine("Config File        : " + engine.ConfigPath);
            Console.WriteLine(string.Format("Idle Timeout       : {0}s ({1:F1} min)", engine.Config.idleTimeoutSeconds, engine.Config.idleTimeoutSeconds / 60.0));
            Console.WriteLine("Taskbar Auto-Hide  : " + (taskbarAutoHide ? "Enabled (ON)" : "Disabled (OFF)"));
            Console.WriteLine(string.Format("Current Input Idle : {0:F1}s", inputIdle));
            Console.WriteLine("Controller Active  : " + controller);
            Console.WriteLine("Exempt Active      : " + report.IsExemptActive);
            if (report.Reasons.Count > 0)
                Console.WriteLine("  Reasons          : " + string.Join(", ", report.Reasons.ToArray()));
            Console.WriteLine("Notification State : " + report.NotificationState + " (3=D3D Fullscreen)");
            if (report.Foreground != null)
            {
                Console.WriteLine(string.Format("Foreground Window  : {0} | Fullscreen={1} | Title='{2}'",
                    report.Foreground.ProcessName, report.Foreground.IsFullscreen, report.Foreground.Title));
            }
            Console.WriteLine("Visible App Windows: " + report.VisibleWindows.Count);
            foreach (var w in report.VisibleWindows.Take(10))
                Console.WriteLine(string.Format("  - [{0}] {1}", w.ProcessName, w.Title));
            if (report.VisibleWindows.Count > 10)
                Console.WriteLine(string.Format("  ... and {0} more", report.VisibleWindows.Count - 10));

            bool wouldMinimize = (inputIdle >= engine.Config.idleTimeoutSeconds) &&
                                 !report.IsExemptActive &&
                                 report.VisibleWindows.Count > 0;
            Console.WriteLine("Would Minimize Now : " + wouldMinimize);
        }

        private static Icon CreateTrayIcon()
        {
            using (var bmp = new Bitmap(16, 16))
            using (var g = Graphics.FromImage(bmp))
            using (var bgBrush = new SolidBrush(Color.FromArgb(255, 14, 18, 25)))
            using (var borderPen = new Pen(Color.FromArgb(255, 0, 196, 168), 1.5f))
            using (var dotBrush = new SolidBrush(Color.FromArgb(255, 20, 223, 192)))
            {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.Clear(Color.Transparent);
                g.FillRectangle(bgBrush, 1, 2, 14, 10);
                g.DrawRectangle(borderPen, 1, 2, 13, 9);
                g.FillEllipse(dotBrush, 6, 5, 4, 4);
                g.DrawLine(borderPen, 5, 13, 11, 13);
                IntPtr hIcon = bmp.GetHicon();
                return Icon.FromHandle(hIcon);
            }
        }

        private static void RunWithTray(MonitorEngine engine)
        {
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);

            var trayIcon = new NotifyIcon();
            trayIcon.Icon = CreateTrayIcon();
            trayIcon.Text = "StillGuard: Active";
            trayIcon.Visible = true;

            var menu = new ContextMenuStrip
            {
                Renderer = new DarkMenuRenderer(),
                BackColor = OledTheme.Surface,
                ForeColor = OledTheme.TextPrimary,
                ShowImageMargin = true
            };
            var statusItem = new ToolStripMenuItem("Status: Active") { Enabled = false };
            var settingsItem = new ToolStripMenuItem("Open StillGuard Settings...")
            {
                Font = new Font("Segoe UI", 9f, FontStyle.Bold)
            };
            var pauseItem = new ToolStripMenuItem("Pause for 1 Hour");
            var minNowItem = new ToolStripMenuItem("Minimize All Now");
            var taskbarItem = new ToolStripMenuItem("Auto-Hide Taskbar")
            {
                CheckOnClick = true,
                Checked = NativeApi.GetTaskbarAutoHide()
            };
            var openLogItem = new ToolStripMenuItem("Open Activity Log");
            var openFolderItem = new ToolStripMenuItem("Open App Folder");
            var exitItem = new ToolStripMenuItem("Exit StillGuard");

            SettingsForm openSettingsForm = null;

            Action<string> updateStatus = delegate(string text)
            {
                string full = "StillGuard: " + text;
                trayIcon.Text = full.Length > 63 ? full.Substring(0, 63) : full;
                statusItem.Text = "Status: " + text;
                pauseItem.Text = engine.IsManualPaused ? "Resume Protection" : "Pause for 1 Hour";
                taskbarItem.Checked = NativeApi.GetTaskbarAutoHide();
            };

            Action showSettingsWindow = delegate
            {
                if (openSettingsForm != null && !openSettingsForm.IsDisposed)
                {
                    openSettingsForm.BringToFront();
                    openSettingsForm.Activate();
                    return;
                }
                openSettingsForm = new SettingsForm(engine, trayIcon.Icon);
                openSettingsForm.FormClosed += delegate
                {
                    openSettingsForm = null;
                    try { updateStatus(engine.Tick()); } catch { }
                };
                openSettingsForm.Show();
                openSettingsForm.BringToFront();
                openSettingsForm.Activate();
            };

            settingsItem.Click += delegate { showSettingsWindow(); };
            trayIcon.DoubleClick += delegate { showSettingsWindow(); };

            pauseItem.Click += delegate
            {
                if (engine.IsManualPaused)
                {
                    engine.IsManualPaused = false;
                    engine.PausedUntil = DateTime.MinValue;
                    engine.Log("INFO", "User resumed protection from tray.");
                    updateStatus("Active");
                }
                else
                {
                    engine.IsManualPaused = true;
                    engine.PausedUntil = DateTime.Now.AddHours(1);
                    engine.Log("INFO", "User paused protection for 1 hour from tray.");
                    updateStatus("Paused (60m left)");
                }
            };

            minNowItem.Click += delegate
            {
                int c = engine.MinimizeAllApps();
                engine.Log("INFO", string.Format("Manual Minimize All -> {0} window(s).", c));
            };

            taskbarItem.Click += delegate
            {
                bool enable = taskbarItem.Checked;
                NativeApi.SetTaskbarAutoHide(enable);
                engine.Log("INFO", "User toggled taskbar auto-hide: " + (enable ? "ON" : "OFF"));
            };

            openLogItem.Click += delegate
            {
                if (!File.Exists(engine.LogPath))
                    engine.Log("INFO", "Activity log opened by user.");
                Process.Start("notepad.exe", "\"" + engine.LogPath + "\"");
            };

            openFolderItem.Click += delegate
            {
                Process.Start("explorer.exe", "\"" + engine.AppDir + "\"");
            };

            exitItem.Click += delegate
            {
                engine.Log("INFO", "Exited by user from tray.");
                trayIcon.Visible = false;
                Application.Exit();
            };

            menu.Items.Add(statusItem);
            menu.Items.Add(new ToolStripSeparator());
            menu.Items.Add(settingsItem);
            menu.Items.Add(pauseItem);
            menu.Items.Add(minNowItem);
            menu.Items.Add(taskbarItem);
            menu.Items.Add(new ToolStripSeparator());
            menu.Items.Add(openLogItem);
            menu.Items.Add(openFolderItem);
            menu.Items.Add(new ToolStripSeparator());
            menu.Items.Add(exitItem);

            trayIcon.ContextMenuStrip = menu;

            var timer = new System.Windows.Forms.Timer();
            timer.Interval = engine.Config.pollIntervalSeconds * 1000;
            timer.Tick += delegate
            {
                try
                {
                    string status = engine.Tick();
                    updateStatus(status);
                    int desiredMs = engine.Config.pollIntervalSeconds * 1000;
                    if (timer.Interval != desiredMs) timer.Interval = desiredMs;
                }
                catch (Exception ex)
                {
                    engine.Log("ERROR", "Monitor tick error: " + ex.Message);
                }
            };
            timer.Start();

            try { updateStatus(engine.Tick()); }
            catch (Exception ex) { engine.Log("ERROR", "Initial tick error: " + ex.Message); }

            Application.Run();
            timer.Stop();
            timer.Dispose();
            trayIcon.Visible = false;
            trayIcon.Dispose();
        }
    }
}
