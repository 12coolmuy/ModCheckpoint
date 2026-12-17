import { listen } from "@tauri-apps/api/event";
import { createContext, useCallback, useContext, useEffect, useState, type ReactNode } from "react";
import { api, type ProgressEvent } from "./api";

type RunOpts = { title: string; cancellable?: boolean };
type Runner = <T>(opts: RunOpts, fn: () => Promise<T>) => Promise<T>;

const BusyCtx = createContext<Runner>((_o, fn) => fn());
export const useBusy = () => useContext(BusyCtx);

export function BusyProvider({ children }: { children: ReactNode }) {
  const [job, setJob] = useState<RunOpts | null>(null);
  const [prog, setProg] = useState<ProgressEvent | null>(null);
  const [cancelling, setCancelling] = useState(false);

  useEffect(() => {
    const un = listen<ProgressEvent>("progress", (e) => setProg(e.payload));
    return () => {
      un.then((f) => f());
    };
  }, []);

  const run: Runner = useCallback(async (opts, fn) => {
    setJob(opts);
    setProg(null);
    setCancelling(false);
    try {
      return await fn();
    } finally {
      setJob(null);
      setProg(null);
    }
  }, []);

  const pct = prog && prog.total > 0 ? Math.min(100, (prog.done / prog.total) * 100) : 0;
  return (
    <BusyCtx.Provider value={run}>
      {children}
      {job && (
        <div className="backdrop" style={{ zIndex: 70 }}>
          <div className="modal progress-card">
            <h3 style={{ margin: "0 0 6px", fontSize: 17 }}>{job.title}</h3>
            <div className="muted small ellipsis" style={{ minHeight: 18, marginBottom: 14 }}>
              {cancelling ? "Stopping safely…" : prog?.phase ?? "Working…"}
            </div>
            <div className={"bar" + (pct === 0 ? " indet" : "")}>
              <div style={{ width: pct + "%" }} />
            </div>
            <div className="row" style={{ marginTop: 16 }}>
              <span className="faint small grow">{pct > 0 ? `${Math.round(pct)}%` : ""}</span>
              {job.cancellable && (
                <button className="btn sm" disabled={cancelling} onClick={() => { setCancelling(true); api.cancel(); }}>
                  Cancel
                </button>
              )}
            </div>
          </div>
        </div>
      )}
    </BusyCtx.Provider>
  );
}
