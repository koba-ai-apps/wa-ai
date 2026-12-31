//! Windows の Media Foundation の H.264 の戻し（画面共有の動画）。ハード（D3D11・DXVA）とソフトの 2 通り。
//! `mfplat.dll` は実行の時に読み込む（Windows の N 版など、無い PC でもアプリは起動し、静止画に落ちる）。
//! 呼ぶスレッドは 1 本（戻しのスレッド）。失敗は `Err`（中身を記録に出さない）。panic しない（組みは panic=abort）。

use std::ffi::c_void;
use std::mem::ManuallyDrop;
use std::sync::OnceLock;

use windows::Win32::Foundation::HMODULE;
use windows::Win32::Graphics::Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_11_0};
use windows::Win32::Graphics::Direct3D10::ID3D10Multithread;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{HRESULT, Interface, PCSTR, w};

/// 戻してよい画像の 1 辺の上限（サーバーの H.264 は長い辺 2560 まで・16 の倍数に切り上げた分の余り）。
pub const MAX_CODED_SIDE: u32 = 4096;
/// 1 枚の中身の上限（これより大きい物は渡さない）。
pub const MAX_AU_BYTES: usize = 8 << 20;
/// `ProcessOutput` を 1 回の入力で回す上限（壊れた流れで回り続けない）。
const MAX_OUTPUTS: usize = 16;

/// 戻した 1 枚（NV12・呼んでいる間だけ読める）。
pub struct Nv12<'a> {
    /// 明るさの面（`stride * height` 以上）。
    pub y: &'a [u8],
    /// 色の面（交互に U・V・`stride * ceil(height/2)` 以上）。
    pub uv: &'a [u8],
    pub stride: usize,
    /// 見せる大きさ。
    pub width: usize,
    pub height: usize,
    /// 入れた時の番号。
    pub pts: i64,
}

type CreateSampleFn = unsafe extern "system" fn(*mut *mut c_void) -> HRESULT;
type CreateBufferFn = unsafe extern "system" fn(u32, *mut *mut c_void) -> HRESULT;
type CreateTypeFn = unsafe extern "system" fn(*mut *mut c_void) -> HRESULT;
type StartupFn = unsafe extern "system" fn(u32, u32) -> HRESULT;
type ManagerFn = unsafe extern "system" fn(*mut u32, *mut *mut c_void) -> HRESULT;

#[derive(Clone, Copy)]
struct Plat {
    startup: StartupFn,
    sample: CreateSampleFn,
    buffer: CreateBufferFn,
    media_type: CreateTypeFn,
    manager: ManagerFn,
}

/// `mfplat.dll` の口（System32 からだけ読む・1 回だけ）。
fn plat() -> Option<Plat> {
    static PLAT: OnceLock<Option<Plat>> = OnceLock::new();
    *PLAT.get_or_init(|| unsafe {
        let lib: HMODULE = LoadLibraryExW(w!("mfplat.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let proc = |name: &'static [u8]| GetProcAddress(lib, PCSTR(name.as_ptr()));
        Some(Plat {
            startup: std::mem::transmute::<unsafe extern "system" fn() -> isize, StartupFn>(proc(b"MFStartup\0")?),
            sample: std::mem::transmute::<unsafe extern "system" fn() -> isize, CreateSampleFn>(proc(b"MFCreateSample\0")?),
            buffer: std::mem::transmute::<unsafe extern "system" fn() -> isize, CreateBufferFn>(proc(b"MFCreateMemoryBuffer\0")?),
            media_type: std::mem::transmute::<unsafe extern "system" fn() -> isize, CreateTypeFn>(proc(b"MFCreateMediaType\0")?),
            manager: std::mem::transmute::<unsafe extern "system" fn() -> isize, ManagerFn>(proc(b"MFCreateDXGIDeviceManager\0")?),
        })
    })
}

fn say(what: &str, e: windows::core::Error) -> String {
    format!("{what} 0x{:08x}", e.code().0 as u32)
}

/// COM と Media Foundation を始める（呼ぶスレッドで 1 回）。
fn start_platform() -> Result<Plat, String> {
    let p = plat().ok_or("mfplat.dll")?;
    unsafe {
        // 既に別の形で始まっていても（RPC_E_CHANGED_MODE）使える
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        // MF_VERSION・MFSTARTUP_LITE。止めない（プロセスの間使う）
        static STARTED: OnceLock<i32> = OnceLock::new();
        let hr = *STARTED.get_or_init(|| (p.startup)(0x0002_0070, 1).0);
        if hr < 0 {
            return Err(format!("MFStartup 0x{:08x}", hr as u32));
        }
    }
    Ok(p)
}

fn made<T: Interface>(hr: HRESULT, raw: *mut c_void, what: &str) -> Result<T, String> {
    if hr.is_err() || raw.is_null() {
        return Err(format!("{what} 0x{:08x}", hr.0 as u32));
    }
    // 作った物の参照は呼び手が持つ
    Ok(unsafe { T::from_raw(raw) })
}

impl Plat {
    fn new_sample(&self) -> Result<IMFSample, String> {
        let mut raw = std::ptr::null_mut();
        let hr = unsafe { (self.sample)(&mut raw) };
        made(hr, raw, "sample")
    }

    fn new_buffer(&self, len: u32) -> Result<IMFMediaBuffer, String> {
        let mut raw = std::ptr::null_mut();
        let hr = unsafe { (self.buffer)(len, &mut raw) };
        made(hr, raw, "buffer")
    }

    fn new_type(&self) -> Result<IMFMediaType, String> {
        let mut raw = std::ptr::null_mut();
        let hr = unsafe { (self.media_type)(&mut raw) };
        made(hr, raw, "type")
    }
}

/// ハードの戻しに使う D3D11 の物。
struct Gpu {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    manager: IMFDXGIDeviceManager,
    /// 読み出し用の写し（大きさが替わったら作り直す）。
    staging: Option<(ID3D11Texture2D, u32, u32)>,
}

fn open_gpu(p: &Plat) -> Result<Gpu, String> {
    unsafe {
        let (mut device, mut context) = (None, None);
        D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), D3D11_CREATE_DEVICE_VIDEO_SUPPORT | D3D11_CREATE_DEVICE_BGRA_SUPPORT, Some(&[D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_0]), D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))
            .map_err(|e| say("D3D11CreateDevice", e))?;
        let (device, context): (ID3D11Device, ID3D11DeviceContext) = (device.ok_or("device")?, context.ok_or("context")?);
        let multi: ID3D10Multithread = device.cast().map_err(|e| say("multithread", e))?;
        let _ = multi.SetMultithreadProtected(true);
        let (mut token, mut raw) = (0u32, std::ptr::null_mut());
        let hr = (p.manager)(&mut token, &mut raw);
        let manager: IMFDXGIDeviceManager = made(hr, raw, "manager")?;
        manager.ResetDevice(&device, token).map_err(|e| say("ResetDevice", e))?;
        Ok(Gpu { device, context, manager, staging: None })
    }
}

/// 出力の形（`SetOutputType` のたびに読み直す）。
#[derive(Clone, Copy)]
struct Shape {
    /// 作り手の面の高さ（16 の倍数に切り上がる）。
    coded_h: u32,
    /// 見せる大きさ。
    width: u32,
    height: u32,
    stride: u32,
    size: u32,
}

pub struct H264Decoder {
    plat: Plat,
    transform: IMFTransform,
    gpu: Option<Gpu>,
    shape: Option<Shape>,
}

impl Drop for H264Decoder {
    fn drop(&mut self) {
        unsafe {
            let _ = self.transform.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0);
            if self.gpu.is_some() {
                let _ = self.transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, 0);
            }
        }
    }
}

impl H264Decoder {
    /// `hardware`＝DXVA（使えない PC では `Err`）。`width`・`height` は始めの大きさの目安（流れの中の大きさが勝つ）。
    pub fn new(hardware: bool, width: u32, height: u32) -> Result<H264Decoder, String> {
        if !(16..=MAX_CODED_SIDE).contains(&width) || !(16..=MAX_CODED_SIDE).contains(&height) {
            return Err("size".into());
        }
        let plat = start_platform()?;
        unsafe {
            let transform: IMFTransform = CoCreateInstance(&CMSH264DecoderMFT, None, CLSCTX_INPROC_SERVER).map_err(|e| say("decoder", e))?;
            let attrs = transform.GetAttributes().map_err(|e| say("attributes", e))?;
            // 低い遅れ: 入れた画像をすぐ出す（並べ替えの待ちを持たない）
            attrs.SetUINT32(&CODECAPI_AVLowLatencyMode, 1).map_err(|e| say("low latency", e))?;
            let gpu = if hardware {
                if attrs.GetUINT32(&MF_SA_D3D11_AWARE).unwrap_or(0) == 0 {
                    return Err("not d3d11 aware".into());
                }
                let gpu = open_gpu(&plat)?;
                transform.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, gpu.manager.as_raw() as usize).map_err(|e| say("d3d manager", e))?;
                Some(gpu)
            } else {
                None
            };
            let input = plat.new_type()?;
            input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).map_err(|e| say("input type", e))?;
            input.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264).map_err(|e| say("input type", e))?;
            input.SetUINT64(&MF_MT_FRAME_SIZE, (u64::from(width) << 32) | u64::from(height)).map_err(|e| say("input type", e))?;
            input.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32).map_err(|e| say("input type", e))?;
            transform.SetInputType(0, &input, 0).map_err(|e| say("SetInputType", e))?;
            let mut me = H264Decoder { plat, transform, gpu, shape: None };
            me.negotiate()?;
            me.transform.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0).map_err(|e| say("begin", e))?;
            me.transform.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0).map_err(|e| say("start", e))?;
            Ok(me)
        }
    }

    pub fn is_hardware(&self) -> bool {
        self.gpu.is_some()
    }

    /// NV12 の出力の型を選び、大きさを読む。上限より大きければ断る。
    fn negotiate(&mut self) -> Result<(), String> {
        unsafe {
            for i in 0..32 {
                let Ok(t) = self.transform.GetOutputAvailableType(0, i) else { break };
                if t.GetGUID(&MF_MT_SUBTYPE).ok() != Some(MFVideoFormat_NV12) {
                    continue;
                }
                let size = t.GetUINT64(&MF_MT_FRAME_SIZE).map_err(|e| say("frame size", e))?;
                let (coded_w, coded_h) = ((size >> 32) as u32, size as u32);
                if !(16..=MAX_CODED_SIDE).contains(&coded_w) || !(16..=MAX_CODED_SIDE).contains(&coded_h) {
                    return Err("size".into());
                }
                self.transform.SetOutputType(0, &t, 0).map_err(|e| say("SetOutputType", e))?;
                // 見せる範囲（`MFVideoArea`: 左上 (MFOffset×2) の後に幅・高さ）
                let mut area = [0u8; 16];
                let (width, height) = match t.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, &mut area, None) {
                    Ok(()) => (i32::from_le_bytes([area[8], area[9], area[10], area[11]]) as u32, i32::from_le_bytes([area[12], area[13], area[14], area[15]]) as u32),
                    Err(_) => (coded_w, coded_h),
                };
                if width == 0 || height == 0 || width > coded_w || height > coded_h {
                    return Err("aperture".into());
                }
                let stride = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).unwrap_or(coded_w);
                if stride < coded_w || stride > 2 * MAX_CODED_SIDE {
                    return Err("stride".into());
                }
                let info = self.transform.GetOutputStreamInfo(0).map_err(|e| say("stream info", e))?;
                self.shape = Some(Shape { coded_h, width, height, stride, size: info.cbSize });
                return Ok(());
            }
        }
        Err("no NV12".into())
    }

    /// 1 枚（Annex B の 1 こま分）を入れ、出た画像があれば `out` に渡す。`want`＝偽なら出た画像は読み出さずに捨てる
    /// （続きの画像のために戻すだけ）。返り値＝出た枚数。
    pub fn decode(&mut self, data: &[u8], pts: i64, want: bool, out: &mut dyn FnMut(Nv12<'_>)) -> Result<usize, String> {
        if data.is_empty() || data.len() > MAX_AU_BYTES {
            return Err("length".into());
        }
        let buffer = self.plat.new_buffer(data.len() as u32)?;
        let sample = self.plat.new_sample()?;
        unsafe {
            let mut p = std::ptr::null_mut();
            buffer.Lock(&mut p, None, None).map_err(|e| say("lock", e))?;
            if p.is_null() {
                return Err("lock".into());
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            buffer.Unlock().map_err(|e| say("unlock", e))?;
            buffer.SetCurrentLength(data.len() as u32).map_err(|e| say("length", e))?;
            sample.AddBuffer(&buffer).map_err(|e| say("add", e))?;
            sample.SetSampleTime(pts).map_err(|e| say("time", e))?;
        }
        let mut count = 0;
        if let Err(e) = unsafe { self.transform.ProcessInput(0, &sample, 0) } {
            if e.code() != MF_E_NOTACCEPTING {
                return Err(say("input", e));
            }
            // 出し切ってから入れ直す
            count += self.drain(want, out)?;
            unsafe { self.transform.ProcessInput(0, &sample, 0) }.map_err(|e| say("input", e))?;
        }
        count += self.drain(want, out)?;
        Ok(count)
    }

    fn drain(&mut self, want: bool, out: &mut dyn FnMut(Nv12<'_>)) -> Result<usize, String> {
        let mut count = 0;
        for _ in 0..MAX_OUTPUTS {
            let shape = self.shape.ok_or("no type")?;
            // ハードの作り手は自分で入れ物を出す
            let mine = if self.gpu.is_some() {
                None
            } else {
                let sample = self.plat.new_sample()?;
                let buffer = self.plat.new_buffer(shape.size.max(shape.stride.saturating_mul(shape.coded_h) / 2 * 3))?;
                unsafe { sample.AddBuffer(&buffer) }.map_err(|e| say("add", e))?;
                Some(sample)
            };
            let mut buffers = [MFT_OUTPUT_DATA_BUFFER { dwStreamID: 0, pSample: ManuallyDrop::new(mine), dwStatus: 0, pEvents: ManuallyDrop::new(None) }];
            let mut status = 0;
            let result = unsafe { self.transform.ProcessOutput(0, &mut buffers, &mut status) };
            let [b] = buffers;
            let sample = ManuallyDrop::into_inner(b.pSample);
            drop(ManuallyDrop::into_inner(b.pEvents));
            match result {
                Ok(()) => {}
                Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => return Ok(count),
                Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                    self.negotiate()?;
                    continue;
                }
                Err(e) => return Err(say("output", e)),
            }
            let Some(sample) = sample else { return Err("no sample".into()) };
            count += 1;
            if want {
                let shape = self.shape.ok_or("no type")?;
                self.read(&sample, shape, out)?;
            }
        }
        Err("too many outputs".into())
    }

    /// 出た 1 枚を読み出して `out` に渡す。
    fn read(&mut self, sample: &IMFSample, shape: Shape, out: &mut dyn FnMut(Nv12<'_>)) -> Result<(), String> {
        let pts = unsafe { sample.GetSampleTime() }.map_err(|e| say("time", e))?;
        let buffer = unsafe { sample.GetBufferByIndex(0) }.map_err(|e| say("buffer", e))?;
        let (width, height) = (shape.width as usize, shape.height as usize);
        let mut give = |base: *const u8, len: usize, stride: usize, rows: usize| -> Result<(), String> {
            let luma = stride.checked_mul(rows).ok_or("size")?;
            let chroma = stride.checked_mul(height.div_ceil(2)).ok_or("size")?;
            if base.is_null() || stride < width || rows < height || luma.checked_add(chroma).is_none_or(|n| n > len) {
                return Err("short".into());
            }
            // 長さは上で確かめた
            let (y, uv) = unsafe { (std::slice::from_raw_parts(base, luma), std::slice::from_raw_parts(base.add(luma), chroma)) };
            out(Nv12 { y, uv, stride, width, height, pts });
            Ok(())
        };
        match &mut self.gpu {
            Some(gpu) => unsafe {
                let dxgi: IMFDXGIBuffer = buffer.cast().map_err(|e| say("dxgi buffer", e))?;
                let mut raw = std::ptr::null_mut();
                dxgi.GetResource(&ID3D11Texture2D::IID, &mut raw).map_err(|e| say("texture", e))?;
                if raw.is_null() {
                    return Err("texture".into());
                }
                let texture = ID3D11Texture2D::from_raw(raw);
                let index = dxgi.GetSubresourceIndex().map_err(|e| say("index", e))?;
                let mut desc = D3D11_TEXTURE2D_DESC::default();
                texture.GetDesc(&mut desc);
                if desc.Width > MAX_CODED_SIDE || desc.Height > MAX_CODED_SIDE {
                    return Err("size".into());
                }
                if gpu.staging.as_ref().is_none_or(|(_, w, h)| (*w, *h) != (desc.Width, desc.Height)) {
                    let want = D3D11_TEXTURE2D_DESC { MipLevels: 1, ArraySize: 1, Usage: D3D11_USAGE_STAGING, BindFlags: 0, CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32, MiscFlags: 0, ..desc };
                    let mut made = None;
                    gpu.device.CreateTexture2D(&want, None, Some(&mut made)).map_err(|e| say("staging", e))?;
                    gpu.staging = Some((made.ok_or("staging")?, desc.Width, desc.Height));
                }
                let (staging, _, rows) = gpu.staging.as_ref().ok_or("staging")?;
                gpu.context.CopySubresourceRegion(staging, 0, 0, 0, 0, &texture, index, None);
                let mut map = D3D11_MAPPED_SUBRESOURCE::default();
                gpu.context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut map)).map_err(|e| say("map", e))?;
                let (stride, rows) = (map.RowPitch as usize, *rows as usize);
                let r = give(map.pData as *const u8, stride * rows + stride * rows.div_ceil(2), stride, rows);
                gpu.context.Unmap(staging, 0);
                r
            },
            // 入れ物はこちらで渡した詰めた 1 本
            None => unsafe {
                let (mut p, mut len) = (std::ptr::null_mut(), 0u32);
                buffer.Lock(&mut p, None, Some(&mut len)).map_err(|e| say("lock", e))?;
                let r = give(p, len as usize, shape.stride as usize, shape.coded_h as usize);
                let _ = buffer.Unlock();
                r
            },
        }
    }
}

/// 動画を戻せる PC か（Media Foundation の戻しを 1 回開いてみる）。
pub fn probe() -> bool {
    H264Decoder::new(false, 1280, 720).is_ok()
}
