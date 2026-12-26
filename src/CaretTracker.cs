using System;
using System.Diagnostics;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows;
using System.Windows.Automation;
using System.Windows.Automation.Text;
using System.Windows.Forms;

namespace CatCursorApp
{
    /// <summary>
    /// Non-blocking background tracker for the active text typing caret (|) screen position.
    /// Chains Win32 GetGUIThreadInfo -> MSAA OBJID_CARET (Chromium/Electron/WeChat/Qt) ->
    /// Windows UI Automation TextPattern (with 1-char-back range fallback for collapsed carets).
    /// Sleeps completely at 0% CPU when not typing; render thread reads a lock-free snapshot.
    /// </summary>
    internal sealed class CaretTracker : IDisposable
    {
        private const uint OBJID_CARET = 0xFFFFFFF8;
        private static readonly Guid IID_IAccessible = new Guid("618736E0-3C3D-11CF-810C-00AA00389B71");

        [StructLayout(LayoutKind.Sequential)]
        private struct GUITHREADINFO
        {
            public int cbSize;
            public int flags;
            public IntPtr hwndActive;
            public IntPtr hwndFocus;
            public IntPtr hwndCapture;
            public IntPtr hwndMenuOwner;
            public IntPtr hwndMoveSize;
            public IntPtr hwndCaret;
            public Native.RECT rcCaret;
        }

        [DllImport("user32.dll")]
        private static extern IntPtr GetForegroundWindow();

        [DllImport("user32.dll")]
        private static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);

        [DllImport("user32.dll")]
        private static extern bool GetGUIThreadInfo(uint idThread, ref GUITHREADINFO lpgui);

        [DllImport("user32.dll")]
        private static extern bool ClientToScreen(IntPtr hWnd, ref Native.POINT lpPoint);

        private delegate bool EnumChildProc(IntPtr hwnd, IntPtr lParam);

        [DllImport("user32.dll")]
        private static extern bool EnumChildWindows(IntPtr hwndParent, EnumChildProc lpEnumFunc, IntPtr lParam);

        [DllImport("user32.dll", CharSet = CharSet.Unicode)]
        private static extern int GetClassName(IntPtr hWnd, System.Text.StringBuilder lpClassName, int nMaxCount);

        [DllImport("oleacc.dll")]
        private static extern int AccessibleObjectFromWindow(
            IntPtr hwnd,
            uint id,
            ref Guid iid,
            [MarshalAs(UnmanagedType.Interface)] out Accessibility.IAccessible ppvObject);

        private readonly object _snapLock = new object();
        private bool _hasCaret;
        private float _caretX;
        private float _caretY;
        private long _caretStampMs;
        private string _lastSource = "none";

        private readonly AutoResetEvent _wakeEvent = new AutoResetEvent(false);
        private volatile bool _running = true;
        private long _activeUntilMs;
        private readonly Thread _worker;

        public CaretTracker()
        {
            _worker = new Thread(WorkerLoop);
            _worker.IsBackground = true;
            _worker.Priority = ThreadPriority.BelowNormal;
            _worker.SetApartmentState(ApartmentState.MTA);
            _worker.Name = "CatCursorCaretTracker";
            _worker.Start();
        }

        public void NotifyKeystroke()
        {
            long now = Stopwatch.GetTimestamp() * 1000L / Stopwatch.Frequency;
            Interlocked.Exchange(ref _activeUntilMs, now + 6500L);
            try { _wakeEvent.Set(); } catch { }
        }

        public void ClearCaret()
        {
            lock (_snapLock)
            {
                _hasCaret = false;
            }
        }

        public bool TryGetCaret(out float x, out float y, out long ageMs)
        {
            long now = Stopwatch.GetTimestamp() * 1000L / Stopwatch.Frequency;
            lock (_snapLock)
            {
                if (_hasCaret)
                {
                    ageMs = now - _caretStampMs;
                    if (ageMs >= 0 && ageMs <= 9000L)
                    {
                        x = _caretX;
                        y = _caretY;
                        return true;
                    }
                }
            }
            x = 0f;
            y = 0f;
            ageMs = long.MaxValue;
            return false;
        }

        public static string ProbeOnceDiagnostic()
        {
            float x, y;
            string src;
            if (TryProbeCaret(out x, out y, out src))
            {
                return string.Format("FOUND via {0}: ({1:F1}, {2:F1})", src, x, y);
            }
            return "NOT FOUND (no active text caret)";
        }

        private void WorkerLoop()
        {
            while (_running)
            {
                long now = Stopwatch.GetTimestamp() * 1000L / Stopwatch.Frequency;
                long until = Interlocked.Read(ref _activeUntilMs);
                if (now > until)
                {
                    _wakeEvent.WaitOne(1500);
                    continue;
                }

                // Wait a tiny 18ms so target app finishes advancing the caret after keydown
                Thread.Sleep(18);
                if (!_running) break;

                float x, y;
                string src;
                if (TryProbeCaret(out x, out y, out src))
                {
                    long stamp = Stopwatch.GetTimestamp() * 1000L / Stopwatch.Frequency;
                    lock (_snapLock)
                    {
                        _hasCaret = true;
                        _caretX = x;
                        _caretY = y;
                        _caretStampMs = stamp;
                        _lastSource = src;
                    }
                }

                // Wait until next keystroke or 65ms refresh tick while typing
                _wakeEvent.WaitOne(65);
            }
        }

        private static bool IsValidScreenPoint(float x, float y)
        {
            if (float.IsNaN(x) || float.IsNaN(y) || float.IsInfinity(x) || float.IsInfinity(y)) return false;
            if (Math.Abs(x) < 1f && Math.Abs(y) < 1f) return false;
            Rectangle vs = SystemInformation.VirtualScreen;
            return x >= vs.Left - 8 && x <= vs.Right + 8 && y >= vs.Top - 8 && y <= vs.Bottom + 8;
        }

        private static bool TryProbeCaret(out float x, out float y, out string source)
        {
            x = 0f;
            y = 0f;
            source = "none";

            try
            {
                IntPtr fg = GetForegroundWindow();
                if (fg != IntPtr.Zero)
                {
                    uint pid;
                    uint tid = GetWindowThreadProcessId(fg, out pid);
                    GUITHREADINFO gti = new GUITHREADINFO();
                    gti.cbSize = Marshal.SizeOf(typeof(GUITHREADINFO));
                    if (tid != 0 && GetGUIThreadInfo(tid, ref gti))
                    {
                        // 1. Classic Win32 caret (fastest, <0.05ms)
                        if (gti.hwndCaret != IntPtr.Zero)
                        {
                            int w = gti.rcCaret.Right - gti.rcCaret.Left;
                            int h = gti.rcCaret.Bottom - gti.rcCaret.Top;
                            if ((w > 0 || h > 0) && h <= 180)
                            {
                                Native.POINT pt = new Native.POINT
                                {
                                    x = gti.rcCaret.Left + Math.Max(0, w / 2),
                                    y = gti.rcCaret.Top + Math.Max(0, h / 2)
                                };
                                if (ClientToScreen(gti.hwndCaret, ref pt) && IsValidScreenPoint(pt.x, pt.y))
                                {
                                    x = pt.x;
                                    y = pt.y;
                                    source = "Win32-Caret";
                                    return true;
                                }
                            }
                        }

                        // 2. MSAA OBJID_CARET on focus, foreground, and Chromium/Electron child RenderWidgetHostHWND
                        IntPtr focusHwnd = gti.hwndFocus != IntPtr.Zero ? gti.hwndFocus : fg;
                        if (TryMsaaCaret(focusHwnd, out x, out y))
                        {
                            source = "MSAA-Caret";
                            return true;
                        }
                        if (focusHwnd != fg && TryMsaaCaret(fg, out x, out y))
                        {
                            source = "MSAA-FG";
                            return true;
                        }
                        if (TryChildRenderWidgetMsaa(fg, out x, out y))
                        {
                            source = "MSAA-ChromeChild";
                            return true;
                        }
                    }
                }
            }
            catch { }

            // 3. Windows UI Automation TextPattern (Orca / Chrome / Edge / VS Code / WeChat / Office / WinUI)
            try
            {
                if (TryUiaCaret(out x, out y))
                {
                    source = "UIA-TextPattern";
                    return true;
                }
            }
            catch { }

            return false;
        }

        private static bool TryChildRenderWidgetMsaa(IntPtr parentHwnd, out float x, out float y)
        {
            float fx = 0f, fy = 0f;
            bool found = false;
            int visited = 0;
            System.Text.StringBuilder sb = new System.Text.StringBuilder(128);
            EnumChildWindows(parentHwnd, delegate(IntPtr child, IntPtr lp)
            {
                if (++visited > 24) return false;
                sb.Length = 0;
                GetClassName(child, sb, sb.Capacity);
                string cls = sb.ToString();
                if (cls == "Chrome_RenderWidgetHostHWND" || cls == "Chrome_WidgetWin_0" || cls == "Scintilla")
                {
                    float cx, cy;
                    if (TryMsaaCaret(child, out cx, out cy))
                    {
                        fx = cx; fy = cy; found = true;
                        return false;
                    }
                }
                return true;
            }, IntPtr.Zero);
            x = fx; y = fy;
            return found;
        }


        private static bool TryMsaaCaret(IntPtr hwnd, out float x, out float y)
        {
            x = 0f;
            y = 0f;
            if (hwnd == IntPtr.Zero) return false;
            Accessibility.IAccessible acc = null;
            try
            {
                Guid iid = IID_IAccessible;
                int hr = AccessibleObjectFromWindow(hwnd, OBJID_CARET, ref iid, out acc);
                if (hr >= 0 && acc != null)
                {
                    int px, py, pw, ph;
                    acc.accLocation(out px, out py, out pw, out ph, 0);
                    if (ph >= 6 && ph <= 180 && pw >= 0 && pw <= 40)
                    {
                        float cx = px + pw * 0.5f;
                        float cy = py + ph * 0.5f;
                        if (IsValidScreenPoint(cx, cy))
                        {
                            x = cx;
                            y = cy;
                            return true;
                        }
                    }
                }
            }
            catch { }
            finally
            {
                if (acc != null) { try { Marshal.ReleaseComObject(acc); } catch { } }
            }
            return false;
        }

        private static bool TryUiaCaret(out float x, out float y)
        {
            x = 0f;
            y = 0f;
            AutomationElement focused = AutomationElement.FocusedElement;
            if (focused == null) return false;

            object patternObj;
            if (!focused.TryGetCurrentPattern(TextPattern.Pattern, out patternObj))
                return false;

            TextPattern tp = patternObj as TextPattern;
            if (tp == null) return false;

            TextPatternRange[] sel = tp.GetSelection();
            if (sel == null || sel.Length == 0 || sel[0] == null) return false;

            TextPatternRange range = sel[0];
            Rect[] rects = range.GetBoundingRectangles();
            if (rects != null && rects.Length > 0)
            {
                Rect r = rects[rects.Length - 1];
                if (!r.IsEmpty && r.Height >= 6 && r.Height <= 180)
                {
                    float cx = (float)r.Right;
                    float cy = (float)(r.Top + r.Height * 0.5);
                    if (IsValidScreenPoint(cx, cy))
                    {
                        x = cx;
                        y = cy;
                        return true;
                    }
                }
            }

            // Chromium / Electron collapsed-caret fallback: expand 1 character backward and read its right edge!
            TextPatternRange prev = range.Clone();
            if (prev.MoveEndpointByUnit(TextPatternRangeEndpoint.Start, TextUnit.Character, -1) != 0)
            {
                Rect[] prevRects = prev.GetBoundingRectangles();
                if (prevRects != null && prevRects.Length > 0)
                {
                    Rect r = prevRects[prevRects.Length - 1];
                    if (!r.IsEmpty && r.Height >= 6 && r.Height <= 180)
                    {
                        float cx = (float)r.Right;
                        float cy = (float)(r.Top + r.Height * 0.5);
                        if (IsValidScreenPoint(cx, cy))
                        {
                            x = cx;
                            y = cy;
                            return true;
                        }
                    }
                }
            }

            // If at start of an empty line, try 1 character forward and read its left edge
            TextPatternRange next = range.Clone();
            if (next.MoveEndpointByUnit(TextPatternRangeEndpoint.End, TextUnit.Character, 1) != 0)
            {
                Rect[] nextRects = next.GetBoundingRectangles();
                if (nextRects != null && nextRects.Length > 0)
                {
                    Rect r = nextRects[0];
                    if (!r.IsEmpty && r.Height >= 6 && r.Height <= 180)
                    {
                        float cx = (float)r.Left;
                        float cy = (float)(r.Top + r.Height * 0.5);
                        if (IsValidScreenPoint(cx, cy))
                        {
                            x = cx;
                            y = cy;
                            return true;
                        }
                    }
                }
            }

            return false;
        }

        public void Dispose()
        {
            _running = false;
            try { _wakeEvent.Set(); } catch { }
            try { _wakeEvent.Dispose(); } catch { }
        }
    }
}
