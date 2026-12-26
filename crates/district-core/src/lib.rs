// SPDX-FileCopyrightText: Distronode Corporation
//
// SPDX-License-Identifier: Apache-2.0

//! Application state for the District AI desktop apps (for Linux and for
//! Windows), with no user interface toolkit in it and no IO of its own.
//!
//! # Shape
//!
//! The app is a loop of three parts, and only the last one touches the outside
//! world:
//!
//! 1. [`Model`] holds all of the state: the [`SessionState`], and while someone
//!    is signed in, the workspace list, the [`Route`] showing and each screen's
//!    state. [`Model::update`] takes an [`Event`] and returns the [`Effect`]s to
//!    run next. Effects are plain data, such as "load the overview of this
//!    workspace" or "open this page in the browser".
//! 2. The app (GTK on Linux, WinUI on Windows) renders the model and forwards
//!    what the user does as events. It decides nothing.
//! 3. [`EffectRunner`] runs each effect against ten traits ([`DistrictApi`],
//!    [`Auth`], [`Settings`], [`UrlOpener`], [`Clock`], [`LiveUpdates`],
//!    [`Notifier`], [`Presence`], [`CallEngine`], [`RingSurface`]) and turns its
//!    result into an event for the model.
//!
//! Two inputs are not the result of an effect. Live updates: the app reads the
//! receiver [`LiveHub::new`] hands it and forwards each update to the model as
//! [`Event::Live`]; the model decides which workspaces are watched
//! ([`Effect::WatchLive`]) and what each update reads again. And the call
//! engine's reports, which the app forwards as [`Event::Media`], each naming
//! the session it is about.
//!
//! Tests drive the model with events directly, and the runner with fakes and a
//! paused clock, so every decision here is checked without a display, a network
//! or a keyring.
//!
//! # What is here
//!
//! - The session ([`SessionState`]): resuming one at start-up, signing in
//!   through the browser, signing out, and the words for each way a session can
//!   end.
//! - [`Route`] and [`Tab`]: the screens, mirroring the top-level destinations of
//!   the District AI Android app.
//! - [`Capabilities`]: what the member's role lets the app offer. The service
//!   enforces every rule on every request; this only decides what is shown.
//! - The screens of the first milestone: the overview with its finish-setup
//!   card ([`OverviewScreen`]), the workspace switcher ([`WorkspacesState`]),
//!   the account screen ([`AccountView`]) and the devices list
//!   ([`DevicesScreen`]), and the account's own security: two-step
//!   verification ([`TwoStepScreen`]) and deleting the account
//!   ([`DeleteAccountScreen`]), each behind a fresh re-authentication
//!   ([`ReauthStep`]).
//! - The screens of the second: the inbox with its search and badges
//!   ([`InboxScreen`]) and the form that starts a conversation
//!   ([`ComposeScreen`]), a thread with its composer, its reply channels, its
//!   owner and the WhatsApp templates a closed window offers ([`ThreadScreen`]), the call
//!   log and a call ([`CallLog`], [`CallDetailScreen`]), contacts, one contact
//!   and the blocked callers ([`ContactsScreen`], [`ContactDetailScreen`],
//!   [`BlockedScreen`]), and live updates with the notification for a new
//!   message ([`LiveState`], [`Notification`]).
//! - The screens of the third: District HQ with its confirmation in front of
//!   every change ([`HqScreen`]), analytics and usage with their charts'
//!   arithmetic ([`AnalyticsScreen`]), phone numbers with the numbers held
//!   managed short of buying one, which stays on the web ([`MarketplaceScreen`],
//!   [`NumberAdmin`]), billing, read only ([`BillingScreen`]), workflows and the campaign's
//!   switch ([`WorkflowsScreen`]), booking pages with the hand-off to the web
//!   ([`SchedulingScreen`], [`OneTimeUrl`]) and their administration, every
//!   section native ([`scheduling_admin`]), the help desk ([`DeskScreen`],
//!   [`DeskTicketScreen`], [`DeskSettingsView`]), support requests
//!   ([`SupportScreen`], [`SupportRequestScreen`]), reporting AI-generated
//!   content from any screen through them ([`ReportTarget`], [`ReportStatus`])
//!   and the rooms lobby with its meeting records ([`RoomsScreen`]).
//! - Buying in the app, for an app built with
//!   [`CoreConfig::in_app_purchases`] (District AI for Windows): choosing a
//!   plan and managing billing on the service's own pages inside the app
//!   window, each signed in afresh through a hand-off, with a confirmation that
//!   names Stripe and a per-device setting ([`PurchaseState`],
//!   [`PurchaseSetting`], [`BillingDestination`], [`EmbeddedView`]).
//! - The screens of the fourth: the workspace settings hub ([`settings_rows`]),
//!   District Studio's group first ([`SettingsGroup`]), and its sections, each read when it opens and saved only from what it read:
//!   the persona with its audition ([`PersonaSection`]), Voice Studio, the
//!   receptionist's voice engine as recipes and a signal chain
//!   ([`VoiceStudioSection`], whose rules are in [`studio`]), the capabilities
//!   ([`ToolsSection`]), the transfer directory ([`DirectorySection`]), the
//!   routing rules ([`RoutingRulesSection`]), call handling and availability
//!   ([`CallHandlingSection`]), the knowledge base ([`KnowledgeSection`]), the
//!   carrier accounts ([`MessagingSection`]) and the members and the
//!   workspace's name ([`MembersSection`]).
//! - Calls on the desktop: the dialler ([`DialerScreen`]), a call rung here
//!   and its answer ([`RingController`]), the call itself, placed or answered
//!   ([`ActiveCall`]), meeting rooms and persona auditions joined through the
//!   engine, and the one media session all of them share ([`MediaSession`],
//!   through [`CallEngine`]); supervising a live AI call from its call screen,
//!   by listening in, a note to the receptionist and a takeover by voice
//!   ([`Supervision`], [`SuperviseControls`]); and this desktop's presence,
//!   which is what lets a call ring it ([`PresenceState`],
//!   [`DesktopPresence`]).
//! - [`FailureText`]: the words for every failure, in one place.
//! - [`palette`]: the brand's accent and semantic colours, light and dark, for
//!   the app's stylesheet.
//! - [`Palette`]: one theme's brand colours.
//! - [`NativeAuth`], [`LiveHub`], [`DesktopPresence`] and the [`DistrictApi`]
//!   implementation for [`ApiClient`](district_api::ApiClient): the real
//!   sign-in, live updates, presence and API behind the runner's traits.
//!
//! The app implements the other traits: [`Settings`] over its settings store,
//! [`UrlOpener`] over the desktop's way of opening a link, [`Notifier`] over
//! its notifications, [`RingSurface`] over its ringtone and window,
//! [`CallEngine`] over the media library (in `district-call`), and [`Clock`],
//! for which [`TokioClock`] will do.
//!
//! Every sentence and label a screen shows comes from [`l10n`]'s catalog, in the
//! language the app chose ([`CoreConfig::locale`]). The public string constants
//! (`FAILED_TITLE` and the rest) keep their English, from the same catalog;
//! [`l10n::strings`] has each in the chosen language, under the constant's key.
//!
//! No user-facing string in this crate contains an em dash or an en dash.

#![forbid(unsafe_code)]

mod account;
mod account_security;
mod adapters;
mod analytics;
mod billing;
mod call;
mod calls;
mod compose;
mod contacts;
mod desk;
mod desk_retry;
mod devices;
mod dialer;
mod failure;
mod hq;
mod hq_voice;
mod inbox;
mod live;
mod live_calls;
mod marketplace;
mod media;
mod model;
mod number_admin;
mod number_holds;
mod number_registration;
mod overview;
mod paging;
pub mod palette;
mod presence;
mod purchase;
mod report;
mod ringing;
mod role;
mod rooms;
mod route;
mod runner;
mod scheduling;
pub mod scheduling_admin;
mod session;
mod settings;
pub mod setup;
mod signed_in;
pub mod studio;
mod supervise;
mod support;
mod text;
mod thread;
mod transcript;
mod workflows;
mod workspaces;

pub use account::{ACCOUNT_DELETION_PATH, AccountView};
pub use account_security::{
    DeleteAccountEvent, DeleteAccountScreen, DeleteAccountStep, DeleteFailure, ReauthProof,
    ReauthStep, RecoveryCodes, TwoStepChange, TwoStepEvent, TwoStepNotice, TwoStepScreen,
    TwoStepSecret, TwoStepStep,
};
pub use adapters::{CodeExchange, LiveHub, NativeAuth};
pub use analytics::{
    AnalyticsCard, AnalyticsEvent, AnalyticsReport, AnalyticsScreen, ChartBar, HistoryCard,
    HistoryRow, NOT_RECORDED, SentimentShare, USAGE_HISTORY_MONTHS, UsageCard, UsageLine,
    VolumeChange, format_amount, format_duration, fractions, history_rows, metered_fractions,
    month_label, parse_hex_color, shares, sum_metered, usage_lines,
};
pub use billing::{
    AccountSection, BILLING_WEB_PATH, BillingEvent, BillingScreen, PlanCard, PlanStatus, Renewal,
    format_cents, format_money, invoice_amount, invoice_price, meter_fraction, minutes_used,
    overage_note, plan_name, subscription_price,
};
pub use call::{ActiveCall, CALL_TICK, CallDirection, CallEnd, CallEvent, CallPhase};
pub use calls::{
    CALL_PAGE_SIZE, CallDetailScreen, CallLog, CallRows, CallView, CallsEvent, TranscriptView,
    call_duration_label, call_from, caller_label,
};
pub use compose::{
    COMPOSE_CONTACT_WINDOW, ComposeContacts, ComposeEvent, ComposeRecipient, ComposeScreen,
};
pub use contacts::{
    BlockedList, BlockedScreen, CONTACT_PAGE_SIZE, ContactAction, ContactConfirmation,
    ContactControls, ContactDetailScreen, ContactDetails, ContactForm, ContactList, ContactRows,
    ContactView, ContactWrite, ContactWritten, ContactsEvent, ContactsScreen, CreateContact,
    RESEARCH_POLL_INTERVAL, UNNAMED_CONTACT, blocked_label, contact_label,
};
pub use desk::{
    DESK_MESSAGE_MAX, DESK_SUBJECT_MAX, DESK_SUBJECT_MIN, DeskCompose, DeskEvent, DeskQueue,
    DeskScreen, DeskSettingsForm, DeskSettingsView, DeskSubmitted, DeskTicketControls,
    DeskTicketForm, DeskTicketScreen, DeskTicketView, DeskTickets, desk_author_label, desk_status,
    desk_status_label,
};
pub use devices::{Confirmation, DeviceRow, DevicesEvent, DevicesList, DevicesScreen};
pub use dialer::{
    COUNTRIES, DeleteDirection, DialCountry, DialReading, DialStatus, DialerEvent, DialerScreen,
    MAX_DIAL_DIGITS, MIN_DIAL_DIGITS, calling_code, caret_after_entry_chars, clean_dial_input,
    country_name, edit_dial_input, entry_chars_before, entry_for_pick, flag, format_call_duration,
    format_dial_entry, format_phone_number, home_country, national_example, read_dial_entry,
    search_countries, sorted_countries, suggested_countries,
};
pub use district_auth::ReauthProvider;
/// The words the core writes and their formats, in English and Canadian French.
pub use district_l10n as l10n;
pub use district_l10n::Locale;
pub use failure::FailureText;
pub use hq::{
    HqAuthor, HqControls, HqEvent, HqMessage, HqNote, HqPhase, HqScreen, HqText, is_web_link,
};
pub use hq_voice::{
    HQ_VOICE_RELEASE_TIMEOUT, HqCardState, HqVoice, HqVoiceCard, HqVoiceControls, HqVoiceEnd,
    HqVoicePhase, HqVoiceSessionId,
};
pub use inbox::{
    ConversationList, Conversations, InboxEvent, InboxScreen, SEARCH_DEBOUNCE, SearchState,
};
pub use live::{
    LiveState, LiveStatus, Notification, NotificationAction, NotificationTarget, Urgency,
};
pub use marketplace::{
    MARKETPLACE_WEB_PATH, MarketplaceEvent, MarketplaceScreen, MarketplaceTab,
    NUMBER_SEARCH_DEBOUNCE, NumberSearchForm, NumberSearchState, OwnedNumbers, OwnedNumbersList,
    price_label,
};
pub use media::{
    CallEngine, DisconnectReason, EMPTY_ROOM_GRACE, MediaConnection, MediaCredential, MediaEvent,
    MediaOwner, MediaSession, MediaUpdate, MicrophoneState, Participant, Speaker, SpeechSegment,
    TrackKind,
};
pub use model::{CoreConfig, Effect, Event, Model, RESTORE_RETRY_FIRST, RESTORE_RETRY_MAX, Ticket};
pub use number_admin::{
    A2pForm, CarrierStatus, NumberAdmin, NumberAdminEvent, NumberAnswer, NumberCall,
    NumberConfirmation, NumberWrite, SipTrunkForm, SipTrunks, TollFreeForm, VerifyService,
    carrier_balance, carrier_number_count, carrier_state, number_actions_note, number_row_note,
    numbers_scope_note, sip_trunk_meta, verify_state,
};
pub use number_holds::NumberHolds;
pub use number_registration::{
    NumberRegistrations, RegistrationEvent, RegistrationForm, RegistrationList, RegistrationWrite,
    RequirementsState, document_state, end_user_type_label, number_type_label, registration_status,
    registration_title, requirement_fields, requirement_kind,
};
pub use overview::{
    FINISH_SETUP_ACTION, FINISH_SETUP_BODY, FINISH_SETUP_TITLE, OverviewContent, OverviewScreen,
    SETUP_WEB_PATH,
};
pub use paging::Paging;
pub use palette::Palette;
pub use presence::{
    DesktopPresence, PRESENCE_HEARTBEAT, PRESENCE_RETRY, Presence, PresenceApi, PresenceState,
    PresenceStatus,
};
pub use purchase::{
    BillingDestination, CHECKOUT_PATH, EmbeddedView, PlanChoice, PlanTerm, PlanTier, PromoCode,
    PurchaseSetting, PurchaseState, PurchaseSurface, WORKSPACE_SETUP_WAITS,
};
pub use report::{
    REPORT_NOTE_LIMIT, ReportDialog, ReportStatus, ReportTarget, report_message, report_subject,
};
pub use ringing::{IncomingRing, RING_DEADLINE, RingController, RingEnd, RingEvent, RingPhase};
pub use role::{Capabilities, WorkspaceRole};
pub use rooms::{MeetingList, MeetingRecord, RoomJoin, RoomsEvent, RoomsScreen, is_in_progress};
pub use route::{Route, Tab, WorkspaceSection};
pub use runner::{
    Auth, Clock, DistrictApi, EffectRunner, LiveUpdates, Notifier, RingSurface, SavedReadsStep,
    Settings, TokioClock, UrlOpener,
};
pub use scheduling::{
    HAND_OFF_CALLBACK_WAIT, HandOffLeg, OneTimeUrl, SCHEDULING_WEB_PATH, SchedulingEvent,
    SchedulingPresentation, SchedulingScreen, SchedulingStatus,
};
pub use scheduling_admin::{SchedulingAdmin, SchedulingAdminEvent, SchedulingSection};
pub use session::{
    ExchangeFailure, Identity, Notice, RestoreError, Restoring, ServiceSignOut, SessionEnd,
    SessionState, SignInError, SignInPhase, SignOutOutcome, SignOutScope, SignedInSession,
    SignedOut, SignedOutWhy, SigningIn, SigningOut,
};
pub use settings::{
    AvailabilityView, CAPABILITY_CATALOG, CallHandlingEvent, CallHandlingSection, CallHandlingView,
    CapabilityRow, ConfigLoad, CredentialField, CredentialTest, DISTRICT_STUDIO, DirectoryConfirm,
    DirectoryEvent, DirectoryField, DirectorySection, KnowledgeConfirm, KnowledgeDocuments,
    KnowledgeEvent, KnowledgeModeView, KnowledgeSection, KnowledgeWrite, MESSAGING_CHANNELS,
    MemberList, MemberWrite, MembersAction, MembersEvent, MembersSection, MessagingAccounts,
    MessagingAction, MessagingDeleteConfirm, MessagingEvent, MessagingForm, MessagingFormEdit,
    MessagingSection, MessagingWrite, PREVIEW_COOLDOWN, PersonaEngineEdit, PersonaEngineValues,
    PersonaEvent, PersonaOptionsLoad, PersonaPreview, PersonaRefit, PersonaSection, PersonaText,
    RoutingRulesConfirm, RoutingRulesEvent, RoutingRulesSection, SCHEDULING_TOOLS,
    SETTINGS_MORE_ON_WEB, SETTINGS_VIEWER_NOTE, SaveState, SecretText, SettingsGroup, SettingsRow,
    StudioEdit, StudioSaveState, ToolsEvent, ToolsSection, VoiceStudioEvent, VoiceStudioLoad,
    VoiceStudioSection, availability_reason_text, call_handling_mode, call_handling_mode_body,
    call_handling_mode_label, capability_label, channel_label, credential_source_label,
    default_allowed_tools, is_member_email, knowledge_mode_body, knowledge_mode_label,
    member_role_label, provider_label, settings_note, settings_rows,
};
pub use setup::{
    BusinessDraft, BusinessEvent, BusinessNotice, BusinessStep, CallersEvent, CallersStep,
    GoLiveEvent, GoLiveStep, GoLiveSummary, ReceptionistEvent, ReceptionistStep, SetupCallsEvent,
    SetupCallsStep, SetupEvent, SetupHandOff, SetupLanguage, SetupPhase, SetupRefusal, SetupWizard,
    StepPhase, TestCallStatus,
};
pub use signed_in::SignedIn;
pub use supervise::{
    SUPERVISE_LINES, SuperviseControls, SuperviseEnd, SuperviseEvent, SupervisePhase, Supervision,
    Whisper,
};
pub use support::{
    SUPPORT_LIST_CAP, SUPPORT_MESSAGE_MAX, SUPPORT_SUBJECT_MAX, SUPPORT_SUBJECT_MIN,
    SupportCompose, SupportEvent, SupportForm, SupportList, SupportRequestScreen,
    SupportRequestView, SupportRequests, SupportScreen, support_request_key,
};
pub use thread::{
    ATTACHMENT_TYPES, AssigneeList, Composer, DRAFT_SAVE_DEBOUNCE, MAX_ATTACHMENT_BYTES,
    MAX_ATTACHMENTS, MetaComposer, MetaWindowState, PickedAttachment, SendableTemplate,
    TemplateList, ThreadAssignment, ThreadControls, ThreadEvent, ThreadEvents, ThreadHistory,
    ThreadScreen, WhatsAppComposer, WhatsAppWindowState, reply_channel_label,
};
pub use transcript::{
    FINAL_FETCH_ATTEMPTS, FinalTranscript, GAP_HEAL, LiveTranscript, LiveTranscriptPhase,
    NOT_LIVE_RETRY, RATE_LIMIT_FALLBACK, TranscriptWatch, final_fetch_delay,
};
pub use workflows::{
    CampaignCard, CampaignConfirm, RUNS_PAGE_SIZE, RunHistory, Tone, WorkflowControls,
    WorkflowList, WorkflowsEvent, WorkflowsScreen, trigger_label,
};
pub use workspaces::{Workspaces, WorkspacesState};
