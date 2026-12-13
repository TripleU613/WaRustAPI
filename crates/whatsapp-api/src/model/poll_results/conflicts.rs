//! Android 2.26.43.72 FZp.CwC and A01. One poll's local insertion decision.
use super::PollAddition;

/// Android F1C.A02 distinguishes originals from pending and timestamped additions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PollOptionSource {
    /// Both A07 and A06 absent.
    Original,
    /// A07 present, no resolved A06 yet.
    Pending,
    /// A06, the addition time in milliseconds.
    Added(i64),
}

/// One existing persisted option in the same poll as the incoming proposal.
#[derive(Clone, Copy)]
pub struct PollOptionRow<'a> {
    /// F1C.A04.
    pub name: Option<&'a str>,
    /// F1C.A08, used only without a nonblank label.
    pub hash: Option<&'a str>,
    /// Original or added option state.
    pub source: PollOptionSource,
    /// Child message ID looked up through F1C.A05. May be missing.
    pub stanza_id: Option<&'a str>,
}
impl std::fmt::Debug for PollOptionRow<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollOptionRow([redacted])")
    }
}

/// Decision before storage and notification. Indexes refer to the input rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PollOptionDecision {
    /// No resolved proposal time.
    Deferred,
    /// A new option fits.
    Insert,
    /// The first matching option wins.
    Duplicate,
    /// The proposal wins the duplicate comparison.
    ReplaceDuplicate(usize),
    /// No available slot or no safe displacement.
    Capacity,
    /// The proposal wins the capacity comparison.
    Displace(usize),
}

#[derive(PartialEq, Eq)]
pub(super) enum Key<'a> {
    Name(&'a str),
    Hash(&'a str),
}

// Shm.A00 uses separate key classes. 2LC.A0z delegates to Kotlin 0Cf.A0R.
pub(super) fn key<'a>(name: Option<&'a str>, hash: Option<&'a str>) -> Option<Key<'a>> {
    let label = name.unwrap_or_default().trim_matches(|c: char| {
        (c.is_whitespace() && c != '\u{85}') || ('\u{1c}'..='\u{1f}').contains(&c)
    });
    if label.is_empty() {
        hash.filter(|s| !s.is_empty()).map(Key::Hash)
    } else {
        Some(Key::Name(label))
    }
}

impl PollAddition {
    /// Effective count for Android property 0x580. Negative limits leave no slots.
    pub fn option_limit(property: Option<i32>) -> usize {
        // 2.26.43.72 08Y.A0Q 12d2..12f0 defaults to 12. Etx.A03 via
        // Fg4.invoke case 48, 01d6..01ec caps the property at 12.
        property.unwrap_or(12).clamp(0, 12) as usize
    }

    /// Resolve a proposal against supplied rows in persisted order. Supply the
    /// actual option limit, resolved child time and original stanza ID.
    /// This decision alone does not mutate ballots or prove a write succeeded.
    pub fn resolve_option(
        &self,
        rows: &[PollOptionRow<'_>],
        limit: usize,
        time_ms: Option<i64>,
        stanza_id: Option<&str>,
    ) -> PollOptionDecision {
        decide(
            rows,
            limit.min(12),
            key(Some(&self.name), self.hash.as_deref()),
            time_ms,
            stanza_id,
        )
    }
}

fn decide(
    rows: &[PollOptionRow<'_>],
    limit: usize,
    incoming: Option<Key<'_>>,
    time: Option<i64>,
    id: Option<&str>,
) -> PollOptionDecision {
    use PollOptionDecision::*;
    use PollOptionSource::*;
    let Some(time) = time else {
        return Deferred;
    };
    // Edp.A00 and A01 use the same eligibility filter. Original labels win;
    // CwC 0212..0258 replaces an added duplicate only for an earlier time.
    let eligible = rows.iter().enumerate().filter(|(_, r)| r.source != Pending);
    let mut count = 0;
    let mut latest = None;
    for (i, row) in eligible.clone() {
        if incoming.is_some() && key(row.name, row.hash) == incoming {
            return match row.source {
                Added(t) if time < t => ReplaceDuplicate(i),
                _ => Duplicate,
            };
        }
        count += 1;
        if let Added(t) = row.source {
            latest = Some(latest.map_or(t, |n: i64| n.max(t)));
        }
    }
    if count < limit {
        return Insert;
    }
    let Some(last) = latest else {
        return Capacity;
    };
    if count > limit || time > last {
        return Capacity;
    }
    // FZp.A01 01a4..01d4 can displace a sole latest row without its ID.
    let mut tied = eligible.filter(|(_, r)| r.source == Added(last)).peekable();
    let Some((first, row)) = tied.next() else {
        return Capacity;
    };
    if time < last && tied.peek().is_none() {
        return Displace(first);
    }
    // 0202..02bc rejects incomplete ties. Java compares UTF-16 code units
    // and keeps the first row on equality, unlike Iterator::max_by.
    let Some(mut highest) = row.stanza_id else {
        return Capacity;
    };
    let mut loser = first;
    for (i, row) in tied {
        let Some(other) = row.stanza_id else {
            return Capacity;
        };
        if highest.encode_utf16().lt(other.encode_utf16()) {
            highest = other;
            loser = i;
        }
    }
    if time == last && !id.is_some_and(|s| s.encode_utf16().lt(highest.encode_utf16())) {
        return Capacity;
    }
    Displace(loser)
}

#[cfg(test)]
mod tests {
    use super::{PollOptionDecision::*, PollOptionSource::*, *};
    fn row<'a>(name: &'a str, source: PollOptionSource, id: Option<&'a str>) -> PollOptionRow<'a> {
        PollOptionRow {
            name: Some(name),
            hash: None,
            source,
            stanza_id: id,
        }
    }
    #[test]
    fn original_and_resolved_duplicates_precede_capacity() {
        let rows = [
            row("A", Original, None),
            row("B", Pending, None),
            row(" B ", Added(5), None),
        ];
        let check = |name, t| decide(&rows, 2, key(Some(name), None), t, None);
        assert_eq!(check("A", None), Deferred);
        assert_eq!(check(" A ", Some(1)), Duplicate);
        assert_eq!(check("\u{1c}B\u{a0}", Some(4)), ReplaceDuplicate(2));
        assert_eq!(check("B", Some(5)), Duplicate);
        assert_eq!(check("B", Some(6)), Duplicate);
        assert_eq!(check("b", Some(4)), Displace(2));
        assert_eq!(decide(&rows[..2], 2, None, Some(1), None), Insert);
        assert_eq!(decide(&rows[..1], 1, None, Some(1), None), Capacity);
        assert_eq!(decide(&rows, 1, None, Some(1), None), Capacity);
    }
    #[test]
    fn capacity_uses_latest_then_java_string_order() {
        let mut rows = [
            row("a", Added(2), None),
            row("b", Added(3), Some("😀")),
            row("c", Added(3), Some("\u{e000}")),
        ];
        let check = |r: &[PollOptionRow<'_>], t, id| decide(r, 3, None, Some(t), id);
        assert_eq!(check(&rows, 3, Some("😀")), Displace(2));
        assert_eq!(check(&rows, 3, Some("\u{e000}")), Capacity);
        assert_eq!(check(&rows, 3, None), Capacity);
        assert_eq!(check(&rows, 4, Some("A")), Capacity);
        assert_eq!(check(&rows, 1, None), Displace(2));
        rows[2].stanza_id = Some("😀");
        assert_eq!(check(&rows, 1, None), Displace(1));
        rows[2].stanza_id = None;
        assert_eq!(check(&rows, 1, None), Capacity);
    }
    #[test]
    fn blank_names_fall_back_to_distinct_hash_keys() {
        let rows = [PollOptionRow {
            name: None,
            hash: Some("X"),
            source: Original,
            stanza_id: None,
        }];
        assert_eq!(
            decide(&rows, 2, key(Some(" "), Some("X")), Some(1), None),
            Duplicate
        );
        assert_eq!(
            decide(&rows, 2, key(Some("X"), Some("X")), Some(1), None),
            Insert
        );
        assert_eq!(format!("{:?}", rows[0]), "PollOptionRow([redacted])");
    }
}
