import {
  parseQueryParamsFromUrl,
  stripQueryFromUrl,
} from "@/composables/useQuerySync";
import {
  HTTP_METHODS,
  type AuthConfig,
  type FormDataItem,
  type HttpMethod,
  type HttpRequestInput,
  type KeyValueItem,
  type RequestBody,
} from "@/types/http";

export interface CurlParseResult {
  request: HttpRequestInput;
  warnings: string[];
}

export function isCurlCommand(raw: string): boolean {
  const trimmed = raw.trimStart();
  return /^curl(?:\.exe)?(?:\s|$)/i.test(trimmed);
}

/**
 * Tokenizes a bash / zsh / Windows CMD / PowerShell cURL command string into argv tokens.
 */
function tokenizeCurl(raw: string): string[] {
  // Normalize line continuations across Unix (\), Windows CMD (^), and PowerShell (`)
  const normalized = raw
    .replace(/\r\n/g, "\n")
    .replace(/\\[ \t]*\n/g, " ")
    .replace(/\^[ \t]*\n/g, " ")
    .replace(/`[ \t]*\n/g, " ")
    .trim();

  const tokens: string[] = [];
  let current = "";
  let inSingle = false;
  let inDouble = false;
  let inAnsiSingle = false;
  let inCmdQuote = false;
  let hasToken = false;

  for (let i = 0; i < normalized.length; i += 1) {
    const ch = normalized[i]!;
    const next = normalized[i + 1];

    if (inCmdQuote) {
      // Chrome DevTools "Copy as cURL (cmd)" escapes inner quotes as ^\^" (or \^")
      if (normalized.startsWith('^\\^"', i) || normalized.startsWith('\\^"', i)) {
        current += '"';
        i += normalized.startsWith('^\\^"', i) ? 3 : 2;
        continue;
      }
      if (ch === "^" && next === '"') {
        inCmdQuote = false;
        i += 1;
        continue;
      }
      if (ch === "^" && next !== undefined) {
        current += next;
        i += 1;
        continue;
      }
      current += ch;
      continue;
    }

    if (inAnsiSingle) {
      if (ch === "'" ) {
        inAnsiSingle = false;
        continue;
      }
      if (ch === "\\" && next !== undefined) {
        i += 1;
        switch (next) {
          case "n":
            current += "\n";
            break;
          case "r":
            current += "\r";
            break;
          case "t":
            current += "\t";
            break;
          case "\\":
            current += "\\";
            break;
          case "'":
            current += "'";
            break;
          case '"':
            current += '"';
            break;
          default:
            current += next;
        }
        continue;
      }
      current += ch;
      continue;
    }

    if (inSingle) {
      if (ch === "'") {
        inSingle = false;
      } else {
        current += ch;
      }
      continue;
    }

    if (inDouble) {
      if (ch === '"') {
        inDouble = false;
        continue;
      }
      if ((ch === "\\" || ch === "^") && next !== undefined) {
        if (ch === "\\" && (next === '"' || next === "\\" || next === "$" || next === "`")) {
          current += next;
          i += 1;
          continue;
        }
        if (ch === "^" && (next === '"' || next === "^" || next === "&" || next === "|")) {
          current += next;
          i += 1;
          continue;
        }
      }
      current += ch;
      continue;
    }

    // Outside quotes
    if (ch === "^" && next === '"') {
      inCmdQuote = true;
      hasToken = true;
      i += 1;
      continue;
    }

    if (ch === "$" && next === "'") {
      inAnsiSingle = true;
      hasToken = true;
      i += 1;
      continue;
    }

    if (ch === "'") {
      inSingle = true;
      hasToken = true;
      continue;
    }

    if (ch === '"') {
      inDouble = true;
      hasToken = true;
      continue;
    }

    if (ch === "\\" && next !== undefined) {
      current += next;
      hasToken = true;
      i += 1;
      continue;
    }

    if (ch === "^" && next !== undefined) {
      current += next;
      hasToken = true;
      i += 1;
      continue;
    }

    if (/\s/.test(ch)) {
      if (hasToken) {
        tokens.push(current);
        current = "";
        hasToken = false;
      }
      continue;
    }

    current += ch;
    hasToken = true;
  }

  if (hasToken) {
    tokens.push(current);
  }

  return tokens;
}

function parseHttpMethod(raw: string): HttpMethod | null {
  const upper = raw.trim().toUpperCase();
  return (HTTP_METHODS as readonly string[]).includes(upper)
    ? (upper as HttpMethod)
    : null;
}

function decodeBase64Basic(encoded: string): { username: string; password: string } | null {
  try {
    const decoded = atob(encoded.trim());
    const idx = decoded.indexOf(":");
    if (idx < 0) return null;
    return {
      username: decoded.slice(0, idx),
      password: decoded.slice(idx + 1),
    };
  } catch {
    return null;
  }
}

function parseUrlEncodedPairs(raw: string): KeyValueItem[] {
  if (!raw.trim()) return [];
  return raw.split("&").map((pair) => {
    const eqIdx = pair.indexOf("=");
    if (eqIdx < 0) {
      return { key: safeDecodeURIComponent(pair), value: "", enabled: true };
    }
    return {
      key: safeDecodeURIComponent(pair.slice(0, eqIdx)),
      value: safeDecodeURIComponent(pair.slice(eqIdx + 1)),
      enabled: true,
    };
  });
}

function safeDecodeURIComponent(val: string): string {
  try {
    return decodeURIComponent(val.replace(/\+/g, " "));
  } catch {
    return val;
  }
}

export function parseCurlCommand(raw: string): CurlParseResult {
  const tokens = tokenizeCurl(raw);
  if (tokens.length === 0) {
    throw new Error("Empty cURL command.");
  }

  let idx = 0;
  if (/^curl(?:\.exe)?$/i.test(tokens[0]!)) {
    idx = 1;
  }

  let explicitMethod: HttpMethod | null = null;
  let forceGet = false;
  let url = "";
  const headers: KeyValueItem[] = [];
  let auth: AuthConfig = { type: "none" };
  const dataParts: string[] = [];
  let hasUrlEncodeFlag = false;
  const formItems: FormDataItem[] = [];
  let verifyTls: boolean | null = null;
  let followRedirects = true;
  let proxyUrl: string | null = null;
  const warnings: string[] = [];

  const nextArg = (flag: string): string => {
    if (idx + 1 >= tokens.length) {
      throw new Error(`Missing value after ${flag}`);
    }
    idx += 1;
    return tokens[idx]!;
  };

  for (; idx < tokens.length; idx += 1) {
    const token = tokens[idx]!;

    if (token === "-X" || token === "--request") {
      const m = parseHttpMethod(nextArg(token));
      if (m) {
        explicitMethod = m;
      } else {
        warnings.push(`Unsupported HTTP method ignored: ${tokens[idx]}`);
      }
      continue;
    }

    if (token.startsWith("-X") && token.length > 2) {
      const m = parseHttpMethod(token.slice(2));
      if (m) explicitMethod = m;
      continue;
    }

    if (token === "-G" || token === "--get") {
      forceGet = true;
      continue;
    }

    if (token === "-I" || token === "--head") {
      explicitMethod = "HEAD";
      continue;
    }

    if (token === "--url") {
      url = nextArg(token);
      continue;
    }

    if (token === "-H" || token === "--header") {
      const headerLine = nextArg(token);
      const colonIdx = headerLine.indexOf(":");
      if (colonIdx > 0) {
        const key = headerLine.slice(0, colonIdx).trim();
        const value = headerLine.slice(colonIdx + 1).trim();
        if (key.toLowerCase() === "authorization" && auth.type === "none") {
          if (/^bearer\s+/i.test(value)) {
            auth = { type: "bearer", token: value.replace(/^bearer\s+/i, "").trim() };
            continue;
          }
          if (/^basic\s+/i.test(value)) {
            const decoded = decodeBase64Basic(value.replace(/^basic\s+/i, ""));
            if (decoded) {
              auth = { type: "basic", ...decoded };
              continue;
            }
          }
        }
        headers.push({ key, value, enabled: true });
      }
      continue;
    }

    if (token === "-A" || token === "--user-agent") {
      headers.push({ key: "User-Agent", value: nextArg(token), enabled: true });
      continue;
    }

    if (token === "-e" || token === "--referer") {
      headers.push({ key: "Referer", value: nextArg(token), enabled: true });
      continue;
    }

    if (token === "-b" || token === "--cookie") {
      headers.push({ key: "Cookie", value: nextArg(token), enabled: true });
      continue;
    }

    if (token === "-u" || token === "--user") {
      const creds = nextArg(token);
      const sep = creds.indexOf(":");
      auth =
        sep >= 0
          ? { type: "basic", username: creds.slice(0, sep), password: creds.slice(sep + 1) }
          : { type: "basic", username: creds, password: "" };
      continue;
    }

    if (
      token === "-d" ||
      token === "--data" ||
      token === "--data-raw" ||
      token === "--data-binary" ||
      token === "--data-ascii" ||
      token === "--data-urlencode"
    ) {
      if (token === "--data-urlencode") {
        hasUrlEncodeFlag = true;
      }
      dataParts.push(nextArg(token));
      continue;
    }

    if (token === "-F" || token === "--form") {
      const entry = nextArg(token);
      const eqIdx = entry.indexOf("=");
      if (eqIdx > 0) {
        const key = entry.slice(0, eqIdx);
        const val = entry.slice(eqIdx + 1);
        if (val.startsWith("@")) {
          // Strip optional ";type=..." metadata from curl -F file=@path;type=image/png
          const filePath = val.slice(1).split(";")[0] ?? "";
          formItems.push({ kind: "file", key, filePath, enabled: true });
        } else {
          formItems.push({ kind: "text", key, value: val, enabled: true });
        }
      }
      continue;
    }

    if (token === "-k" || token === "--insecure") {
      verifyTls = false;
      continue;
    }

    if (token === "-L" || token === "--location") {
      followRedirects = true;
      continue;
    }

    if (token === "-x" || token === "--proxy") {
      proxyUrl = nextArg(token);
      continue;
    }

    // Consume known flags that take an argument we don't map
    if (
      token === "-o" ||
      token === "--output" ||
      token === "-m" ||
      token === "--max-time" ||
      token === "--connect-timeout" ||
      token === "-c" ||
      token === "--cookie-jar" ||
      token === "--resolve" ||
      token === "--cacert" ||
      token === "--cert" ||
      token === "--key"
    ) {
      nextArg(token);
      continue;
    }

    // Skip other flags
    if (token.startsWith("-")) {
      continue;
    }

    // Bare URL token
    if (!url) {
      url = token;
    }
  }

  if (!url) {
    throw new Error("No request URL found in cURL command.");
  }

  // Extract query params from URL
  const queryParams: KeyValueItem[] = parseQueryParamsFromUrl(url, [])
    .filter((p) => p.key !== "" || p.value !== "")
    .map((p) => ({
      key: p.key,
      value: p.value,
      enabled: p.enabled,
    }));
  const cleanUrl = stripQueryFromUrl(url);

  // Determine Content-Type header if present
  const contentTypeHeader = headers.find(
    (h) => h.key.toLowerCase() === "content-type",
  );
  const contentTypeMime = (contentTypeHeader?.value ?? "")
    .split(";")[0]
    ?.trim()
    .toLowerCase();

  let body: RequestBody = { type: "none" };
  let method: HttpMethod = explicitMethod ?? "GET";

  if (forceGet) {
    method = "GET";
    for (const part of dataParts) {
      queryParams.push(...parseUrlEncodedPairs(part));
    }
  } else if (formItems.length > 0) {
    method = explicitMethod ?? "POST";
    body = { type: "formData", items: formItems };
  } else if (dataParts.length > 0) {
    method = explicitMethod ?? "POST";
    const combined = dataParts.join("&");
    const trimmed = combined.trim();

    if (
      hasUrlEncodeFlag ||
      contentTypeMime === "application/x-www-form-urlencoded"
    ) {
      body = { type: "urlEncoded", items: parseUrlEncodedPairs(combined) };
    } else if (
      contentTypeMime === "application/json" ||
      contentTypeMime?.endsWith("+json") ||
      ((trimmed.startsWith("{") || trimmed.startsWith("[")) && isValidJson(trimmed))
    ) {
      body = { type: "json", content: tryFormatJson(combined) };
    } else {
      body = {
        type: "text",
        content: combined,
        contentType: contentTypeHeader?.value ?? "text/plain; charset=utf-8",
      };
    }
  }

  return {
    request: {
      method,
      url: cleanUrl,
      queryParams,
      headers,
      auth,
      body,
      settings: {
        timeoutMs: null,
        followRedirects,
        maxRedirects: null,
        verifyTls,
        maxPreviewBytes: null,
        proxyMode: proxyUrl ? "custom" : "inherit",
        proxyProfileId: null,
        proxyUrl,
      },
    },
    warnings,
  };
}

function isValidJson(text: string): boolean {
  try {
    JSON.parse(text);
    return true;
  } catch {
    return false;
  }
}

function tryFormatJson(text: string): string {
  try {
    return JSON.stringify(JSON.parse(text), null, 2);
  } catch {
    return text;
  }
}
