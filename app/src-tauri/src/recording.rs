use std::ops::RangeInclusive;
use std::thread;

use loosetype_contracts::{DictationId, EncodedAudio};
use tauri::http::response::Builder;
use tauri::http::{Request, Response, StatusCode, header};
use tauri::{Manager, Runtime, UriSchemeContext, UriSchemeResponder};

use crate::Service;

/// Serves `recording://localhost/<id>` to the main window's audio player.
pub fn serve<R: Runtime>(
    context: UriSchemeContext<'_, R>,
    request: Request<Vec<u8>>,
    responder: UriSchemeResponder,
) {
    let app = context.app_handle().clone();
    let allowed = context.webview_label() == "main";
    let id = DictationId(request.uri().path().trim_start_matches('/').to_owned());
    let range = request.headers().get(header::RANGE);
    let range = range.and_then(|range| range.to_str().ok().map(str::to_owned));
    thread::spawn(move || {
        let audio = allowed
            .then(|| app.state::<Service>().app.recording(id).ok())
            .flatten();
        responder.respond(answer(audio, range.as_deref()));
    });
}

fn answer(audio: Option<EncodedAudio>, range: Option<&str>) -> Response<Vec<u8>> {
    let nothing = |response: Builder| response.body(Vec::new());
    let Some(audio) = audio else {
        return nothing(Response::builder().status(StatusCode::NOT_FOUND)).unwrap_or_default();
    };
    let response = Response::builder()
        .header(header::CONTENT_TYPE, audio.codec.mime())
        .header(header::CACHE_CONTROL, "no-store")
        .header(header::ACCEPT_RANGES, "bytes");
    let bytes = audio.bytes.into_inner();
    let length = bytes.len();
    match range.map_or(Part::Whole, |range| part(range, length)) {
        Part::Whole => response.body(bytes),
        Part::Some(part) => response
            .status(StatusCode::PARTIAL_CONTENT)
            .header(
                header::CONTENT_RANGE,
                format!("bytes {}-{}/{length}", part.start(), part.end()),
            )
            .body(bytes[part].to_vec()),
        Part::Outside => nothing(
            response
                .status(StatusCode::RANGE_NOT_SATISFIABLE)
                .header(header::CONTENT_RANGE, format!("bytes */{length}")),
        ),
    }
    .unwrap_or_default()
}

#[derive(Debug, PartialEq, Eq)]
enum Part {
    Whole,
    Some(RangeInclusive<usize>),
    Outside,
}

/// A range that is not understood, or several at once, gets the whole file, as HTTP allows.
fn part(range: &str, length: usize) -> Part {
    let Some((first, last)) = range
        .strip_prefix("bytes=")
        .and_then(|range| range.split_once('-'))
    else {
        return Part::Whole;
    };
    let (start, end) = match (first.trim(), last.trim()) {
        ("", last) => match last.parse::<usize>() {
            Ok(0) => return Part::Outside,
            Ok(count) => (length.saturating_sub(count), usize::MAX),
            Err(_) => return Part::Whole,
        },
        (first, last) => {
            let last = if last.is_empty() {
                Ok(usize::MAX)
            } else {
                last.parse()
            };
            match (first.parse(), last) {
                (Ok(first), Ok(last)) if first <= last => (first, last),
                _ => return Part::Whole,
            }
        }
    };
    if start >= length {
        return Part::Outside;
    }
    Part::Some(start..=end.min(length - 1))
}

#[cfg(test)]
mod tests {
    use loosetype_contracts::{Codec, Private};

    use super::*;

    fn ask(range: Option<&str>) -> (u16, Option<String>, Vec<u8>) {
        let audio = EncodedAudio {
            codec: Codec::Flac,
            duration_ms: 1,
            bytes: Private::new((0..10).collect()),
        };
        let response = answer(Some(audio), range);
        assert_eq!(response.headers()[header::ACCEPT_RANGES], "bytes");
        let range = response.headers().get(header::CONTENT_RANGE);
        let range = range.map(|range| range.to_str().unwrap().to_owned());
        (response.status().as_u16(), range, response.into_body())
    }

    #[test]
    fn answers_with_the_part_that_was_asked_for() {
        for (range, told, bytes) in [
            ("bytes=2-4", "bytes 2-4/10", vec![2, 3, 4]),
            ("bytes=7-", "bytes 7-9/10", vec![7, 8, 9]),
            ("bytes=8-99", "bytes 8-9/10", vec![8, 9]),
            ("bytes=-3", "bytes 7-9/10", vec![7, 8, 9]),
            ("bytes=-99", "bytes 0-9/10", (0..10).collect()),
        ] {
            assert_eq!(ask(Some(range)), (206, Some(told.into()), bytes), "{range}");
        }
    }

    #[test]
    fn refuses_a_part_outside_the_file() {
        for range in ["bytes=10-", "bytes=10-12", "bytes=-0"] {
            let refused = (416, Some("bytes */10".into()), vec![]);
            assert_eq!(ask(Some(range)), refused, "{range}");
        }
    }

    #[test]
    fn gives_the_whole_file_otherwise() {
        for range in [None, Some("bytes=4-2"), Some("bytes=0-1,4-5"), Some("x")] {
            assert_eq!(ask(range), (200, None, (0..10).collect()), "{range:?}");
        }
        assert_eq!(answer(None, None).status(), StatusCode::NOT_FOUND);
    }
}
