// SPDX-FileCopyrightText: Distronode Corporation
//
// SPDX-License-Identifier: Apache-2.0

//! The fixture manifest: every vendored file accounted for, in each of the three
//! sets (`contracts/fixtures/`, the Android app's set, `contracts/desktop/`, the
//! shapes only this client reads, and `contracts/i18n/`, the service's
//! localization facts).
//!
//! In each set, each fixture is in exactly one of three lists:
//!
//! - implemented ([`IMPLEMENTED`], [`DESKTOP_IMPLEMENTED`]): decoded by a type in
//!   this crate, and held to it by the round trip in `round_trip.rs`.
//! - not yet modelled ([`NOT_YET_MODELLED`], [`DESKTOP_NOT_YET_MODELLED`]): no
//!   type yet. Each list may only shrink: when a type lands, move its fixtures to
//!   the implemented list and lower the list's baseline in the same change.
//! - excluded by decision ([`EXCLUDED_BY_DECISION`],
//!   [`DESKTOP_EXCLUDED_BY_DECISION`]): fixtures of endpoints this client will
//!   not use, each group with the reason.
//!
//! Every list is an explicit list of names, never a pattern, so a fixture that
//! appears or disappears is a named failure here rather than something a rule
//! quietly absorbed. Each set has its own pinned count, so a sync that changes
//! one set cannot be absorbed by the other.

use std::collections::BTreeMap;

use district_model::{
    A2pRegistrationResponse, BlockedContactsResponse, ContactBlockResponse,
    ConversationAssignResponse, ConversationAssignmentsResponse, HqProposalCancelResponse,
    HqVoiceContextResponse, HqVoiceDiscardResponse, HqVoiceEndResponse, HqVoiceTokenResponse,
    MetaWindowResponse, NumberConfigureResponse, NumberLookupResponse, NumberReleaseResponse,
    ProviderStatusResponse, RefusalResponse, SettingsResponse, SettingsSaveResponse,
    SipTrunkCreateResponse, SipTrunksResponse, TollFreeVerificationResponse, VerifyServiceResponse,
    WhatsAppTemplatesResponse, WhatsAppWindowResponse,
};
use district_model::{
    AccountBillingResponse, AiDraftResponse, AnalyticsResponse, CallAnswerResponse,
    CallDeclineResponse, CallDetailResponse, CallHandlingResponse, CallHangUpResponse,
    CallMonitorTokenResponse, CallSummary, CallTakeoverResponse, CallTranscriptResponse,
    CallWhisperResponse, CampaignStatusResponse, ClearIntelResponse, ContactDetailResponse,
    ContactListResponse, ContactMutationResponse, ConversationsResponse, DeskLogoRemovalResponse,
    DeskReplyResponse, DeskSettingsResponse, DeskTicketCreateResponse, DeskTicketResponse,
    DeskTicketStatusResponse, DeskTicketsResponse, DeviceListResponse, DeviceRevokeResponse,
    DialResponse, DraftDeleteResponse, DraftListResponse, DraftResponse, EnrichResponse,
    HqConfirmResponse, HqPromptResponse, KnowledgeCreateResponse, KnowledgeDeleteResponse,
    KnowledgeListResponse, KnowledgeModeResponse, MarkReadResponse, MediaUploadResponse,
    MeetingDetail, MeetingSummary, MemberListResponse, MemberRemovalResponse, MemberResponse,
    MessageThreadResponse, MessagingAccountSaveResponse, MessagingChannelDefaultResponse,
    MessagingDefaultResponse, MessagingMetaResponse, MessagingResponse, MessagingTestResponse,
    NativeRevokeResponse, NumberSearchResponse, OverviewResponse, OwnedNumbersResponse,
    PersonaOptionsResponse, PersonaPreviewTokenResponse, PkceVector, PushRegistrationResponse,
    RenameResponse, RoomTokenResponse, SchedulingEnableResponse, SchedulingHandOffResponse,
    SchedulingStatusResponse, SendMessageResponse, SetupResponse, SupportCloseResponse,
    SupportReplyResponse, SupportRequestCreateResponse, SupportRequestResponse,
    SupportRequestsResponse, TelemetryEnvelope, TelemetryToken, TimelineResponse,
    UnreadCountResponse, UsageHistoryResponse, UsageResponse, VoiceStudioResponse,
    WorkflowListResponse, WorkflowRunsResponse, WorkflowToggleResponse, WorkspaceBillingResponse,
    WorkspaceConfigResponse, WorkspaceListResponse, WorkspaceSaveResponse,
};
use district_model::{
    AccountDeleteResponse, MfaConfirmation, MfaDisableResponse, MfaEnrollment, MfaStatus,
    NativeReauthResponse,
};
use district_model::{
    ConnectionsResponse, ForwardingCheckResponse, SetupLookupRefusal, SetupLookupResponse,
    SetupTestCallResponse,
};

use district_model::{
    SchedulingAdminErrorBody, SchedulingAdminFailure, SchedulingAdminSuccess, SchedulingApiKey,
    SchedulingApiKeyCreated, SchedulingAvailabilityOverride, SchedulingAvailabilityRule,
    SchedulingBooking, SchedulingBookingAnswer, SchedulingBookingPage, SchedulingBranding,
    SchedulingCaldavConnection, SchedulingCalendarSelections, SchedulingCalendarStatus,
    SchedulingEventType, SchedulingHost, SchedulingItems, SchedulingLlmSettings, SchedulingMe,
    SchedulingOauthConnection, SchedulingOk, SchedulingOverrideGroup, SchedulingQuestion,
    SchedulingSlots, SchedulingTeam, SchedulingTestEmail, SchedulingUpcomingBooking,
    SchedulingUploadResult, SchedulingUser, SchedulingUserArchived, SchedulingWebhook,
    SchedulingWebhookCreated, SchedulingWebhookDelivery, SchedulingZoomStatus,
};

use crate::support::{Codec, Set, codec, names_in, read_in, transcript_frame, whisper_frame};

/// One set's accounting, as the tests below read it.
pub struct Manifest {
    /// Which directory.
    pub set: Set,
    /// How many files the directory holds.
    pub expected: usize,
    /// Fixtures decoded by a type.
    pub implemented: &'static [(&'static str, Codec)],
    /// Fixtures with no type yet.
    pub not_yet_modelled: &'static [&'static str],
    /// The length [`not_yet_modelled`](Self::not_yet_modelled) may not exceed.
    pub not_yet_modelled_baseline: usize,
    /// Fixtures never decoded, by decision.
    pub excluded: &'static [Exclusion],
}

/// Every set.
pub const SETS: &[Manifest] = &[
    Manifest {
        set: Set::Android,
        expected: EXPECTED_FIXTURE_COUNT,
        implemented: IMPLEMENTED,
        not_yet_modelled: NOT_YET_MODELLED,
        not_yet_modelled_baseline: NOT_YET_MODELLED_BASELINE,
        excluded: EXCLUDED_BY_DECISION,
    },
    Manifest {
        set: Set::Desktop,
        expected: DESKTOP_EXPECTED_FIXTURE_COUNT,
        implemented: DESKTOP_IMPLEMENTED,
        not_yet_modelled: DESKTOP_NOT_YET_MODELLED,
        not_yet_modelled_baseline: DESKTOP_NOT_YET_MODELLED_BASELINE,
        excluded: DESKTOP_EXCLUDED_BY_DECISION,
    },
    Manifest {
        set: Set::I18n,
        expected: I18N_EXPECTED_FIXTURE_COUNT,
        implemented: &[],
        not_yet_modelled: &[],
        not_yet_modelled_baseline: 0,
        excluded: I18N_EXCLUDED_BY_DECISION,
    },
];

/// Every file in `contracts/fixtures/`.
///
/// Asserted exactly, not as a floor: a floor passes against a directory that lost
/// files, and never notices one the server started recording. When a sync adds a
/// fixture, this fails until the new file is placed in one of the sets below.
pub const EXPECTED_FIXTURE_COUNT: usize = 245;

/// Fixtures decoded by a type in this crate: the fixture's name and the decoder
/// for its type. Sorted by name.
pub const IMPLEMENTED: &[(&str, Codec)] = &[
    // POST /api/district/workspace/a2p: the carrier's answer to an A2P 10DLC registration.
    (
        "district-a2p-registration.json",
        codec::<A2pRegistrationResponse>,
    ),
    // DELETE /api/auth/delete-account: the account deleted, with the support-data erasure's counts.
    (
        "district-account-delete.json",
        codec::<AccountDeleteResponse>,
    ),
    // POST /api/district/messages/draft: a reply written by a model.
    ("district-ai-draft.json", codec::<AiDraftResponse>),
    // GET /api/district/analytics for a workspace with no calls: zeros, and no
    // percentage against a window with nothing in it.
    (
        "district-analytics-new-workspace.json",
        codec::<AnalyticsResponse>,
    ),
    // GET /api/district/analytics.
    ("district-analytics.json", codec::<AnalyticsResponse>),
    // GET /api/billing for an account with no billing set up.
    (
        "district-billing-no-customer.json",
        codec::<AccountBillingResponse>,
    ),
    // GET /api/billing while the payment processor cannot be reached.
    (
        "district-billing-unavailable.json",
        codec::<AccountBillingResponse>,
    ),
    // GET /api/billing: subscriptions, invoices and the account's opaque details.
    ("district-billing.json", codec::<AccountBillingResponse>),
    // POST /api/district/calls/{callId}/answer: the credential to join a call
    // that rang here.
    ("district-call-answer.json", codec::<CallAnswerResponse>),
    // POST /api/district/calls/{callId}/decline: a member declined a call that
    // rang here.
    ("district-call-decline.json", codec::<CallDeclineResponse>),
    // GET /api/district/calls/{callId}: the call log's row for one call.
    ("district-call-detail.json", codec::<CallDetailResponse>),
    // PATCH /api/district/workspace/call-handling: the setting stored, echoed.
    (
        "district-call-handling-patch.json",
        codec::<CallHandlingResponse>,
    ),
    // GET /api/district/workspace/call-handling: who answers, and the ring.
    ("district-call-handling.json", codec::<CallHandlingResponse>),
    // POST /api/district/calls/token with a live call's id: a listen-only
    // credential for the call's room.
    (
        "district-call-monitor-token.json",
        codec::<CallMonitorTokenResponse>,
    ),
    // POST /api/district/calls/{callId}/takeover: the microphone-only
    // credential that takes a live call over from the AI.
    ("district-call-takeover.json", codec::<CallTakeoverResponse>),
    // GET /api/district/calls/{callId}/transcript.
    (
        "district-call-transcript.json",
        codec::<CallTranscriptResponse>,
    ),
    // GET /api/district/calls: the call log, a bare array.
    // POST /api/district/calls/whisper: the note reached the call's room.
    ("district-call-whisper.json", codec::<CallWhisperResponse>),
    ("district-calls.json", codec::<Vec<CallSummary>>),
    // PATCH /api/district/workspace/campaign-status: the campaign paused.
    (
        "district-campaign-pause.json",
        codec::<CampaignStatusResponse>,
    ),
    // GET /api/district/workspace/campaign-status for a campaign never set up.
    (
        "district-campaign-status-empty.json",
        codec::<CampaignStatusResponse>,
    ),
    // GET /api/district/workspace/campaign-status.
    (
        "district-campaign-status.json",
        codec::<CampaignStatusResponse>,
    ),
    // POST /api/district/contacts/clear-intel.
    ("district-clear-intel.json", codec::<ClearIntelResponse>),
    // GET /api/district/connections for a viewer: the rows without `calendar`.
    (
        "district-connections-viewer.json",
        codec::<ConnectionsResponse>,
    ),
    // GET /api/district/connections: the rows and the calendar in use.
    ("district-connections.json", codec::<ConnectionsResponse>),
    // POST /api/district/contacts/block: a caller blocked.
    ("district-contact-block.json", codec::<ContactBlockResponse>),
    // DELETE /api/district/contacts/delete.
    (
        "district-contact-delete.json",
        codec::<ContactMutationResponse>,
    ),
    // GET /api/district/contacts/get, with the number described beside it.
    (
        "district-contact-detail.json",
        codec::<ContactDetailResponse>,
    ),
    // POST /api/district/contacts/block with `block: false`: a caller unblocked.
    (
        "district-contact-unblock.json",
        codec::<ContactBlockResponse>,
    ),
    // PATCH /api/district/contacts/update.
    (
        "district-contact-update.json",
        codec::<ContactMutationResponse>,
    ),
    // GET /api/district/contacts/blocked: every blocked caller.
    (
        "district-contacts-blocked.json",
        codec::<BlockedContactsResponse>,
    ),
    // GET /api/district/contacts: a full row and a sparse, phone-less one.
    ("district-contacts.json", codec::<ContactListResponse>),
    // POST /api/district/conversations/assign naming a Viewer: refused with the
    // code `assignee_is_viewer`.
    (
        "district-conversation-assign-viewer.json",
        codec::<RefusalResponse>,
    ),
    // POST /api/district/conversations/assign: the thread's new owner.
    (
        "district-conversation-assign.json",
        codec::<ConversationAssignResponse>,
    ),
    // GET /api/district/conversations/assignments: every assigned thread.
    (
        "district-conversation-assignments.json",
        codec::<ConversationAssignmentsResponse>,
    ),
    // POST /api/district/conversations/assign with no assignee: unassigned.
    (
        "district-conversation-unassign.json",
        codec::<ConversationAssignResponse>,
    ),
    // GET /api/district/conversations?assignments=1: each thread's owner, or
    // null.
    (
        "district-conversations-assignee.json",
        codec::<ConversationsResponse>,
    ),
    // GET /api/district/conversations?metaChannels=1: the Messenger and
    // Instagram threads too, and each thread's reply options.
    (
        "district-conversations-reply-options.json",
        codec::<ConversationsResponse>,
    ),
    // GET /api/district/conversations: a mixed-channel contact thread and a bare
    // address thread.
    (
        "district-conversations.json",
        codec::<ConversationsResponse>,
    ),
    // DELETE /api/district/desk/logo.
    (
        "district-desk-logo-delete.json",
        codec::<DeskLogoRemovalResponse>,
    ),
    // POST /api/district/desk/logo.
    ("district-desk-logo.json", codec::<DeskSettingsResponse>),
    // PATCH /api/district/desk/settings, the brand name cleared.
    (
        "district-desk-settings-patch.json",
        codec::<DeskSettingsResponse>,
    ),
    // GET /api/district/desk/settings.
    ("district-desk-settings.json", codec::<DeskSettingsResponse>),
    // POST /api/district/desk/tickets.
    (
        "district-desk-ticket-create.json",
        codec::<DeskTicketCreateResponse>,
    ),
    // POST /api/district/desk/tickets/{ticketId}/reply.
    (
        "district-desk-ticket-reply.json",
        codec::<DeskReplyResponse>,
    ),
    // POST /api/district/desk/tickets/{ticketId}/status.
    (
        "district-desk-ticket-status.json",
        codec::<DeskTicketStatusResponse>,
    ),
    // GET /api/district/desk/tickets/{ticketId}: a thread by all three authors.
    ("district-desk-ticket.json", codec::<DeskTicketResponse>),
    // GET /api/district/desk/tickets: a ticket in each state.
    ("district-desk-tickets.json", codec::<DeskTicketsResponse>),
    // POST /api/district/devices/register: a phone's push registration.
    (
        "district-device-register.json",
        codec::<PushRegistrationResponse>,
    ),
    // POST /api/auth/native/devices/revoke: one device signed out.
    ("district-device-revoke.json", codec::<DeviceRevokeResponse>),
    // POST /api/district/devices/unregister.
    (
        "district-device-unregister.json",
        codec::<PushRegistrationResponse>,
    ),
    // GET /api/auth/native/devices: a device of each nullability.
    ("district-devices.json", codec::<DeviceListResponse>),
    // POST /api/district/calls/dial: a call placed, and the credential to join
    // its room. The route's refusals are error envelopes, read by district-api's
    // ErrorDetail, and stay in NOT_YET_MODELLED.
    ("district-dial.json", codec::<DialResponse>),
    // PATCH /api/district/workspace/directory: the whole list replaced.
    (
        "district-directory-patch.json",
        codec::<WorkspaceSaveResponse>,
    ),
    // DELETE /api/district/messages/drafts.
    ("district-draft-delete.json", codec::<DraftDeleteResponse>),
    // GET /api/district/messages/drafts for a thread with no saved reply.
    ("district-draft-null.json", codec::<DraftResponse>),
    // PUT /api/district/messages/drafts.
    ("district-draft-put.json", codec::<DraftResponse>),
    // GET /api/district/messages/drafts for a thread with a saved reply.
    ("district-draft.json", codec::<DraftResponse>),
    // GET /api/district/messages/drafts without a thread: every saved reply.
    ("district-drafts-list.json", codec::<DraftListResponse>),
    // POST /api/district/contacts/enrich: a research run queued.
    ("district-enrich.json", codec::<EnrichResponse>),
    // POST /api/district/setup/forwarding-check: the check started, pending.
    (
        "district-forwarding-check-start.json",
        codec::<ForwardingCheckResponse>,
    ),
    // GET /api/district/setup/forwarding-check: the check passed.
    (
        "district-forwarding-check.json",
        codec::<ForwardingCheckResponse>,
    ),
    // POST /api/district/hq with a prompt: an answer and nothing proposed.
    ("district-hq-answer.json", codec::<HqPromptResponse>),
    // POST /api/district/hq with a confirmation.
    ("district-hq-confirm.json", codec::<HqConfirmResponse>),
    // POST /api/district/hq with a prompt: a change proposed, not applied.
    ("district-hq-pending-write.json", codec::<HqPromptResponse>),
    // POST /api/district/hq/proposals/cancel: a card proposed from voice mode, cancelled.
    (
        "district-hq-proposal-cancel.json",
        codec::<HqProposalCancelResponse>,
    ),
    // POST /api/district/hq/voice-context: the screen was recorded.
    (
        "district-hq-voice-context.json",
        codec::<HqVoiceContextResponse>,
    ),
    // POST /api/district/hq/voice-discard: a session that never started, given back.
    (
        "district-hq-voice-discard.json",
        codec::<HqVoiceDiscardResponse>,
    ),
    // POST /api/district/hq/voice-end: the member's Stop, the session closed.
    ("district-hq-voice-end.json", codec::<HqVoiceEndResponse>),
    // POST /api/district/hq/voice-token refused: this month's voice minutes are used up.
    (
        "district-hq-voice-token-allowance.json",
        codec::<RefusalResponse>,
    ),
    // POST /api/district/hq/voice-token: the credential for one voice session.
    (
        "district-hq-voice-token.json",
        codec::<HqVoiceTokenResponse>,
    ),
    // POST /api/district/workspace/knowledge: the document stored, without its source address.
    (
        "district-knowledge-create.json",
        codec::<KnowledgeCreateResponse>,
    ),
    // DELETE /api/district/workspace/knowledge.
    (
        "district-knowledge-delete.json",
        codec::<KnowledgeDeleteResponse>,
    ),
    // PATCH /api/district/workspace/knowledge-mode.
    (
        "district-knowledge-mode-patch.json",
        codec::<KnowledgeModeResponse>,
    ),
    // GET /api/district/workspace/knowledge-mode.
    (
        "district-knowledge-mode.json",
        codec::<KnowledgeModeResponse>,
    ),
    // GET /api/district/workspace/knowledge: a pasted document and a fetched one.
    ("district-knowledge.json", codec::<KnowledgeListResponse>),
    // POST /api/district/messages/media: an uploaded attachment.
    ("district-media-upload.json", codec::<MediaUploadResponse>),
    // GET /api/district/meetings/{meetingId}: the whole row, no envelope.
    ("district-meeting-detail.json", codec::<MeetingDetail>),
    // GET /api/district/meetings: a bare array, a running and an ended meeting.
    ("district-meetings.json", codec::<Vec<MeetingSummary>>),
    // POST /api/district/workspace/members.
    ("district-member-add.json", codec::<MemberResponse>),
    // DELETE /api/district/workspace/members.
    (
        "district-member-remove.json",
        codec::<MemberRemovalResponse>,
    ),
    // PATCH /api/district/workspace/members.
    ("district-member-role-patch.json", codec::<MemberResponse>),
    // GET /api/district/workspace/members: one member of each role.
    ("district-members.json", codec::<MemberListResponse>),
    // POST /api/district/messages/mark-read.
    ("district-message-mark-read.json", codec::<MarkReadResponse>),
    // POST /api/district/messages/send, the email branch.
    (
        "district-message-send-email.json",
        codec::<SendMessageResponse>,
    ),
    // POST /api/district/messages/send, a text message with an attachment.
    (
        "district-message-send-media.json",
        codec::<SendMessageResponse>,
    ),
    // POST /api/district/messages/send, a WhatsApp template.
    (
        "district-message-send-whatsapp-template.json",
        codec::<SendMessageResponse>,
    ),
    // POST /api/district/messages/send, the text-message branch.
    ("district-message-send.json", codec::<SendMessageResponse>),
    // GET /api/district/messages/{messageId}: the thread a message belongs to.
    (
        "district-message-thread.json",
        codec::<MessageThreadResponse>,
    ),
    // GET /api/district/messages/unread-count.
    (
        "district-messages-unread-count.json",
        codec::<UnreadCountResponse>,
    ),
    // PATCH /api/district/workspace/messaging, `setChannelDefault`.
    (
        "district-messaging-channel-default.json",
        codec::<MessagingChannelDefaultResponse>,
    ),
    // PATCH /api/district/workspace/messaging, `delete`.
    (
        "district-messaging-delete.json",
        codec::<MessagingDefaultResponse>,
    ),
    // PATCH /api/district/workspace/messaging, `meta`.
    (
        "district-messaging-meta.json",
        codec::<MessagingMetaResponse>,
    ),
    // PATCH /api/district/workspace/messaging, `setDefault`.
    (
        "district-messaging-set-default.json",
        codec::<MessagingDefaultResponse>,
    ),
    // POST /api/district/workspace/messaging/test, the credentials refused: an
    // answer with `success: false`, sent with a 200.
    (
        "district-messaging-test-rejected.json",
        codec::<MessagingTestResponse>,
    ),
    // POST /api/district/workspace/messaging/test, the credentials accepted.
    (
        "district-messaging-test.json",
        codec::<MessagingTestResponse>,
    ),
    // GET /api/district/workspace/messaging for a workspace with no account.
    (
        "district-messaging-unmanaged.json",
        codec::<MessagingResponse>,
    ),
    // PATCH /api/district/workspace/messaging with no action: an account saved.
    (
        "district-messaging-upsert.json",
        codec::<MessagingAccountSaveResponse>,
    ),
    // GET /api/district/workspace/messaging: two accounts and Distronode's numbers.
    ("district-messaging.json", codec::<MessagingResponse>),
    // GET /api/district/messages/send: the Messenger or Instagram reply window,
    // closed.
    (
        "district-meta-window-closed.json",
        codec::<MetaWindowResponse>,
    ),
    // GET /api/district/messages/send: the reply window, a person's reply only.
    (
        "district-meta-window-human-agent.json",
        codec::<MetaWindowResponse>,
    ),
    // GET /api/district/messages/send: the reply window, open.
    ("district-meta-window.json", codec::<MetaWindowResponse>),
    // POST /api/auth/mfa/confirm: two-step verification on, with its recovery codes.
    ("district-mfa-confirm.json", codec::<MfaConfirmation>),
    // POST /api/auth/mfa/disable: two-step verification off.
    ("district-mfa-disable.json", codec::<MfaDisableResponse>),
    // POST /api/auth/mfa/enroll: a new authenticator secret, its URI and its QR code.
    ("district-mfa-enroll.json", codec::<MfaEnrollment>),
    // GET /api/auth/mfa: two-step verification on, and the recovery codes left.
    ("district-mfa-status.json", codec::<MfaStatus>),
    // POST /api/auth/native/reauth/sso and /password: a proof for one action.
    ("district-native-reauth.json", codec::<NativeReauthResponse>),
    // POST /api/auth/native/revoke: this installation signing itself out.
    ("district-native-revoke.json", codec::<NativeRevokeResponse>),
    // POST /api/district/workspace/numbers/configure.
    (
        "district-number-configure.json",
        codec::<NumberConfigureResponse>,
    ),
    // GET /api/district/workspace/lookup for a number the carrier does not know.
    (
        "district-number-lookup-invalid.json",
        codec::<NumberLookupResponse>,
    ),
    // GET /api/district/workspace/lookup: the billed carrier lookup.
    ("district-number-lookup.json", codec::<NumberLookupResponse>),
    // POST /api/district/workspace/numbers/release when the charge could not be ended.
    (
        "district-number-release-warnings.json",
        codec::<NumberReleaseResponse>,
    ),
    // POST /api/district/workspace/numbers/release.
    (
        "district-number-release.json",
        codec::<NumberReleaseResponse>,
    ),
    // GET /api/district/workspace/numbers/search: a priced and an unpriced number.
    (
        "district-numbers-search.json",
        codec::<NumberSearchResponse>,
    ),
    // GET /api/district/overview.
    ("district-overview.json", codec::<OverviewResponse>),
    // GET /api/district/workspace/persona/options for a French request.
    (
        "district-persona-options-fr.json",
        codec::<PersonaOptionsResponse>,
    ),
    // GET /api/district/workspace/persona/options.
    (
        "district-persona-options.json",
        codec::<PersonaOptionsResponse>,
    ),
    // PATCH /api/district/workspace/persona.
    (
        "district-persona-patch.json",
        codec::<WorkspaceSaveResponse>,
    ),
    // POST /api/district/workspace/persona/preview-token: an audition's credential.
    (
        "district-persona-preview-token.json",
        codec::<PersonaPreviewTokenResponse>,
    ),
    // The server's own PKCE derivations, test data for sign-in.
    ("district-pkce-vectors.json", codec::<Vec<PkceVector>>),
    // GET /api/district/workspace/provider/numbers with a carrier not answering.
    (
        "district-provider-numbers-partial.json",
        codec::<OwnedNumbersResponse>,
    ),
    // GET /api/district/workspace/provider/numbers.
    (
        "district-provider-numbers.json",
        codec::<OwnedNumbersResponse>,
    ),
    // GET /api/district/workspace/provider/status with no carrier at all.
    (
        "district-provider-status-none.json",
        codec::<ProviderStatusResponse>,
    ),
    // GET /api/district/workspace/provider/status: a managed, a connected and a failing carrier.
    (
        "district-provider-status.json",
        codec::<ProviderStatusResponse>,
    ),
    // PATCH /api/district/workspace/rename.
    ("district-rename.json", codec::<RenameResponse>),
    // POST /api/auth/native/revoke-all: every device signed out.
    ("district-revoke-all.json", codec::<DeviceRevokeResponse>),
    // POST /api/district/calls/token for a viewer: no guest invitation.
    (
        "district-room-token-viewer.json",
        codec::<RoomTokenResponse>,
    ),
    // POST /api/district/calls/token for a meeting room.
    ("district-room-token.json", codec::<RoomTokenResponse>),
    // POST /api/district/workspace/routing-rules: the whole list replaced.
    (
        "district-routing-patch.json",
        codec::<WorkspaceSaveResponse>,
    ),
    // POST /api/district/scheduling/admin when the scheduler refused: a 200.
    (
        "district-scheduling-admin-failure.json",
        codec::<SchedulingAdminFailure>,
    ),
    // The admin route's 400 for parameters its schema refused, by field.
    (
        "district-scheduling-admin-invalid-params.json",
        codec::<SchedulingAdminErrorBody>,
    ),
    // The admin route's 409 for a workspace without booking pages.
    (
        "district-scheduling-admin-not-ready.json",
        codec::<SchedulingAdminErrorBody>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-api-key-created.json",
        codec::<SchedulingAdminSuccess<SchedulingApiKeyCreated>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-api-keys.json",
        codec::<SchedulingAdminSuccess<SchedulingItems<SchedulingApiKey>>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-booking-answers.json",
        codec::<SchedulingAdminSuccess<SchedulingItems<SchedulingBookingAnswer>>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-booking.json",
        codec::<SchedulingAdminSuccess<SchedulingBooking>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-bookings.json",
        codec::<SchedulingAdminSuccess<SchedulingBookingPage>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-branding.json",
        codec::<SchedulingAdminSuccess<SchedulingBranding>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-caldav-connect.json",
        codec::<SchedulingAdminSuccess<SchedulingCaldavConnection>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-calendar-status.json",
        codec::<SchedulingAdminSuccess<SchedulingCalendarStatus>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-calendars.json",
        codec::<SchedulingAdminSuccess<SchedulingCalendarSelections>>,
    ),
    // POST /api/district/scheduling/enable.
    (
        "district-scheduling-enable.json",
        codec::<SchedulingEnableResponse>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-event-type.json",
        codec::<SchedulingAdminSuccess<SchedulingEventType>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-event-types.json",
        codec::<SchedulingAdminSuccess<SchedulingItems<SchedulingEventType>>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-hosts.json",
        codec::<SchedulingAdminSuccess<SchedulingItems<SchedulingHost>>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-llm.json",
        codec::<SchedulingAdminSuccess<SchedulingLlmSettings>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-me.json",
        codec::<SchedulingAdminSuccess<SchedulingMe>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-no-content.json",
        codec::<SchedulingAdminSuccess<SchedulingOk>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-oauth-connections.json",
        codec::<SchedulingAdminSuccess<SchedulingItems<SchedulingOauthConnection>>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-ok.json",
        codec::<SchedulingAdminSuccess<SchedulingOk>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-override-created.json",
        codec::<SchedulingAdminSuccess<SchedulingAvailabilityOverride>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-override-range.json",
        codec::<SchedulingAdminSuccess<SchedulingOverrideGroup>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-overrides.json",
        codec::<SchedulingAdminSuccess<SchedulingItems<SchedulingAvailabilityOverride>>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-question.json",
        codec::<SchedulingAdminSuccess<SchedulingQuestion>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-questions.json",
        codec::<SchedulingAdminSuccess<SchedulingItems<SchedulingQuestion>>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-rule.json",
        codec::<SchedulingAdminSuccess<SchedulingAvailabilityRule>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-rules.json",
        codec::<SchedulingAdminSuccess<SchedulingItems<SchedulingAvailabilityRule>>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-slots.json",
        codec::<SchedulingAdminSuccess<SchedulingSlots>>,
    ),
    // GET /api/district/scheduling/status, the last setup failed.
    (
        "district-scheduling-status-error.json",
        codec::<SchedulingStatusResponse>,
    ),
    // GET /api/district/scheduling/status, never set up.
    (
        "district-scheduling-status-legacy.json",
        codec::<SchedulingStatusResponse>,
    ),
    // GET /api/district/scheduling/status, being set up.
    (
        "district-scheduling-status-provisioning.json",
        codec::<SchedulingStatusResponse>,
    ),
    // GET /api/district/scheduling/status, live.
    (
        "district-scheduling-status-ready.json",
        codec::<SchedulingStatusResponse>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-team.json",
        codec::<SchedulingAdminSuccess<SchedulingTeam>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-teams.json",
        codec::<SchedulingAdminSuccess<SchedulingItems<SchedulingTeam>>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-test-email.json",
        codec::<SchedulingAdminSuccess<SchedulingTestEmail>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-upload.json",
        codec::<SchedulingAdminSuccess<SchedulingUploadResult>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-user-archive.json",
        codec::<SchedulingAdminSuccess<SchedulingUserArchived>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-user-upcoming.json",
        codec::<SchedulingAdminSuccess<SchedulingItems<SchedulingUpcomingBooking>>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-users.json",
        codec::<SchedulingAdminSuccess<Vec<SchedulingUser>>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-webhook-created.json",
        codec::<SchedulingAdminSuccess<SchedulingWebhookCreated>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-webhook-deliveries.json",
        codec::<SchedulingAdminSuccess<SchedulingItems<SchedulingWebhookDelivery>>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-webhooks.json",
        codec::<SchedulingAdminSuccess<SchedulingItems<SchedulingWebhook>>>,
    ),
    // POST /api/district/scheduling/admin, an operation's answer.
    (
        "district-scheduling-zoom-status.json",
        codec::<SchedulingAdminSuccess<SchedulingZoomStatus>>,
    ),
    // POST /api/settings: the account's language saved.
    ("district-settings-save.json", codec::<SettingsSaveResponse>),
    // GET /api/settings for an account that never chose a language: `locale` is null.
    ("district-settings-unset.json", codec::<SettingsResponse>),
    // GET /api/settings.
    ("district-settings.json", codec::<SettingsResponse>),
    // POST /api/district/setup/lookup for a page the service cannot read (422).
    (
        "district-setup-lookup-unreadable.json",
        codec::<SetupLookupRefusal>,
    ),
    // POST /api/district/setup/lookup: a draft read off the website.
    ("district-setup-lookup.json", codec::<SetupLookupResponse>),
    // PATCH /api/district/setup: the state after a save.
    ("district-setup-patch.json", codec::<SetupResponse>),
    // POST /api/district/setup/test-call.
    (
        "district-setup-test-call.json",
        codec::<SetupTestCallResponse>,
    ),
    // GET /api/district/setup.
    ("district-setup.json", codec::<SetupResponse>),
    // POST /api/district/workspace/sip: the trunk created.
    (
        "district-sip-trunk-create.json",
        codec::<SipTrunkCreateResponse>,
    ),
    // GET /api/district/workspace/sip.
    ("district-sip-trunks.json", codec::<SipTrunksResponse>),
    // POST /api/district/support/requests/{key}/close.
    ("district-support-close.json", codec::<SupportCloseResponse>),
    // POST /api/district/support/requests/{key}/reply.
    ("district-support-reply.json", codec::<SupportReplyResponse>),
    // POST /api/district/support/requests, filed.
    (
        "district-support-request-create.json",
        codec::<SupportRequestCreateResponse>,
    ),
    // GET /api/district/support/requests/{key}.
    (
        "district-support-request.json",
        codec::<SupportRequestResponse>,
    ),
    // GET /api/district/support/requests: filed, pending and done.
    (
        "district-support-requests.json",
        codec::<SupportRequestsResponse>,
    ),
    // POST /api/district/telemetry/token: the desktop set's file, which the
    // service also writes here, byte for byte, because every app opens the same
    // socket for the live call transcript.
    ("district-telemetry-token.json", codec::<TelemetryToken>),
    // POST /api/district/workspace/tfv: the carrier's answer to a toll-free verification.
    (
        "district-tfv-submission.json",
        codec::<TollFreeVerificationResponse>,
    ),
    // GET /api/district/timeline: a call's summary and transcript flag, an
    // attachment, an email's subject and a Messenger message.
    ("district-timeline-meta.json", codec::<TimelineResponse>),
    // GET /api/district/timeline, an older page that fills its window.
    ("district-timeline-page.json", codec::<TimelineResponse>),
    // GET /api/district/timeline: messages of each channel and calls, interleaved.
    ("district-timeline.json", codec::<TimelineResponse>),
    // PATCH /api/district/workspace/tools: the allowed tools replaced.
    ("district-tools-patch.json", codec::<WorkspaceSaveResponse>),
    // GET /api/district/workspace/usage for a month with nothing metered.
    ("district-usage-empty.json", codec::<UsageResponse>),
    // GET /api/district/workspace/usage?history=true: months metered for
    // fewer and fewer things.
    ("district-usage-history.json", codec::<UsageHistoryResponse>),
    // GET /api/district/workspace/usage.
    ("district-usage.json", codec::<UsageResponse>),
    // POST /api/district/workspace/verify, switching it off.
    (
        "district-verify-disable.json",
        codec::<VerifyServiceResponse>,
    ),
    // POST /api/district/workspace/verify, switching it on.
    (
        "district-verify-enable.json",
        codec::<VerifyServiceResponse>,
    ),
    // GET /api/district/workspace/verify.
    ("district-verify.json", codec::<VerifyServiceResponse>),
    // GET /api/district/workspace/persona/voice-studio: the Studio, read.
    ("district-voice-studio.json", codec::<VoiceStudioResponse>),
    // GET /api/district/workspace/whatsapp/templates: a positional and a named
    // template.
    (
        "district-whatsapp-templates.json",
        codec::<WhatsAppTemplatesResponse>,
    ),
    // GET /api/district/workspace/whatsapp/window, closed.
    (
        "district-whatsapp-window-closed.json",
        codec::<WhatsAppWindowResponse>,
    ),
    // GET /api/district/workspace/whatsapp/window, open.
    (
        "district-whatsapp-window.json",
        codec::<WhatsAppWindowResponse>,
    ),
    // GET /api/district/workflows/runs: a run of each status.
    ("district-workflow-runs.json", codec::<WorkflowRunsResponse>),
    // PATCH /api/district/workflows.
    (
        "district-workflow-toggle.json",
        codec::<WorkflowToggleResponse>,
    ),
    // GET /api/district/workflows: one that has run and one that has not.
    ("district-workflows.json", codec::<WorkflowListResponse>),
    // GET /api/district/workspace/billing, no plan and nothing metered.
    (
        "district-workspace-billing-null-usage.json",
        codec::<WorkspaceBillingResponse>,
    ),
    // GET /api/district/workspace/billing.
    (
        "district-workspace-billing.json",
        codec::<WorkspaceBillingResponse>,
    ),
    // GET /api/district/workspace/config for a workspace never configured.
    (
        "district-workspace-config-sparse.json",
        codec::<WorkspaceConfigResponse>,
    ),
    // GET /api/district/workspace/config: every section configured.
    (
        "district-workspace-config.json",
        codec::<WorkspaceConfigResponse>,
    ),
    // GET /api/district/workspace/list, with one region not answering.
    (
        "district-workspace-list-partial.json",
        codec::<WorkspaceListResponse>,
    ),
    // GET /api/district/workspace/list.
    (
        "district-workspace-list.json",
        codec::<WorkspaceListResponse>,
    ),
    // One /ws/telemetry frame per event of the live call transcript, which a
    // socket receives only for a call it subscribed to. Each decodes as the
    // envelope and its data as the typed data of its event type, which is how
    // the core reads them into the live transcript of the desktop's active call.
    ("telemetry-event-transcript-ended.json", transcript_frame),
    ("telemetry-event-transcript-error.json", transcript_frame),
    (
        "telemetry-event-transcript-retracted.json",
        transcript_frame,
    ),
    (
        "telemetry-event-transcript-segment-interim.json",
        transcript_frame,
    ),
    ("telemetry-event-transcript-segment.json", transcript_frame),
    ("telemetry-event-transcript-snapshot.json", transcript_frame),
    // The /ws/telemetry frames saying what the voice agent did with a
    // supervisor's note: applied, and not applied with its reason. The data
    // decodes as WhisperAppliedData, which TelemetryEnvelope::whisper_applied
    // reads.
    ("telemetry-event-whisper-applied.json", whisper_frame),
    ("telemetry-event-whisper-not-applied.json", whisper_frame),
];

/// The length [`NOT_YET_MODELLED`] may not exceed, kept equal to it.
///
/// Equal, not merely at least: a baseline with room to spare is a budget for new
/// debt, not a ratchet.
pub const NOT_YET_MODELLED_BASELINE: usize = 7;

/// Fixtures of endpoints this client will use but has no type for yet. Sorted.
///
/// Shrink-only. Nothing may be added here: a new fixture needs a type, or a
/// decision recorded in [`EXCLUDED_BY_DECISION`].
pub const NOT_YET_MODELLED: &[&str] = &[
    "district-dial-dnc.json",
    "district-dial-dormant.json",
    "district-dial-subscription.json",
    "district-enrich-disabled.json",
    "district-member-duplicate.json",
    "district-member-last-agency.json",
    "district-workspace-list-degraded.json",
];

/// A group of fixtures this client deliberately never decodes, and why.
pub struct Exclusion {
    /// Why no type in this crate will ever read these.
    pub reason: &'static str,
    /// The fixtures, sorted.
    pub fixtures: &'static [&'static str],
}

/// Fixtures of endpoints this client will not use, by decision.
pub const EXCLUDED_BY_DECISION: &[Exclusion] = &[
    Exclusion {
        reason: "Sign in with Apple's native sheet and its second step belong to the \
                 Apple apps: `POST /api/auth/native/apple` answering that the account \
                 needs its authenticator code, and `POST /api/auth/native/mfa` trading \
                 the ticket and the code for the grant. A desktop signs in through the \
                 browser, which asks for the second factor itself, and reads the grant \
                 from `POST /api/auth/native/token` (district-auth).",
        fixtures: &[
            "district-native-apple-mfa-required.json",
            "district-native-mfa.json",
        ],
    },
    Exclusion {
        reason: "A message notification's sender name, read by a phone's notification \
                 service before the app runs: `POST /api/auth/native/notify-token` mints \
                 a read-only token for it, and `GET \
                 /api/district/messages/{id}/sender` answers the name. A desktop learns \
                 of a message on its live socket while it runs, already signed in, and \
                 reads the thread with its own session.",
        fixtures: &["district-message-sender.json", "district-notify-token.json"],
    },
    Exclusion {
        reason: "An iPhone's Live Activity for a call: `POST \
                 /api/district/calls/{callId}/live-activity` registering one call \
                 card's update token, and `POST \
                 /api/district/live-activity/start-token` registering the \
                 push-to-start token that lets the service start one. A desktop \
                 shows a call in its own window and has no Live Activities.",
        fixtures: &[
            "district-call-live-activity.json",
            "district-live-activity-start-token.json",
        ],
    },
    Exclusion {
        reason: "Campaign dialling: `POST /api/district/calls/outbound` puts an AI \
                 agent on the line for a list of contacts, and is web-only (the \
                 endpoint table excludes it as `campaign dialling`), and so is \
                 `PATCH /api/district/workspace/campaign-settings`, which saves how \
                 many it dials at a time and what for.",
        fixtures: &[
            "district-calls-outbound.json",
            "district-campaign-settings.json",
        ],
    },
    Exclusion {
        reason: "District HQ by voice's settings (voice, length, pace, language and \
                 microphone), read and saved by the web console. This client never \
                 reads or writes them.",
        fixtures: &[
            "district-hq-voice-settings-put.json",
            "district-hq-voice-settings.json",
        ],
    },
    Exclusion {
        reason: "Workspace settings this client has no screen for, all on the web \
                 dashboard: the email identity (`GET` and `PATCH \
                 /api/district/workspace/email-identity`), the sending domain \
                 (`POST` and `DELETE /api/district/workspace/email-domain`), the \
                 settings calendar disconnect (`POST \
                 /api/district/actions/calendar/disconnect`) and the agent's \
                 picture library (`/api/district/workspace/agent-media`).",
        fixtures: &[
            "district-agent-media-delete.json",
            "district-agent-media-post.json",
            "district-agent-media.json",
            "district-calendar-disconnect.json",
            "district-email-domain-delete.json",
            "district-email-domain-post.json",
            "district-email-identity-patch.json",
            "district-email-identity.json",
        ],
    },
];

/// Every file in `contracts/desktop/`. Asserted exactly, for the same reason as
/// [`EXPECTED_FIXTURE_COUNT`].
pub const DESKTOP_EXPECTED_FIXTURE_COUNT: usize = 14;

/// Desktop fixtures decoded by a type in this crate. Sorted by name.
pub const DESKTOP_IMPLEMENTED: &[(&str, Codec)] = &[
    // POST /api/district/calls/{callId}/hangup.
    ("district-call-hangup.json", codec::<CallHangUpResponse>),
    // POST /api/district/devices/register for a desktop's presence.
    (
        "district-device-register-desktop.json",
        codec::<PushRegistrationResponse>,
    ),
    // POST /api/district/scheduling/handoff.
    (
        "district-scheduling-handoff.json",
        codec::<SchedulingHandOffResponse>,
    ),
    // POST /api/district/telemetry/token.
    ("district-telemetry-token.json", codec::<TelemetryToken>),
    // One /ws/telemetry frame per event type, and both shapes of the two call
    // events that have two producers. The call data stays opaque JSON.
    (
        "telemetry-event-call-ended-row.json",
        codec::<TelemetryEnvelope>,
    ),
    (
        "telemetry-event-call-ended.json",
        codec::<TelemetryEnvelope>,
    ),
    (
        "telemetry-event-call-ring-cancelled.json",
        codec::<TelemetryEnvelope>,
    ),
    (
        "telemetry-event-call-ringing.json",
        codec::<TelemetryEnvelope>,
    ),
    (
        "telemetry-event-call-started-sinch.json",
        codec::<TelemetryEnvelope>,
    ),
    (
        "telemetry-event-call-started.json",
        codec::<TelemetryEnvelope>,
    ),
    (
        "telemetry-event-call-updated.json",
        codec::<TelemetryEnvelope>,
    ),
    (
        "telemetry-event-message-received.json",
        codec::<TelemetryEnvelope>,
    ),
    (
        "telemetry-event-message-sent.json",
        codec::<TelemetryEnvelope>,
    ),
    (
        "telemetry-event-tool-outcome.json",
        codec::<TelemetryEnvelope>,
    ),
];

/// The length [`DESKTOP_NOT_YET_MODELLED`] may not exceed, kept equal to it.
pub const DESKTOP_NOT_YET_MODELLED_BASELINE: usize = 0;

/// Desktop fixtures with no type yet. Empty, and it may only stay empty: the
/// desktop set exists because this client reads those shapes.
pub const DESKTOP_NOT_YET_MODELLED: &[&str] = &[];

/// Desktop fixtures this client never decodes. None.
pub const DESKTOP_EXCLUDED_BY_DECISION: &[Exclusion] = &[];

/// Every file in `contracts/i18n/`.
pub const I18N_EXPECTED_FIXTURE_COUNT: usize = 3;

/// The localization facts. They are not response bodies, so no type here
/// decodes them; `district-l10n`'s tests read each one.
pub const I18N_EXCLUDED_BY_DECISION: &[Exclusion] = &[Exclusion {
    reason: "Not response bodies: the service's error sentences by code, the labels of \
             the wire values a screen shows, and its formatting vectors. district-l10n \
             generates its error table and wire labels from the first two and tests its \
             formatters against the third.",
    fixtures: &[
        "api-errors.json",
        "format-vectors.json",
        "wire-vocabulary.json",
    ],
}];

/// Which list each fixture name appears in, counting repeats: the name, and every
/// list label it was found under.
fn memberships(manifest: &Manifest) -> BTreeMap<&'static str, Vec<&'static str>> {
    let mut sets: BTreeMap<&'static str, Vec<&'static str>> = BTreeMap::new();
    for (name, _) in manifest.implemented {
        sets.entry(name).or_default().push("implemented");
    }
    for name in manifest.not_yet_modelled {
        sets.entry(name).or_default().push("not yet modelled");
    }
    for group in manifest.excluded {
        for name in group.fixtures {
            sets.entry(name).or_default().push("excluded by decision");
        }
    }
    sets
}

#[test]
fn each_corpus_is_exactly_the_size_the_manifest_records() {
    for manifest in SETS {
        let on_disk = names_in(manifest.set);
        assert_eq!(
            on_disk.len(),
            manifest.expected,
            "contracts/{}/ holds {} files, the manifest expects {}. A sync that adds or removes \
             fixtures has to be acknowledged here: update the count and place each new file in \
             a list.",
            manifest.set.dir_name(),
            on_disk.len(),
            manifest.expected,
        );
    }
}

#[test]
fn every_fixture_is_in_exactly_one_list() {
    for manifest in SETS {
        let dir = manifest.set.dir_name();
        let on_disk = names_in(manifest.set);
        let sets = memberships(manifest);
        let unaccounted: Vec<&String> = on_disk
            .iter()
            .filter(|name| !sets.contains_key(name.as_str()))
            .collect();
        assert!(
            unaccounted.is_empty(),
            "these fixtures in contracts/{dir}/ are in no list. Write the type and add them to \
             the implemented list, or record a decision in the excluded list. The not yet \
             modelled list may not grow: {unaccounted:#?}",
        );
        let repeated: Vec<(&&str, &Vec<&str>)> =
            sets.iter().filter(|(_, labels)| labels.len() > 1).collect();
        assert!(
            repeated.is_empty(),
            "these fixtures in contracts/{dir}/ are listed more than once, in one list or \
             across two: {repeated:#?}",
        );
    }
}

#[test]
fn no_list_names_a_fixture_that_is_not_on_disk() {
    for manifest in SETS {
        let on_disk = names_in(manifest.set);
        let stale: Vec<(&str, Vec<&str>)> = memberships(manifest)
            .into_iter()
            .filter(|(name, _)| !on_disk.iter().any(|file| file == name))
            .collect();
        assert!(
            stale.is_empty(),
            "the manifest names fixtures that are not in contracts/{}/. The corpus moved under \
             it: remove them (and lower the not yet modelled baseline if they were listed \
             there): {stale:#?}",
            manifest.set.dir_name(),
        );
    }
}

#[test]
fn the_not_yet_modelled_lists_are_shrink_only() {
    for manifest in SETS {
        assert_eq!(
            manifest.not_yet_modelled.len(),
            manifest.not_yet_modelled_baseline,
            "the not yet modelled list for contracts/{}/ holds {} names against a baseline of \
             {}. If an entry was removed, lower the baseline to match in the same change. The \
             list may never grow: a new fixture needs a type or a recorded decision.",
            manifest.set.dir_name(),
            manifest.not_yet_modelled.len(),
            manifest.not_yet_modelled_baseline,
        );
    }
}

#[test]
fn every_list_is_sorted_and_every_exclusion_says_why() {
    fn assert_sorted(label: &str, names: &[&str]) {
        let mut sorted = names.to_vec();
        sorted.sort_unstable();
        assert_eq!(names, sorted.as_slice(), "{label} is not sorted");
    }
    for manifest in SETS {
        let dir = manifest.set.dir_name();
        let implemented: Vec<&str> = manifest.implemented.iter().map(|(name, _)| *name).collect();
        assert_sorted(&format!("{dir}: implemented"), &implemented);
        assert_sorted(
            &format!("{dir}: not yet modelled"),
            manifest.not_yet_modelled,
        );
        for group in manifest.excluded {
            assert!(
                !group.fixtures.is_empty(),
                "an exclusion group is empty: {}",
                group.reason
            );
            assert!(
                group.reason.trim().len() > 20,
                "an exclusion needs a real reason"
            );
            assert_sorted(group.reason, group.fixtures);
        }
    }
}

#[test]
fn the_three_lists_add_up_to_each_corpus() {
    for manifest in SETS {
        let excluded: usize = manifest
            .excluded
            .iter()
            .map(|group| group.fixtures.len())
            .sum();
        println!(
            "contracts/{}/: {} implemented, {} not yet modelled, {excluded} excluded by decision \
             ({})",
            manifest.set.dir_name(),
            manifest.implemented.len(),
            manifest.not_yet_modelled.len(),
            manifest
                .excluded
                .iter()
                .map(|group| group.fixtures.len().to_string())
                .collect::<Vec<_>>()
                .join(" + "),
        );
        assert_eq!(
            manifest.implemented.len() + manifest.not_yet_modelled.len() + excluded,
            manifest.expected
        );
    }
}

/// The one file the service writes to both sets.
const SHARED_BY_THE_SERVICE: &str = "district-telemetry-token.json";

#[test]
fn the_two_sets_share_no_file_name_but_the_one_the_service_copies() {
    // The desktop set records only what no Android fixture records, so a name in
    // both is a fixture that was copied rather than recorded for this client.
    // The one exception is the service's own: it writes the telemetry token to
    // both sets, byte for byte, because the mobile apps open the same socket.
    let android = names_in(Set::Android);
    let shared: Vec<String> = names_in(Set::Desktop)
        .into_iter()
        .filter(|name| android.contains(name))
        .collect();
    assert_eq!(shared, [SHARED_BY_THE_SERVICE], "in both sets");
    assert_eq!(
        read_in(Set::Android, SHARED_BY_THE_SERVICE),
        read_in(Set::Desktop, SHARED_BY_THE_SERVICE),
        "{SHARED_BY_THE_SERVICE} differs between the sets"
    );
}
