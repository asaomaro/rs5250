/**
 * In-memory-only host credentials store per system reference.
 * Never persists passwords to `localStorage` or `sessionStorage`.
 * Clears all credentials, aborts all in-flight host requests, and closes open host pane tabs
 * synchronously whenever `authStore.identity` changes (logout or user switch).
 */
import { reactive, watch } from "vue";
import { authStore } from "./auth.js";
import { workspaceStore } from "./workspace.js";
import {
  buildHostCredentials,
  parseHostTarget,
  type HostCredentialsInput
} from "../native/host-api.js";

export interface HostCredentialDraft {
  user: string;
  password: string;
  useStored: boolean;
}

const HOST_TAB_PREFIXES = ["list:", "sql:", "ifs:", "spool:", "cmd:", "plan:", "transfer:", "msg:", "dtaq:", "pgm:", "pcml:"] as const;

const entries = reactive<Record<string, HostCredentialDraft>>({});
const inflight = new Set<AbortController>();

function blank(): HostCredentialDraft {
  return { user: "", password: "", useStored: false };
}

export const hostCredentialsStore = {
  /** Return the reactive in-memory draft for a system ref (creates an empty one if absent). */
  forSystem(systemRef: string): HostCredentialDraft {
    if (!entries[systemRef]) {
      entries[systemRef] = blank();
    }
    return entries[systemRef]!;
  },

  /** Check whether a system ref has enough credentials to attempt a host call. */
  isReady(systemRef: string | undefined): boolean {
    if (!systemRef) return false;
    const entry = entries[systemRef];
    if (!entry) return false;
    if (!entry.user.trim()) return false;
    return entry.useStored || entry.password.length > 0;
  },

  /** Validate and build the Rust `/api/host/*` credentials payload for `systemRef`. */
  requireFor(systemRef: string): HostCredentialsInput {
    const target = parseHostTarget(systemRef);
    const entry = entries[systemRef] ?? blank();
    return buildHostCredentials(target.selection.scope, entry);
  },

  /** Clear credentials for one system ref. */
  clearSystem(systemRef: string): void {
    const entry = entries[systemRef];
    if (entry) {
      entry.user = "";
      entry.password = "";
      entry.useStored = false;
      delete entries[systemRef];
    }
  },

  /** Clear all in-memory host credentials across all systems. */
  clearAll(): void {
    for (const key of Object.keys(entries)) {
      const entry = entries[key];
      if (entry) {
        entry.user = "";
        entry.password = "";
        entry.useStored = false;
      }
      delete entries[key];
    }
  },

  /** Register an in-flight `/api/host/*` AbortController so logout aborts it immediately. */
  trackAbort(controller: AbortController): void {
    inflight.add(controller);
  },

  untrackAbort(controller: AbortController): void {
    inflight.delete(controller);
  },

  /** Abort all in-flight host requests. */
  abortAll(): void {
    const active = Array.from(inflight);
    inflight.clear();
    for (const controller of active) {
      controller.abort();
    }
  }
};

function closeHostTabs(): void {
  const tabs = workspaceStore.groups().flatMap((g) => [...g.tabs]);
  for (const tab of tabs) {
    if (HOST_TAB_PREFIXES.some((prefix) => tab.startsWith(prefix))) {
      workspaceStore.closeSession(tab);
    }
  }
}

// Synchronously retire credentials, abort in-flight host calls, and unmount host panes on auth change.
watch(
  () => authStore.identity,
  () => {
    hostCredentialsStore.abortAll();
    hostCredentialsStore.clearAll();
    closeHostTabs();
  },
  { flush: "sync" }
);
