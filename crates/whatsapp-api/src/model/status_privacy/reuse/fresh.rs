//! Android 2.26.43.72 LX/0y2.A0a, A01 and A02, using synthetic lookup observations.

/// Status cursor results and database exceptions.
pub mod cursor;
/// Mode 2 contact filtering and exclusion checks.
pub mod deny;
/// Database row predicates for My contacts and deny lists.
pub mod query;
/// Allow-list and custom-list observations.
pub mod selected;

// LX/0y2.A0X shared by LX/8dg.invoke cases 31 and 32.
fn blocked(
    set: &std::collections::BTreeSet<u32>,
    pn: bool,
    user: u32,
    kind: Option<i32>,
    phone: Option<&deny::Phone>,
) -> Option<bool> {
    if set.contains(&user) {
        return Some(true);
    }
    if !pn || kind != Some(0) {
        return Some(false);
    }
    Some(match phone? {
        deny::Phone::Mapped(id) => set.contains(id),
        deny::Phone::Fallback(value) => *value,
    })
}
use super::super::composer::EmptyReason;
use super::{Flag, Outcome, Probe, Projection, Unit, Validation};

/// Observed lookup outcome, indexed in expanded key order.
#[derive(Debug, serde::Deserialize)]
#[serde(tag = "lookup", rename_all = "snake_case", deny_unknown_fields)]
pub enum Lookup {
    /// Mode 0 or 2 cursor return or exception.
    Cursor {
        /// Synthetic observation from the query.
        observation: cursor::Observation,
        /// The guard actually received the worker's LX/8ZZ signal.
        #[serde(default)]
        received_no_result: bool,
    },
    /// Mode 0 or mode 2 before database filtering.
    ContactQuery {
        /// Synthetic contact rows and lookup settings.
        query: query::Query,
    },
    /// Mode 1 or 4, in original list order.
    SelectedRows {
        /// Supplied local contact observations.
        rows: Vec<selected::Row>,
    },
    /// Mode 2 ordered contacts after the database query.
    DenyRows {
        /// Normalized denial inputs and contact observations.
        scan: deny::Scan,
    },
    /// Mode 0 database existence result.
    Contacts {
        /// The EXISTS query returned a positive value.
        exists: bool,
    },
    /// Mode 2 had no contacts before exclusions.
    NoContacts,
    /// A02 or the deny-list scan found a qualifying contact.
    Found,
    /// No qualifying contact. Values are the final LX/EdX counters.
    Exhausted {
        /// A01.
        total: u32,
        /// A07.
        business: u32,
        /// A05.
        blocked: u32,
    },
}

fn validate(unit: &Unit, lookup: Option<&Lookup>) -> Result<Option<Validation>, &'static str> {
    use EmptyReason as Reason;
    use Validation::{Empty, Valid};
    let mode = unit.mode;
    let empty = |reason| Empty { reason };
    // A01 branches to A02 for modes 1 and 4. A02 tests empty before lookups.
    Ok(Some(match (mode, lookup) {
        (1, _) if unit.selected.is_empty() => empty(Reason::EmptyAllowList),
        (4, _) if unit.selected.is_empty() => empty(Reason::EmptyCustomList),
        (0, Some(Lookup::Contacts { exists })) => {
            if *exists {
                Valid
            } else {
                empty(Reason::NoContacts)
            }
        }
        (2, Some(Lookup::NoContacts)) => empty(Reason::NoContacts),
        (1 | 2 | 4, Some(Lookup::Found)) => Valid,
        (
            1 | 2 | 4,
            Some(Lookup::Exhausted {
                total,
                business,
                blocked,
            }),
        ) => {
            // A01 0366 and A02 00c2 use the same ordered tests.
            empty(if *total != 0 && total == business {
                Reason::AllRecipientsBusiness
            } else if *total != 0 && total == blocked {
                Reason::AllRecipientsBlocked
            } else {
                match mode {
                    1 => Reason::AllowListNoValidRecipients,
                    4 => Reason::CustomListNoValidRecipients,
                    _ => Reason::DenyExcludesEveryone,
                }
            })
        }
        (0 | 1 | 2 | 4, None) => return Ok(None),
        (0 | 1 | 2 | 4, _) => return Err("lookup does not match status audience mode"),
        _ => Valid,
    }))
}

impl Probe {
    /// Resolve a cache miss using one nullable observation per ordered unit.
    /// A hit needs no fresh evidence. Missing required lookups stay unresolved.
    pub fn project_fresh(
        mut self,
        flags: &[Flag],
        legacy: Option<bool>,
        lookups: &[Option<Lookup>],
    ) -> Result<(Projection, Option<Vec<Validation>>), &'static str> {
        if self.results.is_some() {
            return Err("supply fresh lookups or resolved results separately");
        }
        let initial = self.project(flags, legacy)?;
        if initial.outcome != Outcome::NeedsValidation {
            return Ok((initial, None));
        }
        let units = &self.initial.audiences;
        if units.is_empty() || units.len() != lookups.len() {
            return Err("fresh lookups require one slot per audience");
        }
        // LX/0y2.A0a uses LX/EMy.A05 (878b), producing Valid per unit when off.
        let enabled = flags.contains(&Flag::AudienceValidation);
        let mut values = Vec::with_capacity(units.len());
        for (unit, lookup) in units.iter().zip(lookups) {
            let value = if enabled {
                if let Some(Lookup::Cursor {
                    observation,
                    received_no_result,
                }) = lookup
                {
                    match observation.evaluate(unit, &self.initial, legacy, *received_no_result)? {
                        cursor::ResultPath::Value(value) => value,
                        cursor::ResultPath::Stop(projection) => return Ok((projection, None)),
                    }
                } else if let (0 | 2, Some(Lookup::ContactQuery { query })) = (unit.mode, lookup) {
                    let summary = query.summarize(unit, &self.initial)?;
                    validate(unit, summary.as_ref())?
                } else if let (1 | 4, Some(Lookup::SelectedRows { rows })) = (unit.mode, lookup) {
                    let summary = selected::summarize(rows, unit, &self.initial)?;
                    validate(unit, summary.as_ref())?
                } else if let (2, Some(Lookup::DenyRows { scan })) = (unit.mode, lookup) {
                    let summary = scan.summarize(
                        &unit.selected,
                        &self.initial.blocked,
                        self.initial.blocklist_pn_lookup_enabled,
                    );
                    validate(unit, summary.as_ref())?
                } else {
                    validate(unit, lookup.as_ref())?
                }
            } else {
                Some(Validation::Valid)
            };
            let Some(value) = value else {
                return Ok((initial, None));
            };
            values.push(value);
        }
        self.results = Some(values);
        Ok((self.project(flags, legacy)?, self.results))
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::composer::EmptyReason::*;
    use super::*;
    #[test]
    fn empty_and_exhausted_are_distinct() -> Result<(), &'static str> {
        for (mode, reason) in [
            (1, AllowListNoValidRecipients),
            (2, DenyExcludesEveryone),
            (4, CustomListNoValidRecipients),
        ] {
            let mut unit = Unit {
                mode,
                selected: [1].into(),
                custom_list: None,
            };
            assert_eq!(validate(&unit, None)?, None);
            for (total, business, blocked, reason) in [
                (0, 0, 0, reason),
                (2, 1, 1, reason),
                (1, 1, 1, AllRecipientsBusiness),
                (2, 0, 2, AllRecipientsBlocked),
            ] {
                assert_eq!(
                    validate(
                        &unit,
                        Some(&Lookup::Exhausted {
                            total,
                            business,
                            blocked
                        })
                    )?,
                    Some(Validation::Empty { reason })
                );
            }
            unit.selected.clear();
            if mode != 2 {
                assert_eq!(
                    validate(&unit, None)?,
                    Some(Validation::Empty {
                        reason: if mode == 1 {
                            EmptyAllowList
                        } else {
                            EmptyCustomList
                        }
                    })
                );
            }
        }
        Ok(())
    }
}
