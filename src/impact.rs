//! What each ability achieved: added to every cast in `insights.json` as `impact`.
//!
//! Who was blinded, dazed, healed and so on is the game's own count. Whether a smoke hid someone,
//! whether an enemy turned back, and whether the same use would have met anyone in other rounds
//! are worked out from movement and the map's mesh. The rules are in `docs/utility-impact.md`.

use crate::{
    ground::{raised, units, BODY, HEAD},
    habits::alive_before,
    insights::{Inputs, FELT_MS},
    model::{list, nearest, number, pid, round, text, Id, Point},
    story::{parse_pid, team, Kind, Story},
    watch::{Eye, Watch},
};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

/// A kill this soon after the effect wore off was set up by it.
const AFTER_MS: i64 = 1000;
/// How long effects last whose length isn't recorded, such as a slow.
const UNTIMED_MS: i64 = 3000;
/// How often movement is read. A multiple of the 125 ms every upload keeps.
const STEP_MS: i64 = 250;
/// Coming at something: this close on foot, having got this much closer in the last second.
const NEAR: f64 = 1000.0;
const CLOSING: f64 = 200.0;
/// Held up: got no more than this much closer for this long after that.
const CREEP: f64 = 150.0;
const HELD_MS: i64 = 2000;
/// Traps are met this far away. Of 10 sensors that went off, 9 had an enemy this close.
const TRAP_REACH: f64 = 700.0;
/// What a trap turns into is made this close to it.
const SAME_SPOT: f64 = 100.0;
/// A flash further away than this isn't one to be blinded by.
const FLASH_REACH: f64 = 4000.0;
/// In other rounds, being this much earlier or later still counts as the same moment.
const SLACK_MS: i64 = 5000;
/// Floors further apart in height than this are different floors.
const FLOOR: f64 = 250.0;
/// Standing this close to a wall is standing at it.
const LINE_REACH: f64 = 120.0;

/// The game's counts of what a cast did to people, and what they are called here.
const ON_ENEMIES: &[(&str, &str)] = &[
    ("EnemiesBlinded", "blinded"),
    ("EnemiesNearsighted", "nearsighted"),
    ("EnemiesDazed", "dazed"),
    ("EnemiesSlowed", "slowed"),
    ("EnemiesSuppressed", "suppressed"),
    ("EnemiesSeized", "seized"),
    ("EnemiesVulnerabled", "vulnerable"),
    ("EnemiesDisplaced", "displaced"),
];

/// What an ability is for decides what it can be judged on.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Job {
    /// Blinds whoever looks at it.
    Flash,
    /// Waits for somebody.
    Trap,
    /// Cuts a line of sight.
    Cover,
    /// Keeps people out.
    Ground,
}

/// Recorded as something that waits, but not to go off when an enemy comes.
const NOT_TRAPS: &[&str] = &[
    "Barrier Mesh",
    "Rendezvous",
    "Double Tap",
    "Run it Back",
    "Leer",
    "Refract",
    "Crosscut",
    "Annihilation",
    "Haunt",
    "Recon Bolt",
];
/// Abilities the game counts an effect of whenever they reach an enemy.
const COUNTED: &[&str] = &[
    "Leer",
    "Undercut",
    "Seekers",
    "Paranoia",
    "Fault Line",
    "Rolling Thunder",
    "Relay Bolt",
    "Bassquake",
    "ZERO/point",
    "Annihilation",
    "Prowler",
];
/// Summons a player looks through.
const SCOUTS: &[&str] = &["Trailblazer", "Owl Drone", "Stealth Drone"];
/// Fields that help the team, so nobody has to be kept out.
const HELP: &[&str] = &["M-pulse", "Stim Beacon"];

enum Shape {
    Ball(Point, f64),
    /// Corners, and the height above them.
    Line(Vec<Point>, f64),
    /// Outlines on the floor, and its height under each.
    Patch(Vec<(Vec<[f64; 2]>, f64)>),
}

struct Item {
    id: String,
    job: Option<Job>,
    /// Whether the game would have counted it reaching an enemy.
    counted: bool,
    /// Whether nobody sees through it.
    opaque: bool,
    at: Point,
    shape: Option<Shape>,
    start: i64,
    end: i64,
    /// When a flash went off.
    pop: i64,
    /// Whether a player looks through it, and where it was and faced.
    scouts: bool,
    path: Vec<(i64, Eye)>,
    /// Whether this is what a trap turned into.
    went_off: bool,
}

/// The next time movement is read. On this grid an upload with its movement thinned out gives the
/// same rows as the whole replay.
fn grid(t: i64) -> i64 {
    (t + STEP_MS - 1).div_euclid(STEP_MS) * STEP_MS
}

fn time(v: &Value) -> i64 {
    v.as_i64().unwrap_or_default()
}

fn flat(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

fn between(a: Point, b: Point, share: f64) -> Point {
    Point {
        x: a.x + share * (b.x - a.x),
        y: a.y + share * (b.y - a.y),
        z: a.z + share * (b.z - a.z),
    }
}

/// How far along a line its closest point to `p` is, 0 to 1. Height doesn't count when `level`.
fn closest(a: Point, b: Point, p: Point, level: bool) -> f64 {
    let up = if level { 0.0 } else { 1.0 };
    let (line, to) = (b.minus(a), p.minus(a));
    let length = line.x * line.x + line.y * line.y + up * line.z * line.z;
    let along = line.x * to.x + line.y * to.y + up * line.z * to.z;
    if length > 0.0 {
        (along / length).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

impl Shape {
    /// Whether it stands between two points.
    fn cuts(&self, from: Point, to: Point) -> bool {
        match self {
            // Nobody has trouble seeing over it.
            Shape::Patch(_) => false,
            Shape::Ball(at, radius) => {
                units(between(from, to, closest(from, to, *at, false)), *at) < *radius
            }
            Shape::Line(corners, height) => corners.windows(2).any(|pair| {
                let (a, b) = (pair[0], pair[1]);
                let (sight, wall) = (to.minus(from), b.minus(a));
                let cross = sight.x * wall.y - sight.y * wall.x;
                if cross.abs() < 1e-6 {
                    return false;
                }
                let gap = a.minus(from);
                let along = (gap.x * wall.y - gap.y * wall.x) / cross;
                let across = (gap.x * sight.y - gap.y * sight.x) / cross;
                if !(0.0..=1.0).contains(&along) || !(0.0..=1.0).contains(&across) {
                    return false;
                }
                let (z, base) = (between(from, to, along).z, between(a, b, across).z);
                (base - FLOOR..=base + height).contains(&z)
            }),
        }
    }

    /// Whether a place on the floor is in it.
    fn covers(&self, floor: Point) -> bool {
        match self {
            Shape::Patch(cells) => cells
                .iter()
                .any(|(hull, z)| in_hull(hull, floor) && (z - floor.z).abs() <= FLOOR),
            Shape::Ball(at, radius) => {
                flat(*at, floor) <= *radius && (at.z - floor.z).abs() <= FLOOR
            }
            Shape::Line(corners, _) => corners.windows(2).any(|pair| {
                let near = between(pair[0], pair[1], closest(pair[0], pair[1], floor, true));
                flat(near, floor) <= LINE_REACH && (near.z - floor.z).abs() <= FLOOR
            }),
        }
    }
}

fn items(utility: &Value) -> Vec<(Id, String, Item)> {
    let read = |v: &Value| {
        let at = Point::from_json(&v["at"])?;
        let ability = text(&v["ability"])?;
        let kind = text(&v["kind"])?;
        let job = match kind {
            "flash" => Some(Job::Flash),
            "trap" if !NOT_TRAPS.contains(&ability) => Some(Job::Trap),
            "smoke" | "wall" => Some(Job::Cover),
            "barrier" | "fire" => Some(Job::Ground),
            "field" if !HELP.contains(&ability) => Some(Job::Ground),
            _ => None,
        };
        // A mesh, and a field on the ground, can be seen through.
        let opaque = matches!(kind, "smoke" | "wall") || ability == "Barrier Orb";
        let cells: Vec<_> = list(&v["cells"]).iter().map(cell).collect();
        let line: Vec<_> = list(&v["line"])
            .iter()
            .map(|p| Point {
                x: number(&p[1]),
                y: number(&p[2]),
                z: number(&p[3]),
            })
            .collect();
        let height = v["height"].as_f64().unwrap_or(300.0);
        let shape = if line.len() > 1 {
            Some(Shape::Line(line, height))
        } else if let Some(radius) = v["radius"].as_f64() {
            Some(Shape::Ball(at, radius))
        } else if !cells.is_empty() {
            Some(Shape::Patch(cells))
        } else if let Some(width) = v["size"][0].as_f64() {
            // One block of Sage's wall, seen from the top.
            let (sin, cos) = (number(&v["yaw"]) + 90.0).to_radians().sin_cos();
            let end = |side: f64| Point {
                x: at.x + side * cos * width / 2.0,
                y: at.y + side * sin * width / 2.0,
                z: at.z,
            };
            Some(Shape::Line(
                vec![end(-1.0), end(1.0)],
                number(&v["size"][2]),
            ))
        } else {
            None
        };
        let (start, end) = (time(&v["start_ms"]), time(&v["end_ms"]));
        let item = Item {
            id: text(&v["id"])?.to_owned(),
            job,
            counted: COUNTED.contains(&ability),
            opaque,
            at,
            shape,
            start,
            end,
            scouts: SCOUTS.contains(&ability),
            path: list(&v["path"]).iter().map(step).collect(),
            went_off: false,
            pop: v["pop_ms"].as_i64().unwrap_or(start),
        };
        Some((
            parse_pid(text(&v["player_id"])?)?,
            text(&v["slot"])?.to_owned(),
            item,
        ))
    };
    list(&utility["items"]).iter().filter_map(read).collect()
}

fn step(v: &Value) -> (i64, Eye) {
    let at = Point {
        x: number(&v[1]),
        y: number(&v[2]),
        z: number(&v[3]),
    };
    let eye = Eye {
        at,
        yaw: number(&v[4]),
        pitch: 0.0,
    };
    (time(&v[0]), eye)
}

fn cell(v: &Value) -> (Vec<[f64; 2]>, f64) {
    let corner = |p: &Value| [number(&p[0]), number(&p[1])];
    (
        list(&v["hull"]).iter().map(corner).collect(),
        number(&v["z"]),
    )
}

/// Whether a point is inside an outline, seen from above.
fn in_hull(hull: &[[f64; 2]], p: Point) -> bool {
    let mut inside = false;
    for (i, a) in hull.iter().enumerate() {
        let b = hull[(i + 1) % hull.len()];
        if (a[1] > p.y) != (b[1] > p.y) && p.x < (b[0] - a[0]) * (p.y - a[1]) / (b[1] - a[1]) + a[0]
        {
            inside = !inside;
        }
    }
    inside
}

/// One thing a cast did.
struct Did {
    kind: &'static str,
    players: BTreeSet<Id>,
    /// How long, or how much, for the kinds that have one.
    value: Option<f64>,
    /// Worked out from movement, and not counted by the game.
    inferred: bool,
}

struct Judge<'a> {
    input: &'a Inputs<'a>,
    watch: Option<&'a Watch<'a>>,
    stories: &'a [Story],
    /// Site of each round's plant.
    sites: BTreeMap<i64, String>,
}

/// Add `impact` to every cast that can be judged.
pub fn add(
    input: &Inputs,
    watch: Option<&Watch>,
    stories: &[Story],
    utility: &Value,
    insights: &mut Value,
) {
    let sites = list(&insights["spikes"])
        .iter()
        .filter_map(|s| Some((s["round"].as_i64()?, text(&s["site"])?.to_owned())))
        .collect();
    let judge = Judge {
        input,
        watch,
        stories,
        sites,
    };
    let mut casts: Vec<Value> = list(&insights["casts"]).to_vec();
    let mut owned: Vec<Vec<Item>> = casts.iter().map(|_| Vec::new()).collect();
    let all = items(utility);
    let traps: Vec<_> = all
        .iter()
        .filter(|(_, _, i)| i.job == Some(Job::Trap))
        .map(|(by, slot, i)| (*by, slot.clone(), i.at, i.start, i.end))
        .collect();
    for (player, slot, mut item) in all {
        let id = pid(player);
        // What a trap turns into when it goes off belongs to the trap, not to the latest cast.
        let trap = traps.iter().find(|(by, of, at, start, end)| {
            (*by, of) == (player, &slot)
                && item.job != Some(Job::Trap)
                && units(*at, item.at) <= SAME_SPOT
                && (*start..=end + 1000).contains(&item.start)
        });
        let since = trap.map_or(item.start, |t| t.3);
        item.went_off = trap.is_some();
        // Casts are in order of time. The clocks of the two differ by a moment.
        let cast = casts.iter().rposition(|c| {
            c["player_id"] == id.as_str()
                && c["slot"] == slot.as_str()
                && time(&c["t_ms"]) <= since + 1000
        });
        if let Some(i) = cast {
            owned[i].push(item);
        }
    }
    for (cast, items) in casts.iter_mut().zip(&owned) {
        if let Some(impact) = judge.cast(cast, items, utility) {
            cast["impact"] = impact;
        }
    }
    // The game counts what some abilities do and says nothing when it was nothing, such as a heal
    // that healed nobody. Without this only the ones that worked would show.
    let whose = |cast: &Value| (cast["player_id"].to_string(), cast["slot"].to_string());
    let placed: BTreeSet<_> = casts
        .iter()
        .zip(&owned)
        .filter(|(_, items)| items.iter().any(|i| i.job.is_some()))
        .map(|(cast, _)| whose(cast))
        .collect();
    let counted: BTreeSet<_> = casts
        .iter()
        .filter(|cast| !cast["impact"].is_null() && !placed.contains(&whose(cast)))
        .map(whose)
        .collect();
    for cast in &mut casts {
        if cast["impact"].is_null() && counted.contains(&whose(cast)) {
            cast["impact"] = json!({"verdict": "none", "did": [], "elsewhere": null});
        }
    }
    insights["casts"] = json!(casts);
}

impl Judge<'_> {
    fn cast(&self, cast: &Value, items: &[Item], utility: &Value) -> Option<Value> {
        let caster = parse_pid(text(&cast["player_id"])?)?;
        let number_ = cast["round"].as_i64()?;
        let story = self.stories.iter().find(|s| s.number == number_)?;
        let mine = team(self.input, caster);
        let mut did = self.counted(cast, items, utility, story, mine);
        let jobs: Vec<_> = items.iter().filter(|i| i.job.is_some()).collect();
        if let Some(watch) = &self.watch {
            did.extend(self.worked_out(watch, story, mine, &jobs));
            let players = self.spotted(watch, story, mine, items);
            if !players.is_empty() {
                did.push(Did {
                    kind: "spotted",
                    players,
                    value: None,
                    inferred: true,
                });
            }
        }
        if did.is_empty() && jobs.is_empty() && !items.iter().any(|i| i.counted || i.scouts) {
            return None;
        }
        if items.iter().any(|i| i.went_off) && did.is_empty() {
            did.push(Did {
                kind: "set_off",
                players: BTreeSet::new(),
                value: None,
                inferred: false,
            });
        }
        // Without a mesh there's no telling what a smoke or a fire was in the way of.
        let blind = self.watch.is_none()
            && jobs
                .iter()
                .any(|i| matches!(i.job, Some(Job::Cover | Job::Ground)));
        if blind && did.is_empty() {
            return None;
        }
        let has = |kinds: &[&str]| did.iter().any(|d| kinds.contains(&d.kind));
        let hurt = has(&["blinded_allies", "ally_died"]);
        let helped = did
            .iter()
            .any(|d| !matches!(d.kind, "blinded_allies" | "ally_died"));
        let verdict = if has(&["killed", "set_up_kill"]) {
            "strong"
        } else if hurt && (!helped || has(&["ally_died"])) {
            "hurt"
        } else if did.iter().any(|d| !matches!(d.kind, "held_up" | "set_off")) {
            "some"
        } else if has(&["held_up"]) {
            // Enemies turn round as often where nothing was used, so this proves nothing.
            "maybe"
        } else {
            "none"
        };
        let elsewhere = self
            .watch
            .as_ref()
            .and_then(|watch| self.elsewhere(watch, story, mine, &jobs));
        let did: Vec<_> = did
            .iter()
            .map(|d| {
                json!({"kind": d.kind, "player_ids": d.players.iter().map(|&id| pid(id)).collect::<Vec<_>>(),
                       "value": d.value.map(|v| round(v, 1)), "inferred": d.inferred})
            })
            .collect();
        Some(json!({"verdict": verdict, "did": did, "elsewhere": elsewhere}))
    }

    /// What the game says it did, and the kills that followed.
    fn counted(
        &self,
        cast: &Value,
        items: &[Item],
        utility: &Value,
        story: &Story,
        mine: &str,
    ) -> Vec<Did> {
        let mut did = Vec::new();
        let ids: BTreeSet<_> = items.iter().map(|i| i.id.as_str()).collect();
        let (cast_at, last) = (time(&cast["t_ms"]), items.iter().map(|i| i.end).max());
        let recorded = |list_: &str, id: Id, linked: bool| {
            let mut rows = list(&utility[list_]).iter();
            rows.find(|b| {
                let start = time(&b["start_ms"]);
                b["player_id"] == pid(id).as_str()
                    && if linked {
                        text(&b["utility_id"]).is_some_and(|u| ids.contains(u))
                    } else {
                        (cast_at..=last.unwrap_or(cast_at) + 1000).contains(&start)
                    }
            })
            .map(|b| (time(&b["start_ms"]), time(&b["end_ms"])))
        };
        // Something that isn't timed began when what the cast made last began.
        let begun = items
            .iter()
            .map(|i| i.pop.max(i.start))
            .max()
            .unwrap_or(cast_at);
        let mut open: Vec<(Id, i64, i64)> = Vec::new();
        let mut hit = |stat: &str, enemies: bool| -> (BTreeSet<Id>, Option<f64>) {
            let (mut who, mut longest) = (BTreeSet::new(), None::<f64>);
            for e in list(&cast["effects"]).iter().filter(|e| e["stat"] == stat) {
                for t in list(&e["targets"]) {
                    let Some(id) = text(&t["player_id"]).and_then(parse_pid) else {
                        continue;
                    };
                    let known = match stat {
                        "EnemiesBlinded" | "AlliesBlinded" => recorded("blinds", id, true),
                        "EnemiesDazed" => recorded("concusses", id, false),
                        _ => None,
                    };
                    let told = (number(&t["value"]) * 1000.0) as i64;
                    let timed = matches!(
                        stat,
                        "EnemiesBlinded" | "AlliesBlinded" | "EnemiesNearsighted"
                    );
                    let length = known.map_or(told, |(a, b)| told.max(b - a));
                    if timed && length < FELT_MS {
                        continue;
                    }
                    let start = known.map_or(begun, |(a, _)| a);
                    let length = if length > 0 { length } else { UNTIMED_MS };
                    if timed || known.is_some() {
                        longest = Some(longest.unwrap_or(0.0).max(length as f64 / 1000.0));
                    }
                    who.insert(id);
                    if enemies {
                        open.push((id, start, start + length));
                    }
                }
            }
            (who, longest)
        };
        for &(stat, kind) in ON_ENEMIES {
            let (players, value) = hit(stat, true);
            if !players.is_empty() {
                did.push(Did {
                    kind,
                    players,
                    value,
                    inferred: false,
                });
            }
        }
        let (allies, value) = hit("AlliesBlinded", false);
        let total = |stat: &str| -> (BTreeSet<Id>, f64) {
            let rows = || list(&cast["effects"]).iter().filter(|e| e["stat"] == stat);
            let who = rows().flat_map(|e| list(&e["targets"]));
            (
                who.filter_map(|t| parse_pid(text(&t["player_id"])?))
                    .collect(),
                rows().map(|e| number(&e["value"])).sum(),
            )
        };
        for (stat, kind) in [
            ("Kills", "killed"),
            ("DamageDealt", "damaged"),
            ("HealingDone", "healed"),
            ("AlliesStimmed", "boosted"),
            ("DamageReceived", "soaked"),
        ] {
            let (players, value) = total(stat);
            if value > 0.0 {
                did.push(Did {
                    kind,
                    players,
                    value: Some(value),
                    inferred: false,
                });
            }
        }
        // A blinded teammate who died before they could see again.
        let mut lost = BTreeSet::new();
        for &id in &allies {
            if let Some((a, b)) = recorded("blinds", id, true) {
                lost.extend(killed(self.input, story, id, a, b + AFTER_MS / 2, None));
            }
        }
        if !allies.is_empty() {
            did.push(Did {
                kind: "blinded_allies",
                players: allies,
                value,
                inferred: false,
            });
        }
        if !lost.is_empty() {
            did.push(Did {
                kind: "ally_died",
                players: lost,
                value: None,
                inferred: true,
            });
        }
        let followed: BTreeSet<_> = open
            .iter()
            .filter_map(|&(id, a, b)| killed(self.input, story, id, a, b + AFTER_MS, Some(mine)))
            .collect();
        let already = did.iter().any(|d| d.kind == "killed");
        if !followed.is_empty() && !already {
            did.push(Did {
                kind: "set_up_kill",
                players: followed,
                value: None,
                inferred: true,
            });
        }
        did
    }

    fn worked_out(&self, watch: &Watch, story: &Story, mine: &str, jobs: &[&Item]) -> Vec<Did> {
        let mut did = Vec::new();
        let (hidden, longest) = self.hidden(watch, story, mine, jobs, 0);
        if !hidden.is_empty() {
            did.push(Did {
                kind: "hid",
                players: hidden,
                value: Some(longest as f64 / 1000.0),
                inferred: true,
            });
        }
        let (_, held, longest) = self.met(watch, story, mine, jobs, 0, 0);
        if !held.is_empty() {
            did.push(Did {
                kind: "held_up",
                players: held,
                value: Some(longest as f64 / 1000.0),
                inferred: true,
            });
        }
        did
    }

    fn foes(&self, story: &Story, mine: &str, t: i64) -> (Vec<Id>, Vec<Id>) {
        alive_before(story, t)
            .into_iter()
            .partition(|&id| team(self.input, id) != mine)
    }

    /// Enemies who would have had a teammate on screen, if something opaque hadn't stood between
    /// them, and the longest any of them was kept from it. `shift` moves it to another round.
    fn hidden(
        &self,
        watch: &Watch,
        story: &Story,
        mine: &str,
        jobs: &[&Item],
        shift: i64,
    ) -> (BTreeSet<Id>, i64) {
        let covers: Vec<_> = jobs
            .iter()
            .filter(|i| i.opaque && i.shape.is_some())
            .collect();
        let mut kept = BTreeMap::<Id, i64>::new();
        let (Some(from), Some(until)) = (
            covers.iter().map(|i| i.start + shift).min(),
            covers.iter().map(|i| i.end + shift).max(),
        ) else {
            return Default::default();
        };
        let mut t = grid(from.max(story.live));
        while t < until.min(story.end) {
            let (foes, mates) = self.foes(story, mine, t);
            let heads: Vec<_> = mates
                .iter()
                .filter_map(|&id| nearest(self.input.tracks.get(&id)?, t).map(|_| self.head(id, t)))
                .collect();
            for foe in foes {
                let Some(eye) = watch.eye(foe, t) else {
                    continue;
                };
                let cut = |to: &Point| {
                    covers.iter().any(|i| {
                        (i.start + shift..i.end + shift).contains(&t)
                            && i.shape.as_ref().is_some_and(|s| s.cuts(eye.at, *to))
                    })
                };
                if heads
                    .iter()
                    .any(|to| eye.on_screen(*to) && cut(to) && watch.walls.clear(eye.at, *to))
                {
                    *kept.entry(foe).or_default() += STEP_MS;
                }
            }
            t += STEP_MS;
        }
        kept.retain(|_, ms| *ms >= FELT_MS);
        let longest = kept.values().copied().max().unwrap_or(0);
        (kept.into_keys().collect(), longest)
    }

    fn head(&self, id: Id, t: i64) -> Point {
        self.input.stances.head(&self.input.tracks[&id], t)
    }

    /// Enemies who came at what was on the ground while it lasted, those of them it held up, and
    /// the longest it did.
    fn met(
        &self,
        watch: &Watch,
        story: &Story,
        mine: &str,
        jobs: &[&Item],
        shift: i64,
        slack: i64,
    ) -> (BTreeSet<Id>, BTreeSet<Id>, i64) {
        let ground: Vec<_> = jobs
            .iter()
            .filter(|i| matches!(i.job, Some(Job::Cover | Job::Ground)))
            .collect();
        let inside: Vec<_> = (0..watch.ground.places.len())
            .filter(|&p| {
                let floor = watch.ground.places[p].at;
                ground
                    .iter()
                    .any(|i| i.shape.as_ref().is_some_and(|s| s.covers(floor)))
            })
            .collect();
        let (mut came, mut held, mut longest) = (BTreeSet::new(), BTreeSet::new(), 0);
        if inside.is_empty() {
            return (came, held, longest);
        }
        let walk = watch.ground.within(inside, NEAR + CLOSING + 800.0);
        let start = ground.iter().map(|i| i.start).min().unwrap_or(0) + shift - slack;
        let end = ground.iter().map(|i| i.end).max().unwrap_or(0) + shift + slack;
        let (start, end) = (start.max(story.live), end.min(story.end));
        let far = |id: Id, t: i64| watch.place(id, t).and_then(|p| walk.get(&p).copied());
        for foe in self.foes(story, mine, start).0 {
            let died = story
                .moments
                .iter()
                .find(|m| m.is_death() && m.victim == Some(foe) && m.t >= start);
            let until = died.map_or(end, |m| m.t.min(end));
            let mut t = grid(start);
            while t < until {
                t += STEP_MS;
                let (Some(now), Some(before)) = (far(foe, t), far(foe, t - 1000)) else {
                    continue;
                };
                if now == 0.0 {
                    came.insert(foe);
                    break;
                }
                let sees = || {
                    watch.eye(foe, t).is_some_and(|eye: Eye| {
                        ground
                            .iter()
                            .any(|i| watch.walls.clear(eye.at, raised(i.at, HEAD / 2.0)))
                    })
                };
                if now > NEAR || before - now < CLOSING || !sees() {
                    continue;
                }
                came.insert(foe);
                // They were coming. Did they keep coming?
                let stayed = (1..=HELD_MS / STEP_MS).all(|k| {
                    let at = t + k * STEP_MS;
                    at <= until && far(foe, at).is_none_or(|d| d >= now - CREEP)
                });
                if stayed {
                    let mut on = t + HELD_MS;
                    while on < until && far(foe, on).is_none_or(|d| d > 0.0) {
                        on += STEP_MS;
                    }
                    // Walking in after all means it only cost them time, and that counts too.
                    held.insert(foe);
                    longest = longest.max(on.min(until) - t);
                }
                break;
            }
        }
        (came, held, longest)
    }

    /// The other rounds on the same side in which the same use would have met an enemy.
    fn elsewhere(&self, watch: &Watch, story: &Story, mine: &str, jobs: &[&Item]) -> Option<Value> {
        let first = jobs.first()?;
        let placed = first.pop.max(first.start);
        let job = first.job?;
        let plant = |s: &Story| {
            s.moments
                .iter()
                .find(|m| m.kind == Kind::Plant)
                .map(|m| m.t)
        };
        let planted = plant(story).filter(|&p| p <= placed);
        let mut rounds = Vec::new();
        let mut would = Vec::new();
        for other in self.stories {
            if other.number == story.number
                || other.sides.get(mine) != story.sides.get(mine)
                || !other.live_known
                || !story.live_known
            {
                continue;
            }
            // The clock starts again at the plant.
            let shift = match planted {
                Some(p) => {
                    if self.sites.get(&other.number) != self.sites.get(&story.number) {
                        continue;
                    }
                    let Some(q) = plant(other) else { continue };
                    q - p
                }
                None => other.live - story.live,
            };
            let then = placed.max(story.live) + shift;
            let late =
                planted.is_none() && job != Job::Trap && plant(other).is_some_and(|q| q <= then);
            if then >= other.end || late {
                continue;
            }
            rounds.push(other.number);
            let met = match job {
                Job::Flash => self.in_view(watch, other, mine, first.at, then),
                Job::Trap => jobs.iter().any(|i| self.near_trap(other, mine, i.at, then)),
                _ => {
                    !self
                        .met(watch, other, mine, jobs, shift, SLACK_MS)
                        .0
                        .is_empty()
                        || !self.hidden(watch, other, mine, jobs, shift).0.is_empty()
                }
            };
            if met {
                would.push(other.number);
            }
        }
        (!rounds.is_empty()).then(|| json!({"rounds": rounds, "met": would}))
    }

    fn in_view(&self, watch: &Watch, story: &Story, mine: &str, at: Point, then: i64) -> bool {
        let steps = (-SLACK_MS / STEP_MS)..=(SLACK_MS / STEP_MS);
        steps.map(|k| grid(then) + k * STEP_MS).any(|t| {
            t >= story.live
                && t < story.end
                && self.foes(story, mine, t).0.into_iter().any(|foe| {
                    watch.eye(foe, t).is_some_and(|eye| {
                        units(eye.at, at) <= FLASH_REACH
                            && eye.on_screen(at)
                            && watch.walls.clear(eye.at, at)
                    })
                })
        })
    }

    /// Whether an enemy came close enough to a trap. Sound goes through walls, so they don't count.
    fn near_trap(&self, story: &Story, mine: &str, at: Point, then: i64) -> bool {
        let steps = 0..=(story.end - then).max(0) / STEP_MS;
        steps.map(|k| grid(then) + k * STEP_MS).any(|t| {
            self.foes(story, mine, t).0.into_iter().any(|foe| {
                let track = self.input.tracks.get(&foe);
                let feet = track.and_then(|track| nearest(track, t));
                feet.is_some_and(|s| units(raised(s.position, -BODY), at) <= TRAP_REACH)
            })
        })
    }

    /// Enemies something steered had in front of it, with nothing between.
    fn spotted(&self, watch: &Watch, story: &Story, mine: &str, items: &[Item]) -> BTreeSet<Id> {
        let mut seen = BTreeMap::<Id, i64>::new();
        for item in items.iter().filter(|i| i.scouts) {
            let mut t = grid(item.start.max(story.live));
            while t < item.end.min(story.end) {
                let step = item.path.partition_point(|(at, _)| *at <= t);
                if let Some((_, eye)) = step.checked_sub(1).map(|i| item.path[i]) {
                    for foe in self.foes(story, mine, t).0 {
                        let track = self.input.tracks.get(&foe);
                        if track.and_then(|track| nearest(track, t)).is_none() {
                            continue;
                        }
                        let head = self.head(foe, t);
                        if eye.on_screen(head) && watch.walls.clear(eye.at, head) {
                            *seen.entry(foe).or_default() += STEP_MS;
                        }
                    }
                }
                t += STEP_MS;
            }
        }
        seen.retain(|_, ms| *ms >= FELT_MS);
        seen.into_keys().collect()
    }
}

/// The player, if they were killed in a stretch, by a team if it matters.
fn killed(
    input: &Inputs,
    story: &Story,
    id: Id,
    from: i64,
    until: i64,
    by: Option<&str>,
) -> Option<Id> {
    let killed = story.moments.iter().any(|m| {
        m.kind == Kind::Kill
            && m.victim == Some(id)
            && (from..=until).contains(&m.t)
            && by.is_none_or(|by| m.player.is_some_and(|p| team(input, p) == by))
    });
    killed.then_some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64, z: f64) -> Point {
        Point { x, y, z }
    }

    #[test]
    fn a_smoke_cuts_lines_through_it_and_not_past_it() {
        let smoke = Shape::Ball(p(500., 0., 0.), 400.);
        assert!(smoke.cuts(p(0., 0., 180.), p(1000., 0., 180.)));
        assert!(!smoke.cuts(p(0., 500., 180.), p(1000., 500., 180.)));
        // Stopping short of it.
        assert!(!smoke.cuts(p(-900., 0., 180.), p(0., 0., 180.)));
        assert!(smoke.covers(p(200., 0., 0.)));
        // The floor above.
        assert!(!smoke.covers(p(500., 0., 600.)));
    }

    #[test]
    fn a_wall_cuts_lines_below_its_top() {
        let wall = Shape::Line(vec![p(500., -200., 0.), p(500., 200., 0.)], 300.);
        assert!(wall.cuts(p(0., 0., 180.), p(1000., 0., 180.)));
        assert!(!wall.cuts(p(0., 0., 400.), p(1000., 0., 400.)));
        assert!(!wall.cuts(p(0., 300., 180.), p(1000., 300., 180.)));
        assert!(wall.covers(p(450., 0., 0.)));
        assert!(!wall.covers(p(300., 0., 0.)));
    }

    #[test]
    fn a_fire_is_only_where_it_burns() {
        let hull = vec![[0., 0.], [400., 0.], [400., 400.], [0., 400.]];
        let fire = Shape::Patch(vec![(hull, 0.)]);
        assert!(fire.covers(p(200., 200., 10.)));
        assert!(!fire.covers(p(500., 200., 10.)));
        assert!(!fire.cuts(p(-100., 200., 100.), p(500., 200., 100.)));
    }
}
