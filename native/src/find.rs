//! Searching the conversation on screen, and the marks of the user's own messages along its edge.

use crate::app::*;
use crate::convo::{Convo, Row};
use crate::engine::i18n::tr;
use crate::ink::Ink;
use crate::motion::enter;
use crate::view::{Cx, icon, lift, tool};
use gpui_kit::component::input::Textarea;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

#[derive(Default)]
pub struct Find {
    /// Rows that contain what is searched.
    pub hits: Vec<usize>,
    pub at: usize,
}

impl Find {
    pub fn row(&self) -> Option<usize> {
        self.hits.get(self.at).copied()
    }
}

fn holds(row: &Row, query: &str) -> bool {
    match row {
        Row::User(t) | Row::Text(t) | Row::Error(t) => fold(t).contains(query),
        Row::Turn { rows, .. } => rows.iter().any(|r| holds(r, query)),
        Row::Work { steps, thought } => fold(thought).contains(query) || steps.iter().any(|s| fold(&s.summary).contains(query)),
        Row::Next { recap, ask, .. } => fold(recap).contains(query) || fold(ask).contains(query),
        Row::Files { files, caption, .. } => fold(caption).contains(query) || files.iter().any(|f| fold(&f.name).contains(query)),
        Row::Page(p) => p.title.as_ref().is_some_and(|t| fold(t).contains(query)),
    }
}

fn go_to(c: &Convo, ix: usize) {
    c.list.set_follow_mode(FollowMode::Normal);
    c.list.scroll_to(ListOffset { item_ix: ix, offset_in_item: px(-60.) });
}

impl Shell {
    pub fn toggle_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.find.take().is_some() {
            self.input.update(cx, |i, cx| i.focus(window, cx));
        } else {
            self.close_btw(window, cx);
            self.find = Some(Find::default());
            self.find_input.update(cx, |i, cx| {
                i.set_value("", window, cx);
                i.focus(window, cx);
            });
        }
        cx.notify();
    }

    pub fn look_up(&mut self, cx: &mut Context<Self>) {
        let q = fold(self.find_input.read(cx).value().trim());
        let Page::Convo(sid) = &self.page else { return };
        let (Some(c), Some(f)) = (self.convos.get(sid), &mut self.find) else { return };
        f.hits = if q.is_empty() { vec![] } else { c.rows.iter().enumerate().filter(|(_, r)| holds(r, &q)).map(|(i, _)| i).collect() };
        // The last one first: what is searched is most often recent.
        f.at = f.hits.len().saturating_sub(1);
        self.show_hit(cx);
    }

    pub fn next_hit(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(f) = self.find.as_mut().filter(|f| !f.hits.is_empty()) {
            f.at = (f.at as isize - by).rem_euclid(f.hits.len() as isize) as usize;
        }
        self.show_hit(cx);
    }

    fn show_hit(&mut self, cx: &mut Context<Self>) {
        let Page::Convo(sid) = &self.page else { return };
        if let (Some(ix), Some(c)) = (self.find.as_ref().and_then(Find::row), self.convos.get_mut(sid)) {
            if let Some(Row::Turn { open, .. }) = c.rows.get_mut(ix) {
                *open = true;
                c.changed(ix);
            }
            go_to(c, ix);
        }
        cx.notify();
    }

    pub fn find_view(&self, k: &Ink, cx: &mut Cx) -> Option<AnyElement> {
        let f = self.find.as_ref()?;
        let typed = !self.find_input.read(cx).value().trim().is_empty();
        let count = if f.hits.is_empty() { tr("none", "aucun").to_string() } else { format!("{} / {}", f.hits.len() - f.at, f.hits.len()) };
        let bar = div()
            .w(px(330.))
            .h(px(40.))
            .pl(px(12.))
            .pr(px(6.))
            .flex()
            .items_center()
            .rounded(px(13.))
            .bg(k.card)
            .border_1()
            .border_color(k.line)
            .shadow(lift(k))
            .child(icon("search", 14., k.faint))
            .child(div().id("find-field").test_support().flex_1().min_w_0().child(Textarea::new(&self.find_input).appearance(false).bordered(false).text_size(px(13.)).line_height(px(19.))))
            .when(typed, |d| d.child(div().flex_none().px(px(6.)).text_size(px(12.)).text_color(k.faint).child(count)))
            .child(tool("find-up", "chevron-up", k).on_click(cx.listener(|s, _, _, cx| s.next_hit(1, cx))))
            .child(tool("find-down", "chevron-down", k).on_click(cx.listener(|s, _, _, cx| s.next_hit(-1, cx))))
            .child(tool("find-close", "x", k).on_click(cx.listener(|s, _, w, cx| s.toggle_find(w, cx))));
        Some(div().absolute().top(px(8.)).right(px(16.)).child(enter(bar, "find-in", -6.)).into_any_element())
    }

    /// One mark per message of the user, to go back to it.
    pub fn rail(&self, c: &Convo, k: &Ink, cx: &mut Cx) -> Option<AnyElement> {
        let mine: Vec<(usize, SharedString)> = c.rows.iter().enumerate().filter_map(|(i, r)| if let Row::User(t) = r { Some((i, t.clone())) } else { None }).collect();
        if mine.len() < 3 {
            return None;
        }
        let top = c.list.logical_scroll_top().item_ix;
        let here = mine.iter().rposition(|(i, _)| *i <= top + 1).unwrap_or(0);
        let from = mine.len().saturating_sub(28);
        let (ink, faint) = (k.ink, k.faint);
        Some(
            div()
                .absolute()
                .right(px(4.))
                .top_0()
                .bottom_0()
                .flex()
                .flex_col()
                .justify_center()
                .children(mine.into_iter().enumerate().skip(from).map(|(n, (ix, text))| {
                    let short: SharedString = text.chars().take(90).collect::<String>().replace('\n', " ").into();
                    div()
                        .id(("mine", ix))
                        .test_support()
                        .group("mine")
                        .w(px(26.))
                        .h(px(13.))
                        .flex()
                        .items_center()
                        .justify_end()
                        .pr(px(4.))
                        .cursor_pointer()
                        .child(div().h(px(2.)).w(px(if n == here { 14. } else { 8. })).rounded_full().bg(if n == here { ink } else { faint.opacity(0.5) }).group_hover("mine", move |s| s.w(px(18.)).bg(ink)))
                        .tooltip(move |w, cx| Tooltip::new(short.clone()).max_w(px(320.)).build(w, cx))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if let Page::Convo(sid) = &s.page {
                                if let Some(c) = s.convos.get(sid) {
                                    go_to(c, ix);
                                }
                            }
                            cx.notify();
                        }))
                }))
                .into_any_element(),
        )
    }
}
