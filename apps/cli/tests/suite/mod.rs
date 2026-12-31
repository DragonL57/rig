//! The binary end to end, with no network. A run that reaches a model (`exec`, `decide`,
//! `doctor`, the flows at a terminal in `tui`) thinks with a scripted model behind a local server
//! (`common::model`); the rest stop before one is called. Each test gets its own home, config and
//! sessions directories, so nothing of the person's is read. `repo` checks the repository itself.
//!
//! `everywhere` runs on Windows too; the others drive a pseudo-terminal, signals and file modes,
//! which it has not.

#[cfg(unix)]
mod acp;
#[cfg(unix)]
mod alike;
#[cfg(unix)]
mod aps;
#[cfg(unix)]
mod autocompact;
#[cfg(unix)]
mod choice;
#[cfg(target_os = "linux")]
mod clipboard;
#[cfg(unix)]
mod decide;
#[cfg(unix)]
mod doctor;
mod everywhere;
#[cfg(unix)]
mod exec;
#[cfg(unix)]
mod faults;
#[cfg(unix)]
mod five_parts;
#[cfg(unix)]
mod gallery;
#[cfg(target_os = "linux")]
mod hardening;
#[cfg(unix)]
mod lean;
#[cfg(unix)]
mod logs;
#[cfg(unix)]
mod modes;
#[cfg(unix)]
mod pipes;
#[cfg(unix)]
mod repo;
#[cfg(unix)]
mod rules;
#[cfg(unix)]
mod sessions;
#[cfg(unix)]
mod sign_in;
#[cfg(unix)]
mod signals;
#[cfg(unix)]
mod split;
#[cfg(unix)]
mod startup;
#[cfg(unix)]
mod tui;
#[cfg(unix)]
mod usage;
