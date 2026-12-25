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
//! retry for good: it ends [`KEPT_FOR`] after a failed attempt, and as soon as
//! the ticket, read again, shows the reply.

use std::collections::HashSet;

use district_model::{DeskMessage, DeskTicketDraft};
use jiff::{SignedDuration, Timestamp};
use uuid::Uuid;

use crate::model::Ticket;

/// How many are kept: every one holds its whole text, and only the newest are
/// likely to be sent again.
const KEPT: usize = 16;

/// How long after a failed attempt the same content is still its retry.
const KEPT_FOR: SignedDuration = SignedDuration::from_mins(10);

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

/// A write sent, and not known to have landed.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Unconfirmed {
    write: DeskWrite,
    key: String,
    /// The latest attempt.
    attempt: Ticket,
    /// When the first attempt went.
    first_sent: Timestamp,
    /// When the latest attempt failed, or `None` while it is on its way.
    failed: Option<Timestamp>,
    /// The messages the ticket had at the first attempt.
    seen: HashSet<String>,
}

impl Unconfirmed {
    /// Whether `message` is this reply, posted by an attempt whose answer was
    /// lost.
    fn is(&self, message: &DeskMessage) -> bool {
        let DeskWrite::Reply { message: words, .. } = &self.write else {
            return false;
        };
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
pub(crate) struct DeskRetryKeys(Vec<Unconfirmed>);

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
            .0
            .iter()
            .position(|held| held.write == write)
            .map(|at| self.0.remove(at))
            .filter(|held| {
                held.failed
                    .is_none_or(|at| now.duration_since(at) <= KEPT_FOR)
            });
        if self.0.len() == KEPT {
            self.0.remove(0);
        }
        let sent = match held {
            Some(held) => Unconfirmed {
                attempt,
                failed: None,
                ..held
            },
            None => Unconfirmed {
                write,
                key: Uuid::new_v4().to_string(),
                attempt,
                first_sent: now,
                failed: None,
                seen: thread.iter().map(|message| message.id.clone()).collect(),
            },
        };
        let key = sent.key.clone();
        self.0.push(sent);
        key
    }

    /// `attempt` failed at `now`: the same content is its retry for a while.
    pub(crate) fn failed(&mut self, attempt: Ticket, now: Timestamp) {
        if let Some(held) = self.0.iter_mut().find(|held| held.attempt == attempt) {
            held.failed = Some(now);
        }
    }

    /// `ticket_id`, read again, shows `thread`: a failed reply that is in it was
    /// posted after all, and its key ends. Whether `reply` is one of them. One
    /// still on its way is left to its own answer.
    pub(crate) fn settle(&mut self, ticket_id: &str, thread: &[DeskMessage], reply: &str) -> bool {
        let mut posted = false;
        self.0.retain(|held| {
            let DeskWrite::Reply {
                ticket_id: on,
                message,
            } = &held.write
            else {
                return true;
            };
            let landed =
                on == ticket_id && held.failed.is_some() && thread.iter().any(|m| held.is(m));
            posted |= landed && message == reply;
            !landed
        });
        posted
    }

    /// `attempt` landed, so the next write is new even when it says the same.
    /// An earlier attempt landing changes nothing: the latest is still on its
    /// way with the same key, and its answer can yet be lost.
    pub(crate) fn landed(&mut self, attempt: Ticket) {
        self.0.retain(|held| held.attempt != attempt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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

    /// The same words ten minutes after the last failure are another reply. One
    /// still on its way keeps its key however long its answer takes.
    #[test]
    fn a_key_ends_ten_minutes_after_the_latest_failure() {
        let mut tickets = Tickets::default();
        let mut keys = DeskRetryKeys::default();
        let mut send = |keys: &mut DeskRetryKeys, now| {
            let attempt = tickets.issue(Slot::DeskReply);
            (attempt, keys.key(thanks(), attempt, &[], now))
        };
        let (attempt, first) = send(&mut keys, at(0));
        assert_eq!(send(&mut keys, at(5_000)).1, first);
        keys.failed(attempt, at(5_000));
        assert_eq!(keys.0[0].failed, None, "a later attempt is on its way");

        let (attempt, _) = send(&mut keys, at(5_000));
        keys.failed(attempt, at(5_000));
        let (attempt, again) = send(&mut keys, at(5_600));
        assert_eq!(again, first);
        keys.failed(attempt, at(5_600));
        assert_ne!(send(&mut keys, at(6_201)).1, first);
        assert_eq!(keys.0.len(), 1);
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
        assert!(!keys.settle("t-1", std::slice::from_ref(&posted), "Thanks!"));
        keys.failed(attempt, at(2));
        for (ticket_id, other) in [
            ("t-1", old),
            ("t-1", message("m-3", "customer", "Thanks!", at(1))),
            ("t-1", message("m-3", "team", "Thanks", at(1))),
            ("t-1", message("m-3", "team", "Thanks!", at(-61))),
            ("t-2", posted.clone()),
        ] {
            assert!(!keys.settle(ticket_id, &[other], "Thanks!"));
        }
        assert_eq!(keys.0.len(), 1);
        assert!(keys.settle("t-1", &[posted], "Thanks!"));
        assert!(keys.0.is_empty());
    }
}
