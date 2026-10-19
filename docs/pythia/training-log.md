# The training log

Pythia can record every agent run, so that runs can be gathered into data
for fine-tuning a small model on this architecture.

## Turning it on

- **Launcher:** "Log runs for training", on by default, writing to
  `~/Honeycrisp/agent-runs`.
- **Command line:** `--agent-log DIR`, or `PYTHIA_LOG_DIR=DIR`. The flag
  wins. Without either, nothing is logged.

- **Browser:** every run is logged in the tab; Pythia → Save Run Logs
  downloads them all as one JSONL file (`honeycrisp-runs-<time>.jsonl`). Run
  ids there read `<YYYYMMDD-HHMMSS>-web-<n>`. See `docs/pythia/web.md`.

Logging never stops an agent. If the log can't be written, the run goes on
and the terminal says so once.

## What's in it

Each run is one file, `<YYYYMMDD-HHMMSS>-<pid>-<n>.jsonl`, with one JSON
object per line:

| `type` | When | Fields |
|---|---|---|
| `start` | the run begins | `model`, `target` (`palimpsest`, `applesoft` or `keyboard`), `goal`, `max_steps` |
| `call` | each model call | `step`, `call`, `messages`, `observation`, `reasoning`, `schema` |
| `result` | the step's action has run | `step`, `outcome` |
| `summary` | the history is compacted | `history` (what aged out), `summary` |
| `handback` | a conversation's turn ends: the agent hands the machine to the user | `step`, `message` |
| `resume` | the user hands it back | `step`, `said` (their words; empty: go on) |
| `end` | the run ends | `state` (`Done`, `Failed` or `Interrupted`), `why`, `steps`, `calls` |

A `call`'s `messages` is exactly what the model was sent and gave back,
ready to train on:

- **system:** the system prompt.
- **user:** the goal, notebook, machine state, the user's own messages and
  the history. When the model was shown the screen, the content is the
  request's own two parts: the text, then the frame as a base64 PNG
  (`{"type": "image_url", "image_url": {"url": "data:image/png;base64,…"}}`).
- **assistant:** the answer exactly as the model gave it, before any cleaning.

`observation` is the machine state the target read into that user turn: in
Palimpsest, the driver's `STATE` (and `Paused:` when a pause is open); for the
keyboard, the screen text. `reasoning` is the model's free-form thinking,
when it gave some apart from its answer. A `result` follows each step's
action with what it did, as the next call's history says (an exec's output,
an error, a refusal). A retry shares its step's `step` number; `call` counts
every call. Everything is in the one file.

The API key is never in the log; a test checks that end to end
(`an_agent_run_writes_a_training_log_without_the_api_key`).

## Making a training file

The calls of every run that ended `Done`, one `{"messages": [...]}` per line:

```sh
cd ~/Honeycrisp/agent-runs
for f in *.jsonl; do
  jq -c -s 'if any(.[]; .type == "end" and .state == "Done")
            then .[] | select(.type == "call") | {messages} else empty end' "$f"
done > train.jsonl
```

That's the chat format most fine-tuning tools take (OpenAI's, Hugging Face
TRL's SFT trainer, Unsloth, MLX-LM), images included for a vision model.
Drop the `and .state == "Done"` to keep failed runs as well. For a text-only
model, flatten each user turn to its text:

```sh
jq -c '.messages |= map(if (.content | type) == "array" then .content = .content[0].text else . end)' train.jsonl > train-text.jsonl
```
