import { useEffect, useMemo, useState } from "react";
import { IconAlert, IconFile, IconLayers, IconRestore, IconSave, IconShield, IconSpinner } from "../components/Icons";
import { Callout, Check, Modal, StatPills, Toggle } from "../components/ui";
import {
  api, errorKind, errorMessage, type Checkpoint, type FileChange, type Profile, type RestorePlan, type RestoreReport, type Stability,
  type TextDiff, type TextSource, type WorkingStatus,
} from "../lib/api";
import { useBusy } from "../lib/busy";
import { bytes, plural } from "../lib/format";

// ------------------------------------------------------------ new checkpoint
export function CreateCheckpointDialog({ gameId, status, onClose, onCreated }: {
  gameId: number; status: WorkingStatus | null; onClose: () => void; onCreated: (c: Checkpoint) => void;
}) {
  const [name, setName] = useState("");
  const [desc, setDesc] = useState("");
  const [stability, setStability] = useState<Stability>("unmarked");
  const [err, setErr] = useState<string | null>(null);
  const run = useBusy();
  const suggestions = ["Everything works", "Before installing new mods", "Added new mods", "Tweaked settings"];

  const save = async () => {
    setErr(null);
    try {
      let cp = await run({ title: "Saving checkpoint", cancellable: true }, () => api.createCheckpoint(gameId, name, desc));
      if (stability !== "unmarked") cp = await api.updateCheckpoint(cp.id, cp.name, cp.description, stability);
      onCreated(cp);
    } catch (e) {
      setErr(errorKind(e) === "cancelled" ? "Cancelled. Nothing was saved." : errorMessage(e));
    }
  };

  const n = status?.diff.changes.length ?? 0;
  return (
    <Modal
      title="Save a checkpoint"
      icon={<div className="hero-icon" style={{ width: 40, height: 40, borderRadius: 11, background: "var(--blue-soft)", color: "var(--blue)" }}><IconSave /></div>}
      onClose={onClose}
      footer={<>
        <span className="faint small grow">{status ? `${plural(status.fileCount, "file")} · ${bytes(status.totalSize)}` : ""}</span>
        <button className="btn ghost" onClick={onClose}>Cancel</button>
        <button className="btn primary" onClick={save}><IconSave /> Save checkpoint</button>
      </>}
    >
      <p className="muted" style={{ marginTop: 0 }}>
        A checkpoint is a save point for your mod setup. You can come back to it any time. Files that haven't changed aren't stored twice.
      </p>
      <div style={{ display: "grid", gap: 14 }}>
        <label className="field">Name
          <input className="input" autoFocus placeholder="e.g. Added SkyUI and new textures" value={name} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.key === "Enter" && save()} />
        </label>
        <div className="row wrap" style={{ gap: 6, marginTop: -6 }}>
          {suggestions.map((s) => <button key={s} className="btn sm ghost" style={{ border: "1px solid var(--border)" }} onClick={() => setName(s)}>{s}</button>)}
        </div>
        <label className="field">Notes (optional)
          <textarea className="desc" placeholder="What did you change? Does it work?" value={desc} onChange={(e) => setDesc(e.target.value)} />
        </label>
        <div className="field" style={{ display: "grid", gap: 6 }}>
          <span style={{ fontSize: 12.5, fontWeight: 650, color: "var(--text-2)" }}>How well does it work?</span>
          <div className="seg">
            {(["stable", "experimental", "broken", "unmarked"] as Stability[]).map((s) => (
              <button key={s} className={(stability === s ? "on " : "") + s} onClick={() => setStability(s)}>
                {s === "unmarked" ? "Don't know yet" : s[0].toUpperCase() + s.slice(1)}
              </button>
            ))}
          </div>
        </div>
        {n > 0 && status && <div className="row small muted"><StatPills a={status.diff.added} m={status.diff.modified} r={status.diff.removed} /> since your last checkpoint</div>}
        {err && <Callout kind="danger">{err}</Callout>}
      </div>
    </Modal>
  );
}

// ------------------------------------------------------------------- restore
export type RestoreTarget = { checkpoint: Checkpoint; files: [number, string][] | null };

export function RestoreDialog({ target, onClose, onDone }: { target: RestoreTarget; onClose: () => void; onDone: (r: RestoreReport) => void }) {
  const [removeExtra, setRemoveExtra] = useState(true);
  const [plan, setPlan] = useState<RestorePlan | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [allowRunning, setAllowRunning] = useState(false);
  const [showFiles, setShowFiles] = useState(false);
  const run = useBusy();
  const single = target.files !== null;

  useEffect(() => {
    setPlan(null);
    setErr(null);
    api.planRestore(target.checkpoint.id, { files: target.files, removeExtra: !single && removeExtra })
      .then(setPlan)
      .catch((e) => setErr(errorMessage(e)));
  }, [target, removeExtra, single]);

  const go = async () => {
    setErr(null);
    try {
      const rep = await run({ title: single ? "Restoring file" : `Restoring “${target.checkpoint.name}”`, cancellable: true }, () =>
        api.restore(target.checkpoint.id, { files: target.files, removeExtra: !single && removeExtra }, allowRunning),
      );
      onDone(rep);
    } catch (e) {
      const k = errorKind(e);
      if (k === "cancelled") setErr("Restore stopped. If some files were already changed, your previous files are in the safety checkpoint. Use “Undo the interrupted restore” at the top of the window.");
      else setErr(errorMessage(e));
      api.planRestore(target.checkpoint.id, { files: target.files, removeExtra: !single && removeExtra }).then(setPlan).catch(() => {});
    }
  };

  const nothing = plan && plan.writes.length === 0 && plan.deletes.length === 0;
  const running = plan?.runningProcesses ?? [];
  const title = single ? `Restore ${target.files![0][1].split("/").pop()}` : `Restore “${target.checkpoint.name}”`;
  return (
    <Modal
      title={title}
      icon={<div className="hero-icon" style={{ width: 40, height: 40, borderRadius: 11, background: "var(--blue-soft)", color: "var(--blue)" }}><IconRestore /></div>}
      onClose={onClose}
      footer={<>
        <button className="btn ghost" onClick={onClose}>Cancel</button>
        <button className="btn primary" disabled={!plan || !!nothing || (running.length > 0 && !allowRunning)} onClick={go}>
          <IconRestore /> {single ? "Restore file" : "Restore checkpoint"}
        </button>
      </>}
    >
      {!plan && !err && <div className="row muted"><IconSpinner width={18} /> Checking what would change…</div>}
      {plan && (
        <>
          <p className="muted" style={{ marginTop: 0 }}>
            {single ? "This puts back the version of this file saved in the checkpoint. Other files stay as they are." : "Your tracked folders will be changed to match this checkpoint exactly."}
          </p>
          <div className="big-numbers">
            <div className="big-number"><b style={{ color: "var(--blue)" }}>{plan.writes.length.toLocaleString()}</b><span>{plan.writes.length === 1 ? "file restored" : "files restored"} · {bytes(plan.bytesToWrite)}</span></div>
            <div className="big-number"><b style={{ color: plan.deletes.length ? "var(--red)" : undefined }}>{plan.deletes.length.toLocaleString()}</b><span>extra files removed</span></div>
            <div className="big-number"><b>{plan.unchanged.toLocaleString()}</b><span>already identical</span></div>
          </div>
          {nothing ? (
            <Callout kind="info">Your files already match this checkpoint. There's nothing to restore.</Callout>
          ) : (
            <div style={{ display: "grid", gap: 10 }}>
              <Callout kind="safe">
                <b>Your current files are safe.</b> {plan.hasUnsavedChanges
                  ? "Before anything changes, ModCheckpoint saves them as a safety checkpoint, so you can undo this restore with one click."
                  : "They're already saved in your latest checkpoint, so you can switch back at any time."}{" "}
                Every restored file is checked against its backup.
              </Callout>
              {running.length > 0 && (
                <Callout kind="danger">
                  <b>The game seems to be running</b> ({running.join(", ")}). Close it first. Restoring while it runs can fail or corrupt saves.
                  <div className="row" style={{ marginTop: 8, gap: 8 }}><Check on={allowRunning} onChange={setAllowRunning} /> <span>Restore anyway (not recommended)</span></div>
                </Callout>
              )}
            </div>
          )}
          {!single && (
            <div className="row" style={{ marginTop: 14, padding: "12px 14px", border: "1px solid var(--border)", borderRadius: 11 }}>
              <div className="grow">
                <div style={{ fontWeight: 650 }}>Remove files that aren't in this checkpoint</div>
                <div className="faint small">For example, mods you installed later. They're kept in the safety checkpoint.</div>
              </div>
              <Toggle on={removeExtra} onChange={setRemoveExtra} />
            </div>
          )}
          {plan.workshopSkipped > 0 && <p className="faint small">{plural(plan.workshopSkipped, "Steam Workshop file")} won't be touched; Steam manages those.</p>}
          {(plan.writes.length > 0 || plan.deletes.length > 0) && (
            <div style={{ marginTop: 10 }}>
              <button className="btn sm ghost" onClick={() => setShowFiles((v) => !v)}>{showFiles ? "Hide" : "Show"} file list</button>
              {showFiles && (
                <div className="card" style={{ marginTop: 8, maxHeight: 220, overflowY: "auto" }}>
                  {[...plan.writes.map((w) => ({ ...w, k: "modified" })), ...plan.deletes.map((d) => ({ ...d, k: "removed" }))].slice(0, 400).map((f) => (
                    <div className="change" key={f.k + f.folderId + f.relPath}>
                      <span className={"badge " + f.k}>{f.k === "removed" ? "−" : "↺"}</span>
                      <span className="path"><span className="dir">{f.folderLabel} / </span>{f.relPath}</span>
                      <span className="size">{bytes(f.size)}</span>
                    </div>
                  ))}
                </div>
              )}
            </div>
          )}
        </>
      )}
      {err && <div style={{ marginTop: 12 }}><Callout kind="danger">{err}</Callout></div>}
    </Modal>
  );
}

// ---------------------------------------------------------------------- diff
export function DiffDialog({ title, change, oldSrc, newSrc, rightLabel, onClose }: {
  title: string; change: FileChange; oldSrc: TextSource; newSrc: TextSource; rightLabel: string; onClose: () => void;
}) {
  const [diff, setDiff] = useState<TextDiff | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const key = JSON.stringify([oldSrc, newSrc]); // sources are rebuilt on every parent render
  useEffect(() => {
    const [o, n] = JSON.parse(key) as [TextSource, TextSource];
    api.textDiff(o, n).then(setDiff).catch((e) => setErr(errorMessage(e)));
  }, [key]);
  const rows = useMemo(() => diff?.hunks ?? [], [diff]);
  return (
    <Modal wide title={<span className="row" style={{ gap: 8, minWidth: 0 }}><IconFile width={18} /> <span className="ellipsis mono" style={{ fontSize: 15 }}>{title}</span></span>} onClose={onClose}
      footer={<><span className="faint small grow"><span style={{ color: "var(--red)" }}>−</span> lines are from the older checkpoint, <span style={{ color: "var(--green)" }}>+</span> lines from the {rightLabel.toLowerCase()}</span><button className="btn" onClick={onClose}>Close</button></>}>
      {err && <Callout kind="warn">{err}</Callout>}
      {!diff && !err && <div className="row muted"><IconSpinner width={18} /> Loading…</div>}
      {diff && (
        <>
          <div className="row small" style={{ marginBottom: 10, gap: 14 }}>
            <span className="stat-pills"><span className="a">+{diff.insertions}</span><span className="r">−{diff.deletions}</span></span>
            <span className="muted">{change.folderLabel} · {change.change === "added" ? "new file" : change.change === "removed" ? "file removed" : "changed lines"}</span>
          </div>
          {diff.identical ? (
            <Callout kind="info">The text is identical (only invisible details such as line endings changed).</Callout>
          ) : (
            <div className="diff mono">
              <table>
                <tbody>
                  {rows.map((h, hi) => (
                    <FragmentRows key={hi} hunk={h} />
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </>
      )}
    </Modal>
  );
}

function FragmentRows({ hunk }: { hunk: TextDiff["hunks"][number] }) {
  return (
    <>
      <tr className="hunk"><td colSpan={3}>Lines {hunk.oldStart}–{hunk.oldStart + hunk.lines.filter((l) => l.kind !== "insert").length - 1}</td></tr>
      {hunk.lines.map((l, i) => (
        <tr key={i} className={l.kind}>
          <td className="no">{l.oldNo ?? ""}</td>
          <td className="no">{l.newNo ?? ""}</td>
          <td className="code"><span className="sign">{l.kind === "insert" ? "+" : l.kind === "delete" ? "−" : " "}</span>{l.text}</td>
        </tr>
      ))}
    </>
  );
}

// ------------------------------------------------------------------ profiles
type ProfileState = { mode: "new" } | { mode: "rename" | "delete"; id: number; name: string } | { mode: "switch"; id: number; name: string };

export function ProfileDialog({ state, gameId, profiles, activeId, onClose, onDone, onError }: {
  state: ProfileState; gameId: number; profiles: Profile[]; activeId: number | null; onClose: () => void; onDone: (msg?: string) => void; onError: (e: unknown) => void;
}) {
  const [name, setName] = useState(state.mode === "rename" ? state.name : "");
  const [copy, setCopy] = useState(true);
  const [delId, setDelId] = useState<number | null>(profiles.find((p) => p.id !== activeId)?.id ?? null);
  const [running, setRunning] = useState<string[]>([]);
  const run = useBusy();

  useEffect(() => { if (state.mode === "switch") api.runningProcesses(gameId).then(setRunning).catch(() => {}); }, [state.mode, gameId]);

  const icon = <div className="hero-icon" style={{ width: 40, height: 40, borderRadius: 11, background: "var(--blue-soft)", color: "var(--blue)" }}><IconLayers /></div>;
  const act = async (fn: () => Promise<unknown>, msg: string, title?: string) => {
    try {
      if (title) await run({ title, cancellable: true }, fn);
      else await fn();
      onDone(msg);
    } catch (e) {
      onError(e);
    }
  };

  if (state.mode === "switch") {
    return (
      <Modal title={`Switch to “${state.name}”?`} icon={icon} onClose={onClose} footer={<>
        <button className="btn ghost" onClick={onClose}>Cancel</button>
        <button className="btn primary" disabled={running.length > 0} onClick={() => act(() => api.switchProfile(gameId, state.id, false), `Switched to “${state.name}”.`, `Switching to “${state.name}”`)}>Switch profile</button>
      </>}>
        <p className="muted" style={{ marginTop: 0 }}>Your mod folders will be changed to match the latest checkpoint of <b>{state.name}</b>.</p>
        <Callout kind="safe">Any unsaved changes are saved to your current profile first, so nothing is lost. Switch back any time.</Callout>
        {running.length > 0 && <div style={{ marginTop: 10 }}><Callout kind="danger">Close the game first ({running.join(", ")}).</Callout></div>}
      </Modal>
    );
  }
  if (state.mode === "delete") {
    const others = profiles.filter((p) => p.id !== activeId);
    return (
      <Modal title="Delete a profile" icon={icon} onClose={onClose} footer={<>
        <button className="btn ghost" onClick={onClose}>Cancel</button>
        <button className="btn danger-solid" disabled={!delId} onClick={() => delId && act(() => api.deleteProfile(delId), "Profile deleted.")}>Delete profile</button>
      </>}>
        <p className="muted" style={{ marginTop: 0 }}>The profile and its checkpoints are removed from ModCheckpoint. Your game files are not touched. You can't delete the profile you're using.</p>
        <select className="input" value={delId ?? ""} onChange={(e) => setDelId(Number(e.target.value))}>
          {others.map((p) => <option key={p.id} value={p.id}>{p.name}</option>)}
        </select>
      </Modal>
    );
  }
  return (
    <Modal title={state.mode === "new" ? "New mod profile" : "Rename profile"} icon={icon} onClose={onClose} footer={<>
      <button className="btn ghost" onClick={onClose}>Cancel</button>
      <button className="btn primary" disabled={!name.trim()} onClick={() => state.mode === "new"
        ? act(() => api.createProfile(gameId, name, copy), `Profile “${name.trim()}” created. Switch to it from the profile menu.`)
        : act(() => api.renameProfile(state.id, name), "Profile renamed.")}>
        {state.mode === "new" ? "Create profile" : "Rename"}
      </button>
    </>}>
      {state.mode === "new" && <p className="muted" style={{ marginTop: 0 }}>Profiles are separate mod setups for the same game, like “Vanilla+”, “Survival” or “Multiplayer”. Each has its own timeline.</p>}
      <label className="field">Profile name
        <input className="input" autoFocus value={name} placeholder="e.g. Survival playthrough" onChange={(e) => setName(e.target.value)} />
      </label>
      {state.mode === "new" && (
        <div className="row" style={{ marginTop: 14 }}>
          <Check on={copy} onChange={setCopy} />
          <span className="grow">Start from my current setup <span className="faint small">(uses no extra space)</span></span>
        </div>
      )}
    </Modal>
  );
}

export function AlertIconBox() {
  return <div className="hero-icon" style={{ width: 40, height: 40, borderRadius: 11, background: "var(--red-soft)", color: "var(--red)" }}><IconAlert /></div>;
}

export function ShieldIconBox() {
  return <div className="hero-icon" style={{ width: 40, height: 40, borderRadius: 11, background: "var(--violet-soft)", color: "var(--violet)" }}><IconShield /></div>;
}
