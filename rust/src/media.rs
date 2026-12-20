//! Pictures, GIFs and videos by file: what plugins put on the screen.
//! Moving ones decode on a thread of their own, one frame ahead of what is
//! shown, so even a long video never sits in memory; one that isn't drawn
//! waits and is dropped after a while. Videos play without their sound.

use crate::ui::{Ui, DIM, SURFACE2};
use anyhow::{anyhow, Result};
use image::AnimationDecoder;
use macroquad::prelude::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, sync_channel, Receiver, Sender, SyncSender};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Image,
    Gif,
    Video,
}

pub fn kind(p: &Path) -> Option<Kind> {
    Some(match p.extension()?.to_string_lossy().to_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "bmp" => Kind::Image,
        "gif" => Kind::Gif,
        "mp4" | "m4v" | "mov" | "wmv" | "avi" | "mkv" | "webm" => Kind::Video,
        _ => return None,
    })
}

/// Videos are scaled down to fit this while decoding.
const MAX_VIDEO: (u32, u32) = (1280, 720);
/// The longer side of a thumbnail.
const THUMB: u32 = 256;
/// Seconds a moving picture may go undrawn before it is dropped.
const IDLE: f64 = 5.0;

/// A moving picture being read from the start, frame by frame.
trait Source {
    /// Put the next frame into `into`: when it starts and how long it lasts,
    /// in seconds. None at the end.
    fn next(&mut self, into: &mut Image) -> Result<Option<(f64, f64)>>;
    fn rewind(&mut self) -> Result<()>;
}

struct Gif {
    path: PathBuf,
    frames: image::Frames<'static>,
    at: f64,
}

impl Gif {
    fn open(path: &Path) -> Result<Gif> {
        Ok(Gif { path: path.to_path_buf(), frames: Self::frames(path)?, at: 0.0 })
    }

    fn frames(path: &Path) -> Result<image::Frames<'static>> {
        let file = std::io::BufReader::new(std::fs::File::open(path)?);
        Ok(image::codecs::gif::GifDecoder::new(file)?.into_frames())
    }
}

impl Source for Gif {
    fn next(&mut self, into: &mut Image) -> Result<Option<(f64, f64)>> {
        let Some(f) = self.frames.next() else { return Ok(None) };
        let f = f?;
        let (num, den) = f.delay().numer_denom_ms();
        let ms = num as f64 / den.max(1) as f64;
        // browsers show frames that ask for (almost) no time for a tenth of a second
        let len = if ms <= 10.0 { 0.1 } else { ms / 1000.0 };
        let b = f.into_buffer();
        *into = Image { width: b.width() as u16, height: b.height() as u16, bytes: b.into_raw() };
        self.at += len;
        Ok(Some((self.at - len, len)))
    }

    fn rewind(&mut self) -> Result<()> {
        self.frames = Self::frames(&self.path)?;
        self.at = 0.0;
        Ok(())
    }
}

fn open(p: &Path) -> Result<Box<dyn Source>> {
    match kind(p) {
        Some(Kind::Gif) => Ok(Box::new(Gif::open(p)?)),
        Some(Kind::Video) => video::open(p),
        _ => Err(anyhow!("not a moving picture")),
    }
}

#[cfg(windows)]
mod video {
    //! Windows' own decoder (Media Foundation).

    use super::*;
    use windows::core::{GUID, HSTRING};
    use windows::Win32::Media::MediaFoundation::*;
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};

    const STREAM: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;

    struct Video {
        /// None only while dropping
        reader: Option<IMFSourceReader>,
        w: u32,
        h: u32,
        /// rows come bottom first
        flip: bool,
    }

    /// Media Foundation for the thread that opens the video.
    struct Session;

    impl Session {
        fn start() -> Result<Session> {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                if let Err(e) = MFStartup(MF_VERSION, MFSTARTUP_LITE) {
                    CoUninitialize();
                    return Err(e.into());
                }
            }
            Ok(Session)
        }
    }

    impl Drop for Session {
        fn drop(&mut self) {
            unsafe {
                let _ = MFShutdown();
                CoUninitialize();
            }
        }
    }

    struct Playing {
        // dropped in this order: the reader before the session it needs
        video: Video,
        _session: Session,
    }

    fn pair(v: u64) -> (u32, u32) {
        ((v >> 32) as u32, v as u32)
    }

    fn reader(p: &Path) -> Result<IMFSourceReader> {
        unsafe {
            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 1)?;
            let attrs = attrs.ok_or_else(|| anyhow!("no attributes"))?;
            attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_ADVANCED_VIDEO_PROCESSING, 1)?;
            let r = MFCreateSourceReaderFromURL(&HSTRING::from(p.as_os_str()), &attrs)?;
            r.SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)?;
            r.SetStreamSelection(STREAM, true)?;
            Ok(r)
        }
    }

    impl Video {
        fn new(p: &Path) -> Result<Video> {
            let r = reader(p)?;
            unsafe {
                let native = r.GetNativeMediaType(STREAM, 0)?;
                let (mut w, mut h) = pair(native.GetUINT64(&MF_MT_FRAME_SIZE)?);
                // phones film sideways; the decoder turns it, but into the size asked for
                if native.GetUINT32(&MF_MT_VIDEO_ROTATION).unwrap_or(0) % 180 == 90 {
                    (w, h) = (h, w);
                }
                let k = (MAX_VIDEO.0 as f32 / w.max(1) as f32).min(MAX_VIDEO.1 as f32 / h.max(1) as f32).min(1.0);
                let even = |v: u32| (((v as f32 * k) as u32 + 1) & !1).max(2) as u64;
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
                t.SetUINT64(&MF_MT_FRAME_SIZE, even(w) << 32 | even(h))?;
                if r.SetCurrentMediaType(STREAM, None, &t).is_err() {
                    t.DeleteItem(&MF_MT_FRAME_SIZE)?;
                    r.SetCurrentMediaType(STREAM, None, &t)?;
                }
            }
            let mut v = Video { reader: Some(r), w: 0, h: 0, flip: false };
            v.read_type()?;
            Ok(v)
        }

        fn read_type(&mut self) -> Result<()> {
            let Some(r) = &self.reader else { return Ok(()) };
            unsafe {
                let t = r.GetCurrentMediaType(STREAM)?;
                (self.w, self.h) = pair(t.GetUINT64(&MF_MT_FRAME_SIZE)?);
                self.flip = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).is_ok_and(|s| (s as i32) < 0);
            }
            Ok(())
        }
    }

    impl Source for Playing {
        fn next(&mut self, into: &mut Image) -> Result<Option<(f64, f64)>> {
            let v = &mut self.video;
            loop {
                let Some(r) = &v.reader else { return Ok(None) };
                let (mut flags, mut at, mut sample) = (0u32, 0i64, None);
                unsafe { r.ReadSample(STREAM, 0, None, Some(&mut flags), Some(&mut at), Some(&mut sample))? };
                if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                    v.read_type()?;
                }
                let Some(s) = sample else {
                    if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
                        return Ok(None);
                    }
                    continue;
                };
                let (w, h) = (v.w as usize, v.h as usize);
                into.width = w as u16;
                into.height = h as u16;
                into.bytes.resize(w * h * 4, 255);
                unsafe {
                    let len = s.GetSampleDuration().unwrap_or(333_333);
                    let buf = s.ConvertToContiguousBuffer()?;
                    let (mut data, mut n) = (std::ptr::null_mut(), 0u32);
                    buf.Lock(&mut data, None, Some(&mut n))?;
                    let ok = n as usize >= w * h * 4;
                    if ok {
                        let src = std::slice::from_raw_parts(data, w * h * 4);
                        for (y, row) in into.bytes.chunks_exact_mut(w * 4).enumerate() {
                            let from = if v.flip { h - 1 - y } else { y } * w * 4;
                            for (d, s) in row.chunks_exact_mut(4).zip(src[from..from + w * 4].chunks_exact(4)) {
                                d.copy_from_slice(&[s[2], s[1], s[0], 255]);
                            }
                        }
                    }
                    buf.Unlock()?;
                    if !ok {
                        return Err(anyhow!("short frame"));
                    }
                    return Ok(Some((at as f64 / 1e7, len as f64 / 1e7)));
                }
            }
        }

        fn rewind(&mut self) -> Result<()> {
            if let Some(r) = &self.video.reader {
                unsafe { r.SetCurrentPosition(&GUID::zeroed(), &windows::core::PROPVARIANT::from(0i64))? };
            }
            Ok(())
        }
    }

    pub fn open(p: &Path) -> Result<Box<dyn Source>> {
        let session = Session::start()?;
        Ok(Box::new(Playing { video: Video::new(p)?, _session: session }))
    }

    pub fn size(p: &Path) -> Result<(u32, u32)> {
        // on a thread of its own: the window's has COM set up its own way
        let p = p.to_path_buf();
        let t = std::thread::spawn(move || -> Result<(u32, u32)> {
            let session = Session::start()?;
            let video = Video::new(&p)?;
            let size = (video.w, video.h);
            drop(video);
            drop(session);
            Ok(size)
        });
        t.join().map_err(|_| anyhow!("the decoder stopped"))?
    }
}

#[cfg(not(windows))]
mod video {
    use super::*;

    pub fn open(_: &Path) -> Result<Box<dyn Source>> {
        Err(anyhow!("videos only play on Windows"))
    }

    pub fn size(_: &Path) -> Result<(u32, u32)> {
        Err(anyhow!("videos only play on Windows"))
    }
}

/// Width and height of a picture or video, without decoding it.
pub fn size(p: &Path) -> Result<(u32, u32)> {
    match kind(p) {
        Some(Kind::Video) => video::size(p),
        Some(_) => Ok(image::io::Reader::open(p)?.with_guessed_format()?.into_dimensions()?),
        None => Err(anyhow!("not a picture or video")),
    }
}

/// A small still of it: the picture, or its first frame.
fn thumbnail(p: &Path) -> Result<Image> {
    let img = match kind(p) {
        Some(Kind::Image) => image::io::Reader::open(p)?.with_guessed_format()?.decode()?,
        _ => {
            let mut f = Image::empty();
            open(p)?.next(&mut f)?.ok_or_else(|| anyhow!("no frames"))?;
            image::RgbaImage::from_raw(f.width as u32, f.height as u32, f.bytes).ok_or_else(|| anyhow!("bad frame"))?.into()
        }
    };
    let img = if img.width().max(img.height()) > THUMB { img.thumbnail(THUMB, THUMB) } else { img }.into_rgba8();
    Ok(Image { width: img.width() as u16, height: img.height() as u16, bytes: img.into_raw() })
}

struct Frame {
    /// when it starts, on the player's clock (which runs on through loops)
    at: f64,
    image: Image,
}

/// Decode over and over until nobody listens any more.
fn decode(p: &Path, tx: &SyncSender<Result<Frame>>, used: &Receiver<Image>) -> Result<()> {
    let mut src = open(p)?;
    let mut start = 0.0;
    loop {
        let (mut end, mut frames) = (0.0f64, 0);
        loop {
            let mut image = used.try_recv().unwrap_or_else(|_| Image::empty());
            let next = match src.next(&mut image) {
                // a file that breaks off still plays up to there
                Err(_) if frames > 0 => None,
                n => n?,
            };
            let Some((at, len)) = next else { break };
            frames += 1;
            end = end.max(at + len);
            if tx.send(Ok(Frame { at: start + at, image })).is_err() {
                return Ok(());
            }
        }
        match frames {
            0 => return Err(anyhow!("no frames")),
            1 => return Ok(()),
            _ => {}
        }
        start += end;
        src.rewind()?;
    }
}

struct Player {
    rx: Receiver<Result<Frame>>,
    /// frames go back to the decoder for their memory
    done: Sender<Image>,
    next: Option<Frame>,
    tex: Option<Texture2D>,
    /// how far it has played, in seconds
    clock: f64,
    drawn_at: f64,
    failed: bool,
}

impl Player {
    fn new(p: PathBuf) -> Player {
        let (tx, rx) = sync_channel(1);
        let (done, used) = channel();
        std::thread::spawn(move || {
            if let Err(e) = decode(&p, &tx, &used) {
                eprintln!("{}: {e:#}", p.display());
                let _ = tx.send(Err(e));
            }
        });
        Player { rx, done, next: None, tex: None, clock: 0.0, drawn_at: get_time(), failed: false }
    }

    fn frame(&mut self) -> Option<Texture2D> {
        let now = get_time();
        // drawn twice in a frame it moves once; left alone for a while it pauses
        self.clock += (now - self.drawn_at).min(0.1);
        self.drawn_at = now;
        let mut show: Option<Frame> = None;
        loop {
            if self.next.is_none() {
                match self.rx.try_recv() {
                    Ok(Ok(f)) => self.next = Some(f),
                    Ok(Err(_)) => self.failed = true,
                    Err(_) => {}
                }
            }
            let Some(f) = self.next.take_if(|f| f.at <= self.clock || (self.tex.is_none() && show.is_none())) else { break };
            // a decoder that can't keep up slows the picture down instead
            if self.clock - f.at > 0.25 {
                self.clock = f.at;
            }
            if let Some(skipped) = show.replace(f) {
                let _ = self.done.send(skipped.image);
            }
        }
        if let Some(f) = show {
            match &self.tex {
                Some(t) if (t.width(), t.height()) == (f.image.width as f32, f.image.height as f32) => t.update(&f.image),
                _ => {
                    let t = Texture2D::from_image(&f.image);
                    t.set_filter(FilterMode::Linear);
                    self.tex = Some(t);
                }
            }
            let _ = self.done.send(f.image);
        }
        self.tex.clone()
    }
}

/// What a file looks like right now.
pub enum Look {
    Ready(Texture2D),
    Loading,
    Failed,
}

pub struct MediaCache {
    players: HashMap<PathBuf, Player>,
    /// None while it loads
    thumbs: HashMap<PathBuf, Option<Look>>,
    ask: Sender<PathBuf>,
    made: Receiver<(PathBuf, Option<Image>)>,
    material: Option<Material>,
}

impl MediaCache {
    pub fn new() -> MediaCache {
        let (ask, jobs) = channel::<PathBuf>();
        let (tx, made) = channel();
        std::thread::spawn(move || {
            for p in jobs {
                let t = thumbnail(&p).map_err(|e| eprintln!("{}: {e:#}", p.display())).ok();
                if tx.send((p, t)).is_err() {
                    break;
                }
            }
        });
        MediaCache { players: HashMap::new(), thumbs: HashMap::new(), ask, made, material: None }
    }

    /// Once per frame.
    pub fn poll(&mut self) {
        let now = get_time();
        self.players.retain(|_, p| now - p.drawn_at < IDLE);
        for (p, img) in self.made.try_iter() {
            let look = match img {
                Some(i) => {
                    let t = Texture2D::from_image(&i);
                    t.set_filter(FilterMode::Linear);
                    Look::Ready(t)
                }
                None => Look::Failed,
            };
            self.thumbs.insert(p, Some(look));
        }
    }

    /// The GIF's or video's current frame.
    pub fn playing(&mut self, p: &Path) -> Look {
        if !self.players.contains_key(p) {
            self.players.insert(p.to_path_buf(), Player::new(p.to_path_buf()));
        }
        let Some(pl) = self.players.get_mut(p) else { return Look::Failed };
        match pl.frame() {
            Some(t) => Look::Ready(t),
            None if pl.failed => Look::Failed,
            None => Look::Loading,
        }
    }

    pub fn thumb(&mut self, p: &Path) -> Look {
        match self.thumbs.get(p) {
            Some(Some(Look::Ready(t))) => Look::Ready(t.clone()),
            Some(Some(_)) => Look::Failed,
            Some(None) => Look::Loading,
            None => {
                self.thumbs.insert(p.to_path_buf(), None);
                let _ = self.ask.send(p.to_path_buf());
                Look::Loading
            }
        }
    }

    /// Let go of a file, so that it can be deleted.
    pub fn forget(&mut self, p: &Path) {
        self.players.remove(p);
        self.thumbs.remove(p);
    }
}

/// How a picture is framed. Sizes in 1080p units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Framing {
    pub radius: f32,
    /// around the picture, not over it
    pub border: f32,
    pub color: Color,
    pub alpha: f32,
}

const VERTEX: &str = "#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying highp vec2 uv;
varying lowp vec4 color;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1);
    color = color0 / 255.0;
    uv = texcoord;
}";

const FRAGMENT: &str = "#version 100
precision highp float;
varying highp vec2 uv;
varying lowp vec4 color;
uniform sampler2D Texture;
uniform vec2 Size;
uniform vec2 Shape;
uniform vec4 Edge;
float box(vec2 p, vec2 half_size, float r) {
    vec2 q = abs(p) - half_size + r;
    return min(max(q.x, q.y), 0.0) + length(max(q, 0.0)) - r;
}
void main() {
    float radius = Shape.x;
    float border = Shape.y;
    vec2 full = Size + 2.0 * border;
    vec2 p = (uv - 0.5) * full;
    vec4 pic = texture2D(Texture, clamp(p / Size + 0.5, 0.0, 1.0));
    float inside = clamp(0.5 - box(p, Size * 0.5, radius), 0.0, 1.0);
    float whole = clamp(0.5 - box(p, full * 0.5, radius > 0.0 ? radius + border : 0.0), 0.0, 1.0);
    float a = pic.a * inside;
    float ring = border > 0.0 ? whole * (1.0 - inside) * Edge.a : 0.0;
    float sum = a + ring;
    gl_FragColor = vec4((pic.rgb * a + Edge.rgb * ring) / max(sum, 0.0001), sum * color.a);
}";

fn material() -> Option<Material> {
    use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Equation, PipelineParams};
    let blend = BlendState::new(Equation::Add, BlendFactor::Value(BlendValue::SourceAlpha), BlendFactor::OneMinusValue(BlendValue::SourceAlpha));
    let uniforms = [("Size", UniformType::Float2), ("Shape", UniformType::Float2), ("Edge", UniformType::Float4)];
    load_material(
        ShaderSource::Glsl { vertex: VERTEX, fragment: FRAGMENT },
        MaterialParams {
            pipeline_params: PipelineParams { color_blend: Some(blend), ..Default::default() },
            uniforms: uniforms.iter().map(|(n, t)| UniformDesc::new(n, *t)).collect(),
            textures: Vec::new(),
        },
    )
    .map_err(|e| eprintln!("picture frames: {e}"))
    .ok()
}

/// Where a picture sits: its box, and whether it keeps its own shape inside
/// it (`fit`) or fills it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub fit: bool,
}

/// Draw `file`; `still` draws a thumbnail that doesn't move.
pub fn draw(ui: &mut Ui, file: &Path, at: Place, still: bool, f: &Framing) {
    let look = match kind(file) {
        _ if still => ui.media.thumb(file),
        Some(Kind::Gif | Kind::Video) => ui.media.playing(file),
        Some(Kind::Image) => ui.images.get(file).map_or(Look::Loading, Look::Ready),
        None => Look::Failed,
    };
    let Place { mut x, mut y, mut w, mut h, fit } = at;
    let t = match look {
        Look::Ready(t) => t,
        Look::Loading => return,
        Look::Failed => {
            ui.rect(x, y, w, h, Color { a: f.alpha * 0.8, ..SURFACE2 });
            ui.text_ex("Can't be shown", x + w / 2.0, y + h / 2.0, 15.0, Color { a: f.alpha, ..DIM }, crate::ui::Align::Center, Some(w), false);
            return;
        }
    };
    if fit {
        let k = (w / t.width().max(1.0)).min(h / t.height().max(1.0));
        let (fw, fh) = (t.width() * k, t.height() * k);
        (x, y, w, h) = (x + (w - fw) / 2.0, y + (h - fh) / 2.0, fw, fh);
    }
    let tint = Color { a: f.alpha, ..WHITE };
    if f.radius <= 0.0 && f.border <= 0.0 {
        return ui.image(&t, x, y, w, h, tint);
    }
    if ui.media.material.is_none() {
        ui.media.material = material();
    }
    let Some(m) = &ui.media.material else { return ui.image(&t, x, y, w, h, tint) };
    let s = ui.s;
    let radius = f.radius.clamp(0.0, w.min(h) / 2.0);
    let b = f.border.max(0.0);
    m.set_uniform("Size", vec2(w * s, h * s));
    m.set_uniform("Shape", vec2(radius * s, b * s));
    m.set_uniform("Edge", vec4(f.color.r, f.color.g, f.color.b, f.color.a));
    gl_use_material(m);
    ui.image(&t, x - b, y - b, w + 2.0 * b, h + 2.0 * b, tint);
    gl_use_default_material();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gifs_come_frame_by_frame_and_start_over() {
        let p = std::env::temp_dir().join(format!("comp-media-{}.gif", std::process::id()));
        {
            let mut e = image::codecs::gif::GifEncoder::new(std::fs::File::create(&p).unwrap());
            for (i, ms) in [(0u8, 200), (255, 0)] {
                let img = image::RgbaImage::from_pixel(4, 2, image::Rgba([i, i, i, 255]));
                e.encode_frame(image::Frame::from_parts(img, 0, 0, image::Delay::from_numer_denom_ms(ms, 1))).unwrap();
            }
        }
        let mut g = open(&p).unwrap();
        let mut f = Image::empty();
        for _ in 0..2 {
            assert_eq!(g.next(&mut f).unwrap(), Some((0.0, 0.2)));
            assert_eq!((f.width, f.height, f.bytes[0]), (4, 2, 0));
            assert_eq!(g.next(&mut f).unwrap().map(|t| (t.1 * 10.0).round()), Some(1.0));
            assert_eq!(f.bytes[0], 255);
            assert_eq!(g.next(&mut f).unwrap(), None);
            g.rewind().unwrap();
        }
        assert_eq!(size(&p).unwrap(), (4, 2));
        drop(g);
        std::fs::remove_file(&p).unwrap();
    }
}
