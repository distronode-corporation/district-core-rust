// SPDX-FileCopyrightText: Distronode Corporation
//
// SPDX-License-Identifier: Apache-2.0

//! The idempotency keys of the desk writes that are not known to have landed.
//!
//! One key per content, however many attempts. When a write reaches the
//! service and its answer is lost, only the same key lets the service see the
//! next attempt as the same write. Other content gets a key of its own, and so
//! does the same content once it is known to have landed: a key kept for either would make
//! the service drop a reply or a ticket as a repeat.
//!
//! The same words are not always the same reply, so a key does not wait for its
//! retry for good. It lives while its words stand in the box they were sent
//! from, where sending them is plainly a retry, and for [`KEPT_FOR`] after they
//! left it; back in the box within that time, they stand there as before. It
//! ends at once when the ticket, read again, shows the reply. Only a write that
//! may have been posted is looked for there: one the service refused was not,
//! and the same words in the thread are somebody else's.

use std::collections::HashSet;

use district_api::ApiError;
use district_model::{DeskMessage, DeskTicketDraft};
use jiff::{SignedDuration, Timestamp};
use uuid::Uuid;

use crate::model::Ticket;

/// How many are kept: every one holds its whole text, and only the newest are
/// likely to be sent again.
const KEPT: usize = 16;

/// How long the same content is still a retry after it left its box.
const KEPT_FOR: SignedDuration = SignedDuration::from_mins(10);

/// The refusal of a repeat whose first attempt is still being saved: not known
/// to be posted yet, and not refused either.
const STILL_OPENING: &str = "ticket_opening";

/// How far this device's clock may run ahead of the service's.
const CLOCK_SLACK: SignedDuration = SignedDuration::from_mins(1);

/// What a desk write says, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DeskWrite {
    /// A ticket raised.
    Raise(DeskTicketDraft),
    /// A reply on a ticket.
    Reply {
        /// The desk ticket replied to.
        ticket_id: String,
        /// The reply as sent.
        message: String,
    },
}

impl DeskWrite {
    /// Whether both are replies on one ticket.
    fn same_ticket(&self, other: &Self) -> bool {
        matches!(
            (self, other),
            (Self::Reply { ticket_id: one, .. }, Self::Reply { ticket_id: two, .. }) if one == two
        )
    }
}

/// A write sent, and not known to have landed.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Unconfirmed {
    write: DeskWrite,
    key: String,
    /// The latest attempt, and whether it is still on its way.
    attempt: Ticket,
    sending: bool,
    /// Whether an attempt's answer was lost, so it may have been posted.
    maybe_posted: bool,
    /// When these words left the box after a failure, or `None` while they
    /// stand there.
    left: Option<Timestamp>,
    /// When the first attempt went that may have posted it.
    first_sent: Timestamp,
    /// The messages the ticket had then.
    seen: HashSet<String>,
    /// Whether a reply sent on the same ticket later was answered after every
    /// attempt that may have posted this one, so this one is the older.
    overtaken: bool,
}

/// Which failed replies the thread shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Posted {
    /// The latest one, which is the one whose failure is shown.
    pub(crate) latest: bool,
    /// The one still in the box.
    pub(crate) in_box: bool,
    /// One the thread has after the reply last answered, so what is known of
    /// that answer is not about the latest reply.
    pub(crate) after_answered: bool,
}

/// Whether a write that failed with `error` may have been posted all the same:
/// its answer was lost, or an earlier attempt is still being saved. Any other
/// refusal, and a request never sent, were not.
fn may_have_landed(error: &ApiError) -> bool {
    match error {
        ApiError::Conflict(detail) => detail.code.as_deref() == Some(STILL_OPENING),
        ApiError::Envelope { status, .. } => *status >= 500,
        ApiError::Server { .. }
        | ApiError::Redirect { .. }
        | ApiError::Offline(_)
        | ApiError::Decode { .. }
        | ApiError::Unconfirmed { .. } => true,
        _ => false,
    }
}

impl Unconfirmed {
    /// Whether the same content is still a retry of this write at `now`.
    fn is_kept(&self, now: Timestamp) -> bool {
        self.sending
            || self
                .left
                .is_none_or(|at| now.duration_since(at) <= KEPT_FOR)
    }

    /// Whether `message` is this reply, which said `words`, posted by an attempt
    /// whose answer was lost.
    fn is(&self, words: &str, message: &DeskMessage) -> bool {
        message.author_type == "team"
            && message.body.trim() == words
            && !self.seen.contains(&message.id)
            && message
                .created_at
                .parse::<Timestamp>()
                .is_ok_and(|at| at.duration_since(self.first_sent) >= -CLOCK_SLACK)
    }
}

/// The open workspace's unconfirmed desk writes, the latest sent last.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DeskRetryKeys {
    held: Vec<Unconfirmed>,
    /// The message of the reply last answered on the open ticket, when the
    /// answer had it: the one whose email outcome is shown.
    answered: Option<String>,
}

impl DeskRetryKeys {
    /// The key to send `write` with at `now`, as `attempt`: the one its earlier
    /// attempts had, or a new one. `thread` is what the ticket replied to shows.
    pub(crate) fn key(
        &mut self,
        write: DeskWrite,
        attempt: Ticket,
        thread: &[DeskMessage],
        now: Timestamp,
    ) -> String {
        // Taken out and put last: it is the newest again, so a write on its way
        // is never the one dropped.
        let held = self
            .held
            .iter()
            .position(|held| held.write == write)
            .map(|at| self.held.remove(at))
            .filter(|held| held.is_kept(now));
        if self.held.len() == KEPT {
            self.held.remove(0);
        }
        let sent = match held {
            // An attempt still on its way may post it, whatever becomes of this one.
            Some(held) if held.sending || held.maybe_posted => Unconfirmed {
                attempt,
                maybe_posted: held.maybe_posted || held.sending,
                sending: true,
                left: None,
                ..held
            },
            // After a refusal too: nothing was posted yet, so what the ticket
            // shows now is not this reply.
            refused => Unconfirmed {
                write,
                key: refused.map_or_else(|| Uuid::new_v4().to_string(), |held| held.key),
                attempt,
                sending: true,
                maybe_posted: false,
                left: None,
                first_sent: now,
                seen: thread.iter().map(|message| message.id.clone()).collect(),
                overtaken: false,
            },
        };
        let key = sent.key.clone();
        self.held.push(sent);
        key
    }

    /// Whether `attempt` is the latest one of a reply on `ticket_id`.
    pub(crate) fn is_reply_on(&self, ticket_id: &str, attempt: Ticket) -> bool {
        self.held.iter().any(|held| {
            held.attempt == attempt
                && matches!(&held.write, DeskWrite::Reply { ticket_id: on, .. } if on == ticket_id)
        })
    }

    /// `attempt` failed with `error`. Whether this write may have been posted
    /// all the same, by this attempt or an earlier one.
    pub(crate) fn failed(&mut self, attempt: Ticket, error: &ApiError) -> bool {
        let Some(held) = self.held.iter_mut().find(|held| held.attempt == attempt) else {
            return false;
        };
        held.sending = false;
        if may_have_landed(error) {
            held.maybe_posted = true;
            // This attempt may be the one that posted it, after the other reply.
            held.overtaken = false;
        }
        held.maybe_posted
    }

    /// At `now` the boxes hold `boxes`. A failed write that is in none of them
    /// has left its box, and one that is in it again while it is still a retry
    /// has not. One that comes back later stays another write.
    pub(crate) fn boxes_hold(&mut self, boxes: &[DeskWrite], now: Timestamp) {
        for held in &mut self.held {
            if held.sending {
                continue;
            }
            if !boxes.contains(&held.write) {
                held.left.get_or_insert(now);
            } else if held.is_kept(now) {
                held.left = None;
            }
        }
    }

    /// `ticket_id`, read again, shows `thread`: a failed reply that is in it was
    /// posted after all, and its key ends. One still on its way is left to its
    /// own answer. `reply` is what the box holds.
    pub(crate) fn settle(
        &mut self,
        ticket_id: &str,
        thread: &[DeskMessage],
        reply: &str,
        now: Timestamp,
    ) -> Posted {
        let mut posted = Posted::default();
        let place = |id: &str| thread.iter().position(|message| message.id == id);
        let answered = self.answered.as_deref().and_then(place);
        self.held.retain(|held| {
            let DeskWrite::Reply {
                ticket_id: on,
                message,
            } = &held.write
            else {
                return true;
            };
            if on != ticket_id {
                return true;
            }
            let found = thread
                .iter()
                .position(|m| held.is(message, m))
                .filter(|_| !held.sending && held.maybe_posted);
            let landed = found.is_some();
            // The writes are in the order sent, so the last one here decides.
            posted.latest = landed;
            posted.in_box |= landed && message == reply && held.is_kept(now);
            posted.after_answered |= found > answered;
            !landed
        });
        posted
    }

    /// `attempt` landed, so the next write is new even when it says the same.
    /// An earlier attempt landing changes nothing: the latest is still on its
    /// way with the same key, and its answer can yet be lost. Whether a reply
    /// answered before this one was posted after it, if this is a repeat.
    pub(crate) fn landed(&mut self, attempt: Ticket) -> bool {
        let Some(at) = self.held.iter().position(|held| held.attempt == attempt) else {
            return false;
        };
        let landed = self.held.remove(at);
        for earlier in &mut self.held[..at] {
            earlier.overtaken |= earlier.write.same_ticket(&landed.write);
        }
        landed.overtaken
    }

    /// What is shown of the last answer is about `message`, from here on.
    pub(crate) fn answered(&mut self, message: Option<&DeskMessage>) {
        self.answered = message.map(|message| message.id.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use district_api::ErrorDetail;

    use crate::model::{Slot, Tickets};

    fn at(seconds: i64) -> Timestamp {
        Timestamp::from_second(1_800_000_000 + seconds).unwrap()
    }

    fn thanks() -> DeskWrite {
        DeskWrite::Reply {
            ticket_id: "t-1".to_owned(),
            message: "Thanks!".to_owned(),
        }
    }

    fn message(id: &str, author: &str, body: &str, when: Timestamp) -> DeskMessage {
        DeskMessage {
            id: id.to_owned(),
            author_type: author.to_owned(),
            body: body.to_owned(),
            created_at: when.to_string(),
        }
    }

    fn lost() -> ApiError {
        ApiError::Server {
            status: 502,
            detail: ErrorDetail::default(),
        }
    }

    fn refused() -> ApiError {
        ApiError::RateLimited {
            retry_after: None,
            detail: ErrorDetail::default(),
        }
    }

    /// Words that stand in the box are a retry however long ago they failed.
    /// Ten minutes after they left it, the same ones are another reply; back
    /// sooner, they stand there again. A write on its way keeps its key however
    /// long its answer takes.
    #[test]
    fn a_key_ends_ten_minutes_after_its_words_left_the_box() {
        let mut tickets = Tickets::default();
        let mut keys = DeskRetryKeys::default();
        let mut send = |keys: &mut DeskRetryKeys, now| {
            let attempt = tickets.issue(Slot::DeskReply);
            (attempt, keys.key(thanks(), attempt, &[], now))
        };
        let (earlier, first) = send(&mut keys, at(0));
        keys.boxes_hold(&[], at(1));
        let (attempt, again) = send(&mut keys, at(5_000));
        assert_eq!(again, first);
        assert!(!keys.failed(earlier, &lost()), "a later one is on its way");

        assert!(keys.failed(attempt, &lost()));
        keys.boxes_hold(&[thanks()], at(5_000));
        let (attempt, again) = send(&mut keys, at(50_000));
        assert_eq!(again, first);
        keys.failed(attempt, &lost());
        keys.boxes_hold(&[], at(50_000));
        keys.boxes_hold(&[thanks()], at(50_600));
        let (attempt, again) = send(&mut keys, at(60_000));
        assert_eq!(again, first);
        keys.failed(attempt, &lost());
        keys.boxes_hold(&[], at(60_000));
        // Typing goes on: the time is from when they left.
        keys.boxes_hold(&[], at(60_500));
        keys.boxes_hold(&[thanks()], at(60_601));
        assert_ne!(send(&mut keys, at(60_602)).1, first);
        assert_eq!(keys.held.len(), 1);
    }

    /// Only the team's own message, with these words, on this ticket, that was
    /// not there and is not from before, is the reply whose answer was lost.
    #[test]
    fn only_the_reply_itself_ends_its_key() {
        let old = message("m-1", "team", "Thanks!", at(-5));
        let mut tickets = Tickets::default();
        let attempt = tickets.issue(Slot::DeskReply);
        let mut keys = DeskRetryKeys::default();
        keys.key(thanks(), attempt, std::slice::from_ref(&old), at(0));
        let posted = message("m-2", "team", "Thanks!", at(-30));
        let none = Posted::default();
        let thread = std::slice::from_ref(&posted);
        assert_eq!(keys.settle("t-1", thread, "Thanks!", at(1)), none);
        keys.failed(attempt, &lost());
        for (ticket_id, other) in [
            ("t-1", old),
            ("t-1", message("m-3", "customer", "Thanks!", at(1))),
            ("t-1", message("m-3", "team", "Thanks", at(1))),
            ("t-1", message("m-3", "team", "Thanks!", at(-61))),
            ("t-2", posted.clone()),
        ] {
            assert_eq!(keys.settle(ticket_id, &[other], "Thanks!", at(3)), none);
        }
        assert_eq!(keys.held.len(), 1);
        let found = keys.settle("t-1", &[posted], "Thanks!", at(3));
        assert!(found.latest);
        assert!(found.in_box);
        assert!(keys.held.is_empty());
    }

    /// A ticket whose answer was lost is not looked for in another ticket's thread:
    /// it keeps its key.
    #[test]
    fn a_ticket_being_raised_is_left_alone_by_a_thread() {
        let raised = DeskWrite::Raise(DeskTicketDraft {
            subject: "Thanks!".to_owned(),
            message: "Thanks!".to_owned(),
            requester_name: None,
            requester_email: None,
            requester_phone: None,
            contact_id: None,
        });
        let mut tickets = Tickets::default();
        let attempt = tickets.issue(Slot::DeskCreate);
        let mut keys = DeskRetryKeys::default();
        keys.key(raised, attempt, &[], at(0));
        keys.failed(attempt, &lost());
        let thread = [message("m-2", "team", "Thanks!", at(1))];
        let found = keys.settle("t-1", &thread, "Thanks!", at(2));
        assert_eq!(found, Posted::default());
        assert_eq!(keys.held.len(), 1);
    }

    /// A refused reply was not posted, so the same words in the thread are a
    /// colleague's. Refused after an attempt whose answer was lost, they can be
    /// that attempt's.
    #[test]
    fn a_refused_reply_is_not_looked_for() {
        let thread = [message("m-2", "team", "Thanks!", at(1))];
        let mut tickets = Tickets::default();
        let mut keys = DeskRetryKeys::default();
        let mut fail = |keys: &mut DeskRetryKeys, error| {
            let attempt = tickets.issue(Slot::DeskReply);
            keys.key(thanks(), attempt, &[], at(0));
            keys.failed(attempt, &error)
        };
        assert!(!fail(&mut keys, refused()));
        assert!(!keys.settle("t-1", &thread, "Thanks!", at(2)).latest);
        assert!(fail(&mut keys, lost()));
        assert!(fail(&mut keys, refused()));
        assert!(keys.settle("t-1", &thread, "Thanks!", at(2)).latest);
    }

    /// A colleague sent the same words after a refusal, and the operator saw
    /// them. The next attempt keeps its key, and when its answer is lost, only a
    /// message newer than what the ticket showed then is this reply.
    #[test]
    fn a_colleagues_words_from_after_a_refusal_are_not_the_retry() {
        let mut tickets = Tickets::default();
        let mut keys = DeskRetryKeys::default();
        let first = tickets.issue(Slot::DeskReply);
        let key = keys.key(thanks(), first, &[], at(0));
        assert!(!keys.failed(first, &refused()));

        let colleague = message("m-1", "team", "Thanks!", at(10));
        let again = tickets.issue(Slot::DeskReply);
        let thread = std::slice::from_ref(&colleague);
        assert_eq!(keys.key(thanks(), again, thread, at(20)), key);
        assert!(keys.failed(again, &lost()));
        assert_eq!(
            keys.settle("t-1", thread, "Thanks!", at(21)),
            Posted::default()
        );

        let own = message("m-2", "team", "Thanks!", at(21));
        assert!(
            keys.settle("t-1", &[colleague, own], "Thanks!", at(22))
                .in_box
        );
    }

    /// An attempt on its way when the same reply is sent again may post it, so
    /// the reply is looked for even when the second attempt was never sent.
    #[test]
    fn an_attempt_on_its_way_may_post_a_reply_sent_again() {
        let mut tickets = Tickets::default();
        let mut keys = DeskRetryKeys::default();
        let first = tickets.issue(Slot::DeskReply);
        keys.key(thanks(), first, &[], at(0));
        let second = tickets.issue(Slot::DeskReply);
        keys.key(thanks(), second, &[], at(1));
        keys.landed(first);
        assert!(keys.failed(second, &refused()));
        let thread = [message("m-2", "team", "Thanks!", at(1))];
        assert!(keys.settle("t-1", &thread, "Thanks!", at(2)).in_box);
        assert!(keys.held.is_empty());
    }

    /// Words that left the box long ago and were typed again on purpose stay in
    /// it when the first ones turn up in the thread.
    #[test]
    fn a_new_reply_with_the_words_of_an_old_one_stays_in_the_box() {
        let mut tickets = Tickets::default();
        let attempt = tickets.issue(Slot::DeskReply);
        let mut keys = DeskRetryKeys::default();
        keys.key(thanks(), attempt, &[], at(0));
        keys.failed(attempt, &lost());
        keys.boxes_hold(&[], at(1));
        let thread = [message("m-2", "team", "Thanks!", at(0))];
        let found = keys.settle("t-1", &thread, "Thanks!", at(602));
        assert!(found.latest);
        assert!(!found.in_box);
    }

    /// Only a failure that leaves the outcome open counts as maybe posted.
    #[test]
    fn a_lost_answer_is_told_from_a_refusal() {
        let envelope = |status| ApiError::Envelope {
            status,
            code: "reply_failed".to_owned(),
            detail: ErrorDetail::default(),
        };
        assert!(may_have_landed(&envelope(500)));
        assert!(!may_have_landed(&envelope(400)));
        let conflict = |code: Option<&str>| {
            ApiError::Conflict(ErrorDetail {
                code: code.map(str::to_owned),
                ..ErrorDetail::default()
            })
        };
        assert!(may_have_landed(&conflict(Some("ticket_opening"))));
        assert!(!may_have_landed(&conflict(Some("desk_disabled"))));
        assert!(!may_have_landed(&conflict(None)));
        assert!(!may_have_landed(
            &ApiError::NotFound(ErrorDetail::default())
        ));
        assert!(!may_have_landed(&ApiError::InvalidRequest(String::new())));
    }
}
