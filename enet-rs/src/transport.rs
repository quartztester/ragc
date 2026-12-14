//! Structural port of `unix.c` (and by symmetry `win32.c`): the OS socket
//! glue. This is a thin std::net wrapper — no golden vectors apply (stock
//! unix.c is OS glue around recvmsg/sendmsg; its only deterministic surface
//! is address conversion, mapped explicitly here). Wire-level behaviour is
//! fully specified by `wire`/`protocol` and covered by the goldens.
//!
//! Stock `ENetAddress { host: u32, port: u16 }` stores the IPv4 address in
//! network-byte-order bits packed into the u32 (sin_addr as received).
//! Conversions here are explicit, no native-order trickery.

use std::net::{SocketAddr, SocketAddrV4, UdpSocket};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ENetAddress {
    /// IPv4 in network byte order (octet 1 in the most significant byte)
    pub host: u32,
    pub port: u16,
}

impl ENetAddress {
    pub fn to_socket_addr(self) -> SocketAddr {
        let octets = self.host.to_be_bytes(); // network-order value → wire octets
        SocketAddr::V4(SocketAddrV4::new(octets.into(), self.port))
    }

    pub fn from_socket_addr(a: SocketAddr) -> ENetAddress {
        match a {
            SocketAddr::V4(v4) => ENetAddress {
                host: u32::from_be_bytes(v4.ip().octets()),
                port: v4.port(),
            },
            SocketAddr::V6(_) => panic!("enet (this fork) is IPv4-only"),
        }
    }
}

/// One bound UDP socket == one ENetHost socket.
pub struct Socket {
    inner: UdpSocket,
}

impl Socket {
    /// enet_socket_create + bind (address: None → ephemeral)
    pub fn bind(addr: Option<ENetAddress>) -> std::io::Result<Socket> {
        let local = match addr {
            Some(a) => a.to_socket_addr(),
            None => "0.0.0.0:0".parse().unwrap(),
        };
        let inner = UdpSocket::bind(local)?;
        inner.set_nonblocking(true)?; // stock uses non-blocking + poll
        Ok(Socket { inner })
    }

    pub fn local_addr(&self) -> std::io::Result<ENetAddress> {
        Ok(ENetAddress::from_socket_addr(self.inner.local_addr()?))
    }

    /// enet_socket_send over an ENetBuffer chain (header + payload iovecs).
    pub fn send(&self, to: ENetAddress, buffers: &[&[u8]]) -> std::io::Result<usize> {
        // gather into one datagram (stock uses writev; single UDP sendmsg)
        let total: usize = buffers.iter().map(|b| b.len()).sum();
        if buffers.len() == 1 {
            return self.inner.send_to(buffers[0], to.to_socket_addr());
        }
        let mut buf = Vec::with_capacity(total);
        for b in buffers {
            buf.extend_from_slice(b);
        }
        self.inner.send_to(&buf, to.to_socket_addr())
    }

    /// enet_socket_receive: fills buf, returns (len, from). Ok(0) when no
    /// datagram is ready (stock's non-blocking 0).
    pub fn receive(&self, buf: &mut [u8]) -> std::io::Result<(usize, Option<ENetAddress>)> {
        match self.inner.recv_from(buf) {
            Ok((n, from)) => Ok((n, Some(ENetAddress::from_socket_addr(from)))),
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => Ok((0, None)),
            Err(e) => Err(e),
        }
    }
}
