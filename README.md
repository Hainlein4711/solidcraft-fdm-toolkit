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

| Feld | Bedeutung | Standard |
|---|---|---|
| Positionen | Punkte auf Flächen, je ein Loch | – |
| Gewinde | M2, M3, M3,5, M4, M5, M6 oder eigene Größe | M3 |
| Bohrungsdurchmesser | 0 = Wert aus der Tabelle, sonst eigener Wert | 0 |
| Länge des Einsatzes | laut Datenblatt | 6 mm |
| Tiefenreserve | zusätzliche Tiefe für verdrängtes Material | 1 mm |
| Einführfase | Fasenbreite am Rand, 90°, 0 = keine | 0,5 mm |

Bohrungsdurchmesser (Startwerte):

| Gewinde | M2 | M3 | M3,5 | M4 | M5 | M6 |
|---|---|---|---|---|---|---|
| Ø mm | 3,2 | 4,0 | 4,8 | 5,6 | 6,4 | 8,0 |

Quelle: [Accu, Threaded insert hole size charts for 3D printing](https://accu-components.com/p/488-threaded-insert-hole-size-charts-for-3d-printing-pla-petg-resin), Heat-Set-Tabelle (M3 bis M6, Toleranz −0/+0,1 mm); für M2 nennt dieselbe Seite 3,0 bis 3,2 mm. Einsätze anderer Hersteller weichen ab. Werte mit dem Datenblatt des eigenen Einsatzes abgleichen und einen Probedruck machen. Die Standardlänge von 6 mm ist ein Platzhalter.

Bekannte Grenze: Beim Bearbeiten in der Zeitleiste öffnet sich das Formular der Bohrung, nicht das des Plugins.

## Bauen

Voraussetzungen: Rust (die Version steht in `crate/rust-toolchain.toml`, mit Ziel `wasm32-unknown-unknown`), `wasm-tools` (`cargo install wasm-tools`) und `solidcraft-cli`.

```sh
./build.sh
```

Das Skript führt die Unit-Tests aus, baut die Komponente, prüft das Paket mit `solidcraft-cli plugin check`, führt die Testfälle aus `fdm-toolkit/tests/` mit `solidcraft-cli plugin test --require-cases` aus und packt `fdm-toolkit.zip` ohne Tests.

## Release

1. `version` in `fdm-toolkit/plugin.json` und `crate/Cargo.toml` erhöhen.
2. `./build.sh` ausführen.
3. Ein stabiles GitHub-Release mit dem Tag `v<version>` anlegen und `fdm-toolkit.zip` anhängen. Pro Release genau ein Zip, sonst lehnt „Install from URL“ ab.

## Aufbau

```text
fdm-toolkit/          das Paket (Inhalt des Zips): plugin.json, fdm-toolkit.wasm, tests/
crate/                Rust-Quelltext der Komponente, wit/plugin.wit aus SolidCraft
build.sh              Bauen, Prüfen, Testen, Packen
```

`crate/wit/plugin.wit` stammt aus SolidCraft (`crates/craft-plugin/wit/plugin.wit`, WIT `craft:plugin@0.2.0`) und muss zur Zielversion passen.

## Lizenz

MIT OR Apache-2.0, nach Wahl. Siehe `LICENSE-MIT` und `LICENSE-APACHE`. Dieses Plugin ist kein Teil von SolidCraft und nicht mit dessen Maintainern verbunden.
