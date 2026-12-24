//! Ordinary servers on the internet.

use crate::{Error, Result};
use reqwest::blocking::{Client, Response};
use reqwest::header::{CACHE_CONTROL, CONTENT_TYPE};
use reqwest::{StatusCode, Url};
use std::io::Read;
use std::sync::OnceLock;
use std::time::Duration;

/// Nothing that is asked for is nearly as large.
const LIMIT: u64 = 8 << 20;

#[derive(Debug)]
pub struct Image {
    pub bytes: Vec<u8>,
    /// How long the server lets it be used again.
    pub fresh: Duration,
}

fn get(url: &str) -> Result<Response> {
    // Made once, as it keeps connections open for the next answers.
    static CLIENT: OnceLock<Option<Client>> = OnceLock::new();
    let client = CLIENT
        .get_or_init(|| {
            let client = Client::builder()
                .user_agent("cornera-studio")
                .connect_timeout(Duration::from_secs(5))
                .timeout(Duration::from_secs(20));
            client.build().ok()
        })
        .as_ref()
        .ok_or(Error::Protocol)?;
    let url = Url::parse(url).map_err(|_| Error::NotThere)?;
    let answer = client.get(url).send().map_err(|_| Error::Unreachable)?;
    match answer.status() {
        StatusCode::OK => Ok(answer),
        StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => Err(Error::NotAllowed),
        status if status.is_server_error() => Err(Error::Unreachable),
        StatusCode::TOO_MANY_REQUESTS => Err(Error::Unreachable),
        _ => Err(Error::NotThere),
    }
}

pub fn text(url: &str) -> Result<String> {
    let mut text = String::new();
    get(url)?
        .take(LIMIT)
        .read_to_string(&mut text)
        .map_err(|_| Error::Unreachable)?;
    Ok(text)
}

pub fn image(url: &str) -> Result<Image> {
    let answer = get(url)?;
    if !header(&answer, &CONTENT_TYPE).starts_with("image/") {
        // Some say what is wrong in a text and call it a success.
        return Err(Error::NotThere);
    }
    let fresh = fresh(header(&answer, &CACHE_CONTROL));
    let mut bytes = Vec::new();
    answer
        .take(LIMIT)
        .read_to_end(&mut bytes)
        .map_err(|_| Error::Unreachable)?;
    Ok(Image { bytes, fresh })
}

fn header<'a>(answer: &'a Response, name: &reqwest::header::HeaderName) -> &'a str {
    let value = answer.headers().get(name);
    value.and_then(|it| it.to_str().ok()).unwrap_or_default()
}

fn fresh(control: &str) -> Duration {
    let parts = || control.split(',').map(str::trim);
    if parts().any(|it| it.eq_ignore_ascii_case("no-store") || it.eq_ignore_ascii_case("no-cache"))
    {
        return Duration::ZERO;
    }
    let age = parts().find_map(|it| it.strip_prefix("max-age=")?.parse().ok());
    // Nobody means years.
    Duration::from_secs(age.unwrap_or(0).min(365 * 86400))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_how_long_it_may_be_used() {
        assert_eq!(fresh("private, max-age=60").as_secs(), 60);
        assert_eq!(fresh("public, s-maxage=9, max-age=5").as_secs(), 5);
        assert_eq!(fresh("no-store, max-age=5"), Duration::ZERO);
        assert_eq!(fresh(""), Duration::ZERO);
    }
}
