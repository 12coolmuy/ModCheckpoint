import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  IconChanges, IconCheck, IconChevron, IconCompare, IconEye, IconFlag, IconFolder, IconGear, IconHistory, IconLink,
  IconPlay, IconPlus, IconRestore, IconSave, IconShield, IconSteam, IconTrash,
} from "../components/Icons";
import { Callout, ChangeList, KindIcon, Modal, StatPills, StatusPill, Tile, useToast } from "../components/ui";
import { api, errorKind, errorMessage, type Checkpoint, type Diff, type FileChange, type GameSummary, type Stability, type WorkingStatus } from "../lib/api";
import { useBusy } from "../lib/busy";
import { bytes, clock, fullDate, groupByDay, plural, relativeTime } from "../lib/format";
import { CreateCheckpointDialog, DiffDialog, ProfileDialog, RestoreDialog, type RestoreTarget } from "./dialogs";
import { GameSetup } from "./GameSetup";

type Tab = "changes" | "timeline" | "compare" | "setup";
type DiffReq = { title: string; change: FileChange; oldHash: string | null; newHash: string | null; working?: boolean };

export function GameView({ summary, initialTab, onChanged, onRemoved, changedTick }: {
  summary: GameSummary; initialTab?: string; onChanged: () => void; onRemoved: () => void; changedTick: number;
}) {
  const { game, profiles } = summary;
  const active = profiles.find((p) => p.id === game.activeProfileId) ?? profiles[0];
  const autoDiff = initialTab === "compare-diff";
  const [tab, setTab] = useState<Tab>(autoDiff ? "compare" : (initialTab as Tab) || "timeline");
  const [status, setStatus] = useState<WorkingStatus | null>(null);
  const [statusErr, setStatusErr] = useState<string | null>(null);
  const [checkpoints, setCheckpoints] = useState<Checkpoint[]>([]);
  const [selected, setSelected] = useState<number | null>(null);
  const [creating, setCreating] = useState(false);
  const [restore, setRestore] = useState<RestoreTarget | null>(null);
  const [diff, setDiff] = useState<DiffReq | null>(null);
  const [profileMenu, setProfileMenu] = useState(false);
  const [profileDlg, setProfileDlg] = useState<null | { mode: "new" } | { mode: "rename" | "delete"; id: number; name: string } | { mode: "switch"; id: number; name: string }>(null);
  const toast = useToast();
  const run = useBusy();

  const loadStatus = useCallback(() => {
    api.status(game.id).then((s) => { setStatus(s); setStatusErr(null); }).catch((e) => setStatusErr(errorMessage(e)));
  }, [game.id]);
  const loadCheckpoints = useCallback(async () => {
    if (!active) return;
    const cps = await api.listCheckpoints(active.id);
    setCheckpoints(cps);
    setSelected((s) => (s && cps.some((c) => c.id === s) ? s : cps[0]?.id ?? null));
  }, [active]);

  useEffect(() => { loadStatus(); loadCheckpoints(); }, [loadStatus, loadCheckpoints]);
  useEffect(() => { if (changedTick) loadStatus(); }, [changedTick, loadStatus]);

  const refreshAll = useCallback(() => { loadStatus(); loadCheckpoints(); onChanged(); }, [loadStatus, loadCheckpoints, onChanged]);
  const unsavedCount = status?.diff.changes.length ?? 0;
  const head = active?.headCheckpointId ?? null;

  const launch = async () => {
    try {
      const r = await run({ title: `Starting ${game.name}`, cancellable: true }, () => api.launchGame(game.id));
      toast({ kind: "ok", text: r.checkpoint ? "Saved a checkpoint, then started the game." : "Game started. No changes since your last checkpoint." });
      refreshAll();
    } catch (e) {
      toast({ kind: "err", text: errorMessage(e) });
    }
  };

  const doRestoreUndo = (safetyId: number) => {
    run({ title: "Undoing restore" }, () => api.restore(safetyId, { files: null, removeExtra: true }, true))
      .then(() => { toast({ kind: "ok", text: "Undone: your files are back to how they were." }); refreshAll(); })
      .catch((e) => toast({ kind: "err", text: errorMessage(e) }));
  };

  const selectedCp = checkpoints.find((c) => c.id === selected) ?? null;

  return (
    <>
      <div className="game-header">
        <div className="gh-row">
          <Tile name={game.name} large />
          <div className="gh-title">
            <h1>{game.name}</h1>
            <div className="gh-meta">
              <div className="profile-select">
                <button className="profile-btn" onClick={() => setProfileMenu((v) => !v)}>
                  <IconLayersSmall /> {active?.name ?? "Default"} <IconChevron />
                </button>
                {profileMenu && (
                  <>
                    <div style={{ position: "fixed", inset: 0, zIndex: 20 }} onClick={() => setProfileMenu(false)} />
                    <div className="menu">
                      <div className="faint small" style={{ padding: "4px 10px 6px", fontWeight: 700, letterSpacing: 0.5 }}>MOD PROFILES</div>
                      {profiles.map((p) => (
                        <div key={p.id} className="menu-item" onClick={() => { setProfileMenu(false); if (p.id !== active?.id) setProfileDlg({ mode: "switch", id: p.id, name: p.name }); }}>
                          <span style={{ width: 15 }}>{p.id === active?.id && <IconCheck style={{ color: "var(--blue)" }} />}</span>
                          <span className="grow">{p.name}</span>
                        </div>
                      ))}
                      <div className="menu-sep" />
                      <div className="menu-item" onClick={() => { setProfileMenu(false); setProfileDlg({ mode: "new" }); }}><IconPlus /> New profile…</div>
                      {active && <div className="menu-item" onClick={() => { setProfileMenu(false); setProfileDlg({ mode: "rename", id: active.id, name: active.name }); }}><IconGear /> Rename “{active.name}”…</div>}
                      {profiles.length > 1 && (
                        <div className="menu-item" onClick={() => { setProfileMenu(false); setProfileDlg({ mode: "delete", id: -1, name: "" }); }}><IconTrash /> Delete a profile…</div>
                      )}
                    </div>
                  </>
                )}
              </div>
              {game.steamAppId && <span className="chip"><IconSteam /> Steam · {game.steamAppId}</span>}
              <span className="chip"><IconFolder /> {plural(summary.folders.length, "folder")}</span>
              <span className="chip"><IconFlag /> {plural(summary.checkpointCount, "checkpoint")}</span>
            </div>
          </div>
          <button className="btn" onClick={() => setCreating(true)} disabled={!!status?.missingFolders.length}>
            <IconSave /> Save checkpoint
          </button>
          <button className="btn play" onClick={launch} title={game.exePath || game.steamAppId ? "A checkpoint is saved automatically before launch" : "Set the game's executable in Game setup"}>
            <IconPlay /> Play
          </button>
        </div>
        <div className="tabs">
          <button className={"tab" + (tab === "changes" ? " active" : "")} onClick={() => setTab("changes")}>
            <IconChanges width={16} /> Changes {unsavedCount > 0 && <span className="count">{unsavedCount}</span>}
          </button>
          <button className={"tab" + (tab === "timeline" ? " active" : "")} onClick={() => setTab("timeline")}>
            <IconHistory width={16} /> Timeline
          </button>
          <button className={"tab" + (tab === "compare" ? " active" : "")} onClick={() => setTab("compare")}>
            <IconCompare width={16} /> Compare
          </button>
          <button className={"tab" + (tab === "setup" ? " active" : "")} onClick={() => setTab("setup")}>
            <IconGear width={16} /> Game setup
          </button>
        </div>
      </div>

      <div className="scroll">
        <div className="content">
          {statusErr && <div style={{ marginBottom: 16 }}><Callout kind="danger">{statusErr}</Callout></div>}
          {!!status?.missingFolders.length && (
            <div style={{ marginBottom: 16 }}>
              <Callout kind="warn">
                {plural(status.missingFolders.length, "tracked folder")} can't be found: <b>{status.missingFolders.join(", ")}</b>. Reconnect {status.missingFolders.length === 1 ? "it" : "them"} in <a href="#" onClick={(e) => { e.preventDefault(); setTab("setup"); }} style={{ color: "inherit" }}>Game setup</a> before saving or restoring.
              </Callout>
            </div>
          )}

          {tab === "changes" && (
            <ChangesTab
              status={status}
              headCp={checkpoints.find((c) => c.id === head) ?? null}
              onSave={() => setCreating(true)}
              onDiff={(c) => setDiff({ title: c.relPath, change: c, oldHash: c.oldHash, newHash: null, working: true })}
              onDiscard={(c) => head && setRestore({ checkpoint: checkpoints.find((x) => x.id === head)!, files: [[c.folderId, c.relPath]] })}
            />
          )}

          {tab === "timeline" && (
            <div className="timeline-layout">
              <div>
                {unsavedCount > 0 && (
                  <div className="tl-item" style={{ animationDelay: "0ms" }}>
                    <div className="tl-rail"><div className="tl-node" style={{ background: "var(--bg)", boxShadow: "0 0 0 2px var(--amber)", borderStyle: "dashed" }} /></div>
                    <div className="tl-card" onClick={() => setTab("changes")} style={{ borderStyle: "dashed", borderColor: "rgba(245,176,65,0.35)" }}>
                      <div className="t"><span className="n" style={{ color: "var(--amber)" }}>Unsaved changes</span></div>
                      <div className="s"><StatPills a={status!.diff.added} m={status!.diff.modified} r={status!.diff.removed} /> <span>Click to review, then save a checkpoint</span></div>
                    </div>
                  </div>
                )}
                {checkpoints.length === 0 ? (
                  <div className="card empty">
                    <div className="hero-icon" style={{ background: "var(--blue-soft)", color: "var(--blue)" }}><IconFlag /></div>
                    <h3>No checkpoints yet</h3>
                    <p className="small" style={{ maxWidth: 380, margin: "0 auto 16px" }}>Save your first checkpoint now, while your mods work. It's your safe point to come back to.</p>
                    <button className="btn primary" onClick={() => setCreating(true)}><IconSave /> Save first checkpoint</button>
                  </div>
                ) : (
                  <Timeline checkpoints={checkpoints} selected={selected} head={head} onSelect={setSelected} />
                )}
              </div>
              {selectedCp && (
                <CheckpointDetail
                  key={selectedCp.id}
                  cp={selectedCp}
                  isHead={selectedCp.id === head}
                  onUpdated={(c) => setCheckpoints((cs) => cs.map((x) => (x.id === c.id ? c : x)))}
                  onRestore={() => setRestore({ checkpoint: selectedCp, files: null })}
                  onRestoreFile={(c) => setRestore({ checkpoint: selectedCp, files: [[c.folderId, c.relPath]] })}
                  onDiff={(c) => setDiff({ title: c.relPath, change: c, oldHash: c.oldHash, newHash: c.newHash })}
                  onDeleted={() => { setSelected(null); refreshAll(); }}
                />
              )}
            </div>
          )}

          {tab === "compare" && (
            <CompareTab
              checkpoints={checkpoints}
              autoOpen={autoDiff}
              onDiff={(c, title) => setDiff({ title, change: c, oldHash: c.oldHash, newHash: c.newHash })}
              onRestoreFile={(cp, c) => setRestore({ checkpoint: cp, files: [[c.folderId, c.relPath]] })}
            />
          )}

          {tab === "setup" && <GameSetup summary={summary} onChanged={refreshAll} onRemoved={onRemoved} />}
        </div>
      </div>

      {creating && (
        <CreateCheckpointDialog
          gameId={game.id}
          status={status}
          onClose={() => setCreating(false)}
          onCreated={(cp) => { setCreating(false); setSelected(cp.id); setTab("timeline"); refreshAll(); toast({ kind: "ok", text: `Checkpoint “${cp.name}” saved.` }); }}
        />
      )}
      {restore && (
        <RestoreDialog
          target={restore}
          onClose={() => setRestore(null)}
          onDone={(rep) => {
            setRestore(null);
            refreshAll();
            toast({
              kind: "ok",
              text: `Restored ${plural(rep.written, "file")}${rep.deleted ? `, removed ${plural(rep.deleted, "extra file")}` : ""}. Every file was verified.`,
              action: rep.safetyCheckpointId ? { label: "Undo", run: () => doRestoreUndo(rep.safetyCheckpointId!) } : undefined,
            });
          }}
        />
      )}
      {diff && (
        <DiffDialog
          title={diff.title}
          change={diff.change}
          oldSrc={diff.oldHash ? { type: "object", hash: diff.oldHash } : { type: "none" }}
          newSrc={diff.working ? { type: "working", folderId: diff.change.folderId, relPath: diff.change.relPath } : diff.newHash ? { type: "object", hash: diff.newHash } : { type: "none" }}
          rightLabel={diff.working ? "Your current file" : "Newer checkpoint"}
          onClose={() => setDiff(null)}
        />
      )}
      {profileDlg && (
        <ProfileDialog
          state={profileDlg}
          gameId={game.id}
          profiles={profiles}
          activeId={active?.id ?? null}
          onClose={() => setProfileDlg(null)}
          onDone={(msg) => { setProfileDlg(null); refreshAll(); if (msg) toast({ kind: "ok", text: msg }); }}
          onError={(e) => toast({ kind: "err", text: errorKind(e) === "gameRunning" ? "Close the game before switching profiles." : errorMessage(e) })}
        />
      )}
    </>
  );
}

function IconLayersSmall() {
  return <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="var(--blue)" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round"><path d="m12 3 9 5-9 5-9-5z" /><path d="m3 13 9 5 9-5" /></svg>;
}

// ------------------------------------------------------------------- changes
function ChangesTab({ status, headCp, onSave, onDiff, onDiscard }: {
  status: WorkingStatus | null; headCp: Checkpoint | null; onSave: () => void; onDiff: (c: FileChange) => void; onDiscard: (c: FileChange) => void;
}) {
  if (!status) return <div className="card empty">Checking your folders…</div>;
  const n = status.diff.changes.length;
  return (
    <div style={{ display: "grid", gap: 16 }}>
      <div className="card hero-status">
        <div className="hero-icon" style={{ background: n ? "var(--amber-soft)" : "var(--green-soft)", color: n ? "var(--amber)" : "var(--green)" }}>
          {n ? <IconChanges /> : <IconCheck />}
        </div>
        <div className="grow">
          <h2>{n ? `${plural(n, "file")} changed since your last checkpoint` : "Everything is saved"}</h2>
          <div className="muted small">
            {headCp ? <>Compared with “{headCp.name}” from {relativeTime(headCp.createdAt)}.</> : "You haven't saved a checkpoint yet."}{" "}
            {plural(status.fileCount, "file")} tracked · {bytes(status.totalSize)}
          </div>
        </div>
        {n > 0 && <StatPills a={status.diff.added} m={status.diff.modified} r={status.diff.removed} />}
        <button className="btn primary" onClick={onSave} disabled={!!status.missingFolders.length}><IconSave /> Save checkpoint</button>
      </div>
      {status.skippedLinks.length > 0 && (
        <Callout kind="info" icon={<IconLink />}>
          {plural(status.skippedLinks.length, "link")} (symbolic links or junctions) {status.skippedLinks.length === 1 ? "was" : "were"} skipped for safety and {status.skippedLinks.length === 1 ? "isn't" : "aren't"} backed up: <span className="mono">{status.skippedLinks.slice(0, 3).join(", ")}{status.skippedLinks.length > 3 ? "…" : ""}</span>
        </Callout>
      )}
      {n > 0 && (
        <div className="card">
          <ChangeList
            changes={status.diff.changes}
            onOpen={onDiff}
            actions={(c) => c.change !== "added" && headCp ? (
              <button className="btn sm" onClick={() => onDiscard(c)} title="Put back the version from your last checkpoint"><IconRestore /> Undo change</button>
            ) : null}
          />
        </div>
      )}
    </div>
  );
}

// ------------------------------------------------------------------ timeline
function Timeline({ checkpoints, selected, head, onSelect }: { checkpoints: Checkpoint[]; selected: number | null; head: number | null; onSelect: (id: number) => void }) {
  const groups = useMemo(() => groupByDay(checkpoints), [checkpoints]);
  let i = 0;
  return (
    <div className="timeline">
      {groups.map((g) => (
        <div key={g.label}>
          <div className="tl-day">{g.label}</div>
          {g.items.map((c) => (
            <div className="tl-item" key={c.id} style={{ animationDelay: `${Math.min(i++, 12) * 25}ms` }}>
              <div className="tl-rail"><div className={`tl-node ${c.status} ${c.id === head ? "current" : ""}`} /></div>
              <div className={"tl-card" + (selected === c.id ? " selected" : "")} onClick={() => onSelect(c.id)}>
                <div className="t">
                  <span className="n">{c.name}</span>
                  {c.id === head && <span className="current-pill">Current</span>}
                  <StatusPill status={c.status} />
                </div>
                <div className="s">
                  <span>{clock(c.createdAt)}</span>
                  <KindIcon kind={c.kind} />
                  <StatPills a={c.added} m={c.modified} r={c.removed} />
                </div>
              </div>
            </div>
          ))}
        </div>
      ))}
    </div>
  );
}

function CheckpointDetail({ cp, isHead, onUpdated, onRestore, onRestoreFile, onDiff, onDeleted }: {
  cp: Checkpoint; isHead: boolean; onUpdated: (c: Checkpoint) => void; onRestore: () => void; onRestoreFile: (c: FileChange) => void;
  onDiff: (c: FileChange) => void; onDeleted: () => void;
}) {
  const [name, setName] = useState(cp.name);
  const [desc, setDesc] = useState(cp.description);
  const [changes, setChanges] = useState<Diff | null>(null);
  const [confirmDelete, setConfirmDelete] = useState<number | null>(null);
  const toast = useToast();
  const saving = useRef(false);

  useEffect(() => { api.checkpointChanges(cp.id).then(setChanges).catch(() => setChanges(null)); }, [cp.id]);

  const save = async (patch: { name?: string; description?: string; status?: Stability }) => {
    if (saving.current) return;
    saving.current = true;
    try {
      const n = patch.name ?? name;
      if (!n.trim()) { setName(cp.name); return; }
      const c = await api.updateCheckpoint(cp.id, n, patch.description ?? desc, patch.status ?? cp.status);
      onUpdated(c);
    } catch (e) {
      toast({ kind: "err", text: errorMessage(e) });
    } finally {
      saving.current = false;
    }
  };

  const del = async () => {
    try {
      const r = await api.deleteCheckpoint(cp.id, cp.status === "stable");
      setConfirmDelete(null);
      toast({ kind: "ok", text: `Checkpoint deleted${r.bytesFreed ? ` · ${bytes(r.bytesFreed)} freed` : ""}.` });
      onDeleted();
    } catch (e) {
      toast({ kind: "err", text: errorMessage(e) });
    }
  };

  const statuses: Stability[] = ["stable", "experimental", "broken", "unmarked"];
  const colors: Record<Stability, string> = { stable: "var(--green)", experimental: "var(--amber)", broken: "var(--red)", unmarked: "var(--text-3)" };
  return (
    <div className="card detail">
      <div className="detail-h">
        <input className="title" value={name} onChange={(e) => setName(e.target.value)} onBlur={() => name !== cp.name && save({ name })} onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()} />
        <div className="row small muted" style={{ marginTop: 2, marginBottom: 12, gap: 12 }}>
          <span>{fullDate(cp.createdAt)}</span>
          <KindIcon kind={cp.kind} />
          {isHead && <span className="current-pill">Current</span>}
        </div>
        <div className="seg" role="radiogroup" aria-label="How well does this setup work?">
          {statuses.map((s) => (
            <button key={s} className={(cp.status === s ? "on " : "") + s} onClick={() => save({ status: s })}>
              <span className="sw" style={{ background: colors[s] }} />
              {s === "unmarked" ? "Not rated" : s[0].toUpperCase() + s.slice(1)}
            </button>
          ))}
        </div>
        <textarea className="desc" style={{ marginTop: 12 }} placeholder="Add a note, e.g. “Works with 120 mods, no crashes after 3 hours.”" value={desc} onChange={(e) => setDesc(e.target.value)} onBlur={() => desc !== cp.description && save({ description: desc })} />
        {cp.kind === "safety" && (
          <div style={{ marginTop: 12 }}><Callout kind="safe">Saved automatically right before a restore, so you can always go back to how things were.</Callout></div>
        )}
      </div>
      <div className="facts">
        <div className="fact"><b>{cp.fileCount.toLocaleString()}</b><span>FILES</span></div>
        <div className="fact"><b>{bytes(cp.totalSize)}</b><span>TOTAL SIZE</span></div>
        <div className="fact"><b><StatPills a={cp.added} m={cp.modified} r={cp.removed} /></b><span>VS. PREVIOUS</span></div>
      </div>
      <div className="row" style={{ padding: "14px 20px" }}>
        <button className="btn primary" onClick={onRestore}><IconRestore /> Restore this checkpoint</button>
        <span className="grow" />
        <button className="btn danger" onClick={() => api.uniqueBytes(cp.id).then(setConfirmDelete)}><IconTrash /> Delete</button>
      </div>
      <div style={{ borderTop: "1px solid var(--border)" }}>
        <div className="section-title" style={{ padding: "14px 20px 4px" }}>What changed in this checkpoint</div>
        {changes ? (
          <ChangeList
            changes={changes.changes}
            emptyText="Same files as the checkpoint before it."
            onOpen={onDiff}
            actions={(c) => c.change !== "removed" ? <button className="btn sm" onClick={() => onRestoreFile(c)}><IconRestore /> Restore file</button> : null}
          />
        ) : (
          <div className="empty small">Loading…</div>
        )}
      </div>
      {confirmDelete !== null && (
        <Modal title="Delete this checkpoint?" onClose={() => setConfirmDelete(null)} footer={<>
          <button className="btn ghost" onClick={() => setConfirmDelete(null)}>Keep it</button>
          <button className="btn danger-solid" onClick={del}><IconTrash /> Delete checkpoint</button>
        </>}>
          <p className="muted" style={{ marginTop: 0 }}>
            “{cp.name}” will be removed from your timeline. Your game files are not touched. Files that other checkpoints also contain stay saved.
          </p>
          <Callout kind="info">This frees about <b>{bytes(confirmDelete)}</b> of backup storage.</Callout>
          {cp.status === "stable" && <div style={{ marginTop: 10 }}><Callout kind="warn">This checkpoint is marked <b>Stable</b>. Make sure you have another working checkpoint before deleting it.</Callout></div>}
        </Modal>
      )}
    </div>
  );
}

// ------------------------------------------------------------------- compare
function CompareTab({ checkpoints, autoOpen, onDiff, onRestoreFile }: {
  checkpoints: Checkpoint[]; autoOpen?: boolean; onDiff: (c: FileChange, title: string) => void; onRestoreFile: (cp: Checkpoint, c: FileChange) => void;
}) {
  const opened = useRef(false);
  const [from, setFrom] = useState<number | null>(checkpoints[1]?.id ?? null);
  const [to, setTo] = useState<number | null>(checkpoints[0]?.id ?? null);
  const [diff, setDiff] = useState<Diff | null>(null);
  const [err, setErr] = useState<string | null>(null);

  // Checkpoints may arrive after the tab mounts (or change): keep the selection valid.
  useEffect(() => {
    const ids = checkpoints.map((c) => c.id);
    if (to === null || !ids.includes(to)) setTo(checkpoints[0]?.id ?? null);
    if (from === null || !ids.includes(from)) setFrom(checkpoints[1]?.id ?? null);
  }, [checkpoints]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (from && to && from !== to) {
      setDiff(null);
      api.compare(from, to).then((d) => {
        setDiff(d);
        const first = d.changes.find((c) => c.change === "modified" && c.textDiffable);
        if (autoOpen && first && !opened.current) {
          opened.current = true;
          onDiff(first, first.relPath);
        }
      }).catch((e) => setErr(errorMessage(e)));
    } else setDiff(null);
  }, [from, to]);

  if (checkpoints.length < 2) {
    return (
      <div className="card empty">
        <div className="hero-icon" style={{ background: "var(--blue-soft)", color: "var(--blue)" }}><IconCompare /></div>
        <h3>Compare needs two checkpoints</h3>
        <p className="small">Save another checkpoint after changing your mods, then compare any two of them here.</p>
      </div>
    );
  }
  const opt = (c: Checkpoint) => <option key={c.id} value={c.id}>{c.name} · {relativeTime(c.createdAt)}</option>;
  const toCp = checkpoints.find((c) => c.id === to)!;
  const fromCp = checkpoints.find((c) => c.id === from)!;
  return (
    <div style={{ display: "grid", gap: 16 }}>
      <div className="card card-pad">
        <div className="row wrap" style={{ gap: 14 }}>
          <label className="field grow">Older
            <select className="input" value={from ?? ""} onChange={(e) => setFrom(Number(e.target.value))}>{checkpoints.map(opt)}</select>
          </label>
          <button className="btn ghost" style={{ marginTop: 20 }} title="Swap" onClick={() => { setFrom(to); setTo(from); }}>⇄</button>
          <label className="field grow">Newer
            <select className="input" value={to ?? ""} onChange={(e) => setTo(Number(e.target.value))}>{checkpoints.map(opt)}</select>
          </label>
        </div>
        {diff && (
          <div className="row" style={{ marginTop: 14, gap: 18 }}>
            <StatPills a={diff.added} m={diff.modified} r={diff.removed} />
            <span className="muted small">{plural(diff.added, "file")} added · {plural(diff.modified, "file")} changed · {plural(diff.removed, "file")} removed · {plural(diff.unchanged, "file")} identical</span>
          </div>
        )}
      </div>
      {err && <Callout kind="danger">{err}</Callout>}
      {from === to ? (
        <Callout kind="info">Pick two different checkpoints.</Callout>
      ) : diff ? (
        <div className="card">
          <ChangeList
            changes={diff.changes}
            emptyText="These two checkpoints contain exactly the same files."
            onOpen={(c) => onDiff(c, `${c.relPath} · “${fromCp.name}” → “${toCp.name}”`)}
            actions={(c) => (
              <>
                {c.change !== "added" && <button className="btn sm" onClick={() => onRestoreFile(fromCp, c)} title={`Restore the version from “${fromCp.name}”`}><IconRestore /> Older</button>}
                {c.change !== "removed" && <button className="btn sm" onClick={() => onRestoreFile(toCp, c)} title={`Restore the version from “${toCp.name}”`}><IconRestore /> Newer</button>}
              </>
            )}
          />
        </div>
      ) : (
        <div className="card empty small">Comparing…</div>
      )}
      <p className="faint small" style={{ margin: 0 }}><IconEye width={13} style={{ verticalAlign: -2 }} /> Click a text file (.ini, .json, .xml, plugins.txt…) to see exactly which lines changed. <IconShield width={13} style={{ verticalAlign: -2, marginLeft: 8 }} /> Restoring a file always saves a safety checkpoint first.</p>
    </div>
  );
}
