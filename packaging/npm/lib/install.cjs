'use strict';

const { ensureBinary, selectTargetKey } = require('./resolver.cjs');

async function runPostinstall() {
  if (process.env.SYNAPSE_SKIP_POSTINSTALL === '1') {
    return;
  }

  const targetKey = selectTargetKey();
  if (!targetKey) {
    process.stderr.write(
      `[synapse-lang] 안내: ${process.platform}/${process.arch} 사전 빌드 바이너리가 없어 postinstall 다운로드를 건너뜁니다.\n`
    );
    return;
  }

  try {
    await ensureBinary({ targetKey, quiet: false });
  } catch (err) {
    // 오프라인 설치 등에서는 설치 자체를 실패시키지 않고 최초 실행 시 지연 다운로드되도록 허용
    process.stderr.write(
      `[synapse-lang] 경고: 초기 바이너리 사전 다운로드를 건너뜁니다 (${err.message}). 첫 snc 실행 시 자동 재시도합니다.\n`
    );
  }
}

runPostinstall();
