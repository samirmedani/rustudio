# Testing

A change goes through four levels. The first two are for everyone, on any computer. The last two need a Windows that
nobody is using.

## 1. The checks

```sh
python scripts/check.py
```

Format, lints, unit tests, nothing personal in the files. Two minutes once everything is compiled. A pull request goes
through the same command.

The audio processing is tested with real signals: frequency response of the filters, ceiling of the limiter, attack and
release of the compressor, alignment of the noise reduction, silence, absurd settings, every block size Windows may use.
The noise reduction is compared with the output of the original model.

## 2. The window, without opening it

```sh
cargo run -p rustudio-app --features capture -- --capture pictures
```

draws every page, in both languages and both themes, into PNG files. No window appears, no program has to be installed,
nothing leaves the process: links and folders are only noted. What the pictures show is invented.

Words choose the pictures, steps act on them:

```sh
cargo run -p rustudio-app --features capture -- --capture pictures mixer dark en size:1100,700 drag:300,400>300,300
```

Everything it accepts is at the top of `crates/app/src/capture.rs`.

```sh
python scripts/check-window.py
```

asks Windows what it finds in the title bar of such a window: the places that move it, and its three buttons. To be run
after a change of `crates/app/src/window.rs`: a view that is kept loses these places without any error.

The steps `cost:300` and `carry:3000` write beside the picture what a picture costs, and how smoothly the window follows a
fast mouse, on a screen that nobody sees. Measure them in release, with `play:` before, so that something moves.

The real programs can also run without touching your settings: `rustudio-agent.exe --folder somewhere-else`.

## 3. The installation

```powershell
python scripts/package.py                                  # dist
python scripts/package.py --version 99.0.0 --out dist-next # the same, one version later
.\scripts\test-setup.ps1 -Package dist -Next dist-next
```

installs Rustudio, opens it, repairs a damaged installation, installs a broken update to see the previous version come
back, installs a good one, removes everything and looks for what is left. A stand-in for GitHub runs on the test computer,
behind a certificate this computer trusts: the programs under test are those people get, with all their checks.

The script refuses to run where Rustudio is already installed. A virtual machine is the right place: Windows offers one
with [Hyper-V](https://learn.microsoft.com/windows-server/virtualization/hyper-v/get-started/install-hyper-v) and
[evaluation copies](https://www.microsoft.com/evalcenter/). GitHub Actions does the same for each pull request.

## 4. The sound

`bench` plays tones in real programs, brings them back through a cable, and measures them. A virtual cable is enough, such
as [VB-CABLE](https://vb-audio.com/Cable/).

```powershell
cargo build --release -p rustudio-bench -p rustudio-agent
.\target\release\bench.exe list
.\target\release\bench.exe live "CABLE Input" "CABLE Output" .\target\release\rustudio-agent.exe
```

`live` goes through everything the agent promises: volume of a group and of a program, output of a program, equalizer of
an output, processing of a voice, sounds in the headphones and in the microphone, delay of the monitoring, push to talk,
shortcuts, profiles, a device that leaves and comes back, the audio service that stops. Each result is a level in dB or a
time in milliseconds.

**Do not run it on a computer you are using**: it changes the default devices, presses keys and brings windows to the front.

| Command | What it measures |
| --- | --- |
| `bench loop <output> <input>` | Level, delay and interruptions between an output and an input |
| `bench usage <program>` | Processor time and memory of a program |
| `bench render <file> <result.wav>` | A recording through the whole chain of a microphone, exactly as the effect does it. With `voice=<file>`, the same recording without its noise, what the noise reduction is worth |
| `bench state output\|input <device>` | What the effect says of itself: block, delay, load |
| `cargo run --release -p rustudio-dsp --example measure` | Load and delay of each part of the processing, without Windows |
| `scripts/measure-cost.ps1` | What an installed version costs: at rest, with its window, once the window is closed |

The results for each version are in [BENCHMARKS.md](BENCHMARKS.md).

## What has to be tested by hand

- A Bluetooth headset: two devices in one, whose sound quality drops when its microphone opens.
- A USB device unplugged while it plays, then plugged into another port.
- Sleep, hibernation, change of user.
- A screen plugged in or unplugged, with its own sound output.
- A driver update, a feature update of Windows.
