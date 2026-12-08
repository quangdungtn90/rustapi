export interface DiffLine {
  kind: "same" | "add" | "remove";
  leftLine: number | null;
  rightLine: number | null;
  text: string;
}

export interface TextDiffResult {
  lines: DiffLine[];
  addedCount: number;
  removedCount: number;
  truncated: boolean;
}

const MAX_DIFF_LINES = 1500;

/**
 * Computes a clean line-by-line LCS diff between `leftText` (baseline) and `rightText` (current).
 * Bounded to `MAX_DIFF_LINES` per side so large responses never freeze the UI thread.
 */
export function computeLineDiff(leftText: string, rightText: string): TextDiffResult {
  const rawLeft = leftText.replace(/\r\n/g, "\n").split("\n");
  const rawRight = rightText.replace(/\r\n/g, "\n").split("\n");

  const truncated = rawLeft.length > MAX_DIFF_LINES || rawRight.length > MAX_DIFF_LINES;
  const a = rawLeft.slice(0, MAX_DIFF_LINES);
  const b = rawRight.slice(0, MAX_DIFF_LINES);

  const n = a.length;
  const m = b.length;

  // Trim common prefix and suffix to keep DP matrix tiny on typical JSON responses
  let prefix = 0;
  while (prefix < n && prefix < m && a[prefix] === b[prefix]) {
    prefix += 1;
  }

  let suffix = 0;
  while (
    suffix < n - prefix &&
    suffix < m - prefix &&
    a[n - 1 - suffix] === b[m - 1 - suffix]
  ) {
    suffix += 1;
  }

  const lines: DiffLine[] = [];
  for (let i = 0; i < prefix; i += 1) {
    lines.push({ kind: "same", leftLine: i + 1, rightLine: i + 1, text: a[i]! });
  }

  const midA = a.slice(prefix, n - suffix);
  const midB = b.slice(prefix, m - suffix);
  const la = midA.length;
  const lb = midB.length;

  let addedCount = 0;
  let removedCount = 0;

  if (la === 0 && lb === 0) {
    // Identical middle
  } else if (la * lb > 900_000) {
    // Fallback linear diff for pathological completely-different huge payloads
    for (let i = 0; i < la; i += 1) {
      lines.push({ kind: "remove", leftLine: prefix + i + 1, rightLine: null, text: midA[i]! });
      removedCount += 1;
    }
    for (let j = 0; j < lb; j += 1) {
      lines.push({ kind: "add", leftLine: null, rightLine: prefix + j + 1, text: midB[j]! });
      addedCount += 1;
    }
  } else {
    // Standard LCS dynamic programming table
    const stride = lb + 1;
    const dp = new Uint32Array((la + 1) * stride);

    for (let i = la - 1; i >= 0; i -= 1) {
      const rowOffset = i * stride;
      const nextRowOffset = (i + 1) * stride;
      for (let j = lb - 1; j >= 0; j -= 1) {
        if (midA[i] === midB[j]) {
          dp[rowOffset + j] = dp[nextRowOffset + j + 1]! + 1;
        } else {
          const down = dp[nextRowOffset + j]!;
          const right = dp[rowOffset + j + 1]!;
          dp[rowOffset + j] = down >= right ? down : right;
        }
      }
    }

    let i = 0;
    let j = 0;
    while (i < la && j < lb) {
      if (midA[i] === midB[j]) {
        lines.push({
          kind: "same",
          leftLine: prefix + i + 1,
          rightLine: prefix + j + 1,
          text: midA[i]!,
        });
        i += 1;
        j += 1;
      } else if (dp[(i + 1) * stride + j]! >= dp[i * stride + j + 1]!) {
        lines.push({
          kind: "remove",
          leftLine: prefix + i + 1,
          rightLine: null,
          text: midA[i]!,
        });
        removedCount += 1;
        i += 1;
      } else {
        lines.push({
          kind: "add",
          leftLine: null,
          rightLine: prefix + j + 1,
          text: midB[j]!,
        });
        addedCount += 1;
        j += 1;
      }
    }
    while (i < la) {
      lines.push({
        kind: "remove",
        leftLine: prefix + i + 1,
        rightLine: null,
        text: midA[i]!,
      });
      removedCount += 1;
      i += 1;
    }
    while (j < lb) {
      lines.push({
        kind: "add",
        leftLine: null,
        rightLine: prefix + j + 1,
        text: midB[j]!,
      });
      addedCount += 1;
      j += 1;
    }
  }

  for (let s = 0; s < suffix; s += 1) {
    const li = n - suffix + s;
    const ri = m - suffix + s;
    lines.push({ kind: "same", leftLine: li + 1, rightLine: ri + 1, text: a[li]! });
  }

  return { lines, addedCount, removedCount, truncated };
}
