#[cfg(unix)]
#[test]
fn cli_exits_cleanly_when_output_reader_closes() {
    use std::{
        os::{fd::OwnedFd, unix::net::UnixStream},
        process::{Command, Stdio},
    };

    for argument in ["--help", "--version"] {
        let (reader, writer) = UnixStream::pair().unwrap();
        drop(reader);
        let output_fd: OwnedFd = writer.into();
        let output = Command::new(env!("CARGO_BIN_EXE_prscout"))
            .arg(argument)
            .stdout(Stdio::from(output_fd))
            .stderr(Stdio::piped())
            .output()
            .unwrap();
        assert!(output.status.success(), "{argument}: {:?}", output);
        assert!(output.stderr.is_empty(), "{argument}: {:?}", output);
    }
}

#[cfg(unix)]
#[test]
fn strict_mode_rejects_incomplete_reports_without_writing_stdout() {
    use std::{
        fs,
        os::unix::fs::PermissionsExt,
        path::PathBuf,
        process::Command,
        time::{SystemTime, UNIX_EPOCH},
    };

    struct Fixture(PathBuf);
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    let path = std::env::temp_dir().join(format!(
        "prscout-strict-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&path).unwrap();
    let fixture = Fixture(path);
    let curl = fixture.0.join("curl");
    fs::write(&curl, "#!/bin/sh\nprintf '%s' \"$PRSCOUT_TEST_RESPONSE\"\n").unwrap();
    fs::set_permissions(&curl, fs::Permissions::from_mode(0o700)).unwrap();

    let run = |args: &[&str], result: &serde_json::Value| {
        Command::new(env!("CARGO_BIN_EXE_prscout"))
            .args(args)
            .env("PATH", &fixture.0)
            .env("PRSCOUT_TEST_RESPONSE", result.to_string())
            .output()
            .unwrap()
    };
    let mut response = serde_json::json!({
        "total_count": 2,
        "incomplete_results": true,
        "items": [{"title": "Fix bug", "html_url": "https://github.com/a/b/pull/1",
                   "state": "open", "updated_at": "2026-12-31T12:00:00Z",
                   "pull_request": { "merged_at": null }}]
    });

    for args in [
        &["abc", "--strict", "--limit", "1"][..],
        &["abc", "--strict", "--limit", "1", "--json"],
    ] {
        let output = run(args, &response);
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        let stderr = String::from_utf8(output.stderr).unwrap();
        assert!(
            stderr.contains("Search results may be incomplete"),
            "{stderr}"
        );
    }

    let output = run(&["abc", "--limit", "1", "--json"], &response);
    assert!(output.status.success());
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["incomplete_results"], true);

    // A user-specified limit is intentional truncation, not an incomplete fetch.
    response["incomplete_results"] = false.into();
    let output = run(&["abc", "--limit", "1", "--strict", "--json"], &response);
    assert!(output.status.success(), "{:?}", output);
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["incomplete_results"], false);
    assert_eq!(report["returned"], 1);
    assert_eq!(report["total_count"], 2);

    // An inconsistent API count is unreliable even if the API itself reports
    // incomplete_results=false. Strict reports must reject it before writing.
    response["total_count"] = 0.into();
    let output = run(&["abc", "--limit", "1", "--strict", "--json"], &response);
    assert!(!output.status.success(), "{:?}", output);
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(
        stderr.contains("Search results may be incomplete"),
        "{stderr}"
    );
}
