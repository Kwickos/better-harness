//! The character that sits behind the edge of the field: each Claude has its own. It reads along
//! while you type, works while Claude works, waves once it is done and dozes off when all is quiet.
//! Drawn in Blender for this app: `art/characters` (`bars.sh`, then `pack.py`).

use crate::app::*;
use crate::convo::Convo;
use crate::view::Cx;
use gpui_kit::*;
use gpui_kit::prelude::FluentBuilder;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// Its picture, in points. The edge it sits behind is `EDGE` under the top: its paws hang over.
const WIDE: f32 = 200.;
const HIGH: f32 = 220.;
const EDGE: f32 = 205.;
/// Pixels per point.
const SHARP: f32 = 2.;
/// Between it and the right end of the field.
const ASIDE: f32 = 24.;
const TICK: Duration = Duration::from_millis(40);
/// Quiet for this long, it falls asleep.
const CALM: Duration = Duration::from_secs(20);
/// Ticks it keeps still between two glances, next to a text being read.
const STILL: u32 = 40;

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Who {
    #[default]
    Fox,
    Cat,
    Bunny,
    Dog,
    Hedgehog,
}

impl Who {
    pub fn of(model: &str) -> Self {
        let m = model.to_lowercase();
        match () {
            _ if m.contains("opus") || m == "best" => Who::Fox,
            _ if m.contains("sonnet") => Who::Cat,
            _ if m.contains("haiku") => Who::Bunny,
            _ if m.contains("fable") => Who::Dog,
            _ => Who::Hedgehog,
        }
    }

    /// How far it reaches above the edge, and a little more.
    fn tall(self) -> f32 {
        [166., 158., 194., 150., 162.][self as usize]
    }

    /// Its ears are not where they were at the middle of a breath: it finishes it.
    fn floppy(self) -> bool {
        matches!(self, Who::Bunny | Who::Dog)
    }

    fn reel(self) -> &'static Reel {
        static REELS: [OnceLock<Reel>; 5] = [const { OnceLock::new() }; 5];
        REELS[self as usize].get_or_init(|| {
            Reel::read(match self {
                Who::Fox => include_bytes!("../assets/pals/fox.pal"),
                Who::Cat => include_bytes!("../assets/pals/cat.pal"),
                Who::Bunny => include_bytes!("../assets/pals/bunny.pal"),
                Who::Dog => include_bytes!("../assets/pals/dog.pal"),
                Who::Hedgehog => include_bytes!("../assets/pals/hedgehog.pal"),
            })
        })
    }
}

/// What it is at. Everything goes through `Idle`, the pose all clips start and end on.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Mood {
    /// Below the edge, out of sight.
    #[default]
    Gone,
    /// Down behind the edge, holding on to it, only its eyes over it.
    Peek,
    Idle,
    Read,
    Work,
    Sleep,
}

impl Mood {
    /// Plays over and over.
    fn round(self) -> &'static str {
        ["", "peek", "breathe", "read", "typing", "sleep"][self as usize]
    }

    /// From the pose at rest to this one; from out of sight to rest for `Gone`. Backwards to return.
    fn way(self) -> &'static str {
        ["arrive", "duck", "", "read-in", "work-in", "sleep-in"][self as usize]
    }
}

#[derive(serde::Deserialize)]
struct Head {
    /// The part of the picture that is ever drawn on, in pixels.
    #[serde(rename = "box")]
    area: [u32; 4],
    /// Start, length, number of pictures, ticks each one lasts.
    clips: HashMap<String, [usize; 4]>,
}

/// All the clips of one character: 256 colours, and a number per pixel.
struct Reel {
    head: Head,
    colours: &'static [u8],
    body: &'static [u8],
}

impl Reel {
    fn read(file: &'static [u8]) -> Self {
        let (size, rest) = file.split_at(4);
        let (head, rest) = rest.split_at(u32::from_le_bytes(size.try_into().unwrap()) as usize);
        let (colours, body) = rest.split_at(4 * 256);
        Self { head: serde_json::from_slice(head).expect("our own file"), colours, body }
    }

    fn count(&self, clip: &str) -> usize {
        self.head.clips[clip][2]
    }

    fn hold(&self, clip: &str) -> u32 {
        self.head.clips[clip][3] as u32
    }
}

/// A clip ready to be drawn.
struct Film {
    who: Who,
    clip: &'static str,
    pixels: Vec<u8>,
}

impl Film {
    fn load(who: Who, clip: &'static str) -> Self {
        let reel = who.reel();
        let [start, len, count, _] = reel.head.clips[clip];
        let [_, _, w, h] = reel.head.area;
        let pixels = zstd::bulk::decompress(&reel.body[start..start + len], count * (w * h) as usize).unwrap_or_default();
        Self { who, clip, pixels }
    }

    fn picture(&self, n: usize) -> Option<Arc<RenderImage>> {
        let reel = self.who.reel();
        let [_, _, w, h] = reel.head.area;
        let size = (w * h) as usize;
        let mut out = Vec::with_capacity(size * 4);
        for &p in self.pixels.get(n * size..(n + 1) * size)? {
            let at = p as usize * 4;
            out.extend_from_slice(&reel.colours[at..at + 4]);
        }
        Some(Arc::new(RenderImage::new(vec![image::Frame::new(image::RgbaImage::from_raw(w, h, out)?)])))
    }
}

/// Which picture comes next: one mood wanted, clips to get there.
#[derive(Default)]
struct Actor {
    who: Who,
    at: Mood,
    want: Mood,
    clip: Option<&'static str>,
    n: usize,
    back: bool,
    /// Its mood once the clip is over.
    then: Mood,
    /// Clips to play once, from the pose at rest.
    once: Vec<&'static str>,
    breaths: usize,
    stood: u32,
}

impl Actor {
    fn play(&mut self, clip: &'static str, back: bool, then: Mood) {
        self.n = if back { self.who.reel().count(clip) - 1 } else { 0 };
        (self.clip, self.back, self.then) = (Some(clip), back, then);
    }

    /// Something to play once, now. Work comes first, and so does the text it would hide.
    fn asked(&self) -> bool {
        !self.once.is_empty() && !matches!(self.want, Mood::Work | Mood::Gone | Mood::Peek)
    }

    /// The last clip is over.
    fn next(&mut self) {
        self.clip = None;
        let rest = self.at == Mood::Idle;
        match () {
            _ if rest && self.asked() => {
                let clip = self.once.remove(0);
                self.play(clip, false, Mood::Idle);
            }
            _ if rest && self.at != self.want => self.play(self.want.way(), self.want == Mood::Gone, self.want),
            _ if self.at != self.want || !rest && self.asked() => self.play(self.at.way(), self.at != Mood::Gone, Mood::Idle),
            _ if self.at == Mood::Gone => {}
            _ => {
                self.breaths += rest as usize;
                // Now and then it looks around, or does what only it does.
                match self.breaths % 6 {
                    3 if rest => self.play("look", false, Mood::Idle),
                    0 if rest => self.play("own", false, Mood::Idle),
                    _ => self.play(self.at.round(), false, self.at),
                }
            }
        }
    }

    /// Moves on, and says how many ticks the new picture lasts.
    fn step(&mut self) -> u32 {
        let Some(clip) = self.clip else {
            self.next();
            return self.clip.map_or(1, |c| self.who.reel().hold(c));
        };
        let (count, hold) = (self.who.reel().count(clip), self.who.reel().hold(clip));
        // The reader is back before it was down, or leaves again before it was up: it turns round.
        if clip == "duck" && self.back == (self.want == Mood::Peek) {
            self.back = !self.back;
            self.then = if self.back { Mood::Idle } else { Mood::Peek };
        }
        let round = clip == self.at.round();
        let leaves = self.at != self.want || self.asked();
        // Expected elsewhere, it cuts a breath short, or a glance: who types does not wait for it.
        // In front of a text being read, it makes room at once, whatever it was doing.
        let hide = (leaves || clip == "duck") && matches!(self.want, Mood::Gone | Mood::Peek);
        let rush = hide || leaves && (round || clip == "look" || clip == "own");
        // Where a clip comes by the pose it starts on.
        let early = match clip {
            "breathe" if !self.who.floppy() => count / 2,
            "peek" => count / 3,
            _ => count,
        };
        if clip == "peek" && !leaves && self.n % early == 0 && self.stood < STILL {
            self.stood += 1;
            return 1;
        }
        self.stood = 0;
        for _ in 0..if rush { 4 + hide as u32 - hold } else { 1 } {
            let end = if self.back { self.n == 0 } else { self.n + 1 >= count || rush && self.n > 0 && self.n % early == 0 };
            if end {
                self.at = self.then;
                self.next();
                return self.clip.map_or(1, |c| self.who.reel().hold(c));
            }
            self.n = if self.back { self.n - 1 } else { self.n + 1 };
        }
        if rush { 1 } else { hold }
    }
}

/// The conversation as it last saw it.
#[derive(Default, PartialEq, Clone)]
struct Seen {
    page: String,
    works: bool,
    asks: bool,
    typed: usize,
}

#[derive(Default)]
pub struct Pal {
    actor: Actor,
    /// Who is expected, and doing what.
    who: Who,
    mood: Mood,
    seen: Seen,
    /// The user stopped Claude: nothing to wave about.
    stopped: bool,
    /// Something happened.
    stirred: Option<Instant>,
    /// There is room for it above the field.
    fits: bool,
    /// Its place is on screen, in the window in use.
    shown: bool,
    active: bool,
    running: bool,
    film: Option<Arc<Film>>,
    frame: Option<Arc<RenderImage>>,
    /// The picture in `frame`.
    drawn: Option<Shot>,
}

/// Who, the clip, and which of its pictures.
type Shot = (Who, &'static str, usize);

impl Pal {
    fn aim(&mut self) {
        let quiet = self.stirred.is_some_and(|t| t.elapsed() > CALM) && self.actor.once.is_empty();
        self.actor.want = match self.mood {
            _ if self.actor.who != self.who => Mood::Gone,
            Mood::Idle if quiet => Mood::Sleep,
            mood => mood,
        };
    }

    /// Nothing moves: no need to draw the window again and again.
    fn still(&self) -> bool {
        let a = &self.actor;
        let out = a.at == Mood::Gone && a.clip.is_none() && self.who == a.who && self.mood == Mood::Gone;
        !self.shown || out || (!self.active && a.at == a.want && matches!(a.at, Mood::Sleep | Mood::Peek))
    }

    /// The next picture to draw, and for how long; None when it can stop there.
    fn turn(&mut self) -> Option<(Option<Shot>, Duration)> {
        self.aim();
        if self.still() {
            return None;
        }
        // One leaves, the other comes.
        if self.actor.at == Mood::Gone && self.actor.clip.is_none() && self.actor.who != self.who {
            self.actor = Actor { who: self.who, ..Default::default() };
            self.aim();
        }
        let ticks = self.actor.step();
        Some((self.actor.clip.map(|c| (self.actor.who, c, self.actor.n)), TICK * ticks))
    }
}

/// The reader is further up in the conversation. `is_scrolled_to_end` only answers once every row
/// has been measured, which never happens in a long conversation.
pub fn behind(c: &Convo) -> bool {
    let l = &c.list;
    !l.is_following_tail() && l.max_offset_for_scrollbar().y + l.scroll_px_offset_for_scrollbar().y > px(1.)
}

impl Shell {
    pub fn pal_who(&self) -> Who {
        Who::of(&self.in_use(false).0.unwrap_or_default())
    }

    /// Left free under the text of a conversation: it hides none of it.
    pub fn pal_room(&self) -> f32 {
        if self.pal.fits { self.pal_who().tall() } else { 28. }
    }

    /// Tells it what is going on.
    pub fn tend_pal(&mut self, window: &Window, cx: &mut Context<Self>) {
        let who = self.pal_who();
        let typed = self.input.read(cx).value().trim().len();
        let high = f32::from(window.viewport_size().height);
        let c = match &self.page {
            Page::Convo(sid) => self.convos.get(sid),
            Page::Index => None,
        };
        let seen = Seen { page: self.page_key(), works: c.is_some_and(|c| c.started.is_some()), asks: c.is_some_and(|c| !c.perms.is_empty()), typed };
        // In a low window the text needs the room; on the first page, the title does.
        let fits = match c {
            Some(_) => high >= 600.,
            None => high >= 680. && self.sheet_width >= 600.,
        };
        let mood = match c {
            _ if !fits => Mood::Gone,
            // Reading further up: it leaves the text alone, and looks on.
            Some(c) if behind(c) => Mood::Peek,
            _ if seen.asks => Mood::Idle,
            _ if seen.works => Mood::Work,
            _ if typed > 0 => Mood::Read,
            _ => Mood::Idle,
        };
        let stopped = c.is_some_and(|c| c.stopped);
        let p = &mut self.pal;
        p.stopped |= stopped;
        if p.seen != seen || p.mood != mood || p.who != who || p.stirred.is_none() {
            p.stirred = Some(Instant::now());
        }
        if p.seen.page != seen.page {
            p.actor.once.clear();
            p.stopped = false;
        } else {
            let (asked, done) = (seen.asks && !p.seen.asks, p.seen.works && !seen.works);
            if (asked || done && !p.stopped) && p.actor.once.is_empty() {
                p.actor.once.push("hello");
            }
            if done {
                p.stopped = false;
            }
        }
        (p.seen, p.mood, p.who) = (seen, mood, who);
        (p.fits, p.shown, p.active) = (fits, self.settings.is_none(), window.is_window_active());
        p.aim();
        if !p.still() {
            self.wake_pal(cx);
        }
    }

    fn wake_pal(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.pal.running, true) {
            return;
        }
        cx.spawn(async move |this, cx| {
            loop {
                let from = Instant::now();
                let turn = this.update(cx, |s, _| {
                    let turn = s.pal.turn();
                    s.pal.running = turn.is_some();
                    turn.map(|t| (t, s.pal.film.clone(), s.pal.drawn))
                });
                let Ok(Some(((shot, lasts), film, was))) = turn else { return };
                if shot.is_some() && shot == was {
                    cx.background_executor().timer(lasts).await;
                    continue;
                }
                let drawn = match shot {
                    None => None,
                    Some((who, clip, n)) => Some(
                        cx.background_executor()
                            .spawn(async move {
                                let film = film.filter(|f| f.who == who && f.clip == clip).unwrap_or_else(|| Arc::new(Film::load(who, clip)));
                                (film.picture(n), film)
                            })
                            .await,
                    ),
                };
                let shown = this.update(cx, |s, cx| {
                    let (frame, film) = drawn.map_or((None, None), |(p, f)| (p, Some(f)));
                    s.pal.film = film;
                    s.pal.drawn = shot;
                    if let Some(old) = std::mem::replace(&mut s.pal.frame, frame) {
                        cx.drop_image(old, None);
                    }
                    cx.notify();
                });
                if shown.is_err() {
                    return;
                }
                cx.background_executor().timer(lasts.saturating_sub(from.elapsed())).await;
            }
        })
        .detach();
    }

    /// Goes in what it sits on, over its top edge.
    pub fn pal_view(&self, cx: &mut Cx) -> Option<impl IntoElement + use<>> {
        let frame = self.pal.frame.clone()?;
        let [x, y, w, h] = self.pal.actor.who.reel().head.area.map(|v| px(v as f32 / SHARP));
        let picture = canvas(
            |_, _, _| {},
            move |b, _, window, _| {
                let at = Bounds { origin: b.origin + point(x, y), size: size(w, h) };
                let _ = window.paint_image(at, at, Corners::default(), frame, 0, false);
            },
        );
        Some(
            div()
                .absolute()
                .top(px(-EDGE))
                .right(px(ASIDE))
                .w(px(WIDE))
                .h(px(HIGH))
                .child(picture.absolute().size_full())
                // While it peeks, the clicks are for the text.
                .when(self.pal.mood != Mood::Peek, |d| d.child(div().id("pal").test_support().absolute().left(px(50.)).top(px(EDGE - 130.)).w(px(105.)).h(px(125.)).cursor_pointer().on_click(cx.listener(|s, _, _, cx| {
                    let p = &mut s.pal;
                    p.stirred = Some(Instant::now());
                    // At work, it doesn't look up.
                    if p.mood != Mood::Work && p.actor.once.is_empty() {
                        p.actor.once.push("hello");
                    }
                    cx.notify();
                })))),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Actor, EDGE, Film, Mood, SHARP, TICK, Who};
    use std::time::Duration;

    const ALL: [Who; 5] = [Who::Fox, Who::Cat, Who::Bunny, Who::Dog, Who::Hedgehog];

    #[test]
    fn each_model_has_its_own() {
        assert_eq!(["claude-opus-5-6", "claude-sonnet-5-6", "claude-haiku-5-5", "claude-fable-5-2", "other"].map(Who::of), ALL);
    }

    #[test]
    fn every_clip_can_be_drawn() {
        for who in ALL {
            for clip in ["arrive", "breathe", "look", "own", "read-in", "read", "work-in", "typing", "hello", "sleep-in", "sleep", "duck", "peek"] {
                let film = Film::load(who, clip);
                let last = who.reel().count(clip) - 1;
                assert!(film.picture(0).is_some() && film.picture(last).is_some(), "{who:?} {clip}");
                assert!(film.picture(last + 1).is_none(), "{who:?} {clip}");
            }
        }
    }

    /// Ticks until it is there.
    fn reach(a: &mut Actor, mood: Mood) -> u32 {
        a.want = mood;
        let mut ticks = 0;
        while a.at != mood {
            ticks += a.step();
            assert!(ticks < 400, "never {mood:?}");
        }
        ticks
    }

    #[test]
    fn it_gets_from_any_mood_to_any_other() {
        let moods = [Mood::Gone, Mood::Peek, Mood::Idle, Mood::Read, Mood::Work, Mood::Sleep];
        for who in ALL {
            for from in moods {
                for to in moods {
                    let mut a = Actor { who, ..Default::default() };
                    reach(&mut a, from);
                    a.step();
                    reach(&mut a, to);
                }
            }
        }
    }

    #[test]
    fn who_types_does_not_wait() {
        for who in ALL {
            let mut a = Actor { who, ..Default::default() };
            reach(&mut a, Mood::Idle);
            for clip in ["breathe", "look", "own"] {
                a.play(clip, false, Mood::Idle);
                let ticks = reach(&mut a, Mood::Read);
                assert!(TICK * ticks < Duration::from_millis(1600), "{who:?} {clip}: {ticks}");
                reach(&mut a, Mood::Idle);
            }
        }
    }

    #[test]
    fn it_does_not_stay_in_front_of_the_text() {
        for (who, away) in ALL.into_iter().flat_map(|w| [(w, Mood::Gone), (w, Mood::Peek)]) {
            for mood in [Mood::Read, Mood::Work, Mood::Sleep] {
                let mut a = Actor { who, ..Default::default() };
                reach(&mut a, mood);
                a.step();
                let ticks = reach(&mut a, away);
                assert!(TICK * ticks < Duration::from_millis(1300), "{who:?} {mood:?}: {ticks}");
            }
            let mut a = Actor { who, ..Default::default() };
            reach(&mut a, Mood::Idle);
            a.play("hello", false, Mood::Idle);
            let ticks = reach(&mut a, away);
            assert!(TICK * ticks < Duration::from_millis(1000), "{who:?}: {ticks}");
        }
    }

    /// How far the picture reaches above the edge.
    fn out(a: &Actor) -> f32 {
        let (film, reel) = (Film::load(a.who, a.clip.unwrap()), a.who.reel());
        let [_, y, w, h] = reel.head.area;
        let size = (w * h) as usize;
        let top = film.pixels[a.n * size..][..size].iter().position(|&p| reel.colours[p as usize * 4 + 3] > 40).unwrap() as u32 / w;
        EDGE - (y + top) as f32 / SHARP
    }

    #[test]
    fn it_stays_low_while_the_text_is_read() {
        for who in ALL {
            let mut a = Actor { who, ..Default::default() };
            reach(&mut a, Mood::Peek);
            a.once.push("hello");
            for _ in 0..300 {
                a.step();
                assert_eq!((a.at, a.clip), (Mood::Peek, Some("peek")));
                assert!(out(&a) < who.tall() * 0.62, "{who:?} {}: {}", a.n, out(&a));
            }
            // It waits for the reader to be back to wave.
            a.want = Mood::Idle;
            assert!(waves(&mut a));
        }
    }

    #[test]
    fn it_comes_back_with_the_reader() {
        for who in ALL {
            // Whatever it was doing down there.
            for since in 0..260 {
                let mut a = Actor { who, ..Default::default() };
                reach(&mut a, Mood::Peek);
                (0..since).for_each(|_| _ = a.step());
                let ticks = reach(&mut a, Mood::Idle);
                assert!(TICK * ticks < Duration::from_millis(1600), "{who:?} {since}: {ticks}");
            }
        }
    }

    /// Up and down in a hurry, it turns round where it is.
    #[test]
    fn it_turns_round_on_its_way() {
        for who in ALL {
            for turns in 1..20 {
                let mut a = Actor { who, ..Default::default() };
                reach(&mut a, Mood::Peek);
                a.want = Mood::Idle;
                (0..turns).for_each(|_| _ = a.step());
                let (clip, n) = (a.clip, a.n);
                a.want = Mood::Peek;
                a.step();
                if clip == Some("duck") && a.clip == clip {
                    assert!(a.n >= n && a.n - n <= 4, "{who:?} {turns}: {n} to {}", a.n);
                }
                while a.clip != Some("peek") {
                    a.step();
                }
                assert_eq!(a.at, Mood::Peek);
            }
        }
    }

    fn waves(a: &mut Actor) -> bool {
        (0..300).any(|_| {
            a.step();
            a.clip == Some("hello")
        })
    }

    #[test]
    fn it_looks_up_to_wave_and_reads_on() {
        let mut a = Actor::default();
        reach(&mut a, Mood::Read);
        a.once.push("hello");
        assert!(waves(&mut a));
        a.step();
        assert_eq!(a.at, Mood::Idle);
        reach(&mut a, Mood::Read);
        assert!(!waves(&mut a));
    }

    #[test]
    fn work_comes_before_a_wave() {
        let mut a = Actor::default();
        reach(&mut a, Mood::Work);
        a.once.push("hello");
        for _ in 0..300 {
            a.step();
            assert_eq!(a.clip, Some("typing"));
        }
        a.want = Mood::Idle;
        assert!(waves(&mut a));
    }
}
