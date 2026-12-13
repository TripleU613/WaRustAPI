//! Android 2.26.43.72 HwZ.onDailyCron, applied to a local snapshot.
use super::Row;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Refresh {
    check_ms: i64,
    #[serde(default)]
    last_fetch_ms: i64,
    interval_days: i32,
    write_ms: i64,
    cleanup_ms: i64,
    batches: Vec<Batch>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Batch {
    ordinal: i32,
    entries: Vec<(Option<i64>, i32)>,
}

impl Refresh {
    pub(super) fn apply(self, rows: &mut Vec<Row>, aliases: &[(i64, i64)], retention_days: i32) {
        // HwZ 0040–007a and 1Xl.A0D: missing time defaults to zero.
        // The property 27338 interval includes equality. An empty outer
        // list at 00c4 exits before stale-row cleanup.
        if self.check_ms.wrapping_sub(self.last_fetch_ms)
            < i64::from(self.interval_days) * 86_400_000
            || self.batches.is_empty()
        {
            return;
        }
        let mut indices = HashMap::new();
        let mut ordered: Vec<(i64, Vec<(i32, i32)>)> = Vec::new();
        for batch in self.batches {
            // HwZ 00f0–016e maps GhL ordinals to Gfk codes. Count every
            // entry, including repeats, before upserting the final values.
            let kind = match batch.ordinal {
                4 => 0,
                8 => 1,
                _ => continue,
            };
            for (user, value) in batch.entries {
                let Some(user) = user else { continue };
                let index = *indices.entry(user).or_insert_with(|| {
                    ordered.push((user, Vec::new()));
                    ordered.len() - 1
                });
                ordered[index].1.push((kind, value));
            }
        }
        // 0170–018e: ICF case 42 compares second list size with first.
        // Preserve first encounter order for equal counts in the linked map.
        ordered.sort_by_key(|(_, signals)| std::cmp::Reverse(signals.len()));
        let aliases: HashMap<_, _> = aliases.iter().copied().collect();
        let mut updates = HashMap::new();
        for (user, signals) in ordered.into_iter().take(50) {
            let chat = aliases.get(&user).copied().unwrap_or(user);
            for (kind, value) in signals {
                updates.insert((chat, kind), value as f32);
            }
        }
        // 02f4–037a upserts by chat and signal type. 03c8–0418 then
        // deletes older rows using a separate reading of the clock.
        let cutoff = self
            .cleanup_ms
            .wrapping_sub(i64::from(retention_days) * 86_400_000);
        rows.retain(|row| {
            row.update_ts >= cutoff
                && !row
                    .chat
                    .is_some_and(|chat| updates.contains_key(&(chat, row.signal_type)))
        });
        if self.write_ms >= cutoff {
            rows.extend(updates.into_iter().map(|((chat, signal_type), value)| Row {
                chat: Some(chat),
                signal_type,
                value,
                update_ts: self.write_ms,
            }));
        }
    }
}
