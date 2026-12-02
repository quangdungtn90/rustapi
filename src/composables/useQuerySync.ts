import type { KeyValueItem } from "@/types/http";

export interface KeyValueRow extends KeyValueItem {
  id: string;
}

let rowCounter = 1;

export function createKeyValueRow(
  key = "",
  value = "",
  enabled = true,
): KeyValueRow {
  rowCounter += 1;
  return {
    id: `kv-${rowCounter}`,
    key,
    value,
    enabled,
  };
}

/**
 * Splits a raw URL string into base (without query string), query string (without '?'), and hash.
 * Works safely even while the user is typing an incomplete URL without a scheme.
 */
export function splitRawUrl(rawUrl: string): {
  base: string;
  query: string;
  hash: string;
} {
  const hashIdx = rawUrl.indexOf("#");
  const withoutHash = hashIdx >= 0 ? rawUrl.slice(0, hashIdx) : rawUrl;
  const hash = hashIdx >= 0 ? rawUrl.slice(hashIdx) : "";

  const qIdx = withoutHash.indexOf("?");
  if (qIdx < 0) {
    return { base: withoutHash, query: "", hash };
  }
  return {
    base: withoutHash.slice(0, qIdx),
    query: withoutHash.slice(qIdx + 1),
    hash,
  };
}

/**
 * Strips the query string from a raw URL so the Rust backend can append enabled `queryParams` cleanly
 * without duplicating query parameters.
 */
export function stripQueryFromUrl(rawUrl: string): string {
  const { base, hash } = splitRawUrl(rawUrl.trim());
  return `${base}${hash}`;
}

/**
 * Parses enabled query parameters from the URL input and preserves any disabled rows
 * that the user previously toggled off in the Params table.
 */
export function parseQueryParamsFromUrl(
  rawUrl: string,
  existingRows: KeyValueRow[],
): KeyValueRow[] {
  const { query } = splitRawUrl(rawUrl);
  const disabledRows = existingRows.filter(
    (r) => !r.enabled && (r.key.trim() !== "" || r.value !== ""),
  );

  const parsedEnabled: KeyValueRow[] = [];
  if (query.length > 0) {
    const searchParams = new URLSearchParams(query);
    let idx = 0;
    const prevEnabled = existingRows.filter((r) => r.enabled);
    for (const [key, value] of searchParams.entries()) {
      const reusedId = prevEnabled[idx]?.id;
      parsedEnabled.push({
        id: reusedId ?? createKeyValueRow().id,
        key,
        value,
        enabled: true,
      });
      idx += 1;
    }
  }

  return [...parsedEnabled, ...disabledRows, createKeyValueRow()];
}

/**
 * Rebuilds the URL query string from the enabled rows of the Params table while
 * keeping `{{variable}}` placeholders readable instead of percent-encoding their braces.
 */
export function applyParamsToUrl(rawUrl: string, rows: KeyValueRow[]): string {
  const { base, hash } = splitRawUrl(rawUrl);
  const params = new URLSearchParams();
  for (const row of rows) {
    if (row.enabled && row.key.trim() !== "") {
      params.append(row.key, row.value);
    }
  }
  const serialized = params
    .toString()
    .replace(/%7B%7B/gi, "{{")
    .replace(/%7D%7D/gi, "}}");
  if (!serialized) {
    return `${base}${hash}`;
  }
  return `${base}?${serialized}${hash}`;
}

/**
 * Mirrors backend `url_validator`: returns `true` when URL uses plaintext `http://`
 * pointing to a non-loopback remote host.
 */
export function isInsecureRemoteHttp(rawUrl: string): boolean {
  const trimmed = rawUrl.trim();
  if (!trimmed.toLowerCase().startsWith("http://")) {
    return false;
  }
  try {
    const parsed = new URL(trimmed);
    const host = parsed.hostname.toLowerCase();
    if (
      host === "localhost" ||
      host.endsWith(".localhost") ||
      host === "127.0.0.1" ||
      host === "::1" ||
      host === "[::1]" ||
      host.startsWith("127.")
    ) {
      return false;
    }
    return host.length > 0;
  } catch {
    return false;
  }
}

/**
 * Derives a short human-readable tab title from the request URL.
 */
export function deriveTabTitle(rawUrl: string): string {
  const trimmed = rawUrl.trim();
  if (!trimmed) {
    return "Untitled Request";
  }
  try {
    const parsed = new URL(trimmed);
    const path = parsed.pathname && parsed.pathname !== "/" ? parsed.pathname : parsed.host;
    return path.length > 28 ? `${path.slice(0, 27)}…` : path;
  } catch {
    return trimmed.length > 28 ? `${trimmed.slice(0, 27)}…` : trimmed;
  }
}
