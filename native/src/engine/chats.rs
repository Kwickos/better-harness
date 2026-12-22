//! Conversations that belong to no project. The CLI always needs a working folder: each one gets
//! its own, so their files don't mix. Claude Desktop does the same with its `scratch-…` folders,
//! and its conversations are recognized too.

use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// Appended to the system prompt.
pub const PROMPT: &str = "This conversation belongs to no project: the user just wants to talk, ask or get something made. \
The working folder is an empty one, private to this conversation. Don't look for a codebase in it. \
Put the files you make there, and show the user the ones they want.";

/// "2026-12-22-1a2b3c"
fn dated(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() == 17 && b.iter().enumerate().all(|(i, c)| if matches!(i, 4 | 7 | 10) { *c == b'-' } else if i < 10 { c.is_ascii_digit() } else { c.is_ascii_hexdigit() })
}

/// A folder made for one conversation without a project, by this app, its web version or Claude Desktop.
pub fn loose(cwd: &str) -> bool {
    let cwd = cwd.trim_end_matches('/');
    let Some((parent, name)) = cwd.rsplit_once('/') else { return false };
    (parent.ends_with("/chats") && dated(name)) || (parent.contains("/Claude/scratch-workspaces/") && name.starts_with("scratch-")) || (name == "sans-dossier" && parent.contains("/dev.betterharness."))
}

/// Year, month and day of a number of days since 1970.
fn day(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}

/// Makes the folder of a new conversation.
pub fn fresh(root: &Path) -> Result<String, String> {
    let days = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() / 86_400);
    let (y, m, d) = day(days as i64);
    let id = uuid::Uuid::new_v4().simple().to_string();
    let dir = root.join(format!("{y:04}-{m:02}-{d:02}-{}", &id[..6]));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir.to_string_lossy().into_owned())
}

#[cfg(test)]
mod tests {
    use super::{day, fresh, loose};

    #[test]
    fn folders_without_a_project() {
        assert!(loose("/Users/a/Library/Application Support/Claude/scratch-workspaces/x/y/scratch-2026-12-16-92f12d"));
        assert!(loose("/Users/a/Library/Application Support/dev.betterharness.desktop/sans-dossier"));
        assert!(!loose("/Users/a/Code/scratch-2026-12-16-92f12d"));
        assert!(!loose("/Users/a/Code/chats") && !loose("/Users/a/Code/chats/server") && !loose(""));
        let root = std::env::temp_dir().join(format!("bh-{}", uuid::Uuid::new_v4())).join("chats");
        let (a, b) = (fresh(&root).unwrap(), fresh(&root).unwrap());
        assert!(a != b && loose(&a) && std::path::Path::new(&b).is_dir());
        let _ = std::fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn days() {
        assert_eq!((day(0), day(19_782), day(20_809)), ((1970, 1, 1), (2024, 2, 29), (2026, 12, 22)));
    }
}
