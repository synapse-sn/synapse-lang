// Synapse Lang 공식 VS Code 확장 클라이언트 (0-Dep 순수 VS Code + Node API)
// - 내장 `snc lsp` stdio JSON-RPC 2.0 직접 브리지 (진단·호버·정의·크로스파일 참조/리네임·자동완성·인레이 힌트·코드 액션)
// - 내장 `snc dap` 라이브 브레이크포인트 DebugAdapterExecutableFactory
// - 원클릭 엄격 Micro-TCB 검증 / 릴리즈 빌드 / 샌드박스 VM 실행

import * as cp from 'child_process';
import * as fs from 'fs';
import * as path from 'path';

// eslint-disable-next-line @typescript-eslint/no-var-requires
const vscode: any = require('vscode');

const DEFAULT_SNC_CMD = 'snc';
const LSP_REQUEST_TIMEOUT_MS = 8000;
const LANGUAGE_ID = 'synapse';
const SEMANTIC_TOKEN_TYPES = ['keyword', 'type', 'function', 'variable', 'number', 'string', 'comment', 'operator', 'macro'];
const SEMANTIC_TOKEN_MODIFIERS = ['declaration', 'readonly'];

interface JsonRpcMessage {
  jsonrpc?: string;
  id?: number;
  method?: string;
  params?: any;
  result?: any;
  error?: any;
}

class SynapseLspClient {
  private proc: cp.ChildProcessWithoutNullStreams | null = null;
  private buffer: Buffer = Buffer.alloc(0);
  private nextId = 1;
  private pending = new Map<number, { resolve: (v: any) => void; reject: (e: Error) => void; timer: NodeJS.Timeout }>();
  private diagnostics: any;
  private output: any;
  private sncPath: string;

  constructor(sncPath: string, diagnostics: any, output: any) {
    this.sncPath = sncPath;
    this.diagnostics = diagnostics;
    this.output = output;
  }

  public start(): void {
    this.stop();
    try {
      this.proc = cp.spawn(this.sncPath, ['lsp'], { stdio: ['pipe', 'pipe', 'pipe'] });
      this.proc.stdout.on('data', (chunk: Buffer) => this.onData(chunk));
      this.proc.stderr.on('data', (chunk: Buffer) => {
        this.output.appendLine(`[snc lsp stderr] ${chunk.toString('utf8').trim()}`);
      });
      this.proc.on('error', (err: Error) => {
        this.output.appendLine(`[Synapse LSP] 실행 실패: ${err.message}`);
        vscode.window.showErrorMessage(`Synapse LSP 서버를 실행할 수 없습니다 (${this.sncPath}): ${err.message}`);
      });
      this.proc.on('exit', (code: number | null) => {
        this.output.appendLine(`[Synapse LSP] 프로세스 종료 (code=${code})`);
        this.rejectAll(new Error(`LSP 프로세스가 종료되었습니다 (code=${code})`));
        this.proc = null;
      });

      this.sendRequest('initialize', {
        processId: process.pid,
        rootUri: vscode.workspace.workspaceFolders?.[0]?.uri?.toString() ?? null,
        capabilities: {}
      }).then(() => {
        this.sendNotification('initialized', {});
        for (const doc of vscode.workspace.textDocuments) {
          if (doc.languageId === LANGUAGE_ID) {
            this.didOpen(doc);
          }
        }
      }).catch((err: Error) => {
        this.output.appendLine(`[Synapse LSP] 초기화 오류: ${err.message}`);
      });
    } catch (err: any) {
      vscode.window.showErrorMessage(`Synapse LSP 시작 중 오류 발생: ${err?.message ?? String(err)}`);
    }
  }

  public stop(): void {
    if (this.proc) {
      try {
        this.sendNotification('exit', {});
        this.proc.kill();
      } catch {
        // 이미 종료된 프로세스 무시
      }
      this.proc = null;
    }
    this.rejectAll(new Error('LSP 서버가 중지되었습니다'));
  }

  private rejectAll(err: Error): void {
    for (const [, p] of this.pending) {
      clearTimeout(p.timer);
      p.reject(err);
    }
    this.pending.clear();
  }

  private sendFrame(payload: JsonRpcMessage): void {
    if (!this.proc || !this.proc.stdin.writable) return;
    const body = Buffer.from(JSON.stringify(payload), 'utf8');
    const header = Buffer.from(`Content-Length: ${body.length}\r\n\r\n`, 'ascii');
    try {
      this.proc.stdin.write(Buffer.concat([header, body]));
    } catch (err: any) {
      this.output.appendLine(`[Synapse LSP] 전송 오류: ${err?.message ?? String(err)}`);
    }
  }

  public sendNotification(method: string, params: any): void {
    this.sendFrame({ jsonrpc: '2.0', method, params });
  }

  public sendRequest(method: string, params: any): Promise<any> {
    if (!this.proc) return Promise.resolve(null);
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        resolve(null);
      }, LSP_REQUEST_TIMEOUT_MS);
      this.pending.set(id, { resolve, reject, timer });
      this.sendFrame({ jsonrpc: '2.0', id, method, params });
    });
  }

  public didOpen(doc: any): void {
    this.sendNotification('textDocument/didOpen', {
      textDocument: { uri: doc.uri.toString(), languageId: LANGUAGE_ID, version: doc.version, text: doc.getText() }
    });
  }

  public didChange(doc: any): void {
    this.sendNotification('textDocument/didChange', {
      textDocument: { uri: doc.uri.toString(), version: doc.version },
      contentChanges: [{ text: doc.getText() }]
    });
  }

  public dispose(): void {
    this.stop();
  }

  public didClose(doc: any): void {
    this.sendNotification('textDocument/didClose', {
      textDocument: { uri: doc.uri.toString() }
    });
    this.diagnostics.delete(doc.uri);
  }

  private onData(chunk: Buffer): void {
    this.buffer = Buffer.concat([this.buffer, chunk]);
    while (true) {
      const sep = this.buffer.indexOf('\r\n\r\n');
      if (sep < 0) break;
      const hdr = this.buffer.slice(0, sep).toString('ascii');
      const m = /Content-Length:\s*(\d+)/i.exec(hdr);
      if (!m) {
        this.buffer = this.buffer.slice(sep + 4);
        continue;
      }
      const len = parseInt(m[1], 10);
      const total = sep + 4 + len;
      if (this.buffer.length < total) break;
      const bodyStr = this.buffer.slice(sep + 4, total).toString('utf8');
      this.buffer = this.buffer.slice(total);
      try {
        this.handleMessage(JSON.parse(bodyStr));
      } catch (err: any) {
        this.output.appendLine(`[Synapse LSP] JSON 파싱 오류: ${err?.message ?? String(err)}`);
      }
    }
  }

  private handleMessage(msg: JsonRpcMessage): void {
    if (typeof msg.id === 'number' && this.pending.has(msg.id)) {
      const p = this.pending.get(msg.id)!;
      this.pending.delete(msg.id);
      clearTimeout(p.timer);
      p.resolve(msg.result ?? null);
      return;
    }
    if (msg.method === 'textDocument/publishDiagnostics' && msg.params?.uri) {
      try {
        const uri = vscode.Uri.parse(msg.params.uri);
        const list = (msg.params.diagnostics || []).map((d: any) => {
          const r = new vscode.Range(
            d.range?.start?.line ?? 0, d.range?.start?.character ?? 0,
            d.range?.end?.line ?? 0, d.range?.end?.character ?? 1
          );
          const sev = d.severity === 2 ? vscode.DiagnosticSeverity.Warning : vscode.DiagnosticSeverity.Error;
          return new vscode.Diagnostic(r, d.message || 'Synapse 오류', sev);
        });
        this.diagnostics.set(uri, list);
      } catch (err: any) {
        this.output.appendLine(`[Synapse LSP] 진단 반영 오류: ${err?.message ?? String(err)}`);
      }
    }
  }
}

function resolveSncPath(): string {
  const cfg = vscode.workspace.getConfiguration('synapse').get('sncPath', DEFAULT_SNC_CMD) as string;
  if (cfg && cfg !== DEFAULT_SNC_CMD) return cfg;
  const ws = vscode.workspace.workspaceFolders?.[0]?.uri?.fsPath;
  if (ws) {
    const localExe = path.join(ws, 'bin', process.platform === 'win32' ? 'snc.exe' : 'snc');
    if (fs.existsSync(localExe)) return localExe;
  }
  return DEFAULT_SNC_CMD;
}

function toVscodeRange(r: any): any {
  return new vscode.Range(
    r?.start?.line ?? 0, r?.start?.character ?? 0,
    r?.end?.line ?? 0, r?.end?.character ?? 0
  );
}

function runSncInTerminal(args: string[], label: string): void {
  const editor = vscode.window.activeTextEditor;
  if (!editor || editor.document.languageId !== LANGUAGE_ID) {
    vscode.window.showWarningMessage('활성화된 .sn 파일이 없습니다.');
    return;
  }
  const snc = resolveSncPath();
  const filePath = editor.document.uri.fsPath;
  const resolvedArgs = args.map((a) => (a === '${file}' ? filePath : a));
  const exec = new vscode.ProcessExecution(snc, resolvedArgs);
  const task = new vscode.Task(
    { type: 'synapse', command: label },
    vscode.TaskScope.Workspace,
    label,
    'Synapse',
    exec
  );
  vscode.tasks.executeTask(task);
}

let lspClient: SynapseLspClient | null = null;

export function activate(context: any): void {
  const output = vscode.window.createOutputChannel('Synapse Lang');
  const diagnostics = vscode.languages.createDiagnosticCollection('synapse');
  context.subscriptions.push(output, diagnostics);

  const sncPath = resolveSncPath();
  const enableLsp = vscode.workspace.getConfiguration('synapse').get('enableLsp', true);

  if (enableLsp) {
    lspClient = new SynapseLspClient(sncPath, diagnostics, output);
    lspClient.start();
  }

  const sel = { scheme: 'file', language: LANGUAGE_ID };

  context.subscriptions.push(
    vscode.workspace.onDidOpenTextDocument((doc: any) => { if (doc.languageId === LANGUAGE_ID) lspClient?.didOpen(doc); }),
    vscode.workspace.onDidChangeTextDocument((e: any) => { if (e.document.languageId === LANGUAGE_ID) lspClient?.didChange(e.document); }),
    vscode.workspace.onDidCloseTextDocument((doc: any) => { if (doc.languageId === LANGUAGE_ID) lspClient?.didClose(doc); }),

    vscode.languages.registerHoverProvider(sel, {
      async provideHover(doc: any, pos: any) {
        const res = await lspClient?.sendRequest('textDocument/hover', {
          textDocument: { uri: doc.uri.toString() }, position: { line: pos.line, character: pos.character }
        });
        if (!res?.contents) return null;
        const val = typeof res.contents === 'string' ? res.contents : (res.contents.value ?? '');
        return val ? new vscode.Hover(new vscode.MarkdownString(val)) : null;
      }
    }),

    vscode.languages.registerDefinitionProvider(sel, {
      async provideDefinition(doc: any, pos: any) {
        const res = await lspClient?.sendRequest('textDocument/definition', {
          textDocument: { uri: doc.uri.toString() }, position: { line: pos.line, character: pos.character }
        });
        if (!res) return null;
        const arr = Array.isArray(res) ? res : [res];
        return arr.filter((x: any) => x?.uri).map((x: any) => new vscode.Location(vscode.Uri.parse(x.uri), toVscodeRange(x.range)));
      }
    }),

    vscode.languages.registerReferenceProvider(sel, {
      async provideReferences(doc: any, pos: any) {
        const res = await lspClient?.sendRequest('textDocument/references', {
          textDocument: { uri: doc.uri.toString() }, position: { line: pos.line, character: pos.character }
        });
        if (!Array.isArray(res)) return [];
        return res.filter((x: any) => x?.uri).map((x: any) => new vscode.Location(vscode.Uri.parse(x.uri), toVscodeRange(x.range)));
      }
    }),

    vscode.languages.registerRenameProvider(sel, {
      async provideRenameEdits(doc: any, pos: any, newName: string) {
        const res = await lspClient?.sendRequest('textDocument/rename', {
          textDocument: { uri: doc.uri.toString() }, position: { line: pos.line, character: pos.character }, newName
        });
        if (!res?.changes) return null;
        const we = new vscode.WorkspaceEdit();
        for (const [uriStr, edits] of Object.entries(res.changes as Record<string, any[]>)) {
          const uri = vscode.Uri.parse(uriStr);
          for (const ed of edits) {
            we.replace(uri, toVscodeRange(ed.range), ed.newText);
          }
        }
        return we;
      }
    }),

    vscode.languages.registerCompletionItemProvider(sel, {
      async provideCompletionItems(doc: any, pos: any) {
        const res = await lspClient?.sendRequest('textDocument/completion', {
          textDocument: { uri: doc.uri.toString() }, position: { line: pos.line, character: pos.character }
        });
        const items = Array.isArray(res) ? res : (res?.items ?? []);
        return items.map((it: any) => new vscode.CompletionItem(it.label, vscode.CompletionItemKind.Function));
      }
    }, '.', ':'),

    vscode.languages.registerInlayHintsProvider(sel, {
      async provideInlayHints(doc: any, range: any) {
        const res = await lspClient?.sendRequest('textDocument/inlayHint', {
          textDocument: { uri: doc.uri.toString() },
          range: {
            start: { line: range.start.line, character: range.start.character },
            end: { line: range.end.line, character: range.end.character }
          }
        });
        if (!Array.isArray(res)) return [];
        return res.map((h: any) => {
          const p = new vscode.Position(h.position?.line ?? 0, h.position?.character ?? 0);
          const hint = new vscode.InlayHint(p, String(h.label ?? ''), vscode.InlayHintKind.Type);
          return hint;
        });
      }
    }),

    vscode.languages.registerDocumentSymbolProvider(sel, {
      async provideDocumentSymbols(doc: any) {
        const res = await lspClient?.sendRequest('textDocument/documentSymbol', {
          textDocument: { uri: doc.uri.toString() }
        });
        if (!Array.isArray(res)) return [];
        return res.map((s: any) => new vscode.DocumentSymbol(
          String(s.name ?? ''),
          '',
          typeof s.kind === 'number' ? s.kind : vscode.SymbolKind.Function,
          toVscodeRange(s.range),
          toVscodeRange(s.selectionRange ?? s.range)
        ));
      }
    }),

    vscode.languages.registerCodeActionsProvider(sel, {
      async provideCodeActions(doc: any, range: any) {
        const res = await lspClient?.sendRequest('textDocument/codeAction', {
          textDocument: { uri: doc.uri.toString() },
          range: {
            start: { line: range.start.line, character: range.start.character },
            end: { line: range.end.line, character: range.end.character }
          }
        });
        if (!Array.isArray(res)) return [];
        return res.map((a: any) => {
          const act = new vscode.CodeAction(a.title || 'Synapse Fix', vscode.CodeActionKind.QuickFix);
          if (a.isPreferred) act.isPreferred = true;
          if (a.edit?.changes) {
            const we = new vscode.WorkspaceEdit();
            for (const [uriStr, edits] of Object.entries(a.edit.changes as Record<string, any[]>)) {
              const uri = vscode.Uri.parse(uriStr);
              for (const ed of edits) {
                we.replace(uri, toVscodeRange(ed.range), String(ed.newText ?? ''));
              }
            }
            act.edit = we;
          }
          return act;
        });
      }
    }),

    vscode.languages.registerSignatureHelpProvider(sel, {
      async provideSignatureHelp(doc: any, pos: any) {
        const res = await lspClient?.sendRequest('textDocument/signatureHelp', {
          textDocument: { uri: doc.uri.toString() },
          position: { line: pos.line, character: pos.character }
        });
        if (!res || !Array.isArray(res.signatures) || res.signatures.length === 0) return null;
        const sh = new vscode.SignatureHelp();
        sh.activeSignature = typeof res.activeSignature === 'number' ? res.activeSignature : 0;
        sh.activeParameter = typeof res.activeParameter === 'number' ? res.activeParameter : 0;
        sh.signatures = res.signatures.map((sig: any) => {
          const info = new vscode.SignatureInformation(String(sig.label ?? ''));
          if (Array.isArray(sig.parameters)) {
            info.parameters = sig.parameters.map((pr: any) => new vscode.ParameterInformation(String(pr.label ?? '')));
          }
          return info;
        });
        return sh;
      }
    }, '(', ','),

    vscode.languages.registerDocumentSemanticTokensProvider(
      sel,
      {
        async provideDocumentSemanticTokens(doc: any) {
          const res = await lspClient?.sendRequest('textDocument/semanticTokens/full', {
            textDocument: { uri: doc.uri.toString() }
          });
          if (!res || !Array.isArray(res.data) || res.data.length === 0) return null;
          return new vscode.SemanticTokens(new Uint32Array(res.data));
        }
      },
      new vscode.SemanticTokensLegend(SEMANTIC_TOKEN_TYPES, SEMANTIC_TOKEN_MODIFIERS)
    ),

    vscode.languages.registerDocumentFormattingEditProvider(sel, {
      async provideDocumentFormattingEdits(doc: any, options: any) {
        const res = await lspClient?.sendRequest('textDocument/formatting', {
          textDocument: { uri: doc.uri.toString() },
          options: {
            tabSize: options?.tabSize ?? 2,
            insertSpaces: options?.insertSpaces ?? true
          }
        });
        if (!Array.isArray(res)) return [];
        return res
          .filter((ed: any) => ed?.range && typeof ed.newText === 'string')
          .map((ed: any) => vscode.TextEdit.replace(toVscodeRange(ed.range), ed.newText));
      }
    }),

    vscode.debug.registerDebugAdapterDescriptorFactory('synapse', {
      createDebugAdapterDescriptor(session: any) {
        const cmd = session?.configuration?.sncPath || resolveSncPath();
        return new vscode.DebugAdapterExecutable(cmd, ['dap']);
      }
    }),

    vscode.commands.registerCommand('synapse.verifyStrict', () => runSncInTerminal(['verify', '${file}', '--strict', '--forbid-unsafe'], 'Verify')),
    vscode.commands.registerCommand('synapse.buildRelease', () => runSncInTerminal(['build', '${file}', '--release'], 'Build')),
    vscode.commands.registerCommand('synapse.buildTrace', () => runSncInTerminal(['build', '${file}', '--release', '--trace', 'snc_trace.json'], 'Trace Build')),
    vscode.commands.registerCommand('synapse.buildHardened', () => runSncInTerminal(['build', '${file}', '--hardened', '--fuel', '10000000'], 'Hardened Build')),
    vscode.commands.registerCommand('synapse.runVm', () => runSncInTerminal(['run', '${file}', '--vm', '--sandbox', '--leak-fail'], 'VM Run')),
    vscode.commands.registerCommand('synapse.formatFile', () => runSncInTerminal(['fmt', '${file}'], 'Format')),
    vscode.commands.registerCommand('synapse.lintFile', () => runSncInTerminal(['lint', '${file}'], 'Lint')),
    vscode.commands.registerCommand('synapse.lintFixFile', () => runSncInTerminal(['lint', '--fix', '${file}'], 'Lint Fix')),
    vscode.commands.registerCommand('synapse.boxRunVm', () => runSncInTerminal(['box', 'run', '--vm', '--leak-fail', '${file}'], 'Box VM')),
    vscode.commands.registerCommand('synapse.restartLsp', () => {
      const freshPath = resolveSncPath();
      lspClient?.stop();
      lspClient = new SynapseLspClient(freshPath, diagnostics, output);
      lspClient.start();
      vscode.window.showInformationMessage('Synapse LSP 3.0 서버를 재시작했습니다.');
    })
  );
}

export function deactivate(): void {
  lspClient?.stop();
  lspClient = null;
}
