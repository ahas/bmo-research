# Working in bmo-research

This repository holds the platform's research unit: the research runner, which composes a search's
instructions, runs it on a slot and role sessions agency supplies, asks its rounds, opens its branches
and files its document (`docs/runner.md`); and the daemon that keeps a queue of things to research, finds new
ones on the sources the owner registers, has each one researched by that runner in its category's shape, and
tells the category's recipients, rooms and agents; it files no job and launches nothing. It holds the
`bmo-research` command, the tools the tool host places under the namespace `research`, and the documents that
state how all of it works.

## Principles

- **The unit runs on its own,** with no context from another repository.
- **It talks to other services only through their documented APIs** (`docs/api.md`, 「Calls this unit makes」):
  a unit of the core at the address its own files under the data root's `env/` hold, under this unit's key
  first and then that unit's token from the same place, never copied; anything else through the slot it fills
  (bmo-app-sdk's `docs/slots.md`), under this unit's key alone, a slot nothing fills taking its feature away.
- **No other unit's code is depended on.** Among other repositories nothing is a dependency of any crate
  here but the base libraries `bmo-app-transport`, which gives every call between units of one machine its
  road, `bmo-chain`, which declares the unit's relations, `bmo-app-attach`, which reads and follows the
  account service's owner records, `bmo-app-settings`, which drops the settings a release retires, and, for
  the tests alone, `bmo-app-testing`; the testbed's `dependencies` check fails on any other.
- **The daemon decides nothing a person should and files nothing an agent should.** It notifies; the work
  a report calls for is the chat agent's to file on the owner's word. It names no road of its own:
  a run goes out on its category's, else on what agency's settings give research.

## Rules

- **A document is optional.** Where one is written, it states concise structural facts and goals only, as
  "feature A works through B"; an existing one that says far more may be cut down to that.
- **English only** in code, comments, strings, tests and documents, and in commit messages. Korean stands
  in the console bundle's `client/i18n/ko.json` and under `prompts/`: the section names a Korean question's document is written under, the words of a report line
  and the words a filed document is read by. `tests/literals.rs` fails on Hangul anywhere else.
- **No personal data:** no name of the owner or of a host, no mail address, home path, token or private
  network address. A value that differs by installation is a setting; a path is written from `$HOME` or
  from a variable. The testbed's `personal-data` check and `tests/literals.rs` fail on one.
- **No hand-written parser for a general format.** TOML, JSON, feeds and env files are read by a maintained
  library.
- **Tests live in `tests/`.** The root package `research-checks` holds them; no test module sits in a
  source file. `tests/layout.rs` fails on a directory named after its parent and on another build tool's
  manifest at the root.
- **Versions** are the set's, read off the git tags when a build is made, and move only at a release the
  owner declares (bmo-chat's `docs/conventions.md`, 「Versions」); the manifests' version fields are
  placeholders that never move.

## Layout

- `crates/client`: the types of the boundary and the HTTP client, `bmo-research-client`.
- `crates/server`: the daemon and the `bmo-research` binary (`serve`, `health`, `openapi`, `migrate` and the
  `research` nouns).
- `client`: the console bundle the daemon serves: the research screen and the panel an owner's research presets are set in.
- `tools/research`: the tool the tool host places, one executable answering every entry of the namespace; `tools/search` is
  `bmo/search`, a second tool answered by the same executable.
- `prompts/`: the search instructions, the rule against destroying the system, the question
  templates and the words. The research rulebooks are skills held under `prompts/skills/`; the plain-writing one
  is the skills repository's, placed there by the release build and never committed (`docs/runner.md`, 「The
  line's instructions」).
- `docs/`, `deploy/`, `tests/`, and `testbed.toml` at the root.

## Checks

The testbed runs every Rust check itself, through its Cargo verb in the shared build directory, and
`testbed.toml` declares none of them as a step; `bmo check` runs them on a change.

- Static: `cargo check` on every crate a change marks.
- Review: `cargo fmt --check` (108 columns, two-space indentation, as `rustfmt.toml` sets) and
  `cargo clippy --all-targets` with every warning an error, wherever a change marks a crate.
- Tests: the suite runs every workspace member's tests, the root package's `tests/` among them.
