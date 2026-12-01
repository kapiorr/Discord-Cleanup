// GENERATED from the original Python TRANSLATIONS table - keep keys in sync between languages.
// Placeholders use {name}; see i18n::t().

pub static EN: &[(&str, &str)] = &[
    (
        "bad_duration",
        "Invalid time format. Use e.g. 30s, 5m, 1h, 7d, 2w, 1mo.",
    ),
    (
        "duration_too_long",
        "That time is too long. The maximum is about 10 years.",
    ),
    ("bad_count_format", "Message count must be a whole number."),
    ("bad_count", "Message count must be 0 or greater."),
    (
        "confirm_time_only",
        "Messages in this channel will be deleted after {duration}.",
    ),
    (
        "confirm_count_only",
        "Messages in this channel will be deleted once there are more than {count} messages.",
    ),
    (
        "confirm_both",
        "Messages in this channel will be deleted after {duration}, or once there are more than {count} messages.",
    ),
    (
        "confirm_only_new",
        " Only messages sent after this was set up are affected — earlier messages are left alone.",
    ),
    (
        "warning_generic",
        "⚠️ Cleanup starts in {minutes} minutes — including old messages. Use `{mention} unset` before then to cancel.",
    ),
    (
        "warning_new_hint",
        "Tip: add `new` at the end of the `set` command (e.g. `{mention} set ... new`) if you'd rather only affect messages sent from now on, leaving existing messages untouched.",
    ),
    (
        "set_confirmation_disabled",
        "Both time and count are set to 0, so cleanup has been disabled for this channel.",
    ),
    (
        "unset_confirmation",
        "Cleanup has been disabled for this channel.",
    ),
    ("status_none", "Cleanup is not configured for this channel."),
    ("status_info", "Time: {time}, max messages: {count}."),
    (
        "status_cooldown",
        " Still in warm-up — cleanup starts <t:{timestamp}:R>.",
    ),
    (
        "status_only_new",
        "Only messages sent after cleanup was set up are affected.",
    ),
    (
        "admin_role_added",
        "Role **{name}** can now use bot commands.",
    ),
    (
        "admin_user_added",
        "User **{name}** can now use bot commands.",
    ),
    (
        "admin_role_removed",
        "Role **{name}** lost access to bot commands.",
    ),
    (
        "admin_user_removed",
        "User **{name}** lost access to bot commands.",
    ),
    (
        "adminlist_title",
        "**Access to commands (besides Manage Messages / Administrator):**",
    ),
    ("adminlist_roles", "Roles: {value}"),
    ("adminlist_users", "Users: {value}"),
    ("adminlist_none", "none"),
    (
        "vip_role_added",
        "Messages from role **{name}** will no longer be deleted by cleanup.",
    ),
    (
        "vip_user_added",
        "Messages from **{name}** will no longer be deleted by cleanup.",
    ),
    (
        "vip_role_removed",
        "Role **{name}** no longer skips cleanup.",
    ),
    ("vip_user_removed", "**{name}** no longer skips cleanup."),
    (
        "viplist_title",
        "**Roles/users whose messages are never deleted by cleanup:**",
    ),
    (
        "lang_admin_only",
        "Only a server Administrator can change the bot's language.",
    ),
    ("lang_invalid", "Invalid language. Use `EN` or `PL`."),
    (
        "lang_set",
        "Bot language for this server set to **{lang_name}**.",
    ),
    ("lang_name_en", "English"),
    ("lang_name_pl", "Polish"),
    ("help_title", "**Bot commands for cleaning channels:**"),
    (
        "help_set",
        "`{mention} set <time> <count>` — sets up cleanup for this channel.",
    ),
    (
        "help_set_example",
        "  e.g. `{mention} set 5m 10` — deletes messages older than 5 minutes, and once there are more than 10, deletes starting from the oldest.",
    ),
    (
        "help_set_units",
        "  allowed time units: `s` (seconds), `m` (minutes), `h` (hours), `d` (days), `w` (weeks), `mo` (months, 30 days), e.g. `30s`, `1m`, `1h`, `7d`, `1mo`.",
    ),
    (
        "help_set_zero",
        "  use `0` for either value to ignore that rule (e.g. `{mention} set 0 10` only limits by count); `{mention} set 0 0` disables cleanup, same as `{mention} unset`.",
    ),
    (
        "help_set_new",
        "  add `new` at the end (e.g. `{mention} set 24h 0 new`) to only apply cleanup to messages sent after this command — older messages are left alone entirely.",
    ),
    (
        "help_set_warning",
        "  cleanup doesn't start right away — the bot posts a warning and waits {minutes} minutes first, so there's time to `{mention} unset` if you change your mind. This also removes old messages (older than 14 days), not just recent ones.",
    ),
    (
        "help_unset",
        "`{mention} unset` — disables cleanup for this channel.",
    ),
    (
        "help_status",
        "`{mention} status` — shows the current configuration for this channel.",
    ),
    (
        "help_admin",
        "`{mention} admin @Role` or `{mention} admin @User` — grants access to commands (server Administrator only).",
    ),
    ("help_admin_example", "  e.g. `{mention} admin @Moderators`"),
    (
        "help_unadmin",
        "`{mention} unadmin @Role` or `{mention} unadmin @User` — revokes access (server Administrator only).",
    ),
    (
        "help_adminlist",
        "`{mention} adminlist` — shows roles/users with access to commands (server Administrator only).",
    ),
    (
        "help_vip",
        "`{mention} vip @Role` or `{mention} vip @User` — their messages are never deleted by cleanup (server Administrator only).",
    ),
    ("help_vip_example", "  e.g. `{mention} vip @Moderators`"),
    (
        "help_unvip",
        "`{mention} unvip @Role` or `{mention} unvip @User` — removes that exemption (server Administrator only).",
    ),
    (
        "help_viplist",
        "`{mention} viplist` — shows roles/users exempt from cleanup (server Administrator only).",
    ),
    (
        "help_lang",
        "`{mention} lang EN` or `{mention} lang PL` — sets the bot's language for this server (server Administrator only).",
    ),
    ("help_help", "`{mention} help` — shows this message."),
];

pub static PL: &[(&str, &str)] = &[
    (
        "bad_duration",
        "Zły format czasu. Użyj np. 30s, 5m, 1h, 7d, 2w, 1mo.",
    ),
    (
        "duration_too_long",
        "Ten czas jest zbyt długi. Maksimum to około 10 lat.",
    ),
    (
        "bad_count_format",
        "Liczba wiadomości musi być liczbą całkowitą.",
    ),
    (
        "bad_count",
        "Liczba wiadomości musi być większa lub równa 0.",
    ),
    (
        "confirm_time_only",
        "Wiadomości na tym kanale będą usuwane po {duration}.",
    ),
    (
        "confirm_count_only",
        "Wiadomości na tym kanale będą usuwane, gdy będzie ich więcej niż {count}.",
    ),
    (
        "confirm_both",
        "Wiadomości na tym kanale będą usuwane po {duration}, lub gdy będzie ich więcej niż {count}.",
    ),
    (
        "confirm_only_new",
        " Dotyczy tylko wiadomości wysłanych po tym ustawieniu — wcześniejsze zostają nietknięte.",
    ),
    (
        "warning_generic",
        "⚠️ Czyszczenie zacznie działać za {minutes} minut — łącznie ze starymi wiadomościami. Użyj `{mention} unset` wcześniej, żeby to anulować.",
    ),
    (
        "warning_new_hint",
        "Wskazówka: dopisz `new` na końcu komendy `set` (np. `{mention} set ... new`), jeśli wolisz, żeby dotyczyło to tylko wiadomości wysłanych od teraz, zostawiając istniejące bez zmian.",
    ),
    (
        "set_confirmation_disabled",
        "Czas i liczba wiadomości ustawione na 0, więc czyszczenie na tym kanale zostało wyłączone.",
    ),
    (
        "unset_confirmation",
        "Czyszczenie na tym kanale zostało wyłączone.",
    ),
    (
        "status_none",
        "Na tym kanale czyszczenie nie jest skonfigurowane.",
    ),
    (
        "status_info",
        "Czas: {time}, maks. liczba wiadomości: {count}.",
    ),
    (
        "status_cooldown",
        " Wciąż trwa rozgrzewka — czyszczenie zacznie się <t:{timestamp}:R>.",
    ),
    (
        "status_only_new",
        "Dotyczy tylko wiadomości wysłanych po skonfigurowaniu czyszczenia.",
    ),
    (
        "admin_role_added",
        "Rola **{name}** może teraz wydawać komendy botowi.",
    ),
    (
        "admin_user_added",
        "Użytkownik **{name}** może teraz wydawać komendy botowi.",
    ),
    (
        "admin_role_removed",
        "Rola **{name}** straciła dostęp do komend bota.",
    ),
    (
        "admin_user_removed",
        "Użytkownik **{name}** stracił dostęp do komend bota.",
    ),
    (
        "adminlist_title",
        "**Dostęp do komend (oprócz Manage Messages / Administrator):**",
    ),
    ("adminlist_roles", "Role: {value}"),
    ("adminlist_users", "Userzy: {value}"),
    ("adminlist_none", "brak"),
    (
        "vip_role_added",
        "Wiadomości od roli **{name}** nie będą już usuwane przy czyszczeniu.",
    ),
    (
        "vip_user_added",
        "Wiadomości od **{name}** nie będą już usuwane przy czyszczeniu.",
    ),
    (
        "vip_role_removed",
        "Rola **{name}** nie jest już pomijana przy czyszczeniu.",
    ),
    (
        "vip_user_removed",
        "**{name}** nie jest już pomijany/a przy czyszczeniu.",
    ),
    (
        "viplist_title",
        "**Role/userzy, których wiadomości nigdy nie są usuwane przy czyszczeniu:**",
    ),
    (
        "lang_admin_only",
        "Tylko Administrator serwera może zmienić język bota.",
    ),
    ("lang_invalid", "Zły język. Użyj `EN` lub `PL`."),
    (
        "lang_set",
        "Język bota na tym serwerze ustawiono na **{lang_name}**.",
    ),
    ("lang_name_en", "angielski"),
    ("lang_name_pl", "polski"),
    ("help_title", "**Komendy bota do czyszczenia kanałów:**"),
    (
        "help_set",
        "`{mention} set <czas> <liczba>` — ustawia czyszczenie kanału.",
    ),
    (
        "help_set_example",
        "  np. `{mention} set 5m 10` — usuwa wiadomości starsze niż 5 minut, a gdy jest ich więcej niż 10, kasuje od najstarszej.",
    ),
    (
        "help_set_units",
        "  dozwolone jednostki czasu: `s` (sekundy), `m` (minuty), `h` (godziny), `d` (dni), `w` (tygodnie), `mo` (miesiące, 30 dni), np. `30s`, `1m`, `1h`, `7d`, `1mo`.",
    ),
    (
        "help_set_zero",
        "  wpisz `0` w dowolnej wartości, żeby pominąć to kryterium (np. `{mention} set 0 10` limituje tylko liczbą); `{mention} set 0 0` wyłącza czyszczenie, tak jak `{mention} unset`.",
    ),
    (
        "help_set_new",
        "  dopisz `new` na końcu (np. `{mention} set 24h 0 new`), żeby czyszczenie dotyczyło tylko wiadomości wysłanych po tej komendzie — starsze zostają nietknięte.",
    ),
    (
        "help_set_warning",
        "  czyszczenie nie zaczyna się od razu — bot wysyła ostrzeżenie i czeka {minutes} minut, żeby można było zrobić `{mention} unset`, jeśli ktoś się rozmyśli. Kasowane są też stare wiadomości (starsze niż 14 dni), nie tylko te niedawne.",
    ),
    (
        "help_unset",
        "`{mention} unset` — wyłącza czyszczenie na tym kanale.",
    ),
    (
        "help_status",
        "`{mention} status` — pokazuje aktualną konfigurację tego kanału.",
    ),
    (
        "help_admin",
        "`{mention} admin @Rola` lub `{mention} admin @Uzytkownik` — nadaje dostęp do komend (tylko Administrator serwera).",
    ),
    ("help_admin_example", "  np. `{mention} admin @Moderatorzy`"),
    (
        "help_unadmin",
        "`{mention} unadmin @Rola` lub `{mention} unadmin @Uzytkownik` — odbiera dostęp (tylko Administrator serwera).",
    ),
    (
        "help_adminlist",
        "`{mention} adminlist` — pokazuje role/userów z dostępem do komend (tylko Administrator serwera).",
    ),
    (
        "help_vip",
        "`{mention} vip @Rola` lub `{mention} vip @Uzytkownik` — ich wiadomości nigdy nie są usuwane przy czyszczeniu (tylko Administrator serwera).",
    ),
    ("help_vip_example", "  np. `{mention} vip @Moderatorzy`"),
    (
        "help_unvip",
        "`{mention} unvip @Rola` lub `{mention} unvip @Uzytkownik` — cofa to wykluczenie (tylko Administrator serwera).",
    ),
    (
        "help_viplist",
        "`{mention} viplist` — pokazuje role/userów wykluczonych z czyszczenia (tylko Administrator serwera).",
    ),
    (
        "help_lang",
        "`{mention} lang EN` lub `{mention} lang PL` — ustawia język bota na tym serwerze (tylko Administrator serwera).",
    ),
    ("help_help", "`{mention} help` — pokazuje tę wiadomość."),
];
