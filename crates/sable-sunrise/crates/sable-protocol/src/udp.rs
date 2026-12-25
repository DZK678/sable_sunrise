//! Snapshots over UDP. `PROTOCOL.md` has the datagrams, and DECISIONS.md, D-25 the reasons.
//!
//! Java: `network/udp/` and `network/packets/udp/`.

use crate::channel;
use crate::packet::Clientbound;
use crate::reader::{DEFAULT_UTF_LIMIT, DecodeError, Reader};
use sable_core::sublevel::Uuid;
use std::time::Duration;

/// Time between two authentications.
const RETRY: Duration = Duration::from_secs(1);
/// How often to authenticate before giving up.
const ATTEMPTS: u32 = 10;
/// The server sends something every 2.5 seconds. It goes back to TCP by itself when ten of its
/// pings had no answer, which is a little sooner than this.
const QUIET: Duration = Duration::from_secs(30);

/// A datagram from the server.
#[derive(Clone, Debug, PartialEq)]
pub enum FromServer {
    /// A text for the player, from a command that tests the connection.
    Ping(String),
    /// A snapshot, or the clock for them. The same can come over TCP.
    State(Clientbound),
    /// It wants to know whether this client is still there.
    KeepAlive,
}

impl FromServer {
    /// Decodes a whole datagram.
    pub fn decode(datagram: &[u8]) -> Result<Self, DecodeError> {
        let (kind, body) = datagram.split_first().ok_or(DecodeError::UnexpectedEnd)?;
        let state = |channel| {
            let state = Clientbound::decode(channel, body)?;
            state.map(Self::State).ok_or(DecodeError::BadType(*kind))
        };
        match kind {
            0 => {
                let text = Reader::whole(body, |reader| reader.utf(DEFAULT_UTF_LIMIT));
                text.map(Self::Ping)
            }
            1 => state(channel::SNAPSHOT),
            2 => state(channel::SNAPSHOT_INFO),
            4 => Reader::whole(body, |_| Ok(Self::KeepAlive)),
            _ => Err(DecodeError::BadType(*kind)),
        }
    }
}

/// A datagram to the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToServer {
    /// The token of `sable:udp_activation`. It proves who the player is: never log it.
    Authentication(Uuid),
    /// The answer to [`FromServer::KeepAlive`].
    Alive,
}

impl ToServer {
    /// The whole datagram.
    pub fn encode(self) -> Vec<u8> {
        match self {
            Self::Authentication(Uuid(token)) => {
                let digits = format!("{token:032x}");
                let mut text = String::new();
                for (index, digit) in digits.chars().enumerate() {
                    if matches!(index, 8 | 12 | 16 | 20) {
                        text.push('-');
                    }
                    text.push(digit);
                }
                // The text is always 36 bytes long.
                let mut datagram = vec![3, 36];
                datagram.extend(text.bytes());
                datagram
            }
            Self::Alive => vec![5],
        }
    }
}

/// What to do on a [`Link`] now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// Send this, and ask again.
    Send(ToServer),
    /// Nothing for now.
    Wait,
    /// Close the connection. The server is on TCP, or will be soon.
    GiveUp,
}

/// One side of a connection over UDP. All times are since it began.
#[derive(Debug)]
pub struct Link {
    token: Uuid,
    attempts: u32,
    /// When the server was last heard.
    heard: Option<Duration>,
    must_answer: bool,
}

impl Link {
    /// A connection that the server has invited to with this token.
    pub fn new(token: Uuid) -> Self {
        Self {
            token,
            attempts: 0,
            heard: None,
            must_answer: false,
        }
    }

    /// What to do now.
    pub fn next(&mut self, now: Duration) -> Next {
        if std::mem::take(&mut self.must_answer) {
            return Next::Send(ToServer::Alive);
        }
        if let Some(heard) = self.heard {
            let quiet = now.saturating_sub(heard);
            return if quiet > QUIET {
                Next::GiveUp
            } else {
                Next::Wait
            };
        }
        // A datagram can get lost, and the server does not say that it got this one. It takes no
        // notice of a second one.
        if now < RETRY * self.attempts {
            Next::Wait
        } else if self.attempts == ATTEMPTS {
            Next::GiveUp
        } else {
            self.attempts += 1;
            Next::Send(ToServer::Authentication(self.token))
        }
    }

    /// Takes a datagram from the server. Gives what it says about sub-levels, if anything.
    pub fn receive(
        &mut self,
        now: Duration,
        datagram: &[u8],
    ) -> Result<Option<Clientbound>, DecodeError> {
        let decoded = FromServer::decode(datagram)?;
        self.heard = Some(now);
        Ok(match decoded {
            FromServer::State(state) => Some(state),
            FromServer::KeepAlive => {
                self.must_answer = true;
                None
            }
            FromServer::Ping(_) => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOKEN: Uuid = Uuid(7);
    const KEEP_ALIVE: &[u8] = &[4];

    fn at(seconds: f64) -> Duration {
        Duration::from_secs_f64(seconds)
    }

    #[test]
    fn it_authenticates_until_the_server_is_heard() {
        let mut link = Link::new(TOKEN);
        let authentication = Next::Send(ToServer::Authentication(TOKEN));
        assert_eq!(link.next(at(0.0)), authentication);
        assert_eq!(link.next(at(0.0)), Next::Wait);
        assert_eq!(link.next(at(0.9)), Next::Wait);
        assert_eq!(link.next(at(1.0)), authentication);
        assert_eq!(link.receive(at(1.5), KEEP_ALIVE), Ok(None));
        assert_eq!(link.next(at(1.5)), Next::Send(ToServer::Alive));
        assert_eq!(link.next(at(2.5)), Next::Wait);
    }

    #[test]
    fn it_gives_up_on_a_server_that_never_answers() {
        let mut link = Link::new(TOKEN);
        let mut sent = 0;
        for tick in 0..199 {
            match link.next(at(f64::from(tick) * 0.05)) {
                Next::Send(_) => sent += 1,
                Next::Wait => {}
                Next::GiveUp => panic!("too soon, at tick {tick}"),
            }
        }
        assert_eq!(sent, ATTEMPTS);
        assert_eq!(link.next(at(10.0)), Next::GiveUp);
    }

    #[test]
    fn it_gives_up_when_the_server_goes_quiet() {
        let mut link = Link::new(TOKEN);
        for ping in 1..100 {
            let now = at(2.5 * f64::from(ping));
            assert_eq!(link.receive(now, KEEP_ALIVE), Ok(None));
            assert_eq!(link.next(now), Next::Send(ToServer::Alive));
            assert_eq!(link.next(now), Next::Wait);
        }
        let last = 2.5 * 99.0;
        assert_eq!(link.next(at(last + 30.0)), Next::Wait);
        assert_eq!(link.next(at(last + 30.1)), Next::GiveUp);
    }

    #[test]
    fn a_datagram_that_makes_no_sense_is_not_the_server() {
        let mut link = Link::new(TOKEN);
        assert!(link.receive(at(0.0), &[9]).is_err());
        assert!(link.receive(at(0.0), &[]).is_err());
        let next = link.next(at(0.0));
        assert_eq!(next, Next::Send(ToServer::Authentication(TOKEN)));
    }
}
