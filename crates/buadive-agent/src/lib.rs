mod shapes;
mod bot;
#[cfg(target_os = "linux")]
mod linux_board;
#[cfg(target_os = "linux")]
mod linux_blocks;
#[cfg(target_os = "linux")]
mod linux_gameplay;
mod search;
mod agenda;
mod route_watch;
mod local;
#[cfg(target_os = "linux")]
mod jev_navigation;
#[cfg(test)]
mod dive4_tests;
pub mod arena;
pub mod board;
mod consent;
pub mod controller;
pub mod draft_stream;
pub mod executor;
mod fast_eye;
pub mod daily;
pub mod alerts;
pub mod gaming;
pub mod perf;
pub mod sound;
pub mod sites;
pub mod words;
pub mod fence;
pub mod halting;
pub mod permit;
pub mod jobs;
pub mod panel;
pub mod as_him;
mod extras;
mod show_how;
mod look;
pub mod aside;
pub mod background;
mod colleague;
pub mod briefing;
mod one_drawing;
pub mod tiles;
mod paint;
mod picture;
pub mod branches;
mod recover;
pub mod learn;
pub mod train;
mod brush;
mod clock;
mod done_check;
mod watch;
pub mod write;
pub mod note;
mod svg;
pub mod fixture;
pub mod gate;
pub mod harness;
pub mod lens_flow;
mod point;
pub mod model_profile;
pub mod numbers;
pub mod observer;
pub mod plan_guard;
pub mod prepare;
pub mod prompt;
pub mod reflex_guard;
pub mod sandbox;
pub mod settle;
pub mod task_record;
pub mod thought_spec;
pub mod tictactoe;
pub mod verify;

pub use arena::{run_dive_arena, ArenaReport, ArenaScenarioOutcome};
pub use executor::{ExecutedAction, ToolExecutor};
pub use harness::{AgentHarness, AgentRunOutcome, LiveStatus, SessionTurn};
pub use prompt::system_prompt;
pub use sandbox::{
    run_sandbox_deterministic_tests, run_sandbox_window_process, run_test_case, SandboxHandle,
    TestCaseResult, TestMode,
};
pub use task_record::TaskRecord;

/// Plusieurs choses dans la même phrase : « ouvre Discord et Spotify ».
pub(crate) fn plural(text: &str) -> bool {
    buadive_core::french::fold(text).split(|c: char| !c.is_alphanumeric()).any(|w| matches!(w, "et" | "puis" | "ensuite" | "apres" | "avec" | "and" | "then"))
}

/// Rend ce qui ne resservira pas, quand rien ne se passe depuis un moment.
#[cfg(windows)]
pub fn rest_memory() {
    let open: Vec<isize> = buadive_cursor::desk::windows().into_iter().map(|w| w.hwnd).collect();
    picture::forget_closed(|w| open.contains(&w));
}
