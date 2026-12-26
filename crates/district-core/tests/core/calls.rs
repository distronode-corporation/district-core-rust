// SPDX-FileCopyrightText: Distronode Corporation
//
// SPDX-License-Identifier: Apache-2.0

//! The call log with its paging, and one call with its transcript.

use district_api::{ApiError, ErrorDetail};
use district_core::l10n::{Locale, with_locale};
use district_core::{
    CALL_PAGE_SIZE, CallDetailScreen, CallLog, CallRows, CallView, CallsEvent, Effect, Event,
    FailureText, Model, Route, TranscriptView, call_duration_label, call_from, caller_label,
};
use district_live::{LiveUpdate, WorkspaceUpdate};
use district_model::{
    CallDetailResponse, CallSummary, CallTranscriptResponse, TelemetryEnvelope, TelemetryEventType,
};
use jiff::{SignedDuration, Timestamp};
use serde_json::json;

use crate::support::{
    AGENCY, VIEWER, fixture, last_ticket, loaded, server_error, signed_in, ticket,
};

const ANSWERED: &str = "call_contract_answered";

fn log(model: &Model) -> &CallLog {
    &signed_in(model).calls
}

fn rows(model: &Model) -> &CallRows {
    match log(model) {
        CallLog::Ready(rows) => rows,
        other => panic!("no log: {other:?}"),
    }
}

fn ids(model: &Model) -> Vec<&str> {
    rows(model).calls.iter().map(|c| c.id.as_str()).collect()
}

fn call(id: &str) -> CallSummary {
    CallSummary {
        id: id.to_owned(),
        ..fixture::<Vec<CallSummary>>("district-calls.json").remove(0)
    }
}

fn calls(prefix: &str, count: usize) -> Vec<CallSummary> {
    (0..count).map(|n| call(&format!("{prefix}{n}"))).collect()
}

fn load_more(model: &mut Model) -> Vec<Effect> {
    model.update(Event::Calls(CallsEvent::LoadMore))
}

fn offset(effects: &[Effect]) -> (u32, u32) {
    match effects {
        [Effect::LoadCalls { limit, offset, .. }] => (*limit, *offset),
        other => panic!("{other:?}"),
    }
}

/// On the call log, with `page` as its first page.
fn on_log(page: Vec<CallSummary>) -> Model {
    let (mut model, _) = loaded(AGENCY, "agency");
    let effects = model.update(Event::Navigate(Route::Calls));
    assert_eq!(offset(&effects), (CALL_PAGE_SIZE, 0));
    model.update(Event::CallsLoaded {
        ticket: last_ticket(&effects),
        result: Ok(page),
    });
    model
}

fn detail(model: &Model) -> &CallDetailScreen {
    signed_in(model).call.as_ref().expect("a call is open")
}

fn open_call(model: &mut Model, call_id: &str) -> Vec<Effect> {
    model.update(Event::Navigate(Route::CallDetail {
        call_id: call_id.to_owned(),
    }))
}

// The log.

#[test]
fn a_short_first_page_is_the_whole_log() {
    let model = on_log(fixture("district-calls.json"));
    assert_eq!(ids(&model).len(), 5);
    let rows = rows(&model);
    assert!(rows.paging.end_reached && !rows.paging.can_load_more());
    assert!(!rows.paging.refreshing);
    let mut model = model;
    assert!(load_more(&mut model).is_empty());
    assert_eq!(CallLog::EMPTY_TITLE, "No calls yet");
    assert!(CallLog::EMPTY_BODY.starts_with("Calls"));
    assert_eq!(CallLog::FAILED_TITLE, "Could not load the call log");
}

/// The offset moves by the rows the service sent, not the rows kept, and a row
/// that a new call pushed onto the next page is shown once.
#[test]
fn pages_are_read_one_at_a_time_and_merged_by_id() {
    let mut model = on_log(calls("c", 25));
    assert!(rows(&model).paging.can_load_more());
    let effects = load_more(&mut model);
    assert_eq!(offset(&effects), (CALL_PAGE_SIZE, 25));
    assert!(rows(&model).paging.loading_more);
    assert!(load_more(&mut model).is_empty(), "one page at a time");

    let mut next = vec![call("c24")];
    next.extend(calls("d", 24));
    model.update(Event::CallsLoaded {
        ticket: last_ticket(&effects),
        result: Ok(next),
    });
    assert_eq!(ids(&model).len(), 49);
    assert!(!rows(&model).paging.loading_more && !rows(&model).paging.end_reached);
    let effects = load_more(&mut model);
    assert_eq!(offset(&effects), (CALL_PAGE_SIZE, 50));
    model.update(Event::CallsLoaded {
        ticket: last_ticket(&effects),
        result: Ok(calls("e", 3)),
    });
    assert_eq!(ids(&model).len(), 52);
    assert!(rows(&model).paging.end_reached);
}

#[test]
fn a_page_that_fails_keeps_the_log_and_can_be_asked_for_again() {
    let mut model = on_log(calls("c", 25));
    let effects = load_more(&mut model);
    model.update(Event::CallsLoaded {
        ticket: last_ticket(&effects),
        result: Err(server_error()),
    });
    let rows = rows(&model);
    assert_eq!(rows.calls.len(), 25);
    assert_eq!(
        rows.paging.more_failure,
        Some(FailureText::from_api_error(&server_error()))
    );
    assert!(rows.paging.can_load_more());
    load_more(&mut model);
    assert_eq!(self::rows(&model).paging.more_failure, None);
}

/// A failure is never an empty log: the first read's failure is the screen,
/// a later one sits beside the log.
#[test]
fn a_failed_read_says_so_and_a_failed_refresh_keeps_the_log() {
    let (mut model, _) = loaded(AGENCY, "agency");
    let effects = model.update(Event::Navigate(Route::Calls));
    assert_eq!(*log(&model), CallLog::Loading);
    model.update(Event::CallsLoaded {
        ticket: last_ticket(&effects),
        result: Err(server_error()),
    });
    assert_eq!(
        *log(&model),
        CallLog::Failed(FailureText::from_api_error(&server_error()))
    );
    let effects = model.update(Event::Refresh);
    model.update(Event::CallsLoaded {
        ticket: last_ticket(&effects),
        result: Ok(fixture("district-calls.json")),
    });
    let effects = model.update(Event::Refresh);
    assert!(rows(&model).paging.refreshing);
    model.update(Event::CallsLoaded {
        ticket: last_ticket(&effects),
        result: Err(server_error()),
    });
    let rows = rows(&model);
    assert_eq!(rows.calls.len(), 5);
    assert!(!rows.paging.refreshing);
    assert!(rows.paging.refresh_failure.is_some());
}

/// Reading the newest page again puts new calls on top and the service's fresh
/// copy of a call in place of the old, and keeps the older pages.
#[test]
fn the_newest_page_again_merges_on_top() {
    let mut model = on_log(calls("c", 25));
    let effects = load_more(&mut model);
    model.update(Event::CallsLoaded {
        ticket: last_ticket(&effects),
        result: Ok(calls("d", 10)),
    });
    assert!(rows(&model).paging.end_reached);

    // Visiting again reads the newest page.
    model.update(Event::Navigate(Route::Inbox));
    let effects = model.update(Event::Navigate(Route::Calls));
    let mut fresh = vec![call("new")];
    let mut changed = call("c0");
    changed.status = "completed".to_owned();
    fresh.push(changed);
    fresh.extend(calls("c", 25).into_iter().skip(1).take(23));
    model.update(Event::CallsLoaded {
        ticket: last_ticket(&effects),
        result: Ok(fresh),
    });
    let rows = rows(&model);
    assert_eq!(rows.calls.len(), 36);
    assert_eq!(&ids(&model)[..3], ["new", "c0", "c1"]);
    assert!(ids(&model).contains(&"d9"));
    assert_eq!(rows.calls[1].status, "completed");
    // A full newest page means the end is no longer known.
    assert!(!rows.paging.end_reached);
    assert_eq!(rows.paging.refresh_failure, None);
}

/// A short newest page says nothing about the end while older pages are still
/// unread: the log keeps them on offer.
#[test]
fn a_short_newest_page_does_not_end_a_log_with_pages_left_to_read() {
    let mut model = on_log(calls("c", 25));
    assert!(!rows(&model).paging.end_reached);
    let effects = model.update(Event::Refresh);
    model.update(Event::CallsLoaded {
        ticket: last_ticket(&effects),
        result: Ok(calls("c", 3)),
    });
    let rows = rows(&model);
    assert_eq!(rows.calls.len(), 25);
    assert!(!rows.paging.end_reached);
    assert!(rows.paging.can_load_more());
}

/// A French row whose minutes the service wrote as negative cannot be read,
/// so it shows the service's own text.
#[test]
fn a_negative_length_in_french_is_shown_as_the_service_wrote_it() {
    let row = CallSummary {
        duration: "-1m 5s".to_owned(),
        duration_raw: None,
        ..call("c0")
    };
    assert_eq!(
        with_locale(Locale::FrCa, || call_duration_label(&row)),
        "-1m 5s"
    );
}

/// More calls came in than a page holds: the log starts again from the newest
/// page rather than leave a gap, and a page asked for before is dropped.
#[test]
fn a_newest_page_sharing_nothing_starts_the_log_again() {
    let mut model = on_log(calls("c", 25));
    let more = last_ticket(&load_more(&mut model));
    let effects = model.update(Event::Refresh);
    model.update(Event::CallsLoaded {
        ticket: last_ticket(&effects),
        result: Ok(calls("z", 25)),
    });
    assert_eq!(ids(&model).len(), 25);
    assert_eq!(ids(&model)[0], "z0");
    assert!(!rows(&model).paging.loading_more);
    assert!(
        model
            .update(Event::CallsLoaded {
                ticket: more,
                result: Ok(calls("q", 25)),
            })
            .is_empty()
    );
    assert_eq!(ids(&model).len(), 25);
}

#[test]
fn a_viewer_reads_the_log_too() {
    let (mut model, _) = loaded(VIEWER, "viewer");
    let effects = model.update(Event::Navigate(Route::Calls));
    assert_eq!(offset(&effects), (CALL_PAGE_SIZE, 0));
}

// The calls in progress.

/// A call that started `minutes` ago.
fn started(id: &str, status: &str, minutes: i64) -> CallSummary {
    CallSummary {
        status: status.to_owned(),
        created_at: (Timestamp::now() - SignedDuration::from_mins(minutes)).to_string(),
        ..call(id)
    }
}

/// `count` calls that ended lately.
fn ended(prefix: &str, count: usize) -> Vec<CallSummary> {
    (0..count)
        .map(|n| started(&format!("{prefix}{n}"), "completed", 60))
        .collect()
}

fn in_progress(model: &Model) -> Vec<&str> {
    let live = signed_in(model).live_calls();
    live.iter().map(|call| call.id.as_str()).collect()
}

fn page(model: &mut Model, effects: &[Effect], page: Vec<CallSummary>) -> Vec<Effect> {
    model.update(Event::CallsLoaded {
        ticket: last_ticket(effects),
        result: Ok(page),
    })
}

fn call_event(model: &mut Model, event_type: TelemetryEventType, id: &str) -> Vec<Effect> {
    model.update(Event::Live(WorkspaceUpdate {
        workspace_id: AGENCY.to_owned(),
        update: LiveUpdate::Event(TelemetryEnvelope {
            workspace_id: AGENCY.to_owned(),
            call_id: id.to_owned(),
            event_type,
            data: json!({}),
            timestamp: "2026-09-26T14:30:00.000Z".to_owned(),
        }),
    }))
}

/// Opens the log with `newest` as its first page: the model, and the read of
/// the pages under it.
fn on_busy_log(newest: Vec<CallSummary>) -> (Model, Vec<Effect>) {
    let (mut model, _) = loaded(AGENCY, "agency");
    let effects = model.update(Event::Navigate(Route::Calls));
    let effects = page(&mut model, &effects, newest);
    (model, effects)
}

/// The pages under the newest one are read until one reaches past any call in
/// progress, and a call found there is listed though the log ends above it.
#[test]
fn a_call_in_progress_further_down_than_the_log_is_listed() {
    let mut newest = ended("a", 24);
    newest.insert(3, started("top", "in-progress", 1));
    let (mut model, effects) = on_busy_log(newest);
    assert_eq!(in_progress(&model), ["top"], "at once");
    assert_eq!(offset(&effects), (100, 25));
    let mut second = ended("b", 99);
    second.push(started("deep", "in-progress", 200));
    let effects = page(&mut model, &effects, second);
    assert_eq!(offset(&effects), (100, 125));
    assert_eq!(in_progress(&model), ["top", "deep"], "before the end");
    let mut third = ended("c", 99);
    third.push(started("old", "completed", 5 * 60));
    assert!(page(&mut model, &effects, third).is_empty());
    assert_eq!(in_progress(&model), ["top", "deep"]);
    assert_eq!(ids(&model).len(), 25, "the log is as it was");
}

/// A call that rings is listed with those in progress, on the newest page and
/// under it, until it is over.
#[test]
fn a_ringing_call_is_in_progress() {
    let mut newest = ended("a", 24);
    newest.insert(0, started("top", "ringing", 0));
    let (mut model, effects) = on_busy_log(newest);
    assert_eq!(in_progress(&model), ["top"]);
    let mut under = vec![started("deep", "ringing", 1)];
    under.push(started("missed", "no-answer", 1));
    page(&mut model, &effects, under);
    assert_eq!(in_progress(&model), ["top", "deep"]);
    call_event(&mut model, TelemetryEventType::CallEnded, "top");
    assert_eq!(in_progress(&model), ["deep"]);
}

/// A short page is the last one, and no more than ten are read. A time that
/// cannot be read does not end the read.
#[test]
fn the_read_of_the_calls_in_progress_ends() {
    let (mut model, mut effects) = on_busy_log(ended("a", 25));
    assert!(page(&mut model, &effects, ended("b", 99)).is_empty());

    effects = model.update(Event::Refresh);
    effects = page(&mut model, &effects, ended("a", 25));
    for n in 0..8 {
        let mut full = ended(&format!("p{n}-"), 100);
        full[99].created_at = "today".to_owned();
        effects = page(&mut model, &effects, full);
        assert_eq!(offset(&effects), (100, 125 + 100 * n));
    }
    let mut last = ended("z", 99);
    last.push(started("deep", "in-progress", 100));
    assert!(page(&mut model, &effects, last).is_empty());
    assert_eq!(in_progress(&model), ["deep"]);
}

/// A call that ends further down leaves the list, at once with its event and
/// otherwise with the next read, and the log's own row follows.
#[test]
fn a_call_that_ends_further_down_leaves_the_list() {
    let deep = |status: &str| {
        let mut rows = ended("b", 47);
        rows.push(started("one", status, 100));
        rows.push(started("two", status, 100));
        rows
    };
    let (mut model, effects) = on_busy_log(ended("a", 25));
    page(&mut model, &effects, deep("in-progress"));
    let effects = load_more(&mut model);
    page(&mut model, &effects, deep("in-progress")[24..].to_vec());
    assert_eq!(in_progress(&model), ["one", "two"]);

    let effects = call_event(&mut model, TelemetryEventType::CallEnded, "one");
    assert_eq!(in_progress(&model), ["two"]);
    let effects = page(&mut model, &effects, ended("a", 25));
    assert_eq!(offset(&effects), (100, 25));
    // Read before the first one's end was stored: it stays off the list.
    let mut late = deep("completed");
    late[47].status = "in-progress".to_owned();
    page(&mut model, &effects, late);
    assert!(in_progress(&model).is_empty());
    let held = rows(&model).calls.iter().find(|row| row.id == "two");
    assert_eq!(held.unwrap().status, "completed");
}

/// A page asked for before a call ended does not bring it back, neither in the
/// log nor from the page above it.
#[test]
fn an_older_copy_of_a_call_does_not_undo_its_end() {
    let (mut model, reading) = on_busy_log(ended("a", 25));
    let effects = load_more(&mut model);
    page(&mut model, &effects, vec![started("one", "completed", 100)]);
    assert!(in_progress(&model).is_empty());
    let mut late = ended("b", 98);
    late.push(started("one", "in-progress", 100));
    late.push(started("two", "in-progress", 100));
    let effects = page(&mut model, &reading, late);
    let held = rows(&model).calls.iter().find(|row| row.id == "one");
    assert_eq!(held.unwrap().status, "completed");

    // Calls that came meanwhile pushed "two" onto the next page as well.
    let mut next = vec![started("two", "no-answer", 100)];
    next.extend(ended("c", 3));
    assert_eq!(in_progress(&model), ["two"]);
    page(&mut model, &effects, next);
    assert!(in_progress(&model).is_empty());
}

/// An update that says how a call ended takes it off the list at once. Any
/// other update does not.
#[test]
fn an_update_that_ends_a_call_takes_it_off_the_list() {
    let mut newest = ended("a", 2);
    newest.insert(0, started("top", "ringing", 0));
    let (mut model, _) = on_busy_log(newest);
    let update = |status: serde_json::Value| {
        Event::Live(WorkspaceUpdate {
            workspace_id: AGENCY.to_owned(),
            update: LiveUpdate::Event(TelemetryEnvelope {
                workspace_id: AGENCY.to_owned(),
                call_id: "top".to_owned(),
                event_type: TelemetryEventType::CallUpdated,
                data: status,
                timestamp: "2026-09-26T14:30:00.000Z".to_owned(),
            }),
        })
    };
    for goes_on in [
        json!({}),
        json!({ "status": "initiated" }),
        json!({ "status": "in-progress" }),
    ] {
        model.update(update(goes_on));
        assert_eq!(in_progress(&model), ["top"]);
    }
    model.update(update(json!({ "status": "no-answer" })));
    assert!(in_progress(&model).is_empty());
}

/// The newest page can answer after a page under it that was asked for later.
/// A call that ended in between stays over in the log.
#[test]
fn a_late_newest_page_does_not_undo_a_calls_end() {
    let mut newest = ended("a", 24);
    newest.push(started("one", "in-progress", 100));
    let (mut model, reading) = on_busy_log(newest.clone());
    let late = model.update(Event::Refresh);
    page(&mut model, &reading, vec![started("one", "completed", 100)]);
    page(&mut model, &late, newest);
    let held = rows(&model).calls.iter().find(|row| row.id == "one");
    assert_eq!(held.unwrap().status, "completed");
    assert_eq!(ids(&model).len(), 25);
    assert!(in_progress(&model).is_empty());
}

/// The read of the pages failed. A call in progress that the log then shows
/// further down is listed, in its place, but none that ended or is too old.
#[test]
fn a_call_in_progress_found_by_reading_on_is_listed() {
    let mut newest = ended("a", 24);
    newest.insert(0, started("top", "in-progress", 1));
    let (mut model, effects) = on_busy_log(newest);
    let mut known = vec![started("deep", "in-progress", 200)];
    known.extend(ended("b", 99));
    let effects = page(&mut model, &effects, known);
    model.update(Event::CallsLoaded {
        ticket: last_ticket(&effects),
        result: Err(server_error()),
    });
    call_event(&mut model, TelemetryEventType::CallEnded, "gone");
    let effects = load_more(&mut model);
    let more = vec![
        started("found", "ringing", 100),
        started("gone", "in-progress", 101),
        started("deep", "in-progress", 200),
        started("last", "in-progress", 201),
        started("old", "in-progress", 5 * 60),
    ];
    page(&mut model, &effects, more);
    assert_eq!(in_progress(&model), ["top", "found", "deep", "last"]);
}

/// A call in progress found by reading on, while a read sent before it began is
/// on its way: that read does not have it, and takes it off the list neither
/// half done nor at its end. It keeps its place among the calls found there.
#[test]
fn a_read_sent_before_a_call_began_does_not_take_it_off_the_list() {
    let (mut model, reading) = on_busy_log(ended("a", 25));
    let effects = load_more(&mut model);
    page(
        &mut model,
        &effects,
        vec![started("found", "in-progress", 100)],
    );
    assert_eq!(in_progress(&model), ["found"]);
    let mut under = ended("b", 99);
    under.push(started("deep", "in-progress", 200));
    let effects = page(&mut model, &reading, under);
    assert_eq!(in_progress(&model), ["found", "deep"], "half done");
    assert!(page(&mut model, &effects, ended("c", 3)).is_empty());
    assert_eq!(in_progress(&model), ["found", "deep"], "at its end");

    let effects = model.update(Event::Refresh);
    let effects = page(&mut model, &effects, ended("a", 25));
    page(
        &mut model,
        &effects,
        vec![started("found", "completed", 100)],
    );
    assert_eq!(in_progress(&model), ["deep"], "a read that has it as over");
}

/// More calls than are read at most: a call known from before stays listed when
/// the read does not get to it, until it is too old to be in progress.
#[test]
fn a_read_cut_short_keeps_the_calls_it_did_not_reach() {
    let (mut model, effects) = on_busy_log(ended("a", 25));
    let under = vec![
        started("deep", "in-progress", 200),
        started("old", "in-progress", 5 * 60),
    ];
    page(&mut model, &effects, under);
    assert_eq!(in_progress(&model), ["deep", "old"]);
    let effects = model.update(Event::Refresh);
    let mut effects = page(&mut model, &effects, ended("n", 25));
    for n in 0..9 {
        effects = page(&mut model, &effects, ended(&format!("p{n}-"), 100));
    }
    assert!(effects.is_empty());
    assert_eq!(in_progress(&model), ["deep"]);
}

/// A page that fails takes no call off the list, and the next read of the log
/// asks again.
#[test]
fn a_failed_page_keeps_the_calls_in_progress() {
    let deep = || vec![started("deep", "in-progress", 100)];
    let (mut model, effects) = on_busy_log(ended("a", 25));
    page(&mut model, &effects, deep());
    let effects = model.update(Event::Refresh);
    let mut newest = ended("a", 24);
    newest.insert(0, started("top", "in-progress", 1));
    let effects = page(&mut model, &effects, newest);
    assert_eq!(in_progress(&model), ["top", "deep"]);
    let failed = model.update(Event::CallsLoaded {
        ticket: last_ticket(&effects),
        result: Err(server_error()),
    });
    assert!(failed.is_empty());
    assert_eq!(in_progress(&model), ["top", "deep"]);
    assert_eq!(rows(&model).paging.more_failure, None);
}

/// While the pages are read, a call that changes does not start the read again:
/// one more follows it, and what the newest page says counts at once.
#[test]
fn a_change_during_the_read_is_followed_by_one_more() {
    let (mut model, reading) = on_busy_log(ended("a", 25));
    for _ in 0..2 {
        let newest = call_event(&mut model, TelemetryEventType::CallStarted, "top");
        let mut rows = ended("a", 24);
        rows.insert(0, started("top", "in-progress", 0));
        assert!(page(&mut model, &newest, rows).is_empty());
        assert_eq!(in_progress(&model), ["top"]);
    }
    let effects = page(&mut model, &reading, ended("b", 3));
    assert_eq!(offset(&effects), (100, 25));
    assert_eq!(in_progress(&model), ["top"]);
    assert!(page(&mut model, &effects, ended("b", 3)).is_empty());
}

/// On another screen a call that changes reads the newest page only.
#[test]
fn the_pages_are_not_read_while_the_calls_do_not_show() {
    let (mut model, effects) = on_busy_log(ended("a", 25));
    page(&mut model, &effects, ended("b", 3));
    model.update(Event::Navigate(Route::Inbox));
    let effects = call_event(&mut model, TelemetryEventType::CallStarted, "top");
    let mut newest = ended("a", 24);
    newest.insert(0, started("top", "in-progress", 0));
    assert!(page(&mut model, &effects, newest).is_empty());
    assert_eq!(in_progress(&model), ["top"]);
}

/// Leaving the calls ends the read of the pages: the one on its way still
/// counts, and no other is asked for. Coming back reads them all.
#[test]
fn the_pages_are_read_no_further_once_the_calls_are_left() {
    let deep = || {
        let mut rows = ended("b", 99);
        rows.push(started("deep", "in-progress", 100));
        rows
    };
    let (mut model, effects) = on_busy_log(ended("a", 25));
    // A read is due after the one under way, too.
    let again = call_event(&mut model, TelemetryEventType::CallStarted, "top");
    assert!(page(&mut model, &again, ended("a", 25)).is_empty());
    model.update(Event::Navigate(Route::Inbox));
    assert!(page(&mut model, &effects, deep()).is_empty());
    assert_eq!(in_progress(&model), ["deep"]);

    let effects = model.update(Event::Navigate(Route::Calls));
    let effects = page(&mut model, &effects, ended("a", 25));
    assert_eq!(offset(&effects), (100, 25));
    let effects = page(&mut model, &effects, deep());
    assert_eq!(offset(&effects), (100, 125), "read on while they show");
    model.update(Event::Navigate(Route::Inbox));
    // The last page: with it the read is whole, wherever the user is.
    assert!(page(&mut model, &effects, ended("c", 3)).is_empty());
    assert_eq!(in_progress(&model), ["deep"]);
}

/// Back on the calls, the pages left unread are read, whatever left them so.
#[test]
fn going_back_to_the_calls_reads_the_pages_left_unread() {
    let read_again = |model: &mut Model| {
        let effects = model.update(Event::Back);
        assert_eq!(offset(&effects), (25, 0), "from the newest");
        let effects = page(model, &effects, ended("a", 25));
        assert_eq!(offset(&effects), (100, 25));
        effects
    };
    let (mut model, reading) = on_busy_log(ended("a", 25));
    // Left with a page on its way, and more under it.
    model.update(Event::Navigate(Route::Dialer));
    assert!(page(&mut model, &reading, ended("b", 100)).is_empty());
    let reading = read_again(&mut model);

    // Left with another read due after this one, which was the last page.
    let again = call_event(&mut model, TelemetryEventType::CallStarted, "top");
    page(&mut model, &again, ended("a", 25));
    model.update(Event::Navigate(Route::Dialer));
    assert!(page(&mut model, &reading, ended("b", 3)).is_empty());
    let reading = read_again(&mut model);

    // A call changed on the other screen.
    page(&mut model, &reading, ended("b", 3));
    model.update(Event::Navigate(Route::Dialer));
    let changed = call_event(&mut model, TelemetryEventType::CallStarted, "top");
    assert!(page(&mut model, &changed, ended("a", 25)).is_empty());
    let reading = read_again(&mut model);

    // A page that failed.
    model.update(Event::Navigate(Route::Dialer));
    model.update(Event::CallsLoaded {
        ticket: last_ticket(&reading),
        result: Err(server_error()),
    });
    let reading = read_again(&mut model);

    // All of them read: nothing is asked again.
    page(&mut model, &reading, ended("b", 3));
    model.update(Event::Navigate(Route::Dialer));
    assert!(model.update(Event::Back).is_empty());
}

/// A caller nobody knows is not named by the service's stand-in, but a contact
/// with that name is.
#[test]
fn a_caller_without_a_number_is_unknown() {
    let named = |number: &str, from: &str| CallSummary {
        number: number.to_owned(),
        from: Some(from.to_owned()),
        ..call("c")
    };
    for stand_in in [
        "Inbound SIP Caller",
        "Outbound Campaign Caller",
        "anonymous",
        "Restricted",
        "Unknown",
        "PRIVATE",
        "unavailable",
        "withheld",
        " blocked ",
    ] {
        let nobody = named(stand_in, stand_in);
        assert_eq!(caller_label(&nobody), "Unknown");
        assert_eq!(call_from(&nobody), None);
        with_locale(Locale::FrCa, || {
            assert_eq!(caller_label(&nobody), "Inconnu");
            let contact = named(stand_in, "+14165550191");
            // "Unknown" is also the service's word for a name it does not have.
            let title = if stand_in == "Unknown" {
                "Inconnu"
            } else {
                stand_in
            };
            assert_eq!(caller_label(&contact), title);
            assert_eq!(call_from(&contact), Some("+14165550191"));
        });
    }
    assert_eq!(caller_label(&named("", "")), "Unknown");
    assert_eq!(caller_label(&named("Unknown", "")), "Unknown");
    let number = named("+14165550191", "+14165550191");
    assert_eq!(caller_label(&number), "+1 416 555 0191");
    assert_eq!(call_from(&number), Some("+14165550191"));
    assert_eq!(call_from(&named("Unknown", " ")), None);
    assert_eq!(caller_label(&named("Ana", "+14165550191")), "Ana");
    let company = named("Private Bank", "Private Bank");
    assert_eq!(caller_label(&company), "Private Bank");
}

// One call.

#[test]
fn opening_a_call_reads_it_and_its_transcript() {
    let mut model = on_log(fixture("district-calls.json"));
    let effects = open_call(&mut model, ANSWERED);
    let [
        Effect::LoadCall { call_id, .. },
        Effect::LoadTranscript {
            call_id: transcript_of,
            ..
        },
    ] = effects.as_slice()
    else {
        panic!("{effects:?}");
    };
    assert_eq!(
        (call_id.as_str(), transcript_of.as_str()),
        (ANSWERED, ANSWERED)
    );
    assert_eq!(detail(&model).call, CallView::Loading);
    assert_eq!(detail(&model).transcript, TranscriptView::Loading);

    model.update(Event::CallLoaded {
        ticket: ticket(&effects[0]),
        result: Ok(fixture("district-call-detail.json")),
    });
    model.update(Event::TranscriptLoaded {
        ticket: ticket(&effects[1]),
        result: Ok(fixture("district-call-transcript.json")),
    });
    let CallView::Ready(call) = &detail(&model).call else {
        panic!("{:?}", detail(&model).call);
    };
    assert_eq!(call.id, ANSWERED);
    assert_eq!(
        detail(&model).transcript,
        TranscriptView::Ready(
            "Agent: Good afternoon. Caller: I would like to book an appointment.".to_owned()
        )
    );
    // Back to the log, and the call is gone with its late answers.
    model.update(Event::Back);
    assert_eq!(signed_in(&model).route, Route::Calls);
    assert!(signed_in(&model).call.is_none());
    assert!(
        model
            .update(Event::CallLoaded {
                ticket: ticket(&effects[0]),
                result: Ok(fixture("district-call-detail.json")),
            })
            .is_empty()
    );
}

#[test]
fn a_call_with_no_transcript_says_so() {
    let mut model = on_log(fixture("district-calls.json"));
    let effects = open_call(&mut model, "call_contract_missed");
    model.update(Event::TranscriptLoaded {
        ticket: ticket(&effects[1]),
        result: Ok(CallTranscriptResponse {
            success: true,
            transcript: " \n".to_owned(),
        }),
    });
    assert_eq!(detail(&model).transcript, TranscriptView::Absent);
    assert_eq!(TranscriptView::ABSENT, "No transcript for this call.");
}

/// A 404 is the answer for another workspace's call too, so it says the call
/// could not be found; a success with no call in it is a malformed answer.
#[test]
fn a_call_that_cannot_be_read_says_why() {
    let mut model = on_log(fixture("district-calls.json"));
    let effects = open_call(&mut model, "call_gone");
    let gone = ApiError::NotFound(ErrorDetail::default());
    model.update(Event::CallLoaded {
        ticket: ticket(&effects[0]),
        result: Err(gone.clone()),
    });
    model.update(Event::TranscriptLoaded {
        ticket: ticket(&effects[1]),
        result: Err(gone.clone()),
    });
    let failed = FailureText::from_api_error(&gone);
    assert_eq!(detail(&model).call, CallView::Failed(failed.clone()));
    assert_eq!(detail(&model).transcript, TranscriptView::Failed(failed));

    let effects = model.update(Event::Refresh);
    model.update(Event::CallLoaded {
        ticket: ticket(&effects[0]),
        result: Ok(CallDetailResponse {
            success: true,
            call: None,
        }),
    });
    let CallView::Failed(failure) = &detail(&model).call else {
        panic!("{:?}", detail(&model).call);
    };
    assert!(failure.message.contains("does not understand"));
}

#[test]
fn reading_a_call_again_keeps_it_showing() {
    let mut model = on_log(fixture("district-calls.json"));
    let effects = open_call(&mut model, ANSWERED);
    model.update(Event::CallLoaded {
        ticket: ticket(&effects[0]),
        result: Ok(fixture("district-call-detail.json")),
    });
    model.update(Event::TranscriptLoaded {
        ticket: ticket(&effects[1]),
        result: Ok(fixture("district-call-transcript.json")),
    });
    // Opening the open call again reads it again.
    let effects = open_call(&mut model, ANSWERED);
    assert_eq!(effects.len(), 2);
    model.update(Event::CallLoaded {
        ticket: ticket(&effects[0]),
        result: Err(server_error()),
    });
    model.update(Event::TranscriptLoaded {
        ticket: ticket(&effects[1]),
        result: Err(server_error()),
    });
    let screen = detail(&model);
    assert!(matches!(screen.call, CallView::Ready(_)));
    assert!(matches!(screen.transcript, TranscriptView::Ready(_)));
    assert_eq!(
        screen.refresh_failure,
        Some(FailureText::from_api_error(&server_error()))
    );
    let effects = model.update(Event::Refresh);
    model.update(Event::CallLoaded {
        ticket: ticket(&effects[0]),
        result: Ok(fixture("district-call-detail.json")),
    });
    assert_eq!(detail(&model).refresh_failure, None);
}

#[test]
fn opening_another_call_closes_the_first() {
    let mut model = on_log(fixture("district-calls.json"));
    let first = open_call(&mut model, ANSWERED);
    open_call(&mut model, "call_contract_missed");
    assert_eq!(detail(&model).call_id, "call_contract_missed");
    assert!(
        model
            .update(Event::TranscriptLoaded {
                ticket: ticket(&first[1]),
                result: Ok(fixture("district-call-transcript.json")),
            })
            .is_empty()
    );
    assert_eq!(detail(&model).transcript, TranscriptView::Loading);
}
