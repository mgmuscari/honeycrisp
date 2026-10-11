# The training log

Pythia can record every agent run, so that runs can be gathered into data
for fine-tuning a small model on this architecture.

## Turning it on

- **Launcher:** "Log runs for training", on by default, writing to
  `~/Honeycrisp/agent-runs`.
- **Command line:** `--agent-log DIR`, or `PYTHIA_LOG_DIR=DIR`. The flag
  wins. Without either, nothing is logged.

Logging never stops an agent. If the log can't be written, the run goes on
and the terminal says so once.

## What's in it

Each run is one file, `<YYYYMMDD-HHMMSS>-<pid>-<n>.jsonl`, with one JSON
object per line:

| `type` | When | Fields |
|---|---|---|
| `start` | the run begins | `model`, `target` (`palimpsest`, `applesoft` or `keyboard`), `goal`, `max_steps` |
| `call` | each model call | `step`, `call`, `messages`, `reasoning`, `image`, `schema` |
| `summary` | the history is compacted | `history` (what aged out), `summary` |
| `end` | the run ends | `state` (`Done`, `Failed` or `Interrupted`), `why`, `steps`, `calls` |

A `call`'s `messages` is ready to train on: the system prompt, the user turn
(goal, notebook, screen or REPL state, the user's own messages, history),
and the assistant's answer exactly as the model gave it, before any
cleaning. `reasoning` is the model's free-form thinking, when it gave some
apart from its answer. `image` is the PNG the model was shown, saved beside
the log as `<run>/call-NNN.png`, or null. A retry shares its step's `step`
number; `call` counts every call.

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
TRL's SFT trainer, Unsloth, MLX-LM). Drop the `and .state == "Done"` to keep
failed runs as well. For a vision model, add `image` to the selection.
