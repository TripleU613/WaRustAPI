//! Android 2.26.43.72 LX/8iv.invokeSuspend case 33, after the posting guard.
//! Numeric handles represent equality classes only. No account data is read.

/// Preparation of evidence before posting.
pub mod early;
/// Expansion and ordering for a single selection.
pub mod expansion;
/// Offline validation of uncached status audience units.
pub mod fresh;
/// Key construction from ordered, expanded audience models.
pub mod key;
use super::{
    Flag,
    composer::{Callback, Composer, Guard, GuardPreview, Validation},
};
use std::collections::BTreeSet;

/// LX/7zd.equals compares mode, optional custom list and selected set.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unit {
    /// Distribution mode.
    pub mode: i32,
    /// Local handle for the custom list ID.
    pub custom_list: Option<u32>,
    /// Selected contact handles.
    pub selected: BTreeSet<u32>,
}

/// LX/81b.equals compares the list in order and blocked contacts as a set.
#[derive(Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(try_from = "key::Input")]
pub struct Key {
    /// Ordered audience units.
    pub audiences: Vec<Unit>,
    /// Local handle for the account.
    pub account: Option<u32>,
    /// Blocked contact handles.
    pub blocked: BTreeSet<u32>,
    /// LX/81b.A04.
    pub blocklist_pn_lookup_enabled: bool,
    /// LX/81b.A03.
    pub allowlist_fixes_enabled: bool,
    /// LX/81b.A05.
    pub lid_and_orion_inclusion_enabled: bool,
}

/// LX/7ze contact state after resolution.
#[derive(Debug, PartialEq, Eq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Contact {
    /// Resolved identity handle, potentially different from the selected handle.
    pub jid: u32,
    /// Saved contact predicate.
    pub saved: bool,
    /// Enterprise predicate.
    pub enterprise: bool,
}

/// LX/7xz with supplied results of the two posting-time lookups.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Witness {
    /// Unit claimed by the evidence.
    pub audience: Unit,
    /// Originally selected handle.
    pub selected: u32,
    /// LX/0y2.A0O contact state.
    pub resolved: Option<Contact>,
    /// LX/0bD.A0D contact state.
    pub current: Option<Contact>,
}

/// LX/7y0 from the coordinator slot.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    /// Original validation inputs.
    pub key: Key,
    /// Candidate witnesses, in iteration order.
    pub witnesses: Vec<Witness>,
}

/// Samples at posting entry and after the chosen validation path.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Probe {
    /// Absent when no cached evidence was taken.
    pub evidence: Option<Evidence>,
    /// First LX/0y2.A0Z read.
    pub initial: Key,
    /// Second LX/0y2.A0Z read, if reached.
    pub rechecked: Option<Key>,
    /// Supplied LX/0y2.A0a results when a full validation was required.
    pub results: Option<Vec<Validation>>,
}

/// Includes explicit pending states for incomplete offline inputs.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// No usable witness and no full validation supplied.
    NeedsValidation,
    /// Second key sample is missing.
    NeedsRecheck,
    /// LX/8ZW with InputsChanged.
    InputsChanged,
    /// LX/8ZX, with a revalidated witness.
    KnownNonEmpty,
    /// LX/8ZY, from fresh validation.
    Resolved,
    /// LX/8ZW after a non-corruption SQL exception.
    SqlFailure,
    /// Unrecognized IllegalStateException rethrown after LX/8ZZ.
    IllegalState,
    /// SQLiteDatabaseCorruptException rethrown after LX/8ZZ.
    DatabaseCorrupt,
    /// Cancellation propagates without a validation result.
    Cancelled,
}

/// Redacted projection. Input handles never appear in the result.
#[derive(Debug, serde::Serialize)]
pub struct Projection {
    /// Zero-based position of the first qualifying witness.
    pub witness: Option<usize>,
    /// Result of the key checks and validation.
    pub outcome: Outcome,
    /// Predicted callback for a completed path.
    pub decision: Option<Callback>,
}

impl Witness {
    fn contacts_match(&self) -> bool {
        matches!((&self.resolved,&self.current),(Some(a),Some(b)) if a.saved && a==b)
    }
}

/// StatusEmptyAudienceGuard.A00 disposition of the legacy deferred.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LegacyAction {
    /// Read the deferred directly if completed, otherwise use the remaining budget.
    Await,
    /// Cancel the deferred without consulting its result.
    Cancel,
}

impl Projection {
    fn legacy_action(&self, valid: bool, flags: &[Flag]) -> Option<LegacyAction> {
        use LegacyAction::{Await, Cancel};
        // A00 01c4..0246 and 03a0: Failed and non-blocking Empty need legacy.
        match self.outcome {
            Outcome::KnownNonEmpty => Some(Cancel),
            Outcome::Resolved if valid || flags.contains(&Flag::BlockEmpty) => Some(Cancel),
            Outcome::Resolved | Outcome::InputsChanged | Outcome::SqlFailure => Some(Await),
            Outcome::IllegalState | Outcome::DatabaseCorrupt
                if self.decision == Some(Callback::NoCallback) =>
            {
                Some(Cancel)
            }
            _ => None,
        }
    }
}

/// Observed second await in StatusEmptyAudienceGuard.A00.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(tag = "result", rename_all = "snake_case", deny_unknown_fields)]
pub enum LegacyReturn {
    /// LX/8Zd contains a nullable Boolean.
    Value {
        /// A missing Boolean retains the initial composer check.
        value: Option<bool>,
    },
    /// Null return from the bounded await.
    Unavailable,
    /// LX/8Ze replaces the outcome with LX/8ZZ.
    NoResult,
}

impl LegacyReturn {
    fn callback(self, modes: &[i32], included: u32) -> Result<Callback, &'static str> {
        // LX/8i7 009e..00da seeds A00 before the broader worker check.
        let initial = modes == [1] && included == 0;
        // A00 008e..00c2 and 034c..0380: only a non-null Boolean overwrites it.
        match self {
            Self::NoResult => Composer::NoResult.dispatch(None),
            Self::Unavailable => Composer::Unavailable.dispatch(Some(initial)),
            Self::Value { value } => Composer::Failed.dispatch(Some(value.unwrap_or(initial))),
        }
    }
}

/// One offline posting path. Skipped stages are absent.
#[derive(Debug, serde::Serialize)]
pub struct Posting {
    /// Guard callback after any required validation.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guard: Option<GuardPreview>,
    /// Legacy task disposition for a delivered joined outcome.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub legacy_action: Option<LegacyAction>,
    /// Worker evidence preparation when reached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub early: Option<early::Preparation>,
    /// Posting validation when reached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reuse: Option<Projection>,
    /// Lookup results, including null for an unused supplied lookup set.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fresh: Option<Option<Vec<Validation>>>,
}

impl Posting {
    /// Apply a supplied legacy return after joined validation reached the wait.
    /// The worker projection remains available alongside the final guard decision.
    pub fn finish_legacy(
        &mut self,
        result: LegacyReturn,
        modes: &[i32],
        included: u32,
    ) -> Result<(), &'static str> {
        if self.legacy_action != Some(LegacyAction::Await) {
            return Err("legacy return requires a joined posting path awaiting legacy");
        }
        let guard = self.guard.as_mut().ok_or("missing posting guard")?;
        guard.decision = Some(result.callback(modes, included)?);
        Ok(())
    }
}

impl Probe {
    /// Join StatusEmptyAudienceGuard.A03 to LX/8iv case 33 and LX/8i7.
    /// An explicit guard result requests a separate comparison preview.
    pub fn posting(
        mut self,
        flags: &[Flag],
        legacy: Option<bool>,
        guard: Option<&Guard>,
        job: Option<early::Early>,
        lookups: Option<&[Option<fresh::Lookup>]>,
    ) -> Result<Posting, &'static str> {
        let mut post = Posting {
            guard: guard.map(|g| g.preview(flags, legacy)).transpose()?,
            legacy_action: None,
            early: None,
            reuse: None,
            fresh: None,
        };
        let joined = guard.is_some_and(|g| g.results.is_none());
        // A03 returns before taking the slot for null, placeholder and disabled paths.
        if joined && post.guard.as_ref().is_some_and(|g| !g.validation_enabled) {
            return Ok(post);
        }
        post.early = job.map(|j| j.attach(&mut self, flags)).transpose()?;
        let has_valid = |values: &Option<Vec<Validation>>| {
            values
                .as_ref()
                .is_some_and(|v| v.contains(&Validation::Valid))
        };
        let mut valid = has_valid(&self.results);
        let validation = if let Some(rows) = lookups {
            let (projection, results) = self.project_fresh(flags, legacy, rows)?;
            valid = has_valid(&results);
            post.fresh = Some(results);
            projection
        } else {
            self.project(flags, legacy)?
        };
        if joined && let Some(g) = &mut post.guard {
            post.legacy_action = validation.legacy_action(valid, flags);
            g.decision = validation.decision.clone();
        }
        post.reuse = Some(validation);
        Ok(post)
    }

    /// Evaluate supplied lookup observations after the guard entered validation.
    pub fn project(
        &self,
        flags: &[Flag],
        legacy: Option<bool>,
    ) -> Result<Projection, &'static str> {
        let witness = self
            .evidence
            .as_ref()
            .filter(|e| e.key == self.initial)
            .and_then(|e| {
                // LX/8iv 0158..017c requires both membership checks. At 02a0..02c4
                // both saved flags must be true and identity and enterprise must agree.
                e.witnesses.iter().position(|w| {
                    self.initial.audiences.contains(&w.audience)
                        && w.audience.selected.contains(&w.selected)
                        && w.contacts_match()
                })
            });
        if self.results.as_ref().is_some_and(Vec::is_empty) {
            return Err("resolved audience requires at least one validation");
        }
        // LX/8iv 00fc and 02d6 re-read the key on both completed paths.
        let (outcome, path) = match (&self.rechecked, witness, &self.results) {
            (_, None, None) => (Outcome::NeedsValidation, None),
            (None, _, _) => (Outcome::NeedsRecheck, None),
            (Some(key), _, _) if key != &self.initial => {
                (Outcome::InputsChanged, Some(Composer::Failed))
            }
            (_, Some(_), _) => (Outcome::KnownNonEmpty, Some(Composer::KnownNonEmpty)),
            (_, None, Some(results)) => (
                Outcome::Resolved,
                Some(Composer::Resolved {
                    results: results.clone(),
                    block_enabled: flags.contains(&Flag::BlockEmpty),
                }),
            ),
        };
        Ok(Projection {
            witness,
            outcome,
            decision: path.map(|p| p.dispatch(legacy)).transpose()?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn unit() -> Unit {
        Unit {
            mode: 4,
            custom_list: Some(9),
            selected: [1, 2].into(),
        }
    }
    fn key() -> Key {
        Key {
            audiences: vec![unit()],
            account: Some(8),
            blocked: [5].into(),
            blocklist_pn_lookup_enabled: false,
            allowlist_fixes_enabled: true,
            lid_and_orion_inclusion_enabled: false,
        }
    }
    #[test]
    fn guard_short_circuits_before_validation_and_forwards_completed_callbacks() {
        use super::super::composer::{Lifecycle, Model};
        let mut guard = Guard {
            requested: false,
            lifecycle: Lifecycle::Created,
            model: Model::Placeholder,
            results: None,
        };
        let probe = |results| Probe {
            initial: key(),
            rechecked: Some(key()),
            evidence: None,
            results,
        };
        let flags = &[Flag::AudienceValidation];
        for (model, enabled) in [
            (Model::Missing, true),
            (Model::Placeholder, true),
            (Model::Present, false),
        ] {
            guard.model = model;
            let path = probe(Some(vec![]))
                .posting(
                    if enabled { flags } else { &[] },
                    None,
                    Some(&guard),
                    None,
                    None,
                )
                .unwrap();
            assert!(path.reuse.is_none() && path.guard.unwrap().decision.is_some());
        }
        for results in [None, Some(vec![Validation::Valid])] {
            let completed = results.is_some();
            let path = probe(results)
                .posting(flags, Some(true), Some(&guard), None, None)
                .unwrap();
            let decision = path.guard.unwrap().decision;
            assert_eq!(decision, path.reuse.unwrap().decision);
            assert_eq!(decision, completed.then_some(Callback::OnAllowed));
        }
    }

    #[test]
    fn worker_signal_requires_receipt_before_legacy_cancellation()
    -> Result<(), Box<dyn std::error::Error>> {
        let guard: Guard =
            serde_json::from_str(r#"{"requested":false,"model":"present","lifecycle":"started"}"#)?;
        for event in [
            "illegal_state",
            "database_corrupt",
            "sql_failure",
            "cancelled",
        ] {
            for received in [true, false] {
                let mut initial = key();
                initial.audiences[0].mode = 0;
                initial.audiences[0].selected.clear();
                let probe = Probe {
                    initial,
                    rechecked: None,
                    evidence: None,
                    results: None,
                };
                let lookup = serde_json::from_value(
                    serde_json::json!({"lookup":"cursor","observation":{"event":event},"received_no_result":received}),
                )?;
                let post = probe.posting(
                    &[Flag::AudienceValidation],
                    Some(false),
                    Some(&guard),
                    None,
                    Some(&[Some(lookup)]),
                );
                if received && matches!(event, "sql_failure" | "cancelled") {
                    assert!(post.is_err());
                    continue;
                }
                let post = post?;
                let expected = if received {
                    (Some(LegacyAction::Cancel), Some(Callback::NoCallback))
                } else if event == "sql_failure" {
                    (Some(LegacyAction::Await), Some(Callback::OnAllowed))
                } else {
                    (None, None)
                };
                assert_eq!((post.legacy_action, post.guard.unwrap().decision), expected);
            }
        }
        Ok(())
    }

    #[test]
    fn only_a_single_empty_allow_list_seeds_confirmation() -> Result<(), &'static str> {
        use Callback::{NoCallback, OnAllowed, ShowLegacyConfirmation};
        for (modes, included, initial) in [
            (vec![1], 0, ShowLegacyConfirmation),
            (vec![1], 1, OnAllowed),
            (vec![1, 4], 0, OnAllowed),
            (vec![4], 0, OnAllowed),
            (vec![], 0, OnAllowed),
        ] {
            for result in [
                LegacyReturn::Unavailable,
                LegacyReturn::Value { value: None },
            ] {
                assert_eq!(result.callback(&modes, included)?, initial);
            }
            for (result, expected) in [
                (LegacyReturn::NoResult, NoCallback),
                (LegacyReturn::Value { value: Some(false) }, OnAllowed),
                (
                    LegacyReturn::Value { value: Some(true) },
                    ShowLegacyConfirmation,
                ),
            ] {
                assert_eq!(result.callback(&modes, included)?, expected);
            }
        }
        Ok(())
    }

    fn witness(selected: u32) -> Witness {
        let contact = || {
            Some(Contact {
                jid: 3,
                saved: true,
                enterprise: false,
            })
        };
        Witness {
            audience: unit(),
            selected,
            resolved: contact(),
            current: contact(),
        }
    }
    #[test]
    fn recheck_overrides_a_matching_witness() -> Result<(), &'static str> {
        let mut p = Probe {
            initial: key(),
            rechecked: None,
            evidence: Some(Evidence {
                key: key(),
                witnesses: vec![witness(7), witness(2)],
            }),
            results: None,
        };
        assert_eq!(p.project(&[], None)?.outcome, Outcome::NeedsRecheck);
        p.rechecked = Some(key());
        let hit = p.project(&[], Some(true))?;
        assert_eq!(hit.witness, Some(1));
        assert_eq!(hit.decision, Some(Callback::OnAllowed));
        p.rechecked = Some(Key {
            account: None,
            ..key()
        });
        let changed = p.project(&[], Some(true))?;
        assert_eq!(changed.outcome, Outcome::InputsChanged);
        assert_eq!(changed.decision, Some(Callback::ShowLegacyConfirmation));
        p.initial.blocked.insert(7);
        assert_eq!(p.project(&[], None)?.outcome, Outcome::NeedsValidation);
        p.results = Some(vec![Validation::Valid]);
        assert_eq!(p.project(&[], None)?.outcome, Outcome::InputsChanged);
        Ok(())
    }
}
