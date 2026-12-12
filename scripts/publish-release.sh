#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT_DIR"

VERSION="$(node -p 'require("./package.json").version')"
TAG="v${VERSION}"
NSIS_DIR="$ROOT_DIR/src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis"
SETUP_EXE="$NSIS_DIR/DrivePull_${VERSION}_x64-setup.exe"
SETUP_SIG="${SETUP_EXE}.sig"
PORTABLE_ZIP="$NSIS_DIR/DrivePull_${VERSION}_x64-portable.zip"
LATEST_JSON="$NSIS_DIR/latest.json"

export RELEASE_NOTES="${RELEASE_NOTES:-DrivePull ${TAG} update with improvements and fixes.}"

echo "==> Building signed Windows release for ${TAG}..."
bash "$ROOT_DIR/scripts/build-windows-local.sh"

for f in "$SETUP_EXE" "$SETUP_SIG" "$PORTABLE_ZIP" "$LATEST_JSON"; do
  if [[ ! -f "$f" ]]; then
    echo "ERROR: Expected release artifact missing: $f" >&2
    exit 1
  fi
done

echo "==> Publishing GitHub Release ${TAG}..."
gh release create "$TAG" \
  "$SETUP_EXE" \
  "$SETUP_SIG" \
  "$PORTABLE_ZIP" \
  "$LATEST_JSON" \
  --title "DrivePull ${TAG} (Windows)" \
  --notes "${RELEASE_NOTES}"

echo "✓ Published ${TAG} — existing DrivePull installations will automatically detect this update!"
