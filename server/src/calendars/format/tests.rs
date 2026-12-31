use super::*;

const TZ: chrono_tz::Tz = chrono_tz::Europe::Berlin;
fn t(s: &str) -> i64 {
    from_iso(s).unwrap() / 1000
}
fn cal(events: &str) -> String {
    format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:x\r\n{}END:VCALENDAR\r\n",
        events.trim_start().lines().map(|l| format!("{}\r\n", l.trim())).collect::<String>()
    )
}
fn year(s: &str) -> Vec<(String, String)> {
    expand(s, t("2026-01-01T00:00:00Z"), t("2027-01-01T00:00:00Z"), TZ)
        .unwrap()
        .into_iter()
        .map(|e| (e.start, e.title))
        .collect()
}
fn new(start: &str, end: &str) -> New {
    New {
        title: "Città, a; b\\c".into(),
        start: start.into(),
        end: end.into(),
        all_day: start.len() == 10,
        tz: "Europe/Berlin".into(),
        location: String::new(),
        description: "uno\ndue".into(),
        repeat: None,
        repeat_until: None,
        change_repeat: false,
        reminders: None,
        guests: None,
        from: None,
        invite: None,
    }
}

#[test]
fn exceptions_end_of_series_and_daylight_saving() {
    // Weekly at 10 in Berlin across the clock change, with one day removed, one moved with another
    // version, and the end given in UTC at the exact time of the last occurrence.
    let s = cal(
        "BEGIN:VEVENT\nUID:a\nSEQUENCE:0\nSUMMARY:Riunione\nDTSTART;TZID=Europe/Berlin:20260316T100000\nDTEND;TZID=Europe/Berlin:20260316T110000\nRRULE:FREQ=WEEKLY;UNTIL=20260413T080000Z\nEXDATE;TZID=Europe/Berlin:20260323T100000\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nSEQUENCE:3\nSUMMARY:Spostata\nRECURRENCE-ID;TZID=Europe/Berlin:20260406T100000\nDTSTART;TZID=Europe/Berlin:20260407T150000\nDTEND;TZID=Europe/Berlin:20260407T160000\nEND:VEVENT\nBEGIN:VEVENT\nUID:b\nSUMMARY:Altra\nDTSTART;TZID=Europe/Berlin:20260406T100000\nRRULE:FREQ=WEEKLY;COUNT=1\nEND:VEVENT",
    );
    let x: Vec<_> = year(&s);
    let r = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(
        x,
        [
            r("2026-03-16T09:00:00.000Z", "Riunione"),
            r("2026-03-30T08:00:00.000Z", "Riunione"),
            r("2026-04-06T08:00:00.000Z", "Altra"),
            r("2026-04-07T13:00:00.000Z", "Spostata"),
            r("2026-04-13T08:00:00.000Z", "Riunione")
        ]
    );
}
#[test]
fn whole_days_cancelled_and_endless() {
    let s = cal(
        "BEGIN:VEVENT\nUID:a\nSUMMARY:Ferie\nDTSTART;VALUE=DATE:20261024\nDTEND;VALUE=DATE:20261027\nEND:VEVENT\nBEGIN:VEVENT\nUID:b\nSUMMARY:Cambio ora\nDTSTART;VALUE=DATE:20261025\nEND:VEVENT\nBEGIN:VEVENT\nUID:c\nSUMMARY:No\nSTATUS:CANCELLED\nDTSTART:20261025T100000Z\nEND:VEVENT\nBEGIN:VEVENT\nUID:d\nSUMMARY:Promemoria\nDTSTART:20261026T100000Z\nEND:VEVENT\nBEGIN:VEVENT\nUID:e\nSUMMARY:Compleanno\nDTSTART;VALUE=DATE:19600229\nRRULE:FREQ=YEARLY\nEND:VEVENT",
    );
    let e = expand(&s, t("2026-10-01T00:00:00Z"), t("2026-11-01T00:00:00Z"), TZ).unwrap();
    assert_eq!(
        e.iter().map(|e| (e.start.as_str(), e.end.as_str())).collect::<Vec<_>>(),
        [
            ("2026-10-24", "2026-10-27"),
            ("2026-10-25", "2026-10-26"),
            ("2026-10-26T10:00:00.000Z", "2026-10-26T10:00:00.000Z")
        ]
    );
}
#[test]
fn hostile() {
    for r in [
        "FREQ=SECONDLY",
        "FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=31",
        "FREQ=DAILY;INTERVAL=0",
        "FREQ=MINUTELY;BYSECOND=0,1,2,3",
        "FREQ=WEEKLY;COUNT=4294967295",
        "FREQ=BOH",
    ] {
        let p = Instant::now();
        let _ = expand(
            &cal(&format!("BEGIN:VEVENT\nUID:a\nDTSTART:19700101T000000Z\nRRULE:{r}\nEND:VEVENT")),
            t("2026-01-01T00:00:00Z"),
            t("2027-01-01T00:00:00Z"),
            TZ,
        );
        assert!(p.elapsed() < Duration::from_secs(20), "{r}: {:?}", p.elapsed());
    }
    for s in [
        "",
        "<html>",
        "BEGIN:VCALENDAR",
        "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART:99999999T999999\r\nEND:VEVENT\r\nEND:VCALENDAR",
    ] {
        let _ = expand(s, 0, 1, TZ);
    }
    // One field can't open another.
    let (_, s) =
        create(&New { title: "x\r\nATTENDEE:mailto:ladro@x.it".into(), ..new("2026-05-01", "2026-05-02") }).unwrap();
    assert!(expand(&s, t("2026-01-01T00:00:00Z"), t("2027-01-01T00:00:00Z"), TZ).unwrap()[0].attendees.is_empty());
}
#[test]
fn creates_edits_removes() {
    let mut n = new("2026-03-02T09:00:00Z", "2026-03-02T10:30:00Z");
    n.repeat = Some(Repeat::Weekly);
    n.repeat_until = Some("2026-04-06".into());
    let (_, s) = create(&n).unwrap();
    assert!(s.contains("BEGIN:VTIMEZONE") && s.contains("DTSTART;TZID=Europe/Berlin:20260302T100000"), "{s}");
    let e = expand(&s, t("2026-01-01T00:00:00Z"), t("2027-01-01T00:00:00Z"), TZ).unwrap();
    assert_eq!((e.len(), e[0].title.as_str(), e[0].description.as_str()), (6, "Città, a; b\\c", "uno\ndue"));
    assert_eq!(e[5].start, "2026-04-06T08:00:00.000Z"); // ten o'clock even after the clock change
    // The whole series one hour later, starting from an occurrence in summer time; other programs' properties stay.
    let s = s.replace("BEGIN:VEVENT\r\n", "BEGIN:VEVENT\r\nX-ALTRO:resta\r\n");
    let m = modify(
        &s,
        None,
        "2026-04-06T08:00:00Z",
        &New { title: "Nuovo".into(), repeat: None, ..new("2026-04-06T09:00:00Z", "2026-04-06T09:30:00Z") },
    )
    .unwrap();
    assert!(
        m.contains("X-ALTRO:resta") && m.contains("SEQUENCE:1") && m.matches("BEGIN:VTIMEZONE").count() == 1,
        "{m}"
    );
    let e = expand(&m, t("2026-01-01T00:00:00Z"), t("2027-01-01T00:00:00Z"), TZ).unwrap();
    assert_eq!(
        (e.len(), e[0].start.as_str(), e[0].end.as_str(), e[5].start.as_str()),
        (6, "2026-03-02T10:00:00.000Z", "2026-03-02T10:30:00.000Z", "2026-04-06T09:00:00.000Z")
    );
    // Just one fewer, twice.
    let u = remove_single(&m, None, "2026-04-06T09:00:00Z", "Europe/Berlin").unwrap();
    let u = remove_single(&u, None, "2026-03-09T10:00:00Z", "Europe/Berlin").unwrap();
    assert_eq!(expand(&u, t("2026-01-01T00:00:00Z"), t("2027-01-01T00:00:00Z"), TZ).unwrap().len(), 4, "{u}");
    assert!(modify(&u, None, "2026-03-02T10:00:00Z", &new("2026-03-02T12:00:00Z", "2026-03-02T13:00:00Z")).is_err());
    // The whole day.
    let (_, g) = create(&new("2026-10-25", "2026-10-26")).unwrap();
    let g = modify(&g, None, "2026-10-25", &new("2026-10-26", "2026-10-28")).unwrap();
    let e = expand(&g, t("2026-01-01T00:00:00Z"), t("2027-01-01T00:00:00Z"), TZ).unwrap();
    assert_eq!((e[0].start.as_str(), e[0].end.as_str()), ("2026-10-26", "2026-10-28"));
    for (a, b) in [
        ("2026-10-26", "2026-10-26"),
        ("2026-10-26T10:00:00Z", "2026-10-26T09:00:00Z"),
        ("2026-13-01", "2026-13-02"),
        ("2026-10-26", "2026-10-27T10:00:00Z"),
    ] {
        assert!(create(&new(a, b)).is_err(), "{a}")
    }
}
#[test]
fn changes_the_repetition() {
    let how = |r: Option<Repeat>, until: Option<&str>, i: &str, f: &str| New {
        repeat: r,
        repeat_until: until.map(String::from),
        change_repeat: true,
        ..new(i, f)
    };
    let times = |s: &str| expand(s, t("2026-01-01T00:00:00Z"), t("2027-01-01T00:00:00Z"), TZ).unwrap();
    // From once to every week, then with an end, then every day, then once again.
    let (_, s) = create(&new("2026-03-02T09:00:00Z", "2026-03-02T10:00:00Z")).unwrap();
    assert_eq!((times(&s)[0].repeat, times(&s)[0].recurring), (None, false));
    let s = modify(
        &s,
        None,
        "2026-03-02T09:00:00Z",
        &how(Some(Repeat::Weekly), None, "2026-03-02T09:00:00Z", "2026-03-02T10:00:00Z"),
    )
    .unwrap();
    let e = times(&s);
    assert_eq!((e.len(), e[0].repeat, e[0].repeat_until.as_deref()), (44, Some("weekly"), None), "{s}");
    let s = modify(
        &s,
        None,
        &e[2].start,
        &how(Some(Repeat::Weekly), Some("2026-03-30"), &e[2].start, "2026-03-16T10:00:00Z"),
    )
    .unwrap();
    let e = times(&s);
    assert_eq!(
        (e.len(), e[4].start.as_str(), e[4].repeat_until.as_deref(), s.matches("FREQ=WEEKLY").count()),
        (5, "2026-03-30T08:00:00.000Z", Some("2026-03-30"), 1),
        "{s}"
    );
    let s = modify(
        &s,
        None,
        &e[1].start,
        &how(Some(Repeat::Daily), Some("2026-03-05"), &e[1].start, "2026-03-09T10:00:00Z"),
    )
    .unwrap();
    assert_eq!((times(&s).len(), times(&s)[0].repeat), (4, Some("daily")), "{s}");
    assert!(
        modify(
            &s,
            None,
            "2026-03-02T09:00:00Z",
            &how(Some(Repeat::Daily), Some("2026-03-01"), "2026-03-02T09:00:00Z", "2026-03-02T10:00:00Z")
        )
        .is_err()
    );
    let s = modify(&s, None, "2026-03-04T09:00:00Z", &how(None, None, "2026-03-04T09:00:00Z", "2026-03-04T10:00:00Z"))
        .unwrap();
    assert!(
        !s.contains("FREQ=DAILY") && times(&s).len() == 1 && times(&s)[0].start == "2026-03-04T09:00:00.000Z",
        "{s}"
    );
    // Unless asked the rule isn't touched, not even one that can't be chosen here.
    let own = cal(
        "BEGIN:VEVENT\nUID:a\nSUMMARY:x\nDTSTART:20260302T100000Z\nDTEND:20260302T110000Z\nRRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,TH\nEND:VEVENT",
    );
    assert_eq!(times(&own)[0].repeat, Some("custom"));
    assert!(
        modify(&own, None, "2026-03-02T10:00:00Z", &new("2026-03-02T10:00:00Z", "2026-03-02T11:00:00Z"))
            .unwrap()
            .contains("INTERVAL=2")
    );
    assert_eq!(times(&own.replace("INTERVAL=2;BYDAY=MO,TH", "BYDAY=MO"))[0].repeat, Some("weekly"));
    assert_eq!(times(&own.replace("INTERVAL=2;BYDAY=MO,TH", "BYDAY=TU"))[0].repeat, Some("custom"));
    // With days changed by hand it can only be shortened or extended; those past the end go away.
    let s = cal(
        "BEGIN:VEVENT\nUID:a\nSUMMARY:Serie\nDTSTART:20260302T100000Z\nDTEND:20260302T110000Z\nRRULE:FREQ=WEEKLY\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nSUMMARY:Presto\nRECURRENCE-ID:20260309T100000Z\nDTSTART:20260309T120000Z\nDTEND:20260309T130000Z\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nSUMMARY:Tardi\nRECURRENCE-ID:20260406T100000Z\nDTSTART:20260406T120000Z\nDTEND:20260406T130000Z\nEND:VEVENT",
    );
    let ask = |r| {
        modify(
            &s,
            None,
            "2026-03-02T10:00:00Z",
            &how(r, Some("2026-03-23"), "2026-03-02T10:00:00Z", "2026-03-02T11:00:00Z"),
        )
    };
    assert!(ask(Some(Repeat::Daily)).is_err() && ask(None).is_err());
    let m = ask(Some(Repeat::Weekly)).unwrap();
    assert!(times(&m).len() == 4 && m.contains("Presto") && !m.contains("Tardi") && !m.contains("JOURNAL"), "{m}");
}
#[test]
fn invites_by_mail() {
    const Z: &str = "Europe/Berlin";
    let see = |s: &str| invites(s, Z).unwrap();
    let from_outlook = |uid: &str, method: &str, now: &str, other: &str| {
        cal(&format!(
            "METHOD:{method}\nBEGIN:VTIMEZONE\nTZID:Nostro\nBEGIN:STANDARD\nDTSTART:19701025T030000\nTZOFFSETFROM:+0200\nTZOFFSETTO:+0100\nRRULE:FREQ=YEARLY;BYMONTH=10;BYDAY=-1SU\nEND:STANDARD\nBEGIN:DAYLIGHT\nDTSTART:19700329T020000\nTZOFFSETFROM:+0100\nTZOFFSETTO:+0200\nRRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU\nEND:DAYLIGHT\nEND:VTIMEZONE\nBEGIN:VEVENT\nUID:{uid}\nSUMMARY:Riunione\nSEQUENCE:0\nORGANIZER:mailto:capo@example.com\nATTENDEE;RSVP=TRUE:mailto:anna@example.com\nDTSTART;TZID=Nostro:{now}00\nDURATION:PT30M\n{other}BEGIN:VALARM\nACTION:EMAIL\nTRIGGER:-PT5M\nATTENDEE:mailto:altri@example.com\nEND:VALARM\nBEGIN:VALARM\nACTION:DISPLAY\nTRIGGER:-PT15M\nEND:VALARM\nEND:VEVENT"
        ))
    };
    let i = from_outlook("r1@x", "REQUEST", "20260302T1000", "LOCATION:Sala A\n");
    let v = see(&i);
    assert_eq!(
        (
            v.len(),
            v[0].cancelled,
            v[0].event.title.as_str(),
            v[0].event.start.as_str(),
            v[0].event.end.as_str(),
            v[0].event.organizer.as_deref()
        ),
        (1, false, "Riunione", "2026-03-02T09:00:00.000Z", "2026-03-02T09:30:00.000Z", Some("capo@example.com")),
        "{i}"
    );
    // Saved: same event, but nobody to write to.
    let s = accept(&i, "r1@x", None, Z, false).unwrap().unwrap();
    assert!(
        s.contains("UID:r1@x")
            && !s.contains("example.com")
            && !s.contains("METHOD")
            && s.contains("DISPLAY")
            && !s.contains("EMAIL"),
        "{s}"
    );
    assert_eq!(year(&s), [("2026-03-02T09:00:00.000Z".to_string(), "Riunione".to_string())], "{s}");
    // Moved: what was added in the calendar stays, what is no longer there goes.
    let with_guest = s.replace("END:VEVENT", "ATTENDEE:mailto:anna@example.com\r\nCATEGORIES:lavoro\r\nEND:VEVENT");
    let m = accept(&from_outlook("r1@x", "REQUEST", "20260702T1100", ""), "r1@x", Some(&with_guest), Z, false)
        .unwrap()
        .unwrap();
    assert_eq!(year(&m), [("2026-07-02T09:00:00.000Z".to_string(), "Riunione".to_string())], "{m}");
    assert!(
        m.contains("CATEGORIES:lavoro")
            && m.contains("anna@example.com")
            && !m.contains("Sala A")
            && m.contains("SEQUENCE:1")
            && m.matches("DTSTART;TZID").count() == 1
            && m.matches("BEGIN:VALARM").count() == 1
            && m.matches("TZID:Nostro").count() == 1,
        "{m}"
    );
    // The same file again changes nothing but the number and the time.
    let again = accept(&from_outlook("r1@x", "REQUEST", "20260702T1100", ""), "r1@x", Some(&m), Z, false);
    let again = again.unwrap().unwrap();
    assert!(again.contains("SEQUENCE:2") && same_content(&m, &again) && !same_content(&with_guest, &m), "{again}");
    // Cancelled, by the method or by its state.
    assert!(see(&from_outlook("r1@x", "CANCEL", "20260702T1100", ""))[0].cancelled);
    for x in [
        from_outlook("r1@x", "CANCEL", "20260702T1100", ""),
        from_outlook("r1@x", "REQUEST", "20260702T1100", "STATUS:CANCELLED\n"),
    ] {
        assert_eq!(accept(&x, "r1@x", Some(&m), Z, false).unwrap(), None);
        assert_eq!(accept(&x, "r1@x", None, Z, false).unwrap(), None)
    }
    // A series: one time moved, then taken away.
    let series =
        accept(&from_outlook("s", "REQUEST", "20260302T1000", "RRULE:FREQ=WEEKLY;COUNT=4\n"), "s", None, Z, false)
            .unwrap()
            .unwrap();
    let turn = |method: &str, now: &str| from_outlook("s", method, now, "RECURRENCE-ID;TZID=Nostro:20260309T100000\n");
    let x = accept(&turn("REQUEST", "20260310T1500"), "s", Some(&series), Z, false).unwrap().unwrap();
    assert_eq!(
        year(&x).iter().map(|e| &e.0[..13]).collect::<Vec<_>>(),
        ["2026-03-02T09", "2026-03-10T14", "2026-03-16T09", "2026-03-23T09"],
        "{x}"
    );
    let x = accept(&turn("REQUEST", "20260311T1500"), "s", Some(&x), Z, false).unwrap().unwrap();
    assert_eq!((year(&x).len(), &year(&x)[1].0[..13]), (4, "2026-03-11T14"), "{x}");
    for before in [&x, &series] {
        let y = accept(&turn("CANCEL", "20260311T1500"), "s", Some(before), Z, false).unwrap().unwrap();
        assert_eq!(year(&y).len(), 3, "{y}")
    }
    assert_eq!((see(&series)[0].event.repeat, see(&series)[0].event.recurring), (Some("custom"), true));
    // The whole day, no UID, several events.
    let two = cal(
        "BEGIN:VEVENT\nSUMMARY:Fiera\nDTSTART;VALUE=DATE:20260603\nEND:VEVENT\nBEGIN:VEVENT\nUID:b\nSUMMARY:Treno\nDTSTART:20260604T080000Z\nDTEND:20260604T090000Z\nEND:VEVENT",
    );
    let v = see(&two);
    assert_eq!(
        (v.len(), v[0].event.start.as_str(), v[0].event.end.as_str(), v[0].event.all_day),
        (2, "2026-06-03", "2026-06-04", true)
    );
    assert_eq!(v[0].event.uid, see(&two)[0].event.uid);
    let f = accept(&two, &v[0].event.uid, None, Z, false).unwrap().unwrap();
    assert!(f.contains(&format!("UID:{}", v[0].event.uid)) && !f.contains("Treno"), "{f}");
    for s in [
        "",
        "ciao",
        &cal(""),
        &cal("BEGIN:VEVENT\nUID:a\nSUMMARY:senza data\nEND:VEVENT"),
        &cal(&"BEGIN:VEVENT\nSUMMARY:x\nDTSTART:20260302T100000Z\nUID:$\nEND:VEVENT\n"
            .repeat(60)
            .split('$')
            .enumerate()
            .map(|(i, p)| format!("{p}{i}"))
            .collect::<String>()),
    ] {
        assert!(invites(s, Z).is_err(), "{}", &s[..s.len().min(80)])
    }
    assert_eq!(file_name("r1@example.com"), "r1@example.com.ics");
    for u in ["../a", "a/b", ".x", "è", &"a".repeat(300)] {
        let n = file_name(u);
        assert!(n.len() == 44 && !n.contains('/'), "{n}")
    }
}
#[test]
fn repetition_changed_by_hand() {
    let s = cal(
        "BEGIN:VEVENT\nUID:a\nSUMMARY:Serie\nDTSTART:20260302T100000Z\nDTEND:20260302T110000Z\nRRULE:FREQ=WEEKLY;COUNT=3\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nSUMMARY:Cambiata\nRECURRENCE-ID:20260309T100000Z\nDTSTART:20260309T120000Z\nDTEND:20260309T130000Z\nEND:VEVENT",
    );
    let e = expand(&s, t("2026-01-01T00:00:00Z"), t("2027-01-01T00:00:00Z"), TZ).unwrap();
    assert_eq!((e.len(), e[1].recurrence_id.as_deref()), (3, Some("2026-03-09T10:00:00.000Z")));
    let m =
        modify(&s, Some("2026-03-09T10:00:00.000Z"), "", &new("2026-03-10T12:00:00Z", "2026-03-10T13:00:00Z")).unwrap();
    let x = year(&m);
    assert!(x.len() == 3 && x[1].0 == "2026-03-10T12:00:00.000Z" && x[0].1 == "Serie", "{x:?}");
    let u = remove_single(&s, Some("2026-03-09T10:00:00.000Z"), "", "Europe/Berlin").unwrap();
    assert_eq!(year(&u).len(), 2, "{u}");
    assert!(!u.contains("JOURNAL") && !u.contains("Cambiata"));
}
fn single(s: &str) -> Event {
    expand(s, t("2026-01-01T00:00:00Z"), t("2027-01-01T00:00:00Z"), TZ).unwrap().remove(0)
}
fn people(l: &[&str]) -> Vec<MailAddress> {
    l.iter().map(|a| MailAddress { name: String::new(), address: a.to_string() }).collect()
}
#[test]
fn reminders_put_kept_and_removed() {
    let n = New { reminders: Some(vec![10, 1440]), ..new("2026-05-04T09:00:00Z", "2026-05-04T10:00:00Z") };
    let (_, s) = create(&n).unwrap();
    assert_eq!(single(&s).reminders, [10, 1440], "{s}");
    // Not mentioned: they stay. Empty: they go away.
    let m = modify(&s, None, "2026-05-04T09:00:00Z", &new("2026-05-04T11:00:00Z", "2026-05-04T12:00:00Z")).unwrap();
    assert_eq!(single(&m).reminders, [10, 1440], "{m}");
    let m = modify(
        &m,
        None,
        "2026-05-04T11:00:00Z",
        &New { reminders: Some(vec![]), ..new("2026-05-04T11:00:00Z", "2026-05-04T12:00:00Z") },
    )
    .unwrap();
    assert!(single(&m).reminders.is_empty() && !m.contains("VALARM"), "{m}");
    // Nine in the morning of the day itself, and too many or too far.
    let (_, g) = create(&New { reminders: Some(vec![-540]), ..new("2026-05-04", "2026-05-05") }).unwrap();
    assert_eq!(single(&g).reminders, [-540], "{g}");
    for r in [vec![50_000], vec![-2000], vec![1, 2, 3, 4, 5, 6]] {
        assert!(create(&New { reminders: Some(r), ..new("2026-05-04", "2026-05-05") }).is_err())
    }
    // Another program's alarm that sends mail isn't a notice.
    let x = cal(
        "BEGIN:VEVENT\nUID:a\nSUMMARY:x\nDTSTART:20260504T090000Z\nBEGIN:VALARM\nACTION:EMAIL\nTRIGGER:-PT5M\nEND:VALARM\nBEGIN:VALARM\nACTION:DISPLAY\nTRIGGER:-PT1H30M\nEND:VALARM\nEND:VEVENT",
    );
    assert_eq!(single(&x).reminders, [90]);
}
#[test]
fn invite_reply_and_cancellation() {
    let who = MailAddress { name: "Anna, A.".into(), address: "anna@example.com".into() };
    let n = New {
        reminders: Some(vec![10]),
        invite: Some(Invite {
            from: who.clone(),
            a: people(&["bruno@example.com", "carla@example.com"]),
            our_own: true,
        }),
        ..new("2026-05-04T09:00:00Z", "2026-05-04T10:00:00Z")
    };
    let (uid, s) = create(&n).unwrap();
    assert_eq!(
        our_guests(&s).unwrap().unwrap(),
        ("anna@example.com".into(), vec!["bruno@example.com".into(), "carla@example.com".into()]),
        "{s}"
    );
    let i = by_invite(&s, false).unwrap();
    assert!(i.contains("METHOD:REQUEST") && !i.contains("VALARM") && !i.contains("SCHEDULE-AGENT"), "{i}");
    let seen = invites(&i, "Europe/Berlin").unwrap().remove(0);
    assert!(seen.asks && seen.reply.is_none() && !seen.cancelled);
    // Bruno answers, and the answer ends next to his name only.
    let (recipient_of, title, r) =
        response(&i, &MailAddress { name: "Bruno".into(), address: "bruno@example.com".into() }, "tentative").unwrap();
    assert_eq!((&*recipient_of, &*title), ("anna@example.com", "Città, a; b\\c"));
    assert!(r.contains("METHOD:REPLY") && !r.contains("carla@"), "{r}");
    let l = invites(&r, "Europe/Berlin").unwrap().remove(0);
    let who_replies = l.reply.clone().unwrap();
    assert!(!l.asks && !l.cancelled && l.event.uid == uid && who_replies.state == "tentative");
    let after = mark_reply(&s, &who_replies).unwrap().unwrap();
    assert_eq!(single(&after).guests.iter().map(|g| g.state).collect::<Vec<_>>(), ["tentative", "waiting"]);
    assert!(
        mark_reply(&s, &Invited { address: "intruso@example.com".into(), name: String::new(), state: "accepted" })
            .unwrap()
            .is_none()
    );
    // Whoever was removed gets a cancellation, and only the others remain.
    let m = modify(
        &after,
        None,
        "2026-05-04T09:00:00Z",
        &New {
            invite: Some(Invite { from: who, a: people(&["bruno@example.com"]), our_own: true }),
            ..new("2026-05-04T09:00:00Z", "2026-05-04T10:00:00Z")
        },
    )
    .unwrap();
    assert_eq!(
        single(&m).guests.iter().map(|g| (g.address.as_str(), g.state)).collect::<Vec<_>>(),
        [("bruno@example.com", "tentative")],
        "{m}"
    );
    assert!(invites(&by_invite(&m, true).unwrap(), "Europe/Berlin").unwrap()[0].cancelled);
    // One moved to another time has to be answered again.
    let m = modify(
        &m,
        None,
        "2026-05-04T09:00:00Z",
        &New {
            invite: Some(Invite {
                from: people(&["anna@example.com"]).remove(0),
                a: people(&["bruno@example.com"]),
                our_own: true,
            }),
            ..new("2026-05-05T09:00:00Z", "2026-05-05T10:00:00Z")
        },
    )
    .unwrap();
    assert_eq!(single(&m).guests[0].state, "waiting", "{m}");
    assert!(m.contains("CN=\"Anna, A.\"") && !m.contains("CN=:"), "{m}");
}
#[test]
fn only_true_meetings() {
    for (t, r) in [
        ("Entra: https://meet.google.com/abc-defg-hij.", Some("https://meet.google.com/abc-defg-hij")),
        ("https://us02web.zoom.us/j/123?pwd=x", Some("https://us02web.zoom.us/j/123?pwd=x")),
        ("https://meet.google.com.ladro.example/abc", None),
        ("https://zoom.us.example.com/j/1", None),
        ("niente", None),
    ] {
        assert_eq!(meeting(t).as_deref(), r, "{t}")
    }
}
