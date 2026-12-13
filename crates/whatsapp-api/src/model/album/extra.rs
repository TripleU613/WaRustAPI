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
            if peers.clone().count() >= 0x3d0 {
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

#[cfg(test)]
mod tests {
    use super::{TeeAlbumResult::*, TeeAlbumUpdate::*, *};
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
