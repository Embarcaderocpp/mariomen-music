mod techno;
use crate::Result;
use std::f32::consts::TAU;
use std::io::{self, Write};
use std::{fs::File, io::BufWriter, path::Path, process::Command};

pub const RATE: usize = 24000;
const HOP: usize = 240; // Ten milliseconds per analysis frame.

pub struct Frame {
    pub level: f32,
    pub note: f32,
    flux: f32,
}

pub struct Score {
    pub frames: Vec<Frame>,
    pub beats: Vec<usize>, // Sample offsets in both the decoded and rendered audio.
}

impl Score {
    pub fn at(&self, sample: usize) -> &Frame {
        &self.frames[(sample / HOP).min(self.frames.len() - 1)]
    }
}

// Normalized autocorrelation on a 6 kHz signal. Prefer the earliest strong
// local maximum to avoid reporting a subharmonic of a periodic waveform.
fn pitch(samples: &[f32]) -> Option<f32> {
    let mut wave = [0.0f32; 240];
    let len = (samples.len() / 4).min(wave.len());
    if len < 120 {
        return None;
    }
    for (out, group) in wave.iter_mut().zip(samples.chunks_exact(4)) {
        *out = group.iter().sum::<f32>() * 0.25;
    }
    let mut corr = [0.0f32; 80];
    for lag in 3..corr.len() {
        let (mut xy, mut xx, mut yy) = (0.0, 0.0, 0.0);
        for i in 79..len {
            let (x, y) = (wave[i], wave[i - lag]);
            xy += x * y;
            xx += x * x;
            yy += y * y;
        }
        corr[lag] = xy / (xx * yy + 1e-14).sqrt();
    }
    let threshold = (corr.iter().copied().fold(0.0, f32::max) * 0.92).max(0.62);
    let lag = (4..79)
        .find(|&i| corr[i] >= threshold && corr[i] >= corr[i - 1] && corr[i] > corr[i + 1])?;
    let delta =
        0.5 * (corr[lag - 1] - corr[lag + 1]) / (corr[lag - 1] - 2.0 * corr[lag] + corr[lag + 1]);
    Some((69.0 + 12.0 * ((6000.0 / (lag as f32 + delta)) / 440.0).log2()).round())
}

pub fn analyze(samples: &[f32]) -> Score {
    let mut frames = Vec::new();
    let (mut low, mut mid, mut prev, mut note) = (0.0, 0.0, [0.0; 3], 60.0);
    for (i, chunk) in samples.chunks(HOP).enumerate() {
        let mut bands = [0.0f32; 3];
        let mut energy = 0.0;
        for &x in chunk {
            low += 0.04 * (x - low);
            mid += 0.34 * (x - mid);
            for (sum, band) in bands.iter_mut().zip([low, mid - low, x - mid]) {
                *sum += band.abs();
            }
            energy += x * x;
        }
        let mut flux = 0.0;
        for (sum, old) in bands.iter().zip(&mut prev) {
            let mag = (1.0 + 100.0 * sum / chunk.len() as f32).ln();
            flux += (mag - *old).max(0.0);
            *old = mag;
        }
        let level = (energy / chunk.len() as f32).sqrt();
        if i % 2 == 0 && level > 0.002 {
            if let Some(p) = pitch(&samples[i * HOP..]) {
                note = p;
            }
        }
        frames.push(Frame { level, note, flux });
    }
    let mut peaks: Vec<usize> = Vec::new();
    for (i, f) in frames.iter().enumerate() {
        let region = &frames[i.saturating_sub(15)..(i + 16).min(frames.len())];
        let avg = region.iter().map(|f| f.flux).sum::<f32>() / region.len() as f32;
        if f.flux < (avg * 1.7).max(0.12) || f.level < 0.002 {
            continue;
        }
        if let Some(last) = peaks.last_mut() {
            if i - *last < 18 {
                if f.flux > frames[*last].flux {
                    *last = i;
                }
                continue;
            }
        }
        peaks.push(i);
    }
    // Estimate a pulse from successive accents. Fill sustained passages
    // between accents, but let each new detected accent reset the phase.
    let mut gaps: Vec<_> = peaks
        .windows(2)
        .map(|p| p[1] - p[0])
        .filter(|n| (25..=95).contains(n))
        .collect();
    gaps.sort_unstable();
    let period = gaps.get(gaps.len() / 2).copied().unwrap_or(50);
    if peaks.is_empty() {
        if let Some(i) = frames.iter().position(|f| f.level > 0.002) {
            peaks.push(i);
        }
    }
    let mut beats = Vec::new();
    for (index, &p) in peaks.iter().enumerate() {
        beats.push(p * HOP);
        let end = peaks.get(index + 1).copied().unwrap_or(frames.len());
        let mut next = p + period;
        while next + period / 3 < end {
            if frames[next].level > 0.002 {
                beats.push(next * HOP);
            }
            next += period;
        }
    }
    Score { frames, beats }
}

pub fn arrange(samples: &[f32], score: &Score, bits: u8, mut out: impl Write) -> io::Result<()> {
    let mut phase = 0.0f32;
    let mut bass = 0.0f32;
    let mut envelope = 0.0;
    let mut next = 0;
    let mut hit = None;
    for (i, &source) in samples.iter().enumerate() {
        if score.beats.get(next) == Some(&i) {
            hit = Some(i);
            next += 1;
        }
        let frame = score.at(i);
        let hz = 440.0 * 2.0f32.powf((frame.note - 69.0) / 12.0);
        phase = (phase + hz / RATE as f32).fract();
        bass = (bass + hz / (RATE * 2) as f32).fract();
        let sine = (TAU * phase).sin();
        let tri = 1.0 - 4.0 * (phase - 0.5).abs();
        let lead = match bits {
            8 => {
                if phase < 0.25 {
                    0.8
                } else {
                    -0.27
                }
            }
            16 => (tri * 15.0).round() / 15.0 + 0.18 * (TAU * bass).sin(),
            32 => (TAU * phase + 1.8 * (TAU * phase * 2.0).sin()).sin(),
            _ => 0.55 * sine + 0.25 * (TAU * bass).sin() + 0.2 * (TAU * phase * 3.0).sin(),
        };
        envelope += 0.015 * (frame.level - envelope);
        let kick = hit.map_or(0.0, |h| {
            let t = (i - h) as f32 / RATE as f32;
            if t > 0.16 {
                return 0.0;
            }
            (TAU * (48.0 * t + 1.8 * (1.0 - (-45.0 * t).exp()))).sin() * (-32.0 * t).exp() * 0.25
        });
        let value = (source * 0.42 + lead * envelope * 1.35 + kick).clamp(-1.0, 1.0);
        let value = if bits == 8 {
            (value * 127.0).round() / 127.0
        } else {
            value
        };
        out.write_all(&((value * 32767.0) as i16).to_le_bytes())?;
    }
    out.flush()
}
pub fn decode(input: &Path) -> Result<Vec<f32>> {
    let output = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(input)
        .args([
            "-map", "0:a:0", "-ac", "1", "-ar", "24000", "-f", "f32le", "pipe:1",
        ])
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
    }
    if output.stdout.is_empty() {
        return Err("The input contains no audio samples".into());
    }
    Ok(output
        .stdout
        .chunks_exact(4)
        .map(|p| f32::from_le_bytes(p.try_into().unwrap()))
        .collect())
}

pub fn mix(samples: &[f32], score: &mut Score, bits: u8, melodic: bool, path: &Path) -> Result<()> {
    let writer = BufWriter::new(File::create(path)?);
    if melodic {
        techno::render(score, samples.len(), bits, writer)?;
    } else {
        arrange(samples, score, bits, writer)?;
    }
    Ok(())
}

pub fn export(input: &Path, raw: bool, output: &Path) -> Result<()> {
    let mut cmd = Command::new("ffmpeg");
    cmd.args(["-nostdin", "-v", "error"]);
    if raw {
        cmd.args(["-f", "s16le", "-ar", "24000", "-ac", "1"]);
    }
    let status = cmd
        .arg("-i")
        .arg(input)
        .args(["-map", "0:a:0"])
        .arg(output)
        .status()?;
    if !status.success() {
        return Err("Audio export failed".into());
    }
    Ok(())
}
