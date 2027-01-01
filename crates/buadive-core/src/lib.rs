pub mod app_command;
pub mod brand;
pub mod app_notes;
pub mod cards;
pub mod config;
pub mod daily;
pub mod persona;
pub mod place;
pub mod privacy;
pub mod replies;
pub mod style;
pub mod snippets;
pub mod copied;
pub mod abilities;
pub mod gears;
pub mod halt;
pub mod sites;
pub mod speech;
pub mod indonesian;
pub mod listen;
pub mod memory;
pub mod mission;
pub mod network;
pub mod paths;
pub mod arabic;
pub mod family;
pub mod english;
pub mod french;
pub mod romanian;
pub mod russian;
pub mod steer;
pub mod trace;
pub mod trust;
pub mod usage;

pub mod zones;

pub use app_command::AppCommand;
pub use app_notes::{sanitize_note_line, AppNoteEntry, AppNotesStore};
pub use config::{
    default_excluded_apps, find_moonshine_medium, is_excluded_app, moonshine_medium_installed,
    AppConfig, ByokConfig, Dive4ExperimentsConfig, HotkeyConfig, NotchMode, ProviderKind,
    ReasoningEffort, SpeechModel, VoiceConfig, VoiceFeedbackMode,
};
pub use memory::{MemoryHit, MemoryStore, RecentVisit};
pub use network::{
    detect_quota_or_rate_limit, diagnose_provider_error, diagnose_slow_turn, FailureDiagnosis,
    NetworkMonitor, NetworkSnapshot, NetworkStatus,
};
pub use steer::{ControlPriority, SteerEvent, SteerSignal, SteerSource, SteeringHub};
pub use trace::{
    fnv1a_64, AttemptOutcome, AttemptSpan, CorrelationIds, ImageSourceKind, ImageTelemetry,
    LatencyStats, RunMetrics, RunTrace, TraceEvent, TraceEventKind, TraceStore, VerificationState,
    TRACE_SCHEMA_VERSION,
};

pub use uuid::Uuid;

/// The English phrase the local matchers know for a Russian, Arabic, Indonesian, Romanian or French one.
pub fn to_english(raw: &str) -> Option<String> {
    russian::interpret(raw)
        .or_else(|| arabic::interpret(raw))
        .or_else(|| indonesian::command(raw).map(Into::into))
        .or_else(|| romanian::interpret(raw))
        .or_else(|| french::interpret(raw))
}

#[cfg(target_os = "linux")]
pub mod linux;
