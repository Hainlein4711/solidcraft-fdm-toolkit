# FDM-Werkzeugkasten für SolidCraft

Ein Plugin für [SolidCraft](https://solidcraft.io/) mit Konstruktionshilfen für den FDM-3D-Druck. Alle Werkzeuge stecken in einem Plugin und werden über eine URL installiert.

## Installieren

In SolidCraft **Preferences › Plugins › Install from URL…** wählen und eingeben:

```text
Hainlein4711/solidcraft-fdm-toolkit
```

SolidCraft lädt das Zip aus dem neuesten Release, zeigt die angeforderten Rechte und installiert nach Bestätigung. Neue Versionen bietet SolidCraft danach selbst an. Das Plugin verlangt keine Ordner, keine Befehlsgruppen und kein Netzwerk.

## Werkzeuge

### Gewindeeinsatz-Bohrung (`fdm-toolkit.heat-set-hole`)

Bohrt an gewählten Punkten auf Flächen je eine Aufnahme für einen Gewindeeinsatz aus Messing, der mit dem Lötkolben eingeschmolzen wird. Die Bohrung geht senkrecht in die Fläche und entsteht über den eingebauten Befehl `solid.hole`; sie erscheint also als normale Bohrung in der Zeitleiste.

| Feld | Bedeutung | Vorbelegung |
|---|---|---|
| Positionen | Punkte auf Flächen, je ein Loch | – |
| Gewinde | M2, M3, M3,5, M4, M5, M6 oder eigene Größe | M3 |
| Bohrungsdurchmesser | 0 = Wert der Größe, sonst eigener Wert | gespeicherter Standard, sonst Tabelle |
| Länge des Einsatzes | laut Datenblatt | gespeicherter Standard, sonst 6 mm (Platzhalter) |
| Tiefenreserve | zusätzliche Tiefe für verdrängtes Material | gespeicherter Standard, sonst 1 mm |
| Einführfase | Fasenbreite am Rand, 90°, 0 = keine | gespeicherter Standard, sonst 0,5 mm |
| Als Standard für diese Größe speichern | merkt sich die vier Maße für die gewählte Größe | aus |

### Eigene Maße

Wer andere Einsätze nutzt, trägt die Maße einmal ein und setzt den Haken **Als Standard für diese Größe speichern**. Ab dann füllt das Formular bei dieser Größe die eigenen Werte vor, und unter jedem Feld steht, ob der Wert gespeichert ist oder aus der Tabelle kommt. Die Werte gelten pro Benutzer in allen Konstruktionen und liegen im Benutzerspeicher von SolidCraft (`plugin-user-data/fdm-toolkit.json` im Einstellungsordner).

**Gespeicherte Maße zurücksetzen** (`fdm-toolkit.reset-sizes`) löscht die eigenen Werte einer Größe oder aller Größen; danach gelten wieder die Tabellenwerte. Beim Entfernen des Plugins fragt SolidCraft, ob die gespeicherten Werte mit gelöscht werden sollen.

Aufrufe über Skripte oder MCP nutzen dieselben gespeicherten Werte für weggelassene Felder.

Bohrungsdurchmesser (Startwerte):

| Gewinde | M2 | M3 | M3,5 | M4 | M5 | M6 |
|---|---|---|---|---|---|---|
| Ø mm | 3,2 | 4,0 | 4,8 | 5,6 | 6,4 | 8,0 |

Quelle: [Accu, Threaded insert hole size charts for 3D printing](https://accu-components.com/p/488-threaded-insert-hole-size-charts-for-3d-printing-pla-petg-resin), Heat-Set-Tabelle (M3 bis M6, Toleranz −0/+0,1 mm); für M2 nennt dieselbe Seite 3,0 bis 3,2 mm. Einsätze anderer Hersteller weichen ab. Werte mit dem Datenblatt des eigenen Einsatzes abgleichen und einen Probedruck machen. Die Standardlänge von 6 mm ist ein Platzhalter, bis eine eigene Länge gespeichert ist.

Bekannte Grenze: Beim Bearbeiten in der Zeitleiste öffnet sich das Formular der Bohrung, nicht das des Plugins.

## Bauen

Voraussetzungen: Rust (die Version steht in `crate/rust-toolchain.toml`, mit Ziel `wasm32-unknown-unknown`), `wasm-tools` (`cargo install wasm-tools`) und `solidcraft-cli`.

```sh
./build.sh
```

Das Skript führt die Unit-Tests aus, baut die Komponente, prüft das Paket mit `solidcraft-cli plugin check`, führt die Testfälle aus `fdm-toolkit/tests/` mit `solidcraft-cli plugin test --require-cases` aus und packt `fdm-toolkit.zip` ohne Tests.

## Release

Releases entstehen automatisch: Der Workflow `.github/workflows/release.yml` baut und testet jeden PR. Nach einem Merge auf `main` legt er für eine neue Version den Tag `v<version>` und ein Release mit `fdm-toolkit-<version>.zip` und `SHA256SUMS.txt` an.

1. `version` in `fdm-toolkit/plugin.json`, `crate/Cargo.toml` und `solidcraft-workshop.json` gleich erhöhen, dort auch das Paket-Asset `fdm-toolkit-<version>.zip` (der Workflow prüft das).
2. Optional Release-Notes als `release-notes/v<version>.md` ablegen, sonst erzeugt GitHub sie.
3. Lokal `./build.sh` laufen lassen (prüft zusätzlich mit `solidcraft-cli plugin check` und `plugin test`, was der Workflow nicht tut), PR öffnen, mergen.

Pro Release genau ein Zip, sonst lehnt „Install from URL“ ab.

## Auffindbarkeit

`solidcraft-workshop.json` beschreibt das Plugin für den SolidCraft Workshop und Plugin-Verzeichnisse: Name, Kurzbeschreibung, Lizenz, Kategorie, Schlagwörter, Paket-Asset und Vorschaubild. Das Bild `images/heat-set-holes.png` entsteht aus `images/heat-set-holes.json` mit `solidcraft-cli snapshot images/heat-set-holes.json --out images/heat-set-holes.png --width 1280 --height 800 --no-axes`. Zusätzlich braucht das Repo das Topic `solidcraft-plugin`.

## Aufbau

```text
fdm-toolkit/          das Paket (Inhalt des Zips): plugin.json, fdm-toolkit.wasm, tests/
crate/                Rust-Quelltext der Komponente, wit/plugin.wit aus SolidCraft
build.sh              Bauen, Prüfen, Testen, Packen
images/               Vorschaubild und das Skript, das es erzeugt
solidcraft-workshop.json  Eintrag für Workshop und Plugin-Verzeichnisse
```

`crate/wit/plugin.wit` stammt aus SolidCraft (`crates/craft-plugin/wit/plugin.wit`, WIT `craft:plugin@0.2.0`) und muss zur Zielversion passen.

## Lizenz

MIT OR Apache-2.0, nach Wahl. Siehe `LICENSE-MIT` und `LICENSE-APACHE`. Der Workshop erlaubt in `solidcraft-workshop.json` nur eine Lizenz und prüft sie gegen die Lizenzdatei, die GitHub erkennt; dort steht deshalb `Apache-2.0`. Dieses Plugin ist kein Teil von SolidCraft und nicht mit dessen Maintainern verbunden.
