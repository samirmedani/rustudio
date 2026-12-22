# Measurements

What Rustudio 7.0.0 costs, how long it takes, and what its noise reduction is worth. Each number comes from a command of this
repository, so that you can redo it. A virtual machine is slower than the computer around it and says so less politely:
take the times as an upper limit.

| | |
| --- | --- |
| Computer | Ryzen 7 7800X3D, Windows 11 |
| Test machine, Windows 11 | Hyper-V on that computer, 4 cores, 6 GB, Windows 11 25H2 (26200.6584) |
| Test machine, Windows 10 | the same, Windows 10 22H2 (19045.2006) |
| Sound | VB-CABLE, which brings an output back to an input |

## At rest, against version 6.12

`scripts/measure-cost.ps1`, on the Windows 10 test machine put back to the same state before each version. All the programs
of Rustudio are added up. The processor is in percent of one core.

| | | Programs | Processor | Wake-ups per second | Private memory | Working set |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| Since the start of Windows | 6.12.0 | 3 | 0.021 % | 92 | 11.9 MB | 25.5 MB |
| | **7.0.0** | **1** | **0.000 %** | **0** | **3.2 MB** | **7.7 MB** |
| Window open, nothing playing | 6.12.0 | 3 | 5.318 % | 244 | 55.8 MB | 63.2 MB |
| | **7.0.0** | **2** | **0.000 %** | **210** | **41.1 MB** | **59.3 MB** |
| Window closed again | 6.12.0 | 3 | 0.000 % | 189 | 56.0 MB | 58.8 MB |
| | **7.0.0** | **1** | **0.000 %** | **0** | **3.2 MB** | **5.9 MB** |

| | 6.12.0 | 7.0.0 |
| --- | ---: | ---: |
| Installation, without a window | 20.4 s | 1.1 s |
| Window on the screen after a click, median of 7 | 44 ms | 48 ms |
| `Rustudio-Setup.exe` | 16.9 MB | 31.3 MB |
| On the disk | 23.6 MB | 35.4 MB |

Version 7 is heavier to download: it brings a neural network and the correction of 6,033 headphones. The window of version 6
came back as fast because it never really closed.

Version 6 also controlled a mixer, a keyboard, a mouse and a webcam. None of them was connected here.

## Processing

`cargo run --release -p rustudio-dsp --example measure`, on the computer itself. Sixty seconds of sound, in blocks of 10 ms.
Windows gives 10,000 µs for each of these blocks.

| Chain, stereo at 48 kHz | Added delay | One core | Median block | 99th percentile |
| --- | ---: | ---: | ---: | ---: |
| Microphone, processing off | 0.00 ms | 0.037 % | 3.7 µs | 3.8 µs |
| Microphone, all but the noise reduction | 1.48 ms | 0.272 % | 27.0 µs | 31.5 µs |
| Microphone, everything | 31.48 ms | 1.448 % | 137.4 µs | 197.9 µs |
| Output, ten-band equalizer | 1.48 ms | 0.261 % | 25.3 µs | 33.0 µs |
| Output, twenty bands and steady level | 1.48 ms | 0.424 % | 39.9 µs | 52.3 µs |

The delay of the microphone comes from the precise noise reduction, 30 ms. The quick one takes 10 ms. The limiter adds
1.5 ms, to see peaks coming, on a microphone as on an output.

## In Windows

`bench live`, from a tone played by a real program to the same tone read at the other end of the cable, on both test machines.

| | Windows 11 | Windows 10 |
| --- | ---: | ---: |
| A volume of the mixer is heard after | 61 ms | 55 ms |
| A change made in Windows is known after | 125 ms | 124 ms |
| An equalizer put on a device for the first time | 1.6 s | 1.1 s |
| A change of the equalizer is heard after | 67 ms | 58 ms |
| A change of the voice is heard after | 57 ms | 58 ms |
| A sound of the soundboard is heard after | 58 ms | 24 ms |
| Push to talk opens the microphone within | 68 ms | 58 ms |
| Hearing oneself, delay told by Rustudio | 30 ms | 40 ms |
| Hearing oneself, measured through the virtual cable as well | 83 ms | 108 ms |
| Unplugged and plugged back in, the sound is right after | 498 ms | 236 ms |
| Audio service of Windows restarted, the sound is back after | 52 ms | 51 ms |
| The agent at rest | 0.000 %, 2.6 MB | 0.000 %, 2.7 MB |

The levels are the expected ones within 0.2 dB, and all eighteen scenarios pass twice on both machines.

## An hour without stopping

Sound through a processed output, then a processed microphone, for an hour, on the Windows 11 machine. The window was opened
and closed ten times meanwhile, and other virtual machines ran on the same computer.

| | |
| --- | --- |
| Level received | −23.26 dB at each of the 61 recordings |
| Agent | 0.30 s of processor in the hour, from 2.5 MB at the start to 3.3 MB |
| Audio engine of Windows, both effects included | 1.8 % of a core while the sound played, 7.2 MB, no growth |
| Recordings of 40 seconds without any interruption | 52 of 61 |

Nine recordings had interruptions, 21 in all. To know where they come from, the same path was recorded for 20 seconds at a
time on the Windows 10 machine, in turn with the effects and without them:

| | Recordings | With an interruption |
| --- | ---: | ---: |
| With the effects | 39 | 3 |
| Without the effects | 40 | 1 |

They also happen without Rustudio, then, on virtual machines that share their processor. These numbers are too small to say
whether the effects add any, and a real computer has not been measured for an hour.

## Noise reduction

`bench render noisy.wav result.wav voice=clean.wav denoise=100`. Real French voices from the
[SIWIS database](https://doi.org/10.7488/ds/1705), mixed with real noises from
[FSD50K](https://doi.org/10.5281/zenodo.4060432). The number is the voice against everything that is not the voice
(SI-SDR), in dB: 10 more means ten times less noise.

| Noise | Before | Precise | Quick |
| --- | ---: | ---: | ---: |
| Keyboard | 8.9 | 24.4 | 15.2 |
| Fan | 8.8 | 17.2 | 12.5 |
| People talking | 8.8 | 16.1 | 11.6 |
| Dishes | 8.8 | 16.7 | 12.0 |
| Dog | 8.9 | 17.7 | 12.0 |

These are measurements, not opinions: they do not say how pleasant a voice sounds. The
[website](https://yatofix.com/rustudio/en) lets you hear five of these situations, before and after.

## What is not measured here

- Bluetooth headsets and sound cards of each brand: the effect was tried on a Realtek output and on the microphone of a webcam,
  besides the virtual cable.
- The sound drivers that ignore the effects of Windows. Rustudio detects them and says so.
- Sleep and hibernation: a virtual machine does not go to sleep like a laptop.
