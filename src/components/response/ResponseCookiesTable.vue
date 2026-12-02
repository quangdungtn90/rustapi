<script setup lang="ts">
import type { ResponseCookie } from "@/types/http";

defineProps<{
  cookies: ResponseCookie[];
}>();

function formatFlags(cookie: ResponseCookie): string {
  const flags: string[] = [];
  if (cookie.httpOnly) flags.push("HttpOnly");
  if (cookie.secure) flags.push("Secure");
  if (cookie.sameSite) flags.push(`SameSite=${cookie.sameSite}`);
  return flags.join(", ") || "—";
}
</script>

<template>
  <div class="cookies-view">
    <table v-if="cookies.length > 0" class="cookies-table">
      <thead>
        <tr>
          <th>Name</th>
          <th>Value</th>
          <th>Domain</th>
          <th>Path</th>
          <th>Expires / Max-Age</th>
          <th>Flags</th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="(cookie, idx) in cookies" :key="`${cookie.name}-${idx}`">
          <td class="mono name-cell">{{ cookie.name }}</td>
          <td class="mono">{{ cookie.value }}</td>
          <td class="mono muted">{{ cookie.domain ?? "—" }}</td>
          <td class="mono muted">{{ cookie.path ?? "/" }}</td>
          <td class="mono muted">
            {{
              cookie.maxAge !== null
                ? `${cookie.maxAge}s`
                : (cookie.expires ?? "Session")
            }}
          </td>
          <td class="mono muted">{{ formatFlags(cookie) }}</td>
        </tr>
      </tbody>
    </table>

    <div v-else class="empty-cookies">
      No <code>Set-Cookie</code> headers received in this response.
    </div>
  </div>
</template>

<style scoped>
.cookies-view {
  flex: 1;
  min-height: 0;
  overflow: auto;
}

.cookies-table {
  width: 100%;
  border-collapse: collapse;
}

.cookies-table th {
  position: sticky;
  top: 0;
  text-align: left;
  font-size: 11px;
  font-weight: 600;
  text-transform: uppercase;
  color: var(--text-secondary);
  background: var(--bg-surface);
  padding: 5px 10px;
  border-bottom: 1px solid var(--border-subtle);
}

.cookies-table td {
  padding: 6px 10px;
  border-bottom: 1px solid var(--border-subtle);
  font-size: 12px;
  word-break: break-word;
}

.name-cell {
  font-weight: 600;
  color: var(--text-primary);
}

.muted {
  color: var(--text-secondary);
}

.empty-cookies {
  padding: 24px;
  text-align: center;
  color: var(--text-muted);
  font-size: 12px;
}
</style>
