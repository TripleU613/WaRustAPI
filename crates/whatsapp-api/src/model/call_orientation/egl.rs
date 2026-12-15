//! Android 2.26.43.72 RQQ.handleMessage case 4 and MX4 construction.
use serde::{Deserialize, Serialize};

/// Handler and EGL14 return predicates supplied by the caller.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Inputs {
    /// Ordered operations after successful construction.
    #[serde(default)]
    pub operations: Vec<super::egl_surface::Operation>,
    /// RQQ.A01 weak reference still resolves.
    pub alive: bool,
    /// eglGetDisplay did not return EGL_NO_DISPLAY.
    pub display: bool,
    /// eglInitialize return value.
    pub initialized: bool,
    /// eglChooseConfig return value, independent of the returned count.
    pub chosen: bool,
    /// eglCreateContext did not return EGL_NO_CONTEXT.
    pub context: bool,
}

/// Calls in submission order, excluding logging and thread assertions.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Call {
    /// Display ID.
    GetDisplay(i32),
    /// Initialize the selected display.
    Initialize,
    /// Attribute list and maximum number of results.
    ChooseConfig([i32; 13], usize),
    /// Attribute list with EGL_NO_CONTEXT as the share context.
    CreateContext([i32; 3]),
    /// RQQ calls T13.A05 on the initialization exception path.
    Cleanup,
}

/// First failure or final constructor outcome.
#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Handler lost its owner before dispatch.
    Collected,
    /// Display acquisition failed.
    Display,
    /// EGL initialization failed.
    Initialize,
    /// Config selection failed.
    Config,
    /// Context creation failed.
    Context,
    /// RQQ stored MX4 with EGL_NO_SURFACE.
    Stored,
}

/// Projection for one T13 allocation. No graphics resources are opened.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Trace {
    /// Per-operation outcomes on a stored context.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<super::egl_surface::Step>,
    /// Ordered requests.
    pub calls: Vec<Call>,
    /// First failing operation, collection or successful storage.
    pub outcome: Outcome,
    /// RQQ diagnostic code, independent of EGL driver errors.
    pub diagnostic: Option<i32>,
}

impl Inputs {
    /// Reproduce the short-circuit order of MX4(null, MX4.A04).
    pub fn project(&self) -> Trace {
        self.with_constructor_flag(false)
    }

    /// Supply T13.A0J to guard calls after port release.
    pub fn with_constructor_flag(&self, gate: bool) -> Trace {
        self.with_port_flags(gate, false)
    }

    /// A0J gates post-release dispatch and A0F selects safe handler shutdown.
    pub fn with_port_flags(&self, gate: bool, safe: bool) -> Trace {
        self.with_window_flags(gate, safe, Default::default())
    }

    /// Apply the allocation's constructor flags to surface setup.
    pub fn with_window_flags(
        &self,
        gate: bool,
        safe: bool,
        flags: super::egl_surface::window_setup::Flags,
    ) -> Trace {
        let mut calls = Vec::new();
        if !self.alive {
            return Trace {
                steps: Vec::new(),
                calls,
                outcome: Outcome::Collected,
                diagnostic: None,
            };
        }
        let outcome = construct(
            self.display,
            self.initialized,
            self.chosen,
            self.context,
            &mut calls,
        );
        if outcome != Outcome::Stored {
            // RQQ.handleMessage 016a..0186 invokes A05 and logs -5.
            calls.push(Call::Cleanup);
            return Trace {
                steps: Vec::new(),
                calls,
                outcome,
                diagnostic: Some(-5),
            };
        }
        Trace {
            steps: super::egl_surface::project(&self.operations, gate, safe, flags),
            calls,
            outcome: Outcome::Stored,
            diagnostic: None,
        }
    }
}

pub(super) fn construct(
    display: bool,
    initialized: bool,
    chosen: bool,
    context: bool,
    calls: &mut Vec<Call>,
) -> Outcome {
    // MX4.<clinit> payload 0028, assigned to A04 (not the 11-word A05 array).
    const CONFIG: [i32; 13] = [
        0x3024, 8, 0x3023, 8, 0x3022, 8, 0x3021, 8, 0x3040, 4, 0x3033, 1, 0x3038,
    ];
    // MX4.<init> 0096..00ac requests ES 2 with no shared context.
    const CONTEXT: [i32; 3] = [0x3098, 2, 0x3038];
    for (call, ok, outcome) in [
        (Call::GetDisplay(0), display, Outcome::Display),
        (Call::Initialize, initialized, Outcome::Initialize),
        (Call::ChooseConfig(CONFIG, 1), chosen, Outcome::Config),
        (Call::CreateContext(CONTEXT), context, Outcome::Context),
    ] {
        calls.push(call);
        if !ok {
            return outcome;
        }
    }
    Outcome::Stored
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructor_stops_at_first_failure() {
        for mask in 0u8..32 {
            let trace = Inputs {
                operations: Vec::new(),
                alive: mask & 1 != 0,
                display: mask & 2 != 0,
                initialized: mask & 4 != 0,
                chosen: mask & 8 != 0,
                context: mask & 16 != 0,
            }
            .project();
            let prefix = mask.trailing_ones() as usize;
            assert_eq!(
                trace.outcome,
                [
                    Outcome::Collected,
                    Outcome::Display,
                    Outcome::Initialize,
                    Outcome::Config,
                    Outcome::Context,
                    Outcome::Stored
                ][prefix]
            );
            if (1..5).contains(&prefix) {
                assert_eq!(trace.calls.len(), prefix + 1);
                assert_eq!(trace.calls.last(), Some(&Call::Cleanup));
                assert_eq!(trace.diagnostic, Some(-5));
            } else {
                assert_eq!(trace.calls.len(), if prefix == 0 { 0 } else { 4 });
                assert_eq!(trace.diagnostic, None);
            }
        }
    }
}
