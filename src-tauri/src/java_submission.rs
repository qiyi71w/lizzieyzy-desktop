//! Arbitration between the Java import worker and the window's save/exit barrier.
//! When both locks are needed, take the workbench first. Neither waiting for the
//! exit decision nor signalling a blocked credential write needs the workbench.
use std::sync::{
    Arc, Condvar, Mutex,
    atomic::{AtomicBool, Ordering},
};

#[derive(Default)]
pub(super) struct Imports {
    state: Mutex<State>,
    decision: Condvar,
}

#[derive(Default)]
struct State {
    active: Option<Submission>,
    exit: Exit,
}

#[derive(Default)]
struct Submission {
    selected: Option<(u64, Arc<AtomicBool>)>,
    publishing: bool,
}

#[derive(Default, PartialEq)]
enum Exit {
    #[default]
    Open,
    Checking,
    Draining,
}

pub(super) enum ExitStep {
    WaitForImport,
    ImportDrained,
    Close,
}

impl Imports {
    pub fn begin(&self) -> bool {
        let mut state = self.state.lock().unwrap();
        if state.active.is_some() || state.exit != Exit::Open {
            return false;
        }
        state.active = Some(Submission::default());
        true
    }

    pub fn select(&self, plan: u64, stop: Arc<AtomicBool>) {
        self.state.lock().unwrap().active.as_mut().unwrap().selected = Some((plan, stop));
    }

    pub fn stop(&self, plan: u64) -> bool {
        let state = self.state.lock().unwrap();
        let Some((_, stop)) = state
            .active
            .as_ref()
            .and_then(|s| s.selected.as_ref())
            .filter(|(id, _)| *id == plan)
        else {
            return false;
        };
        stop.store(true, Ordering::Release);
        self.decision.notify_one();
        true
    }

    /// Linearize entry into the locked apply step against `begin_exit`. If the
    /// window got there first it must be able to take the workbench for saving,
    /// for Stay, and for dropping a completed stage on confirmed exit.
    pub fn publish<W, T>(&self, workbench: &Mutex<W>, apply: impl FnOnce(&mut W) -> T) -> Option<T> {
        loop {
            let mut wb = workbench.lock().unwrap();
            let mut state = self.state.lock().unwrap();
            let submission = state.active.as_ref().unwrap();
            if state.exit == Exit::Draining || submission.selected.as_ref().unwrap().1.load(Ordering::Acquire) {
                return None;
            }
            if state.exit == Exit::Checking {
                drop(wb);
                drop(self.decision.wait(state).unwrap());
                continue;
            }
            state.active.as_mut().unwrap().publishing = true;
            drop(state);
            let result = apply(&mut wb);
            self.state.lock().unwrap().active.as_mut().unwrap().publishing = false;
            return Some(result);
        }
    }

    /// Reserve the exit check *before* the window attempts the workbench lock.
    /// Only an apply already holding that lock needs to unwind before the check.
    pub fn begin_exit(&self) -> bool {
        let mut state = self.state.lock().unwrap();
        if let Some(submission) = &state.active {
            if state.exit == Exit::Draining {
                return false;
            }
            if submission.publishing {
                submission.selected.as_ref().unwrap().1.store(true, Ordering::Release);
                state.exit = Exit::Draining;
                return false;
            }
        }
        if state.exit == Exit::Open {
            state.exit = Exit::Checking;
        }
        true
    }

    pub fn stay(&self) {
        self.state.lock().unwrap().exit = Exit::Open;
        self.decision.notify_one();
    }

    /// The window has passed both save barriers and holds the workbench.
    pub fn approved_exit(&self) -> ExitStep {
        let mut state = self.state.lock().unwrap();
        if state.active.is_some() {
            state.exit = Exit::Draining;
            self.decision.notify_one();
            ExitStep::WaitForImport
        } else if state.exit == Exit::Draining {
            ExitStep::ImportDrained
        } else {
            ExitStep::Close
        }
    }

    /// Called after the submission's stage is gone. The new close event must
    /// still check pending saves and the current document, even after rollback.
    pub fn finish(&self) -> bool {
        let mut state = self.state.lock().unwrap();
        state.active = None;
        state.exit == Exit::Draining
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_decision_controls_publication_and_stay_does_not_stop_the_plan() {
        for stay in [true, false] {
            let imports = Imports::default();
            let wb = Mutex::new(false);
            assert!(imports.begin());
            imports.select(12, Arc::new(AtomicBool::new(false)));
            assert!(imports.begin_exit());
            std::thread::scope(|scope| {
                let worker = scope.spawn(|| imports.publish(&wb, |published| *published = true));
                {
                    let guard = wb.lock().unwrap();
                    assert!(!*guard);
                    if stay {
                        imports.stay();
                    } else {
                        assert!(matches!(imports.approved_exit(), ExitStep::WaitForImport));
                    }
                }
                assert_eq!(worker.join().unwrap().is_some(), stay);
            });
            assert_eq!(*wb.lock().unwrap(), stay);
            assert_eq!(imports.finish(), !stay);
        }
    }

    #[test]
    fn exit_interrupts_locked_apply_then_rechecks_saves_before_retry() {
        let imports = Imports::default();
        let stop = Arc::new(AtomicBool::new(false));
        assert!(imports.begin());
        imports.select(12, stop.clone());
        let wb = Mutex::new(());
        let interrupted = imports.publish(&wb, |_| {
            assert!(!imports.begin_exit());
            stop.load(Ordering::Acquire)
        });
        assert_eq!(interrupted, Some(true));
        assert!(imports.finish());
        assert!(imports.begin_exit());
        assert!(!imports.begin());
        imports.stay();
        assert!(imports.begin());
        imports.select(13, Arc::new(AtomicBool::new(false)));
        assert!(!imports.stop(12));
        assert_eq!(imports.publish(&wb, |_| 13), Some(13));
        assert!(!imports.finish());
    }
}
