//! Android 2.26.43.72 status contact predicate, LX/10w.A01.
//! The input represents typed database columns and local parser observations.

use super::{Lookup, deny};
use crate::model::status_privacy::reuse::{Key, Unit};
use std::collections::{BTreeMap, BTreeSet};

/// Suffix classification of a non-null database identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Domain {
    /// LIKE '%@lid'.
    Lid,
    /// LIKE '%@interop'.
    Interop,
    /// Neither pattern.
    Other,
}

/// Typed result of the mode 2 cursor's identity conversion.
#[derive(Debug, serde::Deserialize)]
#[serde(tag = "result", rename_all = "snake_case", deny_unknown_fields)]
pub enum Parsed {
    /// Parse failed, LX/0x9.A03 returned true, or no UserJid.
    Skip,
    /// User identity after parsing.
    User {
        /// JID type.
        kind: i32,
        /// Optional business predicate.
        business: Option<bool>,
        /// Optional phone mapping.
        phone: Option<deny::Phone>,
    },
}

/// One synthetic wa_contacts row.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    /// Raw identity equality handle.
    pub id: Option<u32>,
    /// Suffix for a non-null identity.
    pub domain: Option<Domain>,
    /// is_whatsapp_user column.
    pub registered: Option<i64>,
    /// raw_contact_id column.
    pub raw_contact_id: Option<i64>,
    /// Needed only for mode 2 rows passing the SQL filter.
    pub parsed: Option<Parsed>,
}

/// One local query with an explicit owner sample independent of the key.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Query {
    /// LX/09F.Aum identity if present.
    pub owner: Option<u32>,
    /// LX/0f5.A0H result.
    pub include_lid: bool,
    /// Rows in cursor order.
    pub rows: Vec<Row>,
    /// Non-user deny selections, as for deny_rows.
    #[serde(default)]
    pub non_users: BTreeSet<u32>,
    /// Direct deny mappings, as for deny_rows.
    #[serde(default, deserialize_with = "deny::aliases")]
    pub aliases: BTreeMap<u32, u32>,
}

impl Query {
    fn matches(&self, row: &Row, extended: bool) -> bool {
        // LX/10w.A01: NOT LIKE excludes SQL NULL even without an owner.
        row.registered == Some(1)
            && row.id.is_some()
            && row.id != self.owner
            && (row.domain == Some(Domain::Other)
                || (self.include_lid && row.domain == Some(Domain::Lid)))
            && row.raw_contact_id.is_some_and(|id| {
                id > 0 || matches!(id, -2 | -3 | -5) || (extended && matches!(id, -4 | -7))
            })
    }

    pub(super) fn summarize(&self, unit: &Unit, key: &Key) -> Result<Option<Lookup>, &'static str> {
        if self
            .rows
            .iter()
            .any(|r| r.id.is_some() != r.domain.is_some())
        {
            return Err("query row identity and domain must both be present or both null");
        }
        let mut matching = self
            .rows
            .iter()
            .filter(|row| self.matches(row, key.lid_and_orion_inclusion_enabled));
        // LX/0y2.A01 mode 0 runs EXISTS without cursor identity parsing.
        if unit.mode == 0 {
            return Ok(Some(Lookup::Contacts {
                exists: matching.next().is_some(),
            }));
        }
        let mut rows = Vec::new();
        for row in matching {
            // LX/0wc.A0V excludes LX/0Dn.A0h, A0j and A0i before A01.
            match &row.parsed {
                None => return Ok(None),
                Some(
                    Parsed::Skip
                    | Parsed::User {
                        kind: 5 | 2 | 11, ..
                    },
                ) => continue,
                Some(Parsed::User {
                    kind,
                    business,
                    phone,
                }) => rows.push(deny::Row {
                    user: row.id,
                    kind: Some(*kind),
                    business: *business,
                    phone: phone.clone(),
                }),
            }
        }
        Ok(deny::Scan {
            non_users: self.non_users.clone(),
            aliases: self.aliases.clone(),
            rows,
        }
        .summarize(
            &unit.selected,
            &key.blocked,
            key.blocklist_pn_lookup_enabled,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lid_and_extended_ids_are_independent() {
        let mut q = Query {
            owner: Some(1),
            include_lid: false,
            rows: vec![],
            non_users: BTreeSet::new(),
            aliases: BTreeMap::new(),
        };
        let mut row = Row {
            id: Some(2),
            domain: Some(Domain::Lid),
            registered: Some(1),
            raw_contact_id: Some(-7),
            parsed: None,
        };
        assert!(!q.matches(&row, true));
        q.include_lid = true;
        assert!(!q.matches(&row, false));
        assert!(q.matches(&row, true));
        row.id = q.owner;
        assert!(!q.matches(&row, true));
        q.owner = None;
        row.domain = Some(Domain::Interop);
        assert!(!q.matches(&row, true));
        row.domain = None;
        row.id = None;
        assert!(!q.matches(&row, true));
    }
}
