use std::io::{Error, ErrorKind, Result};
use std::time::{Duration, Instant};

use tokio::io::{copy_bidirectional, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::config::CONFIG;
use crate::network::connect;
use crate::packet_utils::{self, read_raw_packet};
use crate::player_slot::PlayerSlot;
use crate::status::handle_status;

pub async fn handle_client(mut client: TcpStream) -> Result<()> {
    client.set_nodelay(true)?;
    let Ok(handshake_raw) = read_raw_packet(&mut client).await else { return Ok(()) };
    let next_state = packet_utils::get_next_state(&handshake_raw).ok_or_else(|| invalid("Malformed handshake"))?;
    let rewritten = packet_utils::rewrite_handshake_hostname(&handshake_raw, &CONFIG.server).ok_or_else(|| invalid("Malformed handshake"))?;

    if next_state == 1 {
        return handle_status(&mut client, &rewritten).await;
    }

    handle_login(client, &rewritten).await
}

async fn handle_login(mut client: TcpStream, handshake: &[u8]) -> Result<()> {
    let mut target = connect(&CONFIG.server).await?;
    target.write_all(handshake).await?;

    let Ok(login_start) = read_raw_packet(&mut client).await else { return Ok(()) };

    let mut input = login_start.as_slice();
    let username = packet_utils::read_var_int_from(&mut input)
        .and_then(|_| packet_utils::read_var_int_from(&mut input))
        .and_then(|_| packet_utils::read_string_from(&mut input));
    let Some(username) = username else { return Ok(()) };

    if !CONFIG.is_whitelisted(&username) {
        client.write_all(&packet_utils::create_disconnect_packet("§cYou are not whitelisted!")).await?;
        return Ok(());
    }

    let Some(_slot) = PlayerSlot::acquire() else {
        client.write_all(&packet_utils::create_disconnect_packet("§cThe proxy is full!")).await?;
        return Ok(());
    };

    target.write_all(&login_start).await?;

    tracing::info!("{username} joined ({}/{})", PlayerSlot::online(), CONFIG.max_players);
    let start = Instant::now();
    let _ = copy_bidirectional(&mut client, &mut target).await;
    tracing::info!("{username} left after {:?}", Duration::from_secs(start.elapsed().as_secs()));
    Ok(())
}

fn invalid(message: &str) -> Error {
    Error::new(ErrorKind::InvalidData, message)
}