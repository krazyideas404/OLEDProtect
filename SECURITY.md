# Security Policy

## Supported Versions

Security fixes are provided for the latest release line on `main`.

| Version | Supported |
| ------- | --------- |
| `v4.x`  | Yes       |
| `< v4`  | No        |

## Reporting a Vulnerability

Please **do not** report security vulnerabilities through public GitHub issues.

Instead, use [GitHub Private Vulnerability Reporting](https://github.com/krazyideas404/OLEDProtect/security/advisories/new) to submit a confidential report with:
- A clear description of the vulnerability and potential impact.
- Minimal steps to reproduce (or a proof of concept).
- Affected distribution mode (`OLEDProtect-Setup.exe` or `OLEDProtect-Portable.exe`) and Windows version.

## Security Design Principles

OLEDProtect is built with strict system-safety invariants:
- Native pure-Rust Win32/COM APIs only (zero external shell scripts or interpreters).
- Zero `HKLM` or `HKCU\...\Run` registry modifications; Portable mode makes zero OS integration writes.
- Zero log files created by default (opt-in `--debug` / Debug Mode only).
- Release binaries ship with verified `SHA256SUMS.txt` checksums.
