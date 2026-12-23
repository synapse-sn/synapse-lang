#!/usr/bin/env bun
/**
 * 0-Dep Open VSX Registry 퍼블리셔 (editors/vscode-synapse/scripts/publish_openvsx.ts)
 * - 환경 변수:
 *   - OVSX_PAT: Open VSX Personal Access Token (필수, --dry-run 시 생략 가능)
 *   - OPEN_VSX_REGISTRY_URL: 기본값 https://open-vsx.org
 * - 사용법:
 *   bun run editors/vscode-synapse/scripts/publish_openvsx.ts [--dry-run]
 */

import * as fs from 'fs';
import * as path from 'path';

const REGISTRY_URL = (process.env.OPEN_VSX_REGISTRY_URL || 'https://open-vsx.org').replace(/\/+$/, '');
const EXT_ROOT = path.resolve(import.meta.dir, '..');
const PKG_PATH = path.join(EXT_ROOT, 'package.json');
const IS_DRY_RUN = process.argv.includes('--dry-run');

interface ExtensionPackage {
  name: string;
  version: string;
  publisher: string;
  license?: string;
}

function writeOut(msg: string): void {
  process.stdout.write(`${msg}\n`);
}

function writeErr(msg: string): void {
  process.stderr.write(`${msg}\n`);
}

async function ensureNamespace(publisher: string, token: string): Promise<void> {
  const checkRes = await fetch(`${REGISTRY_URL}/api/${encodeURIComponent(publisher)}`);
  if (checkRes.ok) {
    writeOut(`[open-vsx] 네임스페이스 '${publisher}' 확인 완료`);
    return;
  }

  writeOut(`[open-vsx] 네임스페이스 '${publisher}' 미존재 -> 생성 요청 중...`);
  const createRes = await fetch(
    `${REGISTRY_URL}/api/-/namespace/create?token=${encodeURIComponent(token)}`,
    {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        Accept: 'application/json'
      },
      body: JSON.stringify({ name: publisher })
    }
  );
  const body = await createRes.text();
  if (!createRes.ok) {
    throw new Error(`네임스페이스 생성 실패 (HTTP ${createRes.status}): ${body}`);
  }
  writeOut(`[open-vsx] 네임스페이스 '${publisher}' 생성 완료: ${body}`);
}

async function publishVsix(vsixPath: string, token: string): Promise<void> {
  const bytes = fs.readFileSync(vsixPath);
  const res = await fetch(
    `${REGISTRY_URL}/api/-/publish?token=${encodeURIComponent(token)}`,
    {
      method: 'POST',
      headers: {
        'Content-Type': 'application/octet-stream',
        Accept: 'application/json'
      },
      body: bytes
    }
  );
  const body = await res.text();
  if (!res.ok) {
    throw new Error(`Open VSX 업로드 실패 (HTTP ${res.status}): ${body}`);
  }
  writeOut(`[open-vsx] 배포 완료! (${bytes.length} B)`);
  writeOut(body);
}

async function main(): Promise<void> {
  try {
    const pkg = JSON.parse(fs.readFileSync(PKG_PATH, 'utf8')) as ExtensionPackage;
    const vsixName = `${pkg.name}-${pkg.version}.vsix`;
    const vsixPath = path.join(EXT_ROOT, vsixName);

    if (!fs.existsSync(vsixPath)) {
      throw new Error(`VSIX 파일을 찾을 수 없습니다: ${vsixPath} (먼저 build_vsix.py를 실행하세요)`);
    }
    const stat = fs.statSync(vsixPath);

    if (IS_DRY_RUN) {
      writeOut(
        `[open-vsx] DRY-RUN OK | target=${REGISTRY_URL} | id=${pkg.publisher}.${pkg.name}@${pkg.version} | license=${pkg.license ?? 'NONE'} | vsix=${vsixName} (${stat.size} B)`
      );
      return;
    }

    const token = process.env.OVSX_PAT || process.env.OVSX_TOKEN || '';
    if (!token) {
      throw new Error(
        'OVSX_PAT 환경 변수가 설정되어 있지 않습니다. https://open-vsx.org/user-settings/tokens 에서 토큰을 발급한 뒤 $env:OVSX_PAT="<토큰>" 으로 설정하세요.'
      );
    }

    await ensureNamespace(pkg.publisher, token);
    await publishVsix(vsixPath, token);
    writeOut(`[open-vsx] 페이지: ${REGISTRY_URL}/extension/${pkg.publisher}/${pkg.name}`);
  } catch (err: any) {
    writeErr(`[open-vsx] 오류: ${err?.message ?? '알 수 없는 오류'}`);
    process.exit(1);
  }
}

await main();
