use crate::combat::{Arena, Shot};
use std::{
    io,
    net::{SocketAddr, UdpSocket},
    time::{Duration, Instant},
};
pub const PORT: u16 = 37007;

pub const DEFAULT_CFG: &str = include_str!("../hangar.cfg");
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Layout {
    pub speed: f32,
    pub jump: f32,
    pub sun: f32,
    pub boxes: [[f32; 5]; 6],
}
impl Layout {
    pub fn read(s: &str) -> Option<Self> {
        let rows = s
            .lines()
            .map(|l| l.split('#').next().unwrap().trim())
            .filter(|l| !l.is_empty())
            .map(|l| {
                l.split_whitespace()
                    .map(str::parse::<f32>)
                    .collect::<Result<Vec<_>, _>>()
            })
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        if rows.len() != 7 || rows[0].len() != 3 || rows[1..].iter().any(|r| r.len() != 5) {
            return None;
        }
        Self::parse(rows.into_iter().flatten())
    }
    fn parse(mut v: impl Iterator<Item = f32>) -> Option<Self> {
        let (speed, jump, sun) = (v.next()?, v.next()?, v.next()?);
        if !((2.0..=8.).contains(&speed)
            && (4.0..=8.).contains(&jump)
            && (1000.0..=30000.).contains(&sun))
        {
            return None;
        }
        let mut boxes = [[0.; 5]; 6];
        for b in &mut boxes {
            for a in b.iter_mut() {
                *a = v.next()?;
            }
            let [x, z, w, d, h] = *b;
            if !(x.abs() + w * 0.5 <= 4.8
                && z.abs() + d * 0.5 <= 9.
                && [w, d, h].iter().all(|n| (0.25..=4.).contains(n)))
            {
                return None;
            }
        }
        Some(Self {
            speed,
            jump,
            sun,
            boxes,
        })
    }
    fn wire(self) -> String {
        [self.speed, self.jump, self.sun]
            .into_iter()
            .chain(self.boxes.into_iter().flatten())
            .map(|x| x.to_string())
            .collect::<Vec<_>>()
            .join(" ")
    }
}
pub const PADS: [f32; 2] = [-7., 7.];
pub fn floor(x: f32, z: f32) -> f32 {
    if (x.abs() - 7.).abs() <= 2. && (-10.0..=5.).contains(&z) {
        ((5. - z) / 4.).min(2.)
    } else {
        0.
    }
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Player {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub yaw: f32,
    pub vy: f32,
    pub crouch: f32,
}
impl Player {
    pub fn eye_height(&self) -> f32 {
        1.66 - 0.64 * self.crouch
    }
    pub fn stance(&mut self, down: bool, dt: f32) {
        let change = dt / 0.18;
        self.crouch = (self.crouch + if down { change } else { -change }).clamp(0., 1.);
    }

    pub fn spawn(host: bool) -> Self {
        Self {
            x: if host { -1.2 } else { 1.2 },
            z: 11.,
            ..Self::default()
        }
    }
    pub fn pad(self, x: f32) -> bool {
        (self.x - x).abs() < 1.25 && (self.z + 6.).abs() < 1.25 && (self.y - 2.).abs() < 0.1
    }
    fn ground(x: f32, z: f32, open: bool, c: &Layout) -> f32 {
        if x.abs() > 9.65
            || z.abs() > 13.65
            || ((z + 10.5).abs() < 0.65 && (!open || x.abs() > 2.15))
        {
            return 99.;
        }
        let mut h = floor(x, z);
        for [cx, cz, w, d, t] in c.boxes {
            if (cx - x).abs() < w / 2. + 0.32 && (cz - z).abs() < d / 2. + 0.32 {
                h = h.max(t)
            }
        }
        h
    }
    pub fn step(&mut self, dx: f32, dz: f32, jump: bool, dt: f32, open: bool, c: &Layout) {
        let grounded = self.y <= Self::ground(self.x, self.z, open, c) + 0.01;
        if grounded && jump {
            self.vy = c.jump
        }
        if Self::ground(self.x + dx, self.z, open, c) <= self.y + 0.08 {
            self.x += dx;
        }
        if Self::ground(self.x, self.z + dz, open, c) <= self.y + 0.08 {
            self.z += dz;
        }
        self.vy -= 19. * dt;
        self.y += self.vy * dt;
        let h = Self::ground(self.x, self.z, open, c);
        if self.y < h || (grounded && self.vy <= 0. && self.y - h < 0.08) {
            self.y = h;
            self.vy = 0.;
        }
    }
}
pub struct Link {
    pub cfg: Layout,
    pub arena: Arena,
    pub shot: Shot,
    sock: UdpSocket,
    peer: Option<SocketAddr>,
    pub host: bool,
    last: Instant,
    sent: Instant,
    seq: u64,
    seen: u64,
    pub me: Player,
    pub other: Option<Player>,
    pub open: bool,
    pub won: bool,
    pub epoch: u32,
}
impl Link {
    pub fn new(server: Option<SocketAddr>, port: u16) -> io::Result<Self> {
        let host = server.is_none();
        let sock = UdpSocket::bind(("0.0.0.0", if host { port } else { 0 }))?;
        sock.set_nonblocking(true)?;
        Ok(Self {
            cfg: Layout::read(DEFAULT_CFG).unwrap(),
            arena: Arena::default(),
            shot: Shot::default(),
            sock,
            host,
            peer: server,
            last: Instant::now(),
            sent: Instant::now() - Duration::from_secs(1),
            seq: 0,
            seen: 0,
            me: Player::spawn(host),
            other: None,
            open: false,
            won: false,
            epoch: 0,
        })
    }
    pub fn reset(&mut self) {
        if self.host {
            self.epoch = self.epoch.wrapping_add(1);
            self.arena = Arena::default();
            self.shot = Shot::default();
            self.me = Player::spawn(true);
            self.other = None;
            self.open = false;
            self.won = false;
        }
    }
    pub fn pads(&self) -> [bool; 2] {
        PADS.map(|x| self.me.pad(x) || self.other.is_some_and(|p| p.pad(x)))
    }
    pub fn update(&mut self) {
        if self.last.elapsed().as_secs_f32() > 3. {
            self.other = None;
            self.seen = 0;
            if self.host {
                self.peer = None
            } else {
                self.open = false;
                self.won = false;
                if self.me.z < -9.8 {
                    self.me = Player::spawn(false)
                }
            }
            self.last = Instant::now();
        }
        let mut buf = [0u8; 1200];
        for _ in 0..64 {
            let Ok((n, addr)) = self.sock.recv_from(&mut buf) else {
                break;
            };
            if self.peer.is_some_and(|a| a != addr) {
                continue;
            }
            let Ok(s) = std::str::from_utf8(&buf[..n]) else {
                continue;
            };
            let mut f: Vec<_> = s.split_ascii_whitespace().collect();
            let Some(crouch) = f
                .pop()
                .and_then(|v| v.parse::<f32>().ok())
                .filter(|v| (0.0..=1.).contains(v))
            else {
                continue;
            };
            if f.len() != if self.host { 13 } else { 104 }
                || f[0] != if self.host { "H09C" } else { "H09S" }
            {
                continue;
            }
            let (Ok(id), Ok(e), Ok(x), Ok(y), Ok(z), Ok(yaw)) = (
                f[1].parse::<u64>(),
                f[2].parse::<u32>(),
                f[3].parse::<f32>(),
                f[4].parse::<f32>(),
                f[5].parse::<f32>(),
                f[6].parse::<f32>(),
            ) else {
                continue;
            };
            if id <= self.seen
                || !(x.abs() <= 10. && z.abs() <= 14. && (0.0..=6.).contains(&y) && yaw.is_finite())
            {
                continue;
            }
            if !self.host {
                let Some(layout) =
                    Layout::parse(f[9..].iter().map(|a| a.parse().unwrap_or(f32::NAN)))
                else {
                    continue;
                };
                let Some(arena) = Arena::decode(&f[42..]) else {
                    continue;
                };
                self.arena = arena;
                self.cfg = layout;
            }
            self.peer = Some(addr);
            self.seen = id;
            self.last = Instant::now();
            if self.host && e != self.epoch {
                continue;
            }
            if !self.host {
                if self.epoch != e {
                    self.me = Player::spawn(false);
                    self.epoch = e;
                    self.shot = Shot::default();
                }
                self.open = f[7] == "1";
                self.won = f[8] == "1";
            }
            if self.host {
                let (Ok(id), Ok(weapon), Ok(yaw), Ok(pitch)) = (
                    f[9].parse(),
                    f[10].parse(),
                    f[11].parse::<f32>(),
                    f[12].parse::<f32>(),
                ) else {
                    continue;
                };
                if weapon > 1 || !yaw.is_finite() || pitch.abs() > 1.6 || !pitch.is_finite() {
                    continue;
                }
                self.arena.remote = Shot {
                    id,
                    weapon,
                    yaw,
                    pitch,
                };
            }
            self.other = Some(Player {
                x,
                y,
                z,
                yaw,
                vy: 0.,
                crouch,
            });
        }
        if self.host {
            self.open |= self.pads() == [true, true];
            self.won |= self.open && self.me.z < -11.3 && self.other.is_some_and(|p| p.z < -11.3);
        }
        if let Some(peer) = self.peer {
            if self.sent.elapsed().as_secs_f32() >= 0.03 {
                self.sent = Instant::now();
                self.seq += 1;
                let p = self.me;
                let mut msg = format!(
                    "{} {} {} {} {} {} {} {} {}",
                    if self.host { "H09S" } else { "H09C" },
                    self.seq,
                    self.epoch,
                    p.x,
                    p.y,
                    p.z,
                    p.yaw,
                    self.open as u8,
                    self.won as u8
                );
                if self.host {
                    msg.push(' ');
                    msg.push_str(&self.cfg.wire());
                    self.arena.encode(&mut msg);
                } else {
                    let s = self.shot;
                    msg.push_str(&format!(" {} {} {} {}", s.id, s.weapon, s.yaw, s.pitch));
                }
                msg.push_str(&format!(" {:.3}", p.crouch));
                let _ = self.sock.send_to(msg.as_bytes(), peer);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn walk() {
        let c = Layout::read(DEFAULT_CFG).unwrap();
        let mut p = Player::spawn(true);
        for _ in 0..300 {
            p.step(0., -0.09, false, 0.015, false, &c)
        }
        assert!(p.z > -10.);
        p.x = 7.;
        p.z = 6.;
        for _ in 0..120 {
            p.step(0., -0.1, false, 0.015, false, &c)
        }
        assert!(p.pad(7.));
        p.step(0., 0., true, 0.01, false, &c);
        assert!(p.y > 2.);
    }
    #[test]
    fn coop() {
        let mut a = Link::new(None, 0).unwrap();
        let mut b = Link::new(
            Some(([127, 0, 0, 1], a.sock.local_addr().unwrap().port()).into()),
            0,
        )
        .unwrap();
        fn sync(a: &mut Link, b: &mut Link) {
            for _ in 0..6 {
                b.update();
                a.update();
                std::thread::sleep(Duration::from_millis(17));
            }
        }
        sync(&mut a, &mut b);
        assert!(a.other.is_some() && b.other.is_some());
        assert!(!b.open);
        b.shot = Shot {
            id: 1,
            weapon: 1,
            yaw: 0.,
            pitch: 0.,
        };
        sync(&mut a, &mut b);
        a.arena.guards[0].pos.x = 1.2;
        a.arena
            .shoot(1, a.other.unwrap(), a.arena.remote, &a.cfg, false);
        sync(&mut a, &mut b);
        assert_eq!(b.arena.guards[0].hp, 0);
        assert_eq!(b.arena.feedback[1], 4);
        b.me.crouch = 1.;
        a.cfg.speed = 7.;
        a.cfg.boxes[1][4] = 3.5;
        sync(&mut a, &mut b);
        assert_eq!(a.cfg, b.cfg);
        assert_eq!(a.other.unwrap().crouch, 1.);
        a.me = Player {
            x: -7.,
            z: -6.,
            y: 2.,
            ..Player::default()
        };
        b.me = a.me;
        sync(&mut a, &mut b);
        assert!(!a.open);
        b.me.x = 7.;
        sync(&mut a, &mut b);
        assert!(b.open && a.open);
        a.me.z = -12.;
        b.me.z = -12.;
        sync(&mut a, &mut b);
        assert!(a.won && b.won);
        a.reset();
        sync(&mut a, &mut b);
        assert!(!b.won && !b.open && b.me.z == 11.);
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;
    #[test]
    fn invalid_settings_are_rejected() {
        assert!(Layout::read("4 6 5000").is_none());
        for invalid in ["NaN", "0", "inf", "9"] {
            assert!(Layout::read(&DEFAULT_CFG.replace("4.6", invalid)).is_none());
        }
        let layout = Layout::read(DEFAULT_CFG).unwrap();
        assert_eq!(
            Layout::parse(layout.wire().split_whitespace().map(|x| x.parse().unwrap())),
            Some(layout)
        );
    }
    #[test]
    fn geometry_hot_swap_and_gate() {
        let mut c = Layout::read(DEFAULT_CFG).unwrap();
        let mut p = Player {
            x: 3.,
            z: 5.,
            ..Player::default()
        };
        p.step(0., 0., false, 0.008, false, &c);
        assert_eq!(p.y, 1.4);
        c.boxes[1][4] = 3.1;
        p.step(0., 0., false, 0.008, false, &c);
        assert_eq!(p.y, 3.1);
        p = Player {
            z: -9.,
            ..Player::default()
        };
        for _ in 0..100 {
            p.step(0., -0.045, false, 0.008, false, &c);
        }
        assert!(p.z > -10.);
        for _ in 0..100 {
            p.step(0., -0.045, false, 0.008, true, &c);
        }
        assert!(p.z < -11.3 && p.z >= -13.65);
    }
}
