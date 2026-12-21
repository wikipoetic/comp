//! Key presses timestamped as they happen, on a thread of their own.
//!
//! Gameplay used to judge a key at the time of the frame that saw it, so the
//! timing was only as fine as the frame rate and the game had to draw ~1000
//! frames a second (heat, fans). Here Windows Raw Input hands each press and
//! release to this thread the moment it happens; gameplay judges those times
//! and can draw only as often as the monitor shows frames.
//!
//! Keys are named by scancode the way miniquad names them, so a binding means
//! the same physical key either way. Without Windows (or if Raw Input can't
//! start) `listen` returns None and gameplay reads keys per frame as before.

use macroquad::prelude::KeyCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Instant;

/// A key going down or up, and when.
#[derive(Clone, Copy, Debug)]
pub struct KeyEvent {
    pub key: KeyCode,
    pub down: bool,
    pub at: Instant,
}

/// Most events kept between two drains (a stalled frame can't grow it forever).
#[cfg_attr(not(windows), allow(dead_code))]
const MAX_QUEUED: usize = 4096;

struct Shared {
    listening: AtomicBool,
    queue: Mutex<Vec<KeyEvent>>,
}

static SHARED: OnceLock<Option<Arc<Shared>>> = OnceLock::new();

/// While alive, key events are collected; dropping it stops that.
pub struct Listener(Arc<Shared>);

impl Listener {
    /// Events since the last drain, oldest first, into `into` (cleared first).
    pub fn drain(&self, into: &mut Vec<KeyEvent>) {
        into.clear();
        std::mem::swap(into, &mut *self.0.queue.lock().unwrap_or_else(|e| e.into_inner()));
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.0.listening.store(false, Ordering::Release);
        self.0.queue.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

/// Start collecting key events (the thread starts on first use).
pub fn listen() -> Option<Listener> {
    let shared = SHARED.get_or_init(start).clone()?;
    shared.queue.lock().unwrap_or_else(|e| e.into_inner()).clear();
    shared.listening.store(true, Ordering::Release);
    Some(Listener(shared))
}

#[cfg(not(windows))]
fn start() -> Option<Arc<Shared>> {
    None
}

#[cfg(windows)]
fn start() -> Option<Arc<Shared>> {
    let shared = Arc::new(Shared { listening: AtomicBool::new(false), queue: Mutex::new(Vec::new()) });
    let (ok_tx, ok_rx) = std::sync::mpsc::channel();
    let s = shared.clone();
    std::thread::Builder::new().name("raw-input".into()).spawn(move || win::run(s, ok_tx)).ok()?;
    ok_rx.recv().ok()?.then_some(shared)
}

#[cfg(windows)]
mod win {
    use super::*;
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::{GetCurrentProcessId, GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
    use windows::Win32::UI::Input::{GetRawInputData, RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RIDEV_INPUTSINK, RID_INPUT, RIM_TYPEKEYBOARD};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, RegisterClassW, HWND_MESSAGE, MSG, WINDOW_EX_STYLE, WINDOW_STYLE, WM_INPUT, WNDCLASSW,
    };

    const RI_KEY_BREAK: u16 = 1;
    const RI_KEY_E0: u16 = 2;
    const RI_KEY_E1: u16 = 4;

    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        DefWindowProcW(h, m, w, l)
    }

    fn ours_in_front() -> bool {
        // SAFETY: plain user32 calls
        unsafe {
            let mut pid = 0u32;
            GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid));
            pid == GetCurrentProcessId()
        }
    }

    pub fn run(shared: Arc<Shared>, ok: std::sync::mpsc::Sender<bool>) {
        // SAFETY: a message-only window owned by this thread, and its message loop
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
            let Ok(inst) = GetModuleHandleW(None) else { let _ = ok.send(false); return; };
            let class = w!("comp_raw_input");
            let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst.into(), lpszClassName: class, ..Default::default() };
            RegisterClassW(&wc);
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), class, w!(""), WINDOW_STYLE(0), 0, 0, 0, 0, HWND_MESSAGE, None, inst, None);
            if hwnd.0 == 0 {
                { let _ = ok.send(false); return; };
            }
            let dev = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_INPUTSINK, hwndTarget: hwnd };
            if RegisterRawInputDevices(&[dev], std::mem::size_of::<RAWINPUTDEVICE>() as u32).is_err() {
                { let _ = ok.send(false); return; };
            }
            let _ = ok.send(true);
            // which scancodes are down, so key repeat isn't a new press
            let mut down = [false; 0x200];
            let mut msg = MSG::default();
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                if msg.message == WM_INPUT {
                    let at = Instant::now();
                    let mut raw = RAWINPUT::default();
                    let mut size = std::mem::size_of::<RAWINPUT>() as u32;
                    let got = GetRawInputData(HRAWINPUT(msg.lParam.0), RID_INPUT, Some(&mut raw as *mut _ as *mut _), &mut size, std::mem::size_of::<RAWINPUTHEADER>() as u32);
                    if got != u32::MAX && raw.header.dwType == RIM_TYPEKEYBOARD.0 {
                        let kb = raw.data.keyboard;
                        let sc = (kb.MakeCode & 0xff) as usize | if kb.Flags & RI_KEY_E0 != 0 { 0x100 } else { 0 };
                        let is_down = kb.Flags & RI_KEY_BREAK == 0;
                        let listening = shared.listening.load(Ordering::Acquire);
                        // E1: Pause's odd sequence; 0xff: keyboard overrun.
                        // A key let go always counts, a press only with the game in front.
                        if kb.Flags & RI_KEY_E1 == 0 && kb.MakeCode != 0xff && down[sc] != is_down && (!is_down || (listening && ours_in_front())) {
                            down[sc] = is_down;
                            if let (true, Some(key)) = (listening, key_for(sc as u32)) {
                                let mut q = shared.queue.lock().unwrap_or_else(|e| e.into_inner());
                                if q.len() >= MAX_QUEUED {
                                    q.remove(0);
                                }
                                q.push(KeyEvent { key, down: is_down, at });
                            }
                        }
                    }
                }
                DispatchMessageW(&msg);
            }
        }
    }
}

/// Whether presses of `k` come through here (it has a scancode).
pub fn knows(k: KeyCode) -> bool {
    cfg!(windows) && (0..0x200).any(|sc| key_for(sc) == Some(k))
}

/// Scancode (0x100 = extended) to KeyCode, as miniquad's Windows backend names it.
#[cfg_attr(not(windows), allow(dead_code))]
fn key_for(sc: u32) -> Option<KeyCode> {
    use KeyCode::*;
    Some(match sc {
        0x00b => Key0,
        0x002 => Key1,
        0x003 => Key2,
        0x004 => Key3,
        0x005 => Key4,
        0x006 => Key5,
        0x007 => Key6,
        0x008 => Key7,
        0x009 => Key8,
        0x00a => Key9,
        0x01e => A,
        0x030 => B,
        0x02e => C,
        0x020 => D,
        0x012 => E,
        0x021 => F,
        0x022 => G,
        0x023 => H,
        0x017 => I,
        0x024 => J,
        0x025 => K,
        0x026 => L,
        0x032 => M,
        0x031 => N,
        0x018 => O,
        0x019 => P,
        0x010 => Q,
        0x013 => R,
        0x01f => S,
        0x014 => T,
        0x016 => U,
        0x02f => V,
        0x011 => W,
        0x02d => X,
        0x015 => Y,
        0x02c => Z,
        0x028 => Apostrophe,
        0x02b => Backslash,
        0x033 => Comma,
        0x00d => Equal,
        0x029 => GraveAccent,
        0x01a => LeftBracket,
        0x00c => Minus,
        0x034 => Period,
        0x01b => RightBracket,
        0x027 => Semicolon,
        0x035 => Slash,
        0x056 => World2,
        0x00e => Backspace,
        0x153 => Delete,
        0x14f => End,
        0x01c => Enter,
        0x001 => Escape,
        0x147 => Home,
        0x152 => Insert,
        0x15d => Menu,
        0x151 => PageDown,
        0x149 => PageUp,
        0x045 => Pause,
        0x146 => Pause,
        0x039 => Space,
        0x00f => Tab,
        0x03a => CapsLock,
        0x145 => NumLock,
        0x046 => ScrollLock,
        0x03b => F1,
        0x03c => F2,
        0x03d => F3,
        0x03e => F4,
        0x03f => F5,
        0x040 => F6,
        0x041 => F7,
        0x042 => F8,
        0x043 => F9,
        0x044 => F10,
        0x057 => F11,
        0x058 => F12,
        0x064 => F13,
        0x065 => F14,
        0x066 => F15,
        0x067 => F16,
        0x068 => F17,
        0x069 => F18,
        0x06a => F19,
        0x06b => F20,
        0x06c => F21,
        0x06d => F22,
        0x06e => F23,
        0x076 => F24,
        0x038 => LeftAlt,
        0x01d => LeftControl,
        0x02a => LeftShift,
        0x15b => LeftSuper,
        0x137 => PrintScreen,
        0x138 => RightAlt,
        0x11d => RightControl,
        0x036 => RightShift,
        0x15c => RightSuper,
        0x150 => Down,
        0x14b => Left,
        0x14d => Right,
        0x148 => Up,
        0x052 => Kp0,
        0x04f => Kp1,
        0x050 => Kp2,
        0x051 => Kp3,
        0x04b => Kp4,
        0x04c => Kp5,
        0x04d => Kp6,
        0x047 => Kp7,
        0x048 => Kp8,
        0x049 => Kp9,
        0x04e => KpAdd,
        0x053 => KpDecimal,
        0x135 => KpDivide,
        0x11c => KpEnter,
        0x037 => KpMultiply,
        0x04a => KpSubtract,
        _ => return None,
    })
}
