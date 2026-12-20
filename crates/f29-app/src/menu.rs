//! Menüführung vor dem Flug (M-036), Ablauf wie im Original: Titelbild →
//! Erkennung (Platzhalter) → Dienstplan (`roster.rs`) → Auftrag (annehmen
//! oder der Reihe nach ändern: Gebiet, Konfliktlage, Missionsart,
//! Gegnerqualität, Flugverhalten) → Lagebesprechung (Karte und Themen) →
//! Schlussauswahl (neue Mission, Lagebesprechung, Bewaffnung, Start). Eine
//! neue Mission und das Ende der Nachbesprechung führen zurück zum
//! Dienstplan.
//!
//! Die Simulation steht still, solange ein Menü offen ist; sie trägt aber
//! schon die Mission, die das Briefing beschreibt.

use crate::actions::Actions;
use crate::input::PilotInput;
use crate::joystick_config::Action;
use crate::roster::{self, Duty};
use crate::sim::{SimState, SimSystems};
use crate::ui::{self, Hit};
use crate::view::ViewSettings;
use bevy::input::ButtonState;
use bevy::input::keyboard::KeyboardInput;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use f29_core::roster::Mission;
use f29_core::rules::{Conflict, Landings, Opponents};
use f29_core::weapons::{Loadout, WeaponKind};
use f29_hud::arming::Arming;
use f29_hud::intel::Topic;
use f29_hud::{MAX_OPTIONS, Page, Row};

pub struct MenuPlugin;

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            Update,
            menu_input
                .in_set(SimSystems::Input)
                .after(crate::actions::keyboard_actions)
                .after(crate::joystick::joystick_input)
                .before(crate::actions::apply_actions),
        );
    }
}

/// Die Bildschirme vor dem Flug.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    /// Titelbild (`assets/title.png`), nur beim Start.
    Title,
    Identification,
    Roster,
    Assignment,
    Region,
    Conflict,
    MissionType,
    Opponents,
    Landings,
    /// Lagebesprechung: Karte (`ui.rs`, `hud.rs`) und je Thema ein Text.
    Intel,
    Arming,
    Final,
}

/// Inhalt des offenen Bildschirms.
pub fn page(state: &SimState) -> Page {
    let sim = &state.sim;
    let sp = &sim.config().spawn;
    let region = sim.config().theater.name.to_uppercase();
    let list = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let (title, lines, options) = match state.menu.unwrap_or(Screen::Final) {
        // eigene Bildschirme (`ui.rs`, `roster.rs`)
        Screen::Title | Screen::Arming | Screen::Roster => ("", vec![], vec![]),
        Screen::Identification => (
            "AIRCRAFT IDENTIFICATION",
            list(&["PLACEHOLDER - THE IDENTIFICATION", "QUIZ FOLLOWS IN A LATER VERSION."]),
            list(&["CONTINUE"]),
        ),
        Screen::Assignment => (
            "MISSION ASSIGNMENT",
            vec![
                format!("REGION: {region}"),
                format!("CONFLICT: {}", sp.conflict.rules().label),
                "MISSION: STRIKE MISSIONS".into(),
                format!("OPPONENTS: {}", sp.opponents.label()),
                format!("FLIGHT: {}", sp.landings.label()),
            ],
            list(&["ACCEPT MISSION", "CHANGE CHOICES"]),
        ),
        Screen::Region => {
            let names = state.theaters.iter().take(MAX_OPTIONS).map(|t| t.name.to_uppercase()).collect();
            ("REGION OF THE WORLD", vec![], names)
        }
        Screen::Conflict => {
            ("LEVEL OF CONFLICT", vec![], Conflict::ALL.map(|c| c.rules().label.to_string()).into())
        }
        Screen::MissionType => ("TYPE OF MISSION", vec![], list(&["STRIKE MISSIONS"])),
        Screen::Opponents => {
            ("OPPONENT QUALITY", vec![], Opponents::ALL.map(|o| format!("{} OPPONENTS", o.label())).into())
        }
        Screen::Landings => {
            ("FLIGHT PERFORMANCE", vec![], Landings::ALL.map(|l| l.label().to_string()).into())
        }
        Screen::Intel => {
            let text = match topic(state) {
                Topic::Targets => sim.briefing_targets(),
                Topic::Threats => sim.briefing_threats(),
                Topic::FlightPlan | Topic::Leave => sim.briefing_route(),
            };
            ("INTELLIGENCE BRIEFING", text, Topic::ALL.map(|t| t.label().to_string()).into())
        }
        // Das Briefing noch einmal, um die Mission einzuschätzen.
        Screen::Final => (
            "FINAL CHOICES",
            sim.briefing(),
            list(&["SELECT NEW MISSION", "INTELLIGENCE BRIEFING", "ARM YOUR PLANE", "BEGIN MISSION"]),
        ),
    };
    let rows = lines.into_iter().map(Row::from).collect();
    let shown = Topic::ALL.iter().position(|&t| t == state.intel_topic);
    let marked = shown.filter(|&k| state.menu == Some(Screen::Intel) && k != state.cursor);
    Page { title: title.into(), rows, options, cursor: state.cursor, marked }
}

/// Gezeigtes Thema der Lagebesprechung.
pub fn topic(state: &SimState) -> Topic {
    state.intel_topic
}

/// Liste der Bewaffnung: die Waffen, „leer“, „fertig“.
const ARM_ITEMS: usize = WeaponKind::ALL.len() + 2;

/// Inhalt des Bewaffnungsbildschirms.
pub fn arming(state: &SimState) -> Arming {
    let sim = &state.sim;
    let bays = sim.stores().bays.map(|b| b.kind.map(|k| (k.label().to_string(), b.count)));
    let items = WeaponKind::ALL
        .iter()
        .map(|k| k.spec().name.to_string())
        .chain(["EMPTY".into(), "ARMING COMPLETE".into()]);
    Arming {
        bays,
        items: items.collect(),
        cursor: state.cursor,
        bay: state.arm_bay,
        fuel: (sim.fuel_required_kg(), sim.fuel_carried_kg()),
    }
}

/// Bewaffnung bedienen: in der Liste eine Waffe nehmen, dann mit den Pfeilen
/// einen Schacht wählen und sie dort ablegen. Mit der Maus ebenso: Zeiger
/// über Waffe bzw. Schacht (Tabelle oder Bild), Klick bestätigt; ein Klick
/// auf eine andere Waffe tauscht sie, solange ein Schacht gewählt wird.
fn arm(
    state: &mut SimState,
    (up, down, left, right, ok): (bool, bool, bool, bool, bool),
    hit: Option<Hit>,
    click: bool,
) {
    let mut ok = ok;
    match (state.arm_bay, hit) {
        (None, Some(Hit::Option(i))) => {
            state.cursor = i;
            ok |= click;
        }
        (Some(_), Some(Hit::Bay(k))) => {
            state.arm_bay = Some(k);
            ok |= click;
        }
        (Some(_), Some(Hit::Option(i))) if click => state.cursor = i,
        _ => {}
    }
    match state.arm_bay {
        None => {
            let n = ARM_ITEMS;
            let step = |c: usize, d: usize| (c + d) % n;
            let mut c = state.cursor;
            c = if up {
                step(c, n - 1)
            } else if down {
                step(c, 1)
            } else {
                c
            };
            // Spalten zu je `ROWS` Einträgen
            let rows = f29_hud::arming::ROWS;
            if left || right {
                c = step(c, if right { rows } else { n - rows });
            }
            state.cursor = c.min(n - 1);
            if ok && state.cursor == n - 1 {
                open(state, Screen::Final);
            } else if ok {
                state.arm_bay = Some(0);
            }
        }
        Some(mut k) => {
            // 2×2, Nase links: hoch/runter wechselt die Seite, links/rechts
            // vorn/hinten.
            k ^= usize::from(up || down) | usize::from(left || right) << 1;
            state.arm_bay = Some(k);
            if ok {
                let mut config = state.sim.config().clone();
                let mut l = Loadout(state.sim.stores().bays.map(|b| b.kind));
                l.0[k] = WeaponKind::ALL.get(state.cursor).copied();
                config.spawn.loadout = Some(l);
                state.reset(config);
                state.arm_bay = None;
            }
        }
    }
}

/// Öffnet einen Bildschirm; Auswahllisten beginnen bei der aktuellen Wahl.
fn open(state: &mut SimState, screen: Screen) {
    let config = state.sim.config();
    let sp = &config.spawn;
    state.cursor = match screen {
        Screen::Region => state.theaters.iter().position(|t| t.name == config.theater.name).unwrap_or(0),
        Screen::Conflict => sp.conflict as usize,
        Screen::Opponents => sp.opponents as usize,
        Screen::Landings => sp.landings as usize,
        _ => 0,
    };
    state.menu = Some(screen);
}

/// Neue Mission: nächster Seed (SplitMix64), dieselben Einstellungen, die
/// vorgeschlagene Beladung.
fn new_mission(state: &mut SimState) {
    let mut config = state.sim.config().clone();
    config.spawn.loadout = None;
    let z = config.seed.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    config.seed = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB) >> 1;
    state.reset(config);
}

/// Wahl auf dem offenen Bildschirm.
fn choose(state: &mut SimState, choice: usize) {
    let mut config = state.sim.config().clone();
    let next = match state.menu {
        Some(Screen::Title) => Some(Screen::Identification),
        Some(Screen::Identification) => Some(Screen::Roster),
        Some(Screen::Roster) => Some(Screen::Assignment),
        Some(Screen::Assignment) => Some(if choice == 0 { Screen::Intel } else { Screen::Region }),
        Some(Screen::Region) => {
            if let Some(t) = state.theaters.get(choice) {
                config.theater = t.clone();
                state.reset(config);
            }
            Some(Screen::Conflict)
        }
        Some(Screen::Conflict) => {
            config.spawn.conflict = Conflict::ALL[choice];
            state.reset(config);
            Some(Screen::MissionType)
        }
        Some(Screen::MissionType) => Some(Screen::Opponents),
        Some(Screen::Opponents) => {
            config.spawn.opponents = Opponents::ALL[choice];
            state.reset(config);
            Some(Screen::Landings)
        }
        Some(Screen::Landings) => {
            config.spawn.landings = Landings::ALL[choice];
            state.reset(config);
            Some(Screen::Intel)
        }
        // Die Themen zeigt schon der Cursor; nur „LEAVE BRIEFING“ führt weiter.
        Some(Screen::Intel) if Topic::ALL[choice] != Topic::Leave => return,
        Some(Screen::Intel | Screen::Arming) => Some(Screen::Final),
        Some(Screen::Final) => match choice {
            0 => {
                new_mission(state);
                Some(Screen::Roster)
            }
            1 => Some(Screen::Intel),
            2 => Some(Screen::Arming),
            _ => None,
        },
        None => None,
    };
    match next {
        Some(s) => open(state, s),
        None => state.menu = None,
    }
}

/// Bedienung: Pfeile bzw. W/S oder Blick vorn/hinten am Joystick wählen,
/// Leertaste, Enter bzw. Auslöser bestätigen. Mit der Maus folgt die Wahl
/// dem Zeiger, sobald er sich bewegt, und ein Linksklick bestätigt. Alle
/// anderen Aktionen ruhen im Menü (nur Escape und Alt+Q beenden, außer bei
/// der Namenseingabe). Am Ende der Nachbesprechung kommt der Einsatz in die
/// Akte des Piloten und der Dienstplan öffnet sich mit einer neuen Mission.
#[allow(clippy::too_many_arguments)]
fn menu_input(
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut typed: MessageReader<KeyboardInput>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut last: Local<Option<Vec2>>,
    mut actions: ResMut<Actions>,
    mut state: ResMut<SimState>,
    mut duty: ResMut<Duty>,
    mut pilot: ResMut<PilotInput>,
    mut view: ResMut<ViewSettings>,
) {
    let text: String =
        typed.read().filter(|k| k.state == ButtonState::Pressed).filter_map(|k| k.text.as_deref()).collect();
    let pointer = ui::cursor_px(&window);
    let (moved, click) = (pointer != *last, buttons.just_pressed(MouseButton::Left));
    let alternate = buttons.just_pressed(MouseButton::Right);
    *last = pointer;
    let hit = pointer.filter(|_| moved || click || alternate).and_then(|p| ui::hit(&state, &duty, p));
    let clicked = click && hit.is_some();
    if state.menu.is_none() {
        // Leertaste oder ein Klick auf CONTINUE blättert die Nachbesprechung
        // wie Enter und Auslöser (beide `Action::Fire`).
        if state.sim.mission_over() && (keys.just_pressed(KeyCode::Space) || clicked) {
            view.debrief += 1;
        }
        // Fliegt ein Pilot aus dem Dienstplan, folgt noch die Ehrung.
        let screens = f29_hud::debrief::screens(&state.sim.score()).len() + usize::from(duty.pilot.is_some());
        if state.sim.mission_over() && view.debrief >= screens {
            view.debrief = 0;
            duty.record(&Mission::of(&state.sim));
            new_mission(&mut state);
            open(&mut state, Screen::Roster);
            *pilot = PilotInput::matching(&state.sim);
        }
        return;
    }
    let act = |a: Action| actions.0.iter().any(|&(x, pressed, _)| x == a && pressed);
    let up = keys.any_just_pressed([KeyCode::ArrowUp, KeyCode::KeyW]) || act(Action::LookForward);
    let down = keys.any_just_pressed([KeyCode::ArrowDown, KeyCode::KeyS]) || act(Action::LookAft);
    let ok = keys.just_pressed(KeyCode::Space) || act(Action::Fire);
    let left = keys.any_just_pressed([KeyCode::ArrowLeft, KeyCode::KeyA]) || act(Action::LookLeft);
    let right = keys.any_just_pressed([KeyCode::ArrowRight, KeyCode::KeyD]) || act(Action::LookRight);
    actions.0.retain(|&(a, ..)| a == Action::Quit);
    // Das Titelbild hat keine Auswahl; ein Klick irgendwo genügt.
    if state.menu == Some(Screen::Title) {
        if ok || click {
            choose(&mut state, 0);
        }
        return;
    }
    if state.menu == Some(Screen::Arming) {
        arm(&mut state, (up, down, left, right, ok), hit, click);
        *pilot = PilotInput::matching(&state.sim);
        return;
    }
    if state.menu == Some(Screen::Roster) {
        let k = roster::Keys {
            up,
            down,
            ok,
            enter: keys.just_pressed(KeyCode::Enter),
            escape: keys.just_pressed(KeyCode::Escape),
            backspace: keys.just_pressed(KeyCode::Backspace),
            replace: keys.just_pressed(KeyCode::Delete) || (alternate && matches!(hit, Some(Hit::Row(_)))),
            text,
            hit,
            click,
        };
        // Bei der Namenseingabe beendet Escape nur die Eingabe.
        if matches!(duty.mode, roster::Mode::Name(_)) {
            actions.0.clear();
        }
        // Der gewählte Pilot fliegt mit seinen Einstellungen weiter.
        if let Some(s) = duty.input(&k, state.sim.config()) {
            let mut config = state.sim.config().clone();
            s.apply(&mut config, &state.theaters);
            state.reset(config);
            choose(&mut state, 0);
            *pilot = PilotInput::matching(&state.sim);
        }
        return;
    }
    let n = page(&state).options.len();
    // Lagebesprechung: Themen nur per Klick (sonst wechselte die Ansicht auf
    // dem Weg zur Karte); LEAVE BRIEFING folgt dem Zeiger wie überall.
    let intel = state.menu == Some(Screen::Intel);
    if let Some(Hit::Option(i)) = hit
        && (!intel || click || Topic::ALL[i] == Topic::Leave)
    {
        state.cursor = i;
    }
    let ok = ok || clicked;
    if up {
        state.cursor = (state.cursor + n - 1) % n;
    }
    if down {
        state.cursor = (state.cursor + 1) % n;
    }
    if ok {
        let choice = state.cursor;
        choose(&mut state, choice);
        *pilot = PilotInput::matching(&state.sim);
    }
    // Das gezeigte Thema folgt dem Cursor, solange er auf einem Thema steht.
    if state.menu == Some(Screen::Intel) && Topic::ALL[state.cursor] != Topic::Leave {
        state.intel_topic = Topic::ALL[state.cursor];
    }
}
