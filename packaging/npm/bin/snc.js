#!/usr/bin/env node
'use strict';

const { runSnc } = require('../index.js');

function main() {
  try {
    const result = runSnc(process.argv.slice(2), {
      stdio: 'inherit',
      windowsHide: false
    });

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
