#!/usr/bin/env python3
"""Deterministic repository hygiene, PII/secret leak, SHA-pin, and SPDX license gate.

Uses Python 3.11+ standard library only (zero third-party pip packages).
"""

from __future__ import annotations

import json
import pathlib
import re
import subprocess
import sys
import tomllib

REPO_ROOT = pathlib.Path(__file__).resolve().parent.parent

ALLOWED_PATH_USERS = {
    "you",
    "yourname",
    "username",
    "user",
    "alex",
    "runneradmin",
}

ALLOWED_PUBLIC_EMAILS = {
    "siddhesh.sinha.ug.official1@gmail.com",
}

FORBIDDEN_PATH_PATTERNS = [
    re.compile(r"(^|/)\.idea(/|$)", re.I),
    re.compile(r"\.iml$", re.I),
    re.compile(r"(^|/)\.gem" + r"ini(/|$)", re.I),
    re.compile(r"(^|/)\.DS_Store$", re.I),
    re.compile(r"\.pdb$", re.I),
    re.compile(r"(^|/)native/target(/|$)", re.I),
    re.compile(r"(^|/)build(/|$)", re.I),
    re.compile(r"(^|/)\.env(\.|$)", re.I),
    re.compile(r"(^|/)\.epistemic(/|$)", re.I),
]

BINARY_SUFFIXES = {
    ".png", ".jpg", ".jpeg", ".ico", ".otf", ".ttf", ".woff", ".woff2",
    ".dll", ".exe", ".lib", ".zip", ".pdf", ".wav", ".flac", ".m4a", ".mp3", ".xlsx",
}

SECRET_PATTERNS = [
    ("github_token", re.compile(r"\b(?:gh" + r"[pousr]_[A-Za-z0-9]{20,}|github_" + r"pat_[A-Za-z0-9_]{20,})")),
    ("aws_key", re.compile(r"\bAK" + r"IA[0-9A-Z]{16}\b")),
    ("private_key", re.compile(r"-----BEGIN [A-Z0-9 ]*PRI" + r"VATE KEY-----")),
]

WIN_USER_PATH_RE = re.compile(r"[A-Za-z]:[/\\]{1,2}Users[/\\]{1,2}([^/\\\s\"'`<>|]+)", re.I)
UNIX_USER_PATH_RE = re.compile(r"(?:^|[\s\"'`(])/(?:Users|home)/([^/\s\"'`)<>]+)")
PRIVATE_LIB_RE = re.compile(r"(?:DJ_Library|brother what|music_dsp_env)", re.I)
EMAIL_RE = re.compile(r"\b[A-Za-z0-9_.+-]+@([A-Za-z0-9-]+\.[A-Za-z0-9-.]+)\b")
AGENT_LEAK_RE = re.compile(r"\.gem" + r"ini[/\\]|anti" + r"gravity[/\\]brain", re.I)
UNPINNED_ACTION_RE = re.compile(r"^\s*-?\s*uses:\s*([A-Za-z0-9_.\-]+/[A-Za-z0-9_.\-/]+)@([^\s#]+)", re.M)
SHA40_RE = re.compile(r"^[0-9a-f]{40}$", re.I)


def run_cmd(cmd: list[str], cwd: pathlib.Path | None = None) -> str:
    proc = subprocess.run(
        cmd,
        cwd=str(cwd) if cwd else None,
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        check=False,
    )
    if proc.returncode != 0:
        raise RuntimeError(f"Command failed ({proc.returncode}): {' '.join(cmd)}\n{proc.stderr}")
    return proc.stdout


def list_repo_files() -> list[str]:
    out = run_cmd(
        ["git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"],
        cwd=REPO_ROOT,
    )
    return sorted({p for p in out.split("\x00") if p})


def parse_spdx_tokens(expr: str) -> list[str]:
    token_re = re.compile(r"\s*(?:(\()|(\))|([A-Za-z0-9.+-]+))")
    tokens: list[str] = []
    pos = 0
    while pos < len(expr):
        if expr[pos:].strip() == "":
            break
        m = token_re.match(expr, pos)
        if not m:
            raise ValueError(f"Unexpected char in SPDX expression: {expr!r}")
        tokens.append(m.group(1) or m.group(2) or m.group(3))
        pos = m.end()
    return tokens


def eval_spdx_expr(expr: str, allowed: set[str]) -> bool:
    # Normalize legacy slash-separated SPDX (e.g. "MIT/Apache-2.0") to valid SPDX OR expressions.
    normalized = re.sub(r"(?<=[A-Za-z0-9.+-])/(?=[A-Za-z0-9.+-])", " OR ", expr)
    tokens = parse_spdx_tokens(normalized)
    pos = 0

    def parse_or() -> bool:
        nonlocal pos
        val = parse_and()
        while pos < len(tokens) and tokens[pos] == "OR":
            pos += 1
            rhs = parse_and()
            val = val or rhs
        return val

    def parse_and() -> bool:
        nonlocal pos
        val = parse_atom()
        while pos < len(tokens) and tokens[pos] == "AND":
            pos += 1
            rhs = parse_atom()
            val = val and rhs
        return val

    def parse_atom() -> bool:
        nonlocal pos
        if pos >= len(tokens):
            raise ValueError(f"Unexpected end of SPDX expression: {expr!r}")
        tok = tokens[pos]
        if tok == "(":
            pos += 1
            val = parse_or()
            if pos >= len(tokens) or tokens[pos] != ")":
                raise ValueError(f"Missing ')' in SPDX expression: {expr!r}")
            pos += 1
            return val
        if tok in ("AND", "OR", "WITH"):
            raise ValueError(f"Unexpected operator {tok!r} in SPDX expression: {expr!r}")
        pos += 1
        ok = tok in allowed
        if pos < len(tokens) and tokens[pos] == "WITH":
            pos += 1
            if pos >= len(tokens):
                raise ValueError(f"Missing exception after WITH in SPDX expression: {expr!r}")
            exc = tokens[pos]
            pos += 1
            ok = ok and exc in {"LLVM-exception", "GCC-exception-3.1"}
        return ok

    res = parse_or()
    if pos != len(tokens):
        raise ValueError(f"Unexpected trailing token in SPDX: {expr!r}")
    return res


def check_paths_and_content(files: list[str], errors: list[str]) -> None:
    for rel in files:
        norm = rel.replace("\\", "/")
        for rx in FORBIDDEN_PATH_PATTERNS:
            if rx.search(norm):
                errors.append(f"[PATH] Forbidden file: {norm}")
        p = REPO_ROOT / norm
        if not p.is_file() or p.suffix.lower() in BINARY_SUFFIXES:
            continue
        raw = p.read_bytes()
        if b"\x00" in raw[:4096]:
            continue
        text = raw.decode("utf-8", errors="ignore")

        for m in WIN_USER_PATH_RE.finditer(text):
            if m.group(1).strip().lower() not in ALLOWED_PATH_USERS:
                ln = text.count("\n", 0, m.start()) + 1
                errors.append(f"[PII_PATH] {norm}:{ln} exposes Windows user path ({m.group(0)})")
        for m in UNIX_USER_PATH_RE.finditer(text):
            if m.group(1).strip().lower() not in ALLOWED_PATH_USERS:
                ln = text.count("\n", 0, m.start()) + 1
                errors.append(f"[PII_PATH] {norm}:{ln} exposes Unix user path ({m.group(0).strip()})")
        if norm != "scripts/check_repo_hygiene.py":
            for m in PRIVATE_LIB_RE.finditer(text):
                ln = text.count("\n", 0, m.start()) + 1
                errors.append(f"[PRIVATE_REF] {norm}:{ln} mentions private directory/env ({m.group(0)})")
        for m in AGENT_LEAK_RE.finditer(text):
            ln = text.count("\n", 0, m.start()) + 1
            errors.append(f"[AGENT_LEAK] {norm}:{ln} references local agent directory")
        for kind, rx in SECRET_PATTERNS:
            for m in rx.finditer(text):
                ln = text.count("\n", 0, m.start()) + 1
                errors.append(f"[SECRET:{kind}] {norm}:{ln} matched secret pattern")
        for m in EMAIL_RE.finditer(text):
            full_email = m.group(0).lower()
            domain = m.group(1).lower()
            if full_email not in ALLOWED_PUBLIC_EMAILS and domain not in (
                "users.noreply.github.com", "example.com", "example.org", "fsf.org",
            ):
                ln = text.count("\n", 0, m.start()) + 1
                errors.append(f"[PII_EMAIL] {norm}:{ln} contains email ({m.group(0)})")
        if norm.startswith(".github/workflows/") and norm.endswith((".yml", ".yaml")):
            for m in UNPINNED_ACTION_RE.finditer(text):
                if not SHA40_RE.match(m.group(2)):
                    errors.append(f"[GH_ACTION] {norm} uses unpinned action {m.group(1)}@{m.group(2)}")


def check_rust_licenses_and_notices(notices_text: str, errors: list[str]) -> tuple[int, int]:
    deny_cfg = tomllib.loads((REPO_ROOT / "native" / "deny.toml").read_text(encoding="utf-8"))
    allowed_spdx = set(deny_cfg["licenses"]["allow"])
    meta_raw = run_cmd(
        ["cargo", "metadata", "--locked", "--format-version", "1", "--manifest-path", "native/Cargo.toml"],
        cwd=REPO_ROOT,
    )
    meta = json.loads(meta_raw)
    ws_ids = set(meta["workspace_members"])
    expected_lic = (REPO_ROOT / "LICENSE").resolve()
    ws_count = 0
    ext_count = 0

    for pkg in meta["packages"]:
        name, ver = pkg["name"], pkg["version"]
        if pkg["id"] in ws_ids or pkg.get("source") is None:
            ws_count += 1
            if pkg.get("publish") != []:
                errors.append(f"[RUST_WS] {name} must set publish = false")
            lf = pkg.get("license_file")
            if not lf or (pathlib.Path(pkg["manifest_path"]).parent / lf).resolve() != expected_lic:
                errors.append(f"[RUST_WS] {name} license_file must point to root LICENSE")
            continue
        ext_count += 1
        spdx = pkg.get("license")
        if not spdx:
            errors.append(f"[RUST_SPDX] {name} {ver} missing SPDX license")
        else:
            try:
                if not eval_spdx_expr(spdx, allowed_spdx):
                    errors.append(f"[RUST_SPDX] {name} {ver} license {spdx!r} fails deny.toml allowlist")
            except ValueError as exc:
                errors.append(f"[RUST_SPDX] {name} {ver}: {exc}")
        if not re.search(rf"\|\s*`{re.escape(name)}`\s*\|\s*`{re.escape(ver)}`", notices_text):
            errors.append(f"[NOTICES] Missing Rust crate in THIRD_PARTY_NOTICES.md: {name} {ver}")
    return ws_count, ext_count


def check_dart_notices(notices_text: str, errors: list[str]) -> int:
    lock_text = (REPO_ROOT / "pubspec.lock").read_text(encoding="utf-8")
    pkgs = re.findall(r'^  ([a-z0-9_]+):\s*\n(?:    [^\n]+\n)*?    version: "([^"]+)"', lock_text, re.M)
    if not pkgs:
        errors.append("[DART] No packages parsed from pubspec.lock")
        return 0
    for name, ver in pkgs:
        pat = rf"\|\s*`{re.escape(name)}`\s*\|" if ver == "0.0.0" else rf"\|\s*`{re.escape(name)}`\s*\|\s*`{re.escape(ver)}`"
        if not re.search(pat, notices_text):
            errors.append(f"[NOTICES] Missing Dart package in THIRD_PARTY_NOTICES.md: {name} {ver}")
    if "MaterialIcons" not in notices_text:
        errors.append("[NOTICES] Missing MaterialIcons font attribution")
    return len(pkgs)


def check_top_level_license_parity(errors: list[str]) -> None:
    lic = (REPO_ROOT / "LICENSE").read_text(encoding="utf-8") if (REPO_ROOT / "LICENSE").is_file() else ""
    if "GNU AFFERO GENERAL PUBLIC LICENSE" not in lic or "Version 3, 19 November 2007" not in lic:
        errors.append("[LICENSE] Root LICENSE must be verbatim GNU AGPL-3.0")
    exc = (REPO_ROOT / "LICENSE-EXCEPTIONS.md").read_text(encoding="utf-8") if (REPO_ROOT / "LICENSE-EXCEPTIONS.md").is_file() else ""
    for req in ("Section 7", "Commercial", "Siddhesh Sinha", "siddhesh.sinha.ug.official1@gmail.com"):
        if req not in exc:
            errors.append(f"[LICENSE-EXCEPTIONS] Missing {req!r}")
    notice = (REPO_ROOT / "NOTICE").read_text(encoding="utf-8") if (REPO_ROOT / "NOTICE").is_file() else ""
    for req in ("AGPL-3.0", "LICENSE-EXCEPTIONS.md", "Commercial License", "Siddhesh Sinha"):
        if req not in notice:
            errors.append(f"[NOTICE] Missing {req!r}")
    rc = (REPO_ROOT / "windows" / "runner" / "Runner.rc").read_text(encoding="utf-8")
    if "AGPL-3.0" not in rc or "DJ Brain Studio" not in rc:
        errors.append("[RUNNER_RC] Missing AGPL-3.0 / DJ Brain Studio metadata")


def main() -> int:
    errors: list[str] = []
    files = list_repo_files()
    check_paths_and_content(files, errors)
    notices_p = REPO_ROOT / "THIRD_PARTY_NOTICES.md"
    notices_text = notices_p.read_text(encoding="utf-8") if notices_p.is_file() else ""
    if not notices_text:
        errors.append("[NOTICES] THIRD_PARTY_NOTICES.md missing")
    ws_count, ext_count = check_rust_licenses_and_notices(notices_text, errors)
    dart_count = check_dart_notices(notices_text, errors)
    check_top_level_license_parity(errors)

    if errors:
        print(f"HYGIENE CHECK FAILED ({len(errors)} issue(s)):")
        for e in errors[:40]:
            print(f"  - {e}")
        return 1
    print(
        f"HYGIENE CHECK PASSED: {len(files)} files clean | "
        f"{ws_count} workspace crates (AGPL-3.0 + Output Exception / Commercial, publish=false) | "
        f"{ext_count}/{ext_count} external Rust crates noticed | "
        f"{dart_count}/{dart_count} Dart packages noticed | 0 leaks"
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
