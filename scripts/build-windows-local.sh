#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IMAGE_NAME="drive-pull-win-builder:latest"
HOST_UID="$(id -u)"
HOST_GID="$(id -g)"
DEFAULT_KEY_FILE="${HOME}/.tauri/drive-pull.key"
DEFAULT_OAUTH_ENV="${HOME}/.tauri/drive-pull-oauth.env"
GITHUB_REPO="${GITHUB_REPO:-pavandot/drive-pull}"

cd "$ROOT_DIR"

# Auto-load local Google OAuth env file if present (never committed to git)
if [[ -z "${GOOGLE_CLIENT_ID:-}" && -f "$DEFAULT_OAUTH_ENV" ]]; then
  set -a
  # shellcheck disable=SC1090
  source "$DEFAULT_OAUTH_ENV"
  set +a
fi

# Load Tauri updater signing private key from env or ~/.tauri/drive-pull.key
SIGNING_KEY="${TAURI_SIGNING_PRIVATE_KEY:-}"
if [[ -z "$SIGNING_KEY" && -f "$DEFAULT_KEY_FILE" ]]; then
  SIGNING_KEY="$(cat "$DEFAULT_KEY_FILE")"
fi

if [[ -z "$SIGNING_KEY" ]]; then
  echo "WARNING: TAURI_SIGNING_PRIVATE_KEY not set and $DEFAULT_KEY_FILE not found."
  echo "         Updater signature (.sig) and latest.json will NOT be generated."
fi

echo "==> 1. Ensuring Windows rclone.exe sidecar is downloaded..."
node scripts/fetch-rclone.mjs --target windows

echo "==> 2. Building frontend (dist/)..."
npm run build

echo "==> 3. Preparing local Windows cross-compiler Docker image ($IMAGE_NAME)..."
docker build -f scripts/Dockerfile.windows -t "$IMAGE_NAME" scripts

echo "==> 4. Cross-compiling Windows binary & signed NSIS installer (x86_64-pc-windows-msvc)..."
docker run --rm \
  -v "$ROOT_DIR:/work" \
  -v "drive-pull-cargo-registry:/usr/local/cargo/registry" \
  -v "drive-pull-cargo-git:/usr/local/cargo/git" \
  -v "drive-pull-xwin-cache:/root/.cache/cargo-xwin" \
  -e "GOOGLE_CLIENT_ID=${GOOGLE_CLIENT_ID:-}" \
  -e "GOOGLE_CLIENT_SECRET=${GOOGLE_CLIENT_SECRET:-}" \
  -e "TAURI_SIGNING_PRIVATE_KEY=${SIGNING_KEY}" \
  -e "TAURI_SIGNING_PRIVATE_KEY_PASSWORD=${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" \
  -e "RELEASE_NOTES=${RELEASE_NOTES:-Bug fixes and improvements.}" \
  -e "GITHUB_REPO=${GITHUB_REPO}" \
  -e "HOST_UID=$HOST_UID" \
  -e "HOST_GID=$HOST_GID" \
  -e "XWIN_ACCEPT_LICENSE=yes" \
  "$IMAGE_NAME" \
  bash -c '
    set -euo pipefail
    tauri build \
      --runner cargo-xwin \
      --target x86_64-pc-windows-msvc \
      --bundles nsis \
      --config "{\"build\":{\"beforeBuildCommand\":\"\"}}"

    VERSION=$(node -p "require(\"./package.json\").version")
    OUT_DIR="/work/src-tauri/target/x86_64-pc-windows-msvc/release"
    NSIS_DIR="$OUT_DIR/bundle/nsis"
    PORTABLE_DIR="$OUT_DIR/portable-staging"

    rm -rf "$PORTABLE_DIR"
    mkdir -p "$PORTABLE_DIR/DrivePull"
    cp "$OUT_DIR/drive-pull.exe" "$PORTABLE_DIR/DrivePull/DrivePull.exe"
    cp "/work/src-tauri/binaries/rclone-x86_64-pc-windows-msvc.exe" "$PORTABLE_DIR/DrivePull/rclone.exe"
    (cd "$PORTABLE_DIR" && zip -q -r "$NSIS_DIR/DrivePull_${VERSION}_x64-portable.zip" DrivePull)
    rm -rf "$PORTABLE_DIR"

    # Generate Tauri updater latest.json if the installer signature was produced
    SETUP_EXE="$NSIS_DIR/DrivePull_${VERSION}_x64-setup.exe"
    SETUP_SIG="${SETUP_EXE}.sig"
    if [[ -f "$SETUP_SIG" ]]; then
      node -e "
        const fs = require(\"fs\");
        const version = process.argv[1];
        const sig = fs.readFileSync(process.argv[2], \"utf8\").trim();
        const repo = process.env.GITHUB_REPO || \"pavandot/drive-pull\";
        const notes = process.env.RELEASE_NOTES || \"Bug fixes and improvements.\";
        const manifest = {
          version,
          notes,
          pub_date: new Date().toISOString(),
          platforms: {
            \"windows-x86_64\": {
              signature: sig,
              url: \`https://github.com/\${repo}/releases/download/v\${version}/DrivePull_\${version}_x64-setup.exe\`,
            },
          },
        };
        fs.writeFileSync(process.argv[3], JSON.stringify(manifest, null, 2) + \"\\n\");
      " "$VERSION" "$SETUP_SIG" "$NSIS_DIR/latest.json"
      echo "✓ Generated signed updater manifest: $NSIS_DIR/latest.json"
    fi

    chown -R "$HOST_UID:$HOST_GID" /work/src-tauri/target || true
  '

echo "==> 5. Build artifacts ready:"
ls -lh "$ROOT_DIR/src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis/"
