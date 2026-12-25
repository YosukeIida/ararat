import { checkDeploymentEnvironment, target } from "./scripts/rehearsal-target.ts";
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
  checkDeploymentEnvironment();
  const rehearsal = ["rehearsal", "rehearsal-local", "rehearsal-probe"].includes(mode ?? "")
    ? target(process.env.REHEARSAL_WORKER, process.env.REHEARSAL_HEX) : undefined;
  const localOrigin = "http://127.0.0.1:" + (process.env.ARARAT_SYNC_HTTP_PORT ?? "18759");
  const probe = mode === "measure-probe";
  const measure = mode === "measure";
  const measureName = "ararat-sync-measure";
  const measureOrigin = process.env.MEASURE_ORIGIN ?? "";
  if ((measure || probe) && !measureOrigin) throw new Error("Set MEASURE_ORIGIN for the measurement Worker");
  if (mode === "staging-probe" || mode === "rehearsal-probe" || probe) {
    return {
      worker: {
        name: rehearsal ? rehearsal.name + "-probe" : probe ? "ararat-sync-measure-probe" : "ararat-sync-staging-probe",
        entrypoint: "./scripts/staging-probe.ts",
        compatibilityDate,
        workersDev: false,
        previewUrls: false,
        env: {
          TARGET: bindings.worker({ worker: rehearsal ? rehearsal.name : probe ? measureName : stagingName, dev: { remote: true } }),
          ORIGIN: bindings.text(rehearsal ? rehearsal.origin : probe ? measureOrigin : stagingOrigin),
          LOOPBACK: bindings.text(rehearsal ? localOrigin : probe ? "http://127.0.0.1:18760" : "http://127.0.0.1:8787"),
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
  } : rehearsal ? {
    name: rehearsal.name,
    origin: mode?.endsWith("-local") ? localOrigin : rehearsal.origin,
    generation: rehearsal.generation.toString("base64url"),
    key: localKey,
  } : staging ? {
    name: stagingName,
    origin: stagingOrigin,
    generation: "LCwsLCwsLCwsLCwsLCwsLA",
    key: stagingKey,
  } : {
    name: measure ? measureName : "ararat-sync-local",
    origin: measure ? measureOrigin : mode === "checkpoint-test" ? `http://127.0.0.1:${process.env.ARARAT_SYNC_HTTP_PORT ?? "18759"}` : `http://127.0.0.1:${Number(process.env.ARARAT_SYNC_TEST_PORT ?? 8787)}`,
    generation: "KysrKysrKysrKysrKysrKw",
    key: localKey,
  };

  return {
    worker: {
      name,
      domains: production ? [productionDomain] : [],
      entrypoint: measure ? "./test/measure.ts" : mode === "checkpoint-test" ? "./test/checkpoint-clock.ts" : "./src/worker.ts",
      ...(measure && { compatibilityFlags: ["nodejs_als"] }),
      compatibilityDate,
      workersDev: false,
      previewUrls: false,
      observability: {
        enabled: staging || measure || !!rehearsal,
        logs: { invocationLogs: staging || measure || !!rehearsal, headSamplingRate: 1 },
      },
      env: {
        ...((production || measure) && {
          ERRORS: bindings.analyticsEngineDataset({ name: production ? "ararat_sync_errors" : "ararat_sync_errors_measure" }),
        }),
        DEPLOYMENT_GENERATION: bindings.text(generation),
        ORIGIN: bindings.text(origin),
        OPERATOR_PUBLIC_KEY: bindings.text(key),
        SERVING: bindings.text("1"),
        RETIREMENT_NOTICES: bindings.text("{}"),
        METRICS: bindings.text(staging ? "1" : "0"),
        RELAY: bindings.durableObject({ worker: name, exportName: "Relay" }),
        SOURCE_LIMIT: bindings.rateLimit({ namespace: rehearsal ? "7" : measure ? "5" : production ? "3" : "1", simple: { limit: measure ? 8 * 60 : 120, period: 60 } }),
        GROUP_LIMIT: bindings.rateLimit({ namespace: rehearsal ? "8" : measure ? "6" : production ? "4" : "2", simple: { limit: 240, period: 60 } }),
      },
      exports: { Relay: exports.durableObject({ storage: "sqlite" }) },
    },
  };
});
