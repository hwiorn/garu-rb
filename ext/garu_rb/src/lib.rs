//! Native Ruby bindings for the `garu-core` Korean morphological analyzer.
//!
//! The `base.gmdl` dictionary model is embedded directly into the compiled
//! binary via `include_bytes!`, so callers need no external model file at run
//! time. Custom models can still be loaded via `Garu::Analyzer.from_bytes` or
//! `Garu::Analyzer.from_file`.

use garu_core::model::{Analyzer as GaruCoreAnalyzer, AnalyzerOptions};
use garu_core::types::{AnalyzeResult, Token};
use magnus::value::ReprValue;
use magnus::{
    function, method, prelude::*, Error, RArray, RHash, RString, Ruby, Value,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value as JsonValue};
use std::collections::HashSet;
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

const SCHEMA_VERSION: &str = "omnia.garu.native.v1";
const ABI_VERSION: i64 = 1;
const TOKENIZER_NAME: &str = "garu-ko-v1";
const DEFAULT_MAX_ANALYZE_CHARS: usize = 512;
const DEFAULT_POS_FILTER: &[&str] = &["NNG", "NNP", "VA", "XR", "SL", "SH", "SN"];

static EMBEDDED_MODEL_BYTES: &[u8] = include_bytes!("../assets/codebook.gmdl");

static SHARED_ANALYZER: OnceLock<Result<Arc<GaruCoreAnalyzer>, String>> = OnceLock::new();
static SHARED_ANALYZER_JAMO: OnceLock<Result<Arc<GaruCoreAnalyzer>, String>> = OnceLock::new();
static MODEL_LOAD_COUNT: AtomicUsize = AtomicUsize::new(0);

fn shared_analyzer(normalize_jamo: bool) -> Result<Arc<GaruCoreAnalyzer>, Error> {
    let lock = if normalize_jamo {
        &SHARED_ANALYZER_JAMO
    } else {
        &SHARED_ANALYZER
    };
    let result = lock.get_or_init(|| {
        MODEL_LOAD_COUNT.fetch_add(1, Ordering::SeqCst);
        let opts = AnalyzerOptions { normalize_jamo };
        GaruCoreAnalyzer::from_bytes_with_options(EMBEDDED_MODEL_BYTES, opts).map(Arc::new)
    });
    match result {
        Ok(analyzer) => Ok(Arc::clone(analyzer)),
        Err(msg) => Err(Error::new(
            Ruby::get().expect("ruby runtime").exception_runtime_error(),
            format!("failed to load embedded Garu model: {msg}"),
        )),
    }
}

fn segment_text(text: &str, max_chars: usize) -> Vec<String> {
    if text.is_empty() || max_chars == 0 {
        return Vec::new();
    }
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max_chars {
        return vec![text.to_string()];
    }

    let mut segments = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let mut end = (start + max_chars).min(chars.len());
        if end < chars.len() {
            if let Some(ws_pos) = (start..end).rev().find(|&i| chars[i].is_whitespace()) {
                if ws_pos >= start {
                    end = ws_pos + 1;
                }
            }
        }
        segments.push(chars[start..end].iter().collect());
        start = end;
    }
    segments
}

fn pos_filter_set(pos_filter: Option<Vec<String>>) -> HashSet<String> {
    match pos_filter {
        Some(list) => list.into_iter().collect(),
        None => DEFAULT_POS_FILTER.iter().map(|s| (*s).to_string()).collect(),
    }
}

fn filtered_tokenize(
    analyzer: &GaruCoreAnalyzer,
    text: &str,
    pos_filter: Option<Vec<String>>,
) -> Vec<String> {
    if text.trim().is_empty() {
        return Vec::new();
    }
    let allowed = pos_filter_set(pos_filter);
    let mut out = Vec::new();
    for seg in segment_text(text, DEFAULT_MAX_ANALYZE_CHARS) {
        if seg.trim().is_empty() {
            continue;
        }
        let res = analyzer.analyze(&seg);
        for tok in res.tokens {
            if allowed.contains(tok.pos.as_str()) {
                let normalized = tok.text.trim().to_lowercase();
                if !normalized.is_empty() {
                    out.push(normalized);
                }
            }
        }
    }
    out
}

fn token_to_hash(ruby: &Ruby, tok: &Token) -> Result<RHash, Error> {
    let h = ruby.hash_new();
    h.aset("text", tok.text.as_str())?;
    h.aset("pos", tok.pos.as_str())?;
    h.aset("start", tok.start as i64)?;
    h.aset("end", tok.end as i64)?;
    h.aset("score", tok.score)?;
    Ok(h)
}

fn result_to_hash(ruby: &Ruby, res: &AnalyzeResult) -> Result<RHash, Error> {
    let tokens = ruby.ary_new_capa(res.tokens.len());
    for tok in &res.tokens {
        tokens.push(token_to_hash(ruby, tok)?)?;
    }
    let h = ruby.hash_new();
    h.aset("tokens", tokens)?;
    h.aset("score", res.score)?;
    h.aset("elapsed_ms", res.elapsed_ms)?;
    Ok(h)
}

fn analyze_internal(ruby: &Ruby, analyzer: &GaruCoreAnalyzer, text: &str) -> Result<RHash, Error> {
    if text.trim().is_empty() {
        let h = ruby.hash_new();
        h.aset("tokens", ruby.ary_new())?;
        h.aset("score", 0.0f64)?;
        h.aset("elapsed_ms", 0.0f64)?;
        return Ok(h);
    }
    let res = analyzer.analyze(text);
    result_to_hash(ruby, &res)
}

#[magnus::wrap(class = "Garu::Analyzer", free_immediately, size)]
struct RbAnalyzer {
    inner: Arc<GaruCoreAnalyzer>,
    normalize_jamo: bool,
}

impl RbAnalyzer {
    fn default_instance(normalize_jamo: bool) -> Result<Self, Error> {
        Ok(Self {
            inner: shared_analyzer(normalize_jamo)?,
            normalize_jamo,
        })
    }

    fn from_bytes(bytes: RString, normalize_jamo: bool) -> Result<Self, Error> {
        let slice = unsafe { bytes.as_slice() };
        let opts = AnalyzerOptions { normalize_jamo };
        let analyzer = GaruCoreAnalyzer::from_bytes_with_options(slice, opts).map_err(|msg| {
            Error::new(
                Ruby::get().expect("ruby runtime").exception_arg_error(),
                format!("failed to load Garu model bytes: {msg}"),
            )
        })?;
        Ok(Self {
            inner: Arc::new(analyzer),
            normalize_jamo,
        })
    }

    fn from_file(path: String, normalize_jamo: bool) -> Result<Self, Error> {
        let data = fs::read(&path).map_err(|err| {
            Error::new(
                Ruby::get().expect("ruby runtime").exception_io_error(),
                format!("failed to read Garu model file {path}: {err}"),
            )
        })?;
        let opts = AnalyzerOptions { normalize_jamo };
        let analyzer = GaruCoreAnalyzer::from_bytes_with_options(&data, opts).map_err(|msg| {
            Error::new(
                Ruby::get().expect("ruby runtime").exception_arg_error(),
                format!("failed to load Garu model file {path}: {msg}"),
            )
        })?;
        Ok(Self {
            inner: Arc::new(analyzer),
            normalize_jamo,
        })
    }

    fn normalize_jamo(&self) -> bool {
        self.normalize_jamo
    }

    fn analyze(ruby: &Ruby, rb_self: &Self, text: String) -> Result<RHash, Error> {
        analyze_internal(ruby, &rb_self.inner, &text)
    }

    fn analyze_batch(ruby: &Ruby, rb_self: &Self, texts: Vec<String>) -> Result<RArray, Error> {
        let out = ruby.ary_new_capa(texts.len());
        for text in texts {
            out.push(analyze_internal(ruby, &rb_self.inner, &text)?)?;
        }
        Ok(out)
    }

    fn analyze_topn(ruby: &Ruby, rb_self: &Self, text: String, n: usize) -> Result<RArray, Error> {
        if text.trim().is_empty() || n == 0 {
            return Ok(ruby.ary_new());
        }
        let results = rb_self.inner.analyze_topn(&text, n);
        let out = ruby.ary_new_capa(results.len());
        for res in &results {
            out.push(result_to_hash(ruby, res)?)?;
        }
        Ok(out)
    }

    fn tokenize(
        &self,
        text: String,
        pos_filter: Option<Vec<String>>,
    ) -> Vec<String> {
        filtered_tokenize(&self.inner, &text, pos_filter)
    }

    fn tokenize_batch(
        &self,
        texts: Vec<String>,
        pos_filter: Option<Vec<String>>,
    ) -> Vec<Vec<String>> {
        texts
            .into_iter()
            .map(|text| filtered_tokenize(&self.inner, &text, pos_filter.clone()))
            .collect()
    }

    fn raw_tokenize(&self, text: String) -> Vec<String> {
        if text.trim().is_empty() {
            return Vec::new();
        }
        self.inner.tokenize(&text)
    }
}

fn native_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

fn embedded_model_bytes() -> usize {
    EMBEDDED_MODEL_BYTES.len()
}

fn capabilities(ruby: &Ruby) -> Result<RHash, Error> {
    let h = ruby.hash_new();
    h.aset("extension_name", "garu_rb")?;
    h.aset("gem_name", "garu-rb")?;
    h.aset("version", env!("CARGO_PKG_VERSION"))?;
    h.aset("abi_version", ABI_VERSION)?;
    h.aset("tokenizer_name", TOKENIZER_NAME)?;
    h.aset("embedded_model_bytes", EMBEDDED_MODEL_BYTES.len())?;
    h.aset(
        "model_loaded",
        SHARED_ANALYZER.get().is_some() || SHARED_ANALYZER_JAMO.get().is_some(),
    )?;
    h.aset("model_load_count", MODEL_LOAD_COUNT.load(Ordering::SeqCst))?;
    h.aset("max_analyze_chars", DEFAULT_MAX_ANALYZE_CHARS)?;
    let filter = ruby.ary_new_capa(DEFAULT_POS_FILTER.len());
    for pos in DEFAULT_POS_FILTER {
        filter.push(*pos)?;
    }
    h.aset("default_pos_filter", filter)?;
    let ops = ruby.ary_new();
    for op in [
        "capabilities",
        "analyze",
        "analyze_batch",
        "analyze_topn",
        "tokenize",
        "tokenize_batch",
        "raw_tokenize",
        "segment",
    ] {
        ops.push(op)?;
    }
    h.aset("operations", ops)?;
    Ok(h)
}

fn rb_segment(text: String, max_chars: usize) -> Vec<String> {
    segment_text(&text, max_chars)
}

fn rb_analyze(ruby: &Ruby, text: String, normalize_jamo: bool) -> Result<RHash, Error> {
    let analyzer = shared_analyzer(normalize_jamo)?;
    analyze_internal(ruby, &analyzer, &text)
}

fn rb_analyze_batch(
    ruby: &Ruby,
    texts: Vec<String>,
    normalize_jamo: bool,
) -> Result<RArray, Error> {
    let analyzer = shared_analyzer(normalize_jamo)?;
    let out = ruby.ary_new_capa(texts.len());
    for text in texts {
        out.push(analyze_internal(ruby, &analyzer, &text)?)?;
    }
    Ok(out)
}

fn rb_analyze_topn(
    ruby: &Ruby,
    text: String,
    n: usize,
    normalize_jamo: bool,
) -> Result<RArray, Error> {
    if text.trim().is_empty() || n == 0 {
        return Ok(ruby.ary_new());
    }
    let analyzer = shared_analyzer(normalize_jamo)?;
    let results = analyzer.analyze_topn(&text, n);
    let out = ruby.ary_new_capa(results.len());
    for res in &results {
        out.push(result_to_hash(ruby, res)?)?;
    }
    Ok(out)
}

fn rb_tokenize(
    text: String,
    pos_filter: Option<Vec<String>>,
    normalize_jamo: bool,
) -> Result<Vec<String>, Error> {
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let analyzer = shared_analyzer(normalize_jamo)?;
    Ok(filtered_tokenize(&analyzer, &text, pos_filter))
}

fn rb_tokenize_batch(
    texts: Vec<String>,
    pos_filter: Option<Vec<String>>,
    normalize_jamo: bool,
) -> Result<Vec<Vec<String>>, Error> {
    if texts.iter().all(|t| t.trim().is_empty()) {
        return Ok(texts.into_iter().map(|_| Vec::new()).collect());
    }
    let analyzer = shared_analyzer(normalize_jamo)?;
    Ok(texts
        .into_iter()
        .map(|text| filtered_tokenize(&analyzer, &text, pos_filter.clone()))
        .collect())
}

fn rb_raw_tokenize(text: String, normalize_jamo: bool) -> Result<Vec<String>, Error> {
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    let analyzer = shared_analyzer(normalize_jamo)?;
    Ok(analyzer.tokenize(&text))
}

#[derive(Deserialize)]
struct RequestEnvelope {
    schema_version: Option<String>,
    operation: String,
    #[serde(flatten)]
    params: JsonValue,
}

#[derive(Serialize)]
struct TokenJson {
    text: String,
    pos: String,
    start: usize,
    end: usize,
    score: Option<f32>,
}

#[derive(Serialize)]
struct AnalyzeJson {
    tokens: Vec<TokenJson>,
    score: f64,
    elapsed_ms: f64,
}

fn to_analyze_json(res: &AnalyzeResult) -> AnalyzeJson {
    AnalyzeJson {
        tokens: res
            .tokens
            .iter()
            .map(|t| TokenJson {
                text: t.text.clone(),
                pos: t.pos.as_str().to_string(),
                start: t.start,
                end: t.end,
                score: t.score,
            })
            .collect(),
        score: res.score as f64,
        elapsed_ms: res.elapsed_ms,
    }
}

fn dispatch_json(request_json: &str) -> Result<JsonValue, (&'static str, String)> {
    let envelope: RequestEnvelope = serde_json::from_str(request_json)
        .map_err(|err| ("invalid_request", format!("malformed JSON: {err}")))?;

    if let Some(version) = envelope.schema_version.as_deref() {
        if version != SCHEMA_VERSION {
            return Err((
                "invalid_request",
                format!("unsupported schema_version: {version}"),
            ));
        }
    }

    let normalize_jamo = envelope
        .params
        .get("normalize_jamo")
        .and_then(|v| v.as_bool())
        .unwrap_or(false);

    match envelope.operation.as_str() {
        "capabilities" => Ok(json!({
            "extension_name": "garu_rb",
            "gem_name": "garu-rb",
            "version": env!("CARGO_PKG_VERSION"),
            "abi_version": ABI_VERSION,
            "tokenizer_name": TOKENIZER_NAME,
            "embedded_model_bytes": EMBEDDED_MODEL_BYTES.len(),
            "model_loaded": SHARED_ANALYZER.get().is_some() || SHARED_ANALYZER_JAMO.get().is_some(),
            "model_load_count": MODEL_LOAD_COUNT.load(Ordering::SeqCst),
            "max_analyze_chars": DEFAULT_MAX_ANALYZE_CHARS,
            "default_pos_filter": DEFAULT_POS_FILTER,
            "operations": [
                "capabilities",
                "analyze",
                "analyze_batch",
                "analyze_topn",
                "tokenize",
                "tokenize_batch",
                "raw_tokenize",
                "segment"
            ]
        })),
        "segment" => {
            let text = envelope
                .params
                .get("text")
                .and_then(|v| v.as_str())
                .ok_or(("invalid_request", "missing string field: text".to_string()))?;
            let max_chars = envelope
                .params
                .get("max_chars")
                .and_then(|v| v.as_u64())
                .unwrap_or(DEFAULT_MAX_ANALYZE_CHARS as u64) as usize;
            Ok(json!({ "segments": segment_text(text, max_chars) }))
        }
        "analyze" => {
            let text = envelope
                .params
                .get("text")
                .and_then(|v| v.as_str())
                .ok_or(("invalid_request", "missing string field: text".to_string()))?;
            if text.trim().is_empty() {
                return Ok(json!({ "tokens": [], "score": 0.0, "elapsed_ms": 0.0 }));
            }
            let analyzer = shared_analyzer(normalize_jamo)
                .map_err(|e| ("model_load_failed", e.to_string()))?;
            let res = analyzer.analyze(text);
            serde_json::to_value(to_analyze_json(&res))
                .map_err(|e| ("serialization_error", e.to_string()))
        }
        "analyze_topn" => {
            let text = envelope
                .params
                .get("text")
                .and_then(|v| v.as_str())
                .ok_or(("invalid_request", "missing string field: text".to_string()))?;
            let n = envelope
                .params
                .get("n")
                .and_then(|v| v.as_u64())
                .unwrap_or(5) as usize;
            if text.trim().is_empty() || n == 0 {
                return Ok(json!({ "results": [] }));
            }
            let analyzer = shared_analyzer(normalize_jamo)
                .map_err(|e| ("model_load_failed", e.to_string()))?;
            let results: Vec<AnalyzeJson> =
                analyzer.analyze_topn(text, n).iter().map(to_analyze_json).collect();
            Ok(json!({ "results": results }))
        }
        "analyze_batch" => {
            let texts: Vec<String> = envelope
                .params
                .get("texts")
                .ok_or(("invalid_request", "missing field: texts".to_string()))
                .and_then(|v| {
                    serde_json::from_value(v.clone())
                        .map_err(|e| ("invalid_request", e.to_string()))
                })?;
            let analyzer = if texts.iter().any(|t| !t.trim().is_empty()) {
                Some(
                    shared_analyzer(normalize_jamo)
                        .map_err(|e| ("model_load_failed", e.to_string()))?,
                )
            } else {
                None
            };
            let results: Vec<AnalyzeJson> = texts
                .iter()
                .map(|text| match &analyzer {
                    Some(ana) if !text.trim().is_empty() => to_analyze_json(&ana.analyze(text)),
                    _ => AnalyzeJson {
                        tokens: Vec::new(),
                        score: 0.0,
                        elapsed_ms: 0.0,
                    },
                })
                .collect();
            Ok(json!({ "results": results }))
        }
        "tokenize" => {
            let text = envelope
                .params
                .get("text")
                .and_then(|v| v.as_str())
                .ok_or(("invalid_request", "missing string field: text".to_string()))?;
            let pos_filter: Option<Vec<String>> = envelope
                .params
                .get("pos_filter")
                .and_then(|v| if v.is_null() { None } else { Some(v.clone()) })
                .map(serde_json::from_value)
                .transpose()
                .map_err(|e| ("invalid_request", e.to_string()))?;
            let tokens = if text.trim().is_empty() {
                Vec::new()
            } else {
                let analyzer = shared_analyzer(normalize_jamo)
                    .map_err(|e| ("model_load_failed", e.to_string()))?;
                filtered_tokenize(&analyzer, text, pos_filter)
            };
            Ok(json!({ "tokenizer": TOKENIZER_NAME, "tokens": tokens }))
        }
        "tokenize_batch" => {
            let texts: Vec<String> = envelope
                .params
                .get("texts")
                .ok_or(("invalid_request", "missing field: texts".to_string()))
                .and_then(|v| {
                    serde_json::from_value(v.clone())
                        .map_err(|e| ("invalid_request", e.to_string()))
                })?;
            let pos_filter: Option<Vec<String>> = envelope
                .params
                .get("pos_filter")
                .and_then(|v| if v.is_null() { None } else { Some(v.clone()) })
                .map(serde_json::from_value)
                .transpose()
                .map_err(|e| ("invalid_request", e.to_string()))?;
            let analyzer = if texts.iter().any(|t| !t.trim().is_empty()) {
                Some(
                    shared_analyzer(normalize_jamo)
                        .map_err(|e| ("model_load_failed", e.to_string()))?,
                )
            } else {
                None
            };
            let results: Vec<Vec<String>> = texts
                .iter()
                .map(|text| match &analyzer {
                    Some(ana) if !text.trim().is_empty() => {
                        filtered_tokenize(ana, text, pos_filter.clone())
                    }
                    _ => Vec::new(),
                })
                .collect();
            Ok(json!({ "tokenizer": TOKENIZER_NAME, "results": results }))
        }
        "raw_tokenize" => {
            let text = envelope
                .params
                .get("text")
                .and_then(|v| v.as_str())
                .ok_or(("invalid_request", "missing string field: text".to_string()))?;
            let tokens = if text.trim().is_empty() {
                Vec::new()
            } else {
                let analyzer = shared_analyzer(normalize_jamo)
                    .map_err(|e| ("model_load_failed", e.to_string()))?;
                analyzer.tokenize(text)
            };
            Ok(json!({ "tokens": tokens }))
        }
        other => Err((
            "unsupported_operation",
            format!("unsupported Garu native operation: {other}"),
        )),
    }
}

fn invoke_json(request_json: String) -> String {
    let outcome = catch_unwind(AssertUnwindSafe(|| dispatch_json(&request_json)));
    let envelope = match outcome {
        Ok(Ok(data)) => json!({
            "schema_version": SCHEMA_VERSION,
            "ok": true,
            "data": data
        }),
        Ok(Err((code, message))) => json!({
            "schema_version": SCHEMA_VERSION,
            "ok": false,
            "error": { "code": code, "message": message }
        }),
        Err(panic_payload) => {
            let detail = if let Some(s) = panic_payload.downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = panic_payload.downcast_ref::<String>() {
                s.clone()
            } else {
                "native Garu operation panicked".to_string()
            };
            json!({
                "schema_version": SCHEMA_VERSION,
                "ok": false,
                "error": { "code": "native_panic", "message": detail }
            })
        }
    };
    serde_json::to_string(&envelope).unwrap_or_else(|_| {
        r#"{"schema_version":"omnia.garu.native.v1","ok":false,"error":{"code":"serialization_error","message":"failed to serialize response"}}"#.to_string()
    })
}

#[magnus::init]
fn init(ruby: &Ruby) -> Result<(), Error> {
    let module = ruby.define_module("Garu")?;
    module.const_set("ABI_VERSION", ABI_VERSION)?;
    module.const_set("SCHEMA_VERSION", SCHEMA_VERSION)?;
    module.const_set("TOKENIZER_NAME", TOKENIZER_NAME)?;
    module.const_set("DEFAULT_MAX_ANALYZE_CHARS", DEFAULT_MAX_ANALYZE_CHARS)?;
    let pos_filter = ruby.ary_new_capa(DEFAULT_POS_FILTER.len());
    for pos in DEFAULT_POS_FILTER {
        pos_filter.push(*pos)?;
    }
    pos_filter.freeze();
    module.const_set("DEFAULT_POS_FILTER", pos_filter)?;

    module.define_singleton_method("native_version", function!(native_version, 0))?;
    module.define_singleton_method("embedded_model_bytes", function!(embedded_model_bytes, 0))?;
    module.define_singleton_method("capabilities", function!(capabilities, 0))?;
    module.define_singleton_method("_segment", function!(rb_segment, 2))?;
    module.define_singleton_method("_analyze", function!(rb_analyze, 2))?;
    module.define_singleton_method("_analyze_batch", function!(rb_analyze_batch, 2))?;
    module.define_singleton_method("_analyze_topn", function!(rb_analyze_topn, 3))?;
    module.define_singleton_method("_tokenize", function!(rb_tokenize, 3))?;
    module.define_singleton_method("_tokenize_batch", function!(rb_tokenize_batch, 3))?;
    module.define_singleton_method("_raw_tokenize", function!(rb_raw_tokenize, 2))?;
    module.define_singleton_method("invoke_json", function!(invoke_json, 1))?;

    let analyzer_class = module.define_class("Analyzer", ruby.class_object())?;
    analyzer_class.define_singleton_method("_default", function!(RbAnalyzer::default_instance, 1))?;
    analyzer_class.define_singleton_method("_from_bytes", function!(RbAnalyzer::from_bytes, 2))?;
    analyzer_class.define_singleton_method("_from_file", function!(RbAnalyzer::from_file, 2))?;
    analyzer_class.define_method("normalize_jamo?", method!(RbAnalyzer::normalize_jamo, 0))?;
    analyzer_class.define_method("analyze", method!(RbAnalyzer::analyze, 1))?;
    analyzer_class.define_method("analyze_batch", method!(RbAnalyzer::analyze_batch, 1))?;
    analyzer_class.define_method("_analyze_topn", method!(RbAnalyzer::analyze_topn, 2))?;
    analyzer_class.define_method("_tokenize", method!(RbAnalyzer::tokenize, 2))?;
    analyzer_class.define_method("_tokenize_batch", method!(RbAnalyzer::tokenize_batch, 2))?;
    analyzer_class.define_method("raw_tokenize", method!(RbAnalyzer::raw_tokenize, 1))?;

    // Touch Value so imports stay clean across magnus versions.
    let _: Value = module.as_value();
    Ok(())
}
