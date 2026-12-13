//! Audio preview decisions from the local Android 2.26.43.72 message and preferences.
use super::{ReminderDetail, ReminderRenderInputs};
use std::borrow::Cow;

/// BrC trigger state. This does not initiate transcription.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TranscriptTrigger {
    /// BrC.A04, transcription unavailable.
    None,
    /// BrC.A03, user action required.
    Manual,
    /// BrC.A02, eligible for additional preview checks.
    Automatic,
}

/// One stable read of IXK preferences, device capability and feature values.
/// The default leaves transcription disabled.
#[derive(Clone, Copy, Default, Debug)]
pub struct ReminderTranscription {
    /// IXK.A0M feature 0xb4a.
    pub available: bool,
    /// voice_message_transcription_enabled preference.
    pub enabled: bool,
    /// Engine selection 0x1b73 from IXK.A07.
    pub engine_id: i32,
    /// CII.A00, the local speech recognizer capability.
    pub recognizer_available: bool,
    /// speech_recognizer_callback_error_count preference.
    pub callback_errors: i32,
    /// Ja2.A09 limit. A nonpositive value disables the error threshold.
    pub error_limit: i32,
    /// Whether voice_message_transcription_global_language is non-null.
    pub has_language: bool,
    /// Feature 0x1a98, allowing automatic mode.
    pub automatic: bool,
    /// Feature 0x367d, enabling the saved trigger mode.
    pub use_preference: bool,
    /// voice_message_transcription_trigger_mode, zero when unset.
    pub trigger_mode: i32,
    /// Feature 0x367c, the fallback when the preference is unset.
    pub default_automatic: bool,
    /// Ja2.A07, checked before including preview text.
    pub show_preview: bool,
    /// Feature 0x8f57 suppresses the transcript.
    pub suppress_preview: bool,
    /// Feature 0x8f58, positive grapheme count or unlimited.
    pub preview_limit: i32,
}

impl ReminderTranscription {
    /// Resolve the IXK.A08 branch without touching device settings.
    pub fn trigger(self) -> TranscriptTrigger {
        use TranscriptTrigger::{Automatic, Manual, None};
        if !self.available || !self.enabled || !self.language_ready() {
            return None;
        }
        // IXK.A08 0022..0032 short-circuits before reading the preference.
        if !self.automatic {
            return Manual;
        }
        if !self.use_preference {
            return Automatic;
        }
        match self.trigger_mode {
            2 => Automatic,
            0 if self.default_automatic => Automatic,
            _ => Manual,
        }
    }

    fn language_ready(self) -> bool {
        // IXK.A07 001c..0072 maps 0 to SPEECH_RECOGNIZER, 2 to COMBINED.
        // Jpb.A01 falls back to UNITY for unavailable or failing recognizers.
        // Only SPEECH_RECOGNIZER maps to 02X.A00 in JXw.A00.
        let recognizer = self.engine_id == 0
            && self.recognizer_available
            && (self.callback_errors == 0
                || self.error_limit <= 0
                || self.callback_errors <= self.error_limit);
        // IXK.A0M 004e jumps to true on A00. IXK.A0G also requires A00,
        // so with an unchanged engine the set-intersection path is unreachable.
        // The remaining branch checks IXK.A09 for null, not for empty text.
        recognizer || self.has_language
    }
}

/// Message-local Adl source. The optional settings snapshot controls only
/// whether an existing transcript may appear in the local preview.
#[derive(Clone, Copy, Default)]
pub struct ReminderAudio<'a> {
    /// 18U.A05, one for a voice message.
    pub subtype: i32,
    /// Exact 1eQ.Asz value, including parameters.
    pub mime: Option<&'a str>,
    /// Existing 8tC.A0m transcript.
    pub transcript: Option<&'a str>,
    /// Missing preferences leave transcript display disabled.
    pub settings: Option<&'a ReminderTranscription>,
}

impl std::fmt::Debug for ReminderAudio<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReminderAudio([redacted])")
    }
}

impl<'a> ReminderAudio<'a> {
    pub(super) fn resolve(self, expanded: bool) -> ReminderDetail<'a> {
        // Adl.A00 0004 and 0128. For non-1 subtypes with exact Opus MIME,
        // Jzu.A01 accepts !1dX.A0a and Jzu.A00 accepts the opposite branch.
        let voice = self.subtype == 1 || (expanded && self.mime == Some("audio/ogg; codecs=opus"));
        let settings = self.settings.copied().unwrap_or_default();
        // Adl.A00 007a..00de. A supplied transcript alone is insufficient.
        let transcript = self.transcript.filter(|s| {
            !s.is_empty()
                && settings.trigger() == TranscriptTrigger::Automatic
                && settings.show_preview
                && !settings.suppress_preview
        });
        ReminderDetail::Audio {
            voice,
            transcript,
            limit: usize::try_from(settings.preview_limit).unwrap_or_default(),
        }
    }
}

impl<'a> ReminderRenderInputs<'a> {
    pub(super) fn media_duration(self, audio: bool) -> Option<Cow<'a, str>> {
        if let Some(value) = self.duration {
            return Some(Cow::Borrowed(value));
        }
        let seconds = self.duration_seconds?;
        // Adl.A00 0020 tests zero, C8j.A00 0040 and Cqx.A00 000c require positive.
        if seconds == 0 || (!audio && seconds < 0) {
            return None;
        }
        // 6qC.A07 passes false for colon substitution. A0M chooses CLDR
        // keys 0xdd and 0xde. Negative inputs skip both division branches.
        let value = if seconds >= 3600 {
            format!(
                "{}:{:02}:{:02}",
                seconds / 3600,
                seconds / 60 % 60,
                seconds % 60
            )
        } else if seconds >= 60 {
            format!("{}:{:02}", seconds / 60, seconds % 60)
        } else {
            format!("0:{seconds:02}")
        };
        Some(Cow::Owned(value))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{ReminderCandidate, ReminderFormatter};
    use super::*;

    fn render(kind: i32, input: ReminderRenderInputs<'_>) -> String {
        let Some(ReminderCandidate::Text(value)) = ReminderFormatter::for_kind(kind)
            .renderer()
            .unwrap()
            .candidate_en(false, input)
        else {
            panic!("missing preview {kind}")
        };
        value
    }

    fn enabled() -> ReminderTranscription {
        ReminderTranscription {
            available: true,
            enabled: true,
            has_language: true,
            automatic: true,
            show_preview: true,
            ..Default::default()
        }
    }

    #[test]
    fn exact_opus_only_changes_expanded_voice_wording() {
        for (subtype, mime, expanded, expected) in [
            (0, "audio/ogg; codecs=opus", true, "🎤 Sent a voice message"),
            (0, "audio/ogg; codecs=opus", false, "🎵 Voice message"),
            (0, "audio/ogg;codecs=opus", true, "🎵 Sent an audio file"),
            (0, "audio/ogg; codecs=Opus", true, "🎵 Sent an audio file"),
            (1, "audio/mpeg", false, "🎤 Voice message"),
            (1, "audio/mpeg", true, "🎤 Sent a voice message"),
        ] {
            let source = ReminderAudio {
                subtype,
                mime: Some(mime),
                transcript: Some("hidden"),
                settings: None,
            };
            assert_eq!(
                render(
                    2,
                    ReminderRenderInputs {
                        expanded,
                        detail: Some(ReminderDetail::AudioSource(source)),
                        ..Default::default()
                    }
                ),
                expected
            );
            assert!(!format!("{source:?}").contains("hidden"));
        }
    }

    #[test]
    fn trigger_preference_only_when_feature_and_setting_allow_it() {
        use TranscriptTrigger::{Automatic, Manual, None};
        for (automatic, use_preference, trigger_mode, default_automatic, want) in [
            (false, true, 2, true, Manual),
            (true, false, 1, false, Automatic),
            (true, true, 2, false, Automatic),
            (true, true, 1, true, Manual),
            (true, true, 0, true, Automatic),
            (true, true, 0, false, Manual),
            (true, true, 3, true, Manual),
            (true, true, -1, true, Manual),
        ] {
            let config = ReminderTranscription {
                automatic,
                use_preference,
                trigger_mode,
                default_automatic,
                ..enabled()
            };
            assert_eq!(config.trigger(), want);
            assert_eq!(
                ReminderTranscription {
                    enabled: false,
                    ..config
                }
                .trigger(),
                None
            );
            assert_eq!(
                ReminderTranscription {
                    available: false,
                    ..config
                }
                .trigger(),
                None
            );
        }
    }

    #[test]
    fn engine_fallback_and_language_preference() {
        let config = ReminderTranscription {
            recognizer_available: true,
            has_language: false,
            callback_errors: 3,
            error_limit: 3,
            ..enabled()
        };
        assert_eq!(config.trigger(), TranscriptTrigger::Automatic);
        for changed in [
            ReminderTranscription {
                callback_errors: 4,
                ..config
            },
            ReminderTranscription {
                recognizer_available: false,
                ..config
            },
            ReminderTranscription {
                engine_id: 2,
                ..config
            },
            ReminderTranscription {
                engine_id: 99,
                ..config
            },
        ] {
            assert_eq!(changed.trigger(), TranscriptTrigger::None);
            assert_eq!(
                ReminderTranscription {
                    has_language: true,
                    ..changed
                }
                .trigger(),
                TranscriptTrigger::Automatic
            );
        }
        assert_eq!(
            ReminderTranscription {
                error_limit: 0,
                ..config
            }
            .trigger(),
            TranscriptTrigger::Automatic
        );
    }

    #[test]
    fn transcript_requires_all_preview_conditions() {
        for (s, expected) in [
            (
                ReminderTranscription {
                    preview_limit: 1,
                    ..enabled()
                },
                ": 👩‍💻…",
            ),
            (
                ReminderTranscription {
                    preview_limit: -1,
                    ..enabled()
                },
                ": 👩‍💻 test",
            ),
            (
                ReminderTranscription {
                    suppress_preview: true,
                    ..enabled()
                },
                "",
            ),
            (
                ReminderTranscription {
                    show_preview: false,
                    ..enabled()
                },
                "",
            ),
            (
                ReminderTranscription {
                    automatic: false,
                    ..enabled()
                },
                "",
            ),
        ] {
            let source = ReminderAudio {
                subtype: 1,
                transcript: Some("👩‍💻 test"),
                settings: Some(&s),
                ..Default::default()
            };
            let preview = render(
                2,
                ReminderRenderInputs {
                    detail: Some(ReminderDetail::AudioSource(source)),
                    duration_seconds: Some(63),
                    ..Default::default()
                },
            );
            assert_eq!(preview, format!("🎤 Voice message (1:03){expected}"));
        }
    }

    #[test]
    fn raw_duration_matches_android_branch_boundaries() {
        for (seconds, expected) in [
            (0, ""),
            (1, " (0:01)"),
            (59, " (0:59)"),
            (60, " (1:00)"),
            (3599, " (59:59)"),
            (3600, " (1:00:00)"),
            (90005, " (25:00:05)"),
            (i32::MAX, " (596523:14:07)"),
        ] {
            let input = ReminderRenderInputs {
                duration_seconds: Some(seconds),
                detail: Some(ReminderDetail::AudioSource(ReminderAudio {
                    subtype: 1,
                    ..Default::default()
                })),
                ..Default::default()
            };
            for (kind, label) in [
                (2, "🎤 Voice message"),
                (3, "🎥 Video"),
                (62, "🎥 Video"),
                (81, "🎥 Video note"),
            ] {
                assert_eq!(render(kind, input), format!("{label}{expected}"));
            }
        }
        let input = ReminderRenderInputs {
            duration_seconds: Some(-1),
            ..Default::default()
        };
        assert_eq!(input.media_duration(true).as_deref(), Some("0:-1"));
        assert!(input.media_duration(false).is_none());
        assert_eq!(
            render(
                81,
                ReminderRenderInputs {
                    duration: Some("local"),
                    ..input
                }
            ),
            "🎥 Video note (local)"
        );
    }
}
