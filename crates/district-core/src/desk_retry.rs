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

use district_model::DeskTicketDraft;
use uuid::Uuid;

use crate::model::Ticket;

/// How many are kept: every one holds its whole text, and only the newest are
/// likely to be sent again.
const KEPT: usize = 16;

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
}

/// The open workspace's unconfirmed desk writes, the oldest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct DeskRetryKeys(Vec<Unconfirmed>);

impl DeskRetryKeys {
    /// The key to send `write` with, as `attempt`: the one its earlier attempts
    /// had, or a new one.
    pub(crate) fn key(&mut self, write: DeskWrite, attempt: Ticket) -> String {
        if let Some(held) = self.0.iter_mut().find(|held| held.write == write) {
            held.attempt = attempt;
            return held.key.clone();
        }
        let key = Uuid::new_v4().to_string();
        if self.0.len() == KEPT {
            self.0.remove(0);
        }
        self.0.push(Unconfirmed {
            write,
            key: key.clone(),
            attempt,
        });
        key
    }

    /// `attempt` landed, so the next write is new even when it says the same.
    /// An earlier attempt landing changes nothing: the latest is still on its
    /// way with the same key, and its answer can yet be lost.
    pub(crate) fn landed(&mut self, attempt: Ticket) {
        self.0.retain(|held| held.attempt != attempt);
    }
}
