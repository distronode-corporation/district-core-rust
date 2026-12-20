# Review instructions

Failure in district-core-rust means the shared core leaks an access or refresh token, or returns another person's data, in the Linux or the Windows app. That's always Important. These are examples, not the whole list.

- A claim about behavior needs a file and a line as evidence.
- If a bug is part of a pattern, say so, so every case gets fixed.
- When token refresh (`crates/district-auth/src/coordinator.rs`) or the HTTP client (`crates/district-api/src/client.rs`) changes, check that the refresh is single-flight and errors never carry a token.
- Read SECURITY.md and SECURITY-MODEL.md before judging anything security-shaped; they state what this repo protects.
- Skip lockfiles (but flag a new package, a changed source or integrity, or an install script in one), generated code (the l10n tables in `crates/district-l10n/src/generated/`), and findings that only repeat what a CI check already reports.
- Style and naming are a Nit. Report five of those at most.
