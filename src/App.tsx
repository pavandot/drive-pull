import { useCallback, useEffect, useRef, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import {
  ArrowDownCircle,
  CloudDownload,
  Loader2,
  LogOut,
  Play,
  RefreshCw,
  Zap,
} from "lucide-react";

import { AuthGate } from "./components/AuthGate";
import { DownloadComposer } from "./components/DownloadComposer";
import { ExpiredBanner } from "./components/ExpiredBanner";
import { JobCard } from "./components/JobCard";
import { ThemeToggle } from "./components/ThemeToggle";
import {
  UPDATE_DISABLED_TOOLTIP,
  UpdateBanner,
  type UpdateProgress,
} from "./components/UpdateBanner";
import { computePercent } from "./utils/format";
import { useTheme } from "./hooks/useTheme";
import type {
  AuthState,
  ComposerFeedback,
  DownloadJob,
  DriveItemInfo,
  ResumeJobResult,
  StartDownloadResult,
} from "./types";

const UPDATE_CHECK_INTERVAL_MS = 30 * 60 * 1000;

export default function App() {
  const { preference: themePreference, setPreference: setThemePreference } = useTheme();
  const [auth, setAuth] = useState<AuthState | null>(null);
  const [jobs, setJobs] = useState<DownloadJob[]>([]);
  const [signingIn, setSigningIn] = useState(false);
  const [authError, setAuthError] = useState<string | null>(null);
  const [composerBusy, setComposerBusy] = useState<string | null>(null);
  const [composerFeedback, setComposerFeedback] = useState<ComposerFeedback | null>(null);
  const [highlightedJobId, setHighlightedJobId] = useState<string | null>(null);
  const highlightTimerRef = useRef<number | null>(null);
  const feedbackTimerRef = useRef<number | null>(null);

  const clearComposerFeedback = useCallback(() => {
    if (feedbackTimerRef.current !== null) {
      window.clearTimeout(feedbackTimerRef.current);
      feedbackTimerRef.current = null;
    }
    setComposerFeedback(null);
  }, []);

  const showComposerFeedback = useCallback(
    (feedback: ComposerFeedback, autoDismissMs?: number) => {
      if (feedbackTimerRef.current !== null) {
        window.clearTimeout(feedbackTimerRef.current);
        feedbackTimerRef.current = null;
      }
      setComposerFeedback(feedback);
      if (autoDismissMs) {
        feedbackTimerRef.current = window.setTimeout(() => {
          setComposerFeedback(null);
          feedbackTimerRef.current = null;
        }, autoDismissMs);
      }
    },
    [],
  );

  const highlightJobCard = useCallback((jobId: string) => {
    if (highlightTimerRef.current !== null) {
      window.clearTimeout(highlightTimerRef.current);
    }
    setHighlightedJobId(jobId);
    window.requestAnimationFrame(() => {
      document
        .getElementById(`job-card-${jobId}`)
        ?.scrollIntoView({ behavior: "smooth", block: "nearest" });
    });
    highlightTimerRef.current = window.setTimeout(() => {
      setHighlightedJobId(null);
      highlightTimerRef.current = null;
    }, 2500);
  }, []);

  const [appVersion, setAppVersion] = useState<string>("");
  const [availableUpdate, setAvailableUpdate] = useState<Update | null>(null);
  const [updateDismissed, setUpdateDismissed] = useState(false);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updateCheckStatus, setUpdateCheckStatus] = useState<string | null>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [updateProgress, setUpdateProgress] = useState<UpdateProgress>({
    downloaded: 0,
    total: 0,
    phase: "idle",
  });

  const checkForUpdates = useCallback(async (manual: boolean) => {
    if (manual) {
      setCheckingUpdate(true);
      setUpdateCheckStatus(null);
      setUpdateError(null);
    }

    try {
      const update = await check();
      if (update) {
        setAvailableUpdate(update);
        setUpdateDismissed(false);
        setUpdateCheckStatus(null);
      } else if (manual) {
        setUpdateCheckStatus("Up to date");
        setTimeout(() => setUpdateCheckStatus(null), 4000);
      }
    } catch {
      if (manual) {
        setUpdateCheckStatus("Check failed");
        setTimeout(() => setUpdateCheckStatus(null), 4000);
      }
    } finally {
      if (manual) {
        setCheckingUpdate(false);
      }
    }
  }, []);

  useEffect(() => {
    let mounted = true;

    async function loadInitial() {
      try {
        const [authState, initialJobs, version] = await Promise.all([
          invoke<AuthState>("get_auth_state"),
          invoke<DownloadJob[]>("get_jobs"),
          getVersion().catch(() => ""),
        ]);
        if (mounted) {
          setAuth(authState);
          setJobs(initialJobs);
          setAppVersion(version);
        }
      } catch (err) {
        if (mounted) {
          setAuthError(String(err));
        }
      }
    }

    loadInitial();

    const unlistenJobs = listen<DownloadJob[]>("jobs-updated", (event) => {
      setJobs(event.payload);
    });
    const unlistenAuth = listen<AuthState>("auth-updated", (event) => {
      setAuth(event.payload);
    });

    const initialTimer = window.setTimeout(() => {
      checkForUpdates(false);
    }, 1500);
    const intervalId = window.setInterval(() => {
      checkForUpdates(false);
    }, UPDATE_CHECK_INTERVAL_MS);

    return () => {
      mounted = false;
      window.clearTimeout(initialTimer);
      window.clearInterval(intervalId);
      if (highlightTimerRef.current !== null) {
        window.clearTimeout(highlightTimerRef.current);
      }
      if (feedbackTimerRef.current !== null) {
        window.clearTimeout(feedbackTimerRef.current);
      }
      unlistenJobs.then((fn) => fn());
      unlistenAuth.then((fn) => fn());
    };
  }, [checkForUpdates]);

  const hasActiveDownloads = jobs.some(
    (j) => j.status === "downloading" || j.status === "preparing",
  );
  const isUpdating = updateProgress.phase !== "idle";

  const handleInstallUpdate = async () => {
    if (!availableUpdate || hasActiveDownloads || isUpdating) return;
    setUpdateDismissed(false);
    setUpdateError(null);
    setUpdateProgress({ downloaded: 0, total: 0, phase: "downloading" });

    try {
      let downloadedBytes = 0;
      let totalBytes = 0;

      await availableUpdate.downloadAndInstall((event) => {
        if (event.event === "Started") {
          totalBytes = event.data.contentLength ?? 0;
          setUpdateProgress({ downloaded: 0, total: totalBytes, phase: "downloading" });
        } else if (event.event === "Progress") {
          downloadedBytes += event.data.chunkLength;
          setUpdateProgress({
            downloaded: downloadedBytes,
            total: totalBytes,
            phase: "downloading",
          });
        } else if (event.event === "Finished") {
          setUpdateProgress({
            downloaded: totalBytes || downloadedBytes,
            total: totalBytes || downloadedBytes,
            phase: "installing",
          });
        }
      });

      setUpdateProgress((prev) => ({ ...prev, phase: "installing" }));
      await relaunch();
    } catch (err) {
      setUpdateProgress({ downloaded: 0, total: 0, phase: "idle" });
      setUpdateError(String(err));
    }
  };

  const handleSignIn = async () => {
    setAuthError(null);
    setSigningIn(true);
    try {
      const updated = await invoke<AuthState>("start_google_sign_in");
      setAuth(updated);
    } catch (err) {
      const msg = String(err);
      if (!msg.toLowerCase().includes("cancelled")) {
        setAuthError(msg);
      }
    } finally {
      setSigningIn(false);
    }
  };

  const handleCancelSignIn = async () => {
    await invoke("cancel_google_sign_in");
    setSigningIn(false);
  };

  const handleSignOut = async () => {
    setAuthError(null);
    const updated = await invoke<AuthState>("sign_out");
    setAuth(updated);
  };

  const handleSaveOAuthConfig = async (clientId: string, clientSecret: string) => {
    const updated = await invoke<AuthState>("save_oauth_config", {
      clientId,
      clientSecret,
    });
    setAuth(updated);
  };

  const handleStartFromUrl = async (
    url: string,
    createSubfolder: boolean,
  ): Promise<boolean> => {
    clearComposerFeedback();
    setComposerBusy("Checking...");

    try {
      const item = await invoke<DriveItemInfo>("inspect_drive_url", { url });

      setComposerBusy("Save to...");
      const selected = await open({
        directory: true,
        multiple: false,
        title: `Save "${item.name}" to`,
      });

      if (!selected || typeof selected !== "string") {
        return false;
      }

      setComposerBusy("Starting...");
      const result = await invoke<StartDownloadResult>("start_download", {
        url,
        destinationDir: selected,
        createSubfolder,
        item,
      });

      if (result.action === "already_active" || result.action === "already_queued") {
        showComposerFeedback(
          {
            tone: "warning",
            text:
              result.message ??
              `"${result.job.itemName}" is already in your downloads.`,
          },
          6000,
        );
        highlightJobCard(result.job.id);
        return true;
      }

      if (result.action === "path_conflict") {
        showComposerFeedback({
          tone: "warning",
          text:
            result.message ??
            "Another active download is already saving to this path.",
        });
        highlightJobCard(result.job.id);
        return false;
      }

      if (
        result.action === "queued" ||
        result.action === "resumed" ||
        result.action === "resynced"
      ) {
        if (result.message) {
          showComposerFeedback({ tone: "info", text: result.message }, 6000);
        }
        highlightJobCard(result.job.id);
        return true;
      }

      return true;
    } catch (err) {
      const msg = String(err);
      if (msg === "AUTH_EXPIRED") {
        clearComposerFeedback();
      } else {
        showComposerFeedback({ tone: "error", text: msg });
      }
      return false;
    } finally {
      setComposerBusy(null);
    }
  };

  const handlePause = (jobId: string) => {
    invoke("pause_download", { jobId });
  };

  const handleResume = async (jobId: string) => {
    try {
      const result = await invoke<ResumeJobResult>("resume_download", { jobId });
      if (result.action === "queued" || result.action === "already_queued") {
        if (result.message) {
          showComposerFeedback({ tone: "info", text: result.message }, 6000);
        }
        highlightJobCard(result.job.id);
      }
    } catch (err) {
      const msg = String(err);
      if (msg !== "AUTH_EXPIRED") {
        showComposerFeedback({ tone: "warning", text: msg }, 6000);
      }
    }
  };

  const handleMoveQueued = (jobId: string, direction: "up" | "down") => {
    invoke("move_queued_job", { jobId, direction });
  };

  const handleStartQueuedNow = async (jobId: string) => {
    try {
      await invoke("start_queued_now", { jobId });
      highlightJobCard(jobId);
    } catch (err) {
      const msg = String(err);
      if (msg !== "AUTH_EXPIRED") {
        showComposerFeedback({ tone: "warning", text: msg }, 6000);
      }
    }
  };

  const handleStartQueue = async () => {
    try {
      await invoke("start_queue");
    } catch (err) {
      const msg = String(err);
      if (msg !== "AUTH_EXPIRED") {
        showComposerFeedback({ tone: "warning", text: msg }, 6000);
      }
    }
  };

  const handleCancel = (jobId: string) => {
    invoke("cancel_download", { jobId });
  };

  const handleRemove = (jobId: string) => {
    invoke("remove_job", { jobId });
  };

  const handleOpenFolder = async (path: string) => {
    try {
      await invoke("open_folder", { path });
    } catch (err) {
      showComposerFeedback({ tone: "error", text: String(err) });
    }
  };

  const showMainWorkspace =
    auth !== null && (auth.status === "signed_in" || auth.status === "expired");

  const activeJobs = jobs.filter(
    (j) => j.status === "downloading" || j.status === "preparing",
  );
  const queuedJobs = jobs.filter((j) => j.status === "queued");
  const historyJobs = jobs.filter(
    (j) =>
      j.status !== "downloading" &&
      j.status !== "preparing" &&
      j.status !== "queued",
  );
  const sectionCount =
    (activeJobs.length > 0 ? 1 : 0) +
    (queuedJobs.length > 0 ? 1 : 0) +
    (historyJobs.length > 0 ? 1 : 0);

  return (
    <div className="flex min-h-screen flex-col bg-surface text-on-surface transition-colors duration-200">
      {/* Top App Bar (Material 3 surface header) */}
      <header className="sticky top-0 z-10 border-b border-outline-variant/80 bg-surface-header backdrop-blur-md">
        <div className="mx-auto flex max-w-3xl items-center justify-between gap-3 px-5 py-3">
          <div className="flex items-center gap-3">
            <div className="flex h-9 w-9 items-center justify-center rounded-2xl bg-primary-container text-on-primary-container">
              <CloudDownload className="h-5 w-5" />
            </div>
            <h1 className="text-[17px] font-medium tracking-[-0.015em] text-on-surface">
              DrivePull
            </h1>
          </div>

          <div className="flex items-center gap-2">
            <ThemeToggle
              preference={themePreference}
              onChange={setThemePreference}
            />

            {auth && (auth.status === "signed_in" || auth.status === "expired") && (
              <>
                <div className="hidden items-center gap-2 rounded-full border border-outline-variant bg-surface-card px-3 py-1.5 text-xs sm:flex">
                  <span
                    className={`h-2 w-2 rounded-full ${
                      auth.status === "signed_in" ? "bg-success" : "bg-warning"
                    }`}
                  />
                  <span className="max-w-[190px] truncate font-medium text-on-surface-variant">
                    {auth.email ?? "Google"}
                  </span>
                </div>
                <button
                  type="button"
                  onClick={handleSignOut}
                  title="Sign out"
                  className="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-outline-variant bg-surface-card px-3 py-1.5 text-xs font-medium text-on-surface-variant transition hover:bg-surface-container hover:text-on-surface"
                >
                  <LogOut className="h-3.5 w-3.5" />
                  <span>Sign out</span>
                </button>
              </>
            )}
          </div>
        </div>
      </header>

      {/* Main Content */}
      <main className="mx-auto w-full max-w-3xl flex-1 px-5 py-6">
        {availableUpdate && !updateDismissed && (
          <UpdateBanner
            version={availableUpdate.version}
            notes={availableUpdate.body ?? null}
            progress={updateProgress}
            error={updateError}
            hasActiveDownloads={hasActiveDownloads}
            onInstall={handleInstallUpdate}
            onDismiss={() => setUpdateDismissed(true)}
          />
        )}

        {auth === null ? (
          <div className="mt-16 text-center text-sm text-on-surface-muted">Loading...</div>
        ) : !showMainWorkspace ? (
          <AuthGate
            auth={auth}
            signingIn={signingIn}
            authError={authError}
            onSignIn={handleSignIn}
            onCancelSignIn={handleCancelSignIn}
            onSaveOAuthConfig={handleSaveOAuthConfig}
          />
        ) : (
          <>
            {auth.status === "expired" && (
              <ExpiredBanner
                auth={auth}
                signingIn={signingIn}
                authError={authError}
                onSignIn={handleSignIn}
                onCancelSignIn={handleCancelSignIn}
              />
            )}

            <DownloadComposer
              disabled={auth.status !== "signed_in" || isUpdating}
              busyLabel={composerBusy}
              feedback={composerFeedback}
              onStartFromUrl={handleStartFromUrl}
              onClearFeedback={clearComposerFeedback}
            />

            <section className="mt-6">
              {jobs.length === 0 ? (
                <div className="rounded-3xl border border-dashed border-outline-variant bg-surface-low/60 px-6 py-12 text-center">
                  <div className="mx-auto mb-3 flex h-11 w-11 items-center justify-center rounded-2xl bg-surface-container text-on-surface-muted">
                    <CloudDownload className="h-5 w-5" />
                  </div>
                  <p className="text-sm font-medium text-on-surface">No downloads yet</p>
                  <p className="mt-1 text-xs text-on-surface-muted">
                    Paste a Google Drive link above to start downloading.
                  </p>
                </div>
              ) : (
                <div className="space-y-6">
                  {activeJobs.length > 0 && (
                    <div className="space-y-3">
                      {sectionCount > 1 && (
                        <div className="px-1 text-xs font-medium tracking-wide text-on-surface-muted uppercase">
                          Downloading now
                        </div>
                      )}
                      {activeJobs.map((job) => (
                        <JobCard
                          key={job.id}
                          job={job}
                          authExpired={auth.status === "expired"}
                          disableActions={isUpdating}
                          highlighted={highlightedJobId === job.id}
                          onPause={handlePause}
                          onResume={handleResume}
                          onCancel={handleCancel}
                          onRemove={handleRemove}
                          onOpenFolder={handleOpenFolder}
                          onReconnect={handleSignIn}
                        />
                      ))}
                    </div>
                  )}

                  {queuedJobs.length > 0 && (
                    <div className="space-y-3">
                      <div className="flex items-center justify-between gap-2 px-1">
                        <span className="text-xs font-medium tracking-wide text-on-surface-muted uppercase">
                          Up next ({queuedJobs.length})
                        </span>
                        {!hasActiveDownloads && (
                          <button
                            type="button"
                            disabled={auth.status !== "signed_in" || isUpdating}
                            onClick={handleStartQueue}
                            className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-primary px-3.5 py-1 text-xs font-medium text-on-primary transition hover:bg-primary-hover disabled:cursor-not-allowed disabled:opacity-45"
                          >
                            <Play className="h-3 w-3" />
                            <span>Start queue</span>
                          </button>
                        )}
                      </div>
                      {queuedJobs.map((job, idx) => (
                        <JobCard
                          key={job.id}
                          job={job}
                          authExpired={auth.status === "expired"}
                          disableActions={isUpdating}
                          highlighted={highlightedJobId === job.id}
                          queuePosition={idx + 1}
                          queueTotal={queuedJobs.length}
                          hasActiveDownload={hasActiveDownloads}
                          onPause={handlePause}
                          onResume={handleResume}
                          onCancel={handleCancel}
                          onRemove={handleRemove}
                          onOpenFolder={handleOpenFolder}
                          onReconnect={handleSignIn}
                          onMoveUp={(id) => handleMoveQueued(id, "up")}
                          onMoveDown={(id) => handleMoveQueued(id, "down")}
                          onStartNow={handleStartQueuedNow}
                        />
                      ))}
                    </div>
                  )}

                  {historyJobs.length > 0 && (
                    <div className="space-y-3">
                      {sectionCount > 1 && (
                        <div className="px-1 text-xs font-medium tracking-wide text-on-surface-muted uppercase">
                          Paused &amp; completed
                        </div>
                      )}
                      {historyJobs.map((job) => (
                        <JobCard
                          key={job.id}
                          job={job}
                          authExpired={auth.status === "expired"}
                          disableActions={isUpdating}
                          highlighted={highlightedJobId === job.id}
                          onPause={handlePause}
                          onResume={handleResume}
                          onCancel={handleCancel}
                          onRemove={handleRemove}
                          onOpenFolder={handleOpenFolder}
                          onReconnect={handleSignIn}
                        />
                      ))}
                    </div>
                  )}
                </div>
              )}
            </section>
          </>
        )}
      </main>

      {/* Minimal Material 3 Footer */}
      <footer className="border-t border-outline-variant/80 bg-surface-low py-2.5">
        <div className="mx-auto flex max-w-3xl items-center justify-between gap-2 px-5 text-xs text-on-surface-muted">
          <div>
            {hasActiveDownloads && (
              <span className="inline-flex items-center gap-1.5 rounded-full bg-primary-container px-2.5 py-0.5 text-[11px] font-medium text-on-primary-container">
                <Zap className="h-3 w-3" />
                <span>Keeping PC awake</span>
              </span>
            )}
          </div>

          <div className="flex items-center gap-2">
            {updateCheckStatus && !availableUpdate && (
              <span className="text-on-surface-variant">{updateCheckStatus}</span>
            )}
            {appVersion && <span className="tabular-nums">v{appVersion}</span>}

            {availableUpdate ? (
              isUpdating ? (
                <span className="inline-flex items-center gap-1.5 rounded-full bg-primary-container px-2.5 py-0.5 text-[11px] font-medium tabular-nums text-on-primary-container">
                  <Loader2 className="h-3 w-3 animate-spin" />
                  <span>
                    {updateProgress.phase === "installing"
                      ? `Installing v${availableUpdate.version}...`
                      : `Downloading v${availableUpdate.version}${
                          updateProgress.total > 0
                            ? ` (${computePercent(updateProgress.downloaded, updateProgress.total)}%)`
                            : ""
                        }`}
                  </span>
                </span>
              ) : (
                <span
                  className="group relative inline-flex"
                  title={hasActiveDownloads ? UPDATE_DISABLED_TOOLTIP : `Install v${availableUpdate.version}`}
                >
                  <button
                    type="button"
                    disabled={hasActiveDownloads}
                    onClick={handleInstallUpdate}
                    className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-primary-container px-2.5 py-0.5 text-[11px] font-medium text-on-primary-container transition hover:bg-primary hover:text-on-primary disabled:cursor-not-allowed disabled:opacity-55 disabled:hover:bg-primary-container disabled:hover:text-on-primary-container"
                  >
                    <ArrowDownCircle className="h-3 w-3" />
                    <span>Update available (v{availableUpdate.version})</span>
                  </button>
                  {hasActiveDownloads && (
                    <span
                      role="tooltip"
                      className="pointer-events-none absolute right-0 bottom-full z-20 mb-2 w-max max-w-[240px] rounded-xl bg-on-surface px-3 py-1.5 text-[11px] font-medium text-surface opacity-0 shadow-md-2 transition-opacity duration-150 group-hover:opacity-100"
                    >
                      {UPDATE_DISABLED_TOOLTIP}
                    </span>
                  )}
                </span>
              )
            ) : (
              <button
                type="button"
                disabled={checkingUpdate || isUpdating}
                onClick={() => checkForUpdates(true)}
                className="inline-flex cursor-pointer items-center gap-1 rounded-full px-2.5 py-1 font-medium text-on-surface-variant transition hover:bg-surface-container hover:text-on-surface disabled:opacity-50"
              >
                <RefreshCw className={`h-3 w-3 ${checkingUpdate ? "animate-spin" : ""}`} />
                <span>{checkingUpdate ? "Checking..." : "Updates"}</span>
              </button>
            )}
          </div>
        </div>
      </footer>
    </div>
  );
}
