//! LX/0y2.A02 and A0O in Android 2.26.43.72. Synthetic selected-row inputs.
use super::{Lookup, deny::Phone};
use crate::model::status_privacy::reuse::{Key, Unit};

/// Result of the local contact lookup for a selected handle.
#[derive(Debug, Clone, Copy, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Contact {
    /// LX/0bD.A09 returned null.
    Missing,
    /// Present, LX/0wj.A02 absent and LX/11T.A13 false.
    Unsaved,
    /// Present, LX/0wj.A02 absent and LX/11T.A13 true.
    Alternate,
    /// LX/0wj.A02 present.
    AddressBook,
}

/// One original list entry. Repeated handles still count toward the list size.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    /// Local selected identity handle.
    pub id: u32,
    /// Android JID type.
    pub kind: i32,
    /// Whether LX/0Dj.A00 returned a user.
    pub user: bool,
    /// Absent means unavailable, distinct from an observed missing contact.
    pub contact: Option<Contact>,
    /// LX/DCE.A06 result.
    pub business: Option<bool>,
    /// Optional mapping or block predicate for type zero.
    pub phone: Option<Phone>,
}

pub(super) fn summarize(
    rows: &[Row],
    unit: &Unit,
    key: &Key,
) -> Result<Option<Lookup>, &'static str> {
    Ok(scan(rows, unit, key)?.map(|(lookup, _)| lookup))
}

pub(in crate::model::status_privacy::reuse) fn scan(
    rows: &[Row],
    unit: &Unit,
    key: &Key,
) -> Result<Option<(Lookup, Option<u32>)>, &'static str> {
    // A0M retains a set in the key, while A02 reads the original list.
    if rows
        .iter()
        .map(|r| r.id)
        .collect::<std::collections::BTreeSet<_>>()
        != unit.selected
    {
        return Err("selected row handles do not match the audience");
    }
    let total = u32::try_from(rows.len()).map_err(|_| "too many selected rows")?;
    let mut business = 0;
    let mut blocked = 0;
    for row in rows {
        // A0O 0000..001a and 006e..0092. These skips still count in total.
        if row.kind == 22 || !row.user {
            continue;
        }
        let Some(contact) = row.contact else {
            return Ok(None);
        };
        if matches!(contact, Contact::Missing) {
            continue;
        }
        // Business and blocked counts take precedence over the unsaved return.
        match row.business {
            None => return Ok(None),
            Some(true) => {
                business += 1;
                continue;
            }
            Some(false) => {}
        }
        match super::blocked(
            &key.blocked,
            key.blocklist_pn_lookup_enabled,
            row.id,
            Some(row.kind),
            row.phone.as_ref(),
        ) {
            None => return Ok(None),
            Some(true) => {
                blocked += 1;
                continue;
            }
            Some(false) => {}
        }
        // A0O 004a..008c and 012c. With A02 absent, LX/192.A01 reduces
        // to LX/11T.A13. The legacy branch requires A02 itself.
        if matches!(contact, Contact::AddressBook)
            || (key.allowlist_fixes_enabled && matches!(contact, Contact::Alternate))
        {
            // LX/0y2.A02 returns the original selected handle on the first hit.
            return Ok(Some((Lookup::Found, Some(row.id))));
        }
    }
    Ok(Some((
        Lookup::Exhausted {
            total,
            business,
            blocked,
        },
        None,
    )))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn key() -> Key {
        Key {
            audiences: vec![],
            account: None,
            blocked: [2].into(),
            blocklist_pn_lookup_enabled: false,
            allowlist_fixes_enabled: false,
            lid_and_orion_inclusion_enabled: false,
        }
    }
    fn row(id: u32, contact: Contact) -> Row {
        Row {
            id,
            kind: 1,
            user: true,
            contact: Some(contact),
            business: Some(false),
            phone: None,
        }
    }
    #[test]
    fn alternate_requires_fixes() -> Result<(), &'static str> {
        let unit = Unit {
            mode: 1,
            selected: [1].into(),
            custom_list: None,
        };
        let rows = [row(1, Contact::Alternate)];
        let mut k = key();
        assert!(matches!(
            summarize(&rows, &unit, &k)?,
            Some(Lookup::Exhausted { total: 1, .. })
        ));
        k.allowlist_fixes_enabled = true;
        assert!(matches!(summarize(&rows, &unit, &k)?, Some(Lookup::Found)));
        assert!(summarize(&[], &unit, &k).is_err());
        Ok(())
    }
    #[test]
    fn duplicate_rows_and_skips_count_before_filtering() -> Result<(), &'static str> {
        let unit = Unit {
            mode: 4,
            selected: [1, 2, 3].into(),
            custom_list: Some(7),
        };
        let rows = [
            Row {
                kind: 22,
                ..row(1, Contact::AddressBook)
            },
            row(2, Contact::Unsaved),
            row(2, Contact::Unsaved),
            Row {
                business: Some(true),
                ..row(3, Contact::Unsaved)
            },
        ];
        assert!(matches!(
            summarize(&rows, &unit, &key())?,
            Some(Lookup::Exhausted {
                total: 4,
                business: 1,
                blocked: 2
            })
        ));
        Ok(())
    }
}
