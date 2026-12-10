//! A 128 BPM arrangement. All subdivisions use the same integer sample clock.
use crate::music::{Score, RATE};
use std::f32::consts::TAU;
use std::io::{self, Write};

const BEAT: usize = RATE * 60 / 128;
fn section(beat: usize, count: usize) -> usize {
    let pos = beat * 64 / count;
    [8, 16, 32, 40, 56].partition_point(|&end| pos >= end)
}

pub fn render(score: &mut Score, length: usize, bits: u8, mut out: impl Write) -> io::Result<()> {
    let count = length.div_ceil(BEAT);
    score.beats.clear();
    let mut echo = vec![0.0; 3 * BEAT / 4];
    let mut rng = 13457u32;
    let (mut phase, mut low, mut bass_phase, mut pad_phase) = (0.0f32, 0.0, 0.0f32, 0.0f32);
    let mut cutoff = 0.1;
    let mut prev_noise = 0.0;
    for beat in 0..count {
        let start = beat * BEAT;
        let part = section(beat, count);
        let kick = part != 3 || beat % 4 == 0;
        if kick {
            score.beats.push(start);
        }
        let root = score.at(start + RATE / 30).note;
        let bass_hz = 440.0 * 2.0f32.powf((36.0 + root.rem_euclid(12.0) - 69.0) / 12.0);
        for half in 0..2 {
            let from = start + BEAT * half / 2;
            let to = (start + BEAT * (half + 1) / 2).min(length);
            let note = score.at(from + RATE / 30).note;
            let hz = 440.0 * 2.0f32.powf((note - 69.0) / 12.0);
            let reveal = match part {
                0 => {
                    if beat % 4 == 3 && half == 1 {
                        0.24
                    } else {
                        0.0
                    }
                }
                1 => {
                    if half == 0 || beat % 4 == 3 {
                        0.64
                    } else {
                        0.0
                    }
                }
                3 => 0.4,
                _ => 1.0,
            };
            for i in from..to {
                let t = (i - start) as f32 / RATE as f32;
                let u = (i - from) as f32 / RATE as f32;
                let attack = (u * 320.0).min(1.0);
                let env = attack * (-u * 11.0).exp();
                phase = (phase + hz / RATE as f32).fract();
                pad_phase = (pad_phase + hz * 1.003 / RATE as f32).fract();
                bass_phase = (bass_phase + bass_hz / RATE as f32).fract();
                let p = TAU * phase;
                let pluck = (p + (1.3 + bits as f32 / 32.0) * env * (2.0 * p).sin()).sin();
                let lead = reveal
                    * env
                    * (pluck * 0.30
                        + if part == 4 {
                            0.09 * (2.0 * p).sin()
                        } else {
                            0.0
                        });
                cutoff += 0.0004 * ((if part == 3 { 0.04 } else { 0.12 + env * 0.53 }) - cutoff);
                low += cutoff * (lead - low);
                let tap = i % echo.len();
                let tail = echo[tap];
                echo[tap] = low + tail * 0.33;
                rng = rng.wrapping_mul(1664525).wrapping_add(1013904223);
                let noise = rng as f32 / (u32::MAX as f32) * 2.0 - 1.0;
                let hat = (noise - prev_noise)
                    * (-u * 65.0).exp()
                    * if half == 1 { 0.095 } else { 0.035 };
                prev_noise = noise;
                let clap = if beat % 2 == 1 && part != 3 {
                    noise * (-t * 27.0).exp() * 0.16
                } else {
                    0.0
                };
                let drum = if kick {
                    (TAU * (47.0 * t + 1.5 * (1.0 - (-48.0 * t).exp()))).sin()
                        * (-t * 14.0).exp()
                        * 0.62
                } else {
                    0.0
                };
                let bass = if part == 0 || part == 3 {
                    0.0
                } else {
                    (TAU * bass_phase).sin() * 0.25 * (1.0 - (-t * 10.0).exp()) * (-u * 4.0).exp()
                };
                let pad = if part == 3 || part == 4 {
                    ((TAU * pad_phase).sin() + p.sin()) * 0.075
                } else {
                    0.0
                };
                let fade = if part == 5 {
                    ((length - i) as f32 / (length as f32 * 0.125)).min(1.0)
                } else {
                    1.0
                };
                let sample = ((drum + hat + clap + bass + pad + low + tail * 0.32) * fade).tanh();
                out.write_all(&((sample * 32767.0) as i16).to_le_bytes())?;
            }
        }
    }
    out.flush()
}
