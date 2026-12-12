# DrivePull

A simple, rock-solid Windows desktop app for downloading large Google Drive folders (like client event videos) without Chrome zip-splitting, timeouts, or corrupted files.

Powered under the hood by an embedded [`rclone`](https://rclone.org/) sidecar inside a native Tauri v2 desktop app.

---

## What Your Friend Sees

1. **Install once:** Run `DrivePull_0.1.0_x64-setup.exe` (no terminal, no extra tools, no configuration).
2. **Sign in with Google:** One click opens their default browser (where they're already logged in). If the session ever expires later, a clear banner prompts **"Click here to sign in again"** and resumes automatically.
3. **Paste Link → Choose Save Folder → Download:**
   - Paste any Google Drive folder or file link and click **Start Download**.
   - Windows asks where to save it (fresh for every new client link).
   - Files and subfolders download directly with automatic MD5 verification, resume across Wi-Fi drops or restarts, disk-space pre-check, and Windows sleep prevention.

---

## One-Time Setup: Google OAuth Credentials (3 Minutes)

To give your friend fast, reliable downloads without hitting shared rate limits, create a free Google Cloud Desktop OAuth Client ID once:

1. Go to [Google Cloud Console](https://console.cloud.google.com/) and create a project (e.g. `DrivePull`).
2. Open **APIs & Services → Library**, search for **Google Drive API**, and click **Enable**.
3. Open **APIs & Services → OAuth consent screen** (or **Google Auth Platform**):
   - Choose **External** (or **Internal** if your friend uses a Google Workspace business email — Internal tokens never expire!).
   - Fill in App Name (`DrivePull`) and support email.
   - Under **Scopes**, add `.../auth/drive.readonly`, `.../auth/userinfo.email`, and `.../auth/userinfo.profile`.
   - Under **Test users** (if External), add your friend's Gmail address (and your own for testing).
4. Open **APIs & Services → Credentials → Create Credentials → OAuth client ID**:
   - Application type: **Desktop app**
   - Name: `DrivePull Windows`
   - Copy the **Client ID** and **Client Secret**.

> **Note about 7-day expiry (Personal Gmail accounts):** For External apps in Testing mode, Google refreshes tokens for 7 days. When a token expires, DrivePull detects it immediately and shows a one-click **"Click here to sign in again"** banner that opens their default browser and resumes paused downloads cleanly.

---

## Building & Publishing Signed Windows Updates Locally (from Linux via Docker)

DrivePull includes built-in **one-click automatic updates** powered by `tauri-plugin-updater` and GitHub Releases (`latest.json`).

Whenever you want to ship a new version to your friend:

1. Bump `"version"` in `package.json`, `src-tauri/Cargo.toml`, and `src-tauri/tauri.conf.json`.
2. Commit & push your changes.
3. Run the one-command signed local build & release publisher:

```bash
# Optional: pass GOOGLE_CLIENT_ID / GOOGLE_CLIENT_SECRET to bake OAuth credentials in
RELEASE_NOTES="What changed in this update" npm run release:windows
```

This automatically signs the NSIS installer using `~/.tauri/drive-pull.key`, generates `latest.json`, and publishes the GitHub Release. Existing DrivePull installations detect the new version automatically on launch (or via **Check for updates**) and install & restart with one click.

To build locally without publishing yet:

```bash
GOOGLE_CLIENT_ID="your-id" GOOGLE_CLIENT_SECRET="your-secret" npm run build:windows-local
```

Outputs are written to `src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis/`:
- `DrivePull_<version>_x64-setup.exe` (+ `.sig` signature & `latest.json`)
- `DrivePull_<version>_x64-portable.zip` (portable folder with `DrivePull.exe` + `rclone.exe`)

## Building the Windows `.exe` Installer on GitHub Actions

This repo includes a GitHub Actions workflow (`.github/workflows/build-windows.yml`) that bundles `rclone.exe` and compiles the Windows installer automatically:

1. In your GitHub repo (`Settings → Secrets and variables → Actions`), add two **Repository secrets**:
   - `GOOGLE_CLIENT_ID`
   - `GOOGLE_CLIENT_SECRET`
2. Go to the **Actions** tab → **Build Windows Installer** → click **Run workflow**.
3. When it finishes (~5 minutes), download the **`DrivePull-Windows-Installer`** artifact and send the `.exe` installer to your friend!

---

## Local Development (Linux / Windows / macOS)

```bash
# 1. Install frontend packages
npm install

# 2. Download the official rclone binary for your OS
npm run fetch-rclone

# 3. Run in development mode (optional: pass your OAuth env vars, or paste them in the app's first-run setup card)
GOOGLE_CLIENT_ID="your-id" GOOGLE_CLIENT_SECRET="your-secret" npm run tauri dev
```
