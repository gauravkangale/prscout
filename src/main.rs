use serde_json::{json, Value};
use std::{
    env,
    process::{Command, ExitCode},
};

const API: &str = "https://api.github.com/search/issues";
const HELP: &str = "Usage: prscout <github-user> [--state all|open|merged|closed] [--json]\nFetch up to 100 recently updated public pull requests. No token or write access needed.";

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
        let state = if item["pull_request"]["merged_at"].is_string() {
            "merged"
        } else {
            match item["state"].as_str() {
                Some("open") => "open",
                Some("closed") => "closed",
                _ => return Err("Unknown PR state".into()),
            }
        };
        let updated = item["updated_at"].as_str().ok_or("Missing update time")?;
        result.push(json!({"state":state,"title":title,"url":url,"updated_at":updated}));
    }
    Ok(
        json!({"total_count":total,"returned":result.len(),"incomplete_results":v["incomplete_results"].as_bool().unwrap_or(true),"pull_requests":result}),
    )
}
fn fetch(q: &str) -> Result<Value, String> {
    let output = Command::new("curl")
        .args([
            "--silent",
            "--show-error",
            "--fail-with-body",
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
            "per_page=100",
            "-H",
            "Accept: application/vnd.github+json",
            "-A",
            "PRScout/0.1",
        ])
        .output()
        .map_err(|e| format!("Could not run curl: {e}"))?;
    let parsed = parse_response(&output.stdout);
    if !output.status.success() {
        return Err(parsed
            .err()
            .unwrap_or_else(|| String::from_utf8_lossy(&output.stderr).trim().to_owned()));
    }
    parsed
}
fn safe_display(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}
fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let login = args.next().ok_or(HELP)?;
    if login == "--help" || login == "-h" {
        println!("{HELP}");
        return Ok(());
    }
    let mut format_json = false;
    let mut state = String::from("all");
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--json" => format_json = true,
            "--state" => state = args.next().ok_or("--state requires a value")?,
            _ => return Err(format!("Unknown argument: {arg}")),
        }
    }
    let report = fetch(&query(&login, &state)?)?;
    if format_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
        );
        return Ok(());
    }
    println!(
        "PRScout · @{login} · {state}\n{} returned / {} total public pull requests",
        report["returned"], report["total_count"]
    );
    if report["incomplete_results"].as_bool() != Some(false) {
        eprintln!("GitHub reported incomplete search results.");
    }
    for p in report["pull_requests"]
        .as_array()
        .ok_or("Missing pull requests")?
    {
        println!(
            "\n[{}] {}\n  {}",
            p["state"].as_str().unwrap_or("?"),
            safe_display(p["title"].as_str().unwrap_or("")),
            safe_display(p["url"].as_str().unwrap_or(""))
        );
    }
    Ok(())
}
fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("PRScout: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn errors_and_empty_results() {
        assert!(parse_response(br#"{"message":"rate limit"}"#).is_err());
        assert!(parse_response(b"no json").is_err());
        assert_eq!(
            parse_response(br#"{"total_count":0,"incomplete_results":false,"items":[]}"#).unwrap()
                ["returned"],
            0
        );
    }
    #[test]
    fn control_chars_removed() {
        assert_eq!(safe_display("a\nb\x1bc"), "a b c");
    }
}
