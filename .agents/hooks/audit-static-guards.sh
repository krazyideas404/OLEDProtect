#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-MITNC-1.0
# Fast static guardrail audit for StillGuard (run locally by Coordinator & Phase 3 QA Reviewer).
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

FAIL=0

echo "=== StillGuard Static Guardrail Audit ==="

# 1. Zero HKLM writes or HKCU\...\Run persistence
if rg -n "HKEY_LOCAL_MACHINE|CurrentVersion\\\\Run\\b|HKLM:" src/ scripts/ >/dev/null 2>&1; then
  echo "[FAIL] Forbidden HKLM or HKCU\\...\\Run reference detected:"
  rg -n "HKEY_LOCAL_MACHINE|CurrentVersion\\\\Run\\b|HKLM:" src/ scripts/ || true
  FAIL=1
else
  echo "[PASS] Zero HKLM or HKCU\\...\\Run references"
fi

# 2. Zero gpui linkage in non-UI daemon modules
if rg -n "\\bgpui\\b|gpui_platform" src/config.rs src/engine.rs src/platform.rs src/tray.rs src/installer.rs src/ipc.rs 2>/dev/null; then
  echo "[FAIL] Daemon/core module imports gpui (violates 0 MB VRAM invariant)"
  FAIL=1
else
  echo "[PASS] Zero gpui imports in 0 MB VRAM daemon/core modules"
fi

# 3. Zero raw hex literals in src/ui/ outside theme.rs & tokens.rs
if rg -n "0x[0-9A-Fa-f_]{6,}" src/ui/ --glob '!theme.rs' --glob '!tokens.rs' >/dev/null 2>&1; then
  echo "[FAIL] Raw hex color literal found outside src/ui/theme.rs:"
  rg -n "0x[0-9A-Fa-f_]{6,}" src/ui/ --glob '!theme.rs' --glob '!tokens.rs' || true
  FAIL=1
else
  echo "[PASS] Zero raw hex color literals outside src/ui/theme.rs"
fi

# 4. Zero PII / hardcoded user paths
PII_PATTERN="(C:\\\\Users\\\\|H:\\\\|@gmail\\.com|@hotmail\\.com|@yahoo\\.com)"
if rg -n -i "$PII_PATTERN" src/ scripts/ README.md config.json Cargo.toml AGENTS.md .github/ Build.bat Install.bat Settings.bat Uninstall.bat CheckStatus.bat >/dev/null 2>&1; then
  echo "[FAIL] Potential PII or hardcoded local path detected:"
  rg -n -i "$PII_PATTERN" src/ scripts/ README.md config.json Cargo.toml AGENTS.md .github/ Build.bat Install.bat Settings.bat Uninstall.bat CheckStatus.bat || true
  FAIL=1
else
  echo "[PASS] Zero PII or hardcoded personal paths"
fi

exit "$FAIL"
