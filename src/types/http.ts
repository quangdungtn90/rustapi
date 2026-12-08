import type { HistorySummary } from "@/types/history";

export type HttpMethod =
  | "GET"
  | "POST"
  | "PUT"
  | "PATCH"
  | "DELETE"
  | "HEAD"
  | "OPTIONS";

export const HTTP_METHODS: readonly HttpMethod[] = [
  "GET",
  "POST",
  "PUT",
  "PATCH",
  "DELETE",
  "HEAD",
  "OPTIONS",
] as const;

export interface KeyValueItem {
  key: string;
  value: string;
  enabled: boolean;
}

export type ApiKeyLocation = "header" | "query";

export type AuthConfig =
  | { type: "none" }
  | { type: "inherit" }
  | { type: "bearer"; token: string }
  | { type: "basic"; username: string; password: string }
  | { type: "apiKey"; key: string; value: string; addTo: ApiKeyLocation }
  | { type: "customHeaders"; headers: KeyValueItem[] };

export type FormDataItem =
  | {
      kind: "text";
      key: string;
      value: string;
      enabled: boolean;
    }
  | {
      kind: "file";
      key: string;
      filePath: string;
      enabled: boolean;
    };

export type RequestBody =
  | { type: "none" }
  | { type: "json"; content: string }
  | { type: "text"; content: string; contentType?: string | null }
  | { type: "urlEncoded"; items: KeyValueItem[] }
  | { type: "formData"; items: FormDataItem[] }
  | { type: "binary"; filePath: string; contentType?: string | null }
  | { type: "graphql"; query: string; variables: string };

export type ProxyMode = "inherit" | "direct" | "profile" | "custom";

export interface RequestSettings {
  timeoutMs?: number | null;
  followRedirects: boolean;
  maxRedirects?: number | null;
  verifyTls?: boolean | null;
  maxPreviewBytes?: number | null;
  proxyMode?: ProxyMode;
  proxyProfileId?: string | null;
  proxyUrl?: string | null;
  useCookieJar?: boolean;
}

export type ExtractorSource = "jsonPath" | "header" | "cookie";

export interface ResponseExtractor {
  id: string;
  enabled: boolean;
  source: ExtractorSource;
  expression: string;
  targetVariable: string;
  isSecret: boolean;
}

export type AssertionTarget = "status" | "latencyMs" | "jsonPath" | "header" | "body";

export type AssertionOperator =
  | "eq"
  | "neq"
  | "contains"
  | "notContains"
  | "lt"
  | "lte"
  | "gt"
  | "gte"
  | "exists";

export interface ResponseAssertion {
  id: string;
  enabled: boolean;
  target: AssertionTarget;
  expression: string;
  operator: AssertionOperator;
  expected: string;
}

export interface PostResponseConfig {
  extractors: ResponseExtractor[];
  assertions: ResponseAssertion[];
}

export interface ExtractedVariableResult {
  extractorId: string;
  variableName: string;
  source: ExtractorSource;
  expression: string;
  isSecret: boolean;
  valuePreview: string;
  updatedEnvName: string | null;
  success: boolean;
  message: string | null;
}

export interface AssertionResult {
  assertionId: string;
  passed: boolean;
  target: AssertionTarget;
  expression: string;
  operator: AssertionOperator;
  expected: string;
  actual: string | null;
  message: string;
}

export interface HttpRequestInput {
  executionId?: string | null;
  requestId?: string | null;
  method: HttpMethod;
  url: string;
  queryParams: KeyValueItem[];
  headers: KeyValueItem[];
  auth?: AuthConfig;
  body: RequestBody;
  settings: RequestSettings;
  postResponse?: PostResponseConfig;
}

export interface ResponseHeader {
  key: string;
  value: string;
}

export interface ResponseCookie {
  name: string;
  value: string;
  domain: string | null;
  path: string | null;
  expires: string | null;
  maxAge: number | null;
  httpOnly: boolean;
  secure: boolean;
  sameSite: string | null;
}

export type ResponseBodyKind = "json" | "html" | "xml" | "text" | "binary" | "empty";

export interface HttpResponseOutput {
  executionId: string;
  statusCode: number;
  statusText: string;
  httpVersion: string;
  finalUrl: string;
  redirectChain: string[];
  headers: ResponseHeader[];
  cookies: ResponseCookie[];
  body: string;
  binaryPreviewDataUrl: string | null;
  bodyKind: ResponseBodyKind;
  contentType: string | null;
  suggestedFilename?: string | null;
  sizeBytes: number;
  previewBytes: number;
  isTruncated: boolean;
  isBinary: boolean;
  isInsecureHttp: boolean;
  securityWarning: string | null;
  ttfbMs: number;
  totalMs: number;
}

export interface ExecuteHttpResult {
  response: HttpResponseOutput;
  historyEntry: HistorySummary | null;
  unresolvedVariables?: string[];
  extractedVariables?: ExtractedVariableResult[];
  assertionResults?: AssertionResult[];
}

export interface DownloadResponseOutput {
  filePath: string;
  statusCode: number;
  bytesWritten: number;
  totalMs: number;
}

export interface FileMetadataOutput {
  filePath: string;
  fileName: string;
  sizeBytes: number;
}

export type HttpTransferProgressEvent =
  | {
      type: "connecting";
      executionId: string;
    }
  | {
      type: "uploadingBody";
      executionId: string;
      bytesSent: number;
      totalBytes: number | null;
    }
  | {
      type: "headersReceived";
      executionId: string;
      statusCode: number;
      ttfbMs: number;
      contentLength: number | null;
    }
  | {
      type: "receivingBody";
      executionId: string;
      bytesReceived: number;
      totalBytes: number | null;
      previewCapBytes: number;
    };

export type DownloadProgressEvent =
  | {
      type: "started";
      executionId: string;
      statusCode: number;
      totalBytes: number | null;
      contentType: string | null;
    }
  | {
      type: "progress";
      executionId: string;
      bytesReceived: number;
      totalBytes: number | null;
      bytesPerSec: number;
      elapsedMs: number;
    }
  | {
      type: "completed";
      executionId: string;
      filePath: string;
      statusCode: number;
      bytesWritten: number;
      totalMs: number;
    }
  | {
      type: "cancelled";
      executionId: string;
      bytesWritten: number;
    }
  | {
      type: "failed";
      executionId: string;
      code: string;
      message: string;
    };

export type SseStreamEvent =
  | {
      type: "started";
      executionId: string;
      statusCode: number;
      contentType: string | null;
    }
  | {
      type: "event";
      executionId: string;
      index: number;
      eventType: string;
      id: string | null;
      data: string;
      elapsedMs: number;
    }
  | {
      type: "completed";
      executionId: string;
      statusCode: number;
      eventCount: number;
      bytesReceived: number;
      totalMs: number;
    }
  | {
      type: "cancelled";
      executionId: string;
      eventCount: number;
      bytesReceived: number;
    }
  | {
      type: "failed";
      executionId: string;
      code: string;
      message: string;
    };

export interface SseStreamSummary {
  executionId: string;
  statusCode: number;
  eventCount: number;
  bytesReceived: number;
  totalMs: number;
}

export interface SseLogItem {
  index: number;
  eventType: string;
  id: string | null;
  data: string;
  elapsedMs: number;
}
