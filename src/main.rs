use serde_json::{json, Value};
use std::{
    collections::HashSet,
    env,
    ffi::OsString,
    io::{self, Write},
    process::{Command, ExitCode, Output},
};

const API: &str = "https://api.github.com/search/issues";
const TLS12_CIPHERS: &str = "ECDHE-ECDSA-AES128-GCM-SHA256:ECDHE-RSA-AES128-GCM-SHA256:ECDHE-ECDSA-AES256-GCM-SHA384:ECDHE-RSA-AES256-GCM-SHA384";
const TLS13_CIPHERS: &str =
    "TLS_AES_128_GCM_SHA256:TLS_AES_256_GCM_SHA384:TLS_CHACHA20_POLY1305_SHA256";
const TLS_CURVES: &str = "X25519:P-256:P-384";
const HELP: &str = "Usage: prscout --version\n       prscout <github-user> [--state all|open|merged|closed] [--limit 1..1000] [--repo OWNER/REPO] [--since YYYY-MM-DD] [--until YYYY-MM-DD] [--json|--csv]\nFetch recently updated public pull requests (default 100). No token or write access needed.";

fn valid_login(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 39
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.as_bytes()[s.len() - 1].is_ascii_alphanumeric()
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && !s.contains("--")
}
fn query(login: &str, state: &str) -> Result<String, String> {
    if !valid_login(login) {
        return Err("Invalid GitHub username".into());
    }
    let filter = match state {
        "all" => "",
        "open" => " is:open",
        "merged" => " is:merged",
        "closed" => " is:closed is:unmerged",
        _ => return Err("Invalid --state".into()),
    };
    Ok(format!("is:pr is:public author:{login}{filter}"))
}
fn repository_qualifier(repo: &str) -> Result<String, String> {
    let (owner, name) = repo.split_once('/').ok_or("--repo requires OWNER/REPO")?;
    if !valid_login(owner)
        || name.is_empty()
        || name.len() > 100
        || matches!(name, "." | "..")
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
    {
        return Err("Invalid --repo: expected OWNER/REPO".into());
    }
    Ok(format!(" repo:{repo}"))
}

fn validate_date(date: &str, flag: &str) -> Result<(), String> {
    let bytes = date.as_bytes();
    let invalid = || format!("Invalid {flag}: expected a valid YYYY-MM-DD");
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !bytes
            .iter()
            .enumerate()
            .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
    {
        return Err(invalid());
    }
    let year: u32 = date[..4].parse().map_err(|_| invalid())?;
    let month: u32 = date[5..7].parse().map_err(|_| invalid())?;
    let day: u32 = date[8..].parse().map_err(|_| invalid())?;
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let max = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return Err(invalid()),
    };
    if year == 0 || day == 0 || day > max {
        return Err(invalid());
    }
    Ok(())
}

fn date_window(since: Option<&str>, until: Option<&str>) -> Result<String, String> {
    if let Some(date) = since {
        validate_date(date, "--since")?;
    }
    if let Some(date) = until {
        validate_date(date, "--until")?;
    }
    match (since, until) {
        (Some(start), Some(end)) if start > end => {
            Err("--since must be on or before --until".to_owned())
        }
        (Some(start), Some(end)) => Ok(format!(" updated:{start}..{end}")),
        (Some(start), None) => Ok(format!(" updated:>={start}")),
        (None, Some(end)) => Ok(format!(" updated:<={end}")),
        (None, None) => Ok(String::new()),
    }
}

fn parse_response(body: &[u8]) -> Result<Value, String> {
    let v: Value = serde_json::from_slice(body).map_err(|e| format!("Invalid JSON: {e}"))?;
    if let Some(msg) = v.get("message").and_then(Value::as_str) {
        return Err(msg.to_owned());
    }
    let total = v["total_count"].as_u64().ok_or("Missing result count")?;
    let items = v["items"].as_array().ok_or("Missing items")?;
    let mut result = Vec::new();
    for item in items {
        let url = item["html_url"].as_str().ok_or("Missing PR URL")?;
        let title = item["title"].as_str().ok_or("Missing title")?;
        let pr = item["pull_request"]
            .as_object()
            .ok_or("Missing pull request metadata")?;
        let merged = pr.get("merged_at").ok_or("Missing merge timestamp")?;
        let state = match (item["state"].as_str(), merged) {
            (Some("closed"), Value::String(date)) if !date.is_empty() => "merged",
            (Some("open"), Value::Null) => "open",
            (Some("closed"), Value::Null) => "closed",
            _ => return Err("Invalid PR state or merge timestamp".into()),
        };
        let updated = item["updated_at"].as_str().ok_or("Missing update time")?;
        result.push(json!({"state":state,"title":title,"url":url,"updated_at":updated}));
    }
    Ok(
        json!({"total_count":total,"returned":result.len(),"incomplete_results":v["incomplete_results"].as_bool().unwrap_or(true),"pull_requests":result}),
    )
}
fn curl_command(q: &str, page: usize, per_page: usize) -> Command {
    let mut command = Command::new("curl");
    command.args([
        // Ignore .curlrc: user configuration must not introduce credentials or redirects.
        "--disable",
        "--silent",
        "--show-error",
        "--fail-with-body",
        "--proto",
        "=https",
        // Refuse TLS 1.0/1.1; curl retains normal certificate verification.
        "--tlsv1.2",
        "--ciphers",
        TLS12_CIPHERS,
        "--tls13-ciphers",
        TLS13_CIPHERS,
        "--curves",
        TLS_CURVES,
        "--max-time",
        "20",
        "--get",
        API,
        "--data-urlencode",
        &format!("q={q}"),
        "--data-urlencode",
        "sort=updated",
        "--data-urlencode",
        "order=desc",
        "--data-urlencode",
        &format!("per_page={per_page}"),
        "--data-urlencode",
        &format!("page={page}"),
        "-H",
        "Accept: application/vnd.github+json",
        "-A",
        concat!("PRScout/", env!("CARGO_PKG_VERSION")),
    ]);
    command
}

fn fetch_page(q: &str, page: usize, per_page: usize) -> Result<Value, String> {
    let output = curl_command(q, page, per_page)
        .output()
        .map_err(|e| format!("Could not run curl: {e}"))?;
    interpret_curl_output(output)
}

fn interpret_curl_output(output: Output) -> Result<Value, String> {
    if output.status.success() {
        return parse_response(&output.stdout);
    }
    // Prefer GitHub's actual API message; a transport error often has no JSON body.
    if let Ok(body) = serde_json::from_slice::<Value>(&output.stdout) {
        if let Some(message) = body["message"].as_str().filter(|s| !s.trim().is_empty()) {
            return Err(message.to_owned());
        }
    }
    let diagnostic = String::from_utf8_lossy(&output.stderr);
    if !diagnostic.trim().is_empty() {
        return Err(diagnostic.trim().to_owned());
    }
    Err(format!("curl failed ({})", output.status))
}
fn parse_limit(value: &str) -> Result<usize, String> {
    value
        .parse::<usize>()
        .ok()
        .filter(|n| (1..=1000).contains(n))
        .ok_or_else(|| "--limit must be an integer between 1 and 1000".to_owned())
}

fn collect_pages(
    limit: usize,
    mut fetch: impl FnMut(usize, usize) -> Result<Value, String>,
) -> Result<Value, String> {
    let per_page = limit.min(100);
    let mut total = 0u64;
    let mut incomplete = false;
    let mut seen = HashSet::new();
    let mut items = Vec::new();
    for page in 1..=limit.div_ceil(per_page) {
        let result = fetch(page, per_page)?;
        let count = result["total_count"]
            .as_u64()
            .ok_or("Missing result count")?;
        if page == 1 {
            total = count;
        } else if total != count {
            incomplete = true;
        }
        incomplete |= result["incomplete_results"].as_bool() != Some(false);
        let rows = result["pull_requests"]
            .as_array()
            .ok_or("Missing pull requests")?;
        for row in rows {
            let url = row["url"].as_str().ok_or("Missing PR URL")?;
            if seen.insert(url.to_owned()) {
                if items.len() < limit {
                    items.push(row.clone());
                }
            } else {
                incomplete = true;
            }
        }
        if items.len() >= limit || rows.len() < per_page || (page * per_page) as u64 >= total {
            break;
        }
    }
    if (items.len() as u64) < total.min(limit as u64) {
        incomplete = true;
    }
    Ok(json!({
        "total_count": total,
        "returned": items.len(),
        "incomplete_results": incomplete,
        "pull_requests": items
    }))
}
fn safe_display(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') { ' ' } else { c })
        .collect()
}
#[derive(Debug, PartialEq, Eq)]
struct Options {
    login: String,
    state: String,
    limit: usize,
    format_json: bool,
    format_csv: bool,
    repo: Option<String>,
    since: Option<String>,
    until: Option<String>,
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<Option<Options>, String> {
    let mut args = args.into_iter();
    let login = args.next().ok_or(HELP)?;
    if login == "--help" || login == "-h" {
        return Ok(None);
    }
    let mut format_json = false;
    let mut format_csv = false;
    let mut state = None;
    let mut limit = None;
    let mut repo = None;
    let mut since = None;
    let mut until = None;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => return Ok(None),
            "--json" if !format_json && !format_csv => format_json = true,
            "--csv" if !format_csv && !format_json => format_csv = true,
            "--json" if format_csv => return Err("--json and --csv are mutually exclusive".into()),
            "--csv" if format_json => return Err("--json and --csv are mutually exclusive".into()),
            "--state" if state.is_none() => {
                state = Some(args.next().ok_or("--state requires a value")?)
            }
            "--limit" if limit.is_none() => {
                limit = Some(parse_limit(
                    &args.next().ok_or("--limit requires a value")?,
                )?)
            }
            "--repo" if repo.is_none() => {
                let value = args.next().ok_or("--repo requires a value")?;
                repository_qualifier(&value)?;
                repo = Some(value);
            }
            "--since" if since.is_none() => {
                let value = args.next().ok_or("--since requires a value")?;
                validate_date(&value, "--since")?;
                since = Some(value);
            }
            "--until" if until.is_none() => {
                let value = args.next().ok_or("--until requires a value")?;
                validate_date(&value, "--until")?;
                until = Some(value);
            }
            "--json" | "--csv" | "--state" | "--limit" | "--repo" | "--since" | "--until" => {
                return Err(format!("Repeated argument: {arg}"))
            }
            _ => return Err(format!("Unknown argument: {arg}")),
        }
    }
    let state = state.unwrap_or_else(|| "all".to_owned());
    query(&login, &state)?;
    date_window(since.as_deref(), until.as_deref())?;
    Ok(Some(Options {
        login,
        state,
        limit: limit.unwrap_or(100),
        format_json,
        format_csv,
        repo,
        since,
        until,
    }))
}

fn unicode_args(args: impl IntoIterator<Item = OsString>) -> Result<Vec<String>, String> {
    args.into_iter()
        .map(|arg| {
            arg.into_string()
                .map_err(|_| "Arguments must be valid Unicode".to_owned())
        })
        .collect()
}

fn run() -> Result<(), String> {
    let args = unicode_args(env::args_os().skip(1))?;
    if args.len() == 1 && args[0] == "--version" {
        return output_result(writeln!(
            io::stdout().lock(),
            "prscout {}",
            env!("CARGO_PKG_VERSION")
        ));
    }
    let Some(Options {
        login,
        state,
        limit,
        format_json,
        format_csv,
        repo,
        since,
        until,
    }) = parse_args(args)?
    else {
        return output_result(writeln!(io::stdout().lock(), "{HELP}"));
    };
    let mut q = query(&login, &state)?;
    if let Some(repo) = &repo {
        q.push_str(&repository_qualifier(repo)?);
    }
    q.push_str(&date_window(since.as_deref(), until.as_deref())?);
    let report = collect_pages(limit, |page, per_page| fetch_page(&q, page, per_page))?;
    let mut stdout = io::stdout().lock();
    if format_json {
        let text = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
        return output_result(writeln!(stdout, "{text}"));
    }
    let items = report["pull_requests"]
        .as_array()
        .ok_or("Missing pull requests")?;
    if report["incomplete_results"].as_bool() != Some(false) {
        let _ = writeln!(
            io::stderr().lock(),
            "Search results may be incomplete or changed during pagination."
        );
    }
    if format_csv {
        let returned = report["returned"].as_u64().unwrap_or(0);
        let total = report["total_count"].as_u64().unwrap_or(0);
        if returned < total {
            let _ = writeln!(
                io::stderr().lock(),
                "Exported {returned} of {total} matching pull requests."
            );
        }
        return output_result(write_csv_report(&mut stdout, items));
    }
    output_result(write_text_report(
        &mut stdout,
        &login,
        &state,
        &report,
        items,
    ))
}

fn output_result(result: io::Result<()>) -> Result<(), String> {
    match result {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        Err(error) => Err(format!("Could not write output: {error}")),
    }
}

fn write_text_report(
    out: &mut impl Write,
    login: &str,
    state: &str,
    report: &Value,
    items: &[Value],
) -> io::Result<()> {
    writeln!(
        out,
        "PRScout · @{login} · {state}\n{} returned / {} total public pull requests",
        report["returned"], report["total_count"]
    )?;
    for p in items {
        writeln!(out, "{}", format_pr(p))?;
    }
    out.flush()
}
// Keep each untrusted value in one quoted cell and guard spreadsheet formula prefixes.
fn csv_cell(value: &str) -> String {
    let clean = safe_display(value);
    let needs_guard = clean.trim_start().starts_with(['=', '+', '-', '@']);
    let escaped = clean.replace('"', "\"\"");
    let prefix = if needs_guard { "'" } else { "" };
    format!("\"{prefix}{escaped}\"")
}

fn write_csv_report(out: &mut impl Write, items: &[Value]) -> io::Result<()> {
    writeln!(out, "state,title,updated_at,url\r")?;
    for item in items {
        let cells = ["state", "title", "updated_at", "url"]
            .map(|key| csv_cell(item[key].as_str().unwrap_or("")));
        writeln!(out, "{}\r", cells.join(","))?;
    }
    out.flush()
}

fn format_pr(p: &Value) -> String {
    format!(
        "\n[{}] {}\n  Updated: {}\n  {}",
        safe_display(p["state"].as_str().unwrap_or("?")),
        safe_display(p["title"].as_str().unwrap_or("")),
        safe_display(p["updated_at"].as_str().unwrap_or("unknown")),
        safe_display(p["url"].as_str().unwrap_or(""))
    )
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let _ = writeln!(io::stderr().lock(), "PRScout: {}", safe_display(&e));
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn early_closed_output_is_successful_but_other_io_errors_fail() {
        assert!(output_result(Err(io::ErrorKind::BrokenPipe.into())).is_ok());
        assert!(output_result(Err(io::ErrorKind::WriteZero.into())).is_err());
        assert!(output_result(Ok(())).is_ok());
    }

    #[test]
    fn text_report_propagates_write_failure_and_preserves_output() {
        struct Closed;
        impl Write for Closed {
            fn write(&mut self, _buf: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let items = vec![
            json!({"state":"open","title":"Fix bug","updated_at":"2026-12-27","url":"https://github.com/a/b/pull/1"}),
        ];
        let report = json!({"returned":1,"total_count":2});
        assert_eq!(
            write_text_report(&mut Closed, "abc", "all", &report, &items)
                .unwrap_err()
                .kind(),
            io::ErrorKind::BrokenPipe
        );
        let mut output = Vec::new();
        write_text_report(&mut output, "abc", "all", &report, &items).unwrap();
        assert_eq!(
            String::from_utf8(output).unwrap(),
            "PRScout · @abc · all\n1 returned / 2 total public pull requests\n\n[open] Fix bug\n  Updated: 2026-12-27\n  https://github.com/a/b/pull/1\n"
        );
    }

    #[test]
    fn csv_export_quotes_cells_and_guards_formula_prefixes() {
        assert_eq!(csv_cell("Fix, \"tests\""), "\"Fix, \"\"tests\"\"\"");
        for value in ["=1+1", "  +1", "-2", "@SUM(A1)", "\t=cmd", "\n=1+1"] {
            assert!(csv_cell(value).starts_with("\"'"));
        }
        assert_eq!(csv_cell("test\nnext"), "\"test next\"");
        let items = vec![
            json!({"state":"merged","title":"Fix, \"tests\"","updated_at":"2026-12-29","url":"https://github.com/a/b/pull/1"}),
        ];
        let mut output = Vec::new();
        write_csv_report(&mut output, &items).unwrap();
        assert_eq!(String::from_utf8(output).unwrap(), "state,title,updated_at,url\r\n\"merged\",\"Fix, \"\"tests\"\"\",\"2026-12-29\",\"https://github.com/a/b/pull/1\"\r\n");
        let mut empty = Vec::new();
        write_csv_report(&mut empty, &[]).unwrap();
        assert_eq!(empty, b"state,title,updated_at,url\r\n");
    }

    #[test]
    fn csv_and_json_output_are_mutually_exclusive() {
        let parse = |args: &[&str]| parse_args(args.iter().map(|s| s.to_string()));
        assert!(parse(&["octocat", "--csv"]).unwrap().unwrap().format_csv);
        for args in [
            ["octocat", "--csv", "--json"],
            ["octocat", "--json", "--csv"],
            ["octocat", "--csv", "--csv"],
        ] {
            assert!(parse(&args).is_err());
        }
    }

    #[test]
    fn curl_transport_disables_config_and_requires_modern_https() {
        let cmd = curl_command("is:pr is:public author:octocat", 1, 5);
        let argv: Vec<_> = cmd.get_args().map(|arg| arg.to_string_lossy()).collect();
        assert_eq!(argv.first().map(|v| v.as_ref()), Some("--disable"));
        assert!(argv
            .windows(2)
            .any(|pair| pair[0] == "--proto" && pair[1] == "=https"));
        assert!(argv.iter().any(|arg| arg == "--tlsv1.2"));
        for (flag, policy) in [
            ("--ciphers", TLS12_CIPHERS),
            ("--tls13-ciphers", TLS13_CIPHERS),
            ("--curves", TLS_CURVES),
        ] {
            assert!(argv.windows(2).any(|p| p[0] == flag && p[1] == policy));
        }
        assert!(!argv
            .iter()
            .any(|arg| matches!(arg.as_ref(), "--insecure" | "-k" | "--location" | "-L")));
        assert!(argv.iter().any(|arg| arg == API));
    }
    #[cfg(unix)]
    #[test]
    fn malformed_os_arguments_return_error_instead_of_panicking() {
        use std::os::unix::ffi::OsStringExt;
        assert_eq!(
            unicode_args([OsString::from_vec(vec![0xff])]).unwrap_err(),
            "Arguments must be valid Unicode"
        );
    }

    #[cfg(unix)]
    #[test]
    fn failed_curl_prefers_meaningful_diagnostics() {
        use std::os::unix::process::ExitStatusExt;
        let failure = |stdout: &[u8], stderr: &[u8]| Output {
            status: std::process::ExitStatus::from_raw(6 << 8),
            stdout: stdout.to_vec(),
            stderr: stderr.to_vec(),
        };
        assert_eq!(
            interpret_curl_output(failure(b"", b"curl: (6) Could not resolve host\n")).unwrap_err(),
            "curl: (6) Could not resolve host"
        );
        assert_eq!(
            interpret_curl_output(failure(
                br#"{"message":"API rate limit exceeded"}"#,
                b"HTTP 403"
            ))
            .unwrap_err(),
            "API rate limit exceeded"
        );
        assert!(
            interpret_curl_output(failure(b"<html>Bad Gateway</html>", b"HTTP 502"))
                .unwrap_err()
                .contains("502")
        );
        assert!(interpret_curl_output(failure(b"", b""))
            .unwrap_err()
            .contains("curl failed"));
    }

    #[test]
    fn text_output_includes_the_update_timestamp() {
        let pr = json!({"state":"merged","title":"Fix bug","updated_at":"2026-12-24T01:02:03Z","url":"https://github.com/a/b/pull/1"});
        assert_eq!(
            format_pr(&pr),
            "\n[merged] Fix bug\n  Updated: 2026-12-24T01:02:03Z\n  https://github.com/a/b/pull/1"
        );
    }
    #[test]
    fn date_filter_validates_real_calendar_dates() {
        for valid in ["2024-02-29", "2000-02-29", "2026-12-24"] {
            assert_eq!(
                date_window(Some(valid), None).unwrap(),
                format!(" updated:>={valid}")
            );
        }
        for invalid in [
            "2025-02-29",
            "1900-02-29",
            "2026-04-31",
            "2026-13-01",
            "2026-00-01",
            "0000-01-01",
            "2026-01-00",
            "2026-1-01",
            "2026-01-01 is:private",
            "日本語",
        ] {
            assert!(date_window(Some(invalid), None).is_err());
            assert!(date_window(None, Some(invalid)).is_err());
        }
    }
    #[test]
    fn date_window_supports_inclusive_bounds_and_validates_order() {
        assert_eq!(date_window(None, None).unwrap(), "");
        assert_eq!(
            date_window(None, Some("2026-12-29")).unwrap(),
            " updated:<=2026-12-29"
        );
        assert_eq!(
            date_window(Some("2026-12-01"), Some("2026-12-29")).unwrap(),
            " updated:2026-12-01..2026-12-29"
        );
        assert_eq!(
            date_window(Some("2026-12-29"), Some("2026-12-29")).unwrap(),
            " updated:2026-12-29..2026-12-29"
        );
        assert!(date_window(Some("2026-12-30"), Some("2026-12-29")).is_err());
        let parse = |args: &[&str]| parse_args(args.iter().map(|s| s.to_string()));
        let opts = parse(&["octocat", "--until", "2026-12-29", "--since", "2026-12-01"])
            .unwrap()
            .unwrap();
        assert_eq!(opts.until.as_deref(), Some("2026-12-29"));
        assert!(parse(&["octocat", "--until"]).is_err());
        assert!(parse(&["octocat", "--until", "2026-12-29", "--until", "2026-12-30"]).is_err());
        assert!(parse(&["octocat", "--until", "2026-12-01", "--since", "2026-12-29"]).is_err());
    }

    #[test]
    fn repository_filter_rejects_query_injection() {
        assert_eq!(
            repository_qualifier("rust-lang/rust").unwrap(),
            " repo:rust-lang/rust"
        );
        for invalid in ["repo", "a/", "a/b/c", "a/b is:private", "a/..", "a/\"b"] {
            assert!(repository_qualifier(invalid).is_err());
        }
        let args = ["abc", "--repo", "rust-lang/rust"].map(str::to_owned);
        assert_eq!(
            parse_args(args).unwrap().unwrap().repo.as_deref(),
            Some("rust-lang/rust")
        );
    }
    #[test]
    fn argument_parsing_detects_duplicates_and_help() {
        let parse = |args: &[&str]| parse_args(args.iter().map(|s| s.to_string()));
        assert_eq!(parse(&["abc", "--help"]).unwrap(), None);
        assert_eq!(parse(&["-h"]).unwrap(), None);
        for args in [
            &["abc", "--json", "--json"][..],
            &["abc", "--limit", "1", "--limit", "2"],
            &["abc", "--state", "open", "--state", "merged"],
            &["abc", "--state"],
        ] {
            assert!(parse(args).is_err());
        }
        let opts = parse(&["abc", "--json", "--limit", "20"]).unwrap().unwrap();
        assert_eq!(opts.limit, 20);
        assert!(opts.format_json);
    }
    #[test]
    fn valid_and_invalid_login() {
        assert!(valid_login("gauravkangale"));
        for login in ["", "a b", "--bad", "bad--name", "x:y", "name-"] {
            assert!(!valid_login(login));
        }
    }
    #[test]
    fn closed_query_excludes_merged() {
        assert_eq!(
            query("abc", "closed").unwrap(),
            "is:pr is:public author:abc is:closed is:unmerged"
        );
        assert!(query("abc", "deleted").is_err());
    }
    #[test]
    fn merged_and_open_status() {
        let v = parse_response(br#"{"total_count":2,"incomplete_results":false,"items":[{"title":"A","html_url":"https://example.com/a","state":"closed","updated_at":"2026-01-01","pull_request":{"merged_at":"2026-01-01"}},{"title":"B","html_url":"https://example.com/b","state":"open","updated_at":"2026-01-01","pull_request":{"merged_at":null}}]}"#).unwrap();
        assert_eq!(v["pull_requests"][0]["state"], "merged");
        assert_eq!(v["pull_requests"][1]["state"], "open");
    }
    #[test]
    fn malformed_pr_metadata_is_rejected() {
        let base = json!({"title":"A","html_url":"https://github.com/a/b/pull/1","state":"open","updated_at":"2026-01-01"});
        for meta in [
            None,
            Some(json!({})),
            Some(json!({"merged_at":42})),
            Some(json!({"merged_at":"2026-01-01"})),
        ] {
            let mut item = base.clone();
            if let Some(meta) = meta {
                item["pull_request"] = meta;
            }
            let page = json!({"total_count":1,"incomplete_results":false,"items":[item]});
            assert!(parse_response(page.to_string().as_bytes()).is_err());
        }
    }
    #[test]
    fn errors_and_empty_results() {
        assert!(parse_response(br#"{"message":"rate limit"}"#).is_err());
        assert!(parse_response(b"no json").is_err());
        assert_eq!(
            parse_response(br#"{"total_count":0,"incomplete_results":false,"items":[]}"#).unwrap()
                ["returned"],
            0
        );
    }
    fn fake_page(total: u64, range: std::ops::Range<usize>) -> Value {
        json!({
            "total_count": total,
            "incomplete_results": false,
            "pull_requests": range.map(|n| json!({"url": format!("https://example.com/{n}")})).collect::<Vec<_>>()
        })
    }
    #[test]
    fn limit_validated_and_pagination_truncated() {
        assert_eq!(parse_limit("151").unwrap(), 151);
        for invalid in ["0", "1001", "-1", "not a number"] {
            assert!(parse_limit(invalid).is_err());
        }
        let mut pages = Vec::new();
        let result = collect_pages(151, |page, size| {
            pages.push((page, size));
            Ok(fake_page(250, (page - 1) * size..page * size))
        })
        .unwrap();
        assert_eq!(pages, [(1, 100), (2, 100)]);
        assert_eq!(result["returned"], 151);
        assert_eq!(result["total_count"], 250);
        assert_eq!(result["incomplete_results"], false);
    }
    #[test]
    fn short_page_stops_before_exhausting_request_budget() {
        let mut calls = 0;
        let result = collect_pages(1000, |_, _| {
            calls += 1;
            Ok(fake_page(12, 0..12))
        })
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(result["returned"], 12);
        assert_eq!(result["incomplete_results"], false);
    }
    #[test]
    fn duplicate_results_are_not_counted_and_flag_incomplete() {
        let result = collect_pages(200, |page, _| {
            Ok(fake_page(200, if page == 1 { 0..100 } else { 99..199 }))
        })
        .unwrap();
        assert_eq!(result["returned"], 199);
        assert_eq!(result["incomplete_results"], true);
    }
    #[test]
    fn error_on_later_page_is_not_silently_ignored() {
        let result = collect_pages(200, |page, _| {
            if page == 1 {
                Ok(fake_page(200, 0..100))
            } else {
                Err("rate limit".into())
            }
        });
        assert_eq!(result.unwrap_err(), "rate limit");
    }
    #[test]
    fn control_chars_removed() {
        assert_eq!(safe_display("a\nb\x1bc"), "a b c");
        assert_eq!(safe_display("a\u{202e}b\u{2066}c"), "a b c");
        assert_eq!(safe_display("Élodie 日本語"), "Élodie 日本語");
    }
}
