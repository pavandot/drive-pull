#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IMAGE_NAME="drive-pull-win-builder:latest"
HOST_UID="$(id -u)"
HOST_GID="$(id -g)"

cd "$ROOT_DIR"

echo "==> 1. Ensuring Windows rclone.exe sidecar is downloaded..."
node scripts/fetch-rclone.mjs --target windows

echo "==> 2. Building frontend (dist/)..."
npm run build

echo "==> 3. Preparing local Windows cross-compiler Docker image ($IMAGE_NAME)..."
docker build -f scripts/Dockerfile.windows -t "$IMAGE_NAME" scripts

echo "==> 4. Cross-compiling Windows binary & NSIS installer (x86_64-pc-windows-msvc)..."
docker run --rm \
  -v "$ROOT_DIR:/work" \
  -v "drive-pull-cargo-registry:/usr/local/cargo/registry" \
  -v "drive-pull-cargo-git:/usr/local/cargo/git" \
  -v "drive-pull-xwin-cache:/root/.cache/cargo-xwin" \
  -e "GOOGLE_CLIENT_ID=${GOOGLE_CLIENT_ID:-}" \
  -e "GOOGLE_CLIENT_SECRET=${GOOGLE_CLIENT_SECRET:-}" \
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
    PORTABLE_DIR="$OUT_DIR/portable-staging"
    rm -rf "$PORTABLE_DIR"
    mkdir -p "$PORTABLE_DIR/DrivePull"
    cp "$OUT_DIR/drive-pull.exe" "$PORTABLE_DIR/DrivePull/DrivePull.exe"
    cp "/work/src-tauri/binaries/rclone-x86_64-pc-windows-msvc.exe" "$PORTABLE_DIR/DrivePull/rclone.exe"
    (cd "$PORTABLE_DIR" && zip -q -r "$OUT_DIR/bundle/nsis/DrivePull_${VERSION}_x64-portable.zip" DrivePull)
    rm -rf "$PORTABLE_DIR"
    chown -R "$HOST_UID:$HOST_GID" /work/src-tauri/target/x86_64-pc-windows-msvc || true
  '

echo "==> 5. Build artifacts ready:"
ls -lh "$ROOT_DIR/src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis/"
