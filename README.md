# PRScout

A read-only Rust CLI for tracking public GitHub pull requests across repositories. Useful for open-source contributors who want to distinguish pending, merged and closed-unmerged work without switching among repositories.

## Run

Requires Rust 1.87 or later and curl with TLS 1.2 or newer and an up-to-date CA trust store. No token, account login or payment is needed. PRScout restricts transport to HTTPS, retains certificate validation, and fails closed if the required TLS version is unavailable. The installed curl/TLS backend controls cipher and key parameters. Use a supported, updated curl installation.

```sh
cargo run -- --version
cargo run -- gauravkangale
cargo run -- gauravkangale --state open
cargo run -- gauravkangale --state merged --json
cargo run -- gauravkangale --limit 250
cargo run -- gauravkangale --repo layer5io/wasm-filters
cargo run -- gauravkangale --since 2026-12-01
```

Use any valid username. Narrow results with `--repo OWNER/REPO` or `--since YYYY-MM-DD` (pull requests updated on or after the given date). Results contain title, status, update time and link, with JSON output for other tools. By default, the search fetches up to 100 recently updated public PRs. Pass `--limit 1..1000` to request more or fewer, subject to GitHub’s 1,000-result search cap; the reported total may be higher. Pagination avoids duplicate URLs and flags changing or incomplete results. GitHub's public REST API limits unauthenticated requests. PRScout reports API errors rather than inventing results. It never changes any repository, posts comments, or counts badges.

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
