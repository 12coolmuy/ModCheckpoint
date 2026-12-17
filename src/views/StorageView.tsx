import { useCallback, useEffect, useState } from "react";
import { IconShield, IconStorage, IconTrash } from "../components/Icons";
import { Callout, KindIcon, useToast } from "../components/ui";
import { api, errorMessage, type StorageReport } from "../lib/api";
import { useBusy } from "../lib/busy";
import { bytes, plural, relativeTime } from "../lib/format";

const COLORS = ["#66c0f4", "#3ee08f", "#a78bfa", "#f5b041", "#ff8fa3", "#7dd3c0", "#c4b5fd", "#fca5a5"];

export function StorageView({ onChanged }: { onChanged: () => void }) {
  const [rep, setRep] = useState<StorageReport | null>(null);
  const [selected, setSelected] = useState<Set<number>>(new Set());
  const toast = useToast();
  const run = useBusy();
  const load = useCallback(() => api.storageReport().then(setRep).catch((e) => toast({ kind: "err", text: errorMessage(e) })), [toast]);
  useEffect(() => { load(); }, [load]);

  if (!rep) return <div className="content muted">Loading…</div>;
  const saved = Math.max(0, rep.logicalBytes - rep.storedBytes);
  const total = rep.games.reduce((s, g) => s + g.storedBytes, 0) || 1;
  const cleanupBytes = rep.cleanup.filter((c) => selected.has(c.checkpoint.id)).reduce((s, c) => s + c.uniqueBytes, 0);

  const verify = async () => {
    try {
      const v = await run({ title: "Verifying every backed-up file", cancellable: true }, () => api.verifyAll());
      if (!v.corrupted.length && !v.missing.length) toast({ kind: "ok", text: `All ${v.checked.toLocaleString()} stored files are intact.` });
      else toast({ kind: "err", text: `${v.corrupted.length} corrupted and ${v.missing.length} missing file(s) found. Restores that need them will be refused.` });
    } catch (e) { toast({ kind: "err", text: errorMessage(e) }); }
  };

  const cleanUp = async () => {
    let freed = 0;
    try {
      await run({ title: "Removing old automatic checkpoints" }, async () => {
        for (const id of selected) freed += (await api.deleteCheckpoint(id, false)).bytesFreed;
      });
      toast({ kind: "ok", text: `${plural(selected.size, "checkpoint")} removed · ${bytes(freed)} freed.` });
      setSelected(new Set());
      load();
      onChanged();
    } catch (e) { toast({ kind: "err", text: errorMessage(e) }); load(); }
  };

  return (
    <div className="scroll">
      <div className="content" style={{ maxWidth: 1080 }}>
        <div className="row" style={{ marginBottom: 18 }}>
          <div className="hero-icon" style={{ background: "var(--blue-soft)", color: "var(--blue)" }}><IconStorage /></div>
          <div className="grow">
            <h1 style={{ margin: 0, fontSize: 24, letterSpacing: -0.4 }}>Storage</h1>
            <div className="muted small mono">{rep.dataDir}</div>
          </div>
          <button className="btn" onClick={() => api.openFolder(rep.dataDir)}>Open folder</button>
          <button className="btn" onClick={verify}><IconShield /> Verify backups</button>
        </div>

        <div className="storage-grid">
          <div className="card kpi"><span>BACKUPS USE</span><b>{bytes(rep.storedBytes)}</b></div>
          <div className="card kpi"><span>SAVED BY DEDUPLICATION</span><b style={{ color: "var(--green)" }}>{bytes(saved)}</b></div>
          <div className="card kpi"><span>UNIQUE FILES STORED</span><b>{rep.objectCount.toLocaleString()}</b></div>
          <div className="card kpi"><span>FREE ON THIS DRIVE</span><b>{bytes(rep.freeBytes)}</b></div>
        </div>
        <p className="faint small">All checkpoints together describe {bytes(rep.logicalBytes)} of files, but identical files are stored only once, so they use {bytes(rep.storedBytes)}.</p>

        <div className="card" style={{ marginTop: 18 }}>
          <div className="card-pad" style={{ paddingBottom: 10 }}>
            <div className="section-title">By game</div>
            <div className="usage-bar">
              {rep.games.map((g, i) => <div key={g.gameId} title={`${g.name}: ${bytes(g.storedBytes)}`} style={{ width: `${(g.storedBytes / total) * 100}%`, background: COLORS[i % COLORS.length] }} />)}
            </div>
          </div>
          <table className="plain">
            <thead><tr><th>Game</th><th>Checkpoints</th><th>Files described</th><th>Space used</th></tr></thead>
            <tbody>
              {rep.games.map((g, i) => (
                <tr key={g.gameId}>
                  <td><span className="row" style={{ gap: 8 }}><span style={{ width: 9, height: 9, borderRadius: 3, background: COLORS[i % COLORS.length] }} />{g.name}</span></td>
                  <td>{g.checkpoints}</td>
                  <td className="muted">{bytes(g.logicalBytes)}</td>
                  <td><b>{bytes(g.storedBytes)}</b></td>
                </tr>
              ))}
              {rep.games.length === 0 && <tr><td colSpan={4} className="faint">No games yet.</td></tr>}
            </tbody>
          </table>
        </div>

        <div className="card" style={{ marginTop: 18 }}>
          <div className="row card-pad">
            <div className="grow">
              <h3 style={{ margin: 0 }}>Clean up</h3>
              <div className="faint small">Automatic checkpoints (safety, before launch, profile switches) older than two weeks. Stable and current checkpoints are never suggested.</div>
            </div>
            <button className="btn danger" disabled={!selected.size} onClick={cleanUp}><IconTrash /> Remove {selected.size || ""} {selected.size ? `· free ${bytes(cleanupBytes)}` : ""}</button>
          </div>
          {rep.cleanup.length === 0 ? (
            <div style={{ padding: "0 20px 18px" }}><Callout kind="safe">Nothing to clean up. Old automatic checkpoints will show up here.</Callout></div>
          ) : (
            <table className="plain">
              <thead><tr><th style={{ width: 36 }}><input type="checkbox" checked={selected.size === rep.cleanup.length} onChange={(e) => setSelected(e.target.checked ? new Set(rep.cleanup.map((c) => c.checkpoint.id)) : new Set())} /></th><th>Checkpoint</th><th>Game / profile</th><th>Type</th><th>Frees</th></tr></thead>
              <tbody>
                {rep.cleanup.map((c) => (
                  <tr key={c.checkpoint.id}>
                    <td><input type="checkbox" checked={selected.has(c.checkpoint.id)} onChange={(e) => { const s = new Set(selected); if (e.target.checked) s.add(c.checkpoint.id); else s.delete(c.checkpoint.id); setSelected(s); }} /></td>
                    <td>{c.checkpoint.name}<div className="faint small">{relativeTime(c.checkpoint.createdAt)}</div></td>
                    <td className="muted">{c.gameName} · {c.profileName}</td>
                    <td className="small muted"><KindIcon kind={c.checkpoint.kind} /></td>
                    <td>{bytes(c.uniqueBytes)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
      </div>
    </div>
  );
}
