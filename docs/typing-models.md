# Typing models (HXTM)

`android/app/src/main/assets/typing/` holds word models in Hex's HXTM v3
format (anomalyco/hex, MIT): sorted lower-case spellings with a cost per
word and the informative word pairs, read in place from the file by Hex's
`TypingModel.kt` and its decoder. `SHA256SUMS` lists every file there.
The typing core (`crates/core/src/typing`) reads them in place: taps,
swipes, next words and the language guess.

| File | Words | Pairs | Bytes | From |
|---|---:|---:|---:|---|
| `en.hextm` | 100,357 | 370,951 | 3,599,997 | Hex at `b174c41f`, unchanged |
| `en.valid`, `en.capitals`, `en.spellings`, `never-suggest.tsv` | | | 323,701; 236,102; 4,588; 17,077 | Hex at `b174c41f`, unchanged |
| `sv.hextm` | 100,000 | 362,468 | 3,599,997 | built here |
| `sv.valid` | 65,558 | | 1,019,685 | built here |

The English files and their digests are Hex's: each matched Hex's own
`SHA256SUMS` when copied. `never-suggest.tsv` (the offensive-word filter
every layout shares) is not in Hex's list; `TypingModel.asset` opens it for
every language, so it is copied too (SHA-256 `aa8c4d80…7406`). Hex's data
credits (Google Books Ngram v3, SCOWL, the Leipzig Corpora Collection,
LDNOOBW) are in `NOTICES.txt` (`tools/licenses/gen.py`).

## Language selection

**Typing** lets you select one or two languages. In automatic mode the
language evidence favours the first or second pack according to recent
words. The globe cycles between both together and each individually. With
only one language it opens Typing. On a fresh install Hyvel uses the
phone language when supported and English. Existing settings keep their
English and Swedish pair and starting mode.

German (`de`), Spanish (`es`), French (`fr`), Italian (`it`), Norwegian
Bokmål (`nb`) and Portuguese (`pt`) come from [Hex Android at 6019293e](https://github.com/anomalyco/hex/tree/6019293ef704560bc7084c242cd75e63eba5f10b/android/app/src/main/assets/typing).
Each model, validity list and available capitalisation list matches that
revision's SHA-256 manifest. The common starter words are from the same
revision of `TypingWord.kt`. See [credits](../licenses/hex/model-credits.txt).
Only English and Swedish have sentence-level accuracy baselines. Additional
language-specific rules such as Hex's French and Italian elision handling
are outside this port.

## The Swedish model

`tools/dictgen/build-typing-models.sh` (after `fetch-data.sh`) runs
`src/bin/hextm.rs` and rewrites `SHA256SUMS`; the build is deterministic.

- **Words:** Hyvel's Swedish list (`dictgen::sv_words`: Språkbanken's
  GP2013, Bloggmix 2017, Familjeliv allmänna nöje and Flashback dator
  statistics, CC BY 4.0, each corpus's share averaged), cleaned as the
  engine dictionary is (alphabet, probable misspellings next to a far
  commoner word), lower-cased, a–z å ä ö é ü with no letter three times in a
  row; the 100,000 commonest, as Hex's English model. Cost: the word's share.
- **Not English:** forum and blog text is full of English (`you`, `dont`,
  `im`, `yes`, `can`). Left in, Swedish claims those words, so English's
  own rules (`dont` → `don't`, `i` → `I`) never fire in automatic mode.
  A word of Hex's English model, or one written without its apostrophe,
  is dropped (from the words, the pairs and `sv.valid`) unless
  LibreOffice's Swedish Hunspell dictionary (`sv_SE`, LGPL-3.0, read at
  build time only with the `spellbook` crate, pinned by digest in
  `fetch-data.sh`) accepts it as written or capitalised: `sin`, `hand`,
  `bra`, `dem`, `the` stay. 14,133 spellings are dropped; `en.valid` is
  not used, as its rare spellings are mostly abbreviations every language
  writes (`pga`, `mkt`).
- **Pairs:** adjacent words of Språkbanken's Familjeliv "Allmänna rubriker –
  Nöje" sentence set (CC BY 4.0, 7,455,729 sentences). `P(b | a)` is the
  pair's count over `a`'s count there; a pair is kept for what it tells over
  the decoder's backoff (0.4 × the model's unigram of `b`), best first, as
  many as fit Hex's 3,600,000-byte budget. Hex's `MIN_PAIR` of 2,000 is for
  Google Books 1980–2019 (hundreds of billions of words); this set has tens
  of millions, so a pair needs 3 sightings, the engine dictionary's minimum.
  1,235,065 pairs were seen that often.
- **Held out:** the typing gate's Swedish sentences are Tatoeba's, which no
  model uses; the 127 Familjeliv sentences that read exactly like one
  of them (short everyday sentences) are skipped as well.
- **`sv.valid`:** the rest of the cleaned list, two letters or more, each
  with its cost in eighths of a nat, as Hex's `build-valid-words.py` writes
  its lists: without a spelling that is a model word with an accent changed
  or left out (`for` beside `för`) or two model words run together whose
  stored pair is ten times as common. Hex reads a listed word at its cost
  instead of an unknown word's 22 nats.

Android verifies the packaged files under a versioned no-backup directory.
The IO worker loads only the selected models, then publishes them and
their evidence together. The same models serve taps and swipes.

No `sv.capitals` or `sv.spellings`: the reader treats both as optional, so
Swedish names typed in lower case stay lower case until a capitals list is
built.

## Format checks

`dictgen::hxtm` (`cargo test --manifest-path tools/dictgen/Cargo.toml --lib`):
`read` checks a file as `TypingModel.kt`'s constructor does (and that words
and each word's pairs are sorted, as its binary searches assume);
`hex_english_model_is_rewritten_byte_for_byte` decodes Hex's `en.hextm` and
lays it out again identical to the last byte; a small model reads back as
written; the shipped `sv.hextm` and `sv.valid` read and hold common words.
`hextm` itself refuses to write a model that does not read back as written.
