<div align="center">

<img src="docs/readme/icon.png" width="128" alt="">

# Better Harness

**Claude Code, in a Mac app that feels like one.**

Your conversations, a terminal, a browser and your changes in one window.<br>Written in Rust, drawn on the GPU, driven by the official <code>claude</code> CLI.

[![Release](https://img.shields.io/github/v/release/Kwickos/better-harness?include_prereleases&label=version&color=5ba33c)](https://github.com/Kwickos/better-harness/releases) ![macOS 13+](https://img.shields.io/badge/macOS-13%2B-1b2f62) ![Rust](https://img.shields.io/badge/native-Rust-3fb4dc)

**[Download](https://github.com/Kwickos/better-harness/releases)** · [Features](#features) · [Shortcuts](#shortcuts) · [Development](docs/DEVELOPMENT.md) · [Français](README.fr.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/readme/hero-dark.webp">
  <img src="docs/readme/hero-light.webp" alt="The Better Harness window: conversations on the left, a finished task in the middle, a terminal on the right">
</picture>

</div>

## Same Claude, better window

Better Harness doesn't replace Claude Code: it runs it. The **official `claude` CLI** you already have does the work, so you keep your subscription, skills, hooks, plugins and MCP servers. What changes is everything around it.

- **Native.** No Electron, no web page for the interface. Rust and [GPUI](https://www.gpui.rs), with real macOS glass you can tune.
- **Frugal.** No process before your first message, three alive at most, and idle ones go to sleep. They wake up where they left off.
- **Yours.** Your history is read from `~/.claude/projects`, where the CLI keeps it. A conversation started in the terminal shows up here.

## Features

<table>
<tr>
<td width="50%"><img src="docs/readme/permission.webp" alt="A permission request showing the change to a file"></td>
<td width="50%"><img src="docs/readme/next-step.webp" alt="A finished task: a short summary and two buttons"></td>
</tr>
<tr>
<td valign="top"><b>You see before you say yes</b><br>Each request shows the exact change. Allow, always allow or deny, from the keyboard.</td>
<td valign="top"><b>The answer, not the noise</b><br>When Claude is done, its steps fold away. What stays is the reply, and buttons for what comes next.</td>
</tr>
<tr>
<td width="50%"><img src="docs/readme/changes.webp" alt="The list of changed files and the diff of one of them"></td>
<td width="50%"><img src="docs/readme/characters.webp" alt="A low-poly fox typing on its laptop, behind the message field of a conversation"></td>
</tr>
<tr>
<td valign="top"><b>Every change, in one place</b><br>The files Git sees as changed, with their diff. Put one back in a click: your version goes to the Trash.</td>
<td valign="top"><b>Someone to work with</b><br>A character sits behind the message field: it types while Claude works, waves when it is done, and ducks to let you read. A fox for Opus, a cat for Sonnet, a rabbit for Haiku.</td>
</tr>
</table>

### Everything beside the conversation

- **Terminal.** Your own shell in the project's folder, with tabs. Commands go on while it is closed, and its output goes to Claude in one click.
- **Browser.** Tabs, next to the code. Claude can open a page, click, type and read the console, before your eyes.
- **Servers.** Dev servers from `package.json` or `.claude/launch.json`, with their logs. You start them, or Claude does.
- **iOS simulator.** The live screen of a simulator. Tap it yourself, or let Claude try your app.
- **Files.** Browse, preview and edit the project without leaving the window.

### And in the details

- **Worktrees.** Give a conversation its own copy of the project, on its own branch.
- **Chats without a project**, for everything that isn't code.
- **Write while Claude works.** Your message waits its turn.
- **Walk away.** The Mac stays awake until Claude is done, agents in the background included, or needs you.
- **Ask on the side.** `⌘;` or `/btw`: Claude answers without stopping, and the conversation keeps nothing of it.
- **`@` and `/`** to mention a file or call a skill. Drag files in, paste a screenshot.
- **Usage at a glance.** One circle for the context and your limits.
- **Only the MCP servers you need**, for a faster start.
- **Light, dark, English, French.**

## Install

1. Download the `.dmg` from the [releases](https://github.com/Kwickos/better-harness/releases) and drag the app to Applications.
2. The app isn't notarized by Apple yet, so macOS blocks it. Unblock it once:

   ```bash
   xattr -dr com.apple.quarantine "/Applications/Better Harness.app"
   ```

3. Open it. The [`claude` CLI](https://code.claude.com/docs) must be installed and signed in.

It runs on **macOS 13 Ventura** and later, on Apple Silicon and Intel. It then updates itself, and every update is checked against its signature.

> [!NOTE]
> The app shown here is **0.4, in beta**. The latest stable version, 0.3, is the previous one, with a web interface. To go from 0.3 to 0.4, turn on the betas in its settings.

## Shortcuts

| Action | Keys | Pane | Keys |
|---|---|---|---|
| Search | `⌘K` | Terminal | `⇧⌘T` |
| New conversation | `⌘N` | Browser and servers | `⇧⌘B` |
| Without a project | `⇧⌘N` | Files | `⇧⌘F` |
| Stop Claude | `⌘.` | Changes | `⌘D` |
| Allow | `⌘↵` | iOS simulator | `⇧⌘S` |
| Deny | `⌘⌫` | Agents at work | `⇧⌘A` |

The full list is in **Settings → Shortcuts**.

## Going further

- [Development](docs/DEVELOPMENT.md): run it from the sources, diagnostics, releases.
- [Contributing](CONTRIBUTING.md): branches, PRs and rules.
- [Why this app exists](docs/ANALYSIS.md): where Claude Desktop's CPU and memory go. The [measurements](docs/MEASUREMENTS.md) of Better Harness date from its web version, 0.1.

## Thanks

[GPUI](https://www.gpui.rs) draws the window and [Alacritty](https://github.com/alacritty/alacritty) runs the terminal. Icons from [Solar](https://www.figma.com/community/file/1166831539721848736) by 480 Design, under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

Better Harness is an independent project, not affiliated with Anthropic. Claude is a trademark of Anthropic.
