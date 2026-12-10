use crate::{music, video, Result};
use std::{
    ffi::OsString,
    fs,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
#[derive(PartialEq)]
enum Mode {
    Legacy,
    Render,
    Video,
    Audio,
}
const HELP:&str="mariomen-music [render] INPUT OUTPUT.mp4 --bits 8|16|32|64 [--genre melodic-techno] [--seed NUMBER]
mariomen-music video INPUT OUTPUT.mp4 [--seed NUMBER]
mariomen-music audio INPUT OUTPUT.{wav,flac,mp3,m4a,ogg} [--bits 8|16|32|64 [--genre melodic-techno]]";
struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn run() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let input = args.next().ok_or(HELP)?;
    if input == "--help" || input == "-h" {
        println!("{HELP}");
        return Ok(());
    }
    let mode = match input.to_str() {
        Some("audio") => Mode::Audio,
        Some("video") => Mode::Video,
        Some("render") => Mode::Render,
        _ => Mode::Legacy,
    };
    let input = if mode == Mode::Legacy {
        input
    } else {
        args.next().ok_or(HELP)?
    };
    if input == "--help" || input == "-h" {
        println!("{HELP}");
        return Ok(());
    }
    let output = PathBuf::from(args.next().ok_or(HELP)?);
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let mut seed = nonce as u64 ^ u64::from(std::process::id());
    let mut bits = None;
    let mut techno = false;
    while let Some(flag) = args.next() {
        let value = args
            .next()
            .and_then(|v: OsString| v.into_string().ok())
            .ok_or(HELP)?;
        if flag == "--bits" && mode != Mode::Video {
            bits = Some(value.parse::<u8>()?);
        } else if flag == "--genre" && value == "melodic-techno" && mode != Mode::Video {
            techno = true;
        } else if flag == "--seed" && mode != Mode::Audio {
            seed = value.parse()?;
        } else {
            return Err(HELP.into());
        }
    }
    if bits.is_some_and(|b| !matches!(b, 8 | 16 | 32 | 64))
        || (bits.is_none() && (techno || matches!(mode, Mode::Legacy | Mode::Render)))
    {
        return Err(HELP.into());
    }
    if output.try_exists()? {
        return Err("Output already exists".into());
    }
    let dir = output
        .parent()
        .unwrap_or(Path::new("."))
        .join(format!(".mariomen-{}-{nonce}", std::process::id()));
    fs::create_dir(&dir)?;
    let temp = Scratch(dir);
    let input = fs::canonicalize(input)?;
    let result = if mode == Mode::Audio {
        let ext = output
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !matches!(ext.as_str(), "wav" | "flac" | "mp3" | "m4a" | "ogg") {
            return Err("Choose WAV, FLAC, MP3, M4A or OGG".into());
        }
        temp.0.join(format!("render.{ext}"))
    } else {
        temp.0.join("render.mp4")
    };
    if mode == Mode::Audio && bits.is_none() {
        music::export(&input, false, &result)?;
    } else {
        let samples = music::decode(&input)?;
        let mut score = music::analyze(&samples);
        let pcm = temp.0.join("mix.pcm");
        if let Some(bits) = bits {
            music::mix(&samples, &mut score, bits, techno, &pcm)?;
        }
        if mode == Mode::Audio {
            music::export(&pcm, true, &result)?;
        } else {
            video::encode(
                &score,
                samples.len(),
                seed,
                bits.map(|_| pcm.as_path()),
                &result,
            )?;
            fs::hard_link(&result, &output)?;
            println!(
                "{} | {:.3} s | {} jumps | seed {}",
                output.display(),
                samples.len() as f64 / music::RATE as f64,
                score.beats.len(),
                seed
            );
            return Ok(());
        }
    }
    fs::hard_link(&result, &output)?;
    println!("{}", output.display());
    Ok(())
}
