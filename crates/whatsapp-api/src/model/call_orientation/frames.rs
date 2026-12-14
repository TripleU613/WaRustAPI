//! Android 2.26.43.72 DmR.A08 frame scheduling, F2K.A04 and DvR.A0i.
use super::roster::Roster;
use serde::{Deserialize, Serialize};

/// Participant-indexed observations before DmR.A08.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Snapshot {
    /// Previous A1H value.
    pub previous_r: bool,
    /// A10 cache slots by original participant index.
    pub cache: Vec<Slot>,
    /// Participant video predicates by original index.
    pub video: Vec<Video>,
    /// Camera hasLastCachedFrame.
    pub cached: bool,
    /// Camera hasFirstFrameRendered.
    pub first: bool,
    /// EY0.A07 returned a non-null EgR.
    pub overlay: bool,
    /// Optional DvR worker observations by original index.
    pub results: Vec<ResultKind>,
    /// Optional current tile map at worker completion.
    pub tiles: Option<super::tiles::Snapshot>,
}

/// Stable ETD cache states, including the tracked set A02.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Slot {
    /// Outside A02.
    #[default]
    Absent,
    /// Tracked without a completed lookup.
    Tracked,
    /// A00 contains a bitmap.
    Bitmap,
    /// A01 records a null lookup.
    Empty,
}

/// Optional outcome for a queued lookup.
#[derive(Debug, Default, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultKind {
    /// No completion observed.
    #[default]
    Pending,
    /// Non-null bitmap.
    Bitmap,
    /// Null bitmap.
    Empty,
    /// A02 membership lost before the worker committed.
    Removed,
}

/// Video predicates, false unless supplied.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Video {
    /// isVideoStopped().
    pub stopped: bool,
    /// isVideoPaused().
    pub paused: bool,
    /// isInterrupted.
    pub interrupted: bool,
    /// isVideoRenderStarted.
    pub started: bool,
    /// isVideoDecodePaused.
    pub decode_paused: bool,
    /// isAutoVideoPaused.
    pub auto_paused: bool,
}

/// Membership only, with no frame data.
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Plan {
    /// All ETD collections cleared at 036c.
    pub reset: bool,
    /// DvR batch members in source index order.
    pub queued: Vec<usize>,
    /// Cache after supplied completions.
    pub cache: Vec<Slot>,
    /// Optional tile callback result.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tiles: Option<super::tiles::Update>,
}

impl Snapshot {
    fn needs_frame(&self, roster: &Roster, index: usize) -> bool {
        let default = Video::default();
        let v = self.video.get(index).unwrap_or(&default);
        // F2K.A04 000e..0022 and 006c. The remote path uses renderStarted.
        let source = if roster.local == Some(index) {
            !self.overlay && self.cached && !roster.filter.as_ref().is_some_and(|f| f.t)
        } else {
            v.started
        };
        // F2K.A04 0026..006a. Only self checks interruption and camera first frame.
        source
            && (v.stopped
                || v.paused
                || v.decode_paused
                || v.auto_paused
                || (roster.local == Some(index) && (v.interrupted || !self.first)))
    }

    pub(super) fn plan(&self, roster: &Roster, remaining: &[usize]) -> Plan {
        let reset = self.previous_r != roster.r;
        let mut cache = if reset {
            Vec::new()
        } else {
            self.cache.clone()
        };
        cache.resize(roster.states.len(), Slot::Absent);
        let mut queued = Vec::new();
        if roster.r {
            for &i in remaining {
                // A08 0486..0560 evicts failed predicates and skips both completed states.
                if !self.needs_frame(roster, i) {
                    cache[i] = Slot::Absent;
                    continue;
                }
                if matches!(cache[i], Slot::Bitmap | Slot::Empty) {
                    continue;
                }
                queued.push(i);
                // DvR.A0i checks membership again after fetching, before either cache write.
                cache[i] = match self.results.get(i).copied().unwrap_or_default() {
                    ResultKind::Pending => Slot::Tracked,
                    ResultKind::Bitmap => Slot::Bitmap,
                    ResultKind::Empty => Slot::Empty,
                    ResultKind::Removed => Slot::Absent,
                };
            }
        }
        let tiles = self
            .tiles
            .as_ref()
            .map(|t| t.apply(&queued, &self.results, &cache));
        Plan {
            tiles,
            reset,
            queued,
            cache,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::call_orientation::roster::State;
    #[test]
    fn cache_hits_reset_and_late_removal() {
        let roster = Roster {
            states: vec![1; 3],
            local: Some(0),
            state: State::Active,
            r: true,
            ..Roster::default()
        };
        let peer = || Video {
            started: true,
            paused: true,
            ..Video::default()
        };
        let mut f = Snapshot {
            previous_r: true,
            cache: vec![Slot::Bitmap, Slot::Empty, Slot::Tracked],
            cached: true,
            video: vec![Video::default(), peer(), peer()],
            results: vec![ResultKind::Empty, ResultKind::Bitmap, ResultKind::Removed],
            ..Snapshot::default()
        };
        let plan = f.plan(&roster, &[0, 1, 2]);
        assert_eq!(plan.queued, [2]);
        assert_eq!(plan.cache, [Slot::Bitmap, Slot::Empty, Slot::Absent]);
        f.previous_r = false;
        let plan = f.plan(&roster, &[0, 1, 2]);
        assert_eq!(plan.queued, [0, 1, 2]);
        assert_eq!(plan.cache, [Slot::Empty, Slot::Bitmap, Slot::Absent]);
    }
}
