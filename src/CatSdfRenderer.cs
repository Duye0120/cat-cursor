using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Runtime.CompilerServices;
using System.Threading.Tasks;

namespace CatCursorApp
{
    // =========================================================================
    // True 3D Smooth-Union SDF Raymarching Renderer (Pure C#, 0 dependencies)
    // - Smooth-blended organic 3D cat anatomy (skull, ears, spine, 2-bone IK limbs,
    //   curved 6-segment tail) via polynomial smin
    // - Central-difference 3D normals + key/fill/Fresnel rim lighting + fake AO
    // - 3D local-space procedural coats: Black, Orange Tabby, Tuxedo (+bow),
    //   Calico, Siamese, Smoke Grey Tabby (+collar & bell)
    // - True 3D surface-projected eyes (amber rings / glossy / happy / blink / dizzy),
    //   nose, open mouth, and forehead 3D loading spinner
    // - Sub-pixel anti-aliased die-cut white sticker outline from ray minDist
    // - Soft ground plane shadow + multithreaded Parallel.For tight-AABB evaluation
    // =========================================================================
    public static class CatSdfRenderer
    {
        private const float ElevRad = 24f * (float)Math.PI / 180f;
        private static readonly float SinElev = (float)Math.Sin(ElevRad);
        private static readonly float CosElev = (float)Math.Cos(ElevRad);

        // Pre-computed scene geometry for one frame (shared by GPU D3D11 HLSL & CPU fallback)
        public struct SdfScene
        {
            public CatSkin Skin;
            public Pose3D Pose;

            public Vec3 Pelvis, Mid, Chest, Neck, Head;
            public Vec3 ShL, ElL, FtL;
            public Vec3 ShR, ElR, FtR;
            public Vec3 HipL, KnL, BkL;
            public Vec3 HipR, KnR, BkR;

            public Vec3 T0, T1, T2, T3, T4, T5, T6;

            public Vec3 EarL0, EarL1;
            public Vec3 EarR0, EarR1;

            public Vec3 HeadR, HeadU, HeadF;
            public Vec3 BodyR, BodyU, BodyF;

            public Vec3 BoundCenter;
            public float BoundRadius;
        }

        private static readonly ParallelOptions CpuParallelOpts = new ParallelOptions { MaxDegreeOfParallelism = 4 };

        // Fast math helpers
        private static float Clamp(float v, float lo, float hi) { return v < lo ? lo : (v > hi ? hi : v); }
        private static float SmoothStep(float e0, float e1, float x)
        {
            float t = Clamp((x - e0) / (e1 - e0), 0f, 1f);
            return t * t * (3f - 2f * t);
        }

        // Polynomial smooth minimum (organic clay/sculpt blending)
        private static float Smin(float a, float b, float k)
        {
            float h = Clamp(0.5f + 0.5f * (b - a) / k, 0f, 1f);
            return b + (a - b) * h - k * h * (1f - h);
        }

        private static float SdSphere(Vec3 p, Vec3 c, float r)
        {
            float dx = p.X - c.X, dy = p.Y - c.Y, dz = p.Z - c.Z;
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

        // Ellipsoid in head local space (fast approximate SDF)
        private static float SdEllipsoidLocal(float lx, float ly, float lz, float rx, float ry, float rz)
        {
            float k0x = lx / rx, k0y = ly / ry, k0z = lz / rz;
            float k0 = (float)Math.Sqrt(k0x * k0x + k0y * k0y + k0z * k0z);
            if (k0 < 1e-5f) return -Math.Min(rx, Math.Min(ry, rz));
            float k1x = lx / (rx * rx), k1y = ly / (ry * ry), k1z = lz / (rz * rz);
            float k1 = (float)Math.Sqrt(k1x * k1x + k1y * k1y + k1z * k1z);
            return k0 * (k0 - 1f) / k1;
        }

        private static Vec3 RotateEuler(Vec3 v, float pitch, float yaw, float roll)
        {
            float cp = (float)Math.Cos(pitch), sp = (float)Math.Sin(pitch);
            float y1 = v.Y * cp - v.Z * sp;
            float z1 = v.Y * sp + v.Z * cp;
            float x1 = v.X;

            float cr = (float)Math.Cos(roll), sr = (float)Math.Sin(roll);
            float x2 = x1 * cr - y1 * sr;
            float y2 = x1 * sr + y1 * cr;
            float z2 = z1;

            float cy = (float)Math.Cos(yaw), sy = (float)Math.Sin(yaw);
            return new Vec3(x2 * cy + z2 * sy, y2, -x2 * sy + z2 * cy);
        }

        private static Vec3 ApplyRoot(Vec3 local, Pose3D p, float baseYawRad)
        {
            float sq = Clamp(p.Squash, 0.72f, 1.28f);
            float invSq = 1f / (float)Math.Sqrt(sq);
            Vec3 q = new Vec3(local.X * invSq, (local.Y - p.PivotY) * sq, local.Z * invSq);
            q = RotateEuler(q, p.RootPitch, p.RootYaw + baseYawRad, p.RootRoll);
            return new Vec3(q.X + p.RootX, q.Y + p.PivotY + p.RootY, q.Z + p.RootZ);
        }

        private static Vec3 Solve2BoneIK(Vec3 hip, Vec3 foot, float l1, float l2, Vec3 bendDir)
        {
            Vec3 diff = foot - hip;
            float d = diff.Length();
            float maxD = (l1 + l2) * 0.985f;
            float minD = Math.Abs(l1 - l2) + 0.5f;
            if (d < 1e-4f) return hip + bendDir.Normalized() * l1;
            float cd = Clamp(d, minD, maxD);
            Vec3 dir = diff * (1f / d);
            float cosA = Clamp((l1 * l1 + cd * cd - l2 * l2) / (2f * l1 * cd), -1f, 1f);
            float sinA = (float)Math.Sqrt(Math.Max(0f, 1f - cosA * cosA));
            Vec3 perp = bendDir - dir * Vec3.Dot(bendDir, dir);
            if (perp.Length() < 1e-4f) perp = Vec3.Cross(dir, new Vec3(1f, 0f, 0f));
            perp = perp.Normalized();
            return hip + dir * (l1 * cosA) + perp * (l1 * sinA);
        }

        public static SdfScene BuildScene(CatSkin skin, Pose3D pose, float baseYawDeg)
        {
            SdfScene sc = new SdfScene();
            sc.Skin = skin;
            sc.Pose = pose;
            float baseYawRad = baseYawDeg * (float)Math.PI / 180f;
            float totalYaw = pose.RootYaw + baseYawRad;

            bool isSlender = (skin == CatSkin.Siamese);
            bool isChonky = (skin == CatSkin.DarkTabby);

            Vec3 pelvisL = new Vec3(pose.PelvisX, pose.PelvisY, pose.PelvisZ + (isSlender ? -1.0f : 0f));
            Vec3 chestL = new Vec3(pose.ChestX, pose.ChestY, pose.ChestZ + (isSlender ? 1.0f : 0f));
            Vec3 midL = Vec3.Lerp(pelvisL, chestL, 0.5f);
            midL.Y -= isChonky ? 1.8f : (isSlender ? 0.9f : 1.2f);
            Vec3 headL = new Vec3(pose.HeadX, pose.HeadY + (isSlender ? 0.8f : 0f), pose.HeadZ + (isSlender ? 0.8f : 0f));
            Vec3 neckL = Vec3.Lerp(chestL, headL, 0.48f);

            sc.Pelvis = ApplyRoot(pelvisL, pose, baseYawRad);
            sc.Mid = ApplyRoot(midL, pose, baseYawRad);
            sc.Chest = ApplyRoot(chestL, pose, baseYawRad);
            sc.Neck = ApplyRoot(neckL, pose, baseYawRad);
            sc.Head = ApplyRoot(headL, pose, baseYawRad);

            // Shoulders, hips, and 2-bone IK limbs
            Vec3 shLL = chestL + new Vec3(7.6f, -3.5f, 2.5f);
            Vec3 shRL = chestL + new Vec3(-7.6f, -3.5f, 2.5f);
            Vec3 hipLL = pelvisL + new Vec3(8.0f, -2.5f, -1.5f);
            Vec3 hipRL = pelvisL + new Vec3(-8.0f, -2.5f, -1.5f);

            Vec3 ftFLL = new Vec3(pose.LegFL.X, pose.LegFL.Y + 4.2f, pose.LegFL.Z);
            Vec3 ftFRL = new Vec3(pose.LegFR.X, pose.LegFR.Y + 4.2f, pose.LegFR.Z);
            Vec3 ftBLL = new Vec3(pose.LegBL.X, pose.LegBL.Y + 4.2f, pose.LegBL.Z);
            Vec3 ftBRL = new Vec3(pose.LegBR.X, pose.LegBR.Y + 4.2f, pose.LegBR.Z);

            Vec3 elFLL = Solve2BoneIK(shLL, ftFLL, 10.8f, 10.8f, new Vec3(0.15f, -0.1f, -1f));
            Vec3 elFRL = Solve2BoneIK(shRL, ftFRL, 10.8f, 10.8f, new Vec3(-0.15f, -0.1f, -1f));
            Vec3 knBLL = Solve2BoneIK(hipLL, ftBLL, 11.8f, 11.2f, new Vec3(0.25f, 0.2f, 1f));
            Vec3 knBRL = Solve2BoneIK(hipRL, ftBRL, 11.8f, 11.2f, new Vec3(-0.25f, 0.2f, 1f));

            sc.ShL = ApplyRoot(shLL, pose, baseYawRad);
            sc.ElL = ApplyRoot(elFLL, pose, baseYawRad);
            sc.FtL = ApplyRoot(ftFLL, pose, baseYawRad);
            sc.ShR = ApplyRoot(shRL, pose, baseYawRad);
            sc.ElR = ApplyRoot(elFRL, pose, baseYawRad);
            sc.FtR = ApplyRoot(ftFRL, pose, baseYawRad);

            sc.HipL = ApplyRoot(hipLL, pose, baseYawRad);
            sc.KnL = ApplyRoot(knBLL, pose, baseYawRad);
            sc.BkL = ApplyRoot(ftBLL, pose, baseYawRad);
            sc.HipR = ApplyRoot(hipRL, pose, baseYawRad);
            sc.KnR = ApplyRoot(knBRL, pose, baseYawRad);
            sc.BkR = ApplyRoot(ftBRL, pose, baseYawRad);

            // 6-segment smooth curved tail
            float segLen = (isSlender ? 48f : 46f) / 6f;
            Vec3 cur = pelvisL + new Vec3(0f, 3.0f, -9.5f);
            Vec3[] tArr = new Vec3[7];
            tArr[0] = ApplyRoot(cur, pose, baseYawRad);
            for (int i = 1; i <= 6; i++)
            {
                float u = i / 6f;
                float pitch = pose.TailLift + pose.TailCurlUp * u * u;
                float side = pose.TailSide + pose.TailCurlSide * u + pose.TailWave * (float)Math.Sin(pose.TailPhase - u * 4.0f) * u;
                float cp = (float)Math.Cos(pitch), sp = (float)Math.Sin(pitch);
                float cs = (float)Math.Cos(side), ss = (float)Math.Sin(side);
                cur = cur + new Vec3(ss * cp * segLen, sp * segLen, -cs * cp * segLen);
                if (pose.TailGround > 0.5f && cur.Y < 3.8f) cur.Y = 3.8f;
                tArr[i] = ApplyRoot(cur, pose, baseYawRad);
            }
            sc.T0 = tArr[0]; sc.T1 = tArr[1]; sc.T2 = tArr[2]; sc.T3 = tArr[3];
            sc.T4 = tArr[4]; sc.T5 = tArr[5]; sc.T6 = tArr[6];

            // Body & Head orthonormal frames
            sc.BodyF = RotateEuler(new Vec3(0f, 0f, 1f), pose.RootPitch, totalYaw, pose.RootRoll).Normalized();
            sc.BodyR = RotateEuler(new Vec3(1f, 0f, 0f), pose.RootPitch, totalYaw, pose.RootRoll).Normalized();
            sc.BodyU = RotateEuler(new Vec3(0f, 1f, 0f), pose.RootPitch, totalYaw, pose.RootRoll).Normalized();

            Vec3 hf = RotateEuler(new Vec3(0f, 0f, 1f), pose.HeadPitch, pose.HeadYaw, pose.HeadRoll);
            Vec3 hr = RotateEuler(new Vec3(1f, 0f, 0f), pose.HeadPitch, pose.HeadYaw, pose.HeadRoll);
            Vec3 hu = RotateEuler(new Vec3(0f, 1f, 0f), pose.HeadPitch, pose.HeadYaw, pose.HeadRoll);
            sc.HeadF = RotateEuler(hf, pose.RootPitch, totalYaw, pose.RootRoll).Normalized();
            sc.HeadR = RotateEuler(hr, pose.RootPitch, totalYaw, pose.RootRoll).Normalized();
            sc.HeadU = RotateEuler(hu, pose.RootPitch, totalYaw, pose.RootRoll).Normalized();

            // Sculpted rounded-cone ears (cute plush proportions for all coats; Siamese subtly refined, DarkTabby cozy round)
            float earSplayBase = isSlender ? 0.38f : 0.36f;
            float earLen = isSlender ? 18.4f : (isChonky ? 16.4f : 17.5f);
            float earOffX = isSlender ? 9.8f : 10.5f;
            float earOffY = isSlender ? 9.4f : 9.5f;
            Vec3 earLDir = (sc.HeadU * 1.0f + sc.HeadR * (earSplayBase + pose.EarLSplay * 0.55f) + sc.HeadF * (0.14f + pose.EarLPitch * 0.65f)).Normalized();
            sc.EarL0 = sc.Head + sc.HeadR * earOffX + sc.HeadU * earOffY + sc.HeadF * 1.0f;
            sc.EarL1 = sc.EarL0 + earLDir * earLen;

            Vec3 earRDir = (sc.HeadU * 1.0f - sc.HeadR * (earSplayBase + pose.EarRSplay * 0.55f) + sc.HeadF * (0.14f + pose.EarRPitch * 0.65f)).Normalized();
            sc.EarR0 = sc.Head - sc.HeadR * earOffX + sc.HeadU * earOffY + sc.HeadF * 1.0f;
            sc.EarR1 = sc.EarR0 + earRDir * earLen;

            // Tight world bounding sphere for quick ray rejection
            sc.BoundCenter = new Vec3(
                (sc.Pelvis.X + sc.Head.X) * 0.5f,
                (sc.Pelvis.Y + sc.Head.Y) * 0.5f + 4f,
                (sc.Pelvis.Z + sc.Head.Z) * 0.5f);
            sc.BoundRadius = 68f;
            return sc;
        }

        // Core 3D Smooth-Union Signed Distance Field (with per-breed 3D proportions!)
        private static float MapSdf(ref SdfScene sc, Vec3 p, out int matId)
        {
            bool isSlender = (sc.Skin == CatSkin.Siamese);
            bool isChonky = (sc.Skin == CatSkin.DarkTabby);
            float ts = isSlender ? 0.89f : (isChonky ? 1.12f : 1.0f);
            float ls = isSlender ? 0.90f : (isChonky ? 1.05f : 1.0f);
            float tl = isSlender ? 0.86f : (isChonky ? 1.12f : 1.0f);

            // 1. Torso: pelvis -> mid -> chest -> neck blended organically
            float dPelvis = SdRoundCone(p, sc.Pelvis, sc.Mid, 12.6f * ts, 13.0f * ts);
            float dChest = SdRoundCone(p, sc.Mid, sc.Chest, 13.0f * ts, 12.8f * ts);
            float dNeck = SdRoundCone(p, sc.Chest, sc.Neck, 10.8f * ts, 9.2f * ts);
            float dBody = Smin(Smin(dPelvis, dChest, 5.5f), dNeck, 4.5f);

            // 2. Sculpted 3D Head (adorable soft-round Q-version: Siamese slightly petite, DarkTabby extra plush)
            Vec3 hp = p - sc.Head;
            float hlx = Vec3.Dot(hp, sc.HeadR);
            float hly = Vec3.Dot(hp, sc.HeadU);
            float hlz = Vec3.Dot(hp, sc.HeadF);
            float cheek = SmoothStep(4f, -10f, hly) * (isSlender ? 1.9f : (isChonky ? 2.9f : 2.4f));
            float hRx = (isSlender ? 20.4f : (isChonky ? 22.4f : 21.8f)) + cheek;
            float hRy = isSlender ? 17.2f : (isChonky ? 18.1f : 17.8f);
            float dHead = SdEllipsoidLocal(hlx, hly, hlz, hRx, hRy, 19.0f);

            // 3. Sculpted 3D Ears smoothly melted into skull crown
            float earR0 = isSlender ? 8.0f : (isChonky ? 8.4f : 8.2f);
            float earR1 = isSlender ? 2.1f : (isChonky ? 2.4f : 2.2f);
            float dEarL = SdRoundCone(p, sc.EarL0, sc.EarL1, earR0, earR1);
            float dEarR = SdRoundCone(p, sc.EarR0, sc.EarR1, earR0, earR1);
            float dEars = Math.Min(dEarL, dEarR);
            float dHeadWithEars = Smin(dHead, dEars, 3.2f);

            float d = Smin(dBody, dHeadWithEars, 5.0f);

            // 4. 4 Limbs (2-bone IK round cones + rounded paws)
            float dFL = Math.Min(
                SdRoundCone(p, sc.ShL, sc.ElL, 5.6f * ls, 4.5f * ls),
                SdRoundCone(p, sc.ElL, sc.FtL, 4.5f * ls, 4.4f * ls));
            float dFR = Math.Min(
                SdRoundCone(p, sc.ShR, sc.ElR, 5.6f * ls, 4.5f * ls),
                SdRoundCone(p, sc.ElR, sc.FtR, 4.5f * ls, 4.4f * ls));
            float dBL = Math.Min(
                SdRoundCone(p, sc.HipL, sc.KnL, 7.2f * ls, 5.2f * ls),
                SdRoundCone(p, sc.KnL, sc.BkL, 5.1f * ls, 4.5f * ls));
            float dBR = Math.Min(
                SdRoundCone(p, sc.HipR, sc.KnR, 7.2f * ls, 5.2f * ls),
                SdRoundCone(p, sc.KnR, sc.BkR, 5.1f * ls, 4.5f * ls));

            float dLegs = Math.Min(Math.Min(dFL, dFR), Math.Min(dBL, dBR));
            d = Smin(d, dLegs, 3.2f);

            // 5. 6-Segment Smooth Tapered Tail
            float dTail = SdRoundCone(p, sc.T0, sc.T1, 4.6f * tl, 4.2f * tl);
            dTail = Math.Min(dTail, SdRoundCone(p, sc.T1, sc.T2, 4.2f * tl, 3.8f * tl));
            dTail = Math.Min(dTail, SdRoundCone(p, sc.T2, sc.T3, 3.8f * tl, 3.4f * tl));
            dTail = Math.Min(dTail, SdRoundCone(p, sc.T3, sc.T4, 3.4f * tl, 3.0f * tl));
            dTail = Math.Min(dTail, SdRoundCone(p, sc.T4, sc.T5, 3.0f * tl, 2.7f * tl));
            dTail = Math.Min(dTail, SdRoundCone(p, sc.T5, sc.T6, 2.7f * tl, 2.5f * tl));
            d = Smin(d, dTail, 3.0f);

            // 6. Optional cute collar / bow-tie for Tuxedo & Smoke!
            float dCollar = 1e6f;
            if (sc.Skin == CatSkin.Tuxedo || sc.Skin == CatSkin.Smoke)
            {
                Vec3 collarC = Vec3.Lerp(sc.Chest, sc.Neck, 0.55f) + sc.BodyF * 1.5f;
                Vec3 cp = p - collarC;
                float cy = Vec3.Dot(cp, sc.BodyU);
                float cr = (float)Math.Sqrt(cp.X * cp.X + cp.Y * cp.Y + cp.Z * cp.Z - cy * cy + 1e-6f);
                float dBand = (float)Math.Sqrt((cr - 10.6f) * (cr - 10.6f) + cy * cy) - 1.9f;
                if (sc.Skin == CatSkin.Tuxedo)
                {
                    // Cute red bow tie in front of neck
                    Vec3 bowC = collarC + sc.BodyF * 11.2f - sc.BodyU * 1.2f;
                    float dBowL = SdRoundCone(p, bowC, bowC + sc.BodyR * 5.2f + sc.BodyU * 0.6f, 2.0f, 3.4f);
                    float dBowR = SdRoundCone(p, bowC, bowC - sc.BodyR * 5.2f + sc.BodyU * 0.6f, 2.0f, 3.4f);
                    dCollar = Math.Min(dBand, Math.Min(dBowL, dBowR));
                }
                else
                {
                    // Cute red collar + little silver bell for Smoke tabby
                    Vec3 bellC = collarC + sc.BodyF * 11.5f - sc.BodyU * 2.5f;
                    dCollar = Math.Min(dBand, SdSphere(p, bellC, 3.1f));
                }
                d = Math.Min(d, dCollar);
            }

            // Identify closest material region
            if (dCollar <= d + 0.05f) matId = 5;
            else if (dEars < dHead - 0.5f && dEars <= d + 1.2f) matId = 2;
            else if (dHead <= dBody + 1.0f && dHead <= dLegs && dHead <= dTail) matId = 1;
            else if (dTail <= dBody && dTail <= dLegs) matId = 4;
            else
            {
                float dPaw;
                float pawR = isSlender ? 6.4f : 5.2f;
                dPaw = Math.Min(
                    Math.Min(SdSphere(p, sc.FtL, pawR), SdSphere(p, sc.FtR, pawR)),
                    Math.Min(SdSphere(p, sc.BkL, pawR), SdSphere(p, sc.BkR, pawR)));
                matId = (dPaw <= d + 1.8f) ? 3 : 0;
            }
            return d;
        }

        private static float MapSdfOnly(ref SdfScene sc, Vec3 p)
        {
            int unused;
            return MapSdf(ref sc, p, out unused);
        }

        // Fast 4-tap tetrahedron normal (33% fewer SDF evaluations vs 6-tap central difference, identical visual quality)
        private static Vec3 CalcNormal(ref SdfScene sc, Vec3 p)
        {
            const float e = 0.50f;
            float d1 = MapSdfOnly(ref sc, new Vec3(p.X + e, p.Y - e, p.Z - e));
            float d2 = MapSdfOnly(ref sc, new Vec3(p.X - e, p.Y - e, p.Z + e));
            float d3 = MapSdfOnly(ref sc, new Vec3(p.X - e, p.Y + e, p.Z - e));
            float d4 = MapSdfOnly(ref sc, new Vec3(p.X + e, p.Y + e, p.Z + e));
            return new Vec3(
                d1 - d2 - d3 + d4,
                -d1 - d2 + d3 + d4,
                -d1 + d2 - d3 + d4).Normalized();
        }

        private static void ShadeSurface(
            ref SdfScene sc, Vec3 p, Vec3 n, Vec3 viewDir, int matId,
            out float r, out float g, out float b)
        {
            // Local coordinates for rigid 3D fur patterns
            Vec3 bp = p - sc.Mid;
            float blx = Vec3.Dot(bp, sc.BodyR);
            float bly = Vec3.Dot(bp, sc.BodyU);
            float blz = Vec3.Dot(bp, sc.BodyF);

            Vec3 hp = p - sc.Head;
            float hlx = Vec3.Dot(hp, sc.HeadR);
            float hly = Vec3.Dot(hp, sc.HeadU);
            float hlz = Vec3.Dot(hp, sc.HeadF);

            // Base coat color in 0..1 RGB
            float cr, cg, cb;
            float rimStrength = 0.24f;
            float rimR = 0.42f, rimG = 0.42f, rimB = 0.45f;
            float diffBoost = 0.26f;

            switch (sc.Skin)
            {
                case CatSkin.Orange:
                    // Marmalade orange tabby with 3D stripes + warm cream belly/muzzle
                    cr = 0.93f; cg = 0.56f; cb = 0.21f;
                    rimR = 1.0f; rimG = 0.80f; rimB = 0.50f; rimStrength = 0.30f;
                    if (matId == 4)
                    {
                        // Tail stripes
                        float wave = (float)Math.Sin((p - sc.T0).Length() * 0.72f);
                        if (wave > 0.22f) { cr = 0.76f; cg = 0.36f; cb = 0.08f; }
                    }
                    else if (matId == 1)
                    {
                        // Cream muzzle & cheeks + forehead M tabby stripes
                        float muzzle = SmoothStep(11f, 16f, hlz) * SmoothStep(2f, -9f, hly) * SmoothStep(13f, 5f, Math.Abs(hlx));
                        cr += (0.99f - cr) * muzzle * 0.75f;
                        cg += (0.91f - cg) * muzzle * 0.75f;
                        cb += (0.76f - cb) * muzzle * 0.75f;
                        if (hly > 6.5f && hlz > 4f && Math.Abs(hlx) < 11f)
                        {
                            float s3 = (float)Math.Cos(hlx * 0.72f);
                            if (s3 > 0.48f) { cr = 0.76f; cg = 0.36f; cb = 0.08f; }
                        }
                    }
                    else if (matId == 3)
                    {
                        // Cute lighter paws
                        cr = 0.98f; cg = 0.87f; cb = 0.70f;
                    }
                    else if (matId == 0)
                    {
                        // Back stripes + cream belly
                        if (bly > 2f)
                        {
                            float stripe = (float)Math.Sin(blz * 0.44f);
                            if (stripe > 0.25f) { cr = 0.76f; cg = 0.36f; cb = 0.08f; }
                        }
                        float belly = SmoothStep(0f, -8f, bly) * SmoothStep(10f, 3f, Math.Abs(blx));
                        cr += (0.99f - cr) * belly * 0.8f;
                        cg += (0.90f - cg) * belly * 0.8f;
                        cb += (0.74f - cb) * belly * 0.8f;
                    }
                    break;

                case CatSkin.Tuxedo:
                    // Sleek black coat + white bib, white muzzle blaze, white socks, red bow tie!
                    cr = 0.08f; cg = 0.085f; cb = 0.10f;
                    rimR = 0.40f; rimG = 0.42f; rimB = 0.48f; rimStrength = 0.34f;
                    if (matId == 5)
                    {
                        cr = 0.85f; cg = 0.16f; cb = 0.18f; rimR = 1.0f; rimG = 0.55f; rimB = 0.55f;
                    }
                    else if (matId == 3)
                    {
                        // White socks!
                        cr = 0.96f; cg = 0.96f; cb = 0.95f;
                    }
                    else if (matId == 1)
                    {
                        // Classic inverted-V tuxedo face blaze
                        float blaze = SmoothStep(9f, 14f, hlz) * SmoothStep(6f, -5f, hly) * SmoothStep(11f - hly * 0.6f, 4f, Math.Abs(hlx));
                        if (blaze > 0.35f) { cr = 0.96f; cg = 0.96f; cb = 0.95f; }
                    }
                    else if (matId == 0)
                    {
                        float bib = SmoothStep(2f, 10f, blz) * SmoothStep(10f, 3f, Math.Abs(blx)) * SmoothStep(6f, -4f, bly);
                        if (bib > 0.25f) { cr = 0.96f; cg = 0.96f; cb = 0.95f; }
                    }
                    break;

                case CatSkin.Calico:
                    // Creamy white with warm ginger & espresso patches
                    cr = 0.97f; cg = 0.95f; cb = 0.91f;
                    rimR = 1.0f; rimG = 0.98f; rimB = 0.94f; rimStrength = 0.16f;
                    if (matId == 4)
                    {
                        float td = (p - sc.T0).Length();
                        if (td > 26f) { cr = 0.22f; cg = 0.15f; cb = 0.12f; }
                        else if (td > 10f) { cr = 0.90f; cg = 0.50f; cb = 0.18f; }
                    }
                    else if (matId == 1 || matId == 2)
                    {
                        // Ginger patch over left ear/side, dark chocolate patch over right ear
                        if (hlx > 3f && hly > 2f) { cr = 0.91f; cg = 0.51f; cb = 0.18f; }
                        else if (hlx < -5f && hly > 5f) { cr = 0.24f; cg = 0.16f; cb = 0.13f; }
                    }
                    else if (matId == 0)
                    {
                        float n1 = (float)Math.Sin(blx * 0.18f + blz * 0.14f) * (float)Math.Cos(bly * 0.16f);
                        if (n1 > 0.32f && bly > -2f) { cr = 0.90f; cg = 0.50f; cb = 0.18f; }
                        else if (n1 < -0.42f && bly > -1f) { cr = 0.23f; cg = 0.16f; cb = 0.13f; }
                    }
                    break;

                case CatSkin.Siamese:
                    // Adorable Seal-Point Siamese: warm cream fur, soft toasted mocha back saddle, warm espresso-chocolate mask/ears/paws/tail
                    cr = 0.93f; cg = 0.88f; cb = 0.79f;
                    rimR = 1.0f; rimG = 0.96f; rimB = 0.88f; rimStrength = 0.18f;
                    if (matId == 2 || matId == 3 || matId == 4)
                    {
                        cr = 0.21f; cg = 0.15f; cb = 0.12f;
                        rimR = 0.54f; rimG = 0.43f; rimB = 0.35f; rimStrength = 0.26f;
                    }
                    else if (matId == 1)
                    {
                        // Soft fuzzy espresso-chocolate mask blending gently into creamy cheeks
                        float rFace = (float)Math.Sqrt(hlx * hlx + (hly + 0.8f) * (hly + 0.8f));
                        float mask = SmoothStep(6.0f, 15.2f, hlz) * SmoothStep(16.2f, 6.8f, rFace);
                        cr += (0.20f - cr) * mask;
                        cg += (0.145f - cg) * mask;
                        cb += (0.115f - cb) * mask;
                    }
                    else if (matId == 0)
                    {
                        // Gentle toasted warm mocha back saddle fading smoothly to creamy chest & belly
                        float saddle = SmoothStep(-2.5f, 6.5f, bly) * SmoothStep(14.5f, 4.5f, Math.Abs(blx)) * SmoothStep(15.0f, -1.0f, blz);
                        cr += (0.48f - cr) * saddle * 0.72f;
                        cg += (0.40f - cg) * saddle * 0.72f;
                        cb += (0.34f - cb) * saddle * 0.72f;
                    }
                    break;

                case CatSkin.DarkTabby:
                    // Chonky Black-Smoke Ghost Tabby (黑烟虎斑狸花): charcoal-smoke undercoat, obsidian tiger stripes, signature silvery chest ruff!
                    cr = 0.19f; cg = 0.195f; cb = 0.205f;
                    rimR = 0.60f; rimG = 0.62f; rimB = 0.65f; rimStrength = 0.34f; diffBoost = 0.24f;
                    if (matId == 3)
                    {
                        // Solid velvet black paws
                        cr = 0.048f; cg = 0.050f; cb = 0.056f;
                    }
                    else if (matId == 2)
                    {
                        // Charcoal-black ears
                        cr = 0.082f; cg = 0.084f; cb = 0.090f;
                    }
                    else if (matId == 4)
                    {
                        // Obsidian ringed tabby tail
                        float td = (p - sc.T0).Length();
                        if (td > 34f || (float)Math.Sin(td * 0.78f) > 0.08f) { cr = 0.048f; cg = 0.050f; cb = 0.056f; }
                    }
                    else if (matId == 1)
                    {
                        // Subtle silvery cheek dust + dark forehead M-mark & cheek tabby stripes
                        float cheekDust = SmoothStep(2.0f, -8.0f, hly) * SmoothStep(7.0f, 15.0f, Math.Abs(hlx)) * 0.22f;
                        cr += 0.12f * cheekDust; cg += 0.12f * cheekDust; cb += 0.13f * cheekDust;
                        float mStripe = (hly > 4.5f && hlz > 3.0f && Math.Abs(hlx) < 13.0f) ? SmoothStep(0.18f, 0.58f, (float)Math.Cos(hlx * 0.74f)) : 0f;
                        float cheekStripe = (hly < 2.5f && hly > -9.0f && Math.Abs(hlx) > 8.0f) ? SmoothStep(0.15f, 0.55f, (float)Math.Sin(hly * 0.85f)) : 0f;
                        float sAmt = Math.Max(mStripe, cheekStripe);
                        cr += (0.048f - cr) * sAmt;
                        cg += (0.050f - cg) * sAmt;
                        cb += (0.056f - cb) * sAmt;
                    }
                    else if (matId == 0)
                    {
                        // Silvery smoke undercoat sheen + signature silver-white throat/chest ruff + bold obsidian tiger stripes
                        float flankSheen = SmoothStep(5.0f, -6.0f, bly) * 0.42f;
                        cr += 0.10f * flankSheen; cg += 0.105f * flankSheen; cb += 0.11f * flankSheen;
                        float spine = SmoothStep(5.8f, 2.2f, Math.Abs(blx)) * SmoothStep(3.0f, 8.5f, bly);
                        float wave = (float)Math.Sin(blz * 0.46f + Math.Abs(blx) * 0.22f + (float)Math.Sin(bly * 0.28f) * 1.0f);
                        float ribs = SmoothStep(0.18f, 0.62f, wave) * SmoothStep(-9.5f, -0.5f, bly);
                        float stripe = Math.Max(spine, ribs * SmoothStep(14.0f, 6.5f, blz));
                        cr += (0.046f - cr) * stripe;
                        cg += (0.048f - cg) * stripe;
                        cb += (0.054f - cb) * stripe;
                        // Signature silver-grey throat/chest tuft right under the chin!
                        float ruff = SmoothStep(4.5f, 12.0f, blz) * SmoothStep(9.5f, 2.5f, Math.Abs(blx)) * SmoothStep(-6.5f, 1.5f, bly) * SmoothStep(7.5f, 2.5f, bly);
                        cr += (0.64f - cr) * ruff * 0.68f;
                        cg += (0.66f - cg) * ruff * 0.68f;
                        cb += (0.68f - cb) * ruff * 0.68f;
                    }
                    break;

                case CatSkin.Smoke:
                    // Cool silver-grey tabby + red collar & silver bell
                    cr = 0.54f; cg = 0.57f; cb = 0.62f;
                    rimR = 0.82f; rimG = 0.86f; rimB = 0.92f; rimStrength = 0.28f;
                    if (matId == 5)
                    {
                        Vec3 collarC = Vec3.Lerp(sc.Chest, sc.Neck, 0.55f) + sc.BodyF * 1.5f;
                        Vec3 bellC = collarC + sc.BodyF * 11.5f - sc.BodyU * 2.5f;
                        if (SdSphere(p, bellC, 3.4f) < 0.25f) { cr = 0.95f; cg = 0.95f; cb = 0.92f; } // bell!
                        else { cr = 0.84f; cg = 0.18f; cb = 0.20f; } // red collar
                    }
                    else if (matId == 4)
                    {
                        if ((float)Math.Sin((p - sc.T0).Length() * 0.72f) > 0.25f) { cr = 0.35f; cg = 0.38f; cb = 0.44f; }
                    }
                    else if (matId == 1 && hly > 6.5f && hlz > 4f && Math.Abs(hlx) < 11f)
                    {
                        if ((float)Math.Cos(hlx * 0.72f) > 0.48f) { cr = 0.34f; cg = 0.37f; cb = 0.43f; }
                    }
                    else if (matId == 0 && bly > 1f)
                    {
                        if ((float)Math.Sin(blz * 0.44f) > 0.28f) { cr = 0.36f; cg = 0.39f; cb = 0.45f; }
                    }
                    break;

                default: // CatSkin.Black (Midnight iconic sculpted black cat!)
                    cr = 0.045f; cg = 0.048f; cb = 0.058f;
                    rimR = 0.36f; rimG = 0.37f; rimB = 0.42f;
                    rimStrength = 0.42f;
                    diffBoost = 0.16f;
                    break;
            }

            // Cute soft pink inner ear on front face of ears for light/striped coats
            if (matId == 2 && sc.Skin != CatSkin.Black && sc.Skin != CatSkin.Siamese && sc.Skin != CatSkin.DarkTabby)
            {
                float frontEar = Vec3.Dot(n, sc.HeadF);
                if (frontEar > 0.55f)
                {
                    float eBlend = SmoothStep(0.55f, 0.88f, frontEar) * 0.65f;
                    cr += (0.96f - cr) * eBlend;
                    cg += (0.72f - cg) * eBlend;
                    cb += (0.75f - cb) * eBlend;
                }
            }

            // 3D Lighting: upper-left-front key light + soft sky/ground hemisphere + crisp Fresnel rim + quick 2-tap AO
            Vec3 keyDir = new Vec3(-0.42f, 0.72f, 0.55f).Normalized();
            float ndl = Clamp(Vec3.Dot(n, keyDir), 0f, 1f);
            float hemi = 0.5f + 0.5f * n.Y;
            float ndv = Clamp(Vec3.Dot(n, viewDir), 0f, 1f);
            float fresnel = (float)Math.Pow(1f - ndv, 2.6);

            // Fast 1-tap crease AO (preserves sculpted neck/leg depth at half the cost)
            float ao1 = Clamp(MapSdfOnly(ref sc, p + n * 4.2f) / 4.2f, 0.28f, 1f);
            float ao = 0.48f + 0.52f * ao1;

            float shade = (0.72f + ndl * diffBoost + hemi * 0.14f) * ao;
            r = cr * shade + rimR * fresnel * rimStrength;
            g = cg * shade + rimG * fresnel * rimStrength;
            b = cb * shade + rimB * fresnel * rimStrength;

            // =================================================================
            // True 3D Surface-Projected Face (Eyes, Nose, Mouth, Loading Spinner)
            // =================================================================
            if (matId == 1 && hlz > 4.0f)
            {
                // Spherical angles on front of skull
                float hLen = (float)Math.Sqrt(hlx * hlx + hly * hly + hlz * hlz) + 1e-5f;
                float az = (float)Math.Atan2(hlx, hlz);
                float el = (float)Math.Asin(Clamp(hly / hLen, -1f, 1f));

                // 1. Eyes (adorable big round luminous eyes for every cat!)
                float side = (az >= 0f) ? 1f : -1f;
                float daz = az - side * 0.43f;
                float del = el - 0.04f;
                float ex = daz * 21.0f;
                float ey = del * 18.5f;
                float eyeR = 5.4f;
                float distToEye = (float)Math.Sqrt(ex * ex + ey * ey);

                if (distToEye < eyeR + 2.2f)
                {
                    Pose3D pose = sc.Pose;
                    // Eye colors per coat
                    float erR, erG, erB; // ring / iris
                    float puR, puG, puB; // pupil
                    bool hollow = (sc.Skin == CatSkin.Black);

                    if (sc.Skin == CatSkin.Black) { erR = 0.92f; erG = 0.72f; erB = 0.24f; puR = 0.04f; puG = 0.04f; puB = 0.05f; }
                    else if (sc.Skin == CatSkin.Tuxedo) { erR = 0.42f; erG = 0.84f; erB = 0.34f; puR = 0.05f; puG = 0.06f; puB = 0.07f; }
                    else if (sc.Skin == CatSkin.Siamese) { erR = 0.52f; erG = 0.79f; erB = 0.98f; puR = 0.04f; puG = 0.06f; puB = 0.12f; }
                    else if (sc.Skin == CatSkin.Calico) { erR = 0.40f; erG = 0.76f; erB = 0.58f; puR = 0.06f; puG = 0.06f; puB = 0.06f; }
                    else if (sc.Skin == CatSkin.Smoke) { erR = 0.95f; erG = 0.78f; erB = 0.24f; puR = 0.06f; puG = 0.06f; puB = 0.07f; }
                    else if (sc.Skin == CatSkin.DarkTabby) { erR = 0.84f; erG = 0.87f; erB = 0.46f; puR = 0.05f; puG = 0.05f; puB = 0.06f; }
                    else { erR = 0.99f; erG = 0.95f; erB = 0.85f; puR = 0.10f; puG = 0.05f; puB = 0.02f; } // Orange

                    float lidR = hollow ? erR : 0.18f;
                    float lidG = hollow ? erG : 0.11f;
                    float lidB = hollow ? erB : 0.08f;

                    if (pose.EyeDizzy > 0.4f)
                    {
                        // Rotating 3D golden dizzy spiral!
                        float ang = (float)Math.Atan2(ey, ex) + pose.EyePhase * 7.5f * side;
                        float spiral = (float)Math.Sin(distToEye * 1.85f - ang);
                        float m = SmoothStep(eyeR + 0.4f, eyeR - 0.6f, distToEye) * SmoothStep(0.15f, 0.55f, spiral);
                        r += (0.95f - r) * m;
                        g += (0.76f - g) * m;
                        b += (0.24f - b) * m;
                    }
                    else if (pose.EyeHappy > 0.45f)
                    {
                        // Joyful curved smiling arc ^ ^
                        float arcY = (float)Math.Cos(Clamp(ex / (eyeR * 0.95f), -1f, 1f) * 1.45f) * 2.4f - 0.6f;
                        float dArc = Math.Abs(ey - arcY);
                        float m = SmoothStep(1.45f, 0.55f, dArc) * SmoothStep(eyeR, eyeR - 1.2f, Math.Abs(ex));
                        r += (lidR - r) * m;
                        g += (lidG - g) * m;
                        b += (lidB - b) * m;
                    }
                    else if (pose.EyeOpen < 0.20f)
                    {
                        // Sleeping curved downward U eyelid
                        float arcY = -(float)Math.Cos(Clamp(ex / (eyeR * 0.9f), -1f, 1f) * 1.4f) * 1.8f + 0.4f;
                        float dArc = Math.Abs(ey - arcY);
                        float m = SmoothStep(1.35f, 0.5f, dArc) * SmoothStep(eyeR * 0.95f, eyeR * 0.72f, Math.Abs(ex));
                        r += (lidR - r) * m;
                        g += (lidG - g) * m;
                        b += (lidB - b) * m;
                    }
                    else
                    {
                        float openScale = Clamp(pose.EyeOpen, 0.22f, 1f);
                        float eyScaled = ey / openScale;
                        float dEye = (float)Math.Sqrt(ex * ex + eyScaled * eyScaled);
                        float inside = SmoothStep(eyeR + 0.45f, eyeR - 0.45f, dEye);
                        if (inside > 0.01f)
                        {
                            float px = ex - pose.EyeLookX * 2.55f;
                            float py = eyScaled + pose.EyeLookY * 2.15f;
                            float dP = (float)Math.Sqrt(px * px + py * py);
                            if (hollow)
                            {
                                // Signature Black Cat glowing amber iris with clear dark tracking pupil & crisp gleam
                                float ring = SmoothStep(eyeR - 2.45f, eyeR - 1.50f, dEye);
                                float pupilTrack = SmoothStep(2.55f, 1.85f, dP);
                                float irisMask = Clamp(ring + (1f - pupilTrack) * 0.38f, 0f, 1f);
                                float hr = puR + (erR - puR) * irisMask;
                                float hg = puG + (erG - puG) * irisMask;
                                float hb = puB + (erB - puB) * irisMask;
                                float gleam = SmoothStep(1.30f, 0.35f, (float)Math.Sqrt((px + 1.0f) * (px + 1.0f) + (py - 1.15f) * (py - 1.15f)));
                                hr += (1.0f - hr) * gleam * 0.55f;
                                hg += (0.92f - hg) * gleam * 0.55f;
                                hb += (0.55f - hb) * gleam * 0.55f;
                                r += (hr - r) * inside;
                                g += (hg - g) * inside;
                                b += (hb - b) * inside;
                            }
                            else
                            {
                                // Glossy sculpted eye with sclera/iris + expressive tracking pupil + white catchlight!
                                float pupilMask = SmoothStep(eyeR * 0.60f + 0.38f, eyeR * 0.60f - 0.38f, dP);
                                float hr = erR + (puR - erR) * pupilMask;
                                float hg = erG + (puG - erG) * pupilMask;
                                float hb = erB + (puB - erB) * pupilMask;
                                // Bright specular catchlight
                                float spec = SmoothStep(1.55f, 0.55f, (float)Math.Sqrt((px + 1.6f) * (px + 1.6f) + (py - 1.6f) * (py - 1.6f)));
                                hr += (1.0f - hr) * spec;
                                hg += (1.0f - hg) * spec;
                                hb += (1.0f - hb) * spec;
                                r += (hr - r) * inside;
                                g += (hg - g) * inside;
                                b += (hb - b) * inside;
                            }
                        }
                    }
                }

                // 2. Cute Nose & Open Mouth (Meow / Yawn)
                float noseX = az * 21.0f;
                float noseY = (el + 0.24f) * 18.5f;
                if (sc.Pose.MouthOpen > 0.12f)
                {
                    float mw = 2.8f + sc.Pose.MouthOpen * 2.0f;
                    float mh = 1.8f + sc.Pose.MouthOpen * 4.4f;
                    float md = (float)Math.Sqrt((noseX / mw) * (noseX / mw) + ((noseY + 2.2f) / mh) * ((noseY + 2.2f) / mh));
                    float mm = SmoothStep(1.08f, 0.84f, md);
                    if (mm > 0.01f)
                    {
                        float tongue = SmoothStep(0.1f, -0.45f, (noseY + 2.2f) / mh);
                        float mr = 0.55f + 0.40f * tongue;
                        float mg = 0.12f + 0.38f * tongue;
                        float mb = 0.18f + 0.36f * tongue;
                        r += (mr - r) * mm;
                        g += (mg - g) * mm;
                        b += (mb - b) * mm;
                    }
                }
                else if (sc.Skin != CatSkin.Black)
                {
                    // Tiny cute pink/dark nose on non-black coats
                    float nd = (float)Math.Sqrt((noseX / 2.2f) * (noseX / 2.2f) + (noseY / 1.5f) * (noseY / 1.5f));
                    float nm = SmoothStep(1.1f, 0.72f, nd);
                    if (nm > 0.01f)
                    {
                    bool darkNose = (sc.Skin == CatSkin.Siamese || sc.Skin == CatSkin.DarkTabby);
                    float nr = darkNose ? 0.11f : 0.90f;
                    float ng = darkNose ? 0.09f : 0.50f;
                    float nb = darkNose ? 0.09f : 0.54f;
                        r += (nr - r) * nm;
                        g += (ng - g) * nm;
                        b += (nb - b) * nm;
                    }
                }

                // 3. 3D Forehead Loading Spinner (projected right onto skull surface!)
                if (sc.Pose.SpinnerAlpha > 0.05f && el > 0.15f)
                {
                    float sx = az * 21.0f;
                    float sy = (el - 0.54f) * 19.0f;
                    float sr = (float)Math.Sqrt(sx * sx + sy * sy);
                    if (sr > 2.0f && sr < 9.5f)
                    {
                        float sAng = (float)Math.Atan2(sy, sx) + sc.Pose.SpinnerPhase;
                        // 8 rounded spokes
                        float sector = ((sAng / (float)(Math.PI * 2.0)) % 1f + 1f) % 1f;
                        float idx = sector * 8f;
                        float frac = idx - (float)Math.Floor(idx);
                        float dAng = Math.Abs(frac - 0.5f) * sr * 0.78f;
                        float dRad = Math.Abs(sr - 5.4f);
                        float dotD = (float)Math.Sqrt(dAng * dAng + dRad * dRad);
                        float m = SmoothStep(1.55f, 0.75f, dotD) * sc.Pose.SpinnerAlpha;
                        if (m > 0.01f)
                        {
                            float bright = 0.28f + 0.72f * (1f - sector);
                            r += (bright - r) * m;
                            g += (bright - g) * m;
                            b += (bright - b) * m;
                        }
                    }
                }
            }

            r = Clamp(r, 0f, 1f);
            g = Clamp(g, 0f, 1f);
            b = Clamp(b, 0f, 1f);
        }

        // =====================================================================
        // Public Render Entries:
        // - RenderToBuffer: zero-LockBits direct write into persistent DIBSection (~1.0-1.6ms/frame!)
        // - RenderToBitmap: convenience wrapper for preview/tray/benchmark bitmaps
        // =====================================================================
        public static unsafe void RenderToBitmap(
            Bitmap targetBmp,
            Graphics g,
            float cx, float cy,
            float scale,
            CatSkin skin,
            Pose3D pose,
            float baseYawDeg,
            bool showBones)
        {
            SdfScene sc = BuildScene(skin, pose, baseYawDeg);
            float s = scale * 0.95f;
            float groundCy = cy + 32f * scale;
            BitmapData bd = targetBmp.LockBits(new Rectangle(0, 0, targetBmp.Width, targetBmp.Height), ImageLockMode.ReadWrite, PixelFormat.Format32bppPArgb);
            try
            {
                RaymarchToBuffer(bd.Scan0, targetBmp.Width, targetBmp.Height, bd.Stride, sc, cx, groundCy, s);
            }
            finally
            {
                targetBmp.UnlockBits(bd);
            }
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            DrawFxAndBones(g, ref sc, cx, groundCy, s, showBones);
        }

        public static bool HasActiveFx(Pose3D pose, bool showBones)
        {
            return showBones
                || pose.FxImpactL > 0.05f
                || pose.FxImpactR > 0.05f
                || pose.FxHearts > 0.05f
                || pose.FxPurr > 0.05f
                || pose.FxStars > 0.05f
                || pose.FxZzz > 0.05f
                || pose.FxMeow > 0.05f;
        }

        public static unsafe void RenderToBuffer(
            IntPtr scan0Ptr,
            int w, int h, int stride,
            Graphics g,
            float cx, float cy,
            float scale,
            CatSkin skin,
            Pose3D pose,
            float baseYawDeg,
            bool showBones)
        {
            SdfScene sc = BuildScene(skin, pose, baseYawDeg);
            float s = scale * 0.95f;
            float groundCy = cy + 32f * scale;
            RaymarchToBuffer(scan0Ptr, w, h, stride, sc, cx, groundCy, s);
            if (HasActiveFx(pose, showBones))
            {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.PixelOffsetMode = PixelOffsetMode.HighQuality;
                DrawFxAndBones(g, ref sc, cx, groundCy, s, showBones);
                g.Flush();
            }
        }

        private static unsafe void RaymarchToBuffer(
            IntPtr scan0Ptr,
            int w, int h, int stride,
            SdfScene sc,
            float cx, float groundCy, float s)
        {
            float invS = 1f / s;
            Pose3D pose = sc.Pose;

            Vec3 rayDir = new Vec3(0f, -SinElev, -CosElev);
            Vec3 viewDir = new Vec3(0f, SinElev, CosElev);

            float bcSx = cx + sc.BoundCenter.X * s;
            float bcSy = groundCy - (sc.BoundCenter.Y * CosElev - sc.BoundCenter.Z * SinElev) * s;
            float padR = (sc.BoundRadius + 8f) * s;
            int minX = Math.Max(0, (int)Math.Floor(bcSx - padR));
            int maxX = Math.Min(w - 1, (int)Math.Ceiling(bcSx + padR));
            int minY = Math.Max(0, (int)Math.Floor(bcSy - padR));
            int maxY = Math.Min(h - 1, (int)Math.Ceiling(bcSy + padR + 22f * s));

            float outlineWorld = 5.35f;
            float aaWorld = Math.Max(0.65f, 0.92f * invS);
            float outlineLimit = outlineWorld + aaWorld + 1.8f;

            float shCx = (sc.Pelvis.X + sc.Chest.X) * 0.5f + 3.5f;
            float shCz = (sc.Pelvis.Z + sc.Chest.Z) * 0.5f - 2.0f;
            float shScale = Math.Max(0.35f, pose.ShadowScale);
            float shAlpha = Clamp(pose.ShadowAlpha, 0f, 1f);
            float invShRx = 1f / (27f * shScale);
            float invShRz = 1f / (23f * shScale);

            byte* scan0 = (byte*)scan0Ptr.ToPointer();
            long* pClear = (long*)scan0;
            int longs = (stride * h) / 8;
            for (int i = 0; i < longs; i++) pClear[i] = 0;

            // 4x4 Tile-based raymarching: test tile center first; if far in empty air (minDist > outline + tileRadius),
            // skip all 16 pixels in the tile instantly! (Eliminates ~68% of empty-space raymarch work!)
            const int Tile = 4;
            float tileHalfDiagWorld = 3.0f * invS;
            float tileSkipThreshold = outlineLimit + tileHalfDiagWorld + 1.5f;
            int tileRows = (maxY - minY + Tile) / Tile;

            Parallel.For(0, tileRows, CpuParallelOpts, tr =>
            {
                int ty0 = minY + tr * Tile;
                int ty1 = Math.Min(maxY, ty0 + Tile - 1);
                float midPy = (ty0 + ty1) * 0.5f;
                float midSyW = (groundCy - midPy) * invS;
                float midRoY = midSyW * CosElev + viewDir.Y * 95f;
                float midRoZ = -midSyW * SinElev + viewDir.Z * 95f;

                for (int tx0 = minX; tx0 <= maxX; tx0 += Tile)
                {
                    int tx1 = Math.Min(maxX, tx0 + Tile - 1);
                    float midPx = (tx0 + tx1) * 0.5f;
                    float midRoX = (midPx - cx) * invS;

                    // Coarse tile probe: check if cat+outline could possibly intersect this 4x4 tile
                    bool catPossible = false;
                    float ocX = sc.BoundCenter.X - midRoX;
                    float ocY = sc.BoundCenter.Y - midRoY;
                    float ocZ = sc.BoundCenter.Z - midRoZ;
                    float proj = ocX * rayDir.X + ocY * rayDir.Y + ocZ * rayDir.Z;
                    float perp2 = (ocX * ocX + ocY * ocY + ocZ * ocZ) - proj * proj;
                    float br = sc.BoundRadius + outlineWorld + tileHalfDiagWorld + 2f;
                    float tileEntryT = 0f;
                    float tileMaxT = 0f;

                    if (perp2 <= br * br)
                    {
                        float halfChord = (float)Math.Sqrt(Math.Max(0f, br * br - perp2));
                        tileEntryT = Math.Max(0f, proj - halfChord);
                        tileMaxT = proj + halfChord;

                        float ct = tileEntryT;
                        float cMin = 1e6f;
                        for (int cs = 0; cs < 14; cs++)
                        {
                            Vec3 cpos = new Vec3(midRoX, midRoY + rayDir.Y * ct, midRoZ + rayDir.Z * ct);
                            float cd = MapSdfOnly(ref sc, cpos);
                            if (cd < cMin) cMin = cd;
                            if (cd < tileSkipThreshold) { catPossible = true; break; }
                            ct += cd;
                            if (ct > tileMaxT) break;
                        }
                        if (cMin < tileSkipThreshold) catPossible = true;
                    }

                    // Check if ground shadow could possibly touch this 4x4 tile
                    bool shadowPossible = false;
                    if (shAlpha > 0.02f)
                    {
                        float tg = midRoY / SinElev;
                        float gz = midRoZ + rayDir.Z * tg;
                        float dxS = (midRoX - shCx) * invShRx;
                        float dzS = (gz - shCz) * invShRz;
                        if (dxS * dxS + dzS * dzS < 2.35f) shadowPossible = true;
                    }

                    if (!catPossible && !shadowPossible) continue;

                    for (int py = ty0; py <= ty1; py++)
                    {
                        byte* row = scan0 + py * stride;
                        float syW = (groundCy - py) * invS;
                        float roY = syW * CosElev + viewDir.Y * 95f;
                        float roZ = -syW * SinElev + viewDir.Z * 95f;
                        float tg = roY / SinElev;
                        float gz = roZ + rayDir.Z * tg;
                        float dzS = (gz - shCz) * invShRz;
                        float dzS2 = dzS * dzS;

                        for (int px = tx0; px <= tx1; px++)
                        {
                            float roX = (px - cx) * invS;
                            bool hit = false;
                            float minDist = 1e6f;
                            Vec3 hitPos = default(Vec3);
                            int hitMat = 0;

                            if (catPossible)
                            {
                                float t = tileEntryT;
                                for (int step = 0; step < 20; step++)
                                {
                                    Vec3 pos = new Vec3(roX, roY + rayDir.Y * t, roZ + rayDir.Z * t);
                                    int m;
                                    float d = MapSdf(ref sc, pos, out m);
                                    if (d < minDist) minDist = d;
                                    if (d < 0.28f)
                                    {
                                        hit = true;
                                        hitPos = pos;
                                        hitMat = m;
                                        break;
                                    }
                                    t += d * 0.95f;
                                    if (t > tileMaxT) break;
                                }
                            }

                            float shadowA = 0f;
                            if (shadowPossible && !hit)
                            {
                                float dxS = (roX - shCx) * invShRx;
                                float d2 = dxS * dxS + dzS2;
                                if (d2 < 1.85f)
                                {
                                    shadowA = (float)Math.Exp(-d2 * 2.15f) * 0.24f * shAlpha;
                                }
                            }

                            float outR = 0f, outG = 0f, outB = 0f, outA = shadowA;

                            if (hit)
                            {
                                Vec3 n = CalcNormal(ref sc, hitPos);
                                float fr, fg, fb;
                                ShadeSurface(ref sc, hitPos, n, viewDir, hitMat, out fr, out fg, out fb);
                                outR = fr; outG = fg; outB = fb; outA = 1f;
                            }
                            else if (minDist < outlineLimit)
                            {
                                float borderAlpha = SmoothStep(outlineWorld + aaWorld, outlineWorld - aaWorld, minDist);
                                float haloAlpha = SmoothStep(outlineLimit, outlineWorld, minDist) * 0.14f;
                                float bgShadowA = Math.Max(shadowA, haloAlpha);
                                float totalA = borderAlpha + bgShadowA * (1f - borderAlpha);
                                if (totalA > 1e-4f)
                                {
                                    outR = (0.975f * borderAlpha) / totalA;
                                    outG = (0.975f * borderAlpha) / totalA;
                                    outB = (0.965f * borderAlpha) / totalA;
                                    outA = totalA;
                                }
                            }

                            if (outA > 0.004f)
                            {
                                int idx = px * 4;
                                byte aByte = (byte)Clamp(outA * 255f + 0.5f, 0f, 255f);
                                row[idx + 0] = (byte)Clamp(outB * outA * 255f + 0.5f, 0f, aByte);
                                row[idx + 1] = (byte)Clamp(outG * outA * 255f + 0.5f, 0f, aByte);
                                row[idx + 2] = (byte)Clamp(outR * outA * 255f + 0.5f, 0f, aByte);
                                row[idx + 3] = aByte;
                            }
                        }
                    }
                }
            });

        }

        private static PointF Proj(Vec3 w, float cx, float cy, float s)
        {
            return new PointF(cx + w.X * s, cy - (w.Y * CosElev - w.Z * SinElev) * s);
        }

        public static void DrawFxAndBones(Graphics g, ref SdfScene sc, float cx, float cy, float s, bool showBones)
        {
            Pose3D pose = sc.Pose;
            PointF headP = Proj(sc.Head, cx, cy, s);

            // 1. Paw impact comic rays
            if (pose.FxImpactL > 0.05f) DrawImpactBurst(g, Proj(sc.FtL, cx, cy, s), pose.FxImpactL, s);
            if (pose.FxImpactR > 0.05f) DrawImpactBurst(g, Proj(sc.FtR, cx, cy, s), pose.FxImpactR, s);

            // 2. Floating golden hearts & purr vibration arcs
            if (pose.FxHearts > 0.05f)
            {
                for (int i = 0; i < 3; i++)
                {
                    float phase = (pose.FxPhase * 1.1f + i * 0.33f) % 1f;
                    float xOff = ((i - 1) * 24f + (float)Math.Sin(pose.FxPhase * 3.5f + i * 2f) * 6f) * s;
                    float yOff = (-24f - phase * 24f) * s;
                    int alpha = (int)(255 * pose.FxHearts * (float)Math.Sin(phase * (float)Math.PI));
                    if (alpha > 8) DrawMiniHeart(g, headP.X + xOff, headP.Y + yOff, (4.8f + i * 0.6f) * s, Color.FromArgb(alpha, 234, 183, 60));
                }
            }
            if (pose.FxPurr > 0.05f)
            {
                int pa = (int)(175 * pose.FxPurr);
                using (Pen pp = new Pen(Color.FromArgb(pa, 130, 130, 136), Math.Max(1.4f, 1.8f * s)) { StartCap = LineCap.Round, EndCap = LineCap.Round })
                {
                    float vib = (float)Math.Sin(pose.FxPhase * 28f) * 1.8f * s;
                    g.DrawArc(pp, headP.X - 36f * s + vib, headP.Y + 4f * s, 12f * s, 22f * s, 135f, 90f);
                    g.DrawArc(pp, headP.X + 24f * s - vib, headP.Y + 4f * s, 12f * s, 22f * s, -45f, 90f);
                }
            }

            // 3. Orbiting 3D dizzy stars
            if (pose.FxStars > 0.05f)
            {
                for (int i = 0; i < 3; i++)
                {
                    float ang = pose.FxPhase * 4.5f + i * (float)(Math.PI * 2.0 / 3.0);
                    float sx = headP.X + (float)Math.Cos(ang) * 26f * s;
                    float sy = headP.Y - 26f * s + (float)Math.Sin(ang) * 8f * s;
                    float sz = (5.2f + 1.4f * (float)Math.Sin(ang)) * s;
                    DrawFourPointStar(g, sx, sy, sz, Color.FromArgb((int)(255 * pose.FxStars), 234, 183, 60));
                }
            }

            // 3b. Tired sweat drop & cute panting breath puffs
            if (pose.FxSweat > 0.05f)
            {
                float dropPhase = (pose.FxPhase * 0.95f) % 1f;
                float dropAlpha = pose.FxSweat * (float)Math.Sin(dropPhase * (float)Math.PI);
                if (dropAlpha > 0.06f)
                {
                    float dx = headP.X + 18.5f * s;
                    float dy = headP.Y - 12f * s + dropPhase * 13f * s;
                    float dr = 4.2f * s;
                    int a = (int)(235 * dropAlpha);
                    using (GraphicsPath gp = new GraphicsPath())
                    using (SolidBrush br = new SolidBrush(Color.FromArgb(a, 118, 198, 250)))
                    using (Pen outline = new Pen(Color.FromArgb(a, 54, 134, 206), Math.Max(1.0f, 1.2f * s)))
                    {
                        gp.AddBezier(dx, dy - dr * 1.35f, dx - dr * 1.1f, dy + dr * 0.25f, dx - dr * 0.85f, dy + dr * 1.15f, dx, dy + dr * 1.15f);
                        gp.AddBezier(dx, dy + dr * 1.15f, dx + dr * 0.85f, dy + dr * 1.15f, dx + dr * 1.1f, dy + dr * 0.25f, dx, dy - dr * 1.35f);
                        gp.CloseFigure();
                        g.FillPath(br, gp);
                        g.DrawPath(outline, gp);
                    }
                    using (SolidBrush hi = new SolidBrush(Color.FromArgb((int)(210 * dropAlpha), 245, 252, 255)))
                    {
                        g.FillEllipse(hi, dx - dr * 0.35f, dy + dr * 0.05f, dr * 0.42f, dr * 0.55f);
                    }
                }
                // Soft white panting "huff" puffs
                for (int i = 0; i < 2; i++)
                {
                    float puffPhase = (pose.FxPhase * 1.35f + i * 0.5f) % 1f;
                    float puffAlpha = pose.FxSweat * (float)Math.Sin(puffPhase * (float)Math.PI) * 0.72f;
                    if (puffAlpha > 0.05f)
                    {
                        float px = headP.X - (14f + puffPhase * 14f) * s;
                        float py = headP.Y + (4f - puffPhase * 9f) * s;
                        float pr = (2.4f + puffPhase * 2.8f) * s;
                        using (SolidBrush pbr = new SolidBrush(Color.FromArgb((int)(255 * puffAlpha), 248, 250, 255)))
                        {
                            g.FillEllipse(pbr, px - pr, py - pr, pr * 2f, pr * 2f);
                        }
                    }
                }
            }

            // 4. Floating Zzz
            if (pose.FxZzz > 0.05f)
            {
                for (int i = 0; i < 3; i++)
                {
                    float phase = (pose.FxPhase * 0.42f + i * 0.33f) % 1f;
                    float zx = headP.X + (14f + phase * 18f) * s;
                    float zy = headP.Y - (10f + phase * 32f) * s;
                    int alpha = (int)(225 * pose.FxZzz * (float)Math.Sin(phase * (float)Math.PI));
                    if (alpha > 10)
                    {
                        using (Font f = new Font("Segoe UI", Math.Max(7f, (8.5f + phase * 4.5f) * s), FontStyle.Bold))
                        using (SolidBrush br = new SolidBrush(Color.FromArgb(alpha, 95, 102, 118)))
                        {
                            g.DrawString("Z", f, br, zx, zy);
                        }
                    }
                }
            }

            // 5. Bouncy comic MEOW! speech bubble (plenty of horizontal room so "MEOW!" never clips!)
            if (pose.FxMeow > 0.05f)
            {
                float pop = 0.88f + 0.16f * pose.FxMeow;
                float bw = 78f * s * pop;
                float bh = 25f * s * pop;
                float bx = headP.X - bw * 0.5f;
                float by = headP.Y - 46f * s - bh * 0.5f;
                int a = (int)(255 * Clamp(pose.FxMeow * 1.4f, 0f, 1f));
                using (GraphicsPath gp = RoundedRect(bx, by, bw, bh, bh * 0.48f))
                using (SolidBrush bg = new SolidBrush(Color.FromArgb(a, 255, 255, 255)))
                using (Pen border = new Pen(Color.FromArgb(a, 18, 18, 22), Math.Max(1.6f, 2.2f * s)))
                {
                    g.FillPath(bg, gp);
                    g.DrawPath(border, gp);
                }
                float dr1 = 3.0f * s * pop;
                float dr2 = 1.9f * s * pop;
                using (SolidBrush bg = new SolidBrush(Color.FromArgb(a, 255, 255, 255)))
                using (Pen border = new Pen(Color.FromArgb(a, 18, 18, 22), Math.Max(1.3f, 1.7f * s)))
                {
                    g.FillEllipse(bg, headP.X - 4f * s - dr1, by + bh + 2.5f * s, dr1 * 2f, dr1 * 2f);
                    g.DrawEllipse(border, headP.X - 4f * s - dr1, by + bh + 2.5f * s, dr1 * 2f, dr1 * 2f);
                    g.FillEllipse(bg, headP.X - 1f * s - dr2, by + bh + 8.5f * s, dr2 * 2f, dr2 * 2f);
                    g.DrawEllipse(border, headP.X - 1f * s - dr2, by + bh + 8.5f * s, dr2 * 2f, dr2 * 2f);
                }
                using (Font f = new Font("Segoe UI", Math.Max(7.2f, 9.4f * s * pop), FontStyle.Bold))
                using (SolidBrush tb = new SolidBrush(Color.FromArgb(a, 18, 18, 22)))
                using (StringFormat sf = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center, FormatFlags = StringFormatFlags.NoClip })
                {
                    g.DrawString("MEOW!", f, tb, new RectangleF(bx - 2f, by, bw + 4f, bh + 1f), sf);
                }
            }

            // 6. Optional "Show Bones" 3D rig skeleton
            if (showBones)
            {
                PointF[] joints = new PointF[]
                {
                    Proj(sc.Pelvis, cx, cy, s), Proj(sc.Mid, cx, cy, s), Proj(sc.Chest, cx, cy, s),
                    Proj(sc.Neck, cx, cy, s), headP,
                    Proj(sc.EarL1, cx, cy, s), Proj(sc.EarR1, cx, cy, s),
                    Proj(sc.ShL, cx, cy, s), Proj(sc.ElL, cx, cy, s), Proj(sc.FtL, cx, cy, s),
                    Proj(sc.ShR, cx, cy, s), Proj(sc.ElR, cx, cy, s), Proj(sc.FtR, cx, cy, s),
                    Proj(sc.HipL, cx, cy, s), Proj(sc.KnL, cx, cy, s), Proj(sc.BkL, cx, cy, s),
                    Proj(sc.HipR, cx, cy, s), Proj(sc.KnR, cx, cy, s), Proj(sc.BkR, cx, cy, s),
                    Proj(sc.T0, cx, cy, s), Proj(sc.T1, cx, cy, s), Proj(sc.T2, cx, cy, s),
                    Proj(sc.T3, cx, cy, s), Proj(sc.T4, cx, cy, s), Proj(sc.T5, cx, cy, s), Proj(sc.T6, cx, cy, s)
                };
                int[,] edges = new int[,]
                {
                    {0,1},{1,2},{2,3},{3,4},{4,5},{4,6},
                    {2,7},{7,8},{8,9},{2,10},{10,11},{11,12},
                    {0,13},{13,14},{14,15},{0,16},{16,17},{17,18},
                    {0,19},{19,20},{20,21},{21,22},{22,23},{23,24},{24,25}
                };
                using (Pen bp = new Pen(Color.FromArgb(220, 72, 224, 255), Math.Max(1.4f, 1.8f * s)))
                using (SolidBrush jb = new SolidBrush(Color.FromArgb(245, 255, 210, 64)))
                {
                    for (int i = 0; i < edges.GetLength(0); i++)
                    {
                        g.DrawLine(bp, joints[edges[i, 0]], joints[edges[i, 1]]);
                    }
                    float jr = Math.Max(2.2f, 2.7f * s);
                    for (int i = 0; i < joints.Length; i++)
                    {
                        g.FillEllipse(jb, joints[i].X - jr, joints[i].Y - jr, jr * 2f, jr * 2f);
                    }
                }
            }
        }

        private static void DrawImpactBurst(Graphics g, PointF pt, float intensity, float s)
        {
            using (Pen p = new Pen(Color.FromArgb((int)(215 * intensity), 28, 28, 34), Math.Max(1.4f, 1.8f * s)) { StartCap = LineCap.Round, EndCap = LineCap.Round })
            {
                float[] angles = new float[] { 2.35f, 2.85f, 3.35f };
                for (int i = 0; i < angles.Length; i++)
                {
                    float ang = angles[i];
                    float r0 = (7.5f + (1f - intensity) * 2.5f) * s;
                    float r1 = (13.5f + intensity * 3.5f) * s;
                    g.DrawLine(p,
                        pt.X + (float)Math.Cos(ang) * r0, pt.Y + (float)Math.Sin(ang) * r0,
                        pt.X + (float)Math.Cos(ang) * r1, pt.Y + (float)Math.Sin(ang) * r1);
                }
            }
        }

        private static void DrawMiniHeart(Graphics g, float x, float y, float r, Color col)
        {
            using (GraphicsPath gp = new GraphicsPath())
            using (SolidBrush br = new SolidBrush(col))
            {
                gp.AddBezier(x, y + r * 0.65f, x - r * 1.15f, y - r * 0.1f, x - r * 0.65f, y - r * 1.15f, x, y - r * 0.35f);
                gp.AddBezier(x, y - r * 0.35f, x + r * 0.65f, y - r * 1.15f, x + r * 1.15f, y - r * 0.1f, x, y + r * 0.65f);
                g.FillPath(br, gp);
            }
        }

        private static void DrawFourPointStar(Graphics g, float x, float y, float r, Color col)
        {
            float ri = r * 0.36f;
            PointF[] pts = new PointF[8];
            for (int i = 0; i < 8; i++)
            {
                float ang = i * (float)(Math.PI / 4.0);
                float rad = (i % 2 == 0) ? r : ri;
                pts[i] = new PointF(x + (float)Math.Cos(ang) * rad, y + (float)Math.Sin(ang) * rad);
            }
            using (SolidBrush br = new SolidBrush(col)) g.FillPolygon(br, pts);
        }

        private static GraphicsPath RoundedRect(float x, float y, float w, float h, float r)
        {
            GraphicsPath gp = new GraphicsPath();
            float d = Math.Min(r * 2f, Math.Min(w, h));
            gp.AddArc(x, y, d, d, 180, 90);
            gp.AddArc(x + w - d, y, d, d, 270, 90);
            gp.AddArc(x + w - d, y + h - d, d, d, 0, 90);
            gp.AddArc(x, y + h - d, d, d, 90, 90);
            gp.CloseFigure();
            return gp;
        }
    }
}
