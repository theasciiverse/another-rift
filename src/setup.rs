//! The first screen when no copy of the game is found: says plainly that
//! the player's own Another World is needed, where to get it, and takes
//! the installer or the game folder there and then.

use crate::install;
use ratatui::crossterm::event::{self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::crossterm::execute;
use ratatui::layout::{Alignment, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Clear, Padding, Paragraph, Wrap};
use ratatui::Frame;
use std::path::{Path, PathBuf};

pub const GOG: &str = "https://www.gog.com/en/game/another_world_20th_anniversary_edition";

const TEAL: Color = Color::Rgb(90, 200, 220);
const AMBER: Color = Color::Rgb(255, 190, 80);
const TEXT: Color = Color::Rgb(205, 210, 225);
const DIM: Color = Color::Rgb(125, 132, 155);
const RED: Color = Color::Rgb(255, 120, 110);
const BACK: Color = Color::Rgb(10, 12, 24);

struct Setup {
    found: Vec<PathBuf>,
    sel: usize,
    path: String,
    error: Option<String>,
    busy: bool,
}

/// Runs the screen. Some(folder) when the game is in place, None when the
/// player leaves.
pub fn run() -> Result<Option<PathBuf>, String> {
    let mut term = ratatui::init();
    let _ = execute!(std::io::stdout(), EnableBracketedPaste);
    let r = screen(&mut term);
    let _ = execute!(std::io::stdout(), DisableBracketedPaste);
    ratatui::restore();
    r
}

fn screen(term: &mut ratatui::DefaultTerminal) -> Result<Option<PathBuf>, String> {
    let mut s = Setup { found: install::installers(), sel: 0, path: String::new(), error: None, busy: false };
    log::info!("setup screen, {} installers found", s.found.len());
    loop {
        term.draw(|f| draw(f, &s)).map_err(|e| e.to_string())?;
        match event::read().map_err(|e| e.to_string())? {
            Event::Paste(t) => {
                s.path.push_str(t.trim_matches(['\r', '\n']));
                s.error = None;
            }
            Event::Key(k) if k.kind != KeyEventKind::Release => {
                log::debug!("setup key {:?} {:?}", k.code, k.modifiers);
                let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
                match k.code {
                    KeyCode::Esc => return Ok(None),
                    KeyCode::Char('c') if ctrl => return Ok(None),
                    KeyCode::Char('u') if ctrl => s.path.clear(),
                    KeyCode::Char(c) if !ctrl => {
                        s.path.push(c);
                        s.error = None;
                    }
                    KeyCode::Backspace => {
                        s.path.pop();
                    }
                    KeyCode::Up => s.sel = s.sel.saturating_sub(1),
                    KeyCode::Down => s.sel = (s.sel + 1).min(s.found.len().saturating_sub(1)),
                    KeyCode::Enter => {
                        let pick = if s.path.trim().is_empty() { s.found.get(s.sel).cloned() } else { Some(clean_path(&s.path)) };
                        let Some(p) = pick else {
                            // nothing given: look again, the game may be there now
                            if let Some(root) = install::find_installed() {
                                return Ok(Some(root));
                            }
                            s.found = install::installers();
                            s.sel = 0;
                            if s.found.is_empty() {
                                s.error = Some("Looked again: still no copy of Another World here.".into());
                            }
                            continue;
                        };
                        s.busy = true;
                        s.error = None;
                        term.draw(|f| draw(f, &s)).map_err(|e| e.to_string())?;
                        match install::add(&p) {
                            Ok(root) => return Ok(Some(root)),
                            Err(e) => {
                                log::warn!("setup: {e}");
                                s.error = Some(e);
                            }
                        }
                        s.busy = false;
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

/// A path as people paste or drop it: quoted, file://, with escaped
/// spaces, or starting with ~.
fn clean_path(raw: &str) -> PathBuf {
    let t = raw.trim();
    let quoted = t.len() >= 2 && ((t.starts_with('\'') && t.ends_with('\'')) || (t.starts_with('"') && t.ends_with('"')));
    let mut t = if quoted { t[1..t.len() - 1].to_string() } else { t.to_string() };
    if let Some(u) = t.strip_prefix("file://") {
        t = percent_decode(u);
    } else if !quoted && !cfg!(windows) {
        let mut out = String::new();
        let mut it = t.chars();
        while let Some(c) = it.next() {
            out.push(if c == '\\' { it.next().unwrap_or('\\') } else { c });
        }
        t = out;
    }
    if let (Some(rest), Some(h)) = (t.strip_prefix("~/"), install::home()) {
        return h.join(rest);
    }
    PathBuf::from(t)
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if let (b'%', Some(h), Some(l)) = (b[i], b.get(i + 1).and_then(|&c| hex(c)), b.get(i + 2).and_then(|&c| hex(c))) {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The end of a long path, so the file name stays in view.
fn tail(s: &str, width: usize) -> String {
    let n = s.chars().count();
    if n <= width {
        return s.to_string();
    }
    let keep = width.saturating_sub(3);
    format!("...{}", s.chars().skip(n - keep).collect::<String>())
}

fn name(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn draw(f: &mut Frame, s: &Setup) {
    let area = f.area();
    f.render_widget(Clear, area);
    f.render_widget(Block::new().style(Style::new().bg(BACK).fg(TEXT)), area);
    let inner = area.width.min(84).saturating_sub(6) as usize;

    let bold = |c| Style::new().fg(c).add_modifier(Modifier::BOLD);
    let mut l: Vec<Line> = vec![
        Line::styled("YOU NEED YOUR OWN COPY OF ANOTHER WORLD TO PLAY", bold(AMBER)).alignment(Alignment::Center),
        Line::raw(""),
        Line::raw("Another Rift is a new engine for Eric Chahi's Another World (1991). The game itself is not included: it plays from the copy you own."),
        Line::raw(""),
        Line::from(vec![Span::styled("1  ", bold(TEAL)), Span::raw("Get Another World: 20th Anniversary Edition, on GOG or Steam.")]),
        Line::styled(format!("   {GOG}"), Style::new().fg(DIM)),
        Line::from(vec![Span::styled("2  ", bold(TEAL)), Span::raw("Installed it with GOG or Steam? Press Enter to look for it.")]),
        Line::from(vec![Span::styled("   ", bold(TEAL)), Span::raw("Or give GOG's installer (the Linux .sh) or the game's folder:")]),
        Line::styled("   type or paste its path, or drop the file on this window.", Style::new().fg(TEXT)),
        Line::raw(""),
    ];
    if !s.found.is_empty() {
        l.push(Line::styled("Found on this computer:", Style::new().fg(TEAL)));
        let first = s.sel.saturating_sub(2);
        for (i, p) in s.found.iter().enumerate().skip(first).take(3) {
            let on = i == s.sel && s.path.is_empty();
            let t = format!("{} {}", if on { ">" } else { " " }, tail(&name(p), inner.saturating_sub(2)));
            l.push(Line::styled(t, if on { bold(AMBER) } else { Style::new().fg(TEXT) }));
        }
    }
    l.push(Line::from(vec![
        Span::styled("Path: ", Style::new().fg(TEAL)),
        Span::raw(tail(&s.path, inner.saturating_sub(7))),
        Span::styled("█", Style::new().fg(TEAL)),
    ]));
    if s.busy {
        l.push(Line::styled("Unpacking the game...", bold(TEAL)));
    } else if let Some(e) = &s.error {
        l.push(Line::styled(e.clone(), Style::new().fg(RED)));
    }

    let text = Paragraph::new(l).wrap(Wrap { trim: false });
    let w = area.width.min(84);
    let h = (text.line_count(w.saturating_sub(6)) as u16 + 2).min(area.height);
    let r = Rect { x: (area.width - w) / 2, y: (area.height - h) / 2, width: w, height: h };
    let enter = if !s.path.is_empty() {
        " Enter: use this path   Esc: quit "
    } else if !s.found.is_empty() {
        " Enter: use the one marked   Up/Down: choose   Esc: quit "
    } else {
        " Enter: look again   Esc: quit "
    };
    let block = Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(Style::new().fg(TEAL))
        .title(Line::styled(" Another Rift ", bold(TEAL)).centered())
        .title_bottom(Line::styled(enter, Style::new().fg(TEAL)).centered())
        .padding(Padding::horizontal(2));
    f.render_widget(text.block(block), r);
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{backend::TestBackend, Terminal};

    #[test]
    fn paths_as_pasted() {
        assert_eq!(clean_path(" '/a b/c.sh' "), PathBuf::from("/a b/c.sh"));
        assert_eq!(clean_path("file:///a%20b/%C3%A5.sh"), PathBuf::from("/a b/å.sh"));
        #[cfg(not(windows))]
        assert_eq!(clean_path(r"/a\ b/c.sh "), PathBuf::from("/a b/c.sh"));
        assert_eq!(clean_path("%"), PathBuf::from("%"));
    }

    /// Everything, message to keys, fits 80x24 even with a long list and an error.
    #[test]
    fn fits_80x24() {
        let s = Setup {
            found: (0..5).map(|i| PathBuf::from(format!("/x/gog_another_world_{i}.sh"))).collect(),
            sel: 4,
            path: "/very/long".repeat(20),
            error: Some("no Another World found there, a message that runs long enough to need a second line on the screen".into()),
            busy: false,
        };
        let mut t = Terminal::new(TestBackend::new(80, 24)).unwrap();
        t.draw(|f| draw(f, &s)).unwrap();
        let shown = t.backend().to_string();
        for want in ["YOU NEED YOUR OWN COPY", "20th_anniversary_edition", "world_4.sh", "Path: ...", "second line", "Esc: quit"] {
            assert!(shown.contains(want), "{want} missing:\n{shown}");
        }
        // any size draws
        for (w, h) in [(1, 1), (10, 3), (40, 12), (200, 60)] {
            Terminal::new(TestBackend::new(w, h)).unwrap().draw(|f| draw(f, &s)).unwrap();
        }
    }
}
