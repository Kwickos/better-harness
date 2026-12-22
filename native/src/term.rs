//! The terminals beside the conversation: one set of tabs per folder, each a shell of its own that
//! goes on while its pane is closed.

use crate::app::*;
use crate::engine::i18n::tr;
use crate::engine::rt;
use crate::engine::terminal::{Said, Size as Grid, Terminal};
use crate::ink::{Ink, ink};
use crate::side::{Side, head, tab};
use crate::view::{Cx, MONO, hint, tool};
use alacritty_terminal::event::Event as Told;
use alacritty_terminal::grid::{Dimensions, Scroll};
use alacritty_terminal::index::{Column, Line, Point as Spot, Side as Half};
use alacritty_terminal::selection::{Selection, SelectionType};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::term::{TermMode, viewport_to_point};
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor, Rgb};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

const TEXT: f32 = 12.;
/// Lines given to Claude at most.
const GIVEN: usize = 400;

pub enum Heard {
    /// The program in front changed.
    Named,
    /// The shell is gone.
    Ended,
    Link(String),
    Menu(Point<Pixels>),
}

/// One terminal, on screen or not.
pub struct Console {
    pub id: u64,
    cwd: String,
    pub focus: FocusHandle,
    live: Option<Terminal>,
    trouble: Option<SharedString>,
    grid: Option<Grid>,
    /// Where it was drawn last, and the size of a cell there.
    area: Bounds<Pixels>,
    cell: Size<Pixels>,
    name: SharedString,
    naming: bool,
    /// An accent being composed, not sent yet.
    marked: String,
    selecting: bool,
    /// Button held in a program that follows the mouse.
    pressed: Option<u8>,
    wheel: f32,
    /// The address under the mouse while ⌘ is down: its cells, by row of the screen.
    link: Vec<(usize, Range<usize>)>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<Heard> for Console {}

struct Batch {
    row: usize,
    col: usize,
    cells: usize,
    text: String,
    look: Look,
    wide: bool,
}

#[derive(Clone, PartialEq)]
struct Look {
    color: Hsla,
    bold: bool,
    italic: bool,
    under: bool,
    wavy: bool,
    struck: bool,
}

#[derive(Default)]
struct Picture {
    backs: Vec<(usize, Range<usize>, Hsla)>,
    marks: Vec<(usize, Range<usize>)>,
    texts: Vec<Batch>,
    cursor: Option<(usize, usize, usize, CursorShape)>,
}

impl Console {
    fn new(cwd: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let focus = cx.focus_handle();
        let subs = vec![cx.on_focus(&focus, window, |s, _, cx| s.focused(true, cx)), cx.on_blur(&focus, window, |s, _, cx| s.focused(false, cx))];
        Self {
            id: NEXT.fetch_add(1, Ordering::Relaxed),
            cwd,
            focus,
            live: None,
            trouble: None,
            grid: None,
            area: Bounds::default(),
            cell: size(px(7.), px(15.)),
            name: tr("Terminal", "Terminal").into(),
            naming: false,
            marked: String::new(),
            selecting: false,
            pressed: None,
            wheel: 0.,
            link: vec![],
            _subs: subs,
        }
    }

    pub fn busy(&self) -> bool {
        self.live.as_ref().is_some_and(|t| t.busy())
    }

    fn mode(&self) -> TermMode {
        self.live.as_ref().map_or(TermMode::NONE, |t| *t.term.lock().mode())
    }

    /// The shell starts at the size it is first drawn at, and follows it from then on.
    fn fit(&mut self, area: Bounds<Pixels>, cell: Size<Pixels>, cx: &mut Context<Self>) {
        (self.area, self.cell) = (area, cell);
        let grid = Grid {
            cols: ((area.size.width / cell.width) as u16).max(2),
            rows: ((area.size.height / cell.height) as u16).max(1),
            cell: (f32::from(cell.width).round() as u16, f32::from(cell.height) as u16),
        };
        if self.grid == Some(grid) {
            return;
        }
        let first = self.grid.replace(grid).is_none();
        if first {
            self.start(grid, cx);
        } else if let Some(t) = &self.live {
            t.resize(grid);
        }
    }

    fn start(&mut self, grid: Grid, cx: &mut Context<Self>) {
        let cwd = self.cwd.clone();
        cx.spawn(async move |this, cx| {
            let opened = rt::spawn_blocking(move || Terminal::open(&cwd, grid)).await.unwrap_or_else(|e| Err(e.to_string()));
            let mut heard = match opened {
                Ok((t, heard)) => {
                    let _ = this.update(cx, |s, cx| {
                        // The pane may have changed size meanwhile.
                        if let Some(now) = s.grid.filter(|g| *g != grid) {
                            t.resize(now);
                        }
                        s.live = Some(t);
                        s.rename(cx);
                        cx.notify();
                    });
                    heard
                }
                Err(e) => {
                    let _ = this.update(cx, |s, cx| {
                        s.trouble = Some(e.into());
                        cx.notify();
                    });
                    return;
                }
            };
            while let Some(said) = heard.recv().await {
                if this.update(cx, |s, cx| s.hear(said, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn hear(&mut self, said: Said, cx: &mut Context<Self>) {
        let Some(t) = &self.live else { return };
        match said {
            Said::Drawn => {
                t.seen();
                self.rename_soon(cx);
                cx.notify();
            }
            Said::Other(Told::Exit | Told::ChildExit(_)) => cx.emit(Heard::Ended),
            Said::Other(Told::ClipboardStore(_, text)) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
            // Programs ask what they are drawn on, to pick readable colors.
            Said::Other(Told::ColorRequest(i, answer)) => {
                let k = ink(cx);
                let c = Rgba::from(match i {
                    0..=255 => indexed(i as u8, &k),
                    257 => solid(&k),
                    _ => k.ink,
                });
                let byte = |v: f32| (v * 255.).round() as u8;
                t.write(answer(Rgb { r: byte(c.r), g: byte(c.g), b: byte(c.b) }).into_bytes());
            }
            Said::Other(Told::TextAreaSizeRequest(answer)) => {
                if let Some(g) = self.grid {
                    t.write(answer(g.window()).into_bytes());
                }
            }
            Said::Other(_) => {}
        }
    }

    fn rename(&mut self, cx: &mut Context<Self>) {
        let Some(name) = self.live.as_ref().and_then(|t| t.front()) else { return };
        if self.name != name {
            self.name = name.into();
            cx.emit(Heard::Named);
        }
    }

    /// A command takes the front a moment after it was typed.
    fn rename_soon(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.naming, true) {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(250)).await;
            let _ = this.update(cx, |s, cx| {
                s.naming = false;
                s.rename(cx);
            });
        })
        .detach();
    }

    fn focused(&mut self, on: bool, cx: &mut Context<Self>) {
        if self.mode().contains(TermMode::FOCUS_IN_OUT) {
            self.send(if on { &b"\x1b[I"[..] } else { b"\x1b[O" });
        }
        self.marked.clear();
        cx.notify();
    }

    fn send(&self, bytes: &[u8]) {
        if let Some(t) = &self.live {
            t.write(bytes.to_vec());
        }
    }

    /// What the user types: back to the last line, nothing selected.
    fn typed(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        if let Some(t) = &self.live {
            let mut term = t.term.lock();
            term.selection = None;
            term.scroll_display(Scroll::Bottom);
        }
        self.send(bytes);
        cx.notify();
    }

    fn paste(&mut self, text: &str, cx: &mut Context<Self>) {
        let bytes = pasted(text, self.mode().contains(TermMode::BRACKETED_PASTE));
        self.typed(&bytes, cx);
    }

    pub fn paste_board(&mut self, cx: &mut Context<Self>) {
        let Some(board) = cx.read_from_clipboard() else { return };
        for e in board.entries() {
            match e {
                ClipboardEntry::ExternalPaths(p) => return self.paste_paths(p, cx),
                // A program that takes pictures reads the clipboard itself.
                ClipboardEntry::Image(_) => return self.typed(b"\x16", cx),
                ClipboardEntry::String(_) => {}
            }
        }
        if let Some(text) = board.text() {
            self.paste(&text, cx);
        }
    }

    fn paste_paths(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        let words: Vec<_> = paths.paths().iter().map(|p| quoted(&p.display().to_string())).collect();
        self.paste(&format!("{} ", words.join(" ")), cx);
    }

    fn selected(&self) -> Option<String> {
        self.live.as_ref()?.term.lock().selection_to_string().filter(|s| !s.is_empty())
    }

    pub fn copy(&self, cx: &mut Context<Self>) {
        if let Some(text) = self.selected() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
        }
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        if let Some(t) = &self.live {
            t.term.lock().grid_mut().clear_history();
        }
        // The shell draws its line again at the top.
        self.typed(b"\x0c", cx);
    }

    /// The selection, or what is on screen.
    fn for_claude(&self) -> Option<String> {
        let text = self.selected().or_else(|| {
            let term = self.live.as_ref()?.term.lock();
            let top = Line(-(term.grid().display_offset() as i32));
            let last = Line(top.0 + term.screen_lines() as i32 - 1);
            Some(term.bounds_to_string(Spot::new(top, Column(0)), Spot::new(last, term.last_column())))
        })?;
        let lines: Vec<_> = text.lines().map(str::trim_end).collect();
        let text = lines[lines.len().saturating_sub(GIVEN)..].join("\n").trim_matches('\n').to_string();
        (!text.trim().is_empty()).then_some(text)
    }

    /// True: the terminal took the key. `asked`: Claude waits for a yes or a no, ⌘⌫ is for it.
    pub fn key(&mut self, k: &Keystroke, asked: bool, cx: &mut Context<Self>) -> bool {
        if k.modifiers.platform {
            if k.modifiers.shift || k.modifiers.control || k.modifiers.alt {
                return false;
            }
            match k.key.as_str() {
                "c" => self.copy(cx),
                "v" => self.paste_board(cx),
                "k" => self.clear(cx),
                "left" => self.typed(b"\x01", cx),
                "right" => self.typed(b"\x05", cx),
                "backspace" if !asked => self.typed(b"\x15", cx),
                _ => return false,
            }
            return true;
        }
        // Composing: these keys belong to the accent.
        if !self.marked.is_empty() {
            return false;
        }
        let Some(bytes) = keyed(k, self.mode()) else { return false };
        self.typed(&bytes, cx);
        true
    }

    // ---------- mouse ----------

    /// Cell under the mouse, and the half of it.
    fn spot(&self, at: Point<Pixels>) -> (Spot<usize>, Half) {
        let (cols, rows) = self.grid.map_or((1, 1), |g| (g.cols as usize, g.rows as usize));
        let x = ((at.x - self.area.left()) / self.cell.width).max(0.);
        let y = ((at.y - self.area.top()) / self.cell.height).max(0.);
        let half = if x.fract() < 0.5 && x < cols as f32 { Half::Left } else { Half::Right };
        (Spot::new((y as usize).min(rows - 1), Column((x as usize).min(cols - 1))), half)
    }

    fn report(&self, button: u8, at: Point<Pixels>, m: &Modifiers, down: bool) {
        let (p, _) = self.spot(at);
        self.send(&mouse(button, p.column.0, p.line, m, down, self.mode().contains(TermMode::SGR_MOUSE)));
    }

    fn mouse_down(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        if ev.modifiers.platform {
            if let Some((url, _)) = self.address(ev.position) {
                self.link.clear();
                cx.emit(Heard::Link(url));
            }
            return;
        }
        if self.mode().intersects(TermMode::MOUSE_MODE) && !ev.modifiers.shift {
            self.pressed = Some(0);
            return self.report(0, ev.position, &ev.modifiers, true);
        }
        let (p, half) = self.spot(ev.position);
        let Some(t) = &self.live else { return };
        let mut term = t.term.lock();
        let kind = match ev.click_count {
            0 | 1 => SelectionType::Simple,
            2 => SelectionType::Semantic,
            _ => SelectionType::Lines,
        };
        let p = viewport_to_point(term.grid().display_offset(), p);
        match &mut term.selection {
            Some(s) if ev.modifiers.shift => s.update(p, half),
            s => *s = Some(Selection::new(kind, p, half)),
        }
        drop(term);
        self.selecting = true;
        cx.notify();
    }

    fn mouse_move(&mut self, ev: &MouseMoveEvent, cx: &mut Context<Self>) {
        let link = if ev.modifiers.platform { self.address(ev.position).map(|a| a.1).unwrap_or_default() } else { vec![] };
        if self.link != link {
            self.link = link;
            cx.notify();
        }
        let mode = self.mode();
        if !ev.dragging() {
            // Released out of the window.
            (self.selecting, self.pressed) = (false, None);
        }
        if let Some(b) = self.pressed {
            if mode.intersects(TermMode::MOUSE_DRAG | TermMode::MOUSE_MOTION) {
                self.report(b + 32, ev.position, &ev.modifiers, true);
            }
            return;
        }
        if mode.contains(TermMode::MOUSE_MOTION) && !self.selecting {
            return self.report(35, ev.position, &ev.modifiers, true);
        }
        if !self.selecting {
            return;
        }
        let (p, half) = self.spot(ev.position);
        let Some(t) = &self.live else { return };
        let mut term = t.term.lock();
        // Past an edge, the lines beyond come.
        if ev.position.y < self.area.top() {
            term.scroll_display(Scroll::Delta(1));
        } else if ev.position.y > self.area.bottom() {
            term.scroll_display(Scroll::Delta(-1));
        }
        let p = viewport_to_point(term.grid().display_offset(), p);
        if let Some(s) = &mut term.selection {
            s.update(p, half);
        }
        cx.notify();
    }

    fn mouse_up(&mut self, ev: &MouseUpEvent, cx: &mut Context<Self>) {
        if let Some(b) = self.pressed.take() {
            self.report(b, ev.position, &ev.modifiers, false);
        }
        if std::mem::take(&mut self.selecting) {
            if let Some(t) = &self.live {
                let mut term = t.term.lock();
                if term.selection.as_ref().is_some_and(|s| s.is_empty()) {
                    term.selection = None;
                }
            }
            cx.notify();
        }
    }

    fn wheel(&mut self, ev: &ScrollEvent, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.wheel += match ev.delta {
            ScrollDelta::Pixels(p) => p.y / self.cell.height,
            ScrollDelta::Lines(p) => p.y * 3.,
        };
        let lines = self.wheel.trunc() as i32;
        self.wheel -= lines as f32;
        if lines == 0 {
            return;
        }
        let mode = self.mode();
        let times = lines.unsigned_abs().min(50) as usize;
        if mode.intersects(TermMode::MOUSE_MODE) && !ev.modifiers.shift {
            for _ in 0..times {
                self.report(if lines > 0 { 64 } else { 65 }, ev.position, &ev.modifiers, true);
            }
        } else if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL) {
            // `less`, `man`: the wheel is as many arrows.
            let arrow = match (lines > 0, mode.contains(TermMode::APP_CURSOR)) {
                (true, true) => "\x1bOA",
                (true, false) => "\x1b[A",
                (false, true) => "\x1bOB",
                (false, false) => "\x1b[B",
            };
            self.send(arrow.repeat(times).as_bytes());
        } else if let Some(t) = &self.live {
            t.term.lock().scroll_display(Scroll::Delta(lines));
            cx.notify();
        }
    }

    /// The web address under the mouse, and the cells it covers.
    fn address(&self, at: Point<Pixels>) -> Option<(String, Vec<(usize, Range<usize>)>)> {
        if !self.area.contains(&at) {
            return None;
        }
        let term = self.live.as_ref()?.term.lock();
        let grid = term.grid();
        let off = grid.display_offset() as i32;
        let cols = term.columns();
        let p = viewport_to_point(grid.display_offset(), self.spot(at).0);
        if let Some(link) = grid[p].hyperlink().filter(|l| l.uri().starts_with("http")) {
            return Some((link.uri().to_string(), vec![((p.line.0 + off) as usize, p.column.0..p.column.0 + 1)]));
        }
        // An address too long for a line goes on on the next one.
        let goes_on = |l: Line| grid[l][Column(cols - 1)].flags.contains(Flags::WRAPLINE);
        let mut top = p.line;
        while top > term.topmost_line() && goes_on(top - 1) {
            top -= 1;
        }
        let mut end = p.line;
        while end < term.bottommost_line() && goes_on(end) {
            end += 1;
        }
        let text: Vec<char> = (top.0..=end.0).flat_map(|l| (0..cols).map(move |c| (l, c))).map(|(l, c)| grid[Line(l)][Column(c)].c).collect();
        let found = url_at(&text, (p.line.0 - top.0) as usize * cols + p.column.0)?;
        let mut cells = vec![];
        for l in found.start / cols..=(found.end - 1) / cols {
            let row = top.0 + l as i32 + off;
            let (from, to) = (found.start.max(l * cols) - l * cols, found.end.min((l + 1) * cols) - l * cols);
            if row >= 0 {
                cells.push((row as usize, from..to));
            }
        }
        Some((text[found].iter().collect(), cells))
    }

    // ---------- drawing ----------

    fn picture(&self, k: &Ink, focused: bool) -> Picture {
        let mut out = Picture::default();
        let Some(t) = &self.live else { return out };
        let term = t.term.lock();
        let seen = term.renderable_content();
        let off = seen.display_offset as i32;
        let rows = term.screen_lines() as i32;
        let own = |i: usize| seen.colors[i].map(rgb8);
        let color = |c: Color| match c {
            Color::Spec(c) => rgb8(c),
            Color::Indexed(i) => own(i as usize).unwrap_or_else(|| indexed(i, k)),
            Color::Named(n) => own(n as usize).unwrap_or_else(|| named(n, k)),
        };
        let row = seen.cursor.point.line.0 + off;
        if seen.cursor.shape != CursorShape::Hidden && row < rows {
            let p = seen.cursor.point;
            let width = if term.grid()[p].flags.contains(Flags::WIDE_CHAR) { 2 } else { 1 };
            let shape = if focused { seen.cursor.shape } else { CursorShape::HollowBlock };
            out.cursor = Some((row as usize, p.column.0, width, shape));
        }
        for c in seen.display_iter {
            let (row, col) = ((c.point.line.0 + off) as usize, c.point.column.0);
            if c.flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            let wide = c.flags.contains(Flags::WIDE_CHAR);
            let cells = col..col + 1 + wide as usize;
            let mut fg = color(c.fg);
            let mut bg = (c.bg != Color::Named(NamedColor::Background)).then(|| color(c.bg));
            if c.flags.contains(Flags::DIM) {
                fg.a *= 0.6;
            }
            if c.flags.contains(Flags::INVERSE) {
                (fg, bg) = (bg.unwrap_or(solid(k)), Some(fg));
            }
            if out.cursor.is_some_and(|(r, c, _, shape)| (r, c) == (row, col) && shape == CursorShape::Block) {
                fg = solid(k);
            }
            if let Some(bg) = bg {
                match out.backs.last_mut() {
                    Some((r, had, color)) if *r == row && had.end == col && *color == bg => had.end = cells.end,
                    _ => out.backs.push((row, cells.clone(), bg)),
                }
            }
            if seen.selection.is_some_and(|s| s.contains(c.point)) {
                match out.marks.last_mut() {
                    Some((r, had)) if *r == row && had.end == col => had.end = cells.end,
                    _ => out.marks.push((row, cells.clone())),
                }
            }
            let look = Look {
                color: fg,
                bold: c.flags.contains(Flags::BOLD),
                italic: c.flags.contains(Flags::ITALIC),
                under: c.flags.intersects(Flags::ALL_UNDERLINES) || c.hyperlink().is_some() || self.link.iter().any(|(r, cells)| *r == row && cells.contains(&col)),
                wavy: c.flags.contains(Flags::UNDERCURL),
                struck: c.flags.contains(Flags::STRIKEOUT),
            };
            let extra = c.zerowidth().unwrap_or_default();
            let char = if c.flags.contains(Flags::HIDDEN) || c.c == '\t' { ' ' } else { c.c };
            let alone = wide || !extra.is_empty();
            match out.texts.last_mut() {
                Some(b) if !alone && !b.wide && b.row == row && b.col + b.cells == col && b.look == look => {
                    b.text.push(char);
                    b.cells += 1;
                }
                _ if char == ' ' && !look.under && !look.struck => {}
                _ => out.texts.push(Batch { row, col, cells: cells.len(), text: std::iter::once(char).chain(extra.iter().copied()).collect(), look, wide: alone }),
            }
        }
        out
    }
}

/// The surface under the text, without its glass.
fn solid(k: &Ink) -> Hsla {
    k.panel.alpha(1.)
}

fn rgb8(c: Rgb) -> Hsla {
    rgb(u32::from_be_bytes([0, c.r, c.g, c.b])).into()
}

/// The sixteen, as quiet as the rest of the app.
const DARK: [u32; 16] = [0x2A2A2E, 0xDB8A86, 0x86BF94, 0xD9B77E, 0x8AAEDB, 0xBE9AD0, 0x82BDC0, 0xC9C9CE, 0x75757D, 0xE8A29E, 0x9DD3AA, 0xE8CB98, 0xA5C4EA, 0xD0B0E0, 0x9AD2D4, 0xF2F2F3];
const LIGHT: [u32; 16] = [0x18181A, 0xB0403B, 0x2C7A45, 0x8A6410, 0x2F62A8, 0x8A4A9E, 0x1F7478, 0x77777E, 0x85858C, 0xC4544E, 0x3B8F56, 0xA0761C, 0x4177BF, 0x9F60B3, 0x2F8A8E, 0x3A3A3F];

fn indexed(i: u8, k: &Ink) -> Hsla {
    let hex = match i {
        0..=15 => (if k.dark { DARK } else { LIGHT })[i as usize],
        16..=231 => {
            let step = |n: u32| if n == 0 { 0 } else { 55 + 40 * n };
            let n = i as u32 - 16;
            step(n / 36) << 16 | step(n / 6 % 6) << 8 | step(n % 6)
        }
        _ => (8 + 10 * (i as u32 - 232)) * 0x010101,
    };
    rgb(hex).into()
}

fn named(n: NamedColor, k: &Ink) -> Hsla {
    match n as usize {
        i @ 0..=15 => indexed(i as u8, k),
        257 => solid(k),
        i @ 259..=266 => indexed((i - 259) as u8, k).opacity(0.6),
        268 => k.ink.opacity(0.6),
        267 | 258 => k.ink,
        _ => k.soft,
    }
}

/// What a key sends. None: it types a character, which comes by the text input, accents included.
fn keyed(k: &Keystroke, mode: TermMode) -> Option<Vec<u8>> {
    let m = &k.modifiers;
    let app = mode.contains(TermMode::APP_CURSOR);
    let mods = 1 + m.shift as u8 + 2 * m.alt as u8 + 4 * m.control as u8;
    let arrow = |c: char| match mods {
        1 if app => format!("\x1bO{c}"),
        1 => format!("\x1b[{c}"),
        n => format!("\x1b[1;{n}{c}"),
    };
    let tilde = |n: u8| if mods == 1 { format!("\x1b[{n}~") } else { format!("\x1b[{n};{mods}~") };
    let func = |c: char| if mods == 1 { format!("\x1bO{c}") } else { format!("\x1b[1;{mods}{c}") };
    let only_alt = m.alt && !m.control && !m.shift;
    Some(
        match k.key.as_str() {
            // With ⇧ or ⌥, a new line in the programs that make a difference.
            "enter" if m.alt || m.shift => "\x1b\r".into(),
            "enter" => "\r".into(),
            "tab" if m.shift => "\x1b[Z".into(),
            "tab" => "\t".into(),
            "escape" => "\x1b".into(),
            "backspace" if m.alt => "\x1b\x7f".into(),
            "backspace" if m.control => "\x08".into(),
            "backspace" => "\x7f".into(),
            "delete" => tilde(3),
            // Word by word, as shells have it.
            "left" if only_alt => "\x1bb".into(),
            "right" if only_alt => "\x1bf".into(),
            "up" => arrow('A'),
            "down" => arrow('B'),
            "right" => arrow('C'),
            "left" => arrow('D'),
            "home" => arrow('H'),
            "end" => arrow('F'),
            "pageup" => tilde(5),
            "pagedown" => tilde(6),
            "f1" => func('P'),
            "f2" => func('Q'),
            "f3" => func('R'),
            "f4" => func('S'),
            "f5" => tilde(15),
            "f6" => tilde(17),
            "f7" => tilde(18),
            "f8" => tilde(19),
            "f9" => tilde(20),
            "f10" => tilde(21),
            "f11" => tilde(23),
            "f12" => tilde(24),
            "space" if m.control => "\0".into(),
            key if m.control => {
                let c = Some(key).filter(|k| k.len() == 1)?.chars().next()?.to_ascii_lowercase();
                let code = match c {
                    'a'..='z' | '[' | '\\' | ']' | '^' | '_' => c as u8 & 0x1f,
                    '@' | '2' => 0,
                    '/' | '-' => 0x1f,
                    _ => return None,
                };
                return Some(if m.alt { vec![0x1b, code] } else { vec![code] });
            }
            _ => return None,
        }
        .into_bytes(),
    )
}

fn mouse(button: u8, col: usize, row: usize, m: &Modifiers, down: bool, sgr: bool) -> Vec<u8> {
    let b = button + 4 * m.shift as u8 + 8 * m.alt as u8 + 16 * m.control as u8;
    if sgr {
        return format!("\x1b[<{b};{};{}{}", col + 1, row + 1, if down { 'M' } else { 'm' }).into_bytes();
    }
    // The old way has no room for cells further away.
    if col > 222 || row > 222 {
        return vec![];
    }
    vec![0x1b, b'[', b'M', 32 + if down { b } else { b | 3 }, 33 + col as u8, 33 + row as u8]
}

/// Without the escape codes a page could have slipped in: they would leave the bracket and run.
fn pasted(text: &str, bracketed: bool) -> Vec<u8> {
    let text = text.replace("\r\n", "\r").replace('\n', "\r");
    let text: String = text.chars().filter(|c| !c.is_control() || matches!(c, '\r' | '\t')).collect();
    if bracketed { format!("\x1b[200~{text}\x1b[201~").into_bytes() } else { text.into_bytes() }
}

/// A path as one word of a command.
fn quoted(path: &str) -> String {
    if path.chars().all(|c| c.is_alphanumeric() || "/._-+@%:,=".contains(c)) { path.into() } else { format!("'{}'", path.replace('\'', r"'\''")) }
}

fn url_at(text: &[char], at: usize) -> Option<Range<usize>> {
    let part = |c: char| !c.is_whitespace() && !c.is_control() && !"\"'`<>|│".contains(c);
    if !text.get(at).is_some_and(|c| part(*c)) {
        return None;
    }
    let from = text[..at].iter().rposition(|c| !part(*c)).map_or(0, |i| i + 1);
    let to = text[at..].iter().position(|c| !part(*c)).map_or(text.len(), |i| at + i);
    let word: String = text[from..to].iter().collect();
    let start = from + word[..word.find("https://").or(word.find("http://"))?].chars().count();
    let mut end = to;
    while end > start {
        let last = text[end - 1];
        let open = match last {
            ')' => '(',
            ']' => '[',
            '}' => '{',
            '.' | ',' | ';' | ':' | '!' | '?' => '\0',
            _ => break,
        };
        // A bracket the address opened itself is part of it.
        let count = |c: char| text[start..end].iter().filter(|x| **x == c).count();
        if open != '\0' && count(open) >= count(last) {
            break;
        }
        end -= 1;
    }
    (start..end).contains(&at).then_some(start..end)
}

/// Typed text, accents and dead keys included.
struct Typing(Entity<Console>);

impl InputHandler for Typing {
    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut App) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: 0..0, reversed: false })
    }
    fn marked_text_range(&mut self, _: &mut Window, cx: &mut App) -> Option<Range<usize>> {
        let n = self.0.read(cx).marked.encode_utf16().count();
        (n > 0).then_some(0..n)
    }
    fn text_for_range(&mut self, _: Range<usize>, _: &mut Option<Range<usize>>, _: &mut Window, _: &mut App) -> Option<String> {
        None
    }
    fn replace_text_in_range(&mut self, _: Option<Range<usize>>, text: &str, _: &mut Window, cx: &mut App) {
        self.0.update(cx, |s, cx| {
            s.marked.clear();
            s.typed(text.as_bytes(), cx);
        });
    }
    fn replace_and_mark_text_in_range(&mut self, _: Option<Range<usize>>, text: &str, _: Option<Range<usize>>, _: &mut Window, cx: &mut App) {
        self.0.update(cx, |s, cx| {
            s.marked = text.into();
            cx.notify();
        });
    }
    fn unmark_text(&mut self, _: &mut Window, cx: &mut App) {
        self.0.update(cx, |s, cx| {
            s.marked.clear();
            cx.notify();
        });
    }
    fn bounds_for_range(&mut self, _: Range<usize>, _: &mut Window, cx: &mut App) -> Option<Bounds<Pixels>> {
        let s = self.0.read(cx);
        let term = s.live.as_ref()?.term.lock();
        let p = term.grid().cursor.point;
        let row = p.line.0 + term.grid().display_offset() as i32;
        Some(Bounds::new(s.area.origin + point(s.cell.width * p.column.0 as f32, s.cell.height * row as f32), s.cell))
    }
    fn character_index_for_point(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut App) -> Option<usize> {
        None
    }
    /// A key held down repeats, as `vim` and `less` need.
    fn apple_press_and_hold_enabled(&mut self) -> bool {
        false
    }
}

impl Render for Console {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (k, me, focus) = (ink(cx), cx.entity(), self.focus.clone());
        let base = div().id("terminal").test_support().size_full().px(px(16.)).pb(px(12.)).track_focus(&self.focus);
        if let Some(e) = &self.trouble {
            return base.child(div().text_color(k.removed).child(tr("The shell did not start: ", "Le shell n'a pas démarré : ")).child(e.clone()));
        }
        let fonts = {
            let of = |bold: bool, italic: bool| Font { weight: if bold { FontWeight::BOLD } else { FontWeight::NORMAL }, style: if italic { FontStyle::Italic } else { FontStyle::Normal }, ..font(MONO) };
            [of(false, false), of(true, false), of(false, true), of(true, true)]
        };
        let screen = canvas(
            {
                let me = me.clone();
                let focus = focus.clone();
                let fonts = fonts.clone();
                move |area: Bounds<Pixels>, window: &mut Window, cx: &mut App| {
                    let text = window.text_system().clone();
                    let id = text.resolve_font(&fonts[0]);
                    // As tall as the font is, no more: the frames programs draw have no gaps.
                    let cell = size(text.ch_advance(id, px(TEXT)).unwrap_or(px(7.)), (text.ascent(id, px(TEXT)) + text.descent(id, px(TEXT)).abs()).ceil());
                    me.update(cx, |s, cx| s.fit(area, cell, cx));
                    let s = me.read(cx);
                    let picture = s.picture(&k, focus.is_focused(window) && window.is_window_active());
                    let marked = (!s.marked.is_empty()).then(|| s.marked.clone());
                    let shape = |text: String, look: &Look, force: bool| {
                        let run = TextRun {
                            len: text.len(),
                            font: fonts[look.bold as usize + 2 * look.italic as usize].clone(),
                            color: look.color,
                            background_color: None,
                            underline: look.under.then_some(UnderlineStyle { thickness: px(1.), color: None, wavy: look.wavy }),
                            strikethrough: look.struck.then_some(StrikethroughStyle { thickness: px(1.), color: None }),
                        };
                        window.text_system().shape_line(text.into(), px(TEXT), &[run], force.then_some(cell.width))
                    };
                    let texts: Vec<_> = picture.texts.iter().map(|b| (b.row, b.col, shape(b.text.clone(), &b.look, !b.wide))).collect();
                    let marked = marked.map(|m| shape(m, &Look { color: solid(&k), bold: false, italic: false, under: true, wavy: false, struck: false }, false));
                    (cell, picture, texts, marked)
                }
            },
            move |area, (cell, picture, texts, marked), window, cx| {
                window.handle_input(&focus, Typing(me), cx);
                let at = |row: usize, col: usize| area.origin + point(cell.width * col as f32, cell.height * row as f32);
                let cells = |row: usize, c: &Range<usize>| Bounds::new(at(row, c.start), size(cell.width * c.len() as f32, cell.height));
                window.with_content_mask(Some(ContentMask { bounds: area }), |window| {
                    for (row, c, color) in &picture.backs {
                        window.paint_quad(fill(cells(*row, c), *color));
                    }
                    if let Some((row, col, width, shape)) = picture.cursor {
                        let b = cells(row, &(col..col + width));
                        let thin = px(1.5);
                        window.paint_quad(match shape {
                            CursorShape::Beam => fill(Bounds::new(b.origin, size(thin, b.size.height)), k.ink),
                            CursorShape::Underline => fill(Bounds::new(b.origin + point(px(0.), b.size.height - thin), size(b.size.width, thin)), k.ink),
                            CursorShape::HollowBlock => outline(b, k.faint, BorderStyle::Solid),
                            _ => fill(b, k.ink),
                        });
                    }
                    for (row, c) in &picture.marks {
                        window.paint_quad(fill(cells(*row, c), k.ink.opacity(0.22)));
                    }
                    for (row, col, line) in &texts {
                        let _ = line.paint(at(*row, *col), cell.height, TextAlign::Left, None, window, cx);
                    }
                    if let (Some(line), Some((row, col, ..))) = (marked, picture.cursor) {
                        window.paint_quad(fill(Bounds::new(at(row, col), size(line.width(), cell.height)), k.ink));
                        let _ = line.paint(at(row, col), cell.height, TextAlign::Left, None, window, cx);
                    }
                });
            },
        )
        .size_full();
        base.map(|d| if self.link.is_empty() { d.cursor_text() } else { d.cursor_pointer() })
            .on_mouse_down(MouseButton::Left, cx.listener(|s, ev, w, cx| s.mouse_down(ev, w, cx)))
            .on_mouse_down(MouseButton::Right, cx.listener(|s, ev: &MouseDownEvent, w, cx| {
                s.focus.focus(w, cx);
                cx.emit(Heard::Menu(ev.position));
            }))
            .on_mouse_move(cx.listener(|s, ev, _, cx| s.mouse_move(ev, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|s, ev, _, cx| s.mouse_up(ev, cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|s, ev, _, cx| s.mouse_up(ev, cx)))
            .on_scroll(cx.listener(|s, ev, _, cx| s.wheel(ev, cx)))
            .on_drop(cx.listener(|s, paths: &ExternalPaths, w, cx| {
                s.focus.focus(w, cx);
                s.paste_paths(paths, cx);
            }))
            .child(screen)
    }
}

/// The terminals of a folder. Never empty once made.
#[derive(Default)]
pub struct Terms {
    pub tabs: Vec<Entity<Console>>,
    at: usize,
}

impl Shell {
    /// The terminal on screen.
    pub fn console(&self) -> Option<&Entity<Console>> {
        self.terms.get(&self.cwd()).and_then(|t| t.tabs.get(t.at))
    }

    /// The terminal that has the keyboard, unless something is open over it.
    pub fn typing_in(&self, window: &Window, cx: &App) -> Option<Entity<Console>> {
        let c = self.console().filter(|_| self.side == Some(Side::Terminal) && self.settings.is_none() && !self.busy())?;
        c.read(cx).focus.is_focused(window).then(|| c.clone())
    }

    /// Some command runs in a terminal of this folder.
    pub fn term_busy(&self, cx: &App) -> bool {
        self.terms.get(&self.cwd()).is_some_and(|t| t.tabs.iter().any(|c| c.read(cx).busy()))
    }

    /// The pane has a terminal to show in every folder.
    pub fn wake_term(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.console().is_none() {
            self.add_term(window, cx);
        }
    }

    pub fn focus_term(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(c) = self.console() {
            c.read(cx).focus.clone().focus(window, cx);
        }
    }

    fn add_term(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cwd = self.cwd();
        let console = cx.new(|cx| Console::new(cwd.clone(), window, cx));
        cx.subscribe_in(&console, window, move |s, c, ev: &Heard, window, cx| match ev {
            Heard::Named => cx.notify(),
            Heard::Ended => s.end_term(c.read(cx).id, window, cx),
            Heard::Link(url) => {
                let (cwd, url) = (s.cwd(), url.clone());
                s.open_side(Side::Browser, window, cx);
                s.see_server(&cwd, &url, true, window, cx);
            }
            Heard::Menu(at) => {
                let items = s.term_items(c, cx);
                s.menu_left = None;
                s.open_menu("terminal", items, cx);
                if let Some(m) = &mut s.menu {
                    m.at = Some(*at);
                }
            }
        })
        .detach();
        let t = self.terms.entry(cwd).or_default();
        t.tabs.push(console);
        t.at = t.tabs.len() - 1;
        cx.notify();
    }

    pub fn new_term(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.add_term(window, cx);
        self.focus_term(window, cx);
    }

    fn show_term(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let cwd = self.cwd();
        if let Some(t) = self.terms.get_mut(&cwd) {
            t.at = t.tabs.iter().position(|c| c.read(cx).id == id).unwrap_or(t.at);
        }
        self.focus_term(window, cx);
        cx.notify();
    }

    pub fn close_term(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.console().map(|c| c.read(cx).id) {
            self.end_term(id, window, cx);
        }
    }

    /// Closed here, or by its own `exit`, maybe in a folder that is not on screen.
    fn end_term(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let Some((cwd, i)) = self.terms.iter().find_map(|(cwd, t)| Some((cwd.clone(), t.tabs.iter().position(|c| c.read(cx).id == id)?))) else { return };
        let here = self.side == Some(Side::Terminal) && cwd == self.cwd();
        let Some(t) = self.terms.get_mut(&cwd) else { return };
        let gone = t.tabs.remove(i);
        let typing = gone.read(cx).focus.is_focused(window);
        if t.at > i || t.at == t.tabs.len() {
            t.at = t.at.saturating_sub(1);
        }
        let last = t.tabs.is_empty();
        if last {
            self.terms.remove(&cwd);
        }
        if here && last {
            self.close_side(cx);
        }
        if typing && last {
            self.input.update(cx, |i, cx| i.focus(window, cx));
        } else if typing {
            self.focus_term(window, cx);
        }
        cx.notify();
    }

    fn term_items(&self, c: &Entity<Console>, cx: &App) -> Vec<Item> {
        let on = |f: fn(&mut Console, &mut Context<Console>)| {
            let c = c.clone();
            move |_: &mut Shell, _: &mut Window, cx: &mut Context<Shell>| c.update(cx, f)
        };
        let mut items = vec![];
        if c.read(cx).selected().is_some() {
            items.push(item(tr("Copy", "Copier"), "⌘C", on(|c, cx| c.copy(cx))).icon("copy"));
        }
        items.push(item(tr("Paste", "Coller"), "⌘V", on(|c, cx| c.paste_board(cx))).icon("file-text"));
        items.push(item(tr("Give to Claude", "Donner à Claude"), "", |s, w, cx| s.give_term(w, cx)).icon("message-square"));
        items.push(item(tr("Clear", "Effacer"), "⌘K", on(|c, cx| c.clear(cx))).icon("trash"));
        items
    }

    /// The selection, or the screen, goes at the end of the message being written.
    fn give_term(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(text) = self.console().and_then(|c| c.read(cx).for_claude()) else { return };
        let mut fence = "```".to_string();
        while text.contains(&fence) {
            fence.push('`');
        }
        let before = self.input.read(cx).value();
        let gap = if before.trim().is_empty() { "" } else { "\n" };
        let all = format!("{}{gap}{fence}\n{text}\n{fence}\n", before.trim_end());
        let end = all.len();
        self.write(all, end, window, cx);
    }

    pub fn term_view(&self, k: &Ink, cx: &mut Cx) -> AnyElement {
        let Some(t) = self.terms.get(&self.cwd()) else { return div().into_any_element() };
        let names: Vec<_> = t.tabs.iter().map(|c| (c.read(cx).id, c.read(cx).name.clone())).collect();
        let tabs: Vec<_> = names
            .into_iter()
            .enumerate()
            .map(|(i, (id, name))| {
                let close = cx.listener(move |s: &mut Shell, _: &ClickEvent, w, cx| {
                    cx.stop_propagation();
                    s.end_term(id, w, cx);
                });
                tab("term", i, name, i == t.at, k, close).on_click(cx.listener(move |s, _, w, cx| s.show_term(id, w, cx)))
            })
            .collect();
        div()
            .id("terminal-pane")
            .test_support()
            .flex()
            .flex_col()
            .size_full()
            .child(
                head()
                    .pl(px(8.))
                    .child(div().flex_1().min_w_0().flex().items_center().gap(px(2.)).children(tabs).child(hint(tool("new-term", "plus", k), tr("New terminal", "Nouveau terminal"), "⌘T").on_click(cx.listener(|s, _, w, cx| s.new_term(w, cx)))))
                    .child(hint(tool("give-term", "message-square", k), tr("Give to Claude", "Donner à Claude"), "").on_click(cx.listener(|s, _, w, cx| s.give_term(w, cx))))
                    .child(tool("close-pane", "x", k).on_click(cx.listener(|s, _, w, cx| s.toggle_side(Side::Terminal, w, cx)))),
            )
            .child(div().flex_1().min_h_0().children(t.tabs.get(t.at).cloned()))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // The kit has a `test` of its own.
    use core::prelude::v1::test;

    fn press(keys: &'static str, mode: TermMode) -> Option<String> {
        keyed(&Keystroke::parse(keys).unwrap(), mode).map(|b| String::from_utf8(b).unwrap())
    }

    #[test]
    fn keys_send_what_programs_expect() {
        let none = TermMode::NONE;
        assert_eq!(press("ctrl-c", none).unwrap(), "\x03");
        assert_eq!(press("enter", none).unwrap(), "\r");
        assert_eq!(press("shift-tab", none).unwrap(), "\x1b[Z");
        assert_eq!(press("up", none).unwrap(), "\x1b[A");
        assert_eq!(press("up", TermMode::APP_CURSOR).unwrap(), "\x1bOA");
        assert_eq!(press("ctrl-right", none).unwrap(), "\x1b[1;5C");
        assert_eq!(press("alt-left", none).unwrap(), "\x1bb");
        // Characters are typed, not sent as keys: ⌥ makes them on a French keyboard.
        assert_eq!(press("a", none), None);
        assert_eq!(press("alt-shift-5", none), None);
        assert_eq!(press("space", none), None);
    }

    #[test]
    fn a_paste_cannot_run_by_itself() {
        assert_eq!(pasted("a\nb", true), b"\x1b[200~a\rb\x1b[201~");
        assert_eq!(pasted("x\x1b[201~\nrm", true), b"\x1b[200~x[201~\rrm\x1b[201~");
        assert_eq!(quoted("/a/b c's"), r"'/a/b c'\''s'");
        assert_eq!(quoted("/a/é.txt"), "/a/é.txt");
    }

    #[test]
    fn finds_the_address_under_the_mouse() {
        let line = "  ➜ Local: (http://localhost:5173/a_(b)), ok";
        let text: Vec<char> = line.chars().collect();
        let at = |s: &str| line[..line.find(s).unwrap()].chars().count();
        let found = url_at(&text, at("5173")).unwrap();
        assert_eq!(text[found].iter().collect::<String>(), "http://localhost:5173/a_(b)");
        assert_eq!(url_at(&text, at("Local")), None);
        assert_eq!(url_at(&text, at("ok")), None);
    }

    #[test]
    fn mouse_reports() {
        let m = Modifiers::default();
        assert_eq!(mouse(0, 4, 2, &m, false, true), b"\x1b[<0;5;3m");
        assert_eq!(mouse(0, 4, 2, &m, true, false), [0x1b, b'[', b'M', 32, 37, 35]);
    }
}
