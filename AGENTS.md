# Working on Rustudio

For anyone who changes this code, person or AI agent. Start with [how it works](docs/ARCHITECTURE.md) and its seven rules, then
[how it is tested](docs/TESTING.md). [CONTRIBUTING.md](CONTRIBUTING.md) says how to build it and what does not belong here.

## Before you say it works

- `python scripts/check.py` passes: format, lints, tests, nothing personal.
- A change of the window was looked at in both themes and both languages, with `--capture`. No window has to open.
- A change of the sound, of the devices or of the installation was tried on a real Windows, with `bench live` or
  `scripts/test-setup.ps1`, on a computer nobody is using. A simulation proves nothing about audio drivers: say which one you
  ran.
- A number in the documentation was measured, with the command that gives it.

## Rules that are easy to break

- `crates/apo` runs inside the audio engine of Windows, for every program of the computer. A fault there silences everything. No
  allocation, no lock, no message, no panic that escapes.
- The layout of the shared memory (`crates/link/src/layout.rs`) and the messages (`crates/core/src/protocol.rs`) have a
  version number. It changes with them: during an update, programs of two versions meet.
- The agent waits. A loop that wakes up for nothing is a fault, whatever its result.
- In the window, what moves is painted through `live::live`, above pages that are kept as they are. A page drawn again at
  each frame costs ten times more.
- Everything a click may start outside the window goes through `crates/app/src/outside.rs`: pictures are made by clicking,
  and must not open anything.
- `rustudio-engine` works with the rights of Windows. No path, no file name and no address may reach it from the agent.
- The checks of an update are never loosened, not even for a test: `scripts/test-setup.ps1` stands in for GitHub from outside.
- Release archives keep `rustudio_micro_apo.dll` and the names of their files: version 6 needs them to update.

## Style

- Code, comments, tests and documentation are in English. Texts of the window are in English and in French.
- Names say what things are. Tests say what is true: `the_gain_comes_back_to_exactly_one_after_a_peak`.
- Comments are full sentences, only where the code cannot speak for itself.
- Less code is better. Look for what already exists before you add something, and remove what nobody uses any more.

## Never in this repository

Names, addresses, serial numbers, paths of a computer, recordings, settings files, journals, programs.
`scripts/leakscan.py` looks for them.

## Publishing

One tag `vX.Y.Z`, equal to `version` in `Cargo.toml`, with its section in `CHANGELOG.md`. The steps are in
[docs/UPDATES.md](docs/UPDATES.md#publishing-a-version).
