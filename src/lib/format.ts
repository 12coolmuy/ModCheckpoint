import type { Checkpoint, CheckpointKind, Stability } from "./api";

export function bytes(n: number | null | undefined): string {
  if (n == null || !isFinite(n)) return "—";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let v = Math.abs(n);
  let i = 0;
  while (v >= 1000 && i < units.length - 1) {
    v /= 1000;
    i++;
  }
  const s = i === 0 ? String(Math.round(v)) : v >= 100 ? v.toFixed(0) : v >= 10 ? v.toFixed(1) : v.toFixed(2);
  return `${n < 0 ? "-" : ""}${s.replace(/\.0+$|(\.\d*[1-9])0+$/, "$1")} ${units[i]}`;
}

export function relativeTime(ms: number, now = Date.now()): string {
  const s = Math.round((now - ms) / 1000);
  if (s < 45) return "just now";
  const m = Math.round(s / 60);
  if (m < 60) return `${m} min ago`;
  const h = Math.round(m / 60);
  if (h < 24) return `${h} hour${h === 1 ? "" : "s"} ago`;
  const d = Math.round(h / 24);
  if (d < 7) return `${d} day${d === 1 ? "" : "s"} ago`;
  return new Date(ms).toLocaleDateString(undefined, { month: "short", day: "numeric", year: d > 300 ? "numeric" : undefined });
}

export function clock(ms: number): string {
  return new Date(ms).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" });
}

export function fullDate(ms: number): string {
  return new Date(ms).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
}

function dayKey(ms: number): string {
  const d = new Date(ms);
  return `${d.getFullYear()}-${d.getMonth()}-${d.getDate()}`;
}

export function dayLabel(ms: number, now = Date.now()): string {
  if (dayKey(ms) === dayKey(now)) return "Today";
  if (dayKey(ms) === dayKey(now - 86_400_000)) return "Yesterday";
  return new Date(ms).toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric" });
}

/** Group checkpoints (newest first) into day sections for the timeline. */
export function groupByDay(cps: Checkpoint[], now = Date.now()): { label: string; items: Checkpoint[] }[] {
  const out: { key: string; label: string; items: Checkpoint[] }[] = [];
  for (const c of cps) {
    const key = dayKey(c.createdAt);
    let g = out.find((x) => x.key === key);
    if (!g) {
      g = { key, label: dayLabel(c.createdAt, now), items: [] };
      out.push(g);
    }
    g.items.push(c);
  }
  return out.map(({ label, items }) => ({ label, items }));
}

export const KIND_LABEL: Record<CheckpointKind, string> = {
  manual: "Saved by you",
  safety: "Safety checkpoint",
  launch: "Before launch",
  profileSwitch: "Profile switch",
  import: "Imported",
};

export const STATUS_LABEL: Record<Stability, string> = {
  unmarked: "Not rated",
  stable: "Stable",
  experimental: "Experimental",
  broken: "Broken",
};

export function plural(n: number, word: string, pluralWord = word + "s"): string {
  return `${n.toLocaleString()} ${n === 1 ? word : pluralWord}`;
}

export function splitPath(rel: string): { dir: string; name: string } {
  const i = rel.lastIndexOf("/");
  return i < 0 ? { dir: "", name: rel } : { dir: rel.slice(0, i + 1), name: rel.slice(i + 1) };
}

/** Initials + deterministic gradient for game tiles (we never ship or fetch game artwork). */
export function gameTile(name: string): { initials: string; from: string; to: string } {
  const words = name.replace(/[^\p{L}\p{N} ]/gu, " ").split(/\s+/).filter((w) => w && !/^(the|of|and|a)$/i.test(w));
  const initials = (words.length >= 2 ? words[0][0] + words[1][0] : (words[0] ?? "?").slice(0, 2)).toUpperCase();
  let h = 0;
  for (const ch of name) h = (h * 31 + ch.codePointAt(0)!) >>> 0;
  const hue = h % 360;
  return { initials, from: `hsl(${hue} 70% 45%)`, to: `hsl(${(hue + 50) % 360} 70% 28%)` };
}
