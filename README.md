# PRScout

[![Rust CI](https://github.com/gauravkangale/prscout/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/gauravkangale/prscout/actions/workflows/ci.yml)
[![OpenSSF Best Practices](https://www.bestpractices.dev/projects/18687/badge)](https://www.bestpractices.dev/projects/18687)

A read-only Rust CLI for tracking public GitHub pull requests across repositories. Useful for open-source contributors who want to distinguish pending, merged and closed-unmerged work without switching among repositories.

## Run

Requires Rust 1.87 or later and a maintained curl/TLS backend supporting TLS 1.2+, `--ciphers`, `--tls13-ciphers`, and `--curves`, with an up-to-date CA trust store. No token, account login or payment is needed. PRScout restricts transport to HTTPS, retains certificate validation, and fails closed if the required TLS version is unavailable. Transport permits only AES-128/256-GCM or ChaCha20-Poly1305 cipher suites and X25519/P-256/P-384 key-exchange groups; TLS 1.2 suites require ephemeral elliptic-curve key exchange. These choices exclude shorter symmetric keys and legacy protocols. Certificate validation remains delegated to the installed TLS backend; use a maintained build with standard certificate security policies. An unsupported policy fails instead of retrying with weaker flags.

```sh
cargo run -- --version
cargo run -- gauravkangale
cargo run -- gauravkangale --state open
cargo run -- gauravkangale --state merged --json
cargo run -- gauravkangale --state merged --json --strict
cargo run -- gauravkangale --limit 250
cargo run -- gauravkangale --repo layer5io/wasm-filters
cargo run -- gauravkangale --since 2026-12-01
```

Use any valid username. Narrow results with `--repo OWNER/REPO` or `--since YYYY-MM-DD` (pull requests updated on or after the given date). Results contain title, status, update time and link, with JSON output for other tools. By default, the search fetches up to 100 recently updated public PRs. Pass `--limit 1..1000` to request more or fewer, subject to GitHub’s 1,000-result search cap; the reported total may be higher. Pagination avoids duplicate URLs and flags changing or incomplete results. GitHub's public REST API limits unauthenticated requests. PRScout reports API errors rather than inventing results. It never changes any repository, posts comments, or counts badges.

## Install locally

From a checkout of this repository, install the CLI into Cargo's binary directory:

```sh
cargo install --path . --locked
prscout --version
prscout gauravkangale --state merged
```

The installation uses the repository's lockfile and requires the same Rust and curl environment as the examples above. To remove the local executable, run `cargo uninstall prscout`.

## Reading a report

The terminal report shows how many pull requests were returned out of the total public matches. A limit of 100 does not mean there are only 100 matching PRs.

| State | Meaning |
| --- | --- |
| `open` | Open and not merged |
| `merged` | Closed with a recorded merge timestamp |
| `closed` | Closed without merging |

`--since` filters the PR's **last update date**, not the date it was opened or merged. For example, a PR created in November and updated in December can match a December filter.

For automation, use `--json`. An illustrative response containing one of two matching PRs (when `--limit 1` is used) looks like this:

```json
{
  "total_count": 2,
  "returned": 1,
  "incomplete_results": false,
  "pull_requests": [
    {
      "state": "merged",
      "title": "Fix a documentation typo",
      "url": "https://github.com/example/project/pull/42",
      "updated_at": "2026-12-24T12:00:00Z"
    }
  ]
}
```

- `total_count` is GitHub's reported number of matches on the first page; `returned` is the number of unique PRs included in this report.
- `incomplete_results: true` signals a potentially incomplete or changing search result. Re-run after a delay and avoid treating it as a complete count. Add `--strict` when a script must reject such results: PRScout exits nonzero, prints a diagnostic to stderr and produces no report on stdout. This does not reject intentional truncation through `--limit` or change GitHub’s 1,000-result cap; compare `returned` and `total_count` if every matching PR is required.
- A valid empty search returns an empty `pull_requests` array. An HTTP, transport, invalid argument, or malformed response error instead returns a nonzero exit code with a diagnostic on stderr.
- The JSON example is synthetic. PRScout cannot retrieve private PRs or substitute for the GitHub contribution calendar.

## Verification

The live Rust CI badge links to the workflow runs on the default branch. Each run checks formatting, executes the locked test suite and treats Clippy warnings as errors. A green result means all three checks succeeded on the Linux runner; it is not a cross-platform compatibility guarantee or a security certification.

To reproduce the checks from a local checkout:

```sh
cargo test --locked
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
```

Uses the GitHub REST [search endpoint](https://docs.github.com/en/rest/search/search) and [search qualifiers](https://docs.github.com/en/search-github/searching-on-github/searching-issues-and-pull-requests). Not affiliated with GitHub.

## Support

Report problems using the repository issue tracker. Initial implementation and tests were prepared with AI assistance.

See [CONTRIBUTING.md](CONTRIBUTING.md) for changes and tests, and [SECURITY.md](SECURITY.md) for vulnerability reporting guidance.

## License

MIT; see [LICENSE](LICENSE).
