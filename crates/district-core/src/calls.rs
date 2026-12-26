// SPDX-FileCopyrightText: Distronode Corporation
//
// SPDX-License-Identifier: Apache-2.0

//! The call log, and one call with its transcript.
//!
//! The log is read a page at a time, newest first, by offset. The service
//! answers a bare list with no total, so the end of the log is a page shorter
//! than asked for. Offsets move while calls come in (a new call pushes every
//! older one down a place), so a row can arrive on two pages: every merge is by
//! call id, and the next offset moves by the rows the service sent, not by the
//! rows kept, or the same rows would be asked for again and again.

use std::collections::BTreeSet;

use district_api::ApiError;
use district_l10n::{Locale, format, placeholder_label};
use district_model::{CallDetailResponse, CallSummary, CallTranscriptResponse};

use crate::dialer::format_phone_number;
use crate::failure::FailureText;
use crate::live_calls::is_over;
use crate::model::{Effect, Slot, Ticket, Tickets};
use crate::paging::Paging;
use crate::signed_in::{Next, SignedIn, stay};
use crate::supervise::Supervision;
use crate::text::l;

/// How many calls one page of the log asks for.
pub const CALL_PAGE_SIZE: u32 = 25;

/// The call log.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum CallLog {
    /// Never read: the log has not been opened in this workspace.
    #[default]
    NotLoaded,
    /// Being read for the first time.
    Loading,
    /// Read. May be empty, which means no calls, because a failure is never
    /// shown this way.
    Ready(CallRows),
    /// The first read failed.
    Failed(FailureText),
}

impl CallLog {
    /// The heading for an empty log.
    pub const EMPTY_TITLE: &'static str = district_l10n::english::CALLS_EMPTY_TITLE;
    /// The body for an empty log.
    pub const EMPTY_BODY: &'static str = district_l10n::english::CALLS_EMPTY_BODY;
    /// The heading for a failed read.
    pub const FAILED_TITLE: &'static str = district_l10n::english::CALLS_FAILED_TITLE;

    /// Puts the fresh copies in `page` in place of the calls held, if any are.
    /// A call held as over stays so: the page was asked for before it ended.
    pub(crate) fn take_fresh(&mut self, page: &[CallSummary]) {
        let Self::Ready(rows) = self else { return };
        for held in &mut rows.calls {
            let fresh = page.iter().find(|fresh| fresh.id == held.id);
            if let Some(fresh) =
                fresh.filter(|fresh| is_over(&fresh.status) || !is_over(&held.status))
            {
                held.clone_from(fresh);
            }
        }
    }
}

/// The calls read so far.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallRows {
    /// The calls, newest first.
    pub calls: Vec<CallSummary>,
    /// The next page, and the newest page read again. The end is a page
    /// shorter than asked for, so there is nothing older.
    pub paging: Paging,
}

impl CallRows {
    fn first(page: Vec<CallSummary>) -> Self {
        let received = page.len();
        Self {
            calls: unique(page),
            paging: Paging {
                end_reached: short(received),
                next_offset: received as u32,
                ..Paging::default()
            },
        }
    }
}

/// What the service stores as a call's number when the call came without one,
/// in lower case: the words a carrier sends for a withheld number, and the
/// service's own two. The same list as the service's own check for a withheld
/// number; keep them equal.
const NO_NUMBER: [&str; 9] = [
    "anonymous",
    "restricted",
    "unknown",
    "private",
    "unavailable",
    "withheld",
    "blocked",
    "inbound sip caller",
    "outbound campaign caller",
];

/// Whether `value`, a call's own `from`, is no number.
fn is_withheld(value: &str) -> bool {
    let value = value.trim();
    value.is_empty()
        || NO_NUMBER
            .iter()
            .any(|word| value.eq_ignore_ascii_case(word))
}

/// The number a call came from, or `None` when it came without one. On a call
/// that was placed it is the workspace's own.
pub fn call_from(call: &CallSummary) -> Option<&str> {
    call.from.as_deref().filter(|from| !is_withheld(from))
}

/// Who a call is with, as its title: the name, the number written for reading,
/// or "Unknown" for a caller without either. The service's stand-in for a
/// missing number is told from a contact of that name by the call's own `from`.
pub fn caller_label(call: &CallSummary) -> String {
    let number = call.number.as_str();
    let nobody = call.from.as_deref() == Some(number) && is_withheld(number);
    placeholder_label(if nobody { "Unknown" } else { number }, l())
        .map_or_else(|| format_phone_number(number), str::to_owned)
}

/// A call row's length. English is the service's own `duration` text
/// (`1m 5s`), as it has always been shown. French is written from the seconds
/// (`durationRaw`, or the seconds the service's text names when it sent none)
/// the way the service's portal reads them: `1 min 5 s`, `60 min`, `0 min`. A
/// French row whose length cannot be read shows the service's text.
pub fn call_duration_label(call: &CallSummary) -> String {
    match l() {
        Locale::En => call.duration.clone(),
        Locale::FrCa => call
            .duration_raw
            .or_else(|| seconds_of(&call.duration))
            .map_or_else(
                || call.duration.clone(),
                |seconds| format::minutes_seconds(Locale::FrCa, seconds),
            ),
    }
}

/// The seconds in the service's `duration` text: `0s`, `5s`, `1m 5s`,
/// `62m 0s`, or `None` for anything else.
fn seconds_of(text: &str) -> Option<i64> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let (minutes, rest) = match text.split_once('m') {
        Some((minutes, rest)) => (minutes.trim().parse::<i64>().ok()?, rest.trim()),
        None => (0, text),
    };
    let seconds = match rest {
        "" => 0,
        rest => rest.strip_suffix('s')?.trim().parse::<i64>().ok()?,
    };
    (minutes >= 0 && (0..60).contains(&seconds)).then_some(minutes * 60 + seconds)
}

/// One call.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallDetailScreen {
    /// The call's id, as the route carries it.
    pub call_id: String,
    /// The call.
    pub call: CallView,
    /// Its transcript, read when the call is opened: it is the largest thing a
    /// call has, and it can still be written after the call ends.
    pub transcript: TranscriptView,
    /// Why the last read again failed, shown beside the call.
    pub refresh_failure: Option<FailureText>,
    /// Supervising the call while it is in progress: listening, the note to
    /// the receptionist, and taking it over. See
    /// [`SignedIn::supervise_controls`].
    pub supervise: Supervision,
}

/// The call itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CallView {
    /// Being read.
    Loading,
    /// Read.
    Ready(Box<CallSummary>),
    /// The read failed. A 404 is this too: the service answers it alike for a
    /// call that does not exist and one in another workspace.
    Failed(FailureText),
}

/// A call's transcript.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TranscriptView {
    /// Being read.
    Loading,
    /// The transcript.
    Ready(String),
    /// The call has none: the service answers an empty one, which is a state
    /// to show, not a failure.
    Absent,
    /// The read failed.
    Failed(FailureText),
}

impl TranscriptView {
    /// The line for a call with no transcript.
    pub const ABSENT: &'static str = district_l10n::english::CALLS_TRANSCRIPT_ABSENT;
}

/// What the user does on the call log.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CallsEvent {
    /// Read the next page, when the list nears its end.
    LoadMore,
}

impl SignedIn {
    /// Opens the call log, or reads its newest page again.
    pub(crate) fn enter_calls(&mut self, tickets: &mut Tickets) -> Vec<Effect> {
        match &mut self.calls {
            CallLog::Ready(rows) => rows.paging.refreshing = true,
            other => *other = CallLog::Loading,
        }
        vec![first_page(
            tickets.issue(Slot::CallLog),
            self.workspace_id(),
        )]
    }

    /// Reads the newest page again because a call changed, quietly, if the log
    /// has been read in this workspace at all.
    pub(crate) fn reload_call_log(&mut self, tickets: &mut Tickets) -> Vec<Effect> {
        if self.calls == CallLog::NotLoaded {
            return Vec::new();
        }
        let workspace_id = self.workspace_id();
        tickets
            .refresh(Slot::CallLog)
            .map(|ticket| first_page(ticket, workspace_id))
            .into_iter()
            .collect()
    }

    pub(crate) fn calls_event(&mut self, event: CallsEvent, tickets: &mut Tickets) -> Next {
        let CallsEvent::LoadMore = event;
        let workspace_id = self.workspace_id();
        match &mut self.calls {
            CallLog::Ready(rows) if rows.paging.can_load_more() => {
                Next::Stay(vec![Effect::LoadCalls {
                    ticket: tickets.issue(Slot::CallLogMore),
                    workspace_id,
                    limit: CALL_PAGE_SIZE,
                    offset: rows.paging.start_more(),
                }])
            }
            _ => stay(),
        }
    }

    pub(crate) fn calls_loaded(
        &mut self,
        ticket: Ticket,
        result: Result<Vec<CallSummary>, ApiError>,
        tickets: &mut Tickets,
    ) -> Next {
        if tickets.accept(Slot::CallLog, ticket) {
            let mut effects = match &result {
                Ok(page) => self.live_calls_newest(page, CALL_PAGE_SIZE, tickets),
                Err(_) => Vec::new(),
            };
            first_page_loaded(&mut self.calls, result, tickets);
            if tickets.take_again(Slot::CallLog) {
                effects.extend(self.reload_call_log(tickets));
            }
            return Next::Stay(effects);
        }
        if tickets.accept(Slot::LiveCalls, ticket) {
            return Next::Stay(self.live_calls_loaded(result, tickets));
        }
        if tickets.accept(Slot::CallLogMore, ticket)
            && let CallLog::Ready(rows) = &mut self.calls
        {
            if let Ok(page) = &result {
                self.live_calls.older_page(page);
            }
            more_loaded(rows, result);
        }
        stay()
    }

    /// Opens the call `call_id`, or reads it again when it is the one open.
    pub(crate) fn open_call(&mut self, call_id: String, tickets: &mut Tickets) -> Vec<Effect> {
        let workspace_id = self.workspace_id();
        let screen = self.call.get_or_insert(CallDetailScreen {
            call_id,
            call: CallView::Loading,
            transcript: TranscriptView::Loading,
            refresh_failure: None,
            supervise: Supervision::default(),
        });
        vec![
            Effect::LoadCall {
                ticket: tickets.issue(Slot::CallDetail),
                workspace_id: workspace_id.clone(),
                call_id: screen.call_id.clone(),
            },
            Effect::LoadTranscript {
                ticket: tickets.issue(Slot::Transcript),
                workspace_id,
                call_id: screen.call_id.clone(),
            },
        ]
    }

    /// The open call, read again at the user's asking.
    pub(crate) fn refresh_call(&mut self, tickets: &mut Tickets) -> Vec<Effect> {
        let call_id = self
            .call
            .as_ref()
            .map(|screen| screen.call_id.clone())
            .unwrap_or_default();
        self.open_call(call_id, tickets)
    }

    /// Reads the call `call_id` and its transcript again because it changed,
    /// quietly, if it is the one open.
    pub(crate) fn reload_call(&mut self, call_id: &str, tickets: &mut Tickets) -> Vec<Effect> {
        let workspace_id = self.workspace_id();
        self.call
            .as_ref()
            .filter(|screen| screen.call_id == call_id)
            .map(|screen| reread(screen, workspace_id, tickets))
            .unwrap_or_default()
    }

    /// Closes the open call, and leaves its room if it is being supervised.
    pub(crate) fn close_call(&mut self, tickets: &mut Tickets) -> Vec<Effect> {
        let effects = self.stop_supervising(tickets);
        tickets.cancel_each(&[Slot::CallDetail, Slot::Transcript, Slot::SuperviseWhisper]);
        self.call = None;
        effects
    }

    pub(crate) fn call_loaded(
        &mut self,
        ticket: Ticket,
        result: Result<CallDetailResponse, ApiError>,
        tickets: &mut Tickets,
    ) -> Next {
        if !tickets.accept(Slot::CallDetail, ticket) {
            return stay();
        }
        let workspace_id = self.workspace_id();
        let mut effects = self
            .call
            .as_mut()
            .map(|screen| call_read(screen, result, workspace_id, tickets))
            .unwrap_or_default();
        effects.extend(self.supervised_call_reread(tickets));
        Next::Stay(effects)
    }

    pub(crate) fn transcript_loaded(
        &mut self,
        ticket: Ticket,
        result: Result<CallTranscriptResponse, ApiError>,
        tickets: &mut Tickets,
    ) -> Next {
        if let Some(effects) = self.final_transcript_read(ticket, &result, tickets) {
            return Next::Stay(effects);
        }
        if !tickets.accept(Slot::Transcript, ticket) {
            return stay();
        }
        let workspace_id = self.workspace_id();
        let effects = self
            .call
            .as_mut()
            .map(|screen| transcript_read(screen, result, workspace_id, tickets))
            .unwrap_or_default();
        Next::Stay(effects)
    }
}

/// The open call was read. A success with no call in it is a malformed
/// answer, not an absence: absence is a 404. The call is read again if a hint
/// that it changed arrived while this read was on its way.
fn call_read(
    screen: &mut CallDetailScreen,
    result: Result<CallDetailResponse, ApiError>,
    workspace_id: String,
    tickets: &mut Tickets,
) -> Vec<Effect> {
    let result = result
        .map_err(|error| FailureText::from_api_error(&error))
        .and_then(|answer| answer.call.ok_or_else(FailureText::unexpected));
    match (result, &mut screen.call) {
        (Ok(call), view) => {
            *view = CallView::Ready(Box::new(call));
            screen.refresh_failure = None;
        }
        (Err(failure), CallView::Ready(_)) => screen.refresh_failure = Some(failure),
        (Err(failure), view) => *view = CallView::Failed(failure),
    }
    if tickets.take_again(Slot::CallDetail) {
        return reread(screen, workspace_id, tickets);
    }
    Vec::new()
}

/// The open call's transcript was read, and is read again if it may have
/// changed meanwhile.
fn transcript_read(
    screen: &mut CallDetailScreen,
    result: Result<CallTranscriptResponse, ApiError>,
    workspace_id: String,
    tickets: &mut Tickets,
) -> Vec<Effect> {
    match (result, &mut screen.transcript) {
        (Ok(answer), view) if answer.has_transcript() => {
            *view = TranscriptView::Ready(answer.transcript);
        }
        (Ok(_), view) => *view = TranscriptView::Absent,
        // A failed read again keeps the transcript it had.
        (Err(_), TranscriptView::Ready(_) | TranscriptView::Absent) => {}
        (Err(error), view) => {
            *view = TranscriptView::Failed(FailureText::from_api_error(&error));
        }
    }
    if tickets.take_again(Slot::Transcript) {
        return retranscribe(screen, workspace_id, tickets);
    }
    Vec::new()
}

/// Reads `screen`'s call and its transcript again because they changed, each
/// at most once at a time.
fn reread(screen: &CallDetailScreen, workspace_id: String, tickets: &mut Tickets) -> Vec<Effect> {
    let mut effects: Vec<Effect> = tickets
        .refresh(Slot::CallDetail)
        .map(|ticket| Effect::LoadCall {
            ticket,
            workspace_id: workspace_id.clone(),
            call_id: screen.call_id.clone(),
        })
        .into_iter()
        .collect();
    effects.extend(retranscribe(screen, workspace_id, tickets));
    effects
}

/// Reads `screen`'s transcript again because it may have changed: it can
/// still be written after the call ends.
fn retranscribe(
    screen: &CallDetailScreen,
    workspace_id: String,
    tickets: &mut Tickets,
) -> Vec<Effect> {
    tickets
        .refresh(Slot::Transcript)
        .map(|ticket| Effect::LoadTranscript {
            ticket,
            workspace_id,
            call_id: screen.call_id.clone(),
        })
        .into_iter()
        .collect()
}

/// The read of the log's newest page, under `ticket`.
fn first_page(ticket: Ticket, workspace_id: String) -> Effect {
    Effect::LoadCalls {
        ticket,
        workspace_id,
        limit: CALL_PAGE_SIZE,
        offset: 0,
    }
}

/// Whether a page of `received` rows is the last.
fn short(received: usize) -> bool {
    received < CALL_PAGE_SIZE as usize
}

/// `calls` without a second copy of any call.
fn unique(calls: Vec<CallSummary>) -> Vec<CallSummary> {
    let mut seen = BTreeSet::new();
    calls
        .into_iter()
        .filter(|call| seen.insert(call.id.clone()))
        .collect()
}

fn first_page_loaded(
    log: &mut CallLog,
    result: Result<Vec<CallSummary>, ApiError>,
    tickets: &mut Tickets,
) {
    match (result, log) {
        (Ok(page), CallLog::Ready(rows)) => merge_first_page(rows, page, tickets),
        (Ok(page), log) => *log = CallLog::Ready(CallRows::first(page)),
        (Err(error), CallLog::Ready(rows)) => rows.paging.refresh_failed(&error),
        (Err(error), log) => *log = CallLog::Failed(FailureText::from_api_error(&error)),
    }
}

/// Puts the newest page on top of what is held, the fresh copy of each call
/// winning (a call's status changes as it goes). A page that shares no call
/// with what is held means more calls came in than a page holds, so the log
/// starts again from it rather than leave a gap in the middle. A call held as
/// over stays so, as in [`CallLog::take_fresh`].
fn merge_first_page(rows: &mut CallRows, mut page: Vec<CallSummary>, tickets: &mut Tickets) {
    rows.paging.refreshing = false;
    rows.paging.refresh_failure = None;
    let fresh: BTreeSet<String> = page.iter().map(|call| call.id.clone()).collect();
    if !rows.calls.iter().any(|call| fresh.contains(&call.id)) {
        tickets.cancel(Slot::CallLogMore);
        *rows = CallRows::first(page);
        return;
    }
    for call in page.iter_mut().filter(|call| !is_over(&call.status)) {
        let mut held = rows.calls.iter().filter(|held| held.id == call.id);
        if let Some(held) = held.find(|held| is_over(&held.status)) {
            call.clone_from(held);
        }
    }
    let received = page.len();
    let older = std::mem::take(&mut rows.calls)
        .into_iter()
        .filter(|call| !fresh.contains(&call.id));
    rows.calls = unique(page.into_iter().chain(older).collect());
    rows.paging.next_offset = rows.paging.next_offset.max(received as u32);
    rows.paging.end_reached = rows.paging.end_reached && short(received);
}

fn more_loaded(rows: &mut CallRows, result: Result<Vec<CallSummary>, ApiError>) {
    match result {
        Ok(page) => {
            let received = page.len();
            rows.paging.loading_more = false;
            rows.paging.next_offset += received as u32;
            rows.paging.end_reached = short(received);
            rows.calls = unique(
                std::mem::take(&mut rows.calls)
                    .into_iter()
                    .chain(page)
                    .collect(),
            );
        }
        Err(error) => rows.paging.more_failed(&error),
    }
}
