# Dictation

Choose **Settings → Dictation → Transcription**. Voice input is off by
default. The microphone, encrypted draft, review and insertion work the
same way with each engine. Switching engines cancels an active draft.
Turning voice input off clears drafts and recent dictations.

| Engine | Where it runs | Getting started |
|---|---|---|
| Whisper Tiny | On this phone | Included in the APK. Works in airplane mode. |
| Whisper Small | On this phone | Download 190 MB for higher accuracy. |
| Parakeet TDT-CTC 110M | On this phone | Download 135 MB for English speech. |
| Cloud provider | Your endpoint | Accept the disclosure and supply a key. Optional cleanup uses a second request. |

Downloads contact Hugging Face only when requested. Each temporary file
must match the pinned byte count and SHA-256 before atomic installation.
Select the downloaded model to use it. Switch away from it before removing
it. Model files stay in app-private storage outside backups.

Whisper can detect the language or use your spoken-language setting.
Choosing the language explicitly can help with short recordings. Local
dictation never requests cloud cleanup or falls back to a provider on
failure. The engine is frozen with the draft. Local approval cannot
authorise a cloud request.

## What you see

There is one unfinished dictation, the *draft*, and a short list of *recent
dictations*.

- **The voice button** (end of the suggestion strip) starts a dictation in a
  text field. The suggestion row, and only that row, becomes the *dictation
  row* (hex's recording bar): **✕** (discards the recording in one tap),
  hex's dot field with the elapsed time, **Pause** / **Resume**, **Recent
  dictations** (the clipboard panel), and **■ Stop** / **✓ Finish** / **✓
  Retry** in the accent. The toolbar and the keys stay: type, correct and
  move the cursor while you talk. Hiding the keyboard, locking or switching
  fields pauses: the microphone is never kept in the background.
- **The dot field** is hex's iPhone scope (`DotScope.swift`): two braided
  traces across a grid of dots, loudness travelling out from the middle,
  a slow breath (5.5 s) in the pauses between words, the theme accent
  during recording, a cooler tone while transcribing and the theme error
  colour on a failure. It opens from the middle when a dictation starts.
- **The full surface** (tap the row's line when it is not recording, or a
  draft waiting for review) takes the keys' place: Back, the state, the dot
  field, and one row of round controls that keep their places: **Cancel**,
  **Pause** / **Resume**, **Stop** / **Finish**. Back returns to the row.
- **Stop** transcribes everything recorded, including earlier parts before a
  pause or a restart. With **Clean up** on, the original is cleaned with the
  cleanup model (Fast tier and custom prompt as set); **Skip cleanup** uses
  the original at once. A cleanup has 8 seconds; then the original is used.
- **An uninterrupted dictation inserts itself** into its field at the cursor
  as it is then (typing meanwhile is fine). After an interruption (another
  field, hiding, a restart, a failure) the transcript waits for review and a
  deliberate **Insert** into the field that is current when you tap it (the
  row's ✓, or the surface's).
- **Review** shows the transcript; Original, Cleaned and Edited stay
  selectable; tapping the text edits it there with a private local keyboard
  (nothing reaches the app before Insert). **Copy** copies it (marked as
  Hyvel's own, so clipboard history skips it); the trash discards it after
  one confirmation.
- **Recent dictations** appear alongside copies in the clipboard panel’s
  **Recent** tab. **Voice** filters the list to dictations. The last 20
  transcripts stay available even after insertion. Tap one to insert it into
  the current field, Copy it, or × to dismiss it for good. Turning voice input
  off deletes them. They are never shown or inserted in private mode or a
  password field.

Problems are one line on the dictation row (its dots turn coral; tap the line
for the surface and the whole text) or on the surface, and the draft keeps
its audio or text:

| What happened | Line | Next |
|---|---|---|
| Stopped before the microphone delivered audio | Nothing was recorded. | Speak again |
| No speech in the audio | No speech was recognized. | Speak again, Finish |
| No network, timeout, provider error, missing API key | Couldn't transcribe: no network connection. (etc.) | Retry, Resume |
| The system gave the microphone to another app (a call) | The system gave the microphone to another app, such as a call… | Resume, Finish |
| Microphone busy, unavailable or permission revoked | Microphone permission is needed: open Hyvel settings › Voice (etc.) | Resume |
| Kept audio at the length limit (120 s) | This recording is at its length limit. | Retry |
| The field took no text | The app didn't accept the text. Try again, or Copy it. | Insert, Copy |
| The transcript could not be saved | Couldn't save the transcript. It's kept here: Insert or Copy it. | Insert, Copy |

Nothing retries a paid request or reopens the microphone by itself. An empty
capture is never sent.

## During a call

Android 10+ shares the microphone by policy rather than failing: while a call
app (Discord, WhatsApp, the phone) captures with its communication source,
another app's ordinary capture keeps running but receives silence. As far as
AOSP's audio policy goes (`AudioPolicyService`), the input method gets an
exception only during an RTT call, and only with `VOICE_RECOGNITION`, which
is the source Hyvel uses. So dictation during a Discord call is expected to
be silenced. Hyvel asks the platform every half second
(`AudioRecord.getActiveRecordingConfiguration().isClientSilenced()`) and, when
silenced, stops with the line above instead of sending silence that would come
back as "no speech". Whatever was recorded before is kept; Resume after the
call. Hyvel never takes the microphone from the call (no communication
source, no exclusive capture).

Not verified on a device: whether a Fold7 on One UI silences an IME during a
Discord or phone call, and whether the check fires before the first second.
See the phone checklist.

## Design

Rust decides, Java does the I/O. `crates/core/src/session/voice.rs` owns:

- **The draft**: `Recording → Paused(why) | Transcribing → Saving →
  Cleaning → Saving → Review`, its frozen settings, the field of an
  uninterrupted dictation (cleared by any interruption), open or behind the
  button, and one problem line.
- **One ticket**: every host job (recording, request, save, insertion, copy)
  carries the draft's current ticket. A result for any other ticket is stale
  and changes nothing; that is the whole cancellation and late-result story.
- **Deadlines** as session timers (60 s transcription, 8 s cleanup): on
  expiry the request is cancelled and the draft moves on.
- **Recent transcripts** (newest first, at most 20). A transcription result
  becomes a transcript and the core asks the host to save (`voice_save`); only
  the host's `saved` lets cleanup be sent or the text be inserted. A cleaned
  version is saved the same way.
- **Insertion** in three steps: `voice_insert` asks the host to check and
  observe the editor as it is now; the core adopts that observation and
  commits through the common editing pipeline (with undo); `voice_insert_check`
  reports whether the editor applied the batch. Only an applied commit retires
  the draft; a refused one restores the mirror and history exactly. Raw
  editors (terminals) get one literal commit and are never read as documents.

`voice_api.rs` builds and parses the provider requests (transcription
multipart with languages; cleanup on `/responses`, or `/chat/completions`
with a predicted output for `gpt-4.1-mini` on OpenAI; Fast tier only for Luna
on OpenAI). Only the transcript is the editable input; the destination (app
package, field kind, prose or code; never text) is data, and a cleanup that
echoes it is rejected whole. Error bodies are never echoed.

Java, all ticketed:

| Class | Does |
|---|---|
| `Dictation` | The effects: starts and stops capture, reads the journal and sends requests, saves on `voice_save`, observes the editor, copies; restores the saved transcripts and draft; checkpoints after every effect list. |
| `VoiceRecorder` | One recording at a time in the process (a semaphore held until the listener saved the end), straight into the journal; ends as stopped, limit, silenced or failed; always releases the microphone. |
| `VoiceRecoveryFiles` | The draft (snapshot, destination, audio journal framed per second; gone after 24 h) and the recent transcripts, AES-GCM under a Keystore key in no-backup storage. One IO thread, so writes keep their order. |
| `VoiceClient` | One worker for local or cloud transcription, a `Call` per ticket that a cancel at any point (queued, encoding, connecting) stops from sending or delivering; plain failure reasons. |
| `SpeechModel` | Installs optional weights, loads the selected Hex JNI recognizer on the worker, cancels by job ID and frees it after each decode. |
| `DictationRow` | The draft in the suggestion row's place: the dot field, elapsed time, problem line and the controls its phase allows. |
| `DictationPanel` | The full surface: capture controls, review, the local transcript editor. |
| `DotScope`, `DotScopeView`, `VoiceSignal` | hex's dot field (below) and the loudness it shows (display only). |

Effects: `voice_record`, `voice_pause`, `voice_transcribe`, `voice_clean`,
`voice_save`, `voice_cancel`, `voice_insert`, `voice_insert_check`,
`copy_transcript`, `dictation` (the projection). Commands: `voice_result`
(text, failed, empty, full, limit, silenced, saved), `voice_action` (the
surface's actions, naming the draft), `voice_recent`, `voice_pause`,
`voice_close`, `voice_show`, `voice_restore`, `voice_transcripts`,
`voice_insert_observed`, `voice_insert_checked`, `voice_copy_result`.

A new draft starts behind the keys (`open: false`): the row shows it, so a
problem or a waiting transcript needs no notice. State, problem and
transcript are the `dictation` projection (`KeyboardService.lastDictation`);
elapsed time and the newest loudness (dBFS of each 50 ms read) arrive at
`KeyboardService.dictationFeedback`.

### The dot field's cost

`DotScope` is pure arithmetic, ported from hex's `DotScopeSimulation` and
its Metal shader: the room's level and the recent peak level the loudness
(attack 0.04 s, peak release 3 s), an envelope (release 0.15 s) drives a
critically damped spring, everything steps at 240 Hz, and a dot's light is
its distance from each trace through precomputed tables, with a 0.6 s
phosphor tail. `layout` computes the grid and every per-column and
per-sample constant once per size; a frame allocates nothing and sorts the
dots into 16 brightness steps, which `DotScopeView` draws with one
`drawPoints` call each (round caps, one paint per step). Frames come from
`postOnAnimation` (vsync) only while the view is shown and the scope moves;
a pause or a failure settles (the braid holds still, the error colour fades in) and
then asks for no more frames. Reduced motion (animator scale 0) draws the
level without travel or breath. `DotScopeTest` measures the row's field
(57 × 9 dots on the cover screen): 0 bytes allocated over 1,200 frames, and
about 20 µs a frame (two 240 Hz steps and the frame) on the build host's
JVM; expect a few times that on the phone, well under a 120 Hz frame.

## Privacy and durability

- No recording, restore or recent transcript in private mode or a password
  field; entering one cancels the draft. Turning voice off cancels the draft
  and deletes the recent transcripts. Consent and the API key are in
  settings; the key only reaches the Authorization header.
- Saved: the frozen settings, transcripts, the destination metadata and the
  audio, encrypted. Never saved: the API key, the field's text, cursor or
  identity. Unreadable data is never overwritten: a draft waits for an
  explicit discard, a transcript list is set aside.
- A crash loses at most the last unsaved second of audio; transcripts are
  saved before insertion; edits are saved right after.

## Tests and limits

| Contract | Tests |
|---|---|
| Saved before insertion, kept until dismissed, never in private fields, gone when voice is off | `dictation_flow::a_transcript_is_saved_before_any_insertion_and_stays_recent_until_dismissed`; JVM `VoiceRecoveryFilesTest.recentTranscriptsAreKeptEncryptedAndAnUnreadableListIsSetAside` |
| Text only into the intended field, once, after the editor applied it | `the_draft_is_kept_until_the_editor_applied_all_of_it_and_inserts_once`, `a_changed_or_lost_field_never_receives_the_text_unasked` |
| Typing while recording; the result follows the cursor | `typing_continues_while_recording_and_the_result_follows_the_cursor` |
| Pause, hide, resume and the length limit | `hiding_pauses_and_resuming_appends_to_the_same_audio_as_a_new_job` |
| Every failure says why and keeps the draft; an empty capture is never sent | `every_failure_keeps_the_draft_says_why_and_offers_the_retry_that_fits`; JVM `VoiceClientTest.failuresAreNamedPlainly` |
| Restart restores audio and every version without the mic or a paid replay | `a_restart_restores_every_version_without_opening_the_mic_or_paying_again`; JVM `VoiceRecoveryFilesTest` |
| A cancel at any point never uploads; private fields and withdrawn consent stop the work | `a_cancel_at_any_point_a_private_field_and_withdrawn_consent_never_upload`; JVM `VoiceClientTest` |
| Cleanup falls back to the saved original; nothing late replaces it | `a_failed_skipped_timed_out_or_late_cleanup_keeps_the_saved_original`; `voice_api::tests::*` |
| The microphone is always released; silencing is reported | JVM `VoiceRecorderTest` |
| Password fields never become cleanup metadata | JVM `VoiceContextTest` |
| The dot field: quick attack, slower release, a spring without overshoot, settling (no frames) when paused, coral on failure, no allocation per frame | JVM `DotScopeTest` |

The tests drive the real session against a synthetic editor and the JVM
classes against fake microphones and transports. None of this runs an
`InputConnection`, the IME window, a microphone, Android's audio policy, the
Keystore or a provider, or draws the dot field: its look needs the phone.

## Phone checklist

1. Record, Pause, Resume, Stop from the dictation row: one transcript,
   inserted at the cursor. The dots follow your voice and breathe in pauses.
2. Record, type a few words on the keys meanwhile, stop with ■: the text
   lands after what you typed.
3. Record, hide the keyboard, reopen: paused draft; Resume adds to it.
4. Record ten seconds, force-stop Hyvel, reopen in a text field: paused
   draft with the audio; Finish transcribes it once.
5. Clean up on and off: on shows Cleaned (Original selectable); Skip cleanup
   uses the original.
6. Start in one field, switch to another before it finishes: the transcript
   waits for review; Insert puts it into the field you are in, Copy works
   anywhere.

7. Copy text, dictate, then copy something else. Open the clipboard and
   check that Recent shows the last copy, the dictation and the first copy
   in that order. Check Voice from the panel and from the dictation row.
   Tap a transcript to insert it again, Copy to copy it, × to dismiss it.
8. A private or password field: the voice button refuses; recent dictations
   are hidden.
9. During a Discord call, dictate: expect "The system gave the microphone to
   another app…" (or real audio, if One UI allows it) and say which.
10. Airplane mode, dictate: "Couldn't transcribe: no network connection." with
    Retry; Retry after reconnecting transcribes the same audio.
