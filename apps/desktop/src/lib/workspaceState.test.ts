import { describe, expect, it } from "vitest";
import { type WorkspaceState, loadState, saveState } from "./workspaceState";

class MemoryStorage {
  data = new Map<string, string>();
  getItem(k: string) {
    return this.data.get(k) ?? null;
  }
  setItem(k: string, v: string) {
    this.data.set(k, v);
  }
  removeItem(k: string) {
    this.data.delete(k);
  }
  get length() {
    return this.data.size;
  }
  key(i: number) {
    return [...this.data.keys()][i] ?? null;
  }
}

const state: WorkspaceState = {
  tab: "files",
  filePath: "src/a.rs",
  blockId: "b2",
  aside: "drafts",
  scrollTop: 420,
  selection: { path: "src/a.rs", side: "RIGHT", startLine: 3, endLine: 5 },
  savedAt: 1,
};

describe("workspaceState", () => {
  it("guarda y recupera por snapshot", () => {
    const s = new MemoryStorage();
    saveState(s, "snap1", state);
    expect(loadState(s, "snap1")).toEqual(state);
    expect(loadState(s, "snap2")).toBeNull();
  });

  it("ignora datos corruptos o de otra forma", () => {
    const s = new MemoryStorage();
    s.setItem("reviewlens:workspace:x", "{no json");
    expect(loadState(s, "x")).toBeNull();
    s.setItem("reviewlens:workspace:y", JSON.stringify({ tab: "otro" }));
    expect(loadState(s, "y")).toBeNull();
  });

  it("conserva solo los 50 mas recientes", () => {
    const s = new MemoryStorage();
    for (let i = 0; i < 55; i++) saveState(s, `snap${i}`, { ...state, savedAt: i });
    expect(s.length).toBe(50);
    expect(loadState(s, "snap0")).toBeNull();
    expect(loadState(s, "snap54")).not.toBeNull();
  });
});
