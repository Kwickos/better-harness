//! The browser beside the conversation, and the project's dev servers it shows.

use crate::app::*;
use crate::engine::events::UiEvent;
use crate::engine::i18n::tr;
use crate::engine::rt;
use crate::engine::servers::ServerInfo;
use crate::ink::Ink;
use crate::settings::blank;
use crate::motion::chevron;
use crate::side::{Side, head};
use crate::view::{Cx, MONO, Weight, button, fading, hint, icon, tool};
use crate::under::{self, Slot};
use crate::web::{self, Web};
use gpui_kit::component::input::{Input, SelectAll};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// One page of the browser. Without a page, it shows the servers.
pub struct Tab {
    pub id: u64,
    pub page: Option<String>,
    title: String,
    /// The title is this page's, not the one before.
    named: bool,
    loading: bool,
    pub web: Slot,
}

impl Tab {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self { id: NEXT.fetch_add(1, Ordering::Relaxed), page: None, title: String::new(), named: false, loading: false, web: Slot::default() }
    }

    fn name(&self) -> String {
        match &self.page {
            _ if !self.title.is_empty() => self.title.clone(),
            Some(url) => bare(url).to_string(),
            None => tr("New tab", "Nouvel onglet").into(),
        }
    }
}

/// An address as it is read: without its scheme.
fn bare(url: &str) -> &str {
    url.split_once("://").map_or(url, |(_, r)| r).trim_end_matches('/')
}

/// Past this many, a page that opens another takes its own place.
const MOST_TABS: usize = 16;

pub struct Pane {
    servers: Vec<ServerInfo>,
    /// Never empty.
    pub tabs: Vec<Tab>,
    /// The one on screen.
    at: usize,
    /// The one Claude works in, wherever the user goes meanwhile. None: the one on screen.
    hand: Option<u64>,
    /// Server whose output is unfolded.
    logs: Option<String>,
    lines: Vec<SharedString>,
    /// Started from here: its page opens as soon as it answers.
    waiting: Option<String>,
    /// Claude uses it: out of sight, its page stays alive until then.
    held: Option<Instant>,
    /// Points of the page per pixel of the last picture Claude got.
    pub scale: f64,
}

impl Pane {
    fn new(servers: Vec<ServerInfo>) -> Self {
        Self { servers, tabs: vec![Tab::new()], at: 0, hand: None, logs: None, lines: vec![], waiting: None, held: None, scale: 1. }
    }

    pub fn now(&self) -> &Tab {
        &self.tabs[self.at]
    }

    pub fn work(&self) -> &Tab {
        self.hand.and_then(|id| self.tab(id)).unwrap_or(self.now())
    }

    fn tab(&self, id: u64) -> Option<&Tab> {
        self.tabs.iter().find(|t| t.id == id)
    }

    fn tab_mut(&mut self, id: u64) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    /// A new tab beside another. It comes on screen if that one was there, and Claude follows if it
    /// worked there.
    fn beside(&mut self, id: u64) -> u64 {
        let i = self.tabs.iter().position(|t| t.id == id).unwrap_or(self.at);
        let tab = Tab::new();
        let new = tab.id;
        self.tabs.insert(i + 1, tab);
        if self.at == i {
            self.at = i + 1;
        } else if self.at > i {
            self.at += 1;
        }
        if self.hand == Some(id) {
            self.hand = Some(new);
        }
        new
    }

    /// Claude's own tab, from now on. It is shown to a user who was watching the one before.
    pub fn take(&mut self, id: u64) {
        if self.work().id == self.now().id {
            self.at = self.tabs.iter().position(|t| t.id == id).unwrap_or(self.at);
        }
        self.hand = Some(id);
    }

    fn remove(&mut self, id: u64) {
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else { return };
        self.tabs.remove(i);
        if self.tabs.is_empty() {
            self.tabs.push(Tab::new());
        }
        if self.at > i {
            self.at -= 1;
        }
        self.at = self.at.min(self.tabs.len() - 1);
        self.hand = self.hand.filter(|h| *h != id);
    }

    pub fn hold(&mut self) {
        self.held = Some(Instant::now() + Duration::from_secs(120));
    }
    pub fn held(&self) -> bool {
        self.held.is_some_and(|t| t > Instant::now())
    }
}

/// Host and port to knock at before showing a page.
pub fn door(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let host = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?;
    let port = host.rsplit(':').next().is_some_and(|p| p.parse::<u16>().is_ok());
    Some(if port { host.into() } else { format!("{host}:{}", if scheme == "https" { 443 } else { 80 }) })
}

impl Shell {
    /// The browser of a folder, made the first time.
    pub fn pane(&mut self, cwd: &str) -> &mut Pane {
        let servers = &self.servers;
        self.panes.entry(cwd.to_string()).or_insert_with(|| Pane::new(servers.as_ref().map_or_else(|| crate::demo::servers(cwd), |s| s.list(cwd))))
    }

    /// The pane shows the page and servers of the folder on screen.
    pub fn follow_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.side == Some(Side::Files) {
            return self.list_files(cx);
        }
        if self.side != Some(Side::Browser) {
            return;
        }
        let cwd = self.cwd();
        let fresh = self.servers.as_ref().map(|s| s.list(&cwd));
        let known = self.panes.contains_key(&cwd);
        let p = self.pane(&cwd);
        if let Some(list) = fresh {
            p.servers = list;
        }
        let up = p.servers.iter().find(|s| s.state == "running").and_then(|s| s.url.clone()).filter(|_| !known);
        let page = p.now().page.clone().or(up);
        let asleep = p.now().web.borrow().is_none();
        match page {
            Some(url) if asleep && self.servers.is_some() => self.browse(&cwd, &url, window, cx),
            page => self.address.update(cx, |i, cx| i.set_value(page.unwrap_or_default(), window, cx)),
        }
        cx.notify();
    }

    /// Goes to an address, in the tab on screen.
    pub fn browse(&mut self, cwd: &str, typed: &str, window: &mut Window, cx: &mut Context<Self>) {
        let id = self.pane(cwd).now().id;
        self.browse_in(cwd, id, typed, window, cx);
    }

    pub fn browse_in(&mut self, cwd: &str, id: u64, typed: &str, window: &mut Window, cx: &mut Context<Self>) {
        let url = match web::normalize(typed) {
            Ok(url) => url,
            Err(e) => return self.say(e, cx),
        };
        let (tx, seen) = (self.tx.clone(), self.side == Some(Side::Browser) && self.cwd() == cwd);
        let p = self.pane(cwd);
        let seen = seen && p.now().id == id;
        let Some(t) = p.tab_mut(id) else { return };
        t.page = Some(url.clone());
        let mut view = t.web.borrow_mut();
        let made = match &*view {
            Some(w) => {
                w.go(&url);
                Ok(())
            }
            None => Web::open(cwd, id, &url, window, tx).map(|mut w| {
                if !seen {
                    w.park(window);
                }
                *view = Some(w);
            }),
        };
        drop(view);
        if let Err(e) = made {
            self.say(e, cx);
        }
        self.tell_page(cwd);
        if seen {
            self.address.update(cx, |i, cx| i.set_value(url, window, cx));
        }
        cx.notify();
    }

    /// The engine asks for leave by the site Claude's tab is on.
    fn tell_page(&self, cwd: &str) {
        if let (Some(hub), Some(p)) = (&self.hub, self.panes.get(cwd)) {
            hub.set_page(cwd, p.work().page.clone());
        }
    }

    /// Claude's tab becomes the one on screen again: a new message is about what the user sees.
    pub fn free_hand(&mut self, cwd: &str) {
        if let Some(p) = self.panes.get_mut(cwd) {
            p.hand = None;
            self.tell_page(cwd);
        }
    }

    /// Claude starts working in the browser: it keeps its tab. Returns it.
    pub fn take_tab(&mut self, cwd: &str, tab: Option<u64>) -> u64 {
        let p = self.pane(cwd);
        let id = tab.unwrap_or(p.work().id);
        p.take(id);
        self.tell_page(cwd);
        id
    }

    /// A tab of its own for Claude.
    pub fn take_new_tab(&mut self, cwd: &str) -> u64 {
        let p = self.pane(cwd);
        let from = p.work().id;
        let id = if p.work().page.is_none() || p.tabs.len() >= MOST_TABS { from } else { p.beside(from) };
        self.take_tab(cwd, Some(id))
    }

    /// Shows a server's page: in the tab that has it, else in an empty one, else in a new one.
    /// `asked`: the user wants to see it, whatever Claude is doing.
    pub fn see_server(&mut self, cwd: &str, url: &str, asked: bool, window: &mut Window, cx: &mut Context<Self>) {
        let p = self.pane(cwd);
        let at = |t: &Tab| t.page.as_deref().and_then(door);
        let known = p.tabs.iter().find(|t| at(t) == door(url)).map(|t| t.id);
        let empty = Some(p.now()).into_iter().chain(&p.tabs).find(|t| t.page.is_none()).map(|t| t.id);
        let id = known.or(empty).unwrap_or_else(|| {
            let from = p.now().id;
            if p.tabs.len() >= MOST_TABS { from } else { p.beside(from) }
        });
        if p.held() && !asked {
            p.take(id);
        } else {
            p.at = p.tabs.iter().position(|t| t.id == id).unwrap_or(p.at);
        }
        self.browse_in(cwd, id, url, window, cx);
    }

    pub fn new_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cwd = self.cwd();
        self.list_servers(window, cx);
        let p = self.pane(&cwd);
        if p.now().page.is_none() {
            self.edit_address(window, cx);
        }
    }

    pub fn show_tab(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) {
        let (cwd, busy) = (self.cwd(), self.at_work());
        let p = self.pane(&cwd);
        p.at = p.tabs.iter().position(|t| t.id == id).unwrap_or(p.at);
        if !busy {
            p.hand = None;
        }
        self.addressing = false;
        self.tell_page(&cwd);
        self.follow_folder(window, cx);
    }

    pub fn close_tab(&mut self, id: Option<u64>, window: &mut Window, cx: &mut Context<Self>) {
        let cwd = self.cwd();
        let p = self.pane(&cwd);
        let (id, last) = (id.unwrap_or(p.now().id), p.tabs.len() == 1);
        p.remove(id);
        self.addressing = false;
        self.tell_page(&cwd);
        if last {
            return self.toggle_side(Side::Browser, window, cx);
        }
        self.follow_folder(window, cx);
    }

    /// The page of Claude's tab, brought back if it was closed: `Some(true)` when it has to load again.
    pub fn wake_page(&mut self, cwd: &str, window: &mut Window, cx: &mut Context<Self>) -> Option<bool> {
        let t = self.pane(cwd).work();
        let (id, url, asleep) = (t.id, t.page.clone()?, t.web.borrow().is_none());
        if asleep {
            self.browse_in(cwd, id, &url, window, cx);
        }
        Some(asleep)
    }

    /// The page Claude works in.
    pub fn with_page<T>(&self, cwd: &str, f: impl FnOnce(&Web) -> T) -> Option<T> {
        self.panes.get(cwd)?.work().web.borrow().as_ref().map(f)
    }

    /// Closed, the browser lets its pages go: they load again when it comes back.
    pub fn rest_page(&mut self) {
        let cwd = self.cwd();
        let Some(p) = self.panes.get(&cwd) else { return };
        for t in p.tabs.iter().filter(|t| !(p.held() && p.work().id == t.id)) {
            *t.web.borrow_mut() = None;
        }
    }

    /// The servers, in a tab without a page.
    fn list_servers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let cwd = self.cwd();
        let fresh = self.servers.as_ref().map(|s| s.list(&cwd));
        let p = self.pane(&cwd);
        p.servers = fresh.unwrap_or_else(|| std::mem::take(&mut p.servers));
        let id = match p.tabs.iter().find(|t| t.page.is_none()) {
            Some(t) => t.id,
            None => {
                let tab = Tab::new();
                let id = tab.id;
                p.tabs.push(tab);
                id
            }
        };
        self.show_tab(id, window, cx);
    }

    pub fn start_server(&mut self, cwd: &str, s: ServerInfo, cx: &mut Context<Self>) {
        let Some(servers) = self.servers.clone() else { return };
        let p = self.pane(cwd);
        p.waiting = Some(s.key.clone());
        p.logs = Some(s.key.clone());
        p.lines.clear();
        cx.notify();
        let cwd = cwd.to_string();
        cx.spawn(async move |this, cx| {
            if let Ok(Err(e)) = rt::spawn(async move { servers.start(s.cwd, s.id).await }).await {
                let _ = this.update(cx, |this, cx| {
                    this.pane(&cwd).waiting = None;
                    this.say(e, cx);
                });
            }
        })
        .detach();
    }

    fn show_logs(&mut self, key: String, cx: &mut Context<Self>) {
        let lines = self.servers.as_ref().map(|s| s.logs(&key)).unwrap_or_default();
        let cwd = self.cwd();
        let p = self.pane(&cwd);
        if p.logs.as_ref() == Some(&key) {
            p.logs = None;
        } else {
            p.lines = lines.into_iter().map(Into::into).collect();
            p.logs = Some(key);
        }
        cx.notify();
    }

    pub fn on_pane_event(&mut self, ev: UiEvent, window: &mut Window, cx: &mut Context<Self>) {
        match ev {
            UiEvent::Server { server } => {
                if server.state == "running" {
                    self.live.insert(server.key.clone());
                } else {
                    self.live.remove(&server.key);
                }
                let Some(p) = self.panes.get_mut(&server.cwd) else { return cx.notify() };
                if let Some(s) = p.servers.iter_mut().find(|s| s.key == server.key) {
                    *s = server.clone();
                }
                let waited = p.waiting.as_ref() == Some(&server.key);
                match (server.state.as_str(), server.url) {
                    ("running", Some(url)) if waited => {
                        p.waiting = None;
                        self.open_when_up(server.cwd, server.key, url, window, cx);
                    }
                    ("crashed", _) if waited => p.waiting = None,
                    _ => {}
                }
            }
            UiEvent::ServerLog { key, lines } => {
                let Some(p) = self.panes.values_mut().find(|p| p.logs.as_ref() == Some(&key)) else { return };
                p.lines.extend(lines.into_iter().map(SharedString::from));
                let extra = p.lines.len().saturating_sub(500);
                p.lines.drain(..extra);
            }
            UiEvent::Browser { key, tab, url, loading } => {
                let seen = self.side == Some(Side::Browser) && self.cwd() == key;
                let Some(p) = self.panes.get_mut(&key) else { return };
                let seen = seen && p.now().id == tab;
                let Some(t) = p.tab_mut(tab) else { return };
                t.loading = loading;
                if loading {
                    t.named = false;
                } else if !t.named {
                    t.title.clear();
                }
                if t.page.is_some() && !url.starts_with("about:") {
                    t.page = Some(url.clone());
                    self.tell_page(&key);
                    if seen && !self.address.focus_handle(cx).is_focused(window) {
                        self.address.update(cx, |i, cx| i.set_value(url, window, cx));
                    }
                }
            }
            UiEvent::BrowserTitle { key, tab, title } => {
                if let Some(t) = self.panes.get_mut(&key).and_then(|p| p.tab_mut(tab)) {
                    t.title = title.trim().to_string();
                    t.named = true;
                }
            }
            UiEvent::BrowserGo { key, tab, url } => {
                let Some(p) = self.panes.get_mut(&key).filter(|p| p.tab(tab).is_some()) else { return };
                let id = if p.tabs.len() >= MOST_TABS { tab } else { p.beside(tab) };
                self.browse_in(&key, id, &url, window, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    /// A server prints its address before it answers there.
    fn open_when_up(&mut self, cwd: String, key: String, url: String, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let Some(door) = door(&url) else { return };
            for _ in 0..120 {
                let door = door.clone();
                if rt::spawn_blocking(move || std::net::TcpStream::connect(door).is_ok()).await.unwrap_or(false) {
                    let _ = this.update_in(cx, |this, window, cx| {
                        if this.live.contains(&key) {
                            this.see_server(&cwd, &url, false, window, cx);
                        }
                    });
                    return;
                }
                cx.background_executor().timer(Duration::from_millis(250)).await;
            }
        })
        .detach();
    }

    fn server_items(&self) -> Vec<Item> {
        let cwd = self.cwd();
        let Some(p) = self.panes.get(&cwd) else { return vec![] };
        let mut items = vec![];
        for s in &p.servers {
            let (server, key, cwd) = (s.clone(), s.key.clone(), cwd.clone());
            let running = s.state == "running";
            items.push(
                item(s.name.clone(), if running { tr("stop", "arrêter") } else { tr("start", "démarrer") }, move |sh, _, cx| {
                    if running {
                        if let Some(all) = &sh.servers {
                            all.stop(&key);
                        }
                    } else {
                        sh.start_server(&cwd, server.clone(), cx);
                    }
                })
                .icon(if running { "square" } else { "play" }),
            );
        }
        items.push(item(tr("Output and details", "Sortie et détails"), "", |s, w, cx| s.list_servers(w, cx)).icon("terminal").section(" "));
        items
    }

    fn edit_address(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let url = self.panes.get(&self.cwd()).and_then(|p| p.now().page.clone()).unwrap_or_default();
        self.addressing = true;
        self.address.update(cx, |i, cx| {
            i.set_value(url, window, cx);
            i.focus(window, cx);
        });
        // Whole, so that typing replaces it. The field has to be drawn to hear it.
        window.on_next_frame(|window, cx| window.dispatch_action(Box::new(SelectAll), cx));
        cx.notify();
    }

    pub fn leave_address(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.addressing = false;
        self.input.update(cx, |i, cx| i.focus(window, cx));
        cx.notify();
    }

    /// The address, short; a click shows it whole, to change it.
    fn address_view(&self, t: &Tab, k: &Ink, cx: &mut Cx) -> AnyElement {
        let field = div().id("address").test_support().flex_1().min_w_0().h(px(30.)).mx(px(4.)).flex().items_center().rounded(px(9.)).bg(k.fill).overflow_hidden().text_size(px(12.5));
        let Some(url) = t.page.as_ref().filter(|_| !self.addressing) else {
            return field.child(Input::new(&self.address).appearance(false).bordered(false).focus_bordered(false).text_size(px(12.5))).into_any_element();
        };
        let hover = k.fill_strong;
        field.px(px(12.)).cursor_text().hover(move |s| s.bg(hover)).text_color(k.dim).child(fading(bare(url).to_string())).on_click(cx.listener(|s, _, w, cx| s.edit_address(w, cx))).into_any_element()
    }

    /// The pages open, at the very top; a new one and the way out at the end.
    fn tab_row(&self, p: &Pane, k: &Ink, cx: &mut Cx) -> AnyElement {
        let (hover, ink) = (k.fill, k.ink);
        let tabs: Vec<_> = p.tabs.iter().enumerate().map(|(i, t)| {
            let (id, on) = (t.id, i == p.at);
            let group = SharedString::from(format!("tab-{id}"));
            div()
                .id(("tab", i))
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
                .child(div().flex_1().min_w_0().child(fading(t.name())))
                .child(
                    div()
                        .id(("tab-close", i))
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
                        .on_click(cx.listener(move |s, _, w, cx| {
                            cx.stop_propagation();
                            s.close_tab(Some(id), w, cx);
                        })),
                )
                .on_click(cx.listener(move |s, _, w, cx| s.show_tab(id, w, cx)))
        }).collect();
        head()
            .pl(px(8.))
            .child(div().flex_1().min_w_0().flex().items_center().gap(px(2.)).children(tabs).child(hint(tool("new-tab", "plus", k), tr("New tab", "Nouvel onglet"), "⌘T").on_click(cx.listener(|s, _, w, cx| s.new_tab(w, cx)))))
            .child(tool("close-pane", "x", k).on_click(cx.listener(|s, _, w, cx| s.toggle_side(Side::Browser, w, cx))))
            .into_any_element()
    }

    pub fn pane_view(&self, k: &Ink, cx: &mut Cx) -> AnyElement {
        let Some(p) = self.panes.get(&self.cwd()) else { return div().into_any_element() };
        let up = p.servers.iter().any(|s| s.state == "running");
        let t = p.now();
        let page = t.page.clone();
        let tabs = self.tab_row(p, k, cx);
        let address = self.address_view(t, k, cx);
        let body = match page {
            Some(_) => under::room(&t.web, k),
            None => self.server_list(p, k, cx),
        };
        let page = t.page.clone();
        let act = |f: fn(&Web)| {
            cx.listener(move |s: &mut Shell, _: &ClickEvent, _, _| {
                if let Some(p) = s.panes.get(&s.cwd()) {
                    p.now().web.borrow().iter().for_each(f);
                }
            })
        };
        div()
            .id("browser-pane")
            .test_support()
            .flex()
            .flex_col()
            .size_full()
            .child(tabs)
            .child(
                div()
                    .flex_none()
                    .h(px(38.))
                    .px(px(8.))
                    .pb(px(8.))
                    .flex()
                    .items_center()
                    .gap(px(2.))
                    .child(hint(tool("web-back", "arrow-left", k).when(page.is_none(), |d| d.opacity(0.4)), tr("Back", "Page précédente"), "").on_click(act(|w| w.back())))
                    .child(hint(tool("web-reload", "rotate-cw", k).when(page.is_none() || t.loading, |d| d.opacity(0.4)), tr("Reload", "Recharger"), "").on_click(act(|w| w.reload())))
                    .child(address)
                    .child(
                        hint(tool("servers", "server", k), tr("Dev servers", "Serveurs de dev"), "")
                            .child(self.spot("servers"))
                            .when(up, |d| d.child(div().absolute().top(px(4.)).right(px(4.)).size(px(6.)).rounded_full().bg(k.added)))
                            .on_click(cx.listener(|s, _, _, cx| s.open_menu("servers", s.server_items(), cx))),
                    )
                    .when_some(page.clone(), |d, url| d.child(hint(tool("web-out", "external-link", k), tr("Open in your browser", "Ouvrir dans ton navigateur"), "").on_click(move |_, _, cx| cx.open_url(&url)))),
            )
            .child(body)
            .into_any_element()
    }

    fn server_list(&self, p: &Pane, k: &Ink, cx: &mut Cx) -> AnyElement {
        let list = div().id("server-list").flex_1().min_h_0().overflow_y_scroll().px(px(8.)).pb(px(8.));
        if p.servers.is_empty() {
            let ask = tr(
                "Create .claude/launch.json so this project's dev servers can be started from the app: one entry per server, with its command and port.",
                "Crée .claude/launch.json pour que les serveurs de dev de ce projet se lancent depuis l'app : une entrée par serveur, avec sa commande et son port.",
            );
            return list
                .child(blank("server", tr("No dev server found here. Type an address above, or let Claude set the project up.", "Aucun serveur de dev trouvé ici. Tape une adresse au-dessus, ou laisse Claude configurer le projet."), k))
                .child(div().mt(px(-34.)).flex().justify_center().child(button("setup-servers", Weight::Plain, k).child(tr("Ask Claude", "Demander à Claude")).on_click(cx.listener(move |s, _, w, cx| s.write(ask.into(), ask.len(), w, cx)))))
                .into_any_element();
        }
        let cwd = self.cwd();
        list.child(div().flex().flex_col().gap(px(8.)).children(p.servers.iter().enumerate().map(|(i, s)| {
            let (running, crashed, open) = (s.state == "running", s.state == "crashed", p.logs.as_ref() == Some(&s.key));
            // A server that is off has nothing to say, unless its last output is on screen.
            let says = running || crashed || p.waiting.as_ref() == Some(&s.key) || open && !p.lines.is_empty();
            let open = open && says;
            let (here, there, server, key, log, url) = (cwd.clone(), cwd.clone(), s.clone(), s.key.clone(), s.key.clone(), s.url.clone().filter(|_| running));
            let about = match () {
                _ if crashed => tr("Stopped on an error", "Arrêté sur une erreur").to_string(),
                _ if p.waiting.as_ref() == Some(&s.key) => tr("Starting…", "Démarrage…").to_string(),
                _ => url.clone().unwrap_or_else(|| s.command.clone()),
            };
            div()
                .flex_none()
                .rounded(px(10.))
                .bg(k.fill)
                // Room under the output: as a margin of the output, it would leave the card.
                .when(open, |d| d.pb(px(8.)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .pl(px(14.))
                        .pr(px(10.))
                        .h(px(58.))
                        .child(icon("server", 20., if running { k.added } else if crashed { k.removed } else { k.faint }))
                        .child(div().flex_1().min_w_0().child(div().font_weight(FontWeight::MEDIUM).child(fading(s.name.clone()))).child(div().text_size(px(12.)).text_color(if crashed { k.removed } else { k.faint }).child(fading(about))))
                        .when(says, |d| d.child(div().id(SharedString::from(format!("logs-{i}"))).test_support().size(px(28.)).flex().items_center().justify_center().rounded(px(8.)).cursor_pointer().child(chevron(SharedString::from(format!("logs-turn-{i}")), open, 14., k.dim)).on_click(cx.listener(move |s, _, _, cx| s.show_logs(log.clone(), cx)))))
                        .when_some(url, |d, url| d.child(button(SharedString::from(format!("see-{i}")), Weight::Plain, k).child(tr("Open", "Ouvrir")).on_click(cx.listener(move |s, _, w, cx| s.see_server(&there, &url, true, w, cx)))))
                        .child(button(SharedString::from(format!("server-{i}")), if running { Weight::Ghost } else { Weight::Main }, k).child(if running { tr("Stop", "Arrêter") } else { tr("Start", "Démarrer") }).on_click(cx.listener(move |s, _, _, cx| {
                            if !running {
                                s.start_server(&here, server.clone(), cx);
                            } else if let Some(all) = &s.servers {
                                all.stop(&key);
                            }
                        }))),
                )
                .when(open, |d| {
                    let last = p.lines.len().saturating_sub(200);
                    d.child(div().mx(px(8.)).px(px(10.)).py(px(8.)).rounded(px(6.)).bg(k.well).font_family(MONO).text_size(px(11.5)).line_height(px(18.)).text_color(k.dim).when(p.lines.is_empty(), |d| d.child(tr("No output yet", "Rien pour l'instant"))).children(p.lines[last..].iter().cloned()))
                })
        })))
        .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{Pane, door};

    #[test]
    fn claude_keeps_its_tab_while_the_user_looks_elsewhere() {
        let mut p = Pane::new(vec![]);
        let first = p.now().id;
        // Nobody works: a new tab comes on screen, and what Claude does is there.
        let second = p.beside(first);
        assert_eq!((p.now().id, p.work().id), (second, second));
        p.take(second);
        p.at = 0;
        assert_eq!((p.now().id, p.work().id), (first, second));
        // A link of its page opens a tab: Claude follows, the user stays.
        let third = p.beside(second);
        assert_eq!((p.now().id, p.work().id), (first, third));
        p.remove(third);
        assert_eq!(p.work().id, first);
        p.remove(second);
        p.remove(first);
        assert_eq!((p.tabs.len(), p.at), (1, 0));
    }

    #[test]
    fn knocks_at_the_right_door() {
        assert_eq!(door("http://localhost:5173/app?x=1").unwrap(), "localhost:5173");
        assert_eq!(door("http://site.test/").unwrap(), "site.test:80");
        assert_eq!(door("https://site.test").unwrap(), "site.test:443");
    }
}
