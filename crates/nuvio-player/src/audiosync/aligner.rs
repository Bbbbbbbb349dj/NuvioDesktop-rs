//! Finds where a subtitle file lines up with detected speech (`SubtitleAudioAligner.kt`).
//!
//! For each candidate playback-rate ratio the subtitle track is rendered to the 32 ms speech grid
//! and the masked Pearson correlation against speech probability is computed for every lag with
//! FFTs. The mapping is media time = subtitle time * scale + shift.

use std::cell::RefCell;
use std::collections::HashMap;

use super::fft::{fft_for, fft_size_for};
use super::timeline::{FRAME_DURATION_MS, SpeechSegment};
use super::track::SubtitleSpeechTrack;

pub struct SubtitleAudioAligner;

const PROMINENCE_EXCLUSION_MS: f64 = 2_500.0;
const INTERVAL_MAX_LAGS: usize = 256;
const SCALE_PREFERENCE_MARGIN: f64 = 0.01;
const START_SPAN_FRAMES: usize = 3;
const LOBE_TOLERANCE: f64 = 0.02;

#[derive(Debug, Clone, PartialEq)]
pub struct Estimate {
    pub scale: f64,
    pub shift_ms: f64,
    /// Pearson correlation at the peak.
    pub peak: f64,
    /// Peak minus the best correlation more than 2.5 s away from it.
    pub prominence: f64,
    pub analysed_seconds: f64,
    pub speech_seconds: f64,
    pub cue_count: usize,
    /// True when the peak sits at the edge of the searched range.
    pub at_search_edge: bool,
    /// Peak minus the best competing alignment outside the peak's own lobe.
    pub separation: f64,
}

fn round_to_int(value: f64) -> i32 {
    (value + 0.5).floor() as i32
}

fn frame_ms_int() -> i32 {
    FRAME_DURATION_MS as i32
}

impl SubtitleAudioAligner {
    /// Common frame-rate mismatches between subtitle and video releases. 1.0 must stay first.
    pub const CANDIDATE_SCALES: [f64; 7] = [
        1.0,
        24_000.0 / 23_976.0,
        23_976.0 / 24_000.0,
        25.0 / 23.976,
        23.976 / 25.0,
        25.0 / 24.0,
        24.0 / 25.0,
    ];

    /// Silero reacts ~45 ms after speech starts and trails off after it ends, and subtitles usually
    /// lead speech slightly, so the raw correlation peak sits this much after the intended timing.
    pub const DETECTOR_BIAS_MS: f64 = 200.0;

    /// Peaks this close to either end of the searched shift range are flagged as unreliable.
    pub const EDGE_MARGIN_MS: f64 = 1_500.0;

    #[allow(clippy::too_many_arguments)]
    pub fn estimate(
        segments: &[SpeechSegment],
        track: &SubtitleSpeechTrack,
        scales: &[f64],
        min_shift_ms: f64,
        max_shift_ms: f64,
        detector_bias_ms: f64,
    ) -> Option<Estimate> {
        Self::prepare(segments, min_shift_ms, max_shift_ms, detector_bias_ms)?
            .estimate(track, scales, None, None)
    }

    pub fn estimate_probabilities(
        probabilities: &[f32],
        from_frame: i64,
        track: &SubtitleSpeechTrack,
        scales: &[f64],
        min_shift_ms: f64,
        max_shift_ms: f64,
        detector_bias_ms: f64,
    ) -> Option<Estimate> {
        let segments = [SpeechSegment {
            from_frame: from_frame.max(0) as usize,
            probabilities: probabilities.to_vec(),
        }];
        Self::estimate(
            &segments,
            track,
            scales,
            min_shift_ms,
            max_shift_ms,
            detector_bias_ms,
        )
    }

    pub fn prepare(
        segments: &[SpeechSegment],
        min_shift_ms: f64,
        max_shift_ms: f64,
        detector_bias_ms: f64,
    ) -> Option<PreparedSpeech> {
        let frame_ms = FRAME_DURATION_MS;
        let frame_ms_int = frame_ms_int();
        let min_lag = round_to_int(min_shift_ms + detector_bias_ms).div_euclid(frame_ms_int);
        let max_lag = round_to_int(max_shift_ms + detector_bias_ms).div_euclid(frame_ms_int) + 1;
        let lag_count = (max_lag - min_lag + 1).max(0) as usize;

        // One mean and norm over every known frame, as if the stretches were a single array.
        let mut count = 0usize;
        let mut sum = 0.0f64;
        for segment in segments {
            for p in &segment.probabilities {
                if !p.is_nan() {
                    count += 1;
                    sum += f64::from(*p);
                }
            }
        }
        if count < 2 {
            return None;
        }
        let mean = sum / count as f64;
        let mut energy = 0.0f64;
        let mut speech_seconds = 0.0f64;
        let mut parts: Vec<Part> = Vec::with_capacity(segments.len());
        for segment in segments {
            let n = segment.probabilities.len();
            if n == 0 {
                continue;
            }
            let g_length = n + lag_count.saturating_sub(1);
            if lag_count <= INTERVAL_MAX_LAGS {
                let mut centered = vec![0.0; n + 1];
                let mut mask = vec![0.0; n + 1];
                let mut known = 0usize;
                for i in 0..n {
                    let p = segment.probabilities[i];
                    let mut c = 0.0f64;
                    if !p.is_nan() {
                        c = f64::from(p) - mean;
                        energy += c * c;
                        speech_seconds += f64::from(p) * frame_ms / 1_000.0;
                        known += 1;
                    }
                    centered[i + 1] = centered[i] + c;
                    mask[i + 1] = mask[i] + if p.is_nan() { 0.0 } else { 1.0 };
                }
                if known == 0 {
                    continue;
                }
                parts.push(Part {
                    fft_size: None,
                    audio_re: centered,
                    audio_im: mask,
                    n,
                    from_frame: segment.from_frame,
                    g_length,
                    fully_known: known == n,
                });
                continue;
            }
            // Lags k < lagCount only read g[i + k] with i < n, so i + k < gLength: no wrap-around.
            let size = fft_size_for(g_length);
            let mut audio_re = vec![0.0; size];
            let mut audio_im = vec![0.0; size];
            let mut known = 0usize;
            for i in 0..n {
                let p = segment.probabilities[i];
                if p.is_nan() {
                    continue;
                }
                let c = f64::from(p) - mean;
                audio_re[i] = c;
                audio_im[i] = 1.0;
                energy += c * c;
                speech_seconds += f64::from(p) * frame_ms / 1_000.0;
                known += 1;
            }
            if known == 0 {
                continue;
            }
            fft_for(size).transform(&mut audio_re, &mut audio_im, false);
            parts.push(Part {
                fft_size: Some(size),
                audio_re,
                audio_im,
                n,
                from_frame: segment.from_frame,
                g_length,
                fully_known: known == n,
            });
        }
        if energy <= 1e-9 || parts.is_empty() {
            return None;
        }
        Some(PreparedSpeech {
            parts,
            count,
            norm: energy.sqrt(),
            speech_seconds,
            min_lag,
            max_lag,
            detector_bias_ms,
            state: RefCell::new(PreparedState {
                correlations: HashMap::new(),
                scratch_by_size: HashMap::new(),
                render_buffers: HashMap::new(),
                computed_pairs: 0,
            }),
        })
    }

    /// `speechStarts`: how much the probability rises across about 100 ms either side.
    pub fn speech_starts(segments: &[SpeechSegment]) -> Vec<SpeechSegment> {
        segments
            .iter()
            .filter_map(|segment| {
                let p = &segment.probabilities;
                if p.len() <= 2 * START_SPAN_FRAMES {
                    return None;
                }
                let size = p.len() - 2 * START_SPAN_FRAMES;
                let mut rises = Vec::with_capacity(size);
                for j in 0..size {
                    let i = j + START_SPAN_FRAMES;
                    let before = p[i - START_SPAN_FRAMES];
                    let after = p[i + START_SPAN_FRAMES];
                    if before.is_nan() || after.is_nan() || p[i].is_nan() {
                        rises.push(f32::NAN);
                    } else {
                        rises.push((after - before).max(0.0));
                    }
                }
                Some(SpeechSegment {
                    from_frame: segment.from_frame + START_SPAN_FRAMES,
                    probabilities: rises,
                })
            })
            .collect()
    }
}

struct Part {
    fft_size: Option<usize>,
    audio_re: Vec<f64>,
    audio_im: Vec<f64>,
    n: usize,
    from_frame: usize,
    g_length: usize,
    /// No unknown frames: mask terms are plain window sums.
    fully_known: bool,
}

struct Scratch {
    a: Vec<f64>,
    b: Vec<f64>,
    c: Vec<f64>,
    d: Vec<f64>,
    e: Vec<f64>,
    f: Vec<f64>,
}

impl Scratch {
    fn new(size: usize) -> Self {
        Self {
            a: vec![0.0; size],
            b: vec![0.0; size],
            c: vec![0.0; size],
            d: vec![0.0; size],
            e: vec![0.0; size],
            f: vec![0.0; size],
        }
    }
}

struct PreparedState {
    correlations: HashMap<(u64, u64), Vec<f64>>,
    scratch_by_size: HashMap<usize, Scratch>,
    render_buffers: HashMap<usize, Vec<Vec<f64>>>,
    computed_pairs: usize,
}

pub struct PreparedSpeech {
    parts: Vec<Part>,
    count: usize,
    norm: f64,
    speech_seconds: f64,
    min_lag: i32,
    max_lag: i32,
    detector_bias_ms: f64,
    state: RefCell<PreparedState>,
}

impl PreparedSpeech {
    /// Best mapping of `track` onto the prepared speech among `scales`, optionally clipped to a
    /// narrower shift range. Correlations and scratch/render buffers are cached per track and
    /// ratio for the lifetime of this value; not thread-safe (RefCell).
    pub fn estimate(
        &self,
        track: &SubtitleSpeechTrack,
        scales: &[f64],
        min_shift_ms: Option<f64>,
        max_shift_ms: Option<f64>,
    ) -> Option<Estimate> {
        if track.size() == 0 {
            return None;
        }
        let frame_ms = FRAME_DURATION_MS;
        let frame_ms_int = frame_ms_int();
        let range_max_lag = max_shift_ms
            .map(|value| round_to_int(value + self.detector_bias_ms).div_euclid(frame_ms_int) + 1)
            .map(|value| value.min(self.max_lag))
            .unwrap_or(self.max_lag);
        let range_min_lag = min_shift_ms
            .map(|value| round_to_int(value + self.detector_bias_ms).div_euclid(frame_ms_int))
            .map(|value| value.max(self.min_lag))
            .unwrap_or(self.min_lag);
        if range_min_lag > range_max_lag {
            return None;
        }
        let from_index = (self.max_lag - range_max_lag) as usize;
        let to_index = (self.max_lag - range_min_lag + 1) as usize;
        let ratios: Vec<f64> = scales
            .iter()
            .map(|scale| {
                SubtitleAudioAligner::CANDIDATE_SCALES
                    .iter()
                    .copied()
                    .find(|candidate| (candidate - scale).abs() < 1e-12)
                    .unwrap_or(*scale)
            })
            .collect();
        let mut missing: Vec<f64> = Vec::new();
        {
            let state = self.state.borrow();
            let mut seen: Vec<u64> = Vec::new();
            for ratio in &ratios {
                let bits = ratio.to_bits();
                if seen.contains(&bits) {
                    continue;
                }
                seen.push(bits);
                if !state.correlations.contains_key(&(track.id(), bits)) {
                    missing.push(*ratio);
                }
            }
        }
        self.compute_correlations(track, &missing);
        let state = self.state.borrow();
        let mut best: Option<Estimate> = None;
        let mut best_peak = f64::NEG_INFINITY;
        let mut unit_scale: Option<Estimate> = None;
        for scale in &ratios {
            let correlation = &state.correlations[&(track.id(), scale.to_bits())];
            let slice = &correlation[from_index..to_index];
            let Some(mut estimate) =
                correlation_peak(slice, range_max_lag, *scale, frame_ms, self.detector_bias_ms)
            else {
                continue;
            };
            let cues = self
                .parts
                .iter()
                .map(|part| {
                    track.count_cues_in(
                        part.from_frame as f64 * frame_ms,
                        (part.from_frame + part.n) as f64 * frame_ms,
                        *scale,
                        estimate.shift_ms,
                    )
                })
                .sum();
            estimate.analysed_seconds = self.count as f64 * frame_ms / 1_000.0;
            estimate.speech_seconds = self.speech_seconds;
            estimate.cue_count = cues;
            if *scale == 1.0 {
                unit_scale = Some(estimate.clone());
            }
            if estimate.peak > best_peak {
                best_peak = estimate.peak;
                best = Some(estimate);
            }
        }
        if let (Some(unit), Some(selected)) = (unit_scale, best.as_ref())
            && selected.scale != 1.0
            && unit.peak >= selected.peak - SCALE_PREFERENCE_MARGIN
            && is_near_unit(selected.scale)
        {
            return Some(unit);
        }
        best
    }

    #[cfg(test)]
    pub(crate) fn computed_correlation_pairs(&self) -> usize {
        self.state.borrow().computed_pairs
    }

    fn compute_correlations(&self, track: &SubtitleSpeechTrack, scales: &[f64]) {
        if scales.is_empty() {
            return;
        }
        let lag_count = (self.max_lag - self.min_lag + 1).max(0) as usize;
        let mut c1 = vec![vec![0.0; lag_count]; scales.len()];
        let mut cm = vec![vec![0.0; lag_count]; scales.len()];
        let mut cm2 = vec![vec![0.0; lag_count]; scales.len()];
        {
            let mut state = self.state.borrow_mut();
            let state = &mut *state;
            let correlations = &mut state.correlations;
            let scratch_by_size = &mut state.scratch_by_size;
            let render_buffers = &mut state.render_buffers;
            let computed_pairs = &mut state.computed_pairs;
            for part in &self.parts {
                let buffers = render_buffers.entry(part.g_length).or_default();
                while buffers.len() < scales.len() {
                    buffers.push(vec![0.0; part.g_length]);
                }
                for (j, scale) in scales.iter().enumerate() {
                    track.render_into(
                        &mut buffers[j],
                        part.from_frame as i64 - self.max_lag as i64,
                        *scale,
                    );
                }
                let g: Vec<&[f64]> = buffers.iter().map(|buffer| buffer.as_slice()).collect();
                let Some(size) = part.fft_size else {
                    for j in 0..scales.len() {
                        accumulate_interval_terms(part, g[j], lag_count, &mut c1[j], &mut cm[j], &mut cm2[j]);
                    }
                    continue;
                };
                if part.fully_known {
                    for first in (0..scales.len()).step_by(2) {
                        let second = (first + 1 < scales.len()).then_some(first + 1);
                        let scratch = scratch_by_size.entry(size).or_insert_with(|| Scratch::new(size));
                        accumulate_cross_terms(
                            part,
                            g[first],
                            second.map(|index| g[index]),
                            lag_count,
                            &mut c1,
                            first,
                            second,
                            scratch,
                        );
                    }
                    for j in 0..scales.len() {
                        let scratch_size = g[j].len() + 1;
                        let scratch = scratch_by_size
                            .entry(scratch_size)
                            .or_insert_with(|| Scratch::new(scratch_size));
                        accumulate_window_sums(g[j], part.n, lag_count, &mut cm[j], &mut cm2[j], scratch);
                    }
                } else {
                    for j in 0..scales.len() {
                        let scratch = scratch_by_size.entry(size).or_insert_with(|| Scratch::new(size));
                        accumulate_terms(
                            part,
                            g[j],
                            lag_count,
                            &mut c1[j],
                            &mut cm[j],
                            &mut cm2[j],
                            scratch,
                        );
                    }
                }
            }
            for (j, scale) in scales.iter().enumerate() {
                let correlation = (0..lag_count)
                    .map(|k| {
                        let variance = cm2[j][k] - cm[j][k] * cm[j][k] / self.count as f64;
                        if variance > 1e-6 * self.count as f64 && cm[j][k] > 0.5 {
                            c1[j][k] / (self.norm * variance.sqrt())
                        } else {
                            f64::NAN
                        }
                    })
                    .collect();
                correlations.insert((track.id(), scale.to_bits()), correlation);
                *computed_pairs += 1;
            }
        }
    }
}

fn is_near_unit(scale: f64) -> bool {
    (scale - 1.0).abs() < 0.002
}

/// Adds this stretch's correlation terms per lag (index k = maxLag - lag).
fn accumulate_terms(
    part: &Part,
    g: &[f64],
    lag_count: usize,
    c1: &mut [f64],
    cm: &mut [f64],
    cm2: &mut [f64],
    scratch: &mut Scratch,
) {
    let size = part.fft_size.expect("fft part");
    let fft = fft_for(size);
    let audio_re = &part.audio_re;
    let audio_im = &part.audio_im;
    let sub_re = &mut scratch.a;
    let sub_im = &mut scratch.b;
    for i in 0..g.len() {
        sub_re[i] = g[i];
        sub_im[i] = g[i] * g[i];
    }
    sub_re[g.len()..size].fill(0.0);
    sub_im[g.len()..size].fill(0.0);
    fft.transform(sub_re, sub_im, false);

    let c1cm_re = &mut scratch.c;
    let c1cm_im = &mut scratch.d;
    let cm2_re = &mut scratch.e;
    let cm2_im = &mut scratch.f;
    for k in 0..size {
        let j = if k == 0 { 0 } else { size - k };
        let a_re = audio_re[k];
        let a_im = audio_im[k];
        let a_rej = audio_re[j];
        let a_imj = -audio_im[j];
        let x_re = 0.5 * (a_re + a_rej);
        let x_im = 0.5 * (a_im + a_imj);
        let m_re = 0.5 * (a_im - a_imj);
        let m_im = -0.5 * (a_re - a_rej);
        let s_re = sub_re[k];
        let s_im = sub_im[k];
        let s_rej = sub_re[j];
        let s_imj = -sub_im[j];
        let g_re = 0.5 * (s_re + s_rej);
        let g_im = 0.5 * (s_im + s_imj);
        let g2_re = 0.5 * (s_im - s_imj);
        let g2_im = -0.5 * (s_re - s_rej);
        let p1_re = x_re * g_re + x_im * g_im;
        let p1_im = x_re * g_im - x_im * g_re;
        let p2_re = m_re * g_re + m_im * g_im;
        let p2_im = m_re * g_im - m_im * g_re;
        c1cm_re[k] = p1_re - p2_im;
        c1cm_im[k] = p1_im + p2_re;
        cm2_re[k] = m_re * g2_re + m_im * g2_im;
        cm2_im[k] = m_re * g2_im - m_im * g2_re;
    }
    fft.transform(c1cm_re, c1cm_im, true);
    fft.transform(cm2_re, cm2_im, true);
    let inv = 1.0 / size as f64;
    for k in 0..lag_count {
        c1[k] += c1cm_re[k] * inv;
        cm[k] += c1cm_im[k] * inv;
        cm2[k] += cm2_re[k] * inv;
    }
}

#[allow(clippy::too_many_arguments)]
fn accumulate_cross_terms(
    part: &Part,
    g_a: &[f64],
    g_b: Option<&[f64]>,
    lag_count: usize,
    c1: &mut [Vec<f64>],
    first: usize,
    second: Option<usize>,
    scratch: &mut Scratch,
) {
    let size = part.fft_size.expect("fft part");
    let fft = fft_for(size);
    let audio_re = &part.audio_re;
    let audio_im = &part.audio_im;
    let sub_re = &mut scratch.a;
    let sub_im = &mut scratch.b;
    sub_re[..g_a.len()].copy_from_slice(g_a);
    sub_re[g_a.len()..size].fill(0.0);
    if let Some(g_b) = g_b {
        sub_im[..g_b.len()].copy_from_slice(g_b);
        sub_im[g_b.len()..size].fill(0.0);
    } else {
        sub_im.fill(0.0);
    }
    fft.transform(sub_re, sub_im, false);
    let out_re = &mut scratch.c;
    let out_im = &mut scratch.d;
    for k in 0..size {
        let j = if k == 0 { 0 } else { size - k };
        let x_re = 0.5 * (audio_re[k] + audio_re[j]);
        let x_im = 0.5 * (audio_im[k] - audio_im[j]);
        let a_re = 0.5 * (sub_re[k] + sub_re[j]);
        let a_im = 0.5 * (sub_im[k] - sub_im[j]);
        let b_re = 0.5 * (sub_im[k] + sub_im[j]);
        let b_im = -0.5 * (sub_re[k] - sub_re[j]);
        let p_re = x_re * a_re + x_im * a_im;
        let p_im = x_re * a_im - x_im * a_re;
        let q_re = x_re * b_re + x_im * b_im;
        let q_im = x_re * b_im - x_im * b_re;
        out_re[k] = p_re - q_im;
        out_im[k] = p_im + q_re;
    }
    fft.transform(out_re, out_im, true);
    let inv = 1.0 / size as f64;
    for k in 0..lag_count {
        c1[first][k] += out_re[k] * inv;
        if let Some(second) = second {
            c1[second][k] += out_im[k] * inv;
        }
    }
}

fn accumulate_window_sums(
    g: &[f64],
    n: usize,
    lag_count: usize,
    cm: &mut [f64],
    cm2: &mut [f64],
    scratch: &mut Scratch,
) {
    let prefix = &mut scratch.a;
    let prefix_squares = &mut scratch.b;
    prefix[0] = 0.0;
    prefix_squares[0] = 0.0;
    for i in 0..g.len() {
        prefix[i + 1] = prefix[i] + g[i];
        prefix_squares[i + 1] = prefix_squares[i] + g[i] * g[i];
    }
    for k in 0..lag_count {
        cm[k] += prefix[k + n] - prefix[k];
        cm2[k] += prefix_squares[k + n] - prefix_squares[k];
    }
}

fn accumulate_interval_terms(
    part: &Part,
    g: &[f64],
    lag_count: usize,
    c1: &mut [f64],
    cm: &mut [f64],
    cm2: &mut [f64],
) {
    let centered = &part.audio_re;
    let mask = &part.audio_im;
    let n = part.n;
    let mut from = 0usize;
    while from < g.len() {
        let value = g[from];
        let mut to = from + 1;
        while to < g.len() && g[to] == value {
            to += 1;
        }
        if value != 0.0 {
            let k_start = (from as i64 - n as i64 + 1).max(0) as usize;
            let k_end = (to - 1).min(lag_count - 1);
            for k in k_start..=k_end {
                let lo = (from as i64 - k as i64).max(0) as usize;
                let hi = (to as i64 - k as i64).min(n as i64) as usize;
                if hi <= lo {
                    continue;
                }
                let known = mask[hi] - mask[lo];
                c1[k] += value * (centered[hi] - centered[lo]);
                cm[k] += value * known;
                cm2[k] += value * value * known;
            }
        }
        from = to;
    }
}

fn correlation_peak(
    correlation: &[f64],
    max_lag: i32,
    scale: f64,
    frame_ms: f64,
    detector_bias_ms: f64,
) -> Option<Estimate> {
    let lag_count = correlation.len();
    let mut peak_index: Option<usize> = None;
    for k in 0..lag_count {
        let value = correlation[k];
        if !value.is_nan() && peak_index.is_none_or(|index| value > correlation[index]) {
            peak_index = Some(k);
        }
    }
    let peak_index = peak_index?;
    let peak = correlation[peak_index];
    let exclusion = (PROMINENCE_EXCLUSION_MS / frame_ms) as i32;
    let mut runner_up = f64::NEG_INFINITY;
    for (k, &value) in correlation.iter().enumerate() {
        if !value.is_nan() && ((k as i32 - peak_index as i32).abs() > exclusion) && value > runner_up {
            runner_up = value;
        }
    }
    let mut lobe_from = peak_index as i32;
    let mut lowest = peak;
    while lobe_from > 0 {
        let value = correlation[(lobe_from - 1) as usize];
        if value.is_nan() || value > lowest + LOBE_TOLERANCE {
            break;
        }
        if value < lowest {
            lowest = value;
        }
        lobe_from -= 1;
    }
    let mut lobe_to = peak_index as i32;
    lowest = peak;
    while (lobe_to as usize) < lag_count - 1 {
        let value = correlation[(lobe_to + 1) as usize];
        if value.is_nan() || value > lowest + LOBE_TOLERANCE {
            break;
        }
        if value < lowest {
            lowest = value;
        }
        lobe_to += 1;
    }
    lobe_from = lobe_from.min(peak_index as i32 - exclusion);
    lobe_to = lobe_to.max(peak_index as i32 + exclusion);
    let mut competitor = f64::NEG_INFINITY;
    for (k, &value) in correlation.iter().enumerate() {
        if !value.is_nan() && ((k as i32) < lobe_from || (k as i32) > lobe_to) && value > competitor {
            competitor = value;
        }
    }
    let mut refined_index = peak_index as f64;
    if peak_index >= 1 && peak_index < lag_count - 1 {
        let left = correlation[peak_index - 1];
        let right = correlation[peak_index + 1];
        let curvature = left - 2.0 * peak + right;
        if !left.is_nan() && !right.is_nan() && curvature < 0.0 {
            refined_index += (0.5 * (left - right) / curvature).clamp(-0.5, 0.5);
        }
    }
    let lag_frames = max_lag as f64 - refined_index;
    let edge_frames = (SubtitleAudioAligner::EDGE_MARGIN_MS / frame_ms) as i32;
    Some(Estimate {
        scale,
        shift_ms: lag_frames * frame_ms - detector_bias_ms,
        peak,
        prominence: if runner_up.is_finite() {
            peak - runner_up
        } else {
            peak
        },
        analysed_seconds: 0.0,
        speech_seconds: 0.0,
        cue_count: 0,
        at_search_edge: (peak_index as i32) < edge_frames
            || (peak_index as i32) >= lag_count as i32 - edge_frames,
        separation: if competitor.is_finite() {
            peak - competitor
        } else {
            peak
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audiosync::test_support::{KotlinRandom, speech_for, synthetic_cues};
    use crate::audiosync::timeline::SpeechTimeline;

    fn estimate_all(timeline: &SpeechTimeline, cues: &[(i64, i64, String)]) -> Option<Estimate> {
        let (first, last) = timeline.known_range()?;
        let probabilities = timeline.snapshot(first, last + 1);
        let track = SubtitleSpeechTrack::from_cues(cues);
        SubtitleAudioAligner::estimate_probabilities(
            &probabilities,
            first as i64,
            &track,
            &SubtitleAudioAligner::CANDIDATE_SCALES,
            -60_000.0,
            60_000.0,
            SubtitleAudioAligner::DETECTOR_BIAS_MS,
        )
    }

    #[test]
    fn aligner_recovers_constant_shift() {
        let mut random = KotlinRandom::new(7);
        let cues = synthetic_cues(&mut random, 8 * 60_000);
        let timeline = speech_for(&cues, 1.0, 2_370.0, &mut KotlinRandom::new(11));
        let estimate = estimate_all(&timeline, &cues).expect("estimate");
        assert_eq!(estimate.scale, 1.0);
        assert!(
            (estimate.shift_ms - 2_370.0).abs() < 50.0,
            "shift {}",
            estimate.shift_ms
        );
    }

    #[test]
    fn narrow_search_needs_the_edge_margin_added_to_use_its_whole_range() {
        let mut random = KotlinRandom::new(7);
        let cues = synthetic_cues(&mut random, 8 * 60_000);
        let timeline = speech_for(&cues, 1.0, 10_684.0, &mut KotlinRandom::new(11));
        let (first, last) = timeline.known_range().expect("range");
        let probabilities = timeline.snapshot(first, last + 1);
        let speech = SubtitleAudioAligner::prepare(
            &[SpeechSegment {
                from_frame: first,
                probabilities,
            }],
            -60_000.0,
            60_000.0,
            SubtitleAudioAligner::DETECTOR_BIAS_MS,
        )
        .expect("prepared");
        let track = SubtitleSpeechTrack::from_cues(&cues);
        let narrow = speech
            .estimate(&track, &[1.0], Some(8_500.0), Some(11_500.0))
            .expect("narrow");
        assert!(narrow.at_search_edge);
        let reach = 1_500.0 + SubtitleAudioAligner::EDGE_MARGIN_MS;
        let widened = speech
            .estimate(&track, &[1.0], Some(10_000.0 - reach), Some(10_000.0 + reach))
            .expect("widened");
        assert!(!widened.at_search_edge);
        assert!(
            (widened.shift_ms - 10_684.0).abs() < 50.0,
            "shift {}",
            widened.shift_ms
        );
    }

    #[test]
    fn narrow_search_scores_match_the_transformed_search() {
        let mut random = KotlinRandom::new(41);
        let cues = synthetic_cues(&mut random, 10 * 60_000);
        let timeline = speech_for(&cues, 25.0 / 24.0, 3_210.0, &mut KotlinRandom::new(42));
        let (first, last) = timeline.known_range().expect("range");
        let mut probabilities = timeline.snapshot(first, last + 1);
        for value in &mut probabilities[4_000..4_300] {
            *value = f32::NAN;
        }
        let second_from = 11_000usize.min(probabilities.len());
        let segments = [
            SpeechSegment {
                from_frame: first,
                probabilities: probabilities[..9_000.min(probabilities.len())].to_vec(),
            },
            SpeechSegment {
                from_frame: first + 11_000,
                probabilities: probabilities[second_from..].to_vec(),
            },
        ];
        let track = SubtitleSpeechTrack::from_cues(&cues);
        let wide = SubtitleAudioAligner::prepare(
            &segments,
            -60_000.0,
            60_000.0,
            SubtitleAudioAligner::DETECTOR_BIAS_MS,
        )
        .expect("wide");
        for centre in [3_210.0, 2_000.0, -700.0] {
            for &scale in &SubtitleAudioAligner::CANDIDATE_SCALES {
                let narrow = SubtitleAudioAligner::prepare(
                    &segments,
                    centre - 1_500.0,
                    centre + 1_500.0,
                    SubtitleAudioAligner::DETECTOR_BIAS_MS,
                )
                .expect("narrow");
                let direct = narrow.estimate(&track, &[scale], None, None).expect("direct");
                let transformed = wide
                    .estimate(&track, &[scale], Some(centre - 1_500.0), Some(centre + 1_500.0))
                    .expect("transformed");
                assert!((transformed.shift_ms - direct.shift_ms).abs() < 1e-6);
                assert!((transformed.peak - direct.peak).abs() < 1e-9);
                assert!((transformed.prominence - direct.prominence).abs() < 1e-6);
                assert_eq!(transformed.at_search_edge, direct.at_search_edge);
            }
        }
    }

    #[test]
    fn aligner_detects_frame_rate_mismatch() {
        let mut random = KotlinRandom::new(3);
        let cues = synthetic_cues(&mut random, 12 * 60_000);
        let scale = 25.0 / 23.976;
        let timeline = speech_for(&cues, scale, -1_200.0, &mut KotlinRandom::new(5));
        let estimate = estimate_all(&timeline, &cues).expect("estimate");
        assert!((estimate.scale - scale).abs() < 1e-9);
        assert!(
            (estimate.shift_ms + 1_200.0).abs() < 80.0,
            "shift {}",
            estimate.shift_ms
        );
    }

    #[test]
    fn prepared_speech_caches_correlations_and_buffers() {
        let mut random = KotlinRandom::new(41);
        let cues = synthetic_cues(&mut random, 10 * 60_000);
        let timeline = speech_for(&cues, 25.0 / 24.0, 3_210.0, &mut KotlinRandom::new(42));
        let (first, last) = timeline.known_range().expect("range");
        let probabilities = timeline.snapshot(first, last + 1);
        let speech = SubtitleAudioAligner::prepare(
            &[SpeechSegment {
                from_frame: first,
                probabilities,
            }],
            -60_000.0,
            60_000.0,
            SubtitleAudioAligner::DETECTOR_BIAS_MS,
        )
        .expect("prepared");
        let track = SubtitleSpeechTrack::from_cues(&cues);
        let full = speech
            .estimate(&track, &SubtitleAudioAligner::CANDIDATE_SCALES, None, None)
            .expect("full");
        assert_eq!(speech.computed_correlation_pairs(), 7);
        let narrow = speech
            .estimate(&track, &[1.0, 25.0 / 24.0, 1.0], Some(2_000.0), Some(4_000.0))
            .expect("narrow");
        assert_eq!(speech.computed_correlation_pairs(), 7);
        assert_eq!(
            narrow,
            speech
                .estimate(&track, &[1.0, 25.0 / 24.0], Some(2_000.0), Some(4_000.0))
                .expect("cached")
        );
        assert!((full.scale - 25.0 / 24.0).abs() < 1e-9 || full.scale == 1.0);
        let _custom = speech
            .estimate(&track, &[1.0005], Some(0.0), Some(0.0))
            .expect("custom");
        assert_eq!(speech.computed_correlation_pairs(), 8);
    }

    #[test]
    fn speech_starts_mark_where_speech_rises() {
        let mut p: Vec<f32> = (0..40)
            .map(|i| if (10..25).contains(&i) { 0.9 } else { 0.05 })
            .collect();
        p[35] = f32::NAN;
        let rises = SubtitleAudioAligner::speech_starts(&[SpeechSegment {
            from_frame: 100,
            probabilities: p,
        }]);
        assert_eq!(rises.len(), 1);
        let rises = &rises[0];
        assert_eq!(rises.from_frame, 103);
        assert_eq!(rises.probabilities.len(), 34);
        let at = |frame: usize| rises.probabilities[frame - 3];
        assert!(at(10) > 0.8, "start {}", at(10));
        assert_eq!(at(17), 0.0);
        assert_eq!(at(25), 0.0);
        assert!(at(32).is_nan());
        assert!(at(35).is_nan());
    }

    #[test]
    fn line_starts_find_the_offset_where_dense_dialogue_overlap_is_ambiguous() {
        use crate::audiosync::test_support::KotlinRandom;
        let mut random = KotlinRandom::new(4);
        let mut t = 20_000i64;
        let mut cues = Vec::new();
        for _ in 0..120 {
            let length = 2_400 + random.next_long_bound(400);
            cues.push((t, t + length, "line".to_string()));
            t += length + 300 + random.next_long_bound(900);
        }
        let true_shift_ms = 3_200.0;
        let frames = ((t + 10_000) as f64 / FRAME_DURATION_MS) as usize;
        let mut p = vec![0.05f32; frames];
        for (a, b, _) in &cues {
            let from = ((*a as f64 + true_shift_ms + SubtitleAudioAligner::DETECTOR_BIAS_MS)
                / FRAME_DURATION_MS) as i64;
            let to = ((*b as f64 + true_shift_ms + SubtitleAudioAligner::DETECTOR_BIAS_MS)
                / FRAME_DURATION_MS) as i64;
            let from = from.clamp(0, frames as i64) as usize;
            let to = to.clamp(0, frames as i64) as usize;
            for slot in &mut p[from..to] {
                *slot = 0.9;
            }
        }
        let segments = [SpeechSegment {
            from_frame: 0,
            probabilities: p,
        }];
        let track = SubtitleSpeechTrack::from_cues(&cues);
        let starts = SubtitleAudioAligner::estimate(
            &SubtitleAudioAligner::speech_starts(&segments),
            track.starts(),
            &[1.0],
            -60_000.0,
            60_000.0,
            SubtitleAudioAligner::DETECTOR_BIAS_MS,
        )
        .expect("starts");
        assert!(
            (starts.shift_ms - true_shift_ms).abs() < 150.0,
            "starts {starts:?}"
        );
        assert!(starts.separation > 0.2, "starts stand out: {starts:?}");
    }
}
