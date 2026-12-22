//! Who is at work in the conversation: a strip of night (or day) where each Claude is a creature
//! that walks to what it is doing, and the list of what they do.
//! Creatures: Free Pets Pack by Frakassets, CC BY 4.0 (`assets/world/LICENSE-Frakassets.txt`).

use crate::app::*;
use crate::convo::{Convo, Step, lasted, wording};
use crate::engine::i18n::tr;
use crate::ink::Ink;
use crate::side::{Side, head};
use crate::view::{Cx, fading, icon, spark, tool};
use gpui_kit::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Size of the scenery, in its own pixels; one of them takes `ZOOM` points on screen.
const WIDTH: f32 = 732.;
const HEIGHT: f32 = 88.;
const ZOOM: f32 = 2.;
/// Each drawn pixel is made of this many: they stay sharp on any screen.
const SHARP: u32 = 4;
const CELL: u32 = 48;
/// Pixels per second.
const SPEED: f32 = 120.;
const MAIN: &str = "";

#[derive(Clone, Copy, PartialEq, Debug)]
enum Spot {
    Gate,
    Library,
    Telescope,
    Bench,
    Fire,
    Terminal,
    Antenna,
    Board,
    Mailbox,
}

impl Spot {
    fn x(self) -> f32 {
        [48., 146., 236., 324., 424., 506., 544., 606., 694.][self as usize]
    }
}

struct Critter {
    x: f32,
    left: bool,
    spot: Spot,
    /// Since it is where it goes.
    since: Instant,
}

#[derive(Default)]
pub struct World {
    critters: HashMap<String, Critter>,
    /// Conversation they belong to.
    sid: String,
    /// Left side of what is on screen, in scenery pixels.
    camera: Option<f32>,
    born: Option<Instant>,
    running: bool,
    art: RefCell<Art>,
}

#[derive(Default)]
struct Art {
    scenery: HashMap<bool, Arc<RenderImage>>,
    sheets: HashMap<&'static str, Sheet>,
    cells: HashMap<(&'static str, usize), Arc<RenderImage>>,
}

struct Sheet {
    pixels: image::RgbaImage,
    cells: Vec<(u32, u32, u64)>,
    tags: Vec<(String, usize, usize)>,
    pivot: (f32, f32),
}

fn files(species: &str) -> (&'static [u8], &'static str) {
    macro_rules! of {
        ($($name:literal),*) => { match species { $($name => (include_bytes!(concat!("../assets/world/", $name, ".png")), include_str!(concat!("../assets/world/", $name, ".json"))),)* _ => unreachable!() } };
    }
    of!("fox", "cat", "bunny", "puppy", "hedgehog")
}

fn species(model: &str) -> &'static str {
    let m = model.to_lowercase();
    match () {
        _ if m.contains("opus") || m == "best" => "fox",
        _ if m.contains("sonnet") => "cat",
        _ if m.contains("haiku") => "bunny",
        _ if m.contains("fable") => "puppy",
        _ => "hedgehog",
    }
}

/// Enlarged without smoothing, in the byte order the window draws.
fn sharp(picture: image::RgbaImage) -> Arc<RenderImage> {
    let (w, h) = picture.dimensions();
    let mut big = image::imageops::resize(&picture, w * SHARP, h * SHARP, image::imageops::FilterType::Nearest);
    big.pixels_mut().for_each(|p| p.0.swap(0, 2));
    Arc::new(RenderImage::new(vec![image::Frame::new(big)]))
}

impl Sheet {
    fn read(name: &str) -> Self {
        let (png, json) = files(name);
        let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
        let n = |v: &serde_json::Value| v.as_u64().unwrap_or(0);
        let all = |v: &serde_json::Value| v.as_array().cloned().unwrap_or_default();
        Self {
            pixels: image::load_from_memory(png).map(|i| i.into_rgba8()).unwrap_or_default(),
            cells: all(&v["frames"]).iter().map(|f| (n(&f["frame"]["x"]) as u32, n(&f["frame"]["y"]) as u32, n(&f["duration"]))).collect(),
            tags: all(&v["meta"]["frameTags"]).iter().map(|t| (t["name"].as_str().unwrap_or("").into(), n(&t["from"]) as usize, n(&t["to"]) as usize)).collect(),
            pivot: (v["meta"]["pivot"]["x"].as_f64().unwrap_or(24.) as f32, v["meta"]["pivot"]["y"].as_f64().unwrap_or(40.) as f32),
        }
    }

    /// The cell of an animation at this time.
    fn at(&self, tag: &str, ms: u64) -> usize {
        let Some((_, from, to)) = self.tags.iter().find(|t| t.0 == tag) else { return 0 };
        let mut left = ms % (*from..=*to).map(|i| self.cells[i].2).sum::<u64>().max(1);
        for i in *from..=*to {
            if left < self.cells[i].2 {
                return i;
            }
            left -= self.cells[i].2;
        }
        *to
    }
}

impl Art {
    fn scenery(&mut self, dark: bool) -> Arc<RenderImage> {
        self.scenery
            .entry(dark)
            .or_insert_with(|| {
                let png: &[u8] = if dark { include_bytes!("../assets/world/world-night.png") } else { include_bytes!("../assets/world/world-day.png") };
                sharp(image::load_from_memory(png).map(|i| i.into_rgba8()).unwrap_or_default())
            })
            .clone()
    }

    fn cell(&mut self, name: &'static str, tag: &str, ms: u64) -> (Arc<RenderImage>, (f32, f32)) {
        let sheet = self.sheets.entry(name).or_insert_with(|| Sheet::read(name));
        let i = sheet.at(tag, ms);
        let picture = self.cells.entry((name, i)).or_insert_with(|| {
            let (x, y, _) = sheet.cells[i];
            sharp(image::imageops::crop_imm(&sheet.pixels, x, y, CELL, CELL).to_image())
        });
        (picture.clone(), sheet.pivot)
    }
}

/// Where a step is done.
fn spot_of(s: &Step) -> Spot {
    let head = s.summary.trim_start();
    match s.name.as_str() {
        "Read" | "Skill" => Spot::Library,
        "Grep" | "Glob" | "ToolSearch" | "LSP" => Spot::Telescope,
        "Edit" | "MultiEdit" | "Write" | "NotebookEdit" => Spot::Bench,
        "Bash" if head.starts_with("git push") || head.starts_with("gh ") || head.starts_with("curl ") => Spot::Antenna,
        "Bash" if ["cat ", "head ", "tail ", "sed -n", "git log", "git show"].iter().any(|c| head.starts_with(c)) => Spot::Library,
        "Bash" if ["grep ", "rg ", "ls", "find ", "tree"].iter().any(|c| head.starts_with(c)) => Spot::Telescope,
        "WebSearch" | "WebFetch" => Spot::Antenna,
        "TodoWrite" | "TaskCreate" | "TaskUpdate" | "Artifact" | "EnterPlanMode" => Spot::Board,
        "Task" | "Agent" => Spot::Gate,
        "AskUserQuestion" | "ExitPlanMode" => Spot::Mailbox,
        n if n.starts_with("mcp__") => Spot::Antenna,
        _ => Spot::Terminal,
    }
}

fn said(s: &Step) -> String {
    let (verb, what) = wording(s);
    let what: String = what.lines().next().unwrap_or("").chars().take(38).collect();
    format!("{verb} {what}").trim().to_string()
}

/// Everyone on stage: id, model, where, what it says.
fn cast(c: &Convo, model: &str) -> Vec<(String, String, Spot, String)> {
    let main = match () {
        _ if c.started.is_none() => (Spot::Fire, String::new()),
        _ if !c.perms.is_empty() => (Spot::Mailbox, tr("I'm waiting for you", "Je t'attends").into()),
        _ if !c.live.is_empty() && !c.thinking => (Spot::Mailbox, tr("Writing to you", "Je t'écris").into()),
        _ => c.running().map_or((Spot::Board, tr("Thinking…", "Je réfléchis…").into()), |s| (spot_of(s), said(s))),
    };
    let mut all = vec![(MAIN.to_string(), model.to_string(), main.0, main.1)];
    all.extend(c.agents.iter().filter(|a| a.done.is_none()).map(|a| {
        let (spot, says) = a.steps.last().map_or((Spot::Gate, a.mission.clone()), |s| (spot_of(s), said(s)));
        (a.id.clone(), if a.model.is_empty() { model.into() } else { a.model.clone() }, spot, says)
    }));
    all
}

impl Shell {
    fn stage(&self) -> Option<(String, Vec<(String, String, Spot, String)>)> {
        let Page::Convo(sid) = &self.page else { return None };
        let model = self.sessions.iter().find(|s| s.sid == *sid).and_then(|s| s.model.clone()).unwrap_or_default();
        Some((sid.clone(), cast(self.convos.get(sid)?, &model)))
    }

    /// Moves the world while it is on screen: slower once everyone sleeps.
    pub fn animate_world(&mut self, cx: &mut Context<Self>) {
        self.world.born.get_or_insert_with(Instant::now);
        if std::mem::replace(&mut self.world.running, true) {
            return;
        }
        cx.spawn(async move |this, cx| {
            let mut last = Instant::now();
            loop {
                let dt = last.elapsed().as_secs_f32().min(0.3);
                last = Instant::now();
                let calm = this.update(cx, |s, cx| {
                    if s.side != Some(Side::Agents) {
                        s.world.running = false;
                        return None;
                    }
                    let stage = s.stage()?;
                    let calm = s.world.step(stage, dt);
                    cx.notify();
                    Some(calm)
                });
                let Ok(Some(calm)) = calm else {
                    let _ = this.update(cx, |s, _| s.world.running = false);
                    return;
                };
                cx.background_executor().timer(Duration::from_millis(if calm { 260 } else { 66 })).await;
            }
        })
        .detach();
    }

    pub fn agents_view(&self, k: &Ink, cx: &mut Cx) -> AnyElement {
        let Page::Convo(sid) = &self.page else { return div().into_any_element() };
        let (Some(c), Some((_, cast))) = (self.convos.get(sid), self.stage()) else { return div().into_any_element() };
        let now = c.running().map(said);
        let main = match () {
            _ if c.started.is_none() => tr("Resting by the fire", "Se repose près du feu").to_string(),
            _ if !c.perms.is_empty() => tr("Waits for you", "T'attend").into(),
            _ => now.unwrap_or_else(|| tr("Thinks", "Réfléchit").into()),
        };
        let row = |id: usize, name: String, about: String, side: AnyElement, time: String| {
            div()
                .id(("agent", id))
                .test_support()
                .min_h(px(48.))
                .px(px(8.))
                .flex()
                .items_center()
                .gap(px(12.))
                .child(div().w(px(16.)).flex_none().flex().justify_center().child(side))
                .child(div().flex_1().min_w_0().child(div().font_weight(FontWeight::MEDIUM).child(fading(name))).child(div().text_size(px(12.)).text_color(k.faint).child(fading(about))))
                .child(div().flex_none().text_size(px(12.)).text_color(k.faint).child(time))
        };
        let busy = |on: bool| if on { spark(self.beat, k.ink).into_any_element() } else { icon("check", 14., k.faint).into_any_element() };
        let time = |t: Option<Instant>| t.map(|t| lasted(t.elapsed().as_millis() as u64)).unwrap_or_default();
        div()
            .id("agents-pane")
            .test_support()
            .flex()
            .flex_col()
            .size_full()
            .child(head().child(div().flex_1().font_weight(FontWeight::MEDIUM).child(tr("Agents at work", "Agents au travail"))).child(tool("close-agents", "x", k).on_click(cx.listener(|s, _, _, cx| s.close_side(cx)))))
            .child(self.world.view(&cast, k))
            .child(
                div().id("agent-list").flex_1().min_h_0().overflow_y_scroll().p(px(8.)).child(row(0, "Claude".into(), main, busy(c.started.is_some()), time(c.started))).children(c.agents.iter().enumerate().rev().map(|(i, a)| {
                    let about = match a.done {
                        Some(true) => tr("Handed in its report", "A rendu son rapport").into(),
                        Some(false) => tr("Could not finish", "N'a pas pu finir").into(),
                        None => a.steps.last().map(said).unwrap_or_else(|| tr("Getting started", "Se met en route").into()),
                    };
                    let steps = match a.steps.len() {
                        0 => String::new(),
                        1 => format!("1 {}", tr("step", "étape")),
                        n => format!("{n} {}", tr("steps", "étapes")),
                    };
                    let side = if a.done.is_none() { time(Some(a.started)) } else { steps };
                    row(i + 1, a.mission.clone(), about, busy(a.done.is_none()), side)
                })),
            )
            .into_any_element()
    }
}

impl World {
    fn step(&mut self, (sid, cast): (String, Vec<(String, String, Spot, String)>), dt: f32) -> bool {
        if self.sid != sid {
            (self.sid, self.camera) = (sid, None);
            self.critters.clear();
        }
        self.critters.retain(|id, _| cast.iter().any(|c| c.0 == *id));
        let mut calm = true;
        for (n, (id, _, spot, _)) in cast.iter().enumerate() {
            let here = cast[..n].iter().filter(|c| c.2 == *spot).count();
            // By the fire they sit on either side of it.
            let aside = if *spot == Spot::Fire { [-34., 34., -62., 62.][here % 4] } else { [0., -36., 36., -72., 72.][here % 5] };
            let to = (spot.x() + aside).clamp(24., WIDTH - 24.);
            // The others come in through the gate.
            let from = if id == MAIN { to } else { Spot::Gate.x() };
            let c = self.critters.entry(id.clone()).or_insert_with(|| Critter { x: from, left: false, spot: *spot, since: Instant::now() });
            if c.spot != *spot {
                (c.spot, c.since) = (*spot, Instant::now());
            }
            let gap = to - c.x;
            if gap.abs() > 1. {
                c.left = gap < 0.;
                c.x += gap.signum() * gap.abs().min(SPEED * dt);
                calm = false;
            } else if *spot == Spot::Fire {
                c.left = c.x > spot.x();
            } else {
                calm = false;
            }
        }
        calm
    }

    fn view(&self, cast: &[(String, String, Spot, String)], k: &Ink) -> impl IntoElement + use<> {
        let ms = self.born.map_or(0, |b| b.elapsed().as_millis() as u64);
        let mut art = self.art.borrow_mut();
        let scenery = art.scenery(k.dark);
        let mut actors = vec![];
        for (n, (id, model, spot, says)) in cast.iter().enumerate() {
            let Some(c) = self.critters.get(id) else { continue };
            let side = if c.left { "West" } else { "East" };
            let to = (c.x - spot.x()).abs();
            let walks = to > 80. || c.since.elapsed().as_millis() < 250 && to > 2.;
            let tag = match spot {
                _ if walks => format!("Walk_{side}"),
                Spot::Fire => format!("Sleep_{side}"),
                Spot::Mailbox => "Idle_South".into(),
                _ => format!("Idle_{side}"),
            };
            let (picture, pivot) = art.cell(species(model), &tag, ms + n as u64 * 700);
            actors.push((c.x, picture, pivot, says.clone()));
        }
        drop(art);
        let focus = actors.first().map_or(Spot::Fire.x(), |a| a.0);
        let (card, ink) = (k.card, k.ink);
        // What is said, one above the other when they would touch.
        let mut taken: Vec<(f32, f32, usize)> = vec![];
        let bubbles: Vec<_> = actors
            .iter()
            .filter(|a| !a.3.is_empty())
            .map(|a| {
                let half = (a.3.chars().count() as f32 * 6.4 + 20.).min(260.) / 2. / ZOOM;
                let mut level = 0;
                while taken.iter().any(|t| t.2 == level && (t.0 - a.0).abs() < t.1 + half) {
                    level += 1;
                }
                taken.push((a.0, half, level));
                (a.0, level, SharedString::from(a.3.clone()))
            })
            .collect();
        let sprites: Vec<_> = actors.into_iter().map(|a| (a.0, a.1, a.2)).collect();
        canvas(
            |_, _, _| {},
            move |b, _, window, cx| {
                let wide = f32::from(b.size.width) / ZOOM;
                // Follows the main one, without showing past the ends.
                let left = (focus - wide / 2.).clamp(0., (WIDTH - wide).max(0.));
                let at = |x: f32, y: f32| point(b.left() + px((x - left) * ZOOM), b.top() + px(y * ZOOM));
                window.with_content_mask(Some(ContentMask { bounds: b }), |window| {
                    let whole = Bounds { origin: at(0., 0.), size: size(px(WIDTH * ZOOM), px(HEIGHT * ZOOM)) };
                    let _ = window.paint_image(whole, whole, Corners::default(), scenery, 0, false);
                    for (x, picture, pivot) in sprites {
                        let side = px(CELL as f32 * ZOOM);
                        let cell = Bounds { origin: at(x.round() - pivot.0, 85. - pivot.1), size: size(side, side) };
                        let _ = window.paint_image(cell, cell, Corners::default(), picture, 0, false);
                    }
                    let style = window.text_style();
                    for (x, level, text) in bubbles {
                        // Out of the picture: the list below tells what it does.
                        if x < left || x > left + wide {
                            continue;
                        }
                        let mut run = style.to_run(text.len());
                        run.color = ink;
                        let line = window.text_system().shape_line(text, px(11.5), &[run], None);
                        let box_size = size(line.width + px(16.), px(22.));
                        let room = b.size.width - box_size.width - px(8.);
                        let x = (at(x, 0.).x - b.left() - box_size.width / 2.).max(px(8.)).min(room.max(px(8.)));
                        let origin = point(b.left() + x, b.top() + px(62. - 26. * level as f32));
                        window.paint_quad(quad(Bounds { origin, size: box_size }, Corners::all(px(9.)), card, px(0.), card, BorderStyle::Solid));
                        let _ = line.paint(point(origin.x + px(8.), origin.y + px(2.)), px(18.), TextAlign::Left, None, window, cx);
                    }
                });
            },
        )
        .flex_none()
        .w_full()
        .h(px(HEIGHT * ZOOM))
    }
}

#[cfg(test)]
mod tests {
    use super::{CELL, MAIN, Sheet, Spot, World};

    #[test]
    fn every_creature_has_its_animations() {
        for name in ["fox", "cat", "bunny", "puppy", "hedgehog"] {
            let s = Sheet::read(name);
            for tag in ["Walk_West", "Walk_East", "Sleep_West", "Sleep_East", "Idle_South", "Idle_West", "Idle_East"] {
                let i = s.at(tag, 90);
                assert!(i > 0 || tag == "Idle_East", "{name} {tag}");
                assert!(s.cells[i].0 + CELL <= s.pixels.width() && s.cells[i].1 + CELL <= s.pixels.height());
            }
        }
    }

    #[test]
    fn they_walk_to_their_work_and_rest_by_the_fire() {
        let mut w = World::default();
        let at = |spot| ("s".to_string(), vec![(MAIN.to_string(), "opus".to_string(), spot, String::new())]);
        assert!(w.step(at(Spot::Fire), 0.1));
        assert!(!w.step(at(Spot::Library), 0.1));
        for _ in 0..60 {
            w.step(at(Spot::Library), 0.1);
        }
        assert!((w.critters[MAIN].x - Spot::Library.x()).abs() <= 1.);
    }
}
