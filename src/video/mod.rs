mod world;
use crate::{music, Result};
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};
const STEP: usize = music::RATE / 30;
pub fn encode(
    score: &music::Score,
    total: usize,
    seed: u64,
    audio: Option<&Path>,
    movie: &Path,
) -> Result<()> {
    let last = (total - 1) / STEP;
    let tail = total - last * STEP;
    let timing = format!(
        r"setts=pts=N*800:dts=N*800:duration=if(eq(N\,{last})\,{tail}\,800):time_base=1/24000"
    );
    let mut cmd = Command::new("ffmpeg");
    cmd.args([
        "-nostdin", "-v", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", "320x180", "-r",
        "30", "-i", "pipe:0",
    ]);
    if let Some(audio) = audio {
        cmd.args(["-f", "s16le", "-ar", "24000", "-ac", "1", "-i"])
            .arg(audio);
    }
    cmd.args(["-map", "0:v"]);
    if audio.is_some() {
        cmd.args(["-map", "1:a", "-c:a", "aac", "-b:a", "96k"]);
    }
    let mut child = cmd
        .args([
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
