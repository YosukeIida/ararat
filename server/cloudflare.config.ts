import { bindings, defineConfig, exports } from "cf/config";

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
  const name = staging ? stagingName : "ararat-sync-local";

  return {
    worker: {
      name,
      entrypoint: "./src/worker.ts",
      compatibilityDate,
      workersDev: false,
      previewUrls: false,
      observability: { enabled: staging, logs: { invocationLogs: staging, headSamplingRate: 1 } },
      env: {
        DEPLOYMENT_GENERATION: bindings.text(staging ? "LCwsLCwsLCwsLCwsLCwsLA" : "KysrKysrKysrKysrKysrKw"),
        ORIGIN: bindings.text(staging ? stagingOrigin : "http://127.0.0.1:8787"),
        OPERATOR_PUBLIC_KEY: bindings.text(staging
          ? "Ivwpd5Lwtv_Av8_bftsMCqFOAlo2XsDjQuhuOCnLdLY"
          : "IVL40Zt5HSRFMkLhXy6rbLfP-ntqXtMAl5YOBpiB2xI"),
        SERVING: bindings.text("1"),
        RETIREMENT_NOTICES: bindings.text("{}"),
        METRICS: bindings.text(staging ? "1" : "0"),
        RELAY: bindings.durableObject({ worker: name, exportName: "Relay" }),
        SOURCE_LIMIT: bindings.rateLimit({ namespace: "1", simple: { limit: 120, period: 60 } }),
        GROUP_LIMIT: bindings.rateLimit({ namespace: "2", simple: { limit: 240, period: 60 } }),
      },
      exports: { Relay: exports.durableObject({ storage: "sqlite" }) },
    },
  };
});
