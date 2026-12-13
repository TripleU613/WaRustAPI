//! Android 2.26.43.72 newsletter membership and local deletion transitions.
/// Android 7g4 newsletter roles.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NewsletterRole {
    /// 7g4.A03.
    Guest,
    /// 7g4.A05.
    Subscribed,
    /// 7g4.A02.
    Admin,
    /// 7g4.A04.
    Owner,
}

/// Fields read by 7KM.A0t on the chat's NewsletterInfo.
#[derive(Clone, Copy)]
pub struct NewsletterViewer {
    /// 7KM.A05.
    pub role: NewsletterRole,
    /// 7KM.A0Q, the deleted column. Kept for source compatibility.
    pub a0q: bool,
}

impl std::fmt::Debug for NewsletterViewer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("NewsletterViewer([redacted])")
    }
}

/// Requested local system-message work. No database changes are made.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum NewsletterMarker {
    /// The latest marker already matches, or there was no deletion to clear.
    Unchanged,
    /// 7wL.A00 requests a system message with action 133.
    InsertDeletion,
    /// 821.A01 searches for the first matching action 133.
    RemoveDeletion,
}

impl NewsletterViewer {
    /// Decode the pair written by 0jA.A0O. Reject noncanonical values.
    pub fn from_columns(membership: i32, deleted: i32) -> Option<Self> {
        use NewsletterRole::*;
        // 7g4.<clinit> passes the stored value to 7g4.<init>.
        let role = match membership {
            0 => Guest,
            1 => Subscribed,
            2 => Admin,
            3 => Owner,
            _ => return None,
        };
        // 7jv.A00 writes exactly 0 or 1.
        let a0q = match deleted {
            0 => false,
            1 => true,
            _ => return None,
        };
        Some(Self { role, a0q })
    }

    /// Return (membership, deleted) for the local projection.
    pub fn columns(self) -> (i32, i32) {
        use NewsletterRole::*;
        let membership = match self.role {
            Guest => 0,
            Subscribed => 1,
            Admin => 2,
            Owner => 3,
        };
        (membership, i32::from(self.a0q))
    }

    /// 7KM.A0t branches from byte 0004 to 0020 on deletion.
    pub fn is_active_manager(self) -> bool {
        !self.a0q && matches!(self.role, NewsletterRole::Admin | NewsletterRole::Owner)
    }

    /// Project 7wL.A00 on an existing NewsletterInfo. Supply the latest
    /// system action, or None when the latest message is not a system row.
    pub fn mark_deleted(&mut self, latest_action: Option<i32>) -> NewsletterMarker {
        // 7KM.A0x and A0s exclude already-deleted entries.
        if self.is_active_manager() {
            self.role = if self.role == NewsletterRole::Owner {
                NewsletterRole::Guest
            } else {
                NewsletterRole::Subscribed
            };
        }
        self.a0q = true;
        // 7wL.A00 014a..0190 compares against 0x85 before inserting.
        if latest_action == Some(133) {
            NewsletterMarker::Unchanged
        } else {
            NewsletterMarker::InsertDeletion
        }
    }

    /// Project the 7KM.A01 refresh step without granting a previous role.
    pub fn clear_deleted(&mut self) -> NewsletterMarker {
        if std::mem::take(&mut self.a0q) {
            NewsletterMarker::RemoveDeletion
        } else {
            NewsletterMarker::Unchanged
        }
    }
}

#[test]
fn newsletter_columns_and_deletion_transitions() {
    use NewsletterMarker::*;
    for (before, after) in [(0, 0), (1, 1), (2, 1), (3, 0)] {
        let mut viewer = NewsletterViewer::from_columns(before, 0).unwrap();
        assert_eq!(viewer.columns(), (before, 0));
        assert_eq!(viewer.is_active_manager(), before >= 2);
        assert_eq!(viewer.clear_deleted(), Unchanged);
        assert_eq!(viewer.mark_deleted(None), InsertDeletion);
        assert_eq!(viewer.columns(), (after, 1));
        assert!(!viewer.is_active_manager());
        assert_eq!(viewer.mark_deleted(Some(133)), Unchanged);
        assert_eq!(viewer.mark_deleted(Some(134)), InsertDeletion);
        assert_eq!(viewer.clear_deleted(), RemoveDeletion);
        assert_eq!(viewer.columns(), (after, 0));
        assert_eq!(viewer.clear_deleted(), Unchanged);
        let mut stale = NewsletterViewer::from_columns(before, 1).unwrap();
        assert!(!stale.is_active_manager());
        assert_eq!(stale.mark_deleted(Some(133)), Unchanged);
        assert_eq!(stale.columns(), (before, 1));
    }
    for (role, deleted) in [(-1, 0), (4, 1), (1, -1), (0, 2)] {
        assert!(NewsletterViewer::from_columns(role, deleted).is_none());
    }
}
