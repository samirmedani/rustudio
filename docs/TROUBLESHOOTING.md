# Troubleshooting

Open the **diagnosis** in Rustudio first (the stethoscope, at the top right). It follows the sound from the program to your
ears and from your mouth to the program, finds most of what goes wrong, and repairs it with a click. The last button copies a
report you can attach to an [issue](https://github.com/samirmedani/rustudio/issues/new/choose): it contains nothing personal.

This page is about what a program cannot find by itself.

## Installing

**“Windows protected your PC”.** Rustudio is not signed yet. Choose *More info*, then *Run anyway*. To check that the file is
the right one, see [what is checked](UPDATES.md#what-is-checked).

**“Smart App Control blocked an app”.** This protection refuses every program without a known signature, and has no
exception. It can only be turned off as a whole, in *Windows Security › App & browser control*. Do it only if you
understand what you lose. Otherwise, wait for a signed version of Rustudio.

**“This version does not start on this computer”.** The previous version is back, with your settings. Please send us the
report of the diagnosis, and `C:\Program Files\Rustudio\Logs\engine.log`.

## The sound

**The equalizer does nothing.**
- The music player takes the device for itself. Turn *exclusive mode* off in the player, or in the properties of the device
  in Windows.
- The program plays on another device: look at its output in the mixer.
- Another program has replaced the effect. The diagnosis says so, and *Repair* puts it back.

**“Windows does not accept audio effects on this device”.** Rustudio has tried the three places Windows offers, and the driver
ignores them all. With a virtual device, set up the real one behind it.

**The sound crackles.** Rustudio needs well under a millisecond for a block of sound on a recent computer, and Windows allows
ten. When the sound crackles, something else holds the processor for too long, a graphics or network driver most of the time.
The report of the diagnosis gives the longest time Rustudio took. [LatencyMon](https://www.resplendence.com/latencymon) finds
the driver. With an old processor, choose the *quick* noise reduction.

**A program went silent when I turned the equalizer or the voice on or off.** Windows reloads the device, which takes about half a
second, as if it had been unplugged and plugged back in. Most programs carry on by themselves. If one does not, start it again.

**A program did not move to the output I chose.** Windows only applies this choice when a program opens its next stream. Stop
the music and play it again, or start the program again.

**My headset sounds like a telephone.** A Bluetooth headset has two modes: good sound, or a microphone. As soon as a program opens
its microphone, everything plays in low quality. Use another microphone, and the sound stays good.

**Everything becomes quieter during a call.** That is a setting of Windows, for people who phone with their computer. The
diagnosis turns it off.

## The microphone

**Nobody hears me.** Look at the level in Rustudio while you speak.
- It moves: the program does not use this microphone. Choose it in the program, or choose *default device* there.
- It does not: the microphone is muted, by its own button or by Windows, or Windows keeps programs away from it.

**My voice sounds like it is under water.** There is too much noise reduction. Lower it, or choose *quick* instead of *precise*.
And turn off the noise reduction of the program you speak in: two in a row spoil a voice.

**The beginnings of words are cut.** The gate opens too late. Lower its threshold, or run the guided setup again in the usual
noise of your room.

**I hear myself late.** Listening to yourself takes the time of the microphone, of the processing and of the headphones.
Rustudio shows the total. The noise reduction counts for 30 ms of it, or 10 ms when it is set to *quick*. Bluetooth headphones
add a lot, and nothing can be done about it.

## Shortcuts

**A shortcut does nothing in a game.** A game that runs as administrator hides its keys from ordinary programs when they have to
be held down, such as push to talk. Start the game without administrator rights.

**The message on screen does not show.** Nothing can be drawn over a game in exclusive full screen. Choose *borderless window*
in the game.

## Going back to nothing

*Windows settings › Apps › Rustudio › Uninstall* gives every device back to Windows as it was. If the sound is still wrong, the
cause is elsewhere.

If Rustudio cannot be uninstalled any more, open a terminal as administrator:

```powershell
& "C:\Program Files\Rustudio\rustudio-engine.exe" uninstall
```
