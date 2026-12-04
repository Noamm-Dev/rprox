use std::io::Result;
use std::time::Instant;

use serde_json::{json, Value};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::time::timeout;

use crate::config::{ CONFIG, ICON };
use crate::network::{ connect, PING_TIMEOUT };
use crate::packet_utils::{ self, read_raw_packet };
use crate::player_slot::PlayerSlot;

pub async fn handle_status(client: &mut TcpStream, handshake: &[u8]) -> Result<()> {
    read_raw_packet(client).await?;
    let (version, latency) = get_server_status(handshake).await;
    let json = json!({
        "version": version,
        "players": { "max": CONFIG.max_players, "online": PlayerSlot::online() },
        "description": { "text": format!("{}\nServer: {} | Ping: {}ms", CONFIG.desc, CONFIG.server, latency) },
        "favicon": *ICON,
    });

    let mut packet = packet_utils::write_var_int(0x00);
    packet.extend(packet_utils::write_string(&json.to_string()));
    client.write_all(&packet_utils::frame(packet)).await?;

    let Ok(ping) = read_raw_packet(client).await else { return Ok(()) };
    client.write_all(&ping).await?;
    Ok(())
}

async fn get_server_status(handshake: &[u8]) -> (Value, i64) {
    let fetch = async {
        let mut target = connect(&CONFIG.server).await.ok()?;
        target.write_all(handshake).await.ok()?;
        target.write_all(&packet_utils::frame(packet_utils::write_var_int(0x00))).await.ok()?;

        let response = read_raw_packet(&mut target).await.ok()?;
        let mut input = response.as_slice();
        packet_utils::read_var_int_from(&mut input)?;
        packet_utils::read_var_int_from(&mut input)?;
        let status: Value = serde_json::from_str(&packet_utils::read_string_from(&mut input)?).ok()?;
        let version = status.get("version").cloned()?;

        let mut ping = packet_utils::write_var_int(0x01);
        ping.extend(0i64.to_be_bytes());
        let start = Instant::now();
        target.write_all(&packet_utils::frame(ping)).await.ok()?;
        let latency = read_raw_packet(&mut target).await.map_or(-1, |_| start.elapsed().as_millis() as i64);
        Some((version, latency))
    };

    match timeout(PING_TIMEOUT, fetch).await {
        Ok(Some(status)) => status,
        _ => (json!({ "name": "Offline", "protocol": -1 }), -1),
    }
}