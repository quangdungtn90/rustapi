import { invokeCommand } from "@/services/ipc";
import type { StoredCookie, UpsertCookieInput } from "@/types/cookie";

export function listCookies(domainFilter?: string): Promise<StoredCookie[]> {
  return invokeCommand<StoredCookie[]>("list_cookies", {
    domainFilter: domainFilter ?? null,
  });
}

export function upsertCookie(input: UpsertCookieInput): Promise<StoredCookie> {
  return invokeCommand<StoredCookie>("upsert_cookie", { input });
}

export function deleteCookie(id: string): Promise<boolean> {
  return invokeCommand<boolean>("delete_cookie", { id });
}

export function clearCookies(domain?: string): Promise<number> {
  return invokeCommand<number>("clear_cookies", { domain: domain ?? null });
}
