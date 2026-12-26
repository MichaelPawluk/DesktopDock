//! Making the dock longer or shorter by dragging one of its ends. While it's held the panel
//! follows the pointer to the pixel; let go of, it settles on the nearest whole number of icons.
//! Pure arithmetic and time, so it can be unit-tested; the dock draws what `step` says.

use std::time::{Duration, Instant};

use crate::layout::{End, Plan, Pose, Rest};
use crate::motion::ease_out;

/// Settling on whole icons once let go of.
const SETTLE: Duration = Duration::from_millis(200);
/// The arrows coming out (or going, with every icon showing), and the icons back at their own size.
const OPEN: Duration = Duration::from_millis(140);
/// Moved less than this, at 100%, it was only a press.
const DEAD_ZONE: f32 = 2.0;

/// A value on its way to another: quickly at first, then easing in.
#[derive(Clone, Copy, Debug)]
struct Glide {
    from: f32,
    to: f32,
    since: Option<Instant>,
    lasts: Duration,
}

impl Glide {
    fn at(value: f32) -> Self {
        Glide { from: value, to: value, since: None, lasts: Duration::ZERO }
    }

    fn value(&self, now: Instant) -> f32 {
        let Some(since) = self.since else { return self.to };
        let t = now.duration_since(since).as_secs_f32() / self.lasts.as_secs_f32();
        if t >= 1.0 { self.to } else { self.from + (self.to - self.from) * ease_out(t) }
    }

    fn go(&mut self, to: f32, now: Instant, lasts: Duration) {
        if to == self.to {
            return; // there, or on its way
        }
        let from = self.value(now);
        *self = Glide { from, to, since: (!lasts.is_zero() && from != to).then_some(now), lasts };
    }

    /// Its value now; once it's there it stops moving.
    fn step(&mut self, now: Instant) -> f32 {
        if self.since.is_some_and(|since| now.duration_since(since) >= self.lasts) {
            self.since = None;
        }
        self.value(now)
    }
}

/// An end of the dock being dragged, and settling after that.
#[derive(Clone, Debug)]
pub struct Resize {
    pub end: End,
    /// Where the pointer took hold of it, along the screen's edge.
    held_at: f32,
    dead_zone: f32,
    /// The panel's length then, how far along its icons were, and how far along the last of them
    /// in view ended: dragging the far end keeps the first icon where it is, the near one the last.
    len: f32,
    first: f32,
    last: f32,
    /// The arrows' room, and everything on the dock end to end.
    arrows: f32,
    total: f32,
    rests: Vec<Rest>,
    /// The one it would settle on where it was taken hold of, and now (once it has moved).
    began: usize,
    picked: Option<usize>,
    shown: Shown,
    /// Windows' "Animation effects" are off: nothing glides.
    still: bool,
}

#[derive(Clone, Copy, Debug)]
struct Shown {
    len: Glide,
    arrows: Glide,
    shrunk: Glide,
    offset: Glide,
}

impl Resize {
    /// Takes hold of `end` with the pointer `along` the edge, the dock now as `pose` and its icons
    /// scrolled `offset`. None when there's only one length it can have.
    pub fn new(plan: &Plan, end: End, along: f32, pose: Pose, offset: f32, still: bool, scale: f32) -> Option<Self> {
        let rests = plan.rests();
        if rests.len() < 2 {
            return None;
        }
        let (view, total) = plan.view_and_total(pose.len);
        let scrolls = pose.arrows > 0.5;
        let shown = Shown { len: Glide::at(pose.len), arrows: Glide::at(pose.arrows), shrunk: Glide::at(pose.shrunk), offset: Glide::at(offset) };
        let mut taken = Resize {
            end,
            held_at: along,
            dead_zone: DEAD_ZONE * scale,
            len: pose.len,
            first: if scrolls { offset } else { 0.0 },
            last: if scrolls { offset + view } else { total },
            arrows: pose.len - view,
            total,
            rests,
            began: 0,
            picked: None,
            shown,
            still,
        };
        taken.began = taken.nearest(pose.len);
        Some(taken)
    }

    /// The length it would settle on from `len`.
    fn nearest(&self, len: f32) -> usize {
        let off = |k: &usize| (self.rests[*k].len - len).abs();
        (0..self.rests.len()).min_by(|a, b| off(a).total_cmp(&off(b))).unwrap_or(0)
    }

    /// How far along the icons are with the panel `len` long.
    fn offset_at(&self, len: f32) -> f32 {
        let view = len - self.arrows;
        let furthest = (self.total - view).max(0.0);
        match self.end {
            End::Far => self.first.clamp(0.0, furthest),
            End::Near => (self.last - view).clamp(0.0, furthest),
        }
    }

    /// The pointer has moved to `along`. The dock is centred: both ends move, so the panel changes
    /// by twice as much as the pointer moved. Whether it would now settle on another length.
    pub fn pull(&mut self, along: f32, now: Instant) -> bool {
        let moved = along - self.held_at;
        if self.picked.is_none() && moved.abs() < self.dead_zone {
            return false;
        }
        let outward = if self.end == End::Far { moved } else { -moved };
        let (shortest, longest) = (self.rests[0].len, self.rests[self.rests.len() - 1].len);
        let len = (self.len + 2.0 * outward).clamp(shortest.min(longest), longest).round();
        let pick = self.nearest(len);
        let rest = self.rests[pick];
        let changed = self.picked != Some(pick);
        self.picked = Some(pick);
        let lasts = if self.still { Duration::ZERO } else { OPEN };
        self.shown.arrows.go(if rest.arrows { 1.0 } else { 0.0 }, now, lasts);
        self.shown.shrunk.go(0.0, now, lasts);
        self.shown.len.go(len, now, Duration::ZERO);
        self.shown.offset.go(if rest.arrows { self.offset_at(len) } else { 0.0 }, now, Duration::ZERO);
        changed
    }

    /// What it would settle on now; None until it has moved.
    pub fn picked(&self) -> Option<Rest> {
        self.picked.map(|k| self.rests[k])
    }

    /// It would settle on another length than the one it had.
    pub fn changed(&self) -> bool {
        self.picked.is_some_and(|pick| pick != self.began)
    }

    /// How far along the icons should be once it has settled: on `rest`, or back as it was.
    pub fn settled_offset(&self, rest: Option<Rest>) -> f32 {
        match rest {
            Some(rest) if rest.arrows => self.offset_at(rest.len),
            Some(_) => 0.0,
            None => self.first,
        }
    }

    /// Let go of: glides to `pose`, its icons `offset` along.
    pub fn settle(&mut self, pose: Pose, offset: f32, now: Instant) {
        let lasts = if self.still { Duration::ZERO } else { SETTLE };
        self.shown.len.go(pose.len, now, lasts);
        self.shown.arrows.go(pose.arrows, now, lasts);
        self.shown.shrunk.go(pose.shrunk, now, lasts);
        self.shown.offset.go(offset, now, lasts);
    }

    /// The dock as it is now, and how far along its icons are.
    pub fn step(&mut self, now: Instant) -> (Pose, f32) {
        let s = &mut self.shown;
        (Pose { len: s.len.step(now), arrows: s.arrows.step(now), shrunk: s.shrunk.step(now) }, s.offset.step(now))
    }

    /// Something is still on its way.
    pub fn moving(&self) -> bool {
        let s = &self.shown;
        [s.len, s.arrows, s.shrunk, s.offset].iter().any(|glide| glide.since.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{DockSettings, Overflow};
    use crate::layout::{Arrow, Layout};

    const SCREEN: i32 = 1920;
    const ROOM: Option<f32> = Some(1904.0);

    fn settings(icons_at_a_time: u32) -> DockSettings {
        DockSettings { icons_at_a_time, ..DockSettings::default() }
    }

    /// `end` taken hold of on a dock at rest, scrolled `offset`.
    fn hold(settings: &DockSettings, items: &[bool], end: End, offset: f32) -> Resize {
        let plan = Plan::new(settings, items, 96, ROOM);
        Resize::new(&plan, end, 1000.0, plan.at_rest(), offset, false, 1.0).expect("there are lengths to choose between")
    }

    fn after(now: Instant, ms: u64) -> Instant {
        now + Duration::from_millis(ms)
    }

    /// The dock as drawn at `now`.
    fn drawn(resize: &mut Resize, settings: &DockSettings, items: &[bool], now: Instant) -> Layout {
        let (pose, offset) = resize.step(now);
        let mut layout = Plan::new(settings, items, 96, ROOM).lay_out(pose, Some(SCREEN));
        layout.set_offset(offset);
        layout
    }

    #[test]
    fn a_press_that_doesnt_move_changes_nothing() {
        let (s, now) = (settings(10), Instant::now());
        let mut held = hold(&s, &[false; 50], End::Far, 0.0);
        assert!(!held.pull(1000.0, now) && !held.pull(1001.0, now) && !held.pull(999.0, now));
        assert_eq!((held.picked(), held.changed(), held.moving()), (None, false, false));
        assert_eq!(held.step(now).0, Plan::new(&s, &[false; 50], 96, ROOM).at_rest());
    }

    #[test]
    fn the_panel_follows_the_pointer_and_settles_on_whole_icons() {
        let (s, items, now) = (settings(10), [false; 50], Instant::now());
        let mut held = hold(&s, &items, End::Far, 0.0);
        let began = held.step(now).0.len;
        assert!(held.pull(1050.0, now), "another number of icons");
        assert_eq!(held.step(now).0.len, began + 100.0, "both ends move: twice the pointer's way, at once");
        let rest = held.picked().unwrap();
        assert_eq!(rest.icons, 12, "100 px is an icon and a half and a bit: the nearest is two more");
        // Let go of: it glides to that length, and is there after a moment.
        let wide = settings(rest.icons);
        let target = Plan::new(&wide, &items, 96, ROOM).at_rest();
        assert_eq!(target.len, rest.len, "the length the setting gives");
        held.settle(target, held.settled_offset(Some(rest)), now);
        let halfway = held.step(after(now, 60)).0.len;
        assert!(halfway > began + 100.0 && halfway < target.len, "on its way: {halfway}");
        assert!(held.moving());
        assert_eq!(held.step(after(now, 200)).0, target);
        assert!(!held.moving(), "and still");
    }

    #[test]
    fn the_far_end_keeps_the_first_icon_and_the_near_end_the_last() {
        let (s, items, now) = (settings(10), [false; 50], Instant::now());
        let pitch = 63.0;
        // Icons 20 to 29 in view.
        let mut far = hold(&s, &items, End::Far, 20.0 * pitch);
        far.pull(1000.0 - 63.0, now); // two icons shorter
        let shown = drawn(&mut far, &s, &items, now);
        assert_eq!(shown.whole_in_view(), (20..28).collect::<Vec<_>>());
        let mut near = hold(&s, &items, End::Near, 20.0 * pitch);
        near.pull(1000.0 + 63.0, now);
        let shown = drawn(&mut near, &s, &items, now);
        assert_eq!(shown.whole_in_view(), (22..30).collect::<Vec<_>>());
        // At the very end there's nothing more to come in on that side: they come in at the other.
        let mut end = hold(&s, &items, End::Far, 40.0 * pitch);
        end.pull(1000.0 + 63.0, now);
        let shown = drawn(&mut end, &s, &items, now);
        assert_eq!(shown.whole_in_view(), (38..50).collect::<Vec<_>>());
    }

    #[test]
    fn dragged_all_the_way_out_every_icon_shows_again() {
        let (s, items, now) = (settings(10), [false; 12], Instant::now());
        let mut held = hold(&s, &items, End::Far, 0.0);
        held.pull(1400.0, now);
        let rest = held.picked().unwrap();
        assert_eq!((rest.icons, rest.arrows), (0, false), "as many as fit: all of them, no arrows");
        let shown = drawn(&mut held, &s, &items, after(now, 140));
        assert_eq!(shown.whole_in_view().len(), 12);
        assert_eq!(shown.geo.panel_w, compute_all(&items), "as long as a dock showing them all, and no longer");
        // And in to the fewest, however far the pointer goes.
        held.pull(-4000.0, now);
        assert_eq!(held.picked().unwrap().icons, 3);
        assert_eq!(drawn(&mut held, &s, &items, after(now, 140)).whole_in_view().len(), 3);
    }

    fn compute_all(items: &[bool]) -> f32 {
        crate::layout::compute(&settings(0), items, 96, ROOM).geo.panel_w
    }

    #[test]
    fn an_end_dragged_on_a_dock_that_doesnt_fit_offers_as_many_as_do() {
        for overflow in [Overflow::Shrink, Overflow::Scroll] {
            let s = DockSettings { overflow, ..settings(0) };
            let (items, now) = ([false; 60], Instant::now());
            let mut held = hold(&s, &items, End::Far, 0.0);
            assert_eq!(held.step(now).0.shrunk, if overflow == Overflow::Shrink { 1.0 } else { 0.0 });
            held.pull(1000.0 - 300.0, now);
            let shown = drawn(&mut held, &s, &items, after(now, 140));
            assert_eq!(shown.geo.icon, 53.0, "{overflow:?}: the icons at their own size");
            let rest = held.picked().unwrap();
            assert!(rest.arrows && (3..29).contains(&rest.icons), "{overflow:?}: {rest:?}");
            held.pull(1000.0, now);
            assert_eq!(held.picked().unwrap().icons, 0, "{overflow:?}: back out, as many as fit");
            assert!(!held.changed(), "{overflow:?}: as it was");
        }
    }

    #[test]
    fn settling_lands_exactly_where_the_dock_then_rests() {
        // The panel and the icons are on the same pixels of the screen before and after the window
        // goes back to its own size, on every scale and with odd lengths too.
        for dpi in [96, 120, 144, 168, 192] {
            for icons in 3..12 {
                let (s, items) = (settings(icons), {
                    let mut items = vec![false; 25];
                    items[4] = true;
                    items
                });
                let plan = Plan::new(&s, &items, dpi, Some(1905.0));
                let wide = plan.lay_out(plan.at_rest(), Some(1921));
                let own = plan.lay_out(plan.at_rest(), None);
                for (a, b) in [(wide.geo.panel_left, own.geo.panel_left), (wide.geo.origin, own.geo.origin)] {
                    assert_eq!(wide.window_x(7, 1928) as f32 + a, own.window_x(7, 1928) as f32 + b, "{dpi} dpi, {icons} at a time");
                }
                assert_eq!((wide.geo.panel_w, wide.geo.panel_h, wide.geo.win_h), (own.geo.panel_w, own.geo.panel_h, own.geo.win_h));
                assert_eq!(wide.slots, own.slots);
            }
        }
    }

    #[test]
    fn without_animations_it_is_there_at_once() {
        let (s, items, now) = (settings(10), [false; 50], Instant::now());
        let plan = Plan::new(&s, &items, 96, ROOM);
        let mut held = Resize::new(&plan, End::Near, 500.0, plan.at_rest(), 0.0, true, 1.0).unwrap();
        held.pull(440.0, now);
        let rest = held.picked().unwrap();
        assert_eq!(rest.icons, 12);
        held.settle(Plan::new(&settings(12), &items, 96, ROOM).at_rest(), held.settled_offset(Some(rest)), now);
        assert!(!held.moving());
        assert_eq!(held.step(now).0.len, rest.len);
    }

    #[test]
    fn too_few_icons_leave_nothing_to_choose() {
        let s = settings(0);
        for count in 0..4 {
            let items = vec![false; count];
            let plan = Plan::new(&s, &items, 96, ROOM);
            assert_eq!(plan.rests().len(), 1, "{count} icons");
            assert!(Resize::new(&plan, End::Far, 0.0, plan.at_rest(), 0.0, false, 1.0).is_none(), "{count} icons");
        }
    }

    #[test]
    fn let_go_of_the_icons_rest_on_a_whole_one() {
        let (items, now) = ([false; 50], Instant::now());
        for (end, along) in [(End::Far, 1017.0), (End::Near, 1017.0), (End::Far, 955.0), (End::Near, 955.0)] {
            let s = settings(10);
            let mut held = hold(&s, &items, end, 63.0 * 15.0);
            held.pull(along, now);
            let rest = held.picked().unwrap();
            let chosen = settings(rest.icons);
            let layout = Plan::new(&chosen, &items, 96, ROOM).lay_out(Plan::new(&chosen, &items, 96, ROOM).at_rest(), None);
            let offset = layout.nearest(held.settled_offset(Some(rest)));
            assert_eq!(offset % 63.0, 0.0, "{end:?} at {along}");
            assert!(layout.can_scroll(Arrow::Back, offset) && layout.can_scroll(Arrow::Forward, offset));
        }
    }
}
