//! Persistent configuration (channels to clean + per-guild access lists + language).
//!
//! The JSON layout is the same as the Python version's `config.json`, so an existing
//! `data/config.json` keeps working unchanged.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

use crate::i18n::DEFAULT_LANG;

mod iso {
    //! Timestamps as ISO 8601 with a `+00:00` offset, exactly like Python's `isoformat()`.
    use serde::{Deserialize, Deserializer, Serializer};
    use time::format_description::well_known::Rfc3339;
    use time::macros::format_description;
    use time::{OffsetDateTime, PrimitiveDateTime, UtcOffset};

    pub fn serialize<S: Serializer>(
        value: &Option<OffsetDateTime>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        match value {
            Some(dt) => {
                let text = dt
                    .to_offset(UtcOffset::UTC)
                    .format(format_description!(
                        "[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:6]+00:00"
                    ))
                    .map_err(serde::ser::Error::custom)?;
                s.serialize_str(&text)
            }
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> Result<Option<OffsetDateTime>, D::Error> {
        let Some(raw) = Option::<String>::deserialize(d)? else {
            return Ok(None);
        };
        if let Ok(dt) = OffsetDateTime::parse(&raw, &Rfc3339) {
            return Ok(Some(dt.to_offset(UtcOffset::UTC)));
        }
        // Naive timestamps (no offset) were never written by the bot, but treat them as UTC.
        PrimitiveDateTime::parse(
            &raw,
            format_description!(
                "[year]-[month]-[day]T[hour]:[minute]:[second][optional [.[subsecond]]]"
            ),
        )
        .map(|n| Some(n.assume_utc()))
        .map_err(serde::de::Error::custom)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChannelConfig {
    pub seconds: i64,
    pub count: i64,
    #[serde(default)]
    pub pinned_message_id: Option<u64>,
    #[serde(default)]
    pub warning_message_id: Option<u64>,
    #[serde(default, with = "iso")]
    pub activate_at: Option<OffsetDateTime>,
    #[serde(default, with = "iso")]
    pub only_new_after: Option<OffsetDateTime>,
}

/// Roles and users in a per-guild list (commands access / cleanup exemption).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct IdList {
    #[serde(default)]
    pub roles: Vec<u64>,
    #[serde(default)]
    pub users: Vec<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListKind {
    /// Roles/users allowed to use the bot's commands.
    Admin,
    /// Roles/users whose messages are never deleted.
    Vip,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Data {
    #[serde(default)]
    channels: BTreeMap<String, ChannelConfig>,
    #[serde(default)]
    guild_admins: BTreeMap<String, IdList>,
    #[serde(default)]
    guild_lang: BTreeMap<String, String>,
    #[serde(default)]
    guild_vips: BTreeMap<String, IdList>,
}

pub struct ConfigStore {
    path: PathBuf,
    data: Mutex<Data>,
    /// Serialises file writes so two concurrent saves can never interleave.
    save_lock: tokio::sync::Mutex<()>,
}

fn remove_id(list: &mut Vec<u64>, id: u64) {
    list.retain(|x| *x != id);
}

fn add_id(list: &mut Vec<u64>, id: u64) {
    if !list.contains(&id) {
        list.push(id);
    }
}

impl ConfigStore {
    /// Loads the config file if it exists, otherwise starts empty.
    pub fn load(path: impl AsRef<Path>) -> Result<Self, String> {
        let path = path.as_ref().to_path_buf();
        let data = if path.exists() {
            let text = std::fs::read_to_string(&path)
                .map_err(|e| format!("cannot read {}: {e}", path.display()))?;
            parse_data(&text).map_err(|e| format!("invalid config {}: {e}", path.display()))?
        } else {
            Data::default()
        };
        Ok(Self {
            path,
            data: Mutex::new(data),
            save_lock: tokio::sync::Mutex::new(()),
        })
    }

    fn data(&self) -> std::sync::MutexGuard<'_, Data> {
        // The data is plain values; a poisoned lock can't leave it half-updated in a harmful way.
        self.data.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Writes the config atomically (temp file + rename).
    pub async fn save(&self) -> std::io::Result<()> {
        let _guard = self.save_lock.lock().await;
        let json = {
            let data = self.data();
            serde_json::to_string_pretty(&*data).map_err(std::io::Error::other)?
        };
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
        {
            tokio::fs::create_dir_all(parent).await?;
        }
        let mut tmp = self.path.clone().into_os_string();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        tokio::fs::write(&tmp, json).await?;
        tokio::fs::rename(&tmp, &self.path).await
    }

    // --- channels ---

    pub fn set_channel(
        &self,
        channel_id: u64,
        seconds: i64,
        count: i64,
        only_new_after: Option<OffsetDateTime>,
    ) {
        self.data().channels.insert(
            channel_id.to_string(),
            ChannelConfig {
                seconds,
                count,
                pinned_message_id: None,
                warning_message_id: None,
                activate_at: None,
                only_new_after,
            },
        );
    }

    pub fn set_pinned_message(&self, channel_id: u64, message_id: u64) {
        if let Some(cfg) = self.data().channels.get_mut(&channel_id.to_string()) {
            cfg.pinned_message_id = Some(message_id);
        }
    }

    pub fn set_warning(&self, channel_id: u64, message_id: u64, activate_at: OffsetDateTime) {
        if let Some(cfg) = self.data().channels.get_mut(&channel_id.to_string()) {
            cfg.warning_message_id = Some(message_id);
            cfg.activate_at = Some(activate_at);
        }
    }

    pub fn clear_warning(&self, channel_id: u64) {
        if let Some(cfg) = self.data().channels.get_mut(&channel_id.to_string()) {
            cfg.warning_message_id = None;
        }
    }

    pub fn remove_channel(&self, channel_id: u64) {
        self.data().channels.remove(&channel_id.to_string());
    }

    pub fn get_channel(&self, channel_id: u64) -> Option<ChannelConfig> {
        self.data().channels.get(&channel_id.to_string()).cloned()
    }

    pub fn all_channels(&self) -> Vec<(u64, ChannelConfig)> {
        self.data()
            .channels
            .iter()
            .filter_map(|(k, v)| k.parse::<u64>().ok().map(|id| (id, v.clone())))
            .collect()
    }

    // --- admin / VIP lists ---

    pub fn get_list(&self, kind: ListKind, guild_id: u64) -> IdList {
        let data = self.data();
        let map = match kind {
            ListKind::Admin => &data.guild_admins,
            ListKind::Vip => &data.guild_vips,
        };
        map.get(&guild_id.to_string()).cloned().unwrap_or_default()
    }

    fn with_list<R>(&self, kind: ListKind, guild_id: u64, f: impl FnOnce(&mut IdList) -> R) -> R {
        let mut data = self.data();
        let map = match kind {
            ListKind::Admin => &mut data.guild_admins,
            ListKind::Vip => &mut data.guild_vips,
        };
        f(map.entry(guild_id.to_string()).or_default())
    }

    pub fn add_role(&self, kind: ListKind, guild_id: u64, role_id: u64) {
        self.with_list(kind, guild_id, |l| add_id(&mut l.roles, role_id));
    }

    pub fn remove_role(&self, kind: ListKind, guild_id: u64, role_id: u64) {
        self.with_list(kind, guild_id, |l| remove_id(&mut l.roles, role_id));
    }

    pub fn add_user(&self, kind: ListKind, guild_id: u64, user_id: u64) {
        self.with_list(kind, guild_id, |l| add_id(&mut l.users, user_id));
    }

    pub fn remove_user(&self, kind: ListKind, guild_id: u64, user_id: u64) {
        self.with_list(kind, guild_id, |l| remove_id(&mut l.users, user_id));
    }

    // --- language ---

    pub fn get_lang(&self, guild_id: u64) -> String {
        self.data()
            .guild_lang
            .get(&guild_id.to_string())
            .cloned()
            .unwrap_or_else(|| DEFAULT_LANG.to_string())
    }

    pub fn set_lang(&self, guild_id: u64, lang: &str) {
        self.data()
            .guild_lang
            .insert(guild_id.to_string(), lang.to_string());
    }
}

/// Parses the JSON text, including the oldest Python format (a bare map of channels).
fn parse_data(text: &str) -> Result<Data, serde_json::Error> {
    let mut value: serde_json::Value = serde_json::from_str(text)?;
    if let Some(obj) = value.as_object()
        && !obj.contains_key("channels")
        && !obj.contains_key("guild_admins")
    {
        value = serde_json::json!({ "channels": value });
    }
    serde_json::from_value(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file in exactly the shape the Python bot writes.
    const PYTHON_CONFIG: &str = r#"{
      "channels": {
        "887812331411750986": {
          "seconds": 86400,
          "count": 50,
          "pinned_message_id": 1234567890123456789,
          "warning_message_id": null,
          "activate_at": "2026-11-03T03:36:37.599123+00:00",
          "only_new_after": "2026-11-03T03:26:37+00:00"
        },
        "111": { "seconds": 300, "count": 0, "pinned_message_id": null,
                 "warning_message_id": 5, "activate_at": null, "only_new_after": null }
      },
      "guild_admins": { "42": { "roles": [1, 2], "users": [3] } },
      "guild_lang": { "42": "pl" },
      "guild_vips": { "42": { "roles": [], "users": [9] } }
    }"#;

    #[test]
    fn loads_a_python_written_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        std::fs::write(&path, PYTHON_CONFIG).unwrap();
        let store = ConfigStore::load(&path).unwrap();

        let ch = store.get_channel(887812331411750986).unwrap();
        assert_eq!(ch.seconds, 86400);
        assert_eq!(ch.count, 50);
        assert_eq!(ch.pinned_message_id, Some(1234567890123456789));
        assert_eq!(
            ch.activate_at,
            Some(
                time::macros::datetime!(2026-11-03 03:36:37 UTC)
                    + time::Duration::microseconds(599123)
            )
        );
        assert_eq!(
            ch.only_new_after,
            Some(time::macros::datetime!(2026-11-03 03:26:37 UTC))
        );
        assert_eq!(store.get_channel(111).unwrap().warning_message_id, Some(5));
        assert_eq!(
            store.get_list(ListKind::Admin, 42),
            IdList {
                roles: vec![1, 2],
                users: vec![3]
            }
        );
        assert_eq!(store.get_list(ListKind::Vip, 42).users, vec![9]);
        assert_eq!(store.get_lang(42), "pl");
        assert_eq!(store.get_lang(7), "en");
        assert_eq!(store.all_channels().len(), 2);
    }

    #[test]
    fn loads_the_oldest_flat_format() {
        let data = parse_data(
            r#"{"123": {"seconds": 60, "count": 5, "pinned_message_id": null,
                        "warning_message_id": null, "activate_at": null, "only_new_after": null}}"#,
        )
        .unwrap();
        assert_eq!(data.channels["123"].seconds, 60);
    }

    #[test]
    fn tolerates_missing_optional_fields() {
        let data = parse_data(r#"{"channels": {"1": {"seconds": 1, "count": 2}}}"#).unwrap();
        assert_eq!(data.channels["1"].activate_at, None);
        assert_eq!(data.channels["1"].pinned_message_id, None);
    }

    #[tokio::test]
    async fn save_then_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("config.json");
        let store = ConfigStore::load(&path).unwrap();
        let when = time::macros::datetime!(2026-12-01 12:00:00 UTC);

        store.set_channel(10, 3600, 20, Some(when));
        store.set_pinned_message(10, 77);
        store.set_warning(10, 78, when);
        store.add_role(ListKind::Admin, 1, 5);
        store.add_role(ListKind::Admin, 1, 5); // duplicate is ignored
        store.add_user(ListKind::Vip, 1, 6);
        store.set_lang(1, "pl");
        store.save().await.unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("2026-12-01T12:00:00.000000+00:00"), "{text}");
        assert!(!dir.path().join("nested").join("config.json.tmp").exists());

        let again = ConfigStore::load(&path).unwrap();
        assert_eq!(again.get_channel(10), store.get_channel(10));
        assert_eq!(again.get_list(ListKind::Admin, 1).roles, vec![5]);
        assert_eq!(again.get_list(ListKind::Vip, 1).users, vec![6]);
        assert_eq!(again.get_lang(1), "pl");
    }

    #[test]
    fn warning_and_channel_mutations() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::load(dir.path().join("c.json")).unwrap();
        let when = OffsetDateTime::now_utc();
        store.set_channel(1, 60, 0, None);
        store.set_warning(1, 9, when);
        store.clear_warning(1);
        let cfg = store.get_channel(1).unwrap();
        assert_eq!(cfg.warning_message_id, None);
        assert_eq!(cfg.activate_at, Some(when)); // cooldown stays after the warning is removed
        store.remove_channel(1);
        assert!(store.get_channel(1).is_none());
        // updates on a missing channel are no-ops
        store.set_pinned_message(1, 1);
        assert!(store.get_channel(1).is_none());
    }

    #[test]
    fn remove_from_lists() {
        let dir = tempfile::tempdir().unwrap();
        let store = ConfigStore::load(dir.path().join("c.json")).unwrap();
        store.add_user(ListKind::Admin, 1, 2);
        store.add_role(ListKind::Admin, 1, 3);
        store.remove_user(ListKind::Admin, 1, 2);
        store.remove_role(ListKind::Admin, 1, 3);
        assert_eq!(store.get_list(ListKind::Admin, 1), IdList::default());
    }

    #[test]
    fn invalid_file_is_an_error_not_a_silent_reset() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.json");
        std::fs::write(&path, "{ not json").unwrap();
        assert!(ConfigStore::load(&path).is_err());
    }

    #[derive(Serialize, Deserialize, PartialEq, Debug)]
    struct Stamp(#[serde(with = "super::iso")] Option<OffsetDateTime>);

    #[test]
    fn timestamps_use_python_isoformat() {
        let at =
            time::macros::datetime!(2026-11-03 03:36:37 UTC) + time::Duration::microseconds(599123);
        let json = serde_json::to_string(&Stamp(Some(at))).unwrap();
        assert_eq!(json, r#""2026-11-03T03:36:37.599123+00:00""#);
        assert_eq!(
            serde_json::from_str::<Stamp>(&json).unwrap(),
            Stamp(Some(at))
        );
        // whole seconds still carry the microsecond part, like the previous implementation
        let whole = time::macros::datetime!(2026-12-01 12:00:00 UTC);
        assert_eq!(
            serde_json::to_string(&Stamp(Some(whole))).unwrap(),
            r#""2026-12-01T12:00:00.000000+00:00""#
        );
        // Python omits zero microseconds, "Z" and naive timestamps must be read as UTC too
        for raw in [
            "2026-12-01T12:00:00+00:00",
            "2026-12-01T12:00:00Z",
            "2026-12-01T12:00:00",
        ] {
            let parsed: Stamp = serde_json::from_str(&format!("\"{raw}\"")).unwrap();
            assert_eq!(parsed, Stamp(Some(whole)), "{raw}");
        }
        let plus2: Stamp = serde_json::from_str(r#""2026-12-01T14:00:00+02:00""#).unwrap();
        assert_eq!(plus2, Stamp(Some(whole)));
        assert_eq!(serde_json::from_str::<Stamp>("null").unwrap(), Stamp(None));
    }
}
