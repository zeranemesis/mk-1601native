# mk-1601native

Jeux Mega Drive recompilés en code natif x86-64, entièrement en mémoire.
Un seul programme Windows, sans installation : `target/release/mk-1601native.exe`.

- Double-clic : le lanceur. Choisir le dossier des jeux (`.md`, `.gen`, `.bin`, `.smd`, `.68k`, `.zip`, et zip dans un zip) : rien n'est extrait.
- Ou déposer un jeu, un zip ou un dossier sur le programme.
- F1 : ouvre le menu du jeu, avec un petit son, et le ferme, où qu'on y soit. Échap l'ouvre aussi, puis revient d'une page. C'est le même menu que sur les autres consoles : Reprendre, Sauvegardes, Affichage, Fluidité, Son, Commandes, Codes, Succès, Redémarrer, Quitter le jeu. Il se conduit au clavier, à la manette et à la souris, et les réglages d'Affichage se voient tout de suite sur le jeu, à droite (sauf l'arrondi et le halo de la télé à tube, faits par la carte graphique : en revenant au jeu). F1 ne peut donc pas servir de touche de jeu. F5 / F7 : sauver / charger l'état (6 emplacements avec leur image).
  F12 : capture d'écran. F8 : ralenti (moitié, quart). F9 : image par image, F8 pour reprendre. Tab : accéléré. Retour arrière : remonter le temps. Un jeu s'ouvre toujours en plein écran ; F11 passe en fenêtre.
- Dans le lanceur : flèches pour choisir une jaquette, Page haut et Page bas pour changer d'onglet, lettres pour chercher, F1 (ou Tab) pour les réglages, où se choisit aussi le dossier des jeux.
- Manettes Xbox et autres, jusqu'à quatre joueurs : X/A/B = A/B/C, LB/Y/RB = X/Y/Z, Back = MODE,
  gâchettes pour accélérer et remonter le temps, Back + Start pour le menu.
- La région vient du nom du fichier (USA, Japon, Europe), sinon du jeu ; un réglage permet de l'imposer.

## Linux

Le même programme, à compiler avec `./livraison-linux.sh` (Rust suffit) : il fait `dist/mk-1601native-linux-x64.tar.gz`, à décompresser, puis lancer `./mk-1601native`.
Il faut un PC 64 bits et SDL2, présent sur presque toutes les distributions (Debian et Ubuntu : `sudo apt install libsdl2-2.0-0`).
En plus, selon l'usage : libcurl pour les succès, jaquettes et mods, `bsdtar` pour les mods en 7z ou rar (`libarchive-tools`), libwebp pour certaines images.
Là où ces pages disent `%APPDATA%\mk-1601native`, c'est `~/.local/share/mk-1601native`.

## Mods

Dans le lanceur, choisir un jeu puis MODS. Un mod est soit un patch (IPS, BPS, UPS, xdelta), appliqué en mémoire, soit un jeu entier modifié.
Le jeu d'origine n'est jamais touché, et chaque mod a ses propres sauvegardes et états. Il peut venir :

- de GameBanana : le lanceur cherche le jeu, liste ses mods, et montre à côté de la liste l'image, l'auteur et la description
  de celui qui est choisi, puis la taille de ses fichiers. L'image et la description restent avec le mod installé (`.fiche`). Seul le fichier choisi est téléchargé, et seulement si l'antivirus du site l'a jugé sain ;
- d'ailleurs : poser `Jeu.ips` ou `Jeu - Nom.bps` à côté du jeu.

Les archives zip sont lues par le programme. Les archives 7z et rar le sont par l'outil `tar` de Windows, présent dans Windows 11 à jour ;
sur un Windows plus ancien, le lanceur le dit et il faut un mod en zip. Les patchs xdelta à compression secondaire DJW ou FGK, très rares, sont refusés.

## Jaquettes

Les images des boîtes sont demandées à GitHub (projet libretro-thumbnails) d'après le nom du fichier, puis gardées en petit dans
`%APPDATA%\mk-1601native\jaquettes`. Seul le nom du jeu tel que ce projet l'écrit est envoyé. Le réglage Jaquettes (Internet), page Général, coupe toute demande ;
un jeu sans image garde une boîte à son nom.

## Image et écran

Page Affichage. Filtres, trames et largeur sont coupés au départ, pour garder l'image d'origine.

- Filtre : pixels nets, lissé (xBR, avec sa force dans Lissage), télé cathodique, écran LCD, et télé à tube avec halo, bandes de couleur
  et verre bombé (Tube bombé, coupé, le rend plat). Ce dernier demande la carte graphique ; sans elle, c'est la télé cathodique simple qui sert.
  Une capture d'écran prise avec lui montre aussi la télé cathodique simple.
- Fondre les trames : les damiers et les colonnes de points que la télévision mélangeait deviennent de vraies couleurs.
- Largeur : 16:9 montre 56 points de décor de plus de chaque côté (48 pour les jeux en 256 points). Le jeu n'en sait rien : selon les jeux, on y voit
  la suite du décor, un ancien décor, ou des personnages qui apparaissent d'un coup. « Jeux connus » ne l'applique qu'à ceux signalés comme
  marchant ainsi (Streets of Rage, Thunder Force IV, World of Illusion). Il vaut mieux le régler jeu par jeu.
- Pixels entiers : image un peu plus petite, dont tous les points ont la même taille.
- Image calée sur l'écran (page Fluidité) : l'image passe par la carte graphique (Direct3D 9), au rythme exact de l'écran : ni déchirure, ni à-coup.
  Il s'adapte tout seul aux écrans dont la fréquence ne va pas avec le jeu, et couper ce réglage revient à l'ancien affichage.

## En cas de plantage

Le programme écrit `plantage.txt` dans `%APPDATA%\mk-1601native` : version, date, nom du jeu, endroit de l'erreur. Rien n'est envoyé.
Au lancement suivant il devient `dernier-plantage.txt`, et le lanceur le signale.

### Espace disque

Réglages du lanceur, page Général, Place prise par les mods :

- la place prise par tous les mods, celle de chacun (le plus gros en premier) et la place libre du disque ;
- effacer un mod, après confirmation : ses sauvegardes restent ;
- déplacer tous les mods vers un autre dossier ou un autre disque : chaque fichier est copié et relu avant que l'ancien soit effacé.

Un téléchargement est refusé s'il ne laisse pas au moins 64 Mo libres.

## Réglages

Au départ, tout est comme sur la console : couleurs, sprites, son et vitesse. Les améliorations se choisissent ensuite, dans les mêmes pages en jeu et dans le lanceur :

- Affichage : voir ci-dessus, avec les couleurs vives et les sprites sans clignotement ;
- Son : console (comme la console, modèle 1 plus rugueux, ou clair), volume de la synthèse FM, des sons simples et des voix, délai court ou long (à prendre si le son craque) ;
- Fluidité : 68000 accéléré contre les ralentis (×1,4 à ×2,3), images jouées en avance pour réduire le temps de réponse, vitesse de l'avance rapide, région ;
- Commandes : boutons de la manette (chacun au choix, avec tir automatique), touches du clavier, 3 ou 6 boutons, zone morte du stick, joueur qui a le clavier.
  Les manettes Xbox et les autres marchent ensemble.

En jeu, « Réglages à part pour ce jeu » (page Affichage) garde à part tous les réglages d'image, de son, de jeu et de commandes : les autres jeux ne changent pas.

Reprendre où j'ai quitté (page Fluidité) : en quittant un jeu, l'endroit est gardé. Le lanceur propose alors REPRENDRE LA PARTIE ou RECOMMENCER LE JEU ;
un jeu ouvert directement reprend tout seul.

## À trois ou quatre, à la souris, au pistolet

- **3 ou 4 joueurs** : brancher les manettes suffit. L'adaptateur que le jeu connaît (Sega, Electronic Arts, ou les prises de la cartouche
  chez Codemasters) est mis tout seul. Avec moins de manettes que de joueurs, le réglage « Clavier pour » (page Commandes) donne le clavier au joueur voulu.
- **Souris et pistolets** : mettre en marche « Souris ou pistolet » (page Commandes). Le jeu le rappelle au départ quand il s'en sert.
  Clic gauche pour tirer ; le pistolet (Menacer ou Justifier) est choisi selon le jeu.
- **Body Count** : à l'écran des appareils, choisir le pistolet avec Droite, puis Start.

Menus en français, anglais, espagnol, allemand et italien : la langue d'affichage de Windows au départ, l'anglais si elle n'en fait
pas partie, et le réglage Langue (page Général) pour en changer. Les jeux, eux, restent dans la langue de leur cartouche.

Le programme n'est pas signé : un antivirus peut le bloquer au premier lancement.

Seul dossier écrit : `%APPDATA%\mk-1601native` (réglages, sauvegardes, états, mods, jaquettes, captures d'écran), et celui des mods s'il a été déplacé.

## Codes de triche

En jeu, F1 puis CODES DE TRICHE : taper un code et Entrée. Entrée l'active ou le coupe, Suppr l'efface. 14 par jeu, gardés d'une partie à l'autre.

- Game Genie : `GJ6A-CA7A`. Le code « maître » que demandent certaines listes est le plus souvent inutile.
- Action Replay : `FFFE12:0009`, une adresse et une valeur. En mémoire (`FFxxxx`), `00` suivi de deux chiffres ne change qu'un octet.
- Un code en plusieurs parties se tape en une fois, séparées par un espace ou un `+`.

Un code vaut pour une version précise du jeu (USA, Europe, Japon) : avec une autre, il peut ne rien faire ou bloquer la partie.
Le fichier du jeu n'est jamais modifié. Aucun succès RetroAchievements n'est gagné tant qu'un code est actif.
Limite : les codes qui visent la cartouche ne suivent pas les changements de bancs des très rares jeux qui en ont.

## RetroAchievements

Réglages, RETROACHIEVEMENTS : nom et mot de passe du compte. Le mot de passe est envoyé une fois au site, jamais écrit ;
le jeton reçu est gardé en clair dans les réglages, et « SE DECONNECTER » l'efface. Sans compte, rien n'est envoyé.
Mode « softcore » seulement. Le site ne connaît pas ce programme : il peut refuser les succès tant qu'il ne l'a pas accepté.

## Comment

Au chargement, le programme suit le code du jeu depuis son départ et traduit d'avance tous les blocs qu'il trouve ;
ceux qu'on n'atteint que par un calcul sont traduits à leur première exécution. Aucune instruction n'est interprétée : ni du 68000,
ni du Z80, ni de la puce SVP de Virtua Racing.

| Fichier | Rôle |
|---|---|
| `md.rs`, `cart.rs`, `svp.rs` | plan mémoire, horloge, manettes ; cartouches, mémoires série, bancs et protections ; Virtua Racing |
| `m68k.rs`, `z80.rs` | traducteurs des deux processeurs |
| `jit.rs`, `asm.rs` | code natif en mémoire et liens entre blocs ; assembleur x64 |
| `vdp.rs`, `sound.rs` | image ; YM2612 et PSG |
| `console.rs`, `filter.rs`, `ui.rs`, `win.rs`, `zip.rs`, `png.rs` | états, filtres, menus, fenêtre, archives, images |
| `ports.rs` | adaptateurs à 4 manettes, souris, pistolets |
| `heart.rs`, `master.rs` | boîtier HeartBeat ; jeux Master System sur cartouche Mega Drive |
| `gpu.rs`, `tube.hlsl`, `audio.rs` | carte graphique et ses filtres ; son à délai court |
| `art.rs`, `crash.rs`, `delta.rs` | jaquettes ; rapport de plantage ; patchs xdelta |
| `cheats.rs` | codes Game Genie et Action Replay |
| `lang.rs` | textes en cinq langues |
| `mods.rs` | patchs, GameBanana et place sur le disque |
| `ra.rs`, `net.rs` | règles des succès ; échanges avec les sites |

## Construire et vérifier

    cargo build --release
    cargo test
    target\release\mk-1601native.exe --bench jeu.md 600 image.bmp
    ./livraison.sh        (Git Bash : fait dist/mk-1601native.zip)

Pour comparer avec un autre programme, `--bench` lit ces variables : `PLAY` (touches), `FRAMES` (une image sur 20 dans un fichier),
`ALL` (sprites sans limite), `THREE` (manettes à 3 boutons), `STEP` (une instruction à la fois), `REGION`, `CODES` (codes de triche, séparés par des espaces),
`PLUG` (`four`, `mouse` ou `auto`), `PORT`, `MOVE` et `AIM` (déplacement ou visée, `x,y`), `MEMORY` (la mémoire à la fin, dans un fichier),
`CRASH` (plante exprès à cette image, pour essayer le rapport).

Les essais tournent aussi sur GitHub, sous Windows, à chaque envoi.
Logiciel libre, sous licence GPL-3.0 ou ultérieure : voir `LICENSE`. Code source : https://github.com/zeranemesis/mk-1601native
Les travaux d'autres personnes sur lesquels le programme s'appuie sont dans `LICENCES.txt`.

Non géré : Mega-CD et 32X (deux autres consoles : leurs disques, leurs jeux et leurs BIOS ne démarrent pas).

Ne démarrent pas non plus, comme sur l'émulateur qui sert de comparaison : les sept programmes « Game no Kanzume Vol. 1 » et « Vol. 2 »,
copies incomplètes tirées d'un disque (les mêmes jeux marchent en version « Sega Game Toshokan »), Pro Action Replay 2 sans cartouche
par-dessus, et des prototypes ou cartouches pirates inachevés ou mal copiés.

HeartBeat : le vélo et le capteur de pouls n'existent pas sur PC. Les quatre jeux reçoivent un pouls et une vitesse constants.
