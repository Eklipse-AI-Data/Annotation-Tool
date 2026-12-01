//! Auto Label settings, stored as one nested `"auto_label"` object inside
//! config.json (`Config.raw`), so the Python tool simply ignores it.

use serde_json::{Map, Value};

pub const CONFIG_KEY: &str = "auto_label";

pub const DEFAULT_BASE_URL: &str = "http://127.0.0.1:8317/v1";

/// `reasoning_effort` choices as `(value, label)`; "" = don't send it (the
/// model's default). Codex models accept none/low/medium/high/xhigh/max;
/// an unsupported level comes back as an error naming the valid ones.
pub const REASONING_LEVELS: [(&str, &str); 7] = [
    ("", "Default"),
    ("none", "None"),
    ("low", "Low"),
    ("medium", "Medium"),
    ("high", "High"),
    ("xhigh", "Extra high"),
    ("max", "Max"),
];

pub fn reasoning_label(value: &str) -> String {
    REASONING_LEVELS
        .iter()
        .find(|(v, _)| *v == value)
        .map(|(_, l)| l.to_string())
        .unwrap_or_else(|| value.to_string())
}

/// Whether a listed model can label images (drops image-generation,
/// embedding, audio and review-only models).
pub fn is_labeling_model(id: &str) -> bool {
    let id = id.to_ascii_lowercase();
    !["image", "embedding", "tts", "whisper", "transcribe", "dall-e", "auto-review", "moderation"]
        .iter()
        .any(|bad| id.contains(bad))
}

/// One OpenAI-compatible endpoint the user can switch to.
#[derive(Debug, Clone, PartialEq)]
pub struct Endpoint {
    /// Shown in the endpoint dropdowns.
    pub name: String,
    /// OpenAI-compatible base URL (local CLIProxyAPI: `http://127.0.0.1:8317/v1`).
    pub base_url: String,
    /// Bearer token; for the app-run CLIProxyAPI it is the client key in its config.
    pub api_key: String,
    /// Model id as listed by `GET /models` of this endpoint.
    pub model: String,
    /// Optional `reasoning_effort` ("low" / "medium" / "high"); empty = omit.
    pub reasoning_effort: String,
    /// CLIProxyAPI on this computer, run by the app. It starts only when the
    /// user clicks Start and stops when the app closes.
    pub local_proxy: bool,
}

impl Default for Endpoint {
    fn default() -> Self {
        Self {
            name: "Local CLIProxyAPI".to_string(),
            base_url: DEFAULT_BASE_URL.to_string(),
            api_key: String::new(),
            model: String::new(),
            reasoning_effort: String::new(),
            local_proxy: true,
        }
    }
}

impl Endpoint {
    /// Reads an endpoint object; also reads the old flat `auto_label` keys.
    fn from_object(obj: &Map<String, Value>, legacy: bool) -> Self {
        let get_str = |key: &str| obj.get(key).and_then(Value::as_str).map(|v| v.trim().to_string());
        let mut e = Self::default();
        let local_key = if legacy { "proxy_managed" } else { "local_proxy" };
        e.local_proxy = obj.get(local_key).and_then(Value::as_bool).unwrap_or(!legacy);
        if legacy && !e.local_proxy {
            e.name = "Endpoint".to_string();
        }
        if let Some(v) = get_str("name").filter(|v| !v.is_empty()) {
            e.name = v;
        }
        if let Some(v) = get_str("base_url") {
            e.base_url = v;
        }
        if e.base_url.is_empty() && e.local_proxy {
            e.base_url = DEFAULT_BASE_URL.to_string();
        }
        if let Some(v) = get_str("api_key") {
            e.api_key = v;
        }
        if let Some(v) = get_str("model") {
            e.model = v;
        }
        if let Some(v) = get_str("reasoning_effort") {
            e.reasoning_effort = v;
        }
        e
    }

    fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("name".into(), Value::String(self.name.clone()));
        m.insert("base_url".into(), Value::String(self.base_url.clone()));
        m.insert("api_key".into(), Value::String(self.api_key.clone()));
        m.insert("model".into(), Value::String(self.model.clone()));
        m.insert("reasoning_effort".into(), Value::String(self.reasoning_effort.clone()));
        m.insert("local_proxy".into(), Value::Bool(self.local_proxy));
        Value::Object(m)
    }

    /// `base_url` without a trailing slash.
    pub fn base(&self) -> &str {
        self.base_url.trim().trim_end_matches('/')
    }

    /// The name, or the URL when the name is empty.
    pub fn label(&self) -> String {
        let name = self.name.trim();
        if name.is_empty() { self.base().to_string() } else { name.to_string() }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AutoLabelSettings {
    /// Saved endpoints; never empty.
    pub endpoints: Vec<Endpoint>,
    /// Index of the endpoint in use (clamped by [`Self::endpoint`]).
    pub active: usize,
    /// Parallel requests during a batch run.
    pub concurrency: usize,
    /// Images are downscaled so their longest side is at most this (px).
    pub max_side: u32,
    /// Example images sent per target class.
    pub max_examples_per_class: usize,
    /// Per-request read timeout (seconds).
    pub timeout_secs: u64,
    /// Path to cli-proxy-api(.exe); empty = look in `<app home>/cliproxy/`, the app home, PATH.
    pub proxy_exe: String,
    /// Custom CLIProxyAPI config.yaml; empty = the app writes its own.
    pub proxy_config: String,
}

impl Default for AutoLabelSettings {
    fn default() -> Self {
        Self {
            endpoints: vec![Endpoint::default()],
            active: 0,
            concurrency: 3,
            max_side: 1280,
            max_examples_per_class: 3,
            timeout_secs: 180,
            proxy_exe: String::new(),
            proxy_config: String::new(),
        }
    }
}

impl AutoLabelSettings {
    /// Settings with only this endpoint.
    #[cfg(test)]
    pub fn with_endpoint(endpoint: Endpoint) -> Self {
        Self { endpoints: vec![endpoint], ..Default::default() }
    }

    pub fn from_config(raw: &Map<String, Value>) -> Self {
        let mut s = Self::default();
        let Some(Value::Object(obj)) = raw.get(CONFIG_KEY) else {
            return s;
        };
        let get_str = |key: &str| obj.get(key).and_then(Value::as_str).map(|v| v.trim().to_string());
        let get_u64 = |key: &str| obj.get(key).and_then(Value::as_u64);
        match obj.get("endpoints").and_then(Value::as_array) {
            Some(list) => {
                let endpoints: Vec<Endpoint> =
                    list.iter().filter_map(Value::as_object).map(|o| Endpoint::from_object(o, false)).collect();
                if !endpoints.is_empty() {
                    s.endpoints = endpoints;
                }
            }
            // Config written before endpoints existed: one endpoint from the flat keys.
            None => s.endpoints = vec![Endpoint::from_object(obj, true)],
        }
        if let Some(v) = get_u64("active_endpoint") {
            s.active = (v as usize).min(s.endpoints.len() - 1);
        }
        if let Some(v) = get_u64("concurrency") {
            s.concurrency = (v as usize).clamp(1, 16);
        }
        if let Some(v) = get_u64("max_side") {
            s.max_side = (v as u32).clamp(256, 4096);
        }
        if let Some(v) = get_u64("max_examples_per_class") {
            s.max_examples_per_class = (v as usize).clamp(0, 10);
        }
        if let Some(v) = get_u64("timeout_secs") {
            s.timeout_secs = v.clamp(10, 900);
        }
        if let Some(v) = get_str("proxy_exe") {
            s.proxy_exe = v;
        }
        if let Some(v) = get_str("proxy_config") {
            s.proxy_config = v;
        }
        s
    }

    pub fn to_value(&self) -> Value {
        let mut m = Map::new();
        m.insert("endpoints".into(), Value::Array(self.endpoints.iter().map(Endpoint::to_value).collect()));
        m.insert("active_endpoint".into(), Value::from(self.active_index()));
        m.insert("concurrency".into(), Value::from(self.concurrency));
        m.insert("max_side".into(), Value::from(self.max_side));
        m.insert("max_examples_per_class".into(), Value::from(self.max_examples_per_class));
        m.insert("timeout_secs".into(), Value::from(self.timeout_secs));
        m.insert("proxy_exe".into(), Value::String(self.proxy_exe.clone()));
        m.insert("proxy_config".into(), Value::String(self.proxy_config.clone()));
        Value::Object(m)
    }

    /// Writes these settings into a raw config map (caller saves the file).
    pub fn store(&self, raw: &mut Map<String, Value>) {
        raw.insert(CONFIG_KEY.into(), self.to_value());
    }

    /// Index of the endpoint in use.
    pub fn active_index(&self) -> usize {
        self.active.min(self.endpoints.len().saturating_sub(1))
    }

    /// The endpoint in use.
    pub fn endpoint(&self) -> &Endpoint {
        &self.endpoints[self.active_index()]
    }

    pub fn endpoint_mut(&mut self) -> &mut Endpoint {
        let i = self.active_index();
        &mut self.endpoints[i]
    }

    /// Base URL of the endpoint in use, without a trailing slash.
    pub fn base(&self) -> &str {
        self.endpoint().base()
    }

    /// Why a request can't be made yet, if anything is missing.
    pub fn missing(&self) -> Option<&'static str> {
        if self.base().is_empty() {
            Some("Set the endpoint URL in Settings → Auto Label.")
        } else if self.endpoint().model.trim().is_empty() {
            Some("Pick a model in Settings → Auto Label (use Test connection to list them).")
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_when_missing() {
        let s = AutoLabelSettings::from_config(&Map::new());
        assert_eq!(s, AutoLabelSettings::default());
        assert_eq!(s.base(), "http://127.0.0.1:8317/v1");
        assert!(s.endpoint().local_proxy);
    }

    #[test]
    fn round_trip_and_clamp() {
        let mut s = AutoLabelSettings::default();
        s.endpoint_mut().model = "gpt-x".into();
        s.endpoint_mut().api_key = "k".into();
        s.endpoints.push(Endpoint {
            name: "Remote".into(),
            base_url: "https://proxy.example.com/v1/".into(),
            api_key: "r".into(),
            model: "glm".into(),
            reasoning_effort: "high".into(),
            local_proxy: false,
        });
        s.active = 1;
        s.proxy_exe = "C:/tools/cli-proxy-api.exe".into();
        let mut raw = Map::new();
        s.store(&mut raw);
        let back = AutoLabelSettings::from_config(&raw);
        assert_eq!(back, s);
        assert_eq!(back.base(), "https://proxy.example.com/v1");
        assert_eq!(back.endpoint().model, "glm");

        let mut obj = Map::new();
        obj.insert("concurrency".into(), Value::from(999));
        obj.insert("max_side".into(), Value::from(1));
        obj.insert("active_endpoint".into(), Value::from(7));
        let mut raw = Map::new();
        raw.insert(CONFIG_KEY.into(), Value::Object(obj));
        let s = AutoLabelSettings::from_config(&raw);
        assert_eq!(s.concurrency, 16);
        assert_eq!(s.max_side, 256);
        assert_eq!(s.active, 0);
    }

    #[test]
    fn reads_old_flat_config() {
        let old = serde_json::json!({
            "base_url": "https://proxy.example.com/v1",
            "api_key": "k",
            "model": "gpt-x",
            "reasoning_effort": "low",
            "proxy_managed": false,
        });
        let mut raw = Map::new();
        raw.insert(CONFIG_KEY.into(), old);
        let s = AutoLabelSettings::from_config(&raw);
        assert_eq!(s.endpoints.len(), 1);
        let e = s.endpoint();
        assert_eq!((e.base(), e.api_key.as_str(), e.model.as_str()), ("https://proxy.example.com/v1", "k", "gpt-x"));
        assert_eq!(e.reasoning_effort, "low");
        assert!(!e.local_proxy);
    }

    #[test]
    fn filters_non_labeling_models() {
        assert!(is_labeling_model("gpt-6.1-terra"));
        assert!(is_labeling_model("gpt-6-chat-thinking"));
        assert!(!is_labeling_model("gpt-image-2.6"));
        assert!(!is_labeling_model("codex-auto-review"));
        assert_eq!(reasoning_label("xhigh"), "Extra high");
        assert_eq!(reasoning_label(""), "Default");
        assert_eq!(reasoning_label("weird"), "weird");
    }

    #[test]
    fn missing_reports_model() {
        let s = AutoLabelSettings::default();
        assert!(s.missing().is_some());
        let s = AutoLabelSettings::with_endpoint(Endpoint { model: "m".into(), ..Default::default() });
        assert!(s.missing().is_none());
    }
}
