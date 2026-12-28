using System;
using System.Runtime.InteropServices;

namespace CatCursorApp
{
    // =========================================================================
    // Win32 Native Interop (Layered Window, Global Mouse Hook, Busy Cursor)
    // =========================================================================
    internal static class Native
    {
        public const int WS_EX_LAYERED = 0x00080000;
        public const int WS_EX_TRANSPARENT = 0x00000020;
        public const int WS_EX_TOPMOST = 0x00000008;
        public const int WS_EX_TOOLWINDOW = 0x00000080;
        public const int WS_EX_NOACTIVATE = 0x08000000;
        public const int WS_EX_COMPOSITED = 0x02000000;

        public const int ULW_ALPHA = 0x02;
        public const byte AC_SRC_OVER = 0x00;
        public const byte AC_SRC_ALPHA = 0x01;

        public const int WM_INPUT = 0x00FF;
        public const int WM_KEYDOWN = 0x0100;
        public const int WM_SYSKEYDOWN = 0x0104;
        public const ushort VK_BACK = 0x08;
        public const ushort VK_RETURN = 0x0D;
        public const ushort VK_DELETE = 0x2E;
        public const uint RIDEV_INPUTSINK = 0x00000100;
        public const uint RID_INPUT = 0x10000003;
        public const uint RIM_TYPEMOUSE = 0;
        public const uint RIM_TYPEKEYBOARD = 1;
        public const ushort RI_KEY_BREAK = 0x0001;
        public const ushort RI_MOUSE_LEFT_BUTTON_DOWN = 0x0001;
        public const ushort RI_MOUSE_LEFT_BUTTON_UP = 0x0002;
        public const ushort RI_MOUSE_RIGHT_BUTTON_DOWN = 0x0004;
        public const ushort RI_MOUSE_MIDDLE_BUTTON_DOWN = 0x0010;
        public const ushort RI_MOUSE_WHEEL = 0x0400;

        public const int IDC_WAIT = 32514;
        public const int IDC_HAND = 32649;
        public const int IDC_APPSTARTING = 32650;
        public const int SM_CXSMICON = 49;
        public const int SM_CYSMICON = 50;
        public const int SM_CXICON = 11;

        [StructLayout(LayoutKind.Sequential)]
        public struct RAWINPUTDEVICE
        {
            public ushort usUsagePage;
            public ushort usUsage;
            public uint dwFlags;
            public IntPtr hwndTarget;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct RAWINPUTHEADER
        {
            public uint dwType;
            public uint dwSize;
            public IntPtr hDevice;
            public IntPtr wParam;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct RAWKEYBOARD
        {
            public ushort MakeCode;
            public ushort Flags;
            public ushort Reserved;
            public ushort VKey;
            public uint Message;
            public uint ExtraInformation;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct RAWMOUSE
        {
            public ushort usFlags;
            public ushort usPad; // 2-byte alignment padding before ulButtons union in winuser.h
            public ushort usButtonFlags;
            public ushort usButtonData;
            public uint ulRawButtons;
            public int lLastX;
            public int lLastY;
            public uint ulExtraInformation;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct RAWINPUT_MOUSE
        {
            public RAWINPUTHEADER header;
            public RAWMOUSE mouse;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct RAWINPUT_KEYBOARD
        {
            public RAWINPUTHEADER header;
            public RAWKEYBOARD keyboard;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct POINT
        {
            public int x;
            public int y;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct SIZE
        {
            public int cx;
            public int cy;
        }

        [StructLayout(LayoutKind.Sequential, Pack = 1)]
        public struct BLENDFUNCTION
        {
            public byte BlendOp;
            public byte BlendFlags;
            public byte SourceConstantAlpha;
            public byte AlphaFormat;
        }


        [StructLayout(LayoutKind.Sequential)]
        public struct CURSORINFO
        {
            public int cbSize;
            public int flags;
            public IntPtr hCursor;
            public POINT ptScreenPos;
        }

        [DllImport("user32.dll", SetLastError = true)]
        public static extern bool UpdateLayeredWindow(
            IntPtr hwnd, IntPtr hdcDst, ref POINT pptDst, ref SIZE psize,
            IntPtr hdcSrc, ref POINT pptSrc, int crKey, ref BLENDFUNCTION pblend, int dwFlags);

        [DllImport("user32.dll", SetLastError = true)]
        public static extern IntPtr GetDC(IntPtr hWnd);

        [DllImport("user32.dll", SetLastError = true)]
        public static extern int ReleaseDC(IntPtr hWnd, IntPtr hDC);

        [DllImport("gdi32.dll", SetLastError = true)]
        public static extern IntPtr CreateCompatibleDC(IntPtr hDC);

        [DllImport("gdi32.dll", SetLastError = true)]
        public static extern bool DeleteDC(IntPtr hdc);

        [DllImport("gdi32.dll", SetLastError = true)]
        public static extern IntPtr SelectObject(IntPtr hDC, IntPtr hObject);

        [DllImport("gdi32.dll", SetLastError = true)]
        public static extern bool DeleteObject(IntPtr hObject);

        [DllImport("user32.dll", SetLastError = true)]
        public static extern bool RegisterRawInputDevices(RAWINPUTDEVICE[] pRawInputDevices, uint uiNumDevices, uint cbSize);

        [DllImport("user32.dll", SetLastError = true)]
        public static extern uint GetRawInputData(IntPtr hRawInput, uint uiCommand, IntPtr pData, ref uint pcbSize, uint cbSizeHeader);

        [DllImport("user32.dll")]
        public static extern bool GetCursorPos(out POINT lpPoint);

        [DllImport("user32.dll")]
        public static extern bool GetCursorInfo(out CURSORINFO pci);

        [DllImport("user32.dll")]
        public static extern IntPtr LoadCursor(IntPtr hInstance, IntPtr lpCursorName);

        private static System.Windows.Forms.Cursor _systemHandCursor;
        public static System.Windows.Forms.Cursor SystemHandCursor
        {
            get
            {
                if (_systemHandCursor == null)
                {
                    IntPtr h = LoadCursor(IntPtr.Zero, (IntPtr)IDC_HAND);
                    _systemHandCursor = (h != IntPtr.Zero)
                        ? new System.Windows.Forms.Cursor(h)
                        : System.Windows.Forms.Cursors.Hand;
                }
                return _systemHandCursor;
            }
        }

        [DllImport("user32.dll")]
        public static extern bool SetProcessDPIAware();

        [DllImport("user32.dll")]
        public static extern short GetAsyncKeyState(int vKey);

        [DllImport("user32.dll")]
        public static extern bool DestroyIcon(IntPtr handle);
        [DllImport("user32.dll")]
        public static extern int GetSystemMetrics(int nIndex);

        [DllImport("winmm.dll")]
        public static extern uint timeBeginPeriod(uint uPeriod);

        [DllImport("winmm.dll")]
        public static extern uint timeEndPeriod(uint uPeriod);

        public static readonly IntPtr HWND_TOPMOST = new IntPtr(-1);
        public const uint SWP_NOSIZE = 0x0001;
        public const uint SWP_NOMOVE = 0x0002;
        public const uint SWP_NOACTIVATE = 0x0010;

        [DllImport("user32.dll", SetLastError = true)]
        public static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int X, int Y, int cx, int cy, uint uFlags);

        [StructLayout(LayoutKind.Sequential)]
        public struct BITMAPINFOHEADER
        {
            public uint biSize;
            public int biWidth;
            public int biHeight;
            public ushort biPlanes;
            public ushort biBitCount;
            public uint biCompression;
            public uint biSizeImage;
            public int biXPelsPerMeter;
            public int biYPelsPerMeter;
            public uint biClrUsed;
            public uint biClrImportant;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct BITMAPINFO
        {
            public BITMAPINFOHEADER bmiHeader;
            public uint bmiColors;
        }

        [DllImport("gdi32.dll", SetLastError = true)]
        public static extern IntPtr CreateDIBSection(
            IntPtr hdc, ref BITMAPINFO pbmi, uint iUsage, out IntPtr ppvBits, IntPtr hSection, uint dwOffset);

        [DllImport("kernel32.dll")]
        public static extern bool SetProcessWorkingSetSize(IntPtr hProcess, IntPtr dwMinimumWorkingSetSize, IntPtr dwMaximumWorkingSetSize);

        [DllImport("dwmapi.dll")]
        public static extern int DwmFlush();

        public const int WM_APP = 0x8000;
        public const int WM_APP_VSYNC = WM_APP + 17;
        public static readonly IntPtr HWND_BROADCAST = new IntPtr(0xffff);

        [DllImport("user32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
        public static extern int RegisterWindowMessage(string lpString);

        [DllImport("user32.dll", SetLastError = true)]
        public static extern bool PostMessage(IntPtr hWnd, int msg, IntPtr wParam, IntPtr lParam);

        [StructLayout(LayoutKind.Sequential)]
        public struct RECT
        {
            public int Left, Top, Right, Bottom;
        }

        [StructLayout(LayoutKind.Sequential)]
        public struct MONITORINFO
        {
            public int cbSize;
            public RECT rcMonitor;
            public RECT rcWork;
            public uint dwFlags;
        }

        public const uint MONITOR_DEFAULTTONEAREST = 2;

        [DllImport("user32.dll")]
        public static extern IntPtr MonitorFromPoint(POINT pt, uint dwFlags);

        [DllImport("user32.dll")]
        public static extern IntPtr MonitorFromWindow(IntPtr hwnd, uint dwFlags);

        [DllImport("user32.dll", SetLastError = true)]
        public static extern bool GetMonitorInfo(IntPtr hMonitor, ref MONITORINFO lpmi);

        public const int GWL_STYLE = -16;
        public const int GWL_EXSTYLE = -20;
        public const int WM_MOUSEACTIVATE = 0x0021;
        public const int MA_NOACTIVATE = 3;
        public const int WM_NCLBUTTONDOWN = 0x00A1;
        public const int HTCAPTION = 2;
        public const int WM_LBUTTONDOWN = 0x0201;
        public const int WM_LBUTTONUP = 0x0202;
        public const int WS_MINIMIZEBOX = 0x00020000;
        public const int CS_DROPSHADOW = 0x00020000;
        public const int WS_CAPTION = 0x00C00000;
        public const int WS_THICKFRAME = 0x00040000;
        public const int DWMWA_EXTENDED_FRAME_BOUNDS = 9;
        public const int DWMWA_CLOAKED = 14;
        public const uint GW_HWNDPREV = 3;
        public const uint GW_OWNER = 4;
        public const uint LWA_ALPHA = 0x2;
        public const int DWMWA_WINDOW_CORNER_PREFERENCE = 33;
        public const int DWMWCP_ROUND = 2;
        public const int DWMWA_BORDER_COLOR = 34;
        public const int DWMWA_CAPTION_COLOR = 35;
        public const int DWMWA_TEXT_COLOR = 36;

        [DllImport("user32.dll")]
        public static extern IntPtr SendMessage(IntPtr hWnd, int msg, IntPtr wParam, IntPtr lParam);

        [DllImport("dwmapi.dll")]
        public static extern int DwmSetWindowAttribute(IntPtr hwnd, int dwAttribute, ref int pvAttribute, int cbAttribute);

        public static void TrySetWindowCaptionColor(IntPtr hwnd, System.Drawing.Color captionBg, System.Drawing.Color textColor)
        {
            try
            {
                if (hwnd == IntPtr.Zero) return;
                // COLORREF is 0x00BBGGRR
                int bgRef = captionBg.R | (captionBg.G << 8) | (captionBg.B << 16);
                int txtRef = textColor.R | (textColor.G << 8) | (textColor.B << 16);
                DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, ref bgRef, 4);
                DwmSetWindowAttribute(hwnd, DWMWA_TEXT_COLOR, ref txtRef, 4);
            }
            catch { }
        }

        public static bool TryEnableRoundedWindow(IntPtr hwnd, System.Drawing.Color borderColor)
        {
            try
            {
                if (hwnd == IntPtr.Zero) return false;
                int pref = DWMWCP_ROUND;
                int hr = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, ref pref, 4);
                int borderRef = borderColor.R | (borderColor.G << 8) | (borderColor.B << 16);
                DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, ref borderRef, 4);
                return hr == 0;
            }
            catch { return false; }
        }

        public static void DragWindow(IntPtr hwnd)
        {
            if (hwnd == IntPtr.Zero) return;
            ReleaseCapture();
            SendMessage(hwnd, WM_NCLBUTTONDOWN, (IntPtr)HTCAPTION, IntPtr.Zero);
        }

        public const int QUNS_RUNNING_D3D_FULL_SCREEN = 3;
        public const int QUNS_PRESENTATION_MODE = 4;

        [DllImport("user32.dll")]
        public static extern IntPtr GetForegroundWindow();

        [DllImport("user32.dll")]
        public static extern bool GetWindowRect(IntPtr hWnd, out RECT lpRect);

        [DllImport("user32.dll")]
        public static extern int GetWindowLong(IntPtr hWnd, int nIndex);

        [DllImport("user32.dll")]
        public static extern int SetWindowLong(IntPtr hWnd, int nIndex, int dwNewLong);

        [DllImport("user32.dll")]
        public static extern IntPtr SetCapture(IntPtr hWnd);

        [DllImport("user32.dll")]
        public static extern bool ReleaseCapture();

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        public static extern int GetClassName(IntPtr hWnd, System.Text.StringBuilder lpClassName, int nMaxCount);

        [DllImport("user32.dll")]
        public static extern bool IsWindow(IntPtr hWnd);

        [DllImport("user32.dll")]
        public static extern IntPtr GetWindow(IntPtr hWnd, uint uCmd);

        [DllImport("user32.dll")]
        public static extern bool GetLayeredWindowAttributes(IntPtr hwnd, out uint pcrKey, out byte pbAlpha, out uint pdwFlags);

        [DllImport("user32.dll")]
        public static extern bool IsIconic(IntPtr hWnd);

        [DllImport("user32.dll")]
        public static extern bool IsWindowVisible(IntPtr hWnd);

        public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);

        [DllImport("user32.dll")]
        public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);

        [DllImport("dwmapi.dll")]
        public static extern int DwmGetWindowAttribute(IntPtr hwnd, int dwAttribute, out RECT pvAttribute, int cbAttribute);

        [DllImport("dwmapi.dll")]
        public static extern int DwmGetWindowAttribute(IntPtr hwnd, int dwAttribute, out int pvAttribute, int cbAttribute);

        [DllImport("shell32.dll")]
        public static extern int SHQueryUserNotificationState(out int pquns);

        private static readonly System.Text.StringBuilder _classBuf = new System.Text.StringBuilder(128);
        [ThreadStatic]
        private static float[] _occStarts;
        [ThreadStatic]
        private static float[] _occEnds;

        public static bool IsShellDesktopClass(IntPtr hwnd)
        {
            if (hwnd == IntPtr.Zero) return true;
            _classBuf.Length = 0;
            if (GetClassName(hwnd, _classBuf, _classBuf.Capacity) <= 0) return false;
            string cls = _classBuf.ToString();
            return cls == "Progman" || cls == "WorkerW" || cls == "Shell_TrayWnd"
                || cls == "Shell_SecondaryTrayWnd" || cls == "DV2ControlHost"
                || cls == "Windows.UI.Core.CoreWindow" || cls == "NotifyIconOverflowWindow";
        }

        public static bool TryGetVisibleWindowBounds(IntPtr hwnd, out RECT rect)
        {
            rect = new RECT();
            if (hwnd == IntPtr.Zero || !IsWindow(hwnd) || !IsWindowVisible(hwnd) || IsIconic(hwnd)) return false;
            int cloaked;
            if (DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, out cloaked, 4) == 0 && cloaked != 0)
                return false;
            int hr = DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, out rect, Marshal.SizeOf(typeof(RECT)));
            if (hr == 0 && (rect.Right - rect.Left) > 80 && (rect.Bottom - rect.Top) > 60)
                return true;
            return GetWindowRect(hwnd, out rect) && (rect.Right - rect.Left) > 80 && (rect.Bottom - rect.Top) > 60;
        }

        public static bool IsShadowOrOverlayShell(IntPtr hwnd)
        {
            if (IsShellDesktopClass(hwnd)) return true;
            int exStyle = GetWindowLong(hwnd, GWL_EXSTYLE);
            if ((exStyle & (WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW)) != 0)
                return true;

            bool isShadowLikeName = false;
            _classBuf.Length = 0;
            if (GetClassName(hwnd, _classBuf, _classBuf.Capacity) > 0)
            {
                string cls = _classBuf.ToString();
                if (cls.IndexOf("Shadow", StringComparison.OrdinalIgnoreCase) >= 0)
                    return true;
                isShadowLikeName = cls.IndexOf("Popup", StringComparison.OrdinalIgnoreCase) >= 0
                    || cls.IndexOf("ToolTip", StringComparison.OrdinalIgnoreCase) >= 0;
            }

            if ((exStyle & WS_EX_LAYERED) != 0)
            {
                uint crKey;
                byte bAlpha;
                uint flags;
                if (GetLayeredWindowAttributes(hwnd, out crKey, out bAlpha, out flags))
                {
                    if ((flags & LWA_ALPHA) != 0 && bAlpha < 20)
                        return true;
                }
                else
                {
                    // UpdateLayeredWindow per-pixel alpha shell: filter only auxiliary shadow/popup/owned shells,
                    // avoiding false positives on standalone borderless layered main apps.
                    int style = GetWindowLong(hwnd, GWL_STYLE);
                    if ((style & WS_CAPTION) != WS_CAPTION && (style & WS_THICKFRAME) == 0)
                    {
                        bool hasOwner = (GetWindow(hwnd, GW_OWNER) != IntPtr.Zero);
                        bool hasAuxEx = (exStyle & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE)) != 0;
                        if (hasOwner || hasAuxEx || isShadowLikeName)
                            return true;
                    }
                }
            }
            return false;
        }

        public static bool IsOpaqueOccluderWindow(IntPtr hwnd, IntPtr ignore1, IntPtr ignore2, IntPtr ignore3)
        {
            return IsOpaqueOccluderWindow(hwnd, IntPtr.Zero, ignore1, ignore2, ignore3);
        }

        public static bool IsOpaqueOccluderWindow(IntPtr hwnd, IntPtr targetHwnd, IntPtr ignore1, IntPtr ignore2, IntPtr ignore3)
        {
            if (hwnd == IntPtr.Zero || hwnd == ignore1 || hwnd == ignore2 || hwnd == ignore3 || hwnd == targetHwnd)
                return false;
            if (IsShadowOrOverlayShell(hwnd))
                return false;
            if (targetHwnd != IntPtr.Zero)
            {
                if (GetWindow(hwnd, GW_OWNER) == targetHwnd || GetWindow(targetHwnd, GW_OWNER) == hwnd)
                {
                    int exStyle = GetWindowLong(hwnd, GWL_EXSTYLE);
                    int style = GetWindowLong(hwnd, GWL_STYLE);
                    if ((exStyle & WS_EX_LAYERED) != 0 || (style & WS_CAPTION) != WS_CAPTION)
                        return false;
                }
            }
            return true;
        }

        public static bool IsTopEdgeStripOccluded(
            IntPtr targetHwnd, float catX, int topY, float footHalfW,
            IntPtr ignore1, IntPtr ignore2, IntPtr ignore3)
        {
            if (targetHwnd == IntPtr.Zero || !IsWindow(targetHwnd)) return true;

            float stripL = catX - footHalfW;
            float stripR = catX + footHalfW;
            float stripW = footHalfW * 2f;
            if (stripW <= 0.1f) return false;

            float[] starts = _occStarts;
            float[] ends = _occEnds;
            if (starts == null)
            {
                starts = new float[64];
                ends = new float[64];
                _occStarts = starts;
                _occEnds = ends;
            }
            int count = 0;

            IntPtr cur = GetWindow(targetHwnd, GW_HWNDPREV);
            int steps = 0;
            while (cur != IntPtr.Zero && steps++ < 512)
            {
                if (IsOpaqueOccluderWindow(cur, targetHwnd, ignore1, ignore2, ignore3))
                {
                    RECT r;
                    if (TryGetVisibleWindowBounds(cur, out r))
                    {
                        if (r.Top <= topY + 10 && r.Bottom >= topY - 12)
                        {
                            if (r.Left <= catX && r.Right >= catX)
                                return true;

                            float ovL = (r.Left > stripL) ? r.Left : stripL;
                            float ovR = (r.Right < stripR) ? r.Right : stripR;
                            if (ovR > ovL && count < starts.Length)
                            {
                                starts[count] = ovL;
                                ends[count] = ovR;
                                count++;
                            }
                        }
                    }
                }
                cur = GetWindow(cur, GW_HWNDPREV);
            }

            if (count == 0) return false;

            // Insertion sort intervals by start (zero-GC, typically 1-4 entries)
            for (int i = 1; i < count; i++)
            {
                float s = starts[i];
                float e = ends[i];
                int j = i - 1;
                while (j >= 0 && starts[j] > s)
                {
                    starts[j + 1] = starts[j];
                    ends[j + 1] = ends[j];
                    j--;
                }
                starts[j + 1] = s;
                ends[j + 1] = e;
            }

            float curL = starts[0];
            float curR = ends[0];
            float covered = 0f;
            for (int i = 1; i < count; i++)
            {
                if (starts[i] <= curR)
                {
                    if (ends[i] > curR) curR = ends[i];
                }
                else
                {
                    covered += (curR - curL);
                    curL = starts[i];
                    curR = ends[i];
                }
            }
            covered += (curR - curL);

            return covered > stripW * 0.5f;
        }

        // Find the highest visible top-level window top border below (x, catY) to catch a dropped cat, else taskbar shelf!
        public static void FindDropLedgeBelow(
            float x, float catY, System.Drawing.Rectangle workArea,
            IntPtr ignore1, IntPtr ignore2, float scale,
            out float landY, out IntPtr landHwnd)
        {
            FindDropLedgeBelow(x, catY, workArea, ignore1, ignore2, IntPtr.Zero, IntPtr.Zero, scale, out landY, out landHwnd);
        }

        public static void FindDropLedgeBelow(
            float x, float catY, System.Drawing.Rectangle workArea,
            IntPtr ignore1, IntPtr ignore2, IntPtr ignore3, IntPtr excludeHwnd, float scale,
            out float landY, out IntPtr landHwnd)
        {
            float floorY = workArea.Bottom - 34f * scale;
            float bestY = floorY;
            IntPtr bestHwnd = IntPtr.Zero;
            int minTop = workArea.Top + (int)(58f * scale + 6f);
            int maxTop = workArea.Bottom - (int)(60f * scale);

            EnumWindows((hwnd, lParam) =>
            {
                if (hwnd == excludeHwnd) return true;
                if (!IsOpaqueOccluderWindow(hwnd, IntPtr.Zero, ignore1, ignore2, ignore3)) return true;
                RECT r;
                if (!TryGetVisibleWindowBounds(hwnd, out r)) return true;
                int w = r.Right - r.Left;
                int h = r.Bottom - r.Top;
                if (w < 220 || h < 120) return true;
                if (x >= r.Left + 26f * scale && x <= r.Right - 26f * scale)
                {
                    if (r.Top >= minTop && r.Top <= maxTop)
                    {
                        float ledgeY = r.Top - 16f * scale;
                        if (ledgeY >= catY - 12f * scale && ledgeY < bestY)
                        {
                            if (!IsTopEdgeStripOccluded(hwnd, x, r.Top, 24f * scale, ignore1, ignore2, ignore3))
                            {
                                bestY = ledgeY;
                                bestHwnd = hwnd;
                            }
                        }
                    }
                    // If this higher Z-order opaque window already completely covers the area below catY, stop checking buried windows behind it
                    if (r.Top < catY - 12f * scale && r.Bottom > bestY)
                    {
                        return false;
                    }
                }
                return true;
            }, IntPtr.Zero);

            landY = bestY;
            landHwnd = bestHwnd;
        }

        public static bool IsForegroundFullscreen(IntPtr ignoreHwnd1, IntPtr ignoreHwnd2)
        {
            try
            {
                int quns;
                if (SHQueryUserNotificationState(out quns) == 0)
                {
                    if (quns == QUNS_RUNNING_D3D_FULL_SCREEN || quns == QUNS_PRESENTATION_MODE)
                        return true;
                }

                IntPtr fg = GetForegroundWindow();
                if (fg == IntPtr.Zero || fg == ignoreHwnd1 || fg == ignoreHwnd2) return false;
                if (IsShellDesktopClass(fg) || IsIconic(fg) || !IsWindowVisible(fg)) return false;

                RECT r;
                if (!GetWindowRect(fg, out r)) return false;

                IntPtr hMon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
                if (hMon == IntPtr.Zero) return false;
                MONITORINFO mi = new MONITORINFO();
                mi.cbSize = Marshal.SizeOf(typeof(MONITORINFO));
                if (!GetMonitorInfo(hMon, ref mi)) return false;

                RECT m = mi.rcMonitor;
                bool coversMonitor = r.Left <= m.Left + 2 && r.Top <= m.Top + 2
                                     && r.Right >= m.Right - 2 && r.Bottom >= m.Bottom - 2;
                if (!coversMonitor) return false;

                // Normal maximized desktop apps retain BOTH WS_CAPTION and WS_THICKFRAME;
                // F11 / YouTube / Bilibili / borderless fullscreen games strip caption or thickframe (or cover exact monitor beyond taskbar)
                int style = GetWindowLong(fg, GWL_STYLE);
                bool hasCaption = (style & WS_CAPTION) == WS_CAPTION;
                bool hasThickFrame = (style & WS_THICKFRAME) != 0;
                if (!hasCaption || !hasThickFrame) return true;

                // If taskbar is visible (rcWork smaller than rcMonitor), a window covering ALL of rcMonitor is true fullscreen
                bool taskbarExists = (mi.rcWork.Bottom < m.Bottom - 4) || (mi.rcWork.Top > m.Top + 4)
                                     || (mi.rcWork.Left > m.Left + 4) || (mi.rcWork.Right < m.Right - 4);
                return taskbarExists;
            }
            catch
            {
                return false;
            }
        }
    }
}
