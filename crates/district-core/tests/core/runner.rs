// SPDX-FileCopyrightText: Distronode Corporation
//
// SPDX-License-Identifier: Apache-2.0

//! The effect runner against fakes: what each effect calls and what it
//! reports, and the whole loop from start-up to a loaded overview.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use district_api::{ApiError, ConversationsQuery, ErrorDetail};
use district_auth::{
    AccessClaims, DrainReport, HandOffNonce, HandOffState, RevokeStatus, SignOutReport,
};
use district_core::Locale;
use district_core::ReauthProof;
use district_core::{
    Auth, CallEngine, ContactWrite, ContactWritten, DistrictApi, Effect, EffectRunner, Event,
    ExchangeFailure, HAND_OFF_CALLBACK_WAIT, InboxEvent, LiveUpdates, MediaCredential, Model,
    Notification, Notifier, OneTimeUrl, OverviewScreen, PickedAttachment, Presence, RestoreError,
    RingSurface, Route, SEARCH_DEBOUNCE, SchedulingEvent, Settings, SignInError, SignedInSession,
    Ticket, TokioClock, TranscriptWatch, Urgency, UrlOpener,
};
use district_core::{
    BillingDestination, EmbeddedView, PlanChoice, PlanTerm, PlanTier, PurchaseSetting,
};
use district_core::{
    CallEnd, CallEvent, CallPhase, DialerEvent, MediaEvent, MediaUpdate, MemberWrite,
    MessagingWrite, MicrophoneState,
};
use district_core::{HQ_VOICE_RELEASE_TIMEOUT, HqVoiceSessionId};
use district_core::{NumberAnswer, NumberCall};
use district_model::BillingHandOffResponse;
use district_model::MetaWindowResponse;
use district_model::{
    AccountBillingResponse, AiDraftResponse, AnalyticsRange, AnalyticsResponse, BlockTarget,
    BlockedContactsResponse, CallDetailResponse, CallMonitorTokenResponse, CallSummary,
    CallTakeoverResponse, CallTranscriptResponse, CallWhisperResponse, CampaignStatusResponse,
    ClearIntelResponse, ContactBlockResponse, ContactDetailResponse, ContactListResponse,
    ContactMutationResponse, ConversationsResponse, CreateContactRequest, DeskLogoRemovalResponse,
    DeskReplyResponse, DeskSettingsPatch, DeskSettingsResponse, DeskTicketCreateResponse,
    DeskTicketDraft, DeskTicketResponse, DeskTicketStatus, DeskTicketStatusResponse,
    DeskTicketsResponse, DeviceListResponse, DeviceRevokeResponse, DraftDeleteResponse,
    DraftListResponse, DraftResponse, DraftSaveRequest, EnrichResponse, HqConfirmResponse,
    HqPendingWrite, HqPromptResponse, HqProposalCancelResponse, HqRole, HqTurn,
    HqVoiceContextResponse, HqVoiceDiscardResponse, HqVoiceEndResponse, HqVoiceProposal,
    HqVoiceScreen, HqVoiceTokenResponse, LiveCallId, MarkReadResponse, MediaUploadResponse,
    MeetRoomName, MeetingDetail, MeetingSummary, MessageSearchResponse, MessageThreadResponse,
    NumberSearch, NumberSearchResponse, OverviewResponse, OwnedNumbersResponse, RoomTokenResponse,
    SchedulingEnableResponse, SchedulingHandOffResponse, SchedulingStatusResponse,
    SendMessageRequest, SendMessageResponse, SettingsSaveResponse, SetupResponse,
    SupportCloseResponse, SupportReplyResponse, SupportRequestCreateResponse, SupportRequestDraft,
    SupportRequestKind, SupportRequestResponse, SupportRequestsResponse, ThreadRef, TimelineCursor,
    TimelineResponse, UnreadCountResponse, UpdateContactRequest, UsageHistoryResponse,
    UsageResponse, WorkflowListResponse, WorkflowRunsResponse, WorkflowToggleResponse,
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
    CallHandlingMode, MessagingChannel, MessagingCredentialSource, TwilioCredentials,
};
use district_model::{
    ConnectionsResponse, ForwardingCheckMode, ForwardingCheckResponse, SetupLookupResponse,
    SetupStep, SetupStepState, SetupTestCallResponse,
};
use district_model::{
    ConversationAssignResponse, WhatsAppTemplatesResponse, WhatsAppWindowResponse,
};
use district_model::{Credential, MfaConfirmation, MfaEnrollment, MfaStatus, ReauthAction};
use serde_json::{Map, Value};

use crate::support::{
    AGENCY, CLIENT, claims, config, content, desktop_fixture, fixture, loaded, monitor_credential,
    overview, takeover_credential, voice_credential, voice_proposal, workspace_list,
};

/// What every fake did, in order.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<String>>>);

impl Log {
    fn push(&self, entry: impl Into<String>) {
        self.0.lock().unwrap().push(entry.into());
    }

    fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

struct FakeApi(Log);

/// How the fake's log marks a read asked for Messenger and Instagram.
fn meta(on: bool) -> &'static str {
    if on { " meta" } else { "" }
}

impl DistrictApi for FakeApi {
    async fn workspace_list(&self) -> Result<WorkspaceListResponse, ApiError> {
        self.0.push("workspace list");
        Ok(workspace_list())
    }

    async fn overview(&self, workspace_id: &str) -> Result<OverviewResponse, ApiError> {
        self.0.push(format!("overview {workspace_id}"));
        Ok(overview(workspace_id, "agency"))
    }

    async fn setup_status(&self, workspace_id: &str) -> Result<SetupResponse, ApiError> {
        self.0.push(format!("setup {workspace_id}"));
        Ok(fixture("district-setup.json"))
    }

    async fn save_setup(
        &self,
        workspace_id: &str,
        steps: &[(SetupStep, SetupStepState)],
        business_facts: Option<&Map<String, Value>>,
    ) -> Result<SetupResponse, ApiError> {
        let steps: Vec<String> = steps
            .iter()
            .map(|(step, state)| format!("{}={}", step.as_str(), state.as_str()))
            .collect();
        let facts: Vec<&String> = business_facts
            .map(|facts| facts.keys().collect())
            .unwrap_or_default();
        self.0
            .push(format!("setup save {workspace_id} {steps:?} {facts:?}"));
        Ok(fixture("district-setup-patch.json"))
    }

    async fn look_up_website(
        &self,
        workspace_id: &str,
        website_url: &str,
        locale: Locale,
    ) -> Result<SetupLookupResponse, ApiError> {
        self.0.push(format!(
            "setup lookup {workspace_id} {website_url} {locale:?}"
        ));
        Ok(fixture("district-setup-lookup.json"))
    }

    async fn place_test_call(
        &self,
        workspace_id: &str,
        phone: &str,
    ) -> Result<SetupTestCallResponse, ApiError> {
        self.0
            .push(format!("setup test call {workspace_id} {phone}"));
        Ok(fixture("district-setup-test-call.json"))
    }

    async fn forwarding_check(
        &self,
        workspace_id: &str,
    ) -> Result<ForwardingCheckResponse, ApiError> {
        self.0.push(format!("forwarding check {workspace_id}"));
        Ok(fixture("district-forwarding-check.json"))
    }

    async fn start_forwarding_check(
        &self,
        workspace_id: &str,
        business_line: &str,
        mode: ForwardingCheckMode,
    ) -> Result<ForwardingCheckResponse, ApiError> {
        self.0.push(format!(
            "forwarding start {workspace_id} {business_line} {}",
            mode.as_str()
        ));
        Ok(fixture("district-forwarding-check-start.json"))
    }

    async fn connections(&self, workspace_id: &str) -> Result<ConnectionsResponse, ApiError> {
        self.0.push(format!("connections {workspace_id}"));
        Ok(fixture("district-connections.json"))
    }

    async fn devices(&self) -> Result<DeviceListResponse, ApiError> {
        self.0.push("devices");
        Ok(fixture("district-devices.json"))
    }

    async fn revoke_device(&self, device_id: &str) -> Result<DeviceRevokeResponse, ApiError> {
        self.0.push(format!("revoke {device_id}"));
        Ok(fixture("district-device-revoke.json"))
    }

    async fn revoke_all_devices(&self) -> Result<DeviceRevokeResponse, ApiError> {
        self.0.push("revoke all");
        Err(server_error())
    }

    async fn mfa_status(&self) -> Result<MfaStatus, ApiError> {
        self.0.push("mfa status");
        Ok(fixture("district-mfa-status.json"))
    }

    async fn mfa_enroll(&self) -> Result<MfaEnrollment, ApiError> {
        self.0.push("mfa enroll");
        Ok(fixture("district-mfa-enroll.json"))
    }

    async fn mfa_confirm(&self, code: &Credential) -> Result<MfaConfirmation, ApiError> {
        self.0.push(format!("mfa confirm {}", code.expose()));
        Ok(fixture("district-mfa-confirm.json"))
    }

    async fn mfa_disable(&self) -> Result<(), ApiError> {
        self.0.push("mfa disable");
        Err(server_error())
    }

    async fn reauthenticate(
        &self,
        action: ReauthAction,
        proof: &ReauthProof,
    ) -> Result<i64, ApiError> {
        self.0.push(format!("reauth {} {proof:?}", action.wire()));
        Ok(300)
    }

    async fn delete_account(&self, confirmation: &str) -> Result<bool, ApiError> {
        self.0.push(format!("delete account {confirmation}"));
        Ok(true)
    }

    async fn conversations(
        &self,
        workspace_id: &str,
        query: ConversationsQuery,
    ) -> Result<ConversationsResponse, ApiError> {
        self.0.push(format!(
            "conversations {workspace_id}{}{}",
            meta(query.meta_channels),
            if query.assignments { " owners" } else { "" }
        ));
        Ok(fixture("district-conversations.json"))
    }

    async fn timeline(
        &self,
        workspace_id: &str,
        thread: &ThreadRef,
        older_than: Option<&TimelineCursor>,
        meta_channels: bool,
    ) -> Result<TimelineResponse, ApiError> {
        let before =
            older_than.map(|cursor| (cursor.before().to_owned(), cursor.before_id().to_owned()));
        self.0.push(format!(
            "timeline {workspace_id} {thread:?} {before:?}{}",
            meta(meta_channels)
        ));
        Ok(fixture("district-timeline.json"))
    }

    async fn unread_count(
        &self,
        workspace_id: &str,
        meta_channels: bool,
    ) -> Result<UnreadCountResponse, ApiError> {
        self.0
            .push(format!("unread {workspace_id}{}", meta(meta_channels)));
        Ok(fixture("district-messages-unread-count.json"))
    }

    async fn search_messages(
        &self,
        workspace_id: &str,
        query: &str,
    ) -> Result<MessageSearchResponse, ApiError> {
        self.0.push(format!("search {workspace_id} {query}"));
        Ok(MessageSearchResponse {
            success: true,
            results: Vec::new(),
            limit: Some(50),
        })
    }

    async fn message_thread(
        &self,
        workspace_id: &str,
        message_id: &str,
        meta_channels: bool,
    ) -> Result<MessageThreadResponse, ApiError> {
        self.0.push(format!(
            "message thread {workspace_id} {message_id}{}",
            meta(meta_channels)
        ));
        Ok(fixture("district-message-thread.json"))
    }

    async fn assign_conversation(
        &self,
        workspace_id: &str,
        thread_key: &str,
        assignee_email: Option<&str>,
    ) -> Result<ConversationAssignResponse, ApiError> {
        self.0.push(format!(
            "assign {workspace_id} {thread_key} {assignee_email:?}"
        ));
        Ok(fixture("district-conversation-assign.json"))
    }

    async fn whatsapp_window(
        &self,
        workspace_id: &str,
        to: &str,
    ) -> Result<WhatsAppWindowResponse, ApiError> {
        self.0.push(format!("whatsapp window {workspace_id} {to}"));
        Ok(fixture("district-whatsapp-window-closed.json"))
    }

    async fn whatsapp_templates(
        &self,
        workspace_id: &str,
        sender_id: &str,
    ) -> Result<WhatsAppTemplatesResponse, ApiError> {
        self.0
            .push(format!("whatsapp templates {workspace_id} {sender_id}"));
        Ok(fixture("district-whatsapp-templates.json"))
    }

    async fn meta_window(
        &self,
        workspace_id: &str,
        channel: &str,
        to: &str,
    ) -> Result<MetaWindowResponse, ApiError> {
        self.0
            .push(format!("meta window {workspace_id} {channel} {to}"));
        Ok(fixture("district-meta-window-human-agent.json"))
    }

    async fn send_message(
        &self,
        workspace_id: &str,
        message: &SendMessageRequest,
    ) -> Result<SendMessageResponse, ApiError> {
        self.0.push(format!(
            "send {workspace_id} {} {}",
            message.channel, message.body
        ));
        Ok(fixture("district-message-send.json"))
    }

    async fn mark_read(
        &self,
        workspace_id: &str,
        thread: &ThreadRef,
    ) -> Result<MarkReadResponse, ApiError> {
        self.0.push(format!("mark read {workspace_id} {thread:?}"));
        Ok(fixture("district-message-mark-read.json"))
    }

    async fn upload_media(
        &self,
        workspace_id: &str,
        file_name: &str,
        mime_type: &str,
        bytes: Vec<u8>,
    ) -> Result<MediaUploadResponse, ApiError> {
        self.0.push(format!(
            "upload {workspace_id} {file_name} {mime_type} {}",
            bytes.len()
        ));
        Ok(fixture("district-media-upload.json"))
    }

    async fn draft(&self, workspace_id: &str, thread_key: &str) -> Result<DraftResponse, ApiError> {
        self.0.push(format!("draft {workspace_id} {thread_key}"));
        Ok(fixture("district-draft.json"))
    }

    async fn drafts(&self, workspace_id: &str) -> Result<DraftListResponse, ApiError> {
        self.0.push(format!("drafts {workspace_id}"));
        Ok(fixture("district-drafts-list.json"))
    }

    async fn save_draft(
        &self,
        workspace_id: &str,
        draft: &DraftSaveRequest,
    ) -> Result<DraftResponse, ApiError> {
        self.0.push(format!(
            "save draft {workspace_id} {} {}",
            draft.thread_key, draft.body
        ));
        Ok(fixture("district-draft-put.json"))
    }

    async fn delete_draft(
        &self,
        workspace_id: &str,
        thread_key: &str,
    ) -> Result<DraftDeleteResponse, ApiError> {
        self.0
            .push(format!("delete draft {workspace_id} {thread_key}"));
        Err(server_error())
    }

    async fn generate_ai_draft(
        &self,
        workspace_id: &str,
        thread: &ThreadRef,
    ) -> Result<AiDraftResponse, ApiError> {
        self.0.push(format!("ai draft {workspace_id} {thread:?}"));
        Ok(fixture("district-ai-draft.json"))
    }

    async fn calls(
        &self,
        workspace_id: &str,
        limit: u32,
        offset: u32,
    ) -> Result<Vec<CallSummary>, ApiError> {
        self.0
            .push(format!("calls {workspace_id} {limit} {offset}"));
        Ok(fixture("district-calls.json"))
    }

    async fn call_detail(
        &self,
        workspace_id: &str,
        call_id: &str,
    ) -> Result<CallDetailResponse, ApiError> {
        self.0.push(format!("call {workspace_id} {call_id}"));
        Ok(fixture("district-call-detail.json"))
    }

    async fn call_transcript(
        &self,
        workspace_id: &str,
        call_id: &str,
    ) -> Result<CallTranscriptResponse, ApiError> {
        self.0.push(format!("transcript {workspace_id} {call_id}"));
        Ok(fixture("district-call-transcript.json"))
    }

    async fn monitor_call(
        &self,
        call_id: &LiveCallId,
    ) -> Result<CallMonitorTokenResponse, ApiError> {
        self.0.push(format!("monitor {call_id}"));
        Ok(monitor_credential())
    }

    async fn take_over_call(
        &self,
        workspace_id: &str,
        call_id: &LiveCallId,
    ) -> Result<CallTakeoverResponse, ApiError> {
        self.0.push(format!("takeover {workspace_id} {call_id}"));
        Ok(takeover_credential())
    }

    async fn call_whisper(
        &self,
        workspace_id: &str,
        call_id: &LiveCallId,
        whisper: &str,
    ) -> Result<CallWhisperResponse, ApiError> {
        self.0
            .push(format!("whisper {workspace_id} {call_id} {whisper}"));
        Ok(CallWhisperResponse { success: true })
    }

    async fn contacts(
        &self,
        workspace_id: &str,
        limit: u32,
        offset: u32,
    ) -> Result<ContactListResponse, ApiError> {
        self.0
            .push(format!("contacts {workspace_id} {limit} {offset}"));
        Ok(fixture("district-contacts.json"))
    }

    async fn contact(
        &self,
        workspace_id: &str,
        contact_id: &str,
    ) -> Result<ContactDetailResponse, ApiError> {
        self.0.push(format!("contact {workspace_id} {contact_id}"));
        Ok(fixture("district-contact-detail.json"))
    }

    async fn blocked_contacts(
        &self,
        workspace_id: &str,
    ) -> Result<BlockedContactsResponse, ApiError> {
        self.0.push(format!("blocked {workspace_id}"));
        Ok(BlockedContactsResponse {
            success: true,
            blocked: Vec::new(),
        })
    }

    async fn create_contact(
        &self,
        workspace_id: &str,
        contact: &CreateContactRequest,
    ) -> Result<ContactMutationResponse, ApiError> {
        self.0
            .push(format!("create contact {workspace_id} {}", contact.name));
        Ok(ContactMutationResponse {
            success: true,
            id: Some("contact_new".to_owned()),
        })
    }

    async fn update_contact(
        &self,
        workspace_id: &str,
        change: &UpdateContactRequest,
    ) -> Result<ContactMutationResponse, ApiError> {
        self.0.push(format!(
            "update contact {workspace_id} {}",
            change.contact_id
        ));
        Ok(fixture("district-contact-update.json"))
    }

    async fn delete_contact(
        &self,
        workspace_id: &str,
        contact_id: &str,
    ) -> Result<ContactMutationResponse, ApiError> {
        self.0
            .push(format!("delete contact {workspace_id} {contact_id}"));
        Ok(fixture("district-contact-delete.json"))
    }

    async fn enrich_contact(
        &self,
        workspace_id: &str,
        contact_id: &str,
    ) -> Result<EnrichResponse, ApiError> {
        self.0.push(format!("enrich {workspace_id} {contact_id}"));
        Ok(fixture("district-enrich.json"))
    }

    async fn clear_contact_intel(
        &self,
        workspace_id: &str,
        contact_id: &str,
    ) -> Result<ClearIntelResponse, ApiError> {
        self.0
            .push(format!("clear intel {workspace_id} {contact_id}"));
        Ok(fixture("district-clear-intel.json"))
    }

    async fn set_contact_blocked(
        &self,
        workspace_id: &str,
        target: &BlockTarget,
        blocked: bool,
    ) -> Result<ContactBlockResponse, ApiError> {
        self.0
            .push(format!("block {workspace_id} {target:?} {blocked}"));
        Ok(blocked_answer(blocked))
    }

    async fn hq_prompt(
        &self,
        workspace_id: &str,
        prompt: &str,
        history: &[HqTurn],
    ) -> Result<HqPromptResponse, ApiError> {
        self.0.push(format!(
            "hq {workspace_id} {prompt} after {}",
            history.len()
        ));
        Ok(fixture("district-hq-pending-write.json"))
    }

    async fn hq_confirm(
        &self,
        workspace_id: &str,
        proposal: &HqPendingWrite,
    ) -> Result<HqConfirmResponse, ApiError> {
        self.0
            .push(format!("hq confirm {workspace_id} {}", proposal.tool));
        Ok(fixture("district-hq-confirm.json"))
    }

    async fn hq_voice_token(
        &self,
        workspace_id: &str,
        locale: Locale,
        history: &[HqTurn],
    ) -> Result<HqVoiceTokenResponse, ApiError> {
        self.0.push(format!(
            "hq voice {workspace_id} {locale:?} after {}",
            history.len()
        ));
        Ok(voice_credential())
    }

    async fn hq_confirm_voice(
        &self,
        workspace_id: &str,
        proposal: &HqVoiceProposal,
    ) -> Result<HqConfirmResponse, ApiError> {
        self.0.push(format!(
            "hq voice confirm {workspace_id} {} {}",
            proposal.proposal_id, proposal.tool
        ));
        Ok(fixture("district-hq-confirm.json"))
    }

    async fn hq_proposal_cancel(
        &self,
        workspace_id: &str,
        proposal_id: &str,
    ) -> Result<HqProposalCancelResponse, ApiError> {
        self.0
            .push(format!("hq voice cancel {workspace_id} {proposal_id}"));
        Ok(HqProposalCancelResponse { success: true })
    }

    async fn hq_voice_end(
        &self,
        workspace_id: &str,
        session_id: &str,
    ) -> Result<HqVoiceEndResponse, ApiError> {
        self.0
            .push(format!("hq voice end {workspace_id} {session_id}"));
        voice_release(session_id).await?;
        Ok(HqVoiceEndResponse {
            success: true,
            ended: true,
        })
    }

    async fn hq_voice_discard(
        &self,
        workspace_id: &str,
        session_id: &str,
    ) -> Result<HqVoiceDiscardResponse, ApiError> {
        self.0
            .push(format!("hq voice discard {workspace_id} {session_id}"));
        voice_release(session_id).await?;
        Ok(HqVoiceDiscardResponse {
            success: true,
            discarded: session_id != "too-old",
        })
    }

    async fn hq_voice_context(
        &self,
        workspace_id: &str,
        room_name: &str,
        screen: &HqVoiceScreen,
    ) -> Result<HqVoiceContextResponse, ApiError> {
        self.0.push(format!(
            "hq voice context {workspace_id} {room_name} {} {}",
            screen.version, screen.page
        ));
        Err(server_error())
    }

    async fn analytics(
        &self,
        workspace_id: &str,
        range: AnalyticsRange,
    ) -> Result<AnalyticsResponse, ApiError> {
        self.0
            .push(format!("analytics {workspace_id} {}", range.as_str()));
        Ok(fixture("district-analytics.json"))
    }

    async fn usage(&self, workspace_id: &str) -> Result<UsageResponse, ApiError> {
        self.0.push(format!("usage {workspace_id}"));
        Ok(fixture("district-usage.json"))
    }

    async fn usage_history(
        &self,
        workspace_id: &str,
        months: u32,
    ) -> Result<UsageHistoryResponse, ApiError> {
        self.0
            .push(format!("usage history {workspace_id} {months}"));
        Ok(fixture("district-usage-history.json"))
    }

    async fn number_search(
        &self,
        workspace_id: &str,
        search: &NumberSearch,
    ) -> Result<NumberSearchResponse, ApiError> {
        self.0.push(format!(
            "number search {workspace_id} {:?}",
            search.area_code
        ));
        Ok(fixture("district-numbers-search.json"))
    }

    async fn owned_numbers(&self, workspace_id: &str) -> Result<OwnedNumbersResponse, ApiError> {
        self.0.push(format!("owned numbers {workspace_id}"));
        Ok(fixture("district-provider-numbers.json"))
    }

    async fn number_call(
        &self,
        workspace_id: &str,
        call: &NumberCall,
    ) -> Result<NumberAnswer, ApiError> {
        self.0.push(format!("number call {workspace_id} {call:?}"));
        Ok(NumberAnswer::Configured)
    }

    async fn workspace_billing(
        &self,
        workspace_id: &str,
    ) -> Result<WorkspaceBillingResponse, ApiError> {
        self.0.push(format!("workspace billing {workspace_id}"));
        Ok(fixture("district-workspace-billing.json"))
    }

    async fn account_billing(&self) -> Result<AccountBillingResponse, ApiError> {
        self.0.push("account billing");
        Ok(fixture("district-billing.json"))
    }

    async fn save_language(&self, locale: &'static str) -> Result<SettingsSaveResponse, ApiError> {
        self.0.push(format!("settings language {locale}"));
        Ok(fixture("district-settings-save.json"))
    }

    async fn workflows(&self, workspace_id: &str) -> Result<WorkflowListResponse, ApiError> {
        self.0.push(format!("workflows {workspace_id}"));
        Ok(fixture("district-workflows.json"))
    }

    async fn workflow_runs(
        &self,
        workspace_id: &str,
        workflow_id: &str,
        limit: u32,
        offset: u32,
    ) -> Result<WorkflowRunsResponse, ApiError> {
        self.0.push(format!(
            "runs {workspace_id} {workflow_id} {limit} {offset}"
        ));
        Ok(fixture("district-workflow-runs.json"))
    }

    async fn set_workflow_active(
        &self,
        workspace_id: &str,
        workflow_id: &str,
        active: bool,
    ) -> Result<WorkflowToggleResponse, ApiError> {
        self.0
            .push(format!("workflow {workspace_id} {workflow_id} {active}"));
        Ok(fixture("district-workflow-toggle.json"))
    }

    async fn campaign_status(
        &self,
        workspace_id: &str,
    ) -> Result<CampaignStatusResponse, ApiError> {
        self.0.push(format!("campaign {workspace_id}"));
        Ok(fixture("district-campaign-status.json"))
    }

    async fn set_campaign_enabled(
        &self,
        workspace_id: &str,
        enabled: bool,
    ) -> Result<CampaignStatusResponse, ApiError> {
        self.0.push(format!("campaign {workspace_id} {enabled}"));
        Ok(fixture("district-campaign-pause.json"))
    }

    async fn scheduling_status(
        &self,
        workspace_id: &str,
    ) -> Result<SchedulingStatusResponse, ApiError> {
        self.0.push(format!("scheduling {workspace_id}"));
        Ok(fixture("district-scheduling-status-ready.json"))
    }

    async fn enable_scheduling(
        &self,
        workspace_id: &str,
    ) -> Result<SchedulingEnableResponse, ApiError> {
        self.0.push(format!("enable scheduling {workspace_id}"));
        Ok(fixture("district-scheduling-enable.json"))
    }

    async fn scheduling_hand_off(
        &self,
        workspace_id: &str,
        next: Option<&str>,
        nonce: Option<&str>,
    ) -> Result<SchedulingHandOffResponse, ApiError> {
        self.0
            .push(format!("hand-off {workspace_id} {next:?} {nonce:?}"));
        Ok(desktop_fixture("district-scheduling-handoff.json"))
    }

    async fn scheduling_admin(
        &self,
        workspace_id: &str,
        request: &district_model::SchedulingAdminRequest,
    ) -> Result<district_model::SchedulingAdminReply, ApiError> {
        self.0.push(format!(
            "scheduling admin {workspace_id} {:?}",
            request.op().map(|op| op.as_str())
        ));
        Ok(district_model::SchedulingAdminReply::Done(
            district_model::SchedulingAdminData::Done(district_model::SchedulingOk { ok: true }),
        ))
    }

    async fn scheduling_sign_in(
        &self,
        workspace_id: &str,
        next: &str,
    ) -> Result<district_model::SchedulingSecret, ApiError> {
        self.0
            .push(format!("scheduling sign-in {workspace_id} {next}"));
        Ok(district_model::SchedulingSecret::new(
            "https://book.example.com/v1/auth/sso?token=t",
        ))
    }

    async fn billing_hand_off(
        &self,
        workspace_id: Option<&str>,
        next: &str,
        nonce: Option<&str>,
    ) -> Result<BillingHandOffResponse, ApiError> {
        self.0.push(format!(
            "billing hand-off {workspace_id:?} {next} {nonce:?}"
        ));
        Ok(desktop_fixture("district-scheduling-handoff.json"))
    }

    async fn desk_settings(&self, workspace_id: &str) -> Result<DeskSettingsResponse, ApiError> {
        self.0.push(format!("desk settings {workspace_id}"));
        Ok(fixture("district-desk-settings.json"))
    }

    async fn save_desk_settings(
        &self,
        workspace_id: &str,
        patch: &DeskSettingsPatch,
    ) -> Result<DeskSettingsResponse, ApiError> {
        self.0.push(format!(
            "save desk settings {workspace_id} {:?}",
            patch.enabled
        ));
        Ok(fixture("district-desk-settings-patch.json"))
    }

    async fn upload_desk_logo(
        &self,
        workspace_id: &str,
        file_name: &str,
        mime_type: &str,
        bytes: Vec<u8>,
    ) -> Result<DeskSettingsResponse, ApiError> {
        self.0.push(format!(
            "desk logo {workspace_id} {file_name} {mime_type} {}",
            bytes.len()
        ));
        Ok(fixture("district-desk-logo.json"))
    }

    async fn delete_desk_logo(
        &self,
        workspace_id: &str,
    ) -> Result<DeskLogoRemovalResponse, ApiError> {
        self.0.push(format!("delete desk logo {workspace_id}"));
        Ok(fixture("district-desk-logo-delete.json"))
    }

    async fn desk_tickets(
        &self,
        workspace_id: &str,
        status: Option<DeskTicketStatus>,
    ) -> Result<DeskTicketsResponse, ApiError> {
        self.0
            .push(format!("desk tickets {workspace_id} {status:?}"));
        Ok(fixture("district-desk-tickets.json"))
    }

    async fn create_desk_ticket(
        &self,
        workspace_id: &str,
        draft: &DeskTicketDraft,
        idempotency_key: Option<&str>,
    ) -> Result<DeskTicketCreateResponse, ApiError> {
        self.0.push(format!(
            "create desk ticket {workspace_id} {} {}",
            draft.subject,
            idempotency_key.map_or(0, str::len)
        ));
        Ok(fixture("district-desk-ticket-create.json"))
    }

    async fn desk_ticket(
        &self,
        workspace_id: &str,
        ticket_id: &str,
    ) -> Result<DeskTicketResponse, ApiError> {
        self.0
            .push(format!("desk ticket {workspace_id} {ticket_id}"));
        Ok(fixture("district-desk-ticket.json"))
    }

    async fn reply_to_desk_ticket(
        &self,
        workspace_id: &str,
        ticket_id: &str,
        message: &str,
        idempotency_key: Option<&str>,
    ) -> Result<DeskReplyResponse, ApiError> {
        self.0.push(format!(
            "desk reply {workspace_id} {ticket_id} {message} {}",
            idempotency_key.map_or(0, str::len)
        ));
        Ok(fixture("district-desk-ticket-reply.json"))
    }

    async fn set_desk_ticket_status(
        &self,
        workspace_id: &str,
        ticket_id: &str,
        status: DeskTicketStatus,
    ) -> Result<DeskTicketStatusResponse, ApiError> {
        self.0.push(format!(
            "desk status {workspace_id} {ticket_id} {}",
            status.as_str()
        ));
        Ok(fixture("district-desk-ticket-status.json"))
    }

    async fn support_requests(
        &self,
        workspace_id: &str,
    ) -> Result<SupportRequestsResponse, ApiError> {
        self.0.push(format!("support {workspace_id}"));
        Ok(fixture("district-support-requests.json"))
    }

    async fn create_support_request(
        &self,
        workspace_id: &str,
        draft: &SupportRequestDraft,
        idempotency_key: Option<&str>,
    ) -> Result<SupportRequestCreateResponse, ApiError> {
        self.0.push(format!(
            "create support {workspace_id} {} {}",
            draft.subject,
            idempotency_key.map_or(0, str::len)
        ));
        Ok(fixture("district-support-request-create.json"))
    }

    async fn support_request(
        &self,
        workspace_id: &str,
        key: &str,
    ) -> Result<SupportRequestResponse, ApiError> {
        self.0.push(format!("support request {workspace_id} {key}"));
        Ok(fixture("district-support-request.json"))
    }

    async fn reply_to_support_request(
        &self,
        workspace_id: &str,
        key: &str,
        body: &str,
    ) -> Result<SupportReplyResponse, ApiError> {
        self.0
            .push(format!("support reply {workspace_id} {key} {body}"));
        Ok(fixture("district-support-reply.json"))
    }

    async fn close_support_request(
        &self,
        workspace_id: &str,
        key: &str,
    ) -> Result<SupportCloseResponse, ApiError> {
        self.0.push(format!("support close {workspace_id} {key}"));
        Ok(fixture("district-support-close.json"))
    }

    async fn meetings(&self, workspace_id: &str) -> Result<Vec<MeetingSummary>, ApiError> {
        self.0.push(format!("meetings {workspace_id}"));
        Ok(fixture("district-meetings.json"))
    }

    async fn meeting_detail(
        &self,
        workspace_id: &str,
        meeting_id: &str,
    ) -> Result<MeetingDetail, ApiError> {
        self.0.push(format!("meeting {workspace_id} {meeting_id}"));
        Ok(fixture("district-meeting-detail.json"))
    }

    async fn room_token(&self, room: &MeetRoomName) -> Result<RoomTokenResponse, ApiError> {
        self.0.push(format!("room token {room}"));
        Ok(fixture("district-room-token.json"))
    }

    async fn workspace_config(
        &self,
        workspace_id: &str,
    ) -> Result<WorkspaceConfigResponse, ApiError> {
        self.0.push(format!("config {workspace_id}"));
        Ok(fixture("district-workspace-config.json"))
    }

    async fn save_tools(
        &self,
        workspace_id: &str,
        allowed_tools: &[String],
    ) -> Result<WorkspaceSaveResponse, ApiError> {
        self.0
            .push(format!("save tools {workspace_id} {allowed_tools:?}"));
        Ok(fixture("district-tools-patch.json"))
    }

    async fn save_directory(
        &self,
        workspace_id: &str,
        entries: &[DirectoryEntry],
    ) -> Result<WorkspaceSaveResponse, ApiError> {
        let names: Vec<&str> = entries.iter().map(DirectoryEntry::name).collect();
        self.0
            .push(format!("save directory {workspace_id} {names:?}"));
        Ok(fixture("district-directory-patch.json"))
    }

    async fn save_routing_rules(
        &self,
        workspace_id: &str,
        rules: &[RoutingRule],
    ) -> Result<WorkspaceSaveResponse, ApiError> {
        self.0
            .push(format!("save rules {workspace_id} {}", rules.len()));
        Ok(fixture("district-routing-patch.json"))
    }

    async fn persona_options(
        &self,
        workspace_id: &str,
    ) -> Result<PersonaOptionsResponse, ApiError> {
        self.0.push(format!("persona options {workspace_id}"));
        Ok(fixture("district-persona-options.json"))
    }

    async fn voice_studio(&self, workspace_id: &str) -> Result<VoiceStudioResponse, ApiError> {
        self.0.push(format!("voice studio {workspace_id}"));
        Ok(fixture("district-voice-studio.json"))
    }

    async fn save_persona(
        &self,
        workspace_id: &str,
        patch: &PersonaPatch,
    ) -> Result<WorkspaceSaveResponse, ApiError> {
        self.0.push(format!(
            "save persona {workspace_id} {}",
            serde_json::to_string(patch).unwrap()
        ));
        Ok(fixture("district-persona-patch.json"))
    }

    async fn persona_preview_token(
        &self,
        workspace_id: &str,
        form: &PersonaPreviewForm,
    ) -> Result<PersonaPreviewTokenResponse, ApiError> {
        self.0
            .push(format!("preview {workspace_id} {:?}", form.greeting));
        Ok(fixture("district-persona-preview-token.json"))
    }

    async fn knowledge_documents(
        &self,
        workspace_id: &str,
    ) -> Result<KnowledgeListResponse, ApiError> {
        self.0.push(format!("knowledge {workspace_id}"));
        Ok(fixture("district-knowledge.json"))
    }

    async fn add_knowledge_document(
        &self,
        workspace_id: &str,
        draft: &KnowledgeDocumentDraft,
    ) -> Result<KnowledgeCreateResponse, ApiError> {
        self.0
            .push(format!("add document {workspace_id} {}", draft.title));
        Ok(fixture("district-knowledge-create.json"))
    }

    async fn delete_knowledge_document(
        &self,
        workspace_id: &str,
        document_id: &str,
    ) -> Result<KnowledgeDeleteResponse, ApiError> {
        self.0
            .push(format!("delete document {workspace_id} {document_id}"));
        Err(server_error())
    }

    async fn knowledge_mode(&self, workspace_id: &str) -> Result<KnowledgeModeResponse, ApiError> {
        self.0.push(format!("knowledge mode {workspace_id}"));
        Ok(fixture("district-knowledge-mode.json"))
    }

    async fn set_knowledge_mode(
        &self,
        workspace_id: &str,
        mode: KnowledgeMode,
    ) -> Result<KnowledgeModeResponse, ApiError> {
        self.0.push(format!(
            "set knowledge mode {workspace_id} {}",
            mode.as_str()
        ));
        Ok(fixture("district-knowledge-mode-patch.json"))
    }

    async fn messaging(&self, workspace_id: &str) -> Result<MessagingResponse, ApiError> {
        self.0.push(format!("messaging {workspace_id}"));
        Ok(fixture("district-messaging.json"))
    }

    async fn save_messaging_account(
        &self,
        workspace_id: &str,
        save: &MessagingAccountSave,
    ) -> Result<MessagingAccountSaveResponse, ApiError> {
        self.0.push(format!(
            "save account {workspace_id} {}",
            serde_json::to_string(save).unwrap()
        ));
        Ok(fixture("district-messaging-upsert.json"))
    }

    async fn set_default_messaging_account(
        &self,
        workspace_id: &str,
        change: &MessagingSetDefault,
    ) -> Result<MessagingDefaultResponse, ApiError> {
        self.0.push(format!(
            "default account {workspace_id} {}",
            change.account_id
        ));
        Ok(fixture("district-messaging-set-default.json"))
    }

    async fn set_messaging_channel_default(
        &self,
        workspace_id: &str,
        change: &MessagingSetChannelDefault,
    ) -> Result<MessagingChannelDefaultResponse, ApiError> {
        self.0.push(format!(
            "channel default {workspace_id} {:?} {}",
            change.channel, change.account_id
        ));
        Ok(fixture("district-messaging-channel-default.json"))
    }

    async fn delete_messaging_account(
        &self,
        workspace_id: &str,
        delete: &MessagingDelete,
    ) -> Result<MessagingDefaultResponse, ApiError> {
        self.0.push(format!(
            "delete account {workspace_id} {}",
            delete.account_id
        ));
        Ok(fixture("district-messaging-delete.json"))
    }

    async fn save_creator_cell_number(
        &self,
        workspace_id: &str,
        change: &MessagingCreatorCell,
    ) -> Result<MessagingMetaResponse, ApiError> {
        self.0.push(format!(
            "creator cell {workspace_id} {}",
            change.creator_cell_number
        ));
        Ok(fixture("district-messaging-meta.json"))
    }

    async fn test_messaging_credentials(
        &self,
        workspace_id: &str,
        credentials: &MessagingCredentials,
    ) -> Result<MessagingTestResponse, ApiError> {
        self.0.push(format!(
            "test credentials {workspace_id} {}",
            serde_json::to_string(credentials).unwrap()
        ));
        Ok(fixture("district-messaging-test-rejected.json"))
    }

    async fn call_handling(&self, workspace_id: &str) -> Result<CallHandlingResponse, ApiError> {
        self.0.push(format!("call handling {workspace_id}"));
        Ok(handling_answer("ai_first", 20))
    }

    async fn save_call_handling(
        &self,
        workspace_id: &str,
        patch: &CallHandlingPatch,
    ) -> Result<CallHandlingResponse, ApiError> {
        self.0.push(format!(
            "save call handling {workspace_id} {}",
            serde_json::to_string(patch).unwrap()
        ));
        Ok(handling_answer("app_first", 12))
    }

    async fn availability(&self, workspace_id: &str) -> Result<AvailabilityResponse, ApiError> {
        self.0.push(format!("availability {workspace_id}"));
        Ok(available(true))
    }

    async fn set_availability(
        &self,
        workspace_id: &str,
        available_for_calls: bool,
    ) -> Result<AvailabilityResponse, ApiError> {
        self.0.push(format!(
            "set availability {workspace_id} {available_for_calls}"
        ));
        Ok(available(available_for_calls))
    }

    async fn members(&self, workspace_id: &str) -> Result<MemberListResponse, ApiError> {
        self.0.push(format!("members {workspace_id}"));
        Ok(fixture("district-members.json"))
    }

    async fn add_member(
        &self,
        workspace_id: &str,
        email: &str,
        role: MemberRole,
    ) -> Result<MemberResponse, ApiError> {
        self.0.push(format!(
            "add member {workspace_id} {email} {}",
            role.as_str()
        ));
        Ok(fixture("district-member-add.json"))
    }

    async fn change_member_role(
        &self,
        workspace_id: &str,
        email: &str,
        role: MemberRole,
    ) -> Result<MemberResponse, ApiError> {
        self.0.push(format!(
            "member role {workspace_id} {email} {}",
            role.as_str()
        ));
        Ok(fixture("district-member-role-patch.json"))
    }

    async fn remove_member(
        &self,
        workspace_id: &str,
        email: &str,
    ) -> Result<MemberRemovalResponse, ApiError> {
        self.0.push(format!("remove member {workspace_id} {email}"));
        Ok(fixture("district-member-remove.json"))
    }

    async fn rename_workspace(
        &self,
        workspace_id: &str,
        name: &str,
    ) -> Result<RenameResponse, ApiError> {
        self.0.push(format!("rename {workspace_id} {name}"));
        Ok(fixture("district-rename.json"))
    }

    async fn dial(&self, workspace_id: &str, to: &str) -> Result<DialResponse, ApiError> {
        self.0.push(format!("dial {workspace_id} {to}"));
        Ok(fixture("district-dial.json"))
    }

    async fn answer_call(
        &self,
        workspace_id: &str,
        call_id: &str,
    ) -> Result<CallAnswerResponse, ApiError> {
        self.0.push(format!("answer {workspace_id} {call_id}"));
        Ok(fixture("district-call-answer.json"))
    }

    async fn hang_up_call(
        &self,
        workspace_id: &str,
        call_id: &str,
    ) -> Result<CallHangUpResponse, ApiError> {
        self.0.push(format!("hang up {workspace_id} {call_id}"));
        Err(server_error())
    }

    async fn decline_call(
        &self,
        workspace_id: &str,
        call_id: &str,
    ) -> Result<CallDeclineResponse, ApiError> {
        self.0.push(format!("decline {workspace_id} {call_id}"));
        Err(server_error())
    }
}

fn handling_answer(mode: &str, seconds: i64) -> CallHandlingResponse {
    CallHandlingResponse {
        success: true,
        call_handling: mode.to_owned(),
        app_ring_seconds: seconds,
    }
}

fn available(available_for_calls: bool) -> AvailabilityResponse {
    AvailabilityResponse {
        success: true,
        available_for_calls,
        reason: None,
    }
}

fn blocked_answer(blocked: bool) -> ContactBlockResponse {
    ContactBlockResponse {
        success: true,
        contact_id: "contact_contract_1".to_owned(),
        name: "Contract Test Caller".to_owned(),
        phone_number: None,
        blocked_at: blocked.then(|| "2026-09-26T12:00:00.000Z".to_owned()),
    }
}

struct FakeLive(Log);

impl LiveUpdates for FakeLive {
    async fn watch(&self, _revision: Ticket, workspace_ids: Vec<String>) {
        self.0.push(format!("watch {workspace_ids:?}"));
    }

    async fn watch_transcript(&self, _revision: Ticket, transcript: Option<TranscriptWatch>) {
        self.0.push(format!("watch transcript {transcript:?}"));
    }
}

struct FakeNotifier(Log);

impl Notifier for FakeNotifier {
    fn notify(&self, notification: &Notification) {
        self.0.push(format!(
            "notify {} {}: {}",
            notification.id, notification.title, notification.body
        ));
    }

    fn withdraw(&self, id: &str) {
        self.0.push(format!("withdraw {id}"));
    }
}

struct FakePresence(Log);

impl Presence for FakePresence {
    async fn set(&self, _revision: Ticket, registered: bool) -> Result<(), ApiError> {
        self.0.push(format!("presence {registered}"));
        if registered {
            Ok(())
        } else {
            Err(server_error())
        }
    }
    async fn unregister_all(&self, _revision: Ticket) -> Result<(), ApiError> {
        self.0.push("presence all");
        Ok(())
    }
}

struct FakeEngine(Log);

impl CallEngine for FakeEngine {
    async fn connect(&self, _session: Ticket, credential: MediaCredential, microphone: bool) {
        self.0.push(format!(
            "connect {} passphrase {} microphone {microphone}",
            credential.url(),
            credential.passphrase().is_some()
        ));
    }

    async fn set_microphone(&self, _session: Ticket, enabled: bool) {
        self.0.push(format!("microphone {enabled}"));
    }

    async fn disconnect(&self, _session: Ticket) {
        self.0.push("disconnect");
    }
}

struct FakeRing(Log);

impl RingSurface for FakeRing {
    fn start_ringtone(&self) {
        self.0.push("ringtone on");
    }

    fn stop_ringtone(&self) {
        self.0.push("ringtone off");
    }

    fn present_window(&self) {
        self.0.push("present window");
    }
}

struct FakeAuth(Log);

impl Auth for FakeAuth {
    async fn restore(&self) -> Result<AccessClaims, RestoreError> {
        self.0.push("restore");
        Ok(claims())
    }

    fn begin_sign_in(&self) -> String {
        self.0.push("begin sign-in");
        "https://www.distronode.com/auth/native?state=s".to_owned()
    }

    fn cancel_sign_in(&self) {
        self.0.push("cancel sign-in");
    }

    async fn complete_sign_in(&self, callback: &str) -> Result<SignedInSession, SignInError> {
        self.0.push(format!("complete {callback}"));
        Err(SignInError::Exchange(ExchangeFailure::Rejected))
    }

    async fn sign_out(&self, _revision: Ticket) -> SignOutReport {
        self.0.push("sign out");
        signed_out()
    }

    async fn drain_revoke_outbox(&self) -> DrainReport {
        self.0.push("drain outbox");
        DrainReport::default()
    }

    async fn save_session(&self) {
        self.0.push("save session");
    }
}

struct FakeSettings(
    Mutex<Option<String>>,
    Log,
    Mutex<bool>,
    Mutex<Option<PurchaseSetting>>,
);

impl Settings for FakeSettings {
    fn last_workspace(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }

    fn set_last_workspace(&self, workspace_id: Option<&str>) {
        self.1.push(format!("remember {workspace_id:?}"));
        *self.0.lock().unwrap() = workspace_id.map(str::to_owned);
    }

    fn ring_on_this_computer(&self) -> bool {
        *self.2.lock().unwrap()
    }

    fn set_ring_on_this_computer(&self, ring_here: bool) {
        self.1.push(format!("ring here {ring_here}"));
        *self.2.lock().unwrap() = ring_here;
    }

    fn purchases(&self) -> Option<PurchaseSetting> {
        *self.3.lock().unwrap()
    }

    fn set_purchases(&self, setting: PurchaseSetting) {
        self.1.push(format!("purchases {setting:?}"));
        *self.3.lock().unwrap() = Some(setting);
    }
}

struct FakeOpener(bool, Log);

impl UrlOpener for FakeOpener {
    async fn open(&self, url: &str) -> bool {
        self.1.push(format!("open {url}"));
        self.0
    }

    async fn open_embedded(&self, url: &str, view: EmbeddedView) -> bool {
        self.1.push(format!("embed {view:?} {url}"));
        self.0
    }
}

/// An opener that leaves `open_embedded` to the trait's default, as an app
/// written before it existed does.
struct BrowserOnlyOpener;

impl UrlOpener for BrowserOnlyOpener {
    async fn open(&self, _url: &str) -> bool {
        true
    }
}

type Runner = EffectRunner<
    FakeApi,
    FakeAuth,
    FakeSettings,
    FakeOpener,
    TokioClock,
    FakeLive,
    FakeNotifier,
    FakePresence,
    FakeEngine,
    FakeRing,
>;

/// A runner over fakes that log what they are asked, with "ring on this
/// computer" off, so a loop run to its end sets no heartbeat going.
fn fakes(remembered: Option<&str>, browser: bool) -> (Runner, Log) {
    let log = Log::default();
    let runner = EffectRunner::new(
        FakeApi(log.clone()),
        FakeAuth(log.clone()),
        FakeSettings(
            Mutex::new(remembered.map(str::to_owned)),
            log.clone(),
            Mutex::new(false),
            Mutex::new(None),
        ),
        FakeOpener(browser, log.clone()),
        TokioClock,
        FakeLive(log.clone()),
        FakeNotifier(log.clone()),
        FakePresence(log.clone()),
        FakeEngine(log.clone()),
        FakeRing(log.clone()),
    );
    (runner, log)
}

/// How the fake service answers a voice session's end or discard, by its id:
/// `hangs` never answers, `fails` is refused, any other is answered (and a
/// discard of `too-old` declined, as the service declines a session minted
/// more than moments ago).
async fn voice_release(session_id: &str) -> Result<(), ApiError> {
    match session_id {
        "hangs" => std::future::pending().await,
        "fails" => Err(server_error()),
        _ => Ok(()),
    }
}

fn server_error() -> ApiError {
    ApiError::Server {
        status: 503,
        detail: ErrorDetail::default(),
    }
}

fn signed_out() -> SignOutReport {
    SignOutReport {
        presence_unregistered: true,
        revoke: RevokeStatus::Revoked,
        cleared: Ok(()),
    }
}

/// A ticket. The runner carries tickets through without reading them.
fn a_ticket() -> Ticket {
    crate::support::ticket(&Model::new(config()).1[1])
}

/// The nonce in a hand-off answer the runner tests use, and the nonce it
/// becomes: a hand-off's link is only ever asked for bound to one.
const RUNNER_NONCE: &str = "r0nce-r0nce_r0nce-r0nce_r0nce-r0nce_r0nce-r";

fn a_nonce() -> HandOffNonce {
    let state = HandOffState::generate();
    state
        .check(&format!(
            "districtai://handoff?state={}&nonce={RUNNER_NONCE}",
            state.as_str()
        ))
        .unwrap()
}

/// An API that keeps no saved reads (the trait's default) never says a saved
/// copy is on screen, even after a read.
#[tokio::test]
async fn an_api_without_saved_reads_never_shows_a_saved_copy() {
    let (runner, _log) = fakes(None, true);
    assert_eq!(runner.showing_saved_since(), None);
    runner
        .run(Effect::LoadWorkspaces { ticket: a_ticket() })
        .await;
    assert_eq!(runner.showing_saved_since(), None);
}

/// The setup wizard's effects reach the API and come back with its answers.
#[tokio::test]
async fn the_setup_wizard_effects_call_the_api_and_report_back() {
    let (runner, log) = fakes(Some(CLIENT), true);
    let ticket = a_ticket();
    let workspace_id = AGENCY.to_owned();
    let mut facts = Map::new();
    facts.insert("timezone".to_owned(), Value::from("America/Toronto"));
    // Each names the ticket its event comes back with.
    let save = Effect::SaveSetupWizard {
        ticket,
        workspace_id: workspace_id.clone(),
        steps: vec![(SetupStep::Business, SetupStepState::Skipped)],
        business_facts: Some(facts),
    };
    assert_eq!(save.ticket(), Some(ticket));
    assert_eq!(
        runner
            .run(Effect::LoadSetupWizard {
                ticket,
                workspace_id: workspace_id.clone()
            })
            .await,
        Some(Event::SetupWizardLoaded {
            ticket,
            result: Ok(fixture("district-setup.json"))
        })
    );
    assert_eq!(
        runner.run(save).await,
        Some(Event::SetupWizardSaved {
            ticket,
            result: Ok(fixture("district-setup-patch.json"))
        })
    );
    assert_eq!(
        runner
            .run(Effect::ReadSetupWebsite {
                ticket,
                workspace_id: workspace_id.clone(),
                website_url: "https://example.com/".to_owned(),
                locale: Locale::FrCa,
            })
            .await,
        Some(Event::SetupWebsiteRead {
            ticket,
            result: Ok(fixture("district-setup-lookup.json"))
        })
    );
    assert_eq!(
        runner
            .run(Effect::PlaceSetupTestCall {
                ticket,
                workspace_id: workspace_id.clone(),
                phone: "+14165550142".to_owned(),
            })
            .await,
        Some(Event::SetupTestCallPlaced {
            ticket,
            result: Ok(fixture("district-setup-test-call.json"))
        })
    );
    assert_eq!(
        runner
            .run(Effect::LoadSetupForwardingCheck {
                ticket,
                workspace_id: workspace_id.clone()
            })
            .await,
        Some(Event::SetupForwardingRead {
            ticket,
            result: Ok(fixture("district-forwarding-check.json"))
        })
    );
    assert_eq!(
        runner
            .run(Effect::StartSetupForwardingCheck {
                ticket,
                workspace_id: workspace_id.clone(),
                business_line: "+14165550123".to_owned(),
                mode: ForwardingCheckMode::Unanswered,
            })
            .await,
        Some(Event::SetupForwardingRead {
            ticket,
            result: Ok(fixture("district-forwarding-check-start.json")),
        })
    );
    assert_eq!(
        runner
            .run(Effect::LoadSetupConnections {
                ticket,
                workspace_id
            })
            .await,
        Some(Event::SetupConnectionsLoaded {
            ticket,
            result: Ok(fixture("district-connections.json"))
        })
    );
    assert_eq!(
        log.take(),
        [
            format!("setup {AGENCY}"),
            format!("setup save {AGENCY} [\"business=skipped\"] [\"timezone\"]"),
            format!("setup lookup {AGENCY} https://example.com/ FrCa"),
            format!("setup test call {AGENCY} +14165550142"),
            format!("forwarding check {AGENCY}"),
            format!("forwarding start {AGENCY} +14165550123 unanswered"),
            format!("connections {AGENCY}"),
        ]
    );
}

#[tokio::test]
async fn each_effect_calls_its_dependency_and_reports_back() {
    let (runner, log) = fakes(Some(CLIENT), true);
    let ticket = a_ticket();

    assert_eq!(runner.run(Effect::DrainRevokeOutbox).await, None);
    assert_eq!(runner.run(Effect::SaveSession).await, None);
    assert_eq!(
        runner.run(Effect::RestoreSession { ticket }).await,
        Some(Event::SessionRestored {
            ticket,
            result: Ok(claims()),
        })
    );
    assert_eq!(
        runner.run(Effect::LoadWorkspaces { ticket }).await,
        Some(Event::WorkspacesLoaded {
            ticket,
            remembered: Some(CLIENT.to_owned()),
            result: Ok(workspace_list()),
        })
    );
    assert_eq!(
        runner
            .run(Effect::RememberWorkspace {
                workspace_id: Some(AGENCY.to_owned())
            })
            .await,
        None
    );
    let workspace_id = AGENCY.to_owned();
    assert_eq!(
        runner
            .run(Effect::LoadOverview {
                ticket,
                workspace_id: workspace_id.clone(),
            })
            .await,
        Some(Event::OverviewLoaded {
            ticket,
            result: Ok(overview(AGENCY, "agency")),
        })
    );
    // The recorded setup is mid-wizard, so the card is due.
    assert_eq!(
        runner
            .run(Effect::LoadSetupStatus {
                ticket,
                workspace_id,
            })
            .await,
        Some(Event::SetupStatusLoaded {
            ticket,
            result: Ok(true),
        })
    );
    assert_eq!(
        runner.run(Effect::LoadDevices { ticket }).await,
        Some(Event::DevicesLoaded {
            ticket,
            result: Ok(fixture("district-devices.json")),
        })
    );
    assert_eq!(
        runner
            .run(Effect::RevokeDevice {
                ticket,
                device_id: "device-1".to_owned(),
            })
            .await,
        Some(Event::DeviceRevoked {
            ticket,
            result: Ok(fixture("district-device-revoke.json")),
        })
    );
    assert_eq!(
        runner.run(Effect::RevokeAllDevices { ticket }).await,
        Some(Event::AllDevicesRevoked {
            ticket,
            result: Err(server_error()),
        })
    );
    assert_eq!(
        runner.run(Effect::LoadTwoStep { ticket }).await,
        Some(Event::TwoStepLoaded {
            ticket,
            result: Ok(fixture("district-mfa-status.json")),
        })
    );
    assert_eq!(
        runner.run(Effect::StartTwoStep { ticket }).await,
        Some(Event::TwoStepStarted {
            ticket,
            result: Ok(fixture("district-mfa-enroll.json")),
        })
    );
    assert_eq!(
        runner
            .run(Effect::ConfirmTwoStep {
                ticket,
                code: Credential::new("123456"),
            })
            .await,
        Some(Event::TwoStepConfirmed {
            ticket,
            result: Ok(fixture("district-mfa-confirm.json")),
        })
    );
    assert_eq!(
        runner.run(Effect::TurnOffTwoStep { ticket }).await,
        Some(Event::TwoStepTurnedOff {
            ticket,
            result: Err(server_error()),
        })
    );
    assert_eq!(
        runner
            .run(Effect::Reauthenticate {
                ticket,
                action: ReauthAction::DeleteAccount,
                proof: ReauthProof::Password {
                    password: Credential::new("pw"),
                    code: None,
                },
            })
            .await,
        Some(Event::Reauthenticated {
            ticket,
            action: ReauthAction::DeleteAccount,
            result: Ok(300),
        })
    );
    assert_eq!(
        runner
            .run(Effect::DeleteAccount {
                ticket,
                confirmation: "ada@example.com".to_owned(),
            })
            .await,
        Some(Event::AccountDeleted {
            ticket,
            result: Ok(true),
        })
    );
    assert_eq!(
        runner
            .run(Effect::CompleteSignIn {
                ticket,
                callback: "districtai://auth?code=c".to_owned(),
            })
            .await,
        Some(Event::SignInCompleted {
            ticket,
            result: Err(SignInError::Exchange(ExchangeFailure::Rejected)),
        })
    );
    assert_eq!(
        runner.run(Effect::SignOut { ticket }).await,
        Some(Event::SignOutFinished {
            ticket,
            report: signed_out(),
        })
    );
    assert_eq!(runner.run(Effect::CancelSignIn).await, None);
    assert_eq!(
        runner
            .run(Effect::RememberWorkspace { workspace_id: None })
            .await,
        None
    );

    assert_eq!(
        log.take(),
        [
            "drain outbox",
            "save session",
            "restore",
            "workspace list",
            "remember Some(\"ws-contract-active\")",
            "overview ws-contract-active",
            "setup ws-contract-active",
            "devices",
            "revoke device-1",
            "revoke all",
            "mfa status",
            "mfa enroll",
            "mfa confirm 123456",
            "mfa disable",
            "reauth delete-account Password { password: Credential(<redacted>), code: None }",
            "delete account ada@example.com",
            "complete districtai://auth?code=c",
            "sign out",
            "cancel sign-in",
            "remember None",
        ]
    );
}

#[tokio::test]
async fn a_sign_in_page_no_browser_takes_is_abandoned() {
    let ticket = a_ticket();
    let (runner, log) = fakes(None, true);
    assert_eq!(
        runner.run(Effect::BeginSignIn { ticket }).await,
        Some(Event::SignInBrowser {
            ticket,
            opened: true
        })
    );
    assert_eq!(
        log.take(),
        [
            "begin sign-in",
            "open https://www.distronode.com/auth/native?state=s"
        ]
    );

    let (runner, log) = fakes(None, false);
    assert_eq!(
        runner.run(Effect::BeginSignIn { ticket }).await,
        Some(Event::SignInBrowser {
            ticket,
            opened: false
        })
    );
    assert_eq!(
        log.take(),
        [
            "begin sign-in",
            "open https://www.distronode.com/auth/native?state=s",
            "cancel sign-in"
        ]
    );
}

#[tokio::test]
async fn a_page_that_opens_reports_nothing_and_one_that_does_not_says_so() {
    let url = "https://www.distronode.com/dashboard/district".to_owned();
    let (runner, _) = fakes(None, true);
    assert_eq!(runner.run(Effect::OpenUrl { url: url.clone() }).await, None);
    let (runner, log) = fakes(None, false);
    assert_eq!(
        runner.run(Effect::OpenUrl { url }).await,
        Some(Event::UrlOpenFailed)
    );
    assert_eq!(
        log.take(),
        ["open https://www.distronode.com/dashboard/district"]
    );
}

#[tokio::test(start_paused = true)]
async fn a_wait_takes_its_time_on_the_clock() {
    let (runner, _) = fakes(None, true);
    let ticket = a_ticket();
    let start = tokio::time::Instant::now();
    let event = runner
        .run(Effect::RetryAfter {
            ticket,
            delay: Duration::from_secs(40),
        })
        .await;
    assert_eq!(event, Some(Event::RetryDue { ticket }));
    assert!(start.elapsed() >= Duration::from_secs(40));
}

/// The model and the runner together, from start-up to an overview with its
/// finish-setup card, the way the app runs them.
#[tokio::test]
async fn the_loop_runs_from_start_up_to_the_overview() {
    let (runner, log) = fakes(Some(AGENCY), true);
    let (mut model, mut pending) = Model::new(config());
    while let Some(effect) = pending.pop() {
        if let Some(event) = runner.run(effect).await {
            pending.extend(model.update(event));
        }
    }
    let content = content(&model);
    assert_eq!(content.workspace_id, AGENCY);
    assert!(content.show_finish_setup);
    assert!(matches!(
        crate::support::signed_in(&model).overview,
        OverviewScreen::Loaded(_)
    ));
    assert_eq!(
        log.take(),
        [
            "restore",
            "workspace list",
            "overview ws-contract-active",
            "setup ws-contract-active",
            "unread ws-contract-active",
            "watch [\"ws-contract-active\", \"ws-contract-client\"]",
            "settings language en",
            "drain outbox",
        ]
    );
}

/// The screens' reads and writes: each effect calls its endpoint with what it
/// carries, and reports the answer under its ticket.
#[tokio::test]
async fn each_screen_effect_calls_its_endpoint_and_reports_back() {
    let (runner, log) = fakes(None, true);
    let ticket = a_ticket();
    let ws = || AGENCY.to_owned();
    let thread = ThreadRef::Contact("contact_contract_1".to_owned());
    let cursor = fixture::<TimelineResponse>("district-timeline-page.json")
        .page_info
        .older_page();

    let cases: Vec<(Effect, Event)> = vec![
        (
            Effect::LoadConversations {
                ticket,
                workspace_id: ws(),
                query: ConversationsQuery {
                    meta_channels: true,
                    assignments: true,
                },
            },
            Event::ConversationsLoaded {
                ticket,
                result: Ok(fixture("district-conversations.json")),
            },
        ),
        (
            Effect::LoadUnreadCount {
                ticket,
                workspace_id: ws(),
                meta_channels: true,
            },
            Event::UnreadCountLoaded {
                ticket,
                result: Ok(fixture("district-messages-unread-count.json")),
            },
        ),
        (
            Effect::LoadDraftKeys {
                ticket,
                workspace_id: ws(),
            },
            Event::DraftKeysLoaded {
                ticket,
                result: Ok(fixture("district-drafts-list.json")),
            },
        ),
        (
            Effect::SearchMessages {
                ticket,
                workspace_id: ws(),
                query: "roof".to_owned(),
            },
            Event::SearchLoaded {
                ticket,
                result: Ok(MessageSearchResponse {
                    success: true,
                    results: Vec::new(),
                    limit: Some(50),
                }),
            },
        ),
        (
            Effect::LoadTimeline {
                ticket,
                workspace_id: ws(),
                thread: thread.clone(),
                older_than: cursor,
                meta_channels: false,
            },
            Event::TimelineLoaded {
                ticket,
                result: Ok(fixture("district-timeline.json")),
            },
        ),
        (
            Effect::LoadDraft {
                ticket,
                workspace_id: ws(),
                thread_key: "contact:contact_contract_1".to_owned(),
            },
            Event::DraftLoaded {
                ticket,
                result: Ok(fixture("district-draft.json")),
            },
        ),
        (
            Effect::SaveDraft {
                ticket,
                workspace_id: ws(),
                draft: DraftSaveRequest {
                    thread_key: "contact:contact_contract_1".to_owned(),
                    body: "Thanks".to_owned(),
                    subject: None,
                    media_urls: Vec::new(),
                },
            },
            Event::DraftWritten {
                ticket,
                result: Ok(()),
            },
        ),
        (
            Effect::DeleteDraft {
                ticket,
                workspace_id: ws(),
                thread_key: "contact:contact_contract_1".to_owned(),
            },
            Event::DraftWritten {
                ticket,
                result: Err(server_error()),
            },
        ),
        (
            Effect::SendMessage {
                ticket,
                workspace_id: ws(),
                message: SendMessageRequest {
                    to: "+12125550142".to_owned(),
                    body: "On our way".to_owned(),
                    channel: "sms".to_owned(),
                    ..SendMessageRequest::default()
                },
            },
            Event::MessageSent {
                ticket,
                result: Ok(fixture("district-message-send.json")),
            },
        ),
        (
            Effect::UploadMedia {
                ticket,
                workspace_id: ws(),
                attachment: PickedAttachment {
                    file_name: "roof.png".to_owned(),
                    mime_type: "image/png".to_owned(),
                    bytes: vec![1, 2, 3],
                },
            },
            Event::MediaUploaded {
                ticket,
                result: Ok(fixture("district-media-upload.json")),
            },
        ),
        (
            Effect::GenerateAiDraft {
                ticket,
                workspace_id: ws(),
                thread: thread.clone(),
            },
            Event::AiDraftWritten {
                ticket,
                result: Ok(fixture("district-ai-draft.json")),
            },
        ),
        (
            Effect::MarkRead {
                ticket,
                workspace_id: ws(),
                thread: thread.clone(),
            },
            Event::MarkedRead {
                ticket,
                result: Ok(fixture("district-message-mark-read.json")),
            },
        ),
        (
            Effect::FindMessageThread {
                ticket,
                workspace_id: ws(),
                message_id: "msg_contract_inbound".to_owned(),
                meta_channels: true,
            },
            Event::MessageThreadFound {
                ticket,
                result: Ok(fixture("district-message-thread.json")),
            },
        ),
        (
            Effect::AssignConversation {
                ticket,
                workspace_id: ws(),
                thread_key: "contact:contact_contract_1".to_owned(),
                assignee_email: Some("contract@example.com".to_owned()),
            },
            Event::ConversationAssigned {
                ticket,
                result: Ok(fixture("district-conversation-assign.json")),
            },
        ),
        (
            Effect::LoadWhatsAppWindow {
                ticket,
                workspace_id: ws(),
                to: "+14165550177".to_owned(),
            },
            Event::WhatsAppWindowLoaded {
                ticket,
                result: Ok(fixture("district-whatsapp-window-closed.json")),
            },
        ),
        (
            Effect::LoadWhatsAppTemplates {
                ticket,
                workspace_id: ws(),
                sender_id: "wa_sender_contract".to_owned(),
            },
            Event::WhatsAppTemplatesLoaded {
                ticket,
                result: Ok(fixture("district-whatsapp-templates.json")),
            },
        ),
        (
            Effect::LoadMetaWindow {
                ticket,
                workspace_id: ws(),
                channel: "instagram".to_owned(),
                to: "ig:5550102".to_owned(),
            },
            Event::MetaWindowLoaded {
                ticket,
                result: Ok(fixture("district-meta-window-human-agent.json")),
            },
        ),
        (
            Effect::LoadCalls {
                ticket,
                workspace_id: ws(),
                limit: 25,
                offset: 50,
            },
            Event::CallsLoaded {
                ticket,
                result: Ok(fixture("district-calls.json")),
            },
        ),
        (
            Effect::LoadCall {
                ticket,
                workspace_id: ws(),
                call_id: "call_contract_answered".to_owned(),
            },
            Event::CallLoaded {
                ticket,
                result: Ok(fixture("district-call-detail.json")),
            },
        ),
        (
            Effect::LoadTranscript {
                ticket,
                workspace_id: ws(),
                call_id: "call_contract_answered".to_owned(),
            },
            Event::TranscriptLoaded {
                ticket,
                result: Ok(fixture("district-call-transcript.json")),
            },
        ),
        (
            Effect::LoadContacts {
                ticket,
                workspace_id: ws(),
                limit: 25,
                offset: 0,
            },
            Event::ContactsLoaded {
                ticket,
                result: Ok(fixture("district-contacts.json")),
            },
        ),
        (
            Effect::LoadContact {
                ticket,
                workspace_id: ws(),
                contact_id: "contact_contract_1".to_owned(),
            },
            Event::ContactLoaded {
                ticket,
                result: Ok(fixture("district-contact-detail.json")),
            },
        ),
        (
            Effect::CreateContact {
                ticket,
                workspace_id: ws(),
                contact: CreateContactRequest {
                    name: "Ada".to_owned(),
                    phone_number: None,
                    email: Some("ada@example.com".to_owned()),
                },
            },
            Event::ContactCreated {
                ticket,
                result: Ok(ContactMutationResponse {
                    success: true,
                    id: Some("contact_new".to_owned()),
                }),
            },
        ),
        (
            Effect::LoadBlocked {
                ticket,
                workspace_id: ws(),
            },
            Event::BlockedLoaded {
                ticket,
                result: Ok(BlockedContactsResponse {
                    success: true,
                    blocked: Vec::new(),
                }),
            },
        ),
    ];
    for (effect, event) in cases {
        // The ticket an effect names is the one its event comes back with.
        assert_eq!(effect.ticket(), Some(ticket), "{effect:?}");
        assert_eq!(runner.run(effect.clone()).await, Some(event), "{effect:?}");
    }

    let contact: ContactDetailResponse = fixture("district-contact-detail.json");
    let change = UpdateContactRequest::from_contact(&contact.contact.unwrap());
    let writes = [
        (
            ContactWrite::Update(Box::new(change)),
            ContactWritten::Updated,
        ),
        (ContactWrite::Delete, ContactWritten::Deleted),
        (ContactWrite::Enrich, ContactWritten::Enriched),
        (ContactWrite::ClearIntel, ContactWritten::IntelCleared),
        (
            ContactWrite::Block(true),
            ContactWritten::Blocked(blocked_answer(true)),
        ),
        (
            ContactWrite::Block(false),
            ContactWritten::Blocked(blocked_answer(false)),
        ),
    ];
    for (write, written) in writes {
        let effect = Effect::WriteContact {
            ticket,
            workspace_id: ws(),
            contact_id: "contact_contract_1".to_owned(),
            write,
        };
        assert_eq!(
            runner.run(effect).await,
            Some(Event::ContactWritten {
                ticket,
                result: Ok(written),
            })
        );
    }

    assert_eq!(
        log.take(),
        [
            "conversations ws-contract-active meta owners",
            "unread ws-contract-active meta",
            "drafts ws-contract-active",
            "search ws-contract-active roof",
            "timeline ws-contract-active Contact(\"contact_contract_1\") \
             Some((\"2026-08-15T12:11:00.000Z\", \"msg_page_049\"))",
            "draft ws-contract-active contact:contact_contract_1",
            "save draft ws-contract-active contact:contact_contract_1 Thanks",
            "delete draft ws-contract-active contact:contact_contract_1",
            "send ws-contract-active sms On our way",
            "upload ws-contract-active roof.png image/png 3",
            "ai draft ws-contract-active Contact(\"contact_contract_1\")",
            "mark read ws-contract-active Contact(\"contact_contract_1\")",
            "message thread ws-contract-active msg_contract_inbound meta",
            "assign ws-contract-active contact:contact_contract_1 Some(\"contract@example.com\")",
            "whatsapp window ws-contract-active +14165550177",
            "whatsapp templates ws-contract-active wa_sender_contract",
            "meta window ws-contract-active instagram ig:5550102",
            "calls ws-contract-active 25 50",
            "call ws-contract-active call_contract_answered",
            "transcript ws-contract-active call_contract_answered",
            "contacts ws-contract-active 25 0",
            "contact ws-contract-active contact_contract_1",
            "create contact ws-contract-active Ada",
            "blocked ws-contract-active",
            "update contact ws-contract-active contact_contract_1",
            "delete contact ws-contract-active contact_contract_1",
            "enrich ws-contract-active contact_contract_1",
            "clear intel ws-contract-active contact_contract_1",
            "block ws-contract-active Contact(\"contact_contract_1\") true",
            "block ws-contract-active Contact(\"contact_contract_1\") false",
        ]
    );
}

#[tokio::test]
async fn watching_and_notifying_report_nothing_back() {
    let (runner, log) = fakes(None, true);
    assert_eq!(
        runner
            .run(Effect::WatchLive {
                revision: a_ticket(),
                workspace_ids: vec![AGENCY.to_owned()],
            })
            .await,
        None
    );
    let notification = Notification {
        id: "message:msg_1".to_owned(),
        title: Notification::MESSAGE_TITLE.to_owned(),
        body: Notification::MESSAGE_BODY.to_owned(),
        urgency: Urgency::Normal,
        actions: Vec::new(),
        target: district_core::NotificationTarget::Message {
            workspace_id: AGENCY.to_owned(),
            message_id: "msg_1".to_owned(),
        },
    };
    assert_eq!(runner.run(Effect::Notify(notification)).await, None);
    assert_eq!(
        runner
            .run(Effect::WatchTranscript {
                revision: a_ticket(),
                transcript: Some(TranscriptWatch {
                    workspace_id: AGENCY.to_owned(),
                    call_id: "call_1".to_owned(),
                    resubscribes: 2,
                }),
            })
            .await,
        None
    );
    assert_eq!(
        log.take(),
        [
            "watch [\"ws-contract-active\"]",
            "notify message:msg_1 New message: Open District AI to read it.",
            "watch transcript Some(TranscriptWatch { workspace_id: \"ws-contract-active\", \
             call_id: \"call_1\", resubscribes: 2 })",
        ]
    );
}

/// An effect whose result comes back as an event names the ticket the event
/// carries; one that reports nothing back, or reports through the call engine
/// or the live sockets, names none.
#[test]
fn an_effect_names_the_ticket_its_result_carries() {
    let ticket = a_ticket();
    assert_eq!(Effect::LoadWorkspaces { ticket }.ticket(), Some(ticket));
    for effect in [
        Effect::WatchLive {
            revision: ticket,
            workspace_ids: Vec::new(),
        },
        Effect::WatchTranscript {
            revision: ticket,
            transcript: None,
        },
        Effect::DisconnectMedia { session: ticket },
        Effect::PresentWindow,
    ] {
        assert_eq!(effect.ticket(), None, "{effect:?}");
    }
}

/// The search debounce, through the model and the runner on a paused clock:
/// three keystrokes in quick succession start three waits, and only the last
/// one's end sends a search, once the typing has stopped for the debounce.
#[tokio::test(start_paused = true)]
async fn only_the_last_keystrokes_wait_sends_a_search() {
    let (runner, log) = fakes(None, true);
    let (mut model, _) = loaded(AGENCY, "agency");
    model.update(Event::Navigate(Route::Inbox));
    let mut waits = Vec::new();
    for query in ["ro", "roo", "roof"] {
        let effects = model.update(Event::Inbox(InboxEvent::Search(query.to_owned())));
        let [wait @ Effect::Wait { delay, .. }] = effects.as_slice() else {
            panic!("{effects:?}");
        };
        assert_eq!(*delay, SEARCH_DEBOUNCE);
        waits.push(wait.clone());
    }
    let start = tokio::time::Instant::now();
    let [first, second, third] = <[Effect; 3]>::try_from(waits).unwrap();
    let (first, second, third) =
        tokio::join!(runner.run(first), runner.run(second), runner.run(third));
    assert_eq!(start.elapsed(), SEARCH_DEBOUNCE);
    assert!(model.update(first.unwrap()).is_empty());
    assert!(model.update(second.unwrap()).is_empty());
    let searches = model.update(third.unwrap());
    let [
        search @ Effect::SearchMessages {
            workspace_id,
            query,
            ..
        },
    ] = searches.as_slice()
    else {
        panic!("{searches:?}");
    };
    assert_eq!((workspace_id.as_str(), query.as_str()), (AGENCY, "roof"));
    let result = runner.run(search.clone()).await.unwrap();
    model.update(result);
    assert_eq!(log.take(), ["search ws-contract-active roof"]);
}

/// The third milestone's reads and writes: each effect calls its endpoint with
/// what it carries, and reports the answer under its ticket.
#[tokio::test]
async fn each_section_effect_calls_its_endpoint_and_reports_back() {
    let (runner, log) = fakes(None, true);
    let ticket = a_ticket();
    let ws = || AGENCY.to_owned();
    let proposal = fixture::<HqPromptResponse>("district-hq-pending-write.json")
        .pending_write
        .unwrap();
    let logo = PickedAttachment {
        file_name: "logo.png".to_owned(),
        mime_type: "image/png".to_owned(),
        bytes: vec![1, 2, 3, 4],
    };
    let desk_draft = DeskTicketDraft {
        subject: "Invoice question".to_owned(),
        message: "Which card?".to_owned(),
        requester_name: None,
        requester_email: None,
        requester_phone: None,
        contact_id: None,
    };
    let support_draft = SupportRequestDraft {
        kind: SupportRequestKind::Question,
        subject: "Billing question".to_owned(),
        message: "Which card?".to_owned(),
    };
    let key = "7a1c4b52-0d8e-4f3a-9b6c-2e5d8f1a3c70".to_owned();
    let room = MeetRoomName::new(AGENCY, "standup").unwrap();

    let cases: Vec<(Effect, Event)> = vec![
        (
            Effect::AskHq {
                ticket,
                workspace_id: ws(),
                prompt: "Change the greeting".to_owned(),
                history: vec![HqTurn {
                    role: HqRole::User,
                    text: "Hi".to_owned(),
                }],
            },
            Event::HqAnswered {
                ticket,
                result: Ok(fixture("district-hq-pending-write.json")),
            },
        ),
        (
            Effect::ConfirmHq {
                ticket,
                workspace_id: ws(),
                proposal,
            },
            Event::HqConfirmed {
                ticket,
                result: Ok(fixture("district-hq-confirm.json")),
            },
        ),
        (
            Effect::RequestHqVoice {
                ticket,
                workspace_id: ws(),
                locale: Locale::FrCa,
                history: vec![HqTurn {
                    role: HqRole::User,
                    text: "Hi".to_owned(),
                }],
            },
            Event::HqVoiceIssued {
                ticket,
                result: Ok(voice_credential()),
            },
        ),
        (
            Effect::ConfirmHqVoice {
                ticket,
                workspace_id: ws(),
                proposal: voice_proposal(),
            },
            Event::HqVoiceConfirmed {
                ticket,
                result: Ok(fixture("district-hq-confirm.json")),
            },
        ),
        (
            Effect::CancelHqVoice {
                ticket,
                workspace_id: ws(),
                proposal_id: "p-1".to_owned(),
            },
            Event::HqVoiceCancelled {
                ticket,
                result: Ok(HqProposalCancelResponse { success: true }),
            },
        ),
        (
            Effect::LoadAnalytics {
                ticket,
                workspace_id: ws(),
                range: AnalyticsRange::ThirtyDays,
            },
            Event::AnalyticsLoaded {
                ticket,
                result: Ok(fixture("district-analytics.json")),
            },
        ),
        (
            Effect::LoadUsage {
                ticket,
                workspace_id: ws(),
            },
            Event::UsageLoaded {
                ticket,
                result: Ok(fixture("district-usage.json")),
            },
        ),
        (
            Effect::LoadUsageHistory {
                ticket,
                workspace_id: ws(),
                months: 3,
            },
            Event::UsageHistoryLoaded {
                ticket,
                result: Ok(fixture("district-usage-history.json")),
            },
        ),
        (
            Effect::SearchNumbers {
                ticket,
                workspace_id: ws(),
                search: NumberSearch {
                    area_code: Some("416".to_owned()),
                    ..NumberSearch::default()
                },
            },
            Event::NumbersFound {
                ticket,
                result: Ok(fixture("district-numbers-search.json")),
            },
        ),
        (
            Effect::LoadOwnedNumbers {
                ticket,
                workspace_id: ws(),
            },
            Event::OwnedNumbersLoaded {
                ticket,
                result: Ok(fixture("district-provider-numbers.json")),
            },
        ),
        (
            Effect::NumberAdmin {
                ticket,
                workspace_id: ws(),
                call: NumberCall::Configure("+12125550142".to_owned()),
            },
            Event::NumberAdminDone {
                ticket,
                result: Ok(NumberAnswer::Configured),
            },
        ),
        (
            Effect::LoadWorkspaceBilling {
                ticket,
                workspace_id: ws(),
            },
            Event::WorkspaceBillingLoaded {
                ticket,
                result: Ok(fixture("district-workspace-billing.json")),
            },
        ),
        (
            Effect::LoadAccountBilling { ticket },
            Event::AccountBillingLoaded {
                ticket,
                result: Ok(fixture("district-billing.json")),
            },
        ),
        (
            Effect::SaveLanguage {
                ticket,
                locale: Locale::FrCa,
            },
            Event::LanguageSaved {
                ticket,
                locale: Locale::FrCa,
                result: Ok(()),
            },
        ),
        (
            Effect::SaveLanguage {
                ticket,
                locale: Locale::En,
            },
            Event::LanguageSaved {
                ticket,
                locale: Locale::En,
                result: Ok(()),
            },
        ),
        (
            Effect::LoadWorkflows {
                ticket,
                workspace_id: ws(),
            },
            Event::WorkflowsLoaded {
                ticket,
                result: Ok(fixture("district-workflows.json")),
            },
        ),
        (
            Effect::LoadWorkflowRuns {
                ticket,
                workspace_id: ws(),
                workflow_id: "wf_contract_active".to_owned(),
                limit: 10,
                offset: 20,
            },
            Event::WorkflowRunsLoaded {
                ticket,
                result: Ok(fixture("district-workflow-runs.json")),
            },
        ),
        (
            Effect::SetWorkflowActive {
                ticket,
                workspace_id: ws(),
                workflow_id: "wf_contract_active".to_owned(),
                active: false,
            },
            Event::WorkflowActiveSet {
                ticket,
                result: Ok(fixture("district-workflow-toggle.json")),
            },
        ),
        (
            Effect::LoadCampaign {
                ticket,
                workspace_id: ws(),
            },
            Event::CampaignLoaded {
                ticket,
                result: Ok(fixture("district-campaign-status.json")),
            },
        ),
        (
            Effect::SetCampaignEnabled {
                ticket,
                workspace_id: ws(),
                enabled: false,
            },
            Event::CampaignSet {
                ticket,
                result: Ok(fixture("district-campaign-pause.json")),
            },
        ),
        (
            Effect::LoadSchedulingStatus {
                ticket,
                workspace_id: ws(),
            },
            Event::SchedulingStatusLoaded {
                ticket,
                result: Ok(fixture("district-scheduling-status-ready.json")),
            },
        ),
        (
            Effect::EnableScheduling {
                ticket,
                workspace_id: ws(),
            },
            Event::SchedulingEnabled {
                ticket,
                result: Ok(fixture("district-scheduling-enable.json")),
            },
        ),
        (
            Effect::RequestSchedulingHandOff {
                ticket,
                workspace_id: ws(),
                nonce: a_nonce(),
            },
            Event::SchedulingHandOffReady {
                ticket,
                result: Ok(desktop_fixture("district-scheduling-handoff.json")),
            },
        ),
        (
            Effect::SchedulingAdmin {
                ticket,
                workspace_id: ws(),
                request: Box::new(district_model::SchedulingAdminRequest::ApiKeys),
            },
            Event::SchedulingAdminAnswered {
                ticket,
                result: Ok(district_model::SchedulingAdminReply::Done(
                    district_model::SchedulingAdminData::Done(district_model::SchedulingOk {
                        ok: true,
                    }),
                )),
            },
        ),
        (
            Effect::SchedulingSignIn {
                ticket,
                workspace_id: ws(),
                next: "/v1/calendar".into(),
            },
            Event::SchedulingSignInReady {
                ticket,
                result: Ok(district_model::SchedulingSecret::new(
                    "https://book.example.com/v1/auth/sso?token=t",
                )),
            },
        ),
        (
            Effect::LoadDeskSettings {
                ticket,
                workspace_id: ws(),
            },
            Event::DeskSettingsLoaded {
                ticket,
                result: Ok(fixture("district-desk-settings.json")),
            },
        ),
        (
            Effect::SaveDeskSettings {
                ticket,
                workspace_id: ws(),
                patch: DeskSettingsPatch {
                    enabled: Some(false),
                    ..DeskSettingsPatch::default()
                },
            },
            Event::DeskSettingsSaved {
                ticket,
                result: Ok(fixture("district-desk-settings-patch.json")),
            },
        ),
        (
            Effect::UploadDeskLogo {
                ticket,
                workspace_id: ws(),
                logo,
            },
            Event::DeskLogoUploaded {
                ticket,
                result: Ok(fixture("district-desk-logo.json")),
            },
        ),
        (
            Effect::DeleteDeskLogo {
                ticket,
                workspace_id: ws(),
            },
            Event::DeskLogoDeleted {
                ticket,
                result: Ok(fixture("district-desk-logo-delete.json")),
            },
        ),
        (
            Effect::LoadDeskTickets {
                ticket,
                workspace_id: ws(),
            },
            Event::DeskTicketsLoaded {
                ticket,
                result: Ok(fixture("district-desk-tickets.json")),
            },
        ),
        (
            Effect::CreateDeskTicket {
                ticket,
                workspace_id: ws(),
                draft: desk_draft,
                idempotency_key: key.clone(),
            },
            Event::DeskTicketCreated {
                ticket,
                result: Ok(fixture("district-desk-ticket-create.json")),
            },
        ),
        (
            Effect::LoadDeskTicket {
                ticket,
                workspace_id: ws(),
                ticket_id: "desk_ticket_open".to_owned(),
            },
            Event::DeskTicketLoaded {
                ticket,
                result: Ok(fixture("district-desk-ticket.json")),
            },
        ),
        (
            Effect::ReplyToDeskTicket {
                ticket,
                workspace_id: ws(),
                ticket_id: "desk_ticket_open".to_owned(),
                message: "Moved".to_owned(),
                idempotency_key: key.clone(),
            },
            Event::DeskReplied {
                ticket,
                result: Ok(fixture("district-desk-ticket-reply.json")),
            },
        ),
        (
            Effect::SetDeskTicketStatus {
                ticket,
                workspace_id: ws(),
                ticket_id: "desk_ticket_open".to_owned(),
                status: DeskTicketStatus::Resolved,
            },
            Event::DeskTicketStatusSet {
                ticket,
                result: Ok(fixture("district-desk-ticket-status.json")),
            },
        ),
        (
            Effect::LoadSupportRequests {
                ticket,
                workspace_id: ws(),
            },
            Event::SupportRequestsLoaded {
                ticket,
                result: Ok(fixture("district-support-requests.json")),
            },
        ),
        (
            Effect::CreateSupportRequest {
                ticket,
                workspace_id: ws(),
                draft: support_draft,
                idempotency_key: key.clone(),
            },
            Event::SupportRequestCreated {
                ticket,
                result: Ok(fixture("district-support-request-create.json")),
            },
        ),
        (
            Effect::LoadSupportRequest {
                ticket,
                workspace_id: ws(),
                key: "DA-42".to_owned(),
            },
            Event::SupportRequestLoaded {
                ticket,
                result: Ok(fixture("district-support-request.json")),
            },
        ),
        (
            Effect::ReplyToSupportRequest {
                ticket,
                workspace_id: ws(),
                key: "DA-42".to_owned(),
                body: "Still failing".to_owned(),
            },
            Event::SupportReplied {
                ticket,
                result: Ok(fixture("district-support-reply.json")),
            },
        ),
        (
            Effect::CloseSupportRequest {
                ticket,
                workspace_id: ws(),
                key: "DA-42".to_owned(),
            },
            Event::SupportRequestClosed {
                ticket,
                result: Ok(fixture("district-support-close.json")),
            },
        ),
        (
            Effect::LoadMeetings {
                ticket,
                workspace_id: ws(),
            },
            Event::MeetingsLoaded {
                ticket,
                result: Ok(fixture("district-meetings.json")),
            },
        ),
        (
            Effect::LoadMeeting {
                ticket,
                workspace_id: ws(),
                meeting_id: "meeting_contract_completed".to_owned(),
            },
            Event::MeetingLoaded {
                ticket,
                result: Ok(fixture("district-meeting-detail.json")),
            },
        ),
        (
            Effect::RequestRoomToken { ticket, room },
            Event::RoomTokenIssued {
                ticket,
                result: Ok(fixture("district-room-token.json")),
            },
        ),
        (
            Effect::RequestCallMonitor {
                ticket,
                call_id: live_call(),
            },
            Event::CallMonitorIssued {
                ticket,
                result: Ok(monitor_credential()),
            },
        ),
        (
            Effect::RequestCallTakeover {
                ticket,
                workspace_id: ws(),
                call_id: live_call(),
            },
            Event::CallTakeoverIssued {
                ticket,
                result: Ok(takeover_credential()),
            },
        ),
        (
            Effect::SendCallWhisper {
                ticket,
                workspace_id: ws(),
                call_id: live_call(),
                text: "Offer the morning slot".to_owned(),
            },
            Event::CallWhispered {
                ticket,
                result: Ok(CallWhisperResponse { success: true }),
            },
        ),
    ];
    for (effect, event) in cases {
        // The ticket an effect names is the one its event comes back with.
        assert_eq!(effect.ticket(), Some(ticket), "{effect:?}");
        assert_eq!(runner.run(effect.clone()).await, Some(event), "{effect:?}");
    }
    assert_eq!(
        log.take(),
        [
            "hq ws-contract-active Change the greeting after 1",
            "hq confirm ws-contract-active update_persona",
            "hq voice ws-contract-active FrCa after 1",
            "hq voice confirm ws-contract-active 11111111-1111-4111-8111-111111111111 update_persona",
            "hq voice cancel ws-contract-active p-1",
            "analytics ws-contract-active 30d",
            "usage ws-contract-active",
            "usage history ws-contract-active 3",
            "number search ws-contract-active Some(\"416\")",
            "owned numbers ws-contract-active",
            "number call ws-contract-active Configure(\"+12125550142\")",
            "workspace billing ws-contract-active",
            "account billing",
            "settings language fr",
            "settings language en",
            "workflows ws-contract-active",
            "runs ws-contract-active wf_contract_active 10 20",
            "workflow ws-contract-active wf_contract_active false",
            "campaign ws-contract-active",
            "campaign ws-contract-active false",
            "scheduling ws-contract-active",
            "enable scheduling ws-contract-active",
            "hand-off ws-contract-active Some(\"/dashboard/district/scheduling\") \
             Some(\"r0nce-r0nce_r0nce-r0nce_r0nce-r0nce_r0nce-r\")",
            "scheduling admin ws-contract-active Some(\"apiKeys.list\")",
            "scheduling sign-in ws-contract-active /v1/calendar",
            "desk settings ws-contract-active",
            "save desk settings ws-contract-active Some(false)",
            "desk logo ws-contract-active logo.png image/png 4",
            "delete desk logo ws-contract-active",
            "desk tickets ws-contract-active None",
            "create desk ticket ws-contract-active Invoice question 36",
            "desk ticket ws-contract-active desk_ticket_open",
            "desk reply ws-contract-active desk_ticket_open Moved 36",
            "desk status ws-contract-active desk_ticket_open resolved",
            "support ws-contract-active",
            "create support ws-contract-active Billing question 36",
            "support request ws-contract-active DA-42",
            "support reply ws-contract-active DA-42 Still failing",
            "support close ws-contract-active DA-42",
            "meetings ws-contract-active",
            "meeting ws-contract-active meeting_contract_completed",
            "room token meet_ws-contract-active_standup",
            "monitor 5d0c7a3e-2b1f-4c8d-9e6a-0f4b3c2d1e7a",
            "takeover ws-contract-active 5d0c7a3e-2b1f-4c8d-9e6a-0f4b3c2d1e7a",
            "whisper ws-contract-active 5d0c7a3e-2b1f-4c8d-9e6a-0f4b3c2d1e7a Offer the morning slot",
        ]
    );
}

fn live_call() -> LiveCallId {
    LiveCallId::new("5d0c7a3e-2b1f-4c8d-9e6a-0f4b3c2d1e7a").unwrap()
}

/// A hand-off the browser answered is asked for with the answer's nonce, and
/// the effect's `Debug` output leaves the nonce out.
#[tokio::test]
async fn a_hand_off_is_asked_for_with_the_nonce_the_browser_answered_with() {
    const NONCE: &str = "n0nce-n0nce_n0nce-n0nce_n0nce-n0nce_n0nce-n";
    let state = HandOffState::generate();
    let nonce = state
        .check(&format!(
            "districtai://handoff?state={}&nonce={NONCE}",
            state.as_str()
        ))
        .unwrap();
    let ticket = a_ticket();
    let bound = Effect::RequestSchedulingHandOff {
        ticket,
        workspace_id: AGENCY.to_owned(),
        nonce,
    };
    assert!(!format!("{bound:?}").contains(NONCE));
    let (runner, log) = fakes(None, true);
    let Some(Event::SchedulingHandOffReady { result: Ok(_), .. }) = runner.run(bound).await else {
        panic!("the link");
    };
    assert_eq!(
        log.take(),
        [format!(
            "hand-off ws-contract-active Some(\"/dashboard/district/scheduling\") Some(\"{NONCE}\")"
        )]
    );
}

/// On the clock: the browser never answers the start page, so after the wait,
/// and not before, the hand-off is given up. The link is never asked for
/// unbound.
#[tokio::test(start_paused = true)]
async fn an_unanswered_start_page_is_given_up_after_the_wait() {
    let (runner, log) = fakes(None, true);
    let (mut model, _) = loaded(AGENCY, "agency");
    let effects = model.update(Event::Navigate(Route::Scheduling));
    let ticket = crate::support::last_ticket(&effects);
    model.update(Event::SchedulingStatusLoaded {
        ticket,
        result: Ok(fixture("district-scheduling-status-ready.json")),
    });
    let effects = model.update(Event::Scheduling(SchedulingEvent::ManageOnWeb));
    let [
        open @ Effect::OpenOneTimeUrl { .. },
        wait @ Effect::Wait { .. },
    ] = effects.as_slice()
    else {
        panic!("{effects:?}");
    };
    assert_eq!(runner.run(open.clone()).await, None);
    let [opened] = <[String; 1]>::try_from(log.take()).unwrap();
    assert!(
        opened.starts_with("open https://www.distronode.com/dashboard/handoff/start?state="),
        "{opened}"
    );

    let start = tokio::time::Instant::now();
    let waiting = runner.run(wait.clone());
    tokio::pin!(waiting);
    assert!(
        tokio::time::timeout(
            HAND_OFF_CALLBACK_WAIT - Duration::from_millis(1),
            &mut waiting
        )
        .await
        .is_err(),
        "not before the wait is over"
    );
    let over = waiting.await.unwrap();
    assert_eq!(start.elapsed(), HAND_OFF_CALLBACK_WAIT);
    assert_eq!(HAND_OFF_CALLBACK_WAIT, Duration::from_secs(30));

    let effects = model.update(over);
    assert!(effects.is_empty(), "no unbound request: {effects:?}");
    assert!(log.take().is_empty());
    assert!(
        crate::support::signed_in(&model)
            .scheduling
            .notice
            .as_ref()
            .is_some_and(|notice| notice.retryable)
    );
}

/// The hand-off link is opened like any page, reports only a failure, and the
/// open is the only place its text is read.
#[tokio::test]
async fn a_one_time_link_is_opened_and_reports_only_a_failure() {
    let url = OneTimeUrl::new("https://www.distronode.com/dashboard/handoff?code=c");
    let (runner, log) = fakes(None, true);
    assert_eq!(
        runner
            .run(Effect::OpenOneTimeUrl { url: url.clone() })
            .await,
        None
    );
    assert_eq!(
        log.take(),
        ["open https://www.distronode.com/dashboard/handoff?code=c"]
    );
    let (runner, _) = fakes(None, false);
    assert_eq!(
        runner.run(Effect::OpenOneTimeUrl { url }).await,
        Some(Event::UrlOpenFailed)
    );
}

/// The fourth milestone's reads and writes: each effect calls its endpoint with
/// what it carries, and reports the answer under its ticket; a write whose
/// answer holds nothing worth keeping reports only whether it landed.
#[tokio::test]
async fn each_settings_effect_calls_its_endpoint_and_reports_back() {
    let (runner, log) = fakes(None, true);
    let ticket = a_ticket();
    let ws = || AGENCY.to_owned();
    let row = fixture::<WorkspaceConfigResponse>("district-workspace-config.json").config;
    let twilio = MessagingCredentials::Twilio(TwilioCredentials {
        account_sid: Some("AC-sid".to_owned()),
        auth_token: None,
    });
    let written = |ticket| Event::SettingsWritten {
        ticket,
        result: Ok(()),
    };

    let cases: Vec<(Effect, Event)> = vec![
        (
            Effect::LoadWorkspaceConfig {
                ticket,
                workspace_id: ws(),
            },
            Event::WorkspaceConfigLoaded {
                ticket,
                result: Ok(fixture("district-workspace-config.json")),
            },
        ),
        (
            Effect::SaveTools {
                ticket,
                workspace_id: ws(),
                allowed_tools: vec!["send_sms".to_owned()],
            },
            written(ticket),
        ),
        (
            Effect::SaveDirectory {
                ticket,
                workspace_id: ws(),
                entries: row.directory_entries().unwrap(),
            },
            written(ticket),
        ),
        (
            Effect::SaveRoutingRules {
                ticket,
                workspace_id: ws(),
                rules: row.routing_rule_entries().unwrap(),
            },
            written(ticket),
        ),
        (
            Effect::SavePersona {
                ticket,
                workspace_id: ws(),
                patch: Box::new(PersonaPatch {
                    greeting: Some(String::new()),
                    ..PersonaPatch::default()
                }),
            },
            written(ticket),
        ),
        (
            Effect::LoadPersonaOptions {
                ticket,
                workspace_id: ws(),
            },
            Event::PersonaOptionsLoaded {
                ticket,
                result: Ok(fixture("district-persona-options.json")),
            },
        ),
        (
            Effect::LoadVoiceStudio {
                ticket,
                workspace_id: ws(),
            },
            Event::VoiceStudioLoaded {
                ticket,
                result: Ok(Box::new(fixture("district-voice-studio.json"))),
            },
        ),
        (
            Effect::RequestPersonaPreview {
                ticket,
                workspace_id: ws(),
                form: Box::new(PersonaPreviewForm {
                    greeting: Some("Hello".to_owned()),
                    ..PersonaPreviewForm::default()
                }),
            },
            Event::PersonaPreviewIssued {
                ticket,
                result: Ok(fixture("district-persona-preview-token.json")),
            },
        ),
        (
            Effect::LoadKnowledge {
                ticket,
                workspace_id: ws(),
            },
            Event::KnowledgeLoaded {
                ticket,
                result: Ok(fixture("district-knowledge.json")),
            },
        ),
        (
            Effect::AddKnowledgeDocument {
                ticket,
                workspace_id: ws(),
                draft: KnowledgeDocumentDraft {
                    title: "Hours".to_owned(),
                    content: "Nine to five".to_owned(),
                    source_type: None,
                    source_url: None,
                },
            },
            written(ticket),
        ),
        (
            Effect::DeleteKnowledgeDocument {
                ticket,
                workspace_id: ws(),
                document_id: "doc_contract_ready".to_owned(),
            },
            Event::SettingsWritten {
                ticket,
                result: Err(server_error()),
            },
        ),
        (
            Effect::LoadKnowledgeMode {
                ticket,
                workspace_id: ws(),
            },
            Event::KnowledgeModeLoaded {
                ticket,
                result: Ok(fixture("district-knowledge-mode.json")),
            },
        ),
        (
            Effect::SetKnowledgeMode {
                ticket,
                workspace_id: ws(),
                mode: KnowledgeMode::Internal,
            },
            Event::KnowledgeModeLoaded {
                ticket,
                result: Ok(fixture("district-knowledge-mode-patch.json")),
            },
        ),
        (
            Effect::LoadMessaging {
                ticket,
                workspace_id: ws(),
            },
            Event::MessagingLoaded {
                ticket,
                result: Ok(fixture("district-messaging.json")),
            },
        ),
        (
            Effect::WriteMessaging {
                ticket,
                workspace_id: ws(),
                write: MessagingWrite::SaveAccount(Box::new(MessagingAccountSave {
                    account_id: Some("acct-twilio".to_owned()),
                    label: None,
                    credential_source: MessagingCredentialSource::Byok,
                    credentials: twilio.clone(),
                    phone_numbers: None,
                    make_default: None,
                    creator_cell_number: None,
                })),
            },
            written(ticket),
        ),
        (
            Effect::WriteMessaging {
                ticket,
                workspace_id: ws(),
                write: MessagingWrite::SetDefault(MessagingSetDefault {
                    account_id: "acct-twilio".to_owned(),
                }),
            },
            written(ticket),
        ),
        (
            Effect::WriteMessaging {
                ticket,
                workspace_id: ws(),
                write: MessagingWrite::SetChannelDefault(MessagingSetChannelDefault {
                    channel: MessagingChannel::Sms,
                    account_id: "acct-telnyx".to_owned(),
                }),
            },
            written(ticket),
        ),
        (
            Effect::WriteMessaging {
                ticket,
                workspace_id: ws(),
                write: MessagingWrite::Delete(MessagingDelete {
                    account_id: "acct-telnyx".to_owned(),
                }),
            },
            written(ticket),
        ),
        (
            Effect::WriteMessaging {
                ticket,
                workspace_id: ws(),
                write: MessagingWrite::CreatorCell(MessagingCreatorCell {
                    creator_cell_number: "+14165550101".to_owned(),
                }),
            },
            written(ticket),
        ),
        (
            Effect::TestMessagingCredentials {
                ticket,
                workspace_id: ws(),
                credentials: twilio,
            },
            Event::MessagingCredentialsTested {
                ticket,
                result: Ok(fixture("district-messaging-test-rejected.json")),
            },
        ),
        (
            Effect::LoadCallHandling {
                ticket,
                workspace_id: ws(),
            },
            Event::CallHandlingLoaded {
                ticket,
                result: Ok(handling_answer("ai_first", 20)),
            },
        ),
        (
            Effect::SaveCallHandling {
                ticket,
                workspace_id: ws(),
                patch: CallHandlingPatch {
                    call_handling: Some(CallHandlingMode::AppFirst),
                    app_ring_seconds: Some(12),
                },
            },
            Event::CallHandlingLoaded {
                ticket,
                result: Ok(handling_answer("app_first", 12)),
            },
        ),
        (
            Effect::LoadAvailability {
                ticket,
                workspace_id: ws(),
            },
            Event::AvailabilityLoaded {
                ticket,
                result: Ok(available(true)),
            },
        ),
        (
            Effect::SetAvailability {
                ticket,
                workspace_id: ws(),
                available: false,
            },
            Event::AvailabilityLoaded {
                ticket,
                result: Ok(available(false)),
            },
        ),
        (
            Effect::LoadMembers {
                ticket,
                workspace_id: ws(),
            },
            Event::MembersLoaded {
                ticket,
                result: Ok(fixture("district-members.json")),
            },
        ),
        (
            Effect::WriteMember {
                ticket,
                workspace_id: ws(),
                write: MemberWrite::Add {
                    email: "newcomer@example.com".to_owned(),
                    role: MemberRole::Viewer,
                },
            },
            written(ticket),
        ),
        (
            Effect::WriteMember {
                ticket,
                workspace_id: ws(),
                write: MemberWrite::ChangeRole {
                    email: "operator@example.com".to_owned(),
                    role: MemberRole::Client,
                },
            },
            written(ticket),
        ),
        (
            Effect::WriteMember {
                ticket,
                workspace_id: ws(),
                write: MemberWrite::Remove {
                    email: "auditor@example.com".to_owned(),
                },
            },
            written(ticket),
        ),
        (
            Effect::RenameWorkspace {
                ticket,
                workspace_id: ws(),
                name: "Harbour Dental".to_owned(),
            },
            Event::WorkspaceRenamed {
                ticket,
                result: Ok(fixture("district-rename.json")),
            },
        ),
    ];
    for (effect, event) in cases {
        // The ticket an effect names is the one its event comes back with.
        assert_eq!(effect.ticket(), Some(ticket), "{effect:?}");
        assert_eq!(runner.run(effect.clone()).await, Some(event), "{effect:?}");
    }
    assert_eq!(
        log.take(),
        [
            "config ws-contract-active",
            "save tools ws-contract-active [\"send_sms\"]",
            "save directory ws-contract-active [\"Ops desk\", \"On-call engineer\"]",
            "save rules ws-contract-active 3",
            "save persona ws-contract-active {\"greeting\":\"\"}",
            "persona options ws-contract-active",
            "voice studio ws-contract-active",
            "preview ws-contract-active Some(\"Hello\")",
            "knowledge ws-contract-active",
            "add document ws-contract-active Hours",
            "delete document ws-contract-active doc_contract_ready",
            "knowledge mode ws-contract-active",
            "set knowledge mode ws-contract-active internal",
            "messaging ws-contract-active",
            "save account ws-contract-active {\"activeProvider\":\"twilio\",\
             \"credentialSource\":\"byok\",\"providerConfig\":{\"accountSid\":\"AC-sid\"},\
             \"accountId\":\"acct-twilio\"}",
            "default account ws-contract-active acct-twilio",
            "channel default ws-contract-active Sms acct-telnyx",
            "delete account ws-contract-active acct-telnyx",
            "creator cell ws-contract-active +14165550101",
            "test credentials ws-contract-active {\"accountSid\":\"AC-sid\"}",
            "call handling ws-contract-active",
            "save call handling ws-contract-active {\"callHandling\":\"app_first\",\
             \"appRingSeconds\":12}",
            "availability ws-contract-active",
            "set availability ws-contract-active false",
            "members ws-contract-active",
            "add member ws-contract-active newcomer@example.com viewer",
            "member role ws-contract-active operator@example.com client",
            "remove member ws-contract-active auditor@example.com",
            "rename ws-contract-active Harbour Dental",
        ]
    );
}

/// A placed call's `ConnectMedia`, as the model asks for it.
fn call_connect() -> (Model, Effect) {
    let (mut model, _) = loaded(AGENCY, "agency");
    model.update(Event::Navigate(Route::Dialer));
    model.update(Event::Dialer(DialerEvent::Edit(
        "+1 212 555 0142".to_owned(),
    )));
    let effects = model.update(Event::Dialer(DialerEvent::Dial));
    let effects = model.update(Event::Dialled {
        ticket: crate::support::ticket(&effects[0]),
        result: Ok(fixture("district-dial.json")),
    });
    let connect = effects.into_iter().next().unwrap();
    (model, connect)
}

#[tokio::test]
async fn each_voice_effect_calls_its_dependency_and_reports_back() {
    let (runner, log) = fakes(None, true);
    let ticket = a_ticket();
    assert_eq!(Effect::ReadRingSetting { ticket }.ticket(), Some(ticket));
    assert_eq!(
        Effect::SetPresence {
            ticket,
            registered: true
        }
        .ticket(),
        Some(ticket)
    );
    assert_eq!(
        runner.run(Effect::ReadRingSetting { ticket }).await,
        Some(Event::RingSettingRead {
            ticket,
            ring_here: false
        })
    );
    assert_eq!(
        runner
            .run(Effect::SaveRingSetting { ring_here: true })
            .await,
        None
    );
    assert_eq!(
        runner.run(Effect::ReadRingSetting { ticket }).await,
        Some(Event::RingSettingRead {
            ticket,
            ring_here: true
        })
    );
    assert_eq!(
        runner
            .run(Effect::SetPresence {
                ticket,
                registered: true
            })
            .await,
        Some(Event::PresenceSet {
            ticket,
            result: Ok(())
        })
    );
    assert_eq!(
        runner
            .run(Effect::SetPresence {
                ticket,
                registered: false
            })
            .await,
        Some(Event::PresenceSet {
            ticket,
            result: Err(server_error())
        })
    );
    assert_eq!(
        runner
            .run(Effect::Dial {
                ticket,
                workspace_id: AGENCY.to_owned(),
                to: "+1 212 555 0142".to_owned(),
            })
            .await,
        Some(Event::Dialled {
            ticket,
            result: Ok(fixture("district-dial.json")),
        })
    );
    assert_eq!(
        runner
            .run(Effect::AnswerCall {
                ticket,
                workspace_id: AGENCY.to_owned(),
                call_id: "call_1".to_owned(),
            })
            .await,
        Some(Event::CallAnswered {
            ticket,
            result: Ok(fixture("district-call-answer.json")),
        })
    );
    // A failed hang-up is not reported: the call is over here.
    assert_eq!(
        runner
            .run(Effect::HangUpCall {
                workspace_id: AGENCY.to_owned(),
                call_id: "CA01".to_owned(),
            })
            .await,
        None
    );
    // Nor is a failed screen report: the next change on screen is reported
    // again.
    assert_eq!(
        runner
            .run(Effect::ReportHqVoiceScreen {
                workspace_id: AGENCY.to_owned(),
                room_name: "hq_room".to_owned(),
                screen: HqVoiceScreen {
                    version: 1,
                    page: "hq".to_owned(),
                    selected: None,
                },
            })
            .await,
        None
    );
    // Nor is a failed decline: the ring is gone here, and the service's own
    // window ends it there.
    assert_eq!(
        runner
            .run(Effect::DeclineCall {
                workspace_id: AGENCY.to_owned(),
                call_id: "call_1".to_owned(),
            })
            .await,
        None
    );
    let (_, connect) = call_connect();
    let Effect::ConnectMedia { session, .. } = connect else {
        panic!("{connect:?}");
    };
    for effect in [
        connect,
        Effect::SetMicrophone {
            session,
            enabled: false,
        },
        Effect::DisconnectMedia { session },
        Effect::StartRingtone,
        Effect::StopRingtone,
        Effect::PresentWindow,
        Effect::WithdrawNotification {
            id: "call:call_1".to_owned(),
        },
    ] {
        assert_eq!(runner.run(effect).await, None);
    }
    assert_eq!(
        log.take(),
        [
            "ring here true",
            "presence true",
            "presence false",
            "dial ws-contract-active +1 212 555 0142",
            "answer ws-contract-active call_1",
            "hang up ws-contract-active CA01",
            "hq voice context ws-contract-active hq_room 1 hq",
            "decline ws-contract-active call_1",
            "connect wss://media.example.com passphrase false microphone true",
            "microphone false",
            "disconnect",
            "ringtone on",
            "ringtone off",
            "present window",
            "withdraw call:call_1",
        ]
    );
}

/// A voice session's end and discard each send their request once and report
/// nothing, answered, refused or unanswered: a refusal is logged and not tried
/// again, and an answer that does not come is waited for no longer than
/// [`HQ_VOICE_RELEASE_TIMEOUT`].
#[tokio::test(start_paused = true)]
async fn a_voice_sessions_end_is_sent_once_and_waited_for_a_bounded_time() {
    let (runner, log) = fakes(None, true);
    assert_eq!(runner.run(end("s1")).await, None);
    assert_eq!(runner.run(end("fails")).await, None);
    let start = tokio::time::Instant::now();
    assert_eq!(runner.run(end("hangs")).await, None);
    assert_eq!(start.elapsed(), HQ_VOICE_RELEASE_TIMEOUT);
    assert_eq!(
        log.take(),
        [
            "hq voice end ws-contract-active s1",
            "hq voice end ws-contract-active fails",
            "hq voice end ws-contract-active hangs",
        ]
    );
    // The id is the session's proof, and never printed.
    let shown = format!("{:?}", end("00000000-0000-4000-8000-000000000000"));
    assert!(!shown.contains("00000000"), "{shown}");
}

/// A discard the service takes is the only request. One it declines (the
/// session is older than its window), refuses, or leaves unanswered past
/// [`HQ_VOICE_RELEASE_TIMEOUT`] is followed by exactly one end, so the session
/// does not stay open and counted; the end is not tried again either.
#[tokio::test(start_paused = true)]
async fn a_discard_not_taken_is_followed_by_exactly_one_end() {
    let (runner, log) = fakes(None, true);
    assert_eq!(runner.run(discard("s2")).await, None);
    assert_eq!(log.take(), ["hq voice discard ws-contract-active s2"]);

    for id in ["too-old", "fails"] {
        assert_eq!(runner.run(discard(id)).await, None);
        assert_eq!(
            log.take(),
            [
                format!("hq voice discard ws-contract-active {id}"),
                format!("hq voice end ws-contract-active {id}"),
            ],
            "{id}"
        );
    }

    let start = tokio::time::Instant::now();
    assert_eq!(runner.run(discard("hangs")).await, None);
    assert_eq!(
        start.elapsed(),
        HQ_VOICE_RELEASE_TIMEOUT * 2,
        "each bounded"
    );
    assert_eq!(
        log.take(),
        [
            "hq voice discard ws-contract-active hangs",
            "hq voice end ws-contract-active hangs",
        ]
    );
}

fn end(id: &str) -> Effect {
    Effect::EndHqVoice {
        workspace_id: AGENCY.to_owned(),
        session_id: HqVoiceSessionId::new(id),
    }
}

fn discard(id: &str) -> Effect {
    Effect::DiscardHqVoice {
        workspace_id: AGENCY.to_owned(),
        session_id: HqVoiceSessionId::new(id),
    }
}

/// Plays the far end: on joining, reports the room joined, the callee picking
/// up and the microphone on, as a media library would.
struct ScriptedEngine {
    log: Log,
    reports: tokio::sync::mpsc::UnboundedSender<MediaUpdate>,
}

impl ScriptedEngine {
    fn report(&self, session: Ticket, event: MediaEvent) {
        self.reports
            .send(MediaUpdate { session, event })
            .expect("the test reads the reports");
    }
}

impl CallEngine for ScriptedEngine {
    async fn connect(&self, session: Ticket, credential: MediaCredential, microphone: bool) {
        self.log.push(format!(
            "connect {} microphone {microphone}",
            credential.url()
        ));
        self.report(session, MediaEvent::Connecting);
        self.report(session, MediaEvent::Connected);
        self.report(
            session,
            MediaEvent::ParticipantJoined(district_core::Participant::new(
                "sip_callee",
                None,
                false,
            )),
        );
        self.report(session, MediaEvent::Microphone(MicrophoneState::On));
    }

    async fn set_microphone(&self, session: Ticket, enabled: bool) {
        self.log.push(format!("microphone {enabled}"));
        let state = if enabled {
            MicrophoneState::On
        } else {
            MicrophoneState::Off
        };
        self.report(session, MediaEvent::Microphone(state));
    }

    async fn disconnect(&self, _session: Ticket) {
        self.log.push("disconnect");
    }
}

type ScriptedRunner = EffectRunner<
    FakeApi,
    FakeAuth,
    FakeSettings,
    FakeOpener,
    TokioClock,
    FakeLive,
    FakeNotifier,
    FakePresence,
    ScriptedEngine,
    FakeRing,
>;

/// Runs `effects` and everything they lead to, feeding the engine's reports to
/// the model, except the waits, which are handed back for the test to end.
async fn drive(
    model: &mut Model,
    runner: &ScriptedRunner,
    reports: &mut tokio::sync::mpsc::UnboundedReceiver<MediaUpdate>,
    mut pending: Vec<Effect>,
) -> Vec<Effect> {
    let mut waits = Vec::new();
    loop {
        while let Some(effect) = pending.pop() {
            if matches!(effect, Effect::Wait { .. }) {
                waits.push(effect);
            } else if let Some(event) = runner.run(effect).await {
                pending.extend(model.update(event));
            }
        }
        match reports.try_recv() {
            Ok(update) => pending.extend(model.update(Event::Media(update))),
            Err(_) => return waits,
        }
    }
}

/// The model, the runner and a scripted engine together, the way the app runs
/// them: a call placed, picked up by the far end, muted, and hung up, which
/// ends it at the carrier and leaves its room.
#[tokio::test]
async fn a_placed_call_runs_through_the_engine_from_dial_to_hang_up() {
    let log = Log::default();
    let (sender, mut reports) = tokio::sync::mpsc::unbounded_channel();
    let runner: ScriptedRunner = EffectRunner::new(
        FakeApi(log.clone()),
        FakeAuth(log.clone()),
        FakeSettings(
            Mutex::new(None),
            log.clone(),
            Mutex::new(false),
            Mutex::new(None),
        ),
        FakeOpener(true, log.clone()),
        TokioClock,
        FakeLive(log.clone()),
        FakeNotifier(log.clone()),
        FakePresence(log.clone()),
        ScriptedEngine {
            log: log.clone(),
            reports: sender,
        },
        FakeRing(log.clone()),
    );
    let (mut model, _) = loaded(AGENCY, "agency");
    model.update(Event::Navigate(Route::Dialer));
    model.update(Event::Dialer(DialerEvent::Edit(
        "+1 212 555 0142".to_owned(),
    )));
    let dial = model.update(Event::Dialer(DialerEvent::Dial));
    let waits = drive(&mut model, &runner, &mut reports, dial).await;
    assert!(
        matches!(waits.as_slice(), [Effect::Wait { .. }]),
        "the timer"
    );
    let signed_in = crate::support::signed_in(&model);
    let call = signed_in.active_call.as_ref().unwrap();
    assert_eq!(call.phase, CallPhase::InCall);
    assert_eq!(
        signed_in.media.as_ref().unwrap().microphone,
        MicrophoneState::On
    );

    let muted = model.update(Event::Microphone(false));
    drive(&mut model, &runner, &mut reports, muted).await;
    assert_eq!(
        crate::support::signed_in(&model)
            .media
            .as_ref()
            .unwrap()
            .microphone,
        MicrophoneState::Off
    );

    let hung_up = model.update(Event::Call(CallEvent::HangUp));
    drive(&mut model, &runner, &mut reports, hung_up).await;
    assert_eq!(
        crate::support::signed_in(&model)
            .active_call
            .as_ref()
            .unwrap()
            .phase,
        CallPhase::Ended(CallEnd::HungUp)
    );
    assert_eq!(
        log.take(),
        [
            "dial ws-contract-active +12125550142",
            "watch transcript Some(TranscriptWatch { workspace_id: \"ws-contract-active\", \
             call_id: \"CAabababababababababababababababab\", resubscribes: 0 })",
            "connect wss://media.example.com microphone true",
            "microphone false",
            "disconnect",
            "hang up ws-contract-active CAabababababababababababababababab",
        ]
    );
}

/// A page inside the app: an app whose opener predates it answers "not
/// supported" through the trait's default; the runner reports a page the
/// opener did not show as unavailable, and one it did as nothing.
#[tokio::test]
async fn a_page_inside_the_app_is_opened_by_the_opener_or_reported_unavailable() {
    let url = OneTimeUrl::new("https://www.distronode.com/dashboard/handoff?code=c");
    assert!(BrowserOnlyOpener.open(url.expose()).await);
    assert!(
        !BrowserOnlyOpener
            .open_embedded(url.expose(), EmbeddedView::NewPrivate)
            .await
    );

    let effect = Effect::OpenEmbedded {
        url: url.clone(),
        view: EmbeddedView::NewPrivate,
    };
    assert_eq!(effect.ticket(), None);
    assert!(!format!("{effect:?}").contains("code=c"));
    let (runner, log) = fakes(None, true);
    assert_eq!(runner.run(effect.clone()).await, None);
    assert_eq!(
        runner
            .run(Effect::OpenEmbedded {
                url: url.clone(),
                view: EmbeddedView::Same,
            })
            .await,
        None
    );
    assert_eq!(
        log.take(),
        [
            "embed NewPrivate https://www.distronode.com/dashboard/handoff?code=c",
            "embed Same https://www.distronode.com/dashboard/handoff?code=c",
        ]
    );
    let (runner, _) = fakes(None, false);
    assert_eq!(runner.run(effect).await, Some(Event::EmbeddedUnavailable));
}

/// The billing hand-off is asked for with the destination built in the
/// service's shape, the workspace when one is open, and the nonce.
#[tokio::test]
async fn a_billing_hand_off_is_asked_for_in_the_shape_the_service_admits() {
    const NONCE: &str = "n0nce-n0nce_n0nce-n0nce_n0nce-n0nce_n0nce-n";
    let state = HandOffState::generate();
    let nonce = state
        .check(&format!(
            "districtai://handoff?state={}&nonce={NONCE}",
            state.as_str()
        ))
        .unwrap();
    let ticket = a_ticket();
    let checkout = BillingDestination::Checkout(PlanChoice {
        tier: PlanTier::VoiceStarter,
        term: PlanTerm::Monthly,
        promo: None,
    });
    let bound = Effect::RequestBillingHandOff {
        ticket,
        workspace_id: Some(AGENCY.to_owned()),
        destination: checkout.clone(),
        nonce,
    };
    assert_eq!(bound.ticket(), Some(ticket));
    assert!(!format!("{bound:?}").contains(NONCE));
    let (runner, log) = fakes(None, true);
    let Some(Event::BillingHandOffReady {
        ticket: reported,
        result: Ok(answer),
    }) = runner.run(bound).await
    else {
        panic!("the link");
    };
    assert_eq!(reported, ticket);
    assert!(!format!("{answer:?}").contains("contract-handoff-code"));
    let no_workspace = Effect::RequestBillingHandOff {
        ticket,
        workspace_id: None,
        destination: checkout,
        nonce: a_nonce(),
    };
    runner.run(no_workspace).await.unwrap();
    runner
        .run(Effect::RequestBillingHandOff {
            ticket,
            workspace_id: Some(AGENCY.to_owned()),
            destination: BillingDestination::BillingPage,
            nonce: a_nonce(),
        })
        .await
        .unwrap();
    assert_eq!(
        log.take(),
        [
            format!(
                "billing hand-off Some(\"ws-contract-active\") \
                 /checkout?tier=VoiceStarter&term=monthly Some(\"{NONCE}\")"
            ),
            format!(
                "billing hand-off None /checkout?tier=VoiceStarter&term=monthly&reason=no-workspace \
                 Some(\"{RUNNER_NONCE}\")"
            ),
            format!(
                "billing hand-off Some(\"ws-contract-active\") /dashboard/district/billing \
                 Some(\"{RUNNER_NONCE}\")"
            ),
        ]
    );
}

/// The purchases setting is read from, and kept in, the app's settings.
#[tokio::test]
async fn the_purchases_setting_is_read_and_kept() {
    let (runner, log) = fakes(None, true);
    let ticket = a_ticket();
    let read = Effect::ReadPurchaseSetting { ticket };
    assert_eq!(read.ticket(), Some(ticket));
    assert_eq!(
        runner.run(read.clone()).await,
        Some(Event::PurchaseSettingRead {
            ticket,
            setting: None
        })
    );
    let save = Effect::SavePurchaseSetting {
        setting: PurchaseSetting::Off,
    };
    assert_eq!(save.ticket(), None);
    assert_eq!(runner.run(save).await, None);
    assert_eq!(
        runner.run(read).await,
        Some(Event::PurchaseSettingRead {
            ticket,
            setting: Some(PurchaseSetting::Off)
        })
    );
    assert_eq!(log.take(), ["purchases Off"]);
}

// ── Saved reads across accounts ─────────────────────────────────────────────

mod saved_reads_across_accounts {
    //! ⛔ One account is never shown another's saved offline reads, whichever
    //! way a session ends: through a real `ApiClient` with saved reads, driven by
    //! the runner.

    use std::sync::atomic::{AtomicBool, Ordering};

    use district_api::{
        AccessToken, ApiClient, ApiConfig, MemoryReadCache, ReauthReason, RetryReason, SystemClock,
        TokenError, TokenSource,
    };
    use district_auth::{AccessClaims, Persistence};
    use district_core::{Auth, EffectRunner, RestoreError, SignInError, SignedInSession};
    use district_model::{ClientIdentity, Platform};
    use serde_json::json;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    use super::*;

    /// A token source that is fine, or whose refresh cannot leave the machine.
    #[derive(Clone, Default)]
    struct Tokens(Arc<AtomicBool>);

    impl TokenSource for Tokens {
        async fn access_token(&self) -> Result<AccessToken, TokenError> {
            if self.0.load(Ordering::SeqCst) {
                Err(TokenError::RetryLater(RetryReason::Offline))
            } else {
                Ok(AccessToken::new("t"))
            }
        }

        fn invalidate(&self, _rejected: &AccessToken) -> bool {
            false
        }
    }

    /// Sign-in whose restore and code exchange answer what the test sets.
    #[derive(Clone)]
    struct ScriptedAuth {
        restore: Arc<Mutex<Result<AccessClaims, RestoreError>>>,
        sign_in: Arc<Mutex<Option<AccessClaims>>>,
    }

    fn as_user(user: &str) -> AccessClaims {
        AccessClaims {
            user_id: user.to_owned(),
            device_id: "device-1".to_owned(),
            expires_at_secs: 4_000_000_000,
        }
    }

    impl Auth for ScriptedAuth {
        async fn restore(&self) -> Result<AccessClaims, RestoreError> {
            self.restore.lock().unwrap().clone()
        }

        fn begin_sign_in(&self) -> String {
            String::new()
        }

        fn cancel_sign_in(&self) {}

        async fn complete_sign_in(&self, _callback: &str) -> Result<SignedInSession, SignInError> {
            self.sign_in
                .lock()
                .unwrap()
                .clone()
                .map(|claims| SignedInSession {
                    claims,
                    persistence: Persistence::Saved,
                })
                .ok_or(SignInError::Exchange(ExchangeFailure::Rejected))
        }

        async fn sign_out(&self, _revision: Ticket) -> SignOutReport {
            signed_out()
        }

        async fn drain_revoke_outbox(&self) -> DrainReport {
            DrainReport::default()
        }

        async fn save_session(&self) {}
    }

    struct World {
        runner: EffectRunner<
            ApiClient<Tokens>,
            ScriptedAuth,
            FakeSettings,
            FakeOpener,
            TokioClock,
            FakeLive,
            FakeNotifier,
            FakePresence,
            FakeEngine,
            FakeRing,
        >,
        auth: ScriptedAuth,
        offline: Tokens,
        _server: MockServer,
    }

    async fn world() -> World {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/district/workspace/list"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({
                "success": true,
                "workspaces": [{"id": "ws-a", "name": "A's workspace", "region": "us", "role": "agency"}]
            })))
            .mount(&server)
            .await;
        let identity = ClientIdentity::new(Platform::Linux, "DistrictAI-Linux", "1.0.0");
        let config = ApiConfig::new(identity)
            .with_base_url(&server.uri())
            .unwrap();
        let offline = Tokens::default();
        let api = ApiClient::new(config, offline.clone())
            .unwrap()
            .with_saved_reads(MemoryReadCache::new(), SystemClock);
        let auth = ScriptedAuth {
            restore: Arc::new(Mutex::new(Ok(as_user("user-a")))),
            sign_in: Arc::new(Mutex::new(None)),
        };
        let log = Log::default();
        let runner = EffectRunner::new(
            api,
            auth.clone(),
            FakeSettings(
                Mutex::new(None),
                log.clone(),
                Mutex::new(false),
                Mutex::new(None),
            ),
            FakeOpener(true, log.clone()),
            TokioClock,
            FakeLive(log.clone()),
            FakeNotifier(log.clone()),
            FakePresence(log.clone()),
            FakeEngine(log.clone()),
            FakeRing(log.clone()),
        );
        World {
            runner,
            auth,
            offline,
            _server: server,
        }
    }

    impl World {
        async fn restore(&self) {
            self.runner
                .run(Effect::RestoreSession { ticket: a_ticket() })
                .await;
        }

        async fn sign_in_as(&self, user: &str) {
            *self.auth.sign_in.lock().unwrap() = Some(as_user(user));
            let event = self
                .runner
                .run(Effect::CompleteSignIn {
                    ticket: a_ticket(),
                    callback: "districtai://auth?code=c".to_owned(),
                })
                .await;
            assert!(matches!(
                event,
                Some(Event::SignInCompleted { result: Ok(_), .. })
            ));
        }

        /// The workspace list, as the runner reads it: whether it answered.
        async fn list_answers(&self) -> bool {
            match self
                .runner
                .run(Effect::LoadWorkspaces { ticket: a_ticket() })
                .await
            {
                Some(Event::WorkspacesLoaded { result, .. }) => result.is_ok(),
                other => panic!("{other:?}"),
            }
        }

        fn go_offline(&self, offline: bool) {
            self.offline.0.store(offline, Ordering::SeqCst);
        }
    }

    #[tokio::test]
    async fn an_expired_session_at_start_up_then_a_new_account_sees_nothing_of_the_old() {
        let w = world().await;
        w.restore().await;
        assert!(w.list_answers().await, "A reads its workspaces");
        w.go_offline(true);
        assert!(w.list_answers().await, "and has A's copy offline");
        w.go_offline(false);

        // The next launch finds A's session expired.
        *w.auth.restore.lock().unwrap() = Err(RestoreError::Token(TokenError::SignInRequired(
            ReauthReason::NoSession,
        )));
        w.restore().await;
        w.sign_in_as("user-b").await;

        w.go_offline(true);
        assert!(!w.list_answers().await, "B is shown nothing of A's");
    }

    #[tokio::test]
    async fn a_sign_in_as_another_account_sees_nothing_of_the_old() {
        let w = world().await;
        w.sign_in_as("user-a").await;
        assert!(w.list_answers().await);

        // No sign-out ran (the app was killed first, say): B signs straight in.
        w.sign_in_as("user-b").await;

        w.go_offline(true);
        assert!(!w.list_answers().await, "B is shown nothing of A's");
    }

    /// Now, in Unix epoch milliseconds, as `SystemClock` stamps a saved copy.
    fn now_ms() -> i64 {
        let since_epoch = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap();
        i64::try_from(since_epoch.as_millis()).unwrap()
    }

    #[tokio::test]
    async fn the_runner_says_when_a_saved_copy_is_on_screen_and_from_when() {
        let w = world().await;
        w.restore().await;
        let before = now_ms();
        assert!(w.list_answers().await);
        let after = now_ms();
        assert_eq!(w.runner.showing_saved_since(), None, "the service answered");

        w.go_offline(true);
        assert!(w.list_answers().await);
        let since = w
            .runner
            .showing_saved_since()
            .expect("the saved copy answered");
        assert!(
            (before..=after).contains(&since),
            "saved at {since}, when the service last answered ({before}..={after})"
        );

        // Back online: the service's answer takes the banner away.
        w.go_offline(false);
        assert!(w.list_answers().await);
        assert_eq!(w.runner.showing_saved_since(), None);
    }

    #[tokio::test]
    async fn a_launch_offline_keeps_the_accounts_own_copies() {
        let w = world().await;
        w.restore().await;
        assert!(w.list_answers().await);

        // The refresh cannot leave the machine: the session is intact, and so are
        // its copies.
        w.go_offline(true);
        *w.auth.restore.lock().unwrap() = Err(RestoreError::Token(TokenError::RetryLater(
            RetryReason::Offline,
        )));
        w.restore().await;
        assert!(w.list_answers().await);

        // A token that cannot be read ends it like an expired one.
        *w.auth.restore.lock().unwrap() = Err(RestoreError::UnreadableToken);
        w.restore().await;
        assert!(!w.list_answers().await);
    }
}
