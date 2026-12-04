use std::io::{Error, ErrorKind, Result};
use std::net::SocketAddr;
use std::sync::LazyLock;
use std::time::Duration;

use hickory_resolver::proto::rr::RData;
use hickory_resolver::TokioResolver;
use tokio::net::{lookup_host, TcpSocket, TcpStream};

pub const PING_TIMEOUT: Duration = Duration::from_secs(3);
pub const DEFAULT_PORT: u16 = 25565;

static RESOLVER: LazyLock<TokioResolver> = LazyLock::new(|| {
    TokioResolver::builder_tokio()
        .and_then(|builder| builder.build())
        .unwrap_or_else(|e| panic!("Failed to create DNS resolver: {e}"))
});

async fn resolve(host: &str) -> Result<SocketAddr> {
    let srv = RESOLVER.srv_lookup(format!("_minecraft._tcp.{host}")).await.ok().and_then(|lookup| {
        lookup.answers().iter().filter_map(|record| match &record.data {
            RData::SRV(srv) => Some(srv.clone()),
            _ => None,
        }).min_by_key(|srv| srv.priority)
    });

    let (target, port) = srv.map_or_else(|| (host.to_string(), DEFAULT_PORT), |srv| (srv.target.to_utf8(), srv.port));
    lookup_host((target, port)).await?.next().ok_or_else(|| Error::new(ErrorKind::NotFound, format!("No address for {host}")))
}

pub async fn connect(host: &str) -> Result<TcpStream> {
    let addr = resolve(host).await?;
    let socket = if addr.is_ipv4() { TcpSocket::new_v4()? } else { TcpSocket::new_v6()? };
    socket.set_keepalive(true)?;
    socket.set_nodelay(true)?;
    socket.connect(addr).await
}