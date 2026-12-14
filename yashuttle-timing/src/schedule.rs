//! Port of oracle/stock/schedule.c — the minimal HAL/S TASK/SCHEDULE/WAIT
//! task executive yaGPC2 substitutes for FCOS. Cooperative dispatch, pure
//! virtual time (`Cpu::elapsed_time_us`), deterministic. Sibling helpers
//! (mcm_get16/mcm_set16, register/PSW access, cpu_g_expand) come from the
//! private `seam` module; semantics verified against the stock sources.

use crate::seam::{Cpu, OPTYPE_BRCH};

pub const SCHED_MAX_TASKS: usize = 32;
pub const SCHED_MAX_CODE_LOCKS: usize = 16;

// TaskState enum, values pinned to the C enumeration.
pub const TASK_SLOT_FREE: u8 = 0;
pub const TASK_STATE_READY: u8 = 1;
pub const TASK_STATE_RUNNING: u8 = 2;
pub const TASK_STATE_WAITING: u8 = 3;
pub const TASK_STATE_DORMANT: u8 = 4;
pub const TASK_STATE_WAITING_FOR_DEPENDENTS: u8 = 5;

// RepeatMode enum (FLAGS bits 6-7).
pub const SCHED_REPEAT_NONE: u8 = 0;
pub const SCHED_REPEAT_BARE: u8 = 1;
pub const SCHED_REPEAT_EVERY: u8 = 2;
pub const SCHED_REPEAT_AFTER: u8 = 3;

/// ageharness.h-parallel saved context (schedule.h TaskContext).
#[derive(Clone, Copy, Default)]
pub struct TaskContext {
    pub r: [u32; 8],
    pub fp: [u32; 8],
    pub nia: u32,
    pub cc: u32,
    pub psw1: u32,
    pub psw2: u32,
}

#[derive(Clone)]
pub struct ScheduledTask {
    pub state: u8,
    pub pde_addr: u32,
    pub entry_point: u32,
    pub priority: i32,
    pub is_primal: bool,
    pub has_run: bool,
    pub has_repeat: bool,
    pub repeat_mode: u8,
    pub repeat_interval_us: f64,
    pub repeat_phase_ref_us: f64,
    pub has_until_time: bool,
    pub until_time_us: f64,
    pub has_until_event: bool,
    pub until_event_is_until_form: bool,
    pub until_event_desc_addr: u32,
    pub completed_first_cycle: bool,
    pub wake_deadline_us: f64,
    pub event_desc_addr: u32,
    pub parent_idx: i32,
    pub pending_close_after_dependents: bool,
    pub cancelled: bool,
    pub waiting_on_code_lock_id: u32,
    pub waiting_on_data_lock_mask: u32,
    pub held_data_lock_mask: u32,
    pub ctx: TaskContext,
}

impl Default for ScheduledTask {
    fn default() -> Self {
        // mirrors memset(t, 0, ..) then explicit parentIdx handling
        ScheduledTask {
            state: TASK_SLOT_FREE,
            pde_addr: 0,
            entry_point: 0,
            priority: 0,
            is_primal: false,
            has_run: false,
            has_repeat: false,
            repeat_mode: SCHED_REPEAT_NONE,
            repeat_interval_us: 0.0,
            repeat_phase_ref_us: 0.0,
            has_until_time: false,
            until_time_us: 0.0,
            has_until_event: false,
            until_event_is_until_form: false,
            until_event_desc_addr: 0,
            completed_first_cycle: false,
            wake_deadline_us: 0.0,
            event_desc_addr: 0,
            parent_idx: -1,
            pending_close_after_dependents: false,
            cancelled: false,
            waiting_on_code_lock_id: 0,
            waiting_on_data_lock_mask: 0,
            held_data_lock_mask: 0,
            ctx: TaskContext::default(),
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct CodeLock {
    pub lock_id: u32,
    pub holder_idx: i32,
}

#[derive(Clone)]
pub struct Scheduler {
    pub tasks: Vec<ScheduledTask>,
    pub count: usize,
    pub running_idx: i32,
    pub code_locks: Vec<CodeLock>,
}

impl Scheduler {
    /// sched_init()
    pub fn new() -> Self {
        Scheduler {
            tasks: (0..SCHED_MAX_TASKS).map(|_| ScheduledTask::default()).collect(),
            count: 0,
            running_idx: -1,
            code_locks: vec![CodeLock::default(); SCHED_MAX_CODE_LOCKS],
        }
    }

    /// sched_alloc_slot(): first FREE slot, or -1 (stock silently drops).
    fn alloc_slot(&mut self) -> i32 {
        for i in 0..SCHED_MAX_TASKS {
            if self.tasks[i].state == TASK_SLOT_FREE {
                if i >= self.count {
                    self.count = i + 1;
                }
                return i as i32;
            }
        }
        -1
    }

    /// sched_find_by_pde()
    fn find_by_pde(&self, pde_addr: u32) -> i32 {
        for i in 0..self.count {
            if self.tasks[i].state != TASK_SLOT_FREE && self.tasks[i].pde_addr == pde_addr {
                return i as i32;
            }
        }
        -1
    }

    /// sched_set_active_flag(): PDE+0 bit 0 via main storage.
    fn set_active_flag(cpu: &mut Cpu, pde_addr: u32, active: bool) {
        let mut hw = cpu.storage.get16(pde_addr);
        if active {
            hw |= 1;
        } else {
            hw &= !1;
        }
        cpu.storage.set16(pde_addr, hw);
    }

    /// sched_task_active()
    fn task_active(cpu: &Cpu, pde_addr: u32) -> bool {
        (cpu.storage.get16(pde_addr) & 1) != 0
    }

    /// sched_event_expr_true(): plain / NOT / AND-chain / OR-chain descriptor.
    fn event_expr_true(cpu: &Cpu, desc_addr: u32) -> bool {
        let opcode = cpu.storage.get16(desc_addr);
        if opcode == 0x1800 {
            let pde = cpu.storage.get16(desc_addr + 2);
            return !Self::task_active(cpu, pde);
        }
        if opcode == 0x0000 {
            let pde = cpu.storage.get16(desc_addr + 2);
            return Self::task_active(cpu, pde);
        }
        let n = (((opcode >> 12) & 0xf) / 2) as usize + 1;
        let is_and = ((opcode >> 8) & 0xf) == 3;
        for i in 0..n {
            let pde = cpu.storage.get16(desc_addr + 2 + i as u32);
            let active = Self::task_active(cpu, pde);
            if is_and && !active {
                return false;
            }
            if !is_and && active {
                return true;
            }
        }
        is_and
    }

    /// sched_has_active_dependents()
    fn has_active_dependents(&self, idx: i32) -> bool {
        (0..self.count).any(|i| {
            self.tasks[i].state != TASK_SLOT_FREE && self.tasks[i].parent_idx == idx
        })
    }

    /// sched_notify_dependent_finished()
    fn notify_dependent_finished(&mut self, cpu: &mut Cpu, finished_idx: i32) {
        self.ndf_inner(cpu, finished_idx);
    }

    // boxed-free recursion helper: re-entrance only mutates slots + recurses
    fn ndf_inner(&mut self, cpu: &mut Cpu, finished_idx: i32) {
        let parent_idx = self.tasks[finished_idx as usize].parent_idx;
        if parent_idx < 0 {
            return;
        }
        if self.tasks[parent_idx as usize].state != TASK_STATE_WAITING_FOR_DEPENDENTS {
            return;
        }
        if self.has_active_dependents(parent_idx) {
            return;
        }
        let pending_close = self.tasks[parent_idx as usize].pending_close_after_dependents;
        if pending_close {
            let pde = self.tasks[parent_idx as usize].pde_addr;
            self.tasks[parent_idx as usize].state = TASK_SLOT_FREE;
            Self::set_active_flag(cpu, pde, false);
            let pi = parent_idx;
            self.notify_dependent_finished(cpu, pi); // cascade further up
        } else {
            self.tasks[parent_idx as usize].state = TASK_STATE_READY;
        }
    }

    /// sched_terminate_idx_and_dependents()
    fn terminate_idx_and_dependents(&mut self, cpu: &mut Cpu, idx: i32) {
        let kids: Vec<i32> = (0..self.count)
            .filter(|&i| {
                self.tasks[i].state != TASK_SLOT_FREE && self.tasks[i].parent_idx == idx
            })
            .map(|i| i as i32)
            .collect();
        for k in kids {
            self.terminate_idx_and_dependents(cpu, k);
        }
        self.tasks[idx as usize].state = TASK_SLOT_FREE;
        let pde = self.tasks[idx as usize].pde_addr;
        Self::set_active_flag(cpu, pde, false);
        self.notify_dependent_finished(cpu, idx);
    }

    /// sched_cancel_idx_and_dependents()
    fn cancel_idx_and_dependents(&mut self, cpu: &mut Cpu, idx: i32) {
        if idx == self.running_idx {
            self.tasks[idx as usize].cancelled = true;
            return;
        }
        let kids: Vec<i32> = (0..self.count)
            .filter(|&i| {
                self.tasks[i].state != TASK_SLOT_FREE && self.tasks[i].parent_idx == idx
            })
            .map(|i| i as i32)
            .collect();
        for k in kids {
            self.cancel_idx_and_dependents(cpu, k);
        }
        if self.has_active_dependents(idx) {
            self.tasks[idx as usize].state = TASK_STATE_WAITING_FOR_DEPENDENTS;
            self.tasks[idx as usize].pending_close_after_dependents = true;
        } else {
            self.tasks[idx as usize].state = TASK_SLOT_FREE;
            let pde = self.tasks[idx as usize].pde_addr;
            Self::set_active_flag(cpu, pde, false);
            self.notify_dependent_finished(cpu, idx);
        }
    }

    /// sched_find_code_lock()
    fn find_code_lock(&self, lock_id: u32) -> i32 {
        for i in 0..SCHED_MAX_CODE_LOCKS {
            if self.code_locks[i].lock_id == lock_id {
                return i as i32;
            }
        }
        -1
    }

    /// sched_held_data_lock_mask()
    fn held_data_lock_mask(&self, exclude_idx: i32) -> u32 {
        let mut mask = 0u32;
        for i in 0..self.count {
            if i as i32 == exclude_idx || self.tasks[i].state == TASK_SLOT_FREE {
                continue;
            }
            mask |= self.tasks[i].held_data_lock_mask;
        }
        mask
    }

    /// sched_grant_code_lock()
    fn grant_code_lock(&mut self, lock_id: u32, holder_idx: i32) {
        for i in 0..SCHED_MAX_CODE_LOCKS {
            if self.code_locks[i].lock_id == 0 {
                self.code_locks[i].lock_id = lock_id;
                self.code_locks[i].holder_idx = holder_idx;
                return;
            }
        }
        // table full: silently dropped (stock precedent)
    }

    /// sched_save_context()
    fn save_context(cpu: &Cpu, ctx: &mut TaskContext) {
        let bank = cpu.psw.reg_set();
        for i in 0..8 {
            ctx.r[i] = cpu.reg_files[bank].regs[i];
            ctx.fp[i] = cpu.reg_files[2].regs[i];
        }
        ctx.nia = cpu.psw.nia();
        ctx.cc = cpu.psw.cc();
        ctx.psw1 = cpu.psw.psw1;
        ctx.psw2 = cpu.psw.psw2;
    }

    /// sched_restore_context(): psw_load first, so r[] lands in the bank
    /// the restored reg-set bit selects (never the pre-restore one).
    fn restore_context(cpu: &mut Cpu, ctx: &TaskContext) {
        cpu.psw.load(ctx.psw1, ctx.psw2);
        let bank = cpu.psw.reg_set();
        for i in 0..8 {
            cpu.reg_files[bank].regs[i] = ctx.r[i];
            cpu.reg_files[2].regs[i] = ctx.fp[i];
        }
    }

    /// decode_pde_far_pointer(): cpu_g_expand with OPTYPE_BRCH.
    fn decode_pde_far_pointer(cpu: &Cpu, raw: u32) -> u32 {
        cpu.g_expand(raw, OPTYPE_BRCH)
    }

    /// Lazy primal engagement (identical block in five stock handlers).
    fn engage_primal(&mut self) {
        let idx = self.alloc_slot();
        self.tasks[idx as usize].is_primal = true;
        self.tasks[idx as usize].parent_idx = -1;
        self.tasks[idx as usize].state = TASK_STATE_RUNNING;
        self.tasks[idx as usize].has_run = true;
        self.running_idx = idx;
    }

    /// sched_dispatch()
    fn dispatch(&mut self, cpu: &mut Cpu) {
        loop {
            // between-cycles cancellation pre-pass (UNTIL time, WHILE/UNTIL event)
            for i in 0..self.count {
                let t = &self.tasks[i];
                let until_time_hit = t.state == TASK_STATE_DORMANT
                    && t.has_until_time
                    && cpu.elapsed_time_us >= t.until_time_us;
                let gate = if t.until_event_is_until_form {
                    t.completed_first_cycle
                } else {
                    true
                };
                let until_event_hit = t.state == TASK_STATE_DORMANT
                    && t.has_until_event
                    && gate
                    && {
                        let true_val = Self::event_expr_true(cpu, t.until_event_desc_addr);
                        if t.until_event_is_until_form {
                            true_val
                        } else {
                            !true_val
                        }
                    };
                if until_time_hit {
                    self.cancel_idx_and_dependents(cpu, i as i32);
                    continue;
                }
                if until_event_hit {
                    self.cancel_idx_and_dependents(cpu, i as i32);
                }
            }

            let mut best: i32 = -1;
            for i in 0..self.count {
                let t = &self.tasks[i];
                if t.state != TASK_STATE_READY
                    && t.state != TASK_STATE_DORMANT
                    && t.state != TASK_STATE_WAITING
                {
                    continue;
                }
                if t.state != TASK_STATE_READY {
                    if t.event_desc_addr != 0 {
                        if !Self::event_expr_true(cpu, t.event_desc_addr) {
                            continue;
                        }
                    } else if t.waiting_on_code_lock_id != 0 {
                        if self.find_code_lock(t.waiting_on_code_lock_id) >= 0 {
                            continue; // still held
                        }
                    } else if t.waiting_on_data_lock_mask != 0 {
                        if (self.held_data_lock_mask(i as i32) & t.waiting_on_data_lock_mask) != 0 {
                            continue; // still overlapping
                        }
                    } else if t.wake_deadline_us > cpu.elapsed_time_us {
                        continue;
                    }
                }
                if best == -1 || t.priority > self.tasks[best as usize].priority {
                    best = i as i32;
                }
            }
            if best != -1 {
                let bi = best as usize;
                self.tasks[bi].event_desc_addr = 0; // about to run; drop stale gate pointer
                let (code_id, data_mask) =
                    (self.tasks[bi].waiting_on_code_lock_id, self.tasks[bi].waiting_on_data_lock_mask);
                if code_id != 0 {
                    self.grant_code_lock(code_id, best);
                    self.tasks[bi].waiting_on_code_lock_id = 0;
                } else if data_mask != 0 {
                    self.tasks[bi].held_data_lock_mask |= data_mask;
                    self.tasks[bi].waiting_on_data_lock_mask = 0;
                }
                if !self.tasks[bi].has_run {
                    let ep = self.tasks[bi].entry_point;
                    cpu.psw.set_nia(ep);
                    self.tasks[bi].has_run = true;
                } else {
                    let ctx = self.tasks[bi].ctx;
                    Self::restore_context(cpu, &ctx);
                }
                self.tasks[bi].state = TASK_STATE_RUNNING;
                self.running_idx = best;
                return;
            }
            // nothing ready: fast-forward to the earliest pending deadline
            let mut earliest: f64 = -1.0;
            for i in 0..self.count {
                let t = &self.tasks[i];
                if t.state != TASK_STATE_WAITING && t.state != TASK_STATE_DORMANT {
                    continue;
                }
                if t.event_desc_addr != 0
                    || t.waiting_on_code_lock_id != 0
                    || t.waiting_on_data_lock_mask != 0
                {
                    continue;
                }
                if earliest < 0.0 || t.wake_deadline_us < earliest {
                    earliest = t.wake_deadline_us;
                }
                if t.state == TASK_STATE_DORMANT
                    && t.has_until_time
                    && (earliest < 0.0 || t.until_time_us < earliest)
                {
                    earliest = t.until_time_us;
                }
            }
            if earliest < 0.0 {
                return; // nothing time-satisfiable anywhere; leave primal live
            }
            cpu.elapsed_time_us = earliest;
        }
    }

    /// sched_handle_schedule_svc()
    pub fn handle_schedule_svc(
        &mut self,
        cpu: &mut Cpu,
        priority: i32,
        pde_addr: u32,
        initial_wake_deadline_us: f64,
        repeat_mode: u8,
        repeat_interval_us: f64,
        has_until_time: bool,
        until_time_us: f64,
        has_until_event: bool,
        until_event_is_until_form: bool,
        until_event_desc_addr: u32,
        dependent: bool,
    ) -> bool {
        if dependent && self.running_idx < 0 {
            self.engage_primal();
        }
        let mut idx = self.find_by_pde(pde_addr);
        if idx < 0 {
            idx = self.alloc_slot();
        }
        if idx < 0 {
            return true; // out of slots: SVC still "handled" (stock)
        }
        let mut t = ScheduledTask::default(); // memset(t,0,..) analogue
        t.pde_addr = pde_addr;
        let raw = cpu.storage.get16(pde_addr + 2);
        t.entry_point = Self::decode_pde_far_pointer(cpu, raw);
        t.priority = priority;
        t.is_primal = false;
        t.parent_idx = if dependent { self.running_idx } else { -1 };
        t.has_repeat = repeat_mode != SCHED_REPEAT_NONE;
        t.repeat_mode = repeat_mode;
        t.repeat_interval_us = repeat_interval_us;
        t.has_until_time = has_until_time;
        t.until_time_us = until_time_us;
        t.has_until_event = has_until_event;
        t.until_event_is_until_form = until_event_is_until_form;
        t.until_event_desc_addr = until_event_desc_addr;
        t.repeat_phase_ref_us = initial_wake_deadline_us;
        t.wake_deadline_us = initial_wake_deadline_us;
        t.state = TASK_STATE_DORMANT;
        let ui = idx as usize;
        self.tasks[ui] = t;
        Self::set_active_flag(cpu, pde_addr, true);
        true
    }

    /// sched_handle_wait_svc()
    pub fn handle_wait_svc(&mut self, cpu: &mut Cpu, delta_seconds: f64) -> bool {
        if self.running_idx < 0 {
            self.engage_primal();
        }
        let ri = self.running_idx as usize;
        Self::save_context(cpu, &mut self.tasks[ri].ctx);
        self.tasks[ri].state = TASK_STATE_WAITING;
        self.tasks[ri].wake_deadline_us = cpu.elapsed_time_us + delta_seconds * 1e6;
        self.dispatch(cpu);
        true
    }

    /// sched_handle_wait_until_svc(): past target = zero-length wait.
    pub fn handle_wait_until_svc(&mut self, cpu: &mut Cpu, absolute_seconds: f64) -> bool {
        let mut delta = absolute_seconds - cpu.elapsed_time_us / 1e6;
        if delta < 0.0 {
            delta = 0.0;
        }
        self.handle_wait_svc(cpu, delta)
    }

    /// sched_handle_task_close()
    pub fn handle_task_close(&mut self, cpu: &mut Cpu) -> bool {
        if self.running_idx < 0 {
            return false; // scheduling never engaged -> caller halts
        }
        {
            let t = &mut self.tasks[self.running_idx as usize];
            if t.is_primal {
                return false; // main program's own CLOSE: real halt
            }
            t.completed_first_cycle = true;
        }
        let ri = self.running_idx as usize;
        let until_time_reached = self.tasks[ri].has_until_time
            && cpu.elapsed_time_us >= self.tasks[ri].until_time_us;
        let until_event_reached = self.tasks[ri].has_until_event
            && {
                let tv = Self::event_expr_true(cpu, self.tasks[ri].until_event_desc_addr);
                if self.tasks[ri].until_event_is_until_form {
                    tv
                } else {
                    !tv
                }
            };
        if self.tasks[ri].has_repeat
            && !self.tasks[ri].cancelled
            && !until_time_reached
            && !until_event_reached
        {
            let mut next;
            if self.tasks[ri].repeat_mode == SCHED_REPEAT_AFTER {
                next = cpu.elapsed_time_us + self.tasks[ri].repeat_interval_us;
            } else if self.tasks[ri].repeat_mode == SCHED_REPEAT_BARE {
                next = cpu.elapsed_time_us;
            } else {
                // EVERY: fixed phase anchor, advance whole intervals into the future
                next = self.tasks[ri].wake_deadline_us;
                while next <= cpu.elapsed_time_us {
                    next += self.tasks[ri].repeat_interval_us;
                }
            }
            self.tasks[ri].wake_deadline_us = next;
            self.tasks[ri].state = TASK_STATE_DORMANT;
            self.tasks[ri].has_run = false; // next firing is a fresh entry dispatch
        } else if self.has_active_dependents(self.running_idx) {
            self.tasks[ri].state = TASK_STATE_WAITING_FOR_DEPENDENTS;
            self.tasks[ri].pending_close_after_dependents = true;
        } else {
            self.tasks[ri].state = TASK_SLOT_FREE;
            let pde = self.tasks[ri].pde_addr;
            Self::set_active_flag(cpu, pde, false);
            let rii = self.running_idx;
            self.notify_dependent_finished(cpu, rii);
        }
        self.running_idx = -1;
        self.dispatch(cpu);
        true
    }

    /// sched_handle_terminate_named_svc()
    pub fn handle_terminate_named_svc(
        &mut self,
        cpu: &mut Cpu,
        pde_addrs: &[u32],
    ) -> bool {
        let mut self_terminated = false;
        for &pde in pde_addrs {
            let idx = self.find_by_pde(pde);
            if idx < 0 {
                continue; // not active: silent no-op
            }
            if idx == self.running_idx {
                self_terminated = true;
            }
            self.terminate_idx_and_dependents(cpu, idx);
        }
        if self_terminated {
            self.running_idx = -1;
            self.dispatch(cpu);
        }
        true
    }

    /// sched_handle_terminate_self_svc()
    pub fn handle_terminate_self_svc(&mut self, cpu: &mut Cpu) -> bool {
        if self.running_idx < 0 || self.tasks[self.running_idx as usize].is_primal {
            return false;
        }
        let own_pde = self.tasks[self.running_idx as usize].pde_addr;
        self.handle_terminate_named_svc(cpu, &[own_pde])
    }

    /// sched_handle_update_priority_svc()
    pub fn handle_update_priority_svc(
        &mut self,
        _cpu: &mut Cpu,
        new_priority: i32,
        pde_addr: u32,
    ) -> bool {
        let idx = self.find_by_pde(pde_addr);
        if idx >= 0 {
            self.tasks[idx as usize].priority = new_priority;
        }
        true
    }

    /// sched_handle_wait_for_svc()
    pub fn handle_wait_for_svc(&mut self, cpu: &mut Cpu, event_desc_addr: u32) -> bool {
        if Self::event_expr_true(cpu, event_desc_addr) {
            return true; // already TRUE: complete no-op (USA003087 24.6)
        }
        if self.running_idx < 0 {
            self.engage_primal();
        }
        let ri = self.running_idx as usize;
        Self::save_context(cpu, &mut self.tasks[ri].ctx);
        self.tasks[ri].state = TASK_STATE_WAITING;
        self.tasks[ri].event_desc_addr = event_desc_addr;
        self.dispatch(cpu);
        true
    }

    /// sched_handle_schedule_on_svc()
    pub fn handle_schedule_on_svc(
        &mut self,
        cpu: &mut Cpu,
        priority: i32,
        pde_addr: u32,
        event_desc_addr: u32,
    ) -> bool {
        let mut idx = self.find_by_pde(pde_addr);
        if idx < 0 {
            idx = self.alloc_slot();
        }
        if idx < 0 {
            return true;
        }
        let mut t = ScheduledTask::default();
        t.pde_addr = pde_addr;
        let raw = cpu.storage.get16(pde_addr + 2);
        t.entry_point = Self::decode_pde_far_pointer(cpu, raw);
        t.priority = priority;
        t.parent_idx = -1; // DEPENDENT+ON unconfirmed -> never set here
        t.event_desc_addr = event_desc_addr;
        t.state = TASK_STATE_DORMANT;
        let ui = idx as usize;
        self.tasks[ui] = t;
        Self::set_active_flag(cpu, pde_addr, true);
        true
    }

    /// sched_handle_wait_for_dependent_svc()
    pub fn handle_wait_for_dependent_svc(&mut self, cpu: &mut Cpu) -> bool {
        if self.running_idx < 0 || !self.has_active_dependents(self.running_idx) {
            return true; // no dependents: true no-op
        }
        let ri = self.running_idx as usize;
        Self::save_context(cpu, &mut self.tasks[ri].ctx);
        self.tasks[ri].state = TASK_STATE_WAITING_FOR_DEPENDENTS;
        self.tasks[ri].pending_close_after_dependents = false; // resume, don't free
        self.running_idx = -1;
        self.dispatch(cpu);
        true
    }

    /// sched_handle_cancel_named_svc()
    pub fn handle_cancel_named_svc(&mut self, cpu: &mut Cpu, pde_addrs: &[u32]) -> bool {
        for &pde in pde_addrs {
            let idx = self.find_by_pde(pde);
            if idx < 0 {
                continue;
            }
            self.cancel_idx_and_dependents(cpu, idx);
        }
        true
    }

    /// sched_handle_cancel_self_svc()
    pub fn handle_cancel_self_svc(&mut self, cpu: &mut Cpu) -> bool {
        if self.running_idx < 0 || self.tasks[self.running_idx as usize].is_primal {
            return false;
        }
        let own_pde = self.tasks[self.running_idx as usize].pde_addr;
        self.handle_cancel_named_svc(cpu, &[own_pde])
    }

    /// sched_handle_reserve_code_svc()
    pub fn handle_reserve_code_svc(&mut self, cpu: &mut Cpu, lock_id: u32) -> bool {
        let lock_idx = self.find_code_lock(lock_id);
        if lock_idx < 0 || self.code_locks[lock_idx as usize].holder_idx == self.running_idx {
            if lock_idx < 0 {
                self.grant_code_lock(lock_id, self.running_idx);
            }
            return true; // granted immediately, no blocking
        }
        if self.running_idx < 0 {
            self.engage_primal();
        }
        let ri = self.running_idx as usize;
        Self::save_context(cpu, &mut self.tasks[ri].ctx);
        self.tasks[ri].state = TASK_STATE_WAITING;
        self.tasks[ri].waiting_on_code_lock_id = lock_id;
        self.running_idx = -1;
        self.dispatch(cpu);
        true
    }

    /// sched_handle_release_code_svc()
    pub fn handle_release_code_svc(&mut self, _cpu: &mut Cpu, lock_id: u32) -> bool {
        let lock_idx = self.find_code_lock(lock_id);
        if lock_idx >= 0 {
            self.code_locks[lock_idx as usize].lock_id = 0;
        }
        true
    }

    /// sched_handle_reserve_data_svc(): always engages the primal, even on
    /// the immediately-granted path (stock comment: per-task mask storage).
    pub fn handle_reserve_data_svc(&mut self, cpu: &mut Cpu, lock_group_mask: u32) -> bool {
        if self.running_idx < 0 {
            self.engage_primal();
        }
        let ri = self.running_idx as usize;
        if (self.held_data_lock_mask(self.running_idx) & lock_group_mask) == 0 {
            self.tasks[ri].held_data_lock_mask |= lock_group_mask;
            return true;
        }
        Self::save_context(cpu, &mut self.tasks[ri].ctx);
        self.tasks[ri].state = TASK_STATE_WAITING;
        self.tasks[ri].waiting_on_data_lock_mask = lock_group_mask;
        self.running_idx = -1;
        self.dispatch(cpu);
        true
    }

    /// sched_handle_release_data_svc()
    pub fn handle_release_data_svc(&mut self, _cpu: &mut Cpu, lock_group_mask: u32) -> bool {
        if self.running_idx >= 0 {
            let ri = self.running_idx as usize;
            self.tasks[ri].held_data_lock_mask &= !lock_group_mask;
        }
        true
    }
}

impl Default for Scheduler {
    fn default() -> Self {
        Self::new()
    }
}
