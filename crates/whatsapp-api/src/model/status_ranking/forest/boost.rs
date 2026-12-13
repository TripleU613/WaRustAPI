//! Android 2.26.43.72 I4h.CV0 status score adjustments.
use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, Visitor},
};
use serde_json::{Number, Value};
use std::collections::{BTreeMap, HashMap};
type Features = BTreeMap<String, Number>;

#[derive(Default)]
pub(super) struct Rules(Vec<(Condition, f64)>);

impl<'de> Deserialize<'de> for Rules {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        Ok(serde_json::from_str::<Ordered>(&text).map_or_else(
            |_| Self::default(),
            |ordered| {
                Self(
                    ordered
                        .0
                        .into_iter()
                        .filter_map(|(expr, v)| {
                            let n = v.get("boost_value")?;
                            let n = n.as_f64().or_else(|| n.as_str()?.trim().parse().ok())?;
                            if !n.is_finite() || expr.encode_utf16().count() > 500 {
                                return None;
                            }
                            let mut parser = Parser(expr.trim_start());
                            let condition = parser.expression(1)?;
                            parser.0.is_empty().then_some((condition, n))
                        })
                        .take(32)
                        .collect(),
                )
            },
        ))
    }
}

// JSONObject.keys() order matters for both the cap and floating point addition.
// Replace a duplicate key in its original slot.
struct Ordered(Vec<(String, Value)>);
impl<'de> Deserialize<'de> for Ordered {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct Object;
        impl<'de> Visitor<'de> for Object {
            type Value = Ordered;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("an object of status rules")
            }
            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Ordered, A::Error> {
                let mut positions = HashMap::new();
                let mut rows: Vec<(String, Value)> = Vec::new();
                while let Some((key, value)) = map.next_entry::<String, Value>()? {
                    let i = *positions.entry(key.clone()).or_insert(rows.len());
                    if i == rows.len() {
                        rows.push((key, value))
                    } else {
                        rows[i].1 = value
                    }
                }
                Ok(Ordered(rows))
            }
        }
        d.deserialize_map(Object)
    }
}

impl Rules {
    pub(super) fn apply(&self, features: &Features, score: f64) -> f64 {
        // I4h.CV0 01d6–0230 checks Number.intValue for cross-posts, but only
        // presence for the group position (including zero).
        if self.0.is_empty()
            || !(features.contains_key("groups_frequent_pos_v2")
                || ["cross_post_source", "cross_post_source_ig"]
                    .iter()
                    .any(|k| {
                        features
                            .get(*k)
                            .and_then(Number::as_f64)
                            .is_some_and(|n| n as i32 == 1)
                    }))
        {
            return score;
        }
        let delta = self
            .0
            .iter()
            .filter(|(c, _)| c.matches(features))
            .fold(0.0, |sum, (_, value)| sum + value);
        // 0770–07b0 leaves the original output map untouched.
        let adjusted = delta + score;
        if delta != 0.0 && adjusted.is_finite() {
            adjusted
        } else {
            score
        }
    }
}

enum Operand {
    Key(String),
    Constant(f64),
}
impl Operand {
    fn resolve(&self, f: &Features) -> Option<f64> {
        match self {
            Self::Key(k) => f.get(k)?.as_f64(),
            Self::Constant(x) => Some(*x),
        }
    }
}
enum Condition {
    Compare(Operand, &'static str, Operand),
    Not(Box<Self>),
    And(Box<Self>, Box<Self>),
    Or(Box<Self>, Box<Self>),
}
impl Condition {
    fn matches(&self, f: &Features) -> bool {
        match self {
            Self::Or(a, b) => a.matches(f) || b.matches(f),
            Self::And(a, b) => a.matches(f) && b.matches(f),
            Self::Not(a) => !a.matches(f),
            Self::Compare(a, op, b) => {
                // Gks.A00 00fa and 0118 branch to false even for !=.
                let (Some(x), Some(y)) = (a.resolve(f), b.resolve(f)) else {
                    return false;
                };
                match *op {
                    "==" => x == y,
                    "!=" => x != y,
                    "<" => x < y,
                    ">" => x > y,
                    "<=" => x <= y,
                    ">=" => x >= y,
                    _ => unreachable!(),
                }
            }
        }
    }
}

struct Parser<'a>(&'a str);
impl Parser<'_> {
    fn take(&mut self, s: &str) -> bool {
        let Some(rest) = self.0.strip_prefix(s) else {
            return false;
        };
        if s.as_bytes()[0].is_ascii_alphabetic() && rest.starts_with(identifier) {
            return false;
        }
        self.0 = rest.trim_start();
        true
    }
    // HcJ.A01 enters a new level at root and for each parenthesized
    // expression. A00 also counts each recursive negation.
    fn expression(&mut self, depth: u8) -> Option<Condition> {
        if depth > 32 {
            return None;
        }
        let mut lhs = self.conjunction(depth)?;
        while self.take("or") {
            lhs = Condition::Or(Box::new(lhs), Box::new(self.conjunction(depth)?))
        }
        Some(lhs)
    }
    fn conjunction(&mut self, depth: u8) -> Option<Condition> {
        let mut lhs = self.term(depth)?;
        while self.take("and") {
            lhs = Condition::And(Box::new(lhs), Box::new(self.term(depth)?))
        }
        Some(lhs)
    }
    fn term(&mut self, depth: u8) -> Option<Condition> {
        if depth > 32 {
            return None;
        }
        if self.take("not") {
            return Some(Condition::Not(Box::new(self.term(depth + 1)?)));
        }
        if self.take("(") {
            let inner = self.expression(depth + 1)?;
            return self.take(")").then_some(inner);
        }
        let left = self.operand()?;
        let op = ["==", "!=", "<=", ">=", "<", ">"]
            .into_iter()
            .find(|s| self.take(s))?;
        Some(Condition::Compare(left, op, self.operand()?))
    }
    fn operand(&mut self) -> Option<Operand> {
        let s = self.0;
        if s.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            let key = &s[..s.find(|c| !identifier(c)).unwrap_or(s.len())];
            if !super::super::features::numeric_key(key) {
                return None;
            }
            self.0 = s[key.len()..].trim_start();
            return Some(Operand::Key(key.into()));
        }
        let digits = s.strip_prefix('-').unwrap_or(s);
        let rest = digits.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
        let n = s[..s.len() - rest.len()].parse().ok()?;
        self.0 = rest.trim_start();
        Some(Operand::Constant(n))
    }
}
fn identifier(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

#[cfg(test)]
mod tests {
    use super::*;
    fn adjusted(config: &str) -> f64 {
        let rules: Rules = serde_json::from_value(Value::String(config.into())).unwrap();
        rules.apply(
            &BTreeMap::from([("groups_frequent_pos_v2".into(), 0.into())]),
            1.0,
        )
    }
    #[test]
    fn rule_limits_apply_after_validation_in_source_order() {
        let mut rows = vec![
            r#""not unknown == 1":{"boost_value":100}"#.to_owned(),
            r#""not locale != 1":{"boost_value":100}"#.into(),
            r#""0 == 0":{"boost_value":"Infinity"}"#.into(),
        ];
        rows.extend(
            (1..=33)
                .rev()
                .map(|i| format!(r#""{i}=={i}":{{"boost_value":{i}}}"#)),
        );
        assert_eq!(adjusted(&format!("{{{}}}", rows.join(","))), 561.0);
        assert_eq!(
            adjusted(r#"{"0==0":{"boost_value":3},"0==0":{"boost_value":2}}"#),
            3.0
        );
        assert_eq!(
            adjusted(r#"{"0==0":{"boost_value":1e308},"1==1":{"boost_value":1e308}}"#),
            1.0
        );
        assert_eq!(adjusted("{"), 1.0);
    }
    #[test]
    fn expression_bounds_and_missing_operands() {
        let check = |s: &str| adjusted(&format!(r#"{{"{s}":{{"boost_value":1}}}}"#));
        for s in [
            "not (is_pinned!=0)",
            "groups_frequent_pos_v2 <= -.5 or .5 > 0 and 1. < 2",
            "1==1 or 1==0 and 0==1",
            "not 1==0 and 1!=0",
            "0>=groups_frequent_pos_v2",
        ] {
            assert_eq!(check(s), 2.0, "{s}")
        }
        for s in [
            "1e1==10",
            "0==0 trailing",
            "0==0 or unknown==1",
            "1==1 AND 2==2",
            "is_pinned!=0",
            "0!=is_pinned",
            "1=1",
            "0==0 or (1==1",
            "1..0==1",
            "",
        ] {
            assert_eq!(check(s), 1.0, "{s}")
        }
        for (n, expected) in [(31, 2.0), (32, 1.0)] {
            assert_eq!(
                check(&format!("{}1==1{}", "(".repeat(n), ")".repeat(n))),
                expected
            );
            assert_eq!(check(&format!("{}1==0", "not ".repeat(n))), expected);
        }
        for (n, expected) in [(496, 2.0), (497, 1.0)] {
            assert_eq!(check(&format!("1==1{}", " ".repeat(n))), expected)
        }
    }
}
