use super::*;
#[derive(Debug, Clone, serde::Serialize)]
/// Offline metadata shared by the Rust library, CLI and MCP surfaces.
///
/// # Example
///
/// ```rust
/// use rappin::capabilities::{CapabilityDomain, CapabilityFilter, filtered_catalogue};
/// let filter = CapabilityFilter {
///     domains: vec![CapabilityDomain::Messages], write: Some(false), library_only: true,
///     ..Default::default()
/// };
/// for operation in filtered_catalogue(&filter) {
///     assert!(!operation.write);
///     println!("{}: {}", operation.name, operation.description);
///     // Discovery metadata is not authorization to execute.
/// }
/// ```
pub struct Capability {
    /// Stable operation identifier shared by library validation and tool discovery.
    pub name: &'static str,
    /// Human-readable operation behavior.
    pub description: &'static str,
    /// CLI command path corresponding to this operation.
    pub cli: &'static [&'static str],
    /// Ordered argument schemas and required flags.
    pub arguments: Vec<OperationArgument>,
    /// Whether execution can mutate remote state.
    pub write: bool,
    /// Whether discovery marks the operation as potentially destructive.
    pub destructive: bool,
    /// Whether the operation returns a bounded collection.
    pub collection: bool,
    /// Resource/server binding that execution must establish.
    pub scope: OperationScope,
    /// Separate requester and bot requirements.
    pub permissions: PermissionRequirements,
    /// Execution surface and rollout restrictions.
    pub availability: Availability,
    /// Family used for inventory filtering.
    pub domain: CapabilityDomain,
}
impl Capability {
    fn from_entry(mut entry: Entry) -> Self {
        let (scope, permissions, availability, domain) = metadata(entry.name);
        if let Some(field) = entry.fields.iter_mut().find(|f| f.name == "body")
            && let Some(schema) = schema::body_schema(entry.name)
        {
            field.schema = schema;
        }
        Self {
            name: entry.name,
            description: entry.description,
            cli: entry.cli,
            arguments: entry.fields,
            write: entry.write,
            destructive: entry.destructive,
            collection: entry.collection,
            scope,
            permissions,
            availability,
            domain,
        }
    }
}
#[derive(Debug, Clone, serde::Serialize)]
/// Offline metadata shared by the Rust library, CLI and MCP surfaces.
///
/// # Example
///
/// ```rust
/// use rappin::capabilities::{CapabilityDomain, CapabilityFilter, filtered_catalogue};
/// let filter = CapabilityFilter {
///     domains: vec![CapabilityDomain::Messages], write: Some(false), library_only: true,
///     ..Default::default()
/// };
/// for operation in filtered_catalogue(&filter) {
///     assert!(!operation.write);
///     println!("{}: {}", operation.name, operation.description);
///     // Discovery metadata is not authorization to execute.
/// }
/// ```
pub struct OperationArgument {
    /// Canonical JSON argument key.
    pub name: &'static str,
    /// CLI flag name, if this argument is supplied as a flag.
    pub flag: Option<&'static str>,
    /// Supported JSON Schema for this argument.
    pub schema: Value,
    /// Whether the input object must contain this argument.
    pub required: bool,
}
struct Entry {
    name: &'static str,
    description: &'static str,
    cli: &'static [&'static str],
    fields: Vec<OperationArgument>,
    write: bool,
    destructive: bool,
    collection: bool,
}
fn field(
    name: &'static str,
    flag: Option<&'static str>,
    schema: Value,
    required: bool,
) -> OperationArgument {
    OperationArgument {
        name,
        flag,
        schema,
        required,
    }
}
fn id(name: &'static str, flag: Option<&'static str>, required: bool) -> OperationArgument {
    field(
        name,
        flag,
        json!({"type":"string","format":"uuid"}),
        required,
    )
}
fn text(name: &'static str, flag: Option<&'static str>, required: bool) -> OperationArgument {
    field(name, flag, json!({"type":"string"}), required)
}
fn number(name: &'static str, flag: &'static str, min: u64, max: u64) -> OperationArgument {
    field(
        name,
        Some(flag),
        json!({"type":"integer","minimum":min,"maximum":max}),
        false,
    )
}
fn body() -> OperationArgument {
    field(
        "body",
        Some("--body-file"),
        json!({"type":"object","description":"Inline JSON payload, not a file path"}),
        true,
    )
}
pub(super) fn entries() -> &'static [Capability] {
    static CATALOG: std::sync::LazyLock<Vec<Capability>> = std::sync::LazyLock::new(build_catalog);
    &CATALOG
}
fn build_catalog() -> Vec<Capability> {
    let mut entries=vec![
        Entry{name:"list_servers",description:"List servers visible to the bot",cli:&["servers","list"],fields:vec![],write:false,destructive:false,collection:true},
        Entry{name:"get_server",description:"Inspect one server by ID",cli:&["servers","get"],fields:vec![id("id",None,true)],write:false,destructive:false,collection:false},
        Entry{name:"list_channels",description:"List visible channels, optionally within a server",cli:&["channels","list"],fields:vec![id("server",Some("--server"),false)],write:false,destructive:false,collection:true},
        Entry{name:"resolve_channel",description:"Resolve a channel name; ambiguity is an error",cli:&["channels","resolve"],fields:vec![text("name",None,true),id("server",Some("--server"),false)],write:false,destructive:false,collection:false},
        Entry{name:"get_channel",description:"Inspect a channel by ID",cli:&["channels","get"],fields:vec![id("id",None,true)],write:false,destructive:false,collection:false},
        Entry{name:"list_members",description:"Read bounded member pages; cursor is a user UUID",cli:&["members","list"],fields:vec![id("server",None,true),number("limit","--limit",1,500),id("after",Some("--after"),false),number("max_pages","--max-pages",1,100)],write:false,destructive:false,collection:true},
        Entry{name:"resolve_member",description:"Resolve a member name within bounded pages",cli:&["members","resolve"],fields:vec![id("server",None,true),text("name",None,true),number("max_pages","--max-pages",1,100)],write:false,destructive:false,collection:false},
        Entry{name:"get_member",description:"Fetch current membership and roles",cli:&["members","get"],fields:vec![id("server",None,true),id("user",None,true)],write:false,destructive:false,collection:false},
        Entry{name:"read_messages",description:"Read bounded history; cursors are RFC3339 timestamps",cli:&["messages","list"],fields:vec![id("channel",None,true),number("limit","--limit",1,100),field("before",Some("--before"),json!({"type":"string","format":"date-time"}),false),field("after",Some("--after"),json!({"type":"string","format":"date-time"}),false),number("max_pages","--max-pages",1,100)],write:false,destructive:false,collection:true},
        Entry{name:"get_message_emojis",description:"Read custom emojis found in one scoped message",cli:&["platform","get_message_emojis"],fields:vec![id("channel",None,true),id("message",None,true)],write:false,destructive:false,collection:true},
        Entry{name:"get_message",description:"Read one message and its author context",cli:&["messages","get"],fields:vec![id("channel",None,true),id("message",None,true)],write:false,destructive:false,collection:false},
        Entry{name:"send_message",description:"Send requested text or a rich-message body; dry_run previews without sending",cli:&["messages","send"],fields:vec![id("channel",None,true),field("content",Some("--content"),json!({"type":"string","description":"Up to 2000 characters unless split=true"}),false),field("body",Some("--body-file"),json!({"type":"object","description":"CreateMessage JSON with embeds/components/layout flags"}),false),id("reply_to",Some("--reply-to"),false)],write:true,destructive:false,collection:false},
        Entry{name:"edit_message",description:"Edit a bot message with an inline JSON body",cli:&["messages","edit"],fields:vec![id("channel",None,true),id("message",None,true),body()],write:true,destructive:true,collection:false},
        Entry{name:"delete_message",description:"Delete the specified message when requested",cli:&["messages","delete"],fields:vec![id("channel",None,true),id("message",None,true)],write:true,destructive:true,collection:false},
        Entry{name:"add_reaction",description:"Add the bot's reaction to a message",cli:&["messages","react"],fields:vec![id("channel",None,true),id("message",None,true),text("emoji",None,true)],write:true,destructive:false,collection:false},
        Entry{name:"remove_reaction",description:"Remove the bot's reaction from a message",cli:&["messages","unreact"],fields:vec![id("channel",None,true),id("message",None,true),text("emoji",None,true)],write:true,destructive:true,collection:false},
        Entry{name:"pin_message",description:"Pin a message when authorized",cli:&["messages","pin"],fields:vec![id("channel",None,true),id("message",None,true)],write:true,destructive:false,collection:false},
        Entry{name:"unpin_message",description:"Unpin a message when authorized",cli:&["messages","unpin"],fields:vec![id("channel",None,true),id("message",None,true)],write:true,destructive:true,collection:false},
        Entry{name:"poll_events",description:"Deliver or replay a pending batch without acknowledging it",cli:&["events","poll"],fields:vec![number("after","--after",0,u64::MAX),number("wait","--wait",0,25),number("max_age","--max-age",0,86400)],write:false,destructive:false,collection:false},
        Entry{name:"ack_events",description:"Commit only a delivered event ID or batch watermark after processing it",cli:&["events","ack"],fields:vec![field("id",None,json!({"type":"integer","minimum":0}),true),text("batch_id",Some("--batch-id"),false)],write:true,destructive:true,collection:false},
        Entry{name:"doctor",description:"Diagnose auth, active API host and this request's timing; offline avoids networking",cli:&["doctor"],fields:vec![field("offline",Some("--offline"),json!({"type":"boolean"}),false)],write:false,destructive:false,collection:false},
        Entry{name:"get_capabilities",description:"Inspect command/tool capabilities and compiled optional features offline",cli:&["capabilities"],fields:vec![],write:false,destructive:false,collection:false},
        Entry{name:"get_schema",description:"Inspect one component or one method/path, with referenced definitions",cli:&["schema"],fields:vec![text("name",None,false),text("path",Some("--path"),false),text("method",Some("--method"),false)],write:false,destructive:false,collection:false},
    ];
    let target = || {
        field(
            "target",
            None,
            json!({"type":"string","description":"Role UUID or the literal everyone","anyOf":[{"const":"everyone"},{"format":"uuid"}]}),
            true,
        )
    };
    entries.extend([
        Entry{name:"create_channel",description:"Create a text or voice channel in a server; category access requires host evidence",cli:&["channels","create"],fields:vec![id("server",None,true),body()],write:true,destructive:false,collection:false},
        Entry{name:"edit_channel",description:"Rename, move or configure a channel; null category_id removes its category",cli:&["channels","edit"],fields:vec![id("id",None,true),body()],write:true,destructive:true,collection:false},
        Entry{name:"delete_channel",description:"Delete a channel when both principals can manage it",cli:&["channels","delete"],fields:vec![id("id",None,true)],write:true,destructive:true,collection:false},
        Entry{name:"create_category",description:"Create a category in a server",cli:&["servers","category-create"],fields:vec![id("id",None,true),body()],write:true,destructive:false,collection:false},
        Entry{name:"edit_category",description:"Rename a category within its verified server scope",cli:&["servers","category-edit"],fields:vec![id("id",None,true),id("category",None,true),body()],write:true,destructive:true,collection:false},
        Entry{name:"delete_category",description:"Delete a category within its verified server scope",cli:&["servers","category-delete"],fields:vec![id("id",None,true),id("category",None,true)],write:true,destructive:true,collection:false},
        Entry{name:"search_channels",description:"Return channel candidates with complete/unique/ambiguous search metadata",cli:&["channels","search"],fields:vec![text("name",None,true),id("server",Some("--server"),false)],write:false,destructive:false,collection:true},
        Entry{name:"search_members",description:"Return bounded member candidates; a full final page is incomplete, never confirmed unique",cli:&["members","search"],fields:vec![id("server",None,true),text("name",None,true),number("max_pages","--max-pages",1,100)],write:false,destructive:false,collection:true},
        Entry {
            name: "get_member_counts",
            description: "Live counts, refreshed roughly once a minute",
            cli: &["servers", "counts"],
            fields: vec![id("id", None, true)],
            write: false,
            destructive: false,
            collection: false,
        },
        Entry {
            name: "list_invites",
            description: "List invites; Manage Server required",
            cli: &["servers", "invites"],
            fields: vec![id("id", None, true)],
            write: false,
            destructive: false,
            collection: true,
        },
        Entry {
            name: "list_roles",
            description: "List server roles",
            cli: &["servers", "roles"],
            fields: vec![id("id", None, true)],
            write: false,
            destructive: false,
            collection: true,
        },
        Entry {
            name: "create_role",
            description:
                "Create a role; Manage Roles and hierarchy checks apply",
            cli: &["servers", "role-create"],
            fields: vec![id("id", None, true), body()],
            write: true,
            destructive: false,
            collection: false,
        },
        Entry {
            name: "edit_role",
            description:
                "Patch role fields; only supplied permission keys change",
            cli: &["servers", "role-edit"],
            fields: vec![id("id", None, true), id("role", None, true), body()],
            write: true,
            destructive: true,
            collection: false,
        },
        Entry {
            name: "delete_role",
            description: "Delete a specified role when authorized",
            cli: &["servers", "role-delete"],
            fields: vec![id("id", None, true), id("role", None, true)],
            write: true,
            destructive: true,
            collection: false,
        },
        Entry {
            name: "set_everyone_permissions",
            description:
                "Patch everyone permissions using a permissions dictionary",
            cli: &["servers", "everyone-permissions"],
            fields: vec![id("id", None, true), body()],
            write: true,
            destructive: true,
            collection: false,
        },
        Entry {
            name: "get_channel_permissions",
            description: "List role overrides; null role_id means everyone",
            cli: &["channels", "permissions"],
            fields: vec![id("id", None, true)],
            write: false,
            destructive: false,
            collection: true,
        },
        Entry {
            name: "set_channel_permissions",
            description: "Replace allow/deny lists for a role or everyone",
            cli: &["channels", "permissions-set"],
            fields: vec![id("id", None, true), target(), body()],
            write: true,
            destructive: true,
            collection: false,
        },
        Entry {
            name: "clear_channel_permissions",
            description: "Remove a specified channel override",
            cli: &["channels", "permissions-clear"],
            fields: vec![id("id", None, true), target()],
            write: true,
            destructive: true,
            collection: false,
        },
        Entry {
            name: "set_category_permissions",
            description: "Replace category allow/deny lists",
            cli: &["servers", "category-permissions-set"],
            fields: vec![
                id("id", None, true),
                id("category", None, true),
                target(),
                body(),
            ],
            write: true,
            destructive: true,
            collection: false,
        },
        Entry {
            name: "clear_category_permissions",
            description: "Remove a specified category override",
            cli: &["servers", "category-permissions-clear"],
            fields: vec![id("id", None, true), id("category", None, true), target()],
            write: true,
            destructive: true,
            collection: false,
        },
        Entry {
            name: "list_server_events",
            description: "List upcoming/live scheduled server events",
            cli: &["servers", "scheduled-events"],
            fields: vec![id("id", None, true)],
            write: false,
            destructive: false,
            collection: true,
        },
        Entry {
            name: "create_server_event",
            description:
                "Create a scheduled event; Manage Events or Manage Server",
            cli: &["servers", "event-create"],
            fields: vec![id("id", None, true), body()],
            write: true,
            destructive: false,
            collection: false,
        },
    ]);
    entries.extend([
        Entry{name:"get_api_version",description:"Read public API build and SDK versions",cli:&["platform","get_api_version"],fields:vec![],write:false,destructive:false,collection:false},
        Entry{name:"get_api_changelog",description:"Read public API changelog",cli:&["platform","get_api_changelog"],fields:vec![number("limit","--limit",1,50)],write:false,destructive:false,collection:false},
        Entry{name:"list_emojis",description:"List server custom emojis and capacity",cli:&["platform","list_emojis"],fields:vec![id("id",None,true)],write:false,destructive:false,collection:true},
        Entry{name:"create_emoji",description:"Create a checked emoji; pending moderation is not a failure",cli:&["platform","create_emoji"],fields:vec![id("id",None,true),body()],write:true,destructive:false,collection:false},
        Entry{name:"edit_emoji",description:"Rename a server emoji",cli:&["platform","edit_emoji"],fields:vec![id("id",None,true),id("emoji",None,true),body()],write:true,destructive:true,collection:false},
        Entry{name:"delete_emoji",description:"Delete a server emoji",cli:&["platform","delete_emoji"],fields:vec![id("id",None,true),id("emoji",None,true)],write:true,destructive:true,collection:false},
        Entry{name:"list_channel_webhooks",description:"List channel webhooks without tokens",cli:&["platform","list_channel_webhooks"],fields:vec![id("channel",None,true)],write:false,destructive:false,collection:true},
        Entry{name:"list_bot_webhooks",description:"List bot-owned webhooks; library bindings filter to their server",cli:&["platform","list_bot_webhooks"],fields:vec![],write:false,destructive:false,collection:true},
        Entry{name:"create_bot_webhook",description:"Create a bot-owned webhook in a channel",cli:&["platform","create_bot_webhook"],fields:vec![id("channel",None,true),body()],write:true,destructive:false,collection:false},
        Entry{name:"delete_bot_webhook",description:"Delete a bot-owned webhook in its verified channel",cli:&["platform","delete_bot_webhook"],fields:vec![id("channel",None,true),id("webhook",None,true)],write:true,destructive:true,collection:false},
        Entry{name:"post_bot_webhook",description:"Post with bot-owned webhook identity and allowed mentions",cli:&["platform","post_bot_webhook"],fields:vec![id("channel",None,true),id("webhook",None,true),body()],write:true,destructive:false,collection:false},
        Entry{name:"send_files",description:"Send inline base64 attachments; preserves partial-write receipts; max 128 KiB inline arguments",cli:&["platform","send_files"],fields:vec![id("channel",None,true),field("body",None,json!({"type":"object"}),false),field("files",None,json!({"type":"array","minItems":1,"maxItems":4,"items":{"type":"object","required":["name","data"],"additionalProperties":false,"properties":{"name":{"type":"string","maxLength":255},"data":{"type":"string","contentEncoding":"base64","maxLength":13981016}}}}),true)],write:true,destructive:false,collection:false},
    ]);
    entries.extend([
        Entry {
            name: "resolve_id",
            description: "Resolve a visible resource identity within the bound server",
            cli: &["platform", "resolve_id"],
            fields: vec![id("server", None, true), id("id", None, true)],
            write: false,
            destructive: false,
            collection: false,
        },
        Entry {
            name: "get_member_permissions",
            description: "Read fresh server-computed permissions for a member",
            cli: &["platform", "get_member_permissions"],
            fields: vec![id("id", None, true), id("user", None, true)],
            write: false,
            destructive: false,
            collection: false,
        },
        Entry {
            name: "get_channel_member_permissions",
            description: "Read fresh computed channel access for one member",
            cli: &["platform", "get_channel_member_permissions"],
            fields: vec![id("channel", None, true), id("user", None, true)],
            write: false,
            destructive: false,
            collection: false,
        },
        Entry {
            name: "get_role",
            description: "Read one server role",
            cli: &["platform", "get_role"],
            fields: vec![id("id", None, true), id("role", None, true)],
            write: false,
            destructive: false,
            collection: false,
        },
        Entry {
            name: "reorder_roles",
            description: "Reorder roles highest first, subject to hierarchy",
            cli: &["platform", "reorder_roles"],
            fields: vec![id("id", None, true), body()],
            write: true,
            destructive: true,
            collection: true,
        },
        Entry {
            name: "get_channel_overrides",
            description: "List channel role and everyone overrides",
            cli: &["platform", "get_channel_overrides"],
            fields: vec![id("channel", None, true)],
            write: false,
            destructive: false,
            collection: true,
        },
        Entry {
            name: "set_channel_override",
            description: "Replace a role or everyone override on a channel",
            cli: &["platform", "set_channel_override"],
            fields: vec![
                id("channel", None, true),
                text("target", None, true),
                body(),
            ],
            write: true,
            destructive: false,
            collection: false,
        },
        Entry {
            name: "delete_channel_override",
            description: "Remove a role or everyone override on a channel",
            cli: &["platform", "delete_channel_override"],
            fields: vec![id("channel", None, true), text("target", None, true)],
            write: true,
            destructive: true,
            collection: false,
        },
        Entry {
            name: "list_slash_commands",
            description: "List the bot's published slash commands and options",
            cli: &["platform", "list_slash_commands"],
            fields: vec![],
            write: false,
            destructive: false,
            collection: true,
        },
        Entry {
            name: "publish_slash_commands",
            description: "Replace the bot's complete published slash command list, options and permissions",
            cli: &["platform", "publish_slash_commands"],
            fields: vec![body()],
            write: true,
            destructive: true,
            collection: false,
        },
        Entry {
            name: "start_typing",
            description: "Show the bot as typing in a channel for about six seconds",
            cli: &["platform", "start_typing"],
            fields: vec![id("channel", None, true)],
            write: true,
            destructive: false,
            collection: false,
        },
        Entry {
            name: "find_members",
            description: "Find members by username, display name or nickname prefix, best matches first",
            cli: &["platform", "find_members"],
            fields: vec![
                id("id", None, true),
                field("query",None,json!({"type":"string","minLength":1,"maxLength":32}),true),
                number("limit", "--limit", 1, 100),
            ],
            write: false,
            destructive: false,
            collection: true,
        },
        Entry {
            name: "create_invite",
            description: "Make an invite link without expiry or use limit",
            cli: &["platform", "create_invite"],
            fields: vec![id("id", None, true)],
            write: true,
            destructive: false,
            collection: false,
        },
        Entry {
            name: "delete_invite",
            description: "Delete an invite by its code; server bindings require Manage Server",
            cli: &["platform", "delete_invite"],
            fields: vec![
                id("id", None, true),
                field("code",None,json!({"type":"string","minLength":1,"maxLength":128}),true),
            ],
            write: true,
            destructive: true,
            collection: false,
        },
        Entry {
            name: "get_audit_log",
            description: "Read one audit log page, newest first; pass the last entry ID as before for the next",
            cli: &["platform", "get_audit_log"],
            fields: vec![
                id("id", None, true),
                number("limit", "--limit", 1, 100),
                number("before", "--before", 1, u64::MAX),
                field("action",Some("--action"),json!({"type":"string","minLength":1,"maxLength":40}),false),
                id("user", Some("--user"), false),
            ],
            write: false,
            destructive: false,
            collection: true,
        },
        Entry {
            name: "list_threads",
            description: "List recent threads in a text channel",
            cli: &["platform", "list_threads"],
            fields: vec![id("channel",None,true), number("limit","--limit",1,50)],
            write: false,
            destructive: false,
            collection: true,
        },
        Entry {
            name: "create_thread",
            description: "Create a thread and send its first message",
            cli: &["platform", "create_thread"],
            fields: vec![id("channel",None,true), body()],
            write: true,
            destructive: false,
            collection: false,
        },
        Entry {
            name: "edit_thread",
            description: "Rename, lock or archive a thread",
            cli: &["platform", "edit_thread"],
            fields: vec![id("thread",None,true), body()],
            write: true,
            destructive: true,
            collection: false,
        },
        Entry {
            name: "delete_thread",
            description: "Delete a thread",
            cli: &["platform", "delete_thread"],
            fields: vec![id("thread",None,true)],
            write: true,
            destructive: true,
            collection: false,
        },
        Entry {
            name: "moderate_reactions",
            description: "Remove reactions from one message. Omit emoji to clear all, or supply emoji and optional user",
            cli: &["platform", "moderate_reactions"],
            fields: vec![id("channel",None,true), id("message",None,true), text("emoji",Some("--emoji"),false), id("user",Some("--user"),false)],
            write: true,
            destructive: true,
            collection: false,
        },
        Entry {
            name: "get_category_overrides",
            description: "List category role and everyone overrides",
            cli: &["platform", "get_category_overrides"],
            fields: vec![id("id", None, true), id("category", None, true)],
            write: false,
            destructive: false,
            collection: true,
        },
        Entry {
            name: "set_category_override",
            description: "Replace a category role or everyone override",
            cli: &["platform", "set_category_override"],
            fields: vec![
                id("id", None, true),
                id("category", None, true),
                text("target", None, true),
                body(),
            ],
            write: true,
            destructive: false,
            collection: false,
        },
        Entry {
            name: "delete_category_override",
            description: "Remove a category role or everyone override",
            cli: &["platform", "delete_category_override"],
            fields: vec![
                id("id", None, true),
                id("category", None, true),
                text("target", None, true),
            ],
            write: true,
            destructive: true,
            collection: false,
        },
        Entry {
            name: "send_sticker",
            description: "Send a standalone sticker belonging to this server",
            cli: &["platform", "send_sticker"],
            fields: vec![id("channel", None, true), id("sticker", None, true)],
            write: true,
            destructive: false,
            collection: false,
        },
    ]);
    for entry in &mut entries {
        if entry.name == "send_message" {
            entry.fields.push(field("split",Some("--split"),json!({"type":"boolean","description":"Split plain text into separate messages; errors report completed steps"}),false));
        }
        if entry.write {
            entry.fields.push(field(
                "dry_run",
                Some("--dry-run"),
                json!({"type":"boolean"}),
                false,
            ));
        }
        if entry.collection {
            entry.fields.extend([field("fields",Some("--fields"),json!({"type":"string","description":"Comma-separated item fields; IDs and timestamps are retained"}),false),number("max_items","--max-items",1,10000),number("max_bytes","--max-bytes",256,4194304)]);
            if !matches!(entry.name, "read_messages" | "list_members") {
                entry.fields.push(number("offset", "--offset", 0, 1000000));
            }
        }
    }
    entries.into_iter().map(Capability::from_entry).collect()
}
