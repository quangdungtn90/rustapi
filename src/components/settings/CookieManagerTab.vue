<script setup lang="ts">
import { onMounted, ref } from "vue";
import { Cookie, Plus, RefreshCw, Search, Trash2 } from "@lucide/vue";
import AppCheckbox from "@/components/common/AppCheckbox.vue";
import { toast } from "@/composables/useToast";
import {
  clearCookies,
  deleteCookie,
  listCookies,
  upsertCookie,
} from "@/services/cookieService";
import { isTauriRuntime } from "@/services/ipc";
import type { StoredCookie } from "@/types/cookie";

const cookies = ref<StoredCookie[]>([]);
const search = ref("");
const loading = ref(false);
const adding = ref(false);

const newDomain = ref("");
const newPath = ref("/");
const newName = ref("");
const newValue = ref("");
const newSecure = ref(false);
const newHttpOnly = ref(false);

async function load(): Promise<void> {
  if (!isTauriRuntime()) return;
  loading.value = true;
  try {
    cookies.value = await listCookies(search.value.trim() || undefined);
  } catch (err) {
    toast.error("Failed to load cookies", err instanceof Error ? err.message : String(err));
  } finally {
    loading.value = false;
  }
}

async function handleAdd(): Promise<void> {
  if (!newDomain.value.trim() || !newName.value.trim()) {
    toast.error("Domain and cookie name are required");
    return;
  }
  try {
    await upsertCookie({
      domain: newDomain.value.trim(),
      path: newPath.value.trim() || "/",
      name: newName.value.trim(),
      value: newValue.value,
      secure: newSecure.value,
      httpOnly: newHttpOnly.value,
    });
    newName.value = "";
    newValue.value = "";
    adding.value = false;
    toast.success("Cookie saved");
    await load();
  } catch (err) {
    toast.error("Failed to save cookie", err instanceof Error ? err.message : String(err));
  }
}

async function handleDelete(id: string): Promise<void> {
  try {
    await deleteCookie(id);
    cookies.value = cookies.value.filter((c) => c.id !== id);
  } catch (err) {
    toast.error("Failed to delete cookie", err instanceof Error ? err.message : String(err));
  }
}

async function handleClearAll(): Promise<void> {
  try {
    const count = await clearCookies();
    cookies.value = [];
    toast.info(`Cleared ${count} cookie(s)`);
  } catch (err) {
    toast.error("Failed to clear cookies", err instanceof Error ? err.message : String(err));
  }
}

onMounted(() => {
  void load();
});
</script>

<template>
  <div class="cookie-tab">
    <div class="cookie-toolbar">
      <div class="search-wrap">
        <Search :size="13" class="search-ico" />
        <input
          v-model="search"
          type="text"
          class="search-input"
          placeholder="Filter by domain or cookie name..."
          spellcheck="false"
          @input="void load()"
        />
      </div>

      <button type="button" class="btn btn-sm" @click="adding = !adding">
        <Plus :size="12" />
        <span>Add Cookie</span>
      </button>

      <button type="button" class="btn btn-sm" :disabled="loading" @click="void load()">
        <RefreshCw :size="12" />
      </button>

      <button
        v-if="cookies.length > 0"
        type="button"
        class="btn btn-sm btn-danger-ghost"
        @click="handleClearAll"
      >
        <Trash2 :size="12" />
        <span>Clear All</span>
      </button>
    </div>

    <div v-if="adding" class="add-form">
      <div class="add-grid">
        <input v-model="newDomain" type="text" class="input mono" placeholder="Domain (e.g. api.example.com)" />
        <input v-model="newPath" type="text" class="input mono" placeholder="Path (/)" />
        <input v-model="newName" type="text" class="input mono" placeholder="Name (e.g. session_id)" />
        <input v-model="newValue" type="text" class="input mono" placeholder="Value" />
      </div>
      <div class="add-footer">
        <label class="flag-check">
          <AppCheckbox v-model="newSecure" aria-label="Secure cookie" />
          <span>Secure (HTTPS only)</span>
        </label>
        <label class="flag-check">
          <AppCheckbox v-model="newHttpOnly" aria-label="HttpOnly cookie" />
          <span>HttpOnly</span>
        </label>
        <div class="add-actions">
          <button type="button" class="btn btn-sm" @click="adding = false">Cancel</button>
          <button type="button" class="btn btn-sm btn-primary" @click="handleAdd">Save Cookie</button>
        </div>
      </div>
    </div>

    <div v-if="cookies.length === 0" class="empty-cookies">
      <Cookie :size="20" class="empty-ico" />
      <div>No cookies stored in the jar yet.</div>
      <div class="empty-sub">
        Cookies from <code>Set-Cookie</code> response headers are captured automatically per domain.
      </div>
    </div>

    <div v-else class="cookie-list">
      <div v-for="c in cookies" :key="c.id" class="cookie-row">
        <div class="cookie-main">
          <div class="cookie-top mono">
            <span class="c-name">{{ c.name }}</span>
            <span class="c-domain">{{ c.domain }}{{ c.path }}</span>
            <span v-if="c.secure" class="c-flag">Secure</span>
            <span v-if="c.httpOnly" class="c-flag">HttpOnly</span>
            <span v-if="c.sameSite" class="c-flag">{{ c.sameSite }}</span>
          </div>
          <div class="cookie-val mono truncate" :title="c.value">{{ c.value }}</div>
        </div>
        <button
          type="button"
          class="del-btn"
          title="Delete cookie"
          @click="handleDelete(c.id)"
        >
          <Trash2 :size="13" />
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.cookie-tab {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.cookie-toolbar {
  display: flex;
  align-items: center;
  gap: 6px;
}

.search-wrap {
  flex: 1;
  display: flex;
  align-items: center;
  gap: 6px;
  height: 28px;
  padding: 0 8px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-default);
  background: var(--bg-input);
}

.search-ico {
  color: var(--text-muted);
  flex-shrink: 0;
}

.search-input {
  flex: 1;
  min-width: 0;
  border: none;
  outline: none;
  background: transparent;
  color: var(--text-primary);
  font-size: 12px;
}

.add-form {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px;
  border: 1px solid var(--border-default);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
}

.add-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 6px;
}

.add-footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
}

.flag-check {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 11.5px;
  color: var(--text-secondary);
}

.add-actions {
  display: flex;
  gap: 6px;
  margin-left: auto;
}

.empty-cookies {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
  padding: 28px 16px;
  color: var(--text-secondary);
  font-size: 12.5px;
  text-align: center;
}

.empty-ico {
  color: var(--text-muted);
}

.empty-sub {
  font-size: 11.5px;
  color: var(--text-muted);
}

.cookie-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
  max-height: 360px;
  overflow: auto;
}

.cookie-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 7px 9px;
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm);
  background: var(--bg-surface);
}

.cookie-main {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
  flex: 1;
}

.cookie-top {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  font-size: 12px;
}

.c-name {
  font-weight: 600;
  color: var(--text-primary);
}

.c-domain {
  color: var(--accent-primary);
  font-size: 11.5px;
}

.c-flag {
  padding: 1px 5px;
  border-radius: 3px;
  font-size: 10px;
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  color: var(--text-muted);
}

.cookie-val {
  font-size: 11.5px;
  color: var(--text-secondary);
}

.del-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 26px;
  height: 26px;
  border: none;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  cursor: pointer;
  flex-shrink: 0;
}

.del-btn:hover {
  background: var(--danger-bg);
  color: var(--danger-text);
}

.btn-sm {
  height: 28px;
  padding: 0 9px;
  font-size: 11.5px;
}

.btn-danger-ghost {
  color: var(--danger-text);
}
</style>
