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
            public CatAccessory Accessory;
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

        public static SdfScene BuildScene(CatSkin skin, Pose3D pose, float baseYawDeg, CatAccessory accessory = CatAccessory.None)
        {
            SdfScene sc = new SdfScene();
            sc.Skin = skin;
            sc.Accessory = accessory;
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

            // 6-segment smooth curved tail (balanced plush cat proportions)
            float segLen = (isSlender ? 40f : 38f) / 6f;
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
                (sc.Pelvis.Y + sc.Head.Y) * 0.5f + 2f,
                (sc.Pelvis.Z + sc.Head.Z) * 0.5f);
            float topAccPad = (accessory == CatAccessory.Tangerine || accessory == CatAccessory.Crown || accessory == CatAccessory.Headphones) ? 10f : 0f;
            sc.BoundRadius = 76f + Clamp(pose.LiquidMelt, 0f, 1f) * 16f + topAccPad;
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

            // 1. Torso: pelvis -> mid -> chest -> neck blended organically (+ 3D liquid mochi puddle when squeezed!)
            float dPelvis = SdRoundCone(p, sc.Pelvis, sc.Mid, 12.6f * ts, 13.0f * ts);
            float dChest = SdRoundCone(p, sc.Mid, sc.Chest, 13.0f * ts, 12.8f * ts);
            float dNeck = SdRoundCone(p, sc.Chest, sc.Neck, 10.8f * ts, 9.2f * ts);
            float dBody = Smin(Smin(dPelvis, dChest, 5.5f), dNeck, 4.5f);
            float liq = Clamp(sc.Pose.LiquidMelt, 0f, 1f);
            if (liq > 0.01f)
            {
                float pcX = (sc.Pelvis.X + sc.Chest.X) * 0.5f;
                float pcY = 4.6f + (1f - liq) * 3.4f;
                float pcZ = (sc.Pelvis.Z + sc.Chest.Z) * 0.5f;
                float dpX = p.X - pcX;
                float dpYRaw = p.Y - pcY;
                float dpY = (dpYRaw < 0f) ? (dpYRaw * 1.55f) : dpYRaw;
                float dpZ = p.Z - pcZ;
                float dPuddle = SdEllipsoidLocal(dpX, dpY, dpZ,
                    (14.5f + liq * 20.0f) * ts,
                    (9.8f - liq * 3.8f) * ts,
                    (16.5f + liq * 15.5f) * ts);
                dBody = Smin(dBody, dPuddle, 5.5f + liq * 7.5f);
            }

            // 2. Sculpted 3D Head (adorable soft-round Q-version + soft mochi HeadSquash when petted!)
            Vec3 hp = p - sc.Head;
            float hlx = Vec3.Dot(hp, sc.HeadR);
            float hly = Vec3.Dot(hp, sc.HeadU);
            float hlz = Vec3.Dot(hp, sc.HeadF);
            float hsq = Clamp(sc.Pose.HeadSquash, 0f, 1f);
            float cheek = SmoothStep(4f, -10f, hly) * (isSlender ? 2.0f : (isChonky ? 3.1f : 2.5f));
            float hRx = ((isSlender ? 20.4f : (isChonky ? 22.4f : 21.8f)) + cheek) * (1f + hsq * 0.08f);
            float hRy = (isSlender ? 17.2f : (isChonky ? 18.1f : 17.8f)) * (1f - hsq * 0.14f);
            float dHead = SdEllipsoidLocal(hlx, hly + hsq * 2.2f, hlz, hRx, hRy, 19.0f * (1f + hsq * 0.04f));

            // Sculpted soft 3D feline muzzle puffs & tiny rounded chin
            float dMuzzle = SdEllipsoidLocal(Math.Abs(hlx) - 3.4f, hly + hsq * 2.0f + 4.6f, hlz - 16.4f, 4.3f, 3.3f, 4.1f);
            float dChin = SdEllipsoidLocal(hlx, hly + hsq * 2.0f + 8.4f, hlz - 14.5f, 4.5f, 2.8f, 3.6f);
            dHead = Smin(dHead, Math.Min(dMuzzle, dChin), 2.3f);

            // 3. Sculpted 3D Ears smoothly melted into skull crown
            float earR0 = isSlender ? 8.0f : (isChonky ? 8.4f : 8.2f);
            float earR1 = isSlender ? 1.9f : (isChonky ? 2.2f : 2.0f);
            float dEarL = SdRoundCone(p, sc.EarL0, sc.EarL1, earR0, earR1);
            float dEarR = SdRoundCone(p, sc.EarR0, sc.EarR1, earR0, earR1);
            float dEars = Math.Min(dEarL, dEarR);
            float dHeadWithEars = Smin(dHead, dEars, 3.0f);

            float d = Smin(dBody, dHeadWithEars, 4.8f + liq * 3.4f);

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
            d = Smin(d, dLegs, 3.2f + liq * 5.0f);

            // 5. 6-Segment Smooth Tapered Tail
            float dTail = SdRoundCone(p, sc.T0, sc.T1, 4.6f * tl, 4.2f * tl);
            dTail = Math.Min(dTail, SdRoundCone(p, sc.T1, sc.T2, 4.2f * tl, 3.8f * tl));
            dTail = Math.Min(dTail, SdRoundCone(p, sc.T2, sc.T3, 3.8f * tl, 3.4f * tl));
            dTail = Math.Min(dTail, SdRoundCone(p, sc.T3, sc.T4, 3.4f * tl, 3.0f * tl));
            dTail = Math.Min(dTail, SdRoundCone(p, sc.T4, sc.T5, 3.0f * tl, 2.7f * tl));
            dTail = Math.Min(dTail, SdRoundCone(p, sc.T5, sc.T6, 2.7f * tl, 2.5f * tl));
            d = Smin(d, dTail, 3.0f + liq * 3.5f);

            // 6. Optional 3D SDF Accessories (attached directly to live 3D skeleton!)
            float dAcc = 1e5f;
            int accMat = 0;
            if (sc.Accessory != CatAccessory.None)
            {
                Vec3 collarC = sc.Neck * 0.48f + sc.Chest * 0.52f;
                Vec3 np = p - collarC;
                float nlx = Vec3.Dot(np, sc.BodyR);
                float nly = Vec3.Dot(np, sc.BodyU);
                float nlz = Vec3.Dot(np, sc.BodyF);
                float cy = nly * 0.96f - nlz * 0.28f;
                float cz = nly * 0.28f + nlz * 0.96f;

                if (sc.Accessory == CatAccessory.BellCollar)
                {
                    float ringR = (float)Math.Sqrt(nlx * nlx + cz * cz) - 11.8f * ts;
                    float dCollar = (float)Math.Sqrt(ringR * ringR + cy * cy) - 2.55f;
                    Vec3 bellC = collarC + sc.BodyF * (13.6f * ts) - sc.BodyU * 4.2f;
                    float dBell = SdSphere(p, bellC, 4.1f);
                    if (dBell < dCollar) { dAcc = dBell; accMat = 6; }
                    else { dAcc = dCollar; accMat = 5; }
                }
                else if (sc.Accessory == CatAccessory.Scarf)
                {
                    float ang = (float)Math.Atan2(cz, nlx);
                    float rib = (float)Math.Sin(ang * 14.0f) * 0.24f;
                    float ringR = (float)Math.Sqrt(nlx * nlx + cz * cz) - 12.6f * ts;
                    float dWrap = (float)Math.Sqrt(ringR * ringR + cy * cy) - (3.85f + rib);
                    Vec3 st0 = collarC + sc.BodyF * (12.0f * ts) + sc.BodyR * (4.2f * ts) - sc.BodyU * 1.5f;
                    Vec3 st1 = collarC + sc.BodyF * (14.4f * ts) + sc.BodyR * (7.8f * ts) - sc.BodyU * 14.0f;
                    float dTailS = SdRoundCone(p, st0, st1, 3.6f, 2.9f);
                    dAcc = Smin(dWrap, dTailS, 1.5f);
                    accMat = 7;
                }
                else if (sc.Accessory == CatAccessory.Sunglasses)
                {
                    float sy = hly + hsq * 1.6f;
                    float dLensL = SdEllipsoidLocal(hlx - 7.8f, sy - 0.8f, hlz - 19.3f, 6.9f, 5.5f, 2.7f);
                    float dLensR = SdEllipsoidLocal(hlx + 7.8f, sy - 0.8f, hlz - 19.3f, 6.9f, 5.5f, 2.7f);
                    Vec3 hlV = new Vec3(hlx, sy, hlz);
                    float dBridge = SdRoundCone(hlV, new Vec3(-2.6f, 2.3f, 20.5f), new Vec3(2.6f, 2.3f, 20.5f), 1.05f, 1.05f);
                    float dArmL = SdRoundCone(hlV, new Vec3(13.8f, 2.2f, 17.6f), new Vec3(18.8f, 3.2f, 4.0f), 0.95f, 0.85f);
                    float dArmR = SdRoundCone(hlV, new Vec3(-13.8f, 2.2f, 17.6f), new Vec3(-18.8f, 3.2f, 4.0f), 0.95f, 0.85f);
                    dAcc = Math.Min(Math.Min(dLensL, dLensR), Math.Min(dBridge, Math.Min(dArmL, dArmR)));
                    accMat = 8;
                }
                else if (sc.Accessory == CatAccessory.PinkBow)
                {
                    float ringR = (float)Math.Sqrt(nlx * nlx + cz * cz) - 11.8f * ts;
                    float dRib = (float)Math.Sqrt(ringR * ringR + cy * cy) - 2.10f;
                    Vec3 bowC = collarC + sc.BodyF * (13.8f * ts) - sc.BodyU * 2.5f;
                    float dLobeL = SdRoundCone(p, bowC, bowC + sc.BodyR * 8.4f + sc.BodyU * 1.4f - sc.BodyF * 1.0f, 2.0f, 4.4f);
                    float dLobeR = SdRoundCone(p, bowC, bowC - sc.BodyR * 8.4f + sc.BodyU * 1.4f - sc.BodyF * 1.0f, 2.0f, 4.4f);
                    float dKnot = SdSphere(p, bowC + sc.BodyF * 1.1f, 3.0f);
                    dAcc = Math.Min(dRib, Math.Min(dKnot, Math.Min(dLobeL, dLobeR)));
                    accMat = 15;
                }
                else if (sc.Accessory == CatAccessory.Tangerine)
                {
                    float hyS = hly + hsq * 2.0f;
                    float dOrange = SdEllipsoidLocal(hlx, hyS - 19.2f, hlz - 1.2f, 7.6f, 5.9f, 7.6f);
                    Vec3 hlV = new Vec3(hlx, hyS, hlz);
                    float dStem = SdRoundCone(hlV, new Vec3(0f, 24.4f, 1.2f), new Vec3(0.4f, 27.6f, 1.4f), 1.05f, 0.85f);
                    float lpx = hlx - 3.6f;
                    float lpy = hyS - 26.8f;
                    float rx = lpx * 0.887f + lpy * 0.462f;
                    float ry = -lpx * 0.462f + lpy * 0.887f;
                    float dLeaf = SdEllipsoidLocal(rx, ry, hlz - 1.3f, 4.1f, 0.95f, 2.15f);
                    dAcc = dOrange; accMat = 9;
                    if (dStem < dAcc) { dAcc = dStem; accMat = 10; }
                    if (dLeaf < dAcc) { dAcc = dLeaf; accMat = 11; }
                }
                else if (sc.Accessory == CatAccessory.Crown)
                {
                    float hyS = hly + hsq * 2.0f;
                    float qx = hlx - 2.4f;
                    float qy = hyS - 18.2f;
                    float kz = hlz - 1.8f;
                    float kx = qx * 0.987f + qy * 0.159f;
                    float ky = -qx * 0.159f + qy * 0.987f;
                    Vec3 kv = new Vec3(kx, ky, kz);
                    float rXZ = (float)Math.Sqrt(kx * kx + kz * kz) - 8.2f;
                    float dBand = (float)Math.Sqrt(rXZ * rXZ + (ky * 0.78f) * (ky * 0.78f)) - 1.85f;
                    float dSp = Math.Min(SdRoundCone(kv, new Vec3(0f, 1.4f, 8.2f), new Vec3(0f, 7.6f, 9.4f), 2.35f, 0.85f), SdSphere(kv, new Vec3(0f, 7.6f, 9.4f), 1.15f));
                    dSp = Math.Min(dSp, Math.Min(SdRoundCone(kv, new Vec3(7.799f, 1.4f, 2.534f), new Vec3(8.940f, 7.6f, 2.905f), 2.35f, 0.85f), SdSphere(kv, new Vec3(8.940f, 7.6f, 2.905f), 1.15f)));
                    dSp = Math.Min(dSp, Math.Min(SdRoundCone(kv, new Vec3(4.820f, 1.4f, -6.634f), new Vec3(5.525f, 7.6f, -7.605f), 2.35f, 0.85f), SdSphere(kv, new Vec3(5.525f, 7.6f, -7.605f), 1.15f)));
                    dSp = Math.Min(dSp, Math.Min(SdRoundCone(kv, new Vec3(-4.820f, 1.4f, -6.634f), new Vec3(-5.525f, 7.6f, -7.605f), 2.35f, 0.85f), SdSphere(kv, new Vec3(-5.525f, 7.6f, -7.605f), 1.15f)));
                    dSp = Math.Min(dSp, Math.Min(SdRoundCone(kv, new Vec3(-7.799f, 1.4f, 2.534f), new Vec3(-8.940f, 7.6f, 2.905f), 2.35f, 0.85f), SdSphere(kv, new Vec3(-8.940f, 7.6f, 2.905f), 1.15f)));
                    float dGold = Math.Min(dBand, dSp);
                    float dGem = SdSphere(kv, new Vec3(0f, 0.9f, 10.1f), 1.85f);
                    if (dGem < dGold) { dAcc = dGem; accMat = 13; }
                    else { dAcc = dGold; accMat = 12; }
                }
                else if (sc.Accessory == CatAccessory.Headphones)
                {
                    float hyS = hly + hsq * 2.0f;
                    float bx = hlx / 22.8f;
                    float by = (hyS - 1.0f) / 20.6f;
                    float br = (float)Math.Sqrt(bx * bx + by * by);
                    float dr = (br - 1.0f) * 21.0f;
                    float dz = (hlz + 0.5f) * 0.72f;
                    float dArc = (float)Math.Sqrt(dr * dr + dz * dz) - 2.35f;
                    dArc = Math.Max(dArc, 0.2f - hyS);
                    float absX = Math.Abs(hlx);
                    float ecy = hyS + 0.2f;
                    float ecz = hlz + 0.5f;
                    float dCup = SdEllipsoidLocal(absX - 21.8f, ecy, ecz, 4.6f, 7.6f, 7.6f);
                    float rCup = (float)Math.Sqrt(ecy * ecy + ecz * ecz) - 4.7f;
                    float dRing = (float)Math.Sqrt(rCup * rCup + (absX - 25.3f) * (absX - 25.3f)) - 1.15f;
                    float dHp = Math.Min(dArc, dCup);
                    if (dRing < dHp) { dAcc = dRing; accMat = 9; }
                    else { dAcc = dHp; accMat = 14; }
                }
            }

            // Cute 3D pink tongue sticking out when licking treat stick (LickTreat)
            float tOut = Clamp(sc.Pose.TongueOut, 0f, 1f);
            if (tOut > 0.05f)
            {
                float tX = hlx;
                float tY = (hly + hsq * 2.0f) + 6.9f + tOut * 1.8f;
                float tZ = hlz - (17.2f + tOut * 2.8f);
                float trY = tY * 0.92f + tZ * 0.39f;
                float trZ = -tY * 0.39f + tZ * 0.92f;
                float dTongue = SdEllipsoidLocal(tX, trY, trZ, 2.3f + tOut * 0.8f, 1.15f, 2.0f + tOut * 2.2f);
                if (dTongue < dAcc) { dAcc = dTongue; accMat = 16; }
            }

            // True 3D SDF roasted mini dried fish held in mouth seam (Ctrl+C courier)
            float mFish = Clamp(sc.Pose.MouthFish, 0f, 1f);
            if (mFish > 0.04f)
            {
                float fs = 0.25f + 0.75f * mFish;
                float fx0 = hlx;
                float fy0 = (hly + hsq * 2.0f) + 7.3f;
                float fz = hlz - 20.2f;
                float fx = fx0 * 0.9903f + fy0 * 0.1392f;
                float fy = -fx0 * 0.1392f + fy0 * 0.9903f;
                float dFishBody = SdEllipsoidLocal(fx - 0.8f * fs, fy, fz, 7.4f * fs, 2.85f * fs, 2.45f * fs);
                float dFishDorsal = SdEllipsoidLocal(fx - 0.4f * fs, fy - 2.45f * fs, fz, 2.5f * fs, 1.25f * fs, 1.1f * fs);
                float dFish = Smin(dFishBody, dFishDorsal, 0.9f * fs);
                if (fx < -2.2f * fs)
                {
                    float tx = fx + 7.2f * fs;
                    float tyU = fy - 1.75f * fs;
                    float tyL = fy + 1.75f * fs;
                    float dTailU = SdEllipsoidLocal(tx * 0.8480f - tyU * 0.5299f, tx * 0.5299f + tyU * 0.8480f, fz, 3.6f * fs, 1.45f * fs, 1.15f * fs);
                    float dTailL = SdEllipsoidLocal(tx * 0.8480f + tyL * 0.5299f, -tx * 0.5299f + tyL * 0.8480f, fz, 3.6f * fs, 1.45f * fs, 1.15f * fs);
                    dFish = Smin(dFish, Math.Min(dTailU, dTailL), 1.0f * fs);
                }
                if (dFish < dAcc) { dAcc = dFish; accMat = 17; }
            }

            if (dAcc < d)
            {
                matId = accMat;
                return dAcc;
            }

            // Identify closest cat material region
            if (dEars < dHead - 0.5f && dEars <= d + 1.2f) matId = 2;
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

        private static Vec3 CalcNormal(ref SdfScene sc, Vec3 p)
        {
            const float e = 0.24f;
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

            float furGrain = (float)(Math.Sin(blx * 1.9f + Math.Sin(blz * 1.4f) * 1.2f) * Math.Cos(bly * 2.1f + blz * 0.8f)) * 0.018f;

            // Base coat color in 0..1 RGB
            float cr, cg, cb;
            float rimStrength = 0.24f;
            float rimR = 0.42f, rimG = 0.42f, rimB = 0.45f;
            float diffBoost = 0.26f;
            float specStr = 0f;

            if (matId >= 5)
            {
                furGrain = 0f;
                if (matId == 5)
                {
                    cr = 0.86f; cg = 0.14f; cb = 0.18f;
                    rimR = 1.0f; rimG = 0.48f; rimB = 0.50f; rimStrength = 0.26f; diffBoost = 0.30f; specStr = 0.12f;
                }
                else if (matId == 6)
                {
                    cr = 0.98f; cg = 0.79f; cb = 0.24f;
                    rimR = 1.0f; rimG = 0.97f; rimB = 0.74f; rimStrength = 0.48f; diffBoost = 0.34f; specStr = 0.55f;
                    Vec3 bellC = sc.Neck * 0.48f + sc.Chest * 0.52f + sc.BodyF * (13.6f * (sc.Skin == CatSkin.Siamese ? 0.89f : 1.12f)) - sc.BodyU * 4.2f;
                    float by = Vec3.Dot(p - bellC, sc.BodyU);
                    float bx = Math.Abs(Vec3.Dot(p - bellC, sc.BodyR));
                    if (by < -1.1f && by > -2.3f && bx < 2.2f) { cr = 0.22f; cg = 0.14f; cb = 0.04f; specStr = 0f; }
                }
                else if (matId == 7)
                {
                    float stripe = SmoothStep(0.52f, 0.86f, (float)Math.Sin((blz + blx) * 0.65f));
                    float knit = (float)Math.Sin((blx - bly) * 2.4f) * 0.025f;
                    cr = 0.28f + stripe * 0.60f + knit;
                    cg = 0.72f + stripe * 0.20f + knit;
                    cb = 0.64f + stripe * 0.24f + knit;
                    rimR = 0.86f; rimG = 0.98f; rimB = 0.95f; rimStrength = 0.24f; diffBoost = 0.28f;
                }
                else if (matId == 8)
                {
                    float sy = hly + Clamp(sc.Pose.HeadSquash, 0f, 1f) * 1.6f;
                    float lx = Math.Abs(hlx) - 7.8f;
                    float ly = sy - 0.8f;
                    bool inLens = (hlz > 19.2f) && ((lx * lx) / (6.0f * 6.0f) + (ly * ly) / (4.7f * 4.7f) < 1.0f);
                    if (inLens)
                    {
                        float sheen = SmoothStep(1.5f, 0.15f, Math.Abs(lx * 0.75f - ly * 0.65f + 1.2f));
                        float sheen2 = SmoothStep(1.2f, 0.2f, Math.Abs(lx * 0.75f - ly * 0.65f - 2.4f)) * 0.35f;
                        cr = 0.06f + (sheen + sheen2) * 0.48f;
                        cg = 0.075f + (sheen + sheen2) * 0.64f;
                        cb = 0.105f + (sheen + sheen2) * 0.82f;
                        rimR = 0.58f; rimG = 0.82f; rimB = 1.0f; rimStrength = 0.38f; diffBoost = 0.16f; specStr = 0.45f;
                    }
                    else
                    {
                        cr = 0.90f; cg = 0.68f; cb = 0.46f;
                        rimR = 1.0f; rimG = 0.90f; rimB = 0.72f; rimStrength = 0.44f; diffBoost = 0.34f; specStr = 0.50f;
                    }
                }
                else if (matId == 9)
                {
                    // Vibrant tangerine orange & headphone accent ring (#FF8C1A)
                    cr = 0.99f; cg = 0.549f; cb = 0.102f;
                    rimR = 1.0f; rimG = 0.84f; rimB = 0.52f; rimStrength = 0.34f; diffBoost = 0.30f; specStr = 0.24f;
                }
                else if (matId == 10)
                {
                    // Short brown tangerine stem (#5C3B1E)
                    cr = 0.361f; cg = 0.231f; cb = 0.118f;
                    rimR = 0.62f; rimG = 0.48f; rimB = 0.34f; rimStrength = 0.18f; diffBoost = 0.22f; specStr = 0.05f;
                }
                else if (matId == 11)
                {
                    // Tender green leaf (#47B856)
                    cr = 0.278f; cg = 0.722f; cb = 0.337f;
                    rimR = 0.74f; rimG = 0.96f; rimB = 0.70f; rimStrength = 0.28f; diffBoost = 0.28f; specStr = 0.16f;
                }
                else if (matId == 12)
                {
                    // Warm royal gold crown (#F6C84C)
                    cr = 0.965f; cg = 0.784f; cb = 0.298f;
                    rimR = 1.0f; rimG = 0.95f; rimB = 0.72f; rimStrength = 0.48f; diffBoost = 0.34f; specStr = 0.60f;
                }
                else if (matId == 13)
                {
                    // Mini ruby gem (#E83B55)
                    cr = 0.910f; cg = 0.231f; cb = 0.333f;
                    rimR = 1.0f; rimG = 0.68f; rimB = 0.74f; rimStrength = 0.42f; diffBoost = 0.30f; specStr = 0.72f;
                }
                else if (matId == 14)
                {
                    // Matte charcoal headphones (#2B2E35)
                    cr = 0.169f; cg = 0.180f; cb = 0.208f;
                    rimR = 0.56f; rimG = 0.60f; rimB = 0.68f; rimStrength = 0.34f; diffBoost = 0.24f; specStr = 0.22f;
                }
                else if (matId == 16)
                {
                    // Cute plump pink tongue (#FF8DA8) with wet soft highlight
                    float centerSoft = SmoothStep(2.4f, 0.2f, Math.Abs(hlx)) * 0.08f;
                    cr = 1.0f; cg = 0.553f + centerSoft; cb = 0.659f + centerSoft;
                    rimR = 1.0f; rimG = 0.84f; rimB = 0.88f; rimStrength = 0.32f; diffBoost = 0.32f; specStr = 0.42f;
                }
                else if (matId == 17)
                {
                    float mFishS = Clamp(sc.Pose.MouthFish, 0f, 1f);
                    float fsS = 0.25f + 0.75f * mFishS;
                    float hsqS = Clamp(sc.Pose.HeadSquash, 0f, 1f);
                    float fx0S = hlx;
                    float fy0S = (hly + hsqS * 2.0f) + 7.3f;
                    float fzS = hlz - 20.2f;
                    float fxS = fx0S * 0.9903f + fy0S * 0.1392f;
                    float fyS = -fx0S * 0.1392f + fy0S * 0.9903f;
                    float bellyT = SmoothStep(1.8f * fsS, -1.9f * fsS, fyS);
                    cr = 0.95f + (0.99f - 0.95f) * bellyT;
                    cg = 0.66f + (0.93f - 0.66f) * bellyT;
                    cb = 0.22f + (0.80f - 0.22f) * bellyT;
                    float tailT = SmoothStep(-3.8f * fsS, -6.6f * fsS, fxS);
                    float dorsalT = SmoothStep(1.4f * fsS, 2.5f * fsS, fyS);
                    float honeyT = Clamp(tailT + dorsalT * 0.65f, 0f, 1f);
                    cr += (0.86f - cr) * honeyT;
                    cg += (0.50f - cg) * honeyT;
                    cb += (0.16f - cb) * honeyT;
                    float edx = fxS - 5.1f * fsS;
                    float edy = fyS - 0.55f * fsS;
                    float eyeD = (float)Math.Sqrt(edx * edx + edy * edy);
                    if (Math.Abs(fzS) > 0.6f * fsS)
                    {
                        float eyeM = SmoothStep(1.0f * fsS, 0.58f * fsS, eyeD);
                        cr += (0.16f - cr) * eyeM;
                        cg += (0.09f - cg) * eyeM;
                        cb += (0.05f - cb) * eyeM;
                    }
                    rimR = 1.0f; rimG = 0.94f; rimB = 0.76f; rimStrength = 0.34f; diffBoost = 0.30f; specStr = 0.26f;
                }
                else
                {
                    // Sakura pink bow (matId == 15)
                    cr = 0.96f; cg = 0.56f; cb = 0.70f;
                    rimR = 1.0f; rimG = 0.86f; rimB = 0.91f; rimStrength = 0.30f; diffBoost = 0.28f; specStr = 0.16f;
                }
            }
            else if (sc.Skin == CatSkin.Siamese)
            {
                cr = 0.945f + furGrain; cg = 0.895f + furGrain; cb = 0.805f + furGrain;
                rimR = 1.0f; rimG = 0.97f; rimB = 0.90f; rimStrength = 0.22f; diffBoost = 0.25f;
                if (matId == 2)
                {
                    cr = 0.22f + furGrain * 0.5f; cg = 0.155f + furGrain * 0.5f; cb = 0.125f + furGrain * 0.5f;
                    rimR = 0.60f; rimG = 0.48f; rimB = 0.39f; rimStrength = 0.28f;
                    float frontFace = Clamp(Vec3.Dot(n, sc.HeadF), 0f, 1f);
                    Vec3 eBase = (hlx >= 0f) ? sc.EarL0 : sc.EarR0;
                    Vec3 eTip = (hlx >= 0f) ? sc.EarL1 : sc.EarR1;
                    Vec3 eAxis = eTip - eBase;
                    float eh = Clamp(Vec3.Dot(p - eBase, eAxis) / Math.Max(Vec3.Dot(eAxis, eAxis), 1e-4f), 0f, 1f);
                    float innerEar = SmoothStep(0.42f, 0.82f, frontFace) * SmoothStep(0.06f, 0.26f, eh) * SmoothStep(0.86f, 0.48f, eh);
                    cr += (0.56f - cr) * innerEar * 0.82f;
                    cg += (0.40f - cg) * innerEar * 0.82f;
                    cb += (0.34f - cb) * innerEar * 0.82f;
                }
                else if (matId == 3)
                {
                    float dPawMin = Math.Min(Math.Min((p - sc.FtL).Length(), (p - sc.FtR).Length()), Math.Min((p - sc.BkL).Length(), (p - sc.BkR).Length()));
                    float sock = SmoothStep(10.5f, 4.2f, dPawMin);
                    cr += (0.21f - cr) * sock; cg += (0.15f - cg) * sock; cb += (0.12f - cb) * sock;
                    rimR += (0.56f - rimR) * sock; rimG += (0.45f - rimG) * sock; rimB += (0.37f - rimB) * sock;
                    rimStrength += (0.28f - rimStrength) * sock;
                }
                else if (matId == 4)
                {
                    float td = (p - sc.T0).Length();
                    float tipGrad = SmoothStep(4.0f, 20.0f, td);
                    cr = 0.42f + (0.19f - 0.42f) * tipGrad + furGrain * 0.4f;
                    cg = 0.33f + (0.135f - 0.33f) * tipGrad + furGrain * 0.4f;
                    cb = 0.27f + (0.11f - 0.27f) * tipGrad + furGrain * 0.4f;
                    rimR = 0.56f; rimG = 0.45f; rimB = 0.37f; rimStrength = 0.28f;
                }
                else if (matId == 1)
                {
                    float rFace = (float)Math.Sqrt((hlx * 0.96f) * (hlx * 0.96f) + (hly + 0.8f) * (hly + 0.8f));
                    float outerMask = SmoothStep(4.5f, 13.5f, hlz) * SmoothStep(17.5f, 9.2f, rFace);
                    float coreMask = SmoothStep(7.2f, 15.2f, hlz) * SmoothStep(13.8f, 5.8f, rFace);
                    cr += (0.46f - cr) * outerMask * 0.55f; cg += (0.35f - cg) * outerMask * 0.55f; cb += (0.28f - cb) * outerMask * 0.55f;
                    cr += (0.195f - cr) * coreMask; cg += (0.14f - cg) * coreMask; cb += (0.11f - cb) * coreMask;
                    float bx = Math.Abs(hlx) - 10.2f;
                    float by = hly + 3.8f;
                    float blush = SmoothStep(11.0f, 17.0f, hlz) * SmoothStep(5.5f, 1.5f, (float)Math.Sqrt(bx * bx + by * by));
                    cr += (0.86f - cr) * blush * 0.16f; cg += (0.56f - cg) * blush * 0.16f; cb += (0.52f - cb) * blush * 0.16f;
                }
                else if (matId == 0)
                {
                    float saddle = SmoothStep(-2.5f, 6.8f, bly) * SmoothStep(15.0f, 4.2f, Math.Abs(blx)) * SmoothStep(15.5f, -1.5f, blz);
                    cr += (0.47f - cr) * saddle * 0.70f; cg += (0.38f - cg) * saddle * 0.70f; cb += (0.31f - cb) * saddle * 0.70f;
                    float chestCream = SmoothStep(5.0f, 12.5f, blz) * SmoothStep(10.0f, 2.0f, Math.Abs(blx)) * SmoothStep(-5.0f, 2.5f, bly);
                    cr += (0.98f - cr) * chestCream * 0.42f; cg += (0.945f - cg) * chestCream * 0.42f; cb += (0.88f - cb) * chestCream * 0.42f;
                }
            }
            else
            {
                cr = 0.215f + furGrain * 0.9f; cg = 0.222f + furGrain * 0.9f; cb = 0.236f + furGrain * 0.9f;
                rimR = 0.68f; rimG = 0.71f; rimB = 0.76f; rimStrength = 0.36f; diffBoost = 0.26f;
                if (matId == 3)
                {
                    float dPawMin = Math.Min(Math.Min((p - sc.FtL).Length(), (p - sc.FtR).Length()), Math.Min((p - sc.BkL).Length(), (p - sc.BkR).Length()));
                    float sock = SmoothStep(10.0f, 4.2f, dPawMin);
                    cr += (0.058f - cr) * sock; cg += (0.062f - cg) * sock; cb += (0.070f - cb) * sock;
                }
                else if (matId == 2)
                {
                    cr = 0.095f; cg = 0.100f; cb = 0.110f;
                    float frontFace = Clamp(Vec3.Dot(n, sc.HeadF), 0f, 1f);
                    Vec3 eBase = (hlx >= 0f) ? sc.EarL0 : sc.EarR0;
                    Vec3 eTip = (hlx >= 0f) ? sc.EarL1 : sc.EarR1;
                    Vec3 eAxis = eTip - eBase;
                    float eh = Clamp(Vec3.Dot(p - eBase, eAxis) / Math.Max(Vec3.Dot(eAxis, eAxis), 1e-4f), 0f, 1f);
                    float innerEar = SmoothStep(0.42f, 0.82f, frontFace) * SmoothStep(0.06f, 0.26f, eh) * SmoothStep(0.84f, 0.45f, eh);
                    cr += (0.36f - cr) * innerEar * 0.82f; cg += (0.34f - cg) * innerEar * 0.82f; cb += (0.36f - cb) * innerEar * 0.82f;
                }
                else if (matId == 4)
                {
                    float td = (p - sc.T0).Length();
                    float ring = SmoothStep(-0.08f, 0.35f, (float)Math.Sin(td * 0.76f));
                    float tip = SmoothStep(28.0f, 38.0f, td);
                    float darkT = Math.Max(ring, tip);
                    cr += (0.055f - cr) * darkT; cg += (0.058f - cg) * darkT; cb += (0.066f - cb) * darkT;
                }
                else if (matId == 1)
                {
                    float cheekDust = SmoothStep(2.0f, -8.5f, hly) * SmoothStep(6.0f, 15.5f, Math.Abs(hlx)) * 0.28f;
                    float mx = hlx * 0.8f, my = hly + 5.2f;
                    float muzzleSilver = SmoothStep(11.0f, 17.5f, hlz) * SmoothStep(7.5f, 2.2f, (float)Math.Sqrt(mx * mx + my * my));
                    cr += 0.14f * cheekDust; cg += 0.145f * cheekDust; cb += 0.158f * cheekDust;
                    cr += (0.36f - cr) * muzzleSilver * 0.42f; cg += (0.37f - cg) * muzzleSilver * 0.42f; cb += (0.395f - cb) * muzzleSilver * 0.42f;
                    float mStripe = (hly > 4.2f && hlz > 3.5f && Math.Abs(hlx) < 13.0f) ? SmoothStep(0.22f, 0.62f, (float)Math.Cos(hlx * 0.76f)) * SmoothStep(15.5f, 8.0f, hly) : 0f;
                    float cheekStripe = (hly < 2.2f && hly > -8.5f && Math.Abs(hlx) > 8.2f) ? SmoothStep(0.20f, 0.58f, (float)Math.Sin(hly * 0.88f)) : 0f;
                    float sAmt = Math.Max(mStripe, cheekStripe);
                    cr += (0.055f - cr) * sAmt; cg += (0.058f - cg) * sAmt; cb += (0.066f - cb) * sAmt;
                }
                else if (matId == 0)
                {
                    float flankSheen = SmoothStep(5.0f, -6.5f, bly) * 0.46f;
                    cr += 0.115f * flankSheen; cg += 0.122f * flankSheen; cb += 0.132f * flankSheen;
                    float spine = SmoothStep(5.8f, 2.0f, Math.Abs(blx)) * SmoothStep(3.0f, 8.5f, bly);
                    float wave = (float)Math.Sin(blz * 0.46f + Math.Abs(blx) * 0.22f + (float)Math.Sin(bly * 0.28f) * 1.0f);
                    float ribs = SmoothStep(0.18f, 0.62f, wave) * SmoothStep(-9.5f, -0.5f, bly);
                    float stripe = Math.Max(spine, ribs * SmoothStep(14.0f, 6.5f, blz));
                    cr += (0.052f - cr) * stripe; cg += (0.056f - cg) * stripe; cb += (0.064f - cb) * stripe;
                    float ruff = SmoothStep(4.2f, 12.2f, blz) * SmoothStep(10.0f, 2.2f, Math.Abs(blx)) * SmoothStep(-6.8f, 1.5f, bly) * SmoothStep(7.8f, 2.2f, bly);
                    cr += (0.72f - cr) * ruff * 0.74f; cg += (0.74f - cg) * ruff * 0.74f; cb += (0.77f - cb) * ruff * 0.74f;
                }
            }

            // Studio 3-point soft velvet lighting
            Vec3 keyDir = new Vec3(-0.42f, 0.72f, 0.55f).Normalized();
            Vec3 fillDir = new Vec3(0.65f, 0.22f, 0.42f).Normalized();
            float ndlWrap = Clamp((Vec3.Dot(n, keyDir) + 0.28f) / 1.28f, 0f, 1f);
            float ndlFill = Clamp(Vec3.Dot(n, fillDir), 0f, 1f) * 0.16f;
            float hemi = 0.5f + 0.5f * n.Y;
            float ndv = Clamp(Vec3.Dot(n, viewDir), 0f, 1f);
            float fresnel = (float)Math.Pow(1f - ndv, 2.4);

            float ao1 = Clamp(MapSdfOnly(ref sc, p + n * 3.2f) / 3.2f, 0.28f, 1f);
            float ao = 0.48f + 0.52f * ao1;

            float shade = (0.68f + ndlWrap * (diffBoost + 0.06f) + ndlFill + hemi * 0.14f) * ao;
            r = cr * shade + rimR * fresnel * rimStrength;
            g = cg * shade + rimG * fresnel * rimStrength;
            b = cb * shade + rimB * fresnel * rimStrength;
            if (specStr > 0.01f)
            {
                Vec3 halfV = (keyDir + viewDir).Normalized();
                float spec = (float)Math.Pow(Clamp(Vec3.Dot(n, halfV), 0f, 1f), 28.0) * specStr;
                r += 1.0f * spec; g += 0.98f * spec; b += 0.94f * spec;
            }
            float nw = Clamp(sc.Pose.NightWarmth, 0f, 1f);
            if (nw > 0.001f)
            {
                Vec3 lampDir = new Vec3(0.75f, 0.35f, 0.55f).Normalized();
                float lampNdl = Clamp(Vec3.Dot(n, lampDir), 0f, 1f);
                float lampRim = (float)Math.Pow(1f - ndv, 2.2) * (0.28f + 0.72f * lampNdl);
                float tintW = nw * 0.24f;
                float rimW = lampRim * 0.34f * nw;
                r += (r * 1.03f - r) * tintW + 1.00f * rimW;
                g += (g * 0.96f - g) * tintW + 0.74f * rimW;
                b += (b * 0.86f - b) * tintW + 0.42f * rimW;
            }

            // =================================================================
            // True 3D Surface-Projected Face (Jewel Eyes, Nose, :3 Smile, Spinner)
            // =================================================================
            if (matId == 1 && hlz > 4.0f)
            {
                float hLen = (float)Math.Sqrt(hlx * hlx + hly * hly + hlz * hlz) + 1e-5f;
                float az = (float)Math.Atan2(hlx, hlz);
                float el = (float)Math.Asin(Clamp(hly / hLen, -1f, 1f));

                float side = (az >= 0f) ? 1f : -1f;
                float ex = (az - side * 0.43f) * 21.0f;
                float ey = (el - 0.045f) * 18.5f;
                float eyeR = 5.45f;
                float distToEye = (float)Math.Sqrt(ex * ex + ey * ey);

                if (distToEye < eyeR + 2.4f)
                {
                    Pose3D pose = sc.Pose;
                    bool isSiam = (sc.Skin == CatSkin.Siamese);
                    float itR = isSiam ? 0.18f : 0.48f, itG = isSiam ? 0.48f : 0.62f, itB = isSiam ? 0.84f : 0.16f;
                    float imR = isSiam ? 0.46f : 0.84f, imG = isSiam ? 0.78f : 0.89f, imB = isSiam ? 0.98f : 0.40f;
                    float igR = isSiam ? 0.76f : 0.95f, igG = isSiam ? 0.94f : 0.97f, igB = isSiam ? 1.00f : 0.64f;
                    float puR = isSiam ? 0.03f : 0.04f, puG = isSiam ? 0.05f : 0.045f, puB = isSiam ? 0.10f : 0.055f;
                    float lidR = isSiam ? 0.17f : 0.86f, lidG = isSiam ? 0.105f : 0.90f, lidB = isSiam ? 0.08f : 0.48f;

                    if (pose.EyeDizzy > 0.4f)
                    {
                        float ang = (float)Math.Atan2(ey, ex) + pose.EyePhase * 7.5f * side;
                        float spiral = (float)Math.Sin(distToEye * 1.85f - ang);
                        float m = SmoothStep(eyeR + 0.35f, eyeR - 0.55f, distToEye) * SmoothStep(0.15f, 0.55f, spiral);
                        r += (0.96f - r) * m; g += (0.78f - g) * m; b += (0.26f - b) * m;
                    }
                    else if (pose.EyeHappy > 0.45f)
                    {
                        float arcY = (float)Math.Cos(Clamp(ex / (eyeR * 0.95f), -1f, 1f) * 1.45f) * 2.4f - 0.6f;
                        float m = SmoothStep(1.38f, 0.48f, Math.Abs(ey - arcY)) * SmoothStep(eyeR, eyeR - 1.1f, Math.Abs(ex));
                        r += (lidR - r) * m; g += (lidG - g) * m; b += (lidB - b) * m;
                    }
                    else if (pose.EyeOpen < 0.20f)
                    {
                        float arcY = -(float)Math.Cos(Clamp(ex / (eyeR * 0.9f), -1f, 1f) * 1.4f) * 1.8f + 0.4f;
                        float m = SmoothStep(1.28f, 0.45f, Math.Abs(ey - arcY)) * SmoothStep(eyeR * 0.95f, eyeR * 0.72f, Math.Abs(ex));
                        r += (lidR - r) * m; g += (lidG - g) * m; b += (lidB - b) * m;
                    }
                    else
                    {
                        float openScale = Clamp(pose.EyeOpen, 0.22f, 1f);
                        float eyScaled = ey / openScale;
                        float dEye = (float)Math.Sqrt(ex * ex + eyScaled * eyScaled);

                        float rimMask = SmoothStep(eyeR + 0.95f, eyeR + 0.15f, dEye) * SmoothStep(eyeR - 0.65f, eyeR + 0.15f, dEye);
                        r += (0.06f - r) * rimMask * 0.65f; g += (0.05f - g) * rimMask * 0.65f; b += (0.055f - b) * rimMask * 0.65f;

                        float inside = SmoothStep(eyeR + 0.28f, eyeR - 0.28f, dEye);
                        if (inside > 0.01f)
                        {
                            float vertT = Clamp((eyScaled / eyeR) * 0.5f + 0.5f, 0f, 1f);
                            float topMix = SmoothStep(0.35f, 0.92f, vertT);
                            float irR = imR + (itR - imR) * topMix;
                            float irG = imG + (itG - imG) * topMix;
                            float irB = imB + (itB - imB) * topMix;
                            float lowerC = SmoothStep(-0.15f, -0.78f, eyScaled / eyeR) * SmoothStep(eyeR * 0.98f, eyeR * 0.48f, dEye);
                            irR += (igR - irR) * lowerC * 0.65f; irG += (igG - irG) * lowerC * 0.65f; irB += (igB - irB) * lowerC * 0.65f;
                            float limbal = SmoothStep(eyeR * 0.66f, eyeR * 0.98f, dEye) * 0.58f;
                            irR += (itR * 0.52f - irR) * limbal; irG += (itG * 0.52f - irG) * limbal; irB += (itB * 0.52f - irB) * limbal;

                            float px = ex - pose.EyeLookX * 2.55f;
                            float py = eyScaled + pose.EyeLookY * 2.15f;
                            float dP = (float)Math.Sqrt((px * 1.12f) * (px * 1.12f) + (py * 0.96f) * (py * 0.96f));
                            float pupilMask = SmoothStep(eyeR * 0.57f + 0.28f, eyeR * 0.57f - 0.28f, dP);
                            float hr = irR + (puR - irR) * pupilMask;
                            float hg = irG + (puG - irG) * pupilMask;
                            float hb = irB + (puB - irB) * pupilMask;

                            float spec1 = SmoothStep(1.42f, 0.42f, (float)Math.Sqrt((px + 1.55f) * (px + 1.55f) + (py - 1.55f) * (py - 1.55f)));
                            float spec2 = SmoothStep(0.72f, 0.20f, (float)Math.Sqrt((px - 1.25f) * (px - 1.25f) + (py + 1.35f) * (py + 1.35f))) * 0.65f;
                            float spAll = Clamp(spec1 + spec2, 0f, 1f);
                            hr += (1.0f - hr) * spAll; hg += (1.0f - hg) * spAll; hb += (1.0f - hb) * spAll;
                            r += (hr - r) * inside; g += (hg - g) * inside; b += (hb - b) * inside;
                        }
                    }
                }

                float noseX = az * 21.0f;
                float noseY = (el + 0.225f) * 18.5f;
                if (sc.Pose.MouthOpen > 0.12f)
                {
                    float mw = 2.8f + sc.Pose.MouthOpen * 2.0f;
                    float mh = 1.8f + sc.Pose.MouthOpen * 4.4f;
                    float md = (float)Math.Sqrt((noseX / mw) * (noseX / mw) + ((noseY + 2.2f) / mh) * ((noseY + 2.2f) / mh));
                    float mm = SmoothStep(1.06f, 0.84f, md);
                    if (mm > 0.01f)
                    {
                        float tongue = SmoothStep(0.1f, -0.45f, (noseY + 2.2f) / mh);
                        r += (0.55f + 0.40f * tongue - r) * mm;
                        g += (0.12f + 0.38f * tongue - g) * mm;
                        b += (0.18f + 0.36f * tongue - b) * mm;
                    }
                }
                if (sc.Pose.MouthOpen <= 0.12f || sc.Pose.MouthFish > 0.05f)
                {
                    float nx = Math.Abs(noseX) / (2.05f + Clamp(noseY * 0.32f, 0f, 1f) * 0.65f);
                    float ny = (noseY - 0.15f) / 1.35f;
                    float nm = SmoothStep(1.05f, 0.68f, (float)Math.Sqrt(nx * nx + ny * ny));
                    if (nm > 0.01f)
                    {
                        bool isSiam = (sc.Skin == CatSkin.Siamese);
                        float nr = isSiam ? 0.16f : 0.09f, ng = isSiam ? 0.11f : 0.085f, nb = isSiam ? 0.105f : 0.095f;
                        float glint = SmoothStep(0.75f, 0.15f, (float)Math.Sqrt((noseX + 0.35f) * (noseX + 0.35f) + (noseY - 0.55f) * (noseY - 0.55f))) * 0.45f;
                        nr += (0.45f - nr) * glint; ng += (0.38f - ng) * glint; nb += (0.38f - nb) * glint;
                        r += (nr - r) * nm; g += (ng - g) * nm; b += (nb - b) * nm;
                    }
                }
                if (sc.Pose.MouthOpen <= 0.12f)
                {
                    float mvx = Math.Abs(noseX) - 1.55f;
                    float mvy = noseY + 2.05f;
                    float mouthArc = Math.Abs((float)Math.Sqrt(mvx * mvx + mvy * mvy) - 1.65f);
                    float mouthMask = SmoothStep(0.46f, 0.14f, mouthArc) * SmoothStep(0.45f, -0.35f, mvy) * SmoothStep(3.4f, 2.6f, Math.Abs(noseX));
                    float philtrum = SmoothStep(0.36f, 0.12f, Math.Abs(noseX)) * SmoothStep(-0.7f, -1.2f, noseY) * SmoothStep(-2.4f, -1.7f, noseY);
                    float mAll = Math.Max(mouthMask, philtrum) * 0.52f;
                    if (mAll > 0.01f)
                    {
                        bool isSiam = (sc.Skin == CatSkin.Siamese);
                        r += ((isSiam ? 0.10f : 0.03f) - r) * mAll;
                        g += ((isSiam ? 0.07f : 0.03f) - g) * mAll;
                        b += ((isSiam ? 0.06f : 0.035f) - b) * mAll;
                    }
                }

                if (sc.Pose.SpinnerAlpha > 0.05f && el > 0.15f)
                {
                    float sx = az * 21.0f;
                    float sy = (el - 0.54f) * 19.0f;
                    float sr = (float)Math.Sqrt(sx * sx + sy * sy);
                    if (sr > 2.0f && sr < 9.5f)
                    {
                        float sAng = (float)Math.Atan2(sy, sx) + sc.Pose.SpinnerPhase;
                        float sector = ((sAng / (float)(Math.PI * 2.0)) % 1f + 1f) % 1f;
                        float idx = sector * 8f;
                        float frac = idx - (float)Math.Floor(idx);
                        float dAng = Math.Abs(frac - 0.5f) * sr * 0.78f;
                        float dRad = Math.Abs(sr - 5.4f);
                        float dotD = (float)Math.Sqrt(dAng * dAng + dRad * dRad);
                        float m = SmoothStep(1.50f, 0.72f, dotD) * sc.Pose.SpinnerAlpha;
                        if (m > 0.01f)
                        {
                            float bright = 0.28f + 0.72f * (1f - sector);
                            r += (bright - r) * m; g += (bright - g) * m; b += (bright - b) * m;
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
            bool showBones,
            CatAccessory accessory = CatAccessory.None)
        {
            SdfScene sc = BuildScene(skin, pose, baseYawDeg, accessory);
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
                || pose.FxMeow > 0.05f
                || pose.FxSweat > 0.05f
                || pose.FxButterfly > 0.05f
                || pose.FxAngry > 0.05f
                || pose.FxTurbo > 0.05f;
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
            bool showBones,
            CatAccessory accessory = CatAccessory.None)
        {
            SdfScene sc = BuildScene(skin, pose, baseYawDeg, accessory);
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
            float fishPad = (pose.MouthFish > 0.01f) ? (6f * s) : 0f;
            int minX = Math.Max(0, (int)Math.Floor(bcSx - padR - fishPad));
            int maxX = Math.Min(w - 1, (int)Math.Ceiling(bcSx + padR + fishPad));
            int minY = Math.Max(0, (int)Math.Floor(bcSy - padR));
            int maxY = Math.Min(h - 1, (int)Math.Ceiling(bcSy + padR + 22f * s));

            float outlineWorld = 3.65f;
            float aaWorld = Math.Max(0.55f, 1.05f * invS);
            float outlineLimit = outlineWorld + aaWorld + 1.6f;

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
                                for (int step = 0; step < 30; step++)
                                {
                                    Vec3 pos = new Vec3(roX, roY + rayDir.Y * t, roZ + rayDir.Z * t);
                                    int m;
                                    float d = MapSdf(ref sc, pos, out m);
                                    if (d < minDist) minDist = d;
                                    if (d < 0.14f)
                                    {
                                        hit = true;
                                        hitPos = pos;
                                        hitMat = m;
                                        break;
                                    }
                                    t += d * 0.88f;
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
                                // Adaptive edge anti-aliasing on grazing silhouette pixels so cat-to-outline seam is butter-smooth!
                                float ndvEdge = Clamp(Vec3.Dot(n, viewDir), 0f, 1f);
                                if (ndvEdge < 0.34f)
                                {
                                    float sumR = fr, sumG = fg, sumB = fb;
                                    for (int ss = 0; ss < 3; ss++)
                                    {
                                        float oxSub = (ss == 0) ? -0.35f : ((ss == 1) ? 0.35f : 0.12f);
                                        float oySub = (ss == 0) ? -0.15f : ((ss == 1) ? 0.15f : -0.35f);
                                        float sRoX = (px + oxSub - cx) * invS;
                                        float sSyW = (groundCy - (py + oySub)) * invS;
                                        float sRoY = sSyW * CosElev + viewDir.Y * 95f;
                                        float sRoZ = -sSyW * SinElev + viewDir.Z * 95f;
                                        float st = tileEntryT;
                                        bool sHit = false;
                                        Vec3 sPos = default(Vec3);
                                        int sMat = 0;
                                        for (int k = 0; k < 24; k++)
                                        {
                                            Vec3 p2 = new Vec3(sRoX, sRoY + rayDir.Y * st, sRoZ + rayDir.Z * st);
                                            int m2;
                                            float d2s = MapSdf(ref sc, p2, out m2);
                                            if (d2s < 0.14f) { sHit = true; sPos = p2; sMat = m2; break; }
                                            st += d2s * 0.88f;
                                            if (st > tileMaxT) break;
                                        }
                                        if (sHit)
                                        {
                                            float sr2, sg2, sb2;
                                            ShadeSurface(ref sc, sPos, CalcNormal(ref sc, sPos), viewDir, sMat, out sr2, out sg2, out sb2);
                                            sumR += sr2; sumG += sg2; sumB += sb2;
                                        }
                                        else
                                        {
                                            sumR += 0.985f; sumG += 0.985f; sumB += 0.980f;
                                        }
                                    }
                                    fr = sumR * 0.25f; fg = sumG * 0.25f; fb = sumB * 0.25f;
                                }
                                outR = fr; outG = fg; outB = fb; outA = 1f;
                            }
                            else if (minDist < outlineLimit)
                            {
                                float borderAlpha = SmoothStep(outlineWorld + aaWorld, outlineWorld - aaWorld, minDist);
                                float haloAlpha = SmoothStep(outlineLimit, outlineWorld, minDist) * 0.13f;
                                float bgShadowA = Math.Max(shadowA, haloAlpha);
                                float totalA = borderAlpha + bgShadowA * (1f - borderAlpha);
                                if (totalA > 1e-4f)
                                {
                                    outR = (0.985f * borderAlpha) / totalA;
                                    outG = (0.985f * borderAlpha) / totalA;
                                    outB = (0.980f * borderAlpha) / totalA;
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

        public static PointF GetMouthScreenOffset(CatSkin skin, Pose3D pose, float baseYawDeg, float scale)
        {
            SdfScene sc = BuildScene(skin, pose, baseYawDeg, CatAccessory.None);
            float s = scale * 0.95f;
            Vec3 muzzle = sc.Head + sc.HeadF * 21.0f - sc.HeadU * 4.8f;
            return new PointF(
                muzzle.X * s,
                32f * scale - (muzzle.Y * CosElev - muzzle.Z * SinElev) * s);
        }

        public static void DrawFxAndBones(Graphics g, ref SdfScene sc, float cx, float cy, float s, bool showBones)
        {
            Pose3D pose = sc.Pose;
            PointF headP = Proj(sc.Head, cx, cy, s);

            // 1. Paw impact comic rays, turbo speed ticks & angry anime vein mark
            if (pose.FxImpactL > 0.05f) DrawImpactBurst(g, Proj(sc.FtL, cx, cy, s), pose.FxImpactL, s);
            if (pose.FxImpactR > 0.05f) DrawImpactBurst(g, Proj(sc.FtR, cx, cy, s), pose.FxImpactR, s);
            if (pose.FxTurbo > 0.05f)
            {
                DrawTurboTicks(g, Proj(sc.FtL, cx, cy, s), -1f, pose.FxTurbo, pose.FxPhase, s);
                DrawTurboTicks(g, Proj(sc.FtR, cx, cy, s), 1f, pose.FxTurbo, pose.FxPhase + 0.5f, s);
            }
            if (pose.FxAngry > 0.05f) DrawAngryMark(g, headP.X + 22f * s, headP.Y - 22f * s, pose.FxAngry, pose.FxPhase, s);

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

            // 5b. Fluttering golden-peach butterfly (solo self-play catch!)
            if (pose.FxButterfly > 0.05f)
            {
                float bt = pose.FxPhase * 2.5f;
                float bx = headP.X + (float)Math.Sin(bt) * 32f * s;
                float by = headP.Y - (34f + (float)Math.Sin(bt * 2.0f) * 11f) * s;
                float flap = 0.28f + 0.72f * Math.Abs((float)Math.Cos(pose.FxPhase * 16.0f));
                int a = (int)(245 * Clamp(pose.FxButterfly, 0f, 1f));
                float tilt = (float)Math.Cos(bt) * 18f;

                // Tiny sparkle dust trail behind butterfly
                for (int i = 1; i <= 2; i++)
                {
                    float pt = bt - i * 0.24f;
                    float sx = headP.X + (float)Math.Sin(pt) * 32f * s;
                    float sy = headP.Y - (34f + (float)Math.Sin(pt * 2.0f) * 11f) * s;
                    int sa = (int)(a * (0.55f - i * 0.18f));
                    if (sa > 12)
                    {
                        float sr = (2.2f - i * 0.45f) * s;
                        using (SolidBrush sb = new SolidBrush(Color.FromArgb(sa, 255, 228, 120)))
                            g.FillEllipse(sb, sx - sr, sy - sr, sr * 2f, sr * 2f);
                    }
                }

                GraphicsState stSave = g.Save();
                g.TranslateTransform(bx, by);
                g.RotateTransform(tilt);
                float wu = 6.2f * s * flap;
                float hu = 4.6f * s;
                float wl = 4.5f * s * flap;
                float hl = 3.5f * s;
                // Soft white sticker rim behind butterfly so it reads crisp on both dark & light themes
                using (SolidBrush halo = new SolidBrush(Color.FromArgb((int)(a * 0.85f), 255, 255, 255)))
                {
                    float pad = 1.7f * s;
                    g.FillEllipse(halo, -wu - pad, -hu * 0.95f - pad, wu + pad * 2f, hu + pad * 2f);
                    g.FillEllipse(halo, -pad, -hu * 0.95f - pad, wu + pad * 2f, hu + pad * 2f);
                    g.FillEllipse(halo, -wl - pad, 0f - pad, wl + pad * 2f, hl + pad * 2f);
                    g.FillEllipse(halo, -pad, 0f - pad, wl + pad * 2f, hl + pad * 2f);
                }
                using (SolidBrush wingTop = new SolidBrush(Color.FromArgb(a, 255, 198, 72)))
                using (SolidBrush wingBot = new SolidBrush(Color.FromArgb(a, 255, 152, 86)))
                using (SolidBrush bodyBr = new SolidBrush(Color.FromArgb(a, 62, 42, 34)))
                {
                    g.FillEllipse(wingTop, -wu, -hu * 0.95f, wu, hu);
                    g.FillEllipse(wingTop, 0f, -hu * 0.95f, wu, hu);
                    g.FillEllipse(wingBot, -wl, 0f, wl, hl);
                    g.FillEllipse(wingBot, 0f, 0f, wl, hl);
                    float bw = Math.Max(1.3f, 1.8f * s);
                    g.FillEllipse(bodyBr, -bw * 0.5f, -3.2f * s, bw, 6.4f * s);
                }
                g.Restore(stSave);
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

        private static void DrawAngryMark(Graphics g, float x, float y, float intensity, float fxPhase, float s)
        {
            int alpha = (int)Math.Max(0f, Math.Min(255f, 240f * intensity));
            if (alpha < 8) return;
            float pulse = 1f + 0.10f * (float)Math.Sin(fxPhase * 16f);
            float rIn = 3.2f * s * pulse;
            float rOut = 9.2f * s * pulse;
            using (Pen p = new Pen(Color.FromArgb(alpha, 229, 72, 77), Math.Max(1.6f, 2.2f * s)) { StartCap = LineCap.Round, EndCap = LineCap.Round })
            {
                for (int i = 0; i < 4; i++)
                {
                    float ang = i * (float)(Math.PI * 0.5) + (float)(Math.PI * 0.25);
                    float ca = (float)Math.Cos(ang);
                    float sa = (float)Math.Sin(ang);
                    float px = -sa;
                    float py = ca;

                    float a0 = ang - 0.54f;
                    float a1 = ang + 0.54f;
                    float sx = x + (float)Math.Cos(a0) * rOut;
                    float sy = y + (float)Math.Sin(a0) * rOut;
                    float ex = x + (float)Math.Cos(a1) * rOut;
                    float ey = y + (float)Math.Sin(a1) * rOut;
                    float cx1 = x + ca * (rIn * 0.9f) - px * (rIn * 0.58f);
                    float cy1 = y + sa * (rIn * 0.9f) - py * (rIn * 0.58f);
                    float cx2 = x + ca * (rIn * 0.9f) + px * (rIn * 0.58f);
                    float cy2 = y + sa * (rIn * 0.9f) + py * (rIn * 0.58f);
                    g.DrawBezier(p, sx, sy, cx1, cy1, cx2, cy2, ex, ey);
                }
            }
        }

        private static void DrawTurboTicks(Graphics g, PointF pt, float side, float intensity, float fxPhase, float s)
        {
            int alpha = (int)Math.Max(0f, Math.Min(220f, 195f * intensity));
            if (alpha < 10) return;
            float flick = 0.72f + 0.28f * (float)Math.Sin(fxPhase * 28f);
            using (Pen p = new Pen(Color.FromArgb(alpha, 245, 166, 72), Math.Max(1.2f, 1.6f * s)) { StartCap = LineCap.Round, EndCap = LineCap.Round })
            {
                for (int i = 0; i < 3; i++)
                {
                    float x0 = pt.X + side * (11f + i * 3.5f) * s;
                    float y0 = pt.Y + (-9f + i * 5.2f) * s;
                    float len = (5.5f + (i == 1 ? 2.5f : 0f)) * s * flick;
                    float dx = side * len * 0.68f;
                    float dy = -len * 0.74f;
                    g.DrawLine(p, x0, y0, x0 + dx, y0 + dy);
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
