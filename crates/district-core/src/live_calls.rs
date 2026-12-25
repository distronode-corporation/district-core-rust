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
//! What was known stays listed until a read says otherwise: pages still on
//! their way, or one that failed, take no call off the list.

use std::collections::BTreeSet;

use district_api::ApiError;
use district_model::CallSummary;
use jiff::{SignedDuration, Timestamp};

use crate::calls::CallLog;
use crate::model::{Effect, Slot, Ticket, Tickets};
use crate::route::Route;
use crate::signed_in::SignedIn;

/// The status of a call that is under way.
pub(crate) const IN_PROGRESS: &str = "in-progress";

/// The status of a call that is being answered.
const RINGING: &str = "ringing";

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
    /// The calls that ended, by their event. One that ended is never in
    /// progress again, whatever a read sent before it says.
    ended: BTreeSet<String>,
}

impl LiveCalls {
    /// Lists the calls in progress among those read, the newest page's copy of
    /// a call winning. With `whole` false, as the read is not finished, the
    /// known ones it does not have stay.
    fn list(&mut self, whole: bool) {
        let mut seen = BTreeSet::new();
        let known = std::mem::take(&mut self.calls);
        let known = known.into_iter().filter(|_| !whole);
        self.calls = self
            .newest
            .iter()
            .chain(&self.read)
            .cloned()
            .chain(known)
            .filter(|call| seen.insert(call.id.clone()))
            .filter(|call| is_live(&call.status) && !self.ended.contains(&call.id))
            .collect();
    }

    /// Starts a read from the log's newest page.
    fn start(&mut self) {
        self.read.clone_from(&self.newest);
        self.pages = 1;
    }
}

/// Whether a call with `status` counts as in progress. One that rings does, as
/// in the service's own list of them.
fn is_live(status: &str) -> bool {
    status == IN_PROGRESS || status == RINGING
}

/// Whether nothing under `page` can be in progress: it is the last one, being
/// shorter than the `limit` asked for, or it reaches past [`WINDOW`]. A time
/// that cannot be read is not older.
fn reaches_the_end(page: &[CallSummary], limit: u32, now: Timestamp) -> bool {
    page.len() < limit as usize
        || page
            .last()
            .and_then(|call| call.created_at.parse::<Timestamp>().ok())
            .is_some_and(|at| now.duration_since(at) > WINDOW)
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
            live.list(true);
            return Vec::new();
        }
        live.list(false);
        if !shown {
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
                if let CallLog::Ready(log) = &mut self.calls {
                    log.take_fresh(&page);
                }
                let whole = reaches_the_end(&page, PAGE_SIZE, Timestamp::now());
                live.read.extend(page);
                live.pages += 1;
                if !whole && !shown {
                    // Left half read: it is read again on coming back.
                    tickets.cancel(Slot::LiveCalls);
                    live.list(false);
                    return Vec::new();
                }
                if !whole && live.pages < MAX_PAGES {
                    let ticket = tickets.issue(Slot::LiveCalls);
                    return vec![self.live_calls_page(ticket)];
                }
                live.list(true);
            }
            // The next read of the log asks again.
            Err(_) => live.list(false),
        }
        if !tickets.take_again(Slot::LiveCalls) || !shown {
            return Vec::new();
        }
        live.start();
        let ticket = tickets.issue(Slot::LiveCalls);
        vec![self.live_calls_page(ticket)]
    }

    /// The call `call_id` ended.
    pub(crate) fn live_call_ended(&mut self, call_id: &str) {
        let live = &mut self.live_calls;
        live.ended.insert(call_id.to_owned());
        live.calls.retain(|call| call.id != call_id);
    }
}
