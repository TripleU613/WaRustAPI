//! Android 2.26.43.72 group notices for FGJ.C6b poll taps.
use super::PollTap;

/// One member of the cached 1fm.A09 bot set.
#[derive(Clone, Copy)]
pub struct PollAgent<'a> {
    /// Bare bot user, without server or device suffix.
    pub user: &'a str,
    /// 1bn.A00 classification for this JID.
    pub is_agent: bool,
    /// 2Sq.A00 yields 02X.A00 (includes null and Fzs).
    pub introductory_state: bool,
}

impl std::fmt::Debug for PollAgent<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollAgent([redacted])")
    }
}

/// Runtime snapshot for the poll-specific path through 6pv.A02.
#[derive(Clone, Copy)]
pub struct PollNoticeContext<'a> {
    /// 0Ij.A0P resolved a host activity.
    pub activity: bool,
    /// Cached group participants from 1fm.A09. None for a cache miss or non-group.
    pub bots: Option<&'a [PollAgent<'a>]>,
    /// 6pv.A0E after lookup. None means the asynchronous lookup is pending.
    pub cached: Option<bool>,
    /// 2TW.A06.
    pub agents_enabled: bool,
    /// DD7.A02 for AI_OPEN_GROUP_TOS returned a notice ID.
    pub terms_id_present: bool,
    /// DD7.A09.
    pub terms_seen: bool,
    /// 0jC.A01.
    pub intro_enabled: bool,
    /// DD7.A0H for AI_GROUP_AGENT_NON_INITIATOR_NUX.
    pub intro_seen: bool,
    /// DD7.A02 returned an ID for the non-initiator notice.
    pub intro_id_present: bool,
    /// Launched from an Android bubble or whatsapp://bubble.
    pub bubble: bool,
    /// Activity intent mat_entry_point.
    pub entry_point: Option<i32>,
    /// 8ox.BVx.
    pub activity_excluded: bool,
}
impl std::fmt::Debug for PollNoticeContext<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PollNoticeContext([redacted])")
    }
}

/// Next UI step only. No notice acceptance or vote delivery is inferred.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PollNotice {
    /// Tap was refused before callback construction.
    NoAction,
    /// The poll callback runs without a notice.
    Callback,
    /// AI_OPEN_GROUP_TOS. The continuation may check the introduction again.
    GroupTerms {
        /// 8Gh.A07 captured when opening the terms.
        recheck_intro: bool,
    },
    /// AI_GROUP_AGENT_NON_INITIATOR_NUX.
    Introduction,
}

impl PollTap {
    /// Project the next notice for this tap without changing the supplied state.
    pub fn notice(&self, context: &PollNoticeContext<'_>) -> PollNotice {
        use PollNotice::*;
        match self {
            Self::Withdraw => return Callback,
            Self::Propose(ids) if !ids.is_empty() => {}
            _ => return NoAction,
        }
        let Some(bots) = context.bots else {
            return Callback;
        };
        // 6pv.A02 0066..00ce. Null and false differ during cache warmup.
        if !context.activity || bots.is_empty() || context.cached == Some(true) {
            return Callback;
        }
        let recheck_intro = context.cached == Some(false);
        // 6pv.A02 0128..019a, 0232..0294. DC1.<clinit> supplies the
        // second excluded JID. POLL_VOTE does not take the A0B path.
        const META: &str = "867051314767696";
        const SPECIAL: &str = "1273596044787272";
        let mixed = bots
            .iter()
            .any(|b| b.user != META && b.user != SPECIAL && b.is_agent);
        if bots.iter().any(|b| b.user == META)
            && (!mixed || context.agents_enabled)
            && context.terms_id_present
            && !context.terms_seen
        {
            return GroupTerms { recheck_intro };
        }
        if recheck_intro && context.needs_intro() {
            Introduction
        } else {
            Callback
        }
    }
}
impl PollNoticeContext<'_> {
    // 6pv.A01 0014..00ac excludes bubble, entry 0x33 and BVx.
    fn needs_intro(&self) -> bool {
        self.activity
            && !self.bubble
            && self.entry_point != Some(51)
            && !self.activity_excluded
            && self.intro_enabled
            && self.agents_enabled
            && !self.intro_seen
            && self.intro_id_present
            && self
                .bots
                .is_some_and(|bots| bots.iter().any(|b| b.is_agent && b.introductory_state))
    }
}

impl PollNotice {
    /// Only for the 8Gh.C6R continuation. Re-evaluate 6pv.A01 using the
    /// current notice state. This method neither records nor assumes consent.
    pub fn after_terms_callback(self, context: &PollNoticeContext<'_>) -> Option<Self> {
        let Self::GroupTerms { recheck_intro } = self else {
            return None;
        };
        Some(if recheck_intro && context.needs_intro() {
            Self::Introduction
        } else {
            Self::Callback
        })
    }
}

#[test]
fn poll_notice_order_and_cache() {
    use PollNotice::*;
    let meta = PollAgent {
        user: "867051314767696",
        is_agent: false,
        introductory_state: false,
    };
    let agent = PollAgent {
        user: "other",
        is_agent: true,
        introductory_state: true,
    };
    let special = PollAgent {
        user: "1273596044787272",
        ..agent
    };
    let bots = [meta, agent];
    let c = PollNoticeContext {
        activity: true,
        bots: Some(&bots),
        cached: Some(false),
        agents_enabled: true,
        terms_id_present: true,
        terms_seen: false,
        intro_enabled: true,
        intro_seen: false,
        intro_id_present: true,
        bubble: false,
        entry_point: None,
        activity_excluded: false,
    };
    let vote = PollTap::Propose(vec![1]);
    assert_eq!(PollTap::Withdraw.notice(&c), Callback);
    assert_eq!(PollTap::Disabled.notice(&c), NoAction);
    let terms = vote.notice(&c);
    assert_eq!(
        terms,
        GroupTerms {
            recheck_intro: true
        }
    );
    assert_eq!(terms.after_terms_callback(&c), Some(Introduction));
    assert_eq!(
        terms.after_terms_callback(&PollNoticeContext {
            intro_seen: true,
            ..c
        }),
        Some(Callback)
    );
    let pending = vote.notice(&PollNoticeContext { cached: None, ..c });
    assert_eq!(
        pending,
        GroupTerms {
            recheck_intro: false
        }
    );
    assert_eq!(pending.after_terms_callback(&c), Some(Callback));
    let disabled = PollNoticeContext {
        agents_enabled: false,
        ..c
    };
    assert_eq!(vote.notice(&disabled), Callback);
    assert_eq!(
        vote.notice(&PollNoticeContext {
            bots: Some(&[meta, special]),
            ..disabled
        }),
        terms
    );
    let intro = PollNoticeContext {
        terms_seen: true,
        ..c
    };
    assert_eq!(vote.notice(&intro), Introduction);
    assert_eq!(
        vote.notice(&PollNoticeContext {
            terms_id_present: false,
            ..c
        }),
        Introduction
    );
    assert_eq!(
        vote.notice(&PollNoticeContext {
            bots: Some(&[agent]),
            ..c
        }),
        Introduction
    );
    for skipped in [
        PollNoticeContext { bots: None, ..c },
        PollNoticeContext {
            bots: Some(&[]),
            ..c
        },
        PollNoticeContext {
            activity: false,
            ..c
        },
        PollNoticeContext {
            cached: Some(true),
            ..c
        },
        PollNoticeContext {
            cached: None,
            ..intro
        },
        PollNoticeContext {
            bubble: true,
            ..intro
        },
        PollNoticeContext {
            entry_point: Some(51),
            ..intro
        },
        PollNoticeContext {
            activity_excluded: true,
            ..intro
        },
        PollNoticeContext {
            intro_id_present: false,
            ..intro
        },
        PollNoticeContext {
            intro_enabled: false,
            ..intro
        },
        PollNoticeContext {
            intro_seen: true,
            ..intro
        },
    ] {
        assert_eq!(vote.notice(&skipped), Callback)
    }
}
