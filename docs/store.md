# The store

One SQLite file, `research.db`, in the folder the settings' `store` names under the data root. Its schema
starts at the 1.0.0 baseline, version 20 in the file's own `user_version`, and is at version 34 now: the
daemon, and `bmo-research migrate`, make the baseline's tables as they start where the file has none, with
the three first categories (`docs/api.md`, 「categories」), and then take each step after the baseline, each in
a transaction of its own that records its version. Version 21 keeps the owner an item and a research run are
asked for (`owner_account` and `owner_unit` on `queue` and `research_runs`), every row standing before it
naming none. Version 22 gives the finished page's consistency check the names of its own, the review
being the work over a document before it is filed: `page_reviews` is `page_checks` with its `checked_at`,
`research_runs.check_asks` counts its asks, and a page waits under `check` and `check-fixes`. Version 23 takes
the `slot` rows out of `research_holds`, which holds sessions alone; a research run asks no slot. Version 24
takes `try_id` off `demands`: a demand stands for the research run that asked it. Version 25 keeps
`asked_by` on `research_runs`, the supervisor whose turn asked the run. Version 26 gives `categories` and
`stack` an owner, and every owned table a `related` mark: whether the owner's tuple stands in the account
service (`docs/design.md`, 「Who reaches what」). A row standing before it owns nothing until
`bmo-research own` settles it. Version 27 adds `presets`, `preset` on `categories`, and `preset` and `nodes`
on `research_runs`. Version 28 keeps `language` on `research_runs`, the language a room's research was asked
in (`ko` or `en`), or null where none was named. Version 29 seeds `presets` from `prompts/presets.toml` in
that step, with `simple` and `troubleshoot`; version 30 seeds `survey` the same way, each inserted
only where the store holds none of that name, so a change of one of them is kept. Version 31 adds
`owned_presets`, `owned_preset_defaults` and `owned_preset_rooms`; version 32 keeps `followed_owners`.
Version 33 renames a `default` preset the store holds to `product`, or to the first of `product-2`,
`product-3` and so on that no shared or owned preset is named, moves the categories and the owners' shared
defaults naming it to that name, and seeds the general `default`; a store holding no `default` is seeded
with `default` and `product`. Version 34 keeps what a restart takes a research run up from: `launched` and
`seat` on `research_runs`, and the `research_turns` table.
An install from the last release before 1.0.0 holds version 20 and the baseline's schema,
and takes the steps after it. A store of an older version is refused, with its version named: the last
release before 1.0.0 brings it up first. One newer than the binary is refused too. A write that finds
the file locked by another process waits for the lock to be let go, however long that takes. Times are epoch
milliseconds; lists are JSON arrays. A stored word that is none of its column's words, and a list that does not
read, refuse the read, naming the column and what it holds.

## `categories`

| Column | Holds |
|---|---|
| `name` | The category's name; the primary key |
| `purpose` | Its purpose, a line |
| `shape` | `manual-or-investigation`, `advisory`, `brief` or `topic` |
| `cadence_minutes` | How often its sources are read where a source names no cadence |
| `gather_minutes` | How often a brief or a topic category is gathered, or null |
| `instruction` | A topic category's own question, or null |
| `calendar_realm`, `calendar_id` | The calendar a topic's dated findings are written to, or null |
| `provider`, `model` | Its road, or null for the settings' |
| `state`, `state_at` | `running` or `stopped`, and when it was last changed, or null |
| `owner_account`, `owner_unit` | The account or the organisation unit that owns it, at most one of them; both null until settled, and a category nobody owns is not worked |
| `related` | 1 once its owner's tuple is written to the account service, 0 while it waits to be |
| `created_at` | When it was registered |
| `preset` | The node preset its deep dives are mapped by, or null |

## `presets`

The node sets a research's mind map starts from (`docs/api.md`, 「presets」). A store is seeded with `default`,
for any question no other preset fits, `product`, for one thing somebody made, `simple`, for a question after
one value or fact, `survey`, for a question after the values several official sources state, and `troubleshoot`, for a fault to be fixed.

| Column | Holds |
|---|---|
| `name` | The preset's name; the primary key |
| `purpose` | What it is for, a line |
| `map` | Its nodes and links, a JSON object |
| `updated_at` | When it was last put |

`default` is the preset a run takes where its choice turn names none, and is never removed. `product` maps a
research of one thing somebody made.

## `owned_presets`, `owned_preset_defaults`, `owned_preset_rooms`

What is kept for an owner's label (`docs/api.md`, 「owned presets」).

| Table | Holds |
|---|---|
| `owned_presets` | `owner`, `name` (together the primary key), `purpose`, `map`, `updated_at` |
| `owned_preset_defaults` | `owner` (the primary key), `name`, and `owned`: 1 for the owner's own preset, 0 for a shared one |
| `owned_preset_rooms` | `room_id` (the primary key) and the `owner` it is paired with |

## `followed_owners`

One row: the last owner record revision followed (`docs/api.md`, 「Owner records」).

## `sources`

| Column | Holds |
|---|---|
| `id` | The source's key |
| `category` | The category it belongs to |
| `kind` | Its kind (`docs/sources.md`) |
| `address` | Where it is read |
| `query` | The query its kind takes, or null |
| `pattern` | A `page` source's link pattern, or null for another kind |
| `strategy` | How a `page` source's listing is read, `direct` or `browser`, or null for another kind |
| `require`, `exclude` | The filter's words, JSON lists |
| `every_minutes` | Its own cadence, or null for its category's |
| `item_limit` | How many items one reading asks for |
| `failure_count` | Readings failed since the last that did not |
| `last_error` | The last reading's failure sentence, or null when it succeeded |
| `read_at` | When it was last read, or null |
| `scan_count` | Readings made, failed or not |
| `last_yield` | Candidates the last reading that succeeded turned up past the filter, or null |
| `last_taken` | Of those, the ones it kept as new seen rows, or null |
| `created_at`, `changed_at` | When it was registered and last changed |

## `seen`

Every candidate judged, once, by its key.

| Column | Holds |
|---|---|
| `key` | The canonical address, else the name lower-cased; the primary key |
| `category` | The category of the source it came from |
| `name`, `maker`, `address` | What the candidate is, who made it and the maker's page for it |
| `kind` | The item kind its source turns up |
| `published_at` | When it appeared, where the source says |
| `source_id` | The source it came from |
| `state` | `unqueued`, kept and not yet queued, which the scan's pass queues before it ends; `queued`, an item stands for it; `archived`, the archive already holds it; `stale`, an advisory whose recorded date predates the platform's age floor, never queued |
| `item_id` | The item made of it, or null |
| `found_at` | When it was read |

## `queue`

The items (`docs/api.md`, 「queue」).

| Column | Holds |
|---|---|
| `id` | The item's key |
| `category` | Its category |
| `key`, `name`, `maker`, `address`, `kind`, `shape` | The thing, as its candidate or the ask named it |
| `source_id` | The source it came from, or null for an ask |
| `asked` | 1 for an ask, 0 for an item the scan took in |
| `origin` | Where it came from: `source`, `asked` or `follow-up` |
| `because` | The words its ask was made with, or null |
| `owner_account`, `owner_unit` | The account or the organisation unit it was asked for, at most one of them; an item the scan took in, or an ask naming none, is its category's owner's (`docs/api.md`, 「The wire format」) |
| `related` | Its owner's tuple's mark, as a category's |
| `parent_item_id`, `parent_document_id` | The item and the document a follow-up follows from, or null |
| `parent_title`, `parent_share_url` | That document's title and live link as they stood when it was asked, or null |
| `priority` | Its place in its category's queue, highest first |
| `state` | Its state |
| `tries`, `retry_at` | The tries counted — each failed one and the one under way, an interrupted one taken off — and when the next may be made |
| `run_id` | The research run of the latest try |
| `document_id`, `title`, `description`, `share_url` | The document the run filed, and its live link; what its page holds and lacks is the document's `pages` row |
| `fit`, `touches` | Whether the document asks the owner's word, and what an advisory touches |
| `plan` | The heading of the document's plan section |
| `job_item_id` | The job item the chat agent filed for it |
| `repair_item_id` | The job item filed for the repair worker while it is stuck, or null; cleared as it is asked again |
| `error`, `error_at` | Why the latest try failed or was interrupted, or the floor a skipped advisory was judged against, and when that try ended; null while a try is under way and after one that filed its document, until the archive answers 404 for that document, which it then names with when that was read |
| `found_at`, `created_at`, `changed_at` | When its candidate was found, when it was queued and last changed |

## `runs`

| Column | Holds |
|---|---|
| `id` | The try's key |
| `category` | The category it ran for |
| `item_id`, `item_ids` | The item it was asked for, and every item it carries, a JSON list |
| `try` | The try's number |
| `run_id` | The research run, or null where the ask was refused |
| `state`, `outcome`, `error` | How it stands, the research run's outcome, and why it failed |
| `started_at`, `ended_at` | When it was asked and when it ended |

## `reports`

| Column | Holds |
|---|---|
| `id` | The report's key |
| `item_id` | The item told |
| `recipient` | Who was told: `room:<roomId>` or `agent:<agentName>` |
| `kind` | `report`, told once its page is whole; `stuck`, the notice that a stuck item's repair was handed off; `stuck_failed`, the notice that it could not be filed; `unheard`, the notice that its narration keeps failing; `part`, a touched repository's part to its worker |
| `instruction_id` | The receiver's instruction, or null for a turn |
| `state`, `error` | `sent` or `refused`, and why |
| `at` | When it was sent |

## `pages`

What each filed document's page holds and still lacks, one row per document: a deep dive's page, finished
for the item its run was asked for, and the document of a run told to its room, finished for that run
(`docs/api.md`, 「The page」; `docs/runner.md`, 「The narration's sound」).

| Column | Holds |
|---|---|
| `document_id` | The document; the primary key |
| `item_id` | The item the page is finished for, or null for the document of a run told to its room, finished for the run that filed it |
| `languages`, `narrations` | The languages the page holds, and those whose narration it plays, JSON lists, Korean first |
| `pending` | What it still lacks before its report or its room is told — `korean`, `narration-ko`, `narration-en`, `check`, `check-fixes`; `korean` also while the Korean side held is to be had again — a JSON list, empty where it lacks nothing |
| `pending_retry_at` | When what it still lacks may be asked again, or null where nothing is pending |
| `translation_tries`, `narration_tries` | The Korean sides and the narrations asked for it |
| `gone_at` | When the archive answered 404 for the document, closing the page as failed, or null while the document stands; a closed page is never drawn or asked again |

## `renderings`

The Korean side of a deep dive's page, kept so the page can be drawn again (`docs/api.md`, 「The page」).

| Column | Holds |
|---|---|
| `document_id` | The page's document; the primary key |
| `title`, `description`, `body` | The Korean title, description (or null) and markdown body |
| `created_at` | When it was had |

## `syntheses`

The synthesis asked of the speaking service for each narration a page still lacks, kept until its sound is
attached, so a narration has one synthesis living at a time (`docs/api.md`, 「The page」).

| Column | Holds |
|---|---|
| `document_id`, `language` | The page's document and the narration's language, `ko` or `en`; the primary key |
| `synthesis_id`, `characters` | The speaking service's synthesis, and how many characters it was asked to speak |
| `asked_at` | When it was asked |

## `translated_parts`

Each part of a deep dive's Korean side as it is had, or as a Korean side that did not agree held it in the
part's place, so a Korean side asked again translates only the parts it lacks; a part kept is taken only while it
agrees with its English part (`docs/api.md`, 「The page」).

| Column | Holds |
|---|---|
| `document_id`, `english` | The page's document and the part's English text; the primary key together |
| `korean` | The part's translation |

## `page_texts`

What a deep dive's page holds beside the run's result: the page check's rewrites and the Korean narration's
words.

| Column | Holds |
|---|---|
| `document_id`, `name` | The page's document and the text's name; the primary key together: `body-en` the English body as the page check rewrote it, `narration-en` the English script as the page check rewrote it, `narration-ko` the Korean narration's words as they were last spoken or rewritten |
| `text` | The text |

## `narration_asks`

How often each narration of a page was asked anew, which its synthesis's key carries
(`docs/api.md`, 「The page」).

| Column | Holds |
|---|---|
| `document_id`, `language` | The page's document and the narration's language; the primary key together |
| `renewed` | How many times it was asked anew: after a synthesis that ended without its sound, or a page check that rewrote it |

## `page_checks`

A deep dive's page's one check (`docs/runner.md`, 「The page check」).

| Column | Holds |
|---|---|
| `document_id` | The page's document; the primary key |
| `answer` | What the check wrote |
| `applied` | The indices of its fixes applied or left out, a JSON list |
| `remade` | The languages whose narration the check had made again, a JSON list |
| `checked_at` | When it answered |

## `recipients`

| Column | Holds |
|---|---|
| `id` | The registration's key |
| `category` | The category it hears |
| `kind` | `room` or `agent` |
| `room_id`, `agent_name` | The receiver's room, or the agent; one of the two |
| `origin` | `owner` or `added` |
| `added_at` | When it was added |

## `facts`

The figures the economy briefs carried, a series a later reader takes in.

| Column | Holds |
|---|---|
| `id` | The fact's key |
| `name`, `value`, `unit` | The figure, as the brief wrote it |
| `as_of` | The date it stands for, as the brief wrote it |
| `source_address` | Where it was read |
| `run_id` | The research run whose brief held it |
| `document_id` | That brief's document |
| `created_at` | When it was kept |

## `stack`

The platform's stack inventory, the ground an advisory is judged on.

| Column | Holds |
|---|---|
| `id` | The row's key |
| `component`, `version` | A distribution, a runtime, a library or a program, and the version run |
| `place` | The host it runs on, or null |
| `repository` | The repository that runs it, or null |
| `worker` | The agent that keeps that repository, or null |
| `owner_account`, `owner_unit`, `related` | Its owner and its tuple's mark, as a category's |
| `added_at` | When it was added |

## `research_runs`

The runner's ledger (`docs/runner.md`): one row per research run.

| Column | Holds |
|---|---|
| `id` | The run's key |
| `key`, `line` | The research key it was asked at, and the line it goes out on |
| `query`, `asker`, `options`, `room_id` | What was asked, by whom, with which options, and the room it is told to, or null |
| `language` | The language a room's research is written and narrated in, `ko` or `en`, or null where the question's script decided it |
| `asked_by` | The supervisor whose turn asked it, or null where none did (`docs/api.md`, 「research runs」) |
| `owner_account`, `owner_unit` | The account or the organisation unit it was asked for, its item's for a deep dive's run, at most one of them; both null for a row that owns nothing, whose document is not filed (`docs/runner.md`, 「The document」) |
| `related` | Its owner's tuple's mark, as a category's |
| `provider`, `model` | The road its sessions go out on: the ask's where it named a road, else its role's first seat's, and the road of the seat it last worked on once a session of it was started there |
| `state`, `outcome`, `error` | `waiting`, `running` or `closed`; `answered`, `failed`, `skipped` or `cut` once closed; and why it failed or the floor it was skipped against |
| `started_at`, `finished_at` | When it was asked, and when it closed |
| `branches_allowed`, `branches` | How many branches it may open, and how many it opened |
| `record` | The run's research record, the JSON object its sessions carry under `labels.research` |
| `tells` | 1 where its end is told to its room, 0 for a run the deep dive asked |
| `turns` | The names of the agency turns it went out under, a JSON list |
| `written` | The result its writer's turns last wrote — a first answer, a round, a whole document, a rewrite or a narration, and a fill's answer only where the fill's answer became the result. A turn that judges what was written, a scope marker or a review, and a fill whose answer was not accepted, stand in `turns` and never here. Kept for a cut run's room and for a run that continues from it |
| `continues` | The run whose result it continues from (`docs/runner.md`, 「A run that continues」), or null |
| `answered` | The rounds that answered, each node pass that did as `node:<key>` and each node a pass added as `added:<key>`, in the order they were asked, each once, a JSON list |
| `check_asks` | How many times its page's check has been asked, which numbers that ask's turn (`docs/runner.md`, 「The page check」) |
| `document_id`, `title`, `description`, `link` | The document it filed, its head, and its share link |
| `preset`, `nodes` | The preset its mind map is made from and that preset's nodes and links as it was asked or chosen, a JSON object; both null for a run with no map. The name is the one the preset had then: `default` on a run asked before version 33 is the map `product` holds now |

| `launched` | What the run was launched with, a JSON object, until it closes; then null |
| `seat` | The seat its sessions are started on, a JSON object, or null |

## `research_turns`

The journal of an open run's turns, one row per turn name, from which a restart takes the run up; a closed run
keeps none. A row is written before its send leaves and ended on agency's own answer or failure; a send this
unit's stop ended leaves it in flight. A branch's row is written when it is counted, before any session, and
ended with what its ask was answered; one whose caller let go, or that nobody will ask for again, is deleted.

| Column | Holds |
|---|---|
| `run_id`, `name` | The research run and the turn's name; the primary key together |
| `angle`, `branch_index` | The angle and the index of the branch the turn works, or null for a turn of the run's own |
| `session`, `key` | The session the turn was sent into and the key it was sent under |
| `demand` | The demand the turn's session stands on, or null |
| `answer`, `failure` | What the turn wrote or why it failed; both null while it is in flight |
| `lost` | 1 for a failure of a turn agency could not carry |

## `research_log`

| Column | Holds |
|---|---|
| `id` | The line's key |
| `run_id` | The research run it is about |
| `at`, `kind`, `text` | When, which step (`docs/api.md`, 「research runs」), and what it says |

## `research_holds`

What a research run, its page's check, or a notice to an agent holds of agency while it stands, so a restart
knows which sessions to end and, for a notice, which owner to give back (`docs/runner.md`, 「A restart」). A
session's row stands from that session's start to its end, so every one agency may still hold is found: the
one the run works in, and any its stop or its restart left standing. A restart ends each session of an open run
that no turn in flight in `research_turns` stands in. A notice keeps the lock on the checkout it
is being read in beside its own session.

| Column | Holds |
|---|---|
| `id` | The hold's key |
| `run_id` | The research run; for a notice's hold, the item the notice is about |
| `kind`, `value` | `session` and the session's id, for a run or its page check; `notice-slot` and the notice's slot token, or `notice-session` and its session, for a notice |

## `demands`

Every demand of this unit's work the daemon holds of the card master, kept until it is given back: a stop
keeps them, a run taken up stands on its own again, a start gives back one whose run is not open and a branch's
no turn in flight on a session names, and a pass gives back one whose run has closed (`docs/api.md`, 「The engine」).

| Column | Holds |
|---|---|
| `id` | The demand's id, as the master gave it |
| `run_id` | The research run it stands for: the run that asked it, or the run a branch was opened from |
| `within` | The demand it was asked within, a branch's run's, or null for the card a run asks for itself |
| `service` | The card service it asks a card of |
| `asked_at` | When it was asked |

## `research_settings`

| Column | Holds |
|---|---|
| `id` | 1, the one row |
| `value` | The research settings as the owner last set them, a JSON object |
