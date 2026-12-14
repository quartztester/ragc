//! Port of stock `rtpacer.c` (see `oracle/stock/rtpacer.c`, verbatim oracle).
//!
//! Seam deviations from stock (each unobservable through the ported
//! surface; full list in NOTES.md): the wall clock, sleep, stderr, env and
//! rate-file reads go through `PacerHost` (stock: compat.c + fprintf +
//! envcache + fopen); the CPU goes through `PacedCpu` (stock: `struct CPU`
//! pointer); the process-global knob memos of stock become per-instance
//! fields, and `set_idle_cap_ns` sets the override on the instance rather
//! than a file-scope global shared by all pacers.

use crate::cfmt;
use crate::cparse;

/// Wall clock + host effects rtpacer needs (the stock free functions).
pub trait PacerHost {
    /// `yagpc_monotonic_seconds()`
    fn now_seconds(&mut self) -> f64;
    /// `yagpc_sleep_seconds()` — caller computes the duration; stock's
    /// no-op rule for `seconds <= 0` lives HERE (rtpacer only calls with
    /// `ahead > minSleepMs > 0`, so the guard is stock-parity, not logic).
    fn sleep_seconds(&mut self, seconds: f64);
    /// raw `getenv` (the memo is the pacer's own, like stock's envcache)
    fn env_var(&mut self, name: &str) -> Option<String>;
    /// `fprintf(stderr, ...)` — one full line, newline excluded
    fn stderr_line(&mut self, line: &str);
    /// `fopen(path, "r")` + contents; `None` when the open fails
    fn read_rate_file(&mut self) -> Option<Vec<u8>>;
}

/// The three CPU entry points rtpacer touches (`elapsedTimeUs`,
/// `psw_get_wait_state`, `cpu_can_wake`, `cpu_advance_idle_ns`).
pub trait PacedCpu {
    fn elapsed_time_us(&self) -> f64;
    fn wait_state(&self) -> bool;
    fn can_wake(&mut self) -> bool;
    fn advance_idle_ns(&mut self, ns: f64);
}

/// `RTPaceResult` — why a paced wait ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PaceResult {
    Resumed,
    Masked,
    Timeout,
    Waiting,
}

impl PaceResult {
    /// `rtpacer_result_name` (stock's `default:` arm = everything else).
    pub fn name(self) -> &'static str {
        match self {
            PaceResult::Resumed => "resumed",
            PaceResult::Masked => "masked",
            PaceResult::Timeout => "timeout",
            PaceResult::Waiting => "waiting",
        }
    }
}

/// `RTPaceRebaseWhy` — which rebase is accounting the write-off.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RebaseWhy {
    Pace,
    Wake,
    Peer,
    Resync,
}

impl RebaseWhy {
    fn idx(self) -> usize {
        self as usize
    }
}

/// `IDLE_CATCHUP_MAX_NS` — 5 ms of simulated time per wait-state pass.
const IDLE_CATCHUP_MAX_NS: f64 = 5_000_000.0;
/// `RTPACE_IDLE_POLL_SECONDS`
pub const IDLE_POLL_SECONDS: f64 = 0.001;

/// `RTPacer` — every field of the stock struct, same meaning.
pub struct Rtpacer {
    pub factor: f64,
    pub rate_check_seconds: f64,
    pub paused: bool,
    pub idle_timeout_ms: f64,
    pub min_sleep_ms: f64,
    pub idle_poll_seconds: f64,

    pub wall_start_seconds: f64,
    pub sim_start_us: f64,
    pub wall_birth_seconds: f64,

    pub idle_start_wall_seconds: f64,
    pub idle_start_sim_us: f64,

    pub stat_last_report_seconds: f64,
    pub stat_idle_wall_seconds: f64,
    pub stat_sleep_seconds: f64,
    pub stat_idle_calls: i64,
    pub stat_capped_calls: i64,
    /// Stock QUARK, pinned by goldens: never incremented (advance_idle
    /// counts capped CALLS but never accumulates dropped ms) — the
    /// `YAGPC_PACETRACE` line always reports "0 ms sim dropped".
    pub stat_capped_lost_ms: f64,
    pub stat_rebase_calls: i64,
    pub stat_rebase_lost_ms: f64,
    pub stat_rebase_why_calls: [i64; 4],
    pub stat_rebase_why_ms: [f64; 4],
    pub stat_idle_loop_wall_s: f64,
    pub stat_idle_loop_sim_s: f64,
    pub stat_flush_wall_s: f64,
    pub stat_flush_calls: i64,
    pub stat_exec_wall_s: f64,
    pub stat_exec_calls: i64,
    pub stat_hold_wall_s: f64,
    pub stat_hold_calls: i64,
    pub stat_hold_got: i64,
    pub gpc_id: i32,

    // knob memos: stock keeps these in function-scope statics through
    // envcache (first answer wins, NULL cached too); here per-instance.
    idle_cap_override_ns: f64,
    catchup_init: bool,
    catchup_ns: f64,
    catchup_env_set: bool,
    report_on: Option<bool>,
    trace_on: Option<bool>,
    rate_path: Option<Option<String>>,
}

impl Rtpacer {
    /// Fresh pacer: `calloc` + `rtpacer_init` (a zeroed struct, then init).
    pub fn new(
        host: &mut dyn PacerHost,
        cpu: &mut dyn PacedCpu,
        factor: f64,
        idle_timeout_ms: f64,
    ) -> Self {
        let mut p = Self {
            factor: 0.0,
            rate_check_seconds: 0.0,
            paused: false,
            idle_timeout_ms: 0.0,
            min_sleep_ms: 0.0,
            idle_poll_seconds: 0.0,
            wall_start_seconds: 0.0,
            sim_start_us: 0.0,
            wall_birth_seconds: 0.0,
            idle_start_wall_seconds: 0.0,
            idle_start_sim_us: 0.0,
            stat_last_report_seconds: 0.0,
            stat_idle_wall_seconds: 0.0,
            stat_sleep_seconds: 0.0,
            stat_idle_calls: 0,
            stat_capped_calls: 0,
            stat_capped_lost_ms: 0.0,
            stat_rebase_calls: 0,
            stat_rebase_lost_ms: 0.0,
            stat_rebase_why_calls: [0; 4],
            stat_rebase_why_ms: [0.0; 4],
            stat_idle_loop_wall_s: 0.0,
            stat_idle_loop_sim_s: 0.0,
            stat_flush_wall_s: 0.0,
            stat_flush_calls: 0,
            stat_exec_wall_s: 0.0,
            stat_exec_calls: 0,
            stat_hold_wall_s: 0.0,
            stat_hold_calls: 0,
            stat_hold_got: 0,
            gpc_id: 0,
            idle_cap_override_ns: 0.0,
            catchup_init: false,
            catchup_ns: IDLE_CATCHUP_MAX_NS,
            catchup_env_set: false,
            report_on: None,
            trace_on: None,
            rate_path: None,
        };
        p.init(host, cpu, factor, idle_timeout_ms);
        p
    }

    /// `rtpacer_init` — note the stock QUIRK: it does NOT clear `paused`
    /// (nor `gpcId`, nor the knob memos). A paused pacer re-inited stays
    /// paused; golden `11-reinit-paused` pins this.
    pub fn init(
        &mut self,
        host: &mut dyn PacerHost,
        cpu: &mut dyn PacedCpu,
        factor: f64,
        idle_timeout_ms: f64,
    ) {
        self.factor = factor;
        self.rate_check_seconds = 0.0;
        self.idle_timeout_ms = idle_timeout_ms;
        self.min_sleep_ms = 2.0;
        self.idle_poll_seconds = IDLE_POLL_SECONDS;
        self.wall_start_seconds = host.now_seconds();
        self.sim_start_us = cpu.elapsed_time_us();
        self.wall_birth_seconds = self.wall_start_seconds;
        self.idle_start_wall_seconds = self.wall_start_seconds;
        self.idle_start_sim_us = self.sim_start_us;
        self.stat_last_report_seconds = self.wall_start_seconds;
        self.stat_idle_wall_seconds = 0.0;
        self.stat_sleep_seconds = 0.0;
        self.stat_idle_calls = 0;
        self.stat_capped_calls = 0;
        self.stat_capped_lost_ms = 0.0;
        self.stat_rebase_calls = 0;
        self.stat_rebase_lost_ms = 0.0;
        for i in 0..4 {
            self.stat_rebase_why_calls[i] = 0;
            self.stat_rebase_why_ms[i] = 0.0;
        }
        self.stat_idle_loop_wall_s = 0.0;
        self.stat_idle_loop_sim_s = 0.0;
        self.stat_flush_wall_s = 0.0;
        self.stat_flush_calls = 0;
        self.stat_exec_wall_s = 0.0;
        self.stat_exec_calls = 0;
        self.stat_hold_wall_s = 0.0;
        self.stat_hold_calls = 0;
        self.stat_hold_got = 0;
    }

    /// `rtpacer_set_idle_cap_ns` — stock file-scope global (deviation:
    /// per-instance here); `ns <= 0` ignored.
    pub fn set_idle_cap_ns(&mut self, ns: f64) {
        if ns > 0.0 {
            self.idle_cap_override_ns = ns;
        }
    }

    /// `idle_catchup_max_ns` — env knob `YAGPC_IDLE_CATCHUP_MS` (full-string
    /// strtod, `v > 0`, memoised incl. absence), else the override if set and
    /// the env is absent ("the environment still wins"), else 5 ms.
    fn idle_catchup_max_ns(&mut self, host: &mut dyn PacerHost) -> f64 {
        if !self.catchup_init {
            self.catchup_init = true;
            if let Some(e) = host.env_var("YAGPC_IDLE_CATCHUP_MS") {
                self.catchup_env_set = true;
                if let Some(v) = cparse::strtod_full(&e) {
                    if v > 0.0 {
                        self.catchup_ns = v * 1e6;
                    }
                }
            }
        }
        if self.idle_cap_override_ns > 0.0 && !self.catchup_env_set {
            return self.idle_cap_override_ns;
        }
        self.catchup_ns
    }

    /// `rtpacer_report` — the 2 s `YAGPC_PACETRACE` line block.
    fn report(&mut self, host: &mut dyn PacerHost, cpu: &dyn PacedCpu) {
        let on = match self.report_on {
            Some(b) => b,
            None => {
                let b = host.env_var("YAGPC_PACETRACE").is_some();
                self.report_on = Some(b);
                b
            }
        };
        if !on {
            return;
        }
        let now = host.now_seconds();
        if now - self.stat_last_report_seconds < 2.0 {
            return;
        }
        let wall = now - self.wall_birth_seconds;
        let sim = cpu.elapsed_time_us() / 1e6;
        let g = self.gpc_id;
        host.stderr_line(&format!(
            "PACE gpc={g} wall={wall:>8.2}s sim={sim:>8.2}s rate={:.3} | idle: {} calls {:.2}s wall, capped {} ({:.0} ms sim dropped) | slept {:.2}s | rebase {} ({:.1}s written off)",
            if wall > 0.0 { sim / wall } else { 0.0 },
            self.stat_idle_calls,
            self.stat_idle_wall_seconds,
            self.stat_capped_calls,
            self.stat_capped_lost_ms,
            self.stat_sleep_seconds,
            self.stat_rebase_calls,
            self.stat_rebase_lost_ms / 1000.0,
        ));
        let w = &self.stat_rebase_why_calls;
        let m = &self.stat_rebase_why_ms;
        host.stderr_line(&format!(
            "  gpc={g} rebase by cause: pace {}/{:.1}s  wake {}/{:.1}s  peer {}/{:.1}s  resync {}/{:.1}s",
            w[0], m[0] / 1000.0, w[1], m[1] / 1000.0, w[2], m[2] / 1000.0, w[3], m[3] / 1000.0,
        ));
        host.stderr_line(&format!(
            "  gpc={g} exec1: {} calls {:.2}s wall ({:.3} us each)",
            self.stat_exec_calls,
            self.stat_exec_wall_s,
            if self.stat_exec_calls != 0 { self.stat_exec_wall_s * 1e6 / self.stat_exec_calls as f64 } else { 0.0 },
        ));
        host.stderr_line(&format!(
            "  gpc={g} bus service: {} calls {:.2}s wall ({:.3} us each)",
            self.stat_flush_calls,
            self.stat_flush_wall_s,
            if self.stat_flush_calls != 0 { self.stat_flush_wall_s * 1e6 / self.stat_flush_calls as f64 } else { 0.0 },
        ));
        host.stderr_line(&format!(
            "  gpc={g} peer holds: {} ({} answered) {:.2}s wall, {:.3} ms each",
            self.stat_hold_calls,
            self.stat_hold_got,
            self.stat_hold_wall_s,
            if self.stat_hold_calls != 0 { self.stat_hold_wall_s * 1000.0 / self.stat_hold_calls as f64 } else { 0.0 },
        ));
        host.stderr_line(&format!(
            "  gpc={g} wait loop: {:.2}s wall delivered {:.2}s sim ({:.3})",
            self.stat_idle_loop_wall_s,
            self.stat_idle_loop_sim_s,
            if self.stat_idle_loop_wall_s > 0.0 { self.stat_idle_loop_sim_s / self.stat_idle_loop_wall_s } else { 0.0 },
        ));
        self.stat_last_report_seconds = now;
    }

    /// `rate_poll` — `YAGPC_RATE_FILE`, 0.5 s wall throttle, `fscanf("%lf")`:
    /// 0 => pause (hold, nothing re-origins); positive => re-origin the
    /// clocks then change the factor; unparsable/negative => ignored.
    fn rate_poll(&mut self, host: &mut dyn PacerHost, cpu: &mut dyn PacedCpu) {
        let path = match &self.rate_path {
            Some(p) => p.clone(),
            None => {
                let p = host.env_var("YAGPC_RATE_FILE");
                self.rate_path = Some(p.clone());
                p
            }
        };
        let Some(path) = path else { return };
        let now = host.now_seconds();
        if now - self.rate_check_seconds < 0.5 {
            return;
        }
        self.rate_check_seconds = now;
        // The path is dynamic here so the file IO stays behind the host
        // seam; stock re-open()s the path twice a second.
        let _ = &path;
        let contents = match host.read_rate_file() {
            Some(c) => c,
            None => return,
        };
        let Some(v) = cparse::fscanf_f64(&contents) else { return };
        if v < 0.0 {
            return;
        }
        if v == 0.0 {
            if !self.paused {
                self.paused = true;
                host.stderr_line(&format!(
                    "rtpacer: gpc={} PAUSED at sim t={:.3} s",
                    self.gpc_id,
                    cpu.elapsed_time_us() / 1e6
                ));
            }
            return;
        }
        if v == self.factor && !self.paused {
            return;
        }
        let was_paused = self.paused;
        self.paused = false;
        self.wall_start_seconds = now;
        self.sim_start_us = cpu.elapsed_time_us();
        self.idle_start_wall_seconds = now;
        self.idle_start_sim_us = self.sim_start_us;
        host.stderr_line(&format!(
            "rtpacer: gpc={} {} {} -> {} at sim t={:.3} s",
            self.gpc_id,
            if was_paused { "RESUMED, rate" } else { "rate" },
            if was_paused { cfmt::g(0.0) } else { cfmt::g(self.factor) },
            cfmt::g(v),
            cpu.elapsed_time_us() / 1e6
        ));
        self.factor = v;
    }

    /// `rtpacer_paused`
    pub fn paused(&self) -> bool {
        self.paused
    }

    /// `rtpacer_pause_poll` — throttle off, then one `rate_poll`.
    pub fn pause_poll(&mut self, host: &mut dyn PacerHost, cpu: &mut dyn PacedCpu) {
        self.rate_check_seconds = 0.0;
        self.rate_poll(host, cpu);
    }

    /// `rtpacer_ahead_ms` — simulated ms ahead of the wall clock
    /// (negative = behind). Held or non-positive factor: neither.
    pub fn ahead_ms(&self, host: &mut dyn PacerHost, cpu: &dyn PacedCpu) -> f64 {
        if self.paused || !(self.factor > 0.0) {
            return 0.0;
        }
        let sim_ms = (cpu.elapsed_time_us() - self.sim_start_us) / 1000.0 / self.factor;
        let wall_ms = (host.now_seconds() - self.wall_start_seconds) * 1000.0;
        sim_ms - wall_ms
    }

    /// `rtpacer_pace` — sleep off a lead past `minSleepMs`; NEVER rebases
    /// when merely behind (stock's 21%-loss lesson, see rtpacer.c comment).
    pub fn pace(&mut self, host: &mut dyn PacerHost, cpu: &mut dyn PacedCpu) {
        self.rate_poll(host, cpu);
        self.report(host, cpu);
        if self.paused {
            return;
        }
        let ahead = self.ahead_ms(host, cpu);
        if ahead > self.min_sleep_ms {
            let t0 = host.now_seconds();
            host.sleep_seconds(ahead / 1000.0);
            self.stat_sleep_seconds += host.now_seconds() - t0;
        }
    }

    /// `rtpacer_rebase` — move the origin to now, writing off a deficit
    /// (counted by cause) and forgetting it forever.
    pub fn rebase(&mut self, host: &mut dyn PacerHost, cpu: &mut dyn PacedCpu, why: RebaseWhy) {
        let behind_ms = -self.ahead_ms(host, cpu);
        if behind_ms > 0.0 {
            self.stat_rebase_calls += 1;
            self.stat_rebase_lost_ms += behind_ms;
            self.stat_rebase_why_calls[why.idx()] += 1;
            self.stat_rebase_why_ms[why.idx()] += behind_ms;
        }
        self.wall_start_seconds = host.now_seconds();
        self.sim_start_us = cpu.elapsed_time_us();
    }

    /// `rtpacer_note_idle_loop`
    pub fn note_idle_loop(&mut self, wall_seconds: f64, sim_seconds: f64) {
        self.stat_idle_loop_wall_s += wall_seconds;
        self.stat_idle_loop_sim_s += sim_seconds;
    }

    /// `rtpacer_note_peer_hold`
    pub fn note_peer_hold(&mut self, wall_seconds: f64, got: bool) {
        self.stat_hold_wall_s += wall_seconds;
        self.stat_hold_calls += 1;
        if got {
            self.stat_hold_got += 1;
        }
    }

    /// `rtpacer_note_bus_service`
    pub fn note_bus_service(&mut self, wall_seconds: f64) {
        self.stat_flush_wall_s += wall_seconds;
        self.stat_flush_calls += 1;
    }

    /// `rtpacer_note_exec`
    pub fn note_exec(&mut self, wall_seconds: f64) {
        self.stat_exec_wall_s += wall_seconds;
        self.stat_exec_calls += 1;
    }

    /// `rtpacer_resync` — the HOST stopped the machine; forget the wall gap
    /// (rebase + re-anchor the wait start).
    pub fn resync(&mut self, host: &mut dyn PacerHost, cpu: &mut dyn PacedCpu) {
        self.rebase(host, cpu, RebaseWhy::Resync);
        self.idle_start_wall_seconds = host.now_seconds();
        self.idle_start_sim_us = cpu.elapsed_time_us();
    }

    /// `rtpacer_enter_idle`
    pub fn enter_idle(&mut self, host: &mut dyn PacerHost, cpu: &mut dyn PacedCpu) {
        self.idle_start_wall_seconds = host.now_seconds();
        self.idle_start_sim_us = cpu.elapsed_time_us();
    }

    /// `rtpacer_advance_idle` — one pass of the wait-state loop: convert
    /// wall-behind into capped simulated advance, wake-check, timeout-check.
    pub fn advance_idle(&mut self, host: &mut dyn PacerHost, cpu: &mut dyn PacedCpu) -> PaceResult {
        self.rate_poll(host, cpu);
        self.report(host, cpu);
        if self.paused {
            // held: no time passes, and a long pause is not an idle timeout
            self.idle_start_wall_seconds = host.now_seconds();
            self.idle_start_sim_us = cpu.elapsed_time_us();
            return PaceResult::Waiting;
        }
        let stat_t0 = host.now_seconds();
        self.stat_idle_calls += 1;
        if cpu.wait_state() {
            if !cpu.can_wake() {
                return PaceResult::Masked;
            }
            let mut owed_ns = -self.ahead_ms(host, cpu) * 1e6 * self.factor;
            let cap = self.idle_catchup_max_ns(host);
            if owed_ns > cap {
                self.stat_capped_calls += 1;
                owed_ns = cap;
            }
            let trace = match self.trace_on {
                Some(b) => b,
                None => {
                    let b = host.env_var("YAGPC_IDLE_CATCHUP_TRACE").is_some();
                    self.trace_on = Some(b);
                    b
                }
            };
            if owed_ns > 1e6 && trace {
                host.stderr_line(&format!(
                    "CATCHUP gpc={} repaid {:.3} ms of simulated time in one pass (cap {:.3} ms, FCOS sync timeout 3.85 ms) t={:.6}",
                    self.gpc_id,
                    owed_ns / 1e6,
                    cap / 1e6,
                    cpu.elapsed_time_us() / 1e6
                ));
            }
            if owed_ns > 0.0 {
                cpu.advance_idle_ns(owed_ns);
            }
        }
        if !cpu.wait_state() {
            return PaceResult::Resumed;
        }
        self.stat_idle_wall_seconds += host.now_seconds() - stat_t0;
        let idle_ms = (host.now_seconds() - self.idle_start_wall_seconds) * 1000.0;
        if idle_ms > self.idle_timeout_ms {
            PaceResult::Timeout
        } else {
            PaceResult::Waiting
        }
    }

    /// `rtpacer_wall_ms`
    pub fn wall_ms(&self, host: &mut dyn PacerHost) -> f64 {
        (host.now_seconds() - self.wall_birth_seconds) * 1000.0
    }
}

/// Production `PacerHost`: `std::time::Instant` origin at construction
/// (stock origin = boot; only deltas are ever observable, same deviation
/// as yashuttle-support's compat.rs), stderr via `eprintln!`, real env +
/// rate file.
pub struct StdPacerHost {
    birth: std::time::Instant,
}

impl StdPacerHost {
    pub fn new() -> Self {
        Self { birth: std::time::Instant::now() }
    }
}

impl Default for StdPacerHost {
    fn default() -> Self {
        Self::new()
    }
}

impl PacerHost for StdPacerHost {
    fn now_seconds(&mut self) -> f64 {
        self.birth.elapsed().as_secs_f64()
    }
    fn sleep_seconds(&mut self, seconds: f64) {
        // stock yagpc_sleep_seconds: no-op unless seconds > 0
        if seconds.is_finite() && seconds > 0.0 {
            std::thread::sleep(std::time::Duration::from_secs_f64(seconds));
        }
    }
    fn env_var(&mut self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }
    fn stderr_line(&mut self, line: &str) {
        eprintln!("{line}");
    }
    fn read_rate_file(&mut self) -> Option<Vec<u8>> {
        std::fs::read(std::env::var_os("YAGPC_RATE_FILE")?).ok()
    }
}
