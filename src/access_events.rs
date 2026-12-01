//! Typed member, role and ban notifications from authenticated event data.

use crate::{Event, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
/// A member's roles and nickname after one change.
///
/// ```
/// let update: rappin::MemberUpdate = serde_json::from_value(serde_json::json!({
///     "server_id": uuid::Uuid::nil(), "user_id": uuid::Uuid::nil(), "roles": []
/// })).unwrap();
/// assert!(update.roles.is_empty());
/// ```
pub struct MemberUpdate {
    /// Server whose membership changed.
    pub server_id: Uuid,
    /// Changed member.
    pub user_id: Uuid,
    /// Username, when reported.
    #[serde(default)]
    pub username: Option<String>,
    /// Server nickname now, or None without one.
    #[serde(default)]
    pub nickname: Option<String>,
    /// Every role ID the member has now.
    pub roles: Vec<Uuid>,
    /// Remaining original fields, including future additions.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
/// A created, changed or deleted role.
///
/// ```
/// let role: rappin::RoleChange = serde_json::from_value(serde_json::json!({
///     "server_id": uuid::Uuid::nil(), "id": uuid::Uuid::nil(), "perms": {"kick_members": true}
/// })).unwrap();
/// assert_eq!(role.permission("kick_members"), Some(true));
/// assert_eq!(role.permission("ban_members"), None);
/// ```
pub struct RoleChange {
    /// Role ID.
    pub id: Uuid,
    /// Owning server.
    pub server_id: Uuid,
    /// Role name.
    #[serde(default)]
    pub name: String,
    /// Color as `#rrggbb`, when set.
    #[serde(default)]
    pub color: Option<String>,
    /// Hierarchy position; higher is more powerful.
    #[serde(default)]
    pub position: i64,
    /// Reported permission flags by key.
    #[serde(default)]
    pub perms: Option<BTreeMap<String, bool>>,
    /// Whether anyone can mention the role.
    #[serde(default)]
    pub mentionable: bool,
    /// Whether the member list shows the role separately.
    #[serde(default)]
    pub hoist: bool,
    /// Remaining original fields, including future additions.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}
impl RoleChange {
    /// Reported flag for one permission. None means the event omitted it.
    ///
    /// ```
    /// let role: rappin::RoleChange = serde_json::from_value(serde_json::json!({
    ///     "server_id": uuid::Uuid::nil(), "id": uuid::Uuid::nil()
    /// })).unwrap();
    /// assert_eq!(role.permission("administrator"), None);
    /// ```
    pub fn permission(&self, key: &str) -> Option<bool> {
        self.perms.as_ref()?.get(key).copied()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
/// A ban or unban, sent to bots with Ban Members.
///
/// ```
/// let ban: rappin::BanChange = serde_json::from_value(serde_json::json!({
///     "server_id": uuid::Uuid::nil(), "user_id": uuid::Uuid::nil()
/// })).unwrap();
/// assert!(ban.banned_by.is_none());
/// ```
pub struct BanChange {
    /// Server that banned or unbanned the user.
    pub server_id: Uuid,
    /// Banned or unbanned user.
    pub user_id: Uuid,
    /// Username, when reported.
    #[serde(default)]
    pub username: Option<String>,
    /// Who banned them, when reported.
    #[serde(default)]
    pub banned_by: Option<Uuid>,
    /// When they were banned.
    #[serde(default, with = "crate::timestamp::optional")]
    pub created_at: Option<Timestamp>,
    /// Remaining original fields, including future additions.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
#[non_exhaustive]
/// Member, role or ban notification that can change what someone may do.
/// Yapin is testing these events, so a server may not send them yet.
///
/// ```
/// let event: rappin::Event = serde_json::from_value(serde_json::json!({
///     "id":1,"type":"ban_add","data":{"server_id":uuid::Uuid::nil(),"user_id":uuid::Uuid::nil()}
/// })).unwrap();
/// let Some(rappin::AccessEvent::BanAdd(ban)) = event.parse_access().unwrap() else { panic!("ban") };
/// assert_eq!(ban.user_id, uuid::Uuid::nil());
/// ```
pub enum AccessEvent {
    /// Roles or server nickname changed.
    MemberUpdate(#[doc = "Member state after the change."] MemberUpdate),
    /// Role created, or restored from the trash.
    RoleCreate(#[doc = "Created role."] RoleChange),
    /// Role name, color, permissions, position or display changed.
    RoleUpdate(#[doc = "Role after the change."] RoleChange),
    /// Role deleted or moved to the trash.
    RoleDelete(#[doc = "Deleted role."] RoleChange),
    /// User banned.
    BanAdd(#[doc = "Ban details."] BanChange),
    /// User unbanned.
    BanRemove(#[doc = "Removed ban."] BanChange),
}
impl AccessEvent {
    /// Server the notification belongs to.
    ///
    /// ```
    /// fn server(event: &rappin::AccessEvent) -> uuid::Uuid { event.server_id() }
    /// ```
    pub fn server_id(&self) -> Uuid {
        match self {
            Self::MemberUpdate(member) => member.server_id,
            Self::RoleCreate(role) | Self::RoleUpdate(role) | Self::RoleDelete(role) => {
                role.server_id
            }
            Self::BanAdd(ban) | Self::BanRemove(ban) => ban.server_id,
        }
    }
    /// Original event name.
    ///
    /// ```
    /// fn log(event: &rappin::AccessEvent) { println!("{}", event.kind()); }
    /// ```
    pub fn kind(&self) -> &'static str {
        match self {
            Self::MemberUpdate(_) => "member_update",
            Self::RoleCreate(_) => "role_create",
            Self::RoleUpdate(_) => "role_update",
            Self::RoleDelete(_) => "role_delete",
            Self::BanAdd(_) => "ban_add",
            Self::BanRemove(_) => "ban_remove",
        }
    }
    /// Event payload as JSON, including fields this version has no name for. Timestamps use
    /// the SDK's canonical UTC form.
    ///
    /// ```
    /// fn raw(event: &rappin::AccessEvent) -> serde_json::Value { event.data() }
    /// ```
    pub fn data(&self) -> Value {
        match self {
            Self::MemberUpdate(member) => serde_json::to_value(member),
            Self::RoleCreate(role) | Self::RoleUpdate(role) | Self::RoleDelete(role) => {
                serde_json::to_value(role)
            }
            Self::BanAdd(ban) | Self::BanRemove(ban) => serde_json::to_value(ban),
        }
        .unwrap_or_default()
    }
}

impl Event {
    /// Decode a member, role or ban notification. Other events return None.
    ///
    /// ```
    /// let event: rappin::Event = serde_json::from_value(serde_json::json!({
    ///     "id":1,"type":"test","data":{}
    /// })).unwrap();
    /// assert!(event.parse_access().unwrap().is_none());
    /// ```
    pub fn parse_access(&self) -> Result<Option<AccessEvent>, serde_json::Error> {
        Ok(Some(match self.kind.as_str() {
            "member_update" => AccessEvent::MemberUpdate(MemberUpdate::deserialize(&self.data)?),
            "role_create" => AccessEvent::RoleCreate(RoleChange::deserialize(&self.data)?),
            "role_update" => AccessEvent::RoleUpdate(RoleChange::deserialize(&self.data)?),
            "role_delete" => AccessEvent::RoleDelete(RoleChange::deserialize(&self.data)?),
            "ban_add" => AccessEvent::BanAdd(BanChange::deserialize(&self.data)?),
            "ban_remove" => AccessEvent::BanRemove(BanChange::deserialize(&self.data)?),
            _ => return Ok(None),
        }))
    }
}
