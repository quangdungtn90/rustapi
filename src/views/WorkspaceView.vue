<script setup lang="ts">
import { ref } from "vue";
import SplitPane from "@/components/layout/SplitPane.vue";
import RequestBar from "@/components/request/RequestBar.vue";
import RequestEditor from "@/components/request/RequestEditor.vue";
import ResponsePanel from "@/components/response/ResponsePanel.vue";
import { useSettingsStore } from "@/stores/useSettingsStore";

const settingsStore = useSettingsStore();
const requestBarRef = ref<InstanceType<typeof RequestBar> | null>(null);

function focusUrl(): void {
  requestBarRef.value?.focusUrl();
}

defineExpose({ focusUrl });
</script>

<template>
  <div class="workspace-view">
    <RequestBar ref="requestBarRef" />

    <SplitPane :orientation="settingsStore.settings.splitOrientation">
      <template #first>
        <RequestEditor />
      </template>

      <template #second>
        <ResponsePanel />
      </template>
    </SplitPane>
  </div>
</template>

<style scoped>
.workspace-view {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
}
</style>
