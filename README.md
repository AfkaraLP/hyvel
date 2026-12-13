<p align="center">
  <img src="docs/assets/hyvel.svg" alt="" width="104" height="104">
</p>
<h1 align="center">Hyvel</h1>
<p align="center">An Android keyboard for typing and dictating offline.</p>
<p align="center">
  <a href="docs/getting-started.md">Build</a> ·
  <a href="docs/index.md">Docs</a> ·
  <a href="CONTRIBUTING.md">Contribute</a> ·
  <a href="LICENSE">MIT</a>
</p>

Pick one or two languages and type without switching keyboards. Hyvel
reads both as you tap or swipe. Try `sorry jag är sen` with English and
Swedish, or choose French, German, Italian, Norwegian Bokmål, Portuguese
or Spanish. Your letter layout is independent of your languages.

Hyvel is an alpha for **Android 12 and newer**. It supports arm64 and x86-64.
The typing engine runs locally in Rust. Android handles drawing, touch,
audio and storage.

## Try it

- Pick QWERTY, QWERTZ, AZERTY, Spanish QWERTY, Colemak, Workman or Dvorak
  under **Layout**. Open **Symbol shortcuts** to put `=>` on a letter hold
  or replace a key on either symbol page. Hold a replacement for the original.
- Open **Key feel → Try keys** to adjust vibration, hold timing, cursor
  speed and Backspace. Choose **Never** to keep deleting one letter at a time.
- Drag across the space bar to move the cursor. Slide left on Backspace
  to select words.
- On a foldable, enable **Split when unfolded** to bring the keys closer
  to your thumbs. The cover screen keeps the regular layout.
- Copy a link and tap **Clean link** or **sharing.sh** above the keys.
  Hold **Paste** to use the current link again. [How link sharing works](docs/clipboard.md)
- Open the [clipboard](docs/clipboard.md) for recent copies and dictations.
  Pin a copy to keep it. [Edit the words Hyvel learns](docs/vocabulary-format.md)
  or export them to another device.

## What leaves your phone?

Typing, suggestions, swipe decoding and link cleanup work offline. Hyvel
builds sharing.sh links locally. Opening one or fetching its preview
contacts sharing.sh.

[Dictation](docs/dictation.md) starts off. Whisper Tiny comes with Hyvel.
You can download Whisper Small or English-only Parakeet from Hugging Face.
On-device dictation keeps recordings on the phone. Cloud dictation requires
a separate opt-in, endpoint and API key. That provider receives your audio
and, if cleanup is enabled, your transcript and field metadata.

Clipboard history and the [typing log](docs/personal-dataset.md) start off.
A log export can reconstruct what you typed. Keep it private.
[Report security issues privately](SECURITY.md).

## Build and install

On Linux x86-64, install [Mise](https://mise.jdx.dev) and follow the
[setup guide](docs/getting-started.md). The Android setup accepts Google's
SDK licences.

```sh
git clone https://github.com/notes-supply/hyvel.git
cd hyvel
mise trust
mise run setup
mise run setup:android
mise run keystore  # Once, for a new local signing identity
mise run android
adb install -r android/app/build/outputs/apk/release/app-release.apk
```

Keep your signing key for updates. Enable **Hyvel (dev)** in Android's
on-screen keyboard settings, then choose it in the keyboard switcher.

## Credits

Hyvel means *woodworking plane* in Swedish. Its [typing engine](docs/typing-models.md)
builds on [hex](https://github.com/anomalyco/hex). The Swedish model uses
[Språkbanken Text](https://spraakbanken.gu.se) data. The hold menus draw on
[AOSP LatinIME](https://android.googlesource.com/platform/packages/inputmethods/LatinIME).

Hyvel's code uses the [MIT licence](LICENSE). See the [third-party notices](THIRD_PARTY_NOTICES.md)
for the models, dictionaries, font, emoji and software licences.
