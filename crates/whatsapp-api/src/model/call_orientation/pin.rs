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
    /// Optional A08 snapshot on refresh steps.
    pub grid: Option<GridUpdate>,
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
    /// A08 effects when supplied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reconciliation: Option<Reconciliation>,
}

/// A08 input at 05d0, after frame scheduling. Participant ordinals must be stable.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct GridUpdate {
    /// Filtered map size at 05d0 before any local or floating tile removal.
    pub candidates: usize,
    /// Configuration 0x4a62 for F0D.A0a.
    pub auto_mode: i32,
    /// F0D.A0d.
    pub check_pin: bool,
    /// A1d keys before reconciliation.
    pub previous: std::collections::BTreeSet<u32>,
    /// Final map keys at 154a.
    pub current: std::collections::BTreeSet<u32>,
    /// El0.A01 and A02 exclusions for FDM.A0A.
    pub exempt: std::collections::BTreeSet<u32>,
    /// Port ownership immediately before the first cleanup pass.
    pub ports: Option<super::ports::Snapshot>,
}

/// A08 result. Early returns skip the later map comparison.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Reconciliation {
    /// Fem selector 39 scheduled at 0628.
    AutoReset,
    /// A12(null) and Fc0 selector 3 at 0664.
    Ineligible,
    /// A1d minus the final candidate keys at 1552.
    Compared {
        /// Removed tile keys in ascending ordinal order.
        removed: Vec<u32>,
        /// First-loop FDM.A0A calls, excluding the floating keys.
        release: Vec<u32>,
        /// Both passes when ownership was supplied.
        #[serde(skip_serializing_if = "Option::is_none")]
        ports: Option<super::ports::Cleanup>,
        /// A12(null) at 1614.
        cleared: bool,
    },
}

impl GridUpdate {
    fn reconcile(&self, step: &Step, pinned: Option<u32>) -> Reconciliation {
        // DmR.A08 05d8..063e: mode one restricts automatic layout to 3..=8.
        if step.auto
            && (self.auto_mode <= 0
                || self.candidates < 3
                || (self.auto_mode == 1 && self.candidates > 8))
        {
            return Reconciliation::AutoReset;
        }
        // EpD.A01 here receives map size, unlike DmR.A0J's connected count.
        if self.check_pin && pinned.is_some() && !step.enabled(self.candidates) {
            return Reconciliation::Ineligible;
        }
        let removed: Vec<_> = self.previous.difference(&self.current).copied().collect();
        // El0 suppresses release in the first loop only. The pin check uses the full difference.
        let release: Vec<_> = removed
            .iter()
            .copied()
            .filter(|key| !self.exempt.contains(key))
            .collect();
        let cleared = pinned.is_some_and(|key| removed.contains(&key));
        Reconciliation::Compared {
            removed,
            ports: self.ports.as_ref().map(|ports| ports.cleanup(&release)),
            release,
            cleared,
        }
    }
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
                if step.grid.is_some()
                    && (!matches!(step.action, Action::Refresh) || step.states.is_none())
                {
                    return Err("grid update requires refresh with states");
                }
                let reconciliation = step.grid.as_ref().map(|g| g.reconcile(&step, pinned));
                let clear = matches!(
                    reconciliation,
                    Some(
                        Reconciliation::Ineligible | Reconciliation::Compared { cleared: true, .. }
                    )
                );
                if clear {
                    pinned = None;
                }
                let mutation = clear || !matches!(step.action, Action::Refresh);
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
                let mut order = if matches!(
                    reconciliation,
                    Some(Reconciliation::AutoReset | Reconciliation::Ineligible)
                ) {
                    None
                } else {
                    step.order
                };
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
                    reconciliation,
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
    #[test]
    fn floating_departure_still_clears_pin() {
        let grid = GridUpdate {
            previous: [1, 2, 3].into(),
            current: [1].into(),
            exempt: [2].into(),
            ..GridUpdate::default()
        };
        let rows = History {
            pinned: Some(2),
            steps: vec![Step {
                states: Some(vec![1; 3]),
                grid: Some(grid),
                ..Step::default()
            }],
            ..History::default()
        }
        .project()
        .unwrap();
        assert_eq!(
            rows[0].reconciliation,
            Some(Reconciliation::Compared {
                removed: vec![2, 3],
                release: vec![3],
                ports: None,
                cleared: true
            })
        );
        assert_eq!(rows[0].notification, Some((0, None)));
        assert_eq!(rows[0].pinned, None);
    }
    #[test]
    fn automatic_layout_returns_before_pin_check() {
        let mut grid = GridUpdate {
            candidates: 9,
            auto_mode: 1,
            check_pin: true,
            ..GridUpdate::default()
        };
        let step = Step {
            auto: true,
            legacy: true,
            ..Step::default()
        };
        assert_eq!(grid.reconcile(&step, Some(2)), Reconciliation::AutoReset);
        grid.auto_mode = 2;
        assert_eq!(grid.reconcile(&step, Some(2)), Reconciliation::Ineligible);
    }
}
