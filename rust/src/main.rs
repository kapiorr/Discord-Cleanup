use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use discord_cleaner_bot::commands::{self, State};
use discord_cleaner_bot::config::ConfigStore;
use discord_cleaner_bot::{cleanup, net};
use serenity::async_trait;
use serenity::model::channel::Message;
use serenity::model::gateway::{GatewayIntents, Ready};
use serenity::model::id::GuildId;
use serenity::prelude::*;
use tracing::{error, info};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

mod logging;

struct Handler {
    state: State,
    check_interval_secs: u64,
    loop_started: AtomicBool,
}

#[async_trait]
impl EventHandler for Handler {
    async fn ready(&self, _ctx: Context, ready: Ready) {
        net::mark_up();
        info!(
            "Zalogowano jako {} (ID: {})",
            ready.user.name, ready.user.id
        );
    }

    /// Fired once the guilds are in the cache - only then can channels be found.
    async fn cache_ready(&self, ctx: Context, _guilds: Vec<GuildId>) {
        if !self.loop_started.swap(true, Ordering::SeqCst) {
            tokio::spawn(cleanup::run_loop(
                ctx.http.clone(),
                ctx.cache.clone(),
                self.state.store.clone(),
                self.check_interval_secs,
            ));
        }
    }

    async fn resume(&self, _ctx: Context, _event: serenity::model::event::ResumedEvent) {
        net::mark_up();
    }

    async fn message(&self, ctx: Context, msg: Message) {
        commands::handle_message(&ctx, &msg, &self.state).await;
    }
}

fn env_u64(name: &str, default: u64) -> u64 {
    match std::env::var(name) {
        Ok(v) => v.trim().parse().unwrap_or_else(|_| {
            eprintln!("Zła wartość zmiennej {name}={v:?} - używam {default}");
            default
        }),
        Err(_) => default,
    }
}

/// `discord-cleaner-bot --healthcheck`: exit 0 while the cleanup loop keeps reporting in.
fn healthcheck() -> ! {
    let max_age =
        discord_cleaner_bot::health::max_age(env_u64("CHECK_INTERVAL_SECONDS", 20).max(1));
    match discord_cleaner_bot::health::check(&discord_cleaner_bot::health::path(), max_age) {
        Ok(()) => std::process::exit(0),
        Err(e) => {
            eprintln!("unhealthy: {e}");
            std::process::exit(1);
        }
    }
}

#[tokio::main]
async fn main() {
    if std::env::args().nth(1).as_deref() == Some("--healthcheck") {
        healthcheck();
    }
    tracing_subscriber::registry()
        .with(logging::filter())
        .with(logging::fmt_layer())
        .with(logging::OutageLayer)
        .init();

    let Some(token) = std::env::var("DISCORD_TOKEN")
        .ok()
        .filter(|t| !t.trim().is_empty())
    else {
        eprintln!("Brak zmiennej środowiskowej DISCORD_TOKEN");
        std::process::exit(1);
    };
    let config_path = std::env::var("CONFIG_PATH").unwrap_or_else(|_| "/data/config.json".into());
    let check_interval_secs = env_u64("CHECK_INTERVAL_SECONDS", 20).max(1);
    let warning_cooldown_secs = env_u64("WARNING_COOLDOWN_SECONDS", 600) as i64;

    let store = match ConfigStore::load(&config_path) {
        Ok(s) => Arc::new(s),
        Err(e) => {
            error!("{e}");
            std::process::exit(1);
        }
    };

    // Message Content is a privileged intent: it must be enabled in the Developer Portal.
    let intents =
        GatewayIntents::GUILDS | GatewayIntents::GUILD_MESSAGES | GatewayIntents::MESSAGE_CONTENT;

    let handler = Handler {
        state: State {
            store,
            warning_cooldown_secs,
        },
        check_interval_secs,
        loop_started: AtomicBool::new(false),
    };

    let mut client = match Client::builder(&token, intents)
        .event_handler(handler)
        .await
    {
        Ok(c) => c,
        Err(e) => {
            error!("Nie udało się utworzyć klienta Discord: {e}");
            std::process::exit(1);
        }
    };

    // Shut down cleanly on Ctrl-C / `docker stop` - also while the bot is still trying to
    // connect (e.g. during a network outage), when the shards never finish starting.
    let shard_manager = client.shard_manager.clone();
    tokio::select! {
        result = client.start() => {
            if let Err(e) = result {
                error!("Bot zakończył działanie z błędem: {e}");
                std::process::exit(1);
            }
        }
        _ = wait_for_shutdown_signal() => {
            info!("Zamykanie...");
            let _ = tokio::time::timeout(Duration::from_secs(5), shard_manager.shutdown_all()).await;
        }
    }
}

async fn wait_for_shutdown_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        match signal(SignalKind::terminate()) {
            Ok(mut term) => {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = term.recv() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}
