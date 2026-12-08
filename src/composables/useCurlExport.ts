import type {
  AuthConfig,
  HttpMethod,
  KeyValueItem,
  RequestBody,
  RequestSettings,
} from "@/types/http";

export interface CurlRequestShape {
  method: HttpMethod;
  url: string;
  queryParams: KeyValueItem[];
  headers: KeyValueItem[];
  auth?: AuthConfig;
  body: RequestBody;
  settings?: Partial<RequestSettings>;
}

/**
 * Escapes a string safely for POSIX single-quoted shell arguments.
 * Preserves `{{variables}}` templates without resolving OS Vault secrets.
 */
function shellQuote(raw: string): string {
  return `'${raw.replace(/'/g, "'\\''")}'`;
}

function buildFinalUrl(
  rawUrl: string,
  queryParams: KeyValueItem[],
  auth: AuthConfig,
): string {
  const base = rawUrl.trim() || "https://example.com";
  const extraParams: { key: string; value: string }[] = [];

  // Only append enabled query params that are not already embedded in the URL query string
  const qIdx = base.indexOf("?");
  const existingQuery = qIdx >= 0 ? base.slice(qIdx + 1) : "";
  const existingKeys = new Set(
    existingQuery
      .split("&")
      .map((pair) => pair.split("=")[0]?.trim())
      .filter((k): k is string => Boolean(k)),
  );

  for (const item of queryParams) {
    if (!item.enabled || !item.key.trim()) continue;
    const key = item.key.trim();
    if (!existingKeys.has(key)) {
      extraParams.push({ key, value: item.value });
    }
  }

  if (auth.type === "apiKey" && auth.addTo === "query" && auth.key.trim()) {
    extraParams.push({ key: auth.key.trim(), value: auth.value });
  }

  if (extraParams.length === 0) return base;
  const encoded = extraParams
    .map((p) => `${encodeURIComponent(p.key)}=${encodeURIComponent(p.value)}`)
    .join("&");
  return base.includes("?") ? `${base}&${encoded}` : `${base}?${encoded}`;
}

export function buildCurlCommand(req: CurlRequestShape): string {
  const parts: string[] = ["curl"];

  if (req.settings?.followRedirects) {
    parts.push("-L");
  }
  if (req.settings?.verifyTls === false) {
    parts.push("-k");
  }

  const auth: AuthConfig = req.auth ?? { type: "none" };
  const finalUrl = buildFinalUrl(req.url, req.queryParams, auth);
  parts.push("-X", req.method, shellQuote(finalUrl));

  // Track explicit headers (case-insensitive) so Auth helper respects overrides
  const explicitNames = new Set<string>();
  const headerLines: { key: string; value: string }[] = [];

  for (const h of req.headers) {
    if (!h.enabled || !h.key.trim()) continue;
    explicitNames.add(h.key.trim().toLowerCase());
    headerLines.push({ key: h.key.trim(), value: h.value });
  }

  // Auth helper injection (preserves {{placeholders}} without exposing OS secrets)
  switch (auth.type) {
    case "bearer":
      if (auth.token && !explicitNames.has("authorization")) {
        headerLines.push({ key: "Authorization", value: `Bearer ${auth.token}` });
      }
      break;
    case "basic":
      if ((auth.username || auth.password) && !explicitNames.has("authorization")) {
        parts.push("-u", shellQuote(`${auth.username}:${auth.password}`));
      }
      break;
    case "apiKey":
      if (
        auth.addTo === "header" &&
        auth.key.trim() &&
        !explicitNames.has(auth.key.trim().toLowerCase())
      ) {
        headerLines.push({ key: auth.key.trim(), value: auth.value });
      }
      break;
    case "customHeaders":
      for (const h of auth.headers) {
        if (!h.enabled || !h.key.trim()) continue;
        if (!explicitNames.has(h.key.trim().toLowerCase())) {
          headerLines.push({ key: h.key.trim(), value: h.value });
        }
      }
      break;
    case "none":
    case "inherit":
      break;
  }

  // Body & implied Content-Type
  const bodyArgs: string[] = [];
  switch (req.body.type) {
    case "json":
      if (!explicitNames.has("content-type")) {
        headerLines.push({ key: "Content-Type", value: "application/json" });
      }
      if (req.body.content.trim()) {
        bodyArgs.push("--data-raw", shellQuote(req.body.content));
      }
      break;
    case "graphql": {
      if (!explicitNames.has("content-type")) {
        headerLines.push({ key: "Content-Type", value: "application/json" });
      }
      let varsObj: unknown = undefined;
      if (req.body.variables.trim()) {
        try {
          varsObj = JSON.parse(req.body.variables);
        } catch {
          varsObj = req.body.variables;
        }
      }
      const gqlPayload = JSON.stringify(
        varsObj !== undefined
          ? { query: req.body.query, variables: varsObj }
          : { query: req.body.query },
      );
      bodyArgs.push("--data-raw", shellQuote(gqlPayload));
      break;
    }
    case "text":
      if (!explicitNames.has("content-type")) {
        headerLines.push({
          key: "Content-Type",
          value: req.body.contentType || "text/plain",
        });
      }
      if (req.body.content) {
        bodyArgs.push("--data-raw", shellQuote(req.body.content));
      }
      break;
    case "urlEncoded":
      if (!explicitNames.has("content-type")) {
        headerLines.push({
          key: "Content-Type",
          value: "application/x-www-form-urlencoded",
        });
      }
      for (const item of req.body.items) {
        if (!item.enabled || !item.key.trim()) continue;
        bodyArgs.push("--data-urlencode", shellQuote(`${item.key}=${item.value}`));
      }
      break;
    case "formData":
      for (const item of req.body.items) {
        if (!item.enabled || !item.key.trim()) continue;
        if (item.kind === "file") {
          bodyArgs.push("-F", shellQuote(`${item.key}=@${item.filePath ?? ""}`));
        } else {
          bodyArgs.push("-F", shellQuote(`${item.key}=${item.value ?? ""}`));
        }
      }
      break;
    case "binary":
      if (req.body.filePath.trim()) {
        bodyArgs.push("--data-binary", shellQuote(`@${req.body.filePath}`));
      }
      break;
    case "none":
      break;
  }

  const lines: string[] = [parts.join(" ")];
  for (const h of headerLines) {
    lines.push(`  -H ${shellQuote(`${h.key}: ${h.value}`)}`);
  }
  for (let i = 0; i < bodyArgs.length; i += 2) {
    lines.push(`  ${bodyArgs[i]} ${bodyArgs[i + 1]}`);
  }

  return lines.join(" \\\n");
}
