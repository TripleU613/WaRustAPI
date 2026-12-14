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
    /// Guard.A03 with structural LX/8DO inputs instead of a single equality handle.
    Snapshot {
        /// A07 in iteration order.
        modes: Vec<i32>,
        /// Non-mode model fields.
        fields: Box<Fields>,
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

/// LX/8D1.equals compares A00. A missing target differs from a present one.
#[derive(Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrgTarget {
    /// Synthetic organization ID.
    pub org_id: Option<String>,
}

/// LX/8DN.equals 0014..0098 in Android 2.26.43.72, with synthetic strings.
#[derive(Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomList {
    /// A00.
    pub row_id: i64,
    /// A02.
    pub list_id: Option<String>,
    /// A04.
    pub title: Option<String>,
    /// A01.
    pub emoji: Option<String>,
    /// A08.
    pub selected: bool,
    /// A03 is compared as stored, before member conversion.
    pub member_jids: Option<String>,
    /// A07.
    pub deleted: bool,
    /// A06.
    pub close_friends_renamed: bool,
}

impl CustomList {
    /// LX/8DN.A01 calls LX/2LF.A0T and A0y. Retain order, duplicates and
    /// surrounding spaces on nonblank entries for both display and conversion.
    pub fn member_tokens(&self) -> impl Iterator<Item = &str> {
        self.member_jids
            .iter()
            .flat_map(|s| s.split(','))
            .filter(|token| !token.chars().all(super::super::preferences::space))
    }

    /// Bind an LX/8DN model to the existing list preview and optional
    /// converted count. The synthetic map records LX/0Di.A02 observations.
    pub fn into_saved_list(
        self,
        contacts: Option<&BTreeMap<String, Option<u32>>>,
    ) -> Result<(super::super::SavedList, Option<u32>), &'static str> {
        let mut displayed = 0u32;
        let mut converted = 0;
        for token in self.member_tokens() {
            // LX/82M.A00 reads the size before LX/8cl case 45 converts it.
            if displayed == i32::MAX as u32 {
                return Err("privacy member count exceeds Java integer range");
            }
            displayed += 1;
            if let Some(map) = contacts
                && map
                    .get(token)
                    .ok_or("missing custom member conversion")?
                    .is_some()
            {
                converted += 1;
            }
        }
        let valid = (contacts.is_some() || displayed == 0).then_some(converted);
        Ok((
            super::super::SavedList {
                // LX/6oe.A1Z and LX/88F.A01 check A02 and A06 separately.
                close_friends: self.list_id.as_deref() == Some("close_friends"),
                use_stored_title: self.close_friends_renamed,
                title: self.title.unwrap_or_default(),
                emoji: self.emoji.unwrap_or_default(),
                selected: self.selected,
                members: displayed,
            },
            valid,
        ))
    }
}

/// Non-mode fields of a present LX/8DO. A0D uses the placeholder event.
/// LX/8DO.equals and toString give the field order and names.
#[derive(Debug, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fields {
    /// A0B.
    pub crosspost_fb: bool,
    /// A0C.
    pub crosspost_ig: bool,
    /// A09 in this session.
    pub auto_fb: bool,
    /// A0A in this session.
    pub auto_ig: bool,
    /// A04, ordered synthetic identities.
    pub allow: Vec<u32>,
    /// A06, ordered synthetic identities.
    pub deny: Vec<u32>,
    /// A08.
    pub can_have_mentions: bool,
    /// A01.
    pub mention_count: i32,
    /// A00.
    pub previous_mode: i32,
    /// A05, including unselected rows.
    pub custom_lists: Vec<CustomList>,
    /// A02.
    pub org_target: Option<OrgTarget>,
    /// A0E.
    pub org_default_suppressed: bool,
}

#[derive(PartialEq)]
enum Details {
    Handle(u32),
    Snapshot(Box<Fields>),
}

struct Identity {
    other: Details,
    modes: BTreeSet<i32>,
    first: i32,
}

impl Identity {
    fn new(modes: Vec<i32>, other: Details) -> Self {
        // LX/8DO.A01 uses LX/07Z.A0n and defaults to 3.
        Self {
            first: modes.first().copied().unwrap_or(3),
            modes: modes.into_iter().collect(),
            other,
        }
    }
    fn matches(&self, next: &Self) -> Result<bool, &'static str> {
        if self.first != next.first || self.modes != next.modes {
            return Ok(false);
        }
        if std::mem::discriminant(&self.other) != std::mem::discriminant(&next.other) {
            return Err("cannot compare an active post handle to a structural snapshot");
        }
        Ok(self.other == next.other)
    }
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
                    Entry::Post { modes, other } if guard.validation_enabled => {
                        Some(Identity::new(modes, Details::Handle(other)))
                    }
                    Entry::Snapshot { modes, fields } if guard.validation_enabled => {
                        Some(Identity::new(modes, Details::Snapshot(fields)))
                    }
                    _ => None,
                };
                // A03 009c..00d8 requires activity, structural equality and first mode.
                if let (Some((id, identity)), Some(next)) = (&current, &candidate)
                    && matches!(jobs.get(id), Some(None))
                {
                    effect.duplicate = identity.matches(next)?;
                }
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
    fn structural_snapshot_keeps_order_and_nullable_target()
    -> Result<(), Box<dyn std::error::Error>> {
        use serde_json::json;
        let entry = json!({"event":"snapshot","modes":[1,2,4],"fields":{
            "crosspost_fb":false,"crosspost_ig":false,"auto_fb":false,"auto_ig":false,
            "allow":[2,3],"deny":[],"can_have_mentions":true,"mention_count":0,
            "previous_mode":2,"custom_lists":[{"row_id":1,"member_jids":"a,b",
            "selected":false,"deleted":false,"close_friends_renamed":false}],"org_default_suppressed":false}});
        for (pointer, value, duplicate) in [
            ("/modes", json!([1, 4, 2]), true),
            ("/fields/allow", json!([3, 2]), false),
            ("/fields/custom_lists/0/member_jids", json!("b,a"), false),
            ("/fields/mention_count", json!(1), false),
            ("/fields/custom_lists/0/selected", json!(true), false),
        ] {
            let mut next = entry.clone();
            *next.pointer_mut(pointer).unwrap() = value;
            let events = serde_json::from_value(json!([entry, next]))?;
            assert_eq!(
                project(events, &[Flag::AudienceValidation])?[1].duplicate,
                duplicate
            );
        }
        let mut next = entry.clone();
        next["fields"]["org_target"] = json!({"org_id":null});
        let events = serde_json::from_value(json!([entry, next]))?;
        assert!(!project(events, &[Flag::AudienceValidation])?[1].duplicate);
        Ok(())
    }

    #[test]
    fn display_and_conversion_retain_duplicate_members() -> Result<(), Box<dyn std::error::Error>> {
        let row = |members: &str| {
            serde_json::from_value::<CustomList>(serde_json::json!({
            "row_id":1,"list_id":"close_friends","member_jids":members,
            "selected":true,"deleted":false,"close_friends_renamed":false}))
        };
        let raw = "a,,a, , b,miss,";
        let contacts = BTreeMap::from([
            ("a".into(), Some(1)),
            (" b".into(), Some(1)),
            ("miss".into(), None),
        ]);
        let (list, count) = row(raw)?.into_saved_list(Some(&contacts))?;
        assert_eq!((list.members, count), (4, Some(3)));
        assert!(list.close_friends && list.selected && !list.use_stored_title);
        assert_eq!(row(raw)?.into_saved_list(None)?.1, None);
        assert_eq!(row(" , ,")?.into_saved_list(None)?.1, Some(0));
        assert!(row("b")?.into_saved_list(Some(&contacts)).is_err());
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
