//! Pictures the engine can't read (WebP: EtternaOnline avatars) as PNG.

use std::ffi::{c_char, CStr};
use std::fs::File;
use std::io::{BufReader, BufWriter};

fn webp_to_png(src: &str, dst: &str) -> Result<(), String> {
    let file = File::open(src).map_err(|e| format!("{src}: {e}"))?;
    let mut decoder =
        image_webp::WebPDecoder::new(BufReader::new(file)).map_err(|e| e.to_string())?;
    let (width, height) = decoder.dimensions();
    let alpha = decoder.has_alpha();
    let size = decoder
        .output_buffer_size()
        .ok_or_else(|| "picture too large".to_string())?;
    let mut pixels = vec![0u8; size];
    // animated pictures: the first frame
    decoder.read_image(&mut pixels).map_err(|e| e.to_string())?;

    let out = File::create(dst).map_err(|e| format!("{dst}: {e}"))?;
    let mut encoder = png::Encoder::new(BufWriter::new(out), width, height);
    encoder.set_color(if alpha { png::ColorType::Rgba } else { png::ColorType::Rgb });
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|e| e.to_string())?;
    writer.write_image_data(&pixels).map_err(|e| e.to_string())?;
    writer.finish().map_err(|e| e.to_string())?;
    Ok(())
}

/// Converts the WebP picture `src` to the PNG `dst` (both UTF-8 OS paths).
/// Returns 1 on success, 0 otherwise.
///
/// # Safety
/// `src` and `dst` must be NUL-terminated strings.
#[no_mangle]
pub unsafe extern "C" fn comp_image_to_png(src: *const c_char, dst: *const c_char) -> i32 {
    if src.is_null() || dst.is_null() {
        return 0;
    }
    let (Ok(src), Ok(dst)) = (CStr::from_ptr(src).to_str(), CStr::from_ptr(dst).to_str()) else {
        return 0;
    };
    match std::panic::catch_unwind(|| webp_to_png(src, dst)) {
        Ok(Ok(())) => 1,
        _ => {
            let _ = std::fs::remove_file(dst);
            0
        }
    }
}
