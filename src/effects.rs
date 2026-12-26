//! How an icon moves when it's pointed at or clicked. Pure functions of time, so they can be
//! unit-tested. All of them are calm: small, no more than about one and a half swings a second,
//! and easing in and out of rest, so a dock that's used all day stays a quiet part of the desktop.

use crate::config::{DockSettings, Edge, HoverMove, LaunchEffect};
use std::f32::consts::PI;
use std::time::Duration;
use windows_numerics::{Matrix3x2, Vector2};

/// One movement of an icon, from rest and back to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    /// One soft hop away from the screen's edge.
    Jump,
    /// Tips from side to side on its foot.
    Rock,
    /// Hangs from its top and swings like a pendulum.
    Swing,
    /// Gives a little against the screen's edge, like jelly.
    Squish,
    /// One full turn.
    Spin,
    /// Turns over once, like a coin.
    Flip,
    /// A copy grows out of the icon and fades.
    ZoomAway,
}

/// What a movement turns, stretches and shrinks an icon about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum About {
    Middle,
    Top,
    Foot,
    /// The side toward the screen's edge.
    Edge,
}

/// How an icon is drawn part of the way through a movement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// Away from the screen's edge, in icons.
    pub lift: f32,
    /// How long it is away from the edge (1 at rest); as much narrower along it as it's longer.
    stretch: f32,
    /// Clockwise, in degrees.
    turn: f32,
    /// How wide it shows, turned over like a coin.
    pub across: f32,
    size: f32,
    about: About,
    /// A copy over it: its size, and how solid it is.
    pub copy: Option<(f32, f32)>,
}

const REST: Pose = Pose { lift: 0.0, stretch: 1.0, turn: 0.0, across: 1.0, size: 1.0, about: About::Middle, copy: None };

/// Starts and ends gently (smoothstep).
pub fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// To one side and back to the other, `cycles` times, starting gently and dying away (-1 to 1).
fn sway(p: f32, cycles: f32) -> f32 {
    (p * cycles * 2.0 * PI).sin() * smooth(p * cycles * 4.0) * (1.0 - p).powf(1.5)
}

/// Up from nothing and back to it, gently at both ends (0 to 1).
fn swell(p: f32) -> f32 {
    if (0.0..=1.0).contains(&p) { (p * PI).sin().powi(2) } else { 0.0 }
}

impl Move {
    pub fn lasts(self) -> Duration {
        Duration::from_millis(match self {
            Move::Jump => 760,
            Move::Rock => 1200,
            Move::Swing => 1900,
            Move::Squish => 950,
            Move::Spin | Move::Flip => 1100,
            Move::ZoomAway => 700,
        })
    }

    /// The icon `p` of the way through (0 to 1); at rest outside that.
    pub fn pose(self, p: f32) -> Pose {
        if !(0.0..1.0).contains(&p) {
            return REST;
        }
        match self {
            Move::Jump => {
                // In the air for most of it, a little long on the way up; then it gives as it lands.
                let air = (p / 0.72).min(1.0);
                let lands = swell((p - 0.6) / 0.4);
                Pose { lift: 0.2 * swell(air), stretch: 1.0 + 0.03 * (air * 2.0 * PI).sin() - 0.04 * lands, about: About::Edge, ..REST }
            }
            Move::Rock => Pose { turn: 8.0 * sway(p, 2.0), about: About::Foot, ..REST },
            Move::Swing => Pose { turn: 11.0 * sway(p, 2.0), about: About::Top, ..REST },
            Move::Squish => Pose { stretch: 1.0 - 0.12 * sway(p, 1.5), about: About::Edge, ..REST },
            Move::Spin => Pose { turn: 360.0 * smooth(p), size: 1.0 - 0.1 * swell(p), ..REST },
            Move::Flip => Pose { across: (smooth(p) * 2.0 * PI).cos().abs().max(0.02), ..REST },
            Move::ZoomAway => Pose { size: 1.0 - 0.07 * swell(p), copy: Some((1.0 + 0.7 * crate::motion::ease_out(p), 0.55 * (1.0 - p).powf(1.5))), ..REST },
        }
    }

    /// How far past the icon's own place it reaches away from the screen's edge, in icons.
    fn reach(self) -> f32 {
        match self {
            Move::Jump => 0.24,
            Move::ZoomAway => 0.35,
            Move::Spin => 0.19,
            Move::Rock | Move::Swing | Move::Squish => 0.1,
            Move::Flip => 0.0,
        }
    }
}

impl Pose {
    /// This much of the movement (1: all of it, 0: at rest).
    pub fn part(self, much: f32) -> Pose {
        let toward = |rest: f32, value: f32| rest + (value - rest) * much;
        Pose {
            lift: toward(0.0, self.lift),
            stretch: toward(1.0, self.stretch),
            turn: toward(0.0, self.turn),
            across: toward(1.0, self.across),
            size: toward(1.0, self.size),
            about: self.about,
            copy: self.copy.map(|(size, shown)| (size, shown * much)),
        }
    }

    /// Draws an icon whose place in the window is `size` pixels square at `left`, `top` this way,
    /// on a dock on `edge`. An icon always stands upright, so only "away from the edge" depends on
    /// it.
    pub fn matrix(&self, edge: Edge, left: f32, top: f32, size: f32) -> Matrix3x2 {
        let narrow = 1.0 - (self.stretch - 1.0) * 0.75;
        let (wide, tall) = if edge.is_side() { (self.stretch, narrow) } else { (narrow, self.stretch) };
        let (away_x, away_y) = match edge {
            Edge::Top => (0.0, 1.0),
            Edge::Bottom => (0.0, -1.0),
            Edge::Left => (1.0, 0.0),
            Edge::Right => (-1.0, 0.0),
        };
        let (u, v) = match self.about {
            About::Middle => (0.5, 0.5),
            About::Top => (0.5, 0.0),
            About::Foot => (0.5, 1.0),
            About::Edge => (0.5 - away_x * 0.5, 0.5 - away_y * 0.5),
        };
        let about = Vector2 { X: left + u * size, Y: top + v * size };
        Matrix3x2::scale_around(wide * self.across * self.size, tall * self.size, about)
            * Matrix3x2::rotation_around(self.turn, about)
            * Matrix3x2::translation(away_x * self.lift * size, away_y * self.lift * size)
    }
}

impl HoverMove {
    pub fn movement(self) -> Option<Move> {
        match self {
            HoverMove::None => None,
            HoverMove::Jump => Some(Move::Jump),
            HoverMove::Rock => Some(Move::Rock),
            HoverMove::Swing => Some(Move::Swing),
            HoverMove::Squish => Some(Move::Squish),
        }
    }
}

impl LaunchEffect {
    /// The movement a click shows, for the effects that are one (the bounce and the glow pulse are
    /// drawn on their own).
    pub fn movement(self) -> Option<Move> {
        match self {
            LaunchEffect::Bounce | LaunchEffect::None | LaunchEffect::Glow => None,
            LaunchEffect::Jump => Some(Move::Jump),
            LaunchEffect::Rock => Some(Move::Rock),
            LaunchEffect::Swing => Some(Move::Swing),
            LaunchEffect::Squish => Some(Move::Squish),
            LaunchEffect::Spin => Some(Move::Spin),
            LaunchEffect::Flip => Some(Move::Flip),
            LaunchEffect::Zoom => Some(Move::ZoomAway),
        }
    }
}

/// How far past a pointed-at icon the chosen movements reach away from the screen's edge, in
/// icons: the window is that much deeper.
pub fn reach(settings: &DockSettings) -> f32 {
    [settings.hover_move.movement(), settings.launch_effect.movement()].into_iter().flatten().map(Move::reach).fold(0.0, f32::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Move; 7] = [Move::Jump, Move::Rock, Move::Swing, Move::Squish, Move::Spin, Move::Flip, Move::ZoomAway];
    const HOVER: [HoverMove; 5] = [HoverMove::None, HoverMove::Jump, HoverMove::Rock, HoverMove::Swing, HoverMove::Squish];
    const ICON: f32 = 64.0;

    /// Where a 64-pixel icon's corners are drawn, frame by frame on a 60 Hz screen.
    fn corners(what: Move, edge: Edge) -> Vec<[(f32, f32); 4]> {
        let frames = (what.lasts().as_secs_f32() * 60.0).ceil() as usize;
        (0..=frames)
            .map(|f| {
                let m = what.pose(f as f32 / frames as f32).matrix(edge, 100.0, 200.0, ICON);
                [(100.0, 200.0), (164.0, 200.0), (100.0, 264.0), (164.0, 264.0)].map(|(x, y)| (x * m.M11 + y * m.M21 + m.M31, x * m.M12 + y * m.M22 + m.M32))
            })
            .collect()
    }

    fn furthest(a: &[(f32, f32); 4], b: &[(f32, f32); 4]) -> f32 {
        a.iter().zip(b).map(|(p, q)| ((p.0 - q.0).powi(2) + (p.1 - q.1).powi(2)).sqrt()).fold(0.0, f32::max)
    }

    #[test]
    fn every_movement_starts_and_ends_at_rest_without_a_jolt() {
        for what in ALL {
            for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
                let path = corners(what, edge);
                let rest = [(100.0, 200.0), (164.0, 200.0), (100.0, 264.0), (164.0, 264.0)];
                assert!(furthest(&path[0], &rest) < 0.05, "{what:?} starts at rest");
                assert!(furthest(path.last().unwrap(), &rest) < 0.05, "{what:?} ends at rest");
                assert!(furthest(&path[1], &rest) < 1.0, "{what:?} on {edge:?} starts gently: {}", furthest(&path[1], &rest));
                assert!(furthest(&path[path.len() - 2], &rest) < 1.0, "{what:?} on {edge:?} ends gently: {}", furthest(&path[path.len() - 2], &rest));
            }
            assert_eq!(what.pose(-0.1), REST);
            assert_eq!(what.pose(1.0), REST);
        }
    }

    /// The pace that keeps the dock calm: how fast an icon's corners go, how far it leans, and how
    /// often it changes direction.
    #[test]
    fn no_movement_is_fast_or_wild() {
        for what in ALL {
            let hovers = HOVER.iter().any(|hover| hover.movement() == Some(what));
            let path = corners(what, Edge::Top);
            let fastest = path.windows(2).map(|pair| furthest(&pair[0], &pair[1])).fold(0.0, f32::max);
            let (most, seconds) = (if hovers { 2.0 } else { 7.5 }, what.lasts().as_secs_f32());
            assert!(fastest <= most, "{what:?}: {fastest:.1} pixels in a frame");
            assert!((0.6..=2.0).contains(&seconds), "{what:?} lasts {seconds} s");
            let poses: Vec<Pose> = (0..=600).map(|k| what.pose(k as f32 / 600.0)).collect();
            assert!(poses.iter().all(|pose| pose.lift <= 0.25 && (0.88..=1.12).contains(&pose.stretch)), "{what:?} goes too far");
            if hovers {
                assert!(poses.iter().all(|pose| pose.turn.abs() <= 10.0), "{what:?} leans too far");
            }
            // Full swings a second, by how often it passes its middle.
            let swings: Vec<f32> = poses.iter().map(|pose| if what == Move::Squish { pose.stretch - 1.0 } else { pose.turn }).filter(|v| v.abs() > 0.001).collect();
            let turns = swings.windows(2).filter(|pair| pair[0].signum() != pair[1].signum()).count();
            assert!(turns as f32 / 2.0 / seconds <= 1.7, "{what:?} swings {} times a second", turns as f32 / 2.0 / seconds);
        }
    }

    #[test]
    fn pointing_at_an_icon_never_spins_or_flips_it() {
        for hover in HOVER {
            assert!(!matches!(hover.movement(), Some(Move::Spin | Move::Flip | Move::ZoomAway)), "{hover:?}");
        }
        assert_eq!(LaunchEffect::Spin.movement(), Some(Move::Spin));
        assert_eq!(LaunchEffect::Flip.movement(), Some(Move::Flip));
    }

    #[test]
    fn a_jump_goes_away_from_whichever_edge_the_dock_is_on() {
        let top_left = |edge| {
            let m = Move::Jump.pose(0.36).matrix(edge, 0.0, 0.0, ICON);
            (m.M31 + ICON / 2.0 * m.M11 - ICON / 2.0, m.M32 + ICON / 2.0 * m.M22 - ICON / 2.0) // how far its middle went
        };
        assert!(top_left(Edge::Top).1 > 10.0 && top_left(Edge::Top).0.abs() < 0.1);
        assert!(top_left(Edge::Bottom).1 < -10.0);
        assert!(top_left(Edge::Left).0 > 10.0 && top_left(Edge::Left).1.abs() < 0.1);
        assert!(top_left(Edge::Right).0 < -10.0);
    }

    /// The window has room for all of it: nothing is cut off at its far side.
    #[test]
    fn a_movement_stays_within_the_reach_it_says() {
        for what in ALL {
            let mut far = corners(what, Edge::Top).into_iter().flatten().map(|(_, y)| y).fold(0.0, f32::max) - 264.0;
            for k in 0..100 {
                let p = k as f32 / 100.0;
                if let Some((size, _)) = what.pose(p).copy {
                    far = far.max((size - 1.0) / 2.0 * ICON);
                }
            }
            assert!(far <= what.reach() * ICON + 0.01, "{what:?} reaches {far:.1} pixels past the icon");
        }
        let settings = DockSettings { hover_move: HoverMove::Swing, launch_effect: LaunchEffect::Zoom, ..DockSettings::default() };
        assert_eq!(reach(&settings), 0.35, "the furthest of the two");
        assert_eq!(reach(&DockSettings::default()), 0.0);
    }

    #[test]
    fn part_of_a_movement_is_that_much_closer_to_rest() {
        let pose = Move::Swing.pose(0.12);
        assert!(pose.turn.abs() > 5.0);
        assert_eq!(pose.part(1.0), pose);
        assert_eq!(pose.part(0.0).turn, 0.0);
        assert!((pose.part(0.5).turn - pose.turn / 2.0).abs() < 1e-4);
    }
}
