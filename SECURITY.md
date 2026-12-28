# Security Policy

## Reporting a Vulnerability

Please report suspected security vulnerabilities privately rather than opening a public GitHub issue:

- **Email:** `siddhesh.sinha.ug.official1@gmail.com` (subject: `[DJ Brain Studio Security] ...`)
- **GitHub:** Use *Security -> Report a vulnerability* if enabled on the repository.

Please include the app version (`dj-brain.exe probe`), OS version, and minimal reproduction steps. Scrub any personal music paths or local filenames before sharing logs.

## Security Design Summary

- **Offline-first:** Zero telemetry, zero cloud uploads, zero remote API calls at runtime.
- **Path confinement:** Relative library paths are normalized to Unicode NFC / POSIX slashes and validated against `..`, `%5c`, `%2f`, URI schemes, absolute paths, and control characters before filesystem access.
- **Spreadsheet formula neutralization:** Exported `.csv` and `.xlsx` cells starting with `=`, `+`, `-`, `@`, `\t`, or `\r` are prefixed with `'` to prevent formula injection.
- **Panic-safe FFI:** All `extern "C"` entrypoints in `dj_brain_engine.dll` wrap execution in `std::panic::catch_unwind`.
- **No dynamic code execution:** Zero Python interpreters, zero shell subprocesses, zero external FFmpeg command invocations.
