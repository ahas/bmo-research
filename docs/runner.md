# The research runner

How the research unit runs a research: a search at one of three depths, asked of it by the chat agent through
the tool `research/run`, by the daemon's own deep dive, or by any caller of `POST /research-runs`; what it is
composed of, what it is held to, the slot and the sessions it goes out in, its rounds, the review its document
passes before it is filed, its branches, and how its result is filed and told. Agency supplies the slots and the
role's sessions; everything else of a run is this unit's.

A research runs nowhere else. It is not a role a chat agent takes up, not a job on the queue and not a subagent
started to search: a research asked outside this runner files no document, makes no briefing and opens no share
link, because those are what the runner, and nothing else, gives a run.

## The keys

- **A run is asked at a key:** `search:basic`, `search:thorough` and `search:exhaustive`, and `references`, the
  drawing service's. Every key goes out on agency's search line and holds the role the settings name for it
  (`docs/settings.md`, `[runner]`), on the provider, the model and the effort that role's order gives its slot
  as agency lets it in, unless the ask names a road of its own (「One run, step by step」). Its turns go out on
  the road its slot was let in on, which agency reads off the session, and carry no work parts of their own.
- **Each key has its settings** (「What a run is held to」) and its rounds (`prompts/runner.toml`).
- **A references run is asked by the drawing service** through `POST /research-runs`, never by the chat
  agent's `research/run`: its options name the subject's key and kind, the dossier's language, the candidate
  limit and the image engines (「The references dossier」). It is filed for the drawing service and told to no room.

## What a run is held to: the research settings

- **One set, the owner's,** kept in the store and changed through `PUT /research-settings`; where nothing was
  changed, the settings file's `[research_settings]` stand (`docs/settings.md`):
  - **the branch role:** the role a search's branches hold, one agency's `GET /roles` lists;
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
  base address) and `branchesToken` (its token), which the web tools' branch tool asks a branch at.
- **The capabilities a record keeps** are the settings' `runner.capabilities`, handed as `toolsAllowed`, less
  `web.branches` where the run may open no branch and less `web.rulebooks` where it is handed no rulebook.
- **The search engines' state** is the web tools' own, read through the tool host's call of
  `explorer/search_engines` and answered beside the settings; where the tool host cannot be asked, the answer
  says why instead.

## The line's instructions

- **The rulebooks are skills.** Each is a skill of the skills repository, bmo-skills, by its name there
  (`bmo-research-kinds`, `bmo-research-products`, `bmo-research-restaurants` and the rest, and
  `bmo-docs-plain-writing`), the same text a job worker is given and the chat agent reads. This unit holds
  none of them: `prompts/runner.toml` names which a run is composed of, `bmo-research skills` prints those
  names, and the release build places each, with that repository's own placer, under `prompts/skills/` of the
  release, so an artifact packed from it carries them (`docs/api.md`, 「The command」). A run reads a skill's
  body, its front matter left out, from the folder the settings name (`[runner]`, `skills`), else from `prompts/skills/` in the release the running binary stands in; a
  skill that is not placed there, or lacks the section a run is given, refuses the run as a broken prompt.
  The rule against destroying the system is the platform's, not a skill: this unit keeps its copy under
  `prompts/rules/` and ends every run's instructions with it.
- **A search's system prompt** is composed here as the run is asked: the search task
  (`prompts/search/task.md`) with the web namespace's listing set in its `{tools}` mark, then the search
  rulebooks in the order `prompts/runner.toml` names — those binding only some searches given by the one
  section deciding whether each applies, the others whole — then the plain-writing rulebook and the rulebook
  against destroying the system. The listing is the tool host's: the `listing` line of every tool under the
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
  options, the depth, the branches it may open and its budget line; a references run's the subject, its key and
  kind, who asked, when, the dossier's language, the candidate limit, the image engines and its budget line.
  None of them names a span of time: nothing of a run is bounded by a clock (「Nothing of a run is clocked」).
- **The request is in English.** The question it is filled with is handed over in English, put into English
  through the gate where it holds a letter outside the Latin script (`docs/api.md`, 「Calls this unit makes」).
  A room's research is followed by the language the question was asked in, which its result is written in; a deep
  dive's page and a references dossier have languages of their own and are followed by none. The run keeps the
  question as asked, which decides its document's language. The rounds and the scope check are handed the same
  English, and a branch's angle is put into English the same way before its card or slot is asked.

## One run, step by step

1. **The ask:** `POST /research-runs` with the key, the question and, where they are known, who asked, the
   options, the room the result is for, and the provider and model the run is to go out on. A key that is no
   research key, an empty question or a provider named without its model is refused 400. The daemon's deep
   dive asks its runs of the same runner, each handed the slot its place was let in on and, where its road
   is watched, the arbiter demand that place was granted (`docs/design.md`, 「A node pulls」 and 「The
   engine a run needs」); such a run asks no slot of its own, and its slot and sessions stand on that
   demand.
2. **The composition:** the settings read, the system prompt, the review's own instructions and the request
   composed; a search with no web listing is refused 503, and a run whose review prompt cannot be composed is
   refused as a broken prompt before anything is asked (「The line's instructions」).
3. **The slot:** a deep dive's run takes the slot it was handed, let in already, as its own hold, and goes
   on to its session at once; any other run asks agency's `POST /slot-requests` with `requestKey` and `owner` `research:<run>`, `role` the role
   of the run's line, `source` the line, and `provider` and `model` where the ask names a model: the road the
   slot is let in on, an agent of the role that stands on it. An ask naming both names them; an ask naming a
   model alone names that model on the provider an agent of the role holds it under — the first of the role's
   agents that is switched on and names that model, else the provider the role stands on now, else its first
   switched-on agent's — read off agency's `GET /roles/{role}`, its `agents`, since a slot's road names its
   provider and its model together. It is answered with its token and its state; the road of a slot whose ask
   names none is that of the agent of its role it is let in on, chosen as the slot is let in. A request key names one request for good, and once that request is given back agency refuses any
   ask under it, so every slot this unit asks goes under a key none of its slots was asked under before: a
   run's under its run, asked once; a branch's under its run and its index, which the allowance counts once
   each (「Branches」); and a page check's under its run and the count of its asks (「The page check」). A slot or a
   role agency cannot be asked for — agency not reached, or answering with a failure of its own (5xx) — is
   answered 503 with agency's sentence; one agency refuses for what it asks, a role it does not hold among
   them, or a slot answered with no token, is answered 502. Either way nothing is left standing.
4. **The answer at once:** 202 with the run's id, its key, its state (`waiting` while its slot waits for its
   place, `running` once let in, as a deep dive's run is from its start) and the road its slot stands on as it is answered — the one the ask named,
   else the one it was let in on where it is let in at once — empty while a slot whose ask named none waits:
   the run's road stands on the run once its slot is let in.
5. **The admission:** a slot still waiting is asked for its place again every half second (`PATCH` naming no
   state, and `demandId` the run's demand where it holds one, which the slot stands on with no card of its own
   asked) until it is let in, however long its role's line takes. Each admission is answered with the
   request's `state`: `waiting` or `reserved` is asked again, `active` lets the run in, and `released` or
   `cancelled`, a request given back before it got a place, is never asked for again: it ends the run with no
   answer, the run cut (「A cut run」), its log naming who gave it back and why, agency's `endedBy` and
   `outcome`. The run's road is then the slot's provider, model and effort, the road its ask named
   where it named one; a slot let in with no model ends the run failed.
6. **The session:** agency's `POST /sessions` with `scope` `role`, `slot` the slot's token, `line` the line,
   `systemPrompt` the composed instructions, `labels` `{research: <the run's record>}`, `toolsAllowed` the
   run's capabilities, and `demandId` the run's demand where it holds one. It names no role, provider, model
   or folder: the session runs as the slot's role on the provider, model and effort the slot was let in on,
   at the line's own directory, and agency binds the run's slot to it as it starts it (「The slots'
   children」). It names no `boundMs` either, since no turn of a run is cut (「Nothing of a
   run is clocked」). Agency answers the session's id, `<role>@run:<n>`, which every later call on it names.
   A session agency cannot start ends the run with no answer: cut where agency was not reached or failed on
   its own side (「A cut run」), failed where it refused what was asked. A run that continues from an earlier
   run's result asks no first turn, so it starts no session here: its first is the rounds' (「A run that
   continues」).
7. **The scope check and the first turn:** a deep dive's advisory is judged before its research, as one turn
   of the session named `research-<run>-scope`: the question `prompts/runner.toml` holds under `[scope]`, the
   advisory's own fixed builds against the floor its task names, answered with one line. `OUT OF SCOPE` means
   every fixed build appeared before the floor: the run closes `skipped` at once, files no document and tells
   no one, and the queue keeps one line naming the floor. Any other answer, a turn that wrote nothing, or a
   shape that is not an advisory goes on to the first turn.
   The request is then asked as one turn of the session (`POST /sessions/{id}/turns`) carrying the
   turn's own parts — a fresh resume, the name `research-<run>`, the title, the room or 0, no words heard and
   no variables — its road, effort and folder the session's, waited on until it ends (「A turn's send」); what
   it wrote is its whole text (「What a turn wrote」). A run that continues from an earlier run's result asks no
   first turn: that result is its first answer (「A run that continues」).
8. **The rounds:** the key's rounds, or those a continuing run has left (「A run that continues」), are
   asked of a session of their own, started the same way on the run's slot, with the round's record (the
   run's with `branches` 0 and no `branchesAt` or `branchesToken`) and the capabilities less `web.branches`
   and `web.rulebooks`; its start moves the slot onto it, and the first answer's session is then ended
   (「The slots' children」). One turn each, named `research-<run>-<round>`, each prompt the round's question,
   the task as the run was given it and the answer written last (「The rounds」). The last answer is the run's
   result. A rounds' session that does not start, on the run's slot or on one taken again (「A seat taken
   again」), leaves the first answer standing as the result, on the session the slot is still bound to.
9. **The whole document and the dossier:** in the session that wrote the result — the rounds' session, else the
   first answer's where the key has no rounds, started on the run's slot for them where the run asked no first
   turn — a deep dive's result short of its shape is asked once more for the whole document (「The deep dive's
   page」), and a references run's answer whose last fenced block is not the dossier is asked once more whole
   (「The references dossier」).
10. **The review:** the document is handed to a review session on the run's own slot, and each fault its answer
   names sends the whole document back to a session of the run's own standing for a rewrite, until the review
   passes or its sends are spent (「The review」). A references run is read over by no one and goes straight on.
11. **The narration:** a document that carries no `LISTEN:` script is asked for one, of a session of the run's
    standing that opens no branch (「The narration」). A references run carries no narration.
12. **The end:** the slot is given back (`finished`, its outcome `answered`, `skipped` or `failed: <why>`) and
   the session it is bound to then ended (`DELETE /sessions/{id}`), every session before it ended already (「The
   slots' children」); the result is drawn into its document and filed (「The document」; a deep dive's held to
   its shape first, 「The deep dive's page」), and the run is closed in the ledger with its outcome, the document
   and its link. A run closed `skipped` files no document and closes with the floor it was judged against as its
   one line. A run told to its room then has its document's narration spoken and attached, and its room is told
   once the sound is (「The narration's sound」, 「The room」). Every step is written into the run's log.

## Nothing of a run is clocked

- **A run ends when its work ends:** its last turn answered, a step of it failing on its own, or a loss
  (「A cut run」). No span of time ends, refuses or shortens any of it: the record names no closing time, so
  the web tools stay open to the run for as long as it works, held to its page budget alone; the rounds are
  asked in turn to the last; no session this unit starts names `boundMs`, so agency cuts none of its turns;
  no turn's send carries a clock of this unit's; and a slot, the run's or a branch's, and a branch's card are
  waited for however long the role's line and the arbiter take. Agency being away is waited out the same way
  (「Agency away」).
- **A turn whose agent never ends is stopped, never timed out:** the owner interrupts it through agency, by
  the run name it goes out under (「One run, step by step」), and the turn answers with what it wrote by then,
  the run going on from there as from any turn that answered; the daemon's stop or restart cuts the whole
  run (「A stop」, 「A restart」).

## The slots' children

- **Agency binds a slot to each role session started on it,** as it starts that session: the start moves the
  slot's lease onto the session it opens, the session the lease was bound to before is bound to it no longer,
  and ending the session the lease is bound to gives the slot back (agency's `docs/role-slots.md`, 「The
  line」). This unit binds no slot itself.
- **A branch's, a page check's and a notice's slot carries one session,** started once the slot is let in and
  ended once its one turn is over, which gives the slot back with it.
- **The run's slot carries the run's sessions one after another:** the first answer's, then the rounds', which
  also asks the whole document, then the review's, then the document writer's again for each rewrite and for the
  narration. Each is started on the slot before the session the slot is bound to is ended, so the slot is bound
  to the session the run works in and to no other, and no session stands open for the slot's sake alone. The run
  never asks a second slot for its review: the reviewer sits where the writer sat, on the same road, and costs
  the run one session start apiece. Each session is started with the instructions, the record and the
  capabilities of its own kind, and the seat keeps what the session on it was started with, so a session
  started again after agency gave the slot back is of the kind it replaces and never another (「A seat taken
  again」). The run's turns go out each under a run name of its own.
- **Each slot is still given back by this unit,** with the word its work came to. The run's is given back
  before the session it is bound to is ended, so its finish answers whether agency still held it then (「A cut
  run」). A branch's, a page check's and a notice's is given back after its session is ended, so the slot stands
  until the turn is over; agency answers that finish as no longer held, the session's end having given it
  back, and it changes nothing.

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
- **A send answered 409 `session-busy`** finds its session still in a turn that an earlier send of this unit
  lost on the way, which agency carries to its end all the same. It waits for that turn's end: the session's
  state (`GET /sessions/{id}`) is read every two seconds until it names no run, and the turn is then sent
  again, as many times as it is answered busy. A session agency no longer holds (404) is a loss (「A cut
  run」).

## The rounds

- **Each key's list** stands in `prompts/runner.toml`: at the basic depth only the final question, at the
  deeper ones every question in turn — what the task must establish, the sources it needs,
  the facts checked against a second source, the coverage of the question, the facts written into the brain,
  and the final answer. A references run asks every question but the brain's, since the subject record its
  dossier leads is the drawing service's to write. A list ends in `final` and holds it nowhere else.
- **A round's prompt** is its question, then the task as the run was given it under a heading of its own, then
  the answer written last under another. Each round is a fresh turn: the session carries nothing between them.
- **A round that does not answer** leaves the answer written last standing as the result.

## The fill

- **A search's result is checked by the runner, not only asked for,** once its rounds are done and before it
  is held to its shape (「What a result holds」): a result that carries product entries (`===ITEM===`) is read
  for what it left unfilled —
  - every cell of its tables that reads `unchecked`, named by its row's first cell and its column's head;
  - every row of its tables whose first cell names no page, a markdown link to the product's own page;
  - no `IMAGE:` line at all.
- **A result short of any of them is asked to fill them,** in a session of its own started on the run's slot
  with a page budget of its own, `pages` of `[fill]` in `prompts/runner.toml`, opening no branch: the fill's
  question with the list of what is unfilled, then the task and the result as a round's prompt is made. The
  turn's text is read again the same way, and the fill is asked again while it leaves fewer unfilled than the
  answer before it, at most `rounds` times. A fill that leaves as many or more, or does not answer, stands
  down and the better of the two answers is the result.
- **The run's log names what was found unfilled and what stayed** under `fill`, so a result filed with a cell
  still `unchecked` says it was asked for and why it could not be had.

## What a turn wrote

- **A turn's text is the whole of what it wrote.** Agency answers a turn with its `answer` and its `text`,
  every text block the turn wrote, in order; the `answer` may be the last block alone, so a result written in
  more than one block is never read from it. Where the blocks hold more than the `answer`, what the turn wrote
  is the blocks joined in order, from the last block that opens a result's head — one holding an `ANSWERED:` or
  a `TITLE:` line — to the end, or every block where none opens one; no block after the head is ever left
  out. Where the blocks hold no more than the `answer`, the `answer` is what it wrote, and the blocks joined
  where it names none.

## Branches

- **A run allowed branches opens them with the web tools' branch tool,** which asks this unit's
  `POST /branches` with the token the record names (`docs/api.md`, 「research runs」). The allowance is counted
  here, per run: an ask past the checks of the run's state and its allowance counts against it, whatever then
  becomes of it.
- **A branch** is a slot of the settings' branch role and a session of that role, both on the run's road — the
  slot asked with the run's provider and model, the session started on that slot once it is let in — on the
  search line and the branch instructions, its record the run's with `branchOf` the run's id, `pages` the
  run's `branchPages`, `branches` 0 and no `branchPages`, `branchesAt` or `branchesToken`. Its slot is waited
  for however long its role's line takes, while its run is running, and agency binds it to the branch's
  session as it starts it (「The slots' children」). Its one turn carries the angle, framed as data; the turn is
  waited on until it ends (「A turn's send」).
- **A branch of a run holding a demand** asks the arbiter's master its own first, for the service the engine
  watch maps the branch's model to, `within` the run's demand, and waits for the grant however long it takes,
  while its run is running; its slot's admission and its session both stand on that demand, naming it as
  `demandId`, and it is given back as the branch ends (`docs/api.md`, 「The engine」).
- **A branch ends** `completed` or `failed`, its session ended and its slot given back with the same word; a
  caller that lets go of the ask ends it the same way, its slot given back as stopped.

## The document

- **Every result that may be filed leaves a document,** filed with the artifact service's `POST /documents`
  and given a share link with `POST /shares` that ends a day after it is made; the document stays in the
  archive. The result is the voyager's structure lines (`prompts/search/task.md`); the document is made of
  them and carries none of them:
  - **its head:** the title the `TITLE:` line — a noun phrase naming the subject, never a sentence or a
    verdict, at most 15 Korean syllables or 30 characters in English (`docs/design.md`, 「Reports and
    rooms」) — the description the `TOPIC:` line, the kind `learning` where
    `KIND: learning` says so and `search` otherwise, `actorName` `research`, `scope` the room, and the labels
    `research` (the run's id), `key`, `query`, `category` (the key, the archive's category for the document;
    bmo-artifact's `docs/artifact.md`, 「Where a person reads it」), and `keywords`, `rule` and `topic` where the
    result writes them.
    The `ANSWERED:` line is the run's own and stands nowhere.
  - **its body:** each block a section under a heading in the question's language, the words of
    `prompts/search/document.toml` (Korean where the question holds Hangul, English otherwise): the verdict
    under the answer, a `SUMMARY:` block a result still writes folded into the answer's text (the answer itself
    where it writes no verdict), each `SECTION:` under its own name, the unconfirmed list, and the sources
    last, one link a line, titled by what each supports. A set's entries stand as sections of their own; a menu
    as its own list.
  - **its pictures:** a picture the result names with an `IMAGE:` line, only where the block the line stands
    in closes with a `SOURCE` line — the source entry it belongs to — and left out entirely where no source
    entry names it. Each is fetched through the tool host's `explorer/fetch_raster` under the run's pacing
    name, which checks the address and every redirect and answers the picture in its own type; at most
    twelve, each fetch waited on until explorer answers or its connection breaks. A picture answered is
    attached beside the document as `picture-<n>.<ext>` (`POST /documents/{id}/attachments`, its type
    explorer's), and a room's document's body names it as it is filed; a picture the archive refuses is
    drawn from its address and the body set again with `PATCH /documents/{id}`. A picture not answered is
    drawn from its address. Its caption is the result's caption and the source entry's title,
    so a reader sees what the picture shows and where it came from.
  - **the narration:** a `LISTEN:` script is lifted out of the body and given to the document as sound: a
    run told to its room has it attached at the document's head (「The narration's sound」), a deep dive's
    page beside its page (「The deep dive's page」).

- **A document is its run's owner's.** The run keeps the account or the organisation unit its ask named
  (`docs/api.md`, 「The wire format」), a deep dive's run the one its item was asked for; every call the run
  and its document's later finishing make into the artifact service (the filing, its pictures, its share
  link, its narration's sound, its page drawn again, the read of whether it is gone) names that owner, so the
  document is filed as theirs and read as they reach it. A run that names none is the platform's own, and its
  calls name the platform administrator's account the receiver answers; where none is had, the call is not
  made and fails as any failed call of the archive does (`docs/api.md`, 「Calls this unit makes」).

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
  the one thing to know, in plain spoken sentences in the question's language, with no heading, list or
  structure line.
- **That turn's text is the script,** a `LISTEN:` line it wrote itself dropped, set after the result under a
  `LISTEN:` line of its own; the result with it is the run's result and what the ledger keeps as `written`. It
  is asked once the document has passed its review (「The review」), of a session of the run's standing that
  opens no branch, so the words a room hears are the words of the document that is filed.
- **The script is written words.** It keeps names, acronyms and figures as written, since it is the
  narration's transcript as well as what is heard: the voice unit derives the spoken words from it
  (`docs/api.md`, 「The page」).
- **A narration turn that writes nothing,** or fails, leaves the result as it stands, and the document has no
  sound. Where the rounds' session never started, the first answer stands without one.

## The narration's sound

A run told to its room has its document heard as well as read, as a deep dive's page is, and its room hears
of it once the sound is attached, or without it where the sound does not come soon.

- **The script is spoken as it is written,** in the question's language: Korean where the question holds
  Hangul, English otherwise, the language the result is written in, so the owner asking in Korean hears
  Korean. It is not translated. The voice unit speaks it in the settings' voice (`docs/settings.md`,
  `[voice]`), the voice a deep dive's narration is spoken in, a script longer than the voice speaks cut at
  its last sentence within it, the run's log saying so.
- **The sound is made the way a page's is** (`docs/api.md`, 「The page」): its synthesis asked under the key
  `research:<documentId>:<language>`, counted anew after one that ended without its sound, kept until its
  sound is attached so the narration has one synthesis living at a time, and followed until it is spoken or
  has failed, however long its card takes. A synthesis that failed, or that the voice unit no longer holds,
  is set aside and the narration asked again on the next retry wait, `retry_minutes` after its try; no count
  of tries ends it.
- **It is attached at the document's head:** `narration-<code>.ogg`, `code` the question's language, with
  `role` `head`, which the archive's listen band plays at the head of the document (bmo-artifact's
  `docs/artifact.md`, 「How a document is drawn」).
- **The document's page is kept as a deep dive's is** (`docs/store.md`, `pages`): the language it holds, the
  narration it plays, what it still lacks — `narration-<code>` — and when that is asked again. The document is
  filed with the labels `languages`, its language, and, where its result has a script, `pending`,
  `narration-<code>`, so the archive marks it in progress; the labels are set again without `pending` once
  the sound is attached.
- **The room is told once the sound is attached,** once: the answer in brief and the document's one live
  link (「The room」), its link the artifact service's `GET /shares` answers, else one made with
  `POST /shares`, else the link the document was filed with. A result with no script — its narration turn
  wrote none — is whole as it is filed, and its room is told at once.
- **A sound that does not come soon does not hold the room back:** where its first try fails, or is not
  attached within `tell_after_minutes` of `[narration]` in `prompts/runner.toml` while it goes on, the room is
  told then, the same brief and link, and the sound is still followed, asked again on every retry wait and
  attached to the document when it is made, with no second telling. A voice that is slow or a road that cannot
  speak the narration thus leaves the result read, never unheard.
- The run's log says what the document waits on under `filed`, each sound made or not, and why, under
  `narration`, and the telling under `told`.
- **The run is closed before its sound is made:** its slot is given back and its sessions ended, so nothing
  of agency stands for it while the voice speaks. What the document lacks is asked again on every retry
  wait, by the daemon's loop as a deep dive's pending page is, and a restart takes it up the same way.

## A run that continues

- **A deep dive's try continues from the run before it** where that run wrote a result — what the ledger
  keeps as `written` — and was asked the same question: the try hands the runner that run, and the new run
  takes that result as its first answer instead of asking the first turn, so nothing a run wrote is
  researched again because a later step of it failed or was cut (`docs/design.md`, 「Nothing is given up」).
- **The rounds go on after the last one the runs before it answered,** in turn; that round and those before
  it are not asked again, and a round that went out without answering is asked again. Where `final`
  answered, no round is asked; where none answered, every round is. The runs before it are the run it
  continues, the run that one continued, and so on, each run's own answered rounds read before those of the
  run it continued; the ledger keeps each run's answered rounds (`docs/store.md`, `research_runs`).
- **Then as any run:** the whole document where the result is short of its shape, the review over the document
  it took over — which is the last one its writer wrote, the review's findings and all —, the narration where it
  carries none, and the filing, on the new run's own slot and sessions. Nothing a run established is researched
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
  leaves the result as it stood. Where the rounds' session never started, the first answer is judged as it is.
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

- **Every research's document is reviewed before it is filed,** by a session of the run's own model sitting on
  the run's own slot: after the whole-document step and before the narration, so the script a room hears is
  spoken from the text that passed and a rewrite never leaves a narration standing for a document nobody
  filed. A references run is the one that is not: its dossier is read by the drawing service, which checks
  every candidate itself (「The references dossier」).
- **The reviewer and the writer are two sessions of two kinds,** never one session asked to mark its own
  work: the reviewer's instructions are the review's and carry none of the search's task, and the writer's are
  the run's own, which never sees a review question.
- **The review's session** is started on the run's slot with the run's record opening no branch (`branches` 0
  and no `branchesAt` or `branchesToken`) and with the capabilities the settings name that are `web.read` and
  `web.rulebooks` and no other: it opens the pages a document cites and reads the rulebooks it judges against,
  and holds nothing that fetches at large, opens a branch, files or tells. Its record carries `[review]` `pages`
  in place of the run's own budget, so a reviewer reads what a document rests on rather than researching the
  question again. Its system prompt is the
  search-kinds rulebook's section on the shape of a body and the rulebook against destroying the system
  (`prompts/runner.toml`, `[review]`; 「The line's instructions」). Its one turn, named
  `research-<run>-review-<n>` on the count of the run's own asks, is waited on until it ends (「A turn's
  send」), and the session it goes out in is ended for the next session the slot takes.
- **The turn is handed three things:** the review question, the task as the run was given it — which carries
  the depth, the shape a deep dive's item names and the budget line — and the document as it stands.
- **It looks for these faults and no others:** the question, or a part of it, left unanswered; a claim, a
  figure or a quotation the sources at the document's end do not carry, or that rests on no page the run read,
  which the reviewer settles by opening the source the document cites; a figure, a price, a rate or a version
  with no date or as-of time beside it; anything left standing as known that the run could not confirm, which
  belongs in the document's unconfirmed part; and a verdict the document's own sections do not deliver. Taste
  is never a fault: a sentence that could be shorter, an order another writer would have chosen and a section
  split another way all stay as they are.
- **It answers `PASS`, or its findings,** each a block opened by a `FINDING:` line naming the fault in one line
  and the part of the document it lies in, then a `WHY:` line saying what makes it a fault against a source, a
  rule or a part of the question. A reviewer names faults and rewrites nothing: it holds no part of the
  document's text, and every change goes back to the session that wrote it. An answer holding neither is taken
  as naming no fault, the run's log saying so.
- **Each finding sends the whole document back,** to a session of the run's own standing — its instructions, its
  record whole and every capability it was given — asked with the rewrite question (`prompts/runner.toml`,
  `[review]`) with the findings set in, the task and the document, and named `research-<run>-rewrite-<n>`. That
  turn's text is the document: kept as what the run wrote at once, and held to its shape again where the run is a
  deep dive's (「The deep dive's page」), so a rewrite that loses the shape is asked whole before it goes back to
  the reviewer.
- **Sends are bounded** by `[review]` `sends`: so many whole rewrites, and no more. A document the review still
  finds faults in after them files nothing and tells no room a link: the run closes `failed` with the faults it
  still holds named in its error, and a review turn that does not come back ends the run as any turn that does
  (「A cut run」). A deep dive's try counts that failure and its next continues from the last document written
  (「A run that continues」), so a retried dive researches nothing twice and runs the review from where the
  document stood; once its tries are spent the item is blocked and its repair worker is handed those faults.
- **Every ask, finding and rewrite is written into the run's log** under `review`.

## The page check

- **A deep dive's page is checked once, whole, before its report is told,** by the run's own model: once
  its Korean side is had and every narration its script allows is attached, and only while its items stand
  `finishing` and its document stands; a page whose report was told before, or whose document is gone
  (「The page」), is never checked again. It holds the finished page together — the two sides, their figures and
  terms, the citations and the narrations — after the document itself passed its review and was filed, and reads
  the page as its reader will.
- **Each ask of the check first gives back what its run still holds of agency,** by its owner
  (`DELETE /slot-requests?owner=research:<run>`): the run is closed, so all that can stand under its owner is
  an earlier check ask whose admission or give-back never reached agency, which agency keeps in the role's
  line, passed over but never dropped. A page therefore holds one check request at most. A release that
  does not go through leaves the check pending, asked again on the page's retry wait.
- **The check is one turn on a slot and a session of its own,** asked the way a run's are (「One run, step by
  step」): a slot with `requestKey` `research:<run>:check:<n>`, `n` the count of the check's asks the ledger
  keeps, counted before each ask so a check asked again is never asked under a request agency gave back,
  `owner` `research:<run>`, `role` the settings' role, `source` the line, and the run's provider and
  model; once it is let in, a session started on that slot on the run's line, its record the run's, no
  capabilities and no `boundMs`, its system prompt the deep-dive rulebook's section on the review
  (`prompts/runner.toml`, `[check]`) and the rulebook against destroying the system. The slot waits for its
  place however long that takes, with no clock of this unit's, and agency binds it to the check's session as
  it starts it (「The slots' children」); the one turn, named `research-<run>-check-<n>` on the same count,
  is waited on until it ends (「A turn's send」); the session is then ended and the slot given back. The turn's
  name is its own per ask as its slot's key is, since a stop stands over a turn's name until it is taken
  back and a name used again would be refused by it: a check asked again never runs under a name an earlier
  ask's stop still stands over. Its slot and its session are held under the run, so a restart gives them
  back. Agency asks the card its model needs for them, as for any slot that names no demand.
- **The turn is handed the finished page:** the check question, then the English side and the Korean side,
  each its title, its description and its body as the page holds them, then the English narration's script
  and the Korean narration's words as they were spoken.
- **It answers `PASS`, or its fixes,** each a block opened by a `FIX:` line naming the side — `en` or `ko`
  with the section's heading as the English side writes it, or `narration-en` or `narration-ko` — then a
  `WHY:` line, then the part rewritten whole: a section with its heading line first, a narration whole.
  An answer holding neither is taken as no fix, the run's log saying so; a turn that writes nothing, or a
  slot or session agency cannot give, leaves the check pending, asked again on the page's retry wait.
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
  until it is attached, under a key counted anew, so the voice unit makes a new one rather than answering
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
  language:** the language the artifact reader names in its `language`, where that is not Korean, or the
  first of the browser's own languages the page holds; Korean where neither names a language the page holds,
  and the only side where the page holds no Korean. Korean stays first in the markup and on the switch
  whichever side the page opened on.
- **A table stands as a table** where the result wrote it without the row under its head: lines that each
  open and close with a pipe, two or more running to the end of a paragraph the library reads, are given
  that row — a column under each cell of the first — and set apart from any prose the paragraph opens with,
  before the body is drawn. A document's tables are read the same way (`docs/api.md`, 「The fit」). The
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
  diagram that does not parse stays as its text. A page with no diagram loads nothing.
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
  lacks — a deep dive's or the document of a run told to its room — its document is read with the artifact
  service's `GET /documents/{id}`. Where the archive answers 404, the document no longer stands: the page is
  closed (`docs/store.md`, `pages`), lacking nothing, and is never drawn, asked for a part or checked again;
  its run's log says so under `filed`. Every item the document was filed for keeps the document's being gone
  as its `error`, and one still `finishing`, whose report nobody was told, waits for a try of its own after
  the retry wait, as after a failed try, so a fresh run researches it again. A run told to its room whose room
  was still waiting for the document is told once, its result whole, as a result that could not be filed is
  (「The room」). Any other answer to the read leaves the page to its work as it stands.

## The room

- **The room is told through the receiver's `POST /instructions`,** as a `notice` under the kind
  `research-ended:<run>`; a run that names no room is sent with none, and the receiver hands it the owner's
  private room.
- **A filed result** is told once its document's narration is attached (「The narration's sound」), as the
  answer in brief — the verdict, else a `SUMMARY:` block it still writes, else the title — and the one link,
  with the shape the chat agent answers in: one or two short lines in the owner's language and its own
  voice, then the link, and no grounds, sources or document text in the chat.
- **A result that could not be filed** is told whole; **a run with no answer** is told what it could not do;
  **a cut run** hands what it had written as unfinished, or one line saying the work was cut off.
- **A run the daemon asks for its own deep dive tells no room:** the dive's notices are its report
  (`docs/api.md`, 「The deep dive」), and its document is the page the daemon finishes (「The deep dive's
  page」).

## A cut run

- **A run is cut where what it stands on went away,** not failed. Agency being away is no loss: the call is
  asked again until agency answers (「Agency away」). Nor is a slot or a session agency dropped under the run
  once it was let in: the run takes its seat again and goes on (「A seat taken again」). The run meets a loss
  where agency answers that it went and the run could not take its seat again:
  - a call into agency for its slot, its session or a turn is answered with a failure of agency's own (5xx
    other than its drain's), or is answered 404 for the slot or the session the call names, which agency no
    longer holds, and the turn sent once more on a seat taken again does not come back either;
  - agency gives its slot back before it got a place, the admission answering `released` or `cancelled`;
  - its slot, given back at its end, is one agency no longer held (the finish answering `held` false);
  - this unit's stop ends a call still waiting for agency to come back.
- **A run that met a loss and filed no document closes `cut`,** its error naming the first loss; one that
  filed its document all the same closes `answered`. A round, the whole document or the narration that did
  not come for a loss leaves the result as it stands, as any turn that does not answer does, and the result
  is then judged as ever.
- **Anything else that ends a run with no document closes it `failed`:** a turn that wrote nothing while
  the run's slot stood, agency refusing a call for what it asked (another 4xx), a result short of its shape,
  or a filing that did not go through. A deep dive's try reads the outcome: a cut run's try is not counted,
  a failed one's is (`docs/api.md`, 「The deep dive」).
- **A cut run asked for a room tells it as a cut run** (「The room」), and the cut of a stop or a restart
  is the same outcome (「A stop」, 「A restart」).

## Agency away

- **A call into agency that agency does not answer is asked again until it does:** the call not going
  through, its connection refused or reset, its answer breaking off, or agency answering 503 `stopping` while
  it drains for its stop. This covers every call a run, a branch, a page check, a notice and a place make for
  their slots and sessions: a slot asked, its place asked for, a slot given back, a session started, read or
  ended, a turn sent, and an owner's release.
- **The waits grow:** the first is `away_first_ms`, each next twice the one before up to `away_most_ms`
  (`docs/settings.md`, 「Peers」), for as long as agency stays away. A restart of agency during a deployment
  therefore costs a run a few seconds and nothing else.
- **The same call goes again, so nothing is asked twice.** A slot is asked under the same request key and
  moved by the same token, which agency answers with the request already standing; a turn's send carries a
  `key` of its own, the same on every send of that turn, so a send agency cut off by its drain or its
  restart attaches to the turn still going under it (「A turn's send」).
- **Only agency's own answer ends what waits on it.** A refusal, or a slot it gave back before the run got
  a place, ends the run as before (「A cut run」); agency being away never does, and a slot or a session it
  dropped under a run already let in is taken again (「A seat taken again」). This unit's own stop ends the
  wait: the call ends as a loss, and the run is cut as the stop cuts it (「A stop」).
- **A hold is let go only once agency answered its give-back.** A slot's finish, a session's end or an
  owner's release that this unit's stop cut off while agency was away leaves the hold in the store, and the
  next start gives it back (「A restart」).

## A seat taken again

- **Agency's restart takes a let-in run's seat from under it.** A role session lives in agency's process:
  agency's start gives back every slot lease bound to a session of the process before, a session that stood
  idle is gone, and one whose turn agency picked up is ended once that turn's end is handed back (agency's
  `docs/sessions.md`, 「A restart hands the session over」, and `docs/role-slots.md`, 「The line」). The turn
  in flight comes back under its key (「Agency away」); the run's next call then finds its slot given back,
  its session start refused or its turn answered 404.
- **The run takes its seat again and goes on.** Where the run's session will not start, or a turn of the
  run's is answered lost (agency answering 404 for the session or failing with a 5xx of its own), the run's
  slot is asked for its place again. A slot agency gave back is replaced: a new slot of the run's role, on the
  road the run went out on, is asked under `research:<run>:seat:<n>`, the count of slots the run took again,
  its hold kept in place of the old one's, the session agency ended with the old one ended here too, and it
  is waited on until let in like the run's first (「One run, step by step」). The session is then started again
  on the slot as it was started before, with the same record and capabilities, and the turn is sent once
  more; the rounds go on from it, each prompt carrying the answer written last, so nothing the run wrote is
  lost to the new session.
- **Once for each call that met it.** A session that will not start on the new slot, or a turn sent once
  more that is answered lost again, meets the loss as before (「A cut run」). The slot the run gives back at
  its end is the one it stands on then.

## Ending a session

- **A session is ended once its turn has answered.** Agency answers the end 409 while a turn of the session
  runs — one whose send was lost on the way — and does not interrupt it. An end answered 409 is asked again
  every two seconds until the turn is over, however long that takes.

## A stop

- **A stop drains the daemon, whichever signal asks it:** SIGTERM, which a deployment's stop sends, and an
  interrupt alike. The routes accept no connection from then on, the loop starts no scan, pass or pull again,
  no place is asked, a place waiting gives itself back, and a place let in takes no try and is given back.
- **What is in flight is given `stop_seconds` to end** (`docs/settings.md`): a call the routes are
  answering is answered, a branch's ask among them, and a run under way goes on towards its close.
- **What has not ended by then is handed back before the process ends,** as a start would hand it back
  (「A restart」): each open run is closed `cut`, its error saying the unit stopped while the run was under
  way, and its room told what it had written; then everything each open run and each closed run's page check
  held of agency is given back by its owner, every place by the places' owner, and every arbiter demand the
  store holds is given back. A run is closed before what it held is given back, so its own work, which goes
  on until the process ends, finds it closed and tells no room a second time. A session agency did not end
  with its owner's release, and a notice to an agent under way, stay held in the store, and the next start
  ends them once their turns are over. A tell to a room already sent, the hand-back's own or one a run or a
  deep dive's notice sent as it ended, is waited on to its answer, since a room is told once. The process
  then ends, and a call still open ends with it.
- **What the store keeps is taken up by the next start, not waited for:** a try whose run was cut is asked
  again uncounted (`docs/design.md`, 「Nothing is given up」), and a page's missing part is asked again on
  its retry wait.

## A restart

- **A run is this unit's process's own.** A daemon that starts closes every run its store holds open as `cut`
  before its routes stand, and gives back everything the run held of agency by its owner, and every place
  the daemon had asked by the places' owner, `research:places` (`docs/design.md`, 「A node pulls」): one
  `DELETE /slot-requests?owner=research:<run>` gives back each slot the run, its branches and its page check
  asked, waiting or let in, and ends each session agency bound one of them to; each session the run held that
  agency did not end is then ended once its turn is over. Its room is told what it had written, as a cut run's
  is. A closed run whose review held a slot or a session at the restart is given back the same way, under its
  run's owner, and the check stays pending, asked again on its page's retry wait. A notice to an agent under
  way at the restart is given back too: its session is ended once its turn is over, and then everything its
  owner `research:notice:<itemId>` holds is given back, so the checkout is never let go under a turn still
  going (`docs/api.md`, 「The notices」); it is not told again.
- **A start waits for agency where agency is away,** each release asked again until it is answered
  (「Agency away」), so what the store holds is given back before the routes stand; a release still
  unanswered at a stop keeps its holds for the start after.
- **A closed run whose document still lacks its sound** is no open run: its synthesis stays kept, and its
  narration is followed or asked again on its retry wait, its room told once the sound is attached
  (「The narration's sound」).
