# Versions 4 à 6

Rustudio pilotait alors des périphériques : GoXLR Mini, Cooler Master MK770, Attack Shark R5 Ultra, Logitech C920. Depuis
la 7.0.0, c'est un studio de son et de micro pour Windows : la suite est dans le [CHANGELOG](../../CHANGELOG.md).

## Après la 6.12.0, jamais publié

- **Réglage du micro**. Le volume, le préréglage et le test d’enregistrement sont accessibles dès l’ouverture de « Mon micro ». Pour la GoXLR, le gain du préampli et le retour direct sont aussi sur cette page.
- **Test du micro**. Enregistre huit secondes sur l’entrée sélectionnée, vérifie le pic de ta prise et lance la réécoute au casque d’un clic. Les filtres et les options du matériel se trouvent sous « Avancé ».
- **Animations plus fluides**. Sur les écrans rapides (240 Hz, 360 Hz), les transitions, le défilement et les vumètres gardent un rythme régulier au lieu d’alterner entre deux cadences.
- **Fini les clignotements**. Une page ou un onglet s’affiche dès le clic et apparaît en fondu, sans assombrir d’abord toute la fenêtre. La fenêtre ne pâlit plus à l’ouverture ni quand tu la ranges dans la barre des tâches.
- **Déplacement de la fenêtre**. Glisser ou redimensionner Rustudio ne provoque plus d’à-coups : sa place est enregistrée une fois la fenêtre posée.
- **Journal de l’appli**. Si l’affichage se fige ou plante, Rustudio le note dans `appli.log` (dossier `%LOCALAPPDATA%\Rustudio`), pour comprendre la panne.

## 6.12.0 (28 novembre 2026)

Rustudio 6.12.0 permet de retrouver tes réglages selon l’application ouverte et rend les pages de tes appareils plus faciles à utiliser.

**Nouveau**

- **Profils par application**. Dans « Profils », associe les filtres du micro, l’égaliseur du casque et l’effet lumineux du MK770 à une application Windows. Rustudio applique ces réglages quand elle passe au premier plan.
- **Profils caméra**. Choisis la résolution de l’aperçu et enregistre les réglages d’image et de cadrage depuis la page de ta C920. Associe tes réglages d’image à une application, comme OBS ou Discord.

**Amélioré**

- **Navigation**. Les pages et les onglets apparaissent en fondu et les sous-menus se replient progressivement. Les pages utilisent des marges communes qui s’adaptent à la fenêtre. Micro, Casque et Caméra ont leurs propres accès directs.
- **Mon micro**. Retrouve l’entrée, les filtres, les préréglages et l’écoute dans quatre onglets. Chaque filtre a sa ligne. La page indique le préréglage actif ou en cours d’envoi.
- **Écoute et analyse du micro**. Compare la même prise brute et filtrée à volume égal. Les préréglages adaptés à ta voix limitent la remontée du souffle, et le bilan signale plus clairement la saturation et le ronflement.
- **Retour casque GoXLR**. Il démarre à 5 %, se règle au curseur et continue quand tu passes de « Mon micro » au Mixeur. Rustudio le réduit ou le coupe si un sifflement fort persiste.
- **Éclairage du MK770**. Peins plusieurs touches d’un geste, prélève une couleur, crée un dégradé et compare avec le motif enregistré. L’aperçu suit les curseurs de luminosité et de vitesse.
- **Macros du MK770**. L’éditeur, les macros enregistrées et les affectations du clavier ont chacun leur onglet.
- **Diagnostic GoXLR Mini**. Le verdict et les points à vérifier sont visibles en premier. Les mesures et le rapport restent accessibles dans « Détails et outils ».
- **Interface**. Le thème sombre est plus foncé, les curseurs suivent le pointeur et l’état du micro s’affiche brièvement en bas à droite.

**Corrigé**

- **Préréglages GoXLR en direct**. Le dernier choix est pris en compte même après plusieurs clics rapides. Choisir un préréglage quitte la comparaison « Voix brute ».
- **Antibruit sur le bon micro**. La suppression du bruit suit l’entrée sélectionnée. La confirmation affiche le nom du micro avant d’appliquer le changement.
- **Logitech C920**. L’aperçu démarre sur demande. Rustudio écarte le mode 2304 × 1536 qui peut bloquer la caméra, et la sélection du voyant clignotant envoie la commande attendue.
- **Mixeur**. La mention « Son de Windows et appels » tient sous le nom de la voie. Le curseur garde sa place.

## 6.11.0 (28 novembre 2026)

Rustudio 6.11.0 te permet de régler la dynamique de ton micro Windows dans la page **Mon micro**.

**Nouveau**

- **Un seul espace Micro**. Choisis ton entrée dans « Mon micro ». La GoXLR Mini affiche ses réglages matériels et son assistant. Les micros USB, casques et webcams affichent leurs effets Windows dans la même page.
- **Dynamique de la voix**. Le noise gate atténue les pauses, le compresseur réduit les écarts de volume et le limiteur retient les crêtes. Les indicateurs montrent la réduction appliquée pendant que ton micro sert.
- **Préréglage Streamer**. Applique un point de départ pour les appels. Tu peux ajuster chaque effet et conserver tes réglages pour ce micro.
- **Effet micro Rustudio**. Tu peux brancher le traitement sur une entrée Windows compatible ou le retirer depuis la même page. La réduction du bruit par IA se règle séparément.

## 6.10.0 (28 novembre 2026)

Rustudio 6.10.0 ajoute le module Micro : règle n’importe quel micro de ton PC (USB, jack, micro-casque ou webcam) depuis une seule page, pour toutes tes applis à la fois.

**Nouveau**
- **Module Micro pour tous tes micros** : choisis ton micro, vois son niveau en direct, règle son volume dans Windows, coupe-le ou fais-en le micro de Windows pour tes applis et tes appels en un clic.
- **Ta voix réglée une fois pour toutes** : coupe-bas contre les grondements, gain et égaliseur 5 bandes (graves, bas-médiums, médiums, présence, air) avec cinq préréglages (Naturel, Voix chaude, Radio, Clair, Adoucir). Discord, OBS et tes jeux reçoivent la même voix, sans logiciel à garder ouvert.
- **Suppression du bruit sur n’importe quel micro** : active l’anti-bruit par IA, le même filtre qu’OBS, directement sur le micro affiché.
- **Te réécouter** : enregistre quelques secondes telles que tes applis les reçoivent, puis réécoute-toi pour comparer tes réglages.

## 6.9.0 (27 novembre 2026)

Rustudio 6.9.0 transforme l’assistant micro en véritable espace studio pleine page (avec réglages complets, retour casque fiable et annulation intégrale) et réorganise toute la page Logitech C920 autour d’un aperçu vidéo en temps réel.

**Nouveau**
- **Aperçu vidéo en temps réel pour la Logitech C920** : vois l’image de ta webcam évoluer en direct pendant que tu règles la luminosité, le contraste, la saturation, la balance des blancs, l’exposition, la mise au point ou le zoom, avec bouton pause et miroir local. L’aperçu n’ouvre jamais le micro de la webcam et libère instantanément la caméra pour OBS ou Discord dès que tu quittes la page.
- **Espace Studio Micro pleine page** : l’assistant « Régler mon micro » s’ouvre désormais en grand directement dans la page Micro (plus de fenêtre tronquée), avec vumètres DSP en direct (Noise Gate, Compresseur, De-esser, Limiteur), bascule instantanée Voix brute / Son traité et réglages complets à chaque étape (Noise Gate attaque et relâchement, égaliseur 6 bandes à faders verticaux avec fréquences réglables et courbe visuelle, compresseur complet à 5 réglages).
- **Annulation et restauration complète** : clique sur « Annuler et restaurer » à tout moment ou à la fin de l’assistant micro pour retrouver exactement tous tes réglages d’avant et couper le retour casque.

**Amélioré**
- **Page Logitech C920 réorganisée** : fin des pages dispersées et des longs blocs empilés. L’aperçu en direct, les préréglages en un clic et « Garder mes réglages » restent visibles à gauche pendant que tu navigues entre trois onglets clairs à droite (Image et couleur, Optique et cadrage, Appareil et LED), avec envoi fluide sans perte lors des glissements rapides.
- **Son plus doux et naturel sur les micros statiques brillants** : le calibrage et le profil Radio FM adoucissent les aigus sur les micros brillants (comme le RØDE NT1-A), évitent toute bosse grave près du coupe-bas et ne forcent plus l’IA anti-bruit sans ton choix.

**Corrigé**
- **Boutons Terminer et Annuler toujours actifs** : l’assistant micro ne déborde plus hors de l’écran, ne bloque plus la barre d’état et coupe systématiquement le retour micro et la comparaison Avant / Après en terminant ou en annulant.
- **Fin du retour micro bloqué dans le casque** : l’écoute en direct est synchronisée avec l’état réel du moteur et sérialisée pour qu’un arrêt coupe ta voix immédiatement, sans jamais laisser le retour actif par erreur.

## 6.8.0 (27 novembre 2026)

Rustudio 6.8.0 accueille la webcam Logitech C920, fiabilise l’onboarding micro et la suppression du bruit par IA, et gagne en stabilité sur l’appli comme sur le firmware Rustudio.

**Nouveau**
- **Webcam Logitech C920** : règle ta C920 directement dans Rustudio, même pendant que OBS ou Discord utilisent l’image, sans toucher à son micro. Ajuste l’image et les couleurs (luminosité, contraste, saturation, netteté, balance des blancs, anti-scintillement 50/60 Hz), l’optique et le cadrage (exposition, fluidité 30 ips en basse lumière, mise au point, zoom, panoramique et inclinaison) ainsi que le voyant lumineux.
- **Préréglages et maintien « Garder mes réglages »** : applique en un clic les profils Studio / Stream, Faible lumière, Naturel ou Cinéma, puis active « Garder mes réglages » pour que Rustudio rétablisse automatiquement tes réglages si Windows, OBS, Discord ou une sortie de veille les réinitialisent.

**Amélioré**
- **Appli plus légère au quotidien** : Rustudio consomme nettement moins de processeur quand tu n’es pas sur la page Audio, limite les accès disque inutiles et garde le suivi des applis et des périphériques réactif sans ralentir le PC.
- **Analyse vocale et profil Radio FM affinés** : l’analyse de ta voix est plus rapide, évite la saturation sur les gains forts et conserve la chaleur des graves du profil Radio FM même avec un micro brillant.

**Corrigé**
- **Onboarding micro plus fiable** : l’intensité de l’effet Radio FM s’applique désormais toujours en entier, l’égaliseur à 4 curseurs ajuste chaque bande sans écraser les médiums, la réécoute Avant / Après reste propre même si ton micro n’est pas en 48 kHz et l’annulation d’une mesure s’arrête nettement.
- **Suppression du bruit par IA pendant la mesure** : Rustudio met automatiquement en pause l’anti-bruit IA et coupe le retour micro pendant la prise d’empreinte vocale, puis rétablit ton réglage dès la fin ou en cas d’annulation.
- **Retour micro dans la barre des tâches** : le bouton « Couper le retour » près de l’horloge reflète toujours fidèlement l’état réel du retour casque.
- **Diagnostic et stabilité du firmware Rustudio** : fermer une appli ou couper une vidéo ne fait plus apparaître de faux paquets perdus, le démarrage de la capture micro est plus propre et tes volumes comme tes réglages de voix restent conservés après une veille ou une reprise USB.

## 6.7.0 (26 novembre 2026)

Rustudio 6.7.0 ajoute un parcours guidé pas à pas en 8 étapes pour régler ton micro de A à Z et introduit le profil Radio FM pour obtenir un vrai son d’antenne (style Skyrock).

**Nouveau**
- **Onboarding micro pas à pas en 8 étapes** : laisse-toi guider du placement du micro jusqu’au comparateur final Avant / Après, avec des explications simples sans jargon à chaque écran (micro et placement, mesure de 25 secondes, bilan vocal et gain, anti-bruit IA et noise gate, égaliseur en 4 curseurs humains, effet Radio FM, comparateur et conseils Discord / OBS).
- **Profil Radio FM (style Skyrock)** : un nouveau préréglage calculé sur ta propre voix qui combine chaleur radio dans les graves, creux anti-carton dans les médiums, présence percutante, compression dense 5,6:1, de-esser renforcé et limiteur anti-saturation.

**Amélioré**
- **Réécoute Avant / Après à chaque étape** : compare instantanément ta voix brute enregistrée avec tes réglages en cours pendant que tu ajustes l’anti-bruit, le timbre et la compression radio.
- **Navigation libre entre les étapes** : clique sur n’importe quelle étape de la barre supérieure ou conserve ta dernière mesure vocale pour affiner un réglage sans tout recommencer.

## 6.6.1 (26 novembre 2026)

Rustudio 6.6.1 passe l’audio du firmware Rustudio en 24 bits / 48 kHz de bout en bout, supprime le souffle sur les silences et élimine les crépitements.

**Amélioré**
- **Audio 24 bits / 48 kHz sur les cinq sorties** : les sorties Windows du firmware Rustudio passent automatiquement en 24 bits / 48 kHz et la latence cible est divisée par deux (10,7 ms), sans souffle numérique lorsque la musique s’arrête.
- **Test audio exclusif compatible 24 bits** : le diagnostic des voies reconnaît aussi le format 24 bits compacté du firmware Rustudio.

**Corrigé**
- **Fin des crépitements et des répétitions en fin de flux** : la boucle USB traite les paquets audio avant le mixage, découpe le traitement en demi-blocs et laisse le rattrapage continu absorber les micro-écarts sans jamais répéter d’échantillon.

## 6.6.0 — 25 novembre 2026

Rustudio 6.6.0 épure toute l’interface, refait l’assistant micro de A à Z avec suppression du bruit par IA, ajoute le réglage d’intensité des styles casque et stabilise le son du firmware Rustudio.

**Nouveau**
- **Suppression du bruit du micro par IA** : RNNoise (le module d’OBS) se branche sur l’entrée de n’importe quel micro Windows via Equalizer APO, avec intensité et maintien des fins de mots réglables. La page Micro indique sur quel micro elle est active et permet de la retirer.
- **Assistant « Régler mon micro » de A à Z** : choisis ton modèle de micro, suis la mesure guidée seconde par seconde (silence, trois phrases, phrase forte), puis ajuste le gain, le noise gate et les sons proposés à l’oreille sur ta propre prise.
- **Intensité des styles du casque** : un seul style Basses et une jauge d’intensité de 0 à 200 % retenue pour chaque style, qui s’entend pendant le glissement (avec flèche pour revenir à 100 %).
- **Carte Equalizer APO complète** : vois si Equalizer APO est installé et sur quelles sorties il agit, branche-le, débranche-le ou désinstalle-le depuis la page Casque.
- **Panneau de performances visuel** : clique sur la barre d’état pour voir les jauges CPU, mémoire et moteur avec 60 secondes d’historique.
- **Traitement de la voix dans le firmware Rustudio** : coupe-bas, noise gate, égaliseur 6 bandes, compresseur, de-esser et limiteur tournent directement dans la GoXLR Mini, avec les mêmes réglages que sur le firmware officiel.

**Amélioré**
- **Interface épurée** : fin des cadres superflus et des pilules, barre latérale repliable sur l’appareil ouvert, page Micro en trois onglets avec graphique de voix pleine largeur, Diagnostic avec verdict et points à corriger en tête, et fenêtres de confirmation plus claires.
- **Fenêtre rangée près de l’horloge** : la croix range Rustudio dans la barre des tâches au lieu de le fermer, et la fenêtre retrouve toujours sa position et son écran à la réouverture.
- **Batterie de la souris en direct** : la R5 Ultra met à jour sa charge toutes les 2 secondes, détecte le branchement du câble et affiche « Chargée » une fois pleine.
- **Firmware Rustudio sans crépitement** : rattrapage continu de la dérive d’horloge sans saut d’échantillon, fondu propre en fin de flux et compteurs Diagnostic agrégés sur les cinq sorties.

**Corrigé**
- **Retour micro toujours maîtrisé** : « M’écouter en direct » fonctionne par bail de 20 secondes renouvelé par l’appli ; si elle se ferme ou plante, le retour se coupe seul. Tant que tu t’entends, un bandeau et un bouton « Couper le retour » restent visibles sur toutes les pages et dans le menu près de l’horloge.
- **Égaliseur casque sur la sortie par défaut** : les styles suivent automatiquement ta sortie Windows par défaut et ne visent jamais le micro qui porte le même nom.
- **Voyants de la GoXLR sous firmware Rustudio** : les couleurs s’affichent dans le bon ordre rouge-vert-bleu.

## 6.5.0 — 23 novembre 2026

Rustudio 6.5.0 envoie chaque appli sur sa voie, revoit la page Casque et le thème sombre, et pilote complètement la GoXLR Mini qui utilise le firmware Rustudio expérimental.

**Nouveau**
- **Chaque appli sur sa voie** : Rustudio envoie Discord et les autres applis de discussion vers Chat, Spotify et les lecteurs de musique vers Musique, et tes jeux vers Jeu, dans les réglages de son de Windows. Une sortie que tu as déjà choisie pour une appli est gardée, sauf si elle vise un périphérique débranché. Réglable dans Réglages.
- **Page Casque plus compacte** : l’égaliseur, le choix du casque et la pause en live tiennent sur une ligne, les styles de son sont des pastilles, et toute la page tient sur un écran.
- **Thème sombre plus noir** : fond presque noir, cartes et filets plus discrets.
- **Mixeur plus compact** : faders moins hauts, les autres voies restent visibles sans faire défiler.
- **Firmware Rustudio expérimental : mixeur complet** : Rustudio pilote les faders, les boutons, les voyants, les volumes, les coupures, le gain du micro et le retour micro quand tu l’actives. Windows voit cinq sorties séparées, Système, Jeu, Chat, Musique et Samples, et chaque fader règle la sienne. Les styles de son s’appliquent à chacune.
- **Firmware Rustudio expérimental : interface adaptée** : les réglages qui n’existent pas avec ce firmware (traitements et préréglages de voix, effets, sampler, prises Line In et Console, sorties Stream et Sampler) sont masqués. Le Diagnostic montre ses compteurs : paquets perdus, échantillons corrigés et boucle la plus longue. Le test du micro, l’empreinte vocale et le réglage des périphériques Windows reconnaissent ses sorties et son micro.

**Corrigé**
- **Gain automatique et empreinte vocale plus fiables** : si la lecture du niveau du micro prend du retard, Rustudio ignore les mesures périmées au lieu de compter plusieurs fois la même. Le gain calculé reflète ta voix du moment.

## 6.4.2 — 23 novembre 2026

**Nouveau**
- **Firmware de secours signalé** : si ta GoXLR Mini démarre sur son firmware de secours (Golden) parce que son firmware officiel ne s’est pas lancé, Rustudio l’affiche en orange sur sa carte et sur ses pages pour que tu le réinstalles.
- **Détails du moteur** : clique sur le résumé des performances dans la barre du bas pour voir le mode du moteur, sa version et son temps de réponse.

**Corrigé**
- **Arrêt du service Rustudio** : Windows voit tout de suite que le service s’arrête. Le gestionnaire de services et les scripts qui l’arrêtent ne signalent plus d’échec quand l’arrêt prend quelques secondes.
- **GoXLR Mini sous firmware Rustudio** : la carte indique que la Mini est connectée en USB Audio et ouvre Son Windows pour accéder au micro et au casque.

## 6.4.1 — 22 novembre 2026

Rustudio 6.4.1 corrige l’affichage de la page Casque et adapte les réglages aux fenêtres en demi-écran.

**Corrigé**
- **Cartes de la page Casque** : la carte « Style de son » s’affiche sous les réglages du casque sans les recouvrir.
- **Fenêtre en demi-écran** : les cartes des réglages, les boutons et les aperçus s’adaptent à la place disponible.

## 6.4.0 — 21 novembre 2026

Rustudio 6.4.0 affiche le son de Windows en direct avec son spectre, ajoute un éditeur de macros pour le MK770, encore expérimental, et rend l’appli plus légère.

**Nouveau**
- **Son Windows en direct** : vois le niveau de chaque entrée et sortie, puis sélectionne une source pour afficher son spectre audio. Des explications et un guide Windows, Discord et OBS t’aident à choisir les bonnes voies.
- **Macros du MK770 (expérimental)** : crée et modifie tes séquences de touches, règle leurs délais et leur répétition, conserve-les sur ton PC ou partage-les en JSON. L’envoi dans les 12 emplacements du clavier et sa relecture passent par le câble USB. Cette fonction n’a pas encore été validée sur un vrai clavier : garde une copie de tes macros avant de les envoyer.

**Amélioré**
- **Logo animé au survol** : l’icône se soulève légèrement avec un halo discret, puis revient doucement à sa place.
- **Aide et GitHub accessibles** : retrouve l’aide en bas de la barre latérale et ouvre le projet GitHub pour lui ajouter une étoile.
- **Rustudio plus léger** : faire défiler une page demande jusqu’à trois fois moins de processeur, en particulier la page Micro, et l’appli ne se redessine plus au rythme maximal des écrans 144 Hz ou 360 Hz.
- **Vumètre du micro fluide** : le niveau d’entrée monte et redescend en douceur au lieu d’avancer par à-coups.
- **Aperçus des effets du clavier plus sobres** : les petites animations des effets lumineux consomment bien moins.

**Corrigé**
- **Listes déroulantes toujours visibles** : en bas d’une page ou dans une petite fenêtre, la liste s’ouvre vers le haut quand la place manque en bas, et la molette la fait défiler sans bouger la page.
- **Longues listes lisibles** : la liste des micros défile au lieu d’écraser ses lignes.
- **Conseils du micro dans leur carte** : sous le niveau d’entrée, les conseils reviennent à la ligne au lieu de déborder sur la carte voisine.

## 6.3.3 — 21 novembre 2026

Rustudio 6.3.3 libère la barre latérale avec une barre d’état qui note tes mesures, rend le défilement plus doux et rouvre l’appli après chaque mise à jour.

**Nouveau**
- **Barre d’état** : l’état du moteur, les mesures de l’appli et la version s’affichent dans une barre en bas de la fenêtre. La barre latérale garde toute sa hauteur pour tes appareils.
- **Mesures notées** : le CPU, la mémoire et la réponse du moteur reçoivent une note en couleur (Excellent, Bon, Moyen, Élevé). Passe la souris dessus pour savoir ce que chaque valeur veut dire pour ton PC.

**Amélioré**
- **Défilement doux** : à la molette, la page glisse jusqu’à sa nouvelle position au lieu de sauter.
- **Menus des appareils repliables** : la flèche à côté du nom, ou un nouveau clic sur le nom, replie ou déplie les pages d’un appareil.
- **Batterie de la souris** : un nouveau dessin plus lisible dans la barre latérale, qui passe à l’orange puis au rouge quand la charge baisse et affiche un éclair pendant la recharge.

**Corrigé**
- **Réouverture après une mise à jour** : Rustudio rouvre bien sa fenêtre une fois la nouvelle version installée, même si tu l’avais fermée pendant l’installation.
- **Mise à jour plus réactive** : le téléchargement s’affiche dès le clic sur « Mettre à jour », puis chaque étape suit l’installation en direct.

## 6.3.2 — 21 novembre 2026

Rustudio 6.3.2 rend les cartes et les menus plus lisibles et affiche les mesures de l’appli en direct.

**Nouveau**
- **Mesures en direct** : retrouve le CPU et la mémoire utilisés par l’application ainsi que le temps de réponse du moteur, en bas de la barre latérale.

**Amélioré**
- **Sous-menus des appareils** : le MK770 et la R5 Ultra ont leurs propres rubriques dans la barre latérale, comme la GoXLR Mini. Tu accèdes directement à chaque groupe de réglages sans faire défiler une longue page.
- **Sélection dans les sous-menus** : la page ouverte se repère à son fond teinté et à sa coche.
- **Mode Windows ou macOS du clavier** : le raccourci et un bouton d’aide expliquent comment vérifier le mode du MK770 et revenir à Windows.
- **Couleurs personnalisées du clavier** : choisis une nuance dans le sélecteur, ajuste le rouge, le vert et le bleu ou saisis un code hexadécimal, pour l’effet et le pinceau par touche.
- **Batterie de la souris** : son niveau et son pourcentage sont visibles directement dans la barre latérale.

**Corrigé**
- **Cartes lisibles** : les descriptions et les étiquettes restent entièrement visibles ; le nombre de colonnes s’adapte à la largeur de la fenêtre et au nombre d’appareils.
- **Modules** : les cartes se répartissent sur des rangées équilibrées selon la largeur de la fenêtre, avec la catégorie sur chaque carte et des filtres toujours accessibles.
- **Navigation et mixeur** : une seule page est surlignée dans la barre latérale et le repère de position reste dans le fader.
- **Menu GoXLR toujours accessible** : ses pages restent visibles quand tu passes à la souris, au clavier ou à une autre rubrique.

## 6.3.1 — 14 novembre 2026

Rustudio 6.3.1 se rouvre tout seul après une mise à jour et rend la navigation entre tes appareils plus simple.

**Corrigé**
- **Réouverture après une mise à jour** : si Rustudio ne se relance pas de lui-même, l’installation le rouvre dans ta session.

**Amélioré**
- **Tous tes appareils dans la barre latérale** : GoXLR Mini, souris et clavier sont toujours listés, avec leur état ; les pages de l’appareil ouvert s’affichent dessous.
- **Mes appareils** : des cartes de même taille, alignées sur une grille.
- **Modules** : rangés par catégorie (interfaces audio, claviers, souris…), avec un filtre « Livrés » ou « À contribuer ».
- **Mon clavier** : chaque effet montre un aperçu animé dans ses couleurs, la fiche technique et les raccourcis Fn du MK770 sont à droite.

## 6.3.0 — 14 novembre 2026

Rustudio 6.3.0 pilote le clavier Cooler Master MK770 branché en USB.

**Nouveau**
- **Mon clavier** : une page pour le MK770, avec son état de connexion et l’effet affiché en direct.
- **17 effets lumineux** : couleur fixe, vague arc-en-ciel, respiration, ondulation, boule de feu… d’un clic, chacun avec son nom.
- **Réglages de l’effet** : luminosité, vitesse, sens de la vague et couleur, comme avec les touches Fn du clavier.
- **Couleur par touche** : le clavier est dessiné à l’écran ; tu peins les touches, puis « Appliquer au clavier ».

Le récepteur 2,4 GHz et le Bluetooth du MK770 ne sont pas encore pris en charge.

## 6.2.2 — 13 novembre 2026

Rustudio 6.2.2 te montre toute la mise à jour, des nouveautés jusqu’au redémarrage.

**Nouveau**
- **Fenêtre de mise à jour** : le bouton en bas à gauche ouvre d’abord les nouveautés, en rubriques claires (Nouveau, Amélioré, Corrigé), avec une carte par version à rattraper. L’installation ne démarre qu’avec « Mettre à jour ».
- **Installation pas à pas** : Téléchargement, Vérification, Installation et Redémarrage s’affichent tour à tour, avec « Annuler » tant que rien n’est remplacé. En cas d’échec, la raison, « Réessayer » et la page de la release.
- **Mise à jour confirmée** : après le redémarrage, Rustudio rouvre la fenêtre sur « Rustudio 6.2.2 est installé. » et ses nouveautés, même hors ligne.
- **Nouveautés de cette version** : page Versions, pour relire à tout moment ce qu’apporte la version installée.

**Amélioré**
- **Recherche d’une mise à jour** : un message dit tout de suite si Rustudio est à jour, hors ligne ou limité par GitHub.

## 6.2.1 — 12 novembre 2026

Rustudio 6.2.1 mesure la latence de ta GoXLR, en direct et pour de vrai.

**Nouveau**
- **Latence en direct** : page Diagnostic, la carte « Latence » montre le temps de réponse de la GoXLR aux réglages et le cycle audio de Windows, mis à jour chaque seconde tant que la page est ouverte.
- **Mesurer la latence réelle** : le bouton « Mesurer » joue trois sons aigus très courts, envoyés seulement vers le Stream Mix, et chronomètre leur aller-retour entre le PC et la GoXLR : aller, retour et total, avec un avis simple sur le résultat.

## 6.2.0

- **Thème sombre.** Rustudio suit le mode clair ou sombre de Windows, et change tout de suite quand Windows change. Dans Réglages › Apparence, tu peux aussi imposer Clair ou Sombre.
- **Niveau du micro en direct.** Page Micro, sous le gain : une barre montre ta voix en temps réel et te dit si le niveau est bon, trop faible ou trop fort. La mesure s'arrête dès que tu quittes la page.
- **Mes appareils d'un coup d'œil.** Chaque carte affiche l'essentiel en direct : micro actif ou coupé et scène en cours pour la GoXLR Mini, batterie pour la R5 Ultra.
- **Raccourci clavier du micro.** Dans Réglages, choisis une combinaison (Ctrl + Alt + M, F13, Pause…) pour couper ou rétablir le micro depuis n'importe quelle appli. Aucun raccourci n'est actif tant que tu n'en choisis pas un.
- **Diagnostic audio :** le test en boucle reconnaît aussi « Stream Mix 1 », le nom donné à « Broadcast Stream Mix » par le pilote GoXLR 5.68. Les anciens noms restent pris en charge.
- **Diagnostic sans programme lancé :** Rustudio lit le journal Windows des coupures du son directement, sans démarrer d'outil externe à chaque ouverture ou actualisation de la page.
- **Mémoire noyau de Windows :** le diagnostic affiche la mémoire que Windows retient pour lui-même. Quand elle est anormalement haute, il explique que les micro-coupures peuvent venir de Windows et non de la GoXLR, et qu'un redémarrage du PC la remet à zéro.

## 6.1.4

- **Bouton de mise à jour stable :** le bloc en bas à gauche garde la même hauteur quand une version arrive, se télécharge ou s'installe ; plus rien ne se décale au-dessus.
- **Diagnostic :** il se lit dès l'ouverture de la page, et les vérifications du routage ont des titres et des explications en clair (au lieu de « chat-loop »…).
- **Mixeur :** le sous-titre de chaque fader n'est plus coupé.

## 6.1.3

- **Finitions vérifiées page par page :** la confirmation d'un profil s'ouvre par-dessus la page, les numéros de version ne se coupent plus, les sous-titres des faders sont plus courts, les tuiles de thème ont la même hauteur, les boutons « Copier » ont la bonne icône et l'aide de la souris ne parle plus de bouton Enregistrer.
- **Code nettoyé :** plus aucun avertissement du compilateur ni de clippy.

## 6.1.2

- **Plus rien ne décale la page :** les messages après une action (« Enregistré », erreur, profil appliqué, mise à jour…) s'affichent en notification flottante en bas de la fenêtre et s'effacent seuls. Les demandes de confirmation s'ouvrent par-dessus la page au lieu de s'insérer en haut. Valable sur toutes les pages : GoXLR, profils, réglages, versions, son Windows.

## 6.1.1

- **Souris sans friction :** chaque réglage s'enregistre tout seul dès que tu le changes, sans bouton Enregistrer. Le bandeau orange « modifications non enregistrées » qui décalait la page a disparu ; l'état (« Enregistrement… », « Enregistré ») s'affiche discrètement en haut, sans rien déplacer.

## 6.1.0

- **Nouveau design de toutes les pages :** cartes, listes, tuiles et réglages suivent les mêmes règles partout. Plus de boutons isolés seuls sur une ligne ni de texte qui déborde.
- **Mises à jour en bas à gauche :** un seul bouton cherche et installe. La liste des versions est plus compacte et le retour à une version précédente apparaît au survol.
- **Faders :** nouveau dessin au sommet arrondi. Le nom et l’usage de chaque voie tiennent sur une ligne.
- **Voies expliquées simplement :** les sons de ton PC, les prises de la GoXLR et ce que tu entends sont regroupés et décrits.
- **Égaliseurs :** curseurs verticaux. Sur l’égaliseur du micro, la fréquence et ses flèches sont regroupées sous chaque bande.
- **Navigation :** bouton Retour (et bouton précédent de la souris) ; ouvrir les profils ne fait plus perdre la page de la GoXLR ; transitions entre les pages.

## 6.0.3

- **Mise à jour :** Rustudio rouvre sa fenêtre tout seul une fois la mise à jour installée, au lieu de rester caché près de l’horloge.

## 6.0.2

- **Boutons de la fenêtre réparés.** Réduire, agrandir et fermer répondent de nouveau : la zone qui sert à déplacer la fenêtre passait sous les trois boutons et prenait leurs clics.

## 6.0.1

- **Animations au survol.** Boutons, cartes, menus, listes, interrupteurs et faders réagissent quand la souris passe dessus : les cartes d’appareil se soulèvent avec un contour bleu, les boutons s’éclaircissent, les faders s’entourent de leur couleur et les curseurs grossissent légèrement. Chaque transition glisse en douceur, à l’aller comme au retour. Les cartes d’appareil et Son Windows s’ouvrent d’un clic n’importe où.
- **Nouveau look et nouveau logo.** Une interface claire et épurée : fond lumineux, cartes en verre, grands titres, faders colorés et barre latérale qui ouvre l’espace de chaque appareil. Le logo est redessiné en vectoriel (trois curseurs de mixeur sur un dégradé bleu-violet).
- **Panneau près de l’horloge.** Un clic sur l’icône ouvre un panneau : état de la GoXLR, micro, scènes, mixeur, reconnexion et démarrage avec Windows. Le clic droit garde le menu complet. La bulle du micro passe au même style clair.
- **Rustudio devient une appli native, écrite en Rust avec GPUI.** Plus de WebView2 ni d’interface web dans l’appli : la fenêtre s’ouvre plus vite, consomme moins de mémoire et les faders suivent la souris sans latence. Le moteur, tes réglages et tes profils restent les mêmes.
- **Mes appareils** détecte les modules tout seul et ouvre le mixeur de la GoXLR Mini ou les réglages de la R5 Ultra. Le Son Windows liste les entrées et sorties actives, celles utilisées par défaut et les problèmes repérés.
- **Toutes les pages GoXLR** : mixeur, routage, scènes et scènes automatiques, éclairage, micro (empreinte vocale, réécoute, graphique avant/après), casque et diagnostic (test d’écho compris).
- **R5 Ultra** : batterie et connexion, paliers X/Y, fréquence, hauteur de décrochage, anti-double clic, veille et options du capteur. Les changements restent en brouillon jusqu’à Enregistrer, puis sont relus sur la souris.
- **Profils du mixeur** à enregistrer, appliquer, exporter et importer en JSON, et **Réglages** pour exporter ou importer toute la configuration.
- **Versions** : mises à jour et retour à une version publiée depuis l’appli, avec les mêmes contrôles qu’avant (source GitHub, taille et SHA-256, retour automatique en cas d’échec).

## 5.6.14

- **Empreinte vocale.** Page Micro › « Créer mon empreinte » : en trente secondes, un court silence, un texte à lire puis une phrase plus forte. Rustudio mesure ta voix : sa hauteur, son timbre, tes sifflantes, les « p » et « b » qui soufflent dans le micro, le bruit et l’écho de ta pièce, ta marge avant saturation. Il cale ton gain, puis calcule chaque préréglage sur mesure. L’enregistrement est analysé sur ton PC puis oublié : seule l’analyse est gardée.
- **Préréglages sur mesure.** Léger, Studio, Broadcast, Stream, Podcast et Anti-clavier se recalculent sur ta voix et ton micro : les six bandes de l’égaliseur, fréquences comprises, le de-esser, le noise gate et le compresseur. Un graphique montre ta voix avant et après, chaque réglage est expliqué, et « Écouter et comparer » bascule en direct entre ta voix traitée et ta voix brute.
- **Ton micro.** Choisis ton modèle : RØDE NT1-A, NT1 (5ᵉ génération) ou PodMic, Audio-Technica AT2020, Shure SM7B ou SM58, ou un micro générique. Rustudio règle le type (48 V pour un micro statique), part du bon gain, donne les bons gestes de placement et tient compte des défauts connus du micro, comme les aigus brillants du NT1-A.
- **Égaliseur du micro plus précis.** Chaque bande peut changer de fréquence dans sa plage. La courbe affichée suit le comportement réel de l’égaliseur de la GoXLR Mini, mesuré sur l’appareil.
- « Radio » s’appelle maintenant « Broadcast », et « Anti-bruit » « Anti-clavier ». Ta voix reste naturelle par défaut : aucun traitement ne s’allume sans ton choix.

## 5.6.13

- **Casque : deux nouveaux styles.** « Basses ++ » pousse les basses à fond, façon club (environ deux fois plus marqué que « Basses + ») ; « Rap / Hip-hop » donne des sub-basses rondes et garde les voix en avant.
- **Modes dédiés au Sennheiser HD 560S.** Quand ce casque est choisi, la page Casque propose cinq modes réglés pour lui, par-dessus sa correction : Impact, Compétitif, Immersion, Chaleureux et Détente.
- Aucun style tout prêt ne pousse la courbe au point de faire grésiller le casque, quelle que soit la correction choisie.
- Page Casque réorganisée : le réglage fin passe sous les options, les styles ont toute la colonne de droite et tes profils leur propre rubrique (« Créer un profil »). Les cartes de styles et de préréglages du micro s’alignent en haut, même quand leurs descriptions n’ont pas la même longueur.

## 5.6.12

- **Historique des versions.** Clique sur le numéro de version en bas à gauche, ou menu ⋯ › Historique des versions : les nouveautés de chaque version, les trois plus récentes dépliées. Hors ligne, les notes intégrées à ta version restent lisibles.
- **Revenir à une version précédente.** Si une mise à jour te gêne, « Revenir à cette version » réinstalle une version publiée plus ancienne (5.0.0 ou plus récente), après confirmation. Mêmes vérifications qu’une mise à jour : source GitHub, taille et empreinte SHA-256, archive contrôlée, retour automatique si elle ne répond pas. Tes réglages restent et une copie est gardée ; la version quittée reste proposée en bas à gauche, sans rappel.
- **Aide et retours** (menu ⋯) : signaler un problème avec un formulaire GitHub prérempli, copier un diagnostic anonyme (ni numéro de série, ni nom de PC, ni chemin personnel), enquêter avec ton agent IA, proposer une idée, poser une question ou demander un nouvel appareil.
- Dans Diagnostic, « Copier le diagnostic » remplace « Copier le rapport » : le texte copié ne contient plus le numéro de série de la GoXLR.
- Après une mise à jour comme après un retour, l’appli se relance d’elle-même sur la version installée.

## 5.6.11

- **Plus aucun lien avec la veille des écrans.** Rustudio ne surveille plus l’extinction ni le rallumage des écrans : l’application et le moteur fonctionnent de la même façon, écrans allumés ou éteints, et le journal ne note plus ces moments.
- « Son qui crépite ? » ne mentionne plus la veille des écrans. Les anciens repères encore présents dans l’historique des coupures sont masqués.

## 5.6.10

- **Diagnostic du son plus lisible :** dans « Son qui crépite ? », le conseil et la liste des dernières coupures ont chacun leur paragraphe. Les coupures liées aux écrans (extinction et rallumage) sont regroupées, avec la piste à suivre.

## 5.6.9

- **Souris en veille reconnue.** Quand la R5 Ultra s’endort, Rustudio affiche « En veille » au lieu de « Déconnecté », avec la marche à suivre pour la réveiller. Ses réglages reviennent tout seuls dès qu’elle bouge.
- La page de la souris n’affiche plus de réglages par défaut tant qu’aucune lecture n’a abouti. Pendant la veille, les dernières valeurs lues restent visibles, atténuées et non modifiables.
- Les messages de la souris ne montrent plus de codes techniques.
- **Diagnostic du son :** l’application signale au moteur l’extinction et le rallumage des écrans. Une coupure survenue à ce moment-là est indiquée dans « Son qui crépite ? », pour vérifier le lien avec la veille des écrans.

## 5.6.8

- **Sous le capot : interface rangée par appareil.** Le code de l’interface est réparti par rôle, avec un dossier par appareil (GoXLR Mini, R5 Ultra). Ajouter un nouveau module devient plus simple et plus sûr. L’affichage et les réglages restent identiques.
- Le moteur ne sert que les fichiers de l’interface prévus à la compilation ; tout autre chemin est refusé.
- Le moteur sépare les règles communes à tous les modules des actions propres à la GoXLR Mini (boutons, coupures, faders).

## 5.6.7

- **Veille des écrans sous Windows :** l’application écoute désormais les changements d’affichage de la session. Écrans éteints, WebView2 et les animations se suspendent, et les lectures de configuration audio destinées à l’interface s’arrêtent.
- L’état des appareils est relu immédiatement au réveil, sans attendre la temporisation de la veille et sans créer de lectures parallèles.
- Au réveil, les fenêtres déjà visibles retrouvent leur rendu ; une application réduite ou rangée près de l’horloge conserve cet état. Les notifications micro de la période de veille ne réapparaissent pas en retard. Le moteur et les réglages audio restent indépendants de l’affichage.

## 5.6.4

- **GoXLR Mini : affichage plus fluide.** Les volumes reçus du matériel suivent des transitions courtes et linéaires ; les gestes à la souris, au clavier et à la molette restent directs. La réduction des animations du système reste respectée.
- Le Mixeur et l’Éclairage visibles consultent l’état en cache toutes les 20 ms au lieu de 50 ms, sans accélérer les échanges USB. Les pages en arrière-plan conservent leur cadence réduite.
- Les pages Mixeur et Éclairage ne demandent plus de mesure micro inutile : cela évite un échange USB supplémentaire qui ralentissait la lecture des faders. Les mouvements simultanés de deux, trois et quatre faders sont couverts par les tests.
- L’aperçu Éclairage conserve son dessin et anime uniquement les poignées lors des mouvements. Les couleurs et les boutons physiques restent actualisés.

## 5.6.3

- **GoXLR Mini : synchronisation des faders corrigée.** Le moteur ne renvoie plus au matériel les niveaux déjà appliqués par les faders, ce qui pouvait écraser un mouvement récent et laisser un niveau bloqué.
- Les mouvements continus sont suivis sans attendre l’immobilisation, avec filtrage des pics isolés et butées exactes à 0 et 100 %.
- Un curseur manipulé à la souris reprend automatiquement la dernière valeur reçue après le glissement. La courte protection du geste ne laisse plus le curseur figé.
- L’interface explique la priorité : un réglage logiciel change le volume sans déplacer la poignée non motorisée ; le prochain mouvement physique reprend la main.

- **Modules** : le statut « Dans Mes appareils » reste à gauche de la carte et le bouton « Ouvrir » à droite, avec un espacement adapté à la largeur disponible.

## 5.6.1

- **Souris : modifier, puis enregistrer.** Les DPI, le palier, la fréquence et les options se modifient immédiatement à l’écran sans envoyer de commande. Un bouton **Enregistrer** apparaît pour appliquer tous les changements ensemble ; **Annuler** les abandonne.
- Les changements en attente sont conservés pendant les actualisations et en cas d’erreur. Un changement de profil empêche de les appliquer par erreur à un autre profil.
- L’enregistrement vérifie uniquement les réglages modifiés, au lieu de relire toute la souris avant et après chaque changement. Les écritures ne sont pas renvoyées automatiquement.
- Un seul message de réussite après l’enregistrement, sans confirmation à chaque modification d’un contrôle.


## 5.6.0

- **R5 Ultra : nouveau dashboard**. Batterie et charge, DPI actifs, fréquence, connexion et profil visibles d’un coup d’œil. Sensibilité et capteur se règlent côte à côte lorsque la fenêtre le permet.
- Les six paliers X/Y occupent moins de place ; le palier actif est surligné. Le libellé « Palier actif » et son sélecteur disposent d’un vrai espacement. Les saisies non enregistrées sont signalées et restent conservées en cas d’erreur.
- Icônes de batterie, capteur et connexion, interrupteurs accessibles et animations discrètes respectant la réduction des mouvements.
- Les modules indiquent leur origine et leur créateur : **Officiel Rustudio** ou **Communautaire**, avec accès à la PR validée. Le catalogue filtre ces origines et explique comment contribuer.
- Le catalogue est livré avec chaque version : aucune nouvelle fiche distante non validée ne s’affiche. Les modules communautaires exigent une PR GitHub fusionnée, la validation du mainteneur et une crate identique à la révision relue avant publication.
- Espacements et retours à la ligne améliorés dans les cartes, les actions et la recherche du catalogue.
- Les pages audio exploitent aussi la largeur utile quand la navigation est repliée. Changer de menu revient en haut de la nouvelle page.


## 5.5.0

- Nouveau module **Attack Shark R5 Ultra** : batterie, DPI X/Y par palier, fréquence, veille et réglages du capteur dans un espace dédié. DPI, fréquence et délai anti-double clic vérifiés sur la vraie souris en 2,4 GHz, puis restaurés.
- Les lectures HID perdues sont réessayées sans renvoyer les écritures. Les réglages sont relus avant d’annoncer leur application ; une saisie DPI reste disponible en cas d’erreur.
- Les paliers existants, y compris celui à 42 000 DPI, sont préservés. Les interfaces souris/clavier et les modes de mise à jour de firmware ne sont pas ouverts.
- Bluetooth, macros et remappage des boutons ne font pas partie de ce premier module.

- Le délai entre deux recherches manuelles de mise à jour passe de 60 à 5 secondes. Les recherches ne déclenchent aucune installation.


## 5.4.2

- La croix de retrait des appareils est centrée dans son bouton, avec une icône indépendante de la police système.


## 5.4.1

- Les cartes de Mes appareils s’animent au survol et s’ouvrent au clic, avec accès au clavier.
- Une croix discrète remplace le bouton de retrait ; une confirmation protège contre les clics accidentels.
- La confirmation explique la conservation des réglages et propose leur export ou import pour la GoXLR Mini.


## 5.4.0

**Nouveau**
- Rustudio s’ouvre sur **Mes appareils** : retrouve ton matériel, son état de connexion et ses réglages au même endroit.
  Les appareils détectés sont ajoutés à ton espace ; tu peux aussi les ajouter ou les retirer depuis les modules.
- Chaque module possède son propre espace. La GoXLR Mini regroupe son mixeur, son micro, son casque, son routage,
  son éclairage et ses scènes. La navigation se construit à partir des pages déclarées par le module.
- Le catalogue **Modules** distingue les modules livrés avec Rustudio et ceux encore à contribuer. La GoXLR Mini
  est le premier module livré ; les autres appareils ne sont pas présentés comme déjà compatibles.

**Amélioré**
- L’état connecté, débranché ou en erreur est affiché sur la carte de l’appareil concerné. L’accueil reste utilisable
  sans GoXLR ; le micro et les outils audio se trouvent dans son espace.
- L’accueil et le catalogue lisent le moteur quatre fois par seconde, au lieu de vingt. Les faders conservent leur
  suivi rapide dans l’espace GoXLR.
- Le menu près de l’horloge donne accès aux appareils et aux modules ; les raccourcis audio sont regroupés sous
  GoXLR Mini. Les réglages audio et les anciennes adresses des pages sont conservés.

## 5.3.0

**Nouveau**
- Nouvelle icône Rustudio : les faders et le signal audio se rejoignent dans un « R ». La même identité accompagne
  l’application, son installeur et la barre latérale.

**Amélioré**
- Les curseurs se règlent aussi au clavier : flèches pour ajuster, Début et Fin pour les extrêmes. Leur nom et leur
  valeur sont annoncés aux lecteurs d’écran. La molette ne change plus le son au simple passage de la souris.
- Les fenêtres de dialogue gardent le focus au clavier, puis le rendent au contrôle qui les a ouvertes.
  Le réglage Windows qui réduit les animations est respecté.

**Corrigé**
- Une sauvegarde refusée par le moteur ou interrompue par une coupure de connexion n’annonce plus de faux succès.
  Le nom saisi pour une scène ou un profil reste disponible pour réessayer.
- Si le disque ou le dossier des réglages est temporairement indisponible, Rustudio réessaie de sauvegarder
  automatiquement. Les derniers réglages ne sont plus oubliés faute d’une nouvelle action.

## 5.2.4

**Corrigé**
- Le fader physique pilotait le volume et l'éclairage une fois sur deux : la position du potentiomètre oscille de
  quelques unités, et Rustudio exigeait trois lectures strictement identiques. Une position intermédiaire
  n'était donc presque jamais retenue, la barre restait figée et le volume ne bougeait pas. La comparaison
  tolère maintenant ce bruit, tout en ignorant un pic isolé.
- Quand un fader bouge, Rustudio renvoie la nouvelle position au mixeur de la GoXLR, comme le fait le logiciel de
  référence. Avant, la position était enregistrée dans l'appli mais l'appareil gardait son ancien volume.

## 5.2.3

**Corrigé**
- Un micro ou une sortie qui refuse le test ne reçoit plus de faux résultat « rien de perdu ». Chaque voie
  non mesurée est nommée, avec la raison ; seules les voies effectivement analysées sont validées.
- Si Windows refuse l'accès au journal des coupures ou ne l'active pas, le diagnostic affiche « indisponible ».
  Une absence d'événement enregistré n'est plus présentée comme la preuve que tout le son est resté intact.
- Une erreur pendant la lecture des échantillons arrête la mesure et remonte sa cause. Les formats non reconnus
  sont signalés au lieu d'être interprétés comme du silence ; le son de test fonctionne aussi en PCM 24 bits.
- Les sorties affichent leurs interruptions et leur saturation ensemble quand les deux sont présentes.
- Les positions de paquets marquées invalides par Windows ne créent plus de faux trous dans le son : le test
  signale que leur horodatage est incertain. Les tampons vides ne sont plus comptés comme des paquets reçus.

## 5.2.2

**Corrigé**
- La surveillance des crépitements écrit son historique et son journal depuis un fil séparé, sans garder le
  verrou des compteurs USB. Un disque lent ne retarde plus les commandes de la GoXLR à cause de ces écritures.
  Une coupure arrivée pendant une sauvegarde reste bien enregistrée à la suivante ; une écriture ratée est réessayée.
- « Son qui crépite ? » distingue l'absence de flux audio et une mesure devenue indisponible d'une absence de
  coupure relevée. Les pertes vers le casque et vers le PC (micro, stream) sont affichées séparément.
- Les programmes lancés au moment d'une coupure sont présentés comme des pistes à vérifier, sans leur attribuer
  automatiquement la panne.
- Les coupures de plus de 24 heures sont retirées du fichier d'historique même si aucune nouvelle coupure ne survient.

## 5.2.1

**Amélioré**
- L'historique des coupures du son survit aux redémarrages du PC et aux mises à jour : « Ces dernières 24 heures »
  reste complet. C'est précieux quand un crépitement n'arrive qu'une fois par jour.
- La fenêtre « Son qui crépite ? » nomme le programme revenu le plus souvent au moment des coupures. Une tâche
  qui tourne toutes les 30 minutes se repère ainsi d'un coup d'œil.
- « Mise à jour proposée » : les nouveautés des versions que tu as sautées sont séparées par un trait et un petit
  titre, au lieu d'être à la suite du reste.

## 5.2.0

**Nouveau**
- Rustudio compte les crépitements tout seul. Le pilote de la GoXLR note chaque milliseconde de son qu'il n'a pas
  pu faire passer par l'USB ; Rustudio relit ce compteur chaque seconde, sans son de test et sans rien envoyer à la
  GoXLR. « Son qui crépite ? » affiche les coupures des dernières 24 heures, à la seconde près, avec le son perdu.
- À chaque coupure, Rustudio note aussi les programmes que Windows venait de lancer. Une rafale de lancements
  (synchronisation, compilation, mise à jour) suffit à faire sauter le son USB : tu vois laquelle décaler.
- Le test « Son qui crépite ? » est confirmé par ce compteur : le pilote dit lui-même s'il a perdu du son pendant
  le test.

**Amélioré**
- Mise à jour proposée : si tu as sauté des versions, tu lis aussi leurs nouveautés, à la suite.
- Chaque version est testée en se mettant à jour depuis la précédente, avec l'updater de celle-ci, avant et après
  sa publication. Si la mise à jour réelle échoue, la version n'est plus proposée.

**À savoir**
- Tu viens de la 5.0 ? La 5.1 a ajouté « Son qui crépite ? » (test de 30 secondes ou 5 minutes, port USB
  conseillé, journal Windows des coupures), l'alerte de l'égaliseur au-delà de +12 dB de basses, et une interface
  qui s'endort quand sa fenêtre est cachée.

## 5.1.0

**Nouveau**
- « Son qui crépite ? » (menu ⋯ et Diagnostic) : un test de 30 secondes ou de 5 minutes, à lancer pendant que
  tu joues ou écoutes de la musique. Rustudio fait l'aller-retour d'un son aigu discret entre le PC et la GoXLR
  par le Stream Mix : tu ne l'entends pas, Discord non plus. Il écoute aussi chacune de tes voies. Le verdict est
  donné en clair : coupures entre le PC et la GoXLR, données perdues à l'entrée, coupures notées par Windows,
  niveaux et saturation de chaque voie, micro qui sature.
- Port USB conseillé : quand le test trouve des coupures, Rustudio regarde sur quel contrôleur USB est branchée
  la GoXLR et avec combien d'appareils elle le partage. Il désigne un meilleur port en nommant l'appareil déjà
  branché dessus (« à la place de ta webcam ») : sur les PC AMD, il sait reconnaître les ports reliés
  directement au processeur.
- Le journal Windows des coupures du son, éteint d'usine, est allumé par Rustudio. La fenêtre du test résume
  les dernières 24 heures : un crépitement rare se voit même après coup.
- Égaliseur du casque : au-delà de +12 dB de basses, Rustudio prévient. Le reste du son est alors baissé
  d'autant, le volume finit au maximum, et le casque grésille sur les sons forts. Le bouton « Adoucir »
  ramène tes réglages à +10 dB au plus.

**Amélioré**
- Fenêtre cachée ou réduite, l'interface s'endort : plus de rendu ni d'animation, une lecture du moteur toutes
  les 2 secondes au lieu de 20 par seconde, et plus de lecture du vumètre. Avant, elle occupait
  jusqu'à la moitié d'un cœur du processeur en arrière-plan.
- Le fond de l'interface ne s'anime plus : même affichée sur un second écran pendant un jeu, elle ne charge
  plus la carte graphique.
- Le fichier temporaire laissé par GoXLR Mini dans le dossier d'Equalizer APO est retiré.

## 5.0.0

GoXLR Mini devient **Rustudio**, réécrit en Rust.

**Nouveau**
- Moteur et appli réécrits en Rust. Le moteur tourne en service Windows, relancé tout seul s'il s'arrête ou se fige
  dans le pilote ; l'appli passe à Tauri 2. L'installeur pèse moins de 10 Mo au lieu de 59, et le moteur démarre en
  une fraction de seconde.
- Mises à jour proposées : « Mise à jour proposée » apparaît en bas à gauche. Tu lis les nouveautés, bien mises en
  forme, puis tu confirmes. Rien ne s'installe sans ton clic.
- Anti-écho : une fenêtre réunit tout ce qui peut faire entendre une voix en double (routage de la GoXLR, micro et
  sortie que Windows donne à Discord et aux jeux, réglages Discord), avec une correction en un clic, et un vrai
  test : trois bips joués dans Discord, ton micro écouté, écho mesuré.
- Bibliothèque d'appareils : les appareils pris en charge et ceux à contribuer. Chacun peut proposer le module de
  son matériel (souris, clavier, écran…) sur GitHub ; le guide est dans docs/MODULES.md.
- Nouvel installeur Rustudio-Setup.exe : un seul fichier, fenêtre claire, désinstallation dans Paramètres ›
  Applications (tes réglages sont gardés).

**À savoir**
- Depuis GoXLR Mini 4.x, clique « Mettre à jour » : Rustudio s'installe à sa place et reprend tes réglages (voix,
  scènes, couleurs, égaliseur du casque). GoXLR Mini n'est retiré qu'une fois ta GoXLR reprise par Rustudio ;
  sinon, il revient tout seul.
- Les mises à jour viennent maintenant du dépôt samirmedani/rustudio.

## 4.8.0

**Nouveau**
- Page Micro, « Traitements de ta voix » : égaliseur, noise gate, compresseur et de-esser ont chacun leur
  interrupteur. Tous sont coupés par défaut : tu pars de ta voix naturelle et tu allumes ce que tu veux.
  Un traitement coupé garde ses réglages, mais rien n'en part vers la GoXLR.
- « M'entendre dans le casque » : le retour micro devient un interrupteur, coupé par défaut, avec son volume.
- Nouveau préréglage « Naturel » (aucun traitement), proposé en premier ; l'ancien « Naturel » s'appelle « Léger ».

**Corrigé**
- Le noise gate des préréglages pouvait couper la voix dès qu'elle baissait un peu, au point qu'on ne
  t'entendait plus. Il se place maintenant bien sous tes passages calmes et ne coupe plus net (24 dB au
  plus, sauf Anti-bruit).
- « Régler ma voix » cale le gain et prépare des réglages doux, sans plus allumer de traitement tout seul.
- Les scènes intégrées ne changent plus ni les traitements de ta voix, ni le retour micro.
- Après la mise à jour, les traitements et le retour micro sont coupés une fois : tu retrouves ta voix
  naturelle et tu rallumes ce que tu veux.

## 4.7.0

**Nouveau**
- Anti-écho Windows : l'appli surveille les périphériques son par défaut de Windows. Si Discord et tes jeux
  enregistrent « Broadcast Stream Mix » (le mix du stream, qui contient déjà le son de tout le monde) au lieu de
  ton micro, une alerte s'affiche avec « Corriger » : Windows reprend « Chat Mic » en un clic.
- Même vérification pour la sortie : si le son du PC part ailleurs que sur la GoXLR, faders, mute et égaliseur
  du casque ne s'y appliquent pas ; « Passer par la GoXLR » le remet sur « System » (et « Chat » pour les
  communications). Un choix déjà fait sur une voie GoXLR (Jeu, Musique…) est gardé.
- Le diagnostic affiche la sortie et le micro utilisés par Windows, et les ajoute au rapport copié.

## 4.6.0

**Nouveau**
- Page **Casque** : un égaliseur pour tout le son du PC qui passe par la GoXLR. Choisis ton casque pour le
  ramener à la courbe de référence Harman (corrections AutoEq de 21 casques courants), ajoute un style (Basses +,
  Jeu, Voix claire, Film, Musique, Doux), règle finement sur 10 bandes et enregistre tes profils.
- Un clic installe Equalizer APO (logiciel libre, téléchargé depuis sa page officielle, empreinte vérifiée) et le
  branche sur les voies GoXLR choisies ; GoXLR Mini le rebranche tout seul si la GoXLR change de port USB.
- Filtres sans latence, volume baissé juste ce qu'il faut pour ne jamais saturer. Le stream recevant aussi ce son,
  l'égaliseur se coupe tout seul quand OBS est ouvert (réglable).

## 4.5.0

**Nouveau**
- « M'écouter » : enregistre-toi 8 secondes puis réécoute ta voix telle que l'entendent Discord et ton stream,
  ou écoute-toi en direct dans le casque avec un réglage de volume.

**Corrigé**
- Le moteur envoie maintenant le réglage des sous-mixages (casque et sorties sur le mix A) sur les firmwares
  Mini 1.2.0.46 et plus récents, comme goxlr-utility. Il manquait pour le retour micro dans le casque.
- Une position de fader lue une seule fois ne change plus le volume d'une voie, et l'appli n'affiche plus
  « Fader physique à 0 % » quand la GoXLR ne remonte pas la position de ses faders.
- Les scènes intégrées ne remplacent plus le préréglage de ta voix une fois qu'elle a été mesurée.
- Le diagnostic USB ne reste plus sur « appareil en échec » quand la GoXLR revient juste à ce moment-là.

## 4.4.0

**Nouveau**
- « Régler ma voix », sur la page Micro : en vingt secondes, l'appli trouve ton micro (elle essaie le 48 V pour
  un micro statique), écoute ta voix puis le silence de ta pièce, et cale le gain, le noise gate et le
  compresseur sur ces mesures. Elle signale aussi ce qui fait de l'écho (Discord renvoyé vers Discord, enceintes,
  retour micro trop fort) avec une correction en un clic.
- Préréglage « Studio » pour les micros statiques : voix nette et posée, graves allégés, présence, de-esser. Une
  fois ta voix mesurée, chaque préréglage place ses seuils par rapport à elle, et ils suivent le gain.
- « M'écouter » : ta voix traitée dans le casque pendant 15 secondes, puis tout revient comme avant.
- Quand la GoXLR n'apparaît pas, l'appli dit ce que Windows voit sur l'USB : rien (câble qui ne fait que
  charger, port non relié), un appareil qui n'arrive pas à se présenter, ou une GoXLR complète.

**Corrigé**
- Le moteur répond tout de suite même quand le pilote USB tarde à se charger (au réveil du PC par exemple), et
  le diagnostic indique l'étape où il bloque.

## 4.3.0

**Nouveau**
- Nouvelle interface claire, dans l'esprit d'Apple : barre latérale en verre, grands titres, police Inter,
  icônes Lucide, fond lumineux. Le mixeur montre quatre faders en capsule, un bouton rond pour couper chaque
  voie (orange quand elle est coupée d'une seule sortie) et les autres voies dans une liste groupée.
- La fenêtre se redimensionne et l'interface suit : sur une petite fenêtre, la barre latérale devient une
  colonne d'icônes et les panneaux passent les uns sous les autres.
- Le menu ⋯ est dans l'en-tête, à côté de l'état du micro. Le menu de l'icône de notification passe aussi en clair.

**Corrigé**
- Fenêtre de mise à jour : un point des notes écrit sur plusieurs lignes s'affiche d'un seul tenant, comme sur
  GitHub, au lieu d'être coupé en morceaux.

## 4.2.0

**Nouveau**
- Installeur en un seul fichier, `GoXLR-Mini-Setup.exe` : un clic sur « Installer », Windows demande
  l'autorisation, puis « Ouvrir GoXLR Mini ». Il suit le thème clair ou sombre de Windows, prévient si le pilote
  GoXLR manque ou si GoXLR Utility est ouvert, et sait mettre à jour une version déjà installée. Le ZIP reste
  proposé à côté.
- Installation sans fenêtre : `GoXLR-Mini-Setup.exe /quiet` (options `/nodesktop` et `/nostartup`).

**Corrigé**
- `install.ps1` rend un code de sortie fiable et garde l'option `-Quiet` quand il redemande les droits
  administrateur.

## 4.1.5

**Corrigé**
- Installeur : le raccourci arrive sur le vrai Bureau du compte, même s'il est redirigé (OneDrive par exemple).
- Désinstallation depuis « Programmes et fonctionnalités » : retire aussi le démarrage avec la session et le
  raccourci du compte choisi à l'installation, même lancée depuis un autre compte administrateur.

## 4.1.4

**Corrigé**
- Les fichiers téléchargés pour une mise à jour sont supprimés dans la minute qui suit, même quand le message
  « installé » a déjà été lu.

## 4.1.3

**Corrigé**
- Après une mise à jour, l'appli se relance d'elle-même sur la nouvelle version. Elle lisait la version de son
  exe dans la mémoire du programme déjà ouvert et croyait n'avoir rien de nouveau. Les applis 4.1.0 à 4.1.2 encore
  ouvertes sont fermées puis rouvertes par l'installation.
- Le message « GoXLR Mini … est installé » s'affiche bien après la mise à jour.
- Les fichiers de la mise à jour (environ 200 Mo) sont supprimés dans la minute, et non plus 6 heures plus tard.

## 4.1.2

**Corrigé**
- La mise à jour intégrée restait sur « Installation en cours » sans rien installer : la tâche d'installation
  cherchait ses instructions au mauvais endroit. Elle installe maintenant la nouvelle version.
- Si l'installation ne démarre pas, GoXLR Mini le dit au bout de 90 secondes (rien n'est modifié) et propose
  de réessayer, au lieu d'attendre sans fin.
- Resté bloqué sur « Installation en cours » en 4.1.0 ou 4.1.1 ? Redémarre Windows une fois, puis lance la
  mise à jour : la 4.1.2 s'installe normalement.

## 4.1.1

**Corrigé**
- Les notes de version gardent leurs accents dans la fenêtre de mise à jour et sur GitHub.

## 4.1.0

Première version publique.

**Nouveau**
- Mise à jour intégrée : GoXLR Mini cherche les nouvelles versions sur GitHub, les annonce une fois et les
  installe en un clic (empreinte vérifiée, retour arrière automatique si besoin).
- Installeur : `Installer.cmd`, moteur lancé au démarrage de Windows, désinstallation propre.
- Couper une voie d'une seule sortie (stream, Discord, casque, enceintes) ; appui long = couper partout.
- Bouton micro : bascule, maintenir pour couper, appuyer pour parler.
- VOD sans musique, scènes automatiques selon l'appli ouverte, incrustation OBS, diagnostic en direct.
- Appli Windows : icône d'état, bulle à l'écran quand le micro change, relance du moteur s'il ne répond plus.

**Corrigé**
- Le logiciel se figeait au bout d'une heure environ (index de commande USB sur 16 bits jamais remis à zéro) :
  plus rien ne répondait et les voyants des boutons ne bougeaient plus.
