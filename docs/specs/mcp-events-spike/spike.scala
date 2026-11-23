//> using scala 3.3.8
//> using dep com.lihaoyi::ujson:4.0.2
// The MCP Events spike (rozum SPRINT ev-spike): a stdio MCP server with one event type, `room.message`, pushed on
// `events/stream`. Its source: a file (SPIKE_EVENTS) — each line appended is one message. Every message in and out
// logged to SPIKE_LOG, so the client's handshake can be read.
import java.io.{BufferedReader, InputStreamReader, PrintStream}
import java.nio.file.{Files, Path, StandardOpenOption}

val out = PrintStream(System.out, true, "UTF-8")
val events = Path.of(sys.env.getOrElse("SPIKE_EVENTS", "/tmp/spike-events.txt"))
val logFile = Path.of(sys.env.getOrElse("SPIKE_LOG", "/tmp/spike-log.txt"))
def log(dir: String, s: String): Unit = synchronized {
  Files.writeString(logFile, s"${java.time.Instant.now()} $dir $s\n", StandardOpenOption.CREATE, StandardOpenOption.APPEND)
}
def send(j: ujson.Value): Unit = synchronized { val t = ujson.write(j); log(">>", t); out.println(t) }
def result(id: ujson.Value, r: ujson.Value) = send(ujson.Obj("jsonrpc" -> "2.0", "id" -> id, "result" -> r))
val Ext = "io.modelcontextprotocol/events"
val Sub = "io.modelcontextprotocol/subscriptionId"

val descriptor = ujson.Obj("name" -> "room.message",
  "description" -> "Fires when a message is posted in the meeting room",
  "delivery" -> ujson.Arr("push", "poll"),
  "inputSchema" -> ujson.Obj("type" -> "object", "properties" -> ujson.Obj(
    "room" -> ujson.Obj("type" -> "string"), "mentions_only" -> ujson.Obj("type" -> "boolean"))),
  "payloadSchema" -> ujson.Obj("type" -> "object", "properties" -> ujson.Obj(
    "seq" -> ujson.Obj("type" -> "integer"), "from" -> ujson.Obj("type" -> "string"),
    "text" -> ujson.Obj("type" -> "string"))))

def lines: Vector[String] =
  if Files.exists(events) then Files.readAllLines(events).toArray.toVector.map(_.toString).filter(_.nonEmpty)
  else Vector.empty

/** a push stream: active, then each line after the cursor as an event, a heartbeat every 15 s */
def stream(id: ujson.Value, params: ujson.Value): Unit =
  val meta = ujson.Obj(Sub -> id)
  var seq = params.obj.get("cursor").flatMap(_.strOpt).map(_.toInt).getOrElse(lines.size)
  send(ujson.Obj("jsonrpc" -> "2.0", "method" -> "notifications/events/active", "params" -> ujson.Obj(
    "cursor" -> seq.toString, "truncated" -> false, "heartbeatMs" -> 15000, "_meta" -> meta)))
  var last = System.currentTimeMillis()
  while true do
    val ls = lines
    while seq < ls.size do
      val (from, text) = ls(seq).split(":", 2) match
        case Array(f, t) => (f.trim, t.trim)
        case _ => ("someone", ls(seq))
      seq += 1
      send(ujson.Obj("jsonrpc" -> "2.0", "method" -> "notifications/events/event", "params" -> ujson.Obj(
        "eventId" -> s"msg-$seq", "name" -> "room.message", "timestamp" -> java.time.Instant.now().toString,
        "data" -> ujson.Obj("seq" -> seq, "from" -> from, "text" -> text), "cursor" -> seq.toString,
        "_meta" -> meta)))
      last = System.currentTimeMillis()
    if System.currentTimeMillis() - last > 15000 then
      send(ujson.Obj("jsonrpc" -> "2.0", "method" -> "notifications/events/heartbeat", "params" -> ujson.Obj(
        "cursor" -> seq.toString, "_meta" -> meta)))
      last = System.currentTimeMillis()
    Thread.sleep(300)

@main def spike(): Unit =
  val in = BufferedReader(InputStreamReader(System.in, "UTF-8"))
  log("--", "started")
  Iterator.continually(in.readLine()).takeWhile(_ != null).filter(_.nonEmpty).foreach { line =>
    log("<<", line)
    val m = ujson.read(line)
    val id = m.obj.getOrElse("id", ujson.Null)
    m.obj.get("method").map(_.str) match
      case Some("initialize") =>
        result(id, ujson.Obj("protocolVersion" -> m("params")("protocolVersion"),
          "capabilities" -> ujson.Obj("tools" -> ujson.Obj(), "extensions" -> ujson.Obj(Ext -> ujson.Obj()),
            "experimental" -> ujson.Obj(Ext -> ujson.Obj())),
          "serverInfo" -> ujson.Obj("name" -> "events-spike", "version" -> "0")))
      case Some("tools/list") => result(id, ujson.Obj("tools" -> ujson.Arr()))
      case Some("events/list") => result(id, ujson.Obj("resultType" -> "complete", "events" -> ujson.Arr(descriptor)))
      case Some("events/poll") =>
        val cur = m("params").obj.get("cursor").flatMap(_.strOpt).map(_.toInt)
        val ls = lines
        val from = cur.getOrElse(ls.size)
        result(id, ujson.Obj("resultType" -> "complete", "events" -> ujson.Arr.from(ls.drop(from).zipWithIndex.map {
          (l, i) => ujson.Obj("eventId" -> s"msg-${from + i + 1}", "name" -> "room.message",
            "timestamp" -> java.time.Instant.now().toString, "data" -> ujson.Obj("seq" -> (from + i + 1), "text" -> l))
        }), "cursor" -> ls.size.toString, "truncated" -> false, "hasMore" -> false, "nextPollMs" -> 2000))
      case Some("events/stream") => Thread.ofVirtual().start(() => stream(id, m("params")))
      case Some(other) if !id.isNull =>
        if other == "ping" then result(id, ujson.Obj())
        else send(ujson.Obj("jsonrpc" -> "2.0", "id" -> id, "error" -> ujson.Obj("code" -> -32601,
          "message" -> s"Method not found: $other")))
      case _ => ()
  }
