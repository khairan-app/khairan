# Local AI for summaries and note rewrites: pipeline and evaluation

Issue #507, #1084. The local AI (`local` agent, helper `khairan-llm`, llama.cpp) writes meeting
summaries, translates summaries and transcripts, and rewrites notes on request (D-007, D-016, D-024,
D-026, `docs/decisions.md`), nothing else. A translation (#1028) uses the same `rewrite` mode: a long
summary is cut on its headings into parts of 6,000 bytes at most (`translate.rs`), each translated
on its own; a section that does not fit is refused, never cut in the middle. A transcript is sent
by whole sentences, numbered, 6,000 bytes at most a request (`translate_transcript.rs`, fewer for a
model with a small window), and waits between two requests while a meeting is being listened to. The
quality of the local AI's translations **has not been measured**, nor how long a transcript takes. For
note rewrites, `khairan-llm` runs in plain-text `rewrite` mode (no summary JSON grammar) with an
output token cap scaled to the input length (`1.5 * input_tokens + 64`, bounded by `max_tokens`),
and handles confidential notes as well as public notes when the `quick` tier uses `local`. The
models and chips that are not measured yet are said where the measurements are. This page describes how a
summary is written and how the models of the catalogue
(`agent/local-models.json`) are measured. The score of a tested model is published in the
catalogue (`quality`) and shown in Settings → AI agent → Local AI.

## How a summary is written (`crates/khairan-core/src/local_summary.rs`)

1. **Same inputs as the cloud agents**: the request built by `prompts::report` (project base
   context and language, meeting context, attached documents within the size limits, invited
   participants, speaker names, summary template, interface or project language, what earlier
   meetings of the project left open), with the instructions (`agent/INSTRUCTIONS.md`) as the
   system prompt. Added for the local model: the user's vocabulary (`audio.vocabulary`, spelling
   of names) and a few fidelity rules (no invented owner, date or decision; owner only when named;
   due date copied into the structured block; no code fence around the Markdown).
2. **Long meetings, map-reduce**: when the request does not fit in the model's context window
   (32k tokens, about 3 characters per token assumed, 7k kept for the answer), or the helper
   reports an overflow, the transcript is cut into parts of about 30,000 characters on line
   boundaries. Each part becomes timestamped notes (points, decisions, actions with owner and due
   date, questions) in JSON constrained to a schema; the summary is then written from those notes,
   which keep the `mm:ss` of each item so it stays traceable to the transcript.
3. **Constrained output**: the final ```` ```json ```` block is generated under a grammar built
   from `report::summary_schema()` (the `ReportJson` that `report.rs` parses), so it always
   parses. A Markdown wrapped in a code fence is unwrapped; an answer that is unusable (empty,
   no block, one line repeated) is asked again once with a reminder.
4. **Self-check**: every decision and action of the block is sent back to the model with the
   transcript lines that share its words (4 at most per item), in a short JSON pass: `keep`,
   `owner_ok`, `due_ok`. Rejected items are removed, owners and due dates that the excerpts do not
   support are cleared, and an owner who is neither the user, an invited participant, nor named in
   the transcript is cleared whatever the model says. When something changed, the « Décisions »
   and « Actions » sections of the Markdown are rewritten from the verified block.
   A check that confirms nothing about an item (its answer unreadable, or silent about the item)
   fails closed: the item stays, but its owner and due date only when its own transcript lines
   say them. Part notes that do not parse (a JSON cut by the token limit) are asked again once as
   two halves; still unreadable, the summary fails rather than leaving part of the meeting out.
5. **Scheduling**: one summary at a time (reserved before it starts); a summary waits until no
   meeting is being listened to, and is put back in the queue when listening starts between two
   of its steps; it runs at a lower priority (`nice -n 10`, all cores but one). At most 8 parts
   and 6 hours per summary.

## Evaluation

`crates/khairan-cli/tests/local_eval.rs` (ignored test, it needs the helper and a model):

```bash
make llm
KHAIRAN_LLM=$PWD/target/release/khairan-llm-runner KHAIRAN_EVAL_MODEL=ministral-3-8b \
  KHAIRAN_EVAL_MODELS=<folder holding the .gguf files> \
  cargo test -p khairan-cli --test local_eval -- --ignored --nocapture
```

The 45-minute synthetic daily (`fixtures/daily-45min.jsonl`, made-up meeting: 488 sentences,
asides, an echo, a voice search and a voice note) is replayed through the whole pipeline with
the local AI as the main engine; the saved summary, decisions and actions are compared with
`fixtures/daily-45min-reference.json` (keywords, accents and case ignored):

| Metric | Weight | Definition |
|---|---|---|
| Sections | 15 | template headings present (« En bref », « Décisions », « Actions », « Questions ouvertes ») |
| Decision recall | 20 | reference decisions found among the saved decisions |
| Action recall | 30 | reference actions found among the saved actions |
| Owner accuracy | 15 | found actions with the right owner (« Moi » = the user) |
| Due accuracy | 10 | found actions with the right due date (none when none was said) |
| Action precision | 10 | saved actions that are reference actions |

**Threshold**: it applies to the models that have been tested. A tested model passes with a score
of **70/100 or more** and all of these gates: no forbidden fact (the asides: « entretien annuel »,
« Julie », « réserver la salle »), no invented owner (an owner who is not in the meeting), a
structured block saved, and the summary in the right language (`KHAIRAN_EVAL_LANG`, `fr` by default, or
`en`; a sentence of the meeting quoted in its own language does not count). A model that fails is
never recommended, and Settings and the CLI offer it only where it is already downloaded, with its
score: whoever has it can go on using it, or delete it. Models not tested yet are offered too: their
`quality` is empty and Settings says that Khairan has not tested them.

## Results

Measured on 26 December 2026, all with the same pipeline, on GitHub's Linux runners (x86-64, 4 CPU cores,
16 GB, no GPU), one model at a time on its runner. The catalogue's `quality` publishes the French
score: the middle one of the runs.

| Model (Q4_K_M) | French | Gates | English | Gates | Time (French) |
|---|---|---|---|---|---|
| **Qwen3 8B** | **96.7**, 96.7, 96.7 | passed | 93.8 | passed | 26 to 38 min |
| Ministral 3 8B | 86.0, 81.0, 79.3 | passed | 88.3 | passed | 56 to 66 min |
| Ministral 3 3B | 77.5 | passed | 86.0 | **failed**: written partly in French | 18 min |
| Qwen3 4B | 45.0 | **failed** | 63.3 | **failed** | 28 min |

Not tested: Ministral 3 14B and Qwen3 14B. They need 18 and 20 GB of memory, more than these runners have.

What the scores are made of, in French:

| Model | Decisions found | Actions found | Right owner | Right due date | Saved actions that are real |
|---|---|---|---|---|---|
| Qwen3 8B (3 runs) | 1 | 1 | 1 | 0.67 | 1 |
| Ministral 3 8B (3 runs) | 1 | 1 | 0.67 to 1 | 0 | 0.43 to 0.6 |
| Ministral 3 3B | 1 | 0.67 | 0.5 | 1 | 0.5 |
| Qwen3 4B | 0 | 0.33 | 1 | 0 | 0.5 |

- No model wrote a fact of an aside nor invented an owner. Ministral 3 8B finds every action, then adds
  two to four that nobody took. Qwen3 4B misses the decision and two actions out of three.
- The three runs of an 8B model only differ by the random seed of the generation (the usual one, 7 and
  2026). Qwen3 8B found the same items each time.
- Peak memory of the helper (RSS): about 11 GB for the 8B models, 5.4 to 6.9 GB for the 3B and the 4B.
  About half is the model file, which the system can take back; llama.cpp also keeps a copy of the
  weights arranged for the CPU. On a Mac's GPU it is far less (below).
- **One made-up meeting**, clean text, 45 minutes. It ranks the models; it does not say how a summary of
  a real meeting will be, nor how good a translation or a rewritten note is.
- The time depends on the runner, whose processor changes from one run to the next.
- In an English summary, the user is still called « Moi » in the text.

These scores replace the ones published before: Ministral 3 3B had 79.2 on 11 December 2026 with the
instructions of that day (Apple M4 Max), and 92.5 with an earlier revision of the pipeline.

### Apple Silicon (Metal), issue #1007

Measured on 11 December 2026, with the instructions of that day. Apple M4 Max (14 CPU cores, 36 GB), macOS 26, helper built by `make llm` (Metal, every layer on
the GPU), Ministral 3 3B (Q4_K_M) downloaded from Settings' catalogue (SHA-256 checked):

| Measure | Result |
|---|---|
| Whole pipeline, 45-min daily (`local_eval`) | **0.8 min**, score 79.2 / 100 (sections 1, decisions 1, actions 0.67, owners 0.5, due dates 1, precision 0.67), gates passed |
| One generation: 11,116 tokens read, 1,122 written | 26.6 s: about 1,140 tokens/s read, 69 tokens/s written |
| Peak memory of the helper (`footprint`) | about 1.7 GB for one generation, 1.9 GB during the pipeline |
| CPU used by the helper | 2.8 s of CPU for 26.6 s: the GPU does the work, the app keeps its cores |
| Helper of the installed app (hardened runtime, `Khairan.entitlements`) | same run, Metal used: no extra entitlement needed |

`khairan doctor` estimates about 2 minutes for this model: its rates are those of an M1-class GPU
(`local_model::estimate_minutes`), so on a recent chip with many GPU cores the real time is
shorter. The other models, and base M1 / M2 chips, are not measured yet.

## Default and recommended model

Settings recommends one model for the computer, first in the list, and the first launch without an
agent offers the same one (`local_model::recommended`). Among the models the computer can run
(memory, and AVX2 on x86-64), those that failed left out:

1. the best score of those tested and passed;
2. then the catalogue's default;
3. then the best one (size class, then the default's family, then the catalogue's order).

**Today it is Qwen3 8B from 12 GB of memory, and Ministral 3 3B under that.** When no tested model can
run (a replaced catalogue, for example), it is the default, else the best model that fits; when none can
run, none is recommended.

The default of the catalogue stays Ministral 3 8B, set when the catalogue was created (#520), before the
evaluation existed. It only serves who already has it: with no model chosen in the settings, the local
AI uses the default if it is downloaded (nothing changes for them), else the recommended model.
