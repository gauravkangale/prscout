# PRScout

[![OpenSSF Best Practices](https://www.bestpractices.dev/projects/18687/badge)](https://www.bestpractices.dev/projects/18687)

A read-only Rust CLI for tracking public GitHub pull requests across repositories. Useful for open-source contributors who want to distinguish pending, merged and closed-unmerged work without switching among repositories.

## Run

Requires Rust 1.87 or later and a maintained curl/TLS backend supporting TLS 1.2+, `--ciphers`, `--tls13-ciphers`, and `--curves`, with an up-to-date CA trust store. No token, account login or payment is needed. PRScout restricts transport to HTTPS, retains certificate validation, and fails closed if the required TLS version is unavailable. Transport permits only AES-128/256-GCM or ChaCha20-Poly1305 cipher suites and X25519/P-256/P-384 key-exchange groups; TLS 1.2 suites require ephemeral elliptic-curve key exchange. These choices exclude shorter symmetric keys and legacy protocols. Certificate validation remains delegated to the installed TLS backend; use a maintained build with standard certificate security policies. An unsupported policy fails instead of retrying with weaker flags.

```sh
cargo run -- --version
cargo run -- gauravkangale
cargo run -- gauravkangale --state open
cargo run -- gauravkangale --state merged --json
cargo run -- gauravkangale --state merged --csv > pull-requests.csv
cargo run -- gauravkangale --limit 250
cargo run -- gauravkangale --repo layer5io/wasm-filters
cargo run -- gauravkangale --since 2026-12-01
cargo run -- gauravkangale --since 2026-12-01 --until 2026-12-15
```

Use any valid username. Narrow results with `--repo OWNER/REPO` or a date window: `--since YYYY-MM-DD` and `--until YYYY-MM-DD` filter by last update, not creation or merge time. Both date bounds are inclusive and optional; when both are supplied the start must not follow the end. GitHub search uses UTC dates. Results contain title, status, update time and link, with JSON output for other tools or CSV for spreadsheets. CSV uses quoted fields, replaces display-control characters with spaces, and prefixes formula-like cell values with an apostrophe; use JSON when you need the original text unchanged. CSV warnings and truncation notices go to stderr, not the exported file. By default, the search fetches up to 100 recently updated public PRs. Pass `--limit 1..1000` to request more or fewer, subject to GitHub’s 1,000-result search cap; the reported total may be higher. Pagination avoids duplicate URLs and flags changing or incomplete results. GitHub's public REST API limits unauthenticated requests. PRScout reports API errors rather than inventing results. It never changes any repository, posts comments, or counts badges.

## Verification

```sh
cargo test
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
```

Uses the GitHub REST [search endpoint](https://docs.github.com/en/rest/search/search) and [search qualifiers](https://docs.github.com/en/search-github/searching-on-github/searching-issues-and-pull-requests). Not affiliated with GitHub.

## Support

Report problems using the repository issue tracker. Initial implementation and tests were prepared with AI assistance.

See [CONTRIBUTING.md](CONTRIBUTING.md) for changes and tests, and [SECURITY.md](SECURITY.md) for vulnerability reporting guidance.

## License

MIT; see [LICENSE](LICENSE).
