import { describe, expect, it } from "vitest";
import type { Checkpoint } from "./api";
import { bytes, dayLabel, gameTile, groupByDay, plural, relativeTime, splitPath } from "./format";

const cp = (id: number, createdAt: number): Checkpoint => ({
  id, profileId: 1, parentId: null, name: `cp${id}`, description: "", kind: "manual", status: "unmarked",
  createdAt, fileCount: 0, totalSize: 0, added: 0, modified: 0, removed: 0,
});

describe("bytes", () => {
  it("formats decimal units", () => {
    expect(bytes(0)).toBe("0 B");
    expect(bytes(999)).toBe("999 B");
    expect(bytes(1500)).toBe("1.5 KB");
    expect(bytes(2_000_000)).toBe("2 MB");
    expect(bytes(12_345_678_901)).toBe("12.3 GB");
    expect(bytes(null)).toBe("—");
  });
});

describe("relativeTime", () => {
  const now = new Date(2026, 5, 15, 12, 0, 0).getTime();
  it("uses friendly phrases", () => {
    expect(relativeTime(now - 10_000, now)).toBe("just now");
    expect(relativeTime(now - 5 * 60_000, now)).toBe("5 min ago");
    expect(relativeTime(now - 3 * 3600_000, now)).toBe("3 hours ago");
    expect(relativeTime(now - 26 * 3600_000, now)).toBe("1 day ago");
  });
});

describe("groupByDay", () => {
  it("groups newest-first checkpoints into Today / Yesterday / dates", () => {
    const now = new Date(2026, 5, 15, 18, 0).getTime();
    const groups = groupByDay([cp(3, now - 3600_000), cp(2, now - 2 * 3600_000), cp(1, now - 30 * 3600_000)], now);
    expect(groups.map((g) => g.label)).toEqual(["Today", "Yesterday"]);
    expect(groups[0].items.map((c) => c.id)).toEqual([3, 2]);
    expect(dayLabel(now - 5 * 86_400_000, now)).not.toBe("Yesterday");
  });
});

describe("helpers", () => {
  it("plural", () => {
    expect(plural(1, "file")).toBe("1 file");
    expect(plural(3, "file")).toBe("3 files");
  });
  it("splitPath", () => {
    expect(splitPath("Data/Textures/rock.dds")).toEqual({ dir: "Data/Textures/", name: "rock.dds" });
    expect(splitPath("plugins.txt")).toEqual({ dir: "", name: "plugins.txt" });
  });
  it("gameTile initials skip filler words", () => {
    expect(gameTile("The Elder Scrolls V: Skyrim").initials).toBe("ES");
    expect(gameTile("RimWorld").initials).toBe("RI");
    expect(gameTile("RimWorld").from).toBe(gameTile("RimWorld").from);
  });
});
