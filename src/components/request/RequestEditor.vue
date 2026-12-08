<script setup lang="ts">
import { computed } from "vue";
import AuthEditor from "@/components/request/AuthEditor.vue";
import BodyEditor from "@/components/request/BodyEditor.vue";
import KeyValueTable from "@/components/request/KeyValueTable.vue";
import PostResponseEditor from "@/components/request/PostResponseEditor.vue";
import RequestSettingsPanel from "@/components/request/RequestSettingsPanel.vue";
import { useTabsStore, type RequestSubTab } from "@/stores/useTabsStore";

const tabsStore = useTabsStore();
const tab = computed(() => tabsStore.activeTab);

const activeParamCount = computed(
  () => tab.value.queryParams.filter((r) => r.enabled && r.key.trim() !== "").length,
);

const activeHeaderCount = computed(
  () => tab.value.headers.filter((r) => r.enabled && r.key.trim() !== "").length,
);

const hasBody = computed(() => tab.value.bodyMode !== "none");
const hasAuth = computed(() => tab.value.auth.type !== "none");
const postResponseCount = computed(
  () =>
    tab.value.postResponse.extractors.filter((e) => e.enabled).length +
    tab.value.postResponse.assertions.filter((a) => a.enabled).length,
);

function selectSubTab(next: RequestSubTab): void {
  tab.value.activeSubTab = next;
}
</script>

<template>
  <section class="request-editor">
    <div class="subtab-bar" role="tablist">
      <button
        type="button"
        role="tab"
        class="subtab-btn"
        :class="{ active: tab.activeSubTab === 'params' }"
        @click="selectSubTab('params')"
      >
        Params
        <span v-if="activeParamCount > 0" class="count-pill mono">{{ activeParamCount }}</span>
      </button>

      <button
        type="button"
        role="tab"
        class="subtab-btn"
        :class="{ active: tab.activeSubTab === 'headers' }"
        @click="selectSubTab('headers')"
      >
        Headers
        <span v-if="activeHeaderCount > 0" class="count-pill mono">{{ activeHeaderCount }}</span>
      </button>

      <button
        type="button"
        role="tab"
        class="subtab-btn"
        :class="{ active: tab.activeSubTab === 'body' }"
        @click="selectSubTab('body')"
      >
        Body
        <span v-if="hasBody" class="dot-indicator" />
      </button>

      <button
        type="button"
        role="tab"
        class="subtab-btn"
        :class="{ active: tab.activeSubTab === 'auth' }"
        @click="selectSubTab('auth')"
      >
        Auth
        <span v-if="hasAuth" class="dot-indicator" />
      </button>

      <button
        type="button"
        role="tab"
        class="subtab-btn"
        :class="{ active: tab.activeSubTab === 'postResponse' }"
        @click="selectSubTab('postResponse')"
      >
        Post-Response
        <span v-if="postResponseCount > 0" class="count-pill mono">{{ postResponseCount }}</span>
      </button>

      <button
        type="button"
        role="tab"
        class="subtab-btn"
        :class="{ active: tab.activeSubTab === 'settings' }"
        @click="selectSubTab('settings')"
      >
        Settings
      </button>
    </div>

    <div class="subtab-content">
      <KeyValueTable
        v-if="tab.activeSubTab === 'params'"
        :rows="tab.queryParams"
        key-placeholder="Parameter"
        value-placeholder="Value"
        @update:rows="tabsStore.updateQueryParams(tab.id, $event)"
      />

      <KeyValueTable
        v-else-if="tab.activeSubTab === 'headers'"
        :rows="tab.headers"
        key-placeholder="Header"
        value-placeholder="Value"
        @update:rows="tabsStore.updateHeaders(tab.id, $event)"
      />

      <BodyEditor v-else-if="tab.activeSubTab === 'body'" />

      <AuthEditor v-else-if="tab.activeSubTab === 'auth'" />

      <PostResponseEditor v-else-if="tab.activeSubTab === 'postResponse'" />

      <RequestSettingsPanel v-else />
    </div>
  </section>
</template>

<style scoped>
.request-editor {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
  overflow: hidden;
  background: var(--bg-app);
}

.subtab-bar {
  display: flex;
  align-items: center;
  gap: 2px;
  height: 34px;
  padding: 0 10px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-surface);
  flex-shrink: 0;
}

.subtab-btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 100%;
  padding: 0 10px;
  border: none;
  border-bottom: 2px solid transparent;
  background: transparent;
  color: var(--text-secondary);
  font-size: 12.5px;
  font-weight: 500;
}

.subtab-btn:hover {
  color: var(--text-primary);
}

.subtab-btn.active {
  color: var(--text-primary);
  border-bottom-color: var(--accent-primary);
}

.count-pill {
  font-size: 10.5px;
  padding: 0 5px;
  border-radius: 999px;
  background: var(--bg-active);
  color: var(--text-primary);
}

.dot-indicator {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--status-2xx);
}

.subtab-content {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.phase-notice {
  padding: 20px;
  max-width: 540px;
}

.notice-title {
  margin: 0 0 6px;
  font-weight: 600;
  color: var(--text-primary);
}

.notice-desc {
  margin: 0;
  color: var(--text-secondary);
  line-height: 1.5;
}
</style>
