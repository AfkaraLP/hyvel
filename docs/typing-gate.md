# Typing quality gate

Whole sentences typed through the real session and whatever predictor is
behind it, scored on the text the field ends with, as Hex's Android gate
scores its keyboard (`android/benchmark/typing/quality-gate.py` in
anomalyco/hex, MIT). A fix to an earlier word made when a later one is typed
(`its fine` → `it's fine`) counts, because only the final text is read.

```sh
mise run typing:gate   # release; prints the table, writes target/typing-gate/
```

It writes `target/typing-gate/summary.tsv` (one `language metric value` line
each, diffed against the committed
[baseline](../crates/core/src/tests/data/typing_gate_baseline.tsv) when the
task ends) and `words.tsv` (every word typed wrong or ending wrong: sentence
id, intended, typed, what the field has). It fails when a threshold fails;
the summary is written first. The first 25 sentences of each language and
the critical cases run in the normal suite (`typing_gate::gate_subset`).

## What it does

Owner: `crates/core/src/tests/typing_gate.rs`. Each sentence is typed in a new
field of the default configuration (automatic language), with learning off
(adaptive touch and word learning) so every sentence meets the same model,
except in the learning scenario. The session's effects are applied to
a synthetic editor as the Android host applies them, and context reads are
answered from it. Hyvel has no automatic Shift: capitals are typed with Shift.

| Pass | Input | Measure |
|---|---|---|
| Noisy | each letter tapped off its key centre, normal spread 0.3 key width in each direction; a tap that would land on another kind of key is pulled toward its centre. Written slips: two neighbouring letters swapped (3% of words), one letter left out (3%, never the first), an English apostrophe left out (half the words that have one). å ä ö é and ' come from their hold menus | **Error reduction**: of the words whose taps typed something else, the share that end right. **Final word accuracy**: all words that end right. Raw and final word error rates as Hex reports them |
| Clean | every sentence typed exactly on the key centres | **Correct words changed**: the share of words that end wrong |
| Accents (Swedish) | sentences with å ä ö é typed on the centres with a, a, o, e | **Accents restored**: of those words, the share that end right (reported, no threshold) |
| Critical | short inputs typed on the centres | the whole field as expected, a sentence's first letter compared without case |

Words are compared on Hex's minimum-edit word alignment, without case,
trailing punctuation or curly apostrophes. Thresholds are Hex's
(`thresholds.json`): error reduction at least 70%, correct words changed at
most 0.5%, every critical case.

Critical cases: Hex's English ones that apply here (`teh cat`, `a deep
well`), then written English (`its fine` → `it's fine`, `i dont know` → `I
don't know`, `im here`, `yes i can`, a possessive `its` kept, `waht`),
Swedish (`jag har`, `i` kept in `jag bor i en liten stad`, `jga`, `tack sa
mycket` → `så`, `det ar bra` → `är`, `ocksa` → `också`, `kan du komma hit`,
`men jag ser dig sen`) and mixed (`jag har ett meeting idag`, `sorry jag är
sen`, `its fine jag fixar det` → `it's fine …`, `kan du skicka the link`).

## Missed spaces

The passes above type every space. This one misses a fifth of the spaces
between words, in the shape of the missed spaces in the personal dataset
(builds 81–85): a quarter with no tap at all, the rest a tap on the
bottom-row letter over the space bar, 0.30–0.48 key heights below its
centre (a key's lower edge is 0.5; the dataset's median was 0.45). Letters
carry the noisy pass's noise, with no written slips. English is typed in
automatic mode as shipped and in English mode (`en_mode`). Of the runs
whose letters typed their words right, **split** is the share that end as
those words (by no tap and letter tap); **alone changed** is the share of
words typed right with a space on both sides that end wrong (a word split
or changed). The gate fails below 70% split or above 1% alone changed;
`gate_subset` holds its first 60 sentences of each language.

| | b174c41f port | hex 05f2229f | Split in its language |
|---|---:|---:|---:|
| English runs split (166) | 50.60% | 69.28% | 73.49% |
| no tap / letter tap | 45.95% / 51.94% | 45.95% / 75.97% | 62.16% / 76.74% |
| English mode runs split (166) | 64.46% | 75.30% | 75.30% |
| Swedish runs split (113) | 71.68% | 83.19% | 83.19% |
| Alone changed (en / sv / en mode) | 0.16 / 0.82 / 0.08% | same | same |

What stays as typed: runs that mix a missed space with no tap and one on a
letter (each piece must be a word), words with an apostrophe (never
read, as in hex), and a short word joined to a longer one that a name or
word spells (`a son` → `anson`).

## Learning scenario

A typist who lands consistently off each key (the left half's keys 0.22
key widths right of centre, the right half's left of it, all 0.15 low),
with the noisy pass's noise around that. Their last 100 sentences of each
language are typed on a keyboard that learns nothing (before), then on one
that first learned from their first 150 of each, interleaved, a field per
sentence (after). The clean pass is typed where they always land. Error
reduction must rise and correct words changed must not; the summary has
both and after how many training sentences adaptive touch was in use.

| | Before | After |
|---|---:|---:|
| English error reduction | 75.12% | 78.02% |
| English final word accuracy | 85.09% | 86.83% |
| English correct words changed | 0.14% | 0.14% |
| Swedish error reduction | 83.28% | 84.28% |
| Swedish final word accuracy | 90.17% | 90.74% |
| Swedish correct words changed | 0.76% | 0.76% |

In use after 16 training sentences (8 of each). Without the guard the same
run (with hex's 7-nat margin, then 74.64% / 83.28% before, 77.29% / 84.28%
after) reaches 80.68% / 88.63% with the same words changed: the guard holds
back about a third of what the centres would fix, the price of never making
a correction the drawn keys wouldn't.

## Sentences

`crates/core/src/tests/data/typing_gate_{en,sv}.tsv`: 400 each from
[Tatoeba](https://tatoeba.org)'s detailed per-language exports fetched
2026-12-10 (SHA-256 in each file's header), CC BY 2.0 FR, every row with its
sentence id and contributor. No shipped model was built from them: English
takes only sentences added after the export that trains `main_en`'s word
pairs (id above 14061020); no Tatoeba sentence trains a Swedish model, and
`sv.hextm` skips Familjeliv sentences that read like one of them
([typing models](typing-models.md)). Rules:
a listed contributor, trailing `. ! ?` dropped and commas read as spaces,
otherwise letters only (English a–z and `'`, Swedish a–z, å ä ö é), 3–14
words, the first of each lower-case duplicate, sorted by id, shuffled with
Python `random.Random(20261210)`, first 400. Rerunning that on a later export
can pick other sentences: the committed files are the set.

## Baseline: the typing core

The committed baseline is the typing core's (`mise run typing:gate`, about
15 s for the test in release, deterministic). The
LatinIME engine with Hyvel's tap rule (an earlier build) and the first typing
core (build 76) for comparison:

| | LatinIME | Build 76 | Now |
|---|---:|---:|---:|
| English error reduction (≥ 70%) | 70.21% | 75.89% | 79.76% |
| English final word accuracy | 88.01% | 90.26% | 92.40% |
| English correct words changed (≤ 0.5%) | 0.07% | 0.26% | 0.18% (5) |
| Swedish error reduction (≥ 70%) | 56.73% | 60.54% | 82.84% |
| Swedish final word accuracy | 82.47% | 84.04% | 93.44% |
| Swedish correct words changed (≤ 0.5%) | 0.22% | 0.36% | 0.45% (10) |
| Swedish accents restored (of 546) | 64.65% | 83.52% | 87.18% |
| Critical cases | 14/20 | 16/20 | 20/20 |

What moved Swedish: English words dropped from `sv.hextm`
([typing models](typing-models.md)), å restored like ä and ö, and a word
with a letter from the hold menu read like any other
([auto-correct](autocorrect.md)). Swedish words changed when typed right
are mostly rare or names (`ziri` → `siri`, `bålet` → `hålet`) and `öra`,
which the model lacks.

## Gating a change

`keyboard()` in the owner builds the keyboard under test: `E`, whose worker
reads each word with the typing core on the shipped models
(`Predictor::suggest`). Change the predictor or its models, run `mise run
typing:gate`, and read the diff against the baseline. When it is no worse,
raise `gate_subset`'s floors to just under its numbers and commit its
`summary.tsv` as the new baseline.

## Limits

- Synthetic taps and slips, not real fingers; the spread is assumed.
- Learning is off outside the learning scenario, whose typist is
  synthetic too: one habit, held the whole time.
- Words are compared without case: a capital added or dropped is not
  counted, except in the critical cases.
