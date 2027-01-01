# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this
project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

`scripts/check-version.py` holds the newest released section's heading to the version in
`Cargo.toml`, and README.md and SECURITY.md to that release, so a release is one edit to
each: rename `[Unreleased]` to the version and date, bump `[workspace.package] version`
to match, and name the new version wherever README.md and SECURITY.md name the current
release. See "Releases" in CONTRIBUTING.md.

What counts as a breaking change here is a change to anything an app that pins these
crates calls or implements: a public type, function or trait, an `Event` or `Effect`
variant, or a field of one. Those take a new major version.

## [Unreleased]

### Added

- 36 error messages of the service, in English and French: 25 for hosted mail (mailboxes,
  drafts, files, recipients and sending, and a domain that hosted mail already uses), four for
  a carrier registration (already submitted, not confirmed yet, filed but not updated here, and
  one the connected carrier account has no records of), two for a message that is still being
  sent or may have been sent already, and one each for a campaign's daily limit of calls, a
  phone that cannot be called with a code, and a phone PIN, a Linear connection or a District
  Assurance configuration that somebody else changed meanwhile. Until now these codes read as
  the general message.
- A label for a workflow email that was not sent because the do-not-contact list could not be
  checked.

### Changed

- Three error messages say what to do next: when no usable provider or phone number is there,
  when no account or number can send the message, and when the code for a phone is wrong (the
  code can come by call too, so the message no longer names a text).
- A workflow step that was not sent because of the do-not-contact list says so in a full
  sentence (it said "DNC").

## [14.1.0] - 2026-12-26

A minor release: additions an app may read, and nothing an app calls or implements
changes.

### Added

- `EffectRunner::showing_saved_since()`, for the offline banner in an app that moved its
  `ApiClient` into the runner and so cannot ask the client (#145). It answers what
  `ApiClient::showing_saved_since` would: when the oldest saved copy that answered a read was
  saved, in Unix epoch milliseconds, or `None` when no saved copy is in use. Like the
  client's, it is whether the app is offline now: any answer from the service clears it,
  even while a screen still holds data a saved copy filled. A read's answer is in it before
  the runner returns that read's event, so the app reads it again after feeding each event
  to the model, and the banner follows the latest answer. It comes from the new `DistrictApi::showing_saved_since`,
  a default method that answers `None`, so an existing implementation still builds;
  `ApiClient`'s implementation forwards its own. An accessor rather than an `Event`, because
  a new `Event` variant is a breaking change (see above).
- `BookingsSection::action_refused`: "This booking is already over." when Cancel, Reschedule
  or Reassign is pressed on a booking that ended after the list was drawn (#170). The press
  was refused without a word. It goes with the next thing done on the list; an app has to
  show it. A field, but not a breaking one: the struct has private fields, so no app can
  build it or match all of it.
- `SignedIn::live_calls()`: the calls in progress, also those that ring and those further down
  than the call log has been read. An app that filtered the log's rows for them missed a live call behind a page of
  newer ones, and went on listing one that ended there. While the calls show, the pages under the
  newest one are read for it, up to the first older than a call in progress can be, ten at most.
- `SignedIn::number_holds()` and `SignedIn::can_confirm_number_write()`: which numbers and
  filings are held back because a write whose answer was lost may have happened. An app
  offers a control when its write is not on its way and what it is about is not held back.
  What is held back is refused whatever an app offers.
- `caller_label()`: who a call is with, as its title, in the app's language. A caller without a
  number is "Unknown" rather than the service's stand-in for one or the carrier's word for a
  withheld one, such as "anonymous". `call_from()`: the number a call came from, `None` for such
  a caller.

### Security

- `district-crash` no longer follows a redirect when it sends a report. Its reqwest client
  followed up to ten, to any host and from `https` to `http`, so a report could reach an
  address other than the DSN's. Each report now goes to the DSN's own address, through
  Sentry's reqwest transport on a client with redirects turned off.

### Changed

- Dependabot no longer ignores `livekit` 0.11 and 0.12, now that the workspace is on 0.13 (#126).
- `district-host`'s `files.rs` has every code region covered, not only every line: one test
  binary now takes both the error arm and the success path of the file write and the
  directory flush (#120).
- Code scanning moves from GitHub's default setup to `.github/workflows/codeql.yml`, with
  the same languages (actions, Python and Rust) and the same `security-extended` queries.
  Default setup does not analyse a pull request from a fork, so the code scanning rule on
  `main` held every such pull request; the workflow analyses them like any other.

### Fixed

- Desk: a reply or a ticket sent again after its answer was lost no longer lands twice. It
  goes with the key it had, so the service sees the repeat; it had a new key at every press.
  The same words sent again after a confirmed success get a new key, and so do those written
  again more than ten minutes after they left the box: they are taken for another reply. When the
  answer to a reply is lost the ticket is read again before anything else is sent, and a reply
  that is in it is taken as sent.
- Desk: the queue's row follows its ticket whenever the ticket is read, not only after a change
  made here.
- Contact: removing the phone number or the email address removes it. The emptied field was left
  out of the change, which the service reads as "keep it", so the old value came back after Save.
  An edit now sends only what was changed, so it no longer writes older values over newer ones.
- Contact: "Run research" is not offered again after a run was queued and reading the contact
  back failed. One more press started, and billed, a second run.
- Contact: "Clear research" is offered only when there is research to clear. A contact that has
  only tags, an internal id, or what a carrier says about the caller was offered it too.
- Contacts: a next page asked for while the list is read again is dropped when the new list
  lands. It was added after the first page of the new list, leaving out the contacts between
  them (#160).
- New message: opening the form again while its message is on its way does nothing. It put an
  empty form in place of the one being sent, and cancelling that one made a refused send
  panic (#161).
- Booking pages, Working hours: a save of the week finishes after its editor is closed, or
  its screen is left. It stopped at the step under way, so a week could be left half
  changed with the old hours still showing. An editor opened again during the save waits
  for it, and no longer says that the hours were saved after the first step (#162).
  Switching workspace or signing out still ends a save where it is.
- Booking pages, Working hours: an older read of the date overrides no longer replaces the
  newer list the overrides' editor has read.
- Phone numbers: the A2P 10DLC and the toll-free form are emptied once the carrier has taken
  the filing. They stayed filled and ready, so one more press sent the same filing again.
  A form edited while its filing was on its way is kept.
- Phone numbers: when the answer to a release, a filing or another one-time action is lost,
  only that number or filing is held back, not every number. A reload reads the current state
  again and gives the action back; where no list shows the result, and for a filing that still
  reads as a draft, it stays held while the workspace is open. A number gone from the list
  reads as released. A released number offers nothing while the numbers are read again.

### Tests

- `scripts/sync-endpoints.py` has a `--self-test` that proves its Kotlin parsing
  helpers on in-memory snippets and reads no Android checkout, and CI runs it in
  the `repo` job (#148), by @dantebo3010 in #164.
- The `district-crash` test of a report under way when reporting is turned off sends one
  report first, so the report it measures does not also load the debug symbols, which on
  Windows may take longer than the close waits (#157).

### New Contributors

- @dantebo3010 made their first contribution in #164

## [14.0.1] - 2026-12-11

livekit 0.13.0 on the audio-only libwebrtc `a6e4448`, serde_json 1.0.157 for two
advisories, and four fixes, with no change to anything an app calls or implements. An app
that builds the call engine (`district-call`'s `livekit` feature) moves to the
`libwebrtc-a6e4448-audio-1` archive from this release on, by pointing `LK_CUSTOM_WEBRTC` at
what `scripts/fetch-libwebrtc.sh` unpacks; without it, the LiveKit SDK's build downloads
LiveKit's own prebuilt library, which is not that archive (CONTRIBUTING.md, "Building with calls").

### Security

- serde_json 1.0.157, which fixes RUSTSEC-2026-0649 (a `RawValue` deserialized from a map skipped
  JSON validation) and RUSTSEC-2026-0650 (parsing a `Value` from untrusted input could overflow
  the stack). The workspace now requires serde_json 1.0.157 or later, so an app that builds
  against these crates gets the fix too.

### Changed

- `livekit` 0.13.0 (was 0.10.1), with `livekit-protocol` 0.11.0, `livekit-signaling` 0.4.1
  and the `libwebrtc` crate 0.5.0, built against the audio-only libwebrtc `a6e4448` release
  (`libwebrtc-a6e4448-audio-1`) through `webrtc-sys-build` 0.3.22, whose `WEBRTC_TAG` is
  `webrtc-a6e4448`. `scripts/fetch-libwebrtc.sh` and NOTICE name that release and its
  SHA-256. Nothing an app calls changes, and the engine needed no change: the SDK's breaking
  changes since 0.10 are in protocol types and APIs it does not use.
- `voice.yml` takes `libwebrtc_run` by hand: a District AI for Linux run whose artifact holds
  the pinned archive, to prove a new pin before its release is published.

### Fixed

- A refresh that fails (the workspace list, or the overview, including one for another
  workspace) leaves a screen the member's role no longer allows, as a read overview
  that narrows the role already did, instead of leaving it open with every control
  ignored (#125).
- The Release workflow signs the tag in gitsign's offline Rekor mode, so the signature
  carries its transparency log entry and `gitsign verify-tag` checks it without a Rekor
  search. The first run, for v14.0.0, signed the tag and then could not find the entry
  by search, so it pushed nothing.
- Scheduling team: closing the archive dialog, or opening another, forgets the
  upcoming-bookings count it still awaited, so a late answer no longer fills another
  host's dialog or clears the block a newer count set (#124).
- Scheduling team: an archive's answer lands only on the archive dialog for the same
  account. Before, closing the dialog while the archive was in flight and opening
  another host's showed the first archive's "closed" (or its refusal) on the second
  host's dialog. An archive that went through still reads the team list again,
  whatever dialog is open (#129).

## [14.0.0] - 2026-11-22

The setup wizard in the app: the service's routes for it, and the six steps' state. A
major version because `Event`, `Effect`, `Endpoint` and `Route` gain variants,
`SignedIn` gains a field, `DistrictApi` gains six methods, and the overview's "Finish
setting up" card opens the wizard instead of the web page.

### Upgrading from 13.0.x

- A `match` with no wildcard arm on `Event`, `Effect`, `Endpoint` or `Route` stops
  compiling: handle the new variants below. An app that runs effects with
  `EffectRunner` over `ApiClient` needs no code for the new effects.
- A type that implements `DistrictApi` itself (a test fake) adds `save_setup`,
  `look_up_website`, `place_test_call`, `forwarding_check`, `start_forwarding_check` and
  `connections`.
- `Event::OpenFinishSetup` now navigates to `Route::Setup` and no longer asks for
  `Effect::OpenUrl`; the app draws the wizard from `SignedIn::setup`. The card's copy
  changes with it: "Finish setting up", "A few setup steps for this workspace are still
  open." and "Open setup", in English and French. `SETUP_WEB_PATH` stays, as the page
  where a number is bought.

### Added

- The setup wizard (`Route::Setup`, `SetupWizard` in `SignedIn::setup`, `SetupEvent`
  inside `Event::Setup`): the web's six steps in the web's order, for the workspace's
  owner. The business (its name, place and language, with a draft read from its website),
  the number, the receptionist, what callers should know, how calls are answered, and
  going live with a test call and a forwarding check. Every step saves as it goes and
  opens where the service says the owner left off, on any device. Buying a number, the
  plan, a calendar sign-in, the email identity and the transfer number open the web page
  (`SetupHandOff`), and the wizard reads its state again when the app comes back
  (`SetupEvent::HandOffReturned`). A member who is not the owner is told so, never shown
  a failure. Its strings are in `district_l10n::setup_strings`, with reviewed fr-CA.

- `DistrictApi` (`ApiClient`) gains the setup wizard's calls, the workspace owner's alone:
  `save_setup` (`PATCH /api/district/setup`: step states inside `setupProgress`, and
  business facts sections, each replacing the stored one whole, `null` clearing it),
  `look_up_website` (`POST setup/lookup`, a draft that writes nothing; an unreadable page is
  a 422 `website_unreadable`), `place_test_call` (`POST setup/test-call`),
  `forwarding_check` and `start_forwarding_check` (`GET` and `POST
  setup/forwarding-check`), and `connections` (`GET /api/district/connections`, for every
  member). None of the writes is ever repeated: the test call and the forwarding check each
  place a real call.
- `district-model` gains their types: `SetupStep`, `SetupStepState` and
  `SetupSteps::state`, `SetupLookupResponse` (with `SetupLookupDraft`, `SetupDraftService`,
  `SetupDraftFaq`, `SetupLookupSource`) and `SetupLookupRefusal`, `SetupTestCallResponse`,
  `ForwardingCheckMode`, `ForwardingCheckResponse` and `ForwardingCheck`, and
  `ConnectionsResponse` (with `WorkspaceConnection` and `CalendarResolution`). The same
  shapes as district-core-swift 8.5.0's.
- Eight vendored fixtures are decoded, and leave the manifest's excluded-by-decision list:
  the facts save, the website lookup and its refusal, the test call, the forwarding check
  and its start, and both connections reads.
- ARCHITECTURE.md (the crates, the event and effect loop, a request end to end, and where
  state lives) and SECURITY-MODEL.md (threat model, trust boundaries, secure design
  principles and the weaknesses countered, each with its test).
- A quick start in README.md, run by a new `district-l10n` example (`quick_start`), and
  uninstall steps. CONTRIBUTING.md names the style the code is held to and says that new
  functionality comes with tests and a bug fix with a test that fails without it.
- Signed release tags. `.github/workflows/release.yml`, run by hand from main, checks the
  version and the French sign-off, then creates the annotated `vX.Y.Z` tag signed with
  gitsign (keyless Sigstore, under the workflow's OIDC identity) and pushes it. README.md,
  "Verify a release", has the command to check a tag. Tags up to v13.0.0 stay unsigned.
- CI checks that the build is repeatable: the `repeatable` job builds the workspace's
  crates twice from the same commit and compares the libraries byte for byte.
- Works offline, read-only (the iOS app's "Works offline, read-only"). `ApiClient::with_saved_reads`
  keeps the last answer of the five reads the first screens make (the workspace list, the
  overview, the inbox's conversations, the calls and the contacts) in a `ReadCache`, and
  answers from it when the service cannot be reached: `ApiError::Offline`, or no token because
  the refresh could not leave the machine. A request always goes to the network first, an
  answer from the service (a 4xx or 5xx) is never covered over, and no write is ever kept. A
  copy older than 7 days is not shown, a body over 2 MB is not kept, and the language is part
  of the key. `ApiClient::showing_saved_since` says when the oldest copy on screen was saved,
  for the app's "Offline. Showing what was saved at..." banner and for offering no write while
  it is set. The client forgets every copy when the service ends the session, and the runner
  calls the new `DistrictApi::clear_saved_reads` on every sign-out (a default method that does
  nothing, so an existing implementation still builds). `MemoryReadCache` keeps them in
  memory; `district_host::ReadCacheDir` keeps them as files in the app's cache directory, its
  owner's alone, named by the SHA-256 of the request, and at most 64 of them.
- The saved reads belong to one account. `ApiClient::own_saved_reads(user_id)` names it (the
  runner does, after every restore and every sign-in, through the new defaulted
  `DistrictApi::saved_reads_step` and `SavedReadsStep`); every key holds it, another account's
  copies are forgotten, and with no owner named nothing is kept or shown. The owner is kept in
  the cache, so a launch offline still shows its own account's copies. A restore that finds the
  session over (or unreadable) and every completed sign-in also forget them.
- The banner's two sentences, `session_offline_saved_today` ("Offline. Showing what was
  saved at {time}") and `session_offline_saved_earlier` ("... on {stamp}"), in English and
  French, the iOS app's reviewed wording.
- `contracts/i18n/api-errors.json` in line with the website, byte for byte: 27 new error
  codes (the Microsoft Marketplace and Microsoft landing codes, `checkout_marketplace_billed`,
  the contact email codes `email_changed`, `email_unconfirmed` and `no_email`, the region
  codes `number_bridge_ca_workspaces_only` and `number_bridge_eu_workspaces_only`, and
  `registration_on_own_account` and `tfv_filed_by_distronode`), generated into
  `catalog/api_errors.toml` and `api_error_table.rs` with the website's English and French.

### Changed

- `member_phone_business_number` in English and French, as the website now words it: the
  number "cannot be your verified mobile" (was "cannot receive alerts").

### Fixed

- Six wire labels with no label of their own wrote an initialism in sentence case: "Mms",
  "Sms", "Ok", "Dnc", "Http {status}" and "Missing webhook url" now read "MMS", "SMS", "OK",
  "DNC", "HTTP {status}" and "Missing webhook URL", as in district-core-swift. English only;
  the French is unchanged.

### Tests

- The Android endpoint snapshot is read again, from Android main (f63dfb5). The Android
  app now has two-step verification, the fresh re-authentication, deleting the account and
  HQ by voice, so those twelve endpoints leave `DESKTOP_ONLY`. The setup wizard's seven
  routes are in the table as the Android app calls them. The Android app's HQ voice settings
  (`GET` and `PUT /api/district/hq/voice-settings`) are named in `EXCLUDED` until the desktop
  apps have a voice settings screen.
- The number and carrier account cases in the typed client tests answer with the service's
  recorded responses in `contracts/fixtures/`, which have existed since they were written;
  their comment said the service recorded none.

## [13.0.0] - 2026-11-15

Two-step verification and deleting the account, in the app, each behind a fresh
re-authentication: the service's routes for both, the browser leg of the
re-authentication, and the screens' state. A major version because `Event`, `Effect`,
`Endpoint`, `Route`, `SignOutScope` and `SignedIn` gain variants and fields,
`DistrictApi` gains six methods, and `Event::DeleteAccount` is gone. The date is the pull
request's; it changes if the tag lands another day.

### Upgrading from 12.0.x

- `Event::DeleteAccount`, which opened the web page, is gone: the account screen's
  deletion row navigates to `Route::DeleteAccount`. `ACCOUNT_DELETION_PATH` stays, as the
  data-deletion address the store listings name.
- A `match` with no wildcard arm on `Event`, `Effect`, `Endpoint`, `Route` or
  `SignOutScope` stops compiling: handle the new variants below. An app that runs effects
  with `EffectRunner` over `ApiClient` needs no code for the new effects.
- A type that implements `DistrictApi` itself (a test fake) adds `mfa_status`,
  `mfa_enroll`, `mfa_confirm`, `mfa_disable`, `reauthenticate` and `delete_account`.
- A `districtai://auth` link that arrives while signed in now goes to the
  re-authentication under way; forward it with `Event::from_link` as before.

### Added

- Two-step verification (`Route::TwoStep`, `TwoStepScreen`, `TwoStepEvent`): whether it is
  on, since when and how many recovery codes are left; turning it on (a fresh
  re-authentication, then the new secret as a QR code and a key, the authenticator's
  first code, and the recovery codes shown once); and turning it off. A confirm or a
  turn-off whose answer is lost says it cannot tell and reads the status again. An account
  with no password turns it off after a provider sign-in. There is no route that makes
  new recovery codes; the screen says to turn it off and on again for them.
- Deleting the account in the app (`Route::DeleteAccount`, `DeleteAccountScreen`,
  `DeleteAccountEvent`): what is deleted and kept, a fresh re-authentication, then the
  typed email address. A refusal says whether anything was deleted. After the deletion
  the session ends as `SignOutScope::AccountDeleted`, whose headline says the account was
  deleted, and whether a vendor is still erasing support data.
- The fresh re-authentication shared by both (`ReauthStep`, `ReauthProof`): a fresh sign-in
  at Google, Microsoft or Apple in the browser, or the password with the authenticator or
  recovery code once the service asks for it. A link with another attempt's `state` is
  refused and the attempt keeps waiting for its own. In district-auth, `ReauthAttempt` opens
  `REAUTH_PATH` with a PKCE challenge, a `state`, the action and the SHA-256 of the
  installation id (never the id), and takes the code back only with its own `state`;
  `ReauthProvider` names the three providers.
- district-api: `mfa_status`, `mfa_enroll`, `mfa_confirm`, `mfa_disable`,
  `native_reauth_sso`, `native_reauth_password` and `delete_account`, with their
  `Endpoint`s (all desktop-only: the Android app has neither feature). A 401 whose code is
  `MFA_REQUIRED` is the service asking for the second factor, not refusing the session:
  the client keeps the token, does not repeat the request, and answers it as an
  `ApiError::Envelope` with status 401 (`CODE_MFA_REQUIRED`).
- district-model: `MfaStatus`, `MfaEnrollment`, `MfaConfirmation`, `MfaDisableResponse`,
  `NativeReauthResponse`, `AccountDeleteResponse`, `ReauthAction` and `Credential`, held
  to the server's six fixtures, which move from excluded to implemented. The secret, the
  recovery codes and every `Credential` are redacted in `Debug`.
- The screens' words in English and Canadian French (`two_step.*`, `delete_account.*`,
  `reauth.*`, `account.two_step_caption`), the iOS app's reviewed words, with two adapted
  for a desktop (click for tap, « paramètres » for « réglages »).

### Changed

- `account.delete_account_caption` says the person confirms it is them first, rather than
  that a page opens in the browser.

## [12.0.0] - 2026-11-08

A timeline message says which of its attachments are files, and the fixtures move to the
server's e7ec6d31 (eleven new files, the two timeline fixtures changed). A major version
because `TimelineEvent` gains a field.

### Upgrading from 11.0.x

- A `TimelineEvent { .. }` literal that names every field stops compiling: add
  `attachments` or end it with `..TimelineEvent::default()`.

### Added

- `TimelineEvent::attachments` (`TimelineAttachment`: `url`, `mime_type`, `file_name`), one
  entry per `media_urls` URL in the same order, and `TimelineEvent::file_attachment_for`,
  which answers the attachment behind a URL only when it is not an image. An app shows that
  one as a named file rather than fetching it as a thumbnail; a URL with no entry, or an
  entry with no type, is still an image.
- The call-handling read and its save's echo are decoded against their fixtures
  (`CallHandlingResponse`).

### Changed

- `contracts/fixtures/`: the call handling, email identity, two-factor status, sending
  domain, settings calendar disconnect and agent picture library fixtures. All but the call
  handling pair are excluded by decision: this client has no screen for them, and the
  two-factor status joins the native account security group.

## [11.0.0] - 2026-11-08

The HQ voice session tells the service when it ends: the end and discard routes, and the
core's session calling them once, however it ends. A major version because `Endpoint`
gains `HqVoiceEnd` and `HqVoiceDiscard`, `Effect` gains `EndHqVoice` and `DiscardHqVoice`,
and `DistrictApi` gains `hq_voice_end` and `hq_voice_discard`. The fixtures move to the
server's 27559927 (two new files, nothing else changed).

### Upgrading from 10.0.x

- A `match` with no wildcard arm on `Endpoint` or `Effect` stops compiling: handle
  `Endpoint::{HqVoiceEnd, HqVoiceDiscard}` and `Effect::{EndHqVoice, DiscardHqVoice}`. An
  app that runs effects with `EffectRunner` over `ApiClient` needs no code for the two
  effects.
- An app that implements `DistrictApi` itself (a test double, usually) implements
  `hq_voice_end` and `hq_voice_discard`.

### Added

- `ApiClient::hq_voice_end` (`POST /api/district/hq/voice-end`, `HqVoiceEndResponse`): ends a
  running HQ voice session by its credential's `session_id`, so only the minutes used are
  counted, and the service ends its room.
- `ApiClient::hq_voice_discard` (`POST /api/district/hq/voice-discard`,
  `HqVoiceDiscardResponse`): gives back a session that never started.
- Both are desktop-only endpoints (the Android app has no voice mode).
- The core's HQ voice session now tells the service when it ends, once per session, by
  the new `Effect::EndHqVoice` and `Effect::DiscardHqVoice` (each carrying the workspace
  the session was opened in and an `HqVoiceSessionId`, whose `Debug` never prints the
  id). A session whose room was joined is ended, however it ended here: Stop, a workspace
  switch, sign-out, sleep or quit, the time limit, the agent gone, or the room lost. One
  whose room was never joined (a stop or a failure during the join, a credential without
  a passphrase, or a credential that lands after Stop) is given back. A session can be
  given back only within the service's window after it was minted, so the runner follows
  a discard that is declined (`discarded: false`), refused or unanswered with exactly one
  end. Both are best effort: the room is left and the microphone stops first, nothing
  waits on them, each request has `HQ_VOICE_RELEASE_TIMEOUT` (10 s) to answer, and a
  failure is written to standard error and not tried again.
- `DistrictApi::hq_voice_end` and `DistrictApi::hq_voice_discard`, which `ApiClient`
  implements. An app that runs effects with `EffectRunner` over `ApiClient` needs no code
  for them; one that implements `DistrictApi` itself, or matches `Effect` without a
  wildcard, does.

### Changed

- Contracts: the fixtures move to the server's 27559927 (two new files,
  `district-hq-voice-end.json` and `district-hq-voice-discard.json`, both decoded; nothing
  else changed). `contracts/desktop/` and `contracts/i18n/` stay where they were.

## [10.0.0] - 2026-11-07

A number's regulatory registration, the Android app's Registrations tab, and the whole of
the HQ voice credential, with push-to-talk. A major version because `Endpoint`,
`NumberCall`, `NumberAnswer`, `NumberAdminEvent`, `NumberConfirmation`, `MarketplaceTab` and
`WireCategory` each gain variants an app matches on, and `NumberAdmin` and
`HqVoiceTokenResponse` fields an app builds. The fixtures move to the server's 1ccb9a631
(20 new files, nothing else changed), and `contracts/i18n/` to its ea43f86ef.

### Upgrading from 9.0.x

- A `match` with no wildcard arm on any of the seven enums above stops compiling. Each new
  variant is listed under Added: `Endpoint`'s six registration rows,
  `NumberCall::{Requirements, Registrations, CreateRegistration, UploadRegistrationDocument,
  RemoveRegistrationDocument, SubmitRegistration}` and their `NumberAnswer`s,
  `NumberAdminEvent::Registration`, `NumberConfirmation::SubmitRegistration`,
  `MarketplaceTab::Registrations`, and the four `WireCategory` registration categories. An
  app that runs `Effect::NumberAdmin` through the core's runner needs no change for the
  calls; an app that shows every `MarketplaceTab` shows the new one with
  `MarketplaceTab::registrations_label`.
- A `NumberAdmin` built with a struct literal (a test, usually) needs `registrations`
  (`NumberRegistrations::default()`), and an `HqVoiceTokenResponse` needs `mic_mode` and
  `session_id`.
- HQ voice: with a push-to-talk credential the session joins with the microphone off, so
  an app that offers HQ voice sends `Event::Microphone(true)` and `(false)` from its talk
  control, and reads `HqVoice::push_to_talk` to show one.

### Added

- The Registrations tab of the phone numbers screen (`MarketplaceTab::Registrations`,
  `MarketplaceTab::registrations_label`), in `NumberAdmin::registrations`, a
  `NumberRegistrations`: the workspace's filings (`RegistrationList`), read on opening the
  tab, at a refresh, at `RegistrationEvent::Reload` and after every write that lands; what a
  country's regulator asks for (`RegistrationEvent::CheckRequirements`, into
  `RequirementsState`, where a country with no regulation is `NoRegulation`, an answer, and a
  failed lookup `Failed`); the form that starts a draft (`RegistrationForm`,
  `RegistrationEvent::Edit` and `Start`); a document put on a draft or taken off it
  (`RegistrationEvent::Upload`, `RemoveDocument`), refused for a filing that is not a draft;
  the end-user details a draft is filed with (`RegistrationEvent::EditDetails`); and filing a
  draft behind `NumberConfirmation::SubmitRegistration`, sent once. One write goes at a
  time, and the filings are read again after each, whatever the outcome. Starting a draft,
  an upload and a removal converge, so each is offered again after any failure. A filing is
  offered again after a refusal (a 422 `validation_failed` or `carrier_rejected`); after a
  failure that does not prove it was not filed, that draft alone is held back
  (`NumberRegistrations::unconfirmed_filing`, a set, and `can_file`) until its own filing
  is confirmed, the list reads it back as no longer a draft, or the workspace is opened
  again. Each answer is read as the write it answers (`NumberRegistrations::written`, a
  `RegistrationWrite`: `Start`, `Upload`, `Remove` or `Submit` with its draft). Changing the country, number type or end-user type puts away the requirements
  shown, and drops a lookup still on its way. A viewer, whom the service refuses, is sent nothing and offered nothing. Every
  event is `NumberAdminEvent::Registration(RegistrationEvent)`, every call a `NumberCall`
  through `Effect::NumberAdmin`, as the carrier tab's are.
- Labels through the wire vocabulary only: `registration_status`, `registration_title`,
  `number_type_label`, `end_user_type_label`, `requirement_kind`, `requirement_fields`,
  `document_state` and `Tone::of_registration`; a status the carrier added since reads as
  the generic "Other" (« Autre »), never as sent.
- `ApiClient::number_requirements`, `number_registrations`, `create_number_registration`,
  `upload_registration_document`, `delete_registration_document` and
  `submit_number_registration`, and their `Endpoint` rows, with the Android app's methods,
  paths and shapes: the workspace in the query on all six, the upload a multipart form with
  `bundleId` and `requirementName` beside the file, and the removal the one `DELETE` with a
  JSON body. With the `district_model` types (`NumberRequirementsResponse`,
  `CountryRequirements`, `RegulatoryRequirement`, `AcceptedDocument`,
  `NumberRegistrationsResponse`, `NumberRegistration`, `RegistrationDocument`,
  `NumberRegistrationDraft`, `NumberRegistrationCreateResponse`, `RegistrationDocumentUpload`,
  whose `Debug` prints the file's size and never its bytes, `RegistrationDocumentResponse`,
  `UploadedRegistrationDocument`, `RegistrationDocumentRemovalResponse`,
  `NumberRegistrationSubmitResponse`, `SubmittedRegistration`, `EndUserAttributes`) and
  constants (`REGISTRATION_DRAFT`, `REGISTRATION_NUMBER_TYPES`,
  `REGISTRATION_END_USER_TYPES`, `REQUIREMENT_END_USER`, `REQUIREMENT_SUPPORTING_DOCUMENT`).
  The service records no fixture of these routes yet; each type is written from its route.
- `WireCategory::NumberRegistrationStatus`, `NumberRegistrationEndUserType`,
  `NumberRegistrationNumberType` and `NumberRequirementKind`, and their 13 labels in
  `wire.toml`, with the service's French.
- 29 entries in `numbers.toml` for the tab's headings, fields, buttons, empty state and
  confirmation, each the Android app's numbers catalog's English and reviewed French
  verbatim.

### Fixed

- `HqVoiceTokenResponse` reads the whole of the server's voice credential: it gains
  `mic_mode` (`HQ_VOICE_MIC_OPEN` or `HQ_VOICE_MIC_PUSH`, read by `is_push_to_talk`) and
  `session_id` (redacted in `Debug`), which the server sends and which the strict contract
  decode refused as unknown fields. Breaking for an app that builds one with a struct
  literal. A push-to-talk credential joins HQ voice with the microphone off
  (`HqVoice::push_to_talk`), so the member sends nothing before acting; the app's
  `Event::Microphone(true)` and `(false)` are the talk action. An open one joins live, as
  before.
- The window's Refresh on the booking pages' Settings and Developer sections keeps the tab
  they showed. Each opened afresh on its first tab (Booking page, API keys) whatever tab was
  shown; each now reads the tab shown again, and the other tabs are read when next shown.
  On Developer's webhooks tab the webhook whose deliveries are open stays open, and its
  deliveries are read again. The dialog, and Developer's question before a removal, close
  as before. Opening either section from another one still starts on its first tab. No API
  change.

### Changed

- The endpoint snapshot is read again from the Android app's main branch. It was last read
  from the Android app of 2026-10-04, and the weekly check had been red since 2026-10-19,
  because the sync script stopped at a client call written with positional arguments; it now
  names them in the client's parameter order, and follows a class's private body builder
  (which had put two number routes' workspace nowhere instead of in the body). The Android app now calls 21 of the endpoints
  `DESKTOP_ONLY` listed (blocking, number management, decline, live supervise, thread
  assignment, the WhatsApp, Messenger and Instagram windows, the account's language and the
  telemetry credential), so they leave it. `EXCLUDED` gains the four routes the Android
  app calls and the desktop apps do not: number registration and its requirements, the
  thread owners list, and a message's sender for a notification. No change to what any
  client calls.
- `contracts/i18n/` from the server's main (ea43f86ef): the wire vocabulary gains the four
  registration categories, and the API error sentences gain `reauth_required`,
  `reauth_failed` and `confirmation_mismatch`, each with the service's French, in
  `api_errors.toml`.
- The two registration routes leave `EXCLUDED`: the desktop apps call them now.
- `contracts/fixtures/` from the server's main: 20 new fixtures, 211 to 231. Four decode
  with types this crate already has (`HqVoiceTokenResponse`, the voice minutes refusal as a
  `RefusalResponse`, `HqVoiceContextResponse`, `HqProposalCancelResponse`), so the cancel
  answer's draft in `tests/hq-voice-drafts/` gives way to the recorded file. The other 16
  are `EXCLUDED_BY_DECISION`, each group with its reason: campaign dialling, the rest of the
  web setup wizard, the integrations read, HQ voice settings, and a phone app's native
  re-authentication, two-factor and account deletion. The sync's substitution for the
  recurring caller's stand-in is also applied to the forwarding check fixtures, where the
  server writes that number as the verifier. No change to what any client calls.

## [9.0.0] - 2026-11-06

The Messenger and Instagram reply window in the composer, as the web Inbox shows it: a
person's reply only in the human agent window, and nothing sent once it has closed. A major
version because `Effect`, `Event`, `DistrictApi`, `Endpoint` and `ThreadScreen` each gain a
member an app matches on, implements or builds. The fixtures move to the server's ef616838f
(three new files, nothing else changed).

### Added

- The Messenger and Instagram reply window. Choosing a Messenger or Instagram channel reads
  it (`Effect::LoadMetaWindow`, `Event::MetaWindowLoaded`,
  `GET /api/district/messages/send?workspaceId&channel&to`) into `ThreadScreen::meta`, a
  `MetaComposer` whose `window` is a `MetaWindowState`: `Loading`, `Open { until }`,
  `HumanAgent { until }`, `Closed` or `Unknown(Option<FailureText>)` (the read failed, with
  why, or named a state this build does not know). In `HumanAgent` a person may reply but
  `ThreadControls::can_draft_reply` is off, and the app shows `MetaComposer::HUMAN_AGENT`
  (`ThreadScreen::meta_human_agent`); `Closed` turns off `can_send` and `can_draft_reply`,
  keeps the text box, and the app says `MetaComposer::WINDOW_CLOSED`
  (`ThreadScreen::meta_window_closed`). Not yet read, unreadable or unknown, it blocks
  nothing. No countdown is shown; `until` is kept. The window is read again after each reply
  that goes, and whenever the thread's newest page brings a new message from the customer,
  which opens it again. A reply the service refuses with `messenger_window_closed` closes it, and a read
  still on its way, asked before that refusal, is dropped so it cannot open it again.
  Breaking for an app that matches every `Effect` or `Event`, or builds a `ThreadScreen` with
  a struct literal: run the effect through the core's runner, or call
  `ApiClient::meta_window` yourself.
- `DistrictApi::meta_window`, which the runner calls for that effect. Breaking for an app or
  a test that implements `DistrictApi` by hand; `ApiClient` implements it.
- `ApiClient::meta_window(workspace_id, channel, to)` and `Endpoint::MetaWindow` (a GET on
  the send's own path, retried once after a refresh), with `district_model::MetaWindowResponse`,
  `MetaWindow` and `META_WINDOW_OPEN`, `META_WINDOW_HUMAN_AGENT` and `META_WINDOW_CLOSED`.
  `MetaWindow::state` is text, so a newer state still decodes. The endpoint is a desktop-only
  addition to the table until the endpoint snapshot is refreshed from an Android release
  that reads it.
- Catalog entries `thread.meta_human_agent` and `thread.meta_window_closed`, both with the
  web Inbox's reviewed French verbatim.

### Changed

- `contracts/fixtures/` from the server's ef616838f: `district-meta-window.json`,
  `district-meta-window-human-agent.json` and `district-meta-window-closed.json`, decoded by
  `MetaWindowResponse`. `contracts/desktop/` and `contracts/i18n/` are unchanged.
- The catalogs are signed off for 9.0.0 (`i18n/fr-CA/signoff.json`): `core.toml` gains
  `thread.meta_human_agent` and `thread.meta_window_closed`, the web Inbox's reviewed
  French verbatim; the other catalogs are unchanged.

### Fixed

- A connection the media library rebuilds no longer hangs up a placed call or ends an HQ
  voice session. `livekit` 0.10.1 reports every remote participant as having left when it
  falls back to a full reconnection, and as joining again once it is back; a placed call
  took that as the far end hanging up (and ended it at the carrier), and HQ voice as the
  agent leaving. Now the far end (a placed call's callee, the HQ voice agent) leaving opens a
  grace window, `EMPTY_ROOM_GRACE` (2 seconds, an `Effect::Wait`): a connection reported
  reconnecting within it closes it, people changes while reconnecting end nothing, and once
  the session is in its room again (`MediaEvent::Connected`) the call and HQ voice look at
  who is there. The far end back within the window closes it too. A room still without the
  far end when the window is over, the connection up, ends the call or the session as
  before, at the carrier too. This covers both orders the library reports a rebuild in:
  `Reconnecting` before the leaves (a resume that failed) and after them (a full
  reconnection straight away). Breaking only for an app that asserts a far-end hang-up
  takes effect at once.
- A hang-up that overtakes its own join no longer leaves a room joined. The runner runs
  each effect as its own task on a multi-threaded runtime, so `disconnect` for a session can
  run before `connect` for it has begun; the connect then joined the room with the
  microphone on, for a session the model had already put away. `LiveKitCallEngine` now
  remembers a session left before it was held (the newest 16), and a connect for one joins
  nothing and reports nothing.

## [8.0.0] - 2026-11-05

The country-aware dialler (#63), the app parity fixtures (#64) and app parity on the
desktop (#65). Breaking for the apps: `DialerScreen` and `DialerEvent` change shape,
`ConversationSummary` gains public fields, and `CoreConfig`, `DistrictApi` and the thread
screens change (below).

Dialler design A, after district-ios (#95 and #96) and the web dialler: the number is
typed the local way under a country the member can see, and is sent as E.164. Breaking:
`DialerScreen` and `DialerEvent` change shape.

App parity (1), (2), (3) and (5) on the desktop: the reply channels the service lists for a
thread, Messenger and Instagram threads, who owns a thread, and the WhatsApp templates a closed
window offers. Breaking for the apps: `CoreConfig` gains `meta_channels`,
`DesktopPresence::new` takes it, `DistrictApi` has three new methods and four changed ones,
`Effect`, `Event`, `ThreadEvent`, `ThreadScreen` and `ThreadControls` gain variants and
fields, and `SendMessageRequest` gains three fields.

### Added

- `CoreConfig::meta_channels`, for an app that lists and answers Messenger and Instagram
  threads. With it, the thread list, the timeline, the unread count and the message lookup
  ask for them (`metaChannels=1`), and the app passes the same value to
  `DesktopPresence::new`, whose registration then declares `capabilities: ["metaChannels"]`
  (`PresenceRegistration::with_meta_channels`, `META_CHANNELS_CAPABILITY`). Without it the
  inbox is exactly as before.
- Reply channels: `ThreadScreen::reply_choices` holds the thread's reply options in the
  service's order (`ConversationSummary::reply_choices`), less any on a channel this build
  does not know or with no address; the first is chosen when the thread opens, and
  `ThreadEvent::ChooseChannel` chooses another (`ThreadControls::can_choose_channel`). No
  options is no composer. Attachments go by text message only: on another channel send waits
  until they are removed (`ThreadScreen::attachments_blocked`). `reply_channel_label` names
  each channel, `InboxScreen::meta_channel_label` a Messenger or Instagram row.
- Thread owners: the thread list is always read with `assignments=1`, so each row carries its
  owner (`ConversationSummary::assignee`, `InboxScreen::assignee_line`). The open thread's
  `ThreadAssignment` holds the owner and the picker's members (the workspace's Agency and
  Client members, read with `Effect::LoadMembers` for a member who may assign; a Viewer is
  never offered, and one who already owns the thread keeps showing).
  `ThreadEvent::Assign(Some(email))` and `Assign(None)` send
  `POST /api/district/conversations/assign` once (`Effect::AssignConversation`,
  `Event::ConversationAssigned`); a refusal (`assignee_is_viewer`, `assignee_not_member`) is
  shown beside the picker. The answer is the thread's it was asked for, so one landing after
  the member has opened another thread changes that thread's row, never the open one. Each
  read of the list sets the open thread's owner from its row, unless a change is on its way,
  so a thread another member gave away meanwhile can be given back. A thread closed and
  opened again while its change is on its way still waits for that answer before sending
  another. A list read issued before an assignment answer was applied cannot undo it: the
  thread's row, and so the open thread's owner, keep the answer's owner until a read issued
  after it lands. A Viewer sees the owner and cannot change it.
- WhatsApp: choosing the channel reads the customer-service window
  (`Effect::LoadWhatsAppWindow`, `GET /api/district/workspace/whatsapp/window`). Open or
  unreadable, free text goes, from the sender the window was read for (`whatsappSenderId`).
  Closed, free text is not offered, and the sender's templates are read
  (`Effect::LoadWhatsAppTemplates`, `GET /api/district/workspace/whatsapp/templates`); only
  approved ones with numbered variables, of no sender or this one, are offered
  (`WhatsAppTemplate::sendable_variables`, the web composer's rule). `ChooseTemplate`,
  `TemplateVariable` and `SendTemplate` fill and send one; the preview and the body sent are
  `fill_whatsapp_template`, the service's own fill. Free text the service refuses with
  `whatsapp_window_closed` turns the composer to templates; when the window had not been read,
  or named no sender, it is read again first, for the sender whose templates to offer. A
  template cannot be sent while free text is still on its way.
- `ApiClient::assign_conversation`, `ApiClient::whatsapp_window`,
  `ApiClient::whatsapp_templates` and `ConversationsQuery`; the three endpoints are
  desktop-only additions to the table. `SendMessageRequest` gains `whatsapp_sender_id`,
  `template_id` and `template_variables`, and derives `Default`. `CHANNEL_WHATSAPP`,
  `CHANNEL_MESSENGER`, `CHANNEL_INSTAGRAM`, `REPLY_CHANNELS` and `TEMPLATE_STATUS_APPROVED`.
- Nineteen catalog entries for these screens. Eighteen carry the web Inbox's reviewed French
  verbatim; `thread.attachments_sms_only` is new French and is a draft until it is signed
  off, so `l10n.py check --require fr-CA` fails on it until then.
- `district_model` types for the app parity fixtures, decoded strictly and round-tripped by
  the fixture manifest: `ReplyOption`, `ConversationAssignment`,
  `ConversationAssignmentsResponse`, `ConversationAssignResponse`,
  `WhatsAppWindowResponse`, `WhatsAppWindow`, `WhatsAppTemplatesResponse`,
  `WhatsAppTemplate` and `RefusalResponse` (a route's `{success, error, code}` refusal).
- `ConversationSummary` gains `reply_options`, `assignee_email` and `assigned_to_me`, sent
  only when the list is asked for with `metaChannels=1` or `assignments=1`. Breaking for an
  app that builds a `ConversationSummary` with a struct literal.
- `district_core::dialer::plan`: `read_dial_entry` reads what was typed in a country
  (`DialReading`, `DialStatus`): the local form for the field, the international form, and
  the E.164 number, set only for a whole number. A `+`, `011` (from a +1 country) or `00`
  number names its own country; +1 is read by its area code (Canada, the United States, a
  Caribbean or Pacific member; toll-free names none) and +7 by its first digit (Kazakhstan
  or Russia), typed key by key as when pasted. Trunk prefixes (`0` in the 103 countries whose
  national prefix libphonenumber-js 1.13.14 gives as `0`, `8` in Russia, Kazakhstan, Belarus
  and Turkmenistan, `06` in Hungary, `1` in the Marshall Islands) are dropped from what is
  sent, and so are the prefixes libphonenumber also strips when reading (Belarus `80` and
  `0`, Lithuania's old `8`, the UK's `180020`). For those three a prefix is read off only
  where libphonenumber would (a whole number such as Lithuania's `800 12345` keeps its 8),
  and the field shows the prefix that was typed, or none. Carrier and area-code rewrites
  (AR, AU, BO, BR, CN, CO, JP, KR, LI, MG) are not modelled, as in the apps. Known limit:
  in the other trunk-prefix countries, a whole number typed without its trunk prefix may
  lose a leading digit equal to that prefix. Emergency
  codes are refused before any country is asked for.
- 226 countries (`COUNTRIES`) with their calling code and CLDR name in English and
  Canadian French; `search_countries` (exact ISO code, then name prefix, then calling
  code, then name contains), `sorted_countries`, `suggested_countries`, `flag`,
  `home_country` (the country of most of a workspace's numbers, toll-free ones not
  voting) and `national_example` (placeholders in fictional ranges only).
- `DialerScreen`: `country`, `home` and `length_checked`, and `reading`, `hint`,
  `placeholder`, `destination` ("Rings Canada · +1 416 555 0199"), `problem` and
  `country_label`. `DialerEvent::PickCountry` and `DialerEvent::CheckLength`.
- `edit_dial_input`, `clean_dial_input`, `entry_chars_before`, `caret_after_entry_chars`
  and `entry_for_pick`, for a shell whose field the core writes after every edit.
- Catalog entries `dialer.countries_all`, `countries_no_match`, `countries_suggested`,
  `country`, `country_button`, `country_search`, `emergency`, `hint_local`,
  `needs_country`, `rings`, `rings_no_country`, `unrecognised` and `wrong_length`, with
  reviewed French.
- A +1 toll-free number (800, 833, 844, 855, 866, 877, 888), or one of the web's
  non-geographic 500, 600, 700, 710 and 900, is said to belong to no one country,
  keeps the +1 country on the button and does not vote for the home country ("Rings +1 800 555 0100. This number does not belong to one country. Check it
  before you call."), as the web dialler says it, never "Rings Canada" or "Rings United
  States". As on the web it is said from eight digits (the 1 counted) to fifteen, with the
  bare digits until the number is whole; Call stays off and the wrong length is still
  said only once the member stops.
- Live supervise (#70), from the call's own screen (`CallDetailScreen::supervise`,
  `SupervisePhase`, `Event::Supervise`): listen in to a live AI call, send the receptionist
  a private note (a whisper), and take the call over by voice. Every role may listen;
  Agency and Client members may also whisper and take over, on a call that is in progress.
  Listening joins with the microphone off; a takeover is confirmed first, and handing back
  leaves the room. `DistrictApi` gains `monitor_call`, `call_whisper` and `take_over_call`,
  none of them ever repeated. A member's own softphone call has no receptionist on it: every
  call row says so (`CallSummary::receptionist_on_call`, from `receptionistOnCall`, true when
  an older service sends none), so neither a note nor a takeover is offered there, and the
  service's refusal (`call_has_no_receptionist`) still marks the call for an older service;
  listening still works. Listening to an ended call is refused (`call_ended`).
  `whisper_applied` live updates say what the receptionist did with the last note
  (`Whisper::outcome`). Thirty `supervise.*` catalog entries, with reviewed French.

### Changed

- `DistrictApi::conversations` takes a `ConversationsQuery`, and `timeline`,
  `unread_count` and `message_thread` a `meta_channels` flag; `Effect::LoadConversations`,
  `LoadUnreadCount`, `LoadTimeline` and `FindMessageThread` carry them.
- `contracts/fixtures/` and `contracts/i18n/` from the server's 84c34dbd2. New: the
  conversation list's reply options and assignee, thread assignment (assign, unassign, the
  list, and the refusal to assign a Viewer), the WhatsApp window (open and closed) and
  templates, a WhatsApp template send and a richer timeline (all decoded), and an iPhone's
  call Live Activity tokens (excluded by decision). The recorded Voice Studio offers Gemini
  3.5 Flash as the stable brain (was 2.5), with `minimal` to `high` thinking, and the
  studio tests read the new catalogue. `contracts/desktop/` is unchanged.
- The error table and wire labels have the service's new codes and values with its French,
  and take the service's newer French for six sentences and labels.
- `contracts/i18n/` from the server's 35edbd30c, with its five French wordings in the
  catalogs: `live_changed` (« Mettez le brouillon à jour avec les réglages en
  vigueur »), `caller_id_not_confirmed` and `caller_id_carrier_failed` (« transporteur »),
  `caller_id_mobile_unverified` (« inscrivez-le ») and the workflow outcome
  `quiet_hours` (« il n'était pas entre 8 h et 21 h »).
- `contracts/i18n/` from the server's 14cf1a186: the reviewed French of six error
  sentences (`extra_number_charge_required`, `audition_daily_cap`,
  `workflow_draft_dry_run_stale`, `workflow_voice_cap`, `whatsapp_template_invalid`,
  `messaging_apps_managed`) and two workflow reasons (`automated_sender`, `loop_paused`),
  the disposition `info` as « Renseignements », and message delivery labels for `handled`
  (« Traité ») and `read` (« Lu »).
- `live_changed` says « réglages » as the service, the website and core-swift do (the
  French sign-off): the workspace's settings, not the OS Settings app. The entry records that
  reason as `os_word_ok`, which frcheck's OS-WORD now honours (`tools/l10n/` vendored from the
  server's 2980456), and the catalog is signed off for 8.0.0 (`i18n/fr-CA/signoff.json`).
- Call sends the E.164 number the line before Call showed, no longer the text as typed,
  and works only for a whole number in a known shape. A wrong length keeps Call off, and
  is said only once the member stops typing (`CheckLength`, or a refused `Dial`).
- Entering the dialler reads the workspace's numbers (`Effect::LoadOwnedNumbers`) unless
  they are already read, for its home country. No response field was added.
- `livekit` 0.10.1 (was 0.9.7), with `livekit-signaling` 0.1.9 and the `libwebrtc` crate
  0.4.0. The native libwebrtc is unchanged: `webrtc-sys-build` stays 0.3.21, whose
  `WEBRTC_TAG` is `webrtc-a545de4`, so `scripts/fetch-libwebrtc.sh`, NOTICE and the
  `libwebrtc-a545de4-audio-1` release stand. Nothing an app calls changes; the engine tests
  send text with `SendTextOptions`, which `send_text` takes since 0.10.

### Removed

- `DialerScreen::HINT`, `DialerScreen::formatted`, `DialerScreen::has_enough_digits` and
  the catalog entry `dialer.hint`.

## [7.0.1] - 2026-10-29

A patch release: the media dependencies move, and nothing an app calls or implements changes.

### Changed

- `livekit` 0.9.7, built against the audio-only libwebrtc `a545de4` release
  (`libwebrtc-a545de4-audio-1`) through `webrtc-sys-build` 0.3.21.
  `scripts/fetch-libwebrtc.sh` and NOTICE name that release and its SHA-256.
- `livekit-signaling` stays at 0.1.7: 0.1.8 removed a field livekit 0.9.7 still sets.
- `deny.toml` drops the three `zip` 0.6.6 advisory ignores; the lock now has `zip` 9.1.3.

## [7.0.0] - 2026-10-27

District HQ by voice. Breaking for the apps (a new major version when released):
`DistrictApi` has four new methods, `Event`, `Effect`, `HqEvent`, `HqText`, `HqNote`,
`MediaEvent` and `MediaOwner` have new variants, and `HqScreen` a new field.

### Added

- `district_model::{HqVoiceTokenResponse, HqProposalCancelResponse, HqVoiceProposal,
  HqVoiceResolution, HqResolutionStatus, HqVoicePacket, HqAgentState, read_packet}` and the
  topic and attribute names of a voice session (`HQ_PROPOSAL_TOPIC`, `TRANSCRIPTION_TOPIC`,
  `ATTR_*`). `read_packet` reads the voice agent's `HQ_PROPOSAL` and `HQ_PROPOSAL_RESOLVED`
  packets as the web client does and ignores anything that does not validate, never
  panicking. The credential's `Debug` leaves out the media token and the passphrase.
- `ApiClient::hq_voice_token`, `hq_confirm_voice` and `hq_proposal_cancel`
  (`POST /api/district/hq/voice-token`, `POST /api/district/hq` with `confirm.proposalId`,
  `POST /api/district/hq/proposals/cancel`), none ever repeated, listed in `DESKTOP_ONLY`
  until the Android app's endpoint snapshot has them. A typed proposal's confirmation still
  sends no `proposalId` at all, which the service would take for a voice card's.
- `HqScreen::voice` (`HqVoice`): the residency statement before the first session in a
  workspace, the session in its encrypted room (`MediaOwner::HqVoice`, never joined
  without a passphrase), the agent's state, the 30-minute limit, and a card per change
  proposed by voice (`HqVoiceCard`), resolved only by the member: by voice, which the agent
  acts on, or by a click on Confirm or Cancel, one request in flight per card, the refusal
  codes `already_resolved`, `expired`, `not_found` and `invalid_request` read from the body.
  Spoken words join the conversation as `HqText::Spoken` and are sent as history once
  final. The voice session goes on when the member leaves the HQ screen, as the web
  dashboard's does, so an app shows its controls and its cards on every other screen (a
  voice dock), and a card can be confirmed or cancelled from any screen; an app whose
  window closes while it runs on sends `HqEvent::StopVoice`. The session ends when the
  member stops it or leaves the workspace, signs out, or the desktop sleeps or quits. The
  residency statement, unanswered, closes with the HQ screen.
- `SignedIn::hq_voice_region_notice`: for a workspace whose data lives in Canada, Europe or
  Asia-Pacific, the line an app shows above the residency statement, the web's own: its
  data stays in its region, its voice conversations are processed in the United States
  (`hq.voice_region_disclosure`). `None` for a United States workspace.
- What is on screen is told to a live voice session, as the web dashboard tells it, so
  the voice agent knows the page without asking: `ApiClient::hq_voice_context`
  (`POST /api/district/hq/voice-context`, never repeated, in `DESKTOP_ONLY` with the
  other two), `DistrictApi::hq_voice_context`, and `Effect::ReportHqVoiceScreen`, which
  reports nothing back. The screen is `district_model::HqVoiceScreen`: the page as the
  service's page table names it (`Route::hq_voice_page`) and the call, contact or inbox
  thread open on it (`HqVoiceSelection`, `HqVoiceRecordKind`), by an id the service takes
  (`HQ_VOICE_RECORD_ID_MAX`) and never anything else. It is sent as the session starts and
  after every step that changes the screen, counted from 1 in each session. A screen the
  service's table has no page for (four workspace settings sections) is not reported.
- `MediaEvent::AgentData`, `MediaEvent::AgentState` and `MediaEvent::Speech`, which
  `LiveKitCallEngine` reports from an agent participant's data packets, its
  `lk.agent.state` attribute and the `lk.transcription` text streams (the member's words
  included), in an encrypted room decrypted with the room's passphrase.
- The new sentences in `core.toml` (`hq.voice_*`, the voice dock's `hq.voice_dock_label`
  and `hq.voice_dock_review` among them, `hq.note_cancelled`,
  `hq.note_already_handled`, `hq.note_expired`), their French reviewed. The residency
  statement is the web's current one, byte for byte, in both languages.

### Changed

- Retrying a failed HQ question sends the member's last typed question, even when spoken
  words or a note came after it.

### Fixed

- Voice Studio counts the brain's measured median in an unsaved edit's chain and meter again
  at the setting the service measured it on. The thinking level was a copy of the service's
  old one ("off"), and the service now measures its fixed engines at "minimal", so an edit
  there read "At least 520 ms" where the service says "About 970 ms". The level is now read
  from the read's presets (`catalog.presets`, every fixed engine's chain): the one level they
  all carry is the measured one, and with no presets, or presets that disagree, no brain
  number is claimed. Nothing an app calls changes.

## [6.1.0] - 2026-10-25

Opt-in crash reports for the desktop apps, in a new crate. A minor version. Reports are off
until the user says yes (the apps ask once, at first start), and nothing is set up or sent
without a DSN and that consent. A report holds what symbolicates a stripped build and
nothing that names the user or the machine. Nothing an app calls or implements changes,
and an app that does not depend on the new crate builds exactly what it did.

### Added

- `district-crash`: crash reports through Sentry (0.49.3, rustls, no OpenSSL), off until the
  user turns them on. `district_crash::apply(&Settings, Consent)` sets reporting up only
  when the app passes both a DSN and `Consent::Granted`, and returns `Status::On` or
  `Status::Off(OffReason)`; called again with `Consent::Denied` it closes the reporter,
  after sending what was queued, and with consent again it opens a new one. Called again
  with consent and changed settings, it opens the new reporter and puts it in the old
  one's place before closing the old one, so reporting is never off in between. Either
  way, a report already under way on the old reporter (a panic or `capture_error` on
  another thread) is sent before it is closed, waiting up to two seconds for it, and
  once `apply` with `Consent::Denied` has returned nothing more is sent. While
  on, a panic on any thread is reported before the previous panic handler runs, and
  `capture_error` reports an error the app chooses to. A report carries the debug images
  of the main executable and of the image holding the reporter's code (the app's own
  library on Windows): file, build id (ELF) or PDB id and age (PE), load address, size
  and architecture, so the stack of a stripped build can be symbolicated against the
  release's uploaded debug files. No other loaded library is listed. Every home
  directory path in a report, the images' files included, has the user's name replaced
  (a Windows one also with its backslashes escaped, as in a `Debug`-formatted path or
  JSON text in a message), and the machine's name, the user and any address are
  removed. Nothing is read from the environment (a `SENTRY_DSN` there is ignored), and
  plain `http` is refused unless the DSN names this machine (`CrashError`). The asking
  (once at first start, "Don't send" first) and the settings switch are the apps'.

## [6.0.0] - 2026-10-24

A real decline. Until now declining a ring here told the service nothing, so a
deliberate refusal and a desktop nobody was at were the same thing to it and the caller
waited out the whole ring. A member's press of Decline is now sent, and once every member
rung has declined the receptionist takes a message at once. Only a person's decision is
sent: a ring that runs out, one the service withdraws, and one dropped for a sleep, a quit
or a sign-out still send nothing. This reverses the rule that a decline sent nothing
(decided 2026-10-24). A major version because `Effect`, `DistrictApi`, `Endpoint` and
`RingCancelReason` each gain a member an app matches on or implements. The contracts move
to the server's f5ffc0a3c (`contracts/i18n/` to its a9cf0ef7a), with the French of every
new error sentence and wire label.

### Added

- `Effect::DeclineCall { workspace_id, call_id }`, emitted by `RingEvent::Decline` on a
  ringing or waiting ring, after the ringtone stops and the notification goes. Breaking for
  an app that matches every `Effect`: run it through the core's runner (it reports nothing
  back, and a failure is not tried again) or send `ApiClient::decline_call` yourself.
- `DistrictApi::decline_call`, which the runner calls for that effect. Breaking for an app
  or a test that implements `DistrictApi` by hand; `ApiClient` implements it.
- `ApiClient::decline_call` and `Endpoint::CallDecline`
  (`POST /api/district/calls/{callId}/decline`, `{workspaceId}`, never repeated), with
  `district_model::CallDeclineResponse`. The endpoint is in `DESKTOP_ONLY` until the
  endpoint snapshot is refreshed from an Android release that declines too.
- `RingCancelReason::Declined` (`declined` on the wire): every member rung declined, this
  one among them, here or on another device. A ring cancelled for it is silenced and put
  away as a decline here is, with no missed call. Breaking for an exhaustive match on
  `RingCancelReason`. A reason this client does not know still reads as `Withdrawn`.

### Changed

- `contracts/fixtures/` from the server's f5ffc0a3c and `contracts/i18n/` from its
  a9cf0ef7a, which drops a `priority` workflow action reason the server's contract scanner
  had read out of a comment. New: the call
  decline answer (decoded), and the message sender name and notify-read token fixtures,
  excluded by decision (a phone's notification service reads them; a desktop has its
  live socket and its session). The recorded persona options list four engines (was
  seven). `contracts/desktop/` is unchanged.
- The error table and wire labels have the service's new codes and values, with the
  service's French: workflow conditions and the team notification action, number
  transfers, a member's mobile number, knowledge imports from a web address, and the voice
  engine that is not offered yet. Call dispositions now have labels.

### Known limits

- The service's ring cancel is per call, not per person. A member who declines on another
  device while a colleague is still rung is not told here, so this desktop rings on until
  the ring ends for everyone.

## [5.1.0] - 2026-10-24

The core of the next releases of District AI for Linux and District AI for Windows. A
minor version: new functions for the scheduler's time fields and a held number's row note,
with French time fields, one explanation of where numbers are bought, the Desk's name in
English and a notification click at a cold start that is no longer lost. Nothing an app
calls or implements is removed or changed in a way that breaks it. Pull requests #41, #42,
#43, #45 and #48.

### Security

- webpki-root-certs 1.0.10 in Cargo.lock, for RUSTSEC-2026-0383 (CVE-2026-111943): 1.0.9
  still bundled emSign ECC Root CA - G3, which can let a certificate path through the
  distrusted emSign intermediates. It reaches the lock through rustls-platform-verifier
  0.7, which builds it only for wasm32, so neither app's build compiled it; lock-based
  scanners (OpenSSF Scorecard) reported it all the same (#37).

### Added

- `scheduling_admin::time_field_text`, `scheduling_admin::time_field_wire` and
  `scheduling_admin::TimeFieldError`: a time field's display and parse pair. French shows a
  scheduler time as « 9 h », « 9 h 30 », « 17 h » to edit (ordinary spaces, as `format::time`),
  English keeps `09:00`; either language reads back `09:30`, `9:30`, `9 h 30`, `9h30` and
  `9 h`, with an ordinary, no-break (U+00A0) or narrow no-break (U+202F) space or none around
  the `h`, and saves `HH:MM`.
- `number_row_note(number, can_change)`: the sentence to show on a held number's row. It is
  `number_actions_note`'s sentence except a viewer's, which the screen's note
  (`numbers_scope_note`) already says once; until now a viewer read "Carrier setup and number
  changes need an agency or client role..." on the screen and again on every number. Keep
  gating the row's actions on `number_actions_note(..).is_none()`.

### Changed

- The working hours editor and the custom-hours override form hold their times as the field
  shows them (`HoursRange::start`/`end`, `OverrideForm::start`/`end`, the
  `SetRangeStart`/`SetRangeEnd` values): unchanged in English, « 9 h » in French. The save
  still sends `HH:MM`. A French member no longer edits « 09:00 ».
- `25:00`, `9:75` and any other time past 23:59 is refused before the save, with
  `time.format_error` as an unreadable time is; until now it reached the scheduler.
- The French of `time.format_error` gives the French form as its example: « Entrez une heure,
  par exemple 9 h ou 13 h 30. » (was « Entrez une heure au format HH:MM. »).
- `marketplace.web_caption` (`MarketplaceScreen::WEB_CAPTION`, the caption under the link to
  the web marketplace) is now "Opens in your browser." / « S'ouvre dans votre navigateur. »
  (was "Numbers are bought on the District AI website. This opens it in your browser."). The
  caption no longer explains where numbers are bought: the screen's note
  (`MarketplaceScreen::scope_note`, `numbers.purchase_elsewhere` for a member who can buy) is
  that one explanation, so an app must show the scope note to every member, buyers included.
- Desk is called the Desk: the English of `desk.failed_title`, `desk.off_title`,
  `desk.off_body`, `desk.settings_failed_title` and `desk.turn_on` names it "the Desk" instead
  of "the help desk", as the apps do ("Could not load the Desk", "The Desk is off", "Turn on
  the Desk"). The French already said « comptoir ». No key or function changed.

### Fixed

- A notification opened while the stored session is still being restored is no longer
  dropped. At a cold start from a notification that outlived the app, the app sends
  `Event::OpenNotification` before the session is back, and until now the click did nothing:
  the window opened on the overview. The core now keeps the latest such click (one only, the
  later replacing the earlier) and opens it, workspace and all, once the session restores and
  the workspace list is read. It is dropped if the restore ends with nobody signed in, so it is
  never opened for an account that signs in afterwards, and if the workspace list cannot be
  read or has no workspace. Signed in, a click behaves as before.
- A notification kept from the restore is dropped if the user navigates (`Event::Navigate` or
  `Event::Back`) before the workspace list is read, rather than opened afterwards over the
  screen they chose.

## [5.0.1] - 2026-10-22

The core of District AI for Linux 3.0.3 and District AI for Windows 3.0.3: a security
update, with no change to anything an app calls.

### Security

- rustls-webpki 0.103.16 in Cargo.lock, for RUSTSEC-2026-0382 (CVE-2026-111943):
  0.103.15 could accept a certificate chain through one of the distrusted emSign
  intermediates, whose private keys are now public.

## [5.0.0] - 2026-10-16

The core of District AI for Linux 3.0.2 and District AI for Windows 3.0.2. A major
version because the hand-off effects' nonce is no longer optional (below); the rest
is French, lists that follow their item, and booking forms whose complaints clear.

### Changed

- Breaking: the `nonce` of `Effect::RequestSchedulingHandOff` and of
  `Effect::RequestBillingHandOff` is a `HandOffNonce`, no longer an
  `Option<HandOffNonce>`. Since 4.0.2 the core never asks for a hand-off link unbound,
  so `None` could not happen; the type now says so, and an app that matched
  `nonce: Some(_)` or read `nonce.as_ref()` reads the nonce itself. The runner still
  sends it as the body's `nonce`; `ApiClient::scheduling_hand_off` and
  `ApiClient::billing_hand_off` are unchanged.
- The French warning beside a new booking API key uses the key's pronoun: « Copiez-la
  maintenant. Elle ne sera plus affichée. » (was « Copiez-le… Il… », the secret's). A
  webhook's new signing secret has its own sentence, `webhook.secret_reveal_warning`
  ("Copy the secret now. It is not shown again.", « Copiez le secret maintenant. Il ne
  sera plus affiché. »), in `MintedSecret::labels()`. Visual QA LD08.
- A help desk ticket's row in the queue follows a reply or a status change made on the
  ticket (a reply moves it to `waiting`), and a support request's row follows its
  close, so the list and the open item no longer disagree until the list is read
  again. Visual QA LD09.
- A contact that could not be added or saved because another contact already holds its
  phone number or email address (the service's 409) reads as that in French too,
  « Un autre contact a déjà ce numéro de téléphone ou cette adresse courriel. »
  (`failure.contact_exists`; English keeps the service's own sentence), and offers no
  retry, which would get the same answer. It used to read as the generic « Une erreur
  est survenue. Veuillez réessayer. ». `FailureText::from_contact_error` is new. Visual
  QA LB7.
- In the booking pages, a form's complaint ("A host's priority has to be a whole number,
  0 or more.", "Pick a date.", "A Select question needs at least one option.") goes as
  soon as the hosts, the override or the question is changed, and the next save checks
  again; it used to stay beside the corrected value until the next save. Visual QA LC20.
- SECURITY.md describes the hand-off as it is since 4.0.2: given up, never asked for
  unbound, when the browser does not answer within `HAND_OFF_CALLBACK_WAIT`.
- `contracts/i18n/` from the server's ecf098046: the error code
  `sending_domain_provider_changed` ("This sending domain was set up with a different
  email provider. Remove it and connect it again to get the new DNS records."), the
  workflow skip reasons `email-misconfigured` and `ses-missing` (« Courriel mal
  configuré », « SES non configuré »; the English "SES missing" keeps the initialism
  in capitals, as District AI for Android writes it), the number status `in-use` ("Active",
  « Actif », where it read as the generic label), and the portal's headings for three
  research keys: `estimatedValue` "DGI Evaluation" (« Évaluation DGI »), `person`
  "Contact Profile" (« Profil du contact ») and `callerIntel` "Caller intelligence"
  (« Renseignements sur l'appelant »), which read as the key itself ("EstimatedValue")
  before. The error's French says « les nouvelles entrées DNS », never
  « enregistrements », which the glossary keeps for recordings; the service's French
  moves to the same words, and `crates/district-l10n/tests/errors.rs` says when the
  contract has caught up.
- A call's length in French no longer breaks between the minutes and the seconds:
  « 3 min 4 s » with a no-break space (U+00A0) between each number and its unit and
  between the two parts (`format::minutes_seconds`, so a call row's length and the
  analytics average), as the service's format vectors now say. It was
  « 3 min 4 s », with an ordinary space in the middle.

## [4.0.2] - 2026-10-15

The core of District AI for Linux 3.0.1 and District AI for Windows 3.0.1: a desktop stops
ringing when the call is answered on another device, when the ring's window closes, or
when the caller hangs up, as soon as the service says so.

### Added

- `TelemetryEventType::CallRingCancelled` (`call_ring_cancelled`), whose data is
  `{callId, reason}`, and `RingCancelReason` (`answered`, `timeout`, `call_ended`,
  `withdrawn`), read with `TelemetryEnvelope::ring_cancel_reason`. A reason this client
  does not know reads as `Withdrawn`. Held to the new desktop fixture
  `telemetry-event-call-ring-cancelled.json` (the desktop set now from 6cd0ff667).
- The core acts on the event from the open workspace's socket and from every other
  workspace's where the member takes calls: a ring still ringing or waiting here for
  that call stops its ringtone and loses its notification, and its deadline is
  dropped. Answered elsewhere, the ring ends as `RingEnd::AnsweredElsewhere`, which
  says "That call was answered on another device." (`IncomingRing::ANSWERED_ELSEWHERE`,
  heading `IncomingRing::ANSWERED_ELSEWHERE_TITLE`, "Answered on another device"); a
  caller who hung up ends it as `RingEnd::CallEnded`; a timeout, a withdrawal or an
  unknown reason makes it a missed call with the missed-call notification, as the
  local deadline does.
- Three strings, in English and Canadian French: `ringing.answered_elsewhere`,
  `live.answered_elsewhere_title` and `failure.hand_off_unanswered`.
- A read that failed can be read again where only closing and reopening could before:
  `HoursEvent::RetryRead` (the week's editor its rules, the overrides' editor its
  overrides), `EventTypeEvent::RetryDialogRead` (the hosts dialog's hosts, then the
  users who could be added, whose read is now `HostsDialog::candidates_load`) and
  `DeveloperEvent::RetryDeliveries` (the open webhook's deliveries). Each does nothing
  unless that read failed, as `BookingsEvent::RetryDialogRead` does.
- `district_l10n::support_status_label(status_name, category, locale)` (also
  `district_core::l10n::support_status_label`), and `listed_support_status_label`,
  the label of a listed name only: a support request's status in the
  app's language, never the help desk's own word. A name this build lists (`Received`,
  `Open`, `Waiting for support`, `Waiting for customer`, `In progress`, `Pending`,
  `Escalated`, `Resolved`, `Done`, `Closed`, `Canceled`, `Declined`, `unknown`, and
  their spellings) reads as its label; an unlisted one as its category's (`NEW` Open,
  `INDETERMINATE` In progress, `DONE` Closed, `PENDING` Received), and an unknown
  category as "Status unknown". The thirteen `request_status.*` labels in
  `catalog/support.toml` are District AI for iOS's, word for word in both languages.
- `SentimentShare::name`: the service's own name for a sentiment band (`Positive
  Sentiment`, `Neutral Sentiment`, `Friction Sentiment`), the same in every language,
  for an app to key the band's colour on. Keyed on the translated `label`, French drew
  all three bands in the friction colour.

### Changed

- The booking pages' hand-off to the web is never asked for unbound. When the browser
  has not answered the start page after `HAND_OFF_CALLBACK_WAIT`, the hand-off is given
  up with a retryable notice (`failure.hand_off_unanswered`, "Your browser didn't
  respond to District AI in time, so the page wasn't opened. Try again, and let your
  browser open District AI if it asks."), where it used to ask for a link bound to no
  browser.
  `Effect::RequestSchedulingHandOff` now always carries a nonce, so the service can
  require one (`HANDOFF_REQUIRE_NONCE`, security sweep S33).
- `HAND_OFF_CALLBACK_WAIT` is 30 seconds (was 10), for both hand-offs, as District Core
  for Swift waits: it covers the time a person takes on the browser's "Open District
  AI?" prompt, and running out now costs a retry rather than an unbound link. The
  service's nonce cookie lives five minutes.
- The billing hand-off (checkout and the billing page, in the app or the browser) does
  the same: no answer in time gives the purchase up with the same notice, and
  `Effect::RequestBillingHandOff` always carries a nonce. With both, no link the core
  asks for is unbound.
- `dialer.hint` writes its example number with no-break spaces between the groups
  (`+1 212 555 0142`), in English and French, so it never breaks after `+1`.
- `SupportRequestScreen::closed_message` names the status by its listed label, and an
  unlisted one as "Done", the service's default name for a close: "Closed as Done."
  stays, and the French reads "Fermée (état : Terminée)." where it carried the
  desk's English.

### Unchanged on purpose

- The event never touches a call this desktop answered or is answering: it reaches the
  answering device too, sometimes after the answer, so an answer on its way, the call
  joined and its live transcript are left alone. It is not a `call_ended`: it never
  runs the hang-up of a call answered here.
- The local thirty-second deadline stays as the fallback for a cancel that never
  arrives. A repeated cancel, on the socket or a push, does nothing more.

`RingEnd::AnsweredElsewhere`, `TelemetryEventType::CallRingCancelled` and the three
retry events are new variants of public enums, and `HostsDialog::candidates_load` and
`SentimentShare::name` new fields of public structs, which this file's rule counts as breaking. They ship in a
patch release because the only apps that pin 4.0, District AI for Linux and District
AI for Windows, move to this release in their 3.0.1 together with the matching arms.

## [4.0.1] - 2026-10-15

The language signals District AI for Linux 3.0.0 and District AI for Windows 3.0.0 send
the service: every request names the app's language, and the account is told it.

### Added

- Every request carries `Accept-Language`: `fr-CA` when the app shows French, `en`
  otherwise (`district_l10n::current`), so what the service writes in an answer is in
  that language.
- `Endpoint::SaveSettings` (`POST /api/settings`, scoped to the account) and
  `ApiClient::save_language`, which writes the account's language alone
  (`{"profile": {"locale": "fr"}}`). `district-model`: `SettingsResponse`,
  `SettingsSaveResponse` and the body `LanguageSave`, held to the three
  `district-settings*.json` fixtures, which the fixture manifest now decodes rather than
  excludes.
- `Effect::SaveLanguage` and `Event::LanguageSaved`, run by the core's own
  `EffectRunner` through the new `DistrictApi::save_language`. The model asks for
  it after every completed sign-in and after the session restored at start-up, so
  once per launch: the core keeps no state across runs that could say the account was
  told already. A failed write is not retried until the next sign-in or launch.

These are additions to `Effect`, `Event` and `DistrictApi`, which this file's rule
counts as breaking. They ship in a patch release because the only apps that pin 4.0,
District AI for Linux 3.0.0 and District AI for Windows 3.0.0, hand every effect to the
core's `EffectRunner` and implement none of these traits themselves.

## [4.0.0] - 2026-10-14

The core of District AI for Linux 3.0.0 and District AI for Windows 3.0.0: every word in
English and Canadian French, scheduling administration, number management, starting a
conversation and reporting AI-generated content. It is the six 4.0.0 betas below, and
these changes since 4.0.0-beta.6.

What 4.0.0 brings over 3.1.1:

- **Languages.** `district-l10n`, a new crate: every sentence and label the core writes
  comes from its catalogs, in English and reviewed Canadian French (`Locale`,
  `CoreConfig::locale`). The service's error codes, stored values and formats (money,
  dates, times, durations, numbers) read as the service writes them, held to
  `contracts/i18n/`. English is unchanged except where a beta below says so.
- **Scheduling administration**, native in the core (`Route::SchedulingAdmin`): the
  overview, bookings, event types with their hosts and questions, working hours,
  calendars, the team, developer access with webhooks, and settings.
- **Numbers and carriers**: managing the numbers a workspace holds, the carrier
  accounts, SIP trunks, the passcode sender and the A2P and toll-free registrations.
- **Conversations and reports**: starting a conversation from the inbox, and reporting
  AI-generated content from any screen.
- **Presence**: going away unregisters the desktop presence alone, so a Windows push
  registration stays.
- Breaking, for the apps that pin the core: new `Route`, `Event` and `Effect` variants,
  new fields on `CoreConfig`, `SignedIn` and several screens, and new `DistrictApi`
  methods; each beta lists its own.

### Changed

- `sip_trunk_meta` shows a SIP trunk's status by its label (`Active`, « Actif »), and a
  status this build does not know as the generic `Other` (« Autre »), never as stored.
- README.md and SECURITY.md name 4.0.0 as the current release, used by District AI for
  Linux 3.0.0 and District AI for Windows 3.0.0; the crate table names
  `district-l10n`; the README has the project page link and the account paragraph.
- `scripts/check-version.py` holds README.md and SECURITY.md to the newest release
  that is not a pre-release, so a beta cut for testing never claims to be the
  current release, and has a `--self-test` that CI runs first.
- CHANGELOG.md has the 1.2.1 backport's section.
- CI checks that every catalog has its reviewed French (`l10n.py check --require fr-CA`),
  one catalog per call, since a key may be defined in two of them.
- An OpenSSF Scorecard workflow, as district-linux has. Code scanning (CodeQL) is
  GitHub's default setup on this repository, as on district-linux.

## [4.0.0-beta.6] - 2026-10-14

Findings from the Linux and Windows French passes: lengths, chart days, balances and
prices written the French way, the scheduler's webhooks as the web portal offers them,
and every contract set synced to the service's pre-release French.

### Added

- `call_duration_label`: a call row's length. English is the service's own text
  (`1m 5s`); French is written from its seconds as the portal reads them (`1 min 5 s`,
  `60 min`, `0 min`), held to `formatMinutesSeconds` in `contracts/i18n/format-vectors.json`.
- `subscription_price` and `invoice_price`: a subscription's or an invoice's amount in
  the currency the service now names. French writes it as `formatMoney` does
  (`249,00 $ US`, `249,00 $ CA`); English stays `$249.00` (a plan decision).
- `scheduling_admin::WEBHOOK_EVENTS`: the four booking events the webhook form offers,
  as the web portal does. `WebhookEditor::kept_events` names the other events the
  scheduler knows that a webhook already sends; a save keeps them.
- `district_l10n::format::day_month`: `Aug 9`, `9 août`, `1er sept.`.

### Changed

- `contracts/` is synced, every set, to monorepo 43eed5fd6: 21 new mobile fixtures
  (18 decoded by the types this crate already had, three for the account's saved
  language excluded: no desktop screen reads or saves it), `currency` on billing
  subscriptions and invoices, and the deliveries fixture's `success` status. The
  catalogs take the contract's French verbatim: 11 API error sentences
  (« transporteur », « soutien », « prospects », « Web », and « offerte » where the
  catalog had kept « disponible » for two codes), « Appels composés au total »,
  and a help desk ticket's status in the masculine (« Ouvert », « Réglé », « Inconnu »),
  in the wire labels and the help desk's own.
- `format_money` ignores the currency in English, which stays `$249.00`.
- A count the core places in a French sentence was already grouped by
  `district_l10n::format::integer` (`1 500 numéros dans ce compte`); a test now pins it.
- `AnalyticsReport::trend` labels each day in French from its `isoDate` (`9 août`);
  English keeps the service's label (`Aug 9`).
- `carrier_balance` writes a balance with its currency as money (`Balance $12.50`,
  `Solde : 12,50 $ US`), and one without as a number with two decimals.
- A scheduling webhook delivery whose status the vocabulary does not list reads as the
  generic `Other` (`Autre`), never as the status itself.
- `ProviderStatusResponse::provider` is `Option<Option<String>>`, so the `null` the
  service sends with no carrier at all goes back as it came.
- `scripts/sync-contracts.py` can scope a substitution to the files it applies to, for
  a stand-in the server already writes: the number lookup fixture's `+14165550142`
  becomes `+14165550143` there only.

### Fixed

- Saving a webhook, or deleting one, while a webhook's deliveries were open left them
  loading forever: the webhooks were read again and every webhook's deliveries
  dropped, but the open one's were never read again. They are now read beside the
  webhooks, and a webhook that is gone closes its deliveries.

## [4.0.0-beta.5] - 2026-10-14

Two places where the desktop apps showed a stored word or a raw timestamp now read as
labels and dates, in English and in French.

### Added

- `contracts/i18n/` from the service's current localization facts (monorepo 2528233a9):
  the wire vocabulary has 39 categories, up from 31. `WireCategory` names the eight new
  ones (`NumberStatus`, `A2pCampaignType`, `A2pRegistrationStatus`,
  `TollFreeVerificationStatus`, `SipTrunkStatus`, `SchedulingWebhookDeliveryStatus`,
  `SchedulingHostRole`, `SchedulingQuestionType`), and `catalog/wire.toml` has their 26
  labels with reviewed French: the service's own wherever the contract has it, byte for
  byte, and the programme's reviewed French for the ten values the service shows as sent.
- `scripts/sync-contracts.py --sets` brings only the named sets to the server's commit;
  each other set is re-read at the commit `SOURCE.toml` records for it and must come out
  byte for byte as it is here. `SOURCE.toml` now records a commit per set. The fixture
  sets stay at 46e1740, whose newer fixtures this client has no types for yet.

### Changed

- `EventTypeSection::host_rows` and `question_rows` show a host's role and a question's
  type by their labels (`Required`, `Rotation · archived`, `Select · required`; in
  French `Obligatoire`, `Liste déroulante · obligatoire`), and a role or type this build
  does not know as the generic `Other` (`Autre`), never as the stored word. They used to
  show the stored word (`required`, `select · required`) in both languages.
- `DeviceRow::last_active` writes the day through `district_l10n::format` (`Last active
  Aug 15, 2026`, `Dernière activité : 15 août 2026`) instead of the service's raw
  ISO 8601 stamp. The day is the one the stamp falls on in UTC, since the core knows no
  time zone of the computer's; the apps already say the time in local time when they can
  read the stamp. A stamp that is not an instant is still shown as it came.

## [4.0.0-beta.4] - 2026-10-14

The catalogs in Canadian French, for testing French in the desktop apps. English is
unchanged, and no app shows French until it sets `CoreConfig::locale`.

### Changed

- The catalogs carry their reviewed Canadian French (fr-CA, #24): 1,481 entries across
  `crates/district-l10n/catalog/*.toml`, so `district_l10n::FR_COMPLETE` is true. The
  language stays the app's choice (`CoreConfig::locale`), and the apps keep French off.
- The scheduling formatters' French is held by tests to the service's own output: the
  first of a month reads `1er` (`1er août 2026`), the clock is 24-hour with no
  minutes on the hour (`12 sept. 2026, 15 h 04`, `9 h`), and a date range keeps both
  years. They already wrote it this way through `district_l10n::format`; no output
  changed in either language.

### Security

- rustls 0.23.46 in Cargo.lock (#24), for RUSTSEC-2026-0346, -0347, -0348 and -0349,
  which 0.23.45 carries.

## [4.0.0-beta.3] - 2026-10-14

Scheduling administration in the core for both desktop apps, and a presence that no
longer removes a Windows push registration when it goes away.

### Added

- Scheduling administration, native in the core, ported from District AI for iOS and
  district-core-swift 7.0.0-beta.1. Each section is a route,
  `Route::SchedulingAdmin(SchedulingSection)`, with its state in
  `SignedIn::scheduling_admin` (`SchedulingAdmin`) and its events in
  `Event::SchedulingAdmin(SchedulingAdminEvent)`. The per-area API:
  - the overview (`OverviewSection`);
  - bookings and one booking (`BookingsSection`, `BookingDetailSection`: cancel, move,
    hand over);
  - event types and one event type (`EventTypesSection`, `EventTypeSection`: create,
    edit, switch on or off, archive, test email, delete, hosts and routing, questions);
  - working hours and date overrides (`HoursSection`);
  - calendars (`CalendarSection`: Google and Microsoft through a single-use browser
    sign-in, CalDAV through a form, disconnect);
  - the team (`TeamSection`: members, teams and their hosts, archiving an account);
  - developer (`DeveloperSection`: API keys, connected apps and the MCP address,
    webhooks and their deliveries);
  - settings (`SettingsSection`: the booking page and its images, the assistant, the
    member's profile and notifications).

  Every write that removes something is asked once more, every refusal reads as one
  of the web dashboard's sentences, and every word comes from the new catalog
  `catalog/scheduling.toml` (`scheduling_strings`).
- `district-api`: `ApiClient::scheduling_admin` (`POST /api/district/scheduling/admin`
  and its upload route) and `ApiClient::scheduling_sign_in`
  (`GET /api/district/scheduling/sso`, read for its `Location`, never followed).
- `district-model`: the admin RPC's wire types (`SchedulingAdminRequest`,
  `SchedulingAdminReply`, `SchedulingAdminData` and every payload), held strictly to
  the 39 `district-scheduling-*` fixtures.

### Changed

- The presence going away (the setting off, sleep, quitting) unregisters the presence
  alone: `POST devices/unregister` with `{"kind": "desktop"}`, so a Windows push
  registration of the same installation stays. Signing out still removes every kind,
  with no body, through the new `Presence::unregister_all`. A service that predates
  the kind ignores the body and behaves as before.
- Breaking:
  - `Route`, `Event` and `Effect` have new variants (`Route::SchedulingAdmin`,
    `Event::SchedulingAdmin`, `Event::SchedulingAdminAnswered`,
    `Event::SchedulingSignInReady`, `Effect::SchedulingAdmin`,
    `Effect::SchedulingSignIn`), and `SignedIn` a new field, `scheduling_admin`.
  - `DistrictApi` has two new methods, `scheduling_admin` and `scheduling_sign_in`.
  - `ApiClient::unregister_presence` and `PresenceApi::unregister_presence` take the
    kind (`None` for every kind); `Presence` has a new method, `unregister_all`.
  - `BodyKind` has a new variant, `OptionalJson`, which `PushUnregister` uses.

## [4.0.0-beta.2] - 2026-10-13

Three features the iOS and Mac apps have, now in the core for both desktop apps, and the
server's wire vocabulary synced.

### Added

- Reporting AI-generated content, lifted from District AI for Windows
  (`district-ffi/src/report.rs`) so that both apps raise the same report: a support
  request through the support form, from any screen, without navigating.
  - Raise it with `SupportEvent::Report { platform, target, note }` (`ReportTarget`:
    a call, a contact, a conversation event, an AI-written reply, a District HQ
    answer, a meeting's minutes or action items); put it away with
    `SupportEvent::DismissReport`.
  - Read it back with `SupportScreen::report_status` (`ReportStatus`: sending, sent,
    failed) and `SupportScreen::report_refusal`, the sentence to show while the
    member has a support request of their own typed. The dialog's words are
    `ReportDialog`.
  - What the support desk receives is English in every language and names the app
    (`report_message`, `report_subject`, `REPORT_NOTE_LIMIT`); what the member reads
    is translatable.
- Starting a conversation from the inbox: `InboxEvent::Compose(ComposeEvent)` and
  `InboxScreen::compose`, a `ComposeScreen`.
  - A recipient is a contact from the most recent window
    (`COMPOSE_CONTACT_WINDOW`, filtered by name, number or address) or a number or
    address typed in (`ComposeRecipient`); a text message comes first among its
    channels, and an email needs a subject.
  - The first message is sent once; its thread is then found by the message's id
    and opened, its reply going where the service says the thread is reached. No new
    endpoint.
- Managing the numbers a workspace holds; buying a number stays on the web.
  `MarketplaceScreen::admin` (a `NumberAdmin`) and
  `MarketplaceEvent::Numbers(NumberAdminEvent)`, with a new carrier tab
  (`MarketplaceTab::Carrier`).
  - Reapplying a number's routing; releasing it behind a confirmation
    (`NumberConfirmation`), after which the numbers are read again; the billed lookup
    behind a confirmation.
  - On the carrier tab: the carrier accounts' status (`CarrierStatus`), the SIP
    trunks (`SipTrunks`, list and create), the one-time passcode sender on or off
    (`VerifyService`), and the A2P 10DLC and toll-free registrations
    (`A2pForm`, `TollFreeForm`), each behind a confirmation.
  - Each write has its own `NumberWrite`. A write that costs money or cannot be
    undone is offered again after a failure only when the failure proves it did not
    happen.
  - One effect and one event carry every call: `Effect::NumberAdmin` with a
    `NumberCall`, `Event::NumberAdminDone` with a `NumberAnswer`, run by the new
    `DistrictApi::number_call`.
  - `district-api`: ten endpoints and their typed calls (`configure_number`,
    `release_number`, `lookup_number`, `provider_status`, `sip_trunks`,
    `create_sip_trunk`, `verify_service`, `set_verify_service`, `register_a2p`,
    `verify_toll_free`), each in `DESKTOP_ONLY`. The lookup is a read that is never
    repeated: the carrier bills it.
  - `district-model`: their types. No contract fixture records them yet; their
    shapes are the routes'.
- `district-l10n`: two new catalogs, `support.toml` (`support_strings`) and
  `numbers.toml` (`numbers_strings`), and the inbox's new words in `core.toml`.
- `district-l10n`: the wire vocabulary at the server's `46e1740a6`, from 11 categories
  to 31. `WireCategory` names the 20 new ones and `wire_label` labels their values,
  with a category's own fallback where the service has one.

### Changed

- `placeholder_label`: the summary of an unanswered call is now "No answer, no
  conversation took place."; rows stored with the old spelling, an em dash where the
  comma is, read as the same placeholder.
- Breaking: `SupportScreen` has a new field (`reporting`) and `SupportEvent` two new
  variants; `InboxScreen` a new field (`compose`) and `InboxEvent` a new variant;
  `MarketplaceScreen` a new field (`admin`), and `MarketplaceTab` and
  `MarketplaceEvent` new variants; `Effect` and `Event` one new variant each;
  `DistrictApi` a new method (`number_call`); `WireCategory` 20 new variants.
- Breaking: `MarketplaceScreen::read_only_note`, `READ_ONLY` and `READ_ONLY_VIEWER`
  are gone, with the catalog entries `marketplace.read_only` and
  `marketplace.read_only_viewer`: the screen is no longer read only.
  `MarketplaceScreen::scope_note` says what it does instead.

## [4.0.0-beta.1] - 2026-10-13

### Added

- `district-l10n`, a new crate holding every sentence and label the core writes,
  in English and Canadian French. There is no French yet: `FR_COMPLETE` is false
  and the French arm of every accessor carries the English.
  - `Locale` (`En`, `FrCa`) and `Locale::from_tags`: the first of the user's
    preferred languages that the core writes decides (`fr-*` French, `en-*`
    English, any other language passed over); none gives English.
  - `strings`, the accessors generated from `catalog/core.toml`, and `english`,
    the English of each one that takes no argument, as a constant.
  - `api_error_text`: the service's sentence for each of its error codes, from
    `contracts/i18n/api-errors.json`.
  - `wire_label`, `region_long_label` and `placeholder_label`: what a screen shows
    for a value the service stores in English (call status, direction, sentiment,
    disposition, transfer outcome, funnel stage, role, region, and the server's
    placeholders), from `contracts/i18n/wire-vocabulary.json`. A value this build
    does not know reads as "Other", the category's own fallback, or a region's
    code in capitals, never as the stored text turned into words. Adopting it in
    place of the desktop apps' `humanize` changes two English labels to the
    portal's: sentiment `negative` reads "Friction", and transfer status
    `success` reads "Transferred".
  - `format`: money, dates, times, durations, numbers, percentages, lists and
    plural categories, held byte for byte to the service's formatting vectors
    (`contracts/i18n/format-vectors.json`) in both languages.
- `CoreConfig::locale`, the language the core writes in, and `Model::set_locale`
  to change it. One per process. `district_core::Locale` and `district_core::l10n`
  re-export the new crate.
- `format_money`, an amount in cents in a named currency (`CA$249.00`,
  `249,00 $ CA`); with no currency it is `format_cents`, which writes what it
  always has. `district-model`: `currency` on `BillingSubscription` and
  `BillingInvoice`, read when the service names one, which it does not yet.
- `NumberSearchForm::number_types` and `SupportForm::kinds`, the localized
  counterparts of `NUMBER_TYPES` and `KINDS`.
- `contracts/i18n/`, a third set vendored by `scripts/sync-contracts.py`; the
  catalog tools in `tools/l10n/`; `scripts/gen-l10n.py`, which CI runs with
  `--check`.

### Changed

- Breaking: `CoreConfig` has a new field, `locale`. `Locale::En` keeps every
  word the core writes exactly as it was.
- Every sentence and label the core writes comes from `district-l10n`'s catalog,
  in the configured language. The English is unchanged, byte for byte.
- The public string constants (`FAILED_TITLE`, `EMPTY_TITLE` and the rest) keep
  their English values, now taken from the catalog's `english` constants. A
  screen shows the accessor of the same key from `strings`, in the chosen
  language.
- In French, a refusal is never shown in the service's English: a known error
  code reads as the catalog's sentence for it, anything else as the screen's own
  words. In English the service's own sentence is still shown where it wrote one.

## [3.1.1] - 2026-10-13

### Fixed

- `plan_name` names the plan ("Voice Pro") instead of returning the key the
  service stores it under ("VoicePro"). A key one of `PlanTier::ALL` publishes
  reads as its `PlanTier::label`, the name the service's own plan chooser shows;
  any other tier is shown as sent, and a workspace with none still reads "No plan
  on this workspace".

## [3.1.0] - 2026-10-09

### Added

- `SignedIn::no_workspace_message` and `WorkspacesState::CHOOSE_PLAN_MESSAGE`: an
  account with no workspace that is offered the plans (`SignedIn::offers_plans`) is
  told to choose a plan to set one up, not to contact support. Every other state,
  and every app that does not buy in the app, reads `WorkspacesState::message` as
  before.
- Waiting for the workspace a checkout paid for, which the service makes when the
  payment's webhook lands, possibly after its success page shows.
  `PurchaseState::setting_up` says the wait is on: no plans are offered meanwhile,
  so nobody pays twice, and `SignedIn::no_workspace_title` and
  `no_workspace_message` give `WorkspacesState::SETTING_UP_TITLE` and
  `SETTING_UP_MESSAGE`. `WORKSPACE_SETUP_WAITS` (2, 4, 8 and 16 seconds) are the
  waits between lists. When they are over with still no workspace, the plans are
  offered again with `WorkspacesState::CHOOSE_PLAN_AFTER_CHECKOUT_MESSAGE`. A
  failed list, signing out or a new purchase ends the wait.

### Changed

- `Event::EmbeddedClosed` with no workspace open lists the workspaces again
  (`Effect::LoadWorkspaces`), then again after each of `WORKSPACE_SETUP_WAITS`
  while the list is empty (`Effect::Wait`), and opens the workspace checkout made
  as soon as it is listed, without a restart. Only in an app with
  `CoreConfig::in_app_purchases`.

## [3.0.0] - 2026-10-09

### Added

- Buying in the app, for District AI for Windows only, through the service's own
  Stripe checkout and billing page shown inside the app window. Off unless the app
  sets `CoreConfig::in_app_purchases` (see Changed); with it off nothing below
  happens and billing stays read only.
  - `BillingEvent::ChoosePlan(PlanChoice)` with `PlanTier` (the four voice plans,
    by their published keys), `PlanTerm` (monthly or annual) and an optional
    `PromoCode` (taken only in the one shape the checkout reads, refused whole
    otherwise), then `ConfirmPurchase` or `CancelPurchase`; `ManageInApp` for the
    billing page; `DismissPurchaseNotice`. `SignedIn::offers_plans` (purchases on,
    and a role that can change the plan, or no workspace yet) and
    `SignedIn::offers_manage_in_app` say what to show.
  - Each starts the hand-off of 1.1.0's booking pages (S33), with its own `state`:
    the start page opens in a new private view inside the app
    (`Effect::OpenEmbedded` with `EmbeddedView::NewPrivate`), the
    `districtai://handoff` answer the app catches there comes back as
    `Event::HandOffCallback`, as from the browser, and the link is asked for with
    its nonce (`Effect::RequestBillingHandOff`, `Event::BillingHandOffReady`) and
    opened in the same view (`EmbeddedView::Same`). `BillingDestination::next`
    builds the only two destinations the service admits, `/checkout` with `tier`,
    `term`, `promo` and `reason=no-workspace`, or `/dashboard/district/billing`.
  - `UrlOpener::open_embedded`, defaulting to false ("not supported"). Then, or
    on `Event::EmbeddedUnavailable`, the purchase starts again in the system
    browser and `PurchaseState::in_browser` says so. `Event::EmbeddedClosed`
    gives up a start page the closed view held and reads the billing screen again.
  - "Purchases on this computer" (`PurchaseSetting`, `Off` or `SignInEveryTime`,
    the default), read at sign-in (`Effect::ReadPurchaseSetting`,
    `Event::PurchaseSettingRead`), changed with `Event::SetPurchases` and kept with
    `Effect::SavePurchaseSetting`. Off hides every purchase action and drops a
    purchase under way.
  - The words: `PurchaseState`'s constants (the confirmation naming Stripe, the
    in-app note, the browser fallback), `PurchaseSetting::LABEL` and `BODY`, the
    plan and term labels. No price is named; checkout shows them.
  - Each refusal of the hand-off maps to a notice, `invalid_next` among them.
- `district-api`: `ApiClient::billing_hand_off` for `POST /api/district/billing/handoff`,
  `Endpoint::BillingHandOff` (account-scoped, never repeated, on `DESKTOP_ONLY`).
- `district-model`: `BillingHandOffResponse` (the scheduling hand-off's two fields,
  as the service answers both) and `CODE_INVALID_NEXT`.
- `district-host`: the settings file keeps `purchases`, only once it is set, so no
  other app's file changes.

### Changed

- Breaking: `CoreConfig` has a new field, `in_app_purchases`. District AI for Linux
  sets it false, and then every event, effect and view is what 2.0.0 had.
- Breaking: `DistrictApi` has a new required method, `billing_hand_off`.
- Breaking: `Settings` has two new required methods, `purchases` and
  `set_purchases`. `district-host`'s `SettingsFile` implements them, and
  `Preferences` has a new field, `purchases`.
- Breaking: new `Event` variants (`SetPurchases`, `EmbeddedClosed`,
  `PurchaseSettingRead`, `BillingHandOffReady`, `EmbeddedUnavailable`), `Effect`
  variants (`OpenEmbedded`, `RequestBillingHandOff`, `ReadPurchaseSetting`,
  `SavePurchaseSetting`) and `BillingEvent` variants (`ChoosePlan`,
  `ConfirmPurchase`, `CancelPurchase`, `ManageInApp`, `DismissPurchaseNotice`), and
  a new `SignedIn` field, `purchase`.
- `UrlOpener` has a new method, `open_embedded`, with a default, so an existing
  implementation keeps compiling and never shows a page inside the app.

## [2.0.0] - 2026-10-09

### Added

- `district-auth`: the authorize URL names the app's platform (`platform=linux` or
  `platform=windows`, `Platform::wire`), after `redirect_uri`. The service offers
  account creation on its sign-in page to the Windows app only, binding the value to
  the attempt's challenge and state; it reads any other value, or none, as before.
- The live transcript of the call on this desktop, with the semantics of
  district-core-swift 6.0.0's `TranscriptReducer`. Once the call has an id (a placed
  call's from the dial's answer, an answered call's from its ring), the core asks the
  call's workspace socket for it with the new `Effect::WatchTranscript`, and applies the
  `transcript_*` frames that socket delivers for that call to
  `ActiveCall::transcript()`, a `LiveTranscript`: `lines()` in (epoch, index) order with
  their speaker and text, interim lines (`is_final` false) replaced in place by later
  revisions and their finals, `phase()` (`Subscribing`, `Live`, `Reconnecting`,
  `Ended`, `Unavailable`), `is_complete()`, and `final_transcript()`, the full
  transcript read with backoff once the live one ends. `status()`, `speaker_label()` and
  the `LiveTranscript` constants are the words both apps show. Duplicates, gaps (healed
  after `GAP_HEAL` with one subscribe in flight), snapshots in parts, retractions,
  `agent_error`, `rate_limited` and `not_live` (retried only on a call event showing the
  call in progress, at most once per `NOT_LIVE_RETRY`) follow the contract. A frame for
  another call or workspace, one that cannot be read, and one after the call ended
  (except a retraction, which still takes lines off) change nothing.
- `district-model`: `TelemetryEventType` names the five transcript events
  (`TranscriptSnapshot`, `TranscriptSegment`, `TranscriptEnded`, `TranscriptRetracted`,
  `TranscriptError`, and `is_transcript()`), `TelemetryEnvelope::transcript_event()`
  reads their data into `TranscriptEvent` (refusing another `v`, a call id that
  disagrees with the envelope's, and text over `TRANSCRIPT_TEXT_MAX_UTF16`), with the open
  vocabularies `TranscriptSpeaker`, `TranscriptEndReason`, `TranscriptRetractReason` and
  `TranscriptErrorCode`; a segment's text stays out of `Debug`. `TranscriptClientOp`
  writes the client's ops.
- `district-live`: a connection keeps the calls whose transcript it receives
  (`subscribe_transcript`, `unsubscribe_transcript`, `resubscribe_transcript`, on
  `TelemetryConnection` and per workspace on `TelemetryHub`) and sends a
  `transcript.subscribe` for each on every socket it opens, renewals included. An op it
  sends does not count as the server speaking. `is_transient` is public.
- `LiveHub::transcripts()` names the calls whose transcript the sockets are asked for.

### Changed

- Breaking: `TelemetryEventType` gains five variants, so an exhaustive `match` over it
  needs them; `Effect` gains `WatchTranscript`; and `LiveUpdates` gains
  `watch_transcript`, which `LiveHub` implements. The six transcript fixtures are now
  decoded with their typed data in the contract gate, not as envelopes of an unknown
  type.

### Fixed

- `Event::Quitting` saves the open thread's reply when its save is still waiting for
  the typing to stop, and sends every draft write queued behind the one on its way.
  Before, a reply typed in the last two seconds before quitting, or queued behind a
  slow save, was lost.

## [1.2.1] - 2026-10-13

### Fixed

- Billing names the plan as the service's pricing page does (`plan_name`): "Voice Solo",
  "Voice Starter", "Voice Pro" and "Voice Studio", not the tier as the service stores it
  ("VoicePro"). A tier this build does not know is still shown as the service spells it,
  and a workspace with no tier still reads "No plan on this workspace". A backport to the
  1.2 line, for the apps that pin it; nothing an app calls or implements changes.

## [1.2.0] - 2026-10-08

### Changed

- The contract fixtures follow the service's current shapes. The Android set gains nine
  files and loses none: the live call transcript's six frames on the telemetry socket,
  the telemetry token (the service now writes the desktop set's file to both sets, byte
  for byte, because the mobile apps open the same socket), and the two answers of the
  Apple apps' native second sign-in step. The desktop set is unchanged.
- The live transcript's frames decode as `TelemetryEnvelope`s of an event type this
  client does not name (`TelemetryEventType::Unknown`), on purpose: the desktop apps
  show no live transcript, and the core reads nothing again for them, so a call's
  stream of transcript frames costs no requests. Tests hold both to that.
- The two native second-step fixtures are excluded by decision: a desktop signs in
  through the browser, which asks for the second factor itself.

### Removed

- `AiPersona::avatar_recording` (`videoRecording` on the wire). It named a recording of
  avatar calls the service has never made, and the service no longer stores it. A shipped
  build still reads a persona that carries the key, which it ignores. This is a change
  to a public type; no app pins the core yet, so it ships in a minor release.
  `CallSummary::recording_url` stays, always `None`, because the service still sends
  `recordingUrl: null` for older clients that require the key.

## [1.1.0] - 2026-10-08

### Security

- "Manage on the web" binds the sign-in it hands to the browser to the browser the app
  opened. The core first opens the service's hand-off start page
  (`HAND_OFF_START_PATH`) with a fresh `state`; the browser answers through a
  `districtai://handoff` link carrying a one-time nonce that the service also keeps in
  that browser as a short-lived cookie, and the link is asked for with that nonce, so it
  signs in only the browser holding the cookie. A link sent to someone else's browser no
  longer signs that browser in to your account. A `districtai://handoff` link that does
  not answer the hand-off under way is dropped and leaves it waiting. If the browser
  does not answer within ten seconds (`HAND_OFF_CALLBACK_WAIT`), the link is asked for
  unbound, as before, which the service accepts until it requires the binding; if no
  browser took the start page, the hand-off is given up. The `state` and the nonce are
  redacted from `Debug` and never logged.

### Added

- district-auth: `HandOffState`, `HandOffNonce`, `HandOffError`, `HAND_OFF_START_PATH`,
  `HAND_OFF_HOST`, `HAND_OFF_NONCE_LEN`, `is_valid_hand_off_state` and
  `is_valid_hand_off_nonce`.
- district-model: `CODE_INVALID_NONCE` and `CODE_NONCE_REQUIRED`, the codes of the
  service's two 400s for a hand-off's nonce, each shown in words of the app's own.
- district-core: `Event::HandOffCallback`, and `Event::from_link`, which turns a link
  the desktop hands the app into the sign-in's or the hand-off's event by its host, so
  an app routes every `districtai:` link through one call. `HandOffLeg`,
  `HAND_OFF_CALLBACK_WAIT`, and `SchedulingScreen::opening` and
  `SchedulingScreen::minting`.

### Changed

- These change what an app calls or matches on. No app pins the core yet, so they ship
  as a minor release, as the plan for this release set out:
  - `ApiClient::scheduling_hand_off` and `DistrictApi::scheduling_hand_off` take a
    `nonce: Option<&str>`; without one the key is left out of the body, never sent as
    `null`.
  - `Effect::RequestSchedulingHandOff` has a `nonce` field.
  - `SchedulingScreen::opening`, a field, is now `SchedulingScreen::hand_off`, a
    `HandOffLeg`; `opening()` and `minting()` say what the field said.
  - "Manage on the web" now yields `Effect::OpenOneTimeUrl` for the start page and an
    `Effect::Wait`, rather than `Effect::RequestSchedulingHandOff` at once.

## [1.0.0] - 2026-10-08

### Added

- The shared Rust core of the District AI desktop apps, as its own repository:
  district-model, district-api, district-auth, district-live, district-core,
  district-call and district-host, the contract fixtures they are tested against, and
  the scripts that vendor those fixtures and check this repository. It is extracted
  from District AI for Linux 2.1.0
  ([distronode-corporation/district-linux](https://github.com/distronode-corporation/district-linux))
  with the history of every file it holds; a commit that names a pull request names it
  in that repository (`distronode-corporation/district-linux#NN`). District AI for
  Linux and District AI for Windows depend on it by tag.
- `Platform` and `ClientIdentity` in district-model: the app a request comes from is
  named once, by the app, and the crates write it on the wire (the User-Agent, the
  sign-in's platform, the desktop's presence registration and the identity a room is
  joined with). The User-Agent carries the app's version, not the crate's. Linux's
  bytes on the wire are unchanged.
- district-host: what a desktop app keeps on the machine and how it hears the machine
  sleep, on any operating system (the device id, the refresh marker, the settings file
  and the sleep protocol), split out of District AI for Linux's Linux-only crate.
- CI on Windows (`windows-2025`, MSVC) as well as Linux, and a `deny.toml` that judges
  the crates that build only on Windows as strictly as the rest.

### Changed

- The version starts again at 1.0.0 for this repository; it says nothing about the
  apps' own versions.
- The endpoint table's desktop additions are `DESKTOP_ONLY` (they were `LINUX_ONLY`),
  because a desktop app on another system shares them.
