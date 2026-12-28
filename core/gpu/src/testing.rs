// SPDX-License-Identifier: MIT
//! Faults a test plans (mitcad#7295): a GPU that runs out of memory at a
//! named buffer, whatever memory the machine has free. A planned fault
//! makes the device refuse that buffer (it is asked for with usages no
//! device gives), so what follows runs on wgpu's own rejected buffer.
//!
//! A plan is a list of `<kind>:<buffer>[:<skipped>]`, separated by commas,
//! each met once: the first such buffer made, or the one after `skipped` of
//! them. The kinds:
//!
//! - `memory`: the device answers that its memory is full;
//! - `lost`: the same, and the device is lost with it, as it is when the
//!   memory runs out under wgpu's own copies;
//! - `validation`: the device refuses the buffer for another reason.
//!
//! The buffer `cpu` ([`CPU`]) is no buffer: it is the memory the solve on
//! the CPU asks for after the GPU's was full.
//!
//! A test in this process plans for its own thread ([`plan`]); one that
//! starts a program sets [`FAULT_VARIABLE`], and [`ANY_VARIABLE`] so that
//! the automatic choice takes any adapter for a system of any size. No
//! user sets either.

use std::cell::RefCell;
use std::marker::PhantomData;
use std::sync::{Mutex, OnceLock};

/// The variable with a process's planned faults.
pub const FAULT_VARIABLE: &str = "MITCAD_GPU_TEST_FAULT";

/// The variable that lets the automatic choice take any adapter, an
/// emulated one too, for a system of any size.
pub const ANY_VARIABLE: &str = "MITCAD_GPU_TEST_ANY";

/// The name of the memory the CPU asks for after the GPU's was full.
pub const CPU: &str = "cpu";

/// What a planned fault does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaultKind {
    /// The device's memory is full.
    Memory,
    /// The device's memory is full and the device is lost with it.
    Lost,
    /// The device refuses the buffer for another reason.
    Validation,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Fault {
    kind: FaultKind,
    label: String,
    skipped: usize,
}

#[derive(Debug, Default)]
struct Plan {
    any: bool,
    faults: Vec<Fault>,
}

impl Plan {
    /// The plan of a text; what is not a fault is passed over.
    fn of(any: bool, faults: &str) -> Self {
        let faults = faults
            .split(',')
            .filter_map(|text| {
                let mut parts = text.trim().split(':');
                let kind = match parts.next()? {
                    "memory" => FaultKind::Memory,
                    "lost" => FaultKind::Lost,
                    "validation" => FaultKind::Validation,
                    _ => return None,
                };
                Some(Fault {
                    kind,
                    label: parts.next()?.to_owned(),
                    skipped: parts.next().and_then(|n| n.parse().ok()).unwrap_or(0),
                })
            })
            .collect();
        Self { any, faults }
    }

    /// The fault met by making `label`, which is then done with.
    fn meet(&mut self, label: &str) -> Option<FaultKind> {
        let at = self.faults.iter().position(|fault| fault.label == label)?;
        if self.faults[at].skipped > 0 {
            self.faults[at].skipped -= 1;
            return None;
        }
        Some(self.faults.remove(at).kind)
    }
}

thread_local! {
    static HERE: RefCell<Option<Plan>> = const { RefCell::new(None) };
}

/// The process's plan, from its variables.
fn process() -> &'static Mutex<Plan> {
    static PROCESS: OnceLock<Mutex<Plan>> = OnceLock::new();
    PROCESS.get_or_init(|| {
        let value = |name| std::env::var(name).unwrap_or_default();
        Mutex::new(Plan::of(value(ANY_VARIABLE) == "1", &value(FAULT_VARIABLE)))
    })
}

/// A plan of this thread, which ends when it is dropped.
#[must_use = "the plan ends when it is dropped"]
pub struct Planned {
    // It is the thread's own.
    _thread: PhantomData<*mut ()>,
}

impl Planned {
    /// The faults not met yet.
    pub fn left(&self) -> usize {
        HERE.with_borrow(|plan| plan.as_ref().map_or(0, |plan| plan.faults.len()))
    }
}

impl Drop for Planned {
    fn drop(&mut self) {
        HERE.with_borrow_mut(|plan| *plan = None);
    }
}

/// Plans `faults` (the module's note) for what this thread solves, in place
/// of the process's plan. `any`: the automatic choice takes any adapter for
/// a system of any size.
pub fn plan(any: bool, faults: &str) -> Planned {
    HERE.with_borrow_mut(|plan| *plan = Some(Plan::of(any, faults)));
    Planned {
        _thread: PhantomData,
    }
}

/// Whether the automatic choice takes any adapter for a system of any size.
pub fn any_adapter() -> bool {
    HERE.with_borrow(|plan| plan.as_ref().map(|plan| plan.any))
        .unwrap_or_else(|| process().lock().is_ok_and(|plan| plan.any))
}

/// The fault planned for making `label` now, which is then done with.
pub fn fault_at(label: &str) -> Option<FaultKind> {
    HERE.with_borrow_mut(|plan| plan.as_mut().map(|plan| plan.meet(label)))
        .unwrap_or_else(|| process().lock().ok().and_then(|mut plan| plan.meet(label)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_planned_fault_is_met_once() {
        let planned = plan(true, "memory:values, lost:rows:1,nonsense,validation:cpu");
        assert!(any_adapter());
        assert_eq!(planned.left(), 3);
        assert_eq!(fault_at("columns"), None);
        assert_eq!(fault_at("values"), Some(FaultKind::Memory));
        assert_eq!(fault_at("values"), None);
        assert_eq!(fault_at("rows"), None);
        assert_eq!(fault_at("rows"), Some(FaultKind::Lost));
        assert_eq!(fault_at(CPU), Some(FaultKind::Validation));
        assert_eq!(planned.left(), 0);
        // Another thread has its own plan: none here.
        std::thread::spawn(|| assert_eq!(fault_at("values"), None))
            .join()
            .expect("the other thread ends");
        drop(planned);
        assert!(!any_adapter());
    }
}
