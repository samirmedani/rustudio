<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-dark.svg">
    <img src="assets/brand/logo.svg" alt="Rustudio" width="280">
  </picture>
</p>

<p align="center">
  <strong>The sound and microphone studio of Windows.</strong><br>
  A fader for every program, a clean voice with any microphone, the right sound in your headphones.<br>
  Free, open source, no account.
</p>

<p align="center">
  <a href="https://github.com/samirmedani/rustudio/releases/latest/download/Rustudio-Setup.exe"><strong>Download for Windows 10 and 11</strong></a>
  &nbsp;·&nbsp; <a href="https://yatofix.com/rustudio/en">Website</a>
  &nbsp;·&nbsp; <a href="README.fr.md">Français</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/pictures/mixer-dark.png">
    <img src="docs/pictures/mixer-light.png" alt="The mixer of Rustudio: one strip for the microphone, one for games, chats, music and everything else, one for the output, with the level of each program" width="900">
  </picture>
</p>

## What it does

**Mix your programs.** One fader for your games, one for your chats, one for your music, and one for each program inside. A
balance between the game and the voices. Send the music to the speakers and the call to the headset.

**Sound like yourself, without the room.** Noise reduction by a neural network, gate, equalizer, de-esser, compressor, automatic
level and limiter, on any microphone. Speak for fifteen seconds: Rustudio measures your voice and your room, then sets everything.
Record a try, listen to it before and after.

**Set the sound of each output.** A ten-band equalizer you draw on the curve, with the spectrum behind it, and a ready-made
correction for more than 6,000 headphones. A steady level for the evening, balance, mono, limiter.

**Play your sounds.** A page of pads, a shortcut for each. They go to your headphones and, if you like, into your real
microphone: the others hear them without any virtual cable.

**Change everything at once.** A profile keeps volumes, voice and outputs. Call it with a click, a shortcut, or let a game
call it.

**Know why there is no sound.** The diagnosis follows the path of the sound, says what is wrong in plain words, and repairs it.

<table>
  <tr>
    <td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/microphone-dark.png"><img src="docs/pictures/microphone-light.png" alt="The microphone page: the voice as it goes by, the style, and each part of the processing"></picture></td>
    <td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/outputs-dark.png"><img src="docs/pictures/outputs-light.png" alt="The outputs page: a ten-band equalizer drawn on its curve, with the correction of the headphones"></picture></td>
  </tr>
  <tr>
    <td><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/sounds-dark.png"><img src="docs/pictures/sounds-light.png" alt="The sounds page: a grid of pads with their shortcuts"></picture></td>
    <td><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/diagnosis-dark.png"><img src="docs/pictures/diagnosis-light.png" alt="The diagnosis page: what was found, and a button to put it right"></picture></td>
  </tr>
</table>

## Why another one

Because the good ones want an account, a brand of headset, a driver, or an afternoon.

- **Any hardware.** USB, Bluetooth, jack, HDMI, whatever the brand.
- **Nothing to rewire.** Rustudio works inside the audio engine of Windows. Your programs keep the devices they know, and
  there is no virtual cable to choose anywhere.
- **It stays out of the way.** The window is a program of its own: close it, and what remains waits for you with 0 % of the
  processor. See the [measurements](docs/BENCHMARKS.md).
- **Your voice stays at home.** Everything is computed on your computer. No account, no telemetry. The only connection is to
  GitHub, to know whether there is a new version, and it can be turned off.

## Install

1. Download [Rustudio-Setup.exe](https://github.com/samirmedani/rustudio/releases/latest/download/Rustudio-Setup.exe) and open it.
2. Windows says it does not know this program: choose *More info*, then *Run anyway*. Rustudio is not signed yet, because a
   certificate costs several hundred euros a year. You can [check where the file comes from](docs/UPDATES.md#what-is-checked).
3. That is all. No restart, no driver.

New versions are offered in the window, with what they change. Nothing is installed without a click.
[Installing, updating, removing](docs/UPDATES.md) has the details.

**You use a GoXLR Mini, an MK770, an R5 Ultra or a C920 with Rustudio 6?** Version 7 is only about sound and no longer controls
them. Keep [version 6.12](https://github.com/samirmedani/rustudio/releases/tag/v6.12.0).

## Good to know

- Windows on ARM is not supported yet.
- A program that takes a device for itself (*exclusive mode*, in some music players) goes around every effect, Rustudio
  included.
- One equalizer per output, not one per program: separating them would take a driver.
- Smart App Control, on computers where it is on, refuses programs that are not signed.

Something is wrong? [Troubleshooting](docs/TROUBLESHOOTING.md), the
[discussions](https://github.com/samirmedani/rustudio/discussions), or an
[issue](https://github.com/samirmedani/rustudio/issues/new/choose).

## Take part

Rustudio is written in Rust, from the audio processing to the window.

```sh
git clone https://github.com/samirmedani/rustudio.git
cd rustudio
cargo test
```

[How it works](docs/ARCHITECTURE.md) · [How to contribute](CONTRIBUTING.md) · [How it is tested](docs/TESTING.md) ·
[Security](SECURITY.md) · [What it is made of](THIRD-PARTY-NOTICES.md)

[MIT licence](LICENSE). You may use it, change it and share it.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/samirmedani/rustudio/metrics/downloads-dark.svg">
    <img src="https://raw.githubusercontent.com/samirmedani/rustudio/metrics/downloads-light.svg" alt="Downloads of Rustudio" width="900">
  </picture>
</p>
