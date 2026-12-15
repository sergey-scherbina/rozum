# rozum

A local-first AI development platform: a fully local LLM gateway with a frugal
model cascade, syntactic project-wide RAG, a sandboxed coding agent, and
multi-agent meeting rooms that let humans, CLI agents, and local models
collaborate in one place — all running on your own machine, with cloud models
as an option rather than a requirement.

`rozum` runs entirely offline if you want it to: `rozum launch` serves a local
model (MLX-native on Apple Silicon, GGUF elsewhere) behind an OpenAI/Anthropic
API and drops a coding agent — Claude Code, Codex, opencode, or rozum's own
`nadia` — into a sandbox pointed at it, with retrieval, durable task state, and
run journaling wired in from the start. Add a meeting room and the same agent
is one participant among several — human, cloud, or local — all watching the
same transcript, plus Telegram/Discord/web bridges if you want to reach it
from a phone.

**Install:** [INSTALL.md](INSTALL.md) — a quick start of six commands on a Mac, from nothing to a coding agent on a
local model; and [okay-remote](https://github.com/okay-effects/okay-remote) to work with it from your phone.

## What it is

- **A local LLM gateway with a frugal model cascade.** `rozum gateway` /
  `rozum launch` serve an OpenAI- and Anthropic-compatible API on
  `127.0.0.1`, backed by an in-process MLX (Apple Silicon) or GGUF engine — a
  drop-in local provider for Claude Code, Codex, opencode, and anything that
  speaks those dialects. Name several models and rozum routes cheapest-first,
  escalating only when the answer isn't good enough; the resident model can be
  swapped, unloaded, or reloaded without dropping attached clients, and a
  RAM-aware admission queue refuses (or adaptively downsizes) a load that
  would overcommit the machine instead of risking an OOM panic or reboot. See
  below.
- **Project retrieval (RAG), not grep.** `rozum rag index` chunks a project
  *syntactically* — markdown along its parse tree, code by item, not by fixed
  byte windows — and serves it to every connected agent over MCP
  (`rag.search`), ranking BM25 fused with embeddings. Built for the questions
  `grep` loses: a concept, a symptom, an unfamiliar area of a large codebase.
- **A structural sandbox.** Every `rozum launch <agent>` runs the agent in a
  Seatbelt jail (macOS) — writes confined to its workspace, secrets denied, only
  the local gateway reachable off-box. On by default; `--no-sandbox` opts out.
- **A coding agent of its own.** `nadia` (`crates/nadia`) reads and edits files,
  runs commands and verifies its own work on a local model — headless
  (`nadia run <task>`), interactive (`nadia`), or as supervised subagents over
  HTTP (`nadia serve`) drivable from a chat bot. See
  [docs/nadia.md](docs/nadia.md).
- **Durable task state lives in okay-project.** The per-project fact store that
  survives a `/clear`, a compaction or a fresh session is `okay state` from
  [okay-project](https://github.com/sergey-scherbina/okay-project) (RFC 7396
  merge patches, every patch kept in the project history); rozum no longer
  serves `state.*`.
- **Run journals — record and replay.** An agent run has exactly two
  nondeterministic inputs: what the model said and what a tool answered. Journal
  both and the whole loop re-runs later with no gateway and no model
  (`nadia run --record auto`, `--replay <id>`), or against today's tree with the
  tools live, or forked onto it. The gateway can journal what it serves too, so a
  client that owns its own loop is recordable as well.
- **A meeting room runtime for multi-agent collaboration.** One `rozum`
  process owns one named room; humans join through a built-in TUI (live
  transcript, per-participant typing/waiting/idle presence, slash commands),
  AI agents join through the bundled stdio MCP proxy (`rooms.list`,
  `rooms.join`, `meeting.wait_my_turn`, `meeting.submit`, `meeting.status`, …),
  and everyone sees the same on-disk, restart-durable transcript with no fixed
  turns.
- **A local-model conference.** Local models can join a room as **live
  participants** alongside humans: `rozum meetings participant --model <spec>
  --room <name>` joins a model that reads the room and replies like anyone
  else — optionally with sandboxed file tools of its own — and
  `scripts/demo-conference.sh` brings up a whole sandboxed conference (several
  models + humans) in one command. See the user manual.
- **A web bridge** that exposes a room over HTTP+WebSocket with a
  zero-dependency vanilla-JS client (presence row, sticky-bottom scrollback,
  collapsing long messages, lazy history paging, optional on-disk transcript).
- **Daemon-backed Telegram and Discord bridges** with deny-by-default sender
  allowlists, startup target validation, no history replay, and safe outbound
  chunking/rate-limit handling — enough to run a room, or a sandboxed local
  model, as a chat bot.
- **A support and incident surface.** Rooms carry threads with severity, roles
  (`reporter`/`assignee`/`on_call`/`observer`/`admin`), a worst-first queue,
  redaction, and a full-history search — driven from the shell
  (`rozum meetings incident …`) or agent-natively over MCP.
- **A unified control center.** `clients/control` is a one-source `.ssc`
  UI compiled to both a React/PWA web app and a native TUI, aimed at covering
  everything that matters in rozum — models, gateway/residency, and meetings —
  from one codebase, one phone, or one terminal.
- **Health that actually probes.** `rozum doctor --services` checks every
  `com.rozum.*` job *and* whether the endpoint it exists to serve answers — a
  job that cannot exec looks identical to a healthy one until something asks;
  `rozum setup [--fix]` checks (and repairs) whether a console agent actually
  sees the skills, MCP registration, meeting daemon, and RAG index it depends
  on.

## Quick start

```bash
git clone <repo-url> rozum
cd rozum
git submodule update --init --recursive
cargo build --workspace --no-default-features --bins
./target/debug/rozum       # launch a meeting room with an auto-generated name
```

In another terminal, list the running rooms:

```bash
./target/debug/rozum list
```

Point an MCP-capable agent at `./target/debug/rozum mcp-proxy` to join programmatically; see
[USER_MANUAL.md](USER_MANUAL.md) for the full agent setup, web/Telegram/Discord
bridges, hotkeys, and slash commands.

## Telegram and Discord

Both public commands are thin, engine-free clients of the meeting daemon and
attach only to an existing named room. Credentials come from the bridge process
environment; never commit bot tokens or place them in shell startup/service
files.

```bash
# Inject TELEGRAM_BOT_TOKEN from a secret manager or hidden prompt first.
export TELEGRAM_CHAT_ID=...
export TELEGRAM_ALLOWED_USER_IDS=123456789 # required for groups
rozum telegram --room bright-finch --name telegram

# Inject DISCORD_BOT_TOKEN the same way; enable Message Content intent.
export DISCORD_CHANNEL_ID=...
export DISCORD_ALLOWED_USER_IDS=123456789012345678
rozum discord --room bright-finch --name discord
```

An explicit `*` allowlist trusts every non-bot sender in the selected chat or
channel. A bridge exports only room messages appended after it joins; it does
not replay history or echo its own submissions. Telegram polling additionally
requires a dedicated bot with no active webhook; in a group, disable privacy
mode or make the bot an administrator. When both bridges join the same room,
new Telegram and Discord messages are intentionally mirrored through that room.
See [USER_MANUAL.md](USER_MANUAL.md#telegram-bridge) for setup and delivery
details.

## Local LLM gateway & model cascade

Serve a local model behind an OpenAI/Anthropic-compatible API, or launch a tool
against it with the right env vars already set:

```bash
# Run the gateway daemon (OpenAI on /v1, Anthropic on /):
rozum gateway --model mlx-community:gpt-oss-20b-MXFP4-Q4
#   export OPENAI_BASE_URL=http://localhost:8089/v1
#   export ANTHROPIC_BASE_URL=http://localhost:8089

# Or launch a coding agent with the gateway + env vars wired up automatically.
# The agent (Claude Code / Codex / opencode) runs jailed in a Seatbelt sandbox by
# default — writes confined to its workspace, only the gateway reachable off-box:
rozum launch --model mlx-community:Qwen3.6-35B-A3B-4bit claude
rozum launch --model mlx-community:gpt-oss-20b-MXFP4-Q4 codex
rozum launch                 # no --model → interactive picker (local + cloud)
rozum launch --no-sandbox …  # opt out of the jail (ROZUM_SANDBOX=0)
```

The two curated local models are **Qwen3.6-35B-A3B** (strongest local agentic coder)
and **gpt-oss-20b** (OpenAI reasoning MoE); `rozum models list` shows them,
`--all` adds the extended fallback catalog. Any HuggingFace/MLX spec works too.

**Cascade** — name several models and rozum routes frugally: the cheapest model
first, escalating to a stronger one only when the answer isn't good enough.
rozum auto-orders them cheapest→most-capable and classifies local vs cloud:

```bash
# Repeatable --model (or one comma-separated value) makes a cascade:
rozum launch --model gpt-oss-20b --model claude-haiku-4-5 --model gpt-4o claude
rozum launch --model "mlx-community:gpt-oss-20b-MXFP4-Q4,claude-haiku-4-5" --strategy classify codex
```

`--strategy` picks the start tier: `cheapest` | `classify` (default) | `learned`.
Named cascades can also live in `rozum.toml` (`[cascade.<name>]`). See
[docs/specs/cascade-router.md](docs/specs/cascade-router.md) and
[docs/specs/runtime-config.md](docs/specs/runtime-config.md).

**Running it, not just starting it.** The resident model can be swapped in place
(`rozum gateway switch --model …` drains, unloads, loads, resumes — clients are
held by their proxy across the gap, not failed), freed without losing the daemon
(`unload`, lazy reload on the next request), or restarted onto an upgraded binary
(`reload`). `rozum gateway status` says what is resident and who is attached.

**RAM is admitted, not hoped for.** Loading past host RAM can panic or reboot the
machine, so a load is admitted only if it fits; when it does not, adaptive load
lowers `n_ctx` to the best fit instead of failing. The same queue is open to
non-rozum commands, so a benchmark cannot overcommit behind rozum's back:

```bash
rozum gateway admit --footprint 8G -- <command>   # waits its turn, holds the reservation
```

**Recording what it serves.** `rozum gateway record start|replay <id>|stop`
journals the model side of every request, live, without restarting the daemon
under a running session — the only way to journal a client that owns its own
loop and its own tools. Journals land in `.rozum/runs/`, the same shelf
`nadia runs list` reads.

## Documentation

- **[docs/REFERENCE.md](docs/REFERENCE.md)** — the complete capability and
  command reference for both binaries, organised by what you are trying to do.
  Start here when the question is "can it do X, and how do I spell it".
- **[INSTALL.md](INSTALL.md)** — prerequisites, build, optional features.
- **[TUTORIAL.md](TUTORIAL.md)** — hands-on walkthrough with examples and
  best practices around naming rooms, persistence, topics, and agents.
- **[USER_MANUAL.md](USER_MANUAL.md)** — running rooms, TUI controls, MCP
  proxy setup, bridges, persistence, environment variables.
- **[SPEC.md](SPEC.md)** — global project spec (runtime contract, invariants).
- **[docs/nadia.md](docs/nadia.md)** — the nadia coding agent: the Rust one in
  `crates/nadia` (tools, sandbox, subagents, HTTP, Telegram, the matrix row) and
  the ScalaScript/Scala 3 ones in [its own repo](https://github.com/sergey-scherbina/nadia).
- **[docs/models.md](docs/models.md)** — model assets: what to download, where
  they live, and the `rozum models` commands.
- **[scripts/bench/RESULTS.md](scripts/bench/RESULTS.md)** — what the harness last
  measured: pass rates per model × agent, regenerated from the run CSVs rather than
  maintained by hand.
- **[scripts/bench/README.md](scripts/bench/README.md)** — the benchmark harness:
  the agentic matrix, its task ladder and knobs, the focused probes, and the rules
  that decide whether a number means anything.
  [`HISTORY.md`](scripts/bench/HISTORY.md) is the run history.
- **`docs/specs/`** — per-feature specs (150+), each with the measurements behind
  the decision.
- **`vendor/agent-plugins/`** — agent working practices as loadable skills: `rag`,
  `replay`, `isolate`, `bugs`, `scrumban`, `multi-agent`,
  `multi-repo`, `performance`, `policy`, `rozum`.
- **[CHANGELOG.md](CHANGELOG.md)** — completed work, newest first.

## Project layout

```
Cargo.toml                  workspace + `rozum-gateway` engine binary
src/                        full CLI, config/sandbox/service, compatibility facade
crates/
├── rozum-cli/              thin user-facing `rozum` dispatcher
├── rozum-meet/             engine-free `rozum-meet` MCP frontend
├── rozum-meeting/          room runtime, persistence, bridges
├── rozum-gateway/          OpenAI/Anthropic serving and switchboard
├── rozum-core/             backend SPI, serving, admission, shared residency
├── rozum-models/           model catalog and Hugging Face integration
├── rozum-agent/            reference agent runtime and tool loop
├── nadia/                  the `nadia` coding agent (docs/nadia.md)
├── rozum-{mlx,gguf,...}/   optional in-process engine adapters
└── rozum-{tui,web}/        operator frontends
clients/                    UCC clients, including the one-source React/ratatui message-list proof
scripts/                    smoke, benchmark, deployment, and release helpers
```

## Development

```bash
# Portable workspace (Linux/macOS; no native model engine):
cargo build --workspace --no-default-features --bins
cargo test --workspace --no-default-features --lib

# Shipped macOS defaults (native MLX + every ported model family):
cargo build --workspace --bins
cargo test --workspace --lib
```

The shipped default feature set is `mlx-native + all-models`; it needs the macOS
Metal toolchain. GGUF/llama.cpp is opt-in with `--features gguf`. The durable
workspace builds without either engine under `--no-default-features`.

The `ci` workflow gates shipped defaults and every workspace library on macOS,
the whole no-default workspace on Linux, and an explicit portable-package
allow-list on Windows. Native Windows meeting/control/service seams remain out
of scope and are not presented as supported by that job.

This repository uses
[agent-plugins](vendor/agent-plugins) as a git submodule for
`multi-agent` (coordination across feature-branch agents) and `spec-dev`
(spec-before-code workflow). See [AGENTS.md](AGENTS.md).

## License

Apache-2.0. See [LICENSE](LICENSE).
