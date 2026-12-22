//! Notices when the window stops answering, and writes down what it was doing: a freeze that
//! comes and goes leaves nothing else to look at.

use gpui_kit::*;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

static BEAT: AtomicU64 = AtomicU64::new(0);
/// Reports kept, the oldest go first.
const KEPT: usize = 5;

/// `BH_STALL` changes how many milliseconds make a freeze.
pub fn start(dir: PathBuf, cx: &mut App) {
    let limit = std::env::var("BH_STALL").ok().and_then(|v| v.parse().ok()).unwrap_or(2000u64);
    let pace = Duration::from_millis((limit / 4).clamp(25, 500));
    // This clock stops while the Mac sleeps.
    let born = Instant::now();
    let now = move || born.elapsed().as_millis() as u64;
    cx.spawn(async move |cx| {
        loop {
            BEAT.store(now(), Ordering::Relaxed);
            cx.background_executor().timer(pace).await;
        }
    })
    .detach();
    let _ = std::thread::Builder::new().name("watch".into()).spawn(move || {
        let mut told = u64::MAX;
        loop {
            std::thread::sleep(pace);
            let beat = BEAT.load(Ordering::Relaxed);
            if beat != told && now().saturating_sub(beat) > limit {
                told = beat;
                report(&dir);
            }
        }
    });
}

fn report(dir: &std::path::Path) {
    if std::fs::create_dir_all(dir).is_err() {
        return;
    }
    let mut old: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    old.sort();
    for p in old.iter().take(old.len().saturating_sub(KEPT - 1)) {
        let _ = std::fs::remove_file(p);
    }
    let file = dir.join(format!("{}.txt", crate::app::now_ms()));
    let _ = std::process::Command::new("/usr/bin/sample").arg(std::process::id().to_string()).arg("1").arg("-file").arg(file).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
}
