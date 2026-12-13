//! Final notification formatting in Android 2.26.43.72 1xU.A0N.
use super::{ReminderContext, ReminderPreview, ReminderTextStep, message_mask};

impl ReminderPreview<'_> {
    /// Supply to message_body_en using the same preview. Runs when the
    /// Context step is reached, after local text and mention formatting.
    /// special_chat and special_author are the two 0x9.A03 checks for
    /// the chat and B6q author. The latter can differ from B6v.
    /// Supply 18U.A0A flags and the local Boolean settings reader.
    pub fn android_formatter<'a>(
        self,
        context: ReminderContext<'a>,
        special_chat: bool,
        special_author: bool,
        flags: u64,
        mut enabled: impl FnMut(u32) -> bool + 'a,
    ) -> impl FnMut(ReminderTextStep, Vec<u16>) -> Option<Vec<u16>> + 'a {
        let from_me = self.from_me;
        move |step, body| {
            if step != ReminderTextStep::Context {
                return Some(body);
            }
            let mut text = context.decorate_en(body);
            // 1eC.A0A, DD4.A08 and A0D (stable settings snapshot).
            if !from_me && (special_author || special_chat) && enabled(0x30fb) && enabled(0x2aea) {
                text = strip_headings(text, enabled(0x34da));
            }
            // 27O.A00 and 18U.A0h check bit 47 before setting 0x56cd.
            if flags & (1 << 47) != 0 && enabled(0x56cd) {
                text = message_mask::conceal(text);
            }
            Some(text)
        }
    }
}

// Ici.A01 and Ick.A02 accept H1 alone or JQ6's H1 through H4.
// A literal space must precede at least one non-LF unit.
fn strip_headings(mut text: Vec<u16>, multiple: bool) -> Vec<u16> {
    let mut write = 0;
    let mut start = 0;
    while start < text.len() {
        let end = text[start..]
            .iter()
            .position(|&u| u == 10)
            .map_or(text.len(), |n| start + n + 1);
        let line = &text[start..end];
        let hashes = line.iter().take(5).take_while(|&&u| u == 35).count();
        let skip = if (1..=if multiple { 4 } else { 1 }).contains(&hashes)
            && line.get(hashes) == Some(&32)
            && line.get(hashes + 1).is_some_and(|&u| u != 10)
        {
            hashes + 1
        } else {
            0
        };
        text.copy_within(start + skip..end, write);
        write += end - start - skip;
        start = end;
    }
    text.truncate(write);
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::call_log::ReminderContent;
    fn preview() -> ReminderPreview<'static> {
        ReminderPreview {
            content: ReminderContent::Message,
            generic: false,
            from_me: false,
            sender: None,
            chat: None,
        }
    }
    #[test]
    fn line_start_and_content_rules() {
        let input =
            "# one\n## two\n### three\n#### four\n##### five\n# \n#  \n#\tx\n # x\n# 😀\n# ";
        let render = |multiple| {
            String::from_utf16(&strip_headings(input.encode_utf16().collect(), multiple)).unwrap()
        };
        assert_eq!(
            render(true),
            "one\ntwo\nthree\nfour\n##### five\n# \n \n#\tx\n # x\n😀\n# "
        );
        assert_eq!(
            render(false),
            "one\n## two\n### three\n#### four\n##### five\n# \n \n#\tx\n # x\n😀\n# "
        );
    }
    #[test]
    fn settings_are_lazy_and_direction_is_independent_of_spoilers() {
        let mut p = preview();
        let mut keys = Vec::new();
        let body = "## ||hidden||";
        let show = |v: Vec<u16>| String::from_utf16(&v).unwrap();
        {
            let mut apply =
                p.android_formatter(ReminderContext::default(), false, true, 1 << 47, |k| {
                    keys.push(k);
                    true
                });
            assert_eq!(
                show(apply(ReminderTextStep::Ordinary, body.encode_utf16().collect()).unwrap()),
                body
            );
            assert_eq!(
                show(apply(ReminderTextStep::Context, body.encode_utf16().collect()).unwrap()),
                "⠁⠂⠃⠄⠅⠆⠇"
            );
        }
        assert_eq!(keys, [0x30fb, 0x2aea, 0x34da, 0x56cd]);
        p.from_me = true;
        let mut apply = p.android_formatter(ReminderContext::default(), true, true, 1 << 47, |k| {
            assert_eq!(k, 0x56cd);
            true
        });
        assert_eq!(
            show(apply(ReminderTextStep::Context, body.encode_utf16().collect()).unwrap()),
            "## ⠁⠂⠃⠄⠅⠆⠇"
        );
    }
}
