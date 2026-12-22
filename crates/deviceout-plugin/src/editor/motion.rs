#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Ease {
    Out,
    In,
}

impl Ease {
    fn at(self, t: f32) -> f32 {
        match self {
            Self::Out => 1.0 - (1.0 - t).powi(3),
            Self::In => t.powi(3),
        }
    }
}

pub(super) trait Mix: Copy {
    fn mix(self, to: Self, t: f32) -> Self;
}

impl Mix for f32 {
    fn mix(self, to: Self, t: f32) -> Self {
        self + (to - self) * t
    }
}

impl<const N: usize> Mix for [f32; N] {
    fn mix(self, to: Self, t: f32) -> Self {
        std::array::from_fn(|i| self[i].mix(to[i], t))
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Clock {
    pub now_s: f64,
    pub dt_ms: f32,
    pub reduced: bool,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Tween<T> {
    from: T,
    to: T,
    start_s: f64,
    ms: f32,
    ease: Ease,
}

impl<T: Mix + PartialEq> Tween<T> {
    pub(super) fn still(value: T) -> Self {
        Self {
            from: value,
            to: value,
            start_s: 0.0,
            ms: 0.0,
            ease: Ease::Out,
        }
    }

    pub(super) fn starting(from: T, to: T, clock: Clock, ms: f32, ease: Ease) -> Self {
        Self {
            from: if clock.reduced { to } else { from },
            to,
            start_s: clock.now_s,
            ms,
            ease,
        }
    }

    pub(super) fn go(&mut self, to: T, clock: Clock, ms: f32, ease: Ease) {
        if self.to != to {
            *self = Self::starting(self.at(clock), to, clock, ms, ease);
        }
    }

    pub(super) fn at(&self, clock: Clock) -> T {
        if self.done(clock) {
            return self.to;
        }
        let t = (clock.now_s - self.start_s) as f32 * 1.0e3 / self.ms;
        self.from.mix(self.to, self.ease.at(t.clamp(0.0, 1.0)))
    }

    pub(super) fn done(&self, clock: Clock) -> bool {
        clock.reduced || (clock.now_s - self.start_s) * 1.0e3 >= f64::from(self.ms)
    }
}

pub(super) fn follow(value: &mut f32, target: f32, clock: Clock, tau_ms: f32) {
    if clock.reduced {
        *value = target;
        return;
    }
    *value += (target - *value) * (1.0 - (-clock.dt_ms / tau_ms).exp());
    if (target - *value).abs() < 1.0e-3 {
        *value = target;
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Pose {
    pub alpha: f32,
    pub shift: f32,
    pub scale: f32,
}

impl Pose {
    pub(super) const REST: Self = Self::new(1.0, 0.0, 1.0);

    pub(super) const fn new(alpha: f32, shift: f32, scale: f32) -> Self {
        Self {
            alpha,
            shift,
            scale,
        }
    }
}

impl Mix for Pose {
    fn mix(self, to: Self, t: f32) -> Self {
        Self {
            alpha: self.alpha.mix(to.alpha, t),
            shift: self.shift.mix(to.shift, t),
            scale: self.scale.mix(to.scale, t),
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Entrance {
    pub from: Pose,
    pub away: Pose,
    pub in_ms: f32,
    pub out_ms: f32,
}

#[derive(Debug)]
pub(super) struct Layer<K> {
    entrance: Entrance,
    live: Option<(K, Tween<Pose>)>,
    leaving: Vec<(K, Tween<Pose>)>,
}

impl<K: Clone> Layer<K> {
    pub(super) fn new(entrance: Entrance) -> Self {
        Self {
            entrance,
            live: None,
            leaving: Vec::new(),
        }
    }

    pub(super) fn live(&self) -> Option<&K> {
        self.live.as_ref().map(|(key, _)| key)
    }

    pub(super) fn live_mut(&mut self) -> Option<&mut K> {
        self.live.as_mut().map(|(key, _)| key)
    }

    pub(super) fn open(&mut self, key: K, clock: Clock, same: impl Fn(&K, &K) -> bool) {
        if self.live().is_some_and(|live| same(live, &key)) {
            return;
        }
        self.close(clock);
        let returning = self.leaving.iter().position(|(old, _)| same(old, &key));
        let from = returning.map_or(self.entrance.from, |i| self.leaving.remove(i).1.at(clock));
        let pose = Tween::starting(from, Pose::REST, clock, self.entrance.in_ms, Ease::Out);
        self.live = Some((key, pose));
    }

    pub(super) fn close(&mut self, clock: Clock) {
        if let Some((key, mut pose)) = self.live.take() {
            pose.go(self.entrance.away, clock, self.entrance.out_ms, Ease::In);
            self.leaving.push((key, pose));
        }
    }

    pub(super) fn visible(&mut self, clock: Clock) -> Vec<(K, Pose, bool)> {
        self.leaving.retain(|(_, pose)| !pose.done(clock));
        let leaving = self.leaving.iter().map(|entry| (entry, false));
        let live = self.live.iter().map(|entry| (entry, true));
        leaving
            .chain(live)
            .map(|((key, pose), live)| (key.clone(), pose.at(clock), live))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clock(ms: f64) -> Clock {
        Clock {
            now_s: ms / 1.0e3,
            dt_ms: 15.0,
            reduced: false,
        }
    }

    const MENU: Entrance = Entrance {
        from: Pose::new(0.0, 6.0, 0.97),
        away: Pose::new(0.0, 4.0, 0.98),
        in_ms: 160.0,
        out_ms: 100.0,
    };

    #[test]
    fn a_reversed_animation_goes_on_from_where_it_was() {
        let mut hover = Tween::still(0.0f32);
        hover.go(1.0, clock(1_000.0), 100.0, Ease::Out);
        let before = hover.at(clock(1_040.0));
        assert!((0.1..0.9).contains(&before), "{before}");

        hover.go(0.0, clock(1_040.0), 100.0, Ease::Out);
        assert_eq!(hover.at(clock(1_040.0)), before);
        assert_eq!(hover.at(clock(1_140.0)), 0.0);
    }

    #[test]
    fn a_menu_reopened_while_leaving_does_not_jump() {
        let mut layer = Layer::new(MENU);
        layer.open("dev", clock(0.0), |a, b| a == b);
        layer.close(clock(500.0));
        let leaving = layer.visible(clock(550.0))[0].1;
        assert!(leaving.alpha < 1.0 && leaving.alpha > 0.0);

        layer.open("dev", clock(550.0), |a, b| a == b);
        let visible = layer.visible(clock(550.0));
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].1, leaving);
    }

    #[test]
    fn a_closed_layer_keeps_painting_until_it_is_gone() {
        let mut layer = Layer::new(MENU);
        layer.open("dev", clock(0.0), |a, b| a == b);
        layer.close(clock(500.0));
        assert!(layer.live().is_none());
        assert_eq!(layer.visible(clock(599.0)).len(), 1);
        assert!(layer.visible(clock(601.0)).is_empty());
    }

    #[test]
    fn reduced_motion_lands_at_once() {
        let still = Clock {
            reduced: true,
            ..clock(0.0)
        };
        let mut hover = Tween::still(0.0f32);
        hover.go(1.0, still, 100.0, Ease::Out);
        assert_eq!(hover.at(still), 1.0);

        let mut level = 0.0;
        follow(&mut level, 1.0, still, 250.0);
        assert_eq!(level, 1.0);
    }
}
