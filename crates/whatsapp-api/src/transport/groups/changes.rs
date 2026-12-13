//! Android 2.26.43.72 0w9.A09 first-child settings changes.
use super::{GroupSettings, GrowthLock, HistoryShareMode, Node, Result, Timestamp, settings::body};

/// 0Tp.A08 uses the default only for an absent attribute.
pub(super) fn version(node: &Node, name: &str) -> Option<i64> {
    match node.get_attr(name) {
        None => Some(0),
        Some(value) => value.as_text()?.parse().ok(),
    }
}

impl GroupSettings {
    /// Caller validates the envelope and selects the first event. Invalid
    /// numeric metadata leaves the saved settings intact without ending receive.
    pub(super) fn apply_event(
        &mut self,
        tx: &crate::store::WriteTx<'_>,
        notification: &Node,
        event: &Node,
    ) -> Result<()> {
        // 0w9.A09 03f0..041e reads the outer timestamp before dispatch.
        let Some(seconds) = version(notification, "t") else {
            return Ok(());
        };
        match event.description.as_str() {
            // 1036..1092 reads a signed threshold only on lock. 3e0c
            // stores the requested boolean independently of that threshold.
            "locked" => {
                if event
                    .get_attr("threshold")
                    .is_none_or(|a| a.as_text().is_some_and(|n| n.parse::<i32>().is_ok()))
                {
                    self.locked = true;
                }
            }
            "unlocked" => self.locked = false,
            "announcement" | "not_announcement" => {
                // 3eb6..3efc skips strictly older versions, including
                // unversioned events after a positive version. 3f16 stores
                // the version even when the boolean did not change.
                let Some(incoming) = version(event, "v_id") else {
                    return Ok(());
                };
                if incoming >= self.announcement_version {
                    self.announcement = event.description == "announcement";
                    self.announcement_version = incoming;
                }
            }
            // 1a6c..1ac4 and 48ae..48dc. A0D consumes the whole outer
            // notification, so a sibling parent marker also matters.
            "growth_locked" => {
                if let Ok(Some(lock)) = GrowthLock::parse(notification) {
                    self.growth_lock = Some(lock);
                }
            }
            "growth_unlocked" => self.growth_lock = Some(GrowthLock::Unlocked),
            // 0w9.A09 1ca6..1dd4 and 1f82..1fc0 compare the event body
            // exactly. Nonmatching bodies clear the all-member mode.
            "member_add_mode" => self.all_member_add = body(event) == Some("all_member_add"),
            "member_link_mode" => self.all_member_link = body(event) == Some("all_member_link"),
            // 1fc2..1ffc passes 837.A01's result, including zero, to 0wE.A0h.
            "member_share_group_history_mode" => {
                self.history_share = HistoryShareMode::from_node(Some(event));
            }
            "membership_approval_mode" => {
                // 0w9.A09 1ae0..1b5a takes the first group_join only.
                let enabled = match event
                    .child("group_join")
                    .and_then(|n| n.get_attr("state"))
                    .and_then(|a| a.as_text())
                {
                    Some("on") => true,
                    Some("off") => false,
                    _ => return Ok(()),
                };
                // 0402..041e uses Java long multiplication and 08q.A00
                // on zero. Use its confirmed-clock fallback until NTP exists.
                let mut ms = seconds.wrapping_mul(1000);
                if ms == 0 {
                    ms = super::super::clock::a04_now_in_write(tx, Timestamp::now().as_millis())?;
                }
                // 1b80..1bbe skips strictly older timestamps only.
                if ms >= self.join_approval_timestamp_ms {
                    self.join_approval = enabled;
                    self.join_approval_timestamp_ms = ms;
                }
            }
            _ => {}
        }
        Ok(())
    }
}
