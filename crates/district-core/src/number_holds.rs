// SPDX-FileCopyrightText: Distronode Corporation
//
// SPDX-License-Identifier: Apache-2.0

//! The number writes held back because one may already have happened: its
//! answer was lost, and doing it again costs something or cannot be undone.
//!
//! What is held back is the one number, trunk or filing it was about, never the
//! others. A read of what the service holds, asked for after the answer was
//! lost, opens it again; a read that fails does not. The two messaging filings
//! and the lookup have no read, so the same filing and the same number stay
//! held back while the workspace is open.

use std::collections::BTreeSet;

use crate::number_admin::{NumberCall, TollFreeForm};
use crate::text::l;
use district_l10n::numbers_strings as ns;

/// One write that is held back.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Hold {
    /// Anything done to this number: its release was lost, or it was released
    /// and the numbers were not read since.
    Number(String),
    /// Creating a SIP trunk.
    SipTrunk,
    /// Turning the one-time passcode sender on or off.
    Verify,
    /// Filing the A2P 10DLC registration.
    A2p,
    /// Filing the toll-free verification of this number.
    TollFree(String),
    /// Looking this number up.
    Lookup(String),
}

impl Hold {
    /// Filing the toll-free verification `form` is for. A number is the same
    /// however it was written.
    pub(crate) fn toll_free(form: &TollFreeForm) -> Self {
        Self::TollFree(digits(&form.phone_number))
    }

    /// Looking up `number`.
    pub(crate) fn lookup(number: &str) -> Self {
        Self::Lookup(digits(number))
    }

    /// The read that says how it went, or `None` when there is none.
    fn read(&self) -> Option<HoldRead> {
        match self {
            Self::Number(_) => Some(HoldRead::Numbers),
            Self::SipTrunk => Some(HoldRead::SipTrunks),
            Self::Verify => Some(HoldRead::Verify),
            Self::A2p | Self::TollFree(_) | Self::Lookup(_) => None,
        }
    }
}

/// `number`'s digits.
fn digits(number: &str) -> String {
    number.chars().filter(char::is_ascii_digit).collect()
}

/// A read that opens what is held back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HoldRead {
    /// The numbers held.
    Numbers,
    /// The SIP trunks.
    SipTrunks,
    /// The one-time passcode sender.
    Verify,
}

/// The number writes held back. See [`SignedIn::number_holds`](crate::SignedIn::number_holds).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NumberHolds {
    held: BTreeSet<Hold>,
    /// Those the read on its way is for: held back before it was asked. One held
    /// back since is not in it, because that read may be older than the write.
    asked: BTreeSet<Hold>,
    /// The write to a number on its way, or the last one, as it was sent. The
    /// confirmation it came from may be gone when its answer lands.
    pub(crate) number_sent: Option<NumberCall>,
    /// The carrier account's write on its way, or the last one.
    pub(crate) carrier: Option<Hold>,
    /// That write as it was sent. Its form may be edited before the answer.
    pub(crate) carrier_sent: Option<NumberCall>,
    /// The lookup on its way, or the last one.
    pub(crate) lookup: Option<Hold>,
}

impl NumberHolds {
    /// Whether nothing may be done to `phone_number` until the numbers are read
    /// again.
    pub fn number(&self, phone_number: &str) -> bool {
        self.held.contains(&Hold::Number(phone_number.to_owned()))
    }

    /// Whether no SIP trunk may be created until the trunks are read again.
    pub fn sip_trunk(&self) -> bool {
        self.held.contains(&Hold::SipTrunk)
    }

    /// Whether the passcode sender may not be turned on or off until it is read
    /// again.
    pub fn verify(&self) -> bool {
        self.held.contains(&Hold::Verify)
    }

    /// Whether the A2P 10DLC registration may not be filed again.
    pub fn a2p(&self) -> bool {
        self.held.contains(&Hold::A2p)
    }

    /// Whether the verification typed in `form` may not be filed again: one for
    /// the same number may have been.
    pub fn toll_free(&self, form: &TollFreeForm) -> bool {
        self.held.contains(&Hold::toll_free(form))
    }

    /// Whether `phone_number` may not be looked up again.
    pub fn lookup(&self, phone_number: &str) -> bool {
        self.held.contains(&Hold::lookup(phone_number))
    }

    /// The sentence saying why a control is not offered, for one that is `held`
    /// back.
    pub fn note(held: bool) -> Option<&'static str> {
        held.then(|| ns::numbers_write_unrepeatable(l()))
    }

    pub(crate) fn holds(&self, hold: &Hold) -> bool {
        self.held.contains(hold)
    }

    pub(crate) fn hold(&mut self, hold: Option<Hold>) {
        self.held.extend(hold);
    }

    /// `read` was asked for: what is held back now is what it can open.
    pub(crate) fn asked(&mut self, read: HoldRead) {
        self.asked.retain(|hold| hold.read() != Some(read));
        self.asked.extend(
            self.held
                .iter()
                .filter(|hold| hold.read() == Some(read))
                .cloned(),
        );
    }

    /// The numbers were read: opens what that read was asked for. With `whole`
    /// false a carrier did not answer, so a number `listed` does not name stays
    /// held back: the list proves nothing about it.
    pub(crate) fn numbers_landed(&mut self, whole: bool, listed: impl Fn(&str) -> bool) {
        if !whole {
            self.asked
                .retain(|hold| !matches!(hold, Hold::Number(number) if !listed(number)));
        }
        self.landed(HoldRead::Numbers);
    }

    /// `read` landed: opens what it was asked for.
    pub(crate) fn landed(&mut self, read: HoldRead) {
        self.held
            .retain(|hold| hold.read() != Some(read) || !self.asked.contains(hold));
        self.asked.retain(|hold| hold.read() != Some(read));
    }
}
