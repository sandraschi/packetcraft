//! Live send path: real HTTP and JSON-RPC requests, with the guard rails an agent-reachable
//! sender needs.
//!
//! What it does: resolves `{{env_var}}` templates, checks the target host against an
//! allowlist, sends the request with `ureq` (rustls for `https`), measures the round trip,
//! and runs the saved assertions (expected status, required JSON pointers) against the real
//! response.
//!
//! Guard rails:
//! - Only `http` and `https` URLs without embedded credentials.
//! - Host allowlist. The default is loopback only (`localhost`, `127.0.0.1`, `::1`). It is
//!   widened with the `PACKETCRAFT_ALLOWED_HOSTS` environment variable (comma separated host
//!   names or addresses, `*` for any host). It is deliberately not an argument of any command
//!   or MCP tool, so an agent that can call `send_request` cannot widen it.
//! - Redirects are never followed (a redirect could leave the allowlist); a 3xx response is
//!   returned as is.
//! - A hard timeout for the whole exchange and a cap on the response body size.
//! - A request still holding an unresolved `{{variable}}` is refused instead of being sent.
//!
//! Limits: the allowlist is by host name, so a name an allowed host resolves to is trusted
//! (no DNS pinning). Server-sent-event streams are not parsed; the body is returned as text.
//! There is no cookie jar, proxy configuration or client certificate support.

use crate::error::PacketError;
use crate::model::{interpolate_template, HttpMethod};
use crate::PacketEngine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Read;
use std::time::{Duration, Instant};
use url::{Host, Url};

/// Environment variable that lists extra allowed hosts.
pub const ALLOWED_HOSTS_ENV: &str = "PACKETCRAFT_ALLOWED_HOSTS";
/// Environment variable that overrides the timeout in milliseconds.
pub const TIMEOUT_ENV: &str = "PACKETCRAFT_TIMEOUT_MS";
/// Most sends one `send_request` call may make (for latency sampling).
pub const MAX_SAMPLES: usize = 50;

/// Who the sender may talk to and how long it waits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendPolicy {
    /// Lower-case host names or addresses (IPv6 without brackets). `*` allows any host.
    pub allowed_hosts: Vec<String>,
    /// Hard limit for one whole exchange (connect, send, receive).
    pub timeout: Duration,
    /// Response bytes kept; the rest is dropped and `body_truncated` is set.
    pub max_body_bytes: usize,
}

impl Default for SendPolicy {
    fn default() -> Self {
        Self {
            allowed_hosts: vec!["localhost".into(), "127.0.0.1".into(), "::1".into()],
            timeout: Duration::from_millis(5000),
            max_body_bytes: 2 * 1024 * 1024,
        }
    }
}

impl SendPolicy {
    /// Loopback plus whatever `PACKETCRAFT_ALLOWED_HOSTS` adds; timeout from
    /// `PACKETCRAFT_TIMEOUT_MS` (100 to 60000, default 5000).
    pub fn from_env() -> Self {
        let mut p = Self::default();
        if let Ok(list) = std::env::var(ALLOWED_HOSTS_ENV) {
            p.allow_list(&list);
        }
        if let Some(ms) = std::env::var(TIMEOUT_ENV)
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
        {
            p.timeout = Duration::from_millis(ms.clamp(100, 60_000));
        }
        p
    }

    /// Add comma separated hosts to the allowlist.
    pub fn allow_list(&mut self, list: &str) {
        for h in list.split(',') {
            let h = h.trim().trim_start_matches('[').trim_end_matches(']');
            let h = h.to_ascii_lowercase();
            if !h.is_empty() && !self.allowed_hosts.contains(&h) {
                self.allowed_hosts.push(h);
            }
        }
    }

    fn allows(&self, host: &Host<&str>) -> bool {
        if self.allowed_hosts.iter().any(|h| h == "*") {
            return true;
        }
        let name = match host {
            Host::Domain(d) => d.to_ascii_lowercase(),
            Host::Ipv4(a) => a.to_string(),
            Host::Ipv6(a) => a.to_string(),
        };
        self.allowed_hosts.contains(&name)
    }

    /// Parse a URL and refuse anything the policy does not allow. The returned `Url` is what
    /// gets sent, so the checked host and the contacted host cannot differ.
    pub fn check_url(&self, raw: &str) -> Result<Url, PacketError> {
        if raw.contains("{{") {
            return Err(PacketError::Validation(format!(
                "URL still has an unresolved template variable: {raw}"
            )));
        }
        let url = Url::parse(raw.trim())
            .map_err(|e| PacketError::Validation(format!("Invalid URL '{raw}': {e}")))?;
        if url.scheme() != "http" && url.scheme() != "https" {
            return Err(PacketError::Blocked(format!(
                "Scheme '{}' is not allowed, only http and https",
                url.scheme()
            )));
        }
        if !url.username().is_empty() || url.password().is_some() {
            return Err(PacketError::Blocked(
                "URLs with embedded credentials are not allowed; use an Authorization header"
                    .into(),
            ));
        }
        let host = url
            .host()
            .ok_or_else(|| PacketError::Validation(format!("URL has no host: {raw}")))?;
        if !self.allows(&host) {
            return Err(PacketError::Blocked(format!(
                "Host '{host}' is not on the allowlist (loopback only by default). \
                 Set {ALLOWED_HOSTS_ENV} to a comma separated list to allow it."
            )));
        }
        Ok(url)
    }
}

/// The result of a real send.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveResponse {
    pub request_id: String,
    pub resolved_url: String,
    pub method: String,
    pub status_code: u16,
    /// Round trip of the last send, milliseconds.
    pub latency_ms: f64,
    /// Round trip of every send, in order (more than one when `samples` > 1).
    pub latencies_ms: Vec<f64>,
    pub response_headers: BTreeMap<String, String>,
    /// Parsed JSON, or `{"raw": "<text>"}` when the body is not JSON.
    pub response_body: Value,
    pub body_truncated: bool,
    pub assertions_passed: bool,
    pub assertion_notes: Vec<String>,
}

/// The result of a real JSON-RPC 2.0 call.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JsonRpcOutcome {
    pub url: String,
    pub http_status: u16,
    pub latency_ms: f64,
    /// HTTP 2xx, a well formed JSON-RPC 2.0 response, matching id, and a `result`.
    pub ok: bool,
    pub result: Option<Value>,
    pub error: Option<Value>,
    pub notes: Vec<String>,
}

struct Exchange {
    status: u16,
    headers: BTreeMap<String, String>,
    body: Vec<u8>,
    truncated: bool,
    latency_ms: f64,
}

fn exchange(
    policy: &SendPolicy,
    method: &str,
    url: &Url,
    headers: &BTreeMap<String, String>,
    body: &str,
) -> Result<Exchange, PacketError> {
    let net = |what: &str, e: &dyn std::fmt::Display| PacketError::Network(format!("{what}: {e}"));
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(policy.timeout))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    let mut builder = ureq::http::Request::builder()
        .method(method)
        .uri(url.as_str());
    for (k, v) in headers {
        builder = builder.header(k.as_str(), v.as_str());
    }
    let request = builder
        .body(body.to_string())
        .map_err(|e| PacketError::Validation(format!("Cannot build request: {e}")))?;

    let started = Instant::now();
    let mut response = agent.run(request).map_err(|e| net("Request failed", &e))?;
    let status = response.status().as_u16();
    let mut out_headers = BTreeMap::new();
    for (k, v) in response.headers() {
        out_headers.insert(k.as_str().to_string(), v.to_str().unwrap_or("").to_string());
    }
    let cap = policy.max_body_bytes;
    let mut body_bytes = Vec::new();
    response
        .body_mut()
        .as_reader()
        .take(cap as u64 + 1)
        .read_to_end(&mut body_bytes)
        .map_err(|e| net("Reading the response failed", &e))?;
    let latency_ms = started.elapsed().as_secs_f64() * 1000.0;
    let truncated = body_bytes.len() > cap;
    body_bytes.truncate(cap);
    Ok(Exchange {
        status,
        headers: out_headers,
        body: body_bytes,
        truncated,
        latency_ms,
    })
}

fn parse_body(bytes: &[u8]) -> Value {
    serde_json::from_slice(bytes)
        .unwrap_or_else(|_| json!({ "raw": String::from_utf8_lossy(bytes) }))
}

fn method_str(m: HttpMethod) -> &'static str {
    m.as_str()
}

impl PacketEngine {
    /// Send a saved request for real, `samples` times (1 to 50), and check its assertions
    /// against the last response. Blocking.
    pub fn send_request(
        &self,
        request_id: &str,
        samples: usize,
        policy: &SendPolicy,
    ) -> Result<LiveResponse, PacketError> {
        let req = self
            .requests
            .iter()
            .find(|r| r.id == request_id)
            .ok_or_else(|| PacketError::NotFound(request_id.to_string()))?;
        let resolved_url = interpolate_template(&req.url_template, &self.env_vars);
        let url = policy.check_url(&resolved_url)?;
        let body = interpolate_template(&req.body_json, &self.env_vars);
        let mut headers = BTreeMap::new();
        for (k, v) in &req.headers {
            let v = interpolate_template(v, &self.env_vars);
            if v.contains("{{") {
                return Err(PacketError::Validation(format!(
                    "Header '{k}' still has an unresolved template variable"
                )));
            }
            headers.insert(k.clone(), v);
        }
        if body.contains("{{") {
            return Err(PacketError::Validation(
                "Body still has an unresolved template variable".into(),
            ));
        }

        let n = samples.clamp(1, MAX_SAMPLES);
        let mut latencies = Vec::with_capacity(n);
        let mut last = None;
        for _ in 0..n {
            let ex = exchange(policy, method_str(req.method), &url, &headers, &body)?;
            latencies.push(ex.latency_ms);
            last = Some(ex);
        }
        let ex = last.ok_or_else(|| PacketError::Network("no response".into()))?;

        let body_val = parse_body(&ex.body);
        let mut notes = Vec::new();
        let mut passed = true;
        if ex.status == req.expected_status {
            notes.push(format!("PASS: status {} as expected", ex.status));
        } else {
            passed = false;
            notes.push(format!(
                "FAIL: status {} but {} expected",
                ex.status, req.expected_status
            ));
        }
        for ptr in &req.required_pointers {
            if body_val.pointer(ptr).is_some() {
                notes.push(format!("PASS: JSONPointer '{ptr}' present"));
            } else {
                passed = false;
                notes.push(format!("FAIL: Required JSONPointer '{ptr}' missing"));
            }
        }
        if ex.truncated {
            notes.push(format!("NOTE: body cut at {} bytes", policy.max_body_bytes));
        }
        Ok(LiveResponse {
            request_id: req.id.clone(),
            resolved_url: url.to_string(),
            method: req.method.as_str().to_string(),
            status_code: ex.status,
            latency_ms: ex.latency_ms,
            latencies_ms: latencies,
            response_headers: ex.headers,
            response_body: body_val,
            body_truncated: ex.truncated,
            assertions_passed: passed,
            assertion_notes: notes,
        })
    }
}

/// Make one JSON-RPC 2.0 call over HTTP POST and check the response envelope.
pub fn send_jsonrpc(
    url: &str,
    method: &str,
    params: &Value,
    policy: &SendPolicy,
) -> Result<JsonRpcOutcome, PacketError> {
    let url = policy.check_url(url)?;
    if method.trim().is_empty() {
        return Err(PacketError::Validation("JSON-RPC method is empty".into()));
    }
    let id = 1;
    let mut envelope = json!({ "jsonrpc": "2.0", "id": id, "method": method.trim() });
    if !params.is_null() {
        envelope["params"] = params.clone();
    }
    let mut headers = BTreeMap::new();
    headers.insert("Content-Type".to_string(), "application/json".to_string());
    headers.insert(
        "Accept".to_string(),
        "application/json, text/event-stream".to_string(),
    );
    let ex = exchange(policy, "POST", &url, &headers, &envelope.to_string())?;
    let mut notes = Vec::new();
    let mut ok = (200..300).contains(&ex.status);
    if !ok {
        notes.push(format!("FAIL: HTTP status {}", ex.status));
    }
    let ctype = ex
        .headers
        .get("content-type")
        .cloned()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if ctype.contains("text/event-stream") {
        notes.push("NOTE: the server answered with an event stream, which is not parsed".into());
        return Ok(JsonRpcOutcome {
            url: url.to_string(),
            http_status: ex.status,
            latency_ms: ex.latency_ms,
            ok: false,
            result: None,
            error: None,
            notes,
        });
    }
    let body = parse_body(&ex.body);
    if body.get("jsonrpc").and_then(Value::as_str) != Some("2.0") {
        ok = false;
        notes.push("FAIL: response is not a JSON-RPC 2.0 object".into());
    }
    if body.get("id") != Some(&json!(id)) {
        ok = false;
        notes.push(format!(
            "FAIL: response id {:?} does not match {id}",
            body.get("id")
        ));
    }
    let result = body.get("result").cloned();
    let error = body.get("error").cloned();
    match (result.is_some(), error.is_some()) {
        (true, false) => notes.push("PASS: result present".into()),
        (false, true) => {
            ok = false;
            notes.push("NOTE: the server returned a JSON-RPC error".into());
        }
        (true, true) => {
            ok = false;
            notes.push("FAIL: response has both result and error".into());
        }
        (false, false) => {
            ok = false;
            notes.push("FAIL: response has neither result nor error".into());
        }
    }
    Ok(JsonRpcOutcome {
        url: url.to_string(),
        http_status: ex.status,
        latency_ms: ex.latency_ms,
        ok,
        result,
        error,
        notes,
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used, clippy::panic)]
    use super::*;
    use crate::model::ApiRequestSpec;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;

    /// Serve one canned raw HTTP response per connection on a loopback port, `conns` times.
    fn serve(
        raw: Vec<u8>,
        conns: usize,
        delay: Duration,
    ) -> (u16, std::thread::JoinHandle<Vec<String>>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let port = listener.local_addr().expect("addr").port();
        let h = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for _ in 0..conns {
                let Ok((mut s, _)) = listener.accept() else {
                    break;
                };
                let mut reader = BufReader::new(s.try_clone().expect("clone"));
                let mut head = String::new();
                let mut content_len = 0usize;
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 {
                        break;
                    }
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        content_len = v.trim().parse().unwrap_or(0);
                    }
                    let end = line == "\r\n";
                    head.push_str(&line);
                    if end {
                        break;
                    }
                }
                let mut body = vec![0u8; content_len];
                let _ = reader.read_exact(&mut body);
                head.push_str(&String::from_utf8_lossy(&body));
                seen.push(head);
                std::thread::sleep(delay);
                let _ = s.write_all(&raw);
                let _ = s.flush();
            }
            seen
        });
        (port, h)
    }

    fn http(status: &str, extra: &str, body: &str) -> Vec<u8> {
        format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{extra}\r\n{body}",
            body.len()
        )
        .into_bytes()
    }

    fn engine_with(url: &str, body: &str, ptrs: &[&str], expected: u16) -> PacketEngine {
        let mut e = PacketEngine::default();
        e.requests.clear();
        e.requests.push(ApiRequestSpec {
            id: "r1".into(),
            name: "r1".into(),
            method: HttpMethod::Post,
            url_template: url.into(),
            headers: BTreeMap::from([("X-Test".to_string(), "{{tok}}".to_string())]),
            body_json: body.into(),
            expected_status: expected,
            required_pointers: ptrs.iter().map(|s| s.to_string()).collect(),
            mock_response_json: String::new(),
            sample_latencies_ms: vec![],
        });
        e.env_vars.insert("tok".into(), "abc".into());
        e
    }

    fn policy() -> SendPolicy {
        SendPolicy {
            timeout: Duration::from_millis(1500),
            ..SendPolicy::default()
        }
    }

    #[test]
    fn real_send_checks_status_and_pointers_and_sends_headers_and_body() {
        let (port, h) = serve(
            http(
                "200 OK",
                "Content-Type: application/json\r\n",
                r#"{"ok":true,"n":3}"#,
            ),
            1,
            Duration::ZERO,
        );
        let e = engine_with(
            &format!("http://127.0.0.1:{port}/x"),
            r#"{"a":1}"#,
            &["/ok", "/n"],
            200,
        );
        let r = e.send_request("r1", 1, &policy()).expect("send");
        assert_eq!(r.status_code, 200);
        assert!(r.assertions_passed, "{:?}", r.assertion_notes);
        assert_eq!(r.response_body["n"], 3);
        let seen = h.join().expect("join");
        assert!(seen[0].starts_with("POST /x HTTP/1.1"));
        assert!(seen[0].to_ascii_lowercase().contains("x-test: abc"));
        assert!(seen[0].ends_with(r#"{"a":1}"#));
    }

    #[test]
    fn failing_assertions_are_reported() {
        let (port, h) = serve(
            http("500 Internal Server Error", "", r#"{"x":1}"#),
            1,
            Duration::ZERO,
        );
        let e = engine_with(
            &format!("http://127.0.0.1:{port}/"),
            "{}",
            &["/missing"],
            200,
        );
        let r = e.send_request("r1", 1, &policy()).expect("send");
        assert_eq!(r.status_code, 500);
        assert!(!r.assertions_passed);
        assert!(r
            .assertion_notes
            .iter()
            .any(|n| n.contains("FAIL: status 500")));
        assert!(r.assertion_notes.iter().any(|n| n.contains("/missing")));
        let _ = h.join();
    }

    #[test]
    fn samples_send_that_many_times() {
        let (port, h) = serve(http("200 OK", "", "{}"), 3, Duration::ZERO);
        let e = engine_with(&format!("http://127.0.0.1:{port}/"), "{}", &[], 200);
        let r = e.send_request("r1", 3, &policy()).expect("send");
        assert_eq!(r.latencies_ms.len(), 3);
        assert_eq!(h.join().expect("join").len(), 3);
    }

    #[test]
    fn non_allowlisted_host_is_blocked_and_nothing_is_sent() {
        let e = engine_with("http://example.com/x", "{}", &[], 200);
        let err = e.send_request("r1", 1, &policy()).expect_err("blocked");
        assert!(matches!(err, PacketError::Blocked(_)), "{err:?}");
    }

    #[test]
    fn allowlist_can_be_widened_by_policy_only() {
        let mut p = policy();
        assert!(p.check_url("http://api.example.com/").is_err());
        p.allow_list("API.example.com, [::1]");
        assert!(p.check_url("http://api.example.com/").is_ok());
        assert!(p.check_url("http://other.example.com/").is_err());
        assert!(p.check_url("http://[::1]:8080/").is_ok());
    }

    #[test]
    fn scheme_and_credentials_are_refused() {
        let p = policy();
        assert!(matches!(
            p.check_url("file:///etc/passwd"),
            Err(PacketError::Blocked(_))
        ));
        assert!(matches!(
            p.check_url("ftp://127.0.0.1/"),
            Err(PacketError::Blocked(_))
        ));
        assert!(matches!(
            p.check_url("http://user:pw@127.0.0.1/"),
            Err(PacketError::Blocked(_))
        ));
        // userinfo trick: the real host is evil.com, not 127.0.0.1
        assert!(p.check_url("http://127.0.0.1@evil.com/").is_err());
        assert!(p.check_url("http://localhost.evil.com/").is_err());
    }

    #[test]
    fn unresolved_variables_are_refused() {
        let e = engine_with("http://127.0.0.1:1/{{missing}}", "{}", &[], 200);
        let err = e.send_request("r1", 1, &policy()).expect_err("unresolved");
        assert!(matches!(err, PacketError::Validation(_)), "{err:?}");
        let mut e2 = engine_with("http://127.0.0.1:1/", "{\"k\":\"{{nope}}\"}", &[], 200);
        e2.env_vars.clear();
        assert!(e2.send_request("r1", 1, &policy()).is_err());
    }

    #[test]
    fn redirects_are_not_followed() {
        let (port, h) = serve(
            http("302 Found", "Location: http://example.com/\r\n", ""),
            1,
            Duration::ZERO,
        );
        let e = engine_with(&format!("http://127.0.0.1:{port}/"), "{}", &[], 302);
        let r = e.send_request("r1", 1, &policy()).expect("send");
        assert_eq!(r.status_code, 302);
        assert_eq!(
            r.response_headers.get("location").map(String::as_str),
            Some("http://example.com/")
        );
        assert!(r.assertions_passed);
        assert_eq!(h.join().expect("join").len(), 1);
    }

    #[test]
    fn slow_server_times_out() {
        let (port, h) = serve(http("200 OK", "", "{}"), 1, Duration::from_millis(1500));
        let e = engine_with(&format!("http://127.0.0.1:{port}/"), "{}", &[], 200);
        let p = SendPolicy {
            timeout: Duration::from_millis(300),
            ..SendPolicy::default()
        };
        let started = Instant::now();
        let err = e.send_request("r1", 1, &p).expect_err("timeout");
        assert!(matches!(err, PacketError::Network(_)), "{err:?}");
        assert!(started.elapsed() < Duration::from_millis(1400));
        let _ = h.join();
    }

    #[test]
    fn oversize_body_is_truncated_and_flagged() {
        let big = "a".repeat(5000);
        let (port, h) = serve(http("200 OK", "", &big), 1, Duration::ZERO);
        let e = engine_with(&format!("http://127.0.0.1:{port}/"), "{}", &[], 200);
        let p = SendPolicy {
            max_body_bytes: 1000,
            ..policy()
        };
        let r = e.send_request("r1", 1, &p).expect("send");
        assert!(r.body_truncated);
        assert_eq!(r.response_body["raw"].as_str().map(str::len), Some(1000));
        assert!(r.assertion_notes.iter().any(|n| n.contains("cut at 1000")));
        let _ = h.join();
    }

    #[test]
    fn connection_refused_is_a_network_error() {
        let port = {
            let l = TcpListener::bind("127.0.0.1:0").expect("bind");
            l.local_addr().expect("addr").port()
        };
        let e = engine_with(&format!("http://127.0.0.1:{port}/"), "{}", &[], 200);
        assert!(matches!(
            e.send_request("r1", 1, &policy()),
            Err(PacketError::Network(_))
        ));
    }

    #[test]
    fn unknown_request_id_is_not_found() {
        let e = PacketEngine::default();
        assert!(matches!(
            e.send_request("nope", 1, &policy()),
            Err(PacketError::NotFound(_))
        ));
    }

    #[test]
    fn jsonrpc_success_and_request_envelope() {
        let (port, h) = serve(
            http(
                "200 OK",
                "Content-Type: application/json\r\n",
                r#"{"jsonrpc":"2.0","id":1,"result":{"tools":[]}}"#,
            ),
            1,
            Duration::ZERO,
        );
        let out = send_jsonrpc(
            &format!("http://127.0.0.1:{port}/mcp"),
            "tools/list",
            &json!({"cursor":"c"}),
            &policy(),
        )
        .expect("rpc");
        assert!(out.ok, "{:?}", out.notes);
        assert_eq!(out.result, Some(json!({"tools":[]})));
        let seen = h.join().expect("join");
        assert!(seen[0].contains(r#""method":"tools/list""#));
        assert!(seen[0].contains(r#""jsonrpc":"2.0""#));
        assert!(seen[0].contains(r#""cursor":"c""#));
    }

    #[test]
    fn jsonrpc_id_mismatch_error_and_garbage_are_not_ok() {
        for body in [
            r#"{"jsonrpc":"2.0","id":99,"result":{}}"#,
            r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32601,"message":"nope"}}"#,
            r#"{"jsonrpc":"2.0","id":1,"result":1,"error":{"code":1,"message":"x"}}"#,
            r#"{"jsonrpc":"2.0","id":1}"#,
            r#"{"id":1,"result":{}}"#,
            "not json",
        ] {
            let (port, h) = serve(
                http("200 OK", "Content-Type: application/json\r\n", body),
                1,
                Duration::ZERO,
            );
            let out = send_jsonrpc(
                &format!("http://127.0.0.1:{port}/"),
                "ping",
                &Value::Null,
                &policy(),
            )
            .expect("rpc");
            assert!(!out.ok, "body {body} should not be ok: {:?}", out.notes);
            let _ = h.join();
        }
    }

    #[test]
    fn jsonrpc_error_is_surfaced() {
        let (port, h) = serve(
            http(
                "200 OK",
                "",
                r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32601,"message":"nope"}}"#,
            ),
            1,
            Duration::ZERO,
        );
        let out = send_jsonrpc(
            &format!("http://127.0.0.1:{port}/"),
            "x",
            &Value::Null,
            &policy(),
        )
        .expect("rpc");
        assert_eq!(
            out.error.as_ref().and_then(|e| e["code"].as_i64()),
            Some(-32601)
        );
        let _ = h.join();
    }

    #[test]
    fn jsonrpc_blocked_host_and_empty_method() {
        assert!(matches!(
            send_jsonrpc("http://example.com/", "x", &Value::Null, &policy()),
            Err(PacketError::Blocked(_))
        ));
        assert!(matches!(
            send_jsonrpc("http://127.0.0.1:1/", " ", &Value::Null, &policy()),
            Err(PacketError::Validation(_))
        ));
    }

    #[test]
    fn jsonrpc_event_stream_is_flagged_not_parsed() {
        let (port, h) = serve(
            http(
                "200 OK",
                "Content-Type: text/event-stream\r\n",
                "data: {}\n\n",
            ),
            1,
            Duration::ZERO,
        );
        let out = send_jsonrpc(
            &format!("http://127.0.0.1:{port}/"),
            "x",
            &Value::Null,
            &policy(),
        )
        .expect("rpc");
        assert!(!out.ok);
        assert!(out.notes.iter().any(|n| n.contains("event stream")));
        let _ = h.join();
    }
}
