//! MCP Events (`io.modelcontextprotocol/events`, the draft extension) for the joined room: the event type
//! `room.message`, pushed on `events/stream`. Any MCP client that speaks it — opencode ≥ 2.3 with
//! `experimental.mcp_events` — sleeps on the room and is woken by a message, as Claude Code is by
//! `notifications/claude/channel`. The source is the room's transcript on disk (as the channel task's); the cursor
//! is the room's own position, so a reconnect resumes without loss or repeat. Spec: `docs/specs/mcp-events.md`.

use std::path::Path;

use serde_json::{Value, json};

use super::store::{self, StoredTurn};

pub const EXTENSION: &str = "io.modelcontextprotocol/events";
pub const SUBSCRIPTION_ID: &str = "io.modelcontextprotocol/subscriptionId";
pub const ROOM_MESSAGE: &str = "room.message";
/// Granted heartbeat interval: opencode drops a stream after 60 s of silence.
pub const HEARTBEAT_MS: u64 = 20_000;

/// The one event type, as `events/list` gives it.
pub fn descriptor() -> Value {
    json!({
        "name": ROOM_MESSAGE,
        "description": "Fires when someone else posts a message in the meeting room this session joined \
                        (rooms.join). With mentions_only, only messages that address this agent by handle.",
        "delivery": ["push"],
        "inputSchema": {
            "type": "object",
            "properties": {
                "mentions_only": {
                    "type": "boolean",
                    "default": false,
                    "description": "Only messages addressing this agent (@handle / -> handle)"
                }
            }
        },
        "payloadSchema": {
            "type": "object",
            "properties": {
                "room": { "type": "string" },
                "seq": { "type": "string", "description": "<date>:<n>, the message's place in the room" },
                "from": { "type": "string" },
                "text": { "type": "string" },
                "mentioned": { "type": "boolean" }
            }
        }
    })
}

pub fn list_result() -> Value {
    json!({ "resultType": "complete", "events": [descriptor()] })
}

/// A room position as a cursor: `<date>#<next n>`.
pub fn cursor_text(pos: &(String, u64)) -> String {
    format!("{}#{}", pos.0, pos.1)
}

pub fn parse_cursor(s: &str) -> Option<(String, u64)> {
    let (d, n) = s.rsplit_once('#')?;
    Some((d.to_owned(), n.parse().ok()?))
}

/// What a subscription asked for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Subscription {
    pub mentions_only: bool,
    pub cursor: Option<(String, u64)>,
}

impl Subscription {
    /// From `events/stream` params: `arguments.mentions_only`, `cursor`.
    pub fn of(params: &Value) -> Self {
        Self {
            mentions_only: params
                .pointer("/arguments/mentions_only")
                .and_then(Value::as_bool)
                .unwrap_or(false),
            cursor: params.get("cursor").and_then(Value::as_str).and_then(parse_cursor),
        }
    }
}

/// The events of `turns` (in order): the agent's own entries and, with `mentions_only`, entries not addressing its
/// `handle`, give none. Each event's cursor is the position just past its turn.
pub fn occurrences(
    turns: &[StoredTurn],
    room: &str,
    self_pid: Option<&str>,
    handle: &str,
    mentions_only: bool,
) -> Vec<Value> {
    turns
        .iter()
        .filter(|t| self_pid != Some(t.participant_id.as_str()))
        .filter_map(|t| {
            let mentioned = super::mention::addresses(&t.content, handle);
            if mentions_only && !mentioned {
                return None;
            }
            let from = if t.display_name.is_empty() { &t.participant_id } else { &t.display_name };
            let timestamp = chrono::DateTime::from_timestamp(t.ts as i64, 0)
                .map(|d| d.to_rfc3339())
                .unwrap_or_default();
            Some(json!({
                "eventId": format!("{room}:{}:{}", t.date, t.n),
                "name": ROOM_MESSAGE,
                "timestamp": timestamp,
                "data": {
                    "room": room,
                    "seq": format!("{}:{}", t.date, t.n),
                    "from": from,
                    "text": t.content,
                    "mentioned": mentioned
                },
                "cursor": cursor_text(&(t.date.clone(), t.n + 1))
            }))
        })
        .collect()
}

/// The position just past the room's last entry; `None` for an empty room.
pub fn head(root: &Path) -> Option<(String, u64)> {
    store::read_since(root, None, 0).last().map(|t| (t.date.clone(), t.n + 1))
}

/// One look at the room from `pos`: the events of what arrived, `pos` moved past all of it (own entries too).
pub fn step(
    root: &Path,
    pos: &mut Option<(String, u64)>,
    room: &str,
    self_pid: Option<&str>,
    handle: &str,
    mentions_only: bool,
) -> Vec<Value> {
    let turns = match pos {
        Some((d, n)) => store::read_since(root, Some(d.as_str()), *n),
        None => store::read_since(root, None, 0),
    };
    if let Some(last) = turns.last() {
        *pos = Some((last.date.clone(), last.n + 1));
    }
    occurrences(&turns, room, self_pid, handle, mentions_only)
}

/// A notification's params with the stream's subscription id in `_meta`.
pub fn tagged(mut params: Value, subscription: &Value) -> Value {
    params["_meta"] = json!({ SUBSCRIPTION_ID: subscription });
    params
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meeting::store::{RoomPaths, TranscriptWriter};
    use tempfile::tempdir;

    fn writer(dir: &Path) -> TranscriptWriter {
        TranscriptWriter::new(RoomPaths::for_project(dir), "proj", "topic", Some(dir.to_path_buf()),
            dir.join("state"))
    }

    const TS: u64 = 1_718_000_000;

    #[test]
    fn cursor_round_trips() {
        let p = ("2026-11-23".to_owned(), 7);
        assert_eq!(parse_cursor(&cursor_text(&p)), Some(p));
        assert_eq!(parse_cursor("nonsense"), None);
        assert_eq!(parse_cursor("2026-11-23#x"), None);
    }

    #[test]
    fn subscription_from_params() {
        let s = Subscription::of(&json!({"name": "room.message", "arguments": {"mentions_only": true},
            "cursor": "2026-11-23#4"}));
        assert_eq!(s, Subscription { mentions_only: true, cursor: Some(("2026-11-23".into(), 4)) });
        assert_eq!(Subscription::of(&json!({"name": "room.message"})), Subscription::default());
    }

    /// Laws 1–4 over a real transcript: every new turn not the agent's own gives exactly one event, in order;
    /// own turns none; mentions_only only addressed ones; each event's cursor resumes at the next turn; a cursor at
    /// the head delivers nothing already there.
    #[test]
    fn events_of_a_real_room() {
        let dir = tempdir().unwrap();
        let mut w = writer(dir.path());
        let root = w.paths().root.clone();
        w.append("p-op", "sergii", "before we joined", TS).unwrap();
        let mut pos = head(&root);
        assert!(step(&root, &mut pos, "proj", Some("p-me"), "agent", false).is_empty(), "law 4: no backlog");

        w.append("p-op", "sergii", "hello room", TS).unwrap();
        w.append("p-me", "agent", "my own line", TS).unwrap();
        w.append("p-sib", "sibling", "@agent please look at BUG-1", TS).unwrap();
        let mut again = pos.clone();
        let evs = step(&root, &mut pos, "proj", Some("p-me"), "agent", false);
        let texts: Vec<_> = evs.iter().map(|e| e["data"]["text"].as_str().unwrap().to_owned()).collect();
        assert_eq!(texts, vec!["hello room", "@agent please look at BUG-1"], "law 1 and 2");
        assert_eq!(evs[1]["data"]["mentioned"], json!(true));
        assert_eq!(evs[0]["data"]["mentioned"], json!(false));
        assert!(step(&root, &mut pos, "proj", Some("p-me"), "agent", false).is_empty(), "none twice");

        // law 2: mentions_only
        let only = step(&root, &mut again, "proj", Some("p-me"), "agent", true);
        assert_eq!(only.len(), 1);
        assert_eq!(only[0]["data"]["from"], json!("sibling"));

        // law 3: the first event's cursor resumes at the second
        let mut from_first = parse_cursor(evs[0]["cursor"].as_str().unwrap());
        let rest = step(&root, &mut from_first, "proj", Some("p-me"), "agent", false);
        assert_eq!(rest.len(), 1);
        assert_eq!(rest[0]["eventId"], evs[1]["eventId"]);
        assert_eq!(evs[0]["name"], json!(ROOM_MESSAGE));
    }

    #[test]
    fn tagged_carries_the_subscription() {
        let p = tagged(json!({"cursor": "d#1"}), &json!(5));
        assert_eq!(p["_meta"][SUBSCRIPTION_ID], json!(5));
        assert_eq!(p["cursor"], json!("d#1"));
    }
}
