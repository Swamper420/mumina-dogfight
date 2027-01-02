//! Instruments over the view.

use std::f32::consts::{PI, TAU};

use dogfight_rules::damage::bits;
use dogfight_rules::flight::sound_speed;
use dogfight_rules::maneuver::Status;
use dogfight_rules::message::{Mode, Pilot, RADAR_HITS, SAM_HITS, Stage, Strike, Weapon, Winner, doing};
use dogfight_rules::tanker;
use dogfight_rules::{missile, smooth};
use glam::{Vec2, Vec3, Vec3Swizzles, vec2};

use crate::controls::{PADS, Pad, STICK, pad_at};
use crate::game::{Doing, FUEL, Game};
use crate::gfx::text::Font::{Mono, Title};
use crate::gfx::ui::Align::{Left, Middle, Right};
use crate::gfx::ui::{Color, Page};

const RADAR: f32 = 5200.;

impl Game {
    /// Where a point of the world is on the page, if it is ahead.
    fn on_page(&self, size: Vec2, at: Vec3) -> Option<Vec2> {
        let (on, deep) = self.camera.view.project(at);
        (deep > 1.).then(|| on * size)
    }

    pub fn hud(&mut self, page: &mut Page) {
        if self.replay.plays() {
            self.film_page(page);
            return;
        }
        if let Stage::Over { winner, until_ms } = self.stage
            && self.strike.is_none_or(|s| s.finished())
        {
            self.report(page, winner, until_ms);
            return;
        }
        let flying = self.doing == Doing::Fly;
        let scores = self.show_scores || matches!(self.stage, Stage::Over { .. });
        if self.settings.no_hud && !scores && flying {
            if self.touch {
                self.pads(page);
            }
            return;
        }
        if !scores && self.ride.is_none() && !self.settings.no_hud {
            self.names(page);
        }
        if flying && !scores && self.ride.is_some() {
            self.ride_page(page);
            self.warnings(page);
            if self.touch {
                self.pads(page);
            }
        } else if flying && !scores {
            self.sight(page);
            self.dials(page);
            self.weapons(page);
            self.radar(page);
            self.warnings(page);
            if self.touch {
                self.pads(page);
            }
        }
        self.score_bar(page);
        if self.now < self.volume_until {
            let at = vec2(page.size.x / 2. - 100., page.size.y - 132.);
            page.panel(at, vec2(200., 44.), Color::GLASS);
            page.text(at + vec2(100., 19.), 15., Middle, Color::WHITE, Title, "VOLUME");
            page.fill(at + vec2(16., 28.), vec2(168., 6.), Color::WHITE.fade(0.14));
            page.fill(at + vec2(16., 28.), vec2(16.8 * f32::from(self.prefs.volume), 6.), Color::ORANGE);
        }
        if !scores && !self.settings.no_hud {
            self.feed(page);
            self.shouts(page);
            if let Some((line, until)) = self.news.tower
                && self.now < until
                && self.prefs.voices
            {
                let w = (page.fonts.width(Title, line) * 16. + 102.).min(page.size.x - 30.);
                let at = vec2((page.size.x - w) * 0.5, 110.);
                page.panel(at, vec2(w, 30.), Color::GLASS);
                page.text(at + vec2(12., 21.), 16., Left, Color::ORANGE, Title, "TOWER");
                page.text_in(at + vec2(82., 21.), 16., w - 92., Left, Color::WHITE, Title, line);
            }
        }
        if let Doing::Dead { since, .. } = self.doing
            && !scores
        {
            if let Some(slot) = self.watching
                && let Some(pilot) = self.pilot(slot)
            {
                let aircraft = dogfight_rules::planes::plane(pilot.plane).name;
                let banner = format!("WATCHING  {}  ({})    [ A / D  switch plane ]", pilot.name, aircraft);
                let w = (page.fonts.width(Title, &banner) * 15. + 36.).min(page.size.x - 40.);
                let box_at = vec2((page.size.x - w) * 0.5, page.size.y - 122.);
                page.panel(box_at, vec2(w, 28.), Color::GLASS);
                page.text(box_at + vec2(w * 0.5, 19.), 15., Middle, Color::ORANGE, Title, &banner);
            }
            let left = 3.5 - (self.now - since) / 1000.;
            let text = if self.strike.is_some() {
                "Spectating    /    Flying next round".into()
            } else if left > 0. {
                format!("Back in the air in {:.0}", left.ceil())
            } else if self.touch {
                "Tap to fly".into()
            } else {
                "Space to fly   Esc for another plane".into()
            };
            let at = vec2(page.size.x / 2., page.size.y - 70.);
            page.text(at, 22., Middle, Color::WHITE, Title, &text);
        }
        if scores {
            self.scores(page);
        }
    }

    /// Black bars like in the cinema, and who got whom.
    fn film_page(&self, page: &mut Page) {
        let Some(show) = &self.replay.show else {
            return;
        };
        let size = page.size;
        let high = size.y * 0.115 * smooth(0., 0.35, show.age);
        page.fill(Vec2::ZERO, vec2(size.x, high), Color(0., 0., 0., 1.));
        page.fill(vec2(0., size.y - high), vec2(size.x, high), Color(0., 0., 0., 1.));
        let faint = smooth(0.15, 0.5, show.age);
        page.text(vec2(size.x / 2., high * 0.66), high * 0.5, Middle, Color::ORANGE.fade(faint), Title, "FINAL KILL");
        let word = match show.clip.weapon {
            Weapon::Missile => "blew up",
            Weapon::Debris => "threw scrap at",
            _ => "gunned down",
        };
        let (by, who) = (show.clip.by, show.clip.who);
        let parts =
            [(self.name_of(by), self.color_of(by)), (word.into(), Color::DIM), (self.name_of(who), self.color_of(who))];
        let letters = 22.;
        let wide: f32 = parts.iter().map(|(t, _)| page.fonts.width(Title, t) * letters + 10.).sum::<f32>() - 10.;
        let mut x = (size.x - wide) / 2.;
        for (text, color) in parts {
            x += page.text(vec2(x, size.y - high * 0.40), letters, Left, color.fade(faint), Title, &text) + 10.;
        }
    }

    /// Boxes around the others, and arrows to those outside.
    fn names(&self, page: &mut Page) {
        if let Some(strike) = self.strike {
            let layout = self.settings.map.layout();
            let draw_site = |page: &mut Page, site: Vec3, tag: &str, color: Color, arrow: bool| {
                if let Some(at) = self
                    .on_page(page.size, site)
                    .filter(|at| at.cmpge(Vec2::splat(22.)).all() && at.cmplt(page.size - 22.).all())
                {
                    let dx = Vec2::X * 13.;
                    let dy = Vec2::Y * 13.;
                    for x in [-dx, dx] {
                        for y in [-dy, dy] {
                            page.line(at + x, at + y, 2.4, color);
                        }
                    }
                    let km = site.distance(self.camera.view.eye) / 1000.;
                    let caption = format!("{tag}  {km:.1} km");
                    let label = at + vec2(if at.x < page.size.x - 184. { 26. } else { -166. }, -8.);
                    page.panel(label, vec2(140., 22.), Color::GLASS);
                    page.text(label + vec2(70., 16.), 13., Middle, color, Title, &caption);
                } else if arrow {
                    self.arrow(page, site, color, true);
                }
            };
            let sams = layout.sam_sites();
            for (idx, (&sam_at, name)) in sams.iter().zip(["SAM-1", "SAM-2"]).enumerate() {
                if strike.sams[idx] > 0 {
                    draw_site(page, sam_at, name, Color::RED, true);
                }
            }
            let (r_tag, r_col) =
                if strike.shield_up() { ("RADAR [SHIELD]", Color::DIM) } else { ("RADAR", Color::ORANGE) };
            draw_site(page, layout.radar(), r_tag, r_col, !strike.shield_up());
        }
        // Aerial refueling tankers: always shown in the sky, highlighted with arrows when low on fuel.
        let low_fuel = self.fuel < FUEL * 0.25;
        let tankers = tanker::tankers(self.sync.server_now(self.now));
        let nearest_tanker = tankers
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                a.at.distance_squared(self.flight.at).total_cmp(&b.at.distance_squared(self.flight.at))
            })
            .map(|(i, _)| i);
        for (idx, t) in tankers.iter().enumerate() {
            let far = t.at.distance(self.camera.view.eye);
            let active = self.refueling == Some(t.callsign);
            let urgent = low_fuel && Some(idx) == nearest_tanker;
            let t_col = if active {
                Color::HUD
            } else if urgent {
                Color::ORANGE
            } else {
                Color(0.28, 0.90, 0.95, 0.85)
            };
            if let Some(at) = self
                .on_page(page.size, t.at)
                .filter(|at| at.cmpge(Vec2::splat(18.)).all() && at.cmplt(page.size - 18.).all())
            {
                let d = if active || urgent { 11. } else { 7. };
                let dx = Vec2::X * d;
                let dy = Vec2::Y * d;
                for x in [-dx, dx] {
                    for y in [-dy, dy] {
                        page.line(at + x, at + y, if active || urgent { 2.0 } else { 1.4 }, t_col);
                    }
                }
                if active || urgent || far < 6500. {
                    let km = far / 1000.;
                    let caption = format!("{}  {km:.1} km", t.callsign);
                    page.text(at + vec2(0., -d - 7.), 12., Middle, t_col, Title, &caption);
                }
            } else if urgent {
                self.arrow(page, t.at, Color::ORANGE, true);
            }
        }
        for p in &self.planes {
            if p.slot == self.me {
                continue;
            }
            let foe = self.foe(p.slot);
            let color = if foe { Color::RED } else { Color::BLUE };
            let far = p.at.distance(self.camera.view.eye);
            let target = Some(p.slot) == self.target && self.doing == Doing::Fly;
            let on = self.on_page(page.size, p.at);
            let inside = on.filter(|at| at.cmpge(Vec2::splat(12.)).all() && at.cmplt(page.size - 12.).all());
            let Some(at) = inside else {
                if target || (foe && far < 1600.) {
                    self.arrow(page, p.at, color, target);
                }
                continue;
            };
            let half = (900. / far * page.size.y / 660. * 9.).clamp(if target { 13. } else { 5. }, 90.);
            let faint = 1. - smooth(3500., 9000., far) * 0.65;
            if target {
                let arm = half * 0.45;
                for (x, y) in [(-1., -1.), (1., -1.), (-1., 1.), (1., 1.)] {
                    let corner = at + vec2(x, y) * half;
                    page.line(corner, corner - vec2(x * arm, 0.), 1.8, color);
                    page.line(corner, corner - vec2(0., y * arm), 1.8, color);
                }
                let name = self.name_of(p.slot);
                page.text(at + vec2(half + 8., -half + 9.), 15., Left, color, Title, &name);
                let closure =
                    (self.flight.velocity - p.velocity).dot((p.at - self.flight.at).normalize_or_zero()) * 3.6;
                let km = format!("{:.1} km  {:+.0}", far / 1000., closure);
                page.text(at + vec2(half + 8., -half + 23.), 11., Left, color, Mono, &km);
                let bar = at + vec2(-half, half + 6.);
                page.fill(bar, vec2(half * 2., 3.), Color::GLASS);
                page.fill(bar, vec2(half * 2. * f32::from(p.health) / 100., 3.), color);
            } else {
                // A small mark above says friend or foe.
                let tip = at - vec2(0., half + 5.);
                page.shape([tip - vec2(5., 7.), tip + vec2(5., -7.), tip, tip], color.fade(faint));
                if far < 3200. {
                    let name = self.name_of(p.slot);
                    page.text(tip - vec2(0., 11.), 12., Middle, color.fade(faint * 0.9), Title, &name);
                }
            }
        }
    }

    fn arrow(&self, page: &mut Page, at: Vec3, color: Color, large: bool) {
        let view = &self.camera.view;
        let near = at - view.eye;
        let way = vec2(near.dot(view.right()), -near.dot(view.up)).normalize_or(Vec2::Y);
        let middle = page.size / 2.;
        let place = middle + way * page.size.y * 0.36;
        let size = if large { 13. } else { 8. };
        let side = way.perp() * size * 0.7;
        page.shape(
            [place + way * size, place + side, place - side, place - way * size * 0.3],
            color.fade(if large { 0.95 } else { 0.55 }),
        );
        if large {
            let km = format!("{:.1} km", near.length() / 1000.);
            let label = place - way * 22. + vec2(0., 4.);
            page.text(label, 11., Middle, color.fade(0.9), Mono, &km);
        }
    }

    fn sight(&self, page: &mut Page) {
        let forward = self.flight.forward();
        let eye = self.camera.view.eye;
        // Far enough that it doesn't matter where the camera is.
        let cross = self.on_page(page.size, eye + forward * 900. + (self.flight.at - eye) * 0.4);
        let color = Color::HUD;
        if let Some(at) = cross {
            page.circle(at, 11., 1.5, color);
            page.disc(at, 1.3, color);
            for angle in [0., PI, -PI / 2.] {
                let way = Vec2::from_angle(angle);
                page.line(at + way * 11., at + way * 20., 1.5, color);
            }
            if self.news.hit > 0. {
                let heavy = self.news.hit_heavy;
                let tint = if heavy { Color::ORANGE } else { Color::WHITE };
                let mark = tint.fade((self.news.hit * 6.).min(1.));
                let (inner, outer, width) = if heavy { (11., 24., 3.2) } else { (9., 18., 2.4) };
                for angle in [PI / 4., 3. * PI / 4., 5. * PI / 4., 7. * PI / 4.] {
                    let way = Vec2::from_angle(angle);
                    page.line(at + way * inner, at + way * outer, width, mark);
                }
            }
            if self.heat > 0.02 {
                let hot = if self.jammed {
                    Color::RED
                } else if self.heat > 0.7 {
                    Color::ORANGE
                } else {
                    color
                };
                page.arc(at, 27., PI * 0.75, PI * (0.75 - 0.5 * self.heat), 3., hot);
            }
            self.horizon(page, at);
            // Third-person velocity vector cue (cockpit view draws a crisp full-time Flight Path Marker below).
            if !self.inside() {
                let way = self.flight.velocity.normalize_or(forward);
                if let Some(goes) = self.on_page(page.size, eye + way * 900. + (self.flight.at - eye) * 0.4)
                    && self.flight.speed() > 30.
                {
                    let faint = color.fade(0.75 * smooth(14., 34., goes.distance(at)));
                    page.circle(goes, 5., 1.3, faint);
                    for (from, to) in [
                        (vec2(-5., 0.), vec2(-14., 0.)),
                        (vec2(5., 0.), vec2(14., 0.)),
                        (vec2(0., -5.), vec2(0., -11.)),
                    ] {
                        page.line(goes + from, goes + to, 1.3, faint);
                    }
                }
            }
        }
        // Cockpit Flight Path Marker (velocity vector): classic fighter HUD circle with wings and tailfin.
        if self.inside() && self.flight.speed() > 25. {
            let way = self.flight.velocity.normalize_or(forward);
            if let Some(fpm) = self.on_page(page.size, eye + way * 900.) {
                let fpm_col = color.fade(0.92);
                page.circle(fpm, 7., 1.8, fpm_col);
                for (from, to) in
                    [(vec2(-7., 0.), vec2(-19., 0.)), (vec2(7., 0.), vec2(19., 0.)), (vec2(0., -7.), vec2(0., -15.))]
                {
                    page.line(fpm + from, fpm + to, 1.8, fpm_col);
                }
            }
        }
        if let Some((pip, far)) = self.pip()
            && let Some(at) = self.on_page(page.size, pip)
        {
            let near = cross.map_or(999., |c| c.distance(at));
            let color = if near < 13. { Color::RED } else { Color::ORANGE };
            page.circle(at, 8., 2., color);
            page.disc(at, 2., color);
            // How far, as part of a circle.
            page.arc(at, 13., -PI / 2., -PI / 2. + TAU * (1. - far / 1900.).clamp(0.05, 1.), 1.6, color.fade(0.8));
            if let Some(from) = self.target.and_then(|t| self.planes.iter().find(|p| p.slot == t))
                && let Some(from) = self.on_page(page.size, from.at)
                && from.distance(at) > 26.
            {
                let way = (at - from).normalize();
                page.line(from + way * 12., at - way * 10., 1., color.fade(0.45));
            }
        }
        let aim = if let Some(slot) = self.target.filter(|s| Strike::is_site(*s)) {
            self.settings.map.layout().strike_target(slot)
        } else {
            self.planes.iter().find(|p| Some(p.slot) == self.target).map(|p| p.at)
        };
        if self.lock > 0.
            && self.missiles >= 1.
            && let Some(at) = aim.and_then(|at| self.on_page(page.size, at))
        {
            let part = (self.lock / missile::LOCK_SECONDS).min(1.);
            let locked = self.locked();
            let color = if locked { Color::RED } else { Color::HUD };
            let size = 25. + (1. - part) * 70.;
            let turn = (1. - part) * 1.6;
            let corner = |k: f32| at + Vec2::from_angle(turn + k * PI / 2.) * size;
            for k in 0..4 {
                page.line(corner(k as f32), corner(k as f32 + 1.), 1.8, color);
            }
            if locked {
                if self.lock_in_envelope {
                    // Inner double brackets + pulsing SHOOT cue when inside high-probability kill envelope!
                    let inner = size * 0.72;
                    for k in 0..4 {
                        let c = at + Vec2::from_angle(turn + k as f32 * PI / 2.) * inner;
                        let n = at + Vec2::from_angle(turn + (k as f32 + 1.) * PI / 2.) * inner;
                        page.line(c, n, 1.4, Color::ORANGE.fade(0.85));
                    }
                    if !((self.now / 130.) as u64).is_multiple_of(3) {
                        page.text(at + vec2(0., size + 16.), 16., Middle, Color::RED, Title, "SHOOT");
                    }
                } else if !((self.now / 160.) as u64).is_multiple_of(3) {
                    page.text(at + vec2(0., size + 16.), 15., Middle, color, Title, "LOCK");
                }
            } else if self.lock_slowed {
                page.text(at + vec2(0., size + 15.), 11., Middle, Color::ORANGE.fade(0.85), Mono, "LOW SIG");
            }
        }
        // High-G / G-Limiter Override tactical indicator below reticle.
        if self.flight.high_g() > 0.25 {
            let over = self.flight.load() > self.plane().max_g + 0.3;
            let label = if over {
                "G-OVERRIDE"
            } else if self.plane().vectors {
                "AOA DRIFT"
            } else {
                "HIGH-G"
            };
            let tint = if over { Color::RED } else { Color::ORANGE };
            let at = vec2(page.size.x / 2., page.size.y / 2. + 64.);
            let wide = page.fonts.width(Title, label) * 14. + 18.;
            page.panel(at - vec2(wide / 2., 13.), vec2(wide, 20.), Color::GLASS);
            page.frame(at - vec2(wide / 2., 13.), vec2(wide, 20.), 1.2, tint.fade(0.92));
            page.text(at + vec2(0., 2.), 14., Middle, tint, Title, label);
        }
    }

    /// Lines that stay level while the plane does not.
    fn horizon(&self, page: &mut Page, cross: Vec2) {
        let forward = self.flight.forward();
        let flat = forward.with_y(0.);
        if flat.length() < 0.3 {
            return;
        }
        let flat = flat.normalize();
        let eye = self.camera.view.eye + (self.flight.at - self.camera.view.eye) * 0.4;
        for degrees in [-30_i32, -20, -10, 0, 10, 20, 30] {
            let angle = (degrees as f32).to_radians();
            if (forward.y.asin() - angle).abs() > 0.30 {
                continue;
            }
            let way = flat * angle.cos() + Vec3::Y * angle.sin();
            let side = flat.cross(Vec3::Y);
            let size = page.size;
            let point = |s: f32| self.on_page(size, eye + (way + side * s).normalize() * 900.);
            let (inner, outer) = if degrees == 0 { (0.10, 0.27) } else { (0.10, 0.165) };
            for s in [-1., 1.] {
                if let (Some(a), Some(b)) = (point(inner * s), point(outer * s)) {
                    let faint = Color::HUD.fade(0.55 * smooth(420., 120., cross.distance((a + b) / 2.)));
                    page.line(a, b, 1.3, faint);
                    if degrees != 0 && s > 0. {
                        page.text(b + vec2(6., 4.), 10., Left, faint, Mono, &degrees.to_string());
                    }
                }
            }
        }
    }

    fn dials(&self, page: &mut Page) {
        let middle = page.size / 2.;
        let away = (page.size.x * 0.24).min(330.);
        let color = Color::HUD;
        let kmh = self.flight.speed() * 3.6;
        let height = self.flight.at.y * 1.;
        let dial = |page: &mut Page, x: f32, value: f32, title: &str, step: f32, side: f32| {
            let at = vec2(x, middle.y);
            page.panel(at + vec2(-42., -15.), vec2(84., 30.), Color::GLASS);
            page.frame(at + vec2(-42., -15.), vec2(84., 30.), 1.2, color.fade(0.7));
            page.text(at + vec2(35., 7.), 20., Right, color, Mono, &format!("{value:.0}"));
            page.text(at + vec2(0., -26.), 12., Middle, color.fade(0.75), Title, title);
            // Marks that run past.
            let edge = x + side * 50.;
            let gap = 13.;
            let first = (value / step).floor();
            for k in -7..=7 {
                let mark = first + k as f32;
                let y = middle.y - (mark - value / step) * gap;
                if mark < 0. || (y - middle.y).abs() > 92. {
                    continue;
                }
                let long = if mark as i64 % 5 == 0 { 10. } else { 5. };
                let faint = color.fade(0.6 * (1. - (y - middle.y).abs() / 100.));
                page.line(vec2(edge, y), vec2(edge + side * long, y), 1.2, faint);
            }
        };
        dial(page, middle.x - away, kmh, "KM/H", 20., 1.);
        dial(page, middle.x + away, height, "M", 20., -1.);

        // Corner-speed sweet-spot bracket right on the airspeed ladder!
        let corner = self.plane().corner_speed(height) * 3.6;
        let corner_y = middle.y - (corner - kmh) / 20. * 13.;
        if (corner_y - middle.y).abs() <= 92. {
            let edge = middle.x - away + 50.;
            let near = (kmh / corner - 1.).abs() < 0.06;
            let tint = if near { Color::ORANGE } else { color.fade(0.9) };
            page.line(vec2(edge + 12., corner_y - 6.), vec2(edge + 16., corner_y - 6.), 1.6, tint);
            page.line(vec2(edge + 16., corner_y - 6.), vec2(edge + 16., corner_y + 6.), 1.6, tint);
            page.line(vec2(edge + 12., corner_y + 6.), vec2(edge + 16., corner_y + 6.), 1.6, tint);
        }

        // Energy / speed-trend caret next to airspeed box (+ accelerating, - bleeding energy).
        let trend = self.flight.energy_rate();
        if trend.abs() > 1.8 {
            let x = middle.x - away + 54.;
            let len = (trend.abs() * 2.1).clamp(8., 58.);
            let dy = if trend > 0. { -len } else { len };
            let tint = if trend > 0. {
                color.fade(0.9)
            } else if trend < -14. {
                Color::RED.fade(0.9)
            } else {
                Color::ORANGE.fade(0.9)
            };
            page.line(vec2(x, middle.y), vec2(x, middle.y + dy), 2.0, tint);
            let tip = vec2(x, middle.y + dy);
            let dir = if trend > 0. { 1. } else { -1. };
            page.line(tip, tip + vec2(-4., dir * 5.), 1.8, tint);
            page.line(tip, tip + vec2(4., dir * 5.), 1.8, tint);
        }

        let load = self.flight.load();
        let over_rated = load > self.plane().max_g + 0.3 || load < self.plane().min_g - 0.2;
        let hard = if over_rated {
            Color::RED
        } else if load > 7.5 || load < -2.0 {
            Color::ORANGE
        } else {
            color.fade(0.8)
        };
        page.text(vec2(middle.x - away - 42., middle.y + 34.), 13., Left, hard, Mono, &format!("G {load:.1}"));
        // Pilot G-stamina bar appears dynamically whenever sustained high-G drains tolerance.
        let g_tol = self.flight.g_tolerance();
        if g_tol < 0.92 {
            let bar_at = vec2(middle.x - away + 4., middle.y + 25.);
            let bar_w = 38.;
            let tint = if g_tol < 0.25 {
                Color::RED
            } else if g_tol < 0.55 {
                Color::ORANGE
            } else {
                color
            };
            page.fill(bar_at, vec2(bar_w, 5.), Color::GLASS);
            page.fill(bar_at, vec2(bar_w * g_tol, 5.), tint);
        }
        // Lights up beyond the speed of sound.
        let mach = self.flight.speed() / sound_speed(height);
        let at = vec2(middle.x - away - 42., middle.y + 40.);
        let text = format!("MACH {mach:.2}");
        let through = self.ahead.get(&self.me).is_some_and(|ahead| *ahead);
        if through {
            page.fill(at + vec2(-3., 0.), vec2(84., 18.), Color::ORANGE);
            page.text(at + vec2(39., 13.5), 13., Middle, Color(0.03, 0.03, 0.02, 1.), Mono, &text);
        } else {
            let close = if mach > 0.93 { Color::ORANGE } else { color.fade(0.8) };
            page.text(at + vec2(0., 13.5), 13., Left, close, Mono, &text);
        }
        // The fastest instantaneous level turn is at corner speed.
        let near = (kmh / corner - 1.).abs() < 0.06;
        let tint = if near { Color::ORANGE } else { color.fade(0.8) };
        page.text(at + vec2(0., 33.), 13., Left, tint, Mono, &format!("CORNER {corner:.0}"));
        let rate = self.flight.turning().to_degrees();
        page.text(at + vec2(0., 52.), 13., Left, color, Mono, &format!("{rate:.1} DEG/S"));
        // Lights up when the wings have nearly no more to give.
        let strain = self.flight.strain();
        let tint = if strain > 0.85 { Color::ORANGE } else { color.fade(0.8) };
        let alpha = self.flight.alpha().to_degrees();
        page.text(at + vec2(0., 71.), 13., Left, tint, Mono, &format!("AOA {alpha:.0}"));
        let ground = self.flight.at.y - self.gfx.land.surface(self.flight.at);
        if ground < 600. {
            let low = if ground < 120. { Color::ORANGE } else { color.fade(0.8) };
            page.text(vec2(middle.x + away + 42., middle.y + 34.), 13., Right, low, Mono, &format!("R {ground:.0}"));
            if ground < missile::NOE_ALTITUDE {
                let tag = if self.flight.ground_effect() > 0.25 { "NOE  /  GND FX" } else { "NOE MASK" };
                page.text(vec2(middle.x + away + 42., middle.y + 52.), 11., Right, color.fade(0.9), Mono, tag);
            }
        }
        // Keep the compass on the ground track during a Cobra.
        let forward = self.flight.velocity;
        let heading = forward.x.atan2(-forward.z).to_degrees().rem_euclid(360.);
        let y = 74.;
        for k in -4..=4 {
            let mark = ((heading / 15.).round() + k as f32) * 15.;
            let x = middle.x + (mark - heading) * 3.1;
            let faint = color.fade(0.8 * (1. - (x - middle.x).abs() / 210.));
            page.line(vec2(x, y), vec2(x, y + 6.), 1.2, faint);
            let mark = mark.rem_euclid(360.) as i32;
            let name = match mark {
                0 => "N".into(),
                90 => "E".into(),
                180 => "S".into(),
                270 => "W".into(),
                _ => format!("{:02}", mark / 10),
            };
            if mark % 30 == 0 {
                page.text(vec2(x, y + 19.), 12., Middle, faint, Mono, &name);
            }
        }
        page.shape(
            [vec2(middle.x - 5., y - 8.), vec2(middle.x + 5., y - 8.), vec2(middle.x, y - 1.), vec2(middle.x, y - 1.)],
            color,
        );
    }

    fn weapons(&self, page: &mut Page) {
        let plane = self.plane();
        // The thumbs need that corner on phones.
        let right = if self.touch { page.size.x / 2. + 150. } else { page.size.x - 24. };
        let bottom = page.size.y - if self.touch { 14. } else { 24. };
        let wide = if self.touch { 300. } else { 232. };
        let left = right - wide;
        let bar = |page: &mut Page, y: f32, part: f32, name: &str, color: Color| {
            page.text(vec2(left, y + 8.), 13., Left, Color::WHITE, Title, name);
            let at = vec2(left + 62., y);
            let size = vec2(wide - 62., 9.);
            page.fill(at, size, Color::GLASS);
            page.fill(at, vec2(size.x * part.clamp(0., 1.), size.y), color);
            for k in 1..10 {
                let x = at.x + size.x * k as f32 / 10.;
                page.fill(vec2(x, at.y), vec2(1.5, size.y), Color(0., 0.02, 0.03, 0.6));
            }
        };
        let health = self.health / 100.;
        let color = if health < 0.3 {
            Color::RED
        } else if health < 0.6 {
            Color::ORANGE
        } else {
            Color::HUD
        };
        bar(page, bottom - 9., health, "ARMOR", color);
        let fuel = self.fuel / FUEL;
        let fuel_col = if self.refueling.is_some() {
            Color::HUD
        } else if fuel < 0.10 {
            Color::RED
        } else if fuel < 0.25 {
            Color::ORANGE
        } else {
            Color::BLUE
        };
        bar(page, bottom - 27., fuel, "FUEL", fuel_col);
        let secs = self.fuel.ceil() as u32;
        let fuel_txt = if self.refueling.is_some() {
            format!("REFUEL {:.0}%", (fuel * 100.).clamp(0., 100.))
        } else {
            format!("{}:{:02}", secs / 60, secs % 60)
        };
        page.text(vec2(right, bottom - 31.), 11., Right, fuel_col.fade(0.95), Mono, &fuel_txt);
        let rack = |page: &mut Page, y: f32, have: f32, most: u8, name: &str, size: Vec2| {
            page.text(vec2(left, y + 10.), 13., Left, Color::WHITE, Title, name);
            for k in 0..most {
                let at = vec2(left + 62. + f32::from(k) * (size.x + 7.), y);
                let part = (have - f32::from(k)).clamp(0., 1.);
                page.fill(at, size, Color::GLASS);
                let color = if part >= 1. { Color::HUD } else { Color::DIM.fade(0.6) };
                page.fill(at + vec2(0., size.y * (1. - part)), vec2(size.x, size.y * part), color);
            }
        };
        rack(page, bottom - 52., self.missiles, plane.missiles, "MISSILE", vec2(15., 13.));
        rack(page, bottom - 74., self.flares, plane.flares, "FLARE", vec2(15., 13.));
        let key = if self.touch { "" } else { "J   " };
        let (state, color) = match self.maneuver_status() {
            Status::Ready => ("READY".to_string(), Color::HUD),
            Status::Active if self.flight.alpha() > 0.6 => {
                (format!("AOA {:.0} DEG", self.flight.alpha().to_degrees()), Color::ORANGE)
            }
            Status::Active => ("ACTIVE".to_string(), Color::ORANGE),
            Status::Cooling(left) => (format!("{:.0} S", left.ceil()), Color::DIM),
            Status::Blocked(why) => (why.to_string(), Color::DIM),
        };
        let label = format!("{key}{}", plane.maneuver.name());
        let at = vec2(left, bottom - 119.);
        page.panel(at - vec2(6., 0.), vec2(wide + 12., 23.), Color::GLASS);
        page.text(at + vec2(0., 16.), 14., Left, Color::WHITE, Title, &label);
        page.text(at + vec2(wide, 16.), 14., Right, color, Title, &state);

        // Portal weapon status row (1 use per plane per round, fired with `1`).
        let (p_state, p_col) = match self.portal {
            crate::game::PortalState::Ready => ("READY", Color::HUD),
            crate::game::PortalState::InFlight { .. } => ("FIRING", Color::BLUE),
            crate::game::PortalState::Primed => ("JUMP!", Color::ORANGE),
            crate::game::PortalState::Used => ("USED", Color::DIM),
        };
        let p_label = if self.touch { "PORTAL" } else { "1   PORTAL" };
        let p_at = vec2(left, bottom - 147.);
        page.panel(p_at - vec2(6., 0.), vec2(wide + 12., 23.), Color::GLASS);
        page.text(p_at + vec2(0., 16.), 14., Left, Color::WHITE, Title, p_label);
        page.text(p_at + vec2(wide, 16.), 14., Right, p_col, Title, p_state);

        // Miku grape cluster bomb status row (fired with `2`).
        let (g_state, g_col) = if self.grape_cooldown <= 0. {
            ("READY".to_string(), Color::HUD)
        } else {
            (format!("{:.0} S", self.grape_cooldown.ceil()), Color::DIM)
        };
        let g_label = if self.touch { "MIKU GRAPE" } else { "2   MIKU GRAPE" };
        let g_at = vec2(left, bottom - 175.);
        page.panel(g_at - vec2(6., 0.), vec2(wide + 12., 23.), Color::GLASS);
        page.text(g_at + vec2(0., 16.), 14., Left, Color::WHITE, Title, g_label);
        page.text(g_at + vec2(wide, 16.), 14., Right, g_col, Title, &g_state);

        if !self.touch && self.own_missile().is_some() {
            page.text(vec2(left, bottom - 86.), 13., Left, Color::ORANGE, Title, "HOLD Z  to see it hit");
        }
        if self.flight.damage.any() {
            self.damage_schematic(page, vec2(left - 6., bottom - 280.), wide + 12.);
        }
    }

    /// Crisp vector top-down fighter airframe & subsystem damage schematic.
    fn damage_schematic(&self, page: &mut Page, at: Vec2, wide: f32) {
        let dmg = self.flight.damage;
        let blink = !((self.now / 200.) as u64).is_multiple_of(3);
        let panel_h = 96.;
        page.panel(at, vec2(wide, panel_h), Color::GLASS);
        let border = if self.health < 35. { Color::RED.fade(0.8) } else { Color::ORANGE.fade(0.75) };
        page.frame(at, vec2(wide, panel_h), 1.1, border);

        // Top-down jet silhouette on the left side of the panel.
        let c = at + vec2(52., panel_h * 0.52);
        let hull_col = if self.health < 30. {
            Color::RED
        } else if self.health < 65. {
            Color::ORANGE
        } else {
            Color::HUD
        };
        let part_col = |flag: u8| {
            if dmg.has(flag) { if blink { Color::RED } else { Color::RED.fade(0.35) } } else { Color::HUD.fade(0.9) }
        };
        // Fuselage spine + nose cone.
        page.line(c + vec2(0., -36.), c + vec2(-6., -16.), 1.6, hull_col);
        page.line(c + vec2(0., -36.), c + vec2(6., -16.), 1.6, hull_col);
        page.line(c + vec2(-6., -16.), c + vec2(-7., 22.), 1.6, hull_col);
        page.line(c + vec2(6., -16.), c + vec2(7., 22.), 1.6, hull_col);
        page.line(c + vec2(-7., 22.), c + vec2(7., 22.), 1.4, hull_col);
        // Inner wings.
        page.line(c + vec2(-6., -8.), c + vec2(-22., 4.), 1.8, hull_col);
        page.line(c + vec2(-7., 10.), c + vec2(-22., 10.), 1.8, hull_col);
        page.line(c + vec2(6., -8.), c + vec2(22., 4.), 1.8, hull_col);
        page.line(c + vec2(7., 10.), c + vec2(22., 10.), 1.8, hull_col);
        // Outer wingtips (left/right).
        let ltip = part_col(bits::LEFT_TIP);
        page.line(c + vec2(-22., 4.), c + vec2(-36., 11.), 2.2, ltip);
        page.line(c + vec2(-36., 11.), c + vec2(-22., 10.), 1.8, ltip);
        let rtip = part_col(bits::RIGHT_TIP);
        page.line(c + vec2(22., 4.), c + vec2(36., 11.), 2.2, rtip);
        page.line(c + vec2(36., 11.), c + vec2(22., 10.), 1.8, rtip);
        // Stabilizers.
        let lstab = part_col(bits::LEFT_STAB);
        page.line(c + vec2(-7., 18.), c + vec2(-21., 27.), 2.0, lstab);
        page.line(c + vec2(-21., 27.), c + vec2(-7., 26.), 1.6, lstab);
        let rstab = part_col(bits::RIGHT_STAB);
        page.line(c + vec2(7., 18.), c + vec2(21., 27.), 2.0, rstab);
        page.line(c + vec2(21., 27.), c + vec2(7., 26.), 1.6, rstab);
        // Vertical tail fins.
        page.line(c + vec2(-5., 14.), c + vec2(-7., 31.), 2.4, part_col(bits::LEFT_FIN));
        page.line(c + vec2(5., 14.), c + vec2(7., 31.), 2.4, part_col(bits::RIGHT_FIN));
        // Engine nozzle core.
        let eng_col = if dmg.has(bits::ENGINE) { if blink { Color::ORANGE } else { Color::RED } } else { Color::HUD };
        page.disc(c + vec2(0., 26.), 4.2, eng_col);

        // Subsystem status readout on the right side of the panel.
        let tx = at.x + 104.;
        page.text(vec2(tx, at.y + 18.), 12., Left, Color::ORANGE, Title, "AIRFRAME");
        let rows = [
            ("WINGS", dmg.has(bits::LEFT_TIP | bits::RIGHT_TIP), "DRIFT"),
            ("TAIL", dmg.has(bits::LEFT_FIN | bits::RIGHT_FIN | bits::LEFT_STAB | bits::RIGHT_STAB), "UNSTAB"),
            ("ENG", dmg.has(bits::ENGINE), "FAULT"),
            ("HYD", dmg.has(bits::HYDRAULICS), "SLOW"),
        ];
        for (i, (name, bad, warn_word)) in rows.into_iter().enumerate() {
            let ry = at.y + 36. + i as f32 * 16.;
            page.text(vec2(tx, ry), 11., Left, Color::DIM, Mono, name);
            let (word, col) = if bad { (warn_word, Color::RED) } else { ("OK", Color::HUD.fade(0.85)) };
            page.text(vec2(at.x + wide - 10., ry), 11., Right, col, Mono, word);
        }
    }

    fn radar(&self, page: &mut Page) {
        let radius = if self.touch { 54. } else { 82. };
        let at = if self.touch { vec2(radius + 16., 128.) } else { vec2(radius + 24., page.size.y - radius - 24.) };
        page.disc(at, radius, Color::GLASS);
        page.circle(at, radius, 1.4, Color::HUD.fade(0.55));
        page.circle(at, radius / 2., 1., Color::HUD.fade(0.22));
        let forward = self.flight.velocity.xz().normalize_or(Vec2::NEG_Y);
        let right = vec2(-forward.y, forward.x);
        let place = |world: Vec3| {
            let apart = (world - self.flight.at).xz();
            let on = vec2(apart.dot(right), -apart.dot(forward)) / RADAR;
            (at + on.clamp_length_max(0.97) * radius, on.length() < 1.)
        };
        let teams = self.settings.mode != Mode::Alone;
        let mine = self.pilot(self.me).map_or(0, |p| usize::from(p.team));
        let layout = self.gfx.land.map.layout();
        for (i, base) in layout.bases.iter().enumerate() {
            let (p, _) = place(*base);
            let color = if teams && i != mine { Color::RED } else { Color::BLUE };
            page.frame(p - 4., vec2(8., 8.), 1.3, color.fade(0.85));
        }
        if let Some(strike) = self.strike {
            let p = place(layout.radar()).0;
            let r_col = if strike.shield_up() { Color::DIM } else { Color::ORANGE };
            page.circle(p, 6., 2., r_col);
            page.disc(p, 2.5, r_col);
            for (idx, &sam_at) in layout.sam_sites().iter().enumerate() {
                if strike.sams[idx] > 0 {
                    let sp = place(sam_at).0;
                    page.frame(sp - 4., vec2(8., 8.), 1.6, Color::RED);
                }
            }
        } else {
            page.frame(place(layout.field).0 - 4., vec2(8., 8.), 1.3, Color::DIM);
        }
        for p in self.planes.iter().filter(|p| p.slot != self.me) {
            let (on, near) = place(p.at);
            let color = if self.foe(p.slot) { Color::RED } else { Color::BLUE };
            let size = if Some(p.slot) == self.target { 4.6 } else { 3.2 };
            if near {
                let way = p.forward().xz();
                let way = vec2(way.dot(right), -way.dot(forward)).normalize_or(Vec2::NEG_Y);
                let side = way.perp() * size;
                page.shape(
                    [on + way * size * 1.7, on + side - way * size, on - side - way * size, on - way * size * 0.4],
                    color,
                );
                // Small altitude tick above/below blip when target is >250 m higher or lower.
                let dy = p.at.y - self.flight.at.y;
                if dy.abs() > 250. {
                    let tick_y = if dy > 0. { -size * 1.9 } else { size * 1.9 };
                    page.line(on + vec2(-3., tick_y), on + vec2(3., tick_y), 1.3, color.fade(0.85));
                }
            } else {
                page.disc(on, 1.8, color.fade(0.6));
            }
        }
        if let Some(world) = self.sync.latest() {
            for m in &world.missiles {
                let (on, near) = place(m.at);
                if near {
                    let color = if m.to == Some(self.me) { Color::ORANGE } else { Color::WHITE.fade(0.8) };
                    page.disc(on, 1.7, color);
                }
            }
        }
        for t in tanker::tankers(self.sync.server_now(self.now)) {
            let (on, _) = place(t.at);
            let t_col = if self.refueling == Some(t.callsign) {
                Color::HUD
            } else if self.fuel < FUEL * 0.25 {
                Color::ORANGE
            } else {
                Color(0.28, 0.90, 0.95, 0.95)
            };
            page.line(on - vec2(4.5, 0.), on + vec2(4.5, 0.), 1.8, t_col);
            page.line(on - vec2(0., 4.5), on + vec2(0., 4.5), 1.8, t_col);
            page.circle(on, 4.5, 1.2, t_col);
        }
        page.shape([at - vec2(0., 7.), at + vec2(4.5, 5.), at + vec2(-4.5, 5.), at + vec2(0., 2.)], Color::WHITE);
    }

    fn warnings(&self, page: &mut Page) {
        let middle = page.size / 2.;
        let blink = !((self.now / 130.) as u64).is_multiple_of(3);
        let mut y = middle.y + 118.;
        let mut warn = |page: &mut Page, text: &str, color: Color| {
            let wide = page.fonts.width(Title, text) * 24. + 36.;
            page.panel(vec2(middle.x - wide / 2., y - 23.), vec2(wide, 32.), Color::GLASS);
            if blink {
                page.frame(vec2(middle.x - wide / 2., y - 23.), vec2(wide, 32.), 1.6, color);
                page.text(vec2(middle.x, y + 1.), 24., Middle, color, Title, text);
            }
            y += 40.;
        };
        if let Some((from, far)) = self.threat_missile() {
            let label = if far < 900. && self.stick.boost {
                "CUT BOOST  /  FLARE"
            } else if far < 900. {
                "MISSILE  FLARE NOW"
            } else {
                "MISSILE"
            };
            warn(page, label, Color::RED);
            // Directional RWR threat arc & chevron pointing straight toward the incoming missile.
            let view = &self.camera.view;
            let near = from - view.eye;
            let way = vec2(near.dot(view.right()), -near.dot(view.up)).normalize_or(Vec2::Y);
            let angle = way.to_angle();
            let ring = page.size.y * 0.25;
            let pulse = if blink { 0.95 } else { 0.45 };
            let rwr_color = if far < 900. { Color::RED } else { Color::ORANGE };
            page.arc(middle, ring, angle - 0.24, angle + 0.24, 3.6, rwr_color.fade(pulse));
            let tip = middle + way * (ring + 14.);
            let side = way.perp() * 7.;
            page.shape([tip, tip - way * 12. + side, tip - way * 12. - side, tip - way * 8.], rwr_color.fade(pulse));
            page.text(
                middle + way * (ring + 28.) + vec2(0., 4.),
                11.,
                Middle,
                rwr_color.fade(pulse),
                Mono,
                &format!("{far:.0} M"),
            );
        } else if self.rwr_locked {
            warn(page, "RWR LOCK", Color::ORANGE);
        }
        if self.pull_up() {
            warn(page, "PULL UP", Color::RED);
        }
        if self.battle.scraps_ahead(self.flight.at, self.flight.velocity) {
            warn(page, "DEBRIS", Color::ORANGE);
        }
        if self.leaving() {
            warn(page, "RETURN TO THE BATTLE", Color::ORANGE);
        }
        if self.stalls() {
            warn(page, "STALL", Color::ORANGE);
        }
        if self.flight.gloc() {
            warn(page, "BLACKOUT  -  G-LOC", Color::RED);
        } else if self.flight.g_tolerance() < 0.25 {
            warn(page, "G-LOC  UNLOAD", Color::RED);
        }
        if self.flight.redout() > 0.55 {
            warn(page, "REDOUT", Color::RED);
        }
        if self.flight.load() > self.plane().max_g + 0.5 {
            warn(page, "OVER-G", if self.flight.over_g_stress() > 0.55 { Color::RED } else { Color::ORANGE });
        }
        if let Some(source) = self.refueling {
            let pct = (self.fuel / FUEL * 100.).clamp(0., 100.);
            let msg = format!("REFUELING  -  {source}  {pct:.0}%");
            let wide = page.fonts.width(Title, &msg) * 18. + 32.;
            page.panel(vec2(middle.x - wide / 2., y - 20.), vec2(wide, 28.), Color::GLASS);
            page.frame(vec2(middle.x - wide / 2., y - 20.), vec2(wide, 28.), 1.5, Color::HUD);
            page.text(vec2(middle.x, y), 18., Middle, Color::HUD, Title, &msg);
            y += 36.;
        } else if self.fuel <= 0. {
            warn(page, "FUEL EMPTY  -  FLAMEOUT  -  FIND TANKER", Color::RED);
        } else if self.fuel < FUEL * 0.20 {
            warn(page, "BINGO FUEL  -  FIND TANKER", Color::ORANGE);
        }
        if let Some((text, left)) = self.news.caution {
            let fade = (left * 1.5).min(1.);
            let wide = page.fonts.width(Title, text) * 16. + 28.;
            let cy = middle.y - 134.;
            page.panel(vec2(middle.x - wide / 2., cy - 17.), vec2(wide, 25.), Color::GLASS.fade(fade));
            page.frame(vec2(middle.x - wide / 2., cy - 17.), vec2(wide, 25.), 1.3, Color::ORANGE.fade(fade));
            page.text(vec2(middle.x, cy), 16., Middle, Color::ORANGE.fade(fade), Title, text);
        }
        let repaired = self.planes.iter().any(|p| p.slot == self.me && p.doing & doing::REPAIR != 0);
        if repaired {
            page.text(vec2(middle.x, y), 20., Middle, Color::HUD, Title, "REPAIRING");
        }
        if let Some((from, left)) = self.news.hurt_from {
            // A red arc on the side it came from.
            let view = &self.camera.view;
            let near = from - view.eye;
            let way = vec2(near.dot(view.right()), -near.dot(view.up)).normalize_or(Vec2::Y).to_angle();
            page.arc(middle, page.size.y * 0.3, way - 0.32, way + 0.32, 7., Color::RED.fade(left));
        }
    }

    fn pads(&self, page: &mut Page) {
        for (pad, place, radius, name) in PADS {
            let at = pad_at(place, page.size);
            let name = if pad == Pad::Maneuver { self.plane().maneuver.name() } else { name };
            let on = self.controls.pad(pad);
            let ready = match pad {
                Pad::Missile => self.missiles >= 1.,
                Pad::Flare => self.flares >= 1.,
                Pad::Boost => self.fuel > 1.,
                Pad::Maneuver => matches!(self.maneuver_status(), Status::Ready | Status::Active),
                Pad::Gun => !self.jammed,
                Pad::Ride => self.own_missile().is_some(),
                _ => true,
            };
            let color = if self.settings.no_hud {
                Color::WHITE
            } else {
                match pad {
                    Pad::Maneuver if ready => Color::ORANGE,
                    Pad::Missile if ready && self.locked() => Color::RED,
                    Pad::Flare if self.threat().is_some() => Color::ORANGE,
                    _ if ready => Color::WHITE,
                    _ => Color::DIM.fade(0.4),
                }
            };
            page.disc(at, radius, if on { color.fade(0.4) } else { Color::GLASS.fade(0.75) });
            page.circle(at, radius, 2., color.fade(0.85));
            page.text_in(at + vec2(0., 5.), (radius * 0.36).clamp(11., 18.), 1.8 * radius, Middle, color, Title, name);
        }
        if let Some((from, to)) = self.controls.stick() {
            page.circle(from, STICK, 2., Color::WHITE.fade(0.4));
            page.disc(from + (to - from).clamp_length_max(STICK), 27., Color::WHITE.fade(0.35));
        } else {
            let at = vec2(150., page.size.y - 140.);
            page.circle(at, STICK, 1.6, Color::WHITE.fade(0.2));
            page.text(at + vec2(0., 5.), 14., Middle, Color::WHITE.fade(0.35), Title, "STEER");
        }
    }

    fn score_bar(&self, page: &mut Page) {
        let middle = page.size.x / 2.;
        let (time, hurry) = match self.stage {
            Stage::Ready { .. } => return,
            Stage::Strike => {
                let number = self.strike.map_or(1, |s| s.wins.iter().sum::<u8>() + 1);
                (format!("R{number} / 5"), Color::WHITE)
            }
            Stage::Fight { until_ms } | Stage::Over { until_ms, .. } => {
                let left = ((f64::from(until_ms) - self.sync.server_now(self.now)) / 1000.).max(0.).ceil() as u32;
                (format!("{}:{:02}", left / 60, left % 60), if left < 30 { Color::ORANGE } else { Color::WHITE })
            }
        };
        page.panel(vec2(middle - 46., 12.), vec2(92., 36.), Color::GLASS);
        page.text(vec2(middle, 38.), 24., Middle, hurry, Title, &time);
        let side = |page: &mut Page, x: f32, points: u32, color: Color| {
            page.panel(vec2(x - 36., 12.), vec2(72., 36.), color.fade(0.55));
            page.text(vec2(x, 39.), 28., Middle, Color::WHITE, Title, &points.to_string());
        };
        let (ours, theirs) = if let Some(strike) = self.strike {
            let mine = self.pilot(self.me).map_or(0, |p| usize::from(p.team));
            let left = vec2(middle - 310., 12.);
            let right = vec2(middle + 130., 12.);
            page.panel(left, vec2(180., 36.), Color::GLASS);
            page.panel(right, vec2(228., 36.), Color::GLASS);
            let role = if self.attacking() { "ATTACK" } else { "DEFEND" };
            if matches!(self.stage, Stage::Over { .. }) {
                let result = if strike.remaining == 0 { "RADAR DESTROYED" } else { "TEAM ELIMINATED" };
                page.text(left + vec2(90., 24.), 17., Middle, Color::ORANGE, Title, result);
            } else {
                let mut alive = [0, 0];
                if let Some(world) = self.sync.latest() {
                    for p in &world.planes {
                        alive[usize::from(self.foe(p.slot))] += 1;
                    }
                }
                page.text(left + vec2(49., 24.), 17., Middle, Color::ORANGE, Title, role);
                let count = format!("{} vs {}", alive[0], alive[1]);
                page.text(left + vec2(133., 24.), 17., Middle, Color::WHITE, Title, &count);
            }
            // Phase 1 SAM battery status + Phase 2 Main Command Radar health pips.
            page.text(right + vec2(10., 24.), 14., Left, Color::WHITE, Title, "SAM");
            for (s, &hp) in strike.sams.iter().enumerate() {
                let tint = if hp > 0 { Color::RED } else { Color::WHITE.fade(0.18) };
                page.fill(right + vec2(48. + s as f32 * 18., 11.), vec2(13., 14.), tint);
                let _ = SAM_HITS;
            }
            let r_label = if strike.shield_up() { Color::DIM } else { Color::WHITE };
            page.text(right + vec2(90., 24.), 14., Left, r_label, Title, "RADAR");
            for i in 0..RADAR_HITS {
                let tint = if i < strike.remaining {
                    if strike.shield_up() { Color::DIM.fade(0.7) } else { Color::ORANGE }
                } else {
                    Color::WHITE.fade(0.18)
                };
                page.fill(right + vec2(144. + f32::from(i) * 19., 11.), vec2(15., 14.), tint);
            }
            (u32::from(strike.wins[mine]), u32::from(strike.wins[1 - mine]))
        } else if self.settings.mode == Mode::Teams {
            let mine = self.pilot(self.me).map_or(0, |p| p.team);
            let sum = |own: bool| {
                let on = self.pilots.iter().filter(|p| (p.team == mine) == own);
                on.map(|p| u32::from(p.kills)).sum::<u32>()
            };
            (sum(true), sum(false))
        } else {
            let others = self.pilots.iter().filter(|p| p.slot != self.me);
            let mine = self.pilot(self.me).map_or(0, |p| u32::from(p.kills));
            (mine, others.map(|p| u32::from(p.kills)).max().unwrap_or(0))
        };
        side(page, middle - 88., ours, Color(0.05, 0.35, 0.85, 1.));
        side(page, middle + 88., theirs, Color(0.8, 0.1, 0.06, 1.));
    }

    fn feed(&self, page: &mut Page) {
        let mut y = if self.strike.is_some() { 70. } else { 34. };
        for line in &self.news.lines {
            let faint = (line.left * 1.5).min(1.);
            let size = 15.;
            let mut x = page.size.x - 24.;
            let word = line.phrase;
            let who = &line.who;
            let parts: Vec<(&str, Color)> = match &line.by {
                Some(by) => vec![(&who.0, who.1), (word, Color::DIM), (&by.0, by.1)],
                None => vec![(word, Color::DIM), (&who.0, who.1)],
            };
            let wide: f32 = parts.iter().map(|(t, _)| page.fonts.width(Title, t) * size + 7.).sum();
            let back = if line.ours { Color(0.18, 0.16, 0.05, 0.75) } else { Color::GLASS };
            page.panel(vec2(x - wide - 5., y - 16.), vec2(wide + 13., 23.), back.fade(faint));
            for (text, color) in parts {
                x -= page.text(vec2(x, y), size, Right, color.fade(faint), Title, text) + 7.;
            }
            y += 26.;
        }
    }

    fn shouts(&self, page: &mut Page) {
        let at = vec2(page.size.x / 2., page.size.y * 0.25);
        if let Some((text, below, left)) = &self.news.shout {
            let age = 2.6 - left;
            let faint = (left * 2.).min(1.) * (age * 9.).min(1.);
            // It lands with a bump.
            let size = 40. * (1. + 0.7 * (1. - (age * 6.).min(1.)).powi(2));
            page.text(at, size, Middle, Color::WHITE.fade(faint), Title, text);
            page.text(at + vec2(0., 25.), 19., Middle, Color::ORANGE.fade(faint), Title, below);
        }
        if let Some((badge, left)) = &self.news.bonus {
            let age = 2.6 - left;
            let faint = (left * 2.).min(1.) * (age * 9.).min(1.);
            let y = if self.news.shout.is_some() { at.y + 52. } else { at.y + 6. };
            let wide = page.fonts.width(Title, badge) * 16. + 24.;
            page.panel(vec2(at.x - wide / 2., y - 16.), vec2(wide, 24.), Color::GLASS.fade(faint));
            page.frame(vec2(at.x - wide / 2., y - 16.), vec2(wide, 24.), 1.2, Color::ORANGE.fade(faint * 0.85));
            page.text(vec2(at.x, y + 1.), 16., Middle, Color::ORANGE.fade(faint), Title, badge);
        }
    }

    pub fn scores(&self, page: &mut Page) {
        let teams = self.settings.mode != Mode::Alone;
        let mine = self.pilot(self.me).map_or(0, |p| p.team);
        let rows = |team: Option<bool>| {
            let on = |p: &&Pilot| team.is_none_or(|own| (p.team == mine) == own);
            let mut rows: Vec<&Pilot> = self.pilots.iter().filter(on).collect();
            rows.sort_by_key(|p| std::cmp::Reverse((p.kills, p.score, u16::MAX - p.deaths)));
            rows
        };
        let lists: Vec<(&str, Vec<&Pilot>, Color)> = if teams {
            vec![("BLUE WING", rows(Some(true)), Color::BLUE), ("RED WING", rows(Some(false)), Color::RED)]
        } else {
            vec![("EVERYBODY FOR THEMSELVES", rows(None), Color::ORANGE)]
        };
        let wide = if teams { 390. } else { 520. };
        let most = lists.iter().map(|l| l.1.len()).max().unwrap_or(0) as f32;
        let step = 25_f32.min((page.size.y - 210.) / most.max(1.));
        let high = 62. + step * most;
        let all = wide * lists.len() as f32 + 14. * (lists.len() as f32 - 1.);
        let mut x = (page.size.x - all) / 2.;
        let mut y = ((page.size.y - high) / 2.).max(130.);
        if let Stage::Over { winner, .. } = self.stage {
            let (text, color) = match winner {
                Winner::Team(team) if team == mine => ("VICTORY".into(), Color::HUD),
                Winner::Team(_) => ("DEFEAT".into(), Color::RED),
                Winner::Pilot(slot) if slot == self.me => ("VICTORY".into(), Color::HUD),
                Winner::Pilot(slot) => (format!("{} WINS", self.name_of(slot).to_uppercase()), Color::ORANGE),
                Winner::Nobody => ("DRAW".into(), Color::WHITE),
            };
            let text = if let Some(s) = self.strike {
                let kind = if s.finished() { "MATCH" } else { "ROUND" };
                format!("{kind} {text}")
            } else {
                text
            };
            y = y.max(150.);
            page.text(vec2(page.size.x / 2., y - 28.), 58., Middle, color, Title, &text);
        }
        for (name, rows, color) in lists {
            page.panel(vec2(x, y), vec2(wide, high), Color(0.015, 0.03, 0.045, 0.82));
            page.fill(vec2(x + 9., y), vec2(wide - 9., 3.), color);
            page.text(vec2(x + 16., y + 30.), 21., Left, color, Title, name);
            let columns = [("K", 150.), ("D", 112.), ("A", 74.), ("SCORE", 16.)];
            for (title, from) in columns {
                page.text(vec2(x + wide - from, y + 29.), 13., Right, Color::DIM, Title, title);
            }
            let mut row = y + 46. + step * 0.6;
            for p in rows {
                let me = p.slot == self.me;
                if me {
                    page.fill(vec2(x + 6., row - step * 0.68), vec2(wide - 12., step * 0.94), color.fade(0.22));
                }
                let color = if me {
                    Color::WHITE
                } else if p.bot {
                    Color::DIM
                } else {
                    Color::WHITE
                };
                let active = self.strike.is_none()
                    || self.sync.latest().is_some_and(|w| w.planes.iter().any(|a| a.slot == p.slot));
                let color = if active { color } else { color.fade(0.5) };
                page.text_in(vec2(x + 16., row), 16., wide - 210., Left, color, Title, &p.name);
                let values = [p.kills.into(), p.deaths.into(), p.assists.into(), p.score];
                for ((_, from), value) in columns.iter().zip(values) {
                    page.text(vec2(x + wide - from, row), 14., Right, color, Mono, &value.to_string());
                }
                row += step;
            }
            x += wide + 14.;
        }
    }
}
