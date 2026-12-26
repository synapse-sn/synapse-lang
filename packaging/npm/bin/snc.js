#!/usr/bin/env node
'use strict';

const { spawnSync } = require('node:child_process');
const CONFIG = require('../config.json');

function resolveBinary(specifier) {
  try {
    return require.resolve(specifier);
  } catch {
    return null;
  }
}

function runBinary(binPath, args) {
  return spawnSync(binPath, args, {
    stdio: 'inherit',
    windowsHide: false
  });
}

function main() {
  try {
    const key = `${process.platform}-${process.arch}`;
    const entry = CONFIG.platforms[key];
    if (!entry) {
      process.stderr.write(
        `[synapse-lang] 지원하지 않는 플랫폼입니다 (${key}). 지원 대상: win32-x64, linux-x64.\n`
      );
      process.exit(1);
    }

    const primaryPath = resolveBinary(entry.primary);
    if (!primaryPath) {
      process.stderr.write(
        `[synapse-lang] 플랫폼 바이너리 패키지(${entry.primary})를 찾을 수 없습니다. optionalDependencies를 포함해 재설치해 주세요.\n`
      );
      process.exit(1);
    }

    const args = process.argv.slice(2);
    let result = runBinary(primaryPath, args);

    if (
      entry.fallback &&
      result.status !== null &&
      CONFIG.illegalInstructionCodes.includes(result.status)
    ) {
      const fallbackPath = resolveBinary(entry.fallback);
      if (fallbackPath) {
        process.stderr.write(
          '[synapse-lang] AVX2 미지원 CPU 감지 — SSE2 베이스라인(snc-sse2.exe)으로 자동 전환합니다.\n'
        );
        result = runBinary(fallbackPath, args);
      }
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
    process.stderr.write(
      `[synapse-lang] 실행 오류가 발생했습니다: ${err && err.message ? err.message : String(err)}\n`
    );
    process.exit(1);
  }
}

main();
