//! Android 2.26.43.72 DmR.A08 and FDM.A0A. Ordinals stand for participant keys.
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Ownership and auxiliary membership at a grid rebuild.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Snapshot {
    /// Keys satisfying FDM.A04, including aliases of the local user.
    pub local: BTreeSet<u32>,
    /// Whether A0K is present.
    pub preview: bool,
    /// Non-null entries of FDM.A0A.
    pub peers: BTreeSet<u32>,
    /// DmR.A0N on entry.
    pub previous_aux: BTreeSet<u32>,
    /// Replacement membership in register v23.
    pub current_aux: BTreeSet<u32>,
}

/// Effects after both loops. Sets use canonical order, independent of Java iteration.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct Cleanup {
    /// Second-pass calls including repeats and missing ports.
    pub auxiliary_calls: Vec<u32>,
    /// Whether the local preview was released.
    pub preview_released: bool,
    /// Whether the preview remains.
    pub preview: bool,
    /// Remote ports released across both passes.
    pub released: BTreeSet<u32>,
    /// Remaining remote ports.
    pub peers: BTreeSet<u32>,
    /// Replacement A0N.
    pub auxiliary: BTreeSet<u32>,
}

impl Snapshot {
    pub(super) fn cleanup(&self, first: &[u32]) -> Cleanup {
        // DmR.A08 15ae..15ee does not repeat the El0 exclusions.
        let auxiliary_calls: Vec<_> = self
            .previous_aux
            .difference(&self.current_aux)
            .copied()
            .collect();
        let mut peers = self.peers.clone();
        let mut preview = self.preview;
        let mut released = BTreeSet::new();
        for key in first.iter().chain(&auxiliary_calls) {
            // FDM.A0A 0010..0028 returns even when A0K was already null.
            if self.local.contains(key) {
                preview = false;
            } else if peers.remove(key) {
                // 002a..006a releases only an existing entry.
                released.insert(*key);
            }
        }
        Cleanup {
            auxiliary_calls,
            preview_released: self.preview && !preview,
            preview,
            released,
            peers,
            auxiliary: self.current_aux.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlapping_passes_preserve_local_map_entries_and_retained_members() {
        let snapshot = Snapshot {
            local: [1, 2].into(),
            preview: true,
            peers: [1, 2, 3, 4, 5].into(),
            previous_aux: [2, 3, 4, 5, 6].into(),
            current_aux: [5, 7].into(),
        };
        let result = snapshot.cleanup(&[1, 3]);
        assert_eq!(result.auxiliary_calls, [2, 3, 4, 6]);
        assert_eq!(result.released, [3, 4].into());
        assert_eq!(result.peers, [1, 2, 5].into());
        assert!(result.preview_released && !result.preview);
        assert_eq!(result.auxiliary, [5, 7].into());
    }
}
