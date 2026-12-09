//! Preferences and layout (slice 3.6): one row each per person, as JSON
//! (the contract's field names), changed by patches merged under the
//! row's lock (`kizuna_contract_identity::preferences::apply_*`), so two
//! devices changing different settings at once both count. A patch that
//! changes nothing writes nothing. The appearance's choices are stored by
//! name, the contract's enum value without its prefix, in lower case
//! (`MODE_DARK` → `"dark"`); the old `theme` and `increase_contrast` were
//! moved to mode and contrast by migration 0007 (C34).

use kizuna_contract_identity::preferences::{
    self as contract, Contrast, Density, Identity, LayoutState, Mode, Preferences, UpdateLayout,
    UpdatePreferences,
};
use kizuna_contract_identity::sections::SidebarSection;
use serde_json::{Map, Value, json};
use sqlx::PgConnection;
use uuid::Uuid;

use super::{Store, db};
use crate::Error;

const APPEARANCE: &str = "appearance";
const LAYOUT: &str = "layout";

/// A contract enum stored by name (`PREFIX` and its value's name).
trait Named: TryFrom<i32> + Into<i32> + Copy {
    const PREFIX: &'static str;
    fn proto_name(self) -> &'static str;
    fn of_proto_name(name: &str) -> Option<Self>;
}

macro_rules! named {
    ($($t:ty => $prefix:literal),*) => {$(
        impl Named for $t {
            const PREFIX: &'static str = $prefix;
            fn proto_name(self) -> &'static str {
                self.as_str_name()
            }
            fn of_proto_name(name: &str) -> Option<Self> {
                Self::from_str_name(name)
            }
        }
    )*};
}

named!(Mode => "MODE_", Contrast => "CONTRAST_", Identity => "IDENTITY_", Density => "DENSITY_");

/// The stored name of `raw` (none for `UNSPECIFIED` or a value not listed).
fn name_of<E: Named>(raw: Option<i32>) -> Option<String> {
    let name = E::try_from(raw?)
        .ok()?
        .proto_name()
        .strip_prefix(E::PREFIX)?;
    (name != "UNSPECIFIED").then(|| name.to_ascii_lowercase())
}

/// The value stored at `key`, back (none when it isn't one of the list).
fn named_at<E: Named>(v: &Value, key: &str) -> Option<i32> {
    let name = v.get(key)?.as_str()?;
    let raw = E::of_proto_name(&format!("{}{}", E::PREFIX, name.to_ascii_uppercase()))?.into();
    (name_of::<E>(Some(raw)).as_deref() == Some(name)).then_some(raw)
}

/// Sets `key` when `value` is.
fn put<T: Into<Value>>(m: &mut Map<String, Value>, key: &str, value: Option<T>) {
    if let Some(v) = value {
        m.insert(key.to_owned(), v.into());
    }
}

fn u32_at(v: &Value, key: &str) -> Option<u32> {
    v.get(key)?.as_u64().and_then(|n| u32::try_from(n).ok())
}

fn bool_at(v: &Value, key: &str) -> Option<bool> {
    v.get(key)?.as_bool()
}

/// `p` as stored (no version: that's its own column).
#[must_use]
pub fn preferences_json(p: &Preferences) -> Value {
    let mut m = Map::new();
    put(&mut m, "mode", name_of::<Mode>(p.mode));
    put(&mut m, "contrast", name_of::<Contrast>(p.contrast));
    put(&mut m, "identity", name_of::<Identity>(p.identity));
    put(&mut m, "density", name_of::<Density>(p.density));
    put(&mut m, "text_size_percent", p.text_size_percent);
    put(&mut m, "reduce_motion", p.reduce_motion);
    put(&mut m, "focus_rings", p.focus_rings);
    put(&mut m, "underline_links", p.underline_links);
    put(&mut m, "announce_new_messages", p.announce_new_messages);
    put(&mut m, "composer_expanded", p.composer_expanded);
    if !p.keybindings.is_empty() {
        let mut keys: Vec<(&String, &String)> = p.keybindings.iter().collect();
        keys.sort();
        let keys: Map<String, Value> = keys
            .into_iter()
            .map(|(id, k)| (id.clone(), Value::from(k.as_str())))
            .collect();
        m.insert("keybindings".to_owned(), Value::Object(keys));
    }
    Value::Object(m)
}

/// As stored, back (anything not understood is left out).
#[must_use]
pub fn preferences_of(v: &Value, version: i64) -> Preferences {
    Preferences {
        mode: named_at::<Mode>(v, "mode"),
        contrast: named_at::<Contrast>(v, "contrast"),
        identity: named_at::<Identity>(v, "identity"),
        density: named_at::<Density>(v, "density"),
        text_size_percent: u32_at(v, "text_size_percent"),
        reduce_motion: bool_at(v, "reduce_motion"),
        focus_rings: bool_at(v, "focus_rings"),
        underline_links: bool_at(v, "underline_links"),
        announce_new_messages: bool_at(v, "announce_new_messages"),
        composer_expanded: bool_at(v, "composer_expanded"),
        keybindings: v
            .get("keybindings")
            .and_then(Value::as_object)
            .map(|m| {
                m.iter()
                    .filter_map(|(id, k)| Some((id.clone(), k.as_str()?.to_owned())))
                    .collect()
            })
            .unwrap_or_default(),
        version,
    }
}

/// `l` as stored.
#[must_use]
pub fn layout_json(l: &LayoutState) -> Value {
    let mut m = Map::new();
    put(&mut m, "sidebar_width", l.sidebar_width);
    put(&mut m, "right_panel_width", l.right_panel_width);
    put(&mut m, "sidebar_collapsed", l.sidebar_collapsed);
    put(&mut m, "right_panel_open", l.right_panel_open);
    put(&mut m, "dms_collapsed", l.dms_collapsed);
    if !l.collapsed_category_ids.is_empty() {
        let ids: Vec<Value> = l
            .collapsed_category_ids
            .iter()
            .filter_map(|b| Uuid::from_slice(b).ok())
            .map(|u| json!(u.to_string()))
            .collect();
        m.insert("collapsed_category_ids".to_owned(), Value::Array(ids));
    }
    if !l.sections.is_empty() {
        m.insert(
            "sections".to_owned(),
            Value::Array(l.sections.iter().map(section_json).collect()),
        );
    }
    Value::Object(m)
}

fn uuid_text(b: &[u8]) -> Value {
    Uuid::from_slice(b).map_or(Value::Null, |u| json!(u.to_string()))
}

fn uuid_bytes(v: &Value) -> Option<Vec<u8>> {
    Uuid::parse_str(v.as_str()?)
        .ok()
        .map(|u| u.as_bytes().to_vec())
}

/// A sidebar section (5.5) as stored.
fn section_json(s: &SidebarSection) -> Value {
    json!({
        "id": uuid_text(&s.id),
        "workspace_id": uuid_text(&s.workspace_id),
        "name": s.name,
        "starred": s.starred,
        "channel_ids": s.channel_ids.iter().map(|c| uuid_text(c)).collect::<Vec<_>>(),
    })
}

/// As stored, back (one that can't be read is left out).
fn section_of(v: &Value) -> Option<SidebarSection> {
    Some(SidebarSection {
        id: uuid_bytes(v.get("id")?)?,
        workspace_id: uuid_bytes(v.get("workspace_id")?)?,
        name: v.get("name")?.as_str()?.to_owned(),
        starred: bool_at(v, "starred").unwrap_or(false),
        channel_ids: v
            .get("channel_ids")?
            .as_array()?
            .iter()
            .filter_map(uuid_bytes)
            .collect(),
    })
}

/// As stored, back.
#[must_use]
pub fn layout_of(v: &Value, version: i64) -> LayoutState {
    LayoutState {
        sidebar_width: u32_at(v, "sidebar_width"),
        right_panel_width: u32_at(v, "right_panel_width"),
        sidebar_collapsed: bool_at(v, "sidebar_collapsed"),
        right_panel_open: bool_at(v, "right_panel_open"),
        dms_collapsed: bool_at(v, "dms_collapsed"),
        collapsed_category_ids: v
            .get("collapsed_category_ids")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|s| Uuid::parse_str(s.as_str()?).ok())
                    .map(|u| u.as_bytes().to_vec())
                    .collect()
            })
            .unwrap_or_default(),
        sections: v
            .get("sections")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(section_of).collect())
            .unwrap_or_default(),
        version,
    }
}

/// A stored value (Postgres wrote it, so it parses; anything else reads
/// as no settings).
fn parse(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|_| json!({}))
}

/// `principal`'s row of `kind`, locked (made empty first if missing).
async fn locked(
    conn: &mut PgConnection,
    principal: Uuid,
    kind: &str,
) -> Result<(Value, i64), Error> {
    sqlx::query!(
        "INSERT INTO identity.user_preferences (principal_id, kind, value)
         VALUES ($1, $2, '{}') ON CONFLICT (principal_id, kind) DO NOTHING",
        principal,
        kind
    )
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    let row = sqlx::query!(
        r#"SELECT value::text AS "value!", version FROM identity.user_preferences
           WHERE principal_id = $1 AND kind = $2 FOR UPDATE"#,
        principal,
        kind
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok((parse(&row.value), row.version))
}

async fn write(
    conn: &mut PgConnection,
    principal: Uuid,
    kind: &str,
    value: &Value,
) -> Result<i64, Error> {
    sqlx::query_scalar!(
        "UPDATE identity.user_preferences
         SET value = $3::text::jsonb, version = version + 1, updated_at = now()
         WHERE principal_id = $1 AND kind = $2 RETURNING version",
        principal,
        kind,
        value.to_string()
    )
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

impl Store {
    /// `principal`'s preferences and layout (defaults, version 0, when
    /// never changed).
    ///
    /// # Errors
    /// `Unavailable` when the database fails.
    pub async fn preferences(&self, principal: Uuid) -> Result<(Preferences, LayoutState), Error> {
        let rows = sqlx::query!(
            r#"SELECT kind, value::text AS "value!", version FROM identity.user_preferences
               WHERE principal_id = $1"#,
            principal
        )
        .fetch_all(self.pool())
        .await
        .map_err(db)?;
        let (mut prefs, mut layout) = (Preferences::default(), LayoutState::default());
        for r in rows {
            match r.kind.as_str() {
                APPEARANCE => prefs = preferences_of(&parse(&r.value), r.version),
                LAYOUT => layout = layout_of(&parse(&r.value), r.version),
                _ => {}
            }
        }
        Ok((prefs, layout))
    }

    /// Applies `patch` to `principal`'s preferences: all of them now, and
    /// whether anything changed.
    ///
    /// # Errors
    /// `Invalid` for a bad patch; `Unavailable` when the database fails.
    pub async fn update_preferences(
        &self,
        principal: Uuid,
        patch: &UpdatePreferences,
    ) -> Result<(Preferences, bool), Error> {
        let mut tx = self.pool().begin().await.map_err(db)?;
        let (value, version) = locked(&mut tx, principal, APPEARANCE).await?;
        let mut now = preferences_of(&value, version);
        let changed = contract::apply_preferences(&mut now, patch)
            .map_err(|why| Error::Invalid(why.to_owned()))?;
        if changed {
            now.version = write(&mut tx, principal, APPEARANCE, &preferences_json(&now)).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok((now, changed))
    }

    /// Applies `patch` to `principal`'s layout, as
    /// [`Store::update_preferences`].
    ///
    /// # Errors
    /// `Invalid` for a bad patch; `Unavailable` when the database fails.
    pub async fn update_layout(
        &self,
        principal: Uuid,
        patch: &UpdateLayout,
    ) -> Result<(LayoutState, bool), Error> {
        let mut tx = self.pool().begin().await.map_err(db)?;
        let (value, version) = locked(&mut tx, principal, LAYOUT).await?;
        let mut now = layout_of(&value, version);
        let changed = contract::apply_layout(&mut now, patch)
            .map_err(|why| Error::Invalid(why.to_owned()))?;
        if changed {
            now.version = write(&mut tx, principal, LAYOUT, &layout_json(&now)).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok((now, changed))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_round_trip_as_json() {
        let p = Preferences {
            mode: Some(Mode::Dark.into()),
            contrast: Some(Contrast::High.into()),
            identity: Some(Identity::Washi.into()),
            density: Some(Density::Compact.into()),
            text_size_percent: Some(120),
            reduce_motion: Some(true),
            focus_rings: Some(false),
            underline_links: None,
            announce_new_messages: Some(false),
            composer_expanded: Some(true),
            keybindings: [("app.search".to_owned(), String::new())].into(),
            version: 7,
        };
        let v = preferences_json(&p);
        assert_eq!(
            (&v["mode"], &v["contrast"], &v["identity"], &v["density"]),
            (
                &json!("dark"),
                &json!("high"),
                &json!("washi"),
                &json!("compact")
            )
        );
        assert!(v.get("underline_links").is_none(), "unset stays unset");
        assert_eq!(preferences_of(&v, 7), p);
        // Not one of the list (or not as preferences_json writes it): left
        // out. The old keys are migration 0007's, never read here.
        assert_eq!(
            preferences_of(
                &json!({
                    "mode": "neon", "contrast": "HIGH", "identity": "unspecified",
                    "density": 2, "text_size_percent": -1,
                    "theme": "dark", "increase_contrast": true
                }),
                0
            ),
            Preferences::default()
        );
        // Every listed value round-trips; Unspecified is never stored.
        for raw in 0..=3 {
            let p = Preferences {
                mode: Some(raw),
                contrast: Some(raw),
                identity: Some(raw),
                ..Preferences::default()
            };
            let back = preferences_of(&preferences_json(&p), 0);
            let want = (raw != 0).then_some(raw);
            assert_eq!(
                (back.mode, back.contrast, back.identity),
                (want, want, want)
            );
        }
    }

    #[test]
    fn layout_round_trips_as_json() {
        let l = LayoutState {
            sidebar_width: Some(260),
            right_panel_width: None,
            sidebar_collapsed: Some(false),
            right_panel_open: Some(true),
            collapsed_category_ids: vec![Uuid::from_u128(5).as_bytes().to_vec()],
            dms_collapsed: Some(true),
            sections: vec![SidebarSection {
                id: Uuid::from_u128(7).as_bytes().to_vec(),
                workspace_id: Uuid::from_u128(1).as_bytes().to_vec(),
                name: "Clients".into(),
                starred: false,
                channel_ids: vec![Uuid::from_u128(9).as_bytes().to_vec()],
            }],
            version: 2,
        };
        let v = layout_json(&l);
        assert_eq!(v["sections"][0]["name"], "Clients");
        assert_eq!(
            v["collapsed_category_ids"][0],
            Uuid::from_u128(5).to_string()
        );
        assert_eq!(layout_of(&v, 2), l);
    }
}
