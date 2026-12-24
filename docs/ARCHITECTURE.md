# Architektur

## Überblick

```
                ┌──────────────┐
                │   f29-data   │  Flugzeugparameter (später: Waffen, Bedrohungen, Szenarien)
                └──────┬───────┘
┌──────────────┐       │
│ f29-world  │       │         Einsatzgebiet + Gelände: (Gebiet, x, y) → Höhe
└──────┬───────┘       │
       └───────┬───────┘
        ┌──────▼──────┐
        │  f29-core   │          Simulation: fester Tick, deterministisch, keine Engine
        └──┬───────┬──┘
   ┌───────▼──┐ ┌──▼─────────┐
   │ f29-hud  │ │ f29-render │   engine-neutral: Display-Liste / Meshes, Palette, Koordinaten
   └───┬──────┘ └──┬─────────┘
       │  ┌────────┴──────────────┐
  ┌────▼──▼─────┐          ┌──────▼───────┐  ┌──────────────┐
  │   f29-app   │          │ f29-headless │  │  f29-editor  │
  │   (Bevy)    │          │   (CLI)      │  │   (egui)     │
  └─────────────┘          └──────────────┘  └──────────────┘
```

Abhängigkeiten zeigen nur nach unten. **Nur `f29-app` kennt Bevy.** Alles andere
außer dem Karteneditor kompiliert und testet ohne Grafikkarte und ohne Fenster;
der Editor (`f29-editor`, auf `f29-world`, `f29-core` und `f29-render`) hat
ein Fenster über eframe/egui, aber keine Engine. Fremde Crates nur, wo
nötig: `serde`/`ron` (Gebietsdaten in `f29-world`, Replay-Kopf und Dienstplan in
`f29-core`),
`png` (`f29-headless`, `f29-editor`), `resvg` (SVG-Grafiken der Ausrüstung in
`f29-app`), `eframe` (Fenster und Oberfläche des Karteneditors; teilt wgpu und
winit mit Bevy).
Die Bildschirme außerhalb des Cockpits (Menüs, Nachbesprechung) zeichnet
bevy_ui in der Pixelschrift Departure Mono (`f29-app/src/ui.rs`, Schrift samt
Lizenz unter `f29-app/assets/fonts/`); ihren Inhalt liefert `f29-hud`
engine-neutral (`Page`).

| Crate | Aufgabe |
|---|---|
| `f29-data` | Spieldaten als Typen und Konstanten |
| `f29-world` | Einsatzgebiet als Daten (RON), Grobraster, Zielklassen, Rauschen, Höhenfunktion, Oberflächenklassen, Gitterabtastung, Flugplätze (Einebnung), Gebiete laden (`Theater::load_dir`, Format: `docs/GEBIETSFORMAT.md`) |
| `f29-core` | Flugmodell, Atmosphäre, Sim-Schleife, Navigation, Replays, Autopilot, deterministische Mathematik |
| `f29-hud` | HUD und MFDs (Karte mit Höhenlinien, Ressourcen) als Liniensegmente, Vektorfont, SVG-Export; Inhalt der Menü- und Nachbesprechungsseiten, Karte der Lagebesprechung |
| `f29-audio` | Prozedurale Klangsynthese (Triebwerk, Systeme, Ereignisse), Formant-Sprachansagen, WAV-Ein-/Ausgabe |
| `f29-render` | Terrain-Kachel-Meshes, Bahnen mit Markierungen und PAPI, Flugzeugmodell mit Fahrwerk, Satellitenkarte (Raster + kursbezogener Ausschnitt), Palette, NED → Y-up |
| `f29-headless` | Simulation ohne Grafik: Demo, Replays, HUD als SVG, Höhenkarte, Benchmark |
| `f29-app` | Fenster, Eingabe, Kameras, Terrain-Streaming, Post-Processing |
| `f29-editor` | Karteneditor: Raster malen, Flugplätze und Objekte, Unterlage, Wassermaske, Landschaftsvorschau (`docs/KARTENEDITOR.md`) |

## Koordinatensysteme

| System | Achsen | Wo |
|---|---|---|
| **Welt (NED)** | x = Nord, y = Ost, z = unten; Ursprung auf Meereshöhe | `f29-core`, `f29-world` |
| **Körper** | x = Nase, y = rechte Fläche, z = unten | Flugmodell, HUD-Projektion |
| **Darstellung (Y-up)** | x = Ost, y = oben, z = Süd; Modellnase = −z | `f29-render`, `f29-app` |

Die Umrechnung NED → Y-up ist eine echte Drehung (`coords.rs`). Dieselbe Abbildung
bringt Körperachsen auf Modellachsen, daher braucht das Modell keine Extra-Korrektur.

**Floating Origin:** Bevy rechnet in `f32`. Der Ursprung der Darstellung liegt in jedem
Frame im Flugzeug; alle Positionen werden in `f64` relativ dazu gebildet und erst dann
gerundet. Das hält die Darstellung auch hunderte Kilometer vom Weltursprung stabil.

## Simulation

- **Fester Zeitschritt:** 120 Hz (`TICK_HZ`). Das Frontend sammelt die echte Zeit in
  einem Akkumulator und führt so viele Ticks aus wie nötig. Dargestellt wird zwischen
  den letzten beiden Ticks interpoliert (Position linear, Lage normiert).
- **Eingaben** werden pro Tick als `ControlFrame` übergeben und dabei **quantisiert**
  (i16-Achsen, u16-Schub, Bitflags). Einmalige Ereignisse wie „nächster Steerpoint“
  sind Flags im Tick, in dem sie auftreten. Dadurch ist jeder Flug als Eingabestrom
  vollständig beschrieben.
- **Integrator:** semi-implizites Euler-Verfahren für die Translation;
  Lage-Quaternion über den exakten Rotationsvektor, nach jedem Schritt normiert.
- **Flugmodell:** siehe `docs/MECHANICS.md` (M-001) und `flight.rs`.

### Determinismus

Gleicher Seed + gleiche Eingaben ⇒ bitgleicher Zustand, auf jeder Plattform. Regeln
für `f29-core` und `f29-world`:

1. Transzendente Funktionen (`sin`, `atan2`, `exp`, `powf` …) **nur aus
   `f29_core::detmath`**. Die Plattform-Mathebibliotheken dürfen um einige ULP
   abweichen; `detmath` verwendet nur die von IEEE 754 exakt spezifizierten
   Grundrechenarten und `sqrt`. Rust kontrahiert Ausdrücke nicht eigenmächtig zu FMA.
2. Zufall nur über `Pcg32` mit **eigenem Strom pro Subsystem**, damit Änderungen in
   einem Subsystem die Zufallsfolge eines anderen nicht verschieben.
3. Keine Systemzeit, kein Iterieren über `HashMap`/`HashSet`, keine Threads im
   Sim-Schritt.
4. `Sim::state_hash()` hasht den vollständigen Zustand (FNV-1a über die Bitmuster).

Das Frontend darf beliebig nicht-deterministisch sein (Rendering, Interpolation,
Terrain-Streaming in Threads), solange es den Simulationszustand nur liest.

## Teststrategie

| Ebene | Was | Wo |
|---|---|---|
| Unit | detmath vs. `std` (≤ 1e-14), Quaternionen, ISA-Tabellenwerte, PCG32-Referenzfolge, Rauschen | `src/**` |
| Flugtests | Autopilot hält Höhe/Kurs/Fahrt, Rollrate, g-Begrenzer, stetiger Strömungsabriss (Nickabfall, endet von selbst, keine Sprünge), Abrisswarnung, Energieverlust in harter Kurve, Abriss im Steilflug, Schubwirkung, Turbulenz nur in Bodennähe, Landeklappen, begrenzte Steigleistung, Höchstgeschwindigkeit, Luftbremse, Absturz, PULL-UP-Warnung | `f29-core/tests/flight.rs` |
| Landungen | Bahnstart, Start und Steigflug, Autopilot-Landung (gut), Landung mit Wenden am Ende und erneutem Start, Route zu beiden Zielen und zurück, Bauchlandung, harte Landung, Landung neben der Bahn, Route über die Piste, Treibstoffverbrauch und Gewichtseinfluss, Flameout, BINGO, Fahrwerks-Überfahrt | `f29-core/tests/landing.rs` |
| Determinismus | identische Eingaben ⇒ identischer Hash; eine Quantisierungsstufe Unterschied ⇒ anderer Hash; Replay-Textformat verlustfrei | `f29-core/tests/determinism.rs` |
| Golden Replay | 90-s-Flug, Anflug mit Landung und Ausrollen sowie ein Gefecht (SAM- und Jägerraketen, Bomben, Lenkwaffen, Kanonen, Täuschkörper, Störer) mit festem Hash, läuft in CI auf Linux, Windows und macOS | `f29-core/tests/golden/*.replay` |
| Terrain | Seed-Stabilität, Kachelränder bitgleich, Stetigkeit, Normalen, Flugplätze eben und deterministisch, Bahnnummern | `f29-world`, `f29-render` |
| HUD/MFD | alles bleibt bei 4:3 bis 21:9 im Bild, Projektion des Boresight, Leiter bewegt sich richtig, deterministisch; MFDs passen ins Brett, Karte bleibt im linken MFD (alle Modi und Zoomstufen), Treibstoffbalken, Höhenlinien, kursbezogene Projektion | `f29-hud` |
| Daten | Flugzeugparameter plausibel; Shader-Palette = Rust-Palette | `f29-data`, `f29-render` |

**Golden-Hash aktualisieren** (nur nach *beabsichtigter* Verhaltensänderung):

```sh
F29_BLESS=1 cargo test -p f29-core --test determinism
```

Der Zustandshash entsteht aus der Debug-Ausgabe des veränderlichen Zustands
(`sim/hash.rs`, vollständige Zerlegung: ein neues Feld muss dort eingetragen
oder ausdrücklich ausgelassen werden). Ändert eine neue Rust-Version das
Debug-Format, schlagen die Golden-Replays fehl und werden einmal neu
geschrieben – ein Fehler wird so nie verdeckt.

## Darstellung (f29-app)

- **Kameras:** Eine 3D-Kamera mit Viewport auf den oberen Bildschirmteil; das
  Seitenverhältnis des Instrumentenbretts gibt `ScreenLayout` vor. Darüber liegt eine
  2D-Overlay-Kamera (eigener Render-Layer) für HUD und Instrumente.
- **Gelände:** Kacheln à 2048 m in drei Detailstufen (32/16/8 Zellen) bis 26 km
  Sichtweite. Sie werden im `AsyncComputeTaskPool` erzeugt; Schürzen verdecken Spalten
  zwischen Detailstufen. Auf der feinsten Stufe (Punkte alle 64 m) rechnet auch
  die Simulation (`Terrain::elevation`), Bild und Kollision stimmen dort überein.
- **Beleuchtung** ist in die Vertexfarben eingebacken (Lambert, flach), Materialien sind
  unbeleuchtet und ohne Tonemapping. Der Look hängt so nicht von Belichtungsparametern
  der Engine ab.
- **Retro-Look:** Post-Processing-Shader (`assets/shaders/retro.wesl`) quantisiert auf
  die 16-Farben-Palette mit Bayer-Dithering. Raster und Pixelierung beziehen sich auf
  eine *virtuelle* Zeilenzahl und skalieren mit der Fensterhöhe. Das HUD wird danach
  gezeichnet und bleibt gestochen scharf.
- **HUD:** `f29-hud` erzeugt Liniensegmente in Bildschirmeinheiten (Fensterhöhe = 1);
  die App multipliziert mit der Fensterhöhe und zeichnet 2D-Gizmo-Linien, deren Stärke
  mit der Auflösung wächst.

### Warum Bevy?

- Bevy bringt Fenster, Eingabe (inkl. Gamepad), einen wgpu-Renderer, Post-Processing,
  2D-Overlay und Asset-Handling mit. Ein eigener Renderer auf wgpu+winit würde Wochen
  Infrastruktur kosten, bevor das erste Flugzeug fliegt.
- Das ECS passt gut zu vielen gleichartigen Objekten (Bedrohungen, Ziele, Projektile)
  ab v0.2.
- Bevy erscheint etwa vierteljährlich mit Breaking Changes. Weil nur das dünne
  `f29-app` Bevy kennt, bleibt ein Upgrade eine überschaubare Arbeit. Im Notfall lässt
  sich das Frontend austauschen, ohne Simulation, HUD oder Geometrie anzufassen.
