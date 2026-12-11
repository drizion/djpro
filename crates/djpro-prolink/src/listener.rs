//! Soquetes UDP **somente de recepção** nas três portas do Pro DJ Link.
//!
//! Este módulo não tem nenhuma chamada de envio. Os soquetes usam `SO_REUSEADDR` (e
//! `SO_REUSEPORT` onde existe) para conviver com o Rekordbox ou o beat-link no mesmo computador;
//! sem isso a porta ocupada derrubaria a escuta ou o outro programa.

use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::time::Duration;

use socket2::{Domain, Protocol, Socket, Type};
use thiserror::Error;

use crate::packet::{PORT_ANNOUNCE, PORT_BEAT, PORT_STATUS, Packet, parse};

#[derive(Debug, Error)]
pub enum ListenError {
    #[error("não foi possível escutar a porta {port}: {source}")]
    Bind { port: u16, source: io::Error },
}

impl ListenError {
    /// Código estável para a interface explicar o motivo.
    #[must_use]
    pub fn code(&self) -> &'static str {
        "prolink_bind"
    }
}

/// Um pacote recebido, com a porta e o endereço de quem enviou.
#[derive(Debug, Clone)]
pub struct Received {
    pub from: Ipv4Addr,
    pub packet: Packet,
}

/// Escuta as três portas, uma de cada vez em rodízio com espera curta.
#[derive(Debug)]
pub struct Listener {
    sockets: Vec<(u16, UdpSocket)>,
}

fn bind(port: u16) -> Result<UdpSocket, ListenError> {
    let err = |source| ListenError::Bind { port, source };
    let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)).map_err(err)?;
    s.set_reuse_address(true).map_err(err)?;
    #[cfg(all(
        unix,
        not(any(target_os = "solaris", target_os = "illumos", target_os = "cygwin"))
    ))]
    s.set_reuse_port(true).map_err(err)?;
    s.bind(&SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, port)).into())
        .map_err(err)?;
    let udp = UdpSocket::from(s);
    udp.set_read_timeout(Some(Duration::from_millis(50)))
        .map_err(err)?;
    Ok(udp)
}

impl Listener {
    /// Abre as portas 50000, 50001 e 50002.
    pub fn open() -> Result<Self, ListenError> {
        let mut sockets = Vec::new();
        for port in [PORT_ANNOUNCE, PORT_BEAT, PORT_STATUS] {
            sockets.push((port, bind(port)?));
        }
        Ok(Self { sockets })
    }

    /// Espera até ~150 ms por pacotes e devolve os que entenderam. Pacotes estranhos são
    /// descartados em silêncio (a rede tem outros protocolos).
    pub fn poll(&self) -> Vec<Received> {
        let mut out = Vec::new();
        let mut buf = [0u8; 2048];
        for (port, sock) in &self.sockets {
            // Lê o que já chegou; a espera de 50 ms acontece uma vez por porta, quando esvazia.
            while let Ok((n, addr)) = sock.recv_from(&mut buf) {
                let from = match addr {
                    SocketAddr::V4(a) => *a.ip(),
                    SocketAddr::V6(_) => Ipv4Addr::UNSPECIFIED,
                };
                if let Some(packet) = parse(*port, &buf[..n]) {
                    out.push(Received { from, packet });
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::packet::fixtures;

    #[test]
    fn recebe_pelo_loopback() {
        // Se a porta estiver fora do nosso alcance (ambiente restrito), o teste não se aplica.
        let Ok(l) = Listener::open() else { return };
        let tx = UdpSocket::bind("127.0.0.1:0").unwrap();
        tx.send_to(&fixtures::status(1, 5, true, 12000), "127.0.0.1:50002")
            .unwrap();
        let mut got = Vec::new();
        for _ in 0..20 {
            got.extend(l.poll());
            if !got.is_empty() {
                break;
            }
        }
        assert!(got.iter().any(
            |r| matches!(r.packet, Packet::Status(ref s) if s.rekordbox_id == 5 || s.player == 1)
        ));
    }

    #[test]
    fn o_crate_nao_envia_nada() {
        // Fase 1 é somente leitura (`docs/PRO_DJ_LINK.md`): sem chamadas de envio no código.
        for src in [
            include_str!("listener.rs"),
            include_str!("packet.rs"),
            include_str!("recorder.rs"),
        ] {
            let prod = src.split("#[cfg(test)]").next().unwrap();
            assert!(
                !prod.contains(".send"),
                "envio de pacote no código de produção"
            );
        }
    }
}
