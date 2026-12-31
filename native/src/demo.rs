//! `BH_DEMO=1`: a scripted conversation, to look at the window without starting the CLI.

use crate::app::{Changes, Shell, diff_lines, now_ms};
use crate::engine::events::{Block, SessionInfo, UiEvent};
use crate::engine::git::{GitFile, GitStatus};
use crate::engine::history::HistoryEntry;
use crate::engine::servers::ServerInfo;
use crate::engine::simulator::SimDevice;
use gpui_kit::*;
use serde_json::json;
use std::rc::Rc;
use std::time::Duration;

fn session(sid: &str, title: &str, dir: &str, state: &str, min: u64, perms: usize) -> SessionInfo {
    SessionInfo {
        sid: sid.into(),
        cli_id: Some(sid.into()),
        cwd: format!("/Users/demo/Code/{dir}"),
        title: title.into(),
        model: Some("claude-opus-5-6".into()),
        permission_mode: "default".into(),
        state: state.into(),
        pid: None,
        mcp_label: String::new(),
        effort: Some("xhigh".into()),
        advisor: None,
        last_active_ms: now_ms() - min * 60_000,
        pending_permissions: perms,
    }
}

pub fn fill(s: &mut Shell, cx: &mut Context<Shell>) {
    s.sessions = vec![
        session("d1", "Corriger la redirection après connexion", "studio-site", "busy", 2, 1),
        session("d2", "Migrer la base de facturation", "billing-api", "busy", 0, 0),
    ];
    s.history = [
        ("Refaire le champ de saisie", "better-harness", 34),
        ("Menu mobile qui se ferme tout seul", "studio-site", 180),
        ("Avoirs partiels", "billing-api", 1500),
        ("Convertir les images en AVIF", "studio-site", 2900),
        ("Script de sauvegarde des photos", "scripts", 7300),
        ("Réduire la mémoire au démarrage", "better-harness", 9000),
        ("Export comptable mensuel", "billing-api", 21000),
    ]
    .iter()
    .enumerate()
    .map(|(i, (t, d, min))| HistoryEntry { cli_id: format!("h{i}"), cwd: format!("/Users/demo/Code/{d}"), title: (*t).into(), mtime_ms: now_ms() - min * 60_000, size: 0 })
    .collect();
    for (i, (title, min)) in [("Idées de noms pour un café", 90), ("Expliquer le théorème de Bayes", 1300), ("Affiche pour la kermesse", 4000)].iter().enumerate() {
        s.history.push(HistoryEntry { cli_id: format!("c{i}"), cwd: format!("/Users/demo/Library/Application Support/x/chats/2026-12-2{i}-aaaaaa"), title: (*title).into(), mtime_ms: now_ms() - min * 60_000, size: 0 });
    }
    s.context.insert("new".into(), (84_000, 200_000));
    s.prefs.limits = vec![("five_hour".into(), 0.72, now_ms() as i64 / 1000 + 7800), ("seven_day".into(), 0.61, now_ms() as i64 / 1000 + 260_000)];
    s.live.insert("/Users/demo/Code/better-harness#web".into());
    s.awake = true;
    s.refresh(cx);
}

pub fn start(s: &mut Shell, text: String, cwd: String, window: &mut Window, cx: &mut Context<Shell>) {
    let title: String = text.chars().take(60).collect();
    s.sessions.insert(0, SessionInfo { cwd, ..session("new", &title, "", "busy", 0, 0) });
    s.show("new".into(), window, cx);
    s.send("new".into(), text, cx);
}

fn say(sid: &str, b: Block) -> UiEvent {
    UiEvent::Assistant { sid: sid.into(), id: "m".into(), parent: None, blocks: vec![b] }
}
fn tool(sid: &str, id: &str, name: &str, summary: &str, input: serde_json::Value) -> UiEvent {
    say(sid, Block::Tool { id: id.into(), name: name.into(), summary: summary.into(), input: input.to_string() })
}
fn done(sid: &str, id: &str, text: &str) -> UiEvent {
    UiEvent::ToolResult { sid: sid.into(), tool_use_id: id.into(), parent: None, is_error: false, text: text.into(), truncated: false, artifact: None }
}

fn agent(sid: &str, id: &str, done: Option<bool>) -> UiEvent {
    UiEvent::Agent { sid: sid.into(), task: id.into(), call: id.into(), done, report: None }
}
/// What an agent writes.
fn agent_say(sid: &str, agent: &str, text: &str) -> UiEvent {
    UiEvent::Assistant { sid: sid.into(), id: "m".into(), parent: Some(agent.into()), blocks: vec![Block::Text { text: text.into() }] }
}
fn agent_done(sid: &str, agent: &str, id: &str, text: &str) -> UiEvent {
    UiEvent::ToolResult { sid: sid.into(), tool_use_id: id.into(), parent: Some(agent.into()), is_error: false, text: text.into(), truncated: false, artifact: None }
}
/// A step of an agent.
fn agent_step(sid: &str, agent: &str, id: &str, name: &str, summary: &str) -> UiEvent {
    let input = if name == "Read" { json!({ "file_path": summary }) } else { json!({ "pattern": summary }) };
    UiEvent::Assistant { sid: sid.into(), id: "m".into(), parent: Some(agent.into()), blocks: vec![Block::Tool { id: id.into(), name: name.into(), summary: summary.into(), input: input.to_string() }] }
}

pub const ASIDE: &str = "C'est `src/composer.rs`. Je l'ai choisi parce que le champ et son bouton d'envoi y sont tous les deux.";
const FIRST: &str = "Je regarde comment le champ est construit avant d'y toucher.";
const REPLY: &str = "Le champ grandit avec son contenu, plafonné à **260 px**. Trois choses à corriger :\n\n1. Le bouton d'envoi n'a pas d'état inactif quand le champ est vide.\n2. Le modèle et les permissions sont dans l'en-tête, loin de l'action.\n3. Rien ne dit qu'un message peut partir pendant une réponse.\n\n```rust\nfn send(&mut self, text: String) {\n    // Un message envoyé pendant une réponse attend son tour.\n    if self.busy {\n        self.queue.push(text);\n        return;\n    }\n    self.write(\"user\", &text, 42);\n}\n```\n\nJe commence par `src/composer.rs`.";

pub fn reply(sid: String, cx: &mut Context<Shell>) {
    play(sid, cx, move |s| {
        let mut v = vec![];
        for part in FIRST.split_inclusive(' ') {
            v.push((25, UiEvent::Delta { sid: s.clone(), text: part.into(), thinking: false, replace: false }));
        }
        v.push((100, say(&s, Block::Text { text: FIRST.into() })));
        v.push((200, tool(&s, "t1", "Read", "/src/composer.rs", json!({ "file_path": "/src/composer.rs" }))));
        v.push((500, done(&s, "t1", "pub struct Composer {\n    busy: bool,\n}")));
        v.push((100, tool(&s, "t2", "Grep", "queue.push", json!({ "pattern": "queue.push" }))));
        v.push((400, done(&s, "t2", "src/hub.rs:88")));
        for (id, mission, prompt) in [("a1", "Relire la file d'attente", "Relis `src/hub.rs` et dis-moi si un message envoyé pendant une réponse peut se perdre. Ne change rien."), ("a2", "Chercher les tests qui manquent", "Cherche ce que les tests du champ de saisie ne couvrent pas encore.")] {
            v.push((100, tool(&s, id, "Agent", mission, json!({ "description": mission, "prompt": prompt, "model": "haiku" }))));
            v.push((10, agent(&s, id, None)));
            v.push((10, done(&s, id, "Async agent launched successfully.")));
        }
        v.push((200, agent_say(&s, "a1", "Je lis la file, puis je cherche qui la vide.")));
        v.push((100, agent_step(&s, "a1", "s1", "Read", "/src/hub.rs")));
        v.push((200, agent_step(&s, "a2", "s2", "Grep", "#[test]")));
        v.push((100, tool(&s, "t3", "Bash", "cd /private/tmp/projets/better-harness && cargo check", json!({ "command": "cd /private/tmp/projets/better-harness && cargo check", "description": "Vérifier que le projet compile" }))));
        v.push((900, done(&s, "t3", "Finished `dev` profile in 0.84s")));
        for part in REPLY.split_inclusive(' ') {
            v.push((12, UiEvent::Delta { sid: s.clone(), text: part.into(), thinking: false, replace: false }));
        }
        v.push((100, say(&s, Block::Text { text: REPLY.into() })));
        v.push((
            300,
            UiEvent::Permission {
                sid: s.clone(),
                request_id: "p1".into(),
                tool_name: "Edit".into(),
                title: None,
                description: Some("Ajoute une file d'attente au champ de saisie.".into()),
                input: json!({ "file_path": "src/composer.rs", "old_string": "self.write(text);", "new_string": "if self.busy {\n    return self.queue.push(text);\n}\nself.write(text);" }).to_string(),
                can_always: true,
            },
        ));
        v
    });
}

pub fn answered(s: &mut Shell, sid: String, cx: &mut Context<Shell>) {
    let step = s.convos.get(&sid).and_then(|c| c.perms.first().map(|p| p.id.clone())).unwrap_or_default();
    play(sid, cx, move |s| {
        let gone = UiEvent::PermissionDone { sid: s.clone(), request_id: step.clone() };
        if step == "p1" {
            let input = json!({ "questions": [{ "question": "Où ranger le choix du modèle ?", "header": "Modèle", "multiSelect": false, "options": [
                { "label": "Sous le champ", "description": "Toujours visible au moment d'envoyer." },
                { "label": "Dans l'en-tête", "description": "Libère de la place en bas." }] }] });
            return vec![
                (0, gone),
                (300, tool(&s, "t4", "Edit", "/src/composer.rs", json!({ "file_path": "src/composer.rs" }))),
                (500, done(&s, "t4", "ok")),
                (400, UiEvent::Permission { sid: s.clone(), request_id: "p2".into(), tool_name: "AskUserQuestion".into(), title: None, description: None, input: input.to_string(), can_always: false }),
            ];
        }
        vec![
            (0, gone),
            (500, tool(&s, "t5", crate::engine::next_step::TOOL, "", json!({ "recap": "La file d'attente est en place et les 31 tests passent. Rien n'est commité.", "ask": "Je commite sur cette branche ?", "buttons": [{ "label": "Oui, commite", "message": "Commite sur cette branche." }, { "label": "Tester d'abord", "message": "Lance l'app pour que je l'essaie." }] }))),
            (200, say(&s, Block::Text { text: "Le champ garde maintenant les messages envoyés pendant une réponse, et le modèle se choisit juste en dessous.".into() })),
            (100, UiEvent::Result { sid: s.clone(), is_error: false, subtype: "success".into(), text: None, duration_ms: 1, cost_usd: 0., turns: 1, input_tokens: 0, output_tokens: 0 }),
            // The agents go on without Claude.
            (1500, agent_done(&s, "a1", "s1", "fn next(&mut self) -> Option<String> {\n    self.queue.pop()\n}")),
            (100, agent_step(&s, "a1", "s4", "Grep", "queue.pop")),
            (1200, agent_done(&s, "a2", "s2", "src/hub.rs:140\nsrc/hub.rs:166")),
            (100, agent_step(&s, "a2", "s3", "Read", "/src/composer.rs")),
            (3000, agent_done(&s, "a1", "s4", "src/hub.rs:91")),
            (2000, agent_say(&s, "a1", "Aucun message ne se perd, mais ils partent **dans le désordre** : `queue.pop()` prend le dernier arrivé.\n\n- `src/hub.rs:91` devrait prendre le premier, avec `remove(0)`.\n- Le reste de la file est bon.")),
            (100, agent(&s, "a1", Some(true))),
            (4000, agent(&s, "a2", Some(true))),
        ]
    });
}

fn play(sid: String, cx: &mut Context<Shell>, script: impl FnOnce(String) -> Vec<(u64, UiEvent)> + 'static) {
    let window = cx.active_window().or_else(|| cx.windows().first().copied());
    let Some(window) = window else { return };
    cx.spawn(async move |this, cx| {
        for (ms, ev) in script(sid) {
            cx.background_executor().timer(Duration::from_millis(ms)).await;
            let _ = window.update(cx, |_, window, cx| this.update(cx, |s, cx| s.on_event(ev, window, cx)));
        }
    })
    .detach();
}

pub fn servers(cwd: &str) -> Vec<ServerInfo> {
    let server = |id: &str, command: &str, state: &str, url: Option<&str>| ServerInfo { key: format!("{cwd}#{id}"), cwd: cwd.into(), id: id.into(), name: id.into(), command: command.into(), source: "launch.json".into(), state: state.into(), url: url.map(Into::into), pid: None };
    vec![server("web", "npm run dev", "running", Some("http://localhost:5173")), server("api", "cargo run -p api", "stopped", None), server("storybook", "npm run storybook", "crashed", None)]
}

pub fn devices() -> Vec<SimDevice> {
    ["iPhone 17 Pro", "iPad Air"].iter().zip(["a", "b"]).map(|(name, udid)| SimDevice { udid: udid.into(), name: (*name).into(), state: "Shutdown".into(), runtime: "iOS 26.2".into() }).collect()
}

pub fn mentions(sign: char, query: &str) -> Vec<(String, String, String)> {
    let all: &[(&str, &str, &str)] = match sign {
        '@' => &[("src/composer.rs", "composer.rs", "src"), ("src/hub.rs", "hub.rs", "src"), ("src/", "src/", ""), ("README.md", "README.md", "")],
        _ => &[("code-review", "/code-review", "Review the current diff"), ("compact", "/compact", "Summarize the conversation"), ("init", "/init", "Write CLAUDE.md for this project")],
    };
    all.iter().filter(|m| crate::app::matches(query, m.0)).map(|m| (m.0.into(), m.1.into(), m.2.into())).collect()
}

pub fn changes(s: &mut Shell, cx: &mut Context<Shell>) {
    let file = |path: &str, status: &str, a, r| GitFile { path: path.into(), old_path: None, status: status.into(), added: Some(a), removed: Some(r) };
    s.changes = Changes {
        status: Some(GitStatus { is_repo: true, root: "/".into(), has_head: true, branch: Some("feat/queue".into()), files: vec![file("src/composer.rs", "M", 7, 2), file("src/hub.rs", "M", 4, 0), file("src/legacy.rs", "D", 0, 88)], truncated: false }),
        open: Some("src/composer.rs".into()),
        lines: Rc::new(diff_lines("@@ -40,8 +40,13 @@\n impl Composer {\n     fn send(&mut self, text: String) {\n-        self.write(text);\n-        self.clear();\n+        // A message sent during a reply waits its turn.\n+        if self.busy {\n+            self.queue.push(text);\n+            return;\n+        }\n+        self.write(&text);\n+        self.clear();\n     }\n }\n")),
    };
    cx.notify();
}
