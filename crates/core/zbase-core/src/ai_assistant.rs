use crate::{DbError, TableSchemaInfo};
use rustls::pki_types::ServerName;
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AiProviderKind {
    #[default]
    Ollama,
    OpenAiCompat,
}

impl AiProviderKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ollama => "Ollama (Local)",
            Self::OpenAiCompat => "OpenAI-Compat",
        }
    }

    pub fn from_config_str(s: &str) -> Self {
        if s.eq_ignore_ascii_case("openai") || s.eq_ignore_ascii_case("OpenAiCompat") {
            Self::OpenAiCompat
        } else {
            Self::Ollama
        }
    }

    pub fn to_config_str(self) -> &'static str {
        match self {
            Self::Ollama => "ollama",
            Self::OpenAiCompat => "openai",
        }
    }

    pub fn default_endpoint(self) -> &'static str {
        match self {
            Self::Ollama => "http://127.0.0.1:11434",
            Self::OpenAiCompat => "https://api.openai.com",
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            Self::Ollama => "qwen2.5-coder:7b",
            Self::OpenAiCompat => "gpt-4o-mini",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Ollama => Self::OpenAiCompat,
            Self::OpenAiCompat => Self::Ollama,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AiTaskKind {
    GenerateSql,
    FixError,
    AdvisePlan,
}

impl AiTaskKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::GenerateSql => "Generate SQL",
            Self::FixError => "Fix Error",
            Self::AdvisePlan => "Advise Plan",
        }
    }
}

#[derive(Debug, Clone)]
pub struct AiConfig {
    pub provider: AiProviderKind,
    pub endpoint: String,
    pub model: String,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ParsedHttpUrl {
    pub use_tls: bool,
    pub host: String,
    pub port: u16,
    pub path: String,
}

pub(crate) fn parse_http_url(raw: &str, provider: AiProviderKind) -> Result<ParsedHttpUrl, DbError> {
    let trimmed = raw.trim().trim_end_matches('/');
    let (use_tls, rest, default_port) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, r, 443u16)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (false, r, 80u16)
    } else {
        return Err(DbError::Query(
            "AI endpoint must start with http:// or https://".into(),
        ));
    };
    let (host_port, base_path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    };
    let (host, port) = if let Some(colon) = host_port.rfind(':') {
        let h = &host_port[..colon];
        let p = host_port[colon + 1..]
            .parse::<u16>()
            .map_err(|_| DbError::Query(format!("invalid port in AI endpoint: {host_port}")))?;
        (h.to_string(), p)
    } else {
        (host_port.to_string(), default_port)
    };
    if host.is_empty() {
        return Err(DbError::Query("AI endpoint host cannot be empty".into()));
    }
    let path = match provider {
        AiProviderKind::Ollama => {
            if base_path.ends_with("/api/chat") {
                base_path.to_string()
            } else {
                format!("{base_path}/api/chat")
            }
        }
        AiProviderKind::OpenAiCompat => {
            if base_path.ends_with("/chat/completions") {
                base_path.to_string()
            } else if base_path.ends_with("/v1") {
                format!("{base_path}/chat/completions")
            } else {
                format!("{base_path}/v1/chat/completions")
            }
        }
    };
    Ok(ParsedHttpUrl {
        use_tls,
        host,
        port,
        path,
    })
}

/// Builds a strictly metadata-only schema summary (no table row values leave the local process).
pub fn build_schema_context(tables: &[TableSchemaInfo], max_tables: usize) -> String {
    let mut out = String::new();
    for tbl in tables.iter().take(max_tables) {
        out.push_str("TABLE ");
        out.push_str(&tbl.key());
        out.push_str(" (");
        for (i, col) in tbl.columns.iter().take(40).enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            out.push_str(&col.name);
            out.push(' ');
            out.push_str(&col.sql_type);
            if col.is_primary_key {
                out.push_str(" PK");
            }
        }
        out.push_str(")\n");
    }
    out
}

pub fn build_ai_prompts(
    task: AiTaskKind,
    dialect_label: &str,
    schema_ctx: &str,
    user_prompt: &str,
    active_sql: &str,
    last_error: Option<&str>,
    plan_summary: Option<&str>,
) -> (String, String) {
    let system = format!(
        "You are an expert {dialect_label} database engineer. Use ONLY the provided schema metadata. \
Return concise, accurate SQL inside a single ```sql fenced code block when writing or fixing SQL."
    );
    let schema_block = if schema_ctx.trim().is_empty() {
        "(No cached table schema metadata)".to_string()
    } else {
        schema_ctx.to_string()
    };
    let user = match task {
        AiTaskKind::GenerateSql => format!(
            "Dialect: {dialect_label}\nSchema:\n{schema_block}\nRequest:\n{user_prompt}"
        ),
        AiTaskKind::FixError => format!(
            "Dialect: {dialect_label}\nSchema:\n{schema_block}\nFailing SQL:\n{active_sql}\nError:\n{}\nNotes:\n{user_prompt}",
            last_error.unwrap_or("(no recorded error)")
        ),
        AiTaskKind::AdvisePlan => format!(
            "Dialect: {dialect_label}\nSchema:\n{schema_block}\nSQL:\n{active_sql}\nExecution Plan Summary:\n{}\nQuestion:\n{user_prompt}",
            plan_summary.unwrap_or("(no execution plan attached)")
        ),
    };
    (system, user)
}

pub fn extract_sql_from_markdown(reply: &str) -> String {
    if let Some(start) = reply.find("```") {
        let after = &reply[start + 3..];
        let body_start = after.find('\n').map(|i| i + 1).unwrap_or(0);
        let rest = &after[body_start..];
        if let Some(end) = rest.find("```") {
            return rest[..end].trim().to_string();
        }
    }
    reply.trim().to_string()
}

pub fn send_ai_prompt(
    cfg: &AiConfig,
    api_key: Option<&str>,
    system: &str,
    user: &str,
) -> Result<String, DbError> {
    let parsed = parse_http_url(&cfg.endpoint, cfg.provider)?;
    let model = if cfg.model.trim().is_empty() {
        cfg.provider.default_model()
    } else {
        cfg.model.trim()
    };
    let payload = match cfg.provider {
        AiProviderKind::Ollama => json!({
            "model": model,
            "stream": false,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": user}
            ]
        }),
        AiProviderKind::OpenAiCompat => json!({
            "model": model,
            "temperature": 0.1,
            "messages": [
                {"role": "system", "content": system},
                {"role": "user", "content": user}
            ]
        }),
    };
    let body_bytes = serde_json::to_vec(&payload)
        .map_err(|e| DbError::Query(format!("JSON encode failed: {e}")))?;

    let mut req = format!(
        "POST {} HTTP/1.1\r\nHost: {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        parsed.path,
        parsed.host,
        body_bytes.len()
    );
    if let Some(key) = api_key.map(str::trim).filter(|k| !k.is_empty()) {
        req.push_str(&format!("Authorization: Bearer {key}\r\n"));
    }
    req.push_str("\r\n");

    let addr_str = format!("{}:{}", parsed.host, parsed.port);
    let addr = addr_str
        .to_socket_addrs()
        .map_err(|e| DbError::Connection(format!("DNS resolve failed for {addr_str}: {e}")))?
        .next()
        .ok_or_else(|| DbError::Connection(format!("no address resolved for {addr_str}")))?;
    let tcp = TcpStream::connect_timeout(&addr, Duration::from_secs(15))
        .map_err(|e| DbError::Connection(format!("connect failed ({addr_str}): {e}")))?;
    let _ = tcp.set_read_timeout(Some(Duration::from_secs(45)));
    let _ = tcp.set_write_timeout(Some(Duration::from_secs(15)));

    let mut raw_resp = Vec::new();
    if parsed.use_tls {
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let _ = rustls::crypto::ring::default_provider().install_default();
        let mut roots = RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        let tls_cfg = Arc::new(
            ClientConfig::builder_with_provider(provider)
                .with_safe_default_protocol_versions()
                .map_err(|e| DbError::Connection(format!("TLS protocol init failed: {e}")))?
                .with_root_certificates(roots)
                .with_no_client_auth(),
        );
        let server_name = ServerName::try_from(parsed.host.clone())
            .map_err(|_| DbError::Connection(format!("invalid TLS host: {}", parsed.host)))?;
        let conn = ClientConnection::new(tls_cfg, server_name)
            .map_err(|e| DbError::Connection(format!("TLS init failed: {e}")))?;
        let mut stream = StreamOwned::new(conn, tcp);
        stream
            .write_all(req.as_bytes())
            .and_then(|_| stream.write_all(&body_bytes))
            .and_then(|_| stream.flush())
            .map_err(|e| DbError::Connection(format!("HTTPS request write failed: {e}")))?;
        stream
            .read_to_end(&mut raw_resp)
            .map_err(|e| DbError::Connection(format!("HTTPS read failed: {e}")))?;
    } else {
        let mut stream = tcp;
        stream
            .write_all(req.as_bytes())
            .and_then(|_| stream.write_all(&body_bytes))
            .and_then(|_| stream.flush())
            .map_err(|e| DbError::Connection(format!("HTTP request write failed: {e}")))?;
        stream
            .read_to_end(&mut raw_resp)
            .map_err(|e| DbError::Connection(format!("HTTP read failed: {e}")))?;
    }

    let (status, resp_body) = parse_http_response(&raw_resp)?;
    if !(200..300).contains(&status) {
        let snippet = String::from_utf8_lossy(&resp_body);
        return Err(DbError::Query(format!("AI HTTP {status}: {}", snippet.trim())));
    }
    parse_ai_reply_json(cfg.provider, &resp_body)
}

pub(crate) fn parse_http_response(raw: &[u8]) -> Result<(u16, Vec<u8>), DbError> {
    let split = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| DbError::Connection("malformed HTTP response (missing header separator)".into()))?;
    let headers = String::from_utf8_lossy(&raw[..split]);
    let status = headers
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|c| c.parse::<u16>().ok())
        .ok_or_else(|| DbError::Connection("invalid HTTP status line".into()))?;
    let body_slice = &raw[split + 4..];
    let is_chunked = headers
        .lines()
        .any(|l| l.to_ascii_lowercase().contains("transfer-encoding") && l.to_ascii_lowercase().contains("chunked"));
    let body = if is_chunked {
        decode_chunked_body(body_slice)?
    } else {
        body_slice.to_vec()
    };
    Ok((status, body))
}

fn decode_chunked_body(raw: &[u8]) -> Result<Vec<u8>, DbError> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < raw.len() {
        let Some(crlf_rel) = raw[i..].windows(2).position(|w| w == b"\r\n") else {
            break;
        };
        let size_line = String::from_utf8_lossy(&raw[i..i + crlf_rel]);
        let hex_part = size_line.split(';').next().unwrap_or("").trim();
        let len = usize::from_str_radix(hex_part, 16)
            .map_err(|_| DbError::Connection(format!("invalid HTTP chunk size: {hex_part}")))?;
        i += crlf_rel + 2;
        if len == 0 {
            break;
        }
        let end = (i + len).min(raw.len());
        out.extend_from_slice(&raw[i..end]);
        i = (end + 2).min(raw.len());
    }
    Ok(out)
}

pub(crate) fn parse_ai_reply_json(provider: AiProviderKind, body: &[u8]) -> Result<String, DbError> {
    let v: Value = serde_json::from_slice(body)
        .map_err(|e| DbError::Query(format!("invalid AI JSON reply: {e}")))?;
    match provider {
        AiProviderKind::Ollama => v
            .pointer("/message/content")
            .or_else(|| v.pointer("/response"))
            .and_then(Value::as_str)
            .map(|s| s.trim().to_string())
            .ok_or_else(|| DbError::Query("Ollama reply missing message.content".into())),
        AiProviderKind::OpenAiCompat => v
            .pointer("/choices/0/message/content")
            .and_then(Value::as_str)
            .map(|s| s.trim().to_string())
            .ok_or_else(|| DbError::Query("OpenAI reply missing choices[0].message.content".into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{DbKind, TableColumnInfo};

    #[test]
    fn url_parser_handles_http_https_ports_and_paths() {
        let ol = parse_http_url("http://127.0.0.1:11434/", AiProviderKind::Ollama).expect("ol");
        assert!(!ol.use_tls);
        assert_eq!(ol.host, "127.0.0.1");
        assert_eq!(ol.port, 11434);
        assert_eq!(ol.path, "/api/chat");

        let oa = parse_http_url("https://api.openai.com/v1", AiProviderKind::OpenAiCompat).expect("oa");
        assert!(oa.use_tls);
        assert_eq!(oa.host, "api.openai.com");
        assert_eq!(oa.port, 443);
        assert_eq!(oa.path, "/v1/chat/completions");
    }

    #[test]
    fn http_response_decodes_chunked_and_content_length() {
        let raw = b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n1c\r\n{\"message\":{\"content\":\"hi\"}}\r\n0\r\n\r\n";
        let (st, body) = parse_http_response(raw).expect("chunked");
        assert_eq!(st, 200);
        let reply = parse_ai_reply_json(AiProviderKind::Ollama, &body).expect("json");
        assert_eq!(reply, "hi");

        let oa = br#"{"choices":[{"message":{"content":"```sql\nSELECT 1;\n```"}}]}"#;
        let parsed = parse_ai_reply_json(AiProviderKind::OpenAiCompat, oa).expect("oa");
        assert_eq!(extract_sql_from_markdown(&parsed), "SELECT 1;");
    }

    #[test]
    fn schema_context_contains_metadata_only() {
        let tbl = TableSchemaInfo {
            schema: "dbo".into(),
            name: "Invoices".into(),
            columns: vec![TableColumnInfo {
                name: "Id".into(),
                sql_type: "INTEGER".into(),
                nullable: false,
                is_primary_key: true,
                default_expr: None,
            }],
            foreign_keys: Vec::new(),
            indexes: Vec::new(),
        };
        let ctx = build_schema_context(&[tbl], 10);
        assert!(ctx.contains("TABLE dbo.Invoices (Id INTEGER PK)"));
        let _ = DbKind::Sqlite;
    }
}
