//! Session management: one `claude` process (stream-json) per live session.
//!
//! Optimizations compared with Claude Desktop:
//! - lazy spawn: no process until a message is sent;
//! - at most `max_live` live processes; beyond that, or after `idle_minutes`
//!   of inactivity, a session is suspended (process stopped, transparent
//!   resume with `--resume`);
//! - the Mac kept awake while a session works, let go as soon as none does;
//! - kill of the whole process group (CLI + child MCP servers);
//! - streamed text coalesced (≈25 sends/s max) and sent only for the
//!   displayed session while the window is visible.

use crate::engine::awake::Awake;
use crate::engine::events::{McpStatus, SessionInfo, UiEvent};
use crate::engine::i18n::tr;
use crate::engine::protocol::{
    assistant_blocks, control_error, control_request, control_success, one_line, tool_result_text,
    truncate_middle, user_message, TOOL_RESULT_MAX,
};
use crate::engine::settings::Settings;
use crate::engine::worktree::{self, Worktree};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::sync::mpsc::UnboundedSender;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{ChildStdin, Command};

type Stdin = Arc<tokio::sync::Mutex<Option<ChildStdin>>>;

/// Streaming coalescing period: 20 refreshes/s are enough for the eye.
const STREAM_FLUSH: Duration = Duration::from_millis(50);
const STDERR_LINES: usize = 40;
/// Command list: reread at most every 5 minutes, since getting it means launching the CLI.
const COMMANDS_TTL: Duration = Duration::from_secs(300);
const COMMANDS_TIMEOUT: Duration = Duration::from_secs(25);
const COMMAND_DESCRIPTION_MAX: usize = 400;
/// The report of a background agent starts a turn right after the agent ends: the Mac must not doze off in between.
const AWAKE_LINGER: Duration = Duration::from_secs(2);

fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

struct Proc {
    pid: u32,
    generation: u64,
    stdin: Stdin,
    exited: Arc<AtomicBool>,
}

/// A page or a server can take a while to come up.
const PANE_TIMEOUT: Duration = Duration::from_secs(75);
/// An answer on the side is a whole one, from a long conversation at times.
const ASIDE_TIMEOUT: Duration = Duration::from_secs(120);

fn is_pane_tool(name: &Value) -> bool {
    name == crate::engine::app_tool::SERVERS || name == crate::engine::app_tool::BROWSER
}

struct PendingPerm {
    /// Site the browser tool asks for: a yes holds for the rest of the conversation.
    site: Option<String>,
    input: Value,
    suggestions: Option<Value>,
    tool_use_id: Option<String>,
    /// The agent that asks; None = Claude.
    agent: Option<String>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Persisted {
    sid: String,
    cli_id: Option<String>,
    cwd: String,
    title: String,
    model: Option<String>,
    permission_mode: String,
    mcp: Option<Vec<String>>,
    #[serde(default)]
    effort: Option<String>,
    /// Model Claude consults at key moments (`--advisor`); None = no advisor.
    #[serde(default)]
    advisor: Option<String>,
    /// Last real activity (message sent/received). Opening a conversation does not change it.
    #[serde(default)]
    last_active_ms: u64,
}

struct Session {
    p: Persisted,
    title_auto: bool,
    proc: Option<Proc>,
    busy: bool,
    /// Messages sent that Claude hasn't read yet: the work isn't over while there are some.
    unread: HashSet<String>,
    /// Questions on the side not answered yet: the process stays for them.
    asides: usize,
    /// Agents in the background: they go on after the turn that started them.
    agents: HashSet<String>,
    stopping: bool,
    last_active: Instant,
    last_active_ms: u64,
    perms: HashMap<String, PendingPerm>,
    stderr: Arc<Mutex<VecDeque<String>>>,
    spawn_lock: Arc<tokio::sync::Mutex<()>>,
}

impl Session {
    fn new(mut p: Persisted, title_auto: bool) -> Self {
        if p.last_active_ms == 0 {
            p.last_active_ms = now_ms();
        }
        let last_active_ms = p.last_active_ms;
        Self {
            p,
            title_auto,
            proc: None,
            busy: false,
            unread: HashSet::new(),
            asides: 0,
            agents: HashSet::new(),
            stopping: false,
            last_active: Instant::now(),
            last_active_ms,
            perms: HashMap::new(),
            stderr: Arc::new(Mutex::new(VecDeque::new())),
            spawn_lock: Arc::new(tokio::sync::Mutex::new(())),
        }
    }

    fn info(&self) -> SessionInfo {
        let state = match (&self.proc, self.busy) {
            (Some(_), true) => "busy",
            (Some(_), false) => "ready",
            (None, _) if self.p.cli_id.is_some() => "suspended",
            (None, _) => "idle",
        };
        SessionInfo {
            sid: self.p.sid.clone(),
            cli_id: self.p.cli_id.clone(),
            cwd: self.p.cwd.clone(),
            title: self.p.title.clone(),
            model: self.p.model.clone(),
            permission_mode: self.p.permission_mode.clone(),
            state: state.into(),
            pid: self.proc.as_ref().map(|p| p.pid),
            mcp_label: match &self.p.mcp {
                None => tr("all", "tous").into(),
                Some(v) if v.is_empty() => tr("none", "aucun").into(),
                Some(v) => v.join(", "),
            },
            effort: self.p.effort.clone(),
            advisor: self.p.advisor.clone(),
            last_active_ms: self.last_active_ms,
            pending_permissions: self.perms.len(),
        }
    }

    /// Whether something goes on without the user: Claude's turn, or an agent in the background.
    fn working(&self) -> bool {
        let asks = |agent: &String| self.perms.values().any(|p| p.agent.as_ref() == Some(agent));
        // What an agent in the background asks for holds up only that agent.
        let held = self.perms.values().any(|p| p.agent.as_ref().is_none_or(|a| !self.agents.contains(a)));
        self.busy && !held || self.agents.iter().any(|a| !asks(a))
    }

    /// Whether its process can be stopped without losing anything.
    fn resting(&self) -> bool {
        self.proc.is_some() && !self.busy && self.asides == 0 && self.agents.is_empty() && self.perms.is_empty()
    }

    fn touch(&mut self) {
        self.last_active = Instant::now();
        self.last_active_ms = now_ms();
        self.p.last_active_ms = self.last_active_ms;
    }
}

#[derive(Default)]
struct StreamBuf {
    text: String,
    thinking: bool,
    sent: usize,
    scheduled: bool,
}

#[derive(Default)]
struct Out {
    channel: Option<UnboundedSender<UiEvent>>,
    focused: Option<String>,
    visible: bool,
    streams: HashMap<String, StreamBuf>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateOpts {
    pub cwd: String,
    pub model: Option<String>,
    pub permission_mode: Option<String>,
    /// None = standard MCP config; Some(list) = only these servers.
    pub mcp: Option<Vec<String>>,
    pub resume: Option<String>,
    pub title: Option<String>,
    pub effort: Option<String>,
    #[serde(default)]
    pub advisor: Option<String>,
    /// Start in a new worktree of the folder's repository.
    #[serde(default)]
    pub worktree: Option<NewWorktree>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NewWorktree {
    /// Branch to start from; None = the folder's current branch.
    pub base: Option<String>,
    /// The first message, which names the worktree and its branch.
    pub hint: Option<String>,
}

/// A worktree left on disk because it has uncommitted changes: the UI says so.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeptWorktree {
    pub path: String,
    pub branch: String,
    pub dirty: usize,
}

/// Enough to get the topic: the CLI does not need a whole long paste to name it.
const TITLE_INPUT_MAX: usize = 2000;

pub struct Hub {
    sessions: Mutex<HashMap<String, Session>>,
    out: Mutex<Out>,
    pub settings: Mutex<Settings>,
    /// IDs of archived conversations (transcripts intact, hidden from the list).
    archived: Mutex<BTreeSet<String>>,
    /// CLI commands per working folder, with the time they were read.
    commands: Mutex<HashMap<String, (Instant, Value)>>,
    /// Worktrees made for conversations, removed ones included: reopening the conversation puts them back.
    worktrees: Mutex<Vec<Worktree>>,
    /// Page of each folder's browser: whether Claude may act on it depends on the site.
    pages: Mutex<HashMap<String, String>>,
    /// Sites allowed to the browser tool, by conversation.
    trusted: Mutex<HashMap<String, HashSet<String>>>,
    simulator: std::sync::OnceLock<Arc<crate::engine::simulator::Simulator>>,
    config_dir: PathBuf,
    cache_dir: PathBuf,
    generation: AtomicU64,
    tells_reading: AtomicBool,
    req: AtomicU64,
    /// A session or a setting changed: whether the Mac must stay awake is to be looked at again.
    stirred: tokio::sync::Notify,
    pending: Mutex<HashMap<String, tokio::sync::oneshot::Sender<Result<Value, String>>>>,
}

impl Hub {
    pub fn new(config_dir: PathBuf, cache_dir: PathBuf) -> Arc<Self> {
        let settings = Settings::load(&config_dir.join("settings.json"));
        let archived = std::fs::read(config_dir.join("archived.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let worktrees = std::fs::read(config_dir.join("worktrees.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Arc::new(Self {
            sessions: Mutex::new(HashMap::new()),
            out: Mutex::new(Out { visible: true, ..Default::default() }),
            settings: Mutex::new(settings),
            archived: Mutex::new(archived),
            commands: Mutex::new(HashMap::new()),
            worktrees: Mutex::new(worktrees),
            pages: Mutex::default(),
            trusted: Mutex::default(),
            simulator: std::sync::OnceLock::new(),
            config_dir,
            cache_dir,
            generation: AtomicU64::new(1),
            tells_reading: AtomicBool::new(false),
            req: AtomicU64::new(1),
            stirred: tokio::sync::Notify::new(),
            pending: Mutex::new(HashMap::new()),
        })
    }

    pub fn set_page(&self, cwd: &str, url: Option<String>) {
        let mut pages = self.pages.lock().unwrap();
        match url {
            Some(url) => drop(pages.insert(cwd.into(), url)),
            None => drop(pages.remove(cwd)),
        }
    }

    pub fn simulator(self: &Arc<Self>) -> &Arc<crate::engine::simulator::Simulator> {
        self.simulator.get_or_init(|| crate::engine::simulator::Simulator::new(self.clone(), self.cache_dir.clone()))
    }

    // ---------- persistence of open sessions ----------

    fn open_path(&self) -> PathBuf {
        self.config_dir.join("open-sessions.json")
    }

    /// Reloads the sessions open at the last launch (all suspended).
    pub fn restore(&self) {
        let Ok(bytes) = std::fs::read(self.open_path()) else { return };
        let Ok(list) = serde_json::from_slice::<Vec<Persisted>>(&bytes) else { return };
        let mut map = self.sessions.lock().unwrap();
        for p in list {
            map.insert(p.sid.clone(), Session::new(p, false));
        }
    }

    fn persist(&self) {
        let list: Vec<Persisted> = self.sessions.lock().unwrap().values().map(|s| s.p.clone()).collect();
        let _ = std::fs::create_dir_all(&self.config_dir);
        let _ = std::fs::write(self.open_path(), serde_json::to_vec(&list).unwrap_or_default());
    }

    pub fn save_settings(&self, s: Settings) -> Result<(), String> {
        s.save(&self.config_dir.join("settings.json")).map_err(|e| e.to_string())?;
        *self.settings.lock().unwrap() = s;
        self.stirred.notify_one();
        Ok(())
    }

    // ---------- output to the UI ----------

    pub fn set_channel(&self, ch: UnboundedSender<UiEvent>) {
        self.out.lock().unwrap().channel = Some(ch);
    }

    pub fn emit(&self, ev: UiEvent) {
        if matches!(ev, UiEvent::SessionUpdate { .. } | UiEvent::SessionRemoved { .. }) {
            self.stirred.notify_one();
        }
        if let Some(ch) = &self.out.lock().unwrap().channel {
            let _ = ch.send(ev);
        }
    }

    fn emit_session(&self, sid: &str) {
        let info = self.sessions.lock().unwrap().get(sid).map(Session::info);
        if let Some(session) = info {
            self.emit(UiEvent::SessionUpdate { session });
        }
    }

    fn notice(&self, sid: Option<&str>, level: &str, text: impl Into<String>) {
        self.emit(UiEvent::Notice { sid: sid.map(str::to_string), level: level.into(), text: text.into() });
    }

    pub fn list(&self) -> Vec<SessionInfo> {
        let mut v: Vec<SessionInfo> = self.sessions.lock().unwrap().values().map(Session::info).collect();
        v.sort_by(|a, b| b.last_active_ms.cmp(&a.last_active_ms));
        v
    }

    pub fn live_pids(&self) -> Vec<(String, u32)> {
        self.sessions
            .lock()
            .unwrap()
            .values()
            .filter_map(|s| s.proc.as_ref().map(|p| (s.p.sid.clone(), p.pid)))
            .collect()
    }

    // ---------- coalesced streaming ----------

    fn push_delta(self: &Arc<Self>, sid: &str, text: &str, thinking: bool) {
        let mut out = self.out.lock().unwrap();
        let live = out.visible && out.focused.as_deref() == Some(sid);
        let buf = out.streams.entry(sid.to_string()).or_default();
        if buf.thinking != thinking {
            buf.text.clear();
            buf.sent = 0;
            buf.thinking = thinking;
        }
        buf.text.push_str(text);
        if live && !buf.scheduled {
            buf.scheduled = true;
            let hub = self.clone();
            let sid = sid.to_string();
            crate::engine::rt::spawn(async move {
                tokio::time::sleep(STREAM_FLUSH).await;
                hub.flush(&sid);
            });
        }
    }

    fn flush(&self, sid: &str) {
        let mut out = self.out.lock().unwrap();
        let live = out.visible && out.focused.as_deref() == Some(sid);
        let Out { channel, streams, .. } = &mut *out;
        let Some(buf) = streams.get_mut(sid) else { return };
        buf.scheduled = false;
        if !live || buf.sent >= buf.text.len() {
            return;
        }
        let ev = UiEvent::Delta {
            sid: sid.to_string(),
            text: buf.text[buf.sent..].to_string(),
            thinking: buf.thinking,
            replace: buf.sent == 0,
        };
        buf.sent = buf.text.len();
        if let Some(ch) = channel {
            let _ = ch.send(ev);
        }
    }

    fn clear_stream(&self, sid: &str) {
        self.out.lock().unwrap().streams.remove(sid);
    }

    /// Resends all the pending text of the displayed session (after a focus change).
    fn resend_stream(self: &Arc<Self>) {
        let sid = {
            let mut out = self.out.lock().unwrap();
            let Some(sid) = out.focused.clone() else { return };
            if !out.visible {
                return;
            }
            match out.streams.get_mut(&sid) {
                Some(buf) if !buf.text.is_empty() => buf.sent = 0,
                _ => return,
            }
            sid
        };
        self.flush(&sid);
    }

    pub fn set_focus(self: &Arc<Self>, sid: Option<String>) {
        self.out.lock().unwrap().focused = sid;
        self.resend_stream();
    }

    pub fn set_visible(self: &Arc<Self>, visible: bool) {
        self.out.lock().unwrap().visible = visible;
        if visible {
            self.resend_stream();
        }
    }

    // ---------- lifecycle ----------

    /// Opens a session, after making its worktree if one is asked for, or putting back the
    /// removed worktree of a conversation being reopened.
    pub async fn create_session(self: &Arc<Self>, mut o: CreateOpts) -> Result<SessionInfo, String> {
        let env_path = crate::engine::shellenv::path().await;
        let mut picked = None;
        if let Some(new) = o.worktree.take() {
            let prefix = self.settings.lock().unwrap().worktree_prefix.clone();
            let (wt, _copied) = worktree::create(env_path, &o.cwd, new.base.as_deref(), &prefix, new.hint.as_deref().unwrap_or("")).await?;
            picked = Some(std::mem::replace(&mut o.cwd, wt.path.clone()));
            self.keep_worktree(wt);
        } else if o.resume.is_some() && !Path::new(&o.cwd).is_dir() {
            if let Some(wt) = self.worktree_at(&o.cwd) {
                worktree::restore(env_path, &wt).await?;
            } else if crate::engine::chats::loose(&o.cwd) {
                // Claude Desktop tidies up its own: the conversation goes on in an empty folder.
                std::fs::create_dir_all(&o.cwd).map_err(|e| e.to_string())?;
            }
        }
        self.create(o, picked.as_deref())
    }

    /// `picked`: the folder to remember in the recent ones, when the session runs in a worktree of it.
    fn create(&self, o: CreateOpts, picked: Option<&str>) -> Result<SessionInfo, String> {
        let cwd = o.cwd.trim().trim_end_matches('/').to_string();
        let cwd = if cwd.is_empty() { "/".to_string() } else { cwd };
        if !std::path::Path::new(&cwd).is_dir() {
            return Err(tr(format!("Folder not found: {cwd}"), format!("Dossier introuvable : {cwd}")));
        }
        let (model, mode, mcp, effort) = {
            let mut s = self.settings.lock().unwrap();
            if !crate::engine::chats::loose(&cwd) {
                s.remember_dir(picked.unwrap_or(&cwd));
            }
            let _ = s.save(&self.config_dir.join("settings.json"));
            let mcp = match o.mcp {
                Some(v) => Some(v),
                None if s.mcp_mode == "selected" => Some(s.mcp_selected.clone()),
                None => None,
            };
            (
                o.model.filter(|m| !m.is_empty()).or_else(|| s.default_model.clone()),
                o.permission_mode.unwrap_or_else(|| s.default_permission_mode.clone()),
                mcp,
                o.effort.filter(|e| !e.is_empty()).or_else(|| s.default_effort.clone()),
            )
        };
        let sid = uuid::Uuid::new_v4().to_string();
        let title_auto = o.title.is_none();
        // Reopening a conversation must not move it up: keep the transcript's date.
        let last_active_ms = o.resume.as_deref().and_then(crate::engine::history::mtime_ms).unwrap_or(0);
        let p = Persisted {
            sid: sid.clone(),
            cli_id: o.resume,
            cwd,
            title: o.title.unwrap_or_else(|| tr("New session", "Nouvelle session").into()),
            model,
            permission_mode: mode,
            mcp,
            effort,
            advisor: o.advisor.filter(|a| !a.is_empty()),
            last_active_ms,
        };
        let session = Session::new(p, title_auto);
        let info = session.info();
        self.sessions.lock().unwrap().insert(sid, session);
        self.persist();
        self.emit(UiEvent::SessionUpdate { session: info.clone() });
        Ok(info)
    }

    /// Returns the stdin of a live process, launching it if needed.
    async fn ensure_live(self: &Arc<Self>, sid: &str) -> Result<Stdin, String> {
        let lock = {
            let map = self.sessions.lock().unwrap();
            let s = map.get(sid).ok_or(tr("Unknown session", "Session inconnue"))?;
            if let Some(p) = &s.proc {
                return Ok(p.stdin.clone());
            }
            s.spawn_lock.clone()
        };
        let _guard = lock.lock().await;
        if let Some(stdin) = self.sessions.lock().unwrap().get(sid).and_then(|s| s.proc.as_ref().map(|p| p.stdin.clone())) {
            return Ok(stdin);
        }

        // Live process limit: suspend the oldest idle session.
        let (max_live, partial, claude_path, all_tools, next_step) = {
            let s = self.settings.lock().unwrap();
            (s.max_live.max(1), s.partial_messages, s.claude_path.clone(), s.all_tools, s.next_step)
        };
        let victim = {
            let map = self.sessions.lock().unwrap();
            let live = map.values().filter(|s| s.proc.is_some()).count();
            if live >= max_live {
                map.values()
                    .filter(|s| s.resting() && s.p.sid != sid)
                    .min_by_key(|s| s.last_active)
                    .map(|s| s.p.sid.clone())
            } else {
                None
            }
        };
        if let Some(v) = victim {
            self.suspend(&v, tr("active session limit", "limite de sessions actives"));
        }

        let claude = crate::engine::shellenv::resolve_claude(claude_path.as_deref())
            .await
            .ok_or(tr("`claude` binary not found: set its path in the settings.", "Binaire `claude` introuvable : indique son chemin dans les réglages."))?;
        let path_env = crate::engine::shellenv::path().await;

        let p = self.sessions.lock().unwrap().get(sid).map(|s| s.p.clone()).ok_or(tr("Session closed", "Session fermée"))?;
        let mut cmd = Command::new(&claude);
        cmd.args([
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--permission-prompt-tool",
            "stdio",
            "--permission-mode",
            &p.permission_mode,
            // Turns nothing off by itself: without it, the CLI refuses to switch a running session to `bypassPermissions`.
            "--allow-dangerously-skip-permissions",
        ]);
        if partial {
            cmd.arg("--include-partial-messages");
        }
        if !all_tools {
            cmd.arg("--disallowedTools").args(crate::engine::settings::HEAVY_TOOLS);
        }
        if let Some(id) = &p.cli_id {
            cmd.args(["--resume", id]);
        }
        if let Some(m) = &p.model {
            cmd.args(["--model", m]);
        }
        if let Some(e) = &p.effort {
            cmd.args(["--effort", e]);
        }
        if let Some(a) = &p.advisor {
            cmd.args(["--advisor", a]);
        }
        if let Some(names) = &p.mcp {
            let file = self.cache_dir.join(format!("mcp-{sid}.json"));
            crate::engine::mcp::write_config(&p.cwd, names, &file).map_err(|e| tr(format!("MCP config: {e}"), format!("Config MCP : {e}")))?;
            cmd.arg("--strict-mcp-config").arg("--mcp-config").arg(&file);
        }
        if crate::engine::simulator::available() {
            cmd.arg("--mcp-config").arg(crate::engine::simulator_tool::CONFIG);
        }
        cmd.arg("--mcp-config").arg(crate::engine::files_tool::CONFIG);
        let mut prompt = format!("{} {}", crate::engine::files_tool::PROMPT, crate::engine::app_tool::PROMPT);
        prompt.push_str(" The user reads the `description` of each Bash command instead of the command itself: write it in the user's language, short and plain, starting with a verb.");
        if next_step {
            prompt = format!("{prompt} {}", crate::engine::next_step::PROMPT);
        }
        if crate::engine::chats::loose(&p.cwd) {
            prompt = format!("{prompt} {}", crate::engine::chats::PROMPT);
        }
        cmd.arg("--append-system-prompt").arg(prompt);
        cmd.current_dir(&p.cwd)
            .env("PATH", path_env)
            // In SDK mode, the CLI offers the `Artifact` tool only if the host asks for it.
            .env("CLAUDE_CODE_ARTIFACT", "1")
            .env_remove("CLAUDECODE")
            .env_remove("CLAUDE_CODE_ENTRYPOINT")
            .env_remove("CLAUDE_CODE_SSE_PORT")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .kill_on_drop(true)
            .process_group(0);

        let mut child = cmd.spawn().map_err(|e| tr(format!("Could not start claude: {e}"), format!("Lancement de claude impossible : {e}")))?;
        let pid = child.id().unwrap_or(0);
        let generation = self.generation.fetch_add(1, Ordering::Relaxed);
        let stdin: Stdin = Arc::new(tokio::sync::Mutex::new(child.stdin.take()));
        let exited = Arc::new(AtomicBool::new(false));
        let stdout = child.stdout.take().ok_or(tr("stdout unavailable", "stdout indisponible"))?;
        let stderr = child.stderr.take().ok_or(tr("stderr unavailable", "stderr indisponible"))?;

        let stderr_ring = {
            let mut map = self.sessions.lock().unwrap();
            let s = map.get_mut(sid).ok_or(tr("Session closed", "Session fermée"))?;
            s.proc = Some(Proc { pid, generation, stdin: stdin.clone(), exited: exited.clone() });
            s.stopping = false;
            s.stderr.lock().unwrap().clear();
            s.stderr.clone()
        };

        let got_output = Arc::new(AtomicBool::new(false));
        let hub = self.clone();
        let sid_out = sid.to_string();
        let seen = got_output.clone();
        crate::engine::rt::spawn(async move {
            let mut lines = BufReader::with_capacity(64 * 1024, stdout).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                if line.is_empty() {
                    continue;
                }
                seen.store(true, Ordering::Relaxed);
                protocol_log(&sid_out, "←", &line);
                if let Ok(v) = serde_json::from_str::<Value>(&line) {
                    hub.handle_line(&sid_out, v);
                }
            }
        });
        // Watchdog: a CLI silent 20 s after launch is reported (not killed).
        let hub = self.clone();
        let sid_dog = sid.to_string();
        let exited_dog = exited.clone();
        crate::engine::rt::spawn(async move {
            tokio::time::sleep(Duration::from_secs(20)).await;
            if !got_output.load(Ordering::Relaxed) && !exited_dog.load(Ordering::SeqCst) {
                let tail = hub.stderr_tail(&sid_dog);
                hub.notice(
                    Some(&sid_dog),
                    "warn",
                    tr(
                        format!(
                            "The CLI has sent nothing for 20 s (pid {pid}). If macOS shows an access request \
                             (Documents, Desktop…) for Better Harness, accept it: the process is waiting for that answer.{tail}"
                        ),
                        format!(
                            "Le CLI n'a rien envoyé depuis 20 s (pid {pid}). Si macOS affiche une demande d'accès \
                             (Documents, Bureau…) pour Better Harness, accepte-la : le processus attend cette réponse.{tail}"
                        ),
                    ),
                );
            }
        });
        crate::engine::rt::spawn(async move {
            let mut lines = BufReader::new(stderr).lines();
            while let Ok(Some(line)) = lines.next_line().await {
                let mut r = stderr_ring.lock().unwrap();
                if r.len() >= STDERR_LINES {
                    r.pop_front();
                }
                r.push_back(line);
            }
        });
        let hub = self.clone();
        let sid_wait = sid.to_string();
        crate::engine::rt::spawn(async move {
            let code = child.wait().await.ok().and_then(|s| s.code());
            exited.store(true, Ordering::SeqCst);
            hub.on_exit(&sid_wait, generation, code);
        });

        let init = control_request(&self.next_req(), json!({ "subtype": "initialize" }));
        write_line(&stdin, &init).await?;
        self.emit_session(sid);
        Ok(stdin)
    }

    fn stderr_tail(&self, sid: &str) -> String {
        let map = self.sessions.lock().unwrap();
        let Some(s) = map.get(sid) else { return String::new() };
        let tail: Vec<String> = s.stderr.lock().unwrap().iter().cloned().collect();
        if tail.is_empty() {
            String::new()
        } else {
            format!("\n{}", tail.join("\n"))
        }
    }

    fn next_req(&self) -> String {
        format!("bh-{}", self.req.fetch_add(1, Ordering::Relaxed))
    }

    fn on_exit(&self, sid: &str, generation: u64, code: Option<i32>) {
        let mut done_perms = Vec::new();
        let report = {
            let mut map = self.sessions.lock().unwrap();
            let Some(s) = map.get_mut(sid) else { return };
            match s.proc.as_ref().map(|p| p.generation) {
                // Old process (suspended then replaced): the state belongs to the new one.
                Some(current) if current != generation => return,
                Some(_) => s.proc = None,
                None => {}
            }
            let was_busy = std::mem::take(&mut s.busy);
            s.unread.clear();
            s.agents.clear();
            done_perms.extend(s.perms.drain().map(|(k, _)| k));
            let expected = std::mem::take(&mut s.stopping);
            if !expected && (code != Some(0) || was_busy) {
                let tail: Vec<String> = s.stderr.lock().unwrap().iter().cloned().collect();
                let code = code.map(|c| c.to_string()).unwrap_or_else(|| "signal".into());
                let tail = if tail.is_empty() { String::new() } else { format!("\n{}", tail.join("\n")) };
                Some(tr(
                    format!("The claude process stopped (code {code}).{tail}"),
                    format!("Le processus claude s'est arrêté (code {code}).{tail}"),
                ))
            } else {
                None
            }
        };
        for rid in done_perms {
            self.emit(UiEvent::PermissionDone { sid: sid.into(), request_id: rid });
        }
        if let Some(text) = report {
            self.notice(Some(sid), "error", text);
        }
        self.clear_stream(sid);
        self.emit_session(sid);
    }

    /// Stops a session's process (stdin closed, then SIGTERM/SIGKILL of the
    /// group). The session stays open and will resume with --resume.
    pub fn suspend(&self, sid: &str, reason: &str) {
        let proc = {
            let mut map = self.sessions.lock().unwrap();
            let Some(s) = map.get_mut(sid) else { return };
            let Some(p) = s.proc.take() else { return };
            s.stopping = true;
            s.busy = false;
            s.unread.clear();
            s.agents.clear();
            p
        };
        if !reason.is_empty() {
            self.notice(
                Some(sid),
                "info",
                tr(
                    format!("Process suspended ({reason}); resumes automatically on the next message."),
                    format!("Processus suspendu ({reason}) ; reprise automatique au prochain message."),
                ),
            );
        }
        crate::engine::rt::spawn(stop_process(proc));
        self.emit_session(sid);
    }

    pub fn close(&self, sid: &str) {
        if let Some(proc) = self.remove_session(sid) {
            crate::engine::rt::spawn(stop_process(proc));
        }
    }

    /// Removes the session and returns its process, which the caller must stop.
    fn remove_session(&self, sid: &str) -> Option<Proc> {
        let proc = self.sessions.lock().unwrap().remove(sid).and_then(|mut s| s.proc.take());
        let _ = std::fs::remove_file(self.cache_dir.join(format!("mcp-{sid}.json")));
        self.clear_stream(sid);
        self.persist();
        self.emit(UiEvent::SessionRemoved { sid: sid.into() });
        proc
    }

    // ---------- worktrees ----------

    pub fn worktrees(&self) -> Vec<Worktree> {
        self.worktrees.lock().unwrap().clone()
    }

    fn worktree_at(&self, path: &str) -> Option<Worktree> {
        self.worktrees.lock().unwrap().iter().find(|w| w.path == path).cloned()
    }

    fn save_worktrees(&self) {
        let list = self.worktrees();
        let path = self.config_dir.join("worktrees.json");
        let tmp = path.with_extension("json.tmp");
        let _ = std::fs::create_dir_all(&self.config_dir)
            .and_then(|_| std::fs::write(&tmp, serde_json::to_vec_pretty(&list).unwrap_or_default()))
            .and_then(|_| std::fs::rename(&tmp, &path));
        self.emit(UiEvent::Worktrees { list });
    }

    fn keep_worktree(&self, wt: Worktree) {
        {
            let mut list = self.worktrees.lock().unwrap();
            list.retain(|w| w.path != wt.path);
            list.push(wt);
        }
        self.save_worktrees();
    }

    fn forget_worktree(&self, path: &str) {
        self.worktrees.lock().unwrap().retain(|w| w.path != path);
        self.save_worktrees();
    }

    /// Worktrees still on disk, with their changes and commits.
    pub async fn worktree_states(&self) -> Vec<worktree::WorktreeState> {
        let env_path = crate::engine::shellenv::path().await;
        let mut out = Vec::new();
        for wt in self.worktrees() {
            let st = worktree::state(env_path, &wt).await;
            if st.exists {
                out.push(st);
            }
        }
        out.sort_by_key(|s| std::cmp::Reverse(s.worktree.created_ms));
        out
    }

    /// Stops the sessions open in a folder and waits for their processes to exit.
    async fn close_in(&self, cwd: &str) {
        let sids: Vec<String> = self.sessions.lock().unwrap().values().filter(|s| s.p.cwd == cwd).map(|s| s.p.sid.clone()).collect();
        for sid in sids {
            if let Some(proc) = self.remove_session(&sid) {
                stop_process(proc).await;
            }
        }
    }

    /// Removes a worktree from disk (its changes go to the Trash). Its conversations close;
    /// reopening one puts the worktree back.
    pub async fn remove_worktree(&self, path: &str) -> Result<(), String> {
        let wt = self.worktree_at(path).ok_or(tr("Unknown worktree.", "Worktree inconnu."))?;
        self.close_in(&wt.path).await;
        worktree::remove(crate::engine::shellenv::path().await, &wt, crate::engine::history::to_trash).await?;
        self.save_worktrees();
        Ok(())
    }

    /// Once its conversation is archived or deleted, a clean worktree goes (nothing is lost: its branch
    /// stays if it holds commits). One with uncommitted changes stays on disk and is returned.
    async fn release_worktree(&self, cwd: Option<String>, forget: bool) -> Option<KeptWorktree> {
        let wt = self.worktree_at(&cwd?)?;
        if self.sessions.lock().unwrap().values().any(|s| s.p.cwd == wt.path) {
            return None;
        }
        let env_path = crate::engine::shellenv::path().await;
        let st = worktree::state(env_path, &wt).await;
        if st.dirty > 0 {
            return Some(KeptWorktree { path: wt.path, branch: wt.branch, dirty: st.dirty });
        }
        if st.exists {
            if let Err(e) = worktree::remove(env_path, &wt, crate::engine::history::to_trash).await {
                self.notice(None, "warn", e);
                return None;
            }
        }
        if forget {
            self.forget_worktree(&wt.path);
        } else {
            self.save_worktrees();
        }
        None
    }

    /// Working folder of a conversation, open or not.
    fn conversation_cwd(&self, cli_id: &str) -> Option<String> {
        let open = self.sessions.lock().unwrap().values().find(|s| s.p.cli_id.as_deref() == Some(cli_id)).map(|s| s.p.cwd.clone());
        open.or_else(|| crate::engine::history::entries(&HashSet::from([cli_id.to_string()])).into_iter().next().map(|e| e.cwd))
    }

    // ---------- CLI commands ----------

    fn remember_commands(&self, cwd: &str, commands: &Value) -> Value {
        let list: Vec<Value> = commands
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|c| {
                        let name = c["name"].as_str()?;
                        let description = c["description"].as_str().map(|d| one_line(d, COMMAND_DESCRIPTION_MAX)).filter(|d| !d.is_empty());
                        Some(json!({ "name": name, "description": description }))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let value = Value::Array(list);
        self.commands.lock().unwrap().insert(cwd.to_string(), (Instant::now(), value.clone()));
        value
    }

    /// The CLI knows what it loaded (user, project and plugin skills): ask it, without
    /// sending it a message. A live session also fills this cache when it starts.
    pub async fn commands(&self, cwd: &str) -> Result<Value, String> {
        if let Some((at, value)) = self.commands.lock().unwrap().get(cwd) {
            if at.elapsed() < COMMANDS_TTL {
                return Ok(value.clone());
            }
        }
        if !std::path::Path::new(cwd).is_dir() {
            return Ok(json!([]));
        }
        let answer = self.initialize(cwd).await?;
        Ok(self.remember_commands(cwd, &answer["commands"]))
    }

    /// Models of the installed CLI, without waiting for a session to send them: after a
    /// `claude update`, the cached list would still be the previous version's.
    pub async fn models(&self, cwd: &str) -> Result<Value, String> {
        let dir = if std::path::Path::new(cwd).is_dir() {
            cwd.to_string()
        } else {
            dirs::home_dir().ok_or(tr("No home folder.", "Pas de dossier personnel."))?.display().to_string()
        };
        let answer = self.initialize(&dir).await?;
        // The same answer gives the commands: "/" won't have to ask again.
        if dir == cwd && answer["commands"].is_array() {
            self.remember_commands(cwd, &answer["commands"]);
        }
        match &answer["models"] {
            models @ Value::Array(_) => Ok(models.clone()),
            _ => Err(tr("The CLI did not list its models.", "Le CLI n'a pas donné ses modèles.").to_string()),
        }
    }

    /// Starts a throwaway `claude` only to read its answer to `initialize` (commands,
    /// models…), without sending it a message.
    async fn initialize(&self, cwd: &str) -> Result<Value, String> {
        let explicit = self.settings.lock().unwrap().claude_path.clone();
        let claude = crate::engine::shellenv::resolve_claude(explicit.as_deref()).await.ok_or(tr("claude CLI not found.", "CLI claude introuvable."))?;
        let mut cmd = Command::new(&claude);
        cmd.args([
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--permission-prompt-tool",
            "stdio",
            "--no-session-persistence",
            "--strict-mcp-config",
            "--mcp-config",
            r#"{"mcpServers":{}}"#,
        ])
        .current_dir(cwd)
        .env("PATH", crate::engine::shellenv::path().await)
        .env_remove("CLAUDECODE")
        .env_remove("CLAUDE_CODE_ENTRYPOINT")
        .env_remove("CLAUDE_CODE_SSE_PORT")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .process_group(0);
        let mut child = cmd.spawn().map_err(|e| tr(format!("Could not start claude: {e}"), format!("Lancement de claude impossible : {e}")))?;
        let pid = child.id().unwrap_or(0);
        let mut stdin = child.stdin.take().ok_or(tr("stdin unavailable", "stdin indisponible"))?;
        let stdout = child.stdout.take().ok_or(tr("stdout unavailable", "stdout indisponible"))?;
        let read = async {
            let request = json!({ "type": "control_request", "request_id": "probe", "request": { "subtype": "initialize" } });
            stdin.write_all(format!("{request}\n").as_bytes()).await.map_err(|e| e.to_string())?;
            let mut lines = BufReader::new(stdout).lines();
            while let Some(line) = lines.next_line().await.map_err(|e| e.to_string())? {
                let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                if v["type"] == "control_response" && v["response"]["request_id"] == "probe" {
                    return Ok(v["response"]["response"].clone());
                }
            }
            Err(tr("The CLI stopped without answering.", "Le CLI s'est arrêté sans répondre.").to_string())
        };
        let answer = tokio::time::timeout(COMMANDS_TIMEOUT, read).await;
        // The process served only for this, along with any children.
        kill_group(pid, libc::SIGTERM);
        answer.map_err(|_| tr("The CLI is taking too long to answer.", "Le CLI met trop de temps à répondre.").to_string())?
    }

    // ---------- archive and deletion ----------

    fn sid_of(&self, cli_id: &str) -> Option<String> {
        let map = self.sessions.lock().unwrap();
        map.iter().find(|(_, s)| s.p.cli_id.as_deref() == Some(cli_id)).map(|(sid, _)| sid.clone())
    }

    pub fn archived(&self) -> HashSet<String> {
        self.archived.lock().unwrap().iter().cloned().collect()
    }

    /// Archives (closing the session open on it) or restores a conversation.
    pub async fn set_archived(&self, cli_id: &str, on: bool) -> Result<Option<KeptWorktree>, String> {
        let ids = {
            let mut set = self.archived.lock().unwrap();
            if on {
                set.insert(cli_id.to_string());
            } else {
                set.remove(cli_id);
            }
            set.clone()
        };
        let path = self.config_dir.join("archived.json");
        let tmp = path.with_extension("json.tmp");
        std::fs::create_dir_all(&self.config_dir)
            .and_then(|_| std::fs::write(&tmp, serde_json::to_vec_pretty(&ids).unwrap_or_default()))
            .and_then(|_| std::fs::rename(&tmp, &path))
            .map_err(|e| e.to_string())?;
        if !on {
            return Ok(None);
        }
        let cwd = self.conversation_cwd(cli_id);
        if let Some(sid) = self.sid_of(cli_id) {
            if let Some(proc) = self.remove_session(&sid) {
                stop_process(proc).await;
            }
        }
        Ok(self.release_worktree(cwd, false).await)
    }

    /// Moves a conversation to the Trash. Its process is stopped for good first:
    /// otherwise its last write would recreate the transcript.
    pub async fn delete_conversation(&self, cli_id: &str) -> Result<Option<KeptWorktree>, String> {
        let cwd = self.conversation_cwd(cli_id);
        if let Some(sid) = self.sid_of(cli_id) {
            if let Some(proc) = self.remove_session(&sid) {
                stop_process(proc).await;
            }
        }
        let id = cli_id.to_string();
        crate::engine::rt::spawn_blocking(move || crate::engine::history::trash(&id)).await.map_err(|e| e.to_string())??;
        self.set_archived(cli_id, false).await?;
        Ok(self.release_worktree(cwd, true).await)
    }

    /// App shutdown: kill all process groups immediately.
    pub fn shutdown_all(&self) {
        let map = self.sessions.lock().unwrap();
        for s in map.values() {
            if let Some(p) = &s.proc {
                kill_group(p.pid, libc::SIGTERM);
            }
        }
    }

    pub async fn supervise(self: Arc<Self>) {
        let mut tick = tokio::time::interval(Duration::from_secs(30));
        loop {
            tick.tick().await;
            let idle = self.settings.lock().unwrap().idle_minutes;
            if idle == 0 {
                continue;
            }
            let limit = Duration::from_secs(idle * 60);
            let victims: Vec<String> = self
                .sessions
                .lock()
                .unwrap()
                .values()
                .filter(|s| s.resting() && s.last_active.elapsed() > limit)
                .map(|s| s.p.sid.clone())
                .collect();
            for v in victims {
                self.suspend(&v, tr("inactivity", "inactivité"));
            }
        }
    }

    /// Keeps the Mac awake while a session works, if the user wants it.
    pub async fn stay_awake(self: Arc<Self>) {
        let mut held = None;
        loop {
            self.stirred.notified().await;
            if held.is_some() && !self.working() {
                tokio::time::sleep(AWAKE_LINGER).await;
            }
            let on = self.working() && self.settings.lock().unwrap().keep_awake;
            if on != held.is_some() {
                held = on.then(Awake::hold);
                self.emit(UiEvent::Awake { on });
            }
        }
    }

    fn working(&self) -> bool {
        self.sessions.lock().unwrap().values().any(Session::working)
    }

    // ---------- actions ----------

    pub async fn send(self: &Arc<Self>, sid: &str, id: &str, text: String) -> Result<(), String> {
        let sent = self.write_message(sid, id, text).await;
        if sent.is_err() {
            if let Some(s) = self.sessions.lock().unwrap().get_mut(sid) {
                s.unread.remove(id);
            }
        }
        sent
    }

    /// Whether this version of the CLI tells when it reads each message.
    pub fn tells_reading(&self) -> bool {
        self.tells_reading.load(Ordering::Relaxed)
    }

    /// Counts a message as sent, before it is written: a turn ending meanwhile must not look like the end.
    pub fn expect(&self, sid: &str, id: &str) {
        if let Some(s) = self.sessions.lock().unwrap().get_mut(sid) {
            s.unread.insert(id.into());
        }
    }

    pub fn expects(&self, sid: &str) -> bool {
        self.sessions.lock().unwrap().get(sid).is_some_and(|s| !s.unread.is_empty())
    }

    /// Takes back a message Claude hasn't read yet. The CLI confirms it with a `cancelled` event.
    pub async fn withdraw(self: &Arc<Self>, sid: &str, id: &str) -> Result<(), String> {
        self.control(sid, json!({ "subtype": "cancel_async_message", "message_uuid": id })).await
    }

    async fn write_message(self: &Arc<Self>, sid: &str, id: &str, text: String) -> Result<(), String> {
        let stdin = self.ensure_live(sid).await?;
        let first_message = {
            let mut map = self.sessions.lock().unwrap();
            let s = map.get_mut(sid).ok_or(tr("Session closed", "Session fermée"))?;
            s.busy = true;
            s.touch();
            let first = s.title_auto;
            if first {
                s.title_auto = false;
                s.p.title = one_line(&text, 60);
            }
            first
        };
        self.persist();
        self.emit_session(sid);
        write_line(&stdin, &user_message(id, &text)).await?;
        if first_message {
            self.name_session(sid, &text);
        }
        Ok(())
    }

    /// The CLI sums up the first message as a short title and writes it into its transcript: it stays on
    /// reopening. On failure, the conversation keeps the start of the message as its title.
    fn name_session(self: &Arc<Self>, sid: &str, first_message: &str) {
        let hub = self.clone();
        let sid = sid.to_string();
        let description: String = first_message.chars().take(TITLE_INPUT_MAX).collect();
        crate::engine::rt::spawn(async move {
            let request = json!({ "subtype": "generate_session_title", "description": description, "persist": true });
            let Ok(Some(response)) = hub.request(&sid, request).await else { return };
            let Some(title) = response["title"].as_str().map(str::trim).filter(|t| !t.is_empty()) else { return };
            match hub.sessions.lock().unwrap().get_mut(&sid) {
                Some(session) => session.p.title = one_line(title, 80),
                None => return,
            }
            hub.persist();
            hub.emit_session(&sid);
        });
    }

    async fn control(self: &Arc<Self>, sid: &str, request: Value) -> Result<(), String> {
        let stdin = {
            let map = self.sessions.lock().unwrap();
            map.get(sid).and_then(|s| s.proc.as_ref().map(|p| p.stdin.clone()))
        };
        match stdin {
            Some(stdin) => write_line(&stdin, &control_request(&self.next_req(), request)).await,
            None => Ok(()),
        }
    }

    /// Control request whose answer is awaited (context, MCP status…).
    /// Returns `None` if no process runs for this session.
    pub async fn request(self: &Arc<Self>, sid: &str, request: Value) -> Result<Option<Value>, String> {
        self.request_within(sid, request, Duration::from_secs(10)).await
    }

    async fn request_within(self: &Arc<Self>, sid: &str, request: Value, limit: Duration) -> Result<Option<Value>, String> {
        self.ask(sid, request, limit).await?.transpose()
    }

    /// Same as `request`, but tells a refusal by the CLI (inner error) from a request left unanswered (outer error).
    async fn ask(self: &Arc<Self>, sid: &str, request: Value, limit: Duration) -> Result<Option<Result<Value, String>>, String> {
        let proc = {
            let map = self.sessions.lock().unwrap();
            map.get(sid).and_then(|s| s.proc.as_ref().map(|p| (p.stdin.clone(), p.exited.clone())))
        };
        let Some((stdin, exited)) = proc else { return Ok(None) };
        let id = self.next_req();
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.pending.lock().unwrap().insert(id.clone(), tx);
        if let Err(e) = write_line(&stdin, &control_request(&id, request)).await {
            self.pending.lock().unwrap().remove(&id);
            return Err(e);
        }
        // A process that stops answers nothing anymore: no need to wait until the limit.
        let gone = async {
            while !exited.load(Ordering::SeqCst) {
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
        };
        let answer = tokio::select! {
            biased;
            answer = tokio::time::timeout(limit, rx) => answer,
            _ = gone => {
                self.pending.lock().unwrap().remove(&id);
                return Err(tr("The CLI stopped without answering.", "Le CLI s'est arrêté sans répondre.").into());
            }
        };
        match answer {
            Ok(Ok(answer)) => Ok(Some(answer)),
            _ => {
                self.pending.lock().unwrap().remove(&id);
                Err(tr("The CLI did not answer.", "Le CLI n'a pas répondu.").into())
            }
        }
    }

    /// Question on the side (`/btw`): the CLI answers from the conversation as it is, even in the middle of a
    /// turn, and keeps nothing of it. `history`: the earlier ones, `[{ question, response }]`.
    /// Checked on CLI 2.1.358; not in its documentation.
    pub async fn ask_aside(self: &Arc<Self>, sid: &str, question: &str, history: Value) -> Result<String, String> {
        let count = |by: isize| {
            if let Some(s) = self.sessions.lock().unwrap().get_mut(sid) {
                s.asides = s.asides.saturating_add_signed(by);
                s.last_active = Instant::now();
            }
        };
        count(1);
        let answer = async {
            self.ensure_live(sid).await?;
            self.request_within(sid, json!({ "subtype": "side_question", "question": question, "history": history }), ASIDE_TIMEOUT).await
        }
        .await;
        count(-1);
        match answer {
            Ok(v) => aside_answer(&v.unwrap_or_default()),
            Err(e) if e.contains("nsupported control request") => Err(tr("This version of the claude CLI can't answer on the side. Update it.", "Cette version du CLI claude ne sait pas répondre en aparté. Mets-la à jour.").into()),
            Err(e) => Err(e),
        }
    }

    pub async fn set_effort(self: &Arc<Self>, sid: &str, effort: Option<String>) -> Result<(), String> {
        let effort = effort.filter(|e| !e.is_empty());
        if let Some(s) = self.sessions.lock().unwrap().get_mut(sid) {
            s.p.effort = effort.clone();
        }
        self.persist();
        self.emit_session(sid);
        // Same mechanism as Claude Desktop: setting applied live, without restarting the CLI.
        self.control(sid, json!({ "subtype": "apply_flag_settings", "settings": { "effortLevel": effort } })).await
    }

    /// Advisor applied live (checked on CLI 2.1.319: `/advisor` reflects the change
    /// without restart or usage); `--advisor` picks it up on the next launch.
    pub async fn set_advisor(self: &Arc<Self>, sid: &str, advisor: Option<String>) -> Result<(), String> {
        let advisor = advisor.filter(|a| !a.is_empty());
        if let Some(s) = self.sessions.lock().unwrap().get_mut(sid) {
            s.p.advisor = advisor.clone();
        }
        self.persist();
        self.emit_session(sid);
        self.control(sid, json!({ "subtype": "apply_flag_settings", "settings": { "advisorModel": advisor } })).await
    }

    pub async fn interrupt(self: &Arc<Self>, sid: &str) -> Result<(), String> {
        self.control(sid, json!({ "subtype": "interrupt" })).await
    }

    pub async fn set_permission_mode(self: &Arc<Self>, sid: &str, mode: String) -> Result<(), String> {
        let previous = match self.sessions.lock().unwrap().get_mut(sid) {
            Some(s) => std::mem::replace(&mut s.p.permission_mode, mode.clone()),
            None => return Ok(()),
        };
        self.persist();
        self.emit_session(sid);
        let answer = self.ask(sid, json!({ "subtype": "set_permission_mode", "mode": mode }), Duration::from_secs(10)).await;
        let error = match answer {
            Ok(None | Some(Ok(_))) => return Ok(()),
            Ok(Some(Err(e))) => {
                // Refused: the CLI is still in the previous mode, so show that one (unless another was picked meanwhile).
                if let Some(s) = self.sessions.lock().unwrap().get_mut(sid).filter(|s| s.p.permission_mode == mode) {
                    s.p.permission_mode = previous;
                }
                self.persist();
                self.emit_session(sid);
                e
            }
            // Unanswered: the CLI may still apply it, and the next launch will.
            Err(e) => e,
        };
        // Not tied to the conversation: there, an error ends the turn in progress.
        self.notice(None, "error", tr(format!("Permission mode not changed: {error}"), format!("Mode d'autorisation non modifié : {error}")));
        Err(error)
    }

    pub async fn set_model(self: &Arc<Self>, sid: &str, model: Option<String>) -> Result<(), String> {
        let model = model.filter(|m| !m.is_empty());
        if let Some(s) = self.sessions.lock().unwrap().get_mut(sid) {
            s.p.model = model.clone();
        }
        self.persist();
        self.emit_session(sid);
        self.control(sid, json!({ "subtype": "set_model", "model": model })).await
    }

    pub async fn respond_permission(
        self: &Arc<Self>,
        sid: &str,
        request_id: &str,
        decision: &str,
        message: Option<String>,
        answers: Option<Value>,
    ) -> Result<(), String> {
        let (mut perm, stdin) = {
            let mut map = self.sessions.lock().unwrap();
            let s = map.get_mut(sid).ok_or(tr("Session closed", "Session fermée"))?;
            s.touch();
            let perm = s.perms.remove(request_id).ok_or(tr("Request already handled", "Demande déjà traitée"))?;
            (perm, s.proc.as_ref().map(|p| p.stdin.clone()).ok_or(tr("Process stopped", "Processus arrêté"))?)
        };
        if let Some(site) = perm.site.take().filter(|_| decision != "deny") {
            self.trusted.lock().unwrap().entry(sid.into()).or_default().insert(site);
        }
        // Answers to `AskUserQuestion`: the CLI reads them from the tool input.
        if let Some(a) = answers {
            perm.input["answers"] = a;
        }
        let mut resp = match decision {
            "deny" => json!({
                "behavior": "deny",
                "message": message.unwrap_or_else(|| "The user denied this action.".into()),
            }),
            _ => json!({ "behavior": "allow", "updatedInput": perm.input }),
        };
        if decision == "always" {
            if let Some(sug) = perm.suggestions {
                resp["updatedPermissions"] = sug;
            }
        }
        if let Some(id) = perm.tool_use_id {
            resp["toolUseID"] = json!(id);
        }
        self.emit(UiEvent::PermissionDone { sid: sid.into(), request_id: request_id.into() });
        self.emit_session(sid);
        write_line(&stdin, &control_success(request_id, resp)).await
    }

    // ---------- incoming protocol ----------

    fn reply_async(self: &Arc<Self>, sid: &str, msg: Value) {
        let stdin = {
            let map = self.sessions.lock().unwrap();
            map.get(sid).and_then(|s| s.proc.as_ref().map(|p| p.stdin.clone()))
        };
        if let Some(stdin) = stdin {
            crate::engine::rt::spawn(async move {
                let _ = write_line(&stdin, &msg).await;
            });
        }
    }

    fn handle_line(self: &Arc<Self>, sid: &str, v: Value) {
        let ty = v.get("type").and_then(Value::as_str).unwrap_or("");
        let parent = v.get("parent_tool_use_id").and_then(Value::as_str).map(str::to_string);
        match ty {
            "stream_event" => {
                if parent.is_some() {
                    return;
                }
                let ev = &v["event"];
                if ev["type"] == "content_block_delta" {
                    let d = &ev["delta"];
                    match d["type"].as_str() {
                        Some("text_delta") => self.push_delta(sid, d["text"].as_str().unwrap_or(""), false),
                        Some("thinking_delta") => self.push_delta(sid, d["thinking"].as_str().unwrap_or(""), true),
                        _ => {}
                    }
                }
            }
            "assistant" => {
                let msg = &v["message"];
                if parent.is_none() {
                    self.clear_stream(sid);
                }
                let blocks = assistant_blocks(&msg["content"]);
                if !blocks.is_empty() {
                    self.emit(UiEvent::Assistant {
                        sid: sid.into(),
                        id: msg["id"].as_str().unwrap_or("").into(),
                        parent,
                        blocks,
                    });
                }
            }
            "user" => {
                let Some(arr) = v["message"]["content"].as_array() else { return };
                let artifact = crate::engine::protocol::artifact_ref(v.get("tool_use_result"));
                for b in arr {
                    if b["type"] != "tool_result" {
                        continue;
                    }
                    let raw = tool_result_text(&b["content"]);
                    let (text, truncated) = truncate_middle(&raw, TOOL_RESULT_MAX);
                    self.emit(UiEvent::ToolResult {
                        sid: sid.into(),
                        tool_use_id: b["tool_use_id"].as_str().unwrap_or("").into(),
                        parent: parent.clone(),
                        is_error: b["is_error"].as_bool().unwrap_or(false),
                        text,
                        truncated,
                        artifact: artifact.clone(),
                    });
                }
            }
            "result" => {
                if let Some(s) = self.sessions.lock().unwrap().get_mut(sid) {
                    s.busy = self.tells_reading() && !s.unread.is_empty();
                    s.touch();
                }
                self.clear_stream(sid);
                let u = &v["usage"];
                let tokens_in = ["input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"]
                    .iter()
                    .map(|k| u[k].as_u64().unwrap_or(0))
                    .sum();
                self.emit(UiEvent::Result {
                    sid: sid.into(),
                    is_error: v["is_error"].as_bool().unwrap_or(false),
                    subtype: v["subtype"].as_str().unwrap_or("").into(),
                    text: v["result"].as_str().map(str::to_string),
                    duration_ms: v["duration_ms"].as_u64().unwrap_or(0),
                    cost_usd: v["total_cost_usd"].as_f64().unwrap_or(0.0),
                    turns: v["num_turns"].as_u64().unwrap_or(0),
                    input_tokens: tokens_in,
                    output_tokens: u["output_tokens"].as_u64().unwrap_or(0),
                });
                self.persist();
                self.emit_session(sid);
            }
            "system" => match v["subtype"].as_str().unwrap_or("") {
                "init" => {
                    let cli_id = v["session_id"].as_str().map(str::to_string);
                    let model = v["model"].as_str().unwrap_or("").to_string();
                    let changed = match self.sessions.lock().unwrap().get_mut(sid) {
                        Some(s) => {
                            // Each turn opens with it, those Claude starts by itself on an agent's report included.
                            s.busy = s.proc.is_some();
                            let new = cli_id.is_some() && s.p.cli_id != cli_id;
                            if new {
                                s.p.cli_id = cli_id;
                            }
                            new
                        }
                        None => false,
                    };
                    if changed {
                        self.persist();
                    }
                    let mcp = v["mcp_servers"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .map(|m| McpStatus {
                                    name: m["name"].as_str().unwrap_or("").into(),
                                    status: m["status"].as_str().unwrap_or("").into(),
                                })
                                .collect()
                        })
                        .unwrap_or_default();
                    let tools = v["tools"].as_array().map(Vec::len).unwrap_or(0);
                    self.emit(UiEvent::Init { sid: sid.into(), model, tools, mcp });
                    self.emit_session(sid);
                }
                "status" => self.emit(UiEvent::Status {
                    sid: sid.into(),
                    status: v["status"].as_str().map(str::to_string),
                }),
                "background_tasks_changed" => {
                    if let Some(s) = self.sessions.lock().unwrap().get_mut(sid).filter(|s| s.proc.is_some()) {
                        s.agents = agents_among(&v["tasks"]);
                    }
                    self.emit_session(sid);
                }
                "task_started" | "task_notification" => {
                    if let Some(ev) = agent_event(sid, &v) {
                        self.emit(ev);
                    }
                }
                "compact_boundary" => self.notice(Some(sid), "info", tr("Context compacted by the CLI.", "Contexte compacté par le CLI.")),
                "api_retry" | "api_error" => {
                    let detail = one_line(&v.to_string(), 200);
                    self.notice(Some(sid), "warn", tr(format!("API error, retrying: {detail}"), format!("Erreur API, nouvelle tentative : {detail}")))
                }
                _ => {}
            },
            "control_request" => {
                let rid = v["request_id"].as_str().unwrap_or("").to_string();
                let req = &v["request"];
                if req["subtype"] == "can_use_tool" {
                    let tool_name = req["tool_name"].as_str().unwrap_or("?").to_string();
                    let input = req["input"].clone();
                    let leave = crate::engine::app_tool::name_of(&tool_name).map(|name| {
                        let cwd = self.sessions.lock().unwrap().get(sid).map(|s| s.p.cwd.clone()).unwrap_or_default();
                        let page = self.pages.lock().unwrap().get(&cwd).cloned();
                        let trusted = self.trusted.lock().unwrap().get(sid).cloned().unwrap_or_default();
                        crate::engine::app_tool::leave(name, &input, page.as_deref(), &trusted)
                    });
                    let free = matches!(leave, Some(crate::engine::app_tool::Leave::Free));
                    let site = if let Some(crate::engine::app_tool::Leave::Ask(site)) = leave { site } else { None };
                    // Showing a file or the next-step box changes nothing and tells the model nothing: no prompt.
                    if free || tool_name == crate::engine::files_tool::TOOL || tool_name == crate::engine::next_step::TOOL {
                        let mut resp = json!({ "behavior": "allow", "updatedInput": input });
                        if let Some(id) = req["tool_use_id"].as_str() {
                            resp["toolUseID"] = json!(id);
                        }
                        self.reply_async(sid, control_success(&rid, resp));
                        return;
                    }
                    let suggestions = req.get("permission_suggestions").filter(|s| s.as_array().is_some_and(|a| !a.is_empty())).cloned();
                    let shown = match (tool_name.as_str(), input["command"].as_str()) {
                        ("Bash", Some(c)) => c.to_string(),
                        _ => serde_json::to_string_pretty(&input).unwrap_or_default(),
                    };
                    let shown = truncate_middle(&shown, crate::engine::protocol::tool_input_max(&tool_name)).0;
                    let ev = UiEvent::Permission {
                        sid: sid.into(),
                        request_id: rid.clone(),
                        tool_name,
                        title: req["title"].as_str().map(str::to_string),
                        description: req["description"]
                            .as_str()
                            .or(req["decision_reason"].as_str())
                            .map(str::to_string),
                        input: shown,
                        can_always: suggestions.is_some(),
                    };
                    if let Some(s) = self.sessions.lock().unwrap().get_mut(sid) {
                        s.perms.insert(
                            rid,
                            PendingPerm {
                                site,
                                input,
                                suggestions,
                                tool_use_id: req["tool_use_id"].as_str().map(str::to_string),
                                agent: req["agent_id"].as_str().map(str::to_string),
                            },
                        );
                    }
                    self.emit(ev);
                    self.emit_session(sid);
                } else if req["subtype"] == "mcp_message" && req["server_name"] == crate::engine::simulator_tool::SERVER {
                    let (hub, sid, message) = (self.clone(), sid.to_string(), req["message"].clone());
                    crate::engine::rt::spawn(async move {
                        let response = crate::engine::simulator_tool::handle(hub.simulator(), &message).await;
                        hub.reply_async(&sid, control_success(&rid, json!({ "mcp_response": response })));
                    });
                } else if req["subtype"] == "mcp_message" && req["server_name"] == crate::engine::files_tool::SERVER && req["message"]["method"] == "tools/call" && is_pane_tool(&req["message"]["params"]["name"]) {
                    let (hub, sid, message) = (self.clone(), sid.to_string(), req["message"].clone());
                    let cwd = self.sessions.lock().unwrap().get(&sid).map(|s| s.p.cwd.clone()).unwrap_or_default();
                    crate::engine::rt::spawn(async move {
                        let (reply, answer) = crate::engine::events::Reply::new();
                        let params = &message["params"];
                        hub.emit(UiEvent::Ask { sid: sid.clone(), cwd, tool: params["name"].as_str().unwrap_or("").into(), args: params["arguments"].clone(), reply });
                        let answer = match tokio::time::timeout(PANE_TIMEOUT, answer).await {
                            Ok(Ok(answer)) => answer,
                            Ok(Err(_)) => Err("The pane was closed before it answered.".into()),
                            Err(_) => Err("The pane did not answer in time.".into()),
                        };
                        let result = match answer {
                            Ok(content) => json!({ "content": content }),
                            Err(text) => json!({ "content": [{ "type": "text", "text": text }], "isError": true }),
                        };
                        hub.reply_async(&sid, control_success(&rid, json!({ "mcp_response": { "jsonrpc": "2.0", "id": message["id"], "result": result } })));
                    });
                } else if req["subtype"] == "mcp_message" && req["server_name"] == crate::engine::files_tool::SERVER {
                    let cwd = self.sessions.lock().unwrap().get(sid).map(|s| s.p.cwd.clone()).unwrap_or_default();
                    let next_step = self.settings.lock().unwrap().next_step;
                    let response = crate::engine::files_tool::handle(&cwd, &req["message"], next_step);
                    self.reply_async(sid, control_success(&rid, json!({ "mcp_response": response })));
                } else {
                    // hook_callback, mcp_message (other servers), elicitation… not supported:
                    // answer with an error so the CLI never blocks.
                    self.reply_async(sid, control_error(&rid, "not supported by better-harness"));
                }
            }
            "control_response" => {
                let r = &v["response"];
                let rid = r["request_id"].as_str().unwrap_or("");
                let waiter = self.pending.lock().unwrap().remove(rid);
                if let Some(tx) = waiter {
                    let out = if r["subtype"] == "error" {
                        Err(r["error"].as_str().unwrap_or(tr("CLI error", "erreur du CLI")).to_string())
                    } else {
                        Ok(r["response"].clone())
                    };
                    let _ = tx.send(out);
                } else if r["response"].get("models").is_some() {
                    // Answer to `initialize`: the real list of models and effort levels.
                    let cwd = self.sessions.lock().unwrap().get(sid).map(|s| s.p.cwd.clone());
                    if let (Some(cwd), true) = (cwd, r["response"]["commands"].is_array()) {
                        self.remember_commands(&cwd, &r["response"]["commands"]);
                    }
                    self.emit(UiEvent::Capabilities {
                        sid: sid.into(),
                        models: r["response"]["models"].clone(),
                        plan: r["response"]["account"]["subscriptionType"].as_str().map(str::to_string),
                    });
                }
            }
            "control_cancel_request" => {
                let rid = v["request_id"].as_str().unwrap_or("").to_string();
                if let Some(s) = self.sessions.lock().unwrap().get_mut(sid) {
                    s.perms.remove(&rid);
                }
                self.emit(UiEvent::PermissionDone { sid: sid.into(), request_id: rid });
                self.emit_session(sid);
            }
            "command_lifecycle" => {
                self.tells_reading.store(true, Ordering::Relaxed);
                let (sid, id) = (sid.to_string(), v["command_uuid"].as_str().unwrap_or("").to_string());
                let state = v["state"].as_str().unwrap_or("");
                if state == "queued" {
                    return;
                }
                let known = self.sessions.lock().unwrap().get_mut(&sid).is_some_and(|s| s.unread.remove(&id));
                match state {
                    "cancelled" if known => self.emit(UiEvent::Dropped { sid, id }),
                    _ if known => self.emit(UiEvent::Taken { sid, id }),
                    _ => {}
                }
            }
            "rate_limit_event" => {
                let i = &v["rate_limit_info"];
                self.emit(UiEvent::RateLimit {
                    sid: sid.into(),
                    status: i["status"].as_str().unwrap_or("").into(),
                    resets_at: i["resetsAt"].as_i64(),
                    window: i["rateLimitType"].as_str().map(str::to_string),
                    windows: Some(i["unifiedWindows"].clone()).filter(Value::is_object),
                });
            }
            _ => {}
        }
    }
}

/// Protocol log, enabled by the environment variable BH_PROTOCOL_LOG=<file>
/// (then launch the binary directly: `…/Better Harness.app/Contents/MacOS/better-harness`).
fn protocol_log(sid: &str, dir: &str, line: &str) {
    static PATH: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    let Some(path) = PATH.get_or_init(|| std::env::var_os("BH_PROTOCOL_LOG").map(PathBuf::from)) else { return };
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let short = &sid[..sid.len().min(8)];
        let _ = writeln!(f, "{} {short} {dir} {}", now_ms(), crate::engine::protocol::one_line(line, 2000));
    }
}

async fn write_line(stdin: &Stdin, v: &Value) -> Result<(), String> {
    let mut line = serde_json::to_vec(v).map_err(|e| e.to_string())?;
    protocol_log("-", "→", &String::from_utf8_lossy(&line));
    line.push(b'\n');
    let mut g = stdin.lock().await;
    let w = g.as_mut().ok_or(tr("Process stopped", "Processus arrêté"))?;
    w.write_all(&line).await.map_err(|e| tr(format!("Could not write to claude: {e}"), format!("Écriture vers claude impossible : {e}")))?;
    w.flush().await.map_err(|e| e.to_string())
}

fn kill_group(pid: u32, sig: i32) {
    if pid > 1 {
        // pgid == pid thanks to process_group(0): also kills the child MCP servers.
        unsafe {
            libc::kill(-(pid as i32), sig);
        }
    }
}

/// The agents of a `background_tasks_changed`, which lists all that runs in the background (checked on
/// CLI 2.1.358). Commands don't count as work: a dev server never ends.
fn agents_among(tasks: &Value) -> HashSet<String> {
    let agent = |t: &&Value| matches!(t["task_type"].as_str(), Some("local_agent" | "local_workflow"));
    tasks.as_array().into_iter().flatten().filter(agent).filter_map(|t| t["task_id"].as_str().map(str::to_string)).collect()
}

/// The start or the end of an agent. An agent in the background gives its tool result as soon as it is
/// launched: only its `task_notification` says it is over (checked on CLI 2.1.358). Commands send the same
/// messages; the end of one doesn't say what it was, and matches no agent.
fn agent_event(sid: &str, v: &Value) -> Option<UiEvent> {
    let done = match v["subtype"].as_str()? {
        "task_started" if v["task_type"] == "local_agent" => None,
        "task_notification" => Some(v["status"] == "completed"),
        _ => return None,
    };
    // Stopped, it has none: the summary is then the name of its mission.
    let report = v["summary"].as_str().filter(|_| done == Some(true)).map(str::to_string);
    Some(UiEvent::Agent { sid: sid.into(), task: v["task_id"].as_str()?.into(), call: v["tool_use_id"].as_str().unwrap_or("").into(), done, report })
}

/// A `synthetic` answer doesn't come from the model: the CLI says why it has none.
fn aside_answer(v: &Value) -> Result<String, String> {
    match v["response"].as_str().map(str::trim).filter(|t| !t.is_empty()) {
        Some(text) if v["synthetic"] == true => Err(text.into()),
        Some(text) => Ok(text.into()),
        None => Err(tr("Claude gave no answer.", "Claude n'a pas donné de réponse.").into()),
    }
}

async fn stop_process(p: Proc) {
    // 1. Close stdin: the CLI exits cleanly (transcript written to disk).
    p.stdin.lock().await.take();
    for (wait, sig) in [(Duration::from_secs(4), libc::SIGTERM), (Duration::from_secs(2), libc::SIGKILL)] {
        let deadline = tokio::time::Instant::now() + wait;
        while !p.exited.load(Ordering::SeqCst) && tokio::time::Instant::now() < deadline {
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        if p.exited.load(Ordering::SeqCst) {
            // The CLI exited; clean up any orphaned MCP children of the group.
            kill_group(p.pid, libc::SIGTERM);
            return;
        }
        kill_group(p.pid, sig);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        let p = json!({ "sid": "s", "cwd": "/", "title": "", "permissionMode": "default" });
        Session::new(serde_json::from_value(p).unwrap(), false)
    }

    fn ask(s: &mut Session, id: &str, agent: Option<&str>) {
        s.perms.insert(id.into(), PendingPerm { site: None, input: Value::Null, suggestions: None, tool_use_id: None, agent: agent.map(str::to_string) });
    }

    #[test]
    fn works_until_it_ends_or_waits_for_the_user() {
        let mut s = session();
        assert!(!s.working());
        s.busy = true;
        assert!(s.working());
        // Claude asks, or an agent it waits for.
        for agent in [None, Some("inline")] {
            ask(&mut s, "p", agent);
            assert!(!s.working(), "{agent:?}");
            s.perms.clear();
        }
    }

    #[test]
    fn agents_in_the_background_are_work_too() {
        let tasks = json!([{ "task_id": "a", "task_type": "local_agent" }, { "task_id": "b", "task_type": "local_agent" }, { "task_id": "server", "task_type": "local_bash" }]);
        let mut s = session();
        s.agents = agents_among(&tasks);
        assert_eq!(s.agents, HashSet::from(["a".to_string(), "b".into()]));
        assert!(s.working());
        // One asks: the other goes on, then Claude does.
        ask(&mut s, "p", Some("a"));
        assert!(s.working());
        s.agents.remove("b");
        assert!(!s.working());
        s.busy = true;
        assert!(s.working());
        assert!(agents_among(&json!([])).is_empty());
    }

    #[test]
    fn an_agent_is_over_when_its_task_is() {
        let read = |v: Value| agent_event("s", &v).map(|ev| if let UiEvent::Agent { task, call, done, report, .. } = ev { (task, call, done, report) } else { panic!() });
        let of = |done| Some(("t".to_string(), "c".to_string(), done, (done == Some(true)).then(|| "All good.".to_string())));
        assert_eq!(read(json!({ "subtype": "task_started", "task_type": "local_agent", "task_id": "t", "tool_use_id": "c", "is_backgrounded": true })), of(None));
        assert_eq!(read(json!({ "subtype": "task_started", "task_type": "local_bash", "task_id": "t", "tool_use_id": "c" })), None);
        for (status, ok) in [("completed", true), ("failed", false), ("stopped", false)] {
            assert_eq!(read(json!({ "subtype": "task_notification", "task_id": "t", "tool_use_id": "c", "status": status, "summary": "All good." })), of(Some(ok)));
        }
    }

    #[test]
    fn reads_the_answer_on_the_side() {
        assert_eq!(aside_answer(&json!({ "response": " src/hub.rs\n", "synthetic": false })), Ok("src/hub.rs".into()));
        assert_eq!(aside_answer(&json!({ "response": "No answer available.", "synthetic": true })), Err("No answer available.".into()));
        assert!(aside_answer(&json!({ "response": null })).is_err());
        assert!(aside_answer(&Value::Null).is_err());
    }

    /// Like the real CLI: `bypassPermissions` is refused unless the launch allowed it. `auto` is always refused.
    const FAKE_CLAUDE: &str = r#"#!/bin/sh
allowed=no
for a in "$@"; do [ "$a" = --allow-dangerously-skip-permissions ] && allowed=yes; done
while read -r line; do
  id=$(printf '%s' "$line" | sed 's/.*"request_id":"\([^"]*\)".*/\1/')
  refused=no
  case "$line" in
    *'"mode":"auto"'*) refused=yes ;;
    *'"mode":"bypassPermissions"'*) [ $allowed = yes ] || refused=yes ;;
  esac
  if [ $refused = yes ]; then
    printf '{"type":"control_response","response":{"subtype":"error","request_id":"%s","error":"not available"}}\n' "$id"
  else
    printf '{"type":"control_response","response":{"subtype":"success","request_id":"%s","response":{}}}\n' "$id"
  fi
done
"#;

    #[tokio::test]
    async fn switches_the_mode_of_a_running_session_or_says_why_not() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("bh-hub-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let bin = dir.join("claude");
        std::fs::write(&bin, FAKE_CLAUDE).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

        let hub = Hub::new(dir.join("config"), dir.join("cache"));
        hub.settings.lock().unwrap().claude_path = Some(bin.display().to_string());
        let (tx, mut events) = tokio::sync::mpsc::unbounded_channel();
        hub.set_channel(tx);
        let opts = json!({ "cwd": dir, "permissionMode": "default" });
        let sid = hub.create_session(serde_json::from_value(opts).unwrap()).await.unwrap().sid;
        hub.ensure_live(&sid).await.unwrap();
        let mode = || hub.list()[0].permission_mode.clone();

        assert_eq!(hub.set_permission_mode(&sid, "bypassPermissions".into()).await, Ok(()));
        assert_eq!(mode(), "bypassPermissions");

        assert_eq!(hub.set_permission_mode(&sid, "auto".into()).await, Err("not available".into()));
        assert_eq!(mode(), "bypassPermissions");
        let mut said = false;
        while let Ok(ev) = events.try_recv() {
            said |= matches!(ev, UiEvent::Notice { sid: None, text, .. } if text.contains("not available"));
        }
        assert!(said);

        hub.close(&sid);
        let _ = std::fs::remove_dir_all(dir);
    }
}
