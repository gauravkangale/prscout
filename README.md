# PRScout

A read-only Rust CLI for tracking public GitHub pull requests across repositories. Useful for open-source contributors who want to distinguish pending, merged and closed-unmerged work without switching among repositories.

## Run

Requires Rust and curl. No token, account login or payment is needed.

```sh
cargo run -- gauravkangale
cargo run -- gauravkangale --state open
cargo run -- gauravkangale --state merged --json
```

Use any valid username. Results contain title, status, update time and link, with JSON output for other tools. The search fetches the 100 most recently updated public PRs at most; the reported total may be higher. GitHub's public REST API limits unauthenticated requests. PRScout reports API errors rather than inventing results. It never changes any repository, posts comments, or counts badges.

## Verification

```sh
cargo test
cargo fmt --check
```

Uses the GitHub REST [search endpoint](https://docs.github.com/en/rest/search/search) and [search qualifiers](https://docs.github.com/en/search-github/searching-on-github/searching-issues-and-pull-requests). Not affiliated with GitHub.

## Support

Report problems using the repository issue tracker. Initial implementation and tests were prepared with AI assistance.
