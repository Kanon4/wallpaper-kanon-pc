//! Wallpaper Kanon PC: a video wallpaper for Windows that stays out of your
//! memory, while it plays and also while nobody can see it.
//!
//! One exe plays five roles, each in a process of its own:
//!
//! | Role      | Lives                           | Does                          |
//! |-----------|---------------------------------|-------------------------------|
//! | Guardian  | always                          | tray icon, library, decisions |
//! | Player    | while the wallpaper can be seen | shows the video               |
//! | Panel     | while the window is open        | lets the user choose          |
//! | Porter    | once per video                  | guards and serves the next one|
//! | Converter | once per video, in a sandbox    | makes the light copy          |

#![windows_subsystem = "windows"]

mod app;
mod converter;
mod guardian;
mod library;
mod messages;
mod pack;
mod panel;
mod picture;
mod platform;
mod player;
mod porter;
mod words;

use converter::Failure;
use platform::{log, process, rights};
use std::ffi::OsString;
use std::process::ExitCode;
use words::LanguageChoice;

fn main() -> ExitCode {
    process::trust_only_windows();
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    let (role, details) = match arguments.split_first() {
        Some((role, details)) => (role.to_str().unwrap_or("?"), details),
        None => ("", [].as_slice()),
    };
    match role {
        // Started by the user, or by Windows after signing in.
        "" | "--background" => begin(role),

        // Started by the guardian.
        "--panel" => match panel::from_arguments(details) {
            Some(guardian) => be("panel", || panel::run(guardian)),
            None => misunderstood(),
        },
        "--play" => match player::Show::from_arguments(details) {
            Some(show) => be("player", || player::run(show)),
            None => misunderstood(),
        },
        "--porter" => match porter::Job::from_arguments(details) {
            Some(job) => {
                log::start("porter");
                tell_the_parent(porter::run(&job))
            }
            None => misunderstood(),
        },

        // Started by the porter.
        "--convert" => match converter::Task::from_arguments(details) {
            Some(task) => tell_the_parent(converter::run(task)),
            None => misunderstood(),
        },
        _ => misunderstood(),
    }
}

/// The first process of the program. It does not work as administrator, and
/// before that is certain it does not even write into the log.
fn begin(role: &str) -> ExitCode {
    let opens_panel = role.is_empty();
    match rights::hand_back(role) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => be("guardian", || guardian::run(opens_panel)),
        Err(_) => {
            if opens_panel {
                guardian::explain(LanguageChoice::Automatic.words().not_as_administrator);
            }
            ExitCode::FAILURE
        }
    }
}

/// Plays a role to its end and writes down what went wrong.
fn be(role: &'static str, run: impl FnOnce() -> windows::core::Result<()>) -> ExitCode {
    log::start(role);
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log::line(&format!("cannot go on: {error}"));
            ExitCode::FAILURE
        }
    }
}

/// What went wrong with a video is in the exit code.
fn tell_the_parent(result: Result<(), Failure>) -> ExitCode {
    result.map_or_else(|failure| ExitCode::from(failure as u8), |()| ExitCode::SUCCESS)
}

fn misunderstood() -> ExitCode {
    ExitCode::from(2)
}
