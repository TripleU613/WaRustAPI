//! Android 2.26.43.72 0w9.A09 first-child settings changes.
use super::{
    GroupDescription, GroupSettings, GroupSnapshot, GroupType, GrowthLock, HistoryShareMode, Jid,
    Node, Result, Timestamp, key, settings::body,
};
use crate::store::{Table, WriteTx};

/// 0Tp.A08 uses the default only for an absent attribute.
pub(super) fn version(node: &Node, name: &str) -> Option<i64> {
    match node.get_attr(name) {
        None => Some(0),
        Some(value) => value.as_text()?.parse().ok(),
    }
}

// 0wE.A0x 007c..00c0 checks 0jY.A0Y (group type 3) at the caller
// boundary. A parent can need repair even if the child already agrees.
pub(super) fn apply_parent_suspension(
    tx: &mut WriteTx<'_>,
    parent: &str,
    notification: &Node,
    event: &Node,
) -> Result<bool> {
    if !matches!(event.description.as_str(), "suspended" | "unsuspended")
        || version(notification, "t").is_none()
        || !Jid::parse(parent)
            .is_ok_and(|jid| jid.require_group_id().is_ok() && jid.to_string() == parent)
    {
        return Ok(false);
    }
    let row = key(parent);
    let Some(mut group): Option<GroupSnapshot> =
        tx.get_json(Table::Checkpoints, row.as_bytes(), 1)?
    else {
        return Ok(false);
    };
    if group.jid != parent || group.group_type != Some(GroupType::Parent) {
        return Ok(false);
    }
    let Some(settings) = group.settings.as_mut() else {
        return Ok(false);
    };
    if !settings.apply_suspension(tx, event)? {
        return Ok(false);
    }
    group.updated_at = Timestamp::now();
    tx.put_json(Table::Checkpoints, row.as_bytes(), 1, &group)?;
    Ok(true)
}

impl GroupSettings {
    fn apply_suspension(&mut self, tx: &WriteTx<'_>, event: &Node) -> Result<bool> {
        // 0bC.A0l 0078..0080 skips all writes for unchanged suspension.
        let suspended = event.description == "suspended";
        if self.suspended == suspended {
            return Ok(false);
        }
        self.suspended = suspended;
        // 0bC.A0l 00e0..0108 gates 11T.A0C. 0w9.A09 1270..1286
        // and 12ac..12c2 check presence even for the string "false".
        self.can_auto_file = super::super::abprops::property_value_in_write(tx, 0x3a03)?
            .filter(|v| *v != 0)
            .map(|_| {
                event
                    .get_attr("can_auto_file")
                    .and_then(|v| v.as_text())
                    .is_some()
            });
        Ok(true)
    }

    /// Caller validates the envelope and selects the first event. Invalid
    /// numeric metadata leaves the saved settings intact without ending receive.
    pub(super) fn apply_event(
        &mut self,
        tx: &WriteTx<'_>,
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
            // 0w9.A09 10c6..110e and 425e write 11T.A1A.
            "no_frequently_forwarded" => self.no_frequently_forwarded = true,
            "frequently_forwarded_ok" => self.no_frequently_forwarded = false,
            "suspended" | "unsuspended" => {
                self.apply_suspension(tx, event)?;
            }
            // 0w9.A09 2050..2096 -> 0w9.A04 0028..0038, 00ac..00b8.
            "allow_admin_reports" | "not_allow_admin_reports" => {
                if super::super::abprops::property_value_in_write(tx, 0xe6f)?
                    .is_some_and(|v| v != 0)
                {
                    self.allow_admin_reports = event.description == "allow_admin_reports";
                }
            }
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

impl GroupSnapshot {
    pub(super) fn apply_content_event(
        &mut self,
        tx: &WriteTx<'_>,
        notification: &Node,
        event: &Node,
    ) -> Result<()> {
        if version(notification, "t").is_none() {
            return Ok(());
        }
        match event.description.as_str() {
            "description" => {
                // 0w9.A09 3970 and 3af6 compare 11i.A03 (body) first.
                // 0bC.A0o -> 0wj.A0G also requires a different A04 (ID).
                if let Some(old) = self.description.as_ref()
                    && let Ok(next) = GroupDescription::parse_with_metadata(event, notification)
                    && old.body != next.body
                    && old.id != next.id
                {
                    self.description = Some(next);
                }
            }
            "ephemeral" | "not_ephemeral" => {
                // 7ss.A00 requires an existing record. Both 0wE.A0t and
                // 0w9.A09 13f8 clamp negative expirations before comparison.
                let Some(old) = self.ephemeral_expiration else {
                    return Ok(());
                };
                let next = if event.description == "not_ephemeral" {
                    0
                } else {
                    // 0w9.A09 1202..1230 requires an integer expiration.
                    // Only the 0x1be5 branch parses the optional trigger.
                    let Some(seconds) = event
                        .get_attr("expiration")
                        .and_then(|v| v.as_text())
                        .and_then(|v| v.parse::<i32>().ok())
                    else {
                        return Ok(());
                    };
                    if event
                        .get_attr("trigger")
                        .is_some_and(|v| v.as_text().is_none_or(|s| s.parse::<i32>().is_err()))
                        && super::super::abprops::property_value_in_write(tx, 0x1be5)?
                            .is_some_and(|v| v != 0)
                    {
                        return Ok(());
                    }
                    seconds.max(0)
                };
                if old != next {
                    self.ephemeral_expiration = Some(next);
                }
            }
            _ => {}
        }
        Ok(())
    }
}
