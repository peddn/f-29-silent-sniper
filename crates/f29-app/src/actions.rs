//! Eine Aktionsliste für Tastatur und Joystick: Beide melden nur, welche
//! [`Action`] gedrückt bzw. gehalten ist; ausgeführt wird an genau einer
//! Stelle ([`apply_actions`]). Die Tastaturbelegung steht hier als Tabelle
//! ([`KEYS`], nach dem Original),
//! die des Joysticks in `config/joystick.cfg`. Achsen (Knüppel, Schub) liest
//! jedes Gerät selbst (`input.rs`, `joystick.rs`).

use crate::input::PilotInput;
use crate::joystick_config::Action;
use crate::mfd::MfdView;
use crate::sim::{SimState, SimSystems};
use crate::view::{ViewMode, ViewSettings};
use bevy::app::AppExit;
use bevy::prelude::*;
use f29_core::controls::weapon_flags;
use f29_core::sensors::LookDir;
use f29_hud::mfd::RightPage;

pub struct ActionsPlugin;

impl Plugin for ActionsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Actions>().add_systems(
            Update,
            (keyboard_actions, apply_actions.after(crate::joystick::joystick_input))
                .chain()
                .in_set(SimSystems::Input),
        );
    }
}

/// Aktionen dieses Frames: (Aktion, eben gedrückt, gehalten).
#[derive(Resource, Debug, Default)]
pub struct Actions(pub Vec<(Action, bool, bool)>);

impl Actions {
    pub fn push(&mut self, action: Action, pressed: bool, held: bool) {
        if pressed || held {
            self.0.push((action, pressed, held));
        }
    }
}

impl Action {
    /// Bedient das Flugzeug (statt Ansicht, Anzeigen und Programm).
    fn flies(self) -> bool {
        use Action::*;
        matches!(
            self,
            Gun | Fire
                | NextWeapon
                | BayDoors
                | Chaff
                | Flare
                | Ecm
                | IrJammer
                | Eject
                | Radar
                | NextSteerpoint
                | LookForward
                | LookRight
                | LookAft
                | LookLeft
                | Gear
                | Flaps
                | Airbrake
        )
    }
}

/// Umschalttaste einer Tastenkombination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mod {
    /// Ohne Shift, Strg und Alt.
    None,
    Shift,
    Ctrl,
    Alt,
}

/// Tastaturbelegung nach dem Original, als physische Tasten: Jede Taste
/// liegt dort, wo sie auf der US-Tastatur des Originals liegt, gleich welche
/// Tastatur angeschlossen ist. Auf der deutschen heißt `Slash` „-“, `KeyZ`
/// „Y“; `Minus` und `Equal` (Schub, `input.rs`) heißen „ß“ und „´“.
const KEYS: [(KeyCode, Mod, Action); 44] = [
    // Ziffernreihe: Täuschkörper, Störer, Flugzeug (5 und 7 bleiben frei für
    // Täuschziel und Autopilot, M-018, M-021)
    (KeyCode::Digit1, Mod::None, Action::Flare),
    (KeyCode::Digit2, Mod::None, Action::Chaff),
    (KeyCode::Digit3, Mod::None, Action::IrJammer),
    (KeyCode::Digit4, Mod::None, Action::Ecm),
    (KeyCode::Digit6, Mod::None, Action::Gear),
    (KeyCode::Digit8, Mod::None, Action::BayDoors),
    (KeyCode::Digit9, Mod::None, Action::Flaps),
    (KeyCode::Digit0, Mod::None, Action::Airbrake),
    // Waffen
    (KeyCode::Space, Mod::None, Action::NextWeapon),
    (KeyCode::Enter, Mod::None, Action::Fire),
    (KeyCode::Backspace, Mod::None, Action::Gun),
    // Zielsuche und, mit Shift, Blick aus dem Cockpit: links, rechts, hinten, vorn
    (KeyCode::KeyM, Mod::None, Action::LookLeft),
    (KeyCode::Comma, Mod::None, Action::LookRight),
    (KeyCode::Period, Mod::None, Action::LookAft),
    (KeyCode::Slash, Mod::None, Action::LookForward),
    (KeyCode::KeyM, Mod::Shift, Action::CockpitLeft),
    (KeyCode::Comma, Mod::Shift, Action::CockpitRight),
    (KeyCode::Period, Mod::Shift, Action::CockpitAft),
    (KeyCode::Slash, Mod::Shift, Action::CockpitForward),
    // Karte und Zeitraffer
    (KeyCode::KeyZ, Mod::None, Action::ZoomIn),
    (KeyCode::KeyX, Mod::None, Action::ZoomOut),
    (KeyCode::KeyZ, Mod::Shift, Action::TimeWarp),
    (KeyCode::KeyX, Mod::Shift, Action::TimeNormal),
    // Anzeigen
    (KeyCode::F2, Mod::None, Action::HudMode),
    (KeyCode::F3, Mod::None, Action::MapMode),
    (KeyCode::F4, Mod::None, Action::Page(RightPage::Target)),
    (KeyCode::F5, Mod::None, Action::Page(RightPage::Weapons)),
    (KeyCode::F6, Mod::None, Action::Page(RightPage::Systems)),
    (KeyCode::F7, Mod::None, Action::Page(RightPage::Mission)),
    (KeyCode::F10, Mod::None, Action::Page(RightPage::Mission)),
    // Ansichten
    (KeyCode::F1, Mod::None, Action::ViewCockpit),
    (KeyCode::F1, Mod::Shift, Action::ViewChase),
    (KeyCode::KeyC, Mod::None, Action::WideView),
    (KeyCode::F10, Mod::Shift, Action::Eject),
    (KeyCode::KeyP, Mod::Alt, Action::Pause),
    (KeyCode::KeyQ, Mod::Alt, Action::Quit),
    (KeyCode::Escape, Mod::None, Action::Quit),
    // Ohne Gegenstück im Original
    (KeyCode::Tab, Mod::None, Action::MfdPage),
    (KeyCode::KeyV, Mod::None, Action::Radar),
    (KeyCode::KeyN, Mod::None, Action::NextSteerpoint),
    (KeyCode::KeyP, Mod::None, Action::Pause),
    (KeyCode::KeyR, Mod::None, Action::Restart),
    (KeyCode::F3, Mod::Shift, Action::Retro),
    (KeyCode::F4, Mod::Shift, Action::HudToggle),
];

/// Tastatur → Aktionen.
pub fn keyboard_actions(keys: Res<ButtonInput<KeyCode>>, mut actions: ResMut<Actions>) {
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let ctrl = keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight]);
    let alt = keys.any_pressed([KeyCode::AltLeft, KeyCode::AltRight]);
    let active = match (shift, ctrl, alt) {
        (false, false, false) => Mod::None,
        (true, false, false) => Mod::Shift,
        (false, true, false) => Mod::Ctrl,
        (false, false, true) => Mod::Alt,
        _ => return,
    };
    for &(key, m, action) in &KEYS {
        // Escape beendet immer, auch mit Umschalttaste.
        if m == active || key == KeyCode::Escape {
            actions.push(action, keys.just_pressed(key), keys.pressed(key));
        }
    }
}

/// Führt alle Aktionen des Frames aus.
#[allow(clippy::too_many_arguments)]
pub fn apply_actions(
    mut actions: ResMut<Actions>,
    mut pilot: ResMut<PilotInput>,
    mut view: ResMut<ViewSettings>,
    mut mfd: ResMut<MfdView>,
    mut state: ResMut<SimState>,
    mut exit: MessageWriter<AppExit>,
) {
    pilot.gun = false;
    pilot.trigger = false;
    let cockpit = |view: &mut ViewSettings, look: LookDir| {
        view.mode = ViewMode::Cockpit;
        view.look = look;
    };
    for (action, pressed, held) in std::mem::take(&mut actions.0) {
        match action {
            // Nach dem Missionsende blättert der Auslöser die Nachbesprechung.
            Action::Fire if state.sim.mission_over() => view.debrief += usize::from(pressed),
            // In der Pause bleibt das Flugzeug, wie es ist: Sonst wirkten die
            // Tasten gesammelt beim Fortsetzen (auch der Schleudersitz).
            a if state.paused && a.flies() => {}
            Action::Gun => pilot.gun |= held,
            Action::Fire => {
                pilot.trigger |= held;
                if pressed {
                    pilot.weapons |= weapon_flags::RELEASE;
                }
            }
            _ if !pressed => {}
            Action::NextWeapon => pilot.weapons |= weapon_flags::NEXT_BAY,
            Action::BayDoors => pilot.weapons |= weapon_flags::BAY_DOORS,
            Action::Chaff => pilot.weapons |= weapon_flags::CHAFF,
            Action::Flare => pilot.weapons |= weapon_flags::FLARE,
            Action::Ecm => pilot.weapons |= weapon_flags::ECM,
            Action::IrJammer => pilot.weapons |= weapon_flags::IR_JAMMER,
            Action::Eject => pilot.weapons |= weapon_flags::EJECT,
            Action::Radar => pilot.radar_toggle = true,
            Action::NextSteerpoint => pilot.next_steerpoint = true,
            Action::LookForward => pilot.look = LookDir::Forward.code(),
            Action::LookRight => pilot.look = LookDir::Right.code(),
            Action::LookAft => pilot.look = LookDir::Aft.code(),
            Action::LookLeft => pilot.look = LookDir::Left.code(),
            Action::Gear => pilot.gear = !pilot.gear,
            Action::Flaps => pilot.flaps = !pilot.flaps,
            Action::Airbrake => pilot.airbrake = !pilot.airbrake,
            Action::MapZoom => mfd.0.cycle_zoom(),
            Action::ZoomIn => mfd.0.zoom_in(),
            Action::ZoomOut => mfd.0.zoom_out(),
            Action::MapMode => mfd.0.toggle_map_mode(),
            Action::MfdPage => mfd.0.next_page(),
            Action::Page(page) => mfd.0.right_page = page,
            Action::HudMode => view.hud_mode = view.hud_mode.next(),
            Action::View => {
                view.mode = match view.mode {
                    ViewMode::Cockpit => ViewMode::Chase,
                    ViewMode::Chase => ViewMode::Cockpit,
                }
            }
            Action::CockpitForward | Action::ViewCockpit => cockpit(&mut view, LookDir::Forward),
            Action::CockpitLeft => cockpit(&mut view, LookDir::Left),
            Action::CockpitAft => cockpit(&mut view, LookDir::Aft),
            Action::CockpitRight => cockpit(&mut view, LookDir::Right),
            Action::ViewChase => view.mode = ViewMode::Chase,
            Action::Retro => view.retro = view.retro.next(),
            Action::HudToggle => view.hud = !view.hud,
            Action::WideView => view.wide = !view.wide,
            Action::Pause => state.paused = !state.paused,
            Action::TimeWarp => state.cycle_time_scale(),
            Action::TimeNormal => state.time_scale = 1,
            Action::Restart => {
                state.restart();
                *pilot = PilotInput::matching(&state.sim);
                view.debrief = 0;
            }
            Action::Quit => {
                state.save_replay();
                exit.write(AppExit::Success);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::ecs::system::RunSystemOnce as _;

    /// In der Pause bedient keine Taste das Flugzeug, auch nicht danach;
    /// Anzeigen und die Pause selbst schon.
    #[test]
    fn pause_ignores_flight_controls() {
        let mut world = World::new();
        world.insert_resource(SimState::new(f29_core::SimConfig::new(1)));
        world.init_resource::<Actions>();
        world.init_resource::<PilotInput>();
        world.init_resource::<ViewSettings>();
        world.init_resource::<MfdView>();
        world.init_resource::<Messages<AppExit>>();
        let mut press = |a: Action| {
            world.resource_mut::<Actions>().push(a, true, false);
            world.run_system_once(apply_actions).unwrap();
            let p = world.resource::<PilotInput>();
            (p.weapons, p.gear, world.resource::<SimState>().paused, world.resource::<ViewSettings>().wide)
        };
        assert_eq!(press(Action::Pause), (0, false, true, false));
        assert_eq!(press(Action::Eject), (0, false, true, false));
        assert_eq!(press(Action::Gear), (0, false, true, false));
        assert_eq!(press(Action::WideView), (0, false, true, true));
        assert_eq!(press(Action::Pause), (0, false, false, true));
        assert_eq!(press(Action::Eject), (weapon_flags::EJECT, false, false, true));
    }

    #[test]
    fn no_key_combination_is_bound_twice() {
        for (i, (key, m, _)) in KEYS.iter().enumerate() {
            assert!(
                !KEYS[..i].iter().any(|(k, n, _)| k == key && n == m),
                "{key:?} mit {m:?} doppelt belegt"
            );
        }
    }
}
