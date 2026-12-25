//! The socket for snapshots over UDP (DECISIONS.md, D-25).

use sable_protocol::udp::{Link, Next};
use sable_protocol::{Clientbound, DecodeError, Uuid, channel};
use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, ToSocketAddrs, UdpSocket};
use std::sync::mpsc::{Receiver, TryRecvError, channel as queue};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::Instant;

/// Most datagrams to take in one tick. A server sends a few.
const MOST_DATAGRAMS: usize = 256;
/// No datagram is longer than this.
const LONGEST: usize = 65_536;

// The last invitation: its token, and the address of the server that sent it. Only the bridge
// knows the address, because the game is connected to the bridge.
static INVITATION: Mutex<Option<(Uuid, String)>> = Mutex::new(None);

/// A server has sent this payload on `sable:udp_activation`. Runs on the bridge's proxy thread.
pub fn invited(payload: &[u8], server_address: &str) {
    let decoded = Clientbound::decode(channel::UDP_ACTIVATION, payload);
    if let Ok(Some(Clientbound::UdpActivation(token))) = decoded {
        let mut invitation = INVITATION.lock().unwrap_or_else(PoisonError::into_inner);
        *invitation = Some((token, server_address.to_owned()));
    }
}

/// A connection over UDP. Dropping it closes it.
pub struct Udp {
    link: Link,
    socket: Socket,
}

enum Socket {
    /// Another thread looks up the server's address, which can take seconds.
    Opening(Receiver<io::Result<UdpSocket>>),
    Open(UdpSocket, Instant),
}

impl Udp {
    /// Connects to the server that sent this token. `None` if the player does not want that, or if
    /// the token did not come through the bridge.
    pub fn start(token: Uuid) -> Option<Self> {
        if std::env::var_os("SABLE_SUNRISE_NO_UDP").is_some() {
            return None;
        }
        let mut invitation = INVITATION.lock().unwrap_or_else(PoisonError::into_inner);
        let (_, address) = invitation.take().filter(|(invited, _)| *invited == token)?;
        let (sender, socket) = queue();
        let lookup = thread::Builder::new().name("sable_sunrise udp".to_owned());
        lookup
            .spawn(move || {
                // It fails if the player has left in the meantime.
                let _ = sender.send(open(&address));
            })
            .ok()?;
        Some(Self {
            link: Link::new(token),
            socket: Socket::Opening(socket),
        })
    }

    /// Sends what is due, and gives what has come in. `None` once the connection is over.
    pub fn poll(&mut self) -> Option<Vec<Result<Clientbound, DecodeError>>> {
        if let Socket::Opening(opening) = &self.socket {
            match opening.try_recv() {
                Ok(Ok(socket)) => self.socket = Socket::Open(socket, Instant::now()),
                Err(TryRecvError::Empty) => return Some(Vec::new()),
                Ok(Err(_)) | Err(TryRecvError::Disconnected) => return None,
            }
        }
        let Socket::Open(socket, began) = &self.socket else {
            return Some(Vec::new());
        };
        let now = began.elapsed();
        let mut received = Vec::new();
        let mut buffer = [0; LONGEST];
        for _ in 0..MOST_DATAGRAMS {
            // It fails when there is nothing more. It can also fail because an earlier datagram did
            // not get through, and then the link notices the silence.
            let Ok(length) = socket.recv(&mut buffer) else {
                break;
            };
            let datagram = buffer.get(..length).unwrap_or_default();
            received.extend(self.link.receive(now, datagram).transpose());
        }
        loop {
            match self.link.next(now) {
                Next::Send(message) => {
                    // The link sends again what does not get through.
                    let _ = socket.send(&message.encode());
                }
                Next::Wait => return Some(received),
                Next::GiveUp => return None,
            }
        }
    }
}

/// A socket that talks only to this address, which is a `host:port`.
fn open(address: &str) -> io::Result<UdpSocket> {
    let mut last = io::ErrorKind::AddrNotAvailable.into();
    for address in address.to_socket_addrs()? {
        match connect(address) {
            Ok(socket) => return Ok(socket),
            Err(error) => last = error,
        }
    }
    Err(last)
}

fn connect(address: SocketAddr) -> io::Result<UdpSocket> {
    let socket = match address {
        SocketAddr::V4(_) => UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?,
        SocketAddr::V6(_) => UdpSocket::bind((Ipv6Addr::UNSPECIFIED, 0))?,
    };
    socket.connect(address)?;
    socket.set_nonblocking(true)?;
    Ok(socket)
}
