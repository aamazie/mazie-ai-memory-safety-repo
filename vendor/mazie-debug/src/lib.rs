//! Debugger for Mazie Math Runtime Mode.
//!
//! This crate records calls to `add` and `div`. It does not change the
//! runtime's arithmetic policy, and it does not enforce buffer bounds.

use std::sync::{Arc, Mutex};

use mazie_runtime::{
    Div0Policy, MazieError, MazieHook, MazieNum, MazieRuntime, NonFinitePolicy,
};

const DEFAULT_LIMIT: usize = 1_000;

#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    Value { bits: u64, display: String },
    Error { kind: &'static str, display: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct TraceEvent {
    pub seq: u64,
    pub runtime_id: u64,
    pub runtime_name: String,
    pub div0_policy: &'static str,
    pub non_finite_policy: &'static str,
    pub op: &'static str,
    pub left_bits: u64,
    pub right_bits: u64,
    pub left: String,
    pub right: String,
    pub divisor_is_zero: bool,
    pub outcome: Outcome,
}

#[derive(Default)]
struct TraceState {
    next_seq: u64,
    events: Vec<TraceEvent>,
    dropped: u64,
}

pub struct DebugSession {
    runtime: Arc<MazieRuntime>,
    limit: usize,
    state: Mutex<TraceState>,
}

struct Div0Note;

impl MazieHook for Div0Note {
    fn on_div0(&self, _runtime: &'static str, _dividend: f64, _divisor: f64) {
        // The wrapper records the completed call, including the policy result.
        // The hook is attached so a zero divisor still passes through the
        // runtime's existing hook path.
    }
}

impl DebugSession {
    pub fn new(runtime: Arc<MazieRuntime>) -> Arc<Self> {
        Self::with_limit(runtime, DEFAULT_LIMIT)
    }

    pub fn with_limit(runtime: Arc<MazieRuntime>, limit: usize) -> Arc<Self> {
        let hooked = runtime.with_hook(Arc::new(Div0Note));
        Arc::new(Self {
            runtime: hooked,
            limit: limit.max(1),
            state: Mutex::new(TraceState::default()),
        })
    }

    pub fn runtime(&self) -> &Arc<MazieRuntime> {
        &self.runtime
    }

    pub fn n(&self, value: f64) -> MazieNum {
        self.runtime.n(value)
    }

    pub fn add(&self, left: MazieNum, right: MazieNum) -> Result<MazieNum, MazieError> {
        let result = self.runtime.add(left, right);
        self.record("add", left, right, &result);
        result
    }

    pub fn div(&self, left: MazieNum, right: MazieNum) -> Result<MazieNum, MazieError> {
        let result = self.runtime.div(left, right);
        self.record("div", left, right, &result);
        result
    }

    pub fn snapshot(&self) -> Vec<TraceEvent> {
        self.state.lock().unwrap().events.clone()
    }

    pub fn dropped(&self) -> u64 {
        self.state.lock().unwrap().dropped
    }

    pub fn clear(&self) {
        let mut state = self.state.lock().unwrap();
        state.events.clear();
    }

    pub fn snapshot_json(&self) -> String {
        let state = self.state.lock().unwrap();
        let mut out = String::from("{\"dropped\":");
        out.push_str(&state.dropped.to_string());
        out.push_str(",\"events\":[");
        for (index, event) in state.events.iter().enumerate() {
            if index > 0 {
                out.push(',');
            }
            out.push_str(&event_json(event));
        }
        out.push_str("]}");
        out
    }

    fn record(
        &self,
        op: &'static str,
        left: MazieNum,
        right: MazieNum,
        result: &Result<MazieNum, MazieError>,
    ) {
        let outcome = match result {
            Ok(value) => Outcome::Value {
                bits: value.unwrap().to_bits(),
                display: format_f64(value.unwrap()),
            },
            Err(error) => Outcome::Error {
                kind: error_kind(error),
                display: error.to_string(),
            },
        };

        let mut state = self.state.lock().unwrap();
        state.next_seq += 1;
        let event = TraceEvent {
            seq: state.next_seq,
            runtime_id: left.runtime_id(),
            runtime_name: self.runtime.name.to_string(),
            div0_policy: div0_name(self.runtime.mode.div0),
            non_finite_policy: non_finite_name(self.runtime.mode.non_finite),
            op,
            left_bits: left.unwrap().to_bits(),
            right_bits: right.unwrap().to_bits(),
            left: format_f64(left.unwrap()),
            right: format_f64(right.unwrap()),
            divisor_is_zero: op == "div" && right.unwrap() == 0.0,
            outcome,
        };

        if state.events.len() == self.limit {
            state.events.remove(0);
            state.dropped += 1;
        }
        state.events.push(event);
    }
}

pub fn runtime_for_mode(mode: &str) -> Option<Arc<MazieRuntime>> {
    match mode {
        "mazie" => Some(MazieRuntime::mazie()),
        "finite" | "mazie_finite" => Some(MazieRuntime::mazie_finite()),
        "strict" => Some(MazieRuntime::strict()),
        "ieee" => Some(MazieRuntime::ieee()),
        _ => None,
    }
}

fn div0_name(policy: Div0Policy) -> &'static str {
    match policy {
        Div0Policy::Identity => "identity",
        Div0Policy::Error => "error",
        Div0Policy::Ieee => "ieee",
    }
}

fn non_finite_name(policy: NonFinitePolicy) -> &'static str {
    match policy {
        NonFinitePolicy::Allow => "allow",
        NonFinitePolicy::Error => "error",
    }
}

fn error_kind(error: &MazieError) -> &'static str {
    match error {
        MazieError::DivisionByZero { .. } => "DivisionByZero",
        MazieError::RuntimeMismatch { .. } => "RuntimeMismatch",
        MazieError::NonFiniteInput { .. } => "NonFiniteInput",
        MazieError::NonFinite { .. } => "NonFinite",
    }
}

fn format_f64(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value == f64::INFINITY {
        "+inf".to_string()
    } else if value == f64::NEG_INFINITY {
        "-inf".to_string()
    } else if value == 0.0 && value.is_sign_negative() {
        "-0.0".to_string()
    } else {
        value.to_string()
    }
}

fn json_escape(input: &str) -> String {
    let mut out = String::new();
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn event_json(event: &TraceEvent) -> String {
    let outcome = match &event.outcome {
        Outcome::Value { bits, display } => format!(
            "{{\"status\":\"value\",\"bits\":\"{:016x}\",\"display\":\"{}\"}}",
            bits,
            json_escape(display)
        ),
        Outcome::Error { kind, display } => format!(
            "{{\"status\":\"error\",\"kind\":\"{}\",\"display\":\"{}\"}}",
            kind,
            json_escape(display)
        ),
    };

    format!(
        "{{\"seq\":{},\"runtime_id\":{},\"runtime_name\":\"{}\",\"div0_policy\":\"{}\",\"non_finite_policy\":\"{}\",\"op\":\"{}\",\"left\":\"{}\",\"right\":\"{}\",\"left_bits\":\"{:016x}\",\"right_bits\":\"{:016x}\",\"divisor_is_zero\":{},\"outcome\":{}}}",
        event.seq,
        event.runtime_id,
        json_escape(&event.runtime_name),
        event.div0_policy,
        event.non_finite_policy,
        event.op,
        json_escape(&event.left),
        json_escape(&event.right),
        event.left_bits,
        event.right_bits,
        event.divisor_is_zero,
        outcome
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finite_mazie_records_identity_division() {
        let session = DebugSession::new(MazieRuntime::mazie_finite());
        let result = session
            .div(session.n(64.0), session.n(0.0))
            .unwrap()
            .unwrap();
        assert_eq!(result, 64.0);

        let events = session.snapshot();
        assert_eq!(events.len(), 1);
        assert!(events[0].divisor_is_zero);
        assert_eq!(events[0].div0_policy, "identity");
        assert_eq!(
            events[0].outcome,
            Outcome::Value {
                bits: 64.0f64.to_bits(),
                display: "64".to_string(),
            }
        );
    }

    #[test]
    fn strict_records_division_by_zero_error() {
        let session = DebugSession::new(MazieRuntime::strict());
        let result = session.div(session.n(64.0), session.n(0.0));
        assert!(matches!(result, Err(MazieError::DivisionByZero { .. })));

        let events = session.snapshot();
        assert_eq!(events.len(), 1);
        match &events[0].outcome {
            Outcome::Error { kind, .. } => assert_eq!(*kind, "DivisionByZero"),
            Outcome::Value { .. } => panic!("strict division by zero should be an error"),
        }
    }

    #[test]
    fn trace_limit_drops_oldest_event() {
        let session = DebugSession::with_limit(MazieRuntime::mazie(), 1);
        session.add(session.n(1.0), session.n(2.0)).unwrap();
        session.add(session.n(3.0), session.n(4.0)).unwrap();
        let events = session.snapshot();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].left, "3");
        assert_eq!(session.dropped(), 1);
    }
}
