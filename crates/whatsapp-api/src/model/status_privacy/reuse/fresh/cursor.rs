//! Android 2.26.43.72 status query return and exception paths.
//! See LX/2qg.A06, LX/0y2.A01, LX/0wc.A0V and LX/8iv.invokeSuspend.

use super::super::Key;
use super::{Outcome, Projection, Unit, Validation, deny};
use crate::model::status_privacy::composer::Composer;

/// Retain only the result of LX/2qg.A06's case-sensitive contains check.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct CursorMessage(bool);

impl CursorMessage {
    /// Classify a synthetic IllegalStateException message.
    pub fn classify(message: Option<&str>) -> Self {
        // LX/2qg.A06 0014..0024.
        Self(message.is_some_and(|text| {
            text.contains(
                "Make sure the Cursor is initialized correctly before accessing data from it",
            )
        }))
    }
}

impl<'de> serde::Deserialize<'de> for CursorMessage {
    fn deserialize<D: serde::Deserializer<'de>>(input: D) -> Result<Self, D::Error> {
        Ok(Self::classify(
            Option::<String>::deserialize(input)?.as_deref(),
        ))
    }
}

/// Cursor observations within the covered Android query try ranges.
#[derive(Debug, serde::Deserialize)]
#[serde(tag = "event", rename_all = "snake_case", deny_unknown_fields)]
pub enum Observation {
    /// Mode 0 moveToFirst returned false.
    NoRow,
    /// Mode 0 cursor supplied a first row.
    Exists {
        /// Integer from getInt.
        value: i32,
    },
    /// IllegalStateException while reading contacts.
    IllegalState {
        /// Only a recognized marker is recoverable.
        #[serde(default)]
        message: CursorMessage,
        /// Mode 2 rows already accepted by A0V before interruption.
        partial: Option<deny::Scan>,
    },
    /// SQLException other than database corruption.
    SqlFailure,
    /// SQLiteDatabaseCorruptException.
    DatabaseCorrupt,
    /// CancellationException.
    Cancelled,
}

pub(super) enum ResultPath {
    Value(Option<Validation>),
    Stop(Projection),
}

impl Observation {
    pub(super) fn evaluate(
        &self,
        unit: &Unit,
        key: &Key,
        legacy: Option<bool>,
        received_no_result: bool,
    ) -> Result<ResultPath, &'static str> {
        if !matches!(unit.mode, 0 | 2) {
            return Err("cursor observations require mode 0 or 2");
        }
        // LX/8iv case 33 catches corruption and cancellation before SQLException.
        let terminal = |outcome, decision| {
            Ok(ResultPath::Stop(Projection {
                witness: None,
                outcome,
                decision,
            }))
        };
        // LX/8iv 1f2e..1f38 attempts completion, then rethrows. Only an
        // observed delivery reaches Guard.A00 0242 and LX/8i7 0274.
        let signal = if received_no_result {
            if !matches!(
                self,
                Self::DatabaseCorrupt
                    | Self::IllegalState {
                        message: CursorMessage(false),
                        ..
                    }
            ) {
                return Err("no-result receipt requires corruption or unhandled illegal state");
            }
            Some(Composer::NoResult.dispatch(legacy)?)
        } else {
            None
        };
        let summary = match self {
            Self::Exists { value } if unit.mode == 0 => {
                Some(super::Lookup::Contacts { exists: *value > 0 })
            }
            // A01 021a branches to 0248, then 0254 jumps directly to Valid at 028e.
            Self::NoRow if unit.mode == 0 => return Ok(ResultPath::Value(Some(Validation::Valid))),
            Self::NoRow | Self::Exists { .. } => return Err("exists cursor requires mode 0"),
            Self::IllegalState {
                message: CursorMessage(false),
                ..
            } => return terminal(Outcome::IllegalState, signal),
            Self::IllegalState { partial, .. } if unit.mode == 0 => {
                if partial.is_some() {
                    return Err("mode 0 cannot have partial contact rows");
                }
                // LX/0y2.A01 0288 falls through to Valid after A06 returns.
                return Ok(ResultPath::Value(Some(Validation::Valid)));
            }
            Self::IllegalState { partial, .. } => {
                // LX/0wc.A0V 01c6 returns the accumulated rows, even when empty.
                partial.as_ref().and_then(|scan| {
                    scan.summarize(
                        &unit.selected,
                        &key.blocked,
                        key.blocklist_pn_lookup_enabled,
                    )
                })
            }
            Self::SqlFailure => {
                return terminal(
                    Outcome::SqlFailure,
                    Some(Composer::Failed.dispatch(legacy)?),
                );
            }
            Self::DatabaseCorrupt => return terminal(Outcome::DatabaseCorrupt, signal),
            Self::Cancelled => return terminal(Outcome::Cancelled, None),
        };
        Ok(ResultPath::Value(super::validate(unit, summary.as_ref())?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_marker_is_recoverable() {
        let marker = "Make sure the Cursor is initialized correctly before accessing data from it";
        assert!(CursorMessage::classify(Some(&format!("prefix {marker} suffix"))).0);
        assert!(!CursorMessage::classify(Some(&marker.to_lowercase())).0);
        assert!(!CursorMessage::classify(None).0);
    }
}
