use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::oneshot;

use crate::auth::{mark_token_expired, rclone_config_path, AuthError};
use crate::drive_url::{parse_drive_url, sanitize_filename};
use crate::models::{DiskSpaceCheck, DriveItemInfo, TransferringFile};

const FOLDER_MIME: &str = "application/vnd.google-apps.folder";
const SHORTCUT_MIME: &str = "application/vnd.google-apps.shortcut";

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone)]
pub enum ControlSignal {
    Pause,
    Requeue,
    Cancel,
}

#[derive(Debug, Clone)]
pub struct RcloneStatsUpdate {
    pub bytes: u64,
    pub total_bytes: u64,
    pub transfers: u64,
    pub total_transfers: u64,
    pub speed: f64,
    pub eta: Option<f64>,
    pub errors: u64,
    pub transferring: Vec<TransferringFile>,
}

#[derive(Debug)]
pub enum DownloadOutcome {
    Completed {
        bytes_transferred: u64,
        files_transferred: u64,
    },
    Paused,
    Requeued,
    Cancelled,
    AuthExpired,
    Failed {
        message: String,
        failed_count: u64,
    },
}

#[derive(Debug, Deserialize)]
struct DriveApiFile {
    id: String,
    name: String,
    #[serde(rename = "mimeType")]
    mime_type: String,
    size: Option<String>,
    #[serde(rename = "shortcutDetails")]
    shortcut_details: Option<ShortcutDetails>,
}

#[derive(Debug, Deserialize)]
struct ShortcutDetails {
    #[serde(rename = "targetId")]
    target_id: Option<String>,
    #[serde(rename = "targetResourceKey")]
    target_resource_key: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RcloneSizeOutput {
    count: u64,
    bytes: u64,
}

#[derive(Debug, Deserialize)]
struct RcloneJsonLog {
    level: Option<String>,
    msg: Option<String>,
    stats: Option<RcloneStatsJson>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RcloneStatsJson {
    #[serde(default)]
    bytes: u64,
    #[serde(default)]
    total_bytes: u64,
    #[serde(default)]
    transfers: u64,
    #[serde(default)]
    total_transfers: u64,
    #[serde(default)]
    speed: f64,
    eta: Option<f64>,
    #[serde(default)]
    errors: u64,
    #[serde(default)]
    transferring: Vec<RcloneTransferringJson>,
}

#[derive(Debug, Deserialize)]
struct RcloneTransferringJson {
    #[serde(default)]
    name: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    bytes: u64,
    #[serde(default)]
    percentage: f64,
    #[serde(rename = "speedAvg", default)]
    speed_avg: f64,
    eta: Option<f64>,
}

/// Locates the bundled rclone binary (sidecar in Tauri bundle or dev binaries folder).
pub fn resolve_rclone_binary() -> Result<PathBuf, String> {
    let exe_name = if cfg!(windows) { "rclone.exe" } else { "rclone" };

    let mut candidates: Vec<PathBuf> = Vec::new();

    if let Ok(current_exe) = std::env::current_exe() {
        if let Some(exe_dir) = current_exe.parent() {
            // Standard Tauri bundled externalBin placement
            candidates.push(exe_dir.join(exe_name));

            // Target-triple named sidecar (some dev/bundle setups)
            #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
            candidates.push(exe_dir.join("rclone-x86_64-pc-windows-msvc.exe"));
            #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
            candidates.push(exe_dir.join("rclone-x86_64-unknown-linux-gnu"));
            #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
            candidates.push(exe_dir.join("rclone-aarch64-apple-darwin"));
            #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
            candidates.push(exe_dir.join("rclone-x86_64-apple-darwin"));

            // Dev mode fallback: target/debug -> src-tauri/binaries/
            if let Some(target_dir) = exe_dir.parent().and_then(|p| p.parent()) {
                let bin_dir = target_dir.join("binaries");
                #[cfg(all(target_os = "windows", target_arch = "x86_64"))]
                candidates.push(bin_dir.join("rclone-x86_64-pc-windows-msvc.exe"));
                #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
                candidates.push(bin_dir.join("rclone-x86_64-unknown-linux-gnu"));
                #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
                candidates.push(bin_dir.join("rclone-aarch64-apple-darwin"));
                #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
                candidates.push(bin_dir.join("rclone-x86_64-apple-darwin"));
            }
        }
    }

    for candidate in candidates {
        if candidate.is_file() {
            return Ok(candidate);
        }
    }

    // Final fallback: system PATH
    if let Ok(path_env) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_env) {
            let p = dir.join(exe_name);
            if p.is_file() {
                return Ok(p);
            }
        }
    }

    Err(
        "The download engine (rclone) could not be found. Please reinstall DrivePull or run `npm run fetch-rclone` in development."
            .to_string(),
    )
}

fn new_rclone_command(rclone_bin: &Path) -> Command {
    let mut cmd = Command::new(rclone_bin);
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd.stdin(Stdio::null());
    cmd
}

/// Fetches Drive item metadata using the user's OAuth token, automatically resolving shortcuts.
pub async fn inspect_drive_link(
    app_data_dir: &Path,
    access_token: &str,
    raw_url: &str,
) -> Result<DriveItemInfo, AuthError> {
    let parsed = parse_drive_url(raw_url).map_err(AuthError::Message)?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| AuthError::Message(format!("HTTP client error: {e}")))?;

    let mut current_id = parsed.id.clone();
    let mut current_rk = parsed.resource_key.clone();

    // Resolve up to 3 levels of Drive shortcuts
    let mut file_meta = None;
    for _ in 0..3 {
        let meta = fetch_drive_metadata(&client, access_token, &current_id, current_rk.as_deref())
            .await
            .map_err(|err| {
                if matches!(err, AuthError::Expired) {
                    mark_token_expired(app_data_dir);
                }
                err
            })?;

        if meta.mime_type == SHORTCUT_MIME {
            if let Some(ref sc) = meta.shortcut_details {
                if let Some(ref target_id) = sc.target_id {
                    current_id = target_id.clone();
                    if sc.target_resource_key.is_some() {
                        current_rk = sc.target_resource_key.clone();
                    }
                    continue;
                }
            }
        }

        file_meta = Some(meta);
        break;
    }

    let meta = file_meta.ok_or_else(|| {
        AuthError::Message("Could not follow that Google Drive shortcut.".to_string())
    })?;

    let is_folder = meta.mime_type == FOLDER_MIME;
    let size_bytes = if is_folder {
        None
    } else {
        meta.size.as_deref().and_then(|s| s.parse::<u64>().ok())
    };
    let file_count = if is_folder { None } else { Some(1) };

    Ok(DriveItemInfo {
        id: meta.id,
        sanitized_name: sanitize_filename(&meta.name),
        name: meta.name,
        is_folder,
        mime_type: meta.mime_type,
        size_bytes,
        file_count,
        resource_key: current_rk,
    })
}

async fn fetch_drive_metadata(
    client: &reqwest::Client,
    access_token: &str,
    file_id: &str,
    resource_key: Option<&str>,
) -> Result<DriveApiFile, AuthError> {
    let url = format!(
        "https://www.googleapis.com/drive/v3/files/{file_id}?fields=id,name,mimeType,size,shortcutDetails&supportsAllDrives=true"
    );

    let mut req = client.get(&url).bearer_auth(access_token);
    if let Some(rk) = resource_key {
        req = req.header("X-Goog-Drive-Resource-Keys", format!("{file_id}/{rk}"));
    }

    let resp = req.send().await.map_err(|e| {
        AuthError::Message(format!(
            "Could not connect to Google Drive. Check your internet connection ({e})."
        ))
    })?;

    let status = resp.status();
    if status.as_u16() == 401 {
        return Err(AuthError::Expired);
    }
    if status.as_u16() == 403 || status.as_u16() == 404 {
        let body = resp.text().await.unwrap_or_default();
        let lower = body.to_ascii_lowercase();
        if lower.contains("insufficient") || lower.contains("access_token_scope") {
            return Err(AuthError::Message(
                "Google Drive access wasn't granted. Click Sign out, sign in again, and check the Google Drive permission box."
                    .to_string(),
            ));
        }
        return Err(AuthError::Message(
            "Couldn't access this link. Make sure it's shared with your account or set to 'Anyone with the link'."
                .to_string(),
        ));
    }
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        return Err(AuthError::Message(format!(
            "Google Drive returned an error (HTTP {status}): {body}"
        )));
    }

    resp.json::<DriveApiFile>()
        .await
        .map_err(|e| AuthError::Message(format!("Unexpected metadata from Google Drive: {e}")))
}

/// Estimates folder size & file count using `rclone size --json`.
pub async fn estimate_folder_size(
    app_data_dir: &Path,
    folder_id: &str,
    resource_key: Option<&str>,
) -> Result<(u64, u64), AuthError> {
    let rclone_bin = resolve_rclone_binary().map_err(AuthError::Message)?;
    let conf_path = rclone_config_path(app_data_dir);

    let mut cmd = new_rclone_command(&rclone_bin);
    cmd.args(["size", "gdrive:", "--json", "--config"])
        .arg(&conf_path)
        .args(["--drive-root-folder-id", folder_id])
        .args(["--retries", "3", "--low-level-retries", "5"]);

    if let Some(rk) = resource_key {
        cmd.args(["--drive-resource-key", rk]);
    }

    let output = tokio::time::timeout(Duration::from_secs(90), cmd.output())
        .await
        .map_err(|_| {
            AuthError::Message("Checking folder size took too long — starting download directly.".to_string())
        })?
        .map_err(|e| AuthError::Message(format!("Failed to launch rclone: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        if is_auth_expired_text(&stderr) {
            mark_token_expired(app_data_dir);
            return Err(AuthError::Expired);
        }
        return Err(AuthError::Message(format!(
            "Could not calculate folder size: {}",
            stderr.trim()
        )));
    }

    let parsed: RcloneSizeOutput = serde_json::from_slice(&output.stdout).map_err(|e| {
        AuthError::Message(format!("Could not read folder size output: {e}"))
    })?;

    Ok((parsed.count, parsed.bytes))
}

/// Checks available free disk space on the target drive/mount point.
pub fn check_disk_space(destination_dir: &Path, required_bytes: u64) -> Result<DiskSpaceCheck, String> {
    let mut probe = destination_dir.to_path_buf();
    while !probe.exists() {
        match probe.parent() {
            Some(parent) if parent != probe => probe = parent.to_path_buf(),
            _ => break,
        }
    }

    let available_bytes = fs2::available_space(&probe)
        .map_err(|e| format!("Could not check free disk space on {}: {e}", probe.display()))?;

    Ok(DiskSpaceCheck {
        available_bytes,
        required_bytes,
        is_sufficient: required_bytes == 0 || available_bytes >= required_bytes,
    })
}

/// Runs the robust rclone download with live JSON progress callbacks, sleep prevention,
/// and instant pause/cancel control.
pub async fn execute_download<F>(
    app_data_dir: &Path,
    drive_id: &str,
    resource_key: Option<&str>,
    is_folder: bool,
    final_path: &Path,
    mut control_rx: oneshot::Receiver<ControlSignal>,
    mut on_progress: F,
) -> DownloadOutcome
where
    F: FnMut(RcloneStatsUpdate) + Send,
{
    let rclone_bin = match resolve_rclone_binary() {
        Ok(b) => b,
        Err(e) => {
            return DownloadOutcome::Failed {
                message: e,
                failed_count: 1,
            }
        }
    };
    let conf_path = rclone_config_path(app_data_dir);

    // Ensure target directory exists before launching rclone
    let dir_to_create = if is_folder {
        final_path
    } else {
        final_path.parent().unwrap_or(final_path)
    };
    if let Err(e) = std::fs::create_dir_all(dir_to_create) {
        return DownloadOutcome::Failed {
            message: format!(
                "Could not create save folder ({}): {e}",
                dir_to_create.display()
            ),
            failed_count: 1,
        };
    }

    // Prevent Windows/macOS/Linux from going to sleep while downloading (screen can still dim)
    let _awake_guard = keepawake::Builder::default()
        .display(false)
        .idle(true)
        .sleep(true)
        .reason("DrivePull is downloading files from Google Drive")
        .app_name("DrivePull")
        .create()
        .ok();

    let mut cmd = new_rclone_command(&rclone_bin);
    if is_folder {
        cmd.arg("copy")
            .arg("gdrive:")
            .arg(final_path)
            .arg("--config")
            .arg(&conf_path)
            .args(["--drive-root-folder-id", drive_id])
            .arg("--drive-acknowledge-abuse")
            .args(["--drive-export-formats", "docx,xlsx,pptx,pdf"])
            .args(["--transfers", "4"])
            .args(["--checkers", "8"])
            .args(["--multi-thread-streams", "4"])
            .args(["--retries", "10"])
            .args(["--low-level-retries", "20"])
            .args(["--retries-sleep", "5s"])
            .args(["--timeout", "2m"])
            .args(["--contimeout", "30s"])
            .args(["--partial-suffix", ".drivepull-part"])
            .arg("--use-json-log")
            .args(["--stats", "1s"])
            .args(["--stats-log-level", "NOTICE"]);
    } else {
        cmd.args(["backend", "copyid", "gdrive:", drive_id])
            .arg(final_path)
            .arg("--config")
            .arg(&conf_path)
            .arg("--drive-acknowledge-abuse")
            .args(["--multi-thread-streams", "4"])
            .args(["--retries", "10"])
            .args(["--low-level-retries", "20"])
            .args(["--retries-sleep", "5s"])
            .args(["--timeout", "2m"])
            .args(["--contimeout", "30s"])
            .args(["--partial-suffix", ".drivepull-part"])
            .arg("--use-json-log")
            .args(["--stats", "1s"])
            .args(["--stats-log-level", "NOTICE"]);
    }

    if let Some(rk) = resource_key {
        cmd.args(["--drive-resource-key", rk]);
    }

    cmd.stdout(Stdio::null()).stderr(Stdio::piped());

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            return DownloadOutcome::Failed {
                message: format!("Could not start the download engine: {e}"),
                failed_count: 1,
            }
        }
    };

    let stderr = match child.stderr.take() {
        Some(s) => s,
        None => {
            let _ = child.kill().await;
            return DownloadOutcome::Failed {
                message: "Could not read progress stream from rclone.".to_string(),
                failed_count: 1,
            };
        }
    };

    let mut lines = BufReader::new(stderr).lines();
    let mut last_bytes: u64 = 0;
    let mut last_transfers: u64 = 0;
    let mut last_errors: u64 = 0;
    let mut last_error_msg: Option<String> = None;
    let mut saw_auth_expired = false;
    let mut stop_signal: Option<ControlSignal> = None;

    loop {
        tokio::select! {
            sig = &mut control_rx, if stop_signal.is_none() => {
                if let Ok(signal) = sig {
                    stop_signal = Some(signal);
                    let _ = child.kill().await;
                    break;
                }
            }
            line_res = lines.next_line() => {
                match line_res {
                    Ok(Some(line)) => {
                        if let Some(update) = parse_rclone_stats_line(&line) {
                            last_bytes = update.bytes;
                            last_transfers = update.transfers;
                            last_errors = update.errors;
                            on_progress(update);
                        } else if let Some(err_msg) = extract_rclone_error_line(&line) {
                            if is_auth_expired_text(&err_msg) {
                                saw_auth_expired = true;
                            }
                            last_error_msg = Some(err_msg);
                        } else if is_auth_expired_text(&line) {
                            saw_auth_expired = true;
                        }
                    }
                    Ok(None) => break,
                    Err(_) => break,
                }
            }
        }
    }

    let exit_status = child.wait().await;

    if let Some(sig) = stop_signal {
        return match sig {
            ControlSignal::Pause => DownloadOutcome::Paused,
            ControlSignal::Requeue => DownloadOutcome::Requeued,
            ControlSignal::Cancel => DownloadOutcome::Cancelled,
        };
    }

    if saw_auth_expired {
        mark_token_expired(app_data_dir);
        return DownloadOutcome::AuthExpired;
    }

    match exit_status {
        Ok(status) if status.success() => DownloadOutcome::Completed {
            bytes_transferred: last_bytes,
            files_transferred: last_transfers,
        },
        Ok(_) => {
            let msg = last_error_msg
                .map(|m| humanize_rclone_error(&m))
                .unwrap_or_else(|| {
                    "Some files couldn't be downloaded. Click Retry to download only the remaining files."
                        .to_string()
                });
            DownloadOutcome::Failed {
                message: msg,
                failed_count: last_errors.max(1),
            }
        }
        Err(e) => DownloadOutcome::Failed {
            message: format!("Download interrupted unexpectedly: {e}"),
            failed_count: last_errors.max(1),
        },
    }
}

pub fn parse_rclone_stats_line(line: &str) -> Option<RcloneStatsUpdate> {
    let log: RcloneJsonLog = serde_json::from_str(line).ok()?;
    let stats = log.stats?;

    let transferring = stats
        .transferring
        .into_iter()
        .map(|t| TransferringFile {
            name: t.name,
            size: t.size,
            bytes: t.bytes,
            percentage: t.percentage,
            speed: t.speed_avg,
            eta: t.eta,
        })
        .collect();

    Some(RcloneStatsUpdate {
        bytes: stats.bytes,
        total_bytes: stats.total_bytes,
        transfers: stats.transfers,
        total_transfers: stats.total_transfers,
        speed: stats.speed,
        eta: stats.eta,
        errors: stats.errors,
        transferring,
    })
}

pub fn extract_rclone_error_line(line: &str) -> Option<String> {
    let log: RcloneJsonLog = serde_json::from_str(line).ok()?;
    let level = log.level.as_deref().unwrap_or("");
    if level.eq_ignore_ascii_case("error") || level.eq_ignore_ascii_case("critical") {
        return log.msg;
    }
    None
}

pub fn is_auth_expired_text(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    lower.contains("invalid_grant")
        || lower.contains("token has been expired or revoked")
        || lower.contains("token expired")
        || lower.contains("oauth2: cannot fetch token")
        || lower.contains("error 401")
        || lower.contains("invalid credentials")
}

fn humanize_rclone_error(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if lower.contains("no space left") || lower.contains("there is not enough space on the disk") {
        return "Your disk ran out of free space. Free up space or choose a different drive, then click Retry."
            .to_string();
    }
    if lower.contains("downloadquotaexceeded") || lower.contains("download quota") {
        return "Google Drive temporarily limited downloads for one or more files. Wait a little while and click Retry."
            .to_string();
    }
    if lower.contains("not found") || lower.contains("404") {
        return "Could not find this folder or file on Google Drive. Check that the link is still shared."
            .to_string();
    }
    if lower.contains("dial tcp") || lower.contains("no such host") || lower.contains("connection reset") {
        return "Lost internet connection while downloading. Reconnect to the internet and click Resume — completed files will not be re-downloaded."
            .to_string();
    }
    raw.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rclone_json_stats_line() {
        let sample = r#"{"level":"notice","msg":"Transferred: 500 MiB / 1 GiB","stats":{"bytes":524288000,"totalBytes":1073741824,"transfers":3,"totalTransfers":10,"speed":12500000.5,"eta":44,"errors":0,"transferring":[{"name":"CamA/CLIP001.MP4","size":200000000,"bytes":100000000,"percentage":50,"speedAvg":10000000,"eta":10}]},"time":"2026-12-12T12:00:00Z"}"#;
        let parsed = parse_rclone_stats_line(sample).expect("should parse stats");
        assert_eq!(parsed.bytes, 524_288_000);
        assert_eq!(parsed.total_bytes, 1_073_741_824);
        assert_eq!(parsed.transfers, 3);
        assert_eq!(parsed.total_transfers, 10);
        assert_eq!(parsed.transferring.len(), 1);
        assert_eq!(parsed.transferring[0].name, "CamA/CLIP001.MP4");
        assert_eq!(parsed.transferring[0].percentage, 50.0);
    }

    #[test]
    fn detects_auth_expiry_errors() {
        assert!(is_auth_expired_text(
            "Failed to create file system: couldn't fetch token: oauth2: cannot fetch token: 400 Bad Request Response: {\"error\":\"invalid_grant\"}"
        ));
        assert!(!is_auth_expired_text("Transferred 5 files cleanly"));
    }
}
