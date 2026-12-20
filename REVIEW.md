# Review instructions

Failure in district-core-rust means the shared core leaks an access or refresh token, or returns another person's data, in both the Linux and Windows apps at once. That's always Important.

- A claim about behavior needs a file and a line as evidence.
- If a bug is part of a pattern, say so, so every case gets fixed.
- When token refresh (`crates/district-auth/src/coordinator.rs`) or the HTTP client (`crates/district-api/src/client.rs`) changes, check that the refresh is single-flight and errors never carry a token.
- Read SECURITY.md before judging anything security-shaped; it states what this repo protects.
- Skip lockfiles, generated code (the l10n tables in `crates/district-l10n/src/generated/`), and anything CI already checks.
- Style and naming are a Nit. Report five of those at most.
