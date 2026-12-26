'use strict';

const { spawnSync } = require('node:child_process');
const CONFIG = require('./config.json');

/**
 * Resolves a platform binary specifier using Node/Bun module resolution.
 * @param {string} specifier
 * @returns {string | null}
 */
function tryResolveSpecifier(specifier) {
  try {
    return require.resolve(specifier);
  } catch {
    return null;
  }
}

/**
 * Returns the platform-architecture key for the current or specified host.
 * @param {NodeJS.Platform} [platform]
 * @param {string} [arch]
 * @returns {string}
 */
function getPlatformKey(platform = process.platform, arch = process.arch) {
  return `${platform}-${arch}`;
}

/**
 * Lists all prebuilt platform keys supported by this package.
 * @returns {string[]}
 */
function getSupportedPlatforms() {
  return Object.keys(CONFIG.platforms);
}

/**
 * Resolves the bundled native `snc` binary path from installed optionalDependencies.
 * Performs zero network I/O and zero filesystem writes.
 *
 * @param {{ platform?: NodeJS.Platform; arch?: string }} [options]
 * @returns {{ platformKey: string; binPath: string; fallbackPath: string | null }}
 */
function resolveBinaryPath(options = {}) {
  const platformKey = getPlatformKey(options.platform, options.arch);
  const entry = CONFIG.platforms[platformKey];

  if (!entry) {
    const supported = getSupportedPlatforms().join(', ');
    throw new Error(
      `[synapse-lang] 지원하지 않는 플랫폼입니다 (${platformKey}). 지원 대상: ${supported}.`
    );
  }

  const binPath = tryResolveSpecifier(entry.primary);
  if (!binPath) {
    throw new Error(
      `[synapse-lang] 플랫폼 바이너리 패키지(${entry.primary})를 찾을 수 없습니다. optionalDependencies를 포함해 재설치해 주세요.`
    );
  }

  const fallbackPath = entry.fallback ? tryResolveSpecifier(entry.fallback) : null;
  return { platformKey, binPath, fallbackPath };
}

/**
 * Executes the bundled native `snc` binary synchronously with automatic Windows SSE2 fallback.
 *
 * @param {readonly string[]} [args]
 * @param {{
 *   cwd?: string;
 *   stdio?: import('node:child_process').StdioOptions;
 *   encoding?: BufferEncoding;
 *   windowsHide?: boolean;
 *   timeout?: number;
 *   maxBuffer?: number;
 *   silentFallbackNotice?: boolean;
 * }} [options]
 * @returns {import('node:child_process').SpawnSyncReturns<string | Buffer>}
 */
function runSnc(args = [], options = {}) {
  const { binPath, fallbackPath } = resolveBinaryPath();
  const spawnOptions = {
    cwd: options.cwd,
    stdio: options.stdio !== undefined ? options.stdio : 'pipe',
    encoding: options.encoding,
    windowsHide: options.windowsHide !== undefined ? options.windowsHide : false,
    timeout: options.timeout,
    maxBuffer: options.maxBuffer
  };

  let result = spawnSync(binPath, args, spawnOptions);

  if (
    fallbackPath &&
    result.status !== null &&
    CONFIG.illegalInstructionCodes.includes(result.status)
  ) {
    if (!options.silentFallbackNotice) {
      process.stderr.write(
        '[synapse-lang] AVX2 미지원 CPU 감지 — SSE2 베이스라인(snc-sse2.exe)으로 자동 전환합니다.\n'
      );
    }
    result = spawnSync(fallbackPath, args, spawnOptions);
  }

  return result;
}

module.exports = {
  getPlatformKey,
  getSupportedPlatforms,
  resolveBinaryPath,
  runSnc
};
