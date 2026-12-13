//! Android 2.26.43.72 0w9.A09 first-child settings changes.
use super::{GroupSettings, GrowthLock, Node};

/// 0Tp.A08 uses the default only for an absent attribute.
pub(super) fn version(node: &Node, name: &str) -> Option<i64> {
    match node.get_attr(name) {
        None => Some(0),
        Some(value) => value.as_text()?.parse().ok(),
    }
}

impl GroupSettings {
    /// Caller validates the envelope and selects the first event. Malformed
    /// event content leaves the saved settings intact without ending receive.
    pub(super) fn apply_event(&mut self, notification: &Node, event: &Node) {
        // 0w9.A09 03f0..041e reads the outer timestamp before dispatch.
        if version(notification, "t").is_none() {
            return;
        }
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
                    return;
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
            _ => {}
        }
    }
}
