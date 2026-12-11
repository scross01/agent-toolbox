import type { ProviderAuth } from "./types";

/// The short word every provider surface uses for one kind of auth.
export const AUTH_WORD: Record<ProviderAuth, string> = {
  oauth: "OAuth",
  api_key: "API key",
  env_key: "Env key",
  command: "Command",
  none: "No auth",
  unknown: "Unknown",
};

/// The longer phrase the inspector adds after the short word.
export const AUTH_DETAIL: Record<ProviderAuth, string> = {
  oauth: "OAuth sign-in",
  api_key: "API key in the file",
  env_key: "Key from an environment variable",
  command: "Key minted by a command",
  none: "No auth",
  unknown: "Auth not stated",
};

/// Every auth kind, in the order the provider table filters them.
export const PROVIDER_AUTHS: ProviderAuth[] = [
  "oauth",
  "api_key",
  "env_key",
  "command",
  "none",
  "unknown",
];

/// The short word for one kind; a compile error here names the missing variant
/// when `ProviderAuth` grows.
export function authWord(auth: ProviderAuth): string {
  return AUTH_WORD[auth];
}
