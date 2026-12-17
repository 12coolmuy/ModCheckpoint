import { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import type { CheckpointKind, FileChange, Stability } from "../lib/api";
import { bytes, gameTile, KIND_LABEL, splitPath, STATUS_LABEL } from "../lib/format";
import { IconAlert, IconCheck, IconFlag, IconInfo, IconRocket, IconShield, IconSwap, IconUpload, IconX } from "./Icons";

export function Tile({ name, large }: { name: string; large?: boolean }) {
  const t = gameTile(name);
  return (
    <div className={"tile" + (large ? " lg" : "")} style={{ background: `linear-gradient(135deg, ${t.from}, ${t.to})` }}>
      {t.initials}
    </div>
  );
}

export function StatusPill({ status }: { status: Stability }) {
  if (status === "unmarked") return null;
  return <span className={"status-pill " + status}>{STATUS_LABEL[status]}</span>;
}

export function KindIcon({ kind }: { kind: CheckpointKind }) {
  const I = kind === "safety" ? IconShield : kind === "launch" ? IconRocket : kind === "profileSwitch" ? IconSwap : kind === "import" ? IconUpload : IconFlag;
  return (
    <span className="kind-icon" style={{ color: kind === "safety" ? "var(--violet)" : undefined }}>
      <I /> {KIND_LABEL[kind]}
    </span>
  );
}

export function StatPills({ a, m, r }: { a: number; m: number; r: number }) {
  if (!a && !m && !r) return <span className="faint small">No file changes</span>;
  return (
    <span className="stat-pills">
      {a > 0 && <span className="a">+{a}</span>}
      {m > 0 && <span className="m">~{m}</span>}
      {r > 0 && <span className="r">−{r}</span>}
    </span>
  );
}

export function Toggle({ on, onChange, disabled }: { on: boolean; onChange: (v: boolean) => void; disabled?: boolean }) {
  return <button type="button" aria-pressed={on} className={"toggle" + (on ? " on" : "")} disabled={disabled} onClick={() => onChange(!on)} style={{ opacity: disabled ? 0.5 : 1 }} />;
}

export function Check({ on, onChange }: { on: boolean; onChange: (v: boolean) => void }) {
  return (
    <span role="checkbox" aria-checked={on} className={"check" + (on ? " on" : "")} onClick={() => onChange(!on)}>
      {on && <IconCheck />}
    </span>
  );
}

export function Modal({ title, icon, children, footer, onClose, wide }: { title: ReactNode; icon?: ReactNode; children: ReactNode; footer?: ReactNode; onClose?: () => void; wide?: boolean }) {
  useEffect(() => {
    const k = (e: KeyboardEvent) => e.key === "Escape" && onClose?.();
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, [onClose]);
  return (
    <div className="backdrop" onMouseDown={(e) => e.target === e.currentTarget && onClose?.()}>
      <div className={"modal" + (wide ? " wide" : "")} role="dialog" aria-modal="true">
        <div className="modal-h">
          {icon}
          <h2 className="grow">{title}</h2>
          {onClose && (
            <button className="icon-btn" onClick={onClose} aria-label="Close">
              <IconX />
            </button>
          )}
        </div>
        <div className="modal-b">{children}</div>
        {footer && <div className="modal-f">{footer}</div>}
      </div>
    </div>
  );
}

export function Callout({ kind, children, icon }: { kind: "info" | "safe" | "warn" | "danger"; children: ReactNode; icon?: ReactNode }) {
  const I = kind === "safe" ? IconShield : kind === "info" ? IconInfo : IconAlert;
  return (
    <div className={"callout " + kind}>
      {icon ?? <I />}
      <div>{children}</div>
    </div>
  );
}

const BADGE: Record<string, string> = { added: "+", modified: "~", removed: "−" };

export function ChangeList({ changes, onOpen, actions, emptyText }: {
  changes: FileChange[];
  onOpen?: (c: FileChange) => void;
  actions?: (c: FileChange) => ReactNode;
  emptyText?: string;
}) {
  const [limit, setLimit] = useState(300);
  if (!changes.length) return <div className="empty small">{emptyText ?? "No changes"}</div>;
  const groups = new Map<string, FileChange[]>();
  for (const c of changes.slice(0, limit)) {
    const k = c.folderLabel;
    if (!groups.has(k)) groups.set(k, []);
    groups.get(k)!.push(c);
  }
  return (
    <div>
      {[...groups.entries()].map(([label, items]) => (
        <div className="change-group" key={label}>
          <div className="change-group-h">{label.toUpperCase()} <span className="faint">· {items.length}</span></div>
          {items.map((c) => {
            const { dir, name } = splitPath(c.relPath);
            const size = c.change === "removed" ? c.oldSize : c.newSize;
            return (
              <div key={c.folderId + c.relPath} className={"change" + (onOpen && c.textDiffable ? " clickable" : "")} onClick={() => onOpen && c.textDiffable && onOpen(c)} title={c.relPath}>
                <span className={"badge " + c.change}>{BADGE[c.change]}</span>
                <span className="path"><span className="dir">{dir}</span>{name}</span>
                {c.textDiffable && onOpen && <span className="tag blue">View changes</span>}
                <span className="size">{bytes(size)}</span>
                {actions && <span className="actions" onClick={(e) => e.stopPropagation()}>{actions(c)}</span>}
              </div>
            );
          })}
        </div>
      ))}
      {changes.length > limit && (
        <div className="empty small">
          Showing {limit.toLocaleString()} of {changes.length.toLocaleString()} changes.{" "}
          <button className="btn sm" onClick={() => setLimit(limit + 1000)}>Show more</button>
        </div>
      )}
    </div>
  );
}

// ------------------------------------------------------------------ toasts
type Toast = { id: number; kind: "ok" | "err" | "info"; text: string; action?: { label: string; run: () => void } };
const ToastCtx = createContext<(t: Omit<Toast, "id">) => void>(() => {});
export const useToast = () => useContext(ToastCtx);

export function ToastProvider({ children }: { children: ReactNode }) {
  const [toasts, setToasts] = useState<Toast[]>([]);
  const nextId = useRef(1);
  const push = useCallback((t: Omit<Toast, "id">) => {
    const id = nextId.current++;
    setToasts((x) => [...x, { ...t, id }]);
    setTimeout(() => setToasts((x) => x.filter((y) => y.id !== id)), t.action ? 9000 : t.kind === "err" ? 8000 : 4200);
  }, []);
  return (
    <ToastCtx.Provider value={push}>
      {children}
      <div className="toasts">
        {toasts.map((t) => (
          <div key={t.id} className={"toast " + t.kind}>
            {t.kind === "ok" ? <IconCheck /> : t.kind === "err" ? <IconAlert /> : <IconInfo />}
            <div className="grow">{t.text}</div>
            {t.action && (
              <button className="btn sm" onClick={() => { t.action!.run(); setToasts((x) => x.filter((y) => y.id !== t.id)); }}>
                {t.action.label}
              </button>
            )}
          </div>
        ))}
      </div>
    </ToastCtx.Provider>
  );
}
