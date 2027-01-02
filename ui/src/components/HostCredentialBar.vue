<script setup lang="ts">
import { computed } from "vue";
import { hostCredentialsStore } from "../stores/hostCredentials.js";
import { parseSettingsRef } from "../native/settings.js";

const props = defineProps<{
  system?: string | undefined;
  busy?: boolean | undefined;
}>();

const emit = defineEmits<{
  cancel: [];
}>();

const draft = computed(() =>
  props.system ? hostCredentialsStore.forSystem(props.system) : undefined
);

const isShared = computed(
  () => !!props.system && parseSettingsRef(props.system)?.scope === "shared"
);

function toggleStored(checked: boolean): void {
  if (!draft.value) return;
  draft.value.useStored = isShared.value && checked;
  if (draft.value.useStored) {
    draft.value.password = "";
  }
}

function clear(): void {
  if (props.system) {
    hostCredentialsStore.clearSystem(props.system);
  }
}
</script>

<template>
  <div v-if="draft" class="host-cred-bar" data-host-cred-bar>
    <label class="host-cred-field">
      <span>ユーザー</span>
      <input
        v-model="draft.user"
        type="text"
        autocomplete="off"
        spellcheck="false"
        placeholder="IBM i ユーザー"
        data-host-user
      />
    </label>
    <label class="host-cred-field">
      <span>パスワード</span>
      <input
        v-model="draft.password"
        type="password"
        autocomplete="off"
        :disabled="draft.useStored"
        :placeholder="draft.useStored ? '保存済み資格情報を使用' : 'パスワード'"
        data-host-password
      />
    </label>
    <label v-if="isShared" class="host-cred-check">
      <input
        type="checkbox"
        :checked="draft.useStored"
        data-host-use-stored
        @change="toggleStored(($event.target as HTMLInputElement).checked)"
      />
      <span>保存済み資格情報を使う</span>
    </label>
    <button type="button" class="host-cred-btn" data-host-cred-clear @click="clear">
      資格情報を消去
    </button>
    <button
      v-if="busy"
      type="button"
      class="host-cred-btn host-cred-cancel"
      data-host-cancel
      @click="emit('cancel')"
    >
      中断
    </button>
  </div>
</template>

<style scoped>
.host-cred-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 12px;
  min-height: 38px;
  box-sizing: border-box;
  padding: 6px 12px;
  background: var(--surface-subtle);
  border-bottom: 1px solid var(--line);
  font-size: 12px;
  flex: none;
}
.host-cred-field {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--muted);
  font-weight: 500;
}
.host-cred-field input {
  width: 136px;
  padding: 3px 8px;
  font-size: 12px;
  background: var(--card);
}
.host-cred-check {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  color: var(--muted);
  cursor: pointer;
}
.host-cred-btn {
  padding: 3px 9px;
  font-size: 12px;
}
.host-cred-cancel {
  color: var(--danger);
  border-color: color-mix(in srgb, var(--danger) 45%, var(--line));
  background: var(--danger-soft);
}
</style>
