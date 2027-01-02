//! Before take-off: pick a plane, and for the host, a battle.

use dogfight_rules::land::Map;
use dogfight_rules::message::{Mode, Settings, Stage, WeatherKind};
use dogfight_rules::planes::PLANES;
use glam::{Vec2, vec2};
use mumina_arcade_sdk::client;

use crate::game::Game;
use crate::gfx::text::Font::{Mono, Title};
use crate::gfx::ui::Align::{Left, Middle, Right};
use crate::gfx::ui::{Color, Page};
use crate::sound::Cue;

const SKILLS: [&str; 3] = ["Rookies", "Veterans", "Aces"];
const HOURS: [Option<u8>; 13] = [
    None,
    Some(0),
    Some(2),
    Some(4),
    Some(6),
    Some(8),
    Some(10),
    Some(12),
    Some(14),
    Some(16),
    Some(18),
    Some(20),
    Some(22),
];
const DATES: [(Option<u16>, &str); 13] = [
    (None, "Varied"),
    (Some(15), "Jan 15"),
    (Some(46), "Feb 15"),
    (Some(80), "Mar 21"),
    (Some(105), "Apr 15"),
    (Some(135), "May 15"),
    (Some(172), "Jun 21"),
    (Some(201), "Jul 20"),
    (Some(227), "Aug 15"),
    (Some(265), "Sep 22"),
    (Some(288), "Oct 15"),
    (Some(319), "Nov 15"),
    (Some(355), "Dec 21"),
];
const TEMPS: [Option<i8>; 13] = [
    None,
    Some(-25),
    Some(-20),
    Some(-15),
    Some(-10),
    Some(-5),
    Some(0),
    Some(5),
    Some(10),
    Some(15),
    Some(20),
    Some(25),
    Some(30),
];
const HUMS: [Option<u8>; 8] = [None, Some(15), Some(30), Some(45), Some(60), Some(75), Some(90), Some(100)];
const WEATHERS: [&str; WeatherKind::ALL.len()] = ["Varied", "Clear", "Mist", "Storm"];
const QUALITIES: [&str; 4] = ["Low", "Medium", "High", "Ultra"];

impl Game {
    /// Was this tapped? Also draws the hover.
    fn tapped(&self, page: &mut Page, at: Vec2, size: Vec2) -> bool {
        let inside = |p: Vec2| p.cmpge(at).all() && p.cmplt(at + size).all();
        if !self.touch && self.controls.mouse.is_some_and(inside) {
            page.panel(at, size, Color::WHITE.fade(0.10));
        }
        self.controls.taps.iter().any(|p| inside(*p))
    }

    fn button(&self, page: &mut Page, at: Vec2, size: Vec2, name: &str, color: Color) -> bool {
        page.panel(at, size, color);
        page.frame(at, size, 1.4, Color::WHITE.fade(0.35));
        page.text_in(
            at + vec2(size.x / 2., size.y / 2. + size.y * 0.21),
            size.y * 0.6,
            size.x - 20.,
            Middle,
            Color::WHITE,
            Title,
            name,
        );
        self.tapped(page, at, size)
    }

    /// A value with an arrow on each side. Returns the step to take.
    fn choice(&self, page: &mut Page, at: Vec2, wide: f32, name: &str, value: &str, on: bool) -> i32 {
        self.menu_rows.set(self.menu_rows.get() + 1);
        let mut step = 0;
        if self.menu_row == self.menu_rows.get() && !self.touch {
            page.panel(at + vec2(-10., -1.), vec2(wide + 20., 31.), Color::ORANGE.fade(0.30));
            page.frame(at + vec2(-10., -1.), vec2(wide + 20., 31.), 1.4, Color::ORANGE.fade(0.9));
            for key in &self.controls.pressed {
                step += match key.as_str() {
                    "ArrowRight" | "d" => 1,
                    "ArrowLeft" | "a" => -1,
                    _ => 0,
                };
            }
        }
        page.text(at + vec2(0., 20.), 16., Left, Color::DIM, Title, name);
        let right = at.x + wide;
        let color = if on { Color::WHITE } else { Color::DIM };
        page.text_in(vec2(right - 85., at.y + 20.), 17., 114., Middle, color, Title, value);
        if !on {
            return 0;
        }
        for (x, way) in [(right - 170., -1), (right - 26., 1)] {
            let corner = vec2(x, at.y);
            page.panel(corner, vec2(26., 28.), Color::WHITE.fade(0.08));
            page.text(corner + vec2(13., 21.), 21., Middle, Color::ORANGE, Title, if way < 0 { "<" } else { ">" });
            // Fingers are thick.
            if self.tapped(page, corner - vec2(5., 0.), vec2(36., 29.)) {
                step = way;
            }
        }
        step
    }

    /// A row of the menu with something to slide, in tenths. Keys, clicks, and dragging move it.
    fn slider(&self, page: &mut Page, at: Vec2, wide: f32, name: &str, tenths: u8) -> u8 {
        self.menu_rows.set(self.menu_rows.get() + 1);
        let mut now = i32::from(tenths);
        if self.menu_row == self.menu_rows.get() && !self.touch {
            page.panel(at + vec2(-10., -1.), vec2(wide + 20., 31.), Color::ORANGE.fade(0.30));
            page.frame(at + vec2(-10., -1.), vec2(wide + 20., 31.), 1.4, Color::ORANGE.fade(0.9));
            let hit = |names: &[&str]| self.controls.pressed.iter().any(|k| names.contains(&k.as_str()));
            now += i32::from(hit(&["ArrowRight", "d"])) - i32::from(hit(&["ArrowLeft", "a"]));
        }
        page.text(at + vec2(0., 20.), 16., Left, Color::DIM, Title, name);
        let (from, long) = (at + vec2(wide - 166., 11.), 122.);
        if let Some(finger) = self.controls.drag {
            let along = finger - from;
            if (-14. ..=long + 14.).contains(&along.x) && (-13. ..=19.).contains(&along.y) {
                now = (along.x / long * 10.).round() as i32;
            }
        }
        let now = now.clamp(0, 10) as u8;
        let part = f32::from(now) / 10. * long;
        page.fill(from, vec2(long, 6.), Color::WHITE.fade(0.14));
        page.fill(from, vec2(part, 6.), Color::ORANGE);
        page.fill(from + vec2(part - 4., -6.), vec2(8., 18.), Color::WHITE);
        page.text(vec2(at.x + wide, at.y + 20.), 15., Right, Color::WHITE, Title, &format!("{}%", now * 10));
        now
    }

    /// Up and down go through the planes, or through the settings once the focus is there.
    fn walk(&mut self) -> i32 {
        // As many as were drawn last time.
        let rows = self.menu_rows.take();
        let mut planes = 0;
        for key in &self.controls.pressed {
            let step = match key.as_str() {
                "ArrowDown" | "s" => 1,
                "ArrowUp" | "w" => -1,
                "Tab" => {
                    self.menu_row = usize::from(self.menu_row == 0 && rows > 0);
                    0
                }
                "ArrowRight" | "d" if self.menu_row == 0 && rows > 0 => {
                    self.menu_row = usize::MAX;
                    0
                }
                "Escape" => {
                    self.menu_row = 0;
                    0
                }
                _ => 0,
            };
            if self.menu_row == 0 {
                planes += step;
            } else if self.menu_row <= rows {
                self.menu_row = (self.menu_row as i32 - 1 + step).rem_euclid(rows as i32) as usize + 1;
            }
        }
        planes
    }

    pub fn menu(&mut self, page: &mut Page, seconds: f32) {
        let size = page.size;
        let left = 44.;
        let mut click = false;
        // Dark behind the words, clear where the plane is.
        let dark = Color(0.008, 0.02, 0.032, 0.80);
        page.fill(Vec2::ZERO, vec2(430., size.y), dark);
        page.fill(vec2(430., 0.), vec2(3., size.y), Color::ORANGE.fade(0.8));
        page.text(vec2(left, 74.), 62., Left, Color::WHITE, Title, "DOGFIGHT");
        let below = match self.settings.mode {
            Mode::Teams => "Two teams",
            Mode::Strike => "STRIKE    Best of 5    One life per round",
            Mode::Alone => "Everybody for themselves",
        };
        page.text(vec2(left + 2., 98.), 18., Left, Color::ORANGE, Title, below);

        // ---- Planes ----
        let columns = if self.touch { 2 } else { 1 };
        let rows = PLANES.len().div_ceil(columns) as f32;
        let row = ((size.y - 342.) / rows).clamp(26., 40.);
        let width = 370. / columns as f32;
        let cell = |i: u8| {
            vec2(left - 14. + (usize::from(i) % columns) as f32 * width, 116. + (usize::from(i) / columns) as f32 * row)
        };
        let button = vec2(width - 4., row - 3.);
        let step = self.walk();
        let enter = self.controls.hit(&["Enter", "Space"], None);
        let many = PLANES.len() as i32;
        let mut pick = (i32::from(self.prefs.plane) + step).rem_euclid(many) as u8;
        click |= step != 0;
        // The mark slides to the new row.
        self.menu_plane += (f32::from(pick) - self.menu_plane) * (seconds * 16.).min(1.);
        let highlight = if self.touch { cell(pick) } else { cell(0) + vec2(0., self.menu_plane * row) };
        page.panel(highlight, button, Color::ORANGE.fade(if self.menu_row == 0 { 0.85 } else { 0.45 }));
        for (i, plane) in (0_u8..).zip(&PLANES) {
            let at = cell(i);
            let on = i == pick;
            let color = if on { Color::WHITE } else { Color::DIM };
            page.text_in(at + vec2(12., row * 0.68), row * 0.62, width - 24., Left, color, Title, plane.name);
            if self.tapped(page, at, button) {
                click |= pick != i;
                pick = i;
            }
        }
        let queued = matches!(self.stage, Stage::Ready { .. }) && self.pilot(self.me).is_some_and(|p| p.ready);
        let changed = self.prefs.plane != pick;
        self.prefs.plane = pick;
        if queued && changed {
            self.fly();
        }
        let plane = &PLANES[usize::from(pick)];

        // ---- What it can do ----
        let mut y = 116. + row * rows + 16.;
        let key = if self.touch { "MOVE" } else { "J" };
        page.text(vec2(left, y), 14., Left, Color::ORANGE, Title, &format!("{key}   {}", plane.maneuver.name()));
        page.text_in(vec2(left + 344., y), 12., 190., Right, Color::HUD, Mono, plane.capability());
        y += 17.;
        page.text(vec2(left, y), 15., Left, Color::DIM, Title, plane.about);
        y += 12.;
        let bars = [
            ("Speed", (plane.top - 410.) / 270.),
            ("Turning", (plane.peak_turn_rate().to_degrees() - 10.) / 18.),
            ("Armor", (1.35 - plane.armor) / 0.72),
            ("Missiles", f32::from(plane.missiles) / 7.),
        ];
        for (k, (name, part)) in (0..).zip(bars) {
            let at = vec2(left + f32::from(k % 2_u8) * 178., y + f32::from(k / 2_u8) * 21.);
            page.text(at + vec2(0., 12.), 13., Left, Color::DIM, Title, name);
            page.fill(at + vec2(56., 5.), vec2(100., 5.), Color::WHITE.fade(0.14));
            page.fill(at + vec2(56., 5.), vec2(100. * part.clamp(0.08, 1.), 5.), Color::ORANGE);
        }
        y += 56.;
        let performance = format!(
            "{:.0} KM/H    {:.1} G    {:.1} DEG/S",
            plane.top * 3.6,
            plane.max_g,
            plane.peak_turn_rate().to_degrees(),
        );
        page.text_in(vec2(left, y), 14., 342., Left, Color::WHITE, Mono, &performance);
        y += 14.;
        let mut label = "FLY".to_string();
        if self.settings.mode == Mode::Strike {
            let wide = (size.x - 802.).min(330.);
            if wide > 140. {
                let at = vec2(456., 24.);
                page.panel(at, vec2(wide, 88.), Color::GLASS);
                let heading = if self.attacking() { "ATTACK THE RADAR" } else { "DEFEND THE RADAR" };
                let x = at.x + wide / 2.;
                page.text_in(vec2(x, 52.), 21., wide - 20., Middle, Color::ORANGE, Title, heading);
                page.text_in(
                    vec2(x, 76.),
                    16.,
                    wide - 20.,
                    Middle,
                    Color::WHITE,
                    Title,
                    "Three missile hits destroy the radar.",
                );
                page.text_in(
                    vec2(x, 97.),
                    16.,
                    wide - 20.,
                    Middle,
                    Color::WHITE,
                    Title,
                    "Either side wins by wiping out the other.",
                );
            }
            label = match self.stage {
                Stage::Ready { launch_ms: Some(t) } if queued => {
                    let seconds = ((f64::from(t) - self.sync.server_now(self.now)) / 1000.).max(0.).ceil();
                    format!("LAUNCH IN {seconds:.0}   /   CANCEL")
                }
                Stage::Ready { .. } if queued => "WAITING FOR RIVAL".into(),
                Stage::Ready { .. } => "READY".into(),
                _ => "JOIN NEXT ROUND".into(),
            };
        }
        let fly = self.button(page, vec2(left - 14., y), vec2(366., 52.), &label, Color(0.80, 0.33, 0.04, 0.95));
        if fly || enter {
            self.sounds.play(Cue::Kill, 0.8);
            if queued {
                self.stand_down();
            } else {
                self.fly();
            }
        }
        if self.settings.map != Map::Island {
            let at = vec2(left, size.y - if self.touch { 15. } else { 34. });
            page.text_in(
                at,
                13.,
                362.,
                Left,
                Color::DIM,
                Title,
                "Copernicus DEM  /  ESA WorldCover  /  © OpenStreetMap contributors",
            );
        }
        if !self.touch {
            page.text(
                vec2(left, size.y - 14.),
                13.,
                Left,
                Color::DIM.fade(0.8),
                Title,
                "Arrow keys choose, Tab goes to the settings, Enter flies.",
            );
        }

        click |= self.battle(page);
        if !self.touch {
            self.help(page);
        }
        if click {
            self.sounds.play(Cue::Click, 0.7);
        }
    }

    /// Settings of the battle and of this device, and the best pilots. True when something changed.
    fn battle(&mut self, page: &mut Page) -> bool {
        let size = page.size;
        let wide = 316.;
        let at = vec2(size.x - wide - 26., if self.touch { 8. } else { 24. });
        let host = self.me == self.host;
        let before = (self.settings, self.prefs);
        let high = 632.;
        page.panel(at, vec2(wide, high), Color(0.008, 0.02, 0.032, 0.74));
        let x = at.x + 18.;
        let inner = wide - 36.;
        page.text(vec2(x, at.y + 31.), 21., Left, Color::ORANGE, Title, "BATTLE");
        if !host {
            let text = format!("{} decides", self.name_of(self.host));
            page.text_in(vec2(x + inner, at.y + 30.), 14., 160., Right, Color::DIM, Title, &text);
        }
        let mut new = self.settings;
        let mut y = at.y + 43.;
        let now = Map::ALL.iter().position(|map| *map == new.map).unwrap_or(0);
        let step = self.choice(page, vec2(x, y), inner, "Map", new.map.layout().name, host);
        new.map = Map::ALL[(now as i32 + step).rem_euclid(Map::ALL.len() as i32) as usize];
        y += 29.;
        let modes = [(Mode::Teams, "Two teams"), (Mode::Strike, "Strike"), (Mode::Alone, "Alone")];
        let now = modes.iter().position(|(mode, _)| *mode == new.mode).unwrap_or(0);
        let step = self.choice(page, vec2(x, y), inner, "Mode", modes[now].1, host);
        new.mode = modes[(now as i32 + step).rem_euclid(modes.len() as i32) as usize].0;
        y += 29.;
        let planes = if new.planes == 0 { "No bots".into() } else { format!("Up to {}", new.planes) };
        let step = self.choice(page, vec2(x, y), inner, "Planes", &planes, host);
        new.planes = (i32::from(new.planes) + step * 2).clamp(0, 16) as u8;
        y += 29.;
        let step = self.choice(page, vec2(x, y), inner, "Bots", SKILLS[usize::from(new.skill.min(2))], host);
        new.skill = (i32::from(new.skill) + step).clamp(0, 2) as u8;
        y += 29.;
        if new.mode == Mode::Strike {
            self.choice(page, vec2(x, y), inner, "Rounds", "Untimed", false);
        } else {
            let step = self.choice(page, vec2(x, y), inner, "Minutes", &new.minutes.to_string(), host);
            new.minutes = (i32::from(new.minutes) + step).clamp(3, 20) as u8;
        }
        y += 29.;
        let now = HOURS.iter().position(|h| *h == new.hour).unwrap_or(0);
        let h_label = new.hour.map_or_else(|| "Varied".to_string(), |h| format!("{h:02}:00"));
        let step = self.choice(page, vec2(x, y), inner, "Time", &h_label, host);
        new.hour = HOURS[(now as i32 + step).rem_euclid(HOURS.len() as i32) as usize];
        y += 29.;
        let now = DATES.iter().position(|(d, _)| *d == new.day_of_year).unwrap_or(0);
        let step = self.choice(page, vec2(x, y), inner, "Date", DATES[now].1, host);
        new.day_of_year = DATES[(now as i32 + step).rem_euclid(DATES.len() as i32) as usize].0;
        y += 29.;
        let now = TEMPS.iter().position(|t| *t == new.temp_c).unwrap_or(0);
        let t_label = new.temp_c.map_or_else(|| "Auto".to_string(), |t| format!("{t:+} C"));
        let step = self.choice(page, vec2(x, y), inner, "Temp", &t_label, host);
        new.temp_c = TEMPS[(now as i32 + step).rem_euclid(TEMPS.len() as i32) as usize];
        y += 29.;
        let now = HUMS.iter().position(|h| *h == new.humidity).unwrap_or(0);
        let hum_label = new.humidity.map_or_else(|| "Auto".to_string(), |h| format!("{h}%"));
        let step = self.choice(page, vec2(x, y), inner, "Humidity", &hum_label, host);
        new.humidity = HUMS[(now as i32 + step).rem_euclid(HUMS.len() as i32) as usize];
        y += 29.;
        let now = WeatherKind::ALL.iter().position(|w| *w == new.weather).unwrap_or(0);
        let step = self.choice(page, vec2(x, y), inner, "Weather", WEATHERS[now], host);
        new.weather = WeatherKind::ALL[(now as i32 + step).rem_euclid(WEATHERS.len() as i32) as usize];
        for (label, flag, off, on) in [
            ("No HUD", &mut new.no_hud, "Off", "On"),
            ("Flares", &mut new.disco, "Classic", "Disco"),
            ("Miku mode", &mut new.miku, "Off", "On"),
        ] {
            y += 29.;
            if self.choice(page, vec2(x, y), inner, label, if *flag { on } else { off }, host) != 0 {
                *flag = !*flag;
            }
        }
        if new != self.settings {
            self.set(Settings { ..new });
        }

        y += 51.;
        page.text(vec2(x, y), 21., Left, Color::ORANGE, Title, "THIS DEVICE");
        y += 12.;
        let quality = QUALITIES[usize::from(self.prefs.quality.min(3))];
        let step = self.choice(page, vec2(x, y), inner, "Graphics", quality, true);
        if step != 0 {
            // Whoever chooses knows better.
            self.prefs.automatic = false;
            let next = (i32::from(self.prefs.quality) + step).clamp(0, 3);
            self.set_quality(next as u8);
        }
        y += 29.;
        self.prefs.volume = self.slider(page, vec2(x, y), inner, "Volume", self.prefs.volume);
        y += 29.;
        if self.choice(page, vec2(x, y), inner, "Music", if self.prefs.music { "On" } else { "Off" }, true) != 0 {
            self.prefs.music = !self.prefs.music;
        }
        y += 29.;
        let shake = ["Off", "Half", "Full"][usize::from(self.prefs.shake.min(2))];
        let step = self.choice(page, vec2(x, y), inner, "Shaking", shake, true);
        self.prefs.shake = (i32::from(self.prefs.shake) + step).clamp(0, 2) as u8;
        y += 29.;
        if self.choice(page, vec2(x, y), inner, "Voices", if self.prefs.voices { "On" } else { "Off" }, true) != 0 {
            self.prefs.voices = !self.prefs.voices;
        }
        y += 29.;
        let label = if self.touch { "Stick up" } else { "Up arrow" };
        let way = if self.prefs.climb { "Climbs" } else { "Dives" };
        if self.choice(page, vec2(x, y), inner, label, way, true) != 0 {
            self.prefs.climb = !self.prefs.climb;
        }
        // The key that moved the focus here is used up only now.
        if self.menu_row == usize::MAX {
            self.menu_row = 1;
        }

        if !self.aces.is_empty() {
            let rows = ((size.y - at.y - high - 80.) / 21.).clamp(0., 6.) as usize;
            let rows = rows.min(self.aces.len());
            if rows > 0 {
                let y = at.y + high + 10.;
                page.panel(vec2(at.x, y), vec2(wide, 46. + rows as f32 * 21.), Color(0.008, 0.02, 0.032, 0.74));
                page.text(vec2(x, y + 29.), 21., Left, Color::ORANGE, Title, "ACES OF THIS SERVER");
                for (k, ace) in self.aces.iter().take(rows).enumerate() {
                    let y = y + 50. + k as f32 * 21.;
                    page.text_in(vec2(x, y), 15., 170., Left, Color::WHITE, Title, &ace.name);
                    let text = format!("{} / {}", ace.kills, ace.deaths);
                    page.text(vec2(x + inner, y), 13., Right, Color::DIM, Mono, &text);
                }
            }
        }
        let close = vec2(size.x - 26. - 110., size.y - 50.);
        if self.button(page, close, vec2(110., 32.), "Leave", Color(0.2, 0.22, 0.24, 0.8)) {
            self.prefs.save();
            client::close();
        }
        before != (self.settings, self.prefs)
    }

    fn help(&self, page: &mut Page) {
        let keys = [
            ("Up  Down", "pitch"),
            ("Left  Right", "roll"),
            ("W  S", "faster, airbrake"),
            ("S + Pull", "High-G / G-override"),
            ("Shift", "afterburner"),
            ("J", "maneuver, again to cancel"),
            ("Q  E", "nose left and right"),
            ("Space", "gun"),
            ("Enter  F", "missile, once it is locked"),
            ("X  C", "flares against missiles"),
            ("Z", "hold to follow your missile"),
            ("V  T  Tab", "view, target, scores"),
            ("-  +", "volume"),
        ];
        let wide = 330.;
        let at = vec2(456., page.size.y - 24. - keys.len() as f32 * 20. - 16.);
        if at.x + wide > page.size.x - 170. {
            return;
        }
        page.panel(at, vec2(wide, keys.len() as f32 * 20. + 16.), Color(0.008, 0.02, 0.032, 0.6));
        for (k, (key, what)) in keys.iter().enumerate() {
            let y = at.y + 24. + k as f32 * 20.;
            page.text(vec2(at.x + 112., y), 15., Right, Color::ORANGE, Title, key);
            page.text(vec2(at.x + 126., y), 15., Left, Color::WHITE.fade(0.85), Title, what);
        }
    }
}
