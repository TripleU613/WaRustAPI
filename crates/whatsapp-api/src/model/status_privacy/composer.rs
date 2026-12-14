//! Offline callback selection from supplied Android 2.26.43.72 guard outcomes.
//! See docs/protocol/media-display.md and the status-privacy-composer bundle.

/// Overlapping posting jobs and asynchronous cleanup.
pub mod history;
/// `LX/7eV.<clinit>` reason names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EmptyReason {
    /// No contacts.
    NoContacts,
    /// Empty allow list.
    EmptyAllowList,
    /// Empty custom list.
    EmptyCustomList,
    /// No eligible allow-list members.
    AllowListNoValidRecipients,
    /// No eligible custom-list members.
    CustomListNoValidRecipients,
    /// Everyone excluded.
    DenyExcludesEveryone,
    /// Only business accounts.
    AllRecipientsBusiness,
    /// Only blocked accounts.
    AllRecipientsBlocked,
}

/// A single result in LX/82V.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(tag = "result", rename_all = "snake_case", deny_unknown_fields)]
pub enum Validation {
    /// LX/8TZ.
    Valid,
    /// LX/8TY.
    Empty {
        /// Reason supplied by the validator.
        reason: EmptyReason,
    },
}

/// Mutually exclusive guard paths, supplied after evaluating entry conditions.
#[derive(Debug, serde::Deserialize)]
#[serde(tag = "outcome", rename_all = "snake_case", deny_unknown_fields)]
pub enum Composer {
    /// Missing model at guard entry.
    NoModel,
    /// LX/8DO.A0D (isFailClosedPrivacyPlaceholder) set at guard entry.
    EmptyAllowList,
    /// Guard disabled after the initial list check.
    Disabled,
    /// LX/8ZX.
    KnownNonEmpty,
    /// LX/8ZW.
    Failed,
    /// Null outcome.
    Unavailable,
    /// LX/8ZZ singleton.
    NoResult,
    /// LX/8ZY with ordered validations.
    Resolved {
        /// LX/82V requires at least one entry.
        results: Vec<Validation>,
        /// Effective LX/80D.A01 flag.
        block_enabled: bool,
    },
}

/// Predicted callback only. No status is published.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "callback", rename_all = "snake_case")]
pub enum Callback {
    /// Invoke onAllowed.
    OnAllowed,
    /// Prompt for legacy confirmation.
    ShowLegacyConfirmation,
    /// Display the selected empty audience reason.
    ShowEmptyAudienceDialog {
        /// Android reason.
        reason: EmptyReason,
    },
    /// Cleanup without invoking any of the three callbacks.
    NoCallback,
    /// Offline projection lacks the required legacy count.
    UnknownLegacySnapshot,
}

impl Composer {
    /// Project StatusEmptyAudienceGuard.A03 and LX/8i7.invokeSuspend.
    /// Returns an error for an impossible empty LX/82V collection.
    pub fn dispatch(&self, legacy_snapshot: Option<bool>) -> Result<Callback, &'static str> {
        use Callback::*;
        let fallback = match legacy_snapshot {
            Some(true) => ShowLegacyConfirmation,
            Some(false) => OnAllowed,
            None => UnknownLegacySnapshot,
        };
        Ok(match self {
            Self::NoModel | Self::Disabled | Self::KnownNonEmpty => OnAllowed,
            Self::EmptyAllowList => ShowEmptyAudienceDialog {
                reason: EmptyReason::EmptyAllowList,
            },
            Self::NoResult => NoCallback,
            Self::Failed | Self::Unavailable => fallback,
            Self::Resolved {
                results,
                block_enabled,
            } => {
                // LX/82V.A00 returns Valid if present, otherwise the first result.
                let first = results
                    .first()
                    .ok_or("resolved audience requires at least one validation")?;
                match first {
                    _ if results.iter().any(|item| matches!(item, Validation::Valid)) => OnAllowed,
                    Validation::Empty { reason } if *block_enabled => {
                        ShowEmptyAudienceDialog { reason: *reason }
                    }
                    _ => fallback,
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Callback::*, Composer::*, EmptyReason, Validation::*};

    #[test]
    fn ordered_results_and_fallback() {
        let reason = EmptyReason::NoContacts;
        let resolved = |block_enabled| Resolved {
            results: vec![
                Empty { reason },
                Empty {
                    reason: EmptyReason::AllRecipientsBlocked,
                },
            ],
            block_enabled,
        };
        assert_eq!(
            resolved(true).dispatch(None),
            Ok(ShowEmptyAudienceDialog { reason })
        );
        for outcome in [Failed, Unavailable, resolved(false)] {
            assert_eq!(outcome.dispatch(None), Ok(UnknownLegacySnapshot));
            assert_eq!(outcome.dispatch(Some(true)), Ok(ShowLegacyConfirmation));
            assert_eq!(outcome.dispatch(Some(false)), Ok(OnAllowed));
        }
        for block_enabled in [true, false] {
            let mixed = Resolved {
                results: vec![Empty { reason }, Valid],
                block_enabled,
            };
            assert_eq!(mixed.dispatch(Some(true)), Ok(OnAllowed));
            assert!(
                Resolved {
                    results: vec![],
                    block_enabled
                }
                .dispatch(None)
                .is_err()
            );
        }
    }

    #[test]
    fn direct_paths_ignore_legacy() {
        for outcome in [NoModel, Disabled, KnownNonEmpty] {
            assert_eq!(outcome.dispatch(Some(true)), Ok(OnAllowed));
        }
        assert_eq!(
            EmptyAllowList.dispatch(Some(false)),
            Ok(ShowEmptyAudienceDialog {
                reason: EmptyReason::EmptyAllowList
            })
        );
        assert_eq!(NoResult.dispatch(Some(true)), Ok(NoCallback));
    }
}

/// Lifecycle states in Android 2.26.43.72 LX/0Iz class initialization order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Lifecycle {
    /// Destroyed.
    Destroyed,
    /// Initialized.
    Initialized,
    /// Created.
    Created,
    /// Started.
    Started,
    /// Resumed.
    Resumed,
}

/// StatusEmptyAudienceGuard.A03 model state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Model {
    /// Null model.
    Missing,
    /// LX/8DO.A0D true.
    Placeholder,
    /// LX/8DO.A0D false.
    Present,
}

/// Shared snapshot for independent early and posting guard previews.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Guard {
    /// Whether the caller requested early validation (A02 final argument).
    pub requested: bool,
    /// Lifecycle at the early check.
    pub lifecycle: Lifecycle,
    /// Model at both entry points.
    pub model: Model,
    /// Optional resolved audience validations for the posting path.
    pub results: Option<Vec<Validation>>,
}

/// Predictions without running coordinator jobs.
#[derive(Debug, serde::Serialize)]
pub struct GuardPreview {
    /// Whether A02 would start its validation job after reset.
    pub early_check: bool,
    /// Whether A03 reaches the coordinator path.
    pub validation_enabled: bool,
    /// Absent when the posting path still needs an outcome.
    pub decision: Option<Callback>,
}

impl Guard {
    /// Evaluate the two entry points with the same model and true-predicate set.
    /// Reject an empty resolved collection, even if the guard would skip it.
    pub fn preview(
        &self,
        flags: &[super::Flag],
        legacy: Option<bool>,
    ) -> Result<GuardPreview, &'static str> {
        use super::Flag;
        if self.results.as_ref().is_some_and(Vec::is_empty) {
            return Err("resolved audience requires at least one validation");
        }
        let validation = flags.contains(&Flag::AudienceValidation);
        // A02 uses LX/2LD.A1L -> LX/0Iz.A00(STARTED), without testing A0D.
        let early_check = self.requested
            && self.model != Model::Missing
            && self.lifecycle >= Lifecycle::Started
            && validation
            && flags.contains(&Flag::EarlyValidation);
        // A03 checks A0D before LX/7mX.A00. A00 reads 0xa33 for Empty only.
        let path = match self.model {
            Model::Missing => Some(Composer::NoModel),
            Model::Placeholder => Some(Composer::EmptyAllowList),
            Model::Present if !validation => Some(Composer::Disabled),
            Model::Present => self.results.as_ref().map(|results| Composer::Resolved {
                results: results.clone(),
                block_enabled: flags.contains(&Flag::BlockEmpty),
            }),
        };
        Ok(GuardPreview {
            early_check,
            validation_enabled: validation && self.model == Model::Present,
            decision: path.map(|p| p.dispatch(legacy)).transpose()?,
        })
    }
}

#[cfg(test)]
mod guard_tests {
    use super::super::Flag::{AudienceValidation, BlockEmpty, EarlyValidation};
    use super::{Callback, EmptyReason, Guard, Lifecycle, Model, Validation};

    #[test]
    fn early_and_posting_conditions_are_independent() {
        let mut guard = Guard {
            requested: true,
            lifecycle: Lifecycle::Created,
            model: Model::Present,
            results: None,
        };
        let flags = [AudienceValidation, EarlyValidation, BlockEmpty];
        let p = guard.preview(&flags, None).unwrap();
        assert!(!p.early_check && p.validation_enabled && p.decision.is_none());
        guard.lifecycle = Lifecycle::Started;
        assert!(guard.preview(&flags, None).unwrap().early_check);
        assert!(
            !guard
                .preview(&[AudienceValidation], None)
                .unwrap()
                .early_check
        );
        guard.results = Some(vec![Validation::Empty {
            reason: EmptyReason::NoContacts,
        }]);
        assert_eq!(
            guard.preview(&flags, None).unwrap().decision,
            Some(Callback::ShowEmptyAudienceDialog {
                reason: EmptyReason::NoContacts
            })
        );
        assert_eq!(
            guard
                .preview(&[AudienceValidation], Some(true))
                .unwrap()
                .decision,
            Some(Callback::ShowLegacyConfirmation)
        );
        guard.model = Model::Placeholder;
        assert_eq!(
            guard.preview(&[], None).unwrap().decision,
            Some(Callback::ShowEmptyAudienceDialog {
                reason: EmptyReason::EmptyAllowList
            })
        );
        guard.model = Model::Missing;
        let p = guard.preview(&flags, None).unwrap();
        assert!(!p.early_check && !p.validation_enabled);
        assert_eq!(p.decision, Some(Callback::OnAllowed));
    }
}
