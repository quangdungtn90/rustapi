import { invokeCommand } from "@/services/ipc";
import type {
  EnvironmentDetail,
  EnvironmentSummary,
  UpsertVariableInput,
} from "@/types/environment";

export function listEnvironments(): Promise<EnvironmentSummary[]> {
  return invokeCommand<EnvironmentSummary[]>("list_environments");
}

export function getEnvironment(id: string): Promise<EnvironmentDetail> {
  return invokeCommand<EnvironmentDetail>("get_environment", { id });
}

export function createEnvironment(name: string): Promise<EnvironmentDetail> {
  return invokeCommand<EnvironmentDetail>("create_environment", { input: { name } });
}

export function renameEnvironment(id: string, name: string): Promise<EnvironmentDetail> {
  return invokeCommand<EnvironmentDetail>("rename_environment", { input: { id, name } });
}

export function deleteEnvironment(id: string): Promise<boolean> {
  return invokeCommand<boolean>("delete_environment", { id });
}

export function setActiveEnvironment(id: string | null): Promise<string | null> {
  return invokeCommand<string | null>("set_active_environment", { id });
}

export function saveEnvironmentVariables(
  environmentId: string,
  variables: UpsertVariableInput[],
): Promise<EnvironmentDetail> {
  return invokeCommand<EnvironmentDetail>("save_environment_variables", {
    input: { environmentId, variables },
  });
}

export function revealEnvironmentSecret(variableId: string): Promise<string> {
  return invokeCommand<string>("reveal_environment_secret", { variableId });
}
