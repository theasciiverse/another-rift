//! Sound and music.
//!
//! The bytecode asks for sounds on four channels (a sample, a pitch, a
//! volume) and for music by number. The 20th Anniversary Edition keeps the
//! sounds as gzip'd WAV files named by resource number (`WGZ/fileNNN.wgz`,
//! the 1991 samples in `WGZ/original/`) and its music as Ogg Vorbis
//! (`OGG/`): the intro and ending themes, and in the remastered audio the
//! ambient pieces `amb5001` to `amb5011`, which the bytecode asks for by
//! number when variable 0xDE says the remastered audio is on.
//!
//! The mapping (pitch table, which sounds loop, the edition's file names and
//! variants) follows the edition's behaviour as Gregory Montoir's rawgl
//! documents it; the code is our own.

use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// Output rate of the mixer, stereo.
pub const RATE: u32 = 44100;

/// What the bytecode asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cue {
    /// opcode 0x18: a sample on a channel; volume 0 stops the channel
    Sound { res: u16, freq: u8, vol: u8, channel: u8 },
    /// opcode 0x1A
    Music { res: u16, delay: u16, pos: u8 },
    /// resource update 0: everything stops
    StopAll,
}

/// Which of the edition's two soundtracks plays.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Track {
    /// the edition's own (its default): remastered sounds and ambient music
    Remastered,
    /// the 1991 samples, music only in the intro and the ending
    Original,
}

/// The Amiga's clock over two, divided by these periods, gives a sample's
/// playback rate in Hz; the bytecode's pitch is an index into the table.
const PAULA: u32 = 7_159_092;
const PERIODS: [u16; 40] = [
    1076, 1016, 960, 906, 856, 808, 762, 720, 678, 640, 604, 570, 538, 508, 480, 453, 428, 404, 381, 360, 339,
    320, 302, 285, 269, 254, 240, 226, 214, 202, 190, 180, 170, 160, 151, 143, 135, 127, 120, 113,
];

/// The rate the 1991 samples were made for; the edition's 22, 44 and
/// 48 kHz files are played that much faster.
const BASE_RATE: f64 = 9943.0;

/// Sounds the edition plays as loops (engines, water, the gun's hum).
fn looping(res: u16) -> bool {
    matches!(res, 1 | 3 | 8 | 16 | 89 | 97 | 102 | 104 | 106 | 132 | 139)
}

/// A decoded sound: stereo frames, interleaved, at `rate`.
pub struct Pcm {
    data: Vec<f32>,
    rate: u32,
}

impl Pcm {
    fn frames(&self) -> usize {
        self.data.len() / 2
    }
}

/// A WAV file (PCM, 8 or 16 bits, mono or stereo) into stereo floats.
pub fn parse_wav(b: &[u8]) -> Result<Pcm, String> {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("not a WAV file".into());
    }
    let (mut chans, mut rate, mut bits) = (0u16, 0u32, 0u16);
    let mut at = 12;
    while at + 8 <= b.len() {
        let id = &b[at..at + 4];
        let len = u32::from_le_bytes([b[at + 4], b[at + 5], b[at + 6], b[at + 7]]) as usize;
        let body = &b[at + 8..(at + 8 + len).min(b.len())];
        if id == b"fmt " && body.len() >= 16 {
            let fmt = u16::from_le_bytes([body[0], body[1]]);
            if fmt != 1 {
                return Err(format!("WAV format {fmt}, not PCM"));
            }
            chans = u16::from_le_bytes([body[2], body[3]]);
            rate = u32::from_le_bytes([body[4], body[5], body[6], body[7]]);
            bits = u16::from_le_bytes([body[14], body[15]]);
        } else if id == b"data" {
            if chans == 0 || rate == 0 {
                return Err("WAV data before its format".into());
            }
            let samples: Vec<f32> = match bits {
                8 => body.iter().map(|&s| (s as f32 - 128.0) / 128.0).collect(),
                16 => body.chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0).collect(),
                n => return Err(format!("{n}-bit WAV")),
            };
            let data = match chans {
                1 => samples.iter().flat_map(|&s| [s, s]).collect(),
                2 => samples,
                n => samples.chunks_exact(n as usize).flat_map(|f| [f[0], f[1]]).collect(),
            };
            return Ok(Pcm { data, rate });
        }
        at += 8 + len + (len & 1);
    }
    Err("WAV without data".into())
}

/// One of the four channels.
struct Voice {
    pcm: Arc<Pcm>,
    /// position in frames, and frames per output frame
    pos: f64,
    step: f64,
    vol: f32,
    looping: bool,
}

/// Music streamed from an Ogg file, resampled to the mixer's rate.
struct Music {
    dec: rodio::Decoder<BufReader<File>>,
    chans: usize,
    step: f64,
    frac: f64,
    a: [f32; 2],
    b: [f32; 2],
    path: PathBuf,
    looping: bool,
    done: bool,
}

fn open_ogg(path: &Path) -> Result<rodio::Decoder<BufReader<File>>, String> {
    let f = File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    rodio::Decoder::new_vorbis(BufReader::new(f)).map_err(|e| format!("{}: {e}", path.display()))
}

impl Music {
    fn open(path: &Path, looping: bool) -> Result<Music, String> {
        use rodio::Source;
        let dec = open_ogg(path)?;
        let chans = dec.channels().get() as usize;
        let step = dec.sample_rate().get() as f64 / RATE as f64;
        let mut m = Music { dec, chans, step, frac: 0.0, a: [0.0; 2], b: [0.0; 2], path: path.into(), looping, done: false };
        m.a = m.frame();
        m.b = m.frame();
        Ok(m)
    }

    /// The next frame of the file (silence once it ends and does not loop).
    fn frame(&mut self) -> [f32; 2] {
        if self.done {
            return [0.0; 2];
        }
        let mut f = [0.0f32; 2];
        for c in 0..self.chans {
            let s = match self.dec.next() {
                Some(s) => s,
                None => {
                    if self.looping {
                        match open_ogg(&self.path) {
                            Ok(d) => {
                                self.dec = d;
                                self.dec.next().unwrap_or(0.0)
                            }
                            Err(e) => {
                                log::warn!("music: {e}");
                                self.done = true;
                                0.0
                            }
                        }
                    } else {
                        self.done = true;
                        0.0
                    }
                }
            };
            if c < 2 {
                f[c] = s;
            }
        }
        if self.chans == 1 {
            f[1] = f[0];
        }
        f
    }

    fn next(&mut self) -> [f32; 2] {
        let t = self.frac as f32;
        let out = [self.a[0] + (self.b[0] - self.a[0]) * t, self.a[1] + (self.b[1] - self.a[1]) * t];
        self.frac += self.step;
        while self.frac >= 1.0 {
            self.frac -= 1.0;
            self.a = self.b;
            self.b = self.frame();
        }
        out
    }
}

/// The four channels and the music, mixed to stereo at `RATE`.
#[derive(Default)]
pub struct Mixer {
    voices: [Option<Voice>; 4],
    music: Option<Music>,
    pub paused: bool,
}

impl Mixer {
    /// Fill `out` (interleaved stereo) with the next frames.
    pub fn render(&mut self, out: &mut [f32]) {
        out.fill(0.0);
        if self.paused {
            return;
        }
        for v in self.voices.iter_mut() {
            let Some(voice) = v else { continue };
            let n = voice.pcm.frames();
            for o in out.chunks_exact_mut(2) {
                let mut i = voice.pos as usize;
                if i >= n {
                    if voice.looping && n > 0 {
                        voice.pos -= n as f64;
                        i = voice.pos as usize;
                    } else {
                        *v = None;
                        break;
                    }
                }
                o[0] += voice.pcm.data[i * 2] * voice.vol;
                o[1] += voice.pcm.data[i * 2 + 1] * voice.vol;
                voice.pos += voice.step;
            }
        }
        if let Some(m) = self.music.as_mut() {
            for o in out.chunks_exact_mut(2) {
                let f = m.next();
                o[0] += f[0] * MUSIC_GAIN;
                o[1] += f[1] * MUSIC_GAIN;
            }
            if m.done {
                self.music = None;
            }
        }
        for s in out.iter_mut() {
            *s = s.clamp(-1.0, 1.0);
        }
    }

    fn stop_all(&mut self) {
        self.voices = Default::default();
        self.music = None;
    }
}

/// The music is mastered loud; this keeps it under the effects.
const MUSIC_GAIN: f32 = 0.7;

/// The game's side: turns cues into voices, loading files as asked.
pub struct Sound {
    root: PathBuf,
    pub track: Track,
    pub mixer: Arc<Mutex<Mixer>>,
    cache: std::collections::HashMap<PathBuf, Arc<Pcm>>,
    /// which ambience plays, for the remastered sounds that vary with it
    music_type: u8,
    rng: u32,
}

impl Sound {
    pub fn new(root: &Path, track: Track) -> Sound {
        Sound {
            root: root.into(),
            track,
            mixer: Arc::new(Mutex::new(Mixer::default())),
            cache: Default::default(),
            music_type: 0,
            rng: 0x2545_F491,
        }
    }

    fn random(&mut self, n: u32) -> u32 {
        // xorshift: variants of a sound, no need for more
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        1 + self.rng % n
    }

    /// The edition's file for sound `res`.
    fn wav_path(&mut self, res: u16) -> PathBuf {
        let w = self.root.join("WGZ");
        if self.track == Track::Original {
            let p = w.join("original").join(format!("file{res:03}.wgz"));
            return if p.exists() { p } else { w.join("original").join(format!("file{res:03}B.wgz")) };
        }
        // the remastered sounds that come in outdoor, indoor and ground
        // versions, after the ambience playing
        let kind = |t: u8| match t {
            1 => "EX",
            2 => "IN",
            _ => "GR",
        };
        match res {
            81 => {
                let r = self.random(3);
                w.join(format!("file081-EX-{r}.wgz"))
            }
            85 => {
                let r = self.random(2);
                let k = if self.music_type == 1 { "EX" } else { "IN" };
                w.join(format!("file085-{k}-{r}.wgz"))
            }
            96 => {
                let r = self.random(3);
                w.join(format!("file096-{}-{r}.wgz", kind(self.music_type)))
            }
            163 => w.join(format!("file163-{}-1.wgz", kind(self.music_type))),
            _ => {
                let p = w.join(format!("file{res:03}.wgz"));
                if p.exists() {
                    p
                } else {
                    w.join(format!("file{res:03}B.wgz"))
                }
            }
        }
    }

    fn load(&mut self, path: PathBuf) -> Option<Arc<Pcm>> {
        if let Some(p) = self.cache.get(&path) {
            return Some(p.clone());
        }
        let mut b = Vec::new();
        let read = File::open(&path).and_then(|f| flate2::read::GzDecoder::new(f).read_to_end(&mut b));
        if let Err(e) = read {
            log::warn!("sound {}: {e}", path.display());
            return None;
        }
        match parse_wav(&b) {
            Ok(p) => {
                let p = Arc::new(p);
                self.cache.insert(path, p.clone());
                Some(p)
            }
            Err(e) => {
                log::warn!("sound {}: {e}", path.display());
                None
            }
        }
    }

    /// The edition's file for music `res`, and whether it loops.
    fn music_path(&mut self, res: u16) -> Option<(PathBuf, bool)> {
        let o = self.root.join("OGG");
        let remastered = self.track == Track::Remastered;
        if res >= 5000 && remastered {
            self.music_type = match res {
                5005 => 1,
                5006 => 3,
                _ => 2,
            };
            return Some((o.join(format!("amb{res}.ogg")), (5001..=5010).contains(&res)));
        }
        match (res, remastered) {
            (7, true) => Some((o.join("Intro_20th.ogg"), false)),
            (7, false) => Some((o.join("original").join("intro.ogg"), false)),
            (138, false) => Some((o.join("original").join("ending.ogg"), false)),
            _ => None,
        }
    }

    pub fn cue(&mut self, c: Cue) {
        match c {
            Cue::StopAll => self.mixer.lock().unwrap().stop_all(),
            Cue::Sound { res, freq, vol, channel } => {
                let ch = (channel & 3) as usize;
                if vol == 0 {
                    self.mixer.lock().unwrap().voices[ch] = None;
                    return;
                }
                let vol = vol.min(63);
                // the edition's pitch table starts one lower and skips
                // the period 170
                let mut f = freq.min(39).saturating_sub(1);
                if f >= 32 {
                    f += 1;
                }
                let path = self.wav_path(res);
                let Some(pcm) = self.load(path) else { return };
                let mut hz = PAULA as f64 / (PERIODS[f.min(39) as usize] as f64 * 2.0);
                if matches!(pcm.rate, 22050 | 44100 | 48000) {
                    hz *= pcm.rate as f64 / BASE_RATE;
                }
                let v = Voice { pcm, pos: 0.0, step: hz / RATE as f64, vol: vol as f32 / 64.0, looping: looping(res) };
                self.mixer.lock().unwrap().voices[ch] = Some(v);
            }
            Cue::Music { res, .. } => {
                if res == 5000 {
                    self.mixer.lock().unwrap().music = None;
                    return;
                }
                if res == 0 {
                    return;
                }
                let Some((path, looping)) = self.music_path(res) else {
                    log::debug!("music {res}: none in this edition");
                    return;
                };
                match Music::open(&path, looping) {
                    Ok(m) => self.mixer.lock().unwrap().music = Some(m),
                    Err(e) => log::warn!("music {res}: {e}"),
                }
            }
        }
    }
}

/// The mixer as a rodio source on the sound device.
struct Out {
    mixer: Arc<Mutex<Mixer>>,
    buf: Vec<f32>,
    at: usize,
}

impl Iterator for Out {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.at == self.buf.len() {
            match self.mixer.lock() {
                Ok(mut m) => m.render(&mut self.buf),
                Err(_) => self.buf.fill(0.0),
            }
            self.at = 0;
        }
        let s = self.buf[self.at];
        self.at += 1;
        Some(s)
    }
}

impl rodio::Source for Out {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> rodio::ChannelCount {
        std::num::NonZero::new(2).unwrap()
    }
    fn sample_rate(&self) -> rodio::SampleRate {
        std::num::NonZero::new(RATE).unwrap()
    }
    fn total_duration(&self) -> Option<std::time::Duration> {
        None
    }
}

/// The sound device with the mixer on it; None when there is no device.
pub fn open_device(mixer: Arc<Mutex<Mixer>>) -> Option<rodio::MixerDeviceSink> {
    match rodio::DeviceSinkBuilder::open_default_sink() {
        Ok(mut s) => {
            s.log_on_drop(false);
            // 512 frames: about 12 ms a refill
            s.mixer().add(Out { mixer, buf: vec![0.0; 1024], at: 1024 });
            Some(s)
        }
        Err(e) => {
            log::warn!("no sound device: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_8_bit_mono() {
        let mut b = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\xd7\x26\0\0\xd7\x26\0\0\x01\0\x08\0data\x03\0\0\0".to_vec();
        b.extend_from_slice(&[128, 255, 0]);
        let p = parse_wav(&b).unwrap();
        assert_eq!(p.rate, 9943);
        assert_eq!(p.frames(), 3);
        assert_eq!(p.data[0], 0.0);
        assert!(p.data[2] > 0.99 && p.data[3] > 0.99);
        assert_eq!(p.data[4], -1.0);
    }

    #[test]
    fn voice_ends_and_loop_wraps() {
        let pcm = Arc::new(Pcm { data: vec![0.5; 8], rate: 9943 });
        let mut m = Mixer::default();
        m.voices[0] = Some(Voice { pcm: pcm.clone(), pos: 0.0, step: 1.0, vol: 1.0, looping: false });
        m.voices[1] = Some(Voice { pcm, pos: 0.0, step: 1.0, vol: 0.5, looping: true });
        let mut out = vec![0.0; 20];
        m.render(&mut out);
        assert_eq!(out[0], 0.75);
        assert_eq!(out[10], 0.25);
        assert!(m.voices[0].is_none());
        assert!(m.voices[1].is_some());
    }

    #[test]
    fn pitch_table() {
        // index 31 is 180, the edition skips 170 above it
        assert_eq!(PAULA / (PERIODS[31] as u32 * 2), 19886);
    }
}
