//! Windows x64 JPEG subset of the Intel oneVPL 2.15 C ABI.
//! Derived from mfxdefs.h, mfxcommon.h, mfxstructures.h and mfxjpeg.h.
//! Copyright (c) 2020 Intel Corporation. See INTEL-LICENSE.

use std::ffi::c_void;
use std::mem::{align_of, offset_of, size_of};

pub type Handle = *mut c_void;
pub type Status = i32;

pub const OK: Status = 0;
pub const DEVICE_BUSY: Status = 2;
pub const INCOMPATIBLE_VIDEO_PARAM: Status = 5;
pub const NOT_FOUND: Status = -9;
pub const HARDWARE: u32 = 2;
pub const INTEL_VENDOR_ID: u32 = 0x8086;
pub const JPEG: u32 = u32::from_le_bytes(*b"JPEG");
pub const NV12: u32 = u32::from_le_bytes(*b"NV12");
pub const VERSION_1_1: u16 = 0x0101;
pub const U32_VARIANT: i32 = 5;
pub const PROGRESSIVE: u16 = 1;
pub const YUV420: u16 = 1;
pub const JPEG_BASELINE: u16 = 1;
pub const INTERLEAVED_SCAN: u16 = 1;
pub const INPUT_SYSTEM_MEMORY: u16 = 2;
pub const FRAME_SYSTEM_MEMORY: u16 = 0x0040;

// Unused union alternatives and reserved fields occupy the original C storage.
#[repr(C)]
pub struct Variant {
    pub version: u16,
    pub kind: i32,
    pub value: u64,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct FrameInfo {
    pub reserved_and_channel_id: [u16; 9],
    pub bit_depth_luma: u16,
    pub bit_depth_chroma: u16,
    pub shift: u16,
    pub frame_id: [u32; 2],
    pub fourcc: u32,
    pub width: u16,
    pub height: u16,
    pub crop_x: u16,
    pub crop_y: u16,
    pub crop_w: u16,
    pub crop_h: u16,
    pub rate_n: u32,
    pub rate_d: u32,
    pub reserved: u16,
    pub aspect_w: u16,
    pub aspect_h: u16,
    pub picture_structure: u16,
    pub chroma: u16,
    pub reserved_end: u16,
}

#[repr(C)]
pub struct VideoParam {
    pub reserved: [u32; 3],
    pub reserved_before_depth: u16,
    pub async_depth: u16,
    pub reserved_before_info: [u32; 8],
    pub info: FrameInfo,
    pub codec: u32,
    pub codec_profile: u16,
    pub codec_level: u16,
    pub num_thread: u16,
    pub interleaved: u16,
    pub quality: u16,
    pub restart_interval: u16,
    pub reserved_union: [u16; 26],
    pub protected: u16,
    pub io_pattern: u16,
    pub ext_params: Handle,
    pub num_ext_params: u16,
    pub reserved_end: u16,
}

impl Default for VideoParam {
    fn default() -> Self {
        // SAFETY: zero is valid for every C integer and nullable pointer here.
        unsafe { std::mem::zeroed() }
    }
}

#[repr(C)]
#[derive(Default)]
pub struct FrameData {
    pub ext_params: Handle,
    pub num_ext_params: u16,
    pub reserved: [u16; 9],
    pub mem_type: u16,
    pub pitch_high: u16,
    pub timestamp: u64,
    pub frame_order: u32,
    pub locked: u16,
    pub pitch: u16,
    pub y: *mut u8,
    pub uv: *mut u8,
    pub v: *mut u8,
    pub alpha: *mut u8,
    pub mem_id: Handle,
    pub corrupted: u16,
    pub flags: u16,
}

#[repr(C)]
#[derive(Default)]
pub struct Surface {
    pub frame_interface: Handle,
    pub version: u16,
    pub reserved: [u16; 3],
    pub info: FrameInfo,
    pub data: FrameData,
}

#[repr(C)]
#[derive(Default)]
pub struct Bitstream {
    pub reserved: [u64; 3],
    pub decode_timestamp: i64,
    pub timestamp: u64,
    pub data: *mut u8,
    pub offset: u32,
    pub length: u32,
    pub max_length: u32,
    pub picture_structure: u16,
    pub frame_type: u16,
    pub flags: u16,
    pub reserved_end: u16,
}

// Checked against bindgen's Clang layouts targeting x86_64-pc-windows-msvc.
const _: () = {
    assert!(size_of::<Variant>() == 16 && align_of::<Variant>() == 8);
    assert!(offset_of!(Variant, value) == 8);
    assert!(size_of::<FrameInfo>() == 68 && align_of::<FrameInfo>() == 4);
    assert!(offset_of!(FrameInfo, fourcc) == 32 && offset_of!(FrameInfo, crop_w) == 44);
    assert!(size_of::<VideoParam>() == 208 && align_of::<VideoParam>() == 8);
    assert!(offset_of!(VideoParam, info) == 48 && offset_of!(VideoParam, codec) == 116);
    assert!(offset_of!(VideoParam, interleaved) == 126 && offset_of!(VideoParam, quality) == 128);
    assert!(offset_of!(VideoParam, io_pattern) == 186);
    assert!(size_of::<FrameData>() == 96 && align_of::<FrameData>() == 8);
    assert!(offset_of!(FrameData, pitch) == 46 && offset_of!(FrameData, uv) == 56);
    assert!(size_of::<Surface>() == 184 && align_of::<Surface>() == 8);
    assert!(offset_of!(Surface, info) == 16 && offset_of!(Surface, data) == 88);
    assert!(size_of::<Bitstream>() == 72 && align_of::<Bitstream>() == 8);
    assert!(offset_of!(Bitstream, data) == 40 && offset_of!(Bitstream, max_length) == 56);
};
