//! The palette: dark glass, one lighter sheet on it, and a few muted colors that each mean one thing.

use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode, highlighter::HighlightTheme};
use gpui_kit::*;
use std::sync::Arc;

/// How clear the window and the sheet are: 0 is solid, 1 lets everything through.
#[derive(Clone, Copy)]
pub struct Glass {
    pub window: f32,
    pub sheet: f32,
}

impl Global for Glass {}

#[derive(Clone, Copy)]
pub struct Ink {
    pub dark: bool,
    /// Tint of the window: the blurred desktop shows through it.
    pub glass: Hsla,
    /// The sheet the conversation lies on.
    pub panel: Hsla,
    /// What floats above the sheet: field, requests, search.
    pub card: Hsla,
    /// Sunken area inside a card.
    pub well: Hsla,
    pub ink: Hsla,
    /// Body text of the replies.
    pub soft: Hsla,
    pub dim: Hsla,
    pub faint: Hsla,
    pub line: Hsla,
    pub fill: Hsla,
    pub fill_strong: Hsla,
    /// Claude waits for the user. Nothing else takes this color.
    pub signal: Hsla,
    pub added: Hsla,
    pub removed: Hsla,
}

fn c(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// The clearer the glass, the closer the quiet text comes to full ink: grey on a photo can't be read.
fn firm(mut k: Ink, clear: f32) -> Ink {
    let t = (clear * 1.15).clamp(0., 1.);
    let mix = |a: Hsla, b: Hsla| Hsla { h: b.h, s: a.s + (b.s - a.s) * t, l: a.l + (b.l - a.l) * t, a: 1. };
    (k.soft, k.dim, k.faint) = (mix(k.soft, k.ink), mix(k.dim, k.ink), mix(k.faint, mix(k.dim, k.ink)));
    k.line.a += 0.10 * t;
    k.fill.a += 0.06 * t;
    k.fill_strong.a += 0.10 * t;
    k
}

pub fn ink(cx: &App) -> Ink {
    let clear = cx.try_global::<Glass>().copied().unwrap_or(Glass { window: 0.2, sheet: 0. });
    let (glass, sheet) = (1. - clear.window, 1. - clear.sheet);
    let k = if cx.theme().is_dark() {
        let w = c(0xFFFFFF);
        Ink {
            dark: true,
            glass: c(0x141416).opacity(glass),
            panel: c(0x111113).opacity(sheet),
            card: c(0x1D1D20),
            well: c(0x131315),
            ink: c(0xF2F2F3),
            soft: c(0xD6D6D9),
            dim: c(0xAEAEB4),
            faint: c(0x909097),
            line: w.opacity(0.08),
            fill: w.opacity(0.06),
            fill_strong: w.opacity(0.11),
            signal: c(0xF0A35E),
            added: c(0x86BF94),
            removed: c(0xDB8A86),
        }
    } else {
        let b = c(0x000000);
        Ink {
            dark: false,
            glass: c(0xF0F0F3).opacity(glass),
            panel: c(0xFFFFFF).opacity(sheet),
            card: c(0xFFFFFF),
            well: c(0xF6F6F7),
            ink: c(0x18181A),
            soft: c(0x2E2E32),
            dim: c(0x54545B),
            faint: c(0x66666D),
            line: b.opacity(0.09),
            fill: b.opacity(0.05),
            fill_strong: b.opacity(0.09),
            signal: c(0xA8560C),
            added: c(0x2C7A45),
            removed: c(0xB0403B),
        }
    };
    firm(k, clear.window.max(clear.sheet))
}

/// Puts the palette on the kit's components too (field, markdown, scrollbars), code included.
pub fn apply(dark: bool, cx: &mut App) {
    Theme::change(if dark { ThemeMode::Dark } else { ThemeMode::Light }, None, cx);
    let k = ink(cx);
    let code = muted_code(&cx.theme().highlight_theme, dark);
    Theme::update(cx, |t| {
        let transparent = k.panel.opacity(0.);
        // The kit's root paints this one: clear, or the glass would be hidden.
        t.colors.background = transparent;
        t.colors.foreground = k.ink;
        t.colors.muted = k.well;
        t.colors.muted_foreground = k.dim;
        t.colors.accent = k.fill;
        t.colors.accent_foreground = k.ink;
        t.colors.border = k.line;
        t.colors.input = k.line;
        t.colors.ring = k.dim;
        t.colors.caret = k.ink;
        t.colors.link = k.ink;
        t.colors.primary = k.ink;
        t.colors.secondary = k.fill;
        t.colors.popover = k.card;
        t.colors.selection = k.ink.opacity(0.22);
        t.colors.scrollbar = transparent;
        t.colors.table = transparent;
        t.colors.table_head = k.fill;
        t.colors.table_head_foreground = k.dim;
        t.colors.table_even = transparent;
        t.highlight_theme = code;
        t.font_size = px(14.);
        t.mono_font_family = "Menlo".into();
        t.mono_font_size = px(12.);
        t.radius = px(6.);
        t.radius_lg = px(12.);
    });
}

/// Syntax colors with most of their color taken out: enough to read the code by, not enough to shout.
fn muted_code(theme: &HighlightTheme, dark: bool) -> Arc<HighlightTheme> {
    fn walk(v: &mut serde_json::Value, dark: bool) {
        match v {
            serde_json::Value::Object(o) => {
                for (key, v) in o.iter_mut() {
                    if key != "color" {
                        walk(v, dark);
                        continue;
                    }
                    // The kit writes a color as an HSLA object, a theme file as a hex string.
                    let color = match v.as_str() {
                        Some(hex) => Rgba::try_from(hex).ok().map(Hsla::from),
                        None => serde_json::from_value::<Hsla>(v.clone()).ok(),
                    };
                    let Some(color) = color else { continue };
                    let l = if dark { color.l.clamp(0.70, 0.88) } else { color.l.clamp(0.20, 0.38) };
                    if let Ok(muted) = serde_json::to_value(Hsla { h: color.h, s: (color.s * 0.42).min(CODE_COLOR), l, a: 1. }) {
                        *v = muted;
                    }
                }
            }
            serde_json::Value::Array(a) => a.iter_mut().for_each(|v| walk(v, dark)),
            _ => {}
        }
    }
    let Ok(mut json) = serde_json::to_value(theme) else { return Arc::new(theme.clone()) };
    walk(&mut json["style"]["syntax"], dark);
    // Comments step back.
    if let Ok(quiet) = serde_json::to_value(Hsla { h: 0., s: 0., l: if dark { 0.55 } else { 0.44 }, a: 1. }) {
        for name in ["comment", "comment.doc"] {
            json["style"]["syntax"][name]["color"] = quiet.clone();
        }
    }
    Arc::new(serde_json::from_value(json).unwrap_or_else(|_| theme.clone()))
}

const CODE_COLOR: f32 = 0.42;

#[cfg(test)]
mod tests {
    use super::{CODE_COLOR, muted_code};
    use gpui_kit::component::highlighter::HighlightTheme;

    #[test]
    fn code_stays_muted() {
        for (theme, dark) in [(HighlightTheme::default_dark(), true), (HighlightTheme::default_light(), false)] {
            let muted = muted_code(&theme, dark);
            for name in ["keyword", "string", "number", "comment", "function", "type"] {
                let color = muted.style(name).and_then(|s| s.color).expect(name);
                assert!(color.s <= CODE_COLOR + 0.01, "{name}");
            }
        }
    }
}
