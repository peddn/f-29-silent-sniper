//! Seiten des rechten MFDs: Mission, Ziel, Waffen, Triebwerk mit Treibstoff,
//! künstlicher Horizont (Reserveinstrument) und Systeme.
//!
//! Alle Seiten zeichnen nur in ihre Bildfläche `screen` (das Clipping setzt
//! der Aufrufer) und lassen unten Platz für die Seitenleiste
//! ([`page_bar`]).

use crate::canvas::{Align, DisplayList, Ink, Rect};
use crate::font::{fit, text_width};
use crate::heading_deg;
use crate::hud::HudMode;
use crate::map::MapData;
use crate::mfd::{RightPage, WEAPON_STATIONS, fuel_bar};
use f29_core::mission::Task;
use f29_core::sim::{CRUISE_FUEL_KG_PER_KM, FUEL_RESERVE_KG};
use f29_core::systems::{Condition, System};
use f29_core::targets::TargetRole;
use f29_core::units;
use f29_core::weapons::{Seeker, WeaponKind};
use f29_core::{CameraInfo, DVec3, FlightData, MarkKind, TargetInfo};

/// Anteil der Bildhöhe, den die Seitenleiste unten belegt.
pub(crate) const PAGE_BAR: f32 = 0.075;

/// Maße einer Seite: Breite, Höhe, Schriftgröße, linker/rechter Rand.
struct Frame {
    w: f32,
    h: f32,
    txt: f32,
    x0: f32,
    x1: f32,
}

fn frame(screen: Rect) -> Frame {
    let w = screen.max[0] - screen.min[0];
    let h = screen.max[1] - screen.min[1];
    Frame { w, h, txt: w * 0.042, x0: screen.min[0] + w * 0.05, x1: screen.max[0] - w * 0.05 }
}

fn title(dl: &mut DisplayList, screen: Rect, f: &Frame, text: &str) {
    dl.text_mid([f.x0, screen.max[1] - f.txt * 1.2], f.txt, Align::Left, text, Ink::Mfd);
}

/// Beschriftete Zeile „NAME ……… WERT“.
fn row(dl: &mut DisplayList, f: &Frame, y: f32, name: &str, value: &str, ink: Ink) {
    dl.text_mid([f.x0, y], f.txt * 0.85, Align::Left, name, Ink::MfdDim);
    dl.text_mid([f.x1, y], f.txt * 0.85, Align::Right, value, ink);
}

/// Kopfzeile der Angaben: links der Name, gekürzt, wo rechts etwas steht.
fn name_row(dl: &mut DisplayList, f: &Frame, y: f32, name: &str, right: &str, ink: Ink) {
    let size = f.txt * 0.85;
    let room = f.x1 - f.x0 - if right.is_empty() { 0.0 } else { text_width(right, size) + f.txt };
    dl.text_mid([f.x0, y], f.txt, Align::Left, fit(name, room, f.txt), Ink::Mfd);
    dl.text_mid([f.x1, y], size, Align::Right, right, ink);
}

/// Seitenleiste am unteren Rand: alle Seiten, die aktive gerahmt.
pub(crate) fn page_bar(dl: &mut DisplayList, screen: Rect, active: RightPage) {
    let w = screen.max[0] - screen.min[0];
    let h = screen.max[1] - screen.min[1];
    let y = screen.min[1] + h * PAGE_BAR * 0.5;
    let txt = w * 0.03;
    let pages = RightPage::ALL;
    for (k, p) in pages.iter().enumerate() {
        let x = screen.min[0] + w * (k as f32 + 0.5) / pages.len() as f32;
        if *p == active {
            dl.boxed_text([x, y], txt, Align::Center, p.label(), Ink::Mfd);
        } else {
            dl.text_mid([x, y], txt, Align::Center, p.label(), Ink::MfdDim);
        }
    }
}

/// Waffen: vier Waffenschächte als liegende Rechtecke, darunter Angaben zum
/// gewählten Schacht bzw. zur Kanone und die Täuschkörper.
pub(crate) fn weapons(dl: &mut DisplayList, fd: &FlightData, screen: Rect) {
    let f = frame(screen);
    let st = &fd.stores;
    let selected = st.selected;
    title(dl, screen, &f, "WEAPONS");
    let (state, state_ink) = if st.door >= 1.0 {
        ("ARMED", Ink::Warning)
    } else if st.door > 0.0 {
        ("DOORS", Ink::Mfd)
    } else {
        ("SAFE", Ink::MfdDim)
    };
    dl.text_mid([f.x1, screen.max[1] - f.txt * 1.2], f.txt, Align::Right, state, state_ink);

    // 2 × 2 Schächte, flach genug, dass die Angaben über die Seitenleiste passen
    let top = screen.max[1] - f.h * 0.13;
    let gap = f.w * 0.04;
    let bay_w = (f.x1 - f.x0 - gap) * 0.5;
    let bay_h = bay_w * 0.36;
    for (k, bay) in st.bays.iter().enumerate().take(WEAPON_STATIONS) {
        let (col, rowi) = (k % 2, k / 2);
        let x = f.x0 + col as f32 * (bay_w + gap);
        let y = top - rowi as f32 * (bay_h + gap) - bay_h;
        let r = Rect { min: [x, y], max: [x + bay_w, y + bay_h] };
        let sel = k == selected && !st.gun_selected;
        let ink = if sel { Ink::Mfd } else { Ink::MfdDim };
        dl.rect(r, ink);
        if sel {
            let d = f.w * 0.012;
            dl.rect(Rect { min: [r.min[0] - d, r.min[1] - d], max: [r.max[0] + d, r.max[1] + d] }, Ink::Mfd);
        }
        let c = r.center();
        dl.text_mid(
            [r.min[0] + f.txt * 0.5, r.max[1] - f.txt * 0.9],
            f.txt * 0.8,
            Align::Left,
            &format!("BAY {}", k + 1),
            ink,
        );
        match bay.kind {
            Some(kind) if bay.count > 0 => {
                dl.text_mid([c[0], c[1] - f.txt * 0.4], f.txt * 0.9, Align::Center, kind.label(), ink);
                // Ein Strich je Waffe am unteren Rand
                let n = kind.spec().per_bay.max(1);
                let pip = (r.max[0] - r.min[0]) * 0.6 / f32::from(n);
                for p in 0..n {
                    let px = c[0] + (f32::from(p) - f32::from(n - 1) * 0.5) * pip;
                    let py = r.min[1] + f.txt * 0.45;
                    let pink = if p < bay.count { ink } else { Ink::MfdGrid };
                    dl.line([px - pip * 0.35, py], [px + pip * 0.35, py], pink);
                }
            }
            Some(kind) => {
                dl.text_mid(
                    [c[0], c[1] - f.txt * 0.4],
                    f.txt * 0.9,
                    Align::Center,
                    kind.label(),
                    Ink::MfdGrid,
                );
            }
            None => {
                dl.text_mid([c[0], c[1] - f.txt * 0.4], f.txt * 0.9, Align::Center, "EMPTY", Ink::MfdDim);
            }
        }
    }

    // Angaben zum gewählten Schacht, darunter die Täuschkörper
    let info_top = top - 2.0 * bay_h - gap - f.h * 0.05;
    let step = f.txt * 1.35;
    let decoy_ink = if st.chaff == 0 || st.flares == 0 { Ink::Warning } else { Ink::Mfd };
    let decoys = format!("{} / {}", st.chaff, st.flares);
    row(dl, &f, info_top - step * 6.4, "CHAFF / FLARES", &decoys, decoy_ink);
    if st.gun_selected {
        // Bordkanone gewählt (eigenes System, vor den Schächten).
        dl.text_mid([f.x0, info_top], f.txt, Align::Left, "SELECTED GUN", Ink::Mfd);
        let rounds = fd.gun.rounds.to_string();
        let ready = if fd.gun.rounds > 0 { ("READY", Ink::Warning) } else { ("EMPTY", Ink::MfdDim) };
        let rows: [(&str, &str, Ink); 5] = [
            ("STORE", "20 MM GUN", Ink::Mfd),
            ("ROUNDS", &rounds, Ink::Mfd),
            ("RATE", "50 /S", Ink::Mfd),
            ("GUIDANCE", "NONE", Ink::Mfd),
            ("FIRE", ready.0, ready.1),
        ];
        for (i, (name, value, ink)) in rows.iter().enumerate() {
            row(dl, &f, info_top - step * (i as f32 + 1.1), name, value, *ink);
        }
        return;
    }
    dl.text_mid([f.x0, info_top], f.txt, Align::Left, &format!("SELECTED BAY {}", selected + 1), Ink::Mfd);
    let bay = st.bays[selected];
    let release = if bay.count == 0 {
        ("EMPTY", Ink::MfdDim)
    } else if st.door >= 1.0 || bay.kind == Some(WeaponKind::DropTank) {
        ("READY", Ink::Warning)
    } else {
        ("BAY CLOSED", Ink::Mfd)
    };
    let (store, qty, weight, guidance) = match bay.kind {
        Some(k) => {
            let s = k.spec();
            let guidance = match s.seeker {
                Seeker::None if k == WeaponKind::Retarded => "RETARDED",
                Seeker::None if k == WeaponKind::Camera => "PHOTO",
                Seeker::None if k == WeaponKind::DropTank => "FUEL",
                Seeker::None => "NONE",
                Seeker::Optical if s.anti_air => "IR",
                Seeker::Optical => "TV",
                Seeker::Laser => "LASER",
                Seeker::Radiation => "ANTI-RADAR",
                Seeker::Radar => "RADAR",
            };
            let kg = s.mass_kg * f64::from(bay.count);
            (s.name.to_string(), bay.count.to_string(), format!("{kg:.0} KG"), guidance)
        }
        None => ("---".to_string(), "0".to_string(), "0 KG".to_string(), "---"),
    };
    let rows: [(&str, &str, Ink); 5] = [
        ("STORE", &store, Ink::Mfd),
        ("QTY", &qty, Ink::Mfd),
        ("WEIGHT", &weight, Ink::Mfd),
        ("GUIDANCE", guidance, Ink::Mfd),
        ("RELEASE", release.0, release.1),
    ];
    for (i, (name, value, ink)) in rows.iter().enumerate() {
        row(dl, &f, info_top - step * (i as f32 + 1.1), name, value, *ink);
    }
}

/// Triebwerk: Drehzahl als Rundinstrument, Schub, Verbrauch, Restflugzeit.
pub(crate) fn engine(dl: &mut DisplayList, fd: &FlightData, screen: Rect) {
    let f = frame(screen);
    title(dl, screen, &f, "ENGINE");
    let flameout = fd.warnings.flameout;
    if flameout {
        dl.text_mid([f.x1, screen.max[1] - f.txt * 1.2], f.txt, Align::Right, "FLAMEOUT", Ink::Warning);
    }

    // Drehzahl: Leerlauf 62 %, Vollgas 100 %
    let rpm = if flameout { 100.0 * fd.engine } else { 62.0 + 38.0 * fd.engine };
    let c = [screen.min[0] + f.w * 0.5, screen.max[1] - f.h * 0.3];
    let r = f.w * 0.18;
    let (a0, a1) = (210.0_f32.to_radians(), -30.0_f32.to_radians());
    let ang = |pct: f64| a0 + (a1 - a0) * (pct.clamp(0.0, 110.0) / 110.0) as f32;
    dl.arc(c, r, a1, a0, 32, Ink::Mfd);
    for pct in (0..=110).step_by(10) {
        let a = ang(f64::from(pct));
        let (s, co) = a.sin_cos();
        let inner = if pct % 50 == 0 { 0.8 } else { 0.88 };
        dl.line([c[0] + co * r * inner, c[1] + s * r * inner], [c[0] + co * r, c[1] + s * r], Ink::Mfd);
    }
    // Bereich über 100 % rot markieren
    dl.arc(c, r * 1.04, ang(110.0), ang(100.0), 4, Ink::Warning);
    let a = ang(rpm);
    let (s, co) = a.sin_cos();
    dl.line(c, [c[0] + co * r * 0.92, c[1] + s * r * 0.92], Ink::Needle);
    // Schubhebel-Marke außen
    let ta = ang(62.0 + 38.0 * fd.throttle);
    let (ts, tc) = ta.sin_cos();
    dl.line(
        [c[0] + tc * r * 1.04, c[1] + ts * r * 1.04],
        [c[0] + tc * r * 1.16, c[1] + ts * r * 1.16],
        Ink::Hud,
    );
    let ink = if flameout { Ink::Warning } else { Ink::Mfd };
    dl.text_mid([c[0], c[1] - r * 0.35], f.txt * 1.3, Align::Center, &format!("{rpm:.0}%"), ink);
    dl.text_mid([c[0], c[1] - r * 0.75], f.txt * 0.75, Align::Center, "RPM", Ink::MfdDim);

    // Werte
    let y0 = c[1] - r * 1.3;
    let step = f.txt * 1.45;
    let kg_min = fd.fuel_flow_kgps * 60.0;
    let rows = [
        ("THROTTLE", format!("{:.0}%", fd.throttle * 100.0)),
        ("THRUST", format!("{:.0} KN", fd.thrust_n.max(0.0) / 1000.0)),
        ("FUEL FLOW", format!("{kg_min:.0} KG/MIN")),
    ];
    for (i, (name, value)) in rows.iter().enumerate() {
        row(dl, &f, y0 - step * i as f32, name, value, ink);
    }

    // Treibstoff
    let bar = Rect { min: [f.x0, screen.min[1] + f.h * 0.14], max: [f.x1, screen.min[1] + f.h * 0.20] };
    fuel_bar(dl, fd, bar, f.txt);
}

/// Mission: Ziele, Route mit aktivem Punkt, Strecke und Verbrauch je
/// Abschnitt und Rest, Richtung und Flugzeit zum aktiven Punkt, Heimweg und
/// BINGO.
pub(crate) fn mission(dl: &mut DisplayList, fd: &FlightData, screen: Rect, map: Option<&MapData>) {
    let f = frame(screen);
    title(dl, screen, &f, "MISSION");
    let recon = fd.objectives.iter().flatten().any(|(t, _)| *t == Task::Recon);
    let kind = if recon { "RECON" } else { "STRIKE" };
    dl.text_mid([f.x1, screen.max[1] - f.txt * 1.2], f.txt, Align::Right, kind, Ink::MfdDim);
    let step = f.txt * 1.5;
    let size = f.txt * 0.85;
    let mut y = screen.max[1] - f.h * 0.15;
    // Primär- und Sekundärziel: Auftrag und Name ohne Ort, erledigt mit DONE.
    // Ort und Entfernung stehen in der Route.
    for (k, (role, label)) in
        [(TargetRole::Primary, "PRI"), (TargetRole::Secondary, "SEC")].into_iter().enumerate()
    {
        let name = map.and_then(|m| m.targets.iter().find(|t| t.role == role)).map_or("---", |t| t.short);
        let (task, done) =
            fd.objectives[k].map_or(("", false), |(t, d)| (if t == Task::Recon { "RCN" } else { "ATK" }, d));
        let (right, ink) = if done { ("DONE", Ink::MfdDim) } else { ("", Ink::Warning) };
        let room = f.x1 - f.x0 - text_width(&format!(" {right}"), size);
        dl.text_mid([f.x0, y], size, Align::Left, fit(&format!("{label} {task} {name}"), room, size), ink);
        dl.text_mid([f.x1, y], size, Align::Right, right, Ink::Mfd);
        y -= step;
    }
    // Regelset; Planquadrat (M-031) und Gebiet unter dem Flugzeug
    let ink = if fd.territory == f29_core::Side::Hostile { Ink::Warning } else { Ink::Mfd };
    let grid = map.map(|m| f29_core::nav::grid_square(fd.position.x, fd.position.y, m.half_m));
    let side = format!("{} {}", grid.unwrap_or_default(), fd.territory.label());
    let side = side.trim_start();
    dl.text_mid([f.x0, y], f.txt * 0.85, Align::Left, &format!("ROE {}", fd.rules), Ink::Mfd);
    dl.text_mid([f.x1, y], f.txt * 0.85, Align::Right, side, ink);
    y -= step * 1.1;

    // Route (M-009): je Punkt Strecke (km) und Verbrauch (kg) des Abschnitts
    // – zum aktiven Punkt ab der eigenen Position, dann von Wegpunkt zu
    // Wegpunkt – beim jetzigen Verbrauch je Meter, unter 50 m/s nach der
    // Planung; darunter der Rest nach der Route, unter der Reserve in
    // Warnfarbe. Erledigte Punkte gedämpft, der aktive hell mit Raute.
    let active = fd.steerpoint.as_ref().map(|s| (s.index, s.range));
    let kg = |x: f64| ((x.max(0.0) / 10.0).round() as i64 * 10).to_string();
    let per_m =
        if fd.tas_mps > 50.0 { fd.fuel_flow_kgps / fd.tas_mps } else { CRUISE_FUEL_KG_PER_KM / 1_000.0 };
    let km_x = f.x1 - text_width("00000 ", f.txt * 0.85);
    dl.text_mid([f.x0, y], f.txt * 0.85, Align::Left, "ROUTE", Ink::MfdDim);
    dl.text_mid([km_x, y], f.txt * 0.85, Align::Right, "KM", Ink::MfdDim);
    dl.text_mid([f.x1, y], f.txt * 0.85, Align::Right, "FUEL", Ink::MfdDim);
    y -= step;
    if let Some(map) = map {
        let mut prev: Option<[f64; 2]> = None;
        let mut left = fd.fuel_kg;
        for (k, p) in map.route.iter().enumerate() {
            let leg = prev.map(|q| ((p.pos[0] - q[0]).powi(2) + (p.pos[1] - q[1]).powi(2)).sqrt());
            prev = Some(p.pos);
            let is_active = active.is_some_and(|a| a.0 == k);
            let ink = if is_active { Ink::Mfd } else { Ink::MfdDim };
            if is_active {
                let d = f.txt * 0.35;
                let m = [f.x0 + d, y];
                dl.polyline(
                    &[[m[0], m[1] + d], [m[0] + d, m[1]], [m[0], m[1] - d], [m[0] - d, m[1]]],
                    true,
                    Ink::Needle,
                );
            }
            // Zielpunkte heißen nach dem Ort ihres Ziels, sonst PRIMARY/SECONDARY.
            let place = map.targets.iter().find(|t| t.role != TargetRole::None && t.pos == p.pos);
            let place = place.map_or("", |t| t.place);
            let name = format!("{} {}", k + 1, if place.is_empty() { &p.name } else { place });
            let x = f.x0 + f.txt * 1.2;
            let room = km_x - text_width("0000", size) - x;
            dl.text_mid([x, y], size, Align::Left, fit(&name, room, size), ink);
            let leg = match active {
                Some((a, range)) if k == a => Some(range),
                _ => leg,
            };
            if let Some(m) = leg.filter(|_| active.is_some_and(|a| k >= a.0)) {
                left -= per_m * m;
                dl.text_mid([f.x1, y], f.txt * 0.85, Align::Right, &kg(per_m * m), ink);
            }
            let km = leg.map_or("---".to_string(), |m| format!("{:.0}", units::m_to_km(m)));
            dl.text_mid([km_x, y], f.txt * 0.85, Align::Right, &km, ink);
            y -= step;
        }
        if active.is_some() {
            let ink = if left < FUEL_RESERVE_KG { Ink::Warning } else { Ink::Mfd };
            dl.text_mid([f.x0 + f.txt * 1.2, y], f.txt * 0.85, Align::Left, "LEFT", Ink::MfdDim);
            dl.text_mid([f.x1, y], f.txt * 0.85, Align::Right, &kg(left), ink);
            y -= step;
        }
    }
    dl.line([f.x0, y + step * 0.45], [f.x1, y + step * 0.45], Ink::MfdDim);
    y -= step * 0.35;

    // Zum aktiven Punkt (die Strecke steht in der Route)
    if let Some(sp) = fd.steerpoint.as_ref() {
        let ete = if fd.tas_mps > 1.0 { (sp.range / fd.tas_mps) as i64 } else { 0 };
        let brg = format!("BRG {:03}", heading_deg(sp.bearing));
        row(dl, &f, y, &brg, &format!("ETE {}:{:02}", ete / 60, ete % 60), Ink::Mfd);
        y -= step;
    }
    // Heimweg
    let home_km = units::m_to_km(fd.home_range_m);
    let bingo_kg = (fd.bingo_fuel_kg / 10.0).round() as i64 * 10;
    let bingo_ink = if fd.warnings.bingo { Ink::Warning } else { Ink::Mfd };
    row(dl, &f, y, "HOME", &format!("{home_km:.1} KM"), Ink::Mfd);
    y -= step;
    row(dl, &f, y, "BINGO FUEL", &format!("{bingo_kg} KG"), bingo_ink);
}

/// Künstlicher Horizont als Reserveinstrument mit Fahrt, Höhe, Steigrate,
/// Kurs und g-Last.
pub(crate) fn attitude(dl: &mut DisplayList, fd: &FlightData, screen: Rect) {
    let f = frame(screen);
    title(dl, screen, &f, "STBY ADI");
    let c = [screen.min[0] + f.w * 0.5, screen.min[1] + f.h * 0.55];
    let r = f.w * 0.3;
    dl.circle(c, r, 48, Ink::Mfd);

    // Horizont und Nicklinien: drehen mit der Querlage, wandern mit der Nicklage
    let roll = fd.roll as f32;
    let pitch = fd.pitch as f32;
    let k = r / 40.0_f32.to_radians(); // 40° vom Mittelpunkt bis zum Rand
    let (sr, cr) = roll.sin_cos();
    // Bei Rechtsquerlage dreht sich der Horizont gegen den Uhrzeigersinn.
    let u = [cr, sr];
    let n = [-sr, cr];
    let chord = |d: f32, half: f32, ink: Ink, dl: &mut DisplayList| {
        if d.abs() >= r {
            return;
        }
        let max_half = (r * r - d * d).sqrt();
        let hl = half.min(max_half);
        let m = [c[0] + n[0] * d, c[1] + n[1] * d];
        dl.line([m[0] - u[0] * hl, m[1] - u[1] * hl], [m[0] + u[0] * hl, m[1] + u[1] * hl], ink);
    };
    chord(-pitch * k, r, Ink::Mfd, dl);
    for deg in [-30, -20, -10, 10, 20, 30] {
        let d = (deg as f32).to_radians() * k - pitch * k;
        let half = if deg % 20 == 0 { r * 0.3 } else { r * 0.18 };
        chord(d, half, if deg > 0 { Ink::Mfd } else { Ink::MfdDim }, dl);
    }
    // Boden schraffiert (kurze Striche unter dem Horizont)
    for i in 1..=4 {
        let d = -pitch * k - r * 0.18 * i as f32;
        let half = r * (0.75 - 0.12 * i as f32);
        if d.abs() < r {
            let m = [c[0] + n[0] * d, c[1] + n[1] * d];
            let hl = half.min((r * r - d * d).sqrt());
            dl.dashed(
                [m[0] - u[0] * hl, m[1] - u[1] * hl],
                [m[0] + u[0] * hl, m[1] + u[1] * hl],
                5,
                Ink::MfdDim,
            );
        }
    }
    // Feste Flugzeugmarke
    let s = r * 0.32;
    dl.polyline(
        &[
            [c[0] - s, c[1]],
            [c[0] - s * 0.35, c[1]],
            [c[0], c[1] - s * 0.3],
            [c[0] + s * 0.35, c[1]],
            [c[0] + s, c[1]],
        ],
        false,
        Ink::Hud,
    );
    // Querlagenskala oben mit Zeiger
    for deg in [-60, -30, -20, -10, 0, 10, 20, 30, 60] {
        let a = std::f32::consts::FRAC_PI_2 + (deg as f32).to_radians();
        let (s, co) = a.sin_cos();
        let len = if deg % 30 == 0 { 0.1 } else { 0.06 };
        dl.line(
            [c[0] + co * r, c[1] + s * r],
            [c[0] + co * r * (1.0 + len), c[1] + s * r * (1.0 + len)],
            Ink::Mfd,
        );
    }
    let a = std::f32::consts::FRAC_PI_2 + roll;
    let (s, co) = a.sin_cos();
    let tip = [c[0] + co * r * 0.97, c[1] + s * r * 0.97];
    let base = r * 0.88;
    let side = 0.05;
    dl.polyline(
        &[
            tip,
            [c[0] + (a + side).cos() * base, c[1] + (a + side).sin() * base],
            [c[0] + (a - side).cos() * base, c[1] + (a - side).sin() * base],
        ],
        true,
        Ink::Needle,
    );

    // Fahrt links, Höhe rechts, Steigrate und g unten, Kurs oben
    let kmh = units::mps_to_kmh(fd.tas_mps).round() as i64;
    let alt = (fd.altitude_m / 10.0).round() as i64 * 10;
    let side_y = c[1];
    dl.boxed_text([screen.min[0] + f.w * 0.04, side_y], f.txt, Align::Left, &format!("{kmh}"), Ink::Mfd);
    dl.boxed_text([screen.max[0] - f.w * 0.04, side_y], f.txt, Align::Right, &format!("{alt}"), Ink::Mfd);
    dl.text_mid(
        [screen.min[0] + f.w * 0.04, side_y - f.txt * 1.8],
        f.txt * 0.7,
        Align::Left,
        "KM/H",
        Ink::MfdDim,
    );
    dl.text_mid(
        [screen.max[0] - f.w * 0.04, side_y - f.txt * 1.8],
        f.txt * 0.7,
        Align::Right,
        "M",
        Ink::MfdDim,
    );
    let hdg = format!("HDG {:03}", heading_deg(fd.heading));
    dl.text_mid([f.x1, screen.max[1] - f.txt * 1.2], f.txt, Align::Right, &hdg, Ink::Mfd);
    let vs = fd.vertical_speed_mps.round() as i64;
    let y = c[1] - r * 1.25;
    dl.text_mid([f.x0, y], f.txt * 0.85, Align::Left, &format!("VS {vs:+} M/S"), Ink::Mfd);
    let g_ink = if fd.warnings.over_g { Ink::Warning } else { Ink::Mfd };
    dl.text_mid([f.x1, y], f.txt * 0.85, Align::Right, &format!("G {:.1}", fd.load_factor), g_ink);
}

/// Systeme: Konfiguration, Masse, Abrissfahrt und Warnungen.
pub(crate) fn systems(dl: &mut DisplayList, fd: &FlightData, screen: Rect) {
    let f = frame(screen);
    title(dl, screen, &f, "SYSTEMS");
    let step = f.txt * 1.45;
    let mut y = screen.max[1] - f.h * 0.14;
    let gear = if fd.gear >= f29_core::flight::GEAR_LOCKED {
        "DOWN"
    } else if fd.gear <= 0.0 {
        "UP"
    } else {
        "TRANSIT"
    };
    let gear_ink = if fd.warnings.gear_overspeed || fd.warnings.gear_up { Ink::Warning } else { Ink::Mfd };
    let rows = [
        ("GEAR", gear.to_string(), gear_ink),
        ("FLAPS", format!("{:.0}%", fd.flaps * 100.0), Ink::Mfd),
        ("AIRBRAKE", format!("{:.0}%", fd.airbrake * 100.0), Ink::Mfd),
        ("GROSS WT", format!("{} KG", (fd.mass_kg / 10.0).round() as i64 * 10), Ink::Mfd),
        ("STALL SPD", format!("{} KM/H", units::mps_to_kmh(fd.stall_speed_mps).round() as i64), Ink::Mfd),
    ];
    for (name, value, ink) in &rows {
        row(dl, &f, y, name, value, *ink);
        y -= step;
    }

    // Bordsysteme: 4 × 2 Felder, intakt gedämpft, eingeschränkt gelb mit
    // Restleistung, ausgefallen rot umrahmt.
    y -= step * 0.4;
    dl.line([f.x0, y + step * 0.5], [f.x1, y + step * 0.5], Ink::MfdDim);
    let col4 = (f.x1 - f.x0) * 0.25;
    for (i, sys) in System::ALL.into_iter().enumerate() {
        let x = f.x0 + col4 * (i % 4) as f32 + col4 * 0.5;
        let yy = y - step * 0.6 - step * (i / 4) as f32;
        let size = f.txt * 0.8;
        match fd.systems.get(sys) {
            Condition::Ok => dl.text_mid([x, yy], size, Align::Center, sys.label(), Ink::MfdDim),
            Condition::Degraded(c) => {
                let txt = format!("{} {:.0}", sys.label(), c.clamp(0.0, 1.0) * 100.0);
                dl.text_mid([x, yy], size * 0.85, Align::Center, &txt, Ink::Needle);
            }
            Condition::Failed => dl.boxed_text([x, yy], size, Align::Center, sys.label(), Ink::Warning),
        }
    }
    y -= step * 2.3;

    // Warnfeld: alle Warnungen, aktive hell
    y -= step * 0.4;
    dl.line([f.x0, y + step * 0.5], [f.x1, y + step * 0.5], Ink::MfdDim);
    let w = &fd.warnings;
    let cautions = [
        ("STALL", w.stall),
        ("PULL UP", w.pull_up),
        ("OVER G", w.over_g),
        ("FUEL LOW", w.fuel_low),
        ("BINGO", w.bingo),
        ("FLAMEOUT", w.flameout),
        ("GEAR SPD", w.gear_overspeed),
        ("GEAR UP", w.gear_up),
    ];
    let col_w = (f.x1 - f.x0) * 0.5;
    for (i, (name, on)) in cautions.iter().enumerate() {
        let x = f.x0 + col_w * (i % 2) as f32 + col_w * 0.5;
        let yy = y - step * 0.6 - step * (i / 2) as f32;
        if *on {
            dl.boxed_text([x, yy], f.txt * 0.8, Align::Center, name, Ink::Warning);
        } else {
            dl.text_mid([x, yy], f.txt * 0.8, Align::Center, name, Ink::MfdDim);
        }
    }
}

/// Ziel: optisches Zielbild (Drahtgitter) des gewählten Ziels, sonst
/// Radarmarke oder „NO TARGET“; darunter Name, Klasse, Entfernung, Peilung.
/// Bildfeld der TGT-Seite im rechten MFD-Bildschirm `screen`.
pub fn target_image_rect(screen: Rect) -> Rect {
    let f = frame(screen);
    Rect { min: [f.x0, screen.max[1] - f.h * 0.53], max: [f.x1, screen.max[1] - f.h * 0.11] }
}

/// TGT-Seite: das gewählte Ziel der Art des HUD-Modus (Bodenziel, Jäger,
/// Landebahn). Mit `camera_feed` liegt ein gerendertes Kamerabild unter dem
/// Bildfeld; gezeichnet werden dann nur Rahmen und Fadenkreuz.
pub(crate) fn target(dl: &mut DisplayList, fd: &FlightData, screen: Rect, mode: HudMode, camera_feed: bool) {
    if let Some(cam) = fd.camera.filter(|_| mode == HudMode::AirToGround) {
        return recon_camera(dl, fd, cam, screen, camera_feed);
    }
    let f = frame(screen);
    title(dl, screen, &f, "TARGET");
    let img = target_image_rect(screen);
    dl.rect(img, Ink::MfdDim);
    let c = img.center();
    let half = (img.max[1] - img.min[1]) * 0.5;
    let tick = half * 0.12;
    for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        let a = [c[0] + dx * half * 0.85, c[1] + dy * half * 0.85];
        dl.line(a, [a[0] - dx * tick, a[1] - dy * tick], Ink::MfdDim);
    }
    // Zustand, Bild (`Some(true)`: optisch, `Some(false)`: nur Radarmarke)
    // und Angaben: Name, rechts daneben, dann bis zu vier Zeilen.
    let (status, image, rows) = match mode {
        HudMode::AirToGround => ground_target(dl, fd, c, half, img, screen, camera_feed),
        _ => match if mode == HudMode::Nav { &fd.runway_target } else { &fd.air_target } {
            Some(t) => (
                if t.kind == MarkKind::Runway { "NAV" } else { sensor_status(t.seen.optical, t.seen.radar) },
                Some(t.seen.optical),
                Some((
                    t.label,
                    t.side.label(),
                    [
                        ("RANGE", format!("{:.1} KM", units::m_to_km(t.range))),
                        ("BEARING", format!("{:03}", heading_deg(t.bearing))),
                        ("CLOSURE", format!("{:+.0} M/S", t.closure_mps)),
                        ("", String::new()),
                    ],
                )),
            ),
            None => ("NO LOCK", None, None),
        },
    };
    dl.text_mid([f.x1, screen.max[1] - f.txt * 1.2], f.txt, Align::Right, status, Ink::Mfd);
    if mode != HudMode::AirToGround {
        match image {
            // Optisch: Bild aus dem Frontend; ohne Kamera ein Kreuz.
            Some(true) if camera_feed => {}
            Some(true) => {
                dl.line([c[0] - half * 0.2, c[1]], [c[0] + half * 0.2, c[1]], Ink::Mfd);
                dl.line([c[0], c[1] - half * 0.05], [c[0], c[1] + half * 0.1], Ink::Mfd);
            }
            Some(false) => {
                dl.rect(Rect::from_center(c, [half * 0.05, half * 0.05]), Ink::Mfd);
                dl.text_mid([c[0], c[1] - half * 0.3], f.txt * 0.85, Align::Center, "NO VISUAL", Ink::MfdDim);
            }
            None => dl.text_mid(c, f.txt, Align::Center, "NO TARGET", Ink::MfdDim),
        }
    }

    // Angaben
    let step = f.txt * 1.35;
    let y = img.min[1] - step * 0.9;
    if let Some((name, right, lines)) = rows {
        name_row(dl, &f, y, name, right, Ink::Warning);
        for (k, (label, value)) in lines.iter().enumerate().filter(|(_, l)| !l.1.is_empty()) {
            row(dl, &f, y - step * (k as f32 + 1.0), label, value, Ink::Mfd);
        }
    }
    let radar = if fd.radar_on { "ON" } else { "OFF" };
    let ink = if fd.radar_on { Ink::Warning } else { Ink::MfdDim };
    row(dl, &f, y - step * 5.0, &format!("LOOK {}", fd.look.label()), &format!("RADAR {radar}"), ink);
}

/// TGT-Seite mit gewählter Aufklärungskamera (M-032): ihr Bild entlang der
/// geneigten Sichtlinie (Bildhöhe = Fotokreis), Fadenkreuz und Kreis; was im
/// Kreis liegt, kommt aufs Foto. „IN FRAME“, wenn das gewählte Ziel jetzt
/// gültig im Bild wäre.
fn recon_camera(dl: &mut DisplayList, fd: &FlightData, cam: CameraInfo, screen: Rect, camera_feed: bool) {
    let f = frame(screen);
    title(dl, screen, &f, "CAMERA");
    dl.text_mid([f.x1, screen.max[1] - f.txt * 1.2], f.txt, Align::Right, "RECON", Ink::Mfd);
    let img = target_image_rect(screen);
    dl.rect(img, Ink::MfdDim);
    let c = img.center();
    let half = (img.max[1] - img.min[1]) * 0.5;
    dl.circle(c, half * 0.98, 40, Ink::Mfd);
    for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        let a = [c[0] + dx * half * 0.1, c[1] + dy * half * 0.1];
        dl.line(a, [c[0] + dx * half * 0.35, c[1] + dy * half * 0.35], Ink::Mfd);
    }
    let off = if fd.on_ground {
        Some("ON GROUND")
    } else if !cam.active {
        Some("BAY CLOSED")
    } else if !camera_feed {
        Some("NO VIDEO")
    } else {
        None
    };
    if let Some(text) = off {
        dl.text_mid([c[0], c[1] - half * 0.55], f.txt * 0.85, Align::Center, text, Ink::MfdDim);
    }
    if cam.in_frame {
        dl.boxed_text([c[0], img.min[1] + f.txt * 1.2], f.txt, Align::Center, "IN FRAME", Ink::Warning);
    }
    let step = f.txt * 1.35;
    let mut y = img.min[1] - step * 0.9;
    let (name, place, range) = fd.target.as_ref().map_or(("NO TARGET", "", String::new()), |t| {
        (t.short, t.place, format!("{:.1} KM", units::m_to_km(t.range)))
    });
    name_row(dl, &f, y, name, &range, Ink::Mfd);
    y -= step;
    if !place.is_empty() {
        row(dl, &f, y, "PLACE", place, Ink::Mfd);
    }
    y -= step;
    row(dl, &f, y, "PHOTOS", &cam.photos.to_string(), Ink::Mfd);
    y -= step;
    let max = format!("{:.1} KM", units::m_to_km(f29_core::weapons::PHOTO_RANGE_M));
    row(dl, &f, y, "MAX RANGE", &max, Ink::MfdDim);
}

fn sensor_status(optical: bool, radar: bool) -> &'static str {
    match (optical, radar) {
        (true, true) => "OPT RDR",
        (true, false) => "OPT",
        _ => "RDR",
    }
}

type TargetRows = (&'static str, &'static str, [(&'static str, String); 4]);

/// Bodenziel der TGT-Seite: Drahtgitterbild (ohne Kamera) bzw. Radarmarke
/// und Angaben; liefert Zustand und Zeilen, das Bild zeichnet es selbst.
fn ground_target(
    dl: &mut DisplayList,
    fd: &FlightData,
    c: [f32; 2],
    half: f32,
    img: Rect,
    screen: Rect,
    camera_feed: bool,
) -> (&'static str, Option<bool>, Option<TargetRows>) {
    let txt = frame(screen).txt;
    let Some(t) = &fd.target else {
        dl.text_mid(c, txt, Align::Center, "NO TARGET", Ink::MfdDim);
        return ("NO LOCK", None, None);
    };
    if t.optical && !camera_feed {
        dl.set_clip(Some(img));
        target_image(dl, t, c, half);
        dl.set_clip(Some(screen));
    } else if !t.optical {
        dl.rect(Rect::from_center(c, [half * 0.05, half * 0.05]), Ink::Mfd);
        dl.text_mid([c[0], c[1] - half * 0.3], txt * 0.85, Align::Center, "NO VISUAL", Ink::MfdDim);
    }
    let status = if t.destroyed { "DESTROYED" } else { sensor_status(t.optical, t.radar) };
    let role = match t.role {
        TargetRole::Primary => "PRIMARY",
        TargetRole::Secondary => "SECONDARY",
        TargetRole::None => "",
    };
    let class =
        if t.civilian { ("CIVILIAN", "DO NOT ATTACK".into()) } else { ("CLASS", t.class.label().into()) };
    let rows = [
        class,
        ("RANGE", format!("{:.1} KM", units::m_to_km(t.range))),
        ("BEARING", format!("{:03}", heading_deg(t.bearing))),
        ("PLACE", t.place.into()),
    ];
    (status, Some(t.optical), Some((t.short, role, rows)))
}

/// WPN-CAM-Seite: Bild der jüngsten Waffe mit Fernsehsuchkopf (Maverick) im
/// Flug, mit `camera_feed` aus dem Frontend gerendert. Fadenkreuz mit
/// Zielkästchen, solange der Suchkopf das Ziel verfolgt; ohne Waffe in der
/// Luft „NO SIGNAL“.
pub(crate) fn weapon_cam(dl: &mut DisplayList, fd: &FlightData, screen: Rect, camera_feed: bool) {
    let f = frame(screen);
    title(dl, screen, &f, "WPN CAM");
    let cam = fd.weapon_cam;
    let status = match cam {
        Some(c) if c.tracking.is_some() => "TRACK",
        Some(_) => "SEARCH",
        None => "",
    };
    dl.text_mid([f.x1, screen.max[1] - f.txt * 1.2], f.txt, Align::Right, status, Ink::Mfd);
    let img = target_image_rect(screen);
    dl.rect(img, Ink::MfdDim);
    let c = img.center();
    let half = (img.max[1] - img.min[1]) * 0.5;
    let Some(cam) = cam else {
        dl.text_mid(c, f.txt, Align::Center, "NO SIGNAL", Ink::MfdDim);
        return;
    };
    // Fadenkreuz mit Lücke in der Mitte
    for (dx, dy) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
        let a = [c[0] + dx * half * 0.15, c[1] + dy * half * 0.15];
        dl.line(a, [c[0] + dx * half * 0.6, c[1] + dy * half * 0.6], Ink::Mfd);
    }
    if cam.tracking.is_some() {
        dl.rect(Rect::from_center(c, [half * 0.12, half * 0.12]), Ink::Mfd);
    }
    if !camera_feed {
        dl.text_mid([c[0], c[1] - half * 0.4], f.txt * 0.85, Align::Center, "NO VIDEO", Ink::MfdDim);
    }
    let step = f.txt * 1.35;
    let y = img.min[1] - step * 0.9;
    let tracked = |i| fd.target.filter(|t| t.index == i).map_or("", |t| t.short);
    name_row(dl, &f, y, cam.kind.label(), cam.tracking.map_or("", |(i, _)| tracked(i)), Ink::Mfd);
    if let Some((_, range)) = cam.tracking {
        row(dl, &f, y - step, "RANGE", &format!("{:.1} KM", units::m_to_km(range)), Ink::Mfd);
    }
}

/// Drahtgitterbild des Ziels aus Sicht des Flugzeugs, so gezoomt, dass das
/// Ziel gut die Hälfte des Bildfelds füllt; dazu ein Bodengitter.
fn target_image(dl: &mut DisplayList, t: &TargetInfo, c: [f32; 2], half: f32) {
    let foot = t.offset_ned;
    let height = t.class.height();
    let center = foot + DVec3::new(0.0, 0.0, -height * 0.5);
    let range = center.length().max(1.0);
    let fwd = center / range;
    let right = fwd.cross(DVec3::new(0.0, 0.0, -1.0)).normalize_or_zero();
    let right = if right == DVec3::ZERO { DVec3::Y } else { right };
    let up = right.cross(fwd);
    let radius = t.class.radius().max(height);
    let zoom = f64::from(half) * 0.8 * range / radius;
    let (sh, ch) = (t.heading.sin(), t.heading.cos());
    // Zielachsen (vorn, rechts, oben) → NED relativ zum Flugzeug
    let to_ned = |p: [f64; 3]| foot + DVec3::new(p[0] * ch - p[1] * sh, p[0] * sh + p[1] * ch, -p[2]);
    let project = |v: DVec3| -> Option<[f32; 2]> {
        let z = v.dot(fwd);
        (z > 1.0).then(|| [c[0] + (v.dot(right) / z * zoom) as f32, c[1] + (v.dot(up) / z * zoom) as f32])
    };
    let seg = |dl: &mut DisplayList, a: [f64; 3], b: [f64; 3], ink: Ink| {
        if let (Some(pa), Some(pb)) = (project(to_ned(a)), project(to_ned(b))) {
            dl.line(pa, pb, ink);
        }
    };
    // Bodengitter
    let g = radius * 1.5;
    for k in -2..=2 {
        let o = g * f64::from(k) / 2.0;
        seg(dl, [o, -g, 0.0], [o, g, 0.0], Ink::MfdGrid);
        seg(dl, [-g, o, 0.0], [g, o, 0.0], Ink::MfdGrid);
    }
    // Quader
    for b in t.class.shape() {
        let [cx, cy, cz] = b.center.map(f64::from);
        let [hx, hy, hz] = b.half.map(f64::from);
        let corner = |i: usize| {
            [
                cx + if i & 1 != 0 { hx } else { -hx },
                cy + if i & 2 != 0 { hy } else { -hy },
                cz + if i & 4 != 0 { hz } else { -hz },
            ]
        };
        for i in 0..8 {
            for bit in [1, 2, 4] {
                if i & bit == 0 {
                    seg(dl, corner(i), corner(i | bit), Ink::Mfd);
                }
            }
        }
    }
}
