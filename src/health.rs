//! `health`: asks the server on this computer whether it is well. The image
//! has no shell, so this is what a container's health check runs.

use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream};
use std::time::Duration;

use crate::problem::Result;
use crate::settings::{Env, bind_in, port_in};

const PATIENCE: Duration = Duration::from_secs(4);

/// Whether the server with these settings answers and can read its data.
pub fn is_well(env: Env) -> Result<bool> {
    let bound = bind_in(env).parse().ok();
    let ip = bound.filter(|ip: &IpAddr| !ip.is_unspecified());
    let address = SocketAddr::new(ip.unwrap_or(Ipv4Addr::LOCALHOST.into()), port_in(env)?);
    Ok(ask(address).is_ok_and(|answer| answer.starts_with("HTTP/1.1 200 ")))
}

fn ask(address: SocketAddr) -> std::io::Result<String> {
    let mut stream = TcpStream::connect_timeout(&address, PATIENCE)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    stream.set_write_timeout(Some(PATIENCE))?;
    stream.write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
    let mut answer = String::new();
    stream.take(4096).read_to_string(&mut answer)?;
    Ok(answer)
}
