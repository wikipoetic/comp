//! comp_dan.dll: mania-tracker's dan-calc behind a C ABI for comp.exe.
//!
//! comp turns a chart into minimal .osu text and asks for its dan at a rate.
//! Everything runs locally; nothing here touches the network.

use std::ffi::{c_char, CStr};
use std::panic::{catch_unwind, AssertUnwindSafe};

use dan_calc::{estimate, Family, Options, PlayedOd};

pub const COMP_DAN_ABI: i32 = 2;

#[repr(C)]
pub struct CompDanResult {
    /// 1 when the chart has a dan
    pub ok: i32,
    /// 0 for keymodes dan-calc doesn't rate
    pub supported: i32,
    /// 0 rice, 1 LN
    pub family: i32,
    pub raw_dan: f64,
    pub confidence: f64,
    /// e.g. "7th", NUL-terminated
    pub display_name: [u8; 64],
    /// skill tiles, primary first, comma-separated: jack, tech, speed,
    /// stamina (4K rice) or LN tags; a clear counts toward each
    pub tiles: [u8; 64],
    /// why there is no dan, when ok is 0
    pub error: [u8; 160],
}

fn put(dst: &mut [u8], s: &str) {
    let n = s.len().min(dst.len() - 1);
    dst[..n].copy_from_slice(&s.as_bytes()[..n]);
    dst[n] = 0;
}

#[no_mangle]
pub extern "C" fn comp_dan_abi() -> i32 {
    COMP_DAN_ABI
}

/// Estimates the dan of a chart given as .osu text at `rate`, judged at
/// `od` (comp passes 8, the spec's OD). Returns `ok`.
///
/// # Safety
/// `osu` must be a NUL-terminated UTF-8 string and `out` a valid pointer.
#[no_mangle]
pub unsafe extern "C" fn comp_dan_estimate(
    osu: *const c_char,
    rate: f64,
    od: f64,
    out: *mut CompDanResult,
) -> i32 {
    if osu.is_null() || out.is_null() {
        return 0;
    }
    let out = &mut *out;
    *out = CompDanResult {
        ok: 0,
        supported: 0,
        family: 0,
        raw_dan: 0.0,
        confidence: 0.0,
        display_name: [0; 64],
        tiles: [0; 64],
        error: [0; 160],
    };
    let text = match CStr::from_ptr(osu).to_str() {
        Ok(t) => t,
        Err(_) => {
            put(&mut out.error, "chart text is not UTF-8");
            return 0;
        }
    };
    let options = Options {
        rate,
        od: Some(PlayedOd::Value(od)),
        ..Default::default()
    };
    let result = catch_unwind(AssertUnwindSafe(|| estimate(text, &options)));
    match result {
        Ok(Ok(e)) => {
            out.supported = e.supported as i32;
            match &e.primary {
                Some(dan) => {
                    out.ok = 1;
                    out.family = if dan.family == Family::Ln { 1 } else { 0 };
                    out.raw_dan = dan.raw_dan;
                    out.confidence = dan.confidence;
                    put(&mut out.display_name, &dan.display_name);
                    put(&mut out.tiles, &e.tiles.join(","));
                }
                None => put(&mut out.error, "chart has no dan"),
            }
        }
        Ok(Err(err)) => put(&mut out.error, &err.0),
        Err(_) => put(&mut out.error, "dan-calc panicked"),
    }
    out.ok
}
