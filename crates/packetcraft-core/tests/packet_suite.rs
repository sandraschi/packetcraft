//! Integration test suite for PacketCraft L1 core.

use packetcraft_core::{
    analyze_latency, calculate_tail_fanout, diff_json_payloads, export_openapi_spec,
    generate_client_code, is_client_safe_tool_name, validate_mcp_frame, Command, HttpMethod,
    PacketEngine,
};

#[test]
fn polyglot_codegen_supports_curl_rust_python_and_ts() {
    let eng = PacketEngine::vienna_fleet_seed();
    let req = &eng.requests[0];
    for target in ["curl", "rust_reqwest", "python_httpx", "ts_fetch"] {
        let code = generate_client_code(req, &eng.env_vars, target);
        assert!(code.is_ok());
        assert!(code
            .unwrap_or_default()
            .contains("http://127.0.0.1:10705/api/v1/health"));
    }
    assert!(generate_client_code(req, &eng.env_vars, "cobol").is_err());
}

#[test]
fn openapi_exporter_produces_valid_3_1_0_document() {
    let eng = PacketEngine::vienna_fleet_seed();
    let spec = export_openapi_spec(&eng.requests, &eng.env_vars);
    assert_eq!(spec["openapi"], "3.1.0");
    assert!(spec["paths"].is_object());
}

#[test]
fn tail_fanout_calculates_amplification_and_littles_law() {
    let rep = calculate_tail_fanout(10, 20.0, 500.0, 10.0);
    assert_eq!(rep.fanout_services, 10);
    assert!(rep.amplified_tail_p99_ms > 20.0);
    assert_eq!(rep.littles_law_concurrency, 5.0);
}

#[test]
fn upsert_and_delete_request_lifecycle() {
    let mut eng = PacketEngine::vienna_fleet_seed();
    let res = Command::UpsertRequest {
        id: "req_new".into(),
        name: "New Endpoint".into(),
        method: "POST".into(),
        url_template: "{{base_url}}/api/v1/items".into(),
        body_json: r#"{"name":"item1"}"#.into(),
        expected_status: 201,
    }
    .dispatch(&mut eng);
    assert!(res.is_ok());
    assert_eq!(eng.requests.len(), 5);

    let del = Command::DeleteRequest {
        request_id: "req_new".into(),
    }
    .dispatch(&mut eng);
    assert!(del.is_ok());
    assert_eq!(eng.requests.len(), 4);
}

#[test]
fn verify_contract_checks_required_json_pointers() {
    let mut eng = PacketEngine::vienna_fleet_seed();
    let ok_res = Command::VerifyContract {
        payload_json: r#"{"status":"ok","data":{"count":3}}"#.into(),
        required_pointers: vec!["/status".into(), "/data/count".into()],
    }
    .dispatch(&mut eng)
    .unwrap_or_default();
    assert_eq!(ok_res["passed"], true);

    let fail_res = Command::VerifyContract {
        payload_json: r#"{"status":"ok"}"#.into(),
        required_pointers: vec!["/status".into(), "/missing".into()],
    }
    .dispatch(&mut eng)
    .unwrap_or_default();
    assert_eq!(fail_res["passed"], false);
}

#[test]
fn client_safe_tool_name_regex_enforced() {
    assert!(is_client_safe_tool_name("packet_status"));
    assert!(is_client_safe_tool_name("simulate-request-1"));
    assert!(!is_client_safe_tool_name(""));
    assert!(!is_client_safe_tool_name("bad.name"));
    assert!(!is_client_safe_tool_name("bad/name"));
}

#[test]
fn http_method_parses_all_five_verbs() {
    for (raw, expected) in [
        ("get", HttpMethod::Get),
        ("POST", HttpMethod::Post),
        ("Put", HttpMethod::Put),
        ("PATCH", HttpMethod::Patch),
        ("delete", HttpMethod::Delete),
    ] {
        assert_eq!(HttpMethod::parse(raw), Some(expected));
    }
}

#[test]
fn identical_json_payloads_report_zero_diffs() {
    let rep = diff_json_payloads(r#"{"a":1,"b":[true]}"#, r#"{"b":[true],"a":1}"#);
    assert!(rep.is_ok());
    if let Ok(r) = rep {
        assert!(r.identical);
        assert_eq!(r.breaking_count, 0);
    }
}

#[test]
fn mcp_notification_warns_when_missing_notifications_prefix() {
    let rep = validate_mcp_frame(r#"{"jsonrpc":"2.0","method":"custom_event"}"#);
    assert!(rep.valid);
    assert_eq!(rep.frame_kind, "notification");
    assert!(!rep.warnings.is_empty());
}

#[test]
fn empty_latency_samples_return_validation_error() {
    assert!(analyze_latency(&[], 25.0).is_err());
}
