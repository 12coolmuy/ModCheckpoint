# Contributing to ModCheckpoint

Thanks for helping! The most valuable contributions are **bug reports with steps to reproduce**,
**game templates**, and fixes that make backups and restores even safer.

## Ground rules

1. **Backup reliability comes first.** Anything touching `crates/core/src/engine.rs`, `store.rs`,
   `paths.rs` or `archive.rs` needs tests, especially failure cases.
2. **Never write outside tracked folders, never follow links, never delete silently.** If a change
   could remove or overwrite user files, it must be recoverable from a checkpoint.
3. **Offline only.** No network calls, telemetry, analytics, accounts or update pings.
4. **No game injection or anti-cheat interaction.** Process detection is a read-only name check.
5. **Plain language in the UI.** Our users aren't developers. Write "checkpoint" and "restore",
   not "commit" or "checkout".

## Setup

```bash
npm ci
npm run tauri dev                 # app with hot reload
cargo test -p modcheckpoint-core  # engine tests (backup integrity & restore)
npm test && npm run typecheck     # UI unit tests and types
```

Useful scripts:

| Command | Purpose |
|---|---|
| `cargo run -p modcheckpoint-core --example seed_demo -- <dir>` | Generate a demo library |
| `node scripts/e2e-ui.mjs <exe> <demo dir>` | Drive the real app end-to-end (Windows, needs `playwright-core`) |
| `scripts/capture-window.ps1` | Capture README screenshots of the app window |
| `node scripts/third_party.mjs [--check]` | Regenerate / check third-party notices |

## Project layout

```
crates/core/      engine: scanning, store, database, restore, diff, archive, Steam, templates
src-tauri/        Tauri shell: commands, folder watcher, tray, launching
src/              React + TypeScript UI
templates/        community game templates (JSON)
docs/             website (GitHub Pages) and docs
```

## Game templates

See [docs/ADDING_GAMES.md](docs/ADDING_GAMES.md). Please say which store version you tested and where the folder locations come from.

## Pull requests

- Keep PRs focused, add tests, and update `CHANGELOG.md` under *Unreleased*.
- CI must pass (Rust tests on Windows and Linux, UI tests, type check, licence check).
- New dependencies need a permissive licence; CI runs `node scripts/third_party.mjs --check`.

Feature ideas? Open a [feature request](https://github.com/12coolmuy/ModCheckpoint/issues/new?template=feature_request.yml).
