//! Android 2.26.43.72 8B4.A0D group invitation restrictions.
use super::{GroupType, Node, Result, group_type, invalid};
use serde::{Deserialize, Serialize};

/// Last reported restriction. Expiration is retained without inferring
/// whether it has elapsed or whether a particular user may invite anyone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "level", rename_all = "snake_case")]
pub enum GrowthLock {
    /// Android 0iP(0, 0).
    Unlocked,
    /// Android 0iP(1, expiration).
    Invite {
        /// Signed value from growth_locked@expiration.
        expiration: i64,
    },
}

impl GrowthLock {
    pub(super) fn parse(node: &Node) -> Result<Option<Self>> {
        // 8B4.A0D 0002..0032, 0076. The parent branch precedes child lookup.
        if group_type(node) == GroupType::Parent {
            return Ok(None);
        }
        let Some(lock) = node.child("growth_locked") else {
            return Ok(Some(Self::Unlocked));
        };
        // 0032..005e ignores unknown types without reading expiration.
        if lock.get_attr("type").and_then(|a| a.as_text()) != Some("invite") {
            return Ok(None);
        }
        // 005e..0076 invokes 0Tp.A07 (required signed long). There is
        // no zero fallback as there is for the unrelated ephemeral duration.
        let expiration = lock
            .get_attr("expiration")
            .and_then(|a| a.as_text())
            .and_then(|raw| raw.parse::<i64>().ok())
            .ok_or_else(|| invalid("invalid or missing group invite expiration"))?;
        Ok(Some(Self::Invite { expiration }))
    }
}

#[test]
fn invitation_lock_preserves_unknown_unlocked_and_signed_expiration() {
    use super::{GroupReplyDetails, GroupSettings};
    let base = Node::new("group").attr("id", "120363000000000001");
    let tag = Node::new("growth_locked");
    let invite = tag.clone().attr("type", "invite");
    let parse = |children| GrowthLock::parse(&base.clone().children(children));
    assert_eq!(
        parse(vec![Node::new("locked")]).unwrap(),
        Some(GrowthLock::Unlocked)
    );
    for node in [
        tag.clone(),
        tag.clone().attr("type", "Invite"),
        tag.attr("type", "unknown").attr("expiration", "bad"),
    ] {
        assert_eq!(parse(vec![node, invite.clone()]).unwrap(), None);
    }
    assert_eq!(
        parse(vec![
            invite.clone(),
            Node::new("general_chat"),
            Node::new("parent")
        ])
        .unwrap(),
        None
    );
    assert!(parse(vec![invite.clone()]).is_err());
    for raw in ["", " 1", "9223372036854775808", "secret"] {
        let bad = base
            .clone()
            .children(vec![invite.clone().attr("expiration", raw)]);
        for mask in 0..=3 {
            let err = GroupReplyDetails::parse(&bad, mask).unwrap_err();
            assert!(!err.to_string().contains("secret"));
        }
    }
    for expiration in [i64::MIN, -1, 0, 1, i64::MAX] {
        let node = base.clone().children(vec![
            invite.clone().attr("expiration", expiration.to_string()),
            Node::new("ephemeral").attr("expiration", "60"),
        ]);
        let details = GroupReplyDetails::parse(&node, 0).unwrap();
        assert_eq!(details.ephemeral_expiration, 60);
        assert_eq!(
            details.settings.growth_lock,
            Some(GrowthLock::Invite { expiration })
        );
        let mut saved = serde_json::to_value(details.settings).unwrap();
        assert_eq!(
            saved["growth_lock"],
            serde_json::json!({"level":"invite","expiration":expiration})
        );
        saved.as_object_mut().unwrap().remove("growth_lock");
        assert_eq!(
            serde_json::from_value::<GroupSettings>(saved)
                .unwrap()
                .growth_lock,
            None
        );
    }
}
