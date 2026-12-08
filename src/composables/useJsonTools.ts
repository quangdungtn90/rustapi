export interface JsonPathResult {
  matched: boolean;
  value: unknown;
  error?: string;
}

export interface EmbeddedVisualItem {
  path: string;
  kind: "svg" | "image";
  content: string;
}

type PathToken =
  | { type: "prop"; name: string }
  | { type: "index"; index: number }
  | { type: "wildcard" }
  | { type: "recursive"; name: string };

function tokenizeJsonPath(expr: string): PathToken[] {
  const trimmed = expr.trim();
  if (!trimmed || trimmed === "$") return [];

  let i = 0;
  if (trimmed[0] === "$") {
    i = 1;
  }

  const tokens: PathToken[] = [];

  while (i < trimmed.length) {
    const ch = trimmed[i]!;

    if (ch === ".") {
      if (trimmed[i + 1] === ".") {
        i += 2;
        const start = i;
        while (i < trimmed.length && trimmed[i] !== "." && trimmed[i] !== "[") {
          i += 1;
        }
        const name = trimmed.slice(start, i).trim();
        if (!name) {
          throw new Error("Expected property name after '..'");
        }
        tokens.push({ type: "recursive", name });
        continue;
      }

      i += 1;
      if (trimmed[i] === "*") {
        tokens.push({ type: "wildcard" });
        i += 1;
        continue;
      }

      const start = i;
      while (i < trimmed.length && trimmed[i] !== "." && trimmed[i] !== "[") {
        i += 1;
      }
      const name = trimmed.slice(start, i).trim();
      if (!name) {
        throw new Error("Expected property name after '.'");
      }
      tokens.push({ type: "prop", name });
      continue;
    }

    if (ch === "[") {
      const closeIdx = trimmed.indexOf("]", i + 1);
      if (closeIdx < 0) {
        throw new Error("Unclosed '[' in JSONPath expression");
      }
      const inner = trimmed.slice(i + 1, closeIdx).trim();
      i = closeIdx + 1;

      if (inner === "*") {
        tokens.push({ type: "wildcard" });
      } else if (
        (inner.startsWith('"') && inner.endsWith('"')) ||
        (inner.startsWith("'") && inner.endsWith("'"))
      ) {
        tokens.push({ type: "prop", name: inner.slice(1, -1) });
      } else if (/^-?\d+$/.test(inner)) {
        tokens.push({ type: "index", index: Number.parseInt(inner, 10) });
      } else {
        throw new Error(`Invalid bracket token '[${inner}]'`);
      }
      continue;
    }

    // Bare property name at the start (e.g. "data.items[0]" without leading "$")
    const start = i;
    while (i < trimmed.length && trimmed[i] !== "." && trimmed[i] !== "[") {
      i += 1;
    }
    const name = trimmed.slice(start, i).trim();
    if (name) {
      tokens.push({ type: "prop", name });
    }
  }

  return tokens;
}

function collectRecursive(node: unknown, propName: string, out: unknown[]): void {
  if (node === null || typeof node !== "object") return;
  if (Array.isArray(node)) {
    for (const item of node) {
      collectRecursive(item, propName, out);
    }
    return;
  }
  const record = node as Record<string, unknown>;
  if (Object.prototype.hasOwnProperty.call(record, propName)) {
    out.push(record[propName]);
  }
  for (const val of Object.values(record)) {
    collectRecursive(val, propName, out);
  }
}

export function evaluateJsonPath(data: unknown, expr: string): JsonPathResult {
  const trimmed = expr.trim();
  if (!trimmed || trimmed === "$") {
    return { matched: true, value: data };
  }

  let tokens: PathToken[];
  try {
    tokens = tokenizeJsonPath(trimmed);
  } catch (err) {
    return {
      matched: false,
      value: undefined,
      error: err instanceof Error ? err.message : "Invalid JSONPath",
    };
  }

  let current: unknown[] = [data];
  let usedFanout = false;

  for (const token of tokens) {
    const next: unknown[] = [];

    for (const node of current) {
      if (node === null || node === undefined) continue;

      switch (token.type) {
        case "prop": {
          if (typeof node === "object" && !Array.isArray(node)) {
            const rec = node as Record<string, unknown>;
            if (Object.prototype.hasOwnProperty.call(rec, token.name)) {
              next.push(rec[token.name]);
            }
          }
          break;
        }
        case "index": {
          if (Array.isArray(node)) {
            const resolved = token.index < 0 ? node.length + token.index : token.index;
            if (resolved >= 0 && resolved < node.length) {
              next.push(node[resolved]);
            }
          }
          break;
        }
        case "wildcard": {
          usedFanout = true;
          if (Array.isArray(node)) {
            next.push(...node);
          } else if (typeof node === "object") {
            next.push(...Object.values(node as Record<string, unknown>));
          }
          break;
        }
        case "recursive": {
          usedFanout = true;
          collectRecursive(node, token.name, next);
          break;
        }
      }
    }

    current = next;
    if (current.length === 0) break;
  }

  if (current.length === 0) {
    return { matched: false, value: undefined };
  }

  if (usedFanout) {
    return { matched: true, value: current };
  }

  return { matched: true, value: current[0] };
}

const DATA_IMAGE_RE = /^data:image\/(?:png|jpeg|jpg|gif|webp|svg\+xml);base64,[A-Za-z0-9+/=\s]+$/i;
const INLINE_SVG_RE = /^\s*<svg\b[\s\S]*<\/svg>\s*$/i;

export function buildSandboxedSvgDocument(svgMarkup: string): string {
  return `<!doctype html><html><head><meta charset="utf-8"><style>html,body{margin:0;padding:8px;background:#fff;display:flex;align-items:center;justify-content:center;min-height:calc(100vh - 16px);box-sizing:border-box;}svg{max-width:100%;height:auto;display:block;}</style></head><body>${svgMarkup}</body></html>`;
}

export function extractEmbeddedVisuals(
  data: unknown,
  maxItems = 12,
): EmbeddedVisualItem[] {
  const results: EmbeddedVisualItem[] = [];

  function walk(node: unknown, path: string, depth: number): void {
    if (depth > 8 || results.length >= maxItems || node === null || node === undefined) {
      return;
    }

    if (typeof node === "string") {
      if (node.length >= 24 && node.length <= 512 * 1024) {
        if (INLINE_SVG_RE.test(node)) {
          results.push({
            path,
            kind: "svg",
            content: buildSandboxedSvgDocument(node),
          });
          return;
        }
        if (DATA_IMAGE_RE.test(node.trim())) {
          results.push({
            path,
            kind: "image",
            content: node.trim(),
          });
        }
      }
      return;
    }

    if (Array.isArray(node)) {
      const limit = Math.min(node.length, 50);
      for (let idx = 0; idx < limit && results.length < maxItems; idx += 1) {
        walk(node[idx], `${path}[${idx}]`, depth + 1);
      }
      return;
    }

    if (typeof node === "object") {
      for (const [k, v] of Object.entries(node as Record<string, unknown>)) {
        if (results.length >= maxItems) break;
        const childPath = /^[A-Za-z_$][A-Za-z0-9_$]*$/.test(k)
          ? `${path}.${k}`
          : `${path}["${k}"]`;
        walk(v, childPath, depth + 1);
      }
    }
  }

  walk(data, "$", 0);
  return results;
}
