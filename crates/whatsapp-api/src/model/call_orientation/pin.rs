//! Android 2.26.43.72 DmR.A12, A0J, A0w and ordinary A0D focus routing.
use super::order::{Input, Lists};
use serde::{Deserialize, Serialize};

/// A single grid model. Keys are stable anonymous participant ordinals.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct History {
    /// Initial A0J.
    pub pinned: Option<u32>,
    /// Initial A0G.
    pub remembered: Option<u32>,
    /// Calls in observation order.
    pub steps: Vec<Step>,
}

/// A pin operation or ordinary grid refresh.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Step {
    /// A12 argument or refresh without an A12 call.
    pub action: Action,
    /// ParticipantInfo.state values from A09.A0C, absent if no A09.
    pub states: Option<Vec<i32>>,
    /// Configuration integer 0x52cb.
    pub threshold: i32,
    /// Configuration predicate 0x4aec.
    pub legacy: bool,
    /// A09.A0a, ignored without A09.
    pub auto: bool,
    /// Optional A0D input at 0114. The model resolves focus.
    pub order: Option<Input>,
}

/// Pin state mutation.
#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// No user mutation.
    #[default]
    Refresh,
    /// A12 with a participant key.
    Set(u32),
    /// A12 with null.
    Clear,
}

/// State after the operation and any supplied ordinary publication.
#[derive(Debug, Serialize)]
pub struct Observation {
    /// State-1 participant count.
    pub connected: usize,
    /// A0J predicate.
    pub enabled: bool,
    /// Stored A0J key.
    pub pinned: Option<u32>,
    /// Stored A0G key.
    pub remembered: Option<u32>,
    /// A0w result, even if absent from the current tile list.
    pub focus: Option<u32>,
    /// A12 requests A08 when A09 exists.
    pub rebuild: bool,
    /// Projected handleUIViewChange operation and optional participant.
    pub notification: Option<(u8, Option<u32>)>,
    /// A0D ordering and publication when supplied.
    pub lists: Option<Lists>,
}

impl Step {
    fn enabled(&self, count: usize) -> bool {
        // EpD.A01 0016..0092. Positive thresholds replace the legacy lower
        // bound, but value one still takes the upper-bound branch at 008c.
        match self.threshold {
            0 => self.legacy && (3..=8).contains(&count),
            1 => (1..=8).contains(&count),
            n if n > 1 => count >= n as usize,
            _ => false,
        }
    }
}

impl History {
    /// Apply pin requests and re-evaluate eligibility against every snapshot.
    pub fn project(self) -> Result<Vec<Observation>, &'static str> {
        let Self {
            mut pinned,
            mut remembered,
            steps,
        } = self;
        steps
            .into_iter()
            .map(|step| {
                // DmR.A0J calls ExU.A00, or supplies zero without A09.
                let connected = step
                    .states
                    .as_deref()
                    .unwrap_or_default()
                    .iter()
                    .filter(|&&s| s == 1)
                    .count();
                let enabled = step.enabled(connected);
                let auto = step.states.is_some() && step.auto;
                let old = pinned;
                let mutation = !matches!(step.action, Action::Refresh);
                match step.action {
                    Action::Set(key) => pinned = Some(key),
                    Action::Clear => pinned = None,
                    Action::Refresh => {}
                }
                // A12 0058..00e0 skips only the null-to-null notification.
                let notification = if !mutation || (old.is_none() && pinned.is_none()) {
                    None
                } else if enabled && pinned.is_some() {
                    Some((2, pinned))
                } else {
                    Some((0, None))
                };
                let manual = pinned.filter(|_| enabled);
                let mut order = step.order;
                if let Some(input) = order.as_mut() {
                    // A0D 0114..017c bypasses ranking outside the focus branch.
                    if auto || manual.is_some() {
                        input.rank(true)?;
                        if remembered.is_none() && pinned.is_none() {
                            remembered = input.tiles.first().map(|t| t.key);
                        }
                    }
                }
                let focus = manual.or(remembered.filter(|_| auto));
                let lists = order
                    .map(|mut input| {
                        input.focus = focus;
                        input.partition()
                    })
                    .transpose()?;
                Ok(Observation {
                    connected,
                    enabled,
                    pinned,
                    remembered,
                    focus,
                    rebuild: mutation && step.states.is_some(),
                    notification,
                    lists,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pin_survives_ineligible_snapshot() {
        let step = |n| Step {
            states: Some(vec![1; n]),
            legacy: true,
            ..Step::default()
        };
        let rows = History {
            steps: vec![
                Step {
                    action: Action::Set(7),
                    ..step(2)
                },
                step(3),
                step(9),
                Step {
                    action: Action::Clear,
                    ..step(3)
                },
                Step {
                    action: Action::Clear,
                    ..step(3)
                },
            ],
            ..History::default()
        }
        .project()
        .unwrap();
        assert_eq!(rows[0].notification, Some((0, None)));
        assert_eq!(rows[1].focus, Some(7));
        assert_eq!(rows[2].focus, None);
        assert_eq!(rows[2].pinned, Some(7));
        assert_eq!(rows[3].notification, Some((0, None)));
        assert!(rows[4].rebuild && rows[4].notification.is_none());
    }
    #[test]
    fn explicit_thresholds() {
        for (threshold, count, expected) in [
            (0, 3, false),
            (1, 8, true),
            (1, 9, false),
            (2, 9, true),
            (-1, 8, false),
        ] {
            assert_eq!(
                Step {
                    threshold,
                    ..Step::default()
                }
                .enabled(count),
                expected
            );
        }
    }
}
