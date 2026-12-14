//! Local reminder mention substitution, Android 2.26.43.72 1aZ.A03/A05.
use super::ReminderTextStep;
use std::collections::HashMap;

/// DDc.A02 key sources. Group keys include the full @g.us suffix.
/// The named key excludes the leading mention marker.
#[derive(Clone, Copy)]
pub enum ReminderMention<'a> {
    /// FIa broadcast mention.
    All,
    /// Fbn name lookup.
    Named {
        /// User part or raw group address.
        key: &'a str,
        /// Selected local source.
        name: ReminderMentionName<'a>,
    },
}

/// 1aZ.A01 uses an eligible inline group subject before a special name,
/// then resolves the contact. Supply the first applicable variant.
#[derive(Clone, Copy)]
pub enum ReminderMentionName<'a> {
    /// Eligible Fbn.A01 group text before trimming.
    InlineSubject(&'a str),
    /// Resolved EYt.A00 identity label.
    Special(&'a str),
    /// Group title from 0cL.A0O, preserving empty strings.
    Group(Option<&'a str>),
    /// Local contact data.
    Contact(ReminderMentionContact<'a>),
}

/// Local inputs to the two 1aZ.A01 contact branches.
#[derive(Clone, Copy, Default)]
pub struct ReminderMentionContact<'a> {
    /// 0wj.A0U and the nullable 0cL.A0b result.
    pub use_display: bool,
    /// Nullable 0cL.A0b result.
    pub display: Option<&'a str>,
    /// 11T.A0b nonempty and the corresponding GnB.A00 result.
    pub has_name: bool,
    /// GnB.A00 output.
    pub formatted_name: &'a str,
    /// 192.A01 or 0Dn.A0O.
    pub prefer_name: bool,
    /// 0cL.A0z on the legacy path.
    pub prefer_push: bool,
    /// 11T.A0o and 09F.BVC.
    pub push: &'a str,
    /// True when 09F.BVC matches.
    pub is_self: bool,
    /// 0wj.A0C.
    pub handle: &'a str,
    /// 12r.A02 and 0cL.A0I(...).A01, empty for absent text.
    pub fallback: &'a str,
    /// Last display fallback from 0cL.A0I.
    pub final_name: &'a str,
}

/// Local mention list and settings snapshot. No address book access.
#[derive(Clone, Copy)]
pub struct ReminderMentions<'a> {
    /// Message metadata in source order.
    pub entries: &'a [ReminderMention<'a>],
    /// Setting 0x128a.
    pub alternate_order: bool,
    /// DDc.A03/A04 availability of U+2068 and U+2069 respectively.
    pub isolate_start: bool,
    /// Whether PDI is defined.
    pub isolate_end: bool,
    /// Setting 0x39d1, per replacement including the marker and controls.
    pub max_code_points: usize,
}

macro_rules! private_debug {
    ($($t:ident),*) => {$(
        impl std::fmt::Debug for $t<'_> {
            fn fmt(&self,f:&mut std::fmt::Formatter<'_>)->std::fmt::Result {
                f.write_str(concat!(stringify!($t),"([redacted])"))
            }
        }
    )*};
}
private_debug!(
    ReminderMention,
    ReminderMentionName,
    ReminderMentionContact,
    ReminderMentions
);

impl ReminderMentionContact<'_> {
    fn render(self, alternate: bool) -> String {
        let display = self.display.unwrap_or_default();
        if self.use_display && (!alternate || !display.is_empty()) {
            return display.into();
        }
        let preferred = if alternate {
            self.prefer_name
        } else {
            !self.prefer_push
        };
        if self.has_name && (preferred || (!alternate && self.push.is_empty())) {
            return self.formatted_name.into();
        }
        if !self.push.is_empty() {
            // 0x7f1257ad for other people's push names.
            return if self.is_self {
                self.push.into()
            } else {
                format!("~{}", self.push)
            };
        }
        if alternate && !self.handle.is_empty() {
            return self.handle.strip_prefix('@').unwrap_or(self.handle).into();
        }
        if self.has_name {
            return self.formatted_name.into();
        }
        if self.fallback.is_empty() {
            self.final_name.into()
        } else {
            self.fallback.into()
        }
    }
}

// DDc.<clinit> pattern A00. Scan the original UTF-16 so even a lone
// surrogate outside a token survives. Numeric JID inputs are ASCII here.
fn token_end(text: &[u16]) -> usize {
    fn digits(s: &[u16]) -> usize {
        s.iter().take_while(|&&c| (48..=57).contains(&c)).count()
    }
    if text.starts_with(&[97, 108, 108]) {
        return 3;
    }
    let user = digits(text);
    if user == 0 {
        return 0;
    }
    let mut end = user;
    if text.get(user) == Some(&45) {
        let count = digits(&text[user + 1..]);
        if count == 0 {
            return user;
        }
        end += 1 + count;
    }
    if text[end..].starts_with(&[64, 103, 46, 117, 115]) {
        end + 5
    } else {
        user
    }
}

impl<'a> ReminderMentions<'a> {
    fn replacement(self, entry: ReminderMention<'_>) -> Vec<u16> {
        let mut result = String::from("@");
        match entry {
            ReminderMention::All => result.push_str("all"), // 0x7f121ae8
            ReminderMention::Named { name, .. } => {
                if self.isolate_start {
                    result.push('\u{2068}');
                }
                match name {
                    ReminderMentionName::InlineSubject(s) => {
                        result.push_str(s.trim_matches(|c: char| c <= ' '))
                    }
                    ReminderMentionName::Special(s) => result.push_str(s),
                    // 0x7f122107 applies to null only.
                    ReminderMentionName::Group(s) => {
                        result.push_str(s.unwrap_or("unknown subject"))
                    }
                    ReminderMentionName::Contact(c) => {
                        result.push_str(&c.render(self.alternate_order))
                    }
                }
                if self.isolate_end {
                    result.push('\u{2069}');
                }
            }
        }
        // StringUtils.A0G/A0F append the ellipsis outside the budget.
        if let Some((cut, _)) = result.char_indices().nth(self.max_code_points) {
            result.truncate(cut);
            result.push('…');
        }
        result.encode_utf16().collect()
    }

    /// Substitute one pass over original text. Later duplicates win.
    pub fn apply_en(self, text: Vec<u16>) -> Vec<u16> {
        if self.entries.is_empty() || text.is_empty() {
            return text;
        }
        let mut map = HashMap::new();
        for &entry in self.entries {
            let key = match entry {
                ReminderMention::All => "all",
                ReminderMention::Named { key, .. } => key,
            };
            map.insert(key.encode_utf16().collect::<Vec<_>>(), (entry, None));
        }
        let mut out = Vec::new();
        let mut copied = 0;
        let mut i = 0;
        while i < text.len() {
            let start = i;
            i += 1;
            if text[start] != u16::from(b'@') {
                continue;
            }
            let end = i + token_end(&text[i..]);
            if end == i {
                continue;
            }
            if let Some((entry, cached)) = map.get_mut(&text[i..end]) {
                out.extend_from_slice(&text[copied..start]);
                out.extend_from_slice(cached.get_or_insert_with(|| self.replacement(*entry)));
                copied = end;
            }
            i = end;
        }
        if copied == 0 {
            return text;
        }
        out.extend_from_slice(&text[copied..]);
        out
    }

    /// Wrap a plain or Android formatter for ReminderNotice::message_body_en.
    pub fn formatter(
        self,
        mut next: impl FnMut(ReminderTextStep, Vec<u16>) -> Option<Vec<u16>> + 'a,
    ) -> impl FnMut(ReminderTextStep, Vec<u16>) -> Option<Vec<u16>> + 'a {
        move |step, text| {
            if step == ReminderTextStep::Mentions {
                Some(self.apply_en(text))
            } else {
                next(step, text)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ReminderMentionName::{Group, InlineSubject, Special};
    fn named<'a>(key: &'a str, name: ReminderMentionName<'a>) -> ReminderMention<'a> {
        ReminderMention::Named { key, name }
    }
    fn options<'a>(entries: &'a [ReminderMention<'a>]) -> ReminderMentions<'a> {
        ReminderMentions {
            entries,
            alternate_order: false,
            isolate_start: false,
            isolate_end: false,
            max_code_points: 128,
        }
    }
    fn apply(opts: ReminderMentions<'_>, s: &str) -> String {
        String::from_utf16(&opts.apply_en(s.encode_utf16().collect())).unwrap()
    }
    #[test]
    fn original_matches_and_last_entry_win() {
        let entries = [
            named("1", Special("private")),
            named("1", Special("@2")),
            named("2", Special("B")),
            named("1-3@g.us", InlineSubject("\0 X  \n")),
            named("2@g.us", Group(None)),
        ];
        let o = options(&entries);
        assert_eq!(
            apply(o, "x@1@2 @1-3@g.us @2@g.us @1@g.us @1-7@g.ux @12 @2"),
            "x@@2@B @X  @unknown subject @1@g.us @@2-7@g.ux @12 @B"
        );
        assert!(!format!("{o:?}{entries:?}").contains("private"));
        assert_eq!(
            o.apply_en(vec![0xd800, 64, 50, 0xdc00]),
            [0xd800, 64, 66, 0xdc00]
        );
    }
    #[test]
    fn independent_controls_and_code_point_budget() {
        let entries = [named("1", Special("😀a")), ReminderMention::All];
        let mut o = options(&entries);
        o.isolate_start = true;
        o.isolate_end = true;
        assert_eq!(apply(o, "@1 @all"), "@\u{2068}😀a\u{2069} @all");
        o.isolate_start = false;
        assert_eq!(apply(o, "@1"), "@😀a\u{2069}");
        o.max_code_points = 2;
        assert_eq!(apply(o, "@1 @alligator @ALL"), "@😀… @a…igator @ALL");
        o.max_code_points = 0;
        assert_eq!(apply(o, "@1 @all"), "… …");
    }
    #[test]
    fn local_contact_priorities() {
        let mut c = ReminderMentionContact {
            use_display: true,
            has_name: true,
            formatted_name: "Name",
            push: "Push",
            handle: "@@user",
            fallback: "fallback",
            final_name: "last",
            ..Default::default()
        };
        assert_eq!(c.render(false), "");
        assert_eq!(c.render(true), "~Push");
        c.use_display = false;
        assert_eq!(c.render(false), "Name");
        c.prefer_push = true;
        c.is_self = true;
        assert_eq!(c.render(false), "Push");
        c.prefer_name = true;
        assert_eq!(c.render(true), "Name");
        c.push = "";
        c.prefer_name = false;
        assert_eq!(c.render(true), "@user");
        c.handle = "";
        assert_eq!(c.render(true), "Name");
        c.has_name = false;
        assert_eq!(c.render(true), "fallback");
        c.fallback = "";
        assert_eq!(c.render(false), "last");
    }
}
