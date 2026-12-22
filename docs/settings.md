# Settings

The daemon reads one TOML file: the one `BMO_RESEARCH_SETTINGS` names, else `research/settings.toml`
under the data root. The data root is the folder `BMO_DATA_DIR` names, else `$HOME/.local/share/bmo/data`; where
neither variable is set the daemon refuses to start, naming both.
A file that does not stand leaves every default; a key the file does not name keeps its default; a key
the daemon does not know is refused, naming it. A path may open with `~/`, the home folder.

## The daemon

| Key | Default | Meaning |
|---|---|---|
| `listen` | `127.0.0.1:3238` | The loopback address the routes are answered on |
| `token_file` | `research.token` | The file under the data root's `env/` holding the daemon's own bearer token, which every route takes beside a unit's key (`docs/api.md`, 「Who calls」); written at the first start where it does not stand, mode 0600 |
| `store` | `research` | The folder under the data root the store `research.db` stands in |
| `console_folder` | `client/dist` | The folder the console bundle's build stands in, from the folder the daemon runs in (`docs/api.md`, 「The console face」) |
| `tick_seconds` | 30 | How often the loop reads the sources due, asks again what a page lacks, finds the items whose retry wait has ended and reads the machine's room again when a hold is what stopped the pull; a pace, never a bound. How many deep dives run is no setting: it is the machine's room for one more launch, read from agency, and on a road the engine watch names, that watch's `cards` (`docs/design.md`, 「A node pulls」) |
| `retries` | 3 | How many times a failed try is tried again before the item is `stuck` and the repair worker is asked to fix the cause; a stuck item is still tried on every retry wait, and an interrupted try is not counted (`docs/api.md`, 「The deep dive」) |
| `retry_minutes` | 5 | How long a failed try, or what a page still lacks, waits before it is tried again; what a page lacks is asked on every such wait until it is had, and an interrupted try waits for none |
| `restore_wait_minutes` | 20 | How long a run's demand for its engine waits before the owner's private room is told, once, that the engine has not come back; the demand goes on waiting |
| `poll_seconds` | 30 | How long the daemon waits between two readings of a run under way |
| `stop_seconds` | 20 | How long a stop waits for the calls being answered and the runs under way to end before it hands back what is left (`docs/runner.md`, 「A stop」); a bound on the stop alone, never on a run while the daemon runs |
| `user_agent` | `bmo-research` | The `User-Agent` the daemon reads the sources with; one that builds no HTTP client stops the start, naming it |
| `source_limit` | 30 | How many items one reading of a source asks for, where the source is added naming no `limit` (`docs/api.md`, 「sources」) |

What differs by category — its shape, its cadence, its road and its recipients — is no setting but
the category's registration (`docs/api.md`, 「categories」), kept in the store.

## The road: `[road]`

| Key | Default | Meaning |
|---|---|---|
| `provider` | `registered` | The provider a run goes out on, where its category names none |
| `model` | `flash-next` | The model a run goes out on, where its category names none |

## The Korean side: `[translation]`

How a page's body is cut for agency's translator (`docs/api.md`, 「The page」).

| Key | Default | Meaning |
|---|---|---|
| `part_chars` | 2500 | The most characters one part sent to the translator holds |
| `parts_out` | 2 | How many parts of one document are out with the translator at once |
| `parts_out_total` | 4 | How many translations this unit has out with the translator at once across every page, its titles, sections and narrations included: the translator's slots. The rest wait their turn here, in the order they were asked |

## The engine watch: `[engine]`

Which registered models the runs stand on, the arbiter service each one's engine is, and the arbiter's
master that grants them (`docs/design.md`, 「The engine a run needs」). Where the watch names a master, a run
going out on the watch's `provider` and one of its `models` asks one card of that model's `service` for itself
and starts no session until the master grants it, holds it across its sessions and gives it back as it ends; a
branch of a run holding a card asks its own within it, and a road the watch does not name asks no card at all.
Which card answers is the master's; no setting names a node.

| Key | Default | Meaning |
|---|---|---|
| `address` | empty | The arbiter's master, which grants the demands; empty asks no demand, and every run starts its first session as its seats answer |
| `token` | empty | The file under the data root's `env/` whose text is the master's bearer token; empty where the master takes none |
| `provider` | `registered` | The provider whose models the watch names |
| `models` | none | Each watched model, a table of `registration`, its name in agency's registry, and `service`, the arbiter service its engine is; an empty list watches nothing |
| `pool` | `research` | The key every demand of this unit's work is asked under: handed to the master with each demand, and to agency with a session's start where that session stands on no demand of this unit's; empty names none |
| `cards` | 1 | The most cards of each engine that pool uses at once, whoever in this unit asks, a room's research among them; on a watched road the daemon starts no more tries at once than this |
| `rank` | none | The rank every demand of this unit's work is asked at, the lower first, and handed to agency beside the pool; none takes the master's default |

## The runner: `[runner]`

How a research run goes out (`docs/runner.md`).

| Key | Default | Meaning |
|---|---|---|
| `search_role` | `voyager` | The role every run goes out as: its own sessions, its branches' and its page check's are started from that role's configuration, as one of its seats (`docs/runner.md`, 「The keys」) |
| `capabilities` | `room.chat`, `room.tools`, `web.read`, `web.sites`, `web.branches`, `web.rulebooks` | The capabilities a run's session record keeps, handed as `toolsAllowed`: `web.branches` is left out where the run may open no branch, `web.rulebooks` where it is handed no rulebook. A review's session is handed only `web.read` and `web.rulebooks` of them, and no capability the settings leave out reaches it (`docs/runner.md`, 「The review」) |
| `skills` | empty | The folder the skills a run is composed of are read from, a folder a skill under its name; empty reads `prompts/skills/` in the release the running binary stands in, where the release build places them (`docs/runner.md`, 「The line's instructions」) |

## A person's own rules: `research/people.toml`

A file of its own under the data root, beside the settings and apart from them: the daemon never reads it,
and the research tool's two skill readers, `research/rulebook` and `research/skill`, read it at every call
(`docs/api.md`, 「The tools」). It holds the rules a person keeps for a kind of research in their own words,
which stand in place of that kind's default: a restaurant recommendation filtered by the asker's own
checklist rather than the restaurant skill's default rule. It is the installation's private data, written by
the owner, never a file of this repository. A file that does not stand holds no one's rule.

| Key | Meaning |
|---|---|
| `person` | A list of tables, one a person who keeps rules of their own |
| `person.names` | The names an asker who is named is matched by, as said and case aside: the words a room knows the person by |
| `person.accounts` | The account ids an asker naming no name is matched by: the account the session record's `account` names |
| `person.rules` | A table: each key a skill's name, such as `bmo-research-restaurants`, each value the person's own rule for that skill's kind, opening with the name the result's `RULE:` line gives it |

## The research settings' defaults: `[research_settings]`

What every research run is held to where the owner changed nothing through `PUT /research-settings`
(`docs/api.md`, 「research settings」); a change is kept in the store and stands over these.

| Key | Default | Meaning |
|---|---|---|
| `branch_role` | `voyager` | The role a branch's session is started as, one agency's `GET /roles` lists |
| `strategy` | `direct-then-browser` | How the web tools read a page: `direct-then-browser`, `browser-first` or `direct-only` |
| `host_interval_ms` | none | The gap between two direct requests to one host; the web tools' own where none is named |
| `engine_interval_ms` | none | The gap between two requests to one search engine; the web tools' own where none is named |
| `verify_provider` | `claude-code` | The provider a document's review goes out on; empty for the run's own seat |
| `verify_model` | `claude-sonnet-5-5` | The model a document's review goes out on |
| `keys` | below | Each research key's table: `branches`, and `pages` and `branch_pages` where a ceiling holds |

| Key | `branches` | `pages` | `branch_pages` |
|---|---|---|---|
| `search` | 3 | 20 | 6 |
| `references` | 0 | 30 | none |

A file naming `keys` names every key it keeps; the two above are the research keys, and a key a file leaves
out keeps the default here.

## The tool host: `[tool_host]`

Where the tool host's control socket answers (`docs/api.md`, 「Calls this unit makes」).

| Key | Default | Meaning |
|---|---|---|
| `socket` | empty | The control socket's path; empty for `bmo/mcp-host.sock` under the runtime folder `XDG_RUNTIME_DIR` names, else `/run/user/<uid>` |
| `issuer_token` | `tool-host/issuer-token` | The file under the data root whose text is the host's issuer token |

## The narration: `[voice]`

How a document's narration is spoken, a deep dive's page's and a room's research's alike (`docs/api.md`,
「The page」; `docs/runner.md`, 「The narration's sound」).

| Key | Default | Meaning |
|---|---|---|
| `name` | empty | The voice the narration is spoken in; empty for the first voice the voice unit serves now. A name the voice unit refuses as retired or unknown is replaced by that voice, the run's log naming both |

## Peers

Every peer's address and token are read from the files that peer already keeps under the data root's
`env/`, at each call, by the file names below; nothing of them is copied into this file.

| Key | Default | Meaning |
|---|---|---|
| `[agency] env` | `agency.env` | Holds `AGENCY_CONTROL_PORT`, agency's loopback port (3220 where it names none), and `AGENCY_CONTROL_TOKEN`, its token |
| `[agency] away_first_ms` | 250 | The first wait before a call agency did not answer is asked again (`docs/runner.md`, 「Agency away」); a pace, never a bound |
| `[agency] away_most_ms` | 10000 | The longest wait between two asks of such a call; each wait is twice the one before up to it, for as long as agency stays away |
| `[receiver] env` | `receiver.env` | Holds `RECEIVER_ADDRESS`, the receiver's address, and `RECEIVER_TOKEN`, its token |
| `[artifact] address` | `http://127.0.0.1:3230` | The artifact service's address |
| `[artifact] token` | `artifact.token` | The file whose text is the artifact service's token |
| `[voice] settings` | `voice.toml` | The voice unit's own settings file, whose `address` is where it answers and whose `token_file` names the file under `env/` holding its token |
| `[gate] settings` | `gate.toml` | The gate's own settings file, whose `address` is where it answers and whose `token_file` names the file under `env/` holding its token; its translator puts a text a model is handed into English (`docs/api.md`, 「Calls this unit makes」) |
| `[accounts] settings` | `web.toml` | The account service's own settings file, whose `[server] listen` is where it answers and whose `[server] token` is its token; it keeps the relation tuples every route's reach is judged by (`docs/design.md`, 「Who reaches what」) |
| `[calendar] settings` | `calendar.toml` | The calendar unit's own settings file, whose `[server] listen` is where it answers and whose `[server] token` is its token |
| `[job] settings` | `bmo-job.toml` | The job service's own settings file, whose `[server] listen` is where it answers (on the loopback where it listens on every address) and whose `[server] token_file` names the file holding its token, under `env/` where the name is not absolute |
| `[job] queue` | `todo` | The job queue a stuck item's repair is filed in (`docs/api.md`, 「The repair」) |
| `[job] assignee` | `bmo-research` | The worker a repair is filed for: the research unit's own worker, since the cause lies in what the research asked or wrote |
| `[job] labels` | `["lane=repair"]` | The labels a repair carries, each `key=value`; the deployment's job service names the lane unattended, so the repair opens without an approval |

An env file is read as `KEY=value` lines, as the unit that keeps it writes it.

## The stack: `[stack]`

Where the platform's deploy records stand, read into the stack inventory beside the registered rows
(`docs/api.md`, 「stack」). A record names a unit's component, its release version where the record names one
and its commit otherwise, and when it went live; the oldest recorded component is the age floor every
advisory is judged against, at the scan and again before its research (「The questions」). A folder that does not read, and a record that does not read or names no
version, commit or time, fail the inventory, naming the file.

| Key | Default | Meaning |
|---|---|---|
| `roots` | empty | The folders holding the deploy records, each a deploy root with its `deployed.json` or a folder whose `bmo-*` children are deploy roots. Empty reads the folders beside the data root's own: a data root at `<share>/bmo/data` reads `<share>/bmo-*/deployed.json` |

## Example

```toml
listen = "127.0.0.1:3238"

[road]
provider = "registered"
model = "flash-next"

[engine]
address = "http://127.0.0.1:7440"

[[engine.models]]
registration = "flash-next"
service = "local-llm"

[[engine.models]]
registration = "flash-next-coder"
service = "local-llm-coder"
```
