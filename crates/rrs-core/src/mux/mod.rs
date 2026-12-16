//! An MP4 writer written from scratch.
//!
//! RRS encodes H.264 through a platform codec but owns the container: samples
//! are collected as AVCC, the sample tables are built here, and `moov` is
//! written after `mdat` with absolute chunk offsets. `rrs probe` reads the
//! result back with [`inspect`], and CI checks it with `ffprobe`.
//!
//! Supported: one `avc1` video track, one optional `mp4a` (AAC-LC) audio track,
//! non-fragmented layout, 32-bit chunk offsets.

use crate::{Error, Result};

const MOVIE_TIMESCALE: u32 = 1000;

#[derive(Debug, Clone)]
struct Sample {
    data: Vec<u8>,
    duration: u32,
    keyframe: bool,
}

#[derive(Debug, Clone)]
struct Track {
    timescale: u32,
    samples: Vec<Sample>,
    handler: [u8; 4],
    width: u16,
    height: u16,
    channels: u16,
    sample_rate: u32,
    config: Vec<u8>,
    language: u16,
}

impl Track {
    fn duration_ticks(&self) -> u64 {
        self.samples.iter().map(|s| s.duration as u64).sum()
    }

    fn duration_ms(&self) -> u64 {
        if self.timescale == 0 {
            return 0;
        }
        self.duration_ticks() * 1000 / self.timescale as u64
    }
}

pub struct Mp4Writer {
    video: Track,
    audio: Option<Track>,
    sps: Vec<u8>,
    pps: Vec<u8>,
    profile: u8,
    level: u8,
}

impl Mp4Writer {
    pub fn new(width: u32, height: u32, fps: u32) -> Mp4Writer {
        Mp4Writer {
            video: Track {
                timescale: fps.max(1),
                samples: Vec::new(),
                handler: *b"vide",
                width: width.min(u16::MAX as u32) as u16,
                height: height.min(u16::MAX as u32) as u16,
                channels: 0,
                sample_rate: 0,
                config: Vec::new(),
                language: 0x55c4,
            },
            audio: None,
            sps: Vec::new(),
            pps: Vec::new(),
            profile: 0x64,
            level: 0x1f,
        }
    }

    pub fn add_audio_track(&mut self, sample_rate: u32, channels: u16) {
        let asc = audio_specific_config(sample_rate, channels);
        self.audio = Some(Track {
            timescale: sample_rate,
            samples: Vec::new(),
            handler: *b"soun",
            width: 0,
            height: 0,
            channels,
            sample_rate,
            config: asc,
            language: 0x55c4,
        });
    }

    /// Push one access unit of an Annex-B H.264 stream.
    pub fn add_h264(&mut self, annexb: &[u8]) -> Result<()> {
        let nals = split_annexb(annexb);
        if nals.is_empty() {
            return Ok(());
        }
        let mut keyframe = false;
        let mut sample = Vec::new();
        for nal in &nals {
            if nal.is_empty() {
                continue;
            }
            match nal[0] & 0x1f {
                7 => {
                    if self.sps.is_empty() {
                        self.profile = nal.get(1).copied().unwrap_or(0x64);
                        self.level = nal.get(3).copied().unwrap_or(0x1f);
                        self.sps = nal.clone();
                    }
                    continue;
                }
                8 => {
                    if self.pps.is_empty() {
                        self.pps = nal.clone();
                    }
                    continue;
                }
                9 => continue,
                5 => keyframe = true,
                _ => {}
            }
            sample.extend_from_slice(&(nal.len() as u32).to_be_bytes());
            sample.extend_from_slice(nal);
        }
        if sample.is_empty() {
            return Ok(());
        }
        if self.sps.is_empty() || self.pps.is_empty() {
            return Err(Error::Mux("H.264 stream has no SPS/PPS yet".into()));
        }
        // The video timescale is the frame rate, so one frame is one tick.
        self.video.samples.push(Sample {
            data: sample,
            duration: 1,
            keyframe,
        });
        Ok(())
    }

    /// Push one raw AAC frame (no ADTS header).
    pub fn add_aac(&mut self, frame: &[u8], sample_rate: u32) -> Result<()> {
        let track = self
            .audio
            .as_mut()
            .ok_or_else(|| Error::Mux("audio track not configured".into()))?;
        if sample_rate != track.timescale {
            return Err(Error::Mux(format!(
                "AAC sample rate {sample_rate} does not match track {}",
                track.timescale
            )));
        }
        track.samples.push(Sample {
            data: frame.to_vec(),
            duration: 1024,
            keyframe: true,
        });
        Ok(())
    }

    pub fn video_frames(&self) -> usize {
        self.video.samples.len()
    }

    pub fn audio_frames(&self) -> usize {
        self.audio.as_ref().map(|a| a.samples.len()).unwrap_or(0)
    }

    /// Serialise the whole file.
    pub fn finish(self) -> Result<Vec<u8>> {
        if self.video.samples.is_empty() {
            return Err(Error::Mux("no video samples were written".into()));
        }
        let ftyp = build_ftyp();
        let mdat_payload: usize = self
            .video
            .samples
            .iter()
            .map(|s| s.data.len())
            .sum::<usize>()
            + self
                .audio
                .as_ref()
                .map(|a| a.samples.iter().map(|s| s.data.len()).sum::<usize>())
                .unwrap_or(0);
        let base = ftyp.len() + 8;

        let mut video_offsets = Vec::with_capacity(self.video.samples.len());
        let mut cursor = base;
        for s in &self.video.samples {
            video_offsets.push(cursor as u32);
            cursor += s.data.len();
        }
        let mut audio_offsets = Vec::new();
        if let Some(a) = &self.audio {
            for s in &a.samples {
                audio_offsets.push(cursor as u32);
                cursor += s.data.len();
            }
        }

        let mut out = Vec::with_capacity(base + mdat_payload + 8192);
        out.extend_from_slice(&ftyp);
        out.extend_from_slice(&((mdat_payload + 8) as u32).to_be_bytes());
        out.extend_from_slice(b"mdat");
        for s in &self.video.samples {
            out.extend_from_slice(&s.data);
        }
        if let Some(a) = &self.audio {
            for s in &a.samples {
                out.extend_from_slice(&s.data);
            }
        }

        let avcc = build_avcc(&self.sps, &self.pps, self.profile, self.level);
        let video_trak = build_trak(&self.video, 1, &avcc, &video_offsets, true);
        let audio_trak = self
            .audio
            .as_ref()
            .map(|a| build_trak(a, 2, &a.config, &audio_offsets, false));
        let duration_ms = self
            .video
            .duration_ms()
            .max(self.audio.as_ref().map(|a| a.duration_ms()).unwrap_or(0));
        let moov = build_moov(duration_ms, &video_trak, audio_trak.as_deref(), 3);
        out.extend_from_slice(&moov);
        Ok(out)
    }
}

// ---------------------------------------------------------------- box helpers

fn bx(tag: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(payload.len() + 8);
    v.extend_from_slice(&((payload.len() + 8) as u32).to_be_bytes());
    v.extend_from_slice(tag);
    v.extend_from_slice(payload);
    v
}

fn fb(tag: &[u8; 4], version: u8, flags: u32, payload: &[u8]) -> Vec<u8> {
    let mut p = Vec::with_capacity(payload.len() + 4);
    p.push(version);
    p.extend_from_slice(&flags.to_be_bytes()[1..]);
    p.extend_from_slice(payload);
    bx(tag, &p)
}

fn build_ftyp() -> Vec<u8> {
    let mut p = Vec::new();
    p.extend_from_slice(b"isom");
    p.extend_from_slice(&512u32.to_be_bytes());
    for brand in [b"isom", b"iso2", b"avc1", b"mp41"] {
        p.extend_from_slice(brand);
    }
    bx(b"ftyp", &p)
}

fn matrix_unity() -> Vec<u8> {
    let mut m = Vec::with_capacity(36);
    for v in [0x0001_0000u32, 0, 0, 0, 0x0001_0000, 0, 0, 0, 0x4000_0000] {
        m.extend_from_slice(&v.to_be_bytes());
    }
    m
}

fn build_mvhd(duration_ms: u64, next_track_id: u32) -> Vec<u8> {
    let mut p = Vec::new();
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&MOVIE_TIMESCALE.to_be_bytes());
    p.extend_from_slice(&(duration_ms.min(u32::MAX as u64) as u32).to_be_bytes());
    p.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    p.extend_from_slice(&0x0100u16.to_be_bytes());
    p.extend_from_slice(&0u16.to_be_bytes());
    p.extend_from_slice(&[0u8; 8]);
    p.extend_from_slice(&matrix_unity());
    p.extend_from_slice(&[0u8; 24]);
    p.extend_from_slice(&next_track_id.to_be_bytes());
    fb(b"mvhd", 0, 0, &p)
}

fn build_tkhd(track: &Track, track_id: u32, duration_ms: u64) -> Vec<u8> {
    let mut p = Vec::new();
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&track_id.to_be_bytes());
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&(duration_ms.min(u32::MAX as u64) as u32).to_be_bytes());
    p.extend_from_slice(&[0u8; 8]);
    p.extend_from_slice(&0u16.to_be_bytes());
    p.extend_from_slice(&0u16.to_be_bytes());
    let volume: u16 = if &track.handler == b"soun" { 0x0100 } else { 0 };
    p.extend_from_slice(&volume.to_be_bytes());
    p.extend_from_slice(&0u16.to_be_bytes());
    p.extend_from_slice(&matrix_unity());
    p.extend_from_slice(&((track.width as u32) << 16).to_be_bytes());
    p.extend_from_slice(&((track.height as u32) << 16).to_be_bytes());
    fb(b"tkhd", 0, 0x000003, &p)
}

fn build_mdhd(track: &Track) -> Vec<u8> {
    let mut p = Vec::new();
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&track.timescale.to_be_bytes());
    p.extend_from_slice(&(track.duration_ticks().min(u32::MAX as u64) as u32).to_be_bytes());
    p.extend_from_slice(&track.language.to_be_bytes());
    p.extend_from_slice(&0u16.to_be_bytes());
    fb(b"mdhd", 0, 0, &p)
}

fn build_hdlr(track: &Track) -> Vec<u8> {
    let mut p = Vec::new();
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&track.handler);
    p.extend_from_slice(&[0u8; 12]);
    let name = if &track.handler == b"vide" {
        "RRS Video Handler"
    } else {
        "RRS Audio Handler"
    };
    p.extend_from_slice(name.as_bytes());
    p.push(0);
    fb(b"hdlr", 0, 0, &p)
}

fn build_dinf() -> Vec<u8> {
    let mut dref = Vec::new();
    dref.extend_from_slice(&1u32.to_be_bytes());
    dref.extend_from_slice(&fb(b"url ", 0, 1, &[]));
    bx(b"dinf", &fb(b"dref", 0, 0, &dref))
}

fn build_avcc(sps: &[u8], pps: &[u8], profile: u8, level: u8) -> Vec<u8> {
    let mut p = vec![1, profile, 0, level, 0xff, 0xe1];
    p.extend_from_slice(&(sps.len() as u16).to_be_bytes());
    p.extend_from_slice(sps);
    p.push(1);
    p.extend_from_slice(&(pps.len() as u16).to_be_bytes());
    p.extend_from_slice(pps);
    bx(b"avcC", &p)
}

fn build_stsd_video(width: u16, height: u16, avcc: &[u8]) -> Vec<u8> {
    let mut avc1 = Vec::new();
    avc1.extend_from_slice(&[0u8; 6]);
    avc1.extend_from_slice(&1u16.to_be_bytes());
    avc1.extend_from_slice(&[0u8; 16]);
    avc1.extend_from_slice(&width.to_be_bytes());
    avc1.extend_from_slice(&height.to_be_bytes());
    avc1.extend_from_slice(&0x0048_0000u32.to_be_bytes());
    avc1.extend_from_slice(&0x0048_0000u32.to_be_bytes());
    avc1.extend_from_slice(&0u32.to_be_bytes());
    avc1.extend_from_slice(&1u16.to_be_bytes());
    let mut compressor = [0u8; 32];
    compressor[0] = 4;
    compressor[1..4].copy_from_slice(b"RRS");
    avc1.extend_from_slice(&compressor);
    avc1.extend_from_slice(&0x0018u16.to_be_bytes());
    avc1.extend_from_slice(&0xffffu16.to_be_bytes());
    avc1.extend_from_slice(avcc);
    let mut p = Vec::new();
    p.extend_from_slice(&1u32.to_be_bytes());
    p.extend_from_slice(&bx(b"avc1", &avc1));
    fb(b"stsd", 0, 0, &p)
}

fn audio_specific_config(sample_rate: u32, channels: u16) -> Vec<u8> {
    const RATES: [u32; 13] = [
        96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350,
    ];
    let idx = RATES.iter().position(|r| *r == sample_rate).unwrap_or(3) as u8;
    let object_type: u8 = 2;
    let chan = channels.min(7) as u8;
    let mut bits: u16 = 0;
    bits |= (object_type as u16) << 11;
    bits |= (idx as u16) << 7;
    bits |= (chan as u16) << 3;
    vec![(bits >> 8) as u8, (bits & 0xff) as u8]
}

fn descriptor(tag: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    let len = payload.len();
    if len < 0x80 {
        out.push(len as u8);
    } else {
        out.push(((len >> 7) as u8) | 0x80);
        out.push((len & 0x7f) as u8);
    }
    out.extend_from_slice(payload);
    out
}

fn build_esds(track: &Track) -> Vec<u8> {
    let dsi = descriptor(0x05, &track.config);
    let mut dcd = Vec::new();
    dcd.push(0x40);
    dcd.push(0x15);
    dcd.extend_from_slice(&[0, 0, 0]);
    dcd.extend_from_slice(&128_000u32.to_be_bytes());
    dcd.extend_from_slice(&128_000u32.to_be_bytes());
    dcd.extend_from_slice(&dsi);

    let mut es = Vec::new();
    es.extend_from_slice(&1u16.to_be_bytes());
    es.push(0);
    es.extend_from_slice(&descriptor(0x04, &dcd));
    es.extend_from_slice(&descriptor(0x06, &[0x02]));
    fb(b"esds", 0, 0, &descriptor(0x03, &es))
}

fn build_stsd_audio(track: &Track) -> Vec<u8> {
    let mut mp4a = Vec::new();
    mp4a.extend_from_slice(&[0u8; 6]);
    mp4a.extend_from_slice(&1u16.to_be_bytes());
    mp4a.extend_from_slice(&[0u8; 8]);
    mp4a.extend_from_slice(&track.channels.to_be_bytes());
    mp4a.extend_from_slice(&16u16.to_be_bytes());
    mp4a.extend_from_slice(&0u16.to_be_bytes());
    mp4a.extend_from_slice(&0u16.to_be_bytes());
    mp4a.extend_from_slice(&(track.sample_rate << 16).to_be_bytes());
    mp4a.extend_from_slice(&build_esds(track));
    let mut p = Vec::new();
    p.extend_from_slice(&1u32.to_be_bytes());
    p.extend_from_slice(&bx(b"mp4a", &mp4a));
    fb(b"stsd", 0, 0, &p)
}

fn build_stts(track: &Track) -> Vec<u8> {
    let mut entries: Vec<(u32, u32)> = Vec::new();
    for s in &track.samples {
        match entries.last_mut() {
            Some((count, delta)) if *delta == s.duration => *count += 1,
            _ => entries.push((1, s.duration)),
        }
    }
    let mut p = Vec::new();
    p.extend_from_slice(&(entries.len() as u32).to_be_bytes());
    for (count, delta) in entries {
        p.extend_from_slice(&count.to_be_bytes());
        p.extend_from_slice(&delta.to_be_bytes());
    }
    fb(b"stts", 0, 0, &p)
}

fn build_stss(track: &Track) -> Option<Vec<u8>> {
    let keys: Vec<u32> = track
        .samples
        .iter()
        .enumerate()
        .filter(|(_, s)| s.keyframe)
        .map(|(i, _)| i as u32 + 1)
        .collect();
    if keys.is_empty() || keys.len() == track.samples.len() {
        return None;
    }
    let mut p = Vec::new();
    p.extend_from_slice(&(keys.len() as u32).to_be_bytes());
    for k in keys {
        p.extend_from_slice(&k.to_be_bytes());
    }
    Some(fb(b"stss", 0, 0, &p))
}

fn build_stsc() -> Vec<u8> {
    let mut p = Vec::new();
    p.extend_from_slice(&1u32.to_be_bytes());
    p.extend_from_slice(&1u32.to_be_bytes());
    p.extend_from_slice(&1u32.to_be_bytes());
    p.extend_from_slice(&1u32.to_be_bytes());
    fb(b"stsc", 0, 0, &p)
}

fn build_stsz(track: &Track) -> Vec<u8> {
    let mut p = Vec::new();
    p.extend_from_slice(&0u32.to_be_bytes());
    p.extend_from_slice(&(track.samples.len() as u32).to_be_bytes());
    for s in &track.samples {
        p.extend_from_slice(&(s.data.len() as u32).to_be_bytes());
    }
    fb(b"stsz", 0, 0, &p)
}

fn build_stco(offsets: &[u32]) -> Vec<u8> {
    let mut p = Vec::new();
    p.extend_from_slice(&(offsets.len() as u32).to_be_bytes());
    for o in offsets {
        p.extend_from_slice(&o.to_be_bytes());
    }
    fb(b"stco", 0, 0, &p)
}

fn build_stbl(track: &Track, config: &[u8], offsets: &[u32], is_video: bool) -> Vec<u8> {
    let mut p = Vec::new();
    if is_video {
        p.extend_from_slice(&build_stsd_video(track.width, track.height, config));
    } else {
        p.extend_from_slice(&build_stsd_audio(track));
    }
    p.extend_from_slice(&build_stts(track));
    if let Some(stss) = build_stss(track) {
        p.extend_from_slice(&stss);
    }
    p.extend_from_slice(&build_stsc());
    p.extend_from_slice(&build_stsz(track));
    p.extend_from_slice(&build_stco(offsets));
    bx(b"stbl", &p)
}

fn build_minf(track: &Track, config: &[u8], offsets: &[u32], is_video: bool) -> Vec<u8> {
    let mut p = Vec::new();
    if is_video {
        let mut vmhd = Vec::new();
        vmhd.extend_from_slice(&0u16.to_be_bytes());
        vmhd.extend_from_slice(&[0u8; 6]);
        p.extend_from_slice(&fb(b"vmhd", 0, 1, &vmhd));
    } else {
        let mut smhd = Vec::new();
        smhd.extend_from_slice(&0u16.to_be_bytes());
        smhd.extend_from_slice(&0u16.to_be_bytes());
        p.extend_from_slice(&fb(b"smhd", 0, 0, &smhd));
    }
    p.extend_from_slice(&build_dinf());
    p.extend_from_slice(&build_stbl(track, config, offsets, is_video));
    bx(b"minf", &p)
}

fn build_trak(
    track: &Track,
    track_id: u32,
    config: &[u8],
    offsets: &[u32],
    is_video: bool,
) -> Vec<u8> {
    let mut mdia = Vec::new();
    mdia.extend_from_slice(&build_mdhd(track));
    mdia.extend_from_slice(&build_hdlr(track));
    mdia.extend_from_slice(&build_minf(track, config, offsets, is_video));
    let mut p = Vec::new();
    p.extend_from_slice(&build_tkhd(track, track_id, track.duration_ms()));
    p.extend_from_slice(&bx(b"mdia", &mdia));
    bx(b"trak", &p)
}

fn build_moov(duration_ms: u64, video: &[u8], audio: Option<&[u8]>, next_track_id: u32) -> Vec<u8> {
    let mut p = Vec::new();
    p.extend_from_slice(&build_mvhd(duration_ms, next_track_id));
    p.extend_from_slice(video);
    if let Some(a) = audio {
        p.extend_from_slice(a);
    }
    bx(b"moov", &p)
}

// ------------------------------------------------------------ Annex-B parsing

/// Split an Annex-B byte stream into NAL units without start codes.
pub fn split_annexb(data: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut i = 0;
    let mut start: Option<usize> = None;
    while i + 2 < data.len() {
        let three = data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1;
        let four = i + 3 < data.len()
            && data[i] == 0
            && data[i + 1] == 0
            && data[i + 2] == 0
            && data[i + 3] == 1;
        if four || three {
            if let Some(s) = start {
                if i > s {
                    out.push(data[s..i].to_vec());
                }
            }
            i += if four { 4 } else { 3 };
            start = Some(i);
        } else {
            i += 1;
        }
    }
    if let Some(s) = start {
        if data.len() > s {
            out.push(data[s..].to_vec());
        }
    }
    out
}

/// Split a stream into access units. Uses access-unit delimiters when the
/// encoder emits them, otherwise starts a new unit at every VCL NAL that
/// follows another VCL NAL.
pub fn split_access_units(data: &[u8]) -> Vec<Vec<u8>> {
    let nals = split_annexb(data);
    if nals.is_empty() {
        return Vec::new();
    }
    let has_aud = nals.iter().any(|n| !n.is_empty() && n[0] & 0x1f == 9);
    let mut units: Vec<Vec<u8>> = Vec::new();
    let mut current: Vec<u8> = Vec::new();
    let mut saw_vcl = false;

    for nal in nals {
        if nal.is_empty() {
            continue;
        }
        let nal_type = nal[0] & 0x1f;
        let is_vcl = nal_type == 1 || nal_type == 5;
        if has_aud && nal_type == 9 {
            if !current.is_empty() {
                units.push(std::mem::take(&mut current));
            }
            saw_vcl = false;
        } else if !has_aud && is_vcl && saw_vcl {
            units.push(std::mem::take(&mut current));
        }
        current.extend_from_slice(&[0, 0, 0, 1]);
        current.extend_from_slice(&nal);
        if is_vcl {
            saw_vcl = true;
        }
    }
    if !current.is_empty() {
        units.push(current);
    }
    units
}

// ------------------------------------------------------------- MP4 inspection

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct TrackInfo {
    pub handler: String,
    pub timescale: u32,
    pub duration_ticks: u64,
    pub width: u16,
    pub height: u16,
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Mp4Info {
    pub duration_ms: u64,
    pub video: Option<TrackInfo>,
    pub audio: Option<TrackInfo>,
    pub size: usize,
}

fn be32(d: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]])
}

fn scan_trak(d: &[u8], start: usize, end: usize) -> Option<(String, u16, u16)> {
    let mut handler = String::new();
    let mut width = 0u16;
    let mut height = 0u16;
    let mut i = start;
    while i + 8 <= end {
        let size = be32(d, i) as usize;
        if size < 8 || i + size > end {
            break;
        }
        let tag = &d[i + 4..i + 8];
        match tag {
            b"hdlr" => {
                if i + 20 <= end {
                    handler = String::from_utf8_lossy(&d[i + 16..i + 20]).to_string();
                }
            }
            b"tkhd" => {
                let body = i + 8;
                let v = d[body];
                let off = if v == 1 { body + 88 } else { body + 76 };
                if off + 8 <= i + size {
                    width = (be32(d, off) >> 16) as u16;
                    height = (be32(d, off + 4) >> 16) as u16;
                }
            }
            b"mdia" | b"minf" | b"stbl" => {
                if let Some((h, w, hh)) = scan_trak(d, i + 8, i + size) {
                    if !h.is_empty() {
                        handler = h;
                    }
                    if w > 0 {
                        width = w;
                        height = hh;
                    }
                }
            }
            _ => {}
        }
        i += size;
    }
    if handler.is_empty() {
        None
    } else {
        Some((handler, width, height))
    }
}

fn walk(d: &[u8], at: usize, end: usize, info: &mut Mp4Info) {
    let mut i = at;
    while i + 8 <= end {
        let size = be32(d, i) as usize;
        if size < 8 || i + size > end {
            break;
        }
        let tag = &d[i + 4..i + 8];
        let body = i + 8;
        match tag {
            b"moov" => walk(d, body, i + size, info),
            b"trak" => {
                let found = scan_trak(d, body, i + size);
                let mut track = TrackInfo::default();
                let mut j = body;
                while j + 8 <= i + size {
                    let s = be32(d, j) as usize;
                    if s < 8 || j + s > i + size {
                        break;
                    }
                    if &d[j + 4..j + 8] == b"mdia" {
                        let mut k = j + 8;
                        while k + 8 <= j + s {
                            let ms = be32(d, k) as usize;
                            if ms < 8 || k + ms > j + s {
                                break;
                            }
                            if &d[k + 4..k + 8] == b"mdhd" {
                                track.timescale = be32(d, k + 8 + 12);
                                track.duration_ticks = be32(d, k + 8 + 16) as u64;
                            }
                            k += ms;
                        }
                    }
                    j += s;
                }
                if let Some((h, w, hh)) = found {
                    track.handler = h;
                    track.width = w;
                    track.height = hh;
                }
                if track.handler == "soun" {
                    info.audio = Some(track);
                } else if track.handler == "vide" {
                    info.video = Some(track);
                }
            }
            b"mvhd" => {
                let v = d[body];
                if v == 1 {
                    let ts = be32(d, body + 20);
                    let dur = u64::from_be_bytes(d[body + 24..body + 32].try_into().unwrap());
                    if ts > 0 {
                        info.duration_ms = dur * 1000 / ts as u64;
                    }
                } else {
                    let ts = be32(d, body + 12);
                    let dur = be32(d, body + 16) as u64;
                    if ts > 0 {
                        info.duration_ms = dur * 1000 / ts as u64;
                    }
                }
            }
            _ => {}
        }
        i += size;
    }
}

/// Read back the track layout of an MP4 written by [`Mp4Writer`].
pub fn inspect(data: &[u8]) -> Result<Mp4Info> {
    if data.len() < 16 {
        return Err(Error::Mux("file is too small to be an MP4".into()));
    }
    if &data[4..8] != b"ftyp" {
        return Err(Error::Mux("missing ftyp box".into()));
    }
    let mut info = Mp4Info {
        size: data.len(),
        ..Default::default()
    };
    walk(data, 0, data.len(), &mut info);
    if info.video.is_none() && info.audio.is_none() {
        return Err(Error::Mux("no tracks found".into()));
    }
    Ok(info)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_sps() -> Vec<u8> {
        vec![0x67, 0x42, 0xc0, 0x1f, 0xda, 0x01, 0x40, 0x16]
    }
    fn fake_pps() -> Vec<u8> {
        vec![0x68, 0xce, 0x3c, 0x80]
    }
    fn nal(n: u8, payload: &[u8]) -> Vec<u8> {
        let mut v = vec![0, 0, 0, 1, n];
        v.extend_from_slice(payload);
        v
    }

    #[test]
    fn annexb_split_finds_nals() {
        let mut stream = Vec::new();
        stream.extend_from_slice(&nal(7, &fake_sps()[1..]));
        stream.extend_from_slice(&nal(8, &fake_pps()[1..]));
        stream.extend_from_slice(&nal(5, &[1, 2, 3]));
        let nals = split_annexb(&stream);
        assert_eq!(nals.len(), 3);
        assert_eq!(nals[0][0] & 0x1f, 7);
        assert_eq!(nals[2][0] & 0x1f, 5);
    }

    #[test]
    fn access_units_split_on_vcl() {
        let mut stream = Vec::new();
        stream.extend_from_slice(&nal(7, &fake_sps()[1..]));
        stream.extend_from_slice(&nal(8, &fake_pps()[1..]));
        stream.extend_from_slice(&nal(5, &[9, 9]));
        stream.extend_from_slice(&nal(1, &[8, 8]));
        stream.extend_from_slice(&nal(1, &[7, 7]));
        let units = split_access_units(&stream);
        assert_eq!(units.len(), 3);
    }

    #[test]
    fn writer_emits_playable_structure() {
        let mut w = Mp4Writer::new(64, 48, 30);
        let mut stream = Vec::new();
        stream.extend_from_slice(&nal(7, &fake_sps()[1..]));
        stream.extend_from_slice(&nal(8, &fake_pps()[1..]));
        stream.extend_from_slice(&nal(5, &[1, 2, 3, 4]));
        w.add_h264(&stream).unwrap();
        for _ in 0..4 {
            let mut s = Vec::new();
            s.extend_from_slice(&nal(1, &[5, 6, 7]));
            w.add_h264(&s).unwrap();
        }
        let bytes = w.finish().unwrap();
        assert_eq!(&bytes[4..8], b"ftyp");
        let info = inspect(&bytes).unwrap();
        let video = info.video.expect("video track");
        assert_eq!(video.handler, "vide");
        assert_eq!(video.width, 64);
        assert_eq!(video.height, 48);
        assert_eq!(video.timescale, 30);
        assert_eq!(video.duration_ticks, 5);
        assert_eq!(info.duration_ms, 166);
    }

    #[test]
    fn audio_track_is_described() {
        let mut w = Mp4Writer::new(32, 32, 60);
        w.add_audio_track(48_000, 2);
        let mut stream = Vec::new();
        stream.extend_from_slice(&nal(7, &fake_sps()[1..]));
        stream.extend_from_slice(&nal(8, &fake_pps()[1..]));
        stream.extend_from_slice(&nal(5, &[1]));
        w.add_h264(&stream).unwrap();
        w.add_aac(&[0u8; 16], 48_000).unwrap();
        let bytes = w.finish().unwrap();
        let info = inspect(&bytes).unwrap();
        let audio = info.audio.expect("audio track");
        assert_eq!(audio.handler, "soun");
        assert_eq!(audio.timescale, 48_000);
        assert_eq!(audio.duration_ticks, 1024);
    }

    #[test]
    fn avcc_carries_parameter_sets() {
        let avcc = build_avcc(&fake_sps(), &fake_pps(), 0x42, 0x1f);
        assert_eq!(&avcc[4..8], b"avcC");
        assert_eq!(avcc[8], 1);
        assert_eq!(avcc[9], 0x42);
        assert_eq!(avcc[12], 0xff);
    }

    #[test]
    fn asc_matches_spec() {
        let asc = audio_specific_config(48_000, 2);
        assert_eq!(asc, vec![0x11, 0x90]);
    }

    #[test]
    fn writer_rejects_missing_parameter_sets() {
        let mut w = Mp4Writer::new(32, 32, 30);
        let mut s = Vec::new();
        s.extend_from_slice(&nal(5, &[1, 2]));
        assert!(w.add_h264(&s).is_err());
    }

    #[test]
    fn empty_writer_fails() {
        let w = Mp4Writer::new(32, 32, 30);
        assert!(w.finish().is_err());
    }
}
