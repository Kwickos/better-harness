//! A shell in a pseudo-terminal, and the screen its output draws. Alacritty's engine does the
//! emulation; its own thread reads the shell, so a flood of output never holds the window.

use alacritty_terminal::event::{Event, EventListener, WindowSize};
use alacritty_terminal::event_loop::{EventLoop, EventLoopSender, Msg};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::sync::FairMutex;
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::tty::{self, Options, Shell};
use std::borrow::Cow;
use std::collections::HashMap;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

/// Lines kept above the screen.
const HISTORY: usize = 10_000;

/// What the window has to hear about.
pub enum Said {
    /// The screen changed. Not said again until `Terminal::seen`.
    Drawn,
    Other(Event),
}

#[derive(Clone)]
pub struct Ear {
    tx: UnboundedSender<Said>,
    told: Arc<AtomicBool>,
    keys: Arc<OnceLock<EventLoopSender>>,
}

impl EventListener for Ear {
    fn send_event(&self, ev: Event) {
        match ev {
            Event::Wakeup => {
                if !self.told.swap(true, Ordering::AcqRel) {
                    let _ = self.tx.send(Said::Drawn);
                }
            }
            // An answer the program waits for: straight back, without the window.
            Event::PtyWrite(text) => {
                if let Some(keys) = self.keys.get() {
                    let _ = keys.send(Msg::Input(text.into_bytes().into()));
                }
            }
            Event::MouseCursorDirty | Event::CursorBlinkingChange | Event::Bell => {}
            ev => {
                let _ = self.tx.send(Said::Other(ev));
            }
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Size {
    pub cols: u16,
    pub rows: u16,
    /// Of a cell, in points.
    pub cell: (u16, u16),
}

impl Size {
    pub fn window(self) -> WindowSize {
        WindowSize { num_lines: self.rows, num_cols: self.cols, cell_width: self.cell.0, cell_height: self.cell.1 }
    }
}

impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.rows as usize
    }
    fn screen_lines(&self) -> usize {
        self.rows as usize
    }
    fn columns(&self) -> usize {
        self.cols as usize
    }
}

pub struct Terminal {
    pub term: Arc<FairMutex<Term<Ear>>>,
    keys: EventLoopSender,
    told: Arc<AtomicBool>,
    /// The shell's own process, and the terminal's end we ask who is in front.
    shell: i32,
    fd: OwnedFd,
}

impl Terminal {
    /// Starts the user's shell in a folder. Forks: not to be called while drawing.
    pub fn open(cwd: &str, size: Size) -> Result<(Self, UnboundedReceiver<Said>), String> {
        let program = std::env::var("SHELL").ok().filter(|s| Path::new(s).is_file()).unwrap_or_else(|| "/bin/zsh".into());
        Self::run(Shell::new(program, vec!["-l".into()]), cwd, size)
    }

    fn run(shell: Shell, cwd: &str, size: Size) -> Result<(Self, UnboundedReceiver<Said>), String> {
        let home = || dirs::home_dir().unwrap_or_else(|| "/".into());
        let dir = Some(PathBuf::from(cwd)).filter(|d| d.is_dir()).unwrap_or_else(home);
        let options = Options { shell: Some(shell), working_directory: Some(dir), drain_on_exit: true, env: env() };
        let pty = tty::new(&options, size.window(), 0).map_err(|e| e.to_string())?;
        // The other programs the app starts must not hold this terminal open.
        let fd = unsafe {
            let raw = pty.file().as_raw_fd();
            libc::fcntl(raw, libc::F_SETFD, libc::FD_CLOEXEC);
            let copy = libc::fcntl(raw, libc::F_DUPFD_CLOEXEC, 0);
            if copy < 0 {
                return Err(std::io::Error::last_os_error().to_string());
            }
            OwnedFd::from_raw_fd(copy)
        };
        let shell = pty.child().id() as i32;
        let (tx, rx) = unbounded_channel();
        let ear = Ear { tx, told: Arc::default(), keys: Arc::default() };
        let config = Config { scrolling_history: HISTORY, ..Config::default() };
        let term = Arc::new(FairMutex::new(Term::new(config, &size, ear.clone())));
        let (told, slot) = (ear.told.clone(), ear.keys.clone());
        let work = EventLoop::new(term.clone(), ear, pty, true, false).map_err(|e| e.to_string())?;
        let keys = work.channel();
        let _ = slot.set(keys.clone());
        work.spawn();
        Ok((Self { term, keys, told, shell, fd }, rx))
    }

    pub fn write(&self, bytes: impl Into<Cow<'static, [u8]>>) {
        let bytes = bytes.into();
        if !bytes.is_empty() {
            let _ = self.keys.send(Msg::Input(bytes));
        }
    }

    pub fn resize(&self, size: Size) {
        self.term.lock().resize(size);
        let _ = self.keys.send(Msg::Resize(size.window()));
    }

    /// The window is about to draw: tell it about what comes next.
    pub fn seen(&self) {
        self.told.store(false, Ordering::Release);
    }

    /// The program in front: the shell when nothing runs.
    pub fn front(&self) -> Option<String> {
        let group = unsafe { libc::tcgetpgrp(self.fd.as_raw_fd()) };
        name(if group > 0 { group } else { self.shell }).or_else(|| name(self.shell))
    }

    /// Something other than the shell runs.
    pub fn busy(&self) -> bool {
        let group = unsafe { libc::tcgetpgrp(self.fd.as_raw_fd()) };
        group > 0 && group != self.shell
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        // As a terminal that closes does: what runs in it hears that it hung up.
        let group = unsafe { libc::tcgetpgrp(self.fd.as_raw_fd()) };
        if group > 0 && group != self.shell {
            unsafe { libc::kill(-group, libc::SIGHUP) };
        }
        let _ = self.keys.send(Msg::Shutdown);
    }
}

fn name(pid: i32) -> Option<String> {
    let mut buf = [0u8; 128];
    let n = unsafe { libc::proc_name(pid, buf.as_mut_ptr().cast(), buf.len() as u32) };
    (n > 0).then(|| String::from_utf8_lossy(&buf[..n as usize]).trim_start_matches('-').to_string())
}

fn env() -> HashMap<String, String> {
    let mut env: HashMap<String, String> = [("TERM", "xterm-256color"), ("COLORTERM", "truecolor"), ("TERM_PROGRAM", "BetterHarness"), ("TERM_PROGRAM_VERSION", env!("CARGO_PKG_VERSION"))].map(|(k, v)| (k.into(), v.into())).into();
    // Started from the Finder, the app has no locale: accents would come out as codes.
    if ["LC_ALL", "LC_CTYPE", "LANG"].iter().all(|k| std::env::var(k).map_or(true, |v| v.is_empty())) {
        env.insert("LANG".into(), super::i18n::tr("en_US.UTF-8", "fr_FR.UTF-8").into());
    }
    env
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    const SIZE: Size = Size { cols: 60, rows: 12, cell: (7, 15) };

    fn sh(script: &str) -> (Terminal, UnboundedReceiver<Said>) {
        Terminal::run(Shell::new("/bin/sh".into(), vec!["-c".into(), script.into()]), "/", SIZE).unwrap()
    }

    fn screen(t: &Terminal) -> String {
        let term = t.term.lock();
        term.grid().display_iter().map(|c| c.cell.c).collect()
    }

    fn until(what: &str, mut f: impl FnMut() -> bool) {
        let start = Instant::now();
        while !f() {
            assert!(start.elapsed() < Duration::from_secs(10), "{what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_shell_talks_hears_and_knows_its_size() {
        let (t, mut rx) = sh("stty size; read x; echo \"got-$x\"; pwd");
        until("size", || screen(&t).contains("12 60"));
        t.write(b"\xc3\xa9t\xc3\xa9\r".to_vec());
        until("answer", || screen(&t).contains("got-été"));
        until("end", || loop {
            match rx.try_recv() {
                Ok(Said::Other(Event::Exit)) => return true,
                Ok(_) => continue,
                Err(_) => return false,
            }
        });
    }

    #[test]
    fn closing_stops_what_runs() {
        let (t, _rx) = sh("echo pid-$$-; sleep 100");
        until("pid", || screen(&t).matches('-').count() >= 2);
        let pid: i32 = screen(&t).split('-').nth(1).unwrap().parse().unwrap();
        assert_eq!(unsafe { libc::kill(pid, 0) }, 0);
        drop(t);
        until("gone", || unsafe { libc::kill(pid, 0) } != 0);
    }

    #[test]
    fn a_flood_is_told_once() {
        let (t, mut rx) = sh("i=0; while [ $i -lt 3000 ]; do echo line-$i; i=$((i+1)); done; sleep 1");
        until("last", || screen(&t).contains("line-2999"));
        let mut drawn = 0;
        while let Ok(said) = rx.try_recv() {
            drawn += matches!(said, Said::Drawn) as usize;
        }
        assert_eq!(drawn, 1);
    }
}
