<script lang="ts">
  import { untrack } from 'svelte';
  import type { Endpoint, ScriptRequest, ScriptResponse } from '../types';
  import { api } from '../lib/api';
  import Icons from './Icons.svelte';
  import ScriptEditorModal, { DEFAULT_SCRIPT } from './ScriptEditorModal.svelte';

  let {
    isOpen,
    endpoint,
    onClose,
    onSave,
  } = $props<{
    isOpen: boolean;
    endpoint: Endpoint | null;
    onClose: () => void;
    onSave: (ep: Partial<Endpoint>) => void;
  }>();

  let name = $state('');
  let slug = $state('');
  let allowedMethods = $state<string[]>(['ANY']);
  let defaultStatus = $state(200);
  let defaultContentType = $state('application/json');
  let defaultBody = $state('{\n  "status": "ok",\n  "message": "Webhook processed successfully"\n}');
  let customHeaders = $state<{ key: string; value: string }[]>([]);

  // HTTP Redirect & Forwarding (giống webhook.site)
  let enableRedirect = $state(false);
  let redirectUrl = $state('');
  let redirectStatus = $state(302);

  let enableForward = $state(false);
  let autoForwardUrl = $state('');

  // Chaos & Random Failure
  let enableChaos = $state(false);
  let delayMs = $state(0);
  let errorRatePercent = $state(0);
  let errorStatus = $state(429);
  let errorBody = $state('{\n  "error": "Quá tải request (Rate Limit), vui lòng thử lại sau.",\n  "retry_after": 30\n}');

  // Response Script (JavaScript)
  let enableScript = $state(false);
  let responseScript = $state(DEFAULT_SCRIPT);
  let isScriptEditorOpen = $state(false);
  let sampleRequest = $state<ScriptRequest>({
    method: 'POST', path: '/wh/test', query: {}, headers: {}, body: '', ip: '127.0.0.1',
  });

  const scriptBaseResponse = $derived<ScriptResponse>({
    status: Number(defaultStatus),
    headers: buildHeadersMap(),
    body: defaultBody,
  });

  async function openScriptEditor() {
    const fallback: ScriptRequest = {
      method: allowedMethods.find((m) => m !== 'ANY') ?? 'POST',
      path: `/wh/${slug || 'test'}`,
      query: {},
      headers: { 'content-type': 'application/json', 'user-agent': 'WebhookLab-Tester/1.0' },
      body: '{\n  "id": "evt_123",\n  "type": "payment.success",\n  "orderId": 1001,\n  "amount": 250000\n}',
      ip: '127.0.0.1',
    };
    sampleRequest = fallback;
    if (endpoint) {
      try {
        const last = (await api.getRequests(endpoint.id))[0];
        if (last) {
          sampleRequest = {
            method: last.method,
            path: last.path,
            query: last.query_params ?? {},
            headers: last.headers ?? {},
            body: last.body ?? '',
            ip: last.ip_address,
          };
        }
      } catch {
        // dùng request mẫu mặc định
      }
    }
    isScriptEditorOpen = true;
  }

  // Danh sách biến/đối tượng dùng được trong Response Script (hiển thị cho người dùng)
  const scriptVars = [
    {
      name: 'request',
      desc: 'Request webhook vừa nhận (chỉ đọc)',
      fields: `method, path, ip
query    { key: value }
headers  { key-viết-thường: value }
body     chuỗi gốc
json     body đã parse (hoặc null)
header('X-Token')`,
    },
    {
      name: 'response',
      desc: 'Phản hồi sẽ trả về — đã điền sẵn từ cấu hình phía trên, sửa trực tiếp',
      fields: `status   200
headers  { 'Content-Type': ... }
body     string hoặc object
// hoặc: return { status, headers, body }`,
    },
    {
      name: 'crypto',
      desc: 'Băm, ký HMAC, mã hoá AES, sinh ngẫu nhiên',
      fields: `sha256 / sha1 / sha512 / md5(data, out)
hmacSha256(key, data, out)
aesEncrypt(text, key, { mode, iv })
aesDecrypt(cipher, key, { mode, iv })
randomBytes(n, 'hex'), uuid()`,
    },
    {
      name: 'encoding',
      desc: 'Chuyển đổi base64 / hex',
      fields: `base64Encode / base64Decode
base64UrlEncode / base64UrlDecode
hexEncode / hexDecode
convert(s, 'hex', 'base64')
btoa / atob`,
    },
    {
      name: 'context',
      desc: 'Thông tin endpoint và quy tắc đã khớp',
      fields: `endpoint  { id, name, slug }
rule      tên quy tắc khớp, hoặc null`,
    },
    {
      name: 'console',
      desc: 'Ghi log — xem ở tab Phản Hồi của request',
      fields: `log / info / warn / error`,
    },
  ];

  const availableMethods = ['ANY', 'POST', 'GET', 'PUT', 'PATCH', 'DELETE'];

  // Preset format templates
  const formatPresets = [
    {
      id: 'json',
      name: '{ JSON }',
      type: 'application/json',
      status: 200,
      body: '{\n  "status": "ok",\n  "received": true\n}',
    },
    {
      id: 'text',
      name: 'Văn bản (Text)',
      type: 'text/plain',
      status: 200,
      body: 'OK',
    },
    {
      id: 'xml',
      name: '< XML >',
      type: 'application/xml',
      status: 200,
      body: '<?xml version="1.0" encoding="UTF-8"?>\n<response>\n  <status>ok</status>\n</response>',
    },
    {
      id: 'html',
      name: 'HTML',
      type: 'text/html',
      status: 200,
      body: '<!DOCTYPE html>\n<html>\n<body>\n  <h1>Webhook Nhận Thành Công</h1>\n</body>\n</html>',
    },
    {
      id: 'empty',
      name: '204 Rỗng (No Content)',
      type: 'text/plain',
      status: 204,
      body: '',
    },
    {
      id: 'stripe',
      name: 'Chuẩn Stripe',
      type: 'application/json',
      status: 200,
      body: '{\n  "received": true\n}',
    },
    {
      id: 'github',
      name: 'Chuẩn GitHub',
      type: 'application/json',
      status: 200,
      body: '{\n  "status": "success",\n  "queued": true\n}',
    },
  ];

  $effect(() => {
    if (isOpen) {
      if (endpoint) {
        name = endpoint.name;
        slug = endpoint.slug;
        allowedMethods = endpoint.allowed_methods && endpoint.allowed_methods.length > 0
          ? [...endpoint.allowed_methods]
          : ['ANY'];
        defaultStatus = endpoint.default_status;
        defaultContentType = endpoint.default_content_type;
        defaultBody = endpoint.default_body;
        delayMs = endpoint.delay_ms;
        errorRatePercent = endpoint.error_rate_percent;
        errorStatus = endpoint.error_status;
        errorBody = endpoint.error_body || '{\n  "error": "Mô phỏng lỗi ngẫu nhiên",\n  "status": ' + endpoint.error_status + '\n}';
        enableChaos = endpoint.error_rate_percent > 0 || endpoint.delay_ms > 0;

        enableRedirect = !!(endpoint.redirect_url && endpoint.redirect_url.trim());
        redirectUrl = endpoint.redirect_url || '';
        redirectStatus = endpoint.redirect_status || 302;

        enableForward = !!(endpoint.auto_forward_url && endpoint.auto_forward_url.trim());
        autoForwardUrl = endpoint.auto_forward_url || '';

        enableScript = !!endpoint.script_enabled;
        responseScript = endpoint.response_script?.trim() ? endpoint.response_script : DEFAULT_SCRIPT;

        // Load custom headers
        const hdrs: { key: string; value: string }[] = [];
        for (const [k, v] of Object.entries(endpoint.default_headers || {})) {
          if (!k.toLowerCase().includes('content-type')) {
            hdrs.push({ key: String(k), value: String(v) });
          }
        }
        customHeaders = hdrs;
      } else {
        const randSlug = 'hook-' + Math.random().toString(36).substring(2, 7);
        name = 'Endpoint Mới';
        slug = randSlug;
        allowedMethods = ['POST'];
        defaultStatus = 200;
        defaultContentType = 'application/json';
        defaultBody = '{\n  "status": "ok",\n  "message": "Webhook nhận thành công"\n}';
        customHeaders = [];
        enableRedirect = false;
        redirectUrl = '';
        redirectStatus = 302;
        enableForward = false;
        autoForwardUrl = '';
        enableScript = false;
        responseScript = DEFAULT_SCRIPT;
        enableChaos = false;
        delayMs = 0;
        errorRatePercent = 0;
        errorStatus = 429;
        errorBody = '{\n  "error": "Quá tải request (Rate Limit), vui lòng thử lại sau.",\n  "retry_after": 30\n}';
      }
      showScriptVars = false;
      initialSnapshot = untrack(formSnapshot);
    }
  });

  // Theo dõi thay đổi chưa lưu để không mất dữ liệu khi lỡ tay đóng modal
  let initialSnapshot = $state('');
  let showScriptVars = $state(false);

  function formSnapshot(): string {
    return JSON.stringify([
      name, slug, allowedMethods, defaultStatus, defaultContentType, defaultBody, customHeaders,
      enableRedirect, redirectUrl, redirectStatus, enableForward, autoForwardUrl,
      enableScript, responseScript, enableChaos, delayMs, errorRatePercent, errorStatus, errorBody,
    ]);
  }

  function requestClose() {
    if (formSnapshot() !== initialSnapshot && !confirm('Bạn có thay đổi chưa lưu. Đóng và bỏ các thay đổi này?')) {
      return;
    }
    onClose();
  }

  function toggleMethod(m: string) {
    if (m === 'ANY') {
      allowedMethods = ['ANY'];
      return;
    }

    let current = allowedMethods.filter((item) => item !== 'ANY');
    if (current.includes(m)) {
      current = current.filter((item) => item !== m);
      if (current.length === 0) {
        current = ['ANY'];
      }
    } else {
      current.push(m);
    }
    allowedMethods = current;
  }

  function applyPreset(p: typeof formatPresets[0]) {
    defaultContentType = p.type;
    defaultStatus = p.status;
    defaultBody = p.body;
  }

  function addHeaderRow() {
    customHeaders = [...customHeaders, { key: '', value: '' }];
  }

  function removeHeaderRow(index: number) {
    customHeaders = customHeaders.filter((_, i) => i !== index);
  }

  function buildHeadersMap(): Record<string, string> {
    const headersMap: Record<string, string> = {
      'Content-Type': defaultContentType,
      'X-Powered-By': 'WebhookLab',
    };
    for (const h of customHeaders) {
      if (h.key.trim()) {
        headersMap[h.key.trim()] = h.value.trim();
      }
    }
    return headersMap;
  }

  function handleSubmit() {
    if (!name.trim() || !slug.trim()) return;

    const headersMap = buildHeadersMap();

    onSave({
      id: endpoint ? endpoint.id : undefined,
      name: name.trim(),
      slug: slug.trim().toLowerCase().replace(/[^a-z0-9-_]/g, '-'),
      allowed_methods: allowedMethods,
      default_status: Number(defaultStatus),
      default_content_type: defaultContentType,
      default_body: defaultBody,
      default_headers: headersMap,
      redirect_url: enableRedirect && redirectUrl.trim() ? redirectUrl.trim() : null,
      redirect_status: enableRedirect ? Number(redirectStatus) : 302,
      auto_forward_url: enableForward && autoForwardUrl.trim() ? autoForwardUrl.trim() : null,
      forward_response: false,
      delay_ms: enableChaos ? Number(delayMs) : 0,
      error_rate_percent: enableChaos ? Number(errorRatePercent) : 0,
      error_status: Number(errorStatus),
      error_body: enableChaos ? errorBody : null,
      script_enabled: enableScript,
      response_script: responseScript.trim() ? responseScript : null,
      is_active: endpoint ? endpoint.is_active : true,
    });
  }
</script>

{#if isOpen}
  <div
    class="modal-overlay"
    onkeydown={(e) => e.key === 'Escape' && requestClose()}
    role="dialog"
    aria-modal="true"
    tabindex="-1"
  >
    <!-- svelte-ignore a11y_click_events_have_key_events -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="modal-card ep-config-card"
      onclick={(e) => e.stopPropagation()}
    >
      <div class="modal-header">
        <div class="modal-title-col">
          <h3 class="modal-title">{endpoint ? 'Cấu Hình Endpoint' : 'Tạo Webhook Endpoint Mới'}</h3>
          <span class="modal-subtitle">
            Địa chỉ URL cục bộ: <code class="mono-tag">http://localhost:4567/wh/{slug || '<slug>'}</code>
          </span>
        </div>
        <button class="btn-close" onclick={requestClose} title="Đóng">
          <Icons name="x" size={16} />
        </button>
      </div>

      <div class="modal-body">
        <!-- 1. Thông tin cơ bản: Tên & Slug -->
        <div class="form-row-2">
          <div class="form-group">
            <label class="form-label" for="ep-name-input">Tên Endpoint</label>
            <input
              id="ep-name-input"
              type="text"
              class="form-input"
              placeholder="VD: Webhook Thanh Toán Stripe"
              bind:value={name}
            />
          </div>

          <div class="form-group">
            <label class="form-label" for="ep-slug-input">Đường dẫn Slug (/wh/&lt;slug&gt;)</label>
            <input
              id="ep-slug-input"
              type="text"
              class="form-input mono"
              placeholder="VD: stripe-checkout"
              bind:value={slug}
            />
          </div>
        </div>

        <!-- 2. Phương thức HTTP được phép (POST, GET, PUT,...) -->
        <div class="config-section">
          <div class="section-header-row">
            <span class="section-title-label">Phương Thức HTTP Cho Phép</span>
            <span class="section-desc-label">Chặn các method khác với mã 405 Method Not Allowed</span>
          </div>

          <div class="methods-selector-row">
            {#each availableMethods as m}
              <button
                type="button"
                class="btn-method-pill"
                class:active={allowedMethods.includes(m)}
                onclick={() => toggleMethod(m)}
              >
                {m === 'ANY' ? '★ Tất Cả (ANY)' : m}
              </button>
            {/each}
          </div>
        </div>

        <!-- 3. Chuyển hướng & Chuyển tiếp Webhook -->
        <div class="config-section redirect-box">
          <div class="section-header-row">
            <span class="section-title-label">Chuyển Tiếp & Chuyển Hướng</span>
          </div>

          <!-- HTTP Redirect Mode -->
          <div class="sub-toggle-card" class:active-card={enableRedirect}>
            <div class="sub-toggle-header">
              <label class="sub-toggle-title">
                <input type="checkbox" bind:checked={enableRedirect} />
                <span>Chuyển Hướng HTTP (Redirect)</span>
              </label>
            </div>

            {#if enableRedirect}
              <div class="form-row-2 mt-2">
                <div class="form-group">
                  <label class="form-label" for="ep-redirect-url">URL Đích (Location)</label>
                  <input
                    id="ep-redirect-url"
                    type="text"
                    class="form-input mono"
                    placeholder="https://example.com/thank-you"
                    bind:value={redirectUrl}
                  />
                </div>
                <div class="form-group">
                  <label class="form-label" for="ep-redirect-status">Mã HTTP</label>
                  <select id="ep-redirect-status" class="form-select" bind:value={redirectStatus}>
                    <option value={302}>302 Found</option>
                    <option value={301}>301 Moved Permanently</option>
                    <option value={307}>307 Temporary Redirect</option>
                    <option value={308}>308 Permanent Redirect</option>
                  </select>
                </div>
              </div>
            {/if}
          </div>

          <!-- Auto-Forwarding Webhook Relay -->
          <div class="sub-toggle-card" class:active-card={enableForward}>
            <div class="sub-toggle-header">
              <label class="sub-toggle-title">
                <input type="checkbox" bind:checked={enableForward} />
                <span>Tự Động Chuyển Tiếp (Relay)</span>
              </label>
            </div>

            {#if enableForward}
              <div class="form-group mt-2">
                <label class="form-label" for="ep-forward-url">URL Đích</label>
                <input
                  id="ep-forward-url"
                  type="text"
                  class="form-input mono"
                  placeholder="http://localhost:3000/api/webhook"
                  bind:value={autoForwardUrl}
                />
              </div>
            {/if}
          </div>
        </div>

        <!-- 4. Định dạng & Mẫu phản hồi -->
        <div class="config-section">
          <div class="section-header-row">
            <span class="section-title-label">Phản Hồi (Response)</span>
          </div>

          <!-- Presets -->
          <div class="preset-pills-row">
            {#each formatPresets as p}
              <button
                type="button"
                class="btn-preset-pill"
                class:selected={defaultContentType === p.type && defaultStatus === p.status}
                onclick={() => applyPreset(p)}
              >
                {p.name}
              </button>
            {/each}
          </div>

          <div class="form-row-2 mt-2">
            <div class="form-group">
              <label class="form-label" for="ep-status-input">HTTP Status</label>
              <select id="ep-status-input" class="form-select" bind:value={defaultStatus}>
                <option value={200}>200 OK</option>
                <option value={201}>201 Created</option>
                <option value={202}>202 Accepted</option>
                <option value={204}>204 No Content</option>
                <option value={400}>400 Bad Request</option>
                <option value={401}>401 Unauthorized</option>
                <option value={404}>404 Not Found</option>
                <option value={429}>429 Too Many Requests</option>
                <option value={500}>500 Internal Error</option>
              </select>
            </div>

            <div class="form-group">
              <label class="form-label" for="ep-content-type-input">Content-Type</label>
              <input
                id="ep-content-type-input"
                type="text"
                class="form-input mono"
                bind:value={defaultContentType}
                placeholder="application/json"
              />
            </div>
          </div>

          <div class="form-group mt-2">
            <label class="form-label" for="ep-body-input">Nội Dung Phản Hồi (Response Body)</label>
            <textarea
              id="ep-body-input"
              rows="4"
              class="form-textarea"
              bind:value={defaultBody}
              placeholder="Nội dung HTTP response trả về cho phía gọi webhook..."
            ></textarea>
          </div>

          <!-- Custom Headers -->
          <div class="custom-headers-box">
            <div class="headers-header-row">
              <span class="form-label">Headers Phản Hồi Tùy Chỉnh (Custom Headers)</span>
              <button type="button" class="btn-add-header" onclick={addHeaderRow}>
                <Icons name="plus" size={11} />
                <span>+ Thêm Header</span>
              </button>
            </div>

            {#if customHeaders.length > 0}
              <div class="headers-list">
                {#each customHeaders as h, i}
                  <div class="header-input-row">
                    <input
                      type="text"
                      placeholder="Tên Header (VD: X-Webhook-ID)"
                      class="form-input header-k mono"
                      bind:value={h.key}
                    />
                    <input
                      type="text"
                      placeholder="Giá trị (VD: custom-value)"
                      class="form-input header-v mono"
                      bind:value={h.value}
                    />
                    <button
                      type="button"
                      class="btn-del-hdr"
                      onclick={() => removeHeaderRow(i)}
                      title="Xóa header này"
                    >
                      <Icons name="trash" size={12} color="#f87171" />
                    </button>
                  </div>
                {/each}
              </div>
            {/if}
          </div>
        </div>

        <!-- 5. Response Script (JavaScript) -->
        <div class="script-section" class:active-script={enableScript}>
          <div class="chaos-header-row">
            <div class="chaos-title-col">
              <div class="script-badge">
                <Icons name="code" size={13} color="#a78bfa" />
                <span>Response Script (JavaScript)</span>
              </div>
              <span class="section-desc-label">
                Đọc request (headers, body, query…) và tự tạo phản hồi — mã hoá, ký HMAC, rẽ nhánh theo dữ liệu.
              </span>
            </div>

            <label class="switch-toggle script-switch" title="Bật/Tắt Response Script">
              <input type="checkbox" bind:checked={enableScript} />
              <span class="slider-round"></span>
            </label>
          </div>

          {#if enableScript}
            <div class="script-vars">
              <div class="script-vars-row">
                <span class="script-vars-label">Biến có sẵn:</span>
                {#each scriptVars as v}
                  <code class="var-chip" title={v.desc}>{v.name}</code>
                {/each}
                <button type="button" class="btn-vars-toggle" onclick={() => (showScriptVars = !showScriptVars)}>
                  {showScriptVars ? 'Ẩn chi tiết' : 'Xem chi tiết'}
                </button>
              </div>
              {#if showScriptVars}
                <div class="script-vars-grid">
                  {#each scriptVars as v}
                    <div class="var-item">
                      <code class="var-name">{v.name}</code>
                      <span class="var-desc">{v.desc}</span>
                      <pre class="var-sig">{v.fields}</pre>
                    </div>
                  {/each}
                </div>
              {/if}
            </div>
            <div class="script-preview-wrap">
              <textarea
                class="form-textarea script-inline"
                rows="12"
                spellcheck="false"
                bind:value={responseScript}
              ></textarea>
              <button type="button" class="btn-expand-script" onclick={openScriptEditor} title="Mở trình soạn toàn màn hình">
                <Icons name="external-link" size={12} />
                <span>Mở trình soạn rộng · Chạy thử</span>
              </button>
            </div>
            <span class="section-desc-label">
              Script chạy sau khi chọn phản hồi mặc định / theo quy tắc; bỏ qua khi Chaos đang giả lập lỗi.
            </span>
          {/if}
        </div>

        <!-- 6. Mô phỏng Lỗi Ngẫu Nhiên & Chaos -->
        <div class="chaos-section" class:active-chaos={enableChaos && (errorRatePercent > 0 || delayMs > 0)}>
          <div class="chaos-header-row">
            <div class="chaos-title-col">
              <div class="chaos-badge">
                <Icons name="zap" size={13} color="#f59e0b" />
                <span>Giả Lập Lỗi & Độ Trễ (Chaos)</span>
              </div>
            </div>

            <label class="switch-toggle" title="Bật/Tắt mô phỏng lỗi ngẫu nhiên">
              <input type="checkbox" bind:checked={enableChaos} />
              <span class="slider-round"></span>
            </label>
          </div>

          {#if enableChaos}
            <div class="chaos-controls-grid">
              <!-- Random Failure Probability Slider -->
              <div class="slider-box">
                <div class="slider-label-row">
                  <span class="slider-title">Tỷ lệ lỗi</span>
                  <span
                    class="chaos-pill"
                    class:zero={errorRatePercent === 0}
                    class:low={errorRatePercent > 0 && errorRatePercent <= 30}
                    class:high={errorRatePercent > 30}
                  >
                    {errorRatePercent}%
                  </span>
                </div>
                <input
                  type="range"
                  min="0"
                  max="100"
                  step="5"
                  class="chaos-range"
                  bind:value={errorRatePercent}
                />
              </div>

              <!-- Latency Delay Slider -->
              <div class="slider-box">
                <div class="slider-label-row">
                  <span class="slider-title">Độ trễ (Delay)</span>
                  <span class="chaos-pill blue">{delayMs} ms</span>
                </div>
                <input
                  type="range"
                  min="0"
                  max="5000"
                  step="50"
                  class="chaos-range"
                  bind:value={delayMs}
                />
              </div>
            </div>

            {#if errorRatePercent > 0}
              <div class="error-spec-box">
                <div class="form-group">
                  <label class="form-label" for="ep-err-status-select">Mã lỗi HTTP</label>
                  <select id="ep-err-status-select" class="form-select" bind:value={errorStatus}>
                    <option value={429}>429 Too Many Requests</option>
                    <option value={500}>500 Internal Error</option>
                    <option value={502}>502 Bad Gateway</option>
                    <option value={503}>503 Service Unavailable</option>
                    <option value={504}>504 Gateway Timeout</option>
                    <option value={400}>400 Bad Request</option>
                    <option value={401}>401 Unauthorized</option>
                  </select>
                </div>

                <div class="form-group mt-2">
                  <label class="form-label" for="ep-err-body-input">Nội dung lỗi (Body)</label>
                  <textarea
                    id="ep-err-body-input"
                    rows="3"
                    class="form-textarea"
                    bind:value={errorBody}
                    placeholder="JSON hoặc text thông báo lỗi..."
                  ></textarea>
                </div>
              </div>
            {/if}
          {/if}
        </div>
      </div>

      <ScriptEditorModal
        isOpen={isScriptEditorOpen}
        code={responseScript}
        {sampleRequest}
        baseResponse={scriptBaseResponse}
        onApply={(c) => {
          responseScript = c;
          enableScript = true;
          isScriptEditorOpen = false;
        }}
        onClose={() => (isScriptEditorOpen = false)}
      />

      <div class="modal-footer">
        <button class="btn-secondary" onclick={requestClose}>Hủy</button>
        <button class="btn-primary" onclick={handleSubmit}>
          {endpoint ? 'Lưu' : 'Tạo Endpoint'}
        </button>
      </div>
    </div>
  </div>
{/if}

<style>
  .ep-config-card {
    max-width: 880px;
  }

  /* Response Script */
  .script-section {
    background: rgba(167, 139, 250, 0.03);
    border: 1px solid rgba(167, 139, 250, 0.15);
    border-radius: 8px;
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 10px;
    transition: all 0.2s;
  }

  .script-section.active-script {
    background: rgba(167, 139, 250, 0.06);
    border-color: rgba(167, 139, 250, 0.35);
  }

  .script-badge {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    font-weight: 700;
    color: #c4b5fd;
    text-transform: uppercase;
    letter-spacing: 0.03em;
  }

  .script-switch input:checked + .slider-round {
    background-color: #8b5cf6;
  }

  .script-vars {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .script-vars-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }

  .script-vars-label {
    font-size: 11px;
    font-weight: 600;
    color: var(--text-muted);
  }

  .var-chip {
    font-family: var(--font-mono);
    font-size: 11px;
    padding: 2px 7px;
    border-radius: 4px;
    background: rgba(139, 92, 246, 0.15);
    border: 1px solid rgba(139, 92, 246, 0.35);
    color: #ddd6fe;
    cursor: help;
  }

  .btn-vars-toggle {
    margin-left: auto;
    background: transparent;
    border: none;
    color: #a78bfa;
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    padding: 2px 4px;
  }

  .btn-vars-toggle:hover {
    text-decoration: underline;
  }

  .script-vars-grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
    gap: 8px;
  }

  .var-item {
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px 10px;
    border-radius: 6px;
    background: rgba(0, 0, 0, 0.25);
    border: 1px solid var(--border-subtle);
  }

  .var-name {
    font-family: var(--font-mono);
    font-size: 12px;
    font-weight: 700;
    color: #c4b5fd;
  }

  .var-desc {
    font-size: 10.5px;
    color: var(--text-dim);
  }

  .var-sig {
    margin: 0;
    font-family: var(--font-mono);
    font-size: 10.5px;
    line-height: 1.5;
    color: var(--text-main);
    white-space: pre-wrap;
  }

  .script-preview-wrap {
    position: relative;
  }

  .script-inline {
    width: 100%;
    box-sizing: border-box;
    min-height: 220px;
    font-size: 12px;
    line-height: 1.55;
    padding: 10px 12px;
    white-space: pre;
    tab-size: 2;
  }

  .btn-expand-script {
    position: absolute;
    top: 8px;
    right: 10px;
    display: flex;
    align-items: center;
    gap: 5px;
    padding: 4px 9px;
    border-radius: 5px;
    font-size: 11px;
    font-weight: 600;
    cursor: pointer;
    background: rgba(139, 92, 246, 0.2);
    border: 1px solid rgba(139, 92, 246, 0.45);
    color: #ddd6fe;
  }

  .btn-expand-script:hover {
    background: rgba(139, 92, 246, 0.35);
  }

  .modal-title-col {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }

  .modal-subtitle {
    font-size: 11px;
    color: var(--text-dim);
  }

  .mono-tag {
    font-family: var(--font-mono);
    color: #60a5fa;
  }

  .btn-close {
    background: transparent;
    border: none;
    color: var(--text-muted);
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 4px;
    border-radius: 4px;
  }

  .btn-close:hover {
    background: rgba(255, 255, 255, 0.1);
    color: var(--text-main);
  }

  .form-row-2 {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 12px;
  }

  .mt-2 {
    margin-top: 8px;
  }

  .mono {
    font-family: var(--font-mono);
  }

  .config-section {
    background: rgba(0, 0, 0, 0.2);
    border: 1px solid var(--border-subtle);
    border-radius: 8px;
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .section-header-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .section-title-label {
    font-size: 11.5px;
    font-weight: 700;
    color: #93c5fd;
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }

  .section-desc-label {
    font-size: 10.5px;
    color: var(--text-dim);
  }

  /* Method selector */
  .methods-selector-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
  }

  .btn-method-pill {
    padding: 4px 10px;
    border-radius: 6px;
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 700;
    background: rgba(255, 255, 255, 0.05);
    border: 1px solid var(--border-subtle);
    color: var(--text-muted);
    cursor: pointer;
    transition: all 0.15s;
  }

  .btn-method-pill:hover {
    background: rgba(255, 255, 255, 0.1);
    color: var(--text-main);
  }

  .btn-method-pill.active {
    background: rgba(16, 185, 129, 0.18);
    border-color: rgba(16, 185, 129, 0.4);
    color: #34d399;
  }

  /* Redirect & Forwarding cards */
  .sub-toggle-card {
    background: rgba(255, 255, 255, 0.02);
    border: 1px solid var(--border-subtle);
    border-radius: 6px;
    padding: 10px 12px;
    transition: all 0.2s;
  }

  .sub-toggle-card.active-card {
    border-color: rgba(59, 130, 246, 0.35);
    background: rgba(59, 130, 246, 0.04);
  }

  .sub-toggle-header {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .sub-toggle-title {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 12px;
    font-weight: 600;
    color: var(--text-main);
    cursor: pointer;
  }

  .preset-pills-row {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 2px;
  }

  .btn-preset-pill {
    padding: 4px 9px;
    border-radius: 12px;
    font-size: 11px;
    font-weight: 600;
    background: rgba(255, 255, 255, 0.05);
    border: 1px solid var(--border-subtle);
    color: var(--text-muted);
    cursor: pointer;
    transition: all 0.15s;
  }

  .btn-preset-pill:hover {
    background: rgba(255, 255, 255, 0.1);
    color: var(--text-main);
  }

  .btn-preset-pill.selected {
    background: rgba(59, 130, 246, 0.2);
    border-color: #3b82f6;
    color: #60a5fa;
  }

  .custom-headers-box {
    margin-top: 6px;
    border-top: 1px dashed var(--border-subtle);
    padding-top: 8px;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .headers-header-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .btn-add-header {
    display: flex;
    align-items: center;
    gap: 4px;
    background: rgba(255, 255, 255, 0.05);
    border: 1px solid var(--border-subtle);
    border-radius: 4px;
    color: var(--text-muted);
    padding: 2px 7px;
    font-size: 10.5px;
    cursor: pointer;
  }

  .btn-add-header:hover {
    background: rgba(255, 255, 255, 0.1);
    color: var(--text-main);
  }

  .headers-list {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .header-input-row {
    display: grid;
    grid-template-columns: 1fr 1fr 28px;
    gap: 6px;
    align-items: center;
  }

  .header-k, .header-v {
    padding: 4px 8px;
    font-size: 11px;
  }

  .btn-del-hdr {
    background: transparent;
    border: none;
    cursor: pointer;
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 4px;
    border-radius: 4px;
  }

  .btn-del-hdr:hover {
    background: rgba(239, 68, 68, 0.15);
  }

  /* Chaos Section */
  .chaos-section {
    background: rgba(245, 158, 11, 0.03);
    border: 1px solid rgba(245, 158, 11, 0.15);
    border-radius: 8px;
    padding: 12px 14px;
    display: flex;
    flex-direction: column;
    gap: 12px;
    transition: all 0.2s;
  }

  .chaos-section.active-chaos {
    background: rgba(245, 158, 11, 0.06);
    border-color: rgba(245, 158, 11, 0.35);
    box-shadow: 0 0 16px rgba(245, 158, 11, 0.08);
  }

  .chaos-header-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .chaos-title-col {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .chaos-badge {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    font-weight: 700;
    color: #fbbf24;
    text-transform: uppercase;
    letter-spacing: 0.03em;
  }

  /* Switch Toggle */
  .switch-toggle {
    position: relative;
    display: inline-block;
    width: 38px;
    height: 22px;
    flex-shrink: 0;
  }

  .switch-toggle input {
    opacity: 0;
    width: 0;
    height: 0;
  }

  .slider-round {
    position: absolute;
    cursor: pointer;
    top: 0;
    left: 0;
    right: 0;
    bottom: 0;
    background-color: rgba(255, 255, 255, 0.12);
    transition: 0.2s;
    border-radius: 22px;
    border: 1px solid var(--border-medium);
  }

  .slider-round:before {
    position: absolute;
    content: "";
    height: 14px;
    width: 14px;
    left: 3px;
    bottom: 3px;
    background-color: white;
    transition: 0.2s;
    border-radius: 50%;
  }

  input:checked + .slider-round {
    background-color: #f59e0b;
  }

  input:checked + .slider-round:before {
    transform: translateX(16px);
  }

  .chaos-controls-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 14px;
  }

  .slider-box {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .slider-label-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
  }

  .slider-title {
    font-size: 11.5px;
    font-weight: 600;
    color: var(--text-muted);
  }

  .chaos-pill {
    font-family: var(--font-mono);
    font-size: 10.5px;
    font-weight: 700;
    padding: 1px 6px;
    border-radius: 4px;
  }

  .chaos-pill.zero {
    background: rgba(255, 255, 255, 0.08);
    color: var(--text-dim);
  }

  .chaos-pill.low {
    background: rgba(245, 158, 11, 0.2);
    color: #fbbf24;
  }

  .chaos-pill.high {
    background: rgba(239, 68, 68, 0.2);
    color: #f87171;
  }

  .chaos-pill.blue {
    background: rgba(59, 130, 246, 0.2);
    color: #60a5fa;
  }

  .chaos-range {
    width: 100%;
    accent-color: #f59e0b;
    cursor: pointer;
  }

  .error-spec-box {
    background: rgba(0, 0, 0, 0.25);
    border: 1px solid rgba(245, 158, 11, 0.2);
    border-radius: 6px;
    padding: 10px 12px;
    margin-top: 2px;
  }
</style>
