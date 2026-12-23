export const workerName = "ararat-sync-rehearsal";
export const origin = "https://" + workerName + ".invalid";

export function target(name?: string, generation?: string) {
  if (name !== workerName) throw new Error("Expected " + workerName);
  if (!generation || !/^[a-f0-9]{32}$/.test(generation)) throw new Error("Expected 16 bytes of lowercase hex");
  return { name, origin, generation: Buffer.from(generation, "hex") };
}
