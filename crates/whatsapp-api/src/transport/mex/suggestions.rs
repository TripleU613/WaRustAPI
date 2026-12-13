//! APK 2.26.43.72 GetSuggestedGroupsGraphQlHandler.A00 and 3G4.
use super::{
    Error, Jid, MexJsonResponse, Result, coercion, java_decimal_long, ordered_json::OrderedJson,
    participants::java_hash,
};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Received suggestion metadata. Does not establish a group membership.
#[derive(Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SuggestedGroup {
    /// Parent supplied to the query.
    pub parent: String,
    /// Suggested group address.
    pub jid: String,
    /// Creator address.
    pub creator: String,
    /// Optional subject value.
    pub subject: Option<String>,
    /// Optional description value.
    pub description: Option<String>,
    /// Android Long.parseLong result, without unit conversion.
    pub creation_time: i64,
    /// Sign-extended Android optInt.
    pub total_participants_count: i64,
    /// Server is_existing_group value.
    pub is_existing_group: bool,
    /// Server hidden_group value.
    pub hidden_group: bool,
}

impl std::fmt::Debug for SuggestedGroup {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SuggestedGroup([redacted])")
    }
}

fn malformed() -> Error {
    Error::invalid("mex.suggestions", "invalid group suggestion response")
}

// 0iM.A04/A0F: missing nested model is null, missing optString is empty.
fn label(node: &OrderedJson, key: &str) -> Result<Option<String>> {
    let Some(model @ OrderedJson::Object(_)) = node.get(key) else {
        return Ok(None);
    };
    match model.get("value") {
        None => Ok(Some(String::new())),
        Some(v) => v.platform_string().map(Some).ok_or_else(malformed),
    }
}

impl MexJsonResponse {
    /// Decode ordered suggestion edges offline. Reject server errors and invalid
    /// required nodes as a unit. No store or membership changes.
    pub fn suggested_groups(&self, parent: &Jid) -> Result<Vec<SuggestedGroup>> {
        parent.require_group_id()?;
        if !matches!(self.errors(), Some([])) {
            return Err(malformed());
        }
        let group = self
            .data()
            .and_then(|v| v.get("xwa2_group_query_by_id"))
            .ok_or_else(malformed)?;
        // 0146..0164 uses Java String.hashCode without a string equality check.
        let typename = group
            .get("__typename")
            .and_then(Value::as_str)
            .ok_or_else(malformed)?;
        if java_hash(typename) != 0xc3e26f86 {
            return Err(malformed());
        }
        let suggestions = group
            .get("sub_group_suggestions")
            .and_then(Value::as_object)
            .ok_or_else(malformed)?;
        // 0iM.A0A/A09 defaults a missing array to empty and skips nonobjects.
        let Some(edges) = suggestions.get("edges").and_then(Value::as_array) else {
            return Ok(Vec::new());
        };
        let ordered = self
            .ordered_data
            .as_ref()
            .and_then(|v| v.get("xwa2_group_query_by_id"))
            .and_then(|v| v.get("sub_group_suggestions"))
            .and_then(|v| v.get("edges"))
            .and_then(OrderedJson::as_array)
            .filter(|items| items.len() == edges.len())
            .ok_or_else(malformed)?;
        let mut rows = Vec::new();
        for (edge, source) in edges.iter().zip(ordered) {
            if !edge.is_object() {
                continue;
            }
            let node = edge
                .get("node")
                .and_then(Value::as_object)
                .ok_or_else(malformed)?;
            let raw = source.get("node").ok_or_else(malformed)?;
            // 01d4..024c: 1bd.A01 and 0Dj.A01 throw on the wrong JID class.
            let jid = Jid::parse(
                node.get("id")
                    .and_then(Value::as_str)
                    .ok_or_else(malformed)?,
            )
            .map_err(|_| malformed())?;
            jid.require_group_id().map_err(|_| malformed())?;
            let creator = Jid::parse(
                node.get("creator")
                    .and_then(|v| v.get("id"))
                    .and_then(Value::as_str)
                    .ok_or_else(malformed)?,
            )
            .map_err(|_| malformed())?;
            if !creator.is_user_like() || creator.is_ad() {
                return Err(malformed());
            }
            // 024e..028e: 2LC.A08 parses a signed decimal long. 0iM.A0G
            // uses optBoolean with fallback optInt == 1.
            let time = raw
                .get("creation_time")
                .and_then(OrderedJson::platform_string)
                .and_then(|s| java_decimal_long(&s))
                .ok_or_else(malformed)?;
            rows.push(SuggestedGroup {
                parent: parent.to_string(),
                jid: jid.to_string(),
                creator: creator.to_string(),
                subject: label(raw, "subject")?,
                description: label(raw, "description")?,
                creation_time: time,
                total_participants_count: i64::from(coercion::integer(
                    node.get("total_participants_count"),
                )),
                is_existing_group: coercion::boolean(node.get("is_existing_group")),
                hidden_group: coercion::boolean(node.get("hidden_group")),
            });
        }
        Ok(rows)
    }
}
