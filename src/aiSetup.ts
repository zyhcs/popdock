import type { Config } from "./types";

/** Fingerprint of the active AI provider configuration; changes invalidate verification. */
export function aiConfigSignature(cfg: Config, hasKey: boolean): string {
  const provider = (cfg.ai_provider || "api").trim();
  if (provider === "api") {
    return [
      "api",
      (cfg.ai_base_url || "").trim().toLowerCase(),
      (cfg.ai_model || "").trim(),
      hasKey ? "key" : "nokey",
    ].join("|");
  }
  if (provider === "cli") {
    return ["cli", (cfg.ai_cli_command || "").trim()].join("|");
  }
  if (provider === "acp") {
    return ["acp", (cfg.ai_acp_command || "").trim()].join("|");
  }
  return "unknown";
}

/** True only when the exact current AI configuration has passed an in-settings test. */
export function aiSetupReady(cfg: Config, hasKey: boolean): boolean {
  return (
    !!cfg.ai_verified_signature &&
    cfg.ai_verified_signature === aiConfigSignature(cfg, hasKey)
  );
}
