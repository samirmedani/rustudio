<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/logo-dark.svg">
    <img src="assets/brand/logo.svg" alt="Rustudio" width="280">
  </picture>
</p>

<p align="center">
  <strong>Le studio de son et de micro de Windows.</strong><br>
  Un curseur pour chaque programme, une voix nette avec n'importe quel micro, le bon son dans ton casque.<br>
  Gratuit, libre, sans compte.
</p>

<p align="center">
  <a href="https://github.com/samirmedani/rustudio/releases/latest/download/Rustudio-Setup.exe"><strong>Télécharger pour Windows 10 et 11</strong></a>
  &nbsp;·&nbsp; <a href="https://yatofix.com/rustudio">Site</a>
  &nbsp;·&nbsp; <a href="README.md">English</a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/pictures/mixer-dark-fr.png">
    <img src="docs/pictures/mixer-light-fr.png" alt="Le mixeur de Rustudio : une tranche pour le micro, une pour les jeux, les discussions, la musique et le reste, une pour la sortie, avec le niveau de chaque programme" width="900">
  </picture>
</p>

## Ce qu'il fait

**Mixe tes programmes.** Un curseur pour tes jeux, un pour tes discussions, un pour ta musique, et un pour chaque programme.
Une balance entre le jeu et les voix. La musique sur les enceintes et l'appel dans le casque, si tu veux.

**On t'entend toi, pas ta pièce.** Réduction du bruit par un réseau de neurones, porte de bruit, égaliseur, dé-esseur,
compresseur, niveau automatique et limiteur, avec n'importe quel micro. Parle une quinzaine de secondes : Rustudio mesure ta voix
et ta pièce, puis règle tout. Enregistre un essai et compare avant et après.

**Règle le son de chaque sortie.** Un égaliseur de dix bandes que tu dessines sur la courbe, avec le spectre derrière, et une
correction toute prête pour plus de 6 000 casques. Un niveau régulier pour le soir, la balance, le mono, un limiteur.

**Joue tes sons.** Une page de plaquettes, un raccourci pour chacune. Elles jouent dans ton casque et, si tu veux, dans ton vrai
micro : les autres les entendent, sans câble virtuel.

**Change tout d'un coup.** Un profil garde les volumes, la voix et les sorties. Appelle-le d'un clic, d'un raccourci, ou laisse un
jeu l'appeler.

**Sache pourquoi il n'y a pas de son.** Le diagnostic suit le chemin du son, dit ce qui cloche avec des mots simples, et répare.

<table>
  <tr>
    <td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/microphone-dark-fr.png"><img src="docs/pictures/microphone-light-fr.png" alt="La page du micro : la voix qui passe, son style, et chaque étape du traitement"></picture></td>
    <td width="50%"><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/outputs-dark-fr.png"><img src="docs/pictures/outputs-light-fr.png" alt="La page des sorties : un égaliseur de dix bandes dessiné sur sa courbe, avec la correction du casque"></picture></td>
  </tr>
  <tr>
    <td><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/sounds-dark-fr.png"><img src="docs/pictures/sounds-light-fr.png" alt="La page des sons : une grille de plaquettes et leurs raccourcis"></picture></td>
    <td><picture><source media="(prefers-color-scheme: dark)" srcset="docs/pictures/diagnosis-dark-fr.png"><img src="docs/pictures/diagnosis-light-fr.png" alt="Le diagnostic : ce qui a été trouvé, et un bouton pour l'arranger"></picture></td>
  </tr>
</table>

## Pourquoi un de plus

Parce que les bons demandent un compte, une marque de casque, un pilote, ou une après-midi.

- **Tout matériel.** USB, Bluetooth, jack, HDMI, quelle que soit la marque.
- **Rien à rebrancher.** Rustudio travaille dans le moteur audio de Windows. Tes programmes gardent les appareils qu'ils
  connaissent, et il n'y a aucun câble virtuel à choisir.
- **Il se fait oublier.** La fenêtre est un programme à part : ferme-la, et ce qui reste attend avec 0 % du processeur. Voir les
  [mesures](docs/BENCHMARKS.md).
- **Ta voix reste chez toi.** Tout se calcule sur ton ordinateur. Ni compte, ni télémétrie. La seule connexion va vers GitHub,
  pour savoir s'il existe une nouvelle version, et elle se coupe.

## Installer

1. Télécharge [Rustudio-Setup.exe](https://github.com/samirmedani/rustudio/releases/latest/download/Rustudio-Setup.exe) et ouvre-le.
2. Windows dit qu'il ne connaît pas ce programme : choisis *Informations complémentaires*, puis *Exécuter quand même*. Rustudio
   n'est pas encore signé, car un certificat coûte plusieurs centaines d'euros par an. Tu peux
   [vérifier d'où vient le fichier](docs/UPDATES.md#what-is-checked).
3. C'est tout. Ni redémarrage, ni pilote.

Les nouvelles versions te sont proposées dans la fenêtre, avec ce qu'elles changent. Rien ne s'installe sans ton clic. Pour
désinstaller : *Paramètres de Windows › Applications › Rustudio*. Chaque appareil retrouve les effets qu'il avait avant.

**Tu utilises une GoXLR Mini, un MK770, une R5 Ultra ou une C920 avec Rustudio 6 ?** La version 7 ne s'occupe plus que du son et ne
les pilote plus. Garde la [version 6.12](https://github.com/samirmedani/rustudio/releases/tag/v6.12.0).

## Bon à savoir

- Windows sur ARM n'est pas encore pris en charge.
- Un programme qui prend un appareil pour lui seul (le *mode exclusif* de certains lecteurs de musique) contourne tous les effets,
  Rustudio compris.
- Un égaliseur par sortie, pas un par programme : il faudrait un pilote pour les séparer.
- Smart App Control, sur les ordinateurs où il est activé, refuse les programmes qui ne sont pas signés.

Quelque chose ne va pas ? Les [discussions](https://github.com/samirmedani/rustudio/discussions) ou un
[ticket](https://github.com/samirmedani/rustudio/issues/new/choose), en français si tu préfères.

## Participer

Rustudio est écrit en Rust, du traitement du son jusqu'à la fenêtre. Le code et la documentation technique sont en anglais, pour que
chacun puisse les lire : [fonctionnement](docs/ARCHITECTURE.md), [contribuer](CONTRIBUTING.md), [essais](docs/TESTING.md),
[sécurité](SECURITY.md), [composants](THIRD-PARTY-NOTICES.md).

[Licence MIT](LICENSE). Tu peux l'utiliser, le modifier et le partager.
