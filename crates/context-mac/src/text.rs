//! Cuts the text around the selection out of a field, in whole characters.

use crate::policy::{Fault, Field, Span};

/// The text before, inside and after the selection, in UTF-16. Each part is long enough to hold
/// `chars` characters, since one character takes at most two units.
pub(crate) fn around(
    field: &impl Field,
    selection: Span,
    chars: usize,
) -> Result<[Vec<u16>; 3], Fault> {
    let units = chars * 2;
    // A value this small costs little to copy whole.
    let small = chars * 4;
    let length = match field.length() {
        Ok(length) => Some(length),
        Err(Fault::Absent | Fault::Failed) => None,
        Err(fault) => return Err(fault),
    };
    if let Some(length) = length {
        match by_range(field, spans(selection, length, units)) {
            Err(Fault::Absent | Fault::Failed) if length <= small => {}
            result => return result,
        }
    }
    let value = field.value(small)?;
    Ok(spans(selection, value.len(), units)
        .map(|span| value[span.start..span.start + span.length].to_vec()))
}

/// The three ranges to read, all inside a field of `length` units.
fn spans(selection: Span, length: usize, units: usize) -> [Span; 3] {
    let start = selection.start.min(length);
    let end = start.saturating_add(selection.length).min(length);
    let before = start.min(units);
    [
        Span {
            start: start - before,
            length: before,
        },
        Span {
            start,
            length: (end - start).min(units),
        },
        Span {
            start: end,
            length: (length - end).min(units),
        },
    ]
}

fn by_range(field: &impl Field, spans: [Span; 3]) -> Result<[Vec<u16>; 3], Fault> {
    let read = |span: Span| match span.length {
        0 => Ok(Vec::new()),
        _ => field.text_in(span),
    };
    let [before, selected, after] = spans;
    Ok([read(before)?, read(selected)?, read(after)?])
}

/// A range can start or end between the two halves of a character.
fn whole(mut units: &[u16]) -> String {
    if let [0xDC00..=0xDFFF, rest @ ..] = units {
        units = rest;
    }
    if let [rest @ .., 0xD800..=0xDBFF] = units {
        units = rest;
    }
    String::from_utf16_lossy(units)
}

pub(crate) fn first_chars(units: &[u16], chars: usize) -> String {
    whole(units).chars().take(chars).collect()
}

pub(crate) fn last_chars(units: &[u16], chars: usize) -> String {
    let text = whole(units);
    let extra = text.chars().count().saturating_sub(chars);
    text.chars().skip(extra).collect()
}
