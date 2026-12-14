//! Env knobs.  The stock modules read them through `envcache.c` / `getenv`,
//! which memoize at first read — the environment cannot change during a run.
//! The port snapshots the map once at construction, the same answers.

use std::collections::BTreeMap;

#[derive(Clone, Debug, Default)]
pub struct Env {
    pub vars: BTreeMap<String, String>,
}

impl Env {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.vars.get(name).map(|s| s.as_str())
    }
    /// atof semantics for the numbers these knobs take (see NOTES: the probe
    /// only ever sets clean numbers, so parse-failure -> None -> default).
    pub fn f64(&self, name: &str) -> Option<f64> {
        self.get(name).and_then(|s| s.parse::<f64>().ok())
    }
    /// `envd(name, dflt)`: the value when set and non-empty, else the default.
    pub fn f64_d(&self, name: &str, dflt: f64) -> f64 {
        match self.get(name) {
            Some(v) if !v.is_empty() => v.parse::<f64>().unwrap_or(0.0),
            _ => dflt,
        }
    }
}
