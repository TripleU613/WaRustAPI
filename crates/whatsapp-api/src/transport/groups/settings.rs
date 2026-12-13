//! Android 2.26.43.72 8B4.A0C complete group reply settings.
use crate::binary::{Node, NodeContent};
use serde::{Deserialize, Serialize};

/// Android 837.A01 collapses both all-member spellings into mode 2.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HistoryShareMode {
    /// Missing or unrecognized (0).
    #[default]
    Unknown,
    /// admin_share (1).
    Admin,
    /// all_member_share or all_member_share_toggle_on (2).
    AllMembers,
}

/// Settings reported in a complete snapshot. These are observations, not
/// an authorization decision for a particular member.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupSettings {
    /// None for a parent, unsupported type or historical settings record.
    #[serde(default)]
    pub growth_lock: Option<super::GrowthLock>,
    /// Presence of the locked child.
    pub locked: bool,
    /// Presence of the announcement child.
    pub announcement: bool,
    /// Complete reply a_v_id or latest accepted notification v_id.
    #[serde(default)]
    pub announcement_version: i64,
    /// Presence of the incognito child.
    pub incognito: bool,
    /// Presence of the no_frequently_forwarded child.
    pub no_frequently_forwarded: bool,
    /// Presence of the suspended child.
    pub suspended: bool,
    /// 0bC.A0l suspension transition flag, unknown without a gated update.
    #[serde(default)]
    pub can_auto_file: Option<bool>,
    /// Presence of the support child.
    pub support: bool,
    /// Presence of the allow_admin_reports child.
    pub allow_admin_reports: bool,
    /// Presence of the allow_non_admin_sub_group_creation child.
    pub allow_non_admin_sub_group_creation: bool,
    /// Presence of the group_history child.
    pub group_history: bool,
    /// Presence of the auto_add_disabled child.
    pub auto_add_disabled: bool,
    /// Presence of the hidden_group child.
    pub hidden_group: bool,
    /// Presence of the capi child.
    pub capi: bool,
    /// Presence of the limit_sharing_enabled child.
    pub limit_sharing_enabled: bool,
    /// Exact true text on replies, child presence on create notifications.
    pub limit_companion_sharing_enabled: bool,
    /// Exact all_member_add in member_add_mode.
    pub all_member_add: bool,
    /// Exact all_member_link in member_link_mode.
    pub all_member_link: bool,
    /// Group join approval state is on.
    pub join_approval: bool,
    /// Last accepted group_join_request_timestamp (0w9.A09), in milliseconds.
    #[serde(default)]
    pub join_approval_timestamp_ms: i64,
    /// Parent default membership approval is request_required.
    pub default_join_approval: bool,
    /// member_share_group_history_mode mapped by 8B4.A02 and 837.A01.
    pub history_share: HistoryShareMode,
}

// 0Tp.A0F chooses the first matching child. 0Tp.A0I reads its byte body.
pub(super) fn body(node: &Node) -> Option<&str> {
    match &node.content {
        NodeContent::Text(value) => Some(value),
        NodeContent::Bytes(value) => std::str::from_utf8(value).ok(),
        _ => None,
    }
}

impl HistoryShareMode {
    // 837.A01 is shared by 8B4.A02 (snapshot) and 0w9.A09 (notification).
    pub(super) fn from_node(node: Option<&Node>) -> Self {
        match node.and_then(body) {
            Some("admin_share") => Self::Admin,
            Some("all_member_share" | "all_member_share_toggle_on") => Self::AllMembers,
            _ => Self::Unknown,
        }
    }
}

impl GroupSettings {
    pub(super) fn parse(node: &Node) -> crate::Result<Self> {
        Ok(Self {
            growth_lock: super::GrowthLock::parse(node)?,
            // 8B4.A0C 0130..019c and 0208..0244 invoke 6ok.A1a.
            locked: node.child("locked").is_some(),
            announcement: node.child("announcement").is_some(),
            // 8B4.A0C 0178..0184 uses 0Tp.A08 with a zero default.
            announcement_version: super::changes::version(node, "a_v_id")
                .ok_or_else(|| super::invalid("invalid group announcement version"))?,
            incognito: node.child("incognito").is_some(),
            no_frequently_forwarded: node.child("no_frequently_forwarded").is_some(),
            suspended: node.child("suspended").is_some(),
            can_auto_file: None,
            support: node.child("support").is_some(),
            allow_admin_reports: node.child("allow_admin_reports").is_some(),
            allow_non_admin_sub_group_creation: node
                .child("allow_non_admin_sub_group_creation")
                .is_some(),
            group_history: node.child("group_history").is_some(),
            auto_add_disabled: node.child("auto_add_disabled").is_some(),
            hidden_group: node.child("hidden_group").is_some(),
            capi: node.child("capi").is_some(),
            limit_sharing_enabled: node.child("limit_sharing_enabled").is_some(),
            // 0244..0274, 0342 and 0Cf.A0Q. Invalid and absent default false.
            limit_companion_sharing_enabled: node
                .child("limit_companion_sharing_enabled")
                .and_then(body)
                == Some("true"),
            // 02a6..02ee, 0336..0342. No trimming or case folding.
            all_member_add: node.child("member_add_mode").and_then(body) == Some("all_member_add"),
            all_member_link: node.child("member_link_mode").and_then(body)
                == Some("all_member_link"),
            // 8B4.A0A reads only the nested group_join state.
            join_approval: node
                .child("membership_approval_mode")
                .and_then(|n| n.child("group_join"))
                .and_then(|n| n.get_attr("state"))
                .and_then(|a| a.as_text())
                == Some("on"),
            join_approval_timestamp_ms: 0,
            // 8B4.A0B. Parent wins classification whenever this child exists.
            default_join_approval: node
                .child("parent")
                .and_then(|n| n.get_attr("default_membership_approval_mode"))
                .and_then(|a| a.as_text())
                == Some("request_required"),
            history_share: HistoryShareMode::from_node(
                node.child("member_share_group_history_mode"),
            ),
        })
    }
}

#[test]
fn settings_follow_android_presence_attribute_and_body_rules() {
    let tags = [
        "locked",
        "announcement",
        "incognito",
        "no_frequently_forwarded",
        "suspended",
        "support",
        "allow_admin_reports",
        "allow_non_admin_sub_group_creation",
        "group_history",
        "auto_add_disabled",
        "hidden_group",
        "capi",
        "limit_sharing_enabled",
    ];
    let mut children: Vec<_> = tags
        .iter()
        .map(|tag| Node::new(*tag).text("false"))
        .collect();
    children.extend([
        Node::new("parent").attr("default_membership_approval_mode", "request_required"),
        Node::new("membership_approval_mode")
            .children(vec![Node::new("group_join").attr("state", "on")]),
        Node::new("member_add_mode").bytes(b"all_member_add".as_slice()),
        Node::new("member_link_mode").text("all_member_link"),
        Node::new("limit_companion_sharing_enabled").text("true"),
        Node::new("member_share_group_history_mode").text("all_member_share_toggle_on"),
    ]);
    let full = GroupSettings::parse(&Node::new("group").children(children)).unwrap();
    let value = serde_json::to_value(full).unwrap();
    for tag in tags {
        assert_eq!(value[tag], true, "{tag}");
    }
    assert!(full.join_approval && full.default_join_approval);
    assert!(full.all_member_add && full.all_member_link && full.limit_companion_sharing_enabled);
    assert_eq!(full.history_share, HistoryShareMode::AllMembers);
    let misleading = Node::new("group")
        .attr("announcement", "true")
        .children(vec![
            Node::new("parent").text("request_required"),
            Node::new("membership_approval_mode")
                .attr("state", "on")
                .children(vec![Node::new("group_join").attr("state", "ON")]),
            Node::new("member_add_mode").text("all_member_add "),
            Node::new("member_add_mode").text("all_member_add"),
            Node::new("member_link_mode").bytes(b"\xff".as_slice()),
            Node::new("limit_companion_sharing_enabled").text("True"),
            Node::new("member_share_group_history_mode").text("ALL_MEMBER_SHARE"),
        ]);
    assert_eq!(
        GroupSettings::parse(&misleading).unwrap(),
        GroupSettings::default()
    );
    for (text, mode) in [
        ("admin_share", HistoryShareMode::Admin),
        ("all_member_share", HistoryShareMode::AllMembers),
    ] {
        let node = Node::new("group").children(vec![
            Node::new("member_share_group_history_mode").text(text),
        ]);
        assert_eq!(GroupSettings::parse(&node).unwrap().history_share, mode);
    }
}
