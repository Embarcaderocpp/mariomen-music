use crate::music::{Score, RATE};

pub const WIDTH: usize = 320;
pub const HEIGHT: usize = 180;
type Color = [u8; 3];

struct Island {
    x: f32,
    y: f32,
    radius: i32,
}
pub struct World {
    islands: Vec<Island>,
    sky: Vec<u8>,
    avatar: usize,
    scarf: Color,
}

struct Canvas<'a>(&'a mut [u8]);
impl Canvas<'_> {
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: Color) {
        let left = x.clamp(0, WIDTH as i32) as usize;
        let right = (x + w).clamp(0, WIDTH as i32) as usize;
        if right <= left {
            return;
        }
        for row in y.max(0)..(y + h).min(HEIGHT as i32) {
            let start = (row as usize * WIDTH + left) * 3;
            for pixel in self.0[start..start + (right - left) * 3].chunks_exact_mut(3) {
                pixel.copy_from_slice(&color);
            }
        }
    }
}

fn random(seed: &mut u64) -> u32 {
    *seed = seed
        .wrapping_mul(6364136223846793005)
        .wrapping_add(1442695040888963407);
    (*seed >> 32) as u32
}

impl World {
    pub fn new(score: &Score, mut seed: u64) -> Self {
        let avatar = random(&mut seed) as usize % 3;
        let scarf = [
            [255, 135, 90],
            [245, 201, 87],
            [94, 238, 199],
            [219, 135, 250],
        ][random(&mut seed) as usize % 4];
        let mut islands = vec![Island {
            x: 0.0,
            y: 112.0,
            radius: 21,
        }];
        for (i, &sample) in score.beats.iter().enumerate() {
            let sound = score.at(sample + 480);
            let seconds = (sample - score.beats.get(i.wrapping_sub(1)).copied().unwrap_or(0))
                as f32
                / RATE as f32;
            islands.push(Island {
                x: islands.last().unwrap().x + 45.0 + 34.0 * seconds.min(1.0),
                y: (120.0 - (sound.note - 48.0) * 0.9 - sound.level * 8.0).clamp(66.0, 138.0),
                radius: 14 + (sound.level * 24.0).min(9.0) as i32,
            });
        }
        let mut sky = vec![0; WIDTH * HEIGHT * 3];
        let mut c = Canvas(&mut sky);
        for y in 0..HEIGHT as i32 {
            c.rect(
                0,
                y,
                320,
                1,
                [23 + (y / 4) as u8, 19 + (y / 9) as u8, 54 + (y / 5) as u8],
            );
        }
        for _ in 0..100 {
            let x = random(&mut seed) % 320;
            let y = random(&mut seed) % 116;
            c.rect(x as i32, y as i32, 1, 1, [161, 157, 191]);
        }
        for dy in -18..=18 {
            let dx = ((324 - dy * dy) as f32).sqrt() as i32;
            if dy < 6 || dy % 4 != 0 {
                c.rect(247 - dx, 53 + dy, 2 * dx + 1, 1, [255, 175, 144]);
            }
        }
        for x in 0..320 {
            let ridge =
                134 + ((x as f32 * 0.042).sin() * 13.0 + (x as f32 * 0.092).cos() * 6.0) as i32;
            c.rect(x, ridge, 1, 180 - ridge, [57, 43, 82]);
        }
        Self {
            islands,
            sky,
            avatar,
            scarf,
        }
    }

    fn pose(&self, beats: &[usize], sample: usize, total: usize) -> (f32, f32, bool) {
        let n = beats.partition_point(|&b| b <= sample);
        if n == 0 {
            return (self.islands[0].x, self.islands[0].y, false);
        }
        let (a, b) = (&self.islands[n - 1], &self.islands[n]);
        let start = beats[n - 1];
        let span = beats.get(n).copied().unwrap_or(total).saturating_sub(start);
        let duration = (span as f32 * 0.78).clamp(1.0, RATE as f32 * 0.46);
        let t = ((sample - start) as f32 / duration).min(1.0);
        let arc = 4.0 * t * (1.0 - t) * (19.0 + (b.y - a.y).abs() * 0.32);
        (a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t - arc, t < 1.0)
    }

    pub fn render(&self, score: &Score, sample: usize, total: usize, buf: &mut [u8]) {
        buf.copy_from_slice(&self.sky);
        let mut c = Canvas(buf);
        let (px, py, air) = self.pose(&score.beats, sample, total);
        let camera = px - 104.0;
        let first = self.islands.partition_point(|p| p.x < camera - 25.0);
        for (i, p) in self.islands.iter().enumerate().skip(first) {
            let x = (p.x - camera).round() as i32;
            if x > 344 {
                break;
            }
            let y = p.y as i32;
            let r = p.radius;
            for d in 0..r + 3 {
                let w = (r - d * 3 / 4).max(1);
                c.rect(
                    x - w + (d / 5),
                    y + d,
                    2 * w,
                    1,
                    if d < 5 { [102, 77, 119] } else { [69, 54, 94] },
                );
            }
            c.rect(x - r, y, r * 2, 2, [103, 218, 191]);
            c.rect(x - r + 2, y + 2, r * 2 - 4, 2, [53, 141, 146]);
            let stem = x + r - 6;
            c.rect(stem, y - 6, 1, 6, [99, 192, 171]);
            c.rect(
                stem - 2,
                y - 8,
                5,
                3,
                if i % 3 == 0 {
                    [255, 184, 122]
                } else {
                    [166, 151, 234]
                },
            );
        }
        let x = 104;
        let y = py.round() as i32;
        let shift = i32::from(air);
        c.rect(x - 4, y - 3, 3, 3, [41, 32, 63]);
        c.rect(x + 1 + shift, y - 3 - shift, 3, 3, [41, 32, 63]);
        c.rect(x - 5, y - 10, 10, 8, [60, 64, 100]);
        c.rect(x - 5, y - 16, 11, 8, [228, 217, 192]);
        match self.avatar {
            0 => {
                c.rect(x - 5, y - 19, 3, 5, [225, 176, 132]);
                c.rect(x + 3, y - 19, 3, 5, [225, 176, 132]);
            }
            1 => {
                c.rect(x - 2, y - 20, 1, 4, [184, 193, 213]);
                c.rect(x - 3, y - 21, 3, 2, self.scarf);
            }
            _ => {
                c.rect(x - 6, y - 17, 13, 2, self.scarf);
                c.rect(x - 3, y - 21, 7, 5, self.scarf);
            }
        }
        c.rect(x, y - 14, 6, 3, [34, 43, 68]);
        c.rect(x + 3, y - 14, 2, 1, [138, 250, 231]);
        c.rect(x - 6, y - 10, 11, 2, self.scarf);
        c.rect(x - 10 - shift, y - 9 - shift, 6, 2, self.scarf);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::analyze;

    #[test]
    fn off_grid_accents_trigger_audio_and_launch_from_each_island() {
        let offsets = [3600, 14400, 30000, 42480];
        let mut samples = vec![0.0; 54000];
        for &offset in &offsets {
            for i in 0..2400 {
                samples[offset + i] =
                    (i as f32 * std::f32::consts::TAU * 440.0 / RATE as f32).sin() * 0.6;
            }
        }
        let score = analyze(&samples);
        assert_eq!(score.beats, offsets);
        assert!((score.at(offsets[0] + 480).note - 69.0).abs() <= 1.0);
        let world = World::new(&score, 13);
        for (i, &sample) in offsets.iter().enumerate() {
            let at = world.pose(&score.beats, sample, samples.len());
            assert_eq!(at, (world.islands[i].x, world.islands[i].y, true));
            assert!(!world.pose(&score.beats, sample - 1, samples.len()).2);
            let after = world.pose(&score.beats, sample + 800, samples.len());
            assert!(after.0 > at.0 && after.1 < at.1);
        }
        let landed = world.pose(&score.beats, samples.len() - 1, samples.len());
        assert_eq!(landed.0, world.islands.last().unwrap().x);
        assert!(!landed.2);
    }

    #[test]
    fn silence_keeps_the_character_at_rest_and_audio_silent() {
        let samples = vec![0.0; RATE];
        let score = analyze(&samples);
        assert!(score.beats.is_empty());
        for bits in [8, 16, 32, 64] {
            let mut out = Vec::new();
            crate::music::arrange(&samples, &score, bits, &mut out).unwrap();
            assert_eq!(out, vec![0; samples.len() * 2]);
        }
    }
}
