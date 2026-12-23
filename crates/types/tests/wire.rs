use serde_json::{Value, json};
use sessiondb_types::{ContentBlock, FileUpload, FullContent};

#[test]
fn file_upload_requires_explicit_expected_version() {
    let upload: FileUpload =
        serde_json::from_str(include_str!("../../../docs/examples/file-upload.json")).unwrap();
    let mut invalid = serde_json::to_value(upload).unwrap();
    invalid.as_object_mut().unwrap().remove("expected_version");
    assert!(serde_json::from_value::<FileUpload>(invalid).is_err());
}

#[test]
fn future_content_survives_client_round_trips() {
    let block = json!({"type":"future_multimodal","payload":{"n":17}});
    let parsed: ContentBlock = serde_json::from_value(block.clone()).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), block);
    let full = json!({"message_id":"77777777-7777-4777-8777-777777777777","content":[block]});
    let parsed: FullContent = serde_json::from_value(full.clone()).unwrap();
    assert_eq!(serde_json::to_value(parsed).unwrap(), full);
    let reference: Value = serde_json::from_str(include_str!(
        "../../../docs/examples/content-reference.json"
    ))
    .unwrap();
    assert!(matches!(
        serde_json::from_value::<ContentBlock>(reference).unwrap(),
        ContentBlock::Reference(_)
    ));
}

#[test]
fn team_filters_are_optional_and_handles_are_canonical() {
    use sessiondb_types::{MemberHandle, SearchFilters, SourceCreate};
    let filters = serde_json::to_value(SearchFilters::default()).unwrap();
    assert!(filters.get("member").is_none() && filters.get("device_label").is_none());
    assert!(filters.get("origins").is_none());
    let mut source = json!({"harness":"pi","device_label":"desk","root":"/fixture/pi"});
    let old: SourceCreate = serde_json::from_value(source.clone()).unwrap();
    assert_eq!(serde_json::to_value(old).unwrap(), source);
    source["member"] = json!("Ada-2");
    let attributed: SourceCreate = serde_json::from_value(source).unwrap();
    assert_eq!(attributed.member.unwrap().as_str(), "ada-2");
    for invalid in ["", "-x", "Mary Jane", "tab\t", "é", &"x".repeat(65)] {
        assert!(invalid.parse::<MemberHandle>().is_err());
    }
}

#[test]
fn harnesses_round_trip_through_json_and_strings() {
    use sessiondb_types::Harness;
    for (variant, wire) in [
        (Harness::Codex, "codex"),
        (Harness::Claude, "claude"),
        (Harness::Pi, "pi"),
        (Harness::Antigravity, "antigravity"),
    ] {
        assert_eq!(variant.as_str(), wire);
        assert_eq!(variant.to_string(), wire);
        assert_eq!(wire.parse::<Harness>().unwrap(), variant);
        assert_eq!(serde_json::to_value(variant).unwrap(), json!(wire));
        assert_eq!(
            serde_json::from_value::<Harness>(json!(wire)).unwrap(),
            variant
        );
    }
}

#[test]
fn reflection_status_and_document_contracts_round_trip() {
    use sessiondb_types::{
        DocumentCreate, DocumentKind, ReflectionMode, ReflectionStatus, RevisionTrigger,
        is_valid_document_slug,
    };
    let status: ReflectionStatus = serde_json::from_value(json!({
        "enabled": true,
        "running": false,
        "base_url": "https://llm.example.internal/v1",
        "model": "example-model",
        "reasoning_effort": "none",
        "temperature": 0.2,
        "timeout_seconds": 180,
        "idle_minutes": 20,
        "fast_interval_minutes": 60,
        "slow_interval_hours": 168,
        "lookback_days": 14,
        "credential_configured": true,
        "summarized_sessions": 42,
        "document_count": 10
    }))
    .unwrap();
    assert!(status.enabled);
    assert_eq!(status.fast_interval_minutes, Some(60));
    assert_eq!(status.slow_interval_hours, Some(168));
    assert_eq!(status.reasoning_effort.as_deref(), Some("none"));

    assert!(is_valid_document_slug("review-queues"));
    assert!(is_valid_document_slug("browser-automation-2"));
    assert!(!is_valid_document_slug(""));
    assert!(!is_valid_document_slug("-leading-dash"));
    assert!(!is_valid_document_slug("HasUppercase"));
    assert!(!is_valid_document_slug("with spaces"));

    let create: DocumentCreate = serde_json::from_value(json!({
        "slug": "review-queues",
        "title": "Review Queues",
        "body_md": "# Review Queues\n\nSee [[browser-automation]].\n"
    }))
    .unwrap();
    assert_eq!(create.kind, DocumentKind::Domain);
    assert_eq!(
        "cross_cutting".parse::<DocumentKind>().unwrap(),
        DocumentKind::CrossCutting
    );
    assert_eq!(
        "bootstrap".parse::<ReflectionMode>().unwrap(),
        ReflectionMode::Bootstrap
    );
    assert_eq!(
        "slow".parse::<RevisionTrigger>().unwrap(),
        RevisionTrigger::Slow
    );
}
