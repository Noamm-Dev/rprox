mod client;
mod config;
mod network;
mod packet_utils;
mod player_slot;
mod status;

use std::sync::LazyLock;
use std::time::Duration;

use tokio::net::TcpListener;
use tokio::signal;

use config::{CONFIG, ICON};
use network::DEFAULT_PORT;

static LOGO: &str = include_str!("logo.txt");

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();

    let listener = TcpListener::bind(("0.0.0.0", DEFAULT_PORT)).await
        .unwrap_or_else(|e| panic!("Failed to bind 0.0.0.0:{DEFAULT_PORT}: {e}"));

    LazyLock::force(&ICON);
    println!("{LOGO}");
    tracing::info!("Listening on 0.0.0.0:{DEFAULT_PORT}");
    tracing::info!("Proxying to {}", CONFIG.server);
    tracing::info!("Max Players: {}, Whitelist: {:?}", CONFIG.max_players, CONFIG.whitelist);

    tokio::select! {
        _ = accept_loop(listener) => {},
        _ = wait_for_shutdown() => tracing::info!("Shutting down..."),
    }
}

async fn accept_loop(listener: TcpListener) {
    loop {
        let Ok((client, _)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };

        tokio::spawn(async move {
            if let Err(e) = client::handle_client(client).await {
                tracing::error!("{e}");
            }
        });
    }
}

async fn wait_for_shutdown() {
    #[cfg(unix)]
    let terminate = async {
        signal::unix::signal(signal::unix::SignalKind::terminate())
            .unwrap_or_else(|e| panic!("Failed to install SIGTERM handler: {e}"))
            .recv().await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        res = signal::ctrl_c() => {
            res.unwrap_or_else(|e| panic!("Failed to install Ctrl+C handler: {e}"));
            tracing::info!("SIGINT (Ctrl+C) received");
        },
        _ = terminate => tracing::info!("Termination signal received"),
    }
}
