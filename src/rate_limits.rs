//! Shared retry deadlines. Requests are never serialized unless a server-advised wait applies.
use reqwest::Method;
use sha2::{Digest, Sha256};
use std::{collections::HashMap, time::Duration};
use tokio::{sync::Mutex, time::Instant};

#[derive(Default)]
pub(crate) struct RateLimits {
    state: Mutex<State>,
}
#[derive(Default)]
struct State {
    routes: HashMap<[u8; 32], Instant>,
    global: Option<Instant>,
}
// Only literal API templates enter diagnostics. Even IDs equal to route keywords stay hidden.
const ROUTES: &[&str] = &[
    "/categories/:id/overrides",
    "/categories/:id/overrides/:id",
    "/channels/:id/messages/:id/emojis",
    "/channels/:id/overrides",
    "/channels/:id/overrides/:id",
    "/resolve/:id",
    "/servers/:id/members/:id/permissions",
    "/version",
    "/changelog",
    "/webhooks",
    "/webhooks/:id",
    "/channels/:id/webhooks",
    "/servers/:id/emojis",
    "/servers/:id/emojis/:id",
    "/servers/:id/counts",
    "/servers/:id/invites",
    "/servers/:id/invites/:id",
    "/servers/:id/audit-log",
    "/channels/:id/typing",
    "/servers/:id/events",
    "/servers/:id/roles/everyone",
    "/servers/:id/roles/:id",
    "/channels/:id/permissions",
    "/channels/:id/permissions/:id",
    "/servers/:id/categories/:id/permissions/:id",
    "/me",
    "/me/avatar",
    "/me/banner",
    "/me/status",
    "/events",
    "/commands",
    "/servers",
    "/servers/:id",
    "/servers/:id/channels",
    "/channels",
    "/servers/:id/categories",
    "/servers/:id/categories/:id",
    "/servers/:id/roles",
    "/servers/:id/members",
    "/servers/:id/members/:id",
    "/servers/:id/members/:id/roles/:id",
    "/servers/:id/kick",
    "/servers/:id/bans",
    "/servers/:id/bans/:id",
    "/servers/:id/timeouts",
    "/servers/:id/voice",
    "/servers/:id/voice/move",
    "/servers/:id/voice/disconnect",
    "/servers/:id/voice/join",
    "/servers/:id/voice/leave",
    "/channels/:id",
    "/channels/:id/messages",
    "/channels/:id/threads",
    "/threads/:id",
    "/channels/:id/messages/bulk-delete",
    "/channels/:id/messages/:id",
    "/channels/:id/messages/:id/pin",
    "/channels/:id/messages/:id/reactions",
    "/channels/:id/messages/:id/reactions/:id",
    "/interactions/:id/:id/callback",
    "/users/:id",
    "/users/:id/dm",
];
fn matching_route(path: &str) -> &'static str {
    let path = path.split('?').next().unwrap_or(path);
    // The longest supported route has six segments. Longer unknown paths need
    // only the redacted fallback, not a heap allocation proportional to input.
    let mut parts = [""; 6];
    let mut count = 0;
    for (index, part) in path.trim_matches('/').split('/').enumerate() {
        let Some(slot) = parts.get_mut(index) else {
            return "/:unknown";
        };
        *slot = part;
        count = index + 1;
    }
    ROUTES
        .iter()
        .find(|template| {
            let mut shape = template.trim_matches('/').split('/');
            for part in &parts[..count] {
                match shape.next() {
                    Some(":id") => (),
                    Some(literal) if literal == *part => (),
                    _ => return false,
                }
            }
            shape.next().is_none()
        })
        .unwrap_or(&"/:unknown")
}
pub(crate) fn route_template(path: &str) -> String {
    matching_route(path).to_owned()
}
pub(crate) fn key(method: &Method, path: &str) -> [u8; 32] {
    let clean = path.split('?').next().unwrap_or(path);
    let mut parts = clean.trim_matches('/').split('/');
    let resource = parts.next();
    let major = parts.next();
    let mut hash = Sha256::new();
    hash.update(method.as_str().as_bytes());
    hash.update(matching_route(clean).as_bytes());
    // Major server/channel scope. Interaction paths are hashed in full, never retained in diagnostics.
    if resource == Some("interactions") {
        hash.update(clean.as_bytes());
    } else if let Some(major) = major {
        hash.update(major.as_bytes());
    }
    hash.finalize().into()
}
pub(crate) fn message_send(method: &Method, path: &str) -> bool {
    if method != Method::POST {
        return false;
    }
    let mut parts = path
        .split('?')
        .next()
        .unwrap_or(path)
        .trim_matches('/')
        .split('/');
    matches!(
        (parts.next(), parts.next(), parts.next(), parts.next()),
        (Some("channels"), Some(_), Some("messages"), None)
            | (Some("webhooks"), Some(_), None, None)
    )
}
pub(crate) fn retry_after(value: &str) -> Option<Duration> {
    if let Ok(seconds) = value.parse::<f64>() {
        return Duration::try_from_secs_f64(seconds).ok();
    }
    let date = jiff::fmt::rfc2822::DateTimeParser::new()
        .parse_timestamp(value)
        .ok()?;
    Some(Duration::try_from(date - jiff::Timestamp::now()).unwrap_or_default())
}
impl RateLimits {
    pub(crate) async fn wait(&self, key: [u8; 32], message: bool) -> Duration {
        let started = Instant::now();
        loop {
            let deadline = {
                let mut state = self.state.lock().await;
                let now = Instant::now();
                state.routes.retain(|_, until| *until > now);
                let route = state.routes.get(&key).copied();
                let global = if message {
                    state.global.filter(|until| *until > now)
                } else {
                    None
                };
                route.into_iter().chain(global).max()
            };
            match deadline {
                Some(until) => tokio::time::sleep_until(until).await,
                None => return started.elapsed(),
            }
        }
    }
    pub(crate) async fn remaining(&self, key: [u8; 32], message: bool) -> Duration {
        let state = self.state.lock().await;
        let now = Instant::now();
        state
            .routes
            .get(&key)
            .copied()
            .into_iter()
            .chain(if message { state.global } else { None })
            .max()
            .map(|t| t.saturating_duration_since(now))
            .unwrap_or_default()
    }
    pub(crate) async fn delay(&self, key: [u8; 32], duration: Duration, global: bool) {
        let now = Instant::now();
        let until = now + duration;
        let mut state = self.state.lock().await;
        state.routes.retain(|_, until| *until > now);
        if state.routes.len() < 1024 || state.routes.contains_key(&key) {
            let current = state.routes.entry(key).or_insert(until);
            *current = (*current).max(until);
        }
        if global {
            state.global = Some(state.global.map_or(until, |current| current.max(until)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_openapi_operation_has_its_exact_redacted_route() {
        let specification: serde_json::Value =
            serde_json::from_str(include_str!("../docs/openapi.json")).unwrap();
        let paths = specification["paths"].as_object().unwrap();
        for (path, operations) in paths {
            let segments = path.trim_start_matches('/').split('/');
            let mut expected = String::new();
            let mut example = String::new();
            for segment in segments {
                expected.push('/');
                example.push('/');
                if segment.starts_with('{') && segment.ends_with('}') {
                    expected.push_str(":id");
                    example.push_str("private-id");
                } else {
                    expected.push_str(segment);
                    example.push_str(segment);
                }
            }
            for method in operations.as_object().unwrap().keys() {
                if matches!(
                    method.as_str(),
                    "get" | "post" | "put" | "patch" | "delete" | "head" | "options" | "trace"
                ) {
                    assert_eq!(matching_route(&example), expected, "{method} {path}");
                }
            }
        }
    }

    #[test]
    fn route_classification_preserves_bucket_scope_and_redaction() {
        for template in ROUTES {
            assert_eq!(route_template(template), *template);
        }
        assert_eq!(
            route_template("/servers/one/roles/everyone"),
            "/servers/:id/roles/everyone"
        );
        assert_eq!(route_template("/a/b/c/d/e/f/g/h?secret=value"), "/:unknown");
        assert_eq!(
            key(&Method::GET, "/channels/one/messages/a"),
            key(&Method::GET, "/channels/one/messages/b?limit=5")
        );
        assert_ne!(
            key(&Method::GET, "/channels/one/messages/a"),
            key(&Method::GET, "/channels/two/messages/a")
        );
        assert_ne!(
            key(&Method::GET, "/channels/one/messages/a"),
            key(&Method::POST, "/channels/one/messages/a")
        );
        assert_ne!(
            key(&Method::POST, "/interactions/one/secret-a/callback"),
            key(&Method::POST, "/interactions/one/secret-b/callback")
        );
        for path in ["/channels/one/messages?limit=1", "/webhooks/one"] {
            assert!(message_send(&Method::POST, path));
            assert!(!message_send(&Method::GET, path));
        }
        for path in [
            "/webhooks",
            "/channels/one/messages/two",
            "/channels/one/webhooks",
        ] {
            assert!(!message_send(&Method::POST, path));
        }
    }
    #[tokio::test]
    async fn scoped_waits_and_global_message_waits_do_not_block_callbacks() {
        let limits = RateLimits::default();
        let first = key(&Method::POST, "/channels/one/messages");
        let second = key(&Method::POST, "/channels/two/messages");
        limits.delay(first, Duration::from_millis(40), false).await;
        tokio::time::timeout(Duration::from_millis(20), limits.wait(second, true))
            .await
            .unwrap();
        assert!(
            tokio::time::timeout(Duration::from_millis(10), limits.wait(first, true))
                .await
                .is_err()
        );
        limits.delay(first, Duration::from_millis(40), true).await;
        assert!(
            tokio::time::timeout(Duration::from_millis(10), limits.wait(second, true))
                .await
                .is_err()
        );
        limits.wait(second, false).await; // Non-message endpoints bypass the global message gate.
        assert!(!message_send(
            &Method::POST,
            "/interactions/id/token/callback"
        ));
        limits.wait(first, true).await;
    }
    #[test]
    fn retry_headers_and_route_templates_do_not_expose_secrets() {
        assert_eq!(retry_after("0.25"), Some(Duration::from_millis(250)));
        for bad in ["NaN", "inf", "-1", "invalid"] {
            assert!(retry_after(bad).is_none());
        }
        let date = jiff::fmt::rfc2822::DateTimePrinter::new()
            .timestamp_to_rfc9110_string(&(jiff::Timestamp::now() + Duration::from_secs(30)))
            .unwrap();
        let duration = retry_after(&date).unwrap();
        assert!(duration.as_secs() >= 28 && duration.as_secs() <= 30);
        assert_eq!(
            route_template("/interactions/me/channels/callback"),
            "/interactions/:id/:id/callback"
        );
        assert_eq!(route_template("/secret/arbitrary/path"), "/:unknown");
        assert_eq!(
            route_template("/interactions/123/secret/callback?token=secret"),
            "/interactions/:id/:id/callback"
        );
    }
}
