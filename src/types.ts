export type AuthStatus = "not_configured" | "signed_out" | "signed_in" | "expired";

export interface AuthState {
  status: AuthStatus;
  email: string | null;
  name: string | null;
  hasBuiltinOauth: boolean;
  message: string | null;
}

export interface DriveItemInfo {
  id: string;
  name: string;
  sanitizedName: string;
  isFolder: boolean;
  mimeType: string;
  sizeBytes: number | null;
  fileCount: number | null;
  resourceKey: string | null;
}

export type JobStatus =
  | "queued"
  | "preparing"
  | "downloading"
  | "paused"
  | "completed"
  | "failed"
  | "auth_expired"
  | "cancelled";

export interface TransferringFile {
  name: string;
  size: number;
  bytes: number;
  percentage: number;
  speed: number;
  eta: number | null;
}

export interface DownloadJob {
  id: string;
  url: string;
  driveId: string;
  resourceKey: string | null;
  itemName: string;
  isFolder: boolean;
  destinationDir: string;
  finalPath: string;
  createSubfolder: boolean;
  status: JobStatus;
  totalBytes: number;
  totalFiles: number;
  bytesTransferred: number;
  filesTransferred: number;
  speedBps: number;
  etaSeconds: number | null;
  transferring: TransferringFile[];
  errorMessage: string | null;
  failedCount: number;
  createdAt: string;
  updatedAt: string;
}

export type StartDownloadAction =
  | "started"
  | "queued"
  | "resumed"
  | "resynced"
  | "already_active"
  | "already_queued"
  | "path_conflict";

export interface StartDownloadResult {
  action: StartDownloadAction;
  job: DownloadJob;
  message: string | null;
}

export type ResumeJobAction =
  | "started"
  | "queued"
  | "already_active"
  | "already_queued";

export interface ResumeJobResult {
  action: ResumeJobAction;
  job: DownloadJob;
  message: string | null;
}

export interface ComposerFeedback {
  tone: "error" | "warning" | "info";
  text: string;
}
