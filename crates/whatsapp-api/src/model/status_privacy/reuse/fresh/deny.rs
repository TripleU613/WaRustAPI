//! Offline mode 2 branch of Android 2.26.43.72 LX/0y2.A01.
//! All identities are synthetic handles. No contact database access.

use super::Lookup;
use std::collections::{BTreeMap, BTreeSet};
fn aliases<'de, D: serde::Deserializer<'de>>(input: D) -> Result<BTreeMap<u32, u32>, D::Error> {
    use serde::Deserialize;
    let mut map = BTreeMap::new();
    for (source, target) in Vec::<(u32, u32)>::deserialize(input)? {
        if map.insert(source, target).is_some() {
            return Err(serde::de::Error::custom("duplicate deny alias source"));
        }
    }
    Ok(map)
}

/// LX/0Ws.A0E identity mapping or LX/1dH.A0T fallback.
#[derive(Debug, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Phone {
    /// The mapped identity is checked against the key's blocked set.
    Mapped(u32),
    /// Mapping returned null. Supply the local block predicate.
    Fallback(bool),
}

/// One entry from the LX/0wc.A0V query for the key's inclusion setting.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    /// Type returned by the LX/0DY read, if present.
    pub kind: Option<i32>,
    /// LX/0wj.A0B(UserJid) handle. Null rows still contribute to total.
    pub user: Option<u32>,
    /// LX/DCE.A06, needed only for users outside the deny set.
    pub business: Option<bool>,
    /// Only read for a type-zero user on an enabled, direct block miss.
    pub phone: Option<Phone>,
}

/// Observations used to derive the counters consumed by fresh validation.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scan {
    /// Selected handles failing the LX/0Dj.A00 UserJid cast.
    pub non_users: BTreeSet<u32>,
    /// One-hop mappings from LX/0bF.A03 for the selected users.
    #[serde(deserialize_with = "aliases")]
    pub aliases: BTreeMap<u32, u32>,
    /// Query order, retaining duplicates.
    pub rows: Vec<Row>,
}

impl Scan {
    pub(super) fn summarize(
        &self,
        selected: &BTreeSet<u32>,
        blocked_set: &BTreeSet<u32>,
        pn_lookup: bool,
    ) -> Option<Lookup> {
        // LX/0y2.A0N adds each castable user and its direct mapped identity.
        let mut denied = BTreeSet::new();
        for &id in selected.difference(&self.non_users) {
            denied.insert(id);
            denied.extend(self.aliases.get(&id).copied());
        }
        let mut total = 0u32;
        let mut business = 0;
        let mut blocked = 0;
        for row in &self.rows {
            // LX/0Dn.A0W excludes 0x16 before A01 stores the list size.
            if row.kind == Some(22) {
                continue;
            }
            total = total.checked_add(1)?;
            let Some(user) = row.user else { continue };
            // LX/0y2.A0W tests denial, business and blocking in that order.
            if denied.contains(&user) {
                continue;
            }
            if row.business? {
                business += 1;
                continue;
            }
            // LX/0y2.A0X and LX/0Dn.A0d: direct membership always wins.
            let excluded = if blocked_set.contains(&user) {
                true
            } else if pn_lookup && row.kind == Some(0) {
                match row.phone.as_ref()? {
                    Phone::Mapped(id) => blocked_set.contains(id),
                    Phone::Fallback(value) => *value,
                }
            } else {
                false
            };
            if !excluded {
                return Some(Lookup::Found);
            }
            blocked += 1;
        }
        if total == 0 {
            Some(Lookup::NoContacts)
        } else {
            Some(Lookup::Exhausted {
                total,
                business,
                blocked,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(id: u32) -> Row {
        Row {
            kind: Some(0),
            user: Some(id),
            business: Some(false),
            phone: None,
        }
    }
    fn scan(rows: Vec<Row>) -> Scan {
        Scan {
            non_users: [7].into(),
            aliases: [(1, 2), (2, 3)].into(),
            rows,
        }
    }
    #[test]
    fn denominator_and_first_matching_exclusion() {
        let data = scan(vec![
            Row {
                kind: Some(22),
                ..row(4)
            },
            Row {
                user: None,
                ..row(4)
            },
            Row {
                business: None,
                ..row(2)
            },
            Row {
                business: Some(true),
                ..row(4)
            },
            row(4),
        ]);
        assert!(matches!(
            data.summarize(&[1].into(), &[4].into(), true),
            Some(Lookup::Exhausted {
                total: 4,
                business: 1,
                blocked: 1
            })
        ));
        for id in [3, 7] {
            assert!(matches!(
                scan(vec![row(id)]).summarize(&[1, 7].into(), &BTreeSet::new(), false),
                Some(Lookup::Found)
            ));
        }
    }
    #[test]
    fn phone_resolution_is_lazy() {
        let data = scan(vec![row(1)]);
        let empty = BTreeSet::new();
        assert!(data.summarize(&empty, &empty, true).is_none());
        assert!(matches!(
            data.summarize(&empty, &empty, false),
            Some(Lookup::Found)
        ));
        for phone in [Phone::Mapped(3), Phone::Fallback(true)] {
            let data = scan(vec![Row {
                phone: Some(phone),
                ..row(1)
            }]);
            assert!(matches!(
                data.summarize(&empty, &[3].into(), true),
                Some(Lookup::Exhausted { blocked: 1, .. })
            ));
        }
    }
}
