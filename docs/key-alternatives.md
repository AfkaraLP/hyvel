# Key alternatives (hold menus) and the space bar

The built-in hold menus live in `crates/core/src/layouts.rs`. The first entry
of a menu is selected when it opens and is the key's corner hint.

## Layout and key feel

**Layout → Letter layout** changes the letter rows independently of the
typing models. Shortcuts and accents follow their letter. With the number
row hidden, hold the top row for digits.

**Layout → Symbol shortcuts** shows three editable layers. Choose a letter
to set its first hold or replace a tap on either symbol page. Enter one to
three ASCII punctuation marks, such as `->`, `::` or `&&`. A replaced
symbol moves to the front of its hold menu. The other alternatives remain
available. Changes follow the original key on both halves of a split
keyboard. Reset one key in its editor or reset all three layers together.
**Try keys** opens a private scratch field. It forgets the text when closed.

**Key feel** has five vibration choices including Off and the phone
default. Set the strength of the three Hyvel effects on supported hardware.
Release and gesture ticks, key clicks, hold delay and space bar sensitivity
are independent. Backspace repeats letters at the chosen speed. Set the
earliest switch to whole words (two seconds by default) or choose **Never**. The slide to select
words still works.

## Sources

- Letter rows use Hex Android’s `KeyboardLetters.kt` at `6019293e` for
  compact German QWERTZ, Spanish QWERTY and French AZERTY. Colemak and
  Dvorak use LatinIME’s `rowkeys_colemak*.xml`, `rowkeys_dvorak*.xml` and
  `keys_dvorak_123.xml` at the revision below. Dvorak keeps Q and Z as
  dedicated taps, using the full US order. The Dvorak and Workman orders
  are in [xkeyboard-config 2.49](https://gitlab.freedesktop.org/xkeyboard-config/xkeyboard-config/-/blob/xkeyboard-config-2.49/symbols/us)
  (`us(dvorak)` and OJ Bucao’s `us(workman)`,
  [licence](../licenses/xkeyboard-config.txt)). Only the letter order is
  used. Hyvel supplies its own key geometry and the split row.


- **AOSP LatinIME** (Apache-2.0),
  `platform/packages/inputmethods/LatinIME` at
  `127336e9f29d69607eab55982324b210279ae8c5`:
  `tools/make-keyboard-text/res/values/donottranslate-more-keys.xml` (symbol,
  digit, quote, bracket, currency and punctuation families),
  `tools/make-keyboard-text/res/values-en/donottranslate-more-keys.xml`
  (English accents), `values-sv/` (Swedish å ö ä keys),
  `java/res/xml/rowkeys_symbols*.xml`, `rowkeys_symbols_shift*.xml` and
  `row_symbols_shift4.xml` (the two symbol pages), `key_comma.xml` (Settings
  on the comma), and `java/src/com/android/inputmethod/keyboard/MoreKeysKeyboard.java`
  with `config_max_more_keys_column` (the menu arrangement, below).
- **hex** (MIT), `github.com/anomalyco/hex` at `b174c41f`,
  `android/app/src/main/java/ly/anoma/hex/keyboard/`: `LetterFeedback.kt`
  (`letterSymbols`, `topRowSymbols`: the quick symbol on each letter, and the
  digit replacing it on the top row; `swiftKeySymbols`: `m` → `/`, after `m`'s
  `?`; `symbolHolds`: `#` → `№`, `?` → `¿ ‽`,
  `.` → `…`; `periodHolds`: three rows of six), `KeyboardLetters.kt` (the order
  of the `?123` page's second row) and `KeyPads.kt` (the keypad's operators
  `+ - * / ( )` beside the digits).

Two things are Hyvel's own: the shortcut actions follow the usual Ctrl+letter
shortcuts (Ctrl+A select all, Z undo, Y redo, X cut, C copy, V paste), and the
digits' menus start with the symbol Shift gives on a US QWERTY keyboard.

## Default QWERTY inventory (menu order)

| Key | Entries |
|---|---|
| `1`…`0` (number row and keypad) | `1`: ! ¡ ¹ ½ ⅓ ¼ ⅛ · `2`: @ ² ⅔ · `3`: # № ³ ¾ ⅜ · `4`: $ ¢ £ € ¥ ₱ ⁴ · `5`: % ‰ ⅝ · `6`: ^ ↑ ↓ ← → · `7`: & ⅞ · `8`: * † ‡ ★ · `9`: ( < { [ · `0`: ) > } ] ⁿ ∅ |
| `q w e r t y u i o p` | `%` · `\` · `|` é è ê ë ē · `=` · `[` · `]` Redo · `<` ú û ü ù ū · `>` í î ï ī ì · `{` ó ô ö ò œ ø ō õ · `}` å |
| `a s d f g h j k l` | `@` Select all à á â ä æ ã å ā · `#` ß · `$` · `_` · `&` · `-` · `+` · `(` ö · `)` ä |
| `z x c v b n m` | `*` Undo · `"` Cut · `'` Copy ç · `:` Paste · `;` · `!` ñ · `?` / |
| `,` / `.` | Settings · … , ? ! # ) ( / ; ' @ : - " + % & (three rows of six) |
| symbols | the number row's digits and families · top row (with the number row): `%` ‰ · `=` ≠ ≈ ∞ · `<` ‹ ≤ « · `>` › ≥ » · `#` № · `$` ¢ £ € ¥ ₱ · `-` _ – — · · `+` ± · `(` < { [ · `)` > } ] · `*` † ‡ ★ · `"` „ “ ” « » · `'` ‚ ‘ ’ ‹ › · `!` ¡ · `?` ¿ ‽ · `.` … |
| more symbols | `•` ♪ ♥ ♠ ♦ ♣ · `π` Π · `¶` § · `^` ↑ ↓ ← → · `°` ′ ″ · `=` ≠ ≈ ∞ · `<` ‹ ≤ « · `>` › ≥ » · `.` … |
| keypad | `* / ( )` on one key; with the number row, a first row of `(` `)` `/` `:` |

Enter has no hold menu. The emoji key opens the picker.
Commands (Select all, Undo, Redo, Cut, Copy, Paste, Settings) show
their icon in the menu. With Shift, text entries show and type their
uppercase forms. With the number row hidden, the first entries of `q`–`p`
are `1`–`0` (LatinIME's and hex's digit on the top row); the remaining
entries keep the order shown above.

The number row types digits; manual or held Shift types the symbol of its
menu instead (US QWERTY), Caps Lock keeps digits, and Ctrl/Alt chords stay
digit key events. Secondary-layer and keypad digit taps remain digits.

**Swedish.** Hyvel types Swedish on the English QWERTY layout. å ä ö are
accents of `a`/`o` (LatinIME's English accents) and, nearer the right edge
where LatinIME's Swedish layout has its own å ö ä keys, hold alternatives of
`p` → `å`, `k` → `ö`, `l` → `ä` (Shift: `Å Ö Ä`). These are not exact ISO
key positions. In the split layout the `'` key also offers `ä`.

**Arrangement** (`layout::popup_geometry`, written from LatinIME's
`MoreKeysKeyboard` behaviour): at most five columns, balanced across rows
(the period: six); the first entry directly over the key, the rest of each
row alternating right, left, right… outward, skipping a side without room
(so edge keys fill inwards); rows stack upward; a partial top row whose
parity differs sits half a cell left. The selection follows the drawn cells.
The settings app's static preview lists entries in menu order, not in this
placement.

## Space bar

`hold = "cursor"`: dragging sideways on space moves the cursor, one
character per 10 dp from the press (starting after 12 dp), in either
direction within the same gesture; releasing types nothing. A tap — or a
hold without dragging — types one space. A drag first settles the word being
typed; the editor moves by its own characters. Navigation keys stay
available through the toolbar's text-editing tool and the space key's
accessibility action ("Text editing"). Space no longer opens the navigation
layer when held.

After relocating a collapsed cursor, tap Shift once and then tap Space to
select the word at that cursor. The one-shot Shift is consumed. Held Shift,
double-tap lock, Control/Alt chords and ordinary typing still use normal
Space. Typing/insertion and opening a field reset eligibility; arrow/word
movement and space dragging can arm it once the editor reports the new
cursor. Selection needs readable surrounding text: unavailable context or
no word shows a short notice without inserting a space or guessing a range.
App-driven cursor moves can also appear as relocation; Android does not
identify the gesture source in selection callbacks.
