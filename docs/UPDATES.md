# Installing, updating, removing

## For people

**Installing.** `Rustudio-Setup.exe` is Rustudio itself with its files attached. It asks Windows for the rights to install
in `C:\Program Files\Rustudio`, and takes about two seconds. No restart. `Rustudio-Setup.exe --silent` does it without a
window.

**Updating.** Once a day, Rustudio asks GitHub for the number of the last version. This can be turned off in the settings.
When there is a new one, its number appears at the top of the window and nothing else happens. You read what changes, you
click *Update*, and the window comes back a few seconds later. Your settings stay.

**Going back.** Older versions are on the [releases page](https://github.com/samirmedani/rustudio/releases). Remove
Rustudio, then install the one you want.

**Removing.** *Windows settings › Apps › Rustudio*. Every device gets back the effects it had before. Your settings stay
in `%LOCALAPPDATA%\Rustudio`, in case you come back: delete this folder if you do not intend to.

**Coming from Rustudio 6.** Its own updater installs version 7. The equalizer of your headphones and the gain of your
microphones can come along at the first start. Version 7 no longer controls the GoXLR Mini, the MK770, the R5 Ultra and
the C920: if you rely on that, keep [version 6.12](https://github.com/samirmedani/rustudio/releases/tag/v6.12.0).

## What is checked

Nothing is installed without a click, and nothing from anywhere but the releases of this repository.

1. The version comes from `api.github.com/repos/samirmedani/rustudio`. Drafts, previews and older versions are refused.
2. Every address, redirections included, has to be `https` and one of the four names GitHub uses. Certificates are those
   of Windows.
3. The size and the SHA-256 digest have to be the published ones. GitHub computes one digest, the release carries
   another: both have to agree.
4. The archive may only contain plain files, with no path, no link and a limited size.
5. Its `manifest.json` has to announce the expected version and the digest of each file.
6. The new version is installed next to the old one, then takes its place. The service has to answer, then the agent.
   If one does not, the previous version comes back with the window that was open, and says why.

The service does the work, in a folder where only administrators may write. The window only gives it a version number.

Each release also carries a [build attestation](https://docs.github.com/actions/security-guides/using-artifact-attestations):
it proves that the files were built by GitHub from the public code.

```sh
gh attestation verify Rustudio-Setup.exe --repo samirmedani/rustudio
```

## Publishing a version

1. Write its section in [CHANGELOG.md](../CHANGELOG.md): `## X.Y.Z — date`, one sentence that sums it up, then **Nouveau**,
   **Amélioré**, **Corrigé** with points of the form `- **Short title** : what changes for the person`. After `### English`,
   the same in English. Rustudio shows this text before and after the update.
2. Give `version` the same number in [Cargo.toml](../Cargo.toml), and run `python scripts/check.py`.
3. Push the tag `vX.Y.Z`.

GitHub Actions then builds the files, installs them on a fresh Windows, repairs them, updates from the last published
version, breaks an update on purpose to see the previous version come back, removes everything, and only then publishes.
After publication, a second Windows updates itself from the real release. If that fails, the release becomes a preview,
which Rustudio does not offer. Once the cause is known, and if the files are not at fault, run the workflow
*After publication* with the tag: the version is offered and tried again. Otherwise publish the next version.

To build the same files on your computer: `python scripts/package.py`.
