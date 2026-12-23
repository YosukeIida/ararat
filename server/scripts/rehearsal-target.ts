export const workerName = "ararat-sync-rehearsal";
export const origin = "https://" + workerName + ".invalid";

export function checkDeploymentEnvironment() {
  for (const key of ["CLOUDFLARE_CI_OVERRIDE_WORKER_NAME", "WRANGLER_CI_OVERRIDE_NAME",
    "CLOUDFLARE_ENV", "WRANGLER_API_ENVIRONMENT", "CLOUDFLARE_COMPLIANCE_REGION",
    "CLOUDFLARE_API_BASE_URL", "CF_API_BASE_URL"]) {
    if (key in process.env) throw new Error("Unset " + key);
  }
}

export function target(name?: string, generation?: string) {
  if (name !== workerName) throw new Error("Expected " + workerName);
  if (!generation || !/^[a-f0-9]{32}$/.test(generation)) throw new Error("Expected 16 bytes of lowercase hex");
  const bytes = Buffer.from(generation, "hex");
  if (bytes.toString("base64url") === "RnDk0yCloqEok7QnDsFYqg") throw new Error("Choose a new rehearsal generation");
  return { name, origin, generation: bytes };
}
