import { describe, expect, test } from "bun:test";
import { createSnBridgeClient, SN_MODULE_NAME } from "../src/lib/sn_ipc";

describe("tauri-svelte-demo IPC 브릿지", () => {
  test("생성된 sn_ipc.ts 클라이언트가 3개 커맨드를 정확히 호출한다", async () => {
    const client = createSnBridgeClient(async <T>(cmd: string, args?: Record<string, unknown>) => {
      if (cmd === "sn_calc_risk_score") {
        return Math.max(0, Math.min(100, Number(args?.base) - Number(args?.penalty))) as T;
      }
      if (cmd === "sn_clamp_quota") {
        return Math.min(Number(args?.used), Number(args?.limit)) as T;
      }
      if (cmd === "sn_sum_weights") {
        return (Number(args?.a) + Number(args?.b)) as T;
      }
      throw new Error(`알 수 없는 커맨드: ${cmd}`);
    });

    expect(SN_MODULE_NAME).toBe("tauri_core_demo");
    expect(await client.calc_risk_score(80, 15)).toBe(65);
    expect(await client.clamp_quota(120, 100)).toBe(100);
    expect(await client.sum_weights(19, 23)).toBe(42);
  });

  test("실패 시 한국어 에러 메시지를 반환한다", async () => {
    const client = createSnBridgeClient(async () => {
      throw new Error("네이티브 오류");
    });
    await expect(client.calc_risk_score(10, 5)).rejects.toThrow("Synapse IPC 호출 실패");
  });
});
