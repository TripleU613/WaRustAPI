//! Android 2.26.43.72 StatusAudienceValidationCoordinator and LX/8iE case 5.
//! Events represent supplied observations, without spawning tasks or reading a clock.

use super::{
    Flag,
    composer::{Guard, Lifecycle, Model},
};

/// One caller or worker observation in chronological order.
#[derive(Debug, serde::Deserialize)]
#[serde(tag = "event", rename_all = "snake_case", deny_unknown_fields)]
pub enum Event {
    /// StatusEmptyAudienceGuard.A02 resets before checking eligibility.
    Select {
        /// Caller requests early validation.
        requested: bool,
        /// State at selection.
        lifecycle: Lifecycle,
        /// Model at selection.
        model: Model,
    },
    /// Worker resumes after the delay in LX/8iE.invokeSuspend.
    Begin {
        /// Generation captured by the worker.
        generation: i64,
        /// Effective LX/7mX.A03 (0x8e64) value.
        timeout_ms: i32,
        /// Elapsed realtime at coordinator A00.
        now_ms: i64,
        /// Elapsed realtime at coordinator A01.
        check_ms: i64,
    },
    /// Worker returns a nullable result.
    Finish {
        /// Generation captured by the worker.
        generation: i64,
        /// State when the worker returns.
        lifecycle: Lifecycle,
        /// Whether LX/7y0 is non-null.
        has_result: bool,
    },
    /// Coordinator A02.
    Reset,
    /// Guard A03 enabled posting branch takes and clears the cached slot.
    Take,
}

/// Observable coordinator state after a step.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct State {
    /// Coordinator A00 long.
    pub generation: i64,
    /// Outstanding worker delay, cleared on Begin.
    pub delay_ms: Option<u32>,
    /// Current worker exists.
    pub pending: bool,
    /// A01 slot is populated.
    pub cached: bool,
    /// Monotonic deadline for the active job, if bounded.
    pub deadline_ms: Option<i64>,
    /// Remaining budget sampled at Begin.
    pub remaining_ms: Option<i64>,
}

/// One step including transient effects.
#[derive(Debug, serde::Serialize)]
pub struct Step {
    /// Coordinator after applying the event.
    pub state: State,
    /// Reset displaced a pending job.
    pub cancelled: bool,
    /// Enabled posting took a populated slot.
    pub took_result: bool,
    /// Worker no longer owns the active generation.
    pub ignored: bool,
}

impl State {
    /// Project a single event. Invalid clock samples and out-of-order current
    /// worker observations leave the state unchanged.
    pub fn apply(&mut self, event: Event, flags: &[Flag]) -> Result<Step, &'static str> {
        let mut cancelled = false;
        let mut took_result = false;
        let mut ignored = false;
        match event {
            Event::Reset | Event::Take | Event::Select { .. } => {
                cancelled = self.pending;
                took_result = matches!(event, Event::Take) && self.cached;
                // Coordinator.A02 and guard.A03 both invalidate the generation.
                *self = Self {
                    generation: self.generation.wrapping_add(1),
                    ..Self::default()
                };
                if let Event::Select {
                    requested,
                    lifecycle,
                    model,
                } = event
                {
                    let guard = Guard {
                        requested,
                        lifecycle,
                        model,
                        results: None,
                    };
                    if guard.preview(flags, None)?.early_check {
                        // Guard.A02 006e increments again. LX/8iE 0038 delays 0x1f4.
                        self.generation = self.generation.wrapping_add(1);
                        self.pending = true;
                        self.delay_ms = Some(500);
                    }
                }
            }
            Event::Begin { generation, .. } | Event::Finish { generation, .. }
                if generation != self.generation || !self.pending =>
            {
                ignored = true
            }
            Event::Begin {
                timeout_ms,
                now_ms,
                check_ms,
                ..
            } => {
                if self.delay_ms.is_none() || now_ms < 0 || check_ms < now_ms {
                    return Err("invalid validation start or elapsed realtime samples");
                }
                self.delay_ms = None;
                self.deadline_ms = deadline(timeout_ms, now_ms);
                self.remaining_ms = remaining(self.deadline_ms, check_ms);
            }
            Event::Finish {
                lifecycle,
                has_result,
                ..
            } => {
                if self.delay_ms.is_some() {
                    return Err("validation finish requires begin");
                }
                // LX/8iE 009e..00c6 checks generation, lifecycle and result.
                *self = Self {
                    generation: self.generation,
                    cached: has_result && lifecycle >= Lifecycle::Started,
                    ..Self::default()
                };
            }
        }
        Ok(Step {
            state: *self,
            cancelled,
            took_result,
            ignored,
        })
    }
}

// A00 skips zero and clamps nonzero to 0x3e8..0xbb8. A01 floors at zero.
fn deadline(timeout_ms: i32, now_ms: i64) -> Option<i64> {
    (timeout_ms != 0).then(|| now_ms.wrapping_add(i64::from(timeout_ms.clamp(1000, 3000))))
}

fn remaining(end: Option<i64>, at: i64) -> Option<i64> {
    end.map(|t| t.wrapping_sub(at).max(0))
}

/// Observed termination inside Coordinator.A01, after entering a wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WaitExit {
    /// LX/0nA.A01 caught its own LX/1hj.
    Timeout,
    /// LX/0dw.A06 returned true after cancellation.
    CancelledActive,
    /// LX/0dw.A06 returned false and the cancellation escaped.
    CancelledInactive,
}

fn check_exit(exit: Option<WaitExit>, budget: Option<i64>) -> Result<(), &'static str> {
    if exit.is_some() && budget == Some(0) {
        return Err("an expired budget never enters the wait");
    }
    if exit == Some(WaitExit::Timeout) && budget.is_none() {
        return Err("a local timeout requires a bounded wait");
    }
    Ok(())
}

/// Elapsed realtime observations at the two Guard.A00 await points.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PostingTime {
    /// Effective 8e64 value.
    pub timeout_ms: i32,
    /// Time sampled by Coordinator.A00.
    pub now_ms: i64,
    /// Start of validation await.
    pub validation_ms: i64,
    /// Time of second await if legacy was still pending.
    pub legacy_ms: Option<i64>,
    /// Guard.A00 checks the already completed deferred before the second timeout.
    #[serde(default)]
    pub legacy_ready: bool,
    /// Omit for an ordinary validation return.
    pub validation_exit: Option<WaitExit>,
    /// Omit for an ordinary legacy return.
    pub legacy_exit: Option<WaitExit>,
}

/// Remaining milliseconds at each bounded wait. Null denotes no bounded wait.
#[derive(Debug, serde::Serialize)]
pub struct Budgets {
    /// Observed validation interruption.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub validation_exit: Option<WaitExit>,
    /// Observed legacy interruption.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legacy_exit: Option<WaitExit>,
    /// Absolute elapsed realtime deadline.
    pub deadline_ms: Option<i64>,
    /// First wait.
    pub validation_ms: Option<i64>,
    /// Second wait, only when pending and needed.
    pub legacy_ms: Option<i64>,
}

use super::{
    composer::{Composer, GuardPreview},
    reuse::{LegacyAction, LegacyReturn, Posting},
};

impl PostingTime {
    /// Evaluate only reachable waits. Supplied results describe completion within
    /// a positive budget. This does not run tasks or read a clock.
    pub fn project(
        self,
        preview: GuardPreview,
        snapshot: Option<bool>,
        result: Option<LegacyReturn>,
        modes: &[i32],
        included: u32,
        validate: impl FnOnce() -> Result<Posting, &'static str>,
    ) -> Result<(Posting, Budgets), &'static str> {
        if !preview.validation_enabled || preview.decision.is_some() {
            return Err("posting time requires an enabled joined guard");
        }
        if self.now_ms < 0
            || self.validation_ms < self.now_ms
            || self
                .legacy_ms
                .is_some_and(|t| t < self.validation_ms || self.legacy_ready)
        {
            return Err("invalid posting clock or redundant legacy sample");
        }
        let end = deadline(self.timeout_ms, self.now_ms);
        let mut budgets = Budgets {
            validation_exit: self.validation_exit,
            legacy_exit: self.legacy_exit,
            deadline_ms: end,
            validation_ms: remaining(end, self.validation_ms),
            legacy_ms: None,
        };
        check_exit(self.validation_exit, budgets.validation_ms)?;
        // Coordinator.A01 00e0..00f8 rethrows when A06 is false. No
        // fallback or second await is reached on that path.
        let propagated = self.validation_exit == Some(WaitExit::CancelledInactive);
        // LX/0nA.A01 0078 jumps to 00c4 without invoking the block.
        let mut post = if budgets.validation_ms == Some(0) || self.validation_exit.is_some() {
            Posting {
                guard: Some(GuardPreview {
                    decision: if propagated {
                        None
                    } else {
                        Some(Composer::Unavailable.dispatch(snapshot)?)
                    },
                    ..preview
                }),
                legacy_action: (!propagated).then_some(LegacyAction::Await),
                early: None,
                reuse: None,
                fresh: None,
            }
        } else {
            validate()?
        };
        // Guard.A00 014c and 01ee use the direct await for a completed legacy job.
        let waiting = post.legacy_action == Some(LegacyAction::Await);
        if waiting && !self.legacy_ready && end.is_some() {
            budgets.legacy_ms =
                remaining(end, self.legacy_ms.ok_or("missing pending legacy clock")?);
        } else if self.legacy_ms.is_some() || (!waiting && self.legacy_ready) {
            return Err("legacy sample supplied for an unused wait");
        }
        if self.validation_exit == Some(WaitExit::Timeout)
            && budgets.legacy_ms.is_some_and(|n| n > 0)
        {
            return Err("pending legacy check cannot regain time after validation timeout");
        }
        if let Some(exit) = self.legacy_exit {
            if !waiting || self.legacy_ready || result.is_some() {
                return Err("legacy interruption requires a pending wait without a result");
            }
            check_exit(Some(exit), budgets.legacy_ms)?;
            if exit == WaitExit::CancelledInactive {
                post.guard.as_mut().ok_or("missing posting guard")?.decision = None;
                return Ok((post, budgets));
            }
        }
        if budgets.legacy_ms == Some(0) || self.legacy_exit.is_some() {
            if matches!(
                result,
                Some(LegacyReturn::Value { .. } | LegacyReturn::NoResult)
            ) {
                return Err("expired legacy wait cannot supply a result");
            }
            post.finish_legacy(LegacyReturn::Unavailable, modes, included)?;
        } else if let Some(value) = result {
            post.finish_legacy(value, modes, included)?;
        }
        Ok((post, budgets))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const FLAGS: &[Flag] = &[Flag::AudienceValidation, Flag::EarlyValidation];
    fn select() -> Event {
        Event::Select {
            requested: true,
            lifecycle: Lifecycle::Started,
            model: Model::Present,
        }
    }
    fn begin(generation: i64, timeout_ms: i32) -> Event {
        Event::Begin {
            generation,
            timeout_ms,
            now_ms: 500,
            check_ms: 1750,
        }
    }
    fn finish(generation: i64, lifecycle: Lifecycle) -> Event {
        Event::Finish {
            generation,
            lifecycle,
            has_result: true,
        }
    }
    #[test]
    fn stale_completion_does_not_clear_replacement() -> Result<(), &'static str> {
        let mut s = State::default();
        s.apply(select(), FLAGS)?;
        assert_eq!(s.delay_ms, Some(500));
        s.apply(begin(2, 0), FLAGS)?;
        assert_eq!(s.deadline_ms, None);
        assert!(s.apply(select(), FLAGS)?.cancelled);
        let replacement = s;
        assert!(s.apply(finish(2, Lifecycle::Resumed), FLAGS)?.ignored);
        assert_eq!(s, replacement);
        s.apply(begin(4, 4000), FLAGS)?;
        assert_eq!(s.remaining_ms, Some(1750));
        s.apply(finish(4, Lifecycle::Started), FLAGS)?;
        assert!(s.apply(Event::Take, FLAGS)?.took_result);
        assert!(!s.apply(Event::Take, FLAGS)?.took_result);
        Ok(())
    }
    #[test]
    fn stopped_screen_and_expired_budget() -> Result<(), &'static str> {
        let mut s = State::default();
        s.apply(select(), FLAGS)?;
        s.apply(begin(2, -1), FLAGS)?;
        assert_eq!((s.deadline_ms, s.remaining_ms), (Some(1500), Some(0)));
        s.apply(finish(2, Lifecycle::Created), FLAGS)?;
        assert!(!s.cached && !s.pending);
        s.apply(select(), FLAGS)?;
        assert!(s.apply(select(), &[])?.cancelled);
        assert_eq!(s.generation, 5);
        Ok(())
    }
}

#[cfg(test)]
mod budget_tests {
    use super::super::composer::Callback;
    use super::*;
    #[test]
    fn wait_exit_ownership_and_context() -> Result<(), &'static str> {
        use WaitExit::*;
        for exit in [Timeout, CancelledActive, CancelledInactive] {
            assert!(check_exit(Some(exit), Some(0)).is_err());
            assert_eq!(check_exit(Some(exit), None).is_err(), exit == Timeout);
            let clock = PostingTime {
                timeout_ms: 1000,
                now_ms: 0,
                validation_ms: 5,
                validation_exit: Some(exit),
                legacy_ms: None,
                legacy_ready: exit != CancelledInactive,
                legacy_exit: None,
            };
            let guard = GuardPreview {
                early_check: false,
                validation_enabled: true,
                decision: None,
            };
            let (post, b) = clock.project(guard, Some(true), None, &[4], 0, || {
                Err("interrupted result was used")
            })?;
            assert_eq!(b.validation_ms, Some(995));
            assert_eq!(
                post.guard.unwrap().decision,
                (exit != CancelledInactive).then_some(Callback::ShowLegacyConfirmation)
            );
            assert_eq!(
                post.legacy_action,
                (exit != CancelledInactive).then_some(LegacyAction::Await)
            );
        }
        Ok(())
    }
    #[test]
    fn ready_legacy_bypasses_expired_budget() -> Result<(), &'static str> {
        for ready in [true, false] {
            let clock = PostingTime {
                validation_exit: None,
                legacy_exit: None,
                timeout_ms: 1,
                now_ms: 50,
                validation_ms: 1050,
                legacy_ms: (!ready).then_some(1050),
                legacy_ready: ready,
            };
            let guard = GuardPreview {
                early_check: false,
                validation_enabled: true,
                decision: None,
            };
            let (post, b) = clock.project(guard, Some(false), None, &[1], 0, || {
                Err("expired validation must be skipped")
            })?;
            assert_eq!(b.validation_ms, Some(0));
            assert_eq!(b.legacy_ms, (!ready).then_some(0));
            assert_eq!(
                post.guard.unwrap().decision,
                Some(if ready {
                    Callback::OnAllowed
                } else {
                    Callback::ShowLegacyConfirmation
                })
            );
        }
        Ok(())
    }
}
