use sessiondb_server::config::{Config, validate_http_url};
use std::process::Command;

#[test]
fn configuration_uses_only_per_file_upload_limits() {
    let config: Config =
        toml::from_str(include_str!("../../../docs/examples/server.toml")).unwrap();
    assert_eq!(config.limits.max_file_bytes, 268_435_456);
    assert!(toml::from_str::<sessiondb_types::Limits>("max_files_per_import = 2").is_err());
    assert!(
        toml::from_str::<sessiondb_server::config::Objects>(
            "provider = 's3'\nbucket = 'sessions'\nupload_url_ttl_seconds = 60"
        )
        .is_err()
    );
    assert!(
        toml::from_str::<Config>(&format!(
            "{}\n[workers]\nparse_concurrency = 2\n",
            include_str!("../../../docs/examples/server.toml"),
        ))
        .is_err()
    );
}

#[test]
fn configuration_requires_a_nonempty_instance_key() {
    const CHILD: &str = "SESSIONDB_CONFIGURATION_TEST_CHILD";
    const KEY: &str = "SESSIONDB_API_KEY";
    if let Ok(case) = std::env::var(CHILD) {
        let config: Config =
            toml::from_str(include_str!("../../../docs/examples/server.toml")).unwrap();
        let result = config.validate();
        if case == "valid" {
            result.unwrap();
        } else {
            assert!(result.is_err());
        }
        return;
    }
    for case in ["missing", "empty", "valid"] {
        let mut child = Command::new(std::env::current_exe().unwrap());
        child
            .args(["--exact", "configuration_requires_a_nonempty_instance_key"])
            .env(CHILD, case)
            .env_remove(KEY);
        if case != "missing" {
            child.env(
                KEY,
                if case == "valid" {
                    "test-instance-secret"
                } else {
                    ""
                },
            );
        }
        let output = child.output().unwrap();
        assert!(
            output.status.success(),
            "configuration case {case}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn public_urls_reject_non_http_schemes_and_embedded_secrets() {
    for value in [
        "ftp://athena:6767",
        "file:///tmp/sessiondb",
        "http://user:password@athena:6767",
        "http://athena:6767?key=secret",
        "http://athena:6767#fragment",
    ] {
        assert!(validate_http_url(&value.parse().unwrap()).is_err());
    }
}

#[test]
fn server_toml_supports_optional_reflection_section_with_defaults() {
    let base = include_str!("../../../docs/examples/server.toml");
    let config: Config = toml::from_str(&format!(
        "{base}\n[reflection]\nbase_url = \"https://llm.example.internal/v1\"\nmodel = \"example-model\"\nreasoning_effort = \"none\"\n"
    ))
    .unwrap();
    let refl = config
        .enabled_reflection()
        .expect("reflection enabled by default");
    refl.validate().unwrap();
    assert_eq!(refl.fast_interval_minutes, 60);
    assert_eq!(refl.slow_interval_hours, 168);
    assert_eq!(refl.idle_minutes, 20);
    assert_eq!(refl.lookback_days, 14);
    assert_eq!(refl.reasoning_effort.as_deref(), Some("none"));

    let bad: Config = toml::from_str(&format!(
        "{base}\n[reflection]\nbase_url = \"https://llm.example.internal/v1\"\nmodel = \"\"\n"
    ))
    .unwrap();
    assert!(bad.reflection.unwrap().validate().is_err());
}
