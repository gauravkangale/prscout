# Changelog

## 0.1.1

- Limit TLS 1.2 and 1.3 cipher suites and key-exchange groups to modern choices, rejecting unsupported transport configurations rather than falling back.
- Update curl compatibility documentation and test the exact policy arguments.

No publicly assigned PRScout CVEs were identified in the repository advisory list at preparation time.

## 0.1.0

- Query public GitHub pull requests by username, state, repository and update date, with text or JSON output.
- Validate arguments and result metadata, paginate without counting duplicate results, and surface API/transport errors.
- Require HTTPS with TLS 1.2 or newer; reject unsupported transports, ignore local curl configuration, and keep certificate checks enabled.
- Provide `--version`, contributor and private vulnerability reporting guidance, and automated formatting, test and lint checks.

No publicly assigned PRScout CVEs were identified in the repository's published advisory list at preparation time. This is the first versioned release, not a claim that the software is free of vulnerabilities.
