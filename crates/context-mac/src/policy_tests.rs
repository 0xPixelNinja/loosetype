use std::cell::{Cell, RefCell};

use super::*;

#[derive(Clone)]
struct Simulated {
    role: Result<&'static str, Fault>,
    subrole: Result<&'static str, Fault>,
    text: Vec<u16>,
    selection: Result<(usize, usize), Fault>,
    counts: bool,
    ranges: Result<(), Fault>,
    asked: std::rc::Rc<RefCell<Vec<&'static str>>>,
}

impl Simulated {
    /// A field with `|` where the cursor is, or around the selection.
    fn with(marked: &str) -> Self {
        let mut parts = marked
            .split('|')
            .map(|p| p.encode_utf16().collect::<Vec<_>>());
        let before = parts.next().unwrap_or_default();
        let mut selected = parts.next().unwrap_or_default();
        let after = match parts.next() {
            Some(after) => after,
            None => std::mem::take(&mut selected),
        };
        Self {
            role: Ok("AXTextArea"),
            subrole: Err(Fault::Absent),
            selection: Ok((before.len(), selected.len())),
            text: [before, selected, after].concat(),
            counts: true,
            ranges: Ok(()),
            asked: Default::default(),
        }
    }

    fn ask(&self, what: &'static str) {
        self.asked.borrow_mut().push(what);
    }

    fn asked_for_text(&self) -> bool {
        let asked = self.asked.borrow();
        asked
            .iter()
            .any(|a| ["selection", "range", "value"].contains(a))
    }
}

impl Field for Simulated {
    fn role(&self) -> Result<String, Fault> {
        self.ask("role");
        self.role.map(str::to_owned)
    }

    fn subrole(&self) -> Result<String, Fault> {
        self.ask("subrole");
        self.subrole.map(str::to_owned)
    }

    fn selection(&self) -> Result<Span, Fault> {
        self.ask("selection");
        self.selection.map(|(start, length)| Span { start, length })
    }

    fn length(&self) -> Result<usize, Fault> {
        if self.counts {
            Ok(self.text.len())
        } else {
            Err(Fault::Absent)
        }
    }

    fn text_in(&self, span: Span) -> Result<Vec<u16>, Fault> {
        self.ask("range");
        self.ranges?;
        self.text
            .get(span.start..span.start + span.length)
            .map(<[u16]>::to_vec)
            .ok_or(Fault::Failed)
    }

    fn value(&self, max: usize) -> Result<Vec<u16>, Fault> {
        self.ask("value");
        if self.text.len() > max {
            return Err(Fault::Absent);
        }
        Ok(self.text.clone())
    }
}

struct Desktop {
    field: Result<Simulated, Fault>,
    trusted: bool,
    secure_from: usize,
    checks: Cell<usize>,
    focus_asked: Cell<bool>,
}

impl Desktop {
    fn with(field: Simulated) -> Self {
        Self {
            field: Ok(field),
            trusted: true,
            secure_from: usize::MAX,
            checks: Cell::new(0),
            focus_asked: Cell::new(false),
        }
    }
}

impl System for Desktop {
    type Field = Simulated;

    fn secure_input(&self) -> bool {
        self.checks.set(self.checks.get() + 1);
        self.checks.get() >= self.secure_from
    }

    fn trusted(&self) -> bool {
        self.trusted
    }

    fn focused(&self, _app_id: &str) -> Result<Simulated, Fault> {
        self.focus_asked.set(true);
        self.field.clone()
    }
}

fn request() -> Request {
    Request {
        app_id: Some("org.example.editor".into()),
        app: App::Readable,
        password_field: false,
        chars_each_side: 5,
    }
}

fn read_marked(field: Simulated) -> Outcome {
    read(&Desktop::with(field), &request())
}

fn text(before: &str, selected: &str, after: &str) -> Outcome {
    Outcome::Text {
        before: before.into(),
        selected: selected.into(),
        after: after.into(),
    }
}

#[test]
fn reads_around_the_cursor_up_to_the_limit() {
    let outcome = read_marked(Simulated::with("abcdefgh|ijklmnop"));
    assert_eq!(outcome, text("defgh", "", "ijklm"));
}

#[test]
fn a_long_selection_is_cut_and_the_rest_starts_after_all_of_it() {
    let outcome = read_marked(Simulated::with("ab|0123456789abcdef|yz"));
    assert_eq!(outcome, text("ab", "01234", "yz"));
}

#[test]
fn characters_of_two_units_stay_whole() {
    // Ten units are read on each side: both ends fall inside a pair.
    let marked = format!("{}x|x{}", "😀".repeat(8), "😀".repeat(8));
    let outcome = read_marked(Simulated::with(&marked));
    assert_eq!(outcome, text("😀😀😀😀x", "", "x😀😀😀😀"));
}

#[test]
fn a_cursor_inside_a_character_gives_no_broken_halves() {
    let mut field = Simulated::with("a😀b|");
    field.selection = Ok((2, 0));
    assert_eq!(read_marked(field), text("a", "", "b"));
}

#[test]
fn a_selection_past_the_end_is_the_end() {
    let mut field = Simulated::with("abc|");
    field.selection = Ok((90, usize::MAX));
    assert_eq!(read_marked(field), text("abc", "", ""));
}

#[test]
fn a_small_value_stands_in_for_missing_ranges() {
    let mut field = Simulated::with("one |two| six");
    field.ranges = Err(Fault::Absent);
    assert_eq!(read_marked(field), text("one ", "two", " six"));
}

#[test]
fn a_large_value_is_not_read() {
    let mut field = Simulated::with(&format!("{}|", "a".repeat(21)));
    field.ranges = Err(Fault::Absent);
    let asked = field.asked.clone();
    assert_eq!(read_marked(field), Outcome::Unavailable);
    assert!(!asked.borrow().contains(&"value"));
}

#[test]
fn without_a_character_count_only_a_small_value_is_used() {
    let mut field = Simulated::with("ab|cd");
    field.counts = false;
    assert_eq!(read_marked(field), text("ab", "", "cd"));

    let mut field = Simulated::with(&format!("{}|", "a".repeat(21)));
    field.counts = false;
    assert_eq!(read_marked(field), Outcome::Unavailable);
}

#[test]
fn a_password_field_is_never_read() {
    let mut field = Simulated::with("secret|");
    field.role = Ok("AXTextField");
    field.subrole = Ok("AXSecureTextField");
    let watched = field.clone();
    assert_eq!(read_marked(field), Outcome::PasswordField);
    assert!(!watched.asked_for_text());
}

#[test]
fn an_unanswered_subrole_reads_nothing() {
    for (fault, outcome) in [
        (Fault::Failed, Outcome::Unavailable),
        (Fault::TimedOut, Outcome::TimedOut),
    ] {
        let mut field = Simulated::with("secret|");
        field.subrole = Err(fault);
        let watched = field.clone();
        assert_eq!(read_marked(field), outcome);
        assert!(!watched.asked_for_text());
    }
}

#[test]
fn unknown_fields_are_skipped() {
    for role in [Ok("AXWebArea"), Ok("AXButton"), Err(Fault::Absent)] {
        let mut field = Simulated::with("page|");
        field.role = role;
        let watched = field.clone();
        assert_eq!(read_marked(field), Outcome::UnknownField);
        assert!(!watched.asked_for_text());
    }
}

#[test]
fn secure_input_and_blocked_apps_stop_before_the_other_app_is_asked() {
    let cases = [
        (1, App::Readable, false, Outcome::PasswordField),
        (usize::MAX, App::Readable, true, Outcome::PasswordField),
        (usize::MAX, App::Terminal, false, Outcome::Terminal),
        (
            usize::MAX,
            App::PasswordManager,
            false,
            Outcome::PasswordManager,
        ),
    ];
    for (secure_from, app, password_field, expected) in cases {
        let mut desktop = Desktop::with(Simulated::with("x|"));
        desktop.secure_from = secure_from;
        let request = Request {
            app,
            password_field,
            ..request()
        };
        assert_eq!(read(&desktop, &request), expected);
        assert!(!desktop.focus_asked.get());
    }
}

#[test]
fn secure_input_that_starts_during_the_read_drops_the_text() {
    let mut desktop = Desktop::with(Simulated::with("typed|"));
    desktop.secure_from = 2;
    assert_eq!(read(&desktop, &request()), Outcome::PasswordField);
}

#[test]
fn no_permission_and_no_focus() {
    let mut desktop = Desktop::with(Simulated::with("x|"));
    desktop.trusted = false;
    assert_eq!(read(&desktop, &request()), Outcome::NoAccess);
    assert!(!desktop.focus_asked.get());

    let nowhere = Request {
        app_id: None,
        ..request()
    };
    let desktop = Desktop::with(Simulated::with("x|"));
    assert_eq!(read(&desktop, &nowhere), Outcome::Unavailable);
    assert!(!desktop.focus_asked.get());
}

#[test]
fn failures_of_the_other_app_keep_their_meaning() {
    for (fault, outcome) in [
        (Fault::Absent, Outcome::Unavailable),
        (Fault::NoAccess, Outcome::NoAccess),
        (Fault::TimedOut, Outcome::TimedOut),
    ] {
        let mut desktop = Desktop::with(Simulated::with("x|"));
        desktop.field = Err(fault);
        assert_eq!(read(&desktop, &request()), outcome);

        let mut field = Simulated::with("x|");
        field.ranges = Err(fault);
        field.text = vec![b'a'.into(); 21];
        assert_eq!(read_marked(field), outcome);
    }
}
