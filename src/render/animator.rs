//! Plays back a resolved turn during `GameState::Resolving`.
//!
//! The turn is resolved once, up front, into the authoritative [`Match`]. The views show
//! [`ShownMatch`], which still holds the old state; playback applies the logged events to it
//! beat by beat. No game rules live here.

use std::collections::{BTreeMap, VecDeque};
use std::f32::consts::PI;

use bevy::prelude::*;

use super::{
    ShownMatch, ViewSync,
    board_view::{HEX_RADIUS, hex_to_world},
    mech_view::{MechView, team_color},
    preview::beam_points,
};
use crate::{
    sim::{
        Hex, HexDir, MatchOutcome, Mech, MechId, MechType, SimEvent, Team, TileType, TurnOrders,
        ai::generate_ai_orders, resolve_turn,
    },
    state::{
        GameMode, GameState, Match, MatchResult, PlannedOrdersP1, PlannedOrdersP2, TurnNumber,
    },
};

const MOVE_SECS: f32 = 0.3;
const BEAM_SECS: f32 = 0.25;
const KNOCKBACK_SECS: f32 = 0.2;
const EXPLOSION_SECS: f32 = 0.3;
const HIT_SECS: f32 = 0.25;
/// Turns that would take longer than this are sped up to fit.
const MAX_PLAYBACK_SECS: f32 = 3.0;

/// How far a blocked mech lunges toward its target, as a fraction of the way.
const BUMP_REACH: f32 = 0.4;

const SHAKE_SECS: f32 = 0.35;
const EXPLOSION_SHAKE: f32 = 7.0;
const DESTRUCTION_SHAKE: f32 = 5.0;

const EXPLOSION_COLOR: Color = Color::srgb(1.0, 0.55, 0.15);
const HIT_COLOR: Color = Color::srgb(1.0, 0.25, 0.25);
const DEBRIS_COLOR: Color = Color::srgb(0.75, 0.80, 0.90);
const PIT_COLOR: Color = Color::srgb(0.65, 0.30, 0.95);

pub struct AnimatorPlugin;

impl Plugin for AnimatorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CameraShake>()
            .insert_gizmo_config(
                EffectGizmos,
                GizmoConfig {
                    line: GizmoLineConfig {
                        width: 6.0,
                        ..default()
                    },
                    ..default()
                },
            )
            .add_systems(OnEnter(GameState::Resolving), begin_playback)
            .add_systems(
                Update,
                (
                    (advance_playback, finish_playback).chain().before(ViewSync),
                    (slide_mechs, draw_effects, shake_camera).after(ViewSync),
                )
                    .run_if(in_state(GameState::Resolving)),
            )
            .add_systems(OnExit(GameState::Resolving), end_playback);
    }
}

/// Thicker lines than the planning previews use.
#[derive(Default, Reflect, GizmoConfigGroup)]
struct EffectGizmos;

/// Events that play at the same time, followed by their consequences.
#[derive(Debug)]
struct Beat {
    secs: f32,
    /// Movement, shots or explosions that play for the whole beat.
    actions: Vec<SimEvent>,
    /// Damage and destruction, applied when the beat ends.
    effects: Vec<SimEvent>,
}

#[derive(Debug)]
struct Fade {
    age: f32,
    secs: f32,
}

impl Fade {
    fn new(secs: f32) -> Self {
        Self { age: 0.0, secs }
    }

    /// Runs from 0 to 1.
    fn progress(&self) -> f32 {
        (self.age / self.secs).min(1.0)
    }
}

#[derive(Debug)]
struct BeamFlash {
    points: Vec<Vec2>,
    color: Color,
    fade: Fade,
}

/// A ring that grows, or shrinks when `radius` runs from large to small.
#[derive(Debug)]
struct Ring {
    center: Vec2,
    radius: (f32, f32),
    color: Color,
    fade: Fade,
}

/// The turn being played back.
#[derive(Resource, Debug)]
struct ResolutionPlayback {
    beats: VecDeque<Beat>,
    /// Time spent in the first beat, or `None` if it has not started.
    beat_time: Option<f32>,
    /// Playback rate; above 1 for turns that would run too long.
    speed: f32,
    /// Which way each mech ends up facing. For a mech that fired, that is where it fired.
    facings: BTreeMap<MechId, HexDir>,
    beams: Vec<BeamFlash>,
    rings: Vec<Ring>,
    outcome: MatchOutcome,
}

impl ResolutionPlayback {
    /// `resolved` is the mechs after the turn.
    fn new(events: Vec<SimEvent>, outcome: MatchOutcome, resolved: &[Mech]) -> Self {
        let beats = group_into_beats(events);
        let secs: f32 = beats.iter().map(|beat| beat.secs).sum();
        Self {
            beats,
            beat_time: None,
            speed: (secs / MAX_PLAYBACK_SECS).max(1.0),
            facings: resolved.iter().map(|m| (m.id, m.facing)).collect(),
            beams: Vec::new(),
            rings: Vec::new(),
            outcome,
        }
    }

    fn is_finished(&self) -> bool {
        self.beats.is_empty() && self.beams.is_empty() && self.rings.is_empty()
    }

    /// Moves playback forward. Returns whether `shown` changed.
    fn advance(&mut self, secs: f32, shown: &mut Match, shake: &mut CameraShake) -> bool {
        let mut remaining = secs * self.speed;
        let mut changed = false;

        for beam in &mut self.beams {
            beam.fade.age += remaining;
        }
        for ring in &mut self.rings {
            ring.fade.age += remaining;
        }
        self.beams.retain(|beam| beam.fade.progress() < 1.0);
        self.rings.retain(|ring| ring.fade.progress() < 1.0);

        while let Some(beat) = self.beats.pop_front() {
            let time = self.beat_time.unwrap_or_else(|| {
                changed = true;
                0.0
            });
            if self.beat_time.is_none() {
                for action in &beat.actions {
                    self.start_action(action, shown, shake);
                }
            }

            let left = beat.secs - time;
            if remaining < left {
                self.beat_time = Some(time + remaining);
                self.beats.push_front(beat);
                break;
            }
            remaining -= left;
            self.beat_time = None;
            changed = true;
            for action in &beat.actions {
                if let SimEvent::Moved { mech, to, .. } | SimEvent::KnockedBack { mech, to, .. } =
                    action
                    && let Some(mech) = find_mech(shown, *mech)
                {
                    mech.pos = *to;
                }
            }
            for effect in &beat.effects {
                self.apply_effect(effect, shown, shake);
            }
        }
        changed
    }

    fn start_action(&mut self, action: &SimEvent, shown: &mut Match, shake: &mut CameraShake) {
        match action {
            SimEvent::BeamFired {
                shooter,
                mech_type,
                path,
            } => {
                let facing = self.facings.get(shooter).copied();
                if let Some(mech) = find_mech(shown, *shooter)
                    && let Some(dir) = facing
                {
                    mech.facing = dir;
                    self.beams.push(BeamFlash {
                        points: beam_points(mech.pos, dir, path),
                        color: beam_color(*mech_type),
                        fade: Fade::new(BEAM_SECS),
                    });
                }
            }
            SimEvent::FuelCellExploded { hex } => {
                shown.board.set_tile(*hex, TileType::Floor);
                shake.kick(EXPLOSION_SHAKE);
                // Reaches across the neighboring hexes, which are the ones it hits.
                self.add_ring(*hex, (0.2, 2.4), EXPLOSION_COLOR, EXPLOSION_SECS);
            }
            _ => {}
        }
    }

    fn apply_effect(&mut self, effect: &SimEvent, shown: &mut Match, shake: &mut CameraShake) {
        match effect {
            SimEvent::Damaged { mech, hp_left, .. } => {
                if let Some(mech) = find_mech(shown, *mech) {
                    mech.hp = *hp_left;
                    self.add_ring(mech.pos, (0.5, 0.8), HIT_COLOR, HIT_SECS);
                }
            }
            SimEvent::WallDegraded { hex, new_tile } => {
                shown.board.set_tile(*hex, *new_tile);
                self.add_ring(*hex, (0.6, 0.9), DEBRIS_COLOR, HIT_SECS);
            }
            SimEvent::MechDestroyed {
                mech,
                at,
                fell_in_pit,
            } => {
                shake.kick(DESTRUCTION_SHAKE);
                if *fell_in_pit {
                    self.add_ring(*at, (0.9, 0.0), PIT_COLOR, EXPLOSION_SECS);
                } else if let Some(mech) = shown.mech(*mech) {
                    self.add_ring(*at, (0.2, 1.4), team_color(mech.team), EXPLOSION_SECS);
                }
            }
            _ => {}
        }
    }

    /// `radius` is in hex radii.
    fn add_ring(&mut self, hex: Hex, radius: (f32, f32), color: Color, secs: f32) {
        self.rings.push(Ring {
            center: world(hex),
            radius: (radius.0 * HEX_RADIUS, radius.1 * HEX_RADIUS),
            color,
            fade: Fade::new(secs),
        });
    }

    /// Where each mech that is moving in the current beat should be drawn.
    fn mechs_in_motion(&self) -> impl Iterator<Item = (MechId, Vec2)> {
        let current = self.beats.front().zip(self.beat_time);
        current.into_iter().flat_map(|(beat, time)| {
            let t = (time / beat.secs).min(1.0);
            beat.actions.iter().filter_map(move |action| match *action {
                SimEvent::Moved { mech, from, to } => {
                    let eased = t * t * (3.0 - 2.0 * t);
                    Some((mech, world(from).lerp(world(to), eased)))
                }
                SimEvent::KnockedBack { mech, from, to } => {
                    Some((mech, world(from).lerp(world(to), t)))
                }
                _ => None,
            })
        })
    }

    /// Mechs lunging at a hex they could not enter, with how far along the way they are.
    fn bumping_mechs(&self) -> impl Iterator<Item = (MechId, Hex, f32)> {
        let current = self.beats.front().zip(self.beat_time);
        current.into_iter().flat_map(|(beat, time)| {
            let reach = BUMP_REACH * (PI * (time / beat.secs).min(1.0)).sin();
            beat.actions.iter().filter_map(move |action| match *action {
                SimEvent::MoveCollision { mech, target, .. } => Some((mech, target, reach)),
                _ => None,
            })
        })
    }
}

/// All moves happen in one beat, and so do pushes of different mechs that directly follow
/// each other. Every shot and explosion gets its own beat.
fn group_into_beats(events: Vec<SimEvent>) -> VecDeque<Beat> {
    let mut beats: VecDeque<Beat> = VecDeque::new();
    for event in events {
        let (secs, joins_last) = match &event {
            SimEvent::Moved { .. } | SimEvent::MoveCollision { .. } => {
                let joins = beats.back().is_some_and(|beat| {
                    matches!(
                        beat.actions.first(),
                        Some(SimEvent::Moved { .. } | SimEvent::MoveCollision { .. })
                    )
                });
                (MOVE_SECS, joins)
            }
            SimEvent::KnockedBack { mech, .. } => {
                let joins = beats.back().is_some_and(|beat| {
                    beat.effects.is_empty()
                        && beat.actions.iter().all(|action| {
                            matches!(action, SimEvent::KnockedBack { mech: other, .. } if other != mech)
                        })
                });
                (KNOCKBACK_SECS, joins)
            }
            SimEvent::BeamFired { .. } => (BEAM_SECS, false),
            SimEvent::FuelCellExploded { .. } => (EXPLOSION_SECS, false),
            SimEvent::Damaged { .. }
            | SimEvent::WallDegraded { .. }
            | SimEvent::MechDestroyed { .. } => {
                if let Some(beat) = beats.back_mut() {
                    beat.effects.push(event);
                } else {
                    beats.push_back(Beat {
                        secs: 0.0,
                        actions: Vec::new(),
                        effects: vec![event],
                    });
                }
                continue;
            }
        };
        match beats.back_mut() {
            Some(beat) if joins_last => beat.actions.push(event),
            _ => beats.push_back(Beat {
                secs,
                actions: vec![event],
                effects: Vec::new(),
            }),
        }
    }
    beats
}

/// Decaying camera wobble.
#[derive(Resource, Debug, Default)]
struct CameraShake {
    strength: f32,
    age: f32,
}

impl CameraShake {
    fn kick(&mut self, strength: f32) {
        // A weak hit must not cut a stronger shake short.
        self.strength = strength.max(self.offset_strength());
        self.age = 0.0;
    }

    fn offset(&self) -> Vec2 {
        Vec2::new((self.age * 90.0).cos(), (self.age * 70.0).sin()) * self.offset_strength()
    }

    fn offset_strength(&self) -> f32 {
        self.strength * (1.0 - self.age / SHAKE_SECS).max(0.0)
    }
}

fn begin_playback(
    mut commands: Commands,
    mode: Res<GameMode>,
    mut current_match: ResMut<Match>,
    mut p1: ResMut<PlannedOrdersP1>,
    mut p2: ResMut<PlannedOrdersP2>,
) {
    let Match { board, mechs } = &mut *current_match;
    match mode.ai_team() {
        Some(Team::Cyan) => p1.0 = generate_ai_orders(board, mechs, Team::Cyan, &p2.0),
        Some(Team::Amber) => p2.0 = generate_ai_orders(board, mechs, Team::Amber, &p1.0),
        None => {}
    }
    let orders = combine_orders(mechs, &p1.0, &p2.0);
    let (events, outcome) = resolve_turn(board, mechs, &orders);
    commands.insert_resource(ResolutionPlayback::new(events, outcome, mechs));

    p1.0 = TurnOrders::default();
    p2.0 = TurnOrders::default();
}

/// One order per mech, taken from its own player. Mechs without an order hold.
fn combine_orders(mechs: &[Mech], p1: &TurnOrders, p2: &TurnOrders) -> TurnOrders {
    let mut combined = TurnOrders::default();
    for mech in mechs {
        let plan = match mech.team {
            Team::Cyan => p1,
            Team::Amber => p2,
        };
        combined.set(mech.id, plan.get(mech.id));
    }
    combined
}

fn advance_playback(
    time: Res<Time>,
    mut playback: ResMut<ResolutionPlayback>,
    mut shown: ResMut<ShownMatch>,
    mut shake: ResMut<CameraShake>,
) {
    shake.age += time.delta_secs();

    // Refreshing the views touches every tile, so only do it when something changed.
    let changed = playback.advance(
        time.delta_secs(),
        &mut shown.bypass_change_detection().0,
        &mut shake,
    );
    if changed {
        shown.set_changed();
    }
}

fn finish_playback(
    mut commands: Commands,
    mode: Res<GameMode>,
    current_match: Res<Match>,
    playback: Res<ResolutionPlayback>,
    mut shown: ResMut<ShownMatch>,
    mut turn: ResMut<TurnNumber>,
    mut next: ResMut<NextState<GameState>>,
) {
    if !playback.is_finished() {
        return;
    }
    shown.0 = current_match.clone();
    if playback.outcome == MatchOutcome::Ongoing {
        turn.0 += 1;
        next.set(mode.first_planning_state());
    } else {
        commands.insert_resource(MatchResult(playback.outcome.clone()));
        next.set(GameState::GameOver);
    }
}

fn slide_mechs(
    playback: Res<ResolutionPlayback>,
    shown: Res<ShownMatch>,
    mut views: Query<(&MechView, &mut Transform)>,
) {
    let mut place = |id: MechId, position: Vec2| {
        if let Some((_, mut transform)) = views.iter_mut().find(|(view, _)| view.0 == id) {
            transform.translation = position.extend(transform.translation.z);
        }
    };
    for (id, position) in playback.mechs_in_motion() {
        place(id, position);
    }
    for (id, target, reach) in playback.bumping_mechs() {
        if let Some(mech) = shown.0.mech(id) {
            place(id, world(mech.pos).lerp(world(target), reach));
        }
    }
}

fn draw_effects(playback: Res<ResolutionPlayback>, mut gizmos: Gizmos<EffectGizmos>) {
    for beam in &playback.beams {
        let color = beam.color.with_alpha(1.0 - beam.fade.progress());
        gizmos.linestrip_2d(beam.points.iter().copied(), color);
    }
    for ring in &playback.rings {
        let progress = ring.fade.progress();
        let radius = ring.radius.0.lerp(ring.radius.1, progress);
        let color = ring.color.with_alpha(1.0 - progress);
        gizmos.circle_2d(ring.center, radius, color);
    }
}

fn shake_camera(shake: Res<CameraShake>, mut cameras: Query<&mut Transform, With<Camera2d>>) {
    move_cameras(&mut cameras, shake.offset());
}

fn end_playback(
    mut commands: Commands,
    mut shake: ResMut<CameraShake>,
    mut cameras: Query<&mut Transform, With<Camera2d>>,
) {
    commands.remove_resource::<ResolutionPlayback>();
    *shake = CameraShake::default();
    move_cameras(&mut cameras, Vec2::ZERO);
}

fn move_cameras(cameras: &mut Query<&mut Transform, With<Camera2d>>, offset: Vec2) {
    for mut transform in cameras {
        transform.translation = offset.extend(transform.translation.z);
    }
}

fn beam_color(mech_type: MechType) -> Color {
    match mech_type {
        MechType::RailStrider => Color::srgb(0.75, 1.0, 1.0),
        MechType::Breacher => Color::srgb(1.0, 0.60, 0.15),
        MechType::Prism => Color::srgb(0.90, 0.35, 1.0),
    }
}

fn find_mech(shown: &mut Match, id: MechId) -> Option<&mut Mech> {
    shown.mechs.iter_mut().find(|mech| mech.id == id)
}

fn world(hex: Hex) -> Vec2 {
    hex_to_world(hex, HEX_RADIUS)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::sim::{ActionOrder, MechOrder};

    const FRAME: f32 = 1.0 / 60.0;

    /// Plays to the end and returns how long it took.
    fn play(playback: &mut ResolutionPlayback, shown: &mut Match) -> f32 {
        let mut shake = CameraShake::default();
        let mut secs = 0.0;
        while !playback.is_finished() {
            playback.advance(FRAME, shown, &mut shake);
            secs += FRAME;
            assert!(secs < 10.0, "playback never finishes");
        }
        secs
    }

    #[test]
    fn a_turn_without_events_is_finished_at_once() {
        let mut shown = Match::default();
        let mut playback = ResolutionPlayback::new(Vec::new(), MatchOutcome::Ongoing, &shown.mechs);

        assert!(playback.is_finished());
        assert!(!playback.advance(FRAME, &mut shown, &mut CameraShake::default()));
        assert!(playback.is_finished());
    }

    #[test]
    fn a_move_takes_effect_when_its_beat_ends() {
        let mut shown = Match::default();
        let (mech, from) = (shown.mechs[0].id, shown.mechs[0].pos);
        let to = from.neighbor(HexDir::East);
        let events = vec![SimEvent::Moved { mech, from, to }];
        let mut playback = ResolutionPlayback::new(events, MatchOutcome::Ongoing, &shown.mechs);
        let mut shake = CameraShake::default();

        playback.advance(MOVE_SECS / 2.0, &mut shown, &mut shake);
        assert_eq!(shown.mechs[0].pos, from);
        let halfway: Vec<_> = playback.mechs_in_motion().collect();
        assert_eq!(halfway.len(), 1);
        assert!(halfway[0].1.distance(world(from).midpoint(world(to))) < 0.01);

        playback.advance(MOVE_SECS, &mut shown, &mut shake);
        assert_eq!(shown.mechs[0].pos, to);
        assert!(playback.is_finished());
    }

    #[test]
    fn simultaneous_moves_share_one_beat() {
        let hex = Hex::ZERO;
        let collision = |id| SimEvent::MoveCollision {
            mech: MechId(id),
            target: hex,
            damage: 1,
        };
        let damaged = |id| SimEvent::Damaged {
            mech: MechId(id),
            amount: 1,
            hp_left: 2,
        };
        let beats = group_into_beats(vec![collision(0), damaged(0), collision(1), damaged(1)]);

        assert_eq!(beats.len(), 1);
        assert_eq!((beats[0].actions.len(), beats[0].effects.len()), (2, 2));
    }

    #[test]
    fn each_player_only_controls_their_own_mechs() {
        let mechs = Match::default().mechs;
        let (cyan, amber) = (mechs[0].id, mechs[3].id);
        let (east, west) = (MechOrder::fire(HexDir::East), MechOrder::fire(HexDir::West));
        let (mut p1, mut p2) = (TurnOrders::default(), TurnOrders::default());
        p1.set(cyan, east);
        p1.set(amber, east);
        p2.set(amber, west);

        let combined = combine_orders(&mechs, &p1, &p2);

        assert_eq!(combined.get(cyan), east);
        assert_eq!(combined.get(amber), west);
        assert_eq!(combined.orders.len(), mechs.len());
        assert_eq!(combined.get(mechs[1].id), MechOrder::hold());
    }

    /// Plays many matches with scrambled orders. The event log alone must reproduce the
    /// resolved state, so the final snap to it is never visible.
    #[test]
    fn playback_ends_in_the_resolved_state() {
        let mut seed: u32 = 1;
        let mut random = |below: usize| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 16) as usize % below
        };

        for _ in 0..100 {
            let mut resolved = Match::default();
            let mut shown = resolved.clone();
            for _ in 0..20 {
                let mut orders = TurnOrders::default();
                for mech in &resolved.mechs {
                    let step = HexDir::ALL[random(6)];
                    let action = if random(3) > 0 {
                        ActionOrder::Fire(HexDir::ALL[random(6)])
                    } else {
                        ActionOrder::None
                    };
                    let move_to = (random(4) > 0).then(|| mech.pos.neighbor(step));
                    orders.set(mech.id, MechOrder { move_to, action });
                }

                let Match { board, mechs } = &mut resolved;
                let (events, outcome) = resolve_turn(board, mechs, &orders);
                let ongoing = outcome == MatchOutcome::Ongoing;
                let mut playback = ResolutionPlayback::new(events, outcome, mechs);
                let secs = play(&mut playback, &mut shown);

                assert!(secs < MAX_PLAYBACK_SECS + 0.5, "took {secs} s");
                assert_eq!(shown.mechs, resolved.mechs);
                assert!(shown.board.iter().eq(resolved.board.iter()));
                let living = || resolved.mechs.iter().filter(|m| m.is_alive());
                let occupied: BTreeSet<Hex> = living().map(|m| m.pos).collect();
                assert_eq!(occupied.len(), living().count(), "mechs share a hex");
                if !ongoing {
                    break;
                }
            }
        }
    }

    #[test]
    fn camera_shake_dies_out() {
        let mut shake = CameraShake::default();
        assert_eq!(shake.offset(), Vec2::ZERO);
        shake.kick(EXPLOSION_SHAKE);
        assert!(shake.offset().length() > 0.0);
        shake.age = SHAKE_SECS;
        assert_eq!(shake.offset(), Vec2::ZERO);
    }
}
