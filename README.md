<picture>
  <source media="(prefers-color-scheme: dark)" srcset=".github/assets/distronode-logo-dark.png">
  <source media="(prefers-color-scheme: light)" srcset=".github/assets/distronode-logo-light.png">
  <img alt="Distronode" src=".github/assets/distronode-logo-light.png" width="220">
</picture>

# District Core for Rust

[![OpenSSF Best Practices](https://www.bestpractices.dev/projects/15876/badge)](https://www.bestpractices.dev/projects/15876)
[![OpenSSF Baseline](https://www.bestpractices.dev/projects/15876/baseline)](https://www.bestpractices.dev/projects/15876)
[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/distronode-corporation/district-core-rust/badge)](https://scorecard.dev/viewer/?uri=github.com/distronode-corporation/district-core-rust)
[![Latest release](https://img.shields.io/github/v/release/distronode-corporation/district-core-rust?label=release)](https://github.com/distronode-corporation/district-core-rust/releases/latest)
[![License: Apache-2.0](https://img.shields.io/github/license/distronode-corporation/district-core-rust)](LICENSE)
[![CI](https://github.com/distronode-corporation/district-core-rust/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/distronode-corporation/district-core-rust/actions/workflows/ci.yml)

The shared Rust core of the desktop apps for District AI, the AI voice receptionist from
[Distronode](https://distronode.com): the data types, the HTTP client, sign-in, live updates,
the application state and the call engine, with no user interface toolkit in any of it.

![cargo test and the coverage gate in CI: the sign-in tests of district-api passing, and every crate at 100% line coverage](.github/assets/cargo-test-ci.png)

<sub>An excerpt of the `rust` job's log in
[CI run 44094053252](https://github.com/distronode-corporation/district-core-rust/actions/runs/44094053252)
(commit `1b872bf`, 2026-11-17), rendered as a terminal: one of the workspace's test binaries, the
`tests/auth.rs` of `district-api`, and the coverage gate's table.</sub>

**Quick start:** add a crate to your `Cargo.toml` by git tag, with the exact version beside it
(a first program is in [Quick start](#quick-start) below):

```toml
[dependencies.district-core]
git = "https://github.com/distronode-corporation/district-core-rust"
tag = "v14.0.1"
version = "=14.0.1"
```

> **Status: 14.0.1 is the current release**
> ([14.0.1](https://github.com/distronode-corporation/district-core-rust/releases/latest)).
> District AI for Linux 3.5.0 and District AI for Windows 3.5.0 are built on 13.0.0.
> The core was extracted from District AI for Linux 2.1.0 with its history.

**Links:** [Distronode](https://distronode.com) ·
[project page](https://www.distronode.com/open-source/district-core-rust) ·
[Distronode on GitHub](https://github.com/distronode-corporation) ·
[CHANGELOG](CHANGELOG.md) · [ROADMAP](ROADMAP.md) ·
[GitLab mirror](https://gitlab.com/distronode-corporation/district-core-rust) (read only;
issues and pull requests live on GitHub)

## Who uses it

Two apps build on these crates, and each pins them by tag:

- [District AI for Linux](https://github.com/distronode-corporation/district-linux),
  a GTK 4 and libadwaita app.
- [District AI for Windows](https://github.com/distronode-corporation/district-windows),
  a WinUI 3 app that reaches the core through a UniFFI layer of its own.

The District AI service the crates talk to is not open source; signing in needs a
District AI account. Without one you can still build the crates and run every test.

**Without an account with us.** Today the District AI apps need a District AI account to
sign in. We want them to work without an account with us too. We have not worked out
what that looks like or whether it can work, and the answer depends on what people would
use them with, so we are asking before we build anything:
[tell us what you would connect them to](https://github.com/distronode-corporation/.github/discussions/1).

The core is shaped so that an app decides nothing. `Model::update` takes an
`Event` and returns the `Effect`s to run next, plain data; an `EffectRunner` runs
each effect against ten traits (the API, sign-in, settings, opening a link, the
clock, live updates, notifications, presence, the call engine and the ring) and
turns its result into the next event. The app renders the model, forwards what
the user does as events, and implements the few traits only its system can (the
secret store, notifications, the ring, opening a link). The crate documentation
of `district-core` has the whole shape.

## The crates

| Crate | What it holds |
| --- | --- |
| `district-model` | Serde data types for the District AI API, mirroring the Android app's core model, and the live telemetry envelopes. `Platform` and `ClientIdentity` name the app on the wire. No IO. |
| `district-api` | The HTTP client and the endpoint table. A bearer token on every call and an explicit workspace on every workspace-scoped one, no cookie store, redirects never followed, rustls. |
| `district-auth` | Sign-in with OAuth 2.0 and PKCE through the system browser, the token exchange, single-flight refresh-token rotation, sign-out. |
| `district-live` | The live telemetry WebSocket client. |
| `district-core` | App state with no user interface toolkit and no IO of its own: the session, routes, role capabilities, a model per screen, and the effect runner with the traits an app implements. |
| `district-host` | What a desktop app keeps on the machine and how it hears the machine sleep, on any operating system: the device id, the refresh marker, the settings file and the sleep protocol. |
| `district-l10n` | Every sentence and label the crates write, in English and Canadian French: the catalogs in `catalog/`, the code generated from them, the labels of the values the service stores, and the date, number, money and duration formats, held to the service's own outputs in `contracts/i18n/`. The app chooses the language (`CoreConfig::locale`). |
| `district-crash` | Opt-in crash reports, sent only once the app passes a DSN and the user's consent. A report holds a panic or an error the app captures, its stack, the operating system and Rust version, the release, and the debug images of the app's own executable and library (ids, address, size, architecture) so a stripped build can be symbolicated; no other loaded library, no machine name, user or address, and every home directory path with the user's name replaced. Its own crate, so an app that does not offer crash reports builds no Sentry code. |
| `district-call` | The call engine: `LiveKitCallEngine` behind the optional `livekit` feature (it links libwebrtc), and `UnavailableCallEngine` without it, which joins nothing and says so. |

`contracts/` holds what the crates are tested against: the District AI server's
recorded responses (vendored and sanitised), the Android app's endpoint list and
the brand colours from the design tokens. CONTRIBUTING.md says where each comes
from.

## Using it from an app

None of the crates is published to crates.io. An app depends on them by git tag,
with the exact version beside the tag so that Cargo refuses a tag that does not
hold that version:

```toml
[workspace.dependencies]
district-model = { git = "https://github.com/distronode-corporation/district-core-rust", tag = "v14.0.1", version = "=14.0.1" }
district-core = { git = "https://github.com/distronode-corporation/district-core-rust", tag = "v14.0.1", version = "=14.0.1" }
```

and so on for each crate it uses, all at the same tag. Cargo.lock then records
the commit the tag named, and `--locked` holds the build to it. A breaking change
to anything an app calls or implements takes a new major version (CHANGELOG.md
says what counts).

`log` is a dependency for its `max_level_warn` feature only, which compiles every
log line below warn out of the whole build, the app's own crates included; see
[SECURITY.md](SECURITY.md#logging) for why.

## Verify a release

From 14.0.0 on, every release tag is an annotated tag signed with
[gitsign](https://github.com/sigstore/gitsign): keyless Sigstore signing by the
repository's Release workflow, under its GitHub OIDC identity, with the signature
recorded in Sigstore's public transparency log. There is no long-lived signing key to
publish or to lose. Tags up to and including v13.0.0 were made before this and are not
signed.

With gitsign installed (`brew install gitsign`, `go install github.com/sigstore/gitsign@latest`,
or a binary from its releases page), in a clone with the tags fetched:

```
gitsign verify-tag vX.Y.Z \
  --certificate-identity https://github.com/distronode-corporation/district-core-rust/.github/workflows/release.yml@refs/heads/main \
  --certificate-oidc-issuer https://token.actions.githubusercontent.com
```

It succeeds only when the tag's signature is valid, is in the transparency log, and was
made by that workflow file running on main of this repository. `git verify-tag` works
too, with gitsign as git's signing program
(`git -c gpg.format=x509 -c gpg.x509.program=gitsign verify-tag vX.Y.Z`), but it checks
the signature without checking whose it is; use `gitsign verify-tag` for that.

An app's `Cargo.lock` records the commit the tag named when it was added, and the
release tags are protected against moves and deletion, so a verified tag is also what
`--locked` builds.

## Build and test

Requirements: Rust 1.92 or newer (via [rustup](https://rustup.rs); the repository
pins the stable channel) and a C compiler and linker for the TLS library
(`build-essential` on Debian and Ubuntu, the Visual Studio Build Tools on
Windows). No OpenSSL is needed: HTTPS is rustls. No user interface toolkit, no
display and no network are needed to run the tests.

```
git clone https://github.com/distronode-corporation/district-core-rust
cd district-core-rust
cargo test --workspace --locked
```

On Windows, set `AWS_LC_SYS_PREBUILT_NASM=1` first, so the TLS library uses its
prebuilt assembly rather than looking for NASM;
[CONTRIBUTING.md](CONTRIBUTING.md#windows) has the details. Building the call
engine (`--features district-call/livekit`) links libwebrtc and needs more;
[CONTRIBUTING.md](CONTRIBUTING.md#building-with-calls) has the steps.

## Quick start

With Rust 1.92 or newer and a C compiler (see Build and test above), clone the repository
and run the smallest use of the core, which picks the language from the user's preferred
languages and formats a price and a call's length the way the service does:

```
git clone https://github.com/distronode-corporation/district-core-rust
cd district-core-rust
cargo run -p district-l10n --example quick_start --locked
```

It prints `en: CA$49.00, 2m 5s`, then the same in Canadian French. From an app, the
crates are git dependencies (Using it from an app, above), and the crate documentation
(`cargo doc --workspace --no-deps --open`) starts at `district-core`'s shape: events in,
effects out.

## Uninstall

Nothing here installs anything on the machine: the crates are compiled into the app that
uses them. To stop using them, remove their lines from the app's `Cargo.toml`; the next
`cargo build` drops them from `Cargo.lock`. Cargo keeps its copy of a git dependency under
`~/.cargo/git/` (`%USERPROFILE%\.cargo\git\` on Windows), which `cargo clean` in the app
does not touch; delete the `district-core-rust-*` directories there to reclaim the space.
For a clone, delete the directory. The coverage tool from CONTRIBUTING.md, if you installed
it, goes with `cargo uninstall cargo-llvm-cov`. What an app built on the crates keeps on the
machine (its settings, its device id, the refresh token in the secret store) is that app's
to remove; its README says how.

## Architecture and security model

- [ARCHITECTURE.md](ARCHITECTURE.md): the crates, the event and effect loop, a request end
  to end, and where state lives.
- [SECURITY-MODEL.md](SECURITY-MODEL.md): the threat model, trust boundaries, the secure
  design principles applied, and the common weaknesses countered, with the tests that hold
  each.

## Contributing, security and conduct

- [CONTRIBUTING.md](CONTRIBUTING.md): the layout, the local checks CI runs, the
  coverage floors, and the commit message rule.
- [SECURITY.md](SECURITY.md): report vulnerabilities privately through
  [GitHub's private vulnerability reporting](https://github.com/distronode-corporation/district-core-rust/security/advisories/new),
  not in a public issue. It also describes what these crates guarantee about
  sign-in, tokens, requests and logging.
- [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md): everyone taking part is expected to
  follow it.
- [SUPPORT.md](.github/SUPPORT.md): where questions, bugs and product support go.
- [GOVERNANCE.md](https://github.com/distronode-corporation/.github/blob/main/GOVERNANCE.md):
  who maintains the project, how a change is accepted, and how a vulnerability is handled.

## License and trademarks

Apache License 2.0. See [LICENSE](LICENSE) and [NOTICE](NOTICE). Third-party
dependencies keep their own licences.

District AI, Distronode and the District AI and Distronode logos are trademarks
of Distronode Corporation. They are not licensed under the Apache License 2.0.

This project is not affiliated with or endorsed by LiveKit.
