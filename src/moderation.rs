//! Audit log queries and entries, invite codes and member search bounds.

use crate::{Error, Result, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
/// One server audit log entry.
///
/// ```
/// let entry: rappin::AuditEntry = serde_json::from_value(serde_json::json!({
///     "id": 81234, "action": "role_update", "created_at": "2026-11-01T18:30:00.000Z"
/// })).unwrap();
/// assert_eq!(entry.action, "role_update");
/// ```
pub struct AuditEntry {
    /// Entry ID; the last one on a page is the next page's `before`.
    pub id: u64,
    /// Person or bot who did it, when recorded.
    #[serde(default)]
    pub actor_id: Option<Uuid>,
    /// What was done, like `role_update` or `member_ban`.
    pub action: String,
    /// Kind of target, such as `role`, when recorded.
    #[serde(default)]
    pub target_kind: Option<String>,
    /// Target identifier as the platform reports it, when recorded.
    #[serde(default)]
    pub target_id: Option<String>,
    /// Target name at that time, when recorded.
    #[serde(default)]
    pub target_name: Option<String>,
    /// Action-specific details.
    #[serde(default)]
    pub extra: Option<Value>,
    /// When it happened.
    #[serde(with = "crate::timestamp")]
    pub created_at: Timestamp,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
/// Audit log page size and filters. The default reads the newest 50 entries.
///
/// ```
/// let query = rappin::AuditLogQuery::new().limit(100).action("role").before(81234);
/// assert_eq!(query.action.as_deref(), Some("role"));
/// ```
pub struct AuditLogQuery {
    /// Entries per page, 1 to 100.
    pub limit: Option<u32>,
    /// Only entries older than this ID.
    pub before: Option<u64>,
    /// Only actions starting with this text.
    pub action: Option<String>,
    /// Only what this person or bot did.
    pub user_id: Option<Uuid>,
}
impl AuditLogQuery {
    /// Start an unfiltered query.
    ///
    /// ```
    /// assert!(rappin::AuditLogQuery::new().limit.is_none());
    /// ```
    pub fn new() -> Self {
        Self::default()
    }
    /// Set the page size, 1 to 100.
    ///
    /// ```
    /// assert_eq!(rappin::AuditLogQuery::new().limit(10).limit, Some(10));
    /// ```
    pub fn limit(mut self, limit: u32) -> Self {
        self.limit = Some(limit);
        self
    }
    /// Continue after a previous page's last entry ID.
    ///
    /// ```
    /// assert_eq!(rappin::AuditLogQuery::new().before(42).before, Some(42));
    /// ```
    pub fn before(mut self, entry: u64) -> Self {
        self.before = Some(entry);
        self
    }
    /// Keep actions starting with this text, such as `role` or `member_ban`.
    ///
    /// ```
    /// assert_eq!(rappin::AuditLogQuery::new().action("role").action.as_deref(), Some("role"));
    /// ```
    pub fn action(mut self, action: impl Into<String>) -> Self {
        self.action = Some(action.into());
        self
    }
    /// Keep what one person or bot did.
    ///
    /// ```
    /// let user = uuid::Uuid::nil();
    /// assert_eq!(rappin::AuditLogQuery::new().user(user).user_id, Some(user));
    /// ```
    pub fn user(mut self, user: impl Into<crate::UserId>) -> Self {
        self.user_id = Some(Uuid::from(user.into()));
        self
    }
}

pub(crate) fn audit_log_path(server: Uuid, query: &AuditLogQuery) -> Result<String> {
    if query.limit.is_some_and(|limit| !(1..=100).contains(&limit)) {
        return Err(Error::validation("limit", "expected 1 to 100"));
    }
    if query.before == Some(0) {
        return Err(Error::validation("before", "expected an entry ID"));
    }
    if query
        .action
        .as_ref()
        .is_some_and(|action| action.is_empty() || action.chars().count() > 40)
    {
        return Err(Error::validation("action", "expected 1 to 40 characters"));
    }
    let mut params = url::form_urlencoded::Serializer::new(String::new());
    if let Some(limit) = query.limit {
        params.append_pair("limit", &limit.to_string());
    }
    if let Some(before) = query.before {
        params.append_pair("before", &before.to_string());
    }
    if let Some(action) = &query.action {
        params.append_pair("action", action);
    }
    if let Some(user) = query.user_id {
        params.append_pair("user_id", &user.to_string());
    }
    let params = params.finish();
    Ok(if params.is_empty() {
        format!("/servers/{server}/audit-log")
    } else {
        format!("/servers/{server}/audit-log?{params}")
    })
}

pub(crate) fn member_query_path(server: Uuid, query: &str, limit: Option<u32>) -> Result<String> {
    if !(1..=32).contains(&query.chars().count()) {
        return Err(Error::validation("query", "expected 1 to 32 characters"));
    }
    if limit.is_some_and(|limit| !(1..=100).contains(&limit)) {
        return Err(Error::validation("limit", "expected 1 to 100"));
    }
    let mut params = url::form_urlencoded::Serializer::new(String::new());
    params.append_pair("query", query);
    // The endpoint defaults to a listing page size above the search maximum.
    params.append_pair("limit", &limit.unwrap_or(100).to_string());
    Ok(format!("/servers/{server}/members?{}", params.finish()))
}

pub(crate) fn invite_path(server: Uuid, code: &str) -> Result<String> {
    // "." and ".." survive encoding and would change the request path.
    if code.is_empty() || code.len() > 128 || matches!(code, "." | "..") {
        return Err(Error::validation("code", "expected an invite code"));
    }
    let code = url::form_urlencoded::byte_serialize(code.as_bytes())
        .collect::<String>()
        .replace('+', "%20");
    Ok(format!("/servers/{server}/invites/{code}"))
}
