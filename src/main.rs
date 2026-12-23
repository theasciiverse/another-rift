//! Another Rift: Eric Chahi's Another World (1991) in the terminal.
//!
//! A new engine for the game's own bytecode and polygons, which it reads
//! from the player's copy of the 20th Anniversary Edition.

mod input;
mod install;
mod mosaic;
mod render;
mod resource;
mod setup;
mod sound;
mod text;
mod video;
mod vm;

use input::{Cmd, Input};
use ratatui::crossterm::event::{self, Event, KeyboardEnhancementFlags, PushKeyboardEnhancementFlags, PopKeyboardEnhancementFlags};
use ratatui::crossterm::{execute, terminal};
use ratatui::style::Color;
use render::Layout;
use resource::Data;
use sound::{Cue, Sound, Track};
use std::io::{IsTerminal, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use video::{Video, H, W};
use vm::{Host, Vm};

const USAGE: &str = "usage: another-rift [--data DIR] [--part 16001..16009 [--pos N]] [--difficulty 0|1|2] [--lang en|fr|de|es|it] [--seconds N]
       another-rift --dump DIR --frames N [--every K] [--cells COLSxROWS] [--wav FILE]
           (frames as PPM images, no terminal; --cells draws the picture as a terminal shows it, Mosaic or Braille as --picture says;
            --wav writes the sound of those frames, in step with them)

The game data is your own 20th Anniversary Edition (GOG or Steam). It is
found through --data, $ANOTHER_RIFT_DATA, ./data, ~/.local/share/another-rift,
and where GOG and Steam install the game. Without it, the first screen asks
for it.

       another-rift --install FILE
           unpack the game from GOG's installer (the Linux .sh, or the Windows
           .exe with innoextract) into ~/.local/share/another-rift

--picture mosaic|braille   how the picture is drawn (default mosaic; V switches)
--sound remastered|original|off
                           the edition's remastered sound and music (default),
                           the 1991 sounds, or none

Keys: arrows (or WASD) move, Space or Enter is the button, V switches the
picture, P pauses, Q or Esc quits.";

struct Args {
    data: Option<PathBuf>,
    part: u16,
    difficulty: i16,
    lang: String,
    dump: Option<PathBuf>,
    frames: u64,
    every: u64,
    cells: Option<(u16, u16)>,
    seconds: Option<u64>,
    /// checkpoint within the part (the game's variable 0), as its codes use
    pos: Option<i16>,
    /// None: no sound
    sound: Option<Track>,
    wav: Option<PathBuf>,
}

fn parse_args() -> Result<Args, String> {
    let mut a = Args { data: None, part: resource::PART_INTRO, difficulty: 1, lang: "en".into(), dump: None, frames: 600, every: 1, cells: None, seconds: None, pos: None, sound: Some(Track::Remastered), wav: None };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut val = |name: &str| it.next().ok_or(format!("{name} needs a value"));
        match arg.as_str() {
            "--data" => a.data = Some(PathBuf::from(val("--data")?)),
            "--part" => a.part = val("--part")?.parse().map_err(|_| "--part takes a number")?,
            "--install" => {
                let f = PathBuf::from(val("--install")?);
                match install::install(&f) {
                    Ok(d) => {
                        println!("Another World installed in {}. Start another-rift to play.", d.display());
                        std::process::exit(0);
                    }
                    Err(e) => return Err(e),
                }
            }
            "--pos" => a.pos = Some(val("--pos")?.parse().map_err(|_| "--pos takes a number")?),
            "--difficulty" => a.difficulty = val("--difficulty")?.parse().map_err(|_| "--difficulty takes 0, 1 or 2")?,
            "--lang" => a.lang = val("--lang")?,
            "--dump" => a.dump = Some(PathBuf::from(val("--dump")?)),
            "--frames" => a.frames = val("--frames")?.parse().map_err(|_| "--frames takes a number")?,
            "--every" => a.every = val("--every")?.parse::<u64>().map_err(|_| "--every takes a number")?.max(1),
            "--picture" => match val("--picture")?.as_str() {
                "mosaic" => render::set_mosaic(true),
                "braille" => render::set_mosaic(false),
                _ => return Err("--picture takes mosaic or braille".into()),
            },
            "--sound" => a.sound = match val("--sound")?.as_str() {
                "remastered" => Some(Track::Remastered),
                "original" => Some(Track::Original),
                "off" => None,
                _ => return Err("--sound takes remastered, original or off".into()),
            },
            "--wav" => a.wav = Some(PathBuf::from(val("--wav")?)),
            "--seconds" => a.seconds = Some(val("--seconds")?.parse().map_err(|_| "--seconds takes a number")?),
            "--cells" => {
                let v = val("--cells")?;
                let (c, r) = v.split_once('x').ok_or("--cells takes COLSxROWS")?;
                a.cells = Some((c.parse().map_err(|_| "bad --cells")?, r.parse().map_err(|_| "bad --cells")?));
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            _ => return Err(format!("unknown argument {arg}\n\n{USAGE}")),
        }
    }
    Ok(a)
}

fn find_data(arg: Option<&Path>) -> Result<Data, String> {
    if let Some(d) = arg {
        return Data::open(d);
    }
    let mut tried = Vec::new();
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Ok(d) = std::env::var("ANOTHER_RIFT_DATA") {
        dirs.push(d.into());
    }
    dirs.push("data".into());
    if let Ok(exe) = std::env::current_exe() {
        if let Some(p) = exe.parent() {
            dirs.push(p.join("data"));
        }
    }
    dirs.extend(install::own_dir());
    dirs.extend(install::remembered());
    for d in dirs {
        match Data::open(&d) {
            Ok(data) => return Ok(data),
            Err(e) => tried.push(e),
        }
    }
    // where GOG and Steam install it, a few folders down
    for d in install::store_dirs() {
        if let Some(root) = install::find_root(&d, 4) {
            return Data::open(&root);
        }
        tried.push(format!("no game data under {}", d.display()));
    }
    Err(format!(
        "{}\n\nAnother Rift plays your own copy of Another World, 20th Anniversary Edition (GOG or Steam).\n\
         With GOG's installer:   another-rift --install gog_another_world_*.sh  (or setup_another_world_*.exe, with innoextract)\n\
         With the game installed somewhere else:   another-rift --data FOLDER",
        tried.join("\n")
    ))
}

/// Frames to PPM files, as fast as the machine runs.
struct DumpHost {
    dir: PathBuf,
    every: u64,
    n: u64,
    limit: u64,
    /// game time in milliseconds, from the frame lengths
    ms: u64,
    cells: Option<(u16, u16)>,
    /// with --wav: the sound, rendered frame by frame into `pcm`
    sound: Option<Sound>,
    pcm: Vec<f32>,
    /// output frames owed, carried between game frames (44.1 per ms)
    owed: f64,
}

/// 16-bit stereo WAV at the mixer's rate.
fn write_wav(path: &Path, pcm: &[f32]) -> std::io::Result<()> {
    let n = (pcm.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + n as usize);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + n).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&sound::RATE.to_le_bytes());
    b.extend_from_slice(&(sound::RATE * 4).to_le_bytes());
    b.extend_from_slice(&4u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&n.to_le_bytes());
    for &s in pcm {
        b.extend_from_slice(&((s * 32767.0) as i16).to_le_bytes());
    }
    std::fs::write(path, b)
}

/// The Braille view as an image, the way a terminal shows it: cells of
/// 10x20 pixels on the cell's background, each raised dot a round dot in
/// the foreground colour.
fn braille_ppm(v: &Video, cols: u16, rows: u16) -> Vec<u8> {
    const CW: usize = 10;
    const CH: usize = 20;
    let lay = Layout::fit(cols, rows);
    let mosaic = render::mosaic();
    let cells = render::render(v.front_page(), &v.palette, lay);
    let (w, h) = (cols as usize * CW, rows as usize * CH);
    let mut img = vec![0u8; w * h * 3];
    for (i, c) in cells.iter().enumerate() {
        let cx = (lay.x as usize + i % lay.cols as usize) * CW;
        let cy = (lay.y as usize + i / lay.cols as usize) * CH;
        let bits = if c.ch == ' ' || mosaic { 0 } else { c.ch as u32 - 0x2800 };
        for py in 0..CH {
            for px in 0..CW {
                if mosaic {
                    let (x, y) = ((px as f64 + 0.5) / CW as f64, (py as f64 + 0.5) / CH as f64);
                    let col = if mosaic::covers(c.ch, x, y) { c.fg } else { c.bg };
                    let o = ((cy + py) * w + cx + px) * 3;
                    img[o..o + 3].copy_from_slice(&col);
                    continue;
                }
                let (dc, dr) = (px / 5, py / 5);
                let bit = [[0x01, 0x02, 0x04, 0x40], [0x08, 0x10, 0x20, 0x80]][dc][dr];
                // distance from the dot's centre, in tenths of a pixel
                let (ox, oy) = ((px % 5) as i32 * 10 - 20, (py % 5) as i32 * 10 - 20);
                let on = bits & bit != 0 && ox * ox + oy * oy <= 19 * 19;
                let col = if on { c.fg } else { c.bg };
                let o = ((cy + py) * w + cx + px) * 3;
                img[o..o + 3].copy_from_slice(&col);
            }
        }
    }
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    out.extend_from_slice(&img);
    out
}

impl Host for DumpHost {
    fn present(&mut self, v: &Video, frame_ms: u32) {
        if self.n % self.every == 0 {
            let p = self.dir.join(format!("frame_{:05}.ppm", self.n));
            let out = match self.cells {
                Some((c, r)) => braille_ppm(v, c, r),
                None => {
                    let mut out = format!("P6\n{W} {H}\n255\n").into_bytes();
                    for &px in v.front_page() {
                        out.extend_from_slice(&v.palette[(px & 15) as usize]);
                    }
                    out
                }
            };
            if let Err(e) = std::fs::write(&p, out) {
                log::error!("{}: {e}", p.display());
            }
        }
        self.ms += frame_ms as u64;
        if let Some(snd) = self.sound.as_ref() {
            self.owed += frame_ms as f64 * sound::RATE as f64 / 1000.0;
            let n = self.owed as usize;
            self.owed -= n as f64;
            let at = self.pcm.len();
            self.pcm.resize(at + n * 2, 0.0);
            snd.mixer.lock().unwrap().render(&mut self.pcm[at..]);
        }
        if self.n % self.every == 0 {
            // ffmpeg concat list: each kept frame with how long it shows
            let line = format!("file 'frame_{:05}.ppm'\nduration {:.3}\n", self.n, (frame_ms.max(1) as u64 * self.every) as f64 / 1000.0);
            let p = self.dir.join("frames.txt");
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&p) {
                let _ = f.write_all(line.as_bytes());
            }
        }
        self.n += 1;
    }
    fn quit(&self) -> bool {
        self.n >= self.limit
    }
    fn sound(&mut self, cue: Cue) {
        log::debug!("[{} ms] {cue:?}", self.ms);
        if let Some(s) = self.sound.as_mut() {
            s.cue(cue);
        }
    }
}

struct TermHost {
    term: ratatui::DefaultTerminal,
    input: Input,
    last: Instant,
    quit: bool,
    paused: bool,
    /// stop by itself at this time (for recordings)
    end: Option<Instant>,
    sound: Option<Sound>,
    /// the sound device; dropping it ends the sound
    _device: Option<rodio::MixerDeviceSink>,
}

impl TermHost {
    fn draw(&mut self, v: &Video) {
        let page = v.front_page();
        let pal = v.palette;
        let res = self.term.draw(|f| {
            let area = f.area();
            let lay = Layout::fit(area.width, area.height);
            let cells = render::render(page, &pal, lay);
            let buf = f.buffer_mut();
            for (i, c) in cells.iter().enumerate() {
                let x = lay.x + (i % lay.cols as usize) as u16;
                let y = lay.y + (i / lay.cols as usize) as u16;
                let [r, g, b] = c.fg;
                let [br, bg, bb] = c.bg;
                buf[(x, y)].set_char(c.ch).set_fg(Color::Rgb(r, g, b)).set_bg(Color::Rgb(br, bg, bb));
            }
        });
        if let Err(e) = res {
            log::error!("draw: {e}");
            self.quit = true;
        }
    }

    /// Read keys until `deadline`.
    fn pump(&mut self, deadline: Instant) {
        loop {
            let now = Instant::now();
            let wait = deadline.saturating_duration_since(now);
            match event::poll(wait) {
                Ok(true) => match event::read() {
                    Ok(Event::Key(k)) => self.input.key(k),
                    Ok(Event::Resize(..)) => {
                        let _ = self.term.clear();
                    }
                    _ => {}
                },
                Ok(false) => {}
                Err(e) => {
                    log::error!("input: {e}");
                    self.quit = true;
                }
            }
            for c in self.input.cmds.drain(..) {
                log::info!("command {c:?}");
                match c {
                    Cmd::Quit => self.quit = true,
                    Cmd::Pause => {
                        self.paused = !self.paused;
                        if let Some(s) = self.sound.as_ref() {
                            s.mixer.lock().unwrap().paused = self.paused;
                        }
                    }
                    Cmd::Picture => {
                        render::set_mosaic(!render::mosaic());
                        let _ = self.term.clear();
                    }
                }
            }
            if self.end.is_some_and(|e| Instant::now() >= e) {
                self.quit = true;
            }
            if self.quit || (Instant::now() >= deadline && !self.paused) {
                return;
            }
        }
    }
}

impl Host for TermHost {
    fn present(&mut self, v: &Video, frame_ms: u32) {
        self.draw(v);
        let deadline = self.last + Duration::from_millis(frame_ms as u64);
        self.pump(deadline);
        self.last = Instant::now();
    }
    fn quit(&self) -> bool {
        self.quit
    }
    fn sound(&mut self, cue: Cue) {
        log::debug!("{cue:?}");
        if let Some(s) = self.sound.as_mut() {
            s.cue(cue);
        }
    }
}

fn run() -> Result<(), String> {
    let args = parse_args()?;
    let interactive = args.data.is_none() && args.dump.is_none() && std::io::stdout().is_terminal();
    let data = match find_data(args.data.as_deref()) {
        Ok(d) => d,
        // no copy of the game yet: say so on screen and take it there
        Err(e) if interactive => {
            log::info!("{e}");
            match setup::run()? {
                Some(root) => Data::open(&root)?,
                None => return Ok(()),
            }
        }
        Err(e) => return Err(e),
    };
    let root = data.root().to_path_buf();
    let remastered = args.sound != Some(Track::Original);
    let mut vm = Vm::new(data, args.part, args.difficulty, &args.lang, remastered)?;
    if let Some(p) = args.pos {
        vm.vars[0] = p;
    }

    if let Some(dir) = args.dump {
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let sound = match (&args.wav, args.sound) {
            (Some(_), Some(t)) => Some(Sound::new(&root, t)),
            _ => None,
        };
        let mut host = DumpHost { dir, every: args.every, n: 0, limit: args.frames, ms: 0, cells: args.cells, sound, pcm: Vec::new(), owed: 0.0 };
        while !host.quit() {
            vm.setup_tasks()?;
            vm.run_tasks(&mut host);
        }
        if let (Some(w), Some(_)) = (&args.wav, host.sound.as_ref()) {
            write_wav(w, &host.pcm).map_err(|e| format!("{}: {e}", w.display()))?;
        }
        println!("{} frames, {:.1} s of game time", host.n, host.ms as f64 / 1000.0);
        return Ok(());
    }

    // the device first, so nothing it prints lands on the picture
    let sound = args.sound.map(|t| Sound::new(&root, t));
    let device = sound.as_ref().and_then(|s| sound::open_device(s.mixer.clone()));
    let exact = terminal::supports_keyboard_enhancement().unwrap_or(false);
    let term = ratatui::init();
    if exact {
        let _ = execute!(
            std::io::stdout(),
            PushKeyboardEnhancementFlags(
                KeyboardEnhancementFlags::DISAMBIGUATE_ESCAPE_CODES | KeyboardEnhancementFlags::REPORT_EVENT_TYPES
            )
        );
    }
    log::info!("keys: {}", if exact { "exact (kitty protocol)" } else { "timing (press and repeat)" });
    let mut host = TermHost {
        term,
        input: Input::new(exact),
        last: Instant::now(),
        quit: false,
        paused: false,
        end: args.seconds.map(|s| Instant::now() + Duration::from_secs(s)),
        sound,
        _device: device,
    };
    let mut result = Ok(());
    while !host.quit {
        if let Err(e) = vm.setup_tasks() {
            result = Err(e);
            break;
        }
        vm.update_input(host.input.joy());
        vm.run_tasks(&mut host);
    }
    if exact {
        let _ = execute!(std::io::stdout(), PopKeyboardEnhancementFlags);
    }
    ratatui::restore();
    let _ = std::io::stdout().flush();
    log::info!("{} frames shown", vm.frames);
    result
}

fn main() {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    if let Err(e) = run() {
        eprintln!("another-rift: {e}");
        std::process::exit(1);
    }
}
