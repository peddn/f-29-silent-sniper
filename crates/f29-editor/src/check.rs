//! Prüfung des Gebiets in der Seitenleiste: Befunde und Kennzahlen aus
//! `f29_core::theater_check`, mit den Regeln des Spiels. Sie dauert wenige
//! Millisekunden und läuft deshalb ohne Thread nach jeder Änderung.

use crate::objects;
use eframe::egui::{self, Color32, RichText};
use f29_core::theater_check::{self, Finding, Item, Level, MISSION_SEEDS, Report};
use f29_world::Theater;

/// Farbe je Stufe, in der Liste wie auf der Karte.
pub fn color(level: Level) -> Color32 {
    match level {
        Level::Warning => Color32::from_rgb(255, 150, 40),
        Level::Hint => Color32::from_rgb(170, 190, 210),
    }
}

/// Bericht mit dem Stand, zu dem er gehört.
#[derive(Debug, Default)]
pub struct Checked {
    of: Option<Theater>,
    report: Report,
}

impl Checked {
    /// Prüft neu, wenn sich das Gebiet geändert hat.
    pub fn update(&mut self, t: &Theater) {
        if self.of.as_ref() != Some(t) {
            self.report = theater_check::check(t);
            self.of = Some(t.clone());
        }
    }

    /// Alle Befunde, Warnungen zuerst.
    fn findings(&self) -> impl DoubleEndedIterator<Item = &Finding> {
        let of = |level| self.report.findings.iter().filter(move |f| f.level == level);
        of(Level::Warning).chain(of(Level::Hint))
    }

    /// Flugplätze und Objekte mit Befund, Warnungen zuletzt (sie gehen auf
    /// der Karte vor).
    pub fn marks(&self) -> impl Iterator<Item = (Item, Level)> + '_ {
        self.findings().rev().filter_map(|f| Some((f.item?, f.level)))
    }

    /// Kurzfassung für die Überschrift.
    fn summary(&self) -> String {
        let warnings = self.report.warnings().count();
        match (warnings, self.report.findings.len() - warnings) {
            (0, 0) => "Prüfung: in Ordnung".into(),
            (w, h) => format!("Prüfung: {}, {}", count(w, "Warnung"), count(h, "Hinweis")),
        }
    }

    /// Zeigt Befunde und Kennzahlen; liefert den angeklickten Eintrag.
    pub fn show(&self, ui: &mut egui::Ui) -> Option<Item> {
        let t = self.of.as_ref()?;
        let mut clicked = None;
        let title = match self.findings().next() {
            Some(worst) => RichText::new(self.summary()).color(color(worst.level)),
            None => RichText::new(self.summary()),
        };
        egui::CollapsingHeader::new(title).id_salt("pruefung").default_open(true).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt("befunde").max_height(180.0).show(ui, |ui| {
                for f in self.findings() {
                    let text = match f.item {
                        Some(it) => format!("{}: {}", objects::label(t, it), f.text),
                        None => f.text.clone(),
                    };
                    let text = RichText::new(text).color(color(f.level));
                    let sense = if f.item.is_some() { egui::Sense::click() } else { egui::Sense::hover() };
                    if ui.add(egui::Button::selectable(false, text).wrap().sense(sense)).clicked() {
                        clicked = f.item;
                    }
                }
            });
            egui::CollapsingHeader::new("Kennzahlen").show(ui, |ui| self.stats(ui));
        });
        clicked
    }

    fn stats(&self, ui: &mut egui::Ui) {
        let s = &self.report.stats;
        egui::Grid::new("kennzahlen").num_columns(2).show(ui, |ui| {
            let mut row = |name: String, value: String| {
                ui.label(name);
                ui.label(value);
                ui.end_row();
            };
            for (conflict, pairs) in s.pairs {
                row(format!("Zielpaare {}", conflict.rules().label), pairs.to_string());
            }
            row("Missionsziele im Band".into(), s.band_targets.to_string());
            row("Frühwarnradare".into(), s.early_warning.to_string());
            row("SAM, SHORAD".into(), format!("{}, {}", s.sam, s.shorad));
            row("Feindliche Horste".into(), s.enemy_airfields.to_string());
            row("MiG-21, MiG-29".into(), format!("{}, {}", s.mig21, s.mig29));
            row("Frühwarnung im Band".into(), format!("{:.0} %", s.ew_coverage_pct));
        });
        ui.weak(format!("Zielpaare aus {MISSION_SEEDS} Missionen je Konfliktstufe"));
    }
}

/// „1 Warnung“, „2 Warnungen“, „3 Hinweise“.
fn count(n: usize, word: &str) -> String {
    let plural = if word.ends_with('g') { "en" } else { "e" };
    format!("{n} {word}{}", if n == 1 { "" } else { plural })
}

#[cfg(test)]
mod tests {
    use super::*;
    use f29_world::TargetClass;

    /// Der Bericht folgt dem Gebiet; Befunde nennen ihren Eintrag, die
    /// Überschrift zählt sie.
    #[test]
    fn report_follows_the_theater() {
        let mut t = Theater::builtin().clone();
        let mut c = Checked::default();
        c.update(&t);
        assert_eq!(c.summary(), "Prüfung: in Ordnung");
        assert_eq!(c.marks().count(), 0);
        let ship = t.objects.iter().position(|o| o.class == TargetClass::ShipSmall).unwrap();
        let bridge = t.objects.iter().find(|o| o.class == TargetClass::Bridge).unwrap();
        (t.objects[ship].north, t.objects[ship].east) = (bridge.north + 1_000.0, bridge.east);
        c.update(&t);
        assert_eq!(c.summary(), "Prüfung: 1 Warnung, 0 Hinweise");
        assert_eq!(c.marks().collect::<Vec<_>>(), [(Item::Object(ship), Level::Warning)]);
        t.objects.clear();
        c.update(&t);
        assert!(c.marks().next().is_none() && c.report.warnings().count() == 3, "keine Missionen");
    }
}
