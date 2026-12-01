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
- **It talks to other units only through their documented APIs** (`docs/api.md`, 「Calls this unit makes」):
  agency, the artifact service, the receiver, the voice unit and the arbiter's master, each at the address
  and with the token its own files under the data root's `env/` hold, or the settings name, and never copied.
- **No other unit's code is depended on.** Among other repositories nothing is a dependency of any crate
  here but the base library `bmo-app-transport`, which gives every call between units of one machine its
  road; `tests/dependencies.rs` fails on any other.
- **The daemon decides nothing a person should and files nothing an agent should.** It notifies; the work
  a report calls for is the chat agent's to file on the owner's word. It never spends a paid road unless a
  setting or a category names one.

## Rules

- **`docs/` is canonical.** `docs/design.md` is the design, `docs/api.md` the boundary, `docs/settings.md`
  every setting, `docs/store.md` the tables and `docs/sources.md` the source kinds. Read the document
  covering a change first; a change that would make it wrong repairs the document first, stating what is
  true now, and the code is then written to match. A change to the boundary changes `docs/api.md` and
  `docs/openapi.json` in the same commit; `bmo-research openapi` writes the latter, and a test fails where
  the committed document differs from what the code generates.
- **Documents state what is true now:** no change history, no quoted source, no file-and-line pins, and
  no caller's name in a document of the boundary.
- **English only** in code, comments, strings, tests and documents, and in commit messages. Korean stands
  under `prompts/` alone: the section names a Korean question's document is written under, the words of a report line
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
- `tools/research`: the tool the tool host places, one executable answering every entry of the namespace.
- `prompts/`: the search instructions, the rule against destroying the system, the question
  templates and the words. The rulebooks are skills of the skills repository, placed under
  `prompts/skills/` of the release by its build and never committed (`docs/runner.md`, 「The line's instructions」).
- `docs/`, `deploy/`, `tests/`, and `testbed.toml` at the root.

## Checks

The testbed runs every Rust check itself, through its Cargo verb in the shared build directory, and
`testbed.toml` declares none of them as a step; `bmo check` runs them on a change.

- Static: `cargo check` on every crate a change marks.
- Review: `cargo fmt --check` (108 columns, two-space indentation, as `rustfmt.toml` sets) and
  `cargo clippy --all-targets` with every warning an error, wherever a change marks a crate.
- Tests: the suite runs every workspace member's tests, the root package's `tests/` among them.
