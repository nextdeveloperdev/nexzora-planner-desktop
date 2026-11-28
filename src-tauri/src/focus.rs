//! Focus timer state sent by the planner (`syncFocusState`) for the mini
//! focus bar and the tray tooltip. Input is never trusted: unknown fields
//! are refused, numbers are clamped, text is cleaned and shortened.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FocusMode {
    #[default]
    Focus,
    Break,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FocusSyncState {
    pub active: bool,
    pub running: bool,
    pub task_title: String,
    pub remaining_seconds: f64,
    pub total_seconds: f64,
    pub mode: FocusMode,
}

const MAX_SECONDS: f64 = 12.0 * 3600.0;
const MAX_TITLE: usize = 80;

fn clamp_seconds(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(0.0, MAX_SECONDS).round()
    } else {
        0.0
    }
}

/// Removes control characters, folds white space, trims, and shortens to
/// `max` characters (with an ellipsis).
pub fn clean_text(raw: &str, max: usize) -> String {
    let folded: String = raw
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| !c.is_control())
        .collect();
    let words: Vec<&str> = folded.split(' ').filter(|w| !w.is_empty()).collect();
    let joined = words.join(" ");
    if joined.chars().count() <= max {
        return joined;
    }
    let mut short: String = joined.chars().take(max.saturating_sub(1)).collect();
    short = short.trim_end().to_string();
    short.push('…');
    short
}

impl FocusSyncState {
    pub fn sanitized(mut self) -> Self {
        self.total_seconds = clamp_seconds(self.total_seconds);
        self.remaining_seconds = clamp_seconds(self.remaining_seconds);
        self.task_title = clean_text(&self.task_title, MAX_TITLE);
        self
    }
}

/// "24:18", or "1:05:09" from an hour.
pub fn clock(seconds: f64) -> String {
    let total = clamp_seconds(seconds) as u64;
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// "Nexzora Planner · 24:18 — Physics" (Windows shows at most 127 chars).
pub fn tooltip(state: &FocusSyncState) -> String {
    const BASE: &str = "Nexzora Planner";
    if !state.active {
        return BASE.to_string();
    }
    let mut text = format!("{BASE} · ");
    if state.mode == FocusMode::Break {
        text.push_str("Break ");
    }
    text.push_str(&clock(state.remaining_seconds));
    if !state.running {
        text.push_str(" (paused)");
    }
    if state.mode == FocusMode::Focus && !state.task_title.is_empty() {
        text.push_str(" — ");
        text.push_str(&state.task_title);
    }
    clean_text(&text, 120)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(title: &str) -> FocusSyncState {
        FocusSyncState {
            active: true,
            running: true,
            task_title: title.into(),
            remaining_seconds: 1458.0,
            total_seconds: 1500.0,
            mode: FocusMode::Focus,
        }
    }

    #[test]
    fn tooltip_text() {
        assert_eq!(tooltip(&state("Physics")), "Nexzora Planner · 24:18 — Physics");
        let mut paused = state("");
        paused.running = false;
        assert_eq!(tooltip(&paused), "Nexzora Planner · 24:18 (paused)");
        let mut rest = state("Physics");
        rest.mode = FocusMode::Break;
        rest.remaining_seconds = 252.0;
        assert_eq!(tooltip(&rest), "Nexzora Planner · Break 04:12");
        assert_eq!(tooltip(&FocusSyncState::default()), "Nexzora Planner");
    }

    #[test]
    fn sanitizing() {
        let mut s = state("  Chem\u{0}istry\r\n  past   paper ");
        s.remaining_seconds = f64::NAN;
        s.total_seconds = 1e12;
        let clean = s.sanitized();
        assert_eq!(clean.task_title, "Chemistry past paper");
        assert_eq!(clean.remaining_seconds, 0.0);
        assert_eq!(clean.total_seconds, MAX_SECONDS);
        assert_eq!(clean_text(&"x".repeat(200), 10).chars().count(), 10);
        assert_eq!(clock(3909.0), "1:05:09");
    }

    #[test]
    fn parses_the_planner_payload_and_refuses_extra_fields() {
        let ok = r#"{"active":true,"running":false,"taskTitle":"Physics","remainingSeconds":1458,"totalSeconds":1500,"mode":"break"}"#;
        let parsed: FocusSyncState = serde_json::from_str(ok).unwrap();
        assert_eq!(parsed.mode, FocusMode::Break);
        let extra = r#"{"active":true,"running":false,"taskTitle":"","remainingSeconds":1,"totalSeconds":1,"mode":"focus","evil":1}"#;
        assert!(serde_json::from_str::<FocusSyncState>(extra).is_err());
        let bad_mode = r#"{"active":true,"running":false,"taskTitle":"","remainingSeconds":1,"totalSeconds":1,"mode":"sleep"}"#;
        assert!(serde_json::from_str::<FocusSyncState>(bad_mode).is_err());
    }
}
