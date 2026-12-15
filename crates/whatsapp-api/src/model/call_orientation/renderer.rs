//! Android 2.26.43.72 STF.A00/A01 and T12/T13 construction.
use super::render::Effect;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Resolved factory reads. The two 1vA.A06 calls can be supplied independently.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Factory {
    /// T12 setter sequences keyed by render action index.
    #[serde(default)]
    pub engine: std::collections::BTreeMap<usize, Vec<super::render_state::Operation>>,
    /// Optional RQQ message 4 observations keyed by render action index.
    #[serde(default)]
    pub egl: std::collections::BTreeMap<usize, super::egl::Inputs>,
    /// STF.A01 0x4f0e.
    pub t12: bool,
    /// STF.A00 0lm.A0e.
    pub peer_flag: bool,
    /// Constructor 0x103e.
    pub flag_103e: bool,
    /// First 0x7f31 lookup.
    pub inject_saf: bool,
    /// Second 0x7f31 lookup.
    pub inject_renderer: bool,
    /// T13.A0J from 00E.A17(0lm.A0e).
    pub constructor_flag: bool,
}

/// A single allocation indexed by its zero-based render action.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Allocation {
    /// T12 engine updates for supplied operations only.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine: Option<super::render_state::Trace>,
    /// Offline trace for a supplied T13 initialization.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub egl: Option<super::egl::Trace>,
    /// Action index.
    pub index: usize,
    /// Participant ordinal.
    pub key: u32,
    /// Inverted local predicate (T12.A0F or T13.A0L).
    pub remote: bool,
    /// T11.A0M or T13.A0K.
    pub preview_flag: bool,
    /// T12.A03 or T13.A0G.
    pub flag_103e: bool,
    /// Constructor path.
    pub backend: Backend,
}

/// Branch-specific construction.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Backend {
    /// Direct T12 construction.
    T12,
    /// HandlerThread-backed T13 construction.
    T13 {
        /// T13.A0F.
        peer_flag: bool,
        /// T13.A0J.
        constructor_flag: bool,
        /// SAF from provider 0xb22 instead of a new instance.
        inject_saf: bool,
        /// Renderer from provider 0x12e9 instead of GlVideoRenderer.
        inject_renderer: bool,
        /// RQQ initEgl message number.
        init_egl: u8,
    },
}

impl Factory {
    pub(super) fn allocation(
        &self,
        index: usize,
        key: u32,
        effect: &Effect,
        local: &BTreeSet<u32>,
    ) -> Option<Allocation> {
        let (preview_flag, peer_flag) = match effect {
            // FDM.A00 passes false then the resolved preview flag directly to A01.
            Effect::NewPreview(flag, _) => (*flag, false),
            // Both other paths enter STF.A00 and use its 0lm.A0e lookup.
            Effect::NewPeer | Effect::Created(_) => (false, self.peer_flag),
            _ => return None,
        };
        let backend = if self.t12 {
            Backend::T12
        } else {
            Backend::T13 {
                peer_flag,
                constructor_flag: self.constructor_flag,
                inject_saf: self.inject_saf,
                inject_renderer: self.inject_renderer,
                // T13.<init> 00ba..00d4 removes and obtains message 4.
                init_egl: 4,
            }
        };
        Some(Allocation {
            engine: if self.t12 {
                self.engine.get(&index).map(|ops| {
                    super::render_state::project_for_port(
                        !local.contains(&key),
                        self.flag_103e,
                        match effect {
                            Effect::NewPreview(_, black) => *black,
                            _ => None,
                        },
                        ops,
                    )
                })
            } else {
                None
            },
            egl: if self.t12 {
                None
            } else {
                self.egl.get(&index).map(|inputs| {
                    inputs.with_window_flags(
                        self.constructor_flag,
                        peer_flag,
                        super::egl_surface::window_setup::Flags {
                            black: matches!(effect, Effect::NewPreview(_, Some(true))),
                            flag_103e: self.flag_103e,
                            remote: !local.contains(&key),
                            preview: preview_flag,
                        },
                    )
                })
            },
            index,
            key,
            remote: !local.contains(&key),
            preview_flag,
            flag_103e: self.flag_103e,
            backend,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::call_orientation::render::{Action, History, State};
    #[test]
    fn screen_reuse_skips_factory_and_replacement_recomputes_locality() {
        let history = History {
            factory: Some(Factory {
                engine: Default::default(),
                egl: Default::default(),
                t12: false,
                peer_flag: true,
                flag_103e: true,
                inject_saf: true,
                inject_renderer: false,
                constructor_flag: false,
            }),
            state: State {
                local: [1].into(),
                ..State::default()
            },
            actions: vec![Action::Screen(1), Action::Screen(1), Action::Screen(2)],
        };
        let allocations = history.project().allocations.unwrap();
        assert_eq!(allocations.len(), 2);
        assert!(!allocations[0].remote);
        assert!(allocations[1].remote);
        assert_eq!(allocations[1].index, 2);
        assert!(matches!(
            allocations[0].backend,
            Backend::T13 {
                peer_flag: true,
                inject_saf: true,
                inject_renderer: false,
                init_egl: 4,
                ..
            }
        ));
    }
}
