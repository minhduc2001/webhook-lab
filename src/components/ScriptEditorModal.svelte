<script lang="ts" module>
  export const DEFAULT_SCRIPT = `// Biến có sẵn:
//   request  : { method, path, query, headers, body, json, ip, header(name) }
//   response : { status, headers, body }  ← đã điền sẵn phản hồi mặc định / theo quy tắc
//   context  : { endpoint: { id, name, slug }, rule }
//   crypto   : sha256, hmacSha256, aesEncrypt, aesDecrypt, randomBytes, uuid...
//   encoding : base64Encode/Decode, hexEncode/Decode, convert
//   console  : log, warn, error  (xem ở tab Phản Hồi của request)
// Sửa trực tiếp \`response\`, hoặc return { status, headers, body }.
// body là object sẽ tự JSON.stringify.

const data = request.json || {};

response.body = {
  received: true,
  id: data.id ?? null,
  method: request.method,
};
`;
</script>

<script lang="ts">
  import { api } from '../lib/api';
  import type { ScriptOutcome, ScriptRequest, ScriptResponse } from '../types';
  import Icons from './Icons.svelte';

  let {
    isOpen,
    code,
    sampleRequest,
    baseResponse,
    onApply,
    onClose,
  } = $props<{
    isOpen: boolean;
    code: string;
    sampleRequest: ScriptRequest;
    baseResponse: ScriptResponse;
    onApply: (code: string) => void;
    onClose: () => void;
  }>();

  let draft = $state('');
  let reqMethod = $state('POST');
  let reqPath = $state('/wh/test');
  let reqHeaders = $state('{}');
  let reqQuery = $state('{}');
  let reqBody = $state('');
  let sideTab = $state<'request' | 'result' | 'docs'>('request');
  let running = $state(false);
  let outcome = $state<ScriptOutcome | null>(null);
  let inputError = $state('');

  let textareaEl = $state<HTMLTextAreaElement | null>(null);
  let gutterEl = $state<HTMLDivElement | null>(null);

  const editorVars = [
    { name: 'request', desc: 'Request vừa nhận: method, path, query, headers, body, json, ip, header(name)' },
    { name: 'response', desc: 'Phản hồi sẽ trả về: status, headers, body (sửa trực tiếp hoặc return)' },
    { name: 'context', desc: 'endpoint { id, name, slug }, rule (tên quy tắc khớp)' },
    { name: 'crypto', desc: 'sha256/sha1/sha512/md5, hmacSha256, aesEncrypt/aesDecrypt, randomBytes, uuid' },
    { name: 'encoding', desc: 'base64Encode/Decode, base64UrlEncode/Decode, hexEncode/Decode, convert' },
    { name: 'console', desc: 'log/info/warn/error — log lưu cùng request' },
  ];

  const lineCount = $derived(draft.split('\n').length);
  const dirty = $derived(draft !== code);

  $effect(() => {
    if (isOpen) {
      draft = code;
      reqMethod = sampleRequest.method;
      reqPath = sampleRequest.path;
      reqHeaders = JSON.stringify(sampleRequest.headers ?? {}, null, 2);
      reqQuery = JSON.stringify(sampleRequest.query ?? {}, null, 2);
      reqBody = prettyMaybe(sampleRequest.body);
      outcome = null;
      inputError = '';
      sideTab = 'request';
      queueMicrotask(() => textareaEl?.focus());
    }
  });

  function prettyMaybe(s: string): string {
    try {
      return JSON.stringify(JSON.parse(s), null, 2);
    } catch {
      return s;
    }
  }

  const snippets: { name: string; code: string }[] = [
    { name: 'Mẫu cơ bản', code: DEFAULT_SCRIPT },
    {
      name: 'Echo lại request',
      code: `response.body = {
  method: request.method,
  path: request.path,
  query: request.query,
  headers: request.headers,
  body: request.json ?? request.body,
};
`,
    },
    {
      name: 'Mã hoá AES-256-CBC',
      code: `// Key 32 byte, IV 16 byte (mặc định dạng utf8; dùng keyEncoding/ivEncoding: 'hex' | 'base64')
const KEY = '0123456789abcdef0123456789abcdef';
const iv = crypto.randomBytes(16, 'hex');

const payload = JSON.stringify({ ok: true, orderId: request.json?.orderId ?? null });
const encrypted = crypto.aesEncrypt(payload, KEY, { mode: 'cbc', iv, ivEncoding: 'hex' });

console.log('iv =', iv);
response.body = { data: encrypted, iv };
`,
    },
    {
      name: 'Mã hoá AES-256-GCM',
      code: `// GCM: IV 12 byte, kết quả = ciphertext + tag (16 byte cuối)
const KEY = '0123456789abcdef0123456789abcdef';
const nonce = crypto.randomBytes(12, 'base64');

const encrypted = crypto.aesEncrypt(request.body, KEY, {
  mode: 'gcm', iv: nonce, ivEncoding: 'base64', outputEncoding: 'base64',
});

response.body = { cipher: encrypted, nonce };
`,
    },
    {
      name: 'Giải mã body request',
      code: `// Giả sử request gửi { data: <base64>, iv: <hex> }
const KEY = '0123456789abcdef0123456789abcdef';
const { data, iv } = request.json || {};

const plain = crypto.aesDecrypt(data, KEY, { mode: 'cbc', iv, ivEncoding: 'hex' });
console.log('decrypted:', plain);

response.body = { decrypted: JSON.parse(plain) };
`,
    },
    {
      name: 'Ký HMAC-SHA256 phản hồi',
      code: `const SECRET = 'my-secret';
const body = JSON.stringify({ status: 'ok', ts: Date.now() });

response.headers['X-Signature'] = crypto.hmacSha256(SECRET, body, 'hex');
response.body = body;
`,
    },
    {
      name: 'Xác thực chữ ký request',
      code: `const SECRET = 'my-secret';
const sig = request.header('x-signature');
const expected = crypto.hmacSha256(SECRET, request.body, 'hex');

if (sig !== expected) {
  return { status: 401, body: { error: 'invalid signature', expected } };
}
response.body = { ok: true };
`,
    },
    {
      name: 'Trả lời theo giá trị trong body',
      code: `const type = request.json?.type;

switch (type) {
  case 'payment.success':
    return { status: 200, body: { handled: true } };
  case 'payment.failed':
    return { status: 422, body: { error: 'payment failed' } };
  default:
    return { status: 400, body: { error: 'unknown type', type } };
}
`,
    },
  ];

  function insertSnippet(e: Event) {
    const sel = e.currentTarget as HTMLSelectElement;
    const sn = snippets[Number(sel.value)];
    sel.value = '';
    if (!sn) return;
    const isPristine = !draft.trim() || snippets.some((x) => x.code.trim() === draft.trim());
    if (!isPristine && !confirm('Thay nội dung hiện tại bằng mẫu này?')) return;
    draft = sn.code;
    textareaEl?.focus();
  }

  function syncScroll() {
    if (gutterEl && textareaEl) gutterEl.scrollTop = textareaEl.scrollTop;
  }

  function replaceRange(start: number, end: number, text: string, caret: number) {
    const ta = textareaEl!;
    draft = draft.slice(0, start) + text + draft.slice(end);
    queueMicrotask(() => {
      ta.selectionStart = ta.selectionEnd = caret;
    });
  }

  function handleEditorKey(e: KeyboardEvent) {
    const ta = e.currentTarget as HTMLTextAreaElement;
    const { selectionStart: start, selectionEnd: end } = ta;

    if (e.key === 'Tab') {
      e.preventDefault();
      const lineStart = draft.lastIndexOf('\n', start - 1) + 1;
      if (e.shiftKey) {
        if (draft.startsWith('  ', lineStart)) {
          replaceRange(lineStart, lineStart + 2, '', Math.max(lineStart, start - 2));
        }
      } else {
        replaceRange(start, end, '  ', start + 2);
      }
    } else if (e.key === 'Enter' && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      const lineStart = draft.lastIndexOf('\n', start - 1) + 1;
      const indent = /^[ \t]*/.exec(draft.slice(lineStart, start))![0];
      const prev = draft.slice(lineStart, start).trimEnd();
      const extra = /[{[(]$/.test(prev) ? '  ' : '';
      const text = '\n' + indent + extra;
      replaceRange(start, end, text, start + text.length);
    }
  }

  function handleGlobalKey(e: KeyboardEvent) {
    e.stopPropagation();
    if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') {
      e.preventDefault();
      runTest();
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 's') {
      e.preventDefault();
      onApply(draft);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      requestClose();
    }
  }

  function requestClose() {
    if (dirty && !confirm('Đóng mà không áp dụng thay đổi của script?')) return;
    onClose();
  }

  function parseObj(label: string, text: string): Record<string, string> {
    const t = text.trim();
    if (!t) return {};
    let v: unknown;
    try {
      v = JSON.parse(t);
    } catch {
      throw new Error(`${label} phải là JSON object hợp lệ`);
    }
    if (!v || typeof v !== 'object' || Array.isArray(v)) throw new Error(`${label} phải là JSON object`);
    const out: Record<string, string> = {};
    for (const [k, val] of Object.entries(v as Record<string, unknown>)) {
      out[label === 'Headers' ? k.toLowerCase() : k] = typeof val === 'string' ? val : JSON.stringify(val);
    }
    return out;
  }

  async function runTest() {
    if (running) return;
    inputError = '';
    let request: ScriptRequest;
    try {
      request = {
        method: reqMethod,
        path: reqPath,
        headers: parseObj('Headers', reqHeaders),
        query: parseObj('Query', reqQuery),
        body: reqBody,
        ip: sampleRequest.ip || '127.0.0.1',
      };
    } catch (err) {
      inputError = (err as Error).message;
      sideTab = 'request';
      return;
    }
    running = true;
    try {
      outcome = await api.testResponseScript(draft, request, baseResponse);
    } catch (err) {
      outcome = { response: baseResponse, logs: [], error: String(err), duration_ms: 0 };
    } finally {
      running = false;
      sideTab = 'result';
    }
  }

  function statusColor(s: number) {
    if (s >= 500) return '#f87171';
    if (s >= 400) return '#fbbf24';
    if (s >= 300) return '#60a5fa';
    return '#34d399';
  }
</script>

{#if isOpen}
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <div class="se-overlay" role="dialog" aria-modal="true" aria-label="Trình soạn Response Script" tabindex="-1" onkeydown={handleGlobalKey}>
    <div class="se-card">
      <header class="se-header">
        <div class="se-title">
          <Icons name="code" size={15} color="#a78bfa" />
          <span>Response Script</span>
          <span class="se-lang">JavaScript</span>
          {#if dirty}<span class="se-dirty" title="Có thay đổi chưa áp dụng">●</span>{/if}
        </div>

        <div class="se-actions">
          <select class="form-select se-snippet" onchange={insertSnippet} value="">
            <option value="" disabled>Chèn mẫu…</option>
            {#each snippets as sn, i}
              <option value={String(i)}>{sn.name}</option>
            {/each}
          </select>
          <button class="se-btn run" onclick={runTest} disabled={running} title="Ctrl+Enter">
            <Icons name="play" size={12} />
            <span>{running ? 'Đang chạy…' : 'Chạy thử'}</span>
            <kbd>Ctrl+↵</kbd>
          </button>
          <button class="se-btn apply" onclick={() => onApply(draft)} title="Ctrl+S">
            <Icons name="check" size={12} />
            <span>Áp dụng</span>
          </button>
          <button class="btn-close" onclick={requestClose} title="Đóng (Esc)">
            <Icons name="x" size={16} />
          </button>
        </div>
      </header>

      <div class="se-body">
        <!-- Editor -->
        <div class="se-editor-col">
        <div class="se-vars">
          <span class="se-vars-label">Biến có sẵn:</span>
          {#each editorVars as v}
            <button type="button" class="se-var" title={v.desc} onclick={() => (sideTab = 'docs')}>{v.name}</button>
          {/each}
          <button type="button" class="se-vars-more" onclick={() => (sideTab = 'docs')}>Xem tài liệu →</button>
        </div>
        <div class="se-editor">
          <div class="se-gutter" bind:this={gutterEl} aria-hidden="true">
            {#each { length: lineCount } as _, i}
              <div>{i + 1}</div>
            {/each}
          </div>
          <textarea
            bind:this={textareaEl}
            bind:value={draft}
            class="se-code"
            spellcheck="false"
            autocomplete="off"
            onscroll={syncScroll}
            onkeydown={handleEditorKey}
            placeholder="// Viết JavaScript ở đây…"
          ></textarea>
        </div>
        </div>

        <!-- Side panel -->
        <aside class="se-side">
          <nav class="se-tabs">
            <button class:active={sideTab === 'request'} onclick={() => (sideTab = 'request')}>Request mẫu</button>
            <button class:active={sideTab === 'result'} onclick={() => (sideTab = 'result')}>
              Kết quả
              {#if outcome}
                <span class="dot" style="background: {outcome.error ? '#f87171' : '#34d399'}"></span>
              {/if}
            </button>
            <button class:active={sideTab === 'docs'} onclick={() => (sideTab = 'docs')}>Tài liệu API</button>
          </nav>

          <div class="se-side-body">
            {#if sideTab === 'request'}
              <p class="hint">Dùng để chạy thử. Mặc định lấy request gần nhất của endpoint.</p>
              {#if inputError}<div class="err-box">{inputError}</div>{/if}
              <div class="row-2">
                <label class="fld">
                  <span>Method</span>
                  <select class="form-select" bind:value={reqMethod}>
                    {#each ['POST', 'GET', 'PUT', 'PATCH', 'DELETE'] as m}<option>{m}</option>{/each}
                  </select>
                </label>
                <label class="fld grow">
                  <span>Path</span>
                  <input class="form-input mono" bind:value={reqPath} />
                </label>
              </div>
              <label class="fld">
                <span>Headers (JSON)</span>
                <textarea class="form-textarea" rows="5" spellcheck="false" bind:value={reqHeaders}></textarea>
              </label>
              <label class="fld">
                <span>Query (JSON)</span>
                <textarea class="form-textarea" rows="2" spellcheck="false" bind:value={reqQuery}></textarea>
              </label>
              <label class="fld grow-v">
                <span>Body</span>
                <textarea class="form-textarea fill" spellcheck="false" bind:value={reqBody}></textarea>
              </label>
            {:else if sideTab === 'result'}
              {#if !outcome}
                <p class="hint">Bấm <b>Chạy thử</b> (Ctrl+Enter) để xem phản hồi script tạo ra.</p>
              {:else}
                <div class="res-summary">
                  <span class="res-status" style="color: {statusColor(outcome.response.status)}">
                    {outcome.response.status}
                  </span>
                  <span class="res-time">{outcome.duration_ms} ms</span>
                </div>
                {#if outcome.error}
                  <div class="err-box"><pre>{outcome.error}</pre></div>
                {/if}
                {#if outcome.logs.length}
                  <div class="sub">Console</div>
                  <pre class="out logs">{outcome.logs.join('\n')}</pre>
                {/if}
                <div class="sub">Headers</div>
                <pre class="out">{Object.entries(outcome.response.headers).map(([k, v]) => `${k}: ${v}`).join('\n') || '—'}</pre>
                <div class="sub">Body</div>
                <pre class="out body">{prettyMaybe(outcome.response.body) || '<rỗng>'}</pre>
              {/if}
            {:else}
              <div class="docs">
                <h4>Biến có sẵn</h4>
                <pre>{`request.method      // 'POST'
request.path        // '/wh/my-hook'
request.query       // { a: '1' }
request.headers     // key viết thường
request.header('X-Token')
request.body        // chuỗi gốc
request.json        // body đã parse, hoặc null
request.ip

response.status     // sửa được
response.headers    // object
response.body       // string hoặc object

context.endpoint    // { id, name, slug }
context.rule        // tên quy tắc khớp / null`}</pre>

                <h4>Trả về</h4>
                <pre>{`return { status: 201, body: {...} };
return 'plain text';   // chỉ đổi body`}</pre>

                <h4>crypto</h4>
                <pre>{`crypto.sha256(data, out='hex', in='utf8')
crypto.sha1 / sha512 / md5 / hash(alg, …)
crypto.hmacSha256(key, data, out='hex')
crypto.hmac('sha512', key, data, out)
crypto.aesEncrypt(text, key, {
  mode: 'cbc' | 'gcm' | 'ecb',  // mặc định cbc
  iv, aad,
  keyEncoding, ivEncoding,       // utf8 | hex | base64
  inputEncoding: 'utf8',
  outputEncoding: 'base64',
})
crypto.aesDecrypt(cipher, key, {...})
crypto.randomBytes(16, 'hex')
crypto.uuid()`}</pre>

                <h4>encoding</h4>
                <pre>{`encoding.base64Encode / base64Decode
encoding.base64UrlEncode / base64UrlDecode
encoding.hexEncode / hexDecode
encoding.convert(s, 'hex', 'base64')
btoa / atob, JSON, Date, Math…`}</pre>

                <h4>Lưu ý</h4>
                <ul>
                  <li>Script chạy đồng bộ, tối đa 2 giây, không có <code>fetch</code>.</li>
                  <li>Encoding hỗ trợ: utf8, hex, base64, base64url, latin1.</li>
                  <li>AES-GCM: IV 12 byte, kết quả gồm ciphertext + tag 16 byte.</li>
                  <li>Lỗi script → trả 500 và log hiện ở tab Phản Hồi của request.</li>
                  <li><code>console.log</code> được lưu cùng request.</li>
                </ul>
              </div>
            {/if}
          </div>
        </aside>
      </div>
    </div>
  </div>
{/if}

<style>
  .se-overlay {
    position: fixed;
    inset: 0;
    z-index: 120;
    background: rgba(0, 0, 0, 0.75);
    backdrop-filter: blur(3px);
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .se-card {
    width: 96vw;
    height: 92vh;
    background: var(--bg-panel);
    border: 1px solid var(--border-medium);
    border-radius: 10px;
    box-shadow: var(--shadow-lg);
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .se-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 8px 12px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .se-title {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
    font-weight: 700;
    color: var(--text-main);
  }

  .se-lang {
    font-size: 10px;
    font-weight: 600;
    padding: 1px 6px;
    border-radius: 4px;
    background: rgba(250, 204, 21, 0.12);
    color: #facc15;
  }

  .se-dirty {
    color: #fbbf24;
    font-size: 12px;
  }

  .se-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .se-snippet {
    min-width: 190px;
  }

  .se-btn {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 11px;
    border-radius: 6px;
    font-size: 11.5px;
    font-weight: 600;
    cursor: pointer;
    border: 1px solid var(--border-medium);
    background: rgba(255, 255, 255, 0.05);
    color: var(--text-main);
  }

  .se-btn:disabled {
    opacity: 0.6;
    cursor: default;
  }

  .se-btn.run {
    border-color: rgba(16, 185, 129, 0.4);
    background: rgba(16, 185, 129, 0.12);
    color: #34d399;
  }

  .se-btn.apply {
    border-color: rgba(59, 130, 246, 0.5);
    background: var(--color-primary);
    color: #fff;
  }

  .se-btn kbd {
    font-family: var(--font-mono);
    font-size: 9.5px;
    opacity: 0.7;
  }

  .btn-close {
    background: transparent;
    border: none;
    color: var(--text-muted);
    cursor: pointer;
    display: flex;
    padding: 4px;
    border-radius: 4px;
  }

  .btn-close:hover {
    background: rgba(255, 255, 255, 0.1);
    color: var(--text-main);
  }

  .se-body {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(340px, 34%);
  }

  /* Editor */
  .se-editor-col {
    display: flex;
    flex-direction: column;
    min-height: 0;
    min-width: 0;
    border-right: 1px solid var(--border-subtle);
  }

  .se-vars {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    padding: 6px 12px;
    border-bottom: 1px solid var(--border-subtle);
    background: rgba(139, 92, 246, 0.05);
  }

  .se-vars-label {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-muted);
  }

  .se-var {
    font-family: var(--font-mono);
    font-size: 11px;
    padding: 2px 7px;
    border-radius: 4px;
    background: rgba(139, 92, 246, 0.15);
    border: 1px solid rgba(139, 92, 246, 0.35);
    color: #ddd6fe;
    cursor: pointer;
  }

  .se-var:hover {
    background: rgba(139, 92, 246, 0.3);
  }

  .se-vars-more {
    margin-left: auto;
    background: transparent;
    border: none;
    color: #a78bfa;
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
  }

  .se-editor {
    flex: 1;
    display: flex;
    min-height: 0;
    background: var(--bg-input);
  }

  .se-gutter,
  .se-code {
    font-family: var(--font-mono);
    font-size: 13px;
    line-height: 20px;
    padding-top: 12px;
    padding-bottom: 12px;
  }

  .se-gutter {
    flex-shrink: 0;
    min-width: 46px;
    padding-left: 8px;
    padding-right: 10px;
    text-align: right;
    color: var(--text-dim);
    opacity: 0.6;
    overflow: hidden;
    user-select: none;
    border-right: 1px solid var(--border-subtle);
  }

  .se-code {
    flex: 1;
    min-width: 0;
    resize: none;
    border: none;
    outline: none;
    background: transparent;
    color: #e2e8f0;
    padding-left: 14px;
    padding-right: 14px;
    white-space: pre;
    overflow: auto;
    tab-size: 2;
  }

  /* Side */
  .se-side {
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .se-tabs {
    display: flex;
    border-bottom: 1px solid var(--border-subtle);
  }

  .se-tabs button {
    flex: 1;
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 8px 6px;
    font-size: 11.5px;
    font-weight: 600;
    background: transparent;
    border: none;
    border-bottom: 2px solid transparent;
    color: var(--text-muted);
    cursor: pointer;
  }

  .se-tabs button.active {
    color: var(--text-main);
    border-bottom-color: var(--color-primary);
  }

  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
  }

  .se-side-body {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding: 10px 12px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .hint {
    margin: 0;
    font-size: 11px;
    color: var(--text-dim);
  }

  .row-2 {
    display: flex;
    gap: 8px;
  }

  .fld {
    display: flex;
    flex-direction: column;
    gap: 3px;
    font-size: 10.5px;
    font-weight: 600;
    color: var(--text-muted);
  }

  .fld.grow {
    flex: 1;
  }

  .fld.grow-v {
    flex: 1;
    min-height: 160px;
  }

  .fld .fill {
    flex: 1;
    resize: none;
  }

  .mono {
    font-family: var(--font-mono);
  }

  .err-box {
    padding: 8px 10px;
    border-radius: 6px;
    background: rgba(239, 68, 68, 0.1);
    border: 1px solid rgba(239, 68, 68, 0.35);
    color: #fca5a5;
    font-size: 11px;
  }

  .err-box pre {
    margin: 0;
    white-space: pre-wrap;
    word-break: break-word;
    font-family: var(--font-mono);
  }

  .res-summary {
    display: flex;
    align-items: baseline;
    gap: 10px;
  }

  .res-status {
    font-family: var(--font-mono);
    font-size: 20px;
    font-weight: 700;
  }

  .res-time {
    font-size: 11px;
    color: var(--text-dim);
  }

  .sub {
    font-size: 10.5px;
    font-weight: 700;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--text-dim);
  }

  .out {
    margin: 0;
    padding: 8px 10px;
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    font-family: var(--font-mono);
    font-size: 11.5px;
    color: var(--text-main);
    white-space: pre-wrap;
    word-break: break-word;
  }

  .out.logs {
    color: #a5b4fc;
  }

  .docs h4 {
    margin: 6px 0 4px;
    font-size: 11px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: #93c5fd;
  }

  .docs pre {
    margin: 0;
    padding: 8px 10px;
    background: var(--bg-input);
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    font-family: var(--font-mono);
    font-size: 11px;
    color: var(--text-main);
    white-space: pre-wrap;
  }

  .docs ul {
    margin: 0;
    padding-left: 18px;
    font-size: 11.5px;
    color: var(--text-muted);
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .docs code {
    font-family: var(--font-mono);
    color: #fcd34d;
  }

  @media (max-width: 900px) {
    .se-body {
      grid-template-columns: 1fr;
      grid-template-rows: minmax(0, 1fr) minmax(0, 1fr);
    }
  }
</style>
