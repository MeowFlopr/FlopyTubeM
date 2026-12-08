use serde_json::{Map, Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientProfile {
    WebRemix,
    AndroidMusic,
    Ios,
    TvHtml5,
}

impl ClientProfile {
    pub fn client_name(self) -> &'static str {
        match self {
            Self::WebRemix => "WEB_REMIX",
            Self::AndroidMusic => "ANDROID_MUSIC",
            Self::Ios => "IOS",
            Self::TvHtml5 => "TVHTML5",
        }
    }

    pub fn numeric_id(self) -> &'static str {
        match self {
            Self::WebRemix => "67",
            Self::AndroidMusic => "21",
            Self::Ios => "5",
            Self::TvHtml5 => "7",
        }
    }

    pub fn default_version(self) -> &'static str {
        match self {
            Self::WebRemix => "1.20261101.01.00",
            Self::AndroidMusic => "8.05.51",
            Self::Ios => "20.10.4",
            Self::TvHtml5 => "7.20260101.10.00",
        }
    }

    pub fn user_agent(self) -> &'static str {
        match self {
            Self::WebRemix => {
                "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
            }
            Self::AndroidMusic => {
                "com.google.android.apps.youtube.music/8.05.51 (Linux; U; Android 14; en_US; Pixel 8) gzip"
            }
            Self::Ios => {
                "com.google.ios.youtube/20.10.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X)"
            }
            Self::TvHtml5 => "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/Version",
        }
    }

    pub fn api_base(self) -> &'static str {
        match self {
            Self::WebRemix | Self::AndroidMusic => "https://music.youtube.com/youtubei/v1",
            Self::Ios | Self::TvHtml5 => "https://www.youtube.com/youtubei/v1",
        }
    }

    pub fn origin(self) -> Option<&'static str> {
        match self {
            Self::WebRemix => Some("https://music.youtube.com"),
            Self::TvHtml5 => Some("https://www.youtube.com"),
            Self::AndroidMusic | Self::Ios => None,
        }
    }

    pub fn is_web_browser_client(self) -> bool {
        matches!(self, Self::WebRemix | Self::TvHtml5)
    }

    pub fn supports_cookies(self) -> bool {
        matches!(self, Self::WebRemix | Self::TvHtml5)
    }

    pub fn requires_js_decipher(self) -> bool {
        matches!(self, Self::WebRemix | Self::TvHtml5)
    }

    pub fn build_context_json(
        self,
        hl: &str,
        gl: &str,
        visitor_data: Option<&str>,
        live_version_override: Option<&str>,
        signature_timestamp: Option<u64>,
        po_token: Option<&str>,
    ) -> Value {
        let mut client = Map::new();
        client.insert(
            "clientName".to_string(),
            Value::String(self.client_name().to_string()),
        );
        client.insert(
            "clientVersion".to_string(),
            Value::String(
                live_version_override
                    .unwrap_or_else(|| self.default_version())
                    .to_string(),
            ),
        );
        client.insert("hl".to_string(), Value::String(hl.to_string()));
        client.insert("gl".to_string(), Value::String(gl.to_string()));

        if let Some(vd) = visitor_data.filter(|s| !s.is_empty()) {
            client.insert("visitorData".to_string(), Value::String(vd.to_string()));
        }

        match self {
            Self::AndroidMusic => {
                client.insert("osName".to_string(), Value::String("Android".to_string()));
                client.insert("osVersion".to_string(), Value::String("14".to_string()));
                client.insert("androidSdkVersion".to_string(), json!(34));
                client.insert("deviceModel".to_string(), Value::String("Pixel 8".to_string()));
            }
            Self::Ios => {
                client.insert("deviceMake".to_string(), Value::String("Apple".to_string()));
                client.insert("deviceModel".to_string(), Value::String("iPhone16,2".to_string()));
                client.insert("osName".to_string(), Value::String("iPhone".to_string()));
                client.insert(
                    "osVersion".to_string(),
                    Value::String("18.3.2.22D82".to_string()),
                );
            }
            Self::WebRemix | Self::TvHtml5 => {}
        }

        let mut context = Map::new();
        context.insert("client".to_string(), Value::Object(client));
        context.insert("user".to_string(), json!({ "lockedSafetyMode": false }));

        let mut root = Map::new();
        root.insert("context".to_string(), Value::Object(context));

        if let Some(sts) = signature_timestamp.filter(|_| self.requires_js_decipher()) {
            let referer = match self {
                Self::WebRemix => "https://music.youtube.com/",
                Self::TvHtml5 => "https://www.youtube.com/tv",
                _ => "https://www.youtube.com/",
            };
            root.insert(
                "playbackContext".to_string(),
                json!({
                    "contentPlaybackContext": {
                        "html5Preference": "HTML5_PREF_WANTS",
                        "signatureTimestamp": sts,
                        "referer": referer,
                    }
                }),
            );
        }

        if let Some(token) = po_token.filter(|s| !s.is_empty()) {
            root.insert(
                "serviceIntegrityDimensions".to_string(),
                json!({ "poToken": token }),
            );
        }

        Value::Object(root)
    }
}

#[derive(Debug, Clone)]
pub struct RuntimeClientConfig {
    pub web_remix_version: String,
    pub visitor_data: Option<String>,
    pub data_sync_id: Option<String>,
    pub player_js_url: Option<String>,
    pub signature_timestamp: Option<u64>,
    pub api_key: Option<String>,
}

impl Default for RuntimeClientConfig {
    fn default() -> Self {
        Self {
            web_remix_version: ClientProfile::WebRemix.default_version().to_string(),
            visitor_data: None,
            data_sync_id: None,
            player_js_url: None,
            signature_timestamp: None,
            api_key: None,
        }
    }
}
