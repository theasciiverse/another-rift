//! The bytecode machine.
//!
//! Another World is a program for a small virtual machine of Chahi's own
//! design (his Technical Book has one handwritten page per instruction):
//! 256 signed 16-bit variables, 64 cooperative tasks, a call stack, and
//! instructions that draw shapes, fill and copy pages, switch palettes and
//! play sounds. Each frame every live task runs until it yields; a task
//! that presents a page makes the game wait out its frame there.

use crate::resource::{Data, Part};
use crate::sound::Cue;
use crate::text::Text;
use crate::video::{Pt, Video};

pub const VAR_SCREEN_NUM: usize = 0x67;
pub const VAR_DIFFICULTY: usize = 0xBF;
/// 1 when the 20th Anniversary Edition's remastered sounds play
pub const VAR_REMASTERED_AUDIO: usize = 0xDE;
pub const VAR_HERO_POS_UP_DOWN: usize = 0xE5;
pub const VAR_SCROLL_Y: usize = 0xF9;
pub const VAR_HERO_ACTION: usize = 0xFA;
pub const VAR_HERO_POS_JUMP_DOWN: usize = 0xFB;
pub const VAR_HERO_POS_LEFT_RIGHT: usize = 0xFC;
pub const VAR_HERO_POS_MASK: usize = 0xFD;
pub const VAR_HERO_ACTION_POS_MASK: usize = 0xFE;
pub const VAR_PAUSE_SLICES: usize = 0xFF;

const TASKS: usize = 64;
const NONE: u16 = 0xFFFF;
const KILL: u16 = 0xFFFE;

/// The player's controls, as the bytecode reads them.
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Joy {
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
    pub action: bool,
}

/// Where frames go, and how long they stay.
pub trait Host {
    /// Show the front page; `frame_ms` is how long this frame should last
    /// from the previous one.
    fn present(&mut self, video: &Video, frame_ms: u32);
    /// Leave the task loop at once (the player quit).
    fn quit(&self) -> bool;
    /// A sound or music cue.
    fn sound(&mut self, _cue: Cue) {}
}

pub struct Vm {
    pub vars: [i16; 256],
    pc: [[u16; TASKS]; 2],
    state: [[u8; TASKS]; 2],
    stack: Vec<u16>,
    ip: usize,
    paused: bool,
    pub part: Part,
    next_part: u16,
    screen_num: i16,
    pub video: Video,
    data: Data,
    text: Text,
    /// instructions run this frame, a guard against a runaway task
    steps: u64,
    pub frames: u64,
    /// the remastered audio of the 20th Anniversary Edition (variable 0xDE)
    pub remastered_audio: bool,
    /// a part started: stop every sound before its first frame
    stop_sound: bool,
}

impl Vm {
    pub fn new(data: Data, start: u16, difficulty: i16, lang: &str, remastered_audio: bool) -> Result<Vm, String> {
        let part = data.load_part(start)?;
        let text = Text::load(data.root(), lang);
        let mut vm = Vm {
            vars: [0; 256],
            pc: [[NONE; TASKS]; 2],
            state: [[0; TASKS]; 2],
            stack: Vec::with_capacity(64),
            ip: 0,
            paused: false,
            part,
            next_part: 0,
            screen_num: -1,
            video: Video::new(),
            data,
            text,
            steps: 0,
            frames: 0,
            remastered_audio,
            stop_sound: false,
        };
        vm.vars[VAR_DIFFICULTY] = difficulty;
        vm.restart(start)?;
        Ok(vm)
    }

    fn restart(&mut self, id: u16) -> Result<(), String> {
        if id != self.part.id {
            self.part = self.data.load_part(id)?;
        }
        self.pc = [[NONE; TASKS]; 2];
        self.state = [[0; TASKS]; 2];
        self.pc[0][0] = 0;
        self.screen_num = -1;
        self.vars[VAR_REMASTERED_AUDIO] = self.remastered_audio as i16;
        self.stop_sound = true;
        log::info!("start part {id}");
        Ok(())
    }

    fn byte(&mut self) -> u8 {
        let b = self.part.code.get(self.ip).copied().unwrap_or(0);
        self.ip += 1;
        b
    }

    fn word(&mut self) -> u16 {
        ((self.byte() as u16) << 8) | self.byte() as u16
    }

    /// Start of a frame: switch part if asked, apply task changes.
    pub fn setup_tasks(&mut self) -> Result<(), String> {
        if self.next_part != 0 {
            let p = self.next_part;
            self.next_part = 0;
            self.restart(p)?;
        }
        for i in 0..TASKS {
            self.state[0][i] = self.state[1][i];
            let n = self.pc[1][i];
            if n != NONE {
                self.pc[0][i] = if n == KILL { NONE } else { n };
                self.pc[1][i] = NONE;
            }
        }
        Ok(())
    }

    /// The controls into the variables the scripts read.
    pub fn update_input(&mut self, j: Joy) {
        let (mut lr, mut m, mut ud, mut jd) = (0i16, 0i16, 0i16, 0i16);
        if j.right {
            lr = 1;
            m |= 1;
        }
        if j.left {
            lr = -1;
            m |= 2;
        }
        if j.down {
            ud = 1;
            jd = 1;
            m |= 4;
        }
        if j.up {
            ud = -1;
            jd = -1;
            m |= 8;
        }
        self.vars[VAR_HERO_POS_UP_DOWN] = ud;
        self.vars[VAR_HERO_POS_JUMP_DOWN] = jd;
        self.vars[VAR_HERO_POS_LEFT_RIGHT] = lr;
        self.vars[VAR_HERO_POS_MASK] = m;
        if j.action {
            m |= 0x80;
        }
        self.vars[VAR_HERO_ACTION] = j.action as i16;
        self.vars[VAR_HERO_ACTION_POS_MASK] = m;
    }

    pub fn run_tasks(&mut self, host: &mut dyn Host) {
        if std::mem::take(&mut self.stop_sound) {
            host.sound(Cue::StopAll);
        }
        for i in 0..TASKS {
            if host.quit() {
                return;
            }
            if self.state[0][i] != 0 || self.pc[0][i] == NONE {
                continue;
            }
            self.ip = self.pc[0][i] as usize;
            self.stack.clear();
            self.paused = false;
            self.steps = 0;
            self.execute(host);
            self.pc[0][i] = self.ip as u16;
        }
    }

    fn execute(&mut self, host: &mut dyn Host) {
        while !self.paused {
            self.steps += 1;
            if self.steps > 2_000_000 {
                log::error!("task ran 2 million instructions without yielding at {:#x}; stopping it", self.ip);
                self.ip = NONE as usize;
                return;
            }
            let at = self.ip;
            let op = self.byte();
            if op & 0x80 != 0 {
                let off = (((op as u16) << 8) | self.byte() as u16) << 1;
                let mut pt = Pt { x: self.byte() as i16, y: self.byte() as i16 };
                let h = pt.y - 199;
                if h > 0 {
                    pt.y = 199;
                    pt.x += h;
                }
                self.video.draw_shape(&self.part.video1, off, 0xFF, 64, pt);
            } else if op & 0x40 != 0 {
                self.draw_op(op);
            } else {
                self.op(op, at, host);
            }
        }
    }

    fn draw_op(&mut self, op: u8) {
        let off = self.word() << 1;
        let mut x = self.byte() as i16;
        if op & 0x20 == 0 {
            if op & 0x10 == 0 {
                x = (x << 8) | self.byte() as i16;
            } else {
                x = self.vars[x as usize];
            }
        } else if op & 0x10 != 0 {
            x += 0x100;
        }
        let mut y = self.byte() as i16;
        if op & 8 == 0 {
            if op & 4 == 0 {
                y = (y << 8) | self.byte() as i16;
            } else {
                y = self.vars[y as usize];
            }
        }
        let mut zoom = 64u16;
        let mut bank2 = false;
        if op & 2 == 0 {
            if op & 1 != 0 {
                zoom = self.vars[self.byte() as usize] as u16;
            }
        } else if op & 1 != 0 {
            bank2 = true;
        } else {
            zoom = self.byte() as u16;
        }
        let pt = Pt { x, y };
        if bank2 {
            self.video.draw_shape(&self.part.video2, off, 0xFF, zoom, pt);
        } else {
            self.video.draw_shape(&self.part.video1, off, 0xFF, zoom, pt);
        }
    }

    fn jump(&mut self) {
        self.ip = self.word() as usize;
    }

    fn op(&mut self, op: u8, at: usize, host: &mut dyn Host) {
        match op {
            0x00 => {
                let i = self.byte() as usize;
                self.vars[i] = self.word() as i16;
            }
            0x01 => {
                let (i, j) = (self.byte() as usize, self.byte() as usize);
                self.vars[i] = self.vars[j];
            }
            0x02 => {
                let (i, j) = (self.byte() as usize, self.byte() as usize);
                self.vars[i] = self.vars[i].wrapping_add(self.vars[j]);
            }
            0x03 => {
                let i = self.byte() as usize;
                self.vars[i] = self.vars[i].wrapping_add(self.word() as i16);
            }
            0x04 => {
                let off = self.word();
                if self.stack.len() >= 64 {
                    log::error!("call stack overflow at {at:#x}");
                    self.paused = true;
                    return;
                }
                self.stack.push(self.ip as u16);
                self.ip = off as usize;
            }
            0x05 => match self.stack.pop() {
                Some(r) => self.ip = r as usize,
                None => {
                    log::error!("return with empty stack at {at:#x}");
                    self.paused = true;
                }
            },
            0x06 => self.paused = true,
            0x07 => self.jump(),
            0x08 => {
                let i = self.byte() as usize;
                let n = self.word();
                if i < TASKS {
                    self.pc[1][i] = n;
                }
            }
            0x09 => {
                let i = self.byte() as usize;
                self.vars[i] = self.vars[i].wrapping_sub(1);
                if self.vars[i] != 0 {
                    self.jump();
                } else {
                    self.word();
                }
            }
            0x0A => self.cond_jump(),
            0x0B => {
                let n = (self.word() >> 8) as u8;
                self.video.next_pal = n;
            }
            0x0C => {
                let (start, end, state) = (self.byte() as usize, self.byte() as usize, self.byte());
                if end < start || end >= TASKS {
                    log::warn!("task range {start}..{end} at {at:#x}");
                    return;
                }
                for t in start..=end {
                    if state == 2 {
                        self.pc[1][t] = KILL;
                    } else if state < 2 {
                        self.state[1][t] = state;
                    }
                }
            }
            0x0D => {
                let p = self.byte();
                self.video.select_page(p);
            }
            0x0E => {
                let (p, c) = (self.byte(), self.byte());
                self.video.fill_page(p, c);
            }
            0x0F => {
                let (s, d) = (self.byte(), self.byte());
                self.video.copy_page(s, d, self.vars[VAR_SCROLL_Y]);
            }
            0x10 => {
                let p = self.byte();
                self.video.update_display(p, &self.part.palette);
                let slices = self.vars[VAR_PAUSE_SLICES].max(0) as u32;
                self.vars[0xF7] = 0;
                self.frames += 1;
                if self.frames % 25 == 0 {
                    log::debug!(
                        "state: frame {} part {} screen {} pause {} hero lr {} ud {} action {}",
                        self.frames,
                        self.part.id,
                        self.vars[VAR_SCREEN_NUM],
                        slices,
                        self.vars[VAR_HERO_POS_LEFT_RIGHT],
                        self.vars[VAR_HERO_POS_UP_DOWN],
                        self.vars[VAR_HERO_ACTION]
                    );
                }
                host.present(&self.video, slices * 20);
            }
            0x11 => {
                self.ip = NONE as usize;
                self.paused = true;
            }
            0x12 => {
                let id = self.word();
                let (x, y, c) = (self.byte(), self.byte(), self.byte());
                match self.text.get(id) {
                    Some(s) => self.video.draw_string(&self.text.glyphs, s, x as u16, y as u16, c),
                    None => log::warn!("string {id:#x} unknown"),
                }
            }
            0x13 => {
                let (i, j) = (self.byte() as usize, self.byte() as usize);
                self.vars[i] = self.vars[i].wrapping_sub(self.vars[j]);
            }
            0x14 => {
                let i = self.byte() as usize;
                self.vars[i] = (self.vars[i] as u16 & self.word()) as i16;
            }
            0x15 => {
                let i = self.byte() as usize;
                self.vars[i] = (self.vars[i] as u16 | self.word()) as i16;
            }
            0x16 => {
                let i = self.byte() as usize;
                self.vars[i] = (self.vars[i] as u16).wrapping_shl(self.word() as u32) as i16;
            }
            0x17 => {
                let i = self.byte() as usize;
                self.vars[i] = (self.vars[i] as u16).wrapping_shr(self.word() as u32) as i16;
            }
            0x18 => {
                let res = self.word();
                let (freq, vol, ch) = (self.byte(), self.byte(), self.byte());
                host.sound(Cue::Sound { res, freq, vol, channel: ch });
            }
            0x19 => {
                let num = self.word();
                self.update_resources(num, host);
            }
            0x1A => {
                let res = self.word();
                let (delay, pos) = (self.word(), self.byte());
                host.sound(Cue::Music { res, delay, pos });
            }
            _ => {
                log::error!("unknown opcode {op:#x} at {at:#x}; stopping the task");
                self.ip = NONE as usize;
                self.paused = true;
            }
        }
    }

    fn cond_jump(&mut self) {
        let op = self.byte();
        let var = self.byte() as usize;
        let b = self.vars[var];
        let a = if op & 0x80 != 0 {
            self.vars[self.byte() as usize]
        } else if op & 0x40 != 0 {
            self.word() as i16
        } else {
            self.byte() as i16
        };
        let yes = match op & 7 {
            0 => b == a,
            1 => b != a,
            2 => b > a,
            3 => b >= a,
            4 => b < a,
            5 => b <= a,
            c => {
                log::warn!("condition {c} unknown");
                false
            }
        };
        if yes {
            self.jump();
            if var == VAR_SCREEN_NUM && self.screen_num != self.vars[VAR_SCREEN_NUM] {
                self.screen_num = self.vars[VAR_SCREEN_NUM];
                self.fix_palette();
            }
        } else {
            self.word();
        }
    }

    /// Two screens show a bitmap whose palette the scripts never set.
    fn fix_palette(&mut self) {
        let pal = match (self.part.id, self.screen_num) {
            (16004, 0x47) => 8,
            (16006, 0x4A) => 1,
            _ => return,
        };
        self.video.change_palette(pal, &self.part.palette);
    }

    fn update_resources(&mut self, num: u16, host: &mut dyn Host) {
        if num > 16000 {
            self.next_part = num;
        } else if num == 0 {
            host.sound(Cue::StopAll);
        } else if num >= 2000 {
            // remastered extras of the 20th Anniversary Edition
            log::debug!("resource {num} skipped (remastered extra)");
        } else if Data::is_bitmap(num) {
            match self.data.bitmap(num) {
                Some(px) => self.video.draw_bitmap(&px),
                None => log::warn!("bitmap {num} missing"),
            }
        } else {
            log::trace!("resource {num} (sound or music)");
        }
    }
}
