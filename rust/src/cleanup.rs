//! The cleanup engine: decides what to delete in a channel and periodically does it.
//!
//! Discord's bulk delete only works for messages younger than 14 days, so a pass has up
//! to three parts:
//!
//! 1. **bulk** - messages older than the time limit but younger than 14 days (bulk deleted);
//! 2. **old**  - messages older than 14 days (deleted one by one);
//! 3. **count** - anything beyond the newest `count` messages, oldest first.
//!
//! The rule message, the VIP users/roles and (in `new` mode) everything sent before the
//! command are never touched.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use serenity::Error;
use serenity::builder::GetMessages;
use serenity::cache::Cache;
use serenity::http::Http;
use serenity::model::channel::Message;
use serenity::model::id::{ChannelId, GuildId, MessageId};
use time::{Duration as TimeDuration, OffsetDateTime};
use tokio::time::MissedTickBehavior;
use tracing::warn;

use crate::config::{ChannelConfig, ConfigStore, ListKind};
use crate::net::{self, describe, is_forbidden, is_network_error, is_not_found, is_server_error};

const DISCORD_EPOCH_MS: i64 = 1_420_070_400_000;

/// Bulk delete refuses the whole batch if any message is older than 14 days, so keep a
/// safety margin: a message that is a few minutes from the limit is treated as "old".
const BULK_MAX_AGE_DAYS: i64 = 14;
const BULK_SAFETY_MARGIN_MINUTES: i64 = 5;

/// Upper bounds for one pass, so a huge backlog is worked off over several passes.
const MAX_SCAN_BULK: usize = 1000;
const MAX_SCAN_OLD: usize = 500;
const MAX_DELETES_OLD: usize = 200;

// ---------------------------------------------------------------------------------------
// Snowflake / time helpers
// ---------------------------------------------------------------------------------------

pub fn snowflake_time(id: u64) -> OffsetDateTime {
    let ms = (id >> 22) as i128 + DISCORD_EPOCH_MS as i128;
    OffsetDateTime::from_unix_timestamp_nanos(ms * 1_000_000).unwrap_or(OffsetDateTime::UNIX_EPOCH)
}

/// The smallest snowflake created at `dt` (never 0, which Discord ids can't be).
pub fn time_to_snowflake(dt: OffsetDateTime) -> u64 {
    let ms = (dt.unix_timestamp_nanos() / 1_000_000 - DISCORD_EPOCH_MS as i128).max(0) as u64;
    (ms << 22).max(1)
}

/// Messages newer than this can safely go through bulk delete.
fn bulk_floor(now: OffsetDateTime) -> OffsetDateTime {
    now - TimeDuration::days(BULK_MAX_AGE_DAYS) + TimeDuration::minutes(BULK_SAFETY_MARGIN_MINUTES)
}

// ---------------------------------------------------------------------------------------
// Pure planning (unit tested)
// ---------------------------------------------------------------------------------------

/// A range of message times: `after < t < before` (`after: None` means "no lower bound").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub after: Option<OffsetDateTime>,
    pub before: OffsetDateTime,
}

#[derive(Debug, PartialEq, Eq)]
pub struct TimePlan {
    /// Younger than 14 days: bulk delete.
    pub bulk: Option<Window>,
    /// Older than 14 days: one by one.
    pub old: Option<Window>,
}

/// Which time ranges a "delete everything older than `seconds`" rule covers right now.
pub fn plan_time(
    now: OffsetDateTime,
    seconds: i64,
    only_new_after: Option<OffsetDateTime>,
) -> TimePlan {
    let cutoff = now - TimeDuration::seconds(seconds);
    let floor = bulk_floor(now);

    let bulk_after = match only_new_after {
        Some(n) if n > floor => n,
        _ => floor,
    };
    let bulk = (cutoff > bulk_after).then_some(Window {
        after: Some(bulk_after),
        before: cutoff,
    });

    let old_before = cutoff.min(floor);
    let old = match only_new_after {
        Some(n) => (old_before > n).then_some(Window {
            after: Some(n),
            before: old_before,
        }),
        None => Some(Window {
            after: None,
            before: old_before,
        }),
    };

    TimePlan { bulk, old }
}

/// Given the ids of the newest messages (newest first, already without protected ones),
/// returns the ones over the limit as `(bulk-deletable, too old for bulk)`.
pub fn split_excess(
    newest_first: &[u64],
    count: usize,
    now: OffsetDateTime,
) -> (Vec<u64>, Vec<u64>) {
    let floor = bulk_floor(now);
    let excess = newest_first.get(count..).unwrap_or(&[]);
    excess.iter().partition(|id| snowflake_time(**id) > floor)
}

// ---------------------------------------------------------------------------------------
// Protection (rule message, VIP users and roles)
// ---------------------------------------------------------------------------------------

struct Protection {
    guild_id: GuildId,
    rule_message_id: Option<u64>,
    vip_users: HashSet<u64>,
    vip_roles: HashSet<u64>,
    /// Roles per author, looked up lazily (`None` = could not be determined).
    roles_cache: HashMap<u64, Option<Vec<u64>>>,
}

impl Protection {
    fn new(store: &ConfigStore, guild_id: GuildId, rule_message_id: Option<u64>) -> Self {
        let vips = store.get_list(ListKind::Vip, guild_id.get());
        Self {
            guild_id,
            rule_message_id,
            vip_users: vips.users.into_iter().collect(),
            vip_roles: vips.roles.into_iter().collect(),
            roles_cache: HashMap::new(),
        }
    }

    async fn is_protected(&mut self, http: &Arc<Http>, msg: &Message) -> Result<bool, Error> {
        if Some(msg.id.get()) == self.rule_message_id {
            return Ok(true);
        }
        let author = msg.author.id.get();
        if self.vip_users.contains(&author) {
            return Ok(true);
        }
        // Without VIP roles there is nothing to look up; webhooks have no roles.
        if self.vip_roles.is_empty() || msg.webhook_id.is_some() {
            return Ok(false);
        }

        if !self.roles_cache.contains_key(&author) {
            let roles = match self.guild_id.member(http, msg.author.id).await {
                Ok(member) => Some(member.roles.iter().map(|r| r.get()).collect()),
                // Left the server: no roles, so not a VIP by role.
                Err(e) if is_not_found(&e) => Some(Vec::new()),
                Err(e) if is_network_error(&e) => return Err(e),
                Err(e) => {
                    warn!(
                        "Nie udało się sprawdzić ról użytkownika {author}: {}",
                        describe(&e)
                    );
                    None
                }
            };
            self.roles_cache.insert(author, roles);
        }

        Ok(match &self.roles_cache[&author] {
            Some(roles) => roles.iter().any(|r| self.vip_roles.contains(r)),
            // Unknown - err on the side of keeping the message.
            None => true,
        })
    }
}

// ---------------------------------------------------------------------------------------
// Fetching and deleting
// ---------------------------------------------------------------------------------------

/// Messages with `after < id < before`, oldest first, at most `max`.
async fn fetch_window_ascending(
    http: &Arc<Http>,
    channel: ChannelId,
    after: u64,
    before: u64,
    max: usize,
) -> Result<Vec<Message>, Error> {
    let mut out = Vec::new();
    let mut cursor = after.max(1);
    'pages: loop {
        let builder = GetMessages::new().after(MessageId::new(cursor)).limit(100);
        let mut batch = channel.messages(http, builder).await?;
        let received = batch.len();
        batch.sort_by_key(|m| m.id.get());
        for m in batch {
            if m.id.get() >= before {
                break 'pages;
            }
            cursor = m.id.get();
            out.push(m);
            if out.len() >= max {
                break 'pages;
            }
        }
        if received < 100 {
            break;
        }
    }
    Ok(out)
}

/// The newest messages (newest first), optionally starting below `before` and never going
/// down to `min_id` or lower. Returns at most `max` messages.
async fn fetch_descending(
    http: &Arc<Http>,
    channel: ChannelId,
    mut before: Option<u64>,
    min_id: Option<u64>,
    max: usize,
) -> Result<Vec<Message>, Error> {
    let mut out = Vec::new();
    while out.len() < max {
        let want = (max - out.len()).min(100);
        let mut builder = GetMessages::new().limit(want as u8);
        if let Some(b) = before {
            builder = builder.before(MessageId::new(b));
        }
        let mut batch = channel.messages(http, builder).await?;
        let received = batch.len();
        batch.sort_by_key(|m| std::cmp::Reverse(m.id.get()));
        for m in batch {
            if min_id.is_some_and(|min| m.id.get() <= min) {
                return Ok(out);
            }
            before = Some(m.id.get());
            out.push(m);
        }
        if received < want {
            break;
        }
    }
    Ok(out)
}

async fn delete_bulk(http: &Arc<Http>, channel: ChannelId, ids: &[u64]) -> Result<(), Error> {
    for chunk in ids.chunks(100) {
        channel
            .delete_messages(http, chunk.iter().map(|id| MessageId::new(*id)))
            .await?;
    }
    Ok(())
}

/// Deletes one message; only connection problems are an error (a failed delete of a single
/// message is retried by the next pass anyway).
async fn delete_one(http: &Arc<Http>, channel: ChannelId, id: u64) -> Result<(), Error> {
    match channel.delete_message(http, MessageId::new(id)).await {
        Err(e) if is_network_error(&e) => Err(e),
        _ => Ok(()),
    }
}

/// Deletes a specific message (e.g. the old warning); a message that is already gone is fine.
pub async fn delete_message_if_exists(
    http: &Arc<Http>,
    channel: ChannelId,
    message_id: u64,
) -> Result<(), Error> {
    match channel
        .delete_message(http, MessageId::new(message_id))
        .await
    {
        Ok(()) => Ok(()),
        Err(e) if is_not_found(&e) => Ok(()),
        Err(e) if is_network_error(&e) => Err(e),
        Err(e) => {
            warn!(
                "Nie udało się usunąć starej wiadomości {message_id} na kanale {channel}: {}",
                describe(&e)
            );
            Ok(())
        }
    }
}

// ---------------------------------------------------------------------------------------
// One channel
// ---------------------------------------------------------------------------------------

enum Flow {
    Continue,
    Stop,
}

/// Error policy of a single step: connection problems abort the pass (and are reported by
/// the caller), missing permissions stop work on this channel, anything else is logged and
/// retried on the next pass.
fn judge(result: Result<(), Error>, label: &str, channel: ChannelId) -> Result<Flow, Error> {
    match result {
        Ok(()) => Ok(Flow::Continue),
        Err(e) if is_network_error(&e) => Err(e),
        Err(e) if is_forbidden(&e) => {
            warn!("Brak uprawnień do czyszczenia kanału {channel}");
            Ok(Flow::Stop)
        }
        Err(e) if is_server_error(&e) => {
            warn!(
                "Discord chwilowo niedostępny podczas czyszczenia ({label}) kanału {channel}: {} — ponowię w kolejnym przebiegu.",
                describe(&e)
            );
            Ok(Flow::Continue)
        }
        Err(e) => {
            warn!(
                "Błąd podczas czyszczenia ({label}) kanału {channel}: {}",
                describe(&e)
            );
            Ok(Flow::Continue)
        }
    }
}

async fn bulk_step(
    http: &Arc<Http>,
    channel: ChannelId,
    window: Window,
    prot: &mut Protection,
) -> Result<(), Error> {
    let after = window.after.map(time_to_snowflake).unwrap_or(1);
    let before = time_to_snowflake(window.before);
    let msgs = fetch_window_ascending(http, channel, after, before, MAX_SCAN_BULK).await?;
    let mut ids = Vec::new();
    for m in &msgs {
        if !prot.is_protected(http, m).await? {
            ids.push(m.id.get());
        }
    }
    delete_bulk(http, channel, &ids).await
}

async fn old_step(
    http: &Arc<Http>,
    channel: ChannelId,
    window: Window,
    prot: &mut Protection,
) -> Result<(), Error> {
    let before = time_to_snowflake(window.before);
    let min_id = window.after.map(time_to_snowflake);
    let msgs = fetch_descending(http, channel, Some(before), min_id, MAX_SCAN_OLD).await?;
    let mut deleted = 0;
    for m in &msgs {
        if deleted >= MAX_DELETES_OLD {
            break;
        }
        if prot.is_protected(http, m).await? {
            continue;
        }
        delete_one(http, channel, m.id.get()).await?;
        deleted += 1;
    }
    Ok(())
}

async fn count_step(
    http: &Arc<Http>,
    channel: ChannelId,
    count: usize,
    only_new_after: Option<OffsetDateTime>,
    now: OffsetDateTime,
    prot: &mut Protection,
) -> Result<(), Error> {
    let min_id = only_new_after.map(time_to_snowflake);
    let msgs = fetch_descending(http, channel, None, min_id, count.saturating_add(100)).await?;
    let mut ids = Vec::new();
    for m in &msgs {
        if !prot.is_protected(http, m).await? {
            ids.push(m.id.get());
        }
    }
    let (fresh, old) = split_excess(&ids, count, now);
    delete_bulk(http, channel, &fresh).await?;
    for id in old {
        delete_one(http, channel, id).await?;
    }
    Ok(())
}

/// Runs one cleanup pass over a channel according to its configuration.
pub async fn cleanup_channel(
    http: &Arc<Http>,
    store: &ConfigStore,
    guild_id: GuildId,
    channel: ChannelId,
    cfg: &ChannelConfig,
    now: OffsetDateTime,
) -> Result<(), Error> {
    let mut prot = Protection::new(store, guild_id, cfg.pinned_message_id);

    // seconds == 0 -> the time rule is off, only the message count applies.
    if cfg.seconds > 0 {
        let plan = plan_time(now, cfg.seconds, cfg.only_new_after);
        if let Some(window) = plan.bulk {
            let res = bulk_step(http, channel, window, &mut prot).await;
            if let Flow::Stop = judge(res, "czas, bulk", channel)? {
                return Ok(());
            }
        }
        if let Some(window) = plan.old {
            let res = old_step(http, channel, window, &mut prot).await;
            if let Flow::Stop = judge(res, "czas, stare", channel)? {
                return Ok(());
            }
        }
    }

    // count == 0 -> the count rule is off.
    if cfg.count > 0 {
        let res = count_step(
            http,
            channel,
            cfg.count as usize,
            cfg.only_new_after,
            now,
            &mut prot,
        )
        .await;
        judge(res, "liczba", channel)?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// The periodic loop
// ---------------------------------------------------------------------------------------

fn guild_of_channel(cache: &Cache, channel_id: u64) -> Option<GuildId> {
    let channel_id = ChannelId::new(channel_id);
    cache.guilds().into_iter().find(|gid| {
        cache
            .guild(*gid)
            .is_some_and(|g| g.channels.contains_key(&channel_id))
    })
}

async fn process_channel(
    http: &Arc<Http>,
    store: &ConfigStore,
    guild_id: GuildId,
    channel_id: u64,
    cfg: &ChannelConfig,
    now: OffsetDateTime,
) -> Result<(), Error> {
    let channel = ChannelId::new(channel_id);

    // The cooldown is over: the warning has done its job, remove it.
    if let Some(warning_id) = cfg.warning_message_id {
        delete_message_if_exists(http, channel, warning_id).await?;
        store.clear_warning(channel_id);
        if let Err(e) = store.save().await {
            warn!("Nie udało się zapisać konfiguracji: {e}");
        }
    }

    cleanup_channel(http, store, guild_id, channel, cfg, now).await
}

/// One pass over every configured channel. Returns `false` if Discord could not be reached.
pub async fn run_pass(
    http: &Arc<Http>,
    cache: &Cache,
    store: &ConfigStore,
    interval_secs: u64,
) -> bool {
    let mut reachable = true;
    let now = OffsetDateTime::now_utc();
    for (channel_id, cfg) in store.all_channels() {
        let Some(guild_id) = guild_of_channel(cache, channel_id) else {
            continue; // not (yet) visible to the bot
        };
        if cfg.activate_at.is_some_and(|at| now < at) {
            continue; // still in the warm-up after `set`
        }
        match process_channel(http, store, guild_id, channel_id, &cfg, now).await {
            Ok(()) => net::mark_up(),
            Err(e) if is_network_error(&e) => {
                reachable = false;
                net::mark_down(&describe(&e), interval_secs);
            }
            Err(e) => warn!(
                "Błąd podczas czyszczenia kanału {channel_id}: {}",
                describe(&e)
            ),
        }
    }
    reachable
}

/// Runs forever, one pass every `interval_secs`.
pub async fn run_loop(
    http: Arc<Http>,
    cache: Arc<Cache>,
    store: Arc<ConfigStore>,
    interval_secs: u64,
) {
    let health_file = crate::health::path();
    let mut ticker = tokio::time::interval(Duration::from_secs(interval_secs.max(1)));
    ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
    loop {
        ticker.tick().await;
        if run_pass(&http, &cache, &store, interval_secs).await {
            crate::health::beat(&health_file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t0() -> OffsetDateTime {
        time::macros::datetime!(2026-12-01 12:00:00 UTC)
    }

    #[test]
    fn snowflake_roundtrip() {
        let now = t0();
        let id = time_to_snowflake(now);
        assert_eq!(snowflake_time(id), now);
        // known snowflake from the API docs (2016-04-30 11:18:25.796 UTC)
        assert_eq!(
            snowflake_time(175928847299117063).unix_timestamp_nanos() / 1_000_000,
            1_462_015_105_796
        );
        assert!(time_to_snowflake(OffsetDateTime::UNIX_EPOCH) >= 1);
    }

    #[test]
    fn short_limit_only_bulk_and_old_before_floor() {
        // 24h limit, no "new" mode: bulk = (floor, now-24h), old = everything older than the floor
        let now = t0();
        let plan = plan_time(now, 86_400, None);
        let floor = bulk_floor(now);
        assert_eq!(
            plan.bulk,
            Some(Window {
                after: Some(floor),
                before: now - TimeDuration::hours(24)
            })
        );
        assert_eq!(
            plan.old,
            Some(Window {
                after: None,
                before: floor
            })
        );
    }

    #[test]
    fn long_limit_has_no_bulk_part() {
        // 1 month: nothing younger than 14 days qualifies, only old messages (30 days+)
        let now = t0();
        let plan = plan_time(now, 30 * 86_400, None);
        assert_eq!(plan.bulk, None);
        assert_eq!(
            plan.old,
            Some(Window {
                after: None,
                before: now - TimeDuration::days(30)
            })
        );
    }

    #[test]
    fn new_mode_never_goes_below_the_command_time() {
        let now = t0();
        let started = now - TimeDuration::hours(3);
        // 1h rule, "new" since 3h ago: only the 2h-wide window between them (all younger than 14d)
        let plan = plan_time(now, 3_600, Some(started));
        assert_eq!(
            plan.bulk,
            Some(Window {
                after: Some(started),
                before: now - TimeDuration::hours(1)
            })
        );
        assert_eq!(plan.old, None);
        // rule longer than the time since the command: nothing qualifies yet
        let plan = plan_time(now, 4 * 3_600, Some(started));
        assert_eq!(
            plan,
            TimePlan {
                bulk: None,
                old: None
            }
        );
    }

    #[test]
    fn new_mode_with_an_old_command_time_still_reaches_old_messages() {
        let now = t0();
        let started = now - TimeDuration::days(40);
        let plan = plan_time(now, 86_400, Some(started));
        let floor = bulk_floor(now);
        assert_eq!(plan.bulk.unwrap().after, Some(floor));
        // old window is bounded below by the command time
        assert_eq!(
            plan.old,
            Some(Window {
                after: Some(started),
                before: floor
            })
        );
    }

    fn id_at(dt: OffsetDateTime) -> u64 {
        time_to_snowflake(dt)
    }

    #[test]
    fn excess_is_taken_from_the_oldest_end() {
        let now = t0();
        // newest first: 5 young messages, then 2 older than 14 days
        let ids: Vec<u64> = [1, 2, 3, 4, 5]
            .iter()
            .map(|h| id_at(now - TimeDuration::hours(*h)))
            .chain([20, 30].iter().map(|d| id_at(now - TimeDuration::days(*d))))
            .collect();
        let (fresh, old) = split_excess(&ids, 3, now);
        assert_eq!(fresh, vec![ids[3], ids[4]]);
        assert_eq!(old, vec![ids[5], ids[6]]);
        // nothing over the limit
        assert_eq!(split_excess(&ids, 7, now), (vec![], vec![]));
        assert_eq!(split_excess(&ids, 100, now), (vec![], vec![]));
    }

    #[test]
    fn messages_near_the_14_day_edge_count_as_old() {
        let now = t0();
        let almost = id_at(now - TimeDuration::days(14) + TimeDuration::minutes(2));
        let (fresh, old) = split_excess(&[almost], 0, now);
        assert!(fresh.is_empty());
        assert_eq!(old, vec![almost]);
    }
}
