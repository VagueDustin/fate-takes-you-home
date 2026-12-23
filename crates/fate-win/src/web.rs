// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Fetching something over HTTPS, through Windows.
//!
//! WinHTTP follows redirects, uses the proxy Windows is set to use and trusts the certificates
//! Windows trusts, none of which the app then has to do for itself. Everything here blocks, so it
//! belongs on a thread of its own.

use std::ffi::c_void;
use std::io::{self, Write};
use std::ops::ControlFlow;

use windows::Win32::Networking::WinHttp::{
    WINHTTP_ACCESS_TYPE, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_DISABLE_COOKIES,
    WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_OPTION_DISABLE_FEATURE,
    WINHTTP_OPTION_REDIRECT_POLICY, WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP,
    WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
};
use windows::core::{HSTRING, PCWSTR, w};

/// How long to find the server and to connect to it, in milliseconds.
const TO_CONNECT: i32 = 15_000;

/// How long it may say nothing at all once connected, in milliseconds.
const TO_ANSWER: i32 = 30_000;

const CHUNK: usize = 64 * 1024;

/// Why something could not be fetched.
#[derive(Debug, thiserror::Error)]
pub enum WebError {
    /// Only `https` addresses are asked for anything.
    #[error("'{0}' is not a secure web address.")]
    NotSecure(String),
    /// The server could not be reached, or the connection broke.
    #[error("The server could not be reached: {0}")]
    Unreachable(#[from] windows::core::Error),
    /// The server answered with something other than what was asked for.
    #[error("The server answered with status {0}.")]
    Refused(u32),
    /// There was more of it than there should be, or less.
    #[error("The server sent {got} bytes instead of {wanted}.")]
    WrongLength {
        /// How much there should have been.
        wanted: u64,
        /// How much there was when it was given up on.
        got: u64,
    },
    /// It could not be written where it was meant to go.
    #[error("It could not be saved: {0}")]
    NotSaved(#[from] io::Error),
    /// The caller asked for it to stop.
    #[error("It was stopped.")]
    Stopped,
}

/// Fetches a short text, giving up when it turns out longer than `limit` bytes.
///
/// `agent` is all the server is told about the app, so it should be no more than its name and
/// version.
///
/// # Errors
///
/// When the address is not `https`, the server cannot be reached, or it answers with anything but
/// success.
pub fn fetch(url: &str, agent: &str, accept: &str, limit: usize) -> Result<Vec<u8>, WebError> {
    let address = Address::secure(url)?;
    let mut body = Vec::new();
    get(&address, agent, accept, &mut |chunk| {
        body.extend_from_slice(chunk);
        if body.len() > limit {
            return Err(WebError::WrongLength {
                wanted: limit as u64,
                got: body.len() as u64,
            });
        }
        Ok(())
    })?;
    Ok(body)
}

/// Fetches a file of a known length into `to`, saying how much of it is here after every piece.
///
/// # Errors
///
/// As [`fetch`], and when `progress` says to stop, the file cannot be written, or its length is
/// not `length`.
pub fn download(
    url: &str,
    agent: &str,
    length: u64,
    to: &mut dyn Write,
    progress: &mut dyn FnMut(u64) -> ControlFlow<()>,
) -> Result<(), WebError> {
    save(&Address::secure(url)?, agent, length, to, progress)
}

fn save(
    address: &Address<'_>,
    agent: &str,
    wanted: u64,
    to: &mut dyn Write,
    progress: &mut dyn FnMut(u64) -> ControlFlow<()>,
) -> Result<(), WebError> {
    let mut got = 0;
    get(address, agent, "application/octet-stream", &mut |chunk| {
        got += chunk.len() as u64;
        if got > wanted {
            return Err(WebError::WrongLength { wanted, got });
        }
        to.write_all(chunk)?;
        match progress(got) {
            ControlFlow::Continue(()) => Ok(()),
            ControlFlow::Break(()) => Err(WebError::Stopped),
        }
    })?;
    if got == wanted {
        Ok(())
    } else {
        Err(WebError::WrongLength { wanted, got })
    }
}

/// The parts of an address that WinHTTP wants separately.
#[derive(Debug, PartialEq, Eq)]
struct Address<'a> {
    host: &'a str,
    port: u16,
    path: &'a str,
    access: WINHTTP_ACCESS_TYPE,
    flags: WINHTTP_OPEN_REQUEST_FLAGS,
}

impl<'a> Address<'a> {
    fn secure(url: &'a str) -> Result<Self, WebError> {
        url.strip_prefix("https://")
            .and_then(|rest| Self::parts(rest, 443))
            .map(|(host, port, path)| Self {
                host,
                port,
                path,
                access: WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                flags: WINHTTP_FLAG_SECURE,
            })
            .ok_or_else(|| WebError::NotSecure(url.to_owned()))
    }

    fn parts(rest: &'a str, usual_port: u16) -> Option<(&'a str, u16, &'a str)> {
        let (server, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
        let (host, port) = match server.split_once(':') {
            Some((host, port)) => (host, port.parse().ok()?),
            None => (server, usual_port),
        };
        // A name before an at sign would be an account, which nothing here has.
        let named = !host.is_empty()
            && host
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-'));
        let plain = path.bytes().all(|byte| byte.is_ascii_graphic());
        (named && plain).then_some((host, port, path))
    }
}

/// A WinHTTP handle, closed when dropped.
struct Handle(*mut c_void);

impl Handle {
    fn of(raw: *mut c_void) -> windows::core::Result<Self> {
        if raw.is_null() {
            Err(windows::core::Error::from_thread())
        } else {
            Ok(Self(raw))
        }
    }

    fn set(&self, option: u32, value: u32) -> windows::core::Result<()> {
        // SAFETY: the handle is open, and both options used here are a DWORD.
        unsafe { WinHttpSetOption(Some(self.0), option, Some(&value.to_ne_bytes())) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: opened by `of` and closed only here, after anything opened from it.
        if let Err(error) = unsafe { WinHttpCloseHandle(self.0) } {
            log::debug!("Could not close a connection: {error}");
        }
    }
}

fn get(
    address: &Address<'_>,
    agent: &str,
    accept: &str,
    each: &mut dyn FnMut(&[u8]) -> Result<(), WebError>,
) -> Result<(), WebError> {
    let agent = HSTRING::from(agent);
    let host = HSTRING::from(address.host);
    let path = HSTRING::from(address.path);
    let accept = HSTRING::from(accept);
    let accepted = [PCWSTR(accept.as_ptr()), PCWSTR::null()];

    // SAFETY: every string outlives the calls it is given to, `accepted` ends in a null, and each
    // handle is dropped before the one it was opened from.
    let (_session, _connection, request) = unsafe {
        let none = PCWSTR::null();
        let session = Handle::of(WinHttpOpen(&agent, address.access, none, none, 0))?;
        WinHttpSetTimeouts(session.0, TO_CONNECT, TO_CONNECT, TO_ANSWER, TO_ANSWER)?;
        let connection = Handle::of(WinHttpConnect(session.0, &host, address.port, 0))?;
        let request = Handle::of(WinHttpOpenRequest(
            connection.0,
            w!("GET"),
            &path,
            none,
            none,
            accepted.as_ptr(),
            address.flags,
        ))?;
        (session, connection, request)
    };
    // Downloads are handed on to another server. It has to be a secure one too.
    request.set(
        WINHTTP_OPTION_REDIRECT_POLICY,
        WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP,
    )?;
    request.set(WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_DISABLE_COOKIES)?;

    // SAFETY: the request is open, and there is nothing to send but the request itself.
    unsafe {
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
    }
    let status = status(&request)?;
    if status != 200 {
        return Err(WebError::Refused(status));
    }

    let mut chunk = vec![0; CHUNK];
    loop {
        let mut read = 0;
        // SAFETY: Windows writes no more than the length it is given, which is the buffer's.
        unsafe {
            WinHttpReadData(
                request.0,
                chunk.as_mut_ptr().cast(),
                CHUNK as u32,
                &raw mut read,
            )?;
        }
        if read == 0 {
            return Ok(());
        }
        each(&chunk[..read as usize])?;
    }
}

fn status(request: &Handle) -> windows::core::Result<u32> {
    let mut status = 0_u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: asked for as a number, the status is written as exactly one DWORD.
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &raw mut size,
            std::ptr::null_mut(),
        )?;
    }
    Ok(status)
}

#[cfg(test)]
mod tests {
    use std::io::{BufRead as _, BufReader};
    use std::net::TcpListener;
    use std::thread::{self, JoinHandle};

    use windows::Win32::Networking::WinHttp::WINHTTP_ACCESS_TYPE_NO_PROXY;

    use super::*;

    /// A server on this computer that gives one answer and then hands back what it was asked.
    fn serve(answer: Vec<u8>) -> (u16, JoinHandle<String>) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let request: Vec<String> = BufReader::new(stream.try_clone().unwrap())
                .lines()
                .map_while(Result::ok)
                .take_while(|line| !line.is_empty())
                .collect();
            // A client that gave up half way is one of the things being tested.
            let _ = stream.write_all(&answer);
            request.join("\n")
        });
        (port, server)
    }

    /// Nothing outside the tests may leave out the encryption, so only they can say so.
    fn local(port: u16) -> Address<'static> {
        Address {
            host: "127.0.0.1",
            port,
            path: "/great-hall?x=1",
            access: WINHTTP_ACCESS_TYPE_NO_PROXY,
            flags: WINHTTP_OPEN_REQUEST_FLAGS(0),
        }
    }

    fn answer(status: &str, body: &[u8]) -> Vec<u8> {
        let head = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        [head.as_bytes(), body].concat()
    }

    fn save_from(answer: Vec<u8>, wanted: u64) -> (Result<(), WebError>, Vec<u8>, String) {
        let (port, server) = serve(answer);
        let mut file = Vec::new();
        let result = save(&local(port), "Test/1.0", wanted, &mut file, &mut |_| {
            ControlFlow::Continue(())
        });
        (result, file, server.join().unwrap())
    }

    #[test]
    fn a_file_arrives_whole_and_the_server_learns_only_the_agent() {
        let body = vec![7; 300_000];
        let (result, file, asked) = save_from(answer("200 OK", &body), 300_000);
        result.unwrap();
        assert_eq!(file, body);
        assert!(asked.starts_with("GET /great-hall?x=1 HTTP/1.1"));
        let mut names: Vec<_> = asked
            .lines()
            .skip(1)
            .filter_map(|line| line.split(':').next())
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["Accept", "Connection", "Host", "User-Agent"]);
        assert!(asked.contains("User-Agent: Test/1.0"));
    }

    #[test]
    fn a_file_of_the_wrong_length_is_an_error() {
        for wanted in [9, 11] {
            let (result, ..) = save_from(answer("200 OK", &[1; 10]), wanted);
            assert!(
                matches!(result, Err(WebError::WrongLength { .. })),
                "{result:?}"
            );
        }
        let mut cut = answer("200 OK", &[1; 1000]);
        cut.truncate(cut.len() - 500);
        assert!(save_from(cut, 1000).0.is_err());
    }

    #[test]
    fn a_refusal_is_not_saved_as_if_it_were_the_file() {
        let (result, file, _) = save_from(answer("404 Not Found", b"Nothing here"), 12);
        assert!(matches!(result, Err(WebError::Refused(404))), "{result:?}");
        assert!(file.is_empty());
    }

    #[test]
    fn a_download_stops_when_it_is_told_to() {
        let (port, server) = serve(answer("200 OK", &vec![0; 4_000_000]));
        let mut seen = 0;
        let result = save(
            &local(port),
            "Test/1.0",
            4_000_000,
            &mut io::sink(),
            &mut |got| {
                seen = got;
                ControlFlow::Break(())
            },
        );
        assert!(matches!(result, Err(WebError::Stopped)), "{result:?}");
        assert!(seen < 4_000_000);
        server.join().unwrap();
    }

    #[test]
    fn nothing_is_asked_for_in_the_clear() {
        for url in [
            "http://example.invalid/x",
            "ftp://example.invalid",
            "https://",
            "https://somebody@example.invalid/",
            "https://example.invalid/a b",
            "https://example.invalid:port/",
        ] {
            assert!(
                matches!(
                    fetch(url, "Test/1.0", "*/*", 10),
                    Err(WebError::NotSecure(_))
                ),
                "{url}"
            );
        }
        let address = Address::secure("https://example.invalid?page=2").unwrap();
        assert_eq!(address.host, "example.invalid");
        assert_eq!((address.port, address.path), (443, "?page=2"));
    }
}
