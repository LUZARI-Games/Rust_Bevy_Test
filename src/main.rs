mod combat;
mod shooter;
use shooter::Gun;
mod options;
use options::{Menu, Page};
mod sim;
use bevy::{
    input::mouse::AccumulatedMouseMotion,
    light::CascadeShadowConfigBuilder,
    prelude::*,
    window::{CursorGrabMode, CursorOptions},
};
use sim::*;
use std::{
    net::{Ipv4Addr, SocketAddr},
    path::PathBuf,
    time::Instant,
};
#[derive(Resource)]
struct Game {
    net: Link,
    path: PathBuf,
    checked: Instant,
    bad: bool,
    revision: u32,
    pitch: f32,
    hud: bool,
}
#[derive(Component)]
enum Part {
    Box(usize, u8),
    Door,
    Plate(usize),
    Pilot(Vec3),
    Lamp,
}
#[derive(Resource)]
struct Palette(Vec<Handle<StandardMaterial>>);
#[derive(Component)]
struct Hud(usize);
#[derive(Resource, Default)]
struct Patch {
    worker: Option<std::thread::JoinHandle<String>>,
    status: String,
}
fn update_key(keys: Res<ButtonInput<KeyCode>>, mut p: ResMut<Patch>, mut g: ResMut<Game>) {
    use std::os::unix::{fs::MetadataExt, process::CommandExt};
    use std::process::Command;
    if p.worker.as_ref().is_some_and(|x| x.is_finished()) {
        let status = p.worker.take().unwrap().join().unwrap_or_default();
        eprintln!("Update: {}", options::status(&status, false));
        if status == "RESTART" {
            let err = Command::new(g.path.with_file_name("hangar07"))
                .args(std::env::args_os().skip(1))
                .exec();
            eprintln!("{err}");
            p.status = "Bitte neu starten".into();
        } else {
            p.status = status;
        }
    }
    if p.worker.is_none() && keys.just_pressed(KeyCode::KeyU) {
        g.hud = true;
        p.status = "Pruefe GitHub ...".into();
        let dir = g.path.parent().unwrap().to_owned();
        p.worker = Some(std::thread::spawn(move || {
            let Ok(md) = std::fs::metadata("/proc/self/exe") else {
                return "Linux-Prozess nicht gefunden".into();
            };
            let res = Command::new("bash")
                .current_dir(dir)
                .args([
                    "-c",
                    include_str!("update.sh"),
                    "hangar-update",
                    &format!("{}:{}", md.dev(), md.ino()),
                ])
                .output();
            if let Ok(o) = res {
                if !o.status.success() {
                    eprintln!("{}", String::from_utf8_lossy(&o.stderr));
                }
                let msg = String::from_utf8_lossy(&o.stdout).trim().to_owned();
                if !msg.is_empty() && (msg != "RESTART" || o.status.success()) {
                    return msg;
                }
            }
            "Update fehlgeschlagen".into()
        }));
    }
}
fn main() {
    if std::env::args().nth(1).as_deref() == Some("--check-config") {
        let ok = std::env::args_os()
            .nth(2)
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| Layout::read(&s))
            .is_some();
        std::process::exit(if ok { 0 } else { 1 });
    }
    let arg = std::env::args().nth(1);
    if arg.as_deref() == Some("--help") {
        println!("Host: ./hangar07   |   Guest: ./hangar07 192.168.1.10   |   UDP 37007");
        return;
    }
    let server = arg.map(|ip| {
        SocketAddr::from((
            ip.parse::<Ipv4Addr>().expect("Enter the host IPv4 address"),
            PORT,
        ))
    });
    let net = Link::new(server, PORT)
        .expect("UDP unavailable. If hosting already, join with ./hangar07 127.0.0.1");
    let title = if net.host {
        "HANGAR 07    /    HOST"
    } else {
        "HANGAR 07    /    GUEST"
    };
    let path = std::env::current_exe()
        .unwrap()
        .with_file_name("hangar.cfg");
    if net.host && !path.exists() {
        let _ = std::fs::write(&path, DEFAULT_CFG);
    }
    App::new()
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: title.into(),
                resolution: (1152, 720).into(),
                ..default()
            }),
            ..default()
        }))
        .insert_resource(Game {
            net,
            path: path.clone(),
            checked: Instant::now() - std::time::Duration::from_secs(2),
            bad: false,
            revision: 0,
            pitch: 0.,
            hud: true,
        })
        .insert_resource(ClearColor(Color::srgb_u8(172, 202, 224)))
        .insert_resource(GlobalAmbientLight {
            color: Color::srgb_u8(219, 232, 255),
            brightness: 550.,
            ..default()
        })
        .insert_resource(Menu::load(path.with_file_name("preferences.ini")))
        .init_resource::<Patch>()
        .init_resource::<Gun>()
        .add_systems(Startup, (build, shooter::build))
        .add_systems(
            Update,
            (
                options::input,
                options::graphics,
                update_key,
                tick,
                render,
                shooter::animate,
                shooter::overlay,
                ui,
                options::draw,
            )
                .chain(),
        )
        .add_systems(Last, options::pace)
        .run();
}
fn build(
    mut c: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let cube = meshes.add(Cuboid::new(1., 1., 1.));
    let colors = [
        0x888f96u32,
        0xc0c7ca,
        0x354552,
        0x61717a,
        0xff9137,
        0x42dbff,
        0x5affa5,
        0xf3f7fa,
        0x172b38,
        0xe6b04d,
    ];
    let pal: Vec<_> = colors
        .into_iter()
        .enumerate()
        .map(|(i, k)| {
            let color = Color::srgb_u8((k >> 16) as u8, (k >> 8) as u8, k as u8);
            mats.add(StandardMaterial {
                base_color: color,
                perceptual_roughness: 0.76,
                unlit: matches!(i, 4..=7),
                ..default()
            })
        })
        .collect();
    scene_blocks(|x, y, z, w, h, d, m, rx, part| {
        let mut e = c.spawn((
            Mesh3d(cube.clone()),
            MeshMaterial3d(pal[m].clone()),
            Transform::from_xyz(x, y, z)
                .with_scale(Vec3::new(w, h, d))
                .with_rotation(Quat::from_rotation_x(rx)),
        ));
        if let Some(p) = part {
            e.insert(p);
        }
    });
    c.insert_resource(Palette(pal));
    c.spawn((
        DirectionalLight {
            illuminance: 11500.,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(5., 11., 4.).looking_at(Vec3::ZERO, Vec3::Y),
        CascadeShadowConfigBuilder {
            first_cascade_far_bound: 7.,
            maximum_distance: 40.,
            ..default()
        }
        .build(),
    ));
    c.spawn((
        Camera3d::default(),
        Transform::default(),
        Projection::Perspective(PerspectiveProjection {
            fov: 1.26,
            near: 0.025,
            ..default()
        }),
    ));
    for i in 0..4 {
        let mut node = Node {
            position_type: PositionType::Absolute,
            padding: UiRect::axes(px(14), px(9)),
            ..default()
        };
        match i {
            0 => {
                node.top = px(20);
                node.left = px(20)
            }
            1 => {
                node.top = px(20);
                node.right = px(20)
            }
            2 => {
                node.bottom = px(20);
                node.left = px(20)
            }
            _ => {
                node.top = percent(50);
                node.left = percent(50);
                node.padding = UiRect::all(px(0));
                node.width = px(5);
                node.height = px(5);
                node.margin = UiRect::all(px(-2))
            }
        }
        c.spawn((
            Hud(i),
            node,
            Text::default(),
            TextFont {
                font_size: FontSize::Px(if i == 0 { 18. } else { 15. }),
                ..default()
            },
            TextColor(if i == 1 {
                Color::srgb_u8(119, 229, 255)
            } else {
                Color::WHITE
            }),
            BackgroundColor(if i == 3 {
                Color::WHITE
            } else {
                Color::srgba(0.018, 0.066, 0.10, 0.91)
            }),
        ));
    }
}
fn tick(
    mut gun: ResMut<Gun>,
    scroll: Res<bevy::input::mouse::AccumulatedMouseScroll>,
    menu: Res<Menu>,
    mut game: ResMut<Game>,
    mut camera: Single<&mut Transform, With<Camera3d>>,
    window: Single<&Window>,
    mut cursor: Single<&mut CursorOptions>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
) {
    let g = &mut *game;
    let n = &mut g.net;
    let old = n.cfg;
    if n.host && (g.checked.elapsed().as_millis() > 250 || keys.just_pressed(KeyCode::F5)) {
        g.checked = Instant::now();
        let read = std::fs::read_to_string(&g.path)
            .ok()
            .and_then(|s| Layout::read(&s));
        g.bad = read.is_none();
        if let Some(layout) = read {
            n.cfg = layout
        }
    }
    if keys.just_pressed(KeyCode::F1) {
        g.hud = !g.hud
    }
    if menu.page == Page::Off && keys.just_pressed(KeyCode::Enter) && !menu.changed_page && n.host {
        n.reset();
        g.pitch = 0.;
    }
    let epoch = n.epoch;
    n.update();
    if n.epoch != epoch {
        g.pitch = 0.;
    }
    gun.reset(n.epoch);
    if n.cfg != old {
        g.revision += 1;
        println!("LIVE {} / {:?}", g.revision, n.cfg);
    }
    if cursor.visible || menu.changed_page {
        gun.block_trigger = true;
    }
    if menu.page == Page::Off && mouse.just_pressed(MouseButton::Left) && window.focused {
        cursor.grab_mode = CursorGrabMode::Locked;
        cursor.visible = false;
    }
    if menu.page != Page::Off || !window.focused {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
    let p = &mut n.me;
    let dt = time.delta_secs().min(0.1);
    let mut dir = Vec3::ZERO;
    let mut jump = false;
    let input = window.focused && menu.page == Page::Off && !menu.changed_page && n.arena.end == 0;
    if input {
        let axis = |a, b| keys.pressed(a) as i8 as f32 - keys.pressed(b) as i8 as f32;
        let delta = if cursor.visible {
            Vec2::ZERO
        } else {
            motion.delta * 0.0021 * (menu.prefs.sensitivity as f32 / 100.)
        };
        p.yaw += axis(KeyCode::ArrowLeft, KeyCode::ArrowRight) * dt * 2. - delta.x;
        g.pitch = (g.pitch + axis(KeyCode::ArrowUp, KeyCode::ArrowDown) * dt * 1.6 - delta.y)
            .clamp(-1.51, 1.51);
        let duck = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::ControlRight);
        p.stance(duck, dt);
        let speed = n.cfg.speed
            * if duck || p.crouch > 0. {
                1. - 0.52 * p.crouch
            } else if keys.pressed(KeyCode::ShiftLeft) {
                1.65
            } else {
                1.
            };
        dir = Quat::from_rotation_y(p.yaw)
            * Vec3::new(
                axis(KeyCode::KeyD, KeyCode::KeyA),
                0.,
                axis(KeyCode::KeyS, KeyCode::KeyW),
            )
            .normalize_or_zero()
            * speed;
        jump = keys.just_pressed(KeyCode::Space);
    }
    let steps = (dt * 120.).ceil().max(1.) as usize;
    let step = dt / steps as f32;
    for i in 0..steps {
        p.step(
            dir.x * step,
            dir.z * step,
            i == 0 && jump,
            step,
            n.open,
            &n.cfg,
        );
    }
    gun.update(
        g,
        dt,
        input,
        !cursor.visible,
        &keys,
        &mouse,
        scroll.delta.y,
        dir.length_squared() > 0. || jump,
    );
    let p = g.net.me;
    camera.translation = Vec3::new(
        p.x,
        p.y + 0.31 + (p.eye_height() - 0.31) * (1. - gun.death),
        p.z,
    );
    camera.rotation = Quat::from_euler(
        EulerRot::YXZ,
        p.yaw,
        g.pitch - gun.death * 0.23,
        gun.death * 1.24,
    );
}
fn render(
    g: Res<Game>,
    pal: Res<Palette>,
    time: Res<Time>,
    mut sun: Single<&mut DirectionalLight>,
    mut parts: Query<(
        &Part,
        &mut Transform,
        &mut Visibility,
        &mut MeshMaterial3d<StandardMaterial>,
    )>,
    mut last: Local<Option<Vec3>>,
) {
    let n = &g.net;
    let pads = n.pads();
    if sun.illuminance != n.cfg.sun {
        sun.illuminance = n.cfg.sun
    }
    let pilot = n.other.map(|p| {
        let v = Vec3::new(p.x, p.y, p.z);
        let now = last.unwrap_or(v);
        let pos = if now.distance(v) > 2. {
            v
        } else {
            now.lerp(v, 1. - (-28. * time.delta_secs()).exp())
        };
        (pos, Quat::from_rotation_y(p.yaw), p.crouch)
    });
    *last = pilot.map(|p| p.0);
    for (part, mut t, mut vis, mut m) in &mut parts {
        match *part {
            Part::Box(i, j) => {
                let target = crate_transform(n.cfg.boxes[i], j);
                if *t != target {
                    *t = target
                }
            }
            Part::Door => {
                *vis = if n.open {
                    Visibility::Hidden
                } else {
                    Visibility::Visible
                };
            }
            Part::Plate(i) => m.0 = pal.0[if pads[i] || n.open { 6 } else { 4 + i }].clone(),
            Part::Lamp => m.0 = pal.0[if n.open { 6 } else { 4 }].clone(),
            Part::Pilot(offset) => {
                if let Some((v, r, crouch)) = pilot {
                    *vis = Visibility::Visible;
                    let mut pose = offset;
                    if offset.y < 0.6 {
                        t.scale.y = 0.7 - 0.46 * crouch;
                        pose.y = t.scale.y * 0.5;
                        pose.z -= 0.075 * crouch;
                    } else {
                        pose.y -= 0.64 * crouch;
                        if offset.y < 1.1 {
                            pose.y += 0.12 * crouch;
                        }
                    }
                    t.translation = v + r * pose;
                    t.rotation = r;
                } else {
                    *vis = Visibility::Hidden;
                }
            }
        }
    }
}
fn ui(
    gun: Res<Gun>,
    menu: Res<Menu>,
    patch: Res<Patch>,
    g: Res<Game>,
    cursor: Single<&CursorOptions>,
    mut texts: Query<(&Hud, &mut Text, &mut Visibility)>,
    time: Res<Time<Real>>,
    mut stat: Local<(f32, u32, u32)>,
) {
    stat.0 += time.delta_secs();
    stat.1 += 1;
    if stat.0 >= 0.5 {
        stat.2 = (stat.1 as f32 / stat.0).round() as u32;
        stat.0 = 0.;
        stat.1 = 0;
    }
    let n = &g.net;
    for (h, mut text, mut vis) in &mut texts {
        *vis = if g.hud && menu.page == Page::Off {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };
        let t = |a: &'static str, b: &'static str| menu.prefs.tr(a, b);
        let value = match h.0 {
            0 => {
                let left = n.arena.guards.iter().filter(|g| g.hp > 0).count();
                format!(
                    "HANGAR 07    /    {}    /    {}  {} / 5\n{}",
                    if n.host { "HOST" } else { t("GUEST", "GAST") },
                    t("GUARDS", "WACHEN"),
                    left,
                    t(
                        "Clear the hangar   /   Enter: host restart",
                        "Halle sichern   /   Enter: Host-Neustart"
                    )
                )
            }
            1 => format!(
                "{}{}\n{}     /     {:.1} m/s",
                if n.other.is_some() {
                    "2 / 2"
                } else if n.host {
                    "1 / 2"
                } else {
                    t("Connecting ...", "Verbinde ...")
                },
                if menu.prefs.fps {
                    format!("    /    {} FPS", stat.2)
                } else {
                    String::new()
                },
                if g.bad {
                    t("CFG ERROR", "CFG FEHLER").to_string()
                } else {
                    format!("LIVE {:02}", g.revision)
                },
                n.cfg.speed
            ),
            2 => format!(
                "HP {:03}    /    {}    {} / {}    {}    {}\n{}    1 / 2    {}    R {}    {}    U Update",
                n.arena.hp[(!n.host) as usize],
                if gun.weapon == 0 {
                    "MG-30"
                } else {
                    t("PISTOL", "PISTOLE")
                },
                gun.ammo[gun.weapon],
                combat::MAG[gun.weapon],
                if gun.reload > 0. {
                    t("RELOADING", "NACHLADEN")
                } else {
                    ""
                },
                options::status(&patch.status, menu.prefs.de),
                if cursor.visible {
                    t("Click to aim", "Klick zum Zielen")
                } else {
                    t("LMB Fire    RMB Aim", "LMT Feuer   RMT Zielen")
                },
                t("Wheel", "Mausrad"),
                t("Reload", "Nachladen"), if n.me.crouch>0. {t("[CROUCHED]","[GEDUCKT]")}else{t("Ctrl Crouch","Strg Ducken")}
            ),
            _ => continue,
        };
        if text.0 != value {
            text.0 = value;
        }
    }
}

fn crate_transform([x, z, w, d, h]: [f32; 5], part: u8) -> Transform {
    // The lid owns the top surface. Keep its top at the collision height.
    let body = h - 0.09;
    let (y, size) = match part {
        0 => (body / 2., Vec3::new(w, body, d)),
        1 => (h - 0.045, Vec3::new(w + 0.008, 0.09, d + 0.008)),
        _ => (h - 0.15, Vec3::new(w + 0.01, 0.034, d + 0.01)),
    };
    Transform::from_xyz(x, y, z).with_scale(size)
}

fn scene_blocks(mut block: impl FnMut(f32, f32, f32, f32, f32, f32, usize, f32, Option<Part>)) {
    macro_rules! b {
        ($x:expr,$y:expr,$z:expr,$w:expr,$h:expr,$d:expr,$m:expr) => {
            block($x, $y, $z, $w, $h, $d, $m, 0., None)
        };
    }
    b!(0., -0.18, 0., 20., 0.36, 28., 0);
    for i in -9..=9 {
        b!(i as f32, 0.0005, 0., 0.012, 0.003, 27.996, 3);
    }
    for i in -13..=13 {
        b!(0., 0.003, i as f32, 20., 0.002, 0.012, 3);
    }
    for s in [-1., 1.] {
        b!(0., 3.5, s * 14.15, 20., 7., 0.3, 1);
        b!(s * 10.15, 3.5, 0., 0.3, 7., 28., 1);
        b!(s * 9.96, 0.415, 0., 0.06, 0.85, 27.99, 2);
        b!(s * 9.945, 4.7, 0., 0.09, 0.32, 27.99, 3);
        b!(s * 6.25, 3.5, -10.5, 7.5, 7., 0.6, 1);
        b!(s * 2.7, 2., -10.125, 0.4, 4., 0.15, 2);
        b!(s * 1.98, 0.013, -11.8, 0.07, 0.014, 4., 7);
        b!(s * 7., 0.98, -6.5, 4., 1.96, 7., 3);
        b!(s * 7., 1.98, -6.5, 4.01, 0.04, 7., 1);
        let a = 0.25f32.atan();
        block(s * 7., 0.94, 1., 3.99, 0.116, 8.246, 1, a, None);
        for x in [5.12, 8.88] {
            block(s * x, 1.012, 1., 0.09, 0.012, 8.24, 2, a, None);
        }
        for n in 0..8 {
            let z = n as f32 - 2.5;
            block(s * 7., floor(7., z) + 0.01, z, 3.7, 0.01, 0.045, 3, a, None);
        }
        let col = if s < 0. { 4 } else { 5 };
        for k in 0..7 {
            b!(s * 7., 0.012, 5.6 + k as f32 * 0.8, 0.12, 0.01, 0.45, col);
        }
        b!(s * 7., 3.9, -10.15, 2.7, 3.55, 0.12, 2);
        b!(s * 7., 5.72, -10.14, 2.7, 0.09, 0.14, col);
        // Geometric A and B beacons
        let rows = if s < 0. {
            [14, 17, 17, 31, 17, 17, 17]
        } else {
            [30, 17, 17, 30, 17, 17, 30]
        };
        for (i, row) in rows.iter().enumerate() {
            for j in 0..5 {
                if row & (16 >> j) != 0 {
                    b!(
                        s * 7. + (j - 2) as f32 * 0.32,
                        4.91 - i as f32 * 0.32,
                        -10.06,
                        0.32,
                        0.32,
                        0.06,
                        col
                    );
                }
            }
        }
        b!(s * 7., 2.024, -6., 2.8, 0.048, 2.8, 8);
        block(
            s * 7.,
            2.056,
            -6.,
            2.5,
            0.022,
            2.5,
            col,
            0.,
            Some(Part::Plate(if s < 0. { 0 } else { 1 })),
        );
        for n in 0..5 {
            b!(s * 7., 2.07, -6.8 + n as f32 * 0.4, 1.7, 0.01, 0.055, 2);
        }
    }
    for i in -2..=2 {
        let z = i as f32 * 5.;
        for s in [-1., 1.] {
            b!(s * 9.912, 3.59, z, 0.164, 7.22, 0.38, 2);
            b!(s * 9.79, 4., z, 0.08, 2., 0.12, 7);
        }
        b!(0., 7.1, z, 19.98, 0.36, 0.48, 2);
        b!(0., 6.9, z, 8., 0.06, 0.16, 7);
    }
    b!(0., 5.5, -10.5, 5., 3., 0.6, 2);
    block(0., 2., -10.5, 5., 4., 0.4, 3, 0., Some(Part::Door));
    block(0., 4.22, -10.16, 4.6, 0.115, 0.15, 4, 0., Some(Part::Lamp));
    for (i, row) in [0b1110111, 0b1010001, 0b1010010, 0b1010010, 0b1110010]
        .iter()
        .enumerate()
    {
        for j in 0..7 {
            if row & (64 >> j) != 0 {
                b!(
                    (j - 3) as f32 * 0.24,
                    5.95 - i as f32 * 0.24,
                    -10.15,
                    0.24,
                    0.24,
                    0.11,
                    7
                );
            }
        }
    }
    b!(0., 0.008, -12.7, 4.4, 0.016, 2.1, 6);
    for i in 0..6 {
        for j in 0..3 {
            block(
                0.,
                0.,
                0.,
                1.,
                1.,
                1.,
                [3, 1, 9][j],
                0.,
                Some(Part::Box(i, j as u8)),
            );
        }
    }
    for (x, y, z, w, h, d, m) in [
        (0., 1., 0., 0.54, 0.75, 0.36, 2),
        (0., 1.59, 0., 0.46, 0.44, 0.46, 1),
        (0., 1.61, -0.23, 0.41, 0.17, 0.05, 8),
        (0., 1.22, 0., 0.56, 0.12, 0.4, 5),
        (-0.15, 0.35, 0., 0.21, 0.7, 0.26, 3),
        (0.15, 0.35, 0., 0.21, 0.7, 0.26, 3),
        (-0.36, 1., 0., 0.15, 0.56, 0.24, 1),
        (0.36, 1., 0., 0.15, 0.56, 0.24, 1),
    ] {
        block(
            0.,
            0.,
            0.,
            w,
            h,
            d,
            m,
            0.,
            Some(Part::Pilot(Vec3::new(x, y, z))),
        );
    }
}

#[cfg(test)]
mod geometry_tests {
    use super::*;

    // Compare co-oriented face planes, then check projected rectangles
    // on both sets of edge axes. Opposite faces and shared edges are fine.
    fn overlapping_faces(a: &Transform, b: &Transform) -> bool {
        const EPS: f32 = 0.00005;
        let delta = b.translation - a.translation;
        let axes = |t: &Transform| Vec3::AXES.map(|axis| t.rotation * axis);
        let (u, v) = (axes(a), axes(b));
        let span = |axis: Vec3, basis: &[Vec3; 3], size: Vec3| {
            (0..3)
                .map(|k: usize| axis.dot(basis[k]).abs() * size[k] * 0.5)
                .sum::<f32>()
        };
        // All scenery is either axis-aligned or tilted around X by the ramp angle.
        (0..3).any(|i: usize| {
            u[i].dot(v[i]) > 0.999999
                && (delta.dot(u[i]).abs() - (a.scale[i] - b.scale[i]).abs() * 0.5).abs() < EPS
                && (0..3).filter(|&j| j != i).all(|j| {
                    [u[j], v[j]].into_iter().all(|axis| {
                        delta.dot(axis).abs() + EPS
                            < span(axis, &u, a.scale) + span(axis, &v, b.scale)
                    })
                })
        })
    }

    #[test]
    fn no_coplanar_faces_in_default_hangar() {
        let layout = Layout::read(DEFAULT_CFG).unwrap();
        let mut scene = Vec::new();
        let mut pilot = Vec::new();
        scene_blocks(|x, y, z, w, h, d, _, rx, part| {
            let t = Transform::from_xyz(x, y, z)
                .with_rotation(Quat::from_rotation_x(rx))
                .with_scale(Vec3::new(w, h, d));
            match part {
                Some(Part::Box(i, j)) => scene.push(crate_transform(layout.boxes[i], j)),
                Some(Part::Pilot(offset)) => pilot.push(t.with_translation(offset)),
                _ => scene.push(t),
            }
        });
        let mut conflicts = Vec::new();
        for group in [&scene, &pilot] {
            for (i, a) in group.iter().enumerate() {
                for b in &group[..i] {
                    if overlapping_faces(a, b) {
                        conflicts.push((a.translation, b.translation));
                    }
                }
            }
        }
        assert!(conflicts.is_empty(), "Coplanar faces: {conflicts:?}");
    }
}
