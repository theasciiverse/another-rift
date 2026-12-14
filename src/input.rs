//! Keys to the game's joystick.
//!
//! Lester needs held keys: he runs while a direction is held and charges
//! his gun while the button is held. Terminals that speak the kitty
//! keyboard protocol report releases, so holds are exact. Others only send
//! presses and the OS key repeat; there a key counts as held while its
//! repeats keep coming (the approach Prince of Braille uses).

use crate::vm::Joy;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use std::time::{Duration, Instant};

/// How long one press counts as held before repeats prove it.
const PRE_REPEAT: Duration = Duration::from_millis(550);
/// Gap between repeats after which the key counts as released.
const RELEASE: Duration = Duration::from_millis(140);

#[derive(Clone, Copy, Default)]
struct Hold {
    down: bool,
    last: Option<Instant>,
    count: u32,
}

impl Hold {
    fn press(&mut self, now: Instant, exact: bool) {
        if exact {
            self.down = true;
            return;
        }
        self.count = match self.last {
            Some(l) if now.duration_since(l) <= PRE_REPEAT + RELEASE => self.count + 1,
            _ => 1,
        };
        self.last = Some(now);
    }

    fn release(&mut self) {
        *self = Hold::default();
    }

    fn held(&self, now: Instant, exact: bool) -> bool {
        if exact {
            return self.down;
        }
        let Some(l) = self.last else { return false };
        now.duration_since(l) <= if self.count >= 2 { RELEASE } else { PRE_REPEAT }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    Quit,
    Pause,
    /// V: Mosaic or Braille
    Picture,
}

pub struct Input {
    pub exact: bool,
    left: Hold,
    right: Hold,
    up: Hold,
    down: Hold,
    action: Hold,
    pub cmds: Vec<Cmd>,
}

impl Input {
    pub fn new(exact: bool) -> Input {
        Input {
            exact,
            left: Hold::default(),
            right: Hold::default(),
            up: Hold::default(),
            down: Hold::default(),
            action: Hold::default(),
            cmds: Vec::new(),
        }
    }

    pub fn key(&mut self, k: KeyEvent) {
        log::debug!("key {:?} {:?} {:?}", k.code, k.kind, k.modifiers);
        let now = Instant::now();
        if k.code == KeyCode::Char('c') && k.modifiers.contains(KeyModifiers::CONTROL) {
            self.cmds.push(Cmd::Quit);
            return;
        }
        let hold = match k.code {
            KeyCode::Left | KeyCode::Char('a') => &mut self.left,
            KeyCode::Right | KeyCode::Char('d') => &mut self.right,
            KeyCode::Up | KeyCode::Char('w') => &mut self.up,
            KeyCode::Down | KeyCode::Char('s') => &mut self.down,
            KeyCode::Char(' ') | KeyCode::Enter => &mut self.action,
            KeyCode::Esc | KeyCode::Char('q') => {
                if k.kind == KeyEventKind::Press {
                    self.cmds.push(Cmd::Quit);
                }
                return;
            }
            KeyCode::Char('p') => {
                if k.kind == KeyEventKind::Press {
                    self.cmds.push(Cmd::Pause);
                }
                return;
            }
            KeyCode::Char('v') => {
                if k.kind == KeyEventKind::Press {
                    self.cmds.push(Cmd::Picture);
                }
                return;
            }
            _ => return,
        };
        match k.kind {
            KeyEventKind::Release => hold.release(),
            _ => hold.press(now, self.exact),
        }
    }

    pub fn joy(&self) -> Joy {
        let now = Instant::now();
        let e = self.exact;
        Joy {
            left: self.left.held(now, e),
            right: self.right.held(now, e),
            up: self.up.held(now, e),
            down: self.down.held(now, e),
            action: self.action.held(now, e),
        }
    }
}
