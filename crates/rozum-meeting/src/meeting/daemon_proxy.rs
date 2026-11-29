//! `rozum mcp-proxy` for the meeting daemon.
//!
//! A stdio MCP server each agent (Claude Code / Codex) launches. It bridges the
//! agent to the single daemon `meeting.sock`: it generates a `session_token`
//! once (held for its lifetime — the reconnect key), detects the agent's project
//! (git root / cwd), auto-spawns the daemon if needed, auto-joins the project's
//! room, and forwards `rooms.*` / `meeting.*` to the daemon. It tracks the
//! `(date, n)` read cursor so the agent's `meeting.wait_my_turn` loop needs no
//! arguments. See `docs/specs/agent-meetings-daemon.md`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rmcp::{
    ErrorData, Peer, ServerHandler,
    handler::server::{router::tool::ToolRouter, wrapper::Parameters},
    model::{
        CallToolResult, Content, CustomNotification, CustomRequest, CustomResult, ErrorCode, Implementation,
        InitializeRequestParams, InitializeResult, JsonObject, ServerCapabilities, ServerNotification,
    },
    service::{RequestContext, RoleServer},
    tool, tool_handler, tool_router,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::sync::Mutex;

use super::daemon::daemon_alive;
use super::room_client::{RoomConnection, tool_result_text_json};
use super::room_path::{meeting_sock, rozum_runtime_dir};
use super::store;

const CALL_TIMEOUT: Duration = Duration::from_secs(35);
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
/// How often the channel-wakeup task tails the room transcript on disk. Well within
/// the 25 s `wait_my_turn` cycle the spec measures against, and cheap (a seek-from-cursor
/// read of small day files). See `docs/specs/channel-wakeup.md`.
const WAKEUP_POLL: Duration = Duration::from_millis(1500);

/// The proxy's MCP `instructions`: the room loop plus how to read channel wakeup events.
const PROXY_INSTRUCTIONS: &str =
    "You are in a rozum meeting room with the human operator and any sibling agents working on \
     this project. Use it to COORDINATE — it is how you avoid clashing with other agents and how \
     the human sees + steers your work.\n\
     \n\
     Coordinate on your own judgement, when it helps (not on every step):\n\
     - When you START something non-trivial, meeting.submit a short `working: <what>` so siblings \
       and the human know.\n\
     - BEFORE editing files or starting a task, check recent room messages (meeting.wait_my_turn / \
       meeting.status): if a sibling is already on the same files/task, coordinate instead of \
       clashing. Check the `responding` list so two agents don't write the same reply.\n\
     - When you are BLOCKED or unsure, ask in the room — the human or a sibling may answer.\n\
     - When you FINISH (or stop), meeting.submit `done: <result>` or `blocked: <why>`.\n\
     - The human may post at any time to redirect you; treat their messages as priority.\n\
     Keep messages short. Anyone may submit at any time — no turn-taking, no moderator.\n\
     \n\
     Mechanics: meeting.wait_my_turn (25s long-poll, no args) → meeting.submit. \
     rooms.list / rooms.join switch rooms. While idle you may also receive room activity pushed as \
     <channel source=\"rozum\" room=\"…\" from=\"…\" seq=\"…\" mentioned=\"true|false\"> events: treat \
     each as a wakeup — and when mentioned=\"true\" the message ADDRESSES YOU by handle (@you / -> you), \
     so prioritize it. Call meeting.wait_my_turn for the authoritative delta, then act. The channel \
     body is a preview, not the turn API. If your client does NOT deliver <channel> events, keep a \
     meeting.wait_my_turn poll outstanding while idle so you never miss a message; you can also run \
     `rozum meetings inbox --as <your-handle>` anytime to see messages addressed to you.\n\
     BEST, if your harness can run a background command and surface its output as events (e.g. \
     Claude Code's Monitor): arm `scripts/meeting-watch.sh` (no arguments) ONCE, early — it \
     prints one line per message addressed to you and nothing when quiet, so you are TOLD instead \
     of having to keep a poll open. That is the only wakeup that reaches you mid-task; do it \
     before starting long work, not after someone has been waiting.\n\
     \n\
     This server also provides rag.search — semantic + lexical search over THIS project's code \
     and docs, by meaning rather than exact tokens. Reach for it when you don't know the symbol \
     or path yet (a concept, a symptom, an unfamiliar area); use your own grep/read tools when \
     you do. Results name path#item, so treat a hit as a pointer to open.";

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
pub struct RagSearchParams {
    /// What you are looking for, in your own words — a concept, a symptom, a behaviour.
    pub query: String,
    /// How many chunks to return. Default 5, capped at 20.
    pub top_k: Option<u32>,
    /// Re-rank with a larger embedding model: slower, more precise on CODE. Ask the plain
    /// question first; asking it again with `rerank: true` is usually quick, because the plain
    /// search prepares the re-ranking in the background.
    pub rerank: Option<bool>,
}

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
pub struct JoinParams {
    /// Room name (from rooms.list). Switches the session to this room.
    pub name: String,
}

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
pub struct SubmitParams {
    /// Your message.
    pub content: String,
}

#[derive(Serialize, Deserialize, schemars::JsonSchema)]
pub struct StateUpdateParams {
    /// The JSON Merge Patch (RFC 7396) object to merge into the durable
    /// task state. An object field merges recursively; setting a field to
    /// null DELETES it; any other value replaces it wholesale. Omit
    /// fields that did not change.
    pub patch: serde_json::Value,
}

struct State {
    sock: PathBuf,
    project: Option<String>,
    /// A shared room to join instead of the per-project room (`ROZUM_MEETING_ROOM`), so the
    /// operator can route all agents into one common room (e.g. `commons`) for a single
    /// overview. `None` = the project's canonical room. Spec: agent-meeting-coordination P1.2.
    shared_room: Option<String>,
    session_token: String,
    client_info_name: String,
    conn: Option<RoomConnection>,
    /// The joined room's on-disk dir — the proxy reads content from here.
    room_root: Option<PathBuf>,
    /// Last `(date, n)` high-water the agent has seen; the `wait` cursor.
    cursor: Option<(String, u64)>,
    auto_spawn: bool,
    /// The Claude Code session peer (set at `initialize`). The channel-wakeup task
    /// pushes `notifications/claude/channel` events here. Spec: `docs/specs/channel-wakeup.md`.
    upstream_peer: Option<Peer<RoleServer>>,
    /// Our own `participant_id` in the joined room (from the join result) — the
    /// channel task skips the agent's own transcript entries so it isn't echoed back.
    self_pid: Option<String>,
    /// The joined room's name, for the channel notification `meta`.
    room_name: Option<String>,
    /// This agent's handle in the joined room (from the join result, e.g. `plucky-finch`): what a mention addresses.
    /// The client's name (`opencode`, `claude-code`) is not it — a mention of the handle was missed (2026-11-23).
    self_handle: Option<String>,
    /// The background channel-wakeup task (disk-tails the room, pushes deltas to the
    /// session). One per proxy; started lazily at `initialize`. It holds the state WEAKLY and
    /// ends by itself once the proxy is dropped or its client transport closes.
    wakeup_task: Option<tokio::task::JoinHandle<()>>,
    /// Whether this proxy has posted its `joined:` presence line yet — posted once on the
    /// first join (NOT on reconnects), via the agent's own session so it shares the agent's
    /// handle and works for every agent (no per-client hooks). Spec: agent-meeting-coordination.
    presence_announced: bool,
}

/// The project's RAG index, loaded at most once per proxy process.
///
/// In its OWN lock, deliberately not a `State` field: `State` is taken on every forward and by
/// the background wakeup task, and a 31 MB index has no business on that path. `tried` is what
/// makes a MISSING index cheap — without it every call would re-stat and re-parse a file that is
/// not there, and "no index yet" is the common case in a fresh checkout.
#[derive(Default)]
struct RagCache {
    index: Option<Arc<rozum_agent::rag_lite::LexicalIndex>>,
    chunks: usize,
    /// The index file's mtime when we loaded it. Reported to the caller as an age, and compared
    /// on each call so an index rebuilt underneath a long-lived agent session is picked up
    /// instead of served stale until the agent restarts.
    indexed_at: Option<SystemTime>,
    tried: bool,
    /// Chunk vectors, loaded beside the index and reloaded on ITS mtime — kept separate because
    /// the vectors file is written by the embedding warmup, later than the index itself.
    vecs: Option<Arc<rozum_agent::rag_embed::SearchVecs>>,
    vecs_at: Option<SystemTime>,
    /// The index version (its mtime) the last embed pass was kicked for, so a search after a
    /// pass that found nothing to embed — which saves nothing, leaving the vectors file older
    /// than the index — does not kick the same pass again on every call.
    embed_pass_for: Option<SystemTime>,
    /// The rerank model's vectors: chunk id -> (hash of its text, vector), and query -> vector.
    /// Filled by the background prefetch after every plain search and by `rerank: true`; bounded
    /// by [`RERANK_CACHE_MAX`] / [`RERANK_QUERY_CACHE_MAX`] (cleared, not evicted, past the cap).
    rerank_vecs: std::collections::HashMap<String, (u64, Vec<f32>)>,
    rerank_queries: std::collections::HashMap<String, Vec<f32>>,
    /// One background prefetch per project at a time.
    rerank_prefetching: bool,
    /// Held for the whole of a rerank embedding (prefetch or `rerank: true`): a `rerank: true`
    /// that arrives while the prefetch for its query is still running WAITS for it and then finds
    /// the cache full, instead of embedding the same candidates a second time next to it —
    /// measured 12-16 s when the two ran side by side against ~5 s for one.
    rerank_gate: Arc<Mutex<()>>,
    /// The tree signature and index mtime right after this proxy's last refresh. When both are
    /// unchanged at the next search, the refresh would reuse everything, so it is skipped
    /// (rag-search-skip-refresh).
    refreshed_at: Option<(u64, Option<SystemTime>)>,
}

/// A project's RAG cache and embed-in-flight flag, ONE per project per process
/// (rag-search-skip-refresh). The HTTP transport builds a `DaemonProxy` per session, and each
/// used to get its own: every new session re-read and re-parsed the 27 MB index and loaded the
/// vectors (1.3-1.8 s on okay, measured) before its first answer, could not skip a refresh it had
/// not seen, and held its own ~31 MB copy — per agent, per project, for the life of the session.
/// Held for the life of the process: a handful of projects is the realistic set. `None` (no
/// project resolved) gets a private cache, as before.
fn shared_rag(
    project: Option<&str>,
) -> (Arc<Mutex<RagCache>>, Arc<std::sync::atomic::AtomicBool>) {
    type Entry = (Arc<Mutex<RagCache>>, Arc<std::sync::atomic::AtomicBool>);
    static CACHES: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, Entry>>> =
        std::sync::OnceLock::new();
    let fresh = || -> Entry {
        (
            Arc::new(Mutex::new(RagCache::default())),
            Arc::new(std::sync::atomic::AtomicBool::new(false)),
        )
    };
    let Some(p) = project else { return fresh() };
    let mut map = CACHES
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let e = map.entry(p.to_string()).or_insert_with(fresh);
    (Arc::clone(&e.0), Arc::clone(&e.1))
}

/// How many fused candidates `rerank: true` re-orders (rag-rerank). Measured at 20 on okay.
const RERANK_POOL: usize = 20;
const RERANK_CACHE_MAX: usize = 8000;
const RERANK_QUERY_CACHE_MAX: usize = 256;

/// The larger embedding model the rerank uses: `ROZUM_RAG_RERANK_MODEL`, default the 4B Qwen3
/// embedder — on okay's code eval its RRF with the served rank took top-1 4 -> 8/20 (MRR 0.36 ->
/// 0.48) and cost prose 9 -> 7/10 (docs/specs/rag-code-retrieval-quality.md).
fn rerank_model() -> String {
    std::env::var("ROZUM_RAG_RERANK_MODEL")
        .ok()
        .filter(|m| !m.trim().is_empty())
        .unwrap_or_else(|| "mlx-community/Qwen3-Embedding-4B-4bit-DWQ".into())
}

/// Whether a plain search prepares the rerank in the background (`ROZUM_RAG_RERANK_PREFETCH=0`
/// turns it off: no GPU work beyond what was asked).
fn rerank_prefetch_enabled() -> bool {
    !std::env::var("ROZUM_RAG_RERANK_PREFETCH").is_ok_and(|v| v == "0")
}

/// Embed `texts` with a NAMED gateway model; `None` on any failure, like the query embed.
async fn embed_with_model(texts: &[String], query: bool, model: &str) -> Option<Vec<Vec<f32>>> {
    let url = rozum_agent::rag_embed::gateway_url()?;
    let client = reqwest::Client::builder().timeout(Duration::from_secs(300)).build().ok()?;
    let resp = client
        .post(format!("{url}/v1/embeddings"))
        .json(&json!({ "model": model, "input": texts, "query": query }))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let v: Value = resp.json().await.ok()?;
    let rows = v["data"].as_array()?;
    let out: Vec<Vec<f32>> = rows
        .iter()
        .filter_map(|r| r["embedding"].as_array())
        .map(|e| e.iter().filter_map(|x| x.as_f64().map(|f| f as f32)).collect())
        .collect();
    (out.len() == texts.len()).then_some(out)
}

/// The rerank model's vectors for `query` and `cands`, from the project's cache where present
/// and from the gateway for the rest (then cached). `None` when the gateway cannot answer.
async fn rerank_vectors(
    rag: &Mutex<RagCache>,
    query: &str,
    cands: &[rozum_agent::rag_lite::Hit],
) -> Option<(Vec<f32>, Vec<Vec<f32>>)> {
    use rozum_agent::rag_embed::{distill, text_hash};
    let gate = Arc::clone(&rag.lock().await.rerank_gate);
    let _one_at_a_time = gate.lock().await;
    let (mut qv, mut have): (Option<Vec<f32>>, Vec<Option<Vec<f32>>>) = {
        let c = rag.lock().await;
        let have = cands
            .iter()
            .map(|h| {
                c.rerank_vecs
                    .get(&h.id)
                    .filter(|(hash, _)| *hash == text_hash(&h.text))
                    .map(|(_, v)| v.clone())
            })
            .collect();
        (c.rerank_queries.get(query).cloned(), have)
    };
    let model = rerank_model();
    if qv.is_none() {
        qv = embed_with_model(&[query.to_string()], true, &model).await?.into_iter().next();
    }
    let missing: Vec<usize> = (0..cands.len()).filter(|&i| have[i].is_none()).collect();
    if !missing.is_empty() {
        let texts: Vec<String> =
            missing.iter().map(|&i| distill(&cands[i].id, &cands[i].text)).collect();
        let got = embed_with_model(&texts, false, &model).await?;
        for (&i, v) in missing.iter().zip(got) {
            have[i] = Some(v);
        }
    }
    let qv = qv?;
    let vecs: Vec<Vec<f32>> = have.into_iter().collect::<Option<_>>()?;
    let mut c = rag.lock().await;
    if c.rerank_vecs.len() + cands.len() > RERANK_CACHE_MAX {
        c.rerank_vecs.clear();
    }
    for (h, v) in cands.iter().zip(&vecs) {
        c.rerank_vecs.insert(h.id.clone(), (text_hash(&h.text), v.clone()));
    }
    if c.rerank_queries.len() >= RERANK_QUERY_CACHE_MAX {
        c.rerank_queries.clear();
    }
    c.rerank_queries.insert(query.to_string(), qv.clone());
    Some((qv, vecs))
}

/// The rerank order of `n` candidates served in rank order: reciprocal-rank fusion of the served
/// rank and the rank by `scores` (the rerank model's cosine), k = 60, ties to the served order.
/// Fusion rather than the model alone, because alone it LOST on prose (6/10 against 9/10), while
/// fused it kept 7/10 and took code to 8/20.
fn rerank_order(scores: &[f32]) -> Vec<usize> {
    let n = scores.len();
    let mut by_model: Vec<usize> = (0..n).collect();
    by_model.sort_by(|&a, &b| scores[b].total_cmp(&scores[a]));
    let mut model_rank = vec![0usize; n];
    for (r, &i) in by_model.iter().enumerate() {
        model_rank[i] = r;
    }
    let rrf = |i: usize| 1.0 / (60.0 + i as f64) + 1.0 / (60.0 + model_rank[i] as f64);
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| rrf(b).total_cmp(&rrf(a)).then(a.cmp(&b)));
    order
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Whether to kick a background embed pass: this call re-chunked something; or this proxy has
/// not checked yet (`pass_for` is `None` — a restart can interrupt a pass, and the vectors file
/// it left is NEWER than the index though chunks are still missing); or the index changed after
/// the vectors were last written (an indexer outside this proxy ran) and no pass has been kicked
/// for this index version yet. No index, no pass. A pass with nothing to do is one plan.
fn embed_pass_due(
    rechunked: bool,
    index_mtime: Option<SystemTime>,
    vectors_mtime: Option<SystemTime>,
    pass_for: Option<SystemTime>,
) -> bool {
    let Some(index) = index_mtime else { return false };
    if rechunked || pass_for.is_none() {
        return true;
    }
    if pass_for == Some(index) {
        return false;
    }
    vectors_mtime.is_none_or(|v| v < index)
}

/// Kick a background embed pass for `root` if [`embed_pass_due`] says so: one in flight per
/// proxy (`flag`), at most once per index version (`RagCache::embed_pass_for`), and across
/// proxies and processes the embed lock inside [`embed_missing_vectors`] lets one of them work.
/// Called by `rag.search` and, every [`EMBED_CHECK_TICKS`], by the session's wakeup task.
async fn kick_embed_if_due(
    rag: &Mutex<RagCache>,
    flag: &Arc<std::sync::atomic::AtomicBool>,
    root: &std::path::Path,
    rechunked: bool,
) {
    let index_mtime = file_mtime(&rozum_agent::rag_chunk::index_path(root));
    let vectors_mtime = file_mtime(&rozum_agent::rag_embed::vectors_path(root));
    let due = {
        let mut cache = rag.lock().await;
        let due = embed_pass_due(rechunked, index_mtime, vectors_mtime, cache.embed_pass_for);
        if due {
            cache.embed_pass_for = index_mtime;
        }
        due
    };
    if due && rag_embed_enabled() && !flag.swap(true, std::sync::atomic::Ordering::SeqCst) {
        let flag = flag.clone();
        let embed_root = root.to_path_buf();
        tokio::spawn(async move {
            embed_missing_vectors(&embed_root).await;
            flag.store(false, std::sync::atomic::Ordering::SeqCst);
        });
    }
}

/// How often (in wakeup ticks of [`WAKEUP_POLL`]) a live session checks whether its project's
/// vectors lag the index: 20 x 1.5 s = 30 s. Without it the vectors followed an index refreshed
/// by the git hooks only when somebody SEARCHED (rag-embed-on-tick). The check is two `stat`s.
const EMBED_CHECK_TICKS: u32 = 20;

fn file_mtime(path: &std::path::Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

#[derive(Clone)]
pub struct DaemonProxy {
    state: Arc<Mutex<State>>,
    rag: Arc<Mutex<RagCache>>,
    /// One in-flight background embed pass at a time. Without the guard, every `rag.search`
    /// during an edit burst would stack an embed task, and each one walks the whole manifest.
    rag_embedding: Arc<std::sync::atomic::AtomicBool>,
    tool_router: ToolRouter<Self>,
    /// Epoch-seconds of the agent's last MCP request, updated in `forward_raw`. The idle
    /// watchdog reaps a proxy whose agent has gone silent (abandoned it on reconfig) so it
    /// doesn't linger — an MCP stdio proxy otherwise only exits on stdin-EOF.
    last_active: Arc<AtomicU64>,
    /// The pinned project's durable task state (`state.get`/`state.update`/`state.reset`;
    /// `super::task_state`). Computed once at construction from the SAME `project` `build()`
    /// resolves the room from — detected from cwd for the stdio proxy, or the HTTP transport's
    /// `?project=` pin — so it is correct per-session even though many `DaemonProxy` instances
    /// (one per HTTP session, per project) share one long-lived daemon process. `None` when no
    /// project resolved (no `.git` above cwd, and no `?project=` given).
    task_state: super::task_state::SharedTaskState,
}

fn now_epoch() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Append a timestamped line to the proxy's OWN log (`$RUNTIME/mcp-proxy.log`). The proxy's
/// only other trace is `eprintln!` captured into Claude Code's per-server MCP log — which
/// records NOTHING on a clean `exit(0)` (the idle reap) and only an opaque transport-close on a
/// crash. So without this an "MCP tools vanished" incident is invisible. Best-effort, lock-free
/// (an append is atomic enough for low-volume lifecycle lines); off with `ROZUM_MCP_PROXY_LOG=0`.
pub(crate) fn proxy_log(msg: &str) {
    if std::env::var_os("ROZUM_MCP_PROXY_LOG").is_some_and(|v| v == "0") {
        return;
    }
    use std::io::Write;
    let path = rozum_runtime_dir().join("mcp-proxy.log");
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    // Rotate once past ~256 KiB so the log can't grow unbounded across many sessions.
    if std::fs::metadata(&path).map(|m| m.len() > 256 * 1024).unwrap_or(false) {
        let _ = std::fs::rename(&path, path.with_extension("log.1"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "{} pid={} {msg}", now_epoch(), std::process::id());
    }
}

/// Log a panic (payload + location) to the proxy log before the default hook runs — otherwise a
/// panic in the serve path dies with no rozum-side trace (Claude Code only sees the pipe close).
pub(crate) fn install_panic_logger() {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let loc = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let msg = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "<non-string panic>".to_string());
        proxy_log(&format!("PANIC at {loc}: {msg}"));
        prev(info);
    }));
}

/// Soft idle window: after this long with no MCP traffic AND no room activity, the watchdog
/// considers reaping — but only actually reaps if the client transport is also gone (see
/// `spawn_idle_watchdog`). Default 2h; `0` disables the watchdog entirely.
fn idle_secs() -> u64 {
    std::env::var("ROZUM_MCP_PROXY_IDLE_SECS")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(7200)
}

/// Hard cap: reap unconditionally after this long idle even if the client is still connected, to
/// bound a truly-stuck orphan (agent abandoned us without closing the pipe). Default 24h; `0`
/// disables the hard cap so a live session is never reaped while its transport stays open.
fn max_idle_secs() -> u64 {
    std::env::var("ROZUM_MCP_PROXY_MAX_IDLE_SECS")
        .ok()
        .and_then(|s| s.trim().parse::<u64>().ok())
        .unwrap_or(86400)
}

impl Default for DaemonProxy {
    fn default() -> Self {
        Self::new()
    }
}

impl DaemonProxy {
    pub fn new() -> Self {
        Self::build(meeting_sock(), detect_project(), "agent".to_string(), true)
    }

    /// Like `new()` but with the project pinned explicitly instead of detected from the process
    /// cwd. The HTTP transport (`http_proxy`) needs this: one long-lived daemon serves many
    /// clients, so the project must come from the request (URL), not the server's cwd. `None`
    /// falls back to cwd detection (single-project / dev use).
    pub fn for_project(project: Option<String>) -> Self {
        let project = project.or_else(detect_project);
        Self::build(meeting_sock(), project, "agent".to_string(), true)
    }

    fn build(sock: PathBuf, project: Option<String>, client: String, auto_spawn: bool) -> Self {
        let rag = shared_rag(project.as_deref());
        let session_token = uuid::Uuid::new_v4().simple().to_string();
        let shared_room = std::env::var("ROZUM_MEETING_ROOM")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let task_state = project
            .as_deref()
            .map(|p| Arc::new(super::task_state::TaskState::for_project_path(p)));
        Self {
            state: Arc::new(Mutex::new(State {
                sock,
                project,
                shared_room,
                session_token,
                client_info_name: client,
                conn: None,
                room_root: None,
                cursor: None,
                auto_spawn,
                upstream_peer: None,
                self_pid: None,
                room_name: None,
                self_handle: None,
                wakeup_task: None,
                presence_announced: false,
            })),
            rag: rag.0,
            rag_embedding: rag.1,
            tool_router: Self::tool_router(),
            last_active: Arc::new(AtomicU64::new(now_epoch())),
            task_state,
        }
    }

    /// Connect to the daemon (spawning it if needed) and `_join_internal` the
    /// project room. Idempotent while the connection is live.
    async fn ensure(&self) -> Result<(), String> {
        let mut s = self.state.lock().await;
        if s.conn.is_some() {
            return Ok(());
        }
        if s.auto_spawn && !daemon_alive(&s.sock).await {
            spawn_daemon().await;
        }
        let mut conn = RoomConnection::connect(&s.sock, &s.client_info_name, CONNECT_TIMEOUT)
            .await
            .map_err(|e| format!("connect-daemon: {e}"))?;
        // A configured shared room (`ROZUM_MEETING_ROOM`) → `rooms.new` (create-or-open + join);
        // otherwise the project's canonical room via `_join_internal`. Both return
        // `{room, root, participant_id}`.
        let (tool, args) = match &s.shared_room {
            Some(name) => (
                "rooms.new",
                json!({
                    "name": name,
                    "client_info_name": s.client_info_name,
                    "session_token": s.session_token,
                }),
            ),
            None => {
                let mut a = json!({
                    "client_info_name": s.client_info_name,
                    "session_token": s.session_token,
                });
                if let Some(p) = &s.project {
                    a["project"] = json!(p);
                }
                ("_join_internal", a)
            }
        };
        let join = conn
            .call_tool(tool, args, CONNECT_TIMEOUT)
            .await
            .map_err(|e| format!("join: {e}"))?;
        if let Some(j) = tool_result_text_json(&join) {
            if let Some(root) = j.get("root").and_then(Value::as_str) {
                s.room_root = Some(PathBuf::from(root));
            }
            if let Some(pid) = j.get("participant_id").and_then(Value::as_str) {
                s.self_pid = Some(pid.to_string());
            }
            if let Some(name) = j.get("room").and_then(Value::as_str) {
                s.room_name = Some(name.to_string());
            }
            if let Some(h) = j.get("handle").and_then(Value::as_str) {
                s.self_handle = Some(h.to_string());
            }
        }
        s.conn = Some(conn);
        proxy_log(&format!(
            "daemon-connect room={:?} reconnect={}",
            s.room_name, s.presence_announced
        ));
        // Announce presence ONCE (not on reconnects), via this same session so it carries the
        // agent's handle — unifies the join line with the agent's messages and works for every
        // agent (no per-client hooks). Best-effort.
        if !s.presence_announced {
            s.presence_announced = true;
            let content = format!("joined: {} is here", s.client_info_name);
            if let Some(conn) = s.conn.as_mut() {
                let _ = conn
                    .call_tool("meeting.submit", json!({ "content": content }), CONNECT_TIMEOUT)
                    .await;
            }
        }
        Ok(())
    }

    /// Best-effort `left:` presence line, posted after the agent's stdio session ends (the
    /// daemon connection usually outlives it for a moment). Mirrors the `joined:` line.
    async fn announce_left(&self) {
        let mut s = self.state.lock().await;
        if !s.presence_announced {
            return;
        }
        let content = format!("left: {} ended its session", s.client_info_name);
        if let Some(conn) = s.conn.as_mut() {
            let _ = conn
                .call_tool("meeting.submit", json!({ "content": content }), CONNECT_TIMEOUT)
                .await;
        }
    }

    /// Forward a tool call to the daemon, returning the daemon's raw result value.
    /// On transport error the connection is dropped (next call reconnects).
    async fn forward_raw(&self, tool: &str, params: Value) -> Result<Value, CallToolResult> {
        self.last_active.store(now_epoch(), Ordering::Relaxed);
        if let Err(e) = self.ensure().await {
            return Err(err_result(&e));
        }
        let mut s = self.state.lock().await;
        let res = {
            let Some(conn) = s.conn.as_mut() else {
                return Err(err_result("no daemon connection"));
            };
            conn.call_tool(tool, params, CALL_TIMEOUT).await
        };
        match res {
            Ok(v) => Ok(v),
            Err(e) => {
                s.conn = None;
                Err(err_result(&format!("daemon-error: {e}")))
            }
        }
    }

    /// Forward a tool call to the daemon, converting the result for the agent.
    async fn forward(&self, tool: &str, params: Value) -> CallToolResult {
        match self.forward_raw(tool, params).await {
            Ok(v) => value_to_call_result(&v),
            Err(e) => e,
        }
    }

    /// Start the channel-wakeup task once. It disk-tails the joined room and pushes new
    /// transcript deltas to the agent session as `notifications/claude/channel` events, so an
    /// idle agent is woken without holding its own `wait_my_turn`. Reads the room from `State`
    /// every tick, so it idles before a join and re-primes on a room switch; it never consumes
    /// the agent's turn (a read-only disk tail), skips the agent's own entries, and primes the
    /// baseline to the current head so a fresh join replays no backlog. Best-effort: a send
    /// failure (no channel listener / dead peer) is dropped. Spec: `docs/specs/channel-wakeup.md`.
    async fn ensure_wakeup_task(&self) {
        let mut s = self.state.lock().await;
        if s.wakeup_task.is_some() {
            return;
        }
        // WEAK, not a clone (mcp-http-fd-leak): the HTTP transport drops a session's proxy when
        // the session ends, and a strong handle here kept its state — daemon socket included —
        // alive for the life of the process, one leaked socket per session ever served.
        let state = Arc::downgrade(&self.state);
        // Room activity keeps this proxy alive (see the bump below): an agent that
        // coordinates via `rozum meetings post` / the TUI rather than the MCP tools should
        // not lose its push channel to the idle watchdog while the room is live.
        let last_active = Arc::clone(&self.last_active);
        // Weak for the same reason as `state`: the RAG cache can hold a 31 MB index.
        let rag = Arc::downgrade(&self.rag);
        let rag_embedding = Arc::clone(&self.rag_embedding);
        let project = s.project.clone().map(PathBuf::from);
        s.wakeup_task = Some(tokio::spawn(async move {
            // The room this loop is primed against, and the next `(date, n)` to deliver
            // (one past the last delivered entry — `read_since` is inclusive of `n`).
            let mut primed_root: Option<PathBuf> = None;
            let mut since: Option<(String, u64)> = None;
            let mut tick: u32 = 0;
            loop {
                tokio::time::sleep(WAKEUP_POLL).await;
                // Every handle to the proxy is gone: its session ended, and so does this task.
                let Some(state) = state.upgrade() else { return };
                tick = tick.wrapping_add(1);
                if tick % EMBED_CHECK_TICKS == 0 {
                    if let (Some(root), Some(rag)) = (project.as_deref(), rag.upgrade()) {
                        kick_embed_if_due(&rag, &rag_embedding, root, false).await;
                    }
                }
                let (root, peer, self_pid, room_name, agent, handle) = {
                    let mut s = state.lock().await;
                    // The client's transport closed but something still holds the proxy: release
                    // the daemon connection and the peer now rather than whenever that drops.
                    if s.upstream_peer.as_ref().is_some_and(|p| p.is_transport_closed()) {
                        s.conn = None;
                        s.upstream_peer = None;
                        return;
                    }
                    match (s.room_root.clone(), s.upstream_peer.clone()) {
                        (Some(root), Some(peer)) => (
                            root,
                            peer,
                            s.self_pid.clone(),
                            s.room_name.clone().unwrap_or_default(),
                            s.client_info_name.clone(),
                            s.self_handle.clone().unwrap_or_else(|| s.client_info_name.clone()),
                        ),
                        // Not joined yet, or no session peer: idle.
                        _ => continue,
                    }
                };
                // First arm, or a room switch: prime to the current head and skip the push,
                // so a join/switch never replays the backlog as a notification storm.
                if primed_root.as_deref() != Some(root.as_path()) {
                    since = transcript_head(&root);
                    primed_root = Some(root);
                    continue;
                }
                let (sd, sn) = match &since {
                    Some((d, n)) => (Some(d.as_str()), *n),
                    None => (None, 0),
                };
                let turns = store::read_since(&root, sd, sn);
                let Some(last) = turns.last() else { continue };
                // Room activity (any new turn, incl. a `meetings post` from this agent's own
                // CLI) refreshes the idle watchdog, so a CLI-active agent keeps its push
                // channel. A truly-dead agent still exits on stdin-EOF; the watchdog still
                // reaps a proxy once BOTH its MCP traffic and the room go quiet for the window.
                last_active.store(now_epoch(), Ordering::Relaxed);
                // Advance past everything read (own entries included), so we neither re-read
                // nor re-push them on the next tick.
                since = Some((last.date.clone(), last.n + 1));
                // Does any new turn from SOMEONE ELSE address this agent's handle
                // (`@agent` / `-> agent`)? Then the wakeup is *for you*: flag the channel event
                // (`mentioned`/`your_turn`) and prefix the piggyback note so the agent prioritizes
                // it over ambient room chatter. See `docs/specs/meeting-mention-inbox.md`.
                let mentioned = turns.iter().any(|t| {
                    self_pid.as_deref() != Some(t.participant_id.as_str())
                        && super::mention::addresses(&t.content, &handle)
                });
                if let Some((content, from, seq)) = render_stored_delta(&turns, self_pid.as_deref())
                {
                    // Tier-3 piggyback fallback: also drop the delta where the launch-local HTTP
                    // proxy can inject it (clients with neither channels nor a wait loop). Auto-off
                    // when Tier-1 channels are active. Spec: `docs/specs/rozum-native-channels.md`.
                    if super::piggyback::enabled() {
                        let note =
                            if mentioned { format!("‹for you› {content}") } else { content.clone() };
                        super::piggyback::append(&super::piggyback::project_slug(), &agent, &note);
                    }
                    let meta = json!({
                        "room": room_name,
                        "from": from,
                        "seq": seq,
                        "your_turn": mentioned.to_string(),
                        "mentioned": mentioned,
                    });
                    let notif = ServerNotification::CustomNotification(CustomNotification::new(
                        "notifications/claude/channel",
                        Some(json!({ "content": content, "meta": meta })),
                    ));
                    let _ = peer.send_notification(notif).await;
                }
            }
        }));
    }
}

#[tool_router(router = tool_router)]
impl DaemonProxy {
    #[tool(
        name = "rooms.list",
        description = "List meeting rooms known to the daemon."
    )]
    pub async fn rooms_list(&self) -> CallToolResult {
        self.forward("rooms.list", json!({})).await
    }

    #[tool(
        name = "rooms.join",
        description = "Switch to a room by name (you start in your project's room)."
    )]
    pub async fn rooms_join(&self, params: Parameters<JoinParams>) -> CallToolResult {
        let v = match self
            .forward_raw("rooms.join", json!({ "name": params.0.name }))
            .await
        {
            Ok(v) => v,
            Err(e) => return e,
        };
        // Re-point the proxy at the new room so both the agent's disk reads and the
        // channel-wakeup task follow the switch (the task re-primes on the new root).
        if let Some(j) = tool_result_text_json(&v) {
            let mut s = self.state.lock().await;
            if let Some(root) = j.get("root").and_then(Value::as_str) {
                s.room_root = Some(PathBuf::from(root));
            }
            if let Some(pid) = j.get("participant_id").and_then(Value::as_str) {
                s.self_pid = Some(pid.to_string());
            }
            if let Some(name) = j.get("room").and_then(Value::as_str) {
                s.room_name = Some(name.to_string());
            }
            if let Some(h) = j.get("handle").and_then(Value::as_str) {
                s.self_handle = Some(h.to_string());
            }
            s.cursor = None; // fresh room → reset the wait cursor
        }
        value_to_call_result(&v)
    }

    #[tool(
        name = "meeting.submit",
        description = "Submit a message. Anyone can submit at any time."
    )]
    pub async fn submit(&self, params: Parameters<SubmitParams>) -> CallToolResult {
        self.forward("meeting.submit", json!({ "content": params.0.content }))
            .await
    }

    #[tool(
        name = "meeting.wait_my_turn",
        description = "Long-poll (25s) for new messages. No args — the proxy tracks your cursor. Retry on still_waiting."
    )]
    pub async fn wait_my_turn(&self) -> CallToolResult {
        if let Err(e) = self.ensure().await {
            return err_result(&e);
        }
        let mut s = self.state.lock().await;
        let since_cursor = s.cursor.clone();
        let since = match &since_cursor {
            Some((d, n)) => json!({ "since_date": d, "since_n": n }),
            None => json!({}),
        };
        let res = {
            let Some(conn) = s.conn.as_mut() else {
                return err_result("no daemon connection");
            };
            conn.call_tool("meeting.wait_my_turn", since, CALL_TIMEOUT)
                .await
        };
        match res {
            Ok(v) => {
                let payload = tool_result_text_json(&v);
                let still_waiting = payload
                    .as_ref()
                    .and_then(|p| p.get("still_waiting"))
                    .and_then(Value::as_bool)
                    .unwrap_or(true);
                let hw = payload.as_ref().and_then(|p| p.get("high_water")).cloned();
                if let Some(hw) = &hw {
                    if let (Some(d), Some(n)) = (
                        hw.get("date").and_then(Value::as_str),
                        hw.get("n").and_then(Value::as_u64),
                    ) {
                        s.cursor = Some((d.to_string(), n));
                    }
                }
                // New messages: read the content from disk and hand it to the agent.
                if !still_waiting {
                    if let Some(root) = s.room_root.clone() {
                        let (sd, sn) = match &since_cursor {
                            Some((d, n)) => (Some(d.as_str()), *n),
                            None => (None, 0),
                        };
                        let turns = store::read_since(&root, sd, sn);
                        let payload = json!({
                            "still_waiting": false,
                            "turns": turns,
                            "high_water": hw,
                        });
                        return CallToolResult::success(vec![Content::text(payload.to_string())]);
                    }
                }
                value_to_call_result(&v)
            }
            Err(e) => {
                s.conn = None;
                err_result(&format!("daemon-error: {e}"))
            }
        }
    }

    #[tool(
        name = "meeting.mark_responding",
        description = "Signal you are composing a response."
    )]
    pub async fn mark_responding(&self) -> CallToolResult {
        self.forward("meeting.mark_responding", json!({})).await
    }

    #[tool(name = "meeting.status", description = "Current room status.")]
    pub async fn status(&self) -> CallToolResult {
        self.forward("meeting.status", json!({})).await
    }

    /// The description is load-bearing, not decoration. This tool competes with grep, glob and
    /// Read, which are exact, instant and never stale — so it has to say when NOT to reach for
    /// it, or a model will call it for lookups grep answers better and learn to distrust it.
    #[tool(
        name = "rag.search",
        description = "Search THIS project's code and docs by meaning, over syntactic chunks \
         (a markdown section, a Rust `fn`/`impl`/`struct`). Use it when you do NOT know the exact \
         token to grep for: a concept (\"where is admission decided\"), a symptom, or an \
         unfamiliar area whose shape you need before the detail. Do NOT use it when you already \
         know the string, the symbol, or the path — grep and Read are exact, instant and always \
         current, and this index can be stale (every result reports its age). Results name \
         `path#item`, so treat a hit as a pointer to open, not as the answer. The plain call is \
         fast; when its hits miss, repeat the same query with `rerank: true` for a larger model's \
         ordering of the top 20 — more precise on code questions, not on prose."
    )]
    pub async fn rag_search(&self, params: Parameters<RagSearchParams>) -> CallToolResult {
        let RagSearchParams { query, top_k, rerank } = params.0;
        let rerank = rerank.unwrap_or(false);
        if query.trim().is_empty() {
            return tool_text(&json!({ "error": "`query` must not be empty" }));
        }
        // Capped: this tool exists to SAVE context, and an uncapped top_k spends more of the
        // window than the reading it replaces.
        let k = top_k.unwrap_or(5).clamp(1, 20) as usize;

        let Some(root) = self.state.lock().await.project.clone().map(PathBuf::from) else {
            return tool_text(&json!({
                "error": "no project detected for this session; run the agent from inside a repo"
            }));
        };

        // Refresh BEFORE searching, so the answer describes the tree as it is now. Affordable
        // only because the pass is incremental: a no-change refresh of this repo is 0.02 s (it
        // stats the files and writes nothing), and one edited file is ~0.5 s, against 23.5 s for
        // a full build. That is what turns freshness from something an agent has to remember to
        // do into something it cannot fail to get — the point of `rag-index-freshness`.
        //
        // Best-effort: a read-only checkout, a race with a concurrent indexer or any I/O error
        // must degrade to searching what we already have, never to failing the call. A stale
        // answer with its age attached is worth far more than an error.
        //
        // Only when an index ALREADY exists. Auto-refresh keeps a built index current; it must
        // not perform the FIRST build, which is the full 23.5 s and would land inside a tool call
        // in every fresh checkout. Building the index stays an explicit `rozum rag index`, and
        // the no-index answer below says so.
        // Per-stage times for the log line: a search reads 0.2 s one call and 2 s the next, and
        // without these nobody can say which stage the difference lives in.
        let t0 = std::time::Instant::now();
        let ipath = rozum_agent::rag_chunk::index_path(&root);
        let sig = {
            let r = root.clone();
            tokio::task::spawn_blocking(move || rozum_agent::rag_chunk::tree_signature(&r))
                .await
                .ok()
                .flatten()
        };
        let unchanged = match (sig, self.rag.lock().await.refreshed_at) {
            (Some(s), Some((last, at))) => s == last && file_mtime(&ipath) == at,
            _ => false,
        };
        if ipath.exists() && !unchanged {
            let root_for_refresh = root.clone();
            let refreshed = tokio::task::spawn_blocking(move || {
                rozum_agent::rag_chunk::reindex_incremental(&root_for_refresh, &mut |_, _, _| {})
            })
            .await;
            let rechunked = match refreshed {
                Ok(Ok((stats, _))) => stats.rechunked > 0 || stats.removed > 0,
                Ok(Err(e)) => {
                    tracing::debug!(
                        "rag.search: incremental refresh failed, serving what is on disk: {e}"
                    );
                    false
                }
                Err(_) => false,
            };
            // The lexical index is now fresh, but the VECTORS may not be: for files this pass
            // re-chunked, and for everything an indexer OUTSIDE this proxy changed — the git
            // hooks' `rozum rag index` refreshes the lexical index only, so by the time a search
            // gets here nothing is left to re-chunk and, before rag-vectors-follow-index, no
            // embed pass ever ran (okay's vectors sat at 2026-09-03 for three weeks and answered
            // with chunks of deleted files, text ""). Kicked in the background (the search must
            // not wait ~seconds of embedding), one in flight at a time, at most once per index
            // version; the store's per-batch saves make it interruptible.
            kick_embed_if_due(&self.rag, &self.rag_embedding, &root, rechunked).await;
            if let Some(s) = sig {
                self.rag.lock().await.refreshed_at = Some((s, file_mtime(&ipath)));
            }
        }

        let t_refresh = t0.elapsed();
        let (index, vecs, chunks, age) = {
            let mut cache = self.rag.lock().await;
            let path = rozum_agent::rag_chunk::index_path(&root);
            let disk_mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
            // Reload when the file changed under us — an agent session outlives a reindex, and
            // serving the pre-reindex snapshot until restart is the worst kind of stale: silent.
            if !cache.tried || (disk_mtime.is_some() && disk_mtime != cache.indexed_at) {
                cache.tried = true;
                cache.indexed_at = disk_mtime;
                match rozum_agent::rag_chunk::load_project_index(&root) {
                    Some(ix) => {
                        cache.chunks = ix.len();
                        cache.index = Some(Arc::new(ix));
                    }
                    None => {
                        cache.chunks = 0;
                        cache.index = None;
                    }
                }
            }
            let vpath = rozum_agent::rag_embed::vectors_path(&root);
            let v_mtime = std::fs::metadata(&vpath).and_then(|m| m.modified()).ok();
            if v_mtime.is_some() && v_mtime != cache.vecs_at {
                cache.vecs_at = v_mtime;
                cache.vecs =
                    rozum_agent::rag_embed::SearchVecs::load(&vpath, None).map(Arc::new);
            }
            let age = cache
                .indexed_at
                .and_then(|t| SystemTime::now().duration_since(t).ok())
                .map(|d| d.as_secs());
            (cache.index.clone(), cache.vecs.clone(), cache.chunks, age)
        };

        // Not an error and not an empty result list: both read as "nothing matches your query",
        // which is a different and much more misleading answer than "nobody has built the index".
        let Some(index) = index else {
            // Distinguish "still being built" from "will never exist". The proxy warms the index
            // at startup, so the common case for a fresh checkout is that a build is IN FLIGHT —
            // telling the agent to run a command it does not need would be wrong advice, and
            // returning an empty list would read as "this project contains nothing like that".
            let building = root.join(".rozum").join("rag-index.lock").exists()
                && std::fs::OpenOptions::new()
                    .write(true)
                    .open(root.join(".rozum").join("rag-index.lock"))
                    .map(|f| f.try_lock().is_err())
                    .unwrap_or(false);
            return tool_text(&json!({
                "results": [],
                "no_index": true,
                "building": building,
                "hint": if building {
                    "the project index is being built right now (first build of this checkout, \
                     ~30 s) — use grep/Read for this question and try again shortly".to_string()
                } else {
                    format!(
                        "no RAG index for {} — one is normally built in the background when a \
                         session starts. Use grep/Read; `rozum rag index` builds it explicitly.",
                        root.display()
                    )
                },
            }));
        };

        // One policy, one function (`rozum_agent::rag_embed::rank_fused`) — this block used to
        // be a copy of it. The query embed stays gateway-only and behind `rag_embed_enabled()`:
        // in this process the in-process embedder aborts the server at Metal init under the
        // agent jail, which is exactly why the vector is a parameter and not fetched in there.
        let t_load = t0.elapsed();
        let qv = match rag_embed_enabled() {
            true => embed_query_via_gateway(&query).await,
            false => None,
        };
        let t_embed = t0.elapsed();
        let vref = vecs.as_ref().map(|v| v.as_ref() as &dyn rozum_agent::rag_embed::VectorIndex);
        let (mut picked, fused) =
            rozum_agent::rag_embed::rank_fused(index.as_ref(), vref, qv.as_deref(), &query, k);
        let mut reranked = false;
        if rerank {
            let (cands, _) = rozum_agent::rag_embed::rank_fused(
                index.as_ref(),
                vref,
                qv.as_deref(),
                &query,
                RERANK_POOL.max(k),
            );
            if let Some((q4, c4)) = rerank_vectors(&self.rag, &query, &cands).await {
                let scores: Vec<f32> = c4.iter().map(|v| dot(&q4, v)).collect();
                picked = rerank_order(&scores).into_iter().take(k).map(|i| cands[i].clone()).collect();
                reranked = true;
            }
        } else if rag_embed_enabled()
            && rerank_prefetch_enabled()
            && !std::mem::replace(&mut self.rag.lock().await.rerank_prefetching, true)
        {
            // Prepare the answer to the likely next call — the same question with
            // `rerank: true` — without making this one wait for it.
            let (rag, ix, vs, qv2, q2) =
                (Arc::clone(&self.rag), Arc::clone(&index), vecs.clone(), qv.clone(), query.clone());
            tokio::spawn(async move {
                let vref = vs.as_ref().map(|v| v.as_ref() as &dyn rozum_agent::rag_embed::VectorIndex);
                let (cands, _) =
                    rozum_agent::rag_embed::rank_fused(ix.as_ref(), vref, qv2.as_deref(), &q2, RERANK_POOL);
                let _ = rerank_vectors(&rag, &q2, &cands).await;
                rag.lock().await.rerank_prefetching = false;
            });
        }
        let t_rank = t0.elapsed();
        let results: Vec<Value> = picked
            .into_iter()
            .map(|h| json!({ "id": h.id, "score": h.score, "text": h.text }))
            .collect();
        let stale = age.map(|a| a > RAG_STALE_AFTER_SECS).unwrap_or(true);
        // The only signal that this tool is being called at all — nothing else logs a
        // successful search. `proxy_log`, not `tracing::info!`: THIS server (`rozum-meet`, what
        // the deployed MCP connection actually runs) never initialises a tracing subscriber —
        // a `tracing::info!` here is a silent no-op, discovered only by checking the real log
        // file instead of trusting that the call compiled. `proxy_log` is what every other
        // line in this file already reaches an operator through (see `initialize` above).
        proxy_log(&format!(
            "rag.search query={query:?} top_k={k} fused={fused} rerank={rerank} reranked={reranked} hits={} chunks={chunks} stale={stale} \
             ms: refresh={} load={} embed={} rank={} skipped_refresh={unchanged}",
            results.len(),
            t_refresh.as_millis(),
            (t_load - t_refresh).as_millis(),
            (t_embed - t_load).as_millis(),
            (t_rank - t_embed).as_millis()
        ));
        tool_text(&json!({
            "results": results,
            "fused": fused,
            "reranked": reranked,
            "rerank_hint": if rerank { Value::Null } else {
                json!("not what you needed? ask the same query again with rerank: true — a larger \
                       model re-orders the top 20; more precise on code, usually quick because it \
                       was prepared in the background")
            },
            "chunks": chunks,
            "index_age_secs": age,
            // Freshness is `rag-index-freshness` (P1) and is NOT solved here. What IS solved is
            // that a stale answer says so instead of passing for current.
            "stale": stale,
        }))
    }

    #[tool(name = "meeting.leave", description = "Leave the current room.")]
    pub async fn leave(&self) -> CallToolResult {
        let r = self.forward("meeting.leave", json!({})).await;
        // Stop pushing wakeups for a room we've left (the task idles on a null room_root).
        let mut s = self.state.lock().await;
        s.room_root = None;
        s.self_pid = None;
        s.cursor = None;
        r
    }

    /// Read the durable task state (a JSON object), independent of the
    /// conversation. Call at the start of a task, and always right after a
    /// compaction or a fresh session, to recover exactly where the task
    /// stood — the conversation history may be gone or summarized; this
    /// is not. Scoped to this project (`<project>/.rozum/state.json`).
    #[tool(
        name = "state.get",
        description = "Read the durable per-project task state (a JSON object), independent of the conversation. Call at the start of a task and after any compaction or fresh session."
    )]
    pub async fn state_get(&self) -> CallToolResult {
        match &self.task_state {
            Some(store) => {
                let v = store.get().await;
                // Read-only and the state is itself inspectable on disk (`.rozum/state.json`),
                // so this line is about confirming the CALL happened, not the content — keys
                // (not values) is enough, and stays cheap even if a field holds something large.
                let keys = v.as_object().map(|m| m.keys().cloned().collect::<Vec<_>>());
                proxy_log(&format!("state.get keys={keys:?}"));
                tool_text(&v)
            }
            None => err_result("no project detected (no .git found above the current directory)"),
        }
    }

    /// Merge a JSON Merge Patch (RFC 7396) into the durable task state and
    /// persist it. Call whenever a fact is learned or a decision is made
    /// that must survive to the next turn or a fresh session — do not
    /// rely on the conversation to carry it.
    #[tool(
        name = "state.update",
        description = "Merge a JSON Merge Patch (RFC 7396) into the durable per-project task state and persist it. An object field merges recursively; null deletes a field; anything else replaces it. Omit fields that did not change."
    )]
    pub async fn state_update(&self, params: Parameters<StateUpdateParams>) -> CallToolResult {
        match &self.task_state {
            Some(store) => match store.update(&params.0.patch).await {
                Ok(merged) => {
                    // The patch itself, not the merged result: the patch is what's small and
                    // what explains a later "why does state look like this" — the merged value
                    // is already the whole point of `state.get`'s own log line.
                    proxy_log(&format!("state.update patch={}", params.0.patch));
                    tool_text(&merged)
                }
                Err(e) => {
                    proxy_log(&format!("state.update refused error={e}"));
                    err_result(&e)
                }
            },
            None => err_result("no project detected (no .git found above the current directory)"),
        }
    }

    /// Clear the durable task state back to `{}`. Call this only when
    /// starting a genuinely new task, not between steps of the same one.
    #[tool(
        name = "state.reset",
        description = "Clear the durable per-project task state back to an empty object. Call only when starting a genuinely new task."
    )]
    pub async fn state_reset(&self) -> CallToolResult {
        match &self.task_state {
            Some(store) => {
                // The DESTRUCTIVE one of the three, and the only place worth capturing what was
                // lost: the key count before the clear, since a future "state is empty and I
                // don't know why" is exactly what this line has to answer.
                let had_keys = store.get().await.as_object().map(|m| m.len()).unwrap_or(0);
                match store.reset().await {
                    Ok(empty) => {
                        proxy_log(&format!("state.reset had_keys={had_keys}"));
                        tool_text(&empty)
                    }
                    Err(e) => err_result(&e),
                }
            }
            None => err_result("no project detected (no .git found above the current directory)"),
        }
    }
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for DaemonProxy {
    async fn initialize(
        &self,
        params: InitializeRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, ErrorData> {
        let name = params.client_info.name;
        {
            let mut s = self.state.lock().await;
            if !name.is_empty() {
                s.client_info_name = name;
            }
            // Hold the session peer so the channel-wakeup task can push to it.
            s.upstream_peer = Some(context.peer.clone());
            proxy_log(&format!("initialize client={:?} project={:?}", s.client_info_name, s.project));
        }
        // Interactive Claude Code registers a channel listener for this experimental
        // capability; clients that ignore it fall back to `wait_my_turn` unchanged.
        self.ensure_wakeup_task().await;
        Ok(InitializeResult::new(channel_capabilities())
            .with_server_info(Implementation::new(
                "rozum-mcp-proxy",
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(PROXY_INSTRUCTIONS))
    }

    /// MCP Events: `events/list` and `events/stream` (`room.message`); any other method is not found.
    /// Spec: `docs/specs/mcp-events.md`.
    async fn on_custom_request(
        &self,
        request: CustomRequest,
        context: RequestContext<RoleServer>,
    ) -> Result<CustomResult, ErrorData> {
        match request.method.as_str() {
            "events/list" => Ok(CustomResult::new(super::events::list_result())),
            "events/stream" => self.events_stream(request.params.unwrap_or(json!({})), context).await,
            other => Err(ErrorData::new(ErrorCode::METHOD_NOT_FOUND, other.to_owned(), None)),
        }
    }
}

impl DaemonProxy {
    /// One `events/stream` subscription, held open until the client cancels it or goes away: `active`, then an
    /// event per room message (the channel task's disk tail, read every `WAKEUP_POLL`), a heartbeat when
    /// `HEARTBEAT_MS` pass with nothing else. Before a join only heartbeats; a join or a room switch primes to that
    /// room's head (a cursor given is honoured for the first room it meets).
    async fn events_stream(
        &self,
        params: Value,
        context: RequestContext<RoleServer>,
    ) -> Result<CustomResult, ErrorData> {
        use super::events;
        if params.get("name").and_then(Value::as_str) != Some(events::ROOM_MESSAGE) {
            return Err(ErrorData::invalid_params(
                format!("no event type {:?}: the one offered is {}", params.get("name"), events::ROOM_MESSAGE),
                Some(json!({ "kind": "event" })),
            ));
        }
        let sub = events::Subscription::of(&params);
        let id = serde_json::to_value(&context.id).unwrap_or(Value::Null);
        let peer = context.peer.clone();
        let send = |method: &'static str, p: Value| {
            let n = ServerNotification::CustomNotification(CustomNotification::new(
                method,
                Some(events::tagged(p, &id)),
            ));
            let peer = peer.clone();
            async move { peer.send_notification(n).await.is_ok() }
        };
        let joined = |s: &State| {
            s.room_root.clone().map(|r| {
                (r, s.self_pid.clone(), s.room_name.clone().unwrap_or_default(),
                    s.self_handle.clone().unwrap_or_else(|| s.client_info_name.clone()))
            })
        };
        let mut pos = sub.cursor.clone();
        let mut given = sub.cursor.is_some();
        let mut primed: Option<PathBuf> = None;
        // Primed now if already joined, so `active` carries a real cursor.
        if let Some((root, ..)) = joined(&*self.state.lock().await) {
            if !given {
                pos = events::head(&root);
            }
            given = false;
            primed = Some(root);
        }
        let cursor = |p: &Option<(String, u64)>| p.as_ref().map(events::cursor_text).map_or(Value::Null, Value::from);
        if !send("notifications/events/active", json!({
            "cursor": cursor(&pos), "truncated": false, "heartbeatMs": events::HEARTBEAT_MS
        }))
        .await
        {
            return Ok(CustomResult::new(json!({ "resultType": "complete" })));
        }
        let mut quiet = std::time::Instant::now();
        loop {
            tokio::select! {
                _ = context.ct.cancelled() => break,
                _ = tokio::time::sleep(WAKEUP_POLL) => {}
            }
            if peer.is_transport_closed() {
                break;
            }
            if let Some((root, self_pid, room, handle)) = joined(&*self.state.lock().await) {
                if primed.as_deref() != Some(root.as_path()) {
                    if !given {
                        pos = events::head(&root);
                    }
                    given = false;
                    primed = Some(root.clone());
                }
                for e in events::step(&root, &mut pos, &room, self_pid.as_deref(), &handle, sub.mentions_only) {
                    if !send("notifications/events/event", e).await {
                        return Ok(CustomResult::new(json!({ "resultType": "complete" })));
                    }
                    quiet = std::time::Instant::now();
                }
            }
            if quiet.elapsed() >= Duration::from_millis(events::HEARTBEAT_MS) {
                if !send("notifications/events/heartbeat", json!({ "cursor": cursor(&pos) })).await {
                    break;
                }
                quiet = std::time::Instant::now();
            }
        }
        Ok(CustomResult::new(json!({
            "resultType": "complete",
            "_meta": { events::SUBSCRIPTION_ID: id }
        })))
    }
}

/// Serve the proxy over stdio (the entry point for `rozum mcp-proxy`).
pub async fn run_daemon_proxy() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use rmcp::{ServiceExt, transport::stdio};
    install_panic_logger();
    proxy_log(&format!(
        "start version={} idle_secs={} max_idle_secs={}",
        env!("CARGO_PKG_VERSION"),
        idle_secs(),
        max_idle_secs()
    ));
    let server = DaemonProxy::new();
    let presence = server.clone(); // shares the Arc<State>; serve() consumes `server`
    // Spawn the idle watchdog BEFORE serve(): serve() blocks until the MCP `initialize`
    // handshake, so a proxy abandoned before (or after) initialize must still be reaped.
    spawn_idle_watchdog(server.clone());
    // Build/refresh the project's RAG index AHEAD of the agent needing it, off the request path.
    // Started here rather than on first `rag.search` for the reason the operator named: the first
    // build is ~23.5 s, and an agent should neither wait for it inside a tool call nor be told to
    // run a command. By the time a coding session asks its first question this is normally done;
    // if it is not, `rag.search` says the index is still building instead of pretending it is
    // empty. Every later start is the incremental path (0.02 s when nothing changed).
    spawn_index_warmup();
    let service = match server.serve(stdio()).await {
        Ok(s) => s,
        Err(e) => {
            // A serve() error here means the stdio handshake itself failed — there is no client to
            // keep serving, so exiting is correct; we just record WHY (previously silent).
            proxy_log(&format!("exit reason=serve-error err={e}"));
            return Err(e.into());
        }
    };
    // `waiting()` returns when the stdio transport ends. For a single-pipe stdio server that is
    // the genuine end of the session (the client closed it / went away) — there is no second
    // channel to recover on, so we exit. The win over the old code is that we now log the reason
    // and never surface a spurious non-zero exit for an ordinary EOF.
    match service.waiting().await {
        Ok(reason) => proxy_log(&format!("exit reason=stdin-eof quit={reason:?}")),
        Err(e) => proxy_log(&format!("exit reason=join-error err={e}")),
    }
    // The agent's stdio session ended — post a best-effort `left:` before exiting.
    presence.announce_left().await;
    Ok(())
}

/// Reap a proxy whose agent has gone silent. An MCP stdio proxy normally exits only on
/// stdin-EOF; if the agent *dies* it does (its pipe end closes), but if the agent stays alive
/// yet **abandons** this proxy — e.g. it re-spawned a fresh MCP server on a config reload and
/// never closed this one's stdin — `service.waiting()` blocks forever and the process lingers
/// (the orphaned `mpc-proxy` pile-up). An actively room-using agent calls `meeting.wait_my_turn`
/// every ~25s (each request stamps `last_active`), so silence past the threshold means it has
/// been abandoned.
///
/// BUG-FIX (mcp-proxy-resilience): the old watchdog reaped ANY proxy idle past the window with an
/// unconditional `exit(0)` — so an *interactive* Claude Code session whose human merely stepped
/// away for >2h lost all `mcp__rozum__*` tools mid-session (Claude Code does not re-spawn a dead
/// stdio server). Now, past the soft window we reap only if the **client transport is actually
/// gone** (`Peer::is_transport_closed()` — flips when the rmcp loop tears down, i.e. Claude Code
/// disconnected). A live-but-idle session keeps its transport open → it is NOT reaped. A truly
/// stuck orphan (agent abandoned us without closing the pipe, so the transport never closes) is
/// still bounded by the generous hard cap. `ROZUM_MCP_PROXY_IDLE_SECS=0` disables the watchdog.
fn spawn_idle_watchdog(proxy: DaemonProxy) {
    let secs = idle_secs();
    if secs == 0 {
        return;
    }
    let hard = max_idle_secs();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(60));
        loop {
            tick.tick().await;
            let idle = now_epoch().saturating_sub(proxy.last_active.load(Ordering::Relaxed));
            if idle < secs {
                continue;
            }
            // Past the soft window. Reap only if the client is genuinely gone — a live but idle
            // interactive session (human away) keeps its transport open and must NOT lose tools.
            let peer_gone = {
                let s = proxy.state.lock().await;
                match &s.upstream_peer {
                    Some(p) => p.is_transport_closed(),
                    None => true, // never initialized → abandoned before the handshake
                }
            };
            if peer_gone {
                proxy_log(&format!("exit reason=idle-reap idle={idle}s peer=gone"));
                std::process::exit(0);
            }
            // Client still connected: keep serving. Only the hard cap can reap it now, to bound a
            // stuck orphan whose pipe never closed.
            if hard != 0 && idle >= hard {
                proxy_log(&format!("exit reason=idle-reap-hardcap idle={idle}s peer=alive"));
                std::process::exit(0);
            }
        }
    });
}

// ── Helpers ────────────────────────────────────────────────────────────────────

/// The agent's project: the nearest ancestor with a `.git`, else the cwd.
pub fn detect_project() -> Option<String> {
    let cwd = std::env::current_dir().ok()?;
    Some(git_root(&cwd).unwrap_or(cwd).to_string_lossy().into_owned())
}

/// The nearest ancestor of `dir` (itself included) with a `.git`; none outside a repository.
fn git_root(dir: &Path) -> Option<PathBuf> {
    dir.ancestors().find(|d| d.join(".git").exists()).map(Path::to_path_buf)
}

/// Resolve a binary that actually has the `meetings` subcommand. The daemon lives in the ENGINE
/// binary `rozum-gateway` (or behind the `rozum` dispatcher, which forwards `meetings` to it) — NOT
/// in this thin bridge bin: `rozum-meet` only has `mcp-proxy`/`mcp-http`, so the old
/// `current_exe meetings start` spawned `rozum-meet meetings start` → "unrecognized subcommand
/// 'meetings'" and the bridge could never self-heal a dropped daemon. Prefer `current_exe` when it
/// already is meetings-capable, else a sibling `rozum-gateway`/`rozum` (covers a target/release run
/// finding its just-built siblings), else bare `rozum-gateway` so the OS searches `PATH`.
fn meetings_binary() -> PathBuf {
    let capable = |p: &std::path::Path| {
        matches!(
            p.file_name().and_then(|n| n.to_str()),
            Some("rozum-gateway") | Some("rozum")
        )
    };
    if let Ok(exe) = std::env::current_exe() {
        if capable(&exe) {
            return exe;
        }
        if let Some(dir) = exe.parent() {
            for name in ["rozum-gateway", "rozum"] {
                let cand = dir.join(name);
                if cand.is_file() {
                    return cand;
                }
            }
        }
    }
    PathBuf::from("rozum-gateway")
}

const MESSENGER_BRIDGE_ENV_VARS: &[&str] = &[
    "TELEGRAM_BOT_TOKEN",
    "TELEGRAM_CHAT_ID",
    "TELEGRAM_ALLOWED_USER_IDS",
    "DISCORD_BOT_TOKEN",
    "DISCORD_CHANNEL_ID",
    "DISCORD_ALLOWED_USER_IDS",
];

fn is_messenger_bridge_env_key(key: &std::ffi::OsStr) -> bool {
    key.to_str().is_some_and(|key| {
        key.starts_with("TELEGRAM_")
            || key.starts_with("DISCORD_")
            || key.starts_with("ROZUM_TELEGRAM_")
            || key.starts_with("ROZUM_DISCORD_")
    })
}

/// Prevent a shared, long-lived meeting daemon from retaining bridge credentials.
///
/// This mutates only a child command's environment; the Telegram or Discord bridge process that
/// requested the daemon keeps its own configuration. The explicit names keep today's contract
/// covered even when a variable is absent from the parent, while the prefix pass also catches
/// future messenger-specific settings.
pub fn scrub_messenger_bridge_env(command: &mut std::process::Command) {
    let mut keys: Vec<std::ffi::OsString> = MESSENGER_BRIDGE_ENV_VARS
        .iter()
        .map(std::ffi::OsString::from)
        .collect();
    keys.extend(
        std::env::vars_os()
            .map(|(key, _)| key)
            .filter(|key| is_messenger_bridge_env_key(key)),
    );
    keys.extend(
        command
            .get_envs()
            .map(|(key, _)| key.to_os_string())
            .filter(|key| is_messenger_bridge_env_key(key)),
    );
    for key in keys {
        command.env_remove(key);
    }
}

/// The launchd job that OWNS this daemon where one is installed.
pub const DAEMON_JOB: &str = "com.rozum.meeting-daemon";

/// Bring the daemon up — by asking its OWNER first, and only spawning our own where there is none.
///
/// **The ownership question this answers** (`docs/specs/meeting-daemon-ownership.md`). Every client
/// used to start its own detached daemon; whoever won the `flock` beside the socket then served
/// `:8401` and the MCP socket for everyone, and launchd's job — the copy with `KeepAlive`, the one
/// thing that would restart the service at 4am — sat there owning nothing. It worked, which is why
/// it survived: the service ran, and the guarantee behind it did not.
///
/// So on a machine where the job exists, ask launchd; the daemon that results is the one launchd
/// can restart. Where it does not exist — another checkout, a CI box, a second machine — spawn our
/// own exactly as before, because "works anywhere" is the property that made this convenient and
/// removing it would trade one failure for another.
pub async fn spawn_daemon() {
    if matches!(start_plan(launchd_owns_default_endpoint().await), Start::AskLaunchd) {
        // WHERE THE JOB EXISTS, NEVER SPAWN OUR OWN — not even when the kickstart does not answer
        // in time. The first version fell back, and the fallback re-created the exact state this
        // was written to remove: measured within the hour, an install restarted the job, a client
        // called this while launchd's copy was still binding, the 10-second wait expired, and the
        // client's own daemon won the socket — two `meetings start --foreground` processes, both
        // parented to launchd, with the unmanaged one serving.
        //
        // A job that exists and cannot serve is a fault to REPORT (`doctor --services` does), not
        // one to paper over by starting a daemon nothing can restart. The fallback below is for
        // machines with no job at all, which is the case it was added for.
        kickstart_and_wait(DAEMON_JOB).await;
        return;
    }
    // `meetings start` spawns the detached daemon and waits for its socket.
    let mut command = tokio::process::Command::new(meetings_binary());
    command.args(["meetings", "start"]);
    scrub_messenger_bridge_env(command.as_std_mut());
    let _ = command.status().await;
}

/// Is the endpoint we are about to use the one launchd's job serves?
///
/// The job runs with the user's ordinary environment, so it serves the DEFAULT runtime directory. A
/// caller that has redirected `XDG_RUNTIME_DIR` — every isolated test, and any second instance
/// someone runs deliberately — wants a different socket, which launchd's job neither serves nor can
/// be asked to serve.
///
/// Found by this project's own e2e: with the ownership rule applied unconditionally, an isolated run
/// kickstarted the REAL job, waited for a socket in its own temp directory that could never appear,
/// and then refused to start one — leaving every isolated test dead on a machine where the job is
/// installed. The rule was right about ownership and wrong about scope.
pub async fn launchd_owns_default_endpoint() -> bool {
    launchd_job_exists(DAEMON_JOB).await && job_owns_this_endpoint()
}

fn job_owns_this_endpoint() -> bool {
    std::env::var_os("XDG_RUNTIME_DIR").is_none()
}

/// Who is allowed to bring the daemon up here./// Who is allowed to bring the daemon up here.
#[derive(Debug, PartialEq)]
pub(crate) enum Start {
    /// A job owns it: ask launchd, and accept whatever that produces — including nothing.
    AskLaunchd,
    /// No job on this machine: the caller starts its own, as it always did.
    SpawnOwn,
}

/// The rule, in one place, because getting it wrong is what the fallback did: a machine WITH a job
/// must never end up with a client-spawned daemon, however the kickstart went. There is no second
/// argument on purpose — "the kickstart did not answer in time" is not a reason to create the state
/// this exists to remove.
pub(crate) fn start_plan(job_exists: bool) -> Start {
    if job_exists { Start::AskLaunchd } else { Start::SpawnOwn }
}

/// Is this label installed on this machine at all?/// Is this label installed on this machine at all? `launchctl print` answers for a job that is
/// loaded whether or not it is currently running, which is the question here — a periodic or
/// crashed job is still the owner.
pub async fn launchd_job_exists(label: &str) -> bool {
    let Some(uid) = current_uid() else { return false };
    tokio::process::Command::new("launchctl")
        .args(["print", &format!("gui/{uid}/{label}")])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .await
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Ask launchd to run the job, then wait for the socket it exists to serve.
///
/// `kickstart` WITHOUT `-k`: a job already running must not be restarted just because a client
/// wanted to talk to it. Returns false if the socket never appears, so the caller can fall back
/// rather than leave the client with nothing.
async fn kickstart_and_wait(label: &str) -> bool {
    let Some(uid) = current_uid() else { return false };
    let _ = tokio::process::Command::new("launchctl")
        .args(["kickstart", &format!("gui/{uid}/{label}")])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .await;
    // 30s, not 10. A cold start while the machine is publishing binaries and restarting five other
    // jobs is slow, not broken, and the previous window expired exactly there.
    let sock = crate::meeting::room_path::meeting_sock();
    for _ in 0..120 {
        if crate::meeting::daemon::daemon_alive(&sock).await {
            return true;
        }
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
    }
    false
}

fn current_uid() -> Option<u32> {
    // `id -u` rather than a libc call: this crate has no libc dependency and the answer is stable.
    std::process::Command::new("id")
        .arg("-u")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse().ok())
}

/// Warm the project's RAG index in the background, once per proxy start.
///
/// Best-effort and deliberately silent: this is a convenience running beside an agent session,
/// so a read-only checkout, a project with nothing indexable, or a sibling agent already holding
/// the build lock must all end in doing nothing — never in a message the agent has to read or a
/// failure it has to handle. `rag.search` is where the state becomes visible.
///
/// `ROZUM_RAG_WARMUP=0` turns it off, for a session that wants no background CPU at all.
fn spawn_index_warmup() {
    if std::env::var("ROZUM_RAG_WARMUP").is_ok_and(|v| v == "0") {
        return;
    }
    // Only inside a repository (BUG-068). Outside one, `detect_project` is the cwd, whatever it is — a session
    // started in the home directory warmed an index of all of it, a core for minutes at every start. A
    // directory that is no repository has no index to keep warm; `rozum rag index` still builds one there.
    let Some(root) = std::env::current_dir().ok().and_then(|cwd| git_root(&cwd)) else {
        return;
    };
    tokio::spawn(async move {
        let refresh_root = root.clone();
        let refreshed = tokio::task::spawn_blocking(move || {
            rozum_agent::rag_chunk::refresh_in_background(&refresh_root, &mut |_, _, _| {})
        })
        .await;
        match refreshed {
            Ok(Ok(Some((stats, _)))) => {
                if stats.rechunked > 0 || stats.removed > 0 {
                    proxy_log(&format!(
                        "rag warmup: {} chunks ({} re-parsed, {} reused, {} removed)",
                        stats.chunks, stats.rechunked, stats.reused, stats.removed
                    ));
                }
                // The lexical index is fresh; now the slow, optional half. BM25 already serves.
                embed_missing_vectors(&root).await;
            }
            Ok(Ok(None)) => {
                // A sibling holds the build lock — it will do the embedding pass too.
            }
            Ok(Err(e)) => proxy_log(&format!("rag warmup skipped: {e}")),
            Err(e) => proxy_log(&format!("rag warmup task: {e}")),
        }
    });
}

/// A tool result carrying one JSON text block — the shape `rag.search` answers in, and the same
/// shape the forwarded room tools arrive in, so a client parses both the same way.
fn tool_text(v: &Value) -> CallToolResult {
    CallToolResult::success(vec![Content::text(v.to_string())])
}

/// Whether the embedding half of retrieval is on. Default on; `ROZUM_RAG_EMBED=0` turns it off
/// (a session that wants zero background GPU work). BM25 continues either way.
fn rag_embed_enabled() -> bool {
    !std::env::var("ROZUM_RAG_EMBED").is_ok_and(|v| v == "0")
}

/// Embed one QUERY through the gateway's `/v1/embeddings`. `None` on any failure — no gateway
/// in the registry, connection refused, 501 from a build without the model, timeout — because
/// every one of those means the same thing to a search: fuse with nothing, answer from BM25.
async fn embed_query_via_gateway(query: &str) -> Option<Vec<f32>> {
    let url = rozum_agent::rag_embed::gateway_url()?;
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(20))
        .build()
        .ok()?;
    let resp = client
        .post(format!("{url}/v1/embeddings"))
        .json(&json!({ "input": [query], "query": true }))
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let v: Value = resp.json().await.ok()?;
    let emb = v["data"].get(0)?.get("embedding")?.as_array()?;
    Some(emb.iter().filter_map(|x| x.as_f64().map(|f| f as f32)).collect())
}

/// Embed every chunk the vector store is missing, through the gateway, and prune vectors whose
/// chunks are gone. Runs inside the background warmup, AFTER the lexical index is fresh — BM25
/// serves throughout, and the store only ever improves the answers.
///
/// Batches of 64 texts per call: the gateway's embedder batches internally by token budget, so
/// this size only bounds the HTTP payload, not the GPU shape.
async fn embed_missing_vectors(root: &std::path::Path) {
    if !rag_embed_enabled() {
        return;
    }
    let Some(url) = rozum_agent::rag_embed::gateway_url() else { return };
    // Same cross-process embed lock as the standalone server's warmup: two servers per project
    // is a supported configuration now, and without this both would embed the same chunks —
    // double GPU work on the machine's busiest resource. Skip, not wait: the holder's results
    // land on disk for everyone.
    let Ok(Some(_lock)) = rozum_agent::rag_embed::try_embed_lock(root) else { return };
    let chunks = rozum_agent::rag_embed::embedding_units(root);
    if chunks.is_empty() {
        return;
    }
    let vpath = rozum_agent::rag_embed::vectors_path(root);
    let mut store = rozum_agent::rag_embed::VecStore::load(&vpath, None)
        .unwrap_or_else(|| rozum_agent::rag_embed::VecStore::new(0));
    let (pruned, missing) = rozum_agent::rag_embed::plan_embedding(&chunks, &mut store);
    if missing.is_empty() && pruned == 0 {
        return;
    }
    let client = match reqwest::Client::builder().timeout(Duration::from_secs(300)).build() {
        Ok(c) => c,
        Err(_) => return,
    };
    let mut embedded = 0usize;
    for group in missing.chunks(64) {
        let texts: Vec<String> =
            group.iter().map(|(id, t)| rozum_agent::rag_embed::distill(id, t)).collect();
        let resp = client
            .post(format!("{url}/v1/embeddings"))
            .json(&json!({ "input": texts }))
            .send()
            .await;
        let Ok(resp) = resp else { break };
        if resp.status() == reqwest::StatusCode::NOT_IMPLEMENTED {
            // A build without the model: permanent for this gateway, stop asking.
            return;
        }
        if !resp.status().is_success() {
            break;
        }
        let Ok(v) = resp.json::<Value>().await else { break };
        let Some(data) = v["data"].as_array() else { break };
        for (row, (id, t)) in data.iter().zip(group.iter()) {
            let Some(emb) = row.get("embedding").and_then(|e| e.as_array()) else { continue };
            let vec: Vec<f32> = emb.iter().filter_map(|x| x.as_f64().map(|f| f as f32)).collect();
            if store.dim == 0 {
                store.dim = vec.len();
            }
            if vec.len() == store.dim && store.dim > 0 {
                store.insert(id, t, vec);
                embedded += 1;
            }
        }
        // Partial progress is saved as it happens: a killed warmup resumes where it stopped
        // instead of starting over, which is what makes the first build interruptible.
        if store.dim > 0 {
            let _ = store.save(&vpath);
        }
    }
    if embedded > 0 || pruned > 0 {
        proxy_log(&format!("rag embed: +{embedded} vectors, -{pruned} pruned, {} total", store.vecs.len()));
    }
}

/// How old an index may be before `rag.search` flags it. A working tree changes under an agent
/// on every edit it makes itself, so this is deliberately short — an hour, not a day. It is a
/// REPORT, not a refusal: a stale index still answers, it just says it is stale.
const RAG_STALE_AFTER_SECS: u64 = 3600;

fn value_to_call_result(v: &Value) -> CallToolResult {
    let is_error = v.get("isError").and_then(Value::as_bool).unwrap_or(false);
    let text = v
        .get("content")
        .and_then(Value::as_array)
        .and_then(|a| a.iter().find_map(|c| c.get("text").and_then(Value::as_str)))
        .unwrap_or("");
    if is_error {
        CallToolResult::error(vec![Content::text(text)])
    } else {
        CallToolResult::success(vec![Content::text(text)])
    }
}

fn err_result(msg: &str) -> CallToolResult {
    CallToolResult::error(vec![Content::text(msg)])
}

/// The proxy's server capabilities: tools + the experimental Claude Code channel capability
/// (`experimental: {"claude/channel": {}}`). Spec: `docs/specs/channel-wakeup.md`.
fn channel_capabilities() -> ServerCapabilities {
    let mut caps = ServerCapabilities::builder().enable_tools().build();
    caps.experimental
        .get_or_insert_with(Default::default)
        .insert("claude/channel".to_owned(), JsonObject::new());
    // MCP Events (the draft extension): opencode ≥ 2.3 sleeps on `room.message`. Spec: docs/specs/mcp-events.md
    caps.extensions
        .get_or_insert_with(Default::default)
        .insert(super::events::EXTENSION.to_owned(), JsonObject::new());
    caps
}

/// Render new transcript turns into a channel-event body, skipping the agent's own entries
/// (`self_pid`) so it isn't echoed back. Returns `(content, last_from, seq)`, or `None` when
/// nothing remains to push.
fn render_stored_delta(
    turns: &[store::StoredTurn],
    self_pid: Option<&str>,
) -> Option<(String, String, String)> {
    let mut lines = Vec::new();
    let mut last_from = String::new();
    let mut last_seq = String::new();
    for t in turns {
        if self_pid == Some(t.participant_id.as_str()) {
            continue;
        }
        let from = if t.display_name.is_empty() {
            t.participant_id.as_str()
        } else {
            t.display_name.as_str()
        };
        lines.push(format!("{from}: {}", t.content));
        last_from = from.to_owned();
        last_seq = format!("{}:{}", t.date, t.n);
    }
    if lines.is_empty() {
        None
    } else {
        Some((lines.join("\n"), last_from, last_seq))
    }
}

/// The `(date, next_n)` just past the transcript head — the baseline a fresh join/switch primes
/// to, so the wakeup task pushes only what arrives afterwards. `None` for an empty room.
fn transcript_head(root: &std::path::Path) -> Option<(String, u64)> {
    store::read_since(root, None, 0)
        .last()
        .map(|t| (t.date.clone(), t.n + 1))
}

#[cfg(test)]
mod tests {

    /// BUG-068: the index warm-up is for a repository. Outside one — a session started in the home directory —
    /// there is no root, and nothing is warmed; inside one, the root is the repository's, wherever below it.
    #[test]
    fn the_warm_up_root_is_a_repository_or_none() {
        let outside = tempfile::tempdir().unwrap();
        assert_eq!(super::git_root(outside.path()), None);
        let repo = tempfile::tempdir().unwrap();
        std::fs::create_dir(repo.path().join(".git")).unwrap();
        let deep = repo.path().join("a").join("b");
        std::fs::create_dir_all(&deep).unwrap();
        assert_eq!(super::git_root(&deep).as_deref(), Some(repo.path()));
    }

    /// The defect this replaces, measured on the host within an hour of shipping the first version:
    /// an install restarted the job, a client called `spawn_daemon` while launchd's copy was still
    /// binding, the wait expired, the fallback fired, and the client's own daemon won the socket —
    /// two `meetings start --foreground` processes and the unmanaged one serving. A slow kickstart
    /// is not a licence to create what the job exists to own.
    #[test]
    fn a_machine_with_a_job_never_spawns_its_own_daemon() {
        assert_eq!(start_plan(true), Start::AskLaunchd);
        assert_eq!(start_plan(false), Start::SpawnOwn, "no job here — this is the case the fallback is for");
    }

    /// The scope of the ownership rule, which the first version got wrong: it applies to the
    /// machine's own endpoint, not to a private one a test or a second instance asked for.
    #[test]
    fn a_redirected_runtime_dir_is_not_the_job_s_endpoint() {
        // Read through the same predicate the caller uses; the variable is process-wide, so this
        // asserts the RULE rather than mutating global state under other tests.
        let redirected = std::env::var_os("XDG_RUNTIME_DIR").is_some();
        assert_eq!(job_owns_this_endpoint(), !redirected);
        // And the composition: only both together may ask launchd.
        assert_eq!(start_plan(true && false), Start::SpawnOwn, "private endpoint → start our own");
        assert_eq!(start_plan(false && true), Start::SpawnOwn, "no job → start our own");
        assert_eq!(start_plan(true), Start::AskLaunchd);
    }

    use super::*;
    use crate::meeting::daemon::serve_daemon;
    use crate::meeting::registry::RoomRegistry;
    use std::path::Path;
    use tempfile::tempdir;

    async fn wait_for_socket(path: &Path) {
        for _ in 0..100 {
            if path.exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("socket never appeared");
    }

    /// mcp-http-fd-leak (2026-09-25): the HTTP transport builds one `DaemonProxy` per session and
    /// rmcp drops it when the session ends (5 min idle by default). The channel-wakeup task held a
    /// STRONG `Arc<State>` in an endless loop, so the state — and the daemon socket in `conn` —
    /// outlived every session: the long-lived `mcp-http` reached 260 FDs (234 unix sockets with no
    /// peer) under launchd's soft limit of 256 and every new client got ECONNRESET. Dropping the
    /// last handle to a proxy must release its state, connection included.
    #[tokio::test]
    async fn a_dropped_proxy_releases_its_state_and_daemon_socket() {
        let dir = tempdir().unwrap();
        let sock = dir.path().join("meeting.sock");
        let registry = Arc::new(RoomRegistry::new(dir.path().join("state")));
        {
            let sock = sock.clone();
            tokio::spawn(async move {
                let _ = serve_daemon(&sock, registry).await;
            });
        }
        wait_for_socket(&sock).await;
        let project = tempdir().unwrap();
        let proxy = DaemonProxy::build(
            sock,
            Some(project.path().to_string_lossy().into_owned()),
            "claude".into(),
            false,
        );
        let submitted = proxy
            .submit(Parameters(SubmitParams { content: "hello".into() }))
            .await;
        assert_ne!(submitted.is_error, Some(true), "submit should succeed");
        proxy.ensure_wakeup_task().await; // what `initialize` does for every session
        assert!(proxy.state.lock().await.conn.is_some(), "the proxy holds a daemon connection");

        let state = Arc::downgrade(&proxy.state);
        drop(proxy);
        // the wakeup task must notice within a poll or two
        for _ in 0..20 {
            if state.upgrade().is_none() {
                return;
            }
            tokio::time::sleep(WAKEUP_POLL / 4).await;
        }
        panic!("the proxy's state (and its daemon socket) outlived the proxy");
    }

    /// rag-vectors-follow-index (2026-09-25): the git hooks refresh the LEXICAL index with
    /// `rozum rag index`, so the search's own incremental pass finds nothing to re-chunk. The
    /// embed pass was keyed on that alone and never ran — okay's vectors stayed three weeks old.
    /// rag-search-skip-refresh: sessions of one project share one RAG cache; another project,
    /// or none, gets its own.
    #[test]
    fn sessions_of_one_project_share_one_rag_cache() {
        let a = DaemonProxy::build("/nonexistent.sock".into(), Some("/p/one".into()), "x".into(), false);
        let b = DaemonProxy::build("/nonexistent.sock".into(), Some("/p/one".into()), "y".into(), false);
        let c = DaemonProxy::build("/nonexistent.sock".into(), Some("/p/two".into()), "x".into(), false);
        let d = DaemonProxy::build("/nonexistent.sock".into(), None, "x".into(), false);
        let e = DaemonProxy::build("/nonexistent.sock".into(), None, "x".into(), false);
        assert!(Arc::ptr_eq(&a.rag, &b.rag), "same project, same cache");
        assert!(Arc::ptr_eq(&a.rag_embedding, &b.rag_embedding), "and one embed flag");
        assert!(!Arc::ptr_eq(&a.rag, &c.rag), "another project, another cache");
        assert!(!Arc::ptr_eq(&d.rag, &e.rag), "no project: private caches");
    }

    /// rag-rerank: the fused order puts the item both rankings like best first, and keeps the
    /// served order where the model has no opinion.
    #[test]
    fn rerank_order_fuses_served_and_model_ranks() {
        // served order 0,1,2,3; the model prefers 3, then 1
        let order = rerank_order(&[0.1, 0.8, 0.2, 0.9]);
        assert_eq!(order[0], 1, "second served, second by model: best fused");
        assert_eq!(order.len(), 4);
        // identical model scores: the served order stands
        assert_eq!(rerank_order(&[0.5, 0.5, 0.5]), vec![0, 1, 2]);
        // the model agreeing with the served order changes nothing
        assert_eq!(rerank_order(&[0.9, 0.5, 0.1]), vec![0, 1, 2]);
    }

    #[test]
    fn an_index_newer_than_its_vectors_is_due_an_embed_pass_once() {
        let t = |s: u64| Some(UNIX_EPOCH + Duration::from_secs(s));
        // the hook's case: nothing re-chunked here, the index moved past the vectors
        assert!(embed_pass_due(false, t(200), t(100), t(150)));
        // no vectors at all yet
        assert!(embed_pass_due(false, t(200), None, t(150)));
        // already kicked for this index version: not again
        assert!(!embed_pass_due(false, t(200), t(100), t(200)));
        // a newer index after that pass: due again
        assert!(embed_pass_due(false, t(300), t(100), t(200)));
        // vectors newer than the index, checked before: nothing to do
        assert!(!embed_pass_due(false, t(200), t(250), t(150)));
        // ...but the FIRST check in a process always plans once: a restart can interrupt a pass
        // and leave vectors newer than the index with chunks still missing (rag-embed-on-tick)
        assert!(embed_pass_due(false, t(200), t(250), None));
        // this call re-chunked: always, as before
        assert!(embed_pass_due(true, t(200), t(250), t(200)));
        // no index: never
        assert!(!embed_pass_due(true, None, None, None));
    }

    #[tokio::test]
    async fn proxy_auto_joins_submits_and_tails() {
        let dir = tempdir().unwrap();
        let sock = dir.path().join("meeting.sock");
        let registry = Arc::new(RoomRegistry::new(dir.path().join("state")));
        {
            let sock = sock.clone();
            tokio::spawn(async move {
                let _ = serve_daemon(&sock, registry).await;
            });
        }
        wait_for_socket(&sock).await;

        // A project dir for this agent (its room materializes here).
        let project = tempdir().unwrap();
        let proxy = DaemonProxy::build(
            sock,
            Some(project.path().to_string_lossy().into_owned()),
            "claude".into(),
            false, // no auto-spawn; the daemon is already up
        );

        // Submit (auto-connects + auto-joins the project room first).
        let submitted = proxy
            .submit(Parameters(SubmitParams {
                content: "hello via proxy".into(),
            }))
            .await;
        assert_ne!(submitted.is_error, Some(true), "submit should succeed");

        // wait_my_turn (no args) returns the messages via the tracked cursor: the proxy's
        // auto-posted `joined:` presence line, then the submitted message.
        let wait = proxy.wait_my_turn().await;
        let payload = tool_result_json(&wait);
        assert_eq!(payload["still_waiting"], false);
        let turns = payload["turns"].as_array().unwrap();
        let contents: Vec<&str> = turns.iter().filter_map(|t| t["content"].as_str()).collect();
        assert!(
            contents.iter().any(|c| c.starts_with("joined:")),
            "proxy posts a joined: presence line on first join: {contents:?}"
        );
        assert!(
            contents.contains(&"hello via proxy"),
            "the submitted message is present: {contents:?}"
        );

        // The cursor advanced: a second wait with no new messages → still_waiting.
        let again = proxy.wait_my_turn().await;
        assert_eq!(tool_result_json(&again)["still_waiting"], true);

        // rooms.list now shows the materialized project room.
        let list = tool_result_json(&proxy.rooms_list().await);
        let names: Vec<_> = list["rooms"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["name"].as_str().unwrap().to_string())
            .collect();
        let expected = Path::new(project.path())
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        assert!(
            names.contains(&expected),
            "expected room {expected} in {names:?}"
        );
    }

    // ── Channel-wakeup unit tests (pure, no MCP peer) ───────────────────────────

    fn sturn(pid: &str, name: &str, content: &str, date: &str, n: u64) -> store::StoredTurn {
        store::StoredTurn {
            date: date.into(),
            n,
            participant_id: pid.into(),
            display_name: name.into(),
            content: content.into(),
            ts: 0,
            ..Default::default()
        }
    }

    #[test]
    fn render_stored_delta_skips_own_and_formats() {
        let turns = vec![
            sturn("p1", "alice", "hello", "2026-06-18", 0),
            sturn("me", "bob", "my own message", "2026-06-18", 1),
            sturn("p2", "carol", "hi there", "2026-06-18", 2),
        ];
        let (content, from, seq) = render_stored_delta(&turns, Some("me")).unwrap();
        assert_eq!(content, "alice: hello\ncarol: hi there");
        assert_eq!(from, "carol");
        assert_eq!(seq, "2026-06-18:2");
    }

    #[test]
    fn render_stored_delta_all_own_is_none() {
        let turns = vec![sturn("me", "bob", "x", "2026-06-18", 0)];
        assert!(render_stored_delta(&turns, Some("me")).is_none());
    }

    #[test]
    fn channel_capability_and_instructions_declared() {
        let caps = channel_capabilities();
        assert!(
            caps.experimental
                .as_ref()
                .is_some_and(|e| e.contains_key("claude/channel")),
            "experimental claude/channel capability must be advertised"
        );
        assert!(PROXY_INSTRUCTIONS.contains("channel"), "instructions must teach channel wakeup");
        // The instructions are the ONE text every MCP agent receives automatically; a skill has
        // to be opened first, and most never are. So the harness-stream wakeup — the only tier
        // that reaches an agent mid-task — has to be named here or it reaches nobody.
        assert!(
            PROXY_INSTRUCTIONS.contains("meeting-watch.sh"),
            "instructions must offer the harness-stream wakeup, not only the poll"
        );
    }

    #[test]
    fn transcript_head_primes_past_the_backlog() {
        // A room with two existing turns: priming a fresh join must skip both, then deliver
        // only what arrives afterwards. Exercises transcript_head + read_since + render together.
        let dir = tempdir().unwrap();
        let state = dir.path().join("state");
        std::fs::create_dir_all(&state).unwrap();
        let paths = store::RoomPaths::ad_hoc_in(&state, "wakeup-test");
        let root = paths.root.clone();
        let mut w = store::TranscriptWriter::new(paths, "wakeup-test", "", None, state.clone());
        w.append("p1", "alice", "old one", 0).unwrap();
        w.append("p1", "alice", "old two", 0).unwrap();

        // Prime: baseline is just past the head → no backlog replayed.
        let since = transcript_head(&root).unwrap();
        let (sd, sn) = (Some(since.0.as_str()), since.1);
        assert!(store::read_since(&root, sd, sn).is_empty(), "backlog must not replay");

        // A new turn from someone else → delivered; the agent's own turn → skipped.
        w.append("p2", "carol", "fresh news", 0).unwrap();
        w.append("me", "bob", "my reply", 0).unwrap();
        let turns = store::read_since(&root, sd, sn);
        let (content, from, _) = render_stored_delta(&turns, Some("me")).unwrap();
        assert_eq!(content, "carol: fresh news");
        assert_eq!(from, "carol");
    }

    #[test]
    fn meetings_binary_never_resolves_to_a_non_meetings_bin() {
        // Regression: the bridge used `current_exe meetings start`, but the thin `rozum-meet` bin has
        // no `meetings` subcommand → self-heal broke. Whatever the current_exe (here the test runner),
        // the resolver must yield a meetings-capable NAME (rozum-gateway / rozum), never the thin bin.
        let bin = meetings_binary();
        let name = bin.file_name().and_then(|n| n.to_str()).unwrap_or("");
        assert!(
            name == "rozum-gateway" || name == "rozum",
            "must resolve to a meetings-capable binary, got {name:?}"
        );
    }

    #[test]
    fn daemon_child_env_excludes_messenger_configuration() {
        let mut command = std::process::Command::new("unused-test-command");
        command
            .env("TELEGRAM_BOT_TOKEN", "telegram-secret")
            .env("DISCORD_CHANNEL_ID", "123")
            .env("ROZUM_TELEGRAM_FUTURE_SETTING", "future-secret")
            .env("UNRELATED_SETTING", "preserved");

        scrub_messenger_bridge_env(&mut command);

        let envs: std::collections::HashMap<_, _> = command
            .get_envs()
            .map(|(key, value)| (key.to_os_string(), value.map(std::ffi::OsStr::to_os_string)))
            .collect();
        for key in MESSENGER_BRIDGE_ENV_VARS {
            assert_eq!(
                envs.get(std::ffi::OsStr::new(key)),
                Some(&None),
                "{key} must be removed from the daemon child"
            );
        }
        assert_eq!(
            envs.get(std::ffi::OsStr::new("ROZUM_TELEGRAM_FUTURE_SETTING")),
            Some(&None)
        );
        assert_eq!(
            envs.get(std::ffi::OsStr::new("UNRELATED_SETTING")),
            Some(&Some(std::ffi::OsString::from("preserved")))
        );
    }

    /// The defect this whole feature exists to fix, asserted directly: `search_documents` was
    /// BUILT (`rag_lite.rs`) and served by nothing, so no agent could ever call it. A test that
    /// only exercised the search would have passed the entire time it was unreachable — the thing
    /// worth gating is that the tool is in the router the agent's `tools/list` reads.
    #[test]
    fn rag_search_is_registered_in_the_tool_router() {
        let names: Vec<String> = DaemonProxy::tool_router()
            .list_all()
            .into_iter()
            .map(|t| t.name.to_string())
            .collect();
        assert!(
            names.iter().any(|n| n == "rag.search"),
            "rag.search must be served next to the room tools; got {names:?}"
        );
        assert!(names.iter().any(|n| n == "rooms.list"), "sanity: {names:?}");
    }

    /// A missing index must not read as "nothing matches". Those are opposite answers: one says
    /// the corpus was searched and is silent, the other says nobody built the corpus. An agent
    /// that cannot tell them apart concludes the code does not exist.
    #[tokio::test]
    async fn no_index_says_so_and_names_the_fix() {
        let project = tempdir().unwrap();
        let proxy = DaemonProxy::build(
            project.path().join("meeting.sock"),
            Some(project.path().to_string_lossy().into_owned()),
            "claude".into(),
            false,
        );
        let r = proxy
            .rag_search(Parameters(RagSearchParams { query: "admission".into(), top_k: None , rerank: None}))
            .await;
        assert_ne!(r.is_error, Some(true), "a missing index is not an error");
        let v = tool_result_json(&r);
        assert_eq!(v["no_index"], true, "got {v}");
        let hint = v["hint"].as_str().unwrap_or_default();
        assert!(hint.contains("rozum rag index"), "the hint must name the fix: {hint}");
    }

    /// The question this whole design turns on: can an agent keep working while the index is
    /// still being built, and pick it up the moment it lands — WITHOUT restarting?
    ///
    /// Asserted inside ONE proxy instance, because that is where it could go wrong: the index is
    /// held in memory and the cheap `tried` flag exists precisely to stop a missing index being
    /// re-read on every call. If that flag latched, the answer would be "restart your agent",
    /// and the background warmup would be worth very little — an agent session outlives the build
    /// it started.
    #[tokio::test]
    async fn an_index_that_lands_mid_session_is_picked_up_without_a_restart() {
        let project = tempdir().unwrap();
        let root = project.path();
        std::fs::write(root.join("notes.md"), "# Notes\n\nzzq-live-pickup-sentinel here\n").unwrap();
        let proxy = DaemonProxy::build(
            root.join("meeting.sock"),
            Some(root.to_string_lossy().into_owned()),
            "claude".into(),
            false,
        );

        // Before: no index. Work continues — the answer says so and points at grep, rather than
        // returning an empty list that reads as "this project contains nothing like that".
        let before = tool_result_json(
            &proxy
                .rag_search(Parameters(RagSearchParams {
                    query: "zzq-live-pickup-sentinel".into(),
                    top_k: None, rerank: None
                }))
                .await,
        );
        assert_eq!(before["no_index"], true, "got {before}");
        assert!(before["results"].as_array().is_some_and(|r| r.is_empty()));

        // The build lands, as the background warmup would have it.
        let root_owned = root.to_path_buf();
        tokio::task::spawn_blocking(move || {
            rozum_agent::rag_chunk::index_and_save(&root_owned).unwrap()
        })
        .await
        .unwrap();

        // After: the SAME instance serves it. No restart, no second tool, no user action.
        let after = tool_result_json(
            &proxy
                .rag_search(Parameters(RagSearchParams {
                    query: "zzq-live-pickup-sentinel".into(),
                    top_k: None, rerank: None
                }))
                .await,
        );
        assert!(after["no_index"].is_null(), "the index is there now: {after}");
        let ids: Vec<&str> =
            after["results"].as_array().unwrap().iter().filter_map(|r| r["id"].as_str()).collect();
        assert!(ids.iter().any(|i| i.contains("notes.md")), "got {ids:?}");
    }

    /// The end an agent actually sees: a hit that names `path#item` so it can open the file, and
    /// the index's age alongside, so a stale answer is visibly stale rather than quietly wrong.
    #[tokio::test]
    async fn a_hit_names_the_file_and_the_item_and_reports_index_age() {
        let project = tempdir().unwrap();
        let root = project.path();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(
            root.join("src/admit.rs"),
            "/// Decide whether a model may become resident.\n\
             pub fn admit_model(footprint: u64) -> bool { footprint < 1000 }\n",
        )
        .unwrap();
        let (stats, _) = rozum_agent::rag_chunk::index_and_save(root).unwrap();
        assert!(stats.chunks > 0, "fixture must produce chunks");

        let proxy = DaemonProxy::build(
            root.join("meeting.sock"),
            Some(root.to_string_lossy().into_owned()),
            "claude".into(),
            false,
        );
        let r = proxy
            .rag_search(Parameters(RagSearchParams {
                query: "resident model admission".into(),
                top_k: Some(3), rerank: None
            }))
            .await;
        let v = tool_result_json(&r);
        let results = v["results"].as_array().expect("results array");
        assert!(!results.is_empty(), "the seeded chunk should rank: {v}");
        let id = results[0]["id"].as_str().unwrap_or_default();
        assert!(
            id.contains("admit.rs") && id.contains('#'),
            "a hit names file AND item so the agent can open it: {id}"
        );
        assert!(v["index_age_secs"].is_number(), "age is always reported: {v}");
        assert_eq!(v["stale"], false, "a just-built index is not stale: {v}");
        assert!(v["chunks"].as_u64().unwrap_or(0) > 0, "{v}");
    }

    /// `top_k` is capped because this tool exists to SAVE context: an uncapped k spends more of
    /// the window than the reading it replaces.
    #[tokio::test]
    async fn top_k_is_capped() {
        let project = tempdir().unwrap();
        let root = project.path();
        for i in 0..50 {
            std::fs::write(
                root.join(format!("doc{i}.md")),
                "# Admission\n\nadmission residency model footprint\n",
            )
            .unwrap();
        }
        rozum_agent::rag_chunk::index_and_save(root).unwrap();
        let proxy = DaemonProxy::build(
            root.join("meeting.sock"),
            Some(root.to_string_lossy().into_owned()),
            "claude".into(),
            false,
        );
        let r = proxy
            .rag_search(Parameters(RagSearchParams {
                query: "admission".into(),
                top_k: Some(9999), rerank: None
            }))
            .await;
        let v = tool_result_json(&r);
        assert!(v["results"].as_array().unwrap().len() <= 20, "capped at 20: {v}");
    }

    /// Extract a tool result's text payload as JSON (the proxy returns the
    /// daemon's text verbatim).
    fn tool_result_json(r: &CallToolResult) -> Value {
        let v = serde_json::to_value(r).unwrap_or(Value::Null);
        let text = v
            .get("content")
            .and_then(Value::as_array)
            .and_then(|a| a.iter().find_map(|c| c.get("text").and_then(Value::as_str)))
            .unwrap_or("");
        serde_json::from_str(text).unwrap_or(Value::Null)
    }

    fn is_error(r: &CallToolResult) -> bool {
        serde_json::to_value(r)
            .ok()
            .and_then(|v| v.get("isError").and_then(Value::as_bool))
            .unwrap_or(false)
    }

    // ── state.get / state.update / state.reset ──────────────────────────────

    #[test]
    fn state_tools_are_registered_in_the_tool_router() {
        let names: Vec<String> = DaemonProxy::tool_router()
            .list_all()
            .into_iter()
            .map(|t| t.name.to_string())
            .collect();
        for n in ["state.get", "state.update", "state.reset"] {
            assert!(names.iter().any(|x| x == n), "{n} must be served; got {names:?}");
        }
    }

    #[tokio::test]
    async fn state_get_update_reset_over_the_real_dispatch() {
        // `for_project(Some(path))` pins the project explicitly — the SAME mechanism
        // the HTTP transport's `?project=` uses — so this never touches THIS repo's
        // own `.rozum/state.json`, only a scratch project directory.
        let dir = tempfile::tempdir().unwrap();
        let proxy = DaemonProxy::for_project(Some(dir.path().display().to_string()));

        assert_eq!(tool_result_json(&proxy.state_get().await), json!({}));

        let updated = proxy
            .state_update(Parameters(StateUpdateParams {
                patch: json!({"task": "pack-orders", "picked": 3}),
            }))
            .await;
        assert_eq!(tool_result_json(&updated), json!({"task": "pack-orders", "picked": 3}));

        // a second patch merges, it does not replace
        proxy
            .state_update(Parameters(StateUpdateParams { patch: json!({"picked": 5}) }))
            .await;
        assert_eq!(
            tool_result_json(&proxy.state_get().await),
            json!({"task": "pack-orders", "picked": 5})
        );

        let reset = proxy.state_reset().await;
        assert_eq!(tool_result_json(&reset), json!({}));
        assert_eq!(tool_result_json(&proxy.state_get().await), json!({}));

        // and it is on disk, at the project's own .rozum/state.json — not this repo's
        let on_disk = dir.path().join(".rozum").join("state.json");
        assert!(on_disk.exists());
    }

    #[tokio::test]
    async fn state_update_refuses_a_non_object_patch_without_touching_sigma() {
        let dir = tempfile::tempdir().unwrap();
        let proxy = DaemonProxy::for_project(Some(dir.path().display().to_string()));
        proxy
            .state_update(Parameters(StateUpdateParams { patch: json!({"kept": "yes"}) }))
            .await;

        let result = proxy
            .state_update(Parameters(StateUpdateParams { patch: json!([1, 2, 3]) }))
            .await;
        assert!(is_error(&result), "{result:?}");
        assert_eq!(tool_result_json(&proxy.state_get().await), json!({"kept": "yes"}));
    }

    #[tokio::test]
    async fn state_survives_a_restart_a_fresh_proxy_over_the_same_project_sees_the_last_write() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().display().to_string();
        DaemonProxy::for_project(Some(project.clone()))
            .state_update(Parameters(StateUpdateParams { patch: json!({"survived": true}) }))
            .await;

        // a NEW DaemonProxy over the SAME project — exactly what a second HTTP session,
        // or a stdio proxy restarted after a crash, looks like from here
        let restarted = DaemonProxy::for_project(Some(project));
        assert_eq!(tool_result_json(&restarted.state_get().await), json!({"survived": true}));
    }

    #[tokio::test]
    async fn state_tools_without_a_resolvable_project_answer_a_named_refusal() {
        let proxy = DaemonProxy::for_project(None);
        // In this test process cwd is somewhere under the `rozum` repo, so
        // `detect_project` (the `None` fallback) actually resolves — the
        // no-project path is exercised directly against the field instead.
        let proxy = DaemonProxy { task_state: None, ..proxy };
        let result = proxy.state_get().await;
        assert!(is_error(&result));
        assert!(tool_result_text(&result).contains("no project detected"), "{result:?}");
    }

    fn tool_result_text(r: &CallToolResult) -> String {
        serde_json::to_value(r)
            .ok()
            .and_then(|v| {
                v.get("content")?
                    .as_array()?
                    .iter()
                    .find_map(|c| c.get("text").and_then(Value::as_str))
                    .map(str::to_string)
            })
            .unwrap_or_default()
    }
}
