//! Chat commands. The bot is addressed by mentioning it: `@Bot set 5m 10`.

use std::sync::Arc;

use serenity::all::Permissions;
use serenity::builder::{CreateAllowedMentions, CreateMessage};
use serenity::client::Context;
use serenity::model::channel::Message;
use serenity::model::id::{ChannelId, GuildId, RoleId, UserId};
use time::{Duration as TimeDuration, OffsetDateTime};
use tracing::{debug, warn};

use crate::cleanup::delete_message_if_exists;
use crate::config::{ConfigStore, ListKind};
use crate::duration::{format_duration, parse_duration};
use crate::i18n::{Arg, DEFAULT_LANG, t};
use crate::net::describe;

/// Discord rejects messages longer than this many characters.
const DISCORD_MESSAGE_LIMIT: usize = 2000;

/// Shared state the command handlers need.
pub struct State {
    pub store: Arc<ConfigStore>,
    pub warning_cooldown_secs: i64,
}

// ---------------------------------------------------------------------------------------
// Parsing (pure, unit tested)
// ---------------------------------------------------------------------------------------

#[derive(Debug, PartialEq, Eq)]
pub struct Parsed<'a> {
    pub command: &'a str,
    pub args: Vec<&'a str>,
}

/// Splits `<@BOT> command arg arg...` (also the `<@!BOT>` form). Returns `None` when the
/// message doesn't start by mentioning the bot.
pub fn parse_command(content: &str, bot_id: u64) -> Option<Parsed<'_>> {
    let s = content.trim_start();
    let rest = s
        .strip_prefix(&format!("<@{bot_id}>"))
        .or_else(|| s.strip_prefix(&format!("<@!{bot_id}>")))?;
    let mut words = rest.split_whitespace();
    let command = words.next()?;
    Some(Parsed {
        command,
        args: words.collect(),
    })
}

#[derive(Debug, PartialEq, Eq)]
pub enum TargetToken {
    /// `<@&id>`
    Role(u64),
    /// `<@id>` / `<@!id>`
    User(u64),
    /// a bare id (role or user)
    Id(u64),
}

pub fn parse_target(token: &str) -> Option<TargetToken> {
    if let Some(inner) = token.strip_prefix("<@&").and_then(|s| s.strip_suffix('>')) {
        return inner
            .parse()
            .ok()
            .filter(|id| *id > 0)
            .map(TargetToken::Role);
    }
    if let Some(inner) = token.strip_prefix("<@").and_then(|s| s.strip_suffix('>')) {
        let inner = inner.strip_prefix('!').unwrap_or(inner);
        return inner
            .parse()
            .ok()
            .filter(|id| *id > 0)
            .map(TargetToken::User);
    }
    if !token.is_empty() && token.bytes().all(|b| b.is_ascii_digit()) {
        return token.parse().ok().filter(|id| *id > 0).map(TargetToken::Id);
    }
    None
}

pub fn build_help(lang: &str, mention: &str, cooldown_minutes: i64) -> String {
    let m: [Arg; 1] = [("mention", &mention)];
    let minutes_and_mention: [Arg; 2] = [("mention", &mention), ("minutes", &cooldown_minutes)];
    let line = |key: &str| t(lang, key, &m);
    [
        t(lang, "help_title", &[]),
        String::new(),
        line("help_set"),
        line("help_set_example"),
        t(lang, "help_set_units", &[]),
        line("help_set_zero"),
        line("help_set_new"),
        t(lang, "help_set_warning", &minutes_and_mention),
        String::new(),
        line("help_unset"),
        String::new(),
        line("help_status"),
        String::new(),
        line("help_admin"),
        line("help_admin_example"),
        String::new(),
        line("help_unadmin"),
        String::new(),
        line("help_adminlist"),
        String::new(),
        line("help_vip"),
        line("help_vip_example"),
        String::new(),
        line("help_unvip"),
        String::new(),
        line("help_viplist"),
        String::new(),
        line("help_lang"),
        String::new(),
        line("help_help"),
    ]
    .join("\n")
}

// ---------------------------------------------------------------------------------------
// Who is calling
// ---------------------------------------------------------------------------------------

struct Caller {
    guild_id: GuildId,
    user_id: UserId,
    role_ids: Vec<u64>,
    perms: Permissions,
}

/// Guild-wide permissions of a member (channel overwrites are ignored, like in the Python bot).
fn guild_permissions(
    ctx: &Context,
    guild_id: GuildId,
    user_id: UserId,
    member_roles: &[RoleId],
) -> Option<Permissions> {
    let guild = ctx.cache.guild(guild_id)?;
    if guild.owner_id == user_id {
        return Some(Permissions::all());
    }
    // The @everyone role has the same id as the guild.
    let mut perms = guild
        .roles
        .get(&RoleId::new(guild_id.get()))
        .map(|r| r.permissions)
        .unwrap_or_else(Permissions::empty);
    for role_id in member_roles {
        if let Some(role) = guild.roles.get(role_id) {
            perms |= role.permissions;
        }
    }
    if perms.contains(Permissions::ADMINISTRATOR) {
        return Some(Permissions::all());
    }
    Some(perms)
}

fn caller(ctx: &Context, msg: &Message) -> Option<Caller> {
    let guild_id = msg.guild_id?;
    let member = msg.member.as_ref()?;
    let perms = guild_permissions(ctx, guild_id, msg.author.id, &member.roles)?;
    Some(Caller {
        guild_id,
        user_id: msg.author.id,
        role_ids: member.roles.iter().map(|r| r.get()).collect(),
        perms,
    })
}

/// Manage Messages / Administrator, or on the `admin` list (as a user or through a role).
fn can_use_cleanup_commands(store: &ConfigStore, c: &Caller) -> bool {
    if c.perms.manage_messages() || c.perms.administrator() {
        return true;
    }
    let admins = store.get_list(ListKind::Admin, c.guild_id.get());
    admins.users.contains(&c.user_id.get()) || c.role_ids.iter().any(|r| admins.roles.contains(r))
}

/// Only a server Administrator may manage the access lists, VIPs and language.
fn can_manage_lists(c: &Caller) -> bool {
    c.perms.administrator()
}

// ---------------------------------------------------------------------------------------
// Sending
// ---------------------------------------------------------------------------------------

/// A plain message in the channel.
async fn send(ctx: &Context, msg: &Message, text: String) -> serenity::Result<Message> {
    msg.channel_id
        .send_message(&ctx.http, CreateMessage::new().content(text))
        .await
}

/// Splits `text` into pieces of at most `limit` characters, breaking only between lines
/// (a single line longer than `limit` is cut as a last resort).
pub fn split_message(text: &str, limit: usize) -> Vec<String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    for line in text.split('\n') {
        let mut line = line.to_string();
        while line.chars().count() > limit {
            let cut: String = line.chars().take(limit).collect();
            line = line.chars().skip(limit).collect();
            if !current.is_empty() {
                parts.push(std::mem::take(&mut current));
            }
            parts.push(cut);
        }
        let extra = if current.is_empty() { 0 } else { 1 };
        if current.chars().count() + extra + line.chars().count() > limit {
            parts.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push('\n');
        }
        current.push_str(&line);
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

/// A reply to the command message that doesn't ping its author.
async fn reply(ctx: &Context, msg: &Message, text: String) -> serenity::Result<Message> {
    let builder = CreateMessage::new()
        .content(text)
        .reference_message(msg)
        .allowed_mentions(CreateAllowedMentions::new().replied_user(false));
    msg.channel_id.send_message(&ctx.http, builder).await
}

async fn save(store: &ConfigStore) {
    if let Err(e) = store.save().await {
        warn!("Nie udało się zapisać konfiguracji: {e}");
    }
}

/// How people see the bot in this server: `@Nickname`.
async fn bot_mention(ctx: &Context, guild_id: GuildId) -> String {
    let bot_id = ctx.cache.current_user().id;
    match guild_id.member(&ctx.http, bot_id).await {
        Ok(member) => format!("@{}", member.display_name()),
        Err(_) => format!("@{}", ctx.cache.current_user().name),
    }
}

// ---------------------------------------------------------------------------------------
// Entry point
// ---------------------------------------------------------------------------------------

pub async fn handle_message(ctx: &Context, msg: &Message, state: &State) {
    if msg.author.bot {
        return;
    }
    let bot_id = ctx.cache.current_user().id.get();
    let Some(parsed) = parse_command(&msg.content, bot_id) else {
        return;
    };

    let result = dispatch(ctx, msg, state, &parsed).await;
    if let Err(e) = result {
        warn!(
            "Komenda `{}` nie powiodła się: {}",
            parsed.command,
            describe(&e)
        );
    }
}

async fn dispatch(
    ctx: &Context,
    msg: &Message,
    state: &State,
    p: &Parsed<'_>,
) -> serenity::Result<()> {
    // `status` is the only command that also works outside a server and without special rights.
    if p.command == "status" {
        return cmd_status(ctx, msg, state).await;
    }

    let Some(c) = caller(ctx, msg) else {
        debug!(
            "Ignoruję komendę `{}` (poza serwerem lub brak danych o użytkowniku)",
            p.command
        );
        return Ok(());
    };

    let allowed = match p.command {
        "set" | "unset" | "help" => can_use_cleanup_commands(&state.store, &c),
        "lang" | "admin" | "unadmin" | "adminlist" | "vip" | "unvip" | "viplist" => {
            can_manage_lists(&c)
        }
        _ => return Ok(()), // not one of ours
    };
    if !allowed {
        debug!(
            "Brak uprawnień użytkownika {} do komendy `{}`",
            c.user_id, p.command
        );
        return Ok(());
    }

    match p.command {
        "set" => cmd_set(ctx, msg, state, &c, &p.args).await,
        "unset" => cmd_unset(ctx, msg, state, &c).await,
        "lang" => cmd_lang(ctx, msg, state, &c, &p.args).await,
        "admin" => cmd_list_change(ctx, msg, state, &c, &p.args, ListKind::Admin, true).await,
        "unadmin" => cmd_list_change(ctx, msg, state, &c, &p.args, ListKind::Admin, false).await,
        "vip" => cmd_list_change(ctx, msg, state, &c, &p.args, ListKind::Vip, true).await,
        "unvip" => cmd_list_change(ctx, msg, state, &c, &p.args, ListKind::Vip, false).await,
        "adminlist" => cmd_list_show(ctx, msg, state, &c, ListKind::Admin).await,
        "viplist" => cmd_list_show(ctx, msg, state, &c, ListKind::Vip).await,
        "help" => cmd_help(ctx, msg, state, &c).await,
        _ => Ok(()),
    }
}

// ---------------------------------------------------------------------------------------
// Commands
// ---------------------------------------------------------------------------------------

/// `@bot set <time> <count> [new]`
async fn cmd_set(
    ctx: &Context,
    msg: &Message,
    state: &State,
    c: &Caller,
    args: &[&str],
) -> serenity::Result<()> {
    let store = &state.store;
    let lang = store.get_lang(c.guild_id.get());
    let [duration, count_arg, rest @ ..] = args else {
        return Ok(()); // missing arguments
    };

    let seconds = match parse_duration(duration, &lang) {
        Ok(s) => s,
        Err(text) => {
            send(ctx, msg, text).await?;
            return Ok(());
        }
    };
    let count: i64 = match count_arg.parse() {
        Ok(n) => n,
        Err(_) => {
            send(ctx, msg, t(&lang, "bad_count_format", &[])).await?;
            return Ok(());
        }
    };
    if count < 0 {
        send(ctx, msg, t(&lang, "bad_count", &[])).await?;
        return Ok(());
    }
    let only_new = rest.first().is_some_and(|m| m.eq_ignore_ascii_case("new"));

    let channel_id = msg.channel_id;
    let old = store.get_channel(channel_id.get());
    let old_pinned = old.as_ref().and_then(|o| o.pinned_message_id);
    let old_warning = old.as_ref().and_then(|o| o.warning_message_id);

    // Time and count both 0 -> works like `unset`.
    if seconds == 0 && count == 0 {
        remove_old_messages(ctx, channel_id, old_pinned, old_warning).await;
        store.remove_channel(channel_id.get());
        save(store).await;
        send(ctx, msg, t(&lang, "set_confirmation_disabled", &[])).await?;
        return Ok(());
    }

    let only_new_after = only_new.then(OffsetDateTime::now_utc);
    store.set_channel(channel_id.get(), seconds, count, only_new_after);

    // 1. The rule message - stays permanently as a reminder of the settings.
    let mut text = if count == 0 {
        t(
            &lang,
            "confirm_time_only",
            &[("duration", &format_duration(seconds))],
        )
    } else if seconds == 0 {
        t(&lang, "confirm_count_only", &[("count", &count)])
    } else {
        t(
            &lang,
            "confirm_both",
            &[("duration", &format_duration(seconds)), ("count", &count)],
        )
    };
    if only_new {
        text.push_str(&t(&lang, "confirm_only_new", &[]));
    }
    let confirmation = send(ctx, msg, text).await?;
    store.set_pinned_message(channel_id.get(), confirmation.id.get());
    save(store).await;

    // 2. The warning - disappears when the cooldown is over.
    let minutes = (state.warning_cooldown_secs / 60).max(1);
    let activate_at =
        OffsetDateTime::now_utc() + TimeDuration::seconds(state.warning_cooldown_secs);
    let mention = bot_mention(ctx, c.guild_id).await;
    let mut warning_text = t(
        &lang,
        "warning_generic",
        &[("minutes", &minutes), ("mention", &mention)],
    );
    if !only_new {
        warning_text.push(' ');
        warning_text.push_str(&t(&lang, "warning_new_hint", &[("mention", &mention)]));
    }
    let warning = send(ctx, msg, warning_text).await?;
    store.set_warning(channel_id.get(), warning.id.get(), activate_at);
    save(store).await;

    // Clean up the messages of the previous configuration, if there was one.
    let keep = [confirmation.id.get(), warning.id.get()];
    remove_old_messages(
        ctx,
        channel_id,
        old_pinned.filter(|id| !keep.contains(id)),
        old_warning.filter(|id| !keep.contains(id)),
    )
    .await;
    Ok(())
}

async fn remove_old_messages(
    ctx: &Context,
    channel: ChannelId,
    pinned: Option<u64>,
    warning: Option<u64>,
) {
    for id in [pinned, warning].into_iter().flatten() {
        if let Err(e) = delete_message_if_exists(&ctx.http, channel, id).await {
            warn!(
                "Nie udało się usunąć starej wiadomości {id}: {}",
                describe(&e)
            );
        }
    }
}

/// `@bot unset`
async fn cmd_unset(
    ctx: &Context,
    msg: &Message,
    state: &State,
    c: &Caller,
) -> serenity::Result<()> {
    let store = &state.store;
    let lang = store.get_lang(c.guild_id.get());
    let cfg = store.get_channel(msg.channel_id.get());
    remove_old_messages(
        ctx,
        msg.channel_id,
        cfg.as_ref().and_then(|c| c.pinned_message_id),
        cfg.as_ref().and_then(|c| c.warning_message_id),
    )
    .await;
    store.remove_channel(msg.channel_id.get());
    save(store).await;
    reply(ctx, msg, t(&lang, "unset_confirmation", &[])).await?;
    Ok(())
}

/// `@bot status` (everybody; works in DMs too)
async fn cmd_status(ctx: &Context, msg: &Message, state: &State) -> serenity::Result<()> {
    let store = &state.store;
    let lang = msg
        .guild_id
        .map(|g| store.get_lang(g.get()))
        .unwrap_or_else(|| DEFAULT_LANG.to_string());

    let Some(cfg) = store.get_channel(msg.channel_id.get()) else {
        reply(ctx, msg, t(&lang, "status_none", &[])).await?;
        return Ok(());
    };

    let mut text = t(
        &lang,
        "status_info",
        &[
            ("time", &format_duration(cfg.seconds)),
            ("count", &cfg.count),
        ],
    );
    if cfg.only_new_after.is_some() {
        text.push(' ');
        text.push_str(&t(&lang, "status_only_new", &[]));
    }
    if let Some(at) = cfg.activate_at.filter(|at| OffsetDateTime::now_utc() < *at) {
        text.push_str(&t(
            &lang,
            "status_cooldown",
            &[("timestamp", &at.unix_timestamp())],
        ));
    }
    reply(ctx, msg, text).await?;
    Ok(())
}

/// `@bot lang EN|PL`
async fn cmd_lang(
    ctx: &Context,
    msg: &Message,
    state: &State,
    c: &Caller,
    args: &[&str],
) -> serenity::Result<()> {
    let store = &state.store;
    let current = store.get_lang(c.guild_id.get());
    let Some(code) = args.first() else {
        return Ok(());
    };
    let code = code.to_lowercase();
    if code != "en" && code != "pl" {
        reply(ctx, msg, t(&current, "lang_invalid", &[])).await?;
        return Ok(());
    }
    store.set_lang(c.guild_id.get(), &code);
    save(store).await;
    let name_key = if code == "en" {
        "lang_name_en"
    } else {
        "lang_name_pl"
    };
    let lang_name = t(&code, name_key, &[]);
    reply(ctx, msg, t(&code, "lang_set", &[("lang_name", &lang_name)])).await?;
    Ok(())
}

enum Resolved {
    Role { id: u64, name: String },
    Member { id: u64, name: String },
}

/// Finds the role or member a command argument refers to (mention or bare id).
async fn resolve_target(ctx: &Context, guild_id: GuildId, token: &str) -> Option<Resolved> {
    let parsed = parse_target(token)?;

    if let TargetToken::Role(id) | TargetToken::Id(id) = parsed {
        let name = ctx
            .cache
            .guild(guild_id)
            .and_then(|g| g.roles.get(&RoleId::new(id)).map(|r| r.name.clone()));
        if let Some(name) = name {
            return Some(Resolved::Role { id, name });
        }
    }
    if let TargetToken::User(id) | TargetToken::Id(id) = parsed
        && let Ok(member) = guild_id.member(&ctx.http, UserId::new(id)).await
    {
        return Some(Resolved::Member {
            id,
            name: member.display_name().to_string(),
        });
    }
    None
}

/// `@bot admin|unadmin|vip|unvip @Role|@User`
async fn cmd_list_change(
    ctx: &Context,
    msg: &Message,
    state: &State,
    c: &Caller,
    args: &[&str],
    kind: ListKind,
    add: bool,
) -> serenity::Result<()> {
    let store = &state.store;
    let lang = store.get_lang(c.guild_id.get());
    let guild = c.guild_id.get();
    let Some(token) = args.first() else {
        return Ok(());
    };
    let Some(target) = resolve_target(ctx, c.guild_id, token).await else {
        debug!("Nie znaleziono roli ani użytkownika dla `{token}`");
        return Ok(());
    };

    let (key, name) = match (&target, kind, add) {
        (Resolved::Role { id, name }, ListKind::Admin, true) => {
            store.add_role(kind, guild, *id);
            ("admin_role_added", name)
        }
        (Resolved::Member { id, name }, ListKind::Admin, true) => {
            store.add_user(kind, guild, *id);
            ("admin_user_added", name)
        }
        (Resolved::Role { id, name }, ListKind::Admin, false) => {
            store.remove_role(kind, guild, *id);
            ("admin_role_removed", name)
        }
        (Resolved::Member { id, name }, ListKind::Admin, false) => {
            store.remove_user(kind, guild, *id);
            ("admin_user_removed", name)
        }
        (Resolved::Role { id, name }, ListKind::Vip, true) => {
            store.add_role(kind, guild, *id);
            ("vip_role_added", name)
        }
        (Resolved::Member { id, name }, ListKind::Vip, true) => {
            store.add_user(kind, guild, *id);
            ("vip_user_added", name)
        }
        (Resolved::Role { id, name }, ListKind::Vip, false) => {
            store.remove_role(kind, guild, *id);
            ("vip_role_removed", name)
        }
        (Resolved::Member { id, name }, ListKind::Vip, false) => {
            store.remove_user(kind, guild, *id);
            ("vip_user_removed", name)
        }
    };
    save(store).await;
    reply(ctx, msg, t(&lang, key, &[("name", name)])).await?;
    Ok(())
}

/// `@bot adminlist` / `@bot viplist`
async fn cmd_list_show(
    ctx: &Context,
    msg: &Message,
    state: &State,
    c: &Caller,
    kind: ListKind,
) -> serenity::Result<()> {
    let store = &state.store;
    let lang = store.get_lang(c.guild_id.get());
    let list = store.get_list(kind, c.guild_id.get());

    let role_names: Vec<String> = {
        let guild = ctx.cache.guild(c.guild_id);
        list.roles
            .iter()
            .map(|id| {
                guild
                    .as_ref()
                    .and_then(|g| g.roles.get(&RoleId::new(*id)).map(|r| r.name.clone()))
                    .unwrap_or_else(|| format!("(deleted role {id})"))
            })
            .collect()
    };
    let mut user_names = Vec::new();
    for id in &list.users {
        match c.guild_id.member(&ctx.http, UserId::new(*id)).await {
            Ok(member) => user_names.push(member.display_name().to_string()),
            Err(_) => user_names.push(format!("(unknown user {id})")),
        }
    }

    let none = t(&lang, "adminlist_none", &[]);
    let join = |names: &[String]| {
        if names.is_empty() {
            none.clone()
        } else {
            names.join(", ")
        }
    };
    let title_key = if kind == ListKind::Admin {
        "adminlist_title"
    } else {
        "viplist_title"
    };
    let text = [
        t(&lang, title_key, &[]),
        t(&lang, "adminlist_roles", &[("value", &join(&role_names))]),
        t(&lang, "adminlist_users", &[("value", &join(&user_names))]),
    ]
    .join("\n");
    reply(ctx, msg, text).await?;
    Ok(())
}

/// `@bot help`
async fn cmd_help(ctx: &Context, msg: &Message, state: &State, c: &Caller) -> serenity::Result<()> {
    let lang = state.store.get_lang(c.guild_id.get());
    let mention = bot_mention(ctx, c.guild_id).await;
    let minutes = (state.warning_cooldown_secs / 60).max(1);
    // The Polish help (or a long bot nickname) can exceed Discord's 2000 character limit.
    let mut parts =
        split_message(&build_help(&lang, &mention, minutes), DISCORD_MESSAGE_LIMIT).into_iter();
    if let Some(first) = parts.next() {
        reply(ctx, msg, first).await?;
    }
    for part in parts {
        send(ctx, msg, part).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mention_commands() {
        let p = parse_command("<@123> set 5m 10", 123).unwrap();
        assert_eq!(
            p,
            Parsed {
                command: "set",
                args: vec!["5m", "10"]
            }
        );
        let p = parse_command("<@!123>   help", 123).unwrap();
        assert_eq!(
            p,
            Parsed {
                command: "help",
                args: vec![]
            }
        );
        let p = parse_command("  <@123> admin <@&55>", 123).unwrap();
        assert_eq!(
            p,
            Parsed {
                command: "admin",
                args: vec!["<@&55>"]
            }
        );
    }

    #[test]
    fn ignores_other_messages() {
        assert_eq!(parse_command("set 5m 10", 123), None);
        assert_eq!(parse_command("<@456> set 5m 10", 123), None);
        assert_eq!(parse_command("hey <@123> set 5m 10", 123), None);
        assert_eq!(parse_command("<@123>", 123), None);
        assert_eq!(parse_command("<@1234> set", 123), None);
    }

    #[test]
    fn parses_targets() {
        assert_eq!(parse_target("<@&55>"), Some(TargetToken::Role(55)));
        assert_eq!(parse_target("<@77>"), Some(TargetToken::User(77)));
        assert_eq!(parse_target("<@!77>"), Some(TargetToken::User(77)));
        assert_eq!(parse_target("12345"), Some(TargetToken::Id(12345)));
        assert_eq!(parse_target("0"), None);
        assert_eq!(parse_target("@everyone"), None);
        assert_eq!(parse_target("<@&abc>"), None);
        assert_eq!(parse_target(""), None);
    }

    #[test]
    fn help_is_complete_and_has_no_leftover_placeholders() {
        for lang in ["en", "pl"] {
            let help = build_help(lang, "@Cleaner Bot", 10);
            assert!(help.contains("@Cleaner Bot set"));
            assert!(help.contains("10"));
            assert!(!help.contains("{mention}") && !help.contains("{minutes}"));
        }
    }

    #[test]
    fn long_help_is_split_into_messages_within_the_limit() {
        // The Polish help alone is just over 2000 characters, and long bot names make it worse.
        for lang in ["en", "pl"] {
            for mention in [
                "@Cleaner Bot",
                "@A very long server nickname for the bot 123456",
            ] {
                let help = build_help(lang, mention, 10);
                let parts = split_message(&help, DISCORD_MESSAGE_LIMIT);
                assert!(
                    parts
                        .iter()
                        .all(|p| p.chars().count() <= DISCORD_MESSAGE_LIMIT)
                );
                assert!(parts.iter().all(|p| !p.is_empty()));
                // Only blank separator lines at the start of a message may disappear.
                let non_blank = |t: &str| {
                    t.lines()
                        .filter(|l| !l.is_empty())
                        .map(String::from)
                        .collect::<Vec<_>>()
                };
                assert_eq!(
                    non_blank(&parts.join("\n")),
                    non_blank(&help),
                    "nothing may be lost or reordered"
                );
            }
        }
        assert!(
            split_message(&build_help("pl", "@Cleaner Bot", 10), DISCORD_MESSAGE_LIMIT).len() >= 2
        );
    }

    #[test]
    fn split_message_edge_cases() {
        assert_eq!(split_message("short", 2000), vec!["short"]);
        assert_eq!(split_message("a\nb\nc", 3), vec!["a\nb", "c"]);
        assert_eq!(split_message("abcdefgh", 3), vec!["abc", "def", "gh"]);
        assert!(split_message("", 10).is_empty());
    }

    #[test]
    fn every_translation_key_used_here_exists() {
        for key in [
            "bad_count",
            "bad_count_format",
            "confirm_time_only",
            "confirm_count_only",
            "confirm_both",
            "confirm_only_new",
            "warning_generic",
            "warning_new_hint",
            "set_confirmation_disabled",
            "unset_confirmation",
            "status_none",
            "status_info",
            "status_cooldown",
            "status_only_new",
            "admin_role_added",
            "admin_user_added",
            "admin_role_removed",
            "admin_user_removed",
            "vip_role_added",
            "vip_user_added",
            "vip_role_removed",
            "vip_user_removed",
            "adminlist_title",
            "viplist_title",
            "adminlist_roles",
            "adminlist_users",
            "adminlist_none",
            "lang_invalid",
            "lang_set",
            "lang_name_en",
            "lang_name_pl",
        ] {
            for lang in ["en", "pl"] {
                assert_ne!(t(lang, key, &[]), key, "missing {lang}:{key}");
            }
        }
    }
}
