use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum AuthStatus {
    NotConfigured,
    SignedOut,
    SignedIn,
    Expired,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthState {
    pub status: AuthStatus,
    pub email: Option<String>,
    pub name: Option<String>,
    pub has_builtin_oauth: bool,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OAuthCredentials {
    pub client_id: String,
    pub client_secret: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveItemInfo {
    pub id: String,
    pub name: String,
    pub sanitized_name: String,
    pub is_folder: bool,
    pub mime_type: String,
    pub size_bytes: Option<u64>,
    pub file_count: Option<u64>,
    pub resource_key: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskSpaceCheck {
    pub available_bytes: u64,
    pub required_bytes: u64,
    pub is_sufficient: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JobStatus {
    Queued,
    Preparing,
    Downloading,
    Paused,
    Completed,
    Failed,
    AuthExpired,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct TransferringFile {
    pub name: String,
    pub size: u64,
    pub bytes: u64,
    pub percentage: f64,
    pub speed: f64,
    pub eta: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadJob {
    pub id: String,
    pub url: String,
    pub drive_id: String,
    pub resource_key: Option<String>,
    pub item_name: String,
    pub is_folder: bool,
    pub destination_dir: String,
    pub final_path: String,
    pub create_subfolder: bool,
    pub status: JobStatus,
    pub total_bytes: u64,
    pub total_files: u64,
    pub bytes_transferred: u64,
    pub files_transferred: u64,
    pub speed_bps: f64,
    pub eta_seconds: Option<f64>,
    pub transferring: Vec<TransferringFile>,
    pub error_message: Option<String>,
    pub failed_count: u64,
    #[serde(default)]
    pub re_estimate_on_start: bool,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StartDownloadAction {
    Started,
    Queued,
    Resumed,
    Resynced,
    AlreadyActive,
    AlreadyQueued,
    PathConflict,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartDownloadResult {
    pub action: StartDownloadAction,
    pub job: DownloadJob,
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ResumeJobAction {
    Started,
    Queued,
    AlreadyActive,
    AlreadyQueued,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResumeJobResult {
    pub action: ResumeJobAction,
    pub job: DownloadJob,
    pub message: Option<String>,
}
