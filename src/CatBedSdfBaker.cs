using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Threading.Tasks;

namespace CatCursorApp
{
    // Offline CPU 3D SDF Raymarching Baker for Cat Beds (zero external images, 2x2 SSAA).
    // Uses the exact same camera pitch, studio 3-point velvet lighting, night warmth tint,
    // and 3.65px die-cut white sticker outer outline as CatSdfRenderer.cs.
    // Bakes two 32bpp PARGB layers per configuration:
    //   - BackLayer: contact shadow + full 3D sculpt + deep AO recess + 3.65px outer white sticker border
    //   - FrontLayer: ONLY front lip pixels (hit.z > zSplit, and hit.y < secondFloorY for CatTree)
    //                 with zero hard white cut-line across the cat's belly.
    internal sealed class BakedCatBed : IDisposable
    {
        public readonly Bitmap BackLayer;
        public readonly Bitmap FrontLayer;
        public readonly int Width;
        public readonly int Height;
        public readonly float Scale;
        public readonly float CenterX;
        public readonly float BottomY;

        public BakedCatBed(Bitmap back, Bitmap front, int width, int height, float scale, float centerX, float bottomY)
        {
            BackLayer = back;
            FrontLayer = front;
            Width = width;
            Height = height;
            Scale = scale;
            CenterX = centerX;
            BottomY = bottomY;
        }

        public void Dispose()
        {
            if (BackLayer != null) BackLayer.Dispose();
            if (FrontLayer != null) FrontLayer.Dispose();
        }
    }

    internal static class CatBedSdfBaker
    {
        private const float ElevRad = 24f * (float)Math.PI / 180f;
        private static readonly float SinElev = (float)Math.Sin(ElevRad);
        private static readonly float CosElev = (float)Math.Cos(ElevRad);

        private static readonly Vec3 RayDir = new Vec3(0f, -SinElev, -CosElev);
        private static readonly Vec3 ViewDir = new Vec3(0f, SinElev, CosElev);
        private static readonly Vec3 KeyDir = new Vec3(-0.42f, 0.72f, 0.55f).Normalized();
        private static readonly Vec3 FillDir = new Vec3(0.65f, 0.22f, 0.42f).Normalized();
        private static readonly Vec3 LampDir = new Vec3(0.75f, 0.35f, 0.55f).Normalized();

        private const int MatBase = 0;
        private const int MatInnerCushion = 1;
        private const int MatWood = 2;
        private const int MatSisal = 3;
        private const int MatLeaf = 4;
        private const int MatStem = 5;
        private const int MatPom = 6;
        private const int MatPeelInner = 7;

        private struct BedCacheKey : IEquatable<BedCacheKey>
        {
            public readonly CatBedSkin Skin;
            public readonly bool IsDouble;
            public readonly int ScaleBucket;
            public readonly bool NightWarm;

            public BedCacheKey(CatBedSkin skin, bool isDouble, int scaleBucket, bool nightWarm)
            {
                Skin = skin;
                IsDouble = isDouble;
                ScaleBucket = scaleBucket;
                NightWarm = nightWarm;
            }

            public bool Equals(BedCacheKey other)
            {
                return Skin == other.Skin
                    && IsDouble == other.IsDouble
                    && ScaleBucket == other.ScaleBucket
                    && NightWarm == other.NightWarm;
            }

            public override bool Equals(object obj)
            {
                return obj is BedCacheKey && Equals((BedCacheKey)obj);
            }

            public override int GetHashCode()
            {
                unchecked
                {
                    int h = (int)Skin * 397;
                    h = (h * 31) ^ (IsDouble ? 1 : 0);
                    h = (h * 31) ^ ScaleBucket;
                    h = (h * 31) ^ (NightWarm ? 17 : 0);
                    return h;
                }
            }
        }

        private struct PreviewCacheKey : IEquatable<PreviewCacheKey>
        {
            public readonly CatBedSkin Skin;
            public readonly bool IsDouble;
            public readonly int Width;
            public readonly int Height;
            public readonly bool NightWarm;

            public PreviewCacheKey(CatBedSkin skin, bool isDouble, int width, int height, bool nightWarm)
            {
                Skin = skin;
                IsDouble = isDouble;
                Width = width;
                Height = height;
                NightWarm = nightWarm;
            }

            public bool Equals(PreviewCacheKey other)
            {
                return Skin == other.Skin
                    && IsDouble == other.IsDouble
                    && Width == other.Width
                    && Height == other.Height
                    && NightWarm == other.NightWarm;
            }

            public override bool Equals(object obj)
            {
                return obj is PreviewCacheKey && Equals((PreviewCacheKey)obj);
            }

            public override int GetHashCode()
            {
                unchecked
                {
                    int h = (int)Skin * 397;
                    h = (h * 31) ^ (IsDouble ? 1 : 0);
                    h = (h * 31) ^ Width;
                    h = (h * 31) ^ Height;
                    h = (h * 31) ^ (NightWarm ? 17 : 0);
                    return h;
                }
            }
        }

        private static readonly object CacheLock = new object();
        private static readonly Dictionary<BedCacheKey, BakedCatBed> BedCache = new Dictionary<BedCacheKey, BakedCatBed>();
        private static readonly Dictionary<PreviewCacheKey, Bitmap> PreviewCache = new Dictionary<PreviewCacheKey, Bitmap>();
        private static readonly ParallelOptions BakerParallelOpts = new ParallelOptions { MaxDegreeOfParallelism = Math.Max(2, Math.Min(6, Environment.ProcessorCount)) };

        // World-space seat coordinates for 100% flush seating with the 3D SDF sculpts.
        public static void GetWorldSeat(CatBedSkin skin, bool isDouble, int slotIndex, out float wx, out float wy, out float wz)
        {
            int slot = (slotIndex == 1) ? 1 : 0;
            if (skin == CatBedSkin.CatTree)
            {
                if (slot == 0)
                {
                    // 2F creamy round lookout dish (unobstructed!)
                    wx = isDouble ? 28f : 0f;
                    wy = 94f;
                    wz = 0f;
                }
                else
                {
                    // 1F warm arched plush cave interior
                    wx = isDouble ? -28f : 0f;
                    wy = 10f;
                    wz = -2f;
                }
                return;
            }

            float sideOff = isDouble ? 31f : 0f;
            wx = isDouble ? ((slot == 0) ? -sideOff : sideOff) : 0f;
            switch (skin)
            {
                case CatBedSkin.WoodTent:
                    wy = 8f;
                    wz = -2f;
                    break;
                case CatBedSkin.FruitJelly:
                    wy = 10f;
                    wz = -2f;
                    break;
                default:
                    wy = 8f;
                    wz = -2f;
                    break;
            }
        }

        // Returns the vertical Y threshold above which FrontLayer MUST stay 100% transparent for CatTree.
        public static float GetCatTreeSecondFloorWorldY(bool isDouble)
        {
            return 86f;
        }

        public static BakedCatBed GetOrBake(CatBedSkin skin, bool isDouble, int canvasW, int canvasH, float scale, float nightWarmth)
        {
            float clampedScale = Clamp(scale, 0.50f, 1.50f);
            int bucket = (int)Math.Round(clampedScale * 20f); // 0.05 scale buckets avoid redundant re-bakes
            bool nightOn = nightWarmth > 0.35f;
            BedCacheKey key = new BedCacheKey(skin, isDouble, bucket, nightOn);

            lock (CacheLock)
            {
                BakedCatBed cached;
                if (BedCache.TryGetValue(key, out cached) && cached.Width == canvasW && cached.Height == canvasH)
                {
                    return cached;
                }
            }

            float effScale = bucket / 20f;
            float cx = canvasW * 0.5f;
            float bottomY = canvasH - 28f * effScale;
            float nw = nightOn ? 0.85f : 0f;
            BakedCatBed baked = Bake(skin, isDouble, canvasW, canvasH, effScale, cx, bottomY, nw, true);

            lock (CacheLock)
            {
                BakedCatBed old;
                if (BedCache.TryGetValue(key, out old))
                {
                    if (old.Width == canvasW && old.Height == canvasH)
                    {
                        baked.Dispose();
                        return old;
                    }
                    BedCache.Remove(key);
                    old.Dispose();
                }
                if (BedCache.Count >= 16)
                {
                    // Trim oldest cache entries cautiously when switching across many scales
                    List<BedCacheKey> dropKeys = new List<BedCacheKey>();
                    foreach (KeyValuePair<BedCacheKey, BakedCatBed> kv in BedCache)
                    {
                        if (kv.Value.Scale != effScale) dropKeys.Add(kv.Key);
                    }
                    for (int i = 0; i < dropKeys.Count; i++)
                    {
                        BakedCatBed d = BedCache[dropKeys[i]];
                        BedCache.Remove(dropKeys[i]);
                        d.Dispose();
                    }
                }
                BedCache[key] = baked;
            }
            return baked;
        }

        public static Bitmap GetOrBakePreview(CatBedSkin skin, bool isDouble, int width, int height, float nightWarmth)
        {
            int w = Math.Max(32, width);
            int h = Math.Max(28, height);
            bool nightOn = nightWarmth > 0.35f;
            PreviewCacheKey key = new PreviewCacheKey(skin, isDouble, w, h, nightOn);
            lock (CacheLock)
            {
                Bitmap existing;
                if (PreviewCache.TryGetValue(key, out existing))
                {
                    return existing;
                }
            }

            Bitmap bmp = BakePreview(skin, isDouble, w, h, nightOn ? 0.85f : 0f);
            lock (CacheLock)
            {
                Bitmap existing;
                if (PreviewCache.TryGetValue(key, out existing))
                {
                    bmp.Dispose();
                    return existing;
                }
                PreviewCache[key] = bmp;
            }
            return bmp;
        }

        public static Bitmap BakePreview(CatBedSkin skin, bool isDouble, int width, int height, float nightWarmth)
        {
            int w = Math.Max(32, width);
            int h = Math.Max(28, height);

            float worldW, worldH;
            switch (skin)
            {
                case CatBedSkin.WoodTent:
                    worldW = isDouble ? 174f : 122f;
                    worldH = isDouble ? 124f : 118f;
                    break;
                case CatBedSkin.FruitJelly:
                    worldW = isDouble ? 172f : 116f;
                    worldH = isDouble ? 108f : 100f;
                    break;
                case CatBedSkin.CatTree:
                    worldW = isDouble ? 168f : 124f;
                    worldH = 152f;
                    break;
                default:
                    worldW = isDouble ? 188f : 122f;
                    worldH = 82f;
                    break;
            }

            float fitScale = Math.Min((w * 0.86f) / worldW, (h * 0.84f) / worldH) / 0.95f;
            float cx = w * 0.5f;
            float bottomY = h * 0.87f;

            using (BakedCatBed baked = Bake(skin, isDouble, w, h, fitScale, cx, bottomY, nightWarmth, false))
            {
                Bitmap preview = new Bitmap(w, h, PixelFormat.Format32bppPArgb);
                using (Graphics g = Graphics.FromImage(preview))
                {
                    g.Clear(Color.Transparent);
                    g.DrawImageUnscaled(baked.BackLayer, 0, 0);
                }
                return preview;
            }
        }

        public static void ClearCaches()
        {
            lock (CacheLock)
            {
                foreach (KeyValuePair<BedCacheKey, BakedCatBed> kv in BedCache)
                {
                    kv.Value.Dispose();
                }
                BedCache.Clear();
                foreach (KeyValuePair<PreviewCacheKey, Bitmap> kv in PreviewCache)
                {
                    kv.Value.Dispose();
                }
                PreviewCache.Clear();
            }
        }

        // Core 3D SDF Offline Baker (2x2 SSAA, parallel scanlines, die-cut 3.65px white outer sticker border).
        public static unsafe BakedCatBed Bake(
            CatBedSkin skin, bool isDouble, int w, int h, float scale, float cx, float bottomY,
            float nightWarmth, bool buildFrontLayer)
        {
            float s = Math.Max(0.25f, scale * 0.95f);
            float invS = 1f / s;
            float nw = Clamp(nightWarmth, 0f, 1f);

            int total = w * h;
            float[] bodyR = new float[total];
            float[] bodyG = new float[total];
            float[] bodyB = new float[total];
            float[] bodyA = new float[total];

            float[] frontR = buildFrontLayer ? new float[total] : null;
            float[] frontG = buildFrontLayer ? new float[total] : null;
            float[] frontB = buildFrontLayer ? new float[total] : null;
            float[] frontA = buildFrontLayer ? new float[total] : null;

            float[] shA = new float[total];

            float zSplit = GetFrontSplitZ(skin, isDouble);
            float secondFloorY = GetCatTreeSecondFloorWorldY(isDouble);

            // Ground contact shadow ellipse parameters (world units)
            float shRx, shRz, shStrength;
            switch (skin)
            {
                case CatBedSkin.WoodTent:
                    shRx = isDouble ? 86f : 58f;
                    shRz = isDouble ? 44f : 40f;
                    shStrength = 0.30f;
                    break;
                case CatBedSkin.FruitJelly:
                    shRx = isDouble ? 82f : 54f;
                    shRz = isDouble ? 44f : 39f;
                    shStrength = 0.31f;
                    break;
                case CatBedSkin.CatTree:
                    shRx = isDouble ? 82f : 58f;
                    shRz = 41f;
                    shStrength = 0.32f;
                    break;
                default:
                    shRx = isDouble ? 90f : 56f;
                    shRz = isDouble ? 44f : 40f;
                    shStrength = 0.29f;
                    break;
            }
            float invShRx = 1f / shRx;
            float invShRz = 1f / shRz;

            // Tight bounding sphere around sculpt to skip empty sky pixels quickly
            Vec3 boundC;
            float boundR;
            GetBounds(skin, isDouble, out boundC, out boundR);

            // 2x2 Sub-pixel offsets
            const float o0 = -0.25f;
            const float o1 = 0.25f;

            Parallel.For(0, h, BakerParallelOpts, py =>
            {
                int rowOff = py * w;
                for (int px = 0; px < w; px++)
                {
                    float accR = 0f, accG = 0f, accB = 0f, accA = 0f;
                    float fAccR = 0f, fAccG = 0f, fAccB = 0f, fAccA = 0f;
                    float accSh = 0f;

                    for (int sy = 0; sy < 2; sy++)
                    {
                        float subY = py + (sy == 0 ? o0 : o1);
                        float syW = (bottomY - subY) * invS;
                        float roY = syW * CosElev + ViewDir.Y * 155f;
                        float roZ = -syW * SinElev + ViewDir.Z * 155f;

                        // Plane intersection with y = 0 for soft ground contact shadow
                        if (Math.Abs(RayDir.Y) > 1e-4f)
                        {
                            float tFloor = -roY / RayDir.Y;
                            if (tFloor > 0f)
                            {
                                float fz = roZ + RayDir.Z * tFloor;
                                float sxWFloor = (px - cx) * invS;
                                float fx = (sxWFloor - 2.5f) * invShRx;
                                float fzn = (fz + 3.0f) * invShRz;
                                float fd = (float)Math.Sqrt(fx * fx + fzn * fzn);
                                if (fd < 1.18f)
                                {
                                    float sm = 1f - SmoothStep(0.32f, 1.16f, fd);
                                    accSh += sm * sm * shStrength;
                                }
                            }
                        }

                        for (int sx = 0; sx < 2; sx++)
                        {
                            float subX = px + (sx == 0 ? o0 : o1);
                            float sxW = (subX - cx) * invS;
                            Vec3 ro = new Vec3(sxW, roY, roZ);

                            // Ray-sphere early out
                            float ocx = ro.X - boundC.X, ocy = ro.Y - boundC.Y, ocz = ro.Z - boundC.Z;
                            float bDot = ocx * RayDir.X + ocy * RayDir.Y + ocz * RayDir.Z;
                            float cVal = ocx * ocx + ocy * ocy + ocz * ocz - boundR * boundR;
                            float disc = bDot * bDot - cVal;
                            if (disc < 0f) continue;

                            float t = Math.Max(0f, -bDot - (float)Math.Sqrt(disc));
                            float tMax = -bDot + (float)Math.Sqrt(disc) + 2f;

                            bool hit = false;
                            int matId = 0;
                            Vec3 hitPos = new Vec3();
                            for (int step = 0; step < 68; step++)
                            {
                                Vec3 pos = new Vec3(ro.X + RayDir.X * t, ro.Y + RayDir.Y * t, ro.Z + RayDir.Z * t);
                                float d = MapBed(skin, isDouble, pos, out matId);
                                if (d < 0.08f)
                                {
                                    hit = true;
                                    hitPos = pos;
                                    break;
                                }
                                t += d * 0.92f;
                                if (t > tMax) break;
                            }

                            if (!hit) continue;

                            Vec3 n = CalcNormal(skin, isDouble, hitPos);
                            float sr, sg, sb;
                            ShadeBedPixel(skin, isDouble, hitPos, n, matId, nw, out sr, out sg, out sb);

                            accR += sr;
                            accG += sg;
                            accB += sb;
                            accA += 1f;

                            if (buildFrontLayer && matId != MatInnerCushion && hitPos.Z > zSplit - 1.0f)
                            {
                                float zFade = ComputeFrontAlphaMask(skin, isDouble, hitPos, zSplit, secondFloorY);
                                if (zFade > 0.005f)
                                {
                                    fAccR += sr * zFade;
                                    fAccG += sg * zFade;
                                    fAccB += sb * zFade;
                                    fAccA += zFade;
                                }
                            }
                        }
                    }

                    int idx = rowOff + px;
                    shA[idx] = accSh * 0.5f;
                    if (accA > 0f)
                    {
                        float invA = 1f / accA;
                        bodyR[idx] = accR * invA;
                        bodyG[idx] = accG * invA;
                        bodyB[idx] = accB * invA;
                        bodyA[idx] = accA * 0.25f;
                    }
                    if (buildFrontLayer && fAccA > 0f)
                    {
                        float invFa = 1f / fAccA;
                        frontR[idx] = fAccR * invFa;
                        frontG[idx] = fAccG * invFa;
                        frontB[idx] = fAccB * invFa;
                        frontA[idx] = fAccA * 0.25f;
                    }
                }
            });

            // Compute pure outer 3.65px die-cut white sticker border ONLY from BackLayer silhouette alpha
            // (zero internal lines, zero stray arcs, exact same sticker aesthetic as 3D cat!).
            float outlinePx = 3.65f * s;
            float maxSearch = outlinePx + 1.5f;
            int rad = Math.Max(1, (int)Math.Ceiling(maxSearch));
            float[] outlineDist = new float[total];
            ComputeOuterDistanceField(bodyA, w, h, rad, outlineDist);

            // Warm shadow color (matches CatSdfRenderer soft studio brown shadow)
            const float shColR = 0.28f, shColG = 0.20f, shColB = 0.14f;
            // Pure soft cream-white sticker outline
            const float outColR = 0.996f, outColG = 0.992f, outColB = 0.985f;

            Bitmap backBmp = new Bitmap(w, h, PixelFormat.Format32bppPArgb);
            Bitmap frontBmp = buildFrontLayer ? new Bitmap(w, h, PixelFormat.Format32bppPArgb) : null;

            BitmapData backData = backBmp.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.WriteOnly, PixelFormat.Format32bppPArgb);
            try
            {
                byte* dst = (byte*)backData.Scan0.ToPointer();
                int stride = backData.Stride;
                for (int y = 0; y < h; y++)
                {
                    uint* row = (uint*)(dst + y * stride);
                    int rOff = y * w;
                    for (int x = 0; x < w; x++)
                    {
                        int i = rOff + x;
                        float sa = Clamp(shA[i], 0f, 1f);
                        float cr = shColR * sa;
                        float cg = shColG * sa;
                        float cb = shColB * sa;
                        float ca = sa;

                        float dist = outlineDist[i];
                        float ba = bodyA[i];
                        float oa = 0f;
                        if (ba < 0.999f && dist <= maxSearch)
                        {
                            oa = SmoothStep(outlinePx + 0.65f, outlinePx - 0.65f, dist);
                            // Night warmth softens sticker border slightly
                            float orCol = outColR;
                            float ogCol = outColG - nw * 0.025f;
                            float obCol = outColB - nw * 0.06f;
                            cr = orCol * oa + cr * (1f - oa);
                            cg = ogCol * oa + cg * (1f - oa);
                            cb = obCol * oa + cb * (1f - oa);
                            ca = oa + ca * (1f - oa);
                        }

                        if (ba > 0.001f)
                        {
                            float br = bodyR[i] * ba;
                            float bg = bodyG[i] * ba;
                            float bb = bodyB[i] * ba;
                            cr = br + cr * (1f - ba);
                            cg = bg + cg * (1f - ba);
                            cb = bb + cb * (1f - ba);
                            ca = ba + ca * (1f - ba);
                        }

                        row[x] = PackPremul(cr, cg, cb, ca);
                    }
                }
            }
            finally
            {
                backBmp.UnlockBits(backData);
            }

            if (buildFrontLayer)
            {
                BitmapData frontData = frontBmp.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.WriteOnly, PixelFormat.Format32bppPArgb);
                try
                {
                    byte* dst = (byte*)frontData.Scan0.ToPointer();
                    int stride = frontData.Stride;
                    for (int y = 0; y < h; y++)
                    {
                        uint* row = (uint*)(dst + y * stride);
                        int rOff = y * w;
                        for (int x = 0; x < w; x++)
                        {
                            int i = rOff + x;
                            float fa = frontA[i];
                            if (fa <= 0.002f)
                            {
                                row[x] = 0u;
                            }
                            else
                            {
                                // Premultiplied output; NO hard white border along interior split edge!
                                row[x] = PackPremul(frontR[i] * fa, frontG[i] * fa, frontB[i] * fa, fa);
                            }
                        }
                    }
                }
                finally
                {
                    frontBmp.UnlockBits(frontData);
                }
            }

            return new BakedCatBed(backBmp, frontBmp, w, h, scale, cx, bottomY);
        }

        private static uint PackPremul(float pr, float pg, float pb, float a)
        {
            if (a <= 0.001f) return 0u;
            int ia = (int)(Clamp(a, 0f, 1f) * 255f + 0.5f);
            int ir = (int)(Clamp(pr, 0f, a) * 255f + 0.5f);
            int ig = (int)(Clamp(pg, 0f, a) * 255f + 0.5f);
            int ib = (int)(Clamp(pb, 0f, a) * 255f + 0.5f);
            if (ir > ia) ir = ia;
            if (ig > ia) ig = ia;
            if (ib > ia) ib = ia;
            return ((uint)ia << 24) | ((uint)ir << 16) | ((uint)ig << 8) | (uint)ib;
        }

        // Fast exact Euclidean distance outside the silhouette alpha mask (bounded radius ~ 4-8px).
        private static void ComputeOuterDistanceField(float[] alpha, int w, int h, int rad, float[] outDist)
        {
            float big = rad + 4f;
            // Build quick list of offsets sorted? Simple bounded circular kernel on exterior pixels near edge
            int[] dxList = new int[(rad * 2 + 1) * (rad * 2 + 1)];
            int[] dyList = new int[dxList.Length];
            float[] dList = new float[dxList.Length];
            int kCount = 0;
            for (int dy = -rad; dy <= rad; dy++)
            {
                for (int dx = -rad; dx <= rad; dx++)
                {
                    if (dx == 0 && dy == 0) continue;
                    float dist = (float)Math.Sqrt(dx * dx + dy * dy);
                    if (dist <= rad + 0.5f)
                    {
                        dxList[kCount] = dx;
                        dyList[kCount] = dy;
                        dList[kCount] = dist;
                        kCount++;
                    }
                }
            }

            Parallel.For(0, h, BakerParallelOpts, y =>
            {
                int rowOff = y * w;
                for (int x = 0; x < w; x++)
                {
                    int idx = rowOff + x;
                    if (alpha[idx] >= 0.48f)
                    {
                        outDist[idx] = 0f;
                        continue;
                    }
                    float best = big;
                    // Quick 4-neighbor reject for pixels deep inside empty space
                    for (int k = 0; k < kCount; k++)
                    {
                        float d = dList[k];
                        if (d >= best) continue;
                        int nx = x + dxList[k];
                        int ny = y + dyList[k];
                        if (nx < 0 || ny < 0 || nx >= w || ny >= h) continue;
                        float na = alpha[ny * w + nx];
                        if (na > 0.15f)
                        {
                            // Sub-pixel edge refinement for silky-smooth outline curve
                            float adj = d - Clamp((na - 0.15f) / 0.85f, 0f, 0.85f) * 0.65f;
                            if (adj < best) best = adj;
                        }
                    }
                    outDist[idx] = Math.Max(0f, best);
                }
            });
        }

        private static void GetBounds(CatBedSkin skin, bool isDouble, out Vec3 center, out float radius)
        {
            switch (skin)
            {
                case CatBedSkin.WoodTent:
                    center = new Vec3(0f, isDouble ? 54f : 50f, 0f);
                    radius = isDouble ? 116f : 84f;
                    break;
                case CatBedSkin.FruitJelly:
                    center = new Vec3(0f, isDouble ? 40f : 36f, 0f);
                    radius = isDouble ? 114f : 82f;
                    break;
                case CatBedSkin.CatTree:
                    center = new Vec3(0f, 68f, 0f);
                    radius = isDouble ? 126f : 112f;
                    break;
                default:
                    center = new Vec3(0f, 18f, 0f);
                    radius = isDouble ? 114f : 74f;
                    break;
            }
        }

        private static float GetFrontSplitZ(CatBedSkin skin, bool isDouble)
        {
            switch (skin)
            {
                case CatBedSkin.WoodTent: return 20f;
                case CatBedSkin.FruitJelly: return isDouble ? 18f : 16f;
                case CatBedSkin.CatTree: return 15f;
                default: return isDouble ? 17f : 15f;
            }
        }

        // Crisp pure 3D geometry Z-depth split (2 world-unit AA edge, zero vertical fog bands).
        // CatTree additionally clips strictly below the 2F lookout floor bottom face.
        private static float ComputeFrontAlphaMask(CatBedSkin skin, bool isDouble, Vec3 p, float zSplit, float secondFloorY)
        {
            float zMask = SmoothStep(zSplit - 1.0f, zSplit + 1.0f, p.Z);
            if (skin == CatBedSkin.CatTree)
            {
                float yMask = SmoothStep(secondFloorY + 0.8f, secondFloorY - 1.2f, p.Y);
                return zMask * yMask;
            }
            return zMask;
        }

        // =====================================================================
        // 4 Sculpted 3D Blind-Box Cat Beds (100% pure SDF primitives)
        // =====================================================================
        private static float MapBed(CatBedSkin skin, bool isDouble, Vec3 p, out int matId)
        {
            switch (skin)
            {
                case CatBedSkin.WoodTent: return MapWoodTent(isDouble, p, out matId);
                case CatBedSkin.FruitJelly: return MapFruitJelly(isDouble, p, out matId);
                case CatBedSkin.CatTree: return MapCatTree(isDouble, p, out matId);
                default: return MapCloudCushion(isDouble, p, out matId);
            }
        }

        private static float MapBedOnly(CatBedSkin skin, bool isDouble, Vec3 p)
        {
            int unused;
            return MapBed(skin, isDouble, p, out unused);
        }

        // ---- 0. ☁️ 奶油甜甜圈云朵窝 (Cloud Cushion) ----
        // Elliptical torus seamlessly blended with 10 (single) / 14 (double) plump cloud lobes + deep warm milk-tea recess.
        private static float MapCloudCushion(bool isDouble, Vec3 p, out int matId)
        {
            float rx = isDouble ? 76f : 40f;
            float rz = isDouble ? 31f : 27f;
            float tubeR = isDouble ? 12.0f : 11.8f;
            float ringY = 12.6f;

            // Base elliptical torus ring
            float qx = p.X / rx;
            float qz = p.Z / rz;
            float ellLen = (float)Math.Sqrt(qx * qx + qz * qz);
            float approxRingDist = (ellLen - 1f) * (float)Math.Sqrt((rx * rx * qx * qx + rz * rz * qz * qz) / Math.Max(1e-5f, qx * qx + qz * qz));
            if (ellLen < 1e-4f) approxRingDist = -Math.Min(rx, rz);
            float dyRing = p.Y - ringY;
            float dRing = (float)Math.Sqrt(approxRingDist * approxRingDist + dyRing * dyRing) - tubeR;

            // Smoothly blend plump cream cloud puffs around the perimeter (10 single / 14 double)
            int lobes = isDouble ? 14 : 10;
            float dLobes = 1e5f;
            for (int i = 0; i < lobes; i++)
            {
                float ang = (i / (float)lobes) * (float)(Math.PI * 2.0);
                float lx = (float)Math.Cos(ang) * rx;
                float lz = (float)Math.Sin(ang) * rz;
                // Subtle back-crest swell so backrest cradles the cat cozily
                float backBoost = Clamp(-lz / rz, 0f, 1f) * 3.4f;
                float puffR = ((i & 1) == 0 ? 13.0f : 11.6f) + backBoost * 0.45f;
                float ly = ringY + ((i & 1) == 0 ? 1.4f : -0.5f) + backBoost * 0.65f;
                float dL = SdSphere(p, new Vec3(lx, ly, lz), puffR);
                dLobes = (i == 0) ? dL : Smin(dLobes, dL, 5.2f);
            }

            float dOuter = Smin(dRing, dLobes, 4.6f);

            // Soft deeply recessed milk-tea inner cushion floor
            float dCushion = SdEllipsoid(p.X, (p.Y - 6.2f) * 1.48f, p.Z, rx * 0.92f, 9.2f, rz * 0.90f);
            // Flatten bottom slightly so bed sits firmly on the taskbar/floor without exposed cut circle
            float dFlatFloor = -p.Y;
            float dTotal = Smin(dOuter, dCushion, 3.2f);
            dTotal = Smax(dTotal, dFlatFloor, 2.2f);

            matId = (dCushion < dOuter + 1.8f) ? MatInnerCushion : MatBase;
            return dTotal;
        }

        // ---- 1. ⛺ 奶油毛绒圆顶小猫屋 (Wood Tent) ----
        // Cozy plump soft-cloth igloo/dome cottage with rounded wooden finial + wide tall arched doorway.
        private static float MapWoodTent(bool isDouble, Vec3 p, out int matId)
        {
            float rx = isDouble ? 80f : 48f;
            float ry = isDouble ? 54f : 50f;
            float rz = isDouble ? 42f : 40f;
            float domeCy = isDouble ? 44f : 40f;
            float domeSquashY = isDouble ? 0.88f : 0.90f;

            // Plump rounded cottage dome with generous headroom for WindowPeek ears
            float dDome = SdEllipsoid(p.X, (p.Y - domeCy) * domeSquashY, p.Z, rx, ry, rz);
            float baseHalfH = isDouble ? 28f : 26f;
            float dBase = SdRoundBox(p - new Vec3(0f, baseHalfH, -1f), new Vec3(rx - 3f, baseHalfH, rz - 4f), 16f);
            float dBody = Smin(dDome, dBase, 9.5f);

            // Smooth floor flattening
            dBody = Smax(dBody, -p.Y, 2.6f);

            // Wide tall flat-cheek rounded doorway arch carved cleanly through the front dome
            float doorHalfW = isDouble ? 58f : 30f;
            float doorTopY = isDouble ? 80f : 77f;
            float archRise = isDouble ? 22f : 19f;
            float dDoor = SdWideArchCutout(p, 0f, 5f, doorTopY, 20f, doorHalfW, archRise, 34f);
            float dShell = Smax(dBody, -dDoor, 3.6f);

            // Cozy thick plush mat resting inside the cave (front edge at Z = +18, strictly behind zSplit = 20)
            float dMat = SdRoundBox(p - new Vec3(0f, 4.5f, -2f), new Vec3(isDouble ? 60f : 32f, 4.5f, 20f), 3.6f);
            float dAll = Smin(dShell, dMat, 2.0f);
            matId = (dMat < dShell + 0.6f) ? MatInnerCushion : MatBase;

            // Soft cream plush collar + cute oak knob pom-pom right on crown (clean blind-box charm!)
            float crownY = domeCy + ry / domeSquashY;
            float dKnobBase = SdEllipsoid(p.X, p.Y - (crownY - 1.5f), p.Z + 1f, 10.5f, 4.8f, 9.5f);
            float dPom = SdSphere(p, new Vec3(0f, crownY + 4.2f, -1f), 7.4f);
            if (dKnobBase < dAll) { dAll = dKnobBase; matId = MatWood; }
            if (dPom < dAll) { dAll = dPom; matId = MatPom; }

            return dAll;
        }

        // ---- 2. 🍊 3D 胖橘子窝 (Fruit Jelly) ----
        // Plump juicy tangerine matching CatAccessory.Tangerine with thicker orange rind & sculpted 3D leaves/stem.
        private static float MapFruitJelly(bool isDouble, Vec3 p, out int matId)
        {
            float rx = isDouble ? 78f : 46f;
            float ry = isDouble ? 42f : 38f;
            float rz = isDouble ? 41f : 37f;
            float cy = isDouble ? 34f : 32f;

            // Plump slightly oblate tangerine body
            float dOrange = SdEllipsoid(p.X, p.Y - cy, p.Z, rx, ry, rz);
            // Flatten bottom slightly so it sits grounded
            dOrange = Smax(dOrange, -p.Y, 2.8f);

            // Slight crown dimple around stem
            float dDimple = SdSphere(p, new Vec3(0f, cy + ry + 3.2f, -3f), 11f);
            dOrange = Smax(dOrange, -dDimple, 3.0f);

            // Generous front-top opening so single & double WindowPeek cats sit cleanly with juicy rind wrapping sides
            float openRx = isDouble ? 57f : 32f;
            float openRy = isDouble ? 29f : 26f;
            float openRz = isDouble ? 35f : 31f;
            Vec3 q = p - new Vec3(0f, isDouble ? 42f : 39f, 16f);
            // Tilt ~18 deg upward-forward
            float c = 0.95106f, sn = 0.30902f;
            float qy = q.Y * c - q.Z * sn;
            float qz = q.Y * sn + q.Z * c;
            float dCavity = SdEllipsoid(q.X, qy, qz, openRx, openRy, openRz);

            float dShell = Smax(dOrange, -dCavity, 4.0f);

            // Soft cream-apricot plush inner floor cushion inside tangerine
            float dCushion = SdEllipsoid(p.X, (p.Y - 9.0f) * 1.45f, p.Z, openRx * 0.96f, 8.8f, 20f);
            float dAll = Smin(dShell, dCushion, 2.4f);

            // Thin creamy-apricot pith ring strictly along the carved inner cut lip
            bool nearCavity = (dCavity < 2.4f && p.Y > 9f);
            if (dCushion < dShell + 0.9f) matId = MatInnerCushion;
            else if (nearCavity) matId = MatPeelInner;
            else matId = MatBase;

            // Cute curved brown 3D stem
            float stemBaseY = cy + ry - 4.5f;
            float dStem = SdCapsule(p, new Vec3(0f, stemBaseY, -3f), new Vec3(2.8f, stemBaseY + 12f, -4f), 2.5f);
            dStem = Smin(dStem, SdCapsule(p, new Vec3(2.8f, stemBaseY + 12f, -4f), new Vec3(6.8f, stemBaseY + 14.5f, -4f), 2.1f), 1.6f);
            if (dStem < dAll) { dAll = dStem; matId = MatStem; }

            // Two plump sculpted 3D sage-green leaves perched atop
            float dLeafL = SdLeaf3D(p - new Vec3(-1.5f, stemBaseY + 4.5f, -3f), -0.45f, 0.25f, 16f, 6.8f, 2.4f);
            float dLeafR = SdLeaf3D(p - new Vec3(2.5f, stemBaseY + 5.2f, -2.5f), 2.55f, -0.22f, 13.5f, 5.8f, 2.2f);
            float dLeaves = Math.Min(dLeafL, dLeafR);
            if (dLeaves < dAll) { dAll = dLeaves; matId = MatLeaf; }

            return dAll;
        }

        // ---- 3. 🌳 奶油原木双层猫爬架 (Cat Tree) ----
        // Rounded oak plinth + sisal scratching columns + tall 1F cozy barrel cave + 2F plump cream donut dish!
        private static float MapCatTree(bool isDouble, Vec3 p, out int matId)
        {
            float baseRx = isDouble ? 68f : 46f;
            float dPlinth = SdRoundBox(p - new Vec3(0f, 5.5f, 0f), new Vec3(baseRx, 5.5f, 30f), 4.6f);
            dPlinth = Smax(dPlinth, -p.Y, 1.8f);
            float dAll = dPlinth;
            matId = MatWood;

            // 1F Cozy rounded cream plush cave barrel (raised to comfortably clear WindowPeek ears under 2F floor)
            float caveCx = isDouble ? -28f : 0f;
            float caveRx = isDouble ? 36f : 34f;
            float dCaveOuter = SdRoundBox(p - new Vec3(caveCx, 45.5f, -2f), new Vec3(caveRx, 38.5f, 24f), 11f);
            float dCaveArch = SdWideArchCutout(p, caveCx, 7f, 77f, 18f, 27f, 17f, 30f);
            float dCave = Smax(dCaveOuter, -dCaveArch, 3.2f);
            // Soft cushion pad inside 1F cave (front edge at Z = +14, strictly behind zSplit = 15)
            float dCavePad = SdRoundBox(p - new Vec3(caveCx, 9.6f, -2f), new Vec3(caveRx - 6f, 2.8f, 16f), 2.0f);
            if (dCave < dAll) { dAll = dCave; matId = MatBase; }
            if (dCavePad < dAll) { dAll = dCavePad; matId = MatInnerCushion; }

            // Sisal scratching post(s) — cleanly grounded on plinth!
            float perchCx = isDouble ? 28f : 0f;
            float perchY = 92f;
            float dPosts;
            if (isDouble)
            {
                dPosts = SdCapsule(p, new Vec3(perchCx + 10f, 9f, -4f), new Vec3(perchCx + 10f, perchY - 4f, -4f), 8.6f);
                // Clean vertical secondary support post standing firmly on the oak base
                float dSupport = SdCapsule(p, new Vec3(12f, 9f, -12f), new Vec3(12f, perchY - 6f, -12f), 5.2f);
                dPosts = Math.Min(dPosts, dSupport);
            }
            else
            {
                float pL = SdCapsule(p, new Vec3(-32f, 9f, -10f), new Vec3(-32f, perchY - 4f, -10f), 6.2f);
                float pR = SdCapsule(p, new Vec3(32f, 9f, -10f), new Vec3(32f, perchY - 4f, -10f), 6.2f);
                dPosts = Math.Min(pL, pR);
            }
            if (dPosts < dAll) { dAll = dPosts; matId = MatSisal; }

            // 2F Creamy donut lookout platform (plump fused donut rim — never looks separated like claws!)
            float dishRx = isDouble ? 36f : 38f;
            float dishRz = 26f;
            float dDeck = SdEllipsoid(p.X - perchCx, (p.Y - perchY) * 1.55f, p.Z, dishRx, 8.6f, dishRz);

            // Smooth elliptical torus rim blended tightly with soft cloud cushion contour
            float qx = (p.X - perchCx) / (dishRx - 3.5f);
            float qz = p.Z / (dishRz - 2.5f);
            float ellLen = (float)Math.Sqrt(qx * qx + qz * qz);
            float approxRing = (ellLen - 1f) * (float)Math.Sqrt(((dishRx - 3.5f) * (dishRx - 3.5f) * qx * qx + (dishRz - 2.5f) * (dishRz - 2.5f) * qz * qz) / Math.Max(1e-5f, qx * qx + qz * qz));
            if (ellLen < 1e-4f) approxRing = -(dishRz - 2.5f);
            float frontDip = Clamp(p.Z / dishRz, 0f, 1f) * 2.5f;
            float dTorusRim = (float)Math.Sqrt(approxRing * approxRing + (p.Y - (perchY + 5.6f - frontDip)) * (p.Y - (perchY + 5.6f - frontDip))) - 6.8f;

            float dPerch = Smin(dDeck, dTorusRim, 5.2f);
            float dPerchPad = SdEllipsoid(p.X - perchCx, (p.Y - (perchY + 4.4f)) * 1.9f, p.Z, dishRx - 7.5f, 4.2f, dishRz - 6.0f);
            dPerch = Smin(dPerch, dPerchPad, 2.2f);
            if (dPerch < dAll)
            {
                dAll = dPerch;
                matId = (dPerchPad < dDeck + 1.4f && p.Y > perchY + 2.0f) ? MatInnerCushion : MatBase;
            }

            // Cute dangling plush pom-pom toy kept off the 1F doorway sightline
            float pomX = isDouble ? 14f : 31f;
            float dCord = SdCapsule(p, new Vec3(pomX, perchY - 5f, 10f), new Vec3(pomX, perchY - 20f, 10f), 1.1f);
            float dPom = SdSphere(p, new Vec3(pomX, perchY - 24f, 10f), 5.6f);
            if (dCord < dAll) { dAll = dCord; matId = MatWood; }
            if (dPom < dAll) { dAll = dPom; matId = MatPom; }

            return dAll;
        }

        // =====================================================================
        // Shading (Matches CatSdfRenderer.cs 3-point soft studio + deep multi-step AO!)
        // =====================================================================
        private static void ShadeBedPixel(
            CatBedSkin skin, bool isDouble, Vec3 p, Vec3 n, int matId, float nightWarmth,
            out float r, out float g, out float b)
        {
            float cr, cg, cb;
            float specStr = 0.035f;
            float rimStr = 0.22f;
            float diffBoost = 0.30f;

            switch (skin)
            {
                case CatBedSkin.WoodTent:
                    if (matId == MatInnerCushion) { cr = 0.85f; cg = 0.72f; cb = 0.58f; }
                    else if (matId == MatWood) { cr = 0.70f; cg = 0.51f; cb = 0.34f; specStr = 0.08f; }
                    else if (matId == MatPom) { cr = 0.96f; cg = 0.84f; cb = 0.73f; }
                    else
                    {
                        // Deepen cozy interior cave wall softly for clear blind-box depth
                        float caveInner = SmoothStep(18f, -2f, p.Z) * SmoothStep(76f, 16f, p.Y) * SmoothStep(isDouble ? 60f : 32f, isDouble ? 42f : 18f, Math.Abs(p.X));
                        float ht = Clamp(p.Y / 96f, 0f, 1f);
                        cr = 0.92f + 0.06f * ht;
                        cg = 0.84f + 0.09f * ht;
                        cb = 0.73f + 0.14f * ht;
                        float grain = (float)Math.Sin(p.X * 0.9f + p.Y * 0.4f) * (float)Math.Cos(p.Z * 0.8f) * 0.015f;
                        cr += grain; cg += grain * 0.9f; cb += grain * 0.8f;
                        cr += (0.58f - cr) * caveInner * 0.65f;
                        cg += (0.43f - cg) * caveInner * 0.65f;
                        cb += (0.31f - cb) * caveInner * 0.65f;
                    }
                    break;

                case CatBedSkin.FruitJelly:
                    if (matId == MatInnerCushion) { cr = 0.91f; cg = 0.79f; cb = 0.64f; }
                    else if (matId == MatPeelInner) { cr = 0.99f; cg = 0.90f; cb = 0.73f; }
                    else if (matId == MatLeaf) { cr = 0.37f; cg = 0.70f; cb = 0.28f; specStr = 0.12f; }
                    else if (matId == MatStem) { cr = 0.46f; cg = 0.29f; cb = 0.16f; specStr = 0.06f; }
                    else
                    {
                        // Plump juicy tangerine peel with subtle micro citrus dimples
                        float ht = Clamp(p.Y / 62f, 0f, 1f);
                        cr = 0.95f + 0.05f * ht;
                        cg = 0.47f + 0.19f * ht;
                        cb = 0.11f + 0.08f * ht;
                        float dimple = (float)(Math.Sin(p.X * 1.15f) * Math.Sin(p.Y * 1.15f) * Math.Cos(p.Z * 1.15f));
                        float dMul = dimple * 0.032f;
                        cr += dMul; cg += dMul * 0.7f;
                        specStr = 0.20f;
                        rimStr = 0.26f;
                    }
                    break;

                case CatBedSkin.CatTree:
                    if (matId == MatWood)
                    {
                        float grain = (float)Math.Sin(p.Z * 0.55f + (float)Math.Sin(p.X * 0.18f) * 2.2f) * 0.048f;
                        cr = 0.78f + grain; cg = 0.59f + grain * 0.8f; cb = 0.41f + grain * 0.6f;
                        specStr = 0.09f;
                    }
                    else if (matId == MatSisal)
                    {
                        float twist = (float)Math.Sin(p.Y * 1.65f + (float)Math.Atan2(p.Z, p.X) * 1.2f);
                        float ridge = SmoothStep(-0.35f, 0.45f, twist);
                        cr = 0.72f + ridge * 0.16f;
                        cg = 0.60f + ridge * 0.16f;
                        cb = 0.43f + ridge * 0.14f;
                        specStr = 0.02f;
                    }
                    else if (matId == MatInnerCushion)
                    {
                        cr = 0.86f; cg = 0.74f; cb = 0.61f;
                    }
                    else if (matId == MatPom)
                    {
                        cr = 0.96f; cg = 0.80f; cb = 0.70f;
                    }
                    else
                    {
                        float caveCx = isDouble ? -28f : 0f;
                        float caveInner = SmoothStep(14f, -4f, p.Z) * SmoothStep(72f, 16f, p.Y) * SmoothStep(28f, 14f, Math.Abs(p.X - caveCx));
                        float ht = Clamp(p.Y / 96f, 0f, 1f);
                        cr = 0.93f + 0.05f * ht;
                        cg = 0.87f + 0.07f * ht;
                        cb = 0.79f + 0.09f * ht;
                        cr += (0.56f - cr) * caveInner * 0.62f;
                        cg += (0.43f - cg) * caveInner * 0.62f;
                        cb += (0.33f - cb) * caveInner * 0.62f;
                    }
                    break;

                default: // CloudCushion
                    if (matId == MatInnerCushion)
                    {
                        // Rich warm caramel milk-tea plush seat (#DEBC96)
                        cr = 0.87f; cg = 0.74f; cb = 0.59f;
                    }
                    else
                    {
                        // Warm cream cloud donut with clear sculptural shadow rolloff
                        float ht = Clamp((p.Y - 2f) / 26f, 0f, 1f);
                        cr = 0.93f + 0.055f * ht;
                        cg = 0.85f + 0.095f * ht;
                        cb = 0.75f + 0.135f * ht;
                    }
                    break;
            }

            // Multi-step 3D Ambient Occlusion: gives deep, plush, tactile cave & recess shadows!
            float ao1 = Clamp(MapBedOnly(skin, isDouble, p + n * 2.0f) / 2.0f, 0.18f, 1f);
            float ao2 = Clamp(MapBedOnly(skin, isDouble, p + n * 5.0f) / 5.0f, 0.16f, 1f);
            float ao3 = Clamp(MapBedOnly(skin, isDouble, p + n * 10.5f) / 10.5f, 0.20f, 1f);
            float ao4 = Clamp(MapBedOnly(skin, isDouble, p + n * 18.0f) / 18.0f, 0.26f, 1f);
            float ao = 0.22f + 0.78f * (ao1 * 0.30f + ao2 * 0.30f + ao3 * 0.24f + ao4 * 0.16f);

            // Soften bottom of outer ring gently for richer grounded feel
            float groundAO = SmoothStep(-1f, 9f, p.Y) * 0.16f + 0.84f;
            ao *= groundAO;

            // Same soft 3-point velvet studio lighting as CatSdfRenderer.cs
            float ndlWrap = Clamp((Vec3.Dot(n, KeyDir) + 0.26f) / 1.26f, 0f, 1f);
            float ndlFill = Clamp(Vec3.Dot(n, FillDir), 0f, 1f) * 0.14f;
            float hemi = 0.5f + 0.5f * n.Y;
            float ndv = Clamp(Vec3.Dot(n, ViewDir), 0f, 1f);
            float fresnel = (float)Math.Pow(1f - ndv, 2.4);

            float shade = (0.58f + ndlWrap * (diffBoost + 0.08f) + ndlFill + hemi * 0.14f) * ao;
            r = cr * shade + 1.00f * fresnel * rimStr * 0.78f;
            g = cg * shade + 0.96f * fresnel * rimStr * 0.74f;
            b = cb * shade + 0.90f * fresnel * rimStr * 0.68f;

            // Subtle velvet/gloss top highlight
            if (specStr > 0.01f)
            {
                Vec3 halfV = (KeyDir + ViewDir).Normalized();
                float spec = (float)Math.Pow(Clamp(Vec3.Dot(n, halfV), 0f, 1f), 26.0) * specStr * ao;
                r += 1.00f * spec;
                g += 0.98f * spec;
                b += 0.94f * spec;
            }

            // Night lamp warm amber edge bounce (identical spirit to CatSdfRenderer.cs)
            if (nightWarmth > 0.001f)
            {
                float lampNdl = Clamp(Vec3.Dot(n, LampDir), 0f, 1f);
                float lampRim = (float)Math.Pow(1f - ndv, 2.2) * (0.28f + 0.72f * lampNdl);
                float tintW = nightWarmth * 0.24f;
                float rimW = lampRim * 0.36f * nightWarmth;
                r += (r * 1.03f - r) * tintW + 1.00f * rimW;
                g += (g * 0.96f - g) * tintW + 0.74f * rimW;
                b += (b * 0.86f - b) * tintW + 0.42f * rimW;

                // WoodTent cave interior glows softly warm amber at night!
                if (skin == CatBedSkin.WoodTent)
                {
                    float insideCave = SmoothStep(24f, 0f, p.Z) * SmoothStep(78f, 10f, p.Y);
                    float dx = Math.Abs(p.X) / (isDouble ? 60f : 32f);
                    float radial = SmoothStep(1.22f, 0.15f, dx);
                    float glow = insideCave * radial * nightWarmth * 0.72f;
                    r += (1.00f - r) * glow;
                    g += (0.68f - g) * glow;
                    b += (0.28f - b) * glow;
                }
            }

            r = Clamp(r, 0f, 1f);
            g = Clamp(g, 0f, 1f);
            b = Clamp(b, 0f, 1f);
        }

        private static Vec3 CalcNormal(CatBedSkin skin, bool isDouble, Vec3 p)
        {
            const float e = 0.28f;
            float dx = MapBedOnly(skin, isDouble, new Vec3(p.X + e, p.Y, p.Z)) - MapBedOnly(skin, isDouble, new Vec3(p.X - e, p.Y, p.Z));
            float dy = MapBedOnly(skin, isDouble, new Vec3(p.X, p.Y + e, p.Z)) - MapBedOnly(skin, isDouble, new Vec3(p.X, p.Y - e, p.Z));
            float dz = MapBedOnly(skin, isDouble, new Vec3(p.X, p.Y, p.Z + e)) - MapBedOnly(skin, isDouble, new Vec3(p.X, p.Y, p.Z - e));
            Vec3 v = new Vec3(dx, dy, dz);
            float len = v.Length();
            return (len > 1e-5f) ? (v * (1f / len)) : new Vec3(0f, 1f, 0f);
        }

        // =====================================================================
        // SDF Math Primitives
        // =====================================================================
        private static float Clamp(float v, float lo, float hi)
        {
            return (v < lo) ? lo : ((v > hi) ? hi : v);
        }

        private static float SmoothStep(float e0, float e1, float x)
        {
            float denom = e1 - e0;
            if (Math.Abs(denom) < 1e-6f) return (x >= e1) ? 1f : 0f;
            float t = Clamp((x - e0) / denom, 0f, 1f);
            return t * t * (3f - 2f * t);
        }

        private static float Smin(float a, float b, float k)
        {
            float h = Clamp(0.5f + 0.5f * (b - a) / k, 0f, 1f);
            return b + (a - b) * h - k * h * (1f - h);
        }

        private static float Smax(float a, float b, float k)
        {
            return -Smin(-a, -b, k);
        }

        private static float SdSphere(Vec3 p, Vec3 c, float r)
        {
            float dx = p.X - c.X, dy = p.Y - c.Y, dz = p.Z - c.Z;
            return (float)Math.Sqrt(dx * dx + dy * dy + dz * dz) - r;
        }

        private static float SdEllipsoid(float lx, float ly, float lz, float rx, float ry, float rz)
        {
            float k0x = lx / rx, k0y = ly / ry, k0z = lz / rz;
            float k0 = (float)Math.Sqrt(k0x * k0x + k0y * k0y + k0z * k0z);
            if (k0 < 1e-5f) return -Math.Min(rx, Math.Min(ry, rz));
            float k1x = lx / (rx * rx), k1y = ly / (ry * ry), k1z = lz / (rz * rz);
            float k1 = (float)Math.Sqrt(k1x * k1x + k1y * k1y + k1z * k1z);
            return k0 * (k0 - 1f) / k1;
        }

        private static float SdRoundBox(Vec3 p, Vec3 b, float r)
        {
            float qx = Math.Abs(p.X) - (b.X - r);
            float qy = Math.Abs(p.Y) - (b.Y - r);
            float qz = Math.Abs(p.Z) - (b.Z - r);
            float ox = Math.Max(qx, 0f), oy = Math.Max(qy, 0f), oz = Math.Max(qz, 0f);
            float outD = (float)Math.Sqrt(ox * ox + oy * oy + oz * oz);
            float inD = Math.Min(Math.Max(qx, Math.Max(qy, qz)), 0f);
            return outD + inD - r;
        }

        private static float SdCapsule(Vec3 p, Vec3 a, Vec3 b, float r)
        {
            float bax = b.X - a.X, bay = b.Y - a.Y, baz = b.Z - a.Z;
            float l2 = bax * bax + bay * bay + baz * baz;
            if (l2 < 1e-5f) return SdSphere(p, a, r);
            float pax = p.X - a.X, pay = p.Y - a.Y, paz = p.Z - a.Z;
            float h = Clamp((pax * bax + pay * bay + paz * baz) / l2, 0f, 1f);
            float dx = pax - bax * h, dy = pay - bay * h, dz = paz - baz * h;
            return (float)Math.Sqrt(dx * dx + dy * dy + dz * dz) - r;
        }

        private static float SdRoundCone(Vec3 p, Vec3 a, Vec3 b, float r1, float r2)
        {
            float bax = b.X - a.X, bay = b.Y - a.Y, baz = b.Z - a.Z;
            float l2 = bax * bax + bay * bay + baz * baz;
            if (l2 < 1e-5f) return SdSphere(p, a, Math.Max(r1, r2));
            float pax = p.X - a.X, pay = p.Y - a.Y, paz = p.Z - a.Z;
            float h = Clamp((pax * bax + pay * bay + paz * baz) / l2, 0f, 1f);
            float dx = pax - bax * h, dy = pay - bay * h, dz = paz - baz * h;
            float r = r1 + (r2 - r1) * h;
            return (float)Math.Sqrt(dx * dx + dy * dy + dz * dz) - r;
        }

        private static float SdWideArchCutout(Vec3 p, float cx, float bottomY, float topY, float cz, float halfW, float archRise, float depth)
        {
            float dx = Math.Abs(p.X - cx);
            float dz = Math.Abs(p.Z - cz);
            float springY = topY - archRise;
            float d2D;
            if (p.Y > springY && archRise > 0.5f)
            {
                float ex = dx / Math.Max(1f, halfW);
                float ey = (p.Y - springY) / archRise;
                float k0 = (float)Math.Sqrt(ex * ex + ey * ey);
                if (k0 < 1e-5f)
                {
                    d2D = -Math.Min(halfW, archRise);
                }
                else
                {
                    float kx = dx / (halfW * halfW);
                    float ky = (p.Y - springY) / (archRise * archRise);
                    float k1 = (float)Math.Sqrt(kx * kx + ky * ky);
                    d2D = k0 * (k0 - 1f) / k1;
                }
            }
            else
            {
                float midY = (bottomY + springY) * 0.5f;
                float halfH = (springY - bottomY) * 0.5f;
                float qx = dx - halfW;
                float qy = Math.Abs(p.Y - midY) - halfH;
                float ox = Math.Max(qx, 0f), oy = Math.Max(qy, 0f);
                d2D = (float)Math.Sqrt(ox * ox + oy * oy) + Math.Min(Math.Max(qx, qy), 0f);
            }
            float qz = dz - depth;
            float oA = Math.Max(d2D, 0f), oZ = Math.Max(qz, 0f);
            return (float)Math.Sqrt(oA * oA + oZ * oZ) + Math.Min(Math.Max(d2D, qz), 0f);
        }

        private static float SdLeaf3D(Vec3 p, float yaw, float pitch, float len, float wid, float thick)
        {
            float cy = (float)Math.Cos(yaw), sy = (float)Math.Sin(yaw);
            float x1 = p.X * cy - p.Z * sy;
            float z1 = p.X * sy + p.Z * cy;
            float y1 = p.Y;
            float cp = (float)Math.Cos(pitch), sp = (float)Math.Sin(pitch);
            float x2 = x1 * cp - y1 * sp;
            float y2 = x1 * sp + y1 * cp;
            float lx = x2 - len * 0.52f;
            float ly = y2 - (float)Math.Sin(Clamp(x2 / len, 0f, 1f) * Math.PI) * 1.4f;
            float lz = z1;
            return SdEllipsoid(lx, ly, lz, len * 0.55f, thick, wid);
        }
    }
}
