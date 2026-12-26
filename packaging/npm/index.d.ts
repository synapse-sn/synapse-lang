import type { SpawnSyncReturns, StdioOptions } from 'node:child_process';

export interface ResolveBinaryOptions {
  readonly platform?: NodeJS.Platform;
  readonly arch?: string;
}

export interface ResolvedBinary {
  readonly platformKey: string;
  readonly binPath: string;
  readonly fallbackPath: string | null;
}

export interface RunSncOptions {
  readonly cwd?: string;
  readonly stdio?: StdioOptions;
  readonly encoding?: BufferEncoding;
  readonly windowsHide?: boolean;
  readonly timeout?: number;
  readonly maxBuffer?: number;
  readonly silentFallbackNotice?: boolean;
}

/**
 * Returns the platform-architecture key (for example `win32-x64` or `linux-x64`).
 */
export function getPlatformKey(platform?: NodeJS.Platform, arch?: string): string;

/**
 * Lists all prebuilt platform keys bundled via optionalDependencies.
 */
export function getSupportedPlatforms(): string[];

/**
 * Resolves the bundled native `snc` binary path with zero network or filesystem writes.
 */
export function resolveBinaryPath(options?: ResolveBinaryOptions): ResolvedBinary;

/**
 * Executes the bundled native `snc` binary synchronously with automatic Windows SSE2 fallback.
 */
export function runSnc(
  args?: readonly string[],
  options?: RunSncOptions
): SpawnSyncReturns<string | Buffer>;
