// Synapse Lang 중앙 패키지 레지스트리 HTTP 서버 (registry/server.ts)
// - 0-Dep Bun 네이티브 HTTP 서버 (`bun run registry/server.ts`)
// - 환경 변수: SYNAPSE_REGISTRY_PORT (기본 8787), SYNAPSE_REGISTRY_DIR (기본 ./registry)
// - 엔드포인트:
//   GET  /health
//   GET  /index.jsonl
//   GET  /api/v1/search?q=<keyword>
//   GET  /api/v1/packages/<name>
//   GET  /packages/<name>/<version>/<file>
//   POST /api/v1/publish  (JSON: { name, version, sha256, pk, sig, source, description? })

import * as fs from 'fs';
import * as path from 'path';

const REGISTRY_PORT = Number(process.env.SYNAPSE_REGISTRY_PORT || 8787);
const REGISTRY_DIR = path.resolve(process.env.SYNAPSE_REGISTRY_DIR || path.join(import.meta.dir));
const INDEX_PATH = path.join(REGISTRY_DIR, 'index.jsonl');
const PACKAGES_DIR = path.join(REGISTRY_DIR, 'packages');
const MAX_PUBLISH_BYTES = 512 * 1024;
const SAFE_NAME_RE = /^[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}$/;
const SAFE_VER_RE = /^[0-9]+\.[0-9]+\.[0-9]+([a-zA-Z0-9.-]{0,32})?$/;
const SAFE_HEX_RE = /^[0-9a-fA-F]+$/;

interface PackageEntry {
  name: string;
  version: string;
  sha256: string;
  pk: string;
  sig: string;
  path: string;
  description?: string;
}

function loadIndex(): PackageEntry[] {
  try {
    if (!fs.existsSync(INDEX_PATH)) return [];
    const lines = fs.readFileSync(INDEX_PATH, 'utf8').split(/\r?\n/).filter((l) => l.trim().length > 0);
    const out: PackageEntry[] = [];
    for (const line of lines) {
      try {
        out.push(JSON.parse(line) as PackageEntry);
      } catch {
        // 손상된 라인은 건너뛰어 가용성 보장
      }
    }
    return out;
  } catch {
    return [];
  }
}

function jsonResponse(data: unknown, status = 200): Response {
  return new Response(JSON.stringify(data, null, 2), {
    status,
    headers: { 'Content-Type': 'application/json; charset=utf-8' }
  });
}

async function handlePublish(req: Request): Promise<Response> {
  try {
    const raw = await req.text();
    if (raw.length > MAX_PUBLISH_BYTES) {
      return jsonResponse({ ok: false, error: '패키지 크기가 허용 상한(512KB)을 초과했습니다.' }, 413);
    }
    const payload = JSON.parse(raw) as Partial<PackageEntry> & { source?: string };
    const name = String(payload.name ?? '');
    const version = String(payload.version ?? '');
    const sha256 = String(payload.sha256 ?? '');
    const pk = String(payload.pk ?? '');
    const sig = String(payload.sig ?? '');
    const source = String(payload.source ?? '');
    const description = String(payload.description ?? '').slice(0, 200);

    if (!SAFE_NAME_RE.test(name) || !SAFE_VER_RE.test(version)) {
      return jsonResponse({ ok: false, error: '올바르지 않은 패키지 이름 또는 SemVer 버전 형식입니다.' }, 400);
    }
    if (sha256.length !== 64 || !SAFE_HEX_RE.test(sha256) || pk.length !== 64 || !SAFE_HEX_RE.test(pk) || sig.length !== 128 || !SAFE_HEX_RE.test(sig)) {
      return jsonResponse({ ok: false, error: 'SHA-256 또는 RFC 8032 Ed25519 서명 형식이 올바르지 않습니다.' }, 400);
    }
    if (!source) {
      return jsonResponse({ ok: false, error: '패키지 소스 본문이 비어 있습니다.' }, 400);
    }

    const pkgDir = path.join(PACKAGES_DIR, name, version);
    fs.mkdirSync(pkgDir, { recursive: true });
    const relPath = `registry/packages/${name}/${version}/${name}.sn`;
    fs.writeFileSync(path.join(pkgDir, `${name}.sn`), source, 'utf8');

    const entry: PackageEntry = { name, version, sha256, pk, sig, path: relPath, description };
    fs.appendFileSync(INDEX_PATH, JSON.stringify(entry) + '\n', 'utf8');
    return jsonResponse({ ok: true, entry }, 201);
  } catch (err: any) {
    return jsonResponse({ ok: false, error: `패키지 게시 처리 중 오류가 발생했습니다: ${err?.message ?? '알 수 없는 오류'}` }, 400);
  }
}

export function startRegistryServer(port = REGISTRY_PORT) {
  return Bun.serve({
    port,
    async fetch(req: Request): Promise<Response> {
      try {
        const url = new URL(req.url);
        if (req.method === 'GET' && url.pathname === '/health') {
          return jsonResponse({ ok: true, service: 'synapse-registry', version: '4.6.0' });
        }
        if (req.method === 'GET' && url.pathname === '/index.jsonl') {
          const text = fs.existsSync(INDEX_PATH) ? fs.readFileSync(INDEX_PATH, 'utf8') : '';
          return new Response(text, { status: 200, headers: { 'Content-Type': 'application/x-ndjson; charset=utf-8' } });
        }
        if (req.method === 'GET' && url.pathname === '/api/v1/search') {
          const q = (url.searchParams.get('q') ?? '').toLowerCase();
          const all = loadIndex();
          const matched = q ? all.filter((p) => p.name.toLowerCase().includes(q) || (p.description ?? '').toLowerCase().includes(q)) : all;
          return jsonResponse({ ok: true, count: matched.length, packages: matched });
        }
        if (req.method === 'GET' && url.pathname.startsWith('/api/v1/packages/')) {
          const name = url.pathname.slice('/api/v1/packages/'.length);
          if (!SAFE_NAME_RE.test(name)) {
            return jsonResponse({ ok: false, error: '유효하지 않은 패키지 이름입니다.' }, 400);
          }
          const versions = loadIndex().filter((p) => p.name === name);
          if (versions.length === 0) {
            return jsonResponse({ ok: false, error: '해당 패키지를 레지스트리에서 찾을 수 없습니다.' }, 404);
          }
          return jsonResponse({ ok: true, name, versions });
        }
        if (req.method === 'GET' && url.pathname.startsWith('/packages/')) {
          const parts = url.pathname.slice('/packages/'.length).split('/');
          if (parts.length !== 3 || !SAFE_NAME_RE.test(parts[0]) || !SAFE_VER_RE.test(parts[1]) || !/^[a-zA-Z0-9._-]+$/.test(parts[2])) {
            return jsonResponse({ ok: false, error: '허용되지 않은 패키지 파일 경로입니다.' }, 400);
          }
          const target = path.join(PACKAGES_DIR, parts[0], parts[1], parts[2]);
          if (!fs.existsSync(target)) {
            return jsonResponse({ ok: false, error: '요청한 패키지 파일이 존재하지 않습니다.' }, 404);
          }
          return new Response(fs.readFileSync(target, 'utf8'), { status: 200, headers: { 'Content-Type': 'text/plain; charset=utf-8' } });
        }
        if (req.method === 'POST' && url.pathname === '/api/v1/publish') {
          return await handlePublish(req);
        }
        return jsonResponse({ ok: false, error: '지원하지 않는 레지스트리 경로입니다.' }, 404);
      } catch (err: any) {
        return jsonResponse({ ok: false, error: `레지스트리 서버 내부 오류: ${err?.message ?? '알 수 없는 오류'}` }, 500);
      }
    }
  });
}

if (import.meta.main) {
  startRegistryServer(REGISTRY_PORT);
}
