export interface StoredCookie {
  id: string;
  domain: string;
  path: string;
  name: string;
  value: string;
  expiresAt: string | null;
  secure: boolean;
  httpOnly: boolean;
  sameSite: string | null;
  updatedAt: string;
}

export interface UpsertCookieInput {
  domain: string;
  path?: string;
  name: string;
  value: string;
  expiresAt?: string | null;
  secure?: boolean;
  httpOnly?: boolean;
  sameSite?: string | null;
}
