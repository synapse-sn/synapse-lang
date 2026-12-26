'use strict';

const crypto = require('node:crypto');
const fs = require('node:fs');
const http = require('node:http');
const https = require('node:https');
const os = require('node:os');
const path = require('node:path');

const CONFIG = require('../config.json');

/**
 * 호스트 플랫폼과 CPU 프로필에 맞는 바이너리 타깃 키를 선택합니다.
 */
function selectTargetKey(platform = process.platform, arch = process.arch, cpuProfile = process.env.SYNAPSE_CPU) {
  if (platform === 'win32' && arch === 'x64') {
    const normalized = String(cpuProfile || 'avx2').trim().toLowerCase();
    return normalized === 'sse2' ? 'win32-x64-sse2' : 'win32-x64-avx2';
  }
  if (platform === 'linux' && arch === 'x64') {
    return 'linux-x64';
  }
  return null;
}

/**
 * 파일의 SHA-256 해시(대문자 16진수)를 계산합니다.
 */
function computeSha256File(filePath) {
  const data = fs.readFileSync(filePath);
  return crypto.createHash('sha256').update(data).digest('hex').toUpperCase();
}

/**
 * 버퍼의 SHA-256 해시(대문자 16진수)를 계산합니다.
 */
function computeSha256Buffer(buffer) {
  return crypto.createHash('sha256').update(buffer).digest('hex').toUpperCase();
}

/**
 * 로컬 캐시 디렉터리 경로를 결정합니다.
 */
function getCacheDir(targetKey) {
  const baseRoot = process.env.SYNAPSE_CACHE_DIR || path.join(os.homedir(), CONFIG.cacheDirName);
  return path.join(baseRoot, CONFIG.releaseTag, targetKey);
}

/**
 * HTTPS/HTTP 리다이렉트를 안전하게 추적하며 원격 바이너리를 버퍼로 내려받습니다.
 */
function downloadBuffer(url, redirectsLeft = CONFIG.maxRedirects) {
  return new Promise((resolve, reject) => {
    let parsed;
    try {
      parsed = new URL(url);
    } catch (err) {
      reject(new Error(`잘못된 다운로드 URL입니다: ${url} (${err.message})`));
      return;
    }

    const client = parsed.protocol === 'https:' ? https : http;
    const req = client.get(
      parsed,
      {
        headers: {
          'User-Agent': `synapse-lang-npm/${CONFIG.releaseTag}`,
          Accept: 'application/octet-stream'
        },
        timeout: CONFIG.downloadTimeoutMs
      },
      (res) => {
        const status = res.statusCode || 0;

        if ([301, 302, 303, 307, 308].includes(status) && res.headers.location) {
          res.resume();
          if (redirectsLeft <= 0) {
            reject(new Error('다운로드 리다이렉트 횟수 상한을 초과했습니다.'));
            return;
          }
          const nextUrl = new URL(res.headers.location, parsed).toString();
          downloadBuffer(nextUrl, redirectsLeft - 1).then(resolve, reject);
          return;
        }

        if (status !== 200) {
          res.resume();
          reject(new Error(`바이너리 다운로드에 실패했습니다 (HTTP ${status}): ${url}`));
          return;
        }

        const chunks = [];
        res.on('data', (chunk) => chunks.push(chunk));
        res.on('end', () => resolve(Buffer.concat(chunks)));
        res.on('error', (err) => reject(err));
      }
    );

    req.on('timeout', () => {
      req.destroy(new Error(`다운로드 시간이 초과되었습니다 (${CONFIG.downloadTimeoutMs}ms).`));
    });
    req.on('error', (err) => reject(err));
  });
}

/**
 * SHA-256 무결성이 검증된 네이티브 snc 바이너리 경로를 보장합니다.
 * stdout을 절대 오염시키지 않으며(LSP/DAP/JSON 출력 보호), 안내는 stderr로만 출력합니다.
 */
async function ensureBinary(options = {}) {
  const overridePath = process.env.SYNAPSE_SNC_PATH;
  if (overridePath && fs.existsSync(overridePath)) {
    return { binPath: overridePath, targetKey: 'custom' };
  }

  const targetKey = options.targetKey || selectTargetKey(process.platform, process.arch, options.cpuProfile);
  if (!targetKey || !CONFIG.targets[targetKey]) {
    throw new Error(
      `현재 환경(${process.platform}/${process.arch})용 사전 빌드 바이너리가 아직 제공되지 않습니다. ` +
        `지원 플랫폼: win32/x64, linux/x64. (macOS/ARM64 크로스 빌드 및 릴리즈 안내: https://github.com/synapse-sn/synapse-lang/releases)`
    );
  }

  const target = CONFIG.targets[targetKey];
  const cacheDir = getCacheDir(targetKey);
  const binPath = path.join(cacheDir, target.binaryName);

  // 기존 캐시가 존재하고 SHA-256이 일치하면 네트워크 없이 즉시 반환
  if (fs.existsSync(binPath)) {
    try {
      const existingHash = computeSha256File(binPath);
      if (existingHash === target.sha256) {
        return { binPath, targetKey };
      }
    } catch {
      // 손상된 캐시는 재다운로드 진행
    }
  }

  const downloadUrl = `${CONFIG.releaseBaseUrl}/${CONFIG.releaseTag}/${target.asset}`;
  if (!options.quiet) {
    process.stderr.write(`[synapse-lang] ${target.asset} 다운로드 및 SHA-256 검증 중...\n`);
  }

  const payload = await downloadBuffer(downloadUrl);
  const actualHash = computeSha256Buffer(payload);
  if (actualHash !== target.sha256) {
    throw new Error(
      `SHA-256 무결성 검증에 실패했습니다 (${target.asset}).\n` +
        `  기대값: ${target.sha256}\n` +
        `  실제값: ${actualHash}`
    );
  }

  fs.mkdirSync(cacheDir, { recursive: true });
  const tempPath = path.join(cacheDir, `.${target.binaryName}.${process.pid}.${Date.now()}.tmp`);
  try {
    fs.writeFileSync(tempPath, payload);
    if (process.platform !== 'win32') {
      fs.chmodSync(tempPath, 0o755);
    }
    try {
      fs.renameSync(tempPath, binPath);
    } catch {
      // Windows에서 동시 프로세스가 이미 최종 파일을 배치한 경우 재검증 후 허용
      if (fs.existsSync(binPath) && computeSha256File(binPath) === target.sha256) {
        fs.unlinkSync(tempPath);
      } else {
        fs.copyFileSync(tempPath, binPath);
        fs.unlinkSync(tempPath);
      }
    }
  } catch (err) {
    try {
      if (fs.existsSync(tempPath)) fs.unlinkSync(tempPath);
    } catch {
      // 임시 파일 정리 실패 무시
    }
    throw err;
  }

  return { binPath, targetKey };
}

module.exports = {
  CONFIG,
  selectTargetKey,
  ensureBinary
};
