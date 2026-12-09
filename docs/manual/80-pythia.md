# Pythia

The AI card: setting it up, running an agent, talking to it, stopping it, and what it sends where.

---

## Contents {#contents}

Pythia is an AI card for slot 4. You give it a goal, and an agent, run by a language model you choose, operates the machine toward it.

### Setting up
- [What Pythia is](#what-it-is)
- [On the web: endpoint and model](#web-setup)
- [On the web: your key](#web-key)
- [Local models](#local-models)
- [Parameters](#parameters)
- [On the desktop](#desktop-setup) · [Desktop options](#desktop-options)

### Running an agent
- [Running an agent](#run) · [The Pythia window](#window)
- [Talking to it](#talking) · [Take Over](#take-over)
- [KILL](#kill) · [End](#end)
- [On Palimpsest](#palimpsest) · [What it can do there](#palimpsest-actions)
- [Driving a program](#driving) · [What it can drive](#driving-limits)
- [On Applesoft](#applesoft)
- [When its code fails](#errors)
- [The debugger and breakpoint()](#debugger)

### Records and costs
- [Run logs](#run-logs)
- [Privacy](#privacy) · [Cost](#cost)

---

## What Pythia is {#what-it-is}

Pythia is a card in slot 4 with an agent behind it. The agent looks at the machine, asks a model what to do next, does it, and looks again, until the goal is met or it runs out of steps.

**You bring the model.** Pythia calls any OpenAI-compatible endpoint: a service such as OpenRouter, or a model running on your own computer. You supply the address, the model's name and your key. There is no server of Honeycrisp's in between.

It works on two machines:
- **Palimpsest**, the built-in ROM. The agent runs Python in [Threadsnake](40-threadsnake), with full control of the machine.
- **Applesoft BASIC**, on Apple's ROM 01 from your own file. The agent types at the keyboard.

Next: [On the web: endpoint and model](#web-setup)

---

## On the web: endpoint and model {#web-setup}

Choose **Pythia › Pythia Settings…**, or double-click the Pythia icon.

**Endpoint:**
- **OpenRouter** fills in its address and a default model. Make a key at openrouter.ai.
- **Custom URL…** takes any OpenAI-compatible API's base address, such as `http://localhost:8080/v1`. You can paste it with or without `/chat/completions`.

The address must be HTTPS, or plain HTTP to `localhost` or `127.0.0.1`. Other plain-HTTP addresses, and `[::1]`, are refused.

**Model:** the model's name, as that endpoint spells it.

Press **Save**. The settings are kept in this browser; the key is kept separately (next card).

Next: [On the web: your key](#web-key)

---

## On the web: your key {#web-key}

Paste your key into **API key**. A local server may need none.

- The key is held in the page's memory for this tab. Closing the tab forgets it.
- **Remember on this device** stores it in this browser's local storage, **unencrypted**, under its own entry. **Forget Key**, or unchecking the box, deletes it.
- It goes only to the endpoint it was entered for. Change the endpoint to another address and the key is forgotten; enter one again.
- It never enters the emulator. It can't appear in the agent's log, the run logs or an error message.

Requests carry no cookies and no referrer, and refuse redirects.

Next: [Local models](#local-models)

---

## Local models {#local-models}

A model server on your own computer must allow the page to call it (CORS):

- **llama.cpp**: `llama-server` allows it already.
- **Ollama**: start it with the page's origin allowed, for example `OLLAMA_ORIGINS=http://localhost:8000 ollama serve`, and use `http://localhost:11434/v1`.
- **LM Studio**: turn on *Enable CORS* in its server settings, and use `http://localhost:1234/v1`.

This works from a page **served on your computer** (for example `python3 -m http.server -d dist/web`). llama.cpp is tested that way; Ollama and LM Studio aren't yet.

From the public page, the browser may ask your permission to reach your computer, or refuse. That hasn't been checked; use OpenRouter there, or serve the page locally.

When a call gets no answer at all, the window says so. The browser doesn't say whether it was CORS or nothing listening.

Next: [Parameters](#parameters)

---

## Parameters {#parameters}

The right half of Pythia Settings:

**Parameters.** Temperature, Top P, Max tokens per call and Seed each have a switch. Off means the provider's default, and the value isn't sent. Max tokens starts on, at 16000.

**Agent:**
- **Reasoning:** the model's default, or low, medium or high effort, for models that take it.
- **Step limit:** how many steps a turn may take (80 to start).
- **Context size:** how many tokens the agent may show the model each turn (32000 to start). Set it to the model's window less Max tokens.
- **Your name in its history:** what the agent calls you when you type to it or take over. It's `User` if you leave it blank.

Next: [On the desktop](#desktop-setup)

---

## On the desktop {#desktop-setup}

In the launcher, check **Pythia agent** on the **Agent** row. Then:

- **Model server:** *LM Studio (local)* or *OpenRouter* fills in the endpoint and a model. Or type them into **Endpoint** and **Model**.
- **API key:** the **name** of a variable in `~/.tokens`, such as `OPENROUTER_TOKEN`, not the key itself. The key is read from that file at launch and never saved in the launcher's settings. The launcher says whether it found it.
- **Goal:** what you want done.
- **Types into:** *Threadsnake on Palimpsest*, *Applesoft (ROM 01)* or *Keyboard (any program)*.

Palimpsest needs the ROM left unchosen; Applesoft needs your ROM 01 file chosen.

Reasoning, the parameters, the step limit and the context size are there too, as on the web. Launch the machine, and the agent starts when it's up.

Next: [Desktop options](#desktop-options)

---

## Desktop options {#desktop-options}

The launcher's Agent row has a few switches the web doesn't:

- **Keyboard (any program):** boots your disk as usual, and the agent types on the real keyboard, so it can answer any program's prompts.
- **Debugger** (Palimpsest only): an error your own program doesn't catch pauses, for Pythia to look at. See [the debugger](#debugger).
- **DMA:** lets the agent read and write memory directly, never the I/O page `$C000`-`$CFFF`.
- **May revise its own goal:** it can sharpen the goal or aim at a nearer target. Yours stays in view, and it's done only when yours is.
- **Notes:** a text file of hints for the program it's operating (keys, menus).
- **Log runs for training:** on to start, into `~/Honeycrisp/agent-runs`. See [Run logs](#run-logs).

Next: [Running an agent](#run)

---

## Running an agent {#run}

On the web, choose **Pythia › Run Agent…**. If Pythia isn't set up yet, Settings opens first.

1. Choose the **target**: *Palimpsest's Threadsnake* (built in), or *Applesoft BASIC*, which needs Apple's ROM 01 chosen first (File › Choose ROM…).
2. Type a **goal**, such as *print the first ten squares*.
3. Press **Run**.

The dialog names the model and the endpoint: each step is a call there, which you pay for.

The card goes in at power on. If the machine is running without it, Run offers to restart it. Restarting loses what was in memory.

Only one agent runs at a time.

Next: [The Pythia window](#window)

---

## The Pythia window {#window}

The **Pythia** window opens when a run starts; **Pythia › Show Agent Log** opens it any time.

- **The status line** says whether the agent is running, whose turn it is, and how many runs are logged.
- **The log** shows what the agent thinks and each thing it does, with the results.
- **Say** sends the agent a message.
- **KILL**, **Take Over** and **End** stop it in different ways.
- **Run Agent…** and **Save Run Logs** are here too.

On the desktop, the same log runs in a panel beside the screen, with **[ KILL ]**, **[ TAKE OVER ]** and **[ END ]** in it.

| Key | Web | Desktop |
|---|---|---|
| F5 | KILL | KILL |
| F4 | Take Over / Resume | Take Over / Resume |
| F3 | End | End |
| F6 | | type to the agent |

On the web, the keys work while the machine's screen has focus. Elsewhere, F5 is the browser's reload.

Next: [Talking to it](#talking)

---

## Talking to it {#talking}

A session is a conversation.

**While it works,** type into **Say** and press Return (desktop: F6, or click the panel). It reads your words at its next look, as "*your name* says: …". It doesn't stop what it's doing.

**When it's done,** it hands the machine back: its message is on the screen, and the status line says it's **your turn**. Try what it made. Then:
- type a reply and press Return: it goes on, with your words and its whole history (desktop: F6);
- press **Resume** to let it go on without words (desktop: F4);
- press **End** when you're finished (F3).

The step limit counts per turn, up to ten turns' worth for the session.

Next: [Take Over](#take-over)

---

## Take Over {#take-over}

**Take Over** (F4) holds the agent so you can use the machine.

- The action it's doing finishes. Then it stops, proposes nothing more, and makes no model calls.
- The keyboard and mouse are yours.
- Nothing is reset: on Palimpsest, its variables and yours stay.

The button becomes **Resume** (F4 again). The agent is told you took over, looks at the machine afresh, and carries on. That look costs no step.

Messages you type while holding it reach it when it resumes.

A program it's [driving](#driving) keeps running while you hold it, and the keyboard is yours to use with it. If it ends meanwhile, the agent is told when it resumes.

Taking over isn't KILL. KILL still works while you hold it.

Next: [KILL](#kill)

---

## KILL {#kill}

**KILL** (F5, or the red button) stops the agent **at once**. Nothing more is proposed, calls in flight are dropped, and the keyboard and mouse are yours.

On **Palimpsest**, KILL also **resets the machine**. The agent's code had full control and could ignore any gentler stop, so this is the one that can't be ignored. Every variable is lost, yours included, and Threadsnake starts fresh.

To stop the agent's running code without a reset, press **Ctrl-C** instead: its code stops and the session ends at `>>>`. No `except` in its code catches it. Your variables and everything the agent defined stay.

After a KILL the card stays dead:
- on the desktop, until you press Reset (F12);
- on the web, until the next Run, which resets the machine to revive it.

Next: [End](#end)

---

## End {#end}

**End** (F3, or **Pythia › End Session**) finishes the session normally. Nothing is reset, and on Palimpsest everything the agent defined stays for you to use.

The session's answer is the agent's last hand-back message.

| To | Use | Resets? |
|---|---|---|
| use the machine for a while | Take Over (F4) | no |
| stop its code and the session, keep the variables | Ctrl-C | no |
| finish | End (F3) | no |
| stop it now, no questions | KILL (F5) | Palimpsest: yes |

Next: [On Palimpsest](#palimpsest)

---

## On Palimpsest {#palimpsest}

On Palimpsest the agent has **full control**: it runs Python code directly, with no check on each action. KILL and the audit log are its limits.

Each step it can see:
- **the state of the session**: the globals' names, types and short reprs, and the last output;
- **the screen**, as text, and as a picture when the model can see images;
- what each drive holds.

It works in the same globals as you. A function it defines is there for you to call at `>>>`, and yours are there for it.

An `exec` or `eval` has 30 seconds, then `TimeoutError`, and it has no keyboard: `input()` there raises `EOFError`. It can't call `run()` or `monitor()`. To use a program the way you would, it starts it with **run** and [drives it](#driving).

It knows Threadsnake's differences from CPython: a reference to them is part of its instructions.

Next: [What it can do there](#palimpsest-actions)

---

## What it can do there {#palimpsest-actions}

Each step is one of these:

| | |
|---|---|
| exec, eval | run statements; evaluate an expression and see its repr |
| run | start a program and watch it; it keeps running ([Driving a program](#driving)) |
| type, key, stop | send a running program keys; stop it |
| look, state | see the screen; read the session's state |
| read, write, edit | read a file's lines; write or change a file on disk |
| save | write its own definitions to disk as `NAME.py` |
| source | keep a definition's source in view |
| catch | pause on raises of some exception classes |
| wait | wait for the machine to settle |
| note, patch | keep notes for itself, in a notebook it sees each step |
| revise | restate the goal, when you allow it (desktop) |
| done | hand the machine back, with a message |

At a pause (next cards) it can also read every frame, run code in one, and decide how the program goes on.

Next: [Driving a program](#driving)

---

## Driving a program {#driving}

The agent can use a running program across its turns: answer its prompts, press its keys and watch what it does.

**run** starts the program and watches it for some seconds, 5 unless it says otherwise, at most 20. If the program hasn't ended by then, it keeps running. Each step after that the agent sees what the program is doing, and whether it's waiting in `input()`, with the text screen in place of the session's state. It can then:

| | |
|---|---|
| type | type text; a line ending in `\n` is a Return |
| key | press named keys: RETURN, ESC, TAB, DELETE, SPACE and the arrows |
| look | see the screen, as a picture too |
| wait | let it run for up to 30 seconds; a wait ends early if the program ends or pauses |
| stop | stop it, and see what it printed |

Each key is delivered as the program reads it, at most one a frame. The agent is told how many were read. If the program doesn't read a key for 2 seconds, the rest are dropped and the agent is told why.

While a program runs, the agent can't `exec`, `eval` or change files, because the code that would do it is waiting for the program. It's told so, and nothing is sent. **done** stops the program first, and so does running out of steps.

Next: [What it can drive](#driving-limits)

---

## What it can drive {#driving-limits}

**What can be driven.** The agent's keys reach `input()`, `iigs.key()` and `iigs.events()`. A program reading `peek(0xC000)` sees only the real keyboard, so the agent can't type into it. `http.getpass` reads the keyboard that way on purpose, so an agent can never type into it.

**Its 30 seconds don't apply** while the agent holds the program open. If the agent's session goes away, a cancelled one included, the program's clock starts and it gets a `TimeoutError` within 30 seconds. KILL stops it at once.

**You can type too.** Your keys and the agent's go to the same program. Ctrl-C on your keyboard stops the program and ends the session. The agent has no Ctrl-C.

Each of the agent's keys is in the audit log.

**A program it pauses.** A `breakpoint()`, or a raise it's catching, pauses the program as usual. **continue** and the other steers resume it, and it's still the agent's to answer. An `exec` at a pause ends the paused program; `exec_in` doesn't.

Next: [On Applesoft](#applesoft)

---

## On Applesoft {#applesoft}

On Apple's ROM 01, the agent works through the **keyboard**, as a person would:

- it **sees** the screen (and a picture of it, when the model takes images), and reads the Applesoft program and whether it's running;
- it **types** keys, which the card's driver checks against what each one may do.

Each action goes through the card, one at a time, and is recorded in the card's audit log.

On the desktop, *Keyboard (any program)* works the same way for any software you boot, and the agent can move and click the mouse. With **DMA** on, it can also read and write memory, never the I/O page.

Next: [When its code fails](#errors)

---

## When its code fails {#errors}

On Palimpsest, an error the agent's own code doesn't catch **pauses** instead of unwinding. Every frame is kept.

The agent then sees each frame, innermost first: the function, the line, and each local's name, type and value. It can run code inside any frame, then choose:

- **unwind:** let the error go on as if there had been no pause;
- **return** a value from a frame;
- **raise** a different exception from a frame;
- **retry** a frame from its start, with its locals as they are now.

With **catch**, it can also pause on an exception class at the moment it's raised, even when a handler would catch it.

Ctrl-C, yours, always unwinds a pause.

Next: [The debugger and breakpoint()](#debugger)

---

## The debugger and breakpoint() {#debugger}

On the desktop, with Palimpsest and **Debugger** checked, an error **your** program at `>>>` doesn't catch pauses too. The screen says where:

```text
Paused: ZeroDivisionError: integer division or modulo by zero in f, line ... (F6: Pythia, Ctrl-C: let it go)
```

No model is called until you press **F6**. Then Pythia looks and explains. Ask it to fix things, and it may. **Ctrl-C** lets the error go on as usual.

`breakpoint()` pauses the same way, in your program with the debugger on, or in the agent's code; the agent's **continue** resumes it. A program it's [driving](#driving) stays driven after the resume. Anywhere else it does nothing:

```python
def g():
    n = 7
    breakpoint()
    print('after', n)

g()
```

Without the debugger, that prints `after 7`. The web has no debugger yet.

Next: [Run logs](#run-logs)

---

## Run logs {#run-logs}

Every run can be recorded, one JSON object per line (JSONL):

- **Web:** every run in the tab is kept, even through Power Off. **Pythia › Save Run Logs** downloads them all as one file, `honeycrisp-runs-<time>.jsonl`. They're lost when you close the tab; the page asks before you leave with unsaved runs.
- **Desktop:** **Log runs for training** writes one file per run into `~/Honeycrisp/agent-runs`. From the command line, `--agent-log DIR`.

Each run has a `start` line, a `call` line for every model call (exactly what the model was sent, screen pictures included, and what it answered), a `result` for each step, `handback` and `resume` for your turns, and an `end`.

The calls are in the chat format fine-tuning tools take. The key is never in the log.

Next: [Privacy](#privacy)

---

## Privacy {#privacy}

What leaves your machine, and where it goes:

- **To your endpoint only:** each step's prompt. That holds the goal, the screen (as text, and as a picture for models that take images), the session's globals and their reprs, the agent's history, and what you say to it.
- **Nowhere else.** Honeycrisp makes the calls itself, from your computer (on the web, from the page); there is no Honeycrisp server. Run logs stay on your computer until you save or move them.

So anything on the screen or in a global goes to the model. Don't type passwords at `>>>` with an agent attached; see [Networking](70-network#credentials).

The agent's code has full control on Palimpsest: it can read anything in memory, and, with the modem on, reach the network.

Next: [Cost](#cost)

---

## Cost {#cost}

**Each step is a model call, and you pay your provider for it.** A step's prompt can be thousands of tokens, and a picture of the screen adds more.

To spend less:
- set a lower **Step limit**: a turn stops there;
- set a smaller **Context size**: each prompt is cut to fit;
- set **Max tokens per call** to cap each answer;
- use a local model, which costs nothing per call;
- press **KILL** or **End** when it's going nowhere.

Take Over and a held agent make no calls. A pause from the debugger makes none until you press F6.

Back to [Contents](#contents)
