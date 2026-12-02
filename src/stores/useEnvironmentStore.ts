import { defineStore } from "pinia";
import { computed, ref } from "vue";
import {
  createEnvironment as createEnvironmentApi,
  deleteEnvironment as deleteEnvironmentApi,
  getEnvironment,
  listEnvironments,
  renameEnvironment as renameEnvironmentApi,
  revealEnvironmentSecret,
  saveEnvironmentVariables,
  setActiveEnvironment as setActiveEnvironmentApi,
} from "@/services/environmentService";
import type {
  EnvironmentDetail,
  EnvironmentSummary,
  UpsertVariableInput,
} from "@/types/environment";

export const useEnvironmentStore = defineStore("environments", () => {
  const environments = ref<EnvironmentSummary[]>([]);
  const selectedId = ref<string | null>(null);
  const selectedDetail = ref<EnvironmentDetail | null>(null);
  const loading = ref(false);
  const saving = ref(false);
  const error = ref<string | null>(null);

  const activeEnvironment = computed<EnvironmentSummary | null>(
    () => environments.value.find((e) => e.isActive) ?? null,
  );

  const activeEnvironmentId = computed<string | null>(
    () => activeEnvironment.value?.id ?? null,
  );

  async function load(): Promise<void> {
    loading.value = true;
    error.value = null;
    try {
      const list = await listEnvironments();
      environments.value = list;

      // Keep selection if still present; otherwise select active env or first env
      if (selectedId.value && !list.some((e) => e.id === selectedId.value)) {
        selectedId.value = null;
        selectedDetail.value = null;
      }

      if (!selectedId.value && list.length > 0) {
        const preferred = list.find((e) => e.isActive) ?? list[0]!;
        await selectEnvironment(preferred.id);
      } else if (selectedId.value) {
        await selectEnvironment(selectedId.value);
      }
    } catch (err) {
      error.value = err instanceof Error ? err.message : String(err);
    } finally {
      loading.value = false;
    }
  }

  async function selectEnvironment(id: string): Promise<void> {
    selectedId.value = id;
    error.value = null;
    try {
      selectedDetail.value = await getEnvironment(id);
    } catch (err) {
      error.value = err instanceof Error ? err.message : String(err);
    }
  }

  async function createEnvironment(name: string): Promise<EnvironmentDetail> {
    error.value = null;
    const created = await createEnvironmentApi(name);
    environments.value = await listEnvironments();
    selectedId.value = created.id;
    selectedDetail.value = created;
    return created;
  }

  async function renameEnvironment(id: string, name: string): Promise<void> {
    error.value = null;
    const updated = await renameEnvironmentApi(id, name);
    environments.value = await listEnvironments();
    if (selectedId.value === id) {
      selectedDetail.value = updated;
    }
  }

  async function deleteEnvironment(id: string): Promise<void> {
    error.value = null;
    await deleteEnvironmentApi(id);
    if (selectedId.value === id) {
      selectedId.value = null;
      selectedDetail.value = null;
    }
    await load();
  }

  async function setActiveEnvironment(id: string | null): Promise<void> {
    error.value = null;
    await setActiveEnvironmentApi(id);
    environments.value = environments.value.map((env) => ({
      ...env,
      isActive: env.id === id,
    }));
    if (selectedDetail.value) {
      selectedDetail.value = {
        ...selectedDetail.value,
        isActive: selectedDetail.value.id === id,
      };
    }
  }

  async function saveVariables(
    environmentId: string,
    variables: UpsertVariableInput[],
  ): Promise<EnvironmentDetail> {
    saving.value = true;
    error.value = null;
    try {
      const updated = await saveEnvironmentVariables(environmentId, variables);
      selectedDetail.value = updated;
      environments.value = await listEnvironments();
      return updated;
    } catch (err) {
      error.value = err instanceof Error ? err.message : String(err);
      throw err;
    } finally {
      saving.value = false;
    }
  }

  async function revealSecret(variableId: string): Promise<string> {
    return revealEnvironmentSecret(variableId);
  }

  return {
    environments,
    selectedId,
    selectedDetail,
    activeEnvironment,
    activeEnvironmentId,
    loading,
    saving,
    error,
    load,
    selectEnvironment,
    createEnvironment,
    renameEnvironment,
    deleteEnvironment,
    setActiveEnvironment,
    saveVariables,
    revealSecret,
  };
});
