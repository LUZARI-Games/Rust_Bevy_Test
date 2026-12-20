use bevy::{
    prelude::*,
    window::{CursorGrabMode, CursorOptions, MonitorSelection, PresentMode, WindowMode},
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
#[derive(Default, Copy, Clone, PartialEq, Eq, Debug)]
pub enum Page {
    #[default]
    Off,
    Home,
    Options,
    Graphics,
    Quit,
}
use Page::*;
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Prefs {
    pub de: bool,
    pub sensitivity: u8,
    pub fps: bool,
    pub shadow: u8,
    pub aa: u8,
    pub cap: u8,
    pub vsync: bool,
    pub full: bool,
    pub fov: u8,
}
const LIMITS: [u32; 7] = [0, 30, 40, 45, 60, 90, 120];
impl Default for Prefs {
    fn default() -> Self {
        Self {
            de: false,
            sensitivity: 100,
            fps: true,
            shadow: 1,
            aa: 0,
            cap: 0,
            vsync: true,
            full: false,
            fov: 72,
        }
    }
}
impl Prefs {
    fn encode(self) -> String {
        format!(
            "H07v1 {} {} {} {} {} {} {} {} {}\n",
            self.de as u8,
            self.sensitivity,
            self.fps as u8,
            self.shadow as u8,
            self.aa,
            self.cap,
            self.vsync as u8,
            self.full as u8,
            self.fov
        )
    }
    fn decode(s: &str) -> Option<Self> {
        let mut t = s.split_whitespace();
        if t.next()? != "H07v1" {
            return None;
        }
        let v = t
            .map(str::parse::<u8>)
            .collect::<Result<Vec<_>, _>>()
            .ok()?;
        if v.len() != 9
            || [0, 2, 4, 6, 7].iter().any(|&i| v[i] > 1)
            || !(25..=200).contains(&v[1])
            || v[3] > 2
            || v[5] as usize >= LIMITS.len()
            || !(50..=100).contains(&v[8])
        {
            return None;
        }
        Some(Self {
            de: v[0] != 0,
            sensitivity: v[1],
            fps: v[2] != 0,
            shadow: v[3],
            aa: v[4],
            cap: v[5],
            vsync: v[6] != 0,
            full: v[7] != 0,
            fov: v[8],
        })
    }
    fn preset(self) -> usize {
        match (self.shadow, self.aa) {
            (0, 0) => 0,
            (1, 0) => 1,
            (2, 1) => 2,
            _ => 3,
        }
    }
    pub fn tr<'a>(&self, en: &'a str, de: &'a str) -> &'a str {
        if self.de {
            de
        } else {
            en
        }
    }
}
#[derive(Resource, Default)]
pub struct Menu {
    pub page: Page,
    pub prefs: Prefs,
    sel: usize,
    path: PathBuf,
    mouse: Option<Vec2>,
    failed: bool,
    pub changed_page: bool,
}
impl Menu {
    pub fn load(path: PathBuf) -> Self {
        let prefs = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| Prefs::decode(&s))
            .unwrap_or_default();
        Self {
            prefs,
            path,
            ..default()
        }
    }
    fn save(&mut self) {
        let tmp = self
            .path
            .with_extension(format!("tmp-{}", std::process::id()));
        self.failed = std::fs::write(&tmp, self.prefs.encode())
            .and_then(|_| std::fs::rename(tmp, &self.path))
            .is_err()
    }
    fn count(&self) -> usize {
        match self.page {
            Off => 0,
            Home => 3,
            Options => 4,
            Graphics => 9,
            Quit => 2,
        }
    }
    fn go(&mut self, page: Page, sel: usize) {
        self.page = page;
        self.sel = sel;
        self.changed_page = true;
    }
    fn back(&mut self) {
        match self.page {
            Off => self.go(Home, 0),
            Home => self.go(Off, 0),
            Options => self.go(Home, 1),
            Graphics => self.go(Options, 0),
            Quit => self.go(Home, 2),
        }
    }
    fn action(&mut self, d: i32) -> bool {
        let v = &mut self.prefs;
        let cycle = |x: u8, len: i32| (x as i32 + d).rem_euclid(len) as u8;
        match (self.page, self.sel) {
            (Home, 0) | (Options, 3) | (Graphics, 8) | (Quit, 0) => self.back(),
            (Home, 1) => self.go(Options, 0),
            (Home, 2) => self.go(Quit, 0),
            (Quit, 1) => return true,
            (Options, 0) => self.go(Graphics, 0),
            (Options, 1) => v.de = !v.de,
            (Options, 2) => v.sensitivity = (v.sensitivity as i32 + 5 * d).clamp(25, 200) as u8,
            (Graphics, 0) => {
                let x = cycle(v.preset().min(2) as u8, 3);
                v.shadow = x;
                v.aa = (x == 2) as u8;
            }
            (Graphics, 1) => v.full = !v.full,
            (Graphics, 2) => v.vsync = !v.vsync,
            (Graphics, 3) => v.cap = cycle(v.cap, LIMITS.len() as i32),
            (Graphics, 4) => v.aa = cycle(v.aa, 2),
            (Graphics, 5) => v.shadow = cycle(v.shadow, 3),
            (Graphics, 6) => v.fov = (v.fov as i32 + d * 2).clamp(50, 100) as u8,
            (Graphics, 7) => v.fps = !v.fps,
            _ => {}
        }
        false
    }
}
fn layout(w: &Window, count: usize) -> (f32, f32, f32) {
    let scale = (w.height() / 680.).min(w.width() / 620.).min(2.);
    (
        scale,
        (w.width() - 540. * scale) / 2.,
        (w.height() - (195. + count as f32 * 49.) * scale) / 2.,
    )
}
pub fn input(
    mut menu: ResMut<Menu>,
    w: Single<&Window>,
    keys: Res<ButtonInput<KeyCode>>,
    buttons: Res<ButtonInput<MouseButton>>,
    mut cursor: Single<&mut CursorOptions>,
    mut exit: MessageWriter<AppExit>,
) {
    let m = &mut *menu;
    m.changed_page = false;
    if !w.focused {
        return;
    }
    let pos = w.cursor_position();
    let moved = pos != m.mouse;
    m.mouse = pos;
    let old = m.prefs;
    let key = |k| keys.just_pressed(k);
    if key(KeyCode::Escape) {
        m.back()
    } else if m.page != Off {
        let n = m.count();
        let (scale, x, y) = layout(&w, n);
        let click = buttons.just_pressed(MouseButton::Left);
        let mut act = 0;
        if let Some(pos) = pos.filter(|_| moved || click) {
            let local = (pos - Vec2::new(x, y)) / scale;
            let line = (local.y - 111.) / 49.;
            if (22.0..518.).contains(&local.x)
                && line >= 0.
                && line < n as f32
                && line.fract() < 0.93
            {
                m.sel = line as usize;
                if click {
                    act = if (282.0..360.).contains(&local.x) {
                        -1
                    } else {
                        1
                    };
                }
            }
        }
        if key(KeyCode::ArrowUp) || key(KeyCode::KeyW) {
            m.sel = (m.sel + n - 1) % n
        }
        if key(KeyCode::ArrowDown) || key(KeyCode::KeyS) {
            m.sel = (m.sel + 1) % n
        }
        if key(KeyCode::Enter) || key(KeyCode::Space) || key(KeyCode::NumpadEnter) {
            act = 1
        }
        if (m.page == Graphics && m.sel < 8) || (m.page == Options && (1..=2).contains(&m.sel)) {
            if key(KeyCode::ArrowRight) || key(KeyCode::KeyD) {
                act = 1
            }
            if key(KeyCode::ArrowLeft) || key(KeyCode::KeyA) {
                act = -1
            }
        }
        if act != 0 && m.action(act) {
            exit.write(AppExit::Success);
        }
    }
    if m.changed_page {
        cursor.visible = m.page != Off;
        cursor.grab_mode = if cursor.visible {
            CursorGrabMode::None
        } else {
            CursorGrabMode::Locked
        };
    }
    if old != m.prefs {
        m.save()
    }
}
pub fn graphics(
    menu: Res<Menu>,
    mut w: Single<&mut Window>,
    mut shadows: ResMut<bevy::light::DirectionalLightShadowMap>,
    mut light: Single<&mut DirectionalLight>,
    mut cam: Single<(&mut Projection, &mut Msaa), With<Camera3d>>,
    mut prev: Local<Option<Prefs>>,
) {
    let p = menu.prefs;
    if *prev == Some(p) {
        return;
    }
    if prev.is_none_or(|old| old.full != p.full) {
        w.mode = if p.full {
            WindowMode::BorderlessFullscreen(MonitorSelection::Current)
        } else {
            WindowMode::Windowed
        };
    }
    w.present_mode = if p.vsync {
        PresentMode::AutoVsync
    } else {
        PresentMode::AutoNoVsync
    };
    light.shadow_maps_enabled = p.shadow != 0;
    shadows.size = if p.shadow == 2 { 2048 } else { 1024 };
    if let Projection::Perspective(lens) = &mut *cam.0 {
        lens.fov = (p.fov as f32).to_radians();
    }
    *cam.1 = [Msaa::Off, Msaa::Sample4][p.aa as usize];
    *prev = Some(p);
}
pub fn pace(m: Res<Menu>, mut last: Local<Option<Instant>>) {
    let limit = LIMITS[m.prefs.cap as usize];
    if limit != 0 {
        if let Some(prev) = *last {
            let delay = Duration::from_secs_f64(1. / limit as f64).saturating_sub(prev.elapsed());
            if !delay.is_zero() {
                std::thread::sleep(delay)
            }
        }
    }
    *last = Some(Instant::now());
}
#[derive(Component)]
pub struct Overlay;
pub fn draw(
    mut c: Commands,
    menu: Res<Menu>,
    w: Single<&Window>,
    old: Query<Entity, With<Overlay>>,
    mut cache: Local<Option<(Page, Prefs, usize, bool, Vec2)>>,
    mut fonts: ResMut<Assets<Font>>,
    mut handle: Local<Option<Handle<Font>>>,
) {
    let m = &*menu;
    let key = (m.page, m.prefs, m.sel, m.failed, w.size());
    if *cache == Some(key) {
        return;
    }
    *cache = Some(key);
    for e in &old {
        c.entity(e).despawn();
    }
    if m.page == Off {
        return;
    }
    let font = handle
        .get_or_insert_with(|| {
            fonts.add(Font::from_bytes(
                include_bytes!("DMSans_700Bold.ttf").to_vec(),
            ))
        })
        .clone();
    let p = m.prefs;
    let t = |a: &'static str, b: &'static str| p.tr(a, b);
    let on = |flag: bool| if flag { t("On", "An") } else { t("Off", "Aus") };
    let title = match m.page {
        Home => t("Game menu", "Spielmenü"),
        Options => t("Settings", "Einstellungen"),
        Graphics => t("Graphics", "Grafik"),
        _ => t("Leave session?", "Sitzung verlassen?"),
    };
    let rows: Vec<(&str, String)> = match m.page {
        Home => vec![
            (t("Resume", "Fortsetzen"), String::new()),
            (t("Settings", "Einstellungen"), String::new()),
            (t("Quit game", "Spiel beenden"), String::new()),
        ],
        Options => vec![
            (t("Graphics", "Grafik"), String::new()),
            (t("Language", "Sprache"), t("English", "Deutsch").into()),
            (
                t("Mouse sensitivity", "Mausempfindlichkeit"),
                format!("{} %", p.sensitivity),
            ),
            (t("Back", "Zurück"), String::new()),
        ],
        Graphics => vec![
            (
                t("Quality preset", "Qualitätsprofil"),
                [
                    t("Performance", "Leistung"),
                    t("Balanced", "Ausgewogen"),
                    t("High", "Hoch"),
                    t("Custom", "Individuell"),
                ][p.preset()]
                .into(),
            ),
            (
                t("Display mode", "Anzeigemodus"),
                if p.full {
                    t("Borderless", "Vollbild")
                } else {
                    t("Windowed", "Fenster")
                }
                .into(),
            ),
            ("VSync", on(p.vsync).into()),
            (
                t("Frame limit", "FPS-Limit"),
                if p.cap == 0 {
                    t("Unlimited", "Unbegrenzt").into()
                } else {
                    format!("{} FPS", LIMITS[p.cap as usize])
                },
            ),
            (
                t("Anti-aliasing", "Kantenglättung"),
                if p.aa == 0 { on(false) } else { "4x MSAA" }.into(),
            ),
            (
                t("Sun shadows", "Schatten"),
                [on(false), "1024", "2048"][p.shadow as usize].into(),
            ),
            (
                t("Vertical field of view", "Vertikales Sichtfeld"),
                format!("{}°", p.fov),
            ),
            (t("Show FPS", "FPS anzeigen"), on(p.fps).into()),
            (t("Back", "Zurück"), String::new()),
        ],
        _ => vec![
            (t("Cancel", "Abbrechen"), String::new()),
            (t("Quit to desktop", "Zum Desktop"), String::new()),
        ],
    };
    let (s, x, y) = layout(&w, rows.len());
    let root = c
        .spawn((
            Overlay,
            GlobalZIndex(10),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..default()
            },
            BackgroundColor(Color::srgba(0.01, 0.038, 0.07, 0.62)),
        ))
        .id();
    let mut item = |dx: f32,
                    dy: f32,
                    width: f32,
                    height: f32,
                    bg: Color,
                    txt: &str,
                    size: f32,
                    fg: Color,
                    alignment: JustifyContent| {
        let mut e = c.spawn((
            ChildOf(root),
            Node {
                position_type: PositionType::Absolute,
                left: px(x + s * dx),
                top: px(y + s * dy),
                width: px(s * width),
                height: px(s * height),
                align_items: AlignItems::Center,
                justify_content: alignment,
                ..default()
            },
            BackgroundColor(bg),
        ));
        if !txt.is_empty() {
            e.with_child((
                Text::new(txt),
                TextFont {
                    font: font.clone().into(),
                    font_size: FontSize::Px(size * s),
                    ..default()
                },
                TextColor(fg),
            ));
        }
    };
    let dark = Color::srgb_u8(13, 25, 36);
    let soft = Color::srgb_u8(159, 184, 199);
    let blue = Color::srgb_u8(96, 219, 239);
    let orange = Color::srgb_u8(255, 172, 78);
    let clear = Color::NONE;
    let white = Color::srgb_u8(235, 243, 250);
    let left = JustifyContent::Start;
    let center = JustifyContent::Center;
    let bottom = 111. + 49. * rows.len() as f32;
    item(0., 0., 540., bottom + 84., dark, "", 0., white, left);
    item(0., 0., 80., 5., orange, "", 0., white, left);
    item(
        25.,
        17.,
        260.,
        27.,
        clear,
        "H A N G A R    /    0 7",
        14.,
        blue,
        left,
    );
    item(
        286.,
        17.,
        228.,
        27.,
        clear,
        t("CO-OP   /   LIVE", "KOOP   /   LIVE"),
        13.,
        soft,
        JustifyContent::End,
    );
    item(24., 39., 500., 58., clear, title, 35., white, left);
    for (i, (label, value)) in rows.into_iter().enumerate() {
        let hi = i == m.sel;
        let yy = 111. + 49. * i as f32;
        let ink = if hi { dark } else { white };
        item(
            22.,
            yy,
            496.,
            44.,
            if hi { blue } else { Color::srgb_u8(31, 48, 62) },
            "",
            0.,
            ink,
            left,
        );
        item(39., yy, 255., 44., clear, label, 18., ink, left);
        if !value.is_empty() {
            item(292., yy, 42., 44., clear, "‹", 26., ink, center);
            item(333., yy, 139., 44., clear, &value, 17., ink, center);
        }
        item(471., yy, 42., 44., clear, "›", 26., ink, center);
    }
    let info = if m.failed {
        t("Could not save preferences", "Speichern fehlgeschlagen")
    } else if matches!(m.page, Home | Quit) {
        t(
            "The session stays live while this menu is open.",
            "Die Sitzung läuft im Menü weiter.",
        )
    } else {
        t(
            "Changes are applied and saved automatically.",
            "Änderungen werden sofort gespeichert.",
        )
    };
    item(
        24.,
        bottom + 5.,
        495.,
        31.,
        clear,
        info,
        15.,
        if m.failed { orange } else { soft },
        left,
    );
    item(
        24.,
        bottom + 38.,
        495.,
        28.,
        clear,
        t(
            "W/S  Navigate      A/D  Adjust      Enter  Select      Esc  Back",
            "W/S  Auswahl     A/D  Ändern     Enter  OK     Esc  Zurück",
        ),
        14.,
        white,
        left,
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn menu_path() {
        let mut m = Menu::default();
        m.back();
        m.sel = 1;
        m.action(1);
        m.sel = 1;
        m.action(1);
        assert!(m.prefs.de);
        m.sel = 0;
        m.action(1);
        assert_eq!(m.page, Graphics);
        m.action(1);
        assert_eq!(m.prefs.preset(), 2);
        m.back();
        m.back();
        m.back();
        assert_eq!(m.page, Off);
    }
    #[test]
    fn roundtrip() {
        let mut m = Menu::default();
        m.go(Graphics, 0);
        for i in 0..8 {
            m.sel = i;
            for _ in 0..20 {
                m.action(-1);
                assert_eq!(Prefs::decode(&m.prefs.encode()), Some(m.prefs));
            }
        }
        assert!(Prefs::decode("H07v1 1 50 0 1 0 200 1 0 77").is_none());
    }
}
pub fn status(s: &str, de: bool) -> &str {
    if de {
        return s;
    }
    match s {
        "Bitte neu starten" => "Please restart",
        "Pruefe GitHub ..." => "Checking GitHub ...",
        "Linux-Prozess nicht gefunden" => "Process unavailable",
        "Update fehlgeschlagen" => "Update failed",
        "Zuerst einrichten.sh ausfuehren" => "Run setup first",
        "repo.txt pruefen" => "Check repo.txt",
        "GitHub CLI fehlt" => "GitHub CLI missing",
        "Update laeuft im zweiten Fenster" => "Updating in other window",
        "Kein Release oder GitHub-Zugriff fehlt" => "No release or access",
        "Unbekanntes Release" => "Unknown release",
        "Manifest fehlt" => "Manifest missing",
        "Manifest ungueltig" => "Invalid manifest",
        "Bereits aktuell" => "Up to date",
        "Konfiguration fehlt" => "Config missing",
        "Konfiguration beschaedigt" => "Invalid config",
        "Download fehlgeschlagen" => "Download failed",
        "Pruefsumme falsch" => "Checksum failed",
        "Entpacken fehlgeschlagen" => "Could not extract",
        "Build nicht kompatibel" => "Incompatible build",
        "Konfiguration abgelehnt" => "Config rejected",
        "Live-Update installiert" => "Live update applied",
        _ => s,
    }
}
