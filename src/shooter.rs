use super::{Game, Menu, Page};
use crate::combat::*;
use bevy::prelude::*;

#[derive(Resource)]
pub struct Gun {
    pub weapon: usize,
    pub ammo: [u8; 2],
    pub reload: f32,
    delay: f32,
    kick: f32,
    flash: f32,
    pub hit: f32,
    pub feedback: u8,
    hits: u32,
    hp: i32,
    damage: f32,
    pub death: f32,
    epoch: u32,
    walk: f32,
    pub active: bool,
    pub block_trigger: bool,
    aim: f32,
    impact: Vec3,
    swap: f32,
    enemy_flash: [bool; 5],
}
impl Default for Gun {
    fn default() -> Self {
        Self {
            weapon: 0,
            ammo: MAG,
            reload: 0.,
            delay: 0.,
            kick: 0.,
            flash: 0.,
            hit: 0.,
            feedback: 0,
            hits: 0,
            hp: 100,
            damage: 0.,
            death: 0.,
            epoch: 0,
            walk: 0.,
            active: false,
            block_trigger: false,
            aim: 0.,
            impact: Vec3::ZERO,
            swap: 0.,
            enemy_flash: [false; 5],
        }
    }
}
impl Gun {
    pub fn reset(&mut self, epoch: u32) {
        if self.epoch != epoch {
            *self = Self { epoch, ..default() }
        }
    }
    pub fn update(
        &mut self,
        g: &mut Game,
        dt: f32,
        input: bool,
        captured: bool,
        keys: &ButtonInput<KeyCode>,
        mouse: &ButtonInput<MouseButton>,
        scroll: f32,
        moving: bool,
    ) {
        let n = &mut g.net;
        let id = (!n.host) as usize;
        let live = input && n.arena.end == 0;
        if captured && !mouse.pressed(MouseButton::Left) && !mouse.just_pressed(MouseButton::Left) {
            self.block_trigger = false
        }
        self.active |= moving || n.other.is_some_and(|p| p.z != 11. || p.x != 1.2);
        for t in [
            &mut self.delay,
            &mut self.flash,
            &mut self.hit,
            &mut self.damage,
            &mut self.swap,
        ] {
            *t = (*t - dt).max(0.)
        }
        if moving {
            self.walk += dt * 10.
        }
        self.aim += ((live && mouse.pressed(MouseButton::Right)) as u8 as f32 - self.aim)
            * (dt * 15.).min(1.);
        let recovery = self.kick * (1. - (-dt * 9.).exp());
        self.kick -= recovery;
        g.pitch = (g.pitch - recovery).max(-1.51);
        if self.reload > 0. {
            self.reload -= dt;
            if self.reload <= 0. {
                self.ammo[self.weapon] = MAG[self.weapon];
                sounds::play(2)
            }
        }
        if live {
            let w = if keys.just_pressed(KeyCode::Digit1) {
                0
            } else if keys.just_pressed(KeyCode::Digit2) {
                1
            } else if scroll != 0. {
                1 - self.weapon
            } else {
                self.weapon
            };
            if w != self.weapon {
                self.weapon = w;
                self.reload = 0.;
                self.swap = 0.25;
                self.delay = self.delay.max(0.23);
                sounds::play(2)
            }
            if self.reload <= 0.
                && self.ammo[w] < MAG[w]
                && (keys.just_pressed(KeyCode::KeyR) || self.ammo[w] == 0 && self.delay <= 0.)
            {
                self.reload = RELOAD[w];
                sounds::play(2)
            }
            if self.reload <= 0.
                && self.delay <= 0.
                && self.ammo[w] > 0
                && captured
                && !self.block_trigger
                && (mouse.just_pressed(MouseButton::Left)
                    || w == 0 && mouse.pressed(MouseButton::Left))
            {
                self.active = true;
                self.delay = RATE[w];
                self.ammo[w] -= 1;
                self.flash = 0.065;
                sounds::play(w as u8);
                n.shot = Shot {
                    id: n.shot.id.wrapping_add(1),
                    weapon: w,
                    yaw: n.me.yaw,
                    pitch: g.pitch,
                };
                let o = feet(n.me) + Vec3::Y * 1.66;
                let d = Quat::from_euler(EulerRot::YXZ, n.me.yaw, g.pitch, 0.) * Vec3::NEG_Z;
                self.impact = o + d * (cover(o, d, &n.cfg, n.open) - 0.02);
                if n.host {
                    n.arena.shoot(0, n.me, n.shot, &n.cfg, n.open)
                }
                let rise = ([0.026f32, 0.055][w] * (1. - 0.5 * self.aim)).min(1.51 - g.pitch);
                self.kick += rise;
                g.pitch += rise;
            }
        }
        if n.host {
            if let Some(p) = n.other {
                let s = n.arena.remote;
                if s.id != 0 {
                    self.active = true;
                    n.arena.shoot(1, p, s, &n.cfg, n.open)
                }
            }
            if !self.active {
                n.arena.step([None, None], dt, &n.cfg, n.open)
            } else {
                n.arena.step([Some(n.me), n.other], dt, &n.cfg, n.open);
                if n.arena.end == 3 {
                    n.open = true;
                }
            }
        }
        let a = &n.arena;
        for (i, b) in a.guards.iter().enumerate() {
            if b.flash > 0. && !self.enemy_flash[i] {
                sounds::play(3)
            }
            self.enemy_flash[i] = b.flash > 0.;
        }
        if self.hits != a.hits[id] {
            self.hit = 0.24;
            self.feedback = a.feedback[id];
            self.hits = a.hits[id];
            sounds::play(4)
        }
        if a.hp[id] < self.hp {
            self.damage = 0.33
        }
        self.hp = a.hp[id];
        if self.hp == 0 {
            self.death = (self.death + dt * 1.4).min(1.)
        }
    }
}
#[derive(Component)]
pub(super) struct Piece {
    actor: usize,
    joint: u8,
    size: Vec3,
    pos: Vec3,
    rot: Quat,
}
#[derive(Component)]
pub(super) struct Feedback(u8);
const VIEW: usize = 5;

pub fn build(
    mut cmds: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let cube = meshes.add(Cuboid::new(1., 1., 1.));
    let round = meshes.add(Sphere::new(0.5).mesh().uv(10, 8));
    let palette = [
        0x18202au32,
        0x354552,
        0x647585,
        0xd18c60,
        0x904e36,
        0xebad80,
        0x472e29,
        0x8e473a,
        0x456259,
        0xe89c3b,
        0xffdb79,
        0xff5532,
        0xf6e6c6,
        0x293345,
        0x776044,
        0x67e9ed,
    ];
    let materials: Vec<_> = palette
        .iter()
        .enumerate()
        .map(|(i, &v)| {
            mats.add(StandardMaterial {
                base_color: Color::srgb_u8((v >> 16) as u8, (v >> 8) as u8, v as u8),
                unlit: matches!(i, 10 | 11 | 15),
                perceptual_roughness: 0.65,
                ..default()
            })
        })
        .collect();
    for actor in 0..=VIEW {
        let mut part = |joint: u8, m: usize, p: [f32; 3], s: [f32; 3], angle: f32, smooth: bool| {
            cmds.spawn((
                Piece {
                    actor,
                    joint,
                    size: s.into(),
                    pos: p.into(),
                    rot: Quat::from_rotation_x(angle),
                },
                Mesh3d(if smooth { round.clone() } else { cube.clone() }),
                MeshMaterial3d(materials[m].clone()),
                Transform::from_scale(
                    Vec3::from_array(s)
                        * if actor == VIEW && joint != 15 {
                            0.31
                        } else {
                            1.
                        },
                ),
                Visibility::Hidden,
            ));
        };
        if actor == VIEW {
            // View model in camera space. Joint 10 is shared, 11 rifle, 12 pistol.
            part(
                10,
                13,
                [0., -0.123, 0.137],
                [0.099, 0.105, 0.345],
                -0.39,
                false,
            );
            part(10, 0, [0., -0.074, 0.018], [0.102, 0.128, 0.115], 0., true);
            part(10, 1, [0., -0.064, 0.], [0.063, 0.161, 0.082], 0.2, false);
            part(11, 1, [0., 0., -0.155], [0.099, 0.115, 0.47], 0., false);
            part(11, 0, [0., 0.055, -0.146], [0.086, 0.034, 0.44], 0., false);
            part(11, 2, [0., 0.026, 0.066], [0.107, 0.07, 0.04], 0., false);
            part(11, 9, [0., 0.02, 0.089], [0.059, 0.014, 0.008], 0., false);
            part(11, 0, [0., 0., -0.46], [0.044, 0.044, 0.16], 0., false);
            part(
                11,
                0,
                [0., -0.112, -0.145],
                [0.074, 0.18, 0.105],
                -0.15,
                false,
            );
            part(
                11,
                13,
                [-0.124, -0.137, -0.122],
                [0.103, 0.102, 0.36],
                0.43,
                false,
            );
            part(11, 0, [-0.06, -0.04, -0.29], [0.14, 0.145, 0.145], 0., true);
            for i in 0..6 {
                part(
                    11,
                    0,
                    [0., 0., -0.195 - i as f32 * 0.033],
                    [0.107, 0.116, 0.014],
                    0.,
                    false,
                )
            }
            for side in [-1., 1.] {
                part(
                    11,
                    0,
                    [side * 0.044, 0.109, -0.104],
                    [0.013, 0.086, 0.032],
                    0.,
                    false,
                );
                part(
                    12,
                    15,
                    [side * 0.023, 0.051, 0.038],
                    [0.01, 0.012, 0.012],
                    0.,
                    false,
                );
            }
            part(11, 0, [0., 0.15, -0.104], [0.096, 0.014, 0.032], 0., false);
            part(11, 15, [0., 0.11, -0.107], [0.006, 0.006, 0.006], 0., false);
            part(12, 2, [0., 0.012, -0.081], [0.078, 0.068, 0.25], 0., false);
            part(12, 0, [0., -0.029, -0.075], [0.066, 0.048, 0.23], 0., false);
            part(12, 9, [0., 0.052, -0.188], [0.012, 0.017, 0.012], 0., false);
            part(13, 10, [0., 0., -0.6], [0.146, 0.135, 0.215], 0., true);
            part(14, 10, [0., 0., -0.27], [0.119, 0.094, 0.147], 0., true);
            part(15, 10, [0.; 3], [0.065; 3], 0., true);
            continue;
        }
        let skin = [3, 4, 5, 3, 4][actor];
        let shirt = [7, 8, 14, 7, 8][actor];
        part(0, shirt, [0., 1.15, 0.], [0.45, 0.56, 0.29], 0., false);
        part(0, 13, [0., 1.18, -0.018], [0.418, 0.367, 0.315], 0., false);
        part(0, 9, [0., 1.28, -0.18], [0.21, 0.044, 0.012], 0., false);
        part(0, 0, [0., 0.901, 0.], [0.47, 0.086, 0.318], 0., false);
        part(0, skin, [0., 1.461, 0.], [0.165, 0.16, 0.155], 0., false);
        part(0, skin, [0., 1.627, 0.], [0.316, 0.36, 0.312], 0., true);
        part(
            0,
            skin,
            [0., 1.565, -0.045],
            [0.226, 0.182, 0.185],
            0.,
            true,
        );
        part(
            0,
            skin,
            [0., 1.604, -0.151],
            [0.048, 0.069, 0.055],
            0.,
            true,
        );
        part(0, 6, [0., 1.534, -0.132], [0.079, 0.012, 0.014], 0., false);
        part(
            0,
            if actor % 2 == 0 { 6 } else { 0 },
            [0., 1.733, 0.025],
            [0.331, 0.184, 0.326],
            0.,
            true,
        );
        for (j, s) in [-1., 1.].into_iter().enumerate() {
            let leg = 1 + j as u8;
            let arm = 3 + j as u8;
            part(
                0,
                skin,
                [s * 0.15, 1.61, 0.],
                [0.053, 0.097, 0.055],
                0.,
                true,
            );
            part(
                0,
                0,
                [s * 0.059, 1.651, -0.144],
                [0.048, 0.018, 0.02],
                0.,
                false,
            );
            part(
                0,
                6,
                [s * 0.06, 1.675, -0.139],
                [0.066, 0.012, 0.02],
                0.,
                false,
            );
            part(
                leg,
                1,
                [s * 0.117, 0.663, 0.],
                [0.185, 0.422, 0.227],
                0.,
                false,
            );
            part(
                leg,
                13,
                [s * 0.117, 0.304, 0.],
                [0.153, 0.392, 0.171],
                0.,
                false,
            );
            part(
                leg,
                0,
                [s * 0.117, 0.089, -0.04],
                [0.18, 0.175, 0.291],
                0.,
                false,
            );
            part(
                arm,
                shirt,
                [s * 0.286, 1.216, 0.],
                [0.144, 0.292, 0.18],
                0.,
                false,
            );
            part(
                arm,
                skin,
                [s * 0.286, 0.975, -0.022],
                [0.113, 0.251, 0.121],
                0.16,
                false,
            );
            part(
                arm,
                skin,
                [s * 0.286, 0.812, -0.052],
                [0.131, 0.173, 0.135],
                0.,
                true,
            );
        }
        // Camera-facing exclamation mark with a dark outline for bright walls.
        for (height, length) in [(0.088, 0.11), (0.37, 0.32)] {
            part(
                7,
                0,
                [0., height, -0.018],
                [0.155, length + 0.048, 0.018],
                0.,
                false,
            );
            part(7, 10, [0., height, 0.], [0.11, length, 0.016], 0., false);
            part(8, 11, [0., height, 0.], [0.11, length, 0.016], 0., false);
        }
        part(
            5,
            0,
            [0.286, 0.76, -0.117],
            [0.072, 0.256, 0.079],
            0.,
            false,
        );
        part(5, 1, [0.286, 0.82, -0.06], [0.062, 0.089, 0.14], 0., false);
        part(
            6,
            10,
            [0.286, 0.569, -0.117],
            [0.115, 0.19, 0.115],
            0.,
            true,
        );
    }
    for i in 0..18 {
        let full = i == 16;
        let notice = i == 17;
        let mut node = Node {
            position_type: PositionType::Absolute,
            ..default()
        };
        if full {
            node.width = percent(100);
            node.height = percent(100)
        } else if notice {
            node.top = percent(25);
            node.width = percent(100);
            node.justify_content = JustifyContent::Center;
        } else {
            let d = 8. + (i % 4) as f32 * 2.7;
            node.width = px(3.5);
            node.height = px(3.5);
            node.top = percent(50);
            node.left = percent(50);
            node.margin.left = px(if i & 4 == 0 { d } else { -d - 3.5 });
            node.margin.top = px(if i & 8 == 0 { d } else { -d - 3.5 });
        }
        let mut e = cmds.spawn((
            Feedback(i),
            node,
            BackgroundColor(Color::NONE),
            Visibility::Hidden,
        ));
        if notice {
            e.with_child((
                Text::default(),
                TextFont {
                    font_size: FontSize::Px(24.),
                    ..default()
                },
                TextColor(Color::WHITE),
                Notice,
            ));
        }
    }
}
#[derive(Component)]
pub(super) struct Notice;
pub fn animate(
    game: Res<Game>,
    gun: Res<Gun>,
    menu: Res<Menu>,
    camera: Single<&Transform, With<Camera3d>>,
    mut pieces: Query<(&Piece, &mut Transform, &mut Visibility), Without<Camera3d>>,
) {
    let a = &game.net.arena;
    let w = gun.weapon;
    let ads = gun.aim;
    let reload = (std::f32::consts::PI * (gun.reload / RELOAD[w]).max(0.)).sin();
    let lower = gun.swap * 3. + reload;
    let fov = (menu.prefs.fov as f32 * 0.5).to_radians().tan() / 0.7265;
    let home = Vec3::new(
        0.104 + gun.walk.sin() * 0.003,
        -0.092 + (gun.walk * 2.).cos() * 0.002,
        -0.184,
    );
    let sight = Vec3::new(0., if w == 0 { -0.0341 } else { -0.018 }, -0.18);
    let offset = Vec3::new(home.x * fov, home.y * fov, home.z).lerp(sight, ads)
        + Vec3::new(0., -lower * 0.06, gun.kick * 0.43);
    let rot = camera.rotation
        * Quat::from_euler(
            EulerRot::YXZ,
            0.24 * (1. - ads),
            gun.kick * 1.6 - lower * 0.47 + 0.07 * (1. - ads),
            lower * -0.74,
        );
    for (p, mut t, mut vis) in &mut pieces {
        if p.actor == VIEW {
            let on = match p.joint {
                11 => w == 0,
                12 => w == 1,
                13 | 14 => gun.flash > 0. && p.joint == 13 + w as u8,
                15 => gun.flash > 0. && gun.hit <= 0.,
                _ => true,
            };
            *vis = if on && gun.death == 0. && a.end != 2 {
                Visibility::Visible
            } else {
                Visibility::Hidden
            };
            if p.joint == 15 {
                t.translation = gun.impact;
                continue;
            }
            if !on {
                continue;
            }
            t.translation = camera.translation + camera.rotation * offset + rot * (p.pos * 0.31);
            t.rotation = rot * p.rot;
        } else {
            let g = a.guards[p.actor];
            if matches!(p.joint, 7 | 8) {
                let show = match g.state {
                    STOP => p.joint == 7,
                    FINAL_WARNING => p.joint == 8 || p.pos.z < 0.,
                    _ => false,
                };
                *vis = if show && a.end == 0 {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                };
                let anchor = g.pos + Vec3::Y * 1.94;
                let scale = (anchor.distance(camera.translation) / 6.).clamp(0.68, 2.4);
                t.translation = anchor + camera.rotation * (p.pos * scale);
                t.rotation = camera.rotation;
                t.scale = p.size * scale;
                continue;
            }
            let aimed = matches!(g.state, FINAL_WARNING | FIRE);
            *vis = if (p.joint == 6 && g.flash <= 0.) || (p.joint >= 5 && !aimed) {
                Visibility::Hidden
            } else {
                Visibility::Visible
            };
            let wave = if matches!(g.state, STOP | FINAL_WARNING | FIRE) || g.hp <= 0 {
                0.
            } else {
                g.stride.sin() * 0.46
            };
            let (pivot, angle) = match p.joint {
                1 | 2 => (0.87, if p.joint == 1 { wave } else { -wave }),
                3 => (1.32, if g.state == STOP { 2.28 } else { -wave * 0.72 }),
                4..=6 => (
                    1.32,
                    if aimed {
                        1.57 + g.flash * 1.35
                    } else {
                        wave * 0.72
                    },
                ),
                _ => (0., 0.),
            };
            let r = Quat::from_rotation_x(angle);
            let base = Quat::from_rotation_y(g.yaw)
                * Quat::from_rotation_x(g.fall * g.fall * 1.57 + g.hurt * 0.6);
            let anchor = Vec3::Y * pivot;
            t.translation =
                g.pos + Vec3::Y * g.fall * 0.18 + base * (r * (p.pos - anchor) + anchor);
            t.rotation = base * r * p.rot;
        }
    }
}
fn message(game: &Game, gun: &Gun, m: &Menu) -> String {
    let n = &game.net;
    let a = &n.arena;
    let t = |en, de| m.prefs.tr(en, de);
    let id = (!n.host) as usize;
    if a.end != 0 {
        let s = match a.end {
            1 if a.hp[id] == 0 => t("YOU DIED", "GESTORBEN"),
            1 => t("PARTNER DOWN", "PARTNER GEFALLEN"),
            2 => t("ARRESTED", "VERHAFTET"),
            _ => t("HANGAR CLEAR", "HANGAR GESICHERT"),
        };
        return format!(
            "{}     /     {}",
            s,
            if n.host {
                t("Enter to retry", "Enter fuer Neustart")
            } else {
                t("Waiting for host", "Warte auf Host")
            }
        );
    }
    if gun.hit > 0. && gun.feedback % 2 == 0 {
        return t("HEADSHOT   x2", "KOPFTREFFER   x2").into();
    }
    if gun.hit > 0. && gun.feedback >= 3 {
        return t("GUARD DOWN", "WACHE AUSGESCHALTET").into();
    }
    match a.warning(id) {
        STOP => t(
            "Guard: Hey! Stop right there. Who are you?",
            "Wache: Hey! Stehen bleiben! Wer bist du?",
        ),
        FINAL_WARNING => t(
            "Guard: Last warning! Stop or I will shoot!",
            "Wache: Letzte Warnung! Halt oder ich schiesse!",
        ),
        ARREST => t(
            "Guard: You're trespassing. Hands up!",
            "Wache: Du hast hier nichts verloren! Haende hoch!",
        ),
        SEARCH => t("Guard: What was that?", "Wache: Was war das?"),
        FIRE => t("UNDER FIRE", "UNTER BESCHUSS"),
        _ => {
            if gun.reload > 0. {
                t("RELOADING", "NACHLADEN")
            } else {
                ""
            }
        }
    }
    .into()
}
pub fn overlay(
    game: Res<Game>,
    gun: Res<Gun>,
    menu: Res<Menu>,
    mut panel: Query<(&Feedback, &mut BackgroundColor, &mut Visibility)>,
    mut notice: Single<&mut Text, With<Notice>>,
) {
    let msg = message(&game, &gun, &menu);
    if notice.0 != msg {
        notice.0 = msg;
    }
    for (f, mut color, mut vis) in &mut panel {
        let show = match f.0 {
            16 => {
                color.0 = Color::srgba(0.85, 0.02, 0.01, gun.damage * 0.88 + gun.death * 0.24);
                gun.damage + gun.death > 0.
            }
            17 => {
                color.0 = Color::srgba(0.02, 0.04, 0.06, 0.8);
                !notice.0.is_empty()
            }
            _ => {
                color.0 = if gun.feedback >= 3 {
                    Color::srgb(1., 0.17, 0.08)
                } else if gun.feedback == 2 {
                    Color::srgb(1., 0.74, 0.1)
                } else {
                    Color::WHITE
                };
                gun.hit > 0. && game.hud
            }
        };
        *vis = if show && menu.page == Page::Off {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
    }
}
mod sounds {
    use std::{
        io::Write,
        process::{Command, Stdio},
        sync::{
            mpsc::{sync_channel, SyncSender},
            OnceLock,
        },
    };
    pub fn play(kind: u8) {
        static TX: OnceLock<SyncSender<u8>> = OnceLock::new();
        let _ = TX
            .get_or_init(|| {
                let (tx, rx) = sync_channel::<u8>(16);
                std::thread::spawn(move || {
                    let mut seed = 17u32;
                    let samples: Vec<Vec<f32>> = (0..5)
                        .map(|k| {
                            (0..4800)
                                .map(|i| {
                                    let t = i as f32 / 24000.;
                                    seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                                    let n = seed as f32 / u32::MAX as f32 * 2. - 1.;
                                    let (f, vol, decay) = [
                                        (120., 0.31, 32.),
                                        (92., 0.39, 26.),
                                        (820., 0.11, 100.),
                                        (165., 0.14, 25.),
                                        (1570., 0.09, 36.),
                                    ][k];
                                    let tone = (std::f32::consts::TAU * f * t).sin();
                                    vol * (-decay * t).exp()
                                        * (if k == 4 { tone } else { 0.6 * tone + n })
                                })
                                .collect()
                        })
                        .collect();
                    while let Ok(first) = rx.recv() {
                        let mut child = match Command::new("pacat")
                            .args([
                                "--playback",
                                "--raw",
                                "--format=s16le",
                                "--rate=24000",
                                "--channels=1",
                                "--latency-msec=35",
                            ])
                            .stdin(Stdio::piped())
                            .stderr(Stdio::null())
                            .spawn()
                        {
                            Ok(v) => v,
                            Err(_) => return,
                        };
                        let mut voices = vec![(first, 0usize)];
                        let mut idle = 0;
                        while idle < 180 {
                            for k in rx.try_iter() {
                                voices.push((k, 0))
                            }
                            if voices.is_empty() {
                                idle += 1
                            } else {
                                idle = 0
                            }
                            let mut chunk = [0u8; 480];
                            for dst in chunk.chunks_exact_mut(2) {
                                let mut x = 0.0_f32;
                                for (k, i) in &mut voices {
                                    x += samples[*k as usize][*i];
                                    *i += 1;
                                }
                                dst.copy_from_slice(
                                    &((x.clamp(-1., 1.) * 28000.) as i16).to_le_bytes(),
                                );
                            }
                            voices.retain(|v| v.1 < 4800);
                            if child.stdin.as_mut().unwrap().write_all(&chunk).is_err() {
                                break;
                            }
                        }
                        drop(child.stdin.take());
                        let _ = child.wait();
                    }
                });
                tx
            })
            .try_send(kind);
    }
}
