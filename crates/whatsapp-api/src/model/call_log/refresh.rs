//! Offline call-history list publication, Android 2.26.43.72.
use std::sync::{Arc, RwLock};

/// `LX/Evb.<init>` stores and `equals` compares ordered A00 entries and A01 together.
/// T represents one rendered list entry, with equality supplied by the caller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallListSnapshot<T> {
    /// A00 in display order.
    pub entries: Vec<T>,
    /// Evb.A01, named collapseExtraCallLogs in Evb.toString.
    pub collapse_extra_call_logs: bool,
}

/// Apply CallLogActivityViewModel.A0H to a shared local display snapshot.
/// The transform runs outside the lock and may run again on newer entries.
/// Keep it free of side effects. Returns the snapshot accepted at publication.
pub fn refresh_call_list<T: Eq>(
    current: &RwLock<Arc<CallListSnapshot<T>>>,
    mut transform: impl FnMut(&[T]) -> Vec<T>,
) -> Arc<CallListSnapshot<T>> {
    loop {
        let before = Arc::clone(&current.read().unwrap_or_else(|e| e.into_inner()));
        let next = Arc::new(CallListSnapshot {
            entries: transform(&before.entries),
            collapse_extra_call_logs: before.collapse_extra_call_logs,
        });
        // A0H 0038..0044 retries AHp failures from getValue. Compare outside
        // the lock so caller-provided equality cannot block another publisher.
        let unchanged = before == next;
        let mut slot = current.write().unwrap_or_else(|e| e.into_inner());
        if Arc::ptr_eq(&slot, &before) {
            if !unchanged {
                *slot = Arc::clone(&next);
            }
            return Arc::clone(&slot);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(entries: Vec<u32>, collapse_extra_call_logs: bool) -> Arc<CallListSnapshot<u32>> {
        Arc::new(CallListSnapshot {
            entries,
            collapse_extra_call_logs,
        })
    }

    #[test]
    fn concurrent_removal_and_flag_change_survive_refresh() {
        let state = RwLock::new(snapshot(vec![1, 2], false));
        let mut attempts = 0;
        let result = refresh_call_list(&state, |entries| {
            attempts += 1;
            if attempts == 1 {
                *state.write().unwrap() = snapshot(vec![2, 3], true);
            }
            entries.iter().copied().filter(|v| *v != 2).collect()
        });
        assert_eq!(attempts, 2);
        assert_eq!(result, snapshot(vec![3], true));
        assert!(Arc::ptr_eq(&result, &state.read().unwrap()));
    }

    #[test]
    fn unchanged_entries_retry_on_flag_only_race() {
        let state = RwLock::new(snapshot(vec![1], false));
        let latest = snapshot(vec![1], true);
        let mut attempts = 0;
        let result = refresh_call_list(&state, |entries| {
            attempts += 1;
            if attempts == 1 {
                *state.write().unwrap() = latest.clone();
            }
            entries.to_vec()
        });
        assert_eq!(attempts, 2);
        assert!(Arc::ptr_eq(&result, &latest));
    }

    #[test]
    fn reorder_and_empty_keep_the_display_flag() {
        for flag in [true, false] {
            let state = RwLock::new(snapshot(vec![1, 2, 1, 3], flag));
            assert_eq!(
                refresh_call_list(&state, |v| v.iter().rev().copied().collect()),
                snapshot(vec![3, 1, 2, 1], flag)
            );
            assert_eq!(
                refresh_call_list(&state, |_| vec![]),
                snapshot(vec![], flag)
            );
        }
    }
}
