# bmo/search

Sends a research out; the run picks the mind-map preset its question calls for. The call answers at once with the
run's line, `Research run <id> on search is <state> on <provider> · <model>.`; the result comes back to the room
when the research ends.

- `query`: what to find out. Give `query` or `import`; with both, `query` is asked.
- `import`: a page address to bring in whole instead of a question.
- `demand`: `explicit` where the person insisted on the research, else `optional`.
- `period`, `region`, `shape`, `exclude`: the span, the region, the shape of the answer and the sources to leave
  out, each in plain words.
- `language`: `ko` or `en` for the document and its narration; default: the question's script, Korean where it
  holds Hangul and English otherwise.
- `chat`: the room the result goes to, by chat id; default: this turn's room.
- `mode`, `into`, `message`: accepted and ignored.

```
bmo use bmo/search --json '{"query": "Which GPUs support FP8 inference?", "shape": "a table", "language": "en"}'
bmo use bmo/search --json '{"import": "<url>", "language": "ko"}'
```

## Refusals

An answer with `isError: true` is a refusal; its text says why. Nothing was sent.

| Refusal | What to do |
|---|---|
| `nothing was asked` | Pass `query` or `import`. |
| `this call names no room for the result` | Pass `chat`, the room's id. |
| `this call was handed no call-back socket` / a refusal from `research/run` | The research could not be asked. Say the search could not start. |
