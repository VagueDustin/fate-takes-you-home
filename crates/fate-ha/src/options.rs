// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Everything needed to reach a Home Assistant instance.

use std::fmt;
use std::time::Duration;

use url::Url;

/// The shortest thing worth calling a Long-Lived Access Token.
const SHORTEST_TOKEN: usize = 32;

/// A Long-Lived Access Token, trimmed of whatever whitespace came with the paste.
///
/// It opens somebody's house, so nothing prints it: `Debug` hides it and there is no `Display`.
#[derive(Clone, PartialEq, Eq)]
pub struct AccessToken(String);

impl AccessToken {
    /// The token itself, for the one frame that has to carry it.
    pub(crate) fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for AccessToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("AccessToken(…)")
    }
}

impl From<&str> for AccessToken {
    fn from(token: &str) -> Self {
        Self(token.trim().to_owned())
    }
}

impl From<String> for AccessToken {
    fn from(token: String) -> Self {
        Self::from(token.as_str())
    }
}

/// Whether some text is a Long-Lived Access Token, going by its shape: a JSON Web Token.
///
/// For noticing one that was pasted where an address or a name belongs, before it is shown, logged
/// or looked up as the name of a server.
#[must_use]
pub fn looks_like_token(text: &str) -> bool {
    let parts: Vec<&str> = text.trim().split('.').collect();
    text.trim().starts_with("eyJ")
        && parts.len() == 3
        && parts.iter().all(|part| {
            part.len() > 10
                && part
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        })
}

/// Whether two addresses, as typed, lead to the same server: the same scheme, host and port.
///
/// A token belongs to the server that made it, so this is what decides whether a stored one may be
/// sent. The scheme counts because without encryption anybody on the way can read it. An address
/// that makes no sense is the same as nothing, not even itself.
#[must_use]
pub fn is_same_server(one: &str, other: &str) -> bool {
    let origin = |address: &str| {
        ClientOptions::new(address, "")
            .websocket_url()
            .ok()
            .map(|url| url.origin())
    };
    origin(one).is_some_and(|one| origin(other) == Some(one))
}

/// Where the server is, how to sign in, and how patient to be with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientOptions {
    /// The address as typed, for example `http://homeassistant.local:8123`.
    pub base_url: String,
    /// The token to sign in with.
    pub access_token: AccessToken,
    /// Accept a certificate that does not chain to a trusted root. Only for self-signed
    /// certificates on a home network.
    pub allow_invalid_certificate: bool,
    /// How long to wait for the handshake and for each command's reply.
    pub command_timeout: Duration,
    /// How long to rest between keepalive pings.
    pub ping_interval: Duration,
    /// The first wait before reconnecting.
    pub reconnect_min_delay: Duration,
    /// The longest wait before reconnecting.
    pub reconnect_max_delay: Duration,
}

impl ClientOptions {
    /// Options with the usual timings.
    #[must_use]
    pub fn new(base_url: impl Into<String>, access_token: impl Into<AccessToken>) -> Self {
        Self {
            base_url: base_url.into(),
            access_token: access_token.into(),
            allow_invalid_certificate: false,
            command_timeout: Duration::from_secs(20),
            ping_interval: Duration::from_secs(30),
            reconnect_min_delay: Duration::from_secs(2),
            reconnect_max_delay: Duration::from_secs(120),
        }
    }

    /// The WebSocket endpoint behind [`base_url`](Self::base_url).
    ///
    /// A bare `homeassistant.local:8123` means http, because that is what people type, and a path
    /// is kept, because a reverse proxy often puts Home Assistant under one.
    ///
    /// # Errors
    ///
    /// When the address is empty or not a URL.
    pub fn websocket_url(&self) -> Result<Url, url::ParseError> {
        let typed = self.base_url.trim().trim_end_matches('/');
        if typed.is_empty() {
            return Err(url::ParseError::EmptyHost);
        }
        // Taken for a host name it would be shown, logged and asked of a name server.
        if looks_like_token(typed) {
            return Err(url::ParseError::InvalidDomainCharacter);
        }

        let (scheme, rest) = typed.split_once("://").unwrap_or(("http", typed));
        let secure = ["https", "wss"]
            .iter()
            .any(|known| scheme.eq_ignore_ascii_case(known));
        let mut url = Url::parse(&format!("{}://{rest}", if secure { "wss" } else { "ws" }))?;

        let path = format!("{}/api/websocket", url.path().trim_end_matches('/'));
        url.set_path(&path);
        url.set_query(None);
        url.set_fragment(None);
        // Credentials in the address are never sent, so they should not be shown or logged either.
        // Neither can fail on a URL that has a host, which every ws and wss URL does.
        let _ = url.set_username("");
        let _ = url.set_password(None);
        Ok(url)
    }

    /// The page of this server where access tokens are made.
    ///
    /// # Errors
    ///
    /// When the address is empty or not a URL.
    pub fn security_page(&self) -> Result<String, url::ParseError> {
        let url = self.websocket_url()?;
        let page = url.as_str().replacen("ws", "http", 1);
        let home = page.strip_suffix("api/websocket").unwrap_or(&page);
        Ok(format!("{home}profile/security"))
    }

    /// What is wrong with the address, judged without contacting anybody.
    #[must_use]
    pub fn address_problem(&self) -> Option<String> {
        if self.base_url.trim().is_empty() {
            Some("Server address is required.".to_owned())
        } else if looks_like_token(&self.base_url) {
            Some("That is an access token, not a server address.".to_owned())
        } else {
            self.websocket_url()
                .err()
                .map(|error| format!("Server address is not a valid URL: {error}"))
        }
    }

    /// What is wrong with these options, judged without contacting the server.
    #[must_use]
    pub fn validate(&self) -> Vec<String> {
        let mut problems: Vec<String> = self.address_problem().into_iter().collect();

        let token = self.access_token.expose();
        if token.is_empty() {
            problems.push("Access token is required.".to_owned());
        } else if token.chars().count() < SHORTEST_TOKEN {
            problems.push(
                "That does not look like a Long-Lived Access Token. Those are much longer."
                    .to_owned(),
            );
        }

        problems
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Documentation placeholders only: example.com and the RFC 5737 test range. A real address
    // here would sit in the public history for good, and it describes somebody's house.
    fn options(url: &str) -> ClientOptions {
        ClientOptions::new(url, "t".repeat(64))
    }

    fn endpoint(url: &str) -> String {
        options(url)
            .websocket_url()
            .expect("a valid address")
            .into()
    }

    #[test]
    fn builds_the_websocket_endpoint() {
        for (typed, expected) in [
            (
                "http://homeassistant.local:8123",
                "ws://homeassistant.local:8123/api/websocket",
            ),
            (
                "https://ha.example.com",
                "wss://ha.example.com/api/websocket",
            ),
            (
                "http://192.0.2.10:8123/",
                "ws://192.0.2.10:8123/api/websocket",
            ),
            (
                "HTTPS://ha.example.com",
                "wss://ha.example.com/api/websocket",
            ),
            (
                "wss://ha.example.com:8443",
                "wss://ha.example.com:8443/api/websocket",
            ),
        ] {
            assert_eq!(endpoint(typed), expected);
        }
    }

    #[test]
    fn a_bare_host_is_assumed_to_be_http() {
        assert_eq!(
            endpoint("homeassistant.local:8123"),
            "ws://homeassistant.local:8123/api/websocket"
        );
    }

    #[test]
    fn a_path_prefix_is_preserved() {
        assert_eq!(
            endpoint("https://example.com/ha"),
            "wss://example.com/ha/api/websocket"
        );
    }

    #[test]
    fn trailing_slashes_do_not_double_up() {
        assert_eq!(
            endpoint("http://host:8123///"),
            "ws://host:8123/api/websocket"
        );
    }

    #[test]
    fn credentials_and_queries_in_the_address_are_dropped() {
        assert_eq!(
            endpoint("https://keeper:secret@example.com/ha?x=1#top"),
            "wss://example.com/ha/api/websocket"
        );
    }

    #[test]
    fn validation_rejects_an_empty_address() {
        assert_eq!(options("  ").validate(), ["Server address is required."]);
        assert_eq!(options("///").validate().len(), 1);
    }

    #[test]
    fn validation_rejects_an_address_that_is_not_a_url() {
        let problems = options("http://host:notaport").validate();
        assert!(problems[0].starts_with("Server address is not a valid URL:"));
    }

    #[test]
    fn validation_rejects_a_token_that_is_obviously_not_one() {
        let short = ClientOptions::new("http://host:8123", "abc").validate();
        assert!(short[0].contains("Long-Lived"));
        let missing = ClientOptions::new("http://host:8123", " \n").validate();
        assert_eq!(missing, ["Access token is required."]);
    }

    #[test]
    fn validation_passes_for_something_plausible() {
        assert!(
            options("http://homeassistant.local:8123")
                .validate()
                .is_empty()
        );
    }

    #[test]
    fn the_page_for_making_a_token_is_on_the_users_own_server() {
        for (typed, expected) in [
            (
                "homeassistant.local:8123",
                "http://homeassistant.local:8123/profile/security",
            ),
            (
                "https://keeper:secret@example.com/ha/?x=1",
                "https://example.com/ha/profile/security",
            ),
            (
                "wss://ws.example.com",
                "https://ws.example.com/profile/security",
            ),
        ] {
            assert_eq!(options(typed).security_page().as_deref(), Ok(expected));
        }
        assert!(options(" ").security_page().is_err());
    }

    #[test]
    fn a_token_pasted_as_the_address_is_noticed_and_not_repeated() {
        let token = format!(
            "eyJ{}.{}.{}",
            "a".repeat(20),
            "b".repeat(30),
            "c-_9".repeat(10)
        );
        assert!(looks_like_token(&format!(" {token}\n")));
        let problem = options(&token).address_problem().expect("a problem");
        assert!(problem.contains("access token") && !problem.contains("eyJ"));
        assert_eq!(options(&token).validate(), [problem]);
        assert!(options(&token).websocket_url().is_err());

        for not_one in [
            "",
            "homeassistant.local",
            "eyJ.a.b",
            "https://a.example.com",
        ] {
            assert!(!looks_like_token(not_one));
        }
    }

    #[test]
    fn a_server_is_the_same_however_its_address_is_written_and_no_other_is() {
        let saved = "http://homeassistant.local:8123";
        for same in [
            "homeassistant.local:8123",
            " HTTP://HomeAssistant.local:8123/ ",
            "http://homeassistant.local:8123/lovelace?x=1",
            "ws://homeassistant.local:8123",
        ] {
            assert!(is_same_server(saved, same), "{same}");
        }
        for other in [
            "",
            "https://homeassistant.local:8123",
            "http://homeassistant.local",
            "http://homeassistant:8123",
            "http://192.0.2.10:8123",
            "http://homeassistant.local:8123@example.com",
        ] {
            assert!(!is_same_server(saved, other), "{other}");
        }
        assert!(is_same_server("http://example.com", "example.com:80"));
        assert!(!is_same_server("", ""));
        assert!(!is_same_server("http://host:x", "http://host:x"));
    }

    #[test]
    fn printing_the_options_does_not_print_the_token() {
        let printed = format!("{:?}", options("http://host:8123"));
        assert!(printed.contains("AccessToken(…)"));
        assert!(!printed.contains("ttt"));
    }
}
