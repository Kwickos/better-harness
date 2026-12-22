//! What is left to use: how full the conversation is, and the limits of the account. One circle in
//! the field, and a few lines behind it.

use crate::app::*;
use crate::engine::i18n::tr;
use crate::ink::Ink;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub struct Limit {
    pub key: String,
    /// From 0 to 1.
    pub used: f32,
    /// In seconds since 1970.
    pub resets: i64,
    /// How long the window lasts, in seconds. 0: unknown.
    length: i64,
}

impl Limit {
    pub fn new(key: &str, used: f64, resets: i64, now: i64) -> Self {
        let length = if key == "five_hour" { 5 * 3600 } else if key.starts_with("seven_day") { 7 * 86400 } else { 0 };
        // Started again since it was read.
        let over = resets > 0 && resets <= now;
        Self { key: key.into(), used: if over { 0. } else { used as f32 }, resets: if over { 0 } else { resets }, length }
    }

    pub fn name(&self) -> String {
        match self.key.as_str() {
            "five_hour" => tr("Session", "Session").into(),
            "seven_day" => tr("Week", "Semaine").into(),
            k => match k.strip_prefix("seven_day_") {
                Some(model) => format!("{}, {}", tr("Week", "Semaine"), capital(model)),
                None => capital(k),
            },
        }
    }

    /// Share of the window gone by.
    fn elapsed(&self, now: i64) -> Option<f32> {
        (self.length > 0 && self.resets > now).then(|| (1. - (self.resets - now) as f32 / self.length as f32).clamp(0., 1.))
    }

    /// When it runs out at the pace so far, if that comes before it starts again. Nothing is said
    /// of a window that has barely begun or barely been used, nor of a pace just ahead of the clock.
    pub fn runs_out(&self, now: i64) -> Option<i64> {
        let gone = self.elapsed(now).filter(|e| *e > 0.1)?;
        if self.used < 0.2 || self.used >= 1. || self.used <= gone * 1.15 {
            return None;
        }
        let since = self.length as f32 * gone;
        Some(now + (since * (1. - self.used) / self.used) as i64)
    }
}

fn capital(s: &str) -> String {
    let s = s.replace('_', " ");
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// "at 19:40", or "Thu at 14:00" further than today.
fn clock(at: i64, now: i64) -> String {
    let (t, n) = (local(at), local(now));
    if t.tm_yday == n.tm_yday && t.tm_year == n.tm_year {
        return format!("{} {}:{:02}", tr("at", "à"), t.tm_hour, t.tm_min);
    }
    let day = tr("Sun Mon Tue Wed Thu Fri Sat", "dim. lun. mar. mer. jeu. ven. sam.").split(' ').nth(t.tm_wday as usize).unwrap_or("");
    format!("{day} {} {}:{:02}", tr("at", "à"), t.tm_hour, t.tm_min)
}

/// "19:40", or "Thu 14:00".
fn short(at: i64, now: i64) -> String {
    let (t, n) = (local(at), local(now));
    if t.tm_yday == n.tm_yday && t.tm_year == n.tm_year {
        return format!("{}:{:02}", t.tm_hour, t.tm_min);
    }
    clock(at, now)
}

fn local(t: i64) -> libc::tm {
    let mut out: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&t, &mut out) };
    out
}

fn tone(part: f32, k: &Ink) -> Hsla {
    if part >= 0.9 { k.removed } else { k.soft }
}

/// A row of small marks, lit up to what is used.
fn gauge(part: f32, marks: usize, height: f32, color: Hsla, k: &Ink) -> impl IntoElement + use<> {
    let lit = if part > 0. { ((part * marks as f32).round() as usize).clamp(1, marks) } else { 0 };
    let off = k.fill_strong;
    div().w_full().h(px(height)).flex().gap(px(2.)).children((0..marks).map(move |i| div().flex_1().h_full().rounded(px(1.5)).bg(if i < lit { color } else { off })))
}

/// A circle that fills up.
pub fn ring(part: f32, side: f32, k: &Ink) -> impl IntoElement + use<> {
    let (back, front) = (k.ink.opacity(0.16), tone(part, k));
    let part = part.clamp(0., 1.);
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let (c, r) = (b.center(), f32::from(b.size.width) / 2. - 1.25);
            let mut arc = |to: f32, color: Hsla| {
                let n = (48. * to).ceil().max(1.) as usize;
                let at = |i: usize| {
                    let a = std::f32::consts::TAU * (to * i as f32 / n as f32 - 0.25);
                    point(c.x + px(r * a.cos()), c.y + px(r * a.sin()))
                };
                let mut path = PathBuilder::stroke(px(2.5));
                path.move_to(at(0));
                (1..=n).for_each(|i| path.line_to(at(i)));
                if let Ok(path) = path.build() {
                    window.paint_path(path, color);
                }
            };
            arc(1., back);
            if part > 0. {
                arc(part.max(0.03), front);
            }
        },
    )
    .flex_none()
    .size(px(side))
}

impl Shell {
    fn limits(&self) -> Vec<Limit> {
        let now = now_ms() as i64 / 1000;
        self.prefs.limits.iter().map(|(key, used, resets)| Limit::new(key, *used, *resets, now)).collect()
    }

    /// How full the circle of the field is: the session, as it is what runs out first in a day.
    pub fn usage_part(&self) -> Option<f32> {
        let session = self.limits().into_iter().find(|l| l.key == "five_hour").map(|l| l.used);
        session.or_else(|| self.context.get(&self.page_key()).map(|(used, max)| (*used as f32 / *max as f32).min(1.)))
    }

    /// The limits side by side, a large figure over its gauge; the conversation below.
    pub fn usage_card(&self, k: &Ink) -> impl IntoElement + use<> {
        let now = now_ms() as i64 / 1000;
        let limits = self.limits();
        let tile = |l: &Limit| {
            let color = if l.runs_out(now).is_some() { k.removed } else { tone(l.used, k) };
            div()
                .flex_1()
                .min_w(px(128.))
                .child(div().text_size(px(12.)).text_color(k.dim).child(crate::view::fading(l.name())))
                .child(
                    div()
                        .mt(px(2.))
                        .flex()
                        .items_baseline()
                        .gap(px(3.))
                        .child(div().text_size(px(28.)).line_height(px(36.)).font_weight(FontWeight::MEDIUM).text_color(k.ink).child(format!("{:.0}", l.used * 100.)))
                        .child(div().text_size(px(14.)).text_color(k.faint).child("%")),
                )
                .child(div().mt(px(6.)).child(gauge(l.used, 22, 14., color, k)))
                .child(div().mt(px(8.)).h(px(16.)).text_size(px(11.5)).line_height(px(16.)).text_color(k.faint).when(l.resets > now, |d| d.child(format!("{} {}", tr("Resets", "Repart"), clock(l.resets, now)))))
        };
        let context = self.context.get(&self.page_key()).map(|(used, max)| {
            let part = (*used as f32 / *max as f32).min(1.);
            div()
                .when(!limits.is_empty(), |d| d.mt(px(12.)))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .text_size(px(12.))
                        .child(div().text_color(k.dim).child(tr("This conversation", "Cette conversation")))
                        .child(div().flex().gap(px(4.)).child(div().text_color(k.soft).child(format!("{} k", used / 1000))).child(div().text_color(k.faint).child(format!("/ {} k", max / 1000)))),
                )
                .child(div().mt(px(8.)).child(gauge(part, 46, 6., tone(part, k), k)))
        });
        // Only what calls for slowing down is put in words.
        let warn = limits.iter().find_map(|l| l.runs_out(now).map(|at| format!("{} {} {}", l.name(), tr("runs out around", "épuisée vers"), short(at, now))));
        div()
            .w(px(304.))
            .p(px(11.))
            .child(div().flex().flex_wrap().gap_x(px(20.)).gap_y(px(14.)).children(limits.iter().map(tile)))
            .children(warn.map(|w| div().mt(px(8.)).text_size(px(12.)).text_color(k.removed).child(w)))
            .children(context)
    }
}

#[cfg(test)]
mod tests {
    use super::Limit;

    #[test]
    fn tells_when_a_limit_runs_out_before_it_starts_again() {
        let now = 1_000_000;
        // Half of the five hours left, 80 % used: the last 20 % go in 37 min 30.
        let l = Limit::new("five_hour", 0.8, now + 9000, now);
        assert!((l.runs_out(now).unwrap() - (now + 2250)).abs() < 5);
        // Slower than the clock: it lasts.
        assert_eq!(Limit::new("five_hour", 0.4, now + 9000, now).runs_out(now), None);
        // Barely begun, nothing to go by.
        assert_eq!(Limit::new("seven_day", 0.3, now + 7 * 86400 - 60, now).runs_out(now), None);
        // Started again since it was read.
        let l = Limit::new("five_hour", 0.9, now - 1, now);
        assert_eq!((l.used, l.resets), (0., 0));
    }
}
