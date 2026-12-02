//! Response Script: chạy mã JavaScript (QuickJS) do người dùng viết để tạo phản hồi
//! dựa trên thông tin request (method, headers, body, query...). Kèm sẵn các hàm
//! mã hoá / băm / encode qua đối tượng `crypto` và `encoding`.

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine as _;
use rand::RngCore;
use rquickjs::{Context, Function, Runtime};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const SCRIPT_TIMEOUT: Duration = Duration::from_millis(2000);
const SCRIPT_MEMORY_LIMIT: usize = 64 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptRequest {
    pub method: String,
    pub path: String,
    #[serde(default)]
    pub query: HashMap<String, String>,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default)]
    pub body: String,
    #[serde(default)]
    pub ip: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptResponse {
    pub status: u16,
    #[serde(default)]
    pub headers: HashMap<String, String>,
    #[serde(default)]
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptOutcome {
    pub response: ScriptResponse,
    pub logs: Vec<String>,
    pub error: Option<String>,
    pub duration_ms: u64,
}

impl ScriptOutcome {
    /// Ghép log + lỗi thành một chuỗi để lưu cùng request.
    pub fn log_text(&self) -> Option<String> {
        let mut lines = self.logs.clone();
        if let Some(err) = &self.error {
            lines.push(format!("[error] {err}"));
        }
        if lines.is_empty() {
            None
        } else {
            Some(lines.join("\n"))
        }
    }
}

const PRELUDE: &str = r#"
(function (g) {
  const native = g.__native;
  delete g.__native;
  function call(op, args) {
    const r = JSON.parse(native(op, JSON.stringify(args)));
    if (r.err !== undefined) throw new Error(r.err);
    return r.ok;
  }
  const logs = [];
  g.__logs = logs;
  function fmt(v) {
    if (typeof v === 'string') return v;
    try { return JSON.stringify(v); } catch (e) { return String(v); }
  }
  function mk(level) {
    return function () {
      const parts = [];
      for (let i = 0; i < arguments.length; i++) parts.push(fmt(arguments[i]));
      if (logs.length < 500) logs.push((level ? '[' + level + '] ' : '') + parts.join(' '));
    };
  }
  g.console = { log: mk(''), info: mk('info'), warn: mk('warn'), error: mk('error'), debug: mk('debug') };

  function hash(alg) {
    return function (data, outEnc, inEnc) {
      return call('hash', { alg: alg, data: String(data), outEnc: outEnc || 'hex', inEnc: inEnc || 'utf8' });
    };
  }
  function hmac(alg) {
    return function (key, data, outEnc, opts) {
      opts = opts || {};
      return call('hmac', {
        alg: alg, key: String(key), data: String(data), outEnc: outEnc || 'hex',
        keyEnc: opts.keyEncoding || 'utf8', inEnc: opts.inputEncoding || 'utf8'
      });
    };
  }
  function aes(op) {
    return function (data, key, opts) {
      opts = opts || {};
      return call('aes', {
        op: op,
        mode: (opts.mode || 'cbc').toLowerCase(),
        data: String(data),
        key: String(key),
        iv: opts.iv == null ? '' : String(opts.iv),
        aad: opts.aad == null ? '' : String(opts.aad),
        keyEnc: opts.keyEncoding || 'utf8',
        ivEnc: opts.ivEncoding || 'utf8',
        inEnc: opts.inputEncoding || (op === 'encrypt' ? 'utf8' : 'base64'),
        outEnc: opts.outputEncoding || (op === 'encrypt' ? 'base64' : 'utf8')
      });
    };
  }
  g.crypto = {
    md5: hash('md5'), sha1: hash('sha1'), sha256: hash('sha256'), sha512: hash('sha512'),
    hash: function (alg, data, outEnc, inEnc) { return hash(alg)(data, outEnc, inEnc); },
    hmacSha1: hmac('sha1'), hmacSha256: hmac('sha256'), hmacSha512: hmac('sha512'), hmacMd5: hmac('md5'),
    hmac: function (alg, key, data, outEnc, opts) { return hmac(alg)(key, data, outEnc, opts); },
    aesEncrypt: aes('encrypt'),
    aesDecrypt: aes('decrypt'),
    randomBytes: function (n, enc) { return call('random', { n: n | 0, outEnc: enc || 'hex' }); },
    uuid: function () { return call('uuid', {}); }
  };
  function conv(from, to) { return function (s) { return call('convert', { data: String(s), from: from, to: to }); }; }
  g.encoding = {
    base64Encode: conv('utf8', 'base64'),
    base64Decode: conv('base64', 'utf8'),
    base64UrlEncode: conv('utf8', 'base64url'),
    base64UrlDecode: conv('base64url', 'utf8'),
    hexEncode: conv('utf8', 'hex'),
    hexDecode: conv('hex', 'utf8'),
    convert: function (s, from, to) { return call('convert', { data: String(s), from: from, to: to }); }
  };
  g.btoa = function (s) { return call('convert', { data: String(s), from: 'latin1', to: 'base64' }); };
  g.atob = function (s) { return call('convert', { data: String(s), from: 'base64', to: 'latin1' }); };
})(globalThis);
"#;

const RUNNER: &str = r#"
(function () {
  const input = JSON.parse(globalThis.__input);
  const req = input.request;
  let json = null;
  try { json = req.body ? JSON.parse(req.body) : null; } catch (e) { json = null; }
  const request = Object.freeze({
    method: req.method, path: req.path, query: req.query, headers: req.headers,
    body: req.body, json: json, ip: req.ip,
    header: function (name) { return req.headers[String(name).toLowerCase()]; }
  });
  const response = { status: input.response.status, headers: input.response.headers, body: input.response.body };
  const ctx = input.context;
  let error = null;
  try {
    const fn = new Function('request', 'response', 'context', globalThis.__code);
    const ret = fn(request, response, ctx);
    if (ret !== undefined && ret !== null) {
      if (typeof ret === 'object' && !Array.isArray(ret) &&
          ('body' in ret || 'status' in ret || 'headers' in ret)) {
        if ('status' in ret) response.status = ret.status;
        if ('headers' in ret) response.headers = ret.headers;
        if ('body' in ret) response.body = ret.body;
      } else {
        response.body = ret;
      }
    }
  } catch (e) {
    error = (e && e.stack) ? (e.name + ': ' + e.message + '\n' + e.stack) : String(e);
  }
  let body = response.body;
  if (body === undefined || body === null) body = '';
  else if (typeof body !== 'string') body = JSON.stringify(body);
  const headers = {};
  const h = response.headers || {};
  for (const k in h) { if (h[k] !== undefined && h[k] !== null) headers[k] = String(h[k]); }
  let status = Number(response.status);
  if (!(status >= 100 && status <= 999)) status = 200;
  return JSON.stringify({ status: status, headers: headers, body: body, logs: globalThis.__logs, error: error });
})()
"#;

/// Chạy script đồng bộ (gọi trong `spawn_blocking`).
pub fn run_script(
    code: &str,
    request: &ScriptRequest,
    base: &ScriptResponse,
    context: Value,
) -> ScriptOutcome {
    let started = Instant::now();
    let fail = |msg: String, logs: Vec<String>| ScriptOutcome {
        response: ScriptResponse {
            status: 500,
            headers: HashMap::from([("Content-Type".to_string(), "application/json".to_string())]),
            body: json!({ "error": "Response script error", "detail": msg }).to_string(),
        },
        logs,
        error: Some(msg),
        duration_ms: started.elapsed().as_millis() as u64,
    };

    let rt = match Runtime::new() {
        Ok(rt) => rt,
        Err(e) => return fail(format!("Không khởi tạo được JS runtime: {e}"), vec![]),
    };
    rt.set_memory_limit(SCRIPT_MEMORY_LIMIT);
    let timed_out = Arc::new(AtomicBool::new(false));
    {
        let timed_out = timed_out.clone();
        let deadline = started + SCRIPT_TIMEOUT;
        rt.set_interrupt_handler(Some(Box::new(move || {
            if Instant::now() > deadline {
                timed_out.store(true, Ordering::SeqCst);
                true
            } else {
                false
            }
        })));
    }
    let ctx = match Context::full(&rt) {
        Ok(c) => c,
        Err(e) => return fail(format!("Không khởi tạo được JS context: {e}"), vec![]),
    };

    let input = json!({ "request": request, "response": base, "context": context }).to_string();

    let result: Result<String, String> = ctx.with(|ctx| {
        let globals = ctx.globals();
        let native = Function::new(ctx.clone(), |op: String, args: String| -> String {
            let args: Value = serde_json::from_str(&args).unwrap_or(Value::Null);
            match native_op(&op, &args) {
                Ok(v) => json!({ "ok": v }).to_string(),
                Err(e) => json!({ "err": e }).to_string(),
            }
        })
        .map_err(|e| e.to_string())?;
        globals.set("__native", native).map_err(|e| e.to_string())?;
        globals.set("__input", input).map_err(|e| e.to_string())?;
        globals.set("__code", code.to_string()).map_err(|e| e.to_string())?;
        ctx.eval::<(), _>(PRELUDE).map_err(|e| e.to_string())?;
        ctx.eval::<String, _>(RUNNER).map_err(|e| {
            let caught = ctx.catch();
            match caught.as_exception() {
                Some(ex) => ex.message().unwrap_or_else(|| e.to_string()),
                None => e.to_string(),
            }
        })
    });

    match result {
        Ok(out) => {
            #[derive(Deserialize)]
            struct RunnerOut {
                status: u16,
                headers: HashMap<String, String>,
                body: String,
                logs: Vec<String>,
                error: Option<String>,
            }
            match serde_json::from_str::<RunnerOut>(&out) {
                Ok(r) if r.error.is_some() => fail(r.error.unwrap(), r.logs),
                Ok(r) => ScriptOutcome {
                    response: ScriptResponse { status: r.status, headers: r.headers, body: r.body },
                    logs: r.logs,
                    error: None,
                    duration_ms: started.elapsed().as_millis() as u64,
                },
                Err(e) => fail(format!("Kết quả script không hợp lệ: {e}"), vec![]),
            }
        }
        Err(e) => {
            if timed_out.load(Ordering::SeqCst) {
                fail(
                    format!("Script chạy quá {} ms và đã bị dừng", SCRIPT_TIMEOUT.as_millis()),
                    vec![],
                )
            } else {
                fail(e, vec![])
            }
        }
    }
}

/// Bản async: chạy script trên thread riêng để không chặn tokio runtime.
pub async fn run_script_async(
    code: String,
    request: ScriptRequest,
    base: ScriptResponse,
    context: Value,
) -> ScriptOutcome {
    let fallback = base.clone();
    tokio::task::spawn_blocking(move || run_script(&code, &request, &base, context))
        .await
        .unwrap_or_else(|e| ScriptOutcome {
            response: fallback,
            logs: vec![],
            error: Some(format!("Script thread lỗi: {e}")),
            duration_ms: 0,
        })
}

// ---------------------------------------------------------------------------
// Native helpers (crypto / encoding)
// ---------------------------------------------------------------------------

fn s<'a>(args: &'a Value, key: &str) -> &'a str {
    args.get(key).and_then(|v| v.as_str()).unwrap_or("")
}

fn decode(data: &str, enc: &str) -> Result<Vec<u8>, String> {
    match enc.to_lowercase().as_str() {
        "utf8" | "utf-8" | "text" | "" => Ok(data.as_bytes().to_vec()),
        "hex" => hex::decode(data.trim()).map_err(|e| format!("hex không hợp lệ: {e}")),
        "base64" => STANDARD
            .decode(data.trim())
            .or_else(|_| URL_SAFE_NO_PAD.decode(data.trim().trim_end_matches('=')))
            .map_err(|e| format!("base64 không hợp lệ: {e}")),
        "base64url" => URL_SAFE_NO_PAD
            .decode(data.trim().trim_end_matches('='))
            .map_err(|e| format!("base64url không hợp lệ: {e}")),
        "latin1" | "binary" => data
            .chars()
            .map(|c| u8::try_from(c as u32).map_err(|_| "ký tự ngoài Latin1".to_string()))
            .collect(),
        other => Err(format!("encoding không hỗ trợ: {other}")),
    }
}

fn encode(bytes: &[u8], enc: &str) -> Result<String, String> {
    match enc.to_lowercase().as_str() {
        "hex" | "" => Ok(hex::encode(bytes)),
        "base64" => Ok(STANDARD.encode(bytes)),
        "base64url" => Ok(URL_SAFE_NO_PAD.encode(bytes)),
        "utf8" | "utf-8" | "text" => {
            String::from_utf8(bytes.to_vec()).map_err(|_| "dữ liệu không phải UTF-8 hợp lệ".to_string())
        }
        "latin1" | "binary" => Ok(bytes.iter().map(|&b| b as char).collect()),
        other => Err(format!("encoding không hỗ trợ: {other}")),
    }
}

fn digest(alg: &str, data: &[u8]) -> Result<Vec<u8>, String> {
    use sha2::Digest;
    Ok(match alg.to_lowercase().replace('-', "").as_str() {
        "md5" => md5::Md5::digest(data).to_vec(),
        "sha1" => sha1::Sha1::digest(data).to_vec(),
        "sha256" => sha2::Sha256::digest(data).to_vec(),
        "sha384" => sha2::Sha384::digest(data).to_vec(),
        "sha512" => sha2::Sha512::digest(data).to_vec(),
        other => return Err(format!("thuật toán hash không hỗ trợ: {other}")),
    })
}

fn hmac_bytes(alg: &str, key: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    use hmac::{Hmac, Mac};
    macro_rules! run {
        ($d:ty) => {{
            let mut m = <Hmac<$d> as Mac>::new_from_slice(key).map_err(|e| e.to_string())?;
            m.update(data);
            m.finalize().into_bytes().to_vec()
        }};
    }
    Ok(match alg.to_lowercase().replace('-', "").as_str() {
        "md5" => run!(md5::Md5),
        "sha1" => run!(sha1::Sha1),
        "sha256" => run!(sha2::Sha256),
        "sha384" => run!(sha2::Sha384),
        "sha512" => run!(sha2::Sha512),
        other => return Err(format!("thuật toán HMAC không hỗ trợ: {other}")),
    })
}

fn aes_op(encrypt: bool, mode: &str, key: &[u8], iv: &[u8], aad: &[u8], data: &[u8]) -> Result<Vec<u8>, String> {
    use aes::cipher::{block_padding::Pkcs7, BlockDecryptMut, BlockEncryptMut, KeyInit, KeyIvInit};

    macro_rules! cbc {
        ($c:ty) => {{
            if iv.len() != 16 {
                return Err(format!("AES-CBC cần IV 16 byte (hiện {} byte)", iv.len()));
            }
            if encrypt {
                cbc::Encryptor::<$c>::new_from_slices(key, iv)
                    .map_err(|e| e.to_string())?
                    .encrypt_padded_vec_mut::<Pkcs7>(data)
            } else {
                cbc::Decryptor::<$c>::new_from_slices(key, iv)
                    .map_err(|e| e.to_string())?
                    .decrypt_padded_vec_mut::<Pkcs7>(data)
                    .map_err(|_| "giải mã thất bại (sai key/iv hoặc padding)".to_string())?
            }
        }};
    }
    macro_rules! ecb {
        ($c:ty) => {{
            if encrypt {
                ecb::Encryptor::<$c>::new_from_slice(key)
                    .map_err(|e| e.to_string())?
                    .encrypt_padded_vec_mut::<Pkcs7>(data)
            } else {
                ecb::Decryptor::<$c>::new_from_slice(key)
                    .map_err(|e| e.to_string())?
                    .decrypt_padded_vec_mut::<Pkcs7>(data)
                    .map_err(|_| "giải mã thất bại (sai key hoặc padding)".to_string())?
            }
        }};
    }
    macro_rules! gcm {
        ($c:ty) => {{
            use aes_gcm::aead::{Aead, Payload};
            if iv.len() != 12 {
                return Err(format!("AES-GCM cần IV/nonce 12 byte (hiện {} byte)", iv.len()));
            }
            let cipher = <$c as aes_gcm::KeyInit>::new_from_slice(key).map_err(|e| e.to_string())?;
            let nonce = aes_gcm::Nonce::from_slice(iv);
            let payload = Payload { msg: data, aad };
            if encrypt {
                cipher.encrypt(nonce, payload).map_err(|e| e.to_string())?
            } else {
                cipher
                    .decrypt(nonce, payload)
                    .map_err(|_| "giải mã thất bại (sai key/iv/tag)".to_string())?
            }
        }};
    }

    let key_err = || format!("độ dài key AES không hợp lệ: {} byte (cần 16/24/32)", key.len());
    Ok(match (mode, key.len()) {
        ("cbc", 16) => cbc!(aes::Aes128),
        ("cbc", 24) => cbc!(aes::Aes192),
        ("cbc", 32) => cbc!(aes::Aes256),
        ("ecb", 16) => ecb!(aes::Aes128),
        ("ecb", 24) => ecb!(aes::Aes192),
        ("ecb", 32) => ecb!(aes::Aes256),
        ("gcm", 16) => gcm!(aes_gcm::Aes128Gcm),
        ("gcm", 32) => gcm!(aes_gcm::Aes256Gcm),
        ("gcm", _) => return Err(format!("AES-GCM cần key 16 hoặc 32 byte (hiện {} byte)", key.len())),
        ("cbc" | "ecb", _) => return Err(key_err()),
        (other, _) => return Err(format!("mode AES không hỗ trợ: {other} (dùng cbc/ecb/gcm)")),
    })
}

fn native_op(op: &str, a: &Value) -> Result<Value, String> {
    match op {
        "hash" => {
            let data = decode(s(a, "data"), s(a, "inEnc"))?;
            Ok(Value::String(encode(&digest(s(a, "alg"), &data)?, s(a, "outEnc"))?))
        }
        "hmac" => {
            let key = decode(s(a, "key"), s(a, "keyEnc"))?;
            let data = decode(s(a, "data"), s(a, "inEnc"))?;
            Ok(Value::String(encode(&hmac_bytes(s(a, "alg"), &key, &data)?, s(a, "outEnc"))?))
        }
        "aes" => {
            let key = decode(s(a, "key"), s(a, "keyEnc"))?;
            let iv = decode(s(a, "iv"), s(a, "ivEnc"))?;
            let aad = s(a, "aad").as_bytes().to_vec();
            let data = decode(s(a, "data"), s(a, "inEnc"))?;
            let out = aes_op(s(a, "op") == "encrypt", s(a, "mode"), &key, &iv, &aad, &data)?;
            Ok(Value::String(encode(&out, s(a, "outEnc"))?))
        }
        "random" => {
            let n = a.get("n").and_then(|v| v.as_u64()).unwrap_or(16).min(4096) as usize;
            let mut buf = vec![0u8; n];
            rand::rng().fill_bytes(&mut buf);
            Ok(Value::String(encode(&buf, s(a, "outEnc"))?))
        }
        "uuid" => Ok(Value::String(uuid::Uuid::new_v4().to_string())),
        "convert" => {
            let bytes = decode(s(a, "data"), s(a, "from"))?;
            Ok(Value::String(encode(&bytes, s(a, "to"))?))
        }
        other => Err(format!("unknown op: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req() -> ScriptRequest {
        ScriptRequest {
            method: "POST".into(),
            path: "/wh/test".into(),
            query: HashMap::from([("a".into(), "1".into())]),
            headers: HashMap::from([("x-token".into(), "abc".into())]),
            body: r#"{"order":{"id":42}}"#.into(),
            ip: "127.0.0.1".into(),
        }
    }

    fn base() -> ScriptResponse {
        ScriptResponse { status: 200, headers: HashMap::new(), body: "ok".into() }
    }

    #[test]
    fn reads_request_and_returns_object() {
        let out = run_script(
            "console.log('id', request.json.order.id); return { status: 201, body: { id: request.json.order.id, t: request.header('X-Token'), q: request.query.a } };",
            &req(), &base(), Value::Null,
        );
        assert!(out.error.is_none(), "{:?}", out.error);
        assert_eq!(out.response.status, 201);
        assert_eq!(out.response.body, r#"{"id":42,"t":"abc","q":"1"}"#);
        assert_eq!(out.logs, vec!["id 42".to_string()]);
    }

    #[test]
    fn crypto_helpers() {
        let code = r#"
          const key = '0123456789abcdef0123456789abcdef';
          const iv = 'abcdef9876543210';
          const enc = crypto.aesEncrypt(request.body, key, { iv });
          const dec = crypto.aesDecrypt(enc, key, { iv });
          const nonce = crypto.randomBytes(12, 'hex');
          const g = crypto.aesEncrypt('hi', key, { mode: 'gcm', iv: nonce, ivEncoding: 'hex' });
          const gd = crypto.aesDecrypt(g, key, { mode: 'gcm', iv: nonce, ivEncoding: 'hex' });
          response.body = JSON.stringify({
            ok: dec === request.body && gd === 'hi',
            sha: crypto.sha256('abc'),
            hmac: crypto.hmacSha256('key', 'The quick brown fox jumps over the lazy dog'),
            b64: encoding.base64Encode('xin chào'),
            back: encoding.base64Decode(encoding.base64Encode('xin chào')),
          });
        "#;
        let out = run_script(code, &req(), &base(), Value::Null);
        assert!(out.error.is_none(), "{:?}", out.error);
        let v: Value = serde_json::from_str(&out.response.body).unwrap();
        assert_eq!(v["ok"], true);
        assert_eq!(v["sha"], "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(v["hmac"], "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8");
        assert_eq!(v["back"], "xin chào");
    }

    #[test]
    fn errors_and_timeout() {
        let out = run_script("throw new Error('boom')", &req(), &base(), Value::Null);
        assert_eq!(out.response.status, 500);
        assert!(out.error.unwrap().contains("boom"));

        let out = run_script("return {", &req(), &base(), Value::Null);
        assert!(out.error.unwrap().contains("SyntaxError"));

        let out = run_script("while(true){}", &req(), &base(), Value::Null);
        assert!(out.error.unwrap().contains("quá"));
    }
}
