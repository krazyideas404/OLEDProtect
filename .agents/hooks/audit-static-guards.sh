#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-MITNC-1.0
# OLEDProtect v4.0 static security, architecture, and hygiene guardrail audit (11 checks).
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$ROOT_DIR"

FAIL=0

echo "=== OLEDProtect v4.0 Static Guardrail Audit (11 Checks) ==="

# Construct forbidden patterns dynamically so this script never contains legacy tokens verbatim.
TOK_SG="Still""Guard"
TOK_SG_LOW="still""guard"
TOK_OP_CAMEL="Oled""Protect"
TOK_OLD_TASK="OLED_Protection_""AutoMinimize"
TOK_OLD_LOG="oled_protect"".log"
TOK_OLD_PID="oled_protect"".pid"
TOK_OLD_WM="WM_""SG_"
TOK_PS="power""shell"
TOK_PWSH="pw""sh"
TOK_CMD="cmd"".exe"
TOK_SCH="sch""tasks"
TOK_MICA="Mica""Alt|Blurred""Backdrop|ui""Material"

LEGACY_RE="(${TOK_SG}|${TOK_SG_LOW}|${TOK_OP_CAMEL}|${TOK_OLD_TASK}|${TOK_OLD_LOG}|${TOK_OLD_PID}|${TOK_OLD_WM})"
SHELL_RE="\\b(${TOK_PS}|${TOK_PWSH}|${TOK_CMD}|${TOK_SCH})\\b"
HKLM_RE="(HKEY_LOCAL_MACHINE|CurrentVersion\\\\Run\\b|HKLM:)"
PII_RE="(C:\\\\Users\\\\|H:\\\\|@gmail\\.com|@hotmail\\.com|@yahoo\\.com)"

scan_targets() {
  local paths=()
  for p in crates .github README.md AGENTS.md .agents Cargo.toml .gitignore; do
    [ -e "$p" ] && paths+=("$p")
  done
  printf '%s\n' "${paths[@]}"
}

# 1. Zero legacy brand/symbol tokens across workspace
TARGETS=()
while IFS= read -r line; do TARGETS+=("$line"); done < <(scan_targets)
if rg -n "$LEGACY_RE" "${TARGETS[@]}" --glob '!.agents/hooks/audit-static-guards.sh' >/dev/null 2>&1; then
  echo "[FAIL 1/11] Legacy brand or symbol token detected:"
  rg -n "$LEGACY_RE" "${TARGETS[@]}" --glob '!.agents/hooks/audit-static-guards.sh' || true
  FAIL=1
else
  echo "[PASS 1/11] Zero legacy brand or symbol tokens"
fi

# 2. Zero script files (.ps1 / .bat / .cmd) in repository
SCRIPT_FILES="$(find . -path './.git' -prune -o -path './target' -prune -o \( -name '*.ps1' -o -name '*.bat' -o -name '*.cmd' \) -print)"
if [ -n "$SCRIPT_FILES" ]; then
  echo "[FAIL 2/11] Forbidden legacy script files present:"
  echo "$SCRIPT_FILES"
  FAIL=1
else
  echo "[PASS 2/11] Zero .ps1 / .bat / .cmd script files in repository"
fi

# 3. Zero external shell or script interpreter invocations in Rust crates & CI
if rg -n -i "$SHELL_RE" crates/ .github/ >/dev/null 2>&1; then
  echo "[FAIL 3/11] Forbidden shell/script invocation detected in crates/ or .github/:"
  rg -n -i "$SHELL_RE" crates/ .github/ || true
  FAIL=1
else
  echo "[PASS 3/11] Zero shell/script interpreter invocations in crates/ and .github/"
fi

# 4. Zero HKLM writes or HKCU\...\Run persistence
if rg -n "$HKLM_RE" crates/ >/dev/null 2>&1; then
  echo "[FAIL 4/11] Forbidden HKLM or HKCU\\...\\Run reference detected:"
  rg -n "$HKLM_RE" crates/ || true
  FAIL=1
else
  echo "[PASS 4/11] Zero HKLM or HKCU\\...\\Run references"
fi

# 5. Zero gpui linkage in oledprotect-core (0 MB GPU VRAM daemon invariant)
if rg -n '\bgpui\b|gpui_platform' crates/oledprotect-core/ >/dev/null 2>&1; then
  echo "[FAIL 5/11] oledprotect-core imports gpui (violates 0 MB GPU VRAM invariant):"
  rg -n '\bgpui\b|gpui_platform' crates/oledprotect-core/ || true
  FAIL=1
else
  echo "[PASS 5/11] Zero gpui imports in oledprotect-core"
fi

# 6. Zero raw hex color literals in oledprotect-ui outside theme.rs
if rg -n '0x[0-9A-Fa-f_]{6,}' crates/oledprotect-ui/src/ --glob '!theme.rs' >/dev/null 2>&1; then
  echo "[FAIL 6/11] Raw hex color literal found outside crates/oledprotect-ui/src/theme.rs:"
  rg -n '0x[0-9A-Fa-f_]{6,}' crates/oledprotect-ui/src/ --glob '!theme.rs' || true
  FAIL=1
else
  echo "[PASS 6/11] Zero raw hex color literals outside theme.rs"
fi

# 7. Pure #000000 OLED Black only (zero Mica/Acrylic material switchers in UI)
if rg -n -i "$TOK_MICA" crates/oledprotect-ui/src/ >/dev/null 2>&1; then
  echo "[FAIL 7/11] Legacy Mica/Acrylic/uiMaterial reference detected in UI:"
  rg -n -i "$TOK_MICA" crates/oledprotect-ui/src/ || true
  FAIL=1
else
  echo "[PASS 7/11] Pure #000000 OLED Black only (zero Mica/Acrylic switchers)"
fi

# 8. Zero synchronous save_to_file calls on UI thread
if rg -n 'save_to_file\s*\(' crates/oledprotect-ui/src/ >/dev/null 2>&1; then
  echo "[FAIL 8/11] Synchronous save_to_file() called in UI crate (must use off-thread ConfigWriter):"
  rg -n 'save_to_file\s*\(' crates/oledprotect-ui/src/ || true
  FAIL=1
else
  echo "[PASS 8/11] Zero synchronous save_to_file() calls in UI crate"
fi

# 9. Every unsafe block/impl/fn in crates/ must carry a // SAFETY: comment within 3 preceding lines
UNSAFE_MISSING=0
while IFS= read -r rsfile; do
  while IFS=: read -r lineno _; do
    start=$((lineno > 3 ? lineno - 3 : 1))
    if ! sed -n "${start},${lineno}p" "$rsfile" | grep -q "SAFETY:"; then
      echo "[FAIL 9/11] Missing // SAFETY: comment near unsafe at ${rsfile}:${lineno}"
      UNSAFE_MISSING=1
    fi
  done < <(rg -n '^\s*[^/].*\bunsafe\s*(\{|impl\b|fn\b)' "$rsfile" || true)
done < <(find crates -name '*.rs' -type f | sort)
if [ "$UNSAFE_MISSING" -ne 0 ]; then
  FAIL=1
else
  echo "[PASS 9/11] Every unsafe block in crates/ documents // SAFETY:"
fi

# 10. Every .rs file in crates/ must start with SPDX-License-Identifier: LicenseRef-MITNC-1.0
SPDX_MISSING=0
while IFS= read -r rsfile; do
  if ! head -n 3 "$rsfile" | grep -q "SPDX-License-Identifier: LicenseRef-MITNC-1.0"; then
    echo "[FAIL 10/11] Missing SPDX header in ${rsfile}"
    SPDX_MISSING=1
  fi
done < <(find crates -name '*.rs' -type f | sort)
if [ "$SPDX_MISSING" -ne 0 ]; then
  FAIL=1
else
  echo "[PASS 10/11] Every .rs file in crates/ has SPDX header"
fi

# 11. Zero PII or hardcoded local paths
if rg -n -i "$PII_RE" "${TARGETS[@]}" --glob '!.agents/hooks/audit-static-guards.sh' >/dev/null 2>&1; then
  echo "[FAIL 11/11] Potential PII or hardcoded local path detected:"
  rg -n -i "$PII_RE" "${TARGETS[@]}" --glob '!.agents/hooks/audit-static-guards.sh' || true
  FAIL=1
else
  echo "[PASS 11/11] Zero PII or hardcoded personal paths"
fi

exit "$FAIL"
