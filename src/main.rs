mod config;
mod packet_utils;

use std::io::{Error, ErrorKind, Result};
use std::net::SocketAddr;
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use hickory_resolver::proto::rr::RData;
use hickory_resolver::TokioResolver;
use serde_json::{json, Value};
use tokio::io::{copy_bidirectional, AsyncWriteExt};
use tokio::net::{lookup_host, TcpListener, TcpSocket, TcpStream};
use tokio::time::timeout;

use config::{CONFIG, ICON};
use packet_utils::read_raw_packet;

const PORT: u16 = 25565;
const PING_TIMEOUT: Duration = Duration::from_secs(2);

static RESOLVER: LazyLock<TokioResolver> = LazyLock::new(|| {
    TokioResolver::builder_tokio()
        .and_then(|builder| builder.build())
        .unwrap_or_else(|e| panic!("Failed to create DNS resolver: {e}"))
});

static ONLINE_PLAYERS: AtomicI32 = AtomicI32::new(0);

struct PlayerSlot;

impl PlayerSlot {
    fn acquire() -> Option<Self> {
        ONLINE_PLAYERS
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |online| (online < CONFIG.max_players).then_some(online + 1))
            .ok()
            .map(|_| PlayerSlot)
    }
}

impl Drop for PlayerSlot {
    fn drop(&mut self) {
        ONLINE_PLAYERS.fetch_sub(1, Ordering::SeqCst);
    }
}

#[tokio::main]
async fn main() {
    let listener = TcpListener::bind(("0.0.0.0", PORT)).await
        .unwrap_or_else(|e| panic!("Failed to bind 0.0.0.0:{PORT}: {e}"));
   
    LazyLock::force(&ICON);
    println!("🚀 Proxy active! {:?}", *CONFIG);

    loop {
        let Ok((client, _)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };

        tokio::spawn(async move {
            if let Err(e) = handle_client(client).await {
                eprintln!("{e}");
            }
        });
    }
}

async fn handle_client(mut client: TcpStream) -> Result<()> {
    client.set_nodelay(true)?;
    let Ok(handshake_raw) = read_raw_packet(&mut client).await else { return Ok(()) };
    let next_state = packet_utils::get_next_state(&handshake_raw).ok_or_else(|| invalid("Malformed handshake"))?;
    let rewritten = packet_utils::rewrite_handshake_hostname(&handshake_raw, &CONFIG.server)
        .ok_or_else(|| invalid("Malformed handshake"))?;

    if next_state == 1 {
        read_raw_packet(&mut client).await?;
        let (version, latency) = tokio::join!(get_server_version(&rewritten), get_latency(&CONFIG.server));
        let json = json!({
            "version": version,
            "players": { "max": CONFIG.max_players, "online": ONLINE_PLAYERS.load(Ordering::SeqCst) },
            "description": {
                "text": format!("{}\nServer: {} | Ping: {}ms", CONFIG.desc, CONFIG.server, latency)
            },
            "favicon": *ICON,
        });

        let mut packet = packet_utils::write_var_int(0x00);
        packet.extend(packet_utils::write_string(&json.to_string()));
        client.write_all(&packet_utils::frame(packet)).await?;

        let Ok(ping) = read_raw_packet(&mut client).await else { return Ok(()) };
        client.write_all(&ping).await?;
        return Ok(());
    }

    let mut target = connect(&CONFIG.server).await?;
    target.write_all(&rewritten).await?;

    let Ok(login_start) = read_raw_packet(&mut client).await else { return Ok(()) };

    let mut input = login_start.as_slice();
    let username = packet_utils::read_var_int_from(&mut input)
        .and_then(|_| packet_utils::read_var_int_from(&mut input))
        .and_then(|_| packet_utils::read_string_from(&mut input));
    let Some(username) = username else { return Ok(()) };

    if !CONFIG.whitelist.contains(&username) {
        client.write_all(&packet_utils::create_disconnect_packet("§cYou are not whitelisted!")).await?;
        return Ok(());
    }

    let Some(_slot) = PlayerSlot::acquire() else {
        client.write_all(&packet_utils::create_disconnect_packet("§cThe proxy is full!")).await?;
        return Ok(());
    };

    target.write_all(&login_start).await?;

    println!("➡️ {username} joined");
    let start = Instant::now();
    let _ = copy_bidirectional(&mut client, &mut target).await;
    println!("⬅️ {username} left after {}", format_duration(start.elapsed()));
    Ok(())
}

fn format_duration(duration: Duration) -> String {
    let secs = duration.as_secs();
    format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

async fn resolve(host: &str) -> Result<SocketAddr> {
    let srv = RESOLVER.srv_lookup(format!("_minecraft._tcp.{host}")).await.ok().and_then(|lookup| {
        lookup.answers().iter()
            .filter_map(|record| match &record.data {
                RData::SRV(srv) => Some(srv.clone()),
                _ => None,
            })
            .min_by_key(|srv| srv.priority)
    });
    let (target, port) = srv.map_or_else(|| (host.to_string(), PORT), |srv| (srv.target.to_utf8(), srv.port));

    lookup_host((target, port)).await?
        .next()
        .ok_or_else(|| Error::new(ErrorKind::NotFound, format!("No address for {host}")))
}

async fn connect(host: &str) -> Result<TcpStream> {
    let addr = resolve(host).await?;
    let socket = if addr.is_ipv4() { TcpSocket::new_v4()? } else { TcpSocket::new_v6()? };
    socket.set_keepalive(true)?;
    socket.set_nodelay(true)?;
    socket.connect(addr).await
}

async fn get_latency(host: &str) -> i64 {
    let Ok(addr) = resolve(host).await else { return -1 };

    let start = Instant::now();
    match timeout(PING_TIMEOUT, TcpStream::connect(addr)).await {
        Ok(Ok(_)) => start.elapsed().as_millis() as i64,
        _ => -1,
    }
}

async fn get_server_version(handshake: &[u8]) -> Value {
    let fetch = async {
        let mut target = connect(&CONFIG.server).await.ok()?;
        target.write_all(handshake).await.ok()?;
        target.write_all(&packet_utils::frame(packet_utils::write_var_int(0x00))).await.ok()?;

        let response = read_raw_packet(&mut target).await.ok()?;
        let mut input = response.as_slice();
        packet_utils::read_var_int_from(&mut input)?;
        packet_utils::read_var_int_from(&mut input)?;
        let status: Value = serde_json::from_str(&packet_utils::read_string_from(&mut input)?).ok()?;
        status.get("version").cloned()
    };

    match timeout(PING_TIMEOUT, fetch).await {
        Ok(Some(version)) => version,
        _ => json!({ "name": "Offline", "protocol": -1 }),
    }
}

fn invalid(message: &str) -> Error {
    Error::new(ErrorKind::InvalidData, message)
}
