// SPDX-FileCopyrightText: Distronode Corporation
//
// SPDX-License-Identifier: Apache-2.0

//! The real implementations of the runner's API, sign-in, live updates and
//! presence traits, over `district-api`, `district-auth` and `district-live`.

use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use district_api::{ApiClient, ApiConfig, ApiError, ConversationsQuery, TokenSource};
use district_auth::{
    AccessClaims, AuthorizationGrant, DrainReport, ExchangeOutcome, LoginError, LoginFlow,
    NativeAuthApi, REDIRECT_URI, RefreshApi, RevokeApi, SessionStore, SignOut, SignOutReport,
    TokenRefreshCoordinator,
};
use district_l10n::Locale;
use district_live::{LiveConfig, TelemetryHub, TokenMinter, WorkspaceUpdate};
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
    SchedulingEnableResponse, SchedulingHandOffResponse, SchedulingStatusResponse,
    SendMessageRequest, SendMessageResponse, SettingsSaveResponse, SetupResponse,
    SupportCloseResponse, SupportReplyResponse, SupportRequestCreateResponse, SupportRequestDraft,
    SupportRequestResponse, SupportRequestsResponse, ThreadRef, TimelineCursor, TimelineResponse,
    UnreadCountResponse, UpdateContactRequest, UsageHistoryResponse, UsageResponse,
    WhatsAppTemplatesResponse, WhatsAppWindowResponse, WorkflowListResponse, WorkflowRunsResponse,
    WorkflowToggleResponse, WorkspaceBillingResponse, WorkspaceListResponse,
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
    PresenceRegistration, PushRegistrationResponse, RenameResponse, RoutingRule,
    VoiceStudioResponse, WorkspaceConfigResponse, WorkspaceSaveResponse,
};
use district_model::{
    ConnectionsResponse, ForwardingCheckMode, ForwardingCheckResponse, SetupLookupResponse,
    SetupStep, SetupStepState, SetupTestCallResponse,
};
use district_model::{Credential, MfaConfirmation, MfaEnrollment, MfaStatus, ReauthAction};
use district_model::{
    MetaWindowResponse, SchedulingAdminReply, SchedulingAdminRequest, SchedulingSecret,
};
use serde_json::{Map, Value};
use tokio::sync::mpsc::UnboundedReceiver;
use url::Url;

use crate::account_security::ReauthProof;
use crate::model::Ticket;
use crate::number_admin::{NumberAnswer, NumberCall};
use crate::presence::{Presence, PresenceApi, PresenceSignOut};
use crate::runner::{Auth, DistrictApi, LiveUpdates};
use crate::session::{ExchangeFailure, RestoreError, SignInError, SignedInSession};
use crate::transcript::TranscriptWatch;

impl<S: TokenSource> DistrictApi for ApiClient<S> {
    fn clear_saved_reads(&self) {
        ApiClient::clear_saved_reads(self);
    }

    fn own_saved_reads(&self, user_id: &str) {
        ApiClient::own_saved_reads(self, user_id);
    }

    fn showing_saved_since(&self) -> Option<i64> {
        ApiClient::showing_saved_since(self)
    }

    fn workspace_list(
        &self,
    ) -> impl Future<Output = Result<WorkspaceListResponse, ApiError>> + Send {
        ApiClient::workspace_list(self)
    }

    fn overview(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<OverviewResponse, ApiError>> + Send {
        ApiClient::overview(self, workspace_id)
    }

    fn setup_status(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<SetupResponse, ApiError>> + Send {
        ApiClient::setup_status(self, workspace_id)
    }

    fn save_setup(
        &self,
        workspace_id: &str,
        steps: &[(SetupStep, SetupStepState)],
        business_facts: Option<&Map<String, Value>>,
    ) -> impl Future<Output = Result<SetupResponse, ApiError>> + Send {
        ApiClient::save_setup(self, workspace_id, steps, business_facts)
    }

    fn look_up_website(
        &self,
        workspace_id: &str,
        website_url: &str,
        locale: Locale,
    ) -> impl Future<Output = Result<SetupLookupResponse, ApiError>> + Send {
        ApiClient::look_up_website(self, workspace_id, website_url, locale)
    }

    fn place_test_call(
        &self,
        workspace_id: &str,
        phone: &str,
    ) -> impl Future<Output = Result<SetupTestCallResponse, ApiError>> + Send {
        ApiClient::place_test_call(self, workspace_id, phone)
    }

    fn forwarding_check(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<ForwardingCheckResponse, ApiError>> + Send {
        ApiClient::forwarding_check(self, workspace_id)
    }

    fn start_forwarding_check(
        &self,
        workspace_id: &str,
        business_line: &str,
        mode: ForwardingCheckMode,
    ) -> impl Future<Output = Result<ForwardingCheckResponse, ApiError>> + Send {
        ApiClient::start_forwarding_check(self, workspace_id, business_line, mode)
    }

    fn connections(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<ConnectionsResponse, ApiError>> + Send {
        ApiClient::connections(self, workspace_id)
    }

    fn devices(&self) -> impl Future<Output = Result<DeviceListResponse, ApiError>> + Send {
        ApiClient::native_devices(self)
    }

    fn revoke_device(
        &self,
        device_id: &str,
    ) -> impl Future<Output = Result<DeviceRevokeResponse, ApiError>> + Send {
        ApiClient::revoke_device(self, device_id)
    }

    fn revoke_all_devices(
        &self,
    ) -> impl Future<Output = Result<DeviceRevokeResponse, ApiError>> + Send {
        ApiClient::revoke_all_devices(self)
    }

    fn mfa_status(&self) -> impl Future<Output = Result<MfaStatus, ApiError>> + Send {
        ApiClient::mfa_status(self)
    }

    fn mfa_enroll(&self) -> impl Future<Output = Result<MfaEnrollment, ApiError>> + Send {
        ApiClient::mfa_enroll(self)
    }

    fn mfa_confirm(
        &self,
        code: &Credential,
    ) -> impl Future<Output = Result<MfaConfirmation, ApiError>> + Send {
        ApiClient::mfa_confirm(self, code)
    }

    fn mfa_disable(&self) -> impl Future<Output = Result<(), ApiError>> + Send {
        ApiClient::mfa_disable(self)
    }

    async fn reauthenticate(
        &self,
        action: ReauthAction,
        proof: &ReauthProof,
    ) -> Result<i64, ApiError> {
        match proof {
            ReauthProof::Provider { code, verifier } => {
                self.native_reauth_sso(action, code, verifier.expose(), REDIRECT_URI)
                    .await
            }
            ReauthProof::Password { password, code } => {
                self.native_reauth_password(action, password, code.as_ref())
                    .await
            }
        }
    }

    fn delete_account(
        &self,
        confirmation: &str,
    ) -> impl Future<Output = Result<bool, ApiError>> + Send {
        ApiClient::delete_account(self, confirmation)
    }

    fn conversations(
        &self,
        workspace_id: &str,
        query: ConversationsQuery,
    ) -> impl Future<Output = Result<ConversationsResponse, ApiError>> + Send {
        ApiClient::conversations(self, workspace_id, query)
    }

    fn timeline(
        &self,
        workspace_id: &str,
        thread: &ThreadRef,
        older_than: Option<&TimelineCursor>,
        meta_channels: bool,
    ) -> impl Future<Output = Result<TimelineResponse, ApiError>> + Send {
        ApiClient::timeline(self, workspace_id, thread, older_than, meta_channels)
    }

    fn unread_count(
        &self,
        workspace_id: &str,
        meta_channels: bool,
    ) -> impl Future<Output = Result<UnreadCountResponse, ApiError>> + Send {
        ApiClient::unread_count(self, workspace_id, meta_channels)
    }

    fn search_messages(
        &self,
        workspace_id: &str,
        query: &str,
    ) -> impl Future<Output = Result<MessageSearchResponse, ApiError>> + Send {
        ApiClient::search_messages(self, workspace_id, query)
    }

    fn message_thread(
        &self,
        workspace_id: &str,
        message_id: &str,
        meta_channels: bool,
    ) -> impl Future<Output = Result<MessageThreadResponse, ApiError>> + Send {
        ApiClient::message_thread(self, workspace_id, message_id, meta_channels)
    }

    fn assign_conversation(
        &self,
        workspace_id: &str,
        thread_key: &str,
        assignee_email: Option<&str>,
    ) -> impl Future<Output = Result<ConversationAssignResponse, ApiError>> + Send {
        ApiClient::assign_conversation(self, workspace_id, thread_key, assignee_email)
    }

    fn whatsapp_window(
        &self,
        workspace_id: &str,
        to: &str,
    ) -> impl Future<Output = Result<WhatsAppWindowResponse, ApiError>> + Send {
        ApiClient::whatsapp_window(self, workspace_id, to)
    }

    fn whatsapp_templates(
        &self,
        workspace_id: &str,
        sender_id: &str,
    ) -> impl Future<Output = Result<WhatsAppTemplatesResponse, ApiError>> + Send {
        ApiClient::whatsapp_templates(self, workspace_id, sender_id)
    }

    fn meta_window(
        &self,
        workspace_id: &str,
        channel: &str,
        to: &str,
    ) -> impl Future<Output = Result<MetaWindowResponse, ApiError>> + Send {
        ApiClient::meta_window(self, workspace_id, channel, to)
    }

    fn send_message(
        &self,
        workspace_id: &str,
        message: &SendMessageRequest,
    ) -> impl Future<Output = Result<SendMessageResponse, ApiError>> + Send {
        ApiClient::send_message(self, workspace_id, message)
    }

    fn mark_read(
        &self,
        workspace_id: &str,
        thread: &ThreadRef,
    ) -> impl Future<Output = Result<MarkReadResponse, ApiError>> + Send {
        ApiClient::mark_read(self, workspace_id, thread)
    }

    fn upload_media(
        &self,
        workspace_id: &str,
        file_name: &str,
        mime_type: &str,
        bytes: Vec<u8>,
    ) -> impl Future<Output = Result<MediaUploadResponse, ApiError>> + Send {
        ApiClient::upload_media(self, workspace_id, file_name, mime_type, bytes)
    }

    fn draft(
        &self,
        workspace_id: &str,
        thread_key: &str,
    ) -> impl Future<Output = Result<DraftResponse, ApiError>> + Send {
        ApiClient::draft(self, workspace_id, thread_key)
    }

    fn drafts(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<DraftListResponse, ApiError>> + Send {
        ApiClient::drafts(self, workspace_id)
    }

    fn save_draft(
        &self,
        workspace_id: &str,
        draft: &DraftSaveRequest,
    ) -> impl Future<Output = Result<DraftResponse, ApiError>> + Send {
        ApiClient::save_draft(self, workspace_id, draft)
    }

    fn delete_draft(
        &self,
        workspace_id: &str,
        thread_key: &str,
    ) -> impl Future<Output = Result<DraftDeleteResponse, ApiError>> + Send {
        ApiClient::delete_draft(self, workspace_id, thread_key)
    }

    fn generate_ai_draft(
        &self,
        workspace_id: &str,
        thread: &ThreadRef,
    ) -> impl Future<Output = Result<AiDraftResponse, ApiError>> + Send {
        ApiClient::generate_ai_draft(self, workspace_id, thread)
    }

    fn calls(
        &self,
        workspace_id: &str,
        limit: u32,
        offset: u32,
    ) -> impl Future<Output = Result<Vec<CallSummary>, ApiError>> + Send {
        ApiClient::calls(self, workspace_id, limit, offset)
    }

    fn call_detail(
        &self,
        workspace_id: &str,
        call_id: &str,
    ) -> impl Future<Output = Result<CallDetailResponse, ApiError>> + Send {
        ApiClient::call_detail(self, workspace_id, call_id)
    }

    fn call_transcript(
        &self,
        workspace_id: &str,
        call_id: &str,
    ) -> impl Future<Output = Result<CallTranscriptResponse, ApiError>> + Send {
        ApiClient::call_transcript(self, workspace_id, call_id)
    }

    fn monitor_call(
        &self,
        call_id: &LiveCallId,
    ) -> impl Future<Output = Result<CallMonitorTokenResponse, ApiError>> + Send {
        ApiClient::monitor_call(self, call_id)
    }

    fn take_over_call(
        &self,
        workspace_id: &str,
        call_id: &LiveCallId,
    ) -> impl Future<Output = Result<CallTakeoverResponse, ApiError>> + Send {
        ApiClient::take_over_call(self, workspace_id, call_id.as_str())
    }

    fn call_whisper(
        &self,
        workspace_id: &str,
        call_id: &LiveCallId,
        whisper: &str,
    ) -> impl Future<Output = Result<CallWhisperResponse, ApiError>> + Send {
        ApiClient::call_whisper(self, workspace_id, call_id.as_str(), whisper)
    }

    fn contacts(
        &self,
        workspace_id: &str,
        limit: u32,
        offset: u32,
    ) -> impl Future<Output = Result<ContactListResponse, ApiError>> + Send {
        ApiClient::contacts(self, workspace_id, limit, offset)
    }

    fn contact(
        &self,
        workspace_id: &str,
        contact_id: &str,
    ) -> impl Future<Output = Result<ContactDetailResponse, ApiError>> + Send {
        ApiClient::contact(self, workspace_id, contact_id)
    }

    fn blocked_contacts(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<BlockedContactsResponse, ApiError>> + Send {
        ApiClient::blocked_contacts(self, workspace_id)
    }

    fn create_contact(
        &self,
        workspace_id: &str,
        contact: &CreateContactRequest,
    ) -> impl Future<Output = Result<ContactMutationResponse, ApiError>> + Send {
        ApiClient::create_contact(self, workspace_id, contact)
    }

    fn update_contact(
        &self,
        workspace_id: &str,
        change: &UpdateContactRequest,
    ) -> impl Future<Output = Result<ContactMutationResponse, ApiError>> + Send {
        ApiClient::update_contact(self, workspace_id, change)
    }

    fn delete_contact(
        &self,
        workspace_id: &str,
        contact_id: &str,
    ) -> impl Future<Output = Result<ContactMutationResponse, ApiError>> + Send {
        ApiClient::delete_contact(self, workspace_id, contact_id)
    }

    fn enrich_contact(
        &self,
        workspace_id: &str,
        contact_id: &str,
    ) -> impl Future<Output = Result<EnrichResponse, ApiError>> + Send {
        ApiClient::enrich_contact(self, workspace_id, contact_id)
    }

    fn clear_contact_intel(
        &self,
        workspace_id: &str,
        contact_id: &str,
    ) -> impl Future<Output = Result<ClearIntelResponse, ApiError>> + Send {
        ApiClient::clear_contact_intel(self, workspace_id, contact_id)
    }

    fn set_contact_blocked(
        &self,
        workspace_id: &str,
        target: &BlockTarget,
        blocked: bool,
    ) -> impl Future<Output = Result<ContactBlockResponse, ApiError>> + Send {
        ApiClient::set_contact_blocked(self, workspace_id, target, blocked)
    }

    fn hq_prompt(
        &self,
        workspace_id: &str,
        prompt: &str,
        history: &[HqTurn],
    ) -> impl Future<Output = Result<HqPromptResponse, ApiError>> + Send {
        ApiClient::hq_prompt(self, workspace_id, prompt, history)
    }

    fn hq_confirm(
        &self,
        workspace_id: &str,
        proposal: &HqPendingWrite,
    ) -> impl Future<Output = Result<HqConfirmResponse, ApiError>> + Send {
        ApiClient::hq_confirm(self, workspace_id, proposal)
    }

    fn hq_voice_token(
        &self,
        workspace_id: &str,
        locale: Locale,
        history: &[HqTurn],
    ) -> impl Future<Output = Result<HqVoiceTokenResponse, ApiError>> + Send {
        ApiClient::hq_voice_token(self, workspace_id, locale, history)
    }

    fn hq_confirm_voice(
        &self,
        workspace_id: &str,
        proposal: &HqVoiceProposal,
    ) -> impl Future<Output = Result<HqConfirmResponse, ApiError>> + Send {
        ApiClient::hq_confirm_voice(self, workspace_id, proposal)
    }

    fn hq_proposal_cancel(
        &self,
        workspace_id: &str,
        proposal_id: &str,
    ) -> impl Future<Output = Result<HqProposalCancelResponse, ApiError>> + Send {
        ApiClient::hq_proposal_cancel(self, workspace_id, proposal_id)
    }

    fn hq_voice_end(
        &self,
        workspace_id: &str,
        session_id: &str,
    ) -> impl Future<Output = Result<HqVoiceEndResponse, ApiError>> + Send {
        ApiClient::hq_voice_end(self, workspace_id, session_id)
    }

    fn hq_voice_discard(
        &self,
        workspace_id: &str,
        session_id: &str,
    ) -> impl Future<Output = Result<HqVoiceDiscardResponse, ApiError>> + Send {
        ApiClient::hq_voice_discard(self, workspace_id, session_id)
    }

    fn hq_voice_context(
        &self,
        workspace_id: &str,
        room_name: &str,
        screen: &HqVoiceScreen,
    ) -> impl Future<Output = Result<HqVoiceContextResponse, ApiError>> + Send {
        ApiClient::hq_voice_context(self, workspace_id, room_name, screen)
    }

    fn analytics(
        &self,
        workspace_id: &str,
        range: AnalyticsRange,
    ) -> impl Future<Output = Result<AnalyticsResponse, ApiError>> + Send {
        ApiClient::analytics(self, workspace_id, range)
    }

    fn usage(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<UsageResponse, ApiError>> + Send {
        ApiClient::usage(self, workspace_id)
    }

    fn usage_history(
        &self,
        workspace_id: &str,
        months: u32,
    ) -> impl Future<Output = Result<UsageHistoryResponse, ApiError>> + Send {
        ApiClient::usage_history(self, workspace_id, months)
    }

    fn number_search(
        &self,
        workspace_id: &str,
        search: &NumberSearch,
    ) -> impl Future<Output = Result<NumberSearchResponse, ApiError>> + Send {
        ApiClient::number_search(self, workspace_id, search)
    }

    fn owned_numbers(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<OwnedNumbersResponse, ApiError>> + Send {
        ApiClient::owned_numbers(self, workspace_id)
    }

    async fn number_call(
        &self,
        workspace_id: &str,
        call: &NumberCall,
    ) -> Result<NumberAnswer, ApiError> {
        let ws = workspace_id;
        Ok(match call {
            NumberCall::CarrierStatus => {
                NumberAnswer::CarrierStatus(self.provider_status(ws).await?)
            }
            NumberCall::SipTrunks => NumberAnswer::SipTrunks(self.sip_trunks(ws).await?),
            NumberCall::CreateSipTrunk(draft) => {
                NumberAnswer::SipTrunkCreated(self.create_sip_trunk(ws, draft).await?)
            }
            NumberCall::VerifyService => {
                NumberAnswer::VerifyService(self.verify_service(ws).await?)
            }
            NumberCall::SetVerifyService(enabled) => {
                NumberAnswer::VerifyService(self.set_verify_service(ws, *enabled).await?)
            }
            NumberCall::Configure(number) => {
                self.configure_number(ws, number).await?;
                NumberAnswer::Configured
            }
            NumberCall::Release(number) => {
                NumberAnswer::Released(self.release_number(ws, number).await?)
            }
            NumberCall::Lookup(number) => {
                NumberAnswer::LookedUp(self.lookup_number(ws, number).await?)
            }
            NumberCall::RegisterA2p(draft) => {
                NumberAnswer::A2pRegistered(self.register_a2p(ws, draft).await?)
            }
            NumberCall::VerifyTollFree(draft) => {
                NumberAnswer::TollFreeFiled(self.verify_toll_free(ws, draft).await?)
            }
            NumberCall::Requirements {
                country,
                number_type,
                end_user_type,
            } => NumberAnswer::Requirements(
                self.number_requirements(
                    ws,
                    country,
                    number_type.as_deref(),
                    end_user_type.as_deref(),
                )
                .await?,
            ),
            NumberCall::Registrations => {
                NumberAnswer::Registrations(self.number_registrations(ws).await?)
            }
            NumberCall::CreateRegistration(draft) => {
                NumberAnswer::RegistrationCreated(self.create_number_registration(ws, draft).await?)
            }
            NumberCall::UploadRegistrationDocument(upload) => {
                NumberAnswer::RegistrationDocumentUploaded(
                    self.upload_registration_document(ws, upload).await?,
                )
            }
            NumberCall::RemoveRegistrationDocument {
                bundle_id,
                document_id,
            } => NumberAnswer::RegistrationDocumentRemoved(
                self.delete_registration_document(ws, bundle_id, document_id)
                    .await?,
            ),
            NumberCall::SubmitRegistration {
                bundle_id,
                end_user_attributes,
            } => NumberAnswer::RegistrationSubmitted(
                self.submit_number_registration(ws, bundle_id, end_user_attributes)
                    .await?,
            ),
        })
    }

    fn workspace_billing(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<WorkspaceBillingResponse, ApiError>> + Send {
        ApiClient::workspace_billing(self, workspace_id)
    }

    fn account_billing(
        &self,
    ) -> impl Future<Output = Result<AccountBillingResponse, ApiError>> + Send {
        ApiClient::account_billing(self)
    }

    fn save_language(
        &self,
        locale: &'static str,
    ) -> impl Future<Output = Result<SettingsSaveResponse, ApiError>> + Send {
        ApiClient::save_language(self, locale)
    }

    fn workflows(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<WorkflowListResponse, ApiError>> + Send {
        ApiClient::workflows(self, workspace_id)
    }

    fn workflow_runs(
        &self,
        workspace_id: &str,
        workflow_id: &str,
        limit: u32,
        offset: u32,
    ) -> impl Future<Output = Result<WorkflowRunsResponse, ApiError>> + Send {
        ApiClient::workflow_runs(self, workspace_id, workflow_id, limit, offset)
    }

    fn set_workflow_active(
        &self,
        workspace_id: &str,
        workflow_id: &str,
        active: bool,
    ) -> impl Future<Output = Result<WorkflowToggleResponse, ApiError>> + Send {
        ApiClient::set_workflow_active(self, workspace_id, workflow_id, active)
    }

    fn campaign_status(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<CampaignStatusResponse, ApiError>> + Send {
        ApiClient::campaign_status(self, workspace_id)
    }

    fn set_campaign_enabled(
        &self,
        workspace_id: &str,
        enabled: bool,
    ) -> impl Future<Output = Result<CampaignStatusResponse, ApiError>> + Send {
        ApiClient::set_campaign_enabled(self, workspace_id, enabled)
    }

    fn scheduling_status(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<SchedulingStatusResponse, ApiError>> + Send {
        ApiClient::scheduling_status(self, workspace_id)
    }

    fn enable_scheduling(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<SchedulingEnableResponse, ApiError>> + Send {
        ApiClient::enable_scheduling(self, workspace_id)
    }

    fn scheduling_hand_off(
        &self,
        workspace_id: &str,
        next: Option<&str>,
        nonce: Option<&str>,
    ) -> impl Future<Output = Result<SchedulingHandOffResponse, ApiError>> + Send {
        ApiClient::scheduling_hand_off(self, workspace_id, next, nonce)
    }

    fn scheduling_admin(
        &self,
        workspace_id: &str,
        request: &SchedulingAdminRequest,
    ) -> impl Future<Output = Result<SchedulingAdminReply, ApiError>> + Send {
        ApiClient::scheduling_admin(self, workspace_id, request)
    }

    fn scheduling_sign_in(
        &self,
        workspace_id: &str,
        next: &str,
    ) -> impl Future<Output = Result<SchedulingSecret, ApiError>> + Send {
        ApiClient::scheduling_sign_in(self, workspace_id, next)
    }

    fn billing_hand_off(
        &self,
        workspace_id: Option<&str>,
        next: &str,
        nonce: Option<&str>,
    ) -> impl Future<Output = Result<BillingHandOffResponse, ApiError>> + Send {
        ApiClient::billing_hand_off(self, workspace_id, next, nonce)
    }

    fn desk_settings(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<DeskSettingsResponse, ApiError>> + Send {
        ApiClient::desk_settings(self, workspace_id)
    }

    fn save_desk_settings(
        &self,
        workspace_id: &str,
        patch: &DeskSettingsPatch,
    ) -> impl Future<Output = Result<DeskSettingsResponse, ApiError>> + Send {
        ApiClient::save_desk_settings(self, workspace_id, patch)
    }

    fn upload_desk_logo(
        &self,
        workspace_id: &str,
        file_name: &str,
        mime_type: &str,
        bytes: Vec<u8>,
    ) -> impl Future<Output = Result<DeskSettingsResponse, ApiError>> + Send {
        ApiClient::upload_desk_logo(self, workspace_id, file_name, mime_type, bytes)
    }

    fn delete_desk_logo(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<DeskLogoRemovalResponse, ApiError>> + Send {
        ApiClient::delete_desk_logo(self, workspace_id)
    }

    fn desk_tickets(
        &self,
        workspace_id: &str,
        status: Option<DeskTicketStatus>,
    ) -> impl Future<Output = Result<DeskTicketsResponse, ApiError>> + Send {
        ApiClient::desk_tickets(self, workspace_id, status)
    }

    fn create_desk_ticket(
        &self,
        workspace_id: &str,
        draft: &DeskTicketDraft,
        idempotency_key: Option<&str>,
    ) -> impl Future<Output = Result<DeskTicketCreateResponse, ApiError>> + Send {
        ApiClient::create_desk_ticket(self, workspace_id, draft, idempotency_key)
    }

    fn desk_ticket(
        &self,
        workspace_id: &str,
        ticket_id: &str,
    ) -> impl Future<Output = Result<DeskTicketResponse, ApiError>> + Send {
        ApiClient::desk_ticket(self, workspace_id, ticket_id)
    }

    fn reply_to_desk_ticket(
        &self,
        workspace_id: &str,
        ticket_id: &str,
        message: &str,
        idempotency_key: Option<&str>,
    ) -> impl Future<Output = Result<DeskReplyResponse, ApiError>> + Send {
        ApiClient::reply_to_desk_ticket(self, workspace_id, ticket_id, message, idempotency_key)
    }

    fn set_desk_ticket_status(
        &self,
        workspace_id: &str,
        ticket_id: &str,
        status: DeskTicketStatus,
    ) -> impl Future<Output = Result<DeskTicketStatusResponse, ApiError>> + Send {
        ApiClient::set_desk_ticket_status(self, workspace_id, ticket_id, status)
    }

    fn support_requests(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<SupportRequestsResponse, ApiError>> + Send {
        ApiClient::support_requests(self, workspace_id)
    }

    fn create_support_request(
        &self,
        workspace_id: &str,
        draft: &SupportRequestDraft,
        idempotency_key: Option<&str>,
    ) -> impl Future<Output = Result<SupportRequestCreateResponse, ApiError>> + Send {
        ApiClient::create_support_request(self, workspace_id, draft, idempotency_key)
    }

    fn support_request(
        &self,
        workspace_id: &str,
        key: &str,
    ) -> impl Future<Output = Result<SupportRequestResponse, ApiError>> + Send {
        ApiClient::support_request(self, workspace_id, key)
    }

    fn reply_to_support_request(
        &self,
        workspace_id: &str,
        key: &str,
        body: &str,
    ) -> impl Future<Output = Result<SupportReplyResponse, ApiError>> + Send {
        ApiClient::reply_to_support_request(self, workspace_id, key, body)
    }

    fn close_support_request(
        &self,
        workspace_id: &str,
        key: &str,
    ) -> impl Future<Output = Result<SupportCloseResponse, ApiError>> + Send {
        ApiClient::close_support_request(self, workspace_id, key)
    }

    fn meetings(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<Vec<MeetingSummary>, ApiError>> + Send {
        ApiClient::meetings(self, workspace_id)
    }

    fn meeting_detail(
        &self,
        workspace_id: &str,
        meeting_id: &str,
    ) -> impl Future<Output = Result<MeetingDetail, ApiError>> + Send {
        ApiClient::meeting_detail(self, workspace_id, meeting_id)
    }

    fn room_token(
        &self,
        room: &MeetRoomName,
    ) -> impl Future<Output = Result<RoomTokenResponse, ApiError>> + Send {
        ApiClient::room_token(self, room)
    }

    fn workspace_config(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<WorkspaceConfigResponse, ApiError>> + Send {
        ApiClient::workspace_config(self, workspace_id)
    }

    fn save_tools(
        &self,
        workspace_id: &str,
        allowed_tools: &[String],
    ) -> impl Future<Output = Result<WorkspaceSaveResponse, ApiError>> + Send {
        ApiClient::save_tools(self, workspace_id, allowed_tools)
    }

    fn save_directory(
        &self,
        workspace_id: &str,
        entries: &[DirectoryEntry],
    ) -> impl Future<Output = Result<WorkspaceSaveResponse, ApiError>> + Send {
        ApiClient::save_directory(self, workspace_id, entries)
    }

    fn save_routing_rules(
        &self,
        workspace_id: &str,
        rules: &[RoutingRule],
    ) -> impl Future<Output = Result<WorkspaceSaveResponse, ApiError>> + Send {
        ApiClient::save_routing_rules(self, workspace_id, rules)
    }

    fn persona_options(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<PersonaOptionsResponse, ApiError>> + Send {
        ApiClient::persona_options(self, workspace_id)
    }

    fn voice_studio(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<VoiceStudioResponse, ApiError>> + Send {
        ApiClient::voice_studio(self, workspace_id)
    }

    fn save_persona(
        &self,
        workspace_id: &str,
        patch: &PersonaPatch,
    ) -> impl Future<Output = Result<WorkspaceSaveResponse, ApiError>> + Send {
        ApiClient::save_persona(self, workspace_id, patch)
    }

    fn persona_preview_token(
        &self,
        workspace_id: &str,
        form: &PersonaPreviewForm,
    ) -> impl Future<Output = Result<PersonaPreviewTokenResponse, ApiError>> + Send {
        ApiClient::persona_preview_token(self, workspace_id, form)
    }

    fn knowledge_documents(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<KnowledgeListResponse, ApiError>> + Send {
        ApiClient::knowledge_documents(self, workspace_id)
    }

    fn add_knowledge_document(
        &self,
        workspace_id: &str,
        draft: &KnowledgeDocumentDraft,
    ) -> impl Future<Output = Result<KnowledgeCreateResponse, ApiError>> + Send {
        ApiClient::add_knowledge_document(self, workspace_id, draft)
    }

    fn delete_knowledge_document(
        &self,
        workspace_id: &str,
        document_id: &str,
    ) -> impl Future<Output = Result<KnowledgeDeleteResponse, ApiError>> + Send {
        ApiClient::delete_knowledge_document(self, workspace_id, document_id)
    }

    fn knowledge_mode(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<KnowledgeModeResponse, ApiError>> + Send {
        ApiClient::knowledge_mode(self, workspace_id)
    }

    fn set_knowledge_mode(
        &self,
        workspace_id: &str,
        mode: KnowledgeMode,
    ) -> impl Future<Output = Result<KnowledgeModeResponse, ApiError>> + Send {
        ApiClient::set_knowledge_mode(self, workspace_id, mode)
    }

    fn messaging(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<MessagingResponse, ApiError>> + Send {
        ApiClient::messaging(self, workspace_id)
    }

    fn save_messaging_account(
        &self,
        workspace_id: &str,
        save: &MessagingAccountSave,
    ) -> impl Future<Output = Result<MessagingAccountSaveResponse, ApiError>> + Send {
        ApiClient::save_messaging_account(self, workspace_id, save)
    }

    fn set_default_messaging_account(
        &self,
        workspace_id: &str,
        change: &MessagingSetDefault,
    ) -> impl Future<Output = Result<MessagingDefaultResponse, ApiError>> + Send {
        ApiClient::set_default_messaging_account(self, workspace_id, change)
    }

    fn set_messaging_channel_default(
        &self,
        workspace_id: &str,
        change: &MessagingSetChannelDefault,
    ) -> impl Future<Output = Result<MessagingChannelDefaultResponse, ApiError>> + Send {
        ApiClient::set_messaging_channel_default(self, workspace_id, change)
    }

    fn delete_messaging_account(
        &self,
        workspace_id: &str,
        delete: &MessagingDelete,
    ) -> impl Future<Output = Result<MessagingDefaultResponse, ApiError>> + Send {
        ApiClient::delete_messaging_account(self, workspace_id, delete)
    }

    fn save_creator_cell_number(
        &self,
        workspace_id: &str,
        change: &MessagingCreatorCell,
    ) -> impl Future<Output = Result<MessagingMetaResponse, ApiError>> + Send {
        ApiClient::save_creator_cell_number(self, workspace_id, change)
    }

    fn test_messaging_credentials(
        &self,
        workspace_id: &str,
        credentials: &MessagingCredentials,
    ) -> impl Future<Output = Result<MessagingTestResponse, ApiError>> + Send {
        ApiClient::test_messaging_credentials(self, workspace_id, credentials)
    }

    fn call_handling(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<CallHandlingResponse, ApiError>> + Send {
        ApiClient::call_handling(self, workspace_id)
    }

    fn save_call_handling(
        &self,
        workspace_id: &str,
        patch: &CallHandlingPatch,
    ) -> impl Future<Output = Result<CallHandlingResponse, ApiError>> + Send {
        ApiClient::save_call_handling(self, workspace_id, patch)
    }

    fn availability(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<AvailabilityResponse, ApiError>> + Send {
        ApiClient::availability(self, workspace_id)
    }

    fn set_availability(
        &self,
        workspace_id: &str,
        available_for_calls: bool,
    ) -> impl Future<Output = Result<AvailabilityResponse, ApiError>> + Send {
        ApiClient::set_availability(self, workspace_id, available_for_calls)
    }

    fn members(
        &self,
        workspace_id: &str,
    ) -> impl Future<Output = Result<MemberListResponse, ApiError>> + Send {
        ApiClient::members(self, workspace_id)
    }

    fn add_member(
        &self,
        workspace_id: &str,
        email: &str,
        role: MemberRole,
    ) -> impl Future<Output = Result<MemberResponse, ApiError>> + Send {
        ApiClient::add_member(self, workspace_id, email, role)
    }

    fn change_member_role(
        &self,
        workspace_id: &str,
        email: &str,
        role: MemberRole,
    ) -> impl Future<Output = Result<MemberResponse, ApiError>> + Send {
        ApiClient::change_member_role(self, workspace_id, email, role)
    }

    fn remove_member(
        &self,
        workspace_id: &str,
        email: &str,
    ) -> impl Future<Output = Result<MemberRemovalResponse, ApiError>> + Send {
        ApiClient::remove_member(self, workspace_id, email)
    }

    fn rename_workspace(
        &self,
        workspace_id: &str,
        name: &str,
    ) -> impl Future<Output = Result<RenameResponse, ApiError>> + Send {
        ApiClient::rename_workspace(self, workspace_id, name)
    }

    fn dial(
        &self,
        workspace_id: &str,
        to: &str,
    ) -> impl Future<Output = Result<DialResponse, ApiError>> + Send {
        ApiClient::dial(self, workspace_id, to)
    }

    fn answer_call(
        &self,
        workspace_id: &str,
        call_id: &str,
    ) -> impl Future<Output = Result<CallAnswerResponse, ApiError>> + Send {
        ApiClient::answer_call(self, workspace_id, call_id)
    }

    fn hang_up_call(
        &self,
        workspace_id: &str,
        call_id: &str,
    ) -> impl Future<Output = Result<CallHangUpResponse, ApiError>> + Send {
        ApiClient::hang_up_call(self, workspace_id, call_id)
    }

    fn decline_call(
        &self,
        workspace_id: &str,
        call_id: &str,
    ) -> impl Future<Output = Result<CallDeclineResponse, ApiError>> + Send {
        ApiClient::decline_call(self, workspace_id, call_id)
    }
}

impl<S: TokenSource + 'static> PresenceApi for ApiClient<S> {
    fn register_presence(
        &self,
        registration: &PresenceRegistration,
    ) -> impl Future<Output = Result<PushRegistrationResponse, ApiError>> + Send {
        ApiClient::register_presence(self, registration)
    }

    fn unregister_presence(
        &self,
        kind: Option<&'static str>,
    ) -> impl Future<Output = Result<PushRegistrationResponse, ApiError>> + Send {
        ApiClient::unregister_presence(self, kind)
    }
}

/// [`LiveUpdates`] over the telemetry hub.
///
/// The app builds one with [`new`](Self::new), hands it to the runner, and
/// forwards every update from the receiver it came with to the model as
/// [`Event::Live`](crate::Event::Live). The hub is behind a lock because
/// changing the watched set waits for the sockets it closes, and the runner may
/// run two changes at once; the lock and the revision together make the last set
/// the model asked for the one that stays, whatever order the two ran in.
pub struct LiveHub<M> {
    state: tokio::sync::Mutex<Watched<M>>,
}

struct Watched<M> {
    hub: TelemetryHub<M>,
    applied: Option<Ticket>,
    transcript_applied: Option<Ticket>,
    transcript: Option<TranscriptWatch>,
}

impl<M: TokenMinter> LiveHub<M> {
    /// A hub minting credentials through `minter` (the API client), connecting
    /// as `config` says, and the receiver its updates arrive on. The receiver
    /// must be read for as long as the hub lives; dropping it ends every socket.
    pub fn new(minter: Arc<M>, config: LiveConfig) -> (Self, UnboundedReceiver<WorkspaceUpdate>) {
        let (hub, updates) = TelemetryHub::new(minter, config);
        let state = tokio::sync::Mutex::new(Watched {
            hub,
            applied: None,
            transcript_applied: None,
            transcript: None,
        });
        (Self { state }, updates)
    }
}

impl<M: TokenMinter> LiveHub<M> {
    /// The calls whose live transcript the sockets are asked for, as
    /// (workspace, call) pairs, in order.
    pub async fn transcripts(&self) -> Vec<(String, String)> {
        let watched = self.state.lock().await;
        watched
            .hub
            .transcripts()
            .map(|(workspace_id, call_id)| (workspace_id.to_owned(), call_id.to_owned()))
            .collect()
    }
}

impl<M: TokenMinter> LiveUpdates for LiveHub<M> {
    async fn watch(&self, revision: Ticket, workspace_ids: Vec<String>) {
        let mut watched = self.state.lock().await;
        if watched.applied.is_some_and(|applied| applied >= revision) {
            return;
        }
        watched.applied = Some(revision);
        watched.hub.set_watched(workspace_ids).await;
    }

    async fn watch_transcript(&self, revision: Ticket, transcript: Option<TranscriptWatch>) {
        let mut watched = self.state.lock().await;
        if watched
            .transcript_applied
            .is_some_and(|applied| applied >= revision)
        {
            return;
        }
        watched.transcript_applied = Some(revision);
        let previous = std::mem::replace(&mut watched.transcript, transcript.clone());
        let hub = &mut watched.hub;
        match (previous, transcript) {
            (Some(was), Some(now))
                if was.workspace_id == now.workspace_id && was.call_id == now.call_id =>
            {
                if now.resubscribes > was.resubscribes {
                    hub.resubscribe_transcript(&now.workspace_id, &now.call_id);
                }
            }
            (was, now) => {
                if let Some(was) = was {
                    hub.unsubscribe_transcript(&was.workspace_id, &was.call_id);
                }
                if let Some(now) = now {
                    hub.subscribe_transcript(&now.workspace_id, &now.call_id);
                }
            }
        }
    }
}

/// Trades an authorization code for the first token pair.
/// [`NativeAuthApi`] is the implementation; the trait is the seam
/// [`NativeAuth`] is tested through.
pub trait CodeExchange: Send + Sync {
    /// Exchanges `grant` for tokens, as the installation `device_id`, named
    /// `device_name` in the account's devices list.
    fn exchange_code(
        &self,
        grant: &AuthorizationGrant,
        device_id: &str,
        device_name: Option<&str>,
    ) -> impl Future<Output = ExchangeOutcome> + Send;
}

impl CodeExchange for NativeAuthApi {
    fn exchange_code(
        &self,
        grant: &AuthorizationGrant,
        device_id: &str,
        device_name: Option<&str>,
    ) -> impl Future<Output = ExchangeOutcome> + Send {
        NativeAuthApi::exchange_code(self, grant, device_id, device_name)
    }
}

/// [`Auth`] over the sign-in crate: the browser leg ([`LoginFlow`]), the code
/// exchange, the refresh coordinator that holds the session, and sign-out.
///
/// Build the coordinator once for the app and hand the same one (it is cheap to
/// clone and clones share everything) to the API client as its token source and
/// to this. Two coordinators over one store would be two refresh locks, which
/// is no lock at all. The same goes for the presence: hand this the one the
/// runner has, so a sign-out's unregistration is ordered after every change
/// the runner sent.
pub struct NativeAuth<S, A, R, X, P> {
    flow: Mutex<LoginFlow>,
    exchange: X,
    coordinator: TokenRefreshCoordinator<S, A>,
    sign_out: SignOut<S, A, R>,
    presence: P,
    device_id: String,
    device_name: Option<String>,
}

impl<S, A, R, X, P> NativeAuth<S, A, R, X, P>
where
    S: SessionStore,
    A: RefreshApi,
    R: RevokeApi,
    X: CodeExchange,
    P: Presence,
{
    /// Sign-in against the service `config` points at, exchanging codes through
    /// `exchange`, keeping the session in `coordinator`, revoking it through
    /// `revoke` and unregistering this desktop's presence through `presence`
    /// first, as the installation `device_id` named `device_name`.
    pub fn new(
        config: &ApiConfig,
        exchange: X,
        coordinator: TokenRefreshCoordinator<S, A>,
        revoke: R,
        presence: P,
        device_id: impl Into<String>,
        device_name: Option<String>,
    ) -> Self {
        Self {
            flow: Mutex::new(LoginFlow::new(config)),
            exchange,
            sign_out: SignOut::new(coordinator.clone(), revoke),
            coordinator,
            presence,
            device_id: device_id.into(),
            device_name,
        }
    }

    // A panic while the lock was held cannot leave the flow half-changed (every
    // method on it replaces or takes its one field), so a poisoned lock is still
    // safe to use.
    fn flow(&self) -> MutexGuard<'_, LoginFlow> {
        self.flow.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The browser's answer checked against the attempt. A link that is not a
    /// URL at all answers nothing, and leaves the attempt waiting, as any link
    /// that is not this attempt's does.
    fn grant(&self, callback: &str) -> Result<AuthorizationGrant, LoginError> {
        let url = Url::parse(callback).map_err(|_| LoginError::NotOurRedirect)?;
        self.flow().complete(&url)
    }
}

impl<S, A, R, X, P> Auth for NativeAuth<S, A, R, X, P>
where
    S: SessionStore,
    A: RefreshApi,
    R: RevokeApi,
    X: CodeExchange,
    P: Presence,
{
    async fn restore(&self) -> Result<AccessClaims, RestoreError> {
        let token = self
            .coordinator
            .access_token()
            .await
            .map_err(RestoreError::Token)?;
        AccessClaims::read(&token).map_err(|_| RestoreError::UnreadableToken)
    }

    fn begin_sign_in(&self) -> String {
        self.flow().authorize_url().into()
    }

    fn cancel_sign_in(&self) {
        self.flow().cancel();
    }

    async fn complete_sign_in(&self, callback: &str) -> Result<SignedInSession, SignInError> {
        let grant = self.grant(callback).map_err(SignInError::Callback)?;
        let outcome = self
            .exchange
            .exchange_code(&grant, &self.device_id, self.device_name.as_deref())
            .await;
        let tokens = match outcome {
            ExchangeOutcome::Success(tokens) => tokens,
            ExchangeOutcome::Rejected => return Err(exchange(ExchangeFailure::Rejected)),
            ExchangeOutcome::RateLimited => return Err(exchange(ExchangeFailure::RateLimited)),
            ExchangeOutcome::TransportFailure => {
                return Err(exchange(ExchangeFailure::Unreachable));
            }
        };
        // Read before the session is kept: a session the app cannot tell the
        // owner of is not adopted.
        let claims =
            AccessClaims::read(&tokens.access_token).map_err(|_| SignInError::UnreadableToken)?;
        let persistence = self.coordinator.adopt(tokens, self.device_id.clone()).await;
        Ok(SignedInSession {
            claims,
            persistence,
        })
    }

    async fn sign_out(&self, revision: Ticket) -> SignOutReport {
        // The presence goes first, while the access token still works. The
        // live sockets are the model's to close, and it closes them as it
        // signs out.
        let presence = PresenceSignOut {
            presence: &self.presence,
            revision,
        };
        self.sign_out.sign_out(&presence).await
    }

    async fn drain_revoke_outbox(&self) -> DrainReport {
        self.sign_out.drain_revoke_outbox().await
    }

    async fn save_session(&self) {
        let _ = self.coordinator.save_unsaved().await;
    }
}

fn exchange(failure: ExchangeFailure) -> SignInError {
    SignInError::Exchange(failure)
}
