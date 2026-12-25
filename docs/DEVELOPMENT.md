English · [Français](DEVELOPMENT.fr.md)

# Development

How to run Better Harness from its sources, look into a problem, and publish a version. The rules for branches and PRs are in [CONTRIBUTING.md](../CONTRIBUTING.md).

## Run

Requirements: a recent stable Rust (edition 2024), Node ≥ 20, Xcode's command line tools, and the `claude` CLI installed and signed in.

```bash
npm install
npm run app
```

`npm run bundle` builds the universal `Better Harness.app` in `native/target/bundle/`.

Tests, from `native/`:

```bash
cargo test --features driver
```

## Try it without touching your settings or your quota

- **Demo.** `BH_DEMO=1` plays a scripted conversation, without starting the CLI.
- **Other settings.** `BH_DATA=<folder>` keeps the settings of a trial run in that folder.
- **Fake CLI.** `scripts/fake-claude.py` speaks the same protocol: streaming, tool call, permission request and result. Put its path in `claudePath`, in the `settings.json` of your `BH_DATA` folder.

## Where things are

```
native/src/
  main.rs       window, menu, event loop
  app.rs        state of the window, keys, actions
  view.rs       sidebar, conversation, message field
  side.rs       the panes beside the conversation
  term.rs       terminal: drawing, keys, mouse, tabs
  panes.rs      browser and servers
  agents.rs     agents at work
  pal.rs        the character above the message field
  engine/       knows nothing of the interface, sends it events
    hub.rs        sessions, claude processes, permissions, suspension
    protocol.rs   the CLI's stream-json messages as events
    history.rs    partial reading of ~/.claude/projects
    terminal.rs   shell and screen (alacritty_terminal)
    worktree.rs   separate copies of a project
    updates.rs    updates of the app, signature included
native/assets/  icons and characters
art/characters/  the Blender scripts the characters are made with
src-tauri/helper/  the bridge to the iOS simulator
```

`src/` and `src-tauri/` are the web version, published up to 0.3. The native app takes its place when it updates.

## Diagnostics

- **Protocol log.** Start the app with the `BH_PROTOCOL_LOG` variable. Every line exchanged with the CLI is written to it, timestamped (`→` sent, `←` received).

  ```bash
  open --env BH_PROTOCOL_LOG=/tmp/bh-protocol.log "native/target/bundle/Better Harness.app"
  ```

- **Silent CLI.** If the CLI doesn't respond within 20 s of starting, a notice shows the end of its stderr.
- **macOS access prompts.** macOS asks for permission the first time the app accesses a protected folder (Documents, Desktop…). With an ad hoc signature, the prompt comes back **after every rebuild**. Until it is answered, the CLI waits. Only a stable certificate avoids it, and the release has none yet.

## Updates

The app checks for a new version 20 s after launch, then every 6 hours. It reads `latest.json` from the latest release of this repository. A new version downloads in the background and its signature is verified. Then **Restart to update** appears at the bottom of the sidebar. If you don't click it, the update installs when the app quits. **Settings → Conversations → Better Harness** also lets you check by hand.

**Try betas**, in the same place, picks what you receive. Off (default), the app reads the latest release. On, it takes the newest release, beta or stable, through the GitHub API. Going back to stable keeps the installed beta until a higher stable version comes out: updates never go back.

The `claude` CLI is kept up to date too: 40 s after launch, then every 6 hours, the app runs `claude update`, which updates it the way it was installed and on its update channel. Running conversations keep their version until their next start. **Settings → Conversations → Claude Code** turns this off, or runs it by hand.

## Publish a version

Versions are published from this Mac, under the **Kwickos** GitHub account only, from an up-to-date `main`:

```bash
npm run release -- 0.2.0 "What changed"
```

A beta is written `0.3.0-beta.1`: it is published as a pre-release, offered only to apps on the beta channel.

The script stops if gh, git or the remote aren't Kwickos, if there are uncommitted changes, or if the GitHub protections have changed. Then, in order:

1. it bumps the version in `package.json`, both `Cargo.toml` and `tauri.conf.json`, on a `release/v<version>` branch;
2. it builds the universal native app (`native/`, through `scripts/bundle.mjs`);
3. it checks that each binary runs on macOS 13;
4. it signs the update package with `~/.tauri/better-harness.key` (password in the Keychain, item "better-harness updater key");
5. it opens the `release: v<version>` PR, waits for CI, then squash-merges it;
6. it tags that commit on `main`, then creates the release with the `.dmg`, the `.app.tar.gz` and `latest.json`;
7. it moves the `beta` branch onto it, and `stable` too for a stable version.

**Back up the key and its password.** Without them, installed apps can no longer update.

`npm run bundle -- --package` makes the same files in `release/` without touching git or GitHub.

Branches, PRs, CI and GitHub protections: see [CONTRIBUTING.md](../CONTRIBUTING.md).
