import { open, save } from "@tauri-apps/plugin-dialog";
import { useState } from "react";
import { IconDownload, IconFolder, IconPlus, IconSteam, IconTrash } from "../components/Icons";
import { Callout, Modal, useToast } from "../components/ui";
import { api, errorMessage, type Folder, type GameSummary } from "../lib/api";
import { useBusy } from "../lib/busy";
import { bytes } from "../lib/format";

export function GameSetup({ summary, onChanged, onRemoved }: { summary: GameSummary; onChanged: () => void; onRemoved: () => void }) {
  const { game, folders } = summary;
  const [exe, setExe] = useState(game.exePath ?? "");
  const [args, setArgs] = useState(game.launchArgs ?? "");
  const [procs, setProcs] = useState(game.processNames.join(", "));
  const [appId, setAppId] = useState(game.steamAppId ? String(game.steamAppId) : "");
  const [name, setName] = useState(game.name);
  const [confirmRemove, setConfirmRemove] = useState(false);
  const toast = useToast();
  const run = useBusy();
  const dirty = exe !== (game.exePath ?? "") || args !== (game.launchArgs ?? "") || procs !== game.processNames.join(", ") || appId !== (game.steamAppId ? String(game.steamAppId) : "") || name !== game.name;

  const saveGame = async () => {
    try {
      await api.updateGame({
        ...game,
        name: name.trim() || game.name,
        exePath: exe.trim() || null,
        launchArgs: args.trim() || null,
        processNames: procs.split(/[,;]/).map((s) => s.trim()).filter(Boolean),
        steamAppId: appId.trim() ? Number(appId) || null : null,
      });
      toast({ kind: "ok", text: "Game settings saved." });
      onChanged();
    } catch (e) {
      toast({ kind: "err", text: errorMessage(e) });
    }
  };

  const addFolder = async () => {
    const path = await open({ directory: true, title: "Choose a mod or config folder to track" });
    if (typeof path !== "string") return;
    const label = path.split(/[\\/]/).filter(Boolean).pop() ?? "Folder";
    try {
      await api.addFolder(game.id, { label, path, kind: "normal", excludes: [] });
      toast({ kind: "ok", text: `Now tracking “${label}”. Save a checkpoint to include it.` });
      onChanged();
    } catch (e) {
      toast({ kind: "err", text: errorMessage(e) });
    }
  };

  const exportBackup = async () => {
    const path = await save({ title: "Export backup", defaultPath: `${game.name.replace(/[<>:"/\\|?*]/g, "")} backup.mcpbackup`, filters: [{ name: "ModCheckpoint backup", extensions: ["mcpbackup"] }] });
    if (!path) return;
    try {
      const size = await run({ title: "Exporting backup", cancellable: true }, () => api.exportGame(game.id, path));
      toast({ kind: "ok", text: `Backup exported (${bytes(size)}). Every file was verified first.` });
    } catch (e) {
      toast({ kind: "err", text: errorMessage(e) });
    }
  };

  return (
    <div style={{ display: "grid", gap: 18, maxWidth: 980 }}>
      <div className="card">
        <div className="row card-pad" style={{ paddingBottom: 8 }}>
          <div className="grow">
            <h3 style={{ margin: 0 }}>Tracked folders</h3>
            <div className="faint small">ModCheckpoint only reads and restores files inside these folders. Links (symlinks/junctions) are never followed.</div>
          </div>
          <button className="btn" onClick={addFolder}><IconPlus /> Add folder</button>
        </div>
        <div style={{ display: "grid", gap: 8, padding: "6px 20px 18px" }}>
          {folders.map((f) => <FolderRow key={f.id} folder={f} onChanged={onChanged} canRemove={folders.length > 1} />)}
        </div>
      </div>

      <div className="card card-pad">
        <h3 style={{ margin: "0 0 4px" }}>Launching</h3>
        <p className="faint small" style={{ marginTop: 0 }}>When you press <b>Play</b>, ModCheckpoint saves a checkpoint (if anything changed) and then starts the game. It never injects into or modifies the running game.</p>
        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 14 }}>
          <label className="field">Game name<input className="input" value={name} onChange={(e) => setName(e.target.value)} /></label>
          <label className="field"><span className="row" style={{ gap: 6 }}><IconSteam width={14} /> Steam app ID (launch through Steam)</span><input className="input" value={appId} placeholder="e.g. 489830" onChange={(e) => setAppId(e.target.value.replace(/\D/g, ""))} /></label>
          <label className="field" style={{ gridColumn: "1 / -1" }}>Executable (optional, used instead of Steam, e.g. a mod loader)
            <div className="row">
              <input className="input mono" value={exe} placeholder="C:\…\skse64_loader.exe" onChange={(e) => setExe(e.target.value)} />
              <button className="btn" onClick={async () => { const p = await open({ title: "Choose the game or mod loader", filters: [{ name: "Programs", extensions: ["exe", "bat", "cmd", "sh", "x86_64", "AppImage"] }, { name: "All files", extensions: ["*"] }] }); if (typeof p === "string") setExe(p); }}>Browse…</button>
            </div>
          </label>
          <label className="field">Launch options<input className="input mono" value={args} placeholder="-windowed" onChange={(e) => setArgs(e.target.value)} /></label>
          <label className="field">Process names (for "game is running" warnings)<input className="input mono" value={procs} placeholder="SkyrimSE.exe, skse64_loader.exe" onChange={(e) => setProcs(e.target.value)} /></label>
        </div>
        <div className="row" style={{ marginTop: 14 }}>
          <span className="grow" />
          <button className="btn primary" disabled={!dirty} onClick={saveGame}>Save settings</button>
        </div>
      </div>

      <div className="card card-pad">
        <h3 style={{ margin: "0 0 4px" }}>Backup & removal</h3>
        <div className="row wrap" style={{ marginTop: 12, gap: 10 }}>
          <button className="btn" onClick={exportBackup}><IconDownload /> Export backup file…</button>
          <span className="faint small grow">A single .mcpbackup file with every checkpoint of this game. Import it in Settings on any PC.</span>
          <button className="btn danger" onClick={() => setConfirmRemove(true)}><IconTrash /> Remove game</button>
        </div>
      </div>

      {confirmRemove && (
        <Modal title={`Remove ${game.name} from ModCheckpoint?`} onClose={() => setConfirmRemove(false)} footer={<>
          <button className="btn ghost" onClick={() => setConfirmRemove(false)}>Cancel</button>
          <button className="btn danger-solid" onClick={async () => {
            try {
              const r = await api.removeGame(game.id);
              toast({ kind: "ok", text: `${game.name} removed · ${bytes(r.bytesFreed)} of backups freed. Your game files were not touched.` });
              setConfirmRemove(false);
              onRemoved();
            } catch (e) { toast({ kind: "err", text: errorMessage(e) }); }
          }}><IconTrash /> Remove and delete its checkpoints</button>
        </>}>
          <p className="muted" style={{ marginTop: 0 }}>All checkpoints of this game will be deleted from ModCheckpoint's backup storage.</p>
          <Callout kind="safe">Your game and mod files stay exactly as they are. Nothing in your game folders is changed.</Callout>
          <div style={{ marginTop: 10 }}><Callout kind="info">Want to keep the history? Export a backup file first.</Callout></div>
        </Modal>
      )}
    </div>
  );
}

function FolderRow({ folder, onChanged, canRemove }: { folder: Folder; onChanged: () => void; canRemove: boolean }) {
  const [excludes, setExcludes] = useState(folder.excludes.join(", "));
  const [label, setLabel] = useState(folder.label);
  const toast = useToast();
  const saveMeta = async () => {
    const list = excludes.split(",").map((s) => s.trim()).filter(Boolean);
    if (list.join(",") === folder.excludes.join(",") && label === folder.label) return;
    try {
      await api.updateFolder({ ...folder, label: label.trim() || folder.label, excludes: list });
      onChanged();
    } catch (e) {
      toast({ kind: "err", text: errorMessage(e) });
      setExcludes(folder.excludes.join(", "));
    }
  };
  return (
    <div className="folder-row" style={{ alignItems: "flex-start" }}>
      <IconFolder width={20} style={{ color: folder.kind === "workshop" ? "var(--blue)" : "var(--text-3)", marginTop: 6 }} />
      <div className="grow" style={{ display: "grid", gap: 6 }}>
        <div className="row">
          <input className="input" style={{ maxWidth: 280, padding: "5px 9px", fontWeight: 650 }} value={label} onChange={(e) => setLabel(e.target.value)} onBlur={saveMeta} />
          {folder.kind === "workshop" && <span className="tag blue" title="Steam owns these files: changes are detected, but they are never restored into">Steam Workshop · watch only</span>}
        </div>
        <div className="p mono ellipsis" title={folder.path}>{folder.path}</div>
        <input className="input mono small" style={{ padding: "5px 9px" }} placeholder="Ignore patterns, e.g. *.bak, Logs/**" value={excludes} onChange={(e) => setExcludes(e.target.value)} onBlur={saveMeta} title="Files matching these patterns are not saved or restored. Logs and temp files are always ignored." />
      </div>
      <div className="row" style={{ gap: 4 }}>
        <button className="btn sm" onClick={() => api.openFolder(folder.path).catch((e) => toast({ kind: "err", text: errorMessage(e) }))}>Open</button>
        <button className="btn sm" onClick={async () => {
          const p = await open({ directory: true, title: `New location for “${folder.label}”` });
          if (typeof p !== "string") return;
          try { await api.relocateFolder(folder.id, p); onChanged(); toast({ kind: "ok", text: "Folder location updated." }); } catch (e) { toast({ kind: "err", text: errorMessage(e) }); }
        }}>Change location</button>
        {canRemove && (
          <button className="icon-btn" title="Stop tracking this folder (files are not touched)" onClick={async () => {
            try { await api.removeFolder(folder.id); onChanged(); toast({ kind: "ok", text: `Stopped tracking “${folder.label}”. Its files were not touched.` }); } catch (e) { toast({ kind: "err", text: errorMessage(e) }); }
          }}><IconTrash /></button>
        )}
      </div>
    </div>
  );
}
