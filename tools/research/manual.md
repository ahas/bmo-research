# The research tools

Call an entry with `bmo use research/<entry> --json '{...}'`. Each answers a short text. An answer marked
`isError: true` is a refusal, and its text says why; the table at the end gives the next step for each. Every
call acts for the account or the unit this session is owned by, and reaches only what the account service's
relations let it: what it does not view is answered as not found, and a change of what it views and does not
edit is refused as forbidden. Make the changing actions (`taken`, `dismiss`, `stop`, `resume`, and `add`,
`change`, `remove` of the list entries) only on the word of the person you serve.

## research/ask

Queue a thing for the daemon; its report comes back to the room as an instruction.

    bmo use research/ask --json '{"name": "<the thing>", "address": "<its maker page>", "category": "it", "because": "<why it is asked, one line>"}'

- `name` (required): the thing's name, in English; one in another language is put into English through the
  gate's translator before the deep dive's model reads it. `address` (required): its maker's own page.
- `category`: default: `it`. `shape`: `manual` or `investigation`, only for a `manual-or-investigation` category;
  default: `manual`.
- `because`: why it is asked, in the asker's words.
- `follows`: the research item an ask from an earlier report follows from; `document`: that report's document.
  Pass either alone where only one is known; find the item with `research/queue`.
- Answer: `Queued #<item> <name> in <category> as a <shape>`, with the item or document it follows.

## research/queue

    bmo use research/queue --json '{"category": "it", "state": "waiting,running"}'

- `category`: one category; default: every one. `state`: a comma-separated list of `waiting`, `running`,
  `reported`, `fit`, `stuck`, `taken`, `dismissed`, `skipped`; default: every state.
- Answer: a `Held: ...` line for each hold first, then up to 50 items, one a line:
  `#<item> [<category>] <state> <shape> — <name> <report link>`.
  When no item matches, the line after the holds is `The queue holds nothing of that.`

## research/run

Send a web research out, only for a question that needs digging into: several sources to check or compare, or
an answer worth a document. A simple question — one value, one fact, anything a search or two settles — is not a
research: answer it with your own web search. The call answers at once with the run's id; the work goes on
behind it. What comes back to the room when the run ends is a reviewed document page, its spoken briefing at the
page's head and its share link, with the answer in a line or two before the link. A research asked any other
way — a role, a queue job, a subagent or a plain session of searching — brings none of those back, so a question
that needs digging into goes through this entry alone.

    bmo use research/run --json '{"query": "<the question, whole>", "language": "ko", "roomId": <this room id>, "asker": "<their name>"}'

- `query` (required): the question, written whole as the owner means it, in English. One in another language is
  put into English through the gate's translator before the run's model reads it; the result still comes back in
  the language it was asked in.
- `preset`: the mind-map preset by name. Leave it out unless this research calls for one in particular: the run
  then takes the default of whoever the room belongs to, where one is set, and otherwise picks the one its
  question calls for. A name is a shared preset (`research/presets`) or one belonging to whoever the room belongs
  to; any other is refused.
- `owner`: an owner's label, where the research is for something that keeps presets of its own: the run is mapped
  by those presets, `preset` naming one of them or a shared one and the owner's default standing where it is left
  out, and a run naming no `roomId` is told in the owner's room. It asks the edit access on that owner.
- `language` (required): `ko` or `en`, the language the asker wrote in. The document and its narration come in
  it, even where the query is written in English.
- `roomId`: the room the result comes back to; pass the room this turn answers.
- `asker`: who asked, as the room knows them; default: the person who asked. `options`: such as a brief, a table or the
  full document.
- `model`, `provider`: pass them only where the owner named a model for this research; default: the role's own.
- The supervisor whose turn makes the call is read from this session itself and kept on the run, so the
  research follows it where the role's agents follow their asker; no argument names it.
- Answer: `Research run <id> on search is <state> on <provider> · <model>.` That is all this call answers: the
  reviewed document, its briefing and its link arrive in the room on their own, minutes later.
- A question too large for one run is asked part by part: see 「A question too large for one run」.

## A question too large for one run

**When.** A question one research can answer stays one run. Chain only where a later part cannot be asked until an
earlier one is answered, or the parts are too much for one document. Parts that do not depend on each other and fit
one document stay one run, since a run's map and branches already cover them.

**Plan.** Write the few questions the conclusion needs, putting first those that later ones rest on. Give the chain
a short English name, written the same way in the memory and in every query. Tell the person the list in a line or
two, and write the chain memory before the first run.

**The memory.** One `bmo/brain_learn` row of type `state`, with the room and the person as subjects. It holds the
large question and what the conclusion is for; each part with its state (`waiting`, `running` with its run id,
`done`, `unanswered`); the facts, one line each with date and source address; and the next step.

    bmo use bmo/brain_learn --json '{"type": "state", "source": "inferred", "subjects": [{"type": "room", "key": "<room id>"}, {"type": "person", "key": "<their id>"}], "text": "Research chain: <name>. Question: <the large question>. For: <what the conclusion is for>. Parts: 1 <question> (waiting); 2 <question> (waiting). Facts: none yet. Next: send part 1.", "probe": "Part 1 of 2 of the research chain <name>"}'

Rewrite it whole, with `strengthens` set to its id, the same type and subjects, and every part and fact kept in
the text, as soon as `research/run` answers a run id, and again when that run's facts are taken. Go on with the id
each rewrite answers. Give `probe` the words of the part under way; where the
answer's `probe.found` is false, rewrite the row as the brain's manual says.

**The query.** Write it in English. The first line names the part and the chain, then comes the question, whole,
then the facts this part rests on and no others, each with its date and source address. A second part:

    bmo use research/run --json '{"query": "Part 2 of 2 of the research chain \"<name>\". Answer this part alone.\n<the question, whole>\nEstablished by earlier parts, take as given:\n- <fact> (<date>, <source address>)", "language": "ko", "roomId": <this room id>, "asker": "<their name>"}'

**When a run ends.** The notice quotes the query and not the run id. Find the memory and take the id from it:

    bmo use bmo/brain_list --json '{"type": "state", "status": "active", "subject": {"type": "room", "key": "<room id>"}, "words": "Research chain"}'

Find the run's document by its label, then read it whole; its `content` is base64.

    bmo use artifact/artifact_documents --json '{"label": "research:<run id>"}'
    bmo use artifact/artifact_content --json '{"documentId": <document id>}'

The same lookup shows whether a run ended when no notice came.

**What is a fact.** A statement the document ties to a source, kept with its date and address. The verdict, a
recommendation, a guess and anything under the unconfirmed part are not facts. Where two parts disagree, keep both
with their sources and mark the point open.

**The room.** Tell each part's result as its notice asks, one or two lines and the link, saying which part of how
many it was. Then send the next part in the same turn.

**Changing course.** Drop a part the facts made needless, reword one they changed, and add one only where the
conclusion cannot stand without it.

**A failed or cut run.** Send that part once more. If it fails again, mark it `unanswered` and go on. Where later
parts cannot be asked without it, conclude with what stands. From a cut run's text, keep only sourced facts.

**The end.** Conclude from the gathered facts alone, naming the fact each point rests on and what stayed open. File
the conclusion with `artifact/artifact_publish` and hand over the link, or do the work the facts were gathered for.
Then move the memory to `done` with `bmo/brain_move`; where the person calls the chain off, to `invalidated`.

## research/skill

Read one research skill whole, with the asker's own rule for its kind.

    bmo use research/skill --json '{"name": "bmo-research-restaurants", "asker": "<their name>"}'

- `name` (required): `bmo-research-restaurants` (places to eat, food to order), `bmo-research-products` (a thing
  to buy, a price), `bmo-research-investment` (where to put money, a stock forecast), `bmo-research-study-material`
  (material to learn a subject from), `bmo-research-security-advisories` (a vulnerability, an advisory),
  `bmo-research-economy-brief` (a day's economic news), `bmo-research-deep-dives` and `bmo-research-routine` (a
  deep look at a thing somebody made), `bmo-research-kinds` (what any search checks and attaches),
  `bmo-docs-plain-writing` (how the words read).
- `asker`: who asked; default: the account this session is owned by.
- Answer: `SKILL <name>:` and the skill's body, then `THE ASKER'S OWN RULE:` and their rule where they keep one.
  Where their rules file does not read, the answer says so: apply the default rule and tell the room.

## research/rulebook

Read one rulebook this search run was handed, whole, once its deciding section says it applies.

    bmo use research/rulebook --json '{"name": "bmo-research-products"}'

- `name` (required): the rulebook's name as the run's instructions name it.
- Answer: as `research/skill`, with the run's asker's own rule after it.

## research/taken and research/dismiss

    bmo use research/taken --json '{"item": <research item>, "job": <job item filed for it>}'
    bmo use research/dismiss --json '{"item": <research item>}'

- `taken` records the job item filed for a reported item: `item` and `job`, both required. File the
  verification with the report's link in its brief first, then record it here.
- `dismiss` drops an item (`item`, required); nothing turns it up again.

## research/categories, research/sources, research/recipients, research/rooms

`action` is `list`, `add` or `remove`, and for `categories` also `change`; default: `list`.

    bmo use research/categories --json '{"action": "list"}'
    bmo use research/sources --json '{"action": "add", "category": "it", "kind": "rss", "address": "<feed address>"}'
    bmo use research/rooms --json '{"action": "add", "category": "security", "room": <room id>}'

- `categories`: `add` needs `name`, `purpose` and `shape` (`manual-or-investigation`, `advisory`, `brief`,
  `topic`), and takes `cadenceMinutes`, `gatherMinutes`, `instruction` (a topic's own, in English: one in another language is put into English through the gate's
  translator before the model reads it), `calendar`
  (`{"realm": ..., "calendarId": ...}`, for a topic's dated findings), `provider` and `model`. `change` needs
  `name` and takes the same fields: an empty `provider` or `model` names no model, so the runs take the road agency gives research, and
  `"calendar": null` takes the calendar away. `remove` needs `name`.
- `sources`: `list` takes `category`. `add` needs `category` and `kind` (`huggingface-trending`,
  `huggingface-search`, `arxiv`, `github-releases`, `rss`, `page`), and takes `address` (required for `rss` and
  `page`), `query` (the search words, an arXiv query, or `owner/name` for releases), `pattern` and `strategy`
  (`direct` or `browser`) for a page, `require` and `exclude` (word lists), `everyMinutes` and `limit`.
  `remove` needs `source`, the id `list` shows.
- `recipients` and `rooms`: `category` is required. `add` and `remove` take `room` (a receiver room id) or, for
  `recipients` alone, `agent` (an agent that answers no room); pass exactly one.

`categories` takes `preset` on `add` and `change`, the node preset its deep dives are mapped by; an empty one
on a `change` names none.

## research/presets

A preset is the set of nodes and links a research's mind map starts from. `action` is `list`, `show`, `put` or
`remove`; default: `list`.

    bmo use research/presets --json '{"action": "show", "name": "default"}'
    bmo use research/presets --json '{"action": "put", "name": "gpu", "purpose": "Graphics cards.", "nodes": [{"key": "power", "ko": "<Korean name>", "en": "Power draw", "holds": "What the card draws under load."}]}'

- `show` answers the preset as JSON, in the fields `put` takes.
- `put` makes the preset or replaces it whole, so change one by putting back what `show` answered with the change
  made. `nodes` (required): each `key` (lower-case letters, digits and -), `ko`, `en` and `holds`, with
  `optional` for a node taken only where a research includes it. `links`: each `from` and `to` by key, with a
  `label`. `x` and `y` are where the console drew a node: keep them.
- `remove` needs `name`; `default` and a preset a category names are not removed.
- `owner`: an owner's label, to work on the presets that owner keeps: `list` answers its default, its own and the
  shared ones marked `[shared]`; `show` reads its own preset, else the shared one; `put` and `remove` change its
  own alone, which asks the edit access on that owner. Without `owner` every action is on the shared presets.

## research/stop and research/resume

    bmo use research/stop --json '{"category": "it"}'

- `category`: default: every category. A run under way finishes. Tell the owner a stop before you make it.
- `run`: one research run to stop by its number, instead of a category. It closes as cut at once, its turn is
  interrupted and its room is not told; tell the owner yourself. Refused with `run-ended` where it has ended,
  and with `daemon-run` where the daemon asked for it: its next pull takes it again, so stop its category.
- Answer: each category with its state, one a line. Confirm with `research/queue`, whose `Held:` lines show it.
  With `run`, one line naming the run and its state.

## Refusals

| Refusal | What to do |
|---|---|
| `the call names no <key>` | add that argument and call again |
| `<word> is no shape`, `is no item state`, `is no category shape`, `is no action of ...` | use one of the values listed above |
| `403 forbidden: ...` | this session's owner views it and may not change it, or the session names no owner: do not retry; tell the room |
| `... add names a room or an agent, one of them` | pass exactly one of `room` and `agent` |
| `<category> holds no such recipient` | list the category's recipients and name one it shows |
| `<name> is no research skill: <names>` / `<name> is no rulebook this run was handed: <names>` | call again with one of the names the refusal lists |
| `this run was handed no rulebook` | go on without one |
| `400 bad-request: ...` (such as `category x does not take the shape y`, `item N filed no document M`) | fix what the sentence names |
| `404 not-found: ...` | the item, category or source does not exist, or is not this owner's to view: read the ids with `research/queue` or the entry's `list` |
| `409 conflict: ...` | the item's state does not allow it, the name is taken, or the preset is the default one or a category names it: read it back with `research/queue` or `list` |
| `503 unavailable: ...` from `research/run` | the run cannot go out now: tell the room and try again later |
| `the record's ownerAccount: ...`, `the record's labels.unit: ...`, `the session record names no owner: ...` | the session's record is broken: do not retry; tell the room what failed, with the sentence |
| `401`, `500 failed`, `502 upstream-failed`, the daemon's settings or `BMO_DATA_DIR` not read, no `prompts/skills`, a connection error | the research unit is broken: tell the room what failed, with the sentence |
