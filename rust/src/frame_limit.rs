//! Frame limiter: without Vsync, macroquad draws as fast as the GPU can, which
//! pegs both the CPU and the GPU even on screens that barely change. Each loop
//! calls `wait` right before `next_frame` with the cap for its screen.

use std::cell::Cell;
use std::time::{Duration, Instant};

/// Menus and results never need more than this, whatever FrameLimit says.
pub const MENU_MAX_FPS: u32 = 240;

thread_local!(static NEXT: Cell<Option<Instant>> = const { Cell::new(None) });

#[cfg(windows)]
#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(period: u32) -> u32;
}

/// 1 ms timer resolution, so `sleep` wakes when asked instead of up to 15.6 ms late.
fn fine_timer() {
    #[cfg(windows)]
    {
        static ONCE: std::sync::Once = std::sync::Once::new();
        // SAFETY: plain winmm call, no pointers
        ONCE.call_once(|| unsafe {
            timeBeginPeriod(1);
        });
    }
}

/// Cap for menus: FrameLimit (0 = none), never above MENU_MAX_FPS.
fn menu_cap(frame_limit: u32) -> u32 {
    if frame_limit == 0 { MENU_MAX_FPS } else { frame_limit.min(MENU_MAX_FPS) }
}

/// Menus: sleep only; an uneven pace there costs nothing, spinning costs heat.
pub fn wait_menu(frame_limit: u32) {
    pace(menu_cap(frame_limit), false);
}

/// Gameplay: FrameLimitGameplay (0 = none). With keys timestamped on their own
/// thread (`timed_input`) frames only show the field, so more than twice the
/// monitor's refresh rate buys nothing: capped there, and not spun for.
/// Otherwise frames are when keys are read, so the limit stands, paced evenly.
pub fn wait_gameplay(frame_limit: u32, timed_input: bool) {
    if timed_input {
        let cap = refresh_rate() * 2;
        pace(if frame_limit == 0 { cap } else { frame_limit.min(cap) }, false);
    } else {
        pace(frame_limit, true);
    }
}

/// The main monitor's refresh rate (60 when Windows can't say).
pub fn refresh_rate() -> u32 {
    static HZ: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *HZ.get_or_init(|| {
        #[cfg(windows)]
        {
            use windows::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC, VREFRESH};
            // SAFETY: the screen's DC, released right away
            let hz = unsafe {
                let dc = GetDC(None);
                let hz = GetDeviceCaps(dc, VREFRESH);
                ReleaseDC(None, dc);
                hz
            };
            if hz > 1 {
                return hz as u32;
            }
        }
        60
    })
}

/// Sleep until this frame's slot at `fps` frames a second; 0 = no limit.
/// `precise` spins the last bit so frames come evenly.
fn pace(fps: u32, precise: bool) {
    if fps == 0 {
        NEXT.with(|n| n.set(None));
        return;
    }
    fine_timer();
    let step = Duration::from_secs_f64(1.0 / fps as f64);
    let now = Instant::now();
    let target = NEXT.with(|n| n.get()).filter(|t| *t > now.checked_sub(step).unwrap_or(now)).unwrap_or(now);
    if target > now {
        let left = target - now;
        // sleep most of it, spin the last bit so the pace stays even
        if !precise {
            std::thread::sleep(left);
        } else if left > Duration::from_micros(1500) {
            std::thread::sleep(left - Duration::from_micros(1000));
        }
        while precise && Instant::now() < target {
            std::hint::spin_loop();
        }
    }
    // a frame that ran long doesn't make the next ones rush to catch up
    NEXT.with(|n| n.set(Some(target.max(now) + step)));
}
