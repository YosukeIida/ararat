import { ed25519 } from "@noble/curves/ed25519.js";
import { bindings, defineConfig, exports } from "cf/config";

const productionDomain = "ararat-sync.iodine2.net";
const localKey = "IVL40Zt5HSRFMkLhXy6rbLfP-ntqXtMAl5YOBpiB2xI";
const stagingKey = "Ivwpd5Lwtv_Av8_bftsMCqFOAlo2XsDjQuhuOCnLdLY";

function productionKey() {
  const key = process.env.ARARAT_OPERATOR_PUBLIC_KEY;
  if (!key || key === localKey || key === stagingKey) {
    throw new Error("Set ARARAT_OPERATOR_PUBLIC_KEY to the production operator public key.");
  }
  const bytes = Buffer.from(key, "base64url");
  if (bytes.length !== 32 || bytes.toString("base64url") !== key ||
      !ed25519.utils.isValidPublicKey(bytes, false) || ed25519.Point.fromBytes(bytes).isSmallOrder()) {
    throw new Error("ARARAT_OPERATOR_PUBLIC_KEY must be a 32-byte Ed25519 public key in unpadded base64url.");
  }
  return key;
}

const stagingName = "ararat-sync-staging";
const stagingOrigin = "https://ararat-sync-staging.invalid";
const compatibilityDate = "2026-12-08";

export default defineConfig(({ mode }) => {
  if (mode === "staging-probe") {
    return {
      worker: {
        name: "ararat-sync-staging-probe",
        entrypoint: "./scripts/staging-probe.ts",
        compatibilityDate,
        workersDev: false,
        previewUrls: false,
        env: {
          TARGET: bindings.worker({ worker: stagingName, dev: { remote: true } }),
          ORIGIN: bindings.text(stagingOrigin),
        },
      },
    };
  }
  const staging = mode === "staging";
  const production = mode === "ararat-production";
  const { name, origin, generation, key } = production ? {
    name: "ararat-sync",
    origin: `https://${productionDomain}`,
    generation: "RnDk0yCloqEok7QnDsFYqg",
    key: productionKey(),
  } : staging ? {
    name: stagingName,
    origin: stagingOrigin,
    generation: "LCwsLCwsLCwsLCwsLCwsLA",
    key: stagingKey,
  } : {
    name: "ararat-sync-local",
    origin: mode === "checkpoint-test" || mode === "http-test" ? "http://127.0.0.1:18759" : "http://127.0.0.1:8787",
    generation: "KysrKysrKysrKysrKysrKw",
    key: localKey,
  };

  return {
    worker: {
      name,
      domains: production ? [productionDomain] : [],
      entrypoint: mode === "checkpoint-test" ? "./test/checkpoint-clock.ts" : "./src/worker.ts",
      compatibilityDate,
      workersDev: false,
      previewUrls: false,
      observability: { enabled: staging, logs: { invocationLogs: staging, headSamplingRate: 1 } },
      env: {
        DEPLOYMENT_GENERATION: bindings.text(generation),
        ORIGIN: bindings.text(origin),
        OPERATOR_PUBLIC_KEY: bindings.text(key),
        SERVING: bindings.text("1"),
        RETIREMENT_NOTICES: bindings.text("{}"),
        METRICS: bindings.text(staging ? "1" : "0"),
        RELAY: bindings.durableObject({ worker: name, exportName: "Relay" }),
        SOURCE_LIMIT: bindings.rateLimit({ namespace: production ? "3" : "1", simple: { limit: 120, period: 60 } }),
        GROUP_LIMIT: bindings.rateLimit({ namespace: production ? "4" : "2", simple: { limit: 240, period: 60 } }),
      },
      exports: { Relay: exports.durableObject({ storage: "sqlite" }) },
    },
  };
});
