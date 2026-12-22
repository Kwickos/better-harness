//! Claude's hands on the window: the calls of `engine::app_tool`, done in the same panes the user
//! has, before their eyes when the conversation is on screen, out of sight when it isn't.

use crate::app::*;
use crate::engine::app_tool::SERVERS;
use crate::engine::events::{Answer, UiEvent};
use crate::engine::rt;
use crate::engine::servers::ServerInfo;
use crate::panes::door;
use crate::side::Side;
use gpui_kit::*;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

type Me = WeakEntity<Shell>;

fn text(t: impl Into<String>) -> Answer {
    Ok(json!([{ "type": "text", "text": t.into() }]))
}

/// The answers of a web view come through a callback; this waits for one, on the window's own clock.
async fn wait<T>(mut rx: UnboundedReceiver<T>, limit: Duration, cx: &AsyncWindowContext) -> Option<T> {
    let end = Instant::now() + limit;
    loop {
        match rx.try_recv() {
            Ok(v) => return Some(v),
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => return None,
            _ if Instant::now() > end => return None,
            _ => cx.background_executor().timer(Duration::from_millis(25)).await,
        }
    }
}

fn status(s: &ServerInfo) -> String {
    let url = s.url.as_ref().filter(|_| s.state == "running").map(|u| format!(" at {u}")).unwrap_or_default();
    format!("{}: {}{url} ({})", s.name, s.state, s.command)
}

fn last(lines: Vec<String>, n: usize) -> String {
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// The server a name means, or the only one there is.
fn named(all: &[ServerInfo], name: Option<&str>) -> Result<ServerInfo, String> {
    let list = || all.iter().map(|s| s.name.as_str()).collect::<Vec<_>>().join(", ");
    match (name, all) {
        (_, []) => Err("No dev server is known for this project. Add one to .claude/launch.json: { \"version\": \"0.0.1\", \"configurations\": [{ \"name\": \"web\", \"runtimeExecutable\": \"npm\", \"runtimeArgs\": [\"run\", \"dev\"], \"port\": 3000 }] }".into()),
        (Some(n), _) => all.iter().find(|s| s.name == n || s.id == n).cloned().ok_or_else(|| format!("No server named \"{n}\". There are: {}.", list())),
        (None, [one]) => Ok(one.clone()),
        _ => Err(format!("Several servers, name one: {}.", list())),
    }
}

impl Shell {
    /// This conversation is what the user looks at, and they left its panes open.
    fn watched(&self, sid: &str) -> bool {
        self.settings.is_none() && self.page == Page::Convo(sid.to_string()) && !self.hands_off.contains(sid)
    }

    pub fn serve(&mut self, ev: UiEvent, window: &mut Window, cx: &mut Context<Self>) {
        let UiEvent::Ask { sid, cwd, tool, args, reply } = ev else { return };
        self.pane(&cwd).hold();
        let go = args["action"].as_str().unwrap_or("");
        let shows = tool != SERVERS || go == "start";
        if shows && self.watched(&sid) {
            self.open_side(Side::Browser, window, cx);
        }
        cx.spawn_in(window, async move |this, cx| {
            let answer = if tool == SERVERS { servers(&this, &cwd, &args, cx).await } else { browser(&this, &cwd, &args, cx).await };
            reply.send(answer);
        })
        .detach();
    }
}

async fn servers(this: &Me, cwd: &str, args: &Value, cx: &mut AsyncWindowContext) -> Answer {
    let gone = |_| "The window is closed.".to_string();
    let all = this.read_with(cx, |s, _| s.servers.clone()).map_err(gone)?.ok_or("No servers here.")?;
    let list = all.list(cwd);
    let name = args["name"].as_str().filter(|n| !n.is_empty());
    match args["action"].as_str().unwrap_or("") {
        "list" if list.is_empty() => named(&list, None).map(|_| Value::Null),
        "list" => text(list.iter().map(status).collect::<Vec<_>>().join("\n")),
        "logs" => {
            let lines = all.logs(&named(&list, name)?.key);
            text(if lines.is_empty() { "No output yet.".into() } else { last(lines, 200) })
        }
        "stop" => {
            let s = named(&list, name)?;
            all.stop(&s.key);
            text(format!("{} stopped.", s.name))
        }
        "start" => {
            let s = named(&list, name)?;
            if s.state == "running" {
                if let Some(url) = &s.url {
                    let _ = this.update_in(cx, |sh, window, cx| sh.see_server(cwd, url, false, window, cx));
                }
                return text(format!("Already running.\n{}", status(&s)));
            }
            this.update(cx, |sh, cx| sh.start_server(cwd, s.clone(), cx)).map_err(gone)?;
            let end = Instant::now() + Duration::from_secs(60);
            let mut begun = false;
            while Instant::now() < end {
                cx.background_executor().timer(Duration::from_millis(300)).await;
                let now = all.list(cwd).into_iter().find(|o| o.key == s.key).unwrap_or(s.clone());
                match (now.state.as_str(), now.url.as_deref().and_then(door)) {
                    ("running", Some(door)) => {
                        if rt::spawn_blocking(move || std::net::TcpStream::connect(door).is_ok()).await.unwrap_or(false) {
                            return text(format!("{}\nIts page is open in the browser.\n\n{}", status(&now), last(all.logs(&s.key), 30)));
                        }
                    }
                    ("crashed", _) => return Err(format!("{} stopped on an error.\n\n{}", s.name, last(all.logs(&s.key), 80))),
                    ("stopped", _) if begun => return Err(format!("{} stopped.\n\n{}", s.name, last(all.logs(&s.key), 80))),
                    ("stopped", _) => {}
                    _ => begun = true,
                }
            }
            text(format!("Started, but it doesn't answer on an address yet. Its output:\n\n{}", last(all.logs(&s.key), 60)))
        }
        other => Err(format!("Unknown action: {other}")),
    }
}

/// The tabs, by their site alone: what the user has open elsewhere is theirs until they say yes.
fn tabs(p: &crate::panes::Pane) -> String {
    let line = |(i, t): (usize, &crate::panes::Tab)| {
        let site = t.page.as_deref().and_then(crate::engine::app_tool::host).unwrap_or_else(|| "empty".into());
        format!("{}. {site}{}", i + 1, if t.id == p.work().id { " (yours)" } else { "" })
    };
    p.tabs.iter().enumerate().map(line).collect::<Vec<_>>().join("\n")
}

async fn browser(this: &Me, cwd: &str, args: &Value, cx: &mut AsyncWindowContext) -> Answer {
    let gone = |_| "The window is closed.".to_string();
    let action = args["action"].as_str().unwrap_or("");
    if action == "open" {
        let url = args["url"].as_str().filter(|u| !u.trim().is_empty()).ok_or("url is required.")?;
        let url = crate::web::normalize(url)?;
        let fresh = args["new_tab"].as_bool() == Some(true);
        this.update_in(cx, |s, window, cx| {
            let id = if fresh { s.take_new_tab(cwd) } else { s.take_tab(cwd, None) };
            s.browse_in(cwd, id, &url, window, cx);
        })
        .map_err(gone)?;
        settle(this, cwd, Duration::from_millis(250), cx).await;
        return where_am_i(this, cwd, cx).await;
    }
    if action == "tabs" {
        return this.update(cx, |s, _| text(tabs(s.pane(cwd)))).map_err(gone)?;
    }
    if action == "tab" {
        let n = args["tab"].as_u64().unwrap_or(0) as usize;
        let id = this.update(cx, |s, _| n.checked_sub(1).and_then(|i| s.pane(cwd).tabs.get(i)).map(|t| t.id)).map_err(gone)?;
        let id = id.ok_or("No such tab: tabs lists them.")?;
        return this
            .update_in(cx, |s, _, cx| {
                s.take_tab(cwd, Some(id));
                cx.notify();
                text(tabs(s.pane(cwd)))
            })
            .map_err(gone)?;
    }
    // Claude stays in this tab, even if the user goes to another.
    this.update(cx, |s, _| s.take_tab(cwd, None)).map_err(gone)?;
    // A page the user closed comes back where it was.
    let ready = this.update_in(cx, |s, window, cx| s.wake_page(cwd, window, cx)).map_err(gone)?;
    match ready {
        None => return Err("No page is open. Use open first.".into()),
        Some(true) => settle(this, cwd, Duration::from_millis(250), cx).await,
        Some(false) => {}
    }
    match action {
        "back" | "reload" => {
            this.read_with(cx, |s, _| s.with_page(cwd, |w| if action == "back" { w.back() } else { w.reload() })).map_err(gone)?;
            settle(this, cwd, Duration::from_millis(300), cx).await;
            where_am_i(this, cwd, cx).await
        }
        "screenshot" => {
            let (tx, rx) = unbounded_channel();
            let wide = this.read_with(cx, |s, _| s.with_page(cwd, |w| { w.picture(1000., move |p| drop(tx.send(p))); w.width() })).map_err(gone)?.unwrap_or(1.);
            let (jpeg, w, h) = wait(rx, Duration::from_secs(10), cx).await.flatten().ok_or("The page could not be captured.")?;
            let _ = this.update(cx, |s, _| s.pane(cwd).scale = wide / w.max(1.));
            use base64::Engine;
            Ok(json!([{ "type": "image", "mimeType": "image/jpeg", "data": base64::engine::general_purpose::STANDARD.encode(jpeg) }, { "type": "text", "text": format!("{w} × {h} pixels: x and y of click are in these.") }]))
        }
        "read" | "click" | "type" | "key" | "scroll" | "console" | "eval" => {
            let mut args = args.clone();
            let (scale, before) = this.update(cx, |s, _| { let p = s.pane(cwd); (p.scale, p.work().page.clone()) }).map_err(gone)?;
            for key in ["x", "y"] {
                if let Some(v) = args[key].as_f64() {
                    args[key] = json!(v * scale);
                }
            }
            let out = act(this, cwd, &args, cx).await?;
            let moves = matches!(action, "click" | "key") || args["submit"].as_bool() == Some(true);
            if !moves {
                return text(out.unwrap_or_default());
            }
            settle(this, cwd, Duration::from_millis(350), cx).await;
            let after = this.update(cx, |s, _| s.pane(cwd).work().page.clone()).map_err(gone)?;
            let mut said = out.filter(|t| !t.is_empty()).unwrap_or_else(|| "Done.".into());
            if after != before {
                said += &format!("\nThe page is now {}", after.unwrap_or_default());
            }
            text(said)
        }
        other => Err(format!("Unknown action: {other}")),
    }
}

/// Runs an action in the page. `None`: the page went away before it could answer, as after a click on a link.
async fn act(this: &Me, cwd: &str, args: &Value, cx: &mut AsyncWindowContext) -> Result<Option<String>, String> {
    let (tx, rx) = unbounded_channel();
    let there = this.read_with(cx, |s, _| s.with_page(cwd, |w| w.act(args, move |r| drop(tx.send(r)))).is_some());
    if !there.unwrap_or(false) {
        return Err("No page is open. Use open first.".into());
    }
    if let Some(Err(e)) = wait(rx, Duration::from_secs(3), cx).await {
        return Err(e);
    }
    let end = Instant::now() + Duration::from_secs(if args["action"] == "eval" { 30 } else { 6 });
    while Instant::now() < end {
        let (tx, rx) = unbounded_channel();
        let _ = this.read_with(cx, |s, _| s.with_page(cwd, |w| w.outcome(move |r| drop(tx.send(r)))));
        if let Some(Some(done)) = wait(rx, Duration::from_secs(2), cx).await {
            return done.map(Some);
        }
        cx.background_executor().timer(Duration::from_millis(60)).await;
    }
    if args["action"] == "eval" { Err("The script did not finish within 30 seconds.".into()) } else { Ok(None) }
}

/// Waits for the page to be there: a moment for a load to begin, then until it ends.
async fn settle(this: &Me, cwd: &str, first: Duration, cx: &mut AsyncWindowContext) {
    cx.background_executor().timer(first).await;
    let end = Instant::now() + Duration::from_secs(20);
    while Instant::now() < end {
        let (tx, rx): (UnboundedSender<bool>, _) = unbounded_channel();
        let _ = this.read_with(cx, |s, _| s.with_page(cwd, |w| w.loaded(move |b| { let _ = tx.send(b); })));
        if wait(rx, Duration::from_secs(2), cx).await == Some(true) {
            // What a script draws right after the load.
            cx.background_executor().timer(Duration::from_millis(250)).await;
            return;
        }
        cx.background_executor().timer(Duration::from_millis(120)).await;
    }
}

async fn where_am_i(this: &Me, cwd: &str, cx: &mut AsyncWindowContext) -> Answer {
    let title = act(this, cwd, &json!({ "action": "eval", "text": "document.title" }), cx).await;
    let url = this.update(cx, |s, _| s.pane(cwd).work().page.clone()).ok().flatten().unwrap_or_default();
    match title {
        Ok(t) => text(format!("{url}\nTitle: {}\nread gives its text, screenshot its look.", t.unwrap_or_default())),
        Err(e) => Err(format!("{url} did not load: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::named;
    use crate::demo::servers;

    #[test]
    fn a_server_is_found_or_the_choice_is_told() {
        let all = servers("/p");
        assert_eq!(named(&all, Some("api")).unwrap().name, "api");
        assert!(named(&all, None).err().unwrap().contains("web, api"));
        assert_eq!(named(&all[..1], None).unwrap().name, "web");
        assert!(named(&[], None).err().unwrap().contains("launch.json"));
    }
}
