# Adding games to ModCheckpoint

ModCheckpoint works with **any game whose mods and settings live in normal folders**. A game
doesn't need to be "supported" to work. Templates only save you from looking up the folders.

## 1. Add a game manually (any game)

1. Click **Add a game** → **Any other game** → **Choose folders myself**.
2. Give it a name.
3. Click **Add a folder…** and pick the folders to track. Usually:
   - **the mods folder**: where mod files go (`Mods`, `Data`, `BepInEx/plugins`, `GameData`, …);
   - **the config / load-order folder** (optional): where the game keeps settings or the mod list
     (often in `Documents\My Games\<Game>` or `%LOCALAPPDATA%\<Game>`).
4. Optional: add **process names** (for example `MyGame.exe`, as shown in Task Manager →
   Details). ModCheckpoint then warns you if the game is running before a restore.
5. Click **Add game**, then **Save checkpoint**.

You can change any of this later in **Game setup**: add or remove folders, set ignore patterns,
change a folder's location, set the executable (for example a mod loader) or a Steam app ID for
the **Play** button.

### What should I track?

| Track | Don't track |
|---|---|
| Mod folders, plugin folders, mod configs, load-order files (`plugins.txt`, `modsettings.lsx`, `ModsConfig.xml`) | Whole game installs (use ignore patterns for base-game archives), save-game folders, shader caches, logs |

Tips:

- **Ignore patterns** use glob syntax and are relative to the folder: `*.bak`, `Saves/**`,
  `Skyrim - *.bsa`. Logs, temp files, `Thumbs.db` and `ShaderCache` are always ignored.
- Folders can't overlap (one inside another), and ModCheckpoint's own data folder can't be tracked.
- **Mod Organizer 2:** track MO2's `mods` folder and its `profiles` folder, not the game's `Data` folder.
- **Steam Workshop:** add the workshop folder
  (`<Steam library>\steamapps\workshop\content\<app id>`) to see when Steam updates items. It is
  marked *watch only* and never restored into.

## 2. Write a template (so others don't have to)

A template is a small JSON file. Built-in templates live in [`templates/`](../templates/) in this
repository; your own go in the **`templates` folder inside ModCheckpoint's data folder**:

- Windows: `%APPDATA%\ModCheckpoint\templates\`
- Linux: `~/.local/share/ModCheckpoint/templates/`

Restart ModCheckpoint and your template appears under **Add a game → Any other game**. If it has a
`steamAppId`, installed copies are also matched automatically in **Installed Steam games**. A
user template with the same `id` as a built-in one replaces it.

### Format

```json
{
  "id": "my-game",
  "name": "My Game",
  "steamAppId": 123456,
  "processNames": ["MyGame.exe"],
  "folders": [
    { "label": "Mods", "path": "{install}/Mods" },
    { "label": "Settings", "path": "{documents}/My Games/My Game", "excludes": ["Saves/**"] },
    { "label": "Steam Workshop", "path": "{workshop}", "kind": "workshop" }
  ],
  "notes": "Shown to the user when adding the game."
}
```

| Field | Required | Meaning |
|---|---|---|
| `id` | yes | Unique, lowercase, dashes (`kerbal-space-program`). |
| `name` | yes | Display name. |
| `steamAppId` | no | Steam app ID (the number in the store URL), used for detection and launching. |
| `processNames` | no | Executable names used for "game is running" warnings. |
| `folders` | yes | Folders to track. Folders that don't exist on a PC are shown but not selected. |
| `folders[].kind` | no | `"normal"` (default) or `"workshop"` (watch-only). |
| `folders[].excludes` | no | Ignore patterns relative to the folder. Use them to skip base-game files and saves. |
| `notes` | no | A short tip shown in the Add Game dialog. |

### Path placeholders

| Placeholder | Windows example |
|---|---|
| `{install}` | Steam install folder of the game (Steam detection only) |
| `{workshop}` | `<library>\steamapps\workshop\content\<steamAppId>` (Steam detection only) |
| `{documents}` | `C:\Users\you\Documents` |
| `{appdata}` | `C:\Users\you\AppData\Roaming` |
| `{localappdata}` | `C:\Users\you\AppData\Local` |
| `{localappdatalow}` | `C:\Users\you\AppData\LocalLow` |
| `{home}` | `C:\Users\you` |

Use `/` in paths; it works on every platform.

### Contributing a template

1. Add `templates/<id>.json` and list it in `crates/core/src/templates.rs` (the `BUILTIN` array).
2. Run `cargo test -p modcheckpoint-core`. A test checks that every template parses and that its ignore patterns are valid.
3. Open a pull request and say **which store version you tested** (Steam, GOG, …) and where the
   folder locations come from. If you can't test it, open a
   [game template issue](https://github.com/12coolmuy/ModCheckpoint/issues/new?template=game_template.yml) instead.

Please keep templates conservative: track mod and config folders, and exclude base-game archives
and saves so first checkpoints stay small.
