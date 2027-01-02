// 手元以前の撮り手。
// サーバー（pc_remote.py）が子として起こす常駐の小さな exe。外から何も落とさず、Windows に入っている .NET Framework 4 の csc で組む
// （サーバーが初めて使う時に <置き場>/screencap.exe へ組む＝組んだ物は git に入れない）。
//
// 撮る: DXGI Desktop Duplication（主の画面・GPU の写しを保ち、画面が変わっていなければ前の写しから切り出す）。
//       使えない・主の画面の外にかかる時は GDI の BitBlt。どちらも駄目（スクリーンセーバー・UAC・鍵の画面）なら失敗を返す
//       ＝サーバーは今までの撮り手（dxcam → ImageGrab・スクリーンセーバーを閉じる道）へ戻る。
//       範囲がまるごと別の画面の中なら、写しをその画面へ作り直す（写しは 1 つだけ＝PickOutput）。shot の c=OWNER＝撮る流れの番号。
// 縮める: 整数で箱の平均（k≧2）→ 端数は双線形（Python の reduce → BILINEAR と同じ形）。
// 固める: JPEG（WIC＝System.Windows.Media.Imaging）。
//
// やり取り（標準入力に1行・標準出力に頭 32 バイト＋中身）:
//   "shot L T W H OW OH [REF] [nv] [s=SID w=MS]" → 撮って OW×OH に縮め、番号を付けて覚える（最新 8 枚）。
//       REF＝この接続の1つ前の撮りの番号（中身＝変わったマス目の印）。nv＝動画の画像（使えなければ CPU の BGR）。
//       s=SID w=MS＝流れ SID がまだ見ていない画面の写しが無ければ、次の描き替えを MS（0〜200）まで待つ（DXGI の時だけ）。
//       状態の上の段（8 ビット目から）＝DXGI で前に取ってから描き替わった回数＋1。t1＝待った µs・t2＝撮って縮める µs
//   "enc ID Q"           → 覚えた画像 ID（CPU の BGR の画像だけ・NV12 は -2）を質 Q の JPEG に。中身＝JPEG。
//   "vsub TAG SID ID KBPS FPS KEY [sw]"・"venc SID ID KBPS FPS KEY [sw]"・"vend SID" → H.264（以前の下の説明）
//   "quit"               → 終わる。
//   頭: "KSC1" 状態(int32: 1=DXGI 2=GDI 0=enc の成功・負=失敗) 番号(int32) 値(8 バイト・縮めた画像の中身の値)
//       t1(int32 マイクロ秒) t2(int32) 長さ(int32)
// 起こし方: 引数なし＝上のやり取り・"nogpu"＝同じで GPU の縮めを使わない（サーバーが GPU の道で落ち続けると見た時）。
// 試し: gbench 画像.png OW OH N [RX RY RW RH]（GPU と CPU の縮め・NV12 を比べる・画面が要らない）・dtest（マス目の印・写しの形式）
// 試し: screencap.exe bench L T W H OW OH Q N → 各段のミリ秒を出す。
// "audio"＝音の撮り手（映す方とは別のプロセス・やり取りはファイルの終わりの class Aud の説明）。試し: atest・arec・abeep・aacdump・aacenc
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading.Tasks;
using System.Windows.Media;
using System.Windows.Media.Imaging;

static unsafe class ScreenCap
{
    // ---- COM の表（vtable）を番号で呼ぶ ----
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int QI(IntPtr self, ref Guid iid, out IntPtr o);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate uint Rel(IntPtr self);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int GetIdx(IntPtr self, uint i, out IntPtr o);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int GetOne(IntPtr self, out IntPtr o);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int GetDescP(IntPtr self, IntPtr desc);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate void GetDescV(IntPtr self, IntPtr desc);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int Dup(IntPtr self, IntPtr device, out IntPtr o);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int Acquire(IntPtr self, uint ms, IntPtr info, out IntPtr res);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int NoArg(IntPtr self);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int CreateTex(IntPtr self, IntPtr desc, IntPtr init, out IntPtr o);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate void CopyRes(IntPtr self, IntPtr dst, IntPtr src);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int MapF(IntPtr self, IntPtr res, uint sub, uint type, uint flags, IntPtr mapped);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate void UnmapF(IntPtr self, IntPtr res, uint sub);

    static T Fn<T>(IntPtr obj, int slot) where T : class
    {
        IntPtr vt = Marshal.ReadIntPtr(obj);
        return Marshal.GetDelegateForFunctionPointer(Marshal.ReadIntPtr(vt, slot * IntPtr.Size), typeof(T)) as T;
    }
    static void Release(ref IntPtr p) { if (p != IntPtr.Zero) { Fn<Rel>(p, 2)(p); p = IntPtr.Zero; } }

    [DllImport("dxgi.dll")] static extern int CreateDXGIFactory1(ref Guid iid, out IntPtr f);
    [DllImport("d3d11.dll")] static extern int D3D11CreateDevice(IntPtr adapter, int driverType, IntPtr sw, uint flags,
        IntPtr levels, uint n, uint sdk, out IntPtr dev, out int level, out IntPtr ctx);
    [DllImport("user32.dll")] static extern bool SetProcessDpiAwarenessContext(IntPtr v);
    [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr h);
    [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr h, IntPtr dc);
    [DllImport("gdi32.dll")] static extern IntPtr CreateCompatibleDC(IntPtr dc);
    [DllImport("gdi32.dll")] static extern bool DeleteDC(IntPtr dc);
    [DllImport("gdi32.dll")] static extern IntPtr SelectObject(IntPtr dc, IntPtr o);
    [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr o);
    [DllImport("gdi32.dll")] static extern bool BitBlt(IntPtr d, int x, int y, int w, int h, IntPtr s, int sx, int sy, uint rop);
    [DllImport("gdi32.dll")] static extern IntPtr CreateDIBSection(IntPtr dc, byte[] bmi, uint usage, out IntPtr bits, IntPtr sec, uint off);
    // 映す画面を選ぶ（マルチモニター）
    [StructLayout(LayoutKind.Sequential)] struct RECT { public int l, t, r, b; }
    [StructLayout(LayoutKind.Sequential)] struct MONINFO { public int cb; public RECT mon, work; public int flags; }
    [DllImport("user32.dll")] static extern IntPtr MonitorFromRect(ref RECT r, uint flags);
    [DllImport("user32.dll")] static extern bool GetMonitorInfoW(IntPtr hm, ref MONINFO mi);

    static Guid IID_Factory1 = new Guid("770aae78-f26f-4dba-a829-253c83d1b387");
    static Guid IID_Output1 = new Guid("00cddea8-939b-4b83-a340-a685226666cc");
    static Guid IID_Tex2D = new Guid("6f15aaf2-d208-4e89-9ab4-489535d34f9c");

    const int WAIT_TIMEOUT = unchecked((int)0x887A0027);

    // ---- DXGI の状態 ----
    static IntPtr dev, ctx, dup, staging;
    static int ox, oy, dw, dh;          // 写している画面の左上と大きさ（古い版主の画面だけ）
    static int wantL, wantT;            // 写したい画面の左上（0,0＝主の画面）。DxOpen がこの画面を探す・無ければ主の画面
    static bool haveFrame;              // staging に画面の写しがある
    static long dxFailAt = -1;          // 作れなかった・失った時刻（ms）
    static Stopwatch clock = Stopwatch.StartNew();

    static void DxClose()
    {
        if (ctx != IntPtr.Zero && staging != IntPtr.Zero && mapped != IntPtr.Zero) { Fn<UnmapF>(ctx, 15)(ctx, staging, 0); mapped = IntPtr.Zero; }
        mapped = IntPtr.Zero;
        GpuDrop(); Release(ref deskSrv); Release(ref deskTex);   // GPU の物は device と一緒に（作り直した device で作り直す）
        Release(ref staging); Release(ref dup); Release(ref ctx); Release(ref dev);
        haveFrame = false;
        stagingStale = false;
        deskTexSeq = -1;
        reuse = null;
    }

    // HDR を入れた画面では DDA の画像が R16G16B16A16_FLOAT（10・1 画素 8 バイト）になりうる＝CPU の縮め
    // （1 画素 4 バイト決め打ち）が崩れた画像を出す。8 ビットの BGRA 系（87 B8G8R8A8_UNORM・88 B8G8R8X8_UNORM・90 B8G8R8A8_TYPELESS・
    // 91 B8G8R8A8_UNORM_SRGB＝wine の include/dxgiformat.idl で確かめた）以外は DXGI を諦めて GDI で撮る。
    // 作り直すたびに最初の画像を待つ（200ms）＝DX_BADFMT_WAIT_MS の間は DXGI を作り直さない（HDR を切れば次の作り直しで DXGI に戻る）
    class BadFormat : Exception { public BadFormat(string m) : base(m) { } }
    const long DX_BADFMT_WAIT_MS = 60000;
    static bool dxBadFmt;

    // スクリーンセーバーが動いている間は入力のデスクトップが
    // "Screen-saver" に替わり、DuplicateOutput が E_ACCESSDENIED（0x80070005）を返す（SYSTEM でなければ写せない）。サーバーが
    // スクリーンセーバーを閉じればすぐ作れる＝3 秒待たず DX_DENIED_WAIT_MS で作り直す（待つ間は GDI・鍵の画面の間もサーバーが 1 秒に 1 回しか聞かない）
    const int E_ACCESSDENIED = unchecked((int)0x80070005);
    const long DX_DENIED_WAIT_MS = 200;
    static bool dxDenied;

    static bool Fmt8(int fmt) { return fmt == 87 || fmt == 88 || fmt == 90 || fmt == 91; }

    // D3D11_TEXTURE2D_DESC の Format（16 バイト目）を見る（dtest が desc を偽って確かめる）
    static void CheckFormat(IntPtr desc)
    {
        int fmt = Marshal.ReadInt32(desc, 16);
        if (!Fmt8(fmt)) throw new BadFormat("写しの形式が " + fmt + "（HDR？）＝GDI で撮ります");
    }

    static bool DxOpen()
    {
        if (dup != IntPtr.Zero) return true;
        // 失った後は 3 秒待ってから作り直す（写しの形式が違った後は DX_BADFMT_WAIT_MS）
        if (dxFailAt >= 0 && clock.ElapsedMilliseconds - dxFailAt < (dxBadFmt ? DX_BADFMT_WAIT_MS : dxDenied ? DX_DENIED_WAIT_MS : 3000)) return false;
        IntPtr fac = IntPtr.Zero, ad = IntPtr.Zero, outp = IntPtr.Zero, out1 = IntPtr.Zero;
        bool wasDenied = dxDenied;   // 拒まれ続ける間（鍵の画面）は記録を初回だけ（サーバーの毎分 20 行の上限を埋めない）
        dxDenied = false;
        try
        {
            if (CreateDXGIFactory1(ref IID_Factory1, out fac) < 0) throw new Exception("factory");
            IntPtr desc = Marshal.AllocHGlobal(128);
            try
            {
                // 写したい画面（wantL・wantT が左上）を探す。無い（抜いた・並びが替わった）時は主の画面（0,0）へ戻す
                bool turned = false;   // 写したい場所に画面はあるが回してある（DXGI の写しは回っていない画面だけ）
                for (int pass = 0; pass < 2 && out1 == IntPtr.Zero; pass++)
                {
                    if (pass == 1)
                    {
                        if (wantL == 0 && wantT == 0) break;
                        Note("DXGI: 写したい画面（" + wantL + "," + wantT + "）が" + (turned ? "回してある" : "無い") + "＝主の画面へ");
                        // 回した画面は 5 分（場所と大きさが替われば すぐ）替え直さない（GDI で撮る）。
                        // 2 巡目: 無い画面（電源を切った・挿し直し）は 10 秒だけ＝同じ場所に戻れば DXGI へ戻る
                        NoOutput(clock.ElapsedMilliseconds + (turned ? NO_TURNED_MS : NO_FOUND_MS));
                    }
                    for (uint a = 0; out1 == IntPtr.Zero && Fn<GetIdx>(fac, 7)(fac, a, out ad) >= 0; a++)
                    {
                        for (uint o = 0; Fn<GetIdx>(ad, 7)(ad, o, out outp) >= 0; o++)
                        {
                            // DXGI_OUTPUT_DESC: 名前 64 バイト・RECT（左 上 右 下）・AttachedToDesktop・Rotation・HMONITOR
                            Fn<GetDescP>(outp, 7)(outp, desc);
                            int l = Marshal.ReadInt32(desc, 64), t = Marshal.ReadInt32(desc, 68), r = Marshal.ReadInt32(desc, 72), b = Marshal.ReadInt32(desc, 76);
                            int rot = Marshal.ReadInt32(desc, 84);
                            if (l == wantL && t == wantT && !(rot == 1 || rot == 0)) turned = true;
                            if (l == wantL && t == wantT && (rot == 1 || rot == 0))
                            {
                                Guid g = IID_Output1;
                                if (Fn<QI>(outp, 0)(outp, ref g, out out1) >= 0) { ox = l; oy = t; dw = r - l; dh = b - t; Release(ref outp); break; }
                            }
                            Release(ref outp);
                        }
                        if (out1 == IntPtr.Zero) Release(ref ad);
                    }
                }
            }
            finally { Marshal.FreeHGlobal(desc); }
            if (out1 == IntPtr.Zero) throw new Exception("no primary output");
            int lv;
            // 0＝D3D_DRIVER_TYPE_UNKNOWN（この adapter で）・0x20＝BGRA_SUPPORT・7＝SDK の版
            if (D3D11CreateDevice(ad, 0, IntPtr.Zero, 0x20, IntPtr.Zero, 0, 7, out dev, out lv, out ctx) < 0) throw new Exception("device");
            devLevel = lv;   // GPU で縮めるのは 11_0（0xb000）から
            int hr = Fn<Dup>(out1, 22)(out1, dev, out dup);
            if (hr < 0) { dxDenied = hr == E_ACCESSDENIED; throw new Exception("duplicate 0x" + hr.ToString("x")); }
            haveFrame = false;
            dxFailAt = -1;
            dxBadFmt = false;
            return true;
        }
        catch (Exception e)
        {
            if (!(dxDenied && wasDenied)) Note("DXGI: " + e.Message);
            DxClose();
            dxFailAt = clock.ElapsedMilliseconds;
            dxBadFmt = false;
            // 主でない画面を作れなかった（拒まれた＝鍵の画面の間は除く）＝その画面は 60 秒替えない・主の画面ですぐ作り直す
            if (!dxDenied && (wantL != 0 || wantT != 0))
            {
                NoOutput(clock.ElapsedMilliseconds + NO_OUTPUT_MS);
                dxFailAt = -1;
            }
            return false;
        }
        finally { Release(ref out1); Release(ref outp); Release(ref ad); Release(ref fac); }
    }

    static IntPtr mapped; static int mappedPitch;
    static bool firstNote = true;
    // 最後の撮りで DXGI から新しい画像を取れたら、前に取ってから画面が描き替わった回数
    // （AccumulatedFrames・0＝新しい画像なし＝前の写しのまま）。shot の答えの状態の上の段（8 ビット目から）でサーバーへ
    static int lastPresents;

    const int ACCESS_LOST = unchecked((int)0x887A0026);
    static bool lostOnce;   // DxUpdateOnce が「写しの権利を失った」を見た

    // 画面の最新の写しを staging に入れる（変わっていなければ前の写しのまま）。成功で true。
    // （PC で DXGI が 0x887A0026＝写しの権利を失った→ exe が -1 を返し、サーバーが exe を止めて 10 秒は
    // 古い撮り方に落ち、スマホは戻し手を開き直して約 1 秒止まった）: 机の切り替え・画面の設定の変化の一時的な物＝3 秒待たずに写しを
    // 作り直して1回だけ撮り直す（Sunshine と同じ）。鍵の画面・UAC で作り直せなければ今まで通り。
    // waitMs＝写しがある時に新しい画像を待つ上限（0＝待たない）。acquireUs＝待った µs
    static long acquireUs;

    static bool DxUpdate(uint waitMs)
    {
        lostOnce = false;
        bool ok = DxUpdateOnce(waitMs);
        if (!ok && lostOnce)
        {
            lostOnce = false;
            dxFailAt = -1;
            Note("DXGI: 写しの権利を失った＝作り直して撮り直す");
            ok = DxUpdateOnce(0);
        }
        return ok;
    }

    static bool DxUpdateOnce(uint waitMs)
    {
        acquireUs = 0;
        if (!DxOpen()) return false;
        IntPtr info = Marshal.AllocHGlobal(64);
        try
        {
            // 写しがまだ無い時は少し待つ（作った直後は最初の画像が来るまで間がある＝dxcam はここで None を返し GDI に落ちていた）
            // 写しがある時は waitMs まで次の画像を待つ（画面の描き替えに合わせて撮る＝毎秒 60 枚で同じ画像の撮り・1こま飛ばしを作らない）
            bool had = haveFrame;
            var aw = Stopwatch.StartNew();
            lastPresents = 0;
            while (true)
            {
                // 写しがまだ無い時も 200ms の残りで待ち直す（最初の知らせがマウスだけでも GDI へ落ちない）
                uint left = (uint)Math.Max(0L, (had ? (long)waitMs : 200L) - aw.ElapsedMilliseconds);
                IntPtr res = IntPtr.Zero, tex = IntPtr.Zero;
                bool got = false;
                int hr = Fn<Acquire>(dup, 8)(dup, left, info, out res);
                try
                {
                    if (hr == WAIT_TIMEOUT) break;
                    if (hr == ACCESS_LOST) lostOnce = true;
                    if (hr < 0) throw new Exception("acquire 0x" + hr.ToString("x"));
                    try
                    {
                        long lastPresent = Marshal.ReadInt64(info, 0);
                        int accumulated = Marshal.ReadInt32(info, 16);
                        if (!haveFrame && firstNote) { firstNote = false; Note("DXGI first: present=" + lastPresent + " frames=" + accumulated); }
                        // 中身の無い知らせ（マウスだけ）は写さない＝作った直後に黒い写しを本物として持たない
                        if (lastPresent != 0 || accumulated > 0)
                        {
                            Guid g = IID_Tex2D;
                            if (Fn<QI>(res, 0)(res, ref g, out tex) < 0) throw new Exception("tex");
                            bool toGpu = GpuReady();
                            if (toGpu)
                            {
                                // GPU で縮める間は写しを GPU の中（deskTex）へ。CPU で読む時（JPEG・突き合わせ）だけ staging へ写す
                                try { EnsureDesk(tex); }
                                catch (Exception e)
                                {
                                    if (DeviceLost(e) || e is BadFormat) throw;   // 形式が違う＝GDI へ（下の catch）
                                    GpuPause("写しを作れない（" + e.Message + "）");
                                    toGpu = false;
                                }
                            }
                            if (toGpu)
                            {
                                Fn<CopyRes>(ctx, 47)(ctx, deskTex, tex);
                                stagingStale = true;
                            }
                            else
                            {
                                if (staging == IntPtr.Zero) staging = NewStagingLike(tex);
                                if (mapped != IntPtr.Zero) { Fn<UnmapF>(ctx, 15)(ctx, staging, 0); mapped = IntPtr.Zero; }
                                Fn<CopyRes>(ctx, 47)(ctx, staging, tex);
                                stagingStale = false;
                            }
                            haveFrame = true;
                            deskSeq++;
                            if (toGpu) deskTexSeq = deskSeq;
                            lastPresents = Math.Max(1, Math.Min(255, accumulated));   // （測り）
                            got = true;
                        }
                    }
                    finally { Fn<NoArg>(dup, 14)(dup); }
                }
                finally { Release(ref tex); Release(ref res); }
                // マウスだけの知らせ（中身の描き替えなし）では待ちを終えない＝残りの時間で待ち直す
                // （止まった画面でカーソルが動く間に、撮りがマウスの速さで空回りしない）。写しがまだ無い時は 200ms まで
                if (got || (had && waitMs == 0) || aw.ElapsedMilliseconds >= (had ? (long)waitMs : 200L)) break;
            }
            if (had && waitMs > 0) acquireUs = Us(aw);
            return haveFrame;
        }
        catch (Exception e)
        {
            Note("DXGI: " + e.Message);
            DxClose();
            dxFailAt = clock.ElapsedMilliseconds;
            dxBadFmt = e is BadFormat;   // 形式が違う＝しばらく GDI で
            return false;
        }
        finally { Marshal.FreeHGlobal(info); }
    }

    static byte* DxMap()
    {
        if (mapped == IntPtr.Zero)
        {
            IntPtr m = Marshal.AllocHGlobal(16);
            try
            {
                int hr = Fn<MapF>(ctx, 14)(ctx, staging, 0, 1, 0, m);   // D3D11_MAP_READ
                if (hr < 0) throw new Exception("map 0x" + hr.ToString("x"));
                mapped = Marshal.ReadIntPtr(m, 0);
                mappedPitch = Marshal.ReadInt32(m, IntPtr.Size);
            }
            finally { Marshal.FreeHGlobal(m); }
        }
        return (byte*)mapped;
    }

    // ---- GDI ----
    static IntPtr gdiBmp, gdiBits, gdiDC; static int gdiW, gdiH;
    // 撮る範囲の一辺の上限（16384 では GDI の DIB が 1GB まで作れた・サーバーは 4096 で絞る）
    const int MAX_SIDE = 8192;

    static byte* Gdi(int l, int t, int w, int h, out int pitch)
    {
        pitch = w * 4;
        if (w <= 0 || h <= 0 || w > MAX_SIDE || h > MAX_SIDE) throw new Exception("dib size");
        if (gdiBmp == IntPtr.Zero || gdiW != w || gdiH != h)
        {
            if (gdiBmp != IntPtr.Zero) { DeleteObject(gdiBmp); gdiBmp = IntPtr.Zero; }
            if (gdiDC == IntPtr.Zero) gdiDC = CreateCompatibleDC(IntPtr.Zero);
            byte[] bmi = new byte[40];
            BitConverter.GetBytes(40).CopyTo(bmi, 0); BitConverter.GetBytes(w).CopyTo(bmi, 4); BitConverter.GetBytes(-h).CopyTo(bmi, 8);
            BitConverter.GetBytes((short)1).CopyTo(bmi, 12); BitConverter.GetBytes((short)32).CopyTo(bmi, 14);
            gdiBmp = CreateDIBSection(IntPtr.Zero, bmi, 0, out gdiBits, IntPtr.Zero, 0);
            if (gdiBmp == IntPtr.Zero) throw new Exception("dib");
            gdiW = w; gdiH = h;
        }
        IntPtr scr = GetDC(IntPtr.Zero);
        IntPtr old = SelectObject(gdiDC, gdiBmp);
        bool ok = BitBlt(gdiDC, 0, 0, w, h, scr, l, t, 0x00CC0020 | 0x40000000);   // SRCCOPY｜CAPTUREBLT（ImageGrab と同じ）
        SelectObject(gdiDC, old);
        ReleaseDC(IntPtr.Zero, scr);
        if (!ok) throw new Exception("bitblt");
        return (byte*)gdiBits;
    }

    // ---- 縮める（BGRA → BGR）----
    // nv＝GPU で縮めて NV12 にした画像（Y の段 pitch×h・続けて UV の段 pitch×h/2・pitch は 4 の倍数で余りは 0）。bgr か nv のどちらか
    class Frame { public int id, w, h; public byte[] bgr; public ulong hash; public byte[] nv; public int pitch; }

    // 中身の値（8 バイトずつ混ぜる・Shrink から分けた＝NV12 の画像も同じ形で）
    static ulong HashBytes(byte[] o)
    {
        fixed (byte* op = o)
        {
            ulong hsh = 1469598103934665603UL ^ (ulong)o.Length;
            ulong* q = (ulong*)op; long n8 = o.Length / 8;
            for (long i = 0; i < n8; i++) { hsh ^= q[i]; hsh *= 0x100000001b3UL; hsh ^= hsh >> 29; }
            for (long i = n8 * 8; i < o.Length; i++) { hsh ^= op[i]; hsh *= 0x100000001b3UL; }
            return hsh;
        }
    }

    static void Shrink(byte* src, int pitch, int sw, int sh, Frame f)
    {
        int ow = f.w, oh = f.h;
        int k = Math.Min(sw / ow, sh / oh);
        byte* s = src; int spitch = pitch, cw = sw, ch = sh, bpp = 4;
        byte[] mid = null;
        GCHandle hmid = default(GCHandle);
        try
        {
            if (k >= 2)
            {
                cw = sw / k; ch = sh / k;
                mid = new byte[cw * ch * 3];
                hmid = GCHandle.Alloc(mid, GCHandleType.Pinned);
                byte* m = (byte*)hmid.AddrOfPinnedObject();
                int kk = k * k, half = kk / 2;
                byte* src0 = src; int p0 = pitch, kx = k;
                Parallel.For(0, ch, y =>
                {
                    byte* drow = m + (long)y * cw * 3;
                    for (int x = 0; x < cw; x++)
                    {
                        int b = 0, g = 0, r = 0;
                        for (int j = 0; j < kx; j++)
                        {
                            byte* p = src0 + (long)(y * kx + j) * p0 + x * kx * 4;
                            for (int i = 0; i < kx; i++, p += 4) { b += p[0]; g += p[1]; r += p[2]; }
                        }
                        drow[0] = (byte)((b + half) / kk); drow[1] = (byte)((g + half) / kk); drow[2] = (byte)((r + half) / kk);
                        drow += 3;
                    }
                });
                s = m; spitch = cw * 3; bpp = 3;
            }
            byte[] o = new byte[ow * oh * 3];
            fixed (byte* op = o)
            {
                byte* od = op;
                if (cw == ow && ch == oh)
                {
                    byte* s1 = s; int sp1 = spitch, b1 = bpp;
                    Parallel.For(0, oh, y =>
                    {
                        byte* sr = s1 + (long)y * sp1; byte* dr = od + (long)y * ow * 3;
                        for (int x = 0; x < ow; x++, sr += b1, dr += 3) { dr[0] = sr[0]; dr[1] = sr[1]; dr[2] = sr[2]; }
                    });
                }
                else
                {
                    // 双線形（画素の真ん中を合わせる・16 ビットの固定小数）。表は GPU と同じ BilinTabs（式を1か所に）
                    uint[] tab = new uint[(ow + oh) * 2];
                    BilinTabs(cw, ch, ow, oh, tab);
                    byte* s2 = s; int sp2 = spitch, b2 = bpp, cw2 = cw, ch2 = ch;
                    Parallel.For(0, oh, y =>
                    {
                        int j0 = (int)tab[(ow + y) * 2], wy = (int)tab[(ow + y) * 2 + 1];
                        int j1 = ch2 == 1 ? 0 : j0 + 1;
                        byte* r0 = s2 + (long)j0 * sp2, r1 = s2 + (long)j1 * sp2;
                        byte* dr = od + (long)y * ow * 3;
                        for (int x = 0; x < ow; x++, dr += 3)
                        {
                            int i0 = (int)tab[x * 2], wx = (int)tab[x * 2 + 1], i1 = cw2 == 1 ? 0 : i0 + 1;
                            byte* a = r0 + i0 * b2; byte* b = r0 + i1 * b2; byte* c = r1 + i0 * b2; byte* d = r1 + i1 * b2;
                            for (int ci = 0; ci < 3; ci++)
                            {
                                int top = a[ci] * (256 - wx) + b[ci] * wx;
                                int bot = c[ci] * (256 - wx) + d[ci] * wx;
                                dr[ci] = (byte)((top * (256 - wy) + bot * wy + 32768) >> 16);
                            }
                        }
                    });
                }
            }
            f.hash = HashBytes(o);
            f.bgr = o;
        }
        finally { if (hmid.IsAllocated) hmid.Free(); }
    }

    // 使い回しの元（最後に DXGI の写しから作った画像）。画面の写しが替わらず（deskSeq が同じ）範囲・大きさ・形も同じなら縮め直さない
    class Reuse { public long seq; public int l, t, w, h; public bool nv; public Frame f; }
    static Reuse reuse;
    // 流れ（サーバーの接続・sid）→ 最後に渡した画面の写しの番号（その流れがまだ見ていない写しがあれば待たない＝2台で映しても食い合わない）
    static Dictionary<int, long> seen = new Dictionary<int, long>();

    static int Shot(int l, int t, int w, int h, Frame f, out long usGrab)
    {
        long usWait;
        return Shot(l, t, w, h, f, false, 0, -1, out usWait, out usGrab);
    }

    // nv＝動画の画像（GPU で NV12・使えなければ CPU の BGR）。waitMs・sid＝その流れが前の撮りで見た写しより新しい画像が無ければ、
    // waitMs まで新しい画像を待つ（DXGI の時だけ）。usWait＝待った µs・usGrab＝写し取り（待ちを除く）の µs
    // 範囲が今の写し（写している画面 ox・oy・dw・dh）の中に収まるか
    static bool InDesk(int l, int t, int w, int h)
    {
        return l >= ox && t >= oy && l - ox + w <= dw && t - oy + h <= dh;
    }

    // ---- 写す画面を範囲に合わせて替える ----
    // DXGI の写しは 1 つ（画面 1 枚分）だけ持つ＝速さは 1 枚の時と同じ。範囲がまるごと別の画面の中にあれば、その画面の写しへ作り直す。
    // 2 つの流れ（2 台のスマホ）が別々の画面を映す時は、今の画面を USE_HOLD_MS の内に使った別の流れがいる間は替えない（後から来た方は GDI＝
    // 遅いが映る・写しを毎枚作り直して両方を止めない）。2 つの画面にかかる範囲（Claude のウィンドウが跨ぐ等）は今まで通り GDI。
    static int shotOwner = -1;                            // 今の shot の流れ（"c=N"・無ければ -1）
    static Dictionary<int, long> deskUsers = new Dictionary<int, long>();   // 今の写しの画面を使った流れ → 時刻（ms）
    const long USE_HOLD_MS = 1000;
    const long SWITCH_GAP_MS = 1000;                      // 写しが無い間（作れない等）に流れが入れ替わって替え続けない間
    const long NO_OUTPUT_MS = 60000;                      // 見つかったのに作れなかった画面へ替え直さない間
    const long NO_TURNED_MS = 300000;                     // 回してある画面（場所と大きさが替われば すぐ替えに行く）
    const long NO_FOUND_MS = 10000;                       // 見つからなかった画面（電源を切った・挿し直しの途中）
    static long switchAt = -100000; static int switchOwner = -1;
    static int wantR, wantB;                              // 写したい画面の右と下（覚える時に使う）
    static int noL = int.MinValue, noT, noR, noB; static long noUntil = -1;

    // 写したい画面を「替えない画面」に覚え、主の画面へ戻す
    static void NoOutput(long until)
    {
        noL = wantL; noT = wantT; noR = wantR; noB = wantB; noUntil = until;
        wantL = 0; wantT = 0; wantR = 0; wantB = 0;
    }

    // 範囲がまるごと入っている画面の枠（2 つに掛かる・どこにも無い＝false）。試験（dtest）は偽物に差し替える
    static Func<RECT, RECT?> monOf = RealMonOf;
    static Func<bool> dupOpen = () => dup != IntPtr.Zero;
    static Func<long> nowMs = () => clock.ElapsedMilliseconds;

    static RECT? RealMonOf(RECT rc)
    {
        IntPtr hm = MonitorFromRect(ref rc, 0);   // 0＝MONITOR_DEFAULTTONULL（どの画面にも掛からなければ 0）
        if (hm == IntPtr.Zero) return null;
        var mi = new MONINFO { cb = Marshal.SizeOf(typeof(MONINFO)) };
        if (!GetMonitorInfoW(hm, ref mi)) return null;
        return mi.mon;
    }

    static void PickOutput(int l, int t, int w, int h, int owner)
    {
        if (w <= 0 || h <= 0) return;
        long now = nowMs();
        bool open = dupOpen();
        if (open && InDesk(l, t, w, h))
        {
            if (deskUsers.Count > 64 && !deskUsers.ContainsKey(owner)) deskUsers.Clear();
            deskUsers[owner] = now;
            return;
        }
        RECT? got = monOf(new RECT { l = l, t = t, r = l + w, b = t + h });
        if (got == null) return;
        RECT mon = got.Value;
        if (l < mon.l || t < mon.t || l + w > mon.r || t + h > mon.b) return;   // 2 つの画面に掛かる＝GDI
        if (mon.l == wantL && mon.t == wantT) return;   // もうその画面（作れない間は DxOpen の待ち・大きさが替わった直後は GDI）
        if (mon.l == noL && mon.t == noT && mon.r == noR && mon.b == noB && now < noUntil) return;
        if (open)
        {
            foreach (var kv in deskUsers) if (kv.Key != owner && now - kv.Value < USE_HOLD_MS) return;   // 別の流れが今の画面を映している
        }
        else if (owner != switchOwner && now - switchAt < SWITCH_GAP_MS) return;
        Note("DXGI: 写す画面を替える（" + wantL + "," + wantT + " → " + mon.l + "," + mon.t + "・"
             + (mon.r - mon.l) + "x" + (mon.b - mon.t) + "）");
        wantL = mon.l; wantT = mon.t; wantR = mon.r; wantB = mon.b;
        switchAt = now; switchOwner = owner;
        deskUsers.Clear();
        deskUsers[owner] = now;   // 替えた流れがこの画面を取る（空のままだと別の流れがすぐ替え直し、毎枚交互に作り直す）
        DxClose();
        if (!dxDenied) { dxFailAt = -1; dxBadFmt = false; }   // 鍵の画面の間（拒まれている）は待ちを残す・ほかは新しい画面ですぐ作る
    }

    static int Shot(int l, int t, int w, int h, Frame f, bool nv, int waitMs, int sid, out long usWait, out long usGrab)
    {
        var sw = Stopwatch.StartNew();
        usWait = 0;
        PickOutput(l, t, w, h, shotOwner);   // 範囲が別の画面の中なら、その画面の写しへ（DxOpen より先）
        int how = 0; byte* p = null; int pitch = 0;
        bool even = (f.w & 1) == 0 && (f.h & 1) == 0;
        if (nv && even && !gpuOff)
        {
            gpuWanted = true;
            if (DxOpen()) GpuReady();   // 組むのは写しを取る前（画面の画像を持ったまま組まない）
        }
        long last;
        bool fresh = sid < 0 || !seen.TryGetValue(sid, out last) || last < deskSeq;
        // 写している画面の中だけ DXGI（外にかかれば待たずに GDI・以前の版で別の画面へは PickOutput が替えておく）
        bool inside = w > 0 && h > 0 && DxOpen() && InDesk(l, t, w, h);
        // DxUpdate は「写しの権利を失った」で写しを作り直す＝解像度が小さく替わると dw・dh も替わる。
        // 前の大きさで通した範囲のまま読むと写しの外＝もう一度確かめ、外れたら下の GDI へ
        if (inside && DxUpdate(fresh ? 0u : (uint)Math.Max(0, waitMs)) && InDesk(l, t, w, h))
        {
            usWait = acquireUs;
            bool gpu = nv && even && GpuReady() && deskTex != IntPtr.Zero && deskTexSeq == deskSeq;   // 今の写しが GPU の中にある
            Reuse r = reuse;
            if (r != null && r.seq == deskSeq && r.l == l && r.t == t && r.w == w && r.h == h && r.nv == gpu && r.f.w == f.w && r.f.h == f.h)
            {
                f.bgr = r.f.bgr; f.nv = r.f.nv; f.pitch = r.f.pitch; f.hash = r.f.hash;   // 同じ写しから同じ画像（中身は書き換えない）
                how = 1;
            }
            else
            {
                bool lost = false;
                if (gpu)
                {
                    try
                    {
                        GpuShot(l - ox, t - oy, w, h, f);
                        how = 1;
                    }
                    catch (Exception e)
                    {
                        // device を失った（ドライバの更新・TDR）＝作り直せば GPU の道も戻る（この回は GDI）。ほかは一時 CPU
                        if (DeviceLost(e)) { Note("GPU: device を失った（" + e.Message + "）＝作り直す"); DxClose(); dxFailAt = clock.ElapsedMilliseconds; lost = true; }
                        else GpuPause("失敗（" + e.Message + "）");
                        how = 0;
                    }
                    int seenN;
                    string shape = gpuShape ?? "";
                    gpuChecks.TryGetValue(shape, out seenN);
                    int want = gpuChecks.Count == 0 || (gpuChecks.Count == 1 && seenN > 0) ? GPU_CHECKS : GPU_CHECKS_MORE;
                    if (how == 1 && seenN < want)
                    {
                        // 最初の数枚（形が替われば その形の数枚）は CPU でも作って突き合わせる（同じでなければこの起動の間は CPU）。
                        // CPU の側（staging）を読めないのは DXGI の失敗＝GPU のせいにしない（突き合わせはこの回は無し・画像はそのまま）
                        int maxd = 0, bad = 0; bool checkedOk = false;
                        try
                        {
                            EnsureStaging();
                            bad = GpuCheck(DxMap() + (long)(t - oy) * mappedPitch + (l - ox) * 4, mappedPitch, w, h, f, out maxd);
                            checkedOk = true;
                        }
                        catch (Exception e) { Note("DXGI: 突き合わせの読み " + e.Message); DxClose(); dxFailAt = clock.ElapsedMilliseconds; lost = true; }
                        if (checkedOk)
                        {
                            gpuChecks[shape] = seenN + 1;
                            if (maxd > 1) { GpuFail("CPU と違う（" + shape + "・" + bad + " 点・最大 " + maxd + "）"); how = 0; }
                            else
                            {
                                // 1 だけの違いは通す（README「2 以上で CPU」）が、記録に残す（Intel で出た時に分かる）
                                if (maxd == 1) Note("GPU: CPU と 1 だけ違う点があった（" + shape + "・" + bad + " 点）");
                                if (seenN + 1 == want)
                                    Note("GPU: 縮めと色の変換を GPU で（" + shape + " " + w + "x" + h + "→" + f.w + "x" + f.h + "・CPU と " + want
                                         + " 枚突き合わせた・違う点 " + bad + "・最大 " + maxd + "）");
                            }
                        }
                    }
                    if (how == 0) { f.nv = null; f.pitch = 0; }
                }
                if (how == 0 && !lost)
                {
                    try
                    {
                        EnsureStaging();
                        p = DxMap() + (long)(t - oy) * mappedPitch + (l - ox) * 4; pitch = mappedPitch; how = 1;
                    }
                    catch (Exception e) { Note("DXGI: " + e.Message); DxClose(); dxFailAt = clock.ElapsedMilliseconds; p = null; how = 0; }
                    if (p != null) Shrink(p, pitch, w, h, f);
                }
                if (how == 1 && !lost) reuse = new Reuse { seq = deskSeq, l = l, t = t, w = w, h = h, nv = f.nv != null, f = f };
            }
            if (how == 1 && sid >= 0)
            {
                if (seen.Count > 64 && !seen.ContainsKey(sid)) seen.Clear();
                seen[sid] = deskSeq;
            }
        }
        if (how == 0) { p = Gdi(l, t, w, h, out pitch); how = 2; Shrink(p, pitch, w, h, f); }
        usGrab = Math.Max(0, Us(sw) - usWait);
        // DXGI の時は状態の上の段に「前に取ってから画面が組み直された回数＋1」（1＝新しい画像なし・2 以上＝新しい画像）。
        // 古いサーバー（1・2 だけを読む）にこの exe を渡すと「撮れない」扱いになる＝サーバーと同じ版で組むこと（サーバーが起動時にこの元から組む）。
        // 回数は exe 1つの数＝2台で映すと互いの撮りが食い合う
        if (how == 1) how |= (lastPresents + 1) << 8;
        return how;
    }

    // ---- 縮めと色の変換（BGRA → NV12）を GPU で ----
    // PC（ウィンドウ 2880×1702 → 2240×1324）は CPU の縮め（双線形）が 1 枚 20ms 余り・作る担当の NV12 への変換も CPU＝毎秒 60 枚に届かない。
    // 画面の写し（deskTex・GPU の中）から compute shader（cs_5_0・Windows の d3dcompiler_47 で起動の時に組む）で NV12 を作って読み出す
    // （2240×1324 で 4.4MB＝BGRA の写しの 1/5）。計算は CPU と同じ整数の形（箱の平均→双線形の表は CPU の式で作って渡す→BT.709・16〜235 の
    // ToNV12 と同じ係数）＝同じ値。最初の GPU_CHECKS 枚は CPU でも作って突き合わせ、2 以上違えばこの起動の間は CPU（色・形を変えない）。
    // 作れない（feature level 11 未満・組めない）・失敗した時も CPU。JPEG（enc）は CPU の BGR の画像だけ（NV12 の画像は覚えていない扱い＝-2）。
    // 番号（wine の include/d3d11.idl の並びで確かめた）: ID3D11Device CreateBuffer 3・CreateTexture2D 5・CreateShaderResourceView 7・
    // CreateUnorderedAccessView 8・CreateComputeShader 18／ID3D11DeviceContext Map 14・Unmap 15・Dispatch 41・CopyResource 47・
    // UpdateSubresource 48・CSSetShaderResources 67・CSSetUnorderedAccessViews 68・CSSetShader 69・CSSetConstantBuffers 71／ID3DBlob 3・4
    // （★戻り値 FLOAT の GetResourceMinLOD（56）を数え落とすと 66〜70 と1つずれて落ちる＝以前に1回落ちた。DeviceChild の 3〜6 の後の 7 から数える）
    [DllImport("d3dcompiler_47.dll", CharSet = CharSet.Ansi)]
    static extern int D3DCompile(byte[] src, UIntPtr size, string name, IntPtr defines, IntPtr include, string entry, string target,
        uint flags1, uint flags2, out IntPtr code, out IntPtr errs);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate IntPtr BlobPtrF(IntPtr self);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate UIntPtr BlobSizeF(IntPtr self);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int CreateViewF(IntPtr self, IntPtr res, IntPtr desc, out IntPtr o);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int CreateCSF(IntPtr self, IntPtr code, UIntPtr len, IntPtr link, out IntPtr o);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate void SetArrF(IntPtr self, uint start, uint n, IntPtr[] arr);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate void SetUavF(IntPtr self, uint start, uint n, IntPtr[] arr, IntPtr counts);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate void SetCSF(IntPtr self, IntPtr cs, IntPtr inst, uint n);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate void DispatchF(IntPtr self, uint x, uint y, uint z);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate void UpdSubF(IntPtr self, IntPtr dst, uint sub, IntPtr box, IntPtr src, uint rp, uint dp);

    // 1 つのスレッドが 4 列×2 行（Y の 2 行の 4 バイトずつと UV の 4 バイト）を書く。px＝縮めた後の画素（箱の平均・丸めは CPU と同じ (和＋kk/2)/kk）・
    // pix＝出す画素（双線形の表 tab: 0..ow-1＝(i0, wx)・ow..ow+oh-1＝(j0, wy)・CPU の Shrink と同じ式）・Y と UV は ToNV12 と同じ係数
    const string GPU_HLSL = @"
Texture2D<float4> desk : register(t0);
StructuredBuffer<uint2> tab : register(t1);
RWByteAddressBuffer outb : register(u0);
cbuffer P : register(b0) { uint ox, oy, ow, oh, k, cw, ch, pitch, direct, ysize, pad0, pad1; };
uint3 load1(uint x, uint y) {
    float4 c = desk.Load(int3(ox + x, oy + y, 0));
    return (uint3)round(saturate(c.rgb) * 255.0);
}
uint3 red(uint x, uint y) {
    if (k <= 1) return load1(x, y);
    uint3 s = uint3(0, 0, 0);
    [loop] for (uint j = 0; j < k; j++) {
        [loop] for (uint i = 0; i < k; i++) s += load1(x * k + i, y * k + j);
    }
    uint kk = k * k;
    return (s + kk / 2) / kk;
}
uint3 pix(uint x, uint y) {
    if (direct != 0) return red(x, y);
    uint2 tx = tab[x];
    uint2 ty = tab[ow + y];
    uint i1 = cw == 1 ? 0 : tx.x + 1;
    uint j1 = ch == 1 ? 0 : ty.x + 1;
    uint3 a = red(tx.x, ty.x), b = red(i1, ty.x), c = red(tx.x, j1), d = red(i1, j1);
    uint3 top = a * (256 - tx.y) + b * tx.y;
    uint3 bot = c * (256 - tx.y) + d * tx.y;
    return (top * (256 - ty.y) + bot * ty.y + 32768) >> 16;
}
uint lum(uint3 p) { return ((187 * p.x + 629 * p.y + 63 * p.z + 512) >> 10) + 16; }
[numthreads(8, 8, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    uint x0 = id.x * 4, y0 = id.y * 2;
    if (x0 >= pitch || y0 >= oh) return;
    uint yw0 = 0, yw1 = 0, uvw = 0;
    [unroll] for (uint bx = 0; bx < 2; bx++) {
        uint xa = x0 + bx * 2;
        if (xa < ow) {
            uint3 p00 = pix(xa, y0), p10 = pix(xa + 1, y0), p01 = pix(xa, y0 + 1), p11 = pix(xa + 1, y0 + 1);
            yw0 |= (lum(p00) | (lum(p10) << 8)) << (bx * 16);
            yw1 |= (lum(p01) | (lum(p11) << 8)) << (bx * 16);
            int3 s = (int3)(p00 + p10 + p01 + p11);
            uint u = (uint)(((-103 * s.x - 347 * s.y + 450 * s.z + 2048) >> 12) + 128);
            uint v = (uint)(((450 * s.x - 409 * s.y - 41 * s.z + 2048) >> 12) + 128);
            uvw |= (u | (v << 8)) << (bx * 16);
        }
    }
    outb.Store(y0 * pitch + x0, yw0);
    outb.Store((y0 + 1) * pitch + x0, yw1);
    outb.Store(ysize + id.y * pitch + x0, uvw);
}
";
    const int GPU_CHECKS = 5;              // CPU と突き合わせる枚数（新しい画面の画像だけ数える・最初の形）
    const int GPU_CHECKS_MORE = 2;         // 後から出た形（大きさ・箱の平均の倍率・そのまま）ごとに突き合わせる枚数
    const long GPU_PAUSE_MS = 60000;       // GPU の道の一時的な失敗の後、CPU で縮める間
    static byte[] gpuCode;                 // 組んだ shader（device を作り直しても組み直さない）
    static bool gpuWanted;                 // 動画の撮り（nv）を頼まれた＝GPU の道を使う（JPEG だけの間は作らない）
    static bool gpuOff;                    // この起動の間は CPU で（組めない・feature level 11 未満・CPU と違った）
    static long gpuPauseUntil;             // この時刻（clock の ms）まで CPU で（一時的な失敗・device を失ったのは作り直すだけ）
    static Dictionary<string, int> gpuChecks = new Dictionary<string, int>();   // 形 → 突き合わせた枚数
    static string gpuShape;                // GpuShot が最後に作った形（ow×oh・k・cw×ch・そのまま）
    static int devLevel;                   // device の feature level（0xb000＝11_0）
    static IntPtr deskTex, deskSrv, gCs, gCb, gTab, gTabSrv, gOut, gOutUav, gRead;
    static int gTabCw, gTabCh, gTabOw, gTabOh, gOutBytes;
    static bool stagingStale;              // 画面の写しは deskTex（GPU）にだけ新しい＝CPU で読む前に staging へ写す
    static long deskSeq;                   // 画面の写しを取り直した数（新しい画像のたびに +1）
    static long deskTexSeq = -1;           // deskTex に入っている写しの番号（deskSeq と同じ時だけ GPU で縮める）

    static byte[] CompileCs(string src)
    {
        byte[] s = System.Text.Encoding.ASCII.GetBytes(src);
        IntPtr code, errs;
        // 1<<15＝OPTIMIZATION_LEVEL3・1<<11＝ENABLE_STRICTNESS
        int hr = D3DCompile(s, (UIntPtr)s.Length, "nv12", IntPtr.Zero, IntPtr.Zero, "main", "cs_5_0", (1u << 15) | (1u << 11), 0, out code, out errs);
        try
        {
            if (hr < 0)
            {
                string msg = errs != IntPtr.Zero ? Marshal.PtrToStringAnsi(Fn<BlobPtrF>(errs, 3)(errs), (int)(ulong)Fn<BlobSizeF>(errs, 4)(errs)) : "";
                throw new Exception("compile 0x" + hr.ToString("x") + " " + msg.Trim());
            }
            int n = (int)(ulong)Fn<BlobSizeF>(code, 4)(code);
            byte[] b = new byte[n];
            Marshal.Copy(Fn<BlobPtrF>(code, 3)(code), b, 0, n);
            return b;
        }
        finally { Release(ref code); Release(ref errs); }
    }

    // D3D11_BUFFER_DESC（24 バイト: ByteWidth・Usage・BindFlags・CPUAccessFlags・MiscFlags・StructureByteStride）で作る。init＝最初の中身
    static IntPtr NewBuf(int bytes, int usage, int bind, int cpu, int misc, int stride, byte[] init)
    {
        IntPtr d = Marshal.AllocHGlobal(24), sd = IntPtr.Zero; GCHandle h = default(GCHandle);
        try
        {
            Marshal.WriteInt32(d, 0, bytes); Marshal.WriteInt32(d, 4, usage); Marshal.WriteInt32(d, 8, bind);
            Marshal.WriteInt32(d, 12, cpu); Marshal.WriteInt32(d, 16, misc); Marshal.WriteInt32(d, 20, stride);
            if (init != null)
            {
                h = GCHandle.Alloc(init, GCHandleType.Pinned);
                sd = Marshal.AllocHGlobal(16);   // D3D11_SUBRESOURCE_DATA: pSysMem（8）・SysMemPitch・SysMemSlicePitch
                Marshal.WriteIntPtr(sd, 0, h.AddrOfPinnedObject()); Marshal.WriteInt32(sd, 8, 0); Marshal.WriteInt32(sd, 12, 0);
            }
            IntPtr b;
            Chk(Fn<CreateTex>(dev, 3)(dev, d, sd, out b), "buffer");
            return b;
        }
        finally { Marshal.FreeHGlobal(d); if (sd != IntPtr.Zero) Marshal.FreeHGlobal(sd); if (h.IsAllocated) h.Free(); }
    }

    // SRV: elems＞0＝構造体の buffer（D3D11_SHADER_RESOURCE_VIEW_DESC 24 バイト: Format UNKNOWN・BUFFEREX（11）・FirstElement・NumElements・Flags）・
    // 0＝既定の見え方（desc なし＝画面の写し）
    static IntPtr NewSrv(IntPtr res, int elems)
    {
        IntPtr d = IntPtr.Zero;
        try
        {
            if (elems > 0)
            {
                d = Marshal.AllocHGlobal(24);
                for (int i = 0; i < 24; i += 4) Marshal.WriteInt32(d, i, 0);
                Marshal.WriteInt32(d, 4, 11); Marshal.WriteInt32(d, 12, elems);
            }
            IntPtr v;
            Chk(Fn<CreateViewF>(dev, 7)(dev, res, d, out v), "srv");
            return v;
        }
        finally { if (d != IntPtr.Zero) Marshal.FreeHGlobal(d); }
    }

    // raw の UAV（D3D11_UNORDERED_ACCESS_VIEW_DESC 20 バイト: R32_TYPELESS（39）・BUFFER（1）・FirstElement・NumElements（4 バイトの数）・RAW（1））
    static IntPtr NewRawUav(IntPtr res, int words)
    {
        IntPtr d = Marshal.AllocHGlobal(20);
        try
        {
            Marshal.WriteInt32(d, 0, 39); Marshal.WriteInt32(d, 4, 1); Marshal.WriteInt32(d, 8, 0);
            Marshal.WriteInt32(d, 12, words); Marshal.WriteInt32(d, 16, 1);
            IntPtr v;
            Chk(Fn<CreateViewF>(dev, 8)(dev, res, d, out v), "uav");
            return v;
        }
        finally { Marshal.FreeHGlobal(d); }
    }

    // GPU で計算する物を片付ける（画面の写し deskTex は残す＝staging へ写せる・DxClose が片付ける）
    static void GpuDrop()
    {
        Release(ref gRead); Release(ref gOutUav); Release(ref gOut); Release(ref gTabSrv); Release(ref gTab);
        Release(ref gCb); Release(ref gCs);
        gTabCw = gTabCh = gTabOw = gTabOh = gOutBytes = 0;
    }

    // この起動の間は CPU で（組めない・feature level 11 未満・CPU と違った＝試し直しても同じ）
    static void GpuFail(string why)
    {
        if (!gpuOff) Note("GPU: " + why + "＝この起動の間は CPU で縮める");
        gpuOff = true;
        GpuDrop();
    }

    // 一時的な失敗（作れない・読めない等）は GPU_PAUSE_MS だけ CPU で縮め、その後に作り直して試す
    static void GpuPause(string why)
    {
        Note("GPU: " + why + "＝" + GPU_PAUSE_MS / 1000 + " 秒 CPU で縮めてから試し直す");
        gpuPauseUntil = clock.ElapsedMilliseconds + GPU_PAUSE_MS;
        GpuDrop();
    }

    // GPU の道を使えるか（使う時に1回だけ組む・device が無い間は false＝まだ決めない）
    static bool GpuReady()
    {
        if (gpuOff || !gpuWanted || dev == IntPtr.Zero || clock.ElapsedMilliseconds < gpuPauseUntil) return false;
        if (gCs != IntPtr.Zero) return true;
        if (devLevel < 0xb000) { GpuFail("feature level 0x" + devLevel.ToString("x")); return false; }
        if (gpuCode == null)
        {
            try { gpuCode = CompileCs(GPU_HLSL); }
            catch (Exception e) { GpuFail("組めない（" + e.Message + "）"); return false; }   // d3dcompiler が無い・書き違い
        }
        try
        {
            GCHandle h = GCHandle.Alloc(gpuCode, GCHandleType.Pinned);
            try { Chk(Fn<CreateCSF>(dev, 18)(dev, h.AddrOfPinnedObject(), (UIntPtr)gpuCode.Length, IntPtr.Zero, out gCs), "cs"); }
            finally { h.Free(); }
            gCb = NewBuf(48, 0, 0x4, 0, 0, 0, null);   // DEFAULT・CONSTANT_BUFFER（12 個の uint）
            return true;
        }
        catch (Exception e)
        {
            if (DeviceLost(e)) GpuDrop();   // device を作り直した後に作る（DXGI の側が作り直す）
            else GpuPause("作れない（" + e.Message + "）");
            return false;
        }
    }

    // 画面の写し（DDA の画像と同じ大きさ・形・DEFAULT・SHADER_RESOURCE）と SRV
    static void EnsureDesk(IntPtr tex)
    {
        if (deskTex != IntPtr.Zero) return;
        IntPtr d = Marshal.AllocHGlobal(44);
        try
        {
            Fn<GetDescV>(tex, 10)(tex, d);
            CheckFormat(d);
            Marshal.WriteInt32(d, 8, 1); Marshal.WriteInt32(d, 12, 1);       // MipLevels・ArraySize
            Marshal.WriteInt32(d, 20, 1); Marshal.WriteInt32(d, 24, 0);      // SampleDesc
            Marshal.WriteInt32(d, 28, 0); Marshal.WriteInt32(d, 32, 0x8);    // USAGE_DEFAULT・BIND_SHADER_RESOURCE
            Marshal.WriteInt32(d, 36, 0); Marshal.WriteInt32(d, 40, 0);      // CPU で触らない・Misc なし
            Chk(Fn<CreateTex>(dev, 5)(dev, d, IntPtr.Zero, out deskTex), "desk");
            try { deskSrv = NewSrv(deskTex, 0); }
            catch { Release(ref deskTex); throw; }
        }
        finally { Marshal.FreeHGlobal(d); }
    }

    // CPU で読む写し（staging）を作る（src と同じ大きさ・形・STAGING・CPU で読む）
    static IntPtr NewStagingLike(IntPtr src)
    {
        IntPtr d = Marshal.AllocHGlobal(44), s;
        try
        {
            Fn<GetDescV>(src, 10)(src, d);
            CheckFormat(d);
            Marshal.WriteInt32(d, 8, 1); Marshal.WriteInt32(d, 12, 1);          // MipLevels・ArraySize
            Marshal.WriteInt32(d, 20, 1); Marshal.WriteInt32(d, 24, 0);         // SampleDesc
            Marshal.WriteInt32(d, 28, 3);                                       // USAGE_STAGING
            Marshal.WriteInt32(d, 32, 0); Marshal.WriteInt32(d, 36, 0x20000);   // Bind なし・CPU で読む
            Marshal.WriteInt32(d, 40, 0);
            if (Fn<CreateTex>(dev, 5)(dev, d, IntPtr.Zero, out s) < 0) throw new Exception("staging");
            return s;
        }
        finally { Marshal.FreeHGlobal(d); }
    }

    // CPU で読む前に: 画面の写しが deskTex にだけ新しければ staging へ写す
    static void EnsureStaging()
    {
        if (!stagingStale) return;
        if (deskTex == IntPtr.Zero) throw new Exception("no desk copy");
        if (staging == IntPtr.Zero) staging = NewStagingLike(deskTex);
        if (mapped != IntPtr.Zero) { Fn<UnmapF>(ctx, 15)(ctx, staging, 0); mapped = IntPtr.Zero; }
        Fn<CopyRes>(ctx, 47)(ctx, staging, deskTex);
        stagingStale = false;
    }

    // 双線形の表（CPU の Shrink と同じ式・tab[2x]＝i0・tab[2x+1]＝wx・tab[2(ow+y)]＝j0・tab[2(ow+y)+1]＝wy）
    static void BilinTabs(int cw, int ch, int ow, int oh, uint[] tab)
    {
        for (int x = 0; x < ow; x++)
        {
            double fx = (x + 0.5) * cw / ow - 0.5; if (fx < 0) fx = 0;
            int i0 = (int)fx; if (i0 > cw - 2) { i0 = Math.Max(0, cw - 2); fx = Math.Min(fx, cw - 1); }
            int xw = (int)((fx - i0) * 256);
            if (cw == 1) { i0 = 0; xw = 0; }
            tab[x * 2] = (uint)i0; tab[x * 2 + 1] = (uint)xw;
        }
        for (int y = 0; y < oh; y++)
        {
            double fy = (y + 0.5) * ch / oh - 0.5; if (fy < 0) fy = 0;
            int j0 = (int)fy; if (j0 > ch - 2) { j0 = Math.Max(0, ch - 2); fy = Math.Min(fy, ch - 1); }
            int wy = ch == 1 ? 0 : (int)((fy - j0) * 256);
            tab[(ow + y) * 2] = (uint)j0; tab[(ow + y) * 2 + 1] = (uint)wy;
        }
    }

    // GPU で deskTex の (rx, ry, w, h) を f の大きさ（偶数）の NV12 に（f.nv・f.pitch・f.hash）。失敗は例外（呼ぶ側が CPU へ）
    static void GpuShot(int rx, int ry, int w, int h, Frame f)
    {
        int ow = f.w, oh = f.h;
        int k = Math.Max(1, Math.Min(w / ow, h / oh));
        int cw = k >= 2 ? w / k : w, ch = k >= 2 ? h / k : h;
        bool direct = cw == ow && ch == oh;
        int pitch = (ow + 3) & ~3, ysize = pitch * oh, bytes = ysize + pitch * (oh / 2);
        // 突き合わせの分け方は計算の通り道（箱の平均の有無・そのまま／双線形・幅が 4 の倍数か）＝大きさごとにしない
        // （E: ウィンドウを引き伸ばす間に毎枚 CPU の突き合わせが走らない・形の数が増え続けない＝多くて 8 通り）
        gpuShape = (k >= 2 ? "box" : "k1") + (direct ? "-direct" : "-bilinear") + (ow % 4 == 0 ? "" : "-pad");
        if (!direct && (gTab == IntPtr.Zero || gTabCw != cw || gTabCh != ch || gTabOw != ow || gTabOh != oh))
        {
            Release(ref gTabSrv); Release(ref gTab);
            gTabCw = gTabCh = gTabOw = gTabOh = 0;
            uint[] tab = new uint[(ow + oh) * 2];
            BilinTabs(cw, ch, ow, oh, tab);
            byte[] tb = new byte[tab.Length * 4];
            Buffer.BlockCopy(tab, 0, tb, 0, tb.Length);
            gTab = NewBuf(tb.Length, 1, 0x8, 0, 0x40, 8, tb);   // IMMUTABLE・SHADER_RESOURCE・STRUCTURED（uint2）
            gTabSrv = NewSrv(gTab, ow + oh);
            gTabCw = cw; gTabCh = ch; gTabOw = ow; gTabOh = oh;
        }
        if (gOut == IntPtr.Zero || gOutBytes != bytes)
        {
            Release(ref gRead); Release(ref gOutUav); Release(ref gOut);
            gOutBytes = 0;
            gOut = NewBuf(bytes, 0, 0x80, 0, 0x20, 0, null);   // DEFAULT・UNORDERED_ACCESS・ALLOW_RAW_VIEWS
            gOutUav = NewRawUav(gOut, bytes / 4);
            gRead = NewBuf(bytes, 3, 0, 0x20000, 0, 0, null);   // STAGING・CPU で読む
            gOutBytes = bytes;
        }
        uint[] cb = { (uint)rx, (uint)ry, (uint)ow, (uint)oh, (uint)k, (uint)cw, (uint)ch, (uint)pitch, direct ? 1u : 0u, (uint)ysize, 0, 0 };
        GCHandle hc = GCHandle.Alloc(cb, GCHandleType.Pinned);
        try { Fn<UpdSubF>(ctx, 48)(ctx, gCb, 0, IntPtr.Zero, hc.AddrOfPinnedObject(), 0, 0); }
        finally { hc.Free(); }
        Fn<SetCSF>(ctx, 69)(ctx, gCs, IntPtr.Zero, 0);
        Fn<SetArrF>(ctx, 67)(ctx, 0, 2, new[] { deskSrv, direct ? IntPtr.Zero : gTabSrv });
        Fn<SetUavF>(ctx, 68)(ctx, 0, 1, new[] { gOutUav }, IntPtr.Zero);
        Fn<SetArrF>(ctx, 71)(ctx, 0, 1, new[] { gCb });
        Fn<DispatchF>(ctx, 41)(ctx, (uint)((pitch / 4 + 7) / 8), (uint)((oh / 2 + 7) / 8), 1);
        Fn<SetUavF>(ctx, 68)(ctx, 0, 1, new[] { IntPtr.Zero }, IntPtr.Zero);   // 付けたまま写さない（次の画面の写しを deskTex へ入れる時も）
        Fn<SetArrF>(ctx, 67)(ctx, 0, 2, new[] { IntPtr.Zero, IntPtr.Zero });
        Fn<CopyRes>(ctx, 47)(ctx, gRead, gOut);
        IntPtr m = Marshal.AllocHGlobal(16);   // D3D11_MAPPED_SUBRESOURCE: pData（8）・RowPitch・DepthPitch
        try
        {
            Chk(Fn<MapF>(ctx, 14)(ctx, gRead, 0, 1, 0, m), "map out");   // 1＝D3D11_MAP_READ（GPU が終わるまで待つ）
            byte[] o = new byte[bytes];
            try { Marshal.Copy(Marshal.ReadIntPtr(m, 0), o, 0, bytes); }
            finally { Fn<UnmapF>(ctx, 15)(ctx, gRead, 0); }
            f.nv = o; f.pitch = pitch; f.bgr = null;
            f.hash = HashBytes(o);
        }
        finally { Marshal.FreeHGlobal(m); }
    }

    // GPU の画像 g（NV12）を CPU の形（Shrink → ToNV12）と比べる。違う点の数（0＝同じ）と最大の違い
    static int GpuCheck(byte* src, int spitch, int w, int h, Frame g, out int maxd)
    {
        var c = new Frame { w = g.w, h = g.h };
        Shrink(src, spitch, w, h, c);
        int ow = g.w, oh = g.h, ys = g.pitch * oh, bad = 0;
        byte[] r = new byte[ow * oh * 3 / 2];
        fixed (byte* rp = r) ToNV12(c.bgr, ow, oh, ow, rp);
        maxd = 0;
        for (int y = 0; y < oh * 3 / 2; y++)
        {
            int gi = y < oh ? y * g.pitch : ys + (y - oh) * g.pitch, ri = y * ow;
            for (int x = 0; x < ow; x++)
            {
                int d = Math.Abs(r[ri + x] - g.nv[gi + x]);
                if (d > 0) { bad++; if (d > maxd) maxd = d; }
            }
        }
        return bad;
    }

    // NV12 の画像を作り手の入れ物へ（w×h・詰めて Y の段・UV の段）
    static void CopyNV(Frame f, int w, int h, byte* dst)
    {
        if (f.pitch == w && f.h == h) { Marshal.Copy(f.nv, 0, (IntPtr)dst, w * h * 3 / 2); return; }
        int ys = f.pitch * f.h;
        for (int y = 0; y < h; y++) Marshal.Copy(f.nv, y * f.pitch, (IntPtr)(dst + (long)y * w), w);
        for (int y = 0; y < h / 2; y++) Marshal.Copy(f.nv, ys + y * f.pitch, (IntPtr)(dst + (long)w * h + (long)y * w), w);
    }

    // NV12 の画像どうしの変わったマス目（DirtyTiles と同じマス・同じ印・Y の段と UV の段の両方を見る）。形が違えば null
    static byte[] DirtyTilesNV(Frame p, Frame f)
    {
        if (p == null || f == null || p.nv == null || f.nv == null || p.w != f.w || p.h != f.h || p.pitch != f.pitch
            || p.nv.Length != f.nv.Length || f.w <= 0 || f.h <= 0) return null;
        int w = f.w, h = f.h, pitch = f.pitch, cols = (w + TILE - 1) / TILE, rows = (h + TILE - 1) / TILE, ys = pitch * h;
        byte[] mask = new byte[(cols * rows + 7) / 8];
        if (ReferenceEquals(p.nv, f.nv)) return mask;   // 使い回した画像＝全く同じ
        bool[] dirty = new bool[cols * rows];
        fixed (byte* pa0 = p.nv, fa0 = f.nv)
        {
            byte* pa = pa0, fa = fa0;
            Parallel.For(0, rows, r =>
            {
                int y0 = r * TILE, y1 = Math.Min(h, y0 + TILE), at = r * cols;
                for (int pass = 0; pass < 2; pass++)
                {
                    int a0 = pass == 0 ? y0 : y0 / 2, a1 = pass == 0 ? y1 : (y1 + 1) / 2, off = pass == 0 ? 0 : ys;
                    for (int y = a0; y < a1; y++)
                    {
                        byte* ra = pa + off + (long)y * pitch, rb = fa + off + (long)y * pitch;
                        for (int c = 0; c < cols; c++)
                        {
                            if (dirty[at + c]) continue;
                            int b0 = c * TILE, b1 = Math.Min(w, (c + 1) * TILE), n8 = (b1 - b0) / 8;
                            ulong* qa = (ulong*)(ra + b0), qb = (ulong*)(rb + b0);
                            bool d = false;
                            for (int i = 0; i < n8 && !d; i++) d = qa[i] != qb[i];
                            for (int i = b0 + n8 * 8; i < b1 && !d; i++) d = ra[i] != rb[i];
                            if (d) dirty[at + c] = true;
                        }
                    }
                }
            });
        }
        for (int i = 0; i < dirty.Length; i++) if (dirty[i]) mask[i >> 3] |= (byte)(1 << (i & 7));
        return mask;
    }

    // 前の撮りとの変わったマス目（どちらも BGR か、どちらも NV12 の時だけ・混ざれば null＝分からない）
    static byte[] DirtyAny(Frame p, Frame f)
    {
        if (p != null && p.nv != null && f.nv != null) return DirtyTilesNV(p, f);
        if (p != null && p.bgr != null && f.bgr != null) return DirtyTiles(p, f);
        return null;
    }

    static byte[] Encode(Frame f, int q)
    {
        var bs = BitmapSource.Create(f.w, f.h, 96, 96, PixelFormats.Bgr24, null, f.bgr, f.w * 3);
        var enc = new JpegBitmapEncoder { QualityLevel = Math.Max(1, Math.Min(100, q)) };
        enc.Frames.Add(BitmapFrame.Create(bs));
        var ms = new MemoryStream(f.bgr.Length / 8);
        enc.Save(ms);
        return ms.ToArray();
    }

    // ---- H.264 の作り手（Media Foundation・外から何も落とさない）----
    // ハードウェアの作り手（Intel Quick Sync・AMD・NVIDIA の MFT＝非同期）を先に試し、作れない・答えない時は
    // Windows に入っているソフトの作り手（Microsoft H264 Encoder MFT＝同期）。B の画像なし・低い遅れ・頼まれた時の鍵の画像。
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int SetU32F(IntPtr self, ref Guid k, uint v);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int SetU64F(IntPtr self, ref Guid k, ulong v);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int SetGuidF(IntPtr self, ref Guid k, ref Guid v);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int GetU32F(IntPtr self, ref Guid k, out uint v);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int GetGuidF(IntPtr self, ref Guid k, out Guid v);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int GetBlobSizeF(IntPtr self, ref Guid k, out uint n);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int GetBlobF(IntPtr self, ref Guid k, byte[] buf, uint n, out uint got);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int StreamInfoF(IntPtr self, uint id, IntPtr info);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int AvailTypeF(IntPtr self, uint id, uint idx, out IntPtr t);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int SetTypeF(IntPtr self, uint id, IntPtr t, uint flags);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int CurTypeF(IntPtr self, uint id, out IntPtr t);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int ProcMsgF(IntPtr self, int msg, IntPtr param);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int ProcInF(IntPtr self, uint id, IntPtr sample, uint flags);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int ProcOutF(IntPtr self, uint flags, uint n, IntPtr bufs, out uint status);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int SetValueF(IntPtr self, ref Guid api, IntPtr v);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int SetTimeF(IntPtr self, long t);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int LockF(IntPtr self, out IntPtr p, out uint max, out uint cur);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int SetLenF(IntPtr self, uint n);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int AddBufF(IntPtr self, IntPtr buf);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int GetEventF(IntPtr self, uint flags, out IntPtr ev);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int EvTypeF(IntPtr self, out uint t);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int ActivateF(IntPtr self, ref Guid iid, out IntPtr o);
    [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int GetStrF(IntPtr self, ref Guid k, IntPtr buf, uint n, out uint got);

    [DllImport("mfplat.dll")] static extern int MFStartup(uint ver, uint flags);
    [DllImport("mfplat.dll")] static extern int MFCreateMediaType(out IntPtr t);
    [DllImport("mfplat.dll")] static extern int MFCreateSample(out IntPtr s);
    [DllImport("mfplat.dll")] static extern int MFCreateMemoryBuffer(uint len, out IntPtr b);
    [DllImport("mfplat.dll")] static extern int MFTEnumEx(Guid cat, uint flags, IntPtr inInfo, IntPtr outInfo, out IntPtr acts, out uint n);
    [DllImport("ole32.dll")] static extern int CoCreateInstance(ref Guid clsid, IntPtr outer, uint ctx, ref Guid iid, out IntPtr o);

    static Guid MFT_CATEGORY_VIDEO_ENCODER = new Guid("f79eac7d-e545-4387-bdee-d647d7bde42a");
    static Guid MFMediaType_Video = new Guid("73646976-0000-0010-8000-00AA00389B71");
    static Guid MFVideoFormat_H264 = new Guid("34363248-0000-0010-8000-00AA00389B71");
    static Guid MFVideoFormat_NV12 = new Guid("3231564E-0000-0010-8000-00AA00389B71");
    static Guid MF_MT_MAJOR_TYPE = new Guid("48eba18e-f8c9-4687-bf11-0a74c9f96a8f");
    static Guid MF_MT_SUBTYPE = new Guid("f7e34c9a-42e8-4714-b74b-cb29d72c35e5");
    static Guid MF_MT_FRAME_SIZE = new Guid("1652c33d-d6b2-4012-b834-72030849a37d");
    static Guid MF_MT_FRAME_RATE = new Guid("c459a2e8-3d2c-4e44-b132-fee5156c7bb0");
    static Guid MF_MT_AVG_BITRATE = new Guid("20332624-fb0d-4d9e-bd0d-cbf6786c102e");
    static Guid MF_MT_INTERLACE_MODE = new Guid("e2724bb8-e676-4806-b4b2-a8d6efb44ccd");
    static Guid MF_MT_PIXEL_ASPECT_RATIO = new Guid("c6376a1e-8d0a-4027-be45-6d9a0ad39bb6");
    static Guid MF_MT_MPEG2_PROFILE = new Guid("ad76a80b-2d5c-4e0b-b375-64e520137036");
    static Guid MF_MT_MPEG_SEQUENCE_HEADER = new Guid("3c036de7-3ad0-4c9e-9216-ee6d6ac21cb3");
    static Guid MF_TRANSFORM_ASYNC = new Guid("f81a699a-649a-497d-8c73-29f8fed6ad7a");
    static Guid MF_TRANSFORM_ASYNC_UNLOCK = new Guid("e5666d6b-3422-4eb6-a421-da7db1f8e207");
    static Guid MF_LOW_LATENCY = new Guid("9c27891a-ed7a-40e1-88e8-b22727a024ee");
    static Guid MFT_FRIENDLY_NAME = new Guid("314ffbae-5b41-4c95-9c19-4e7d586face3");
    static Guid CODECAPI_AVLowLatencyMode = new Guid("9c27891a-ed7a-40e1-88e8-b22727a024ee");
    static Guid CODECAPI_RateControlMode = new Guid("1c0608e9-370c-4710-8a58-cb6181c42423");
    static Guid CODECAPI_MeanBitRate = new Guid("f7222374-2144-4815-b550-a37f8e12ee52");
    static Guid CODECAPI_GOPSize = new Guid("95f31b26-95a4-41aa-9303-246a7fc6eef1");
    static Guid CODECAPI_BPictureCount = new Guid("8d390aac-dc5c-4200-b57f-814d04babab2");
    static Guid CODECAPI_ForceKeyFrame = new Guid("398c1b98-8353-475a-9ef2-8f265d260345");
    static Guid CODECAPI_QualityVsSpeed = new Guid("98332df8-03cd-476b-89fa-3f9e442dec9f");
    static Guid IID_Transform = new Guid("bf94c121-5b05-4e6f-8000-ba598961414d");
    static Guid IID_CodecAPI = new Guid("901db4c7-31ce-41a2-85dc-8fa0bf41b8da");
    static Guid IID_EventGen = new Guid("2cd0bd52-bcd5-4b89-b62c-eadc0c031e7d");
    static Guid CLSID_MSH264Enc = new Guid("6ca50344-051a-4ded-9779-a43305165e35");
    static Guid IID_Shutdown = new Guid("97ec2ea4-0e42-4937-97ac-9d6d328824e1");
    [DllImport("winmm.dll")] static extern uint timeBeginPeriod(uint ms);

    const int MF_E_NEED_MORE_INPUT = unchecked((int)0xC00D6D72);
    const int MF_E_STREAM_CHANGE = unchecked((int)0xC00D6D61);
    const int MF_E_NOTACCEPTING = unchecked((int)0xC00D36B5);
    const int MF_E_NO_EVENTS = unchecked((int)0xC00D3E80);
    static bool mfUp;
    static volatile bool hwBroken;   // 担当のスレッド（Lane）からも読み書きする
    static long hwBrokenUntil;                  // ソフトに倒している間の終わり（clock の ms）
    static long hwFailAt = -1;                  // 前にハードが失敗した時刻（clock の ms）
    static bool hwForbidden;                    // サーバーが sw を言った＝この起動の間ずっとソフト
    static readonly object hwLock = new object();   // 上の値は主のスレッドと担当のスレッドから＝この錠の中で読み書き

    /// <summary>: ハードを使ってよいか（休む期限が過ぎていれば解く）。</summary>
    static bool HwAllowed()
    {
        lock (hwLock)
        {
            if (hwForbidden) return false;
            if (hwBroken && clock.ElapsedMilliseconds > hwBrokenUntil)
            {
                hwBroken = false;
                hwFailAt = -1;
                Note("H264: ハードを試し直す");
            }
            return !hwBroken;
        }
    }

    /// <summary>: ハードが失敗した（1 分の内に2回目なら 5 分休む＝true）。</summary>
    static bool HwFailed()
    {
        lock (hwLock)
        {
            long now = clock.ElapsedMilliseconds;
            bool again = hwFailAt >= 0 && now - hwFailAt < 60000;
            hwFailAt = now;
            if (again) { hwBroken = true; hwBrokenUntil = now + 300000; Note("H264: ハードを 5 分休む"); }
            return again;
        }
    }

    /// <summary>: サーバーが sw を言った（ハードの作り手の中で固まって止められた）＝この起動の間ずっとソフト。</summary>
    static void HwForbid()
    {
        lock (hwLock) { hwForbidden = true; hwBroken = true; }
    }
    static readonly object mfLock = new object();
    [DllImport("ole32.dll")] static extern int CoInitializeEx(IntPtr reserved, uint coinit);
    static string hwOnly;   // 試し用（"hw"＝ハードだけ・"sw"＝ソフトだけ・null＝ハード→ソフト）

    // HRESULT を持つ例外（device を失った＝作り直せば戻る、を GPU の道の失敗と分ける）
    class HrException : Exception
    {
        public readonly int hr;
        public HrException(string m, int h) : base(m) { hr = h; }
    }

    static void Chk(int hr, string what) { if (hr < 0) throw new HrException(what + " 0x" + hr.ToString("x"), hr); }

    // DXGI_ERROR_DEVICE_REMOVED・DEVICE_HUNG・DEVICE_RESET・DRIVER_INTERNAL_ERROR（ドライバの更新・TDR）
    static bool DeviceLost(Exception e)
    {
        var h = e as HrException;
        return h != null && (h.hr == unchecked((int)0x887A0005) || h.hr == unchecked((int)0x887A0006)
                             || h.hr == unchecked((int)0x887A0007) || h.hr == unchecked((int)0x887A0020));
    }

    static void SetCodec(IntPtr codec, Guid api, uint v, bool isBool)
    {
        if (codec == IntPtr.Zero) return;
        IntPtr var = Marshal.AllocHGlobal(24);
        try
        {
            for (int i = 0; i < 24; i++) Marshal.WriteByte(var, i, 0);
            if (isBool) { Marshal.WriteInt16(var, 0, 11); Marshal.WriteInt16(var, 8, (short)(v != 0 ? -1 : 0)); }   // VT_BOOL
            else { Marshal.WriteInt16(var, 0, 19); Marshal.WriteInt32(var, 8, (int)v); }                           // VT_UI4
            Fn<SetValueF>(codec, 9)(codec, ref api, var);   // 効かない作り手もある（失敗は無視・鍵の画像は出た物の中身で確かめる）
        }
        finally { Marshal.FreeHGlobal(var); }
    }

    class Enc
    {
        public IntPtr mft, codec, ev, act;
        public bool hw, async, provides;
        public bool wantedHw;   // 開いた時にハードを頼んだか（頼まずにソフトで開いた物だけ、ハードがよくなったら開き直す）
        public int w, h, fps, frames, need, haveOut;
        public uint kbps, outSize;
        public byte[] seq;
        public string name = "";
        public long t0 = clock.ElapsedTicks;
        // 開いた時の速さ（変更を無視する作り手はこの速さのまま出す）・速さを替えた後の実量の測り・作り直しの印
        public uint openKbps;
        public bool chk, rebuild;
        public int chkN;
        public long chkBytes, chkT0;

        public void Dispose()
        {
            if (mft != IntPtr.Zero)
            {
                try { Fn<ProcMsgF>(mft, 23)(mft, 0x10000002, IntPtr.Zero); Fn<ProcMsgF>(mft, 23)(mft, 0x10000001, IntPtr.Zero); } catch { }
                // 非同期の作り手は IMFShutdown を呼ばないと出来事の列と握り合って放されない
                if (async)
                {
                    IntPtr sd;
                    Guid g = IID_Shutdown;
                    if (Fn<QI>(mft, 0)(mft, ref g, out sd) >= 0 && sd != IntPtr.Zero)
                    {
                        try { Fn<NoArg>(sd, 3)(sd); } catch { }
                        Release(ref sd);
                    }
                }
            }
            Release(ref ev); Release(ref codec); Release(ref mft);
            if (act != IntPtr.Zero)
            {
                try { Fn<NoArg>(act, 34)(act); } catch { }   // IMFActivate::ShutdownObject
                Release(ref act);
            }
        }
    }

    static IntPtr NewType(Guid sub, int w, int h, int fps, uint bps, bool color = true)
    {
        IntPtr t;
        Chk(MFCreateMediaType(out t), "type");
        Guid k = MF_MT_MAJOR_TYPE, v = MFMediaType_Video;
        Fn<SetGuidF>(t, 24)(t, ref k, ref v);
        k = MF_MT_SUBTYPE; v = sub;
        Fn<SetGuidF>(t, 24)(t, ref k, ref v);
        k = MF_MT_FRAME_SIZE; Fn<SetU64F>(t, 22)(t, ref k, ((ulong)w << 32) | (uint)h);
        k = MF_MT_FRAME_RATE; Fn<SetU64F>(t, 22)(t, ref k, ((ulong)fps << 32) | 1u);
        k = MF_MT_PIXEL_ASPECT_RATIO; Fn<SetU64F>(t, 22)(t, ref k, (1UL << 32) | 1u);
        k = MF_MT_INTERLACE_MODE; Fn<SetU32F>(t, 21)(t, ref k, 2);   // 順次走査
        if (bps > 0)
        {
            k = MF_MT_AVG_BITRATE; Fn<SetU32F>(t, 21)(t, ref k, bps);
            k = MF_MT_MPEG2_PROFILE; Fn<SetU32F>(t, 21)(t, ref k, 77);   // Main（B の画像は 0 にする）
        }
        if (color) SetColor(t);
        return t;
    }

    // 色の決まりの印。ToNV12 は BT.709・16〜235 で作る＝型にも同じ印を付ける
    //（作り手が SPS の VUI に書けばスマホはそれで戻す・書かなくてもスマホの既定（HD は BT.709）とスマホが付ける印で合う）。
    // 伝達（明るさの決まり）は sRGB（画面の値そのまま）。
    static Guid MF_MT_YUV_MATRIX = new Guid("3e23d450-2c75-4d25-a00e-b91670d12327");
    static Guid MF_MT_VIDEO_NOMINAL_RANGE = new Guid("c21b8ee5-b956-4071-8daf-325edf5cab11");
    static Guid MF_MT_VIDEO_PRIMARIES = new Guid("dbfbe4d7-0740-4ee0-8192-850ab0e21935");
    static Guid MF_MT_TRANSFER_FUNCTION = new Guid("5fb0fce9-be5c-4935-a811-ec838f8eed93");

    static void SetColor(IntPtr t)
    {
        Guid k = MF_MT_YUV_MATRIX; Fn<SetU32F>(t, 21)(t, ref k, 1);            // MFVideoTransferMatrix_BT709
        k = MF_MT_VIDEO_NOMINAL_RANGE; Fn<SetU32F>(t, 21)(t, ref k, 2);       // MFNominalRange_16_235
        k = MF_MT_VIDEO_PRIMARIES; Fn<SetU32F>(t, 21)(t, ref k, 2);           // MFVideoPrimaries_BT709（sRGB と同じ原色）
        k = MF_MT_TRANSFER_FUNCTION; Fn<SetU32F>(t, 21)(t, ref k, 7);         // MFVideoTransFunc_sRGB（画面の明るさは sRGB のまま＝709 と書くとスマホが灰を浮かせる）
    }

    static void Setup(Enc e)
    {
        IntPtr m = e.mft, attrs = IntPtr.Zero;
        if (Fn<GetOne>(m, 8)(m, out attrs) >= 0 && attrs != IntPtr.Zero)
        {
            try
            {
                Guid k = MF_TRANSFORM_ASYNC; uint a;
                if (Fn<GetU32F>(attrs, 7)(attrs, ref k, out a) >= 0 && a != 0)
                {
                    e.async = true;
                    k = MF_TRANSFORM_ASYNC_UNLOCK; Chk(Fn<SetU32F>(attrs, 21)(attrs, ref k, 1), "unlock");
                }
                k = MF_LOW_LATENCY; Fn<SetU32F>(attrs, 21)(attrs, ref k, 1);
            }
            finally { Release(ref attrs); }
        }
        if (e.async) { Guid g = IID_EventGen; Chk(Fn<QI>(m, 0)(m, ref g, out e.ev), "events"); }
        { Guid g = IID_CodecAPI; if (Fn<QI>(m, 0)(m, ref g, out e.codec) < 0) e.codec = IntPtr.Zero; }
        SetCodec(e.codec, CODECAPI_AVLowLatencyMode, 1, true);
        SetCodec(e.codec, CODECAPI_RateControlMode, 0, false);           // CBR（一定の速さ）
        SetCodec(e.codec, CODECAPI_MeanBitRate, e.kbps * 1000, false);
        SetCodec(e.codec, CODECAPI_BPictureCount, 0, false);
        SetCodec(e.codec, CODECAPI_GOPSize, (uint)Math.Max(1, e.fps * 30), false);   // 鍵の画像は頼んだ時（30 秒ごとは保険）
        if (!e.hw) SetCodec(e.codec, CODECAPI_QualityVsSpeed, 33, false);
        IntPtr ot = NewType(MFVideoFormat_H264, e.w, e.h, e.fps, e.kbps * 1000);
        int oh;
        try { oh = Fn<SetTypeF>(m, 16)(m, 0, ot, 0); } finally { Release(ref ot); }
        if (oh < 0)
        {
            // 色の印を断る作り手は印なしで（スマホの既定（HD は BT.709）とスマホが付ける印で合う）
            Note("H264 " + e.name + ": 色の印を断った（0x" + oh.ToString("X8") + "）＝印なしで");
            ot = NewType(MFVideoFormat_H264, e.w, e.h, e.fps, e.kbps * 1000, false);
            try { Chk(Fn<SetTypeF>(m, 16)(m, 0, ot, 0), "output type"); } finally { Release(ref ot); }
        }
        IntPtr it = NewType(MFVideoFormat_NV12, e.w, e.h, e.fps, 0);
        int hr;
        try { hr = Fn<SetTypeF>(m, 15)(m, 0, it, 0); } finally { Release(ref it); }
        if (hr < 0)
        {
            it = NewType(MFVideoFormat_NV12, e.w, e.h, e.fps, 0, false);   // 印なしでもう一度
            try { hr = Fn<SetTypeF>(m, 15)(m, 0, it, 0); } finally { Release(ref it); }
        }
        if (hr < 0)
        {
            // 作り手の出す型から NV12 を探し、大きさと速さを足して入れる
            for (uint i = 0; hr < 0; i++)
            {
                IntPtr at;
                if (Fn<AvailTypeF>(m, 13)(m, 0, i, out at) < 0) break;
                try
                {
                    Guid k = MF_MT_SUBTYPE, sub;
                    if (Fn<GetGuidF>(at, 10)(at, ref k, out sub) >= 0 && sub == MFVideoFormat_NV12)
                    {
                        k = MF_MT_FRAME_SIZE; Fn<SetU64F>(at, 22)(at, ref k, ((ulong)e.w << 32) | (uint)e.h);
                        k = MF_MT_FRAME_RATE; Fn<SetU64F>(at, 22)(at, ref k, ((ulong)e.fps << 32) | 1u);
                        hr = Fn<SetTypeF>(m, 15)(m, 0, at, 0);
                    }
                }
                finally { Release(ref at); }
            }
            Chk(hr, "input type");
        }
        IntPtr info = Marshal.AllocHGlobal(16);
        try
        {
            Chk(Fn<StreamInfoF>(m, 7)(m, 0, info), "stream info");
            uint fl = (uint)Marshal.ReadInt32(info, 0);
            e.provides = (fl & 0x300) != 0;   // PROVIDES_SAMPLES｜CAN_PROVIDE_SAMPLES
            e.outSize = (uint)Math.Max(Marshal.ReadInt32(info, 4), e.w * e.h * 3 / 2 + 4096);
        }
        finally { Marshal.FreeHGlobal(info); }
        Chk(Fn<ProcMsgF>(m, 23)(m, 0x10000000, IntPtr.Zero), "begin");   // NOTIFY_BEGIN_STREAMING
        Fn<ProcMsgF>(m, 23)(m, 0x10000003, IntPtr.Zero);                  // NOTIFY_START_OF_STREAM
    }

    static string Friendly(IntPtr act)
    {
        IntPtr buf = Marshal.AllocHGlobal(512);
        try
        {
            Guid k = MFT_FRIENDLY_NAME; uint got;
            if (Fn<GetStrF>(act, 12)(act, ref k, buf, 256, out got) >= 0) return Marshal.PtrToStringUni(buf);
        }
        catch { }
        finally { Marshal.FreeHGlobal(buf); }
        return "?";
    }

    static Enc OpenEnc(int w, int h, uint kbps, int fps, bool wantHw)
    {
        lock (mfLock) { if (!mfUp) { Chk(MFStartup(0x20070, 0), "MFStartup"); mfUp = true; } }
        if (wantHw)
        {
            IntPtr acts; uint n;
            byte[] oi = new byte[32];
            MFMediaType_Video.ToByteArray().CopyTo(oi, 0); MFVideoFormat_H264.ToByteArray().CopyTo(oi, 16);
            GCHandle ho = GCHandle.Alloc(oi, GCHandleType.Pinned);
            try
            {
                // 4＝HARDWARE・0x40＝SORTANDFILTER（よい順）
                if (MFTEnumEx(MFT_CATEGORY_VIDEO_ENCODER, 0x4 | 0x40, IntPtr.Zero, ho.AddrOfPinnedObject(), out acts, out n) >= 0 && acts != IntPtr.Zero)
                {
                    Enc got = null;
                    for (int i = 0; i < n; i++)
                    {
                        IntPtr act = Marshal.ReadIntPtr(acts, i * IntPtr.Size);
                        if (got == null)
                        {
                            var e = new Enc { hw = true, w = w, h = h, kbps = kbps, fps = fps, name = Friendly(act) };
                            e.act = act;           // 使い終わるまで持ち、ShutdownObject してから放す（Dispose が放す）
                            act = IntPtr.Zero;
                            try
                            {
                                Guid g = IID_Transform;
                                Chk(Fn<ActivateF>(e.act, 33)(e.act, ref g, out e.mft), "activate");
                                Setup(e);
                                got = e;
                            }
                            catch (Exception x) { Note("H264 hw " + e.name + ": " + x.Message); e.Dispose(); }
                        }
                        Release(ref act);
                    }
                    Marshal.FreeCoTaskMem(acts);
                    if (got != null) return got;
                }
            }
            finally { ho.Free(); }
        }
        var s = new Enc { hw = false, w = w, h = h, kbps = kbps, fps = fps, name = "Microsoft H264 Encoder MFT" };
        try
        {
            Guid c = CLSID_MSH264Enc, g = IID_Transform;
            Chk(CoCreateInstance(ref c, IntPtr.Zero, 1, ref g, out s.mft), "create sw");
            Setup(s);
            return s;
        }
        catch { s.Dispose(); throw; }
    }

    // BGR（3 バイト）→ NV12（BT.709・16〜235）。
    // 前は BT.601 で作っていたが、型に色の印が無く、Android は HD の大きさの印の無い動画を
    // BT.709 と読む（推測）＝赤・緑・肌色の色合いがずれていた。係数は 1024 倍（Y は 219/255・色差は 224/255 を掛けた BT.709 の値・
    // 灰で色差がちょうど 128 になるよう和を 0 にそろえた）。白＝235・黒＝16。
    static void ToNV12(byte[] bgr, int w, int h, int sw, byte* dst)
    {
        byte* uv0 = dst + (long)w * h;
        fixed (byte* src0 = bgr)
        {
            byte* src = src0;
            Parallel.For(0, h / 2, yy =>
            {
                for (int dy = 0; dy < 2; dy++)
                {
                    int y = yy * 2 + dy;
                    byte* s = src + (long)y * sw * 3; byte* d = dst + (long)y * w;
                    for (int x = 0; x < w; x++, s += 3) d[x] = (byte)(((187 * s[2] + 629 * s[1] + 63 * s[0] + 512) >> 10) + 16);
                }
                byte* uv = uv0 + (long)yy * w;
                byte* r0 = src + (long)(yy * 2) * sw * 3; byte* r1 = r0 + sw * 3;
                for (int x = 0; x < w; x += 2)
                {
                    int o = x * 3;
                    int b = r0[o] + r0[o + 3] + r1[o] + r1[o + 3];
                    int g = r0[o + 1] + r0[o + 4] + r1[o + 1] + r1[o + 4];
                    int r = r0[o + 2] + r0[o + 5] + r1[o + 2] + r1[o + 5];
                    uv[x] = (byte)(((-103 * r - 347 * g + 450 * b + 2048) >> 12) + 128);
                    uv[x + 1] = (byte)(((450 * r - 409 * g - 41 * b + 2048) >> 12) + 128);
                }
            });
        }
    }

    static bool WaitEvent(Enc e, uint want, int ms)
    {
        var sw = Stopwatch.StartNew();
        while (true)
        {
            if (want == 601 && e.need > 0) return true;
            IntPtr ev;
            int hr = Fn<GetEventF>(e.ev, 3)(e.ev, 1, out ev);   // MF_EVENT_FLAG_NO_WAIT
            if (hr == MF_E_NO_EVENTS)
            {
                if (sw.ElapsedMilliseconds > ms) return false;
                System.Threading.Thread.Sleep(1);
                continue;
            }
            Chk(hr, "event");
            uint t;
            try { Fn<EvTypeF>(ev, 33)(ev, out t); } finally { Release(ref ev); }
            if (t == 601) e.need++;           // METransformNeedInput
            else if (t == 602)                // METransformHaveOutput（入れる番を待つ間に来た分も数えて取りこぼさない）
            {
                if (want == 602) return true;
                e.haveOut++;
            }
        }
    }

    // 1回の出す: 出た中身を out へ足す。出なければ false。
    static bool PullOne(Enc e, MemoryStream outp)
    {
        IntPtr bufs = Marshal.AllocHGlobal(32), mine = IntPtr.Zero, mb = IntPtr.Zero;
        try
        {
            for (int i = 0; i < 32; i++) Marshal.WriteByte(bufs, i, 0);
            if (!e.provides)
            {
                // 作り手が入れ物を出さない（ソフトの作り手）＝こちらで用意する
                Chk(MFCreateSample(out mine), "sample");
                Chk(MFCreateMemoryBuffer(e.outSize, out mb), "buffer");
                Chk(Fn<AddBufF>(mine, 42)(mine, mb), "add out buffer");
                Release(ref mb);
                Marshal.WriteIntPtr(bufs, 8, mine);
            }
            uint status;
            int hr = Fn<ProcOutF>(e.mft, 25)(e.mft, 0, 1, bufs, out status);
            IntPtr evs = Marshal.ReadIntPtr(bufs, 24);
            if (evs != IntPtr.Zero) Release(ref evs);
            IntPtr got = Marshal.ReadIntPtr(bufs, 8);
            if (hr == MF_E_NEED_MORE_INPUT) { if (got != IntPtr.Zero && got != mine) Release(ref got); return false; }
            if (hr == MF_E_STREAM_CHANGE)
            {
                if (got != IntPtr.Zero && got != mine) Release(ref got);
                IntPtr t;
                Chk(Fn<AvailTypeF>(e.mft, 14)(e.mft, 0, 0, out t), "new type");
                try { Chk(Fn<SetTypeF>(e.mft, 16)(e.mft, 0, t, 0), "set new type"); } finally { Release(ref t); }
                e.seq = null;
                return true;   // もう一度出させる
            }
            Chk(hr, "output");
            if (got == IntPtr.Zero) return false;
            IntPtr cb;
            try
            {
                Chk(Fn<GetOne>(got, 41)(got, out cb), "contiguous");
                try
                {
                    IntPtr p; uint max, cur;
                    Chk(Fn<LockF>(cb, 3)(cb, out p, out max, out cur), "lock");
                    try
                    {
                        byte[] tmp = new byte[cur];
                        Marshal.Copy(p, tmp, 0, (int)cur);
                        outp.Write(tmp, 0, tmp.Length);
                    }
                    finally { Fn<NoArg>(cb, 4)(cb); }
                }
                finally { Release(ref cb); }
            }
            finally { if (got != mine) Release(ref got); }
            return true;
        }
        finally { Release(ref mb); Release(ref mine); Marshal.FreeHGlobal(bufs); }
    }

    static byte[] SeqHeader(Enc e)
    {
        if (e.seq != null) return e.seq;
        IntPtr t;
        if (Fn<CurTypeF>(e.mft, 18)(e.mft, 0, out t) < 0) return null;
        try
        {
            Guid k = MF_MT_MPEG_SEQUENCE_HEADER; uint n;
            if (Fn<GetBlobSizeF>(t, 14)(t, ref k, out n) < 0 || n == 0 || n > 4096) return null;
            byte[] b = new byte[n]; uint got;
            if (Fn<GetBlobF>(t, 15)(t, ref k, b, n, out got) < 0) return null;
            e.seq = b;
            return b;
        }
        finally { Release(ref t); }
    }

    // Annex B の NAL の種類を見る（5＝IDR・7＝SPS）
    public static void NalKinds(byte[] b, out bool idr, out bool sps)
    {
        idr = sps = false;
        for (int i = 0; i + 3 < b.Length; i++)
        {
            if (b[i] == 0 && b[i + 1] == 0 && b[i + 2] == 1)
            {
                int t = b[i + 3] & 0x1f;
                if (t == 5) idr = true; else if (t == 7) sps = true;
                i += 2;
            }
        }
    }

    static byte[] EncodeOne(Enc e, Frame f, bool key)
    {
        int w = e.w, h = e.h;
        IntPtr smp = IntPtr.Zero, buf = IntPtr.Zero;
        var outp = new MemoryStream(64 * 1024);
        try
        {
            uint len = (uint)(w * h * 3 / 2);
            Chk(MFCreateMemoryBuffer(len, out buf), "in buffer");
            IntPtr p; uint max, cur;
            Chk(Fn<LockF>(buf, 3)(buf, out p, out max, out cur), "in lock");
            try
            {
                if (f.nv != null) CopyNV(f, w, h, (byte*)p);   // GPU で NV12 にした画像（写すだけ）
                else ToNV12(f.bgr, w, h, f.w, (byte*)p);
            }
            finally { Fn<NoArg>(buf, 4)(buf); }
            Fn<SetLenF>(buf, 6)(buf, len);
            Chk(MFCreateSample(out smp), "in sample");
            Chk(Fn<AddBufF>(smp, 42)(smp, buf), "add buffer");
            long now = (clock.ElapsedTicks - e.t0) * 10000000L / Stopwatch.Frequency;
            Fn<SetTimeF>(smp, 36)(smp, now);
            Fn<SetTimeF>(smp, 38)(smp, 10000000L / Math.Max(1, e.fps));
            if (key && e.frames > 0) SetCodec(e.codec, CODECAPI_ForceKeyFrame, 1, false);
            if (e.async)
            {
                // 前の回の後に出せる知らせが来ていた分は先に取り出す（1枚遅れを溜めない・流れの順のまま前に付ける＝捨てると続きが欠ける）
                while (e.haveOut > 0) { e.haveOut--; PullOne(e, outp); }
                if (!WaitEvent(e, 601, 1000)) throw new Exception("no need-input");
                Chk(Fn<ProcInF>(e.mft, 24)(e.mft, 0, smp, 0), "input");
                e.need--;
                // 低い遅れの形なら入れた画像はすぐ出る（出なければこの作り手は使わない＝ソフトへ）
                for (int tries = 0; tries < 3; tries++)
                {
                    if (e.haveOut > 0) e.haveOut--;
                    else if (!WaitEvent(e, 602, 1000)) throw new Exception("no output");
                    if (PullOne(e, outp) && outp.Length > 0) break;
                }
            }
            else
            {
                int hr = Fn<ProcInF>(e.mft, 24)(e.mft, 0, smp, 0);
                if (hr == MF_E_NOTACCEPTING) { while (PullOne(e, outp)) { } hr = Fn<ProcInF>(e.mft, 24)(e.mft, 0, smp, 0); }
                Chk(hr, "input");
                for (int i = 0; i < 8 && PullOne(e, outp); i++) { }
            }
            if (outp.Length == 0) throw new Exception("empty");
            e.frames++;
            byte[] r = outp.ToArray();
            bool idr, sps;
            NalKinds(r, out idr, out sps);
            if (idr && !sps)
            {
                byte[] sh = SeqHeader(e);
                if (sh != null && sh.Length > 4 && sh[0] == 0 && sh[1] == 0)
                {
                    byte[] j = new byte[sh.Length + r.Length];
                    sh.CopyTo(j, 0); r.CopyTo(j, sh.Length);
                    r = j;
                }
            }
            return r;
        }
        finally { Release(ref smp); Release(ref buf); }
    }

    // 流れ（接続）ごとの作る担当（Lane）。
    // 作り手（Enc）はその担当のスレッドだけが触る＝主のスレッドは作っている間に次の画像を撮れる（撮るのと作るを重ねる）。
    class Job
    {
        public int tag; public Frame f; public uint kbps; public int fps; public bool key, sync, stop;
        public byte[] res; public bool isKey, isHw; public Exception err; public long us;
        public System.Threading.ManualResetEvent done;
    }
    class Lane
    {
        public int sid; public Enc e;
        public readonly Queue<Job> q = new Queue<Job>();
        public System.Threading.Thread th;
        public long rebuiltAt = -KBPS_REBUILD_MS;   // 速さが効かないので作り直した時刻（clock の ms）
    }
    static Dictionary<int, Lane> lanes = new Dictionary<int, Lane>();   // 主のスレッドだけが触る
    static readonly object outLock = new object();                     // 標準出力（主のスレッドの答えと担当の答えを混ぜない）
    static Stream output;

    static Lane LaneOf(int sid)
    {
        Lane L;
        if (lanes.TryGetValue(sid, out L)) return L;
        L = new Lane { sid = sid };
        var lane = L;
        L.th = new System.Threading.Thread(() => LaneLoop(lane)) { IsBackground = true, Name = "venc-" + sid };
        L.th.Start();
        lanes[sid] = L;
        return L;
    }

    static void Put(Lane L, Job j)
    {
        lock (L.q) { L.q.Enqueue(j); System.Threading.Monitor.Pulse(L.q); }
    }

    static void LaneLoop(Lane L)
    {
        try { CoInitializeEx(IntPtr.Zero, 0); } catch { }   // 0＝COINIT_MULTITHREADED（ソフトの作り手は CoCreateInstance で作る）
        while (true)
        {
            Job j;
            lock (L.q)
            {
                while (L.q.Count == 0) System.Threading.Monitor.Wait(L.q);
                j = L.q.Dequeue();
            }
            if (j.stop)
            {
                if (L.e != null) { try { L.e.Dispose(); } catch { } L.e = null; }
                j.done.Set();
                return;
            }
            var sw = Stopwatch.StartNew();
            try { j.res = VEnc(L, j.f, j.kbps, j.fps, j.key, out j.isKey, out j.isHw); }
            catch (Exception x) { j.err = x; Note("venc: " + x.Message); }
            j.us = Us(sw);
            if (j.sync) { j.done.Set(); continue; }
            // 非同期の答え: 状態 10＝できた（番号の所にカード）・-14＝作れない
            lock (outLock)
            {
                try
                {
                    if (j.err != null) Head(output, -14, j.tag, 0, j.us, 0, 0);
                    else
                    {
                        Head(output, 10, j.tag, j.f.hash, j.us, (j.isKey ? 1 : 0) | (j.isHw ? 2 : 0), j.res.Length);
                        output.Write(j.res, 0, j.res.Length);
                    }
                    output.Flush();
                }
                catch { }   // サーバーが閉じた＝主のスレッドも抜ける
            }
        }
    }

    // venc の本体: (中身, 鍵の画像か)。作り手は大きさが変わった・失敗した時に作り直す。ハードが失敗したらこの起動の間はソフト。
    static byte[] VEnc(Lane L, Frame f, uint kbps, int fps, bool key, out bool isKey, out bool isHw)
    {
        int w = f.w & ~1, h = f.h & ~1;
        if (w < 16 || h < 16) throw new Exception("too small");
        Enc e = L.e;
        if (e != null && (e.w != w || e.h != h || e.fps != fps)) { e.Dispose(); L.e = e = null; key = true; }
        // ハードを休む・避けるためにソフトで開いた作り手は、ハードを使ってよくなったら開き直す
        // （ハードを頼んだのにソフトしか無かった作り手＝wantedHw は開き直さない＝毎枚作り直さない）
        if (e != null && !e.hw && !e.wantedHw && hwOnly == null && HwAllowed()) { e.Dispose(); L.e = e = null; key = true; }
        // 前の画像で「速さの変更が効かない」と決めた作り手は、この画像で作り直す（鍵の画像から・下の OpenEnc）
        if (e != null && e.rebuild) { e.Dispose(); L.e = e = null; key = true; }
        bool swThisFrame = false;   // この1枚はソフトで（時間切れ型の失敗の後）
        for (int attempt = 0; ; attempt++)
        {
            if (e == null)
            {
                bool wantHw = hwOnly == "hw" || (hwOnly == null && !swThisFrame && HwAllowed());
                e = OpenEnc(w, h, kbps, fps, wantHw);
                e.wantedHw = wantHw;
                e.openKbps = kbps;
                L.e = e;
                key = true;
                Note("H264: " + (e.hw ? "hw " : "sw ") + e.name + " " + w + "x" + h + " " + kbps + "kbps");
            }
            if (e.kbps != kbps)
            {
                SetCodec(e.codec, CODECAPI_MeanBitRate, kbps * 1000, false); e.kbps = kbps;
                // ハードは効いたかを次の fps 枚の実量で確かめる（ソフトは効く＝測らない）。
                // 測りの途中でまた替わっても測りは続ける（軽微: 詰まりで 1 秒ごとに下げ続ける間に、決める前に捨てられ続けない・比べるのは最後の頼み）
                if (e.hw && !e.chk) { e.chk = true; e.chkN = 0; e.chkBytes = 0; e.chkT0 = clock.ElapsedMilliseconds; }
            }
            var took = Stopwatch.StartNew();
            try
            {
                byte[] r = EncodeOne(e, f, key);
                bool idr, sps;
                NalKinds(r, out idr, out sps);
                if (key && !(idr && sps))
                {
                    // 鍵の画像を頼んだのに出なかった＝作り直す（作り直した最初の画像は必ず鍵の画像）。
                    // 作り直しても SPS の付いた鍵の画像が出ない＝スマホで戻せない＝失敗
                    if (attempt > 0) throw new Exception("no key frame with SPS");
                    e.Dispose(); L.e = e = null;
                    continue;
                }
                isKey = idr; isHw = e.hw;
                if (e.chk && !idr) KbpsCheck(L, e, r.Length);   // 鍵の画像は量に数えない
                return r;
            }
            catch (Exception x)
            {
                Note("H264 " + (e.hw ? "hw" : "sw") + ": " + x.Message);
                bool wasHw = e.hw;
                e.Dispose(); L.e = e = null;
                if (wasHw && hwOnly == null)
                {
                    // 1回目はハードで作り直す。
                    // 1 分の内に2回目ならソフトに倒し、5 分たったらハードを試し直す（サーバーが sw を言った時は戻さない）
                    bool again = HwFailed();
                    // 時間切れ型（遅い失敗）は同じ1枚でハードを作り直さない（もう一度 1〜3 秒かかり、サーバーの監視 5 秒に止められる）
                    // ＝この1枚はソフトで作り、次の画像でハードを試す
                    if (took.ElapsedMilliseconds >= 500) swThisFrame = true;
                    if (again) swThisFrame = true;
                    if (attempt < 2) continue;
                }
                throw;
            }
        }
    }

    // ハードの作り手で速さを替えた後、鍵の画像でない fps 枚（約 1 秒）の実量（byte×8÷秒・秒は 測った時間 と 枚数÷fps の長い方）を頼んだ速さと比べ、
    // 1.3 倍を越える（下げたのに下がらない）か、0.7 倍を下回りかつ開いた時の速さの 0.7 倍以上（上げたのに開いた時の速さで頭打ち）なら、
    // 次の画像で作り直す（鍵の画像から）。下回る方を開いた時の速さで絞るのは、止まった画面では効いていても画像が小さく頼んだ速さに届かない
    // （作り直すと重い鍵の画像を足すだけ）ため。作り直しは KBPS_REBUILD_MS に 1 回まで（その内なら測り直す）。
    // 軽微: fps 枚そろわなくても、1 秒たって fps/2 枚以上あれば決める（届く画像が毎秒 fps 枚に満たない詰まりの間も 1 秒で決める）
    const long KBPS_REBUILD_MS = 3000;

    static void KbpsCheck(Lane L, Enc e, int bytes)
    {
        e.chkBytes += bytes;
        int fps = Math.Max(1, e.fps);
        long now = clock.ElapsedMilliseconds;
        if (++e.chkN < fps && !(now - e.chkT0 >= 1000 && e.chkN >= Math.Max(1, fps / 2))) return;
        double sec = Math.Max((now - e.chkT0) / 1000.0, (double)e.chkN / fps);
        long real = (long)(e.chkBytes * 8 / sec / 1000);
        e.chk = false;
        bool high = real > e.kbps * 1.3, low = real < e.kbps * 0.7 && real >= e.openKbps * 0.7;
        if (!high && !low) return;
        if (now - L.rebuiltAt < KBPS_REBUILD_MS) { e.chk = true; e.chkN = 0; e.chkBytes = 0; e.chkT0 = now; return; }
        L.rebuiltAt = now;
        e.rebuild = true;
        Note("H264: 速さの変更が効かないので作り直す（頼み " + e.kbps + " 実 " + real + " kbps）");
    }

    // 流れの担当を止めて作り手をしまう（担当のスレッドでしまう・作りかけは先に終える）。
    // wait＝false は待たない（vend は即答＝ハードの作り手の片付け（数百 ms）で主のスレッド＝もう 1 台の撮りを止めない。
    // サーバーは vend の答えの中身を見ない・担当が後から書く vsub の答えは待ち人がいなければ捨てる）。終わり（quit）・試しは待つ
    static void VEnd(int sid, bool wait)
    {
        Lane L;
        if (!lanes.TryGetValue(sid, out L)) return;
        lanes.Remove(sid);
        var j = new Job { stop = true, done = new System.Threading.ManualResetEvent(false) };
        Put(L, j);
        // サーバーの待ち（5 秒）より短く＝待ち切れなかった担当は裏のスレッドのまま残しても exe の終わりで消える
        if (wait) j.done.WaitOne(3000);
    }

    static void Note(string s) { try { Console.Error.WriteLine(s); Console.Error.Flush(); } catch { } }

    static void Head(Stream o, int status, int id, ulong hash, long t1, long t2, int len)
    {
        byte[] b = new byte[32];
        b[0] = (byte)'K'; b[1] = (byte)'S'; b[2] = (byte)'C'; b[3] = (byte)'1';
        BitConverter.GetBytes(status).CopyTo(b, 4); BitConverter.GetBytes(id).CopyTo(b, 8);
        BitConverter.GetBytes(hash).CopyTo(b, 12);
        BitConverter.GetBytes((int)Math.Min(t1, int.MaxValue)).CopyTo(b, 20);
        BitConverter.GetBytes((int)Math.Min(t2, int.MaxValue)).CopyTo(b, 24);
        BitConverter.GetBytes(len).CopyTo(b, 28);
        o.Write(b, 0, 32);
    }

    static long Us(Stopwatch s) { return s.ElapsedTicks * 1000000 / Stopwatch.Frequency; }

    // 主のスレッドの答え（担当の非同期の答えと混ざらないよう書く錠の中で・頭と中身をまとめて）
    static void Reply(int status, int id, ulong hash, long t1, long t2, byte[] body)
    {
        lock (outLock)
        {
            Head(output, status, id, hash, t1, t2, body != null ? body.Length : 0);
            if (body != null) output.Write(body, 0, body.Length);
            output.Flush();
        }
    }

    [STAThread]
    static int Main(string[] args)
    {
        try { if (!SetProcessDpiAwarenessContext(new IntPtr(-4))) SetProcessDPIAware(); }
        catch (EntryPointNotFoundException) { SetProcessDPIAware(); }
        try { timeBeginPeriod(1); } catch { }   // ハードの作り手の知らせ待ちの Sleep(1) を 15.6ms にしない
        // 毎秒 60 枚で 1 枚 4〜9MB の画像を作る＝止める形の大きな片付け（GC）で撮りが止まらないよう、裏で片付ける形を頼む
        try { System.Runtime.GCSettings.LatencyMode = System.Runtime.GCLatencyMode.SustainedLowLatency; } catch { }
        if (args.Length >= 1 && Aud.Mine(args[0])) return Aud.Run(args);   // 音の撮り手と、その試し
        if (args.Length >= 1 && args[0] == "bench") return Bench(args);
        if ((args.Length == 8 || args.Length == 9) && args[0] == "vbench") return VBench(args);
        if (args.Length == 6 && args[0] == "vreopen") return VReopen(args);
        if (args.Length == 1 && args[0] == "dtest") return DirtyTest();
        if (args.Length >= 5 && args[0] == "gbench") return GBench(args);
        // サーバーが「GPU の道で落ち続ける」と見た時の保険＝GPU の縮めを使わない（ほかは同じ serve）
        if (args.Length == 1 && args[0] == "nogpu") { gpuOff = true; Note("GPU: 受け口の指示で GPU の縮めを使いません"); }
        var input = new StreamReader(Console.OpenStandardInput());
        output = Console.OpenStandardOutput();
        var keep = new List<Frame>();
        int next = 0;
        string line;
        while ((line = input.ReadLine()) != null)
        {
            string[] a = line.Trim().Split(' ');
            try
            {
                if (a[0] == "quit") break;
                if (a[0] == "shot" && a.Length >= 7 && a.Length <= 12)
                {
                    // "shot L T W H OW OH [REF] [nv] [s=SID] [w=MS] [c=OWNER]"
                    // c=OWNER＝撮る流れの番号（別の流れが今の画面を映している間は写す画面を替えない＝PickOutput）
                    // REF（数）＝この接続の1つ前の撮りの番号＝変わったマス目の印を答えの本文に（覚えていない・形違い＝本文なし）
                    // nv＝動画の画像（GPU で NV12）・s=SID w=MS＝流れ SID がまだ見ていない写しが無ければ新しい画像を MS まで待つ（0〜200）。
                    //   答えの t1＝待った µs・t2＝撮って縮める µs（待ちを除く）
                    int l = int.Parse(a[1]), t = int.Parse(a[2]), w = int.Parse(a[3]), h = int.Parse(a[4]);
                    int ow = int.Parse(a[5]), oh = int.Parse(a[6]);
                    if (w <= 0 || h <= 0 || ow <= 0 || oh <= 0 || ow > w || oh > h || w > MAX_SIDE || h > MAX_SIDE) throw new Exception("bad size");
                    int rid = -1, sid = -1, waitMs = 0; bool nv = false;
                    shotOwner = -1;
                    for (int i = 7; i < a.Length; i++)
                    {
                        if (a[i] == "nv") nv = true;
                        else if (a[i].StartsWith("c=", StringComparison.Ordinal)) shotOwner = int.Parse(a[i].Substring(2));
                        else if (a[i].StartsWith("s=", StringComparison.Ordinal)) sid = int.Parse(a[i].Substring(2));
                        else if (a[i].StartsWith("w=", StringComparison.Ordinal)) waitMs = Math.Max(0, Math.Min(200, int.Parse(a[i].Substring(2))));
                        else if (i == 7) rid = int.Parse(a[i]);
                        else throw new Exception("bad shot arg");
                    }
                    var f = new Frame { id = ++next, w = ow, h = oh };
                    long usGrab, usWait;
                    int how = Shot(l, t, w, h, f, nv, waitMs, sid, out usWait, out usGrab);
                    byte[] tiles = rid >= 0 ? DirtyAny(keep.Find(x => x.id == rid), f) : null;
                    keep.Add(f);
                    // 2台で映しても押し出されにくく。担当が作っている画像は担当が持つ（押し出しても作れる）
                    while (keep.Count > 8) keep.RemoveAt(0);
                    Reply(how, f.id, f.hash, usWait, usGrab, tiles);
                }
                else if (a[0] == "enc" && a.Length == 3)
                {
                    int id = int.Parse(a[1]), q = int.Parse(a[2]);
                    Frame f = keep.Find(x => x.id == id);
                    if (f == null || f.bgr == null) Reply(-2, id, 0, 0, 0, null);   // NV12 の画像（動画用）は JPEG にしない＝撮り直してもらう
                    else
                    {
                        var sw = Stopwatch.StartNew();
                        byte[] j = Encode(f, q);
                        Reply(0, id, f.hash, Us(sw), 0, j);
                    }
                }
                else if ((a[0] == "venc" && (a.Length == 6 || (a.Length == 7 && a[6] == "sw")))
                      || (a[0] == "vsub" && (a.Length == 7 || (a.Length == 8 && a[7] == "sw"))))
                {
                    // "venc SID ID KBPS FPS KEY [sw]" → 覚えた画像 ID を流れ SID の H.264 に。t2＝1 鍵の画像｜2 ハード
                    // sw＝ハードを使わない（前の exe がハードの作り手の中で固まって止められた）
                    // "vsub TAG SID ID KBPS FPS KEY [sw]" → 担当に頼んで答えを待たない（主のスレッドは次の shot へ）。
                    //   答えは作り終わった時に担当が書く（状態 10＝できた・-14＝作れない・-12＝覚えていない画像・番号の所に TAG）
                    bool sub = a[0] == "vsub";
                    int o = sub ? 1 : 0;
                    int tag = sub ? int.Parse(a[1]) : 0;
                    if (a.Length == 7 + o) HwForbid();   // サーバーが sw＝この起動の間はソフト
                    int sid = int.Parse(a[1 + o]), id = int.Parse(a[2 + o]), fps = int.Parse(a[4 + o]);
                    uint kbps = uint.Parse(a[3 + o]);
                    if (kbps < 100 || kbps > 100000 || fps < 1 || fps > 120) throw new Exception("bad args");
                    Frame f = keep.Find(x => x.id == id);
                    if (f == null) Reply(sub ? -12 : -2, sub ? tag : id, 0, 0, 0, null);
                    else if (sub)
                        Put(LaneOf(sid), new Job { tag = tag, f = f, kbps = kbps, fps = fps, key = a[5 + o] == "1" });
                    else
                    {
                        var j = new Job { f = f, kbps = kbps, fps = fps, key = a[5] == "1", sync = true,
                                          done = new System.Threading.ManualResetEvent(false) };
                        Put(LaneOf(sid), j);
                        j.done.WaitOne();
                        if (j.err != null) Reply(-4, id, 0, 0, 0, null);
                        else Reply(0, id, f.hash, j.us, (j.isKey ? 1 : 0) | (j.isHw ? 2 : 0), j.res);
                    }
                }
                else if (a[0] == "vend" && a.Length == 2)
                {
                    int sid = int.Parse(a[1]);
                    VEnd(sid, false);   // 待たずに答える
                    seen.Remove(sid);
                    Reply(0, 0, 0, 0, 0, null);
                }
                else Reply(-3, 0, 0, 0, 0, null);
            }
            catch (Exception e)
            {
                Note(a[0] + ": " + e.Message);
                int tag;
                // vsub の答えはカード付きで（サーバーは vsub の同期の答えを待っていない＝-1 を返すと次の答えとずれる）
                try
                {
                    if (a[0] == "vsub" && a.Length > 1 && int.TryParse(a[1], out tag)) Reply(-14, tag, 0, 0, 0, null);
                    else Reply(-1, 0, 0, 0, 0, null);
                }
                catch { break; }
            }
        }
        foreach (int sid in new List<int>(lanes.Keys)) VEnd(sid, true);
        DxClose();
        return 0;
    }

    // 試し: "vbench 画像.png KBPS FPS N 出す.h264 hw|sw|auto 段 [KBPS2@M]" → 画像を毎枚 段 px ずつ上へ流して N 枚作り、各段の数を出す
    // （画面の無い所でも測れる・出した .h264 は ffmpeg で戻して字のにじみを測る）。
    // KBPS2@M＝M 枚目から速さを KBPS2 に替える（途中の速さ替えが効くか）＝前半（M 枚より前）・後半（M 枚から）の
    // 鍵でない画像の 1 枚平均を出す。「KBPS2@M,KBPS3@M3…」＝何度も替える（詰まりで下げ続ける形・区間ごとの平均と鍵の画像の枚目も出す）。
    // FPS は「FPS/SEND」も可（作り手は FPS・送るのは毎秒 SEND 枚＝届く画像が毎秒 fps 枚に満たない形）
    // 試し: "vreopen 画像.png KBPS FPS hw|sw|auto 回" → 同じ exe の中で流れ 1・2・…を順に開いて 5 枚ずつ作って閉じ（vend を待つ）、
    // 流れごとの 1 枚目（作り手を開く分を含む）と 2 枚目からの中央を ms で出す（1 回目は起動して初めての読み込み込み・2 回目からが本番の開き直しに近い）。
    static int VReopen(string[] a)
    {
        var dec = BitmapDecoder.Create(new Uri(Path.GetFullPath(a[1])), BitmapCreateOptions.None, BitmapCacheOption.OnLoad);
        var src = new FormatConvertedBitmap(dec.Frames[0], PixelFormats.Bgr24, null, 0);
        int w = src.PixelWidth, h = src.PixelHeight;
        byte[] img = new byte[w * h * 3];
        src.CopyPixels(img, w * 3, 0);
        uint kbps = uint.Parse(a[2]); int fps = int.Parse(a[3]), rounds = int.Parse(a[5]);
        if (a[4] != "hw" && a[4] != "sw" && a[4] != "auto") throw new Exception("hw|sw|auto");
        if (rounds < 1 || fps < 1) throw new Exception("回・FPS は 1 以上");
        hwOnly = a[4] == "auto" ? null : a[4];
        for (int r = 1; r <= rounds; r++)
        {
            var lane = LaneOf(r);
            var es = new List<double>();
            string name = "?"; bool isHw = false;
            for (int i = 0; i < 5; i++)
            {
                var f = new Frame { id = i + 1, w = w, h = h, bgr = (byte[])img.Clone() };
                var sw = Stopwatch.StartNew();
                var job = new Job { f = f, kbps = kbps, fps = fps, key = i == 0, sync = true, done = new System.Threading.ManualResetEvent(false) };
                Put(lane, job);
                job.done.WaitOne();
                if (job.err != null) throw job.err;
                es.Add(Us(sw) / 1000.0);
                isHw = job.isHw;
                if (lane.e != null) name = lane.e.name;
                int left = 1000 / fps - (int)sw.ElapsedMilliseconds;   // 作った時間を引く（vbench と同じ）
                if (left > 0) System.Threading.Thread.Sleep(left);
            }
            VEnd(r, true);
            var rest = es.GetRange(1, es.Count - 1); rest.Sort();
            Console.WriteLine("流れ {0}: 1 枚目 {1:F1} ms・2 枚目から 中央 {2:F1} ms {3} [{4}]", r, es[0], rest[rest.Count / 2], isHw ? "hw" : "sw", name);
            System.Threading.Thread.Sleep(300);
        }
        return 0;
    }

    static int VBench(string[] a)
    {
        var dec = BitmapDecoder.Create(new Uri(Path.GetFullPath(a[1])), BitmapCreateOptions.None, BitmapCacheOption.OnLoad);
        var src = new FormatConvertedBitmap(dec.Frames[0], PixelFormats.Bgr24, null, 0);
        int w = src.PixelWidth, h = src.PixelHeight;
        byte[] img = new byte[w * h * 3];
        src.CopyPixels(img, w * 3, 0);
        string[] fs = a[3].Split('/');
        uint kbps = uint.Parse(a[2]); int fps = int.Parse(fs[0]), n = int.Parse(a[4]);
        int send = fs.Length > 1 ? Math.Max(1, int.Parse(fs[1])) : fps;
        hwOnly = a[6] == "auto" ? null : a[6];
        int step = int.Parse(a[7]);
        var chAt = new List<int>(); var chK = new List<uint>();
        if (a.Length >= 9)
        {
            foreach (string part in a[8].Split(','))
            {
                string[] km = part.Split('@');
                if (km.Length != 2) throw new Exception("KBPS2@M");
                chK.Add(uint.Parse(km[0])); chAt.Add(int.Parse(km[1]));
            }
        }
        int at = chAt.Count > 0 ? chAt[0] : n;
        long aBytes = 0, bBytes = 0; int aN = 0, bN = 0;
        var segBytes = new long[chAt.Count + 1]; var segN = new int[chAt.Count + 1]; var keyAt = new List<int>();
        var es = new List<double>(); long keyBytes = 0, pBytes = 0; int keys = 0, ps = 0; bool hw = false;
        // 本番と同じく流れの担当のスレッド（Lane・MTA）で作る＝担当のスレッドでハードの作り手が動くかもこの試しで分かる
        var lane = LaneOf(1);
        string name = "?";
        using (var fo = File.Create(a[5]))
        {
            for (int i = 0; i < n; i++)
            {
                var f = new Frame { id = i + 1, w = w, h = h, bgr = new byte[img.Length] };
                int off = (int)((long)i * step % h);
                Buffer.BlockCopy(img, off * w * 3, f.bgr, 0, (h - off) * w * 3);
                Buffer.BlockCopy(img, 0, f.bgr, (h - off) * w * 3, off * w * 3);
                var sw = Stopwatch.StartNew();
                int seg = 0;
                while (seg < chAt.Count && i >= chAt[seg]) seg++;
                uint kb = seg > 0 ? chK[seg - 1] : kbps;
                var job = new Job { f = f, kbps = kb, fps = fps, key = i == 0, sync = true, done = new System.Threading.ManualResetEvent(false) };
                Put(lane, job);
                job.done.WaitOne();
                if (job.err != null) throw job.err;
                byte[] v = job.res;
                bool isKey = job.isKey, isHw = job.isHw;
                if (lane.e != null) name = lane.e.name;
                es.Add(Us(sw) / 1000.0);
                hw = isHw;
                if (isKey) { keys++; keyBytes += v.Length; } else { ps++; pBytes += v.Length; }
                if (!isKey) { if (i < at) { aN++; aBytes += v.Length; } else { bN++; bBytes += v.Length; } segN[seg]++; segBytes[seg] += v.Length; }
                else keyAt.Add(i);
                fo.Write(v, 0, v.Length);
                // 本当の速さで回す（作り手の速さの決めに合わせる・SEND を付けた時は毎秒 SEND 枚）
                double left = 1000.0 / send - sw.ElapsedMilliseconds;
                if (left > 0) System.Threading.Thread.Sleep((int)left);
            }
        }
        VEnd(1, true);
        var sorted = new List<double>(es); sorted.Sort();
        Console.WriteLine("{0}x{1} {2}kbps {3}fps {4} [{5}] enc 中央 {6:F1} ms 最大 {7:F1} ms・鍵 {8} 枚 平均 {9} KB・ほか {10} 枚 平均 {11:F1} KB",
            w, h, kbps, fps, hw ? "hw" : "sw", name, sorted[sorted.Count / 2], sorted[sorted.Count - 1], keys,
            keys > 0 ? keyBytes / keys / 1024 : 0, ps, ps > 0 ? pBytes / (double)ps / 1024 : 0);
        if (a.Length >= 9)
        {
            string chs = "", segs = "";
            for (int c = 0; c < chAt.Count; c++) chs += "→" + chK[c] + "@" + chAt[c];
            for (int s = 0; s <= chAt.Count; s++)
                segs += string.Format(" {0}:{1:F1}", s > 0 ? chK[s - 1] : kbps, segN[s] > 0 ? segBytes[s] / (double)segN[s] / 1024 : 0);
            Console.WriteLine("速さ替え {0}{1}（送る 毎秒 {2} 枚）: 前半 {3} 枚 平均 {4:F1} KB・後半 {5} 枚 平均 {6:F1} KB（鍵の絵を除く）・区間{7} KB・鍵の絵 {8} 枚目",
                kbps, chs, send, aN, aN > 0 ? aBytes / (double)aN / 1024 : 0, bN, bN > 0 ? bBytes / (double)bN / 1024 : 0, segs,
                string.Join(",", keyAt));
        }
        return 0;
    }

    // ---- 変わったマス目 ----
    // 前の画像 p と今の画像 f を T=32px 角のマスに切り、1画素でも違うマスの印（cols*rows ビット・行の順・1バイトに下位から8マス）。同じなら全部 0。
    // p が無い・大きさが違う・中身が無い＝null（分からない＝大きい変化）。マスの行ごとに Parallel.For（各スレッドは自分のマスの行だけ書く＝競合なし）。
    // マスの境は 32px×3＝96 バイト＝8 の倍数＝ulong で比べても画素の境とずれない（端のマスの残りは1バイトずつ）。
    public const int TILE = 32;

    static byte[] DirtyTiles(Frame p, Frame f)
    {
        if (p == null || f == null || p.bgr == null || f.bgr == null || p.w != f.w || p.h != f.h || p.bgr.Length != f.bgr.Length
            || f.w <= 0 || f.h <= 0) return null;
        int w = f.w, h = f.h, cols = (w + TILE - 1) / TILE, rows = (h + TILE - 1) / TILE, stride = w * 3;
        bool[] dirty = new bool[cols * rows];
        fixed (byte* pa0 = p.bgr, fa0 = f.bgr)
        {
            byte* pa = pa0, fa = fa0;
            Parallel.For(0, rows, r =>
            {
                int y0 = r * TILE, y1 = Math.Min(h, y0 + TILE), at = r * cols;
                for (int y = y0; y < y1; y++)
                {
                    byte* ra = pa + (long)y * stride, rb = fa + (long)y * stride;
                    for (int c = 0; c < cols; c++)
                    {
                        if (dirty[at + c]) continue;
                        int b0 = c * TILE * 3, b1 = Math.Min(w, (c + 1) * TILE) * 3, n8 = (b1 - b0) / 8;
                        ulong* qa = (ulong*)(ra + b0), qb = (ulong*)(rb + b0);
                        bool d = false;
                        for (int i = 0; i < n8 && !d; i++) d = qa[i] != qb[i];
                        for (int i = b0 + n8 * 8; i < b1 && !d; i++) d = ra[i] != rb[i];
                        if (d) dirty[at + c] = true;
                    }
                }
            });
        }
        byte[] mask = new byte[(cols * rows + 7) / 8];
        for (int i = 0; i < dirty.Length; i++) if (dirty[i]) mask[i >> 3] |= (byte)(1 << (i & 7));
        return mask;
    }

    // screencap.exe dtest: 作った画像2枚でマス目の印を確かめる（マスの境・端のマスの残り・1バイトの違い・同じ・大きさ違い・速さ）。0＝ok・1＝ng。
    static int DirtyTest()
    {
        int fails = 0;
        Func<int, int, Frame> mk = (w, h) =>
        {
            var g = new Frame { w = w, h = h, bgr = new byte[w * h * 3] };
            for (int i = 0; i < g.bgr.Length; i++) g.bgr[i] = (byte)(i * 7 + 3);
            return g;
        };
        Func<Frame, Frame> copy = s => new Frame { w = s.w, h = s.h, bgr = (byte[])s.bgr.Clone() };
        Func<byte[], string> bits = m =>
        {
            if (m == null) return "null";
            var o = new List<string>();
            for (int i = 0; i < m.Length * 8; i++) if ((m[i >> 3] >> (i & 7) & 1) != 0) o.Add(i.ToString());
            return "[" + string.Join(",", o) + "]";
        };
        Action<string, string, string> eq = (what, want, got) =>
        {
            if (want != got) { fails++; Console.WriteLine("ng " + what + ": want " + want + " got " + got); }
        };
        Frame a = mk(100, 70);   // マスは 4×3＝12（右の列は 4px・下の段は 6px）
        Frame b = copy(a);
        eq("同じ", "[]", bits(DirtyTiles(a, b)));
        eq("印の長さ", "2", DirtyTiles(a, b).Length.ToString());
        b.bgr[(0 * 100 + 31) * 3 + 2] ^= 1;   // (31, 0) の R＝マス 0 の右の端
        eq("升の右の端", "[0]", bits(DirtyTiles(a, b)));
        b = copy(a); b.bgr[(0 * 100 + 32) * 3] ^= 1;   // (32, 0)＝マス 1 の左の端
        eq("次の升の左の端", "[1]", bits(DirtyTiles(a, b)));
        b = copy(a); b.bgr[(69 * 100 + 99) * 3 + 1] ^= 0x80;   // (99, 69) の G＝右下の端のマス（残りのバイト）
        eq("右下の端の升", "[11]", bits(DirtyTiles(a, b)));
        b = copy(a); b.bgr[(40 * 100 + 64) * 3 + 1] ^= 1; b.bgr[(5 * 100 + 97) * 3] ^= 1;   // (64,40)＝マス 6・(97,5)＝マス 3
        eq("離れた2か所", "[3,6]", bits(DirtyTiles(a, b)));
        b = copy(a); b.bgr[(32 * 100 + 0) * 3] ^= 1;   // (0, 32)＝2段目の左
        eq("2段目の左", "[4]", bits(DirtyTiles(a, b)));
        eq("大きさ違い", "null", bits(DirtyTiles(a, mk(100, 72))));
        eq("前が無い", "null", bits(DirtyTiles(null, a)));
        // 速さ（1664×936・1画素だけ違う＝全部比べる最悪の形に近い）
        Frame c = mk(1664, 936), d = copy(c);
        d.bgr[(900 * 1664 + 1600) * 3] ^= 1;
        DirtyTiles(c, d);
        var sw = Stopwatch.StartNew();
        byte[] m2 = null;
        for (int i = 0; i < 20; i++) m2 = DirtyTiles(c, d);
        double ms = Us(sw) / 1000.0 / 20;
        eq("大きい絵の1画素", "[" + (28 * 52 + 50) + "]", bits(m2));
        // 一番重いのは「全く同じ」（早抜けが無い）の大きい画像（USB の原寸・big）＝撮りの遅れにそのまま乗る
        string more = "";
        foreach (var wh in new[] { new[] { 2560, 1440 }, new[] { 4096, 2304 } })
        {
            Frame e1 = mk(wh[0], wh[1]), e2 = copy(e1);
            DirtyTiles(e1, e2);
            var sw2 = Stopwatch.StartNew();
            for (int i = 0; i < 10; i++) DirtyTiles(e1, e2);
            more += string.Format(" {0}x{1} 同じ {2:F2} ms", wh[0], wh[1], Us(sw2) / 1000.0 / 10);
        }
        // 写しの形式の見分け（D3D11_TEXTURE2D_DESC を偽って通す・16 バイト目＝Format）。
        // 8 ビットの BGRA 系は通し、FP16（10＝HDR）・R10G10B10A2（24）・R8G8B8A8（28）・不明（0）は GDI へ
        IntPtr fd = Marshal.AllocHGlobal(44);
        try
        {
            foreach (var fc in new[] { new[] { 87, 1 }, new[] { 88, 1 }, new[] { 90, 1 }, new[] { 91, 1 },
                                       new[] { 10, 0 }, new[] { 24, 0 }, new[] { 28, 0 }, new[] { 0, 0 } })
            {
                for (int i = 0; i < 44; i += 4) Marshal.WriteInt32(fd, i, 0);
                Marshal.WriteInt32(fd, 0, 1920); Marshal.WriteInt32(fd, 4, 1080); Marshal.WriteInt32(fd, 8, 1); Marshal.WriteInt32(fd, 12, 1);
                Marshal.WriteInt32(fd, 16, fc[0]); Marshal.WriteInt32(fd, 20, 1);
                string got = "通す";
                try { CheckFormat(fd); } catch (BadFormat) { got = "GDI"; }
                eq("形式 " + fc[0], fc[1] == 1 ? "通す" : "GDI", got);
            }
        }
        finally { Marshal.FreeHGlobal(fd); }
        // 範囲が写しの中か＝写しが小さく作り直された後は、前に通った範囲も外
        int kox = ox, koy = oy, kdw = dw, kdh = dh;
        ox = 0; oy = 0; dw = 2880; dh = 1800;
        eq("写しの中", "True", InDesk(0, 0, 2880, 1800).ToString());
        eq("写しの右へ 1", "False", InDesk(1, 0, 2880, 1800).ToString());
        eq("写しの下へ 1", "False", InDesk(0, 1, 2880, 1800).ToString());
        eq("写しの左の外", "False", InDesk(-1, 0, 100, 100).ToString());
        dw = 1920; dh = 1080;
        eq("小さく作り直した後", "False", InDesk(0, 0, 2880, 1800).ToString());
        eq("小さい写しの中", "True", InDesk(0, 0, 1920, 1080).ToString());
        ox = -1920; oy = 100;   // 主の画面の左上が 0,0 でない
        eq("ずれた写しの中", "True", InDesk(-1920, 100, 1920, 1080).ToString());
        eq("ずれた写しの上の外", "False", InDesk(-1920, 99, 1920, 1080).ToString());
        ox = kox; oy = koy; dw = kdw; dh = kdh;

        // PickOutput＝写す画面を替えるか。画面は主 A（0,0 1920x1080）・右 B・左に縦に回した R（DXGI では写せない）
        {
            var sMon = monOf; var sOpen = dupOpen; var sNow = nowMs;
            int sL = wantL, sT = wantT, sR = wantR, sB = wantB;
            long tt = 0;
            RECT A = new RECT { l = 0, t = 0, r = 1920, b = 1080 }, B = new RECT { l = 1920, t = 0, r = 3840, b = 1080 };
            RECT R = new RECT { l = -1080, t = 0, r = 0, b = 1920 };
            monOf = rc => rc.l >= 1920 ? B : rc.l >= 0 ? A : R;
            dupOpen = () => true;
            nowMs = () => tt;
            Action opened = () => { ox = wantL; oy = wantT; dw = wantR - wantL; dh = wantB - wantT; };   // DxOpen が写したい画面を作った形
            wantL = 0; wantT = 0; wantR = 1920; wantB = 1080; opened();
            deskUsers.Clear(); switchAt = -100000; switchOwner = -1; noL = int.MinValue; noUntil = -1;
            PickOutput(0, 0, 1920, 1080, 1);
            tt = 16; PickOutput(1920, 0, 1920, 1080, 2);
            eq("別の流れが主の画面を映している間は替えない", "0", wantL.ToString());
            tt = 1100; PickOutput(1920, 0, 1920, 1080, 2);
            eq("1 秒使われなければ替える", "1920", wantL.ToString());
            opened();
            tt = 1110; PickOutput(0, 0, 1920, 1080, 1);
            eq("替えた流れが取る＝すぐ替え直さない（毎枚交互にしない）", "1920", wantL.ToString());
            tt = 1200; PickOutput(1920, 0, 1920, 1080, 2); tt = 1300; PickOutput(0, 0, 1920, 1080, 1);
            eq("使われている間は替えない", "1920", wantL.ToString());
            tt = 2400; PickOutput(0, 0, 1920, 1080, 1);
            eq("右の流れが止まった＝戻す", "0", wantL.ToString());
            opened();
            tt = 2410; PickOutput(0, 0, 960, 540, 1); tt = 2426; PickOutput(1920, 0, 1920, 1080, 1);
            eq("1 台の電話の切り替えはすぐ", "1920", wantL.ToString());
            opened();
            tt = 2440; PickOutput(1800, 0, 400, 300, 1);
            eq("2 つに掛かる範囲は替えない（GDI）", "1920", wantL.ToString());
            tt = 2460; PickOutput(-1080, 0, 1080, 1920, 1);
            eq("回した画面へ一度は替えに行く", "-1080", wantL.ToString());
            NoOutput(tt + NO_TURNED_MS); opened();   // DxOpen の 2 回目＝回してあるので主の画面へ
            tt = 2460 + 30000; PickOutput(-1080, 0, 1080, 1920, 1);
            eq("回した画面へは替え直さない（10 秒で忘れない）", "0", wantL.ToString());
            R = new RECT { l = -1920, t = 0, r = 0, b = 1080 };   // 横に戻した＝場所と大きさが替わった
            PickOutput(-1920, 0, 1920, 1080, 1);
            eq("場所と大きさが替われば替えに行く", "-1920", wantL.ToString());
            NoOutput(tt + NO_FOUND_MS); opened();   // 2 巡目: 電源を切った＝見つからず主の画面へ
            tt += 5000; PickOutput(-1920, 0, 1920, 1080, 1);
            eq("見つからなかった画面は少しの間は替えない", "0", wantL.ToString());
            tt += NO_FOUND_MS; PickOutput(-1920, 0, 1920, 1080, 1);
            eq("同じ場所に戻った画面へは 10 秒後に替えに行く（GDI のままにしない）", "-1920", wantL.ToString());
            opened();
            dupOpen = () => false;   // 写しが無い間（作れない）は別の流れが 1 秒の内に替え直さない
            tt += 100; PickOutput(1920, 0, 1920, 1080, 2);
            eq("写しが無い間に流れが入れ替わって替え続けない", "-1920", wantL.ToString());
            monOf = sMon; dupOpen = sOpen; nowMs = sNow;
            wantL = sL; wantT = sT; wantR = sR; wantB = sB;
            deskUsers.Clear(); switchAt = -100000; switchOwner = -1; noL = int.MinValue; noUntil = -1;
            ox = kox; oy = koy; dw = kdw; dh = kdh;
        }
        Console.WriteLine((fails == 0 ? "dtest ok" : "dtest ng " + fails) + string.Format(" 1664x936 {0:F2} ms", ms) + more);
        return fails == 0 ? 0 : 1;
    }

    static int Bench(string[] a)
    {
        int l = int.Parse(a[1]), t = int.Parse(a[2]), w = int.Parse(a[3]), h = int.Parse(a[4]);
        int ow = int.Parse(a[5]), oh = int.Parse(a[6]), q = int.Parse(a[7]), n = int.Parse(a[8]);
        bool nv = a.Length > 9 && a[9] == "nv";   // 動画の撮り（GPU で NV12・固める欄は 0）
        var gs = new List<double>(); var es = new List<double>(); var ts = new List<double>();
        long bytes = 0; int how = 0;
        for (int i = 0; i < n + 3; i++)
        {
            var f = new Frame { w = nv ? ow & ~1 : ow, h = nv ? oh & ~1 : oh };
            var sw = Stopwatch.StartNew();
            long g, wt;
            how = Shot(l, t, w, h, f, nv, 0, -1, out wt, out g) & 0xFF;   // 上の段（描き替わった回数）は見ない
            var se = Stopwatch.StartNew();
            byte[] j = f.bgr != null ? Encode(f, q) : new byte[0];
            long e = Us(se);
            if (i >= 3) { gs.Add(g / 1000.0); es.Add(e / 1000.0); ts.Add(Us(sw) / 1000.0); bytes += j.Length; }
        }
        gs.Sort(); es.Sort(); ts.Sort();
        Console.WriteLine("{0}x{1} q{2} {3}{4} shot={5:F1} enc={6:F1} tot={7:F1} KB={8}", ow, oh, q, how == 1 ? "dxgi" : "gdi",
            nv ? (gpuOff ? " cpu" : " gpu") : "", gs[n / 2], es[n / 2], ts[n / 2], bytes / n / 1024);
        return 0;
    }

    // 試し: "gbench 画像.png OW OH N [RX RY RW RH]" → 画面の無い所（裏のセッション・SSH）でも GPU の道を確かめる。画像を GPU の写し（deskTex）に
    // 入れ、その中の範囲（既定は全部・ずらした範囲も）を GPU と CPU（Shrink → ToNV12）で N 回ずつ作って速さを測り、同じ NV12 に
    // なるかを比べる。終わりの値: 0＝同じ・2＝違う・1＝GPU の道を使えない端末（device が無い・feature level 11 未満）・
    // 3＝使えるはずなのに作れない／失敗した（試験はこれを飛ばさず失敗にする）
    static int GBench(string[] a)
    {
        var dec = BitmapDecoder.Create(new Uri(Path.GetFullPath(a[1])), BitmapCreateOptions.None, BitmapCacheOption.OnLoad);
        var src = new FormatConvertedBitmap(dec.Frames[0], PixelFormats.Bgra32, null, 0);
        int w = src.PixelWidth, h = src.PixelHeight, ow = int.Parse(a[2]) & ~1, oh = int.Parse(a[3]) & ~1, n = Math.Max(1, int.Parse(a[4]));
        int rx = 0, ry = 0, rw = w, rh = h;
        if (a.Length >= 9) { rx = int.Parse(a[5]); ry = int.Parse(a[6]); rw = int.Parse(a[7]); rh = int.Parse(a[8]); }
        if (ow <= 0 || oh <= 0 || rx < 0 || ry < 0 || rw <= 0 || rh <= 0 || rx + rw > w || ry + rh > h || ow > rw || oh > rh)
        {
            Console.WriteLine("gbench: bad size");
            return 3;
        }
        byte[] img = new byte[w * h * 4];
        src.CopyPixels(img, w * 4, 0);
        int lv;
        // 1＝D3D_DRIVER_TYPE_HARDWARE（adapter を渡さない時）・0x20＝BGRA_SUPPORT
        if (D3D11CreateDevice(IntPtr.Zero, 1, IntPtr.Zero, 0x20, IntPtr.Zero, 0, 7, out dev, out lv, out ctx) < 0) { Console.WriteLine("gbench: no device"); return 1; }
        devLevel = lv;
        if (lv < 0xb000) { Console.WriteLine("gbench: feature level 0x" + lv.ToString("x")); return 1; }
        GCHandle hi = GCHandle.Alloc(img, GCHandleType.Pinned);
        try
        {
            IntPtr d = Marshal.AllocHGlobal(44), sd = Marshal.AllocHGlobal(16);
            try
            {
                // D3D11_TEXTURE2D_DESC: 幅・高さ・Mip 1・Array 1・B8G8R8A8_UNORM（87）・Sample 1/0・DEFAULT・SHADER_RESOURCE・CPU なし・Misc なし
                int[] desc = { w, h, 1, 1, 87, 1, 0, 0, 0x8, 0, 0 };
                Marshal.Copy(desc, 0, d, 11);
                Marshal.WriteIntPtr(sd, 0, hi.AddrOfPinnedObject()); Marshal.WriteInt32(sd, 8, w * 4); Marshal.WriteInt32(sd, 12, 0);
                Chk(Fn<CreateTex>(dev, 5)(dev, d, sd, out deskTex), "desk");
                deskSrv = NewSrv(deskTex, 0);
            }
            finally { Marshal.FreeHGlobal(d); Marshal.FreeHGlobal(sd); }
            gpuWanted = true;
            if (!GpuReady()) { Console.WriteLine("gbench: gpu path failed"); return 3; }
            var gs = new List<double>(); var cs = new List<double>();
            Frame g = null; int bad, maxd;
            for (int i = 0; i < n + 2; i++)
            {
                g = new Frame { w = ow, h = oh };
                var sw = Stopwatch.StartNew();
                GpuShot(rx, ry, rw, rh, g);
                if (i >= 2) gs.Add(Us(sw) / 1000.0);
            }
            byte* p = (byte*)hi.AddrOfPinnedObject() + (long)ry * w * 4 + rx * 4;
            for (int i = 0; i < n + 2; i++)
            {
                var c = new Frame { w = ow, h = oh };
                var sw = Stopwatch.StartNew();
                Shrink(p, w * 4, rw, rh, c);
                byte[] r = new byte[ow * oh * 3 / 2];
                fixed (byte* rp = r) ToNV12(c.bgr, ow, oh, ow, rp);
                if (i >= 2) cs.Add(Us(sw) / 1000.0);
            }
            bad = GpuCheck(p, w * 4, rw, rh, g, out maxd);
            gs.Sort(); cs.Sort();
            Console.WriteLine("gbench {0}x{1}({2},{3} {4}x{5})->{6}x{7} [{8}] fl=0x{9:x} gpu med {10:F2} ms max {11:F2} / cpu(shrink+nv12) med {12:F2} ms / diff {13} pts (max {14})",
                w, h, rx, ry, rw, rh, ow, oh, gpuShape, lv, gs[gs.Count / 2], gs[gs.Count - 1], cs[cs.Count / 2], bad, maxd);
            return bad == 0 ? 0 : 2;
        }
        catch (Exception e) { Console.WriteLine("gbench: " + e.Message); return 3; }
        finally { hi.Free(); }
    }

    // ==== 音の撮り手 screencap.exe audio（映す方の exe とは別のプロセス）====
    // WASAPI のループバック（既定の描画の端点 eRender・eConsole・共有・イベントの形・溜め 100ms）で PC の混ぜた音を撮り、モノにして
    // 44100／48000 へ直し、PCM（s16le・PCM_MS＝10ms ごと）か AAC-LC（Media Foundation の AAC の作り手・生の枠・2 枠ずつ）でサーバーへ出す。
    // 無音（10ms の塊の一番大きい振れ < 1/4096）の間は出さない。やり取り:
    //   標準入力 "want <fmt>..."（p48 p44 a48-96 a48-128 a48-160 a48-192 a44-96 …・空＝撮るのを止めて音の出口を放す）・"quit"（閉じても終わる）
    //   標準出力 頭 40 バイト（"KAU1"・種類 int32・形 8 バイト（右を空白で）・pos int64・ms int64・印 int32・長さ int32・little endian）＋中身。
    //     種類 1＝音の中身（印: 下位 1 ビット＝鳴り始め・8〜15 ビット＝AAC の枠の数。AAC の中身＝枠の数×uint16 の長さ＋枠）・
    //     2＝鳴り終わり（pos＝送った最後のサンプルの次）・3＝状態（印: 1 撮っている・0 止めた・-1 音の出口が無い・-2 撮れない／作れない。
    //     形の欄に形が入った -2 は「その形だけ作れない」＝AAC の作り手が無い・落ちた。ほかの形は続く）・4＝知らせ（UTF-8 の字）
    //   標準エラー 人が読む知らせ（同じ知らせは 1 分に 1 回まで）
    // 番号（vtable）と GUID は wine の include（audioclient.idl・mmdeviceapi.idl・propsys.idl・devpkey.h・ksmedia.h・mfapi.h・
    // mftransform.idl・mfobjects.idl・wmcodecdsp.idl・winerror.h・mferror.h）で 1 つずつ照らした。
    static unsafe class Aud
    {
        // IMMDeviceEnumerator 4 GetDefaultAudioEndpoint／IMMDevice 3 Activate・4 OpenPropertyStore・5 GetId／IPropertyStore 5 GetValue
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int EnumDefF(IntPtr self, int flow, int role, out IntPtr dev);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int DevActF(IntPtr self, ref Guid iid, uint ctx, IntPtr prm, out IntPtr o);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int DevStoreF(IntPtr self, uint access, out IntPtr store);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int DevIdF(IntPtr self, out IntPtr id);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int PropGetF(IntPtr self, IntPtr key, IntPtr pv);
        // IAudioClient 3 Initialize・4 GetBufferSize・6 GetCurrentPadding・8 GetMixFormat・10 Start・11 Stop・13 SetEventHandle・14 GetService
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int AcInitF(IntPtr self, int mode, uint flags, long buf, long period, IntPtr fmt, IntPtr session);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int U32OutF(IntPtr self, out uint v);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int AcMixF(IntPtr self, out IntPtr fmt);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int AcEvF(IntPtr self, IntPtr ev);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int AcSvcF(IntPtr self, ref Guid iid, out IntPtr o);
        // IAudioCaptureClient 3 GetBuffer・4 ReleaseBuffer・5 GetNextPacketSize／IAudioRenderClient 3 GetBuffer・4 ReleaseBuffer
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int CapGetF(IntPtr self, out IntPtr data, out uint frames, out uint flags, out ulong devPos, out ulong qpc);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int FramesF(IntPtr self, uint frames);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int RenGetF(IntPtr self, uint frames, out IntPtr data);
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int RenRelF(IntPtr self, uint frames, uint flags);
        // IMFSample 35 GetSampleTime・37 GetSampleDuration（IMFAttributes の 3〜32 の後）
        [UnmanagedFunctionPointer(CallingConvention.StdCall)] delegate int GetTimeF(IntPtr self, out long t);

        [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr CreateEventW(IntPtr sa, bool manual, bool initial, string name);
        [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr h, uint ms);
        [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr h);
        [DllImport("kernel32.dll")] static extern void GetSystemTimePreciseAsFileTime(out long ft);
        [DllImport("kernel32.dll")] static extern bool QueryProcessCycleTime(IntPtr h, out ulong cycles);
        [DllImport("ole32.dll")] static extern int PropVariantClear(IntPtr pv);

        static Guid CLSID_MMDeviceEnumerator = new Guid("bcde0395-e52f-467c-8e3d-c4579291692e");
        static Guid IID_MMDeviceEnumerator = new Guid("a95664d2-9614-4f35-a746-de8db63617e6");
        static Guid IID_AudioClient = new Guid("1cb9ad4c-dbfa-4c32-b178-c2f568a703b2");
        static Guid IID_AudioCaptureClient = new Guid("c8adbd64-e71e-48a0-a4de-185c395cd317");
        static Guid IID_AudioRenderClient = new Guid("f294acfc-3146-4483-a7bf-addca7c260e2");
        static Guid PKEY_Device_FriendlyName = new Guid("a45c254e-df1c-4efd-8020-67d146a850e0");   // pid 14
        static Guid KSDATAFORMAT_SUBTYPE_PCM = new Guid("00000001-0000-0010-8000-00aa00389b71");
        static Guid KSDATAFORMAT_SUBTYPE_IEEE_FLOAT = new Guid("00000003-0000-0010-8000-00aa00389b71");
        static Guid MFMediaType_Audio = new Guid("73647561-0000-0010-8000-00aa00389b71");
        static Guid MFAudioFormat_PCM = new Guid("00000001-0000-0010-8000-00aa00389b71");
        static Guid MFAudioFormat_AAC = new Guid("00001610-0000-0010-8000-00aa00389b71");      // WAVE_FORMAT_MPEG_HEAAC
        static Guid MF_MT_AUDIO_NUM_CHANNELS = new Guid("37e48bf5-645e-4c5b-89de-ada9e29b696a");
        static Guid MF_MT_AUDIO_SAMPLES_PER_SECOND = new Guid("5faeeae7-0290-4c31-9e8a-c534f68d9dba");
        static Guid MF_MT_AUDIO_AVG_BYTES_PER_SECOND = new Guid("1aab75c8-cfef-451c-ab95-ac034b8e1731");
        static Guid MF_MT_AUDIO_BLOCK_ALIGNMENT = new Guid("322de230-9eeb-43bd-ab7a-ff412251541d");
        static Guid MF_MT_AUDIO_BITS_PER_SAMPLE = new Guid("f2deb57f-40fa-4764-aa33-ed4f2d1ff669");
        static Guid MF_MT_AAC_PAYLOAD_TYPE = new Guid("bfbabe79-7434-4d1c-94f0-72a3b9e17188");
        static Guid MF_MT_USER_DATA = new Guid("b6bc765f-4c3b-40a4-bd51-2535b66fe09d");
        static Guid CLSID_AACMFTEncoder = new Guid("93af0c51-2275-45d2-a35b-f2ba21caed00");

        const uint LOOPBACK = 0x00020000, EVENTCALLBACK = 0x00040000;            // AUDCLNT_STREAMFLAGS_*
        const uint F_DISC = 1, F_SILENT = 2, F_TSERR = 4;                         // AUDCLNT_BUFFERFLAGS_*
        const int E_NOTFOUND = unchecked((int)0x80070490);                        // HRESULT_FROM_WIN32(ERROR_NOT_FOUND＝1168)
        const int DEVICE_INVALIDATED = unchecked((int)0x88890004);                // AUDCLNT_E_DEVICE_INVALIDATED（FACILITY_AUDCLNT＝0x889）
        const int S_BUFFER_EMPTY = 0x08890001;                                    // AUDCLNT_S_BUFFER_EMPTY
        const float THRESH = 1f / 4096;   // 鳴っている（約 -72 dBFS）
        const int TAIL = 40;              // 最後に鳴った塊からこの数（10ms×40＝400ms）鳴らなければ鳴り終わり
        // PCM の 1 包み（＝スマホへの 1 行）の長さ（ms・10 か 20）。実機: 20 にするとスマホの CPU（鳴り続けている間の読むスレッド＋GC）が
        // スマホで 約 50→30%・X7 で 約 17→12%（1 コアの）に減るが、届く刻みが粗くなり溜めの目安が上がって遅れが 中央 80→115ms に
        // 増えた＝遅れを先にして 10（利用者の選び待ち）
        const int PCM_MS = 10;
        const double FILL_MAX = 1e7;      // 隙間を 0 で埋める上限（1 秒・100ns）＝鳴り終わりには足りる
        const int FRAME = 1024;           // AAC の 1 枠のサンプル

        static readonly string[] FMTS = { "p48", "p44", "a48-96", "a48-128", "a48-160", "a48-192", "a44-96", "a44-128", "a44-160", "a44-192" };
        static bool FmtOk(string f) { return Array.IndexOf(FMTS, f) >= 0; }

        public static bool Mine(string a)
        {
            return a == "audio" || a == "atest" || a == "arec" || a == "abeep" || a == "aacdump" || a == "aacenc";
        }

        public static int Run(string[] a)
        {
            if (a[0] == "audio" && a.Length == 1) return Serve();
            if (a[0] == "atest" && a.Length == 1) return RunMta(ATest);
            if (a[0] == "arec" && (a.Length == 3 || (a.Length == 4 && a[3] == "poll")))
            {
                forcePoll = a.Length == 4;   // 試し: イベントの形を使わず 5ms ごとに見る形で撮る
                return RunMta(() => Record(double.Parse(a[1]), a[2], "p48"));
            }
            if (a[0] == "aacdump" && a.Length == 3) return RunMta(() => Record(double.Parse(a[1]), a[2], "a48-128"));
            if (a[0] == "abeep" && (a.Length == 3 || a.Length == 4))
                return RunMta(() => Beep(int.Parse(a[1]), int.Parse(a[2]), a.Length == 4 ? float.Parse(a[3], System.Globalization.CultureInfo.InvariantCulture) : 0.1f));
            if (a[0] == "aacenc" && a.Length == 4) return RunMta(() => AacEncFile(a[1], a[2], uint.Parse(a[3])));
            Console.WriteLine("使い方: audio | atest | arec 秒 out.wav [poll] | abeep 回数 間ms [振れ 0.1] | aacdump 秒 out.aac | aacenc in.wav out.aac kbps");
            return 2;
        }

        // 試しは COM を MTA のスレッドで（主のスレッドは STAThread）
        static int RunMta(Func<int> f)
        {
            int r = 3;
            var th = new System.Threading.Thread(() =>
            {
                try { CoInitializeEx(IntPtr.Zero, 0); } catch { }
                try { r = f(); } catch (Exception e) { Console.WriteLine("NG 落ちた: " + e); r = 3; }
            });
            th.SetApartmentState(System.Threading.ApartmentState.MTA);
            th.Start();
            th.Join();
            return r;
        }

        // ---- 時刻: GetBuffer の QPC 位置（100ns）→ Unix ms。起こした時（と 60 秒ごと・鳴っていない時）に QPC と今の時刻の組を取る ----
        static double qpc0, unix0;
        static long syncAt;

        static double Now100()
        {
            long ts = Stopwatch.GetTimestamp(), f = Stopwatch.Frequency;
            return (double)(ts / f) * 1e7 + (double)(ts % f) * 1e7 / f;
        }

        static void Sync()
        {
            double a = Now100();
            long ft;
            try { GetSystemTimePreciseAsFileTime(out ft); } catch (EntryPointNotFoundException) { ft = DateTime.UtcNow.ToFileTimeUtc(); }
            double b = Now100();
            qpc0 = (a + b) / 2;
            unix0 = (ft - 116444736000000000L) / 10000.0;
            syncAt = clock.ElapsedMilliseconds;
        }

        static long ToMs(double t100) { return (long)Math.Round(unix0 + (t100 - qpc0) / 10000.0); }

        static string lastNote; static long lastNoteAt;
        static void ANote(string s)
        {
            long now = clock.ElapsedMilliseconds;
            if (s == lastNote && now - lastNoteAt < 60000) return;
            lastNote = s; lastNoteAt = now;
            Note(s);
        }

        // ---- 混ぜた形（GetMixFormat の WAVEFORMATEX／EXTENSIBLE）----
        class Mix { public int rate, ch, bits, block; public bool fl; public string desc; }
        class NoDev : Exception { public NoDev(string m) : base(m) { } }

        static byte[] ReadFmt(IntPtr wf)
        {
            int cb = (ushort)Marshal.ReadInt16(wf, 16);
            byte[] b = new byte[18 + Math.Min(cb, 64)];
            Marshal.Copy(wf, b, 0, b.Length);
            return b;
        }

        static Mix ParseFmt(byte[] w)
        {
            if (w.Length < 16) throw new Exception("形が短い");
            int tag = BitConverter.ToUInt16(w, 0), ch = BitConverter.ToUInt16(w, 2), rate = BitConverter.ToInt32(w, 4);
            int block = BitConverter.ToUInt16(w, 12), bits = BitConverter.ToUInt16(w, 14), cb = w.Length >= 18 ? BitConverter.ToUInt16(w, 16) : 0;
            bool fl;
            if (tag == 0xFFFE)
            {
                if (cb < 22 || w.Length < 40) throw new Exception("EXTENSIBLE が短い");
                byte[] g = new byte[16];
                Array.Copy(w, 24, g, 0, 16);
                Guid sub = new Guid(g);
                if (sub == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT) fl = true;
                else if (sub == KSDATAFORMAT_SUBTYPE_PCM) fl = false;
                else throw new Exception("知らない形 " + sub);
            }
            else if (tag == 3) fl = true;
            else if (tag == 1) fl = false;
            else throw new Exception("知らない形 tag 0x" + tag.ToString("x"));
            if (ch < 1 || ch > 8) throw new Exception(ch + " ch");
            if (fl ? bits != 32 : (bits != 16 && bits != 24 && bits != 32)) throw new Exception((fl ? "float" : "int") + bits);
            if (block != ch * bits / 8) throw new Exception("block " + block);
            if (rate < 8000 || rate > 384000) throw new Exception(rate + " Hz");
            return new Mix { rate = rate, ch = ch, bits = bits, block = block, fl = fl,
                             desc = rate + "Hz " + ch + "ch " + (fl ? "float32" : "int" + bits) + (tag == 0xFFFE ? " EXT" : "") };
        }

        // 混ぜた形 → モノ float（1ch はそのまま・2ch 以上は (L+R)/2）
        static void ToMono(byte* p, int frames, Mix m, float[] d)
        {
            int st = m.block;
            bool two = m.ch >= 2;
            if (m.fl)
                for (int i = 0; i < frames; i++) { float* f = (float*)(p + (long)i * st); d[i] = two ? (f[0] + f[1]) * 0.5f : f[0]; }
            else if (m.bits == 16)
                for (int i = 0; i < frames; i++) { short* s = (short*)(p + (long)i * st); d[i] = (two ? (s[0] + s[1]) * 0.5f : s[0]) / 32768f; }
            else if (m.bits == 24)
                for (int i = 0; i < frames; i++)
                {
                    byte* b = p + (long)i * st;
                    int l = b[0] | (b[1] << 8) | ((sbyte)b[2] << 16);
                    int r = two ? (b[3] | (b[4] << 8) | ((sbyte)b[5] << 16)) : l;
                    d[i] = (two ? (l + (float)r) * 0.5f : l) / 8388608f;
                }
            else
                for (int i = 0; i < frames; i++) { int* s = (int*)(p + (long)i * st); d[i] = (float)((two ? ((double)s[0] + s[1]) * 0.5 : s[0]) / 2147483648.0); }
        }

        // ---- 率を合わせる（同じなら素通し・違えば 3 次（Catmull-Rom）の補間・2 倍以上下げる時は先に整数倍の平均）----
        // 位置は整数の分数（den＝出す率×平均の数）で持つ＝長く回してもずれない。遅れは 2 サンプル（平均の後の率で）
        class Rs
        {
            public readonly int inRate, outRate;
            readonly int dec; readonly long den;
            float[] buf = new float[512]; int bufN; long acc; float dsum; int dn;

            public Rs(int i, int o) { inRate = i; outRate = o; dec = i >= 2 * o ? i / o : 1; den = (long)o * dec; Reset(); }

            public void Reset() { buf[0] = 0; bufN = 1; acc = den; dsum = 0; dn = 0; }

            public int Run(float[] x, int n, ref float[] y)
            {
                long cap = (long)n * outRate / inRate + 8;
                if (y == null || y.Length < cap) y = new float[cap];
                if (inRate == outRate) { Array.Copy(x, y, n); return n; }
                if (buf.Length < bufN + n / dec + 4) Array.Resize(ref buf, (bufN + n / dec + 4) * 2);
                for (int i = 0; i < n; i++)
                {
                    if (dec == 1) buf[bufN++] = x[i];
                    else { dsum += x[i]; if (++dn == dec) { buf[bufN++] = dsum / dec; dsum = 0; dn = 0; } }
                }
                int m = 0;
                while (true)
                {
                    long i = acc / den;
                    if (i + 2 >= bufN) break;
                    float f = (float)(acc - i * den) / den;
                    float p0 = buf[i - 1], p1 = buf[i], p2 = buf[i + 1], p3 = buf[i + 2];
                    y[m++] = p1 + 0.5f * f * (p2 - p0 + f * (2f * p0 - 5f * p1 + 4f * p2 - p3 + f * (3f * (p1 - p2) + p3 - p0)));
                    acc += inRate;   // 1 つ出すごとに 平均の後のサンプルで inRate/den 進む
                }
                long keep = acc / den - 1;   // 次に要る一番前（p0）
                if (keep > 0)
                {
                    Array.Copy(buf, keep, buf, 0, bufN - keep);
                    bufN -= (int)keep;
                    acc -= keep * den;
                }
                return m;
            }
        }

        // ---- AAC の作り手（Microsoft の AAC の MFT・同期・ソフト）----
        class AEnc
        {
            public IntPtr mft; public int rate; public uint kbps; public bool provides; public uint outSize, streamFlags; public long fed;
            public int multi, empties; public long outs, minDur = long.MaxValue, maxDur; public byte[] asc; public string how = "";

            public void Dispose()
            {
                if (mft != IntPtr.Zero)
                {
                    try { Fn<ProcMsgF>(mft, 23)(mft, 0x10000002, IntPtr.Zero); Fn<ProcMsgF>(mft, 23)(mft, 0x10000001, IntPtr.Zero); } catch { }
                }
                Release(ref mft);
            }

            // n サンプル（16bit モノ）を入れ、出た枠を outp へ。入れ物ごとに時刻と長さを付ける（長さ 0 は作り手の中で 0 除算＝MS の頁の注意）
            public void Feed(short[] s, int n, List<byte[]> outp)
            {
                IntPtr buf = IntPtr.Zero, smp = IntPtr.Zero;
                try
                {
                    uint len = (uint)(n * 2);
                    Chk(MFCreateMemoryBuffer(len, out buf), "aac in buffer");
                    IntPtr p; uint max, cur;
                    Chk(Fn<LockF>(buf, 3)(buf, out p, out max, out cur), "aac in lock");
                    try { Marshal.Copy(s, 0, p, n); }
                    finally { Fn<NoArg>(buf, 4)(buf); }
                    Chk(Fn<SetLenF>(buf, 6)(buf, len), "aac in len");
                    Chk(MFCreateSample(out smp), "aac in sample");
                    Chk(Fn<AddBufF>(smp, 42)(smp, buf), "aac add buffer");
                    Fn<SetTimeF>(smp, 36)(smp, fed * 10000000L / rate);
                    Fn<SetTimeF>(smp, 38)(smp, Math.Max(1L, (long)n * 10000000L / rate));
                    int hr = Fn<ProcInF>(mft, 24)(mft, 0, smp, 0);
                    if (hr == MF_E_NOTACCEPTING) { PullAll(outp); hr = Fn<ProcInF>(mft, 24)(mft, 0, smp, 0); }
                    Chk(hr, "aac input");
                    fed += n;
                    PullAll(outp);
                }
                finally { Release(ref smp); Release(ref buf); }
            }

            // 終わり（aacenc だけ）: 中に残った分を出させる
            public void Drain(List<byte[]> outp)
            {
                Chk(Fn<ProcMsgF>(mft, 23)(mft, 1, IntPtr.Zero), "aac drain");   // MFT_MESSAGE_COMMAND_DRAIN
                PullAll(outp);
            }

            void PullAll(List<byte[]> outp)
            {
                for (int i = 0; i < 64; i++)
                {
                    byte[] f = Pull();
                    if (f == null) break;
                    if (f.Length > 0) outp.Add(f);
                }
            }

            // 1 回の出す（PullOne と同じ形）: 出た入れ物の中身（1 枠のはず）。出なければ null・型の替わりは空
            byte[] Pull()
            {
                IntPtr bufs = Marshal.AllocHGlobal(32), mine = IntPtr.Zero, mb = IntPtr.Zero;
                try
                {
                    for (int i = 0; i < 32; i += 8) Marshal.WriteInt64(bufs, i, 0);
                    if (!provides)
                    {
                        Chk(MFCreateSample(out mine), "aac out sample");
                        Chk(MFCreateMemoryBuffer(outSize, out mb), "aac out buffer");
                        Chk(Fn<AddBufF>(mine, 42)(mine, mb), "aac add out");
                        Release(ref mb);
                        Marshal.WriteIntPtr(bufs, 8, mine);
                    }
                    uint status;
                    int hr = Fn<ProcOutF>(mft, 25)(mft, 0, 1, bufs, out status);
                    IntPtr evs = Marshal.ReadIntPtr(bufs, 24);
                    if (evs != IntPtr.Zero) Release(ref evs);
                    IntPtr got = Marshal.ReadIntPtr(bufs, 8);
                    if (hr == MF_E_NEED_MORE_INPUT) { if (got != IntPtr.Zero && got != mine) Release(ref got); return null; }
                    if (hr == MF_E_STREAM_CHANGE)
                    {
                        if (got != IntPtr.Zero && got != mine) Release(ref got);
                        IntPtr t;
                        Chk(Fn<AvailTypeF>(mft, 14)(mft, 0, 0, out t), "aac new type");
                        try { Chk(Fn<SetTypeF>(mft, 16)(mft, 0, t, 0), "aac set new type"); } finally { Release(ref t); }
                        Note("音: AAC の作り手が出す型を替えた");
                        return new byte[0];
                    }
                    Chk(hr, "aac output");
                    if (got == IntPtr.Zero) return null;
                    try
                    {
                        long dur;
                        if (Fn<GetTimeF>(got, 37)(got, out dur) >= 0)
                        {
                            if (dur < minDur) minDur = dur;
                            if (dur > maxDur) maxDur = dur;
                            if (dur > FRAME * 15000000L / rate) multi++;   // 1.5 枠より長い＝1 つの入れ物に 2 枠以上
                        }
                        outs++;
                        IntPtr cb;
                        Chk(Fn<GetOne>(got, 41)(got, out cb), "aac contiguous");
                        try
                        {
                            IntPtr p; uint max, cur;
                            Chk(Fn<LockF>(cb, 3)(cb, out p, out max, out cur), "aac out lock");
                            try
                            {
                                byte[] b = new byte[cur];
                                Marshal.Copy(p, b, 0, (int)cur);
                                if (cur == 0) empties++;
                                return b;
                            }
                            finally { Fn<NoArg>(cb, 4)(cb); }
                        }
                        finally { Release(ref cb); }
                    }
                    finally { if (got != mine) Release(ref got); }
                }
                finally { Release(ref mb); Release(ref mine); Marshal.FreeHGlobal(bufs); }
            }
        }

        static IntPtr AType(Guid sub, int rate, uint avg, bool aac)
        {
            IntPtr t;
            Chk(MFCreateMediaType(out t), "type");
            Guid k = MF_MT_MAJOR_TYPE, v = MFMediaType_Audio;
            Fn<SetGuidF>(t, 24)(t, ref k, ref v);
            k = MF_MT_SUBTYPE; v = sub;
            Fn<SetGuidF>(t, 24)(t, ref k, ref v);
            k = MF_MT_AUDIO_BITS_PER_SAMPLE; Fn<SetU32F>(t, 21)(t, ref k, 16);
            k = MF_MT_AUDIO_SAMPLES_PER_SECOND; Fn<SetU32F>(t, 21)(t, ref k, (uint)rate);
            k = MF_MT_AUDIO_NUM_CHANNELS; Fn<SetU32F>(t, 21)(t, ref k, 1);
            k = MF_MT_AUDIO_AVG_BYTES_PER_SECOND; Fn<SetU32F>(t, 21)(t, ref k, avg);
            if (aac) { k = MF_MT_AAC_PAYLOAD_TYPE; Fn<SetU32F>(t, 21)(t, ref k, 0); }   // 0＝生の枠（ADTS の頭なし）
            else { k = MF_MT_AUDIO_BLOCK_ALIGNMENT; Fn<SetU32F>(t, 21)(t, ref k, 2); }
            return t;
        }

        // 入力 PCM 16bit モノ・出力 AAC（kbps×125 バイト/秒・生の枠）。出力→入力の順で断られたら、作り直して入力→出力でも試す
        static AEnc OpenAac(int rate, uint kbps)
        {
            lock (mfLock) { if (!mfUp) { Chk(MFStartup(0x20070, 0), "MFStartup"); mfUp = true; } }
            string why = "";
            for (int order = 0; order < 2; order++)
            {
                var e = new AEnc { rate = rate, kbps = kbps };
                try
                {
                    Guid c = CLSID_AACMFTEncoder, g = IID_Transform;
                    Chk(CoCreateInstance(ref c, IntPtr.Zero, 1, ref g, out e.mft), "AAC の作り手を作れない");
                    IntPtr ot = IntPtr.Zero, it = IntPtr.Zero;
                    try
                    {
                        ot = AType(MFAudioFormat_AAC, rate, kbps * 125, true);
                        it = AType(MFAudioFormat_PCM, rate, (uint)rate * 2, false);
                        if (order == 0)
                        {
                            Chk(Fn<SetTypeF>(e.mft, 16)(e.mft, 0, ot, 0), "出力の型");
                            Chk(Fn<SetTypeF>(e.mft, 15)(e.mft, 0, it, 0), "入力の型");
                        }
                        else
                        {
                            Chk(Fn<SetTypeF>(e.mft, 15)(e.mft, 0, it, 0), "入力の型");
                            Chk(Fn<SetTypeF>(e.mft, 16)(e.mft, 0, ot, 0), "出力の型");
                        }
                    }
                    finally { Release(ref ot); Release(ref it); }
                    IntPtr info = Marshal.AllocHGlobal(16);
                    try
                    {
                        Chk(Fn<StreamInfoF>(e.mft, 7)(e.mft, 0, info), "aac stream info");
                        e.streamFlags = (uint)Marshal.ReadInt32(info, 0);
                        e.provides = (e.streamFlags & 0x300) != 0;   // PROVIDES_SAMPLES｜CAN_PROVIDE_SAMPLES
                        e.outSize = (uint)Math.Max(Marshal.ReadInt32(info, 4), 4096);
                    }
                    finally { Marshal.FreeHGlobal(info); }
                    // MF_MT_USER_DATA＝HEAACWAVEINFO の WAVEFORMATEX の後ろ 12 バイト＋AudioSpecificConfig（MS の頁）
                    IntPtr ct;
                    if (Fn<CurTypeF>(e.mft, 18)(e.mft, 0, out ct) >= 0)
                    {
                        try
                        {
                            Guid k = MF_MT_USER_DATA; uint n, got;
                            if (Fn<GetBlobSizeF>(ct, 14)(ct, ref k, out n) >= 0 && n > 12 && n < 64)
                            {
                                byte[] b = new byte[n];
                                if (Fn<GetBlobF>(ct, 15)(ct, ref k, b, n, out got) >= 0) { e.asc = new byte[n - 12]; Array.Copy(b, 12, e.asc, 0, n - 12); }
                            }
                        }
                        finally { Release(ref ct); }
                    }
                    Chk(Fn<ProcMsgF>(e.mft, 23)(e.mft, 0x10000000, IntPtr.Zero), "aac begin");   // NOTIFY_BEGIN_STREAMING
                    Fn<ProcMsgF>(e.mft, 23)(e.mft, 0x10000003, IntPtr.Zero);                      // NOTIFY_START_OF_STREAM
                    e.how = "Microsoft AAC（" + (order == 0 ? "出力→入力" : "入力→出力") + "・" + rate + "Hz・" + kbps + " kbps・印 0x"
                            + e.streamFlags.ToString("x") + "・入れ物 " + e.outSize + "・ASC " + Hex(e.asc) + "）";
                    return e;
                }
                catch (Exception x)
                {
                    why += (why.Length > 0 ? "・" : "") + (order == 0 ? "出力→入力: " : "入力→出力: ") + x.Message;
                    e.Dispose();
                }
            }
            throw new Exception(why);
        }

        static string Hex(byte[] b)
        {
            if (b == null) return "-";
            var s = new System.Text.StringBuilder();
            foreach (byte x in b) s.Append(x.ToString("x2"));
            return s.ToString();
        }

        // ---- 形ごとの流れ ----
        delegate void SinkF(int kind, string fmt, long pos, long ms, int flags, byte[] body);

        class Strm
        {
            public string fmt; public int rate; public bool aac; public uint kbps; public double reqT;
            Rs rs; float[] tmp = new float[1024];
            public bool inSound, first; public long pos, endPos, onPos, onMs;
            readonly short[] pcm = new short[960]; int pcmN, pcmPkt;
            public AEnc enc; readonly short[] blk = new short[FRAME]; int blkN; readonly List<byte[]> frames = new List<byte[]>();

            public static Strm Make(string f, double at)
            {
                var s = new Strm { fmt = f, reqT = at, aac = f[0] == 'a', rate = f.Substring(1, 2) == "44" ? 44100 : 48000 };
                s.pcmPkt = s.rate * PCM_MS / 1000;
                if (s.aac) { s.kbps = uint.Parse(f.Substring(4)); s.enc = OpenAac(s.rate, s.kbps); }
                return s;
            }

            public void Dispose() { if (enc != null) { enc.Dispose(); enc = null; } }

            static short S16(float v)
            {
                float x = v * 32768f;
                if (x >= 32767f) return 32767;
                if (x <= -32768f) return -32768;
                return (short)Math.Round(x);
            }

            long MsAt(long at) { return onMs + (at - onPos) * 1000 / rate; }

            // 混ぜた形の率の塊 c（n サンプル・t＝最初のサンプルを撮った時刻）を入れる。鳴りの最初＝pos と ms を決める
            public void Feed(Pipe p, float[] c, int n, double t, int inRate)
            {
                if (!inSound)
                {
                    inSound = true; first = true;
                    if (rs == null || rs.inRate != inRate) rs = new Rs(inRate, rate); else rs.Reset();
                    long el = (long)Math.Floor((t - reqT) * rate / 1e7);   // 頼まれてから過ぎた時間×率（前の鳴りの終わりより小さくしない）
                    pos = Math.Max(Math.Max(0L, el), endPos);
                    onPos = pos; onMs = ToMs(t); pcmN = 0;
                }
                int m = rs.Run(c, n, ref tmp);
                for (int i = 0; i < m; i++)
                {
                    short v = S16(tmp[i]);
                    if (aac)
                    {
                        blk[blkN++] = v;
                        if (blkN == FRAME) { blkN = 0; enc.Feed(blk, FRAME, frames); while (frames.Count >= 2) EmitAac(p, 2); }
                    }
                    else
                    {
                        pcm[pcmN++] = v;
                        if (pcmN == pcmPkt) { EmitPcm(p, pcmN); pcmN = 0; }
                    }
                }
            }

            void EmitPcm(Pipe p, int n)
            {
                byte[] b = new byte[n * 2];
                Buffer.BlockCopy(pcm, 0, b, 0, n * 2);
                p.Out(1, fmt, pos, MsAt(pos), first ? 1 : 0, b);
                first = false; pos += n;
            }

            void EmitAac(Pipe p, int k)
            {
                int len = k * 2;
                for (int i = 0; i < k; i++) len += frames[i].Length;
                byte[] b = new byte[len];
                int o = k * 2;
                for (int i = 0; i < k; i++)
                {
                    b[i * 2] = (byte)frames[i].Length; b[i * 2 + 1] = (byte)(frames[i].Length >> 8);
                    Buffer.BlockCopy(frames[i], 0, b, o, frames[i].Length);
                    o += frames[i].Length;
                }
                frames.RemoveRange(0, k);
                p.Out(1, fmt, pos, MsAt(pos), (first ? 1 : 0) | (k << 8), b);
                first = false; pos += (long)FRAME * k;
            }

            // 鳴り終わり: 残りを出して（AAC は端の塊を 0 で埋めて入れ、出た枠を 1 つでも出す）種類 2
            public void End(Pipe p)
            {
                if (!inSound) return;
                if (aac)
                {
                    if (blkN > 0) { Array.Clear(blk, blkN, FRAME - blkN); blkN = 0; enc.Feed(blk, FRAME, frames); }
                    while (frames.Count > 0) EmitAac(p, Math.Min(2, frames.Count));
                }
                else if (pcmN > 0) { EmitPcm(p, pcmN); pcmN = 0; }
                p.Out(2, fmt, pos, 0, 0, null);
                inSound = false; endPos = pos;
            }
        }

        // ---- 撮った音の流れ（混ぜた形の率の 10ms の塊で無音を見分け、鳴っている間だけ形ごとの流れへ）----
        class Pipe
        {
            public SinkF sink;
            public readonly List<Strm> ss = new List<Strm>();
            public int rate, wanted;
            int chunk; float[] acc = new float[1], zeros = new float[1]; int accN; double accT, cursor = double.NaN;
            public bool sounding; int quiet; int state = int.MinValue;
            public long chunks, onsets, ends, filled;
            public readonly Dictionary<string, long> sent = new Dictionary<string, long>();

            public int LastState { get { return state; } }

            public void Out(int kind, string fmt, long pos, long ms, int flags, byte[] body)
            {
                if (kind == 1) { long n; sent.TryGetValue(fmt, out n); sent[fmt] = n + 1; }
                sink(kind, fmt, pos, ms, flags, body);
            }

            public void State(int v) { if (v == state) return; state = v; Out(3, "", 0, 0, v, null); }

            public void SetRate(int r)
            {
                Close();
                rate = r; chunk = Math.Max(1, r / 100);
                acc = new float[chunk]; zeros = new float[chunk];
            }

            // 撮るのを止めた・端点を開き直す: 鳴っていれば鳴り終わりにする
            public void Close() { if (sounding) EndSound(); accN = 0; cursor = double.NaN; }

            // 撮った n サンプル（t＝最初のサンプルを撮った時刻・100ns・NaN＝分からない）
            public void Push(float[] x, int n, double t)
            {
                if (double.IsNaN(t)) t = double.IsNaN(cursor) ? Now100() : cursor;
                if (!double.IsNaN(cursor) && t - cursor > 100000)   // 10ms より大きい隙間（エンジンが止まっていた）
                {
                    PadPartial();
                    if (sounding) Fill(Math.Min(t - cursor, FILL_MAX));
                }
                Append(x, n, t);
            }

            // 出来事が来ない（エンジンが止まった）: 半端な塊を 0 で埋めて見分け、鳴っている間は今までの時間分の 0 の塊を足す
            public void Idle(double now)
            {
                PadPartial();
                if (sounding && !double.IsNaN(cursor) && now > cursor) Fill(Math.Min(now - cursor, FILL_MAX));
            }

            void Append(float[] x, int n, double t)
            {
                double dt = 1e7 / rate;
                for (int i = 0; i < n; )
                {
                    if (accN == 0) accT = t + i * dt;
                    int m = Math.Min(n - i, chunk - accN);
                    Array.Copy(x, i, acc, accN, m);
                    accN += m; i += m;
                    if (accN == chunk) { accN = 0; Chunk(acc, accT); }
                }
                cursor = t + n * dt;
            }

            void PadPartial()
            {
                if (accN == 0) return;
                Array.Clear(acc, accN, chunk - accN);
                accN = 0;
                Chunk(acc, accT);
                cursor = accT + chunk * 1e7 / rate;
            }

            void Fill(double dur)
            {
                int n = (int)(dur * rate / 1e7);
                while (n > 0 && sounding)
                {
                    int m = Math.Min(chunk, n);
                    filled += m;
                    Append(zeros, m, cursor);
                    n -= m;
                }
            }

            void Chunk(float[] c, double t)
            {
                float pk = 0;
                for (int i = 0; i < chunk; i++) { float a = c[i] < 0 ? -c[i] : c[i]; if (a > pk) pk = a; }
                bool loud = pk >= THRESH;
                chunks++;
                if (!sounding) { if (!loud) return; sounding = true; quiet = 0; onsets++; }
                else if (loud) quiet = 0;
                else quiet++;
                for (int i = ss.Count - 1; i >= 0; i--)
                {
                    Strm s = ss[i];
                    try { s.Feed(this, c, chunk, t, rate); }
                    catch (Exception e) { Fail(s, e); }
                }
                if (quiet >= TAIL) EndSound();
            }

            public void EndSound()
            {
                for (int i = ss.Count - 1; i >= 0; i--)
                {
                    Strm s = ss[i];
                    try { s.End(this); }
                    catch (Exception e) { Fail(s, e); }
                }
                sounding = false; quiet = 0; ends++;
            }

            // その形だけ止める（AAC の作り手が落ちた）: 知らせ（種類 4）と、形の欄にその形を入れた状態 -2
            public void Fail(Strm s, Exception e)
            {
                ANote("音: " + s.fmt + " を作れない（" + e.Message + "）＝この形は止める");
                ss.Remove(s);
                s.Dispose();
                Out(4, "", 0, 0, 0, System.Text.Encoding.UTF8.GetBytes("fail " + s.fmt + " " + e.Message));
                Out(3, s.fmt, 0, 0, -2, null);
            }
        }

        // ---- サーバーから頼まれた形（主のスレッドが書き、撮るスレッドが読む）----
        static readonly object wantLock = new object();
        static string[] wantNext = new string[0];
        static double wantAt;
        static bool wantDirty;
        static volatile bool quit;
        static readonly System.Threading.AutoResetEvent wake = new System.Threading.AutoResetEvent(false);

        static void SetWant(string[] w)
        {
            lock (wantLock) { wantNext = w; wantAt = Now100(); wantDirty = true; }
            wake.Set();
        }

        // 前と同じ形の流れはそのまま（AAC の作り手を作り直さない）・無くなった形は止める（鳴り終わりは出さない）
        static void ApplyWant(Pipe p)
        {
            string[] w; double at;
            lock (wantLock) { if (!wantDirty) return; wantDirty = false; w = wantNext; at = wantAt; }
            p.wanted = w.Length;
            for (int i = p.ss.Count - 1; i >= 0; i--)
                if (Array.IndexOf(w, p.ss[i].fmt) < 0) { ANote("音: " + p.ss[i].fmt + " を止めた"); p.ss[i].Dispose(); p.ss.RemoveAt(i); }
            foreach (string f in w)
            {
                if (p.ss.Exists(x => x.fmt == f)) continue;
                try
                {
                    Strm s = Strm.Make(f, at);
                    p.ss.Add(s);
                    ANote("音: " + f + " を始めた" + (s.enc != null ? "（" + s.enc.how + "）" : ""));
                }
                catch (Exception e)
                {
                    ANote("音: " + f + " を作れない（" + e.Message + "）");
                    p.Out(4, "", 0, 0, 0, System.Text.Encoding.UTF8.GetBytes("fail " + f + " " + e.Message));
                    p.Out(3, f, 0, 0, -2, null);
                }
            }
        }

        // ---- WASAPI のループバック ----
        class Cap
        {
            public IntPtr dev, client, cc, ev; public string id = "", name = "?"; public Mix mix; public bool poll;
            public CapGetF get; public FramesF rel; public U32OutF next;
            public float[] mono = new float[4800];
            public long lastData;

            public void Close()
            {
                if (client != IntPtr.Zero) { try { Fn<NoArg>(client, 11)(client); } catch { } }   // Stop
                Release(ref cc); Release(ref client); Release(ref dev);
                if (ev != IntPtr.Zero) { CloseHandle(ev); ev = IntPtr.Zero; }
            }
        }

        static long stPackets, stSilent, stDisc, stLagN;
        static double stLagSum, stLagMax;   // 包みの QPC 位置から読めた時までの ms（測り）
        static string stMix = "?", stMode = "?";

        static string DevId(IntPtr dev)
        {
            IntPtr p;
            if (Fn<DevIdF>(dev, 5)(dev, out p) < 0 || p == IntPtr.Zero) return "?";
            try { return Marshal.PtrToStringUni(p); } finally { Marshal.FreeCoTaskMem(p); }
        }

        static string DevName(IntPtr dev)
        {
            IntPtr store = IntPtr.Zero, key = Marshal.AllocHGlobal(20), pv = Marshal.AllocHGlobal(32);
            try
            {
                for (int i = 0; i < 32; i += 8) Marshal.WriteInt64(pv, i, 0);
                Marshal.Copy(PKEY_Device_FriendlyName.ToByteArray(), 0, key, 16);
                Marshal.WriteInt32(key, 16, 14);
                if (Fn<DevStoreF>(dev, 4)(dev, 0, out store) < 0 || store == IntPtr.Zero) return "?";   // STGM_READ
                if (Fn<PropGetF>(store, 5)(store, key, pv) < 0) return "?";
                try { return Marshal.ReadInt16(pv, 0) == 31 ? Marshal.PtrToStringUni(Marshal.ReadIntPtr(pv, 8)) : "?"; }   // VT_LPWSTR
                finally { PropVariantClear(pv); }
            }
            catch { return "?"; }
            finally { Release(ref store); Marshal.FreeHGlobal(key); Marshal.FreeHGlobal(pv); }
        }

        // 今の既定の描画の端点の ID（無ければ null）
        static string DefaultId(IntPtr en)
        {
            IntPtr d;
            if (Fn<EnumDefF>(en, 4)(en, 0, 0, out d) < 0 || d == IntPtr.Zero) return null;
            try { return DevId(d); } finally { Release(ref d); }
        }

        static IntPtr NewEnum()
        {
            IntPtr en;
            Guid c = CLSID_MMDeviceEnumerator, g = IID_MMDeviceEnumerator;
            Chk(CoCreateInstance(ref c, IntPtr.Zero, 0x17, ref g, out en), "MMDeviceEnumerator");
            return en;
        }

        static bool forcePoll;   // 試し（arec … poll）: 5ms ごとに見る形だけ

        // 既定の描画の端点をループバックで開く（イベントの形で作れなければ 5ms ごとに見る形）
        static Cap OpenCap(IntPtr en)
        {
            var c = new Cap();
            try
            {
                int hr = Fn<EnumDefF>(en, 4)(en, 0, 0, out c.dev);   // eRender・eConsole
                if (hr == E_NOTFOUND || (hr >= 0 && c.dev == IntPtr.Zero)) throw new NoDev("既定の描画の端点が無い 0x" + hr.ToString("x8"));
                Chk(hr, "既定の端点");
                c.id = DevId(c.dev); c.name = DevName(c.dev);
                for (int pass = forcePoll ? 1 : 0; pass < 2; pass++)
                {
                    bool evMode = pass == 0;
                    IntPtr wf = IntPtr.Zero;
                    try
                    {
                        Guid g = IID_AudioClient;
                        Chk(Fn<DevActF>(c.dev, 3)(c.dev, ref g, 0x17, IntPtr.Zero, out c.client), "activate");   // CLSCTX_ALL
                        Chk(Fn<AcMixF>(c.client, 8)(c.client, out wf), "mix format");
                        c.mix = ParseFmt(ReadFmt(wf));
                        Chk(Fn<AcInitF>(c.client, 3)(c.client, 0, LOOPBACK | (evMode ? EVENTCALLBACK : 0), 1000000, 0, wf, IntPtr.Zero), "initialize");
                        if (evMode)
                        {
                            c.ev = CreateEventW(IntPtr.Zero, false, false, null);
                            if (c.ev == IntPtr.Zero) throw new HrException("event", -1);
                            Chk(Fn<AcEvF>(c.client, 13)(c.client, c.ev), "set event");
                        }
                        Guid gc = IID_AudioCaptureClient;
                        Chk(Fn<AcSvcF>(c.client, 14)(c.client, ref gc, out c.cc), "capture client");
                        Chk(Fn<NoArg>(c.client, 10)(c.client), "start");
                        c.poll = !evMode;
                        break;
                    }
                    catch (HrException e)
                    {
                        Release(ref c.cc); Release(ref c.client);
                        if (c.ev != IntPtr.Zero) { CloseHandle(c.ev); c.ev = IntPtr.Zero; }
                        if (!evMode || e.hr == DEVICE_INVALIDATED) throw;
                        ANote("音: イベントの形で作れない（" + e.Message + "）＝5ms ごとに見る形で");
                    }
                    finally { if (wf != IntPtr.Zero) Marshal.FreeCoTaskMem(wf); }
                }
                c.get = Fn<CapGetF>(c.cc, 3); c.rel = Fn<FramesF>(c.cc, 4); c.next = Fn<U32OutF>(c.cc, 5);
                c.lastData = clock.ElapsedMilliseconds;
                stMix = c.mix.desc; stMode = c.poll ? "5ms ごと" : "イベント";
                ANote("音: 撮る 「" + c.name + "」 " + c.mix.desc + "・" + stMode);
                return c;
            }
            catch { c.Close(); throw; }
        }

        static void CloseCap(ref Cap c, Pipe p)
        {
            if (c == null) return;
            p.Close();
            c.Close();
            c = null;
        }

        // 溜まった包みを全部読む（読んだサンプルの数）
        static int Drain(Cap c, Pipe p)
        {
            int total = 0;
            for (int guard = 0; guard < 64; guard++)
            {
                uint n;
                Chk(c.next(c.cc, out n), "next packet");
                if (n == 0) break;
                IntPtr data; uint frames, flags; ulong dpos, qpc;
                int hr = c.get(c.cc, out data, out frames, out flags, out dpos, out qpc);
                Chk(hr, "get buffer");
                if (hr == S_BUFFER_EMPTY || frames == 0) break;
                try
                {
                    stPackets++;
                    if ((flags & F_TSERR) == 0 && qpc != 0)
                    {
                        double lag = (Now100() - qpc) / 10000.0;
                        stLagSum += lag; stLagN++;
                        if (lag > stLagMax) stLagMax = lag;
                    }
                    if ((flags & F_SILENT) != 0) stSilent++;
                    if ((flags & F_DISC) != 0) stDisc++;
                    if (c.mono.Length < frames) c.mono = new float[frames * 2];
                    if ((flags & F_SILENT) != 0 || data == IntPtr.Zero) Array.Clear(c.mono, 0, (int)frames);   // SILENT は 0
                    else ToMono((byte*)data, (int)frames, c.mix, c.mono);
                }
                finally { c.rel(c.cc, frames); }
                p.Push(c.mono, (int)frames, (flags & F_TSERR) != 0 || qpc == 0 ? double.NaN : (double)qpc);
                total += (int)frames;
            }
            return total;
        }

        // 撮るスレッド: 頼まれた形があれば開いて撮る・無ければ放す。端点が無い＝-1 を 1 回・3 秒ごとに試す。1 秒ごとに既定の端点の ID を見る
        [DllImport("avrt.dll", CharSet = CharSet.Unicode)] static extern IntPtr AvSetMmThreadCharacteristicsW(string task, ref uint index);

        static void CapLoop(Pipe p)
        {
            try { CoInitializeEx(IntPtr.Zero, 0); } catch { }
            // 撮るスレッドを MMCSS の「Audio」に（重い CAD・毎秒 60 枚の作り手と並んでも 100ms の溜めをあふれさせない）。
            // 使えなければふつうの優先度のまま
            try { uint idx = 0; if (AvSetMmThreadCharacteristicsW("Audio", ref idx) == IntPtr.Zero) ANote("音: 撮る糸の優先を上げられない（MMCSS）"); }
            catch (Exception e) { ANote("音: 撮る糸の優先を上げられない（" + e.GetType().Name + "）"); }
            Sync();
            IntPtr en = IntPtr.Zero;
            Cap cap = null;
            long retryAt = 0, idAt = 0;
            try
            {
                while (!quit)
                {
                    long now = clock.ElapsedMilliseconds;
                    if (now - syncAt >= 60000 && !p.sounding) Sync();
                    ApplyWant(p);
                    if (p.ss.Count == 0)
                    {
                        if (cap != null) { CloseCap(ref cap, p); ANote("音: 撮るのを止めた（音の出口を放した）"); }
                        if (p.wanted == 0 && p.LastState != int.MinValue && p.LastState != 0) p.State(0);
                        retryAt = 0;
                        wake.WaitOne(500);
                        continue;
                    }
                    if (cap == null)
                    {
                        if (now < retryAt) { wake.WaitOne((int)Math.Min(500, retryAt - now)); continue; }
                        try
                        {
                            if (en == IntPtr.Zero) en = NewEnum();
                            cap = OpenCap(en);
                            p.SetRate(cap.mix.rate);
                            p.State(1);
                            idAt = now;
                        }
                        catch (NoDev e)
                        {
                            if (p.LastState != -1) ANote("音: " + e.Message + "＝3 秒ごとに試す");
                            p.State(-1);
                            retryAt = now + 3000;
                        }
                        catch (Exception e)
                        {
                            ANote("音: 撮れない（" + e.Message + "）＝3 秒ごとに試す");
                            p.State(-2);
                            retryAt = now + 3000;
                        }
                        continue;
                    }
                    try
                    {
                        bool timeout = false;
                        if (!cap.poll) timeout = WaitForSingleObject(cap.ev, 25) == 0x102;   // WAIT_TIMEOUT
                        else System.Threading.Thread.Sleep(5);
                        int got = Drain(cap, p);
                        now = clock.ElapsedMilliseconds;
                        if (got > 0) cap.lastData = now;
                        else if (cap.poll ? now - cap.lastData >= 25 : timeout) p.Idle(Now100());   // 25ms 何も来ない＝エンジンが止まっている
                        if (now - idAt >= 1000)
                        {
                            idAt = now;
                            if (DefaultId(en) != cap.id) { ANote("音: 既定の端点が替わった＝開き直す"); CloseCap(ref cap, p); retryAt = 0; }
                        }
                    }
                    catch (Exception e)
                    {
                        var h = e as HrException;
                        if (h != null && h.hr == DEVICE_INVALIDATED)
                        {
                            ANote("音: 端点が無くなった（AUDCLNT_E_DEVICE_INVALIDATED）＝開き直す");
                            CloseCap(ref cap, p);
                            retryAt = 0;
                        }
                        else
                        {
                            ANote("音: 撮れない（" + e.Message + "）＝3 秒ごとに試す");
                            CloseCap(ref cap, p);
                            p.State(-2);
                            retryAt = clock.ElapsedMilliseconds + 3000;
                        }
                    }
                }
            }
            finally
            {
                if (cap != null) CloseCap(ref cap, p);
                foreach (Strm s in p.ss) s.Dispose();
                Release(ref en);
            }
        }

        // ---- 標準出力（頭 40 バイト＋中身・包みごとに flush）----
        static Stream aout;
        static readonly object aoutLock = new object();

        static byte[] AHead(int kind, string fmt, long pos, long ms, int flags, int len)
        {
            byte[] b = new byte[40];
            b[0] = (byte)'K'; b[1] = (byte)'A'; b[2] = (byte)'U'; b[3] = (byte)'1';
            BitConverter.GetBytes(kind).CopyTo(b, 4);
            for (int i = 0; i < 8; i++) b[8 + i] = (byte)(i < fmt.Length ? fmt[i] : ' ');
            BitConverter.GetBytes(pos).CopyTo(b, 16);
            BitConverter.GetBytes(ms).CopyTo(b, 24);
            BitConverter.GetBytes(flags).CopyTo(b, 32);
            BitConverter.GetBytes(len).CopyTo(b, 36);
            return b;
        }

        // 頭と中身を 1 回で書く（測り: PCM は毎秒 100 包み＝2 回に分けると書く手間が CPU の半分を占めた）
        static void ToStdout(int kind, string fmt, long pos, long ms, int flags, byte[] body)
        {
            int len = body == null ? 0 : body.Length;
            byte[] h = AHead(kind, fmt, pos, ms, flags, len);
            if (len > 0)
            {
                Array.Resize(ref h, 40 + len);
                Buffer.BlockCopy(body, 0, h, 40, len);
            }
            lock (aoutLock)
            {
                try
                {
                    aout.Write(h, 0, h.Length);
                    aout.Flush();
                }
                catch (Exception e)
                {
                    Note("音: 標準出力に書けない（" + e.Message + "）＝終わる");
                    Environment.Exit(3);
                }
            }
        }

        static int Serve()
        {
            aout = Console.OpenStandardOutput();
            var p = new Pipe { sink = ToStdout };
            var wall = Stopwatch.StartNew();
            var th = new System.Threading.Thread(() =>
            {
                try { CapLoop(p); }
                catch (Exception e) { Note("音: 撮る糸が落ちた（" + e + "）"); Environment.Exit(4); }
            }) { IsBackground = true, Name = "audio" };
            th.SetApartmentState(System.Threading.ApartmentState.MTA);
            th.Start();
            var input = new StreamReader(Console.OpenStandardInput(), System.Text.Encoding.ASCII);
            string line;
            while ((line = input.ReadLine()) != null)
            {
                string[] a = line.Trim().Split(new[] { ' ' }, StringSplitOptions.RemoveEmptyEntries);
                if (a.Length == 0) continue;
                if (a[0] == "quit") break;
                if (a[0] == "want")
                {
                    var w = new List<string>();
                    for (int i = 1; i < a.Length; i++)
                    {
                        if (!FmtOk(a[i])) Note("音: 知らない形 " + a[i] + "（捨てる）");
                        else if (!w.Contains(a[i])) w.Add(a[i]);
                    }
                    SetWant(w.ToArray());
                }
                else Note("音: 知らない行 " + a[0]);
            }
            quit = true;
            wake.Set();
            th.Join(3000);
            var me = Process.GetCurrentProcess();
            double cpu = me.TotalProcessorTime.TotalMilliseconds, sec = wall.ElapsedMilliseconds / 1000.0;
            ulong cyc;   // TotalProcessorTime は 15.6ms 刻みで短い仕事を数え損ねる＝サイクルも出す（測り）
            if (!QueryProcessCycleTime(me.Handle, out cyc)) cyc = 0;
            string sent = "";
            foreach (var kv in p.sent) sent += " " + kv.Key + "=" + kv.Value;
            Note(string.Format("音: 終わり 経過 {0:F1} 秒・CPU {1:F0} ms（{2:F2} %）・サイクル {3:F0} M・包み {4}（SILENT {5}・届くまで 平均 {6:F1} ms）・鳴り始め {7}・送った{8}",
                sec, cpu, sec > 0 ? cpu / 10.0 / sec : 0, cyc / 1e6, stPackets, stSilent, stLagN > 0 ? stLagSum / stLagN : 0, p.onsets, sent.Length > 0 ? sent : " なし"));
            return 0;
        }

        // ---- 試し ----
        static byte[] Adts(byte[] f, int rate)
        {
            int len = f.Length + 7, sfi = rate == 44100 ? 4 : 3;   // 3＝48000・4＝44100
            byte[] o = new byte[len];
            o[0] = 0xFF; o[1] = 0xF1;                                // MPEG-4・layer 0・CRC なし
            o[2] = (byte)((1 << 6) | (sfi << 2));                    // AAC LC（object type 2 − 1）
            o[3] = (byte)((1 << 6) | ((len >> 11) & 3));             // 1ch
            o[4] = (byte)((len >> 3) & 0xFF);
            o[5] = (byte)(((len & 7) << 5) | 0x1F);
            o[6] = 0xFC;
            Buffer.BlockCopy(f, 0, o, 7, f.Length);
            return o;
        }

        static void WriteWav(string path, short[] s, int n, int rate)
        {
            using (var fs = File.Create(path))
            using (var bw = new BinaryWriter(fs))
            {
                bw.Write(System.Text.Encoding.ASCII.GetBytes("RIFF")); bw.Write(36 + n * 2); bw.Write(System.Text.Encoding.ASCII.GetBytes("WAVEfmt "));
                bw.Write(16); bw.Write((short)1); bw.Write((short)1); bw.Write(rate); bw.Write(rate * 2); bw.Write((short)2); bw.Write((short)16);
                bw.Write(System.Text.Encoding.ASCII.GetBytes("data")); bw.Write(n * 2);
                byte[] b = new byte[n * 2];
                Buffer.BlockCopy(s, 0, b, 0, n * 2);
                bw.Write(b);
            }
        }

        static short[] ReadWav(string path, out int rate)
        {
            byte[] b = File.ReadAllBytes(path);
            if (b.Length < 12 || System.Text.Encoding.ASCII.GetString(b, 0, 4) != "RIFF" || System.Text.Encoding.ASCII.GetString(b, 8, 4) != "WAVE")
                throw new Exception("WAV でない");
            int o = 12, tag = 0, ch = 0, bits = 0;
            rate = 0;
            short[] s = null;
            while (o + 8 <= b.Length)
            {
                string id = System.Text.Encoding.ASCII.GetString(b, o, 4);
                int len = BitConverter.ToInt32(b, o + 4);
                if (id == "fmt ") { tag = BitConverter.ToUInt16(b, o + 8); ch = BitConverter.ToUInt16(b, o + 10); rate = BitConverter.ToInt32(b, o + 12); bits = BitConverter.ToUInt16(b, o + 22); }
                else if (id == "data") { int n = Math.Min(len, b.Length - o - 8) / 2; s = new short[n]; Buffer.BlockCopy(b, o + 8, s, 0, n * 2); }
                o += 8 + len + (len & 1);
            }
            if (s == null || (tag != 1 && tag != 0xFFFE) || ch != 1 || bits != 16 || (rate != 44100 && rate != 48000))
                throw new Exception("48k か 44.1k のモノ 16bit の WAV だけ（tag " + tag + "・" + ch + "ch・" + bits + "bit・" + rate + "Hz）");
            return s;
        }

        // arec（p48 → WAV・pos の通りに並べる＝無音の間は 0）・aacdump（a48-128 → ADTS の頭を足した .aac）
        static int Record(double sec, string path, string fmt)
        {
            bool aac = fmt[0] == 'a';
            const int rate = 48000;
            short[] wav = new short[(int)(sec * rate) + rate];
            long wavN = 0, frames = 0, bytes = 0;
            FileStream fo = aac ? File.Create(path) : null;
            var p = new Pipe();
            p.sink = (kind, f, pos, ms, flags, body) =>
            {
                if (kind == 1)
                {
                    if ((flags & 1) != 0) Console.WriteLine("鳴り始め {0} pos={1} ms={2}", fmt, pos, ms);
                    if (aac)
                    {
                        int n = (flags >> 8) & 0xFF, o = n * 2;
                        for (int i = 0; i < n; i++)
                        {
                            int len = body[i * 2] | (body[i * 2 + 1] << 8);
                            byte[] fr = new byte[len];
                            Buffer.BlockCopy(body, o, fr, 0, len);
                            o += len;
                            byte[] ad = Adts(fr, rate);
                            fo.Write(ad, 0, ad.Length);
                            frames++; bytes += len;
                        }
                    }
                    else
                    {
                        int n = body.Length / 2;
                        if (pos + n > wav.Length) Array.Resize(ref wav, (int)(pos + n) * 2);
                        Buffer.BlockCopy(body, 0, wav, (int)pos * 2, n * 2);
                        wavN = Math.Max(wavN, pos + n);
                    }
                }
                else if (kind == 2) Console.WriteLine("鳴り終わり {0} pos={1}", fmt, pos);
                else if (kind == 3) Console.WriteLine("状態 {0}{1}", flags, f.Length > 0 ? " " + f : "");
                else if (kind == 4) Console.WriteLine("知らせ " + System.Text.Encoding.UTF8.GetString(body));
            };
            SetWant(new[] { fmt });
            var th = new System.Threading.Thread(() => CapLoop(p)) { IsBackground = true, Name = "audio" };
            th.SetApartmentState(System.Threading.ApartmentState.MTA);
            th.Start();
            System.Threading.Thread.Sleep((int)(sec * 1000));
            quit = true;
            wake.Set();
            th.Join(5000);
            if (aac) fo.Close();
            else WriteWav(path, wav, (int)Math.Max(wavN, (long)(sec * rate)), rate);
            Console.WriteLine("{0}: 混ぜた形 {1}（{2}）・包み {3}・SILENT {4}・とぎれ {5}・塊 {6}・0 で埋めた {7} サンプル・鳴り始め {8}・鳴り終わり {9}・包みが届くまで 平均 {10:F1} ms 最大 {11:F1} ms{12}",
                aac ? "aacdump" : "arec", stMix, stMode, stPackets, stSilent, stDisc, p.chunks, p.filled, p.onsets, p.ends,
                stLagN > 0 ? stLagSum / stLagN : 0, stLagMax,
                aac ? string.Format("・枠 {0}・平均 {1:F1} バイト", frames, frames > 0 ? bytes / (double)frames : 0) : "");
            return 0;
        }

        // abeep: 既定の端点へ 1kHz・50ms の音を 回数 回（間 ms ごと・振れ amp）鳴らす。各音の最初のサンプルを書いた時刻（Unix ms）を出す（測り用）。
        // play~＝書いた時の溜め（padding）から見込んだ鳴る時刻
        static int Beep(int count, int gapMs, float amp)
        {
            IntPtr en = IntPtr.Zero, dev = IntPtr.Zero, client = IntPtr.Zero, rc = IntPtr.Zero, wf = IntPtr.Zero;
            try
            {
                Sync();
                en = NewEnum();
                int hr = Fn<EnumDefF>(en, 4)(en, 0, 0, out dev);
                if (hr < 0 || dev == IntPtr.Zero) { Console.WriteLine("abeep: 既定の描画の端点が無い 0x" + hr.ToString("x8")); return 2; }
                string name = DevName(dev);
                Guid g = IID_AudioClient;
                Chk(Fn<DevActF>(dev, 3)(dev, ref g, 0x17, IntPtr.Zero, out client), "activate");
                Chk(Fn<AcMixF>(client, 8)(client, out wf), "mix format");
                Mix m = ParseFmt(ReadFmt(wf));
                Chk(Fn<AcInitF>(client, 3)(client, 0, 0, 1000000, 0, wf, IntPtr.Zero), "initialize");
                uint bufFrames;
                Chk(Fn<U32OutF>(client, 4)(client, out bufFrames), "buffer size");
                Guid gr = IID_AudioRenderClient;
                Chk(Fn<AcSvcF>(client, 14)(client, ref gr, out rc), "render client");
                Console.WriteLine("abeep: 「{0}」 {1}・溜め {2}", name, m.desc, bufFrames);
                var getB = Fn<RenGetF>(rc, 3); var relB = Fn<RenRelF>(rc, 4); var pad = Fn<U32OutF>(client, 6);
                long rate = m.rate, target = rate * 30 / 1000, beepLen = rate * 50 / 1000;
                long[] starts = new long[count];
                for (int i = 0; i < count; i++) starts[i] = rate * 300 / 1000 + (long)i * gapMs * rate / 1000;
                long endAt = starts[count - 1] + beepLen + rate / 5, s = 0;
                int cur = 0, next = 0, bps = m.bits / 8;
                bool started = false;
                while (s < endAt)
                {
                    uint padding;
                    Chk(pad(client, out padding), "padding");
                    long want = Math.Min(target - padding, bufFrames - padding);
                    if (want < rate / 200)
                    {
                        if (!started) { Chk(Fn<NoArg>(client, 10)(client), "start"); started = true; }
                        System.Threading.Thread.Sleep(2);
                        continue;
                    }
                    uint n = (uint)want;
                    IntPtr data;
                    Chk(getB(rc, n, out data), "get buffer");
                    double now = Now100();
                    byte* d = (byte*)data;
                    for (long f = 0; f < n; f++)
                    {
                        long idx = s + f;
                        while (cur < count && starts[cur] + beepLen <= idx) cur++;
                        float v = cur < count && starts[cur] <= idx ? amp * (float)Math.Sin(2 * Math.PI * 1000 * (idx - starts[cur]) / rate) : 0f;
                        for (int c = 0; c < m.ch; c++)
                        {
                            byte* q = d + f * m.block + c * bps;
                            if (m.fl) *(float*)q = v;
                            else if (m.bits == 16) *(short*)q = (short)(v * 32767);
                            else if (m.bits == 32) *(int*)q = (int)(v * 2147483647.0);
                            else { int x = (int)(v * 8388607); q[0] = (byte)x; q[1] = (byte)(x >> 8); q[2] = (byte)(x >> 16); }
                        }
                    }
                    while (next < count && starts[next] < s + n)
                    {
                        long w = ToMs(now);
                        Console.WriteLine("beep {0} {1} play~{2} pad={3:F1}ms", next, w, w + (long)Math.Round((padding + (starts[next] - s)) * 1000.0 / rate), padding * 1000.0 / rate);
                        next++;
                    }
                    Chk(relB(rc, n, 0), "release buffer");
                    s += n;
                    if (!started) { Chk(Fn<NoArg>(client, 10)(client), "start"); started = true; }
                }
                for (int i = 0; i < 100; i++) { uint padding; if (pad(client, out padding) < 0 || padding == 0) break; System.Threading.Thread.Sleep(5); }
                Fn<NoArg>(client, 11)(client);
                return 0;
            }
            catch (Exception e) { Console.WriteLine("abeep: " + e.Message); return 3; }
            finally
            {
                if (wf != IntPtr.Zero) Marshal.FreeCoTaskMem(wf);
                Release(ref rc); Release(ref client); Release(ref dev); Release(ref en);
            }
        }

        // aacenc: 48k か 44.1k のモノ 16bit の WAV を AAC（ADTS の頭を足して）へ＝音の出口なしで作り手の正しさを確かめる
        static int AacEncFile(string inPath, string outPath, uint kbps)
        {
            int rate;
            short[] s = ReadWav(inPath, out rate);
            AEnc e = OpenAac(rate, kbps);
            try
            {
                Console.WriteLine("aacenc: {0} {1}Hz {2} サンプル・{3}", inPath, rate, s.Length, e.how);
                var frames = new List<byte[]>();
                short[] blk = new short[FRAME];
                var sw = Stopwatch.StartNew();
                int firstOutAt = -1;
                for (int i = 0; i < s.Length; i += FRAME)
                {
                    int n = Math.Min(FRAME, s.Length - i);
                    Array.Copy(s, i, blk, 0, n);
                    e.Feed(blk, n, frames);
                    if (firstOutAt < 0 && frames.Count > 0) firstOutAt = i + n;
                }
                int beforeDrain = frames.Count;
                e.Drain(frames);
                double ms = Us(sw) / 1000.0;
                long bytes = 0; int mn = int.MaxValue, mx = 0;
                using (var fo = File.Create(outPath))
                {
                    foreach (byte[] f in frames)
                    {
                        byte[] a = Adts(f, rate);
                        fo.Write(a, 0, a.Length);
                        bytes += f.Length; mn = Math.Min(mn, f.Length); mx = Math.Max(mx, f.Length);
                    }
                }
                double secs = s.Length / (double)rate;
                Console.WriteLine("aacenc: 枠 {0}（出す前 {1}・終わりで {2}）・入れ物 {3}・2 枠以上の入れ物 {4}・空 {5}・入れ物の長さ {6}〜{7}（1 枠 {8}）",
                    frames.Count, beforeDrain, frames.Count - beforeDrain, e.outs, e.multi, e.empties, e.minDur, e.maxDur, FRAME * 10000000L / rate);
                Console.WriteLine("aacenc: 1 枠 平均 {0:F1} バイト（{1}〜{2}・{3} kbps の目安 {4:F1}）・実 {5:F1} kbps・最初の枠は {6} サンプル入れた後・{7:F1} ms（音 {8:F2} 秒）",
                    frames.Count > 0 ? bytes / (double)frames.Count : 0, mn, mx, kbps, kbps * 125.0 * FRAME / rate,
                    frames.Count > 0 ? bytes * 8.0 / (frames.Count * (double)FRAME / rate) / 1000 : 0, firstOutAt, ms, secs);
                return 0;
            }
            finally { e.Dispose(); }
        }

        // ---- atest（音の出口が要らない合成の確かめ）----
        static int ng;
        static void Ok(bool c, string s) { Console.WriteLine((c ? "OK " : "NG ") + s); if (!c) ng++; }

        class Rec1 { public int kind, flags; public string fmt; public long pos, ms; public byte[] body; }

        static Pipe TestPipe(int rate, List<Rec1> log, double reqT, params string[] fmts)
        {
            var p = new Pipe();
            p.sink = (k, f, pos, ms, fl, b) => log.Add(new Rec1 { kind = k, fmt = f, pos = pos, ms = ms, flags = fl, body = b });
            p.SetRate(rate);
            foreach (string f in fmts) p.ss.Add(Strm.Make(f, reqT));
            p.wanted = fmts.Length;
            return p;
        }

        // サンプル番号 from..to の音を 10ms ごとの包みで入れる（時刻＝T0＋番号/率）
        static void PushSig(Pipe p, Func<long, float> sig, int rate, long from, long to, double T0)
        {
            int pk = rate / 100;
            float[] x = new float[pk];
            for (long s = from; s < to; s += pk)
            {
                int n = (int)Math.Min(pk, to - s);
                for (int i = 0; i < n; i++) x[i] = sig(s + i);
                p.Push(x, n, T0 + s * 1e7 / rate);
            }
        }

        // 振れ（RMS×√2）と周波数（上向きに 0 を横切る所の間・直線で補う）
        static void Measure(float[] y, int from, int to, int rate, out double amp, out double hz)
        {
            double ss = 0;
            for (int i = from; i < to; i++) ss += (double)y[i] * y[i];
            amp = Math.Sqrt(ss / Math.Max(1, to - from)) * Math.Sqrt(2);
            double first = -1, last = -1; int cnt = 0;
            for (int i = from + 1; i < to; i++)
            {
                if (y[i - 1] < 0 && y[i] >= 0)
                {
                    double at = i - 1 + y[i - 1] / (double)(y[i - 1] - y[i]);
                    if (first < 0) first = at;
                    last = at; cnt++;
                }
            }
            hz = cnt > 1 ? (cnt - 1) / ((last - first) / rate) : 0;
        }

        static float[] Pcm(List<Rec1> log, string fmt, long from, long to)
        {
            float[] y = new float[to - from];
            foreach (Rec1 r in log)
            {
                if (r.kind != 1 || r.fmt != fmt) continue;
                for (int i = 0; i < r.body.Length / 2; i++)
                {
                    long at = r.pos + i - from;
                    if (at >= 0 && at < y.Length) y[at] = BitConverter.ToInt16(r.body, i * 2) / 32768f;
                }
            }
            return y;
        }

        static int ATest()
        {
            ng = 0;
            qpc0 = 0; unix0 = 1700000000000.0;   // 試しの時計（100ns の 0 ＝ Unix 1700000000000 ms）
            const double T0 = 5e7;               // 頼んだ時刻＝5 秒
            const float A = 0.25f;
            Func<long, float> tone48 = i => A * (float)Math.Sin(2 * Math.PI * 1000 * i / 48000.0);

            // 1. 混ぜた形の読みとモノへ（L＝0.5・R＝-0.25・ほか 0.9 → (L+R)/2＝0.125・1ch は 0.5）
            var cases = new[] {
                new { tag = 0xFFFE, ch = 2, rate = 48000, bits = 32, fl = true, valid = 32 },
                new { tag = 1, ch = 2, rate = 44100, bits = 16, fl = false, valid = 16 },
                new { tag = 0xFFFE, ch = 6, rate = 48000, bits = 24, fl = false, valid = 24 },
                new { tag = 0xFFFE, ch = 8, rate = 96000, bits = 32, fl = false, valid = 24 },
                new { tag = 3, ch = 1, rate = 48000, bits = 32, fl = true, valid = 32 },
                new { tag = 0xFFFE, ch = 1, rate = 44100, bits = 16, fl = false, valid = 16 } };
            foreach (var c in cases)
            {
                byte[] w = MkFmt(c.tag, c.ch, c.rate, c.bits, c.fl ? KSDATAFORMAT_SUBTYPE_IEEE_FLOAT : KSDATAFORMAT_SUBTYPE_PCM, c.valid);
                string what = "形 tag=0x" + c.tag.ToString("x") + " " + c.ch + "ch " + (c.fl ? "float" : "int") + c.bits;
                try
                {
                    Mix m = ParseFmt(w);
                    int frames = 4;
                    byte[] raw = new byte[frames * m.block];
                    for (int f = 0; f < frames; f++)
                        for (int ch = 0; ch < m.ch; ch++) PutSample(raw, f * m.block + ch * (m.bits / 8), m, ch == 0 ? 0.5f : ch == 1 ? -0.25f : 0.9f);
                    float[] d = new float[frames];
                    fixed (byte* rp = raw) ToMono(rp, frames, m, d);
                    float want = m.ch == 1 ? 0.5f : 0.125f;
                    Ok(m.rate == c.rate && m.ch == c.ch && m.fl == c.fl && Math.Abs(d[0] - want) < 1e-3 && Math.Abs(d[3] - want) < 1e-3,
                       what + " → " + m.desc + " モノ " + d[0].ToString("F5") + "（目安 " + want + "）");
                }
                catch (Exception e) { Ok(false, what + " " + e.Message); }
            }
            foreach (var bad in new[] { MkFmt(0xFFFE, 2, 48000, 32, new Guid("00000092-0000-0010-8000-00aa00389b71"), 32), MkFmt(1, 9, 48000, 16, KSDATAFORMAT_SUBTYPE_PCM, 16),
                                        MkFmt(3, 2, 48000, 64, KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, 64), MkFmt(1, 2, 48000, 8, KSDATAFORMAT_SUBTYPE_PCM, 8) })
            {
                string got = "通した";
                try { ParseFmt(bad); } catch (Exception e) { got = "断った（" + e.Message + "）"; }
                Ok(got != "通した", "知らない形を断る: " + got);
            }

            // 2. 無音の見分けのしきい（1/4096）: 0.9/4096 の塊は鳴っていない・1.1/4096 で鳴り始め
            {
                var log = new List<Rec1>();
                Pipe p = TestPipe(48000, log, T0, "p48");
                PushSig(p, i => 0.9f / 4096, 48000, 0, 4800, T0);
                int before = log.Count;
                PushSig(p, i => 1.1f / 4096, 48000, 4800, 4800 + 48 * PCM_MS, T0);   // PCM の 1 包み分
                Ok(before == 0 && log.Count == 1 && log[0].kind == 1 && (log[0].flags & 1) == 1 && log[0].pos == 4800 && log[0].ms == 1700000005100,
                   "しきい: 0.9/4096 は出さない・1.1/4096 で鳴り始め（pos " + (log.Count > 0 ? log[0].pos : -1) + "・ms " + (log.Count > 0 ? log[0].ms : -1) + "）");
            }

            // 3. 鳴り始め・鳴り終わり・pos・ms（48k の混ぜた形 → p48・p44）
            //    0〜300ms 無音・300〜800ms 1kHz・800〜1400ms 無音・1400〜1430ms 小さい音（0.01）・〜2100ms 無音
            {
                var log = new List<Rec1>();
                Pipe p = TestPipe(48000, log, T0, "p48", "p44");
                Func<long, float> sig = i => (i >= 14400 && i < 38400) ? tone48(i) : (i >= 67200 && i < 68640) ? 0.04f * tone48(i) : 0f;
                PushSig(p, sig, 48000, 0, 100800, T0);
                var a48 = log.FindAll(r => r.fmt == "p48");
                var on48 = a48.FindAll(r => r.kind == 1 && (r.flags & 1) == 1);
                var end48 = a48.FindAll(r => r.kind == 2);
                bool sizes = true, cont = true;
                int part48 = 0;
                long expPos = -1, onPos = 0, onMs = 0;
                foreach (Rec1 r in a48)
                {
                    if (r.kind == 1)
                    {
                        if ((r.flags & 1) == 1) { onPos = r.pos; onMs = r.ms; }
                        else if (r.pos != expPos) cont = false;
                        int full48 = 96 * PCM_MS;   // 1 包みのバイト数（48k・モノ・16bit）
                        if (r.body.Length != full48) { if (r.body.Length > 0 && r.body.Length < full48) part48++; else sizes = false; }
                        if (r.ms != onMs + (r.pos - onPos) / 48) cont = false;
                        expPos = r.pos + r.body.Length / 2;
                    }
                    else if (r.kind == 2 && r.pos != expPos) cont = false;
                }
                Ok(on48.Count == 2 && end48.Count == 2 && on48[0].pos == 14400 && on48[0].ms == 1700000005300 && end48[0].pos == 57600
                   && on48[1].pos == 67200 && on48[1].ms == 1700000006400 && end48[1].pos == 87840,
                   string.Format("p48 鳴り始め {0}・鳴り終わり {1}・1 回目 pos {2} ms {3}→終わり {4}（目安 14400・1700000005300→57600）・2 回目 pos {5} ms {6}→終わり {7}（目安 67200・1700000006400→87840）",
                       on48.Count, end48.Count, on48.Count > 0 ? on48[0].pos : -1, on48.Count > 0 ? on48[0].ms : -1, end48.Count > 0 ? end48[0].pos : -1,
                       on48.Count > 1 ? on48[1].pos : -1, on48.Count > 1 ? on48[1].ms : -1, end48.Count > 1 ? end48[1].pos : -1));
                Ok(sizes && cont && part48 <= 2, "p48 包みは " + PCM_MS + "ms（" + 96 * PCM_MS + " バイト）・端の包みは鳴りごとに 1 つまで: " + part48
                   + "）・pos は前の終わりの続き・ms＝鳴り始めの ms＋(pos−鳴り始めの pos)/48");
                var a44 = log.FindAll(r => r.fmt == "p44");
                var on44 = a44.FindAll(r => r.kind == 1 && (r.flags & 1) == 1);
                var end44 = a44.FindAll(r => r.kind == 2);
                int full = 0, part = 0;
                foreach (Rec1 r in a44) if (r.kind == 1) { if (r.body.Length == 2 * 441 * PCM_MS / 10) full++; else part++; }
                long e44 = end44.Count > 0 ? end44[0].pos : -1;
                Ok(on44.Count == 2 && end44.Count == 2 && on44[0].pos == 13230 && on44[0].ms == 1700000005300 && e44 >= 13230 + 39690 - 3 && e44 <= 13230 + 39690
                   && on44[1].pos == 61740 && part <= 2,
                   string.Format("p44 鳴り始め {0}・1 回目 pos {1}→終わり {2}（目安 13230→52920 の 3 以内）・2 回目 pos {3}（目安 61740）・1 包み分の包み {4}・端の包み {5}",
                       on44.Count, on44.Count > 0 ? on44[0].pos : -1, e44, on44.Count > 1 ? on44[1].pos : -1, full, part));
                // 48k → 44.1k の 1kHz（鳴っている所の真ん中）
                float[] y = Pcm(log, "p44", 13230, 13230 + 22050);
                double amp, hz;
                Measure(y, 882, 22050 - 882, 44100, out amp, out hz);
                Ok(Math.Abs(amp - A) < A * 0.01 && Math.Abs(hz - 1000) < 0.5, string.Format("48k→44.1k の 1kHz: 振れ {0:F4}（目安 {1}）・{2:F3} Hz", amp, A, hz));
            }

            // 4. 隙間: 鳴っている間に 100ms 包みが来ない→その分の 0・出来事が来ない（Idle）→ 0 の塊で時間を進めて 400ms で鳴り終わり
            {
                var log = new List<Rec1>();
                Pipe p = TestPipe(48000, log, T0, "p48");
                PushSig(p, tone48, 48000, 0, 4800, T0);               // 0〜100ms 鳴る
                PushSig(p, tone48, 48000, 9600, 10080, T0);          // 200〜210ms（100ms の隙間）
                PushSig(p, i => 0f, 48000, 10080, 33600, T0);        // 〜700ms 無音
                var end = log.FindAll(r => r.kind == 2);
                float[] y = Pcm(log, "p48", 0, 29280);
                bool zeros = true;
                for (int i = 4800; i < 9600; i++) if (y[i] != 0) zeros = false;
                Ok(end.Count == 1 && end[0].pos == 29280 && zeros && y[9601] != 0,
                   "包みの隙間 100ms は 0 で埋める・鳴り終わり pos " + (end.Count > 0 ? end[0].pos : -1) + "（目安 29280＝610ms）");
                log.Clear();
                PushSig(p, tone48, 48000, 48000, 57600, T0);         // 1000〜1200ms 鳴る
                for (int ms = 1225; ms <= 1700; ms += 25) p.Idle(T0 + ms * 1e4);
                var on = log.FindAll(r => r.kind == 1 && (r.flags & 1) == 1);
                end = log.FindAll(r => r.kind == 2);
                Ok(on.Count == 1 && on[0].pos == 48000 && end.Count == 1 && end[0].pos == 76800 && log[log.Count - 1].kind == 2 && p.filled > 0,
                   "出来事が来ない間は 0 の塊で時間を進める: 鳴り始め pos " + (on.Count > 0 ? on[0].pos : -1) + "・鳴り終わり pos " + (end.Count > 0 ? end[0].pos : -1) + "（目安 48000→76800＝600ms）");
            }

            // 5. 率の変換（1 秒の 1kHz・振れ 0.5）
            foreach (var rr in new[] { new[] { 48000, 44100 }, new[] { 44100, 48000 }, new[] { 96000, 48000 }, new[] { 96000, 44100 },
                                       new[] { 192000, 48000 }, new[] { 88200, 48000 }, new[] { 48000, 48000 } })
            {
                int ir = rr[0], orr = rr[1];
                var rs = new Rs(ir, orr);
                float[] x = new float[ir / 100], y = null, all = new float[orr + 64];
                int got = 0;
                for (int c = 0; c < 100; c++)
                {
                    for (int i = 0; i < x.Length; i++) x[i] = 0.5f * (float)Math.Sin(2 * Math.PI * 1000 * (c * x.Length + i) / (double)ir);
                    int m = rs.Run(x, x.Length, ref y);
                    Array.Copy(y, 0, all, got, m);
                    got += m;
                }
                double amp, hz;
                Measure(all, orr / 20, got - orr / 20, orr, out amp, out hz);
                double loss = ir >= 2 * orr ? Math.Abs(Math.Sin(Math.PI * 1000.0 * (ir / orr) / ir) / ((ir / orr) * Math.Sin(Math.PI * 1000.0 / ir))) : 1;   // 平均の弱め
                Ok(Math.Abs(got - orr) <= 3 && Math.Abs(amp - 0.5 * loss) < 0.005 && Math.Abs(hz - 1000) < 0.5,
                   string.Format("率 {0}→{1}: {2} サンプル・振れ {3:F4}・{4:F3} Hz", ir, orr, got, amp, hz));
            }

            // 6. 頭 40 バイト
            {
                byte[] h = AHead(1, "a48-128", 123456789012L, 1700000000123L, 1 | (2 << 8), 345);
                Ok(h.Length == 40 && System.Text.Encoding.ASCII.GetString(h, 0, 4) == "KAU1" && BitConverter.ToInt32(h, 4) == 1
                   && System.Text.Encoding.ASCII.GetString(h, 8, 8) == "a48-128 " && BitConverter.ToInt64(h, 16) == 123456789012L
                   && BitConverter.ToInt64(h, 24) == 1700000000123L && BitConverter.ToInt32(h, 32) == 0x201 && BitConverter.ToInt32(h, 36) == 345
                   && System.Text.Encoding.ASCII.GetString(AHead(3, "", 0, 0, -1, 0), 8, 8) == "        " && BitConverter.ToInt32(AHead(3, "", 0, 0, -1, 0), 32) == -1,
                   "頭 40 バイト（KAU1・種類・形を空白で埋める・pos・ms・印・長さ）");
                Ok(FmtOk("p48") && FmtOk("a44-192") && !FmtOk("p32") && !FmtOk("a48-64") && !FmtOk("a48-128x") && !FmtOk(""), "want の形の見分け");
            }

            // 7. AAC の作り手（3 秒の 1kHz・枠の数・大きさ・1 つの入れ物に 1 枠・速さ）
            foreach (var ak in new[] { new[] { 48000, 128 }, new[] { 48000, 96 }, new[] { 44100, 128 }, new[] { 48000, 192 } })
            {
                int rate = ak[0]; uint kb = (uint)ak[1];
                AEnc e = null;
                try
                {
                    e = OpenAac(rate, kb);
                    var fr = new List<byte[]>();
                    short[] blk = new short[FRAME];
                    int total = rate * 3;
                    var sw = Stopwatch.StartNew();
                    for (int i = 0; i < total; i += FRAME)
                    {
                        int n = Math.Min(FRAME, total - i);
                        for (int j = 0; j < n; j++) blk[j] = (short)(8192 * Math.Sin(2 * Math.PI * 1000 * (i + j) / (double)rate));
                        e.Feed(blk, n, fr);
                    }
                    int beforeDrain = fr.Count;
                    e.Drain(fr);
                    double ms = Us(sw) / 1000.0;
                    long bytes = 0; foreach (byte[] f in fr) bytes += f.Length;
                    double avg = fr.Count > 0 ? bytes / (double)fr.Count : 0, want = kb * 125.0 * FRAME / rate;
                    Ok(e.multi == 0 && fr.Count >= total / FRAME && Math.Abs(avg - want) < want * 0.15,
                       string.Format("AAC {0}Hz {1}kbps: 枠 {2}（出す前 {3}）・1 枠 平均 {4:F1} バイト（目安 {5:F1}）・2 枠以上の入れ物 {6}・入れ物の長さ {7}〜{8}・{9:F1} ms で 3 秒・{10}",
                           rate, kb, fr.Count, beforeDrain, avg, want, e.multi, e.minDur, e.maxDur, ms, e.how));
                }
                catch (Exception x) { Ok(false, "AAC " + rate + "Hz " + kb + "kbps: " + x.Message); }
                finally { if (e != null) e.Dispose(); }
            }

            // 8. AAC の流れ（a48-128）: 2 枠ずつ・鳴り終わりで残りを出す・pos は 1 枠 1024・2 回目の鳴りも同じ作り手で
            try
            {
                var log = new List<Rec1>();
                Pipe p = TestPipe(48000, log, T0, "a48-128");
                PushSig(p, i => i < 24000 ? tone48(i) : 0f, 48000, 0, 57600, T0);           // 500ms 鳴って 700ms 無音
                PushSig(p, i => i < 120000 ? tone48(i) : 0f, 48000, 96000, 153600, T0);     // 2000〜2500ms 鳴る
                bool okShape = true; int pk = 0, ones = 0, k1 = 0; long expPos = -1;
                var ends = new List<long>(); var onsets = new List<long>();
                foreach (Rec1 r in log)
                {
                    if (r.kind == 1)
                    {
                        int n = (r.flags >> 8) & 0xFF, sum = n * 2;
                        for (int i = 0; i < n; i++) sum += r.body[i * 2] | (r.body[i * 2 + 1] << 8);
                        if (sum != r.body.Length || n < 1 || n > 2) okShape = false;
                        if ((r.flags & 1) == 1) { k1++; onsets.Add(r.pos); }
                        else if (r.pos != expPos) okShape = false;
                        if (n == 1) ones++;
                        pk++;
                        expPos = r.pos + FRAME * n;
                    }
                    else if (r.kind == 2) { ends.Add(r.pos); if (r.pos != expPos) okShape = false; }
                }
                Ok(okShape && k1 == 2 && ends.Count == 2 && onsets[0] == 0 && onsets[1] == 96000 && ones <= 2,
                   string.Format("a48-128 の流れ: 包み {0}（1 枠の包み {1}）・鳴り始め {2}（pos {3}）・鳴り終わり pos {4}（2 枠ずつ・lens の和＝中身・pos は 1024 ずつ続く）",
                       pk, ones, k1, string.Join(",", onsets), string.Join(",", ends)));
                // 速さ（10 秒の float32 2ch 48k の鳴りっぱなし → モノ → p48＋a48-128）
                Pipe q = TestPipe(48000, new List<Rec1>(), T0, "p48", "a48-128");
                Mix mx = ParseFmt(MkFmt(0xFFFE, 2, 48000, 32, KSDATAFORMAT_SUBTYPE_IEEE_FLOAT, 32));
                float[] st = new float[960], mono = new float[480];
                var sw = Stopwatch.StartNew();
                var cpu0 = Process.GetCurrentProcess().TotalProcessorTime;
                for (int c = 0; c < 1000; c++)
                {
                    for (int i = 0; i < 480; i++) st[i * 2] = st[i * 2 + 1] = tone48(c * 480 + i);
                    fixed (float* sp = st) ToMono((byte*)sp, 480, mx, mono);
                    q.Push(mono, 480, T0 + c * 1e5);
                }
                double cpuMs = (Process.GetCurrentProcess().TotalProcessorTime - cpu0).TotalMilliseconds;
                long n48, naac; q.sent.TryGetValue("p48", out n48); q.sent.TryGetValue("a48-128", out naac);
                foreach (Strm s in q.ss) s.Dispose();
                Ok(n48 == 10000 / PCM_MS && naac > 200, string.Format("速さ: 10 秒の鳴りっぱなし（float32 2ch → p48＋a48-128）を {0:F1} ms（CPU {1:F0} ms＝撮り手 1 本の目安 {2:F2} %）・包み p48 {3}・a48-128 {4}",
                    Us(sw) / 1000.0, cpuMs, cpuMs / 100.0, n48, naac));
                foreach (Strm s in p.ss) s.Dispose();
            }
            catch (Exception x) { Ok(false, "AAC の流れ: " + x.Message); }

            Console.WriteLine(ng == 0 ? "atest ok" : "atest ng " + ng);
            return ng == 0 ? 0 : 1;
        }

        static byte[] MkFmt(int tag, int ch, int rate, int bits, Guid sub, int valid)
        {
            bool ext = tag == 0xFFFE;
            byte[] w = new byte[ext ? 40 : 18];
            int block = ch * bits / 8;
            BitConverter.GetBytes((ushort)tag).CopyTo(w, 0); BitConverter.GetBytes((ushort)ch).CopyTo(w, 2);
            BitConverter.GetBytes(rate).CopyTo(w, 4); BitConverter.GetBytes(rate * block).CopyTo(w, 8);
            BitConverter.GetBytes((ushort)block).CopyTo(w, 12); BitConverter.GetBytes((ushort)bits).CopyTo(w, 14);
            BitConverter.GetBytes((ushort)(ext ? 22 : 0)).CopyTo(w, 16);
            if (ext) { BitConverter.GetBytes((ushort)valid).CopyTo(w, 18); BitConverter.GetBytes(3).CopyTo(w, 20); sub.ToByteArray().CopyTo(w, 24); }
            return w;
        }

        static void PutSample(byte[] raw, int o, Mix m, float v)
        {
            if (m.fl) BitConverter.GetBytes(v).CopyTo(raw, o);
            else if (m.bits == 16) BitConverter.GetBytes((short)Math.Round(v * 32768)).CopyTo(raw, o);
            else if (m.bits == 24) { int x = (int)Math.Round(v * 8388608); raw[o] = (byte)x; raw[o + 1] = (byte)(x >> 8); raw[o + 2] = (byte)(x >> 16); }
            else BitConverter.GetBytes((int)Math.Round(v * 2147483648.0)).CopyTo(raw, o);
        }
    }
}
