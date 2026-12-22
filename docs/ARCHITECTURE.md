# How Rustudio works

Windows lets a program add its own processing to a device, inside the audio engine that every program already uses.
Rustudio does its work there. There is no driver, no virtual cable to pick in each program, and nothing to restart: a
microphone treated by Rustudio is still the same microphone, for Discord as for a browser.

Everything else is about preparing that processing, and about staying out of the way.

## The programs

| Program | Folder | What it does | When nobody needs it |
| --- | --- | --- | --- |
| `rustudio_apo.dll` | `crates/apo` | The audio effect. Windows loads it into its own `audiodg.exe` and hands it the sound of each connected device. | Not called when no sound plays |
| `rustudio-agent.exe` | `crates/agent` | Runs with the session, without a window: volumes, outputs, profiles, shortcuts, sounds, icon near the clock. It owns the settings. | Asleep until Windows or a person does something |
| `Rustudio.exe` | `crates/app` | The window. Also the setup program, and the uninstallation. | Does not run |
| `rustudio-engine.exe` | `crates/engine` | A Windows service for what needs administrator rights: connecting a device, repairing it, installing a version. | Stopped, 30 seconds after its last task |

```mermaid
flowchart LR
  subgraph session["Your session"]
    app["Rustudio.exe<br>the window"]
    agent["rustudio-agent.exe<br>settings, volumes, shortcuts"]
  end
  subgraph windows["Windows"]
    engine["rustudio-engine.exe<br>service, on demand"]
    apo["rustudio_apo.dll<br>in audiodg.exe"]
  end
  app <-- "named pipe" --> agent
  agent -- "named pipe" --> engine
  agent -- "shared memory" --> apo
  apo -- "levels" --> app
  engine -- "registry" --> apo
```

Closing the window gives all its memory back. Closing the agent leaves the sound as it is: the effect keeps its last
settings. Uninstalling gives every device back to Windows, with the effects it had before.

## The other folders

| Folder | Content |
| --- | --- |
| `crates/dsp` | The audio processing itself: filters, dynamics, limiter, noise reduction, resampling. No tie to Windows, no allocation while it runs. |
| `crates/deepfilter` | The neural network of the precise noise reduction (DeepFilterNet 3), reduced to what a microphone needs. |
| `crates/link` | The memory shared by the effect, the agent and the window. |
| `crates/core` | Settings, profiles, messages, presets, diagnosis, headphone corrections, texts in both languages. No tie to Windows. |
| `crates/audio` | Sound in Windows: devices, volumes, sessions, streams, output of a program, decoding of files. |
| `crates/system` | The rest of Windows: pipes, downloads, service, permissions, shell. |
| `crates/stamp` | Icon, version and manifest of each program. |
| `crates/bench` | Measurements and real tests. Never installed. |
| `crates/web` | The equalizer compiled to WebAssembly, for the demonstration of the website. Never installed. |

## The path of a sound

**An output.** Programs → Windows mix → manufacturer's effects → Rustudio → device. The chain: gain, headphone
correction, ten-band equalizer, steady level, balance and mono, limiter. With nothing turned on, the sound goes through
untouched, to the bit.

**A microphone.** Device → manufacturer's effects → Rustudio → programs. The chain: gain, low cut, noise reduction,
gate, six-band equalizer, de-esser, compressor, automatic level, output gain, sounds of the soundboard, limiter.

**A sound of the soundboard.** The agent writes it in the shared memory a little ahead of the microphone's clock, and the
effect adds it to the voice. That is why the other side hears it without any virtual cable.

**The microphone in the headphones.** The agent reads the microphone and plays it in the chosen output with the smallest
blocks the two devices accept. Their clocks never quite agree: a resampler follows the difference.

**A program.** Its volume and its output are settings Windows keeps for each program. Rustudio changes them through the
same interfaces as the Windows settings.

## Connecting a device

`crates/engine/src/effect.rs` does it in one registry transaction, and keeps a journal of what was there before.

1. Write the effect in the place Windows reserves for the device (*endpoint effect*).
2. Hide the device and show it again: Windows reads its effects again, without restarting its audio service.
3. Play a silence, or listen for an instant without keeping anything, and look whether the effect was really called.
4. If the driver ignores this place, try the next one: the mix of the programs, then each stream.
5. If nothing works, put everything back and say so.

Windows updates and drivers sometimes undo this. The agent notices it when it starts and when a device comes back, and
asks the service for a repair.

`audiodg.exe` keeps a DLL open as long as sound plays. Each version of the effect therefore lives in a folder named after
its content, with its own COM identifier: the new one takes over while the old one finishes, without cutting the sound.

## Rules

They hold for every change.

1. **The sound always goes through.** Without settings, without a shared file, after a fault in a computation, the effect
   copies its input.
2. **The audio thread never waits.** No allocation, no lock, no file, no registry, no message while it processes a block.
   Settings are read from shared memory without a lock.
3. **A voice stays natural until somebody decides otherwise.** No processing and no return of the microphone starts by
   itself.
4. **Rustudio never takes over.** It does not change the default device by itself, and it puts back what it changed.
5. **Nothing is polled.** The agent waits for messages. Levels are only measured while a window shows them.
6. **One place decides.** The agent owns the settings, the window shows them and asks. After any change the agent
   compares Windows with what is wanted, and applies the differences only.
7. **The service and the effect trust nobody.** The programs and the journal are only writable by administrators. The
   service accepts six requests, none of them with a path. The effect checks every value it reads.

## Messages

The window and the agent exchange one JSON object per line on a named pipe, described in `crates/core/src/protocol.rs`.
The window applies a change at once, then sends it with a number. The agent answers with its settings and the number of
the last change they include, so that a fader never jumps back under the hand.

The shared memory is described in `crates/link/src/layout.rs`: atomic integers only, a sequence number that is odd during
a write, a checksum. Programs of the person may write in these files, but cannot create or replace one: the effect brings every
value back within its limits before it uses it.

## Where things are kept

| What | Where |
| --- | --- |
| Settings, and the previous ones | `%LOCALAPPDATA%\Rustudio\settings.json`, `settings.previous.json` |
| Sounds of the soundboard | `%LOCALAPPDATA%\Rustudio\sounds` |
| Journal of the agent | `%LOCALAPPDATA%\Rustudio\agent.log` |
| Programs, journal of the service | `C:\Program Files\Rustudio`, `Logs\engine.log` |
| Memory shared with the effect | `C:\ProgramData\Rustudio\devices` |
| Connected devices, with their original effects | `HKLM\SOFTWARE\Rustudio\Devices` |

## Why it is made this way

**No driver of our own.** A virtual sound card would need a kernel driver, an expensive certificate, an agreement with
Microsoft, and a risk of blue screens and of refusals by anti-cheat software. The effect does nearly everything such a
driver would be used for. Virtual cables that are already installed appear like any other device.

**No equalizer for each program.** The effect receives the sound of a device, already mixed. Separating programs would
need several virtual outputs, hence a driver.

**A native window.** The interface is drawn with [GPUI](https://www.gpui.rs) on the graphics card. No browser is
embedded, and it runs in a process of its own that ends when the window closes.

**A neural network for the noise, on the processor.** DeepFilterNet 3 runs on most processors of the last ten years
(those with AVX2), without a graphics card. The others use RNNoise, which is also the “quick” choice: less thorough,
with a shorter delay.

**Exclusive mode is left alone.** A program that takes a device for itself speaks to the hardware directly: Windows
applies no effect there, and Rustudio does not try to get around it.
