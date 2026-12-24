# Contributing to PRScout

Open an issue for a bug or enhancement, explaining how to reproduce the behavior and what you expected. Search existing reports before opening a duplicate. Do not include tokens, private repository data, or personal information.

For a change, fork the repository and open a pull request against `main` with a focused explanation. Keep changes scoped, preserve the read-only nature of PRScout, and disclose meaningful AI assistance.

With Rust 1.87 or later and curl installed, run:

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

New functionality and bug fixes should include regression tests. Address CI failures and reviewer feedback before merging. For potential vulnerabilities, do not use a public issue; follow the private reporting process described in `SECURITY.md` once enabled.
