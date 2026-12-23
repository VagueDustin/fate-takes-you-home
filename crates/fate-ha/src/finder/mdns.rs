// Copyright © 2026 VagueDustin Enterprises
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Asking the local network who is a Home Assistant, in multicast DNS (RFC 6762 and 6763).
//!
//! Only as much of DNS as one question and its answers need. Everything read here came from
//! whoever cared to answer, so nothing is trusted to be the length it says it is.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

use url::{Host, Url};

/// What Home Assistant announces itself as.
const SERVICE: &str = "_home-assistant._tcp.local";

const A: u16 = 1;
const PTR: u16 = 12;
const TXT: u16 = 16;
const AAAA: u16 = 28;
const SRV: u16 = 33;

/// A name may point elsewhere in the packet for its ending, and a hostile one may point at itself.
const MOST_JUMPS: usize = 16;

/// More than any home has. They are gone through again with every packet, which somebody hostile
/// could make take for ever.
const MOST_SERVERS: usize = 32;

/// "Who is a Home Assistant?"
pub(super) fn question() -> Vec<u8> {
    // No id and no flags, and one question.
    let mut packet = vec![0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for label in SERVICE.split('.') {
        packet.push(u8::try_from(label.len()).unwrap_or(0));
        packet.extend_from_slice(label.as_bytes());
    }
    packet.push(0);
    packet.extend_from_slice(&PTR.to_be_bytes());
    // Internet, and please answer to me alone.
    packet.extend_from_slice(&0x8001_u16.to_be_bytes());
    packet
}

/// A server that has announced itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Announced {
    /// The name its owner gave the home, when it says.
    pub(super) name: Option<String>,
    /// Its version, when it says.
    pub(super) version: Option<String>,
    /// The addresses it may be at, the likeliest first. There is always one.
    pub(super) urls: Vec<String>,
}

/// Everything the answers have said so far. They may come in several packets, in any order.
#[derive(Default)]
pub(super) struct Answers {
    instances: Vec<String>,
    places: HashMap<String, (String, u16)>,
    facts: HashMap<String, HashMap<String, String>>,
    addresses: HashMap<String, IpAddr>,
}

impl Answers {
    /// Takes in a packet. One that makes no sense is taken in as far as it did.
    pub(super) fn take_in(&mut self, packet: &[u8]) {
        let _ = self.read(packet);
    }

    fn read(&mut self, packet: &[u8]) -> Option<()> {
        let mut reader = Reader { packet, at: 4 };
        let questions = reader.short()?;
        let records =
            u32::from(reader.short()?) + u32::from(reader.short()?) + u32::from(reader.short()?);
        for _ in 0..questions {
            reader.name()?;
            reader.skip(4)?;
        }
        for _ in 0..records {
            let name = reader.name()?.to_ascii_lowercase();
            let kind = reader.short()?;
            reader.skip(6)?;
            let length = usize::from(reader.short()?);
            let end = reader.at.checked_add(length)?;
            let data = packet.get(reader.at..end)?;
            match kind {
                PTR if name == SERVICE => {
                    let instance = reader.name()?.to_ascii_lowercase();
                    if self.instances.len() < MOST_SERVERS && !self.instances.contains(&instance) {
                        self.instances.push(instance);
                    }
                }
                SRV => {
                    reader.skip(4)?;
                    let port = reader.short()?;
                    let host = reader.name()?.to_ascii_lowercase();
                    self.places.insert(name, (host, port));
                }
                TXT => {
                    self.facts.insert(name, facts(data));
                }
                A => {
                    if let Ok(address) = <[u8; 4]>::try_from(data) {
                        self.addresses.insert(name, Ipv4Addr::from(address).into());
                    }
                }
                // Only for a server with no other: the shorter address is the one worth reading.
                AAAA => {
                    if let Ok(address) = <[u8; 16]>::try_from(data) {
                        let address = Ipv6Addr::from(address);
                        if !address.is_unicast_link_local() {
                            self.addresses.entry(name).or_insert(address.into());
                        }
                    }
                }
                _ => {}
            }
            reader.at = end;
        }
        Some(())
    }

    /// The servers there is an address for.
    pub(super) fn announced(&self) -> Vec<Announced> {
        self.instances
            .iter()
            .filter_map(|instance| {
                let facts = self.facts.get(instance);
                let fact = |name: &str| {
                    facts
                        .and_then(|facts| facts.get(name))
                        .filter(|value| !value.is_empty())
                };
                // What its owner wrote down first, which may be out of date, and then where the
                // answer came from.
                let written = ["internal_url", "base_url"]
                    .into_iter()
                    .filter_map(fact)
                    .cloned();
                let mut urls = Vec::new();
                for url in written.chain(self.whereabouts(instance)) {
                    if let Some(url) = plain_address(&url)
                        && !urls.contains(&url)
                    {
                        urls.push(url);
                    }
                }
                (!urls.is_empty()).then(|| Announced {
                    name: fact("location_name").cloned(),
                    version: fact("version").cloned(),
                    urls,
                })
            })
            .collect()
    }

    /// The address made of the computer and the port a server says it is at.
    fn whereabouts(&self, instance: &str) -> Option<String> {
        let (name, port) = self.places.get(instance)?;
        let host = match self.addresses.get(name) {
            Some(IpAddr::V4(address)) => Host::Ipv4(*address),
            Some(IpAddr::V6(address)) => Host::Ipv6(*address),
            // A label may hold anything at all, the rest of another address included.
            None => Host::parse(name).ok()?,
        };
        Some(format!("http://{host}:{port}"))
    }
}

/// An address that says where it leads, or nothing.
///
/// It is shown to somebody who is about to press it and goes into the field above Next. One with a
/// user name in it can look like a well-known name and lead elsewhere, and none of ours has a
/// query. What comes back is put together from the parts that will be connected to, and not as it
/// was sent.
fn plain_address(text: &str) -> Option<String> {
    let url = Url::parse(text).ok()?;
    let is_plain = matches!(url.scheme(), "http" | "https")
        && url.has_host()
        && url.username().is_empty()
        && url.password().is_none()
        && url.query().is_none()
        && url.fragment().is_none();
    is_plain.then(|| url.as_str().trim_end_matches('/').to_owned())
}

/// The `name=value` strings of a TXT record.
fn facts(mut data: &[u8]) -> HashMap<String, String> {
    let mut facts = HashMap::new();
    while let Some((&length, rest)) = data.split_first() {
        let Some((entry, rest)) = rest.split_at_checked(usize::from(length)) else {
            break;
        };
        let entry = String::from_utf8_lossy(entry);
        if let Some((name, value)) = entry.split_once('=') {
            facts.insert(name.to_ascii_lowercase(), value.trim().to_owned());
        }
        data = rest;
    }
    facts
}

struct Reader<'a> {
    packet: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn skip(&mut self, count: usize) -> Option<()> {
        self.at = self.at.checked_add(count)?;
        (self.at <= self.packet.len()).then_some(())
    }

    fn short(&mut self) -> Option<u16> {
        let bytes = self.packet.get(self.at..self.at + 2)?;
        self.at += 2;
        Some(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn name(&mut self) -> Option<String> {
        let mut name = String::new();
        let mut at = self.at;
        let mut jumps = 0;
        loop {
            let length = *self.packet.get(at)?;
            match length {
                0 => {
                    if jumps == 0 {
                        self.at = at + 1;
                    }
                    return Some(name);
                }
                // The rest of the name is somewhere else in the packet.
                0xC0.. => {
                    let low = *self.packet.get(at + 1)?;
                    if jumps == 0 {
                        self.at = at + 2;
                    }
                    jumps += 1;
                    if jumps > MOST_JUMPS {
                        return None;
                    }
                    at = usize::from(u16::from_be_bytes([length & 0x3F, low]));
                }
                1..=63 => {
                    let label = self.packet.get(at + 1..at + 1 + usize::from(length))?;
                    if !name.is_empty() {
                        name.push('.');
                    }
                    name.push_str(&String::from_utf8_lossy(label));
                    at += 1 + usize::from(length);
                }
                _ => return None,
            }
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    fn name(text: &str) -> Vec<u8> {
        let mut bytes = Vec::new();
        for label in text.split('.') {
            bytes.push(u8::try_from(label.len()).unwrap());
            bytes.extend_from_slice(label.as_bytes());
        }
        bytes.push(0);
        bytes
    }

    fn record(owner: &[u8], kind: u16, data: &[u8]) -> Vec<u8> {
        let mut bytes = owner.to_vec();
        bytes.extend_from_slice(&kind.to_be_bytes());
        bytes.extend_from_slice(&[0x80, 1, 0, 0, 0, 120]);
        bytes.extend_from_slice(&u16::try_from(data.len()).unwrap().to_be_bytes());
        bytes.extend_from_slice(data);
        bytes
    }

    fn packet(records: &[Vec<u8>]) -> Vec<u8> {
        let count = u8::try_from(records.len()).unwrap();
        let mut bytes = vec![0, 0, 0x84, 0, 0, 0, 0, count, 0, 0, 0, 0];
        for record in records {
            bytes.extend_from_slice(record);
        }
        bytes
    }

    fn text(entries: &[&str]) -> Vec<u8> {
        entries
            .iter()
            .flat_map(|entry| {
                let mut bytes = vec![u8::try_from(entry.len()).unwrap()];
                bytes.extend_from_slice(entry.as_bytes());
                bytes
            })
            .collect()
    }

    /// What a Home Assistant says about itself, with the names it repeats pointed at rather than
    /// written out again.
    pub(crate) fn announcement(entries: &[&str]) -> Vec<u8> {
        announcement_from(
            "fernhollow.local",
            Ipv4Addr::new(192, 0, 2, 10),
            8123,
            entries,
        )
    }

    pub(crate) fn announcement_from(
        host: &str,
        address: Ipv4Addr,
        port: u16,
        entries: &[&str],
    ) -> Vec<u8> {
        let service = name(SERVICE);
        // "Fernhollow", then a pointer to the service's name at the start of the first record.
        let mut instance = vec![10];
        instance.extend_from_slice(b"Fernhollow");
        instance.extend_from_slice(&[0xC0, 12]);
        let host = name(host);
        let mut place = vec![0, 0, 0, 0];
        place.extend_from_slice(&port.to_be_bytes());
        place.extend_from_slice(&host);
        packet(&[
            record(&service, PTR, &instance),
            record(&instance, SRV, &place),
            record(&instance, TXT, &text(entries)),
            record(
                &host,
                AAAA,
                &[0xFE, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1],
            ),
            record(&host, A, &address.octets()),
        ])
    }

    fn announced(entries: &[&str]) -> Vec<Announced> {
        let mut answers = Answers::default();
        answers.take_in(&announcement(entries));
        answers.announced()
    }

    #[test]
    fn the_address_a_server_gives_comes_before_the_one_it_answered_from() {
        assert_eq!(
            announced(&[
                "location_name=Fernhollow",
                "version=2026.8.0",
                "base_url=http://192.0.2.99:8123",
                "internal_url=http://fernhollow.example:8123/",
            ]),
            [Announced {
                name: Some("Fernhollow".to_owned()),
                version: Some("2026.8.0".to_owned()),
                urls: vec![
                    "http://fernhollow.example:8123".to_owned(),
                    "http://192.0.2.99:8123".to_owned(),
                    "http://192.0.2.10:8123".to_owned(),
                ],
            }]
        );
    }

    #[test]
    fn a_server_that_does_not_is_found_at_the_one_it_answered_with() {
        let url = ["http://192.0.2.10:8123"];
        assert_eq!(announced(&["internal_url=", "base_url="])[0].urls, url);
        assert_eq!(announced(&[])[0].name, None);
        // Nothing but a web address may end up in the field.
        assert_eq!(announced(&["internal_url=file:///c:/a.exe"])[0].urls, url);
    }

    #[test]
    fn an_address_that_looks_like_another_is_not_passed_on() {
        for disguised in [
            "http://homeassistant.local:8123@example.com:80/",
            "http://homeassistant.local:8123:x@example.com",
            "http://example.com/x?homeassistant.local:8123",
            "http://example.com/x#homeassistant.local:8123",
        ] {
            let sent = format!("internal_url={disguised}");
            assert_eq!(announced(&[&sent])[0].urls, ["http://192.0.2.10:8123"]);
        }
        // What is shown is what is connected to, however it was sent.
        let odd =
            &announced(&["internal_url=http://homeassistant.local\\@EXAMPLE.com/"])[0].urls[0];
        assert_eq!(odd, "http://homeassistant.local/@EXAMPLE.com");
        let real = crate::ClientOptions::new(odd, "").websocket_url().unwrap();
        assert_eq!(real.host_str(), Some("homeassistant.local"));
    }

    #[test]
    fn the_name_of_a_computer_cannot_hold_the_rest_of_an_address() {
        let service = name(SERVICE);
        for (label, expected) in [
            ("homeassistant", Some("http://homeassistant:8123")),
            ("homeassistant:8123@example", None),
            ("example/x?", None),
            ("example#", None),
        ] {
            let mut place = vec![0, 0, 0, 0];
            place.extend_from_slice(&8123_u16.to_be_bytes());
            place.extend_from_slice(&name(label));
            let mut answers = Answers::default();
            answers.take_in(&packet(&[
                record(&service, PTR, &name("x")),
                record(&name("x"), SRV, &place),
            ]));
            let urls: Vec<String> = answers
                .announced()
                .into_iter()
                .flat_map(|server| server.urls)
                .collect();
            assert_eq!(urls.first().map(String::as_str), expected, "{label}");
        }
    }

    #[test]
    fn answers_in_pieces_and_said_twice_are_one_server() {
        let mut answers = Answers::default();
        let whole = announcement(&["location_name=Fernhollow"]);
        answers.take_in(&whole);
        answers.take_in(&whole);
        assert_eq!(answers.announced().len(), 1);
    }

    #[test]
    fn a_packet_cut_short_anywhere_or_pointing_at_itself_does_no_harm() {
        let whole = announcement(&["location_name=Fernhollow"]);
        for length in 0..whole.len() {
            let mut answers = Answers::default();
            answers.take_in(&whole[..length]);
            assert!(answers.announced().len() <= 1);
        }
        let mut circular = packet(&[record(&[0xC0, 12], PTR, &[0xC0, 12])]);
        Answers::default().take_in(&circular);
        circular.truncate(13);
        Answers::default().take_in(&circular);
    }

    #[test]
    fn the_question_reads_back_as_itself() {
        let question = question();
        let mut reader = Reader {
            packet: &question,
            at: 12,
        };
        assert_eq!(reader.name().as_deref(), Some(SERVICE));
        assert_eq!(reader.short(), Some(PTR));
        assert_eq!(reader.at + 2, question.len());
    }
}
