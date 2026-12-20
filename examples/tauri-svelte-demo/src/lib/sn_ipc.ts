// 자동 생성됨 — Synapse Lang Svelte/TS IPC 클라이언트 (모듈: tauri_core_demo)

export const SN_MODULE_NAME = "tauri_core_demo";
export const SN_MODULE_SHA256 = "cb007e3a1e6caca96d4b69df009e9117efe19d05617905849e83e2371ea7f058";
export const SN_INTERFACE_SHA256 = "7f5fbe5b3ba82e41cd0ce6987f021d5393a526a0243decbdba2ad8c5ac85b32a";

export type SnInvoker = <T>(cmd: string, args?: Record<string, unknown>) => Promise<T>;

async function defaultTauriInvoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
const mod = await import("@tauri-apps/api/core");
return mod.invoke<T>(cmd, args);
}

function formatSnError(cmd: string, err: unknown): Error {
const detail = err instanceof Error ? err.message : String(err);
return new Error(`Synapse IPC 호출 실패 (${cmd}): ${detail}`);
}

/** 테스트 시 목 invoker를 주입할 수 있는 타입 안전 브릿지 클라이언트 */
export function createSnBridgeClient(invoker: SnInvoker = defaultTauriInvoke) {
return {
    async calc_risk_score(base: number, penalty: number): Promise<number> {
try {
return await invoker<number>("sn_calc_risk_score", { base, penalty });
} catch (err) {
throw formatSnError("sn_calc_risk_score", err);
}
},
    async clamp_quota(used: number, limit: number): Promise<number> {
try {
return await invoker<number>("sn_clamp_quota", { used, limit });
} catch (err) {
throw formatSnError("sn_clamp_quota", err);
}
},
    async sum_weights(a: number, b: number): Promise<number> {
try {
return await invoker<number>("sn_sum_weights", { a, b });
} catch (err) {
throw formatSnError("sn_sum_weights", err);
}
},
  };
}

export const snClient = createSnBridgeClient();
