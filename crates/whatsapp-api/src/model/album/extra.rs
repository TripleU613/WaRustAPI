//! Android 2.26.43.72 tee_chat_request_table.extra_data, scoped to supplied rows.
use prost::encoding::{DecodeContext, WireType, decode_key, decode_varint, skip_field};
use std::collections::BTreeMap;

/// DbW.dynamicMethod 0036..004e. Absent booleans read as false.
#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct TeeAlbumFlags {
    /// Field 1, wasAlbumItemSentToTee_.
    pub item_sent: Option<bool>,
    /// Field 2, albumCompositionClosed_.
    pub closed: Option<bool>,
}

impl TeeAlbumFlags {
    /// EJp.A00 treats malformed extra_data as missing.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        Self::parse(bytes, None)
    }

    fn parse(mut bytes: &[u8], mut unknown: Option<&mut Vec<u8>>) -> Option<Self> {
        let mut flags = Self::default();
        while !bytes.is_empty() {
            let before = bytes;
            let (tag, wire) = decode_key(&mut bytes).ok()?;
            if wire == WireType::Varint && matches!(tag, 1 | 2) {
                let value = Some(decode_varint(&mut bytes).ok()? != 0);
                if tag == 1 {
                    flags.item_sent = value;
                } else {
                    flags.closed = value;
                }
            } else {
                skip_field(wire, tag, &mut bytes, DecodeContext::default()).ok()?;
                if let Some(out) = unknown.as_mut() {
                    out.extend_from_slice(&before[..before.len() - bytes.len()]);
                }
            }
        }
        Some(flags)
    }
}

/// Ezn.A04 operations on an existing request. Use only the current album's IDs.
#[derive(Clone, Copy)]
pub enum TeeAlbumUpdate<'a> {
    /// Mark the album composition closed.
    Close,
    /// Attempt to mark one item after checking its peers.
    Claim(&'a [i64]),
}

impl std::fmt::Debug for TeeAlbumUpdate<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Close => "Close",
            Self::Claim(_) => "Claim([redacted])",
        })
    }
}

/// Local result. No network or database work is implied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeeAlbumResult {
    /// New value for the cache after updating an existing row.
    Updated(TeeAlbumFlags),
    /// The target does not exist.
    Missing,
    /// No album member IDs supplied.
    Empty,
    /// The sibling list exceeded the native query bound.
    TooManyPeers,
    /// A different member already holds the marker.
    AlreadyClaimed,
}

// FXj.A01 001c..0024 rejects counts >= 976.
const PEER_LIMIT: usize = 0x3d0;

impl TeeAlbumUpdate<'_> {
    /// Apply one operation exclusively to the supplied message_row_id to
    /// extra_data map. None represents SQL NULL. Only Updated replaces a row.
    pub fn apply(self, rows: &mut BTreeMap<i64, Option<Vec<u8>>>, target: i64) -> TeeAlbumResult {
        use TeeAlbumResult::*;
        if let Self::Claim(ids) = self {
            if ids.is_empty() {
                return Empty;
            }
            // Ezn.A04 1710..174c excludes every occurrence of this row.
            // FXj.A01 0000..0024 accepts empty peers or fewer than 0x3d0.
            let peers = ids.iter().filter(|&&id| id != target);
            if peers.clone().count() >= PEER_LIMIT {
                return TooManyPeers;
            }
            if peers
                .filter_map(|id| rows.get(id)?.as_deref())
                .filter_map(TeeAlbumFlags::decode)
                .any(|f| f.item_sent == Some(true))
            {
                return AlreadyClaimed;
            }
        }
        let Some(blob) = rows.get_mut(&target) else {
            return Missing;
        };
        let mut unknown = Vec::new();
        let mut flags = blob
            .as_deref()
            .and_then(|b| TeeAlbumFlags::parse(b, Some(&mut unknown)))
            .unwrap_or_else(|| {
                unknown.clear();
                TeeAlbumFlags::default()
            });
        // FgC.invoke 0132..017e sets a single presence bit and value.
        match self {
            Self::Close => flags.closed = Some(true),
            Self::Claim(_) => flags.item_sent = Some(true),
        }
        let mut encoded = Vec::new();
        for (tag, value) in [(1, flags.item_sent), (2, flags.closed)] {
            if let Some(v) = value {
                prost::encoding::bool::encode(tag, &v, &mut encoded);
            }
        }
        encoded.extend(unknown);
        *blob = Some(encoded);
        Updated(flags)
    }
}

/// Ezn.A04 preflight after the parent and its TEE request have been resolved.
#[derive(Debug)]
pub enum TeeAlbumSelection {
    /// The full list exceeded the native query limit.
    TooManyRows,
    /// Another member was already selected.
    OtherMember,
    /// No existing marker. Evaluate composition before claiming this candidate.
    CheckComposition(TeeAlbumCandidate),
    /// The current item was selected earlier. Android skips composition.
    CurrentMember(TeeAlbumCandidate),
}

/// Snapshot of the parent and both lists, retained across the second lookup.
pub struct TeeAlbumCandidate {
    current: i64,
    ids: Vec<i64>,
}

impl std::fmt::Debug for TeeAlbumCandidate {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TeeAlbumCandidate([redacted])")
    }
}

impl TeeAlbumCandidate {
    /// Recheck the original peers against fresh rows after local preparation.
    pub fn claim(&self, rows: &mut BTreeMap<i64, Option<Vec<u8>>>) -> TeeAlbumResult {
        TeeAlbumUpdate::Claim(&self.ids).apply(rows, self.current)
    }
}

impl super::AlbumState {
    /// Supply the current message row and request rows in database cursor order.
    /// Missing SQL blobs may be omitted. Only rows in this snapshot participate.
    pub fn tee_selection<'a>(
        &self,
        parent: i64,
        current: i64,
        rows: impl IntoIterator<Item = (i64, &'a [u8])>,
    ) -> TeeAlbumSelection {
        use TeeAlbumSelection::*;
        // Ezn.A04 12b4..12fe, 2L7.A1M, 07Z.A15 and DBh.A1O.
        // Bound allocation even when callers pass oversized local histories.
        let ids: Vec<_> = std::iter::once(parent)
            .chain(
                self.loaded
                    .as_deref()
                    .unwrap_or_default()
                    .iter()
                    .chain(&self.revoked)
                    .map(|r| r.row_id),
            )
            .take(PEER_LIMIT)
            .collect();
        if ids.len() == PEER_LIMIT {
            return TooManyRows;
        }
        // FXj.A01 009a..00c2 uses the first matching cursor row. Count
        // duplicate IDs above before applying SQL IN membership here.
        let members: std::collections::HashSet<_> = ids.iter().copied().collect();
        let winner = rows.into_iter().find(|(id, blob)| {
            members.contains(id)
                && TeeAlbumFlags::decode(blob).is_some_and(|f| f.item_sent == Some(true))
        });
        let candidate = TeeAlbumCandidate { current, ids };
        // Ezn.A04 137e..139a compares with the original 18U.A0k.
        match winner {
            Some((id, _)) if id == current => CurrentMember(candidate),
            Some(_) => OtherMember,
            None => CheckComposition(candidate),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{TeeAlbumResult::*, TeeAlbumUpdate::*, *};
    #[test]
    fn selection_uses_cursor_order_and_rechecks_snapshot_before_claim() {
        use super::TeeAlbumSelection::*;
        use crate::model::album::{AlbumRow, AlbumState};
        let mut state = AlbumState::default();
        state.insert(
            AlbumRow {
                row_id: 5,
                sort_id: 99,
            },
            1,
            true,
        );
        state.append_revoked(AlbumRow {
            row_id: 6,
            sort_id: 0,
        });
        let mark = &[8u8, 1][..];
        let CheckComposition(plan) =
            state.tee_selection(4, 5, [(99, mark), (6, &[8][..]), (4, &[16, 1][..])])
        else {
            panic!()
        };
        assert_eq!(plan.ids, [4, 5, 6]);
        assert_eq!(format!("{plan:?}"), "TeeAlbumCandidate([redacted])");
        assert!(matches!(
            state.tee_selection(4, 5, [(4, mark), (5, mark)]),
            OtherMember
        ));
        assert!(matches!(
            state.tee_selection(4, 5, [(6, mark)]),
            OtherMember
        ));
        assert!(matches!(
            state.tee_selection(4, 5, [(5, mark), (4, mark)]),
            CurrentMember(_)
        ));
        state.revoked.clear();
        let mut rows = BTreeMap::from([(5, None), (6, Some(mark.to_vec()))]);
        assert_eq!(plan.claim(&mut rows), AlreadyClaimed);
        assert_eq!(rows[&5], None);
        rows.remove(&6);
        assert!(matches!(plan.claim(&mut rows), Updated(_)));
        assert_eq!(rows[&5], Some(vec![8, 1]));
    }

    #[test]
    fn selection_counts_parent_and_duplicate_current_rows_before_filtering() {
        use super::TeeAlbumSelection::*;
        use crate::model::album::{AlbumRow, AlbumState};
        let row = AlbumRow {
            row_id: 1,
            sort_id: 2,
        };
        let mut state = AlbumState {
            revoked: vec![row; 974],
            ..Default::default()
        };
        assert!(matches!(state.tee_selection(1, 1, []), CheckComposition(_)));
        state.append_revoked(row);
        assert!(matches!(state.tee_selection(1, 1, []), TooManyRows));
    }

    #[test]
    fn closure_preserves_unknown_fields_and_explicit_false() {
        let mut rows = BTreeMap::from([(1, Some(vec![8, 1, 8, 0, 26, 2, 8, 0, 18, 0, 16, 0]))]);
        let before = rows.clone();
        assert_eq!(Close.apply(&mut rows, 2), Missing);
        assert_eq!(before, rows);
        let closed = Updated(TeeAlbumFlags {
            closed: Some(true),
            item_sent: Some(false),
        });
        assert_eq!(Close.apply(&mut rows, 1), closed);
        assert_eq!(Close.apply(&mut rows, 1), closed);
        assert_eq!(rows[&1], Some(vec![8, 0, 16, 1, 26, 2, 8, 0, 18, 0]));
        assert_eq!(TeeAlbumFlags::decode(&[8, 1, 16]), None);
        rows.insert(1, Some(vec![24, 1, 16]));
        Close.apply(&mut rows, 1);
        assert_eq!(rows[&1], Some(vec![16, 1]));
    }
    #[test]
    fn claim_excludes_self_and_rejects_sibling_without_writing() {
        let mut rows = BTreeMap::from([(1, Some(vec![16, 1])), (2, None)]);
        assert_eq!(format!("{:?}", Claim(&[123456])), "Claim([redacted])");
        let claim = Claim(&[1, 2, 1]);
        let won = Updated(TeeAlbumFlags {
            item_sent: Some(true),
            closed: Some(true),
        });
        assert_eq!(claim.apply(&mut rows, 1), won);
        assert_eq!(claim.apply(&mut rows, 1), won);
        assert_eq!(claim.apply(&mut rows, 2), AlreadyClaimed);
        assert_eq!(rows[&1], Some(vec![8, 1, 16, 1]));
        assert_eq!(rows[&2], None);
    }
    #[test]
    fn query_limit_applies_after_filtering_without_deduplication() {
        let mut rows = BTreeMap::from([(1, None)]);
        assert_eq!(Claim(&[]).apply(&mut rows, 1), Empty);
        let mut ids = [2; 976];
        assert_eq!(Claim(&ids).apply(&mut rows, 1), TooManyPeers);
        assert_eq!(rows[&1], None);
        ids[0] = 1;
        assert!(matches!(Claim(&ids).apply(&mut rows, 1), Updated(_)));
        assert_eq!(rows[&1], Some(vec![8, 1]));
    }
}
