//! Android 2.26.43.72 FDM video port operations with caller-supplied surface state.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Local preview callback progress.
#[derive(Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Progress {
    /// FDM.A00 restart count, separate from binding completions.
    #[serde(skip_serializing_if = "zero")]
    pub restarts: i32,
    /// Main handler message 1 payloads, true for Boolean.TRUE, false for empty.
    #[serde(skip_serializing_if = "VecDeque::is_empty")]
    pub messages: VecDeque<bool>,
    /// FDM.A0D count since success or manager reset.
    pub attempts: i32,
    /// Outstanding FeY(44) posts assuming handler acceptance.
    pub pending: u32,
    /// Camera error listener registration.
    pub listening: bool,
}

fn zero(value: &i32) -> bool {
    *value == 0
}

impl Progress {
    fn clear_preview(&mut self) {
        // A03 cancels all work on A0F but leaves both counters intact.
        self.listening = false;
        self.pending = 0;
        self.messages.clear();
    }

    fn dispatch(&mut self, preview: bool, suppressed: bool, denied: bool) -> Effect {
        let Some(flagged) = self.messages.pop_front() else {
            return Effect::None;
        };
        // F4k.handleMessage case 2, 37d6..37e8 compares the pre-increment value.
        if flagged {
            let previous = self.restarts;
            self.restarts = previous.wrapping_add(1);
            if previous >= 2 {
                self.clear_preview();
                return Effect::CameraOff;
            }
        }
        if !preview {
            return Effect::None;
        }
        // 3814..3828: A03 removes any later messages before A02.
        self.clear_preview();
        match bind_preview(suppressed, denied) {
            Effect::Suppressed => Effect::RestartSuppressed,
            Effect::Denied => Effect::RestartDenied,
            _ => Effect::RestartAttach,
        }
    }

    fn idle(&self) -> bool {
        *self == Self::default()
    }

    fn complete(&mut self, result: i32) -> Effect {
        // FJU.accept 04fc increments even on success, matching AtomicInteger.
        self.attempts = self.attempts.wrapping_add(1);
        if result == 0 {
            self.listening = true;
            Effect::PreviewReady(std::mem::take(&mut self.attempts))
        } else if self.attempts < 10 {
            // 057a..05f8 posts FeY(44) after 0x1f4 ms.
            self.pending = self.pending.saturating_add(1);
            Effect::RetryAfter(500)
        } else {
            Effect::PortError(true)
        }
    }
}

fn bind_preview(suppressed: bool, denied: bool) -> Effect {
    if suppressed {
        Effect::Suppressed
    } else if denied {
        Effect::Denied
    } else {
        Effect::AttachPreview
    }
}

/// A single manager instance. Keys are participant ordinals.
#[derive(Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct State {
    /// Screen object tracking, enabled by a callback or an explicit snapshot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub binding: Option<super::screen_port::Binding>,
    /// Callback progress omitted when idle.
    #[serde(skip_serializing_if = "Progress::idle")]
    pub progress: Progress,
    /// FDM.A04 predicate.
    pub local: BTreeSet<u32>,
    /// A0A peer ports mapped to hasValidSurface().
    pub peers: BTreeMap<u32, bool>,
    /// A0K presence.
    pub preview: bool,
    /// A0J owner.
    pub screen: Option<u32>,
    /// A0C membership suppressing selected callbacks.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub guarded: BTreeSet<u32>,
    /// A0B membership independent of port ownership.
    pub requested: BTreeSet<u32>,
}

/// COI call-info snapshot with resolved configuration predicates.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PauseInfo {
    /// ExU.A00 result for participantsMap.
    pub count: i32,
    /// Configuration 0lm.A0f.
    pub keep: bool,
    /// Presence of screenSharerInfo.jid.
    pub sharing: bool,
    /// Configuration 0lm.A0g.
    pub keep_sharing: bool,
}

/// FDM.A09 preview pre-render inputs.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreRender {
    /// Configuration 0x3b2c.
    pub flags: i32,
    /// None for absent state, otherwise whether RECEIVED_CALL.
    pub received: Option<bool>,
    /// 1Cp.A05 result.
    pub classified: bool,
    /// FvZ.BRX result.
    pub fallback: bool,
}

impl PreRender {
    fn black(&self) -> Option<bool> {
        // A09 0020, 0048..007c. Missing state routes to BRX.
        (self.flags & 2 != 0).then_some(
            self.received
                .map_or(self.fallback, |r| r || self.classified),
        )
    }
}

/// A00 lookup inputs. Surface validity applies only to newly allocated peers.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lookup {
    /// Participant ordinal.
    pub key: u32,
    /// DBg.A1N camera predicate.
    pub camera: bool,
    /// Newly created peer surface.
    pub valid: bool,
    /// 0x4f0e gate.
    pub gate: bool,
    /// A0D field read if the gate is false.
    pub a0d: bool,
    /// Preview initialization.
    pub pre_render: PreRender,
}

/// Operations in invocation order.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    /// CGT or CN5 with configuration 0x4052.
    CameraRestart(bool),
    /// Dispatch one queued message with override and permission denial.
    CameraDispatch(bool, bool),
    /// BwF notification.
    CameraNotice,
    /// A06 provider predicate and provider self-port presence.
    DetachCamera(bool, bool),
    /// A08 override, readyToNotify and permission denial.
    StartPreview(bool, bool, bool),
    /// FJU.accept native result.
    PreviewResult(i32),
    /// FJV.accept captured participant and result.
    PeerResult(u32, i32),
    /// Dispatch one due FeY(44) with current override and permission denial.
    RetryPreview(bool, bool),
    /// A00 port lookup.
    Lookup(Lookup),
    /// A02 supplied port key, virtual camera override and permission denial.
    Attach(u32, bool, bool),
    /// A09 refresh.
    PreRender(PreRender),
    /// COI key and optional call info.
    Pause(u32, Option<PauseInfo>),
    /// COJ key.
    Resume(u32),
    /// CPj key and preview dimensions.
    Size(u32, i32, i32),
    /// BtJ key.
    Detach(u32),
    /// FDK callback using an allocation number.
    ScreenCallback(super::screen_port::Callback),
    /// A05 with sharer ordinal.
    Screen(u32),
    /// A0B with participant ordinal and desired state.
    Stream(u32, bool),
    /// A0A with participant ordinal.
    Release(u32),
    /// A07 with the camera provider predicate at 0096.
    Reset(bool),
}

/// Observable port and stream operations, one per action.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Effect {
    /// CjD and A0I assignment.
    ScreenBind(u64),
    /// CjD(null) and A0I clear.
    ScreenUnbind,
    /// CjD without A0I assignment.
    ScreenPoint(u64),
    /// Queued message 1, true for flagged and false for empty.
    RestartQueued(bool),
    /// A03 then A02 submitted a new binding.
    RestartAttach,
    /// A03 then A02 returned on override.
    RestartSuppressed,
    /// A03 then A02 returned on denied permission.
    RestartDenied,
    /// A03 followed by turnCameraOff.
    CameraOff,
    /// BwF emitted FDJ.A00.
    CameraNotice,
    /// A06 unbound the camera and reset the selected black screen.
    ResetBlack,
    /// A08 requested a readiness notification.
    NotifyWhenReady,
    /// Completed preview attempt count before reset.
    PreviewReady(i32),
    /// Handler delay in milliseconds.
    RetryAfter(u32),
    /// FDI event flag, true for local.
    PortError(bool),
    /// Started the captured participant's stream.
    PeerStarted(u32),
    /// Returned getSelfVideoPort directly.
    CameraPort,
    /// Cached new peer.
    NewPeer,
    /// Preview factory final flag and optional black pre-render call.
    NewPreview(bool, Option<bool>),
    /// shouldDrawBlackColorPreRender argument.
    Black(bool),
    /// Virtual camera override suppressed local binding.
    Suppressed,
    /// Camera permission missing.
    Denied,
    /// Submitted Ckh and registered FJU.
    AttachPreview,
    /// Submitted CkZ and registered FJV.
    AttachPeer,
    /// No port or stream operation. Request membership can still change.
    None,
    /// Set local preview dimensions.
    PreviewSize(i32, i32),
    /// A03 camera cleanup including preview size zero.
    ClearPreview,
    /// CkZ with the supplied port.
    Bind,
    /// CkZ with port followed by stream start.
    BindStart,
    /// CkZ with null port.
    Unbind,
    /// Stream stop followed by CkZ with null port.
    StopUnbind,
    /// Returned A0J unchanged.
    Reused,
    /// Created A0J after releasing this previous owner if present.
    Created(Option<u32>),
    /// Called startVideoRenderStream.
    Start,
    /// Called stopVideoRenderStream.
    Stop,
    /// Released A0K.
    Preview,
    /// Released the selected peer port.
    Peer,
    /// Released peer keys, screen owner, preview presence and stopCameraPreview call.
    Reset(Vec<u32>, Option<u32>, bool, bool),
}

/// Independent video manager trace.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct History {
    /// Supply constructor predicates to trace allocations.
    pub factory: Option<super::renderer::Factory>,
    /// Initial ownership and surface validity.
    #[serde(default)]
    pub state: State,
    /// Synchronous calls.
    pub actions: Vec<Action>,
}

/// Final manager state and ordered effects.
#[derive(Debug, Serialize)]
pub struct Report {
    /// New ports only, omitted when no factory snapshot was supplied.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub allocations: Option<Vec<super::renderer::Allocation>>,
    /// Remaining ownership and requested streams.
    pub state: State,
    /// One result per input action.
    pub effects: Vec<Effect>,
}

impl State {
    fn lookup(&mut self, input: Lookup) -> Effect {
        let key = input.key;
        let local = self.local.contains(&key);
        // A00 0008..0068 consults the camera before either cache.
        if local && input.camera {
            return Effect::CameraPort;
        }
        if (local && self.preview) || self.peers.contains_key(&key) {
            return Effect::Reused;
        }
        if local {
            self.preview = true;
            // A00 009a..00f2 calls STF.A01(false, gate || A0D) then A09.
            Effect::NewPreview(input.gate || input.a0d, input.pre_render.black())
        } else {
            self.peers.insert(key, input.valid);
            Effect::NewPeer
        }
    }

    fn apply(&mut self, action: Action) -> Effect {
        match action {
            Action::CameraRestart(flagged) => {
                // FDM.A01 checks A0K only for the empty message.
                if !flagged && !self.preview {
                    return Effect::None;
                }
                self.progress.messages.push_back(flagged);
                Effect::RestartQueued(flagged)
            }
            Action::CameraDispatch(suppressed, denied) => {
                self.progress.dispatch(self.preview, suppressed, denied)
            }
            Action::CameraNotice if self.preview => Effect::CameraNotice,
            Action::CameraNotice => Effect::None,
            Action::DetachCamera(provider, present) => {
                // A06 does not fall back to A0K when getSelfVideoPort returns null.
                let available = if provider { present } else { self.preview };
                if available {
                    Effect::ResetBlack
                } else {
                    Effect::None
                }
            }
            Action::PreviewResult(result) => self.progress.complete(result),
            // FJV.accept 0088..00ce uses the captured key without a cache check.
            Action::PeerResult(key, result) => {
                if result == 0 {
                    Effect::PeerStarted(key)
                } else {
                    Effect::PortError(false)
                }
            }
            Action::StartPreview(suppressed, ready, denied) => {
                if suppressed {
                    Effect::Suppressed
                } else if !self.preview {
                    Effect::None
                } else if ready {
                    bind_preview(false, denied)
                } else {
                    Effect::NotifyWhenReady
                }
            }
            Action::RetryPreview(suppressed, denied) => {
                // FeY.run 001a..0030 reads the current A0K and calls A02 directly.
                if self.progress.pending == 0 {
                    return Effect::None;
                }
                self.progress.pending -= 1;
                if self.preview {
                    bind_preview(suppressed, denied)
                } else {
                    Effect::None
                }
            }
            Action::Lookup(input) => self.lookup(input),
            Action::PreRender(info) => {
                if self.preview {
                    info.black().map_or(Effect::None, Effect::Black)
                } else {
                    Effect::None
                }
            }
            // A02 checks override before permission, then registers a completion listener.
            Action::Attach(key, suppressed, denied) => {
                if self.local.contains(&key) {
                    bind_preview(suppressed, denied)
                } else if self.guarded.contains(&key) {
                    Effect::None
                } else {
                    Effect::AttachPeer
                }
            }
            // COI 0040..00ba. Missing call info follows the stop branch.
            Action::Pause(key, info) => {
                if self.requested.contains(&key)
                    || self.guarded.contains(&key)
                    || info
                        .is_some_and(|i| i.count <= 3 && (i.keep || (i.sharing && i.keep_sharing)))
                {
                    Effect::None
                } else {
                    Effect::Stop
                }
            }
            Action::Resume(key) => {
                if self.requested.contains(&key) || self.guarded.contains(&key) {
                    Effect::None
                } else if self.local.contains(&key) {
                    // COJ 0030 jumps directly to start, bypassing CkZ.
                    Effect::Start
                } else {
                    Effect::BindStart
                }
            }
            Action::Size(key, w, h) => {
                // CPj checks A0B after binding, unlike COJ.
                if self.local.contains(&key) {
                    Effect::PreviewSize(w, h)
                } else if self.guarded.contains(&key) {
                    Effect::None
                } else if self.requested.contains(&key) {
                    Effect::Bind
                } else {
                    Effect::BindStart
                }
            }
            Action::Detach(key) => {
                // BtJ 004c jumps to unbind even when A0C also contains this key.
                if self.local.contains(&key) {
                    if self.preview {
                        // A03 removes the listener and posts but leaves A0D intact.
                        self.progress.clear_preview();
                        Effect::ClearPreview
                    } else {
                        Effect::None
                    }
                } else if !self.peers.contains_key(&key) {
                    Effect::None
                } else if self.requested.contains(&key) {
                    Effect::Unbind
                } else if self.guarded.contains(&key) {
                    Effect::None
                } else {
                    Effect::StopUnbind
                }
            }
            // FDM.A05 0000..007e reuses equal sharers before calling STF.A00.
            Action::Screen(key) if self.screen == Some(key) => Effect::Reused,
            Action::Screen(key) => {
                if let Some(binding) = &mut self.binding {
                    binding.generation = binding.generation.wrapping_add(1);
                }
                Effect::Created(self.screen.replace(key))
            }
            Action::ScreenCallback(event) => self
                .binding
                .get_or_insert_default()
                .callback(self.screen.is_some(), event),
            Action::Stream(key, enabled) => {
                if self.local.contains(&key) {
                    return Effect::None;
                }
                // A0B 006c jumps back to 002a after removal. Both paths test the surface.
                if enabled {
                    self.requested.insert(key);
                } else {
                    self.requested.remove(&key);
                }
                match (self.peers.get(&key), enabled) {
                    (Some(true), _) => Effect::None,
                    (_, true) => Effect::Start,
                    (_, false) => Effect::Stop,
                }
            }
            // A0A 0010..006a never clears A0B or the screen share.
            Action::Release(key) => {
                if self.local.contains(&key) {
                    if std::mem::take(&mut self.preview) {
                        return Effect::Preview;
                    }
                } else if self.peers.remove(&key).is_some() {
                    return Effect::Peer;
                }
                Effect::None
            }
            // A07 clears A0A and A0C, leaving the distinct A0B map intact.
            Action::Reset(camera) => {
                self.progress.pending = 0;
                self.progress.attempts = 0;
                self.progress.messages.clear();
                self.progress.restarts = 0;
                self.guarded.clear();
                Effect::Reset(
                    std::mem::take(&mut self.peers).into_keys().collect(),
                    self.screen.take(),
                    std::mem::take(&mut self.preview),
                    camera,
                )
            }
        }
    }
}

impl History {
    /// Project successful calls without allocating native ports.
    pub fn project(mut self) -> Report {
        // Begin tracking before the first allocation, even if the callback is late.
        if self
            .actions
            .iter()
            .any(|a| matches!(a, Action::ScreenCallback(_)))
        {
            self.state.binding.get_or_insert_default();
        }
        let mut allocations = self.factory.as_ref().map(|_| Vec::new());
        let mut effects = Vec::with_capacity(self.actions.len());
        for (index, action) in self.actions.into_iter().enumerate() {
            let key = match &action {
                Action::Lookup(input) => Some(input.key),
                Action::Screen(key) => Some(*key),
                _ => None,
            };
            let effect = self.state.apply(action);
            if let (Some(factory), Some(rows), Some(key)) = (&self.factory, &mut allocations, key) {
                rows.extend(factory.allocation(index, key, &effect, &self.state.local));
            }
            effects.push(effect);
        }
        Report {
            allocations,
            state: self.state,
            effects,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn restart_dispatch_cancels_later_messages_and_counts_flagged_only() {
        let mut state = State {
            preview: true,
            ..State::default()
        };
        for flagged in [true, false, true] {
            state.apply(Action::CameraRestart(flagged));
            state.apply(Action::CameraRestart(true));
            assert_eq!(
                state.apply(Action::CameraDispatch(false, false)),
                Effect::RestartAttach
            );
            assert!(state.progress.messages.is_empty());
            state.apply(Action::PreviewResult(0));
        }
        assert_eq!(state.progress.restarts, 2);
        state.preview = false;
        assert_eq!(state.apply(Action::CameraRestart(false)), Effect::None);
        state.apply(Action::CameraRestart(true));
        assert_eq!(
            state.apply(Action::CameraDispatch(false, false)),
            Effect::CameraOff
        );
        assert!(!state.progress.listening);
        state.apply(Action::Reset(false));
        assert!(state.progress.idle());
    }

    #[test]
    fn reset_leaves_explicit_listener_registration_unchanged() {
        let mut state = State::default();
        state.apply(Action::PreviewResult(0));
        state.apply(Action::PreviewResult(1));
        state.apply(Action::Reset(false));
        assert_eq!(
            state.progress,
            Progress {
                listening: true,
                ..Progress::default()
            }
        );
    }

    #[test]
    fn preview_failure_threshold_and_delayed_dispatch() {
        let mut state = State {
            local: [1].into(),
            preview: true,
            ..State::default()
        };
        for _ in 1..10 {
            assert_eq!(
                state.apply(Action::PreviewResult(-1)),
                Effect::RetryAfter(500)
            );
            assert_eq!(
                state.apply(Action::RetryPreview(false, false)),
                Effect::AttachPreview
            );
        }
        assert_eq!(
            state.apply(Action::PreviewResult(1)),
            Effect::PortError(true)
        );
        assert_eq!(
            state.apply(Action::RetryPreview(false, false)),
            Effect::None
        );
        assert_eq!(
            state.apply(Action::PreviewResult(0)),
            Effect::PreviewReady(11)
        );
        assert!(state.progress.listening);
        state.apply(Action::PreviewResult(1));
        state.apply(Action::Detach(1));
        assert_eq!(state.progress.pending, 0);
        assert!(!state.progress.listening);
        assert_eq!(state.progress.attempts, 1);
    }

    #[test]
    fn camera_precedes_cache_and_override_precedes_permission() {
        let mut state = State {
            local: [1].into(),
            ..State::default()
        };
        let lookup = |camera| {
            Action::Lookup(Lookup {
                key: 1,
                camera,
                valid: false,
                gate: false,
                a0d: true,
                pre_render: PreRender {
                    flags: 2,
                    received: None,
                    classified: true,
                    fallback: false,
                },
            })
        };
        assert_eq!(
            state.apply(lookup(false)),
            Effect::NewPreview(true, Some(false))
        );
        assert_eq!(state.apply(lookup(true)), Effect::CameraPort);
        assert_eq!(state.apply(lookup(false)), Effect::Reused);
        assert_eq!(
            state.apply(Action::Attach(1, true, true)),
            Effect::Suppressed
        );
        assert_eq!(state.apply(Action::Attach(1, false, true)), Effect::Denied);
        assert_eq!(
            state.apply(Action::Attach(1, false, false)),
            Effect::AttachPreview
        );
    }

    #[test]
    fn callback_order_distinguishes_guards_and_requests() {
        let mut state = State {
            guarded: [2].into(),
            requested: [2].into(),
            peers: [(2, true)].into(),
            ..State::default()
        };
        assert_eq!(state.apply(Action::Detach(2)), Effect::Unbind);
        assert_eq!(state.apply(Action::Size(2, 1, 1)), Effect::None);
        state.guarded.clear();
        assert_eq!(state.apply(Action::Size(2, 1, 1)), Effect::Bind);
        assert_eq!(state.apply(Action::Resume(2)), Effect::None);
        state.requested.clear();
        assert_eq!(state.apply(Action::Resume(2)), Effect::BindStart);
        for count in [3, 4] {
            let info = PauseInfo {
                count,
                keep: false,
                sharing: true,
                keep_sharing: true,
            };
            assert_eq!(
                state.apply(Action::Pause(2, Some(info))),
                if count == 3 {
                    Effect::None
                } else {
                    Effect::Stop
                }
            );
        }
    }

    #[test]
    fn requests_survive_surface_suppression_and_reset() {
        let mut state = State {
            peers: [(1, true), (2, false)].into(),
            preview: true,
            ..State::default()
        };
        assert_eq!(state.apply(Action::Stream(1, true)), Effect::None);
        assert_eq!(state.apply(Action::Stream(2, false)), Effect::Stop);
        assert_eq!(state.apply(Action::Screen(1)), Effect::Created(None));
        assert_eq!(state.apply(Action::Screen(1)), Effect::Reused);
        assert_eq!(state.apply(Action::Screen(2)), Effect::Created(Some(1)));
        assert_eq!(
            state.apply(Action::Reset(true)),
            Effect::Reset(vec![1, 2], Some(2), true, true)
        );
        assert_eq!(state.requested, [1].into());
        assert_eq!(state.apply(Action::Stream(1, false)), Effect::Stop);
        assert_eq!(state, State::default());
    }
}
