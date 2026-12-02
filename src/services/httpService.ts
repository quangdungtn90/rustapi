import { Channel } from "@tauri-apps/api/core";
import { invokeCommand } from "@/services/ipc";
import type {
  DownloadProgressEvent,
  DownloadResponseOutput,
  ExecuteHttpResult,
  FileMetadataOutput,
  HttpRequestInput,
  HttpTransferProgressEvent,
} from "@/types/http";

export function executeHttpRequest(
  input: HttpRequestInput,
  onProgress?: (event: HttpTransferProgressEvent) => void,
): Promise<ExecuteHttpResult> {
  const channel = new Channel<HttpTransferProgressEvent>();
  channel.onmessage = onProgress ?? (() => {});
  return invokeCommand<ExecuteHttpResult>("execute_http_request", {
    input,
    onProgress: channel,
  });
}

export function cancelHttpRequest(executionId: string): Promise<boolean> {
  return invokeCommand<boolean>("cancel_http_request", { executionId });
}

export function saveResponseBody(filePath: string, content: string): Promise<number> {
  return invokeCommand<number>("save_response_body", { filePath, content });
}

export function downloadHttpResponse(
  input: HttpRequestInput,
  filePath: string,
  onProgress?: (event: DownloadProgressEvent) => void,
): Promise<DownloadResponseOutput> {
  const channel = new Channel<DownloadProgressEvent>();
  channel.onmessage = onProgress ?? (() => {});
  return invokeCommand<DownloadResponseOutput>("download_http_response", {
    input,
    filePath,
    onProgress: channel,
  });
}

export function getFileMetadata(filePath: string): Promise<FileMetadataOutput> {
  return invokeCommand<FileMetadataOutput>("get_file_metadata", { filePath });
}
