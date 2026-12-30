# The research runner

How the research unit runs a research: a search, asked of it by the chat agent through
the tool `research/run`, by the daemon's own deep dive, or by any caller of `POST /research-runs`; what it is
composed of, what it is held to, the seat and the sessions it goes out in, its rounds, the review its document
passes before it is filed, its branches, and how its result is filed and told. Agency supplies the role's
sessions, read from the role's configuration; everything else of a run is this unit's.

A question worth a document goes through `research/run`; a question after one value or one fact is the chat
agent's own web search, not a research. A research runs nowhere else. It is not a role a chat agent takes up,
not a job on the queue and not a subagent
started to search: a research asked outside this runner files no document, makes no briefing and opens no share
link, because those are what the runner, and nothing else, gives a run.

## The keys

- **A run is asked at a key:** `search`, the one every research of the web goes out at, and `references`, the
  drawing service's. Every key goes out on agency's search line and holds the role the settings name for it
  (`docs/settings.md`, `[runner]`), on the provider, the model and the effort that role's configuration gives
  the agent it goes out as — its seat — unless the ask names a road of its own (「One run, step by step」). Its
  turns go out on the road its session was started on, which agency reads off the session, and carry no work
  parts of their own.
- **Each key has its settings** (「What a run is held to」) and its rounds (`prompts/runner.toml`). How far a
  `search` run digs is set by the map it carries (「The mind map」).
- **A references run is asked by the drawing service** through `POST /research-runs`, never by the chat
  agent's `research/run`: its options name the subject's key and kind, the dossier's language, the candidate
  limit and the image engines (「The references dossier」). It is filed for the drawing service and told to no room.

## What a run is held to: the research settings

- **One set, the owner's,** kept in the store and changed through `PUT /research-settings`; where nothing was
  changed, the settings file's `[research_settings]` stand (`docs/settings.md`):
  - **the branch role:** the role a search's branches go out as, one agency's `GET /roles` lists;
  - **each key's branches:** how many branches a run of it may open;
  - **each key's budget:** how many pages its first answer may fetch, and how many each branch may. The request
    states it as a ceiling; the record carries it as `pages` and `branchPages` for the web tools that hold a
    run to it;
  - **the fetch strategy** (`direct-then-browser`, `browser-first` or `direct-only`) and **the gaps** between
    two direct requests to one host and between two requests to one search engine, each null where the web
    tools' own default stands.
- **The settings travel on the run's session record** under `labels.research`, written by agency from the
  `labels` this unit hands at the session's start: `run` (this unit's run id), `owner` (who asked),
  `source` (the line), `role` (the branch role), `branches`, `pages`, `branchPages`, `chat` (the room, 0 where
  none), `strategy`, `hostIntervalMs`, `engineIntervalMs`, `rulebooks` (the rulebooks the run is handed for the
  reader), `provider` and `model` (the run's road), and, on a run allowed branches, `branchesAt` (this unit's
  base address), which the web tools' branch tool asks a branch at.
- **The capabilities a record keeps** are the settings' `runner.capabilities`, handed as `toolsAllowed`, less
  `web.branches` where the run may open no branch and less `web.rulebooks` where it is handed no rulebook.
- **The search engines' state** is read through the tool host's call of whatever fills
  `common/search-engines` and answered beside the settings; where nothing fills it or the tool host cannot be
  asked, the answer says why instead.

## The line's instructions

- **The rulebooks are skills.** The research skills (`bmo-research-kinds`, `bmo-research-products`,
  `bmo-research-restaurants` and the rest) are this unit's, under `prompts/skills/`; the plain-writing one,
  `bmo-docs-plain-writing`, is the skills repository's (bmo-skills). `prompts/runner.toml` names which a run is
  composed of, `bmo-research skills` prints those names, and the release build places each one the commit does
  not hold, with that repository's own placer, under `prompts/skills/` of the release, so an artifact packed
  from it carries them all (`docs/api.md`, 「The command」). A deployment offers that folder to the agents agency
  runs by `env/harness-skills/research.toml` under the data root, which the service's removal takes away, so
  they read the same text where this service is installed and none where it is not. A run reads a skill's
  body, its front matter left out, from the folder the settings name (`[runner]`, `skills`), else from `prompts/skills/` in the release the running binary stands in; a
  skill that is not placed there, or lacks the section a run is given, refuses the run as a broken prompt.
  The rule against destroying the system is the platform's, not a skill: this unit keeps its copy under
  `prompts/rules/` and ends every run's instructions with it.
- **A search's system prompt** is composed here as the run is asked: the search task
  (`prompts/search/task.md`) with the web namespace's listing set in its `{tools}` mark, then the search
  rulebooks in the order `prompts/runner.toml` names — those binding only some searches given by the one
  section deciding whether each applies, the others whole — then the plain-writing rulebook and the rulebook
  against destroying the system. The search task and the branch instructions tell a session holding the Agent
  tool to hand bulk searching and page reading, and checks of a claim against its page, to `Explore` subagents on
  the model the agent's road sets for subagents, writing the result itself. The listing is the tool host's: the `listing` line of every tool under the
  namespace `web`, by its order. A search whose listing cannot be had is refused 503 and nothing is asked.
- **A rulebook binding only some searches** is read whole by the run, once its deciding section says it
  applies, with `research/rulebook`, which answers the rulebooks the record names under `rulebooks` alone,
  each followed by the asker's own rule for its kind where the asker keeps one (`docs/settings.md`, 「A
  person's own rules」): the restaurant rulebook's filter is the asker's own where they keep one, else its
  default rule.
- **A review's system prompt** is the search-kinds rulebook's section on the shape of a body
  (`prompts/runner.toml`, `[review]`) and the rulebook against destroying the system, and nothing of the
  search's task: the review judges a document and never writes one (「The review」). It is composed here from
  the same placed skill, so a review reads the rule its document is held to in the words the writer reads it
  in, and it is composed when the run is asked: a skill not placed, or short of that section, refuses the run
  as a broken prompt before anything is researched. The review's question, the rewrite's and the page check's
  are English whatever language the document under them is written in (「The request is in English」); the
  document is handed as it stands, since that is what its reader gets.
- **A references run's system prompt** is the references task (`prompts/references/task.md`) with the same
  listing, the references rulebook (`bmo-research-references`) whole, the plain-writing rulebook and the
  rulebook against destroying the system. The run's record names that one rulebook under `rulebooks`, so
  `research/rulebook` answers it and no search rulebook binds the run.
- **A branch's system prompt** is the branch instructions (`prompts/search/branch.md`) with the same listing,
  and the rulebook against destroying the system. Agency puts the platform's harness opening before each.
- **The request** is the request template filled with the ask: a search's the question, who asked, when, the
  options, the branches it may open and its budget line; a references run's the subject, its key and
  kind, who asked, when, the dossier's language, the candidate limit, the image engines and its budget line.
  A mapped search's request also names its nodes and links (「The mind map」).
  None of them names a span of time: nothing of a run is bounded by a clock (「Nothing of a run is clocked」).
- **The request is in English.** The question it is filled with is handed over in English, put into English
  through the gate where it holds a letter outside the Latin script (`docs/api.md`, 「Calls this unit makes」).
  A room's research is written and narrated in the `language` its ask names, `ko` or `en`, else in the language
  of its question's script, which the request says where it is not English; a deep dive's page and a references
  dossier have languages of their own and are followed by none. The run keeps the question as asked. The rounds
  and the scope check are handed the same English, and a branch's angle is put into English the same way before
  its card is asked or its seat settled.

## One run, step by step

1. **The ask:** `POST /research-runs` with the key, the question and, where they are known, who asked, the
   options, the room the result is for, and the provider and model the run is to go out on. A key that is no
   research key, an empty question or a provider named without its model is refused 400. The daemon's deep
   dive asks its runs of the same runner, on the road its category goes out on; nothing of a place is handed
   to a run, and a run on a watched road asks its own card (`docs/design.md`, 「A node pulls」 and 「The
   engine a run needs」).
2. **The composition:** the settings read, the system prompt, the review's own instructions and the request
   composed; a search with no web listing is refused 503, and a run whose review prompt cannot be composed is
   refused as a broken prompt before anything is asked (「The line's instructions」).
3. **The seats:** the run's role is read from agency (`GET /roles/{role}`), which answers its agents in the
   order a run looks for one, each with the provider, the model and the effort of its own road; a run a
   supervisor asked (`askedBy`) reads it for that supervisor, which answers only the seats its account may take,
   each with the supervisor's roads it follows its asker on, and with the roads that supervisor's research setting
   names (`askerResearchRoads`). The run's seats are first those setting roads, each naming no agent and its
   road whole. Then, where the ask named no road, come the roads picked for research in the console, which the
   role's read tells under `functions` as `research`, each the same way; where none is picked, come those agents
   that are switched on, each on the supervisor's roads it follows first and on
   its own road after them, an agent naming no road and following none taking no seat, in that order. A run no
   supervisor asked has no setting roads; a road named by the
   ask keeps only the agents standing on it, and an ask naming a model alone names it on the provider the first
   of the role's agents that holds it under, since a road names its provider and its model together. Where no
   agent of the role stands on a road the ask named, the run has one seat naming no agent and that road whole,
   which agency then walks alone. A role that cannot be read refuses the run with agency's sentence — 503
   where agency was not reached or failed on its own side, 502 where it answered that it holds no such role.
   Where `research` is off or rests, or an ask naming no road has no seat, the run is refused 503 with why and
   where an agent is picked, and nothing is left standing. A run already asked is not stopped by the feature
   going off.
4. **The answer at once:** 202 with the run's id, its key, its state (`waiting` until a session of it has
   started, `running` from then on) and the road of the seat it was read for first — the one the ask named
   where it named one. The road the run went out on stands in its row
   once its first session started, which may be another seat's.
5. **The card:** where the seat's road is one the engine watch names and the run holds no demand, the
   card master is asked for one card of that road's service, standing in the watch's pool at the watch's
   rank, and waited on until it is granted however long that takes and with no clock of this unit's. The run
   holds that card across every session of it and gives it back as it ends, read once more first so the
   reason it no longer carried the run stands for the try's end. Where the walk moves to a seat of
   another road, the card is given back first (`docs/design.md`, 「The engine a run needs」).
6. **The session:** agency's `POST /sessions` with `scope` `role`, `role` the run's role, `agent` the seat's
   agent, `line` the line, `systemPrompt` the composed instructions, `labels` `{research: <the run's
   record>}`, `toolsAllowed` the run's capabilities, and `demandId` the demand it stands on where it holds
   one, and, on a run a supervisor asked, `askedBy` that supervisor with the seat's road named whole, since it
   may be one of the supervisor's roads. It names no folder and no `boundMs`: the session runs as that agent on its road, its effort and its
   machine read off its row by agency, at the line's own directory, and no turn of a run is cut (「Nothing of
   a run is clocked」). It asks no slot and stands in no role's line, so nothing waits on how many runs the
   role has agents for. Agency answers the session's id, `<role>@run:<n>`, which every later call on it
   names. Where agency answers 409 `road-closed` that no road of the role can carry the run now, the next
   seat is asked in its place, and the run's log line on going out names the road it went out on, why that
   seat stood in the walk (the road named, the supervisor's research setting, a road picked in the console, a road followed, the agent's
   own), and each road passed over with agency's sentence; once every seat is closed the run waits, and the seats are walked again with
   the role read anew, which is where a change of the role's model, its provider or its agents reaches a run
   that has not gone out yet. A session agency cannot start for another reason ends the run with no answer:
   cut where agency was not reached or failed on its own side (「A cut run」), failed where it refused
   what was asked.
7. **The scope check and the first turn:** a deep dive's advisory is judged before its research, as one turn
   of the session named `research-<run>-scope`: the question `prompts/runner.toml` holds under `[scope]`, the
   advisory's own fixed builds against the floor its task names, answered with one line. `OUT OF SCOPE` means
   every fixed build appeared before the floor: the run closes `skipped` at once, files no document and tells
   no one, and the queue keeps one line naming the floor. Any other answer, a turn that wrote nothing, or a
   shape that is not an advisory goes on to the first turn.
   The request is then asked as one turn of the session (`POST /sessions/{id}/messages`) carrying the
   turn's own parts — a fresh resume, the name `research-<run>`, the title, the room or 0, no words heard and
   no variables — its road, effort and folder the session's, waited on until it ends (「A turn's send」); what
   it wrote is its whole text (「What a turn wrote」). A run that continues from an earlier run's result asks no
   first turn: that result is its first answer (「A run that continues」).
 8. **The rounds:** the key's rounds, or those a continuing run has left (「A run that continues」), are
    asked of a session of their own, started the same way as the run's seat, with the round's record (the
    run's with `branches` 0 and no `branchesAt`) and the capabilities less `web.branches`
    and `web.rulebooks`; its start ends the first answer's session (「What a run waits on」). One turn each,
    named `research-<run>-<round>`, each prompt the round's question, the task as the run was given it and the
    answer written last (「The rounds」). The last answer is the run's result. A rounds' session that does not
    start leaves the first answer standing as the result, in the session the run stands in.
 9. **The whole document and the dossier:** in the session that wrote the result — the rounds' session, else the
    first answer's where the key has no rounds, started as its seat for them where the run asked no first
    turn — a deep dive's result short of its shape is asked once more for the whole document (「The deep dive's
    page」), and a references run's answer whose last fenced block is not the dossier is asked once more whole
    (「The references dossier」).
 10. **The review:** the document is handed to a review session on the review's road, and each fault its
    answer names sends the whole document back to a session of the run's own standing for a rewrite, until the
    review passes or its sends are spent (「The review」). A references run is read over by no one and goes
    straight on.
 11. **The narration:** a document that carries no `LISTEN:` script is asked for one, of a session of the run's
    standing that opens no branch (「The narration」). A references run carries no narration.
 12. **The end:** the session the run last stood in is ended (`DELETE /sessions/{id}`), every session before it
    ended already (「What a run waits on」), and the card its road needed is given back to the card master; the
    result is drawn into its document and filed (「The document」; a deep dive's held to its shape first,
    「The deep dive's page」), and the run is closed in the ledger with its outcome, the document and its link.
    A run closed `skipped` files no document and closes with the floor it was judged against as its one line.
    A run told to its room then has its document's narration spoken and attached, and its room is told once
    the sound is (「The narration's sound」, 「The room」). Every step is written into the run's log.

## Nothing of a run is clocked

- **A run ends when its work ends:** its last turn answered, a step of it failing on its own, or a loss
  (「A cut run」). No span of time ends, refuses or shortens any of it: the record names no closing time, so
  the web tools stay open to the run for as long as it works, held to its page budget alone; the rounds are
  asked in turn to the last; no session this unit starts names `boundMs`, so agency cuts none of its turns;
  no turn's send carries a clock of this unit's; and a road that cannot carry the run, its own card and a
  branch's card are waited for however long the roads and the card master take. Agency being away is waited out
  the same way (「Agency away」).
- **A turn whose agent never ends is stopped, never timed out:** the owner interrupts it through agency, by
  the run name it goes out under (「One run, step by step」), and the turn answers with what it wrote by then,
  the run going on from there as from any turn that answered; the daemon's stop or restart leaves the run to
  go on after the start (「A stop」, 「A restart」). The owner stops one run at once with `POST /research-runs/{runId}/stop`: its
  row closes as cut, its task leaves the work it is in, and its sessions are interrupted and ended, with no
  room told.

## What a run waits on

- **A research run asks no slot and stands in no role's line.** Nothing of one counts how many agents the role
  has switched on, and none makes an agent busy while it goes (agency's `docs/role-slots.md`, 「Who takes a
  slot」), so runs are never queued behind a role's cap. What a run waits on is what is not free in truth: the
  card master's grant of a card where its road is an engine the watch stands, a road of its role that can answer
  now, and, for the daemon's deep dives, the machine's room for one more launch (`docs/design.md`, 「A node
  pulls」).
- **The run's sessions stand one after another:** the first answer's, then the node passes' where the run is
  mapped, then the rounds', which also asks the whole document and the fill, then the review's, then the
  document writer's again for each rewrite and for the narration. Each is started before the session the run stood in is ended, and every session is ended once its
  work is over, so no session stands open for nothing. The review alone goes out off the run's
  seat, on the review's road (「The review」), and costs the run one session start apiece. Each session is started with the instructions, the record and the capabilities of its own
  kind, and what the run stands on keeps what the session on it was started with, so a session started again
  after agency lost it is of the kind it replaces and never another (「Agency lost the session」). The run's
  turns go out each under a run name of its own.
- **A branch's and a page check's session carries one turn each,** started as a seat of its own and ended once
  that turn is over. A notice to a repository's worker is the one research work that still takes a slot: it is
  the lock of one checkout, which no other run of that checkout holds while the notice is being read, and it is
  given back once the notice's turn is over (「The notices」, `docs/api.md`).

## A turn's send

- **A turn is waited on until agency answers it,** however long the card its model needs takes to be granted
  — a voice, a bench or another run holding it — and however long the turn then writes.
- **A turn whose card was taken** ends `card-taken` (agency's `docs/api.md`, 「sessions」). What it wrote is
  unfinished and is not its answer: the same turn is sent again at once, whatever it wrote, and agency holds it until
  the run's demand is granted again. The run keeps the fact, so a try that later fails is the eviction's
  (`docs/design.md`, 「The engine a run needs」).
- **Each turn is sent under a `key` of its own,** the same on every send of that turn and never given to
  another turn: a send agency did not answer goes again under it and attaches to the turn agency still
  carries, or is answered with that turn's end once it has ended (「Agency away」). A turn sent again for its
  taken card is a turn of its own, under a key of its own.
- **A turn of the run's own is journaled** (`docs/store.md`, `research_turns`): its row, with the session and
  the key, is written before each send leaves, and ends on agency's own answer or failure alone, a send this
  unit's stop ended staying in flight.
- **A send answered 409 `session-busy`** finds its session still in a turn that an earlier send of this unit
  lost on the way, which agency carries to its end all the same. It waits for that turn's end: the session's
  state (`GET /sessions/{id}`) is read every two seconds until it names no run, and the turn is then sent
  again, as many times as it is answered busy. A session agency no longer holds (404) is a loss (「A cut
  run」).

## The mind map

- **A mapped run's result is a map around its subject:** each section a node, held to the nodes of a preset
  (`docs/api.md`, 「presets」).
- **`default` is for any question, `product` for one thing somebody made.**
- **Which runs carry a map:** a room's `search` that of the preset it names; a room's `search` naming no
  preset and continuing no earlier run takes its owner's default preset, and where there is none picks a shared
  one in its choice turn before its first turn; a deep dive that of its category's preset, none where the
  category names none; a `references` run never.
- **A run's owner** of presets is the one `POST /owned-presets/{owner}/research-runs` names, else the one its
  room is paired with (`docs/api.md`, 「owned presets」). A named preset is that owner's own, else the shared one.
- **A `survey` map is for a question after the values several official sources state:** each subject's
  official page is read, each value is cited with its page and date, and no maker figure is taken as a
  baseline and no community review is added; it is not a deep dive, as `simple` is not.
- **The choice turn** is named `research-<run>-preset` and lists every preset the store holds, each as its
  name, its purpose and its nodes' keys. Its first non-empty line, trimmed, must equal a preset's name; an
  empty answer, one naming no preset, or one that did not come back takes `default`, which the run's log
  notes. The map and the request are fixed then, and the map is kept on the run's row.
- **The run keeps a snapshot** of the preset as it was asked: its nodes less the optional ones the ask does not
  `include`, and the links between those. A run that continues another takes that run's snapshot.
- **The request names each node** by its key, its name in the run's language and what it holds, then the
  links.
- **The result writes the map in map lines** under a `SECTION:` line: `NODE: <key>` marks the section as a
  preset node, `UNDER: <section name>` hangs it under another, `LINK: <section name> :: <relation>` links it to
  another.
- **The document draws no map:** a section marked with `NODE:` is a section like another; its map lines stand
  nowhere in it and no diagram or links line is drawn for the map. A `mermaid` block a result writes itself
  is drawn as written.

## The node passes

- **A mapped run digs into its map node by node,** after its first answer and before its rounds: one turn per
  node, named `research-<run>-node-<n>`, asked the pass question (`prompts/runner.toml`, `[nodes]`) with the
  node and what it holds, then the task and the result as a round's prompt is made. Its answer is the whole
  result again, kept as what the run wrote.
- **The order** is the nodes the passes of the runs before added and left undug, then the run's own nodes as
  the preset orders them, then the nodes this run's passes added to the result, each once, up to `per_node` of
  `[nodes]` passes for each node the map holds, so the size of the map bounds how far a run digs.
- **All passes share one session,** started as the run's seat with a page budget of `pages` of `[nodes]`,
  opening no branch and holding the rulebook reader.
- **A pass that does not answer, or whose answer carries no section where the result had some,** leaves the
  result standing and ends the passes.
- **Each answered pass is kept as `node:<key>`** among what the run answered, and each node it added as
  `added:<key>` (`docs/store.md`, `research_runs`).
- **Study material (`KIND: learning`) carries no map:** it takes no pass and lacks no node.

## The rounds

- **Each key's list** stands in `prompts/runner.toml`: a `search` run asks every question in turn — what the
  task must establish, the sources it needs, the facts checked against a second source, the coverage of the
  question, the facts written into the brain, and the final answer. A references run asks every question but
  the brain's, since the subject record its dossier leads is the drawing service's to write. A list ends in
  `final` and holds it nowhere else.
- **A round's prompt** is its question, then the task as the run was given it under a heading of its own, then
  the answer written last under another. Each round is a fresh turn: the session carries nothing between them.
- **A round that does not answer** leaves the answer written last standing as the result.

## The fill

- **A search's result is checked by the runner, not only asked for,** once its rounds are done and before it
  is held to its shape (「What a result holds」): every result is read for its sections, and one that carries
  product entries (`===ITEM===`) for its products as well, for what it left unfilled —
  - every section, from its `SECTION:` line to the next section, the first entry, the verdict, the unconfirmed
    part or the narration, that shows no picture the document keeps, a block the document draws (a chart or a
    diagram) being none. Study material (`KIND: learning`) has no `SECTION:` lines; its sections are its
    markdown headings, each up to the next heading, leaving out a heading with no text of its own and the last
    top-level heading, its unconfirmed list. A section that states why it stands without a picture, on a
    `PICTURES: none :: <where it was looked for>` line, is unfilled all the same, as a product is (below);
  - every node of the run's map that no section is marked as (「The mind map」), judged filled once a section
    is marked with its key;
  - every cell of its tables that reads `unchecked`, named by its row's first cell and its column's head;
  - every row of its tables whose first cell names no page, a markdown link to the product's own page;
  - every product it carries, by its table row or the `NAME:` of its entry, that has no picture of its own,
    whether or not it states a reason for standing without one: a reason alone counts as unfilled and is said
    beside the gap. A product's own picture is an `IMAGE:` line standing inside
    that product's entry, or one written outside every entry whose own fields name that entry, and only a line
    the document keeps counts, by the rule 「The document」 states: the checker reads the result the way the
    reader is shown it, so a picture no reader ever sees fills nothing, and a picture shown for one product
    fills nothing for another. The reason is the entry's own `PICTURES: none :: <where it was looked for>`
    line, saying a picture was searched for and none passed; the fill is asked for the picture all the same,
    and the line is read by the run alone, the document drawing nothing for it. Written loose in the body it counts for no entry, and a
    `PICTURES:` line naming no reason states a fact alone.
- **A result short of any of them is asked to fill them,** in a session of its own started as the run's seat
  with a page budget of its own, `pages` of `[fill]` in `prompts/runner.toml`, opening no branch and holding
  the rulebook reader: it read nothing of what the task turn read, and it is held to what the products and
  pictures rulebooks set. The fill's question with the list of what is unfilled and the orders for what it lists,
  the section order where a section is asked to be shown, the product order where a product is asked about
  and the node order where a node is missing (`section`, `product` and `node` of `[fill]`), then the task and
  the result as a round's prompt is made.
- **What the answer filled is read off what it was asked, not off how many gaps it counts,** since the answer
  is held to the result's shape at the same time and may change the products it carries. The turn's text is
  read again the same way, and a gap of the list still stands where the answer carries the same product row
  (one whose name the other's name contains) with that cell reading `unchecked` again, or naming no page
  still, or where a product it was asked to show keeps no picture the document keeps, whatever reason it states,
  or a section of the same name still shows no picture, whatever reason it states. Of
  what it was asked: what no longer stands is *filled*; what stands is *unfilled*; a gap whose product the
  answer carries no more, neither the row of its table nor, for a picture, the entry of it, nor the section of
  that name, is *left out*,
  which counts for nothing filled, as leaving a product out is not filling what was asked of it. What the
  answer leaves that it was never asked about is said beside it and bars nothing, so a fill that brings in a
  further candidate and marks its unconfirmed cells
  honestly is not thrown away for it. The answer stands while it fills at least one of what it was asked, and
  the fill is asked again, of what that answer itself leaves, at most `rounds` times. A fill that fills
  nothing of what it was asked, that loses every product entry or every section the result carried, or that
  does not answer stands down,
  and the answer before it is the result.
- **The run's log names what was found unfilled and what stayed** under `fill`, each round saying how many of
  what it was asked the answer filled, how many of the sections and of the product pictures it was asked for it
  filled and how many products it left without one, what stays unfilled, what products it left out and what it leaves that it
  was not asked about, so a result filed with a cell still `unchecked` says it was asked for and why it could
  not be had. What the last note lists is what the result that was filed itself leaves.
- **The fill's last word counts the products of the result that stands as to being seen:** how many carry a
  picture of their own and how many are left without one, then names those that state only why none could be
  found and those that carry neither.

## What a turn wrote

- **A turn's text is the whole of what it wrote.** Agency answers a turn with its `answer`, which may be its
  last text block alone, so a result written in more than one block is never read from it. Every block the turn
  wrote is read off the session once the turn has ended (`GET /sessions/{id}/output`), as one text, and used
  only where it names the turn's own `run` and that run no longer goes; agency holds it in memory alone, so
  where it cannot be read the `answer` is what the turn wrote. Where that text holds more than the `answer`,
  what the turn wrote is the text from its last result head to the end — the last `ANSWERED:` or `TITLE:` line
  and the head lines right above it — or the whole text where it holds none. Where it holds no more than the
  `answer`, the `answer` is what it wrote, and the text where it names none.

## Branches

- **A run allowed branches opens them with the web tools' branch tool,** which asks this unit's
  `POST /branches` under the tool's own key (`docs/api.md`, 「research runs」). The allowance is counted
  here, per run: an ask past the checks of the run's state and its allowance counts against it, whatever then
  becomes of it.
- **A branch's lost turn is asked once more** on a session started again, a turn taken up after a restart
  counting that send as the one.
- **A branch is known by its run and angle,** kept in the journal from the ask (`docs/store.md`,
  `research_turns`). The same angle asked again of the same run is not counted again: one that ended answers
  its kept end, one whose turn went out is attached to it under its key (on a session started again where agency
  lost the first), and one that had sent nothing goes on under its index. Two asks of one angle are carried one
  after the other.
- **A branch** is a session of the settings' branch role, going out as one of that role's seats that stands on
  the run's road — the seats walked in the order the role gives them, on the search line and the branch
  instructions, with the record the run's and `branchOf` the run's id, `pages` the run's `branchPages`,
  `branches` 0 and no `branchPages` or `branchesAt`. A road that cannot carry the branch now
  sends it to the next seat of it, and once every road is closed the branch waits, while its run is running and
  however long the roads take. Its one turn carries the angle, framed as data; the turn is waited on until it
  ends (「A turn's send」), and the session is then ended.
- **A branch delegates its reading** to subagents where its session holds the Agent tool, as the search does
  (「The line's instructions」).
- **A branch of a run holding a demand** asks the card master its own first, for the service the engine
  watch maps the branch's model to, `within` the run's demand, and waits for the grant however long it takes,
  while its run is running; its session stands on that demand, naming it as `demandId`, and it is given back
  as the branch ends (`docs/api.md`, 「The engine」).
- **A branch ends** `completed` or `failed`, its session ended and its demand given back; a caller that lets go
  of the ask ends it the same way, and one that had not ended leaves the journal. This unit's stop answers a
  waiting ask 503 `stopping` and keeps the branch, its session and its card, for the same ask after the start.
- **A branch nobody will ask for again is ended:** once a turn sent before a restart has answered, and as the
  run's work ends, each unfinished branch is interrupted, its session ended and its card given back.

## The document

- **Every result that may be filed leaves a document,** filed with the documents service's `POST /documents`
  and given a share link with `POST /shares` that ends a day after it is made; the document stays in the
  archive. The result is the voyager's structure lines (`prompts/search/task.md`); the document is made of
  them and carries none of them:
  - **its head:** the title the `TITLE:` line — a noun phrase naming the subject, never a sentence or a
    verdict, at most 15 Korean syllables or 30 characters in English (`docs/design.md`, 「Reports and
    rooms」) — the description the `TOPIC:` line, the kind `learning` where
    `KIND: learning` says so and `search` otherwise, `actorName` `research`, `scope` the room, and the labels
    `research` (the run's id), `key`, `query`, `category` (the key, the archive's category for the document;
    the documents' reader), and `keywords`, `rule` and `topic` where the
    result writes them.
    The `ANSWERED:` line is the run's own and stands nowhere.
  - **its body:** each block a section under a heading in the run's language: the ask's `language` where it
    named one, else Korean where the question holds Hangul and English otherwise, the words of
    `prompts/search/document.toml` (Korean where the question holds Hangul, English otherwise): the verdict
    under the answer, a `SUMMARY:` block a result still writes folded into the answer's text (the answer itself
    where it writes no verdict), each `SECTION:` under its own name, the unconfirmed list, and the sources
    last, one link a line, titled by what each supports. A set's entries stand as sections of their own; a menu
    as its own list.
  - **its pictures:** a picture the result names with an `IMAGE:` line, only where the block the line stands
    in closes with a `SOURCE` line — the source entry it belongs to — and left out entirely where no source
    entry names it. Each is fetched through the tool host's raster slot under the run's pacing
    name, which checks the address and every redirect and answers the picture in its own type; at most
    thirty-two, each fetch waited on until the reading answers or its connection breaks. A picture answered is
    attached beside the document as `picture-<n>.<ext>` (`POST /documents/{id}/attachments`, its type
    the reading's), and a room's document's body names it as it is filed; a picture the archive refuses is
    drawn from its address and the body set again with `PATCH /documents/{id}`. A picture not answered is
    drawn from its address. Its caption is the result's caption and the source entry's title,
    so a reader sees what the picture shows and where it came from.
  - **its marked pictures:** the `MARK: <x> <y> :: <label>` lines directly under an `IMAGE:` line mark places on
    that picture, `x` and `y` shares from 0 to 1 of its width and height from its top left; a line placing its
    mark off the picture or giving it no label marks nothing. A picture with marks stands in the body as a
    fenced `figure` block instead of a markdown image: JSON holding `image` (the name or address the image
    would have carried), `caption` and `marks`, each `x`, `y` and `label`.
  - **its charts and diagrams:** a fenced `chart` block (a Vega-Lite spec as JSON) and a fenced `mermaid` block
    stand in the body as the result wrote them.
  - **nothing that only says something is absent:** a `PICTURES:` line is read by the run's own checks and
    never drawn (「The fill」 reads it as the entry's answer to the demand for a picture of its own). An
    `ADDRESS:`, `MAP:`, `ROADVIEW:`, `RELEASED:`, `NEWER:`, `STOCK:` or `DEAL:` line whose first field is empty,
    `none` or the language's word for it (`absent` in `prompts/search/document.toml`) is left out, a
    `REVIEW:` line with such a rating is drawn without the rating, and an `UNCONFIRMED:` heading with nothing
    under it is left out.
  - **a step left unfinished:** an `UNFINISHED:` line is drawn as an item of the unconfirmed part, the part made
    before the sources where the result has none (「A step left unfinished」).
  - **the narration:** a `LISTEN:` script is lifted out of the body and given to the document as sound: a
    run told to its room has it attached at the document's head (「The narration's sound」), a deep dive's
    page beside its page (「The deep dive's page」).

- **A document is its run's owner's.** The run keeps the account or the organisation unit its ask named
  (`docs/api.md`, 「The wire format」), a deep dive's run the one its item was asked for; every call the run
  and its document's later finishing make into the documents service (the filing, its pictures, its share
  link, its narration's sound, its page drawn again, the read of whether it is gone) names that owner, so the
  document is filed as theirs and read as they reach it. A run that names none owns nothing: its calls are not
  made and fail as any failed call of the archive does (`docs/api.md`, 「Calls this unit makes」).

## The references dossier

A `references` run builds one reference dossier for drawing one subject: what the subject looks like, the
features a drawing must keep, what must not be drawn, and the pictures a drawing may be built from.
It is asked by the drawing service through `POST /research-runs` and is filed in the archive for that
service to read. No room is told and no narration is made; the run's row answers its end and its document.

- **The ask** names `key` `references` and a `query` naming the subject, and names its `options` as an object
  (or the same JSON as a string): `subjectKey` (the subject's key in the brain, which the drawing service
  builds), `kind` (`character`, `person`, `place`, `object`, `style`, `work` or `other`), `language` (`ko`
  or `en`, the language of the person who asked for the draw), `candidateLimit` (1 to 24, 12 where none is
  named) and `imageEngines` (a subset of the three below, all where none is named); an option the key does
  not name is not read. An ask without its options, an unknown kind, language or engine and a limit outside
  the bound are refused 400. The options stay on the run's row.
- **Its sources are the web namespace's image engines,** the three the design names: Openverse, Wikimedia
  Commons and Unsplash. The run asks them through the images category of the web tools, and reads each
  candidate's fields from the source's own API or page. No `sources` registration is added and the daemon's
  scan (`docs/sources.md`) answers its categories, not this key; a fourth engine is added to the web
  namespace's roster and to the key's list together, in the change that adds it.
- **The answer is the dossier as JSON,** in one fenced code block, and the body filed is the dossier drawn
  from it. Its object holds `subject` (`name`, `aliases`, `kind`), `description` (a short, factual account of
  the appearance), `features` (what a drawing must keep), `constraints` (what must not be drawn, and why),
  `candidates`, `sources` (`url` and what it supports) and `unresolved` (what could not be found, and why).
  Each candidate holds `url` (the picture's own address, never the page), `pageUrl` (the page it came from,
  null where none stands), `title`, `creator`, `publisher`, `retrievedAt`, `licence` (`id`, `url` and
  `attribution`), `mediaType`, `width`, `height` and `note`.
- **Nothing is invented.** A candidate without an address that reads, a media type or both pixel dimensions
  is dropped, and the reason stands under `unresolved` in the dossier's language. A candidate whose
  dimensions, media type or licence a source does not state is not guessed at. The run's
  own moment stands as `retrievedAt` where the answer names none. Candidates are deduplicated by their direct
  address, and the list is cut at the ask's `candidateLimit`, with the count left out said under
  `unresolved`.
- **The licence decides nothing.** No picture is left out of the candidate list, or kept from a drawing,
  because of its licence, and the run controls nothing by it. The licence is metadata: its `id`, its `url`
  and its `attribution` are recorded as the source states them, beside the candidate's `creator`,
  `publisher` and `pageUrl`, and reported in the candidate table and the JSON. Where the source states no
  licence, the candidate stands with an empty `id` and `attribution` and a null `url`.
- **The language** is the ask's `language`, else the language the question is asked in. The JSON's keys stay
  English; the description, the features, the constraints, the notes, the sources' words and the unresolved
  lines are written in the dossier's language. Names, aliases, licence ids, addresses and figures stand as
  their sources write them. A Korean dossier whose description, features and constraints hold no Hangul is
  asked again whole.
- **A result that is not the dossier** is asked once more for the whole answer, in one more turn of the same
  session named `research-<run>-whole`, the question naming what the block lacks. An answer still short of
  the dossier after that turn is not filed: the run closes `failed` with the reason, and the drawing service
  reads it from the run's row.
- **The filing** is a `search` document. Its title names the subject, its description is the dossier's, and
  its body holds the sections what the subject is, its appearance and the features that must survive, its
  aliases, the constraints, the candidate table, the sources, what stayed unresolved, and the candidate JSON
  as the body's last fenced block, which the drawing service parses. Its labels are `research` (the run), `key` and
  `category` (`references`), `query`, `languages` (the dossier's), `paint.subject-key` and `paint.schema`
  (`references-v1`). No candidate picture is attached: the drawing service fetches the bytes itself. A share link is
  opened where the archive gives one, and nothing of the dossier waits on it.

The dossier is a lead: the drawing service fetches every candidate itself and checks its address, dimensions and media
type before it uses one.

## The narration

- **Every run's result carries a script for the ear,** a run told to its room's and a deep dive's alike; a
  references run is the one that carries none. Where the result its last turn wrote has no `LISTEN:` block,
  or an empty one, the same session is asked one more turn, named `research-<run>-narration`, for the
  narration alone: the narration question
  (`prompts/runner.toml`, `[narration]`), the search-kinds rulebook's (`bmo-research-kinds`) section on the
  narration, the task as
  the run was given it and the answer written last. The narration says what the thing is, the verdict and
  the one thing to know, in plain spoken sentences in the run's language, with no heading, list or
  structure line.
- **That turn's text is the script,** a `LISTEN:` line it wrote itself dropped, set after the result under a
  `LISTEN:` line of its own; the result with it is the run's result and what the ledger keeps as `written`. It
  is asked once the document has passed its review (「The review」), of a session of the run's standing that
  opens no branch, so the words a room hears are the words of the document that is filed.
- **The script is written words.** It keeps names, acronyms and figures as written, since it is the
  narration's transcript as well as what is heard: the speaking service derives the spoken words from it
  (`docs/api.md`, 「The page」).
- **A result still without a script is asked for it again** until it has one: a document's finishing, a
  room's or a deep dive's, asks the narration alone in a session of its own (`research-<run>-narration-<try>`,
  the narration's rulebook section and the rule against destroying the system as its instructions) and keeps the
  script under `LISTEN:` in `written`. A turn that writes nothing, or fails, leaves the document lacking its
  narration, asked again on the next retry wait, and counts toward the failing notice (「The narration's sound」).

## The narration's sound

A run told to its room has its document heard as well as read, as a deep dive's page is, and its room hears
of it once the sound is attached, or without it where the sound does not come soon.

- **The script is spoken as it is written,** in the run's language: the ask's `language` where it named one,
  else Korean where the question holds Hangul and English otherwise, the language the result is written in, so
  the owner asking in Korean hears Korean. It is not translated. The speaking service speaks it in the settings' voice (`docs/settings.md`,
  `[voice]`), the voice a deep dive's narration is spoken in, a script longer than the voice speaks cut at
  its last sentence within it, the run's log saying so.
- **The sound is made the way a page's is** (`docs/api.md`, 「The page」): its synthesis asked under the key
  `research:<documentId>:<language>`, counted anew after one that ended without its sound, kept until its
  sound is attached so the narration has one synthesis living at a time, and followed until it is spoken or
  has failed, however long its card takes. A synthesis that failed, or that the speaking service no longer holds,
  is set aside and the narration asked again on the next retry wait, `retry_minutes` after its try; no count
  of tries ends it.
- **It is attached at the document's head:** `narration-<code>.ogg`, `code` the run's language, with
  `role` `head`, which the archive's listen band plays at the head of the document (the documents' reader).
- **The document's page is kept as a deep dive's is** (`docs/store.md`, `pages`): the language it holds, the
  narration it plays, what it still lacks — `narration-<code>` — and when that is asked again. The document is
  filed with the labels `languages`, its language, and, where its result has a script, `pending`,
  `narration-<code>`, so the archive marks it in progress; the labels are set again without `pending` once
  the sound is attached.
- **The room is told once the sound is attached,** once: the answer in brief and the document's one live
  link (「The room」), its link the documents service's `GET /shares` answers, else one made with
  `POST /shares`, else the link the document was filed with. A result with no script yet
  is asked for it first, within `tell_after_minutes`, and lacks its narration until it has one.
- **A sound that does not come soon does not hold the room back:** where its first try fails, or is not
  attached within `tell_after_minutes` of `[narration]` in `prompts/runner.toml` while it goes on, the room is
  told then, the same brief and link, and the sound is still followed, asked again on every retry wait and
  attached to the document when it is made, with no second telling. A voice that is slow or a road that cannot
  speak the narration thus leaves the result read, never unheard.
- **A sound that keeps failing is told once:** once the document has been tried `tell_failing_after_tries`
  times, the room that asked the run is told, with `research-unheard:<run>`, the document's link, the
  reason and that the daemon goes on trying; the run's log keeps `unheard` only where the room took it, so a
  refused notice is told on the next try.
- The run's log says what the document waits on under `filed`, each sound made or not, and why, under
  `narration`, a voice spoken in instead of the settings' one among them, and the telling under `told`.
- **The run is closed before its sound is made:** its sessions are ended and its card given back, so nothing
  of agency stands for it while the voice speaks. What the document lacks is asked again on every retry
  wait, by the daemon's loop as a deep dive's pending page is, and a restart takes it up the same way.

## A run that continues

- **A deep dive's try continues from the run before it** where that run wrote a result — what the ledger
  keeps as `written` — and was asked the same question: the try hands the runner that run, and the new run
  takes that result as its first answer instead of asking the first turn, so nothing a run wrote is
  researched again because a later step of it failed or was cut (`docs/design.md`, 「Nothing is given up」).
- **A node pass the runs before it answered is not taken again,** and their passes count toward the key's
  `most`. The nodes their passes added and never dug into are dug first; where any round was answered, those
  alone are.
- **A section the runner wrote for a node not established is taken out** of the result it continues from, so
  the node is asked for again.
- **The rounds go on after the last one the runs before it answered,** in turn; that round and those before
  it are not asked again, and a round that went out without answering is asked again. Where `final`
  answered, no round is asked; where none answered, every round is. The runs before it are the run it
  continues, the run that one continued, and so on, each run's own answered rounds read before those of the
  run it continued; the ledger keeps each run's answered rounds (`docs/store.md`, `research_runs`).
- **Then as any run:** the whole document where the result is short of its shape, the review over the document
  it took over — which is the last one its writer wrote, the review's findings and all —, the narration where it
  carries none, and the filing, on the new run's own seat and sessions. Nothing a run established is researched
  again because a review sent its document back, and the review's own turn is what a retry runs again. The run's
  log says which run it continues and from which round.
- **A run before it that wrote nothing,** or that was asked another question, leaves nothing to continue
  from: the try is researched from its start.

## The deep dive's page

A run the daemon asks for its own deep dive is filed differently from a run told to a room: as one page the
daemon finishes, held first to the shape the deep dive asked for.

- **An advisory older than the platform's age floor is never filed.** Before its research begins the run is
  asked the scope turn (「One run, step by step」); where every fixed build appeared before the floor it closes
  `skipped` with no document and no notice, and the daemon leaves the item `skipped` with one line naming the
  floor, which is all the queue keeps of it. An advisory at or after the floor, or one whose fixed-build date
  cannot be read, is researched and filed as it stands.

- **The shape is checked before anything is filed.** The deep dive names the section headings its item's shape
  holds and its opening's headings, in every language a result may be written in (`prompts/document.toml`,
  `[sections]` and `[opening]`), and the item's origin line the page prints. A result is whole, and may be
  filed, only where it carries all of these:
  - the head lines the task requires of every result: the `ANSWERED:` line and the `TITLE:` line;
  - a body that opens with the answer: its first heading the answer's, in the words of the question's language
    (`prompts/search/document.toml`), so a body opening with a section's continuation is never whole;
  - where the shape holds an opening (a manual's and an investigation's), the section saying what the
    subject is and what it is for: a heading of the body holding one of the opening's headings in either
    language, matched without regard to case;
  - at least half of the shape's section headings in one of the languages they are listed in, a heading
    written in Hangul being Korean and any other English, each held by a heading of the body (matched without
    regard to case, a heading's numbering aside).
- **A result short of its shape is asked for once more,** before its session is ended: one more turn of the
  session that wrote it, named `research-<run>-whole`, its prompt the whole-document question
  (`prompts/runner.toml`, `[whole]`) with what was missing set in, the task as the run was given it and the
  answer written last. That turn's text is the result, and it is the one judged; a turn that writes nothing
  leaves the result as it stood. The one asked after a rewrite is named `research-<run>-whole-<ask>` for that
  review ask, and after the settle `research-<run>-whole-settled`. Where the rounds' session never started, the first answer is judged as it is.
- **A result still short of its shape is not filed:** the run closes `failed`, its error naming each thing
  missing — an empty body, a head line, the answer at the body's open, the opening section, or the headings
  looked for — and the deep dive's try fails with that error, so the item waits for its retry and the queue
  shows why; a run that met a loss on the way closes `cut` instead (「A cut run」). No document stands for it
  and no notice goes out.
- **The title** is the `TITLE:` line, a noun phrase naming the subject and its shape, as every run's is
  (「The document」). A body that opens with a heading saying the title loses that heading,
  since the page's head says it.
- **The opening section opens the page's body:** the first section whose heading holds one of the shape's
  opening headings is set before the answer, so the page says what the subject is before its verdict and its
  figures; the result keeps the order it was written in. The Korean side is translated from the body in that
  order.
- **It is filed as a page,** `kind` `page`, its `html` the page drawn in English alone (「The page」), its head
  and labels as a room's document's are, with the label `languages` `en`, `category` its item's shape in place
  of the key, and `pending` `korean`, since its Korean side is still to come; its pictures are kept beside it as a
  room's document's are, and the page draws each from the kept copy where the text names it, captioned with
  what it shows and the source entry it came from.
- **The daemon finishes it** (`docs/api.md`, 「The page」): the Korean side, with the page drawn again with
  both languages and set with `PATCH /documents/{id}`, the narration's sounds attached beside it, and then
  the page check (「The page check」) and its fixes, before its report is told. The result stays in the ledger as
  `written`, which the daemon draws the page from again.

## The review

- **Every research's document is reviewed before it is filed,** by a session of its own: after the whole-document step and before the narration, so the script a room hears is
  spoken from the text that passed and a rewrite never leaves a narration standing for a document nobody
  filed. A references run is the one that is not: its dossier is read by the drawing service, which checks
  every candidate itself (「The references dossier」).
- **The reviewer and the writer are two sessions of two kinds,** never one session asked to mark its own
  work: the reviewer's instructions are the review's and carry none of the search's task, and the writer's are
  the run's own, which never sees a review question.
- **The review goes out on the road agency says for `research-review`:** the role's read tells it under
  `functions` (`GET /roles/{role}`, read as the review starts), and its first road is started naming no agent,
  the run's `askedBy` kept, and no `demandId`. Where it names no road, or agency refuses that start, the review
  goes out on the run's own seat and demand, the run's log saying under `review` why a refused road was not
  used; so too where the role cannot be read. Where it is off or rests, the document is filed unreviewed and the log says why. On a run told to a
  room, a review turn on the picked road that fails or writes nothing is asked once more on the run's own seat,
  as `research-<run>-review-<n>-own`, the log saying why, and the run's later reviews go out on that seat too.
- **The review's session** is started with the run's record opening no branch (`branches` 0
  and no `branchesAt`) and with the capabilities the settings name that are `web.read` and
  `web.rulebooks` and no other: it opens the pages a document cites and reads the rulebooks it judges against,
  and holds nothing that fetches at large, opens a branch, files or tells. Its record carries `[review]` `pages`
  in place of the run's own budget, so a reviewer reads what a document rests on rather than researching the
  question again. Its system prompt is the
  search-kinds rulebook's section on the shape of a body and the rulebook against destroying the system
  (`prompts/runner.toml`, `[review]`; 「The line's instructions」). Its one turn, named
  `research-<run>-review-<n>` on the count of the run's own asks, is waited on until it ends (「A turn's
  send」), and the session it goes out in is ended for the next session of the run.
- **The turn is handed three things:** the review question, the task as the run was given it — which carries
  the branches it may open, the shape a deep dive's item names and the budget line — and the document as it
  stands.
- **It looks for these faults and no others:** the question, or a part of it, left unanswered; a claim, a
  figure or a quotation the sources at the document's end do not carry, or that rests on no page the run read,
  which the reviewer settles by opening the source the document cites; a figure, a price, a rate or a version
  with no date or as-of time beside it; anything left standing as known that the run could not confirm, which
  belongs in the document's unconfirmed part; a verdict the document's own sections do not deliver; and a
  candidate the reader is asked to pick between (a product, a place) whose own part of the document shows it in
  no picture and says nowhere that none was to be found, which a part stating it looked for a picture and found
  none to show is not; and a section that carries no picture fitting what it says, a chart or a diagram not being
  one, and no `PICTURES: none` line saying where its pictures were looked for. It judges the document a reader
  is shown and not the lines behind it, so it reads a picture's absence where the reader would, once the fill
  has already been asked what it could fill
  (「The fill」). Taste is
  never a fault: a sentence that could be shorter, an order another writer would have chosen and a section
  split another way all stay as they are.
- **It answers `PASS`, or its findings,** each a block opened by a `FINDING:` line naming the fault in one line
  and the part of the document it lies in, then a `WHY:` line saying what makes it a fault against a source, a
  rule or a part of the question. A fault that leaves the question itself unanswered or the verdict undelivered,
  so the document is worth nothing to its reader, opens with `FATAL:` in place of `FINDING:`; a single statement
  that could be taken out or marked unconfirmed never does. A reviewer names faults and rewrites nothing: it holds no part of the
  document's text, and every change goes back to the session that wrote it. An answer holding neither is taken
  as naming no fault, the run's log saying so.
- **The runner adds a finding of its own** for each section the fill's reading still finds showing no picture
  and giving no reason (「The fill」), worded by `[review]` `unshown` and `unshown_why`, so such a section is sent
  back even where the reviewer passed the document. Once the sends are spent these findings hold the document
  back no further: the log names the sections, and the document goes on as the reviewer's own findings decide.
- **A node of the run's map still standing in no section is a finding of the runner's the same way,** worded by
  `[review]` `node_missing` and `node_missing_why`, and holds the document back no further once the sends are
  spent.
- **A node the document to be filed still lacks stays in what the run wrote,** as a section the runner writes
  at the body's end, before the narration: marked as its node, its name ending in the mark for not established
  (`prompts/search/document.toml`), holding one line of what the node holds (translated for a Korean document).
  The document draws no section for it: it is an item of the unconfirmed part, `- <name>: <that line>`, the
  part made before the sources where the result has none. So the map keeps every node of the run and a node
  with nothing in it is no heading of the document.
- **Each finding sends the whole document back,** to a session of the run's own standing — its instructions, its
  record whole and every capability it was given — asked with the rewrite question (`prompts/runner.toml`,
  `[review]`) with the findings set in, the task and the document, and named `research-<run>-rewrite-<n>`. That
  turn's text is the document: kept as what the run wrote at once, and held to its shape again where the run is a
  deep dive's (「The deep dive's page」), so a rewrite that loses the shape is asked whole before it goes back to
  the reviewer.
- **Sends are bounded** by `[review]` `sends`: so many whole rewrites, and no more. Where the review after them
  still names faults and none is `FATAL:`, the writer is asked once more, with the settle question and no new
  search, to take each named statement out or move it into the unconfirmed part, in a turn named
  `research-<run>-settle`; that answer is held to its shape and filed unreviewed, the log naming what was
  settled so. Where one is `FATAL:`, nothing is filed and no room is told a link: the run closes `failed` with
  the faults it still holds named in its error. On a run not told to a room, a settle that does not answer ends
  the run the same way, and a review or rewrite turn that does not come back ends it as any turn that does
  (「A cut run」); a run told to a room files its document instead (「A step left unfinished」). A deep dive's try counts that failure and its next continues from the last document written
  (「A run that continues」), so a retried dive researches nothing twice and runs the review from where the
  document stood; once its tries are spent the item is blocked and its repair worker is handed those faults.
- **Every ask, finding and rewrite is written into the run's log** under `review`.

## A step left unfinished

- **A run told to a room files the answer it has** where a later step's session does not start or its turn does
  not come back with anything: a node pass, a round, the fill, the review, the rewrite or the settle. The review,
  rewrite and settle leave the document as it stood before them, the reason logged under `review`. A run this
  unit's stop cuts files nothing that way.
- **The document says each such step.** Before the narration the runner writes an `UNFINISHED:` line per step
  into what the run wrote, its sentence from `prompts/search/document.toml`; the rewrite's and settle's sentence
  names the faults left standing, translated for a Korean document. The answer in brief and the narration leave
  these lines out.

## The page check

- **A deep dive's page is checked once, whole, before its report is told,** by the run's own model: once
  its Korean side is had and every narration its script allows is attached, and only while its items stand
  `finishing` and its document stands; a page whose report was told before, or whose document is gone
  (「The page」), is never checked again. It holds the finished page together — the two sides, their figures and
  terms, the citations and the narrations — after the document itself passed its review and was filed, and reads
  the page as its reader will.
- **The check is one turn in a session of its own,** asked the way a run's are (「One run, step by step」):
  the run's road read from its row, the seats of the settings' role that stand on it walked in their order,
  and a session started as the first of them the road answers for, on the run's line, its record the run's, no
  capabilities and no `boundMs`, its system prompt the deep-dive rulebook's section on the review
  (`prompts/runner.toml`, `[check]`) and the rulebook against destroying the system. Where every road of the
  role is closed the check is not asked: it stays pending and is asked again on the page's retry wait, and the
  role is read again first, so a seat switched on since reaches it. The one turn, named
  `research-<run>-check-<n>` on `n` the count of the check's asks the ledger keeps, counted before each ask so
  a check asked again never runs under a name an earlier ask's stop still stands over, is waited on until it
  ends (「A turn's send」), and the session is then ended. The session is held under the run, so a restart
  ends it. Where its road is one the engine watch names, the check asks the card its model needs as any work
  of this unit's does, standing in the watch's pool of its own.
- **The turn is handed the finished page:** the check question, then the English side and the Korean side,
  each its title, its description and its body as the page holds them, then the English narration's script
  and the Korean narration's words as they were spoken.
- **It answers `PASS`, or its fixes,** each a block opened by a `FIX:` line naming the side — `en` or `ko`
  with the section's heading as the English side writes it, or `narration-en` or `narration-ko` — then a
  `WHY:` line, then the part rewritten whole: a section with its heading line first, a narration whole.
  An answer holding neither is taken as no fix, the run's log saying so; a turn that writes nothing, or a
  session agency cannot give, leaves the check pending, asked again on the page's retry wait.
- **Each fix redraws the part it names alone,** every other part kept as it is:
  - **an English section** is set in place of the section under that heading on the English side, and the
    rewritten section alone is translated (`docs/api.md`, 「The page」) and set in place of the Korean
    side's section that stands at the same place among its headings;
  - **a Korean section** is set in place of the Korean side's section at that place, the English side left
    as it is; where the Korean side holds a different number of headings, the section is placed by the
    heading its rewrite opens with;
  - **the English narration** replaces the script, and both sounds are made again from it, the Korean
    translated again from the rewrite;
  - **the Korean narration** replaces the Korean words, and the Korean sound alone is made again.
  A sound made again goes through the narration's own path (`docs/api.md`, 「The page」): its synthesis kept
  until it is attached, under a key counted anew, so the speaking service makes a new one rather than answering
  with the first. It is attached under a name of its own, `narration-reviewed-<code>.ogg`, since the archive
  keeps one file under a name, and the listen band refers to it in place of the first.
- **A fix that cannot be placed** — no section under its heading — is left out, the run's log saying so; one
  whose translation or sound cannot be had yet stays pending, asked again on the page's retry wait. Once
  every fix is applied, or left out, the check is done: it is never asked again, and the page is not
  checked a second time.

## The page

- **One HTML page holds every language the document has,** Korean first where it has it, then English, each
  side its title, its description and its body, the body's markdown written as HTML by a maintained library
  with any raw HTML the result wrote shown as text. **The page opens on the side matching the reader's
  language:** the language the documents' reader names in its `language`, where that is not Korean, or the
  first of the browser's own languages the page holds; Korean where neither names a language the page holds,
  and the only side where the page holds no Korean. Korean stays first in the markup and on the switch
  whichever side the page opened on.
- **A table stands as a table** where the result wrote it without the row under its head: in a paragraph the library
  reads, the first run of two or more lines that each open and close with a pipe is given that row — a column
  under each cell of the first — and set apart from any prose before it, before the body is drawn. A document's tables are read the same way (`docs/api.md`, 「The fit」). The
  deep-dive rulebook asks for every table written whole, its separator row under its head; this mending
  holds where a result was written without it.
- **The head** is the archive design's masthead: a `header` opening the body with, where the page holds two
  languages, a small switch above the title naming each language in its own words (`prompts/page.toml`),
  Korean first and pressed on the side the page opened on. Pressing a language shows its side and hides the
  other. The switch is plain inline script and style, the style marked `data-archive` and drawn in the
  design's colour variables, so the page reads in the light and the dark scheme alike. The language the page
  opened on is set before the body is drawn, so no side shows first and is then replaced.
- **Where the research came from stands under the title,** in the `header` after the description: one line
  for each language side, marked as its side, its label and its words those of `prompts/page.toml`
  (`[[language]]`: the label `origin`, then `source`, `asked`, or `follow_up` (`follow_up_untitled` where
  no title is known), then `because` where the ask said why), drawn from the item's origin as the deep dive
  hands it (`docs/api.md`, 「queue」): the source that found it; the owner's ask, the
  words it was made with quoted; or the document a follow-up follows from, by its number and its title,
  linked to its live link where that is known, with the sentence saying why it was asked quoted. Markdown
  marks in a title or a quoted sentence stand as text. A page drawn for no item, or for a brief, has no such
  line.
- **The listen band stands under the title,** after the `header`, once the run has attached a narration
  (`docs/api.md`, 「The page」): a band element holding its heading in each language side's own words
  (`prompts/page.toml`, `listen`), each marked as its side, and one `audio` element for each narration
  attached, written as plain markup — its address `attachment:` and the sound's name, percent-encoded where
  the name needs it, and `data-language` its language — with no `controls`, no `data:` address and no
  script of the page's own. The archive draws the player: as the page is read it stands each `audio`
  element in its place as its own player element, keeping the attributes, and plays the sound kept under the
  name. The page writes the band and the references alone. Where it holds two languages the switch hides
  the other side's band heading and player by their `data-language`, selected by that attribute alone since
  the element is the archive's player by then, and pauses each hidden player. **The narration heard is the
  sound of the side shown,** so the language the page opened on is the language spoken, and a switch changes
  both together: an English reader hears the English narration, and no playing sound of the other language
  is left running.
- **Diagrams** are a body's fenced `mermaid` blocks, each written as a `pre` of the class `mermaid` with its
  text escaped, and drawn by the page itself: Mermaid, at the exact version the archive's reader draws with,
  loaded once over https and started on the page's load, strict, in the dark theme under a dark colour scheme
  and the neutral one otherwise. Both sides' diagrams stand in the page, so the switch draws nothing again. A
  diagram that does not parse stays as its text. A page with no diagram loads no Mermaid.
- **Charts** are a body's fenced `chart` blocks, each a JSON object with no `url` outside its rows, written as
  a place holding its source and drawn by the page itself with Vega-Lite: Vega, Vega-Lite, Vega-Embed and the
  expression interpreter, at the exact versions the archive's reader draws with, loaded over https by a page
  holding a chart and run without `eval`, loading nothing the spec names. The page's theme, the archive
  reader's, stands in place of the spec's `config` and `background`, follows the colour scheme the page opened
  in and takes the colour of the text around the chart for its words and rules. A chart's title and subtitle
  stand over it as words of the page, and a chart of one view takes its column's width. A chart is drawn once
  it is laid out and again when its width changes, so the hidden side's is drawn as it is shown. A block that
  cannot be drawn stays as code.
- **Figures** are a body's fenced `figure` blocks, written as plain HTML with no script: the picture, from the
  copy attached beside the document or its https address, with a point at each mark and the mark's label
  beside it, to the right of a point in the left half and to the left otherwise, and the caption under it, in a
  style marked `data-archive`. A block that writes no such figure or names a picture the page has no address
  for stays as code.
- **A citation mark is a footnote.** A body's sources list (「The document」) is a list whose items each open
  with a mark, `[n]`, or `[n†]` for a value read only in a search result's snippet, then the link to the page
  titled by what it supports. Each such item is a target named by its side's language and its mark, and a
  mark of the same side's text that names one links to it:
  - **the mark** stands raised, as a link to its entry; the first place a side cites an entry is a target of
    its own, which the entry's mark links back to, titled by the `back` words of its side's language
    (`prompts/page.toml`);
  - **hovering a mark, or focusing it from the keyboard,** shows what its source supports and its address in
    a box under the line, as wide as the reading column, drawn from the mark's attributes by the page's style
    alone; a tap follows the link, so on a phone the reader jumps to the entry and back;
  - **the entry jumped to and the mark jumped back to stand highlighted,** by the style's `:target` rule;
  - a mark naming no entry of its side, a mark inside a link or code, and the words of the entries
    themselves stay as written, and an entry whose mark the side never cites links back to nothing.
  The footnotes' look is a style marked `data-archive` and drawn in the design's colour variables, set only
  on a page whose text cites an entry. The page runs no script for them.
- **A page with one language** has no switch and no hidden side.
- **A page whose document is gone is closed as failed.** Before a page is drawn again or asked for what it
  lacks — a deep dive's or the document of a run told to its room — its document is read with the documents'
  `GET /documents/{id}`. Where the archive answers 404, the document no longer stands: the page is
  closed (`docs/store.md`, `pages`), lacking nothing, and is never drawn, asked for a part or checked again;
  its run's log says so under `filed`. Every item the document was filed for keeps the document's being gone
  as its `error`, and one still `finishing`, whose report nobody was told, waits for a try of its own after
  the retry wait, as after a failed try, so a fresh run researches it again. A run told to its room whose room
  was still waiting for the document is told once, its result whole, as a result that could not be filed is
  (「The room」). Any other answer to the read leaves the page to its work as it stands.

## The room

- **The room is told through the receiver's `POST /instructions`,** as a `notice` under the kind
  `research-ended:<run>`; a run that names no room is sent with none, and the receiver hands it the owner's
  private room. A turn that did not come back is told under `research-stalled:<run>` (「Agency lost the
  session」).
- **A filed result** is told once its document's narration is attached (「The narration's sound」), as the
  answer in brief — the verdict, else a `SUMMARY:` block it still writes, else the title — and the one link,
  with the shape the chat agent answers in: one or two short lines in the owner's language and its own
  voice, then the link, and no grounds, sources or document text in the chat.
- **A result that could not be filed** is told whole; **a run with no answer** is told what it could not do;
  **a cut run** hands what it had written as unfinished, or one line saying the work was cut off, each with the
  reason it closed with.
- **A run that failed or was cut says so at once:** its instruction carries the receiver's fixed line
  `research-failed` with the run and the reason it closed with, which the receiver says into the room as it
  takes the instruction; the instruction itself goes to the chat agent as before, to explain.
- **A run the daemon asks for its own deep dive tells no room:** the dive's notices are its report
  (`docs/api.md`, 「The deep dive」), and its document is the page the daemon finishes (「The deep dive's
  page」).

## A cut run

- **A run its owner stops is cut at once,** closed with the error `stopped by its owner`, and its room is not
  told: the agent who stopped it answers in its own turn.
- **A run is cut where what it stands on went away,** not failed. Agency being away is no loss: the call is
  asked again until agency answers (「Agency away」). Nor is a session agency dropped under a run already
  going: the run starts another on the same seat and goes on (「Agency lost the session」). The run meets a
  loss where agency answers that it went and the run could not start again:
  - a call into agency for its session or a turn is answered with a failure of agency's own (5xx other than
    its drain's), or is answered 404 for the session the call names, which agency no longer holds, and the
    session started again is answered the same;
  - the card master no longer holds the demand the run stands on and grants no card again for it, so the run has
    nothing left to go on;
  - the deep dive whose try took the run stands its category down while the run still waits for a road, so
    nothing will start it and its try goes back uncounted (`docs/api.md`, 「The state」);
  - this unit's stop ends a call still waiting for agency to come back.
- **A run that met a loss and filed no document closes `cut`,** its error naming the first loss; one that
  filed its document all the same closes `answered`. A round, the whole document or the narration that did
  not come for a loss leaves the result as it stands, as any turn that does not answer does, and the result
  is then judged as ever. So does a review, rewrite or settle of a run told to a room (「A step left unfinished」).
- **Anything else that ends a run with no document closes it `failed`:** a turn the document depends on that
  wrote nothing while the run went on, agency refusing a call for what it asked (another 4xx), a result short of its shape,
  or a filing that did not go through. A deep dive's try reads the outcome: a cut run's try is not counted,
  a failed one's is (`docs/api.md`, 「The deep dive」).
- **A cut run asked for a room tells it as a cut run** (「The room」), and a run a restart cannot take up is
  cut the same way (「A restart」). A stop cuts no run.

## Agency away

- **A call into agency that agency does not answer is asked again until it does:** the call not going
  through, its connection refused or reset, its answer breaking off, or agency answering 503 `stopping` while
  it drains for its stop. This covers every call a run, a branch, a page check and a notice make for their
  sessions, the deep dive's read of the machine's launch room, and a notice's slot: asked, its place asked
  for, given back, a session started, read or ended, a turn sent, and an owner's release.
- **The waits grow:** the first is `away_first_ms`, each next twice the one before up to `away_most_ms`
  (`docs/settings.md`, 「Peers」), for as long as agency stays away. A restart of agency during a deployment
  therefore costs a run a few seconds and nothing else.
- **The same call goes again, so nothing is asked twice.** A notice's slot is asked under the same request
  key and moved by the same token, which agency answers with the request already standing; a turn's send
  carries a `key` of its own, the same on every send of that turn, so a send agency cut off by its drain or
  its restart attaches to the turn still going under it (「A turn's send」).
- **Only agency's own answer ends what waits on it.** A refusal ends the run as before (「A cut run」), save
  one that says the road cannot carry the run now, which sends it to the next seat (「One run, step by
  step」); agency being away never does, and a session it dropped under a run already going is started again
  (「Agency lost the session」). This unit's own stop ends the wait: the call is no answer and no loss, and the
  run stays as it stood for the next start to take up (「A stop」).
- **A hold is let go only once agency answered its give-back.** A session's end, a notice slot's finish or an
  owner's release that this unit's stop cut off while agency was away leaves the hold in the store, and the
  next start gives it back (「A restart」).

## Agency lost the session

- **Agency's restart takes a run's session from under it.** A role session lives in agency's process: a
  session that stood idle is gone, and one whose turn agency picked up is ended once that turn's end is
  handed back (agency's `docs/sessions.md`, 「A restart hands the session over」). The turn in flight comes
  back under its key (「Agency away」); the run's next call then finds its session start refused or its turn
  answered 404.
- **The run starts again on its seat and goes on.** Where the run's session will not start, or a turn of the
  run's is answered lost (agency answering 404 for the session or failing with a 5xx of its own), the session
  agency ended here is ended too and another is started as the same seat, with the same record and
  capabilities, and the turn is sent once more; the rounds go on from it, each prompt carrying the answer
  written last, so nothing the run wrote is lost to the new session. A run already going is not moved to
  another seat: the seat is settled once, before the first session (「One run, step by step」), and a run that
  loses its road partway ends with what it had written, its card given back.
- **A turn agency gave up on is a lost one.** A send ended `stalled` or `program-lost` (agency's
  `docs/api.md`, 「sessions」) is no answer whatever it wrote, and is met as a turn answered lost.
- **The room is told at once of a turn that did not come back.** Where a room's run cannot bring a lost turn
  back by sending it again and goes on with an earlier answer, the room is told so, once a run, as
  `research-stalled:<run>`. A run with no earlier answer closes `cut` and is told as one.
- **Once for each call that met it.** A session that will not start, or a turn sent once more that is
  answered lost again, meets the loss as before (「A cut run」).

## Ending a session

- **A session is ended once its turn has answered.** Agency answers the end 409 while a turn of the session
  runs — one whose send was lost on the way — and does not interrupt it. An end answered 409 is asked again
  every two seconds until the turn is over, however long that takes.

## A stop

- **A stop drains the daemon, whichever signal asks it:** SIGTERM, which a deployment's stop sends, and an
  interrupt alike. The routes accept no connection from then on, the loop starts no scan, pass or pull
  again, and the deep dive's pull takes no try.
- **What is in flight is given `stop_seconds` to end** (`docs/settings.md`): a call the routes are
  answering is answered and a run filing its end is waited on. A waiting branch's ask is answered at once, 503
  `stopping` (「Branches」).
- **A run at its work leaves it at once, as it stands:** no session is ended, no card given back, the row is
  not closed and no room is told. The turn in flight goes on at agency, its row in the journal
  (`docs/store.md`, `research_turns`). A run already filing its end is not interrupted, so its document is
  filed once.
- **A tell to a room already sent** is waited on to its answer, since a room is told once. The process then
  ends, and a call still open ends with it.
- **What the store keeps is taken up by the next start, not waited for:** every open run (「A restart」), a
  deep dive's try on it, and a page's missing part, asked again on its retry wait.

## A restart

- **A daemon that starts takes up every run its store holds open,** the same row under the same id: its flow
  is walked again from what it was launched with (`docs/store.md`, `research_runs`). A turn the journal holds
  ended is answered from it, and nothing of it is asked, written or logged a second time; the turn in flight
  is sent again into its session under its key, which agency answers with the turn already standing under it,
  or, where agency lost the session, on one started again (「Agency lost the session」). A running run goes on
  its road and seat and on the card demand it held; a waiting one is seated as a new run is. The log says
  `resumed` once for each start. The runs go on apart from the start, so the routes do not wait on them.
- **A session no turn in flight stands in is ended** once its turn is over, a closed run's page check's among
  them, and that check stays pending, asked again on its page's retry wait. A demand whose run is not open,
  or a branch's that no turn in flight on a session names, is given back. A branch's session stands until the
  branch is asked again or ended (「Branches」).
- **A run that cannot go on is cut at once:** one whose launch, or, for a running run, whose seat, was not
  kept or does not read, one that cannot be composed from them, or a deep dive's that no try holds, the stop
  having come before the try kept it. It closes `cut` with that reason, its sessions are ended, and its room,
  where it has one, is told.
- **A notice to an agent under way** at the restart is given back: its session is ended once its turn is over,
  and then everything its owner `research:notice:<itemId>` holds is given back, so the checkout is never let go
  under a turn still going (`docs/api.md`, 「The notices」); it is not told again.
- **Agency being away delays no start:** what goes to agency is asked apart, each call again until it is
  answered (「Agency away」), and what a stop cuts off keeps its holds for the start after.
- **A closed run whose document still lacks its sound** is no open run: its synthesis stays kept, and its
  narration is followed or asked again on its retry wait, its room told once the sound is attached
  (「The narration's sound」).
