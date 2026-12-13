//! Offline Android 2.26.43.72 Hfj.A0D cached contact rank lookup.
mod refresh;
use super::features::{ContactRanks, RankKind};
use serde::Deserialize;
use std::collections::HashMap;

type Entries = Vec<(i64, Vec<(RankKind, f32)>)>;

#[derive(Deserialize)]
#[serde(untagged)]
pub(super) enum Source {
    Resolved(Entries),
    Stored(Snapshot),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Snapshot {
    enabled: bool,
    now_ms: i64,
    retention_days: i32,
    #[serde(default)]
    aliases: Vec<(i64, i64)>,
    rows: Vec<Row>,
    refresh: Option<refresh::Refresh>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    chat: Option<i64>,
    signal_type: i32,
    value: f32,
    update_ts: i64,
}

impl TryFrom<Source> for ContactRanks {
    type Error = &'static str;
    fn try_from(source: Source) -> Result<Self, Self::Error> {
        match source {
            Source::Resolved(entries) => Self::try_from(entries),
            Source::Stored(snapshot) => snapshot.read(),
        }
    }
}

impl Snapshot {
    fn read(mut self) -> Result<ContactRanks, &'static str> {
        // Hfj.A0D 0010–0030 reads property 27337 before any database work.
        if !self.enabled {
            return Ok(ContactRanks::default());
        }
        if let Some(refresh) = self.refresh {
            refresh.apply(&mut self.rows, &self.aliases, self.retention_days);
        }
        // 27340 is in days. 2L8.A03 widens to long before multiplying.
        let cutoff = self
            .now_ms
            .wrapping_sub(i64::from(self.retention_days) * 86_400_000);
        let mut by_chat: HashMap<i64, [Option<f32>; 2]> = HashMap::new();
        for row in self.rows {
            // Hfj.A0D 019a–0258 accepts equality and ignores unresolved keys
            // and unknown Gfk codes. Hfj.A0F retains the last of each kind.
            let Some(key) = row.chat else { continue };
            if row.update_ts < cutoff || !matches!(row.signal_type, 0 | 1) {
                continue;
            }
            if !row.value.is_finite() {
                return Err("status ranks must be finite");
            }
            by_chat.entry(key).or_default()[row.signal_type as usize] = Some(row.value);
        }
        // 00d0–00f6 selects at most one caller-resolved alias. Project back
        // from the original map so alias chains cannot remap a second time.
        let mut output = by_chat.clone();
        for (user, chat) in self.aliases {
            if let Some(values) = by_chat.get(&chat) {
                output.insert(user, *values);
            } else {
                output.remove(&user);
            }
        }
        Ok(ContactRanks(output))
    }
}
