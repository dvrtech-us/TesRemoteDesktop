//! Optional hardware JPEG encoding with the oneVPL dispatcher on Windows x64.
mod abi;

use std::ffi::CStr;
use std::ptr;
use std::thread;
use std::time::Duration;

use windows::core::{w, PCSTR};
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS,
};

use crate::decisions::stream::STREAM_FPS;
use crate::platform::Grab;

use self::abi::{Bitstream, FrameInfo, Handle, Status, Surface, Variant, VideoParam};

const SYNC_WAIT_MS: u32 = 100;

struct Library(HMODULE);

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: owns one successful LoadLibraryExW call.
        let _ = unsafe { FreeLibrary(self.0) };
    }
}

struct Api {
    _library: Library,
    load: unsafe extern "C" fn() -> Handle,
    unload: unsafe extern "C" fn(Handle),
    create_config: unsafe extern "C" fn(Handle) -> Handle,
    set_filter: unsafe extern "C" fn(Handle, *const u8, Variant) -> Status,
    create_session: unsafe extern "C" fn(Handle, u32, *mut Handle) -> Status,
    close_session: unsafe extern "C" fn(Handle) -> Status,
    query: unsafe extern "C" fn(Handle, *mut VideoParam, *mut VideoParam) -> Status,
    init: unsafe extern "C" fn(Handle, *mut VideoParam) -> Status,
    close_encoder: unsafe extern "C" fn(Handle) -> Status,
    encode:
        unsafe extern "C" fn(Handle, Handle, *mut Surface, *mut Bitstream, *mut Handle) -> Status,
    sync: unsafe extern "C" fn(Handle, Handle, u32) -> Status,
}

impl Api {
    fn load() -> Result<Self, String> {
        // SAFETY: load the optional dispatcher from Windows' default safe DLL
        // directories, including the executable directory and System32.
        let library = Library(
            unsafe { LoadLibraryExW(w!("libvpl.dll"), None, LOAD_LIBRARY_SEARCH_DEFAULT_DIRS) }
                .map_err(|err| format!("could not load libvpl.dll ({err})"))?,
        );
        macro_rules! symbol {
            ($name:literal) => {{
                let name = concat!($name, "\0");
                // SAFETY: the DLL remains loaded alongside these pointers. Each
                // function type above matches its declaration in the oneVPL headers.
                unsafe {
                    let raw = GetProcAddress(library.0, PCSTR(name.as_ptr()))
                        .ok_or_else(|| format!("libvpl.dll is missing {}", $name))?;
                    std::mem::transmute(raw)
                }
            }};
        }
        Ok(Self {
            load: symbol!("MFXLoad"),
            unload: symbol!("MFXUnload"),
            create_config: symbol!("MFXCreateConfig"),
            set_filter: symbol!("MFXSetConfigFilterProperty"),
            create_session: symbol!("MFXCreateSession"),
            close_session: symbol!("MFXClose"),
            query: symbol!("MFXVideoENCODE_Query"),
            init: symbol!("MFXVideoENCODE_Init"),
            close_encoder: symbol!("MFXVideoENCODE_Close"),
            encode: symbol!("MFXVideoENCODE_EncodeFrameAsync"),
            sync: symbol!("MFXVideoCORE_SyncOperation"),
            _library: library,
        })
    }
}

struct Dispatcher {
    api: Api,
    loader: Handle,
}

impl Dispatcher {
    fn open() -> Result<Self, String> {
        let api = Api::load()?;
        // SAFETY: pointers come from a loaded oneVPL dispatcher.
        let loader = unsafe { (api.load)() };
        if loader.is_null() {
            return Err("MFXLoad failed".into());
        }
        let dispatcher = Self { api, loader };
        dispatcher.filter(c"mfxImplDescription.Impl", abi::HARDWARE)?;
        dispatcher.filter(c"mfxImplDescription.VendorID", abi::INTEL_VENDOR_ID)?;
        dispatcher.filter(
            c"mfxImplDescription.mfxEncoderDescription.encoder.CodecID",
            abi::JPEG,
        )?;
        Ok(dispatcher)
    }

    fn filter(&self, name: &CStr, value: u32) -> Result<(), String> {
        // SAFETY: loader is live. Each config is owned by that loader.
        let config = unsafe { (self.api.create_config)(self.loader) };
        if config.is_null() {
            return Err("MFXCreateConfig failed".into());
        }
        let value = Variant {
            version: abi::VERSION_1_1,
            kind: abi::U32_VARIANT,
            value: u64::from(value),
        };
        check("MFXSetConfigFilterProperty", unsafe {
            (self.api.set_filter)(config, name.as_ptr().cast(), value)
        })
    }
}

impl Drop for Dispatcher {
    fn drop(&mut self) {
        // SAFETY: this is the matching release for MFXLoad.
        unsafe { (self.api.unload)(self.loader) };
    }
}

struct Session {
    dispatcher: Dispatcher,
    handle: Handle,
    initialized: bool,
}

impl Session {
    fn open(info: FrameInfo, quality: u8) -> Result<Self, String> {
        let dispatcher = Dispatcher::open()?;
        let mut candidate = Self {
            dispatcher,
            handle: ptr::null_mut(),
            initialized: false,
        };
        let mut last_error = String::from("no oneVPL hardware JPEG implementation");
        // Drivers can expose multiple Intel adapters. Try the next one if the
        // first exposes JPEG but cannot encode this frame format.
        for index in 0..16 {
            let status = unsafe {
                (candidate.dispatcher.api.create_session)(
                    candidate.dispatcher.loader,
                    index,
                    &mut candidate.handle,
                )
            };
            if status == abi::NOT_FOUND {
                break;
            }
            let result =
                check("MFXCreateSession", status).and_then(|()| candidate.init(info, quality));
            match result {
                Ok(()) => return Ok(candidate),
                Err(error) => {
                    last_error = error;
                    candidate.close();
                }
            }
        }
        Err(last_error)
    }

    fn init(&mut self, info: FrameInfo, quality: u8) -> Result<(), String> {
        if self.handle.is_null() {
            return Err("MFXCreateSession returned no session".into());
        }
        let mut requested = VideoParam {
            async_depth: 1,
            info,
            codec: abi::JPEG,
            codec_profile: abi::JPEG_BASELINE,
            interleaved: abi::INTERLEAVED_SCAN,
            quality: u16::from(quality),
            io_pattern: abi::INPUT_SYSTEM_MEMORY,
            ..VideoParam::default()
        };
        // SAFETY: the live session accepts oneVPL's documented in-place query.
        let params = &raw mut requested;
        let status = unsafe { (self.dispatcher.api.query)(self.handle, params, params) };
        if status != abi::INCOMPATIBLE_VIDEO_PARAM {
            check("MFXVideoENCODE_Query", status)?;
        }
        if requested.codec != abi::JPEG
            || requested.info.fourcc != abi::NV12
            || requested.info.chroma != abi::YUV420
            || requested.info.width != info.width
            || requested.info.height != info.height
            || requested.info.crop_w != info.crop_w
            || requested.info.crop_h != info.crop_h
            || requested.info.crop_x != 0
            || requested.info.crop_y != 0
            || requested.quality != u16::from(quality)
            || requested.io_pattern != abi::INPUT_SYSTEM_MEMORY
        {
            return Err("the Intel driver changed the requested JPEG settings".into());
        }
        check("MFXVideoENCODE_Init", unsafe {
            (self.dispatcher.api.init)(self.handle, &mut requested)
        })?;
        self.initialized = true;
        Ok(())
    }

    fn close(&mut self) {
        // SAFETY: components close before their session and before buffers or
        // the dispatcher are freed.
        unsafe {
            if self.initialized {
                (self.dispatcher.api.close_encoder)(self.handle);
                self.initialized = false;
            }
            if !self.handle.is_null() {
                (self.dispatcher.api.close_session)(self.handle);
                self.handle = ptr::null_mut();
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.close();
    }
}

pub(super) struct Encoder {
    // Close the session before dropping memory potentially locked by the runtime.
    session: Session,
    surface: Box<Surface>,
    bitstream: Box<Bitstream>,
    nv12: AlignedBuffer,
    output: AlignedBuffer,
    checked_dimensions: bool,
}

impl Encoder {
    fn new(width: i32, height: i32, quality: u8) -> Result<Self, String> {
        if width < 2 || height < 2 || width % 2 != 0 || height % 2 != 0 {
            return Err("Quick Sync NV12 needs even frame dimensions".into());
        }
        let padded = |size: i32| {
            u16::try_from((size as u32).next_multiple_of(16))
                .map_err(|_| String::from("frame dimensions exceed oneVPL limits"))
        };
        let info = FrameInfo {
            bit_depth_luma: 8,
            bit_depth_chroma: 8,
            fourcc: abi::NV12,
            width: padded(width)?,
            height: padded(height)?,
            crop_w: width as u16,
            crop_h: height as u16,
            rate_n: STREAM_FPS,
            rate_d: 1,
            picture_structure: abi::PROGRESSIVE,
            chroma: abi::YUV420,
            ..FrameInfo::default()
        };
        let session = Session::open(info, quality)?;
        let pixels = usize::from(info.width) * usize::from(info.height);
        let nv12 = AlignedBuffer::new(pixels + pixels / 2, 16);
        let mut surface = Box::new(Surface {
            version: abi::VERSION_1_1,
            info,
            ..Surface::default()
        });
        surface.data.mem_type = abi::FRAME_SYSTEM_MEMORY;
        surface.data.pitch = info.width;
        let output = AlignedBuffer::new(pixels * 3 + 64 * 1024, 32);
        let bitstream = Box::new(Bitstream {
            max_length: output.len as u32,
            ..Bitstream::default()
        });
        Ok(Self {
            session,
            surface,
            bitstream,
            nv12,
            output,
            checked_dimensions: false,
        })
    }

    fn encode_frame(&mut self, frame: &Grab) -> Result<Vec<u8>, String> {
        if self.surface.data.locked != 0 {
            return Err("oneVPL did not release the previous input frame".into());
        }
        let info = self.surface.info;
        let nv12 = self.nv12.as_mut_slice();
        fill_nv12(frame, info, nv12)?;
        let (y, uv) = nv12.split_at_mut(usize::from(info.width) * usize::from(info.height));
        self.surface.data.y = y.as_mut_ptr();
        self.surface.data.uv = uv.as_mut_ptr();
        self.bitstream.data = self.output.as_mut_slice().as_mut_ptr();
        self.bitstream.offset = 0;
        self.bitstream.length = 0;
        let mut sync_point = ptr::null_mut();
        let api = &self.session.dispatcher.api;
        // SAFETY: the boxed frame and bitstream and their backing allocations
        // remain live through synchronization or session teardown.
        let mut submit = || unsafe {
            (api.encode)(
                self.session.handle,
                ptr::null_mut(),
                &mut *self.surface,
                &mut *self.bitstream,
                &mut sync_point,
            )
        };
        let mut status = submit();
        if status == abi::DEVICE_BUSY {
            thread::sleep(Duration::from_millis(2));
            status = submit();
        }
        check("MFXVideoENCODE_EncodeFrameAsync", status)?;
        if sync_point.is_null() {
            return Err("oneVPL returned no JPEG completion point".into());
        }
        check("MFXVideoCORE_SyncOperation", unsafe {
            (api.sync)(self.session.handle, sync_point, SYNC_WAIT_MS)
        })?;
        let start = self.bitstream.offset as usize;
        let end = start
            .checked_add(self.bitstream.length as usize)
            .ok_or_else(|| String::from("invalid oneVPL JPEG length"))?;
        let jpeg = self
            .output
            .as_slice()
            .get(start..end)
            .filter(|data| data.starts_with(&[0xFF, 0xD8]) && data.ends_with(&[0xFF, 0xD9]))
            .ok_or_else(|| String::from("oneVPL returned an incomplete JPEG"))?;
        if !self.checked_dimensions {
            let info = self.surface.info;
            let reader = image::ImageReader::with_format(
                std::io::Cursor::new(jpeg),
                image::ImageFormat::Jpeg,
            );
            let dimensions = reader
                .into_dimensions()
                .map_err(|error| error.to_string())?;
            if dimensions != (u32::from(info.crop_w), u32::from(info.crop_h)) {
                return Err("oneVPL JPEG dimensions do not match the stream dimensions".into());
            }
            self.checked_dimensions = true;
        }
        Ok(jpeg.to_vec())
    }
}

pub(super) fn encode(
    encoder: &mut Option<Encoder>,
    frame: &Grab,
    width: i32,
    height: i32,
    quality: u8,
) -> Result<Vec<u8>, String> {
    if encoder.as_ref().is_none_or(|encoder| {
        i32::from(encoder.surface.info.crop_w) != width
            || i32::from(encoder.surface.info.crop_h) != height
    }) {
        // Close the previous session before querying another at the new size.
        *encoder = None;
        *encoder = Some(Encoder::new(width, height, quality)?);
    }
    encoder
        .as_mut()
        .expect("oneVPL encoder was initialized")
        .encode_frame(frame)
}

fn check(operation: &str, status: Status) -> Result<(), String> {
    if status == abi::OK {
        Ok(())
    } else {
        Err(format!("{operation} returned {status}"))
    }
}

/// oneVPL requires 16-byte-aligned frame planes and a 32-byte-aligned bitstream.
struct AlignedBuffer {
    storage: Vec<u8>,
    offset: usize,
    len: usize,
}

impl AlignedBuffer {
    fn new(len: usize, alignment: usize) -> Self {
        let storage = vec![0u8; len + alignment - 1];
        let offset = storage.as_ptr().align_offset(alignment);
        Self {
            storage,
            offset,
            len,
        }
    }

    fn as_slice(&self) -> &[u8] {
        &self.storage[self.offset..self.offset + self.len]
    }

    fn as_mut_slice(&mut self) -> &mut [u8] {
        &mut self.storage[self.offset..self.offset + self.len]
    }
}

fn fill_nv12(frame: &Grab, info: FrameInfo, nv12: &mut [u8]) -> Result<(), String> {
    let (src_w, src_h) = (frame.width as usize, frame.height as usize);
    if frame.width <= 0
        || frame.height <= 0
        || frame.bgra.len() < src_w.saturating_mul(src_h).saturating_mul(4)
    {
        return Err("invalid captured BGRA frame".into());
    }
    let (width, height) = (usize::from(info.crop_w), usize::from(info.crop_h));
    let (pitch, padded_height) = (usize::from(info.width), usize::from(info.height));
    let (luma, chroma) = nv12.split_at_mut(pitch * padded_height);
    // Full-range JPEG YCbCr. One UV pair is averaged from each 2x2 block.
    // Repeat edge pixels in the alignment padding so it cannot bleed into the crop.
    for y in (0..padded_height).step_by(2) {
        let src_top = y.min(height - 1) * src_h / height * src_w * 4;
        let src_bottom = (y + 1).min(height - 1) * src_h / height * src_w * 4;
        let uv_row = y / 2 * pitch;
        for x in (0..pitch).step_by(2) {
            let src_left = x.min(width - 1) * src_w / width * 4;
            let src_right = (x + 1).min(width - 1) * src_w / width * 4;
            let mut cb = 0;
            let mut cr = 0;
            for (row, src_row) in [(y, src_top), (y + 1, src_bottom)] {
                for (col, src_col) in [(x, src_left), (x + 1, src_right)] {
                    let i = src_row + src_col;
                    let b = i32::from(frame.bgra[i]);
                    let g = i32::from(frame.bgra[i + 1]);
                    let r = i32::from(frame.bgra[i + 2]);
                    luma[row * pitch + col] = ((77 * r + 150 * g + 29 * b + 128) >> 8) as u8;
                    cb += -43 * r - 85 * g + 128 * b;
                    cr += 128 * r - 107 * g - 21 * b;
                }
            }
            chroma[uv_row + x] = (128 + ((cb + 512) >> 10)).clamp(0, 255) as u8;
            chroma[uv_row + x + 1] = (128 + ((cr + 512) >> 10)).clamp(0, 255) as u8;
        }
    }
    Ok(())
}
