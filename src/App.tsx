import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useState } from "react";
import logo from "../assets/logo-1024.png";
import { IconAlert, IconGear, IconPlus, IconStorage } from "./components/Icons";
import { Tile, useToast } from "./components/ui";
import { api, errorMessage, type AppInfo, type GameSummary } from "./lib/api";
import { useBusy } from "./lib/busy";
import { plural, relativeTime } from "./lib/format";
import { AddGameDialog } from "./views/AddGame";
import { GameView } from "./views/GameView";
import { SettingsView } from "./views/SettingsView";
import { StorageView } from "./views/StorageView";
import { Welcome } from "./views/Welcome";

type View = { type: "game"; id: number; tab?: string } | { type: "storage" } | { type: "settings" } | { type: "welcome" };

export default function App() {
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [games, setGames] = useState<GameSummary[]>([]);
  const [view, setView] = useState<View>({ type: "welcome" });
  const [adding, setAdding] = useState(false);
  const [unsaved, setUnsaved] = useState<Record<number, boolean>>({});
  const [changedTick, setChangedTick] = useState(0);
  const toast = useToast();
  const run = useBusy();

  const reload = useCallback(async () => {
    const [i, g] = await Promise.all([api.appInfo(), api.listGames()]);
    setInfo(i);
    setGames(g);
    return { info: i, games: g };
  }, []);

  useEffect(() => {
    reload().then(({ info: i, games: g }) => {
      // MODCHECKPOINT_START_VIEW ("timeline", "compare:Skyrim", "storage", …) is used by the screenshot tooling.
      const [sv, gameHint] = (i.startView ?? "").split(":");
      if (sv === "storage") setView({ type: "storage" });
      else if (sv === "settings") setView({ type: "settings" });
      else if (g.length) {
        const pick = (gameHint && g.find((x) => x.game.name.toLowerCase().includes(gameHint.toLowerCase()))) || g[0];
        setView({ type: "game", id: pick.game.id, tab: sv || undefined });
      }
    });
  }, [reload]);

  // Unsaved-change dots in the sidebar.
  const refreshDots = useCallback(async (ids?: number[]) => {
    const targets = ids ?? games.map((g) => g.game.id);
    const results = await Promise.all(targets.map((id) => api.status(id).then((s) => [id, !s.diff.changes.length ? false : true] as const).catch(() => [id, false] as const)));
    setUnsaved((u) => ({ ...u, ...Object.fromEntries(results) }));
  }, [games]);

  useEffect(() => {
    if (games.length) refreshDots();
  }, [games.length]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    const un = listen<number[]>("folders-changed", (e) => {
      refreshDots(e.payload);
      setChangedTick((t) => t + 1);
    });
    return () => {
      un.then((f) => f());
    };
  }, [refreshDots]);

  const current = view.type === "game" ? games.find((g) => g.game.id === view.id) : undefined;
  const onGameChanged = useCallback(async () => {
    await reload();
    if (view.type === "game") refreshDots([view.id]);
  }, [reload, view, refreshDots]);

  const undoInterrupted = () =>
    run({ title: "Undoing interrupted restore" }, () => api.undoInterrupted())
      .then(() => { toast({ kind: "ok", text: "Your files are back to how they were before the interrupted restore." }); onGameChanged(); })
      .catch((e) => toast({ kind: "err", text: errorMessage(e) }));

  return (
    <div className="app">
      <aside className="sidebar">
        <div className="brand">
          <img src={logo} alt="" />
          <div>
            <b>ModCheckpoint</b>
            <span>Save points for your mods</span>
          </div>
        </div>
        <div className="side-label">LIBRARY</div>
        <div className="game-list">
          {games.map((g) => (
            <div key={g.game.id} className={"game-item" + (view.type === "game" && view.id === g.game.id ? " active" : "")} onClick={() => setView({ type: "game", id: g.game.id })}>
              <Tile name={g.game.name} />
              <div className="meta">
                <div className="name">{g.game.name}</div>
                <div className="sub">
                  {g.checkpointCount ? `${plural(g.checkpointCount, "checkpoint")} · ${relativeTime(g.lastCheckpointAt!)}` : "No checkpoints yet"}
                </div>
              </div>
              {unsaved[g.game.id] && <span className="dot-unsaved" title="Unsaved changes" />}
            </div>
          ))}
          <button className="nav-btn" style={{ marginTop: 6 }} onClick={() => setAdding(true)}>
            <IconPlus /> Add a game
          </button>
        </div>
        <div className="side-footer">
          <button className={"nav-btn" + (view.type === "storage" ? " active" : "")} onClick={() => setView({ type: "storage" })}>
            <IconStorage /> Storage
          </button>
          <button className={"nav-btn" + (view.type === "settings" ? " active" : "")} onClick={() => setView({ type: "settings" })}>
            <IconGear /> Settings
          </button>
        </div>
      </aside>

      <main className="main">
        {info?.pendingJournal && (
          <div className="banner">
            <IconAlert />
            <div className="grow">
              <b>A restore was interrupted.</b> Some files may be half-restored. Your files from before the restore are safe in a safety checkpoint.
            </div>
            <button className="btn sm" onClick={undoInterrupted}>Undo the interrupted restore</button>
            <button className="btn sm ghost" onClick={() => api.dismissInterrupted().then(reload)}>Keep files as they are</button>
          </div>
        )}
        {view.type === "game" && current ? (
          <GameView key={current.game.id} summary={current} initialTab={view.tab} onChanged={onGameChanged} onRemoved={async () => { const r = await reload(); setView(r.games.length ? { type: "game", id: r.games[0].game.id } : { type: "welcome" }); }} changedTick={changedTick} />
        ) : view.type === "storage" ? (
          <StorageView onChanged={reload} />
        ) : view.type === "settings" ? (
          <SettingsView info={info} onImported={async (id) => { await reload(); setView({ type: "game", id }); }} />
        ) : (
          <Welcome onAdd={() => setAdding(true)} steamFound={info?.steamFound ?? false} />
        )}
      </main>

      {adding && (
        <AddGameDialog
          onClose={() => setAdding(false)}
          onAdded={async (id) => {
            setAdding(false);
            await reload();
            setView({ type: "game", id });
          }}
        />
      )}
    </div>
  );
}
