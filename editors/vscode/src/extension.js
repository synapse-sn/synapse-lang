const vscode = require('vscode');
const cp = require('child_process');
const path = require('path');
const fs = require('fs');

let proc = null;
let nextId = 1;
const pending = new Map();
let recvBuf = Buffer.alloc(0);
let diagCollection = null;
let outputChannel = null;
let restartCount = 0;
let isShuttingDown = false;
const changeTimers = new Map();

function resolveSncPath() {
  const cfg = vscode.workspace.getConfiguration('synapse');
  const configured = cfg.get('sncPath', 'snc');
  if (configured && configured !== 'snc') return configured;
  const folders = vscode.workspace.workspaceFolders || [];
  const exeName = process.platform === 'win32' ? 'snc.exe' : 'snc';
  for (const f of folders) {
    const c1 = path.join(f.uri.fsPath, 'lang', 'bin', exeName);
    if (fs.existsSync(c1)) return c1;
    const c2 = path.join(f.uri.fsPath, 'bin', exeName);
    if (fs.existsSync(c2)) return c2;
  }
  return exeName;
}

function sendRaw(obj) {
  if (!proc || !proc.stdin || proc.killed) return;
  const body = Buffer.from(JSON.stringify(obj), 'utf8');
  const hdr = Buffer.from(`Content-Length: ${body.length}\r\n\r\n`, 'utf8');
  proc.stdin.write(Buffer.concat([hdr, body]));
}

function sendRequest(method, params) {
  return new Promise((resolve) => {
    if (!proc || proc.killed) return resolve(null);
    const id = nextId++;
    pending.set(id, resolve);
    sendRaw({ jsonrpc: '2.0', id, method, params });
    setTimeout(() => {
      if (pending.has(id)) {
        pending.delete(id);
        resolve(null);
      }
    }, 5000);
  });
}

function sendNotification(method, params) {
  sendRaw({ jsonrpc: '2.0', method, params });
}

function handleMessage(msg) {
  if (msg.id !== undefined && pending.has(msg.id)) {
    const fn = pending.get(msg.id);
    pending.delete(msg.id);
    fn(msg.result);
    return;
  }
  if (msg.method === 'textDocument/publishDiagnostics' && msg.params && diagCollection) {
    const uri = vscode.Uri.parse(msg.params.uri);
    const diags = (msg.params.diagnostics || []).map((d) => {
      const r = new vscode.Range(
        new vscode.Position(d.range.start.line, d.range.start.character),
        new vscode.Position(d.range.end.line, d.range.end.character)
      );
      const item = new vscode.Diagnostic(r, d.message || 'Synapse error', vscode.DiagnosticSeverity.Error);
      item.source = d.source || 'snc-lsp';
      return item;
    });
    diagCollection.set(uri, diags);
  }
}

function onData(chunk) {
  recvBuf = Buffer.concat([recvBuf, chunk]);
  while (true) {
    const sep = recvBuf.indexOf('\r\n\r\n');
    if (sep < 0) break;
    const hdr = recvBuf.slice(0, sep).toString('ascii');
    const m = /Content-Length:\s*(\d+)/i.exec(hdr);
    if (!m) {
      recvBuf = recvBuf.slice(sep + 4);
      continue;
    }
    const len = parseInt(m[1], 10);
    if (recvBuf.length < sep + 4 + len) break;
    const body = recvBuf.slice(sep + 4, sep + 4 + len).toString('utf8');
    recvBuf = recvBuf.slice(sep + 4 + len);
    try {
      handleMessage(JSON.parse(body));
    } catch (_) {}
  }
}

function startLspProcess() {
  const sncBin = resolveSncPath();
  recvBuf = Buffer.alloc(0);
  proc = cp.spawn(sncBin, ['lsp'], { stdio: ['pipe', 'pipe', 'pipe'] });
  proc.stdout.on('data', onData);
  // stderr 파이프 상시 드레인 (OS 64KB 버퍼 포화 데드락 차단)
  proc.stderr.on('data', (chunk) => {
    if (outputChannel) outputChannel.append(chunk.toString('utf8'));
  });
  proc.on('error', (err) => {
    vscode.window.showWarningMessage(`Synapse LSP 실행 실패 (${sncBin}): ${err.message}`);
  });
  proc.on('exit', (code) => {
    for (const [, resolve] of pending) resolve(null);
    pending.clear();
    if (!isShuttingDown && restartCount < 5) {
      restartCount += 1;
      if (outputChannel) outputChannel.appendLine(`[Synapse LSP] 예기치 않은 종료(code=${code}), 재시작 시도 ${restartCount}/5...`);
      setTimeout(() => {
        if (!isShuttingDown) startLspProcess();
      }, 500 * restartCount);
    }
  });

  sendRequest('initialize', { processId: process.pid, rootUri: null, capabilities: {} }).then(() => {
    restartCount = 0;
    sendNotification('initialized', {});
    for (const doc of vscode.workspace.textDocuments) {
      if (doc.languageId === 'synapse') {
        sendNotification('textDocument/didOpen', {
          textDocument: { uri: doc.uri.toString(), languageId: 'synapse', version: doc.version, text: doc.getText() }
        });
      }
    }
  });
}

function activate(context) {
  isShuttingDown = false;
  outputChannel = vscode.window.createOutputChannel('Synapse Lang LSP');
  diagCollection = vscode.languages.createDiagnosticCollection('synapse');
  context.subscriptions.push(outputChannel, diagCollection);

  startLspProcess();

  context.subscriptions.push(
    vscode.workspace.onDidOpenTextDocument((doc) => {
      if (doc.languageId === 'synapse') {
        sendNotification('textDocument/didOpen', {
          textDocument: { uri: doc.uri.toString(), languageId: 'synapse', version: doc.version, text: doc.getText() }
        });
      }
    }),
    vscode.workspace.onDidChangeTextDocument((ev) => {
      if (ev.document.languageId === 'synapse') {
        const uriStr = ev.document.uri.toString();
        const prev = changeTimers.get(uriStr);
        if (prev) clearTimeout(prev);
        changeTimers.set(uriStr, setTimeout(() => {
          changeTimers.delete(uriStr);
          sendNotification('textDocument/didChange', {
            textDocument: { uri: uriStr, version: ev.document.version },
            contentChanges: [{ text: ev.document.getText() }]
          });
        }, 150));
      }
    }),
    vscode.workspace.onDidCloseTextDocument((doc) => {
      if (doc.languageId === 'synapse') {
        sendNotification('textDocument/didClose', { textDocument: { uri: doc.uri.toString() } });
        diagCollection.delete(doc.uri);
      }
    }),
    vscode.languages.registerHoverProvider('synapse', {
      async provideHover(doc, pos) {
        const res = await sendRequest('textDocument/hover', {
          textDocument: { uri: doc.uri.toString() },
          position: { line: pos.line, character: pos.character }
        });
        if (!res || !res.contents) return null;
        return new vscode.Hover(new vscode.MarkdownString(res.contents.value || String(res.contents)));
      }
    }),
    vscode.languages.registerDefinitionProvider('synapse', {
      async provideDefinition(doc, pos) {
        const res = await sendRequest('textDocument/definition', {
          textDocument: { uri: doc.uri.toString() },
          position: { line: pos.line, character: pos.character }
        });
        if (!res || !res.uri || !res.range) return null;
        return new vscode.Location(
          vscode.Uri.parse(res.uri),
          new vscode.Range(res.range.start.line, res.range.start.character, res.range.end.line, res.range.end.character)
        );
      }
    }),
    vscode.languages.registerCompletionItemProvider('synapse', {
      async provideCompletionItems(doc, pos) {
        const res = await sendRequest('textDocument/completion', {
          textDocument: { uri: doc.uri.toString() },
          position: { line: pos.line, character: pos.character }
        });
        const items = (res && res.items) || [];
        return items.map((it) => new vscode.CompletionItem(it.label, it.kind || vscode.CompletionItemKind.Text));
      }
    }),
    vscode.languages.registerDocumentSymbolProvider('synapse', {
      async provideDocumentSymbols(doc) {
        const res = await sendRequest('textDocument/documentSymbol', {
          textDocument: { uri: doc.uri.toString() }
        });
        if (!Array.isArray(res)) return [];
        return res.map((sym) => {
          const r = new vscode.Range(
            sym.range.start.line, sym.range.start.character,
            sym.range.end.line, sym.range.end.character
          );
          const sr = new vscode.Range(
            sym.selectionRange.start.line, sym.selectionRange.start.character,
            sym.selectionRange.end.line, sym.selectionRange.end.character
          );
          return new vscode.DocumentSymbol(sym.name, '', sym.kind || vscode.SymbolKind.Function, r, sr);
        });
      }
    })
  );
}

function deactivate() {
  isShuttingDown = true;
  for (const t of changeTimers.values()) clearTimeout(t);
  changeTimers.clear();
  if (proc && !proc.killed) {
    sendRequest('shutdown', null).finally(() => {
      sendNotification('exit', null);
      if (proc && !proc.killed) proc.kill();
    });
  }
}

module.exports = { activate, deactivate };
