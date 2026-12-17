# Changelog

All notable changes are documented here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/)
and the project uses [Semantic Versioning](https://semver.org/).

## [1.0.0] - 2026-12-17

First public release.

### Added
- Games: add from the installed Steam library (local library files only) or manually with any folders.
- 12 community game templates (Skyrim SE, Fallout 4, Stardew Valley, RimWorld, Cities: Skylines, Baldur's Gate 3,
  Cyberpunk 2077, The Witcher 3, Valheim, Kerbal Space Program, Bannerlord, Minecraft Java) and user templates.
- Checkpoints with names, notes, timestamps and Stable / Experimental / Broken status.
- Visual timeline grouped by day, with change counts and the current checkpoint marked.
- Live "unsaved changes" view backed by a background folder watcher.
- Compare any two checkpoints, with a line-by-line diff viewer for text and config files.
- Restore a whole checkpoint or single files: integrity verification first, automatic safety checkpoint,
  atomic per-file replacement, post-restore verification, one-click undo, and a crash journal with
  "Undo the interrupted restore".
- Running-game detection by process name before restores and profile switches.
- Multiple mod profiles per game, with automatic saving of unsaved changes when switching.
- Play button: launches the game (executable or Steam) and saves a checkpoint first if anything changed.
- Content-addressed, deduplicated BLAKE3 storage with garbage collection.
- Storage manager: usage per game, deduplication savings, clean-up of old automatic checkpoints, full verification.
- Export / import of a game's history as a verified `.mcpbackup` file.
- Steam Workshop folders as watch-only tracked folders.
- Optional system tray mode.
- `--self-test` headless end-to-end check used to verify release builds.
- Windows installer (NSIS); Linux AppImage and .deb built in CI.
