mod auth;
mod drive_url;
mod models;
mod rclone;
mod state;

use std::path::PathBuf;

use chrono::Utc;
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_opener::OpenerExt;
use tokio::sync::oneshot;
use uuid::Uuid;

use crate::auth::{
    check_auth_state, clear_auth, ensure_valid_token, load_oauth_credentials,
    prepare_custom_oauth_login, save_oauth_credentials, sign_in_with_rclone, AuthError,
};
use crate::drive_url::sanitize_filename;
use crate::models::{AuthState, DiskSpaceCheck, DownloadJob, DriveItemInfo, JobStatus, OAuthCredentials};
use crate::rclone::{
    check_disk_space, estimate_folder_size, execute_download, inspect_drive_link, ControlSignal,
    DownloadOutcome,
};
use crate::state::AppState;

const EVENT_JOBS_UPDATED: &str = "jobs-updated";
const EVENT_AUTH_UPDATED: &str = "auth-updated";

fn emit_jobs(app: &AppHandle, state: &AppState) {
    let _ = app.emit(EVENT_JOBS_UPDATED, state.snapshot_jobs());
}

async fn emit_auth(app: &AppHandle, state: &AppState) {
    let auth_state = check_auth_state(&state.app_data_dir).await;
    let _ = app.emit(EVENT_AUTH_UPDATED, auth_state);
}

#[tauri::command]
async fn get_auth_state(state: State<'_, AppState>) -> Result<AuthState, String> {
    Ok(check_auth_state(&state.app_data_dir).await)
}

#[tauri::command]
async fn save_oauth_config(
    app: AppHandle,
    state: State<'_, AppState>,
    client_id: String,
    client_secret: String,
) -> Result<AuthState, String> {
    save_oauth_credentials(
        &state.app_data_dir,
        &OAuthCredentials {
            client_id,
            client_secret,
        },
    )
    .map_err(|e| e.to_string())?;

    let auth_state = check_auth_state(&state.app_data_dir).await;
    let _ = app.emit(EVENT_AUTH_UPDATED, auth_state.clone());
    Ok(auth_state)
}

#[tauri::command]
async fn start_google_sign_in(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AuthState, String> {
    // Cancel any previous pending login attempt
    if let Some(prev) = state.oauth_cancel.lock().expect("oauth mutex").take() {
        let _ = prev.send(());
    }

    let (cancel_tx, cancel_rx) = oneshot::channel();
    *state.oauth_cancel.lock().expect("oauth mutex") = Some(cancel_tx);

    let result = if let Some(creds) = load_oauth_credentials(&state.app_data_dir) {
        let (auth_url, pending_flow) = prepare_custom_oauth_login(&state.app_data_dir, creds)
            .await
            .map_err(|e| e.to_string())?;
        app.opener()
            .open_url(&auth_url, None::<&str>)
            .map_err(|e| format!("Could not open your web browser for Google sign-in: {e}"))?;
        pending_flow.complete(cancel_rx).await
    } else {
        let app_for_open = app.clone();
        sign_in_with_rclone(&state.app_data_dir, cancel_rx, move |url| {
            app_for_open
                .opener()
                .open_url(url, None::<&str>)
                .map_err(|e| format!("Could not open your web browser for Google sign-in: {e}"))
        })
        .await
    };

    let _ = state.oauth_cancel.lock().expect("oauth mutex").take();

    match result {
        Ok(auth_state) => {
            let _ = app.emit(EVENT_AUTH_UPDATED, auth_state.clone());
            Ok(auth_state)
        }
        Err(err) => Err(err.to_string()),
    }
}

#[tauri::command]
fn cancel_google_sign_in(state: State<'_, AppState>) {
    if let Some(tx) = state.oauth_cancel.lock().expect("oauth mutex").take() {
        let _ = tx.send(());
    }
}

#[tauri::command]
async fn sign_out(app: AppHandle, state: State<'_, AppState>) -> Result<AuthState, String> {
    state.pause_all_active();
    clear_auth(&state.app_data_dir);
    let auth_state = check_auth_state(&state.app_data_dir).await;
    let _ = app.emit(EVENT_AUTH_UPDATED, auth_state.clone());
    Ok(auth_state)
}

#[tauri::command]
async fn inspect_drive_url(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
) -> Result<DriveItemInfo, String> {
    let token = match ensure_valid_token(&state.app_data_dir).await {
        Ok(t) => t,
        Err(AuthError::Expired) => {
            emit_auth(&app, &state).await;
            return Err("AUTH_EXPIRED".to_string());
        }
        Err(e) => return Err(e.to_string()),
    };

    match inspect_drive_link(&state.app_data_dir, &token.access_token, &url).await {
        Ok(info) => Ok(info),
        Err(AuthError::Expired) => {
            emit_auth(&app, &state).await;
            Err("AUTH_EXPIRED".to_string())
        }
        Err(e) => Err(e.to_string()),
    }
}

#[tauri::command]
fn check_destination_space(
    destination_dir: String,
    required_bytes: u64,
) -> Result<DiskSpaceCheck, String> {
    check_disk_space(&PathBuf::from(destination_dir), required_bytes)
}

#[tauri::command]
fn get_jobs(state: State<'_, AppState>) -> Vec<DownloadJob> {
    state.snapshot_jobs()
}

#[tauri::command]
async fn start_download(
    app: AppHandle,
    state: State<'_, AppState>,
    url: String,
    destination_dir: String,
    create_subfolder: bool,
    item: DriveItemInfo,
) -> Result<DownloadJob, String> {
    // Verify token is valid before starting
    if let Err(err) = ensure_valid_token(&state.app_data_dir).await {
        if matches!(err, AuthError::Expired) {
            emit_auth(&app, &state).await;
            return Err("AUTH_EXPIRED".to_string());
        }
        return Err(err.to_string());
    }

    let dest_base = PathBuf::from(&destination_dir);
    let safe_name = sanitize_filename(&item.name);
    let final_path = if item.is_folder {
        if create_subfolder {
            dest_base.join(&safe_name)
        } else {
            dest_base.clone()
        }
    } else {
        dest_base.join(&safe_name)
    };

    let now = Utc::now().to_rfc3339();
    let job = DownloadJob {
        id: Uuid::new_v4().to_string(),
        url,
        drive_id: item.id,
        resource_key: item.resource_key,
        item_name: item.name,
        is_folder: item.is_folder,
        destination_dir,
        final_path: final_path.to_string_lossy().to_string(),
        create_subfolder,
        status: JobStatus::Preparing,
        total_bytes: item.size_bytes.unwrap_or(0),
        total_files: item.file_count.unwrap_or(0),
        bytes_transferred: 0,
        files_transferred: 0,
        speed_bps: 0.0,
        eta_seconds: None,
        transferring: Vec::new(),
        error_message: None,
        failed_count: 0,
        created_at: now.clone(),
        updated_at: now,
    };

    {
        let mut jobs = state.jobs.lock().expect("jobs mutex");
        jobs.insert(0, job.clone());
    }
    state.persist_jobs();
    emit_jobs(&app, &state);

    spawn_job_worker(app, job.id.clone());
    Ok(job)
}

#[tauri::command]
fn pause_download(app: AppHandle, state: State<'_, AppState>, job_id: String) {
    if let Some(tx) = state
        .active_controls
        .lock()
        .expect("controls mutex")
        .remove(&job_id)
    {
        let _ = tx.send(ControlSignal::Pause);
    } else {
        state.update_job(&job_id, |j| {
            if matches!(j.status, JobStatus::Preparing | JobStatus::Downloading) {
                j.status = JobStatus::Paused;
                j.speed_bps = 0.0;
                j.eta_seconds = None;
                j.transferring.clear();
            }
        });
        emit_jobs(&app, &state);
    }
}

#[tauri::command]
async fn resume_download(
    app: AppHandle,
    state: State<'_, AppState>,
    job_id: String,
) -> Result<(), String> {
    if let Err(err) = ensure_valid_token(&state.app_data_dir).await {
        if matches!(err, AuthError::Expired) {
            emit_auth(&app, &state).await;
            return Err("AUTH_EXPIRED".to_string());
        }
        return Err(err.to_string());
    }

    let exists = state
        .update_job(&job_id, |j| {
            j.status = JobStatus::Preparing;
            j.error_message = None;
            j.failed_count = 0;
            j.speed_bps = 0.0;
            j.eta_seconds = None;
            j.transferring.clear();
        })
        .is_some();

    if !exists {
        return Err("Download job not found.".to_string());
    }

    emit_jobs(&app, &state);
    spawn_job_worker(app, job_id);
    Ok(())
}

#[tauri::command]
fn cancel_download(app: AppHandle, state: State<'_, AppState>, job_id: String) {
    if let Some(tx) = state
        .active_controls
        .lock()
        .expect("controls mutex")
        .remove(&job_id)
    {
        let _ = tx.send(ControlSignal::Cancel);
    } else {
        state.update_job(&job_id, |j| {
            j.status = JobStatus::Cancelled;
            j.speed_bps = 0.0;
            j.eta_seconds = None;
            j.transferring.clear();
        });
        emit_jobs(&app, &state);
    }
}

#[tauri::command]
fn remove_job(app: AppHandle, state: State<'_, AppState>, job_id: String) {
    if let Some(tx) = state
        .active_controls
        .lock()
        .expect("controls mutex")
        .remove(&job_id)
    {
        let _ = tx.send(ControlSignal::Cancel);
    }
    {
        let mut jobs = state.jobs.lock().expect("jobs mutex");
        jobs.retain(|j| j.id != job_id);
    }
    state.persist_jobs();
    emit_jobs(&app, &state);
}

#[tauri::command]
fn pause_all_downloads(app: AppHandle, state: State<'_, AppState>) {
    state.pause_all_active();
    emit_jobs(&app, &state);
}

#[tauri::command]
fn open_folder(app: AppHandle, path: String) -> Result<(), String> {
    let target = PathBuf::from(&path);
    let open_target = if target.is_file() {
        target.parent().unwrap_or(&target).to_path_buf()
    } else {
        target
    };
    app.opener()
        .open_path(open_target.to_string_lossy().to_string(), None::<&str>)
        .map_err(|e| format!("Could not open folder: {e}"))
}

fn spawn_job_worker(app: AppHandle, job_id: String) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();

        let Some(job_snapshot) = state
            .snapshot_jobs()
            .into_iter()
            .find(|j| j.id == job_id)
        else {
            return;
        };

        // Refresh OAuth token right before launching rclone
        if let Err(err) = ensure_valid_token(&state.app_data_dir).await {
            if matches!(err, AuthError::Expired) {
                state.update_job(&job_id, |j| {
                    j.status = JobStatus::AuthExpired;
                    j.error_message = Some("Sign-in expired. Reconnect to resume.".to_string());
                });
                emit_jobs(&app, &state);
                emit_auth(&app, &state).await;
            } else {
                state.update_job(&job_id, |j| {
                    j.status = JobStatus::Failed;
                    j.error_message = Some(err.to_string());
                });
                emit_jobs(&app, &state);
            }
            return;
        }

        // For folders without a known total size yet, run `rclone size` to get accurate totals
        // and check disk space before transferring gigabytes.
        let mut known_total_bytes = job_snapshot.total_bytes;
        let mut known_total_files = job_snapshot.total_files;

        if job_snapshot.is_folder && known_total_bytes == 0 {
            match estimate_folder_size(
                &state.app_data_dir,
                &job_snapshot.drive_id,
                job_snapshot.resource_key.as_deref(),
            )
            .await
            {
                Ok((count, bytes)) => {
                    known_total_files = count;
                    known_total_bytes = bytes;
                    state.update_job(&job_id, |j| {
                        j.total_files = count;
                        j.total_bytes = bytes;
                    });
                    emit_jobs(&app, &state);
                }
                Err(AuthError::Expired) => {
                    state.update_job(&job_id, |j| {
                        j.status = JobStatus::AuthExpired;
                        j.error_message = Some("Sign-in expired. Reconnect to resume.".to_string());
                    });
                    emit_jobs(&app, &state);
                    emit_auth(&app, &state).await;
                    return;
                }
                Err(_) => {
                    // Non-fatal: rclone copy will still discover size dynamically
                }
            }
        }

        // Check available free disk space on initial start (skip strict block if resuming partial files)
        if known_total_bytes > 0 && job_snapshot.bytes_transferred == 0 {
            let dest_path = PathBuf::from(&job_snapshot.destination_dir);
            if let Ok(space) = check_disk_space(&dest_path, known_total_bytes) {
                if !space.is_sufficient {
                    state.update_job(&job_id, |j| {
                        j.status = JobStatus::Failed;
                        j.error_message = Some(format!(
                            "Not enough free space in the selected drive. Need {}, but only {} is available. Free up space or pick another drive.",
                            format_bytes(space.required_bytes),
                            format_bytes(space.available_bytes)
                        ));
                    });
                    emit_jobs(&app, &state);
                    return;
                }
            }
        }

        let (control_tx, control_rx) = oneshot::channel();
        {
            let mut controls = state.active_controls.lock().expect("controls mutex");
            controls.insert(job_id.clone(), control_tx);
        }

        state.update_job(&job_id, |j| {
            j.status = JobStatus::Downloading;
            j.error_message = None;
        });
        emit_jobs(&app, &state);

        let app_for_progress = app.clone();
        let job_id_for_progress = job_id.clone();

        let outcome = execute_download(
            &state.app_data_dir,
            &job_snapshot.drive_id,
            job_snapshot.resource_key.as_deref(),
            job_snapshot.is_folder,
            &PathBuf::from(&job_snapshot.final_path),
            control_rx,
            move |stats| {
                let st = app_for_progress.state::<AppState>();
                st.update_job(&job_id_for_progress, |j| {
                    // Keep overall total accurate even across resumes (where rclone only counts
                    // remaining bytes to transfer in this run).
                    let effective_total_bytes = known_total_bytes.max(stats.total_bytes).max(j.total_bytes);
                    let already_done_bytes = if effective_total_bytes > stats.total_bytes && stats.total_bytes > 0 {
                        effective_total_bytes.saturating_sub(stats.total_bytes)
                    } else {
                        0
                    };
                    let overall_bytes = (already_done_bytes + stats.bytes).min(effective_total_bytes.max(stats.bytes));

                    let effective_total_files = known_total_files.max(stats.total_transfers).max(j.total_files);
                    let already_done_files = if effective_total_files > stats.total_transfers && stats.total_transfers > 0 {
                        effective_total_files.saturating_sub(stats.total_transfers)
                    } else {
                        0
                    };
                    let overall_files = (already_done_files + stats.transfers).min(effective_total_files.max(stats.transfers));

                    j.total_bytes = effective_total_bytes;
                    j.total_files = effective_total_files;
                    j.bytes_transferred = overall_bytes;
                    j.files_transferred = overall_files;
                    j.speed_bps = stats.speed;
                    j.eta_seconds = stats.eta;
                    j.failed_count = stats.errors;
                    j.transferring = stats.transferring;
                });
                emit_jobs(&app_for_progress, &st);
            },
        )
        .await;

        state
            .active_controls
            .lock()
            .expect("controls mutex")
            .remove(&job_id);

        match outcome {
            DownloadOutcome::Completed {
                bytes_transferred,
                files_transferred,
            } => {
                state.update_job(&job_id, |j| {
                    j.status = JobStatus::Completed;
                    let final_total_bytes = j.total_bytes.max(bytes_transferred);
                    let final_total_files = j.total_files.max(files_transferred).max(1);
                    j.total_bytes = final_total_bytes;
                    j.bytes_transferred = final_total_bytes;
                    j.total_files = final_total_files;
                    j.files_transferred = final_total_files;
                    j.speed_bps = 0.0;
                    j.eta_seconds = Some(0.0);
                    j.transferring.clear();
                    j.error_message = None;
                    j.failed_count = 0;
                });
                emit_jobs(&app, &state);
            }
            DownloadOutcome::Paused => {
                state.update_job(&job_id, |j| {
                    j.status = JobStatus::Paused;
                    j.speed_bps = 0.0;
                    j.eta_seconds = None;
                    j.transferring.clear();
                });
                emit_jobs(&app, &state);
            }
            DownloadOutcome::Cancelled => {
                state.update_job(&job_id, |j| {
                    j.status = JobStatus::Cancelled;
                    j.speed_bps = 0.0;
                    j.eta_seconds = None;
                    j.transferring.clear();
                });
                emit_jobs(&app, &state);
            }
            DownloadOutcome::AuthExpired => {
                state.update_job(&job_id, |j| {
                    j.status = JobStatus::AuthExpired;
                    j.speed_bps = 0.0;
                    j.eta_seconds = None;
                    j.transferring.clear();
                    j.error_message = Some("Sign-in expired. Reconnect to resume.".to_string());
                });
                emit_jobs(&app, &state);
                emit_auth(&app, &state).await;
            }
            DownloadOutcome::Failed {
                message,
                failed_count,
            } => {
                state.update_job(&job_id, |j| {
                    j.status = JobStatus::Failed;
                    j.speed_bps = 0.0;
                    j.eta_seconds = None;
                    j.transferring.clear();
                    j.failed_count = failed_count;
                    j.error_message = Some(message);
                });
                emit_jobs(&app, &state);
            }
        }
    });
}

fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{size:.1} {}", UNITS[unit])
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let app_data_dir = app
                .path()
                .app_data_dir()
                .expect("failed to resolve app data directory");
            app.manage(AppState::new(app_data_dir));
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { .. } = event {
                let state = window.state::<AppState>();
                state.pause_all_active();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_auth_state,
            save_oauth_config,
            start_google_sign_in,
            cancel_google_sign_in,
            sign_out,
            inspect_drive_url,
            check_destination_space,
            get_jobs,
            start_download,
            pause_download,
            pause_all_downloads,
            resume_download,
            cancel_download,
            remove_job,
            open_folder,
        ])
        .run(tauri::generate_context!())
        .expect("error while running DrivePull");
}
