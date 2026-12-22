# Security

**Found a vulnerability?** Please do not open a public issue. Use
[*Report a vulnerability*](https://github.com/samirmedani/rustudio/security/advisories/new): only the maintainer sees it.
Say what is possible, how, and with which version. English or French. You get an answer within a week.

Only the last published version receives corrections.

## What Rustudio is allowed to do

| Part | Rights | What limits it |
| --- | --- | --- |
| Window, agent | Yours, without administrator rights | Only your own programs can talk to the agent |
| Service `RustudioEngine` | Those of Windows | Stopped most of the time. It accepts six requests, none with a path: say hello, connect a device, give it back, repair, restart the audio service, install a version by its number |
| Audio effect, in `audiodg.exe` | Those of the audio engine | No network, no file but its shared memory, whose every value is checked |

- Programs, journals and downloads of the service are in folders only administrators can write to.
- The service asks Windows for the location of system folders, never the environment.
- The registry changes for a device are one transaction, with the original values kept to give them back.

## Updates

Nothing is installed without a click. The only source is the releases of this repository. Addresses, certificate, size,
SHA-256 digest, content of the archive and version are all checked, and the previous version comes back if the new one does
not answer. The detail is in [docs/UPDATES.md](docs/UPDATES.md#what-is-checked).

Each release carries a build attestation: `gh attestation verify Rustudio-Setup.exe --repo samirmedani/rustudio`.

**The programs are not signed yet.** A certificate costs several hundred euros a year. Windows SmartScreen therefore shows a
warning at the first start, and Smart App Control, on computers where it is on, refuses to run Rustudio.

## Privacy

- The sound never leaves the computer, and nothing is recorded, apart from the short try of your voice you ask for. It stays
  in memory and disappears with the window.
- The microphone opens while the window shows its level, while you listen to yourself, and for an instant when you connect it.
  Windows shows its usual indicator. With the window closed, Rustudio leaves it to your programs.
- No account, no telemetry, no identifier. The only connection is to GitHub: once a day for the number of the last version,
  which can be turned off, and to download one you have accepted.
- The report of the diagnosis contains neither names of devices, nor paths, nor anything about you. You copy it yourself.
