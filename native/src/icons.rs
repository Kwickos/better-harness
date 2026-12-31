//! Icons: Solar, by 480 Design (CC BY 4.0, see `assets/icons/LICENSE.md`). The kit's own
//! components ask for theirs by name: those get the Solar drawing too when there is one.

use gpui_kit::assets::Assets;
use gpui_kit::{AssetSource, Result, SharedString};
use std::borrow::Cow;

macro_rules! solar {
    ($($name:literal,)*) => {
        fn solar(name: &str) -> Option<&'static [u8]> {
            match name {
                $($name => Some(include_bytes!(concat!("../assets/icons/", $name, ".svg"))),)*
                _ => None,
            }
        }
    };
}

#[rustfmt::skip]
solar![
    "a-arrow-down", "a-arrow-up", "app-window", "archive", "archive-restore", "arrow-down",
    "arrow-left", "arrow-right", "arrow-up", "at-sign", "bot", "camera", "check", "chevron-down",
    "chevron-left", "chevron-right", "chevron-up", "circle", "circle-alert", "circle-check",
    "circle-stop", "circle-x", "close", "copy", "corner-down-right", "cup", "diff", "ellipsis",
    "external-link", "eye", "eye-off", "file", "file-check", "file-diff", "file-text", "folder",
    "folder-open", "folder-plus", "gallery", "gauge", "git-branch", "globe", "home", "info",
    "keyboard", "list", "list-todo", "message-circle-question-mark", "message-square", "monitor",
    "moon", "pane-agents", "pane-agents-on", "pane-browser", "pane-browser-on", "pane-changes",
    "pane-changes-on", "pane-files", "pane-files-on", "pane-pages", "pane-pages-on", "pane-phone",
    "pane-phone-on", "pane-terminal", "pane-terminal-on", "panel-left", "paperclip", "pencil", "pin", "play", "plug", "plus", "power",
    "rotate-cw", "search", "server", "settings", "settings-2", "shield-check", "shield-off",
    "smartphone", "sort", "sparkles", "square", "square-pen", "sun", "swatch-book", "terminal",
    "trash", "triangle-alert", "undo", "wand-sparkles", "wrench", "x",
];

pub struct Icons;

impl AssetSource for Icons {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match path.strip_prefix("icons/").and_then(|p| p.strip_suffix(".svg")).and_then(solar) {
            Some(drawing) => Ok(Some(drawing.into())),
            None => Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        Assets.list(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A missing icon draws nothing and says nothing: this is the only thing that would tell.
    #[test]
    fn every_icon_is_bundled() {
        for source in [include_str!("view.rs"), include_str!("app.rs"), include_str!("panes.rs"), include_str!("settings.rs"), include_str!("side.rs"), include_str!("files.rs"), include_str!("find.rs"), include_str!("pages.rs"), include_str!("sim.rs"), include_str!("agents.rs"), include_str!("motion.rs"), include_str!("preview.rs"), include_str!("term.rs")] {
            // These two also pick languages and creatures by name.
            let names = !source.contains("fn language(") && !source.contains("fn species(");
            for call in source.split("icon(\"").skip(1).chain(source.split("tool(\"").skip(1).filter_map(|c| c.split("\", \"").nth(1))).chain(source.split("=> \"").skip(if names { 1 } else { usize::MAX })) {
                let name = call.split('"').next().unwrap_or_default();
                if name.is_empty() || !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
                    continue;
                }
                assert!(solar(name).is_some(), "{name}");
            }
        }
    }
}
