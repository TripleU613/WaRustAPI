//! Offline callback selection from supplied Android 2.26.43.72 guard outcomes.
//! See docs/protocol/media-display.md and the status-privacy-composer bundle.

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
#[derive(Debug, serde::Deserialize)]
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
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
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
