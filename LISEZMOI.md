# mk-1601native

Jeux Mega Drive recompilés en code natif x86-64, entièrement en mémoire.
Un seul programme Windows, sans installation : `target/release/mk-1601native.exe`.

- Double-clic : le lanceur. Choisir le dossier des jeux (`.md`, `.gen`, `.bin`, `.smd`, `.68k`, `.zip`, et zip dans un zip) : rien n'est extrait.
- Ou déposer un jeu, un zip ou un dossier sur le programme.
- Échap : menu, réglages, touches. F5 / F7 : sauver / charger l'état (6 emplacements avec leur image).
  Tab : accéléré. Retour arrière : remonter le temps. F11 : plein écran.
- Manettes Xbox et autres, deux joueurs : X/A/B = A/B/C, LB/Y/RB = X/Y/Z, Back = MODE,
  gâchettes pour accélérer et remonter le temps, Back + Start pour le menu.
- La région vient du nom du fichier (USA, Japon, Europe), sinon du jeu ; un réglage permet de l'imposer.

## Mods

Dans le lanceur, choisir un jeu puis MODS. Un mod est soit un patch (IPS, BPS, UPS), appliqué en mémoire, soit un jeu entier modifié.
Le jeu d'origine n'est jamais touché, et chaque mod a ses propres sauvegardes et états. Il peut venir :

- de GameBanana : le lanceur cherche le jeu, liste ses mods, et montre à côté de la liste l'image, l'auteur et la description
  de celui qui est choisi, puis la taille de ses fichiers. L'image et la description restent avec le mod installé (`.fiche`). Seul le fichier choisi est téléchargé, et seulement si l'antivirus du site l'a jugé sain ;
- d'ailleurs : poser `Jeu.ips` ou `Jeu - Nom.bps` à côté du jeu.

Non gérés : xdelta, archives 7z et rar.

### Espace disque

Réglages du lanceur, ESPACE DISQUE DES MODS :

- la place prise par tous les mods, celle de chacun (le plus gros en premier) et la place libre du disque ;
- effacer un mod, après confirmation : ses sauvegardes restent ;
- déplacer tous les mods vers un autre dossier ou un autre disque : chaque fichier est copié et relu avant que l'ancien soit effacé.

Un téléchargement est refusé s'il ne laisse pas au moins 64 Mo libres.

## Réglages

Au départ, tout est comme sur la console : couleurs, sprites, son et vitesse. Les améliorations se choisissent ensuite :
filtres d'image, couleurs vives, sprites sans clignotement, son clair, 68000 accéléré contre les ralentis (×1,4 à ×2,3), images jouées en avance pour réduire le temps de réponse, vitesse de l'avance rapide, région,
manettes à 3 ou 6 boutons, touches des deux joueurs.

Menus en français, anglais, espagnol, allemand et italien : la langue d'affichage de Windows au départ, l'anglais si elle n'en fait
pas partie, et le réglage LANGUE pour en changer. Les jeux, eux, restent dans la langue de leur cartouche.

Le programme n'est pas signé : un antivirus peut le bloquer au premier lancement.

Seul dossier écrit : `%APPDATA%\mk-1601native` (réglages, sauvegardes, états, mods), et celui des mods s'il a été déplacé.

## RetroAchievements

Réglages, RETROACHIEVEMENTS : nom et mot de passe du compte. Le mot de passe est envoyé une fois au site, jamais écrit ;
le jeton reçu est gardé en clair dans les réglages, et « SE DECONNECTER » l'efface. Sans compte, rien n'est envoyé.
Mode « softcore » seulement. Le site ne connaît pas ce programme : il peut refuser les succès tant qu'il ne l'a pas accepté.

## Comment

Au chargement, le programme suit le code du jeu depuis son départ et traduit d'avance tous les blocs qu'il trouve ;
ceux qu'on n'atteint que par un calcul sont traduits à leur première exécution. Les instructions du 68000 et du Z80 ne sont
jamais interprétées. Seule exception : la puce SVP de Virtua Racing, qui l'est.

| Fichier | Rôle |
|---|---|
| `md.rs`, `cart.rs`, `svp.rs` | plan mémoire, horloge, manettes ; cartouches, mémoires série, bancs et protections ; Virtua Racing |
| `m68k.rs`, `z80.rs` | traducteurs des deux processeurs |
| `jit.rs`, `asm.rs` | code natif en mémoire et liens entre blocs ; assembleur x64 |
| `vdp.rs`, `sound.rs` | image ; YM2612 et PSG |
| `console.rs`, `filter.rs`, `ui.rs`, `win.rs`, `zip.rs`, `png.rs` | états, filtres, menus, fenêtre, archives, images |
| `mods.rs` | patchs, GameBanana et place sur le disque |
| `ra.rs`, `net.rs` | règles des succès ; échanges avec les sites |

## Construire et vérifier

    cargo build --release
    cargo test
    target\release\mk-1601native.exe --bench jeu.md 600 image.bmp
    ./livraison.sh        (Git Bash : fait dist/mk-1601native.zip)

Pour comparer avec un autre programme, `--bench` lit ces variables : `PLAY` (touches), `FRAMES` (une image sur 20 dans un fichier),
`ALL` (sprites sans limite), `THREE` (manettes à 3 boutons), `STEP` (une instruction à la fois), `REGION`.

Non géré : Mega-CD et 32X (leurs BIOS et les programmes « Game no Kanzume Vol. »), cartouches HeartBeat, jeu Master System
de Phantasy Star Fukkokuban, adaptateurs à 4 joueurs, pistolets, souris, écran large, et une partie des prototypes et des
cartouches pirates.
