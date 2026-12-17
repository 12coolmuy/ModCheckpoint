import { open } from "@tauri-apps/plugin-dialog";
import { useEffect, useState } from "react";
import { IconFolder, IconPlus, IconSpinner, IconSteam, IconTrash } from "../components/Icons";
import { Callout, Check, Modal, Tile } from "../components/ui";
import { api, errorMessage, type DetectedGame, type FolderKind, type NewGame, type Template } from "../lib/api";

type Draft = {
  name: string;
  steamAppId: number | null;
  templateId: string | null;
  notes: string;
  processNames: string;
  folders: { label: string; path: string; kind: FolderKind; excludes: string[]; exists: boolean; on: boolean }[];
};

export function AddGameDialog({ onClose, onAdded }: { onClose: () => void; onAdded: (id: number) => void }) {
  const [tab, setTab] = useState<"steam" | "manual">("steam");
  const [detected, setDetected] = useState<DetectedGame[] | null>(null);
  const [templates, setTemplates] = useState<Template[]>([]);
  const [draft, setDraft] = useState<Draft | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [filter, setFilter] = useState("");

  useEffect(() => {
    api.detectSteamGames().then(setDetected).catch(() => setDetected([]));
    api.listTemplates().then(setTemplates).catch(() => {});
  }, []);

  const fromDetected = (d: DetectedGame) => {
    const folders = d.folders.map((f) => ({ ...f, on: f.exists }));
    if (d.steam.workshopDir && !folders.some((f) => f.kind === "workshop")) {
      folders.push({ label: "Steam Workshop items", path: d.steam.workshopDir, kind: "workshop", excludes: [], exists: true, on: false });
    }
    setDraft({
      name: d.template?.name ?? d.steam.name,
      steamAppId: d.steam.appId,
      templateId: d.template?.id ?? null,
      notes: d.template?.notes ?? "",
      processNames: (d.template?.processNames ?? []).join(", "),
      folders,
    });
  };

  const fromTemplate = async (t: Template | null) => {
    if (!t) {
      setDraft({ name: "", steamAppId: null, templateId: null, notes: "", processNames: "", folders: [] });
      return;
    }
    const folders = await api.resolveTemplate(t.id, null);
    setDraft({
      name: t.name, steamAppId: t.steamAppId, templateId: t.id, notes: t.notes, processNames: t.processNames.join(", "),
      folders: folders.filter((f) => !f.path.includes("{")).map((f) => ({ ...f, on: f.exists })),
    });
  };

  const pickFolder = async () => {
    const path = await open({ directory: true, title: "Choose a folder that contains mods or mod settings" });
    if (typeof path !== "string" || !draft) return;
    const label = path.split(/[\\/]/).filter(Boolean).pop() ?? "Mods";
    setDraft({ ...draft, folders: [...draft.folders, { label, path, kind: "normal", excludes: [], exists: true, on: true }] });
  };

  const add = async () => {
    if (!draft) return;
    setErr(null);
    const g: NewGame = {
      name: draft.name.trim(),
      steamAppId: draft.steamAppId,
      templateId: draft.templateId,
      exePath: null,
      launchArgs: null,
      processNames: draft.processNames.split(/[,;]/).map((s) => s.trim()).filter(Boolean),
      folders: draft.folders.filter((f) => f.on).map(({ label, path, kind, excludes }) => ({ label, path, kind, excludes })),
    };
    try {
      const game = await api.addGame(g);
      onAdded(game.id);
    } catch (e) {
      setErr(errorMessage(e));
    }
  };

  if (draft) {
    const chosen = draft.folders.filter((f) => f.on).length;
    return (
      <Modal title="Choose what to track" onClose={onClose} wide footer={<>
        <button className="btn ghost" onClick={() => setDraft(null)}>Back</button>
        <span className="grow" />
        <button className="btn primary" disabled={!draft.name.trim() || chosen === 0} onClick={add}><IconPlus /> Add game</button>
      </>}>
        <div style={{ display: "grid", gap: 14 }}>
          <div style={{ display: "grid", gridTemplateColumns: "2fr 1fr", gap: 14 }}>
            <label className="field">Game name<input className="input" autoFocus={!draft.name} value={draft.name} onChange={(e) => setDraft({ ...draft, name: e.target.value })} placeholder="e.g. My Modded Game" /></label>
            <label className="field">Process names <span className="faint">(optional)</span><input className="input mono" value={draft.processNames} placeholder="Game.exe" onChange={(e) => setDraft({ ...draft, processNames: e.target.value })} /></label>
          </div>
          {draft.notes && <Callout kind="info">{draft.notes}</Callout>}
          <div>
            <div className="row" style={{ marginBottom: 8 }}>
              <div className="section-title grow" style={{ margin: 0 }}>Folders · {chosen} selected</div>
              <button className="btn sm" onClick={pickFolder}><IconFolder /> Add a folder…</button>
            </div>
            <div style={{ display: "grid", gap: 8 }}>
              {draft.folders.length === 0 && (
                <div className="card empty small" style={{ padding: 24 }}>
                  Pick the folder where this game's mods live (and, if you like, the folder with its config files).
                  <div style={{ marginTop: 10 }}><button className="btn primary sm" onClick={pickFolder}><IconFolder /> Choose folder…</button></div>
                </div>
              )}
              {draft.folders.map((f, i) => (
                <div className="folder-row" key={i} style={{ opacity: f.exists ? 1 : 0.55 }}>
                  {f.exists ? <Check on={f.on} onChange={(v) => setDraft({ ...draft, folders: draft.folders.map((x, j) => (j === i ? { ...x, on: v } : x)) })} /> : <span className="check" title="Folder doesn't exist on this PC" />}
                  <div className="grow" style={{ minWidth: 0 }}>
                    <div className="row" style={{ gap: 8 }}>
                      <b>{f.label}</b>
                      {f.kind === "workshop" && <span className="tag blue">Workshop · watch only</span>}
                      {!f.exists && <span className="tag gray">Not found on this PC</span>}
                      {f.excludes.length > 0 && <span className="tag gray" title={f.excludes.join(", ")}>Skips {f.excludes.length} base-game pattern{f.excludes.length > 1 ? "s" : ""}</span>}
                    </div>
                    <div className="p mono ellipsis" title={f.path}>{f.path}</div>
                  </div>
                  {!draft.templateId && <button className="icon-btn" onClick={() => setDraft({ ...draft, folders: draft.folders.filter((_, j) => j !== i) })}><IconTrash /></button>}
                </div>
              ))}
            </div>
          </div>
          <p className="faint small" style={{ margin: 0 }}>Nothing is copied yet. Your first checkpoint will back up the selected folders. Big folders take a while the first time; after that, only changes are stored.</p>
          {err && <Callout kind="danger">{err}</Callout>}
        </div>
      </Modal>
    );
  }

  const list = (detected ?? []).filter((d) => d.steam.name.toLowerCase().includes(filter.toLowerCase()));
  return (
    <Modal title="Add a game" onClose={onClose} wide>
      <div className="seg" style={{ marginBottom: 16 }}>
        <button className={tab === "steam" ? "on" : ""} onClick={() => setTab("steam")}><IconSteam width={15} /> Installed Steam games</button>
        <button className={tab === "manual" ? "on" : ""} onClick={() => setTab("manual")}><IconFolder width={15} /> Any other game</button>
      </div>
      {tab === "steam" ? (
        detected === null ? (
          <div className="row muted"><IconSpinner width={18} /> Looking for Steam games on this PC…</div>
        ) : detected.length === 0 ? (
          <div className="card empty">
            <h3>No Steam games found</h3>
            <p className="small">Steam isn't installed here, or it has no games installed. You can still add any game by choosing its folders.</p>
            <button className="btn primary" onClick={() => setTab("manual")}>Add a game manually</button>
          </div>
        ) : (
          <>
            <input className="input" placeholder="Search your Steam games…" value={filter} onChange={(e) => setFilter(e.target.value)} style={{ marginBottom: 10 }} />
            <div className="pick-list">
              {list.map((d) => (
                <div key={d.steam.appId} className={"pick" + (d.alreadyAdded ? " disabled" : "")} onClick={() => !d.alreadyAdded && fromDetected(d)}>
                  <Tile name={d.steam.name} />
                  <div className="grow" style={{ minWidth: 0 }}>
                    <div style={{ fontWeight: 650 }} className="ellipsis">{d.steam.name}</div>
                    <div className="faint small mono ellipsis">{d.steam.installDir}</div>
                  </div>
                  {d.alreadyAdded ? <span className="tag gray">Already added</span> : d.template ? <span className="tag green">Folders known</span> : <span className="tag gray">Pick folders yourself</span>}
                </div>
              ))}
            </div>
            <p className="faint small" style={{ marginBottom: 0 }}>“Folders known” means a community template says where this game keeps its mods. Other games work too; you just choose the folders yourself.</p>
          </>
        )
      ) : (
        <div style={{ display: "grid", gap: 10 }}>
          <div className="pick" onClick={() => fromTemplate(null)}>
            <div className="tile" style={{ background: "var(--surface-3)" }}><IconFolder width={18} /></div>
            <div className="grow"><div style={{ fontWeight: 650 }}>Choose folders myself</div><div className="faint small">Works with any game: pick the folders that hold its mods and settings.</div></div>
            <span className="tag blue">Any game</span>
          </div>
          <div className="section-title" style={{ marginTop: 8 }}>Or start from a template</div>
          <div className="pick-list" style={{ maxHeight: "40vh" }}>
            {templates.map((t) => (
              <div key={t.id} className="pick" onClick={() => fromTemplate(t)}>
                <Tile name={t.name} />
                <div className="grow" style={{ minWidth: 0 }}>
                  <div style={{ fontWeight: 650 }}>{t.name}</div>
                  <div className="faint small ellipsis">{t.folders.map((f) => f.label).join(" · ")}</div>
                </div>
                {!t.builtin && <span className="tag gray">Your template</span>}
              </div>
            ))}
          </div>
        </div>
      )}
    </Modal>
  );
}
