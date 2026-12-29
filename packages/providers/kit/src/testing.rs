//! Test-only: the app the kit's tests call as, and a request read as a server reads it.

use std::io::Read;
use std::net::TcpStream;

use crate::App;

pub(crate) const APP: App = App {
    name: "rig",
    slug: "rig",
    version: "0",
    site: "https://github.com/DragonL57/rig",
};

/// A request read to its end, its body too (by its `content-length`): a server that closes with
/// part of the request unread resets the connection, which the client may read as the peer gone
/// before the answer's end.
pub(crate) fn whole_request(socket: &mut TcpStream) -> Vec<u8> {
    let (mut seen, mut piece) = (vec![], [0_u8; 4096]);
    loop {
        if let Some(end) = seen.windows(4).position(|four| four == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&seen[..end]).to_ascii_lowercase();
            let length = (head.lines())
                .find_map(|line| line.strip_prefix("content-length:"))
                .map_or(0, |value| value.trim().parse::<usize>().unwrap());
            if seen.len() >= end + 4 + length {
                return seen;
            }
        }
        let read = socket.read(&mut piece).unwrap();
        if read == 0 {
            return seen;
        }
        seen.extend_from_slice(&piece[..read]);
    }
}
