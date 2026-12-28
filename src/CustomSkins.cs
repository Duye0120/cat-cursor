using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;
using System.IO;
using System.IO.Compression;

namespace CatCursorApp
{
    // =========================================================================
    // Custom GIF / PNG Skin Loader & Renderer (skins\ folder, zero-config)
    // =========================================================================
    internal class AnimatedSprite : IDisposable
    {
        public readonly Bitmap[] Frames;
        public readonly int[] DelaysMs;
        public readonly int TotalMs;
        public bool IsAnimated { get { return Frames.Length > 1; } }

        private AnimatedSprite(Bitmap[] frames, int[] delays)
        {
            Frames = frames;
            DelaysMs = delays;
            int sum = 0;
            for (int i = 0; i < delays.Length; i++) sum += delays[i];
            TotalMs = Math.Max(1, sum);
        }

        public Bitmap GetFrame(float timeSec)
        {
            if (Frames.Length == 1) return Frames[0];
            int ms = (int)((timeSec * 1000f) % TotalMs);
            if (ms < 0) ms += TotalMs;
            int acc = 0;
            for (int i = 0; i < Frames.Length; i++)
            {
                acc += DelaysMs[i];
                if (ms < acc) return Frames[i];
            }
            return Frames[Frames.Length - 1];
        }

        public static AnimatedSprite Load(string filePath, int targetBox)
        {
            using (FileStream fs = new FileStream(filePath, FileMode.Open, FileAccess.Read, FileShare.ReadWrite))
            {
                return LoadFromStream(fs, targetBox);
            }
        }

        public static AnimatedSprite LoadFromStream(Stream stream, int targetBox)
        {
            using (Image img = Image.FromStream(stream))
            {
                int frameCount = 1;
                FrameDimension dim = FrameDimension.Time;
                try
                {
                    Guid[] dims = img.FrameDimensionsList;
                    for (int i = 0; i < dims.Length; i++)
                    {
                        if (dims[i] == FrameDimension.Time.Guid)
                        {
                            frameCount = Math.Max(1, img.GetFrameCount(dim));
                            break;
                        }
                    }
                }
                catch { frameCount = 1; }

                int[] delays = new int[frameCount];
                for (int i = 0; i < frameCount; i++) delays[i] = 100;
                if (frameCount > 1)
                {
                    try
                    {
                        PropertyItem prop = img.GetPropertyItem(0x5100); // PropertyTagFrameDelay (1/100s)
                        if (prop != null && prop.Value != null)
                        {
                            for (int i = 0; i < frameCount && (i * 4 + 3) < prop.Value.Length; i++)
                            {
                                int cs = BitConverter.ToInt32(prop.Value, i * 4);
                                delays[i] = Math.Max(30, cs * 10);
                            }
                        }
                    }
                    catch { }
                }

                Bitmap[] frames = new Bitmap[frameCount];
                try
                {
                    for (int i = 0; i < frameCount; i++)
                    {
                        if (frameCount > 1) img.SelectActiveFrame(dim, i);
                        Bitmap norm = new Bitmap(targetBox, targetBox, PixelFormat.Format32bppPArgb);
                        try
                        {
                            using (Graphics g = Graphics.FromImage(norm))
                            {
                                g.Clear(Color.Transparent);
                                g.SmoothingMode = SmoothingMode.AntiAlias;
                                g.InterpolationMode = InterpolationMode.HighQualityBicubic;
                                g.PixelOffsetMode = PixelOffsetMode.HighQuality;
                                g.CompositingQuality = CompositingQuality.HighQuality;

                                float iw = Math.Max(1, img.Width);
                                float ih = Math.Max(1, img.Height);
                                float fit = Math.Min((targetBox - 4f) / iw, (targetBox - 4f) / ih);
                                float dw = iw * fit;
                                float dh = ih * fit;
                                float dx = (targetBox - dw) * 0.5f;
                                float dy = (targetBox - dh) * 0.5f;
                                g.DrawImage(img, dx, dy, dw, dh);
                            }
                            frames[i] = norm;
                        }
                        catch
                        {
                            norm.Dispose();
                            throw;
                        }
                    }
                    return new AnimatedSprite(frames, delays);
                }
                catch
                {
                    for (int i = 0; i < frames.Length; i++)
                    {
                        if (frames[i] != null)
                        {
                            frames[i].Dispose();
                            frames[i] = null;
                        }
                    }
                    throw;
                }
            }
        }

        public void Dispose()
        {
            if (Frames != null)
            {
                for (int i = 0; i < Frames.Length; i++)
                {
                    if (Frames[i] != null) Frames[i].Dispose();
                }
            }
        }
    }

    internal class CustomSkinEntry
    {
        public string Name;
        public string Path;
        public bool IsFolder;
        public bool IsZip;
    }

    internal class CustomSkinPack : IDisposable
    {
        public readonly string Name;
        public readonly Dictionary<string, AnimatedSprite> Sprites = new Dictionary<string, AnimatedSprite>(StringComparer.OrdinalIgnoreCase);
        public string CustomMeowWavPath;
        public AnimatedSprite Fallback;

        private CustomSkinPack(string name)
        {
            Name = name;
        }

        private static bool IsImageExt(string ext)
        {
            return ext == ".gif" || ext == ".png" || ext == ".bmp" || ext == ".jpg" || ext == ".jpeg";
        }

        private static int ExtPriority(string ext)
        {
            if (ext == ".gif") return 0;
            if (ext == ".png") return 1;
            return 2;
        }

        public static List<CustomSkinEntry> Discover(string skinsDir)
        {
            List<CustomSkinEntry> list = new List<CustomSkinEntry>();
            if (!Directory.Exists(skinsDir)) return list;

            string[] dirs = Directory.GetDirectories(skinsDir);
            Array.Sort(dirs, StringComparer.OrdinalIgnoreCase);
            HashSet<string> seenNames = new HashSet<string>(StringComparer.OrdinalIgnoreCase);

            for (int i = 0; i < dirs.Length; i++)
            {
                string[] sub = Directory.GetFiles(dirs[i]);
                bool hasImg = false;
                for (int j = 0; j < sub.Length; j++)
                {
                    if (IsImageExt(Path.GetExtension(sub[j]).ToLowerInvariant()))
                    {
                        hasImg = true;
                        break;
                    }
                }
                if (hasImg)
                {
                    CustomSkinEntry e = new CustomSkinEntry();
                    e.Name = Path.GetFileName(dirs[i]);
                    e.Path = dirs[i];
                    e.IsFolder = true;
                    list.Add(e);
                    seenNames.Add(e.Name);
                }
            }

            string[] files = Directory.GetFiles(skinsDir);
            Array.Sort(files, StringComparer.OrdinalIgnoreCase);
            for (int i = 0; i < files.Length; i++)
            {
                string ext = Path.GetExtension(files[i]).ToLowerInvariant();
                string baseName = Path.GetFileNameWithoutExtension(files[i]);
                if (ext == ".zip")
                {
                    if (seenNames.Contains(baseName)) continue;
                    CustomSkinEntry e = new CustomSkinEntry();
                    e.Name = baseName;
                    e.Path = files[i];
                    e.IsZip = true;
                    list.Add(e);
                    seenNames.Add(e.Name);
                }
                else if (IsImageExt(ext))
                {
                    CustomSkinEntry e = new CustomSkinEntry();
                    e.Name = baseName;
                    e.Path = files[i];
                    list.Add(e);
                }
            }
            return list;
        }

        private static void StoreCandidate(CustomSkinPack pack, string key, string ext, AnimatedSprite sp)
        {
            AnimatedSprite existing;
            if (pack.Sprites.TryGetValue(key, out existing))
            {
                // Prefer animated GIF over static PNG; if GIF is only 1 frame, prefer higher-bit-depth PNG
                if (sp.IsAnimated && !existing.IsAnimated)
                {
                    existing.Dispose();
                    pack.Sprites[key] = sp;
                }
                else if (!existing.IsAnimated && !sp.IsAnimated && ext == ".png")
                {
                    existing.Dispose();
                    pack.Sprites[key] = sp;
                }
                else
                {
                    sp.Dispose();
                }
            }
            else
            {
                pack.Sprites[key] = sp;
            }
        }

        public static CustomSkinPack Load(CustomSkinEntry entry)
        {
            CustomSkinPack pack = new CustomSkinPack(entry.Name);
            const int box = 192;
            if (entry.IsZip)
            {
                using (ZipArchive zip = ZipFile.OpenRead(entry.Path))
                {
                    List<ZipArchiveEntry> imgEntries = new List<ZipArchiveEntry>();
                    for (int i = 0; i < zip.Entries.Count; i++)
                    {
                        ZipArchiveEntry ze = zip.Entries[i];
                        if (ze.Length <= 0 || string.IsNullOrEmpty(ze.Name)) continue;
                        if (ze.FullName.StartsWith("__MACOSX", StringComparison.OrdinalIgnoreCase)) continue;
                        string ext = Path.GetExtension(ze.Name).ToLowerInvariant();
                        if (IsImageExt(ext)) imgEntries.Add(ze);
                    }
                    imgEntries.Sort(delegate(ZipArchiveEntry a, ZipArchiveEntry b)
                    {
                        int pa = ExtPriority(Path.GetExtension(a.Name).ToLowerInvariant());
                        int pb = ExtPriority(Path.GetExtension(b.Name).ToLowerInvariant());
                        if (pa != pb) return pa.CompareTo(pb);
                        return string.Compare(a.Name, b.Name, StringComparison.OrdinalIgnoreCase);
                    });
                    for (int i = 0; i < imgEntries.Count; i++)
                    {
                        ZipArchiveEntry ze = imgEntries[i];
                        string ext = Path.GetExtension(ze.Name).ToLowerInvariant();
                        string key = Path.GetFileNameWithoutExtension(ze.Name).ToLowerInvariant();
                        AnimatedSprite already;
                        if (pack.Sprites.TryGetValue(key, out already) && already.IsAnimated) continue;
                        try
                        {
                            using (Stream zs = ze.Open())
                            using (MemoryStream ms = new MemoryStream())
                            {
                                zs.CopyTo(ms);
                                ms.Position = 0;
                                AnimatedSprite sp = AnimatedSprite.LoadFromStream(ms, box);
                                StoreCandidate(pack, key, ext, sp);
                            }
                        }
                        catch { }
                    }
                }
                if (pack.Sprites.ContainsKey("idle")) pack.Fallback = pack.Sprites["idle"];
                else
                {
                    foreach (AnimatedSprite sp in pack.Sprites.Values) { pack.Fallback = sp; break; }
                }
                return pack;
            }

            if (!entry.IsFolder)
            {
                AnimatedSprite sp = AnimatedSprite.Load(entry.Path, box);
                pack.Sprites["idle"] = sp;
                pack.Fallback = sp;
                return pack;
            }

            string wav = Path.Combine(entry.Path, "meow.wav");
            if (File.Exists(wav)) pack.CustomMeowWavPath = wav;

            string[] files = Directory.GetFiles(entry.Path);
            Array.Sort(files, delegate(string a, string b)
            {
                int pa = ExtPriority(Path.GetExtension(a).ToLowerInvariant());
                int pb = ExtPriority(Path.GetExtension(b).ToLowerInvariant());
                if (pa != pb) return pa.CompareTo(pb);
                return string.Compare(a, b, StringComparison.OrdinalIgnoreCase);
            });
            for (int i = 0; i < files.Length; i++)
            {
                string ext = Path.GetExtension(files[i]).ToLowerInvariant();
                if (!IsImageExt(ext)) continue;
                string key = Path.GetFileNameWithoutExtension(files[i]).ToLowerInvariant();
                AnimatedSprite already;
                if (pack.Sprites.TryGetValue(key, out already) && already.IsAnimated) continue;
                try
                {
                    AnimatedSprite sp = AnimatedSprite.Load(files[i], box);
                    StoreCandidate(pack, key, ext, sp);
                }
                catch { }
            }
            if (pack.Sprites.ContainsKey("idle")) pack.Fallback = pack.Sprites["idle"];
            else
            {
                foreach (AnimatedSprite sp in pack.Sprites.Values) { pack.Fallback = sp; break; }
            }
            return pack;
        }

        private AnimatedSprite Pick(params string[] keys)
        {
            for (int i = 0; i < keys.Length; i++)
            {
                AnimatedSprite sp;
                if (Sprites.TryGetValue(keys[i], out sp)) return sp;
            }
            return Fallback;
        }

        public bool HasDedicated(string key)
        {
            return Sprites.ContainsKey(key);
        }

        private static string YawToCompass(float yawDeg)
        {
            float a = ((yawDeg % 360f) + 360f) % 360f;
            if (a >= 337.5f || a < 22.5f) return "s";
            if (a < 67.5f) return "se";
            if (a < 112.5f) return "e";
            if (a < 157.5f) return "ne";
            if (a < 202.5f) return "n";
            if (a < 247.5f) return "nw";
            if (a < 292.5f) return "w";
            return "sw";
        }

        private AnimatedSprite PickDirectional(string dir, out bool matchedDir, params string[] bases)
        {
            for (int i = 0; i < bases.Length; i++)
            {
                AnimatedSprite s;
                if (Sprites.TryGetValue(bases[i] + "_" + dir, out s))
                {
                    matchedDir = true;
                    return s;
                }
            }
            matchedDir = false;
            return Pick(bases);
        }

        public AnimatedSprite Resolve(CatState state)
        {
            bool dummy;
            return Resolve(state, 0f, out dummy);
        }

        public AnimatedSprite Resolve(CatState state, float yawDeg, out bool matchedDir)
        {
            string dir = YawToCompass(yawDeg);
            matchedDir = false;
            switch (state)
            {
                case CatState.Run: return PickDirectional(dir, out matchedDir, "run", "walk", "move", "idle");
                case CatState.Walk: return PickDirectional(dir, out matchedDir, "walk", "move", "idle");
                case CatState.LeftPaw: return Pick("left", "left_click", "click", "idle");
                case CatState.RightPaw: return Pick("right", "right_click", "click", "idle");
                case CatState.BothPaws: return Pick("middle", "middle_click", "click", "idle");
                case CatState.Drag: return Pick("drag", "stretch", "walk", "idle");
                case CatState.Stretch: return Pick("stretch", "drag", "idle");
                case CatState.Loading: return Pick("load", "loading", "idle");
                case CatState.Roll: return Pick("scroll", "roll", "idle");
                case CatState.Meow: return Pick("meow", "volume", "idle");
                case CatState.Purr: return PickDirectional(dir, out matchedDir, "purr", "shake_gently", "idle");
                case CatState.SpinAndFall: return Pick("dizzy", "shake_hard", "fall", "idle");
                case CatState.LieDown: return Pick("lie_down", "liedown", "sleep", "rest", "idle");
                case CatState.Sleep: return Pick("sleep", "rest", "idle");
                case CatState.Tired: return Pick("tired", "pant", "rest", "sleep", "sit", "idle");
                case CatState.PounceCrouch: return Pick("pounce_crouch", "crouch", "drag", "stretch", "idle");
                case CatState.PounceLeap: return Pick("pounce_leap", "pounce", "jump", "click", "run", "idle");
                case CatState.Carried: return Pick("carried", "carry", "dangle", "middle", "idle");
                case CatState.Falling: return Pick("falling", "fall", "pounce_leap", "dizzy", "idle");
                case CatState.WindowPeek: return PickDirectional(dir, out matchedDir, "peek", "sit", "idle");
                case CatState.Butterfly: return Pick("butterfly", "play", "left", "click", "idle");
                case CatState.WakeUp: return Pick("wake_up", "wakeup", "stretch", "idle");
                case CatState.Sit: return PickDirectional(dir, out matchedDir, "sit", "idle");
                case CatState.Typing: return Pick("typing", "type", "bongo", "idle");
                default: return PickDirectional(dir, out matchedDir, "idle");
            }
        }

        public void Render(
            Graphics g, float cx, float cy, float scale,
            CatState state, float st, float gt,
            float facingX, float rollAngle,
            bool showSpeechMeow, float volumeScalar,
            int typingHand, int typingCombo, int typingStrokeCount,
            float yawDeg = 0f)
        {
            float effectiveYaw = yawDeg;
            if (state == CatState.Purr)
            {
                float p = Math.Min(1f, st / 1.12f);
                float ease = p * p * (3f - 2f * p);
                effectiveYaw = yawDeg + ease * 360f;
            }
            bool matchedDir;
            AnimatedSprite sp = Resolve(state, effectiveYaw, out matchedDir);
            if (sp == null) return;

            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.InterpolationMode = InterpolationMode.HighQualityBicubic;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;

            // Soft ground shadow neatly under character feet
            float sw = 58f * scale, sh = 13f * scale, sy = cy + 31f * scale;
            using (GraphicsPath shp = new GraphicsPath())
            {
                shp.AddEllipse(cx - sw * 0.5f, sy - sh * 0.5f, sw, sh);
                using (PathGradientBrush pgb = new PathGradientBrush(shp))
                {
                    pgb.CenterColor = Color.FromArgb(38, 0, 0, 0);
                    pgb.SurroundColors = new Color[] { Color.FromArgb(0, 0, 0, 0) };
                    g.FillPath(pgb, shp);
                }
            }

            // Keystroke-synced frame stepping for Typing GIFs; state-aligned playback for one-shot actions
            Bitmap frame;
            if (state == CatState.Typing && sp.IsAnimated && (HasDedicated("typing") || HasDedicated("type") || HasDedicated("bongo")))
            {
                int idx = Math.Abs(typingStrokeCount) % sp.Frames.Length;
                frame = sp.Frames[idx];
            }
            else if (sp.IsAnimated && (state == CatState.LeftPaw || state == CatState.RightPaw || state == CatState.BothPaws || state == CatState.Meow || state == CatState.SpinAndFall))
            {
                frame = sp.GetFrame(st);
            }
            else
            {
                frame = sp.GetFrame(sp.IsAnimated ? gt : 0f);
            }

            float drawSize = 94f * scale;
            // Reduce procedural motion amplitude when sprite already has baked GIF animation (prevents double wobble)
            float animAmt = sp.IsAnimated ? 0.35f : 1.0f;

            float offsetY = 0f;
            float offsetX = 0f;
            float rotDeg = 0f;
            float squashX = 1f, squashY = 1f;

            if (state == CatState.Walk || state == CatState.Run)
            {
                if (!sp.IsAnimated)
                {
                    float freq = (state == CatState.Run) ? 15f : 10f;
                    offsetY = -Math.Abs((float)Math.Sin(gt * freq)) * (state == CatState.Run ? 7f : 4f) * scale;
                    rotDeg = (float)Math.Sin(gt * freq) * 6f;
                }
            }
            else if (state == CatState.LeftPaw || state == CatState.RightPaw || state == CatState.BothPaws)
            {
                float p = (float)Math.Sin(Math.Min(1f, st / 0.34f) * Math.PI);
                offsetY = -p * 6.5f * scale * animAmt;
                squashX = 1f + p * 0.07f * animAmt;
                squashY = 1f - p * 0.05f * animAmt;
                if (state == CatState.LeftPaw) rotDeg = -5f * p;
                else if (state == CatState.RightPaw) rotDeg = 5f * p;
            }
            else if (state == CatState.Typing)
            {
                float imp = (float)Math.Exp(-st * 16.0);
                if (typingHand == 2) { offsetY = -imp * 7f * scale; }
                else
                {
                    offsetY = imp * 3.0f * scale * animAmt;
                    rotDeg = (typingHand == 0 ? -4.5f : 4.5f) * imp * animAmt;
                    squashX = 1f + imp * 0.05f * animAmt;
                    squashY = 1f - imp * 0.05f * animAmt;
                }
            }
            else if (state == CatState.Roll && !sp.IsAnimated)
            {
                rotDeg = rollAngle;
            }
            else if (state == CatState.SpinAndFall && !HasDedicated("dizzy") && !HasDedicated("shake_hard"))
            {
                rotDeg = (st < 0.25f) ? (st / 0.25f) * 180f : 180f + (float)Math.Sin(st * 16.0) * 6f;
            }
            else if (state == CatState.Purr)
            {
                if (!matchedDir)
                {
                    // Playful 360-degree turntable spin card-flip for 1-direction skins (like Mica!)
                    float p = Math.Min(1f, st / 1.12f);
                    float ease = p * p * (3f - 2f * p);
                    float spinCos = (float)Math.Cos(ease * Math.PI * 2.0);
                    float sign = spinCos >= 0f ? 1f : -1f;
                    squashX = sign * Math.Max(0.18f, Math.Abs(spinCos));
                    offsetY = -(float)Math.Abs((float)Math.Sin(ease * Math.PI * 2.0)) * 5.5f * scale;
                }
                else
                {
                    rotDeg = (float)Math.Sin(gt * 14.0) * 4f * animAmt;
                }
            }
            else if (state == CatState.WakeUp)
            {
                float p = (float)Math.Sin(Math.Min(1f, st / 0.35f) * Math.PI);
                offsetY = -p * 8f * scale;
            }
            else if (state == CatState.Meow)
            {
                float p = (float)Math.Sin(Math.Min(1f, st / 0.25f) * Math.PI);
                offsetY = -p * 4.5f * scale * animAmt;
            }
            else if (state == CatState.PounceCrouch)
            {
                float wig = (float)Math.Sin(st * 26.0 + st * st * 10.0);
                offsetX = wig * 3.8f * scale;
                offsetY = 5.5f * scale;
                squashX = 1.12f;
                squashY = 0.84f;
                rotDeg = wig * 5.5f;
            }
            else if (state == CatState.PounceLeap)
            {
                float arc = (float)Math.Sin(Math.Min(1f, st / 0.42f) * Math.PI);
                offsetY = -arc * 22f * scale;
                squashX = 1.10f;
                squashY = 0.92f + arc * 0.14f;
                rotDeg = (facingX >= 0f ? 1f : -1f) * (10f * arc - 6f);
            }

            bool flipH = !matchedDir
                         && (facingX < -0.15f)
                         && (state != CatState.Roll)
                         && (state != CatState.BothPaws)
                         && (state != CatState.Typing)
                         && (state != CatState.Loading);

            GraphicsState gs = g.Save();
            g.TranslateTransform(cx + offsetX, cy - 2f * scale + offsetY);
            if (rotDeg != 0f) g.RotateTransform(rotDeg);
            g.ScaleTransform((flipH ? -1f : 1f) * squashX, squashY);
            g.DrawImage(frame, -drawSize * 0.5f, -drawSize * 0.5f, drawSize, drawSize);
            g.Restore(gs);

            // Reuse all comic overlays (MEOW! bubble, hearts, dizzy stars, typing sparks, Sleep Zz)
            CatRenderer.DrawOverlays(g, cx, cy, scale, CatSkin.Siamese, state, st, gt, showSpeechMeow, volumeScalar, typingHand, typingCombo);
        }

        public void Dispose()
        {
            foreach (KeyValuePair<string, AnimatedSprite> kv in Sprites)
            {
                if (kv.Value != null) kv.Value.Dispose();
            }
            Sprites.Clear();
            Fallback = null;
        }
    }
}
