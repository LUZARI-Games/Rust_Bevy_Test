use crate::sim::{floor, Layout, Player};
use bevy::prelude::*;
use std::fmt::Write;

pub const PATROL: u8 = 0;
pub const SEARCH: u8 = 1;
pub const STOP: u8 = 2;
pub const ARREST: u8 = 3;
pub const FIRE: u8 = 4;
pub const DEAD: u8 = 5;
pub const FINAL_WARNING: u8 = 6;
const CHALLENGE_TIME: f32 = 3.;
const FINAL_TIME: f32 = 2.5;
const MOVEMENT_TOLERANCE: f32 = 0.65;
pub const MAG: [u8; 2] = [30, 12];
pub const DAMAGE: [i32; 2] = [25, 50];
pub const RATE: [f32; 2] = [0.095, 0.26];
pub const RELOAD: [f32; 2] = [1.65, 1.15];
const ROUTES: [[f32; 4]; 5] = [
    [-1.25, 3., 1.35, 3.],
    [-4.55, 7.4, -4.55, 0.],
    [4.55, 0., 4.55, 7.4],
    [-1.4, -5.7, -1.4, -1.6],
    [2.5, -8.6, -3.6, -8.6],
];
#[derive(Clone, Copy, Debug, Default)]
pub struct Guard {
    pub pos: Vec3,
    pub yaw: f32,
    pub hp: i32,
    pub state: u8,
    pub flash: f32,
    pub fall: f32,
    pub hurt: f32,
    pub stride: f32,
    goal: Vec3,
    back: bool,
    clock: f32,
    pub target: usize,
    hold: Vec3,
    motion: f32,
    way: Vec3,
    repath: f32,
    shots: u32,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Shot {
    pub id: u32,
    pub weapon: usize,
    pub yaw: f32,
    pub pitch: f32,
}
#[derive(Clone, Debug)]
pub struct Arena {
    pub guards: [Guard; 5],
    pub hp: [i32; 2],
    pub end: u8,
    pub hits: [u32; 2],
    pub feedback: [u8; 2],
    seen: [u32; 2],
    hostile: [bool; 2],
    delay: [f32; 2],
    pub remote: Shot,
}
fn at(x: f32, z: f32) -> Vec3 {
    Vec3::new(x, 0., z)
}
pub fn feet(p: Player) -> Vec3 {
    Vec3::new(p.x, p.y, p.z)
}
fn forward(y: f32) -> Vec3 {
    at(-y.sin(), -y.cos())
}
fn yaw(v: Vec3) -> f32 {
    (-v.x).atan2(-v.z)
}
impl Default for Arena {
    fn default() -> Self {
        Self {
            guards: ROUTES.map(|[x, z, a, b]| {
                let pos = at(x, z);
                let goal = at(a, b);
                Guard {
                    pos,
                    goal,
                    hp: 100,
                    yaw: yaw(goal - pos),
                    ..default()
                }
            }),
            hp: [100; 2],
            end: 0,
            hits: [0; 2],
            feedback: [0; 2],
            seen: [0; 2],
            hostile: [false; 2],
            delay: [0.; 2],
            remote: default(),
        }
    }
}
// Distance to the first face along a ray. Parallel rays outside a slab miss.
fn ray(o: Vec3, d: Vec3, c: Vec3, half: Vec3) -> f32 {
    let mut lo = 0.0_f32;
    let mut hi = 80.0_f32;
    for k in 0..3 {
        let v = c[k] - o[k];
        if d[k].abs() < 1e-6 {
            if v.abs() > half[k] {
                return f32::INFINITY;
            }
            continue;
        }
        let a = (v - half[k]) / d[k];
        let b = (v + half[k]) / d[k];
        lo = lo.max(a.min(b));
        hi = hi.min(a.max(b));
    }
    if lo <= hi {
        lo
    } else {
        f32::INFINITY
    }
}
pub fn cover(o: Vec3, d: Vec3, cfg: &Layout, open: bool) -> f32 {
    let mut dist = 60.0_f32;
    let mut test = |p: Vec3, h: Vec3| dist = dist.min(ray(o, d, p, h));
    for [x, z, w, l, h] in cfg.boxes {
        test(Vec3::new(x, h / 2., z), Vec3::new(w, h, l) * 0.5)
    }
    for s in [-1., 1.] {
        test(Vec3::new(s * 7., 1., -6.5), Vec3::new(2., 1., 3.5));
        test(Vec3::new(s * 6.25, 3.5, -10.5), Vec3::new(3.75, 3.5, 0.3));
        test(at(s * 10.15, 0.), Vec3::new(0.15, 8., 14.));
        test(at(0., s * 14.15), Vec3::new(10., 8., 0.15));
    }
    test(Vec3::new(0., -0.1, 0.), Vec3::new(10., 0.1, 14.));
    test(Vec3::new(0., 5.5, -10.5), Vec3::new(2.5, 1.5, 0.3));
    if !open {
        test(Vec3::new(0., 2., -10.5), Vec3::new(2.5, 2., 0.2))
    }
    let rot = Quat::from_rotation_x(-0.25f32.atan());
    for x in [-7., 7.] {
        dist = dist.min(ray(
            rot * (o - Vec3::new(x, 0.94, 1.)),
            rot * d,
            Vec3::ZERO,
            Vec3::new(2., 0.058, 4.123),
        ));
    }
    dist
}
fn sees(a: Vec3, b: Vec3, c: &Layout, open: bool) -> bool {
    let v = b - a;
    cover(a, v.normalize_or_zero(), c, open) + 0.01 >= v.length()
}
fn free(p: Vec3, c: &Layout) -> bool {
    p.x.abs() < 9.5
        && p.z.abs() < 13.5
        && (p.z + 10.5).abs() > 0.63
        && !c.boxes.iter().any(|&[x, z, w, d, _]| {
            (p.x - x).abs() < w * 0.5 + 0.29 && (p.z - z).abs() < d * 0.5 + 0.29
        })
}
fn walkable(a: Vec3, b: Vec3, c: &Layout) -> bool {
    let count = (a.distance(b) * 6.).ceil().max(1.) as usize;
    let mut h = floor(a.x, a.z);
    for i in 1..=count {
        let p = a.lerp(b, i as f32 / count as f32);
        let y = floor(p.x, p.z);
        if !free(p, c) || (y - h).abs() > 0.09 {
            return false;
        }
        h = y;
    }
    true
}
// Search only when the direct path is blocked. Cells are half a metre apart.
fn waypoint(a: Vec3, b: Vec3, c: &Layout) -> Vec3 {
    if walkable(a, b, c) {
        return b;
    }
    const W: usize = 39;
    const N: usize = W * 55;
    let point = |i: usize| at((i % W) as f32 * 0.5 - 9.5, (i / W) as f32 * 0.5 - 13.5);
    let mut prev = [usize::MAX; N];
    let mut q = std::collections::VecDeque::new();
    let mut best = 0;
    let mut score = f32::INFINITY;
    for i in 0..N {
        let p = point(i);
        if p.distance_squared(a) < 0.42 && walkable(a, p, c) {
            prev[i] = i;
            q.push_back(i);
        }
    }
    while let Some(i) = q.pop_front() {
        let p = point(i);
        let cost = p.distance_squared(b);
        if cost < score {
            best = i;
            score = cost;
            if cost < 0.08 {
                break;
            }
        }
        for j in [i - 1, i + 1, i - W, i + W] {
            if prev[j] == usize::MAX && walkable(p, point(j), c) {
                prev[j] = i;
                q.push_back(j);
            }
        }
    }
    if !score.is_finite() {
        return a;
    }
    while best != prev[best] && !walkable(a, point(best), c) {
        best = prev[best]
    }
    point(best)
}
impl Guard {
    fn set(&mut self, state: u8, time: f32) {
        self.state = state;
        self.clock = time;
        self.repath = 0.;
    }
    fn go(&mut self, dest: Vec3, speed: f32, dt: f32, c: &Layout) {
        let a = at(self.pos.x, self.pos.z);
        let b = at(dest.x, dest.z);
        self.repath -= dt;
        if self.repath <= 0. || a.distance(self.way) < 0.07 {
            self.way = waypoint(a, b, c);
            self.repath = 0.45
        }
        let v = self.way - a;
        if v.length() < 0.005 {
            return;
        }
        self.yaw = yaw(v);
        let next = a + v.clamp_length_max(speed * dt);
        if walkable(a, next, c) {
            self.pos = next + Vec3::Y * floor(next.x, next.z);
            self.stride += a.distance(next) * 6.;
        }
    }
}
impl Arena {
    pub fn shoot(&mut self, id: usize, p: Player, s: Shot, c: &Layout, open: bool) {
        if self.end != 0 || s.id == self.seen[id] || s.weapon > 1 || self.delay[id] > 0.025 {
            return;
        }
        self.seen[id] = s.id;
        self.hostile[id] = true;
        self.delay[id] = RATE[s.weapon];
        let o = feet(p) + Vec3::Y * p.eye_height();
        let d = Quat::from_euler(EulerRot::YXZ, s.yaw, s.pitch, 0.) * Vec3::NEG_Z;
        let mut nearest = cover(o, d, c, open);
        let mut hit = None;
        for (i, g) in self.guards.iter_mut().enumerate() {
            if g.hp <= 0 {
                continue;
            }
            let eye = g.pos + Vec3::Y * 1.63;
            if eye.distance(o) < 24. {
                g.target = id;
                if sees(eye, o, c, open)
                    && (g.state >= STOP || forward(g.yaw).dot((o - eye).normalize_or_zero()) > 0.3)
                {
                    if g.state != FIRE {
                        g.set(FIRE, 0.35)
                    }
                } else if g.state != FIRE {
                    g.goal = feet(p);
                    g.set(SEARCH, 8.);
                }
            }
            let r = Quat::from_rotation_y(-g.yaw);
            for (head, y, w, h, l) in [
                (true, 1.64, 0.16, 0.19, 0.16),
                (false, 1.13, 0.32, 0.32, 0.18),
                (false, 0.41, 0.225, 0.41, 0.16),
            ] {
                let t = ray(r * (o - g.pos), r * d, Vec3::Y * y, Vec3::new(w, h, l));
                if t < nearest {
                    nearest = t;
                    hit = Some((i, head))
                }
            }
        }
        if let Some((i, head)) = hit {
            let g = &mut self.guards[i];
            g.hp -= DAMAGE[s.weapon] * if head { 2 } else { 1 };
            g.hurt = 0.13;
            g.target = id;

            if g.hp <= 0 {
                g.set(DEAD, 0.)
            } else if g.state != FIRE {
                g.set(FIRE, 0.4)
            }
            self.hits[id] = s.id;
            self.feedback[id] = 1 + head as u8 + 2 * (g.hp <= 0) as u8;
        }
    }
    pub fn step(&mut self, players: [Option<Player>; 2], dt: f32, c: &Layout, open: bool) {
        for delay in &mut self.delay {
            *delay = (*delay - dt).max(0.)
        }
        for (i, g) in self.guards.iter_mut().enumerate() {
            g.flash = (g.flash - dt).max(0.);
            g.hurt = (g.hurt - dt).max(0.);
            if g.hp <= 0 {
                g.fall = (g.fall + dt * 1.65).min(1.);
                continue;
            }
            if self.end != 0 {
                continue;
            }
            g.clock -= dt;
            let eye = g.pos + Vec3::Y * 1.62;
            let visible = |p: Player| {
                let v = feet(p) + Vec3::Y * (p.eye_height() - 0.08) - eye;
                let range = if g.state == PATROL { 10.5 } else { 24. };
                v.length() < range
                    && (g.state >= STOP
                        || v.length() < 1.8
                        || forward(g.yaw).dot(v.normalize_or_zero()) > 0.42)
                    && sees(eye, eye + v, c, open)
            };
            let target = [g.target, 1 - g.target]
                .into_iter()
                .find(|&k| players[k].is_some_and(visible));
            if let Some(k) = target {
                let p = feet(players[k].unwrap());
                if self.hostile[k]
                    && g.target == k
                    && matches!(g.state, STOP | ARREST | FINAL_WARNING)
                {
                    g.set(FIRE, 0.42);
                }
                let v = p - g.pos;
                if g.state <= SEARCH || g.target != k {
                    g.target = k;
                    g.hold = p;
                    if self.hostile[k] {
                        g.set(FIRE, 0.45)
                    } else {
                        g.motion = 0.;
                        g.set(STOP, CHALLENGE_TIME)
                    }
                }
                g.goal = p;
                g.yaw = yaw(v);
                // Only recent movement counts. The player can stop at any point
                // during the challenge, even after initially running past a guard.
                if matches!(g.state, STOP | FINAL_WARNING) {
                    if p.distance(g.hold) > 0.18 {
                        g.hold = p;
                        g.motion = 0.48;
                    } else {
                        g.motion = (g.motion - dt).max(0.);
                    }
                    if g.clock <= 0. {
                        g.hold = p;
                        if g.motion <= 0. {
                            g.set(ARREST, 2.);
                        } else if g.state == STOP {
                            g.set(FINAL_WARNING, FINAL_TIME);
                        } else {
                            self.hostile[k] = true;
                            g.set(FIRE, 0.65);
                        }
                    }
                }
                if g.state == ARREST {
                    if p.distance(g.hold) > MOVEMENT_TOLERANCE {
                        g.hold = p;
                        g.motion = 0.48;
                        g.set(FINAL_WARNING, FINAL_TIME);
                    } else if v.length() < 1.45 && g.clock <= 0. {
                        self.end = 2;
                    } else if v.length() >= 1.45 {
                        g.go(p, 1.55, dt, c);
                    }
                }
                if g.state == FIRE && g.clock <= 0. {
                    g.flash = 0.09;
                    g.shots += 1;
                    g.clock = 1.15 + i as f32 * 0.095;
                    let moving = p.distance(g.hold) > 0.8;
                    g.hold = p;
                    if !moving || g.shots % 3 != 1 {
                        self.hp[k] = (self.hp[k] - 10).max(0);
                        if self.hp[k] == 0 {
                            self.end = 1
                        }
                    }
                }
            } else {
                if g.state >= STOP {
                    // Breaking line of sight alone is not a reason to fire.
                    g.set(SEARCH, 7.)
                }
                if g.state == SEARCH {
                    if g.clock <= 0. {
                        g.set(PATROL, 0.);
                        g.goal = at(ROUTES[i][0], ROUTES[i][1]);
                        g.back = true
                    } else if g.pos.distance(g.goal) > 0.55 {
                        g.go(g.goal, 2.45, dt, c)
                    } else {
                        g.yaw += dt * 2.6
                    }
                }
                if g.state == PATROL {
                    if g.pos.distance(g.goal) < 0.12 {
                        g.back = !g.back;
                        let [x, z, a, b] = ROUTES[i];
                        g.goal = if g.back { at(x, z) } else { at(a, b) }
                    }
                    g.go(g.goal, 1.25, dt, c);
                }
            }
        }
        if self.guards.iter().all(|g| g.hp <= 0) {
            self.end = 3
        }
    }
}
impl Arena {
    pub fn encode(&self, msg: &mut String) {
        let _ = write!(
            msg,
            " {} {} {} {} {} {} {}",
            self.hp[0],
            self.hp[1],
            self.end,
            self.hits[0],
            self.hits[1],
            self.feedback[0],
            self.feedback[1]
        );
        for g in self.guards {
            let _ = write!(
                msg,
                " {:.3} {:.3} {:.3} {:.3} {} {} {:.2} {:.2} {:.2} {:.2} {}",
                g.pos.x,
                g.pos.y,
                g.pos.z,
                g.yaw,
                g.hp,
                g.state,
                g.flash,
                g.fall,
                g.hurt,
                g.stride,
                g.target
            );
        }
    }
    pub fn decode(fields: &[&str]) -> Option<Self> {
        let mut it = fields.iter();
        let mut a = Self::default();
        macro_rules! read {
            () => {
                it.next()?.parse().ok()?
            };
        }
        a.hp = [read!(), read!()];
        a.end = read!();
        a.hits = [read!(), read!()];
        a.feedback = [read!(), read!()];
        if a.end > 3 || a.hp.iter().any(|v| !(0..=100).contains(v)) {
            return None;
        }
        for g in &mut a.guards {
            g.pos = Vec3::new(read!(), read!(), read!());
            g.yaw = read!();
            g.hp = read!();
            g.state = read!();
            g.flash = read!();
            g.fall = read!();
            g.hurt = read!();
            g.stride = read!();
            g.target = read!();
            if g.target > 1
                || g.state > FINAL_WARNING
                || !g.pos.is_finite()
                || g.pos.length() > 30.
                || ![g.yaw, g.flash, g.fall, g.hurt, g.stride]
                    .iter()
                    .all(|n| n.is_finite())
            {
                return None;
            }
        }
        Some(a)
    }
    pub fn warning(&self, id: usize) -> u8 {
        self.guards
            .iter()
            .filter(|g| g.hp > 0 && g.target == id)
            .map(|g| g.state)
            .max_by_key(|s| match *s {
                FIRE => 10,
                FINAL_WARNING => 9,
                STOP => 8,
                other => other,
            })
            .unwrap_or(0)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::sim::DEFAULT_CFG;
    fn setup() -> (Arena, Layout, Player) {
        let mut a = Arena::default();
        let p = Player::spawn(true);
        a.guards[0].pos = at(p.x, 7.);
        a.guards[0].yaw = std::f32::consts::PI;
        (a, Layout::read(DEFAULT_CFG).unwrap(), p)
    }
    #[test]
    fn crouch_breaks_sight_and_blocks_shots() {
        let (mut a, mut c, mut p) = setup();
        c.boxes[0] = [p.x, 10., 1., 1., 1.4];
        let guard = a.guards[0].pos + Vec3::Y * 1.62;
        let visible = |p: Player| {
            sees(
                guard,
                feet(p) + Vec3::Y * (p.eye_height() - 0.08),
                &c,
                false,
            )
        };
        assert!(visible(p));
        p.stance(true, 0.09);
        assert!((p.crouch - 0.5).abs() < 0.01);
        p.stance(true, 0.1);
        assert!(!visible(p));
        a.step([Some(p), None], 0.01, &c, false);
        assert_eq!(a.guards[0].state, PATROL);
        a.shoot(
            0,
            p,
            Shot {
                id: 1,
                pitch: 0.15,
                ..default()
            },
            &c,
            false,
        );
        assert_eq!(a.guards[0].hp, 100);
        p.stance(false, 0.2);
        assert!(visible(p));
        assert_eq!(p.crouch, 0.);
    }
    #[test]
    fn damage_and_cover() {
        for (pitch, hp) in [(0., 50), (-0.12, 75)] {
            let (mut a, c, p) = setup();
            a.shoot(
                0,
                p,
                Shot {
                    id: 1,
                    pitch,
                    ..default()
                },
                &c,
                false,
            );
            assert_eq!(a.guards[0].hp, hp);
        }
        let (mut a, mut c, p) = setup();
        c.boxes[0] = [p.x, 9., 1., 1., 2.];
        a.shoot(
            0,
            p,
            Shot {
                id: 1,
                weapon: 1,
                ..default()
            },
            &c,
            false,
        );
        assert_eq!(a.guards[0].hp, 100);
        assert_eq!(a.guards[0].state, SEARCH);
        assert_eq!(a.guards[0].goal, feet(p));
    }
    #[test]
    fn stop_or_run() {
        for stop_at in [0, 70, 165, 650] {
            let (mut a, c, mut p) = setup();
            for guard in &mut a.guards[1..] {
                guard.hp = 0;
            }
            for i in 0..900 {
                if i < stop_at {
                    p.x = -1.2 + (i as f32 * 0.095).sin();
                }
                a.step([Some(p), None], 0.025, &c, false);
                if i < 220 {
                    assert_eq!(a.hp[0], 100);
                }
                if i == 130 && stop_at > 130 {
                    assert_eq!(a.warning(0), FINAL_WARNING);
                }
            }
            assert_eq!(a.end, if stop_at == 650 { 1 } else { 2 });
            if stop_at < 650 {
                assert_eq!(a.hp[0], 100);
            }
        }
    }
    #[test]
    fn occlusion_does_not_skip_challenge() {
        let (mut a, mut c, p) = setup();
        for _ in 0..90 {
            a.step([Some(p), None], 0.025, &c, false);
        }
        c.boxes[0] = [p.x, 9., 1., 1., 2.];
        a.step([Some(p), None], 0.025, &c, false);
        assert_eq!(a.guards[0].state, SEARCH);
        c.boxes[0][4] = 0.5;
        a.step([Some(p), None], 0.025, &c, false);
        assert_eq!(a.guards[0].state, STOP);
    }
    #[test]
    fn pistol_and_snapshot() {
        let (mut a, c, p) = setup();
        a.shoot(
            1,
            p,
            Shot {
                id: 1,
                weapon: 1,
                ..default()
            },
            &c,
            false,
        );
        let mut s = String::new();
        a.encode(&mut s);
        let b = Arena::decode(&s.split_whitespace().collect::<Vec<_>>()).unwrap();
        assert_eq!(b.guards[0].hp, 0);
        assert_eq!(b.feedback[1], 4);
    }
}

#[cfg(test)]
mod encounters {
    use super::*;
    #[test]
    fn heard_shot_means_investigate_then_fire_not_arrest() {
        let c = Layout::read(crate::sim::DEFAULT_CFG).unwrap();
        let p = Player::spawn(true);
        let mut a = Arena::default();
        a.guards[0].pos = at(p.x, 7.);
        a.guards[0].yaw = 0.;
        a.shoot(
            0,
            p,
            Shot {
                id: 1,
                yaw: 1.6,
                ..default()
            },
            &c,
            false,
        );
        assert_eq!(a.guards[0].state, SEARCH);
        for _ in 0..15 {
            a.step([Some(p), None], 0.025, &c, false);
        }
        assert_eq!(a.guards[0].state, FIRE);
    }
    #[test]
    fn last_guard_finishes_the_round() {
        let mut a = Arena::default();
        let c = Layout::read(crate::sim::DEFAULT_CFG).unwrap();
        let p = Player::spawn(true);
        for g in &mut a.guards[1..] {
            g.hp = 0
        }
        a.guards[0].pos = at(p.x, 7.);
        a.shoot(
            0,
            p,
            Shot {
                id: 1,
                weapon: 1,
                ..default()
            },
            &c,
            false,
        );
        a.step([Some(p), None], 0.025, &c, false);
        assert_eq!(a.end, 3);
    }
}
