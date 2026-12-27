//! Translations of the texts the plugin shows at run time.
//!
//! The plugin API tells a plugin nothing about the app's language, so the user picks the plugin's
//! language with the `language` action of the `printer-profile` entry (user storage key `language`). English is the default and
//! the key: every text is written in English in the code, and `t` and `tf` look it up in the
//! table of the current language. A text missing from a table stays English.
//!
//! What stays English: the dialogs' titles, labels and descriptions and the panel's column
//! headings (they come from plugin.json, which the API cannot translate), body and feature names,
//! and the machine-readable reply values (status, fit, orientation) that scripts and tests read.
//!
//! To add a language: add a `Lang` variant with its code, a table like `DE`, and the choice in
//! the `language` field of `printer-profile` in plugin.json.

use std::cell::Cell;
use std::fmt::Display;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    En,
    De,
}

impl Lang {
    pub const ALL: [Lang; 2] = [Lang::En, Lang::De];

    pub fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::De => "de",
        }
    }

    pub fn from_code(code: &str) -> Option<Lang> {
        Lang::ALL.into_iter().find(|l| l.code() == code.trim())
    }

    fn table(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Lang::En => &[],
            Lang::De => DE,
        }
    }

    /// The decimal separator.
    pub fn decimal(self) -> char {
        match self {
            Lang::En => '.',
            Lang::De => ',',
        }
    }
}

thread_local! {
    static CURRENT: Cell<Lang> = const { Cell::new(Lang::En) };
}

/// Sets the language for the rest of this call.
pub fn set(lang: Lang) {
    CURRENT.with(|c| c.set(lang));
}

pub fn current() -> Lang {
    CURRENT.with(Cell::get)
}

/// The language stored in user storage; English when nothing valid is stored.
pub fn from_stored(stored: Option<&str>) -> Lang {
    stored
        .map(|s| s.trim().trim_matches('"'))
        .and_then(Lang::from_code)
        .unwrap_or(Lang::En)
}

fn lookup(lang: Lang, en: &str) -> Option<&'static str> {
    lang.table().iter().find(|(k, _)| *k == en).map(|(_, v)| *v)
}

/// `en` in the current language.
pub fn t(en: &str) -> String {
    lookup(current(), en).map_or_else(|| en.to_string(), str::to_string)
}

/// `en` in the current language, with `{0}`, `{1}`… replaced by `args`.
pub fn tf(en: &str, args: &[&dyn Display]) -> String {
    let mut out = t(en);
    for (i, a) in args.iter().enumerate() {
        out = out.replace(&format!("{{{i}}}"), &a.to_string());
    }
    out
}

/// A number with up to `places` decimals, trailing zeros removed, in the current language.
pub fn decimal(n: f64, places: usize) -> String {
    let text = format!("{n:.places$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        text
    };
    text.replace('.', &current().decimal().to_string())
}

/// German.
const DE: &[(&str, &str)] = &[
    // common input checks
    ("must be a number", "muss eine Zahl sein"),
    (
        "must be between {0} and {1}",
        "muss zwischen {0} und {1} liegen",
    ),
    ("must be text", "muss Text sein"),
    ("must be `{0}` or `{1}`", "muss `{0}` oder `{1}` sein"),
    ("must be an object", "muss ein Objekt sein"),
    ("must be true or false", "muss wahr oder falsch sein"),
    ("must be a whole number", "muss eine ganze Zahl sein"),
    ("pick faces only", "nur Flächen wählen"),
    ("pick bodies only", "nur Körper wählen"),
    ("pick at least one body", "mindestens einen Körper wählen"),
    ("pick at least one face", "mindestens eine Fläche wählen"),
    (
        "at most 16 bodies at once",
        "höchstens 16 Körper auf einmal",
    ),
    (
        "the selection has no valid point",
        "die Auswahl hat keinen gültigen Punkt",
    ),
    ("unknown entry `{0}`", "unbekannter Eintrag `{0}`"),
    ("no body named `{0}`", "kein Körper namens `{0}`"),
    ("done", "fertig"),
    // heat-set insert hole
    ("unknown size `{0}`", "unbekannte Größe `{0}`"),
    (
        "a custom size needs a hole diameter above 0",
        "eine eigene Größe braucht einen Bohrungsdurchmesser über 0",
    ),
    (
        "pick at least one point on a face",
        "mindestens einen Punkt auf einer Fläche wählen",
    ),
    (
        "at most 64 holes at once",
        "höchstens 64 Bohrungen auf einmal",
    ),
    ("Saved default for {0}", "Gespeicherter Standard für {0}"),
    ("Table value", "Tabellenwert"),
    ("Default", "Standard"),
    (
        "Custom size: enter the diameter",
        "Eigene Größe: Durchmesser eingeben",
    ),
    (
        "Placeholder {0}: enter the length from the data sheet",
        "Platzhalter {0}: Länge aus dem Datenblatt eingeben",
    ),
    (
        "must be deeper than the insert hole ({0} mm)",
        "muss tiefer als die Einsatzbohrung ({0} mm) sein",
    ),
    // nut pocket & insert boss
    ("must be `hex` or `square`", "muss `hex` oder `square` sein"),
    (
        "a custom size needs an across-flats width above 0",
        "eine eigene Größe braucht eine Schlüsselweite über 0",
    ),
    (
        "a custom size needs a nut height above 0",
        "eine eigene Größe braucht eine Mutternhöhe über 0",
    ),
    (
        "pocket depth must be above 0",
        "Taschentiefe muss über 0 liegen",
    ),
    (
        "must be deeper than pocket plus bridge ({0} mm)",
        "muss tiefer als Tasche plus Brückenschicht ({0} mm) sein",
    ),
    (
        "at most 64 pockets at once",
        "höchstens 64 Taschen auf einmal",
    ),
    (
        "at most 64 bosses at once",
        "höchstens 64 Dome auf einmal",
    ),
    ("the selection has no valid body", "die Auswahl hat keinen gültigen Körper"),
    ("the selection has no valid face", "die Auswahl hat keine gültige Fläche"),
    ("pick flat faces only", "nur ebene Flächen wählen"),
    ("must be above 0", "muss über 0 liegen"),
    (
        "must be smaller than boss height ({0} mm)",
        "muss kleiner als die Domhöhe ({0} mm) sein",
    ),
    (
        "must reach at least to the nut slot ({0} mm)",
        "muss mindestens bis zum Mutternschlitz ({0} mm) reichen",
    ),
    (
        "must be smaller than slot offset ({0} mm)",
        "muss kleiner als der Schlitzabstand ({0} mm) sein",
    ),
    (
        "must be longer than half the nut width ({0} mm)",
        "muss länger als die halbe Mutternbreite ({0} mm) sein",
    ),
    (
        "at most 64 slots at once",
        "höchstens 64 Schlitze auf einmal",
    ),
    // print orientation
    (
        "no flat face to rest on",
        "keine ebene Fläche zum Aufliegen",
    ),
    (
        "{0}: no flat face to rest on",
        "{0}: keine ebene Fläche zum Aufliegen",
    ),
    (
        "{0}: best face {1} (overhang {2} mm², contact {3} mm², height {4} mm)",
        "{0}: beste Fläche {1} (Überhang {2} mm², Auflage {3} mm², Höhe {4} mm)",
    ),
    (", turned onto it", ", darauf gedreht"),
    (", set as print face", ", als Druckfläche gesetzt"),
    ("{0}: face {1} of {2}", "{0}: Fläche {1} von {2}"),
    // preflight
    ("OK", "OK"),
    ("Too big", "Zu groß"),
    ("Not closed", "Nicht geschlossen"),
    ("Needs supports", "Braucht Stützen"),
    ("Overlaps another body", "Überschneidet anderen Körper"),
    ("Touches another body", "Berührt anderen Körper"),
    ("Gap below clearance", "Spalt unter dem Spiel"),
    ("overlaps {0}", "überschneidet {0}"),
    ("{0} to {1}", "{0} zu {1}"),
    (
        "{0} mm (from the tolerance calibration)",
        "{0} mm (aus der Toleranz-Kalibrierung)",
    ),
    (
        "none saved: only overlapping and touching bodies are flagged",
        "keins gespeichert: nur sich überschneidende und berührende Körper werden markiert",
    ),
    ("fits", "passt"),
    ("fits turned 90° on the bed", "passt um 90° gedreht"),
    ("too big", "zu groß"),
    ("height fits", "Höhe passt"),
    ("too tall", "zu hoch"),
    ("print face {0}", "Druckfläche {0}"),
    ("as modelled (+Z)", "wie modelliert (+Z)"),
    ("Find best orientation", "Beste Ausrichtung suchen"),
    ("Chamfer rounds facing down", "Rundungen nach unten fasen"),
    ("Split for printer", "Für den Drucker teilen"),
    (
        "pick a body in the Preflight table first",
        "zuerst einen Körper in der Preflight-Tabelle wählen",
    ),
    ("must be a body name", "muss ein Körpername sein"),
    (
        "{0}: nothing to fix automatically ({1})",
        "{0}: nichts automatisch zu beheben ({1})",
    ),
    ("height {0}", "Höhe {0}"),
    ("Total", "Summe"),
    ("up to date", "aktuell"),
    (
        "design changed: press Refresh",
        "Konstruktion geändert: Refresh drücken",
    ),
    (
        "{0} mm, {1} g/cm³, {2} % fill, {3} per kg",
        "{0} mm, {1} g/cm³, {2} % Füllung, {3} pro kg",
    ),
    // tolerance calibration
    (
        "the last hole would have {0} mm clearance; at most {1} mm",
        "die letzte Bohrung hätte {0} mm Spiel; höchstens {1} mm",
    ),
    (
        "Print plate and pin, try the pin in each hole (hole 1 has one dot) and save the clearance of the first hole it slides in with Save test result.",
        "Platte und Zapfen drucken, den Zapfen in jeder Bohrung probieren (Bohrung 1 hat einen Punkt) und das Spiel der ersten Bohrung, in die er gleitet, mit Save test result speichern.",
    ),
    ("at most {0} characters", "höchstens {0} Zeichen"),
    (
        "enter the clearance that fitted",
        "das passende Spiel eingeben",
    ),
    (
        "Empty: the active profile, {0} ({1} mm).",
        "Leer: das aktive Profil, {0} ({1} mm).",
    ),
    (
        "No clearance saved yet: print the tolerance test and save one, or enter a clearance below.",
        "Noch kein Spiel gespeichert: den Toleranztest drucken und eines speichern oder unten ein Spiel eingeben.",
    ),
    (
        "at most {0} faces at once",
        "höchstens {0} Flächen auf einmal",
    ),
    ("must be `one` or `both`", "muss `one` oder `both` sein"),
    (
        "no clearance saved yet: print the tolerance test and save one, or enter a clearance",
        "noch kein Spiel gespeichert: den Toleranztest drucken und eines speichern oder ein Spiel eingeben",
    ),
    (
        "no clearance saved for `{0}`",
        "kein Spiel für `{0}` gespeichert",
    ),
    ("Active profile", "Aktives Profil"),
    // insert test
    (
        "must be `clearance` or `insert`",
        "muss `clearance` oder `insert` sein",
    ),
    (
        "Print the plate, press an insert into each hole (hole 1 has one dot) and save the hole it sits in best with Save test result.",
        "Platte drucken, in jedes Loch einen Einsatz einschmelzen (Loch 1 hat einen Punkt) und das Loch, in dem er am besten sitzt, mit Save test result speichern.",
    ),
    (
        "no insert test made yet: enter the diameter",
        "noch keine Einsatz-Testplatte erzeugt: den Durchmesser eingeben",
    ),
    (
        "the last plate has holes 1 to {0}",
        "die letzte Platte hat die Löcher 1 bis {0}",
    ),
    (
        "choose the hole that fitted, or enter its diameter",
        "das passende Loch wählen oder seinen Durchmesser eingeben",
    ),
    ("Holes: {0} mm.", "Löcher: {0} mm."),
    (
        "No insert test made yet: enter size and diameter below, or make one with Tolerance test.",
        "Noch keine Einsatz-Testplatte erzeugt: unten Größe und Durchmesser eingeben oder mit Tolerance test eine anlegen.",
    ),
    ("Enter the diameter", "Durchmesser eingeben"),
    (
        "{0}, hole {1} (dots: {1}): {2} mm",
        "{0}, Loch {1} (Punkte: {1}): {2} mm",
    ),
    (
        "The holes of your last insert test plate.",
        "Die Löcher deiner letzten Einsatz-Testplatte.",
    ),
    // printer profiles
    ("must be printable text", "muss druckbarer Text sein"),
    (
        "at most {0} profiles: delete one first",
        "höchstens {0} Profile: erst eines löschen",
    ),
    (
        "no profile named `{0}`: enter a new name in the field below",
        "kein Profil namens `{0}`: einen neuen Namen in das Feld darunter eingeben",
    ),
    (
        "must be `save`, `delete`, `reset-holes` or `language`",
        "muss `save` oder `delete` sein",
    ),
    (
        "`{0}` exists already: choose it as the profile",
        "`{0}` gibt es schon: als Profil auswählen",
    ),
    (
        "the only profile cannot be deleted",
        "das einzige Profil kann nicht gelöscht werden",
    ),
    ("{0} (active)", "{0} (aktiv)"),
    ("Saved clearance: {0} mm.", "Gespeichertes Spiel: {0} mm."),
    (
        "No clearance saved for this profile yet.",
        "Für dieses Profil ist noch kein Spiel gespeichert.",
    ),
    (
        "Your profiles: {0}. A new name makes a new profile.",
        "Deine Profile: {0}. Ein neuer Name legt ein neues Profil an.",
    ),
    // split for printer
    (
        "must be `filament`, `pins` or `none`",
        "muss `filament`, `pins` oder `none` sein",
    ),
    (
        "leaves less than 5 mm of the build plate",
        "lässt weniger als 5 mm der Druckplatte übrig",
    ),
    (
        "would make {0} pieces; at most {1}",
        "ergäbe {0} Teile; höchstens {1}",
    ),
    (
        "not a closed solid: no dowel holes",
        "kein geschlossener Volumenkörper: keine Dübelbohrungen",
    ),
    (
        "pieces too short for dowel holes",
        "Teile zu kurz für Dübelbohrungen",
    ),
    (
        "turn the pieces 90° on the build plate",
        "die Teile um 90° gedreht auf die Druckplatte legen",
    ),
    (
        "taller than the printer; allow height splitting",
        "höher als der Drucker; Teilen der Höhe erlauben",
    ),
    (
        "{0} cut face(s) had no room for a dowel",
        "{0} Schnittfläche(n) ohne Platz für einen Dübel",
    ),
    (
        "print {0} pin(s) Ø {1} mm, {2} mm long",
        "{0} Stift(e) Ø {1} mm drucken, {2} mm lang",
    ),
    (
        "cut {0} filament piece(s) {1} mm long; holes Ø {2} mm",
        "{0} Filamentstück(e) zu {1} mm schneiden; Bohrungen Ø {2} mm",
    ),
    ("{0}: dowel holes", "{0}: Dübelbohrungen"),
    ("{0}: splitting", "{0}: teilen"),
    (
        "{0}: {1} piece(s), {2} dowel hole(s)",
        "{0}: {1} Teil(e), {2} Dübelbohrung(en)",
    ),
    // elephant-foot chamfer
    ("no flat face at the bottom", "keine ebene Fläche unten"),
    (
        "{0}: {1} bottom edge(s) chamfered by {2} mm",
        "{0}: {1} untere Kante(n) um {2} mm angefast",
    ),
    // printable edges
    ("no rounded edge overhangs", "keine Rundung hängt über"),
    (
        "{0} round(s) were left: they form a chain with other rounds. Change the fillet in the timeline.",
        "{0} Rundung(en) bleiben: Sie hängen mit anderen Rundungen zusammen. Verrundung in der Zeitleiste ändern.",
    ),
    (
        "{0} other rounded face(s) overhang and were left as they are",
        "{0} andere gerundete Fläche(n) hängen über und bleiben, wie sie sind",
    ),
    (
        "{0} inside round(s) overhang and were left as they are",
        "{0} Innenrundung(en) hängen über und bleiben, wie sie sind",
    ),
    (
        "{0} round(s) would still overhang as a 45° chamfer and were left",
        "{0} Rundung(en) hingen auch als 45°-Fase noch über und bleiben",
    ),
    (
        "{0}: {1} downward round(s) turned into 45° chamfers",
        "{0}: {1} nach unten zeigende Rundung(en) in 45°-Fasen umgewandelt",
    ),
    // print-in-place hinge
    (
        "must be an odd whole number",
        "muss eine ungerade ganze Zahl sein",
    ),
    (
        "at most {0} mm for this knuckle diameter and clearance",
        "höchstens {0} mm bei diesem Gelenkdurchmesser und Spiel",
    ),
    (
        "at most half the knuckle diameter ({0} mm)",
        "höchstens der halbe Gelenkdurchmesser ({0} mm)",
    ),
    (
        "at least {0} mm for this knuckle diameter",
        "mindestens {0} mm bei diesem Gelenkdurchmesser",
    ),
    (
        "too many for this length: each knuckle would be {0} mm",
        "zu viele für diese Länge: Jedes Gelenkstück wäre {0} mm lang",
    ),
    (
        "0: the saved clearance, {0} mm.",
        "0: das gespeicherte Spiel, {0} mm.",
    ),
    (
        "0: {0} mm. Save your own with the tolerance test.",
        "0: {0} mm. Eigenes Spiel mit dem Toleranztest speichern.",
    ),
    (
        "the leaves are only {0} mm apart: check the hinge before printing",
        "die Flügel sind nur {0} mm voneinander entfernt: Scharnier vor dem Druck prüfen",
    ),
    (
        "the gap between the leaves could not be measured",
        "der Spalt zwischen den Flügeln ließ sich nicht messen",
    ),
    (
        "Print it lying as built, knuckles on the plate, without supports. Break it loose by bending the leaves once.",
        "So liegend drucken, wie gebaut, Gelenk auf der Platte, ohne Stützen. Danach einmal durchbiegen, damit es sich löst.",
    ),
    (
        "Print-in-place hinge with {0} mm clearance",
        "Print-in-place-Scharnier mit {0} mm Spiel",
    ),
    // part label
    (
        "pick one point on a flat face",
        "einen Punkt auf einer ebenen Fläche wählen",
    ),
    ("pick a flat face", "eine ebene Fläche wählen"),
    ("one line only", "nur eine Zeile"),
    (
        "must be `sunk`, `raised` or `inlay`",
        "muss `sunk`, `raised` oder `inlay` sein",
    ),
    (
        "pick at least one closed area of a sketch",
        "mindestens eine geschlossene Fläche einer Skizze wählen",
    ),
    (
        "pick areas of one sketch only",
        "nur Flächen aus einer einzigen Skizze wählen",
    ),
    (
        "pick areas of a flat sketch",
        "Flächen einer ebenen Skizze wählen",
    ),
    (
        "the sketch must lie on the picked face or parallel to it",
        "die Skizze muss auf der gewählten Fläche liegen oder parallel zu ihr sein",
    ),
    (
        "pick a colour from the list",
        "eine Farbe aus der Liste wählen",
    ),
    (
        "Export both bodies together and keep them in place in the slicer as parts of one object; give the inlay its own filament.",
        "Beide Körper zusammen exportieren und im Slicer als Teile eines Objekts an ihrem Platz lassen; der Einlage ein eigenes Filament geben.",
    ),
    // living hinge
    (
        "pick one point on the top face",
        "einen Punkt auf der Oberseite wählen",
    ),
    (
        "pick the top face: the thin web must lie on the plate",
        "die Oberseite wählen: Der dünne Steg muss auf der Platte liegen",
    ),
    ("must be `x` or `y`", "muss `x` oder `y` sein"),
    (
        "too wide for this plate: at most {0} mm with this web",
        "zu breit für diese Platte: höchstens {0} mm bei diesem Steg",
    ),
    (
        "Print flat with the groove up, so the web lies on the plate. PP and PETG bend many times; PLA cracks after a few bends.",
        "Flach drucken, Nut nach oben, damit der Steg auf der Platte liegt. PP und PETG halten viele Biegungen aus, PLA bricht nach wenigen.",
    ),
    // knurl
    (
        "pick one point on a round outer face",
        "einen Punkt auf einer runden Außenfläche wählen",
    ),
    (
        "pick an outer face, not a hole",
        "eine Außenfläche wählen, keine Bohrung",
    ),
    (
        "at most {0} mm for this diameter",
        "höchstens {0} mm bei diesem Durchmesser",
    ),
    (
        "gives {0} grooves on this diameter; {1} to {2} work",
        "ergibt {0} Rillen bei diesem Durchmesser; {1} bis {2} gehen",
    ),
    (
        "too deep for this pitch: the grooves would merge. At most {0} mm.",
        "zu tief für diese Teilung: Die Rillen würden verschmelzen. Höchstens {0} mm.",
    ),
    (
        "must be `straight` or `diamond`",
        "muss `straight` oder `diamond` sein",
    ),
    (
        "at least {0} mm for diamonds",
        "mindestens {0} mm bei Rauten",
    ),
    (
        "too deep for this pitch: at most {0} mm",
        "zu tief für diese Teilung: höchstens {0} mm",
    ),
    (
        "too coarse for a face {0} mm long: two rows of diamonds must fit",
        "zu grob für eine {0} mm lange Fläche: Zwei Reihen Rauten müssen passen",
    ),
    (
        "too coarse for this diameter at {0} mm depth: use a finer pitch or more depth",
        "zu grob für diesen Durchmesser bei {0} mm Tiefe: feinere Teilung oder mehr Tiefe wählen",
    ),
    (
        "gives {0} diamonds; at most {1} work. Use a coarser pitch.",
        "ergibt {0} Rauten; höchstens {1} gehen. Gröbere Teilung wählen.",
    ),
    (
        "diamonds need a face that is round all the way, without holes, flats or slots",
        "Rauten brauchen eine rundum geschlossene runde Fläche ohne Löcher, Abflachungen oder Nuten",
    ),
    // arrange on plate
    (
        "bigger than the bed: {0}. Split them with Split for printer.",
        "größer als das Druckbett: {0}. Mit „Split for printer“ teilen.",
    ),
    // lightweight pattern
    (
        "must be `hexagon`, `diamond`, `circle` or `voronoi`",
        "muss `hexagon`, `diamond`, `circle` oder `voronoi` sein",
    ),
    (
        "too small for this face: about {0} cells, at most {1}. Use at least {2} mm.",
        "zu klein für diese Fläche: etwa {0} Zellen, höchstens {1}. Mindestens {2} mm wählen.",
    ),
    (
        "pick a point on the face's material, away from holes and edges",
        "einen Punkt auf dem Material der Fläche wählen, nicht an Bohrungen und Kanten",
    ),
    (
        "On a wall the top of each circle overhangs; hexagons or diamonds print cleaner.",
        "An einer Wand hängt die Oberseite jedes Kreises über; Waben oder Rauten drucken sauberer.",
    ),
    (
        "On a wall some Voronoi cells have flat tops that must bridge.",
        "An einer Wand haben manche Voronoi-Zellen flache Oberseiten, die überbrückt werden müssen.",
    ),
    (
        "The pockets open downwards: their ceilings bridge up to {0} mm.",
        "Die Taschen öffnen nach unten: Ihre Decken überbrücken bis zu {0} mm.",
    ),
    (
        "Webs one line wide are fragile; two lines are stronger.",
        "Stege aus einer Linie sind empfindlich; zwei Linien halten mehr.",
    ),
    // snap-fit pair
    (
        "pick a face of the other part: arm and window belong to two bodies",
        "eine Fläche des anderen Teils wählen: Arm und Fenster gehören zu zwei Körpern",
    ),
    (
        "must be shorter than the arm",
        "muss kürzer als der Arm sein",
    ),
    (
        "pick a face along the X, Y or Z axis: the window is cut as a box",
        "eine Fläche entlang der X-, Y- oder Z-Achse wählen: Das Fenster wird als Quader geschnitten",
    ),
    (
        "pick a wall at right angles to the arm's face, facing the arm",
        "eine Wand im rechten Winkel zur Fläche des Arms wählen, die zum Arm zeigt",
    ),
    (
        "the catch would not reach into this wall: pick the wall's face that the arm runs along",
        "der Haken würde diese Wand nicht erreichen: die Wandfläche wählen, an der der Arm entlangläuft",
    ),
    (
        "Strain {0} % is above the {1} % allowed: the arm may break. Make it at least {2} mm long, or thinner, or the catch shallower.",
        "Dehnung {0} % liegt über den erlaubten {1} %: Der Arm kann brechen. Mindestens {2} mm lang machen, dünner oder den Haken flacher.",
    ),
    (
        "The arm stands upright when printed and bends across its layers, where it breaks easily. Print the part so the arm lies flat.",
        "Der Arm steht beim Druck aufrecht und biegt sich quer zu den Schichten, dort bricht er leicht. Das Teil so drucken, dass der Arm flach liegt.",
    ),
    // flexures
    (
        "must be `serpentine` or `parallel`",
        "muss `serpentine` oder `parallel` sein",
    ),
    (
        "must be more than twice the blade thickness",
        "muss mehr als die doppelte Blattdicke sein",
    ),
    (
        "Print flat as laid out, so the blades bend within their layers. Stiffness and travel are estimates for the modulus given; check them on a print.",
        "Flach drucken wie angelegt, damit sich die Blätter innerhalb ihrer Schichten biegen. Steifigkeit und Federweg sind Schätzwerte für den angegebenen Modul; am Druck prüfen.",
    ),
    (
        "Blades thinner than two lines may print with gaps; set the blade to a whole number of your slicer's lines.",
        "Blätter dünner als zwei Linien können mit Lücken drucken; die Blattdicke auf ganze Linien des Slicers setzen.",
    ),
    // cable channel
    (
        "too narrow for the lid's lips: at least twice wall and fit, plus 1 mm",
        "zu schmal für die Lippen des Deckels: mindestens zweimal Wand und Passung, plus 1 mm",
    ),
    (
        "must be lower than the inside",
        "muss niedriger als der Innenraum sein",
    ),
    (
        "must leave 1 mm of floor on each side",
        "muss auf jeder Seite 1 mm Boden lassen",
    ),
    (
        "must leave wall between the exits: at least the exit width plus two walls",
        "muss Wand zwischen den Ausgängen lassen: mindestens Ausgangsbreite plus zwei Wände",
    ),
    (
        "Longer than your bed ({0} mm): split it with Split for printer.",
        "Länger als dein Druckbett ({0} mm): mit „Split for printer“ teilen.",
    ),
    (
        "The lid is a press fit: print a short piece first and adjust Fit if it is too tight or too loose.",
        "Der Deckel ist eine Presspassung: erst ein kurzes Stück drucken und die Passung anpassen, falls er zu fest oder zu locker sitzt.",
    ),
    // hose barb
    (
        "must be 0 (same as the first end) or at least 2",
        "muss 0 (wie das erste Ende) oder mindestens 2 sein",
    ),
    (
        "leaves no bore: the smaller hose diameter must be at least two walls plus 1 mm",
        "lässt keine Bohrung: der kleinere Schlauchdurchmesser muss mindestens zwei Wände plus 1 mm sein",
    ),
    (
        "must be at least {0} mm: 2 mm wider than the largest barb",
        "muss mindestens {0} mm sein: 2 mm breiter als der größte Widerhaken",
    ),
    (
        "too low for the hex's 45° underside: at least {0} mm",
        "zu niedrig für die 45°-Unterseite des Sechskants: mindestens {0} mm",
    ),
    (
        "Print upright as built, the larger end down: no supports needed.",
        "Stehend wie angelegt drucken, das größere Ende unten: keine Stützen nötig.",
    ),
    (
        "Set enough walls in your slicer that the barbs print solid, without infill; otherwise it can leak.",
        "Im Slicer so viele Wände einstellen, dass die Widerhaken massiv ohne Füllung drucken; sonst kann es undicht sein.",
    ),
    (
        "The ends were swapped so the larger one is at the bottom.",
        "Die Enden wurden getauscht, damit das größere unten ist.",
    ),
    // print notes
    (
        "no body named `{0}` in the design",
        "kein Körper namens `{0}` in der Konstruktion",
    ),
    (
        "the design has no bodies",
        "die Konstruktion hat keine Körper",
    ),
    (
        "Print on face {0} (set as print face; Send to Slicer and STL or 3MF export lay it down).",
        "Auf Fläche {0} drucken (als Druckfläche gesetzt; Send to Slicer sowie STL- und 3MF-Export legen den Körper darauf).",
    ),
    (
        "Print as modelled, bottom down.",
        "Wie modelliert drucken, Unterseite nach unten.",
    ),
    (
        "Not a closed body: repair it before slicing.",
        "Kein geschlossener Körper: vor dem Slicen reparieren.",
    ),
    ("Overhang not measured.", "Überhang nicht gemessen."),
    (
        "Needs supports: about {0} mm² overhang steeper than 45°.",
        "Braucht Stützen: etwa {0} mm² Überhang flacher als 45°.",
    ),
    ("No supports needed.", "Keine Stützen nötig."),
    (
        "Turn it 90° on the bed to fit.",
        "Um 90° gedreht passt er aufs Druckbett.",
    ),
    (
        "Too big for your printer ({0} mm): split it with Split for printer.",
        "Zu groß für deinen Drucker ({0} mm): mit „Split for printer“ teilen.",
    ),
    ("Size: {0} mm.", "Größe: {0} mm."),
    (
        "Filament: about {0} g ({1} m), cost about {2}.",
        "Filament: etwa {0} g ({1} m), Kosten etwa {2}.",
    ),
    (
        "Print notes for {0} at {1}% material (FDM Toolkit):",
        "Druckhinweise für {0} bei {1} % Material (FDM Toolkit):",
    ),
    (
        "Together: about {0} g filament, cost about {1}.",
        "Zusammen: etwa {0} g Filament, Kosten etwa {1}.",
    ),
    // fit pocket
    ("pick one body", "einen Körper wählen"),
    (
        "must be another body than the holder",
        "muss ein anderer Körper als die Halterung sein",
    ),
    (
        "does not reach into the holder: move it where the pocket goes",
        "ragt nicht in die Halterung: dorthin schieben, wo die Aufnahme hin soll",
    ),
    (
        "No clearance saved yet: 0.3 mm used. Print the tolerance test and save yours for a better fit.",
        "Noch kein Spiel gespeichert: 0,3 mm verwendet. Für eine bessere Passung den Toleranztest drucken und dein Spiel speichern.",
    ),
    (
        "The part is enclosed: print the holder in two halves (Split for printer) or turn on Opening, so the part can go in.",
        "Das Teil ist ringsum eingeschlossen: die Halterung in zwei Hälften drucken (Split for printer) oder „Opening“ einschalten, damit das Teil hineinpasst.",
    ),
    (
        "The part body is kept; hide it or leave it out of the export before printing.",
        "Der Teilkörper bleibt erhalten; vor dem Druck ausblenden oder beim Export weglassen.",
    ),
    // teardrop & counterbore
    ("at most {0} holes at once", "höchstens {0} Bohrungen auf einmal"),
    ("a custom hole needs a diameter above 0", "eine eigene Bohrung braucht einen Durchmesser über 0"),
    ("unknown screw size", "unbekannte Schraubengröße"),
    (
        "Teardrop hole Ø {0} mm ({1}×) with 45° support-free roof.",
        "Tropfenbohrung Ø {0} mm ({1}×) mit 45°-Stützfrei-Dach.",
    ),
    (
        "custom counterbore requires head_diameter, shank_diameter, and head_depth above 0",
        "eigene Senkung braucht head_diameter, shank_diameter und head_depth über 0",
    ),
    ("must be larger than shank_diameter", "muss größer als shank_diameter sein"),
    (
        "must be deeper than head_depth + layer_height + 0.5 mm",
        "muss tiefer sein als head_depth + layer_height + 0,5 mm",
    ),
    (
        "Counterbore with {0} mm sacrificial bridge membrane ({1}×). Punch or drill through after printing.",
        "Senkbohrung mit {0} mm Opferschicht-Membran ({1}×). Nach dem Druck durchstoßen oder aufbohren.",
    ),
    // language
    ("Plugin language: English", "Plugin-Sprache: Deutsch"),
    ("must be `en` or `de`", "muss `en` oder `de` sein"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn placeholders(s: &str) -> Vec<String> {
        let mut out: Vec<String> = (0..10)
            .map(|i| format!("{{{i}}}"))
            .filter(|p| s.contains(p.as_str()))
            .collect();
        out.sort();
        out
    }

    #[test]
    fn tables_are_consistent() {
        for lang in Lang::ALL {
            let table = lang.table();
            for (i, (en, tr)) in table.iter().enumerate() {
                assert!(!tr.is_empty(), "{en}");
                assert_eq!(placeholders(en), placeholders(tr), "{en}");
                assert!(table[..i].iter().all(|(k, _)| k != en), "duplicate {en}");
            }
        }
    }

    #[test]
    fn english_is_the_default_and_the_fallback() {
        set(Lang::En);
        assert_eq!(t("Too big"), "Too big");
        assert_eq!(
            tf("must be between {0} and {1}", &[&1, &2]),
            "must be between 1 and 2"
        );
        set(Lang::De);
        assert_eq!(t("Too big"), "Zu groß");
        assert_eq!(
            tf("must be between {0} and {1}", &[&1, &2]),
            "muss zwischen 1 und 2 liegen"
        );
        assert_eq!(t("not in any table"), "not in any table");
        set(Lang::En);
    }

    #[test]
    fn errors_and_notes_follow_the_language() {
        use crate::heat_set::PlanError;
        use serde_json::json;
        set(Lang::De);
        let e = crate::split::request(&json!({"bodies": ["A"], "margin": 99}));
        assert_eq!(
            e,
            Err(PlanError::Field {
                field: "margin",
                reason: "muss zwischen 0 und 50 liegen".into()
            })
        );
        let e = crate::tolerance::apply(&json!({"faces": [{"type": "edge"}]}), &json!({}));
        assert_eq!(
            e.err(),
            Some(PlanError::Field {
                field: "faces",
                reason: "nur Flächen wählen".into()
            })
        );
        assert_eq!(
            crate::tolerance::apply_patches(&json!({}))["profile"]["hint"],
            json!(
                "Noch kein Spiel gespeichert: den Toleranztest drucken und eines speichern oder unten ein Spiel eingeben."
            )
        );
        let data = crate::preflight::stale_data();
        assert_eq!(
            data[0].1,
            crate::preflight::Cell::Text("Konstruktion geändert: Refresh drücken".into())
        );
        set(Lang::En);
    }

    #[test]
    fn numbers_and_codes() {
        set(Lang::De);
        assert_eq!(decimal(4.10, 2), "4,1");
        assert_eq!(decimal(5.0, 2), "5");
        set(Lang::En);
        assert_eq!(decimal(4.126, 2), "4.13");
        assert_eq!(decimal(12.0, 0), "12");
        assert_eq!(from_stored(Some("de")), Lang::De);
        assert_eq!(from_stored(Some("\"de\"")), Lang::De);
        assert_eq!(from_stored(Some("xx")), Lang::En);
        assert_eq!(from_stored(None), Lang::En);
    }
}
