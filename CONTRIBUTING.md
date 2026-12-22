# Contributing

Thank you for wanting to make Rustudio better. A clear bug report, a translation, a test on your headset or a line of code:
all of it counts. English and French are both welcome.

- **Something does not work**: open an [issue](https://github.com/samirmedani/rustudio/issues/new/choose). The report from
  the diagnosis page says nearly everything we need.
- **A question**: the [discussions](https://github.com/samirmedani/rustudio/discussions).
- **A vulnerability**: in private, see [SECURITY.md](SECURITY.md).

## What Rustudio is, and is not

Rustudio sets the sound and the microphone of a Windows computer, whatever the brand of the hardware. It stays small, fast and
understandable. Before writing code for something new, tell us about it in the discussions: it saves everybody's time.

It will not become:

- a driver, or anything that needs one: see [why](docs/ARCHITECTURE.md#why-it-is-made-this-way);
- a tool for the lights, keys and buttons of one brand;
- a voice changer or a music production studio;
- something with an account, telemetry, a subscription or an advertisement.

## Building it

Windows 10 or 11, 64 bits, with:

- [Rust](https://rustup.rs), stable;
- the *Desktop development with C++* tools of [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/#build-tools-for-visual-studio-2022);
- [Python](https://www.python.org/downloads/) 3.10 or later, only for the scripts. They need nothing else.

```sh
git clone https://github.com/samirmedani/rustudio.git
cd rustudio
cargo test
cargo run -p rustudio-app --features capture -- --capture pictures   # draws every page, without opening a window
python scripts/package.py                                            # makes the setup program, in dist
```

`cargo run -p rustudio-app` opens the window. The audio effect needs an installation: only administrators may add one to
Windows, and it has to be in a folder Windows can read.

Read [how Rustudio works](docs/ARCHITECTURE.md) first, its seven rules above all, then [how it is tested](docs/TESTING.md).

## Writing code

- Before a pull request: `python scripts/check.py`. GitHub runs the same.
- Say what the code cannot say by itself. A comment explains why, never what.
- Nothing on the audio thread may allocate, wait or fail. `crates/dsp` has tests for what a change must not break.
- A new dependency has to earn its place: each one is weight, build time, and somebody to trust. Its licence has to be
  among those of `scripts/licences.py`.
- `unsafe` only around a call to Windows, as small as possible.
- One subject per pull request, with a short title that says what changes for the person.

`git config core.hooksPath .githooks` makes Git refuse a commit that holds something personal: a path with your name, an
address, a serial number, a key.

## Texts and translations

Texts are written in English in the code, with `t("…")`, and translated in `crates/core/src/fr.txt`: the English line, then
the French one after a tab. A test fails when a text is missing or left over.

The tone is the same everywhere: short sentences, everyday words, no jargon, no exclamation. A message says what happened
and what to do. In French, Rustudio says « tu ».

For another language, open a discussion first: the way texts are loaded will need a small change, and somebody has to stay
around for the next ones.

## Your name

Commits are signed off (`git commit -s`), which means that you
[have the right to give this code](https://developercertificate.org). Everybody is credited in the release notes.
Contributions are published under the [MIT licence](LICENSE).
