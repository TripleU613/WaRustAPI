//! Android 2.26.43.72 B0g bindings and default English reminder candidates.
use super::{ReminderCandidate, ReminderContext, ReminderFormatter, ReminderPreview};

/// Build-local provider and the actual owner of its B0g method.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReminderRenderer {
    /// Identifier passed to 00T.A03.
    pub provider: u32,
    /// Concrete class, excluding the LX/ prefix and semicolon.
    pub class: &'static str,
    /// Class declaring B0g. Several subclasses inherit this method.
    pub owner: &'static str,
}

/// Resolved local message fields and label settings. Text is private.
#[derive(Clone, Copy, Default)]
pub struct ReminderRenderInputs<'a> {
    /// 18U.A0m or 1g1.Avu for text. For media, the source caption
    /// (1eQ.Ase), contact name, location name or event title.
    pub text: Option<&'a str>,
    /// Optional 18U.A0W override. For kind 126, supply only for 7M1.
    pub alternate: Option<&'a str>,
    /// Present when COt.A04 matches. Use an empty string for null Cqz.Avq.
    pub extra: Option<&'a str>,
    /// 6q6.A02 question metadata.
    pub question: bool,
    /// Dwl.A0v for the missed call label.
    pub missed_kind: Option<i32>,
    /// 18U.A0a for revoked messages.
    pub channel: bool,
    /// 0Dn.A0l for status mentions.
    pub group: bool,
    /// CAS.A01 result for expanded labels.
    pub expanded: bool,
    /// CAS.A00 result for photo and video wording.
    pub sent_media: bool,
    /// Cr0.A01 or D6w.Avq. An empty result is distinct from null.
    pub resolved: Option<&'a str>,
    /// 6qC.A07 formatted duration for positive 1eQ.Asl, otherwise None.
    pub duration: Option<&'a str>,
    /// Raw 1eQ.Asl seconds, used when no formatted duration was supplied.
    pub duration_seconds: Option<i32>,
    /// BUa with the order_status discriminator.
    pub order_status: bool,
    /// Location icon selection from feature 0x722a.
    pub round_pin: bool,
    /// ADc.A05 music support.
    pub music_supported: Option<bool>,
    /// Feature 0x67fa for event invitations.
    pub event_level: Option<i32>,
    /// Additional local values for the selected formatter, if available.
    pub detail: Option<super::ReminderDetail<'a>>,
    /// B3p.A00 returned a record.
    pub has_record: bool,
}

impl std::fmt::Debug for ReminderRenderInputs<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReminderRenderInputs([redacted])")
    }
}

impl ReminderFormatter {
    /// Resolve the selected renderer including the default for empty slots.
    /// Unknown identifiers supplied outside for_kind yield None.
    pub fn renderer(self) -> Option<ReminderRenderer> {
        binding(self.assigned.unwrap_or(Self::DEFAULT_PROVIDER))
    }
}

// 00T.A03/A04 -> 1Uw.A00: bits 14..20 choose the factory,
// low 14 bits choose its case. See the 2.26.43.72 reminder-factory
// bundles and constructor helpers. BWu/BWv and BWy/BWz inherit B0g.
fn binding(provider: u32) -> Option<ReminderRenderer> {
    let (class, owner) = match provider {
        0x797 => ("2It", "2It"),
        0x798 => ("2Iu", "2Iu"),
        0x799 => ("2Iv", "2Iv"),
        0xfcc => ("2Ir", "2Ir"),
        0x12e4 => ("2Im", "2Im"),
        0x13ed => ("6Et", "6Et"),
        0x18f2 => ("Cqr", "Cqr"),
        0x18f3 => ("Cqh", "Cqh"),
        0x18f4 => ("BWu", "Cqn"),
        0x18f5 => ("Cql", "Cql"),
        0x196e => ("Cqv", "Cqv"),
        0x196f => ("BWv", "Cqn"),
        0x1cc8 => ("2Iz", "2Iz"),
        0x404d => ("2In", "2In"),
        0x411e => ("Cqx", "Cqx"),
        0x411f => ("2Io", "2Io"),
        0x4120 => ("2Ip", "2Ip"),
        0x4121 => ("2Iq", "2Iq"),
        0x419c => ("2J1", "2J1"),
        0x41a9 => ("Cqw", "Cqw"),
        0x43b9 => ("2J0", "2J0"),
        0xc212 => ("Cqq", "Cqq"),
        0xc213 => ("Adl", "Adl"),
        0xc214 => ("4Or", "4Or"),
        0xc215 => ("6El", "6El"),
        0xc216 => ("Cqk", "Cqk"),
        0xc26c => ("6Eq", "6Eq"),
        0xc26d => ("6Er", "6Er"),
        0xc26e => ("6Eo", "6Eo"),
        0xc26f => ("6Es", "6Es"),
        0xc279 => ("6Ep", "6Ep"),
        0xc27a => ("6Em", "6Em"),
        0x10174 => ("6En", "6En"),
        0x1028e => ("2Il", "2Il"),
        0x141d0 => ("Adj", "Adj"),
        0x183c4 => ("Cqg", "Cqg"),
        0x183c5 => ("2Ix", "2Ix"),
        0x183d1 => ("BWy", "Cqy"),
        0x183d2 => ("BWz", "Cqy"),
        0x183d3 => ("Cqs", "Cqs"),
        0x183d4 => ("Cqo", "Cqo"),
        0x183d5 => ("Adh", "Adh"),
        0x183d6 => ("Adk", "Adk"),
        0x183d7 => ("Cqm", "Cqm"),
        0x183d8 => ("Cqt", "Cqt"),
        0x183d9 => ("BTC", "BTC"),
        0x183db => ("Cqi", "Cqi"),
        0x183de => ("Cqf", "Cqf"),
        0x183e0 => ("Adi", "Adi"),
        0x183e2 => ("Cqj", "Cqj"),
        0x183e3 => ("Cqp", "Cqp"),
        0x1c123 => ("2Iw", "2Iw"),
        0x1c1c8 => ("2Is", "2Is"),
        0x1c29e => ("2Ik", "2Ik"),
        0x1c29f => ("2Iy", "2Iy"),
        0x24252 => ("Cqu", "Cqu"),
        _ => return None,
    };
    Some(ReminderRenderer {
        provider,
        class,
        owner,
    })
}

impl ReminderContext<'_> {
    /// Lazy fallback for message_body_en. Delegate only unported branches
    /// and unavailable required inputs. Generic previews skip resolution.
    pub fn builtin_fallback<'a>(
        self,
        preview: ReminderPreview<'_>,
        input: ReminderRenderInputs<'a>,
        mut other: impl FnMut(ReminderRenderer) -> Option<ReminderCandidate> + 'a,
    ) -> impl FnOnce() -> ReminderCandidate + 'a {
        let outgoing = preview.from_me;
        self.message_fallback(move |id| {
            let renderer = binding(id)?;
            renderer
                .candidate_en(outgoing, input)
                .or_else(|| other(renderer))
        })
    }
}

impl ReminderRenderer {
    /// B0g result before context formatting and truncation. None delegates
    /// unresolved renderers. Skip is an explicit Android 6Ek result.
    pub fn candidate_en(
        self,
        outgoing: bool,
        input: ReminderRenderInputs<'_>,
    ) -> Option<ReminderCandidate> {
        use ReminderCandidate::{Skip, Text};
        // Cr0.Avq delegates to COR.A0L for these interactive renderers.
        // Keep an explicitly resolved value (including empty) for overrides.
        let caption = match (self.owner, input.resolved, input.detail) {
            (
                "Cqh" | "Cqr" | "Cql" | "Cqm" | "Cqs",
                None,
                Some(super::ReminderDetail::Interactive(parts)),
            ) => Some(parts.compose()),
            (
                "Cqh" | "Cqr" | "Cql" | "Cqm" | "Cqs",
                None,
                Some(super::ReminderDetail::InteractiveSource(source)),
            ) => source.resolve()?,
            _ => None,
        };
        let input = ReminderRenderInputs {
            resolved: input.resolved.or(caption.as_deref()),
            ..input
        };
        let s = match self.owner {
            "Cqf" => return Some(Skip),
            "Cqg" => input.text.unwrap_or_default(),
            "2Ix" => input.text?,
            "Cqk" => return Some(Text(input.ordinary())),
            // 2Im.B0g 0014..004c, Dwl.A0v and resources 0x7f12138c/d, 13a4/6.
            "2Im" => match input.missed_kind? {
                0 => "Missed voice call",
                1 => "Missed video call",
                2 => "Missed group voice call",
                _ => "Missed group video call",
            },
            // 2Iw.B0g 001c..004c, 0x7f123f9e through 0x7f123fa1.
            "2Iw" => match (outgoing, input.channel) {
                (true, true) => "You deleted this update",
                (true, false) => "You deleted this message",
                (false, true) => "This update was deleted",
                (false, false) => "This message was deleted",
            },
            "2Iz" => {
                if input.group {
                    "Mentioned your group privately in a status"
                } else {
                    "Mentioned you privately in their status"
                }
            }
            "2Iu" => {
                if outgoing {
                    "You canceled a payment request"
                } else {
                    "A payment request to you was canceled"
                }
            }
            "2Iv" => {
                if outgoing {
                    "You declined a payment request"
                } else {
                    "Your payment request was declined"
                }
            }
            "2It" => "Invites you to set up payments so you can send and receive money on WhatsApp",
            "2Io" => "📍 Sent a live location request",
            "2Ip" => "Phone number request",
            "2Iq" => "Share phone number",
            "2Ir" => "👥 WhatsApp group invite",
            "6El" => "Unsupported message. Tap for more info.",
            "4Or" => "Unknown message type",
            "6Em" => "📡 Channel follow invite",
            "6En" => "📡 Channel admin invite",
            "6Eo" => "① Text",
            "6Eq" => {
                if input.expanded {
                    "① Sent a view once voice message"
                } else {
                    "① Voice message"
                }
            }
            // 6Er/6Es.B0g select A01 before consulting CAS.A00.
            "6Er" => {
                if input.expanded {
                    "① Sent a view once photo"
                } else if input.sent_media {
                    "① Sent a photo"
                } else {
                    "① Photo"
                }
            }
            "6Es" => {
                if input.expanded {
                    "① Sent a view once video"
                } else if input.sent_media {
                    "① Sent a video"
                } else {
                    "① Video"
                }
            }
            "Adh" => {
                if input.expanded {
                    "💟 Sent a sticker pack"
                } else {
                    "💟 Sticker pack"
                }
            }
            "Cqi" if input.has_record => return Some(Skip),
            "Cqi" => "Waiting for this message. This may take a while.",
            "6Ep" if input.event_level? < 2 => return Some(Skip),
            "6Ep" => return Some(Text(format!("🗓 invited you to an event: {}", input.text?))),
            "Adj" => match (input.music_supported?, input.sent_media) {
                (false, _) => "Unsupported message. Tap for more info.",
                (true, true) => "🎵 Sent music",
                (true, false) => "🎵 Music",
            },
            "Cqh" => input.resolved.unwrap_or_default(),
            "Cqr" if input.order_status => input.resolved.unwrap_or_default(),
            "Cqp" => return Some(Text(input.contact())),
            "6Et" | "2In" | "2J1" | "2J0" | "Adl" | "Cqy" => {
                return input.detail?.attachment(self.owner, input).map(Text);
            }
            "2Ik" | "2Iy" | "2Is" | "BTC" | "Cqw" | "Cqu" | "Cqj" | "Adi" | "Adk" => {
                return input.detail?.candidate(self.owner, input);
            }
            _ => return input.media(self.owner).map(Text),
        };
        Some(Text(s.to_owned()))
    }
}

pub(super) fn caption_value(
    caption: Option<&str>,
    icon: &str,
    label: &str,
    question: bool,
) -> String {
    // CMU.A02 calls A01 before adding either prefix. As at the public
    // String boundary, a split surrogate becomes U+FFFD.
    let mut value = format!("{}{icon} ", if question { "❓" } else { "" });
    if let Some(caption) = caption.filter(|s| !s.is_empty()) {
        let units = crate::model::notification_text::limit(caption.encode_utf16()).0;
        value.push_str(&String::from_utf16_lossy(&units));
    } else {
        value.push_str(label);
    }
    value
}

// 0Fv.A01 via 0Cf.A0R.
pub(super) fn android_space(c: char) -> bool {
    matches!(c, '\u{a0}' | '\u{2007}' | '\u{202f}')
        || u16::try_from(c).is_ok_and(super::message_mask::whitespace)
}

impl ReminderRenderInputs<'_> {
    // Cqp.A00 uses StringUtils.A0F with 0x80 code points.
    fn contact(self) -> String {
        let name = self.text.map(|s| s.chars().take(128).collect::<String>());
        match (self.expanded, name.as_deref()) {
            (true, None | Some("")) => "👤 Sent a contact".into(),
            (true, Some(s)) => format!("👤 Sent a contact: {s}"),
            (false, s) => format!("👤 {}", s.unwrap_or("Contact")),
        }
    }

    fn media(self, owner: &str) -> Option<String> {
        let source = self.alternate.filter(|s| !s.is_empty()).or(self.text);
        let sent = self.sent_media;
        let pin = if self.round_pin { "📍" } else { "📌" };
        let photo = if sent { "Sent a photo" } else { "Photo" };
        let gif = if sent { "Sent a GIF" } else { "GIF" };
        let (caption, icon, label, question) = match owner {
            "Cql" => (self.resolved, "🛒", "Product", false),
            // Only supply A0W for 7M1 in 2Il.B0g.
            "2Il" => (
                self.alternate,
                "📄",
                "Attachment blocked by Strict account settings",
                false,
            ),
            "Cqr" => (self.resolved, "📷", photo, false),
            "Cqq" => (self.extra.or(source), "📷", photo, self.question),
            "Cqs" => (self.resolved.or(source), "👾", gif, self.question),
            "Cqo" => (source, "👾", gif, self.question),
            "Cqn" => (
                self.resolved.or(self.text),
                pin,
                if sent { "Sent a location" } else { "Location" },
                false,
            ),
            "Cqv" => (
                self.text,
                pin,
                if sent {
                    "Sharing live location"
                } else {
                    "Live location"
                },
                false,
            ),
            "Cqx" => (
                None,
                "🎥",
                if self.expanded {
                    "Sent a video note"
                } else {
                    "Video note"
                },
                false,
            ),
            "Cqt" | "Cqm" => {
                let value = if owner == "Cqt" {
                    self.extra.or(source)
                } else {
                    self.resolved
                };
                (
                    value,
                    "🎥",
                    if sent { "Sent a video" } else { "Video" },
                    self.question,
                )
            }
            _ => return None,
        };
        let mut value = caption_value(caption, icon, label, question);
        let video = matches!(owner, "Cqt" | "Cqm");
        if (video || owner == "Cqx")
            && let Some(duration) = self.media_duration(false)
        {
            value.push_str(&format!(" ({duration})"));
        }
        // C8j.A00 appends a separator even with no duration, then trims.
        if video {
            value.truncate(value.trim_end_matches(android_space).len());
        }
        Some(value)
    }

    pub(super) fn ordinary(self) -> String {
        // Cqk.B0g 0008..00c2. Only the COt.A04 branch trims.
        // 0Fv.A01 uses Java whitespace OR space characters.
        let text = self.text.unwrap_or_default();
        let value = if let Some(extra) = self.extra {
            format!("{text}\n{extra}")
                .trim_matches(android_space)
                .to_owned()
        } else {
            self.alternate
                .filter(|v| !v.is_empty())
                .unwrap_or(text)
                .to_owned()
        };
        if self.question {
            format!("❓ {value}")
        } else {
            value
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ReminderCandidate::{Skip, Text};

    fn render(
        kind: i32,
        outgoing: bool,
        input: ReminderRenderInputs<'_>,
    ) -> Option<ReminderCandidate> {
        ReminderFormatter::for_kind(kind)
            .renderer()
            .unwrap()
            .candidate_en(outgoing, input)
    }

    #[test]
    fn separates_unported_from_skip_and_text() {
        let input = ReminderRenderInputs {
            text: Some("example"),
            missed_kind: Some(0),
            event_level: Some(2),
            music_supported: Some(true),
            ..Default::default()
        };
        let mut counts = [0; 3];
        let mut providers = std::collections::BTreeSet::new();
        for k in 0..154 {
            let r = ReminderFormatter::for_kind(k).renderer().unwrap();
            providers.insert(r.provider);
            let input = ReminderRenderInputs {
                detail: super::super::message_details::sample(r.owner),
                ..input
            };
            counts[match r.candidate_en(false, input) {
                Some(Text(_)) => 0,
                Some(Skip) => 1,
                Some(ReminderCandidate::Other) => panic!("unexpected non-text candidate"),
                None => 2,
            }] += 1;
        }
        assert_eq!(providers.len(), 56);
        assert_eq!(counts, [72, 82, 0]);
        assert!(render(10, false, Default::default()).is_none());
        assert!(render(25, false, Default::default()).is_none());
        assert!(matches!(
            render(
                11,
                false,
                ReminderRenderInputs {
                    has_record: true,
                    ..input
                }
            ),
            Some(Skip)
        ));
    }

    #[test]
    fn ordinary_preview_preserves_override_unless_extra_present() {
        let mut input = ReminderRenderInputs {
            text: Some("\u{2007}original"),
            alternate: Some(" private "),
            question: true,
            ..Default::default()
        };
        assert!(!format!("{input:?}").contains("private"));
        assert!(matches!(render(0,false,input),Some(Text(s)) if s=="❓  private "));
        input.extra = Some("tail\u{202f}");
        assert!(matches!(render(0,false,input),Some(Text(s)) if s=="❓ original\ntail"));
        input.extra = None;
        input.alternate = Some("");
        assert!(matches!(render(0,false,input),Some(Text(s)) if s=="❓ \u{2007}original"));
    }

    #[test]
    fn selects_direction_and_prioritizes_expanded_labels() {
        let input = ReminderRenderInputs {
            channel: true,
            sent_media: true,
            expanded: true,
            ..Default::default()
        };
        for (k, outgoing, label) in [
            (15, true, "You deleted this update"),
            (64, false, "This update was deleted"),
            (42, false, "① Sent a view once photo"),
            (43, true, "① Sent a view once video"),
        ] {
            assert!(matches!(render(k,outgoing,input),Some(Text(s)) if s==label));
        }
    }
}
