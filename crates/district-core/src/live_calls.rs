// SPDX-FileCopyrightText: Distronode Corporation
//
// SPDX-License-Identifier: Apache-2.0

//! The calls in progress, for the Live calls list.
//!
//! The call log is read as far as the user scrolls, and only its newest page is
//! read again when a call changes. A call in progress behind more calls than a
//! page holds would be missing from it, and one that ended there would go on
//! being listed. So once the newest page has landed, the pages under it are
//! read here, up to the first one older than any call in progress can be.
//!
//! What was known stays listed until a read or an event says otherwise, or the
//! call is too old. Not being in a read is no proof: the read may have been sent
//! before the call began, or be only half done, or have failed.

use std::collections::BTreeSet;

use district_api::ApiError;
use district_model::{CallSummary, TelemetryEnvelope, TelemetryEventType};
use jiff::{SignedDuration, Timestamp};
use serde_json::Value;

use crate::model::{Effect, Slot, Ticket, Tickets};
use crate::route::Route;
use crate::signed_in::SignedIn;

/// The status of a call that is under way.
pub(crate) const IN_PROGRESS: &str = "in-progress";

/// The status of a call that is being answered.
const RINGING: &str = "ringing";

/// The statuses of a call that is over. It is never in progress again; a call
/// with any other status may still be.
const OVER: [&str; 6] = [
    "completed",
    "no-answer",
    "failed",
    "busy",
    "canceled",
    "abandoned",
];

/// How many calls a page after the newest one asks for: the most the service
/// sends.
const PAGE_SIZE: u32 = 100;

/// How many pages are read for one list at most, the log's newest included.
const MAX_PAGES: usize = 10;

/// How old a call in progress can be: the service shows an older one as over.
const WINDOW: SignedDuration = SignedDuration::from_mins(4 * 60 + 15);

/// The calls in progress, and the read of them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct LiveCalls {
    /// The calls in progress, newest first.
    calls: Vec<CallSummary>,
    /// The log's newest page, as last read.
    newest: Vec<CallSummary>,
    /// The read under way: what it has so far, and how many pages that is.
    read: Vec<CallSummary>,
    pages: usize,
    /// Pages under the newest one were left unread: no calls showed, or a page
    /// failed.
    left: bool,
    /// The calls that ended, by their event or a read. One that ended is never
    /// in progress again, whatever a read sent before it says.
    ended: BTreeSet<String>,
}

impl LiveCalls {
    /// Lists the calls in progress among those read, the newest page's copy of
    /// a call winning. The known ones it does not have stay for as long as they
    /// can be in progress.
    fn list(&mut self) {
        let now = Timestamp::now();
        let read = self.newest.iter().chain(&self.read);
        let over = read.clone().filter(|call| is_over(&call.status));
        self.ended.extend(over.map(|call| call.id.clone()));
        let mut seen = BTreeSet::new();
        let read = read.filter(|call| seen.insert(call.id.clone()));
        let live = read.filter(|call| is_live(&call.status) && !self.ended.contains(&call.id));
        let live = live.cloned().collect();
        for call in std::mem::replace(&mut self.calls, live) {
            if !seen.contains(&call.id) && !is_old(&call, now) {
                self.place(call);
            }
        }
    }

    /// Puts `call` on the list, above the first one that is older.
    fn place(&mut self, call: CallSummary) {
        let older = |known: &CallSummary| known.created_at < call.created_at;
        let at = self.calls.iter().position(older);
        self.calls.insert(at.unwrap_or(self.calls.len()), call);
    }

    /// Takes the calls that `page`, an older one of the log, has as over off the
    /// list, and puts those in progress on it that the read did not get to.
    pub(crate) fn older_page(&mut self, page: &[CallSummary]) {
        let over = page.iter().filter(|call| is_over(&call.status));
        self.ended.extend(over.map(|call| call.id.clone()));
        self.calls.retain(|call| !self.ended.contains(&call.id));
        let now = Timestamp::now();
        for call in page.iter().filter(|call| is_live(&call.status)) {
            let known = self.calls.iter().any(|known| known.id == call.id);
            if known || self.ended.contains(&call.id) || is_old(call, now) {
                continue;
            }
            self.place(call.clone());
        }
    }

    /// Starts a read from the log's newest page.
    fn start(&mut self) {
        self.read.clone_from(&self.newest);
        self.pages = 1;
        self.left = false;
    }
}

/// Whether a call with `status` counts as in progress. One that rings does, as
/// in the service's own list of them.
fn is_live(status: &str) -> bool {
    status == IN_PROGRESS || status == RINGING
}

/// Whether a call with `status` is over.
pub(crate) fn is_over(status: &str) -> bool {
    OVER.contains(&status)
}

/// Whether `call` started too long ago to be in progress. A time that cannot
/// be read is not older.
fn is_old(call: &CallSummary, now: Timestamp) -> bool {
    let started = call.created_at.parse::<Timestamp>();
    started.is_ok_and(|at| now.duration_since(at) > WINDOW)
}

/// Whether nothing under `page` can be in progress: it is the last one, being
/// shorter than the `limit` asked for, or it reaches past [`WINDOW`].
fn reaches_the_end(page: &[CallSummary], limit: u32, now: Timestamp) -> bool {
    page.len() < limit as usize || page.last().is_some_and(|call| is_old(call, now))
}

impl SignedIn {
    /// The calls in progress, newest first, once the call log has been read:
    /// also those that ring and those further down than the log has been read,
    /// and none that ended.
    pub fn live_calls(&self) -> &[CallSummary] {
        &self.live_calls.calls
    }

    /// The log's newest page was read: `page`, of at most `limit` calls. The
    /// pages under it are read only while the calls show: a call that changes
    /// has the newest page read again on every screen.
    pub(crate) fn live_calls_newest(
        &mut self,
        page: &[CallSummary],
        limit: u32,
        tickets: &mut Tickets,
    ) -> Vec<Effect> {
        let whole = reaches_the_end(page, limit, Timestamp::now());
        let shown = self.live_calls_show();
        let live = &mut self.live_calls;
        live.newest = page.to_vec();
        if whole {
            tickets.cancel(Slot::LiveCalls);
            live.start();
            live.list();
            return Vec::new();
        }
        live.list();
        if !shown {
            live.left = true;
            return Vec::new();
        }
        // A read under way goes on, or a busy log would never be read to its
        // end; another one follows it.
        let Some(ticket) = tickets.refresh(Slot::LiveCalls) else {
            return Vec::new();
        };
        live.start();
        vec![self.live_calls_page(ticket)]
    }

    /// Back on the calls: the pages left unread are read now, from the newest.
    pub(crate) fn live_calls_again(&mut self, tickets: &mut Tickets) -> Vec<Effect> {
        if self.live_calls.left && self.live_calls_show() {
            self.reload_call_log(tickets)
        } else {
            Vec::new()
        }
    }

    /// Whether a screen that lists or shows calls is open.
    fn live_calls_show(&self) -> bool {
        matches!(self.route, Route::Calls | Route::CallDetail { .. })
    }

    /// The next page under the ones read so far.
    fn live_calls_page(&self, ticket: Ticket) -> Effect {
        Effect::LoadCalls {
            ticket,
            workspace_id: self.workspace_id(),
            limit: PAGE_SIZE,
            offset: self.live_calls.read.len() as u32,
        }
    }

    /// A page asked for by [`live_calls_page`](Self::live_calls_page) landed.
    pub(crate) fn live_calls_loaded(
        &mut self,
        result: Result<Vec<CallSummary>, ApiError>,
        tickets: &mut Tickets,
    ) -> Vec<Effect> {
        let shown = self.live_calls_show();
        let live = &mut self.live_calls;
        match result {
            Ok(page) => {
                // The log may hold older copies of these calls.
                self.calls.take_fresh(&page);
                let whole = reaches_the_end(&page, PAGE_SIZE, Timestamp::now());
                live.read.extend(page);
                live.pages += 1;
                live.list();
                if !whole && !shown {
                    // Left half read: it is read again on coming back.
                    tickets.cancel(Slot::LiveCalls);
                    live.left = true;
                    return Vec::new();
                }
                if !whole && live.pages < MAX_PAGES {
                    let ticket = tickets.issue(Slot::LiveCalls);
                    return vec![self.live_calls_page(ticket)];
                }
            }
            // The next read of the log asks again, as does coming back.
            Err(_) => {
                live.list();
                live.left = true;
            }
        }
        if !tickets.take_again(Slot::LiveCalls) {
            return Vec::new();
        }
        if !shown {
            live.left = true;
            return Vec::new();
        }
        live.start();
        let ticket = tickets.issue(Slot::LiveCalls);
        vec![self.live_calls_page(ticket)]
    }

    /// A call changed: it leaves the list when the event says it is over.
    pub(crate) fn live_call_changed(&mut self, envelope: &TelemetryEnvelope) {
        let status = envelope.data.get("status").and_then(Value::as_str);
        if envelope.event_type == TelemetryEventType::CallEnded || status.is_some_and(is_over) {
            let live = &mut self.live_calls;
            live.ended.insert(envelope.call_id.clone());
            live.calls.retain(|call| call.id != envelope.call_id);
        }
    }
}
