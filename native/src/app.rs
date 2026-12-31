//! State of the window and what its commands do. Drawing is in `view.rs`.

use crate::convo::{Convo, Perm, Row, questions};
use crate::engine::events::{SessionInfo, UiEvent};
use crate::engine::history::{self, HistoryEntry};
use crate::engine::hub::{CreateOpts, Hub, NewWorktree};
use crate::engine::i18n::tr;
use crate::engine::servers::Servers;
use crate::engine::{chats, git, rt, shellenv};
use crate::files::Doc;
use crate::find::Find;
use crate::pal::Pal;
use crate::pages::Gallery;
use crate::panes::Pane;
use crate::preview::Preview;
use crate::side::Side;
use crate::sim::Sim;
use crate::settings::{Sliders, Tab};
use crate::web::Web;
use crate::ink;
use gpui_kit::component::input::{InputEvent, InputState, RopeExt as _, TextareaState};
use gpui_kit::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::cell::RefCell;
use std::cmp::Reverse;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use tokio::sync::mpsc::UnboundedSender;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, PartialEq)]
pub enum Page {
    Index,
    Convo(String),
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    Yours,
    Running,
    Pinned,
    /// Without a project.
    Chats,
    Recent,
}

#[derive(Clone)]
pub struct Entry {
    pub title: SharedString,
    pub cwd: String,
    pub when: u64,
    pub sid: Option<String>,
    pub cli_id: Option<String>,
    pub group: Group,
}

pub type Run = Rc<dyn Fn(&mut Shell, &mut Window, &mut Context<Shell>)>;

#[derive(Clone)]
pub struct Item {
    /// Empty: none.
    pub icon: &'static str,
    pub section: &'static str,
    pub label: SharedString,
    pub hint: SharedString,
    /// The value in use, in a menu.
    pub on: bool,
    /// Only there to be read.
    pub note: bool,
    pub run: Run,
}

pub fn item(label: impl Into<SharedString>, hint: impl Into<SharedString>, run: impl Fn(&mut Shell, &mut Window, &mut Context<Shell>) + 'static) -> Item {
    Item { icon: "", section: "", label: label.into(), hint: hint.into(), on: false, note: false, run: Rc::new(run) }
}

pub fn note(label: impl Into<SharedString>, hint: impl Into<SharedString>) -> Item {
    Item { note: true, ..item(label, hint, |_, _, _| {}) }
}

impl Item {
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }
    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = icon;
        self
    }
    pub fn section(mut self, section: &'static str) -> Self {
        self.section = section;
        self
    }
}

pub struct Picker {
    pub items: Vec<Item>,
    pub cursor: usize,
    pub scroll: ScrollHandle,
}

/// A short list of choices, hanging from the button that opened it or from the pointer.
pub struct Menu {
    pub id: &'static str,
    pub at: Option<Point<Pixels>>,
    pub items: Vec<Item>,
    pub cursor: Option<usize>,
}

/// What the sidebar shows, top to bottom.
pub enum Line {
    Label(Group),
    /// The head of the conversations without a project.
    Chats { folded: bool },
    /// The head of the projects, with how they are sorted.
    Projects { folded: bool },
    Project { name: String, cwd: String, folded: bool },
    Entry(Entry),
    More { name: String, hidden: usize, open: bool },
}

#[derive(Clone, Copy, PartialEq)]
pub enum Edge {
    Sidebar,
    Side,
}

/// The working tree's changes, beside the conversation.
#[derive(Default)]
pub struct Changes {
    pub status: Option<git::GitStatus>,
    pub open: Option<String>,
    pub lines: Rc<Vec<SharedString>>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// "system", "dark" or "light".
    pub theme: String,
    pub text: f32,
    pub pinned: HashSet<String>,
    pub sidebar: bool,
    pub sidebar_width: f32,
    /// Share of the window the side panel takes.
    pub side: f32,
    /// The iPhone or iPad shown last.
    pub device: Option<String>,
    /// Projects closed in the sidebar.
    pub folded: HashSet<String>,
    /// "recent", "name" or "hand".
    pub sort: String,
    /// The projects as sorted by hand.
    pub order: Vec<String>,
    /// Projects taken out of the sidebar.
    pub hidden: HashSet<String>,
    /// The last conversation started had no project.
    pub loose: bool,
    /// From 0, solid, to 1, clear.
    pub glass: f32,
    pub sheet: f32,
    pub blur: f32,
    /// The account's limits as last read: name, share used, when it starts again.
    pub limits: Vec<(String, f64, i64)>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self { theme: "system".into(), text: 14., pinned: HashSet::new(), sidebar: true, sidebar_width: 268., side: 0.46, device: None, folded: HashSet::new(), sort: "recent".into(), order: vec![], hidden: HashSet::new(), loose: false, glass: 0.2, sheet: 0., blur: 30., limits: vec![] }
    }
}

impl Prefs {
    pub fn load(dir: &std::path::Path) -> Self {
        std::fs::read(dir.join("window.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
}

/// What the next conversation starts with.
#[derive(Clone, Default)]
pub struct Choice {
    pub cwd: String,
    pub model: Option<String>,
    pub effort: Option<String>,
    pub mode: String,
    pub worktree: bool,
}

pub struct Shell {
    /// None in the demo, which plays a scripted conversation.
    pub hub: Option<Arc<Hub>>,
    pub dir: PathBuf,
    pub prefs: Prefs,
    pub page: Page,
    pub sessions: Vec<SessionInfo>,
    pub history: Vec<HistoryEntry>,
    pub convos: HashMap<String, Convo>,
    pub entries: Vec<Entry>,
    /// Projects of the sidebar showing all their conversations.
    pub unfolded: HashSet<String>,
    branches: RefCell<HashMap<String, Option<SharedString>>>,
    /// The folders whose branch is being read, or was since the last refresh.
    branches_asked: RefCell<HashSet<String>>,
    /// The last file asked for: a slow one doesn't cover the one clicked after it.
    pub reading: usize,
    pub saving: bool,
    pub index_scroll: ScrollHandle,
    pub input: Entity<TextareaState>,
    pub picker: Option<Picker>,
    pub preview: Option<Preview>,
    pub picker_input: Entity<TextareaState>,
    pub menu: Option<Menu>,
    /// A press outside closes the menu; on its own button, the click that follows must not reopen it.
    pub menu_left: Option<(&'static str, Instant)>,
    /// Where the buttons that open menus are.
    pub spots: Rc<RefCell<HashMap<&'static str, Bounds<Pixels>>>>,
    pub assist: Option<Assist>,
    /// Files going with the next message, by conversation ("" for a new one).
    pub files: HashMap<String, Vec<String>>,
    pub settings: Option<Tab>,
    pub sliders: Sliders,
    pub archived: Vec<HistoryEntry>,
    pub mcp: Vec<crate::engine::mcp::McpEntry>,
    pub servers: Option<Arc<Servers>>,
    /// What is beside the conversation, and what slides away in its place.
    pub side: Option<Side>,
    pub leaving: Option<Side>,
    /// The pane whose icon is under the mouse: its name shows below.
    pub pointed: Option<Side>,
    pub sidebar_leaving: bool,
    /// Something slid since the window opened: before that, sides are just there.
    pub slid: bool,
    /// The window is too narrow for the sidebar and a pane together.
    pub crowded: bool,
    /// Width left to the conversation, for what it can show in full.
    pub sheet_width: f32,
    /// Width of the pane beside it.
    pub side_width: f32,
    /// The browser and servers of each folder.
    pub panes: HashMap<String, Pane>,
    /// The terminals of each folder.
    pub terms: HashMap<String, crate::term::Terms>,
    /// Conversations whose user closed the browser while Claude used it: it stays closed.
    pub hands_off: HashSet<String>,
    /// Shows the files the window can't draw: PDF, video, HTML.
    pub local: Rc<RefCell<Option<Web>>>,
    pub local_url: String,
    pub doc: Doc,
    pub doc_search: Entity<TextareaState>,
    pub gallery: Gallery,
    pub sim: Sim,
    pub pal: Pal,
    pub find: Option<Find>,
    pub find_input: Entity<TextareaState>,
    /// Questions on the side, by conversation.
    pub btw: HashMap<String, crate::btw::Btw>,
    pub btw_input: Entity<TextareaState>,
    /// What was just unfolded, for its entrance.
    pub unfolding: Option<(String, Instant)>,
    pub metrics: crate::engine::events::MetricsSnapshot,
    pub meter: Arc<crate::engine::metrics::Metrics>,
    pub cli: crate::engine::cli_updates::CliUpdateState,
    /// The app keeps the Mac from falling asleep.
    pub awake: bool,
    pub updates: Option<Arc<crate::engine::cli_updates::CliUpdates>>,
    pub release: crate::engine::updates::UpdateState,
    pub releases: Option<Arc<crate::engine::updates::Updates>>,
    pub tree_states: Vec<crate::engine::worktree::WorktreeState>,
    pub address: Entity<InputState>,
    /// The address is being typed: the page's title gives way to it.
    pub addressing: bool,
    /// Scroll position of the boxes within a conversation.
    pub boxes: std::cell::RefCell<HashMap<SharedString, ScrollHandle>>,
    pub tx: UnboundedSender<UiEvent>,
    /// Running servers, by key.
    pub live: HashSet<String>,
    pub resizing: Option<Edge>,
    /// Tokens used and available, by conversation.
    pub context: HashMap<String, (u64, u64)>,
    pub choice: Choice,
    pub models: Vec<(String, String)>,
    pub changes: Changes,
    pub notice: Option<SharedString>,
    index_draft: SharedString,
    assist_asked: usize,
    pub beat: usize,
    _subs: Vec<Subscription>,
}

/// The conversations without a project, among the names of projects. No folder is called that.
pub const CHATS: &str = "/chats";
/// The part of the sidebar with the projects, among what is folded.
pub const PROJECTS: &str = "/projects";

/// Conversations a project shows before "more".
pub const FOLDED: usize = 5;

fn head_branch(cwd: &str) -> Option<SharedString> {
    let root = std::path::Path::new(cwd).ancestors().find(|p| p.join(".git").exists())?;
    let mut git = root.join(".git");
    if git.is_file() {
        // A worktree: the file names the real folder.
        let link = std::fs::read_to_string(&git).ok()?;
        git = root.join(link.trim().strip_prefix("gitdir: ")?);
    }
    let head = std::fs::read_to_string(git.join("HEAD")).ok()?;
    Some(head.trim().strip_prefix("ref: refs/heads/")?.to_string().into())
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

pub fn project(cwd: &str) -> String {
    if chats::loose(cwd) {
        return tr("No project", "Sans projet").into();
    }
    // A worktree carries the name of its repository.
    let root = cwd.split("/.claude/worktrees/").next().unwrap_or(cwd);
    root.trim_end_matches('/').rsplit('/').next().unwrap_or(root).to_string()
}

/// Moves `name` to where `onto` is. False when nothing changes.
fn place(names: &mut Vec<String>, name: &str, onto: &str) -> bool {
    let at = |n: &str| names.iter().position(|x| x == n);
    let (Some(from), Some(to)) = (at(name), at(onto)) else { return false };
    if from == to {
        return false;
    }
    let moved = names.remove(from);
    names.insert(to, moved);
    true
}

/// Lowercase without the accents: "Écrit" answers to "ecrit".
pub fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c,
        })
        .collect()
}

pub fn matches(query: &str, text: &str) -> bool {
    let text = fold(text);
    fold(query).split_whitespace().all(|w| text.contains(w))
}

pub fn mode_name(mode: &str) -> &'static str {
    match mode {
        "acceptEdits" => tr("Accepts edits", "Accepte les modifications"),
        "plan" => tr("Plan first", "Plan d'abord"),
        "auto" => tr("Decides on its own", "Décide seul"),
        "bypassPermissions" => tr("Never asks", "Ne demande jamais"),
        _ => tr("Asks first", "Demande avant"),
    }
}

pub fn mode_icon(mode: &str) -> &'static str {
    match mode {
        "acceptEdits" => "file-check",
        "plan" => "list-todo",
        "auto" => "wand-sparkles",
        "bypassPermissions" => "shield-off",
        _ => "shield-check",
    }
}

pub fn effort_name(effort: &str) -> &'static str {
    match effort {
        "low" => tr("Low", "Faible"),
        "medium" => tr("Medium", "Moyen"),
        "high" => tr("High", "Élevé"),
        "xhigh" => tr("Very high", "Très élevé"),
        "max" => "Max",
        _ => tr("Default", "Par défaut"),
    }
}

/// "claude-opus-5-6" → "Opus 5.6"
pub fn model_name(model: &str) -> String {
    let core = model.trim_start_matches("claude-").split('[').next().unwrap_or(model);
    let mut parts = core.split('-');
    let name = parts.next().unwrap_or(core);
    let version: Vec<&str> = parts.take_while(|p| p.len() < 3 && p.chars().all(|c| c.is_ascii_digit())).collect();
    let name = name[..1].to_uppercase() + &name[1..];
    if version.is_empty() { name } else { format!("{name} {}", version.join(".")) }
}

impl Shell {
    pub fn new(hub: Option<Arc<Hub>>, servers: Option<Arc<Servers>>, tx: UnboundedSender<UiEvent>, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = |rows: usize, hint: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            cx.new(|cx| TextareaState::new(window, cx).auto_grow(1, rows).submit_on_enter(true).placeholder(hint))
        };
        let input = field(12, "", window, cx);
        let picker_input = field(1, "", window, cx);
        let address = cx.new(|cx| InputState::new(window, cx));
        let prefs = Prefs::load(&dir);
        let choice = match &hub {
            Some(hub) => {
                let s = hub.settings.lock().unwrap();
                let home = dirs::home_dir().unwrap_or_default().display().to_string();
                let cli = crate::engine::settings::cli_defaults(None);
                Choice {
                    cwd: if prefs.loose { dir.join("chats").display().to_string() } else { s.recent_dirs.iter().find(|d| !chats::loose(d)).cloned().unwrap_or(home) },
                    model: s.default_model.clone().or(cli.model),
                    effort: s.default_effort.clone().or(cli.effort),
                    mode: s.default_permission_mode.clone(),
                    worktree: s.worktree_default,
                }
            }
            None => Choice { cwd: "/Users/demo/Code/better-harness".into(), model: Some("claude-opus-5-6".into()), effort: Some("xhigh".into()), mode: "default".into(), worktree: false },
        };
        let doc_search = field(1, "", window, cx);
        let find_input = field(1, "", window, cx);
        let btw_input = field(5, tr("Ask Claude something small", "Une petite question pour Claude"), window, cx);
        let sim = Sim::new(prefs.device.clone(), cx);
        let sliders = Sliders::new(&prefs, cx);
        let me = cx.weak_entity();
        let mut subs = vec![
            cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::PressEnter { shift: false, .. } => this.submit(window, cx),
                // The send button follows what is typed.
                InputEvent::Change => this.look_for_mention(cx),
                _ => {}
            }),
            cx.subscribe_in(&picker_input, window, |this, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    if let Some(p) = &mut this.picker {
                        p.cursor = 0;
                        p.scroll.scroll_to_item(0);
                    }
                    cx.notify();
                }
            }),
            cx.subscribe_in(&address, window, |this, _, ev: &InputEvent, window, cx| {
                match ev {
                    InputEvent::PressEnter { .. } => {
                        let typed = this.address.read(cx).value();
                        let cwd = this.cwd();
                        this.addressing = false;
                        this.browse(&cwd, &typed, window, cx);
                    }
                    InputEvent::Blur => {
                        this.addressing = false;
                        cx.notify();
                    }
                    _ => {}
                }
            }),
            cx.subscribe_in(&doc_search, window, |this, _, ev: &InputEvent, _, cx| match ev {
                InputEvent::Change => this.search_files(cx),
                InputEvent::PressEnter { .. } => this.open_first_found(cx),
                _ => {}
            }),
            cx.subscribe_in(&find_input, window, |this, _, ev: &InputEvent, _, cx| match ev {
                InputEvent::Change => this.look_up(cx),
                InputEvent::PressEnter { shift, .. } => this.next_hit(if *shift { -1 } else { 1 }, cx),
                _ => {}
            }),
            cx.subscribe_in(&btw_input, window, |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::PressEnter { shift: false, .. } => this.submit_btw(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            }),
            // Before the field's own bindings: the arrows walk the list, Escape goes back.
            cx.intercept_keystrokes(move |ev, window, cx| {
                // A terminal has it: all it doesn't know with ⌘ is a shortcut, the rest is typed.
                let typing = me.read_with(cx, |s, cx| s.typing_in(window, cx)).ok().flatten();
                if let Some(console) = typing {
                    let asked = me.update(cx, |s, _| s.perm_mut().is_some()).unwrap_or(false);
                    if console.update(cx, |c, cx| c.key(&ev.keystroke, asked, cx)) {
                        return cx.stop_propagation();
                    }
                    if !ev.keystroke.modifiers.platform {
                        return;
                    }
                }
                // A page has the keyboard: it only leaves the shortcuts.
                let away = me.read_with(cx, |s, cx| s.page_has_keys(window, cx)).unwrap_or(false);
                if away && !ev.keystroke.modifiers.platform {
                    return;
                }
                let handled = me.update(cx, |this, cx| this.key(&ev.keystroke, window, cx)).unwrap_or(false);
                if handled {
                    if away && me.read_with(cx, |s, cx| s.page_has_keys(window, cx)).unwrap_or(false) {
                        window.blur(cx);
                    }
                    cx.stop_propagation();
                }
            }),
            cx.observe_window_appearance(window, |this, window, cx| this.apply_theme(window, cx)),
            cx.observe_window_activation(window, |this, window, cx| {
                if let Some(hub) = &this.hub {
                    hub.set_visible(true);
                }
                this.apply_blur(window, cx);
                if window.is_window_active() {
                    this.seen(cx);
                    this.load_history(cx);
                    this.refresh_devices(cx);
                    this.reread_doc(window, cx);
                }
                this.pause_screen(!window.is_window_active(), cx);
            }),
        ];
        subs.extend(sliders.watch(window, cx));
        let mut this = Self {
            sessions: hub.as_ref().map(|h| h.list()).unwrap_or_default(),
            hub: hub.clone(),
            dir,
            prefs,
            page: Page::Index,
            history: vec![],
            convos: HashMap::new(),
            entries: vec![],
            unfolded: HashSet::new(),
            branches: RefCell::default(),
            branches_asked: RefCell::default(),
            reading: 0,
            saving: false,
            index_scroll: ScrollHandle::new(),
            input,
            picker: None,
            preview: None,
            picker_input,
            menu: None,
            menu_left: None,
            spots: Rc::default(),
            assist: None,
            files: HashMap::new(),
            settings: None,
            sliders,
            archived: vec![],
            mcp: vec![],
            servers,
            side: None,
            leaving: None,
            pointed: None,
            sidebar_leaving: false,
            slid: false,
            crowded: false,
            sheet_width: 900.,
            side_width: 0.,
            panes: HashMap::new(),
            terms: HashMap::new(),
            hands_off: HashSet::new(),
            local: Rc::default(),
            local_url: String::new(),
            doc: Doc::default(),
            doc_search,
            gallery: Gallery::default(),
            sim,
            pal: Pal::default(),
            find: None,
            find_input,
            btw: HashMap::new(),
            btw_input,
            unfolding: None,
            metrics: Default::default(),
            meter: Arc::new(crate::engine::metrics::Metrics::new()),
            cli: Default::default(),
            awake: false,
            updates: None,
            release: Default::default(),
            releases: None,
            tree_states: vec![],
            address,
            addressing: false,
            boxes: Default::default(),
            tx,
            live: HashSet::new(),
            resizing: None,
            context: HashMap::new(),
            assist_asked: 0,
            choice,
            models: vec![],
            changes: Changes::default(),
            notice: None,
            index_draft: "".into(),
            beat: 0,
            _subs: subs,
        };
        if let Some(hub) = hub {
            let cli = Arc::new(crate::engine::cli_updates::CliUpdates::new(hub));
            rt::spawn(crate::engine::cli_updates::watch(cli.clone()));
            this.updates = Some(cli);
        }
        this.apply_theme(window, cx);
        this.placeholder(window, cx);
        this.input.update(cx, |i, cx| i.focus(window, cx));
        this.load_history(cx);
        this.load_models(cx);
        this.refresh(cx);
        // The running mark and the timer: redrawn only while something runs.
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(160)).await;
            let alive = this.update(cx, |this, cx| {
                if this.convos.values().any(|c| c.started.is_some() || c.crew().next().is_some()) || this.sessions.iter().any(|s| s.state == "busy") || this.btw.values().any(crate::btw::Btw::waiting) {
                    this.beat += 1;
                    cx.notify();
                }
            });
            if alive.is_err() {
                break;
            }
        })
        .detach();
        this
    }

    // ---------- appearance ----------

    pub fn apply_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let dark = match self.prefs.theme.as_str() {
            "dark" => true,
            "light" => false,
            _ => matches!(window.appearance(), WindowAppearance::Dark | WindowAppearance::VibrantDark),
        };
        cx.set_global(ink::Glass { window: self.prefs.glass, sheet: self.prefs.sheet });
        ink::apply(dark, cx);
        self.apply_blur(window, cx);
        cx.notify();
    }

    /// macOS makes its blur a moment after the window, and again when the window changes look:
    /// the radius is set now, then a few more times.
    pub fn apply_blur(&self, window: &mut Window, cx: &mut Context<Self>) {
        crate::glass::blur(window, self.prefs.blur);
        cx.spawn_in(window, async move |this, cx| {
            for ms in [30, 120, 400, 1000] {
                cx.background_executor().timer(Duration::from_millis(ms)).await;
                let _ = this.update_in(cx, |s, window, _| crate::glass::blur(window, s.prefs.blur));
            }
        })
        .detach();
    }

    pub fn save_prefs(&self) {
        let _ = std::fs::create_dir_all(&self.dir);
        let _ = std::fs::write(self.dir.join("window.json"), serde_json::to_vec_pretty(&self.prefs).unwrap_or_default());
    }

    /// What the empty fields say. Again when the language changes.
    pub fn placeholder(&self, window: &mut Window, cx: &mut Context<Self>) {
        let text = match self.page {
            Page::Index if self.loose(&self.choice.cwd) => tr("Ask Claude anything", "Demande ce que tu veux à Claude"),
            Page::Index => tr("Describe a task for Claude", "Décris une tâche à Claude"),
            Page::Convo(_) => tr("Send a follow-up", "Envoie une suite"),
        };
        let one = tr("Find in this conversation", "Chercher dans cette conversation");
        for (field, text) in [(&self.input, text), (&self.find_input, one), (&self.doc_search, tr("Find a file", "Chercher un fichier"))] {
            field.update(cx, |i, cx| i.set_placeholder(text, window, cx));
        }
        self.address.update(cx, |i, cx| i.set_placeholder(tr("Address", "Adresse"), window, cx));
    }

    // ---------- index ----------

    pub fn lines(&self) -> Vec<Line> {
        let mut out = vec![];
        let mut rest = &self.entries[..];
        let mut sorted = false;
        while let Some(first) = rest.first() {
            let name = if first.group == Group::Chats { CHATS.to_string() } else { project(&first.cwd) };
            let recent = first.group == Group::Recent;
            let n = rest.iter().take_while(|e| e.group == first.group && (!recent || project(&e.cwd) == name)).count();
            let (these, after) = rest.split_at(n);
            rest = after;
            if first.group < Group::Chats {
                out.push(Line::Label(first.group));
                out.extend(these.iter().cloned().map(Line::Entry));
                continue;
            }
            let folded = self.prefs.folded.contains(&name);
            if recent && !sorted {
                sorted = true;
                out.push(Line::Projects { folded: self.prefs.folded.contains(PROJECTS) });
            }
            if recent && (self.prefs.hidden.contains(&name) || self.prefs.folded.contains(PROJECTS)) {
                continue;
            }
            let cwd = first.cwd.split("/.claude/worktrees/").next().unwrap_or(&first.cwd).to_string();
            out.push(if recent { Line::Project { name: name.clone(), cwd, folded } } else { Line::Chats { folded } });
            if folded {
                continue;
            }
            let open = self.unfolded.contains(&name);
            out.extend(these.iter().take(if open { n } else { FOLDED }).cloned().map(Line::Entry));
            if n > FOLDED {
                out.push(Line::More { name, hidden: n - FOLDED, open });
            }
        }
        out
    }

    /// The conversations of the sidebar, in order: ⌘1 to ⌘9 count these.
    pub fn listed(&self) -> Vec<Entry> {
        self.lines().into_iter().filter_map(|l| if let Line::Entry(e) = l { Some(e) } else { None }).collect()
    }

    pub fn fold_project(&mut self, name: &str, cx: &mut Context<Self>) {
        if !self.prefs.folded.remove(name) {
            self.prefs.folded.insert(name.to_string());
        }
        self.save_prefs();
        cx.notify();
    }

    /// Projects in the order of the sidebar, hidden ones included.
    fn projects(&self) -> Vec<String> {
        let mut names: Vec<String> = self.entries.iter().filter(|e| e.group == Group::Recent).map(|e| project(&e.cwd)).collect();
        names.dedup();
        names
    }

    /// Puts a project in the place of another; from then on the order is the user's.
    pub fn move_project(&mut self, name: &str, onto: &str, cx: &mut Context<Self>) {
        let mut names = self.projects();
        if !place(&mut names, name, onto) {
            return;
        }
        // Those with nothing to show right now keep their place, at the end.
        names.extend(self.prefs.order.iter().filter(|n| !names.contains(n)).cloned().collect::<Vec<_>>());
        self.prefs.order = names;
        self.prefs.sort = "hand".into();
        self.save_prefs();
        self.refresh(cx);
    }

    fn sort_projects(&mut self, by: &str, cx: &mut Context<Self>) {
        if by == "hand" && self.prefs.order.is_empty() {
            self.prefs.order = self.projects();
        }
        self.prefs.sort = by.into();
        self.save_prefs();
        self.refresh(cx);
    }

    pub fn sort_items(&self) -> Vec<Item> {
        let sort = |by: &'static str, name: &'static str, hint: &'static str| item(name, hint, move |s, _, cx| s.sort_projects(by, cx)).on(self.prefs.sort == by);
        let mut items = vec![
            sort("recent", tr("Last used", "Dernière activité"), ""),
            sort("name", tr("Name", "Nom"), ""),
            sort("hand", tr("My order", "Mon ordre"), tr("drag a project", "glisse un projet")),
        ];
        let shown: Vec<String> = self.projects().into_iter().filter(|n| !self.prefs.hidden.contains(n)).collect();
        let all = shown.iter().all(|n| self.prefs.folded.contains(n));
        items.push(
            item(if all { tr("Unfold all", "Tout déplier") } else { tr("Fold all", "Tout replier") }, "", move |s, _, cx| {
                for n in &shown {
                    if all { s.prefs.folded.remove(n); } else { s.prefs.folded.insert(n.clone()); }
                }
                s.save_prefs();
                cx.notify();
            })
            .section(" "),
        );
        let mut hidden: Vec<String> = self.prefs.hidden.iter().cloned().collect();
        hidden.sort_by_key(|n| fold(n));
        for name in hidden {
            let label = name.clone();
            items.push(item(label, tr("show again", "réafficher"), move |s, _, cx| s.hide_project(&name, false, cx)).section(tr("Hidden", "Masqués")));
        }
        items
    }

    pub fn hide_project(&mut self, name: &str, hide: bool, cx: &mut Context<Self>) {
        if hide { self.prefs.hidden.insert(name.to_string()); } else { self.prefs.hidden.remove(name); }
        self.save_prefs();
        cx.notify();
    }

    /// What can be done with a project.
    pub fn project_items(&self, name: &str, cwd: &str) -> Vec<Item> {
        let (start, finder, up, gone) = (cwd.to_string(), cwd.to_string(), name.to_string(), name.to_string());
        let first = self.lines().into_iter().find_map(|l| if let Line::Project { name, .. } = l { Some(name) } else { None }).filter(|f| f != name);
        let mut items = vec![
            item(tr("New conversation", "Nouvelle conversation"), "", move |s, w, cx| s.start_in(start.clone(), w, cx)).icon("square-pen"),
            item(tr("Show in Finder", "Afficher dans le Finder"), "", move |_, _, _| drop(std::process::Command::new("/usr/bin/open").arg(&finder).spawn())).icon("folder-open"),
        ];
        if let Some(first) = first {
            items.push(item(tr("Put on top", "Mettre en premier"), "", move |s, _, cx| s.move_project(&up, &first, cx)).icon("arrow-up"));
        }
        items.push(item(tr("Hide from the sidebar", "Masquer de la liste"), "", move |s, _, cx| s.hide_project(&gone, true, cx)).icon("eye-off"));
        items
    }

    /// Where the conversations without a project have their folders.
    fn chats_dir(&self) -> String {
        self.dir.join("chats").display().to_string()
    }

    /// About no project: a conversation of that kind, or the next one to be.
    pub fn loose(&self, cwd: &str) -> bool {
        chats::loose(cwd) || cwd == self.chats_dir()
    }

    pub fn start_chat(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let _ = std::fs::create_dir_all(self.chats_dir());
        self.start_in(self.chats_dir(), window, cx);
    }

    /// The folder the window is about: the conversation's, or the next one's.
    pub fn cwd(&self) -> String {
        match &self.page {
            Page::Convo(sid) => self.convos.get(sid).map(|c| c.cwd.clone()).unwrap_or_default(),
            Page::Index => self.choice.cwd.clone(),
        }
    }

    pub fn page_key(&self) -> String {
        if let Page::Convo(sid) = &self.page { sid.clone() } else { String::new() }
    }

    /// Read from the repository's HEAD: no git process for a label. Never read while drawing: iCloud
    /// may have taken the file off the disk, and bringing it back can last most of a minute.
    pub fn branch(&self, cwd: &str, cx: &mut Context<Self>) -> Option<SharedString> {
        if self.branches_asked.borrow_mut().insert(cwd.to_string()) {
            let cwd = cwd.to_string();
            cx.spawn(async move |this, cx| {
                let dir = cwd.clone();
                let Ok(found) = rt::spawn_blocking(move || head_branch(&dir)).await else { return };
                let _ = this.update(cx, |this, cx| {
                    if this.branches.borrow_mut().insert(cwd, found.clone()) != Some(found) {
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        self.branches.borrow().get(cwd).cloned().flatten()
    }

    pub fn sidebar_shown(&self) -> bool {
        self.prefs.sidebar && !self.crowded
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        // The pane took its place: asking for it back closes the pane.
        if self.prefs.sidebar && self.crowded {
            return self.close_side(cx);
        }
        self.prefs.sidebar = !self.prefs.sidebar;
        self.slid = true;
        self.sidebar_leaving = !self.prefs.sidebar;
        self.after_slide(cx);
        self.save_prefs();
        cx.notify();
    }

    pub fn load_history(&mut self, cx: &mut Context<Self>) {
        // Asked again at the next drawing; the names known so far stay meanwhile.
        self.branches_asked.borrow_mut().clear();
        let Some(hub) = self.hub.clone() else { return };
        cx.spawn(async move |this, cx| {
            let hidden = hub.archived();
            if let Ok(list) = rt::spawn_blocking(move || history::list(300, None, &hidden)).await {
                let _ = this.update(cx, |this, cx| {
                    this.history = list;
                    this.refresh(cx);
                });
            }
        })
        .detach();
    }

    fn load_models(&mut self, cx: &mut Context<Self>) {
        let Some(hub) = self.hub.clone() else { return };
        let cwd = self.choice.cwd.clone();
        cx.spawn(async move |this, cx| {
            let Ok(Ok(list)) = rt::spawn(async move { hub.models(&cwd).await }).await else { return };
            let models = list
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|m| Some((m["value"].as_str()?.to_string(), model_name(m["resolvedModel"].as_str().or(m["value"].as_str())?))))
                        .collect()
                })
                .unwrap_or_default();
            let _ = this.update(cx, |this, _| this.models = models);
        })
        .detach();
    }

    /// Rebuilds the index: open sessions first, then the history they don't cover.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let mut seen = HashSet::new();
        let mut all = vec![];
        for s in &self.sessions {
            // Opened then left without a word.
            if s.cli_id.is_none() && s.state == "idle" {
                continue;
            }
            seen.extend(s.cli_id.clone());
            let unread = self.convos.get(&s.sid).is_some_and(|c| c.unread);
            let pinned = s.cli_id.as_ref().is_some_and(|id| self.prefs.pinned.contains(id));
            let group = match () {
                _ if s.pending_permissions > 0 || unread => Group::Yours,
                _ if s.state == "busy" => Group::Running,
                _ if pinned => Group::Pinned,
                _ if chats::loose(&s.cwd) => Group::Chats,
                _ => Group::Recent,
            };
            all.push(Entry { title: s.title.clone().into(), cwd: s.cwd.clone(), when: s.last_active_ms, sid: Some(s.sid.clone()), cli_id: s.cli_id.clone(), group });
        }
        for h in &self.history {
            if !seen.contains(&h.cli_id) {
                let group = if self.prefs.pinned.contains(&h.cli_id) { Group::Pinned } else if chats::loose(&h.cwd) { Group::Chats } else { Group::Recent };
                all.push(Entry { title: h.title.clone().into(), cwd: h.cwd.clone(), when: h.mtime_ms, sid: None, cli_id: Some(h.cli_id.clone()), group });
            }
        }
        // Recent ones go by project, the last used first unless told otherwise.
        let mut last: HashMap<String, u64> = HashMap::new();
        for e in &all {
            let at = last.entry(project(&e.cwd)).or_default();
            *at = e.when.max(*at);
        }
        all.sort_by_cached_key(|e| {
            let name = project(&e.cwd);
            if e.group != Group::Recent {
                return (e.group, 0, String::new(), Reverse(0), String::new(), Reverse(e.when));
            }
            let (place, letters) = match self.prefs.sort.as_str() {
                "name" => (0, fold(&name)),
                // A project not placed yet comes on top, where it is seen.
                "hand" => (self.prefs.order.iter().position(|n| *n == name).map_or(0, |i| i + 1), String::new()),
                _ => (0, String::new()),
            };
            (e.group, place, letters, Reverse(last[&name]), name, Reverse(e.when))
        });
        self.entries = all;
        cx.notify();
    }

    // ---------- moving around ----------

    fn swap_draft(&mut self, next: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value();
        match &self.page {
            Page::Index => self.index_draft = text,
            Page::Convo(sid) => {
                if let Some(c) = self.convos.get_mut(sid) {
                    c.draft = text;
                }
            }
        }
        self.input.update(cx, |i, cx| {
            i.set_value(next.clone(), window, cx);
            let end = i.text().offset_to_position(next.len());
            i.set_cursor_position(end, window, cx);
            i.focus(window, cx);
        });
    }

    pub fn go_index(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.seen(cx);
        if self.page != Page::Index {
            let draft = self.index_draft.clone();
            self.swap_draft(draft, window, cx);
        }
        self.page = Page::Index;
        self.find = None;
        self.fit_side(cx);
        self.settings = None;
        self.assist = None;
        if let Some(hub) = &self.hub {
            hub.set_focus(None);
        }
        self.placeholder(window, cx);
        self.load_history(cx);
        self.refresh(cx);
        self.follow_folder(window, cx);
    }

    pub fn show(&mut self, sid: String, window: &mut Window, cx: &mut Context<Self>) {
        let cwd = self.sessions.iter().find(|s| s.sid == sid).map(|s| s.cwd.clone()).unwrap_or_default();
        let draft = self.convos.entry(sid.clone()).or_insert_with(|| Convo::new(cwd)).draft.clone();
        self.swap_draft(draft, window, cx);
        self.index_draft = "".into();
        self.settings = None;
        self.assist = None;
        self.page = Page::Convo(sid.clone());
        self.find = None;
        self.btw_input.update(cx, |i, cx| i.set_value("", window, cx));
        self.fit_side(cx);
        self.changes = Changes::default();
        if self.side == Some(Side::Changes) {
            self.load_changes(cx);
        }
        self.follow_folder(window, cx);
        self.load_context(sid.clone(), cx);
        if let Some(hub) = &self.hub {
            hub.set_focus(Some(sid));
        }
        self.seen(cx);
        self.placeholder(window, cx);
    }

    /// The conversation on screen has been read.
    fn seen(&mut self, cx: &mut Context<Self>) {
        if let Page::Convo(sid) = &self.page {
            if let Some(c) = self.convos.get_mut(sid) {
                c.unread = false;
            }
        }
        self.refresh(cx);
    }

    pub fn open(&mut self, e: Entry, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(sid) = e.sid {
            let known = self.convos.contains_key(&sid);
            self.show(sid.clone(), window, cx);
            if let (false, Some(id)) = (known, e.cli_id) {
                self.load_transcript(sid, id, cx);
            }
            return;
        }
        let (Some(hub), Some(cli_id)) = (self.hub.clone(), e.cli_id) else { return };
        let opts = CreateOpts {
            cwd: e.cwd,
            model: None,
            permission_mode: None,
            mcp: None,
            resume: Some(cli_id.clone()),
            title: Some(e.title.to_string()),
            effort: None,
            advisor: None,
            worktree: None,
        };
        cx.spawn_in(window, async move |this, cx| {
            let made = rt::spawn(async move { hub.create_session(opts).await }).await;
            let _ = this.update_in(cx, |this, window, cx| match made {
                Ok(Ok(info)) => {
                    let sid = info.sid.clone();
                    this.sessions.retain(|s| s.sid != info.sid);
                    this.sessions.insert(0, info);
                    this.show(sid.clone(), window, cx);
                    this.load_transcript(sid, cli_id, cx);
                }
                Ok(Err(e)) => this.say(e, cx),
                Err(e) => this.say(e.to_string(), cx),
            });
        })
        .detach();
    }

    fn load_transcript(&mut self, sid: String, cli_id: String, cx: &mut Context<Self>) {
        let Some(cwd) = self.convos.get(&sid).map(|c| c.cwd.clone()) else { return };
        cx.spawn(async move |this, cx| {
            let key = sid.clone();
            let Ok((events, _)) = rt::spawn_blocking(move || history::load(&key, &cli_id, 600)).await else { return };
            let events = crate::convo::prepare(cwd, events).await;
            let _ = this.update(cx, |this, cx| {
                let Some(c) = this.convos.get_mut(&sid) else { return };
                // A message sent meanwhile stays at the end.
                let mut past = Convo::replay(c.cwd.clone(), events);
                let n = past.rows.len();
                past.artifacts.append(&mut c.artifacts);
                c.artifacts = past.artifacts;
                past.rows.append(&mut c.rows);
                c.rows = past.rows;
                c.list.splice(0..0, n);
                c.list.scroll_to_end();
                cx.notify();
            });
        })
        .detach();
    }

    // ---------- talking ----------

    pub fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value();
        let mut text = text.trim().to_string();
        if let Some(question) = crate::btw::typed(&text) {
            return self.btw_from_field(question, window, cx);
        }
        let files = self.files.remove(&self.page_key()).unwrap_or_default();
        if !files.is_empty() {
            let list = files.iter().map(|f| mention(f)).collect::<Vec<_>>().join(" ");
            text = if text.is_empty() { list } else { format!("{text}\n\n{list}") };
        }
        self.assist = None;
        match self.page.clone() {
            Page::Index if !text.is_empty() => self.start(text, window, cx),
            Page::Convo(sid) if !text.is_empty() => {
                self.input.update(cx, |i, cx| i.set_value("", window, cx));
                self.send(sid, text, cx);
            }
            _ => {}
        }
    }

    fn start(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        let loose = self.loose(&self.choice.cwd);
        self.free_hand(&self.choice.cwd.clone());
        let mut c = self.choice.clone();
        if loose {
            match chats::fresh(&self.dir.join("chats")) {
                Ok(dir) => (c.cwd, c.worktree) = (dir, false),
                Err(e) => return self.say(e, cx),
            }
        }
        if self.prefs.loose != loose {
            self.prefs.loose = loose;
            self.save_prefs();
        }
        self.input.update(cx, |i, cx| i.set_value("", window, cx));
        let Some(hub) = self.hub.clone() else {
            crate::demo::start(self, text, c.cwd, window, cx);
            return;
        };
        let opts = CreateOpts { cwd: c.cwd, model: c.model, permission_mode: Some(c.mode), mcp: None, resume: None, title: None, effort: c.effort, advisor: None, worktree: c.worktree.then(|| NewWorktree { base: None, hint: Some(text.clone()) }) };
        cx.spawn_in(window, async move |this, cx| {
            let made = rt::spawn(async move { hub.create_session(opts).await }).await;
            let _ = this.update_in(cx, |this, window, cx| match made {
                Ok(Ok(info)) => {
                    let sid = info.sid.clone();
                    this.sessions.retain(|s| s.sid != info.sid);
                    this.sessions.insert(0, info);
                    this.show(sid.clone(), window, cx);
                    this.send(sid, text, cx);
                }
                other => {
                    // Nothing typed is lost.
                    this.input.update(cx, |i, cx| i.set_value(text, window, cx));
                    let why = match other {
                        Ok(Err(e)) => e,
                        Err(e) => e.to_string(),
                        _ => String::new(),
                    };
                    this.say(why, cx);
                }
            });
        })
        .detach();
    }

    pub fn send(&mut self, sid: String, text: String, cx: &mut Context<Self>) {
        let id = uuid::Uuid::new_v4().to_string();
        let tells = self.hub.as_ref().is_none_or(|h| h.tells_reading());
        let waits = tells && self.convos.get(&sid).is_some_and(|c| c.started.is_some());
        // Claude keeps its tab until it is done with what it was doing.
        if let Some(cwd) = self.convos.get(&sid).filter(|c| c.started.is_none()).map(|c| c.cwd.clone()) {
            self.free_hand(&cwd);
        }
        if let Some(c) = self.convos.get_mut(&sid) {
            if waits {
                c.hold(id.clone(), text.clone().into());
            } else {
                c.push(Row::User(text.clone().into()));
            }
            c.started.get_or_insert_with(Instant::now);
            c.list.set_follow_mode(FollowMode::Tail);
            c.list.scroll_to_end();
        }
        cx.notify();
        let Some(hub) = self.hub.clone() else {
            if !waits {
                crate::demo::reply(sid, cx);
            }
            return;
        };
        hub.expect(&sid, &id);
        cx.spawn(async move |this, cx| {
            let (key, mark) = (sid.clone(), id.clone());
            if let Ok(Err(e)) = rt::spawn(async move { hub.send(&key, &mark, text).await }).await {
                let _ = this.update(cx, |this, cx| {
                    if let Some(c) = this.convos.get_mut(&sid) {
                        if let Some(text) = c.drop_waiting(&id) {
                            c.push(Row::User(text));
                        }
                        c.started = None;
                        c.push(Row::Error(e.into()));
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Takes back a message Claude hasn't read. It returns to the field once the CLI confirms.
    pub fn withdraw(&mut self, sid: &str, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hub) = self.hub.clone() else { return self.give_back(sid, Some(&id), window, cx) };
        let sid = sid.to_string();
        rt::spawn(async move { hub.withdraw(&sid, &id).await });
    }

    /// Unread messages go back where they were typed: one of them, or all when Claude stopped for good.
    fn give_back(&mut self, sid: &str, id: Option<&str>, window: &mut Window, cx: &mut Context<Self>) {
        let here = self.page == Page::Convo(sid.to_string());
        let Some(c) = self.convos.get_mut(sid) else { return };
        let ids: Vec<String> = c.waiting.iter().map(|(i, _)| i.clone()).filter(|i| id.is_none_or(|id| id == i)).collect();
        let mut words: Vec<String> = ids.iter().filter_map(|i| c.drop_waiting(i)).map(|t| t.to_string()).collect();
        if words.is_empty() {
            return;
        }
        let typed = if here { self.input.read(cx).value() } else { c.draft.clone() };
        if !typed.trim().is_empty() {
            words.push(typed.to_string());
        }
        let text = words.join("\n\n");
        if here {
            self.input.update(cx, |i, cx| i.set_value(text, window, cx));
        } else {
            c.draft = text.into();
        }
        cx.notify();
    }

    pub fn stop(&mut self, cx: &mut Context<Self>) {
        let (Page::Convo(sid), Some(hub)) = (self.page.clone(), self.hub.clone()) else { return };
        if let Some(c) = self.convos.get_mut(&sid).filter(|c| c.started.is_some()) {
            c.stopped = true;
        }
        rt::spawn(async move { hub.interrupt(&sid).await });
        cx.notify();
    }

    pub fn answer(&mut self, decision: &'static str, cx: &mut Context<Self>) {
        let Page::Convo(sid) = self.page.clone() else { return };
        let Some(c) = self.convos.get_mut(&sid) else { return };
        let Some(p) = c.perms.first().cloned() else { return };
        let answers = (decision != "deny" && p.tool == "AskUserQuestion").then(|| {
            let map: serde_json::Map<String, serde_json::Value> =
                questions(&p.tool, &p.input).into_iter().zip(&p.picked).map(|(q, a)| (q.text, a.join(", ").into())).collect();
            serde_json::Value::Object(map)
        });
        if answers.is_some() && p.picked.iter().any(Vec::is_empty) {
            return;
        }
        let Some(hub) = self.hub.clone() else {
            crate::demo::answered(self, sid, cx);
            return;
        };
        cx.spawn(async move |this, cx| {
            if let Ok(Err(e)) = rt::spawn(async move { hub.respond_permission(&sid, &p.id, decision, None, answers).await }).await {
                let _ = this.update(cx, |this, cx| this.say(e, cx));
            }
        })
        .detach();
    }

    pub fn pick(&mut self, question: usize, label: String, multi: bool, cx: &mut Context<Self>) {
        let Some(p) = self.perm_mut() else { return };
        let picked = &mut p.picked[question];
        if picked.contains(&label) {
            picked.retain(|l| *l != label);
        } else {
            if !multi {
                picked.clear();
            }
            picked.push(label);
        }
        cx.notify();
    }

    fn perm_mut(&mut self) -> Option<&mut Perm> {
        let Page::Convo(sid) = &self.page else { return None };
        self.convos.get_mut(sid)?.perms.first_mut()
    }

    // ---------- engine events ----------

    pub fn cwd_of(&self, ev: &UiEvent) -> Option<String> {
        let (UiEvent::Assistant { sid, .. } | UiEvent::Agent { sid, .. }) = ev else { return None };
        self.convos.get(sid).map(|c| c.cwd.clone())
    }

    pub fn on_event(&mut self, ev: UiEvent, window: &mut Window, cx: &mut Context<Self>) {
        let sid = match &ev {
            UiEvent::SessionUpdate { session } => {
                let before = match self.sessions.iter_mut().find(|s| s.sid == session.sid) {
                    Some(s) => std::mem::replace(s, session.clone()).state,
                    None => {
                        self.sessions.insert(0, session.clone());
                        session.state.clone()
                    }
                };
                // Only the end of a turn counts: a session waking up for a message is not busy yet.
                if let Some(c) = self.convos.get_mut(&session.sid) {
                    match (before == "busy", session.state == "busy") {
                        (true, false) => c.started = None,
                        (_, true) => drop(c.started.get_or_insert_with(Instant::now)),
                        _ => {}
                    }
                    if !matches!(session.state.as_str(), "busy" | "ready") {
                        c.lose_agents();
                    }
                }
                if session.state != "busy" && self.hub.as_ref().is_some_and(|h| !h.expects(&session.sid)) {
                    let sid = session.sid.clone();
                    self.give_back(&sid, None, window, cx);
                }
                self.refresh(cx);
                return;
            }
            UiEvent::SessionRemoved { sid } => {
                self.sessions.retain(|s| s.sid != *sid);
                self.convos.remove(sid);
                self.btw.remove(sid);
                if self.page == Page::Convo(sid.clone()) {
                    self.go_index(window, cx);
                }
                self.refresh(cx);
                return;
            }
            UiEvent::Ask { .. } => return self.serve(ev, window, cx),
            UiEvent::Simulator { udid, state, message } => return self.on_screen_event(udid.clone(), state.clone(), message.clone(), cx),
            UiEvent::Update { state } => {
                self.release = state.clone();
                return cx.notify();
            }
            UiEvent::CliUpdate { state } => {
                self.cli = state.clone();
                return cx.notify();
            }
            UiEvent::Awake { on } => {
                self.awake = *on;
                return cx.notify();
            }
            UiEvent::Worktrees { .. } => {
                if self.settings == Some(Tab::Archives) {
                    self.load_trees(cx);
                }
                return;
            }
            UiEvent::Server { .. } | UiEvent::ServerLog { .. } | UiEvent::Browser { .. } | UiEvent::BrowserTitle { .. } | UiEvent::BrowserGo { .. } => {
                self.on_pane_event(ev, window, cx);
                return;
            }
            UiEvent::Dropped { sid, id } => return self.give_back(sid, Some(id), window, cx),
            UiEvent::RateLimit { windows: Some(w), .. } => {
                self.prefs.limits = w.as_object().into_iter().flatten().filter_map(|(k, v)| Some((k.clone(), v["utilization"].as_f64()?, v["resetsAt"].as_i64().or_else(|| v["resetsAt"].as_f64().map(|f| f as i64)).unwrap_or(0)))).collect();
                self.save_prefs();
                cx.notify();
                return;
            }
            UiEvent::Notice { sid: None, text, .. } => {
                self.say(text.clone(), cx);
                return;
            }
            UiEvent::Delta { sid, .. }
            | UiEvent::Assistant { sid, .. }
            | UiEvent::ToolResult { sid, .. }
            | UiEvent::Agent { sid, .. }
            | UiEvent::User { sid, .. }
            | UiEvent::Taken { sid, .. }
            | UiEvent::Permission { sid, .. }
            | UiEvent::PermissionDone { sid, .. }
            | UiEvent::Result { sid, .. }
            | UiEvent::Notice { sid: Some(sid), .. } => sid.clone(),
            _ => return,
        };
        if matches!(ev, UiEvent::Result { .. }) {
            self.load_context(sid.clone(), cx);
            self.hands_off.remove(&sid);
            self.reread_doc(window, cx);
        }
        let yours = matches!(ev, UiEvent::Permission { .. } | UiEvent::Result { .. });
        let away = self.page != Page::Convo(sid.clone()) || !window.is_window_active();
        if let Some(c) = self.convos.get_mut(&sid) {
            if yours && away {
                c.unread = true;
            }
            c.apply(ev);
        }
        if yours && !window.is_window_active() {
            window.request_attention();
        }
        if yours {
            self.refresh(cx);
            if self.side == Some(Side::Changes) {
                self.load_changes(cx);
            }
        }
        cx.notify();
    }

    pub fn say(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        let text = text.into();
        self.notice = Some(text.clone());
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_secs(6)).await;
            let _ = this.update(cx, |this, cx| {
                if this.notice.as_ref() == Some(&text) {
                    this.notice = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    // ---------- changes ----------

    pub fn load_changes(&mut self, cx: &mut Context<Self>) {
        let cwd = self.cwd();
        if self.hub.is_none() {
            crate::demo::changes(self, cx);
            return;
        }
        cx.spawn(async move |this, cx| {
            let status = rt::spawn(async move { git::status(shellenv::path().await, &cwd).await }).await;
            let _ = this.update(cx, |this, cx| {
                match status {
                    Ok(Ok(s)) => {
                        let first = s.files.first().map(|f| f.path.clone());
                        let ch = &mut this.changes;
                        let open = ch.open.clone().filter(|o| s.files.iter().any(|f| f.path == *o)).or(first);
                        ch.status = Some(s);
                        match open {
                            Some(path) => this.open_diff(path, cx),
                            None => ch.lines = Rc::default(),
                        }
                    }
                    Ok(Err(e)) => this.say(e, cx),
                    Err(e) => this.say(e.to_string(), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The file goes to the Trash before its last version comes back.
    pub fn ask_discard(&mut self, path: String, at: Point<Pixels>, cx: &mut Context<Self>) {
        let name = path.rsplit('/').next().unwrap_or(&path).to_string();
        let items = vec![
            note(tr("The current version goes to the Trash", "La version actuelle va dans la Corbeille"), "").icon("info"),
            item(format!("{} {name}", tr("Undo the changes of", "Annuler les changements de")), "", move |s, _, cx| {
                let (cwd, path) = (s.cwd(), path.clone());
                cx.spawn(async move |this, cx| {
                    let done = rt::spawn(async move { git::discard(crate::engine::shellenv::path().await, &cwd, &path, crate::engine::history::to_trash).await }).await;
                    let _ = this.update(cx, |s, cx| {
                        if let Ok(Err(e)) = done {
                            s.say(e, cx);
                        }
                        s.load_changes(cx);
                    });
                })
                .detach();
            })
            .icon("undo")
            .section(" "),
        ];
        self.menu_left = None;
        self.open_menu("discard", items, cx);
        if let Some(m) = &mut self.menu {
            m.at = Some(at);
        }
    }

    pub fn open_diff(&mut self, path: String, cx: &mut Context<Self>) {
        let cwd = self.cwd();
        self.changes.open = Some(path.clone());
        cx.notify();
        if self.hub.is_none() {
            return;
        }
        cx.spawn(async move |this, cx| {
            let asked = path.clone();
            let Ok(Ok(diff)) = rt::spawn(async move { git::diff(shellenv::path().await, &cwd, &asked).await }).await else { return };
            let _ = this.update(cx, |this, cx| {
                let ch = &mut this.changes;
                if ch.open.as_ref() == Some(&path) {
                    ch.lines = Rc::new(diff_lines(&diff.text));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    // ---------- keyboard ----------

    fn key(&mut self, k: &Keystroke, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let cmd = k.modifiers.platform;
        let shift = k.modifiers.shift;
        let key = k.key.as_str();
        if self.preview.is_some() {
            match (cmd, key) {
                (false, "escape" | "space" | "enter") | (true, "w") => self.close_preview(cx),
                (false, "left" | "up") => self.turn_preview(-1, cx),
                (false, "right" | "down") => self.turn_preview(1, cx),
                // ⌘Q and the like still work; the field below gets nothing.
                _ => return !cmd,
            }
            return true;
        }
        if let Some(p) = &self.picker {
            let n = self.picked_items(cx).len();
            let at = p.cursor;
            match (cmd, key) {
                (false, "escape") | (true, "k") => self.close_picker(window, cx),
                (false, "down") => self.move_picker((at + 1).min(n.saturating_sub(1)), cx),
                (false, "up") => self.move_picker(at.saturating_sub(1), cx),
                (false, "enter") => {
                    if let Some(i) = self.picked_items(cx).get(at).cloned() {
                        self.close_picker(window, cx);
                        (i.run)(self, window, cx);
                    }
                }
                _ => return false,
            }
            return true;
        }
        if let Some(m) = &self.menu {
            match (cmd, key) {
                (false, "escape") => self.menu = None,
                (false, "down") => self.move_menu(1, cx),
                (false, "up") => self.move_menu(-1, cx),
                (false, "enter") => {
                    if let Some(i) = m.cursor {
                        self.run_menu(i, window, cx);
                    }
                }
                (false, d) if d.len() == 1 && matches!(d.as_bytes()[0], b'1'..=b'9') => self.run_menu((d.as_bytes()[0] - b'1') as usize, window, cx),
                _ => {
                    self.menu = None;
                    cx.notify();
                    return false;
                }
            }
            cx.notify();
            return true;
        }
        if !cmd && !shift && self.assist_key(key, window, cx) {
            return true;
        }
        if !cmd && self.sim.focus.is_focused(window) && self.sim_key(k, cx) {
            return true;
        }
        if !cmd && key == "escape" && self.addressing {
            self.leave_address(window, cx);
            return true;
        }
        let asked = self.perm_mut().is_some();
        let writing = self.input.focus_handle(cx).is_focused(window);
        match (cmd, shift, key) {
            (true, false, "v") if writing => return self.paste_files(cx),
            (true, true, "i") => self.open_menu("model", self.model_items(false), cx),
            (true, true, "e") => self.open_menu("effort", self.effort_items(false), cx),
            (true, true, "m") => self.open_menu("mode", self.mode_items(false), cx),
            (true, false, "t") if self.side == Some(Side::Browser) && self.settings.is_none() => self.new_tab(window, cx),
            (true, false, "w") if self.side == Some(Side::Browser) && self.settings.is_none() => self.close_tab(None, window, cx),
            (true, false, "t") if self.side == Some(Side::Terminal) && self.settings.is_none() => self.new_term(window, cx),
            (true, false, "w") if self.side == Some(Side::Terminal) && self.settings.is_none() => self.close_term(window, cx),
            (true, true, "t") => self.toggle_side(Side::Terminal, window, cx),
            (true, true, "b") => self.toggle_side(Side::Browser, window, cx),
            (true, true, "f") => self.toggle_side(Side::Files, window, cx),
            (true, true, "s") => self.toggle_side(Side::Phone, window, cx),
            (true, true, "a") => self.toggle_side(Side::Agents, window, cx),
            (true, false, "f") if matches!(self.page, Page::Convo(_)) && self.settings.is_none() => self.toggle_find(window, cx),
            (true, false, ";") if self.settings.is_none() => self.toggle_btw(window, cx),
            (true, false, "s") if self.doc.dirty => self.save_doc(false, cx),
            (true, false, "k") => self.palette(window, cx),
            (true, false, "n") => {
                self.go_index(window, cx);
                self.input.update(cx, |i, cx| i.set_value("", window, cx));
                self.refresh(cx);
            }
            (true, true, "n") => self.start_chat(window, cx),
            (true, false, "o") => self.other_folder(window, cx),
            (true, false, "d") => self.toggle_side(Side::Changes, window, cx),
            (true, false, "b") => self.toggle_sidebar(cx),
            (true, false, ",") => self.toggle_settings(cx),
            (true, false, ".") => self.stop(cx),
            (true, false, "[") => self.go_index(window, cx),
            (true, _, "enter") if self.in_btw(window, cx) => self.submit_btw(window, cx),
            // With ⌘: a request can come while typing, and a plain Enter must never approve it.
            (true, false, "enter") if asked => self.answer("allow", cx),
            (true, true, "enter") if asked => self.answer("always", cx),
            (true, false, "backspace") if asked && !self.in_btw(window, cx) => self.answer("deny", cx),
            (true, false, d) if d.len() == 1 && matches!(d.as_bytes()[0], b'1'..=b'9') => {
                let i = (d.as_bytes()[0] - b'1') as usize;
                if let Some(e) = self.listed().get(i).cloned() {
                    self.open(e, window, cx);
                }
            }
            (false, false, "escape") if self.settings.is_some() => self.toggle_settings(cx),
            (false, false, "escape") if self.find.is_some() => self.toggle_find(window, cx),
            (false, false, "escape") if self.close_btw(window, cx) => {}
            (false, false, "escape") if self.side.is_some() => self.close_side(cx),
            (false, false, "escape") if self.page != Page::Index => self.go_index(window, cx),
            _ => return false,
        }
        true
    }

    // ---------- the list that does everything else ----------

    pub fn picked_items(&self, cx: &App) -> Vec<Item> {
        let Some(p) = &self.picker else { return vec![] };
        let q = self.picker_input.read(cx).value();
        p.items.iter().filter(|i| matches(&q, &format!("{} {}", i.label, i.hint))).cloned().collect()
    }

    fn move_picker(&mut self, to: usize, cx: &mut Context<Self>) {
        if let Some(p) = &mut self.picker {
            p.cursor = to;
            p.scroll.scroll_to_item(to);
        }
        cx.notify();
    }

    pub fn close_picker(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.picker = None;
        self.input.update(cx, |i, cx| i.focus(window, cx));
        cx.notify();
    }

    pub fn open_picker(&mut self, hint: &'static str, items: Vec<Item>, window: &mut Window, cx: &mut Context<Self>) {
        self.picker = Some(Picker { items, cursor: 0, scroll: ScrollHandle::new() });
        self.picker_input.update(cx, |i, cx| {
            i.set_value("", window, cx);
            i.set_placeholder(hint, window, cx);
            i.focus(window, cx);
        });
        cx.notify();
    }

    pub fn palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut items = vec![];
        if let Page::Convo(sid) = self.page.clone() {
            let here = tr("This conversation", "Cette conversation");
            items.push(item(tr("Find in the conversation", "Chercher dans la conversation"), "⌘F", |s, w, cx| s.toggle_find(w, cx)).icon("search").section(here));
            if self.convos.get(&sid).is_some_and(|c| c.started.is_some()) {
                items.push(item(tr("Stop Claude", "Arrêter Claude"), "⌘.", |s, _, cx| s.stop(cx)).icon("circle-stop").section(here));
            }
            if let Some(e) = self.entries.iter().find(|e| e.sid.as_ref() == Some(&sid)) {
                items.extend(self.entry_items(e).into_iter().map(|i| i.section(here)));
            }
        }
        let go = tr("Actions", "Actions");
        items.push(item(tr("New conversation", "Nouvelle conversation"), "⌘N", |s, w, cx| s.go_index(w, cx)).icon("square-pen").section(go));
        items.push(item(tr("New conversation without a project", "Nouvelle conversation sans projet"), "⇧⌘N", |s, w, cx| s.start_chat(w, cx)).icon("message-square").section(go));
        items.push(item(tr("Choose a folder", "Choisir un dossier"), "⌘O", |s, w, cx| s.other_folder(w, cx)).icon("folder").section(go));
        items.push(item(tr("Settings", "Réglages"), "⌘,", |s, _, cx| s.toggle_settings(cx)).icon("settings-2").section(go));
        for side in self.sides() {
            items.push(item(side.name(), side.keys(), move |s, w, cx| s.toggle_side(side, w, cx)).icon(side.icon()).section(go));
        }
        items.push(item(tr("Show or hide the sidebar", "Afficher ou masquer la barre latérale"), "⌘B", |s, _, cx| s.toggle_sidebar(cx)).icon("panel-left").section(go));
        let mut recent = self.entries.clone();
        recent.sort_by_key(|e| Reverse(e.when));
        for e in recent {
            items.push(item(e.title.clone(), project(&e.cwd), move |s, w, cx| s.open(e.clone(), w, cx)).icon("message-square").section(tr("Conversations", "Conversations")));
        }
        self.open_picker(tr("Search everything", "Tout chercher"), items, window, cx);
    }

    fn archive(&mut self, cli_id: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hub) = self.hub.clone() else { return };
        cx.spawn_in(window, async move |this, cx| {
            let id = cli_id.clone();
            let done = rt::spawn(async move { hub.set_archived(&id, true).await.map(|_| ()) }).await;
            let _ = this.update_in(cx, |this, window, cx| match done {
                Ok(Ok(())) => {
                    let here = matches!(&this.page, Page::Convo(sid) if this.sessions.iter().any(|s| s.sid == *sid && s.cli_id.as_ref() == Some(&cli_id)));
                    if here { this.go_index(window, cx) } else { this.load_history(cx) }
                }
                Ok(Err(e)) => this.say(e, cx),
                Err(e) => this.say(e.to_string(), cx),
            });
        })
        .detach();
    }

    // ---------- menus ----------

    pub fn open_menu(&mut self, id: &'static str, items: Vec<Item>, cx: &mut Context<Self>) {
        if self.menu_left.take().is_some_and(|(left, at)| left == id && at.elapsed() < Duration::from_millis(400)) {
            return;
        }
        let cursor = items.iter().position(|i| i.on);
        self.menu = Some(Menu { id, at: None, items, cursor });
        self.assist = None;
        cx.notify();
    }

    pub fn leave_menu(&mut self, cx: &mut Context<Self>) {
        if let Some(m) = self.menu.take() {
            self.menu_left = Some((m.id, Instant::now()));
            cx.notify();
        }
    }

    /// Walks over what is only there to be read.
    fn move_menu(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(m) = &mut self.menu else { return };
        let n = m.items.len() as isize;
        let mut at = m.cursor.map_or(if by > 0 { -1 } else { n }, |c| c as isize);
        for _ in 0..n {
            at = (at + by).rem_euclid(n);
            if !m.items[at as usize].note {
                m.cursor = Some(at as usize);
                break;
            }
        }
        cx.notify();
    }

    pub fn run_menu(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(it) = self.menu.as_ref().and_then(|m| m.items.get(i)).filter(|i| !i.note).cloned() else { return };
        self.menu = None;
        (it.run)(self, window, cx);
        cx.notify();
    }

    /// What can be done with a conversation.
    pub fn entry_items(&self, e: &Entry) -> Vec<Item> {
        let mut items = vec![];
        if let Some(id) = e.cli_id.clone() {
            let pinned = self.prefs.pinned.contains(&id);
            items.push(
                item(if pinned { tr("Unpin", "Désépingler") } else { tr("Pin", "Épingler") }, "", move |s, _, cx| {
                    if !s.prefs.pinned.remove(&id) {
                        s.prefs.pinned.insert(id.clone());
                    }
                    s.save_prefs();
                    s.refresh(cx);
                })
                .icon("pin"),
            );
        }
        let (start, finder) = (e.cwd.split("/.claude/worktrees/").next().unwrap_or(&e.cwd).to_string(), e.cwd.clone());
        if !chats::loose(&start) {
            items.push(item(tr("New conversation in this project", "Nouvelle conversation dans ce projet"), "", move |s, w, cx| s.start_in(start.clone(), w, cx)).icon("square-pen"));
        }
        items.push(item(tr("Show in Finder", "Afficher dans le Finder"), "", move |_, _, _| drop(std::process::Command::new("/usr/bin/open").arg(&finder).spawn())).icon("folder-open"));
        if let Some(id) = e.cli_id.clone() {
            items.push(item(tr("Archive", "Archiver"), "", move |s, w, cx| s.archive(id.clone(), w, cx)).icon("archive"));
        }
        items
    }

    pub fn start_in(&mut self, cwd: String, window: &mut Window, cx: &mut Context<Self>) {
        self.go_index(window, cx);
        self.choice.cwd = cwd;
        self.fit_side(cx);
        self.placeholder(window, cx);
        self.follow_folder(window, cx);
        cx.notify();
    }

    pub fn other_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions { files: false, directories: true, multiple: false, prompt: None });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(p) = paths.first() {
                    this.start_in(p.display().to_string(), window, cx);
                }
            });
        })
        .detach();
    }

    pub fn folder_items(&self) -> Vec<Item> {
        let mut dirs: Vec<String> = self.hub.as_ref().map(|h| h.settings.lock().unwrap().recent_dirs.clone()).unwrap_or_default();
        for e in &self.entries {
            if !e.cwd.contains("/.claude/worktrees/") && !dirs.contains(&e.cwd) {
                dirs.push(e.cwd.clone());
            }
        }
        dirs.retain(|d| !self.loose(d));
        dirs.truncate(9);
        let mut items = vec![item(tr("No project", "Sans projet"), "⇧⌘N", |s, w, cx| s.start_chat(w, cx)).icon("message-square").on(self.loose(&self.choice.cwd))];
        let folders = dirs.into_iter().map(|d| item(project(&d), "", { let d = d.clone(); move |s: &mut Shell, w: &mut Window, cx: &mut Context<Shell>| s.start_in(d.clone(), w, cx) }).icon("folder").on(d == self.choice.cwd).section(tr("Projects", "Projets")));
        items.extend(folders);
        items.push(item(tr("Another folder…", "Un autre dossier…"), "⌘O", |s, w, cx| s.other_folder(w, cx)).icon("folder-plus").section(" "));
        items
    }

    /// "opus" is whatever version the CLI makes of it.
    pub fn model_label(&self, model: &str) -> String {
        self.models.iter().find(|(id, _)| id == model).map_or_else(|| model_name(model), |(_, name)| name.clone())
    }

    /// `default`: what new conversations start with, saved in the settings.
    pub fn model_items(&self, default: bool) -> Vec<Item> {
        let mut models = self.models.clone();
        if models.is_empty() {
            models = ["opus", "sonnet", "haiku"].map(|m| (m.to_string(), model_name(m))).to_vec();
        }
        let now = self.in_use(default).0.map(|m| self.model_label(&m));
        // The CLI lists some twice, by name and by version.
        let mut names = HashSet::new();
        models.retain(|(_, name)| names.insert(name.clone()));
        // The latest of each family first, the older versions below.
        let mut families = HashSet::new();
        let (mut latest, older): (Vec<_>, Vec<_>) = models.into_iter().partition(|(_, name)| families.insert(name.split(' ').next().unwrap_or(name).to_string()));
        let fresh = latest.len();
        latest.extend(older);
        latest
            .into_iter()
            .enumerate()
            .map(|(i, (id, name))| {
                let on = now.as_ref() == Some(&name) || (now.is_none() && id == "default");
                item(name, "", move |s, _, cx| {
                    let model = Some(id.clone()).filter(|m| m != "default");
                    match (default, s.page.clone(), s.hub.clone()) {
                        (true, _, _) => {
                            s.choice.model = model.clone();
                            s.set(cx, |c| c.default_model = model);
                        }
                        (_, Page::Convo(sid), Some(hub)) => drop(rt::spawn(async move { hub.set_model(&sid, model).await })),
                        _ => s.choice.model = model,
                    }
                    cx.notify();
                })
                .section(if i < fresh { "" } else { " " })
                .on(on)
            })
            .collect()
    }

    pub fn effort_items(&self, default: bool) -> Vec<Item> {
        let now = self.in_use(default).1;
        ["low", "medium", "high", "xhigh", "max"]
            .map(|id| {
                item(effort_name(id), "", move |s, _, cx| {
                    match (default, s.page.clone(), s.hub.clone()) {
                        (true, _, _) => {
                            s.choice.effort = Some(id.into());
                            s.set(cx, |c| c.default_effort = Some(id.into()));
                        }
                        (_, Page::Convo(sid), Some(hub)) => drop(rt::spawn(async move { hub.set_effort(&sid, Some(id.into())).await })),
                        _ => s.choice.effort = Some(id.into()),
                    }
                    cx.notify();
                })
                .on(now.as_deref() == Some(id))
            })
            .to_vec()
    }

    pub fn mode_items(&self, default: bool) -> Vec<Item> {
        let now = self.in_use(default).2;
        ["default", "acceptEdits", "plan", "auto", "bypassPermissions"]
            .map(|id| {
                item(mode_name(id), "", move |s, _, cx| {
                    match (default, s.page.clone(), s.hub.clone()) {
                        (true, _, _) => {
                            s.choice.mode = id.into();
                            s.set(cx, |c| c.default_permission_mode = id.into());
                        }
                        (_, Page::Convo(sid), Some(hub)) => drop(rt::spawn(async move { hub.set_permission_mode(&sid, id.into()).await })),
                        _ => s.choice.mode = id.into(),
                    }
                    cx.notify();
                })
                .icon(mode_icon(id))
                .on(now == id)
            })
            .to_vec()
    }

    /// Model, effort and permissions: of the conversation, else of the next one.
    pub fn in_use(&self, default: bool) -> (Option<String>, Option<String>, String) {
        let c = &self.choice;
        let live = match &self.page {
            Page::Convo(sid) if !default => self.sessions.iter().find(|s| s.sid == *sid),
            _ => None,
        };
        match live {
            Some(s) => (s.model.clone().or(c.model.clone()), s.effort.clone().or(c.effort.clone()), s.permission_mode.clone()),
            None => (c.model.clone(), c.effort.clone(), c.mode.clone()),
        }
    }

    pub fn plus_items(&self, cx: &mut Context<Self>) -> Vec<Item> {
        let mut items = vec![
            item(tr("Add files or photos", "Ajouter des fichiers ou des photos"), "", |s, w, cx| s.pick_files(w, cx)).icon("paperclip"),
            item(tr("Mention a file", "Mentionner un fichier"), "@", |s, w, cx| s.type_in("@", w, cx)).icon("at-sign"),
            item(tr("Commands and skills", "Commandes et skills"), "/", |s, w, cx| s.type_in("/", w, cx)).icon("terminal"),
        ];
        if self.page != Page::Index {
            items.push(item(tr("Side question", "Question en aparté"), "⌘;", |s, w, cx| s.toggle_btw(w, cx)).icon("message-circle-question-mark"));
        }
        if self.page == Page::Index && self.branch(&self.choice.cwd, cx).is_some() {
            items.push(item(tr("Work in a separate copy", "Travailler dans une copie à part"), "worktree", |s, _, _| s.choice.worktree = !s.choice.worktree).icon("git-branch").section(" ").on(self.choice.worktree));
        }
        items
    }

    /// Memory is only measured when it is looked at.
    pub fn measure(&mut self, cx: &mut Context<Self>) {
        let Some(hub) = self.hub.clone() else { return };
        let meter = self.meter.clone();
        cx.spawn(async move |this, cx| {
            let Ok(seen) = rt::spawn_blocking(move || meter.snapshot(&hub.live_pids())).await else { return };
            let _ = this.update(cx, |s, cx| {
                s.metrics = seen;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn load_context(&mut self, sid: String, cx: &mut Context<Self>) {
        let Some(hub) = self.hub.clone() else { return };
        cx.spawn(async move |this, cx| {
            let key = sid.clone();
            let Ok(Ok(Some(v))) = rt::spawn(async move { hub.request(&key, serde_json::json!({ "subtype": "get_context_usage" })).await }).await else { return };
            let (Some(used), Some(max)) = (v["totalTokens"].as_u64(), v["maxTokens"].as_u64()) else { return };
            let _ = this.update(cx, |this, cx| {
                this.context.insert(sid, (used, max.max(1)));
                cx.notify();
            });
        })
        .detach();
    }

    // ---------- files, @ and / ----------

    pub fn attach(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        let files = self.files.entry(self.page_key()).or_default();
        for p in crate::engine::pasted::mark_dirs(paths) {
            if !files.contains(&p) {
                files.push(p);
            }
        }
        cx.notify();
    }

    fn pick_files(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions { files: true, directories: true, multiple: true, prompt: None });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else { return };
            let _ = this.update(cx, |this, cx| this.attach(paths.iter().map(|p| p.display().to_string()).collect(), cx));
        })
        .detach();
    }

    /// A picture or files from the clipboard. Text is left to the field.
    fn paste_files(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(clip) = cx.read_from_clipboard() else { return false };
        let mut paths = vec![];
        for e in clip.entries() {
            match e {
                ClipboardEntry::ExternalPaths(p) => paths.extend(p.paths().iter().map(|p| p.display().to_string())),
                ClipboardEntry::String(_) => return false,
                ClipboardEntry::Image(image) => {
                    let dir = dirs::cache_dir().unwrap_or_else(std::env::temp_dir).join("dev.betterharness.native/pasted");
                    match crate::engine::pasted::save(&dir, &format!("image.{}", image.format.extension()), &image.bytes) {
                        Ok(p) => paths.push(p.display().to_string()),
                        Err(e) => self.say(e, cx),
                    }
                }
            }
        }
        let some = !paths.is_empty();
        if some {
            self.attach(paths, cx);
        }
        some
    }

    pub fn write(&mut self, text: String, cursor: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |i, cx| {
            i.set_value(text, window, cx);
            let at = i.text().offset_to_position(cursor);
            i.set_cursor_position(at, window, cx);
            i.focus(window, cx);
        });
        self.look_for_mention(cx);
    }

    fn type_in(&mut self, what: &str, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value();
        // A command only counts at the very start.
        let (text, at) = match what {
            "/" => (format!("/{text}"), 1),
            _ => {
                let gap = if text.is_empty() || text.ends_with(char::is_whitespace) { "" } else { " " };
                let t = format!("{text}{gap}{what}");
                let n = t.len();
                (t, n)
            }
        };
        self.write(text, at, window, cx);
    }

    pub fn look_for_mention(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        self.assist_asked += 1;
        let (text, at) = { let i = self.input.read(cx); (i.value(), i.cursor()) };
        let Some((start, sign)) = trigger(&text, at) else {
            self.assist = None;
            return;
        };
        // Not a command of the CLI: the app asks it itself.
        let aside = sign == '/' && self.page != Page::Index && matches(&text[start + 1..at], crate::btw::COMMAND);
        let (asked, query, cwd, hub) = (self.assist_asked, text[start + 1..at].to_string(), self.cwd(), self.hub.clone());
        cx.spawn(async move |this, cx| {
            let mut items = match (hub, sign) {
                (None, _) => crate::demo::mentions(sign, &query),
                (_, '@') => {
                    cx.background_executor().timer(Duration::from_millis(60)).await;
                    if !this.read_with(cx, |s, _| s.assist_asked == asked).unwrap_or(false) {
                        return;
                    }
                    let found = rt::spawn_blocking(move || crate::engine::mentions::search(&cwd, &query, false)).await.unwrap_or_default();
                    found.into_iter().map(|p| { let (dir, name) = p.trim_end_matches('/').rsplit_once('/').unwrap_or(("", p.trim_end_matches('/'))); (p.clone(), if p.ends_with('/') { format!("{name}/") } else { name.to_string() }, dir.to_string()) }).collect()
                }
                (Some(hub), _) => {
                    let Ok(Ok(list)) = rt::spawn(async move { hub.commands(&cwd).await }).await else { return };
                    list.as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|c| Some((c["name"].as_str()?.to_string(), c["description"].as_str().unwrap_or("").to_string())))
                        .filter(|(name, _)| matches(&query, name))
                        .map(|(name, about)| (name.clone(), format!("/{name}"), about))
                        .collect()
                }
            };
            if aside && !items.iter().any(|(name, _, _)| name == crate::btw::COMMAND) {
                items.insert(0, (crate::btw::COMMAND.into(), format!("/{}", crate::btw::COMMAND), tr("Ask on the side, without stopping Claude", "Demander en aparté, sans arrêter Claude").into()));
            }
            let _ = this.update(cx, |this, cx| {
                if this.assist_asked == asked {
                    this.assist = (!items.is_empty()).then(|| Assist { start, sign, items, cursor: 0, scroll: ScrollHandle::new() });
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn accept(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(a) = self.assist.take() else { return };
        let Some((value, _, _)) = a.items.get(i) else { return };
        let (text, at) = { let i = self.input.read(cx); (i.value(), i.cursor()) };
        let word = match a.sign {
            '@' => mention(value),
            _ => format!("/{value}"),
        };
        // A folder stays open to go further in.
        let end = if value.ends_with('/') && !word.ends_with('"') { "" } else { " " };
        let head = format!("{}{word}{end}", &text[..a.start]);
        let n = head.len();
        self.write(head + &text[at..], n, window, cx);
    }

    fn assist_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(a) = &mut self.assist else { return false };
        let n = a.items.len();
        match key {
            "down" => a.cursor = (a.cursor + 1) % n,
            "up" => a.cursor = (a.cursor + n - 1) % n,
            "enter" | "tab" => {
                let i = a.cursor;
                self.accept(i, window, cx);
                return true;
            }
            "escape" => {
                self.assist = None;
                cx.notify();
                return true;
            }
            _ => return false,
        }
        a.scroll.scroll_to_item(a.cursor);
        cx.notify();
        true
    }
}

/// What "@" and "/" suggest: value, label, detail.
pub struct Assist {
    start: usize,
    pub sign: char,
    pub items: Vec<(String, String, String)>,
    pub cursor: usize,
    pub scroll: ScrollHandle,
}

/// The "@" or "/" the caret is typing after, and where it is.
fn trigger(text: &str, at: usize) -> Option<(usize, char)> {
    let before = text.get(..at)?;
    let start = before.rfind(char::is_whitespace).map_or(0, |i| i + before[i..].chars().next().map_or(1, char::len_utf8));
    match before[start..].chars().next()? {
        '@' => Some((start, '@')),
        '/' if start == 0 => Some((0, '/')),
        _ => None,
    }
}

pub fn mention(path: &str) -> String {
    if path.contains(char::is_whitespace) { format!("@\"{path}\"") } else { format!("@{path}") }
}

/// The lines of a diff worth reading: git's own headers are left out.
pub fn diff_lines(text: &str) -> Vec<SharedString> {
    let mut body = false;
    text.lines()
        .filter(|l| {
            body |= l.starts_with("@@");
            body && !l.starts_with("\\ No newline")
        })
        .map(|l| l.replace('\t', "    ").into())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{diff_lines, matches, mention, model_name, project, trigger};

    #[test]
    fn mentions_start_a_word() {
        assert_eq!(trigger("lis @src/ma", 11), Some((4, '@')));
        assert_eq!(trigger("é @", 4), Some((3, '@')));
        assert_eq!(trigger("/com", 4), Some((0, '/')));
        assert_eq!(trigger("a /com", 6), None);
        assert_eq!(trigger("moi@site.fr", 11), None);
        assert_eq!(mention("a b.png"), "@\"a b.png\"");
    }


    #[test]
    fn names() {
        assert_eq!(model_name("claude-opus-5-6"), "Opus 5.6");
        assert_eq!(model_name("claude-haiku-5-5-20260101"), "Haiku 5.5");
        assert_eq!(model_name("opus[1m]"), "Opus");
        assert_eq!(project("/a/repo/.claude/worktrees/fix-1"), "repo");
        let mut names: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        assert!(super::place(&mut names, "a", "c") && names == ["b", "c", "a"]);
        assert!(super::place(&mut names, "a", "b") && names == ["a", "b", "c"]);
        assert!(!super::place(&mut names, "a", "a") && !super::place(&mut names, "z", "a"));
    }

    #[test]
    fn search_ignores_accents_and_order() {
        assert!(matches("reglage ecran", "Écran : réglages"));
        assert!(!matches("menu", "Réglages"));
    }

    #[test]
    fn diff_without_headers() {
        let lines = diff_lines("diff --git a/x b/x\n--- a/x\n+++ b/x\n@@ -1 +1 @@\n-a\n+b\n");
        assert_eq!(lines, ["@@ -1 +1 @@", "-a", "+b"]);
    }
}
