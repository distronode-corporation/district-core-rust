# Architecture

This is the high-level design of the District AI core for Rust: the crates, how a user's
action becomes a request and comes back as state, and where state lives. What the design
protects, and how, is in [SECURITY-MODEL.md](SECURITY-MODEL.md) and the security model in
[SECURITY.md](SECURITY.md#security-model). The crate documentation of each crate
(`cargo doc --workspace --no-deps --open`) has the detail.

## The crates and how they depend on each other

| crate | depends on (workspace crates only) |
| --- | --- |
| `district-model` | none |
| `district-l10n` | none |
| `district-api` | `district-model`, `district-l10n` |
| `district-auth`, `district-live` | `district-api`, `district-model` |
| `district-core` | `district-api`, `district-auth`, `district-live`, `district-l10n`, `district-model` |
| `district-host` | `district-core`, `district-auth`, `district-model` |
| `district-call` | `district-core`, `district-model` |
| `district-crash` | none |

Dependencies point one way. `district-model` and `district-l10n` are at the bottom and do
no IO. `district-api`, `district-auth` and `district-live` are the clients that talk to the
District AI service. `district-core` is the application state above them, and
`district-host` and `district-call` sit on top of it. `district-crash` depends on none of
them, so an app can report a crash that happens before the core is set up. No crate
depends on a user interface toolkit or on a crate that builds on only one operating system,
which is what lets District AI for Linux and District AI for Windows build on every crate.

| crate | role |
| --- | --- |
| `district-model` | The wire format: serde types for the REST API and the live telemetry envelopes |
| `district-api` | The HTTP client and the endpoint table (reqwest with rustls) |
| `district-auth` | OAuth 2.0 with PKCE through the system browser, token exchange, refresh, sign-out |
| `district-live` | The live telemetry WebSocket client |
| `district-l10n` | Every sentence and label, in English and Canadian French, and the number, money, date and duration formats |
| `district-core` | The application state: `Model`, `Event`, `Effect`, and the `EffectRunner` with the traits an app implements |
| `district-host` | What a desktop app keeps on the machine: the device id, the refresh marker, the settings file, the sleep protocol |
| `district-call` | The call engine: LiveKit behind the `livekit` feature, `UnavailableCallEngine` without it |
| `district-crash` | Opt-in crash reports, sent only with a DSN and the user's consent |

## The loop

The core is shaped so that an app decides nothing. An app is a loop of three parts, and
only the last touches the outside world:

1. **`Model`** (`district-core`) holds all of the state. `Model::update` takes an `Event`
   and returns the `Effect`s to run next. Effects are plain data, such as "load the
   overview of this workspace" or "open this page in the browser".
2. **The app** (GTK 4 on Linux, WinUI 3 on Windows) renders the model and forwards what the
   user does as events.
3. **`EffectRunner`** runs each effect against ten traits (`DistrictApi`, `Auth`,
   `Settings`, `UrlOpener`, `Clock`, `LiveUpdates`, `Notifier`, `Presence`, `CallEngine`,
   `RingSurface`) and turns each result into the next event.

The core implements the traits that talk to the service (`NativeAuth`, `LiveHub`,
`DesktopPresence`, and `DistrictApi` over `district_api::ApiClient`). The app implements the
ones only its system can: the secret store behind `district_auth::SessionStore`, settings
storage, opening a link, notifications, the ring, and the call engine from `district-call`.

Two inputs do not come from an effect: live updates, which the app reads from the receiver
`LiveHub::new` returns and forwards as `Event::Live`, and the call engine's reports, which
it forwards as `Event::Media`. A live update is only a hint: the model reads what it
changed again through the API rather than show what the update carried.

Because the model is pure and the runner works against traits, the tests drive the model
with events and the runner with fakes and a paused clock, with no display, network or
keyring.

## A request, end to end

A user presses something. The app sends the event to `Model::update`, which returns an
effect such as `Effect::LoadWorkspaceBilling`. The runner calls the matching `DistrictApi` method;
`district-api` sends it to the service with the access token as a bearer header and the
workspace named explicitly, follows no redirect, and decodes the answer into a
`district-model` type. A response that does not decode is an error. The runner turns the
result into an event, the model updates its screen state, and the app renders it.

The access token comes from a `TokenSource` (`district-api`), which `district-auth`
implements: it refreshes the token when it is close to expiry, one refresh at a time,
because the service rotates the refresh token and a second presentation of one reads as
theft. A token the service refuses with a 401 is forgotten only if it is still the cached
one, so two refused requests cannot throw away a fresh token. Sign-in itself is a browser round trip: the core
builds the authorize URL, the app opens it, and the browser returns through
`districtai://auth` to the running app, which hands the URI to the model
(`Event::SignInCallback`).

## Where state lives

- **In memory, in the process**: the `Model` (the session, the routes, each screen's
  state, hand-off states and nonces), the access token, the live telemetry credentials,
  and call credentials and passphrases. All of it goes when the process ends.
- **In the app's secret store**: the refresh token, behind `SessionStore`. The crates never
  write it anywhere else.
- **On disk, through `district-host`**: the device id (a random UUID), the refresh marker (a
  SHA-256 fingerprint of a refresh token in flight, never the token), and the settings file
  ("ring on this computer" and the last workspace chosen). On Unix each is readable by its
  owner only.
- **In the app's cache directory, through `district-host`, if the app uses `ReadCacheDir`**:
  saved copies of recent reads, shown for at most seven days when the service cannot be
  reached. One file each, named by the SHA-256 of the request's key, at most 64 kept, and on
  Unix readable by their owner only. An older copy stays on disk until the next save removes
  it or the cache is cleared. Beside them, under `OWNER_KEY`, is the account's user id that
  says whose copies they are: not a read, not counted in the 64, and removed only by a clear.
- **On the service**: everything else.

## External interfaces

Everything the crates exchange with anything outside the app's process, and where each is
defined. An app adds its own (its windows, its desktop integration) on top.

- **The Rust API.** The public items of the nine crates, used by an app by git tag with the
  exact version beside it (README.md, "Using it from an app"). A breaking change to anything
  an app calls or implements takes a new major version; CHANGELOG.md says what counts. The
  traits an app implements (`SessionStore`, `UrlOpener`, `Notifier`, `RingSurface`,
  `CallEngine`, `SleepSource` and the others in `district-core`'s runner) are how the core
  reaches the operating system. There is no C ABI in this repository.
- **The District AI HTTP API** (`district-api`): JSON over HTTPS to the service (and
  `multipart/form-data` for file uploads), at `https://www.distronode.com` unless the app
  sets another base URL. Every call carries a
  bearer token, and every workspace-scoped one an explicit workspace; redirects are never
  followed. The endpoints are the endpoint table, held to the Android app's list
  (CONTRIBUTING.md, "The endpoint table"), and the bodies are the `district-model` types,
  tested against the recorded responses in `contracts/`.
- **Sign-in** (`district-auth`): OAuth 2.0 with PKCE in the system browser, then HTTPS
  `POST`s of its own, with no bearer, to `/api/auth/native/token`, `.../refresh` and
  `.../revoke` to exchange, refresh and revoke the tokens. The browser
  returns to the app on `districtai://auth`, so the app registers the `districtai` URL
  scheme; `districtai://handoff` links from the service open a hand-off. Anything else on
  that scheme is ignored.
- **Live telemetry** (`district-live`): a WebSocket at the address that
  `POST /api/district/telemetry/token` names, offering the `distronode.telemetry.v1`
  subprotocol and the credential as a second one, so it never appears in a URL. The
  crate's documentation has the protocol: the close codes, the server's pings and the
  client's transcript subscriptions. Plain `ws://` is refused unless the address is this
  machine.
- **Calls** (`district-call`, with the `livekit` feature): LiveKit's WebRTC signalling and
  media to the room and credential the API hands out.
- **Crash reports** (`district-crash`): Sentry reports to the DSN the app passes, over
  HTTPS (plain HTTP only to a DSN on this machine), sent only after the user agrees. What a report holds is in README.md, "The crates".
- **Files** (`district-host`): `settings.toml` (TOML preferences) in the app's configuration
  directory, `device-id` (one UUID) in its data directory, `refresh-pending` (a token
  fingerprint) in its state directory, and the saved reads above in its cache directory. The
  app chooses the directories (on Linux, the XDG ones).

## What the crates are tested against

`contracts/` holds the server's recorded responses and its localization facts, three sets
whose source commits `contracts/SOURCE.toml` records and whose bytes `contracts/SHA256SUMS`
pins (`fixtures/`, `desktop/` and `i18n/`), and two snapshots that each record their own
source commit and are not in `SHA256SUMS`: the Android app's endpoint list
(`endpoints.snapshot.json`) and the brand palette (`palette.snapshot.json`).
`district-model` decodes every recorded response with unknown fields refused, except those
its fixture manifest lists as not yet modelled (`NOT_YET_MODELLED`) or excluded by decision
(`EXCLUDED_BY_DECISION`), both in `crates/district-model/tests/contracts/manifest.rs`;
`district-api` holds its endpoint table to the Android app's; and `district-l10n` holds
its formats to the service's own outputs. CONTRIBUTING.md says how each set is refreshed.

## Build and release

One Cargo workspace and one `Cargo.lock`, with no build scripts of its own. The crates are
not published to crates.io: an app depends on them by git tag, with the exact version beside
the tag (README.md). Releases are tags on main, made as CONTRIBUTING.md describes.
