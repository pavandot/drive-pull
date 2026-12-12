use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tokio::sync::oneshot;

const PROGRESS_PERSIST_INTERVAL: Duration = Duration::from_secs(10);

use crate::models::{
    DownloadJob, JobStatus, ResumeJobAction, ResumeJobResult, StartDownloadAction,
    StartDownloadResult,
};
use crate::rclone::ControlSignal;

pub struct RegisterDownloadOutcome {
    pub result: StartDownloadResult,
    pub should_spawn: bool,
    pub is_resume: bool,
    pub re_estimate_size: bool,
    pub jobs_changed: bool,
}

pub struct PrepareResumeOutcome {
    pub result: ResumeJobResult,
    pub should_spawn: bool,
    pub is_resume: bool,
    pub re_estimate_size: bool,
    pub jobs_changed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PromotedJob {
    pub job_id: String,
    pub is_resume: bool,
    pub re_estimate_size: bool,
}

pub fn is_active_status(status: &JobStatus) -> bool {
    matches!(status, JobStatus::Preparing | JobStatus::Downloading)
}

pub fn is_active_or_queued(status: &JobStatus) -> bool {
    matches!(
        status,
        JobStatus::Preparing | JobStatus::Downloading | JobStatus::Queued
    )
}

/// Normalizes a destination path into a canonical comparison key.
/// On Windows, paths are compared case-insensitively and with unified separators.
pub fn normalize_path_key(raw: &str) -> String {
    normalize_path_key_for_platform(raw, cfg!(windows))
}

pub fn normalize_path_key_for_platform(raw: &str, case_insensitive: bool) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }

    let is_unc = trimmed.starts_with("\\\\") || (case_insensitive && trimmed.starts_with("//"));
    let unified = trimmed.replace('\\', "/");

    let mut collapsed = String::with_capacity(unified.len());
    if is_unc {
        collapsed.push_str("//");
    }

    let rest = if is_unc {
        unified.trim_start_matches('/')
    } else {
        unified.as_str()
    };

    let mut prev_slash = false;
    for ch in rest.chars() {
        if ch == '/' {
            if !prev_slash {
                collapsed.push('/');
                prev_slash = true;
            }
        } else {
            collapsed.push(ch);
            prev_slash = false;
        }
    }

    // Strip trailing slashes unless the path is a filesystem root ("/", "//", or "C:/").
    while collapsed.ends_with('/') {
        let is_unix_root = collapsed == "/";
        let is_unc_root = collapsed == "//";
        let bytes = collapsed.as_bytes();
        let is_drive_root =
            bytes.len() == 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'/';
        if is_unix_root || is_unc_root || is_drive_root {
            break;
        }
        collapsed.pop();
    }

    if case_insensitive {
        collapsed.to_lowercase()
    } else {
        collapsed
    }
}

fn has_active_job_locked(jobs: &[DownloadJob]) -> bool {
    jobs.iter().any(|j| is_active_status(&j.status))
}

fn queue_position_locked(jobs: &[DownloadJob], job_id: &str) -> Option<usize> {
    jobs.iter()
        .filter(|j| j.status == JobStatus::Queued)
        .position(|j| j.id == job_id)
        .map(|idx| idx + 1)
}

fn insert_at_queue_back_locked(jobs: &mut Vec<DownloadJob>, job: DownloadJob) {
    let insert_idx = jobs
        .iter()
        .rposition(|j| j.status == JobStatus::Queued)
        .map(|idx| idx + 1)
        .or_else(|| {
            jobs.iter()
                .rposition(|j| is_active_status(&j.status))
                .map(|idx| idx + 1)
        })
        .unwrap_or(0);
    jobs.insert(insert_idx, job);
}

fn insert_at_queue_front_locked(jobs: &mut Vec<DownloadJob>, job: DownloadJob) {
    let insert_idx = jobs
        .iter()
        .position(|j| j.status == JobStatus::Queued)
        .or_else(|| {
            jobs.iter()
                .rposition(|j| is_active_status(&j.status))
                .map(|idx| idx + 1)
        })
        .unwrap_or(0);
    jobs.insert(insert_idx, job);
}

pub struct AppState {
    pub app_data_dir: PathBuf,
    pub jobs: Mutex<Vec<DownloadJob>>,
    pub active_controls: Mutex<HashMap<String, oneshot::Sender<ControlSignal>>>,
    pub oauth_cancel: Mutex<Option<oneshot::Sender<()>>>,
    last_persist: Mutex<Instant>,
}

impl AppState {
    pub fn new(app_data_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&app_data_dir);
        let mut jobs = load_jobs(&app_data_dir);

        // Any download that was mid-flight when the app closed or PC restarted becomes Paused
        // so the user can resume it with one click. Queued jobs remain queued in exact order.
        let mut changed = false;
        for job in &mut jobs {
            if is_active_status(&job.status) {
                job.status = JobStatus::Paused;
                job.speed_bps = 0.0;
                job.eta_seconds = None;
                job.transferring.clear();
                job.error_message = Some("Paused on exit. Click Resume.".to_string());
                changed = true;
            }
        }
        if changed {
            save_jobs(&app_data_dir, &jobs);
        }

        Self {
            app_data_dir,
            jobs: Mutex::new(jobs),
            active_controls: Mutex::new(HashMap::new()),
            oauth_cancel: Mutex::new(None),
            last_persist: Mutex::new(Instant::now()),
        }
    }

    pub fn snapshot_jobs(&self) -> Vec<DownloadJob> {
        self.jobs.lock().expect("jobs mutex").clone()
    }

    fn persist_snapshot(&self, jobs: &[DownloadJob]) {
        save_jobs(&self.app_data_dir, jobs);
        *self.last_persist.lock().expect("persist mutex") = Instant::now();
    }

    pub fn update_job<F>(&self, job_id: &str, mutator: F) -> Option<DownloadJob>
    where
        F: FnOnce(&mut DownloadJob),
    {
        let mut jobs = self.jobs.lock().expect("jobs mutex");
        let job = jobs.iter_mut().find(|j| j.id == job_id)?;
        mutator(job);
        job.updated_at = chrono::Utc::now().to_rfc3339();
        let cloned = job.clone();
        let snapshot = jobs.clone();
        drop(jobs);
        self.persist_snapshot(&snapshot);
        Some(cloned)
    }

    /// Updates live progress metrics in memory and throttles disk writes to avoid
    /// rewriting large `jobs.json` files every second while still keeping UI updates real-time.
    pub fn update_job_progress<F>(&self, job_id: &str, mutator: F) -> bool
    where
        F: FnOnce(&mut DownloadJob) -> bool,
    {
        let mut jobs = self.jobs.lock().expect("jobs mutex");
        let Some(job) = jobs.iter_mut().find(|j| j.id == job_id) else {
            return false;
        };
        if !mutator(job) {
            return false;
        }
        job.updated_at = chrono::Utc::now().to_rfc3339();

        let should_persist = {
            let last = self.last_persist.lock().expect("persist mutex");
            last.elapsed() >= PROGRESS_PERSIST_INTERVAL
        };
        let snapshot = should_persist.then(|| jobs.clone());
        drop(jobs);

        if let Some(snap) = snapshot {
            self.persist_snapshot(&snap);
        }
        true
    }

    /// Removes all finished (`Completed` and `Cancelled`) history entries without touching
    /// files on disk or affecting active, queued, paused, failed, or auth-expired jobs.
    pub fn clear_completed_jobs(&self) -> usize {
        let mut jobs = self.jobs.lock().expect("jobs mutex");
        let before = jobs.len();
        jobs.retain(|j| !matches!(j.status, JobStatus::Completed | JobStatus::Cancelled));
        let removed = before.saturating_sub(jobs.len());
        if removed > 0 {
            let snapshot = jobs.clone();
            drop(jobs);
            self.persist_snapshot(&snapshot);
        }
        removed
    }

    pub fn is_job_preparing(&self, job_id: &str) -> bool {
        let jobs = self.jobs.lock().expect("jobs mutex");
        jobs.iter()
            .find(|j| j.id == job_id)
            .map(|j| j.status == JobStatus::Preparing)
            .unwrap_or(false)
    }

    /// Atomically checks for duplicate or conflicting downloads before starting or queueing a job.
    /// Enforces single-active-download FIFO queue semantics:
    /// - Active job with same `(drive_id, final_path)` -> blocked (`AlreadyActive`).
    /// - Queued job with same `(drive_id, final_path)` -> blocked (`AlreadyQueued`).
    /// - Active or Queued job with same single-file `final_path` -> blocked (`PathConflict`).
    /// - Inactive job with same `(drive_id, final_path)` -> reused (started if idle, queued if busy).
    /// - Brand-new job -> started if idle, queued at back of queue if busy.
    pub fn register_or_reuse_download(&self, mut candidate: DownloadJob) -> RegisterDownloadOutcome {
        let target_path = normalize_path_key(&candidate.final_path);
        let mut jobs = self.jobs.lock().expect("jobs mutex");

        // 1. Block duplicate active download for the exact same Drive item & destination path.
        if let Some(active) = jobs.iter().find(|j| {
            is_active_status(&j.status)
                && j.drive_id == candidate.drive_id
                && normalize_path_key(&j.final_path) == target_path
        }) {
            return RegisterDownloadOutcome {
                result: StartDownloadResult {
                    action: StartDownloadAction::AlreadyActive,
                    job: active.clone(),
                    message: Some(format!(
                        "\"{}\" is already downloading to {}.",
                        active.item_name, active.final_path
                    )),
                },
                should_spawn: false,
                is_resume: false,
                re_estimate_size: false,
                jobs_changed: false,
            };
        }

        // 2. Block duplicate queued download for the exact same Drive item & destination path.
        if let Some(queued) = jobs.iter().find(|j| {
            j.status == JobStatus::Queued
                && j.drive_id == candidate.drive_id
                && normalize_path_key(&j.final_path) == target_path
        }) {
            let pos = queue_position_locked(&jobs, &queued.id).unwrap_or(1);
            return RegisterDownloadOutcome {
                result: StartDownloadResult {
                    action: StartDownloadAction::AlreadyQueued,
                    job: queued.clone(),
                    message: Some(format!(
                        "\"{}\" is already in the queue (#{pos}).",
                        queued.item_name
                    )),
                },
                should_spawn: false,
                is_resume: false,
                re_estimate_size: false,
                jobs_changed: false,
            };
        }

        // 3. Block single-file path conflict against any active or queued job.
        if let Some(conflict) = jobs.iter().find(|j| {
            is_active_or_queued(&j.status)
                && (!candidate.is_folder || !j.is_folder)
                && normalize_path_key(&j.final_path) == target_path
        }) {
            let state_word = if conflict.status == JobStatus::Queued {
                "queued"
            } else {
                "active"
            };
            return RegisterDownloadOutcome {
                result: StartDownloadResult {
                    action: StartDownloadAction::PathConflict,
                    job: conflict.clone(),
                    message: Some(format!(
                        "Another {state_word} download (\"{}\") is already saving to {}.",
                        conflict.item_name, conflict.final_path
                    )),
                },
                should_spawn: false,
                is_resume: false,
                re_estimate_size: false,
                jobs_changed: false,
            };
        }

        let has_active = has_active_job_locked(&jobs);

        // 4. Reuse an existing inactive job for the same Drive item & destination path.
        // Prefer an unfinished job over a completed one if legacy duplicates exist.
        let matching_idx = jobs
            .iter()
            .position(|j| {
                !is_active_or_queued(&j.status)
                    && j.status != JobStatus::Completed
                    && j.drive_id == candidate.drive_id
                    && normalize_path_key(&j.final_path) == target_path
            })
            .or_else(|| {
                jobs.iter().position(|j| {
                    j.status == JobStatus::Completed
                        && j.drive_id == candidate.drive_id
                        && normalize_path_key(&j.final_path) == target_path
                })
            });

        if let Some(idx) = matching_idx {
            let mut existing = jobs.remove(idx);
            let was_completed = existing.status == JobStatus::Completed;

            existing.url = candidate.url;
            existing.resource_key = candidate.resource_key;
            existing.item_name = candidate.item_name;
            existing.destination_dir = candidate.destination_dir;
            existing.final_path = candidate.final_path;
            existing.create_subfolder = candidate.create_subfolder;
            existing.error_message = None;
            existing.failed_count = 0;
            existing.speed_bps = 0.0;
            existing.eta_seconds = None;
            existing.transferring.clear();
            existing.updated_at = chrono::Utc::now().to_rfc3339();

            let re_estimate_size =
                existing.is_folder && (was_completed || existing.total_bytes == 0);

            if has_active {
                existing.status = JobStatus::Queued;
                existing.re_estimate_on_start = re_estimate_size;
                let id = existing.id.clone();
                let name = existing.item_name.clone();
                insert_at_queue_back_locked(&mut jobs, existing);
                let pos = queue_position_locked(&jobs, &id).unwrap_or(1);
                let cloned = jobs.iter().find(|j| j.id == id).unwrap().clone();
                let snapshot = jobs.clone();
                drop(jobs);
                save_jobs(&self.app_data_dir, &snapshot);

                let msg = if was_completed {
                    format!("Added \"{name}\" to queue (#{pos}) to check for new or missing files.")
                } else {
                    format!(
                        "Added existing download \"{name}\" to queue (#{pos}) — completed files will be skipped."
                    )
                };

                return RegisterDownloadOutcome {
                    result: StartDownloadResult {
                        action: StartDownloadAction::Queued,
                        job: cloned,
                        message: Some(msg),
                    },
                    should_spawn: false,
                    is_resume: true,
                    re_estimate_size,
                    jobs_changed: true,
                };
            }

            existing.status = JobStatus::Preparing;
            existing.re_estimate_on_start = false;
            let cloned = existing.clone();
            jobs.insert(0, existing);
            let snapshot = jobs.clone();
            drop(jobs);
            save_jobs(&self.app_data_dir, &snapshot);

            let (action, message) = if was_completed {
                (
                    StartDownloadAction::Resynced,
                    Some(format!(
                        "Checking \"{}\" for new or missing files...",
                        cloned.item_name
                    )),
                )
            } else {
                (
                    StartDownloadAction::Resumed,
                    Some(format!(
                        "Resuming existing download for \"{}\" — completed files will be skipped.",
                        cloned.item_name
                    )),
                )
            };

            return RegisterDownloadOutcome {
                result: StartDownloadResult {
                    action,
                    job: cloned,
                    message,
                },
                should_spawn: true,
                is_resume: true,
                re_estimate_size,
                jobs_changed: true,
            };
        }

        // 5. Start or queue a brand-new job.
        let re_estimate_size = candidate.is_folder && candidate.total_bytes == 0;
        if has_active {
            candidate.status = JobStatus::Queued;
            candidate.re_estimate_on_start = re_estimate_size;
            let id = candidate.id.clone();
            let name = candidate.item_name.clone();
            insert_at_queue_back_locked(&mut jobs, candidate);
            let pos = queue_position_locked(&jobs, &id).unwrap_or(1);
            let cloned = jobs.iter().find(|j| j.id == id).unwrap().clone();
            let snapshot = jobs.clone();
            drop(jobs);
            save_jobs(&self.app_data_dir, &snapshot);

            return RegisterDownloadOutcome {
                result: StartDownloadResult {
                    action: StartDownloadAction::Queued,
                    job: cloned,
                    message: Some(format!("Added \"{name}\" to queue (#{pos}).")),
                },
                should_spawn: false,
                is_resume: false,
                re_estimate_size,
                jobs_changed: true,
            };
        }

        candidate.status = JobStatus::Preparing;
        candidate.re_estimate_on_start = false;
        let cloned = candidate.clone();
        jobs.insert(0, candidate);
        let snapshot = jobs.clone();
        drop(jobs);
        save_jobs(&self.app_data_dir, &snapshot);

        RegisterDownloadOutcome {
            result: StartDownloadResult {
                action: StartDownloadAction::Started,
                job: cloned,
                message: None,
            },
            should_spawn: true,
            is_resume: false,
            re_estimate_size,
            jobs_changed: true,
        }
    }

    /// Atomically resumes or queues an existing job.
    /// - If idle: moves to index `0` as `Preparing` and signals worker spawn.
    /// - If another job is active: moves to the back of the queue (`Queued`).
    /// - If already active or already queued (while busy): idempotent no-op.
    pub fn prepare_resume(&self, job_id: &str) -> Result<PrepareResumeOutcome, String> {
        let mut jobs = self.jobs.lock().expect("jobs mutex");
        let Some(idx) = jobs.iter().position(|j| j.id == job_id) else {
            return Err("Download job not found.".to_string());
        };

        if is_active_status(&jobs[idx].status) {
            return Ok(PrepareResumeOutcome {
                result: ResumeJobResult {
                    action: ResumeJobAction::AlreadyActive,
                    job: jobs[idx].clone(),
                    message: None,
                },
                should_spawn: false,
                is_resume: true,
                re_estimate_size: false,
                jobs_changed: false,
            });
        }

        let has_active = has_active_job_locked(&jobs);
        if jobs[idx].status == JobStatus::Queued && has_active {
            let pos = queue_position_locked(&jobs, job_id).unwrap_or(1);
            let cloned = jobs[idx].clone();
            return Ok(PrepareResumeOutcome {
                result: ResumeJobResult {
                    action: ResumeJobAction::AlreadyQueued,
                    job: cloned.clone(),
                    message: Some(format!(
                        "\"{}\" is already in the queue (#{pos}).",
                        cloned.item_name
                    )),
                },
                should_spawn: false,
                is_resume: true,
                re_estimate_size: false,
                jobs_changed: false,
            });
        }

        let target_drive_id = jobs[idx].drive_id.clone();
        let target_path = normalize_path_key(&jobs[idx].final_path);
        let target_is_folder = jobs[idx].is_folder;

        // Prevent resuming a legacy duplicate card while its twin is active or queued.
        if let Some(other) = jobs.iter().find(|j| {
            j.id != job_id
                && is_active_or_queued(&j.status)
                && j.drive_id == target_drive_id
                && normalize_path_key(&j.final_path) == target_path
        }) {
            let state_word = if other.status == JobStatus::Queued {
                "already in the queue for"
            } else {
                "already downloading to"
            };
            return Err(format!(
                "\"{}\" is {state_word} {}.",
                other.item_name, other.final_path
            ));
        }

        if let Some(conflict) = jobs.iter().find(|j| {
            j.id != job_id
                && is_active_or_queued(&j.status)
                && (!target_is_folder || !j.is_folder)
                && normalize_path_key(&j.final_path) == target_path
        }) {
            let state_word = if conflict.status == JobStatus::Queued {
                "queued"
            } else {
                "active"
            };
            return Err(format!(
                "Another {state_word} download (\"{}\") is already saving to {}.",
                conflict.item_name, conflict.final_path
            ));
        }

        let mut job = jobs.remove(idx);
        let was_completed = job.status == JobStatus::Completed;
        let re_estimate_size =
            job.is_folder && (was_completed || job.re_estimate_on_start || job.total_bytes == 0);
        let is_resume = job.bytes_transferred > 0 || was_completed || job.re_estimate_on_start;

        job.error_message = None;
        job.failed_count = 0;
        job.speed_bps = 0.0;
        job.eta_seconds = None;
        job.transferring.clear();
        job.updated_at = chrono::Utc::now().to_rfc3339();

        if has_active {
            job.status = JobStatus::Queued;
            job.re_estimate_on_start = re_estimate_size;
            let id = job.id.clone();
            let name = job.item_name.clone();
            insert_at_queue_back_locked(&mut jobs, job);
            let pos = queue_position_locked(&jobs, &id).unwrap_or(1);
            let cloned = jobs.iter().find(|j| j.id == id).unwrap().clone();
            let snapshot = jobs.clone();
            drop(jobs);
            save_jobs(&self.app_data_dir, &snapshot);

            return Ok(PrepareResumeOutcome {
                result: ResumeJobResult {
                    action: ResumeJobAction::Queued,
                    job: cloned,
                    message: Some(format!("Added \"{name}\" to queue (#{pos}).")),
                },
                should_spawn: false,
                is_resume,
                re_estimate_size,
                jobs_changed: true,
            });
        }

        job.status = JobStatus::Preparing;
        job.re_estimate_on_start = false;
        let cloned = job.clone();
        jobs.insert(0, job);
        let snapshot = jobs.clone();
        drop(jobs);
        save_jobs(&self.app_data_dir, &snapshot);

        Ok(PrepareResumeOutcome {
            result: ResumeJobResult {
                action: ResumeJobAction::Started,
                job: cloned,
                message: None,
            },
            should_spawn: true,
            is_resume,
            re_estimate_size,
            jobs_changed: true,
        })
    }

    /// Promotes Queue #1 to `Preparing` if and only if no download is currently active.
    pub fn promote_next_queued(&self) -> Option<PromotedJob> {
        let mut jobs = self.jobs.lock().expect("jobs mutex");
        if has_active_job_locked(&jobs) {
            return None;
        }

        let idx = jobs.iter().position(|j| j.status == JobStatus::Queued)?;
        let mut job = jobs.remove(idx);

        let re_estimate_size =
            job.is_folder && (job.re_estimate_on_start || job.total_bytes == 0);
        let is_resume = job.bytes_transferred > 0 || job.re_estimate_on_start;

        job.status = JobStatus::Preparing;
        job.re_estimate_on_start = false;
        job.error_message = None;
        job.failed_count = 0;
        job.speed_bps = 0.0;
        job.eta_seconds = None;
        job.transferring.clear();
        job.updated_at = chrono::Utc::now().to_rfc3339();

        let job_id = job.id.clone();
        jobs.insert(0, job);
        let snapshot = jobs.clone();
        drop(jobs);
        save_jobs(&self.app_data_dir, &snapshot);

        Some(PromotedJob {
            job_id,
            is_resume,
            re_estimate_size,
        })
    }

    /// Moves a queued job one slot up or down within the queue.
    pub fn move_queued_job(&self, job_id: &str, direction: &str) -> bool {
        let mut jobs = self.jobs.lock().expect("jobs mutex");
        let queued_indices: Vec<usize> = jobs
            .iter()
            .enumerate()
            .filter_map(|(idx, j)| (j.status == JobStatus::Queued).then_some(idx))
            .collect();

        let Some(q_pos) = queued_indices.iter().position(|&idx| jobs[idx].id == job_id) else {
            return false;
        };

        let swap_q_pos = match direction {
            "up" if q_pos > 0 => q_pos - 1,
            "down" if q_pos + 1 < queued_indices.len() => q_pos + 1,
            _ => return false,
        };

        jobs.swap(queued_indices[q_pos], queued_indices[swap_q_pos]);
        let snapshot = jobs.clone();
        drop(jobs);
        save_jobs(&self.app_data_dir, &snapshot);
        true
    }

    /// Jumps a queued job to active immediately.
    /// Any currently active job is cleanly requeued to Queue #1 so it resumes right after.
    pub fn start_queued_now(&self, job_id: &str) -> Result<Option<PromotedJob>, String> {
        // Lock order: active_controls -> jobs (consistent across the app).
        let mut controls = self.active_controls.lock().expect("controls mutex");
        let mut jobs = self.jobs.lock().expect("jobs mutex");

        let Some(target_idx) = jobs.iter().position(|j| j.id == job_id) else {
            return Err("Download job not found.".to_string());
        };

        if is_active_status(&jobs[target_idx].status) {
            return Ok(None);
        }

        if jobs[target_idx].status != JobStatus::Queued {
            return Err("Only queued downloads can be started immediately.".to_string());
        }

        // Remove target first so we can safely requeue any currently active jobs to the front.
        let mut target = jobs.remove(target_idx);

        let active_ids: Vec<String> = jobs
            .iter()
            .filter(|j| is_active_status(&j.status))
            .map(|j| j.id.clone())
            .collect();

        // Requeue active jobs in reverse so the topmost active job lands at Queue #1.
        for active_id in active_ids.into_iter().rev() {
            if let Some(tx) = controls.remove(&active_id) {
                let _ = tx.send(ControlSignal::Requeue);
            }
            if let Some(pos) = jobs.iter().position(|j| j.id == active_id) {
                let mut active_job = jobs.remove(pos);
                active_job.status = JobStatus::Queued;
                active_job.speed_bps = 0.0;
                active_job.eta_seconds = None;
                active_job.transferring.clear();
                active_job.error_message = None;
                active_job.updated_at = chrono::Utc::now().to_rfc3339();
                insert_at_queue_front_locked(&mut jobs, active_job);
            }
        }

        let re_estimate_size =
            target.is_folder && (target.re_estimate_on_start || target.total_bytes == 0);
        let is_resume = target.bytes_transferred > 0 || target.re_estimate_on_start;

        target.status = JobStatus::Preparing;
        target.re_estimate_on_start = false;
        target.error_message = None;
        target.failed_count = 0;
        target.speed_bps = 0.0;
        target.eta_seconds = None;
        target.transferring.clear();
        target.updated_at = chrono::Utc::now().to_rfc3339();

        let promoted_id = target.id.clone();
        jobs.insert(0, target);
        let snapshot = jobs.clone();
        drop(jobs);
        drop(controls);
        save_jobs(&self.app_data_dir, &snapshot);

        Ok(Some(PromotedJob {
            job_id: promoted_id,
            is_resume,
            re_estimate_size,
        }))
    }

    /// Removes a job (cancelling it first if active) and returns whether the removed job was active.
    pub fn remove_job_entry(&self, job_id: &str) -> bool {
        let mut controls = self.active_controls.lock().expect("controls mutex");
        if let Some(tx) = controls.remove(job_id) {
            let _ = tx.send(ControlSignal::Cancel);
        }
        let mut jobs = self.jobs.lock().expect("jobs mutex");
        let was_active = jobs
            .iter()
            .find(|j| j.id == job_id)
            .map(|j| is_active_status(&j.status))
            .unwrap_or(false);
        jobs.retain(|j| j.id != job_id);
        let snapshot = jobs.clone();
        drop(jobs);
        drop(controls);
        save_jobs(&self.app_data_dir, &snapshot);
        was_active
    }

    pub fn pause_all_active(&self) {
        let mut controls = self.active_controls.lock().expect("controls mutex");
        for (_, tx) in controls.drain() {
            let _ = tx.send(ControlSignal::Pause);
        }
        drop(controls);

        // Also pause any jobs still in Preparing before their control channel was registered.
        let mut jobs = self.jobs.lock().expect("jobs mutex");
        let mut changed = false;
        for job in jobs.iter_mut() {
            if job.status == JobStatus::Preparing {
                job.status = JobStatus::Paused;
                job.speed_bps = 0.0;
                job.eta_seconds = None;
                job.transferring.clear();
                job.updated_at = chrono::Utc::now().to_rfc3339();
                changed = true;
            }
        }
        if changed {
            let snapshot = jobs.clone();
            drop(jobs);
            save_jobs(&self.app_data_dir, &snapshot);
        }
    }
}

fn jobs_file(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join("jobs.json")
}

fn load_jobs(app_data_dir: &Path) -> Vec<DownloadJob> {
    let path = jobs_file(app_data_dir);
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_jobs(app_data_dir: &Path, jobs: &[DownloadJob]) {
    let _ = fs::create_dir_all(app_data_dir);
    if let Ok(json) = serde_json::to_string_pretty(jobs) {
        let target = jobs_file(app_data_dir);
        let tmp = app_data_dir.join("jobs.json.tmp");
        if fs::write(&tmp, &json).is_ok() {
            if fs::rename(&tmp, &target).is_err() {
                let _ = fs::write(&target, &json);
                let _ = fs::remove_file(&tmp);
            }
        } else {
            let _ = fs::write(&target, &json);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_state(name: &str) -> AppState {
        let dir = std::env::temp_dir().join(format!(
            "drivepull-test-{name}-{}",
            uuid::Uuid::new_v4()
        ));
        AppState::new(dir)
    }

    fn sample_job(
        id: &str,
        drive_id: &str,
        final_path: &str,
        is_folder: bool,
        status: JobStatus,
    ) -> DownloadJob {
        DownloadJob {
            id: id.to_string(),
            url: format!("https://drive.google.com/drive/folders/{drive_id}"),
            drive_id: drive_id.to_string(),
            resource_key: None,
            item_name: format!("Item-{id}"),
            is_folder,
            destination_dir: "/tmp/dest".to_string(),
            final_path: final_path.to_string(),
            create_subfolder: true,
            status,
            total_bytes: 1000,
            total_files: 10,
            bytes_transferred: 200,
            files_transferred: 2,
            speed_bps: 0.0,
            eta_seconds: None,
            transferring: Vec::new(),
            error_message: None,
            failed_count: 0,
            re_estimate_on_start: false,
            created_at: "2026-01-01T00:00:00Z".to_string(),
            updated_at: "2026-01-01T00:00:00Z".to_string(),
        }
    }

    #[test]
    fn normalizes_windows_and_unix_paths() {
        assert_eq!(
            normalize_path_key_for_platform(r"D:\Ranjitha\3rdwedding\", true),
            normalize_path_key_for_platform("d:/ranjitha/3rdwedding", true)
        );
        assert_eq!(
            normalize_path_key_for_platform(r"D:\Ranjitha\\3rdwedding", true),
            "d:/ranjitha/3rdwedding"
        );
        assert_eq!(normalize_path_key_for_platform(r"D:\", true), "d:/");
        assert_eq!(normalize_path_key_for_platform("d:/", true), "d:/");
        assert_eq!(
            normalize_path_key_for_platform(r"\\NAS\Media\Wedding\", true),
            "//nas/media/wedding"
        );

        assert_eq!(
            normalize_path_key_for_platform("/home/pavan/Videos/", false),
            "/home/pavan/Videos"
        );
        assert_ne!(
            normalize_path_key_for_platform("/home/pavan/Videos", false),
            normalize_path_key_for_platform("/home/pavan/videos", false)
        );
        assert_eq!(normalize_path_key_for_platform("/", false), "/");
    }

    #[test]
    fn queues_subsequent_downloads_fifo_while_one_is_active() {
        let state = temp_state("fifo-queue");
        let r1 = state.register_or_reuse_download(sample_job(
            "job-1",
            "drive-1",
            "/downloads/a",
            true,
            JobStatus::Preparing,
        ));
        assert_eq!(r1.result.action, StartDownloadAction::Started);
        assert!(r1.should_spawn);

        let r2 = state.register_or_reuse_download(sample_job(
            "job-2",
            "drive-2",
            "/downloads/b",
            true,
            JobStatus::Preparing,
        ));
        assert_eq!(r2.result.action, StartDownloadAction::Queued);
        assert!(!r2.should_spawn);
        assert!(r2.result.message.unwrap().contains("#1"));

        let r3 = state.register_or_reuse_download(sample_job(
            "job-3",
            "drive-3",
            "/downloads/c",
            true,
            JobStatus::Preparing,
        ));
        assert_eq!(r3.result.action, StartDownloadAction::Queued);
        assert!(!r3.should_spawn);
        assert!(r3.result.message.unwrap().contains("#2"));

        let queued_ids: Vec<String> = state
            .snapshot_jobs()
            .into_iter()
            .filter(|j| j.status == JobStatus::Queued)
            .map(|j| j.id)
            .collect();
        assert_eq!(queued_ids, vec!["job-2", "job-3"]);
    }

    #[test]
    fn blocks_duplicate_when_same_drive_and_path_is_active_or_queued() {
        let state = temp_state("active-and-queued-dup");
        state.register_or_reuse_download(sample_job(
            "job-1",
            "drive-abc",
            "/downloads/3rdwedding",
            true,
            JobStatus::Preparing,
        ));

        let dup_active = state.register_or_reuse_download(sample_job(
            "job-dup-1",
            "drive-abc",
            "/downloads/3rdwedding/",
            true,
            JobStatus::Preparing,
        ));
        assert_eq!(dup_active.result.action, StartDownloadAction::AlreadyActive);
        assert_eq!(dup_active.result.job.id, "job-1");
        assert!(!dup_active.should_spawn);

        state.register_or_reuse_download(sample_job(
            "job-2",
            "drive-xyz",
            "/downloads/haldi",
            true,
            JobStatus::Preparing,
        ));
        let dup_queued = state.register_or_reuse_download(sample_job(
            "job-dup-2",
            "drive-xyz",
            "/downloads/haldi/",
            true,
            JobStatus::Preparing,
        ));
        assert_eq!(dup_queued.result.action, StartDownloadAction::AlreadyQueued);
        assert_eq!(dup_queued.result.job.id, "job-2");
        assert!(!dup_queued.should_spawn);
        assert_eq!(state.snapshot_jobs().len(), 2);
    }

    #[test]
    fn reuses_and_resumes_paused_or_completed_job_immediately_when_idle_or_queues_when_busy() {
        let state = temp_state("reuse-idle-and-busy");
        {
            let mut jobs = state.jobs.lock().unwrap();
            jobs.push(sample_job("job-p", "drive-p", "/downloads/p", true, JobStatus::Paused));
            jobs.push(sample_job("job-c", "drive-c", "/downloads/c", true, JobStatus::Completed));
        }

        // Idle -> resumes immediately
        let r1 = state.register_or_reuse_download(sample_job(
            "new-1",
            "drive-p",
            "/downloads/p/",
            true,
            JobStatus::Preparing,
        ));
        assert_eq!(r1.result.action, StartDownloadAction::Resumed);
        assert_eq!(r1.result.job.id, "job-p");
        assert!(r1.should_spawn);

        // Now busy (job-p is Preparing) -> reusing completed job-c queues it with re_estimate_on_start
        let r2 = state.register_or_reuse_download(sample_job(
            "new-2",
            "drive-c",
            "/downloads/c",
            true,
            JobStatus::Preparing,
        ));
        assert_eq!(r2.result.action, StartDownloadAction::Queued);
        assert_eq!(r2.result.job.id, "job-c");
        assert!(!r2.should_spawn);
        assert!(r2.result.job.re_estimate_on_start);
        assert_eq!(state.snapshot_jobs().len(), 2);
    }

    #[test]
    fn allows_same_drive_item_to_different_destination_via_queue() {
        let state = temp_state("diff-dest");
        let r1 = state.register_or_reuse_download(sample_job(
            "job-1",
            "drive-abc",
            "/drive1/3rdwedding",
            true,
            JobStatus::Downloading,
        ));
        assert_eq!(r1.result.action, StartDownloadAction::Started);

        let r2 = state.register_or_reuse_download(sample_job(
            "job-2",
            "drive-abc",
            "/drive2/3rdwedding",
            true,
            JobStatus::Preparing,
        ));
        assert_eq!(r2.result.action, StartDownloadAction::Queued);
        assert_eq!(state.snapshot_jobs().len(), 2);
    }

    #[test]
    fn blocks_single_file_path_conflict_against_active_or_queued() {
        let state = temp_state("file-conflict");
        state.register_or_reuse_download(sample_job(
            "job-1",
            "file-a",
            "/downloads/clip1.mp4",
            false,
            JobStatus::Downloading,
        ));
        state.register_or_reuse_download(sample_job(
            "job-2",
            "file-b",
            "/downloads/clip2.mp4",
            false,
            JobStatus::Preparing,
        ));

        let c1 = state.register_or_reuse_download(sample_job(
            "job-3",
            "file-c",
            "/downloads/clip1.mp4",
            false,
            JobStatus::Preparing,
        ));
        assert_eq!(c1.result.action, StartDownloadAction::PathConflict);

        let c2 = state.register_or_reuse_download(sample_job(
            "job-4",
            "file-d",
            "/downloads/clip2.mp4",
            false,
            JobStatus::Preparing,
        ));
        assert_eq!(c2.result.action, StartDownloadAction::PathConflict);
    }

    #[test]
    fn reorders_queued_jobs_up_and_down_atomically() {
        let state = temp_state("reorder-queue");
        state.register_or_reuse_download(sample_job("active", "d0", "/d/0", true, JobStatus::Preparing));
        state.register_or_reuse_download(sample_job("q1", "d1", "/d/1", true, JobStatus::Preparing));
        state.register_or_reuse_download(sample_job("q2", "d2", "/d/2", true, JobStatus::Preparing));
        state.register_or_reuse_download(sample_job("q3", "d3", "/d/3", true, JobStatus::Preparing));

        // Boundaries no-op
        assert!(!state.move_queued_job("q1", "up"));
        assert!(!state.move_queued_job("q3", "down"));
        assert!(!state.move_queued_job("active", "down"));

        // Move q3 up -> [q1, q3, q2]
        assert!(state.move_queued_job("q3", "up"));
        let order1: Vec<String> = state
            .snapshot_jobs()
            .into_iter()
            .filter(|j| j.status == JobStatus::Queued)
            .map(|j| j.id)
            .collect();
        assert_eq!(order1, vec!["q1", "q3", "q2"]);

        // Move q1 down -> [q3, q1, q2]
        assert!(state.move_queued_job("q1", "down"));
        let order2: Vec<String> = state
            .snapshot_jobs()
            .into_iter()
            .filter(|j| j.status == JobStatus::Queued)
            .map(|j| j.id)
            .collect();
        assert_eq!(order2, vec!["q3", "q1", "q2"]);
    }

    #[test]
    fn promotes_next_queued_only_when_idle() {
        let state = temp_state("promote-next");
        state.register_or_reuse_download(sample_job("job-1", "d1", "/d/1", true, JobStatus::Preparing));
        state.register_or_reuse_download(sample_job("job-2", "d2", "/d/2", true, JobStatus::Preparing));

        // While job-1 is still active, promotion is blocked
        assert_eq!(state.promote_next_queued(), None);

        // Mark job-1 completed -> promotes job-2
        state.update_job("job-1", |j| j.status = JobStatus::Completed);
        let promoted = state.promote_next_queued().expect("should promote job-2");
        assert_eq!(promoted.job_id, "job-2");
        assert_eq!(state.snapshot_jobs()[0].id, "job-2");
        assert_eq!(state.snapshot_jobs()[0].status, JobStatus::Preparing);
    }

    #[test]
    fn start_queued_now_requeues_active_job_to_queue_front() {
        let state = temp_state("start-now");
        state.register_or_reuse_download(sample_job("active", "d0", "/d/0", true, JobStatus::Preparing));
        state.register_or_reuse_download(sample_job("q1", "d1", "/d/1", true, JobStatus::Preparing));
        state.register_or_reuse_download(sample_job("q2", "d2", "/d/2", true, JobStatus::Preparing));

        // Jump q2 to active -> active should move to Queue #1 ahead of q1!
        let promoted = state.start_queued_now("q2").unwrap().expect("should promote q2");
        assert_eq!(promoted.job_id, "q2");

        let jobs = state.snapshot_jobs();
        assert_eq!(jobs[0].id, "q2");
        assert_eq!(jobs[0].status, JobStatus::Preparing);

        let queued_ids: Vec<String> = jobs
            .into_iter()
            .filter(|j| j.status == JobStatus::Queued)
            .map(|j| j.id)
            .collect();
        assert_eq!(queued_ids, vec!["active", "q1"]);
    }

    #[test]
    fn prepare_resume_enqueues_when_busy_and_guards_duplicates() {
        let state = temp_state("resume-queue");
        {
            let mut jobs = state.jobs.lock().unwrap();
            jobs.push(sample_job("job-1", "d1", "/d/1", true, JobStatus::Downloading));
            jobs.push(sample_job("job-dup", "d1", "/d/1", true, JobStatus::Paused));
            jobs.push(sample_job("job-other", "d2", "/d/2", true, JobStatus::Paused));
        }

        // Already active -> idempotent no-op
        let r_active = state.prepare_resume("job-1").unwrap();
        assert_eq!(r_active.result.action, ResumeJobAction::AlreadyActive);
        assert!(!r_active.should_spawn);

        // Legacy duplicate while job-1 is active -> blocked
        assert!(state.prepare_resume("job-dup").is_err());

        // Another paused job while job-1 is active -> moves to queue!
        let r_other = state.prepare_resume("job-other").unwrap();
        assert_eq!(r_other.result.action, ResumeJobAction::Queued);
        assert!(!r_other.should_spawn);
        assert_eq!(r_other.result.job.status, JobStatus::Queued);
    }

    #[test]
    fn preserves_queued_order_across_restart_while_pausing_active() {
        let dir = std::env::temp_dir().join(format!(
            "drivepull-test-restart-{}",
            uuid::Uuid::new_v4()
        ));
        {
            let state = AppState::new(dir.clone());
            state.register_or_reuse_download(sample_job("j1", "d1", "/d/1", true, JobStatus::Preparing));
            state.register_or_reuse_download(sample_job("j2", "d2", "/d/2", true, JobStatus::Preparing));
            state.register_or_reuse_download(sample_job("j3", "d3", "/d/3", true, JobStatus::Preparing));
        }

        // Simulate app restart
        let reloaded = AppState::new(dir);
        let jobs = reloaded.snapshot_jobs();
        assert_eq!(jobs[0].id, "j1");
        assert_eq!(jobs[0].status, JobStatus::Paused);
        assert_eq!(jobs[1].id, "j2");
        assert_eq!(jobs[1].status, JobStatus::Queued);
        assert_eq!(jobs[2].id, "j3");
        assert_eq!(jobs[2].status, JobStatus::Queued);
    }

    #[test]
    fn clear_completed_removes_only_completed_and_cancelled_jobs() {
        let state = temp_state("clear-completed");
        {
            let mut jobs = state.jobs.lock().unwrap();
            jobs.push(sample_job("active", "d1", "/d/1", true, JobStatus::Downloading));
            jobs.push(sample_job("queued", "d2", "/d/2", true, JobStatus::Queued));
            jobs.push(sample_job("paused", "d3", "/d/3", true, JobStatus::Paused));
            jobs.push(sample_job("failed", "d4", "/d/4", true, JobStatus::Failed));
            jobs.push(sample_job("expired", "d5", "/d/5", true, JobStatus::AuthExpired));
            jobs.push(sample_job("done-1", "d6", "/d/6", true, JobStatus::Completed));
            jobs.push(sample_job("done-2", "d7", "/d/7", true, JobStatus::Completed));
            jobs.push(sample_job("cancelled", "d8", "/d/8", true, JobStatus::Cancelled));
        }

        let removed = state.clear_completed_jobs();
        assert_eq!(removed, 3);

        let remaining_ids: Vec<String> = state
            .snapshot_jobs()
            .into_iter()
            .map(|j| j.id)
            .collect();
        assert_eq!(
            remaining_ids,
            vec!["active", "queued", "paused", "failed", "expired"]
        );

        // Calling again when nothing is clearable is a safe 0-op.
        assert_eq!(state.clear_completed_jobs(), 0);
    }
}
