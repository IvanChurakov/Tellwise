//! Estimated cost of the current session: every answer and background summary adds its usage.
//! Prices are per million tokens; cache writes are 1.25× input (5-minute cache).

use std::sync::Mutex;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};

use crate::llm::claude::Usage;

pub const EVT_COST: &str = "cost://changed";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Price {
    pub input: f64,
    pub output: f64,
    pub cache_read: f64,
}

/// Unknown models are priced like the default model.
pub fn price(model: &str) -> Price {
    match model {
        "claude-opus-5-5" => Price { input: 4.0, output: 20.0, cache_read: 0.20 },
        "claude-haiku-5-5" => Price { input: 0.10, output: 0.50, cache_read: 0.01 },
        _ => Price { input: 2.0, output: 10.0, cache_read: 0.10 },
    }
}

pub fn usd(model: &str, u: &Usage) -> f64 {
    let p = price(model);
    let per = |tokens: u64, rate: f64| tokens as f64 * rate / 1_000_000.0;
    per(u.input_tokens, p.input)
        + per(u.cache_creation_input_tokens, p.input * 1.25)
        + per(u.cache_read_input_tokens, p.cache_read)
        + per(u.output_tokens, p.output)
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct SessionCost {
    pub usd: f64,
    pub requests: u32,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
}

impl SessionCost {
    pub fn add(&mut self, model: &str, u: &Usage) {
        self.usd += usd(model, u);
        self.requests += 1;
        self.input_tokens += u.input_tokens;
        self.output_tokens += u.output_tokens;
        self.cache_read_tokens += u.cache_read_input_tokens;
        self.cache_write_tokens += u.cache_creation_input_tokens;
    }

    /// Past a positive budget (0 = no budget).
    pub fn over(&self, budget_usd: f64) -> bool {
        budget_usd > 0.0 && self.usd >= budget_usd
    }
}

#[derive(Default)]
pub struct CostTracker {
    inner: Mutex<(SessionCost, bool)>,
}

impl CostTracker {
    pub fn snapshot(&self) -> SessionCost {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).0.clone()
    }

    /// Whether the budget warning should be shown now (once per session).
    pub fn take_budget_warning(&self, budget_usd: f64) -> bool {
        let mut g = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if g.0.over(budget_usd) && !g.1 {
            g.1 = true;
            return true;
        }
        false
    }
}

pub fn add(app: &AppHandle, model: &str, usage: &Usage) {
    let snapshot = {
        let tracker = app.state::<CostTracker>();
        let mut g = tracker.inner.lock().unwrap_or_else(|e| e.into_inner());
        g.0.add(model, usage);
        g.0.clone()
    };
    let _ = app.emit(EVT_COST, snapshot);
}

pub fn reset(app: &AppHandle) {
    *app.state::<CostTracker>().inner.lock().unwrap_or_else(|e| e.into_inner()) = Default::default();
    let _ = app.emit(EVT_COST, SessionCost::default());
}

#[tauri::command]
pub fn get_session_cost(tracker: tauri::State<'_, CostTracker>) -> SessionCost {
    tracker.snapshot()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn usage(input: u64, output: u64, read: u64, write: u64) -> Usage {
        Usage { input_tokens: input, output_tokens: output, cache_read_input_tokens: read, cache_creation_input_tokens: write }
    }

    #[test]
    fn sonnet_prices_each_token_kind() {
        let c = usd("claude-sonnet-5-5", &usage(1_000_000, 1_000_000, 1_000_000, 1_000_000));
        assert!((c - (2.0 + 10.0 + 0.10 + 2.5)).abs() < 1e-9, "{c}");
    }

    #[test]
    fn opus_costs_twice_sonnet_and_unknown_models_price_as_sonnet() {
        let u = usage(1000, 500, 20_000, 0);
        assert!((usd("claude-opus-5-5", &u) - 2.0 * usd("claude-sonnet-5-5", &u)).abs() < 1e-12);
        assert_eq!(usd("claude-future", &u), usd("claude-sonnet-5-5", &u));
        assert!(usd("claude-haiku-5-5", &u) < usd("claude-sonnet-5-5", &u) / 10.0);
    }

    #[test]
    fn session_sums_requests_and_checks_budget() {
        let mut s = SessionCost::default();
        s.add("claude-sonnet-5-5", &usage(1000, 1000, 500, 100));
        s.add("claude-haiku-5-5", &usage(10, 10, 0, 0));
        assert_eq!(s.requests, 2);
        assert_eq!(s.input_tokens, 1010);
        assert_eq!(s.cache_read_tokens, 500);
        assert!(!s.over(0.0), "0 means no budget");
        assert!(s.over(s.usd));
        assert!(!s.over(s.usd + 1.0));
    }

    #[test]
    fn budget_warning_fires_once() {
        let t = CostTracker::default();
        t.inner.lock().unwrap().0.add("claude-opus-5-5", &usage(1_000_000, 0, 0, 0));
        assert!(!t.take_budget_warning(10.0));
        assert!(t.take_budget_warning(1.0));
        assert!(!t.take_budget_warning(1.0));
    }
}
