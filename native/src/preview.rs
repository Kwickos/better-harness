//! Pictures: how those Claude sends are laid out, and the preview that opens over the window.

use crate::app::*;
use crate::engine::files_tool::{self, Attachment};
use crate::engine::rt;
use crate::engine::i18n::tr;
use crate::motion::enter;
use crate::view::{Cx, hint, icon};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub struct Preview {
    pub files: Vec<Attachment>,
    pub at: usize,
    /// At its real size, to scroll through.
    pub full: bool,
    pub scroll: ScrollHandle,
}

const GAP: f32 = 8.;

/// Rows of pictures that share a height, none enlarged. `sizes`: their own; `size`: what Claude asked for.
pub fn arrange(sizes: &[(f32, f32)], size: &str, width: f32) -> Vec<Vec<(f32, f32)>> {
    let tall = match size {
        "small" => 120.,
        "large" => 420.,
        "full" => 760.,
        _ => 240.,
    };
    let mut rows: Vec<Vec<(f32, f32)>> = vec![];
    let mut used = 0.;
    for &(w, h) in sizes {
        let s = (tall / h).min(width / w).min(1.);
        let (w, h) = (w * s, h * s);
        if let (Some(row), true) = (rows.last_mut(), size != "full") {
            let room = width - GAP * row.len() as f32;
            // A little smaller rather than alone on the next line.
            let shrink = (room / (used + w)).min(1.);
            if shrink >= 0.7 && used < room {
                row.push((w, h));
                used += w;
                if shrink < 1. {
                    row.iter_mut().for_each(|p| *p = (p.0 * shrink, p.1 * shrink));
                    used = width;
                }
                continue;
            }
        }
        rows.push(vec![(w, h)]);
        used = w;
    }
    rows
}

impl Shell {
    pub fn preview(&mut self, files: Vec<Attachment>, at: usize, cx: &mut Context<Self>) {
        self.preview = Some(Preview { files, at, full: false, scroll: ScrollHandle::new() });
        self.menu = None;
        cx.notify();
    }

    /// A picture known only by its path.
    pub fn preview_file(&mut self, path: String, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let Ok(file) = rt::spawn_blocking(move || files_tool::describe("", &path)).await else { return };
            let _ = this.update(cx, |s, cx| s.preview(vec![file], 0, cx));
        })
        .detach();
    }

    pub fn close_preview(&mut self, cx: &mut Context<Self>) {
        self.preview = None;
        cx.notify();
    }

    pub fn turn_preview(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(p) = &mut self.preview {
            p.at = (p.at as isize + by).rem_euclid(p.files.len() as isize) as usize;
            p.full = false;
            cx.notify();
        }
    }

    pub fn preview_view(&self, window: &Window, cx: &mut Cx) -> Option<AnyElement> {
        let p = self.preview.as_ref()?;
        let file = p.files.get(p.at)?.clone();
        let path = file.path.clone();
        let all = window.viewport_size();
        let (room_w, room_h) = (f32::from(all.width) - 140., f32::from(all.height) - 132.);
        // Always on black, whatever the theme.
        let (white, dim) = (hsla(0., 0., 1., 0.95), hsla(0., 0., 1., 0.6));
        let round = |id: &'static str, name: &'static str| {
            div().id(id).test_support().flex_none().size(px(32.)).flex().items_center().justify_center().rounded_full().cursor_pointer().hover(|s| s.bg(hsla(0., 0., 1., 0.14))).active(|s| s.opacity(0.6)).child(icon(name, 17., white))
        };
        let known = file.width.zip(file.height).map(|(w, h)| (w as f32, h as f32));
        let fits = known.map(|(w, h)| (room_w / w).min(room_h / h).min(1.));
        let picture = img(std::path::PathBuf::from(&path)).rounded(px(8.));
        let picture = match (known, fits) {
            (Some((w, h)), Some(s)) => {
                let s = if p.full { 1. } else { s };
                picture.w(px(w * s)).h(px(h * s))
            }
            _ => picture.w(px(room_w)).h(px(room_h)).object_fit(ObjectFit::Contain),
        };
        let zooms = fits.is_some_and(|s| s < 1.);
        let picture = div()
            .id("preview-picture")
            .test_support()
            .flex_none()
            .when(zooms, |d| d.cursor(if p.full { CursorStyle::PointingHand } else { CursorStyle::Crosshair }))
            .on_click(cx.listener(move |s, _, _, cx| {
                cx.stop_propagation();
                if let (true, Some(p)) = (zooms, &mut s.preview) {
                    p.full = !p.full;
                    p.scroll.set_offset(point(px(0.), px(0.)));
                    cx.notify();
                }
            }))
            .child(picture);
        let stage = if p.full {
            div().id("preview-full").size_full().overflow_scroll().track_scroll(&p.scroll).child(div().flex().items_center().justify_center().min_w_full().min_h_full().w(px(known?.0)).h(px(known?.1)).child(picture)).into_any_element()
        } else {
            enter(div().size_full().flex().items_center().justify_center().child(picture), SharedString::from(format!("picture-{path}")), 10.).into_any_element()
        };
        let (reveal, out) = (path.clone(), path.clone());
        let many = p.files.len() > 1;
        let bar = div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(56.))
            // The window buttons are there.
            .pl(px(92.))
            .pr(px(14.))
            .flex()
            .items_center()
            .gap(px(4.))
            .text_color(white)
            .child(div().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(file.name.clone()))
            .when_some(known, |d, (w, h)| d.child(div().flex_none().pl(px(8.)).text_color(dim).child(format!("{w} × {h}"))))
            .child(div().flex_1())
            .when(many, |d| d.child(div().flex_none().pr(px(8.)).text_color(dim).child(format!("{} / {}", p.at + 1, p.files.len()))))
            .child(hint(round("preview-finder", "folder-open"), tr("Show in Finder", "Afficher dans le Finder"), "").on_click(move |_, _, cx| {
                cx.stop_propagation();
                drop(std::process::Command::new("/usr/bin/open").arg("-R").arg(&reveal).spawn())
            }))
            .when(file.safe, |d| {
                d.child(hint(round("preview-out", "external-link"), tr("Open in its app", "Ouvrir dans son app"), "").on_click(move |_, _, cx| {
                    cx.stop_propagation();
                    drop(std::process::Command::new("/usr/bin/open").arg(&out).spawn())
                }))
            })
            .child(round("preview-close", "x").on_click(cx.listener(|s, _, _, cx| s.close_preview(cx))));
        let turn = |id: &'static str, name: &'static str, by: isize, cx: &mut Cx| {
            round(id, name).on_click(cx.listener(move |s, _, _, cx| {
                cx.stop_propagation();
                s.turn_preview(by, cx);
            }))
        };
        let side = || div().absolute().top_0().bottom_0().flex().items_center();
        let arrows = many.then(|| [side().left(px(16.)).child(turn("preview-before", "chevron-left", -1, cx)), side().right(px(16.)).child(turn("preview-after", "chevron-right", 1, cx))]);
        let veil = div()
            .id("preview")
            .test_support()
            .occlude()
            .size_full()
            .bg(hsla(0., 0., 0.03, 0.93))
            .on_click(cx.listener(|s, _, _, cx| s.close_preview(cx)))
            .child(div().absolute().inset_0().when(!p.full, |d| d.pt(px(56.)).pb(px(20.))).when(p.full, |d| d.top(px(56.))).child(stage))
            .child(bar)
            .children(arrows.into_iter().flatten());
        Some(deferred(div().absolute().inset_0().child(enter(div().size_full().child(veil), "preview-in", 0.))).with_priority(3).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::arrange;

    #[test]
    fn pictures_share_rows_and_are_never_enlarged() {
        let wide = (1600., 900.);
        assert_eq!(arrange(&[wide], "full", 710.), vec![vec![(710., 399.375)]]);
        assert!((arrange(&[wide], "small", 710.)[0][0].1 - 120.).abs() < 0.1);
        // Two fit side by side once a little smaller.
        let two = arrange(&[wide, wide], "", 710.);
        assert_eq!(two.len(), 1);
        assert!((two[0][0].0 * 2. + 8. - 710.).abs() < 0.1);
        assert_eq!(arrange(&[wide, wide, wide], "medium", 710.).len(), 2);
        assert_eq!(arrange(&[(64., 64.)], "full", 710.), vec![vec![(64., 64.)]]);
        assert!(arrange(&[(900., 1900.); 5], "", 710.).iter().all(|r| r.iter().map(|p| p.0).sum::<f32>() + 8. * (r.len() - 1) as f32 <= 710.1));
    }
}
