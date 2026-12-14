//! Android 2.26.43.72 StatusEmptyAudienceGuard.A03 and LX/8bR.run.
//! Job numbers are local launch ordinals. No tasks or callbacks are executed.

use super::super::{
    Flag,
    coordinator::{Event, State, Step},
};
use super::{Callback, Guard, Lifecycle, Model};
use std::collections::{BTreeMap, BTreeSet};

/// A posting entry, early worker step, or asynchronous completion observation.
#[derive(Debug, serde::Deserialize)]
#[serde(tag = "event", rename_all = "snake_case", deny_unknown_fields)]
pub enum Entry {
    /// Reuse the coordinator's selection and worker observations.
    Worker {
        /// The posting path owns Take.
        step: Event,
    },
    /// Guard.A03 for a non-placeholder model.
    Post {
        /// A07 in iteration order.
        modes: Vec<i32>,
        /// Equality class for all other LX/8DO.equals inputs.
        other: u32,
    },
    /// Guard.A03 with no model.
    Missing,
    /// Guard.A03 with the fail-closed placeholder.
    Placeholder,
    /// LX/8di.invoke schedules the completion runnable.
    Complete {
        /// One-based launch ordinal.
        job: usize,
        /// Non-null completion cause.
        failed: bool,
    },
    /// LX/8bR.run on the UI queue.
    Cleanup {
        /// One-based launch ordinal.
        job: usize,
    },
}

/// Effects of one supplied event.
#[derive(Debug, Default, serde::Serialize)]
pub struct Effect {
    /// Guard's current job reference, even if awaiting cleanup.
    pub current: Option<usize>,
    /// New launch ordinal, when a job was started.
    pub launched: Option<usize>,
    /// Job displaced by A01.
    pub cancelled: Option<usize>,
    /// A03 returned without starting another job.
    pub duplicate: bool,
    /// Completion did not own the current slot.
    pub stale_cleanup: bool,
    /// Guard requested cancellation of the stored validation deferred.
    pub cancel_validation: bool,
    /// Direct callback before starting a job.
    pub decision: Option<Callback>,
    /// Early coordinator effect, including any consumed cached result.
    pub coordinator: Option<Step>,
}

#[derive(PartialEq)]
struct Identity {
    other: u32,
    modes: BTreeSet<i32>,
    first: i32,
}

/// Evaluate an ordered trace from an empty guard and coordinator.
pub fn project(entries: Vec<Entry>, flags: &[Flag]) -> Result<Vec<Effect>, &'static str> {
    let mut coordinator = State::default();
    let mut current: Option<(usize, Identity)> = None;
    let mut count = 0;
    let mut jobs = BTreeMap::<usize, Option<bool>>::new();
    let mut effects = Vec::with_capacity(entries.len());
    for entry in entries {
        let mut effect = Effect::default();
        match entry {
            Entry::Worker { step: Event::Take } => {
                return Err("posting history takes the slot at post");
            }
            Entry::Worker { step } => effect.coordinator = Some(coordinator.apply(step, flags)?),
            Entry::Complete { job, failed } => {
                let cause = jobs.get_mut(&job).ok_or("unknown posting job")?;
                if cause.replace(failed).is_some() {
                    return Err("duplicate posting completion");
                }
            }
            Entry::Cleanup { job } => {
                let failed = jobs
                    .remove(&job)
                    .flatten()
                    .ok_or("cleanup requires queued completion")?;
                // LX/8bR 05da compares references before A1N or any field clear.
                if current.as_ref().is_some_and(|(id, _)| *id == job) {
                    current = None;
                    effect.cancel_validation = failed;
                } else {
                    effect.stale_cleanup = true;
                }
            }
            post => {
                let model = match post {
                    Entry::Missing => Model::Missing,
                    Entry::Placeholder => Model::Placeholder,
                    _ => Model::Present,
                };
                let guard = Guard {
                    model,
                    requested: false,
                    lifecycle: Lifecycle::Created,
                    results: None,
                }
                .preview(flags, None)?;
                effect.decision = guard.decision;
                // A03 0072..009c invalidates the early job before testing duplication.
                effect.coordinator = Some(coordinator.apply(
                    if guard.validation_enabled {
                        Event::Take
                    } else {
                        Event::Reset
                    },
                    flags,
                )?);
                let candidate = match post {
                    Entry::Post { modes, other } if guard.validation_enabled => Some(Identity {
                        // LX/8DO.A01 uses LX/07Z.A0n and defaults to 3.
                        first: modes.first().copied().unwrap_or(3),
                        modes: modes.into_iter().collect(),
                        other,
                    }),
                    _ => None,
                };
                // A03 009c..00d8 requires activity, structural equality and first mode.
                effect.duplicate = current.as_ref().is_some_and(|(id, identity)| {
                    matches!(jobs.get(id), Some(None)) && candidate.as_ref() == Some(identity)
                });
                if !effect.duplicate {
                    // A01 cancels both references, then clears the model.
                    effect.cancelled = current.take().map(|(id, _)| id);
                    effect.cancel_validation = effect.cancelled.is_some();
                    if let Some(identity) = candidate {
                        count += 1;
                        jobs.insert(count, None);
                        current = Some((count, identity));
                        effect.launched = Some(count);
                    }
                }
            }
        }
        effect.current = current.as_ref().map(|(id, _)| *id);
        effects.push(effect);
    }
    Ok(effects)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn post(modes: &[i32]) -> Entry {
        Entry::Post {
            modes: modes.to_vec(),
            other: 7,
        }
    }
    #[test]
    fn ordered_first_mode_and_stale_cleanup() -> Result<(), &'static str> {
        let steps = project(
            vec![
                post(&[1, 2, 4]),
                post(&[1, 4, 2]),
                post(&[2, 1, 4]),
                Entry::Complete {
                    job: 1,
                    failed: true,
                },
                Entry::Cleanup { job: 1 },
                Entry::Complete {
                    job: 2,
                    failed: false,
                },
                post(&[2, 1, 4]),
                Entry::Cleanup { job: 2 },
                Entry::Complete {
                    job: 3,
                    failed: true,
                },
                Entry::Cleanup { job: 3 },
            ],
            &[Flag::AudienceValidation],
        )?;
        assert!(steps[1].duplicate);
        assert_eq!(steps[2].cancelled, Some(1));
        assert!(steps[4].stale_cleanup && !steps[4].cancel_validation);
        assert_eq!(steps[4].current, Some(2));
        assert_eq!(steps[7].current, Some(3));
        assert!(steps[9].cancel_validation && steps[9].current.is_none());
        Ok(())
    }
    #[test]
    fn cleanup_needs_completion() {
        assert!(
            project(
                vec![post(&[]), Entry::Cleanup { job: 1 }],
                &[Flag::AudienceValidation]
            )
            .is_err()
        );
    }
}
