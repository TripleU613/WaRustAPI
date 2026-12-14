//! Android 2.26.43.72 LX/8ih.invokeSuspend case 13, after the early job starts.

use super::{Contact, Evidence, Flag, Key, Probe, Witness, fresh::selected};

/// One expanded audience with original row order and posting-time observations.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Audience {
    /// A02 scans this list in order.
    pub rows: Vec<selected::Row>,
    /// Posting observations for the first qualifying row.
    pub check: Option<Check>,
}

/// Revalidation samples for the derived witness.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// Must match the selected handle returned by A02.
    pub selected: u32,
    /// First contact state, or an observed miss.
    pub resolved: Option<Contact>,
    /// Second contact state, or an observed miss.
    pub current: Option<Contact>,
}

/// Inputs from a completed early validation job, before posting.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Early {
    /// Key when validation began.
    pub initial: Key,
    /// Key when validation ended.
    pub rechecked: Option<Key>,
    /// Positional samples in expanded key order.
    pub units: Vec<Audience>,
}

/// Result of evidence production, independent of subsequent reuse.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Preparation {
    /// Initial key did not meet worker prerequisites.
    Ineligible,
    /// The second key differed from the first.
    InputsChanged,
    /// At least one unit lacked a valid witness.
    NoEvidence,
    /// The complete evidence is available to the posting probe.
    Prepared,
}

impl Early {
    /// Derive a single slot for the supplied posting probe. Assumes the coordinator
    /// retained and transferred the job result. No contact handles are emitted.
    pub fn attach(self, probe: &mut Probe, flags: &[Flag]) -> Result<Preparation, &'static str> {
        if probe.evidence.is_some() {
            return Err("early and explicit evidence cannot be combined");
        }
        let key = self.initial;
        // LX/8ih 155c..1670 tests the flattened collection, then every mode and JID.
        if key.account.is_none()
            || key.audiences.iter().all(|u| u.selected.is_empty())
            || key.audiences.iter().any(|u| !matches!(u.mode, 1 | 4))
        {
            return Ok(Preparation::Ineligible);
        }
        if key.audiences.len() != self.units.len() {
            return Err("early validation requires one sample per audience");
        }
        for (unit, sample) in key.audiences.iter().zip(&self.units) {
            if sample
                .rows
                .iter()
                .map(|r| r.id)
                .collect::<std::collections::BTreeSet<_>>()
                != unit.selected
            {
                return Err("early row handles do not match the audience");
            }
        }
        // LX/0Dn.A0Z tests getType() == 0x12.
        if self
            .units
            .iter()
            .flat_map(|s| &s.rows)
            .any(|row| row.kind != 18)
        {
            return Ok(Preparation::Ineligible);
        }
        if self.rechecked.as_ref().ok_or("missing early key recheck")? != &key {
            return Ok(Preparation::InputsChanged);
        }
        // LX/0y2.A0a emits valid results without witnesses when 878b is off.
        if !flags.contains(&Flag::AudienceValidation) {
            return Ok(Preparation::NoEvidence);
        }
        let mut witnesses = Vec::new();
        for (unit, sample) in key.audiences.iter().zip(self.units) {
            let (_, selected) = selected::scan(&sample.rows, unit, &key)?
                .ok_or("missing early contact observation")?;
            let Some(id) = selected else {
                return Ok(Preparation::NoEvidence);
            };
            witnesses.push((unit.clone(), id, sample.check));
        }
        // LX/8ih 1812..187e requires every result valid and a witness for each.
        let mut checked = Vec::new();
        let mut checking = probe.initial == key;
        for (audience, selected, check) in witnesses {
            let (resolved, current) = if checking {
                let check = check.ok_or("missing posting witness check")?;
                if check.selected != selected {
                    return Err("posting check does not match derived witness");
                }
                (check.resolved, check.current)
            } else {
                (None, None)
            };
            let witness = Witness {
                audience,
                selected,
                resolved,
                current,
            };
            checking &= !witness.contacts_match();
            checked.push(witness);
        }
        probe.evidence = Some(Evidence {
            key,
            witnesses: checked,
        });
        Ok(Preparation::Prepared)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn first_hit_in_each_unit_is_required() -> Result<(), Box<dyn std::error::Error>> {
        let key = json!({"account":8,"blocked":[],"enabled":[],"selection":{"modes":[4,1],"allow":[9,7],"deny":[],"lists":[{"id":2,"selected":true,"members":[5]}]}});
        let row = |id, business| json!({"id":id,"user":true,"kind":18,"contact":"address_book","business":business});
        let contact = json!({"jid":9,"saved":true,"enterprise":false});
        for rejected in [true, false] {
            let mut probe: Probe = serde_json::from_value(json!({"initial":key,"rechecked":key}))?;
            let early: Early = serde_json::from_value(
                json!({"initial":key,"rechecked":key,"units":[
                    {"rows":[row(9,false),row(7,false)],"check":{"selected":9,"resolved":contact,"current":contact}},
                    {"rows":[row(5,rejected)]}
                ]}),
            )?;
            let result = early.attach(&mut probe, &[Flag::AudienceValidation])?;
            assert_eq!(
                result,
                if rejected {
                    Preparation::NoEvidence
                } else {
                    Preparation::Prepared
                }
            );
            assert_eq!(probe.project(&[], None)?.witness, (!rejected).then_some(0));
        }
        Ok(())
    }
}
