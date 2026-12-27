//! What the program says, in five languages. The French text is the key; no accents, like the letters of the launcher, but in the common menu.
use std::{fmt::Display, sync::atomic::{AtomicU8, Ordering::Relaxed}};

/// Column of `TEXTS`.
static LANG: AtomicU8 = AtomicU8::new(0);
/// Choices of the settings; the columns of `TEXTS` come after the first one.
pub const NAMES: [&str; 6] = [if cfg!(windows) { "Comme Windows" } else { "Comme le système" }, "Français", "English", "Español", "Deutsch", "Italiano"];

#[cfg_attr(windows, link(name = "kernel32"))]
extern "system" { fn GetUserDefaultUILanguage() -> u16; }
/// The language Windows is shown in; English for all the others.
fn shown_in(windows: u16) -> u8 { match windows & 0x3FF { 0x0C => 0, 0x0A => 2, 0x07 => 3, 0x10 => 4, _ => 1 } }
/// `choice`: number in `NAMES`.
pub fn set(choice: u8) { LANG.store(if choice == 0 { shown_in(unsafe { GetUserDefaultUILanguage() }) } else { choice - 1 }, Relaxed); }

/// Of the texts of `menu`.
pub fn column() -> usize { LANG.load(Relaxed) as usize }
fn find(t: &str, lang: u8) -> Option<&'static str> { TEXTS.iter().chain(MENU).find(|r| r[0] == t).map(|r| r[lang as usize]) }
/// `t` in the language chosen; itself when it is the same everywhere.
pub fn tr(t: &'static str) -> &'static str { match LANG.load(Relaxed) { 0 => t, l => find(t, l).unwrap_or(t) } }
/// Each `{}` of `t` replaced, in order.
pub fn fill(t: &str, with: &[&dyn Display]) -> String {
    let mut with = with.iter();
    t.split("{}").enumerate().map(|(k, part)| if k == 0 { part.into() } else { format!("{}{part}", with.next().unwrap()) }).collect()
}
/// `format!`, in the language chosen: only plain `{}`.
macro_rules! say { ($t:literal $(, $a:expr)* $(,)?) => { $crate::lang::fill($crate::lang::tr($t), &[$(&$a),*]) } }
pub(crate) use say;

#[rustfmt::skip]
const TEXTS: &[[&str; 5]] = &[
    ["F1: MENU", "F1: MENU", "F1: MENU", "F1: MENUE", "F1: MENU"],
    ["ENTREE:CHOISIR  ECHAP:RETOUR", "ENTER:CHOOSE  ESC:BACK", "INTRO:ELEGIR  ESC:VOLVER", "EINGABE:WAEHLEN  ESC:ZURUECK", "INVIO:SCEGLI  ESC:INDIETRO"],
    ["ENTREE:JOUER  ECHAP:EFFACER", "ENTER:PLAY  ESC:CLEAR", "INTRO:JUGAR  ESC:BORRAR", "EINGABE:SPIELEN  ESC:LOESCHEN", "INVIO:GIOCA  ESC:CANCELLA"],
    ["ENTREE:JOUER  PAGE:ONGLETS  F1:REGLAGES  LETTRES:CHERCHER", "ENTER:PLAY  PAGE:TABS  F1:SETTINGS  LETTERS:SEARCH", "INTRO:JUGAR  PAGINA:FICHAS  F1:AJUSTES  LETRAS:BUSCAR", "EINGABE:SPIELEN  BILD:REITER  F1:OPTIONEN  TIPPEN:SUCHEN", "INVIO:GIOCA  PAGINA:SCHEDE  F1:OPZIONI  LETTERE:CERCA"],
    ["REPRISE DE LA PARTIE. POUR RECOMMENCER: ECHAP", "GAME CONTINUED. TO START AGAIN: ESC", "PARTIDA CONTINUADA. PARA EMPEZAR: ESC", "SPIEL FORTGESETZT. NEU BEGINNEN: ESC", "PARTITA RIPRESA. PER RICOMINCIARE: ESC"],
    ["CAPTURE: {}", "SCREENSHOT: {}", "CAPTURA: {}", "BILDSCHIRMFOTO: {}", "CATTURA: {}"],
    ["CAPTURE NON ENREGISTREE", "SCREENSHOT NOT SAVED", "CAPTURA NO GUARDADA", "FOTO NICHT GESPEICHERT", "CATTURA NON SALVATA"],
    ["RALENTI X1/{}", "SLOW MOTION X1/{}", "CAMARA LENTA X1/{}", "ZEITLUPE X1/{}", "RALLENTATORE X1/{}"],
    ["F9: SUIVANTE  F8: REPRENDRE", "F9: NEXT  F8: RESUME", "F9: SIGUIENTE  F8: SEGUIR", "F9: NAECHSTES  F8: WEITER", "F9: AVANTI  F8: RIPRENDI"],
    ["REPRENDRE LA PARTIE", "CONTINUE THE GAME", "SEGUIR LA PARTIDA", "SPIEL FORTSETZEN", "CONTINUA LA PARTITA"],
    ["RECOMMENCER LE JEU", "START FROM THE TOP", "EMPEZAR DE NUEVO", "VON VORN BEGINNEN", "RICOMINCIA IL GIOCO"],
    ["ARRET LA DERNIERE FOIS: {}", "STOPPED LAST TIME: {}", "SE CERRO LA ULTIMA VEZ: {}", "LETZTES MAL ABGESTUERZT: {}", "CHIUSO L'ULTIMA VOLTA: {}"],
    ["ARRET LA DERNIERE FOIS, RAPPORT: {}", "STOPPED LAST TIME, REPORT: {}", "SE CERRO LA ULTIMA VEZ, INFORME: {}", "LETZTES MAL ABGESTUERZT, BERICHT: {}", "CHIUSO L'ULTIMA VOLTA, RAPPORTO: {}"],
    ["JEU A LA SOURIS: VOIR REGLAGES", "PLAYS WITH A MOUSE: SEE SETTINGS", "JUEGO CON RATON: VER AJUSTES", "SPIEL MIT MAUS: EINSTELLUNGEN", "GIOCO COL MOUSE: IMPOSTAZIONI"],
    ["JEU AU PISTOLET: VOIR REGLAGES", "PLAYS WITH A GUN: SEE SETTINGS", "JUEGO CON PISTOLA: VER AJUSTES", "SPIEL MIT PISTOLE: EINSTELLUNGEN", "GIOCO CON PISTOLA: IMPOSTAZIONI"],
    ["ESPACE DISQUE DES MODS", "DISK SPACE OF MODS", "ESPACIO DE LOS MODS", "SPEICHERPLATZ DER MODS", "SPAZIO DEI MOD"],
    ["ETAT {} {}", "STATE {} {}", "ESTADO {} {}", "STAND {} {}", "STATO {} {}"],
    ["SAUVE", "SAVED", "GUARDADO", "GESPEICHERT", "SALVATO"],
    ["CHARGE", "LOADED", "CARGADO", "GELADEN", "CARICATO"],
    ["CODES NON ENREGISTRES", "CODES NOT SAVED", "CODIGOS NO GUARDADOS", "CODES NICHT GESPEICHERT", "CODICI NON SALVATI"],
    ["TOUS", "ALL", "TODOS", "ALLE", "TUTTI"],
    ["MONDE", "WORLD", "MUNDO", "WELT", "MONDO"],
    ["JAPON", "JAPAN", "JAPON", "JAPAN", "GIAPPONE"],
    ["EUROPE", "EUROPE", "EUROPA", "EUROPA", "EUROPA"],
    ["FAVORIS", "FAVOURITES", "FAVORITOS", "FAVORITEN", "PREFERITI"],
    ["RECENTS", "RECENT", "RECIENTES", "ZULETZT", "RECENTI"],
    ["CHOISIR CE DOSSIER", "CHOOSE THIS FOLDER", "ELEGIR ESTA CARPETA", "DIESEN ORDNER NEHMEN", "SCEGLI QUESTA CARTELLA"],
    ["JOUER", "PLAY", "JUGAR", "SPIELEN", "GIOCA"],
    ["REPRENDRE L'ETAT SAUVE", "RESUME SAVED STATE", "SEGUIR DESDE EL ESTADO", "STAND FORTSETZEN", "RIPRENDI LO STATO"],
    ["RETIRER DES FAVORIS", "REMOVE FROM FAVOURITES", "QUITAR DE FAVORITOS", "AUS FAVORITEN ENTFERNEN", "TOGLI DAI PREFERITI"],
    ["AJOUTER AUX FAVORIS", "ADD TO FAVOURITES", "ANADIR A FAVORITOS", "ZU FAVORITEN", "AGGIUNGI AI PREFERITI"],
    ["EFFACER {} ?", "DELETE {}?", "BORRAR {}?", "{} LOESCHEN?", "ELIMINARE {}?"],
    ["NON, LE GARDER", "NO, KEEP IT", "NO, CONSERVARLO", "NEIN, BEHALTEN", "NO, TIENILO"],
    ["OUI, LIBERER {}", "YES, FREE {}", "SI, LIBERAR {}", "JA, {} FREIGEBEN", "SI, LIBERA {}"],
    ["MOD EFFACE, SES SAUVEGARDES RESTENT", "MOD DELETED, ITS SAVES REMAIN", "MOD BORRADO, SUS PARTIDAS SE CONSERVAN", "MOD GELOESCHT, SPIELSTAENDE BLEIBEN", "MOD ELIMINATO, I SALVATAGGI RESTANO"],
    ["MODS DEPLACES", "MODS MOVED", "MODS MOVIDOS", "MODS VERSCHOBEN", "MOD SPOSTATI"],
    ["Ce mod n'a ni image ni description : il ne vient pas du lanceur.", "This mod has no picture and no description: it does not come from the launcher.", "Este mod no tiene imagen ni descripcion: no viene del lanzador.", "Dieser Mod hat weder Bild noch Beschreibung: Er kommt nicht vom Starter.", "Questo mod non ha immagine ne descrizione: non viene dal launcher."],
    ["{} JEUX", "{} GAMES", "{} JUEGOS", "{} SPIELE", "{} GIOCHI"],
    ["AUCUN JEU ICI", "NO GAME HERE", "NINGUN JUEGO AQUI", "KEIN SPIEL HIER", "NESSUN GIOCO QUI"],
    ["ENTREE:INSTALLER  PAGE SUIV:LIRE  ECHAP:RETOUR", "ENTER:INSTALL  PAGE DOWN:READ  ESC:BACK", "INTRO:INSTALAR  AV PAG:LEER  ESC:VOLVER", "EINGABE:INSTALLIEREN  BILD AB:LESEN  ESC:RAUS", "INVIO:INSTALLA  PAG GIU:LEGGI  ESC:INDIETRO"],
    ["ENTREE:CHOISIR  SUPPR:EFFACER  ECHAP:RETOUR", "ENTER:CHOOSE  DEL:DELETE  ESC:BACK", "INTRO:ELEGIR  SUPR:BORRAR  ESC:VOLVER", "EINGABE:WAEHLEN  ENTF:LOESCHEN  ESC:ZURUECK", "INVIO:SCEGLI  CANC:ELIMINA  ESC:INDIETRO"],
    ["CHERCHER: {}", "SEARCH: {}", "BUSCAR: {}", "SUCHE: {}", "CERCA: {}"],
    ["UN INSTANT...", "ONE MOMENT...", "UN MOMENTO...", "EINEN MOMENT...", "UN ATTIMO..."],
    ["SUR QUEL DISQUE ?", "ON WHICH DISK?", "EN QUE DISCO?", "AUF WELCHES LAUFWERK?", "SU QUALE DISCO?"],
    ["OU SONT VOS JEUX ?", "WHERE ARE YOUR GAMES?", "DONDE ESTAN SUS JUEGOS?", "WO SIND IHRE SPIELE?", "DOVE SONO I GIOCHI?"],
    ["PAS D'IMAGE", "NO PICTURE", "SIN IMAGEN", "KEIN BILD", "NESSUNA IMMAGINE"],
    ["PAGE {}/{}", "PAGE {}/{}", "PAGINA {}/{}", "SEITE {}/{}", "PAGINA {}/{}"],
    ["RIEN A INSTALLER ICI (AUCUN PATCH, OU NON VERIFIE)", "NOTHING TO INSTALL HERE (NO PATCH, OR NOT CHECKED)", "NADA QUE INSTALAR AQUI (SIN PARCHE, O SIN VERIFICAR)", "HIER NICHTS ZU INSTALLIEREN (KEIN PATCH / UNGEPRUEFT)", "NIENTE DA INSTALLARE QUI (NESSUNA PATCH O NON VERIF.)"],
    ["INSTALLER {}", "INSTALL {}", "INSTALAR {}", "INSTALLIEREN: {}", "INSTALLA {}"],
    ["SAUVEGARDE ILLISIBLE, NON REMPLACEE", "UNREADABLE SAVE, NOT REPLACED", "PARTIDA ILEGIBLE, NO REEMPLAZADA", "SPIELSTAND UNLESBAR, NICHT ERSETZT", "SALVATAGGIO ILLEGGIBILE, NON SOSTITUITO"],
    ["EMPLACEMENT {}: {}", "SLOT {}: {}", "RANURA {}: {}", "PLATZ {}: {}", "SLOT {}: {}"],
    ["OCCUPE", "USED", "OCUPADA", "BELEGT", "OCCUPATO"],
    ["VIDE", "EMPTY", "VACIA", "LEER", "VUOTO"],
    ["ETAT NON SAUVE", "STATE NOT SAVED", "ESTADO NO GUARDADO", "STAND NICHT GESPEICHERT", "STATO NON SALVATO"],
    ["AUCUN ETAT SAUVE", "NO SAVED STATE", "NINGUN ESTADO GUARDADO", "KEIN STAND GESPEICHERT", "NESSUNO STATO SALVATO"],
    ["ETAT ILLISIBLE", "UNREADABLE STATE", "ESTADO ILEGIBLE", "STAND UNLESBAR", "STATO ILLEGGIBILE"],
    ["SAUVEGARDE IMPOSSIBLE", "CANNOT SAVE", "NO SE PUEDE GUARDAR", "SPEICHERN UNMOEGLICH", "IMPOSSIBILE SALVARE"],
    ["FICHIER ABSENT\n{}", "FILE NOT FOUND\n{}", "ARCHIVO NO ENCONTRADO\n{}", "DATEI FEHLT\n{}", "FILE NON TROVATO\n{}"],
    ["PATCH ILLISIBLE, OU POUR UN AUTRE JEU", "UNREADABLE PATCH, OR FOR ANOTHER GAME", "PARCHE ILEGIBLE, O PARA OTRO JUEGO", "PATCH UNLESBAR ODER FUER EIN ANDERES SPIEL", "PATCH ILLEGGIBILE, O PER UN ALTRO GIOCO"],
    ["PATCH ILLISIBLE", "UNREADABLE PATCH", "PARCHE ILEGIBLE", "PATCH UNLESBAR", "PATCH ILLEGGIBILE"],
    ["CE PATCH EST POUR UNE AUTRE VERSION DU JEU", "THIS PATCH IS FOR ANOTHER VERSION OF THE GAME", "ESTE PARCHE ES PARA OTRA VERSION DEL JUEGO", "DIESER PATCH IST FUER EINE ANDERE SPIELVERSION", "QUESTA PATCH E PER UN'ALTRA VERSIONE DEL GIOCO"],
    ["CHERCHER SUR GAMEBANANA", "SEARCH ON GAMEBANANA", "BUSCAR EN GAMEBANANA", "AUF GAMEBANANA SUCHEN", "CERCA SU GAMEBANANA"],
    ["JOUER AVEC UN MOD", "PLAY WITH A MOD", "JUGAR CON UN MOD", "MIT EINEM MOD SPIELEN", "GIOCA CON UN MOD"],
    ["{} GO", "{} GB", "{} GB", "{} GB", "{} GB"],
    ["{} MO", "{} MB", "{} MB", "{} MB", "{} MB"],
    ["{} KO", "{} KB", "{} KB", "{} KB", "{} KB"],
    ["{} KO {}", "{} KB {}", "{} KB {}", "{} KB {}", "{} KB {}"],
    ["DOSSIER: {}", "FOLDER: {}", "CARPETA: {}", "ORDNER: {}", "CARTELLA: {}"],
    ["{} DE MODS, {} LIBRES", "{} OF MODS, {} FREE", "{} DE MODS, {} LIBRES", "{} MODS, {} FREI", "{} DI MOD, {} LIBERI"],
    ["CE MOD N'EST PAS DANS LE DOSSIER DES MODS", "THIS MOD IS NOT IN THE MODS FOLDER", "ESTE MOD NO ESTA EN LA CARPETA DE MODS", "DIESER MOD IST NICHT IM MOD-ORDNER", "QUESTO MOD NON E NELLA CARTELLA DEI MOD"],
    ["SUPPRESSION IMPOSSIBLE: {}", "CANNOT DELETE: {}", "NO SE PUEDE BORRAR: {}", "LOESCHEN UNMOEGLICH: {}", "IMPOSSIBILE ELIMINARE: {}"],
    ["PAS ASSEZ DE PLACE SUR CE DISQUE", "NOT ENOUGH ROOM ON THIS DISK", "NO HAY ESPACIO EN ESTE DISCO", "NICHT GENUG PLATZ AUF DIESEM LAUFWERK", "SPAZIO INSUFFICIENTE SU QUESTO DISCO"],
    ["DEPLACEMENT IMPOSSIBLE: {}", "CANNOT MOVE: {}", "NO SE PUEDE MOVER: {}", "VERSCHIEBEN UNMOEGLICH: {}", "IMPOSSIBILE SPOSTARE: {}"],
    ["UN AUTRE MOD DU MEME NOM Y EST DEJA", "ANOTHER MOD OF THE SAME NAME IS ALREADY THERE", "YA HAY OTRO MOD CON EL MISMO NOMBRE", "DORT LIEGT SCHON EIN MOD MIT DIESEM NAMEN", "C'E GIA UN ALTRO MOD CON LO STESSO NOME"],
    ["DEPLACEMENT IMPOSSIBLE: COPIE DIFFERENTE", "CANNOT MOVE: THE COPY DIFFERS", "NO SE PUEDE MOVER: COPIA DIFERENTE", "VERSCHIEBEN UNMOEGLICH: KOPIE WEICHT AB", "IMPOSSIBILE SPOSTARE: COPIA DIVERSA"],
    ["PAR {}   {} TELECHARGEMENTS   {} J'AIME", "BY {}   {} DOWNLOADS   {} LIKES", "DE {}   {} DESCARGAS   {} ME GUSTA", "VON {}   {} DOWNLOADS   {} LIKES", "DI {}   {} DOWNLOAD   {} MI PIACE"],
    ["GAMEBANANA NE REPOND PAS", "GAMEBANANA DOES NOT ANSWER", "GAMEBANANA NO RESPONDE", "GAMEBANANA ANTWORTET NICHT", "GAMEBANANA NON RISPONDE"],
    ["AUCUN MOD DE CE JEU SUR GAMEBANANA", "NO MOD OF THIS GAME ON GAMEBANANA", "NINGUN MOD DE ESTE JUEGO EN GAMEBANANA", "KEIN MOD ZU DIESEM SPIEL AUF GAMEBANANA", "NESSUN MOD DI QUESTO GIOCO SU GAMEBANANA"],
    ["MODS DE GAMEBANANA", "MODS FROM GAMEBANANA", "MODS DE GAMEBANANA", "MODS VON GAMEBANANA", "MOD DI GAMEBANANA"],
    ["PAS ASSEZ DE PLACE SUR LE DISQUE DES MODS", "NOT ENOUGH ROOM ON THE DISK OF THE MODS", "NO HAY ESPACIO EN EL DISCO DE LOS MODS", "NICHT GENUG PLATZ AUF DEM MOD-LAUFWERK", "SPAZIO INSUFFICIENTE SUL DISCO DEI MOD"],
    ["ECRITURE IMPOSSIBLE: {}", "CANNOT WRITE: {}", "NO SE PUEDE ESCRIBIR: {}", "SCHREIBEN UNMOEGLICH: {}", "IMPOSSIBILE SCRIVERE: {}"],
    ["PAS DE MOD MEGA DRIVE DANS CE TELECHARGEMENT", "NO MEGA DRIVE MOD IN THIS DOWNLOAD", "NINGUN MOD DE MEGA DRIVE EN ESTA DESCARGA", "KEIN MEGA-DRIVE-MOD IN DIESEM DOWNLOAD", "NESSUN MOD MEGA DRIVE IN QUESTO DOWNLOAD"],
    ["SERVEUR INJOIGNABLE", "SERVER UNREACHABLE", "SERVIDOR INACCESIBLE", "SERVER NICHT ERREICHBAR", "SERVER IRRAGGIUNGIBILE"],
    ["REPONSE ILLISIBLE", "UNREADABLE ANSWER", "RESPUESTA ILEGIBLE", "ANTWORT UNLESBAR", "RISPOSTA ILLEGGIBILE"],
    ["REFUSE PAR LE SERVEUR", "REFUSED BY THE SERVER", "RECHAZADO POR EL SERVIDOR", "VOM SERVER ABGELEHNT", "RIFIUTATO DAL SERVER"],
    ["JEU SANS SUCCES CONNUS", "GAME WITHOUT KNOWN ACHIEVEMENTS", "JUEGO SIN LOGROS CONOCIDOS", "SPIEL OHNE BEKANNTE ERFOLGE", "GIOCO SENZA OBIETTIVI NOTI"],
    ["RETROACHIEVEMENTS: {} SUCCES SUR {}", "RETROACHIEVEMENTS: {} OF {} WON", "RETROACHIEVEMENTS: {} LOGROS DE {}", "RETROACHIEVEMENTS: {} ERFOLGE VON {}", "RETROACHIEVEMENTS: {} OBIETTIVI SU {}"],
    ["LECTURE IMPOSSIBLE\n{}", "CANNOT READ\n{}", "NO SE PUEDE LEER\n{}", "LESEN UNMOEGLICH\n{}", "IMPOSSIBILE LEGGERE\n{}"],
    ["ARCHIVE ILLISIBLE", "UNREADABLE ARCHIVE", "ARCHIVO COMPRIMIDO ILEGIBLE", "ARCHIV UNLESBAR", "ARCHIVIO ILLEGGIBILE"],
    ["ARCHIVE VIDE", "EMPTY ARCHIVE", "ARCHIVO COMPRIMIDO VACIO", "LEERES ARCHIV", "ARCHIVIO VUOTO"],
    ["ETAT D'UNE AUTRE VERSION", "STATE FROM ANOTHER VERSION", "ESTADO DE OTRA VERSION", "STAND EINER ANDEREN VERSION", "STATO DI UN'ALTRA VERSIONE"],
    ["ETAT D'UN AUTRE JEU", "STATE OF ANOTHER GAME", "ESTADO DE OTRO JUEGO", "STAND EINES ANDEREN SPIELS", "STATO DI UN ALTRO GIOCO"],
    ["FICHIER TROP PETIT", "FILE TOO SMALL", "ARCHIVO DEMASIADO PEQUENO", "DATEI ZU KLEIN", "FILE TROPPO PICCOLO"],
];

/// Those of the common menu: its letters have accents.
#[rustfmt::skip]
const MENU: &[[&str; 5]] = &[
    ["Plein écran", "Full screen", "Pantalla completa", "Vollbild", "Schermo intero"],
    ["Un jeu s'ouvre toujours en plein écran. F11 change aussi.", "A game always opens in full screen. F11 changes it too.", "Un juego siempre se abre en pantalla completa. F11 también la cambia.", "Ein Spiel öffnet sich immer im Vollbild. F11 wechselt auch.", "Un gioco si apre sempre a schermo intero. Anche F11 lo cambia."],
    ["Volume", "Volume", "Volumen", "Lautstärke", "Volume"],
    ["Le son de tout le jeu.", "The sound of the whole game.", "El sonido de todo el juego.", "Der Ton des ganzen Spiels.", "Il suono di tutto il gioco."],
    ["Filtre", "Filter", "Filtro", "Filter", "Filtro"],
    ["L'aspect de l'image. Le jeu à droite montre le résultat.", "How the picture looks. The game on the right shows the result.", "El aspecto de la imagen. El juego de la derecha muestra el resultado.", "Wie das Bild aussieht. Das Spiel rechts zeigt das Ergebnis.", "L'aspetto dell'immagine. Il gioco a destra mostra il risultato."],
    ["L'aspect de l'image. L'arrondi et le halo se voient en revenant au jeu.", "How the picture looks. The curve and the glow show once back in the game.", "El aspecto de la imagen. La curva y el halo se ven al volver al juego.", "Wie das Bild aussieht. Wölbung und Leuchten sieht man erst wieder im Spiel.", "L'aspetto dell'immagine. La curva e l'alone si vedono tornando al gioco."],
    ["Pixels nets", "Sharp pixels", "Píxeles nítidos", "Scharfe Pixel", "Pixel nitidi"],
    ["Lissé (xBR)", "Smooth (xBR)", "Suave (xBR)", "Glatt (xBR)", "Morbido (xBR)"],
    ["Télé cathodique", "CRT television", "Tele de tubo", "Röhrenfernseher", "TV a tubo"],
    ["Écran LCD", "LCD screen", "Pantalla LCD", "LCD-Bildschirm", "Schermo LCD"],
    ["Télé à tube, halo", "Tube TV, glow", "Tele de tubo, halo", "Röhre mit Leuchten", "TV a tubo, alone"],
    ["Lissage", "Smoothing", "Suavizado", "Glättung", "Levigatura"],
    ["Pour le filtre lissé.", "For the smooth filter.", "Para el filtro suave.", "Für den Filter Glatt.", "Per il filtro morbido."],
    ["Léger", "Light", "Ligero", "Leicht", "Leggero"],
    ["Moyen", "Medium", "Medio", "Mittel", "Medio"],
    ["Fort", "Strong", "Fuerte", "Stark", "Forte"],
    ["Total", "Full", "Total", "Voll", "Totale"],
    ["Tube bombé", "Curved tube", "Tubo curvo", "Gewölbte Röhre", "Tubo bombato"],
    ["Pour le filtre « Télé à tube, halo ». Se voit en revenant au jeu.", "For the \"Tube TV, glow\" filter. Shows once back in the game.", "Para el filtro «Tele de tubo, halo». Se ve al volver al juego.", "Für den Filter „Röhre mit Leuchten“. Sieht man erst wieder im Spiel.", "Per il filtro «TV a tubo, alone». Si vede tornando al gioco."],
    ["Fondre les trames", "Melt dithering", "Fundir las tramas", "Raster verschmelzen", "Fondi i retini"],
    ["Les damiers de points deviennent de vraies transparences.", "Checkered dots become true transparency.", "Los puntos alternados se vuelven transparencias.", "Punktmuster werden zu echter Transparenz.", "I puntini alternati diventano vere trasparenze."],
    ["Pixels entiers", "Whole pixels", "Píxeles enteros", "Ganze Pixel", "Pixel interi"],
    ["Image plus petite, mais tous les pixels ont la même taille.", "A smaller picture, but all pixels have the same size.", "Imagen más pequeña, pero todos los píxeles son iguales.", "Kleineres Bild, aber alle Pixel sind gleich groß.", "Immagine più piccola, ma con pixel tutti uguali."],
    ["Image calée sur l'écran", "Sync to the screen", "Seguir la pantalla", "Im Takt des Bildschirms", "Segui lo schermo"],
    ["Défilements réguliers. Sans ce réglage, la carte graphique ne sert pas.", "Even scrolling. When off, the graphics card is not used.", "Desplazamiento regular. Sin él, no se usa la tarjeta gráfica.", "Gleichmäßiges Scrollen. Ausgeschaltet ohne Grafikkarte.", "Scorrimento regolare. Se spento, non usa la scheda grafica."],
    ["Couleurs de la console", "Colours of the console", "Colores de la consola", "Farben der Konsole", "Colori della console"],
    ["Sans ce réglage, elles sont plus vives.", "When off, they are more vivid.", "Sin este ajuste, son más vivos.", "Ausgeschaltet sind sie kräftiger.", "Se spento, sono più vivaci."],
    ["Sprites sans clignoter", "No sprite flicker", "Sprites sin parpadeo", "Sprites ohne Flackern", "Sprite senza sfarfallio"],
    ["Montre tous les personnages. La console en cache quand il y en a trop.", "Shows every character. The console hides some when there are many.", "Muestra todos los personajes. La consola oculta algunos si hay muchos.", "Zeigt alle Figuren. Die Konsole versteckt welche, wenn es zu viele sind.", "Mostra tutti i personaggi. La console ne nasconde se sono troppi."],
    ["Modèle de console", "Console model", "Modelo de consola", "Konsolenmodell", "Modello di console"],
    ["Le son change selon le modèle.", "Each model sounds different.", "El sonido cambia según el modelo.", "Jedes Modell klingt anders.", "Il suono cambia secondo il modello."],
    ["Comme la console", "Like the console", "Como la consola", "Wie die Konsole", "Come la console"],
    ["Modèle 1 (rugueux)", "Model 1 (rough)", "Modelo 1 (áspero)", "Modell 1 (rau)", "Modello 1 (ruvido)"],
    ["Clair", "Clear", "Claro", "Klar", "Chiaro"],
    ["Synthèse FM", "FM synthesis", "Síntesis FM", "FM-Synthese", "Sintesi FM"],
    ["Musique et bruitages de synthèse.", "Synthesized music and effects.", "Música y efectos de síntesis.", "Musik und Effekte aus dem Synthesizer.", "Musica ed effetti di sintesi."],
    ["Sons simples (PSG)", "Simple sounds (PSG)", "Sonidos simples (PSG)", "Einfache Töne (PSG)", "Suoni semplici (PSG)"],
    ["Petits sons électroniques et bruits.", "Small electronic sounds and noise.", "Pequeños sonidos electrónicos y ruidos.", "Kleine elektronische Töne und Rauschen.", "Piccoli suoni elettronici e rumori."],
    ["Voix et batterie", "Voices and drums", "Voces y batería", "Stimmen und Schlagzeug", "Voci e batteria"],
    ["Sons enregistrés.", "Recorded sounds.", "Sonidos grabados.", "Aufgenommene Töne.", "Suoni registrati."],
    ["Son sans retard", "Short sound delay", "Sonido sin retraso", "Ton ohne Verzögerung", "Audio senza ritardo"],
    ["À couper si le son craque.", "Turn it off if the sound crackles.", "Desactívalo si el sonido cruje.", "Ausschalten, wenn der Ton knackt.", "Spegnilo se l'audio gracchia."],
    ["Processeur", "Processor", "Procesador", "Prozessor", "Processore"],
    ["Contre les ralentissements. Quelques jeux peuvent mal le supporter.", "Against slowdowns. A few games may not like it.", "Contra las ralentizaciones. Algunos juegos pueden soportarlo mal.", "Gegen Ruckeln. Einige Spiele vertragen es schlecht.", "Contro i rallentamenti. Alcuni giochi possono non gradirlo."],
    ["D'origine", "Original", "Original", "Original", "Originale"],
    ["Réponse des boutons", "Button response", "Respuesta de los botones", "Reaktion der Tasten", "Risposta dei pulsanti"],
    ["Montre plus tôt l'effet des boutons. Demande un PC plus rapide.", "Shows the effect of the buttons earlier. Needs a faster PC.", "Muestra antes el efecto de los botones. Pide un PC más rápido.", "Zeigt die Wirkung der Tasten früher. Braucht einen schnelleren PC.", "Mostra prima l'effetto dei pulsanti. Serve un PC più veloce."],
    ["1 image plus tôt", "1 frame earlier", "1 imagen antes", "1 Bild früher", "1 frame prima"],
    ["2 images plus tôt", "2 frames earlier", "2 imágenes antes", "2 Bilder früher", "2 frame prima"],
    ["3 images plus tôt", "3 frames earlier", "3 imágenes antes", "3 Bilder früher", "3 frame prima"],
    ["Avance rapide", "Fast forward", "Avance rápido", "Vorspulen", "Avanti veloce"],
    ["Vitesse quand on tient Tab ou la gâchette droite.", "Speed while Tab or the right trigger is held.", "Velocidad al mantener Tab o el gatillo derecho.", "Tempo, solange Tab oder der rechte Trigger gehalten wird.", "Velocità tenendo Tab o il grilletto destro."],
    ["Pause hors fenêtre", "Pause in background", "Pausa en segundo plano", "Pause im Hintergrund", "Pausa in secondo piano"],
    ["Le jeu s'arrête quand vous passez à une autre fenêtre.", "The game stops when you go to another window.", "El juego se detiene al pasar a otra ventana.", "Das Spiel hält an, wenn Sie das Fenster wechseln.", "Il gioco si ferma quando passi a un'altra finestra."],
    ["Changer de place", "Next slot", "Cambiar de ranura", "Platz wechseln", "Cambia slot"],
    ["Région", "Region", "Región", "Region", "Regione"],
    ["Certains jeux changent selon le pays. 60 Hz est plus rapide que 50.", "Some games change with the country. 60 Hz is faster than 50.", "Algunos juegos cambian según el país. 60 Hz es más rápido que 50.", "Manche Spiele ändern sich je nach Land. 60 Hz ist schneller als 50.", "Alcuni giochi cambiano secondo il paese. 60 Hz è più veloce di 50."],
    ["Celle du jeu", "Same as the game", "La del juego", "Wie das Spiel", "Quella del gioco"],
    ["Japon (60 Hz)", "Japan (60 Hz)", "Japón (60 Hz)", "Japan (60 Hz)", "Giappone (60 Hz)"],
    ["Europe (50 Hz)", "Europe (50 Hz)", "Europa (50 Hz)", "Europa (50 Hz)", "Europa (50 Hz)"],
    ["Reprendre où j'ai quitté", "Resume where I left", "Seguir donde lo dejé", "Weiter, wo ich aufhörte", "Riprendi da dove ero"],
    ["Garde la partie quand vous quittez, et propose de la reprendre.", "Keeps the game when you leave, and offers to continue it.", "Guarda la partida al salir y propone continuarla.", "Merkt sich das Spiel beim Beenden und bietet an, es fortzusetzen.", "Conserva la partita quando esci e propone di riprenderla."],
    ["Manette à 6 boutons", "6-button pad", "Mando de 6 botones", "Gamepad mit 6 Tasten", "Controller a 6 tasti"],
    ["À couper si un jeu refuse les 6 boutons.", "Turn it off if a game refuses 6 buttons.", "Desactívalo si un juego rechaza los 6 botones.", "Ausschalten, wenn ein Spiel 6 Tasten ablehnt.", "Spegnilo se un gioco rifiuta i 6 tasti."],
    ["Clavier pour", "Keyboard for", "Teclado para", "Tastatur für", "Tastiera per"],
    ["Le joueur qui se sert du clavier.", "The player who uses the keyboard.", "El jugador que usa el teclado.", "Der Spieler an der Tastatur.", "Il giocatore che usa la tastiera."],
    ["Joueur 1", "Player 1", "Jugador 1", "Spieler 1", "Giocatore 1"],
    ["Joueur 2", "Player 2", "Jugador 2", "Spieler 2", "Giocatore 2"],
    ["Joueur 3", "Player 3", "Jugador 3", "Spieler 3", "Giocatore 3"],
    ["Joueur 4", "Player 4", "Jugador 4", "Spieler 4", "Giocatore 4"],
    ["Souris ou pistolet", "Mouse or gun", "Ratón o pistola", "Maus oder Pistole", "Mouse o pistola"],
    ["La souris du PC sert dans les jeux à la souris ou au pistolet.", "The PC mouse plays the games made for a mouse or a gun.", "El ratón del PC sirve en los juegos de ratón o pistola.", "Die PC-Maus dient in Spielen für Maus oder Pistole.", "Il mouse del PC serve nei giochi per mouse o pistola."],
    ["Zone morte du stick", "Stick dead zone", "Zona muerta del stick", "Totzone des Sticks", "Zona morta della levetta"],
    ["Augmentez si le personnage avance tout seul.", "Raise it if the character moves by itself.", "Auméntala si el personaje se mueve solo.", "Erhöhen, wenn die Figur von allein läuft.", "Aumentala se il personaggio si muove da solo."],
    ["Petite", "Small", "Pequeña", "Klein", "Piccola"],
    ["Moyenne", "Medium", "Mediana", "Mittel", "Media"],
    ["Grande", "Large", "Grande", "Groß", "Grande"],
    ["Très grande", "Very large", "Muy grande", "Sehr groß", "Molto grande"],
    ["Jaquettes (Internet)", "Covers (Internet)", "Carátulas (Internet)", "Cover (Internet)", "Copertine (Internet)"],
    ["Cherche les jaquettes sur Internet d'après le nom du jeu.", "Looks for covers on the Internet by the name of the game.", "Busca las carátulas en Internet por el nombre del juego.", "Sucht Cover im Internet nach dem Namen des Spiels.", "Cerca le copertine su Internet dal nome del gioco."],
    ["Langue des menus.", "Language of the menus.", "Idioma de los menús.", "Sprache der Menüs.", "Lingua dei menu."],
    ["Comme le système", "Same as the system", "Como el sistema", "Wie das System", "Come il sistema"],
    ["Comme Windows", "Same as Windows", "Como Windows", "Wie Windows", "Come Windows"],
    ["Réglages d'origine", "Default settings", "Ajustes originales", "Standardwerte", "Impostazioni originali"],
    ["Remet tout comme au départ, sauf les touches, le dossier et le compte.", "Puts everything back, except the keys, the folder and the account.", "Lo restablece todo, salvo las teclas, la carpeta y la cuenta.", "Setzt alles zurück, außer Tasten, Ordner und Konto.", "Ripristina tutto, tranne i tasti, la cartella e l'account."],
    ["Réglages à part pour ce jeu", "Own settings for this game", "Ajustes propios de este juego", "Eigene Einstellungen für dieses Spiel", "Impostazioni solo per questo gioco"],
    ["Les réglages d'image, de console et de commandes ne valent plus que pour ce jeu.", "The picture, console and control settings are for this game only.", "Los ajustes de imagen, consola y controles valen solo para este juego.", "Bild-, Konsolen- und Steuerungseinstellungen gelten nur für dieses Spiel.", "Le impostazioni di immagine, console e comandi valgono solo per questo gioco."],
    ["F1 ou Échap", "F1 or Esc", "F1 o Esc", "F1 oder Esc", "F1 o Esc"],
    ["Sauver l'état", "Save state", "Guardar estado", "Stand speichern", "Salva stato"],
    ["Charger l'état", "Load state", "Cargar estado", "Stand laden", "Carica stato"],
    ["Tenir Tab", "Hold Tab", "Mantener Tab", "Tab halten", "Tieni Tab"],
    ["Gâchette droite", "Right trigger", "Gatillo derecho", "Rechter Trigger", "Grilletto destro"],
    ["Gâchette gauche", "Left trigger", "Gatillo izquierdo", "Linker Trigger", "Grilletto sinistro"],
    ["Revenir en arrière", "Rewind", "Rebobinar", "Zurückspulen", "Riavvolgi"],
    ["Tenir Retour", "Hold Backspace", "Mantener Retroceso", "Rücktaste halten", "Tieni Backspace"],
    ["Ralenti", "Slow motion", "Cámara lenta", "Zeitlupe", "Rallentatore"],
    ["Image par image", "Frame by frame", "Imagen a imagen", "Bild für Bild", "Frame per frame"],
    ["Photo de l'écran", "Screenshot", "Captura de pantalla", "Bildschirmfoto", "Cattura schermo"],
    ["Menu", "Menu", "Menú", "Menü", "Menu"],
    ["Comme les données", "As the data", "Como los datos", "Wie die Daten", "Come i dati"],
    ["du jeu", "of the game", "del juego", "des Spiels", "del gioco"],
    ["Lissé", "Smooth", "Suave", "Glatt", "Morbido"],
    ["Contours arrondis", "Rounded edges", "Bordes redondeados", "Runde Kanten", "Bordi arrotondati"],
    ["Télé", "Television", "Tele", "Fernseher", "TV"],
    ["Lignes et halo", "Lines and glow", "Líneas y halo", "Linien, Leuchten", "Linee e alone"],
    ["d'un tube", "of a tube", "de un tubo", "einer Röhre", "di un tubo"],
    ["Appuyez…", "Press…", "Pulsa…", "Drücken…", "Premi…"],
    ["Clavier", "Keyboard", "Teclado", "Tastatur", "Tastiera"],
    ["Manette Xbox", "Xbox pad", "Mando Xbox", "Xbox-Gamepad", "Controller Xbox"],
    ["Autre manette", "Other pad", "Otro mando", "Anderes Gamepad", "Altro controller"],
    ["Manette", "Pad", "Mando", "Gamepad", "Controller"],
    ["Entrée, puis la touche ou le bouton voulu. Échap annule, Retour arrière remet celui d'origine.", "Enter, then the key or button you want. Esc cancels, Backspace puts back the usual one.", "Intro, y luego la tecla o el botón. Esc cancela, Retroceso repone el original.", "Eingabe, dann die gewünschte Taste. Esc bricht ab, Rücktaste stellt die übliche wieder her.", "Invio, poi il tasto o il pulsante. Esc annulla, Backspace rimette quello originale."],
    ["Tir automatique", "Autofire", "Tiro automático", "Dauerfeuer", "Fuoco automatico"],
    ["Répète le bouton tant qu'il est tenu.", "Fires again and again while the button is held.", "Repite el botón mientras se mantiene.", "Wiederholt die Taste, solange sie gehalten wird.", "Ripete il pulsante finché è tenuto."],
    ["Remettre les touches d'origine", "Default keys", "Teclas originales", "Übliche Tasten", "Tasti originali"],
    ["Celles du clavier et des manettes.", "Those of the keyboard and of the pads.", "Las del teclado y de los mandos.", "Die der Tastatur und der Gamepads.", "Quelli della tastiera e dei controller."],
    ["Pendant le jeu", "During the game", "Durante el juego", "Während des Spiels", "Durante il gioco"],
    ["Haut", "Up", "Arriba", "Oben", "Su"],
    ["Bas", "Down", "Abajo", "Unten", "Giù"],
    ["Gauche", "Left", "Izquierda", "Links", "Sinistra"],
    ["Droite", "Right", "Derecha", "Rechts", "Destra"],
    ["Croix haut", "Pad up", "Cruz arriba", "Kreuz oben", "Croce su"],
    ["Croix bas", "Pad down", "Cruz abajo", "Kreuz unten", "Croce giù"],
    ["Croix gauche", "Pad left", "Cruz izquierda", "Kreuz links", "Croce sinistra"],
    ["Croix droite", "Pad right", "Cruz derecha", "Kreuz rechts", "Croce destra"],
    ["Stick gauche", "Left stick", "Stick izquierdo", "Linker Stick", "Levetta sinistra"],
    ["Stick droit", "Right stick", "Stick derecho", "Rechter Stick", "Levetta destra"],
    ["Bouton {}", "Button {}", "Botón {}", "Taste {}", "Tasto {}"],
    ["Pavé {}", "Numpad {}", "Num {}", "Ziffer {}", "Tast. {}"],
    ["Entrée", "Enter", "Intro", "Eingabe", "Invio"],
    ["Maj", "Shift", "Mayús", "Umschalt", "Maiusc"],
    ["Ctrl", "Ctrl", "Ctrl", "Strg", "Ctrl"],
    ["Espace", "Space", "Espacio", "Leertaste", "Spazio"],
    ["Retour", "Backspace", "Retroceso", "Rücktaste", "Backspace"],
    ["Touche {}", "Key {}", "Tecla {}", "Taste {}", "Tasto {}"],
    ["Pas de succès tant qu'un code est actif.", "No achievements while a code is on.", "Sin logros mientras haya un código activo.", "Keine Erfolge, solange ein Code aktiv ist.", "Niente obiettivi con un codice attivo."],
    ["Ce code n'est pas valable", "This code is not valid", "Este código no es válido", "Dieser Code ist ungültig", "Questo codice non è valido"],
    ["Nouveau code", "New code", "Código nuevo", "Neuer Code", "Nuovo codice"],
    ["Code", "Code", "Código", "Code", "Codice"],
    ["Game Genie : ABCD-EFGH. Action Replay : FFFE12:0009. Plusieurs ensemble : ABCD-EFGH+FFFE12:0009.", "Game Genie: ABCD-EFGH. Action Replay: FFFE12:0009. Several together: ABCD-EFGH+FFFE12:0009.", "Game Genie: ABCD-EFGH. Action Replay: FFFE12:0009. Varios juntos: ABCD-EFGH+FFFE12:0009.", "Game Genie: ABCD-EFGH. Action Replay: FFFE12:0009. Mehrere zusammen: ABCD-EFGH+FFFE12:0009.", "Game Genie: ABCD-EFGH. Action Replay: FFFE12:0009. Più insieme: ABCD-EFGH+FFFE12:0009."],
    ["Ajouter ce code", "Add this code", "Añadir este código", "Diesen Code hinzufügen", "Aggiungi questo codice"],
    ["Il sert tout de suite, et reste d'une partie à l'autre.", "It works at once, and stays from one game to the next.", "Sirve enseguida y se conserva de una partida a otra.", "Er wirkt sofort und bleibt von Spiel zu Spiel erhalten.", "Funziona subito e resta da una partita all'altra."],
    ["Les succès de RetroAchievements se gagnent en mode normal (softcore). Le mot de passe n'est pas conservé.", "The achievements of RetroAchievements are won in softcore mode. The password is not kept.", "Los logros de RetroAchievements se ganan en modo normal (softcore). La clave no se guarda.", "Die Erfolge von RetroAchievements gibt es im Softcore-Modus. Das Passwort wird nicht gespeichert.", "Gli obiettivi di RetroAchievements si vincono in modalità softcore. La password non viene salvata."],
    ["Votre compte RetroAchievements", "Your RetroAchievements account", "Tu cuenta de RetroAchievements", "Dein RetroAchievements-Konto", "Il tuo account RetroAchievements"],
    ["Nom", "Name", "Nombre", "Name", "Nome"],
    ["Mot de passe", "Password", "Clave", "Passwort", "Password"],
    ["Se connecter", "Log in", "Conectarse", "Anmelden", "Accedi"],
    ["Se déconnecter", "Log out", "Desconectarse", "Abmelden", "Esci"],
    ["Nom et mot de passe, s'il vous plaît", "Name and password, please", "Nombre y clave, por favor", "Name und Passwort, bitte", "Nome e password, per favore"],
    ["Connexion…", "Connecting…", "Conectando…", "Anmeldung…", "Accesso…"],
    ["Connexion réussie", "Connected to the account", "Conexión lograda", "Anmeldung gelungen", "Accesso riuscito"],
    ["Dossier des jeux", "Games folder", "Carpeta de juegos", "Spieleordner", "Cartella dei giochi"],
    ["Place prise par les mods", "Disk space of the mods", "Espacio de los mods", "Speicherplatz der Mods", "Spazio occupato dai mod"],
    ["Mods à effacer, ou à déplacer sur un autre disque.", "Mods to delete, or to move to another disk.", "Mods para borrar o mover a otro disco.", "Mods löschen oder auf ein anderes Laufwerk verschieben.", "Mod da eliminare o spostare su un altro disco."],
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{filter, ui};

    #[test]
    fn every_text_is_translated() {
        // The same in all languages, or not shown.
        let same = ["GAMEBANANA", "RETROACHIEVEMENTS", "MK-1601NATIVE", "START", "MODE", "MODS", "BACK+START", "FRANCAIS", "ENGLISH", "ESPANOL", "DEUTSCH", "ITALIANO", "CONNECTE", "APPDATA", "POST", "CARGO_PKG_VERSION", "SHELF", "BACK", "STATIC"];
        for code in [include_str!("ui.rs"), include_str!("win.rs"), include_str!("mods.rs"), include_str!("net.rs"), include_str!("zip.rs"), include_str!("console.rs"), include_str!("md.rs"), include_str!("filter.rs"), include_str!("cheats.rs"), include_str!("art.rs")] {
            for line in code.split("#[cfg(test)]").next().unwrap().split("#[test]").next().unwrap().lines().filter(|l| !l.trim_start().starts_with("//")) {
                // Bytes are not texts.
                for t in line.replace("b\"", "\"b:").split('"').skip(1).step_by(2).filter(|t| !t.starts_with("b:")) {
                    let shown = t.as_bytes().windows(4).any(|w| w.iter().all(u8::is_ascii_uppercase));
                    let t = t.replace("\\n", "\n");
                    assert!(!shown || find(&t, 0).is_some() || same.iter().any(|s| t.trim_matches(|c: char| !c.is_ascii_uppercase()).starts_with(s)), "{t}");
                }
            }
        }
    }

    #[test]
    fn the_menu_is_translated() {
        let known = |t: &str| assert!(find(t, 0).is_some(), "{t}");
        for r in MENU { for t in r { assert!(!t.is_empty() && t.matches("{}").count() == r[0].matches("{}").count(), "{t}"); } }
        let code = include_str!("pause.rs").split("#[cfg(test)]").next().unwrap();
        for start in ["tr(\"", "say!(\""] { for t in code.split(start).skip(1) { known(t.split('"').next().unwrap()); } }
        // Names that are the same everywhere stay out of the table.
        for t in filter::NAMES.into_iter().chain(ui::AHEAD).chain(ui::CHIP).chain(ui::FORCE).chain(ui::PLAYERS).chain(ui::DEAD.map(|d| d.0)) { known(t); }
        for t in ui::XBOX.into_iter().chain(ui::BUTTONS).filter(|t| t.len() > 5) { known(t); }
    }

    #[test]
    fn texts_fit() {
        for r in TEXTS {
            for t in r { assert!(t.is_ascii() && t.matches("{}").count() == r[0].matches("{}").count() && t.len() <= r[0].len().max(47) + 20 * (r[0].len() > 47) as usize, "{t}"); }
        }
        assert_eq!(fill("A {} B {}", &[&1, &"x"]), "A 1 B x");
        assert_eq!([0x040C, 0x0C0C, 0x0409, 0x0C0A, 0x0407, 0x0410, 0x0411].map(shown_in), [0, 0, 1, 2, 3, 4, 1]);
    }
}
