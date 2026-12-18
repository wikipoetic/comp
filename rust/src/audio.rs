//! Song playback. The gameplay clock is the system clock started together
//! with the output; the music is prefixed with silence for the lead-in so
//! audio and clock share one start point.

use anyhow::{Context, Result};
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::time::{Duration, Instant};

pub struct Audio {
    _stream: OutputStream,
    handle: OutputStreamHandle,
    sink: Option<Sink>,
}

impl Audio {
    pub fn new() -> Result<Self> {
        let (stream, handle) = OutputStream::try_default().context("opening audio output")?;
        Ok(Audio { _stream: stream, handle, sink: None })
    }

    /// Start `path` at `rate` after `lead_in` real seconds of silence,
    /// beginning at `start_at` seconds into the file. Returns the instant
    /// that corresponds to music time `start_at - lead_in*rate`... i.e. the
    /// moment playback (of the silence) began.
    pub fn play(&mut self, path: &Path, rate: f32, lead_in: f32, start_at: f32, volume: f32) -> Result<Instant> {
        self.stop();
        let file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
        let dec = Decoder::new(BufReader::new(file)).with_context(|| format!("decoding {}", path.display()))?;
        let sink = Sink::try_new(&self.handle)?;
        sink.set_volume(volume);
        sink.pause();
        let src = dec
            .skip_duration(Duration::from_secs_f32(start_at.max(0.0)))
            .speed(rate)
            .delay(Duration::from_secs_f32(lead_in.max(0.0)));
        sink.append(src);
        let t0 = Instant::now();
        sink.play();
        self.sink = Some(sink);
        Ok(t0)
    }

    pub fn stop(&mut self) {
        if let Some(s) = self.sink.take() {
            s.stop();
        }
    }

    pub fn finished(&self) -> bool {
        self.sink.as_ref().map(|s| s.empty()).unwrap_or(true)
    }
}
