use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use tokio::sync::oneshot;

use crate::models::{DownloadJob, JobStatus};
use crate::rclone::ControlSignal;

pub struct AppState {
    pub app_data_dir: PathBuf,
    pub jobs: Mutex<Vec<DownloadJob>>,
    pub active_controls: Mutex<HashMap<String, oneshot::Sender<ControlSignal>>>,
    pub oauth_cancel: Mutex<Option<oneshot::Sender<()>>>,
}

impl AppState {
    pub fn new(app_data_dir: PathBuf) -> Self {
        let _ = fs::create_dir_all(&app_data_dir);
        let mut jobs = load_jobs(&app_data_dir);

        // Any download that was mid-flight when the app closed or PC restarted becomes Paused
        // so the user can resume it with one click.
        let mut changed = false;
        for job in &mut jobs {
            if matches!(job.status, JobStatus::Downloading | JobStatus::Preparing) {
                job.status = JobStatus::Paused;
                job.speed_bps = 0.0;
                job.eta_seconds = None;
                job.transferring.clear();
                job.error_message = Some(
                    "Download was paused when the app closed. Click Resume to continue from where you left off."
                        .to_string(),
                );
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
        }
    }

    pub fn snapshot_jobs(&self) -> Vec<DownloadJob> {
        self.jobs.lock().expect("jobs mutex").clone()
    }

    pub fn persist_jobs(&self) {
        let jobs = self.snapshot_jobs();
        save_jobs(&self.app_data_dir, &jobs);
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
        drop(jobs);
        self.persist_jobs();
        Some(cloned)
    }

    pub fn pause_all_active(&self) {
        let mut controls = self.active_controls.lock().expect("controls mutex");
        for (_, tx) in controls.drain() {
            let _ = tx.send(ControlSignal::Pause);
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
        let _ = fs::write(jobs_file(app_data_dir), json);
    }
}
