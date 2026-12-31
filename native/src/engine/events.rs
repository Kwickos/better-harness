//! Events sent to the UI. They are compact projections of the CLI's stream-json
//! messages: the UI never receives the raw (sometimes huge) JSON.

use serde::Serialize;

#[derive(Clone, Serialize)]
#[serde(tag = "t", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Block {
    Text { text: String },
    Thinking { text: String },
    Tool { id: String, name: String, summary: String, input: String },
    /// Files Claude shows, already looked at on the disk.
    Files { files: Vec<crate::engine::files_tool::Attachment>, size: String, caption: String },
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpStatus {
    pub name: String,
    pub status: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionInfo {
    pub sid: String,
    pub cli_id: Option<String>,
    pub cwd: String,
    pub title: String,
    pub model: Option<String>,
    pub permission_mode: String,
    /// idle | starting | ready | busy | suspended
    pub state: String,
    pub pid: Option<u32>,
    pub mcp_label: String,
    pub effort: Option<String>,
    pub advisor: Option<String>,
    pub last_active_ms: u64,
    pub pending_permissions: usize,
}

#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ProcStat {
    pub rss_mb: f64,
    pub cpu: f32,
    pub procs: usize,
}

#[derive(Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct MetricsSnapshot {
    pub harness: ProcStat,
    pub sessions: Vec<(String, ProcStat)>,
    pub total_rss_mb: f64,
}

/// A published artifact: its address on claude.ai and, if it comes from a file, the local file.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactRef {
    pub url: String,
    pub title: Option<String>,
    pub path: Option<String>,
}

/// What a tool gives back: MCP content, or what went wrong.
pub type Answer = Result<serde_json::Value, String>;

/// The way back to the tool call. Dropped without an answer, the call ends on an error.
#[derive(Clone)]
pub struct Reply(std::sync::Arc<std::sync::Mutex<Option<tokio::sync::oneshot::Sender<Answer>>>>);

impl Reply {
    pub fn new() -> (Self, tokio::sync::oneshot::Receiver<Answer>) {
        let (tx, rx) = tokio::sync::oneshot::channel();
        (Self(std::sync::Arc::new(std::sync::Mutex::new(Some(tx)))), rx)
    }
    pub fn send(&self, answer: Answer) {
        if let Some(tx) = self.0.lock().unwrap().take() {
            let _ = tx.send(answer);
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum UiEvent {
    SessionUpdate {
        session: SessionInfo,
    },
    SessionRemoved {
        sid: String,
    },
    Init {
        sid: String,
        model: String,
        tools: usize,
        mcp: Vec<McpStatus>,
    },
    /// Text being generated (coalesced on the Rust side). `replace` = replace
    /// the whole displayed buffer (after a focus change).
    Delta {
        sid: String,
        text: String,
        thinking: bool,
        replace: bool,
    },
    Assistant {
        sid: String,
        id: String,
        parent: Option<String>,
        blocks: Vec<Block>,
    },
    ToolResult {
        sid: String,
        tool_use_id: String,
        parent: Option<String>,
        is_error: bool,
        text: String,
        truncated: bool,
        /// Present when the structured result points to an artifact (`Artifact` tool).
        artifact: Option<ArtifactRef>,
    },
    /// An agent the CLI follows as a task: at work (`done` is None), or over.
    Agent {
        sid: String,
        /// Stays the same when a message wakes the agent up.
        task: String,
        /// The tool call that started it, or woke it up.
        call: String,
        done: Option<bool>,
        /// Its last words. For an agent Claude waits for, they come nowhere else.
        report: Option<String>,
    },
    User {
        sid: String,
        text: String,
    },
    /// A message sent while Claude was working has now been read.
    Taken {
        sid: String,
        id: String,
    },
    /// A waiting message was withdrawn before being read.
    Dropped {
        sid: String,
        id: String,
    },
    /// Read back from the history: a message that joined a turn already `ms` old.
    Joined {
        sid: String,
        text: String,
        ms: u64,
    },
    Permission {
        sid: String,
        request_id: String,
        tool_name: String,
        title: Option<String>,
        description: Option<String>,
        input: String,
        can_always: bool,
    },
    PermissionDone {
        sid: String,
        request_id: String,
    },
    Status {
        sid: String,
        status: Option<String>,
    },
    RateLimit {
        sid: String,
        status: String,
        resets_at: Option<i64>,
        window: Option<String>,
        /// The account's limit windows (`unifiedWindows`): used share, from 0 to 1, and reset.
        windows: Option<serde_json::Value>,
    },
    Result {
        sid: String,
        is_error: bool,
        subtype: String,
        text: Option<String>,
        duration_ms: u64,
        cost_usd: f64,
        turns: u64,
        input_tokens: u64,
        output_tokens: u64,
    },
    Notice {
        sid: Option<String>,
        level: String,
        text: String,
    },
    /// Available models (answer to `initialize`), with their effort levels.
    Capabilities {
        sid: String,
        models: serde_json::Value,
        plan: Option<String>,
    },
    Server {
        server: crate::engine::servers::ServerInfo,
    },
    ServerLog {
        key: String,
        lines: Vec<String>,
    },
    /// `key`: the folder whose browser it is.
    Browser {
        key: String,
        tab: u64,
        url: String,
        loading: bool,
    },
    BrowserTitle {
        key: String,
        tab: u64,
        title: String,
    },
    /// The page asked for a new window.
    BrowserGo {
        key: String,
        tab: u64,
        url: String,
    },
    /// The simulator's bridge: `ready`, `no-input`, `agent` (Claude took it), `ended` or `error`.
    Simulator {
        udid: String,
        state: String,
        message: Option<String>,
    },
    /// The app's own updates.
    Update {
        state: crate::engine::updates::UpdateState,
    },
    CliUpdate {
        state: crate::engine::cli_updates::CliUpdateState,
    },
    /// The app keeps the Mac awake, or lets it sleep again.
    Awake {
        on: bool,
    },
    /// Claude uses one of the window's panes, as the user would: the window answers.
    Ask {
        sid: String,
        cwd: String,
        tool: String,
        args: serde_json::Value,
        #[serde(skip)]
        reply: Reply,
    },
    /// The conversations' worktrees changed (made, removed).
    Worktrees {
        list: Vec<crate::engine::worktree::Worktree>,
    },
}
