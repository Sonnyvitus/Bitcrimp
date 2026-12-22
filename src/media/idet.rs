use std::path::Path;
use std::process::Stdio;
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt;
use tokio::sync::watch;

use crate::error::AppError;
use crate::media::tools::{kill_child_process_tree, silent_command};

/// Ergebnis der automatischen Interlace-Erkennung via FFmpeg `idet`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IdetResult {
    pub interlaced: bool,
    pub skipped_4k: bool,
    pub tff: u64,
    pub bff: u64,
    pub progressive: u64,
    pub undetermined: u64,
}

/// Prüft, ob die Auflösung 4K oder höher ist (Deinterlacing wird dort übersprungen).
pub fn is_4k_or_above(width: i32, height: i32) -> bool {
    crate::media::resolution::is_uhd(width, height)
}

fn idet_multi_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"Multi frame detection:\s*TFF:\s*(\d+)\s+BFF:\s*(\d+)\s+Progressive:\s*(\d+)\s+Undetermined:\s*(\d+)",
        )
        .expect("Gültige Multi-Regex")
    })
}

fn idet_single_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            r"Single frame detection:\s*TFF:\s*(\d+)\s+BFF:\s*(\d+)\s+Progressive:\s*(\d+)\s+Undetermined:\s*(\d+)",
        )
        .expect("Gültige Single-Regex")
    })
}

/// Parst die `idet`-Statistik aus FFmpeg-`stderr`.
pub fn parse_idet_output(stderr: &str) -> IdetResult {
    let caps = idet_multi_regex()
        .captures(stderr)
        .or_else(|| idet_single_regex().captures(stderr));

    if let Some(c) = caps {
        let tff: u64 = c[1].parse().unwrap_or(0);
        let bff: u64 = c[2].parse().unwrap_or(0);
        let progressive: u64 = c[3].parse().unwrap_or(0);
        let undetermined: u64 = c[4].parse().unwrap_or(0);

        let interlaced_frames = tff + bff;
        let decided = interlaced_frames + progressive;
        let interlaced = decided >= 20 && interlaced_frames > progressive;

        IdetResult {
            interlaced,
            skipped_4k: false,
            tff,
            bff,
            progressive,
            undetermined,
        }
    } else {
        IdetResult {
            interlaced: false,
            skipped_4k: false,
            tff: 0,
            bff: 0,
            progressive: 0,
            undetermined: 0,
        }
    }
}

async fn wait_for_cancel(cancel_rx: &mut watch::Receiver<bool>) {
    while !*cancel_rx.borrow_and_update() {
        if cancel_rx.changed().await.is_err() {
            std::future::pending::<()>().await;
        }
    }
}

/// Führt bei Videos unter 4K einen kurzen, abbrechbaren `idet`-Scan durch.
pub async fn detect_interlacing_cancellable(
    ffmpeg_bin: &Path,
    input: &Path,
    width: i32,
    height: i32,
    duration_secs: f64,
    cancel_rx: &mut watch::Receiver<bool>,
) -> Result<IdetResult, AppError> {
    if *cancel_rx.borrow() {
        return Err(AppError::Cancelled);
    }

    if is_4k_or_above(width, height) {
        return Ok(IdetResult {
            interlaced: false,
            skipped_4k: true,
            tff: 0,
            bff: 0,
            progressive: 0,
            undetermined: 0,
        });
    }

    let mut cmd = silent_command(ffmpeg_bin);
    cmd.args(["-hide_banner", "-nostdin"]);

    if duration_secs > 60.0 {
        let seek_secs = (duration_secs * 0.2).min(120.0);
        cmd.args(["-ss", &format!("{seek_secs:.1}")]);
    }

    let null_sink = if cfg!(windows) { "NUL" } else { "/dev/null" };

    cmd.arg("-i")
        .arg(input)
        .args([
            "-vf",
            "idet",
            "-frames:v",
            "400",
            "-an",
            "-sn",
            "-dn",
            "-f",
            "null",
            null_sink,
        ])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd.spawn()?;
    let stderr_pipe = child.stderr.take();
    let stderr_task = tokio::spawn(async move {
        let mut collected = String::new();
        if let Some(mut pipe) = stderr_pipe {
            let mut buf = [0_u8; 2048];
            while let Ok(read_len) = pipe.read(&mut buf).await {
                if read_len == 0 {
                    break;
                }
                let chunk = String::from_utf8_lossy(&buf[..read_len]);
                collected.push_str(&chunk);
                if collected.len() > 16_384 {
                    let drop_at = collected.len() - 16_384;
                    if let Some(idx) = collected
                        .char_indices()
                        .find(|(i, _)| *i >= drop_at)
                        .map(|(i, _)| i)
                    {
                        collected.drain(..idx);
                    }
                }
            }
        }
        collected
    });

    let status = tokio::select! {
        res = child.wait() => res?,
        _ = wait_for_cancel(cancel_rx) => {
            kill_child_process_tree(&mut child).await;
            stderr_task.abort();
            return Err(AppError::Cancelled);
        }
    };

    let stderr = stderr_task.await.unwrap_or_default();

    if !status.success() {
        if crate::media::tools::is_os_termination_exit_status(status) {
            return Err(AppError::Cancelled);
        }
        return Err(AppError::Internal(format!(
            "FFmpeg idet-Scan fehlgeschlagen für '{}': {}",
            input.display(),
            stderr.trim()
        )));
    }

    Ok(parse_idet_output(&stderr))
}

/// Führt bei Videos unter 4K einen kurzen `idet`-Scan durch.
pub async fn detect_interlacing(
    ffmpeg_bin: &Path,
    input: &Path,
    width: i32,
    height: i32,
    duration_secs: f64,
) -> Result<IdetResult, AppError> {
    let (_tx, mut rx) = watch::channel(false);
    detect_interlacing_cancellable(ffmpeg_bin, input, width, height, duration_secs, &mut rx).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skips_4k_and_detects_resolutions() {
        assert!(is_4k_or_above(3840, 2160));
        assert!(is_4k_or_above(4096, 1716));
        assert!(!is_4k_or_above(1920, 1080));
        assert!(!is_4k_or_above(2560, 1440));
    }

    #[test]
    fn parses_progressive_and_interlaced_idet() {
        let prog_log = "[Parsed_idet_0 @ 000001] Repeated Fields: Neither: 398 Top: 1 Bottom: 1\n\
                        [Parsed_idet_0 @ 000001] Single frame detection: TFF: 2 BFF: 0 Progressive: 390 Undetermined: 8\n\
                        [Parsed_idet_0 @ 000001] Multi frame detection: TFF: 1 BFF: 0 Progressive: 396 Undetermined: 3";
        let res_prog = parse_idet_output(prog_log);
        assert!(!res_prog.interlaced);
        assert_eq!(res_prog.progressive, 396);

        let tff_log = "[Parsed_idet_0 @ 000001] Multi frame detection: TFF: 340 BFF: 2 Progressive: 45 Undetermined: 13";
        let res_tff = parse_idet_output(tff_log);
        assert!(res_tff.interlaced);
        assert_eq!(res_tff.tff, 340);

        let unclear_log = "[Parsed_idet_0 @ 000001] Multi frame detection: TFF: 6 BFF: 2 Progressive: 4 Undetermined: 388";
        let res_unclear = parse_idet_output(unclear_log);
        assert!(!res_unclear.interlaced);
    }
}
