//! What can stand beside the conversation: one pane at a time, each with its icon at the top.

use crate::app::*;
use crate::engine::i18n::tr;
use crate::ink::Ink;
use crate::motion::SLIDE;
use crate::view::{Acts, BAR, Cx, fading, icon};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side {
    Files,
    Changes,
    Terminal,
    Browser,
    Phone,
    Pages,
    Agents,
}

impl Side {
    pub fn icon(self) -> &'static str {
        match self {
            Side::Files => "pane-files",
            Side::Changes => "pane-changes",
            Side::Terminal => "pane-terminal",
            Side::Browser => "pane-browser",
            Side::Phone => "pane-phone",
            Side::Pages => "pane-pages",
            Side::Agents => "pane-agents",
        }
    }

    /// Filled in while its pane is open.
    pub fn icon_on(self) -> &'static str {
        match self {
            Side::Files => "pane-files-on",
            Side::Changes => "pane-changes-on",
            Side::Terminal => "pane-terminal-on",
            Side::Browser => "pane-browser-on",
            Side::Phone => "pane-phone-on",
            Side::Pages => "pane-pages-on",
            Side::Agents => "pane-agents-on",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Side::Files => tr("Files", "Fichiers"),
            Side::Changes => tr("Changes", "Changements"),
            Side::Terminal => tr("Terminal", "Terminal"),
            Side::Browser => tr("Browser and servers", "Navigateur et serveurs"),
            Side::Phone => tr("iOS simulator", "Simulateur iOS"),
            Side::Pages => tr("Published pages", "Pages publiées"),
            Side::Agents => tr("Agents at work", "Agents au travail"),
        }
    }

    pub fn keys(self) -> &'static str {
        match self {
            Side::Files => "⇧⌘F",
            Side::Changes => "⌘D",
            Side::Terminal => "⇧⌘T",
            Side::Browser => "⇧⌘B",
            Side::Phone => "⇧⌘S",
            Side::Pages => "",
            Side::Agents => "⇧⌘A",
        }
    }
}

impl Shell {
    /// The panes there is a use for right now.
    pub fn sides(&self) -> Vec<Side> {
        let talk = match &self.page {
            Page::Convo(sid) => self.convos.get(sid),
            Page::Index => None,
        };
        // Without a project there is nothing to compare, and no file until Claude makes some.
        let mut all = match self.loose(&self.cwd()) {
            true if talk.is_none() => vec![Side::Browser],
            true => vec![Side::Files, Side::Terminal, Side::Browser],
            false => vec![Side::Files, Side::Changes, Side::Terminal, Side::Browser],
        };
        if self.hub.is_none() || crate::engine::simulator::available() {
            all.push(Side::Phone);
        }
        if talk.is_some_and(|c| !c.artifacts.is_empty()) {
            all.push(Side::Pages);
        }
        if talk.is_some() {
            all.push(Side::Agents);
        }
        all
    }

    pub fn toggle_side(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        if self.side == Some(side) {
            if side == Side::Browser && self.at_work() {
                self.hands_off.insert(self.page_key());
            }
            if self.typing_in(window, cx).is_some() {
                self.input.update(cx, |i, cx| i.focus(window, cx));
            }
            return self.close_side(cx);
        }
        self.hands_off.remove(&self.page_key());
        self.open_side(side, window, cx);
    }

    pub fn at_work(&self) -> bool {
        matches!(&self.page, Page::Convo(sid) if self.convos.get(sid).is_some_and(|c| c.started.is_some()))
    }

    pub fn open_side(&mut self, side: Side, window: &mut Window, cx: &mut Context<Self>) {
        if !self.sides().contains(&side) {
            return;
        }
        self.settings = None;
        if self.side == Some(side) {
            return cx.notify();
        }
        let before = self.side.replace(side);
        // From one pane to another, nothing slides.
        self.slid = before.is_none();
        self.leaving = None;
        if before == Some(Side::Phone) {
            self.leave_screen();
        }
        match side {
            Side::Files => self.list_files(cx),
            Side::Changes => self.load_changes(cx),
            Side::Terminal => {
                self.wake_term(window, cx);
                self.focus_term(window, cx);
            }
            Side::Browser => self.follow_folder(window, cx),
            Side::Phone => self.refresh_devices(cx),
            Side::Pages => self.first_page(cx),
            Side::Agents => self.animate_world(cx),
        }
        cx.notify();
    }

    /// The pane open for another conversation may have no use in this one.
    pub fn fit_side(&mut self, cx: &mut Context<Self>) {
        if self.side.is_some_and(|s| !self.sides().contains(&s)) {
            self.close_side(cx);
        }
    }

    pub fn close_side(&mut self, cx: &mut Context<Self>) {
        let Some(side) = self.side.take() else { return };
        match side {
            Side::Phone => self.leave_screen(),
            Side::Browser => self.rest_page(),
            _ => {}
        }
        self.leaving = Some(side);
        self.slid = true;
        self.after_slide(cx);
        cx.notify();
    }

    /// Once out of sight, what slid away is no longer drawn.
    pub fn after_slide(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SLIDE).await;
            let _ = this.update(cx, |s, cx| {
                s.leaving = None;
                s.sidebar_leaving = false;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn side_view(&self, side: Side, k: &Ink, cx: &mut Cx) -> AnyElement {
        match side {
            Side::Files => self.files_view(k, cx),
            Side::Changes => self.changes_pane(k, cx).into_any_element(),
            Side::Terminal => self.term_view(k, cx),
            Side::Browser => self.pane_view(k, cx),
            Side::Phone => self.phone_view(k, cx),
            Side::Pages => self.pages_view(k, cx),
            Side::Agents => self.agents_view(k, cx),
        }
    }

    /// Something is open over the window.
    pub fn busy(&self) -> bool {
        self.picker.is_some() || self.preview.is_some() || self.menu.is_some() || self.resizing.is_some()
    }

    /// Each page goes where this frame wants it.
    pub fn tend_webs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cwd = self.cwd();
        let on = |side: Side| self.settings.is_none() && self.side == Some(side);
        for (key, p) in &self.panes {
            for t in &p.tabs {
                let here = on(Side::Browser) && *key == cwd && p.now().id == t.id && t.page.is_some();
                if let Some(w) = &mut *t.web.borrow_mut() {
                    w.tend(here, p.held() && p.work().id == t.id, window, cx);
                }
            }
        }
        if let Some(w) = &mut *self.local.borrow_mut() {
            w.tend(on(Side::Files) && self.doc.in_web() || on(Side::Pages) && self.gallery.shown, false, window, cx);
        }
    }

    /// Does a page have the keyboard?
    pub fn page_has_keys(&self, window: &Window, cx: &App) -> bool {
        let has = |slot: &crate::under::Slot| slot.borrow().as_ref().and_then(|w| w.shown()).is_some_and(|p| p.focus_handle(cx).is_focused(window));
        has(&self.local) || self.panes.values().flat_map(|p| &p.tabs).any(|t| has(&t.web))
    }

    /// Room for the local file's web view.
    pub fn local_view(&self, k: &Ink) -> AnyElement {
        crate::under::room(&self.local, k)
    }

    pub fn show_local(&mut self, url: String, window: &mut Window, cx: &mut Context<Self>) {
        if self.local_url == url && self.local.borrow().is_some() {
            return;
        }
        *self.local.borrow_mut() = None;
        match crate::web::Web::file(&url, window) {
            Ok(w) => *self.local.borrow_mut() = Some(w),
            Err(e) => self.say(e, cx),
        }
        self.local_url = url;
        cx.notify();
    }
}

/// Top of a pane.
pub fn head() -> Div {
    div().flex_none().h(px(BAR)).pl(px(16.)).pr(px(8.)).flex().items_center().gap(px(2.))
}

/// One tab at the top of a pane. Its cross only shows under the mouse.
pub fn tab<N: Into<SharedString>, C: Fn(&ClickEvent, &mut Window, &mut App) + 'static>(kind: &'static str, i: usize, name: N, on: bool, k: &Ink, close: C) -> impl Acts + use<N, C> {
    let (hover, ink) = (k.fill, k.ink);
    let group = SharedString::from(format!("{kind}-{i}"));
    div()
        .id((kind, i))
        .test_support()
        .group(group.clone())
        .flex_1()
        .min_w_0()
        .max_w(px(190.))
        .h(px(28.))
        .pl(px(11.))
        .pr(px(5.))
        .flex()
        .items_center()
        .gap(px(4.))
        .rounded(px(9.))
        .text_size(px(12.5))
        .cursor_pointer()
        .map(|d| if on { d.bg(k.fill_strong).text_color(k.ink) } else { d.text_color(k.dim).hover(move |s| s.bg(hover)) })
        .child(div().flex_1().min_w_0().child(fading(name.into())))
        .child(
            div()
                .id(SharedString::from(format!("{kind}-close-{i}")))
                .test_support()
                .flex_none()
                .size(px(18.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(5.))
                .invisible()
                .group_hover(group, |s| s.visible())
                .hover(move |s| s.bg(ink.opacity(0.12)))
                .child(icon("x", 11., k.dim))
                .on_click(close),
        )
}
