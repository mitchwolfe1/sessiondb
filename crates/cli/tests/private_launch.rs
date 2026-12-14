#![cfg(unix)]

use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
    process::Command,
};

#[test]
fn launch_preserves_arguments_working_directory_and_status_and_separates_native_stores() {
    let home = tempfile::tempdir().unwrap();
    let bin = home.path().join("bin");
    fs::create_dir(&bin).unwrap();
    for (name, original, setting, store_env) in [
        ("codex", ".codex", "config.toml", "CODEX_HOME"),
        ("claude", ".claude", "settings.json", "CLAUDE_CONFIG_DIR"),
        (
            "pi",
            ".pi/agent",
            "settings.json",
            "PI_CODING_AGENT_SESSION_DIR",
        ),
    ] {
        let normal = home.path().join(original);
        fs::create_dir_all(&normal).unwrap();
        fs::write(normal.join(setting), "fixture").unwrap();
        let harness = bin.join(name);
        fs::write(
            &harness,
            format!("#!/bin/sh\nprintf '%s\\n' \"${store_env}\" \"$PWD\" \"$@\"\nexit 17\n"),
        )
        .unwrap();
        fs::set_permissions(&harness, fs::Permissions::from_mode(0o755)).unwrap();
        let launch = |args: &[&str]| {
            Command::new(env!("CARGO_BIN_EXE_sessiondb"))
                .args(args)
                .current_dir(home.path())
                .env("HOME", home.path())
                .env("PATH", &bin)
                .env_remove("CODEX_HOME")
                .env_remove("CLAUDE_CONFIG_DIR")
                .env_remove("PI_CODING_AGENT_DIR")
                .env_remove("PI_CODING_AGENT_SESSION_DIR")
                .output()
                .unwrap()
        };
        let store = normal.join(".sessiondb-private");
        for args in [
            vec!["private", "--", name, "--json", "two words"],
            vec!["private", name, "--json", "two words"],
        ] {
            let output = launch(&args);
            assert_eq!(
                output.status.code(),
                Some(17),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            let lines = String::from_utf8(output.stdout).unwrap();
            let mut expected = vec![
                store.display().to_string(),
                home.path().display().to_string(),
            ];
            if name == "pi" {
                expected.extend(["--session-dir".to_owned(), store.display().to_string()]);
            } else if name == "codex" {
                expected.extend([
                    "-c".to_owned(),
                    format!(
                        "sqlite_home={}",
                        toml::Value::String(store.display().to_string())
                    ),
                ]);
            }
            expected.extend(["--json".to_owned(), "two words".to_owned()]);
            assert_eq!(lines.lines().collect::<Vec<_>>(), expected);
        }
        assert_eq!(
            store.metadata().unwrap().permissions().mode() & 0o777,
            0o700
        );
        if name != "pi" {
            assert_eq!(
                fs::read_link(store.join(setting)).unwrap(),
                normal.join(setting)
            );
        }
        if name == "pi" {
            for option in ["--session-dir", "--session"] {
                let blocked = launch(&["private", name, option, "/shared/file.jsonl"]);
                assert_eq!(blocked.status.code(), Some(1));
                assert!(
                    String::from_utf8_lossy(&blocked.stderr)
                        .contains("outside the private Pi store")
                );
                assert!(blocked.stdout.is_empty());
            }
            assert_eq!(
                launch(&["private", name, "--session", "fixture-id"])
                    .status
                    .code(),
                Some(17)
            );
        } else {
            symlink(
                Path::new("/shared"),
                store.join(if name == "codex" {
                    "sessions"
                } else {
                    "projects"
                }),
            )
            .unwrap();
            let blocked = launch(&["private", name]);
            assert_eq!(blocked.status.code(), Some(1));
            assert!(String::from_utf8_lossy(&blocked.stderr).contains("symlink"));
            assert!(blocked.stdout.is_empty());
        }
    }
    for name in ["agy", "antigravity"] {
        let output = Command::new(env!("CARGO_BIN_EXE_sessiondb"))
            .args(["private", "--", name])
            .current_dir(home.path())
            .env("HOME", home.path())
            .env("PATH", &bin)
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&output.stderr).contains("sync exclude"));
        assert!(output.stdout.is_empty());
    }
}
