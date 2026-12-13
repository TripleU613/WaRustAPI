//! Local newsletter ranking cache from Android 2.26.43.72 Hfj.A0A.
use super::features::FeatureSelection;
use crate::model::jid::{Jid, JidKind, Server};
use serde::Deserialize;
use serde_json::{Number, Value};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot {
    keys: Vec<(i64, String)>,
    newsletter_ranking_features: Option<String>,
    privacy_channels_recommendation_opt_out: bool,
}

/// Resolved channel mapping and cached HKm counters. Debug output excludes addresses.
#[derive(Deserialize)]
#[serde(try_from = "Snapshot")]
pub struct Channels {
    opt_out: bool,
    counts: HashMap<i64, [Option<i32>; 5]>,
}

impl std::fmt::Debug for Channels {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Channels([redacted])")
    }
}

fn newsletter(text: &str) -> Option<Jid> {
    // 1cQ.A01 requires a parsed 1cO. Use the local plain newsletter form.
    let jid = Jid::parse(text).ok()?;
    (jid.kind == JidKind::Plain && jid.server == Server::Newsletter && !jid.user.is_empty())
        .then_some(jid)
}

impl TryFrom<Snapshot> for Channels {
    type Error = &'static str;
    fn try_from(snapshot: Snapshot) -> Result<Self, Self::Error> {
        let mut ids = HashSet::new();
        let mut keys = HashMap::new();
        for (key, text) in snapshot.keys {
            let address = newsletter(&text).ok_or("expected a plain newsletter address")?;
            if !ids.insert(key) || keys.insert(address, key).is_some() {
                return Err("duplicate channel mapping");
            }
        }
        // Hfj.A0A 090a and 0920 replace the entire cache on a parse exception.
        let counts = snapshot
            .newsletter_ranking_features
            .as_deref()
            .and_then(|raw| parse(raw, &keys))
            .unwrap_or_default();
        Ok(Self {
            opt_out: snapshot.privacy_channels_recommendation_opt_out,
            counts,
        })
    }
}

// Android libcore org.json.JSON.toInteger via JSONObject.getInt. Long.intValue
// narrows to the low 32 bits. Decimal strings pass through a double first.
fn integer(value: &Value) -> Option<i32> {
    match value {
        Value::Number(n) => n
            .as_i64()
            .map(|v| v as i32)
            .or_else(|| n.as_f64().map(|v| v as i32)),
        Value::String(s) => s
            .trim_matches(|c: char| c <= ' ')
            .parse::<f64>()
            .ok()
            .map(|v| v as i32),
        _ => None,
    }
}

fn parse(raw: &str, keys: &HashMap<Jid, i64>) -> Option<HashMap<i64, [Option<i32>; 5]>> {
    let rows: Vec<Value> = serde_json::from_str(raw).ok()?;
    let mut counts = HashMap::new();
    for entry in rows {
        let row = entry.as_object()?;
        let Some(address) = row.get("jid").and_then(Value::as_str).and_then(newsletter) else {
            continue;
        };
        // Hfj.A0A 08b4-08fe in HKm constructor order. Hfj.A07 calls
        // getInt only when has() succeeds, including explicit nulls.
        let mut fields = [None; 5];
        for (slot, name) in fields.iter_mut().zip([
            "channelNumGuestOpens28d",
            "channelNumFollow1d",
            "userFollowNum1d",
            "channelNumGuestOpens7d",
            "channelNumFollowerOpens7d",
        ]) {
            if let Some(value) = row.get(name) {
                *slot = Some(integer(value)?);
            }
        }
        // Hfj.A0A filters by requested keys after parsing all valid addresses.
        if let Some(&key) = keys.get(&address) {
            counts.insert(key, fields);
        }
    }
    Some(counts)
}

impl Channels {
    pub(super) fn insert(
        &self,
        values: &mut BTreeMap<String, Number>,
        selection: &FeatureSelection,
        user: i64,
    ) {
        // IDr.invoke 01dc-0218 combines 09S.A1B and property 0x7569.
        if self.opt_out && selection.enabled_properties.contains(&30057) {
            values.retain(|key, _| !super::features::personalised(key));
            return;
        }
        let Some(fields) = self.counts.get(&user) else {
            return;
        };
        // Hdu.A05 057c-05ea reads HKm.A02, A00, A04, A03, A01.
        for (name, count) in [
            "wach_channel_num_guest_opens_28d",
            "wach_channel_num_follow_1d",
            "wach_user_follow_num_1d",
            "wach_channel_num_guest_opens_7d",
            "wach_channel_num_follower_opens_7d",
        ]
        .into_iter()
        .zip(*fields)
        {
            if let Some(n) = count
                && selection.allows(name)
            {
                values.insert(name.into(), n.into());
            }
        }
    }
}
