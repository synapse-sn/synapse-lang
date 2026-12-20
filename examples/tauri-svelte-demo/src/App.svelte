<script lang="ts">
  import { snClient, SN_MODULE_NAME, SN_INTERFACE_SHA256 } from "./lib/sn_ipc";

  let baseScore = $state(80);
  let penalty = $state(15);
  let usedQuota = $state(120);
  let limitQuota = $state(100);
  let weightA = $state(19);
  let weightB = $state(23);

  let riskResult = $state<number | null>(null);
  let quotaResult = $state<number | null>(null);
  let sumResult = $state<number | null>(null);
  let errorMessage = $state("");

  async function runAll() {
    errorMessage = "";
    try {
      const [risk, quota, total] = await Promise.all([
        snClient.calc_risk_score(Number(baseScore), Number(penalty)),
        snClient.clamp_quota(Number(usedQuota), Number(limitQuota)),
        snClient.sum_weights(Number(weightA), Number(weightB)),
      ]);
      riskResult = risk;
      quotaResult = quota;
      sumResult = total;
    } catch (err) {
      errorMessage = err instanceof Error ? err.message : "네이티브 호출 중 오류가 발생했습니다.";
    }
  }
</script>

<main class="mx-auto max-w-2xl space-y-5 p-6">
  <header class="space-y-1">
    <h1 class="break-keep text-2xl font-bold text-emerald-400">Synapse Lang × Tauri v2 네이티브 브릿지</h1>
    <p class="text-sm text-slate-400">
      모듈: <code class="text-slate-200">{SN_MODULE_NAME}</code> · 인터페이스 해시:
      <code class="text-slate-200">{SN_INTERFACE_SHA256.slice(0, 12)}…</code>
    </p>
  </header>

  <section class="grid gap-4 rounded-xl border border-slate-800 bg-slate-900 p-5 sm:grid-cols-2">
    <label class="space-y-1 text-sm">
      <span class="text-slate-300">기본 점수 (0~100)</span>
      <input type="number" bind:value={baseScore} class="w-full rounded bg-slate-800 px-3 py-2 focus:outline-none focus:ring-2 focus:ring-emerald-400" />
    </label>
    <label class="space-y-1 text-sm">
      <span class="text-slate-300">감점 (0~100)</span>
      <input type="number" bind:value={penalty} class="w-full rounded bg-slate-800 px-3 py-2 focus:outline-none focus:ring-2 focus:ring-emerald-400" />
    </label>
    <label class="space-y-1 text-sm">
      <span class="text-slate-300">사용량</span>
      <input type="number" bind:value={usedQuota} class="w-full rounded bg-slate-800 px-3 py-2 focus:outline-none focus:ring-2 focus:ring-emerald-400" />
    </label>
    <label class="space-y-1 text-sm">
      <span class="text-slate-300">한도</span>
      <input type="number" bind:value={limitQuota} class="w-full rounded bg-slate-800 px-3 py-2 focus:outline-none focus:ring-2 focus:ring-emerald-400" />
    </label>
    <label class="space-y-1 text-sm">
      <span class="text-slate-300">가중치 A</span>
      <input type="number" bind:value={weightA} class="w-full rounded bg-slate-800 px-3 py-2 focus:outline-none focus:ring-2 focus:ring-emerald-400" />
    </label>
    <label class="space-y-1 text-sm">
      <span class="text-slate-300">가중치 B</span>
      <input type="number" bind:value={weightB} class="w-full rounded bg-slate-800 px-3 py-2 focus:outline-none focus:ring-2 focus:ring-emerald-400" />
    </label>
  </section>

  <button
    type="button"
    onclick={runAll}
    class="w-full rounded-lg bg-emerald-500 px-4 py-2.5 font-semibold text-slate-950 hover:bg-emerald-400 focus:outline-none focus:ring-2 focus:ring-emerald-300 focus:ring-offset-2 focus:ring-offset-slate-950"
  >
    순수 .sn 네이티브 DLL 실행
  </button>

  {#if errorMessage}
    <p class="break-words [overflow-wrap:anywhere] rounded-lg border border-red-800 bg-red-950/60 p-3 text-sm text-red-300">
      {errorMessage}
    </p>
  {/if}

  <section class="grid gap-3 sm:grid-cols-3">
    <div class="rounded-lg border border-slate-800 bg-slate-900 p-4">
      <div class="text-xs text-slate-400">위험 점수</div>
      <div class="mt-1 text-xl font-bold tabular-nums">{riskResult ?? "-"}</div>
    </div>
    <div class="rounded-lg border border-slate-800 bg-slate-900 p-4">
      <div class="text-xs text-slate-400">보정 할당량</div>
      <div class="mt-1 text-xl font-bold tabular-nums">{quotaResult ?? "-"}</div>
    </div>
    <div class="rounded-lg border border-slate-800 bg-slate-900 p-4">
      <div class="text-xs text-slate-400">가중치 합</div>
      <div class="mt-1 text-xl font-bold tabular-nums">{sumResult ?? "-"}</div>
    </div>
  </section>
</main>
