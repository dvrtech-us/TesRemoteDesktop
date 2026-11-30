//! Desktop JPEG encoding and software fallback.

use crate::decisions::stream::{fit_frame, JpegEncoder, JpegSettings};
use crate::platform::Grab;
use crate::state::App;

#[cfg(all(windows, target_arch = "x86_64"))]
mod quicksync;

pub const QUICK_SYNC_SUPPORTED: bool = cfg!(all(windows, target_arch = "x86_64"));

/// Owned by the capture thread. Encoder failure never changes the capture backend.
#[derive(Default)]
pub(crate) struct DesktopEncoder {
    last_settings: Option<JpegSettings>,
    #[cfg(all(windows, target_arch = "x86_64"))]
    quick_sync: Option<quicksync::Encoder>,
    #[cfg(all(windows, target_arch = "x86_64"))]
    retry_at: Option<std::time::Instant>,
}

impl DesktopEncoder {
    pub fn reset(&mut self, app: &App) {
        *self = Self::default();
        app.inner
            .jpeg
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .active = None;
    }

    pub fn needs_frame(&self, settings: JpegSettings, pending: bool) -> bool {
        if pending || self.last_settings != Some(settings) {
            return true;
        }
        #[cfg(all(windows, target_arch = "x86_64"))]
        if self
            .retry_at
            .is_some_and(|time| std::time::Instant::now() >= time)
        {
            return true;
        }
        false
    }

    pub fn encode(
        &mut self,
        app: &App,
        frame: &Grab,
        height: i32,
        settings: JpegSettings,
    ) -> Result<Vec<u8>, String> {
        if self.last_settings != Some(settings) {
            *self = Self::default();
            self.last_settings = Some(settings);
        }
        let (width, height) = fit_frame(frame.width, frame.height, height);
        let (jpeg, active) = self.encode_frame(app, frame, width, height, settings)?;
        let mut state = app.inner.jpeg.lock().unwrap_or_else(|err| err.into_inner());
        if state.settings == settings {
            state.active = Some(active);
        }
        Ok(jpeg)
    }

    fn encode_frame(
        &mut self,
        _app: &App,
        frame: &Grab,
        width: i32,
        height: i32,
        settings: JpegSettings,
    ) -> Result<(Vec<u8>, JpegEncoder), String> {
        #[cfg(all(windows, target_arch = "x86_64"))]
        if settings.encoder == JpegEncoder::QuickSync
            && self
                .retry_at
                .is_none_or(|time| std::time::Instant::now() >= time)
        {
            let result =
                quicksync::encode(&mut self.quick_sync, frame, width, height, settings.quality);
            match result {
                Ok(jpeg) => {
                    self.retry_at = None;
                    return Ok((jpeg, JpegEncoder::QuickSync));
                }
                Err(error) => {
                    self.quick_sync = None;
                    self.retry_at =
                        Some(std::time::Instant::now() + std::time::Duration::from_secs(30));
                    _app.log(
                        "warn",
                        &format!("[JPEG] Quick Sync unavailable: {error}. Using software."),
                    );
                }
            }
        }
        encode_bgra_jpeg(
            &frame.bgra,
            frame.width,
            frame.height,
            width,
            height,
            settings.quality,
        )
        .map(|jpeg| (jpeg, JpegEncoder::Software))
    }
}

pub fn encode_bgra_jpeg(
    bgra: &[u8],
    src_w: i32,
    src_h: i32,
    out_w: i32,
    out_h: i32,
    quality: u8,
) -> Result<Vec<u8>, String> {
    if src_w <= 0 || src_h <= 0 || out_w <= 0 || out_h <= 0 {
        return Err("bad frame size".into());
    }
    let need = (src_w as usize)
        .saturating_mul(src_h as usize)
        .saturating_mul(4);
    if bgra.len() < need {
        return Err("short frame".into());
    }
    let rgb = scale_to_rgb(bgra, src_w, src_h, out_w, out_h);
    let mut out = Vec::new();
    let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
    encoder
        .encode(
            &rgb,
            out_w as u32,
            out_h as u32,
            image::ExtendedColorType::Rgb8,
        )
        .map_err(|e| e.to_string())?;
    Ok(out)
}

fn scale_to_rgb(bgra: &[u8], src_w: i32, src_h: i32, out_w: i32, out_h: i32) -> Vec<u8> {
    let mut rgb = vec![0u8; (out_w as usize) * (out_h as usize) * 3];
    for y in 0..out_h {
        let sy = ((y as i64) * (src_h as i64) / (out_h as i64)).min(src_h as i64 - 1) as i32;
        for x in 0..out_w {
            let sx = ((x as i64) * (src_w as i64) / (out_w as i64)).min(src_w as i64 - 1) as i32;
            let si = ((sy as usize) * (src_w as usize) + (sx as usize)) * 4;
            let di = ((y as usize) * (out_w as usize) + (x as usize)) * 3;
            rgb[di] = bgra[si + 2];
            rgb[di + 1] = bgra[si + 1];
            rgb[di + 2] = bgra[si];
        }
    }
    rgb
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn software_encoder_applies_jpeg_quality_at_the_requested_size() {
        let frame: Vec<u8> = (0..64 * 64 * 4)
            .map(|i| ((i * i + i * 13) % 251) as u8)
            .collect();
        let low = encode_bgra_jpeg(&frame, 64, 64, 49, 37, 1).unwrap();
        let high = encode_bgra_jpeg(&frame, 64, 64, 49, 37, 100).unwrap();
        assert!(low.len() < high.len());
        for jpeg in [low, high] {
            let decoded =
                image::load_from_memory_with_format(&jpeg, image::ImageFormat::Jpeg).unwrap();
            assert_eq!((decoded.width(), decoded.height()), (49, 37));
        }
    }

    #[test]
    fn a_still_frame_needs_encoding_after_quality_or_encoder_changes() {
        let initial = JpegSettings {
            encoder: JpegEncoder::Software,
            quality: 60,
        };
        let encoder = DesktopEncoder {
            last_settings: Some(initial),
            ..DesktopEncoder::default()
        };
        assert!(!encoder.needs_frame(initial, false));
        assert!(encoder.needs_frame(initial, true));
        assert!(encoder.needs_frame(
            JpegSettings {
                quality: 61,
                ..initial
            },
            false
        ));
        assert!(encoder.needs_frame(
            JpegSettings {
                encoder: JpegEncoder::QuickSync,
                ..initial
            },
            false
        ));
    }
}
