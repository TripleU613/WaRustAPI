//! English reminder decorations in Android 2.26.43.72 1xU.A0N.
use std::borrow::Cow;

/// Inputs from the message and its resolved quote.
#[derive(Clone, Copy, Default)]
pub struct ReminderContext<'a> {
    /// 18U.A0i of the message being rendered.
    pub kind: i32,
    /// Chat type of the quote returned by 18U.A0A, when available.
    pub quoted_chat_type: Option<i32>,
    /// Setting 0x24c5.
    pub status_replies: bool,
    /// Link metadata for a 1e2 message when setting 0x273a is enabled.
    pub link: Option<ReminderLink<'a>>,
}

/// Resolved local link preview. URLs are displayed without fetching them.
#[derive(Clone, Copy, Default)]
pub struct ReminderLink<'a> {
    /// 1e2.A0D title.
    pub title: &'a str,
    /// 1e2.A0E link, if present.
    pub url: Option<&'a str>,
    /// Unformatted 1e2.A0v message body.
    pub raw_body: &'a str,
    /// Whether 1ae.A04 returned a link.
    pub detected: bool,
    /// EcS.A00 rejection.
    pub suppressed: bool,
    /// EMi.A04 (0x8c86), nonpositive means unlimited.
    pub title_limit: i32,
    /// Android BreakIterator UTF-16 character ends, excluding zero.
    /// Required for shortening non-ASCII titles or those containing CRLF.
    pub character_ends: &'a [usize],
    /// EN3.A04 (0x9455), through CAS.A01.
    pub invite_labels: bool,
    /// 1e2.A01, where 1 selects the community label.
    pub invite_type: i32,
    /// Setting 0x2838 for listed host labels.
    pub show_host: bool,
}

impl std::fmt::Debug for ReminderContext<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReminderContext([redacted])")
    }
}
impl std::fmt::Debug for ReminderLink<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReminderLink([redacted])")
    }
}

impl<'a> ReminderContext<'a> {
    /// Pass this formatter to ReminderNotice::message_body_en for plain text.
    /// Earlier rich text and mention steps preserve their input.
    pub fn plain_formatter(
        self,
    ) -> impl FnMut(super::ReminderTextStep, Vec<u16>) -> Option<Vec<u16>> + 'a {
        move |step, body| {
            Some(if step == super::ReminderTextStep::Context {
                self.decorate_en(body)
            } else {
                body
            })
        }
    }

    /// Apply at ReminderTextStep::Context before the final UTF-16 limit.
    /// Missing or inconsistent required character boundaries leave the
    /// original body intact. The returned text may include private links.
    pub fn decorate_en(self, body: Vec<u16>) -> Vec<u16> {
        // 1xU.A0N 0034..008e and 0Dn.A0h. Resource 0x7f1247ca.
        if self.kind != 103 && self.quoted_chat_type == Some(5) && self.status_replies {
            return "Status reply: \""
                .encode_utf16()
                .chain(body)
                .chain([34])
                .collect();
        }
        let Some(link) = self.link else { return body };
        // 0122..01c4: nonblank title, a detected link and no suppression.
        if !link.detected || link.suppressed || link.title.chars().all(blank) {
            return body;
        }
        let Some(title) = link.display_title() else {
            return body;
        };
        if let Some(url) = link.url.filter(|s| !s.is_empty() && *s == link.raw_body)
            && let Some(uri) = Uri::parse(url)
        {
            // 01d0..026c: FmQ passes false. Resources 0x7f123018/3024.
            if link.invite_labels && uri.chat_invite() {
                let kind = if link.invite_type == 1 {
                    "community"
                } else {
                    "group"
                };
                return format!("👥 Sent a {kind} invite: {title} | 🔗 {url}")
                    .encode_utf16()
                    .collect();
            }
            // 0270..036c displays the original host spelling.
            if link.show_host && listed_host(uri.host) {
                return format!("🔗 {title} ({})", uri.host)
                    .encode_utf16()
                    .collect();
            }
        }
        // 0370..03ac keeps the previously formatted text.
        format!("🔗 {title} | ")
            .encode_utf16()
            .chain(body)
            .collect()
    }
}

// StringUtils.A0J tests Java Character.isWhitespace plus ZERO WIDTH SPACE.
fn blank(c: char) -> bool {
    matches!(c,'\u{9}'..='\u{d}'|'\u{1c}'..=' '|'\u{1680}'|'\u{2000}'..='\u{2006}'|'\u{2008}'..='\u{200b}'|'\u{2028}'|'\u{2029}'|'\u{205f}'|'\u{3000}')
}

impl ReminderLink<'_> {
    fn display_title(&self) -> Option<Cow<'_, str>> {
        // StringUtils.A0H 000a..0088 checks for a further character
        // after the requested one before appending an ellipsis.
        let text = self.title;
        let max = self.title_limit;
        if max <= 0 || text.encode_utf16().count() <= max as usize {
            return Some(Cow::Borrowed(text));
        }
        let max = max as usize;
        let end = if text.is_ascii() && !text.contains("\r\n") {
            max
        } else {
            let mut ends = self.character_ends.iter().copied().peekable();
            let mut count = 0;
            let mut units = 0;
            let mut cut = None;
            for (offset, c) in text.char_indices() {
                units += c.len_utf16();
                if ends.peek() == Some(&units) {
                    ends.next();
                    count += 1;
                    if count == max {
                        cut = Some(offset + c.len_utf8());
                    }
                }
            }
            if ends.next().is_some() || self.character_ends.last() != Some(&units) {
                return None;
            }
            if count <= max {
                return Some(Cow::Borrowed(text));
            }
            cut?
        };
        Some(Cow::Owned(format!("{}…", &text[..end])))
    }
}

struct Uri<'a> {
    scheme: &'a str,
    host: &'a str,
    last: &'a str,
    code: Option<&'a str>,
}
impl<'a> Uri<'a> {
    // Plain hierarchical URI subset of android.net.Uri used by HOD.A00.
    fn parse(url: &'a str) -> Option<Self> {
        let (scheme, rest) = url.split_once("://")?;
        let rest = rest.split('#').next()?;
        let (path, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (authority, path) = path.split_once('/').unwrap_or((path, ""));
        let authority = authority.rsplit('@').next()?;
        let host = match authority.rsplit_once(':') {
            Some((host, port)) if port.bytes().all(|b| b.is_ascii_digit()) => host,
            _ => authority,
        };
        let last = path.rsplit('/').find(|v| !v.is_empty()).unwrap_or("");
        let code = query.split('&').find_map(|entry| {
            let (key, value) = entry.split_once('=').unwrap_or((entry, ""));
            (key == "code").then_some(value)
        });
        Some(Self {
            scheme,
            host,
            last,
            code,
        })
    }
    // Hc5.A02 checks nonempty HOD.A00("chat"). Fwt.A1V and Fwu.A1W
    // use String.equals. An explicitly empty code blocks path fallback.
    fn chat_invite(&self) -> bool {
        match (self.scheme, self.host) {
            ("whatsapp", "chat") => !self.code.unwrap_or(self.last).is_empty(),
            ("http" | "https", "chat.whatsapp.com") => !self.last.is_empty(),
            ("http" | "https", "whatsapp.com") if self.last == "chat" => {
                self.code.is_some_and(|v| !v.is_empty())
            }
            _ => false,
        }
    }
}
// Android 2.26.43.72 JZv.<clinit> lists A00 through A08.
// 1xV.A00 checks ASCII before comparing an exact lowercase host.
fn listed_host(host: &str) -> bool {
    host.is_ascii()
        && matches!(
            host.to_ascii_lowercase().as_str(),
            "facebook.com"
                | "www.facebook.com"
                | "m.facebook.com"
                | "fbwat.ch"
                | "www.fbwat.ch"
                | "fb.watch"
                | "www.fb.watch"
                | "instagram.com"
                | "www.instagram.com"
                | "streamable.com"
                | "www.streamable.com"
                | "lassovideos.com"
                | "www.lassovideos.com"
                | "netflix.com"
                | "www.netflix.com"
                | "sharechat.com"
                | "www.sharechat.com"
                | "youtube.com"
                | "youtu.be"
                | "www.youtube.com"
                | "m.youtube.com"
                | "tiktok.com"
                | "www.tiktok.com"
                | "vm.tiktok.com"
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    fn label(link: ReminderLink<'_>) -> String {
        let ctx = ReminderContext {
            link: Some(link),
            ..Default::default()
        };
        String::from_utf16(&ctx.decorate_en("body".encode_utf16().collect())).unwrap()
    }
    fn link(url: &str) -> ReminderLink<'_> {
        ReminderLink {
            raw_body: url,
            url: Some(url),
            title: "Preview",
            detected: true,
            invite_labels: true,
            show_host: true,
            ..Default::default()
        }
    }
    #[test]
    fn status_reply_precedes_link_and_keeps_units() {
        let mut ctx = ReminderContext {
            kind: 0,
            quoted_chat_type: Some(5),
            status_replies: true,
            link: Some(link("https://youtube.com")),
        };
        let mut expected: Vec<_> = "Status reply: \"".encode_utf16().collect();
        expected.extend([0xd83d, 34]);
        assert_eq!(ctx.decorate_en(vec![0xd83d]), expected);
        for (kind, chat, on) in [
            (103, Some(5), true),
            (1, None, true),
            (0, Some(4), true),
            (0, Some(5), false),
        ] {
            ctx.kind = kind;
            ctx.quoted_chat_type = chat;
            ctx.status_replies = on;
            assert_eq!(
                String::from_utf16(&ctx.decorate_en(vec![])).unwrap(),
                "🔗 Preview (youtube.com)"
            );
        }
    }
    #[test]
    fn invite_routes_are_exact_and_do_not_disclose_debug_text() {
        for url in [
            "whatsapp://chat?code=fixture",
            "whatsapp://chat/fixture",
            "https://chat.whatsapp.com/fixture",
            "http://whatsapp.com/chat?code=fixture",
        ] {
            let mut l = link(url);
            assert_eq!(
                label(l),
                format!("👥 Sent a group invite: Preview | 🔗 {url}")
            );
            l.invite_type = 1;
            assert_eq!(
                label(l),
                format!("👥 Sent a community invite: Preview | 🔗 {url}")
            );
            assert!(!format!("{l:?}").contains("fixture"));
            l.invite_labels = false;
            assert_eq!(label(l), "🔗 Preview | body");
        }
        for url in [
            "whatsapp://chat/path?code=",
            "https://chat.whatsapp.com/",
            "https://CHAT.whatsapp.com/fixture",
            "https://whatsapp.com/chat?code=&code=x",
            "https://chat.whatsapp.com.invalid/a",
            "https://whatsapp.com/chat#?code=x",
        ] {
            assert_eq!(label(link(url)), "🔗 Preview | body");
        }
    }
    #[test]
    fn host_requires_exact_ascii_and_standalone_link() {
        let mut l = link("https://WWW.YouTube.com:443/foo");
        assert_eq!(label(l), "🔗 Preview (WWW.YouTube.com)");
        l.raw_body = "prefixed";
        assert_eq!(label(l), "🔗 Preview | body");
        for url in [
            "https://youtube.com.evil.invalid",
            "https://é.youtube.com",
            "https://youtube.com@other.invalid",
            "https://youtube.com.",
        ] {
            assert_eq!(label(link(url)), "🔗 Preview | body");
        }
        l.suppressed = true;
        assert_eq!(label(l), "body");
        l.suppressed = false;
        l.detected = false;
        assert_eq!(label(l), "body");
    }
    #[test]
    fn title_boundaries_and_blank_detection() {
        let mut l = link("https://example.invalid");
        l.title = "\u{200b}\n ";
        assert_eq!(label(l), "body");
        l.title = "\u{a0}";
        assert_eq!(label(l), "🔗 \u{a0} | body");
        l.title_limit = 1;
        l.title = "😀x";
        for bad in [&[][..], &[1, 3], &[2], &[2, 2, 3]] {
            l.character_ends = bad;
            assert_eq!(label(l), "body");
        }
        l.character_ends = &[2, 3];
        assert_eq!(label(l), "🔗 😀… | body");
        l.title_limit = 2;
        assert_eq!(label(l), "🔗 😀x | body");
        l.title = "abcdef";
        assert_eq!(label(l), "🔗 ab… | body");
    }
}
