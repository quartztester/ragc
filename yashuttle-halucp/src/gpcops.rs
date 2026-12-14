//! Rust port of gpcops.c's deterministic core: the engine-status
//! decision priority and the default channel-6/5 IO behavior.
//!
//! NOT ported (CPU/debugger/AGEHarness-tier glue this crate cannot
//! instantiate — see NOTES.md): yagpc2_engine's instruction pre-decode +
//! ap101_exec1, htrace snapshot/diff/print, yagpc2_debugger, the
//! AGEHarness initializer, and the debugger-state create/destroy. The
//! pieces below are gpcops.c's only headless-testable logic; the engine
//! trap gate (`active && halucp_is_trap_addr -> halucp_check_trap`) is
//! reproduced by `engine_trap_gate` and is byte-pinned through the same
//! goldens as the trap layer itself.

use crate::halucp::HalUcp;

/// yaGpcIntegration.h's GpcEngineStatus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpcEngineStatus {
    Running,
    /// 1000 + real AERROR number
    HalSError(u32),
    HaltedNormal,
    HaltedUnhandledEof,
    HaltedStarved,
    ErrorInvalidOpcode,
    ErrorUnhandledTrap,
    ErrorBounds,
    ErrorStackDepth,
    ErrorUndefinedCall,
    ErrorInternal,
}

impl GpcEngineStatus {
    /// Wire value from the C enum (used by the STATUS probe command).
    pub fn code(self) -> i32 {
        match self {
            GpcEngineStatus::Running => 0,
            GpcEngineStatus::HalSError(n) => 1000 + n as i32,
            GpcEngineStatus::HaltedNormal => -1,
            GpcEngineStatus::HaltedUnhandledEof => -2,
            GpcEngineStatus::HaltedStarved => -3,
            GpcEngineStatus::ErrorInvalidOpcode => -4,
            GpcEngineStatus::ErrorUnhandledTrap => -5,
            GpcEngineStatus::ErrorBounds => -6,
            GpcEngineStatus::ErrorStackDepth => -7,
            GpcEngineStatus::ErrorUndefinedCall => -8,
            GpcEngineStatus::ErrorInternal => -9,
        }
    }
}

/// yagpc2_engine()'s post-execution status priority, in the stock order:
/// fresh SEND ERROR one-shot wins (and is consumed), then wait-state
/// (normal vs unhandled-EOF via the haltedOnUnhandledEof flag), then a
/// trapped-without-halting SVC, else running. Decode-failure
/// (INVALID_OPCODE) is the cpu tier's call, not modelled here.
pub fn engine_status(h: &mut HalUcp) -> GpcEngineStatus {
    if h.send_error_pending {
        h.send_error_pending = false;
        return GpcEngineStatus::HalSError(h.last_err_num as u32);
    }
    if h.cpu.psw.wait_state() {
        return if h.halted_on_unhandled_eof {
            GpcEngineStatus::HaltedUnhandledEof
        } else {
            GpcEngineStatus::HaltedNormal
        };
    }
    if h.svc_trapped {
        return GpcEngineStatus::ErrorUnhandledTrap;
    }
    GpcEngineStatus::Running
}

/// The engine()'s trap gate exactly as gpcops.c does it before
/// ap101_exec1 (the pre-existing gap its own comment documents):
/// active && is_trap_addr(nia) -> check_trap. Returns whether the trap
/// was consumed.
pub fn engine_trap_gate(h: &mut HalUcp, nia: u32) -> bool {
    if h.active && h.is_trap_addr(nia) {
        h.check_trap(nia);
        true
    } else {
        false
    }
}

/// default_output(): every channel except HAL/S's conventional output
/// channel 6 discards.
pub fn default_output_accepts(channel: i32) -> bool {
    channel == 6
}

/// default_input()'s line normalization: strip a trailing LF, then a
/// trailing CR (CRLF-terminated source); returns false (== immediate
/// EOF == the stock `false` from fgets failure) only when given None.
pub fn default_input_line(raw: Option<&[u8]>) -> Option<Vec<u8>> {
    let mut buf = raw?.to_vec();
    if buf.last() == Some(&b'\n') {
        buf.pop();
        if buf.last() == Some(&b'\r') {
            buf.pop();
        }
    }
    Some(buf)
}

/// gpcops_input_shim(): the synchronous notify-then-immediately-answer
/// pattern — pull a line from the driver, feed it (or EOF) back right
/// away. Returns the line fed (None == EOF fed).
pub fn input_shim_answer(h: &mut HalUcp, pull: impl FnOnce(i32) -> Option<Vec<u8>>) -> Option<Vec<u8>> {
    let channel = h.channel;
    let line = pull(channel);
    match line {
        Some(ref l) => h.provide_input(l),
        None => h.provide_eof(),
    }
    line
}
