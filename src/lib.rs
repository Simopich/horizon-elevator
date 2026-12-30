use std::collections::HashMap;
use std::sync::Mutex;

use mod_api::{
    Block, BlocksEvent, Config, ConfigKind, ConfigLoadingEvent, ConfigReloadingEvent,
    ConfigUnloadingEvent, Hooks, HostSide, LevelRef, PlayerInputEvent, PlayerLoggedOutEvent,
    PlayerRef, RegisterConfigsEvent, RegistrationContext, ServerHost, SoundSource,
};
use serde::Deserialize;

const ID: &str = "elevator";
const DEFAULT_CONFIG: &str = include_str!("server-default.toml");
const COLORS: [&str; 16] = [
    "white",
    "orange",
    "magenta",
    "light_blue",
    "yellow",
    "lime",
    "pink",
    "gray",
    "light_gray",
    "cyan",
    "purple",
    "blue",
    "brown",
    "green",
    "red",
    "black",
];

// ServerboundPlayerInputPacket bit layout in the pinned Horizon engine.
const JUMP: u8 = 0x10;
const SNEAK: u8 = 0x20;

#[derive(Clone, Copy, Deserialize)]
#[serde(default)]
struct Settings {
    range: i32,
    same_color: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            range: 384,
            same_color: false,
        }
    }
}

impl Settings {
    fn parse(text: &str) -> Option<Self> {
        let mut settings: Self = toml::from_str(text).ok()?;
        settings.range = settings.range.clamp(3, 4064);
        Some(settings)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    Up,
    Down,
}

impl Direction {
    fn pressed(previous: u8, current: u8) -> Option<Self> {
        // With both keys held, wait for a fresh, unambiguous press.
        match (current, current & !previous) {
            (JUMP, JUMP) => Some(Self::Up),
            (SNEAK, SNEAK) => Some(Self::Down),
            _ => None,
        }
    }

    fn floors(self, y: i32, min_y: i32, top: i32, range: i32) -> impl Iterator<Item = i32> {
        // top is exclusive. A destination needs two blocks of clearance above it.
        (1..=range)
            .map_while(move |distance| match self {
                Self::Up => y.checked_add(distance),
                Self::Down => y.checked_sub(distance),
            })
            .filter(move |floor| min_y <= *floor && *floor <= top.saturating_sub(3))
    }
}

#[derive(Default)]
struct State {
    settings: Settings,
    held: HashMap<u128, u8>,
}

#[derive(Default)]
pub struct Elevator {
    state: Mutex<State>,
}

#[mod_api::horizon_mod]
impl Hooks for Elevator {
    fn blocks(&self, _cx: &RegistrationContext, event: &mut BlocksEvent<'_>) {
        for color in COLORS {
            let mut block = Block::new(format!("{ID}:{color}_elevator"), "minecraft:stone");
            block.properties.hardness = Some(0.8);
            block.properties.explosion_resistance = Some(3.0);
            block.properties.requires_tool = Some(false);
            event.blocks.push(block);
        }
    }

    fn register_configs(&self, _host: HostSide, event: &mut RegisterConfigsEvent<'_>) {
        event
            .configs
            .push(Config::new(ID, ConfigKind::Server, DEFAULT_CONFIG));
    }

    fn config_loading(&self, _host: HostSide, event: &mut ConfigLoadingEvent<'_>) {
        if event.config.mod_id == ID {
            self.state.lock().unwrap().settings =
                Settings::parse(&event.config.text).unwrap_or_default();
        }
    }

    fn config_reloading(&self, _host: HostSide, event: &mut ConfigReloadingEvent<'_>) {
        if event.config.mod_id == ID
            && let Some(settings) = Settings::parse(&event.config.text)
        {
            self.state.lock().unwrap().settings = settings;
        }
    }

    fn config_unloading(&self, _host: &mut dyn ServerHost, event: &mut ConfigUnloadingEvent<'_>) {
        if event.config.mod_id == ID {
            *self.state.lock().unwrap() = State::default();
        }
    }

    fn player_logged_out(&self, _host: &mut dyn ServerHost, event: &mut PlayerLoggedOutEvent<'_>) {
        self.state.lock().unwrap().held.remove(&event.player);
    }

    fn player_input(&self, host: &mut dyn ServerHost, event: &mut PlayerInputEvent<'_>) {
        let current = event.flags as u8 & (JUMP | SNEAK);
        let (direction, settings) = {
            let mut state = self.state.lock().unwrap();
            let previous = if current == 0 {
                state.held.remove(&event.player)
            } else {
                state.held.insert(event.player, current)
            };
            (
                Direction::pressed(previous.unwrap_or(0), current),
                state.settings,
            )
        };
        if let Some(direction) = direction
            && let Some(player) = host.player(event.player)
        {
            travel(host, player, direction, settings);
        }
    }
}

fn travel(host: &mut dyn ServerHost, player: PlayerRef, direction: Direction, settings: Settings) {
    let entity = player.entity();
    if entity.is_alive(host) != Some(true)
        || entity.is_passenger(host) != Some(false)
        || player.is_spectator(host) != Some(false)
        || player
            .abilities(host)
            .is_none_or(|abilities| abilities.flying)
        || host
            .living(entity)
            .and_then(|living| living.is_sleeping(host))
            != Some(false)
    {
        return;
    }
    let Some(position) = entity.position(host) else {
        return;
    };
    let floor = match (entity.on_ground(host), direction) {
        (Some(true), _) => source_floor(position),
        // Horizon can apply the client's first jump movement before delivering
        // its input hook. Use the previous accepted feet position to locate
        // the departure block of this same key press.
        (Some(false), Direction::Up) => entity
            .previous_position(host)
            .and_then(|previous| takeoff_floor(previous, position)),
        _ => None,
    };
    let Some([x, y, z]) = floor else {
        return;
    };
    let Some(level) = player.level(host) else {
        return;
    };
    let Some(source) = level.block(host, [x, y, z]) else {
        return;
    };
    let source_id = source.id(host);
    if !is_elevator(&source_id) {
        return;
    }
    let Some((min_y, height)) = level.height(host) else {
        return;
    };
    let Some(top) = min_y.checked_add(height) else {
        return;
    };
    let Some(border) = level.world_border(host) else {
        return;
    };
    let Some(box_at_source) = entity.bounding_box(host) else {
        return;
    };

    let other_colors = (!settings.same_color)
        .then(|| COLORS.map(|color| host.block_key(&format!("{ID}:{color}_elevator"))));

    for floor in direction.floors(y, min_y, top, settings.range) {
        let Some(block) = level.block(host, [x, floor, z]) else {
            // All floors are in the same chunk column. An unavailable read
            // cannot be treated as an empty or valid destination.
            return;
        };
        if block != source
            && !other_colors
                .as_ref()
                .is_some_and(|colors| colors.contains(&Some(block)))
        {
            continue;
        }

        let target = [
            f64::from(x) + 0.5,
            f64::from(floor) + 1.0,
            f64::from(z) + 0.5,
        ];
        let aabb = landing_box(box_at_source, position, target);
        if !inside_border(aabb, border) || !clear_landing(host, level, [x, floor, z], aabb) {
            continue;
        }

        if entity.teleport_to(host, target, None) {
            let _ = entity.reset_fall_distance(host);
            let _ = player.set_velocity(host, [0.0; 3]);
            let _ = player.play_sound(
                host,
                "minecraft:entity.enderman.teleport",
                SoundSource::Players,
                0.4,
                1.3,
            );
        }
        return;
    }
}

fn is_elevator(id: &str) -> bool {
    id.strip_prefix("elevator:")
        .and_then(|path| path.strip_suffix("_elevator"))
        .is_some_and(|color| COLORS.contains(&color))
}

fn source_floor([x, y, z]: [f64; 3]) -> Option<[i32; 3]> {
    if ![x, y, z].iter().all(|value| value.is_finite()) || (y - y.round()).abs() > 0.001 {
        return None;
    }
    Some([
        x.floor() as i32,
        (y.round() as i32).checked_sub(1)?,
        z.floor() as i32,
    ])
}

fn takeoff_floor(previous: [f64; 3], current: [f64; 3]) -> Option<[i32; 3]> {
    let rise = current[1] - previous[1];
    let dx = current[0] - previous[0];
    let dz = current[2] - previous[2];
    if rise > 0.0 && rise <= 1.0 && dx.hypot(dz) <= 0.75 {
        source_floor(previous)
    } else {
        None
    }
}

fn landing_box([min, max]: [[f64; 3]; 2], source: [f64; 3], target: [f64; 3]) -> [f64; 6] {
    let dx = target[0] - source[0];
    let dz = target[2] - source[2];
    // Leave room to stand even when the input packet has already applied
    // the crouching pose. Keep larger bounds for modded player dimensions.
    [
        min[0] + dx,
        target[1],
        min[2] + dz,
        max[0] + dx,
        target[1] + (max[1] - min[1]).max(1.8),
        max[2] + dz,
    ]
}

fn inside_border(aabb: [f64; 6], [min_x, min_z, max_x, max_z]: [f64; 4]) -> bool {
    aabb[0] >= min_x && aabb[2] >= min_z && aabb[3] <= max_x && aabb[5] <= max_z
}

fn clear_landing(
    host: &dyn ServerHost,
    level: LevelRef,
    [x, y, z]: [i32; 3],
    aabb: [f64; 6],
) -> bool {
    // Collision alone also admits hazards such as fire, portals and fluids.
    (1..=2).all(|offset| {
        level.block(host, [x, y + offset, z]).is_some_and(|block| {
            matches!(
                block.id(host).as_str(),
                "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air"
            )
        })
    }) && level.has_collisions(host, aabb) == Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_fresh_unambiguous_press_moves() {
        assert_eq!(Direction::pressed(0, JUMP), Some(Direction::Up));
        assert_eq!(Direction::pressed(0, SNEAK), Some(Direction::Down));
        assert_eq!(Direction::pressed(JUMP, JUMP), None);
        assert_eq!(Direction::pressed(0, JUMP | SNEAK), None);
        assert_eq!(Direction::pressed(JUMP | SNEAK, JUMP), None);
        assert_eq!(Direction::pressed(SNEAK, JUMP), Some(Direction::Up));
        assert_eq!(Direction::pressed(SNEAK, 0), None);
    }

    #[test]
    fn floors_are_nearest_first_and_reserve_headroom() {
        assert_eq!(
            Direction::Up.floors(6, -64, 10, 12).collect::<Vec<_>>(),
            [7]
        );
        assert_eq!(
            Direction::Down
                .floors(-61, -64, 320, 25)
                .collect::<Vec<_>>(),
            [-62, -63, -64],
        );
        assert_eq!(
            Direction::Up.floors(12, -64, 320, 3).collect::<Vec<_>>(),
            [13, 14, 15]
        );
        assert_eq!(
            Direction::Down.floors(9, -64, 10, 3).collect::<Vec<_>>(),
            [7, 6],
        );
        assert_eq!(Direction::Up.floors(i32::MAX, 0, i32::MAX, 3).count(), 0);
    }

    #[test]
    fn source_use_fractional_negative_columns_and_require_a_floor() {
        assert_eq!(source_floor([-0.01, 65.0, -2.7]), Some([-1, 64, -3]));
        assert_eq!(source_floor([0.3, 65.5, 0.7]), None);
        assert_eq!(source_floor([0.3, f64::NAN, 0.7]), None);
    }

    #[test]
    fn jump_press_can_arrive_after_its_first_move() {
        let ground = [0.25, 65.0, 0.75];
        assert_eq!(takeoff_floor(ground, [0.25, 65.42, 0.75]), Some([0, 64, 0]));
        assert_eq!(
            takeoff_floor([0.25, 65.42, 0.75], [0.25, 65.75, 0.75]),
            None
        );
        assert_eq!(takeoff_floor(ground, [0.25, 64.7, 0.75]), None);
        assert_eq!(takeoff_floor(ground, [1.25, 65.4, 0.75]), None);
    }

    #[test]
    fn landing_checks_full_standing_box_and_border() {
        let aabb = landing_box(
            [[0.1, 1.0, 0.1], [0.7, 2.5, 0.7]],
            [0.4, 1.0, 0.4],
            [2.5, 10.0, 3.5],
        );
        assert_eq!(aabb, [2.2, 10.0, 3.2, 2.8, 11.8, 3.8]);
        assert!(inside_border(aabb, [2.0, 3.0, 3.0, 4.0]));
        assert!(!inside_border(aabb, [2.0, 3.0, 3.0, 3.6]));
    }

    #[test]
    fn configuration_defaults_bounds_and_invalid_values() {
        let defaults = Settings::parse(DEFAULT_CONFIG).unwrap();
        assert_eq!(defaults.range, 384);
        assert!(!defaults.same_color);
        assert_eq!(Settings::parse("range = 0").unwrap().range, 3);
        let matching = Settings::parse("range = 9999\nsame_color = true").unwrap();
        assert_eq!(matching.range, 4064);
        assert!(matching.same_color);
        assert!(Settings::parse("range = true").is_none());
    }

    #[test]
    fn recognized_floors_are_registered_colors_in_this_namespace() {
        for color in COLORS {
            assert!(is_elevator(&format!("elevator:{color}_elevator")));
        }
        assert!(!is_elevator("elevatorid:white_elevator"));
        assert!(!is_elevator("elevator:ultraviolet_elevator"));
    }
}
