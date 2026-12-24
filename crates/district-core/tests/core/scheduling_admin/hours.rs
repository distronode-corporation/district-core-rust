// SPDX-FileCopyrightText: Distronode Corporation
//
// SPDX-License-Identifier: Apache-2.0

//! Working hours: the week and the overrides as read, the week's editor and
//! its save as a difference, and the overrides' editor.

use std::time::Duration;

use district_core::l10n::{Locale, with_locale};
use district_core::scheduling_admin::{
    HoursDialog, HoursEvent, HoursSection, OverrideForm, OverridesEditor, SectionLoad, WeekEditor,
    WriteState, weekday_name,
};
use district_core::{Effect, Event, Model, Route, SchedulingAdminEvent, SchedulingSection, Ticket};
use district_model::{
    SchedulingAdminData, SchedulingAdminRequest, SchedulingAvailabilityOverride,
    SchedulingAvailabilityRule, SchedulingItems, SchedulingOk, SchedulingOverrideDraft,
};

use super::{act, admin, answer, data, done, now, open, refused, sent, ticket_for};
use crate::support::{CLIENT, server_error};

fn section(model: &Model) -> &HoursSection {
    admin(model).hours.as_ref().expect("the hours are open")
}

fn hours(model: &mut Model, event: HoursEvent) -> Vec<Effect> {
    act(model, SchedulingAdminEvent::Hours(event))
}

fn rule(id: &str, day: i64, start: &str, end: &str) -> SchedulingAvailabilityRule {
    SchedulingAvailabilityRule {
        id: id.into(),
        event_type_id: None,
        day_of_week: day,
        start_time: start.into(),
        end_time: end.into(),
    }
}

fn rules() -> Vec<SchedulingAvailabilityRule> {
    vec![
        rule("mon", 1, "09:00", "17:00"),
        rule("tue", 2, "13:00", "17:00"),
        rule("tue-am", 2, "09:00", "12:00"),
        rule("bad", 9, "09:00", "10:00"),
        SchedulingAvailabilityRule {
            event_type_id: Some("et".into()),
            ..rule("own", 3, "10:00", "11:00")
        },
    ]
}

fn day_off(
    id: &str,
    date: &str,
    group: Option<&str>,
    reason: &str,
) -> SchedulingAvailabilityOverride {
    SchedulingAvailabilityOverride {
        id: id.into(),
        date: date.into(),
        is_available: false,
        reason: reason.into(),
        start_time: None,
        end_time: None,
        group_id: group.map(Into::into),
    }
}

fn overrides() -> Vec<SchedulingAvailabilityOverride> {
    vec![
        day_off("past", "2026-09-01", None, "day_off"),
        day_off("x2", "2026-12-25", Some("xmas"), "out_of_office"),
        day_off("x1", "2026-12-24", Some("xmas"), "out_of_office"),
        SchedulingAvailabilityOverride {
            is_available: true,
            reason: "custom_hours".into(),
            start_time: Some("12:00".into()),
            end_time: Some("16:00".into()),
            ..day_off("half", "2026-09-24", None, "custom_hours")
        },
        day_off("today", "2026-09-14", Some(""), "day_off"),
    ]
}

/// The hours open as `role`, read.
fn read(role: &str) -> Model {
    let (mut model, effects) = open(role, SchedulingSection::Hours);
    let replies = [
        (
            SchedulingAdminRequest::Me,
            SchedulingAdminData::Me(data("district-scheduling-me.json")),
        ),
        (
            SchedulingAdminRequest::Rules {
                event_type_id: None,
            },
            SchedulingAdminData::Rules(rules()),
        ),
        (
            SchedulingAdminRequest::Overrides,
            SchedulingAdminData::Overrides(overrides()),
        ),
    ];
    for (request, reply) in replies {
        answer(
            &mut model,
            ticket_for(&effects, |r| *r == request),
            done(reply),
        );
    }
    model
}

#[test]
fn the_week_reads_monday_first_in_the_profiles_zone() {
    let model = read("agency");
    let section = section(&model);
    assert_eq!(section.times_in(), "Times in America/Toronto");
    assert_eq!(
        section.summary(),
        "Mon, 9:00 a.m. to 5:00 p.m.; Tue, 9:00 a.m. to 12:00 p.m., 9:00 a.m. to 10:00 a.m., \
         and 1:00 p.m. to 5:00 p.m.",
        "the web's summary folds a day outside the week in; its grid leaves it out"
    );
    let week = section.week();
    assert_eq!(week.len(), 7);
    assert_eq!(week[0], ("Monday", "9:00 a.m. to 5:00 p.m.".to_owned()));
    assert_eq!(
        week[1].1, "9:00 a.m. to 12:00 p.m., 1:00 p.m. to 5:00 p.m.",
        "a day outside the week is left out of the grid"
    );
    assert_eq!(week[6], ("Sunday", "Not bookable".to_owned()));
    assert_eq!(HoursSection::labels()[0], "Date overrides");
}

#[test]
fn the_overrides_still_to_come_show_a_run_as_one_row() {
    let model = read("agency");
    let rows = section(&model).override_rows(now());
    let shown: Vec<(&str, &str, &str)> = rows
        .iter()
        .map(|r| (r.key.as_str(), r.dates.as_str(), r.hours.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            ("id:today", "Sep 14, 2026", "Unavailable"),
            ("id:half", "Sep 24, 2026", "12:00 p.m. to 4:00 p.m."),
            (
                "group:xmas",
                "Dec 24, 2026 to Dec 25, 2026",
                "Out of office"
            ),
        ]
    );
    assert_eq!(rows[2].days, 2);
    assert!(rows[2].is_run);
    let later = now() + Duration::from_secs(365 * 86_400);
    assert!(section(&model).override_rows(later).is_empty());
}

#[test]
fn without_the_profile_the_hours_read_in_utc_and_failures_stay_in_their_card() {
    let (mut model, effects) = open("agency", SchedulingSection::Hours);
    assert!(section(&model).week().is_empty());
    assert!(section(&model).override_rows(now()).is_empty());
    assert_eq!(section(&model).summary(), "Not bookable on any day yet.");
    for request in [
        SchedulingAdminRequest::Me,
        SchedulingAdminRequest::Rules {
            event_type_id: None,
        },
        SchedulingAdminRequest::Overrides,
    ] {
        answer(
            &mut model,
            ticket_for(&effects, |r| *r == request),
            Err(server_error()),
        );
    }
    let section = section(&model);
    assert_eq!(section.timezone, "UTC");
    assert!(section.rules.failure().is_some() && section.overrides.failure().is_some());
}

fn week(model: &Model) -> &WeekEditor {
    match section(model).dialog.as_ref().expect("an editor") {
        HoursDialog::Week(week) => week,
        other => panic!("{other:?}"),
    }
}

/// The week's editor open, its rules read.
fn week_open() -> Model {
    let mut model = read("agency");
    let effects = hours(&mut model, HoursEvent::OpenWeek);
    assert!(!week(&model).can_save(), "not before the rules are read");
    answer(
        &mut model,
        sent(&effects)[0].0,
        done(SchedulingAdminData::Rules(rules())),
    );
    model
}

fn key(model: &Model, day: usize, index: usize) -> u64 {
    week(model).days[day][index].key
}

#[test]
fn the_week_is_edited_window_by_window_and_checked_before_it_is_sent() {
    let mut model = week_open();
    let days = &week(&model).days;
    assert_eq!(days[1].len(), 2);
    assert_eq!(days[1][0].start, "09:00", "by opening time");
    assert!(week(&model).offers_copy(0) && !week(&model).offers_copy(2));
    assert!(!week(&model).offers_copy(5));
    assert_eq!(WeekEditor::labels()[2], "Add range");
    hours(&mut model, HoursEvent::AddRange { day: 6 });
    hours(&mut model, HoursEvent::AddRange { day: 9 });
    let sunday = key(&model, 6, 0);
    assert_eq!(week(&model).days[6][0].start, "09:00");
    for (value, error) in [
        ("9", "Enter a time as HH:MM."),
        ("18:00", "The end has to be after the start."),
    ] {
        hours(
            &mut model,
            HoursEvent::SetRangeStart {
                day: 6,
                key: sunday,
                value: value.into(),
            },
        );
        assert_eq!(week(&model).errors(6), [Some(error)]);
        assert!(!week(&model).can_save());
        assert!(hours(&mut model, HoursEvent::SaveWeek).is_empty());
    }
    hours(
        &mut model,
        HoursEvent::SetRangeStart {
            day: 6,
            key: sunday,
            value: "10:00".into(),
        },
    );
    hours(
        &mut model,
        HoursEvent::SetRangeEnd {
            day: 6,
            key: sunday,
            value: "14:00".into(),
        },
    );
    hours(&mut model, HoursEvent::AddRange { day: 6 });
    let second = key(&model, 6, 1);
    hours(
        &mut model,
        HoursEvent::SetRangeStart {
            day: 6,
            key: second,
            value: "13:00".into(),
        },
    );
    assert_eq!(
        week(&model).errors(6),
        [None, Some("These hours overlap another range on this day.")]
    );
    hours(
        &mut model,
        HoursEvent::RemoveRange {
            day: 6,
            key: second,
        },
    );
    hours(
        &mut model,
        HoursEvent::RemoveRange {
            day: 9,
            key: second,
        },
    );
    hours(
        &mut model,
        HoursEvent::SetRangeStart {
            day: 9,
            key: sunday,
            value: "x".into(),
        },
    );
    hours(
        &mut model,
        HoursEvent::SetRangeEnd {
            day: 9,
            key: sunday,
            value: "x".into(),
        },
    );
    assert!(week(&model).errors(9).is_empty());
    assert!(week(&model).can_save());
}

/// Saves the open week, answering every step, and returns what it sent.
fn save_week(model: &mut Model) -> Vec<SchedulingAdminRequest> {
    let mut effects = hours(model, HoursEvent::SaveWeek);
    let mut steps = Vec::new();
    loop {
        let requests = sent(&effects);
        let [(ticket, request)] = requests.as_slice() else {
            break;
        };
        steps.push(request.clone());
        effects = answer(
            model,
            *ticket,
            done(SchedulingAdminData::Done(SchedulingOk { ok: true })),
        );
    }
    steps
}

#[test]
fn in_french_the_week_shows_nine_h_reads_any_way_of_typing_and_saves_hh_mm() {
    with_locale(Locale::FrCa, || {
        let mut model = week_open();
        let days = &week(&model).days;
        assert_eq!(
            (days[0][0].start.as_str(), days[0][0].end.as_str()),
            ("9 h", "17 h")
        );
        hours(&mut model, HoursEvent::AddRange { day: 6 });
        let sunday = key(&model, 6, 0);
        assert_eq!(week(&model).days[6][0].start, "9 h", "a new window, 9 to 5");
        for (value, error) in [
            ("25:00", "Entrez une heure, par exemple 9 h ou 13 h 30."),
            ("9:75", "Entrez une heure, par exemple 9 h ou 13 h 30."),
            ("9 h 5", "Entrez une heure, par exemple 9 h ou 13 h 30."),
            ("18 h", "La fin doit \u{ea}tre apr\u{e8}s le d\u{e9}but."),
        ] {
            hours(
                &mut model,
                HoursEvent::SetRangeStart {
                    day: 6,
                    key: sunday,
                    value: value.into(),
                },
            );
            assert_eq!(week(&model).errors(6), [Some(error)], "{value:?}");
            assert!(!week(&model).can_save());
        }
        // Each way of writing a time is read, and overlaps are judged on the
        // time, not on the text ("10 h" sorts before "9 h" as text).
        hours(
            &mut model,
            HoursEvent::SetRangeStart {
                day: 6,
                key: sunday,
                value: "9h30".into(),
            },
        );
        hours(
            &mut model,
            HoursEvent::SetRangeEnd {
                day: 6,
                key: sunday,
                value: "12:00".into(),
            },
        );
        hours(&mut model, HoursEvent::AddRange { day: 6 });
        let second = key(&model, 6, 1);
        hours(
            &mut model,
            HoursEvent::SetRangeStart {
                day: 6,
                key: second,
                value: "10 h".into(),
            },
        );
        assert_eq!(
            week(&model).errors(6),
            [
                None,
                Some("Ces heures chevauchent une autre plage de cette journ\u{e9}e.")
            ]
        );
        hours(
            &mut model,
            HoursEvent::SetRangeStart {
                day: 6,
                key: second,
                value: "13 h".into(),
            },
        );
        let monday = key(&model, 0, 0);
        hours(
            &mut model,
            HoursEvent::SetRangeEnd {
                day: 0,
                key: monday,
                value: "18 h 30".into(),
            },
        );
        assert!(week(&model).can_save());
        let steps = save_week(&mut model);
        assert!(
            steps.contains(&SchedulingAdminRequest::PatchRule {
                id: "mon".into(),
                day_of_week: Some(1),
                start_time: Some("09:00".into()),
                end_time: Some("18:30".into()),
            }),
            "{steps:?}"
        );
        for (start, end) in [("09:30", "12:00"), ("13:00", "17:00")] {
            assert!(
                steps.contains(&SchedulingAdminRequest::CreateRule {
                    event_type_id: None,
                    day_of_week: 0,
                    start_time: start.into(),
                    end_time: end.into(),
                }),
                "{steps:?}"
            );
        }
        // Tuesday was shown as "9 h" and "13 h" and left alone: no change sent.
        assert!(
            !steps
                .iter()
                .any(|s| matches!(s, SchedulingAdminRequest::PatchRule { id, .. } if id.starts_with("tue"))),
            "{steps:?}"
        );
    });
}

#[test]
fn the_save_is_deletes_then_changes_then_creates_one_at_a_time() {
    let mut model = week_open();
    // Monday's window moves; the afternoon on Tuesday goes; Sunday gets one.
    let monday = key(&model, 0, 0);
    hours(
        &mut model,
        HoursEvent::SetRangeEnd {
            day: 0,
            key: monday,
            value: "18:00".into(),
        },
    );
    let afternoon = key(&model, 1, 1);
    hours(
        &mut model,
        HoursEvent::RemoveRange {
            day: 1,
            key: afternoon,
        },
    );
    hours(&mut model, HoursEvent::AddRange { day: 6 });
    let effects = hours(&mut model, HoursEvent::SaveWeek);
    let mut steps = Vec::new();
    let mut effects = effects;
    loop {
        let requests = sent(&effects);
        let [(ticket, request)] = requests.as_slice() else {
            break;
        };
        steps.push(request.clone());
        effects = answer(
            &mut model,
            *ticket,
            done(SchedulingAdminData::Done(SchedulingOk { ok: true })),
        );
    }
    assert_eq!(
        steps,
        [
            SchedulingAdminRequest::DeleteRule { id: "tue".into() },
            SchedulingAdminRequest::DeleteRule { id: "bad".into() },
            SchedulingAdminRequest::PatchRule {
                id: "mon".into(),
                day_of_week: Some(1),
                start_time: Some("09:00".into()),
                end_time: Some("18:00".into()),
            },
            SchedulingAdminRequest::CreateRule {
                event_type_id: None,
                day_of_week: 0,
                start_time: "09:00".into(),
                end_time: "17:00".into(),
            },
        ]
    );
    // The last step done: the week and the section are read again.
    let requests: Vec<_> = sent(&effects).into_iter().map(|(_, r)| r).collect();
    assert_eq!(requests.len(), 4);
    assert_eq!(week(&model).write.notice(), Some("Working hours saved"));
    assert_eq!(week(&model).load, SectionLoad::Loading);
}

#[test]
fn a_save_that_stops_half_way_reads_everything_again() {
    let mut model = week_open();
    let afternoon = key(&model, 1, 1);
    hours(
        &mut model,
        HoursEvent::RemoveRange {
            day: 1,
            key: afternoon,
        },
    );
    hours(&mut model, HoursEvent::AddRange { day: 6 });
    let effects = hours(&mut model, HoursEvent::SaveWeek);
    assert!(
        hours(&mut model, HoursEvent::SaveWeek).is_empty(),
        "one at a time"
    );
    hours(&mut model, HoursEvent::DismissNotice);
    assert!(
        hours(&mut model, HoursEvent::SaveWeek).is_empty(),
        "nor once a notice is put away"
    );
    let effects = answer(&mut model, sent(&effects)[0].0, refused("rejected"));
    assert_eq!(
        sent(&effects).len(),
        4,
        "the week and the section, not the create"
    );
    assert!(week(&model).write.failure().is_some());
    hours(&mut model, HoursEvent::DismissNotice);
    assert_eq!(week(&model).write, WriteState::Idle);
}

#[test]
fn a_week_unchanged_sends_nothing_and_says_so() {
    let mut model = read("agency");
    let effects = hours(&mut model, HoursEvent::OpenWeek);
    let clean: Vec<_> = rules().into_iter().filter(|r| r.id != "bad").collect();
    answer(
        &mut model,
        sent(&effects)[0].0,
        done(SchedulingAdminData::Rules(clean)),
    );
    assert!(hours(&mut model, HoursEvent::SaveWeek).is_empty());
    assert_eq!(week(&model).write.notice(), Some("Nothing to save."));
}

#[test]
fn copying_a_day_to_the_weekdays_keeps_each_days_rules() {
    let mut model = week_open();
    hours(&mut model, HoursEvent::CopyToWeekdays { day: 1 });
    let days = &week(&model).days;
    for target in [0, 2, 3, 4] {
        let windows: Vec<(&str, &str)> = days[target]
            .iter()
            .map(|r| (r.start.as_str(), r.end.as_str()))
            .collect();
        assert_eq!(
            windows,
            [("09:00", "12:00"), ("13:00", "17:00")],
            "{target}"
        );
    }
    assert_eq!(
        days[0][0].rule_id.as_deref(),
        Some("mon"),
        "Monday keeps its rule"
    );
    assert_eq!(days[0][1].rule_id, None);
    assert!(days[5].is_empty() && days[6].is_empty(), "not the weekend");
    hours(&mut model, HoursEvent::CopyToWeekdays { day: 6 });
    // A window carrying the id of a rule no longer read is created anew.
    let effects = hours(&mut model, HoursEvent::SaveWeek);
    let requests = sent(&effects);
    assert_eq!(
        requests[0].1,
        SchedulingAdminRequest::DeleteRule { id: "bad".into() }
    );
}

#[test]
fn the_week_cannot_be_edited_from_a_failed_read_and_closes() {
    let mut model = read("agency");
    let effects = hours(&mut model, HoursEvent::OpenWeek);
    answer(&mut model, sent(&effects)[0].0, Err(server_error()));
    assert!(week(&model).load.failure().is_some());
    assert!(!week(&model).can_save());
    hours(&mut model, HoursEvent::CloseDialog);
    assert!(section(&model).dialog.is_none());
    let mut viewer = read("viewer");
    assert!(hours(&mut viewer, HoursEvent::OpenWeek).is_empty());
    assert!(hours(&mut viewer, HoursEvent::OpenOverrides { now: now() }).is_empty());
    assert!(hours(&mut viewer, HoursEvent::SaveWeek).is_empty());
}

fn editor(model: &Model) -> &OverridesEditor {
    match section(model).dialog.as_ref().expect("an editor") {
        HoursDialog::Overrides(editor) => editor,
        other => panic!("{other:?}"),
    }
}

fn overrides_open() -> Model {
    let mut model = read("agency");
    let effects = hours(&mut model, HoursEvent::OpenOverrides { now: now() });
    answer(
        &mut model,
        sent(&effects)[0].0,
        done(SchedulingAdminData::Overrides(overrides())),
    );
    model
}

#[test]
fn an_override_is_checked_and_added_as_a_day_a_run_or_custom_hours() {
    let mut model = overrides_open();
    assert_eq!(editor(&model).rows().len(), 3);
    assert_eq!(OverridesEditor::labels()[0], "Date overrides");
    hours(
        &mut model,
        HoursEvent::EditOverride(OverrideForm::default()),
    );
    assert!(editor(&model).adding.is_none(), "the form is not open");
    hours(&mut model, HoursEvent::AddOverride);
    assert_eq!(OverrideForm::kinds()[1].0, "custom_hours");
    let cases: Vec<(OverrideForm, &str)> = vec![
        (OverrideForm::default(), "Pick a date."),
        (
            OverrideForm {
                date: "2026-10x02".into(),
                ..OverrideForm::default()
            },
            "Pick a date.",
        ),
        (
            OverrideForm {
                date: "2026-10-02".into(),
                end_date: "soon".into(),
                ..OverrideForm::default()
            },
            "Pick a date.",
        ),
        (
            OverrideForm {
                date: "2026-10-02".into(),
                end_date: "2026-10-01".into(),
                ..OverrideForm::default()
            },
            "The last day has to be on or after the first.",
        ),
        (
            OverrideForm {
                reason: "custom_hours".into(),
                date: "2026-10-02".into(),
                start: "9".into(),
                ..OverrideForm::default()
            },
            "Enter a time as HH:MM.",
        ),
        (
            OverrideForm {
                reason: "custom_hours".into(),
                date: "2026-10-02".into(),
                start: "18:00".into(),
                ..OverrideForm::default()
            },
            "The end has to be after the start.",
        ),
    ];
    for (form, error) in cases {
        hours(&mut model, HoursEvent::EditOverride(form));
        // An edit answers the last complaint until the next save (LC20).
        assert_eq!(editor(&model).validation, None);
        assert!(hours(&mut model, HoursEvent::SaveOverride).is_empty());
        assert_eq!(editor(&model).validation, Some(error));
    }
    let custom = OverrideForm {
        reason: "custom_hours".into(),
        date: "2026-10-02".into(),
        end_date: "2026-10-09".into(),
        ..OverrideForm::default()
    };
    assert_eq!(custom.date_label(), "Date");
    assert_eq!(OverrideForm::default().date_label(), "First day");
    hours(&mut model, HoursEvent::EditOverride(custom));
    let effects = hours(&mut model, HoursEvent::SaveOverride);
    let requests = sent(&effects);
    let [(ticket, request)] = requests.as_slice() else {
        panic!("{effects:?}");
    };
    assert_eq!(
        *request,
        SchedulingAdminRequest::CreateOverride(SchedulingOverrideDraft {
            date: "2026-10-02".into(),
            end_date: None,
            reason: "custom_hours".into(),
            start_time: Some("09:00".into()),
            end_time: Some("17:00".into()),
        }),
        "custom hours are for one day"
    );
    assert!(
        hours(&mut model, HoursEvent::SaveOverride).is_empty(),
        "one at a time"
    );
    answer(&mut model, *ticket, refused("conflict"));
    assert!(editor(&model).write.failure().is_some());
    assert!(editor(&model).adding.is_some());
    let run = OverrideForm {
        date: "2026-10-02".into(),
        end_date: "2026-10-04".into(),
        ..OverrideForm::default()
    };
    hours(&mut model, HoursEvent::EditOverride(run));
    let effects = hours(&mut model, HoursEvent::SaveOverride);
    let requests = sent(&effects);
    let [(ticket, SchedulingAdminRequest::CreateOverride(draft))] = requests.as_slice() else {
        panic!("{effects:?}");
    };
    assert_eq!(draft.end_date.as_deref(), Some("2026-10-04"));
    let effects = answer(
        &mut model,
        *ticket,
        done(SchedulingAdminData::Done(SchedulingOk { ok: true })),
    );
    assert_eq!(editor(&model).write.notice(), Some("Override added"));
    assert!(editor(&model).adding.is_none());
    let mut more = overrides();
    more.push(day_off("new", "2026-10-02", None, "day_off"));
    answer(
        &mut model,
        sent(&effects)[0].0,
        done(SchedulingAdminData::Overrides(more)),
    );
    assert_eq!(editor(&model).rows().len(), 4);
    assert_eq!(
        section(&model).override_rows(now()).len(),
        4,
        "the section follows"
    );
    hours(&mut model, HoursEvent::AddOverride);
    hours(&mut model, HoursEvent::CancelOverride);
    assert!(editor(&model).adding.is_none());
    hours(&mut model, HoursEvent::DismissNotice);
    assert_eq!(editor(&model).write, WriteState::Idle);
}

#[test]
fn in_french_custom_hours_show_nine_h_and_are_sent_as_hh_mm() {
    with_locale(Locale::FrCa, || {
        let form = OverrideForm::default();
        assert_eq!((form.start.as_str(), form.end.as_str()), ("9 h", "17 h"));
        let mut model = overrides_open();
        hours(&mut model, HoursEvent::AddOverride);
        for (start, error) in [
            ("24 h", "Entrez une heure, par exemple 9 h ou 13 h 30."),
            ("neuf", "Entrez une heure, par exemple 9 h ou 13 h 30."),
        ] {
            hours(
                &mut model,
                HoursEvent::EditOverride(OverrideForm {
                    reason: "custom_hours".into(),
                    date: "2026-10-02".into(),
                    start: start.into(),
                    ..OverrideForm::default()
                }),
            );
            assert!(hours(&mut model, HoursEvent::SaveOverride).is_empty());
            assert_eq!(editor(&model).validation, Some(error));
        }
        hours(
            &mut model,
            HoursEvent::EditOverride(OverrideForm {
                reason: "custom_hours".into(),
                date: "2026-10-02".into(),
                start: "8 h 30".into(),
                end: "12h".into(),
                ..OverrideForm::default()
            }),
        );
        let effects = hours(&mut model, HoursEvent::SaveOverride);
        let requests = sent(&effects);
        let [(_, request)] = requests.as_slice() else {
            panic!("{effects:?}");
        };
        assert_eq!(
            *request,
            SchedulingAdminRequest::CreateOverride(SchedulingOverrideDraft {
                date: "2026-10-02".into(),
                end_date: None,
                reason: "custom_hours".into(),
                start_time: Some("08:30".into()),
                end_time: Some("12:00".into()),
            })
        );
    });
}

#[test]
fn a_single_day_and_a_run_are_deleted_by_their_own_ids_after_asking() {
    let mut model = overrides_open();
    assert!(
        hours(&mut model, HoursEvent::ConfirmDeleteOverride).is_empty(),
        "not asked"
    );
    hours(
        &mut model,
        HoursEvent::AskDeleteOverride("group:xmas".into()),
    );
    assert_eq!(
        editor(&model).delete_body(),
        "All 2 days go back to your weekly hours."
    );
    hours(&mut model, HoursEvent::CancelDeleteOverride);
    assert_eq!(
        editor(&model).delete_body(),
        "That day goes back to your weekly hours."
    );
    hours(
        &mut model,
        HoursEvent::AskDeleteOverride("group:xmas".into()),
    );
    let effects = hours(&mut model, HoursEvent::ConfirmDeleteOverride);
    let requests = sent(&effects);
    let [(ticket, request)] = requests.as_slice() else {
        panic!("{effects:?}");
    };
    assert_eq!(
        *request,
        SchedulingAdminRequest::DeleteOverrideGroup {
            group_id: "xmas".into()
        }
    );
    hours(&mut model, HoursEvent::AskDeleteOverride("id:half".into()));
    assert!(
        hours(&mut model, HoursEvent::ConfirmDeleteOverride).is_empty(),
        "one at a time"
    );
    let effects = answer(
        &mut model,
        *ticket,
        done(SchedulingAdminData::Done(SchedulingOk { ok: true })),
    );
    assert_eq!(editor(&model).write.notice(), Some("Override deleted"));
    answer(&mut model, sent(&effects)[0].0, Err(server_error()));
    assert!(editor(&model).load.failure().is_some());
    hours(&mut model, HoursEvent::AskDeleteOverride("id:half".into()));
    let effects = hours(&mut model, HoursEvent::ConfirmDeleteOverride);
    let requests = sent(&effects);
    assert_eq!(
        requests[0].1,
        SchedulingAdminRequest::DeleteOverride { id: "half".into() }
    );
    hours(
        &mut model,
        HoursEvent::AskDeleteOverride("id:nothing".into()),
    );
    hours(&mut model, HoursEvent::DismissNotice);
    assert!(hours(&mut model, HoursEvent::ConfirmDeleteOverride).is_empty());
}

#[test]
fn answers_for_an_editor_that_closed_land_nowhere() {
    let mut model = read("agency");
    let effects = hours(&mut model, HoursEvent::OpenWeek);
    hours(&mut model, HoursEvent::CloseDialog);
    answer(
        &mut model,
        sent(&effects)[0].0,
        done(SchedulingAdminData::Rules(rules())),
    );
    assert!(section(&model).dialog.is_none());
    assert_eq!(weekday_name(2), "Wednesday");
    let rules =
        data::<SchedulingItems<SchedulingAvailabilityRule>>("district-scheduling-rules.json");
    assert_eq!(rules.items.len(), 2);
    let (mut model, _) = open("agency", SchedulingSection::Overview);
    assert!(hours(&mut model, HoursEvent::OpenWeek).is_empty());
}

#[test]
fn a_day_off_needs_no_end_date_and_a_save_with_no_form_sends_nothing() {
    let day = OverrideForm {
        reason: "day_off".into(),
        date: "2026-10-01".into(),
        ..OverrideForm::default()
    };
    assert_eq!(day.error(), None);
    let mut model = overrides_open();
    assert!(hours(&mut model, HoursEvent::SaveOverride).is_empty());
    assert_eq!(editor(&model).validation, None);
    hours(&mut model, HoursEvent::AddOverride);
    hours(&mut model, HoursEvent::EditOverride(day));
    let effects = hours(&mut model, HoursEvent::SaveOverride);
    assert_eq!(
        sent(&effects)[0].1,
        SchedulingAdminRequest::CreateOverride(SchedulingOverrideDraft {
            date: "2026-10-01".into(),
            end_date: None,
            reason: "day_off".into(),
            start_time: None,
            end_time: None,
        })
    );
}

#[test]
fn a_day_marked_available_without_both_times_reads_as_unavailable() {
    let (mut model, effects) = open("agency", SchedulingSection::Hours);
    let no_start = SchedulingAvailabilityOverride {
        is_available: true,
        end_time: Some("16:00".into()),
        ..day_off("no-start", "2026-10-01", None, "custom_hours")
    };
    let no_end = SchedulingAvailabilityOverride {
        is_available: true,
        start_time: Some("12:00".into()),
        ..day_off("no-end", "2026-10-02", None, "custom_hours")
    };
    answer(
        &mut model,
        ticket_for(&effects, |r| *r == SchedulingAdminRequest::Overrides),
        done(SchedulingAdminData::Overrides(vec![no_end, no_start])),
    );
    let rows = section(&model).override_rows(now());
    let shown: Vec<(&str, &str)> = rows
        .iter()
        .map(|r| (r.key.as_str(), r.hours.as_str()))
        .collect();
    assert_eq!(
        shown,
        [("id:no-start", "Unavailable"), ("id:no-end", "Unavailable")]
    );
}

#[test]
fn a_window_already_wrong_is_not_also_called_an_overlap() {
    let mut model = week_open();
    hours(&mut model, HoursEvent::AddRange { day: 6 });
    hours(&mut model, HoursEvent::AddRange { day: 6 });
    let first = key(&model, 6, 0);
    // The later window ends before it starts, inside the earlier one.
    hours(
        &mut model,
        HoursEvent::SetRangeStart {
            day: 6,
            key: first,
            value: "10:00".into(),
        },
    );
    hours(
        &mut model,
        HoursEvent::SetRangeEnd {
            day: 6,
            key: first,
            value: "08:00".into(),
        },
    );
    assert_eq!(
        week(&model).errors(6),
        [Some("The end has to be after the start."), None]
    );
    // The earlier window's end cannot be read; the later one starts inside
    // what it would cover.
    hours(
        &mut model,
        HoursEvent::SetRangeStart {
            day: 6,
            key: first,
            value: "08:00".into(),
        },
    );
    hours(
        &mut model,
        HoursEvent::SetRangeEnd {
            day: 6,
            key: first,
            value: "x".into(),
        },
    );
    assert_eq!(
        week(&model).errors(6),
        [Some("Enter a time as HH:MM."), None]
    );
}

#[test]
fn a_window_moved_to_another_time_changes_its_rule() {
    let mut model = week_open();
    let monday = key(&model, 0, 0);
    hours(
        &mut model,
        HoursEvent::SetRangeStart {
            day: 0,
            key: monday,
            value: "08:00".into(),
        },
    );
    assert_eq!(
        save_week(&mut model),
        [
            SchedulingAdminRequest::DeleteRule { id: "bad".into() },
            SchedulingAdminRequest::PatchRule {
                id: "mon".into(),
                day_of_week: Some(1),
                start_time: Some("08:00".into()),
                end_time: Some("17:00".into()),
            },
        ]
    );
}

#[test]
fn a_rule_id_the_scheduler_lists_on_two_days_is_moved_to_the_later_one() {
    // Hostile data: the second window finds the first rule by its id, on
    // another day, and the save moves that rule.
    let mut model = read("agency");
    let effects = hours(&mut model, HoursEvent::OpenWeek);
    answer(
        &mut model,
        sent(&effects)[0].0,
        done(SchedulingAdminData::Rules(vec![
            rule("twin", 1, "09:00", "17:00"),
            rule("twin", 2, "09:00", "17:00"),
        ])),
    );
    assert_eq!(
        save_week(&mut model),
        [SchedulingAdminRequest::PatchRule {
            id: "twin".into(),
            day_of_week: Some(2),
            start_time: Some("09:00".into()),
            end_time: Some("17:00".into()),
        }]
    );
}

/// An editor whose read failed is read again on request, and only then:
/// the week its rules, the overrides theirs.
#[test]
fn an_editor_whose_read_failed_is_read_again_on_request() {
    let mut model = read("agency");
    let effects = hours(&mut model, HoursEvent::OpenWeek);
    assert!(
        hours(&mut model, HoursEvent::RetryRead).is_empty(),
        "still reading"
    );
    answer(&mut model, sent(&effects)[0].0, Err(server_error()));
    let effects = hours(&mut model, HoursEvent::RetryRead);
    assert_eq!(
        sent(&effects)[0].1,
        SchedulingAdminRequest::Rules {
            event_type_id: None
        }
    );
    assert_eq!(week(&model).load, SectionLoad::Loading);
    answer(
        &mut model,
        sent(&effects)[0].0,
        done(SchedulingAdminData::Rules(rules())),
    );
    assert!(week(&model).load.value().is_some());
    assert!(hours(&mut model, HoursEvent::RetryRead).is_empty());

    let effects = hours(&mut model, HoursEvent::OpenOverrides { now: now() });
    assert!(hours(&mut model, HoursEvent::RetryRead).is_empty());
    answer(&mut model, sent(&effects)[0].0, Err(server_error()));
    assert!(editor(&model).load.failure().is_some());
    let effects = hours(&mut model, HoursEvent::RetryRead);
    assert_eq!(sent(&effects)[0].1, SchedulingAdminRequest::Overrides);
    assert_eq!(editor(&model).load, SectionLoad::Loading);
    assert!(hours(&mut model, HoursEvent::RetryRead).is_empty());

    // No editor open: nothing to read.
    hours(&mut model, HoursEvent::CloseDialog);
    assert!(hours(&mut model, HoursEvent::RetryRead).is_empty());
}

/// The week's editor open, Friday's hours moved to Saturday, and the save's
/// first step (a delete) sent: its ticket.
fn half_saved(model: &mut Model) -> Ticket {
    let afternoon = key(model, 1, 1);
    hours(
        model,
        HoursEvent::RemoveRange {
            day: 1,
            key: afternoon,
        },
    );
    hours(model, HoursEvent::AddRange { day: 6 });
    let effects = hours(model, HoursEvent::SaveWeek);
    sent(&effects)[0].0
}

/// Answers the save's steps from `ticket` on, and returns the requests sent
/// after it: the steps, then what the end reads.
fn finish_save(
    model: &mut Model,
    mut ticket: Ticket,
) -> (Vec<SchedulingAdminRequest>, Vec<Effect>) {
    let mut steps = Vec::new();
    loop {
        let effects = answer(
            model,
            ticket,
            done(SchedulingAdminData::Done(SchedulingOk { ok: true })),
        );
        let requests = sent(&effects);
        match requests.as_slice() {
            [(next, request)] => {
                steps.push(request.clone());
                ticket = *next;
            }
            _ => return (steps, effects),
        }
    }
}

/// What the save of [`half_saved`] still has to send after its first step.
fn steps_left() -> [SchedulingAdminRequest; 2] {
    [
        SchedulingAdminRequest::DeleteRule { id: "bad".into() },
        SchedulingAdminRequest::CreateRule {
            event_type_id: None,
            day_of_week: 0,
            start_time: "09:00".into(),
            end_time: "17:00".into(),
        },
    ]
}

#[test]
fn a_save_finishes_after_its_editor_closes() {
    let mut model = week_open();
    let ticket = half_saved(&mut model);
    hours(&mut model, HoursEvent::CloseDialog);
    let (steps, effects) = finish_save(&mut model, ticket);
    assert_eq!(steps, steps_left());
    assert!(section(&model).dialog.is_none());
    assert_eq!(sent(&effects).len(), 3, "the section is read again");

    // A refusal half way is read again too.
    let mut model = week_open();
    let ticket = half_saved(&mut model);
    hours(&mut model, HoursEvent::CloseDialog);
    let effects = answer(&mut model, ticket, refused("rejected"));
    assert_eq!(
        sent(&effects).len(),
        3,
        "the section, and not the next step"
    );
}

#[test]
fn an_editor_opened_during_a_save_waits_for_it() {
    let mut model = week_open();
    let ticket = half_saved(&mut model);
    hours(&mut model, HoursEvent::CloseDialog);
    assert!(
        hours(&mut model, HoursEvent::OpenWeek).is_empty(),
        "a week half saved is not read"
    );
    assert_eq!(week(&model).load, SectionLoad::Loading);
    assert!(week(&model).write.busy() && !week(&model).can_save());
    let (steps, effects) = finish_save(&mut model, ticket);
    assert_eq!(steps, steps_left());
    assert_eq!(week(&model).write.notice(), Some("Working hours saved"));
    assert_eq!(sent(&effects).len(), 4, "the week and the section");
    answer(
        &mut model,
        sent(&effects)[0].0,
        done(SchedulingAdminData::Rules(rules())),
    );
    assert!(week(&model).can_save());
}

#[test]
fn a_save_finishes_after_its_screen_is_left_or_read_again() {
    // Left for another screen: the steps go out, and there is nothing to read.
    let mut model = week_open();
    let ticket = half_saved(&mut model);
    model.update(Event::Navigate(Route::Inbox));
    assert!(admin(&model).hours.is_none());
    let (steps, effects) = finish_save(&mut model, ticket);
    assert_eq!(steps, steps_left());
    assert!(effects.is_empty(), "{effects:?}");

    // Left and opened again: rules asked for before the save ended are not
    // shown, and those asked for at its end are.
    let mut model = week_open();
    let ticket = half_saved(&mut model);
    model.update(Event::Navigate(Route::Inbox));
    let entered = model.update(Event::Navigate(Route::SchedulingAdmin(
        SchedulingSection::Hours,
    )));
    let (steps, effects) = finish_save(&mut model, ticket);
    assert_eq!(steps, steps_left());
    let rules_of = |effects: &[Effect]| {
        sent(effects)
            .into_iter()
            .find(|(_, request)| matches!(request, SchedulingAdminRequest::Rules { .. }))
            .expect("the rules are read")
            .0
    };
    answer(
        &mut model,
        rules_of(&entered),
        done(SchedulingAdminData::Rules(rules())),
    );
    assert_eq!(section(&model).rules, SectionLoad::Loading);
    answer(
        &mut model,
        rules_of(&effects),
        done(SchedulingAdminData::Rules(rules())),
    );
    assert_eq!(section(&model).rules, SectionLoad::Ready(rules()));
}

/// The save's end asks for the overrides again, and that answer can come after
/// a newer list the overrides' editor has read.
#[test]
fn an_older_read_does_not_replace_the_overrides_the_editor_has_read() {
    let mut model = week_open();
    let ticket = half_saved(&mut model);
    hours(&mut model, HoursEvent::CloseDialog);
    let (_, effects) = finish_save(&mut model, ticket);
    let overrides_of = |effects: &[Effect]| {
        sent(effects)
            .into_iter()
            .find(|(_, request)| matches!(request, SchedulingAdminRequest::Overrides))
            .expect("the overrides are read")
            .0
    };
    let older = overrides_of(&effects);
    let opened = hours(&mut model, HoursEvent::OpenOverrides { now: now() });
    let mut newer = overrides();
    newer.push(day_off("new", "2026-10-02", None, "day_off"));
    answer(
        &mut model,
        overrides_of(&opened),
        done(SchedulingAdminData::Overrides(newer.clone())),
    );
    answer(
        &mut model,
        older,
        done(SchedulingAdminData::Overrides(overrides())),
    );
    assert_eq!(section(&model).overrides, SectionLoad::Ready(newer));
}

/// Another workspace must never be sent the rest of this one's week.
#[test]
fn a_save_stops_with_its_workspace() {
    let mut model = week_open();
    let ticket = half_saved(&mut model);
    model.update(Event::SelectWorkspace(CLIENT.to_owned()));
    let effects = answer(
        &mut model,
        ticket,
        done(SchedulingAdminData::Done(SchedulingOk { ok: true })),
    );
    assert!(sent(&effects).is_empty());
}
