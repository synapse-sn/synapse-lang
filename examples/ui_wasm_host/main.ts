// Synapse UI WASM 선형 메모리 Canvas2D 브릿지 (Bun 개발 서버용)
// - npm 금지: `bun --hot index.html` 또는 `bun serve` 로 실행

const CANVAS_ID = "synapse-canvas";
const WASM_PATH = "./synapse_ui.wasm";

interface SynapseUiWasmExports {
  memory: WebAssembly.Memory;
  ui_wasm_init: (w: number, h: number) => number;
  ui_wasm_tick: (dtMs: number) => number;
  ui_wasm_fb_ptr: () => number;
  ui_wasm_push_event?: (kind: number, a: number, b: number, c: number) => void;
}

async function bootSynapseWasmUi(): Promise<void> {
  const canvas = document.getElementById(CANVAS_ID) as HTMLCanvasElement | null;
  if (!canvas) {
    throw new Error("캔버스 요소를 찾을 수 없습니다.");
  }
  const ctx = canvas.getContext("2d");
  if (!ctx) {
    throw new Error("2D 렌더링 컨텍스트를 초기화할 수 없습니다.");
  }

  try {
    const resp = await fetch(WASM_PATH);
    if (!resp.ok) {
      throw new Error(`WASM 바이너리를 불러오지 못했습니다 (HTTP ${resp.status}).`);
    }
    const bytes = await resp.arrayBuffer();
    const inst = await WebAssembly.instantiate(bytes, {});
    const exp = inst.instance.exports as unknown as SynapseUiWasmExports;

    const w = canvas.width;
    const h = canvas.height;
    exp.ui_wasm_init(w, h);

    if (exp.ui_wasm_push_event) {
      const push = exp.ui_wasm_push_event;
      canvas.addEventListener("pointermove", (e) => {
        const r = canvas.getBoundingClientRect();
        push(1, Math.round(e.clientX - r.left), Math.round(e.clientY - r.top), 0);
      });
      canvas.addEventListener("pointerdown", (e) => {
        const r = canvas.getBoundingClientRect();
        push(2, Math.round(e.clientX - r.left), Math.round(e.clientY - r.top), 1);
      });
      canvas.addEventListener("pointerup", (e) => {
        const r = canvas.getBoundingClientRect();
        push(3, Math.round(e.clientX - r.left), Math.round(e.clientY - r.top), 1);
      });
    }

    let last = performance.now();
    const frame = (now: number): void => {
      const dt = Math.max(1, Math.round(now - last));
      last = now;
      exp.ui_wasm_tick(dt);
      const ptr = exp.ui_wasm_fb_ptr();
      if (ptr > 0) {
        const view = new Uint8ClampedArray(exp.memory.buffer, ptr, w * h * 4);
        const img = new ImageData(view, w, h);
        ctx.putImageData(img, 0, 0);
      }
      requestAnimationFrame(frame);
    };
    requestAnimationFrame(frame);
  } catch (err) {
    const msg = err instanceof Error ? err.message : "알 수 없는 WASM 초기화 오류";
    ctx.fillStyle = "#0E0E10";
    ctx.fillRect(0, 0, canvas.width, canvas.height);
    ctx.fillStyle = "#FF3B30";
    ctx.font = "16px system-ui, sans-serif";
    ctx.fillText(`Synapse UI WASM 로드 오류: ${msg}`, 24, 48);
  }
}

void bootSynapseWasmUi();
