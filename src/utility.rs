//! `utility.json`: every ability on the map, with its shape, place and time, and who it blinded.
//!
//! Places, paths and times are recorded in the replay. Sizes mostly aren't. An item lists in
//! `estimated` what isn't recorded: `published_size` for the game's published number, and `size`
//! or `path` for a guess.

use crate::model::{
    integer, list, pid, round, text, timestamp, Id, Parsed, Players, Point, MAX_TIME_MS,
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

use Kind::*;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// Something in flight. What it turns into is an item of its own.
    Projectile,
    /// A ball nobody sees through.
    Smoke,
    /// A line nobody sees through.
    Wall,
    /// Something solid: a block, or a mesh between two points.
    Barrier,
    /// Ground that hurts.
    Fire,
    /// Ground, or a ball, that does something else: slows, heals, pulls, reveals.
    Field,
    /// Blinds whoever looks at it.
    Flash,
    /// Over in a moment.
    Blast,
    /// Waits for somebody.
    Trap,
    /// Moves by itself or with a player steering.
    Summon,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Projectile => "projectile",
            Smoke => "smoke",
            Wall => "wall",
            Barrier => "barrier",
            Fire => "fire",
            Field => "field",
            Flash => "flash",
            Blast => "blast",
            Trap => "trap",
            Summon => "summon",
        }
    }
}

struct Class {
    name: &'static str,
    slot: &'static str,
    ability: &'static str,
    kind: Kind,
    /// In metres, from the game's published numbers. Zero where there is none.
    radius: f64,
}

const fn class(
    name: &'static str,
    slot: &'static str,
    ability: &'static str,
    kind: Kind,
    radius: f64,
) -> Class {
    Class {
        name,
        slot,
        ability,
        kind,
        radius,
    }
}

/// Class names are the game's own. The slots are the ones players see, which the folder an
/// ability lives in doesn't always match. Sources for the sizes are in `docs/math-review.md`.
/// Classes that aren't here (aiming previews, managers, pickups) are left out.
#[rustfmt::skip]
const CLASSES: &[Class] = &[
    // Astra
    class("GameObject_Rift_4_BlackHole", "C", "Gravity Well", Field, 0.0),
    class("GameObject_Rift_Q_FlashBurst", "Q", "Nova Pulse", Blast, 0.0),
    class("GameObject_Rift_E_SmokeZone", "E", "Nebula", Smoke, 4.75),
    class("GameObject_Rift_E_SmokeZone_Fake", "E", "Dissipate", Smoke, 4.75),
    // Breach
    class("GameObject_Breach_4_FusionBlast", "C", "Aftershock", Blast, 0.0),
    class("Projectile_Breach_Q_ThroughWalls_Flash", "Q", "Flashpoint", Flash, 0.0),
    class("GameObject_Breach_E_SweetSpotFissure", "E", "Fault Line", Blast, 0.0),
    class("GameObject_Breach_X_Shockwave", "X", "Rolling Thunder", Blast, 0.0),
    // Brimstone
    class("Projectile_Sarge_E_SpeedStim", "C", "Stim Beacon", Projectile, 0.0),
    class("GameObject_Sarge_E_SpeedStim", "C", "Stim Beacon", Field, 6.0),
    class("Projectile_Sarge_Q_Molotov_Production", "Q", "Incendiary", Projectile, 0.0),
    class("Patch_Sarge_Q_Molotov_Production", "Q", "Incendiary", Fire, 4.5),
    class("GameObject_Sarge_4_Smoke_ProductionNEW", "E", "Sky Smoke", Smoke, 4.15),
    class("GameObject_Sarge_X_OrbitalStrike_Production", "X", "Orbital Strike", Fire, 0.0),
    // Chamber
    class("Projectile_Deadeye_4_Trap_Dart", "C", "Trademark", Projectile, 0.0),
    class("GameObject_Deadeye_E_Trap", "C", "Trademark", Trap, 0.0),
    class("Patch_Deadeye_E_Slow_Large", "C", "Trademark", Field, 6.0),
    class("GameObject_Deadeye_E_Teleporter_Tether", "E", "Rendezvous", Trap, 0.0),
    // Clove
    class("Projectile_Smonk_DecayNade", "Q", "Meddle", Projectile, 0.0),
    class("GameObject_Smonk_Q_DecayExplosion", "Q", "Meddle", Blast, 4.0),
    class("GameObject_Smonk_NewSmoke", "E", "Ruse", Smoke, 4.0),
    class("GameObject_Smonk_NewSmoke_PDS", "E", "Ruse", Smoke, 4.0),
    // Cypher
    class("GameObject_Gumshoe_4_TripWire", "C", "Trapwire", Trap, 0.0),
    class("GameObject_Gumshoe_4_TripWire_SecondWire", "C", "Trapwire", Trap, 0.0),
    class("GameObject_Gumshoe_E_TripWire", "C", "Trapwire", Trap, 0.0),
    class("GameObject_Gumshoe_E_TripWire_SecondWire", "C", "Trapwire", Trap, 0.0),
    class("Projectile_Gumshoe_4_CageTrap", "Q", "Cyber Cage", Projectile, 0.0),
    class("Projectile_Gumshoe_Q_CageTrap", "Q", "Cyber Cage", Projectile, 0.0),
    class("GameObject_Gumshoe_Q_CageTrap", "Q", "Cyber Cage", Trap, 0.0),
    class("Zone_Gumshoe_Q_Cage", "Q", "Cyber Cage", Smoke, 3.72),
    class("Pawn_Gumshoe_E_PossessableCamera", "E", "Spycam", Summon, 0.0),
    class("Pawn_Gumshoe_Q_PossessableCamera", "E", "Spycam", Summon, 0.0),
    class("Projectile_Gumshoe_E_CameraTrackingDart", "E", "Spycam", Projectile, 0.0),
    class("Projectile_Gumshoe_Q_CameraTrackingDart", "E", "Spycam", Projectile, 0.0),
    // Deadlock
    class("Projectile_CableJam_InAir", "C", "Barrier Mesh", Projectile, 0.0),
    class("GameObject_CableJamRoot", "C", "Barrier Mesh", Trap, 0.0),
    class("GameObject_CableJam_CableDeployer_Precomputed", "C", "Barrier Mesh", Barrier, 0.0),
    class("GameObject_StealthingTrap_SoundSensor", "Q", "Sonic Sensor", Trap, 0.0),
    class("GameObject_SoundSensor_SweetSpotFissure", "Q", "Sonic Sensor", Blast, 4.0),
    class("Projectile_Cable_4_NetToss", "E", "GravNet", Projectile, 0.0),
    class("Projectile_NetToss", "E", "GravNet", Projectile, 0.0),
    class("Patch_Cable_4_NetToss", "E", "GravNet", Field, 6.5),
    class("Patch_NetToss", "E", "GravNet", Field, 6.5),
    class("GameObject_FishingHook_CageSphere", "X", "Annihilation", Trap, 0.0),
    // Fade
    class("Pawn_BountyHunter_4_WolfHound", "C", "Prowler", Summon, 0.0),
    class("Projectile_Q_BountyHunter_TetherGrenade_SphereExpansion", "Q", "Seize", Projectile, 0.0),
    class("GameObject_Q_BountyHunter_Tether_SphereExpansion", "Q", "Seize", Field, 6.58),
    class("Projectile_E_BountyHunter_Divebomb", "E", "Haunt", Projectile, 0.0),
    class("GameObject_BountyHunter_E_LoSReveal_Source_Reactivate", "E", "Haunt", Trap, 0.0),
    class("GameObject_BountyHunter_X_WaveForm", "X", "Nightfall", Blast, 0.0),
    // Gekko
    class("Projectile_Aggrobot_C_ExplodeyPatch", "C", "Mosh Pit", Projectile, 0.0),
    class("Patch_Aggrobot_C_ExplodeyPatch", "C", "Mosh Pit", Fire, 6.2),
    class("Pawn_Aggrobot_SeekerNade", "Q", "Wingman", Summon, 0.0),
    class("Projectile_E_Aggrobot_OrbSpawner", "E", "Dizzy", Flash, 0.0),
    class("Projectile_E_Aggrobot_DiscTurret_PowerWave", "E", "Dizzy", Projectile, 0.0),
    class("Pawn_Aggrobot_RollyPolly", "X", "Thrash", Summon, 0.0),
    // Harbor
    class("Projectile_Mage_4_SplashGrenade", "C", "Storm Surge", Projectile, 0.0),
    class("GameObject_Mage_4_SplashGrenade", "C", "Storm Surge", Blast, 0.0),
    class("Projectile_Mage_Q_Wall", "Q", "High Tide", Wall, 0.0),
    class("Projectile_Mage_E_WorldSmoke", "E", "Cove", Projectile, 0.0),
    class("GameObject_Mage_E_WorldSmoke", "E", "Cove", Smoke, 4.6),
    class("GameObject_Mage_X_TidalWave_Chunk", "X", "Reckoning", Blast, 0.0),
    // Hush
    class("GameObject_Paprika_4_PullBlast", "C", "Flow", Blast, 0.0),
    class("Projectile_Paprika_Q_RedirectFlash", "Q", "Flashbulb", Flash, 0.0),
    class("Projectile_Paprika_Q_RedirectFlash_Underhand", "Q", "Flashbulb", Flash, 0.0),
    class("Projectile_Paprika_E_RedirectPull", "E", "Displacement", Projectile, 0.0),
    class("Projectile_Paprika_E_RedirectPull_Underhand", "E", "Displacement", Projectile, 0.0),
    class("GameObject_Paprika_E_RedirectPullArea", "E", "Displacement", Field, 0.0),
    class("GameObject_Paprika_X_LevitateZone", "X", "Suspension", Field, 0.0),
    // Iso
    class("GameObject_Sequoia_4_MovingCover", "C", "Contingency", Summon, 0.0),
    class("GameObject_Sequoia_4_MovingCover_Slower", "C", "Contingency", Summon, 0.0),
    class("Projectile_Sequoia_Q_FragileMissile", "Q", "Undercut", Projectile, 0.0),
    class("GameObject_Sequoia_E_Orb", "E", "Double Tap", Trap, 0.0),
    // Jett
    class("Projectile_Wushu_4_Smoke", "C", "Cloudburst", Projectile, 0.0),
    class("GameObject_Wushu_4_SmokeZone", "C", "Cloudburst", Smoke, 3.35),
    // KAY/O
    class("Projectile_Grenadier_Q_SemtexBasic", "C", "FRAG/ment", Projectile, 0.0),
    class("Projectile_C_Grenadier_Flash", "Q", "FLASH/drive", Flash, 0.0),
    class("Projectile_C_Grenadier_Flash_Underhand", "Q", "FLASH/drive", Flash, 0.0),
    class("Projectile_Grenadier_E_SuppressionBlade", "E", "ZERO/point", Projectile, 0.0),
    // Killjoy
    class("Projectile_Killjoy_4_RemoteBees_MultiDetonate", "C", "Nanoswarm", Projectile, 0.0),
    class("GameObject_Killjoy_4_BeeSwarm_Damage", "C", "Nanoswarm", Fire, 4.5),
    class("Pawn_Killjoy_Q_StealthAlarmbot", "Q", "Alarmbot", Summon, 0.0),
    class("Pawn_Killjoy_E_Turret", "E", "Turret", Summon, 0.0),
    class("GameObject_Killjoy_X_Bomb", "X", "Lockdown", Trap, 32.5),
    // Miks
    class("Projectile_Thumper_Heal", "C", "M-pulse", Projectile, 0.0),
    class("Projectile_Thumper_Concuss", "C", "M-pulse", Projectile, 0.0),
    class("GameObject_Thumper_Heal", "C", "M-pulse", Field, 5.5),
    class("GameObject_Thumper_Concuss", "C", "M-pulse", Blast, 5.5),
    class("GameObject_Iris_E_Smoke", "E", "Waveform", Smoke, 4.72),
    class("GameObject_Iris_X_SonicWave", "X", "Bassquake", Blast, 0.0),
    // Neon
    class("GameObject_Sprinter_Q_ElectricSphere", "Q", "Relay Bolt", Blast, 0.0),
    class("Projectile_Sprinter_4_GroundStrike", "Q", "Relay Bolt", Projectile, 0.0),
    class("Projectile_Neon_C_Tunnel", "C", "Fast Lane", Projectile, 0.0),
    // Omen
    class("Projectile_Wraith_Q_NearsightMissile", "Q", "Paranoia", Projectile, 0.0),
    class("Projectile_Wraith_4_Smoke", "E", "Dark Cover", Projectile, 0.0),
    class("Zone_Wraith_4_Smoke", "E", "Dark Cover", Smoke, 4.1),
    // Phoenix
    class("GameObject_Phoenix_Q_FlameWallManager_Production", "C", "Blaze", Wall, 0.0),
    class("Projectile_Phoenix_4_Molotov_Production", "Q", "Hot Hands", Projectile, 0.0),
    class("Patch_Phoenix_MolotovFire", "Q", "Hot Hands", Fire, 4.5),
    class("Projectile_Phoenix_E_FlareCurve_Synced", "E", "Curveball", Flash, 0.0),
    class("Projectile_Phoenix_E_FlareCurve_Synced_Right", "E", "Curveball", Flash, 0.0),
    class("GameObject_Phoenix_X_ResTarget_Production", "X", "Run it Back", Trap, 0.0),
    // Raze
    class("Pawn_Clay_E_Boomba", "C", "Boom Bot", Summon, 0.0),
    class("Projectile_Clay_Q_Satchel_Arming", "Q", "Blast Pack", Projectile, 0.0),
    class("GameObject_Clay_Q_Explosion", "Q", "Blast Pack", Blast, 0.0),
    class("Projectile_Clay_4_ProjectilePrimary", "E", "Paint Shells", Projectile, 0.0),
    class("Projectile_Clay_4_Projectile_Primary", "E", "Paint Shells", Projectile, 0.0),
    class("Projectile_Clay_4_ProjectileSecondary", "E", "Paint Shells", Projectile, 0.0),
    class("Projectile_Clay_4_Projectile_Secondary", "E", "Paint Shells", Projectile, 0.0),
    class("Projectile_Clay_X_Rocket", "X", "Showstopper", Projectile, 0.0),
    // Reyna
    class("Projectile_Vampire_4_NearsightAoE", "C", "Leer", Projectile, 0.0),
    class("GameObject_Vampire_4_NearsightAOE_Source", "C", "Leer", Trap, 0.0),
    // Sage
    class("GameObject_Thorne_E_Wall_Segment_Fortifying", "C", "Barrier Orb", Barrier, 0.0),
    class("Projectile_Thorne_4_SlowFIeld_Production", "Q", "Slow Orb", Projectile, 0.0),
    class("Patch_Thorne_4_SlowField_Production", "Q", "Slow Orb", Field, 6.0),
    // Skye
    class("GameObject_Guide_4_Heal_AOE", "C", "Regrowth", Blast, 0.0),
    class("Pawn_Guide_Q_PossessableScout", "Q", "Trailblazer", Summon, 0.0),
    class("Projectile_Guide_E_HawkFlash", "E", "Guiding Light", Projectile, 0.0),
    class("GameObject_Guide_E_HawkFlash_FlashSource", "E", "Guiding Light", Flash, 0.0),
    class("Pawn_Guide_X_Pack", "X", "Seekers", Summon, 0.0),
    // Sova
    class("Pawn_Hunter_E_Drone", "C", "Owl Drone", Summon, 0.0),
    class("Projectile_Hunter_4_ExplosiveBolt", "Q", "Shock Bolt", Projectile, 0.0),
    class("Projectile_Hunter_4_ExplosiveBolt_PrototypeBalance", "Q", "Shock Bolt", Projectile, 0.0),
    class("GameObject_Hunter_4_ExplosiveBolt_Explosion", "Q", "Shock Bolt", Blast, 4.0),
    class("Projectile_Hunter_Q_RevealBolt", "E", "Recon Bolt", Projectile, 0.0),
    class("GameObject_Hunter_Q_SonarBolt", "E", "Recon Bolt", Trap, 0.0),
    // Tejo
    class("Pawn_Cashew_4_Spider_LockOn", "C", "Stealth Drone", Summon, 0.0),
    class("Projectile_Cashew_Q_ShellShockGrenade", "Q", "Special Delivery", Projectile, 0.0),
    class("Projectile_Cashew_Q_ShellShockGrenade_Bounce", "Q", "Special Delivery", Projectile, 0.0),
    class("GameObject_Cashew_Q_ShellShockGrenade", "Q", "Special Delivery", Blast, 0.0),
    class("GameObject_Cashew_E_Explosion", "E", "Guided Salvo", Blast, 0.0),
    class("GameObject_Cashew_X_Segment", "X", "Armageddon", Blast, 0.0),
    // Veto
    class("GameObject_Pine_4_UsableTeleport", "C", "Crosscut", Trap, 0.0),
    class("Projectile_Pine_Q_TrapGrenade", "Q", "Chokehold", Projectile, 0.0),
    class("Projectile_Pine_Q_TrapGrenadeUnderhand", "Q", "Chokehold", Projectile, 0.0),
    class("GameObject_Pine_Q_SeizeTrap", "Q", "Chokehold", Trap, 0.0),
    class("GameObject_Pine_Q_Tether_SphereExpansion", "Q", "Chokehold", Field, 0.0),
    class("Projectile_Pine_E_RadEaterSpawner", "E", "Interceptor", Projectile, 0.0),
    class("Pawn_Pine_E_RadEater", "E", "Interceptor", Summon, 0.0),
    // Viper
    class("Projectile_Pandemic_Q_AcidGrenade", "C", "Snake Bite", Projectile, 0.0),
    class("Patch_Pandemic_AcidMolotov_NewMolotov", "C", "Snake Bite", Fire, 4.5),
    class("Projectile_Pandemic_4_SmokeGrenade", "Q", "Poison Cloud", Projectile, 0.0),
    class("GameObject_Pandemic_4_SmokeZone", "Q", "Poison Cloud", Smoke, 4.5),
    class("Projectile_Pandemic_E_SmokeScreen_NoCollision", "E", "Toxic Screen", Projectile, 0.0),
    class("GameObject_Pandemic_E_SmokeScreenManager", "E", "Toxic Screen", Wall, 0.0),
    class("Patch_Pandemic_X_Circular", "X", "Viper's Pit", Field, 0.0),
    // Vyse
    class("Projectile_Nox_BarbedWire", "C", "Razorvine", Projectile, 0.0),
    class("Patch_Nox_BarbedWire", "C", "Razorvine", Field, 6.25),
    class("GameObject_Nox_WallTrap", "Q", "Shear", Trap, 0.0),
    class("GameObject_Nox_Wall", "Q", "Shear", Barrier, 0.0),
    class("GameObject_Nox_StealthingTrap_Flash_2", "E", "Arc Rose", Trap, 0.0),
    // Waylay
    class("Projectile_Terra_C_TimeSlowGrenade", "C", "Saturate", Projectile, 0.0),
    class("GameObject_Terra_C_TimeSlowGrenade_Explosion", "C", "Saturate", Blast, 0.0),
    class("GameObject_Terra_E_RewindTime_RewindTarget", "E", "Refract", Trap, 0.0),
    class("GameObject_Terra_X_DelayedBeam_Beam", "X", "Convergent Paths", Blast, 0.0),
    // Yoru
    class("Pawn_Stealth_4_Decoy_V2", "C", "FAKEOUT", Summon, 0.0),
    class("Projectile_Stealth_Q_BounceFlash", "Q", "BLINDSIDE", Flash, 0.0),
    class("Pawn_Stealth_E_TeleporterMoving_FakeTP", "E", "GATECRASH", Summon, 0.0),
    class("Pawn_Stealth_E_TeleporterStationary_FakeTP", "E", "GATECRASH", Summon, 0.0),
];

/// Skye's bird bursts this long after the game makes the flash. All 32 blinds in one match came
/// 299 to 323 ms after it.
const HAWK_BURST_MS: i64 = 305;
const HAWK: &str = "GameObject_Guide_E_HawkFlash_FlashSource";
const CURVEBALL: &str = "Projectile_Phoenix_E_FlareCurve_Synced";
/// Phoenix's flash is the one projectile whose flight isn't recorded: only where he threw it,
/// which way he faced, the side it curves to and when it burst. This many units forward and then
/// as many sideways is a guess.
const CURVE_UNITS: f64 = 600.0;
/// One of the four blocks of Sage's wall: width, thickness and height, from the published size.
const SAGE_BLOCK: [f64; 3] = [260.0, 60.0, 300.0];
/// Heights of lines, in units.
const HEIGHTS: &[(&str, f64)] = &[
    ("High Tide", 800.0),
    ("Toxic Screen", 400.0),
    ("Blaze", 400.0),
    ("Barrier Mesh", 200.0),
    ("Shear", 400.0),
];
/// Abilities whose size here is a guess, because the game's makers don't publish it.
const GUESSED_SIZES: &[&str] = &["Slow Orb", "Blaze", "Barrier Mesh", "Shear"];
/// The game keeps the actor of a blast around for its smoke and sparks.
const BLAST_MS: i64 = 1500;

/// Harbor's wall is drawn by the flight that laid it, and stands for as long as this does.
const HIGH_TIDE: &str = "Projectile_Mage_Q_Wall";
const HIGH_TIDE_WALL: &str = "GameObject_Mage_Q_WallManager";
/// How far above the floor a player's hand lets go, about eye height.
const HAND: f64 = 176.0;

/// Uploads are untrusted, so nothing here may grow without a limit.
const MAX_ITEMS: usize = 20_000;
const MAX_POINTS: usize = 2_000;
const MAX_CORNERS: usize = 64;
const MAX_COORDINATE: f64 = 1e6;

fn coordinate(value: &Value) -> Option<f64> {
    value.as_f64().filter(|v| v.abs() <= MAX_COORDINATE)
}

fn place(value: &Value) -> Option<Point> {
    Point::from_json(value).filter(|p| [p.x, p.y, p.z].iter().all(|v| v.abs() <= MAX_COORDINATE))
}

fn time(value: &Value) -> Option<i64> {
    integer(value).filter(|t| (0..=MAX_TIME_MS).contains(t))
}

/// Rows of a time and `N` numbers, in order of time.
fn rows<const N: usize>(value: &Value) -> Vec<(i64, [f64; N])> {
    let row = |row: &Value| {
        let mut out = [0.0; N];
        for (i, v) in out.iter_mut().enumerate() {
            *v = coordinate(&row[i + 1])?;
        }
        Some((time(&row[0])?, out))
    };
    let mut rows: Vec<_> = list(value)
        .iter()
        .take(MAX_POINTS)
        .filter_map(row)
        .collect();
    rows.sort_by_key(|(t, _)| *t);
    rows
}

struct Blinded {
    victim: Id,
    start: i64,
    end: i64,
    cause: Option<i64>,
}

fn affected(parsed: &Parsed, players: &Players, kind: &'static str) -> Vec<Blinded> {
    parsed
        .events(kind)
        .filter_map(|e| {
            let victim = *players
                .owners
                .get(&integer(&e["victim_character_net_guid"])?)?;
            let start = timestamp(e);
            let length = e["seconds"].as_f64().filter(|s| (0.0..60.0).contains(s))?;
            let full = start + (length * 1000.0).round() as i64;
            Some(Blinded {
                victim,
                start,
                end: time(&e["end_ms"]).map_or(full, |end| end.clamp(start, full)),
                cause: integer(&e["cause_actor_net_guid"]),
            })
        })
        .take(MAX_ITEMS)
        .collect()
}

pub fn build(parsed: &Parsed, players: &Players, duration: i64) -> Value {
    let classes: BTreeMap<_, _> = CLASSES.iter().map(|c| (c.name, c)).collect();
    let casters = Casters::new(parsed, players);
    let blinds = affected(parsed, players, "valorant_blind");
    let mut events: Vec<_> = parsed.events("valorant_utility").take(MAX_ITEMS).collect();
    events.sort_by_key(|e| timestamp(e));

    let tides: Vec<_> = events
        .iter()
        .filter(|e| e["class"] == HIGH_TIDE_WALL)
        .map(|e| {
            let caster = integer(&e["caster_character_net_guid"]);
            (caster, timestamp(e), time(&e["end_ms"]).unwrap_or(duration))
        })
        .collect();
    let mut items = Vec::new();
    // Actor ids are reused, so each stands for the latest item that had it.
    let mut item_of = BTreeMap::<i64, Vec<(i64, String)>>::new();
    for e in events {
        let Some(class) = text(&e["class"]).and_then(|name| classes.get(name)) else {
            continue;
        };
        let Some(player) = casters.of(e) else {
            continue;
        };
        let actor = integer(&e["actor_net_guid"]);
        let opened = timestamp(e);
        let mut closed = time(&e["end_ms"]).unwrap_or(duration).max(opened);
        if class.name == HIGH_TIDE {
            let caster = integer(&e["caster_character_net_guid"]);
            let mut wall = tides.iter();
            let wall = wall.find(|(c, t, _)| *c == caster && (opened - 500..=closed).contains(t));
            closed = wall.map_or(closed, |(_, _, end)| closed.max(*end));
        }
        let first_blind = blinds
            .iter()
            .filter(|b| b.cause.is_some() && b.cause == actor)
            .map(|b| b.start)
            .filter(|t| (opened..=closed).contains(t))
            .min();
        let Some(mut item) = item(class, e, opened, closed, first_blind) else {
            continue;
        };
        let id = format!("u{:04}", items.len() + 1);
        item["id"] = json!(id);
        item["player_id"] = json!(pid(player));
        if let Some(actor) = actor {
            item_of.entry(actor).or_default().push((opened, id));
        }
        items.push(item);
    }

    let made_by = |actor: Option<i64>, t: i64| {
        let made = item_of.get(&actor?)?.iter().rev();
        made.into_iter()
            .find(|(start, _)| *start <= t)
            .map(|(_, id)| id)
    };
    let effect = |b: &Blinded| {
        json!({"player_id": pid(b.victim), "start_ms": b.start, "end_ms": b.end,
               "utility_id": made_by(b.cause, b.start)})
    };
    let hurt = |e: &Value| {
        let victim = players
            .owners
            .get(&integer(&e["victim_character_net_guid"])?)?;
        let t = timestamp(e);
        let id = made_by(integer(&e["cause_actor_net_guid"]), t)?;
        let taken = ["damage_taken", "damage"]
            .iter()
            .find_map(|key| e[*key].as_f64())?;
        Some(
            json!({"player_id": pid(*victim), "t_ms": t, "damage": round(taken, 1), "utility_id": id}),
        )
    };
    let stuns = affected(parsed, players, "valorant_concuss");
    json!({
        "schema": "vra.utility", "version": 1, "items": items,
        "blinds": blinds.iter().map(effect).collect::<Vec<_>>(),
        "concusses": stuns.iter().map(effect).collect::<Vec<_>>(),
        "damages": parsed.events("valorant_damage").filter_map(hurt).collect::<Vec<_>>(),
    })
}

/// Who each ability belongs to.
struct Casters<'a> {
    players: &'a Players,
    /// The only player on each agent, by codename.
    alone: BTreeMap<String, Id>,
}

impl<'a> Casters<'a> {
    fn new(parsed: &Parsed, players: &'a Players) -> Self {
        let mut by_agent = BTreeMap::<String, BTreeSet<Id>>::new();
        for e in parsed.events("valorant_utility") {
            let known = Self::recorded(players, e);
            if let Some((agent, id)) = text(&e["agent_code"]).zip(known) {
                by_agent.entry(agent.to_owned()).or_default().insert(id);
            }
        }
        let alone = by_agent.into_iter().filter(|(_, ids)| ids.len() == 1);
        Self {
            players,
            alone: alone
                .filter_map(|(a, ids)| Some((a, ids.into_iter().next()?)))
                .collect(),
        }
    }

    fn recorded(players: &Players, e: &Value) -> Option<Id> {
        let character = integer(&e["caster_character_net_guid"])?;
        players.owners.get(&character).copied()
    }

    /// Clove smokes after dying through a character that isn't in the player list, so what no
    /// listed character made belongs to the only player on that agent.
    fn of(&self, e: &Value) -> Option<Id> {
        Self::recorded(self.players, e).or_else(|| self.alone.get(text(&e["agent_code"])?).copied())
    }
}

fn item(
    class: &Class,
    e: &Value,
    opened: i64,
    closed: i64,
    first_blind: Option<i64>,
) -> Option<Value> {
    let spawn = place(&e["spawn"])?;
    let yaw = coordinate(&e["yaw"]);
    let path = rows::<4>(&e["path"]);
    let stopped = time(&e["stopped_ms"]).filter(|t| (opened..=closed).contains(t));
    let at_end = path
        .last()
        .map_or([spawn.x, spawn.y, spawn.z], |(_, p)| [p[0], p[1], p[2]]);
    let mut estimated = Vec::new();
    let size = if GUESSED_SIZES.contains(&class.ability) {
        "size"
    } else {
        "published_size"
    };
    let mut out = json!({
        "slot": class.slot, "ability": class.ability, "kind": class.kind.name(),
        "start_ms": opened, "end_ms": closed,
    });
    let point = |[x, y, z]: [f64; 3]| json!({"x": round(x, 1), "y": round(y, 1), "z": round(z, 1)});
    let mut at = [spawn.x, spawn.y, spawn.z];
    match class.kind {
        // The marker for a smoke starts high up and drops, so only where it ends up counts.
        Smoke | Field | Fire | Blast => at = at_end,
        Projectile | Summon => {
            let path = moves(&path, opened, stopped.unwrap_or(closed));
            if list(&path).is_empty() {
                estimated.push("path");
            } else {
                out["path"] = path;
            }
        }
        Flash if class.name.starts_with(CURVEBALL) => {
            let burst = stopped.or(first_blind).unwrap_or(closed);
            let side = if class.name.ends_with("_Right") {
                1.0
            } else {
                -1.0
            };
            let (path, end) = curveball(at, yaw?, side, opened, burst);
            out["path"] = path;
            out["pop_ms"] = json!(burst);
            at = end;
            estimated.push("path");
        }
        Flash if class.name == HAWK => {
            out["pop_ms"] = json!(first_blind.unwrap_or(opened + HAWK_BURST_MS).min(closed));
        }
        Flash => {
            let burst = first_blind.or(stopped).unwrap_or(closed);
            out["path"] = moves(&path, opened, burst);
            out["pop_ms"] = json!(burst);
            let before = path.iter().rev().find(|(t, _)| *t <= burst);
            at = before.map_or(at, |(_, p)| [p[0], p[1], p[2]]);
        }
        Wall | Barrier | Trap => (),
    }
    match class.kind {
        Projectile => out["end_ms"] = json!(stopped.unwrap_or(closed)),
        Blast => out["end_ms"] = json!(closed.min(opened + BLAST_MS)),
        Flash => (),
        _ => {
            // A decoy that flashes whoever breaks it.
            if let Some(burst) = first_blind {
                out["pop_ms"] = json!(burst);
            }
        }
    }
    if matches!(class.kind, Wall | Barrier) {
        let mut line = rows::<3>(&e["points"]);
        if line.is_empty() && class.kind == Wall {
            // The flight climbs, but the wall it leaves stands on the floor.
            let floor = spawn.z - HAND;
            line = path
                .iter()
                .map(|(t, p)| (*t, [p[0], p[1], floor]))
                .collect();
        }
        let broken = time(&e["broken_ms"]).filter(|t| (opened..=closed).contains(t));
        out["end_ms"] = json!(broken.unwrap_or(closed));
        if line.len() > 1 {
            let line = line.iter().map(|(t, [x, y, z])| {
                json!([(*t).max(opened), round(*x, 1), round(*y, 1), round(*z, 1)])
            });
            out["line"] = line.collect();
            let height = HEIGHTS.iter().find(|(name, _)| *name == class.ability);
            out["height"] = json!(height.map(|(_, height)| height));
        } else if class.ability == "Barrier Orb" {
            out["size"] = json!(SAGE_BLOCK);
        } else {
            return None;
        }
        estimated.push(size);
        let switches = switches(&e["switches"]);
        if !switches.is_empty() {
            out["switches"] = json!(switches);
        }
    }
    let cells = cells(&e["cells"]);
    if !cells.is_empty() {
        out["cells"] = json!(cells);
    } else if class.radius > 0.0 {
        out["radius"] = json!(class.radius * 100.0);
        estimated.push(size);
    }
    out["at"] = point(at);
    if let Some(yaw) = yaw {
        out["yaw"] = json!(round(yaw.rem_euclid(360.0), 1));
    }
    if !estimated.is_empty() {
        out["estimated"] = json!(estimated);
    }
    Some(out)
}

fn moves(path: &[(i64, [f64; 4])], from: i64, until: i64) -> Value {
    path.iter()
        .filter(|(t, _)| (from..=until).contains(t))
        .map(|(t, [x, y, z, yaw])| {
            json!([
                t,
                round(*x, 1),
                round(*y, 1),
                round(*z, 1),
                round(yaw.rem_euclid(360.0), 1)
            ])
        })
        .collect()
}

/// A quarter turn from where Phoenix threw it.
fn curveball(from: [f64; 3], yaw: f64, side: f64, start: i64, burst: i64) -> (Value, [f64; 3]) {
    const STEPS: i64 = 8;
    let (sin, cos) = yaw.to_radians().sin_cos();
    let spot = |share: f64| {
        let turn = share * std::f64::consts::FRAC_PI_2;
        let (ahead, aside) = (
            turn.sin() * CURVE_UNITS,
            (1.0 - turn.cos()) * CURVE_UNITS * side,
        );
        let [x, y, z] = from;
        [
            x + cos * ahead - sin * aside,
            y + sin * ahead + cos * aside,
            z,
        ]
    };
    let path = (0..=STEPS)
        .map(|i| {
            let share = i as f64 / STEPS as f64;
            let [x, y, z] = spot(share);
            let t = start + (burst - start) * i / STEPS;
            let facing = (yaw + side * 90.0 * share).rem_euclid(360.0);
            json!([t, round(x, 1), round(y, 1), round(z, 1), round(facing, 1)])
        })
        .collect();
    (path, spot(1.0))
}

/// When something with a switch, like Viper's wall, went on and off.
fn switches(value: &Value) -> Vec<(i64, bool)> {
    let mut out: Vec<(i64, bool)> = list(value)
        .iter()
        .take(MAX_POINTS)
        .filter_map(|row| Some((time(&row[0])?, row[1].as_bool()?)))
        .collect();
    out.sort_by_key(|(t, _)| *t);
    out.dedup_by_key(|(_, on)| *on);
    out
}

fn cells(value: &Value) -> Vec<Value> {
    let cell = |cell: &Value| {
        let corner = |c: &Value| Some([coordinate(&c[0])?, coordinate(&c[1])?]);
        let hull: Vec<_> = list(&cell["hull"])
            .iter()
            .take(MAX_CORNERS)
            .filter_map(corner)
            .collect();
        let (t, z) = (time(&cell["time_ms"])?, coordinate(&cell["z"])?);
        (hull.len() > 2).then(|| json!({"t_ms": t, "z": z, "hull": hull}))
    };
    list(value)
        .iter()
        .take(MAX_POINTS)
        .filter_map(cell)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(events: Vec<Value>) -> Value {
        let mut lines = vec![
            json!({"type": "valorant_player_character", "time_ms": 0, "character_net_guid": 10, "player_state_net_guid": 1}),
            json!({"type": "valorant_player_character", "time_ms": 0, "character_net_guid": 20, "player_state_net_guid": 2}),
        ];
        lines.extend(events);
        let ndjson: String = lines.iter().map(|line| format!("{line}\n")).collect();
        let manifest = json!({"parse_status": "completed"}).to_string();
        let parsed = Parsed::read(manifest.as_bytes(), &b""[..], ndjson.as_bytes()).unwrap();
        let players = Players::resolve(&parsed, BTreeSet::new(), std::iter::empty());
        build(&parsed, &players, 100_000)
    }

    fn made(class: &str, more: Value) -> Value {
        let mut row = json!({"type": "valorant_utility", "time_ms": 1000, "end_ms": 9000, "actor_net_guid": 77,
            "class": class, "agent_code": "Guide", "caster_character_net_guid": 10,
            "spawn": {"x": 100.0, "y": 0.0, "z": 900.0}, "yaw": 0.0});
        row.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        row
    }

    #[test]
    fn a_smoke_sits_where_its_marker_lands() {
        let smoke = made(
            "Zone_Wraith_4_Smoke",
            json!({"path": [[1000, 100.0, 0.0, 900.0, 0.0], [3000, 100.0, 0.0, 50.0, 0.0]]}),
        );
        let doc = run(vec![smoke]);
        let item = &doc["items"][0];
        assert_eq!(item["player_id"], "p-1");
        assert_eq!(
            (&item["slot"], &item["kind"]),
            (&json!("E"), &json!("smoke"))
        );
        assert_eq!(item["at"]["z"], 50.0);
        assert_eq!(item["estimated"], json!(["published_size"]));
    }

    #[test]
    fn a_flash_bursts_where_it_was_and_names_who_it_blinded() {
        let flash = made(
            "Projectile_Stealth_Q_BounceFlash",
            json!({"stopped_ms": 1700, "path": [[1000, 0.0, 0.0, 0.0, 0.0], [1700, 700.0, 0.0, 0.0, 0.0], [1800, 900.0, 0.0, 0.0, 0.0]]}),
        );
        let blind = json!({"type": "valorant_blind", "time_ms": 1700, "end_ms": null, "seconds": 1.5,
            "victim_character_net_guid": 20, "cause_actor_net_guid": 77});
        let doc = run(vec![flash, blind]);
        let item = &doc["items"][0];
        assert_eq!(item["pop_ms"], 1700);
        assert_eq!(item["at"]["x"], 700.0);
        assert_eq!(
            doc["blinds"],
            json!([{"player_id": "p-2", "start_ms": 1700, "end_ms": 3200, "utility_id": item["id"]}])
        );
    }

    #[test]
    fn a_curveball_is_marked_as_a_guess() {
        let doc = run(vec![made(
            "Projectile_Phoenix_E_FlareCurve_Synced_Right",
            json!({"stopped_ms": 1600}),
        )]);
        let item = &doc["items"][0];
        assert_eq!(item["estimated"], json!(["path"]));
        assert_eq!(item["at"], json!({"x": 700.0, "y": 600.0, "z": 900.0}));
    }

    #[test]
    fn what_no_listed_character_made_goes_to_the_only_player_on_that_agent() {
        let smoke = |character: i64| {
            made(
                "GameObject_Smonk_NewSmoke_PDS",
                json!({"caster_character_net_guid": character}),
            )
        };
        assert_eq!(run(vec![smoke(999)])["items"], json!([]));
        let doc = run(vec![smoke(10), smoke(999)]);
        assert_eq!(doc["items"][1]["player_id"], "p-1");
    }

    #[test]
    fn junk_is_dropped() {
        let far = json!({"spawn": {"x": 1e300, "y": 0, "z": 0}});
        let hull = json!({"cells": [{"time_ms": -4, "z": 0, "hull": [[0, 0], [1, 0], [0, 1]]}]});
        let doc = run(vec![
            made("Zone_Wraith_4_Smoke", far),
            made("GameObject_NotAThing", json!({})),
            made("Patch_Phoenix_MolotovFire", hull),
        ]);
        assert_eq!(doc["items"].as_array().unwrap().len(), 1);
        assert!(doc["items"][0]["cells"].is_null());
    }
}
