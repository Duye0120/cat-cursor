using System;
using System.IO;
using System.Media;
using System.Runtime.InteropServices;
using System.Threading;

namespace CatCursorApp
{
    // =========================================================================
    // Windows Core Audio Master Volume Watcher (Real-time OS Volume Events)
    // =========================================================================
    internal class VolumeWatcher : IDisposable
    {
        public event Action<float, bool> VolumeChanged;

        private IMMDeviceEnumerator _enumerator;
        private IMMDevice _device;
        private IAudioEndpointVolume _endpointVolume;
        private VolumeCallback _callback;
        private float _lastVolume = -1f;
        private bool _lastMuted = false;
        private bool _disposed = false;

        public void Start()
        {
            try
            {
                _enumerator = (IMMDeviceEnumerator)new MMDeviceEnumeratorComObject();
                int hr = _enumerator.GetDefaultAudioEndpoint(0 /* eRender */, 1 /* eMultimedia */, out _device);
                if (hr != 0 || _device == null) return;

                Guid iid = typeof(IAudioEndpointVolume).GUID;
                object obj;
                hr = _device.Activate(ref iid, 23 /* CLSCTX_ALL */, IntPtr.Zero, out obj);
                if (hr != 0 || obj == null) return;

                _endpointVolume = (IAudioEndpointVolume)obj;
                float vol;
                bool muted;
                _endpointVolume.GetMasterVolumeLevelScalar(out vol);
                _endpointVolume.GetMute(out muted);
                _lastVolume = vol;
                _lastMuted = muted;

                _callback = new VolumeCallback(this);
                _endpointVolume.RegisterControlChangeNotify(_callback);
            }
            catch
            {
                // Ignore if machine has no active audio endpoint
            }
        }

        public void PollFallback()
        {
            if (_disposed) return;
            try
            {
                if (_endpointVolume == null)
                {
                    Start();
                    return;
                }
                float vol;
                bool muted;
                if (_endpointVolume.GetMasterVolumeLevelScalar(out vol) == 0 &&
                    _endpointVolume.GetMute(out muted) == 0)
                {
                    if (_lastVolume >= 0f && (Math.Abs(vol - _lastVolume) > 0.005f || muted != _lastMuted))
                    {
                        _lastVolume = vol;
                        _lastMuted = muted;
                        Action<float, bool> handler = VolumeChanged;
                        if (handler != null) handler(vol, muted);
                    }
                }
            }
            catch
            {
                // Rebind next tick if device disconnected
                ReleaseAudio();
            }
        }

        internal void OnNotify(float vol, bool muted)
        {
            if (_disposed) return;
            if (Math.Abs(vol - _lastVolume) > 0.004f || muted != _lastMuted)
            {
                _lastVolume = vol;
                _lastMuted = muted;
                Action<float, bool> handler = VolumeChanged;
                if (handler != null) handler(vol, muted);
            }
        }

        private void ReleaseAudio()
        {
            try
            {
                if (_endpointVolume != null && _callback != null)
                {
                    _endpointVolume.UnregisterControlChangeNotify(_callback);
                }
            }
            catch { }
            if (_endpointVolume != null) { try { Marshal.ReleaseComObject(_endpointVolume); } catch { } _endpointVolume = null; }
            if (_device != null) { try { Marshal.ReleaseComObject(_device); } catch { } _device = null; }
            if (_enumerator != null) { try { Marshal.ReleaseComObject(_enumerator); } catch { } _enumerator = null; }
            _callback = null;
        }

        public void Dispose()
        {
            _disposed = true;
            ReleaseAudio();
        }

        [ComImport]
        [Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")]
        internal class MMDeviceEnumeratorComObject { }

        [Guid("A95664D2-9614-4F35-A746-DE8DB63617E6")]
        [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        internal interface IMMDeviceEnumerator
        {
            int EnumAudioEndpoints(int dataFlow, int dwStateMask, out IntPtr ppDevices);
            int GetDefaultAudioEndpoint(int dataFlow, int role, out IMMDevice ppEndpoint);
        }

        [Guid("D666063F-1587-4E43-81F1-B948E807363F")]
        [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        internal interface IMMDevice
        {
            int Activate(ref Guid iid, int dwClsCtx, IntPtr pActivationParams, [MarshalAs(UnmanagedType.IUnknown)] out object ppInterface);
            int OpenPropertyStore(int stgmAccess, out IntPtr ppProperties);
            [PreserveSig]
            int GetId([MarshalAs(UnmanagedType.LPWStr)] out string ppstrId);
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct AUDIO_VOLUME_NOTIFICATION_DATA
        {
            public Guid guidEventContext;
            [MarshalAs(UnmanagedType.Bool)]
            public bool bMuted;
            public float fMasterVolume;
            public uint nChannels;
            public float afChannelVolumes;
        }

        [Guid("657804FA-D6AD-4496-8A60-352752AF4F89")]
        [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        private interface IAudioEndpointVolumeCallback
        {
            [PreserveSig]
            int OnNotify(IntPtr pNotifyData);
        }

        [Guid("5CDF2C82-841E-4546-9722-0CF74078229A")]
        [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        private interface IAudioEndpointVolume
        {
            int RegisterControlChangeNotify(IAudioEndpointVolumeCallback pNotify);
            int UnregisterControlChangeNotify(IAudioEndpointVolumeCallback pNotify);
            int GetChannelCount(out uint pnChannelCount);
            int SetMasterVolumeLevel(float fLevelDB, ref Guid pguidEventContext);
            int SetMasterVolumeLevelScalar(float fLevel, ref Guid pguidEventContext);
            int GetMasterVolumeLevel(out float pfLevelDB);
            int GetMasterVolumeLevelScalar(out float pfLevel);
            int SetChannelVolumeLevel(uint nChannel, float fLevelDB, ref Guid pguidEventContext);
            int SetChannelVolumeLevelScalar(uint nChannel, float fLevel, ref Guid pguidEventContext);
            int GetChannelVolumeLevel(uint nChannel, out float pfLevelDB);
            int GetChannelVolumeLevelScalar(uint nChannel, out float pfLevel);
            int SetMute([MarshalAs(UnmanagedType.Bool)] bool bMute, ref Guid pguidEventContext);
            int GetMute([MarshalAs(UnmanagedType.Bool)] out bool pbMute);
        }

        private class VolumeCallback : IAudioEndpointVolumeCallback
        {
            private readonly VolumeWatcher _owner;
            public VolumeCallback(VolumeWatcher owner) { _owner = owner; }
            public int OnNotify(IntPtr pNotifyData)
            {
                try
                {
                    AUDIO_VOLUME_NOTIFICATION_DATA data =
                        (AUDIO_VOLUME_NOTIFICATION_DATA)Marshal.PtrToStructure(pNotifyData, typeof(AUDIO_VOLUME_NOTIFICATION_DATA));
                    _owner.OnNotify(data.fMasterVolume, data.bMuted);
                }
                catch { }
                return 0;
            }
        }
    }

    // =========================================================================
    // Zero-Permission WASAPI Output Peak Watcher (eRender ONLY, NO mic/capture)
    // =========================================================================
    internal sealed class MusicOutputWatcher : IDisposable
    {
        private static readonly Guid IID_IAudioMeterInformation = new Guid("C02216F6-8C67-4B5B-9D00-D008E73E0064");

        private readonly AutoResetEvent _stopEvent = new AutoResetEvent(false);
        private Thread _worker;
        private volatile bool _disposed = false;
        private volatile bool _enabled = true;
        private volatile float _currentPeak = 0f;

        private VolumeWatcher.IMMDeviceEnumerator _enumerator;
        private VolumeWatcher.IMMDevice _device;
        private IAudioMeterInformation _meter;
        private string _boundDeviceId = null;
        private int _lastRetryTick = 0;
        private int _lastDeviceCheckTick = 0;

        public float CurrentPeak
        {
            get { return _enabled ? _currentPeak : 0f; }
        }

        public bool Enabled
        {
            get { return _enabled; }
            set
            {
                _enabled = value;
                if (!value) _currentPeak = 0f;
            }
        }

        public bool IsRunning
        {
            get { return !_disposed && _worker != null && _worker.IsAlive; }
        }

        public void Start()
        {
            if (_disposed || _worker != null) return;
            _lastRetryTick = Environment.TickCount - 5000;
            _worker = new Thread(WorkerLoop);
            _worker.IsBackground = true;
            _worker.Priority = ThreadPriority.BelowNormal;
            _worker.SetApartmentState(ApartmentState.MTA);
            _worker.Name = "CatCursorMusicWatcher";
            _worker.Start();
        }

        private void WorkerLoop()
        {
            try
            {
                while (!_disposed)
                {
                    if (!_enabled)
                    {
                        _currentPeak = 0f;
                        if (_disposed) break;
                        try
                        {
                            if (_stopEvent.WaitOne(200)) break;
                        }
                        catch (ObjectDisposedException)
                        {
                            break;
                        }
                        continue;
                    }

                    int now = Environment.TickCount;
                    if (_meter == null)
                    {
                        if (unchecked((uint)(now - _lastRetryTick)) >= 2000u)
                        {
                            _lastRetryTick = now;
                            _lastDeviceCheckTick = now;
                            TryBindDevice();
                        }
                    }
                    else if (unchecked((uint)(now - _lastDeviceCheckTick)) >= 2500u)
                    {
                        _lastDeviceCheckTick = now;
                        if (HasDefaultDeviceChanged())
                        {
                            _currentPeak = 0f;
                            ReleaseCom();
                            _lastRetryTick = now;
                            TryBindDevice();
                        }
                    }

                    if (_meter != null)
                    {
                        try
                        {
                            float peak;
                            int hr = _meter.GetPeakValue(out peak);
                            if (hr == 0)
                            {
                                if (float.IsNaN(peak) || float.IsInfinity(peak)) peak = 0f;
                                else if (peak < 0f) peak = 0f;
                                else if (peak > 1f) peak = 1f;
                                _currentPeak = peak;
                            }
                            else
                            {
                                _currentPeak = 0f;
                                ReleaseCom();
                                _lastRetryTick = Environment.TickCount;
                            }
                        }
                        catch
                        {
                            _currentPeak = 0f;
                            ReleaseCom();
                            _lastRetryTick = Environment.TickCount;
                        }
                    }
                    else
                    {
                        _currentPeak = 0f;
                    }

                    if (_disposed) break;
                    try
                    {
                        if (_stopEvent.WaitOne(50)) break;
                    }
                    catch (ObjectDisposedException)
                    {
                        break;
                    }
                }
            }
            finally
            {
                _currentPeak = 0f;
                ReleaseCom();
            }
        }

        private bool HasDefaultDeviceChanged()
        {
            if (_enumerator == null) return true;
            VolumeWatcher.IMMDevice curDev = null;
            try
            {
                int hr = _enumerator.GetDefaultAudioEndpoint(0 /* eRender */, 1 /* eMultimedia */, out curDev);
                if (hr != 0 || curDev == null) return true;
                string curId;
                hr = curDev.GetId(out curId);
                if (hr != 0) return false;
                return !string.Equals(_boundDeviceId, curId, StringComparison.OrdinalIgnoreCase);
            }
            catch
            {
                return true;
            }
            finally
            {
                if (curDev != null)
                {
                    try { Marshal.ReleaseComObject(curDev); } catch { }
                }
            }
        }

        private void TryBindDevice()
        {
            ReleaseCom();
            try
            {
                _enumerator = (VolumeWatcher.IMMDeviceEnumerator)new VolumeWatcher.MMDeviceEnumeratorComObject();
                int hr = _enumerator.GetDefaultAudioEndpoint(0 /* eRender */, 1 /* eMultimedia */, out _device);
                if (hr != 0 || _device == null)
                {
                    ReleaseCom();
                    return;
                }

                string devId;
                if (_device.GetId(out devId) == 0)
                {
                    _boundDeviceId = devId;
                }

                Guid iid = IID_IAudioMeterInformation;
                object obj;
                hr = _device.Activate(ref iid, 23 /* CLSCTX_ALL */, IntPtr.Zero, out obj);
                if (hr != 0 || obj == null)
                {
                    ReleaseCom();
                    return;
                }

                _meter = (IAudioMeterInformation)obj;
            }
            catch
            {
                ReleaseCom();
            }
        }

        private void ReleaseCom()
        {
            _boundDeviceId = null;
            if (_meter != null)
            {
                try { Marshal.ReleaseComObject(_meter); } catch { }
                _meter = null;
            }
            if (_device != null)
            {
                try { Marshal.ReleaseComObject(_device); } catch { }
                _device = null;
            }
            if (_enumerator != null)
            {
                try { Marshal.ReleaseComObject(_enumerator); } catch { }
                _enumerator = null;
            }
        }

        public void Dispose()
        {
            if (_disposed) return;
            _disposed = true;
            _currentPeak = 0f;
            try { _stopEvent.Set(); } catch (ObjectDisposedException) { }
            Thread w = _worker;
            _worker = null;
            bool safeToDisposeEvent = true;
            if (w != null && w.IsAlive && Thread.CurrentThread != w)
            {
                try { safeToDisposeEvent = w.Join(500); }
                catch { safeToDisposeEvent = false; }
            }
            if (safeToDisposeEvent)
            {
                try { _stopEvent.Dispose(); } catch { }
            }
        }

        [Guid("C02216F6-8C67-4B5B-9D00-D008E73E0064")]
        [InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
        private interface IAudioMeterInformation
        {
            // First method after IUnknown (vtable slot 3)
            [PreserveSig]
            int GetPeakValue(out float pfPeak);
        }
    }

    // =========================================================================
    // Procedural Cute Cat Sound Synthesizer (Formant-Filtered Meow & Soft Purr)
    // =========================================================================
    internal static class CatSound
    {
        private static readonly object _lock = new object();
        private static long _lastMeowTick = 0;
        private static long _lastPurrTick = 0;
        private static readonly byte[][] _meowPresets = new byte[5][];
        private static byte[] _purrBytes;
        private static bool _initialized = false;

        public static void Init()
        {
            if (_initialized) return;
            _initialized = true;
            // Pre-synthesize 5 cute meow pitch tiers (low volume -> high volume)
            float[] pitches = new float[] { 500f, 565f, 635f, 705f, 780f };
            float[] durs = new float[] { 0.34f, 0.36f, 0.38f, 0.40f, 0.42f };
            for (int i = 0; i < pitches.Length; i++)
            {
                _meowPresets[i] = BuildMeowWav(pitches[i], durs[i]);
            }
            _purrBytes = BuildPurrWav(0.65f);
        }

        public static void PlayMeow(float volumeScalar, string skinWavPath)
        {
            long now = Environment.TickCount;
            if (Math.Abs(now - _lastMeowTick) < 380) return;
            _lastMeowTick = now;

            // Optional per-skin or global custom wav override
            try
            {
                if (!string.IsNullOrEmpty(skinWavPath) && File.Exists(skinWavPath))
                {
                    PlayAsync(File.ReadAllBytes(skinWavPath));
                    return;
                }
                string custom = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "meow.wav");
                if (File.Exists(custom))
                {
                    PlayAsync(File.ReadAllBytes(custom));
                    return;
                }
            }
            catch { }

            Init();
            int idx = (int)Math.Round(Math.Max(0f, Math.Min(1f, volumeScalar)) * 4f);
            PlayAsync(_meowPresets[idx]);
        }

        public static void PlayPurr()
        {
            long now = Environment.TickCount;
            if (Math.Abs(now - _lastPurrTick) < 900) return;
            _lastPurrTick = now;
            Init();
            PlayAsync(_purrBytes);
        }

        private static void PlayAsync(byte[] wav)
        {
            if (wav == null || wav.Length == 0) return;
            ThreadPool.QueueUserWorkItem(delegate
            {
                lock (_lock)
                {
                    try
                    {
                        using (MemoryStream ms = new MemoryStream(wav))
                        using (SoundPlayer sp = new SoundPlayer(ms))
                        {
                            sp.PlaySync();
                        }
                    }
                    catch { }
                }
            });
        }

        private struct Biquad
        {
            public double b0, b1, b2, a1, a2;
            public double x1, x2, y1, y2;

            public void SetBandpass(double fs, double freq, double q)
            {
                double w0 = 2.0 * Math.PI * freq / fs;
                double alpha = Math.Sin(w0) / (2.0 * q);
                double a0 = 1.0 + alpha;
                b0 = alpha / a0;
                b1 = 0.0;
                b2 = -alpha / a0;
                a1 = (-2.0 * Math.Cos(w0)) / a0;
                a2 = (1.0 - alpha) / a0;
            }

            public double Process(double x)
            {
                double y = b0 * x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
                x2 = x1; x1 = x;
                y2 = y1; y1 = y;
                return y;
            }
        }

        private static byte[] BuildMeowWav(float baseFreq, float durationSec)
        {
            const int sr = 22050;
            int n = (int)(sr * durationSec);
            short[] pcm = new short[n];

            Biquad f1 = new Biquad();
            Biquad f2 = new Biquad();
            Biquad f3 = new Biquad();
            double phase = 0.0;
            Random rng = new Random((int)baseFreq);

            for (int i = 0; i < n; i++)
            {
                double t = (double)i / n; // 0..1

                // Expressive kitten pitch contour: soft rise "m-ee" -> sweet peak -> gentle drop "a-ow"
                double pitchMult;
                if (t < 0.25)
                {
                    double u = t / 0.25;
                    pitchMult = 0.88 + 0.34 * Math.Sin(u * Math.PI * 0.5);
                }
                else if (t < 0.58)
                {
                    double u = (t - 0.25) / 0.33;
                    pitchMult = 1.22 - 0.14 * u;
                }
                else
                {
                    double u = (t - 0.58) / 0.42;
                    pitchMult = 1.08 - 0.36 * (u * u);
                }
                double vibrato = 1.0 + 0.014 * Math.Sin(2.0 * Math.PI * 7.5 * (i / (double)sr));
                double f0 = baseFreq * pitchMult * vibrato;

                phase += f0 / sr;
                if (phase >= 1.0) phase -= 1.0;

                // Soft glottal-like rich source (saw + rounded pulse + whisper breath)
                double saw = 2.0 * phase - 1.0;
                double tri = 1.0 - 4.0 * Math.Abs(phase - 0.5);
                double breath = (rng.NextDouble() * 2.0 - 1.0) * 0.07;
                double src = saw * 0.62 + tri * 0.38 + breath;

                // Sweep cat vocal formants: "m" (closed) -> "ee/aa" (open bright) -> "ow" (rounded)
                double fmt1, fmt2, fmt3;
                if (t < 0.22)
                {
                    double u = t / 0.22;
                    fmt1 = 420.0 + 480.0 * u;
                    fmt2 = 1350.0 + 1150.0 * u;
                    fmt3 = 2900.0 + 400.0 * u;
                }
                else if (t < 0.55)
                {
                    double u = (t - 0.22) / 0.33;
                    fmt1 = 900.0 + 180.0 * Math.Sin(u * Math.PI);
                    fmt2 = 2500.0 - 450.0 * u;
                    fmt3 = 3300.0 - 300.0 * u;
                }
                else
                {
                    double u = (t - 0.55) / 0.45;
                    fmt1 = 900.0 - 420.0 * u;
                    fmt2 = 2050.0 - 1050.0 * u;
                    fmt3 = 3000.0 - 450.0 * u;
                }

                if ((i & 15) == 0)
                {
                    f1.SetBandpass(sr, fmt1, 5.5);
                    f2.SetBandpass(sr, fmt2, 7.0);
                    f3.SetBandpass(sr, fmt3, 8.5);
                }

                double y = f1.Process(src) * 1.35 + f2.Process(src) * 0.95 + f3.Process(src) * 0.35;

                // Smooth amplitude envelope
                double env = 1.0;
                if (t < 0.09) env = Math.Sin((t / 0.09) * Math.PI * 0.5);
                else if (t > 0.72) env = Math.Cos(((t - 0.72) / 0.28) * Math.PI * 0.5);

                double sample = Math.Tanh(y * 1.4) * env * 0.46;
                pcm[i] = (short)(sample * 32767.0);
            }

            return WrapPcmAsWav(pcm, sr);
        }

        private static byte[] BuildPurrWav(float durationSec)
        {
            const int sr = 22050;
            int n = (int)(sr * durationSec);
            short[] pcm = new short[n];
            Random rng = new Random(42);
            double lp = 0.0;

            for (int i = 0; i < n; i++)
            {
                double sec = i / (double)sr;
                double t = (double)i / n;
                double pulse = 0.5 + 0.5 * Math.Sin(2.0 * Math.PI * 26.0 * sec);
                double carrier = Math.Sin(2.0 * Math.PI * 52.0 * sec) * 0.55
                               + Math.Sin(2.0 * Math.PI * 104.0 * sec) * 0.25
                               + (rng.NextDouble() * 2.0 - 1.0) * 0.22;
                lp = lp * 0.86 + carrier * 0.14;
                double env = Math.Sin(t * Math.PI);
                double sample = lp * (0.35 + 0.65 * pulse) * env * 0.35;
                pcm[i] = (short)(Math.Max(-1.0, Math.Min(1.0, sample)) * 32767.0);
            }
            return WrapPcmAsWav(pcm, sr);
        }

        private static byte[] WrapPcmAsWav(short[] pcm, int sampleRate)
        {
            int dataBytes = pcm.Length * 2;
            using (MemoryStream ms = new MemoryStream(44 + dataBytes))
            using (BinaryWriter bw = new BinaryWriter(ms))
            {
                bw.Write(new char[] { 'R', 'I', 'F', 'F' });
                bw.Write(36 + dataBytes);
                bw.Write(new char[] { 'W', 'A', 'V', 'E' });
                bw.Write(new char[] { 'f', 'm', 't', ' ' });
                bw.Write(16);
                bw.Write((short)1); // PCM
                bw.Write((short)1); // Mono
                bw.Write(sampleRate);
                bw.Write(sampleRate * 2);
                bw.Write((short)2);
                bw.Write((short)16);
                bw.Write(new char[] { 'd', 'a', 't', 'a' });
                bw.Write(dataBytes);
                for (int i = 0; i < pcm.Length; i++) bw.Write(pcm[i]);
                return ms.ToArray();
            }
        }
    }
}
