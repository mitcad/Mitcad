// SPDX-License-Identifier: MIT
//! Sign-in: OAuth 2.0's authorization code flow with PKCE (S256) and a
//! loopback redirect (RFC 8252), and the token endpoint's refresh and
//! revocation.
//!
//! [`start`] makes the code verifier, the state and a listener on
//! 127.0.0.1 with a port of the system's choice, and gives the address the
//! application opens in the browser. [`wait`] answers the browser's one
//! request to `/callback` with a short page, checks the state, and trades
//! the code for tokens. Nothing of it is written to disk; the refresh
//! token goes to the application, which keeps it in the system keychain.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use mitcad_vcs::remote::Control;
use reqwest::header::CONTENT_TYPE;
use serde::Serialize;

use crate::error::{CloudError, ErrorClass, Result};
use crate::http::{CLIENT_ID, Service, answer, client, encode, failure, form, network};
use crate::session;
use crate::types::{Account, TokenResponse};

/// How long the browser has to come back (the design's 5 minutes).
pub const SIGN_IN_TIME: Duration = Duration::from_secs(5 * 60);
/// The scopes the application asks for.
const SCOPE: &str = "read write manage";
/// The callback's path on the loopback listener.
const CALLBACK: &str = "/callback";

struct Pending {
    service: Service,
    listener: TcpListener,
    verifier: String,
    state: String,
    redirect: String,
    started: Instant,
}

static PENDING: Mutex<BTreeMap<String, Pending>> = Mutex::new(BTreeMap::new());

fn pending() -> std::sync::MutexGuard<'static, BTreeMap<String, Pending>> {
    PENDING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Random bytes from the operating system.
pub(crate) fn random_bytes(count: usize) -> Vec<u8> {
    use ring::rand::SecureRandom;
    let mut data = vec![0u8; count];
    ring::rand::SystemRandom::new()
        .fill(&mut data)
        .expect("the system's random generator works");
    data
}

/// Random bytes from the operating system, as URL-safe text.
pub(crate) fn random_text(bytes: usize) -> String {
    URL_SAFE_NO_PAD.encode(random_bytes(bytes))
}

/// PKCE's S256 challenge of a verifier.
pub fn challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(ring::digest::digest(
        &ring::digest::SHA256,
        verifier.as_bytes(),
    ))
}

/// A sign-in under way: the address to open in the browser.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Started {
    /// The key of [`wait`] and [`cancel`].
    pub pending: String,
    /// The authorization address to open in the browser (also shown, to
    /// copy into a browser by hand).
    pub url: String,
}

pub fn start(service: &Service) -> Result<Started> {
    let listener = TcpListener::bind(("127.0.0.1", 0))
        .map_err(|e| CloudError::io("cannot listen for the browser's answer", &e))?;
    listener
        .set_nonblocking(true)
        .map_err(|e| CloudError::io("cannot listen for the browser's answer", &e))?;
    let port = listener
        .local_addr()
        .map_err(|e| CloudError::io("cannot listen for the browser's answer", &e))?
        .port();
    let verifier = random_text(32);
    let state = random_text(16);
    let redirect = format!("http://127.0.0.1:{port}{CALLBACK}");
    let mut url = service.url("oauth/authorize")?;
    url.set_query(Some(&format!(
        "response_type=code&client_id={}&redirect_uri={}&code_challenge={}&code_challenge_method=S256&state={}&scope={}",
        encode(CLIENT_ID),
        encode(&redirect),
        encode(&challenge(&verifier)),
        encode(&state),
        encode(SCOPE)
    )));
    let key = random_text(12);
    let mut all = pending();
    // Sign-ins left behind (the application closed its dialog) go.
    all.retain(|_, old| old.started.elapsed() < SIGN_IN_TIME * 2);
    all.insert(
        key.clone(),
        Pending {
            service: service.clone(),
            listener,
            verifier,
            state,
            redirect,
            started: Instant::now(),
        },
    );
    Ok(Started {
        pending: key,
        url: url.to_string(),
    })
}

/// Stops a sign-in under way; its listener closes.
pub fn cancel(key: &str) -> bool {
    pending().remove(key).is_some()
}

/// What the browser's request to the callback says.
enum Callback {
    Code(String),
    /// The user refused, or the service reported an error.
    Refused(String),
    /// Not the callback (a favicon), or a state that is not ours.
    Other,
}

fn parse_callback(head: &str, state: &str) -> Callback {
    let Some(target) = head.lines().next().and_then(|line| {
        let mut words = line.split(' ');
        (words.next() == Some("GET"))
            .then(|| words.next())
            .flatten()
    }) else {
        return Callback::Other;
    };
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != CALLBACK {
        return Callback::Other;
    }
    let mut fields = BTreeMap::new();
    for pair in query.split('&') {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        fields.insert(decode(name), decode(value));
    }
    if fields.get("state").map(String::as_str) != Some(state) {
        return Callback::Other;
    }
    if let Some(error) = fields.get("error") {
        return Callback::Refused(error.clone());
    }
    match fields.get("code") {
        Some(code) if !code.is_empty() => Callback::Code(code.clone()),
        _ => Callback::Refused("no code".to_owned()),
    }
}

/// Percent-decoding of a query value (`+` is a space).
fn decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 2 < bytes.len() => {
                let hex = |b: u8| (b as char).to_digit(16);
                match (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                    (Some(high), Some(low)) => {
                        out.push((high * 16 + low) as u8);
                        i += 3;
                        continue;
                    }
                    _ => out.push(b'%'),
                }
            }
            b'+' => out.push(b' '),
            byte => out.push(byte),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

const PAGE_DONE: &str = "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>MitCad Cloud</title></head>\
<body style=\"font-family:system-ui,sans-serif;max-width:32rem;margin:4rem auto;padding:0 1rem\">\
<h1>You are signed in to MitCad Cloud</h1><p>You can close this tab and return to MitCad.</p></body></html>";
const PAGE_REFUSED: &str = "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>MitCad Cloud</title></head>\
<body style=\"font-family:system-ui,sans-serif;max-width:32rem;margin:4rem auto;padding:0 1rem\">\
<h1>Sign-in did not finish</h1><p>Return to MitCad and try again.</p></body></html>";

fn respond(stream: &mut TcpStream, status: &str, body: &str) {
    let _ = write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.flush();
}

fn read_head(stream: &mut TcpStream) -> Option<String> {
    stream.set_nonblocking(false).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut head = Vec::new();
    let mut byte = [0u8; 1024];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") && head.len() < 16 * 1024 {
        let read = stream.read(&mut byte).ok()?;
        if read == 0 {
            break;
        }
        head.extend_from_slice(&byte[..read]);
    }
    Some(String::from_utf8_lossy(&head).into_owned())
}

/// The signed-in account of a finished sign-in.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SignedIn {
    pub account: Account,
}

/// Waits for the browser's answer to the sign-in `key` (up to
/// [`SIGN_IN_TIME`] from its start, or until it is cancelled), then trades
/// the code for tokens and starts the session.
pub fn wait(key: &str, control: Option<&Control>) -> Result<SignedIn> {
    loop {
        let code = {
            let mut all = pending();
            let Some(sign_in) = all.get(key) else {
                return Err(CloudError::new(
                    ErrorClass::Cancelled,
                    "the sign-in was cancelled",
                ));
            };
            if control.is_some_and(Control::is_cancelled) {
                all.remove(key);
                return Err(CloudError::new(
                    ErrorClass::Cancelled,
                    "the sign-in was cancelled",
                ));
            }
            if sign_in.started.elapsed() > SIGN_IN_TIME {
                all.remove(key);
                return Err(CloudError::new(
                    ErrorClass::TimedOut,
                    "the browser did not answer within 5 minutes",
                ));
            }
            match sign_in.listener.accept() {
                Ok((mut stream, _)) => match read_head(&mut stream)
                    .map(|head| parse_callback(&head, &sign_in.state))
                    .unwrap_or(Callback::Other)
                {
                    Callback::Code(code) => {
                        respond(&mut stream, "200 OK", PAGE_DONE);
                        Some(code)
                    }
                    Callback::Refused(why) => {
                        respond(&mut stream, "200 OK", PAGE_REFUSED);
                        all.remove(key);
                        return Err(CloudError::new(
                            ErrorClass::Cancelled,
                            "the sign-in was refused in the browser",
                        )
                        .with_detail(serde_json::json!({"code": why})));
                    }
                    Callback::Other => {
                        respond(&mut stream, "404 Not Found", "");
                        None
                    }
                },
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => None,
                Err(e) => return Err(CloudError::io("the browser's answer could not be read", &e)),
            }
        };
        match code {
            Some(code) => {
                let sign_in = pending().remove(key).ok_or_else(|| {
                    CloudError::new(ErrorClass::Cancelled, "the sign-in was cancelled")
                })?;
                let tokens = exchange(
                    &sign_in.service,
                    &code,
                    &sign_in.redirect,
                    &sign_in.verifier,
                )?;
                let account = session::start(sign_in.service, tokens)?;
                return Ok(SignedIn { account });
            }
            None => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

fn token_call(service: &Service, body: String) -> Result<TokenResponse> {
    let response = client()
        .post(service.url("oauth/token")?)
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(body)
        .send()
        .map_err(|e| network(&e))?;
    if response.status().as_u16() == 400 || response.status().as_u16() == 401 {
        // RFC 6749 5.2: invalid_grant is an ended sign-in.
        let mut error = failure(response);
        if error.code() == Some("invalid_grant") || error.class == ErrorClass::BadRequest {
            error.class = ErrorClass::SignInEnded;
            error.message = "your MitCad Cloud sign-in has ended".to_owned();
        }
        return Err(error);
    }
    answer(response)
}

fn exchange(
    service: &Service,
    code: &str,
    redirect: &str,
    verifier: &str,
) -> Result<TokenResponse> {
    token_call(
        service,
        form(&[
            ("grant_type", "authorization_code"),
            ("client_id", CLIENT_ID),
            ("code", code),
            ("redirect_uri", redirect),
            ("code_verifier", verifier),
        ]),
    )
}

pub(crate) fn refresh(service: &Service, refresh_token: &str) -> Result<TokenResponse> {
    token_call(
        service,
        form(&[
            ("grant_type", "refresh_token"),
            ("client_id", CLIENT_ID),
            ("refresh_token", refresh_token),
        ]),
    )
}

/// Revokes a refresh token (RFC 7009); a service that cannot be reached
/// is not an error (the token is forgotten here either way).
pub(crate) fn revoke(service: &Service, refresh_token: &str) {
    if let Ok(url) = service.url("oauth/revoke") {
        let _ = client()
            .post(url)
            .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(form(&[
                ("token", refresh_token),
                ("token_type_hint", "refresh_token"),
                ("client_id", CLIENT_ID),
            ]))
            .send();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn challenge_is_rfc7636_s256() {
        // RFC 7636, appendix B.
        assert_eq!(
            challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn callback_needs_our_state() {
        let head = "GET /callback?code=abc&state=s1 HTTP/1.1\r\nHost: x\r\n\r\n";
        assert!(matches!(parse_callback(head, "s1"), Callback::Code(code) if code == "abc"));
        assert!(matches!(parse_callback(head, "s2"), Callback::Other));
        let refused = "GET /callback?error=access_denied&state=s1 HTTP/1.1\r\n\r\n";
        assert!(matches!(
            parse_callback(refused, "s1"),
            Callback::Refused(_)
        ));
        assert!(matches!(
            parse_callback("GET /favicon.ico HTTP/1.1\r\n\r\n", "s1"),
            Callback::Other
        ));
    }

    #[test]
    fn decodes_percent_and_plus() {
        assert_eq!(decode("a%2Fb+c%"), "a/b c%");
        assert_eq!(decode("%e2%82%ac"), "\u{20ac}");
    }
}
