//! A conversation as the window shows it: rows built from the engine's events.

use crate::engine::events::{ArtifactRef, Block, UiEvent};
use crate::engine::files_tool::{self, Attachment};
use crate::engine::i18n::tr;
use crate::engine::next_step;
use gpui_kit::*;
use crate::engine::rt;
use std::time::{Duration, Instant};

pub struct Step {
    pub id: String,
    pub name: String,
    pub summary: String,
    pub input: String,
    pub result: Option<(String, bool)>,
    /// Steps of the subagent this one started.
    pub sub: usize,
    pub open: bool,
}

impl Step {
    fn new(b: Block) -> Option<Self> {
        let Block::Tool { id, name, summary, input } = b else { return None };
        Some(Self { id, name, summary, input, result: None, sub: 0, open: false })
    }

    /// The file it is about, for the ones a click can show.
    pub fn file(&self) -> Option<String> {
        matches!(self.name.as_str(), "Read" | "Edit" | "MultiEdit" | "Write" | "NotebookEdit").then(|| self.summary.clone())
    }
}

pub enum Row {
    User(SharedString),
    Text(SharedString),
    /// What Claude did on the way to its answer, one per turn: steps, thoughts and the notes it
    /// wrote in between. Folded once the turn is over, so that only the answer stays.
    Turn { rows: Vec<Row>, open: bool, took: Option<u64> },
    /// Steps in a row, inside a turn.
    Work { steps: Vec<Step>, thought: String },
    /// A page Claude published.
    Page(ArtifactRef),
    Files { files: Vec<Attachment>, size: SharedString, caption: SharedString },
    Next { recap: SharedString, ask: SharedString, buttons: Vec<(SharedString, SharedString)> },
    Error(SharedString),
}

#[derive(Clone)]
pub struct Perm {
    pub id: String,
    pub tool: String,
    pub description: Option<String>,
    pub input: String,
    pub can_always: bool,
    /// Answers picked so far, for a question.
    pub picked: Vec<Vec<String>>,
}

/// A subagent of the conversation.
pub struct Agent {
    pub id: String,
    /// Its task in the CLI, which then says when it is over. Empty: its tool result does.
    task: String,
    pub mission: String,
    pub done: Option<bool>,
    /// What it was asked, what it does and what it answers, shown like any conversation.
    pub talk: Convo,
}

impl Agent {
    fn new(b: &Block, cwd: &str) -> Option<Self> {
        let Block::Tool { id, name, summary, input } = b else { return None };
        if !matches!(name.as_str(), "Task" | "Agent") {
            return None;
        }
        let mut a = Self { id: id.clone(), task: String::new(), mission: summary.clone(), done: None, talk: Convo::new(cwd.into()) };
        a.begin(told(input, "prompt"));
        Some(a)
    }

    /// Started, or woken up, with these words.
    fn begin(&mut self, words: Option<String>) {
        self.done = None;
        self.talk.started = Some(Instant::now());
        if let Some(words) = words {
            self.talk.push(Row::User(words.into()));
        }
    }

    fn end(&mut self, ok: bool, report: Option<String>) {
        if self.done.replace(ok).is_some() {
            return;
        }
        let ms = self.talk.started.map_or(0, |t| t.elapsed().as_millis() as u64);
        self.talk.settle();
        // Said already, unless Claude waited for it.
        let said = self.talk.rows[self.talk.start()..].iter().any(|r| matches!(r, Row::Text(_)));
        if let Some(text) = report.filter(|_| !said) {
            self.talk.block(Block::Text { text });
        }
        self.talk.close(ms);
        self.talk.tail_changed();
    }

    /// The step it is at, or the last one while it thinks about the next.
    pub fn step(&self) -> Option<&Step> {
        self.talk.steps().rev().find(|s| s.result.is_none()).or(self.talk.steps().last())
    }
}

/// What Claude tells an agent, in the input of its tool.
fn told(input: &str, field: &str) -> Option<String> {
    let v: serde_json::Value = serde_json::from_str(input).ok()?;
    v[field].as_str().map(str::trim).filter(|t| !t.is_empty()).map(str::to_string)
}

pub struct Convo {
    pub cwd: String,
    pub agents: Vec<Agent>,
    /// The one its pane is open on, rather than on all of them.
    pub agent: Option<String>,
    pub artifacts: Vec<ArtifactRef>,
    /// The row that just came in, for its entrance.
    pub fresh: Option<(usize, Instant)>,
    /// When the last step of the turn came in.
    pub moved: Option<Instant>,
    /// Replaying the past: nothing moves.
    past: bool,
    pub rows: Vec<Row>,
    /// One item per row, then the tail: text being written, or what is running.
    pub list: ListState,
    pub live: String,
    pub thinking: bool,
    pub started: Option<Instant>,
    /// The user asked for the stop: the turn ending in an error is no news.
    pub stopped: bool,
    /// Sent while Claude was working, not read yet: id and words.
    pub waiting: Vec<(String, SharedString)>,
    pub perms: Vec<Perm>,
    pub draft: SharedString,
    pub unread: bool,
}

impl Convo {
    pub fn new(cwd: String) -> Self {
        let list = ListState::new(1, ListAlignment::Top, px(600.));
        list.set_follow_mode(FollowMode::Tail);
        Self { cwd, agents: vec![], agent: None, artifacts: vec![], fresh: None, moved: None, past: false, rows: vec![], list, live: String::new(), thinking: false, started: None, stopped: false, waiting: vec![], perms: vec![], draft: "".into(), unread: false }
    }

    pub fn replay(cwd: String, events: Vec<UiEvent>) -> Self {
        let mut c = Self::new(cwd);
        c.past = true;
        events.into_iter().for_each(|e| c.apply(e));
        c.settle();
        c.past = false;
        c
    }

    pub fn push(&mut self, row: Row) {
        self.insert(self.rows.len(), row);
    }

    fn insert(&mut self, n: usize, row: Row) {
        self.rows.insert(n, row);
        self.list.splice(n..n, 1);
        if !self.past {
            self.fresh = Some((n, Instant::now()));
        }
    }

    fn remove(&mut self, n: usize) -> Row {
        self.list.splice(n..n + 1, 0);
        self.rows.remove(n)
    }

    pub fn changed(&self, ix: usize) {
        self.list.remeasure_items(ix..ix + 1);
    }

    fn tail_changed(&self) {
        self.changed(self.rows.len());
    }

    /// Where the current turn starts, after the user's last message.
    fn start(&self) -> usize {
        self.rows.iter().rposition(|r| matches!(r, Row::User(_))).map_or(0, |i| i + 1)
    }

    fn turn_at(&self) -> Option<usize> {
        let start = self.start();
        self.rows[start..].iter().position(|r| matches!(r, Row::Turn { .. })).map(|i| start + i)
    }

    /// The turn, with its last steps open to more. A text followed by work wasn't the answer: it goes in.
    fn work(&mut self) -> (usize, &mut Vec<Step>, &mut String) {
        let ix = self.turn_at().unwrap_or_else(|| {
            let at = self.start();
            self.insert(at, Row::Turn { rows: vec![], open: false, took: None });
            at
        });
        let mut notes = vec![];
        let mut i = ix + 1;
        while i < self.rows.len() {
            if matches!(self.rows[i], Row::Text(_)) { notes.push(self.remove(i)) } else { i += 1 }
        }
        let Row::Turn { rows, .. } = &mut self.rows[ix] else { unreachable!() };
        rows.append(&mut notes);
        if !matches!(rows.last(), Some(Row::Work { .. })) {
            rows.push(Row::Work { steps: vec![], thought: String::new() });
        }
        let Some(Row::Work { steps, thought }) = rows.last_mut() else { unreachable!() };
        (ix, steps, thought)
    }

    /// The turn is over: how long it took, and its last words out of the fold if work came after them.
    fn close(&mut self, ms: u64) {
        let Some(ix) = self.turn_at() else { return };
        let answered = self.rows[ix..].iter().any(|r| matches!(r, Row::Text(_)));
        let Row::Turn { rows, took, .. } = &mut self.rows[ix] else { return };
        *took = Some(ms);
        let last = (!answered).then(|| rows.iter().rposition(|r| matches!(r, Row::Text(_)))).flatten().map(|n| rows.remove(n));
        self.changed(ix);
        if let Some(text) = last {
            self.insert(ix + 1, text);
        }
    }

    pub fn hold(&mut self, id: String, text: SharedString) {
        self.waiting.push((id, text));
        self.tail_changed();
    }

    pub fn drop_waiting(&mut self, id: &str) -> Option<SharedString> {
        let n = self.waiting.iter().position(|(i, _)| i == id)?;
        self.tail_changed();
        Some(self.waiting.remove(n).1)
    }

    /// The user's words come into a turn: what was done before them stays above, with its own time.
    fn join(&mut self, text: SharedString, ms: u64) {
        if let Some(ix) = self.turn_at() {
            if let Row::Turn { took: took @ None, .. } = &mut self.rows[ix] {
                *took = Some(ms);
                self.changed(ix);
            }
        }
        self.push(Row::User(text));
    }

    fn step_mut(&mut self, id: &str) -> Option<(usize, &mut Step)> {
        self.rows.iter_mut().enumerate().rev().find_map(|(ix, r)| match r {
            Row::Turn { rows, .. } => rows.iter_mut().rev().find_map(|r| if let Row::Work { steps, .. } = r { steps.iter_mut().find(|s| s.id == id) } else { None }).map(|s| (ix, s)),
            _ => None,
        })
    }

    /// Every step so far, in order.
    pub fn steps(&self) -> impl DoubleEndedIterator<Item = &Step> {
        let rows = self.rows.iter().filter_map(|r| if let Row::Turn { rows, .. } = r { Some(rows) } else { None }).flatten();
        rows.filter_map(|r| if let Row::Work { steps, .. } = r { Some(steps) } else { None }).flatten()
    }

    /// The step running now, for the tail.
    pub fn running(&self) -> Option<&Step> {
        let Row::Turn { rows, .. } = &self.rows[self.turn_at()?] else { return None };
        match rows.last() {
            Some(Row::Work { steps, .. }) => steps.iter().rev().find(|s| s.result.is_none()),
            _ => None,
        }
    }

    /// The agents at work, in the background included: they go on after the turn that started them.
    pub fn crew(&self) -> impl Iterator<Item = &Agent> {
        self.agents.iter().filter(|a| a.done.is_none())
    }

    /// The process is gone, and its agents with it.
    pub fn lose_agents(&mut self) {
        for a in &mut self.agents {
            if a.done.is_none() {
                a.end(false, None);
            }
        }
        self.tail_changed();
    }

    fn say(&mut self, blocks: Vec<Block>) {
        self.live.clear();
        for b in blocks {
            self.block(b);
        }
        self.tail_changed();
    }

    fn answer(&mut self, id: &str, text: String, is_error: bool) {
        if let Some((ix, step)) = self.step_mut(id) {
            step.result = Some((text, is_error));
            self.changed(ix);
            self.tail_changed();
        }
    }

    pub fn apply(&mut self, ev: UiEvent) {
        match ev {
            UiEvent::Agent { task, call, done, report, .. } => {
                let message = self.steps().rev().find(|s| s.id == call).and_then(|s| told(&s.input, "message"));
                let Some(a) = self.agents.iter_mut().find(|a| a.task == task || a.id == call) else { return };
                a.task = task;
                match done {
                    Some(ok) => a.end(ok, report),
                    // Woken up by a message, it starts over.
                    None if a.done.is_some() => a.begin(message),
                    None => {}
                }
                self.tail_changed();
            }
            UiEvent::User { text, .. } => self.push(Row::User(text.trim().to_string().into())),
            UiEvent::Joined { text, ms, .. } => self.join(text.trim().to_string().into(), ms),
            UiEvent::Taken { id, .. } => {
                if let Some(text) = self.drop_waiting(&id) {
                    let ms = self.started.replace(Instant::now()).map_or(0, |t| t.elapsed().as_millis() as u64);
                    self.join(text, ms);
                }
            }
            UiEvent::Delta { text, thinking, replace, .. } => {
                if replace || self.thinking != thinking {
                    self.live.clear();
                }
                self.thinking = thinking;
                self.live.push_str(&text);
                self.tail_changed();
            }
            UiEvent::Assistant { parent: Some(parent), blocks, .. } => {
                let Some(a) = self.agents.iter_mut().find(|a| a.id == parent) else { return };
                a.talk.say(blocks);
                let n = a.talk.steps().count();
                if let Some((ix, step)) = self.step_mut(&parent) {
                    step.sub = n;
                    self.changed(ix);
                }
            }
            UiEvent::Assistant { blocks, .. } => {
                if !self.past {
                    self.agents.extend(blocks.iter().filter_map(|b| Agent::new(b, &self.cwd)));
                }
                self.say(blocks);
            }
            UiEvent::ToolResult { tool_use_id, parent: Some(parent), is_error, text, artifact, .. } => {
                let Some(a) = self.agents.iter_mut().find(|a| a.id == parent) else { return };
                a.talk.answer(&tool_use_id, text, is_error);
                if let Some(page) = artifact {
                    a.talk.publish(page.clone());
                    self.keep(page);
                }
            }
            UiEvent::ToolResult { tool_use_id, parent: None, is_error, text, artifact, .. } => {
                if let Some(page) = artifact {
                    self.publish(page);
                }
                if let Some(a) = self.agents.iter_mut().find(|a| a.id == tool_use_id && a.task.is_empty()) {
                    a.end(!is_error, None);
                }
                self.answer(&tool_use_id, text, is_error);
            }
            UiEvent::Permission { request_id, tool_name, description, input, can_always, .. } => {
                let picked = questions(&tool_name, &input).iter().map(|_| vec![]).collect();
                self.perms.push(Perm { id: request_id, tool: tool_name, description, input, can_always, picked });
            }
            UiEvent::PermissionDone { request_id, .. } => self.perms.retain(|p| p.id != request_id),
            UiEvent::Result { is_error, subtype, text, duration_ms, .. } => {
                self.live.clear();
                // The clock on screen, rather than the CLI's own.
                let ms = self.started.take().map_or(duration_ms, |t| t.elapsed().as_millis() as u64);
                self.close(ms);
                // The next message is read right away.
                if !self.waiting.is_empty() {
                    self.started = Some(Instant::now());
                }
                for a in self.agents.iter_mut().filter(|a| a.task.is_empty()) {
                    a.end(true, None);
                }
                let stopped = std::mem::take(&mut self.stopped);
                if is_error && !stopped {
                    let why = text.filter(|t| !t.trim().is_empty()).unwrap_or(subtype);
                    self.push(Row::Error(why.into()));
                }
                self.tail_changed();
            }
            UiEvent::Notice { level, text, .. } if level == "error" => {
                self.started = None;
                self.push(Row::Error(text.into()));
            }
            _ => {}
        }
    }

    /// The pane has every page, the ones of the agents too.
    fn keep(&mut self, page: ArtifactRef) {
        match self.artifacts.iter_mut().find(|a| a.url == page.url) {
            // Published again: the address stays, what is missing is kept.
            Some(a) => *a = ArtifactRef { title: page.title.clone().or(a.title.take()), path: page.path.clone().or(a.path.take()), url: page.url },
            None => self.artifacts.push(page),
        }
    }

    fn publish(&mut self, page: ArtifactRef) {
        self.keep(page.clone());
        let start = self.start();
        if !self.rows[start..].iter().any(|r| matches!(r, Row::Page(p) if p.url == page.url)) {
            self.push(Row::Page(page));
        }
    }

    fn block(&mut self, b: Block) {
        match b {
            Block::Text { text } => {
                let text = text.trim();
                if text.is_empty() {
                    return;
                }
                let row = Row::Text(text.to_string().into());
                // The box is called before the closing message, and belongs under it.
                if let Some(Row::Next { .. }) = self.rows.last() {
                    let n = self.rows.len() - 1;
                    self.insert(n, row);
                } else {
                    self.push(row);
                }
            }
            Block::Thinking { text } => {
                let (ix, _, thought) = self.work();
                if !thought.is_empty() {
                    thought.push_str("\n\n");
                }
                thought.push_str(text.trim());
                self.changed(ix);
            }
            Block::Tool { name, input, .. } if name == next_step::TOOL => {
                let v: serde_json::Value = serde_json::from_str(&input).unwrap_or_default();
                let s = |v: &serde_json::Value| SharedString::from(v.as_str().unwrap_or("").to_string());
                let buttons = v["buttons"].as_array().map(|a| a.iter().map(|b| (s(&b["label"]), s(&b["message"]))).collect()).unwrap_or_default();
                self.push(Row::Next { recap: s(&v["recap"]), ask: s(&v["ask"]), buttons });
            }
            Block::Tool { name, input, .. } if name == files_tool::TOOL => {
                if let Some(Block::Files { files, size, caption }) = shown(&self.cwd, &input, files_tool::guess) {
                    self.push(Row::Files { files, size: size.into(), caption: caption.into() });
                }
            }
            Block::Files { files, size, caption } => self.push(Row::Files { files, size: size.into(), caption: caption.into() }),
            // How it finds its own tools is nobody's business.
            Block::Tool { name, .. } if name == "ToolSearch" => {}
            tool => {
                let past = self.past;
                let Some(step) = Step::new(tool) else { return };
                if !past {
                    self.moved = Some(Instant::now());
                }
                let (ix, steps, _) = self.work();
                steps.push(step);
                self.changed(ix);
            }
        }
    }

    /// Past turns replayed: nothing in them is still running.
    pub fn settle(&mut self) {
        for r in &mut self.rows {
            let Row::Turn { rows, took, .. } = r else { continue };
            took.get_or_insert(0);
            for r in rows {
                if let Row::Work { steps, .. } = r {
                    for s in steps {
                        s.result.get_or_insert_with(|| (String::new(), false));
                    }
                }
            }
        }
        self.started = None;
    }

    /// Lines of a list that isn't the last turn's: its question is settled.
    pub fn is_last_turn(&self, ix: usize) -> bool {
        !self.rows[ix..].iter().any(|r| matches!(r, Row::User(_)))
    }
}

pub struct Question {
    pub text: String,
    pub multi: bool,
    pub options: Vec<(String, String)>,
}

pub fn questions(tool: &str, input: &str) -> Vec<Question> {
    if tool != "AskUserQuestion" {
        return vec![];
    }
    let v: serde_json::Value = serde_json::from_str(input).unwrap_or_default();
    let s = |v: &serde_json::Value| v.as_str().unwrap_or("").to_string();
    v["questions"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|q| Question {
                    text: s(&q["question"]),
                    multi: q["multiSelect"].as_bool().unwrap_or(false),
                    options: q["options"].as_array().map(|o| o.iter().map(|o| (s(&o["label"]), s(&o["description"]))).collect()).unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn file_name(p: &str) -> &str {
    p.rsplit('/').find(|s| !s.is_empty()).unwrap_or(p)
}

/// The command without the way to its folder.
fn bare_command(command: &str) -> &str {
    let mut c = command.trim();
    while c.starts_with("cd ") {
        let Some(end) = c.find("&&").map(|i| i + 2).into_iter().chain(c.find([';', '\n']).map(|i| i + 1)).min() else { break };
        c = c[end..].trim_start();
    }
    if c.is_empty() { command } else { c }
}

/// What a step was asked, without the JSON around it.
pub fn asked(s: &Step) -> String {
    let v: serde_json::Value = serde_json::from_str(&s.input).unwrap_or_default();
    if let (Some(command), "Bash") = (v["command"].as_str(), s.name.as_str()) {
        return command.to_string();
    }
    let Some(fields) = v.as_object() else { return s.input.clone() };
    let text = |v: &serde_json::Value| v.as_str().map_or_else(|| v.to_string(), str::to_string);
    fields.iter().map(|(name, v)| (name, text(v))).map(|(name, v)| if v.contains('\n') { format!("{name}:\n{v}") } else { format!("{name}: {v}") }).collect::<Vec<_>>().join("\n")
}

/// What a step does, in words: `("Reads", "main.rs")`.
pub fn wording(s: &Step) -> (String, String) {
    let (verb, what) = match s.name.as_str() {
        "Read" => (tr("Reads", "Lit"), file_name(&s.summary)),
        "Edit" | "MultiEdit" | "NotebookEdit" => (tr("Edits", "Modifie"), file_name(&s.summary)),
        "Write" => (tr("Writes", "Écrit"), file_name(&s.summary)),
        "Bash" => {
            // Claude says what each command is for.
            let v: serde_json::Value = serde_json::from_str(&s.input).unwrap_or_default();
            return match v["description"].as_str().map(str::trim).filter(|d| !d.is_empty()) {
                Some(what) => (what.into(), String::new()),
                None => (tr("Runs", "Lance").into(), bare_command(v["command"].as_str().unwrap_or(&s.summary)).into()),
            };
        }
        "Grep" | "Glob" | "ToolSearch" => (tr("Searches", "Cherche"), s.summary.as_str()),
        "WebSearch" | "WebFetch" => (tr("Browses", "Consulte"), s.summary.as_str()),
        "Task" | "Agent" => (tr("Delegates", "Délègue"), s.summary.as_str()),
        "AskUserQuestion" => (tr("Asks you", "Te demande"), ""),
        "ExitPlanMode" => (tr("Submits a plan", "Propose un plan"), ""),
        "Skill" => (tr("Opens the skill", "Ouvre le skill"), s.summary.as_str()),
        "TodoWrite" | "TaskCreate" | "TaskUpdate" => (tr("Updates its list", "Met sa liste à jour"), ""),
        "Artifact" => (tr("Publishes a page", "Publie une page"), ""),
        "mcp__harness__dev_server" | "mcp__harness__browser" | "mcp__ios-simulator__control" => return pane_wording(s),
        other => return (other.trim_start_matches("mcp__").replace("__", " ").replace('_', " "), s.summary.clone()),
    };
    (verb.to_string(), what.to_string())
}

fn pane_wording(s: &Step) -> (String, String) {
    let v: serde_json::Value = serde_json::from_str(&s.input).unwrap_or_default();
    let get = |k: &str| v[k].as_str().unwrap_or("").to_string();
    let sim = s.name.contains("simulator");
    let (verb, what) = match get("action").as_str() {
        "start" => (tr("Starts the server", "Démarre le serveur"), get("name")),
        "stop" => (tr("Stops the server", "Arrête le serveur"), get("name")),
        "logs" => (tr("Reads the server's output", "Lit la sortie du serveur"), get("name")),
        "list" if sim => (tr("Looks at the simulators", "Regarde les simulateurs"), String::new()),
        "list" => (tr("Looks at the servers", "Regarde les serveurs"), String::new()),
        "boot" => (tr("Starts the simulator", "Démarre le simulateur"), get("device")),
        "open" => (tr("Opens", "Ouvre"), get("url")),
        "open_url" => (tr("Opens", "Ouvre"), get("text")),
        "read" => (tr("Reads the page", "Lit la page"), String::new()),
        "click" | "tap" => (tr("Clicks", "Clique"), String::new()),
        "type" => (tr("Types", "Écrit"), get("text")),
        "key" => (tr("Presses", "Appuie sur"), get("text")),
        "scroll" | "swipe" => (tr("Scrolls", "Fait défiler"), String::new()),
        "screenshot" => (tr("Looks at the screen", "Regarde l'écran"), String::new()),
        "console" => (tr("Reads the console", "Lit la console"), String::new()),
        "eval" => (tr("Runs a script in the page", "Lance un script dans la page"), String::new()),
        "tabs" => (tr("Looks at the tabs", "Regarde les onglets"), String::new()),
        "tab" => (tr("Changes tab", "Change d'onglet"), String::new()),
        "back" => (tr("Goes back", "Revient en arrière"), String::new()),
        "reload" => (tr("Reloads the page", "Recharge la page"), String::new()),
        "home" => (tr("Goes to the home screen", "Va à l'écran d'accueil"), String::new()),
        other => return (if sim { tr("Simulator", "Simulateur") } else { tr("Browser", "Navigateur") }.into(), other.into()),
    };
    (verb.into(), what)
}

/// "2 min 14 s"
pub fn lasted(ms: u64) -> String {
    let s = ms.div_ceil(1000);
    match (s / 3600, s / 60 % 60, s % 60) {
        (0, 0, s) => format!("{s} s"),
        (0, m, 0) => format!("{m} min"),
        (0, m, s) => format!("{m} min {s:02} s"),
        (h, m, _) => format!("{h} h {m:02}"),
    }
}

/// How long a reply waits for the disk before it shows without its links.
const PATIENCE: Duration = Duration::from_millis(1500);

/// Does showing this event need the disk?
pub fn names_files(ev: &UiEvent) -> bool {
    let blocks = match ev {
        UiEvent::Assistant { blocks, .. } => blocks,
        UiEvent::Agent { report: Some(text), .. } => return text.contains('`'),
        _ => return false,
    };
    blocks.iter().any(|b| match b {
        Block::Text { text } => text.contains('`'),
        Block::Tool { name, .. } => name == files_tool::TOOL,
        _ => false,
    })
}

/// Looks up on the disk the files these events name, away from the window: a folder that iCloud
/// took off the disk answers after many seconds, or not at all.
pub async fn prepare(cwd: String, events: Vec<UiEvent>) -> Vec<UiEvent> {
    let mut ready = events.clone();
    let looked = rt::spawn_blocking(move || {
        for ev in ready.iter_mut().filter(|e| names_files(e)) {
            if let UiEvent::Agent { report: Some(text), .. } = ev {
                *text = link_files(&cwd, text);
            }
            let UiEvent::Assistant { blocks, .. } = ev else { continue };
            for b in blocks {
                match b {
                    Block::Text { text } => *text = link_files(&cwd, text),
                    Block::Tool { name, input, .. } if name == files_tool::TOOL => {
                        if let Some(files) = shown(&cwd, input, files_tool::describe) {
                            *b = files;
                        }
                    }
                    _ => {}
                }
            }
        }
        ready
    });
    rt::spawn(async move { tokio::time::timeout(PATIENCE, looked).await }).await.ok().and_then(|r| r.ok()).and_then(|r| r.ok()).unwrap_or(events)
}

/// What `send_files` was asked to show.
fn shown(cwd: &str, input: &str, look: fn(&str, &str) -> Attachment) -> Option<Block> {
    let v: serde_json::Value = serde_json::from_str(input).unwrap_or_default();
    let files: Vec<_> = files_tool::requested(&v).iter().map(|p| look(cwd, p)).collect();
    let s = |k: &str| v[k].as_str().unwrap_or("").trim().to_string();
    (!files.is_empty()).then(|| Block::Files { files, size: s("size"), caption: s("caption") })
}

/// Files named in a reply become links: a click shows them beside the conversation.
fn link_files(cwd: &str, text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut fenced = false;
    for line in text.split_inclusive('\n') {
        if line.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        if fenced || line.trim_start().starts_with("```") {
            out.push_str(line);
            continue;
        }
        let mut rest = line;
        while let Some(at) = rest.find('`') {
            let (before, after) = (&rest[..at], &rest[at + 1..]);
            let Some(end) = after.find('`') else { break };
            let (word, next) = (&after[..end], &after[end + 1..]);
            out.push_str(before);
            let path = word.rsplit_once(':').filter(|(_, n)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())).map_or(word, |(p, _)| p);
            let named = path.contains(['.', '/']) && !path.contains(|c: char| c.is_whitespace() || "()<>*[]".contains(c)) && !next.starts_with(']');
            if named && files_tool::resolve(cwd, path).is_file() {
                out.push_str(&format!("[`{word}`]({path})"));
            } else {
                out.push_str(&format!("`{word}`"));
            }
            rest = next;
        }
        out.push_str(rest);
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_command_is_told_in_words() {
        let step = |input: &str| super::wording(&super::Step { id: "".into(), name: "Bash".into(), summary: "cd /a".into(), input: input.into(), result: None, sub: 0, open: false });
        assert_eq!(step(r#"{"command":"cd /a && ls","description":"List the files"}"#), ("List the files".into(), "".into()));
        assert_eq!(step(r#"{"command":"cd \"/a b\"; cd c && cargo test"}"#).1, "cargo test");
        assert_eq!(step(r#"{"command":"cd /a"}"#).1, "cd /a");
    }

    use super::{Block, Convo, Row, UiEvent, lasted, next_step};

    fn tool(id: &str, name: &str, input: &str) -> Block {
        Block::Tool { id: id.into(), name: name.into(), summary: "/a/b.rs".into(), input: input.into() }
    }
    fn say(c: &mut Convo, blocks: Vec<Block>) {
        c.apply(UiEvent::Assistant { sid: "s".into(), id: "m".into(), parent: None, blocks });
    }

    fn end(c: &mut Convo) {
        c.apply(UiEvent::Result { sid: "s".into(), is_error: false, subtype: "success".into(), text: None, duration_ms: 134_000, cost_usd: 0., turns: 1, input_tokens: 0, output_tokens: 0 });
    }

    fn taken(c: &mut Convo, id: &str) {
        c.apply(UiEvent::Taken { sid: "s".into(), id: id.into() });
    }

    #[test]
    fn a_message_read_mid_turn_splits_the_work() {
        let mut c = Convo::new("/".into());
        c.push(Row::User("Go".into()));
        c.started = Some(std::time::Instant::now());
        say(&mut c, vec![tool("1", "Read", "{}")]);
        c.hold("a".into(), "Also this".into());
        say(&mut c, vec![tool("2", "Bash", "{}")]);
        // Still waiting: the work goes on above it.
        assert_eq!((c.rows.len(), c.waiting.len()), (2, 1));
        taken(&mut c, "a");
        taken(&mut c, "unknown");
        say(&mut c, vec![tool("3", "Edit", "{}")]);
        say(&mut c, vec![Block::Text { text: "Done.".into() }]);
        end(&mut c);
        let [Row::User(_), Row::Turn { took: Some(_), .. }, Row::User(second), Row::Turn { took: Some(_), .. }, Row::Text(_)] = &c.rows[..] else { panic!() };
        assert_eq!(second.as_ref(), "Also this");
        assert!(c.started.is_none() && c.waiting.is_empty());
        assert_eq!(c.list.item_count(), 6);
    }

    #[test]
    fn a_message_read_after_the_answer_starts_its_own_turn() {
        let mut c = Convo::new("/".into());
        c.push(Row::User("Go".into()));
        c.started = Some(std::time::Instant::now());
        c.hold("a".into(), "Next".into());
        c.hold("b".into(), "Never mind".into());
        say(&mut c, vec![Block::Text { text: "First.".into() }]);
        end(&mut c);
        assert!(c.started.is_some());
        assert_eq!(c.drop_waiting("b").as_deref(), Some("Never mind"));
        taken(&mut c, "a");
        say(&mut c, vec![Block::Text { text: "Second.".into() }]);
        end(&mut c);
        assert!(matches!(&c.rows[..], [Row::User(_), Row::Text(_), Row::User(_), Row::Text(_)]));
        assert!(c.started.is_none());
    }

    #[test]
    fn a_stop_that_was_asked_for_is_not_an_error() {
        let failed = || UiEvent::Result { sid: "s".into(), is_error: true, subtype: "error_during_execution".into(), text: None, duration_ms: 1, cost_usd: 0., turns: 1, input_tokens: 0, output_tokens: 0 };
        let mut c = Convo::new("/".into());
        c.stopped = true;
        c.apply(failed());
        assert!(c.rows.is_empty());
        c.apply(failed());
        assert!(matches!(&c.rows[..], [Row::Error(_)]));
    }

    #[test]
    fn only_the_answer_stays_out_of_the_fold() {
        let mut c = Convo::new("/".into());
        c.apply(UiEvent::User { sid: "s".into(), text: "Go".into() });
        say(&mut c, vec![Block::Text { text: "Looking.".into() }]);
        say(&mut c, vec![tool("1", "Read", "{}")]);
        say(&mut c, vec![tool("2", "Bash", "{}")]);
        say(&mut c, vec![Block::Text { text: "Fixing.".into() }]);
        say(&mut c, vec![tool("3", "Edit", "{}")]);
        say(&mut c, vec![Block::Text { text: "Done.".into() }]);
        end(&mut c);
        let [Row::User(_), Row::Turn { rows, took, open: false }, Row::Text(answer)] = &c.rows[..] else { panic!() };
        assert_eq!(answer.as_ref(), "Done.");
        assert!(matches!(&rows[..], [Row::Text(_), Row::Work { .. }, Row::Text(_), Row::Work { .. }]));
        assert_eq!(lasted(took.unwrap()), "2 min 14 s");
        assert_eq!(c.list.item_count(), 4);
    }

    #[test]
    fn last_words_come_out_even_when_work_follows() {
        let mut c = Convo::new("/".into());
        say(&mut c, vec![Block::Text { text: "All good.".into() }]);
        say(&mut c, vec![tool("1", "Bash", "{}")]);
        assert_eq!(c.rows.len(), 1);
        end(&mut c);
        assert!(matches!(&c.rows[..], [Row::Turn { .. }, Row::Text(_)]));
        assert_eq!(c.list.item_count(), 3);
    }

    #[test]
    fn named_files_become_links() {
        let dir = std::env::temp_dir().join(format!("bh-links-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/a.rs"), "").unwrap();
        let link = |t: &str| super::link_files(dir.to_str().unwrap(), t);
        assert_eq!(link("Voir `src/a.rs:12`, pas `b.rs`."), "Voir [`src/a.rs:12`](src/a.rs), pas `b.rs`.");
        assert_eq!(link("```\n`src/a.rs`\n```"), "```\n`src/a.rs`\n```");
        assert_eq!(link("[`src/a.rs`](x)"), "[`src/a.rs`](x)");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_result_reaches_its_step() {
        let mut c = Convo::new("/".into());
        say(&mut c, vec![tool("1", "Read", "{}")]);
        assert_eq!(c.running().unwrap().id, "1");
        c.apply(UiEvent::ToolResult { sid: "s".into(), tool_use_id: "1".into(), parent: None, is_error: false, text: "ok".into(), truncated: false, artifact: None });
        assert!(c.running().is_none());
    }

    fn agent(c: &mut Convo, task: &str, call: &str, done: Option<bool>) {
        c.apply(UiEvent::Agent { sid: "s".into(), task: task.into(), call: call.into(), done, report: done.map(|_| "Report.".into()) });
    }
    fn result(c: &mut Convo, id: &str, parent: Option<&str>) {
        c.apply(UiEvent::ToolResult { sid: "s".into(), tool_use_id: id.into(), parent: parent.map(Into::into), is_error: false, text: String::new(), truncated: false, artifact: None });
    }
    fn crew(c: &Convo) -> Vec<&str> {
        c.crew().map(|a| a.id.as_str()).collect()
    }

    // The order of events is the one of CLI 2.1.358.
    #[test]
    fn agents_in_the_background_outlive_the_turn() {
        let mut c = Convo::new("/".into());
        for (task, call) in [("a", "1"), ("b", "2")] {
            say(&mut c, vec![tool(call, "Agent", "{}")]);
            agent(&mut c, task, call, None);
            // Launched, not done.
            result(&mut c, call, None);
        }
        say(&mut c, vec![Block::Text { text: "They are at it.".into() }]);
        end(&mut c);
        assert_eq!(crew(&c), ["1", "2"]);
        // The end of a command one of them runs.
        agent(&mut c, "x", "y", Some(true));
        assert_eq!(crew(&c), ["1", "2"]);
        agent(&mut c, "b", "2", Some(true));
        assert_eq!(crew(&c), ["1"]);
        agent(&mut c, "a", "1", Some(false));
        assert_eq!(c.agents.iter().map(|a| a.done).collect::<Vec<_>>(), [Some(false), Some(true)]);
    }

    #[test]
    fn a_message_wakes_an_agent_up() {
        let mut c = Convo::new("/".into());
        say(&mut c, vec![tool("1", "Agent", "{}")]);
        agent(&mut c, "a", "1", None);
        agent(&mut c, "a", "1", Some(true));
        assert!(crew(&c).is_empty());
        // The call is now the one of `SendMessage`.
        agent(&mut c, "a", "9", None);
        assert_eq!(crew(&c), ["1"]);
        agent(&mut c, "a", "9", Some(true));
        assert!(crew(&c).is_empty());
    }

    #[test]
    fn agents_end_with_the_process() {
        let mut c = Convo::new("/".into());
        say(&mut c, vec![tool("1", "Agent", "{}")]);
        agent(&mut c, "a", "1", None);
        c.lose_agents();
        assert_eq!(c.agents[0].done, Some(false));
    }

    #[test]
    fn without_tasks_the_tool_result_ends_an_agent() {
        let mut c = Convo::new("/".into());
        say(&mut c, vec![tool("1", "Agent", "{}"), tool("2", "Agent", "{}")]);
        result(&mut c, "1", None);
        assert_eq!(crew(&c), ["2"]);
        end(&mut c);
        assert!(crew(&c).is_empty());
    }

    #[test]
    fn an_agent_shows_the_step_that_runs() {
        let mut c = Convo::new("/".into());
        say(&mut c, vec![tool("1", "Agent", "{}")]);
        assert!(c.agents[0].step().is_none());
        for id in ["s1", "s2"] {
            c.apply(UiEvent::Assistant { sid: "s".into(), id: "m".into(), parent: Some("1".into()), blocks: vec![tool(id, "Bash", "{}")] });
        }
        let step = |c: &Convo| c.agents[0].step().unwrap().id.clone();
        result(&mut c, "s2", Some("1"));
        assert_eq!(step(&c), "s1");
        result(&mut c, "s1", Some("1"));
        assert_eq!(step(&c), "s2");
    }

    fn from(c: &mut Convo, parent: &str, blocks: Vec<Block>) {
        c.apply(UiEvent::Assistant { sid: "s".into(), id: "m".into(), parent: Some(parent.into()), blocks });
    }
    /// What an agent's pane shows, a line each.
    fn told(c: &Convo) -> Vec<String> {
        c.agents[0].talk.rows.iter().map(|r| match r {
            Row::User(t) => format!("> {t}"),
            Row::Text(t) => t.to_string(),
            Row::Turn { took, .. } => (if took.is_some() { "worked" } else { "works" }).into(),
            _ => "?".into(),
        }).collect()
    }

    #[test]
    fn an_agent_has_its_own_talk() {
        let mut c = Convo::new("/".into());
        say(&mut c, vec![tool("1", "Agent", r#"{"prompt":"Read it."}"#)]);
        agent(&mut c, "a", "1", None);
        from(&mut c, "1", vec![Block::Text { text: "Looking.".into() }, tool("s1", "Read", "{}")]);
        assert_eq!(told(&c), ["> Read it.", "works"]);
        assert!(c.agents[0].talk.started.is_some());
        c.apply(UiEvent::ToolResult { sid: "s".into(), tool_use_id: "s1".into(), parent: Some("1".into()), is_error: false, text: "fn main".into(), truncated: false, artifact: None });
        assert_eq!(c.agents[0].step().unwrap().result.as_ref().unwrap().0, "fn main");
        // In the background, its report comes as a message too: said once.
        from(&mut c, "1", vec![Block::Text { text: "All good.".into() }]);
        agent(&mut c, "a", "1", Some(true));
        assert_eq!(told(&c), ["> Read it.", "worked", "All good."]);
        assert!(c.agents[0].talk.started.is_none());
        // None of it is in the conversation, which only counts the steps.
        let [Row::Turn { rows, .. }] = &c.rows[..] else { panic!() };
        let [Row::Work { steps, .. }] = &rows[..] else { panic!() };
        assert_eq!((steps.len(), steps[0].sub), (1, 1));
    }

    #[test]
    fn a_report_claude_waited_for_comes_with_the_end() {
        let mut c = Convo::new("/".into());
        say(&mut c, vec![tool("1", "Agent", r#"{"prompt":"Read it."}"#)]);
        agent(&mut c, "a", "1", None);
        from(&mut c, "1", vec![Block::Text { text: "Looking.".into() }, tool("s1", "Read", "{}")]);
        agent(&mut c, "a", "1", Some(true));
        assert_eq!(told(&c), ["> Read it.", "worked", "Report."]);
    }

    #[test]
    fn a_woken_agent_goes_on_under_the_message() {
        let mut c = Convo::new("/".into());
        say(&mut c, vec![tool("1", "Agent", r#"{"prompt":"Read it."}"#)]);
        agent(&mut c, "a", "1", None);
        from(&mut c, "1", vec![Block::Text { text: "Done.".into() }]);
        agent(&mut c, "a", "1", Some(true));
        say(&mut c, vec![tool("9", "SendMessage", r#"{"to":"a","message":"Once more."}"#)]);
        agent(&mut c, "a", "9", None);
        from(&mut c, "1", vec![tool("s1", "Bash", "{}")]);
        assert_eq!(told(&c), ["> Read it.", "Done.", "> Once more.", "works"]);
        agent(&mut c, "a", "9", Some(true));
        assert_eq!(told(&c)[3..], ["worked", "Report."]);
    }

    #[test]
    fn nothing_runs_in_an_agent_that_was_stopped() {
        let mut c = Convo::new("/".into());
        say(&mut c, vec![tool("1", "Agent", r#"{"prompt":"Read it."}"#)]);
        agent(&mut c, "a", "1", None);
        from(&mut c, "1", vec![tool("s1", "Bash", "{}")]);
        c.lose_agents();
        assert_eq!(told(&c), ["> Read it.", "worked"]);
        assert!(c.agents[0].talk.running().is_none());
    }

    #[test]
    fn the_page_of_an_agent_joins_the_others() {
        let mut c = Convo::new("/".into());
        say(&mut c, vec![tool("1", "Agent", "{}")]);
        from(&mut c, "1", vec![tool("s1", "Artifact", "{}")]);
        let page = super::ArtifactRef { title: None, path: None, url: "https://claude.ai/artifact/x".into() };
        c.apply(UiEvent::ToolResult { sid: "s".into(), tool_use_id: "s1".into(), parent: Some("1".into()), is_error: false, text: String::new(), truncated: false, artifact: Some(page) });
        assert_eq!(c.artifacts.len(), 1);
        assert!(!c.rows.iter().any(|r| matches!(r, Row::Page(_))));
        assert!(c.agents[0].talk.rows.iter().any(|r| matches!(r, Row::Page(_))));
    }

    #[test]
    fn the_next_step_box_is_read() {
        let mut c = Convo::new("/".into());
        say(&mut c, vec![tool("1", next_step::TOOL, r#"{"recap":"R","ask":"Go?","buttons":[{"label":"Yes","message":"Go on"}]}"#)]);
        let Row::Next { ask, buttons, .. } = &c.rows[0] else { panic!() };
        assert_eq!((ask.as_ref(), buttons[0].1.as_ref()), ("Go?", "Go on"));
        say(&mut c, vec![Block::Text { text: "Closing.".into() }]);
        assert!(matches!(c.rows[1], Row::Next { .. }));
        assert!(c.is_last_turn(1));
        c.apply(UiEvent::User { sid: "s".into(), text: "Go on".into() });
        assert!(!c.is_last_turn(0));
    }
}
