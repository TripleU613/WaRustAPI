//! Android 2.26.43.72 VoipActivityV2 picture-in-picture callback sequences.
use super::{aspect, grid, pip};
use serde::{Deserialize, Serialize};

/// Activity state and ordered events. Nested mode and active fields are overridden.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Trace {
    /// Initial A00.
    pub mode: i32,
    /// Initial A0t.
    pub active: bool,
    /// Callback sequence.
    pub transitions: Vec<Event>,
}

/// Entry is a request. Activation happens separately in the Android callback.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Event {
    /// DmR.A0D ordering branch at 0138.
    Order(super::order::Input),
    /// Participant pin history.
    Pin(super::pin::History),
    /// Ordered video manager operations.
    Render(super::render::History),
    /// Screen share ordering branch.
    Share(super::share::Input),
    /// Direct A1t invocation.
    Grid(grid::Grid),
    /// User leaves the activity.
    Leave(pip::Leave),
    /// System reports a mode change.
    Change(Change),
    /// Ratio delivered to A1I.
    Aspect(aspect::Input),
}

/// Input snapshots for onPictureInPictureModeChanged.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    /// Android callback argument.
    pub entering: bool,
    /// Android SDK.
    pub sdk: i32,
    /// A04 exists.
    pub builder: bool,
    /// A0C exists.
    pub service: bool,
    /// Video enabled with self requesting rotated video at the first lookup after A1u.
    pub rotated_video: bool,
    /// DGe.A0A if available.
    pub cached: Option<i32>,
    /// Default display rotation if available.
    pub display: Option<i32>,
    /// DDg.A01.
    pub running: bool,
    /// Video enabled at the final lookup.
    pub final_video: bool,
    /// Optional snapshot for the A1t invocation.
    pub grid: Option<grid::Grid>,
}

/// Callback-specific outputs.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Effects {
    /// 0Ui.A05 argument on SDK 30 and above.
    pub notify: Option<bool>,
    /// A10.
    pub controls: bool,
    /// FfJ.A02 operation if A0C exists.
    pub service_code: Option<u8>,
    /// DDg method called.
    pub rotation_call: Option<&'static str>,
    /// Whether A1t runs.
    pub relayout: bool,
    /// Layout when the callback has an A1t snapshot.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub placement: Option<grid::Placement>,
}

/// Result for each event.
#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// Ordered candidate lists before A0G.
    Order(super::order::Lists),
    /// Per-step focus and publication.
    Pin(Vec<super::pin::Observation>),
    /// Video manager effects and final state.
    Render(super::render::Report),
    /// Screen share publication.
    Share(super::share::Output),
    /// Direct layout result.
    Grid(grid::Placement),
    /// Request result.
    Leave(pip::Minimize),
    /// Mode callback effects.
    Change(Effects),
    /// Aspect update.
    Aspect(aspect::ResultSize),
}

/// State after one event.
#[derive(Debug, Serialize)]
pub struct Step {
    /// A00 after A1B.
    pub mode: i32,
    /// A0t after this event.
    pub active: bool,
    /// Event-specific effects.
    pub outcome: Outcome,
}

impl Trace {
    /// Replay through the first missing builder assertion.
    pub fn project(self) -> Result<Vec<Step>, &'static str> {
        let Self {
            mut mode,
            mut active,
            transitions,
        } = self;
        let mut previous = None;
        transitions
            .into_iter()
            .map(|event| {
                let outcome = match event {
                    Event::Order(input) => Outcome::Order(input.project()?),
                    Event::Pin(input) => Outcome::Pin(input.project()?),
                    Event::Render(input) => Outcome::Render(input.project()),
                    Event::Share(input) => Outcome::Share(input.project()?),
                    Event::Grid(g) => Outcome::Grid(g.apply(active, &mut previous)),
                    Event::Leave(mut leave) => {
                        leave.mode = mode;
                        let result = leave.project();
                        match result {
                            pip::Minimize::Entered => mode = 0, // A2K 00a2 calls A1B(0).
                            pip::Minimize::MissingBuilder => {
                                return Err("PiP Params Builder is null");
                            }
                            _ => {}
                        }
                        Outcome::Leave(result)
                    }
                    Event::Aspect(mut input) => {
                        input.active = active;
                        Outcome::Aspect(input.project())
                    }
                    Event::Change(c) => {
                        if !c.builder {
                            return Err("PiP params builder is null");
                        }
                        active = c.entering;
                        // 0038 and 01a4 supply A1B at 00cc.
                        mode = if active { 1 } else { 2 };
                        let rotation = c.cached.or(c.display).unwrap_or_default();
                        let rotation_call = if !c.rotated_video {
                            None
                        } else if !active || rotation == 0 {
                            Some("A03")
                        } else if !c.running {
                            Some("A05")
                        } else {
                            None
                        };
                        Outcome::Change(Effects {
                            notify: (c.sdk >= 30).then_some(active), // 00c.A06
                            controls: !active,
                            // FfJ.A02 at 00c6 and 019e.
                            service_code: c.service.then_some(if active { 7 } else { 29 }),
                            rotation_call,
                            relayout: c.final_video,
                            placement: c
                                .grid
                                .filter(|_| c.final_video)
                                .map(|g| g.apply(active, &mut previous)),
                        })
                    }
                };
                Ok(Step {
                    mode,
                    active,
                    outcome,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn entry_and_exit_drive_delivery() {
        let mut transitions = Vec::new();
        for entering in [true, false] {
            transitions.push(Event::Change(Change {
                entering,
                sdk: 30,
                builder: true,
                service: true,
                rotated_video: true,
                cached: Some(1),
                display: Some(0),
                running: false,
                final_video: false,
                grid: None,
            }));
            transitions.push(Event::Aspect(aspect::Input {
                aspect: [3, 4],
                orientation: 1,
                participant: None,
                preview: None,
                last: None,
                sdk: 30,
                feature: true,
                app_op: Some(0),
                builder: true,
                active: !entering,
            }));
        }
        let steps = Trace {
            mode: 0,
            active: false,
            transitions,
        }
        .project()
        .unwrap();
        for (pair, active) in steps.as_chunks::<2>().0.iter().zip([true, false]) {
            let Outcome::Change(e) = &pair[0].outcome else {
                panic!()
            };
            assert_eq!(e.rotation_call, Some(if active { "A05" } else { "A03" }));
            assert_eq!(pair[1].mode, if active { 1 } else { 2 });
            let Outcome::Aspect(a) = &pair[1].outcome else {
                panic!()
            };
            assert_eq!(a.submit, active);
        }
    }
}
