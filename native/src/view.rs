//! Drawing: a sheet of glass, the conversations on it, and the current one on a raised panel.

use crate::app::*;
use crate::convo::{asked, Convo, Row, Step, lasted, questions, wording};
use crate::engine::updates::UpdateState;
use crate::engine::i18n::tr;
use crate::files::linked;
use crate::ink::{Ink, ink};
use crate::motion::{chevron, enter, enter_if, slide};
use crate::pal::behind;
use crate::pictures::picture;
use crate::settings::Tab;
use crate::side::{Side, head};
pub use crate::fade::fading;
use gpui_kit::component::input::Textarea;
use gpui_kit::component::text::TextView;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub const COLUMN: f32 = 760.;
pub const BAR: f32 = 44.;
/// Between the panels and the edge of the window.
const GAP: f32 = 8.;
pub const MONO: &str = "Menlo";

pub type Cx<'a> = Context<'a, Shell>;

fn column() -> Div {
    div().w_full().max_w(px(COLUMN)).mx_auto().px(px(24.))
}

pub fn icon(name: &str, size: f32, color: Hsla) -> Svg {
    svg().path(format!("icons/{name}.svg")).flex_none().size(px(size)).text_color(color)
}

/// The key that does the same, drawn as a key.
pub fn cap(keys: impl Into<SharedString>, k: &Ink) -> Div {
    div().flex_none().h(px(18.)).px(px(5.)).flex().items_center().rounded(px(5.)).bg(k.fill).text_size(px(11.)).text_color(k.faint).child(keys.into())
}

/// A clickable box, whatever the test driver wraps it in.
pub trait Acts: StatefulInteractiveElement + ParentElement + Styled + IntoElement + FluentBuilder {}
impl<T: StatefulInteractiveElement + ParentElement + Styled + IntoElement + FluentBuilder> Acts for T {}

thread_local! {
    /// Something is open over the window: names of icons would be drawn over it.
    static COVERED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Says what an icon does, and its keys, once the mouse stays on it.
pub fn hint<T: Acts>(el: T, text: &'static str, keys: &'static str) -> T {
    if COVERED.get() {
        return el;
    }
    el.tooltip(move |w, cx| {
        Tooltip::element(move |_, cx| {
            let k = ink(cx);
            div().flex().items_center().gap(px(8.)).text_size(px(12.)).child(text).when(!keys.is_empty(), |d| d.child(div().text_color(k.faint).child(keys)))
        })
        .build(w, cx)
    })
}

/// Square button with only an icon.
pub fn tool<T: Into<SharedString>>(id: T, name: &str, k: &Ink) -> impl Acts + use<T> {
    let hover = k.fill_strong;
    let id: ElementId = id.into().into();
    div().id(id).relative().test_support().flex_none().size(px(28.)).flex().items_center().justify_center().rounded(px(8.)).cursor_pointer().hover(move |s| s.bg(hover)).active(|s| s.opacity(0.6).pt(px(1.))).child(icon(name, 15., k.dim))
}

/// Setting under the field: icon, value.
pub fn chip<T: Into<SharedString>>(id: T, k: &Ink) -> impl Acts + use<T> {
    let hover = k.fill_strong;
    let id: ElementId = id.into().into();
    div().id(id).relative().test_support().flex_none().h(px(28.)).px(px(8.)).flex().items_center().gap(px(6.)).rounded(px(8.)).cursor_pointer().text_size(px(12.)).text_color(k.dim).hover(move |s| s.bg(hover)).active(|s| s.opacity(0.6))
}

#[derive(Clone, Copy, PartialEq)]
pub enum Weight {
    Main,
    Plain,
    Ghost,
}

pub fn button<T: Into<SharedString>>(id: T, weight: Weight, k: &Ink) -> impl Acts + use<T> {
    let hover = k.fill_strong;
    let id: ElementId = id.into().into();
    div()
        .id(id)
        .test_support()
        .flex_none()
        .h(px(30.))
        .px(px(13.))
        .flex()
        .items_center()
        .gap(px(8.))
        .rounded(px(15.))
        .cursor_pointer()
        .active(|s| s.opacity(0.7).pt(px(1.)))
        .text_size(px(12.5))
        .font_weight(FontWeight::MEDIUM)
        .map(|d| match weight {
            Weight::Main => d.bg(k.ink).text_color(k.card).hover(|s| s.opacity(0.88)),
            Weight::Plain => d.bg(k.fill_strong).text_color(k.ink).hover(|s| s.opacity(0.8)),
            Weight::Ghost => d.text_color(k.dim).hover(move |s| s.bg(hover)),
        })
}

/// Nine dots a light runs through while Claude works.
pub fn spark(beat: usize, color: Hsla) -> Div {
    const PATH: [usize; 8] = [0, 1, 2, 5, 8, 7, 6, 3];
    let lit = |i: usize| match PATH.iter().position(|p| *p == i) {
        None => 0.35,
        Some(at) => match (beat + PATH.len() - at) % PATH.len() {
            0 => 1.,
            1 => 0.7,
            2 => 0.42,
            _ => 0.16,
        },
    };
    div().flex_none().size(px(13.)).flex().flex_col().justify_between().children((0..3).map(|y| div().flex().justify_between().children((0..3).map(|x| div().size(px(3.)).rounded(px(1.)).bg(color.opacity(lit(y * 3 + x)))))))
}

fn elapsed(c: &Convo) -> String {
    c.started.map(|t| lasted(t.elapsed().as_secs() * 1000)).unwrap_or_default()
}

pub fn lift(k: &Ink) -> Vec<BoxShadow> {
    let shade = |y: f32, blur: f32, a: f32| BoxShadow { color: hsla(0., 0., 0., a), offset: point(px(0.), px(y)), blur_radius: px(blur), spread_radius: px(0.), inset: false };
    if k.dark { vec![shade(1., 2., 0.3), shade(10., 28., 0.32)] } else { vec![shade(1., 2., 0.05), shade(8., 24., 0.08)] }
}

/// The least the conversation keeps beside a pane.
const SHEET_MIN: f32 = 370.;

/// A project being moved in the sidebar.
#[derive(Clone)]
struct Dragged(SharedString);

impl Render for Dragged {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let k = ink(cx);
        div().h(px(30.)).px(px(10.)).flex().items_center().gap(px(8.)).rounded(px(8.)).bg(k.card).border_1().border_color(k.line).shadow(lift(&k)).text_size(px(13.)).text_color(k.ink).child(icon("folder", 15., k.dim)).child(self.0.clone())
    }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let k = ink(cx);
        let sheet = |d: Div| d.flex().flex_col().min_h_0().rounded(px(12.)).overflow_hidden();
        self.tend_webs(window, cx);
        let all = f32::from(window.viewport_size().width);
        let side = self.side.or(self.leaving).filter(|_| self.settings.is_none());
        // Too narrow for three columns: the sidebar makes room while a pane is open.
        let crowded = self.side.is_some() && self.settings.is_none() && all - self.prefs.sidebar_width < 2. * SHEET_MIN;
        if crowded != self.crowded {
            self.crowded = crowded;
            if self.prefs.sidebar {
                self.slid = true;
                self.sidebar_leaving = crowded;
                self.after_slide(cx);
            }
        }
        let beside = if self.sidebar_shown() { self.prefs.sidebar_width } else { 0. };
        let wide = ((all - beside) * self.prefs.side).round().min(all - beside - SHEET_MIN);
        self.sheet_width = all - beside - if side.is_some() { wide } else { 0. };
        self.side_width = wide;
        let wide = px(wide);
        self.tend_pal(window, cx);
        COVERED.set(self.busy());
        let body = match self.page.clone() {
            _ if self.settings.is_some() => self.settings_view(self.settings.unwrap(), &k, cx).into_any_element(),
            Page::Index => self.home(&k, cx).into_any_element(),
            Page::Convo(sid) => self.conversation(&sid, &k, cx).into_any_element(),
        };
        div()
            .relative()
            .flex()
            .size_full()
            .bg(k.glass)
            .text_color(k.ink)
            .text_size(px(13.))
            .line_height(relative(1.45))
            .when(self.sidebar_shown() || self.sidebar_leaving, |d| d.child(slide("sidebar-slide", self.sidebar_shown(), self.slid, px(self.prefs.sidebar_width), self.sidebar(&k, cx))))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .p(px(GAP))
                    .when(self.sidebar_shown(), |d| d.pl(px(0.)))
                    .child(sheet(div().relative().flex_1().min_w_0()).bg(k.panel).drag_over::<ExternalPaths>(move |s, _, _, _| s.border_1().border_color(k.dim)).on_drop(cx.listener(|s, paths: &ExternalPaths, _, cx| s.attach(paths.paths().iter().map(|p| p.display().to_string()).collect(), cx))).child(self.bar(&k, cx)).child(body).children(self.pointed.filter(|_| self.settings.is_none()).map(|side| {
                        let name = div().h(px(28.)).px(px(10.)).flex().items_center().gap(px(8.)).rounded(px(9.)).bg(k.card).border_1().border_color(k.line).shadow(lift(&k)).text_size(px(12.)).child(side.name()).child(div().text_color(k.faint).child(side.keys()));
                        deferred(div().absolute().top(px(BAR - 3.)).right(px(10.)).child(enter(name, SharedString::from(format!("name-{side:?}")), -4.)))
                    })))
                    .when_some(side, |d, side| {
                        let open = self.side.is_some();
                        let pane = sheet(div().absolute().top_0().bottom_0().right_0().left(px(GAP))).bg(k.panel).child(div().relative().size_full().child(self.side_view(side, &k, cx)));
                        d.child(self.grip(Edge::Side, cx)).child(slide("side-slide", open, self.slid, wide, div().relative().size_full().child(pane)))
                    }),
            )
            .when(self.resizing.is_some(), |d| {
                let me = cx.entity();
                // Heard from anywhere in the window: under the mouse there is often the strip itself,
                // which hides what is behind it, and the end of the gesture was lost.
                let listen = canvas(
                    |_, _, _| {},
                    move |_, _, window, _| {
                        let (mover, ender) = (me.clone(), me);
                        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture {
                                let all = f32::from(window.viewport_size().width);
                                // Released out of the window, or in another app: nothing is held anymore.
                                mover.update(cx, |s, cx| if ev.dragging() { s.resize(f32::from(ev.position.x), all, cx) } else { s.end_resize(cx) });
                            }
                        });
                        window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture {
                                ender.update(cx, |s, cx| s.end_resize(cx));
                            }
                        });
                    },
                );
                d.child(deferred(div().absolute().inset_0().occlude().cursor(CursorStyle::ResizeLeftRight).child(listen.size_full())).with_priority(4))
            })
            .when_some(self.notice.clone(), |d, text| {
                d.child(deferred(div().absolute().top(px(60.)).left_0().right_0().flex().justify_center().child(enter(
                    div().max_w(px(520.)).flex().items_center().gap(px(8.)).px(px(14.)).py(px(9.)).rounded(px(12.)).bg(k.card).border_1().border_color(k.line).shadow(lift(&k)).child(icon("circle-alert", 14., k.signal)).child(div().min_w_0().child(text)),
                    "notice",
                    -8.,
                ))).with_priority(1))
            })
            .children(self.preview_view(window, cx))
            // Deferred like the side question, which would otherwise be drawn over it.
            .when(self.picker.is_some(), |d| d.child(deferred(enter(div().absolute().inset_0().child(self.picker_view(&k, cx)), "picker-in", 0.)).with_priority(2)))
            .when_some(self.menu_view(&k, window, cx), |d, m| d.child(m))
    }
}

impl Shell {
    // ---------- sidebar ----------

    fn sidebar(&self, k: &Ink, cx: &mut Cx) -> impl IntoElement + use<> {
        let nav = |id: &'static str, name: &str, label: &'static str, keys: &'static str| {
            let hover = k.fill;
            div()
                .id(id)
                .test_support()
                .h(px(30.))
                .px(px(9.))
                .flex()
                .items_center()
                .gap(px(9.))
                .rounded(px(8.))
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .active(|s| s.opacity(0.7))
                .child(icon(name, 15., k.dim))
                .child(div().flex_1().child(label))
                .child(div().text_size(px(11.)).text_color(k.faint).child(keys))
        };
        let mut titled = false;
        let rows: Vec<AnyElement> = self
            .lines()
            .into_iter()
            .enumerate()
            .map(|(i, l)| {
                // The first project sits right under the title, the others a little apart.
                let first = std::mem::replace(&mut titled, matches!(l, Line::Projects { .. }));
                let row = match l {
                    Line::Label(Group::Yours) => label(tr("Your turn", "À toi"), k.faint).into_any_element(),
                    Line::Label(Group::Running) => label(tr("Running", "En cours"), k.faint).into_any_element(),
                    Line::Label(_) => label(tr("Pinned", "Épinglées"), k.faint).into_any_element(),
                    Line::Chats { folded } => self.chats_head(folded, k, cx),
                    Line::Projects { folded } => self.projects_head(folded, k, cx),
                    Line::Project { name, cwd, folded } => self.project_head(i, name, cwd, folded, k, cx).when(first, |d| d.pt(px(0.))).into_any_element(),
                    Line::Entry(e) => self.entry(i, &e, k, cx),
                    Line::More { name, hidden, open } => {
                        let ink = k.ink;
                        div()
                            .id(("more", i))
                            .pl(px(32.))
                            .h(px(26.))
                            .flex()
                            .items_center()
                            .text_size(px(12.))
                            .text_color(k.faint)
                            .cursor_pointer()
                            .hover(move |s| s.text_color(ink))
                            .child(if open { tr("Show less", "Réduire").to_string() } else { format!("{hidden} {}", tr("more", "de plus")) })
                            .on_click(cx.listener(move |s, _, _, cx| {
                                if !s.unfolded.remove(&name) {
                                    s.unfolded.insert(name.clone());
                                }
                                cx.notify();
                            }))
                            .into_any_element()
                    }
                };
                div().opacity(self.melt(i)).child(row).into_any_element()
            })
            .collect();
        // The fades depend on the layout: drawn once more when it turns out different.
        let (scroll, seen, me) = (self.index_scroll.clone(), self.index_scroll.max_offset(), cx.entity_id());
        let settle = canvas(
            move |_, window, _| {
                if scroll.max_offset() != seen {
                    window.on_next_frame(move |_, cx| cx.notify(me));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_0();
        div()
            .id("sidebar")
            .test_support()
            .relative()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(self.prefs.sidebar_width))
            .h_full()
            .child(div().h(px(BAR + GAP)).pt(px(GAP)).flex_none().flex().items_center().justify_end().pr(px(12.)).gap(px(2.)).window_control_area(WindowControlArea::Drag).children(self.awake_mark(k, cx)).child(hint(tool("hide-sidebar", "panel-left", k), tr("Hide the sidebar", "Masquer la barre latérale"), "⌘B").on_click(cx.listener(|s, _, _, cx| s.toggle_sidebar(cx)))))
            .child(
                div()
                    .flex_none()
                    .px(px(10.))
                    .pb(px(6.))
                    .child(nav("new", "square-pen", tr("New conversation", "Nouvelle conversation"), "⌘N").when(self.page == Page::Index && self.settings.is_none(), |d| d.bg(k.fill_strong)).on_click(cx.listener(|s, _, w, cx| s.go_index(w, cx))))
                    .child(nav("all", "search", tr("Search", "Rechercher"), "⌘K").on_click(cx.listener(|s, _, w, cx| s.palette(w, cx)))),
            )
            .child(div().id("list").flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.index_scroll).px(px(10.)).pb(px(12.)).children(rows))
            .child(settle)
            .child(self.grip(Edge::Sidebar, cx))
            .child(
                div()
                    .flex_none()
                    .px(px(10.))
                    .py(px(8.))
                    .when(matches!(self.release, UpdateState::Ready { .. }), |d| d.child(nav("update", "rotate-cw", tr("Restart to update", "Redémarrer pour mettre à jour"), "").on_click(cx.listener(|s, _, _, cx| s.restart_updated(cx)))))
                    .child(nav("settings", "settings-2", tr("Settings", "Réglages"), "⌘,").when(self.settings.is_some(), |d| d.bg(k.fill_strong)).on_click(cx.listener(|s, _, _, cx| s.toggle_settings(cx)))),
            )
    }

    /// Rows melt near the edge the list goes on past.
    fn melt(&self, i: usize) -> f32 {
        const LENGTH: f32 = 46.;
        let scroll = &self.index_scroll;
        let (Some(row), list) = (scroll.bounds_for_item(i), scroll.bounds()) else { return 1. };
        let (at, max) = (f32::from(scroll.offset().y), f32::from(scroll.max_offset().y));
        let middle = f32::from(row.center().y) + at;
        // The fade comes in with the scroll, so the ends of the list stay whole.
        let edge = |distance: f32, beyond: f32| {
            let t = ((distance - 4.) / LENGTH).clamp(0., 1.);
            1. - (1. - t * t * (3. - 2. * t)) * (beyond / 24.).clamp(0., 1.)
        };
        edge(middle - f32::from(list.top()), -at).min(edge(f32::from(list.bottom()) - middle, max + at))
    }

    fn resize(&mut self, x: f32, all: f32, cx: &mut Context<Self>) {
        match self.resizing {
            Some(Edge::Sidebar) => self.prefs.sidebar_width = x.clamp(210., 420.),
            Some(Edge::Side) => {
                let left = if self.sidebar_shown() { self.prefs.sidebar_width } else { 0. };
                self.prefs.side = ((all - x) / (all - left)).clamp(0.28, 0.68);
            }
            None => return,
        }
        cx.notify();
    }

    fn end_resize(&mut self, cx: &mut Context<Self>) {
        if self.resizing.take().is_some() {
            self.save_prefs();
            cx.notify();
        }
    }

    /// The strip that resizes what is beside it.
    fn grip(&self, edge: Edge, cx: &mut Cx) -> impl IntoElement + use<> {
        let strip = div().id(if edge == Edge::Sidebar { "grip-sidebar" } else { "grip-side" }).test_support().occlude().cursor(CursorStyle::ResizeLeftRight).on_mouse_down(
            MouseButton::Left,
            cx.listener(move |s, ev: &MouseDownEvent, _, cx| {
                // A double click puts the size back.
                let fresh = Prefs::default();
                match (ev.click_count, edge) {
                    (2, Edge::Sidebar) => s.prefs.sidebar_width = fresh.sidebar_width,
                    (2, Edge::Side) => s.prefs.side = fresh.side,
                    _ => {}
                }
                s.resizing = Some(edge);
                cx.notify();
            }),
        );
        match edge {
            Edge::Sidebar => strip.absolute().top_0().bottom_0().right(px(-6.)).w(px(8.)),
            // It fills the gap between the two panels.
            Edge::Side => strip.flex_none().w(px(GAP)).mr(px(-GAP)),
        }
    }

    /// Remembers where a button is, for its menu.
    pub fn spot(&self, id: &'static str) -> impl IntoElement + use<> {
        let spots = self.spots.clone();
        canvas(
            move |bounds, _, _| {
                spots.borrow_mut().insert(id, bounds);
            },
            |_, _, _, _| {},
        )
        .absolute().inset_0()
    }

    fn menu_view(&self, k: &Ink, window: &Window, cx: &mut Cx) -> Option<AnyElement> {
        let m = self.menu.as_ref()?;
        let spot = self.spots.borrow().get(m.id).copied();
        // Buttons at the end of their row: the menu ends where they do.
        let usage = m.id == "usage";
        let end = m.id == "usage" || m.id == "servers" || m.id == "language" || m.id.starts_with("doc") || m.id == "page-delete" || m.id == "discard" || m.id.starts_with("tree-") || m.id.starts_with("default-");
        let up = spot.is_some_and(|b| b.center().y > window.viewport_size().height * 0.5);
        let (at, corner) = match (m.at, spot) {
            (Some(at), _) => (at, Anchor::TopLeft),
            // Up from the field, down from the bar.
            (_, Some(b)) if up && end => (point(b.right(), b.top() - px(6.)), Anchor::BottomRight),
            (_, Some(b)) if up => (point(b.left(), b.top() - px(6.)), Anchor::BottomLeft),
            (_, Some(b)) if end => (point(b.right(), b.bottom() + px(6.)), Anchor::TopRight),
            (_, Some(b)) => (point(b.left(), b.bottom() + px(6.)), Anchor::TopLeft),
            _ => return None,
        };
        let marks = m.items.iter().any(|i| i.on);
        let card = div()
            .id("menu-card")
            .test_support()
            .occlude()
            .min_w(px(210.))
            .max_w(px(380.))
            .max_h(px(430.))
            .overflow_y_scroll()
            .p(px(5.))
            .rounded(px(13.))
            .bg(k.card)
            .border_1()
            .border_color(k.line)
            .shadow(lift(k))
            .text_size(px(13.))
            .text_color(k.ink)
            .on_mouse_down_out(cx.listener(|s, _, _, cx| s.leave_menu(cx)))
            .when(usage, |d| d.child(self.usage_card(k)))
            .children(m.items.iter().enumerate().map(|(i, it)| {
                let hover = k.fill;
                div().child(
                    div()
                        .id(("menu-item", i))
                        .test_support()
                        .h(px(31.))
                        .px(px(9.))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .rounded(px(8.))
                        .when(m.cursor == Some(i) && !it.on || m.cursor == Some(i) && marks, |d| d.bg(k.fill_strong))
                        .when(!it.note, |d| d.cursor_pointer().hover(move |s| s.bg(hover)).on_click(cx.listener(move |s, _, w, cx| s.run_menu(i, w, cx))))
                        .when(!it.icon.is_empty(), |d| d.child(icon(it.icon, 15., k.dim)))
                        .child(div().flex_1().min_w_0().child(fading(it.label.clone())))
                        .when(!it.hint.is_empty(), |d| d.child(div().flex_none().pl(px(12.)).text_size(px(12.)).text_color(k.faint).child(it.hint.clone())))
                        .when(it.on, |d| d.child(icon("check", 14., k.ink))),
                )
            }));
        Some(deferred(anchored().position(at).anchor(corner).snap_to_window_with_margin(px(8.)).child(enter(div().child(card), SharedString::from(format!("menu-{}", m.id)), if up { 6. } else { -6. }))).with_priority(2).into_any_element())
    }

    /// Head of a part of the sidebar: a click folds it, and `tool` is what it can do.
    fn part_head(&self, id: &'static str, name: &'static str, key: &'static str, folded: bool, tool: AnyElement, k: &Ink, cx: &mut Cx) -> AnyElement {
        let ink = k.ink;
        section(k.faint)
            .id(id)
            .test_support()
            .group(id)
            .pr(px(4.))
            .flex()
            .items_center()
            .gap(px(5.))
            .cursor_pointer()
            .hover(move |s| s.text_color(ink))
            .child(name)
            .child(div().when(!folded, |d| d.invisible().group_hover(id, |s| s.visible())).child(chevron(SharedString::from(format!("fold-{id}")), !folded, 11., k.faint)))
            .child(div().flex_1())
            .child(tool)
            .on_click(cx.listener(move |s, _, _, cx| s.fold_project(key, cx)))
            .into_any_element()
    }

    fn chats_head(&self, folded: bool, k: &Ink, cx: &mut Cx) -> AnyElement {
        let new = hint(tool("new-chat", "plus", k).size(px(22.)), tr("New conversation without a project", "Nouvelle conversation sans projet"), "⇧⌘N").on_click(cx.listener(|s, _, w, cx| {
            cx.stop_propagation();
            s.start_chat(w, cx);
        }));
        self.part_head("chats", tr("Chats", "Chats"), CHATS, folded, new.into_any_element(), k, cx)
    }

    fn projects_head(&self, folded: bool, k: &Ink, cx: &mut Cx) -> AnyElement {
        let sort = hint(tool("sort", "sort", k).size(px(22.)).child(self.spot("sort")), tr("Sort the projects", "Trier les projets"), "").on_click(cx.listener(|s, _, _, cx| {
            cx.stop_propagation();
            s.open_menu("sort", s.sort_items(), cx);
        }));
        self.part_head("projects", tr("Projects", "Projets"), PROJECTS, folded, sort.into_any_element(), k, cx)
    }

    fn project_head(&self, i: usize, name: String, cwd: String, folded: bool, k: &Ink, cx: &mut Cx) -> Div {
        let (hover, strong, ink) = (k.fill, k.fill_strong, k.ink);
        let (fold, onto, mine, home) = (name.clone(), name.clone(), name.clone(), cwd.clone());
        let line = k.ink;
        div()
            .pt(px(6.))
            .child(
                div()
                    .id(("project", i))
                    .test_support()
                    .group("project")
                    .h(px(30.))
                    .pl(px(9.))
                    .pr(px(4.))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .text_color(k.dim)
                    .hover(move |s| s.bg(hover).text_color(ink))
                    // Dragged onto another, it takes its place.
                    .on_drag(Dragged(name.clone().into()), |d, _, _, cx| cx.new(|_| d.clone()))
                    .drag_over::<Dragged>(move |s, _, _, _| s.bg(hover).border_1().border_color(line.opacity(0.35)))
                    .on_drop(cx.listener(move |s, d: &Dragged, _, cx| s.move_project(&d.0, &onto, cx)))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |s, ev: &MouseDownEvent, _, cx| {
                        let items = s.project_items(&mine, &home);
                        s.menu_left = None;
                        s.open_menu("project", items, cx);
                        if let Some(m) = &mut s.menu {
                            m.at = Some(ev.position);
                        }
                    }))
                    .child(icon(if folded { "folder" } else { "folder-open" }, 15., k.dim))
                    .child(div().min_w_0().font_weight(FontWeight::MEDIUM).child(fading(name)))
                    .child(div().flex_none().when(!folded, |d| d.invisible().group_hover("project", |s| s.visible())).child(chevron(("fold", i), !folded, 12., k.faint)))
                    .child(div().flex_1())
                    .child(
                        div().id(("start-in", i)).test_support().flex_none().size(px(22.)).flex().items_center().justify_center().rounded(px(6.)).invisible().group_hover("project", |s| s.visible()).hover(move |s| s.bg(strong)).child(icon("plus", 14., k.dim)).on_click(cx.listener(move |s, _, w, cx| {
                            cx.stop_propagation();
                            s.start_in(cwd.clone(), w, cx);
                        })),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| s.fold_project(&fold, cx))),
            )
    }

    fn entry(&self, i: usize, e: &Entry, k: &Ink, cx: &mut Cx) -> AnyElement {
        let here = self.settings.is_none() && matches!(&self.page, Page::Convo(sid) if e.sid.as_ref() == Some(sid));
        let hover = k.fill;
        let (entry, other) = (e.clone(), e.clone());
        let side = match e.group {
            Group::Yours => div().size(px(7.)).rounded_full().bg(k.signal).into_any_element(),
            Group::Running => spark(self.beat, k.ink).into_any_element(),
            Group::Pinned => icon("pin", 12., k.faint).into_any_element(),
            Group::Chats | Group::Recent => div().into_any_element(),
        };
        div()
            .id(("entry", i))
            .test_support()
            .h(px(30.))
            .px(px(9.))
            .flex()
            .items_center()
            .gap(px(9.))
            .rounded(px(8.))
            .cursor_pointer()
            .when(here, |d| d.bg(k.fill_strong))
            .when(!here, |d| d.hover(move |s| s.bg(hover)))
            .child(div().w(px(14.)).flex_none().flex().justify_center().child(side))
            .child(div().flex_1().min_w_0().text_color(if here || e.group < Group::Pinned { k.ink } else { k.soft }).child(fading(e.title.clone())))
            .on_mouse_down(MouseButton::Right, cx.listener(move |s, ev: &MouseDownEvent, _, cx| {
                let items = s.entry_items(&other);
                s.menu_left = None;
                s.open_menu("entry", items, cx);
                if let Some(m) = &mut s.menu {
                    m.at = Some(ev.position);
                }
            }))
            .on_click(cx.listener(move |s, _, w, cx| s.open(entry.clone(), w, cx)))
            .into_any_element()
    }

    /// The Mac is kept awake: a click leads to the setting.
    fn awake_mark(&self, k: &Ink, cx: &mut Cx) -> Option<impl IntoElement + use<>> {
        self.awake.then(|| hint(tool("awake", "cup", k), tr("The Mac stays awake while Claude works", "Le Mac reste éveillé tant que Claude travaille"), "").on_click(cx.listener(|s, _, _, cx| s.settings_tab(Tab::Talks, cx))))
    }

    // ---------- top of the panel ----------

    fn bar(&self, k: &Ink, cx: &mut Cx) -> impl IntoElement + use<> {
        let row = div()
            .id("bar")
            .window_control_area(WindowControlArea::Drag)
            .flex()
            .flex_none()
            .items_center()
            .h(px(BAR))
            .px(px(10.))
            .gap(px(8.))
            // Room for the window buttons, which then sit on the panel.
            .when(!self.sidebar_shown(), |d| d.pl(px(78.)).child(hint(tool("show-sidebar", "panel-left", k), tr("Show the sidebar", "Afficher la barre latérale"), "⌘B").on_click(cx.listener(|s, _, _, cx| s.toggle_sidebar(cx)))).children(self.awake_mark(k, cx)));
        if self.settings.is_some() {
            return row;
        }
        let running = self.term_busy(cx);
        let served = self.live.iter().any(|key| key.rsplit_once('#').is_some_and(|(cwd, _)| cwd == self.cwd()));
        let sides: Vec<_> = self
            .sides()
            .into_iter()
            .map(|side| {
                let on = self.side == Some(side);
                tool(SharedString::from(format!("side-{side:?}").to_lowercase()), if on { side.icon_on() } else { side.icon() }, k)
                    .on_hover(cx.listener(move |s, on: &bool, _, cx| {
                        if *on {
                            s.pointed = Some(side);
                        } else if s.pointed == Some(side) {
                            s.pointed = None;
                        }
                        cx.notify();
                    }))
                    .when(on, |d| d.bg(k.fill_strong))
                    // A server of this project is up, or a command runs in a terminal out of sight.
                    .when(side == Side::Browser && served || side == Side::Terminal && running && !on, |d| d.child(div().absolute().top(px(4.)).right(px(4.)).size(px(6.)).rounded_full().bg(k.added)))
                    .on_click(cx.listener(move |s, _, w, cx| s.toggle_side(side, w, cx)))
            })
            .collect();
        let Page::Convo(sid) = &self.page else { return row.child(div().flex_1()).child(div().flex().gap(px(2.)).children(sides)) };
        let s = self.sessions.iter().find(|s| s.sid == *sid);
        let title = s.map(|s| s.title.clone()).unwrap_or_default();
        row.child(div().min_w_0().pl(px(6.)).font_weight(FontWeight::MEDIUM).child(fading(title)))
            .child(tool("more", "ellipsis", k).child(self.spot("more")).on_click(cx.listener(|s, _, _, cx| {
                let here = s.page_key();
                if let Some(e) = s.entries.iter().find(|e| e.sid.as_ref() == Some(&here)).cloned() {
                    s.open_menu("more", s.entry_items(&e), cx);
                }
            })))
            .child(div().flex_1())
            .child(div().flex_none().flex().gap(px(2.)).children(sides))
    }

    // ---------- home ----------

    fn home(&self, k: &Ink, cx: &mut Cx) -> impl IntoElement + use<> {
        let mut recent = self.entries.clone();
        recent.retain(|e| e.group != Group::Recent || !self.prefs.hidden.contains(&project(&e.cwd)));
        recent.sort_by_key(|e| (e.group > Group::Running, std::cmp::Reverse(e.when)));
        recent.truncate(3);
        let hover = k.fill;
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .justify_center()
            .pb(px(72.))
            .child(
                column()
                    .max_w(px(688.))
                    .child(div().pb(px(22.)).text_center().text_size(px(25.)).line_height(relative(1.25)).font_weight(FontWeight::MEDIUM).child(if self.loose(&self.choice.cwd) { tr("What's on your mind?", "On parle de quoi ?") } else { tr("What are we building?", "On construit quoi ?") }))
                    .child(div().relative().child(self.field(k, cx)).children(self.pal_view(cx))),
            )
            .when(!recent.is_empty(), |d| {
                d.child(column().max_w(px(688.)).pt(px(26.)).child(div().px(px(12.)).pb(px(6.)).text_size(px(12.)).text_color(k.faint).child(tr("Pick up where you left off", "Reprendre"))).children(recent.into_iter().enumerate().map(|(i, e)| {
                    let entry = e.clone();
                    div()
                        .id(("resume", i))
                        .test_support()
                        .h(px(38.))
                        .px(px(12.))
                        .flex()
                        .items_center()
                        .gap(px(11.))
                        .rounded(px(10.))
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover))
                        .child(div().flex_none().w(px(16.)).flex().justify_center().child(match e.group {
                            Group::Yours => div().size(px(7.)).rounded_full().bg(k.signal).into_any_element(),
                            Group::Running => spark(self.beat, k.ink).into_any_element(),
                            _ => icon("message-square", 16., k.faint).into_any_element(),
                        }))
                        .child(div().flex_1().min_w_0().text_color(k.soft).child(fading(e.title.clone())))
                        .on_click(cx.listener(move |s, _, w, cx| s.open(entry.clone(), w, cx)))
                })))
            })
    }

    // ---------- conversation ----------

    /// The one with this key: the `sid` of a conversation, or `sid/id` for one of its agents.
    pub fn talk(&self, key: &str) -> Option<&Convo> {
        match key.split_once('/') {
            None => self.convos.get(key),
            Some((sid, id)) => self.convos.get(sid)?.agents.iter().find(|a| a.id == id).map(|a| &a.talk),
        }
    }

    fn talk_mut(&mut self, key: &str) -> Option<&mut Convo> {
        match key.split_once('/') {
            None => self.convos.get_mut(key),
            Some((sid, id)) => self.convos.get_mut(sid)?.agents.iter_mut().find(|a| a.id == id).map(|a| &mut a.talk),
        }
    }

    /// The rows of a conversation, and the way back to the last one.
    pub fn sheet(&self, key: SharedString, k: &Ink, cx: &mut Cx) -> Div {
        let sheet = div().relative().flex_1().min_h_0();
        let Some(c) = self.talk(&key) else { return sheet };
        // One of an agent goes down to the corners of its pane.
        let (k, at, aside) = (*k, key.clone(), key.contains('/'));
        // The list lays its items out itself: the column needs a parent to be centered in.
        let rows = list(c.list.clone(), cx.processor(move |this: &mut Shell, ix: usize, _, cx| div().w_full().child(this.row(&at, ix, &k, cx)).into_any_element())).size_full();
        let fade = |angle: f32| div().absolute().left_0().right_0().h(px(20.)).bg(linear_gradient(angle, linear_color_stop(k.panel, 0.), linear_color_stop(k.panel.opacity(0.), 1.)));
        sheet.child(rows).when(self.prefs.sheet == 0., |d| d.child(fade(180.).top_0()).child(fade(0.).bottom_0().when(aside, |d| d.rounded_b(px(12.))))).when(behind(c), |d| {
            let (end, end_in) = if aside { ("agent-to-end", "agent-to-end-in") } else { ("to-end", "to-end-in") };
            d.child(
                div().absolute().bottom(px(12.)).left_0().right_0().flex().justify_center().child(enter(div().child(
                    div().id(end).test_support().size(px(32.)).flex().items_center().justify_center().rounded_full().bg(k.card).border_1().border_color(k.line).shadow(lift(&k)).cursor_pointer().child(icon("arrow-down", 15., k.ink)).on_click(cx.listener(move |s, _, _, cx| {
                        if let Some(c) = s.talk(&key) {
                            c.list.set_follow_mode(FollowMode::Tail);
                            c.list.scroll_to_end();
                        }
                        cx.notify();
                    }))), end_in, 8.)),
            )
        })
    }

    fn conversation(&self, sid: &str, k: &Ink, cx: &mut Cx) -> impl IntoElement + use<> {
        let Some(c) = self.convos.get(sid) else { return div().flex_1().into_any_element() };
        let k = *k;
        let sheet = self.sheet(sid.to_string().into(), &k, cx);
        let find = self.find_view(&k, cx);
        let btw = self.btw_view(sid, &k, cx);
        let rail = self.rail(c, &k, cx);
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(sheet.children(rail).children(find).children(btw))
            .child(column().flex_none().pb(px(16.)).child(
                div()
                    .relative()
                    .child(match c.perms.first() { None => self.field(&k, cx), Some(p) => enter(div().child(self.request(sid, &k, cx)), SharedString::from(format!("ask-{}", p.id)), 14.) })
                    .children(self.pal_view(cx)),
            ))
            .into_any_element()
    }

    fn row(&mut self, sid: &SharedString, ix: usize, k: &Ink, cx: &mut Cx) -> AnyElement {
        let since = self.talk(sid).and_then(|c| c.fresh).filter(|f| f.0 == ix).map(|f| f.1);
        let found = self.find.as_ref().and_then(|f| f.row()) == Some(ix) && self.page_key() == **sid;
        let row = self.row_body(sid, ix, k, cx);
        enter_if(div().w_full().when(found, |d| d.bg(k.signal.opacity(0.07))).child(row), since, SharedString::from(format!("{sid}-{ix}-in")), 8.)
    }

    fn row_body(&mut self, sid: &SharedString, ix: usize, k: &Ink, cx: &mut Cx) -> AnyElement {
        let size = px(self.prefs.text);
        let aside = sid.contains('/');
        // The character stands under the main one only.
        let (beat, room, wide) = if aside { (self.beat, 44., self.side_width) } else { (self.beat, self.pal_room(), self.sheet_width) };
        let Some(c) = self.talk(sid) else { return div().into_any_element() };
        let id = |what: &str| SharedString::from(format!("{sid}-{ix}-{what}"));
        let Some(row) = c.rows.get(ix) else { return tail(c, sid, size, beat, room, k, cx).into_any_element() };
        match row {
            Row::User(text) => column()
                .pt(px(if ix == 0 { 24. } else { 30. }))
                .pb(px(14.))
                .flex()
                .justify_end()
                .child(div().max_w(relative(0.82)).px(px(14.)).py(px(9.)).rounded(px(16.)).bg(k.fill_strong).text_size(size).line_height(relative(1.5)).child(TextView::markdown(id("user"), if aside { text.clone() } else { escape(text).into() }).selectable(true)))
                .into_any_element(),
            Row::Text(text) => column()
                .py(px(7.))
                .child(div().text_size(size).line_height(relative(1.62)).text_color(k.soft).child(linked(TextView::markdown(id("text"), text.clone()), cx.weak_entity()).selectable(true)))
                .into_any_element(),
            Row::Turn { rows, open, took } => self.turn(sid, ix, rows, *open, *took, k, cx),
            Row::Work { .. } => div().into_any_element(),
            Row::Page(page) => {
                let (url, hover) = (page.url.clone(), k.fill_strong);
                column()
                    .py(px(8.))
                    .child(
                        div()
                            .id(id("page"))
                            .test_support()
                            .h(px(54.))
                            .px(px(14.))
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .rounded(px(14.))
                            .bg(k.fill)
                            .cursor_pointer()
                            .hover(move |s| s.bg(hover))
                            .active(|s| s.opacity(0.7))
                            .child(icon("gallery", 20., k.dim))
                            .child(div().flex_1().min_w_0().child(div().font_weight(FontWeight::MEDIUM).child(fading(crate::pages::title(page)))).child(div().text_size(px(12.)).text_color(k.faint).child(tr("Published page", "Page publiée"))))
                            .child(icon("chevron-right", 14., k.faint))
                            .on_click(cx.listener(move |s, _, w, cx| s.show_page(&url, w, cx))),
                    )
                    .into_any_element()
            }
            Row::Files { files, size: asked, caption } => {
                let pictures: Vec<_> = files.iter().filter(|f| f.image && f.exists).collect();
                let paths: Vec<_> = pictures.iter().map(|f| (*f).clone()).collect();
                // Known size: the page doesn't jump when the pictures arrive.
                let sizes: Vec<_> = pictures.iter().map(|f| (f.width.unwrap_or(1200) as f32, f.height.unwrap_or(800) as f32)).collect();
                let rows = crate::preview::arrange(&sizes, asked, (wide.min(COLUMN) - 62.).max(200.));
                let mut n = 0;
                column()
                    .py(px(10.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .children(rows.into_iter().map(|row| {
                        div().flex().items_start().gap(px(8.)).children(row.into_iter().map(|(w, h)| {
                            let (at, paths) = (n, paths.clone());
                            n += 1;
                            let edge = k.dim;
                            div()
                                .id(id(&format!("picture{at}")))
                                .test_support()
                                .flex_none()
                                .cursor_pointer()
                                .active(|s| s.opacity(0.7))
                                .child(picture(&paths[at].path, Some((w, h))).w(px(w)).h(px(h)).rounded(px(10.)).border_1().border_color(k.line).hover(move |s| s.border_color(edge)))
                                .on_click(cx.listener(move |s, _, _, cx| s.preview(paths.clone(), at, cx)))
                        }))
                    }))
                    .children(files.iter().enumerate().filter(|(_, f)| !(f.image && f.exists)).map(|(n, f)| {
                        let (open, safe) = (f.path.clone(), f.exists);
                        let hover = k.fill_strong;
                        div()
                            .id(id(&format!("file{n}")))
                            .test_support()
                            .when(safe, |d| d.cursor_pointer().active(|s| s.opacity(0.7)).on_click(cx.listener(move |s, _, w, cx| s.show_file(&open, w, cx))))
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .h(px(44.))
                            .px(px(12.))
                            .rounded(px(12.))
                            .bg(k.fill)
                            .when(safe, |d| d.hover(move |s| s.bg(hover)))
                            .child(icon("file", 16., k.dim))
                            .child(div().flex_1().min_w_0().truncate().child(f.name.clone()))
                            .child(if f.exists { icon("chevron-right", 14., k.faint).into_any_element() } else { div().text_color(k.faint).child(tr("not found", "introuvable")).into_any_element() })
                    }))
                    .when(!caption.is_empty(), |d| d.child(div().text_size(px(12.)).text_color(k.faint).child(caption.clone())))
                    .into_any_element()
            }
            Row::Next { recap, ask, buttons } => {
                let live = c.is_last_turn(ix) && c.started.is_none() && !aside;
                column()
                    .py(px(12.))
                    .child(
                        div()
                            .rounded(px(14.))
                            .bg(k.fill)
                            .p(px(16.))
                            .child(div().text_color(k.dim).child(recap.clone()))
                            .child(div().pt(px(5.)).text_size(size + px(1.)).font_weight(FontWeight::MEDIUM).text_color(if live { k.ink } else { k.dim }).child(ask.clone()))
                            // It is settled once answered: the buttons go.
                            .when(live, |d| {
                                d.child(div().flex().flex_wrap().gap(px(8.)).pt(px(14.)).children(buttons.iter().enumerate().map(|(n, (label, message))| {
                                    let (sid, message) = (sid.to_string(), message.to_string());
                                    button(id(&format!("next{n}")), if n == 0 { Weight::Main } else { Weight::Plain }, k).child(label.clone()).on_click(cx.listener(move |s, _, _, cx| s.send(sid.clone(), message.clone(), cx)))
                                })))
                            }),
                    )
                    .into_any_element()
            }
            Row::Error(text) => column()
                .py(px(8.))
                .child(div().flex().gap(px(10.)).p(px(12.)).rounded(px(12.)).bg(k.removed.opacity(0.1)).child(icon("circle-alert", 15., k.removed).mt(px(2.))).child(div().min_w_0().child(div().font_weight(FontWeight::MEDIUM).child(tr("Claude stopped", "Claude s'est arrêté"))).child(div().text_color(k.dim).child(text.clone()))))
                .into_any_element(),
        }
    }

    /// What led to the answer. While it runs, the last notes and steps go by; once done, one line
    /// is left, that opens on the rest.
    fn turn(&self, sid: &SharedString, ix: usize, rows: &[Row], open: bool, took: Option<u64>, k: &Ink, cx: &mut Cx) -> AnyElement {
        const SHOWN: usize = 5;
        let id = |what: &str| SharedString::from(format!("{sid}-{ix}-{what}"));
        let running = took.is_none();
        let mut all: Vec<AnyElement> = vec![];
        let mut done = 0;
        let aside = |color: Hsla| div().relative().py(px(6.)).when(open, |d| d.pl(px(28.)).child(div().absolute().left(px(4.)).top(px(11.)).size(px(10.)).flex().items_center().justify_center().bg(k.card).child(div().size(px(5.)).rounded_full().bg(color))));
        for (r, row) in rows.iter().enumerate() {
            match row {
                Row::Text(text) => all.push(aside(k.soft).text_color(k.dim).line_height(relative(1.55)).child(linked(TextView::markdown(id(&format!("note{r}")), text.clone()), cx.weak_entity()).selectable(true)).into_any_element()),
                Row::Work { steps, thought } => {
                    if open && !thought.is_empty() {
                        all.push(aside(k.faint).text_color(k.faint).italic().child(SharedString::from(thought.clone())).into_any_element());
                    }
                    done += steps.len();
                    all.extend(steps.iter().enumerate().map(|(n, s)| self.step(sid, ix, (r, n), s, open, k, cx).into_any_element()));
                }
                _ => {}
            }
        }
        let more = if running && !open { all.len().saturating_sub(SHOWN) } else { 0 };
        // The same pill, open or not: what was done, for how long.
        let pill = |text: SharedString| {
            let hover = k.fill_strong;
            let mut seen: Vec<&'static str> = vec![];
            for s in rows.iter().filter_map(|r| if let Row::Work { steps, .. } = r { Some(steps) } else { None }).flatten() {
                let name = step_icon(&s.name);
                if !seen.contains(&name) && seen.len() < 3 {
                    seen.push(name);
                }
            }
            div().flex().child(
                div()
                    .id(id("work"))
                    .test_support()
                    .h(px(34.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(9.))
                    .rounded_full()
                    .bg(if open { k.fill_strong } else { k.fill })
                    .cursor_pointer()
                    .hover(move |s| s.bg(hover))
                    .active(|s| s.opacity(0.7))
                    .when(!seen.is_empty(), |d| d.child(div().flex().children(seen.iter().enumerate().map(|(i, name)| div().when(i > 0, |d| d.ml(px(6.))).child(icon(name, 14., k.dim))))))
                    .child(div().flex_none().text_color(k.soft).child(text))
                    .child(div().flex_none().text_size(px(12.)).text_color(k.faint).child(tally(rows)))
                    .child(chevron(id("turn"), open, 12., k.faint))
                    .on_click(self.toggle(sid, ix, None, cx)),
            )
        };
        if open || !running {
            let said = match took.unwrap_or(0) {
                _ if running => tr("At work", "Au travail").to_string(),
                0 => tr("Worked", "A travaillé").to_string(),
                ms => format!("{} {}", tr("Worked for", "A travaillé"), lasted(ms)),
            };
            let since = self.unfolding.as_ref().filter(|u| u.0 == id("work").as_ref()).map(|u| u.1);
            let last = all.len().saturating_sub(1);
            return column()
                .pt(px(4.))
                .pb(px(8.))
                .child(pill(said.into()))
                .when(open && !all.is_empty(), |d| {
                    // A thread runs from the first step to the last.
                    let threaded = all.into_iter().enumerate().map(|(i, el)| {
                        div().relative().child(div().absolute().left(px(8.5)).w(px(1.)).bg(k.line).map(|d| if i == 0 { d.top(px(14.)) } else { d.top_0() }).map(|d| if i == last { d.h(px(if i == 0 { 0. } else { 14. })) } else { d.bottom_0() })).child(el)
                    });
                    let card = div().relative().mt(px(8.)).rounded(px(16.)).bg(k.card).overflow_hidden().child(self.boxed(id("steps")).test_support().max_h(px(420.)).px(px(15.)).py(px(11.)).children(threaded))
                        .child(div().absolute().left_0().right_0().bottom_0().h(px(22.)).rounded_b(px(15.)).bg(linear_gradient(0., linear_color_stop(k.card, 0.), linear_color_stop(k.card.opacity(0.), 1.))));
                    d.child(enter_if(card, since, id("unfold"), -8.))
                })
                .into_any_element();
        }
        let n = all.len() - more;
        column()
            .py(px(4.))
            .when(done > SHOWN, |d| d.child(div().pb(px(4.)).child(pill(tr("At work", "Au travail").into()))))
            .children(all.into_iter().skip(more).enumerate().map(|(i, el)| {
                // The older ones fade away.
                let left = if more > 0 { 0.35 + 0.65 * ((i + 1) as f32 / n as f32) } else { 1. };
                let since = self.talk(sid).and_then(|c| c.moved).filter(|_| i + 1 == n);
                div().opacity(left).child(enter_if(div().child(el), since, id(&format!("in{}", more + i)), 8.))
            }))
            .into_any_element()
    }

    /// A box that scrolls by itself: as long as it has more to show, the conversation behind stays put.
    fn boxed(&self, id: SharedString) -> Stateful<Div> {
        let scroll = self.boxes.borrow_mut().entry(id.clone()).or_default().clone();
        let more = scroll.max_offset().y.abs() > px(0.5);
        div().id(id).overflow_y_scroll().track_scroll(&scroll).when(more, |d| d.occlude())
    }

    fn step(&self, sid: &SharedString, ix: usize, at: (usize, usize), s: &Step, threaded: bool, k: &Ink, cx: &Cx) -> impl IntoElement + use<> {
        let (verb, what) = wording(s);
        let (hover, ink) = (k.fill, k.ink);
        let key = |what: &str| SharedString::from(format!("{sid}-{ix}-{what}{}-{}", at.0, at.1));
        let sheet = |what: &str| self.boxed(key(what)).max_h(px(300.)).p(px(10.)).rounded(px(8.)).bg(k.fill).font_family(MONO).text_size(px(11.5)).line_height(px(18.));
        let (plus, minus) = edit_size(s);
        let count = |sign: &str, n: usize, color: Hsla| div().flex_none().text_size(px(11.5)).text_color(color).child(format!("{sign}{n}"));
        let agent = self.convos.get(sid.as_ref()).is_some_and(|c| c.agents.iter().any(|a| a.id == s.id));
        let link = if agent { Some(s.id.clone()) } else { s.file() };
        let since = self.unfolding.as_ref().filter(|u| u.0 == key("step").as_ref()).map(|u| u.1);
        div()
            .child(
                div()
                    .id(key("step"))
                    .test_support()
                    .group("step")
                    .flex()
                    .items_center()
                    .gap(px(if threaded { 10. } else { 8. }))
                    .h(px(28.))
                    .when(!threaded, |d| d.px(px(7.)).ml(px(-7.)))
                    .rounded(px(7.))
                    .cursor_pointer()
                    .when(!threaded, |d| d.hover(move |s| s.bg(hover)))
                    .child(div().flex_none().when(threaded, |d| d.size(px(18.)).flex().items_center().justify_center().bg(k.card)).child(icon(step_icon(&s.name), 14., k.dim)))
                    .child(div().flex_none().text_color(k.dim).child(verb))
                    .child(match link {
                        // The file itself, or the agent, is one click away.
                        Some(link) => div()
                            .id(key("open"))
                            .test_support()
                            .min_w_0()
                            .text_color(k.soft)
                            .border_b_1()
                            .border_color(transparent_black())
                            .hover(move |s| s.text_color(ink).border_color(ink.opacity(0.4)))
                            .child(fading(what))
                            .on_click(cx.listener(move |s, _, w, cx| {
                                cx.stop_propagation();
                                if agent { s.open_agent(Some(link.clone()), w, cx) } else { s.show_file(&link, w, cx) }
                            }))
                            .into_any_element(),
                        // Nothing to add: no room is left for it either.
                        None if what.is_empty() => div().absolute().into_any_element(),
                        None => div().min_w_0().text_color(k.soft).when(s.name == "Bash", |d| d.font_family(MONO).text_size(px(11.5))).child(fading(what.replace('\n', " "))).into_any_element(),
                    })
                    .when(plus > 0, |d| d.child(count("+", plus, k.added)))
                    .when(minus > 0, |d| d.child(count("−", minus, k.removed)))
                    .when(s.sub > 0, |d| d.child(div().flex_none().text_color(k.faint).child(format!("{} {}", s.sub, if s.sub > 1 { tr("steps", "étapes") } else { tr("step", "étape") }))))
                    .child(match &s.result {
                        None => spark(self.beat, k.dim).into_any_element(),
                        Some((_, true)) => icon("x", 13., k.removed).into_any_element(),
                        // Done goes without saying.
                        Some(_) => div().invisible().group_hover("step", |s| s.visible()).child(chevron(key("step-turn"), s.open, 12., k.faint)).into_any_element(),
                    })
                    .on_click(self.toggle(sid, ix, Some(at), cx)),
            )
            .when(s.open, |d| {
                let input = asked(s);
                let out = s.result.as_ref().map(|r| r.0.clone()).unwrap_or_default();
                d.child(enter_if(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .pl(px(if threaded { 28. } else { 22. }))
                        .py(px(4.))
                        .child(sheet("sent").text_color(k.soft).child(SharedString::from(clip(&input))))
                        .when(!out.trim().is_empty(), |d| d.child(sheet("got").text_color(k.dim).child(SharedString::from(clip(&out))))),
                    since,
                    key("unfold"),
                    -6.,
                ))
            })
    }

    /// Opens or folds a turn, or one step of it.
    fn toggle(&self, sid: &SharedString, ix: usize, step: Option<(usize, usize)>, cx: &Cx) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let sid = sid.to_string();
        cx.listener(move |s, _, _, cx| {
            let Some(c) = s.talk_mut(&sid) else { return };
            if let Some(Row::Turn { rows, open, .. }) = c.rows.get_mut(ix) {
                match step {
                    None => *open = !*open,
                    Some((r, n)) => {
                        if let Some(Row::Work { steps, .. }) = rows.get_mut(r) {
                            steps[n].open = !steps[n].open;
                        }
                    }
                }
            }
            // What was clicked stays under the pointer: the list lets go of its end, until scrolled back to it.
            c.list.pause_following_tail();
            c.changed(ix);
            let what = step.map_or("work".into(), |(r, n)| format!("step{r}-{n}"));
            s.unfolding = Some((format!("{sid}-{ix}-{what}"), std::time::Instant::now()));
            cx.notify();
        })
    }

    // ---------- the field ----------

    fn field(&self, k: &Ink, cx: &mut Cx) -> AnyElement {
        let (cwd, (model, effort, mode)) = (self.cwd(), self.in_use(false));
        let loose = self.loose(&cwd);
        let home = self.page == Page::Index;
        let running = matches!(&self.page, Page::Convo(sid) if self.convos.get(sid).is_some_and(|c| c.started.is_some()));
        let files = self.files.get(&self.page_key()).cloned().unwrap_or_default();
        let empty = files.is_empty() && self.input.read(cx).value().trim().is_empty();
        let stop = running && empty;
        let effort = effort.unwrap_or_default();
        let hover = k.ink;
        let used = self.usage_part();
        div()
            .relative()
            .when_some(self.assist_view(k, cx), |d, a| d.child(a))
            .child(
                // Where it will work: a tab behind the card.
                div()
                    .mx(px(14.))
                    .h(px(42.))
                    .mb(px(-12.))
                    .pb(px(12.))
                    .px(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(14.))
                    .rounded_t(px(12.))
                    .bg(k.fill)
                    .text_size(px(12.))
                    .text_color(k.dim)
                    .child(
                        div().id("folder").test_support().relative().child(self.spot("folder")).flex().items_center().gap(px(6.)).child(icon(if loose { "message-square" } else { "folder" }, 13., k.faint)).child(if loose { tr("No project", "Sans projet").to_string() } else { project(&cwd) }).when(home, |d| d.cursor_pointer().hover(move |s| s.text_color(hover)).child(icon("chevron-down", 12., k.faint)).on_click(cx.listener(|s, _, _, cx| s.open_menu("folder", s.folder_items(), cx)))),
                    )
                    .when_some(self.branch(&cwd, cx), |d, b| d.child(div().min_w_0().flex().items_center().gap(px(6.)).child(icon("git-branch", 13., k.faint)).child(div().min_w_0().child(fading(b)))))
                    .when(home && self.choice.worktree, |d| d.child(div().flex_none().text_color(k.faint).child(tr("separate copy", "copie à part")))),
            )
            .child(
                div()
                    .relative()
                    .rounded(px(16.))
                    .bg(k.card)
                    .border_1()
                    .border_color(k.line)
                    .shadow(lift(k))
                    .pt(px(10.))
                    .pb(px(8.))
                    .when(!files.is_empty(), |d| d.child(self.attached(&files, k, cx)))
                    .child(div().id("field").test_support().px(px(5.)).min_h(px(if home { 62. } else { 36. })).child(Textarea::new(&self.input).appearance(false).bordered(false).text_size(px(14.)).line_height(px(21.))))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(2.))
                            .px(px(8.))
                            .child(tool("plus", "plus", k).child(self.spot("plus")).on_click(cx.listener(|s, _, _, cx| s.open_menu("plus", s.plus_items(cx), cx))))
                            .child(chip("model", k).child(self.spot("model")).child(model.map(|m| self.model_label(&m)).unwrap_or_else(|| tr("Default model", "Modèle par défaut").into())).on_click(cx.listener(|s, _, _, cx| s.open_menu("model", s.model_items(false), cx))))
                            .child(chip("effort", k).child(self.spot("effort")).child(effort_name(&effort)).on_click(cx.listener(|s, _, _, cx| s.open_menu("effort", s.effort_items(false), cx))))
                            .child(chip("mode", k).child(self.spot("mode")).child(icon(mode_icon(&mode), 14., k.dim)).when(self.sheet_width >= 460., |d| d.child(mode_name(&mode))).on_click(cx.listener(|s, _, _, cx| s.open_menu("mode", s.mode_items(false), cx))))
                            .child(div().flex_1())
                            // What is used of the session; the rest is behind it.
                            .when_some(used, |d, part| {
                                d.child(
                                    hint(chip("usage", k), tr("Usage and limits", "Utilisation et limites"), "")
                                        .child(self.spot("usage"))
                                        .child(crate::usage::ring(part, 16., k))
                                        .on_click(cx.listener(|s, _, _, cx| s.open_menu("usage", vec![], cx))),
                                )
                            })
                            .child(
                                div()
                                    .id(if stop { "stop" } else { "send" })
                                    .test_support()
                                    .flex_none()
                                    .size(px(30.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .map(|d| if empty && !stop { d.bg(k.fill_strong) } else { d.bg(k.ink).cursor_pointer().hover(|s| s.opacity(0.88)).active(|s| s.opacity(0.65)) })
                                    .child(if stop { enter(div().size(px(10.)).rounded(px(2.5)).bg(k.card), "stop-in", 0.) } else { enter(div().child(icon("arrow-up", 16., if empty { k.faint } else { k.card })), if empty { "send-off" } else { "send-on" }, if empty { 0. } else { 5. }) })
                                    .on_click(cx.listener(move |s, _, w, cx| if stop { s.stop(cx) } else { s.submit(w, cx) })),
                            ),
                    ),
            )
            .into_any_element()
    }

    fn attached(&self, files: &[String], k: &Ink, cx: &mut Cx) -> impl IntoElement + use<> {
        div().flex().flex_wrap().gap(px(6.)).px(px(12.)).pb(px(6.)).children(files.iter().enumerate().map(|(i, f)| {
            let name = f.trim_end_matches('/').rsplit('/').next().unwrap_or(f).to_string();
            let end = name.rsplit('.').next().unwrap_or("").to_lowercase();
            let pictured = ["png", "jpg", "jpeg", "gif", "webp", "heic", "tiff", "bmp"].contains(&end.as_str());
            div()
                .h(px(34.))
                .pl(px(5.))
                .pr(px(4.))
                .flex()
                .items_center()
                .gap(px(7.))
                .rounded(px(9.))
                .bg(k.fill)
                .text_size(px(12.))
                .child(if pictured {
                    let path = f.clone();
                    div().id(("attached", i)).cursor_pointer().child(picture(f, Some((24., 24.))).size(px(24.)).rounded(px(5.)).object_fit(ObjectFit::Cover)).on_click(cx.listener(move |s, _, _, cx| s.preview_file(path.clone(), cx))).into_any_element()
                } else { div().px(px(4.)).child(icon(if f.ends_with('/') { "folder" } else { "file" }, 15., k.dim)).into_any_element() })
                .child(div().max_w(px(180.)).child(fading(name)))
                .child(tool(SharedString::from(format!("detach-{i}")), "x", k).size(px(22.)).on_click(cx.listener(move |s, _, _, cx| {
                    let key = s.page_key();
                    if let Some(files) = s.files.get_mut(&key) {
                        if i < files.len() {
                            files.remove(i);
                        }
                    }
                    cx.notify();
                })))
        }))
    }

    /// Files after "@", commands after "/": above the field, like what is typed about to land.
    fn assist_view(&self, k: &Ink, cx: &mut Cx) -> Option<AnyElement> {
        let a = self.assist.as_ref()?;
        let list = div().id("assist").test_support().occlude().absolute().bottom(relative(1.)).left_0().right_0().mb(px(-28.)).max_h(px(270.)).overflow_y_scroll().track_scroll(&a.scroll).p(px(5.)).rounded(px(14.)).bg(k.card).border_1().border_color(k.line).shadow(lift(k)).children(a.items.iter().enumerate().map(|(i, (value, label, about))| {
            let hover = k.fill;
            let name = if a.sign == '/' { "sparkles" } else if value.ends_with('/') { "folder" } else { "file-text" };
            div()
                .id(("assist-item", i))
                .test_support()
                .h(px(32.))
                .px(px(9.))
                .flex()
                .items_center()
                .gap(px(10.))
                .rounded(px(9.))
                .cursor_pointer()
                .map(|d| if i == a.cursor { d.bg(k.fill_strong) } else { d.hover(move |s| s.bg(hover)) })
                .child(icon(name, 15., k.dim))
                .child(div().flex_none().child(label.clone()))
                .child(div().flex_1().min_w_0().text_size(px(12.)).text_color(k.faint).child(fading(about.lines().next().unwrap_or("").to_string())))
                .on_click(cx.listener(move |s, _, w, cx| s.accept(i, w, cx)))
        }));
        Some(deferred(list).with_priority(1).into_any_element())
    }

    // ---------- what Claude asks ----------

    fn request(&self, sid: &str, k: &Ink, cx: &mut Cx) -> impl IntoElement + use<> {
        let c = &self.convos[sid];
        let p = &c.perms[0];
        let qs = questions(&p.tool, &p.input);
        let plan = (p.tool == "ExitPlanMode").then(|| serde_json::from_str::<serde_json::Value>(&p.input).ok()?["plan"].as_str().map(str::to_string)).flatten();
        let head = match p.tool.as_str() {
            "AskUserQuestion" => tr("Claude has a question", "Claude te pose une question").to_string(),
            "ExitPlanMode" => tr("Claude submits a plan", "Claude propose un plan").to_string(),
            "Bash" => tr("Run this command?", "Lancer cette commande ?").to_string(),
            "Edit" | "Write" | "MultiEdit" => tr("Change this file?", "Modifier ce fichier ?").to_string(),
            other if other.starts_with("mcp__harness__") || other.contains("simulator") => self.pane_question(&p.tool, &p.input),
            other => format!("{} {} ?", tr("Use", "Utiliser"), other.trim_start_matches("mcp__").replace("__", " ")),
        };
        let (path, body) = self.pane_subject(sid, &p.tool, &p.input).unwrap_or_else(|| subject(&p.tool, &p.input));
        let ready = p.picked.iter().all(|a| !a.is_empty());
        let k = *k;
        let well = || div().id("request-body").mt(px(12.)).rounded(px(10.)).bg(k.well).overflow_y_scroll();
        div()
            .id("request")
            .test_support()
            .rounded(px(16.))
            .bg(k.card)
            .border_1()
            .border_color(k.line)
            .shadow(lift(&k))
            .p(px(14.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .child(div().flex_none().size(px(26.)).flex().items_center().justify_center().rounded(px(8.)).bg(k.signal.opacity(0.15)).child(icon(step_icon(&p.tool), 14., k.signal)))
                    .child(div().flex_none().font_weight(FontWeight::MEDIUM).child(head))
                    .when_some(path, |d, path| d.child(div().min_w_0().truncate().font_family(MONO).text_size(px(11.5)).text_color(k.dim).child(path)))
                    .child(div().flex_1())
                    .when(c.perms.len() > 1, |d| d.child(cap(format!("1 / {}", c.perms.len()), &k))),
            )
            .when(qs.is_empty() && plan.is_none(), |d| {
                d.when_some(p.description.clone(), |d, t| d.child(div().pt(px(8.)).text_color(k.dim).child(t))).when(!body.is_empty(), |d| d.child(well().max_h(px(230.)).py(px(8.)).font_family(MONO).text_size(px(12.)).line_height(px(19.)).children(body.lines().take(400).map(|l| {
                    let row = div().px(px(12.));
                    match l.chars().next() {
                        Some('+') if p.tool != "Bash" => row.bg(k.added.opacity(0.09)).text_color(k.added),
                        Some('−') => row.bg(k.removed.opacity(0.09)).text_color(k.removed),
                        _ => row.text_color(k.soft),
                    }
                    .child(l.to_string())
                }))))
            })
            .when_some(plan, |d, plan| d.child(well().px(px(16.)).py(px(12.)).max_h(px(380.)).text_color(k.soft).child(TextView::markdown("plan", plan).selectable(true))))
            .children(qs.iter().enumerate().map(|(q, question)| {
                div().pt(px(12.)).child(div().text_size(px(15.)).font_weight(FontWeight::MEDIUM).child(question.text.clone())).child(div().pt(px(8.)).flex().flex_col().gap(px(4.)).children(question.options.iter().enumerate().map(|(o, (label, detail))| {
                    let on = p.picked[q].contains(label);
                    let (pick, multi, hover) = (label.clone(), question.multi, k.fill);
                    div()
                        .id(SharedString::from(format!("option-{q}-{o}")))
                        .test_support()
                        .flex()
                        .gap(px(10.))
                        .px(px(11.))
                        .py(px(8.))
                        .rounded(px(10.))
                        .border_1()
                        .border_color(if on { k.dim } else { k.line })
                        .cursor_pointer()
                        .map(|d| if on { d.bg(k.fill_strong) } else { d.hover(move |s| s.bg(hover)) })
                        .child(icon(if on { "circle-check" } else { "circle" }, 15., if on { k.ink } else { k.faint }).mt(px(2.)))
                        .child(div().min_w_0().child(div().font_weight(FontWeight::MEDIUM).child(label.clone())).when(!detail.is_empty(), |d| d.child(div().text_color(k.dim).child(detail.clone()))))
                        .on_click(cx.listener(move |s, _, _, cx| s.pick(q, pick.clone(), multi, cx)))
                })))
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(px(6.))
                    .pt(px(12.))
                    .child(button("deny", Weight::Ghost, &k).child(if qs.is_empty() { tr("Deny", "Refuser") } else { tr("Skip", "Passer") }).child(cap("⌘⌫", &k)).on_click(cx.listener(|s, _, _, cx| s.answer("deny", cx))))
                    .when(p.can_always && qs.is_empty(), |d| d.child(button("always", Weight::Plain, &k).child(tr("Always allow", "Toujours autoriser")).on_click(cx.listener(|s, _, _, cx| s.answer("always", cx)))))
                    .child(
                        button("allow", if ready { Weight::Main } else { Weight::Plain }, &k)
                            .when(!ready, |d| d.opacity(0.5))
                            .child(if qs.is_empty() { tr("Allow", "Autoriser") } else { tr("Answer", "Répondre") })
                            .child(div().text_size(px(11.)).opacity(0.6).child("⌘↵"))
                            .on_click(cx.listener(|s, _, _, cx| s.answer("allow", cx))),
                    ),
            )
    }

    /// Claude wants one of the panes: asked in words.
    fn pane_question(&self, tool: &str, input: &str) -> String {
        let v: serde_json::Value = serde_json::from_str(input).unwrap_or_default();
        let site = v["url"].as_str().map(str::to_string).or_else(|| self.panes.get(&self.cwd())?.work().page.clone()).and_then(|u| crate::engine::app_tool::host(&u));
        match (tool, site) {
            ("mcp__harness__dev_server", _) => format!("{} {} ?", tr("Start the server", "Démarrer le serveur"), v["name"].as_str().unwrap_or("")).replace("  ", " "),
            ("mcp__harness__browser", Some(site)) => format!("{} {site} ?", tr("Let Claude use", "Laisser Claude utiliser")),
            _ if tool.contains("simulator") => tr("Let Claude use the simulator?", "Laisser Claude utiliser le simulateur ?").into(),
            _ => tr("Let Claude use the browser?", "Laisser Claude utiliser le navigateur ?").into(),
        }
    }

    /// The command behind a server, or what is done in the page.
    fn pane_subject(&self, sid: &str, tool: &str, input: &str) -> Option<(Option<String>, String)> {
        if !(tool.starts_with("mcp__harness__") || tool.contains("simulator")) {
            return None;
        }
        let v: serde_json::Value = serde_json::from_str(input).unwrap_or_default();
        if tool == "mcp__harness__dev_server" {
            let name = v["name"].as_str();
            let cwd = &self.convos.get(sid)?.cwd;
            let all = self.servers.as_ref().map(|s| s.list(cwd)).unwrap_or_default();
            let server = all.iter().find(|s| Some(s.name.as_str()) == name).or(all.first().filter(|_| name.is_none()));
            return Some((None, server.map(|s| s.command.clone()).unwrap_or_default()));
        }
        let (verb, what) = wording(&Step { id: String::new(), name: tool.into(), summary: String::new(), input: input.into(), result: None, sub: 0, open: false });
        Some((None, format!("{verb} {what}").trim().to_string()))
    }

    // ---------- changes ----------

    pub fn changes_pane(&self, k: &Ink, cx: &mut Cx) -> impl IntoElement + use<> {
        let ch = &self.changes;
        let files = ch.status.as_ref().map(|s| s.files.clone()).unwrap_or_default();
        let empty = ch.status.is_some() && files.is_empty();
        let lines = ch.lines.clone();
        let numbers = std::rc::Rc::new(line_numbers(&lines));
        let k = *k;
        let sum = |f: fn(&crate::engine::git::GitFile) -> Option<u32>| files.iter().filter_map(f).sum::<u32>();
        let count = move |sign: &str, n: u32, color: Hsla| div().flex_none().text_size(px(12.)).text_color(color).child(format!("{sign}{n}"));
        let (plus, minus) = (sum(|f| f.added.map(|n| n as u32)), sum(|f| f.removed.map(|n| n as u32)));
        div()
            .id("changes-pane")
            .test_support()
            .flex()
            .flex_col()
            .size_full()
            .child(
                head()
                    .gap(px(8.))
                    .child(div().font_weight(FontWeight::MEDIUM).child(if empty { tr("No changes", "Aucun changement").to_string() } else { format!("{} {}", files.len(), if files.len() > 1 { tr("files changed", "fichiers modifiés") } else { tr("file changed", "fichier modifié") }) }))
                    .when(plus > 0, |d| d.child(count("+", plus, k.added)))
                    .when(minus > 0, |d| d.child(count("−", minus, k.removed)))
                    .child(div().flex_1())
                    .child(tool("close-changes", "x", &k).on_click(cx.listener(|s, _, _, cx| s.close_side(cx)))),
            )
            .when(empty, |d| d.child(div().flex_1().flex().flex_col().items_center().justify_center().gap(px(10.)).pb(px(60.)).text_color(k.faint).child(icon("file-check", 22., k.faint)).child(tr("The folder matches the last commit.", "Le dossier est identique au dernier commit."))))
            .child(div().id("changed-files").flex_none().max_h(px(210.)).overflow_y_scroll().px(px(8.)).pb(px(8.)).children(files.into_iter().enumerate().map(|(i, f)| {
                let on = ch.open.as_ref() == Some(&f.path);
                let path = f.path.clone();
                let (seen, gone) = (f.path.clone(), f.path.clone());
                let there = f.status != "D";
                let (dir, name) = f.path.rsplit_once('/').map_or(("", f.path.as_str()), |(d, n)| (d, n));
                let hover = k.fill;
                div()
                    .id(("changed", i))
                    .test_support()
                    .group("changed")
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .h(px(30.))
                    .pl(px(8.))
                    .pr(px(3.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .map(|d| if on { d.bg(k.fill_strong) } else { d.hover(move |s| s.bg(hover)) })
                    .child(icon("file-text", 14., k.faint))
                    .child(div().flex_none().when(f.status == "D", |d| d.line_through().text_color(k.dim)).child(name.to_string()))
                    .child(div().flex_1().min_w_0().truncate().text_size(px(12.)).text_color(k.faint).child(dir.to_string()))
                    .when_some(f.added.filter(|n| *n > 0), |d, n| d.child(count("+", n as u32, k.added)))
                    .when_some(f.removed.filter(|n| *n > 0), |d, n| d.child(count("−", n as u32, k.removed)))
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .when(!on, |d| d.invisible().group_hover("changed", |s| s.visible()))
                            .when(there, |d| {
                                d.child(hint(tool(SharedString::from(format!("see-file-{i}")), "eye", &k).size(px(24.)), tr("Show the file", "Voir le fichier"), "").on_click(cx.listener(move |s, _, w, cx| {
                                    cx.stop_propagation();
                                    let root = s.changes.status.as_ref().map(|s| s.root.clone()).unwrap_or_default();
                                    s.show_file(&format!("{}/{seen}", root.trim_end_matches('/')), w, cx);
                                })))
                            })
                            .child(hint(tool(SharedString::from(format!("discard-{i}")), "undo", &k).size(px(24.)), tr("Undo these changes", "Annuler ces changements"), "").on_click(cx.listener(move |s, ev: &ClickEvent, _, cx| {
                                cx.stop_propagation();
                                s.ask_discard(gone.clone(), ev.position(), cx);
                            }))),
                    )
                    .on_click(cx.listener(move |s, _, _, cx| s.open_diff(path.clone(), cx)))
            })))
            .when(!empty, |d| {
                d.child(
                    uniform_list("diff", lines.len(), move |range, _, _| {
                        range
                            .map(|i| {
                                let l = &lines[i];
                                let (mark, rest) = l.split_at(l.chars().next().map_or(0, char::len_utf8));
                                let row = div().flex().w_full().h(px(20.)).font_family(MONO).text_size(px(11.5)).line_height(px(20.)).whitespace_nowrap();
                                if mark == "@" {
                                    return row.px(px(16.)).bg(k.fill).text_color(k.faint).child("⋯");
                                }
                                let (color, tint) = match mark {
                                    "+" => (k.ink, Some(k.added)),
                                    "-" => (k.dim, Some(k.removed)),
                                    _ => (k.dim, None),
                                };
                                row.when_some(tint, |d, t| d.bg(t.opacity(0.1)))
                                    .child(div().flex_none().w(px(44.)).pr(px(10.)).text_right().text_color(tint.unwrap_or(k.faint).opacity(0.75)).child(numbers[i].to_string()))
                                    .child(div().flex_none().w(px(16.)).text_color(tint.unwrap_or(k.faint)).child(if mark == "-" { "−".to_string() } else { mark.to_string() }))
                                    .child(div().text_color(color).child(rest.to_string()))
                            })
                            .collect::<Vec<_>>()
                    })
                    .flex_1()
                    .min_h_0(),
                )
            })
    }

    // ---------- search and settings ----------

    fn picker_view(&self, k: &Ink, cx: &mut Cx) -> impl IntoElement + use<> {
        let p = self.picker.as_ref().unwrap();
        let items = self.picked_items(cx);
        let none = items.is_empty();
        let mut section = "";
        div()
            .id("picker")
            .test_support()
            .occlude()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .items_center()
            .pt(px(96.))
            .bg(hsla(0., 0., 0., if k.dark { 0.38 } else { 0.16 }))
            .on_click(cx.listener(|s, _, w, cx| s.close_picker(w, cx)))
            .child(
                div()
                    .id("picker-card")
                    .occlude()
                    .on_click(|_, _, cx| cx.stop_propagation())
                    .w(px(620.))
                    .max_w(relative(0.9))
                    .max_h(px(480.))
                    .flex()
                    .flex_col()
                    .rounded(px(16.))
                    .overflow_hidden()
                    .bg(k.card)
                    .border_1()
                    .border_color(k.line)
                    .shadow(lift(k))
                    .child(div().flex_none().flex().items_center().h(px(50.)).pl(px(16.)).pr(px(8.)).child(icon("search", 16., k.faint)).child(div().flex_1().child(Textarea::new(&self.picker_input).appearance(false).bordered(false).text_size(px(15.)).line_height(px(22.)))))
                    .child(div().id("picks").flex_1().min_h_0().overflow_y_scroll().track_scroll(&p.scroll).px(px(8.)).pb(px(8.)).when(none, |d| d.child(div().py(px(28.)).text_center().text_color(k.faint).child(tr("Nothing by that name", "Rien à ce nom")))).children(items.into_iter().enumerate().map(|(i, it)| {
                        let on = i == p.cursor;
                        let run = it.run.clone();
                        let hover = k.fill;
                        let head = (it.section != section).then_some(it.section);
                        section = it.section;
                        div().when_some(head.filter(|h| !h.is_empty()), |d, h| d.child(div().px(px(10.)).pt(px(if i == 0 { 4. } else { 12. })).pb(px(5.)).text_size(px(11.5)).text_color(k.faint).child(h))).child(
                            div()
                                .id(("pick", i))
                                .test_support()
                                .flex()
                                .items_center()
                                .gap(px(11.))
                                .h(px(36.))
                                .px(px(10.))
                                .rounded(px(9.))
                                .cursor_pointer()
                                .map(|d| if on { d.bg(k.fill_strong) } else { d.hover(move |s| s.bg(hover)) })
                                .child(icon(it.icon, 15., if on { k.ink } else { k.dim }))
                                .child(div().flex_1().min_w_0().truncate().child(it.label.clone()))
                                .child(div().flex_none().max_w(px(260.)).truncate().text_size(px(12.)).text_color(k.faint).child(it.hint.clone()))
                                .on_click(cx.listener(move |s, _, w, cx| {
                                    s.close_picker(w, cx);
                                    run(s, w, cx);
                                })),
                        )
                    })))
                    .child(
                        div().flex_none().flex().items_center().justify_end().gap(px(6.)).h(px(38.)).px(px(12.)).text_size(px(12.)).text_color(k.faint).child(cap("↑", k)).child(cap("↓", k)).child(div().pr(px(10.)).child(tr("choose", "choisir"))).child(cap("↵", k)).child(div().pr(px(10.)).child(tr("open", "ouvrir"))).child(cap("esc", k)).child(tr("close", "fermer")),
                    ),
            )
    }
}

fn label(text: &'static str, color: Hsla) -> Div {
    section(color).child(text)
}

fn section(color: Hsla) -> Div {
    div().pt(px(16.)).px(px(9.)).pb(px(5.)).text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(color)
}

fn step_icon(tool: &str) -> &'static str {
    match tool {
        "Read" => "file-text",
        "Edit" | "MultiEdit" | "NotebookEdit" | "Write" => "pencil",
        "Bash" => "terminal",
        "Grep" | "Glob" | "ToolSearch" => "search",
        "WebSearch" | "WebFetch" => "globe",
        "Task" | "Agent" => "bot",
        "AskUserQuestion" => "message-circle-question-mark",
        "ExitPlanMode" | "TodoWrite" => "list-todo",
        _ => "wrench",
    }
}

/// What a turn came to: "14 steps, 3 files changed".
fn tally(rows: &[Row]) -> String {
    let steps = || rows.iter().filter_map(|r| if let Row::Work { steps, .. } = r { Some(steps) } else { None }).flatten();
    let files: std::collections::HashSet<_> = steps().filter(|s| s.name != "Read").filter_map(Step::file).collect();
    let count = |n: usize, one: (&'static str, &'static str), many: (&'static str, &'static str)| format!("{n} {}", if n > 1 { tr(many.0, many.1) } else { tr(one.0, one.1) });
    let mut said = vec![];
    match steps().count() {
        0 => {}
        n => said.push(count(n, ("step", "étape"), ("steps", "étapes"))),
    }
    if !files.is_empty() {
        said.push(count(files.len(), ("file changed", "fichier modifié"), ("files changed", "fichiers modifiés")));
    }
    said.join(", ")
}

/// Lines an edit adds and removes, when its input says so.
fn edit_size(s: &Step) -> (usize, usize) {
    if !matches!(s.name.as_str(), "Edit" | "Write") {
        return (0, 0);
    }
    let v: serde_json::Value = serde_json::from_str(&s.input).unwrap_or_default();
    let n = |key: &str| v[key].as_str().map_or(0, |t| t.lines().count());
    (n("new_string") + n("content"), n("old_string"))
}

/// Line number of each line of a diff: in the new file, or in the old one for what goes.
fn line_numbers(lines: &[SharedString]) -> Vec<u32> {
    let (mut old, mut new) = (0, 0);
    lines
        .iter()
        .map(|l| match l.as_bytes().first() {
            Some(b'@') => {
                let start = |sign: char| l.split(sign).nth(1).and_then(|s| s.split([',', ' ']).next()?.parse().ok()).unwrap_or(1);
                (old, new) = (start('-'), start('+'));
                0
            }
            Some(b'-') => {
                old += 1;
                old - 1
            }
            Some(b'+') => {
                new += 1;
                new - 1
            }
            _ => {
                old += 1;
                new += 1;
                new - 1
            }
        })
        .collect()
}

/// `room`: left free under the text, where the character sits.
fn tail(c: &Convo, sid: &SharedString, size: Pixels, beat: usize, room: f32, k: &Ink, cx: &mut Cx) -> Div {
    let crew = crate::agents::crew(c, beat, k, cx);
    if c.started.is_none() {
        return column().pb(px(room)).when_some(crew, |d, crew| d.pt(px(12.)).child(crew));
    }
    let writing = !c.live.is_empty() && !c.thinking;
    let doing = match () {
        _ if !c.perms.is_empty() => tr("Waiting for you", "Claude t'attend"),
        _ if c.running().is_some() => tr("Working", "Au travail"),
        _ if writing => tr("Writing", "Écrit"),
        _ => tr("Thinking", "Réfléchit"),
    };
    column()
        .pt(px(7.))
        // What it is doing is written beside the character.
        .pb(px(room - 26.))
        .when(writing, |d| d.child(div().pb(px(12.)).text_size(size).line_height(relative(1.62)).text_color(k.soft).child(TextView::markdown(SharedString::from(format!("{sid}-live")), c.live.clone()))))
        .when_some(crew, |d, crew| d.child(div().pt(px(5.)).pb(px(12.)).child(crew)))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(9.))
                .map(|d| if c.perms.is_empty() { d.child(spark(beat, k.ink)) } else { d.child(div().size(px(7.)).mx(px(3.)).rounded_full().bg(k.signal)) })
                .child(div().text_color(k.dim).child(doing))
                .child(div().flex_none().text_color(k.faint).child(elapsed(c))),
        )
        .when(!c.waiting.is_empty(), |d| {
            d.child(
                div()
                    .flex()
                    .flex_col()
                    .pt(px(20.))
                    .gap(px(8.))
                    .children(c.waiting.iter().map(|(id, text)| waiting(sid, id, text, size, k, cx)))
                    .child(div().flex().justify_end().px(px(14.)).text_size(px(12.)).text_color(k.faint).child(if c.waiting.len() > 1 { tr("Claude will read these as it works", "Claude les lira en cours de route") } else { tr("Claude will read this as it works", "Claude le lira en cours de route") })),
            )
        })
}

/// A message Claude hasn't read yet: fainter, and still possible to take back.
fn waiting(sid: &SharedString, id: &str, text: &SharedString, size: Pixels, k: &Ink, cx: &mut Cx) -> Div {
    let (owner, key) = (sid.clone(), id.to_string());
    div()
        .flex()
        .justify_end()
        .items_center()
        .gap(px(4.))
        .child(
            hint(chip(SharedString::from(format!("take-back-{id}")), k), tr("Take back", "Reprendre"), "")
                .child(icon("x", 14., k.dim))
                .on_click(cx.listener(move |s, _, w, cx| s.withdraw(&owner, key.clone(), w, cx))),
        )
        .child(div().max_w(relative(0.82)).px(px(14.)).py(px(9.)).rounded(px(16.)).bg(k.fill).text_size(size).line_height(relative(1.5)).text_color(k.dim).child(text.clone()))
}

/// What the request is about, without the JSON around it: the file, then the content.
fn subject(tool: &str, input: &str) -> (Option<String>, String) {
    let v: serde_json::Value = serde_json::from_str(input).unwrap_or_default();
    let s = |key: &str| v[key].as_str().unwrap_or("");
    match tool {
        "Edit" => {
            let minus = s("old_string").lines().map(|l| format!("− {l}"));
            let plus = s("new_string").lines().map(|l| format!("+ {l}"));
            (Some(s("file_path").into()), minus.chain(plus).collect::<Vec<_>>().join("\n"))
        }
        "Write" => (Some(s("file_path").into()), s("content").lines().map(|l| format!("+ {l}")).collect::<Vec<_>>().join("\n")),
        _ => (None, input.to_string()),
    }
}

fn clip(s: &str) -> String {
    let cut: String = s.chars().take(4000).collect();
    if cut.len() < s.len() { format!("{cut}\n…") } else { cut }
}

/// The user's words are shown as typed: no markdown read into them.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for ch in text.chars() {
        match ch {
            '\\' | '`' | '*' | '_' | '{' | '}' | '[' | ']' | '<' | '>' | '#' | '|' | '~' | '&' => {
                out.push('\\');
                out.push(ch);
            }
            // A line break stays one.
            '\n' => out.push_str("  \n"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::line_numbers;

    #[test]
    fn numbers_follow_both_files() {
        let lines = ["@@ -40,3 +50,3 @@", " a", "-b", "+c", "+d", " e"].map(Into::into);
        assert_eq!(line_numbers(&lines), [0, 50, 41, 51, 52, 53]);
    }
}
