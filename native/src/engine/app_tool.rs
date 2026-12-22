//! The tools that let Claude use the window's own panes, in front of the user: the project's dev
//! servers and the built-in browser. Served by the `harness` server (`files_tool`). The window
//! does the work: a call becomes a `UiEvent::Ask`, and its answer goes back to the CLI.

use serde_json::{Value, json};
use std::collections::HashSet;

pub const SERVERS: &str = "dev_server";
pub const BROWSER: &str = "browser";

/// Appended to the system prompt: MCP tools stay deferred, Claude must know these exist.
pub const PROMPT: &str = "The app has panes you share with the user, who sees what you do there. \
mcp__harness__dev_server starts, stops and reads the project's dev servers: use it instead of running one with Bash, \
and add missing ones to .claude/launch.json. mcp__harness__browser drives the app's browser: open a page, read it, \
click, type, take screenshots, read the console. Use it to check your work on a page and to look things up on sites \
WebFetch can't read. After a change that shows on screen, look at it there before you say it works.";

pub fn tools() -> Vec<Value> {
    vec![
        json!({
            "name": SERVERS,
            "description": "The project's dev servers, as shown in the app: those of .claude/launch.json and the usual package.json scripts. \
start shows the server's page in the app's browser as soon as it answers, and returns its address with its first output lines.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["list", "start", "stop", "logs"] },
                    "name": { "type": "string", "description": "Name of the server, as list gives it. Default: the only one there is." }
                },
                "required": ["action"]
            }
        }),
        json!({
            "name": BROWSER,
            "description": "The app's built-in browser, which the user watches live. open loads an address. read returns the page's text, \
with a [number] before each link, button and field: pass it as ref to click or type. screenshot returns what is on screen; x and y are \
pixels of the last one. console returns the page's messages and errors. eval runs JavaScript and returns its value. The browser has tabs: you stay in yours while the user \
looks at others; tabs lists them, tab moves you to one.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["open", "read", "click", "type", "key", "scroll", "screenshot", "console", "eval", "back", "reload", "tabs", "tab"] },
                    "url": { "type": "string", "description": "open: the address. localhost:3000 works." },
                    "new_tab": { "type": "boolean", "description": "open: in a new tab, keeping the current page." },
                    "tab": { "type": "integer", "description": "tab: its number, from tabs." },
                    "ref": { "type": "integer", "description": "click, type, scroll: number of the element, from the last read." },
                    "x": { "type": "number" },
                    "y": { "type": "number" },
                    "text": { "type": "string", "description": "type: what to put in the field, in place of what is there. key: Enter, Escape, Tab, ArrowDown… eval: the JavaScript. read: keep only the lines containing this." },
                    "submit": { "type": "boolean", "description": "type: press Enter after." },
                    "dy": { "type": "number", "description": "scroll: pixels down, negative for up. Default: most of a screen." }
                },
                "required": ["action"]
            }
        }),
    ]
}

/// The pane tool behind a permission request's name.
pub fn name_of(tool: &str) -> Option<&str> {
    tool.strip_prefix("mcp__harness__").filter(|n| [SERVERS, BROWSER].contains(n))
}

/// Host of an address, port left out: `None` for a blank page.
pub fn host(url: &str) -> Option<String> {
    let rest = url.trim().split_once("://").map_or(url.trim(), |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?;
    let host = if host.starts_with('[') { host.split_inclusive(']').next()? } else { host.split(':').next()? };
    (!host.is_empty() && !url.starts_with("about:")).then(|| host.to_lowercase())
}

fn local(host: &str) -> bool {
    host == "localhost" || host.ends_with(".localhost") || host == "[::1]" || host == "0.0.0.0" || host.starts_with("127.")
}

pub enum Leave {
    Free,
    /// The user is asked, and a yes holds for this site.
    Ask(Option<String>),
}

/// Pages of this machine and reading a server's output are free. Starting a server runs a command,
/// and another site can hold the user's session: both are asked for.
pub fn leave(name: &str, args: &Value, page: Option<&str>, trusted: &HashSet<String>) -> Leave {
    let action = args["action"].as_str().unwrap_or("");
    if name == SERVERS {
        return if action == "start" { Leave::Ask(None) } else { Leave::Free };
    }
    // Only names sites; what is done there afterwards is asked for.
    if matches!(action, "tabs" | "tab") {
        return Leave::Free;
    }
    let site = if action == "open" { args["url"].as_str() } else { page }.and_then(host);
    match site {
        None => Leave::Free,
        Some(h) if local(&h) || trusted.contains(&h) => Leave::Free,
        Some(h) => Leave::Ask(Some(h)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts() {
        assert_eq!(host("http://localhost:5173/a").as_deref(), Some("localhost"));
        assert_eq!(host("example.com/x").as_deref(), Some("example.com"));
        // What comes before the @ is not the site.
        assert_eq!(host("https://localhost@evil.test/").as_deref(), Some("evil.test"));
        assert_eq!(host("about:blank"), None);
        assert!(!local("localhost.evil.test"));
    }

    #[test]
    fn only_this_machine_is_free() {
        let free = |name: &str, args: Value, page: Option<&str>| matches!(leave(name, &args, page, &HashSet::from(["docs.rs".into()])), Leave::Free);
        assert!(free(SERVERS, json!({ "action": "logs" }), None));
        assert!(!free(SERVERS, json!({ "action": "start" }), None));
        assert!(free(BROWSER, json!({ "action": "open", "url": "localhost:3000" }), Some("https://bank.test")));
        assert!(!free(BROWSER, json!({ "action": "open", "url": "https://bank.test" }), None));
        assert!(!free(BROWSER, json!({ "action": "read" }), Some("https://bank.test/account")));
        assert!(free(BROWSER, json!({ "action": "click" }), Some("https://docs.rs/tokio")));
    }
}
