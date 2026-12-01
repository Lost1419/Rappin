use rappin::{capabilities::capability, *};
use reqwest::Method;
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicUsize, Ordering},
    Arc, Mutex,
};
use uuid::Uuid;

mod support;

fn message(id: u64, data: Value) -> Event {
    let mut event = json!({"id":id,"type":"message","data":{
        "id":Uuid::from_u128(id as u128 + 100),"channel_id":Uuid::from_u128(1),
        "server_id":Uuid::from_u128(3),"author_id":Uuid::from_u128(4),"author_bot":false
    }});
    for (key, value) in data.as_object().unwrap() {
        event["data"][key] = value.clone();
    }
    serde_json::from_value(event).unwrap()
}

#[derive(Clone, Default)]
struct Seen {
    denied: Arc<Mutex<Vec<Option<String>>>>,
    access: Arc<Mutex<Vec<AccessEvent>>>,
    unknown: Arc<Mutex<Vec<(String, Value)>>>,
    invoke: bool,
    outcomes: Arc<Mutex<Vec<InvocationStatus>>>,
    prepared: Arc<AtomicUsize>,
}
#[async_trait::async_trait]
impl EventHandler for Seen {
    async fn on_message(&self, ctx: &MessageContext) -> Result<MessageDisposition> {
        self.denied
            .lock()
            .unwrap()
            .push(ctx.event.command_denied.clone());
        if self.invoke {
            let bot = ctx.bot.as_ref().unwrap();
            for name in ["ban", "banish", "other"] {
                if bot.prepare_invocation(ctx, name, "").await.is_ok() {
                    self.prepared.fetch_add(1, Ordering::SeqCst);
                }
                let outcome = bot.invoke_command(ctx, name, "").await;
                self.outcomes.lock().unwrap().push(outcome.status);
            }
        }
        Ok(MessageDisposition::Continue)
    }
    async fn on_access_event(&self, _: &Client, event: &AccessEvent) -> Result<()> {
        self.access.lock().unwrap().push(event.clone());
        Ok(())
    }
    async fn on_unknown_event(&self, _: &Client, kind: &str, data: &Value) -> Result<()> {
        self.unknown
            .lock()
            .unwrap()
            .push((kind.into(), data.clone()));
        Ok(())
    }
}

async fn bot(seen: Seen, runs: Arc<AtomicUsize>) -> Bot {
    let ban = runs.clone();
    let bot = Bot::builder("fixture")
        .base_url("http://127.0.0.1:1")
        .sync_commands(false)
        .log(false)
        .mention_prefix(true)
        .event_handler(seen)
        .command_spec(
            CommandSpec::<()>::new("ban", "Ban").alias("banish"),
            move |_, ()| {
                let runs = ban.clone();
                async move {
                    runs.fetch_add(1, Ordering::SeqCst);
                    Ok(())
                }
            },
        )
        .command("other", "Other", move |_| {
            let runs = runs.clone();
            async move {
                runs.fetch_add(100, Ordering::SeqCst);
                Ok(())
            }
        })
        .build()
        .unwrap();
    bot.cache()
        .set_me(serde_json::from_value(support::profile()).unwrap())
        .await;
    bot
}

#[tokio::test]
async fn platform_denied_messages_run_no_command_but_reach_listeners() {
    let seen = Seen::default();
    let runs = Arc::new(AtomicUsize::new(0));
    let bot = bot(seen.clone(), runs.clone()).await;
    let mention = format!("<@{}> ban", support::profile()["id"].as_str().unwrap());
    for (id, content) in ["/ban @sam", "!ban", "/banish", "/other", &mention]
        .into_iter()
        .enumerate()
    {
        bot.process_event(message(
            id as u64 + 1,
            json!({"content":content,"command_denied":"ban"}),
        ))
        .await
        .unwrap();
    }
    // An inconsistent delivery that still names the command stays refused.
    bot.process_event(message(
        20,
        json!({"content":"/ban","command":"ban","command_denied":"ban"}),
    ))
    .await
    .unwrap();
    assert_eq!(runs.load(Ordering::SeqCst), 0);
    assert_eq!(seen.denied.lock().unwrap().len(), 6);
    assert!(seen
        .denied
        .lock()
        .unwrap()
        .iter()
        .all(|denied| denied.as_deref() == Some("ban")));
    // Without a denial the same text still dispatches.
    for (id, content) in [(30, "/ban"), (31, mention.as_str())] {
        bot.process_event(message(id, json!({"content":content})))
            .await
            .unwrap();
    }
    assert_eq!(runs.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn malformed_denial_fails_closed() {
    let runs = Arc::new(AtomicUsize::new(0));
    let bot = bot(Seen::default(), runs.clone()).await;
    bot.process_event(message(1, json!({"content":"/ban","command_denied":true})))
        .await
        .unwrap();
    assert_eq!(runs.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn explicit_invocation_refuses_the_denied_command_and_its_aliases() {
    let seen = Seen {
        invoke: true,
        ..Default::default()
    };
    let runs = Arc::new(AtomicUsize::new(0));
    let bot = bot(seen.clone(), runs.clone()).await;
    bot.process_event(message(1, json!({"content":"/ban","command_denied":"ban"})))
        .await
        .unwrap();
    assert_eq!(
        *seen.outcomes.lock().unwrap(),
        [
            InvocationStatus::Denied,
            InvocationStatus::Denied,
            InvocationStatus::Completed
        ]
    );
    assert_eq!(seen.prepared.load(Ordering::SeqCst), 1);
    assert_eq!(runs.load(Ordering::SeqCst), 100);
}

#[test]
fn denial_is_absent_from_ordinary_serialized_messages() {
    let event: MessageEvent = serde_json::from_value(message(1, json!({})).data).unwrap();
    assert!(serde_json::to_value(event)
        .unwrap()
        .get("command_denied")
        .is_none());
}

fn access(kind: &str) -> Value {
    let (server, user, role) = (Uuid::from_u128(3), Uuid::from_u128(4), Uuid::from_u128(5));
    match kind {
        "member_update" => json!({"object":"member","server_id":server,"user_id":user,
            "username":"sam","nickname":null,"roles":[role],"channel_id":null}),
        "ban_add" | "ban_remove" => json!({"object":"ban","server_id":server,"user_id":user,
            "username":"sam","banned_by":null,"created_at":"2026-11-01T18:30:00Z","channel_id":null}),
        _ => json!({"object":"role","id":role,"server_id":server,"name":"Mods","color":null,
            "position":3,"perms":{"kick_members":true},"mentionable":false,"hoist":false,
            "channel_id":null,"future":{"kept":1}}),
    }
}
const KINDS: [&str; 6] = [
    "member_update",
    "role_create",
    "role_update",
    "role_delete",
    "ban_add",
    "ban_remove",
];

#[tokio::test]
async fn access_events_decode_losslessly_and_reach_handlers() {
    let seen = Seen::default();
    let bot = bot(seen.clone(), Default::default()).await;
    for (id, kind) in KINDS.into_iter().enumerate() {
        let event: Event =
            serde_json::from_value(json!({"id":id+1,"type":kind,"data":access(kind)})).unwrap();
        let Ok(EventData::Access(typed)) = event.parse_data() else {
            panic!("{kind}")
        };
        assert_eq!(typed.kind(), kind);
        assert_eq!(typed.server_id(), Uuid::from_u128(3));
        assert_eq!(typed.data(), access(kind));
        let wire = serde_json::to_value(&typed).unwrap();
        assert_eq!(wire["type"], kind);
        assert_eq!(serde_json::from_value::<AccessEvent>(wire).unwrap(), typed);
        bot.process_event(event).await.unwrap();
    }
    assert_eq!(
        seen.access
            .lock()
            .unwrap()
            .iter()
            .map(AccessEvent::kind)
            .collect::<Vec<_>>(),
        KINDS
    );
    assert!(seen.unknown.lock().unwrap().is_empty());
    // Testing-stage payloads that don't decode stay observable and don't stop intake.
    let data = json!({"server_id":Uuid::from_u128(3),"user_id":"not-an-id"});
    bot.process_event(
        serde_json::from_value(json!({"id":9,"type":"ban_add","data":data})).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(
        *seen.unknown.lock().unwrap(),
        [("ban_add".to_string(), data)]
    );
}

#[tokio::test]
async fn handlers_without_access_support_still_receive_the_raw_event() {
    struct Legacy(Arc<Mutex<Vec<(String, Value)>>>);
    #[async_trait::async_trait]
    impl EventHandler for Legacy {
        async fn on_unknown_event(&self, _: &Client, kind: &str, data: &Value) -> Result<()> {
            self.0.lock().unwrap().push((kind.into(), data.clone()));
            Ok(())
        }
    }
    let events = Arc::new(Mutex::new(vec![]));
    let bot = Bot::builder("fixture")
        .base_url("http://127.0.0.1:1")
        .sync_commands(false)
        .log(false)
        .event_handler(Legacy(events.clone()))
        .build()
        .unwrap();
    bot.cache()
        .set_me(serde_json::from_value(support::profile()).unwrap())
        .await;
    bot.process_event(
        serde_json::from_value(json!({"id":1,"type":"role_update","data":access("role_update")}))
            .unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(
        *events.lock().unwrap(),
        [("role_update".to_string(), access("role_update"))]
    );
}

#[tokio::test]
async fn access_events_drop_cached_members_and_roles() {
    let server_id = Uuid::from_u128(3);
    let user = Uuid::from_u128(4);
    let member = support::response(
        200,
        json!({"member":{"id":user,"username":"sam","roles":[]}}),
    );
    // One read per phase: initial, after a member event, a role event, and a malformed event.
    let (url, mut requests, http) = support::mock(vec![member; 4]).await;
    let bot = Bot::builder("fixture")
        .base_url(url)
        .sync_commands(false)
        .log(false)
        .lookup_cache(CachePolicy::new(4, std::time::Duration::from_secs(60)))
        .build()
        .unwrap();
    bot.cache()
        .set_me(serde_json::from_value(support::profile()).unwrap())
        .await;
    for (id, event) in [
        None,
        Some(("member_update", access("member_update"))),
        Some(("role_update", access("role_update"))),
        Some(("ban_add", json!({"server_id":server_id,"user_id":7}))),
    ]
    .into_iter()
    .enumerate()
    {
        if let Some((kind, data)) = event {
            bot.process_event(
                serde_json::from_value(json!({"id":id,"type":kind,"data":data})).unwrap(),
            )
            .await
            .unwrap();
        }
        for _ in 0..2 {
            bot.client()
                .fetch_member(server_id, user, Freshness::PreferCache)
                .await
                .unwrap();
        }
    }
    http.await.unwrap();
    let mut reads = 0;
    while requests.try_recv().is_ok() {
        reads += 1;
    }
    assert_eq!(reads, 4);
}

#[tokio::test]
async fn new_routes_encode_input_and_decode_receipts() {
    let server_id = Uuid::from_u128(3);
    let channel = Uuid::from_u128(1);
    let user = Uuid::from_u128(4);
    let (url, mut requests, http) = support::mock(vec![
        support::response(200, json!({"ok":true})),
        support::response(
            200,
            json!({"members":[{"id":user,"username":"sam","roles":[]}]}),
        ),
        support::response(
            201,
            json!({"invite":{"code":"gamenight","url":"https://www.yapin.gg/invite/gamenight",
            "uses":0,"max_uses":0,"vanity":false,"expires_at":null}}),
        ),
        support::response(200, json!({"ok":true})),
        support::response(
            200,
            json!({"entries":[{"object":"audit_entry","id":81234,"actor_id":null,
            "action":"role_update","target_kind":"role","target_id":"x","target_name":"Mods",
            "extra":{"a":1},"created_at":"2026-11-01T18:30:00.000Z"}]}),
        ),
    ])
    .await;
    let client = Client::builder("fixture").base_url(url).build();
    client.start_typing(channel).await.unwrap();
    let members = client
        .find_members(server_id, "sam & co", None)
        .await
        .unwrap();
    assert_eq!(members[0].user.id, user);
    assert_eq!(
        client.create_invite(server_id).await.unwrap().code,
        "gamenight"
    );
    client.delete_invite(server_id, "a/b ?").await.unwrap();
    let query = AuditLogQuery::new()
        .limit(100)
        .before(90000)
        .action("role")
        .user(user);
    let entries = client.get_audit_log(server_id, &query).await.unwrap();
    assert_eq!(entries[0].id, 81234);
    assert!(entries[0].actor_id.is_none());
    for head in [
        format!("POST /channels/{channel}/typing"),
        format!("GET /servers/{server_id}/members?query=sam+%26+co&limit=100"),
        format!("POST /servers/{server_id}/invites"),
        format!("DELETE /servers/{server_id}/invites/a%2Fb%20%3F"),
        format!(
            "GET /servers/{server_id}/audit-log?limit=100&before=90000&action=role&user_id={user}"
        ),
    ] {
        let request = requests.recv().await.unwrap();
        assert!(request.starts_with(&format!("{head} ")), "{request}");
    }
    http.await.unwrap();
}

#[tokio::test]
async fn invalid_input_fails_before_io() {
    let client = Client::builder("fixture")
        .base_url("http://127.0.0.1:1")
        .build();
    let id = Uuid::nil();
    let validation = |error: Error| assert!(matches!(error, Error::Validation { .. }), "{error}");
    for code in ["", ".", ".."] {
        validation(client.delete_invite(id, code).await.unwrap_err());
    }
    for (query, limit) in [
        ("", None),
        (&*"x".repeat(33), None),
        ("sam", Some(0)),
        ("sam", Some(101)),
    ] {
        validation(client.find_members(id, query, limit).await.unwrap_err());
    }
    for query in [
        AuditLogQuery::new().limit(0),
        AuditLogQuery::new().limit(101),
        AuditLogQuery::new().before(0),
        AuditLogQuery::new().action("x".repeat(41)),
    ] {
        validation(client.get_audit_log(id, &query).await.unwrap_err());
    }
    for key in ["", "Ban Members"] {
        let command =
            PublishedCommand::from(Command::new("ban", "")).permission(Permission::new(key));
        validation(
            client
                .publish_command_set(&[command], None)
                .await
                .unwrap_err(),
        );
    }
    assert!(Bot::builder("fixture")
        .command_spec(
            CommandSpec::<()>::new("mod ban", "").platform_permission(Permission::ban_members()),
            |_, ()| async { Ok(()) },
        )
        .build()
        .is_err());
}

#[tokio::test]
async fn publication_keeps_permissions_and_omits_unset_ones() {
    let reply = json!({"commands":[
        {"name":"ban","description":"Ban","permission":"ban_members"},
        {"name":"ping","description":"Ping","permission":null}
    ]});
    let (url, mut requests, http) = support::mock(vec![
        support::response(200, reply.clone()),
        support::response(200, reply.clone()),
        support::response(200, reply),
    ])
    .await;
    let bot = Bot::builder("fixture")
        .base_url(url)
        .command_spec(
            CommandSpec::<()>::new("ban", "Ban")
                .alias("banish")
                .platform_permission(Permission::ban_members()),
            |_, ()| async { Ok(()) },
        )
        .command("ping", "Ping", |_| async { Ok(()) })
        .build()
        .unwrap();
    bot.handle().sync_commands().await.unwrap();
    let request = requests.recv().await.unwrap();
    let body: Value = serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(
        body,
        json!({"interactions":true,"commands":[
            {"name":"ban","description":"Ban","permission":"ban_members"},
            {"name":"ping","description":"Ping"}
        ]})
    );
    // Reading and republishing the typed list keeps the restriction.
    let published = bot.client().get_published_commands().await.unwrap();
    bot.client()
        .publish_command_set(&published, None)
        .await
        .unwrap();
    requests.recv().await.unwrap();
    let request = requests.recv().await.unwrap();
    let body: Value = serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(body["commands"][0]["permission"], "ban_members");
    assert!(body.get("interactions").is_none());
    http.await.unwrap();
}

#[test]
fn capabilities_are_test_only_scoped_and_validated() {
    let id = Uuid::nil();
    let route = |name: &str, args: Value| {
        capability(name)
            .unwrap()
            .validate(&args)
            .unwrap()
            .api_request()
            .unwrap()
    };
    for name in [
        "start_typing",
        "find_members",
        "create_invite",
        "delete_invite",
        "get_audit_log",
    ] {
        assert!(capability(name).unwrap().availability.test_servers_only);
    }
    let typing = route("start_typing", json!({"channel":id}));
    assert_eq!(typing.method, Method::POST);
    assert_eq!(typing.path, format!("/channels/{id}/typing"));
    assert!(typing.body.is_none());
    assert_eq!(
        route("find_members", json!({"id":id,"query":"sam","limit":5})).path,
        format!("/servers/{id}/members?query=sam&limit=5")
    );
    assert_eq!(
        route("delete_invite", json!({"id":id,"code":"a/b"})).path,
        format!("/servers/{id}/invites/a%2Fb")
    );
    assert_eq!(
        route("get_audit_log", json!({"id":id,"action":"role","user":id})).path,
        format!("/servers/{id}/audit-log?action=role&user_id={id}")
    );
    for (name, args) in [
        ("delete_invite", json!({"id":id,"code":".."})),
        ("find_members", json!({"id":id,"query":""})),
        ("get_audit_log", json!({"id":id,"limit":101})),
    ] {
        assert!(capability(name).unwrap().validate(&args).is_err(), "{name}");
    }
    let publish = |permission: Value| {
        capability("publish_slash_commands").unwrap().validate(
            &json!({"body":{"commands":[{"name":"ban","description":"Ban","permission":permission}]}}),
        )
    };
    let request = publish(json!("host_giveaways"))
        .unwrap()
        .api_request()
        .unwrap();
    assert_eq!(
        request.body.unwrap()["commands"][0]["permission"],
        "host_giveaways"
    );
    assert!(publish(Value::Null).is_ok());
    assert!(publish(json!("everything")).is_err());
}
