// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Finding a Home Assistant, for somebody who has never told the app about one.

mod mdns;

use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr};
use std::time::Duration;

use socket2::{Domain, Protocol, SockAddr, Socket as RawSocket, Type};
use tokio::net::UdpSocket;
use tokio::task::JoinSet;
use tokio::time::{Instant, timeout_at};

use crate::connection::greet;
use crate::error::HaError;
use crate::options::ClientOptions;
use crate::socket::Socket;
use mdns::Announced;

/// Where multicast DNS is asked.
const EVERYBODY: SocketAddr =
    SocketAddr::new(std::net::IpAddr::V4(Ipv4Addr::new(224, 0, 0, 251)), 5353);

/// The names an installation answers to unless somebody has changed them.
const USUAL: [&str; 2] = [
    "http://homeassistant.local:8123",
    "http://homeassistant:8123",
];

/// How long the network is given. Anything that has not answered by then is not going to.
const PATIENCE: Duration = Duration::from_secs(4);

/// What a server is called that has not said.
const UNNAMED: &str = "Home Assistant";

/// How many announced addresses are tried. A home has a few at most, and one hostile computer could
/// otherwise have this one call on a thousand.
const MOST_KNOCKS: usize = 16;

/// A Home Assistant on the local network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// The name its owner gave the home, when it says.
    pub name: String,
    /// Its address.
    pub url: String,
    /// Its version, when it says.
    pub version: Option<String>,
}

/// Looks for Home Assistant on the local network: asks out loud, tries the usual names, and tries
/// whatever addresses it is given.
///
/// Those that answered come first. Takes about four seconds, and finds nothing rather than failing.
pub async fn find_servers() -> Vec<Found> {
    look(EVERYBODY, &USUAL, PATIENCE).await
}

async fn look(everybody: SocketAddr, usual: &[&str], patience: Duration) -> Vec<Found> {
    let deadline = Instant::now() + patience;
    let mut doors = Doors::default();
    for url in usual {
        doors.knock_at(url, patience);
    }
    let announced = ask(everybody, patience, |url| doors.knock_at(url, patience)).await;
    // Without a network to ask on, the usual names still get their time.
    let answered = doors.answered_by(deadline).await;
    merge(announced, usual, &answered)
}

/// The addresses being tried, all at once and each of them once.
#[derive(Default)]
struct Doors {
    tried: Vec<String>,
    knocks: JoinSet<(String, Option<Option<String>>)>,
}

impl Doors {
    fn knock_at(&mut self, url: &str, patience: Duration) {
        if self.tried.iter().any(|tried| tried == url) || self.tried.len() >= MOST_KNOCKS {
            return;
        }
        self.tried.push(url.to_owned());
        let mut options = ClientOptions::new(url, "");
        options.command_timeout = patience;
        self.knocks.spawn(async move {
            let greeting = knock(&options).await.ok();
            (options.base_url, greeting)
        });
    }

    /// The addresses where a Home Assistant greeted, each with its version. Whoever is still on the
    /// way to the door by then is given up on.
    async fn answered_by(mut self, deadline: Instant) -> HashMap<String, Option<String>> {
        let mut answered = HashMap::new();
        while let Ok(Some(knock)) = timeout_at(deadline, self.knocks.join_next()).await {
            if let Ok((url, Some(version))) = knock {
                answered.insert(url, version);
            }
        }
        answered
    }
}

/// Puts the servers that can be reached before those that only say they are there, which may be
/// slow, or may have moved since they wrote their address down.
///
/// One server may be found both ways. The name it gives itself says more than a usual one, and
/// two usual names that both answer are taken to be two ways to the same place.
fn merge(
    announced: Vec<Announced>,
    usual: &[&str],
    answered: &HashMap<String, Option<String>>,
) -> Vec<Found> {
    let (mut reached, mut unproved) = (Vec::new(), Vec::new());
    for server in announced {
        let proved = server.urls.iter().find(|url| answered.contains_key(*url));
        let Some(url) = proved.or(server.urls.first()).cloned() else {
            continue;
        };
        let greeted = answered.get(&url).cloned().flatten();
        let list = if proved.is_some() {
            &mut reached
        } else {
            &mut unproved
        };
        list.push(Found {
            name: server.name.unwrap_or_else(|| UNNAMED.to_owned()),
            url,
            version: server.version.or(greeted),
        });
    }
    if reached.is_empty() {
        reached.extend(usual.iter().find_map(|url| {
            Some(Found {
                name: UNNAMED.to_owned(),
                url: (*url).to_owned(),
                version: answered.get(*url)?.clone(),
            })
        }));
    }
    reached.append(&mut unproved);
    reached
}

/// Asks whether there is a Home Assistant at an address, without signing in. Returns its version.
///
/// The token is not sent and does not have to be there: the server introduces itself first.
///
/// # Errors
///
/// When the address is no good, or whatever is there is not Home Assistant.
pub async fn knock(options: &ClientOptions) -> Result<Option<String>, HaError> {
    if let Some(problem) = options.address_problem() {
        return Err(HaError::Connection(problem));
    }
    let deadline = Instant::now() + options.command_timeout;
    let mut socket = Socket::open(options).await?;
    let greeting = greet(&mut socket, deadline).await;
    socket.close().await;
    greeting.map(|frame| frame.ha_version)
}

/// Asks out loud and gathers what comes back until time is up. `heard` is told every address as it
/// comes in, more than once, so that there is time left to try it.
async fn ask(
    everybody: SocketAddr,
    patience: Duration,
    mut heard: impl FnMut(&str),
) -> Vec<Announced> {
    let socket = match open() {
        Ok(socket) => socket,
        Err(error) => {
            log::debug!("The network could not be asked for Home Assistant: {error}");
            return Vec::new();
        }
    };
    let mut answers = mdns::Answers::default();
    let mut packet = vec![0; 9000];
    let deadline = Instant::now() + patience;
    // Twice, because nothing makes sure that a question like this arrives.
    for until in [Instant::now() + patience / 4, deadline] {
        if let Err(error) = socket.send_to(&mdns::question(), everybody).await {
            log::debug!("The network could not be asked for Home Assistant: {error}");
            break;
        }
        while let Ok(received) = timeout_at(until, socket.recv_from(&mut packet)).await {
            match received {
                Ok((length, _)) => {
                    answers.take_in(&packet[..length]);
                    for server in answers.announced() {
                        server.urls.iter().for_each(|url| heard(url));
                    }
                }
                Err(error) => {
                    log::debug!("An answer could not be read: {error}");
                    break;
                }
            }
        }
    }
    answers.announced()
}

/// A socket that asks on the network the computer reaches the rest of the world through. Left to
/// itself Windows may pick a virtual adapter, where nobody is listening.
fn open() -> std::io::Result<UdpSocket> {
    let socket = RawSocket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
    if let Some(own) = own_address() {
        socket.set_multicast_if_v4(&own)?;
    }
    socket.set_nonblocking(true)?;
    let anywhere = SocketAddr::from((Ipv4Addr::UNSPECIFIED, 0));
    socket.bind(&SockAddr::from(anywhere))?;
    UdpSocket::from_std(socket.into())
}

fn own_address() -> Option<Ipv4Addr> {
    // Connecting a UDP socket sends nothing. It only has the way there worked out, which is what
    // is wanted. The address is one set aside for documentation.
    let socket = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()? {
        SocketAddr::V4(own) => Some(*own.ip()),
        SocketAddr::V6(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use fate_fake_ha::{FakeHomeAssistant, FakeOptions, House};

    use super::*;

    const HERE: Ipv4Addr = Ipv4Addr::LOCALHOST;

    fn found(name: &str, url: &str, version: Option<&str>) -> Found {
        Found {
            name: name.to_owned(),
            url: url.to_owned(),
            version: version.map(ToOwned::to_owned),
        }
    }

    fn announced(urls: &[&str]) -> Announced {
        Announced {
            name: Some("Fernhollow".to_owned()),
            version: None,
            urls: urls.iter().map(|url| (*url).to_owned()).collect(),
        }
    }

    /// Merges, with these addresses having greeted.
    fn merged(servers: &[Announced], greeted: &[&str]) -> Vec<Found> {
        let version = || Some("2026.8.0".to_owned());
        let answered = greeted.iter().map(|url| ((*url).to_owned(), version()));
        merge(servers.to_vec(), &USUAL, &answered.collect())
    }

    #[test]
    fn a_server_found_both_ways_is_offered_once() {
        let url = "http://192.0.2.10:8123";
        let fernhollow = found("Fernhollow", url, Some("2026.8.0"));
        assert_eq!(merged(&[announced(&[url])], &[url, USUAL[0]]), [fernhollow]);
        let usual = found("Home Assistant", USUAL[0], Some("2026.8.0"));
        assert_eq!(merged(&[], &USUAL), [usual]);
        assert!(merged(&[], &[]).is_empty());
    }

    #[test]
    fn an_address_that_answered_is_offered_before_one_that_did_not() {
        let (stale, real) = ("http://old.example:8123", "http://192.0.2.10:8123");
        let server = announced(&[stale, real]);
        // The same server, at the address that works.
        assert_eq!(
            merged(std::slice::from_ref(&server), &[real]),
            [found("Fernhollow", real, Some("2026.8.0"))]
        );
        // One that only says it is there hides nobody, and may only be slow.
        assert_eq!(
            merged(std::slice::from_ref(&server), &[USUAL[1]]),
            [
                found("Home Assistant", USUAL[1], Some("2026.8.0")),
                found("Fernhollow", stale, None),
            ]
        );
        assert_eq!(
            merged(
                &[server, announced(&["http://192.0.2.11:8123"])],
                &["http://192.0.2.11:8123"]
            )
            .into_iter()
            .map(|found| found.url)
            .collect::<Vec<_>>(),
            ["http://192.0.2.11:8123", stale]
        );
    }

    #[tokio::test]
    async fn whoever_answers_is_found_and_a_second_question_finds_the_slow() {
        // Stands in for the network, on this machine alone.
        let house = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let there = house.local_addr().unwrap();
        tokio::spawn(async move {
            let mut packet = [0; 512];
            // The first question goes astray.
            let _ = house.recv_from(&mut packet).await;
            let (length, from) = house.recv_from(&mut packet).await.unwrap();
            assert_eq!(&packet[..length], mdns::question());
            house.send_to(b"nonsense", from).await.unwrap();
            let answer = mdns::tests::announcement(&["location_name=Fernhollow"]);
            house.send_to(&answer, from).await.unwrap();
        });
        let mut heard = Vec::new();
        let servers = ask(there, Duration::from_millis(600), |url| {
            heard.push(url.to_owned());
        })
        .await;
        assert_eq!(servers, [announced(&["http://192.0.2.10:8123"])]);
        assert_eq!(heard, ["http://192.0.2.10:8123"]);
    }

    #[tokio::test]
    async fn a_server_whose_own_address_is_out_of_date_is_found_where_it_answers() {
        let options = FakeOptions::new(House::empty()).version("2026.8.0");
        let server = FakeHomeAssistant::start(options).await.unwrap();
        let url = server.url();
        let port = url::Url::parse(&url).unwrap().port().unwrap();
        let network = UdpSocket::bind((HERE, 0)).await.unwrap();
        let there = network.local_addr().unwrap();
        tokio::spawn(async move {
            let mut packet = [0; 512];
            let (_, from) = network.recv_from(&mut packet).await.unwrap();
            // Nobody listens on that port of this machine.
            let entries = [
                "location_name=Fernhollow",
                "internal_url=http://127.0.0.1:1",
            ];
            let answer = mdns::tests::announcement_from("fernhollow.local", HERE, port, &entries);
            network.send_to(&answer, from).await.unwrap();
            // Stays, or Windows reports that the second question reached nobody.
            let _ = network.recv_from(&mut packet).await;
            std::future::pending::<()>().await;
        });
        assert_eq!(
            look(there, &[], Duration::from_secs(1)).await,
            [found("Fernhollow", &url, Some("2026.8.0"))]
        );
    }

    #[tokio::test]
    async fn one_computer_cannot_have_a_thousand_called_on() {
        let mut doors = Doors::default();
        for number in 0..1000 {
            // Refused before anything is contacted.
            doors.knock_at(&format!("http://{number}:not-a-port"), PATIENCE);
        }
        assert_eq!(doors.knocks.len(), MOST_KNOCKS);
    }
}
