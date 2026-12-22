//! Piecewise subtitle timing model and lock/refine tracker (`AudioSyncTracker.kt`).

use super::aligner::{Estimate, PreparedSpeech, SubtitleAudioAligner};
use super::timeline::{DEFAULT_JOIN_GAP_FRAMES, FRAME_DURATION_MS, SpeechSegment, SpeechTimeline};
use super::track::SubtitleSpeechTrack;

pub const MAX_ANALYSIS_FRAMES: usize = (20.0 * 60.0 * FRAMES_PER_SECOND) as usize;
const MIN_KNOWN_FRAMES: usize = (60.0 * FRAMES_PER_SECOND) as usize;
const MIN_LOCAL_FRAMES: usize = (120.0 * FRAMES_PER_SECOND) as usize;
const SEARCH_MIN_NEW_FRAMES: usize = (30.0 * FRAMES_PER_SECOND) as usize;
const SEARCH_SKIP_FROM_FRAMES: usize = (5.0 * 60.0 * FRAMES_PER_SECOND) as usize;
const SEARCH_SKIP_MAX_PEAK: f64 = 0.15;
const LOCAL_BACK_FRAMES: i64 = (180.0 * FRAMES_PER_SECOND) as i64;
const LOCAL_AHEAD_FRAMES: i64 = (180.0 * FRAMES_PER_SECOND) as i64;
pub const MAX_SHIFT_MS: f64 = 60_000.0;
const RATE_CHECK_MIN_FRAMES: usize = (15.0 * 60.0 * FRAMES_PER_SECOND) as usize;
const RATE_CHECK_EVERY_RUNS: i32 = 6;
const NEAR_RATE: f64 = 24_000.0 / 23_976.0;
const RATE_SWITCH_MARGIN: f64 = 0.004;
const RATE_FAMILY_MARGIN: f64 = 0.03;
const RATE_STARTS_MARGIN: f64 = 0.03;
const MIN_CUES: usize = 20;
const MIN_HALF_CUES: usize = 8;
const HALF_AGREEMENT_MS: f64 = 400.0;
const NON_STANDARD_RATE_PENALTY: f64 = 0.04;
const MIN_LOCAL_CUES: usize = 15;
const MIN_SPEECH_SECONDS: f64 = 12.0;
pub const ACCEPT_PROMINENCE: f64 = 0.12;
pub const ACCEPT_SEPARATION: f64 = 0.12;
const ACCEPT_START_SEPARATION: f64 = 0.07;
const START_MIN_KNOWN_FRAMES: usize = (90.0 * FRAMES_PER_SECOND) as usize;
const LOCAL_RATE_MARGIN: f64 = 0.001;
const STRETCH_OVERLAP_MARGIN: f64 = 0.005;
const STRETCH_STARTS_MARGIN: f64 = 0.005;
const STARTS_AGREEMENT_MS: f64 = 250.0;
const NEAR_SHIFT_MS: f64 = 8_000.0;
const FAR_SHIFT_PENALTY: f64 = 0.04;
const REVALIDATE_FRAMES: usize = (45.0 * FRAMES_PER_SECOND) as usize;
const RELOCK_MIN_MS: f64 = 1_000.0;
const MIN_LOCK_SUPPORT: f64 = 0.2;
const SUPPORT_MIN_FRAMES: usize = (240.0 * FRAMES_PER_SECOND) as usize;
const SUPPORT_WINDOW_MS: f64 = 100.0;
const STABLE_SHIFT_TOLERANCE_MS: f64 = 250.0;
const JUMP_THRESHOLD_MS: f64 = 1_000.0;
const REFINE_RANGE_MS: f64 = 1_500.0;
const REFINE_MIN_PROMINENCE: f64 = 0.05;
const REFINE_MIN_MOVEMENT_MS: f64 = 40.0;
const MIN_SEGMENT_MS: i64 = 30_000;
const NEAR_PEAK_TOLERANCE: f64 = 0.01;
const RETRACT_AFTER_CUES: usize = 35;
const RETRACT_DISAGREEMENT_MS: f64 = 1_000.0;
const RETRACT_DISAGREEING_RUNS: i32 = 3;
const FRAMES_PER_SECOND: f64 = 1_000.0 / FRAME_DURATION_MS;
const NON_UNIT_SCALES: [f64; 6] = [
    24_000.0 / 23_976.0,
    23_976.0 / 24_000.0,
    25.0 / 23.976,
    23.976 / 25.0,
    25.0 / 24.0,
    24.0 / 25.0,
];

struct StartsCache {
    last: Option<(usize, usize, PreparedSpeech)>,
}
impl StartsCache {
    fn new() -> Self {
        Self { last: None }
    }
    fn get(&mut self, segments: &[SpeechSegment]) -> Option<&PreparedSpeech> {
        let ptr = segments.as_ptr() as usize;
        let len = segments.len();
        let hit = self
            .last
            .as_ref()
            .is_some_and(|(last_ptr, last_len, _)| *last_ptr == ptr && *last_len == len);
        if !hit {
            let starts = SubtitleAudioAligner::speech_starts(segments);
            let prepared = SubtitleAudioAligner::prepare(
                &starts,
                -MAX_SHIFT_MS,
                MAX_SHIFT_MS,
                SubtitleAudioAligner::DETECTOR_BIAS_MS,
            );
            self.last = prepared.map(|prepared| (ptr, len, prepared));
        }
        self.last.as_ref().map(|(_, _, prepared)| prepared)
    }
}

fn round_to_long(value: f64) -> i64 {
    (value + 0.5).floor() as i64
}
fn segments_from(
    timeline: &SpeechTimeline,
    from_frame: usize,
    to_frame: Option<usize>,
    max_frames: Option<usize>,
) -> Vec<SpeechSegment> {
    timeline.segments(from_frame, to_frame, DEFAULT_JOIN_GAP_FRAMES, max_frames)
}

#[derive(Debug, Clone, PartialEq)]
pub struct SubtitleSyncSegment {
    pub from_media_ms: i64,
    pub scale: f64,
    pub shift_ms: f64,
}
impl SubtitleSyncSegment {
    pub fn new(from_media_ms: i64, scale: f64, shift_ms: f64) -> Self {
        Self {
            from_media_ms,
            scale,
            shift_ms,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SubtitleSyncModel {
    pub segments: Vec<SubtitleSyncSegment>,
}
impl SubtitleSyncModel {
    pub fn new(segments: Vec<SubtitleSyncSegment>) -> Self {
        assert!(!segments.is_empty());
        Self { segments }
    }
    pub fn segment_at(&self, position_ms: i64) -> &SubtitleSyncSegment {
        self.segments
            .iter()
            .rev()
            .find(|segment| segment.from_media_ms <= position_ms)
            .unwrap_or(&self.segments[0])
    }
    pub fn delay_us_at(&self, position_us: i64) -> i64 {
        let segment = self.segment_at(position_us / 1_000);
        let subtitle_time_us = (position_us as f64 - segment.shift_ms * 1_000.0) / segment.scale;
        round_to_long(position_us as f64 - subtitle_time_us)
    }
    pub fn media_time_us(&self, subtitle_us: i64) -> Option<i64> {
        for (index, segment) in self.segments.iter().enumerate() {
            let media_us = round_to_long(subtitle_us as f64 * segment.scale + segment.shift_ms * 1_000.0);
            let from_us = if index == 0 {
                i64::MIN
            } else {
                segment.from_media_ms * 1_000
            };
            let until_us = self
                .segments
                .get(index + 1)
                .map(|next| next.from_media_ms * 1_000)
                .unwrap_or(i64::MAX);
            if media_us >= from_us && media_us < until_us {
                return Some(media_us);
            }
        }
        None
    }
}

#[derive(Debug, Clone)]
pub struct ProvisionalPolicy {
    pub enabled: bool,
    pub min_known_seconds: f64,
    pub min_cues: usize,
    pub min_speech_seconds: f64,
    pub min_prominence: f64,
    pub agreement_ms: f64,
    pub min_movement_ms: f64,
    pub required_repeats: i32,
    pub unit_scale_only: bool,
    pub min_evidence_growth_seconds: f64,
    pub near_range_ms: f64,
    pub near_min_cues: usize,
    pub near_min_prominence: f64,
    pub near_required_repeats: i32,
    pub near_min_evidence_growth_seconds: f64,
    pub near_rate_margin: f64,
    pub rate_veto_margin: f64,
}
impl Default for ProvisionalPolicy {
    fn default() -> Self {
        Self {
            enabled: true,
            min_known_seconds: 20.0,
            min_cues: 8,
            min_speech_seconds: 5.0,
            min_prominence: 0.15,
            agreement_ms: 300.0,
            min_movement_ms: 120.0,
            required_repeats: 3,
            unit_scale_only: true,
            min_evidence_growth_seconds: 20.0,
            near_range_ms: 8_000.0,
            near_min_cues: 5,
            near_min_prominence: 0.08,
            near_required_repeats: 2,
            near_min_evidence_growth_seconds: 10.0,
            near_rate_margin: -1.0,
            rate_veto_margin: 0.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    NotEnoughEvidence,
    Searching(Option<Estimate>),
    Provisional(SubtitleSyncModel, Estimate),
    Retracted(Estimate),
    Locked(SubtitleSyncModel, Estimate),
    Refined(SubtitleSyncModel, Estimate),
    Jumped(SubtitleSyncModel, Estimate),
    Unchanged(Option<Estimate>),
}

pub struct AudioSyncTracker {
    track: SubtitleSpeechTrack,
    provisional_policy: ProvisionalPolicy,
    pub model: Option<SubtitleSyncModel>,
    pub provisional_model: Option<SubtitleSyncModel>,
    previous_candidate: Option<Estimate>,
    agreeing_runs: i32,
    disagreeing_runs: i32,
    provisional_blocked: bool,
    streak_start_analysed_seconds: f64,
    pub last_estimate: Option<Estimate>,
    pub waiting_reason: String,
    follow_runs: i32,
    pending_jump: Option<Estimate>,
    live_confirmed: bool,
    revalidated_frames: usize,
    searched_frames: i64,
    searched_playhead_frame: i64,
}

impl AudioSyncTracker {
    pub fn new(track: SubtitleSpeechTrack) -> Self {
        Self::with_policy(track, ProvisionalPolicy::default())
    }
    pub fn with_policy(track: SubtitleSpeechTrack, provisional_policy: ProvisionalPolicy) -> Self {
        Self {
            track,
            provisional_policy,
            model: None,
            provisional_model: None,
            previous_candidate: None,
            agreeing_runs: 0,
            disagreeing_runs: 0,
            provisional_blocked: false,
            streak_start_analysed_seconds: 0.0,
            last_estimate: None,
            waiting_reason: "Waiting for analysed audio".to_string(),
            follow_runs: 0,
            pending_jump: None,
            live_confirmed: false,
            revalidated_frames: 0,
            searched_frames: i64::from(i32::MIN) / 2,
            searched_playhead_frame: 0,
        }
    }
    pub fn adopt(&mut self, adopted: SubtitleSyncModel) {
        self.model = Some(adopted);
        self.provisional_model = None;
        self.pending_jump = None;
        self.live_confirmed = true;
        self.agreeing_runs = 0;
        self.disagreeing_runs = 0;
    }
    pub fn update(&mut self, timeline: &SpeechTimeline, playback_position_ms: i64) -> Outcome {
        let Some((first, last)) = timeline.known_range() else {
            self.waiting_reason = "Waiting for analysed audio".to_string();
            return Outcome::NotEnoughEvidence;
        };
        if self.model.is_none() {
            self.search(timeline, playback_position_ms)
        } else {
            let current = self.model.clone().expect("model");
            self.follow(timeline, (first, last), &current, playback_position_ms)
        }
    }
    fn search(&mut self, timeline: &SpeechTimeline, playback_position_ms: i64) -> Outcome {
        let segments = segments_from(timeline, 0, None, Some(MAX_ANALYSIS_FRAMES));
        let known_frames: usize = segments.iter().map(SpeechSegment::known_frames).sum();
        let provisional_frames = (self.provisional_policy.min_known_seconds * FRAMES_PER_SECOND) as usize;
        let min_frames = if self.provisional_policy.enabled {
            MIN_KNOWN_FRAMES.min(provisional_frames)
        } else {
            MIN_KNOWN_FRAMES
        };
        if known_frames < min_frames {
            self.waiting_reason = format!(
                "Collecting audio (need {}s for a first estimate)",
                (min_frames as f64 / FRAMES_PER_SECOND) as i32
            );
            return Outcome::NotEnoughEvidence;
        }
        let playhead_frame = (playback_position_ms as f64 / FRAME_DURATION_MS) as i64;
        if (known_frames as i64 - self.searched_frames) < SEARCH_MIN_NEW_FRAMES as i64
            && known_frames >= SEARCH_SKIP_FROM_FRAMES
            && self.last_estimate.as_ref().map_or(1.0, |e| e.peak) < SEARCH_SKIP_MAX_PEAK
            && (playhead_frame - self.searched_playhead_frame).abs() < SEARCH_MIN_NEW_FRAMES as i64
        {
            return Outcome::Searching(self.last_estimate.clone());
        }
        self.searched_frames = known_frames as i64;
        self.searched_playhead_frame = playhead_frame;
        let Some(speech) = SubtitleAudioAligner::prepare(
            &segments,
            -MAX_SHIFT_MS,
            MAX_SHIFT_MS,
            SubtitleAudioAligner::DETECTOR_BIAS_MS,
        ) else {
            self.waiting_reason =
                "Speech activity is too constant to compare (silence, music or flat detector output)"
                    .to_string();
            self.last_estimate = None;
            return Outcome::NotEnoughEvidence;
        };
        let Some(raw_estimate) =
            speech.estimate(&self.track, &SubtitleAudioAligner::CANDIDATE_SCALES, None, None)
        else {
            self.waiting_reason = "No usable subtitle overlap within the 60s offset search".to_string();
            self.last_estimate = None;
            return Outcome::NotEnoughEvidence;
        };
        let mut starts_cache = StartsCache::new();
        let estimate = self.stretched_when_clear(&speech, &segments, raw_estimate, &mut starts_cache);
        self.last_estimate = Some(estimate.clone());
        let rival = Self::rival_rate(
            &speech,
            &self.track,
            &estimate,
            &SubtitleAudioAligner::CANDIDATE_SCALES,
        );
        let blocker = Self::lock_blocker_cached(
            &estimate,
            &segments,
            known_frames,
            &self.track,
            rival.as_ref(),
            &mut starts_cache,
        );
        if blocker.is_none() {
            self.waiting_reason.clear();
            let locked = SubtitleSyncModel::new(vec![SubtitleSyncSegment::new(
                0,
                estimate.scale,
                estimate.shift_ms,
            )]);
            self.model = Some(locked.clone());
            self.provisional_model = None;
            self.live_confirmed = false;
            self.revalidated_frames = known_frames;
            return Outcome::Locked(locked, estimate);
        }
        if let Some(outcome) = self.local_lock(timeline, &segments, playback_position_ms, &mut starts_cache) {
            return outcome;
        }
        self.waiting_reason = blocker.unwrap_or_default();
        let policy = self.provisional_policy.clone();
        let candidate = if !policy.unit_scale_only || estimate.scale == 1.0 {
            estimate.clone()
        } else {
            match speech.estimate(&self.track, &[1.0], None, None) {
                Some(value) => value,
                None => return Outcome::Searching(Some(estimate)),
            }
        };
        let near_unit = speech.estimate(
            &self.track,
            &[1.0],
            Some(-policy.near_range_ms),
            Some(policy.near_range_ms),
        );
        let near_rated = if policy.near_rate_margin >= 0.0 && near_unit.is_some() {
            speech
                .estimate(
                    &self.track,
                    &NON_UNIT_SCALES,
                    Some(-policy.near_range_ms),
                    Some(policy.near_range_ms),
                )
                .filter(|fit| {
                    !fit.at_search_edge
                        && fit.peak >= near_unit.as_ref().expect("near").peak + policy.near_rate_margin
                })
        } else {
            None
        };
        let near = near_rated.or(near_unit);
        let use_near = near.as_ref().is_some_and(|n| {
            !n.at_search_edge
                && (candidate.shift_ms.abs() <= policy.near_range_ms
                    || n.peak >= candidate.peak - NEAR_PEAK_TOLERANCE)
        });
        let best = if use_near {
            near.clone().expect("near")
        } else {
            candidate
        };
        if policy.rate_veto_margin >= 0.0
            && best.scale == 1.0
            && estimate.scale != 1.0
            && estimate.peak >= best.peak + policy.rate_veto_margin
        {
            if let Some(outcome) = self.retraction(&estimate, &estimate) {
                return outcome;
            }
            return Outcome::Searching(Some(estimate));
        }
        if let Some(outcome) = self.retraction(&best, &estimate) {
            return outcome;
        }
        if self.provisional_blocked {
            return Outcome::Searching(Some(estimate));
        }
        self.provisional(&best, use_near)
            .unwrap_or(Outcome::Searching(Some(estimate)))
    }
    fn stretched_when_clear(
        &self,
        speech: &PreparedSpeech,
        segments: &[SpeechSegment],
        estimate: Estimate,
        starts_cache: &mut StartsCache,
    ) -> Estimate {
        let rate_23976 = if estimate.scale == 25.0 / 24.0 {
            Some(25.0 / 23.976)
        } else if estimate.scale == 24.0 / 25.0 {
            Some(23.976 / 25.0)
        } else {
            None
        };
        if let Some(rate) = rate_23976 {
            return self.pal_rate(speech, segments, estimate, rate, starts_cache);
        }
        if estimate.scale != 1.0 {
            return estimate;
        }
        let Some(neighbour) = speech.estimate(&self.track, &[NEAR_RATE, 1.0 / NEAR_RATE], None, None) else {
            return estimate;
        };
        if neighbour.at_search_edge || neighbour.peak < estimate.peak + STRETCH_OVERLAP_MARGIN {
            return estimate;
        }
        let starts_track = self.track.starts();
        let Some(plain_starts) = starts_cache
            .get(segments)
            .and_then(|starts| starts.estimate(starts_track, &[1.0], None, None))
        else {
            return estimate;
        };
        let Some(stretched_starts) = starts_cache
            .get(segments)
            .and_then(|starts| starts.estimate(starts_track, &[neighbour.scale], None, None))
        else {
            return estimate;
        };
        if stretched_starts.peak >= plain_starts.peak + STRETCH_STARTS_MARGIN {
            neighbour
        } else {
            estimate
        }
    }
    fn pal_rate(
        &self,
        speech: &PreparedSpeech,
        segments: &[SpeechSegment],
        estimate: Estimate,
        rate23976: f64,
        starts_cache: &mut StartsCache,
    ) -> Estimate {
        let Some(neighbour) = speech.estimate(&self.track, &[rate23976], None, None) else {
            return estimate;
        };
        if neighbour.at_search_edge {
            return estimate;
        }
        if estimate.peak < neighbour.peak + STRETCH_OVERLAP_MARGIN {
            return neighbour;
        }
        let starts_track = self.track.starts();
        let Some(base_starts) = starts_cache
            .get(segments)
            .and_then(|starts| starts.estimate(starts_track, &[estimate.scale], None, None))
        else {
            return estimate;
        };
        let Some(neighbour_starts) = starts_cache
            .get(segments)
            .and_then(|starts| starts.estimate(starts_track, &[rate23976], None, None))
        else {
            return estimate;
        };
        if neighbour_starts.peak > base_starts.peak + STRETCH_STARTS_MARGIN {
            neighbour
        } else {
            estimate
        }
    }
    fn local_lock(
        &mut self,
        timeline: &SpeechTimeline,
        all: &[SpeechSegment],
        playback_position_ms: i64,
        starts_cache: &mut StartsCache,
    ) -> Option<Outcome> {
        let playhead_frame = (playback_position_ms as f64 / FRAME_DURATION_MS) as i64;
        let from = (playhead_frame - LOCAL_BACK_FRAMES).max(0) as usize;
        let to = (playhead_frame + LOCAL_AHEAD_FRAMES).max(0) as usize;
        let local = segments_from(timeline, from, Some(to), Some(MAX_ANALYSIS_FRAMES));
        let local_frames: usize = local.iter().map(SpeechSegment::known_frames).sum();
        let all_frames: usize = all.iter().map(SpeechSegment::known_frames).sum();
        if local_frames < MIN_LOCAL_FRAMES || local_frames >= all_frames {
            return None;
        }
        let speech = SubtitleAudioAligner::prepare(
            &local,
            -MAX_SHIFT_MS,
            MAX_SHIFT_MS,
            SubtitleAudioAligner::DETECTOR_BIAS_MS,
        )?;
        let estimate = speech.estimate(&self.track, &SubtitleAudioAligner::CANDIDATE_SCALES, None, None)?;
        let rival = Self::rival_rate(
            &speech,
            &self.track,
            &estimate,
            &SubtitleAudioAligner::CANDIDATE_SCALES,
        );
        if Self::lock_blocker_cached(
            &estimate,
            &local,
            local_frames,
            &self.track,
            rival.as_ref(),
            starts_cache,
        )
        .is_some()
        {
            return None;
        }
        let neighbour = speech.estimate(
            &self.track,
            &[estimate.scale * NEAR_RATE, estimate.scale / NEAR_RATE],
            None,
            None,
        );
        if let Some(neighbour) = neighbour
            && neighbour.peak > estimate.peak - LOCAL_RATE_MARGIN
        {
            return None;
        }
        let penalty = (if estimate.scale != 1.0 {
            NON_STANDARD_RATE_PENALTY
        } else {
            0.0
        }) + (if estimate.shift_ms.abs() > NEAR_SHIFT_MS {
            FAR_SHIFT_PENALTY
        } else {
            0.0
        });
        if !Self::starts_agree_cached(&local, &estimate, self.track.starts(), penalty, starts_cache) {
            return None;
        }
        let locked = SubtitleSyncModel::new(vec![SubtitleSyncSegment::new(
            0,
            estimate.scale,
            estimate.shift_ms,
        )]);
        self.model = Some(locked.clone());
        self.last_estimate = Some(estimate.clone());
        self.provisional_model = None;
        self.waiting_reason.clear();
        self.live_confirmed = true;
        self.revalidated_frames = timeline.known_frame_count();
        Some(Outcome::Locked(locked, estimate))
    }
    fn provisional(&mut self, estimate: &Estimate, near: bool) -> Option<Outcome> {
        let policy = self.provisional_policy.clone();
        let previous = self.previous_candidate.clone();
        self.previous_candidate = Some(estimate.clone());
        if !policy.enabled {
            return None;
        }
        let min_prominence = if near {
            policy.near_min_prominence
        } else {
            policy.min_prominence
        };
        let required_prominence = if is_standard_rate(estimate.scale) {
            min_prominence
        } else {
            min_prominence + NON_STANDARD_RATE_PENALTY
        };
        let min_cues = if near {
            policy.near_min_cues
        } else {
            policy.min_cues
        };
        let credible = !estimate.at_search_edge
            && estimate.cue_count >= min_cues
            && estimate.speech_seconds >= policy.min_speech_seconds
            && estimate.prominence >= required_prominence;
        let agrees = previous.as_ref().is_some_and(|p| {
            p.scale == estimate.scale && (p.shift_ms - estimate.shift_ms).abs() <= policy.agreement_ms
        });
        self.agreeing_runs = if !credible {
            0
        } else if agrees {
            self.agreeing_runs + 1
        } else {
            1
        };
        if self.agreeing_runs == 1 {
            self.streak_start_analysed_seconds = estimate.analysed_seconds;
        }
        let repeats = if near {
            policy.near_required_repeats
        } else {
            policy.required_repeats
        };
        let growth = if near {
            policy.near_min_evidence_growth_seconds
        } else {
            policy.min_evidence_growth_seconds
        };
        if self.agreeing_runs < repeats {
            return None;
        }
        if estimate.analysed_seconds - self.streak_start_analysed_seconds < growth {
            return None;
        }
        if let Some(current) = self.provisional_model.as_ref().and_then(|m| m.segments.first())
            && current.scale == estimate.scale
            && (current.shift_ms - estimate.shift_ms).abs() < policy.min_movement_ms
        {
            return None;
        }
        let updated = SubtitleSyncModel::new(vec![SubtitleSyncSegment::new(
            0,
            estimate.scale,
            estimate.shift_ms,
        )]);
        self.provisional_model = Some(updated.clone());
        Some(Outcome::Provisional(updated, estimate.clone()))
    }
    fn retraction(&mut self, best: &Estimate, global: &Estimate) -> Option<Outcome> {
        let applied = self.provisional_model.as_ref()?.segments.first()?;
        self.disagreeing_runs = if (best.shift_ms - applied.shift_ms).abs() > RETRACT_DISAGREEMENT_MS {
            self.disagreeing_runs + 1
        } else {
            0
        };
        let stale = global.cue_count >= RETRACT_AFTER_CUES;
        if !stale && self.disagreeing_runs < RETRACT_DISAGREEING_RUNS {
            return None;
        }
        self.provisional_model = None;
        self.provisional_blocked = stale;
        self.agreeing_runs = 0;
        self.disagreeing_runs = 0;
        Some(Outcome::Retracted(best.clone()))
    }
    fn follow(
        &mut self,
        timeline: &SpeechTimeline,
        known: (usize, usize),
        current: &SubtitleSyncModel,
        playback_position_ms: i64,
    ) -> Outcome {
        let segment = current.segments.last().expect("segment").clone();
        let segment_start_frame = (segment.from_media_ms as f64 / FRAME_DURATION_MS) as i64;
        let to = known.1 + 1;
        let playhead_frame = (playback_position_ms as f64 / FRAME_DURATION_MS) as i64;
        let local_from = (known.0 as i64)
            .max(segment_start_frame)
            .max(playhead_frame - LOCAL_BACK_FRAMES)
            .max(0) as usize;
        let local_to = (to as i64).min(playhead_frame + LOCAL_AHEAD_FRAMES).max(0) as usize;
        if local_to >= local_from
            && local_to - local_from >= MIN_LOCAL_FRAMES
            && timeline.known_frames_in(local_from, local_to) >= MIN_LOCAL_FRAMES
        {
            let local = SubtitleAudioAligner::estimate_probabilities(
                &timeline.snapshot(local_from, local_to),
                local_from as i64,
                &self.track,
                &[segment.scale],
                -MAX_SHIFT_MS,
                MAX_SHIFT_MS,
                SubtitleAudioAligner::DETECTOR_BIAS_MS,
            );
            if let Some(local) = local.as_ref()
                && has_enough_evidence(local, MIN_LOCAL_CUES)
                && !local.at_search_edge
                && (local.shift_ms - segment.shift_ms).abs() <= STABLE_SHIFT_TOLERANCE_MS
                && local.separation >= ACCEPT_SEPARATION
            {
                self.live_confirmed = true;
            }
            if let Some(local) = local.as_ref()
                && has_enough_evidence(local, MIN_LOCAL_CUES)
                && !local.at_search_edge
                && (local.shift_ms - segment.shift_ms).abs() > JUMP_THRESHOLD_MS
                && local.prominence >= ACCEPT_PROMINENCE
            {
                let pending = self.pending_jump.clone();
                self.pending_jump = Some(local.clone());
                if let Some(pending) = pending
                    && (pending.shift_ms - local.shift_ms).abs() <= STABLE_SHIFT_TOLERANCE_MS
                {
                    self.pending_jump = None;
                    if !self.live_confirmed && current.segments.len() == 1 {
                        return self.relock(timeline, local, segment.scale);
                    }
                    if let Some(split) = Self::find_change_point(
                        timeline,
                        &self.track,
                        local_from,
                        local_to,
                        &segment,
                        local.shift_ms,
                    ) {
                        let mut segments = current.segments.clone();
                        segments.push(SubtitleSyncSegment::new(split, segment.scale, local.shift_ms));
                        let jumped = SubtitleSyncModel::new(segments);
                        self.model = Some(jumped.clone());
                        self.last_estimate = Some(local.clone());
                        return Outcome::Jumped(jumped, local.clone());
                    }
                }
                return Outcome::Unchanged(Some(local.clone()));
            }
            self.pending_jump = None;
        }
        if current.segments.len() == 1
            && let Some(outcome) = self.revalidate(timeline, &segment)
        {
            return outcome;
        }
        let heard = segments_from(
            timeline,
            segment_start_frame.max(0) as usize,
            None,
            Some(MAX_ANALYSIS_FRAMES),
        );
        let heard_frames: usize = heard.iter().map(SpeechSegment::known_frames).sum();
        if heard_frames < MIN_KNOWN_FRAMES {
            return Outcome::Unchanged(None);
        }
        self.follow_runs += 1;
        if heard_frames >= RATE_CHECK_MIN_FRAMES
            && self.follow_runs % RATE_CHECK_EVERY_RUNS == 0
            && let Some(outcome) = self.rate_correction(&heard, current, &segment)
        {
            return outcome;
        }
        let Some(refined) = SubtitleAudioAligner::estimate(
            &heard,
            &self.track,
            &[segment.scale],
            segment.shift_ms - REFINE_RANGE_MS,
            segment.shift_ms + REFINE_RANGE_MS,
            SubtitleAudioAligner::DETECTOR_BIAS_MS,
        ) else {
            return Outcome::Unchanged(None);
        };
        self.last_estimate = Some(refined.clone());
        if refined.prominence < REFINE_MIN_PROMINENCE || !has_enough_evidence(&refined, MIN_CUES) {
            return Outcome::Unchanged(Some(refined));
        }
        let movement = (refined.shift_ms - segment.shift_ms).abs();
        if movement < REFINE_MIN_MOVEMENT_MS || movement > REFINE_RANGE_MS - 2.0 * FRAME_DURATION_MS {
            return Outcome::Unchanged(Some(refined));
        }
        let mut segments = current.segments.clone();
        if let Some(last) = segments.last_mut() {
            last.shift_ms = refined.shift_ms;
        }
        let updated = SubtitleSyncModel::new(segments);
        self.model = Some(updated.clone());
        Outcome::Refined(updated, refined)
    }
    fn relock(&mut self, timeline: &SpeechTimeline, local: &Estimate, old_scale: f64) -> Outcome {
        let heard = segments_from(timeline, 0, None, Some(MAX_ANALYSIS_FRAMES));
        let scales: Vec<f64> = if old_scale == 1.0 {
            vec![1.0]
        } else {
            vec![1.0, old_scale]
        };
        let reach = REFINE_RANGE_MS + SubtitleAudioAligner::EDGE_MARGIN_MS;
        let refined = SubtitleAudioAligner::prepare(
            &heard,
            -MAX_SHIFT_MS,
            MAX_SHIFT_MS,
            SubtitleAudioAligner::DETECTOR_BIAS_MS,
        )
        .and_then(|speech| {
            speech.estimate(
                &self.track,
                &scales,
                Some(local.shift_ms - reach),
                Some(local.shift_ms + reach),
            )
        })
        .filter(|fit| !fit.at_search_edge)
        .unwrap_or_else(|| local.clone());
        let relocked =
            SubtitleSyncModel::new(vec![SubtitleSyncSegment::new(0, refined.scale, refined.shift_ms)]);
        self.model = Some(relocked.clone());
        self.last_estimate = Some(refined.clone());
        self.live_confirmed = true;
        self.revalidated_frames = timeline.known_frame_count();
        Outcome::Jumped(relocked, refined)
    }
    fn revalidate(&mut self, timeline: &SpeechTimeline, segment: &SubtitleSyncSegment) -> Option<Outcome> {
        let known_frames = timeline.known_frame_count();
        if known_frames.saturating_sub(self.revalidated_frames) < REVALIDATE_FRAMES {
            return None;
        }
        self.revalidated_frames = known_frames;
        let heard = segments_from(timeline, 0, None, Some(MAX_ANALYSIS_FRAMES));
        let heard_frames: usize = heard.iter().map(SpeechSegment::known_frames).sum();
        let speech = SubtitleAudioAligner::prepare(
            &heard,
            -MAX_SHIFT_MS,
            MAX_SHIFT_MS,
            SubtitleAudioAligner::DETECTOR_BIAS_MS,
        )?;
        if heard_frames >= SUPPORT_MIN_FRAMES
            && let Some(support) = speech.estimate(
                &self.track,
                &[segment.scale],
                Some(segment.shift_ms - SUPPORT_WINDOW_MS),
                Some(segment.shift_ms + SUPPORT_WINDOW_MS),
            )
            && support.peak < MIN_LOCK_SUPPORT
        {
            return Some(self.withdraw_lock(&support));
        }
        let mut starts_cache = StartsCache::new();
        let fresh = speech
            .estimate(&self.track, &SubtitleAudioAligner::CANDIDATE_SCALES, None, None)
            .map(|estimate| self.stretched_when_clear(&speech, &heard, estimate, &mut starts_cache))?;
        let rival = Self::rival_rate(
            &speech,
            &self.track,
            &fresh,
            &SubtitleAudioAligner::CANDIDATE_SCALES,
        );
        if Self::lock_blocker_cached(
            &fresh,
            &heard,
            heard_frames,
            &self.track,
            rival.as_ref(),
            &mut starts_cache,
        )
        .is_some()
        {
            return None;
        }
        let middle = heard.get(heard.len() / 2)?;
        let mid_ms = (middle.from_frame + middle.probabilities.len() / 2) as f64 * FRAME_DURATION_MS;
        let subtitle_ms = (mid_ms - segment.shift_ms) / segment.scale;
        let apart = (subtitle_ms * fresh.scale + fresh.shift_ms - mid_ms).abs();
        if apart <= RELOCK_MIN_MS {
            return None;
        }
        let relocked = SubtitleSyncModel::new(vec![SubtitleSyncSegment::new(0, fresh.scale, fresh.shift_ms)]);
        self.model = Some(relocked.clone());
        self.last_estimate = Some(fresh.clone());
        self.live_confirmed = false;
        Some(Outcome::Jumped(relocked, fresh))
    }
    fn withdraw_lock(&mut self, support: &Estimate) -> Outcome {
        self.model = None;
        self.provisional_model = None;
        self.provisional_blocked = true;
        self.previous_candidate = None;
        self.pending_jump = None;
        self.live_confirmed = false;
        self.agreeing_runs = 0;
        self.disagreeing_runs = 0;
        self.last_estimate = Some(support.clone());
        Outcome::Retracted(support.clone())
    }
    fn rate_correction(
        &mut self,
        heard: &[SpeechSegment],
        current: &SubtitleSyncModel,
        segment: &SubtitleSyncSegment,
    ) -> Option<Outcome> {
        let speech = SubtitleAudioAligner::prepare(
            heard,
            -MAX_SHIFT_MS,
            MAX_SHIFT_MS,
            SubtitleAudioAligner::DETECTOR_BIAS_MS,
        )?;
        let here = speech.estimate(&self.track, &[segment.scale], None, None)?;
        let neighbour = speech.estimate(
            &self.track,
            &[segment.scale * NEAR_RATE, segment.scale / NEAR_RATE],
            None,
            None,
        )?;
        if neighbour.at_search_edge || neighbour.peak < here.peak + RATE_SWITCH_MARGIN {
            return None;
        }
        let mut segments = current.segments.clone();
        if let Some(last) = segments.last_mut() {
            last.scale = neighbour.scale;
            last.shift_ms = neighbour.shift_ms;
        }
        let updated = SubtitleSyncModel::new(segments);
        self.model = Some(updated.clone());
        self.last_estimate = Some(neighbour.clone());
        Some(Outcome::Refined(updated, neighbour))
    }
    fn find_change_point(
        timeline: &SpeechTimeline,
        track: &SubtitleSpeechTrack,
        from: usize,
        to: usize,
        segment: &SubtitleSyncSegment,
        new_shift_ms: f64,
    ) -> Option<i64> {
        Self::change_point(
            timeline,
            track,
            from,
            to,
            segment.scale,
            segment.shift_ms,
            new_shift_ms,
        )
        .map(|point| point.max(segment.from_media_ms + MIN_SEGMENT_MS))
    }
    pub fn change_point(
        timeline: &SpeechTimeline,
        track: &SubtitleSpeechTrack,
        from: usize,
        to: usize,
        scale: f64,
        old_shift_ms: f64,
        new_shift_ms: f64,
    ) -> Option<i64> {
        let frame_ms = FRAME_DURATION_MS;
        let probabilities = timeline.snapshot(from, to);
        let mut sum = 0.0;
        let mut count = 0usize;
        for p in &probabilities {
            if !p.is_nan() {
                sum += f64::from(*p);
                count += 1;
            }
        }
        if count == 0 {
            return None;
        }
        let mean = sum / count as f64;
        let bias_frames = SubtitleAudioAligner::DETECTOR_BIAS_MS / frame_ms;
        let old_lag = round_to_long((old_shift_ms / frame_ms) + bias_frames) as i32;
        let new_lag = round_to_long((new_shift_ms / frame_ms) + bias_frames) as i32;
        let old_track = track.render(from as i64 - old_lag as i64, to as i64 - old_lag as i64, scale);
        let new_track = track.render(from as i64 - new_lag as i64, to as i64 - new_lag as i64, scale);
        let mut suffix = 0.0;
        let mut best_suffix = 0.0;
        let mut best_index: i32 = -1;
        for i in (0..probabilities.len()).rev() {
            let p = probabilities[i];
            if !p.is_nan() {
                suffix += (f64::from(p) - mean) * (new_track[i] - old_track[i]);
            }
            if suffix > best_suffix {
                best_suffix = suffix;
                best_index = i as i32;
            }
        }
        if best_index < 0 {
            return None;
        }
        Some(round_to_long(((from + best_index as usize) as f64) * frame_ms))
    }
    pub fn is_lockable(
        estimate: &Estimate,
        segments: &[SpeechSegment],
        known_frames: usize,
        track: &SubtitleSpeechTrack,
        rival: Option<&Estimate>,
    ) -> bool {
        Self::lock_blocker(estimate, segments, known_frames, track, rival).is_none()
    }
    pub fn rival_rate(
        speech: &PreparedSpeech,
        track: &SubtitleSpeechTrack,
        estimate: &Estimate,
        scales: &[f64],
    ) -> Option<Estimate> {
        scales
            .iter()
            .copied()
            .filter(|scale| rate_family(*scale) != rate_family(estimate.scale))
            .filter_map(|scale| {
                speech
                    .estimate(track, &[scale], None, None)
                    .filter(|rival| !rival.at_search_edge)
            })
            .max_by(|a, b| a.peak.total_cmp(&b.peak))
    }
    pub fn lock_blocker(
        estimate: &Estimate,
        segments: &[SpeechSegment],
        known_frames: usize,
        track: &SubtitleSpeechTrack,
        rival: Option<&Estimate>,
    ) -> Option<String> {
        let mut starts_cache = StartsCache::new();
        Self::lock_blocker_cached(estimate, segments, known_frames, track, rival, &mut starts_cache)
    }
    fn lock_blocker_cached(
        estimate: &Estimate,
        segments: &[SpeechSegment],
        known_frames: usize,
        track: &SubtitleSpeechTrack,
        rival: Option<&Estimate>,
        starts_cache: &mut StartsCache,
    ) -> Option<String> {
        let mut required_separation = ACCEPT_SEPARATION;
        if estimate.scale != 1.0 {
            required_separation += NON_STANDARD_RATE_PENALTY;
        }
        if estimate.shift_ms.abs() > NEAR_SHIFT_MS {
            required_separation += FAR_SHIFT_PENALTY;
        }
        if known_frames < MIN_KNOWN_FRAMES {
            return Some("Collecting audio (need 60s for confirmation)".to_string());
        }
        if estimate.cue_count < MIN_CUES {
            return Some(format!("Too few overlapping dialogue lines (need {MIN_CUES})"));
        }
        if estimate.speech_seconds < MIN_SPEECH_SECONDS {
            return Some(format!(
                "Too little detected speech (need {}s)",
                MIN_SPEECH_SECONDS as i32
            ));
        }
        if estimate.at_search_edge {
            return Some("Best timing is at the 60s search boundary; match is unreliable".to_string());
        }
        if let Some(rival) = rival
            && rival.peak >= estimate.peak - RATE_FAMILY_MARGIN
            && !Self::starts_prefer_rate(segments, estimate, rival, track, starts_cache)
        {
            return Some(
                "Another frame rate matches almost as well; waiting for audio that tells them apart"
                    .to_string(),
            );
        }
        if estimate.separation < required_separation
            && !(known_frames >= START_MIN_KNOWN_FRAMES
                && Self::starts_agree_cached(
                    segments,
                    estimate,
                    track,
                    required_separation - ACCEPT_SEPARATION,
                    starts_cache,
                ))
        {
            return Some("Several timings match similarly; waiting for a clearer match".to_string());
        }
        if !Self::confirmed_by_both_halves(segments, estimate, track) {
            return Some("Timing does not agree across both halves of the analysed audio".to_string());
        }
        None
    }
    fn starts_agree_cached(
        segments: &[SpeechSegment],
        estimate: &Estimate,
        track: &SubtitleSpeechTrack,
        penalty: f64,
        cache: &mut StartsCache,
    ) -> bool {
        let Some(fit) = cache
            .get(segments)
            .and_then(|starts| starts.estimate(track, &[estimate.scale], None, None))
        else {
            return false;
        };
        !fit.at_search_edge
            && (fit.shift_ms - estimate.shift_ms).abs() <= STARTS_AGREEMENT_MS
            && fit.separation >= ACCEPT_START_SEPARATION + penalty / 2.0
    }
    fn starts_prefer_rate(
        segments: &[SpeechSegment],
        estimate: &Estimate,
        rival: &Estimate,
        track: &SubtitleSpeechTrack,
        cache: &mut StartsCache,
    ) -> bool {
        let Some(own) = cache
            .get(segments)
            .and_then(|starts| starts.estimate(track, &[estimate.scale], None, None))
        else {
            return false;
        };
        let other = cache
            .get(segments)
            .and_then(|starts| starts.estimate(track, &[rival.scale], None, None))
            .map(|fit| fit.peak)
            .unwrap_or(f64::NEG_INFINITY);
        !own.at_search_edge
            && (own.shift_ms - estimate.shift_ms).abs() <= STARTS_AGREEMENT_MS
            && own.peak >= other + RATE_STARTS_MARGIN
    }
    fn confirmed_by_both_halves(
        segments: &[SpeechSegment],
        estimate: &Estimate,
        track: &SubtitleSpeechTrack,
    ) -> bool {
        let halves = split_by_known_frames(segments);
        halves.iter().all(|half| {
            let result = SubtitleAudioAligner::estimate(
                half,
                track,
                &[estimate.scale],
                -MAX_SHIFT_MS,
                MAX_SHIFT_MS,
                SubtitleAudioAligner::DETECTOR_BIAS_MS,
            );
            result.is_some_and(|result| {
                !result.at_search_edge
                    && result.cue_count >= MIN_HALF_CUES
                    && (result.shift_ms - estimate.shift_ms).abs() <= HALF_AGREEMENT_MS
            })
        })
    }
}

fn rate_family(scale: f64) -> i32 {
    if scale > 1.02 {
        1
    } else if scale < 0.98 {
        -1
    } else {
        0
    }
}
fn is_standard_rate(scale: f64) -> bool {
    (scale - 1.0).abs() < 0.002
}
fn has_enough_evidence(estimate: &Estimate, min_cues: usize) -> bool {
    estimate.cue_count >= min_cues && estimate.speech_seconds >= MIN_SPEECH_SECONDS
}
fn split_by_known_frames(segments: &[SpeechSegment]) -> Vec<Vec<SpeechSegment>> {
    let half = segments.iter().map(SpeechSegment::known_frames).sum::<usize>() / 2;
    let mut first = Vec::new();
    let mut second = Vec::new();
    let mut seen = 0usize;
    for segment in segments {
        let known = segment.known_frames();
        if seen >= half {
            second.push(segment.clone());
        } else if seen + known <= half {
            first.push(segment.clone());
        } else {
            let mut split = 0usize;
            let mut count = seen;
            while split < segment.probabilities.len() && count < half {
                if !segment.probabilities[split].is_nan() {
                    count += 1;
                }
                split += 1;
            }
            first.push(SpeechSegment {
                from_frame: segment.from_frame,
                probabilities: segment.probabilities[..split].to_vec(),
            });
            second.push(SpeechSegment {
                from_frame: segment.from_frame + split,
                probabilities: segment.probabilities[split..].to_vec(),
            });
        }
        seen += known;
    }
    vec![first, second]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audiosync::test_support::{KotlinRandom, replay, speech_for, synthetic_cues};

    #[test]
    fn retimed_lines_play_where_the_delay_would_show_them() {
        let model = SubtitleSyncModel::new(vec![
            SubtitleSyncSegment::new(0, 1.001, 1_500.0),
            SubtitleSyncSegment::new(300_000, 1.001, 3_900.0),
            SubtitleSyncSegment::new(1_200_000, 1.001, 900.0),
        ]);
        let mut dropped = 0;
        let mut subtitle_ms = 0i64;
        while subtitle_ms <= 1_800_000 {
            let Some(media_us) = model.media_time_us(subtitle_ms * 1_000) else {
                dropped += 1;
                subtitle_ms += 700;
                continue;
            };
            let shown_ms = (media_us - model.delay_us_at(media_us)) as f64 / 1_000.0;
            assert!(
                (shown_ms - subtitle_ms as f64).abs() < 1.0,
                "line at {subtitle_ms}ms plays at {}ms showing {shown_ms}ms",
                media_us / 1_000
            );
            subtitle_ms += 700;
        }
        assert!((1..=6).contains(&dropped), "dropped {dropped}");
    }

    #[test]
    fn tracker_locks_onto_matching_subtitles() {
        let cues = synthetic_cues(&mut KotlinRandom::new(21), 20 * 60_000);
        let truth = SubtitleSyncSegment::new(0, 1.0, 4_500.0);
        let speech = speech_for(&cues, truth.scale, truth.shift_ms, &mut KotlinRandom::new(22));
        let mut tracker = AudioSyncTracker::new(SubtitleSpeechTrack::from_cues(&cues));
        replay(&speech, &mut tracker);
        let model = tracker.model.expect("model");
        let delay_ms = model.delay_us_at(600_000_000) as f64 / 1_000.0;
        assert!((delay_ms - truth.shift_ms).abs() < 50.0, "delay {delay_ms}");
    }

    #[test]
    fn tracker_follows_jump_in_subtitle_timing() {
        let cues = synthetic_cues(&mut KotlinRandom::new(31), 30 * 60_000);
        let speech = SpeechTimeline::new();
        let early_cues: Vec<(i64, i64, String)> = cues.iter().filter(|c| c.0 < 720_000).cloned().collect();
        let late_cues: Vec<(i64, i64, String)> = cues.iter().filter(|c| c.0 >= 720_000).cloned().collect();
        let early = speech_for(&early_cues, 1.0, 1_000.0, &mut KotlinRandom::new(32));
        let late = speech_for(&late_cues, 1.0, 7_000.0, &mut KotlinRandom::new(33));
        let known = early.known_range().unwrap().1.max(late.known_range().unwrap().1);
        let a = early.snapshot(0, known + 1);
        let b = late.snapshot(0, known + 1);
        let split_frame = (721_000.0 / FRAME_DURATION_MS) as usize;
        for frame in 0..=known {
            let value = if frame < split_frame { a[frame] } else { b[frame] };
            speech.record(frame as i64, value);
        }
        let mut tracker = AudioSyncTracker::new(SubtitleSpeechTrack::from_cues(&cues));
        replay(&speech, &mut tracker);
        let model = tracker.model.expect("model");
        let before = model.delay_us_at(300_000_000) as f64 / 1_000.0;
        let after = model.delay_us_at(1_500_000_000) as f64 / 1_000.0;
        assert!((before - 1_000.0).abs() < 80.0, "before {before}");
        assert!((after - 7_000.0).abs() < 80.0, "after {after}");
    }

    #[test]
    fn tracker_applies_early_estimate_within_first_minute() {
        let cues = synthetic_cues(&mut KotlinRandom::new(41), 10 * 60_000);
        let truth = SubtitleSyncSegment::new(0, 1.0, 2_600.0);
        let full = speech_for(&cues, truth.scale, truth.shift_ms, &mut KotlinRandom::new(42));
        let mut tracker = AudioSyncTracker::new(SubtitleSpeechTrack::from_cues(&cues));
        let all = full.snapshot(0, full.known_range().unwrap().1 + 1);
        let live = SpeechTimeline::new();
        let mut copied = 0usize;
        let mut position_ms = 0i64;
        let mut first_move_ms: Option<i64> = None;
        while position_ms <= 120_000 && first_move_ms.is_none() {
            let horizon = all
                .len()
                .min((((position_ms + 60_000) as f64) / FRAME_DURATION_MS) as usize);
            while copied < horizon {
                if !all[copied].is_nan() {
                    live.record(copied as i64, all[copied]);
                }
                copied += 1;
            }
            tracker.update(&live, position_ms);
            let applied = tracker
                .model
                .clone()
                .or_else(|| tracker.provisional_model.clone());
            if let Some(applied) = applied {
                first_move_ms = Some(position_ms);
                let delay_ms = applied.delay_us_at(position_ms * 1_000) as f64 / 1_000.0;
                assert!(
                    (delay_ms - truth.shift_ms).abs() < 150.0,
                    "early delay {delay_ms}"
                );
            }
            position_ms += 3_000;
        }
        let moved = first_move_ms.expect("no early estimate within two minutes");
        assert!(moved <= 60_000, "first estimate only at {moved}ms");
    }

    #[test]
    fn tracker_never_locks_onto_unrelated_subtitles() {
        for seed in 0..6u64 {
            let spoken = synthetic_cues(&mut KotlinRandom::new(100 + seed as i64), 20 * 60_000);
            let unrelated = synthetic_cues(&mut KotlinRandom::new(200 + seed as i64), 20 * 60_000);
            let timeline = speech_for(&spoken, 1.0, 0.0, &mut KotlinRandom::new(300 + seed as i64));
            let mut tracker = AudioSyncTracker::new(SubtitleSpeechTrack::from_cues(&unrelated));
            replay(&timeline, &mut tracker);
            assert!(tracker.model.is_none(), "false lock with seed {seed}");
            assert!(
                tracker.provisional_model.is_none(),
                "false early estimate with seed {seed}"
            );
        }
    }
}
