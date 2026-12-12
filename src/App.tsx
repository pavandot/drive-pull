import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { CloudDownload, LogOut, ShieldCheck, Zap } from "lucide-react";

import { AuthGate } from "./components/AuthGate";
import { DownloadComposer } from "./components/DownloadComposer";
import { ExpiredBanner } from "./components/ExpiredBanner";
import { JobCard } from "./components/JobCard";
import type { AuthState, DownloadJob, DriveItemInfo } from "./types";

export default function App() {
  const [auth, setAuth] = useState<AuthState | null>(null);
  const [jobs, setJobs] = useState<DownloadJob[]>([]);
  const [signingIn, setSigningIn] = useState(false);
  const [authError, setAuthError] = useState<string | null>(null);
  const [composerBusy, setComposerBusy] = useState<string | null>(null);
  const [composerError, setComposerError] = useState<string | null>(null);

  useEffect(() => {
    let mounted = true;

    async function loadInitial() {
      try {
        const [authState, initialJobs] = await Promise.all([
          invoke<AuthState>("get_auth_state"),
          invoke<DownloadJob[]>("get_jobs"),
        ]);
        if (mounted) {
          setAuth(authState);
          setJobs(initialJobs);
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

    return () => {
      mounted = false;
      unlistenJobs.then((fn) => fn());
      unlistenAuth.then((fn) => fn());
    };
  }, []);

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
    setComposerError(null);
    setComposerBusy("Checking link...");

    try {
      // 1. Validate the link & fetch its exact Drive folder/file name
      const item = await invoke<DriveItemInfo>("inspect_drive_url", { url });

      // 2. Ask the user to pick a save folder fresh for every new URL
      setComposerBusy("Choose save folder...");
      const selected = await open({
        directory: true,
        multiple: false,
        title: `Choose where to save "${item.name}"`,
      });

      if (!selected || typeof selected !== "string") {
        // User closed the folder picker without choosing
        return false;
      }

      // 3. Kick off the robust rclone download immediately
      setComposerBusy("Starting...");
      await invoke<DownloadJob>("start_download", {
        url,
        destinationDir: selected,
        createSubfolder,
        item,
      });

      return true;
    } catch (err) {
      const msg = String(err);
      if (msg === "AUTH_EXPIRED") {
        setComposerError(null);
      } else {
        setComposerError(msg);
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
      await invoke("resume_download", { jobId });
    } catch (err) {
      const msg = String(err);
      if (msg !== "AUTH_EXPIRED") {
        setComposerError(msg);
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
      setComposerError(String(err));
    }
  };

  const hasActiveDownloads = jobs.some(
    (j) => j.status === "downloading" || j.status === "preparing",
  );

  const showMainWorkspace =
    auth !== null && (auth.status === "signed_in" || auth.status === "expired");

  return (
    <div className="flex min-h-screen flex-col bg-slate-50">
      {/* Top bar */}
      <header className="sticky top-0 z-10 border-b border-slate-200 bg-white/95 backdrop-blur">
        <div className="mx-auto flex max-w-3xl items-center justify-between px-5 py-3.5">
          <div className="flex items-center gap-2.5">
            <div className="flex h-9 w-9 items-center justify-center rounded-xl bg-blue-600 text-white shadow-sm">
              <CloudDownload className="h-5 w-5" />
            </div>
            <div>
              <h1 className="text-base font-bold leading-tight text-slate-900">DrivePull</h1>
              <p className="text-[11px] text-slate-500">
                Reliable Google Drive Folder Downloader
              </p>
            </div>
          </div>

          {auth && (auth.status === "signed_in" || auth.status === "expired") && (
            <div className="flex items-center gap-2.5">
              <div className="hidden items-center gap-2 rounded-full border border-slate-200 bg-slate-50 px-3 py-1 text-xs sm:flex">
                <span
                  className={`h-2 w-2 rounded-full ${
                    auth.status === "signed_in" ? "bg-emerald-500" : "bg-amber-500"
                  }`}
                />
                <span className="max-w-[200px] truncate font-medium text-slate-700">
                  {auth.email ?? "Google Account"}
                </span>
              </div>
              <button
                type="button"
                onClick={handleSignOut}
                title="Sign out"
                className="inline-flex cursor-pointer items-center gap-1.5 rounded-lg border border-slate-200 px-2.5 py-1.5 text-xs font-medium text-slate-600 transition hover:bg-slate-100 hover:text-slate-900"
              >
                <LogOut className="h-3.5 w-3.5" />
                <span>Sign out</span>
              </button>
            </div>
          )}
        </div>
      </header>

      {/* Main Content */}
      <main className="mx-auto w-full max-w-3xl flex-1 px-5 py-6">
        {auth === null ? (
          <div className="mt-16 text-center text-sm text-slate-500">
            Starting DrivePull...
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
              disabled={auth.status !== "signed_in"}
              busyLabel={composerBusy}
              error={composerError}
              onStartFromUrl={handleStartFromUrl}
              onClearError={() => setComposerError(null)}
            />

            {/* Downloads list */}
            <section className="mt-6">
              <div className="mb-3 flex items-center justify-between">
                <h2 className="text-xs font-bold uppercase tracking-wider text-slate-500">
                  Downloads {jobs.length > 0 ? `(${jobs.length})` : ""}
                </h2>
              </div>

              {jobs.length === 0 ? (
                <div className="rounded-2xl border border-dashed border-slate-300 bg-white/60 px-6 py-10 text-center">
                  <p className="text-sm font-medium text-slate-700">No downloads yet</p>
                  <p className="mt-1 text-xs text-slate-500">
                    Paste a client&apos;s Google Drive link above, click{" "}
                    <span className="font-semibold text-slate-700">Start Download</span>, and
                    choose where to save it. All folders and videos download directly — no zip
                    splitting.
                  </p>
                </div>
              ) : (
                <div className="space-y-3">
                  {jobs.map((job) => (
                    <JobCard
                      key={job.id}
                      job={job}
                      authExpired={auth.status === "expired"}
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
            </section>
          </>
        )}
      </main>

      {/* Reassuring footer */}
      <footer className="border-t border-slate-200/80 bg-white py-2.5">
        <div className="mx-auto flex max-w-3xl flex-wrap items-center justify-between gap-2 px-5 text-xs text-slate-500">
          <div className="flex items-center gap-1.5">
            <ShieldCheck className="h-3.5 w-3.5 text-emerald-600" />
            <span>Automatic checksum verification &amp; safe resume</span>
          </div>
          {hasActiveDownloads && (
            <div className="flex items-center gap-1.5 font-medium text-blue-700">
              <Zap className="h-3.5 w-3.5" />
              <span>Keeping computer awake until downloads finish</span>
            </div>
          )}
        </div>
      </footer>
    </div>
  );
}
