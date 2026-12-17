import { open } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { IconGear, IconShield, IconUpload } from "../components/Icons";
import { Callout, Toggle, useToast } from "../components/ui";
import { api, errorMessage, type AppInfo, type Settings } from "../lib/api";
import { useBusy } from "../lib/busy";
import { plural } from "../lib/format";

export function SettingsView({ info, onImported }: { info: AppInfo | null; onImported: (gameId: number) => void }) {
  const [s, setS] = useState<Settings | null>(null);
  const toast = useToast();
  const run = useBusy();
  useEffect(() => { api.getSettings().then(setS); }, []);

  const set = async (key: keyof Settings, snake: string, v: boolean) => {
    if (!s) return;
    setS({ ...s, [key]: v });
    try { await api.setSetting(snake, v); } catch (e) { toast({ kind: "err", text: errorMessage(e) }); }
  };

  const importFile = async () => {
    const path = await open({ title: "Import a ModCheckpoint backup", filters: [{ name: "ModCheckpoint backup", extensions: ["mcpbackup"] }] });
    if (typeof path !== "string") return;
    try {
      const r = await run({ title: "Importing backup (verifying every file)", cancellable: true }, () => api.importBackup(path));
      toast({ kind: "ok", text: `Imported “${r.gameName}” with ${plural(r.checkpoints, "checkpoint")}.${r.missingFolders.length ? " Some folders don't exist on this PC; set their location in Game setup." : ""}` });
      onImported(r.gameId);
    } catch (e) {
      toast({ kind: "err", text: errorMessage(e) });
    }
  };

  return (
    <div className="scroll">
      <div className="content" style={{ maxWidth: 860 }}>
        <div className="row" style={{ marginBottom: 18 }}>
          <div className="hero-icon" style={{ background: "var(--blue-soft)", color: "var(--blue)" }}><IconGear /></div>
          <h1 style={{ margin: 0, fontSize: 24, letterSpacing: -0.4 }} className="grow">Settings</h1>
        </div>
        <div className="card">
          <div className="setting">
            <div className="grow"><h4>Save a checkpoint before playing</h4><p>When you press Play, ModCheckpoint first saves your setup if anything changed. A crash-free setup is never lost.</p></div>
            <Toggle on={!!s?.autoCheckpointOnLaunch} onChange={(v) => set("autoCheckpointOnLaunch", "auto_checkpoint_on_launch", v)} />
          </div>
          <div className="setting">
            <div className="grow"><h4>Watch folders for changes</h4><p>Notices when a mod manager or the game changes files and shows “unsaved changes” right away. Read-only, low overhead.</p></div>
            <Toggle on={!!s?.watchFolders} onChange={(v) => set("watchFolders", "watch_folders", v)} />
          </div>
          <div className="setting">
            <div className="grow"><h4>Keep running in the system tray</h4><p>Closing the window hides ModCheckpoint to the tray so folder watching continues. Quit from the tray icon.</p></div>
            <Toggle on={!!s?.closeToTray} onChange={(v) => set("closeToTray", "close_to_tray", v)} />
          </div>
        </div>

        <div className="card card-pad" style={{ marginTop: 18 }}>
          <h3 style={{ margin: "0 0 4px" }}>Import a backup</h3>
          <p className="faint small" style={{ marginTop: 0 }}>Load a .mcpbackup file exported from ModCheckpoint (on this or another PC). Every file is checked against its checksum, and nothing is imported if anything is damaged.</p>
          <button className="btn" onClick={importFile}><IconUpload /> Import backup file…</button>
        </div>

        <div className="card card-pad" style={{ marginTop: 18 }}>
          <h3 style={{ margin: "0 0 10px" }}>Privacy & safety</h3>
          <Callout kind="safe" icon={<IconShield />}>
            ModCheckpoint works completely offline. No accounts, telemetry, ads or online services. It only reads and writes inside the folders you add, never follows symbolic links, and never injects into or modifies running games.
          </Callout>
          <p className="faint small" style={{ marginBottom: 0 }}>
            Version {info?.version} · Data folder: <span className="mono">{info?.dataDir}</span> · Custom game templates: put JSON files in the <span className="mono">templates</span> folder inside it.
          </p>
        </div>
      </div>
    </div>
  );
}
