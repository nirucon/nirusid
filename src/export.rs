//! Export a subtune to WAV, or to FLAC through `flac` or `ffmpeg` when one
//! is installed. Rendering uses its own engine on a worker thread, as fast
//! as the emulation runs, with the current chip, clock and voice mutes (so
//! single voices can be exported too).
use crate::engine::{Engine, LoadOpts, Roms};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

pub const RATE: u32 = 44100;

pub fn wav_header(frames: u32, rate: u32) -> [u8; 44] {
    let data = frames * 4;
    let mut h = [0u8; 44];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(36 + data).to_le_bytes());
    h[8..12].copy_from_slice(b"WAVE");
    h[12..16].copy_from_slice(b"fmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes());
    h[22..24].copy_from_slice(&2u16.to_le_bytes());
    h[24..28].copy_from_slice(&rate.to_le_bytes());
    h[28..32].copy_from_slice(&(rate * 4).to_le_bytes());
    h[32..34].copy_from_slice(&4u16.to_le_bytes());
    h[34..36].copy_from_slice(&16u16.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data.to_le_bytes());
    h
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Wav,
    Flac,
}

/// The FLAC encoder that is installed, if any.
pub fn flac_tool() -> Option<&'static str> {
    let found = |n: &str| {
        std::env::var_os("PATH")
            .is_some_and(|p| std::env::split_paths(&p).any(|d| d.join(n).is_file()))
    };
    if found("flac") {
        Some("flac")
    } else if found("ffmpeg") {
        Some("ffmpeg")
    } else {
        None
    }
}

/// A file name from the tune's title, unique in `dir`.
pub fn out_path(dir: &Path, title: &str, subtune: u16, ext: &str) -> PathBuf {
    let base: String = title
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let base = base.trim();
    let base = if base.is_empty() { "tune" } else { base };
    let mut p = dir.join(format!("{base} #{subtune}.{ext}"));
    let mut n = 2;
    while p.exists() {
        p = dir.join(format!("{base} #{subtune} ({n}).{ext}"));
        n += 1;
    }
    p
}

pub struct Job {
    pub data: Vec<u8>,
    pub subtune: u16,
    pub length_ms: u32,
    pub opts: LoadOpts,
    pub audible: [bool; 9],
    pub roms: std::sync::Arc<Roms>,
    pub out: PathBuf,
    pub format: Format,
}

/// Render the job; `progress` gets per mille done. Returns the file.
pub fn run(job: Job, progress: &AtomicU32) -> Result<PathBuf, String> {
    let mut e = Engine::new()?;
    e.set_roms(&job.roms);
    e.load(
        &job.data,
        job.subtune,
        LoadOpts {
            rate: RATE,
            ..job.opts
        },
    )?;
    for (i, a) in job.audible.iter().enumerate() {
        e.mute(i / 3, i % 3, *a);
    }
    if let Some(d) = job.out.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let frames = (job.length_ms as u64 * RATE as u64 / 1000) as u32;
    let tmp = job.out.with_extension("part");
    let result = (|| -> Result<(), String> {
        let mut child = None;
        let mut sink: Box<dyn Write> = match job.format {
            Format::Wav => Box::new(std::io::BufWriter::new(
                std::fs::File::create(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?,
            )),
            Format::Flac => {
                let tool = flac_tool().ok_or("FLAC needs flac or ffmpeg")?;
                let mut c = if tool == "flac" {
                    let mut c = Command::new("flac");
                    c.args(["--silent", "--force", "-o"]).arg(&tmp).arg("-");
                    c
                } else {
                    let mut c = Command::new("ffmpeg");
                    c.args([
                        "-loglevel",
                        "error",
                        "-y",
                        "-f",
                        "wav",
                        "-i",
                        "-",
                        "-f",
                        "flac",
                    ])
                    .arg(&tmp);
                    c
                };
                let mut ch = c
                    .stdin(Stdio::piped())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
                    .map_err(|e| format!("{tool}: {e}"))?;
                let stdin = ch.stdin.take().ok_or("no pipe to the encoder")?;
                child = Some(ch);
                Box::new(stdin)
            }
        };
        let w = |sink: &mut Box<dyn Write>, b: &[u8]| sink.write_all(b).map_err(|e| e.to_string());
        w(&mut sink, &wav_header(frames, RATE))?;
        let mut buf = vec![0i16; 4410 * 2];
        let mut done = 0u32;
        let fade = (RATE * 2).min(frames / 4);
        while done < frames {
            let n = ((frames - done) as usize).min(buf.len() / 2);
            e.play(&mut buf[..n * 2])?;
            // A two-second fade at the end.
            for (i, f) in buf[..n * 2].chunks_mut(2).enumerate() {
                let left = frames - done - i as u32;
                if left < fade {
                    let g = left as f32 / fade as f32;
                    f[0] = (f[0] as f32 * g) as i16;
                    f[1] = (f[1] as f32 * g) as i16;
                }
            }
            let bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, n * 4) };
            w(&mut sink, bytes)?;
            done += n as u32;
            progress.store(
                (done as u64 * 1000 / frames.max(1) as u64) as u32,
                Ordering::Relaxed,
            );
        }
        sink.flush().map_err(|e| e.to_string())?;
        drop(sink);
        if let Some(mut c) = child {
            let ok = c.wait().map(|s| s.success()).unwrap_or(false);
            if !ok {
                return Err("the FLAC encoder failed".into());
            }
        }
        Ok(())
    })();
    match result {
        Ok(()) => {
            std::fs::rename(&tmp, &job.out).map_err(|e| e.to_string())?;
            Ok(job.out)
        }
        Err(e) => {
            let _ = std::fs::remove_file(&tmp);
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidfile::tiny_psid;

    #[test]
    fn renders_a_wav_with_a_valid_header() {
        let d = std::env::temp_dir().join(format!("nirusid-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let out = out_path(&d, "Tiny: Tune", 1, "wav");
        assert!(out.ends_with("Tiny_ Tune #1.wav"));
        let job = Job {
            data: tiny_psid(2, 1, false, "Tiny"),
            subtune: 1,
            length_ms: 1500,
            opts: LoadOpts::default(),
            audible: [true; 9],
            roms: std::sync::Arc::new(Roms {
                kernal: None,
                basic: None,
                chargen: None,
            }),
            out: out.clone(),
            format: Format::Wav,
        };
        let p = AtomicU32::new(0);
        let f = run(job, &p).unwrap();
        assert_eq!(p.load(Ordering::Relaxed), 1000);
        let b = std::fs::read(&f).unwrap();
        assert_eq!(&b[0..4], b"RIFF");
        assert_eq!(&b[8..12], b"WAVE");
        let frames = 1500 * 441 / 10;
        assert_eq!(b.len(), 44 + frames * 4);
        assert_eq!(
            u32::from_le_bytes(b[40..44].try_into().unwrap()) as usize,
            frames * 4
        );
        assert!(b[44..].iter().any(|&x| x != 0));
        // A second export of the same tune gets a new name.
        assert_ne!(out_path(&d, "Tiny: Tune", 1, "wav"), out);
        std::fs::remove_dir_all(d).unwrap();
    }
}
