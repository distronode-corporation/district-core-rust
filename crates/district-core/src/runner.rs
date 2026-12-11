// SPDX-FileCopyrightText: Distronode Corporation
//
// SPDX-License-Identifier: Apache-2.0

//! What turns effects into events: the runner, and the ten things it runs them
//! against.
//!
//! Every outside dependency is a trait, so the whole loop runs in a test with
//! fakes and a paused clock. The app supplies real implementations: the API
//! client, the sign-in adapter, the live updates hub and the presence from this
//! crate ([`ApiClient`](district_api::ApiClient) implements [`DistrictApi`],
//! [`NativeAuth`](crate::NativeAuth) implements [`Auth`],
//! [`LiveHub`](crate::LiveHub) implements [`LiveUpdates`] and
//! [`DesktopPresence`](crate::DesktopPresence) implements
//! [`Presence`](crate::Presence)), the call engine from `district-call`, a
//! settings store, the desktop's way of opening a URL, its notifications, its
//! ringtone and window, and [`TokioClock`].

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::Poll;
use std::time::Duration;

use district_api::{ApiError, ConversationsQuery, TokenError};
use district_auth::{AccessClaims, DrainReport, SignOutReport};
use district_l10n::Locale;
use district_model::{
    AccountBillingResponse, AiDraftResponse, AnalyticsRange, AnalyticsResponse,
    BillingHandOffResponse, BlockTarget, BlockedContactsResponse, CallDetailResponse,
    CallMonitorTokenResponse, CallSummary, CallTakeoverResponse, CallTranscriptResponse,
    CallWhisperResponse, CampaignStatusResponse, ClearIntelResponse, ContactBlockResponse,
    ContactDetailResponse, ContactListResponse, ContactMutationResponse,
    ConversationAssignResponse, ConversationsResponse, CreateContactRequest,
    DeskLogoRemovalResponse, DeskReplyResponse, DeskSettingsPatch, DeskSettingsResponse,
    DeskTicketCreateResponse, DeskTicketDraft, DeskTicketResponse, DeskTicketStatus,
    DeskTicketStatusResponse, DeskTicketsResponse, DeviceListResponse, DeviceRevokeResponse,
    DraftDeleteResponse, DraftListResponse, DraftResponse, DraftSaveRequest, EnrichResponse,
    HqConfirmResponse, HqPendingWrite, HqPromptResponse, HqProposalCancelResponse, HqTurn,
    HqVoiceContextResponse, HqVoiceDiscardResponse, HqVoiceEndResponse, HqVoiceProposal,
    HqVoiceScreen, HqVoiceTokenResponse, LiveCallId, MarkReadResponse, MediaUploadResponse,
    MeetRoomName, MeetingDetail, MeetingSummary, MessageSearchResponse, MessageThreadResponse,
    NumberSearch, NumberSearchResponse, OverviewResponse, OwnedNumbersResponse, RoomTokenResponse,
    SETTINGS_LANGUAGE_ENGLISH, SETTINGS_LANGUAGE_FRENCH, SchedulingEnableResponse,
    SchedulingHandOffResponse, SchedulingStatusResponse, SendMessageRequest, SendMessageResponse,
    SettingsSaveResponse, SetupResponse, SupportCloseResponse, SupportReplyResponse,
    SupportRequestCreateResponse, SupportRequestDraft, SupportRequestResponse,
    SupportRequestsResponse, ThreadRef, TimelineCursor, TimelineResponse, UnreadCountResponse,
    UpdateContactRequest, UsageHistoryResponse, UsageResponse, WhatsAppTemplatesResponse,
    WhatsAppWindowResponse, WorkflowListResponse, WorkflowRunsResponse, WorkflowToggleResponse,
    WorkspaceBillingResponse, WorkspaceListResponse,
};
use district_model::{
    AvailabilityResponse, CallAnswerResponse, CallDeclineResponse, CallHandlingPatch,
    CallHandlingResponse, CallHangUpResponse, DialResponse, DirectoryEntry,
    KnowledgeCreateResponse, KnowledgeDeleteResponse, KnowledgeDocumentDraft,
    KnowledgeListResponse, KnowledgeMode, KnowledgeModeResponse, MemberListResponse,
    MemberRemovalResponse, MemberResponse, MemberRole, MessagingAccountSave,
    MessagingAccountSaveResponse, MessagingChannelDefaultResponse, MessagingCreatorCell,
    MessagingCredentials, MessagingDefaultResponse, MessagingDelete, MessagingMetaResponse,
    MessagingResponse, MessagingSetChannelDefault, MessagingSetDefault, MessagingTestResponse,
    PersonaOptionsResponse, PersonaPatch, PersonaPreviewForm, PersonaPreviewTokenResponse,
    RenameResponse, RoutingRule, VoiceStudioResponse, WorkspaceConfigResponse,
    WorkspaceSaveResponse,
};
use district_model::{
    Credential, MetaWindowResponse, MfaConfirmation, MfaEnrollment, MfaStatus, ReauthAction,
    SchedulingAdminReply, SchedulingAdminRequest, SchedulingSecret,
};

use district_model::{
    ConnectionsResponse, ForwardingCheckMode, ForwardingCheckResponse, SetupLookupResponse,
    SetupStep, SetupStepState, SetupTestCallResponse,
};
use serde_json::{Map, Value};

use crate::account_security::ReauthProof;
use crate::contacts::{ContactWrite, ContactWritten};
use crate::hq_voice::{HQ_VOICE_RELEASE_TIMEOUT, HqVoiceSessionId};
use crate::live::Notification;
use crate::media::CallEngine;
use crate::model::{Effect, Event, Ticket};
use crate::number_admin::{NumberAnswer, NumberCall};
use crate::presence::Presence;
use crate::purchase::{EmbeddedView, PurchaseSetting};
use crate::scheduling::SCHEDULING_WEB_PATH;
use crate::session::{RestoreError, SignInError, SignedInSession};
use crate::settings::{MemberWrite, MessagingWrite};
use crate::transcript::TranscriptWatch;

/// What a restore or a sign-in means for the saved reads (see
/// [`district_api::offline`]). ⛔ One account is never shown another's.
///
/// Decided here, outside the generic runner, so the runner's code is the same
/// straight line for every API it is built over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavedReadsStep<'a> {
    /// Leave them: the session is intact, but the refresh cannot leave the
    /// machine, so its copies are what the app shows offline.
    Keep,
    /// Forget them: the session is over, or cannot be read.
    Forget,
    /// The session restored is this account's: the saved reads are its own.
    Own(&'a str),
    /// A new sign-in: start with nothing saved, owned by this account.
    Restart(&'a str),
}

impl<'a> SavedReadsStep<'a> {
    /// After a restore of the stored session.
    pub fn after_restore(result: &'a Result<AccessClaims, RestoreError>) -> Self {
        match result {
            Ok(claims) => Self::Own(&claims.user_id),
            Err(RestoreError::Token(TokenError::RetryLater(_))) => Self::Keep,
            Err(
                RestoreError::Token(TokenError::SignInRequired(_)) | RestoreError::UnreadableToken,
            ) => Self::Forget,
        }
    }

    /// After a sign-in completed, or failed (which changes nothing).
    pub fn after_sign_in(result: &'a Result<SignedInSession, SignInError>) -> Self {
        match result {
            Ok(session) => Self::Restart(&session.claims.user_id),
            Err(_) => Self::Keep,
        }
    }
}

/// The District AI API, as far as the app's screens use it.
pub trait DistrictApi: Send + Sync {
    /// Forgets every saved read (see [`district_api::offline`]). The runner calls
    /// it on every sign-out, once the session is gone. An API that keeps nothing
    /// has nothing to forget, which is the default.
    fn clear_saved_reads(&self) {}

    /// A session for `user_id` is in use: the saved reads are that account's
    /// from now on (see [`district_api::ApiClient::own_saved_reads`]). The runner
    /// calls it after every restore and every sign-in. Nothing by default.
    fn own_saved_reads(&self, _user_id: &str) {}

    /// When the oldest saved copy that answered a read was saved, in Unix epoch
    /// milliseconds, or `None` when no saved copy is in use, which any answer
    /// from the service makes so (see
    /// [`district_api::ApiClient::showing_saved_since`]). The runner hands it on
    /// as [`EffectRunner::showing_saved_since`]. An API that keeps nothing never
    /// answers from a saved copy, so the default is `None`.
    fn showing_saved_since(&self) -> Option<i64> {
        None
    }

    /// Carries out what a restore or a sign-in means for the saved reads. The
    /// runner calls it; an implementation keeps this default.
    fn saved_reads_step(&self, step: SavedReadsStep<'_>) {
        match step {
            SavedReadsStep::Keep => {}
            SavedReadsStep::Forget => self.clear_saved_reads(),
            SavedReadsStep::Own(user_id) => self.own_saved_reads(user_id),
            SavedReadsStep::Restart(user_id) => {
                self.clear_saved_reads();
                self.own_saved_reads(user_id);
            }
        }
    }

    /// The workspace list.
    fn workspace_list(
        &self,
    ) -> impl Future<Output = Result<WorkspaceListResponse, ApiError>> + Send;
    /// One workspace's overview.
    fn overview(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<OverviewResponse, ApiError>> + Send;
    /// One workspace's setup status.
    fn setup_status(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<SetupResponse, ApiError>> + Send;
    /// The setup wizard's save: step states and business facts sections.
    fn save_setup(
        &self,
        workspace_id: &str,
        steps: &[(SetupStep, SetupStepState)],
        business_facts: Option<&Map<String, Value>>,
    ) -> impl Future<Output = Result<SetupResponse, ApiError>> + Send;
    /// A draft of the business's facts from its website.
    fn look_up_website(
        &self,
        workspace_id: &str,
        website_url: &str,
        locale: Locale,
    ) -> impl Future<Output = Result<SetupLookupResponse, ApiError>> + Send;
    /// Has the receptionist call the owner's phone.
    fn place_test_call(
        &self,
        workspace_id: &str,
        phone: &str,
    ) -> impl Future<Output = Result<SetupTestCallResponse, ApiError>> + Send;
    /// The latest call forwarding check.
    fn forwarding_check(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<ForwardingCheckResponse, ApiError>> + Send;
    /// Starts a call forwarding check.
    fn start_forwarding_check(
        &self,
        workspace_id: &str,
        business_line: &str,
        mode: ForwardingCheckMode,
    ) -> impl Future<Output = Result<ForwardingCheckResponse, ApiError>> + Send;
    /// The workspace's connections.
    fn connections(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<ConnectionsResponse, ApiError>> + Send;
    /// The installations signed in to the account.
    fn devices(&self) -> impl Future<Output = Result<DeviceListResponse, ApiError>> + Send;
    /// Signs one installation out.
    fn revoke_device(
        &self,
        device_id: &str,
    ) -> impl Future<Output = Result<DeviceRevokeResponse, ApiError>> + Send;
    /// Signs every installation out, this one included.
    fn revoke_all_devices(
        &self,
    ) -> impl Future<Output = Result<DeviceRevokeResponse, ApiError>> + Send;
    /// Whether two-step verification is on.
    fn mfa_status(&self) -> impl Future<Output = Result<MfaStatus, ApiError>> + Send;
    /// Starts two-step verification: a new secret.
    fn mfa_enroll(&self) -> impl Future<Output = Result<MfaEnrollment, ApiError>> + Send;
    /// Turns two-step verification on with `code`.
    fn mfa_confirm(
        &self,
        code: &Credential,
    ) -> impl Future<Output = Result<MfaConfirmation, ApiError>> + Send;
    /// Turns two-step verification off.
    fn mfa_disable(&self) -> impl Future<Output = Result<(), ApiError>> + Send;
    /// A fresh re-authentication for `action`. Answers the seconds the proof
    /// stands.
    fn reauthenticate(
        &self,
        action: ReauthAction,
        proof: &ReauthProof,
    ) -> impl Future<Output = Result<i64, ApiError>> + Send;
    /// Deletes the account. Answers whether a vendor's erasure is pending.
    fn delete_account(
        &self,
        confirmation: &str,
    ) -> impl Future<Output = Result<bool, ApiError>> + Send;
    /// The inbox's threads.
    fn conversations(
        &self,
        workspace_id: &str,
        query: ConversationsQuery,
    ) -> impl Future<Output = Result<ConversationsResponse, ApiError>> + Send;
    /// One page of a thread's history, Messenger and Instagram messages in it
    /// with `meta_channels`.
    fn timeline(
        &self,
        workspace_id: &str,
        thread: &ThreadRef,
        older_than: Option<&TimelineCursor>,
        meta_channels: bool,
    ) -> impl Future<Output = Result<TimelineResponse, ApiError>> + Send;
    /// How many messages nobody has read, Messenger and Instagram messages
    /// counted with `meta_channels`.
    fn unread_count(
        &self,
        workspace_id: &str,
        meta_channels: bool,
    ) -> impl Future<Output = Result<UnreadCountResponse, ApiError>> + Send;
    /// Messages whose text or subject contains `query`.
    fn search_messages(
        &self,
        workspace_id: &str,
        query: &str,
    ) -> impl Future<Output = Result<MessageSearchResponse, ApiError>> + Send;
    /// The thread a message belongs to, a Messenger or Instagram message's
    /// with `meta_channels`.
    fn message_thread(
        &self,
        workspace_id: &str,
        message_id: &str,
        meta_channels: bool,
    ) -> impl Future<Output = Result<MessageThreadResponse, ApiError>> + Send;
    /// Gives a thread to a member, or takes it back with `None`. Sent once.
    fn assign_conversation(
        &self,
        workspace_id: &str,
        thread_key: &str,
        assignee_email: Option<&str>,
    ) -> impl Future<Output = Result<ConversationAssignResponse, ApiError>> + Send;
    /// Whether free-form WhatsApp text may go to `to` now, and from which
    /// sender.
    fn whatsapp_window(
        &self,
        workspace_id: &str,
        to: &str,
    ) -> impl Future<Output = Result<WhatsAppWindowResponse, ApiError>> + Send;
    /// A WhatsApp sender's templates.
    fn whatsapp_templates(
        &self,
        workspace_id: &str,
        sender_id: &str,
    ) -> impl Future<Output = Result<WhatsAppTemplatesResponse, ApiError>> + Send;
    /// The Messenger or Instagram reply window for the customer `to` on
    /// `channel`.
    fn meta_window(
        &self,
        workspace_id: &str,
        channel: &str,
        to: &str,
    ) -> impl Future<Output = Result<MetaWindowResponse, ApiError>> + Send;
    /// Sends a message. Billed; sent once.
    fn send_message(
        &self,
        workspace_id: &str,
        message: &SendMessageRequest,
    ) -> impl Future<Output = Result<SendMessageResponse, ApiError>> + Send;
    /// Marks a thread read.
    fn mark_read(
        &self,
        workspace_id: &str,
        thread: &ThreadRef,
    ) -> impl Future<Output = Result<MarkReadResponse, ApiError>> + Send;
    /// Uploads an image to attach.
    fn upload_media(
        &self,
        workspace_id: &str,
        file_name: &str,
        mime_type: &str,
        bytes: Vec<u8>,
    ) -> impl Future<Output = Result<MediaUploadResponse, ApiError>> + Send;
    /// The member's saved reply on a thread.
    fn draft(
        &self,
        workspace_id: &str,
        thread_key: &str,
    ) -> impl Future<Output = Result<DraftResponse, ApiError>> + Send;
    /// Every reply the member has saved.
    fn drafts(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<DraftListResponse, ApiError>> + Send;
    /// Saves a reply.
    fn save_draft(
        &self,
        workspace_id: &str,
        draft: &DraftSaveRequest,
    ) -> impl Future<Output = Result<DraftResponse, ApiError>> + Send;
    /// Deletes a saved reply.
    fn delete_draft(
        &self,
        workspace_id: &str,
        thread_key: &str,
    ) -> impl Future<Output = Result<DraftDeleteResponse, ApiError>> + Send;
    /// Has a model write a reply. Billed.
    fn generate_ai_draft(
        &self,
        workspace_id: &str,
        thread: &ThreadRef,
    ) -> impl Future<Output = Result<AiDraftResponse, ApiError>> + Send;
    /// One page of the call log.
    fn calls(
        &self,
        workspace_id: &str,
        limit: u32,
        offset: u32,
    ) -> impl Future<Output = Result<Vec<CallSummary>, ApiError>> + Send;
    /// One call.
    fn call_detail(
        &self,
        workspace_id: &str,
        call_id: &str,
    ) -> impl Future<Output = Result<CallDetailResponse, ApiError>> + Send;
    /// One call's transcript.
    fn call_transcript(
        &self,
        workspace_id: &str,
        call_id: &str,
    ) -> impl Future<Output = Result<CallTranscriptResponse, ApiError>> + Send;
    /// A listen-only credential for the live call `call_id`'s room, and the
    /// media server that holds it.
    fn monitor_call(
        &self,
        call_id: &LiveCallId,
    ) -> impl Future<Output = Result<CallMonitorTokenResponse, ApiError>> + Send;
    /// The credential that takes the live call `call_id` over from the AI.
    /// Sent once.
    fn take_over_call(
        &self,
        workspace_id: &str,
        call_id: &LiveCallId,
    ) -> impl Future<Output = Result<CallTakeoverResponse, ApiError>> + Send;
    /// Sends `whisper`, one note, to the AI on the live call `call_id`. Sent
    /// once: the AI would act on a repeat.
    fn call_whisper(
        &self,
        workspace_id: &str,
        call_id: &LiveCallId,
        whisper: &str,
    ) -> impl Future<Output = Result<CallWhisperResponse, ApiError>> + Send;
    /// One page of contacts.
    fn contacts(
        &self,
        workspace_id: &str,
        limit: u32,
        offset: u32,
    ) -> impl Future<Output = Result<ContactListResponse, ApiError>> + Send;
    /// One contact.
    fn contact(
        &self,
        workspace_id: &str,
        contact_id: &str,
    ) -> impl Future<Output = Result<ContactDetailResponse, ApiError>> + Send;
    /// The blocked callers.
    fn blocked_contacts(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<BlockedContactsResponse, ApiError>> + Send;
    /// Creates a contact.
    fn create_contact(
        &self,
        workspace_id: &str,
        contact: &CreateContactRequest,
    ) -> impl Future<Output = Result<ContactMutationResponse, ApiError>> + Send;
    /// Changes a contact.
    fn update_contact(
        &self,
        workspace_id: &str,
        change: &UpdateContactRequest,
    ) -> impl Future<Output = Result<ContactMutationResponse, ApiError>> + Send;
    /// Deletes a contact.
    fn delete_contact(
        &self,
        workspace_id: &str,
        contact_id: &str,
    ) -> impl Future<Output = Result<ContactMutationResponse, ApiError>> + Send;
    /// Starts research on a contact. Billed.
    fn enrich_contact(
        &self,
        workspace_id: &str,
        contact_id: &str,
    ) -> impl Future<Output = Result<EnrichResponse, ApiError>> + Send;
    /// Deletes a contact's research.
    fn clear_contact_intel(
        &self,
        workspace_id: &str,
        contact_id: &str,
    ) -> impl Future<Output = Result<ClearIntelResponse, ApiError>> + Send;
    /// Blocks or unblocks a caller.
    fn set_contact_blocked(
        &self,
        workspace_id: &str,
        target: &BlockTarget,
        blocked: bool,
    ) -> impl Future<Output = Result<ContactBlockResponse, ApiError>> + Send;
    /// District HQ's answer to `prompt`, after the conversation in `history`. A
    /// billed model run; sent once.
    fn hq_prompt(
        &self,
        workspace_id: &str,
        prompt: &str,
        history: &[HqTurn],
    ) -> impl Future<Output = Result<HqPromptResponse, ApiError>> + Send;
    /// Applies the change `proposal` describes. Sent once.
    fn hq_confirm(
        &self,
        workspace_id: &str,
        proposal: &HqPendingWrite,
    ) -> impl Future<Output = Result<HqConfirmResponse, ApiError>> + Send;
    /// The credential of an HQ voice session speaking `locale`, after the
    /// conversation in `history`. Billed; sent once.
    fn hq_voice_token(
        &self,
        workspace_id: &str,
        locale: Locale,
        history: &[HqTurn],
    ) -> impl Future<Output = Result<HqVoiceTokenResponse, ApiError>> + Send;
    /// Applies the change the voice agent proposed in `proposal`. Sent once.
    fn hq_confirm_voice(
        &self,
        workspace_id: &str,
        proposal: &HqVoiceProposal,
    ) -> impl Future<Output = Result<HqConfirmResponse, ApiError>> + Send;
    /// Cancels the change the voice agent proposed as `proposal_id`. Sent
    /// once.
    fn hq_proposal_cancel(
        &self,
        workspace_id: &str,
        proposal_id: &str,
    ) -> impl Future<Output = Result<HqProposalCancelResponse, ApiError>> + Send;
    /// Ends the HQ voice session `session_id`, whose room was joined. Sent
    /// once; a lost one is not tried again.
    fn hq_voice_end(
        &self,
        workspace_id: &str,
        session_id: &str,
    ) -> impl Future<Output = Result<HqVoiceEndResponse, ApiError>> + Send;
    /// Gives back the HQ voice session `session_id`, whose room was never
    /// joined. Sent once; a lost one is not tried again.
    fn hq_voice_discard(
        &self,
        workspace_id: &str,
        session_id: &str,
    ) -> impl Future<Output = Result<HqVoiceDiscardResponse, ApiError>> + Send;
    /// Reports `screen` to the voice session in `room_name`, for the voice
    /// agent to read. Sent once; the next report replaces a lost one.
    fn hq_voice_context(
        &self,
        workspace_id: &str,
        room_name: &str,
        screen: &HqVoiceScreen,
    ) -> impl Future<Output = Result<HqVoiceContextResponse, ApiError>> + Send;
    /// Call analytics over `range`.
    fn analytics(
        &self,
        workspace_id: &str,
        range: AnalyticsRange,
    ) -> impl Future<Output = Result<AnalyticsResponse, ApiError>> + Send;
    /// This month's metered usage.
    fn usage(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<UsageResponse, ApiError>> + Send;
    /// The last `months` months of metered usage.
    fn usage_history(
        &self,
        workspace_id: &str,
        months: u32,
    ) -> impl Future<Output = Result<UsageHistoryResponse, ApiError>> + Send;
    /// Numbers for sale matching `search`.
    fn number_search(
        &self,
        workspace_id: &str,
        search: &NumberSearch,
    ) -> impl Future<Output = Result<NumberSearchResponse, ApiError>> + Send;
    /// The numbers the workspace holds.
    fn owned_numbers(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<OwnedNumbersResponse, ApiError>> + Send;
    /// A call managing a held number or the carrier account. The answer is the
    /// [`NumberAnswer`] variant of `call`.
    fn number_call(
        &self,
        workspace_id: &str,
        call: &NumberCall,
    ) -> impl Future<Output = Result<NumberAnswer, ApiError>> + Send;
    /// The workspace's plan.
    fn workspace_billing(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<WorkspaceBillingResponse, ApiError>> + Send;
    /// The account's subscriptions and invoices.
    fn account_billing(
        &self,
    ) -> impl Future<Output = Result<AccountBillingResponse, ApiError>> + Send;
    /// Tells the account which language the app shows: `locale` is
    /// [`SETTINGS_LANGUAGE_FRENCH`](district_model::SETTINGS_LANGUAGE_FRENCH) or
    /// [`SETTINGS_LANGUAGE_ENGLISH`](district_model::SETTINGS_LANGUAGE_ENGLISH).
    fn save_language(
        &self,
        locale: &'static str,
    ) -> impl Future<Output = Result<SettingsSaveResponse, ApiError>> + Send;
    /// The workflows.
    fn workflows(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<WorkflowListResponse, ApiError>> + Send;
    /// A page of a workflow's runs.
    fn workflow_runs(
        &self,
        workspace_id: &str,
        workflow_id: &str,
        limit: u32,
        offset: u32,
    ) -> impl Future<Output = Result<WorkflowRunsResponse, ApiError>> + Send;
    /// Turns a workflow on or off. Sent once.
    fn set_workflow_active(
        &self,
        workspace_id: &str,
        workflow_id: &str,
        active: bool,
    ) -> impl Future<Output = Result<WorkflowToggleResponse, ApiError>> + Send;
    /// The outbound campaign's state.
    fn campaign_status(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<CampaignStatusResponse, ApiError>> + Send;
    /// Resumes or pauses the outbound campaign. Sent once.
    fn set_campaign_enabled(
        &self,
        workspace_id: &str,
        enabled: bool,
    ) -> impl Future<Output = Result<CampaignStatusResponse, ApiError>> + Send;
    /// Where the booking pages stand.
    fn scheduling_status(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<SchedulingStatusResponse, ApiError>> + Send;
    /// Turns booking pages on. Sent once.
    fn enable_scheduling(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<SchedulingEnableResponse, ApiError>> + Send;
    /// A link that signs the browser in to manage booking pages, landing on
    /// `next`, bound by `nonce` to the browser that answered with it, or
    /// unbound without one. A credential; sent once.
    fn scheduling_hand_off(
        &self,
        workspace_id: &str,
        next: Option<&str>,
        nonce: Option<&str>,
    ) -> impl Future<Output = Result<SchedulingHandOffResponse, ApiError>> + Send;
    /// One request of the booking scheduler's administration: an operation of
    /// the service's catalog, or an image. A write is sent once.
    fn scheduling_admin(
        &self,
        workspace_id: &str,
        request: &SchedulingAdminRequest,
    ) -> impl Future<Output = Result<SchedulingAdminReply, ApiError>> + Send;
    /// A link that signs the browser in to the scheduler itself, landing on
    /// `next`: the start of a calendar connection. A credential; sent once.
    fn scheduling_sign_in(
        &self,
        workspace_id: &str,
        next: &str,
    ) -> impl Future<Output = Result<SchedulingSecret, ApiError>> + Send;
    /// A link that signs a browser in to the checkout or the billing page,
    /// landing on `next` (built by
    /// [`BillingDestination::next`](crate::BillingDestination::next)), bound by
    /// `nonce` to the view or browser that answered with it, and recording
    /// `workspace_id` when one is open. A credential; sent once.
    fn billing_hand_off(
        &self,
        workspace_id: Option<&str>,
        next: &str,
        nonce: Option<&str>,
    ) -> impl Future<Output = Result<BillingHandOffResponse, ApiError>> + Send;
    /// The help desk's settings.
    fn desk_settings(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<DeskSettingsResponse, ApiError>> + Send;
    /// Changes what `patch` names of the help desk's settings. Sent once.
    fn save_desk_settings(
        &self,
        workspace_id: &str,
        patch: &DeskSettingsPatch,
    ) -> impl Future<Output = Result<DeskSettingsResponse, ApiError>> + Send;
    /// Publishes an image as the help desk's logo. Sent once.
    fn upload_desk_logo(
        &self,
        workspace_id: &str,
        file_name: &str,
        mime_type: &str,
        bytes: Vec<u8>,
    ) -> impl Future<Output = Result<DeskSettingsResponse, ApiError>> + Send;
    /// Takes the help desk's logo down. Sent once.
    fn delete_desk_logo(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<DeskLogoRemovalResponse, ApiError>> + Send;
    /// The help desk's queue, or only the tickets in `status`.
    fn desk_tickets(
        &self,
        workspace_id: &str,
        status: Option<DeskTicketStatus>,
    ) -> impl Future<Output = Result<DeskTicketsResponse, ApiError>> + Send;
    /// Raises a ticket for a customer. Sent once.
    fn create_desk_ticket(
        &self,
        workspace_id: &str,
        draft: &DeskTicketDraft,
        idempotency_key: Option<&str>,
    ) -> impl Future<Output = Result<DeskTicketCreateResponse, ApiError>> + Send;
    /// One ticket and its thread.
    fn desk_ticket(
        &self,
        workspace_id: &str,
        ticket_id: &str,
    ) -> impl Future<Output = Result<DeskTicketResponse, ApiError>> + Send;
    /// Replies to a ticket's customer. Sent once.
    fn reply_to_desk_ticket(
        &self,
        workspace_id: &str,
        ticket_id: &str,
        message: &str,
        idempotency_key: Option<&str>,
    ) -> impl Future<Output = Result<DeskReplyResponse, ApiError>> + Send;
    /// Moves a ticket to `status`. Sent once.
    fn set_desk_ticket_status(
        &self,
        workspace_id: &str,
        ticket_id: &str,
        status: DeskTicketStatus,
    ) -> impl Future<Output = Result<DeskTicketStatusResponse, ApiError>> + Send;
    /// The workspace's support requests.
    fn support_requests(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<SupportRequestsResponse, ApiError>> + Send;
    /// Raises a support request. Sent once.
    fn create_support_request(
        &self,
        workspace_id: &str,
        draft: &SupportRequestDraft,
        idempotency_key: Option<&str>,
    ) -> impl Future<Output = Result<SupportRequestCreateResponse, ApiError>> + Send;
    /// One support request and its conversation.
    fn support_request(
        &self,
        workspace_id: &str,
        key: &str,
    ) -> impl Future<Output = Result<SupportRequestResponse, ApiError>> + Send;
    /// Replies on a support request. Sent once.
    fn reply_to_support_request(
        &self,
        workspace_id: &str,
        key: &str,
        body: &str,
    ) -> impl Future<Output = Result<SupportReplyResponse, ApiError>> + Send;
    /// Closes a support request. Sent once.
    fn close_support_request(
        &self,
        workspace_id: &str,
        key: &str,
    ) -> impl Future<Output = Result<SupportCloseResponse, ApiError>> + Send;
    /// The meetings held.
    fn meetings(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<Vec<MeetingSummary>, ApiError>> + Send;
    /// One meeting's record.
    fn meeting_detail(
        &self,
        workspace_id: &str,
        meeting_id: &str,
    ) -> impl Future<Output = Result<MeetingDetail, ApiError>> + Send;
    /// The credential to join a meeting room.
    fn room_token(
        &self,
        room: &MeetRoomName,
    ) -> impl Future<Output = Result<RoomTokenResponse, ApiError>> + Send;
    /// The workspace settings row.
    fn workspace_config(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<WorkspaceConfigResponse, ApiError>> + Send;
    /// Replaces the tools the receptionist may use. Sent once.
    fn save_tools(
        &self,
        workspace_id: &str,
        allowed_tools: &[String],
    ) -> impl Future<Output = Result<WorkspaceSaveResponse, ApiError>> + Send;
    /// Replaces the call directory. Sent once.
    fn save_directory(
        &self,
        workspace_id: &str,
        entries: &[DirectoryEntry],
    ) -> impl Future<Output = Result<WorkspaceSaveResponse, ApiError>> + Send;
    /// Replaces the routing rules. Sent once.
    fn save_routing_rules(
        &self,
        workspace_id: &str,
        rules: &[RoutingRule],
    ) -> impl Future<Output = Result<WorkspaceSaveResponse, ApiError>> + Send;
    /// The choices a persona may be given.
    fn persona_options(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<PersonaOptionsResponse, ApiError>> + Send;
    /// Everything Voice Studio shows.
    fn voice_studio(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<VoiceStudioResponse, ApiError>> + Send;
    /// Changes what `patch` names of the persona. Sent once.
    fn save_persona(
        &self,
        workspace_id: &str,
        patch: &PersonaPatch,
    ) -> impl Future<Output = Result<WorkspaceSaveResponse, ApiError>> + Send;
    /// The credential of an audition of `form`. Billed; sent once.
    fn persona_preview_token(
        &self,
        workspace_id: &str,
        form: &PersonaPreviewForm,
    ) -> impl Future<Output = Result<PersonaPreviewTokenResponse, ApiError>> + Send;
    /// The knowledge base's documents.
    fn knowledge_documents(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<KnowledgeListResponse, ApiError>> + Send;
    /// Adds a document. Billed by its length; sent once.
    fn add_knowledge_document(
        &self,
        workspace_id: &str,
        draft: &KnowledgeDocumentDraft,
    ) -> impl Future<Output = Result<KnowledgeCreateResponse, ApiError>> + Send;
    /// Deletes a document. Sent once.
    fn delete_knowledge_document(
        &self,
        workspace_id: &str,
        document_id: &str,
    ) -> impl Future<Output = Result<KnowledgeDeleteResponse, ApiError>> + Send;
    /// Where answers come from.
    fn knowledge_mode(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<KnowledgeModeResponse, ApiError>> + Send;
    /// Changes where answers come from. Sent once.
    fn set_knowledge_mode(
        &self,
        workspace_id: &str,
        mode: KnowledgeMode,
    ) -> impl Future<Output = Result<KnowledgeModeResponse, ApiError>> + Send;
    /// The carrier accounts.
    fn messaging(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<MessagingResponse, ApiError>> + Send;
    /// Creates or edits a carrier account. Sent once.
    fn save_messaging_account(
        &self,
        workspace_id: &str,
        save: &MessagingAccountSave,
    ) -> impl Future<Output = Result<MessagingAccountSaveResponse, ApiError>> + Send;
    /// Makes an account the default sender. Sent once.
    fn set_default_messaging_account(
        &self,
        workspace_id: &str,
        change: &MessagingSetDefault,
    ) -> impl Future<Output = Result<MessagingDefaultResponse, ApiError>> + Send;
    /// Sends one channel from one account. Sent once.
    fn set_messaging_channel_default(
        &self,
        workspace_id: &str,
        change: &MessagingSetChannelDefault,
    ) -> impl Future<Output = Result<MessagingChannelDefaultResponse, ApiError>> + Send;
    /// Removes a carrier account. Sent once.
    fn delete_messaging_account(
        &self,
        workspace_id: &str,
        delete: &MessagingDelete,
    ) -> impl Future<Output = Result<MessagingDefaultResponse, ApiError>> + Send;
    /// Saves the owner's mobile number. Sent once.
    fn save_creator_cell_number(
        &self,
        workspace_id: &str,
        change: &MessagingCreatorCell,
    ) -> impl Future<Output = Result<MessagingMetaResponse, ApiError>> + Send;
    /// Asks the carrier whether `credentials` authenticate. Sent once.
    fn test_messaging_credentials(
        &self,
        workspace_id: &str,
        credentials: &MessagingCredentials,
    ) -> impl Future<Output = Result<MessagingTestResponse, ApiError>> + Send;
    /// Who answers a call.
    fn call_handling(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<CallHandlingResponse, ApiError>> + Send;
    /// Changes what `patch` names of who answers a call. Sent once.
    fn save_call_handling(
        &self,
        workspace_id: &str,
        patch: &CallHandlingPatch,
    ) -> impl Future<Output = Result<CallHandlingResponse, ApiError>> + Send;
    /// Whether the signed-in member is rung.
    fn availability(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<AvailabilityResponse, ApiError>> + Send;
    /// Makes the signed-in member available for calls, or not. Sent once.
    fn set_availability(
        &self,
        workspace_id: &str,
        available_for_calls: bool,
    ) -> impl Future<Output = Result<AvailabilityResponse, ApiError>> + Send;
    /// The members.
    fn members(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<MemberListResponse, ApiError>> + Send;
    /// Makes a sign-in a member. Sent once.
    fn add_member(
        &self,
        workspace_id: &str,
        email: &str,
        role: MemberRole,
    ) -> impl Future<Output = Result<MemberResponse, ApiError>> + Send;
    /// Gives a member another role. Sent once.
    fn change_member_role(
        &self,
        workspace_id: &str,
        email: &str,
        role: MemberRole,
    ) -> impl Future<Output = Result<MemberResponse, ApiError>> + Send;
    /// Removes a member. Sent once.
    fn remove_member(
        &self,
        workspace_id: &str,
        email: &str,
    ) -> impl Future<Output = Result<MemberRemovalResponse, ApiError>> + Send;
    /// Renames the workspace. Sent once.
    fn rename_workspace(
        &self,
        workspace_id: &str,
        name: &str,
    ) -> impl Future<Output = Result<RenameResponse, ApiError>> + Send;
    /// Places a call to `to`, as typed. Rings a telephone and is billed; sent
    /// once.
    fn dial(
        &self,
        workspace_id: &str,
        to: &str,
    ) -> impl Future<Output = Result<DialResponse, ApiError>> + Send;
    /// Takes the call `call_id`, ringing for this member. Sent once.
    fn answer_call(
        &self,
        workspace_id: &str,
        call_id: &str,
    ) -> impl Future<Output = Result<CallAnswerResponse, ApiError>> + Send;
    /// Ends a placed call at the carrier. Sent once.
    fn hang_up_call(
        &self,
        workspace_id: &str,
        call_id: &str,
    ) -> impl Future<Output = Result<CallHangUpResponse, ApiError>> + Send;
    /// Declines the call `call_id`, ringing for this member. Sent once, only on
    /// the member's press.
    fn decline_call(
        &self,
        workspace_id: &str,
        call_id: &str,
    ) -> impl Future<Output = Result<CallDeclineResponse, ApiError>> + Send;
}

/// Signing in and out.
pub trait Auth: Send + Sync {
    /// Finds the stored session, makes sure it can produce a token, and reads who
    /// it belongs to.
    fn restore(&self) -> impl Future<Output = Result<AccessClaims, RestoreError>> + Send;
    /// Starts a sign-in attempt and returns the page to open in the browser.
    fn begin_sign_in(&self) -> String;
    /// Abandons the sign-in attempt, so its answer is refused if it comes.
    fn cancel_sign_in(&self);
    /// Checks the browser's answer, `callback`, against the attempt, and
    /// exchanges it for a session.
    fn complete_sign_in(
        &self,
        callback: &str,
    ) -> impl Future<Output = Result<SignedInSession, SignInError>> + Send;
    /// Signs out. Its first step unregisters this desktop's presence as the
    /// change `revision`, the sign-out's own ticket: later than every change
    /// the session asked for, so none still on its way can register a desktop
    /// that has signed out.
    fn sign_out(&self, revision: Ticket) -> impl Future<Output = SignOutReport> + Send;
    /// Presents the refresh tokens a past sign-out could not get revoked.
    fn drain_revoke_outbox(&self) -> impl Future<Output = DrainReport> + Send;
    /// Saves a session a refresh could not save, if there is one: the app is
    /// quitting. Nothing can be shown by then, so nothing is reported.
    fn save_session(&self) -> impl Future<Output = ()> + Send;
}

/// Where small preferences are kept between runs.
///
/// A preference is a hint, not a record: losing one costs a return to a default,
/// so neither method reports a failure.
pub trait Settings: Send + Sync {
    /// The workspace last chosen in this app, if one was.
    fn last_workspace(&self) -> Option<String>;
    /// Remembers the chosen workspace, or forgets it with `None`.
    fn set_last_workspace(&self, workspace_id: Option<&str>);
    /// Whether calls handed to this member ring on this computer. On until the
    /// member turns it off is the suggested default: the member already chose to
    /// take calls in the workspace's call handling.
    fn ring_on_this_computer(&self) -> bool;
    /// Keeps the "ring on this computer" setting.
    fn set_ring_on_this_computer(&self, ring_here: bool);
    /// "Purchases on this computer", or `None` when it was never set (the
    /// model then takes [`PurchaseSetting`]'s default). Read only by an app
    /// with [`CoreConfig::in_app_purchases`](crate::CoreConfig::in_app_purchases).
    fn purchases(&self) -> Option<PurchaseSetting>;
    /// Keeps "Purchases on this computer".
    fn set_purchases(&self, setting: PurchaseSetting);
}

/// Opens a page: in the user's own browser, so the page gets the browser's
/// session and the app sees nothing of it, and, for an app that buys in the
/// app, in a view inside the app window.
pub trait UrlOpener: Send + Sync {
    /// Opens `url` in the browser. Answers whether a browser took it.
    fn open(&self, url: &str) -> impl Future<Output = bool> + Send;

    /// Opens `url` in a view inside the app window, as `view` says, and
    /// answers whether it did. Only an app with
    /// [`CoreConfig::in_app_purchases`](crate::CoreConfig::in_app_purchases)
    /// is asked, and only for the service's hand-off start page and the
    /// hand-off link that follows it.
    ///
    /// A [`NewPrivate`](EmbeddedView::NewPrivate) view starts with nothing
    /// from any earlier one or from the browser and keeps nothing once it
    /// closes. While it shows, the app catches every navigation to
    /// `districtai://handoff` in it, cancels it, and hands the link over as
    /// [`Event::from_link`](crate::Event::from_link) does for one from the
    /// browser; it reports the view closing as
    /// [`Event::EmbeddedClosed`](crate::Event::EmbeddedClosed).
    ///
    /// The default answers false, "not supported", and the model then opens
    /// the pages in the browser instead.
    fn open_embedded(&self, _url: &str, _view: EmbeddedView) -> impl Future<Output = bool> + Send {
        std::future::ready(false)
    }
}

/// Which workspaces have a live telemetry socket open.
/// [`LiveHub`](crate::LiveHub) is the implementation.
pub trait LiveUpdates: Send + Sync {
    /// Makes the watched set exactly `workspace_ids`, unless a set with a later
    /// `revision` has been applied already (see [`Effect::WatchLive`]).
    fn watch(
        &self,
        revision: Ticket,
        workspace_ids: Vec<String>,
    ) -> impl Future<Output = ()> + Send;
    /// Asks the sockets for the live transcript of `transcript`'s call, or of
    /// none, unless a request with a later `revision` has been applied already
    /// (see [`Effect::WatchTranscript`]).
    fn watch_transcript(
        &self,
        revision: Ticket,
        transcript: Option<TranscriptWatch>,
    ) -> impl Future<Output = ()> + Send;
}

/// The desktop's notifications.
pub trait Notifier: Send + Sync {
    /// Shows `notification`, replacing any shown with the same id. An
    /// [`Urgent`](crate::Urgency::Urgent) one is kept on screen until it is
    /// dealt with; each of its actions, pressed, sends the event
    /// [`NotificationAction::event`](crate::NotificationAction::event) names.
    fn notify(&self, notification: &Notification);
    /// Takes away the notification `id`, if it is showing.
    fn withdraw(&self, id: &str);
}

/// What a ringing call does to the desktop besides its notification.
pub trait RingSurface: Send + Sync {
    /// Starts the ringtone, looping, until [`stop_ringtone`](Self::stop_ringtone).
    fn start_ringtone(&self);
    /// Stops the ringtone, if it is sounding.
    fn stop_ringtone(&self);
    /// Brings the main window forward: shown, raised and focused.
    fn present_window(&self);
}

/// How the runner waits.
pub trait Clock: Send + Sync {
    /// Waits `duration`.
    fn sleep(&self, duration: Duration) -> impl Future<Output = ()> + Send;
}

/// The Tokio timer. A test that starts Tokio's clock paused moves it by hand.
#[derive(Clone, Copy, Debug, Default)]
pub struct TokioClock;

impl Clock for TokioClock {
    fn sleep(&self, duration: Duration) -> impl Future<Output = ()> + Send {
        tokio::time::sleep(duration)
    }
}

/// Runs effects and reports their results as events.
///
/// The app spawns [`run`](Self::run) for each effect the model returns, and
/// feeds each event it yields back to [`Model::update`](crate::Model::update).
/// Effects are independent of each other, so they may run concurrently; the
/// model's tickets sort out any answer that arrives after it stopped mattering.
#[derive(Clone, Debug)]
pub struct EffectRunner<A, U, S, O, C, L, N, P, E, R> {
    api: A,
    auth: U,
    settings: S,
    opener: O,
    clock: C,
    live: L,
    notifier: N,
    presence: P,
    engine: E,
    ring: R,
}

impl<A, U, S, O, C, L, N, P, E, R> EffectRunner<A, U, S, O, C, L, N, P, E, R>
where
    A: DistrictApi,
    U: Auth,
    S: Settings,
    O: UrlOpener,
    C: Clock,
    L: LiveUpdates,
    N: Notifier,
    P: Presence,
    E: CallEngine,
    R: RingSurface,
{
    /// A runner over these. The presence is the same one
    /// [`NativeAuth`](crate::NativeAuth) holds, so sign-out and the runner
    /// share one order of changes.
    #[expect(
        clippy::too_many_arguments,
        reason = "one argument per outside dependency, each a trait the tests fake"
    )]
    pub fn new(
        api: A,
        auth: U,
        settings: S,
        opener: O,
        clock: C,
        live: L,
        notifier: N,
        presence: P,
        engine: E,
        ring: R,
    ) -> Self {
        Self {
            api,
            auth,
            settings,
            opener,
            clock,
            live,
            notifier,
            presence,
            engine,
            ring,
        }
    }

    /// When the oldest saved copy that answered a read was saved, in Unix epoch
    /// milliseconds, or `None` when no saved copy is in use: the API's
    /// [`DistrictApi::showing_saved_since`], for an app that handed its
    /// [`ApiClient`](district_api::ApiClient) to the runner and so cannot ask it.
    ///
    /// It says whether the app is offline now, not where each read on screen
    /// came from: any answer from the service, to any read and even a refusal,
    /// means the machine is online again and clears it, while a screen may still
    /// hold data an earlier saved copy filled. It is the client's current state,
    /// shared by every effect, so with effects running concurrently it can move
    /// between a read's answer and the app handling that read's event. A read's
    /// answer is in it before [`run`](Self::run) returns that read's event, so
    /// the app reads it again after feeding each event to the model, and the
    /// banner follows the latest answer. While it is `Some`, the app is offline
    /// and read-only: it shows the offline banner with this time and offers no
    /// write.
    pub fn showing_saved_since(&self) -> Option<i64> {
        self.api.showing_saved_since()
    }

    /// Runs `effect`, and returns the event reporting its result, or `None` for
    /// an effect that reports nothing.
    pub async fn run(&self, effect: Effect) -> Option<Event> {
        let event = match effect {
            Effect::DrainRevokeOutbox => {
                self.auth.drain_revoke_outbox().await;
                return None;
            }
            Effect::SaveSession => {
                self.auth.save_session().await;
                return None;
            }
            Effect::RestoreSession { ticket } => {
                let result = self.auth.restore().await;
                self.api
                    .saved_reads_step(SavedReadsStep::after_restore(&result));
                Event::SessionRestored { ticket, result }
            }
            Effect::RetryAfter { ticket, delay } => {
                self.clock.sleep(delay).await;
                Event::RetryDue { ticket }
            }
            Effect::BeginSignIn { ticket } => {
                let url = self.auth.begin_sign_in();
                let opened = self.opener.open(&url).await;
                if !opened {
                    // Nothing will ever answer an attempt no browser saw.
                    self.auth.cancel_sign_in();
                }
                Event::SignInBrowser { ticket, opened }
            }
            Effect::CancelSignIn => {
                self.auth.cancel_sign_in();
                return None;
            }
            Effect::CompleteSignIn { ticket, callback } => {
                let result = self.auth.complete_sign_in(&callback).await;
                self.api
                    .saved_reads_step(SavedReadsStep::after_sign_in(&result));
                Event::SignInCompleted { ticket, result }
            }
            Effect::SignOut { ticket } => {
                let report = self.auth.sign_out(ticket).await;
                // Every scope (this device, everywhere, a deleted account): what
                // was saved under the session is not shown to whoever is next.
                self.api.clear_saved_reads();
                Event::SignOutFinished { ticket, report }
            }
            Effect::LoadWorkspaces { ticket } => {
                // Read before the list, so the answer and the memory it is
                // resolved against travel together.
                let remembered = self.settings.last_workspace();
                Event::WorkspacesLoaded {
                    ticket,
                    remembered,
                    result: self.api.workspace_list().await,
                }
            }
            Effect::RememberWorkspace { workspace_id } => {
                self.settings.set_last_workspace(workspace_id.as_deref());
                return None;
            }
            Effect::LoadOverview {
                ticket,
                workspace_id,
            } => Event::OverviewLoaded {
                ticket,
                result: self.api.overview(&workspace_id).await,
            },
            Effect::LoadSetupWizard {
                ticket,
                workspace_id,
            } => Event::SetupWizardLoaded {
                ticket,
                result: self.api.setup_status(&workspace_id).await,
            },
            Effect::SaveSetupWizard {
                ticket,
                workspace_id,
                steps,
                business_facts,
            } => Event::SetupWizardSaved {
                ticket,
                result: self
                    .api
                    .save_setup(&workspace_id, &steps, business_facts.as_ref())
                    .await,
            },
            Effect::ReadSetupWebsite {
                ticket,
                workspace_id,
                website_url,
                locale,
            } => Event::SetupWebsiteRead {
                ticket,
                result: self
                    .api
                    .look_up_website(&workspace_id, &website_url, locale)
                    .await,
            },
            Effect::PlaceSetupTestCall {
                ticket,
                workspace_id,
                phone,
            } => Event::SetupTestCallPlaced {
                ticket,
                result: self.api.place_test_call(&workspace_id, &phone).await,
            },
            Effect::LoadSetupForwardingCheck {
                ticket,
                workspace_id,
            } => Event::SetupForwardingRead {
                ticket,
                result: self.api.forwarding_check(&workspace_id).await,
            },
            Effect::StartSetupForwardingCheck {
                ticket,
                workspace_id,
                business_line,
                mode,
            } => Event::SetupForwardingRead {
                ticket,
                result: self
                    .api
                    .start_forwarding_check(&workspace_id, &business_line, mode)
                    .await,
            },
            Effect::LoadSetupConnections {
                ticket,
                workspace_id,
            } => Event::SetupConnectionsLoaded {
                ticket,
                result: self.api.connections(&workspace_id).await,
            },
            Effect::LoadSetupStatus {
                ticket,
                workspace_id,
            } => Event::SetupStatusLoaded {
                ticket,
                result: self
                    .api
                    .setup_status(&workspace_id)
                    .await
                    .map(|setup| setup.needs_web_setup()),
            },
            Effect::LoadDevices { ticket } => Event::DevicesLoaded {
                ticket,
                result: self.api.devices().await,
            },
            Effect::RevokeDevice { ticket, device_id } => Event::DeviceRevoked {
                ticket,
                result: self.api.revoke_device(&device_id).await,
            },
            Effect::RevokeAllDevices { ticket } => Event::AllDevicesRevoked {
                ticket,
                result: self.api.revoke_all_devices().await,
            },
            Effect::LoadTwoStep { ticket } => Event::TwoStepLoaded {
                ticket,
                result: self.api.mfa_status().await,
            },
            Effect::StartTwoStep { ticket } => Event::TwoStepStarted {
                ticket,
                result: self.api.mfa_enroll().await,
            },
            Effect::ConfirmTwoStep { ticket, code } => Event::TwoStepConfirmed {
                ticket,
                result: self.api.mfa_confirm(&code).await,
            },
            Effect::TurnOffTwoStep { ticket } => Event::TwoStepTurnedOff {
                ticket,
                result: self.api.mfa_disable().await,
            },
            Effect::Reauthenticate {
                ticket,
                action,
                proof,
            } => Event::Reauthenticated {
                ticket,
                action,
                result: self.api.reauthenticate(action, &proof).await,
            },
            Effect::DeleteAccount {
                ticket,
                confirmation,
            } => Event::AccountDeleted {
                ticket,
                result: self.api.delete_account(&confirmation).await,
            },
            Effect::OpenUrl { url } => {
                if self.opener.open(&url).await {
                    return None;
                }
                Event::UrlOpenFailed
            }
            Effect::Wait { ticket, delay } => {
                self.clock.sleep(delay).await;
                Event::WaitOver { ticket }
            }
            Effect::WatchLive {
                revision,
                workspace_ids,
            } => {
                self.live.watch(revision, workspace_ids).await;
                return None;
            }
            Effect::WatchTranscript {
                revision,
                transcript,
            } => {
                self.live.watch_transcript(revision, transcript).await;
                return None;
            }
            Effect::Notify(notification) => {
                self.notifier.notify(&notification);
                return None;
            }
            Effect::LoadConversations {
                ticket,
                workspace_id,
                query,
            } => Event::ConversationsLoaded {
                ticket,
                result: self.api.conversations(&workspace_id, query).await,
            },
            Effect::LoadUnreadCount {
                ticket,
                workspace_id,
                meta_channels,
            } => Event::UnreadCountLoaded {
                ticket,
                result: self.api.unread_count(&workspace_id, meta_channels).await,
            },
            Effect::LoadDraftKeys {
                ticket,
                workspace_id,
            } => Event::DraftKeysLoaded {
                ticket,
                result: self.api.drafts(&workspace_id).await,
            },
            Effect::SearchMessages {
                ticket,
                workspace_id,
                query,
            } => Event::SearchLoaded {
                ticket,
                result: self.api.search_messages(&workspace_id, &query).await,
            },
            Effect::LoadTimeline {
                ticket,
                workspace_id,
                thread,
                older_than,
                meta_channels,
            } => Event::TimelineLoaded {
                ticket,
                result: self
                    .api
                    .timeline(&workspace_id, &thread, older_than.as_ref(), meta_channels)
                    .await,
            },
            Effect::LoadDraft {
                ticket,
                workspace_id,
                thread_key,
            } => Event::DraftLoaded {
                ticket,
                result: self.api.draft(&workspace_id, &thread_key).await,
            },
            Effect::SaveDraft {
                ticket,
                workspace_id,
                draft,
            } => Event::DraftWritten {
                ticket,
                result: self.api.save_draft(&workspace_id, &draft).await.map(drop),
            },
            Effect::DeleteDraft {
                ticket,
                workspace_id,
                thread_key,
            } => Event::DraftWritten {
                ticket,
                result: self
                    .api
                    .delete_draft(&workspace_id, &thread_key)
                    .await
                    .map(drop),
            },
            Effect::SendMessage {
                ticket,
                workspace_id,
                message,
            } => Event::MessageSent {
                ticket,
                result: self.api.send_message(&workspace_id, &message).await,
            },
            Effect::UploadMedia {
                ticket,
                workspace_id,
                attachment,
            } => Event::MediaUploaded {
                ticket,
                result: self
                    .api
                    .upload_media(
                        &workspace_id,
                        &attachment.file_name,
                        &attachment.mime_type,
                        attachment.bytes,
                    )
                    .await,
            },
            Effect::GenerateAiDraft {
                ticket,
                workspace_id,
                thread,
            } => Event::AiDraftWritten {
                ticket,
                result: self.api.generate_ai_draft(&workspace_id, &thread).await,
            },
            Effect::MarkRead {
                ticket,
                workspace_id,
                thread,
            } => Event::MarkedRead {
                ticket,
                result: self.api.mark_read(&workspace_id, &thread).await,
            },
            Effect::FindMessageThread {
                ticket,
                workspace_id,
                message_id,
                meta_channels,
            } => Event::MessageThreadFound {
                ticket,
                result: self
                    .api
                    .message_thread(&workspace_id, &message_id, meta_channels)
                    .await,
            },
            Effect::AssignConversation {
                ticket,
                workspace_id,
                thread_key,
                assignee_email,
            } => Event::ConversationAssigned {
                ticket,
                result: self
                    .api
                    .assign_conversation(&workspace_id, &thread_key, assignee_email.as_deref())
                    .await,
            },
            Effect::LoadWhatsAppWindow {
                ticket,
                workspace_id,
                to,
            } => Event::WhatsAppWindowLoaded {
                ticket,
                result: self.api.whatsapp_window(&workspace_id, &to).await,
            },
            Effect::LoadWhatsAppTemplates {
                ticket,
                workspace_id,
                sender_id,
            } => Event::WhatsAppTemplatesLoaded {
                ticket,
                result: self.api.whatsapp_templates(&workspace_id, &sender_id).await,
            },
            Effect::LoadMetaWindow {
                ticket,
                workspace_id,
                channel,
                to,
            } => Event::MetaWindowLoaded {
                ticket,
                result: self.api.meta_window(&workspace_id, &channel, &to).await,
            },
            Effect::LoadCalls {
                ticket,
                workspace_id,
                limit,
                offset,
            } => Event::CallsLoaded {
                ticket,
                result: self.api.calls(&workspace_id, limit, offset).await,
            },
            Effect::LoadCall {
                ticket,
                workspace_id,
                call_id,
            } => Event::CallLoaded {
                ticket,
                result: self.api.call_detail(&workspace_id, &call_id).await,
            },
            Effect::LoadTranscript {
                ticket,
                workspace_id,
                call_id,
            } => Event::TranscriptLoaded {
                ticket,
                result: self.api.call_transcript(&workspace_id, &call_id).await,
            },
            Effect::RequestCallMonitor { ticket, call_id } => Event::CallMonitorIssued {
                ticket,
                result: self.api.monitor_call(&call_id).await,
            },
            Effect::RequestCallTakeover {
                ticket,
                workspace_id,
                call_id,
            } => Event::CallTakeoverIssued {
                ticket,
                result: self.api.take_over_call(&workspace_id, &call_id).await,
            },
            Effect::SendCallWhisper {
                ticket,
                workspace_id,
                call_id,
                text,
            } => Event::CallWhispered {
                ticket,
                result: self.api.call_whisper(&workspace_id, &call_id, &text).await,
            },
            Effect::LoadContacts {
                ticket,
                workspace_id,
                limit,
                offset,
            } => Event::ContactsLoaded {
                ticket,
                result: self.api.contacts(&workspace_id, limit, offset).await,
            },
            Effect::LoadContact {
                ticket,
                workspace_id,
                contact_id,
            } => Event::ContactLoaded {
                ticket,
                result: self.api.contact(&workspace_id, &contact_id).await,
            },
            Effect::CreateContact {
                ticket,
                workspace_id,
                contact,
            } => Event::ContactCreated {
                ticket,
                result: self.api.create_contact(&workspace_id, &contact).await,
            },
            Effect::WriteContact {
                ticket,
                workspace_id,
                contact_id,
                write,
            } => Event::ContactWritten {
                ticket,
                result: self.write_contact(&workspace_id, contact_id, write).await,
            },
            Effect::LoadBlocked {
                ticket,
                workspace_id,
            } => Event::BlockedLoaded {
                ticket,
                result: self.api.blocked_contacts(&workspace_id).await,
            },
            Effect::AskHq {
                ticket,
                workspace_id,
                prompt,
                history,
            } => Event::HqAnswered {
                ticket,
                result: self.api.hq_prompt(&workspace_id, &prompt, &history).await,
            },
            Effect::ConfirmHq {
                ticket,
                workspace_id,
                proposal,
            } => Event::HqConfirmed {
                ticket,
                result: self.api.hq_confirm(&workspace_id, &proposal).await,
            },
            Effect::RequestHqVoice {
                ticket,
                workspace_id,
                locale,
                history,
            } => Event::HqVoiceIssued {
                ticket,
                result: self
                    .api
                    .hq_voice_token(&workspace_id, locale, &history)
                    .await,
            },
            Effect::ConfirmHqVoice {
                ticket,
                workspace_id,
                proposal,
            } => Event::HqVoiceConfirmed {
                ticket,
                result: self.api.hq_confirm_voice(&workspace_id, &proposal).await,
            },
            Effect::CancelHqVoice {
                ticket,
                workspace_id,
                proposal_id,
            } => Event::HqVoiceCancelled {
                ticket,
                result: self
                    .api
                    .hq_proposal_cancel(&workspace_id, &proposal_id)
                    .await,
            },
            Effect::LoadAnalytics {
                ticket,
                workspace_id,
                range,
            } => Event::AnalyticsLoaded {
                ticket,
                result: self.api.analytics(&workspace_id, range).await,
            },
            Effect::LoadUsage {
                ticket,
                workspace_id,
            } => Event::UsageLoaded {
                ticket,
                result: self.api.usage(&workspace_id).await,
            },
            Effect::LoadUsageHistory {
                ticket,
                workspace_id,
                months,
            } => Event::UsageHistoryLoaded {
                ticket,
                result: self.api.usage_history(&workspace_id, months).await,
            },
            Effect::SearchNumbers {
                ticket,
                workspace_id,
                search,
            } => Event::NumbersFound {
                ticket,
                result: self.api.number_search(&workspace_id, &search).await,
            },
            Effect::LoadOwnedNumbers {
                ticket,
                workspace_id,
            } => Event::OwnedNumbersLoaded {
                ticket,
                result: self.api.owned_numbers(&workspace_id).await,
            },
            Effect::NumberAdmin {
                ticket,
                workspace_id,
                call,
            } => Event::NumberAdminDone {
                ticket,
                result: self.api.number_call(&workspace_id, &call).await,
            },
            Effect::LoadWorkspaceBilling {
                ticket,
                workspace_id,
            } => Event::WorkspaceBillingLoaded {
                ticket,
                result: self.api.workspace_billing(&workspace_id).await,
            },
            Effect::LoadAccountBilling { ticket } => Event::AccountBillingLoaded {
                ticket,
                result: self.api.account_billing().await,
            },
            Effect::SaveLanguage { ticket, locale } => Event::LanguageSaved {
                ticket,
                locale,
                result: self
                    .api
                    .save_language(settings_language(locale))
                    .await
                    .map(|_| ()),
            },
            Effect::LoadWorkflows {
                ticket,
                workspace_id,
            } => Event::WorkflowsLoaded {
                ticket,
                result: self.api.workflows(&workspace_id).await,
            },
            Effect::LoadWorkflowRuns {
                ticket,
                workspace_id,
                workflow_id,
                limit,
                offset,
            } => Event::WorkflowRunsLoaded {
                ticket,
                result: self
                    .api
                    .workflow_runs(&workspace_id, &workflow_id, limit, offset)
                    .await,
            },
            Effect::SetWorkflowActive {
                ticket,
                workspace_id,
                workflow_id,
                active,
            } => Event::WorkflowActiveSet {
                ticket,
                result: self
                    .api
                    .set_workflow_active(&workspace_id, &workflow_id, active)
                    .await,
            },
            Effect::LoadCampaign {
                ticket,
                workspace_id,
            } => Event::CampaignLoaded {
                ticket,
                result: self.api.campaign_status(&workspace_id).await,
            },
            Effect::SetCampaignEnabled {
                ticket,
                workspace_id,
                enabled,
            } => Event::CampaignSet {
                ticket,
                result: self.api.set_campaign_enabled(&workspace_id, enabled).await,
            },
            Effect::LoadSchedulingStatus {
                ticket,
                workspace_id,
            } => Event::SchedulingStatusLoaded {
                ticket,
                result: self.api.scheduling_status(&workspace_id).await,
            },
            Effect::EnableScheduling {
                ticket,
                workspace_id,
            } => Event::SchedulingEnabled {
                ticket,
                result: self.api.enable_scheduling(&workspace_id).await,
            },
            Effect::RequestSchedulingHandOff {
                ticket,
                workspace_id,
                nonce,
            } => {
                // Nothing is logged about a hand-off (CONTRIBUTING.md, Logging):
                // whether it was bound is the service's to count, from the request.
                let nonce = Some(nonce.as_str());
                Event::SchedulingHandOffReady {
                    ticket,
                    result: self
                        .api
                        .scheduling_hand_off(&workspace_id, Some(SCHEDULING_WEB_PATH), nonce)
                        .await,
                }
            }
            Effect::SchedulingAdmin {
                ticket,
                workspace_id,
                request,
            } => Event::SchedulingAdminAnswered {
                ticket,
                result: self.api.scheduling_admin(&workspace_id, &request).await,
            },
            Effect::SchedulingSignIn {
                ticket,
                workspace_id,
                next,
            } => Event::SchedulingSignInReady {
                ticket,
                result: self.api.scheduling_sign_in(&workspace_id, &next).await,
            },
            Effect::RequestBillingHandOff {
                ticket,
                workspace_id,
                destination,
                nonce,
            } => {
                let next = destination.next(workspace_id.is_some());
                let nonce = Some(nonce.as_str());
                Event::BillingHandOffReady {
                    ticket,
                    result: self
                        .api
                        .billing_hand_off(workspace_id.as_deref(), &next, nonce)
                        .await,
                }
            }
            Effect::LoadDeskSettings {
                ticket,
                workspace_id,
            } => Event::DeskSettingsLoaded {
                ticket,
                result: self.api.desk_settings(&workspace_id).await,
            },
            Effect::SaveDeskSettings {
                ticket,
                workspace_id,
                patch,
            } => Event::DeskSettingsSaved {
                ticket,
                result: self.api.save_desk_settings(&workspace_id, &patch).await,
            },
            Effect::UploadDeskLogo {
                ticket,
                workspace_id,
                logo,
            } => Event::DeskLogoUploaded {
                ticket,
                result: self
                    .api
                    .upload_desk_logo(&workspace_id, &logo.file_name, &logo.mime_type, logo.bytes)
                    .await,
            },
            Effect::DeleteDeskLogo {
                ticket,
                workspace_id,
            } => Event::DeskLogoDeleted {
                ticket,
                result: self.api.delete_desk_logo(&workspace_id).await,
            },
            Effect::LoadDeskTickets {
                ticket,
                workspace_id,
            } => Event::DeskTicketsLoaded {
                ticket,
                result: self.api.desk_tickets(&workspace_id, None).await,
            },
            Effect::CreateDeskTicket {
                ticket,
                workspace_id,
                draft,
                idempotency_key,
            } => Event::DeskTicketCreated {
                ticket,
                result: self
                    .api
                    .create_desk_ticket(&workspace_id, &draft, Some(&idempotency_key))
                    .await,
            },
            Effect::LoadDeskTicket {
                ticket,
                workspace_id,
                ticket_id,
            } => Event::DeskTicketLoaded {
                ticket,
                result: self.api.desk_ticket(&workspace_id, &ticket_id).await,
            },
            Effect::ReplyToDeskTicket {
                ticket,
                workspace_id,
                ticket_id,
                message,
                idempotency_key,
            } => Event::DeskReplied {
                ticket,
                result: self
                    .api
                    .reply_to_desk_ticket(
                        &workspace_id,
                        &ticket_id,
                        &message,
                        Some(&idempotency_key),
                    )
                    .await,
            },
            Effect::SetDeskTicketStatus {
                ticket,
                workspace_id,
                ticket_id,
                status,
            } => Event::DeskTicketStatusSet {
                ticket,
                result: self
                    .api
                    .set_desk_ticket_status(&workspace_id, &ticket_id, status)
                    .await,
            },
            Effect::LoadSupportRequests {
                ticket,
                workspace_id,
            } => Event::SupportRequestsLoaded {
                ticket,
                result: self.api.support_requests(&workspace_id).await,
            },
            Effect::CreateSupportRequest {
                ticket,
                workspace_id,
                draft,
                idempotency_key,
            } => Event::SupportRequestCreated {
                ticket,
                result: self
                    .api
                    .create_support_request(&workspace_id, &draft, Some(&idempotency_key))
                    .await,
            },
            Effect::LoadSupportRequest {
                ticket,
                workspace_id,
                key,
            } => Event::SupportRequestLoaded {
                ticket,
                result: self.api.support_request(&workspace_id, &key).await,
            },
            Effect::ReplyToSupportRequest {
                ticket,
                workspace_id,
                key,
                body,
            } => Event::SupportReplied {
                ticket,
                result: self
                    .api
                    .reply_to_support_request(&workspace_id, &key, &body)
                    .await,
            },
            Effect::CloseSupportRequest {
                ticket,
                workspace_id,
                key,
            } => Event::SupportRequestClosed {
                ticket,
                result: self.api.close_support_request(&workspace_id, &key).await,
            },
            Effect::LoadMeetings {
                ticket,
                workspace_id,
            } => Event::MeetingsLoaded {
                ticket,
                result: self.api.meetings(&workspace_id).await,
            },
            Effect::LoadMeeting {
                ticket,
                workspace_id,
                meeting_id,
            } => Event::MeetingLoaded {
                ticket,
                result: self.api.meeting_detail(&workspace_id, &meeting_id).await,
            },
            Effect::RequestRoomToken { ticket, room } => Event::RoomTokenIssued {
                ticket,
                result: self.api.room_token(&room).await,
            },
            Effect::OpenOneTimeUrl { url } => {
                if self.opener.open(url.expose()).await {
                    return None;
                }
                Event::UrlOpenFailed
            }
            Effect::OpenEmbedded { url, view } => {
                if self.opener.open_embedded(url.expose(), view).await {
                    return None;
                }
                Event::EmbeddedUnavailable
            }
            Effect::LoadWorkspaceConfig {
                ticket,
                workspace_id,
            } => Event::WorkspaceConfigLoaded {
                ticket,
                result: self.api.workspace_config(&workspace_id).await,
            },
            Effect::SaveTools {
                ticket,
                workspace_id,
                allowed_tools,
            } => Event::SettingsWritten {
                ticket,
                result: self
                    .api
                    .save_tools(&workspace_id, &allowed_tools)
                    .await
                    .map(drop),
            },
            Effect::SaveDirectory {
                ticket,
                workspace_id,
                entries,
            } => Event::SettingsWritten {
                ticket,
                result: self
                    .api
                    .save_directory(&workspace_id, &entries)
                    .await
                    .map(drop),
            },
            Effect::SaveRoutingRules {
                ticket,
                workspace_id,
                rules,
            } => Event::SettingsWritten {
                ticket,
                result: self
                    .api
                    .save_routing_rules(&workspace_id, &rules)
                    .await
                    .map(drop),
            },
            Effect::SavePersona {
                ticket,
                workspace_id,
                patch,
            } => Event::SettingsWritten {
                ticket,
                result: self.api.save_persona(&workspace_id, &patch).await.map(drop),
            },
            Effect::LoadPersonaOptions {
                ticket,
                workspace_id,
            } => Event::PersonaOptionsLoaded {
                ticket,
                result: self.api.persona_options(&workspace_id).await,
            },
            Effect::LoadVoiceStudio {
                ticket,
                workspace_id,
            } => Event::VoiceStudioLoaded {
                ticket,
                result: self.api.voice_studio(&workspace_id).await.map(Box::new),
            },
            Effect::RequestPersonaPreview {
                ticket,
                workspace_id,
                form,
            } => Event::PersonaPreviewIssued {
                ticket,
                result: self.api.persona_preview_token(&workspace_id, &form).await,
            },
            Effect::LoadKnowledge {
                ticket,
                workspace_id,
            } => Event::KnowledgeLoaded {
                ticket,
                result: self.api.knowledge_documents(&workspace_id).await,
            },
            Effect::AddKnowledgeDocument {
                ticket,
                workspace_id,
                draft,
            } => Event::SettingsWritten {
                ticket,
                result: self
                    .api
                    .add_knowledge_document(&workspace_id, &draft)
                    .await
                    .map(drop),
            },
            Effect::DeleteKnowledgeDocument {
                ticket,
                workspace_id,
                document_id,
            } => Event::SettingsWritten {
                ticket,
                result: self
                    .api
                    .delete_knowledge_document(&workspace_id, &document_id)
                    .await
                    .map(drop),
            },
            Effect::LoadKnowledgeMode {
                ticket,
                workspace_id,
            } => Event::KnowledgeModeLoaded {
                ticket,
                result: self.api.knowledge_mode(&workspace_id).await,
            },
            Effect::SetKnowledgeMode {
                ticket,
                workspace_id,
                mode,
            } => Event::KnowledgeModeLoaded {
                ticket,
                result: self.api.set_knowledge_mode(&workspace_id, mode).await,
            },
            Effect::LoadMessaging {
                ticket,
                workspace_id,
            } => Event::MessagingLoaded {
                ticket,
                result: self.api.messaging(&workspace_id).await,
            },
            Effect::WriteMessaging {
                ticket,
                workspace_id,
                write,
            } => Event::SettingsWritten {
                ticket,
                result: self.write_messaging(&workspace_id, write).await,
            },
            Effect::TestMessagingCredentials {
                ticket,
                workspace_id,
                credentials,
            } => Event::MessagingCredentialsTested {
                ticket,
                result: self
                    .api
                    .test_messaging_credentials(&workspace_id, &credentials)
                    .await,
            },
            Effect::LoadCallHandling {
                ticket,
                workspace_id,
            } => Event::CallHandlingLoaded {
                ticket,
                result: self.api.call_handling(&workspace_id).await,
            },
            Effect::SaveCallHandling {
                ticket,
                workspace_id,
                patch,
            } => Event::CallHandlingLoaded {
                ticket,
                result: self.api.save_call_handling(&workspace_id, &patch).await,
            },
            Effect::LoadAvailability {
                ticket,
                workspace_id,
            } => Event::AvailabilityLoaded {
                ticket,
                result: self.api.availability(&workspace_id).await,
            },
            Effect::SetAvailability {
                ticket,
                workspace_id,
                available,
            } => Event::AvailabilityLoaded {
                ticket,
                result: self.api.set_availability(&workspace_id, available).await,
            },
            Effect::LoadMembers {
                ticket,
                workspace_id,
            } => Event::MembersLoaded {
                ticket,
                result: self.api.members(&workspace_id).await,
            },
            Effect::WriteMember {
                ticket,
                workspace_id,
                write,
            } => Event::SettingsWritten {
                ticket,
                result: self.write_member(&workspace_id, write).await,
            },
            Effect::RenameWorkspace {
                ticket,
                workspace_id,
                name,
            } => Event::WorkspaceRenamed {
                ticket,
                result: self.api.rename_workspace(&workspace_id, &name).await,
            },
            Effect::ReadRingSetting { ticket } => Event::RingSettingRead {
                ticket,
                ring_here: self.settings.ring_on_this_computer(),
            },
            Effect::SaveRingSetting { ring_here } => {
                self.settings.set_ring_on_this_computer(ring_here);
                return None;
            }
            Effect::ReadPurchaseSetting { ticket } => Event::PurchaseSettingRead {
                ticket,
                setting: self.settings.purchases(),
            },
            Effect::SavePurchaseSetting { setting } => {
                self.settings.set_purchases(setting);
                return None;
            }
            Effect::SetPresence { ticket, registered } => Event::PresenceSet {
                ticket,
                result: self.presence.set(ticket, registered).await,
            },
            Effect::Dial {
                ticket,
                workspace_id,
                to,
            } => Event::Dialled {
                ticket,
                result: self.api.dial(&workspace_id, &to).await,
            },
            Effect::AnswerCall {
                ticket,
                workspace_id,
                call_id,
            } => Event::CallAnswered {
                ticket,
                result: self.api.answer_call(&workspace_id, &call_id).await,
            },
            Effect::HangUpCall {
                workspace_id,
                call_id,
            } => {
                // Recorded nowhere: the call is over here whatever the answer,
                // and a failure is not tried again.
                let _ = self.api.hang_up_call(&workspace_id, &call_id).await;
                return None;
            }
            Effect::ReportHqVoiceScreen {
                workspace_id,
                room_name,
                screen,
            } => {
                // Recorded nowhere: the next change on screen is reported
                // again, and the agent reads the last report it has.
                let _ = self
                    .api
                    .hq_voice_context(&workspace_id, &room_name, &screen)
                    .await;
                return None;
            }
            Effect::EndHqVoice {
                workspace_id,
                session_id,
            } => {
                self.end_hq_voice(&workspace_id, &session_id).await;
                return None;
            }
            Effect::DiscardHqVoice {
                workspace_id,
                session_id,
            } => {
                let answer = self
                    .released(
                        self.api
                            .hq_voice_discard(&workspace_id, session_id.as_str()),
                    )
                    .await;
                // The service gives back only a session minted moments ago: one
                // older than that, or a discard refused or unanswered, would
                // stay open and counted until its time ran out. It is ended
                // instead, once.
                match answer {
                    Some(Ok(HqVoiceDiscardResponse {
                        discarded: true, ..
                    })) => {}
                    Some(Ok(_)) => {
                        eprintln!("district-core: the HQ voice discard was declined; ending it");
                        self.end_hq_voice(&workspace_id, &session_id).await;
                    }
                    failed => {
                        log_release("discard", failed.map(|answer| answer.map(drop)));
                        self.end_hq_voice(&workspace_id, &session_id).await;
                    }
                }
                return None;
            }
            Effect::DeclineCall {
                workspace_id,
                call_id,
            } => {
                // Recorded nowhere: the ring is gone here whatever the answer,
                // and a failure is not tried again. A decline the service never
                // heard leaves the ring to run out, as before declines were sent.
                let _ = self.api.decline_call(&workspace_id, &call_id).await;
                return None;
            }
            Effect::ConnectMedia {
                session,
                credential,
                microphone,
            } => {
                self.engine.connect(session, credential, microphone).await;
                return None;
            }
            Effect::SetMicrophone { session, enabled } => {
                self.engine.set_microphone(session, enabled).await;
                return None;
            }
            Effect::DisconnectMedia { session } => {
                self.engine.disconnect(session).await;
                return None;
            }
            Effect::StartRingtone => {
                self.ring.start_ringtone();
                return None;
            }
            Effect::StopRingtone => {
                self.ring.stop_ringtone();
                return None;
            }
            Effect::PresentWindow => {
                self.ring.present_window();
                return None;
            }
            Effect::WithdrawNotification { id } => {
                self.notifier.withdraw(&id);
                return None;
            }
        };
        Some(event)
    }

    async fn write_messaging(
        &self,
        workspace_id: &str,
        write: MessagingWrite,
    ) -> Result<(), ApiError> {
        match write {
            MessagingWrite::SaveAccount(save) => self
                .api
                .save_messaging_account(workspace_id, &save)
                .await
                .map(drop),
            MessagingWrite::SetDefault(change) => self
                .api
                .set_default_messaging_account(workspace_id, &change)
                .await
                .map(drop),
            MessagingWrite::SetChannelDefault(change) => self
                .api
                .set_messaging_channel_default(workspace_id, &change)
                .await
                .map(drop),
            MessagingWrite::Delete(delete) => self
                .api
                .delete_messaging_account(workspace_id, &delete)
                .await
                .map(drop),
            MessagingWrite::CreatorCell(change) => self
                .api
                .save_creator_cell_number(workspace_id, &change)
                .await
                .map(drop),
        }
    }

    async fn write_member(&self, workspace_id: &str, write: MemberWrite) -> Result<(), ApiError> {
        match write {
            MemberWrite::Add { email, role } => self
                .api
                .add_member(workspace_id, &email, role)
                .await
                .map(drop),
            MemberWrite::ChangeRole { email, role } => self
                .api
                .change_member_role(workspace_id, &email, role)
                .await
                .map(drop),
            MemberWrite::Remove { email } => {
                self.api.remove_member(workspace_id, &email).await.map(drop)
            }
        }
    }

    async fn write_contact(
        &self,
        workspace_id: &str,
        contact_id: String,
        write: ContactWrite,
    ) -> Result<ContactWritten, ApiError> {
        match write {
            ContactWrite::Update(change) => self
                .api
                .update_contact(workspace_id, &change)
                .await
                .map(|_| ContactWritten::Updated),
            ContactWrite::Delete => self
                .api
                .delete_contact(workspace_id, &contact_id)
                .await
                .map(|_| ContactWritten::Deleted),
            ContactWrite::Enrich => self
                .api
                .enrich_contact(workspace_id, &contact_id)
                .await
                .map(|_| ContactWritten::Enriched),
            ContactWrite::ClearIntel => self
                .api
                .clear_contact_intel(workspace_id, &contact_id)
                .await
                .map(|_| ContactWritten::IntelCleared),
            ContactWrite::Block(blocked) => self
                .api
                .set_contact_blocked(workspace_id, &BlockTarget::Contact(contact_id), blocked)
                .await
                .map(ContactWritten::Blocked),
        }
    }

    /// The answer to a voice session's end or discard, or `None` when the
    /// service has not answered within [`HQ_VOICE_RELEASE_TIMEOUT`]: nothing
    /// waits on it, so it is not waited for longer.
    async fn released<T>(
        &self,
        request: impl Future<Output = Result<T, ApiError>>,
    ) -> Option<Result<T, ApiError>> {
        let mut request = pin!(request);
        let mut limit = pin!(self.clock.sleep(HQ_VOICE_RELEASE_TIMEOUT));
        poll_fn(|cx| {
            if let Poll::Ready(answer) = request.as_mut().poll(cx) {
                return Poll::Ready(Some(answer));
            }
            limit.as_mut().poll(cx).map(|()| None)
        })
        .await
    }

    /// Ends the voice session `session_id`, once, logging a failure.
    async fn end_hq_voice(&self, workspace_id: &str, session_id: &HqVoiceSessionId) {
        let answer = self
            .released(self.api.hq_voice_end(workspace_id, session_id.as_str()))
            .await;
        log_release("end", answer.map(|answer| answer.map(drop)));
    }
}

/// Logs a voice session's end or discard that failed or went unanswered. An
/// end is not tried again: the agent closes the session on its own, and the
/// service closes it when its time is out. The session's id is never written.
fn log_release(route: &str, answer: Option<Result<(), ApiError>>) {
    match answer {
        Some(Ok(())) => {}
        Some(Err(error)) => eprintln!("district-core: the HQ voice {route} failed: {error}"),
        None => eprintln!(
            "district-core: the HQ voice {route} had no answer in {} s",
            HQ_VOICE_RELEASE_TIMEOUT.as_secs()
        ),
    }
}

/// The account's word for `locale`, as `POST /api/settings` takes it.
fn settings_language(locale: Locale) -> &'static str {
    match locale {
        Locale::En => SETTINGS_LANGUAGE_ENGLISH,
        Locale::FrCa => SETTINGS_LANGUAGE_FRENCH,
    }
}
