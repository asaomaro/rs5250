import { describe, expect, test, beforeEach } from "bun:test";
import { authStore } from "../src/stores/auth.js";
import { macrosStore } from "../src/stores/macros.js";
import { keybindingsStore, isMacroBinding, macroIdOf } from "../src/stores/keybindings.js";
import { sessionsStore } from "../src/stores/sessions.js";
import { play, screenMatches } from "../src/macro-engine.js";
import { sendKeyWithFields } from "../src/session-controller.js";
import type { ScreenSnapshot } from "@ts5250/tn5250";
import type { PublicMacro } from "@ts5250/server";

function makeSnapshot(rows = 24, cols = 80, fieldLen = 6): ScreenSnapshot {
  return {
    rows,
    cols,
    cells: [],
    fields: [
      {
        index: 0,
        row: 4,
        col: 10,
        length: fieldLen,
        protected: false,
        hidden: false,
        numeric: false,
        mdt: false,
        value: "",
      } as ScreenSnapshot["fields"][number],
    ],
    cursor: { row: 4, col: 10 },
    keyboardLocked: false,
    messageWaiting: false,
    insertMode: false,
  } as unknown as ScreenSnapshot;
}

describe("native customization stores and macro safety", () => {
  beforeEach(() => {
    authStore.loaded = true;
    authStore.enabled = true;
    authStore.user = { username: "alice", role: "user" };
    macrosStore.clear();
  });

  test("macrosStore clears synchronously on authStore.identity change", () => {
    const sample: PublicMacro = {
      id: "m-0123456789abcdef",
      name: "AliceMacro",
      hasSecret: true,
      createdAt: 1,
      updatedAt: 1,
      steps: [],
    };
    macrosStore.macros = [sample];
    macrosStore.canStoreSecrets = true;
    macrosStore.loaded = true;

    // Logout / switch user must synchronously wipe macros
    authStore.user = undefined;
    expect(macrosStore.macros).toEqual([]);
    expect(macrosStore.canStoreSecrets).toBe(false);
    expect(macrosStore.loaded).toBe(false);
  });

  test("keybindingsStore assigns, resolves, and removes macro:<id> bindings", () => {
    keybindingsStore.reset();
    keybindingsStore.set("ctrl+shift+m", "macro:m-0123456789abcdef");
    const resolved = keybindingsStore.resolve({
      key: "M",
      ctrlKey: true,
      shiftKey: true,
      altKey: false,
    });
    expect(resolved).toBe("macro:m-0123456789abcdef");
    expect(resolved !== undefined && isMacroBinding(resolved)).toBe(true);
    expect(resolved ? macroIdOf(resolved) : "").toBe("m-0123456789abcdef");

    keybindingsStore.remove("ctrl+shift+m");
    expect(
      keybindingsStore.resolve({ key: "M", ctrlKey: true, shiftKey: true, altKey: false })
    ).toBeUndefined();
  });

  test("macro playback rejects readOnly sessions and screen mismatches", async () => {
    const macro: PublicMacro = {
      id: "m-fedcba9876543210",
      name: "TestMacro",
      hasSecret: false,
      createdAt: 1,
      updatedAt: 1,
      steps: [
        {
          screen: {
            rows: 24,
            cols: 80,
            targets: [{ field: 0, row: 4, col: 10, len: 6 }],
          },
          fields: [{ field: 0, value: "USER01" }],
          key: "Enter",
          cursor: { row: 4, col: 10 },
        },
      ],
    };
    macrosStore.macros = [macro];
    macrosStore.loaded = true;

    // screenMatches rejects changed field length
    expect(screenMatches(makeSnapshot(24, 80, 6), macro.steps[0]!)).toBe(true);
    expect(screenMatches(makeSnapshot(24, 80, 10), macro.steps[0]!)).toBe(false);

    // readOnly session is rejected by both play() and sendKeyWithFields()
    const sid = "s-readonly-test";
    sessionsStore.byId.set(sid, {
      sessionId: sid,
      connected: true,
      busy: false,
      loading: false,
      readOnly: true,
      cursor: { row: 4, col: 10 },
      edits: new Map(),
      snapshot: makeSnapshot(24, 80, 6),
      client: { kind: "disconnected" },
    } as never);

    play(sid, macro.id);
    expect(sessionsStore.get(sid)?.macro?.stopReason).toBe("readonly");

    sendKeyWithFields(sid, "Enter", { row: 4, col: 10 }, [{ field: 0, value: "USER01" }]);
    expect(sessionsStore.get(sid)?.macro?.stopReason).toBe("readonly");

    // Mismatched screen stops playback with stopReason = "mismatch"
    const s = sessionsStore.get(sid)!;
    s.readOnly = false;
    s.macro = undefined;
    s.snapshot = makeSnapshot(24, 80, 10);
    play(sid, macro.id);
    await new Promise((r) => setTimeout(r, 40));
    expect(sessionsStore.get(sid)?.macro?.stopReason).toBe("mismatch");

    sessionsStore.byId.delete(sid);
  });
});
