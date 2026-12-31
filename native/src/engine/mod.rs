//! The engine: conversations with the `claude` CLI, history, git, worktrees.
//! It knows nothing about the interface, which receives its `UiEvent`s through a channel.
#![allow(dead_code)]

pub mod app_tool;
pub mod artifacts;
pub mod awake;
pub mod chats;
pub mod cli_updates;
pub mod events;
pub mod file_view;
pub mod files_tool;
pub mod git;
pub mod history;
pub mod hub;
pub mod i18n;
pub mod mcp;
pub mod mentions;
pub mod metrics;
pub mod next_step;
pub mod pasted;
pub mod protocol;
pub mod rt;
pub mod servers;
pub mod settings;
pub mod simulator;
pub mod simulator_tool;
pub mod terminal;
pub mod shellenv;
pub mod updates;
pub mod worktree;
