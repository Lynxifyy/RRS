//! Audio: formats, resampling, mixing, meters and audio filters.
//!
//! The core never opens an audio device. The platform layer (cpal on the
//! desktop, `AudioRecord`/`AudioPlaybackCapture` on Android) hands in PCM
//! buffers; the mixer produces one interleaved stereo buffer per video frame.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioFormat {
    pub sample_rate: u32,
    pub channels: u16,
}

impl Default for AudioFormat {
    fn default() -> Self {
        AudioFormat {
            sample_rate: 48_000,
            channels: 2,
        }
    }
}

impl AudioFormat {
    pub fn new(sample_rate: u32, channels: u16) -> Self {
        AudioFormat {
            sample_rate,
            channels: channels.max(1),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct AudioBuffer {
    pub format: AudioFormat,
    pub samples: Vec<f32>,
}

impl AudioBuffer {
    pub fn silence(format: AudioFormat, frames: usize) -> Self {
        AudioBuffer {
            format,
            samples: vec![0.0; frames * format.channels as usize],
        }
    }

    pub fn frames(&self) -> usize {
        self.samples.len() / self.format.channels.max(1) as usize
    }

    pub fn duration_secs(&self) -> f64 {
        self.frames() as f64 / self.format.sample_rate as f64
    }

    pub fn peak(&self) -> f32 {
        self.samples.iter().fold(0.0f32, |a, s| a.max(s.abs()))
    }

    pub fn rms(&self) -> f32 {
        if self.samples.is_empty() {
            return 0.0;
        }
        let sum: f32 = self.samples.iter().map(|s| s * s).sum();
        (sum / self.samples.len() as f32).sqrt()
    }

    /// Append `other`, converting the format when needed.
    pub fn append(&mut self, other: &AudioBuffer) {
        if self.format == other.format {
            self.samples.extend_from_slice(&other.samples);
        } else {
            let mut r = Resampler::new(other.format, self.format);
            let converted = r.process(other);
            self.samples.extend_from_slice(&converted.samples);
        }
    }
}

pub fn db_to_gain(db: f32) -> f32 {
    if db <= -60.0 {
        0.0
    } else {
        10f32.powf(db / 20.0)
    }
}

pub fn gain_to_db(gain: f32) -> f32 {
    if gain <= 0.000_001 {
        -60.0
    } else {
        20.0 * gain.log10()
    }
}

/// Linear-interpolating channel-layout-aware resampler with state, so buffers
/// can be fed in arbitrary chunks.
pub struct Resampler {
    from: AudioFormat,
    to: AudioFormat,
    pos: f64,
    prev: Vec<f32>,
}

impl Resampler {
    pub fn new(from: AudioFormat, to: AudioFormat) -> Self {
        Resampler {
            from,
            to,
            pos: 0.0,
            prev: vec![0.0; from.channels as usize],
        }
    }

    pub fn process(&mut self, input: &AudioBuffer) -> AudioBuffer {
        if self.from == self.to {
            return input.clone();
        }
        let ratio = self.to.sample_rate as f64 / self.from.sample_rate as f64;
        let frames_in = input.frames();
        let frames_out = ((frames_in as f64) * ratio).ceil() as usize + 1;
        let mut out = AudioBuffer::silence(self.to, frames_out);
        let ch_in = self.from.channels as usize;
        let ch_out = self.to.channels as usize;

        for i in 0..frames_out {
            let src = self.pos + i as f64 / ratio;
            let idx = src.floor() as isize;
            let frac = src - idx as f64;
            for c in 0..ch_out {
                let c_in = if ch_in == 1 { 0 } else { c.min(ch_in - 1) };
                let a = if idx < 0 {
                    self.prev[c_in]
                } else if (idx as usize) < frames_in {
                    input.samples[idx as usize * ch_in + c_in]
                } else {
                    input.samples[(frames_in.saturating_sub(1)) * ch_in + c_in]
                };
                let b_idx = (idx + 1).max(0) as usize;
                let b = if b_idx < frames_in {
                    input.samples[b_idx * ch_in + c_in]
                } else {
                    a
                };
                let v = a + (b - a) * frac as f32;
                out.samples[i * ch_out + c] = v;
            }
        }

        self.pos += frames_out as f64 / ratio;
        if frames_in > 0 {
            let last = (frames_in - 1) * ch_in;
            for c in 0..ch_in {
                self.prev[c] = input.samples[last + c];
            }
        }
        self.pos -= frames_in as f64;
        out
    }
}

/// Peak / RMS meter with a decaying hold, one pair per channel.
#[derive(Clone, Debug, Default)]
pub struct Meter {
    pub peak: [f32; 2],
    pub rms: [f32; 2],
    pub hold: [f32; 2],
    pub clipped: bool,
}

impl Meter {
    pub fn update(&mut self, buffer: &AudioBuffer) {
        let ch = buffer.format.channels.max(1) as usize;
        let frames = buffer.frames();
        if frames == 0 {
            return;
        }
        let mut peaks = [0.0f32; 2];
        let mut sums = [0.0f32; 2];
        for f in 0..frames {
            for c in 0..ch.min(2) {
                let v = buffer.samples[f * ch + c];
                peaks[c] = peaks[c].max(v.abs());
                sums[c] += v * v;
            }
        }
        for c in 0..2 {
            let rms = (sums[c] / frames as f32).sqrt();
            self.peak[c] = peaks[c];
            self.rms[c] = rms;
            self.hold[c] = (self.hold[c] * 0.92).max(peaks[c]);
            if peaks[c] >= 0.999 {
                self.clipped = true;
            }
        }
    }

    pub fn peak_db(&self) -> f32 {
        gain_to_db(self.peak[0].max(self.peak[1]))
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct AudioSourceState {
    #[serde(default)]
    pub volume_db: f32,
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub pan: f32,
    #[serde(default)]
    pub sync_offset_ms: i32,
}

impl Default for AudioSourceState {
    fn default() -> Self {
        AudioSourceState {
            volume_db: 0.0,
            muted: false,
            pan: 0.0,
            sync_offset_ms: 0,
        }
    }
}

pub struct AudioInput<'a> {
    pub id: &'a str,
    pub buffer: &'a AudioBuffer,
    pub state: AudioSourceState,
    pub filters: &'a [AudioFilter],
}

struct Channel {
    resampler: Resampler,
    delay: VecDeque<f32>,
    meter: Meter,
    filter_states: Vec<AudioFilterState>,
}

/// Sums every audio source into one stereo buffer.
pub struct Mixer {
    pub format: AudioFormat,
    channels: HashMap<String, Channel>,
    pub master: Meter,
    pub master_db: f32,
    pub limiter: bool,
}

impl Mixer {
    pub fn new(format: AudioFormat) -> Self {
        Mixer {
            format,
            channels: HashMap::new(),
            master: Meter::default(),
            master_db: 0.0,
            limiter: true,
        }
    }

    pub fn meter(&self, id: &str) -> Option<&Meter> {
        self.channels.get(id).map(|c| &c.meter)
    }

    pub fn mix(&mut self, inputs: &[AudioInput<'_>]) -> AudioBuffer {
        let frames = inputs
            .iter()
            .map(|i| (i.buffer.duration_secs() * self.format.sample_rate as f64).ceil() as usize)
            .max()
            .unwrap_or(0);
        let mut out = AudioBuffer::silence(self.format, frames);
        let ch = self.format.channels as usize;

        for input in inputs {
            let entry = self
                .channels
                .entry(input.id.to_string())
                .or_insert_with(|| Channel {
                    resampler: Resampler::new(input.buffer.format, self.format),
                    delay: VecDeque::new(),
                    meter: Meter::default(),
                    filter_states: vec![AudioFilterState::default(); input.filters.len()],
                });

            if entry.filter_states.len() != input.filters.len() {
                entry.filter_states = vec![AudioFilterState::default(); input.filters.len()];
            }

            let mut converted = entry.resampler.process(input.buffer);
            for (f, state) in input.filters.iter().zip(entry.filter_states.iter_mut()) {
                f.process(&mut converted, state);
            }

            // Sync offset: positive delays the source.
            let offset = (input.state.sync_offset_ms.max(0) as f64 * self.format.sample_rate as f64
                / 1000.0) as usize;
            if offset > 0 {
                for _ in 0..(offset * ch) {
                    entry.delay.push_back(0.0);
                }
            }
            let converted_ch = converted.format.channels as usize;
            for f in 0..converted.frames() {
                for c in 0..ch {
                    let src_c = if converted_ch == 1 {
                        0
                    } else {
                        c.min(converted_ch - 1)
                    };
                    entry
                        .delay
                        .push_back(converted.samples[f * converted_ch + src_c]);
                }
            }

            let gain = if input.state.muted {
                0.0
            } else {
                db_to_gain(input.state.volume_db)
            };
            let pan = input.state.pan.clamp(-1.0, 1.0);
            let (lg, rg) = if ch >= 2 {
                let l = if pan > 0.0 { 1.0 - pan } else { 1.0 };
                let r = if pan < 0.0 { 1.0 + pan } else { 1.0 };
                (l * gain, r * gain)
            } else {
                (gain, gain)
            };

            let mut taken = 0;
            while taken < frames * ch && !entry.delay.is_empty() {
                let v = entry.delay.pop_front().unwrap_or(0.0);
                let frame = taken / ch;
                let c = taken % ch;
                let g = if c == 0 { lg } else { rg };
                out.samples[frame * ch + c] += v * g;
                taken += 1;
            }
            entry.meter.update(&converted);
        }

        let master_gain = db_to_gain(self.master_db);
        if self.limiter {
            for s in out.samples.iter_mut() {
                let v = *s * master_gain;
                *s = soft_clip(v);
            }
        } else {
            for s in out.samples.iter_mut() {
                *s *= master_gain;
            }
        }
        self.master.update(&out);
        out
    }
}

fn soft_clip(v: f32) -> f32 {
    const CEILING: f32 = 0.98;
    if v.abs() <= CEILING {
        v
    } else {
        let sign = v.signum();
        let over = v.abs() - CEILING;
        sign * (CEILING + (1.0 - CEILING) * (over / (1.0 + over)))
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AudioFilter {
    Gain {
        #[serde(default)]
        db: f32,
    },
    Invert,
    Limiter {
        #[serde(default = "default_ceiling")]
        ceiling_db: f32,
        #[serde(default = "default_release")]
        release_ms: f32,
    },
    Compressor {
        #[serde(default = "default_threshold")]
        threshold_db: f32,
        #[serde(default = "default_ratio")]
        ratio: f32,
        #[serde(default = "default_attack")]
        attack_ms: f32,
        #[serde(default = "default_release")]
        release_ms: f32,
        #[serde(default)]
        makeup_db: f32,
    },
    NoiseGate {
        #[serde(default = "default_gate_threshold")]
        threshold_db: f32,
        #[serde(default = "default_attack")]
        attack_ms: f32,
        #[serde(default = "default_release")]
        release_ms: f32,
    },
}

fn default_ceiling() -> f32 {
    -0.3
}
fn default_release() -> f32 {
    60.0
}
fn default_threshold() -> f32 {
    -18.0
}
fn default_ratio() -> f32 {
    4.0
}
fn default_attack() -> f32 {
    6.0
}
fn default_gate_threshold() -> f32 {
    -45.0
}

#[derive(Clone, Debug, Default)]
pub struct AudioFilterState {
    envelope: f32,
    reduction: f32,
}

impl AudioFilter {
    pub fn name(&self) -> &'static str {
        match self {
            AudioFilter::Gain { .. } => "Gain",
            AudioFilter::Invert => "Invert Polarity",
            AudioFilter::Limiter { .. } => "Limiter",
            AudioFilter::Compressor { .. } => "Compressor",
            AudioFilter::NoiseGate { .. } => "Noise Gate",
        }
    }

    pub fn process(&self, buffer: &mut AudioBuffer, state: &mut AudioFilterState) {
        let sr = buffer.format.sample_rate as f32;
        match self {
            AudioFilter::Gain { db } => {
                let g = db_to_gain(*db);
                for s in buffer.samples.iter_mut() {
                    *s *= g;
                }
            }
            AudioFilter::Invert => {
                for s in buffer.samples.iter_mut() {
                    *s = -*s;
                }
            }
            AudioFilter::Limiter {
                ceiling_db,
                release_ms,
            } => {
                let ceiling = db_to_gain(*ceiling_db);
                let release = (-1.0 / (release_ms / 1000.0 * sr)).exp();
                for s in buffer.samples.iter_mut() {
                    let want = if s.abs() > ceiling {
                        ceiling / s.abs()
                    } else {
                        1.0
                    };
                    state.reduction = want
                        .min(1.0)
                        .min(state.reduction * release + want * (1.0 - release));
                    *s *= state.reduction;
                }
            }
            AudioFilter::Compressor {
                threshold_db,
                ratio,
                attack_ms,
                release_ms,
                makeup_db,
            } => {
                let threshold = db_to_gain(*threshold_db);
                let attack = (-1.0 / (attack_ms / 1000.0 * sr)).exp();
                let release = (-1.0 / (release_ms / 1000.0 * sr)).exp();
                let makeup = db_to_gain(*makeup_db);
                for s in buffer.samples.iter_mut() {
                    let level = s.abs();
                    state.envelope = if level > state.envelope {
                        attack * state.envelope + (1.0 - attack) * level
                    } else {
                        release * state.envelope + (1.0 - release) * level
                    };
                    let env = state.envelope.max(1e-6);
                    let gain = if env > threshold {
                        (threshold / env).powf(1.0 - 1.0 / ratio.max(1.0))
                    } else {
                        1.0
                    };
                    *s *= gain * makeup;
                }
            }
            AudioFilter::NoiseGate {
                threshold_db,
                attack_ms,
                release_ms,
            } => {
                let threshold = db_to_gain(*threshold_db);
                let attack = (-1.0 / (attack_ms / 1000.0 * sr)).exp();
                let release = (-1.0 / (release_ms / 1000.0 * sr)).exp();
                for s in buffer.samples.iter_mut() {
                    let level = s.abs();
                    let target = if level >= threshold { 1.0 } else { 0.0 };
                    let coef = if target > state.envelope {
                        attack
                    } else {
                        release
                    };
                    state.envelope = coef * state.envelope + (1.0 - coef) * target;
                    *s *= state.envelope;
                }
            }
        }
    }
}

/// Render an interleaved PCM buffer as a 16-bit WAV file.
pub fn write_wav(path: &std::path::Path, buffer: &AudioBuffer) -> std::io::Result<()> {
    use std::io::Write;
    let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
    let bits = 16u16;
    let channels = buffer.format.channels;
    let rate = buffer.format.sample_rate;
    let data_len = (buffer.samples.len() * 2) as u32;
    out.write_all(b"RIFF")?;
    out.write_all(&(36 + data_len).to_le_bytes())?;
    out.write_all(b"WAVEfmt ")?;
    out.write_all(&16u32.to_le_bytes())?;
    out.write_all(&1u16.to_le_bytes())?;
    out.write_all(&channels.to_le_bytes())?;
    out.write_all(&rate.to_le_bytes())?;
    out.write_all(&(rate * channels as u32 * bits as u32 / 8).to_le_bytes())?;
    out.write_all(&(channels * bits / 8).to_le_bytes())?;
    out.write_all(&bits.to_le_bytes())?;
    out.write_all(b"data")?;
    out.write_all(&data_len.to_le_bytes())?;
    for s in &buffer.samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0) as i16;
        out.write_all(&v.to_le_bytes())?;
    }
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(format: AudioFormat, freq: f32, secs: f32) -> AudioBuffer {
        let frames = (format.sample_rate as f32 * secs) as usize;
        let mut b = AudioBuffer::silence(format, frames);
        for f in 0..frames {
            let v =
                (f as f32 / format.sample_rate as f32 * freq * std::f32::consts::TAU).sin() * 0.5;
            for c in 0..format.channels as usize {
                b.samples[f * format.channels as usize + c] = v;
            }
        }
        b
    }

    #[test]
    fn db_gain_roundtrip() {
        assert!((db_to_gain(0.0) - 1.0).abs() < 1e-6);
        assert!((db_to_gain(-6.0) - 0.501).abs() < 0.01);
        assert!((gain_to_db(db_to_gain(-12.0)) + 12.0).abs() < 1e-3);
        assert_eq!(db_to_gain(-80.0), 0.0);
    }

    #[test]
    fn resampler_preserves_duration() {
        let from = AudioFormat::new(44_100, 2);
        let to = AudioFormat::new(48_000, 2);
        let input = tone(from, 440.0, 0.5);
        let mut r = Resampler::new(from, to);
        let out = r.process(&input);
        let expected = 0.5;
        assert!(
            (out.duration_secs() - expected).abs() < 0.01,
            "{}",
            out.duration_secs()
        );
    }

    #[test]
    fn mixer_sums_and_applies_gain() {
        let format = AudioFormat::default();
        let mut mixer = Mixer::new(format);
        let a = tone(format, 220.0, 0.1);
        let b = tone(format, 220.0, 0.1);
        let out = mixer.mix(&[
            AudioInput {
                id: "a",
                buffer: &a,
                state: AudioSourceState::default(),
                filters: &[],
            },
            AudioInput {
                id: "b",
                buffer: &b,
                state: AudioSourceState {
                    volume_db: -6.0,
                    ..Default::default()
                },
                filters: &[],
            },
        ]);
        assert!(out.peak() > 0.5);
        assert!(out.peak() <= 0.98);
    }

    #[test]
    fn muted_source_is_silent() {
        let format = AudioFormat::default();
        let mut mixer = Mixer::new(format);
        let a = tone(format, 440.0, 0.05);
        let out = mixer.mix(&[AudioInput {
            id: "a",
            buffer: &a,
            state: AudioSourceState {
                muted: true,
                ..Default::default()
            },
            filters: &[],
        }]);
        assert_eq!(out.peak(), 0.0);
    }

    #[test]
    fn limiter_keeps_peak_below_ceiling() {
        let format = AudioFormat::default();
        let mut b = tone(format, 100.0, 0.05);
        for s in b.samples.iter_mut() {
            *s *= 4.0;
        }
        let mut state = AudioFilterState::default();
        AudioFilter::Limiter {
            ceiling_db: -0.3,
            release_ms: 10.0,
        }
        .process(&mut b, &mut state);
        assert!(b.peak() <= 0.98, "peak {}", b.peak());
    }

    #[test]
    fn gate_silences_quiet_input() {
        let format = AudioFormat::default();
        let mut b = tone(format, 100.0, 0.2);
        for s in b.samples.iter_mut() {
            *s *= 0.001;
        }
        let mut state = AudioFilterState::default();
        AudioFilter::NoiseGate {
            threshold_db: -30.0,
            attack_ms: 1.0,
            release_ms: 5.0,
        }
        .process(&mut b, &mut state);
        assert!(b.peak() < 0.0005);
    }

    #[test]
    fn wav_header_is_written() {
        let dir = std::env::temp_dir().join("rrs-wav");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.wav");
        let b = tone(AudioFormat::default(), 440.0, 0.01);
        write_wav(&path, &b).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[0..4], b"RIFF");
        assert_eq!(&bytes[8..12], b"WAVE");
        let _ = std::fs::remove_file(path);
    }
}
