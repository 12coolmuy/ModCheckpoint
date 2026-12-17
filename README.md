<p align="center">
  <img src="assets/banner.png" alt="ModCheckpoint: save points for your game mods" width="100%">
</p>

<p align="center">
  <a href="https://github.com/12coolmuy/ModCheckpoint/releases/latest"><img alt="Download for Windows" src="https://img.shields.io/badge/Download-Windows%20installer-66c0f4?style=for-the-badge&logo=windows&logoColor=white"></a>
</p>
<p align="center">
  <a href="https://github.com/12coolmuy/ModCheckpoint/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/12coolmuy/ModCheckpoint/actions/workflows/ci.yml/badge.svg"></a>
  <a href="https://github.com/12coolmuy/ModCheckpoint/releases/latest"><img alt="Release" src="https://img.shields.io/github/v/release/12coolmuy/ModCheckpoint"></a>
  <a href="LICENSE"><img alt="MIT" src="https://img.shields.io/badge/license-MIT-green"></a>
  <img alt="Offline" src="https://img.shields.io/badge/works-offline-3ee08f">
</p>

# ModCheckpoint

**Save points for your game mods.** ModCheckpoint takes snapshots of your game's mod and config
folders so you can see exactly what changed and roll back to a setup that worked, in one click.

Think of it as *Git for modding*, made for gamers who have never used Git: no commands, no
jargon, no accounts, no internet.

<p align="center">
  <img src="docs/img/timeline.png" alt="The timeline: checkpoints marked Stable, Experimental and Broken, with unsaved changes at the top" width="92%">
</p>

## Why?

You install 40 mods, everything works. You add one more, update two others, tweak an INI, and
now the game crashes on load. Which change broke it? What did the config look like yesterday?

ModCheckpoint answers both:

- **Save a checkpoint** whenever your setup works (or let it save one automatically every time you press **Play**).
- **See what changed**: files added, removed and modified since any checkpoint, plus line-by-line changes in config files.
- **Go back**: restore a whole checkpoint or just one file. Your current files are saved first, so a restore can always be undone.

## Features

| | |
|---|---|
| 🏁 **Checkpoints** | Named, timestamped snapshots with notes. Mark them **Stable**, **Experimental** or **Broken**. |
| 🕓 **Visual timeline** | Every checkpoint on a timeline grouped by day, with change counts and status colours. |
| 🔍 **Change detection** | Unsaved changes (added / modified / removed) are shown live while a background watcher monitors your folders. |
| ⚖️ **Compare** | Compare any two checkpoints. Click a config file (`.ini`, `.json`, `.xml`, `plugins.txt`, …) for a line-by-line diff. |
| ↩️ **Safe restore** | Restore everything or single files. A safety checkpoint is taken first, every file is verified, and there's one-click **Undo**. |
| 🎮 **Play button** | Launches the game (directly or through Steam) and saves a checkpoint first if anything changed. |
| 🗂️ **Profiles** | Several mod setups for one game, e.g. *Vanilla+*, *Survival* and *Multiplayer*, each with its own timeline. |
| 🔎 **Steam detection** | Finds installed Steam games on this PC and pre-fills mod folders for games with a community template. |
| 🧩 **Any game** | No template? Pick the folders yourself. See [Adding a game](docs/ADDING_GAMES.md). |
| 🧱 **Deduplicated storage** | Content-addressed: identical files are stored once across all checkpoints and games. |
| 📦 **Export / import** | Move a game's full history to another PC as one `.mcpbackup` file. Every file is checked on import. |
| 🧹 **Storage manager** | See space used per game and how much deduplication saves, clean up old automatic checkpoints, verify backups. |
| 🛠️ **Workshop awareness** | Track Steam Workshop folders to see when Steam changes items (watch-only; Steam owns those files). |
| 🖥️ **System tray** | Optionally keep running in the tray so folder watching continues. |

<table>
<tr>
<td width="50%"><img src="docs/img/changes.png" alt="Unsaved changes since the last checkpoint"></td>
<td width="50%"><img src="docs/img/diff.png" alt="Line-by-line comparison of an INI file"></td>
</tr>
<tr>
<td width="50%"><img src="docs/img/storage.png" alt="Storage usage and deduplication savings"></td>
<td width="50%"><img src="docs/img/setup.png" alt="Game setup with tracked folders and ignore patterns"></td>
</tr>
</table>

<sub>Screenshots show the real app with a generated demo library (`cargo run -p modcheckpoint-core --example seed_demo`); the mod names and files in them are made up.</sub>

## Download & install

1. Download **`ModCheckpoint_1.0.0_x64-setup.exe`** from the [latest release](https://github.com/12coolmuy/ModCheckpoint/releases/latest).
2. Run it. It installs for your user account only, so no administrator rights are needed.
3. Start ModCheckpoint and click **Add your first game**.

Each release lists SHA-256 checksums (`SHA256SUMS.txt`). To check your download in PowerShell:
`Get-FileHash .\ModCheckpoint_1.0.0_x64-setup.exe`.

> The installer isn't code-signed yet, so Windows SmartScreen may warn you. Click **More info →
> Run anyway**. Every release is built by the public [release workflow](.github/workflows/release.yml).

**Linux:** the release also includes an AppImage and a `.deb`, built and self-tested in CI. The
interface has not been hand-tested on Linux yet, so please report anything odd.

## How to use it (no Git knowledge needed)

| Word | What it means |
|---|---|
| **Checkpoint** | A save point of your mod folders at one moment. |
| **Current** | The checkpoint your folders currently match. |
| **Unsaved changes** | What changed in your folders since the current checkpoint. |
| **Restore** | Make your folders look exactly like a checkpoint again. |
| **Safety checkpoint** | Saved automatically right before a restore, so the restore can be undone. |
| **Profile** | A separate mod setup with its own timeline, for the same game. |

A typical session:

1. **Add a game** from your Steam library or by choosing its folders.
2. Press **Save checkpoint** and call it *“Everything works”*. Mark it **Stable**.
3. Install or update mods with your usual tools. The **Changes** tab shows what they did.
4. Press **Play**. ModCheckpoint saves a checkpoint automatically, then starts the game.
5. Crashing? Mark that checkpoint **Broken**, open the **Timeline**, pick the last **Stable** one and press **Restore**.

## Supported games

Any game whose mods live in normal folders works: you choose the folders. For these games a
**community template** already knows the usual folders:

Skyrim Special Edition · Fallout 4 · Stardew Valley (SMAPI) · RimWorld · Cities: Skylines ·
Baldur's Gate 3 · Cyberpunk 2077 · The Witcher 3 · Valheim (BepInEx) · Kerbal Space Program ·
Mount & Blade II: Bannerlord · Minecraft: Java Edition

Templates are JSON files in [`templates/`](templates/) with folder locations taken from the
games' community modding documentation. **The maintainers haven't tested every template with
every game**: check the folders before your first checkpoint, and please send fixes. Learn how
to add games and write templates in **[docs/ADDING_GAMES.md](docs/ADDING_GAMES.md)**.

## Safety & how it works

Your mod setup matters, so reliability comes before features:

- **Only folders you choose.** ModCheckpoint reads and writes only inside the folders you add. Tracking a whole drive or its own data folder is refused.
- **Never follows links.** Symbolic links, junctions and other reparse points are skipped (and listed), and restores refuse to write through them.
- **Content-addressed storage.** Every file is stored once under its BLAKE3 hash, hashed *while* it is copied, and written atomically (temp file → flush → rename).
- **Verified before restore.** Every needed backup file is re-hashed before anything is touched. A corrupted or missing backup aborts the restore with your files unchanged.
- **Safety checkpoint first.** Your current state is saved before every restore and profile switch.
- **Atomic per-file replacement.** Each file is written to a temp file next to its destination, verified, and then renamed into place. File dates and read-only flags are restored too, which matters for load-order tools.
- **Crash-safe.** A restore journal is written before files change. If the app or PC dies mid-restore, the next start offers **Undo the interrupted restore**.
- **Running game check.** You're warned (and the restore blocked unless you insist) if the game's process is running. This is a read-only process-name check: no injection, no memory access, no anti-cheat interaction.
- **Nothing silently deleted.** Files removed by a restore are always in the safety checkpoint. Removing a game or a checkpoint never touches your game folders.

The engine (`crates/core`) has 35 automated Rust tests on Windows, aimed at exactly these guarantees:
corrupted and missing backups, interrupted restores, path traversal, Windows junctions, locked
files, read-only files, Unicode paths, large files, export/import corruption detection, and
more. There's also a UI end-to-end test (`scripts/e2e-ui.mjs`) that drives the real app.

## Privacy

ModCheckpoint makes **no network connections**: no telemetry, update checks, analytics,
accounts or subscriptions. Steam games are detected by reading Steam's local library files.
Launching "through Steam" just opens a `steam://` link on your PC. All data stays in
`%APPDATA%\ModCheckpoint` (Linux: `~/.local/share/ModCheckpoint`).

## Limitations (honest list)

- **Disk space:** the first checkpoint copies every tracked file, so it needs as much space as those folders. After that only new or changed files are stored. Backups are not compressed or encrypted.
- **Change detection** uses file size + modification time as a fast path (like Git). A file changed without its size or date changing would not be noticed until a restore re-checks it. Restore planning re-hashes same-size files whose dates differ.
- **Locked files:** if the game or a tool has a file open, saving a checkpoint stops and lists the locked files instead of saving an incomplete snapshot.
- **Mod managers:** Mod Organizer 2 uses a virtual file system, so track MO2's `mods`/`profiles` folders instead of the game folder. Symlink-based deployments are skipped, never followed. Vortex hardlink deployments are backed up like normal files.
- **Steam Workshop** folders are watch-only. Steam owns them, so ModCheckpoint never restores into them.
- **Running-game detection** is by process name only (set in Game setup).
- **Templates** are community-maintained and not verified for every game or store version.
- **Platforms:** Windows 10/11 is the main target. Linux packages are built and self-tested in CI but not hand-tested. macOS isn't supported yet.
- The installer is **not code-signed**.

## Building from source

Requirements: Rust (stable), Node.js 20+, and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your OS.

```bash
git clone https://github.com/12coolmuy/ModCheckpoint.git
cd ModCheckpoint
npm ci
npm run tauri dev            # run in development mode
cargo test -p modcheckpoint-core   # backup/restore test suite
npm test                     # UI unit tests
npm run tauri build          # installer in target/release/bundle/
```

`ModCheckpoint.exe --self-test report.json` runs a headless end-to-end check (snapshot → modify →
restore → verify) in a temporary folder and exits with code 0 on success.

## Contributing

Bug reports, new **game templates** and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md),
[docs/ADDING_GAMES.md](docs/ADDING_GAMES.md) and the [issue templates](https://github.com/12coolmuy/ModCheckpoint/issues/new/choose).
Security issues: [SECURITY.md](SECURITY.md). Release notes: [CHANGELOG.md](CHANGELOG.md).

## License

[MIT](LICENSE). Third-party components are listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
ModCheckpoint is not affiliated with Valve, Steam or any game developer. Game names are used only to identify games.
