using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Runtime.InteropServices;
using System.Text;

namespace CatCursorApp
{
    // =========================================================================
    // Native Hardware Direct3D 11 GPU HLSL 3D SDF Raymarcher (Zero External DLLs)
    // - Uses built-in Windows d3d11.dll + d3dcompiler_47.dll via lean COM vtables
    // - Renders all 220x220 pixels in parallel on GPU in ~0.2-0.4 ms (~0% CPU!)
    // - Outputs B8G8R8A8_UNORM premultiplied pixels copied directly to DIBSection
    // - Automatically falls back to CPU CatSdfRenderer if hardware D3D11 unavailable
    // =========================================================================
    public enum GpuReadbackResult
    {
        Ready = 0,
        StillDrawing = 1,
        NoPending = 2,
        DeviceError = 3
    }

    public sealed unsafe class GpuSdfRenderer : IDisposable
    {
        private const uint D3D11_MAP_READ = 1u;
        private const uint D3D11_MAP_FLAG_DO_NOT_WAIT = 0x100000u;
        private const int DXGI_ERROR_WAS_STILL_DRAWING = unchecked((int)0x887A000A);
        private static readonly float[] ZeroColor = new float[4];

        private readonly int _width;
        private readonly int _height;
        private IntPtr _device;
        private IntPtr _context;
        private IntPtr _vs;
        private IntPtr _ps;
        private IntPtr _psResolve;
        private IntPtr _cbuffer;
        private IntPtr _rsScissor;
        private IntPtr _ssaaTex;
        private IntPtr _ssaaRtv;
        private IntPtr _ssaaSrv;
        private IntPtr _rtTex;
        private IntPtr _rtView;
        private const int AsyncRingSize = 3;
        private readonly IntPtr[,] _stagingTex = new IntPtr[2, AsyncRingSize]; // [slot, 3-buffer ring]
        private IntPtr _syncStagingTex; // Dedicated sync staging texture for RenderToBuffer (never disturbs async ring!)
        private bool _ready;

        private struct SlotFrameMeta
        {
            public bool HasPending;
            public CatSdfRenderer.SdfScene Scene;
            public float Cx;
            public float Cy;
            public float Scale;
            public float GroundCy;
            public float ScaleS;
            public CatSkin Skin;
            public Pose3D Pose;
            public float BaseYawDeg;
            public bool ShowBones;
            public CatAccessory Accessory;
        }
        private readonly SlotFrameMeta[,] _meta = new SlotFrameMeta[2, AsyncRingSize];
        private readonly int[] _writeIdx = new int[2];
        private readonly int[] _readIdx = new int[2];
        private readonly bool[] _slotHasEverPresented = new bool[2];
        public string InitError { get; private set; }
        public bool IsAvailable { get { return _ready; } }

        // Fixed 16-byte-aligned constant buffer layout (36 float4 = 576 bytes)
        [StructLayout(LayoutKind.Sequential, Pack = 16)]
        private struct GpuConstants
        {
            public float PelvisX, PelvisY, PelvisZ, MidX;
            public float MidY, MidZ, ChestX, ChestY;
            public float ChestZ, NeckX, NeckY, NeckZ;
            public float HeadX, HeadY, HeadZ, AccessoryId;

            public float ShLX, ShLY, ShLZ, ElLX;
            public float ElLY, ElLZ, FtLX, FtLY;
            public float FtLZ, ShRX, ShRY, ShRZ;
            public float ElRX, ElRY, ElRZ, FtRX;
            public float FtRY, FtRZ, HipLX, HipLY;
            public float HipLZ, KnLX, KnLY, KnLZ;
            public float BkLX, BkLY, BkLZ, HipRX;
            public float HipRY, HipRZ, KnRX, KnRY;
            public float KnRZ, BkRX, BkRY, BkRZ;

            public float T0X, T0Y, T0Z, T1X;
            public float T1Y, T1Z, T2X, T2Y;
            public float T2Z, T3X, T3Y, T3Z;
            public float T4X, T4Y, T4Z, T5X;
            public float T5Y, T5Z, T6X, T6Y;
            public float T6Z, EarL0X, EarL0Y, EarL0Z;
            public float EarL1X, EarL1Y, EarL1Z, EarR0X;
            public float EarR0Y, EarR0Z, EarR1X, EarR1Y;
            public float EarR1Z, BoundX, BoundY, BoundZ;

            public float HeadRX, HeadRY, HeadRZ, BoundR;
            public float HeadUX, HeadUY, HeadUZ, SkinId;
            public float HeadFX, HeadFY, HeadFZ, ScaleS;
            public float BodyRX, BodyRY, BodyRZ, InvScaleS;
            public float BodyUX, BodyUY, BodyUZ, CenterX;
            public float BodyFX, BodyFY, BodyFZ, GroundCy;

            public float EyeOpen, EyeLookX, EyeLookY, EyeHappy;
            public float EyeDizzy, EyePhase, MouthOpen, SpinnerAlpha;
            public float SpinnerPhase, ShadowAlpha, ShadowScale, OutlineWorld;
            public float AaWorld, ResW, ResH, HeadSquash;
            public float LiquidMelt, TongueOut, NightWarmth, MouthFish;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct D3D11_BUFFER_DESC
        {
            public uint ByteWidth;
            public uint Usage;
            public uint BindFlags;
            public uint CPUAccessFlags;
            public uint MiscFlags;
            public uint StructureByteStride;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct D3D11_TEXTURE2D_DESC
        {
            public uint Width;
            public uint Height;
            public uint MipLevels;
            public uint ArraySize;
            public uint Format;
            public uint SampleCount;
            public uint SampleQuality;
            public uint Usage;
            public uint BindFlags;
            public uint CPUAccessFlags;
            public uint MiscFlags;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct D3D11_VIEWPORT
        {
            public float TopLeftX, TopLeftY, Width, Height, MinDepth, MaxDepth;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct D3D11_RECT
        {
            public int Left, Top, Right, Bottom;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct D3D11_RASTERIZER_DESC
        {
            public int FillMode;
            public int CullMode;
            public int FrontCounterClockwise;
            public int DepthBias;
            public float DepthBiasClamp;
            public float SlopeScaledDepthBias;
            public int DepthClipEnable;
            public int ScissorEnable;
            public int MultisampleEnable;
            public int AntialiasedLineEnable;
        }

        [StructLayout(LayoutKind.Sequential)]
        private struct D3D11_MAPPED_SUBRESOURCE
        {
            public IntPtr pData;
            public uint RowPitch;
            public uint DepthPitch;
        }

        // COM vtable delegates (x64 stdcall)
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate uint DelRelease(IntPtr self);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate IntPtr DelBlobPtr(IntPtr self);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate UIntPtr DelBlobSize(IntPtr self);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate int DelCreateBuffer(IntPtr dev, ref D3D11_BUFFER_DESC desc, IntPtr initData, out IntPtr buf);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate int DelCreateTex2D(IntPtr dev, ref D3D11_TEXTURE2D_DESC desc, IntPtr initData, out IntPtr tex);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate int DelCreateSRV(IntPtr dev, IntPtr res, IntPtr desc, out IntPtr srv);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate int DelCreateRTV(IntPtr dev, IntPtr res, IntPtr desc, out IntPtr rtv);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate int DelCreateVS(IntPtr dev, IntPtr code, UIntPtr len, IntPtr linkage, out IntPtr vs);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate int DelCreatePS(IntPtr dev, IntPtr code, UIntPtr len, IntPtr linkage, out IntPtr ps);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate int DelCreateRasterizerState(IntPtr dev, ref D3D11_RASTERIZER_DESC desc, out IntPtr rs);

        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate void DelPSSetSRV(IntPtr ctx, uint startSlot, uint num, ref IntPtr srv);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate void DelSetPS(IntPtr ctx, IntPtr ps, IntPtr ci, uint num);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate void DelSetVS(IntPtr ctx, IntPtr vs, IntPtr ci, uint num);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate void DelDraw(IntPtr ctx, uint count, uint start);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate int DelMap(IntPtr ctx, IntPtr res, uint sub, uint mapType, uint flags, out D3D11_MAPPED_SUBRESOURCE mapped);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate void DelUnmap(IntPtr ctx, IntPtr res, uint sub);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate void DelPSSetCB(IntPtr ctx, uint startSlot, uint num, ref IntPtr cb);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate void DelIASetTopo(IntPtr ctx, uint topo);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate void DelOMSetRT(IntPtr ctx, uint num, ref IntPtr rtv, IntPtr dsv);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate void DelRSSetState(IntPtr ctx, IntPtr rs);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate void DelRSSetVP(IntPtr ctx, uint num, ref D3D11_VIEWPORT vp);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate void DelRSSetScissor(IntPtr ctx, uint num, ref D3D11_RECT rect);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate void DelCopyRes(IntPtr ctx, IntPtr dst, IntPtr src);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate void DelUpdateSub(IntPtr ctx, IntPtr dst, uint sub, IntPtr box, IntPtr src, uint rowPitch, uint depthPitch);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate void DelClearRTV(IntPtr ctx, IntPtr rtv, IntPtr rgbaPtr);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] private delegate void DelFlush(IntPtr ctx);

        [DllImport("d3d11.dll")]
        private static extern int D3D11CreateDevice(
            IntPtr pAdapter, uint DriverType, IntPtr Software, uint Flags,
            uint[] pFeatureLevels, uint FeatureLevels, uint SDKVersion,
            out IntPtr ppDevice, out uint pFeatureLevel, out IntPtr ppImmediateContext);

        [DllImport("d3dcompiler_47.dll")]
        private static extern int D3DCompile(
            byte[] pSrcData, UIntPtr SrcDataSize, string pSourceName,
            IntPtr pDefines, IntPtr pInclude, string pEntrypoint, string pTarget,
            uint Flags1, uint Flags2, out IntPtr ppCode, out IntPtr ppErrorMsgs);

        // Cached COM delegates (zero per-frame GetDelegateForFunctionPointer overhead!)
        private DelPSSetSRV _fnPSSetSRV;
        private DelSetVS _fnSetVS;
        private DelSetPS _fnSetPS;
        private DelDraw _fnDraw;
        private DelMap _fnMap;
        private DelUnmap _fnUnmap;
        private DelPSSetCB _fnPSSetCB;
        private DelIASetTopo _fnIASetTopo;
        private DelOMSetRT _fnOMSetRT;
        private DelRSSetState _fnRSSetState;
        private DelRSSetVP _fnRSSetVP;
        private DelRSSetScissor _fnRSSetScissor;
        private DelCopyRes _fnCopyRes;
        private DelUpdateSub _fnUpdateSub;
        private DelClearRTV _fnClearRTV;
        private DelFlush _fnFlush;

        private static T GetVTableFn<T>(IntPtr comObj, int slot) where T : class
        {
            IntPtr vtbl = Marshal.ReadIntPtr(comObj);
            IntPtr fnPtr = Marshal.ReadIntPtr(vtbl, slot * IntPtr.Size);
            return Marshal.GetDelegateForFunctionPointer(fnPtr, typeof(T)) as T;
        }

        private static void SafeRelease(ref IntPtr p)
        {
            if (p != IntPtr.Zero)
            {
                try { GetVTableFn<DelRelease>(p, 2)(p); } catch { }
                p = IntPtr.Zero;
            }
        }

        public GpuSdfRenderer(int width, int height)
        {
            _width = width;
            _height = height;
            TryInit();
        }

        private void TryInit()
        {
            IntPtr vsBlob = IntPtr.Zero, psBlob = IntPtr.Zero, psResBlob = IntPtr.Zero, errBlob = IntPtr.Zero;
            try
            {
                uint[] levels = new uint[] { 0xb100, 0xb000, 0xa100, 0xa000 }; // 11.1, 11.0, 10.1, 10.0
                uint chosenLevel;
                // D3D_DRIVER_TYPE_HARDWARE = 1, D3D11_CREATE_DEVICE_BGRA_SUPPORT = 0x20, D3D11_SDK_VERSION = 7
                int hr = D3D11CreateDevice(IntPtr.Zero, 1, IntPtr.Zero, 0x20, levels, (uint)levels.Length, 7, out _device, out chosenLevel, out _context);
                if (hr < 0 || _device == IntPtr.Zero || _context == IntPtr.Zero)
                {
                    InitError = "D3D11CreateDevice failed: 0x" + hr.ToString("X8");
                    return;
                }

                byte[] srcBytes = Encoding.UTF8.GetBytes(HlslShaderSource);
                // D3DCOMPILE_OPTIMIZATION_LEVEL1 = (1 << 14) -> fast ~60ms compile, zero FXC stall!
                const uint optFlags = 1u << 14;
                hr = D3DCompile(srcBytes, (UIntPtr)srcBytes.Length, "cat_sdf.hlsl", IntPtr.Zero, IntPtr.Zero, "VSMain", "vs_4_0", optFlags, 0, out vsBlob, out errBlob);
                if (hr < 0)
                {
                    InitError = "VS compile failed: " + ReadBlobString(errBlob);
                    return;
                }
                SafeRelease(ref errBlob);

                hr = D3DCompile(srcBytes, (UIntPtr)srcBytes.Length, "cat_sdf.hlsl", IntPtr.Zero, IntPtr.Zero, "PSMain", "ps_4_0", optFlags, 0, out psBlob, out errBlob);
                if (hr < 0)
                {
                    InitError = "PS compile failed: " + ReadBlobString(errBlob);
                    return;
                }
                SafeRelease(ref errBlob);

                hr = D3DCompile(srcBytes, (UIntPtr)srcBytes.Length, "cat_sdf.hlsl", IntPtr.Zero, IntPtr.Zero, "PSResolve", "ps_4_0", optFlags, 0, out psResBlob, out errBlob);
                if (hr < 0)
                {
                    InitError = "PSResolve compile failed: " + ReadBlobString(errBlob);
                    return;
                }
                SafeRelease(ref errBlob);

                var fnCreateVS = GetVTableFn<DelCreateVS>(_device, 12);
                var fnCreatePS = GetVTableFn<DelCreatePS>(_device, 15);
                var fnCreateBuf = GetVTableFn<DelCreateBuffer>(_device, 3);
                var fnCreateTex = GetVTableFn<DelCreateTex2D>(_device, 5);
                var fnCreateSRV = GetVTableFn<DelCreateSRV>(_device, 7);
                var fnCreateRTV = GetVTableFn<DelCreateRTV>(_device, 9);
                var fnCreateRS = GetVTableFn<DelCreateRasterizerState>(_device, 22);

                hr = fnCreateVS(_device, GetVTableFn<DelBlobPtr>(vsBlob, 3)(vsBlob), GetVTableFn<DelBlobSize>(vsBlob, 4)(vsBlob), IntPtr.Zero, out _vs);
                if (hr < 0) { InitError = "CreateVertexShader failed: 0x" + hr.ToString("X8"); return; }

                hr = fnCreatePS(_device, GetVTableFn<DelBlobPtr>(psBlob, 3)(psBlob), GetVTableFn<DelBlobSize>(psBlob, 4)(psBlob), IntPtr.Zero, out _ps);
                if (hr < 0) { InitError = "CreatePixelShader failed: 0x" + hr.ToString("X8"); return; }

                hr = fnCreatePS(_device, GetVTableFn<DelBlobPtr>(psResBlob, 3)(psResBlob), GetVTableFn<DelBlobSize>(psResBlob, 4)(psResBlob), IntPtr.Zero, out _psResolve);
                if (hr < 0) { InitError = "CreatePixelShader(Resolve) failed: 0x" + hr.ToString("X8"); return; }

                uint cbSize = (uint)Marshal.SizeOf(typeof(GpuConstants));
                cbSize = (cbSize + 15u) & ~15u;
                D3D11_BUFFER_DESC cbDesc = new D3D11_BUFFER_DESC
                {
                    ByteWidth = cbSize,
                    Usage = 0, // D3D11_USAGE_DEFAULT
                    BindFlags = 4, // D3D11_BIND_CONSTANT_BUFFER
                    CPUAccessFlags = 0,
                    MiscFlags = 0,
                    StructureByteStride = 0
                };
                hr = fnCreateBuf(_device, ref cbDesc, IntPtr.Zero, out _cbuffer);
                if (hr < 0) { InitError = "CreateBuffer failed: 0x" + hr.ToString("X8"); return; }

                // Pass 1: 2x2 Supersampled RenderTarget (440x440) for razor-sharp 4x SSAA!
                D3D11_TEXTURE2D_DESC ssaaDesc = new D3D11_TEXTURE2D_DESC
                {
                    Width = (uint)(_width * 2),
                    Height = (uint)(_height * 2),
                    MipLevels = 1,
                    ArraySize = 1,
                    Format = 87, // DXGI_FORMAT_B8G8R8A8_UNORM
                    SampleCount = 1,
                    SampleQuality = 0,
                    Usage = 0, // DEFAULT
                    BindFlags = 0x28, // D3D11_BIND_RENDER_TARGET (0x20) | D3D11_BIND_SHADER_RESOURCE (0x08)
                    CPUAccessFlags = 0,
                    MiscFlags = 0
                };
                hr = fnCreateTex(_device, ref ssaaDesc, IntPtr.Zero, out _ssaaTex);
                if (hr < 0) { InitError = "CreateTexture2D(SSAA) failed: 0x" + hr.ToString("X8"); return; }
                hr = fnCreateRTV(_device, _ssaaTex, IntPtr.Zero, out _ssaaRtv);
                if (hr < 0) { InitError = "CreateRTV(SSAA) failed: 0x" + hr.ToString("X8"); return; }
                hr = fnCreateSRV(_device, _ssaaTex, IntPtr.Zero, out _ssaaSrv);
                if (hr < 0) { InitError = "CreateSRV(SSAA) failed: 0x" + hr.ToString("X8"); return; }

                // Pass 2: Resolved 1x RenderTarget (220x220) matching Windows DIBSection exact dimensions
                D3D11_TEXTURE2D_DESC rtDesc = new D3D11_TEXTURE2D_DESC
                {
                    Width = (uint)_width,
                    Height = (uint)_height,
                    MipLevels = 1,
                    ArraySize = 1,
                    Format = 87,
                    SampleCount = 1,
                    SampleQuality = 0,
                    Usage = 0, // DEFAULT
                    BindFlags = 0x20, // D3D11_BIND_RENDER_TARGET
                    CPUAccessFlags = 0,
                    MiscFlags = 0
                };
                hr = fnCreateTex(_device, ref rtDesc, IntPtr.Zero, out _rtTex);
                if (hr < 0) { InitError = "CreateTexture2D(RT) failed: 0x" + hr.ToString("X8"); return; }

                hr = fnCreateRTV(_device, _rtTex, IntPtr.Zero, out _rtView);
                if (hr < 0) { InitError = "CreateRenderTargetView failed: 0x" + hr.ToString("X8"); return; }

                // Hardware Scissor rasterizer state (cuts 55%-70% empty transparent pixel raymarch!)
                D3D11_RASTERIZER_DESC rsDesc = new D3D11_RASTERIZER_DESC
                {
                    FillMode = 3, // D3D11_FILL_SOLID
                    CullMode = 1, // D3D11_CULL_NONE
                    FrontCounterClockwise = 0,
                    DepthBias = 0,
                    DepthBiasClamp = 0f,
                    SlopeScaledDepthBias = 0f,
                    DepthClipEnable = 1,
                    ScissorEnable = 1,
                    MultisampleEnable = 0,
                    AntialiasedLineEnable = 0
                };
                hr = fnCreateRS(_device, ref rsDesc, out _rsScissor);
                if (hr < 0) { InitError = "CreateRasterizerState failed: 0x" + hr.ToString("X8"); return; }

                // 2x3 async ring staging textures (slot 0 & slot 1) + 1 dedicated sync staging texture for RenderToBuffer
                D3D11_TEXTURE2D_DESC stDesc = rtDesc;
                stDesc.Usage = 3; // D3D11_USAGE_STAGING
                stDesc.BindFlags = 0;
                stDesc.CPUAccessFlags = 0x20000; // D3D11_CPU_ACCESS_READ
                for (int s = 0; s < 2; s++)
                {
                    for (int b = 0; b < AsyncRingSize; b++)
                    {
                        IntPtr tex;
                        hr = fnCreateTex(_device, ref stDesc, IntPtr.Zero, out tex);
                        if (hr < 0) { InitError = "CreateTexture2D(Staging[" + s + "," + b + "]) failed: 0x" + hr.ToString("X8"); return; }
                        _stagingTex[s, b] = tex;
                    }
                }
                hr = fnCreateTex(_device, ref stDesc, IntPtr.Zero, out _syncStagingTex);
                if (hr < 0) { InitError = "CreateTexture2D(SyncStaging) failed: 0x" + hr.ToString("X8"); return; }

                // Cache ID3D11DeviceContext vtable delegates once
                _fnPSSetSRV = GetVTableFn<DelPSSetSRV>(_context, 8);
                _fnSetPS = GetVTableFn<DelSetPS>(_context, 9);
                _fnSetVS = GetVTableFn<DelSetVS>(_context, 11);
                _fnDraw = GetVTableFn<DelDraw>(_context, 13);
                _fnMap = GetVTableFn<DelMap>(_context, 14);
                _fnUnmap = GetVTableFn<DelUnmap>(_context, 15);
                _fnPSSetCB = GetVTableFn<DelPSSetCB>(_context, 16);
                _fnIASetTopo = GetVTableFn<DelIASetTopo>(_context, 24);
                _fnOMSetRT = GetVTableFn<DelOMSetRT>(_context, 33);
                _fnRSSetState = GetVTableFn<DelRSSetState>(_context, 43);
                _fnRSSetVP = GetVTableFn<DelRSSetVP>(_context, 44);
                _fnRSSetScissor = GetVTableFn<DelRSSetScissor>(_context, 45);
                _fnCopyRes = GetVTableFn<DelCopyRes>(_context, 47);
                _fnUpdateSub = GetVTableFn<DelUpdateSub>(_context, 48);
                _fnClearRTV = GetVTableFn<DelClearRTV>(_context, 50);
                _fnFlush = GetVTableFn<DelFlush>(_context, 111);

                _fnIASetTopo(_context, 4); // D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST
                _fnSetVS(_context, _vs, IntPtr.Zero, 0);
                _fnPSSetCB(_context, 0, 1, ref _cbuffer);
                _fnRSSetState(_context, _rsScissor);

                _ready = true;
            }
            catch (Exception ex)
            {
                InitError = ex.Message;
                _ready = false;
            }
            finally
            {
                SafeRelease(ref vsBlob);
                SafeRelease(ref psBlob);
                SafeRelease(ref psResBlob);
                SafeRelease(ref errBlob);
                if (!_ready) Dispose();
            }
        }

        private static string ReadBlobString(IntPtr blob)
        {
            if (blob == IntPtr.Zero) return "(no error message)";
            IntPtr ptr = GetVTableFn<DelBlobPtr>(blob, 3)(blob);
            int len = (int)GetVTableFn<DelBlobSize>(blob, 4)(blob);
            if (ptr == IntPtr.Zero || len <= 0) return "";
            byte[] buf = new byte[Math.Min(len, 2048)];
            Marshal.Copy(ptr, buf, 0, buf.Length);
            return Encoding.UTF8.GetString(buf).TrimEnd('\0');
        }

        private void RenderSceneToStaging(
            IntPtr stagingTex,
            float cx, float cy, float scale,
            CatSkin skin, Pose3D pose, float baseYawDeg,
            CatAccessory accessory,
            out CatSdfRenderer.SdfScene sc, out float groundCy, out float s)
        {
            sc = CatSdfRenderer.BuildScene(skin, pose, baseYawDeg, accessory);
            s = scale * 0.95f;
            float invS = 1f / s;
            groundCy = cy + 32f * scale;

            GpuConstants cb = new GpuConstants
            {
                PelvisX = sc.Pelvis.X, PelvisY = sc.Pelvis.Y, PelvisZ = sc.Pelvis.Z, MidX = sc.Mid.X,
                MidY = sc.Mid.Y, MidZ = sc.Mid.Z, ChestX = sc.Chest.X, ChestY = sc.Chest.Y,
                ChestZ = sc.Chest.Z, NeckX = sc.Neck.X, NeckY = sc.Neck.Y, NeckZ = sc.Neck.Z,
                HeadX = sc.Head.X, HeadY = sc.Head.Y, HeadZ = sc.Head.Z, AccessoryId = (float)(int)accessory,

                ShLX = sc.ShL.X, ShLY = sc.ShL.Y, ShLZ = sc.ShL.Z, ElLX = sc.ElL.X,
                ElLY = sc.ElL.Y, ElLZ = sc.ElL.Z, FtLX = sc.FtL.X, FtLY = sc.FtL.Y,
                FtLZ = sc.FtL.Z, ShRX = sc.ShR.X, ShRY = sc.ShR.Y, ShRZ = sc.ShR.Z,
                ElRX = sc.ElR.X, ElRY = sc.ElR.Y, ElRZ = sc.ElR.Z, FtRX = sc.FtR.X,
                FtRY = sc.FtR.Y, FtRZ = sc.FtR.Z, HipLX = sc.HipL.X, HipLY = sc.HipL.Y,
                HipLZ = sc.HipL.Z, KnLX = sc.KnL.X, KnLY = sc.KnL.Y, KnLZ = sc.KnL.Z,
                BkLX = sc.BkL.X, BkLY = sc.BkL.Y, BkLZ = sc.BkL.Z, HipRX = sc.HipR.X,
                HipRY = sc.HipR.Y, HipRZ = sc.HipR.Z, KnRX = sc.KnR.X, KnRY = sc.KnR.Y,
                KnRZ = sc.KnR.Z, BkRX = sc.BkR.X, BkRY = sc.BkR.Y, BkRZ = sc.BkR.Z,

                T0X = sc.T0.X, T0Y = sc.T0.Y, T0Z = sc.T0.Z, T1X = sc.T1.X,
                T1Y = sc.T1.Y, T1Z = sc.T1.Z, T2X = sc.T2.X, T2Y = sc.T2.Y,
                T2Z = sc.T2.Z, T3X = sc.T3.X, T3Y = sc.T3.Y, T3Z = sc.T3.Z,
                T4X = sc.T4.X, T4Y = sc.T4.Y, T4Z = sc.T4.Z, T5X = sc.T5.X,
                T5Y = sc.T5.Y, T5Z = sc.T5.Z, T6X = sc.T6.X, T6Y = sc.T6.Y,
                T6Z = sc.T6.Z, EarL0X = sc.EarL0.X, EarL0Y = sc.EarL0.Y, EarL0Z = sc.EarL0.Z,
                EarL1X = sc.EarL1.X, EarL1Y = sc.EarL1.Y, EarL1Z = sc.EarL1.Z, EarR0X = sc.EarR0.X,
                EarR0Y = sc.EarR0.Y, EarR0Z = sc.EarR0.Z, EarR1X = sc.EarR1.X, EarR1Y = sc.EarR1.Y,
                EarR1Z = sc.EarR1.Z, BoundX = sc.BoundCenter.X, BoundY = sc.BoundCenter.Y, BoundZ = sc.BoundCenter.Z,

                HeadRX = sc.HeadR.X, HeadRY = sc.HeadR.Y, HeadRZ = sc.HeadR.Z, BoundR = sc.BoundRadius,
                HeadUX = sc.HeadU.X, HeadUY = sc.HeadU.Y, HeadUZ = sc.HeadU.Z, SkinId = (float)(int)skin,
                HeadFX = sc.HeadF.X, HeadFY = sc.HeadF.Y, HeadFZ = sc.HeadF.Z, ScaleS = s * 2f,
                BodyRX = sc.BodyR.X, BodyRY = sc.BodyR.Y, BodyRZ = sc.BodyR.Z, InvScaleS = invS * 0.5f,
                BodyUX = sc.BodyU.X, BodyUY = sc.BodyU.Y, BodyUZ = sc.BodyU.Z, CenterX = cx * 2f,
                BodyFX = sc.BodyF.X, BodyFY = sc.BodyF.Y, BodyFZ = sc.BodyF.Z, GroundCy = groundCy * 2f,

                EyeOpen = pose.EyeOpen, EyeLookX = pose.EyeLookX, EyeLookY = pose.EyeLookY, EyeHappy = pose.EyeHappy,
                EyeDizzy = pose.EyeDizzy, EyePhase = pose.EyePhase, MouthOpen = pose.MouthOpen, SpinnerAlpha = pose.SpinnerAlpha,
                SpinnerPhase = pose.SpinnerPhase, ShadowAlpha = pose.ShadowAlpha, ShadowScale = Math.Max(0.35f, pose.ShadowScale), OutlineWorld = 3.65f,
                AaWorld = Math.Max(0.45f, 0.85f * invS), ResW = _width * 2, ResH = _height * 2, HeadSquash = pose.HeadSquash,
                LiquidMelt = Math.Max(0f, Math.Min(1f, pose.LiquidMelt)), TongueOut = Math.Max(0f, Math.Min(1f, pose.TongueOut)), NightWarmth = Math.Max(0f, Math.Min(1f, pose.NightWarmth)), MouthFish = Math.Max(0f, Math.Min(1f, pose.MouthFish))
            };

            // Tight projected bounding box scissor rect (matches CatSdfRenderer projection + outline=3.65 + shadow +28*s + margin 14*s)
            const float sinElev = 0.40673664f;
            const float cosElev = 0.91354546f;
            float bcSx = cx + sc.BoundCenter.X * s;
            float bcSy = groundCy - (sc.BoundCenter.Y * cosElev - sc.BoundCenter.Z * sinElev) * s;
            float padR = (sc.BoundRadius + 3.65f + 14f) * s;
            float fishPad = (pose.MouthFish > 0.01f) ? (6f * s) : 0f;
            int minX = Math.Max(0, (int)Math.Floor(bcSx - padR - fishPad));
            int maxX = Math.Min(_width, (int)Math.Ceiling(bcSx + padR + fishPad));
            bool hasTopAcc = (accessory == CatAccessory.Tangerine || accessory == CatAccessory.Crown || accessory == CatAccessory.Headphones);
            int minY = Math.Max(0, (int)Math.Floor(bcSy - padR - (hasTopAcc ? 14f * s : 0f)));
            int maxY = Math.Min(_height, (int)Math.Ceiling(bcSy + padR + 28f * s));
            if (maxX <= minX) { minX = 0; maxX = _width; }
            if (maxY <= minY) { minY = 0; maxY = _height; }
            D3D11_RECT rect1x = new D3D11_RECT { Left = minX, Top = minY, Right = maxX, Bottom = maxY };
            D3D11_RECT rect2x = new D3D11_RECT { Left = minX * 2, Top = minY * 2, Right = maxX * 2, Bottom = maxY * 2 };

            IntPtr nullSrv = IntPtr.Zero;
            _fnPSSetSRV(_context, 0, 1, ref nullSrv);

            fixed (float* zeroPtr = ZeroColor)
            {
                // Pass 1: Clear full SSAA RT, then raymarch ONLY inside tight 2x scissor rect
                D3D11_VIEWPORT vp2x = new D3D11_VIEWPORT { TopLeftX = 0, TopLeftY = 0, Width = _width * 2, Height = _height * 2, MinDepth = 0, MaxDepth = 1 };
                _fnOMSetRT(_context, 1, ref _ssaaRtv, IntPtr.Zero);
                _fnClearRTV(_context, _ssaaRtv, (IntPtr)zeroPtr);
                _fnRSSetVP(_context, 1, ref vp2x);
                _fnRSSetScissor(_context, 1, ref rect2x);
                _fnSetPS(_context, _ps, IntPtr.Zero, 0);
                _fnUpdateSub(_context, _cbuffer, 0, IntPtr.Zero, (IntPtr)(&cb), 0, 0);
                _fnDraw(_context, 3, 0);

                // Pass 2: Clear full 1x RT, then hardware 4-tap SSAA resolve ONLY inside tight 1x scissor rect
                D3D11_VIEWPORT vp1x = new D3D11_VIEWPORT { TopLeftX = 0, TopLeftY = 0, Width = _width, Height = _height, MinDepth = 0, MaxDepth = 1 };
                _fnOMSetRT(_context, 1, ref _rtView, IntPtr.Zero);
                _fnClearRTV(_context, _rtView, (IntPtr)zeroPtr);
                _fnRSSetVP(_context, 1, ref vp1x);
                _fnRSSetScissor(_context, 1, ref rect1x);
                _fnSetPS(_context, _psResolve, IntPtr.Zero, 0);
                _fnPSSetSRV(_context, 0, 1, ref _ssaaSrv);
                _fnDraw(_context, 3, 0);
                _fnPSSetSRV(_context, 0, 1, ref nullSrv);
            }

            _fnCopyRes(_context, stagingTex, _rtTex);
        }

        private void CopyMappedToBuffer(ref D3D11_MAPPED_SUBRESOURCE mapped, IntPtr dibBitsPtr, int stride)
        {
            int rowBytes = _width * 4;
            byte* src = (byte*)mapped.pData.ToPointer();
            byte* dst = (byte*)dibBitsPtr.ToPointer();
            int srcPitch = (int)mapped.RowPitch;
            if (srcPitch == stride && stride == rowBytes)
            {
                Buffer.MemoryCopy(src, dst, (long)stride * _height, (long)stride * _height);
            }
            else
            {
                for (int y = 0; y < _height; y++)
                {
                    Buffer.MemoryCopy(src + y * srcPitch, dst + y * stride, rowBytes, rowBytes);
                }
            }
        }

        public void Flush()
        {
            if (_ready && _context != IntPtr.Zero && _fnFlush != null)
            {
                _fnFlush(_context);
            }
        }

        public bool HasPendingSlot(int slot)
        {
            int sIdx = (slot == 1) ? 1 : 0;
            for (int b = 0; b < AsyncRingSize; b++)
            {
                if (_meta[sIdx, b].HasPending) return true;
            }
            return false;
        }

        public void ResetSlot(int slot)
        {
            int sIdx = (slot == 1) ? 1 : 0;
            for (int b = 0; b < AsyncRingSize; b++)
            {
                _meta[sIdx, b].HasPending = false;
            }
            _writeIdx[sIdx] = 0;
            _readIdx[sIdx] = 0;
            _slotHasEverPresented[sIdx] = false;
        }

        public bool SubmitSlotAsync(
            int slot,
            float cx, float cy, float scale,
            CatSkin skin, Pose3D pose, float baseYawDeg, bool showBones,
            CatAccessory accessory,
            out int submittedBufIdx)
        {
            submittedBufIdx = -1;
            if (!_ready) return false;
            int sIdx = (slot == 1) ? 1 : 0;
            int wIdx = _writeIdx[sIdx];
            if (_meta[sIdx, wIdx].HasPending)
            {
                // All 3 ring staging buffers are still unread in flight: skip overwrite to preserve FIFO & 0 stall
                return false;
            }
            IntPtr stagingTex = _stagingTex[sIdx, wIdx];
            if (stagingTex == IntPtr.Zero) return false;

            CatSdfRenderer.SdfScene sc;
            float groundCy, s;
            RenderSceneToStaging(stagingTex, cx, cy, scale, skin, pose, baseYawDeg, accessory, out sc, out groundCy, out s);

            _meta[sIdx, wIdx] = new SlotFrameMeta
            {
                HasPending = true,
                Scene = sc,
                Cx = cx,
                Cy = cy,
                Scale = scale,
                GroundCy = groundCy,
                ScaleS = s,
                Skin = skin,
                Pose = pose,
                BaseYawDeg = baseYawDeg,
                ShowBones = showBones,
                Accessory = accessory
            };
            submittedBufIdx = wIdx;
            _writeIdx[sIdx] = (wIdx + 1) % AsyncRingSize;
            return true;
        }

        public GpuReadbackResult TryReadbackSlotAsync(
            int slot,
            IntPtr dibBitsPtr, int stride, Graphics g,
            bool allowBlockingFirstFrame,
            out bool hasReadbackMeta,
            out int readBufIdx)
        {
            hasReadbackMeta = false;
            readBufIdx = -1;
            if (!_ready) return GpuReadbackResult.DeviceError;
            int sIdx = (slot == 1) ? 1 : 0;
            int rIdx = _readIdx[sIdx];
            if (!_meta[sIdx, rIdx].HasPending)
            {
                int found = -1;
                for (int step = 1; step < AsyncRingSize; step++)
                {
                    int cand = (rIdx + step) % AsyncRingSize;
                    if (_meta[sIdx, cand].HasPending) { found = cand; break; }
                }
                if (found < 0) return GpuReadbackResult.NoPending;
                rIdx = found;
            }

            IntPtr stagingTex = _stagingTex[sIdx, rIdx];
            if (stagingTex == IntPtr.Zero) return GpuReadbackResult.DeviceError;

            uint mapFlags = (allowBlockingFirstFrame && !_slotHasEverPresented[sIdx]) ? 0u : D3D11_MAP_FLAG_DO_NOT_WAIT;
            D3D11_MAPPED_SUBRESOURCE mapped;
            int hr = _fnMap(_context, stagingTex, 0, D3D11_MAP_READ, mapFlags, out mapped);
            if (hr == DXGI_ERROR_WAS_STILL_DRAWING)
            {
                // GPU still finishing this staging copy: NEVER block CPU, NEVER dispose/fallback!
                return GpuReadbackResult.StillDrawing;
            }
            if (hr < 0 || mapped.pData == IntPtr.Zero)
            {
                InitError = "MapAsync(Staging[" + sIdx + "," + rIdx + "]) failed: 0x" + hr.ToString("X8");
                Dispose();
                return GpuReadbackResult.DeviceError;
            }

            try
            {
                CopyMappedToBuffer(ref mapped, dibBitsPtr, stride);
            }
            finally
            {
                _fnUnmap(_context, stagingTex, 0);
            }

            SlotFrameMeta m = _meta[sIdx, rIdx];
            _meta[sIdx, rIdx].HasPending = false;
            _readIdx[sIdx] = (rIdx + 1) % AsyncRingSize;
            _slotHasEverPresented[sIdx] = true;
            hasReadbackMeta = true;
            readBufIdx = rIdx;

            if (CatSdfRenderer.HasActiveFx(m.Pose, m.ShowBones))
            {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.PixelOffsetMode = PixelOffsetMode.HighQuality;
                CatSdfRenderer.DrawFxAndBones(g, ref m.Scene, m.Cx, m.GroundCy, m.ScaleS, m.ShowBones);
                g.Flush();
            }
            return GpuReadbackResult.Ready;
        }

        public bool RenderToBuffer(
            IntPtr dibBitsPtr, int stride, Graphics g,
            float cx, float cy, float scale,
            CatSkin skin, Pose3D pose, float baseYawDeg, bool showBones,
            CatAccessory accessory = CatAccessory.None)
        {
            if (!_ready || _syncStagingTex == IntPtr.Zero) return false;

            CatSdfRenderer.SdfScene sc;
            float groundCy, s;
            RenderSceneToStaging(_syncStagingTex, cx, cy, scale, skin, pose, baseYawDeg, accessory, out sc, out groundCy, out s);

            D3D11_MAPPED_SUBRESOURCE mapped;
            int hr = _fnMap(_context, _syncStagingTex, 0, D3D11_MAP_READ, 0u, out mapped);
            if (hr < 0 || mapped.pData == IntPtr.Zero)
            {
                InitError = "Map(SyncStaging) failed: 0x" + hr.ToString("X8");
                Dispose();
                return false;
            }
            try
            {
                CopyMappedToBuffer(ref mapped, dibBitsPtr, stride);
            }
            finally
            {
                _fnUnmap(_context, _syncStagingTex, 0);
            }

            if (CatSdfRenderer.HasActiveFx(pose, showBones))
            {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.PixelOffsetMode = PixelOffsetMode.HighQuality;
                CatSdfRenderer.DrawFxAndBones(g, ref sc, cx, groundCy, s, showBones);
                g.Flush();
            }
            return true;
        }

        public void Dispose()
        {
            _ready = false;
            ResetSlot(0);
            ResetSlot(1);
            SafeRelease(ref _syncStagingTex);
            for (int s = 0; s < 2; s++)
            {
                for (int b = 0; b < AsyncRingSize; b++)
                {
                    IntPtr tex = _stagingTex[s, b];
                    _stagingTex[s, b] = IntPtr.Zero;
                    SafeRelease(ref tex);
                }
            }
            SafeRelease(ref _rsScissor);
            SafeRelease(ref _rtView);
            SafeRelease(ref _rtTex);
            SafeRelease(ref _ssaaSrv);
            SafeRelease(ref _ssaaRtv);
            SafeRelease(ref _ssaaTex);
            SafeRelease(ref _cbuffer);
            SafeRelease(ref _psResolve);
            SafeRelease(ref _ps);
            SafeRelease(ref _vs);
            SafeRelease(ref _context);
            SafeRelease(ref _device);
        }

        // =====================================================================
        // Embedded HLSL Shader (Exact GPU mirror of CatSdfRenderer.cs!)
        // =====================================================================
        private const string HlslShaderSource = @"
cbuffer CB : register(b0)
{
    float4 c0;  // Pelvis.xyz, Mid.x
    float4 c1;  // Mid.yz, Chest.xy
    float4 c2;  // Chest.z, Neck.xyz
    float4 c3;  // Head.xyz, pad
    float4 c4;  // ShL.xyz, ElL.x
    float4 c5;  // ElL.yz, FtL.xy
    float4 c6;  // FtL.z, ShR.xyz
    float4 c7;  // ElR.xyz, FtR.x
    float4 c8;  // FtR.yz, HipL.xy
    float4 c9;  // HipL.z, KnL.xyz
    float4 c10; // BkL.xyz, HipR.x
    float4 c11; // HipR.yz, KnR.xy
    float4 c12; // KnR.z, BkR.xyz
    float4 c13; // T0.xyz, T1.x
    float4 c14; // T1.yz, T2.xy
    float4 c15; // T2.z, T3.xyz
    float4 c16; // T4.xyz, T5.x
    float4 c17; // T5.yz, T6.xy
    float4 c18; // T6.z, EarL0.xyz
    float4 c19; // EarL1.xyz, EarR0.x
    float4 c20; // EarR0.yz, EarR1.xy
    float4 c21; // EarR1.z, Bound.xyz
    float4 c22; // HeadR.xyz, BoundR
    float4 c23; // HeadU.xyz, SkinId
    float4 c24; // HeadF.xyz, ScaleS
    float4 c25; // BodyR.xyz, InvScaleS
    float4 c26; // BodyU.xyz, CenterX
    float4 c27; // BodyF.xyz, GroundCy
    float4 c28; // EyeOpen, EyeLookX, EyeLookY, EyeHappy
    float4 c29; // EyeDizzy, EyePhase, MouthOpen, SpinnerAlpha
    float4 c30; // SpinnerPhase, ShadowAlpha, ShadowScale, OutlineWorld
    float4 c31; // AaWorld, ResW, ResH, pad
    float4 c32; // LiquidMelt, TongueOut, NightWarmth, MouthFish
};

struct VSOut { float4 pos : SV_Position; };

VSOut VSMain(uint id : SV_VertexID)
{
    VSOut o;
    float2 uv = float2((id << 1) & 2, id & 2);
    o.pos = float4(uv * float2(2.0, -2.0) + float2(-1.0, 1.0), 0.0, 1.0);
    return o;
}

float smin(float a, float b, float k)
{
    float h = saturate(0.5 + 0.5 * (b - a) / k);
    return lerp(b, a, h) - k * h * (1.0 - h);
}

float sdSphere(float3 p, float3 c, float r) { return length(p - c) - r; }

float sdRoundCone(float3 p, float3 a, float3 b, float r1, float r2)
{
    float3 ba = b - a;
    float l2 = dot(ba, ba);
    float3 pa = p - a;
    float h = saturate(dot(pa, ba) / max(l2, 1e-5));
    return length(pa - ba * h) - lerp(r1, r2, h);
}

float sdEllipsoidLocal(float3 q, float3 r)
{
    float k0 = length(q / r);
    float k1 = length(q / (r * r));
    return k0 * (k0 - 1.0) / max(k1, 1e-5);
}

float mapSdf(float3 p, out int matId)
{
    float3 Pelvis = c0.xyz;
    float3 Mid    = float3(c0.w, c1.xy);
    float3 Chest  = float3(c1.zw, c2.x);
    float3 Neck   = c2.yzw;
    float3 Head   = c3.xyz;
    float3 ShL = c4.xyz, ElL = float3(c4.w, c5.xy), FtL = float3(c5.zw, c6.x);
    float3 ShR = c6.yzw, ElR = c7.xyz, FtR = float3(c7.w, c8.xy);
    float3 HipL = float3(c8.zw, c9.x), KnL = c9.yzw, BkL = c10.xyz;
    float3 HipR = float3(c10.w, c11.xy), KnR = float3(c11.zw, c12.x), BkR = c12.yzw;
    float3 T0 = c13.xyz, T1 = float3(c13.w, c14.xy), T2 = float3(c14.zw, c15.x), T3 = c15.yzw;
    float3 T4 = c16.xyz, T5 = float3(c16.w, c17.xy), T6 = float3(c17.zw, c18.x);
    float3 EarL0 = c18.yzw, EarL1 = c19.xyz, EarR0 = float3(c19.w, c20.xy), EarR1 = float3(c20.zw, c21.x);
    float3 HeadR = c22.xyz, HeadU = c23.xyz, HeadF = c24.xyz;
    float3 BodyR = c25.xyz, BodyU = c26.xyz, BodyF = c27.xyz;
    int skin = (int)(c23.w + 0.5);

    bool isSlender = (skin == 0);
    bool isChonky = (skin == 1);
    float ts = isSlender ? 0.89 : (isChonky ? 1.12 : 1.0);
    float ls = isSlender ? 0.90 : (isChonky ? 1.05 : 1.0);
    float tl = isSlender ? 0.86 : (isChonky ? 1.12 : 1.0);

    float dBody = smin(smin(sdRoundCone(p, Pelvis, Mid, 12.6 * ts, 13.0 * ts), sdRoundCone(p, Mid, Chest, 13.0 * ts, 12.8 * ts), 5.5),
                       sdRoundCone(p, Chest, Neck, 10.8 * ts, 9.2 * ts), 4.5);
    float liq = saturate(c32.x);
    if (liq > 0.01)
    {
        float3 puddleC = float3((Pelvis.x + Chest.x) * 0.5, 4.6 + (1.0 - liq) * 3.4, (Pelvis.z + Chest.z) * 0.5);
        float3 dp = p - puddleC;
        float dpY = (dp.y < 0.0) ? (dp.y * 1.55) : dp.y;
        float3 puddleR = float3(14.5 + liq * 20.0, 9.8 - liq * 3.8, 16.5 + liq * 15.5) * ts;
        float dPuddle = sdEllipsoidLocal(float3(dp.x, dpY, dp.z), puddleR);
        dBody = smin(dBody, dPuddle, 5.5 + liq * 7.5);
    }

    float3 hp = p - Head;
    float3 hl = float3(dot(hp, HeadR), dot(hp, HeadU), dot(hp, HeadF));
    float hsq = saturate(c31.w);
    float cheek = smoothstep(4.0, -10.0, hl.y) * (isSlender ? 2.0 : (isChonky ? 3.1 : 2.5));
    float3 headRad = isSlender ? float3(20.4 + cheek, 17.2, 19.0) : (isChonky ? float3(22.4 + cheek, 18.1, 19.0) : float3(21.8 + cheek, 17.8, 19.0));
    headRad *= float3(1.0 + hsq * 0.08, 1.0 - hsq * 0.14, 1.0 + hsq * 0.04);
    float dHead = sdEllipsoidLocal(hl + float3(0.0, hsq * 2.2, 0.0), headRad);

    // Sculpted soft 3D feline muzzle puffs & tiny rounded chin for rich profile/3/4 anatomy
    float3 hlSq = float3(abs(hl.x), hl.y + hsq * 2.0, hl.z);
    float dMuzzle = sdEllipsoidLocal(hlSq - float3(3.4, -4.6, 16.4), float3(4.3, 3.3, 4.1));
    float dChin = sdEllipsoidLocal(float3(hl.x, hl.y + hsq * 2.0 + 8.4, hl.z - 14.5), float3(4.5, 2.8, 3.6));
    dHead = smin(dHead, min(dMuzzle, dChin), 2.3);

    float earR0 = isSlender ? 8.0 : (isChonky ? 8.4 : 8.2);
    float earR1 = isSlender ? 1.9 : (isChonky ? 2.2 : 2.0);
    float dEars = min(sdRoundCone(p, EarL0, EarL1, earR0, earR1), sdRoundCone(p, EarR0, EarR1, earR0, earR1));
    float d = smin(dBody, smin(dHead, dEars, 3.0), 4.8 + liq * 3.4);

    float dFL = min(sdRoundCone(p, ShL, ElL, 5.6 * ls, 4.5 * ls), sdRoundCone(p, ElL, FtL, 4.5 * ls, 4.4 * ls));
    float dFR = min(sdRoundCone(p, ShR, ElR, 5.6 * ls, 4.5 * ls), sdRoundCone(p, ElR, FtR, 4.5 * ls, 4.4 * ls));
    float dBL = min(sdRoundCone(p, HipL, KnL, 7.2 * ls, 5.2 * ls), sdRoundCone(p, KnL, BkL, 5.1 * ls, 4.5 * ls));
    float dBR = min(sdRoundCone(p, HipR, KnR, 7.2 * ls, 5.2 * ls), sdRoundCone(p, KnR, BkR, 5.1 * ls, 4.5 * ls));
    float dLegs = min(min(dFL, dFR), min(dBL, dBR));
    d = smin(d, dLegs, 3.2 + liq * 5.0);

    float dTail = sdRoundCone(p, T0, T1, 4.6 * tl, 4.2 * tl);
    dTail = min(dTail, sdRoundCone(p, T1, T2, 4.2 * tl, 3.8 * tl));
    dTail = min(dTail, sdRoundCone(p, T2, T3, 3.8 * tl, 3.4 * tl));
    dTail = min(dTail, sdRoundCone(p, T3, T4, 3.4 * tl, 3.0 * tl));
    dTail = min(dTail, sdRoundCone(p, T4, T5, 3.0 * tl, 2.7 * tl));
    dTail = min(dTail, sdRoundCone(p, T5, T6, 2.7 * tl, 2.5 * tl));
    d = smin(d, dTail, 3.0 + liq * 3.5);

    int acc = (int)(c3.w + 0.5);
    float dAcc = 1e5;
    int accMat = 0;
    if (acc > 0)
    {
        float3 collarC = Neck * 0.48 + Chest * 0.52;
        float3 np = p - collarC;
        float3 nl = float3(dot(np, BodyR), dot(np, BodyU), dot(np, BodyF));
        float cy = nl.y * 0.96 - nl.z * 0.28;
        float cz = nl.y * 0.28 + nl.z * 0.96;

        if (acc == 1)
        {
            float dCollar = length(float2(length(float2(nl.x, cz)) - 11.8 * ts, cy)) - 2.55;
            float3 bellC = collarC + BodyF * (13.6 * ts) - BodyU * 4.2;
            float dBell = sdSphere(p, bellC, 4.1);
            if (dBell < dCollar) { dAcc = dBell; accMat = 6; }
            else { dAcc = dCollar; accMat = 5; }
        }
        else if (acc == 2)
        {
            float rib = sin(atan2(cz, nl.x) * 14.0) * 0.24;
            float dWrap = length(float2(length(float2(nl.x, cz)) - 12.6 * ts, cy)) - (3.85 + rib);
            float3 st0 = collarC + BodyF * (12.0 * ts) + BodyR * (4.2 * ts) - BodyU * 1.5;
            float3 st1 = collarC + BodyF * (14.4 * ts) + BodyR * (7.8 * ts) - BodyU * 14.0;
            dAcc = smin(dWrap, sdRoundCone(p, st0, st1, 3.6, 2.9), 1.5);
            accMat = 7;
        }
        else if (acc == 3)
        {
            float3 hlS = float3(hl.x, hl.y + hsq * 1.6, hl.z);
            float dLensL = sdEllipsoidLocal(hlS - float3(7.8, 0.8, 19.3), float3(6.9, 5.5, 2.7));
            float dLensR = sdEllipsoidLocal(hlS - float3(-7.8, 0.8, 19.3), float3(6.9, 5.5, 2.7));
            float dBridge = sdRoundCone(hlS, float3(-2.6, 2.3, 20.5), float3(2.6, 2.3, 20.5), 1.05, 1.05);
            float dArmL = sdRoundCone(hlS, float3(13.8, 2.2, 17.6), float3(18.8, 3.2, 4.0), 0.95, 0.85);
            float dArmR = sdRoundCone(hlS, float3(-13.8, 2.2, 17.6), float3(-18.8, 3.2, 4.0), 0.95, 0.85);
            dAcc = min(min(dLensL, dLensR), min(dBridge, min(dArmL, dArmR)));
            accMat = 8;
        }
        else if (acc == 4)
        {
            float dRib = length(float2(length(float2(nl.x, cz)) - 11.8 * ts, cy)) - 2.10;
            float3 bowC = collarC + BodyF * (13.8 * ts) - BodyU * 2.5;
            float dLobeL = sdRoundCone(p, bowC, bowC + BodyR * 8.4 + BodyU * 1.4 - BodyF * 1.0, 2.0, 4.4);
            float dLobeR = sdRoundCone(p, bowC, bowC - BodyR * 8.4 + BodyU * 1.4 - BodyF * 1.0, 2.0, 4.4);
            float dKnot = sdSphere(p, bowC + BodyF * 1.1, 3.0);
            dAcc = min(dRib, min(dKnot, min(dLobeL, dLobeR)));
            accMat = 15;
        }
        else if (acc == 5)
        {
            float hyS = hl.y + hsq * 2.0;
            float dOrange = sdEllipsoidLocal(float3(hl.x, hyS - 19.2, hl.z - 1.2), float3(7.6, 5.9, 7.6));
            float3 hlV = float3(hl.x, hyS, hl.z);
            float dStem = sdRoundCone(hlV, float3(0.0, 24.4, 1.2), float3(0.4, 27.6, 1.4), 1.05, 0.85);
            float lpx = hl.x - 3.6;
            float lpy = hyS - 26.8;
            float rx = lpx * 0.887 + lpy * 0.462;
            float ry = -lpx * 0.462 + lpy * 0.887;
            float dLeaf = sdEllipsoidLocal(float3(rx, ry, hl.z - 1.3), float3(4.1, 0.95, 2.15));
            dAcc = dOrange; accMat = 9;
            if (dStem < dAcc) { dAcc = dStem; accMat = 10; }
            if (dLeaf < dAcc) { dAcc = dLeaf; accMat = 11; }
        }
        else if (acc == 6)
        {
            float hyS = hl.y + hsq * 2.0;
            float qx = hl.x - 2.4;
            float qy = hyS - 18.2;
            float3 kv = float3(qx * 0.987 + qy * 0.159, -qx * 0.159 + qy * 0.987, hl.z - 1.8);
            float dBand = length(float2(length(kv.xz) - 8.2, kv.y * 0.78)) - 1.85;
            float dSp = min(sdRoundCone(kv, float3(0.0, 1.4, 8.2), float3(0.0, 7.6, 9.4), 2.35, 0.85), sdSphere(kv, float3(0.0, 7.6, 9.4), 1.15));
            dSp = min(dSp, min(sdRoundCone(kv, float3(7.799, 1.4, 2.534), float3(8.940, 7.6, 2.905), 2.35, 0.85), sdSphere(kv, float3(8.940, 7.6, 2.905), 1.15)));
            dSp = min(dSp, min(sdRoundCone(kv, float3(4.820, 1.4, -6.634), float3(5.525, 7.6, -7.605), 2.35, 0.85), sdSphere(kv, float3(5.525, 7.6, -7.605), 1.15)));
            dSp = min(dSp, min(sdRoundCone(kv, float3(-4.820, 1.4, -6.634), float3(-5.525, 7.6, -7.605), 2.35, 0.85), sdSphere(kv, float3(-5.525, 7.6, -7.605), 1.15)));
            dSp = min(dSp, min(sdRoundCone(kv, float3(-7.799, 1.4, 2.534), float3(-8.940, 7.6, 2.905), 2.35, 0.85), sdSphere(kv, float3(-8.940, 7.6, 2.905), 1.15)));
            float dGold = min(dBand, dSp);
            float dGem = sdSphere(kv, float3(0.0, 0.9, 10.1), 1.85);
            if (dGem < dGold) { dAcc = dGem; accMat = 13; }
            else { dAcc = dGold; accMat = 12; }
        }
        else if (acc == 7)
        {
            float hyS = hl.y + hsq * 2.0;
            float br = length(float2(hl.x / 22.8, (hyS - 1.0) / 20.6));
            float dArc = length(float2((br - 1.0) * 21.0, (hl.z + 0.5) * 0.72)) - 2.35;
            dArc = max(dArc, 0.2 - hyS);
            float absX = abs(hl.x);
            float ecy = hyS + 0.2;
            float ecz = hl.z + 0.5;
            float dCup = sdEllipsoidLocal(float3(absX - 21.8, ecy, ecz), float3(4.6, 7.6, 7.6));
            float rCup = length(float2(ecy, ecz)) - 4.7;
            float dRing = length(float2(rCup, absX - 25.3)) - 1.15;
            float dHp = min(dArc, dCup);
            if (dRing < dHp) { dAcc = dRing; accMat = 9; }
            else { dAcc = dHp; accMat = 14; }
        }
    }

    // Cute 3D pink tongue sticking out when licking treat stick (LickTreat)
    float tOut = saturate(c32.y);
    if (tOut > 0.05)
    {
        float tX = hl.x;
        float tY = (hl.y + hsq * 2.0) + 6.9 + tOut * 1.8;
        float tZ = hl.z - (17.2 + tOut * 2.8);
        float dTongue = sdEllipsoidLocal(float3(tX, tY * 0.92 + tZ * 0.39, -tY * 0.39 + tZ * 0.92), float3(2.3 + tOut * 0.8, 1.15, 2.0 + tOut * 2.2));
        if (dTongue < dAcc) { dAcc = dTongue; accMat = 16; }
    }

    // True 3D SDF roasted mini dried fish held in mouth seam (Ctrl+C courier)
    float mFish = saturate(c32.w);
    if (mFish > 0.04)
    {
        float fs = 0.25 + 0.75 * mFish;
        float fx0 = hl.x;
        float fy0 = (hl.y + hsq * 2.0) + 7.3;
        float fz = hl.z - 20.2;
        float fx = fx0 * 0.9903 + fy0 * 0.1392;
        float fy = -fx0 * 0.1392 + fy0 * 0.9903;
        float dFishBody = sdEllipsoidLocal(float3(fx - 0.8 * fs, fy, fz), float3(7.4 * fs, 2.85 * fs, 2.45 * fs));
        float dFishDorsal = sdEllipsoidLocal(float3(fx - 0.4 * fs, fy - 2.45 * fs, fz), float3(2.5 * fs, 1.25 * fs, 1.1 * fs));
        float dFish = smin(dFishBody, dFishDorsal, 0.9 * fs);
        if (fx < -2.2 * fs)
        {
            float tx = fx + 7.2 * fs;
            float tyU = fy - 1.75 * fs;
            float tyL = fy + 1.75 * fs;
            float dTailU = sdEllipsoidLocal(float3(tx * 0.8480 - tyU * 0.5299, tx * 0.5299 + tyU * 0.8480, fz), float3(3.6 * fs, 1.45 * fs, 1.15 * fs));
            float dTailL = sdEllipsoidLocal(float3(tx * 0.8480 + tyL * 0.5299, -tx * 0.5299 + tyL * 0.8480, fz), float3(3.6 * fs, 1.45 * fs, 1.15 * fs));
            dFish = smin(dFish, min(dTailU, dTailL), 1.0 * fs);
        }
        if (dFish < dAcc) { dAcc = dFish; accMat = 17; }
    }

    if (dAcc < d)
    {
        matId = accMat;
        return dAcc;
    }

    if (dEars < dHead - 0.5 && dEars <= d + 1.2) matId = 2;
    else if (dHead <= dBody + 1.0 && dHead <= dLegs && dHead <= dTail) matId = 1;
    else if (dTail <= dBody && dTail <= dLegs) matId = 4;
    else
    {
        float dPaw;
        float pawR = isSlender ? 6.4 : 5.2;
        dPaw = min(min(sdSphere(p, FtL, pawR), sdSphere(p, FtR, pawR)),
                   min(sdSphere(p, BkL, pawR), sdSphere(p, BkR, pawR)));
        matId = (dPaw <= d + 1.8) ? 3 : 0;
    }
    return d;
}

float mapOnly(float3 p) { int m; return mapSdf(p, m); }

float3 calcNormal(float3 p)
{
    const float e = 0.22;
    float d1 = mapOnly(p + float3( e, -e, -e));
    float d2 = mapOnly(p + float3(-e, -e,  e));
    float d3 = mapOnly(p + float3(-e,  e, -e));
    float d4 = mapOnly(p + float3( e,  e,  e));
    return normalize(float3(d1 - d2 - d3 + d4, -d1 - d2 + d3 + d4, -d1 + d2 - d3 + d4));
}

// Evaluate one sub-pixel sample with precision raymarch + rich plush shading + smooth outline
float4 EvalSample(float2 sp)
{
    const float sinElev = 0.40673664; // sin(24 deg)
    const float cosElev = 0.91354546; // cos(24 deg)
    float3 rayDir = float3(0.0, -sinElev, -cosElev);
    float3 viewDir = float3(0.0, sinElev, cosElev);

    float s = c24.w, invS = c25.w, cx = c26.w, groundCy = c27.w;
    float outlineWorld = c30.w, aaWorld = c31.x;
    float outlineLimit = outlineWorld + aaWorld + 1.6;

    float roX = (sp.x - cx) * invS;
    float syW = (groundCy - sp.y) * invS;
    float roY = syW * cosElev + viewDir.y * 95.0;
    float roZ = -syW * sinElev + viewDir.z * 95.0;
    float3 ro = float3(roX, roY, roZ);

    float3 boundC = c21.yzw;
    float boundR = c22.w + outlineWorld + 2.5;
    float3 oc = boundC - ro;
    float proj = dot(oc, rayDir);
    float perp2 = dot(oc, oc) - proj * proj;

    bool hit = false;
    float minDist = 1e6;
    float3 hitPos = float3(0, 0, 0);
    int hitMat = 0;

    if (perp2 <= boundR * boundR)
    {
        float halfChord = sqrt(max(0.0, boundR * boundR - perp2));
        float t = max(0.0, proj - halfChord);
        float tMax = proj + halfChord;
        [loop]
        for (int step = 0; step < 44; step++)
        {
            float3 pos = ro + rayDir * t;
            int m;
            float d = mapSdf(pos, m);
            minDist = min(minDist, d);
            if (d < 0.085)
            {
                hit = true; hitPos = pos; hitMat = m; break;
            }
            t += d * 0.86;
            if (t > tMax) break;
        }
    }

    // Ground plane shadow at Y = 0
    float shAlpha = saturate(c30.y);
    float shScale = c30.z;
    float shadowA = 0.0;
    if (shAlpha > 0.02 && !hit)
    {
        float3 Pelvis = c0.xyz;
        float3 Chest = float3(c1.zw, c2.x);
        float shCx = (Pelvis.x + Chest.x) * 0.5 + 3.5;
        float shCz = (Pelvis.z + Chest.z) * 0.5 - 2.0;
        float tg = ro.y / sinElev;
        float gz = ro.z + rayDir.z * tg;
        float2 ds = float2((ro.x - shCx) / (27.0 * shScale), (gz - shCz) / (23.0 * shScale));
        float d2 = dot(ds, ds);
        if (d2 < 1.85) shadowA = exp(-d2 * 2.15) * 0.24 * shAlpha;
    }

    float3 outRgb = float3(0, 0, 0);
    float outA = shadowA;

    if (hit)
    {
        float3 n = calcNormal(hitPos);
        int skin = (int)(c23.w + 0.5);
        float3 Mid = float3(c0.w, c1.xy);
        float3 Chest = float3(c1.zw, c2.x);
        float3 Neck = c2.yzw;
        float3 Head = c3.xyz;
        float3 FtL = float3(c5.zw, c6.x), FtR = float3(c7.w, c8.xy);
        float3 BkL = c10.xyz, BkR = c12.yzw;
        float3 T0 = c13.xyz;
        float3 EarL0 = c18.yzw, EarL1 = c19.xyz, EarR0 = float3(c19.w, c20.xy), EarR1 = float3(c20.zw, c21.x);
        float3 HeadR = c22.xyz, HeadU = c23.xyz, HeadF = c24.xyz;
        float3 BodyR = c25.xyz, BodyU = c26.xyz, BodyF = c27.xyz;

        float3 bp = hitPos - Mid;
        float3 bl = float3(dot(bp, BodyR), dot(bp, BodyU), dot(bp, BodyF));
        float3 hp = hitPos - Head;
        float3 hl = float3(dot(hp, HeadR), dot(hp, HeadU), dot(hp, HeadF));

        // Subtle fine directional plush fur micro-grain (high-craft collectible vinyl/plush finish)
        float furGrain = (sin(bl.x * 1.9 + sin(bl.z * 1.4) * 1.2) * cos(bl.y * 2.1 + bl.z * 0.8)) * 0.018;

        float3 col;
        float3 rimCol;
        float rimStr;
        float diffBoost;
        float specStr = 0.0;

        if (hitMat >= 5)
        {
            furGrain = 0.0;
            if (hitMat == 5)
            {
                col = float3(0.86, 0.14, 0.18); rimCol = float3(1.0, 0.48, 0.50); rimStr = 0.26; diffBoost = 0.30; specStr = 0.12;
            }
            else if (hitMat == 6)
            {
                col = float3(0.98, 0.79, 0.24); rimCol = float3(1.0, 0.97, 0.74); rimStr = 0.48; diffBoost = 0.34; specStr = 0.55;
                float tsB = (skin == 0) ? 0.89 : 1.12;
                float3 bellC = Neck * 0.48 + Chest * 0.52 + BodyF * (13.6 * tsB) - BodyU * 4.2;
                float by = dot(hitPos - bellC, BodyU);
                float bx = abs(dot(hitPos - bellC, BodyR));
                if (by < -1.1 && by > -2.3 && bx < 2.2) { col = float3(0.22, 0.14, 0.04); specStr = 0.0; }
            }
            else if (hitMat == 7)
            {
                float stripe = smoothstep(0.52, 0.86, sin((bl.z + bl.x) * 0.65));
                float knit = sin((bl.x - bl.y) * 2.4) * 0.025;
                col = float3(0.28, 0.72, 0.64) + stripe * float3(0.60, 0.20, 0.24) + knit;
                rimCol = float3(0.86, 0.98, 0.95); rimStr = 0.24; diffBoost = 0.28;
            }
            else if (hitMat == 8)
            {
                float sy = hl.y + saturate(c31.w) * 1.6;
                float lx = abs(hl.x) - 7.8;
                float ly = sy - 0.8;
                bool inLens = (hl.z > 19.2) && ((lx * lx) / (6.0 * 6.0) + (ly * ly) / (4.7 * 4.7) < 1.0);
                if (inLens)
                {
                    float sheen = smoothstep(1.5, 0.15, abs(lx * 0.75 - ly * 0.65 + 1.2));
                    float sheen2 = smoothstep(1.2, 0.2, abs(lx * 0.75 - ly * 0.65 - 2.4)) * 0.35;
                    col = float3(0.06, 0.075, 0.105) + (sheen + sheen2) * float3(0.48, 0.64, 0.82);
                    rimCol = float3(0.58, 0.82, 1.0); rimStr = 0.38; diffBoost = 0.16; specStr = 0.45;
                }
                else
                {
                    col = float3(0.90, 0.68, 0.46); rimCol = float3(1.0, 0.90, 0.72); rimStr = 0.44; diffBoost = 0.34; specStr = 0.50;
                }
            }
            else if (hitMat == 9)
            {
                col = float3(0.99, 0.549, 0.102); rimCol = float3(1.0, 0.84, 0.52); rimStr = 0.34; diffBoost = 0.30; specStr = 0.24;
            }
            else if (hitMat == 10)
            {
                col = float3(0.361, 0.231, 0.118); rimCol = float3(0.62, 0.48, 0.34); rimStr = 0.18; diffBoost = 0.22; specStr = 0.05;
            }
            else if (hitMat == 11)
            {
                col = float3(0.278, 0.722, 0.337); rimCol = float3(0.74, 0.96, 0.70); rimStr = 0.28; diffBoost = 0.28; specStr = 0.16;
            }
            else if (hitMat == 12)
            {
                col = float3(0.965, 0.784, 0.298); rimCol = float3(1.0, 0.95, 0.72); rimStr = 0.48; diffBoost = 0.34; specStr = 0.60;
            }
            else if (hitMat == 13)
            {
                col = float3(0.910, 0.231, 0.333); rimCol = float3(1.0, 0.68, 0.74); rimStr = 0.42; diffBoost = 0.30; specStr = 0.72;
            }
            else if (hitMat == 14)
            {
                col = float3(0.169, 0.180, 0.208); rimCol = float3(0.56, 0.60, 0.68); rimStr = 0.34; diffBoost = 0.24; specStr = 0.22;
            }
            else if (hitMat == 16)
            {
                float centerSoft = smoothstep(2.4, 0.2, abs(hl.x)) * 0.08;
                col = float3(1.0, 0.553 + centerSoft, 0.659 + centerSoft); rimCol = float3(1.0, 0.84, 0.88); rimStr = 0.32; diffBoost = 0.32; specStr = 0.42;
            }
            else if (hitMat == 17)
            {
                float mFishS = saturate(c32.w);
                float fsS = 0.25 + 0.75 * mFishS;
                float hsqS = saturate(c31.w);
                float fx0S = hl.x;
                float fy0S = (hl.y + hsqS * 2.0) + 7.3;
                float fzS = hl.z - 20.2;
                float fxS = fx0S * 0.9903 + fy0S * 0.1392;
                float fyS = -fx0S * 0.1392 + fy0S * 0.9903;
                float bellyT = smoothstep(1.8 * fsS, -1.9 * fsS, fyS);
                col = lerp(float3(0.95, 0.66, 0.22), float3(0.99, 0.93, 0.80), bellyT);
                float tailT = smoothstep(-3.8 * fsS, -6.6 * fsS, fxS);
                float dorsalT = smoothstep(1.4 * fsS, 2.5 * fsS, fyS);
                col = lerp(col, float3(0.86, 0.50, 0.16), saturate(tailT + dorsalT * 0.65));
                float eyeD = length(float2(fxS - 5.1 * fsS, fyS - 0.55 * fsS));
                if (abs(fzS) > 0.6 * fsS)
                {
                    float eyeM = smoothstep(1.0 * fsS, 0.58 * fsS, eyeD);
                    col = lerp(col, float3(0.16, 0.09, 0.05), eyeM);
                }
                rimCol = float3(1.0, 0.94, 0.76); rimStr = 0.34; diffBoost = 0.30; specStr = 0.26;
            }
            else
            {
                col = float3(0.96, 0.56, 0.70); rimCol = float3(1.0, 0.86, 0.91); rimStr = 0.30; diffBoost = 0.28; specStr = 0.16;
            }
        }
        else if (skin == 0) // Refined Seal-Point Siamese
        {
            col = float3(0.945, 0.895, 0.805) + furGrain;
            rimCol = float3(1.0, 0.97, 0.90); rimStr = 0.22; diffBoost = 0.25;
            if (hitMat == 2)
            {
                // Velvet espresso ear + soft warm mocha-pink inner ear concavity!
                col = float3(0.22, 0.155, 0.125) + furGrain * 0.5;
                rimCol = float3(0.60, 0.48, 0.39); rimStr = 0.28;
                float frontFace = saturate(dot(n, HeadF));
                float3 eBase = (hl.x >= 0.0) ? EarL0 : EarR0;
                float3 eTip  = (hl.x >= 0.0) ? EarL1 : EarR1;
                float3 eAxis = eTip - eBase;
                float eLen2 = max(dot(eAxis, eAxis), 1e-4);
                float eh = saturate(dot(hitPos - eBase, eAxis) / eLen2);
                float innerEar = smoothstep(0.42, 0.82, frontFace) * smoothstep(0.06, 0.26, eh) * smoothstep(0.86, 0.48, eh);
                col = lerp(col, float3(0.56, 0.40, 0.34), innerEar * 0.82);
            }
            else if (hitMat == 3)
            {
                // Smoothly feathered chocolate socks instead of hard cut!
                float dPawMin = min(min(length(hitPos - FtL), length(hitPos - FtR)), min(length(hitPos - BkL), length(hitPos - BkR)));
                float sock = smoothstep(10.5, 4.2, dPawMin);
                col = lerp(col, float3(0.21, 0.15, 0.12), sock);
                rimCol = lerp(rimCol, float3(0.56, 0.45, 0.37), sock); rimStr = lerp(0.22, 0.28, sock);
            }
            else if (hitMat == 4)
            {
                float td = length(hitPos - T0);
                float tipGrad = smoothstep(4.0, 20.0, td);
                col = lerp(float3(0.42, 0.33, 0.27), float3(0.19, 0.135, 0.11), tipGrad) + furGrain * 0.4;
                rimCol = float3(0.56, 0.45, 0.37); rimStr = 0.28;
            }
            else if (hitMat == 1)
            {
                // Feathered seal-point mask with warm toasted caramel transition halo
                float rFace = length(float2(hl.x * 0.96, hl.y + 0.8));
                float outerMask = smoothstep(4.5, 13.5, hl.z) * smoothstep(17.5, 9.2, rFace);
                float coreMask  = smoothstep(7.2, 15.2, hl.z) * smoothstep(13.8, 5.8, rFace);
                col = lerp(col, float3(0.46, 0.35, 0.28), outerMask * 0.55);
                col = lerp(col, float3(0.195, 0.14, 0.11), coreMask);
                // Soft rosy blush hint on lower cheeks
                float blush = smoothstep(11.0, 17.0, hl.z) * smoothstep(5.5, 1.5, length(float2(abs(hl.x) - 10.2, hl.y + 3.8)));
                col = lerp(col, float3(0.86, 0.56, 0.52), blush * 0.16);
            }
            else if (hitMat == 0)
            {
                float saddle = smoothstep(-2.5, 6.8, bl.y) * smoothstep(15.0, 4.2, abs(bl.x)) * smoothstep(15.5, -1.5, bl.z);
                col = lerp(col, float3(0.47, 0.38, 0.31), saddle * 0.70);
                // Creamy plush chest highlight
                float chestCream = smoothstep(5.0, 12.5, bl.z) * smoothstep(10.0, 2.0, abs(bl.x)) * smoothstep(-5.0, 2.5, bl.y);
                col = lerp(col, float3(0.98, 0.945, 0.88), chestCream * 0.42);
            }
        }
        else // skin == 1: Refined Chonky Black-Smoke Ghost Tabby
        {
            col = float3(0.215, 0.222, 0.236) + furGrain * 0.9;
            rimCol = float3(0.68, 0.71, 0.76); rimStr = 0.36; diffBoost = 0.26;
            if (hitMat == 3)
            {
                float dPawMin = min(min(length(hitPos - FtL), length(hitPos - FtR)), min(length(hitPos - BkL), length(hitPos - BkR)));
                float sock = smoothstep(10.0, 4.2, dPawMin);
                col = lerp(col, float3(0.058, 0.062, 0.070), sock);
            }
            else if (hitMat == 2)
            {
                col = float3(0.095, 0.100, 0.110);
                float frontFace = saturate(dot(n, HeadF));
                float3 eBase = (hl.x >= 0.0) ? EarL0 : EarR0;
                float3 eTip  = (hl.x >= 0.0) ? EarL1 : EarR1;
                float3 eAxis = eTip - eBase;
                float eh = saturate(dot(hitPos - eBase, eAxis) / max(dot(eAxis, eAxis), 1e-4));
                float innerEar = smoothstep(0.42, 0.82, frontFace) * smoothstep(0.06, 0.26, eh) * smoothstep(0.84, 0.45, eh);
                col = lerp(col, float3(0.36, 0.34, 0.36), innerEar * 0.82);
            }
            else if (hitMat == 4)
            {
                float td = length(hitPos - T0);
                float ring = smoothstep(-0.08, 0.35, sin(td * 0.76));
                float tip = smoothstep(28.0, 38.0, td);
                col = lerp(col, float3(0.055, 0.058, 0.066), max(ring, tip));
            }
            else if (hitMat == 1)
            {
                // Soft silver-smoke cheek & muzzle dust + crisp forehead M-stripes + eye-corner tabby wings
                float cheekDust = smoothstep(2.0, -8.5, hl.y) * smoothstep(6.0, 15.5, abs(hl.x)) * 0.28;
                float muzzleSilver = smoothstep(11.0, 17.5, hl.z) * smoothstep(7.5, 2.2, length(float2(hl.x * 0.8, hl.y + 5.2)));
                col += float3(0.14, 0.145, 0.158) * cheekDust;
                col = lerp(col, float3(0.36, 0.37, 0.395), muzzleSilver * 0.42);
                float mStripe = (hl.y > 4.2 && hl.z > 3.5 && abs(hl.x) < 13.0) ? smoothstep(0.22, 0.62, cos(hl.x * 0.76)) * smoothstep(15.5, 8.0, hl.y) : 0.0;
                float cStripe = (hl.y < 2.2 && hl.y > -8.5 && abs(hl.x) > 8.2) ? smoothstep(0.20, 0.58, sin(hl.y * 0.88)) : 0.0;
                col = lerp(col, float3(0.055, 0.058, 0.066), max(mStripe, cStripe));
            }
            else if (hitMat == 0)
            {
                float flankSheen = smoothstep(5.0, -6.5, bl.y) * 0.46;
                col += float3(0.115, 0.122, 0.132) * flankSheen;
                float spine = smoothstep(5.8, 2.0, abs(bl.x)) * smoothstep(3.0, 8.5, bl.y);
                float wave = sin(bl.z * 0.46 + abs(bl.x) * 0.22 + sin(bl.y * 0.28) * 1.0);
                float ribs = smoothstep(0.18, 0.62, wave) * smoothstep(-9.5, -0.5, bl.y);
                float stripe = max(spine, ribs * smoothstep(14.0, 6.5, bl.z));
                col = lerp(col, float3(0.052, 0.056, 0.064), stripe);
                // Fluffy silvery chest ruff
                float ruff = smoothstep(4.2, 12.2, bl.z) * smoothstep(10.0, 2.2, abs(bl.x)) * smoothstep(-6.8, 1.5, bl.y) * smoothstep(7.8, 2.2, bl.y);
                col = lerp(col, float3(0.72, 0.74, 0.77), ruff * 0.74);
            }
        }

        // Studio 3-point soft velvet lighting (wrapped key + warm fill + sky hemi + velvet Fresnel rim + 2-tap AO)
        float3 keyDir = normalize(float3(-0.42, 0.72, 0.55));
        float3 fillDir = normalize(float3(0.65, 0.22, 0.42));
        float ndlWrap = saturate((dot(n, keyDir) + 0.28) / 1.28);
        float ndlFill = saturate(dot(n, fillDir)) * 0.16;
        float hemi = 0.5 + 0.5 * n.y;
        float ndv = saturate(dot(n, viewDir));
        float fresnel = pow(1.0 - ndv, 2.4);
        float ao1 = clamp(mapOnly(hitPos + n * 2.8) / 2.8, 0.28, 1.0);
        float ao2 = clamp(mapOnly(hitPos + n * 7.2) / 7.2, 0.38, 1.0);
        float ao = 0.48 + 0.52 * (ao1 * 0.62 + ao2 * 0.38);

        float shade = (0.68 + ndlWrap * (diffBoost + 0.06) + ndlFill + hemi * 0.14) * ao;
        outRgb = col * shade + rimCol * (fresnel * rimStr);
        if (specStr > 0.01)
        {
            float3 halfV = normalize(keyDir + viewDir);
            float spec = pow(saturate(dot(n, halfV)), 28.0) * specStr;
            outRgb += float3(1.0, 0.98, 0.94) * spec;
        }
        float nw = saturate(c32.z);
        if (nw > 0.001)
        {
            float3 lampDir = normalize(float3(0.75, 0.35, 0.55));
            float lampNdl = saturate(dot(n, lampDir));
            float lampRim = pow(1.0 - ndv, 2.2) * (0.28 + 0.72 * lampNdl);
            float3 lampCol = float3(1.0, 0.74, 0.42);
            outRgb = lerp(outRgb, outRgb * float3(1.03, 0.96, 0.86), nw * 0.24) + lampCol * (lampRim * 0.34 * nw);
        }

        // 3D Surface-Projected Face (Jewel Layered Eyes, Sculpted Nose, :3 Cat Smile, Forehead Spinner)
        if (hitMat == 1 && hl.z > 4.0)
        {
            float hLen = length(hl) + 1e-5;
            float az = atan2(hl.x, hl.z);
            float el = asin(clamp(hl.y / hLen, -1.0, 1.0));
            float side = (az >= 0.0) ? 1.0 : -1.0;
            float2 ev = float2((az - side * 0.43) * 21.0, (el - 0.045) * 18.5);
            float eyeR = 5.45;
            float distToEye = length(ev);

            if (distToEye < eyeR + 2.4)
            {
                float3 irisTop = (skin == 0) ? float3(0.18, 0.48, 0.84) : float3(0.48, 0.62, 0.16);
                float3 irisMid = (skin == 0) ? float3(0.46, 0.78, 0.98) : float3(0.84, 0.89, 0.40);
                float3 irisGlow = (skin == 0) ? float3(0.76, 0.94, 1.00) : float3(0.95, 0.97, 0.64);
                float3 pu = (skin == 0) ? float3(0.03, 0.05, 0.10) : float3(0.04, 0.045, 0.055);
                float3 lid = (skin == 1) ? float3(0.86, 0.90, 0.48) : float3(0.17, 0.105, 0.08);

                if (c29.x > 0.4)
                {
                    float ang = atan2(ev.y, ev.x) + c29.y * 7.5 * side;
                    float m = smoothstep(eyeR + 0.35, eyeR - 0.55, distToEye) * smoothstep(0.15, 0.55, sin(distToEye * 1.85 - ang));
                    outRgb = lerp(outRgb, float3(0.96, 0.78, 0.26), m);
                }
                else if (c28.w > 0.45)
                {
                    float arcY = cos(clamp(ev.x / (eyeR * 0.95), -1.0, 1.0) * 1.45) * 2.4 - 0.6;
                    float m = smoothstep(1.38, 0.48, abs(ev.y - arcY)) * smoothstep(eyeR, eyeR - 1.1, abs(ev.x));
                    outRgb = lerp(outRgb, lid, m);
                }
                else if (c28.x < 0.20)
                {
                    float arcY = -cos(clamp(ev.x / (eyeR * 0.9), -1.0, 1.0) * 1.4) * 1.8 + 0.4;
                    float m = smoothstep(1.28, 0.45, abs(ev.y - arcY)) * smoothstep(eyeR * 0.95, eyeR * 0.72, abs(ev.x));
                    outRgb = lerp(outRgb, lid, m);
                }
                else
                {
                    float openScale = clamp(c28.x, 0.22, 1.0);
                    float2 evS = float2(ev.x, ev.y / openScale);
                    float dEye = length(evS);

                    // Subtle dark feline eyeliner rim around eye socket
                    float rimMask = smoothstep(eyeR + 0.95, eyeR + 0.15, dEye) * smoothstep(eyeR - 0.65, eyeR + 0.15, dEye);
                    outRgb = lerp(outRgb, float3(0.06, 0.05, 0.055), rimMask * 0.65);

                    float inside = smoothstep(eyeR + 0.28, eyeR - 0.28, dEye);
                    if (inside > 0.01)
                    {
                        // Jewel layered iris: deep top lid shadow -> vibrant mid -> translucent lower caustic crescent
                        float vertT = saturate((evS.y / eyeR) * 0.5 + 0.5);
                        float3 irisCol = lerp(irisMid, irisTop, smoothstep(0.35, 0.92, vertT));
                        float lowerCrescent = smoothstep(-0.15, -0.78, evS.y / eyeR) * smoothstep(eyeR * 0.98, eyeR * 0.48, dEye);
                        irisCol = lerp(irisCol, irisGlow, lowerCrescent * 0.65);
                        // Limbal ring near outer edge of iris for glassy depth
                        float limbal = smoothstep(eyeR * 0.66, eyeR * 0.98, dEye);
                        irisCol = lerp(irisCol, irisTop * 0.52, limbal * 0.58);

                        // Feline gently oval tracking pupil
                        float2 pv = float2(evS.x - c28.y * 2.55, evS.y + c28.z * 2.15);
                        float dP = length(float2(pv.x * 1.12, pv.y * 0.96));
                        float pm = smoothstep(eyeR * 0.57 + 0.28, eyeR * 0.57 - 0.28, dP);
                        float3 hcol = lerp(irisCol, pu, pm);

                        // Crisp dual catchlights (main glossy star + tiny lower-right jewel sparkle)
                        float spec1 = smoothstep(1.42, 0.42, length(pv + float2(1.55, -1.55)));
                        float spec2 = smoothstep(0.72, 0.20, length(pv + float2(-1.25, 1.35))) * 0.65;
                        hcol = lerp(hcol, float3(1.0, 1.0, 1.0), saturate(spec1 + spec2));
                        outRgb = lerp(outRgb, hcol, inside);
                    }
                }
            }

            // Sculpted tiny feline nose + delicate ':3' smile line when mouth is closed
            float2 nv = float2(az * 21.0, (el + 0.225) * 18.5);
            if (c29.z > 0.12)
            {
                float2 msz = float2(2.8 + c29.z * 2.0, 1.8 + c29.z * 4.4);
                float mm = smoothstep(1.06, 0.84, length(float2(nv.x, nv.y + 2.2) / msz));
                if (mm > 0.01)
                {
                    float tongue = smoothstep(0.1, -0.45, (nv.y + 2.2) / msz.y);
                    outRgb = lerp(outRgb, float3(0.55 + 0.40 * tongue, 0.12 + 0.38 * tongue, 0.18 + 0.36 * tongue), mm);
                }
            }
            if (c29.z <= 0.12 || c32.w > 0.05)
            {
                // Rounded inverted-triangle cat nose with soft top glint
                float nx = abs(nv.x) / (2.05 + saturate(nv.y * 0.32) * 0.65);
                float ny = (nv.y - 0.15) / 1.35;
                float nd = length(float2(nx, ny));
                float nm = smoothstep(1.05, 0.68, nd);
                if (nm > 0.01)
                {
                    float3 noseCol = (skin == 0) ? float3(0.16, 0.11, 0.105) : float3(0.09, 0.085, 0.095);
                    float noseGlint = smoothstep(0.75, 0.15, length(nv - float2(-0.35, 0.55)));
                    noseCol = lerp(noseCol, float3(0.45, 0.38, 0.38), noseGlint * 0.45);
                    outRgb = lerp(outRgb, noseCol, nm);
                }
            }
            if (c29.z <= 0.12)
            {
                // Subtle delicate ':3' feline mouth curve beneath nose
                float2 mv = float2(abs(nv.x) - 1.55, nv.y + 2.05);
                float mouthArc = abs(length(mv) - 1.65);
                float mouthMask = smoothstep(0.46, 0.14, mouthArc) * smoothstep(0.45, -0.35, mv.y) * smoothstep(3.4, 2.6, abs(nv.x));
                float philtrum = smoothstep(0.36, 0.12, abs(nv.x)) * smoothstep(-0.7, -1.2, nv.y) * smoothstep(-2.4, -1.7, nv.y);
                float mAll = max(mouthMask, philtrum) * 0.52;
                if (mAll > 0.01)
                {
                    float3 mCol = (skin == 0) ? float3(0.10, 0.07, 0.06) : float3(0.03, 0.03, 0.035);
                    outRgb = lerp(outRgb, mCol, mAll);
                }
            }

            if (c29.w > 0.05 && el > 0.15)
            {
                float2 sv = float2(az * 21.0, (el - 0.54) * 19.0);
                float sr = length(sv);
                if (sr > 2.0 && sr < 9.5)
                {
                    float sAng = atan2(sv.y, sv.x) + c30.x;
                    float sector = frac(sAng / 6.2831853);
                    float fIdx = frac(sector * 8.0);
                    float dotD = length(float2(abs(fIdx - 0.5) * sr * 0.78, abs(sr - 5.4)));
                    float m = smoothstep(1.50, 0.72, dotD) * c29.w;
                    if (m > 0.01) outRgb = lerp(outRgb, float3(1,1,1) * (0.28 + 0.72 * (1.0 - sector)), m);
                }
            }
        }
        outRgb = saturate(outRgb);
        outA = 1.0;
    }
    else if (minDist < outlineLimit)
    {
        float borderAlpha = smoothstep(outlineWorld + aaWorld, outlineWorld - aaWorld, minDist);
        float haloAlpha = smoothstep(outlineLimit, outlineWorld, minDist) * 0.13;
        float bgShadowA = max(shadowA, haloAlpha);
        float totalA = borderAlpha + bgShadowA * (1.0 - borderAlpha);
        if (totalA > 1e-4)
        {
            outRgb = (float3(0.985, 0.985, 0.980) * borderAlpha) / totalA;
            outA = totalA;
        }
    }

    return float4(outRgb * outA, outA);
}

// Pass 1: Single high-precision raymarch per 2x2 SSAA pixel (440x440) -> fast compile & blazing GPU throughput!
float4 PSMain(VSOut inp) : SV_Target
{
    return EvalSample(inp.pos.xy);
}

// Pass 2: Hardware 2x2 Box Resolve (440x440 -> 220x220 premultiplied BGRA)
Texture2D<float4> gSsaaTex : register(t0);
float4 PSResolve(VSOut inp) : SV_Target
{
    int2 b = int2(inp.pos.xy) * 2;
    float4 c = gSsaaTex.Load(int3(b, 0))
             + gSsaaTex.Load(int3(b + int2(1, 0), 0))
             + gSsaaTex.Load(int3(b + int2(0, 1), 0))
             + gSsaaTex.Load(int3(b + int2(1, 1), 0));
    return c * 0.25;
}
";
    }
}
