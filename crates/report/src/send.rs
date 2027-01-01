use std::time::Duration;

use reqwest::StatusCode;
use reqwest::blocking::Client;
use reqwest::header::CONTENT_TYPE;
use reqwest::redirect::Policy;
use sentry::types::Dsn;

const REQUEST_LIMIT: Duration = Duration::from_secs(10);

pub(crate) enum Outcome {
    Accepted,
    /// The server will never take this one.
    Refused,
    /// Try again later.
    Failed,
}

pub(crate) fn client() -> Option<Client> {
    Client::builder()
        .timeout(REQUEST_LIMIT)
        // A report goes to the address we were given and nowhere else.
        .redirect(Policy::none())
        .referer(false)
        .build()
        .ok()
}

pub(crate) fn post(client: &Client, dsn: &Dsn, envelope: Vec<u8>) -> Outcome {
    let response = client
        .post(dsn.envelope_api_url().as_str())
        .header(CONTENT_TYPE, "application/x-sentry-envelope")
        .header("X-Sentry-Auth", dsn.to_auth(None).to_string())
        .body(envelope)
        .send();
    match response.map(|r| r.status()) {
        Ok(status) if status.is_success() => Outcome::Accepted,
        Ok(StatusCode::BAD_REQUEST | StatusCode::PAYLOAD_TOO_LARGE) => Outcome::Refused,
        _ => Outcome::Failed,
    }
}
