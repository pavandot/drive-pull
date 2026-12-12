import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type Update } from "@tauri-apps/plugin-updater";
import {
  ArrowDownCircle,
  ChevronDown,
  ChevronUp,
  FolderCheck,
  Link2,
  Loader2,
  LogOut,
  PauseCircle,
  Play,
  RefreshCw,
  Search,
  Trash2,
  X,
} from "lucide-react";

import { AuthGate } from "./components/AuthGate";
import { DownloadComposer } from "./components/DownloadComposer";
import { DrivePullMark } from "./components/DrivePullMark";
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
const HISTORY_PAGE_SIZE = 10;
const HISTORY_CONTROLS_THRESHOLD = 6;

type HistoryFilter = "all" | "attention" | "verified";

function getAccountInitial(auth: AuthState): string {
  const source = (auth.name || auth.email || "G").trim();
  return source.charAt(0).toUpperCase() || "G";
}

export default function App() {
  const { preference: themePreference, setPreference: setThemePreference } = useTheme();
  const [auth, setAuth] = useState<AuthState | null>(null);
  const [jobs, setJobs] = useState<DownloadJob[]>([]);
  const [signingIn, setSigningIn] = useState(false);
  const [authError, setAuthError] = useState<string | null>(null);
  const [composerBusy, setComposerBusy] = useState<string | null>(null);
  const [composerFeedback, setComposerFeedback] = useState<ComposerFeedback | null>(null);
  const [highlightedJobId, setHighlightedJobId] = useState<string | null>(null);
  const [historyFilter, setHistoryFilter] = useState<HistoryFilter>("all");
  const [historyQuery, setHistoryQuery] = useState("");
  const [visibleHistoryCount, setVisibleHistoryCount] = useState(HISTORY_PAGE_SIZE);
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
        setUpdateCheckStatus("You're up to date");
        setTimeout(() => setUpdateCheckStatus(null), 4000);
      }
    } catch {
      if (manual) {
        setUpdateCheckStatus("Couldn't check for updates");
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
    setComposerBusy("Checking link...");

    try {
      const item = await invoke<DriveItemInfo>("inspect_drive_url", { url });

      setComposerBusy("Select folder...");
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

  const handleClearCompleted = async () => {
    try {
      const removed = await invoke<number>("clear_completed_jobs");
      if (removed > 0) {
        showComposerFeedback(
          {
            tone: "info",
            text: `Cleared ${removed} finished ${removed === 1 ? "download" : "downloads"} from the list — your saved files on your PC are untouched.`,
          },
          5000,
        );
      }
    } catch (err) {
      showComposerFeedback({ tone: "error", text: String(err) });
    }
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

  const activeJobs = useMemo(
    () => jobs.filter((j) => j.status === "downloading" || j.status === "preparing"),
    [jobs],
  );
  const queuedJobs = useMemo(
    () => jobs.filter((j) => j.status === "queued"),
    [jobs],
  );

  // Pin paused/failed/expired items ahead of completed items so interrupted downloads
  // never get buried under hundreds of completed entries.
  const { attentionJobs, verifiedJobs, orderedHistoryJobs, clearableHistoryCount } = useMemo(() => {
    const attention: DownloadJob[] = [];
    const verified: DownloadJob[] = [];
    const cancelled: DownloadJob[] = [];

    for (const job of jobs) {
      if (job.status === "paused" || job.status === "failed" || job.status === "auth_expired") {
        attention.push(job);
      } else if (job.status === "completed") {
        verified.push(job);
      } else if (job.status === "cancelled") {
        cancelled.push(job);
      }
    }

    return {
      attentionJobs: attention,
      verifiedJobs: verified,
      orderedHistoryJobs: [...attention, ...verified, ...cancelled],
      clearableHistoryCount: verified.length + cancelled.length,
    };
  }, [jobs]);

  const showHistoryControls = orderedHistoryJobs.length >= HISTORY_CONTROLS_THRESHOLD;

  // Keep filter & search valid as items are cleared, resumed, or removed so the user
  // is never stranded on an empty hidden filter state.
  useEffect(() => {
    if (!showHistoryControls) {
      if (historyFilter !== "all") setHistoryFilter("all");
      if (historyQuery !== "") setHistoryQuery("");
      return;
    }
    if (historyFilter === "attention" && attentionJobs.length === 0) {
      setHistoryFilter("all");
    } else if (historyFilter === "verified" && verifiedJobs.length === 0) {
      setHistoryFilter("all");
    }
  }, [
    showHistoryControls,
    historyFilter,
    historyQuery,
    attentionJobs.length,
    verifiedJobs.length,
  ]);

  const filteredHistoryJobs = useMemo(() => {
    const base =
      historyFilter === "attention"
        ? attentionJobs
        : historyFilter === "verified"
          ? verifiedJobs
          : orderedHistoryJobs;

    const q = historyQuery.trim().toLowerCase();
    if (!q) return base;

    return base.filter(
      (j) =>
        j.itemName.toLowerCase().includes(q) ||
        j.finalPath.toLowerCase().includes(q) ||
        j.destinationDir.toLowerCase().includes(q),
    );
  }, [historyFilter, historyQuery, attentionJobs, verifiedJobs, orderedHistoryJobs]);

  const displayedHistoryJobs = useMemo(
    () => filteredHistoryJobs.slice(0, visibleHistoryCount),
    [filteredHistoryJobs, visibleHistoryCount],
  );
  const remainingHistoryCount = Math.max(
    0,
    filteredHistoryJobs.length - displayedHistoryJobs.length,
  );

  // Ensure a highlighted history card is visible even if it was past the current page or filtered out.
  useEffect(() => {
    if (!highlightedJobId) return;
    const historyIdx = orderedHistoryJobs.findIndex((j) => j.id === highlightedJobId);
    if (historyIdx === -1) return;

    const isCurrentlyVisible = displayedHistoryJobs.some((j) => j.id === highlightedJobId);
    if (!isCurrentlyVisible) {
      setHistoryFilter("all");
      setHistoryQuery("");
      setVisibleHistoryCount((prev) => Math.max(prev, historyIdx + 1));
    }
  }, [highlightedJobId, orderedHistoryJobs, displayedHistoryJobs]);

  const sectionCount =
    (activeJobs.length > 0 ? 1 : 0) +
    (queuedJobs.length > 0 ? 1 : 0) +
    (orderedHistoryJobs.length > 0 ? 1 : 0);

  return (
    <div className="ai-canvas-backdrop flex min-h-screen flex-col text-on-surface transition-colors duration-200">
      {/* Translucent AI-Era Top Bar */}
      <header className="sticky top-0 z-10 border-b border-outline-variant bg-surface-header backdrop-blur-xl">
        <div className="mx-auto flex max-w-3xl items-center justify-between gap-3 px-5 py-3">
          <div className="flex items-center gap-3">
            <DrivePullMark size="sm" active={hasActiveDownloads} />
            <div className="flex items-baseline gap-2">
              <h1 className="text-[18px] font-medium tracking-[-0.025em] text-on-surface">
                DrivePull
              </h1>
            </div>
          </div>

          <div className="flex items-center gap-2">
            <ThemeToggle
              preference={themePreference}
              onChange={setThemePreference}
            />

            {auth && (auth.status === "signed_in" || auth.status === "expired") && (
              <>
                <div
                  title={auth.email ?? "Connected Google account"}
                  className="hidden items-center gap-2 rounded-full border border-outline-variant bg-surface-card py-1 pr-3 pl-1.5 text-xs sm:flex"
                >
                  <span className="relative flex h-6 w-6 items-center justify-center rounded-full bg-primary-container text-[11px] font-medium text-on-primary-container">
                    {getAccountInitial(auth)}
                    <span
                      className={`absolute -right-0.5 -bottom-0.5 h-2.5 w-2.5 rounded-full border-2 border-surface-card ${
                        auth.status === "signed_in" ? "bg-success" : "bg-warning"
                      }`}
                    />
                  </span>
                  <span className="max-w-[175px] truncate font-medium text-on-surface-variant">
                    {auth.email ?? auth.name ?? "Google"}
                  </span>
                </div>
                <button
                  type="button"
                  onClick={handleSignOut}
                  title="Sign out of Google"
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
          <div className="mt-20 flex flex-col items-center justify-center gap-3 text-sm text-on-surface-muted">
            <Loader2 className="h-5 w-5 animate-spin text-primary" />
            <span>Loading DrivePull...</span>
          </div>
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

            <section className="mt-7">
              {jobs.length === 0 ? (
                <div className="rounded-[28px] border border-outline-variant bg-surface-card/75 px-6 py-10 text-center">
                  <div className="mx-auto mb-4 flex justify-center">
                    <DrivePullMark size="md" />
                  </div>
                  <h2 className="text-base font-medium tracking-[-0.015em] text-on-surface">
                    Ready to download
                  </h2>
                  <p className="mx-auto mt-1 max-w-sm text-xs leading-relaxed text-on-surface-muted">
                    Paste any Google Drive file or folder link above to save it directly to your PC.
                  </p>

                  <div className="mx-auto mt-6 grid max-w-lg grid-cols-1 gap-2.5 text-left sm:grid-cols-3">
                    <div className="rounded-2xl bg-surface-low px-3.5 py-3">
                      <Link2 className="mb-2 h-4 w-4 text-primary" />
                      <p className="text-xs font-medium text-on-surface">1. Copy link</p>
                      <p className="mt-0.5 text-[11px] leading-snug text-on-surface-muted">
                        Copy a file or folder link from Google Drive.
                      </p>
                    </div>
                    <div className="rounded-2xl bg-surface-low px-3.5 py-3">
                      <FolderCheck className="mb-2 h-4 w-4 text-primary" />
                      <p className="text-xs font-medium text-on-surface">2. Select folder</p>
                      <p className="mt-0.5 text-[11px] leading-snug text-on-surface-muted">
                        Paste the link above and choose where to save it.
                      </p>
                    </div>
                    <div className="rounded-2xl bg-surface-low px-3.5 py-3">
                      <PauseCircle className="mb-2 h-4 w-4 text-primary" />
                      <p className="text-xs font-medium text-on-surface">3. Pause anytime</p>
                      <p className="mt-0.5 text-[11px] leading-snug text-on-surface-muted">
                        Pause, resume, or queue large downloads whenever you like.
                      </p>
                    </div>
                  </div>
                </div>
              ) : (
                <div className="space-y-6">
                  {activeJobs.length > 0 && (
                    <div className="space-y-3">
                      {sectionCount > 1 && (
                        <div className="flex items-center gap-2 px-1.5 text-xs font-medium tracking-[0.04em] text-on-surface-muted uppercase">
                          <span className="ai-energy-dot h-1.5 w-1.5 rounded-full bg-primary" />
                          <span>Downloading now</span>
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
                      <div className="flex items-center justify-between gap-2 px-1.5">
                        <span className="text-xs font-medium tracking-[0.04em] text-on-surface-muted uppercase">
                          Up next ({queuedJobs.length})
                        </span>
                        {!hasActiveDownloads && (
                          <button
                            type="button"
                            disabled={auth.status !== "signed_in" || isUpdating}
                            onClick={handleStartQueue}
                            className="ai-primary-btn inline-flex cursor-pointer items-center gap-1.5 rounded-full px-3.5 py-1.5 text-xs font-medium text-on-primary transition active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-45 disabled:shadow-none"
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

                  {orderedHistoryJobs.length > 0 && (
                    <div className="space-y-3">
                      {(sectionCount > 1 || clearableHistoryCount > 0 || showHistoryControls) && (
                        <div className="flex flex-wrap items-center justify-between gap-2 px-1.5">
                          <span className="text-xs font-medium tracking-[0.04em] text-on-surface-muted uppercase">
                            History ({orderedHistoryJobs.length})
                          </span>
                          {clearableHistoryCount > 0 && (
                            <button
                              type="button"
                              onClick={handleClearCompleted}
                              title="Remove finished downloads from this list (your saved files stay safe on your PC)"
                              className="inline-flex cursor-pointer items-center gap-1.5 rounded-full px-3 py-1 text-xs font-medium text-on-surface-muted transition hover:bg-surface-container hover:text-on-surface"
                            >
                              <Trash2 className="h-3 w-3" />
                              <span>Clear finished ({clearableHistoryCount})</span>
                            </button>
                          )}
                        </div>
                      )}

                      {showHistoryControls && (
                        <div className="flex flex-col gap-2 sm:flex-row sm:items-center sm:justify-between">
                          {/* Filter Chips */}
                          <div className="flex flex-wrap items-center gap-1.5">
                            <button
                              type="button"
                              onClick={() => {
                                setHistoryFilter("all");
                                setVisibleHistoryCount(HISTORY_PAGE_SIZE);
                              }}
                              className={`cursor-pointer rounded-full px-3.5 py-1.5 text-xs font-medium transition ${
                                historyFilter === "all"
                                  ? "bg-primary-container text-on-primary-container"
                                  : "border border-outline-variant bg-surface-card text-on-surface-variant hover:bg-surface-container"
                              }`}
                            >
                              All ({orderedHistoryJobs.length})
                            </button>

                            {attentionJobs.length > 0 && (
                              <button
                                type="button"
                                onClick={() => {
                                  setHistoryFilter("attention");
                                  setVisibleHistoryCount(HISTORY_PAGE_SIZE);
                                }}
                                className={`cursor-pointer rounded-full px-3.5 py-1.5 text-xs font-medium transition ${
                                  historyFilter === "attention"
                                    ? "bg-warning-container text-on-warning-container"
                                    : "border border-outline-variant bg-surface-card text-on-surface-variant hover:bg-surface-container"
                                }`}
                              >
                                Needs attention ({attentionJobs.length})
                              </button>
                            )}

                            {verifiedJobs.length > 0 && (
                              <button
                                type="button"
                                onClick={() => {
                                  setHistoryFilter("verified");
                                  setVisibleHistoryCount(HISTORY_PAGE_SIZE);
                                }}
                                className={`cursor-pointer rounded-full px-3.5 py-1.5 text-xs font-medium transition ${
                                  historyFilter === "verified"
                                    ? "bg-success-container text-on-success-container"
                                    : "border border-outline-variant bg-surface-card text-on-surface-variant hover:bg-surface-container"
                                }`}
                              >
                                Verified ({verifiedJobs.length})
                              </button>
                            )}
                          </div>

                          {/* Pill Search */}
                          <div className="ai-search-shell relative flex items-center rounded-full border border-outline-variant bg-surface-card sm:w-56">
                            <Search className="pointer-events-none ml-3 h-3.5 w-3.5 shrink-0 text-on-surface-muted" />
                            <input
                              type="text"
                              value={historyQuery}
                              onChange={(e) => {
                                setHistoryQuery(e.target.value);
                                setVisibleHistoryCount(HISTORY_PAGE_SIZE);
                              }}
                              placeholder="Search downloads..."
                              aria-label="Search downloads"
                              className="w-full bg-transparent py-1.5 pr-8 pl-2 text-xs text-on-surface placeholder:text-on-surface-muted focus:outline-none"
                            />
                            {historyQuery && (
                              <button
                                type="button"
                                onClick={() => {
                                  setHistoryQuery("");
                                  setVisibleHistoryCount(HISTORY_PAGE_SIZE);
                                }}
                                aria-label="Clear search"
                                className="absolute top-1/2 right-2 -translate-y-1/2 cursor-pointer rounded-full p-0.5 text-on-surface-muted transition hover:bg-surface-container hover:text-on-surface"
                              >
                                <X className="h-3.5 w-3.5" />
                              </button>
                            )}
                          </div>
                        </div>
                      )}

                      {displayedHistoryJobs.length === 0 ? (
                        <div className="rounded-[26px] border border-dashed border-outline-variant bg-surface-low/60 px-6 py-8 text-center">
                          <p className="text-sm font-medium text-on-surface">
                            No downloads match &ldquo;{historyQuery.trim()}&rdquo;
                          </p>
                          <p className="mt-1 text-xs text-on-surface-muted">
                            Please try another name or clear the search filter.
                          </p>
                          <button
                            type="button"
                            onClick={() => {
                              setHistoryQuery("");
                              setHistoryFilter("all");
                              setVisibleHistoryCount(HISTORY_PAGE_SIZE);
                            }}
                            className="mt-3 inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-surface-container px-4 py-1.5 text-xs font-medium text-on-surface transition hover:bg-surface-high"
                          >
                            <X className="h-3.5 w-3.5" />
                            <span>Clear filter</span>
                          </button>
                        </div>
                      ) : (
                        <>
                          <div className="space-y-2.5">
                            {displayedHistoryJobs.map((job) => (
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

                          {(remainingHistoryCount > 0 ||
                            (visibleHistoryCount > HISTORY_PAGE_SIZE &&
                              filteredHistoryJobs.length > HISTORY_PAGE_SIZE)) && (
                            <div className="flex items-center justify-center gap-2 pt-1">
                              {remainingHistoryCount > 0 && (
                                <button
                                  type="button"
                                  onClick={() =>
                                    setVisibleHistoryCount((c) => c + HISTORY_PAGE_SIZE)
                                  }
                                  className="inline-flex cursor-pointer items-center gap-1.5 rounded-full border border-outline-variant bg-surface-card px-4 py-1.5 text-xs font-medium text-on-surface-variant transition hover:bg-surface-container hover:text-on-surface"
                                >
                                  <ChevronDown className="h-3.5 w-3.5" />
                                  <span>
                                    {remainingHistoryCount > HISTORY_PAGE_SIZE
                                      ? `Show ${HISTORY_PAGE_SIZE} more (${remainingHistoryCount} remaining)`
                                      : `Show remaining ${remainingHistoryCount}`}
                                  </span>
                                </button>
                              )}

                              {visibleHistoryCount > HISTORY_PAGE_SIZE &&
                                filteredHistoryJobs.length > HISTORY_PAGE_SIZE && (
                                  <button
                                    type="button"
                                    onClick={() => setVisibleHistoryCount(HISTORY_PAGE_SIZE)}
                                    className="inline-flex cursor-pointer items-center gap-1 rounded-full px-3 py-1.5 text-xs font-medium text-on-surface-muted transition hover:bg-surface-container hover:text-on-surface"
                                  >
                                    <ChevronUp className="h-3.5 w-3.5" />
                                    <span>Show less</span>
                                  </button>
                                )}
                            </div>
                          )}
                        </>
                      )}
                    </div>
                  )}
                </div>
              )}
            </section>
          </>
        )}
      </main>

      {/* Quiet Grounded Footer */}
      <footer className="border-t border-outline-variant bg-surface-low/80 py-2.5 backdrop-blur-sm">
        <div className="mx-auto flex max-w-3xl items-center justify-between gap-2 px-5 text-xs text-on-surface-muted">
          <div>
            {hasActiveDownloads && (
              <span className="inline-flex items-center gap-2 rounded-full bg-primary-container px-3 py-1 text-[11px] font-medium text-on-primary-container">
                <span className="ai-energy-dot h-2 w-2 rounded-full bg-primary" />
                <span>Keeping PC awake</span>
              </span>
            )}
          </div>

          <div className="flex items-center gap-2.5">
            {updateCheckStatus && !availableUpdate && (
              <span className="text-on-surface-variant">{updateCheckStatus}</span>
            )}
            {appVersion && <span className="tabular-nums">v{appVersion}</span>}

            {availableUpdate ? (
              isUpdating ? (
                <span className="inline-flex items-center gap-1.5 rounded-full bg-primary-container px-3 py-1 text-[11px] font-medium tabular-nums text-on-primary-container">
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
                  title={
                    hasActiveDownloads
                      ? UPDATE_DISABLED_TOOLTIP
                      : `Install v${availableUpdate.version}`
                  }
                >
                  <button
                    type="button"
                    disabled={hasActiveDownloads}
                    onClick={handleInstallUpdate}
                    className="inline-flex cursor-pointer items-center gap-1.5 rounded-full bg-primary-container px-3 py-1 text-[11px] font-medium text-on-primary-container transition hover:bg-primary hover:text-on-primary disabled:cursor-not-allowed disabled:opacity-55 disabled:hover:bg-primary-container disabled:hover:text-on-primary-container"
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
                className="inline-flex cursor-pointer items-center gap-1.5 rounded-full px-2.5 py-1 font-medium text-on-surface-variant transition hover:bg-surface-container hover:text-on-surface disabled:opacity-50"
              >
                <RefreshCw className={`h-3 w-3 ${checkingUpdate ? "animate-spin" : ""}`} />
                <span>{checkingUpdate ? "Checking..." : "Check for updates"}</span>
              </button>
            )}
          </div>
        </div>
      </footer>
    </div>
  );
}
