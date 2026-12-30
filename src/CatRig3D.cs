using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;

namespace CatCursorApp
{
    // =========================================================================
    // True 3D Procedural Skeletal Cat Rig + 2-Bone IK + 17 Pose-Blended Clips
    // Orthographic 22-deg camera, painter-sorted 3D capsules/ellipsoids,
    // unified die-cut white sticker outline, rim shading, and 3D tabby stripes.
    // =========================================================================

    public struct Vec3
    {
        public float X, Y, Z;

        public Vec3(float x, float y, float z)
        {
            X = x; Y = y; Z = z;
        }

        public static Vec3 operator +(Vec3 a, Vec3 b) { return new Vec3(a.X + b.X, a.Y + b.Y, a.Z + b.Z); }
        public static Vec3 operator -(Vec3 a, Vec3 b) { return new Vec3(a.X - b.X, a.Y - b.Y, a.Z - b.Z); }
        public static Vec3 operator *(Vec3 a, float s) { return new Vec3(a.X * s, a.Y * s, a.Z * s); }

        public float Length() { return (float)Math.Sqrt(X * X + Y * Y + Z * Z); }

        public Vec3 Normalized()
        {
            float len = Length();
            if (len < 1e-5f) return new Vec3(0f, 0f, 1f);
            return new Vec3(X / len, Y / len, Z / len);
        }

        public static float Dot(Vec3 a, Vec3 b) { return a.X * b.X + a.Y * b.Y + a.Z * b.Z; }

        public static Vec3 Cross(Vec3 a, Vec3 b)
        {
            return new Vec3(
                a.Y * b.Z - a.Z * b.Y,
                a.Z * b.X - a.X * b.Z,
                a.X * b.Y - a.Y * b.X);
        }

        public static Vec3 Lerp(Vec3 a, Vec3 b, float t)
        {
            return new Vec3(a.X + (b.X - a.X) * t, a.Y + (b.Y - a.Y) * t, a.Z + (b.Z - a.Z) * t);
        }
    }

    public struct LegPose
    {
        public float X, Y, Z, Curl;
        public LegPose(float x, float y, float z, float curl) { X = x; Y = y; Z = z; Curl = curl; }

        public static LegPose Lerp(LegPose a, LegPose b, float t)
        {
            return new LegPose(
                a.X + (b.X - a.X) * t,
                a.Y + (b.Y - a.Y) * t,
                a.Z + (b.Z - a.Z) * t,
                a.Curl + (b.Curl - a.Curl) * t);
        }
    }

    public struct Pose3D
    {
        // Root transform (world-relative local frame before camera yaw)
        public float RootX, RootY, RootZ;
        public float RootYaw, RootPitch, RootRoll; // radians
        public float PivotY, Squash;

        // Spine & head
        public float PelvisX, PelvisY, PelvisZ, PelvisRoll;
        public float ChestX, ChestY, ChestZ, ChestRoll;
        public float HeadX, HeadY, HeadZ;
        public float HeadYaw, HeadPitch, HeadRoll;

        // Ears
        public float EarLPitch, EarLSplay;
        public float EarRPitch, EarRSplay;

        // 4 IK foot targets
        public LegPose LegFL, LegFR, LegBL, LegBR;

        // 12-segment procedural tail
        public float TailLift, TailSide, TailCurlUp, TailCurlSide, TailWave, TailPhase, TailGround;

        // Face & expression
        public float EyeOpen, EyeLookX, EyeLookY, EyeHappy, EyeDizzy, EyePhase;
        public float MouthOpen;
        public float TongueOut; // 0..1 cute pink tongue sticking out (LickTreat)
        public float MouthFish; // 0..1 true 3D dried fish held in mouth (Ctrl+C courier)
        // Soft mochi forehead squish & liquid pancake melt (0..1)
        public float HeadSquash; // 0..1 soft mochi forehead squish when petted!
        public float LiquidMelt; // 0..1 3D SDF puddle melt when squeezed under screen rim!
        public float NightWarmth; // 0..1 cozy midnight desk-lamp rim light blend

        // Forehead 3D loading spinner
        public float SpinnerAlpha, SpinnerPhase;

        // Ground shadow
        public float ShadowAlpha, ShadowScale;

        // 3D VFX intensities
        public float FxZzz, FxHearts, FxStars, FxImpactL, FxImpactR, FxPurr, FxMeow, FxLoud, FxSweat, FxButterfly, FxAngry, FxTurbo, FxPhase;

        public static Pose3D Rest()
        {
            Pose3D p = new Pose3D();
            p.Squash = 1f;
            p.PivotY = 22f;
            p.PelvisY = 22f; p.PelvisZ = -13f;
            p.ChestY = 24f;  p.ChestZ = 11f;
            p.HeadY = 44f;   p.HeadZ = 18f;
            p.LegFL = new LegPose(8.5f, 0f, 14f, 0f);
            p.LegFR = new LegPose(-8.5f, 0f, 14f, 0f);
            p.LegBL = new LegPose(8.5f, 0f, -14f, 0f);
            p.LegBR = new LegPose(-8.5f, 0f, -14f, 0f);
            p.TailLift = 0.65f;
            p.TailCurlUp = 0.75f;
            p.TailGround = 1f;
            p.EyeOpen = 1f;
            p.ShadowAlpha = 1f;
            p.ShadowScale = 1f;
            p.FxLoud = 1f;
            return p;
        }

        private static float L(float a, float b, float t) { return a + (b - a) * t; }
        private static float WrapAngle(float a) { return (float)Math.Atan2(Math.Sin(a), Math.Cos(a)); }
        private static float LAng(float a, float b, float t) { return a + WrapAngle(b - a) * t; }

        public static Pose3D Lerp(Pose3D a, Pose3D b, float t)
        {
            Pose3D r = new Pose3D();
            r.RootX = L(a.RootX, b.RootX, t);
            r.RootY = L(a.RootY, b.RootY, t);
            r.RootZ = L(a.RootZ, b.RootZ, t);
            r.RootYaw = LAng(a.RootYaw, b.RootYaw, t);
            r.RootPitch = LAng(a.RootPitch, b.RootPitch, t);
            r.RootRoll = LAng(a.RootRoll, b.RootRoll, t);
            r.PivotY = L(a.PivotY, b.PivotY, t);
            r.Squash = L(a.Squash, b.Squash, t);

            r.PelvisX = L(a.PelvisX, b.PelvisX, t);
            r.PelvisY = L(a.PelvisY, b.PelvisY, t);
            r.PelvisZ = L(a.PelvisZ, b.PelvisZ, t);
            r.PelvisRoll = L(a.PelvisRoll, b.PelvisRoll, t);

            r.ChestX = L(a.ChestX, b.ChestX, t);
            r.ChestY = L(a.ChestY, b.ChestY, t);
            r.ChestZ = L(a.ChestZ, b.ChestZ, t);
            r.ChestRoll = L(a.ChestRoll, b.ChestRoll, t);

            r.HeadX = L(a.HeadX, b.HeadX, t);
            r.HeadY = L(a.HeadY, b.HeadY, t);
            r.HeadZ = L(a.HeadZ, b.HeadZ, t);
            r.HeadYaw = LAng(a.HeadYaw, b.HeadYaw, t);
            r.HeadPitch = L(a.HeadPitch, b.HeadPitch, t);
            r.HeadRoll = L(a.HeadRoll, b.HeadRoll, t);

            r.EarLPitch = L(a.EarLPitch, b.EarLPitch, t);
            r.EarLSplay = L(a.EarLSplay, b.EarLSplay, t);
            r.EarRPitch = L(a.EarRPitch, b.EarRPitch, t);
            r.EarRSplay = L(a.EarRSplay, b.EarRSplay, t);

            r.LegFL = LegPose.Lerp(a.LegFL, b.LegFL, t);
            r.LegFR = LegPose.Lerp(a.LegFR, b.LegFR, t);
            r.LegBL = LegPose.Lerp(a.LegBL, b.LegBL, t);
            r.LegBR = LegPose.Lerp(a.LegBR, b.LegBR, t);

            r.TailLift = L(a.TailLift, b.TailLift, t);
            r.TailSide = L(a.TailSide, b.TailSide, t);
            r.TailCurlUp = L(a.TailCurlUp, b.TailCurlUp, t);
            r.TailCurlSide = L(a.TailCurlSide, b.TailCurlSide, t);
            r.TailWave = L(a.TailWave, b.TailWave, t);
            r.TailPhase = L(a.TailPhase, b.TailPhase, t);
            r.TailGround = L(a.TailGround, b.TailGround, t);

            r.EyeOpen = L(a.EyeOpen, b.EyeOpen, t);
            r.EyeLookX = L(a.EyeLookX, b.EyeLookX, t);
            r.EyeLookY = L(a.EyeLookY, b.EyeLookY, t);
            r.EyeHappy = L(a.EyeHappy, b.EyeHappy, t);
            r.EyeDizzy = L(a.EyeDizzy, b.EyeDizzy, t);
            r.EyePhase = b.EyePhase;

            r.MouthOpen = L(a.MouthOpen, b.MouthOpen, t);
            r.TongueOut = L(a.TongueOut, b.TongueOut, t);
            r.MouthFish = L(a.MouthFish, b.MouthFish, t);
            r.HeadSquash = L(a.HeadSquash, b.HeadSquash, t);
            r.LiquidMelt = L(a.LiquidMelt, b.LiquidMelt, t);
            r.NightWarmth = L(a.NightWarmth, b.NightWarmth, t);
            r.SpinnerAlpha = L(a.SpinnerAlpha, b.SpinnerAlpha, t);
            r.SpinnerPhase = b.SpinnerPhase;
            r.ShadowAlpha = L(a.ShadowAlpha, b.ShadowAlpha, t);
            r.ShadowScale = L(a.ShadowScale, b.ShadowScale, t);

            r.FxZzz = L(a.FxZzz, b.FxZzz, t);
            r.FxHearts = L(a.FxHearts, b.FxHearts, t);
            r.FxStars = L(a.FxStars, b.FxStars, t);
            r.FxImpactL = L(a.FxImpactL, b.FxImpactL, t);
            r.FxImpactR = L(a.FxImpactR, b.FxImpactR, t);
            r.FxPurr = L(a.FxPurr, b.FxPurr, t);
            r.FxMeow = L(a.FxMeow, b.FxMeow, t);
            r.FxLoud = L(a.FxLoud, b.FxLoud, t);
            r.FxSweat = L(a.FxSweat, b.FxSweat, t);
            r.FxButterfly = L(a.FxButterfly, b.FxButterfly, t);
            r.FxAngry = L(a.FxAngry, b.FxAngry, t);
            r.FxTurbo = L(a.FxTurbo, b.FxTurbo, t);
            r.FxPhase = b.FxPhase;
            return r;
        }
    }

    public static class CatRig3D
    {
        // =====================================================================
        // 17 Choreographed 3D Animation Clips
        // =====================================================================
        public static Pose3D EvaluateClip(
            CatState state,
            float stateTime,
            float globalTime,
            float walkPhase,
            float rollAngleDeg,
            float lookX,
            float lookY,
            bool showMeowBubble,
            float volumeScalar,
            int typingHand,
            int typingCombo,
            float headSquash = 0f,
            float carrySwing = 0f,
            float landSquash = 0f,
            float moveSpeedNorm = 0f,
            float turnRate = 0f,
            float accelNorm = 0f,
            float brakeAmount = 0f,
            float squeezeAmount = 0f,
            bool flatPaperPose = false)
        {
            Pose3D p = Pose3D.Rest();
            if (flatPaperPose)
            {
                // Tom & Jerry "slammed flat against the door" splayed front-facing paper sticker pose!
                // Full height, full round face & spread-eagle limbs (zero Y-axis squashing).
                p.RootX = 0f; p.RootY = 2.0f; p.RootZ = 0f;
                p.RootYaw = 0f; p.RootPitch = -0.95f; p.RootRoll = 0f;
                p.PivotY = 22f;
                p.Squash = 1.0f;
                p.LiquidMelt = 0.0f;
                p.PelvisX = 0f; p.PelvisY = 12.0f; p.PelvisZ = -7.0f;
                p.ChestX = 0f;  p.ChestY = 23.0f;  p.ChestZ = 2.0f;
                p.HeadX = 0f;   p.HeadY = 38.0f;   p.HeadZ = 6.0f;
                p.HeadYaw = 0f; p.HeadPitch = 0.72f; p.HeadRoll = 0f;
                p.HeadSquash = 0.08f;
                p.EarLPitch = -0.10f; p.EarRPitch = -0.10f;
                p.EarLSplay = 0.45f;  p.EarRSplay = 0.45f;
                p.LegFL = new LegPose(22.0f, 26.0f, 8.0f, 0.0f);
                p.LegFR = new LegPose(-22.0f, 26.0f, 8.0f, 0.0f);
                p.LegBL = new LegPose(19.0f, 4.0f, -8.0f, 0.0f);
                p.LegBR = new LegPose(-19.0f, 4.0f, -8.0f, 0.0f);
                p.TailLift = 0.15f;
                p.TailSide = 1.05f;
                p.TailCurlUp = 0.08f;
                p.TailCurlSide = 0.25f;
                p.TailWave = 0.0f;
                p.TailGround = 0f;
                p.EyeOpen = 1.0f;
                p.EyeDizzy = 1.0f;
                p.EyeHappy = 0f;
                p.EyePhase = 0f;
                p.MouthOpen = 0.48f;
                p.MouthFish = 0f;
                p.SpinnerAlpha = 0f;
                p.ShadowAlpha = 0.0f;
                p.FxZzz = 0f; p.FxHearts = 0f; p.FxStars = 0f;
                p.FxImpactL = 0f; p.FxImpactR = 0f;
                p.FxPurr = 0f; p.FxMeow = 0f; p.FxSweat = 0f;
                p.FxButterfly = 0f; p.FxAngry = 0f;
                return p;
            }
            p.EyeLookX = Clamp(lookX, -1f, 1f);
            p.EyeLookY = Clamp(lookY, -1f, 1f);
            p.EyePhase = globalTime;
            p.FxPhase = globalTime;
            p.FxLoud = 0.7f + 0.5f * Clamp(volumeScalar, 0f, 1f);

            // Natural periodic blink (~every 3.6s)
            float blinkCycle = globalTime % 3.6f;
            float blink = 1f;
            if (blinkCycle > 3.44f)
            {
                float u = (blinkCycle - 3.44f) / 0.16f;
                blink = Math.Abs(1f - 2f * u);
            }
            p.EyeOpen = blink;

            switch (state)
            {
                case CatState.Idle:
                {
                    float br = (float)Math.Sin(globalTime * 2.35f) * 0.85f + (float)Math.Sin(globalTime * 4.70f) * 0.15f;
                    float attn = Math.Min(1f, (float)Math.Sqrt(lookX * lookX + lookY * lookY));
                    float tilt = 0.055f * (float)Math.Sin(globalTime * 0.85f);
                    float earTwL = EarTwitch(globalTime, 5.4f, 1.1f);
                    float earTwR = EarTwitch(globalTime, 7.9f, 3.8f);
                    p.ChestY += br * 1.15f;
                    p.HeadY += br * 1.35f;
                    p.HeadYaw = Clamp(lookX * 0.70f, -0.74f, 0.74f);
                    p.HeadPitch = Clamp(lookY * 0.34f, -0.34f, 0.28f) + 0.045f * (float)Math.Sin(globalTime * 1.35f);
                    p.HeadRoll = Clamp(-lookX * 0.16f + tilt, -0.22f, 0.22f);
                    p.EarLPitch = 0.16f * attn - earTwL;
                    p.EarRPitch = 0.16f * attn - earTwR;
                    p.EarLSplay = earTwL * 0.55f;
                    p.EarRSplay = earTwR * 0.55f;
                    p.TailLift = 0.76f + 0.14f * (float)Math.Sin(globalTime * 1.75f);
                    p.TailSide = 0.26f * (float)Math.Sin(globalTime * 1.65f);
                    p.TailCurlUp = 0.88f + 0.10f * (float)Math.Sin(globalTime * 2.1f);
                    p.TailWave = 0.40f + 0.20f * attn;
                    p.TailPhase = globalTime * (2.5f + attn * 1.8f);
                    break;
                }

                case CatState.Walk:
                {
                    // Continuous feline gait blending: slow graceful catwalk -> brisk trot -> near-gallop!
                    float sp = Clamp(moveSpeedNorm, 0f, 1f);
                    float trot = SmoothStep(0.25f, 0.90f, sp);
                    float ph = walkPhase;
                    float sinPh = (float)Math.Sin(ph);
                    float cosPh = (float)Math.Cos(ph);
                    float dblSin = (float)Math.Sin(ph * 2f);
                    float bob = (0.5f - 0.5f * (float)Math.Cos(ph * 2f)) * (2.4f + trot * 2.2f);
                    float sway = sinPh * (0.095f - trot * 0.03f);
                    float spineX = sinPh * (1.5f - trot * 0.5f);
                    float spineFlex = dblSin * (0.8f + trot * 1.4f);

                    p.RootY = bob * (0.52f + trot * 0.25f);
                    p.RootPitch = -(0.03f + trot * 0.07f) - dblSin * (0.025f + trot * 0.055f);
                    p.Squash = 1f + dblSin * (0.02f + trot * 0.04f);

                    p.PelvisX = -spineX * 0.7f;
                    p.PelvisY = 21.8f + bob * 0.48f - spineFlex * 0.3f;
                    p.PelvisZ = -13.2f - trot * 1.2f;
                    p.PelvisRoll = -sway;

                    p.ChestX = spineX * 0.85f;
                    p.ChestY = 24.0f + bob * 0.62f + spineFlex * 0.35f;
                    p.ChestZ = 11.2f + trot * 1.6f;
                    p.ChestRoll = sway * 1.15f;

                    p.HeadX = spineX * 0.35f;
                    p.HeadY = 43.2f - trot * 2.4f + bob * 0.38f;
                    p.HeadZ = 19.6f + trot * 2.8f;
                    p.HeadPitch = 0.07f + trot * 0.06f + cosPh * 0.035f;
                    p.HeadYaw = Clamp(lookX * 0.28f, -0.36f, 0.36f);
                    p.HeadRoll = -sway * 0.45f;
                    p.EarLPitch = -0.18f * trot;
                    p.EarRPitch = -0.18f * trot;
                    p.EarLSplay = 0.08f * trot;
                    p.EarRSplay = 0.08f * trot;

                    float strideF = 9.2f + sp * 4.8f;
                    float strideB = 8.8f + sp * 5.0f;
                    float liftF = 6.2f + sp * 3.4f;
                    float liftB = 5.8f + sp * 3.4f;
                    // Diagonal phase shift narrows smoothly from 4-beat walk (0.55 rad) to crisp 2-beat trot (0.18 rad)
                    float diagLag = 0.55f - trot * 0.37f;

                    p.LegFL = StepFoot(8.4f, 14.0f + trot * 0.8f, ph, strideF, liftF);
                    p.LegBR = StepFoot(8.4f, -14.0f - trot * 0.8f, ph + diagLag, strideB, liftB);
                    p.LegFR = StepFoot(-8.4f, 14.0f + trot * 0.8f, ph + (float)Math.PI, strideF, liftF);
                    p.LegBL = StepFoot(-8.4f, -14.0f - trot * 0.8f, ph + (float)Math.PI + diagLag, strideB, liftB);

                    p.TailLift = 0.88f - trot * 0.38f;
                    p.TailSide = sinPh * (0.28f - trot * 0.08f);
                    p.TailCurlUp = 0.96f - trot * 0.46f;
                    p.TailWave = 0.46f + trot * 0.18f;
                    p.TailPhase = ph * (1.15f + trot * 0.25f);
                    p.ShadowScale = 1.0f - bob * 0.022f;
                    break;
                }

                case CatState.Run:
                {
                    // Fluid feline rotary gallop: elastic spine stretch/coil + aerial suspension + crisp landing
                    float ph = walkPhase * 1.12f;
                    float bound = (float)Math.Sin(ph);
                    float stretch = (float)Math.Cos(ph);
                    float air = Math.Max(0f, (float)Math.Sin(ph + 0.35f));
                    float airPow = (float)Math.Pow(air, 0.85);

                    p.RootY = airPow * 9.5f;
                    p.RootPitch = -bound * 0.24f;
                    p.Squash = 1f + stretch * 0.11f;
                    p.PelvisZ = -14.5f - stretch * 2.6f;
                    p.PelvisY = 21.5f + airPow * 2.2f - bound * 1.4f;
                    p.ChestZ = 13.5f + stretch * 2.8f;
                    p.ChestY = 23.0f + airPow * 2.6f + bound * 1.6f;
                    p.PelvisRoll = (float)Math.Sin(ph) * 0.06f;
                    p.ChestRoll = -(float)Math.Sin(ph) * 0.06f;
                    p.HeadY = 38.5f + airPow * 2.4f + bound * 1.2f;
                    p.HeadZ = 23.8f + stretch * 2.0f;
                    p.HeadPitch = 0.13f + bound * 0.08f;
                    p.HeadYaw = Clamp(lookX * 0.18f, -0.25f, 0.25f);
                    p.EarLPitch = -0.54f;
                    p.EarRPitch = -0.54f;
                    p.EarLSplay = 0.28f;
                    p.EarRSplay = 0.28f;

                    p.LegFL = StepFoot(8.2f, 15.2f, ph, 16.0f, 11.2f);
                    p.LegFR = StepFoot(-8.2f, 15.2f, ph + 0.42f, 16.0f, 11.2f);
                    p.LegBL = StepFoot(8.5f, -15.2f, ph + (float)Math.PI, 16.5f, 11.2f);
                    p.LegBR = StepFoot(-8.5f, -15.2f, ph + (float)Math.PI + 0.42f, 16.5f, 11.2f);

                    p.TailLift = 0.24f + bound * 0.10f;
                    p.TailCurlUp = 0.20f;
                    p.TailWave = 0.72f;
                    p.TailPhase = ph * 1.45f;
                    p.ShadowScale = 1.0f - airPow * 0.18f;
                    break;
                }

                case CatState.Sit:
                {
                    float br = (float)Math.Sin(globalTime * 2.0f) * 0.85f + (float)Math.Sin(globalTime * 4.0f) * 0.15f;
                    float attn = Math.Min(1f, (float)Math.Sqrt(lookX * lookX + lookY * lookY));
                    float curiousTilt = 0.06f * (float)Math.Sin(globalTime * 0.72f) * (0.4f + 0.6f * attn);
                    float earTwL = EarTwitch(globalTime, 6.1f, 2.2f);
                    float earTwR = EarTwitch(globalTime, 8.7f, 5.1f);
                    p.PelvisY = 13.5f;
                    p.PelvisZ = -10f;
                    p.ChestY = 29.5f + br * 0.95f;
                    p.ChestZ = 5.5f;
                    p.HeadY = 50.5f + br * 1.15f;
                    p.HeadZ = 10.5f;
                    p.HeadYaw = Clamp(lookX * 0.72f, -0.75f, 0.75f);
                    p.HeadPitch = Clamp(lookY * 0.34f, -0.34f, 0.28f);
                    p.HeadRoll = Clamp(-lookX * 0.16f + curiousTilt, -0.22f, 0.22f);
                    p.EarLPitch = 0.14f * attn - earTwL;
                    p.EarRPitch = 0.14f * attn - earTwR;
                    p.EarLSplay = earTwL * 0.55f;
                    p.EarRSplay = earTwR * 0.55f;
                    p.LegFL = new LegPose(6.2f, 0f, 13.5f, 0f);
                    p.LegFR = new LegPose(-6.2f, 0f, 13.5f, 0f);
                    p.LegBL = new LegPose(10.5f, 0f, -6.5f, 0.85f);
                    p.LegBR = new LegPose(-10.5f, 0f, -6.5f, 0.85f);
                    p.TailLift = -0.34f;
                    p.TailSide = 1.05f;
                    p.TailCurlUp = 0.08f;
                    p.TailCurlSide = 2.85f;
                    p.TailWave = 0.16f;
                    p.TailPhase = globalTime * 1.55f;
                    p.ShadowScale = 0.94f;
                    break;
                }

                case CatState.Loading:
                {
                    float br = (float)Math.Sin(globalTime * 2.4f);
                    p.PelvisY = 13.5f;
                    p.PelvisZ = -10f;
                    p.ChestY = 30.0f + br * 0.8f;
                    p.ChestZ = 5.5f;
                    p.HeadY = 51.0f + br * 0.9f;
                    p.HeadZ = 10.5f;
                    p.HeadRoll = 0.16f * (float)Math.Sin(globalTime * 1.7f);
                    p.HeadPitch = -0.08f;
                    p.EarLPitch = 0.25f;
                    p.EarRPitch = 0.25f;
                    p.LegFL = new LegPose(6.2f, 0f, 13.5f, 0f);
                    p.LegFR = new LegPose(-6.2f, 0f, 13.5f, 0f);
                    p.LegBL = new LegPose(10.5f, 0f, -6.5f, 0.85f);
                    p.LegBR = new LegPose(-10.5f, 0f, -6.5f, 0.85f);
                    p.TailLift = -0.32f;
                    p.TailSide = 1.05f;
                    p.TailCurlUp = 0.08f;
                    p.TailCurlSide = 2.85f;
                    p.TailWave = 0.20f;
                    p.TailPhase = globalTime * 2.2f;
                    p.SpinnerAlpha = 1f;
                    p.SpinnerPhase = globalTime * 6.5f;
                    break;
                }

                case CatState.LieDown:
                {
                    float u = SmoothStep(0f, 1.6f, stateTime);
                    Pose3D sitPose = EvaluateClip(CatState.Sit, stateTime, globalTime, 0f, 0f, 0f, 0f, false, volumeScalar, 0, 0);
                    Pose3D sleepPose = EvaluateClip(CatState.Sleep, stateTime, globalTime, 0f, 0f, 0f, 0f, false, volumeScalar, 0, 0);
                    sleepPose.FxZzz = 0f;
                    p = Pose3D.Lerp(sitPose, sleepPose, u);
                    p.EyeOpen = Clamp(1f - u * 1.25f, 0f, 1f);
                    break;
                }

                case CatState.Sleep:
                {
                    float br = (float)Math.Sin(globalTime * 1.55f);
                    p.PelvisY = 10.5f + br * 0.6f;
                    p.PelvisZ = -11f;
                    p.ChestY = 12.2f + br * 0.9f;
                    p.ChestZ = 6f;
                    p.HeadY = 17.5f + br * 0.5f;
                    p.HeadZ = 18.5f;
                    p.HeadX = 3.5f;
                    p.HeadYaw = -0.38f;
                    p.HeadPitch = 0.28f;
                    p.HeadRoll = 0.22f;
                    p.EarLPitch = -0.22f;
                    p.EarRPitch = -0.22f;
                    p.LegFL = new LegPose(7.5f, 0f, 14f, 0.9f);
                    p.LegFR = new LegPose(-6.5f, 0f, 13f, 0.9f);
                    p.LegBL = new LegPose(10.5f, 0f, -9f, 0.95f);
                    p.LegBR = new LegPose(-10.5f, 0f, -9f, 0.95f);
                    p.TailLift = -0.38f;
                    p.TailSide = 1.15f;
                    p.TailCurlUp = 0.04f;
                    p.TailCurlSide = 3.15f;
                    p.TailWave = 0.03f;
                    p.EyeOpen = 0f;
                    p.EyeHappy = 0.35f;
                    p.FxZzz = 1f;
                    p.ShadowScale = 1.12f;
                    break;
                }

                case CatState.WakeUp:
                {
                    float u = Clamp(stateTime / 0.85f, 0f, 1f);
                    if (u < 0.55f)
                    {
                        float k = SmoothStep(0f, 0.55f, u);
                        p.PelvisY = 13f + k * 17f;
                        p.ChestY = 13f + k * 4f;
                        p.HeadY = 20f + k * 14f;
                        p.HeadZ = 22f;
                        p.HeadPitch = -0.22f * k;
                        p.LegFL = new LegPose(7.5f, 0f, 14f + k * 14f, 0f);
                        p.LegFR = new LegPose(-7.5f, 0f, 14f + k * 14f, 0f);
                        p.TailLift = 0.2f + k * 1.15f;
                        p.TailCurlUp = 0.8f;
                        p.MouthOpen = (float)Math.Sin(k * (float)Math.PI) * 0.75f;
                        p.EyeHappy = 0.7f * (float)Math.Sin(k * (float)Math.PI);
                    }
                    else
                    {
                        float k = SmoothStep(0.55f, 1f, u);
                        Pose3D stretchEnd = EvaluateClip(CatState.Stretch, 0.6f, globalTime, 0f, 0f, 0f, 0f, false, volumeScalar, 0, 0);
                        Pose3D rest = Pose3D.Rest();
                        p = Pose3D.Lerp(stretchEnd, rest, k);
                        p.RootY = (float)Math.Sin(k * (float)Math.PI) * 5.5f;
                    }
                    break;
                }

                case CatState.LeftPaw:
                case CatState.RightPaw:
                {
                    bool isLeft = (state == CatState.LeftPaw);
                    float u = Clamp(stateTime / 0.42f, 0f, 1f);
                    float strike = (float)Math.Sin(Math.Min(1f, u * 1.45f) * (float)Math.PI);
                    float side = isLeft ? 1f : -1f;

                    p.PelvisY = 16.5f;
                    p.PelvisZ = -11f;
                    p.ChestY = 29f + strike * 3.5f;
                    p.ChestZ = 8f + strike * 3f;
                    p.ChestRoll = -side * strike * 0.22f;
                    p.HeadY = 48.5f + strike * 2.5f;
                    p.HeadZ = 15f + strike * 2f;
                    p.HeadYaw = side * strike * 0.25f;
                    p.HeadPitch = -strike * 0.14f;
                    p.EarLPitch = 0.22f * strike;
                    p.EarRPitch = 0.22f * strike;

                    LegPose raised = new LegPose(side * (10f + strike * 9f), strike * 34f, 14f + strike * 20f, 0f);
                    if (isLeft)
                    {
                        p.LegFL = raised;
                        p.LegFR = new LegPose(-7.5f, 0f, 13f, 0f);
                        p.FxImpactL = (u > 0.16f && u < 0.62f) ? (float)Math.Sin((u - 0.16f) / 0.46f * (float)Math.PI) : 0f;
                    }
                    else
                    {
                        p.LegFR = raised;
                        p.LegFL = new LegPose(7.5f, 0f, 13f, 0f);
                        p.FxImpactR = (u > 0.16f && u < 0.62f) ? (float)Math.Sin((u - 0.16f) / 0.46f * (float)Math.PI) : 0f;
                    }
                    p.LegBL = new LegPose(9.5f, 0f, -10f, 0.55f);
                    p.LegBR = new LegPose(-9.5f, 0f, -10f, 0.55f);
                    p.TailLift = 0.85f + strike * 0.35f;
                    p.TailSide = -side * 0.35f;
                    p.TailCurlUp = 0.85f;
                    break;
                }

                case CatState.BothPaws:
                {
                    float u = Clamp(stateTime / 0.55f, 0f, 1f);
                    float hop = (float)Math.Sin(u * (float)Math.PI);
                    p.RootY = hop * 11f;
                    p.Squash = 1f + hop * 0.12f;
                    p.PelvisY = 17f;
                    p.PelvisZ = -10f;
                    p.ChestY = 31f + hop * 4f;
                    p.ChestZ = 6f + hop * 4f;
                    p.HeadY = 51f + hop * 4f;
                    p.HeadZ = 12f + hop * 3f;
                    p.HeadPitch = -hop * 0.18f;
                    p.EarLPitch = 0.3f * hop;
                    p.EarRPitch = 0.3f * hop;

                    p.LegFL = new LegPose(12f + hop * 9f, hop * 36f, 16f + hop * 16f, 0f);
                    p.LegFR = new LegPose(-12f - hop * 9f, hop * 36f, 16f + hop * 16f, 0f);
                    p.LegBL = new LegPose(9.5f, hop * 4f, -10f, 0.5f);
                    p.LegBR = new LegPose(-9.5f, hop * 4f, -10f, 0.5f);
                    p.TailLift = 1.05f;
                    p.TailCurlUp = 0.95f;
                    p.ShadowScale = 1f - hop * 0.22f;
                    float imp = (u > 0.18f && u < 0.68f) ? (float)Math.Sin((u - 0.18f) / 0.50f * (float)Math.PI) : 0f;
                    p.FxImpactL = imp;
                    p.FxImpactR = imp;
                    break;
                }

                case CatState.Purr:
                {
                    float u = Clamp(stateTime / 2.2f, 0f, 1f);
                    float spin = SmoothStep(0.04f, 0.94f, u);
                    float wiggle = (float)Math.Sin(stateTime * 18f);
                    float step = (float)Math.Sin(stateTime * 14f);

                    p.RootYaw = spin * (float)(Math.PI * 2.0);
                    p.RootY = Math.Abs(step) * 3.0f * (float)Math.Sin(u * (float)Math.PI);
                    p.PelvisY = 17.5f;
                    p.ChestY = 27.5f + wiggle * 0.8f;
                    p.ChestRoll = wiggle * 0.10f;
                    p.HeadY = 47.5f;
                    p.HeadZ = 14f;
                    p.HeadRoll = (float)Math.Sin(stateTime * 6.5f) * 0.18f;
                    p.HeadPitch = -0.10f;

                    p.LegFL = StepFoot(7.5f, 13f, stateTime * 11f, 5.5f, 4.5f);
                    p.LegFR = StepFoot(-7.5f, 13f, stateTime * 11f + (float)Math.PI, 5.5f, 4.5f);
                    p.LegBL = StepFoot(8.5f, -11f, stateTime * 11f + (float)Math.PI, 5.0f, 4.0f);
                    p.LegBR = StepFoot(-8.5f, -11f, stateTime * 11f, 5.0f, 4.0f);

                    p.TailLift = 1.25f;
                    p.TailCurlUp = 0.72f;
                    p.TailWave = 0.62f;
                    p.TailPhase = stateTime * 10f;
                    p.EyeHappy = 1f;
                    p.FxHearts = (float)Math.Sin(u * (float)Math.PI);
                    p.FxPurr = (float)Math.Sin(u * (float)Math.PI);
                    break;
                }

                case CatState.LickTreat:
                {
                    float bob = (float)Math.Sin(stateTime * 15f);
                    float happyCycle = (float)Math.Sin(stateTime * 3.8f);
                    p.PelvisY = 18.0f;
                    p.PelvisZ = -12.0f;
                    p.ChestY = 25.0f + bob * 0.55f;
                    p.ChestZ = 13.5f;
                    p.HeadY = 42.5f + bob * 1.1f;
                    p.HeadZ = 21.5f;
                    p.HeadPitch = 0.24f + bob * 0.08f;
                    p.HeadRoll = (float)Math.Sin(stateTime * 7.5f) * 0.12f;

                    // Front paws gently lifted near chest as if holding the treat stick
                    p.LegFL = new LegPose(6.8f, 9.5f + bob * 0.9f, 16.5f, 0.45f);
                    p.LegFR = new LegPose(-6.8f, 9.5f - bob * 0.9f, 16.5f, 0.45f);
                    p.LegBL = new LegPose(8.5f, 0f, -12.5f, 0.25f);
                    p.LegBR = new LegPose(-8.5f, 0f, -12.5f, 0.25f);

                    p.EarLPitch = 0.16f;
                    p.EarRPitch = 0.16f;
                    p.EarLSplay = -0.05f;
                    p.EarRSplay = -0.05f;

                    p.TailLift = 1.05f;
                    p.TailCurlUp = 0.55f;
                    p.TailWave = 0.52f;
                    p.TailPhase = stateTime * 9.5f;

                    p.MouthOpen = 0.55f + 0.25f * bob;
                    p.TongueOut = 0.72f + 0.28f * bob;
                    if (happyCycle > 0.05f)
                    {
                        p.EyeHappy = 1f;
                        p.EyeOpen = 0.35f;
                    }
                    else
                    {
                        p.EyeHappy = 0f;
                        p.EyeOpen = 1f;
                    }
                    p.FxHearts = 0.85f;
                    break;
                }

                case CatState.SpinAndFall:
                {
                    float u = Clamp(stateTime / 2.8f, 0f, 1f);
                    p.EyeDizzy = 1f;
                    p.FxStars = SmoothStep(0.15f, 0.35f, u) * (1f - SmoothStep(0.84f, 1f, u));
                    p.EarLPitch = -0.35f;
                    p.EarRPitch = -0.35f;
                    p.EarLSplay = 0.38f;
                    p.EarRSplay = 0.38f;

                    if (u < 0.34f)
                    {
                        float k = u / 0.34f;
                        p.RootYaw = k * (float)(Math.PI * 3.0);
                        p.RootY = (float)Math.Sin(k * (float)Math.PI) * 7f;
                        p.HeadRoll = (float)Math.Sin(k * 18f) * 0.32f;
                        p.TailLift = 0.6f;
                        p.TailSide = 0.8f;
                        p.TailWave = 0.9f;
                        p.TailPhase = stateTime * 22f;
                    }
                    else if (u < 0.50f)
                    {
                        float k = SmoothStep(0.34f, 0.50f, u);
                        p.RootYaw = (float)(Math.PI * 3.0) + k * 0.6f;
                        p.RootRoll = k * (float)Math.PI;
                        p.RootY = (float)Math.Sin(k * (float)Math.PI) * 14f - k * 8f;
                        p.PivotY = 20f;
                        p.LegFL = new LegPose(11f, 6f + k * 10f, 16f, 0f);
                        p.LegFR = new LegPose(-11f, 6f + k * 10f, 16f, 0f);
                        p.LegBL = new LegPose(11f, 6f + k * 8f, -15f, 0f);
                        p.LegBR = new LegPose(-11f, 6f + k * 8f, -15f, 0f);
                        p.TailLift = 0.4f;
                    }
                    else if (u < 0.82f)
                    {
                        float kick = stateTime * 11f;
                        float settle = (u < 0.57f) ? (float)Math.Sin((u - 0.50f) / 0.07f * (float)Math.PI) * 0.16f : 0f;
                        // Side-profile upside-down tumble so head + dizzy spiral eyes + kicking paws + outstretched tail all read clearly!
                        p.RootYaw = (float)(Math.PI * 2.0) - 1.05f;
                        p.RootRoll = (float)Math.PI + (float)Math.Sin(stateTime * 5f) * 0.10f;
                        p.RootY = -2.5f;
                        p.PivotY = 19f;
                        p.Squash = 1f - settle;
                        p.HeadYaw = 0.65f;
                        p.HeadPitch = 0.12f;
                        p.LegFL = new LegPose(10f, 3f + (float)Math.Sin(kick) * 5.0f, 15f, 0.25f);
                        p.LegFR = new LegPose(-10f, 3f + (float)Math.Cos(kick) * 5.0f, 15f, 0.25f);
                        p.LegBL = new LegPose(10f, 2f + (float)Math.Cos(kick * 0.9f) * 4.5f, -14f, 0.3f);
                        p.LegBR = new LegPose(-10f, 2f + (float)Math.Sin(kick * 0.9f) * 4.5f, -14f, 0.3f);
                        p.TailLift = -0.15f;
                        p.TailCurlUp = -0.10f;
                        p.TailWave = 0.35f;
                        p.TailPhase = kick;
                        p.ShadowScale = 1.25f;
                    }
                    else
                    {
                        float k = SmoothStep(0.82f, 1.0f, u);
                        p.RootYaw = (float)(Math.PI * 3.0) + 0.6f * (1f - k);
                        p.RootRoll = (float)Math.PI + k * (float)Math.PI;
                        p.RootY = -7.5f * (1f - k) + (float)Math.Sin(k * (float)Math.PI) * 9f;
                        p.PivotY = 20f;
                        p.EyeDizzy = 1f - k;
                    }
                    break;
                }

                case CatState.Drag:
                {
                    float pulse = 0.85f + 0.15f * (float)Math.Sin(globalTime * 4.5f);
                    float k = Math.Max(0.25f, pulse);
                    p.PelvisY = 22f + k * 8.5f;
                    p.PelvisZ = -15f - k * 3f;
                    p.ChestY = 24f - k * 10.5f;
                    p.ChestZ = 12f + k * 6f;
                    p.HeadY = 44f - k * 14f;
                    p.HeadZ = 20f + k * 8f;
                    p.HeadPitch = -0.22f * k;
                    p.LegFL = new LegPose(8f, 0f, 15f + k * 16f, 0f);
                    p.LegFR = new LegPose(-8f, 0f, 15f + k * 16f, 0f);
                    p.LegBL = new LegPose(9f, 0f, -16f - k * 3f, 0f);
                    p.LegBR = new LegPose(-9f, 0f, -16f - k * 3f, 0f);
                    p.TailLift = 1.25f;
                    p.TailCurlUp = 0.65f;
                    p.TailWave = 0.35f;
                    p.TailPhase = globalTime * 3.5f;
                    p.ShadowScale = 1.15f;
                    break;
                }

                case CatState.Stretch:
                {
                    // Expressive feline yawn + sleepy bow-stretch (clear telegraph before strolling off to rest!)
                    float u = Clamp(stateTime / 1.50f, 0f, 1f);
                    float s = (float)Math.Pow(Math.Max(0f, Math.Sin(u * (float)Math.PI)), 0.82);
                    float yawn = (u > 0.16f && u < 0.78f)
                        ? (float)Math.Sin(((u - 0.16f) / 0.62f) * (float)Math.PI)
                        : 0f;

                    p.PelvisY = 22f + s * 9.5f;
                    p.PelvisZ = -14.5f - s * 3.2f;
                    p.ChestY = 24f - s * 11.0f;
                    p.ChestZ = 11.5f + s * 6.5f;
                    p.HeadY = 44f - s * 13.5f + yawn * 2.2f;
                    p.HeadZ = 19.5f + s * 8.0f;
                    p.HeadPitch = -0.26f * s - yawn * 0.16f;
                    p.HeadRoll = 0.08f * (float)Math.Sin(u * (float)Math.PI);
                    p.EarLPitch = -0.18f * s;
                    p.EarRPitch = -0.18f * s;
                    p.EarLSplay = 0.24f * s;
                    p.EarRSplay = 0.24f * s;
                    p.LegFL = new LegPose(8f, 0f, 15f + s * 16.5f, 0f);
                    p.LegFR = new LegPose(-8f, 0f, 15f + s * 16.5f, 0f);
                    p.LegBL = new LegPose(9f, 0f, -15.5f - s * 3.5f, 0f);
                    p.LegBR = new LegPose(-9f, 0f, -15.5f - s * 3.5f, 0f);
                    p.TailLift = 1.15f + s * 0.25f;
                    p.TailCurlUp = 0.85f;
                    p.TailWave = 0.28f;
                    p.TailPhase = globalTime * 3.0f;
                    p.EyeOpen = Clamp(1f - s * 0.90f, 0.05f, 1f);
                    p.EyeHappy = s * 0.88f;
                    p.MouthOpen = Clamp(yawn * 0.95f, 0f, 1f);
                    p.ShadowScale = 1.16f;
                    break;
                }

                case CatState.Meow:
                {
                    float u = Clamp(stateTime / 1.1f, 0f, 1f);
                    float call = (float)Math.Sin(Math.Min(1f, u * 1.25f) * (float)Math.PI);
                    p.PelvisY = 14.5f;
                    p.PelvisZ = -10f;
                    p.ChestY = 30.5f + call * 3.5f;
                    p.ChestZ = 6f;
                    p.HeadY = 51.5f + call * 4.5f;
                    p.HeadZ = 11f;
                    p.HeadPitch = -0.34f * call;
                    p.EarLPitch = 0.25f * call;
                    p.EarRPitch = 0.25f * call;
                    p.LegFL = new LegPose(6.5f, 0f, 13.5f, 0f);
                    p.LegFR = new LegPose(-6.5f, 0f, 13.5f, 0f);
                    p.LegBL = new LegPose(10f, 0f, -7f, 0.8f);
                    p.LegBR = new LegPose(-10f, 0f, -7f, 0.8f);
                    p.TailLift = 0.95f;
                    p.TailSide = 0.42f;
                    p.TailCurlUp = 0.75f;
                    p.TailCurlSide = 1.05f;
                    p.TailWave = 0.48f;
                    p.TailPhase = globalTime * 7f;
                    p.MouthOpen = Clamp(call * 1.15f, 0f, 1f);
                    p.FxMeow = showMeowBubble ? Clamp(call * 1.3f, 0f, 1f) : 0f;
                    break;
                }

                case CatState.Roll:
                {
                    // Compact tight 3D fuzzball rolling forward/backward with scroll!
                    float rad = rollAngleDeg * (float)Math.PI / 180f;
                    p.PivotY = 22f;
                    p.RootPitch = rad;
                    p.RootY = 3.0f + Math.Abs((float)Math.Sin(rad)) * 2.5f;
                    p.PelvisY = 19f; p.PelvisZ = -6f;
                    p.ChestY = 21f;  p.ChestZ = 4f;
                    p.HeadY = 28f;   p.HeadZ = 10f;
                    p.HeadPitch = 0.25f;
                    p.EarLPitch = -0.58f;
                    p.EarRPitch = -0.58f;
                    p.LegFL = new LegPose(6.5f, 12f, 8f, 0.95f);
                    p.LegFR = new LegPose(-6.5f, 12f, 8f, 0.95f);
                    p.LegBL = new LegPose(7.0f, 12f, -6f, 0.95f);
                    p.LegBR = new LegPose(-7.0f, 12f, -6f, 0.95f);
                    p.TailLift = 0.95f;
                    p.TailSide = 1.25f;
                    p.TailCurlUp = 2.4f;
                    p.TailCurlSide = 1.6f;
                    p.TailGround = 0f;
                    p.ShadowScale = 0.84f;
                    break;
                }

                case CatState.Typing:
                {
                    bool turbo = (typingCombo >= 20);
                    float cycle = turbo ? 0.17f : 0.22f;
                    float u = Clamp(stateTime / cycle, 0f, 1f);
                    float strike = (float)Math.Sin(Math.Min(1f, u * (turbo ? 1.85f : 1.6f)) * (float)Math.PI);
                    p.PelvisY = 14.5f;
                    p.PelvisZ = -10f;
                    p.ChestY = 29f;
                    p.ChestZ = 7.5f;
                    p.HeadY = 48.5f;
                    p.HeadZ = 14f;
                    p.HeadYaw = Clamp(lookX * 0.62f, -0.66f, 0.66f);
                    p.HeadPitch = Clamp(0.08f + lookY * 0.32f, -0.24f, 0.38f);
                    p.LegBL = new LegPose(10f, 0f, -7f, 0.8f);
                    p.LegBR = new LegPose(-10f, 0f, -7f, 0.8f);

                    if (typingHand == 2)
                    {
                        // Enter both-paws stamp: crisp wind-up lift -> firm slam (0.22..0.58) -> bouncy mochi squash rebound!
                        float su = Clamp(stateTime / 0.36f, 0f, 1f);
                        float lift = 0f;
                        float slam = 0f;
                        float squashAmt = 0f;
                        if (su < 0.22f)
                        {
                            float w = su / 0.22f;
                            lift = SmoothStep(0f, 1f, w);
                            p.RootY = lift * 9.5f;
                            p.HeadPitch -= lift * 0.16f;
                        }
                        else if (su < 0.58f)
                        {
                            float w = (su - 0.22f) / 0.36f;
                            float drop = 1f - w * w;
                            slam = (float)Math.Sin(w * (float)Math.PI);
                            p.RootY = drop * 6.0f - slam * 2.2f;
                            squashAmt = (w > 0.35f) ? (float)Math.Sin(((w - 0.35f) / 0.65f) * (float)Math.PI) : 0f;
                            p.HeadPitch += w * 0.18f;
                        }
                        else
                        {
                            float w = (su - 0.58f) / 0.42f;
                            float reb = (float)Math.Sin(w * (float)Math.PI * 1.5) * (1f - w);
                            p.RootY = Math.Max(0f, reb * 3.0f);
                            squashAmt = Math.Max(0f, -reb * 0.55f);
                        }
                        p.Squash = Clamp(1f - squashAmt * 0.16f + lift * 0.08f, 0.82f, 1.12f);
                        p.HeadSquash = Math.Max(p.HeadSquash, squashAmt * 0.28f);
                        p.EarLPitch = Math.Max(p.EarLPitch, 0.18f * (lift + slam * 0.6f));
                        p.EarRPitch = Math.Max(p.EarRPitch, 0.18f * (lift + slam * 0.6f));
                        p.EyeHappy = 1f;
                        p.FxStars = (slam > 0.1f ? slam : lift * 0.5f) * 0.85f;
                        float pawY = 6f + lift * 28f + slam * 8f - squashAmt * 6f;
                        float pawZ = 22f + lift * 6f + slam * 9f;
                        p.LegFL = new LegPose(10f, pawY, pawZ, 0f);
                        p.LegFR = new LegPose(-10f, pawY, pawZ, 0f);
                        float imp = (su >= 0.32f && su <= 0.72f) ? (float)Math.Sin(((su - 0.32f) / 0.40f) * (float)Math.PI) : 0f;
                        p.FxImpactL = Math.Max(p.FxImpactL, imp);
                        p.FxImpactR = Math.Max(p.FxImpactR, imp);
                    }
                    else if (typingHand == 3)
                    {
                        float scr = (float)Math.Sin(globalTime * (turbo ? 50f : 42f));
                        p.HeadRoll = scr * 0.14f;
                        p.LegFL = new LegPose(9.5f, 14f + scr * (turbo ? 12f : 10f), 24f, 0f);
                        p.LegFR = new LegPose(-9.5f, 14f - scr * (turbo ? 12f : 10f), 24f, 0f);
                    }
                    else
                    {
                        bool leftTap = (typingHand == 0);
                        float amp = turbo ? 23f : 20f;
                        p.HeadRoll = (leftTap ? -0.10f : 0.10f) * strike * (turbo ? 1.18f : 1f);
                        if (turbo)
                        {
                            p.HeadPitch += strike * 0.10f;
                            p.EarLPitch = Math.Max(p.EarLPitch, 0.22f);
                            p.EarRPitch = Math.Max(p.EarRPitch, 0.22f);
                        }
                        p.LegFL = leftTap
                            ? new LegPose(8.5f, 6f + strike * amp, 20f + strike * 9f, 0f)
                            : new LegPose(8.5f, 3f, 17f, 0f);
                        p.LegFR = !leftTap
                            ? new LegPose(-8.5f, 6f + strike * amp, 20f + strike * 9f, 0f)
                            : new LegPose(-8.5f, 3f, 17f, 0f);
                        if (leftTap) p.FxImpactL = strike * (turbo ? 1.0f : 0.85f); else p.FxImpactR = strike * (turbo ? 1.0f : 0.85f);
                    }

                    if (turbo)
                    {
                        p.FxTurbo = Clamp((typingCombo - 19f) / 14f, 0.48f, 1.0f);
                    }
                    if (typingCombo >= 8)
                    {
                        p.FxHearts = Math.Min(0.85f, (typingCombo - 7) * 0.15f);
                    }
                    p.TailLift = 0.65f;
                    p.TailSide = 0.75f;
                    p.TailCurlUp = 0.45f;
                    p.TailCurlSide = 1.65f;
                    p.TailWave = turbo ? 0.62f : 0.42f;
                    p.TailPhase = globalTime * (turbo ? 12.0f : 8.5f);
                    break;
                }

                case CatState.Tired:
                {
                    // Flopped-down low-belly sploot panting & catching breath while still lazily eyeing the cursor!
                    float pant = (float)Math.Sin(globalTime * 8.5f);
                    p.PelvisY = 12.0f + pant * 0.65f;
                    p.PelvisZ = -12.0f;
                    p.ChestY = 15.0f + pant * 1.65f;
                    p.ChestZ = 9.0f;
                    p.HeadY = 26.5f + pant * 1.15f;
                    p.HeadZ = 21.5f;
                    p.HeadYaw = Clamp(lookX * 0.48f, -0.52f, 0.52f);
                    p.HeadPitch = Clamp(0.18f + lookY * 0.22f - pant * 0.05f, -0.10f, 0.42f);
                    p.HeadRoll = 0.08f * (float)Math.Sin(globalTime * 2.1f);
                    p.EarLPitch = -0.26f;
                    p.EarRPitch = -0.26f;
                    p.EarLSplay = 0.26f;
                    p.EarRSplay = 0.26f;
                    p.LegFL = new LegPose(8.5f, 0f, 22.0f, 0.15f);
                    p.LegFR = new LegPose(-8.5f, 0f, 22.0f, 0.15f);
                    p.LegBL = new LegPose(10.5f, 0f, -10.5f, 0.90f);
                    p.LegBR = new LegPose(-10.5f, 0f, -10.5f, 0.90f);
                    p.TailLift = -0.32f;
                    p.TailSide = 1.02f;
                    p.TailCurlUp = 0.05f;
                    p.TailCurlSide = 2.60f;
                    p.TailWave = 0.12f;
                    p.TailPhase = globalTime * 2.0f;
                    p.EyeOpen = 0.44f;
                    p.MouthOpen = 0.34f + Math.Max(0f, pant) * 0.42f;
                    p.FxSweat = 1f;
                    p.ShadowScale = 1.15f;
                    break;
                }

                case CatState.PounceCrouch:
                {
                    // Iconic cat pre-pounce crouch: chest & chin pressed low, butt raised high & wiggling fast,
                    // tail swishing low behind, hind paws treading for traction, wide locked-on hunter eyes!
                    float u = Clamp(stateTime / 0.85f, 0f, 1f);
                    float wigPhase = stateTime * 23f + stateTime * stateTime * 11f;
                    float wigAmp = SmoothStep(0.06f, 0.24f, u) * (1f - 0.30f * SmoothStep(0.88f, 1.0f, u));
                    float wig = (float)Math.Sin(wigPhase) * wigAmp;
                    float coil = SmoothStep(0.82f, 1.0f, u);

                    p.RootY = -coil * 2.2f;
                    p.Squash = 1f - coil * 0.13f;

                    // High wiggling haunches, super-low stealth chest
                    p.PelvisX = wig * 5.8f;
                    p.PelvisY = 27.5f + u * 3.0f - coil * 2.5f;
                    p.PelvisZ = -15.5f - coil * 1.8f;
                    p.PelvisRoll = wig * 0.28f;

                    p.ChestX = -wig * 0.9f;
                    p.ChestY = 13.8f - coil * 1.5f;
                    p.ChestZ = 15.2f + coil * 1.2f;
                    p.ChestRoll = -wig * 0.08f;

                    // Chin tucked near ground, head steady like a gimbal locked on the yarn ball
                    p.HeadX = 0f;
                    p.HeadY = 26.8f - coil * 1.6f;
                    p.HeadZ = 25.0f + coil * 1.4f;
                    p.HeadYaw = Clamp(lookX * 0.30f, -0.32f, 0.32f);
                    p.HeadPitch = Clamp(-0.20f + lookY * 0.20f, -0.34f, 0.12f);
                    p.HeadRoll = -wig * 0.05f;

                    // Focused predator ears angled forward/low
                    p.EarLPitch = -0.22f - coil * 0.12f;
                    p.EarRPitch = -0.22f - coil * 0.12f;
                    p.EarLSplay = 0.24f;
                    p.EarRSplay = 0.24f;

                    // Front paws planted wide & forward; hind paws doing tiny alternating traction shuffles
                    p.LegFL = new LegPose(9.4f, 0f, 22.0f, 0.10f);
                    p.LegFR = new LegPose(-9.4f, 0f, 22.0f, 0.10f);
                    p.LegBL = new LegPose(9.0f + wig * 1.6f, Math.Max(0f, wig) * 2.4f, -15.0f, 0.25f);
                    p.LegBR = new LegPose(-9.0f + wig * 1.6f, Math.Max(0f, -wig) * 2.4f, -15.0f, 0.25f);

                    // Tail held low and twitching briskly side-to-side
                    p.TailLift = 0.22f + u * 0.14f;
                    p.TailSide = wig * 1.25f;
                    p.TailCurlUp = 0.26f;
                    p.TailCurlSide = wig * 0.85f;
                    p.TailWave = 0.95f;
                    p.TailPhase = stateTime * 16f;
                    p.EyeOpen = 1f; // zero blinking when locked on target!
                    p.ShadowScale = 1.18f;
                    break;
                }

                case CatState.PounceLeap:
                {
                    // Full parabolic mid-air cat pounce: spring off hind legs -> stretched superman glide -> paws-first catch!
                    float u = Clamp(stateTime / 0.42f, 0f, 1f);
                    float arc = (float)Math.Sin(u * (float)Math.PI);
                    float launch = 1f - SmoothStep(0.0f, 0.42f, u);
                    float land = SmoothStep(0.62f, 1.0f, u);
                    float impact = SmoothStep(0.84f, 0.98f, u);

                    p.RootY = arc * 25.0f;
                    p.RootPitch = -launch * 0.34f + land * 0.28f;
                    p.Squash = 1f + arc * 0.15f - impact * 0.16f;

                    p.PelvisY = 23.0f + arc * 2.5f;
                    p.PelvisZ = -16.5f - arc * 2.5f;
                    p.ChestY = 25.0f + arc * 3.0f - land * 4.0f;
                    p.ChestZ = 14.5f + arc * 3.0f;

                    p.HeadY = 41.5f + arc * 2.5f - land * 5.0f;
                    p.HeadZ = 25.5f + arc * 3.0f;
                    p.HeadYaw = Clamp(lookX * 0.22f, -0.24f, 0.24f);
                    p.HeadPitch = 0.10f + land * 0.14f;

                    p.EarLPitch = -0.46f;
                    p.EarRPitch = -0.46f;
                    p.EarLSplay = 0.24f;
                    p.EarRSplay = 0.24f;

                    // Front paws reach far forward to grab the yarn ball; hind legs trail straight back then tuck for landing
                    p.LegFL = new LegPose(10.2f, 3.0f + arc * 10.5f, 23.0f + arc * 11.5f, 0f);
                    p.LegFR = new LegPose(-10.2f, 3.0f + arc * 10.5f, 23.0f + arc * 11.5f, 0f);
                    p.LegBL = new LegPose(8.8f, arc * 8.5f, -17.0f - arc * 10.5f + land * 6.0f, 0.15f);
                    p.LegBR = new LegPose(-8.8f, arc * 8.5f, -17.0f - arc * 10.5f + land * 6.0f, 0.15f);

                    // Tail streams out behind like a rudder
                    p.TailLift = 0.38f + arc * 0.26f;
                    p.TailCurlUp = 0.12f;
                    p.TailWave = 0.55f;
                    p.TailPhase = stateTime * 13f;
                    p.TailGround = 0f;

                    p.EyeOpen = 1f;
                    p.FxImpactL = impact;
                    p.FxImpactR = impact;
                    p.ShadowScale = 1.0f - arc * 0.36f;
                    p.ShadowAlpha = 1.0f - arc * 0.40f;
                    break;
                }

                case CatState.Carried:
                {
                    // Picked up by the scruff of the neck! Long dangling noodle kitten swaying like a pendulum,
                    // kicking hind paws gently in mid-air with wide surprised eyes looking up at the cursor!
                    float sw = Clamp(carrySwing, -1f, 1f);
                    float kick = globalTime * 9.5f;
                    float swayRoll = sw * 0.48f + (float)Math.Sin(globalTime * 3.8f) * 0.05f;

                    p.PivotY = 48f; // swing pivots right around the scruff / neck!
                    p.RootY = 2.0f;
                    p.RootRoll = swayRoll;
                    p.RootPitch = -0.10f;
                    p.Squash = 1.14f; // stretched vertically while dangling!

                    // Elongated dangling vertical torso
                    p.PelvisX = -sw * 4.5f;
                    p.PelvisY = 12.0f;
                    p.PelvisZ = -4.5f;
                    p.ChestX = -sw * 1.2f;
                    p.ChestY = 33.5f;
                    p.ChestZ = 2.0f;
                    p.HeadX = 0f;
                    p.HeadY = 49.5f;
                    p.HeadZ = 9.0f;
                    p.HeadYaw = Clamp(lookX * 0.35f, -0.35f, 0.35f);
                    float carryPitchT = Clamp((lookY - 0.12f) / 0.6f, 0f, 1f);
                    p.HeadPitch = -0.18f + (0.26f - (-0.18f)) * carryPitchT; // smoothly look down when hovering over magnetic ledge
                    p.HeadRoll = -sw * 0.20f;

                    // Classic scruff-reflex flattened/tucked ears
                    p.EarLPitch = -0.30f;
                    p.EarRPitch = -0.30f;
                    p.EarLSplay = 0.28f;
                    p.EarRSplay = 0.28f;

                    // Front paws curled up awkwardly near chest, hind legs dangling straight down with gentle paddling!
                    p.LegFL = new LegPose(9.2f - sw * 1.5f, 16.5f + (float)Math.Sin(kick) * 2.2f, 13.5f, 0.35f);
                    p.LegFR = new LegPose(-9.2f - sw * 1.5f, 16.5f - (float)Math.Sin(kick) * 2.2f, 13.5f, 0.35f);
                    p.LegBL = new LegPose(7.8f - sw * 6.5f, -4.5f + (float)Math.Sin(kick * 1.1f) * 3.0f, -2.5f, 0.10f);
                    p.LegBR = new LegPose(-7.8f - sw * 6.5f, -4.5f - (float)Math.Sin(kick * 1.1f) * 3.0f, -2.5f, 0.10f);

                    // Tail hangs down limp and trails behind the pendulum swing
                    p.TailLift = -1.15f;
                    p.TailSide = -sw * 0.85f;
                    p.TailCurlUp = 0.20f;
                    p.TailCurlSide = -sw * 0.55f;
                    p.TailWave = 0.25f;
                    p.TailPhase = globalTime * 6.5f;
                    p.TailGround = 0f;

                    p.EyeOpen = 1f;
                    p.ShadowAlpha = 0.08f; // high up in the air -> faint shadow
                    p.ShadowScale = 0.55f;
                    break;
                }

                case CatState.Falling:
                {
                    // Mid-air free-fall righting reflex: four paws spread & reaching downward to catch the landing ledge!
                    float flail = globalTime * 15f;
                    p.RootPitch = 0.16f;
                    p.Squash = 1.09f;
                    p.PelvisY = 23.0f;
                    p.PelvisZ = -13.0f;
                    p.ChestY = 25.0f;
                    p.ChestZ = 11.5f;
                    p.HeadY = 44.0f;
                    p.HeadZ = 18.5f;
                    p.HeadPitch = 0.24f; // looking down at landing spot
                    p.EarLPitch = -0.35f;
                    p.EarRPitch = -0.35f;
                    p.EarLSplay = 0.30f;
                    p.EarRSplay = 0.30f;

                    p.LegFL = new LegPose(11.5f, -3.0f + (float)Math.Sin(flail) * 2.0f, 16.5f, 0f);
                    p.LegFR = new LegPose(-11.5f, -3.0f - (float)Math.Sin(flail) * 2.0f, 16.5f, 0f);
                    p.LegBL = new LegPose(11.0f, -3.5f - (float)Math.Cos(flail) * 2.0f, -15.5f, 0f);
                    p.LegBR = new LegPose(-11.0f, -3.5f + (float)Math.Cos(flail) * 2.0f, -15.5f, 0f);

                    p.TailLift = 1.15f;
                    p.TailCurlUp = 0.15f;
                    p.TailWave = 0.65f;
                    p.TailPhase = flail;
                    p.TailGround = 0f;
                    p.EyeOpen = 1f;
                    p.ShadowAlpha = 0.18f;
                    p.ShadowScale = 0.65f;
                    break;
                }

                case CatState.FlingAirborne:
                {
                    float flail = globalTime * 36.0f;
                    float sL = (float)Math.Sin(flail);
                    float sR = (float)Math.Sin(flail + (float)Math.PI);
                    p.RootY = 8.0f;
                    p.RootPitch = (float)Math.Sin(flail * 0.5f) * 0.14f;
                    p.RootRoll = (float)Math.Cos(flail * 0.4f) * 0.10f;
                    p.PelvisY = 20.5f; p.PelvisZ = -12.5f;
                    p.ChestY = 23.5f;  p.ChestZ = 10.5f;
                    p.HeadY = 43.0f;   p.HeadZ = 18.0f;
                    p.HeadYaw = (float)Math.Sin(flail * 0.35f) * 0.16f;
                    p.HeadPitch = -0.14f;
                    p.EarLPitch = -0.58f; p.EarRPitch = -0.58f;
                    p.EarLSplay = 0.66f;  p.EarRSplay = 0.66f;
                    p.LegFL = new LegPose(9.8f, 6.0f + Math.Max(0f, sL) * 14.0f, 15.5f + sL * 7.5f, 0.25f);
                    p.LegFR = new LegPose(-9.8f, 6.0f + Math.Max(0f, sR) * 14.0f, 15.5f + sR * 7.5f, 0.25f);
                    p.LegBL = new LegPose(9.8f, 5.5f + Math.Max(0f, sR) * 13.0f, -14.5f + sR * 7.5f, 0.25f);
                    p.LegBR = new LegPose(-9.8f, 5.5f + Math.Max(0f, sL) * 13.0f, -14.5f + sL * 7.5f, 0.25f);
                    p.TailLift = 1.25f;
                    p.TailCurlUp = 0.22f;
                    p.TailWave = 0.68f;
                    p.TailPhase = globalTime * 34f;
                    p.TailGround = 0f;
                    p.EyeOpen = 1.22f;
                    p.MouthOpen = 0.65f;
                    p.ShadowAlpha = 0.14f;
                    p.ShadowScale = 0.58f;
                    break;
                }

                case CatState.FlingLandCrouch:
                {
                    float tremor = (float)Math.Sin(globalTime * 32.0f) * 0.16f;
                    p.PelvisY = 17.5f; p.PelvisZ = -13.0f;
                    p.ChestY = 18.5f;  p.ChestZ = 10.5f;
                    p.HeadY = 34.5f;   p.HeadZ = 18.5f;
                    p.Squash = 0.84f;
                    p.HeadYaw = Clamp(lookX * 0.65f, -0.60f, 0.60f);
                    p.HeadPitch = Clamp(-0.20f + lookY * 0.30f, -0.45f, 0.22f);
                    p.EarLPitch = -0.62f; p.EarRPitch = -0.62f;
                    p.EarLSplay = 0.68f;  p.EarRSplay = 0.68f;
                    p.LegFL = new LegPose(9.4f, 0f, 14.8f, 0.08f);
                    p.LegFR = new LegPose(-9.4f, 0f, 14.8f, 0.08f);
                    p.LegBL = new LegPose(9.6f, 0f, -12.8f, 0.18f);
                    p.LegBR = new LegPose(-9.6f, 0f, -12.8f, 0.18f);
                    p.TailLift = 1.18f;
                    p.TailCurlUp = 0.25f;
                    p.TailSide = tremor;
                    p.TailWave = 0.42f;
                    p.TailPhase = globalTime * 28f;
                    p.TailGround = 0f;
                    p.EyeOpen = 1.15f;
                    p.MouthOpen = 0.20f;
                    p.FxAngry = 0.78f;
                    p.ShadowScale = 1.08f;
                    break;
                }

                case CatState.FlingAngryDash:
                {
                    float ph = walkPhase * 1.38f;
                    float bnd = (float)Math.Sin(ph);
                    p.RootY = Math.Abs(bnd) * 3.8f;
                    p.RootPitch = 0.12f - bnd * 0.12f;
                    p.PelvisY = 18.5f - bnd * 2.2f; p.PelvisZ = -13.5f;
                    p.ChestY = 20.0f + bnd * 2.6f;  p.ChestZ = 12.2f;
                    p.HeadY = 36.5f + bnd * 1.8f;   p.HeadZ = 20.5f;
                    p.Squash = 0.90f;
                    p.HeadPitch = 0.08f;
                    p.HeadYaw = Clamp(lookX * 0.35f, -0.35f, 0.35f);
                    p.EarLPitch = -0.60f; p.EarRPitch = -0.60f;
                    p.EarLSplay = 0.65f;  p.EarRSplay = 0.65f;
                    p.LegFL = StepFoot(8.4f, 15.6f, ph, 16.8f, 11.4f);
                    p.LegFR = StepFoot(-8.4f, 15.6f, ph + 0.36f, 16.8f, 11.4f);
                    p.LegBL = StepFoot(8.8f, -15.4f, ph + (float)Math.PI, 17.2f, 11.6f);
                    p.LegBR = StepFoot(-8.8f, -15.4f, ph + (float)Math.PI + 0.36f, 17.2f, 11.6f);
                    p.TailLift = 0.42f;
                    p.TailCurlUp = 0.12f;
                    p.TailWave = 0.52f;
                    p.TailPhase = globalTime * 30f;
                    p.TailGround = 0f;
                    p.EyeOpen = 1.16f;
                    p.MouthOpen = 0.30f;
                    p.FxAngry = 0.88f;
                    p.ShadowScale = 1.02f;
                    break;
                }

                case CatState.FlingBite:
                {
                    float u = Clamp(stateTime / 0.42f, 0f, 1f);
                    float chomp;
                    if (u < 0.45f)
                        chomp = 0.96f;
                    else if (u < 0.72f)
                        chomp = 0.96f - SmoothStep(0.45f, 0.65f, u) * 0.78f;
                    else
                        chomp = 0.18f + SmoothStep(0.72f, 0.92f, u) * 0.24f;
                    float shake = (float)Math.Sin(stateTime * 28.0f);
                    float biteImpact = (u >= 0.46f && u <= 0.76f) ? 0.85f : 0f;

                    p.RootY = (1f - u) * 3.5f;
                    p.RootPitch = 0.14f;
                    p.PelvisY = 18.0f; p.PelvisZ = -12.5f;
                    p.ChestY = 23.0f;  p.ChestZ = 12.0f;
                    p.HeadY = 40.5f;   p.HeadZ = 21.5f;
                    p.HeadYaw = shake * 0.26f;
                    p.HeadPitch = 0.18f;
                    p.HeadRoll = shake * 0.18f;
                    p.EarLPitch = -0.62f; p.EarRPitch = -0.62f;
                    p.EarLSplay = 0.68f;  p.EarRSplay = 0.68f;
                    p.LegFL = new LegPose(4.5f, 10f, 17f, 0.35f);
                    p.LegFR = new LegPose(-4.5f, 10f, 17f, 0.35f);
                    p.LegBL = new LegPose(9.0f, 0f, -13.0f, 0.15f);
                    p.LegBR = new LegPose(-9.0f, 0f, -13.0f, 0.15f);
                    p.TailLift = 1.15f;
                    p.TailCurlUp = 0.20f;
                    p.TailWave = 0.58f;
                    p.TailPhase = globalTime * 32f;
                    p.TailGround = 0f;
                    p.EyeOpen = 1.12f;
                    p.MouthOpen = chomp;
                    p.FxAngry = 1.0f;
                    p.FxImpactL = biteImpact;
                    p.FxImpactR = biteImpact;
                    break;
                }

                case CatState.WindowPeek:
                {
                    // Two-stage Cindy-Pet style taskbar / ledge perch:
                    // Stage 1 (0..3.6s): Plump 3/4 sit right on the rim with tail curled in a cozy C-loop around paws
                    // Stage 2 (3.6s+):   Sinks smoothly into a comfy taskbar loaf with haunches flush on the bar,
                    //                    front paws neatly tucked on the edge, tail dangling playfully OVER the rim
                    //                    below Y=0, and head gently tilted looking UP toward your cursor!
                    float br = (float)Math.Sin(globalTime * 2.1f);
                    float loaf = SmoothStep(3.2f, 4.6f, stateTime);

                    p.PelvisY = 14.5f - loaf * 3.8f;              // 14.5 -> 10.7 (plump round haunches resting on taskbar!)
                    p.PelvisZ = -10.5f - loaf * 2.0f;             // -10.5 -> -12.5
                    p.ChestY = 27.5f - loaf * 9.8f + br * 0.85f;  // 27.5 -> 17.7 (comfy lowered loaf chest)
                    p.ChestZ = 6.5f + loaf * 2.2f;
                    p.HeadY = 45.5f - loaf * 11.2f + br * 1.0f;   // 45.5 -> 34.3 (cozy chin-near-ledge height)
                    p.HeadZ = 14.0f + loaf * 3.0f;
                    p.Squash = 1.0f - loaf * 0.05f;

                    // Gently look UP & sideways toward the screen/cursor (never staring down into the bottom bezel!)
                    p.HeadYaw = Clamp(lookX * 0.65f, -0.68f, 0.68f);
                    p.HeadPitch = Clamp(-0.14f - loaf * 0.08f + lookY * 0.30f, -0.40f, 0.28f);
                    p.HeadRoll = Clamp(-lookX * 0.16f + (float)Math.Sin(globalTime * 1.05f) * 0.06f, -0.22f, 0.22f);

                    p.EarLPitch = -0.06f * loaf;
                    p.EarRPitch = -0.06f * loaf;
                    p.EarLSplay = 0.08f * loaf;
                    p.EarRSplay = 0.08f * loaf;

                    // Front paws neatly tucked side-by-side right on the taskbar edge; hind legs folded underneath
                    p.LegFL = new LegPose(6.0f + loaf * 0.8f, 0f, 15.0f + loaf * 1.2f, 0.12f + loaf * 0.68f);
                    p.LegFR = new LegPose(-6.0f - loaf * 0.8f, 0f, 15.0f + loaf * 1.2f, 0.12f + loaf * 0.68f);
                    p.LegBL = new LegPose(10.0f + loaf * 1.2f, 0f, -8.0f - loaf * 1.5f, 0.85f + loaf * 0.15f);
                    p.LegBR = new LegPose(-10.0f - loaf * 1.2f, 0f, -8.0f - loaf * 1.5f, 0.85f + loaf * 0.15f);

                    // Stage 1: tail curled forward in a visible C-loop right along the taskbar rim (like Cindy Pet left!)
                    // Stage 2: tail dangling playfully DOWN OVER the taskbar edge below Y=0 & swaying lazily (like Cindy Pet right!)
                    float sway = (float)Math.Sin(globalTime * 1.55f);
                    float sitTailLift = -0.32f;
                    float sitTailSide = -1.05f + 0.08f * sway;
                    float sitTailCurlSide = -2.80f;
                    float loafTailLift = -1.12f;
                    float loafTailSide = -0.68f + 0.36f * sway;
                    float loafTailCurlSide = -0.58f + 0.25f * (float)Math.Cos(globalTime * 1.55f);

                    p.TailLift = sitTailLift + (loafTailLift - sitTailLift) * loaf;
                    p.TailSide = sitTailSide + (loafTailSide - sitTailSide) * loaf;
                    p.TailCurlUp = 0.06f + 0.34f * loaf;
                    p.TailCurlSide = sitTailCurlSide + (loafTailCurlSide - sitTailCurlSide) * loaf;
                    p.TailWave = 0.14f + 0.24f * loaf;
                    p.TailPhase = globalTime * 2.1f;
                    p.TailGround = 1f - loaf; // Stage 1 rests along the rim; Stage 2 drapes visibly over the taskbar edge!

                    // Lazy slow blink while loafing on the taskbar
                    float loafBlink = (float)Math.Sin(globalTime * 0.72f);
                    p.EyeOpen = (loaf > 0.5f && loafBlink > 0.94f) ? 0.15f : (1.0f - loaf * 0.10f);
                    p.ShadowScale = 0.92f + loaf * 0.16f;
                    break;
                }

                case CatState.Butterfly:
                {
                    // Playful solo butterfly catch! A tiny golden butterfly flutters above in a figure-8;
                    // the cat tracks it excitedly with head tilted up and takes playful alternating swats + mini-hops!
                    float bt = globalTime * 2.5f;
                    float trackX = (float)Math.Sin(bt);
                    float trackY = (float)Math.Sin(bt * 2.0f);
                    float cycle = (globalTime % 1.65f) / 1.65f;
                    float swat = (float)Math.Sin(Clamp((cycle - 0.35f) / 0.45f, 0f, 1f) * (float)Math.PI);
                    bool rightHand = (((int)(globalTime / 1.65f)) % 2) == 1;
                    float swatL = rightHand ? 0f : swat;
                    float swatR = rightHand ? swat : 0f;

                    p.RootY = swat * 6.5f;
                    p.RootPitch = -0.10f - swat * 0.14f;
                    p.PelvisY = 15.5f;
                    p.PelvisZ = -11.0f;
                    p.ChestY = 29.0f + swat * 4.0f;
                    p.ChestZ = 6.5f + swat * 2.0f;
                    p.HeadY = 47.0f + swat * 4.5f;
                    p.HeadZ = 14.0f + swat * 1.5f;
                    p.HeadYaw = Clamp(trackX * 0.62f, -0.68f, 0.68f);
                    p.HeadPitch = Clamp(-0.34f - trackY * 0.10f - swat * 0.08f, -0.52f, -0.10f);
                    p.HeadRoll = -trackX * 0.18f;

                    p.EarLPitch = 0.25f;
                    p.EarRPitch = 0.25f;

                    // Alternating reach-up swat paws toward the fluttering butterfly!
                    p.LegFL = new LegPose(7.2f + swatL * 4.5f, swatL * 32.0f, 15.0f + swatL * 11.5f, swatL * 0.20f);
                    p.LegFR = new LegPose(-7.2f - swatR * 4.5f, swatR * 32.0f, 15.0f + swatR * 11.5f, swatR * 0.20f);
                    p.LegBL = new LegPose(9.5f, 0f, -8.5f, 0.72f);
                    p.LegBR = new LegPose(-9.5f, 0f, -8.5f, 0.72f);

                    p.TailLift = 0.85f;
                    p.TailSide = trackX * 0.55f;
                    p.TailCurlUp = 0.65f;
                    p.TailWave = 0.68f;
                    p.TailPhase = globalTime * 8.0f;
                    p.TailGround = 1f;

                    p.EyeOpen = 1.0f;
                    p.EyeLookX = Clamp(trackX * 0.9f, -1f, 1f);
                    p.EyeLookY = -0.65f;
                    p.FxButterfly = 1.0f;
                    p.ShadowScale = 0.95f - swat * 0.14f;
                    break;
                }
            }

            // Dynamic locomotion physics overlay: turn banking, head anticipation, tail counter-sway & brake crouch
            if (state == CatState.Walk || state == CatState.Run)
            {
                float sp = (state == CatState.Run) ? 1f : Clamp(moveSpeedNorm, 0f, 1f);
                float bank = Clamp(turnRate, -1f, 1f);
                if (Math.Abs(bank) > 0.01f)
                {
                    p.RootRoll += bank * (0.14f + 0.11f * sp);
                    p.ChestRoll += bank * 0.06f;
                    p.HeadYaw = Clamp(p.HeadYaw + bank * 0.34f, -0.78f, 0.78f);
                    p.HeadRoll = Clamp(p.HeadRoll + bank * 0.10f, -0.32f, 0.32f);
                    p.TailSide -= bank * 0.52f;
                }
                float acc = Clamp(accelNorm, -1f, 1f);
                if (Math.Abs(acc) > 0.01f)
                {
                    if (acc > 0f)
                    {
                        // Forward launch lean on acceleration
                        p.RootPitch += acc * 0.09f;
                        p.HeadZ += acc * 2.2f;
                        p.EarLPitch -= acc * 0.14f;
                        p.EarRPitch -= acc * 0.14f;
                    }
                    else
                    {
                        // Subtle rear weight-shift & crouch on sudden braking
                        float brk = -acc;
                        p.RootPitch -= brk * 0.12f;
                        p.RootY -= brk * 2.2f;
                        p.Squash = Clamp(p.Squash - brk * 0.07f, 0.82f, 1.22f);
                    }
                }
            }

            // Soft mochi forehead squish & nuzzle when user pets right on top of the cat's head!
            float hs = Clamp(headSquash, 0f, 1f);
            if (hs > 0.01f && state != CatState.Carried && state != CatState.Falling && state != CatState.SpinAndFall
                && state != CatState.FlingAirborne && state != CatState.FlingLandCrouch && state != CatState.FlingAngryDash && state != CatState.FlingBite)
            {
                p.HeadSquash = hs;
                p.HeadY -= hs * 3.4f;
                p.ChestY -= hs * 1.2f;
                p.EarLPitch -= hs * 0.28f;
                p.EarRPitch -= hs * 0.28f;
                p.EarLSplay += hs * 0.34f;
                p.EarRSplay += hs * 0.34f;
                p.HeadRoll += Clamp(lookX * 0.20f, -0.22f, 0.22f) * hs;
                if (hs > 0.35f) p.EyeHappy = Math.Max(p.EyeHappy, SmoothStep(0.35f, 0.85f, hs));
                if (hs > 0.45f) p.FxHearts = Math.Max(p.FxHearts, (hs - 0.45f) * 1.4f);
            }

            // Juicy touchdown squash-and-stretch bounce after dropping from a carry!
            float ls = Clamp(landSquash, 0f, 1f);
            if (ls > 0.01f)
            {
                float flat = SmoothStep(0.35f, 1.0f, ls);
                float stretch = SmoothStep(0.05f, 0.45f, ls) * (1f - flat);
                p.Squash = Clamp(p.Squash - flat * 0.28f + stretch * 0.14f, 0.72f, 1.26f);
                p.RootY -= flat * 6.0f;
                p.EarLSplay += flat * 0.22f;
                p.EarRSplay += flat * 0.22f;
            }

            // Tom & Jerry cartoon-expressive feline hard-brake slide: rear squat, torso lean-back, splayed braced front paws, airplane ears & trembling bristled tail
            if (brakeAmount > 0.001f
                && state != CatState.Carried
                && state != CatState.Falling
                && state != CatState.SpinAndFall
                && state != CatState.FlingAirborne
                && state != CatState.FlingLandCrouch
                && state != CatState.FlingAngryDash
                && state != CatState.FlingBite
                && state != CatState.Sleep
                && state != CatState.LieDown)
            {
                float b = SmoothStep(0f, 1f, Clamp(brakeAmount, 0f, 1f));
                p.PelvisY -= b * 4.8f;
                p.PelvisZ -= b * 4.2f;
                p.ChestY += b * 2.6f;
                p.ChestZ -= b * 1.4f;
                p.Squash = Clamp(p.Squash - b * 0.16f, 0.74f, 1.26f);
                p.LegFL = new LegPose(p.LegFL.X + b * 3.8f, Math.Max(0f, p.LegFL.Y * (1f - b)), p.LegFL.Z + b * 11.8f, p.LegFL.Curl * (1f - b));
                p.LegFR = new LegPose(p.LegFR.X - b * 3.8f, Math.Max(0f, p.LegFR.Y * (1f - b)), p.LegFR.Z + b * 11.8f, p.LegFR.Curl * (1f - b));
                p.LegBL = new LegPose(p.LegBL.X + b * 1.8f, Math.Max(0f, p.LegBL.Y * (1f - b)), p.LegBL.Z + b * 4.2f, Clamp(p.LegBL.Curl + b * 0.72f, 0f, 1f));
                p.LegBR = new LegPose(p.LegBR.X - b * 1.8f, Math.Max(0f, p.LegBR.Y * (1f - b)), p.LegBR.Z + b * 4.2f, Clamp(p.LegBR.Curl + b * 0.72f, 0f, 1f));
                p.HeadPitch += b * 0.22f;
                p.EarLPitch -= b * 0.42f;
                p.EarRPitch -= b * 0.42f;
                p.EarLSplay += b * 0.42f;
                p.EarRSplay += b * 0.42f;
                p.TailLift += b * 0.55f;
                p.TailCurlUp += b * 0.36f;
                p.TailSide += (float)Math.Sin(globalTime * 28.0) * b * 0.18f;
            }

            if (state != CatState.Carried && state != CatState.Falling && state != CatState.SpinAndFall)
            {
                if (squeezeAmount > 0.01f)
                {
                    // True 3D liquid mochi puddle melt (eyes stay round & cute!)
                    float sq = Clamp(squeezeAmount, 0f, 1f);
                    p.LiquidMelt = sq;
                    p.PelvisY = p.PelvisY + (7.8f - p.PelvisY) * sq;
                    p.ChestY = p.ChestY + (7.8f - p.ChestY) * sq;
                    p.HeadY = p.HeadY + (15.5f - p.HeadY) * sq;
                    p.HeadZ += 3.2f * sq;
                    p.HeadSquash = Math.Max(p.HeadSquash, sq * 0.42f);
                    p.EarLSplay += sq * 1.35f;
                    p.EarRSplay += sq * 1.35f;
                    p.EarLPitch -= sq * 0.32f;
                    p.EarRPitch -= sq * 0.32f;
                    p.EyeOpen = Math.Min(p.EyeOpen, 1.0f - sq * 0.20f);
                    p.HeadPitch += sq * 0.08f;
                    p.TailGround = 1f;
                    p.TailLift = p.TailLift + (-0.12f - p.TailLift) * sq;
                    if (state != CatState.Typing)
                    {
                        p.LegFL = new LegPose(p.LegFL.X + sq * 5.2f, p.LegFL.Y * (1f - sq), p.LegFL.Z + sq * 2.2f, p.LegFL.Curl * (1f - sq));
                        p.LegFR = new LegPose(p.LegFR.X - sq * 5.2f, p.LegFR.Y * (1f - sq), p.LegFR.Z + sq * 2.2f, p.LegFR.Curl * (1f - sq));
                    }
                    p.LegBL = new LegPose(p.LegBL.X + sq * 5.6f, p.LegBL.Y * (1f - sq), p.LegBL.Z - sq * 1.5f, p.LegBL.Curl * (1f - sq));
                    p.LegBR = new LegPose(p.LegBR.X - sq * 5.6f, p.LegBR.Y * (1f - sq), p.LegBR.Z - sq * 1.5f, p.LegBR.Curl * (1f - sq));
                }
                else if (squeezeAmount < -0.005f)
                {
                    // Native 3D jelly "duang!" overshoot rebound when window pulls away
                    p.LiquidMelt = 0f;
                    float bounce = Clamp(-squeezeAmount, 0f, 0.22f);
                    p.Squash = Clamp(p.Squash + bounce * 0.72f, 0.72f, 1.24f);
                    p.HeadY += bounce * 8.0f;
                    p.ChestY += bounce * 5.0f;
                }
            }

            if (showMeowBubble && p.FxMeow < 0.1f) p.FxMeow = 1f;
            return p;
        }

        private static LegPose StepFoot(float baseX, float baseZ, float phase, float strideZ, float liftY)
        {
            // Feline stance/swing gait: 58% steady floor push (eliminates sliding) + 42% curved paw lift & soft tuck
            float u = (phase / ((float)Math.PI * 2f)) % 1f;
            if (u < 0f) u += 1f;
            float z, y, curl;
            if (u < 0.58f)
            {
                float st = u / 0.58f;
                z = baseZ + (1f - 2f * st) * strideZ;
                y = 0f;
                curl = 0f;
            }
            else
            {
                float sw = (u - 0.58f) / 0.42f;
                float smoothSw = sw * sw * (3f - 2f * sw);
                z = baseZ + (-1f + 2f * smoothSw) * strideZ;
                float arc = (float)Math.Sin(sw * Math.PI);
                y = (float)Math.Pow(Math.Max(0f, arc), 0.85) * liftY;
                curl = arc * 0.42f;
            }
            return new LegPose(baseX, y, z, curl);
        }

        private static float EarTwitch(float t, float period, float offset)
        {
            float cyc = (t + offset) % period;
            if (cyc < 0f) cyc += period;
            if (cyc < 0.16f)
            {
                float u = cyc / 0.16f;
                return (float)Math.Sin(u * Math.PI) * 0.34f;
            }
            return 0f;
        }

        private static float Clamp(float v, float lo, float hi) { return v < lo ? lo : (v > hi ? hi : v); }

        private static float SmoothStep(float edge0, float edge1, float x)
        {
            float t = Clamp((x - edge0) / Math.Max(1e-5f, edge1 - edge0), 0f, 1f);
            return t * t * (3f - 2f * t);
        }
    }
}
