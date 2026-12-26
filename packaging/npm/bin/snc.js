#!/usr/bin/env node
'use strict';

const { spawnSync } = require('node:child_process');
const { CONFIG, ensureBinary } = require('../lib/resolver.cjs');

function runBinary(binPath, args) {
  return spawnSync(binPath, args, {
    stdio: 'inherit',
    windowsHide: false
  });
}

async function main() {
  const args = process.argv.slice(2);

  try {
    const resolved = await ensureBinary({
      cpuProfile: process.env.SYNAPSE_CPU,
      quiet: false
    });

    let result = runBinary(resolved.binPath, args);

    // Windows에서 AVX2 미지원 CPU(STATUS_ILLEGAL_INSTRUCTION) 감지 시 SSE2 바이너리로 자동 폴백
    if (
      resolved.targetKey === 'win32-x64-avx2' &&
      result.status !== null &&
      CONFIG.illegalInstructionCodes.includes(result.status)
    ) {
      process.stderr.write(
        '[synapse-lang] AVX2 미지원 CPU가 감지되어 SSE2 베이스라인 바이너리(snc-sse2.exe)로 자동 전환합니다.\n'
      );
      const fallback = await ensureBinary({
        targetKey: 'win32-x64-sse2',
        quiet: false
      });
      result = runBinary(fallback.binPath, args);
    }

    if (result.error) {
      throw result.error;
    }

    if (result.signal) {
      process.kill(process.pid, result.signal);
      return;
    }

    process.exit(result.status === null ? 1 : result.status);
  } catch (err) {
    process.stderr.write(`[synapse-lang] 실행 오류: ${err && err.message ? err.message : String(err)}\n`);
    process.exit(1);
  }
}

main();
