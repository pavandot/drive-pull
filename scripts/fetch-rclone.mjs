#!/usr/bin/env node
/**
 * Downloads the official rclone binary for Tauri's externalBin sidecar.
 *
 * Usage:
 *   node scripts/fetch-rclone.mjs                 # auto-detect host platform
 *   node scripts/fetch-rclone.mjs --target windows
 *   node scripts/fetch-rclone.mjs --target linux
 *   node scripts/fetch-rclone.mjs --force
 */

import fs from "node:fs";
import path from "node:path";
import os from "node:os";
import { execFileSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const RCLONE_VERSION = "v1.69.1";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const BINARIES_DIR = path.resolve(__dirname, "..", "src-tauri", "binaries");

const TARGETS = {
  linux: {
    archive: `rclone-${RCLONE_VERSION}-linux-amd64.zip`,
    innerBinary: `rclone-${RCLONE_VERSION}-linux-amd64/rclone`,
    outputName: "rclone-x86_64-unknown-linux-gnu",
    executable: true,
  },
  windows: {
    archive: `rclone-${RCLONE_VERSION}-windows-amd64.zip`,
    innerBinary: `rclone-${RCLONE_VERSION}-windows-amd64/rclone.exe`,
    outputName: "rclone-x86_64-pc-windows-msvc.exe",
    executable: false,
  },
  "macos-arm64": {
    archive: `rclone-${RCLONE_VERSION}-osx-arm64.zip`,
    innerBinary: `rclone-${RCLONE_VERSION}-osx-arm64/rclone`,
    outputName: "rclone-aarch64-apple-darwin",
    executable: true,
  },
  "macos-x64": {
    archive: `rclone-${RCLONE_VERSION}-osx-amd64.zip`,
    innerBinary: `rclone-${RCLONE_VERSION}-osx-amd64/rclone`,
    outputName: "rclone-x86_64-apple-darwin",
    executable: true,
  },
};

function detectHostTarget() {
  const platform = process.platform;
  const arch = process.arch;
  if (platform === "win32") return "windows";
  if (platform === "linux") return "linux";
  if (platform === "darwin") return arch === "arm64" ? "macos-arm64" : "macos-x64";
  throw new Error(`Unsupported platform: ${platform} (${arch})`);
}

function parseArgs() {
  const args = process.argv.slice(2);
  let target = null;
  let force = false;
  for (let i = 0; i < args.length; i++) {
    if (args[i] === "--target" && args[i + 1]) {
      target = args[++i];
    } else if (args[i] === "--force") {
      force = true;
    }
  }
  return { target: target || detectHostTarget(), force };
}

function extractZip(zipPath, destDir) {
  if (process.platform === "win32") {
    execFileSync(
      "powershell",
      [
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        `Expand-Archive -LiteralPath '${zipPath.replace(/'/g, "''")}' -DestinationPath '${destDir.replace(/'/g, "''")}' -Force`,
      ],
      { stdio: "inherit" },
    );
    return;
  }

  try {
    execFileSync("unzip", ["-o", "-q", zipPath, "-d", destDir], { stdio: "inherit" });
  } catch {
    execFileSync("python3", ["-m", "zipfile", "-e", zipPath, destDir], { stdio: "inherit" });
  }
}

async function main() {
  const { target, force } = parseArgs();
  const spec = TARGETS[target];
  if (!spec) {
    console.error(`Unknown target "${target}". Valid targets: ${Object.keys(TARGETS).join(", ")}`);
    process.exit(1);
  }

  fs.mkdirSync(BINARIES_DIR, { recursive: true });
  const outputPath = path.join(BINARIES_DIR, spec.outputName);

  if (!force && fs.existsSync(outputPath)) {
    console.log(`rclone binary already present at ${outputPath} (use --force to re-download)`);
    return;
  }

  const downloadUrl = `https://downloads.rclone.org/${RCLONE_VERSION}/${spec.archive}`;
  console.log(`Downloading rclone ${RCLONE_VERSION} for ${target}...`);
  console.log(`  URL: ${downloadUrl}`);

  const response = await fetch(downloadUrl);
  if (!response.ok) {
    throw new Error(`Failed to download ${downloadUrl}: HTTP ${response.status}`);
  }

  const tmpDir = fs.mkdtempSync(path.join(os.tmpdir(), "rclone-fetch-"));
  const zipPath = path.join(tmpDir, spec.archive);
  const extractDir = path.join(tmpDir, "extracted");

  try {
    const buffer = Buffer.from(await response.arrayBuffer());
    fs.writeFileSync(zipPath, buffer);
    fs.mkdirSync(extractDir, { recursive: true });

    console.log("Extracting archive...");
    extractZip(zipPath, extractDir);

    const extractedBin = path.join(extractDir, spec.innerBinary);
    if (!fs.existsSync(extractedBin)) {
      throw new Error(`Expected binary not found inside archive: ${extractedBin}`);
    }

    fs.copyFileSync(extractedBin, outputPath);
    if (spec.executable && process.platform !== "win32") {
      fs.chmodSync(outputPath, 0o755);
    }
    console.log(`✓ Saved rclone sidecar to ${outputPath}`);
  } finally {
    fs.rmSync(tmpDir, { recursive: true, force: true });
  }
}

main().catch((err) => {
  console.error(err);
  process.exit(1);
});
