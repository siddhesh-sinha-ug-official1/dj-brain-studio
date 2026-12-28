# Contributing

Thanks for your interest in contributing to **DJ Brain Studio**!

## Development Checks

Before opening a pull request, run the full local gate:

```powershell
python scripts/check_repo_hygiene.py
cargo clippy --locked --manifest-path native/Cargo.toml --workspace --all-targets -- -D warnings
cargo test --locked --manifest-path native/Cargo.toml --workspace
flutter pub get --enforce-lockfile
dart analyze --fatal-warnings
flutter test --reporter expanded
```

## Guidelines

- Keep `pubspec.yaml` free of native Flutter plugins unless strictly required, so Windows builds continue working without Developer Mode symlinks.
- Do not commit personal audio files, local SQLite databases, workstation paths, or API keys; use synthetic WAV fixtures generated via `hound` in tests.
- Keep new Rust dependencies compatible with GNU AGPL-3.0 (allowlist enforced in `native/deny.toml`) and regenerate `THIRD_PARTY_NOTICES.md` whenever `Cargo.lock` or `pubspec.lock` changes.
- Contributions are submitted under the repository's dual-license terms (`LICENSE` / `LICENSE-EXCEPTIONS.md`).
