mod music;
mod world;

use std::error::Error;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const HELP: &str = "mariomen-music INPUT OUTPUT.mp4 --bits 8|16|32|64 [--seed NUMBER]";
const STEP: usize = music::RATE / 30;
type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn decode(input: &Path) -> Result<Vec<f32>> {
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

fn encode(score: &music::Score, total: usize, seed: u64, audio: &Path, movie: &Path) -> Result<()> {
    let last = (total - 1) / STEP;
    let tail = total - last * STEP;
    let timing = format!(
        r"setts=pts=N*800:dts=N*800:duration=if(eq(N\,{last})\,{tail}\,800):time_base=1/24000"
    );
    let mut child = Command::new("ffmpeg")
        .args([
            "-nostdin", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", "320x180",
            "-r", "30", "-i", "pipe:0", "-f", "s16le", "-ar", "24000", "-ac", "1", "-i",
        ])
        .arg(audio)
        .args([
            "-map",
            "0:v",
            "-map",
            "1:a",
            "-vf",
            "scale=640:360:flags=neighbor",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "18",
            "-pix_fmt",
            "yuv420p",
            "-bf",
            "0",
            "-bsf:v",
            &timing,
            "-video_track_timescale",
            "24000",
            "-movie_timescale",
            "24000",
            "-c:a",
            "aac",
            "-b:a",
            "96k",
            "-movflags",
            "+faststart",
        ])
        .arg(movie)
        .stdin(Stdio::piped())
        .spawn()?;
    let world = world::World::new(score, seed);
    let mut pixels = vec![0; world::WIDTH * world::HEIGHT * 3];
    let mut pipe = child.stdin.take().unwrap();
    let written = (0..total).step_by(STEP).try_for_each(|sample| {
        world.render(score, sample, total, &mut pixels);
        pipe.write_all(&pixels)
    });
    drop(pipe);
    if !child.wait()?.success() {
        return Err("FFmpeg video encoding failed".into());
    }
    written?;
    Ok(())
}

fn run() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let input = args.next().ok_or(HELP)?;
    if input == "--help" || input == "-h" {
        println!("{HELP}");
        return Ok(());
    }
    let output = PathBuf::from(args.next().ok_or(HELP)?);
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let mut seed = nonce as u64 ^ u64::from(std::process::id());
    let mut bits = None;
    while let Some(flag) = args.next() {
        let value = args
            .next()
            .and_then(|v: OsString| v.into_string().ok())
            .ok_or(HELP)?;
        if flag == "--bits" {
            bits = Some(value.parse::<u8>()?);
        } else if flag == "--seed" {
            seed = value.parse()?;
        } else {
            return Err(HELP.into());
        }
    }
    let bits = bits.filter(|n| matches!(n, 8 | 16 | 32 | 64)).ok_or(HELP)?;
    if output.try_exists()? {
        return Err("Output already exists".into());
    }
    let dir = output
        .parent()
        .unwrap_or(Path::new("."))
        .join(format!(".mariomen-{}-{nonce}", std::process::id()));
    fs::create_dir(&dir)?;
    let temp = Scratch(dir);
    let samples = decode(&fs::canonicalize(input)?)?;
    let score = music::analyze(&samples);
    let audio = temp.0.join("mix.pcm");
    music::arrange(
        &samples,
        &score,
        bits,
        BufWriter::new(File::create(&audio)?),
    )?;
    let movie = temp.0.join("render.mp4");
    encode(&score, samples.len(), seed, &audio, &movie)?;
    fs::hard_link(&movie, &output)?;
    println!(
        "{} | {}-bit | {:.3} s | {} jumps | seed {}",
        output.display(),
        bits,
        samples.len() as f64 / music::RATE as f64,
        score.beats.len(),
        seed
    );
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
