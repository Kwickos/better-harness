//! The iOS simulator beside the conversation: its live screen, under the mouse and the keyboard.
//! The bridge only runs while the pane is shown, and a frame is asked for once the last is drawn.

use crate::app::*;
use crate::engine::i18n::tr;
use crate::engine::simulator::{self, SimDevice, Simulator};
use crate::engine::simulator_tool::{Layout, layout_from, strokes};
use crate::engine::rt;
use crate::ink::Ink;
use crate::side::{Side, head};
use crate::view::{Cx, Weight, button, fading, hint, icon, tool};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// A gesture that starts this close to an edge is the system's, as on the device.
const EDGE: f32 = 10.;
const SHIFT: u32 = 225;

pub struct Sim {
    pub focus: FocusHandle,
    devices: Vec<SimDevice>,
    device: Option<String>,
    /// The device whose screen is coming in, and which round of frames this is.
    streaming: Option<String>,
    round: usize,
    frame: Option<Arc<RenderImage>>,
    booting: bool,
    trouble: Option<SharedString>,
    dark: Option<bool>,
    layout: Layout,
    place: Rc<Cell<Bounds<Pixels>>>,
    touching: bool,
    /// Pressed at an edge: a gesture if it moves, a plain tap if not.
    held: Option<(f32, f32, u8)>,
    paused: bool,
    /// The last picture went to the message.
    shot: bool,
}

impl Sim {
    pub fn new(device: Option<String>, cx: &mut Context<Shell>) -> Self {
        Self {
            focus: cx.focus_handle(),
            devices: vec![],
            device,
            streaming: None,
            round: 0,
            frame: None,
            booting: false,
            trouble: None,
            dark: None,
            layout: Layout::Qwerty,
            place: Rc::default(),
            touching: false,
            held: None,
            paused: false,
            shot: false,
        }
    }

    fn current(&self) -> Option<&SimDevice> {
        self.devices.iter().find(|d| Some(&d.udid) == self.device.as_ref())
    }

    fn label(&self, d: &SimDevice) -> String {
        let twin = self.devices.iter().filter(|o| o.name == d.name).count() > 1;
        if twin { format!("{} ({})", d.name, d.runtime) } else { d.name.clone() }
    }
}

/// JPEG bytes to what the window draws.
fn decode(jpeg: &[u8]) -> Option<Arc<RenderImage>> {
    let mut picture = image::load_from_memory(jpeg).ok()?.into_rgba8();
    picture.pixels_mut().for_each(|p| p.0.swap(0, 2));
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(picture)])))
}

/// Where a point is on the screen, from 0 to 1, and the edge it is at: 1 top, 2 left, 3 bottom, 4 right.
fn locate(at: Point<Pixels>, screen: Bounds<Pixels>) -> (f32, f32, u8) {
    let f = |p: Pixels| f32::from(p);
    let (x, y) = (f(at.x - screen.left()), f(at.y - screen.top()));
    let (w, h) = (f(screen.size.width).max(1.), f(screen.size.height).max(1.));
    let edge = match () {
        _ if h - y <= EDGE => 3,
        _ if x <= EDGE => 2,
        _ if w - x <= EDGE => 4,
        _ if y <= EDGE => 1,
        _ => 0,
    };
    ((x / w).clamp(0., 1.), (y / h).clamp(0., 1.), edge)
}

impl Shell {
    fn bridge(&self) -> Option<Arc<Simulator>> {
        self.hub.as_ref().map(|h| h.simulator().clone())
    }

    fn sim_send(&self, line: String) {
        if let Some(b) = self.bridge() {
            b.input(line);
        }
    }

    pub fn refresh_devices(&mut self, cx: &mut Context<Self>) {
        if self.side != Some(Side::Phone) {
            return;
        }
        if self.hub.is_none() {
            self.sim.devices = crate::demo::devices();
            self.sim.device.get_or_insert_with(|| "a".into());
            return cx.notify();
        }
        cx.spawn(async move |this, cx| {
            let found = rt::spawn(simulator::devices()).await.unwrap_or_else(|e| Err(e.to_string()));
            let _ = this.update(cx, |s, cx| {
                match found {
                    Ok(list) => (s.sim.devices, s.sim.trouble) = (list, None),
                    Err(e) => (s.sim.devices, s.sim.trouble) = (vec![], Some(e.into())),
                }
                if s.sim.current().is_none() {
                    let all = &s.sim.devices;
                    s.sim.device = all.iter().find(|d| d.state == "Booted").or(all.iter().find(|d| d.name.contains("iPhone"))).or(all.first()).map(|d| d.udid.clone());
                }
                s.sync_screen(cx);
            });
        })
        .detach();
    }

    /// The bridge follows the device on screen.
    fn sync_screen(&mut self, cx: &mut Context<Self>) {
        cx.notify();
        let Some(bridge) = self.bridge() else { return };
        bridge.select(self.sim.device.clone());
        let on = self.side == Some(Side::Phone) && self.sim.current().is_some_and(|d| d.state == "Booted");
        let Some(udid) = self.sim.device.clone().filter(|_| on) else { return self.leave_screen() };
        if self.sim.streaming.as_ref() == Some(&udid) {
            return;
        }
        self.leave_screen();
        self.sim.streaming = Some(udid.clone());
        self.sim.trouble = None;
        let round = self.sim.round;
        cx.spawn(async move |this, cx| {
            let (b, id) = (bridge.clone(), udid.clone());
            if let Err(e) = rt::spawn(async move { b.attach_ui(id).await }).await.unwrap_or_else(|e| Err(e.to_string())) {
                let _ = this.update(cx, |s, cx| {
                    if s.sim.round == round {
                        (s.sim.streaming, s.sim.trouble) = (None, Some(e.into()));
                        cx.notify();
                    }
                });
                return;
            }
            let id = udid.clone();
            let mut known = Some(rt::spawn(async move {
                let look = simulator::appearance(&id, None).await.ok();
                let keys = simulator::keyboard_settings(&id).await;
                (look, layout_from(keys.0.as_deref(), keys.1.as_deref()))
            }));
            loop {
                let b = bridge.clone();
                let next = rt::spawn(async move {
                    let bytes = b.next_frame().await;
                    if bytes.is_empty() { None } else { rt::spawn_blocking(move || decode(&bytes)).await.ok().flatten() }
                });
                let Ok(next) = next.await else { return };
                let going = this.update(cx, |s, cx| {
                    if s.sim.round != round {
                        return false;
                    }
                    if let Some(frame) = next {
                        if let Some(old) = s.sim.frame.replace(frame) {
                            cx.drop_image(old, None);
                        }
                        cx.notify();
                    }
                    true
                });
                if !going.unwrap_or(false) {
                    return;
                }
                if known.as_ref().is_some_and(|k| k.is_finished()) {
                    let Some(done) = known.take() else { continue };
                    if let Ok((look, layout)) = done.await {
                        let _ = this.update(cx, |s, cx| {
                            s.sim.dark = Some(look.is_some_and(|l| l.trim() == "dark"));
                            s.sim.layout = layout.unwrap_or(Layout::Qwerty);
                            cx.notify();
                        });
                    }
                }
            }
        })
        .detach();
    }

    pub fn leave_screen(&mut self) {
        self.sim.round += 1;
        self.sim.touching = false;
        self.sim.held = None;
        if self.sim.streaming.take().is_some() {
            if let Some(b) = self.bridge() {
                b.detach_ui();
            }
        }
    }

    pub fn pause_screen(&mut self, hidden: bool, _: &mut Context<Self>) {
        if self.sim.streaming.is_some() && self.sim.paused != hidden {
            self.sim.paused = hidden;
            self.sim_send(if hidden { "pause" } else { "resume" }.into());
        }
    }

    pub fn on_screen_event(&mut self, udid: String, state: String, message: Option<String>, cx: &mut Context<Self>) {
        match state.as_str() {
            // Claude acts on this device: the pane shows the same one.
            "agent" => {
                if self.sim.device.as_ref() != Some(&udid) {
                    self.sim.dark = None;
                    self.sim.device = Some(udid);
                }
                let mine = matches!(&self.page, Page::Convo(sid) if self.convos.get(sid).is_some_and(|c| c.started.is_some()) && !self.hands_off.contains(sid));
                if self.side == Some(Side::Phone) {
                    self.refresh_devices(cx);
                } else if mine && self.settings.is_none() {
                    if let Some(w) = cx.active_window() {
                        let me = cx.entity();
                        cx.defer(move |cx| drop(w.update(cx, |_, w, cx| me.update(cx, |s, cx| s.open_side(Side::Phone, w, cx)))));
                    }
                }
            }
            "error" | "ended" if self.sim.streaming.as_ref() == Some(&udid) => {
                self.sim.round += 1;
                self.sim.streaming = None;
                self.sim.frame = None;
                if state == "error" {
                    self.sim.trouble = Some(message.unwrap_or_else(|| tr("The simulator's screen stopped.", "L'écran du simulateur s'est arrêté.").into()).into());
                    cx.notify();
                } else {
                    self.refresh_devices(cx);
                }
            }
            _ => {}
        }
    }

    fn boot(&mut self, cx: &mut Context<Self>) {
        let Some(udid) = self.sim.device.clone() else { return };
        self.sim.booting = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let done = rt::spawn(async move { simulator::boot(&udid).await }).await.unwrap_or_else(|e| Err(e.to_string()));
            let _ = this.update(cx, |s, cx| {
                s.sim.booting = false;
                if let Err(e) = done {
                    s.say(e, cx);
                }
                s.refresh_devices(cx);
            });
        })
        .detach();
    }

    fn power_off(&mut self, cx: &mut Context<Self>) {
        let (Some(udid), Some(b)) = (self.sim.device.clone(), self.bridge()) else { return };
        self.leave_screen();
        self.sim.frame = None;
        if let Some(d) = self.sim.devices.iter_mut().find(|d| d.udid == udid) {
            d.state = "Shutdown".into();
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            let done = rt::spawn(async move { b.shutdown(&udid).await }).await;
            let _ = this.update(cx, |s, cx| {
                if let Ok(Err(e)) = done {
                    s.say(e, cx);
                }
                s.refresh_devices(cx);
            });
        })
        .detach();
    }

    /// The screen as a picture, joined to the next message.
    fn shoot(&mut self, cx: &mut Context<Self>) {
        let (Some(udid), Some(b)) = (self.sim.device.clone(), self.bridge()) else { return };
        cx.spawn(async move |this, cx| {
            let shot = rt::spawn(async move { b.screenshot(&udid).await }).await.unwrap_or_else(|e| Err(e.to_string()));
            let _ = this.update(cx, |s, cx| match shot {
                Ok(path) => {
                    s.attach(vec![path], cx);
                    s.sim.shot = true;
                    cx.notify();
                }
                Err(e) => s.say(e, cx),
            });
            cx.background_executor().timer(Duration::from_millis(1400)).await;
            let _ = this.update(cx, |s, cx| {
                s.sim.shot = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn switch_look(&mut self, cx: &mut Context<Self>) {
        let (Some(udid), Some(dark)) = (self.sim.device.clone(), self.sim.dark) else { return };
        self.sim.dark = Some(!dark);
        cx.notify();
        rt::spawn(async move { drop(simulator::appearance(&udid, Some(if dark { "light" } else { "dark" })).await) });
    }

    /// The keyboard goes to the device while its screen has the focus.
    pub fn sim_key(&mut self, k: &Keystroke, _: &mut Context<Self>) -> bool {
        if self.sim.streaming.is_none() || self.side != Some(Side::Phone) {
            return false;
        }
        let named = match k.key.as_str() {
            "enter" => 40,
            "escape" => 41,
            "backspace" => 42,
            "tab" => 43,
            "space" => 44,
            "delete" => 76,
            "right" => 79,
            "left" => 80,
            "down" => 81,
            "up" => 82,
            _ => 0,
        };
        let keys = if named > 0 { vec![(named, k.modifiers.shift)] } else { strokes(k.key_char.as_deref().unwrap_or(&k.key), self.sim.layout).unwrap_or_default() };
        for (code, shift) in &keys {
            if *shift {
                self.sim_send(format!("key down {SHIFT}"));
            }
            self.sim_send(format!("key down {code}"));
            self.sim_send(format!("key up {code}"));
            if *shift {
                self.sim_send(format!("key up {SHIFT}"));
            }
        }
        !keys.is_empty()
    }

    fn touch(&mut self, at: Point<Pixels>, phase: u8) {
        let (x, y, edge) = locate(at, self.sim.place.get());
        if phase == 0 {
            self.sim.touching = true;
            if edge > 0 {
                self.sim.held = Some((x, y, edge));
            } else {
                self.sim_send(format!("touch down {x:.4} {y:.4} 0"));
            }
            return;
        }
        if !self.sim.touching {
            return;
        }
        if let Some((x, y, edge)) = self.sim.held.take() {
            self.sim_send(format!("touch down {x:.4} {y:.4} {}", if phase == 1 { edge } else { 0 }));
        }
        self.sim_send(format!("touch {} {x:.4} {y:.4}", if phase == 1 { "move" } else { "up" }));
        self.sim.touching = phase == 1;
    }

    fn device_items(&self) -> Vec<Item> {
        self.sim
            .devices
            .iter()
            .map(|d| {
                let udid = d.udid.clone();
                item(self.sim.label(d), if d.state == "Booted" { tr("on", "allumé") } else { "" }, move |s, _, cx| {
                    if s.sim.device.as_ref() != Some(&udid) {
                        s.leave_screen();
                        s.sim.frame = None;
                        s.sim.dark = None;
                        s.sim.device = Some(udid.clone());
                        s.prefs.device = Some(udid.clone());
                        s.save_prefs();
                    }
                    s.sync_screen(cx);
                })
                .on(Some(&d.udid) == self.sim.device.as_ref())
            })
            .collect()
    }

    // ---------- drawing ----------

    pub fn phone_view(&self, k: &Ink, cx: &mut Cx) -> AnyElement {
        let s = &self.sim;
        let device = s.current();
        let on = device.is_some_and(|d| d.state == "Booted");
        let live = on && s.frame.is_some() && s.trouble.is_none();
        let bar = head()
            .pl(px(8.))
            .when_some(device, |d, dev| {
                d.child(
                    div()
                        .id("devices")
                        .test_support()
                        .relative()
                        .child(self.spot("devices"))
                        .h(px(28.))
                        .px(px(8.))
                        .rounded(px(8.))
                        .min_w_0()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .cursor_pointer()
                        .hover({
                            let hover = k.fill_strong;
                            move |s| s.bg(hover)
                        })
                        .font_weight(FontWeight::MEDIUM)
                        .child(div().min_w_0().child(fading(s.label(dev))))
                        .child(icon("chevron-down", 12., k.faint))
                        .on_click(cx.listener(|s, _, _, cx| s.open_menu("devices", s.device_items(), cx))),
                )
            })
            .child(div().flex_1())
            .when(live, |d| {
                d.child(hint(tool("sim-home", "home", k), tr("Home screen", "Écran d'accueil"), "").on_click(cx.listener(|s, _, _, _| s.sim_send("home".into()))))
                    .child(hint(tool("sim-shot", if s.shot { "check" } else { "camera" }, k), tr("Add a picture to the message", "Joindre une capture au message"), "").on_click(cx.listener(|s, _, _, cx| s.shoot(cx))))
                    .when_some(s.dark, |d, dark| d.child(hint(tool("sim-look", if dark { "sun" } else { "moon" }, k), if dark { tr("Light mode", "Mode clair") } else { tr("Dark mode", "Mode sombre") }, "").on_click(cx.listener(|s, _, _, cx| s.switch_look(cx)))))
                    .child(hint(tool("sim-off", "power", k), tr("Turn off", "Éteindre"), "").on_click(cx.listener(|s, _, _, cx| s.power_off(cx))))
            })
            .child(tool("close-sim", "x", k).on_click(cx.listener(|s, _, _, cx| s.close_side(cx))));
        let body = match (&s.frame, device) {
            (Some(frame), Some(_)) if live => {
                let size = frame.size(0);
                let (w, h) = (size.width.0 as f32, size.height.0 as f32);
                let round = if h / w > 1.7 { 0.13 } else { 0.025 };
                let (place, frame, line) = (s.place.clone(), frame.clone(), k.line);
                // The screen as large as the pane allows, painted by hand: its corners follow its size.
                let screen = canvas(
                    move |b, _, _| {
                        let scale = (f32::from(b.size.width) / w).min(f32::from(b.size.height) / h);
                        let fit = gpui_kit::size(px(w * scale), px(h * scale));
                        let at = Bounds { origin: point(b.left() + (b.size.width - fit.width) / 2., b.top() + (b.size.height - fit.height) / 2.), size: fit };
                        place.set(at);
                        at
                    },
                    move |_, at, window, _| {
                        let corner = Corners::all(at.size.width * round);
                        let _ = window.paint_image(at, at, corner, frame, 0, false);
                        window.paint_quad(quad(at, corner, transparent_black(), px(1.), line, BorderStyle::Solid));
                    },
                )
                .size_full();
                div()
                    .id("sim-screen")
                    .test_support()
                    .track_focus(&s.focus)
                    .flex_1()
                    .min_h_0()
                    .p(px(18.))
                    .child(screen)
                    .on_mouse_down(MouseButton::Left, cx.listener(|s, ev: &MouseDownEvent, w, cx| {
                        s.sim.focus.focus(w, cx);
                        if s.sim.place.get().contains(&ev.position) {
                            s.touch(ev.position, 0);
                        }
                    }))
                    .on_mouse_move(cx.listener(|s, ev: &MouseMoveEvent, _, _| s.touch(ev.position, 1)))
                    .on_mouse_up(MouseButton::Left, cx.listener(|s, ev: &MouseUpEvent, _, _| s.touch(ev.position, 2)))
                    .on_mouse_up_out(MouseButton::Left, cx.listener(|s, ev: &MouseUpEvent, _, _| s.touch(ev.position, 2)))
                    .into_any_element()
            }
            _ => {
                let text: SharedString = match (&s.trouble, device) {
                    (Some(t), _) => t.clone(),
                    (_, None) => tr("No simulator yet. Create a device in Xcode.", "Aucun simulateur. Crée un appareil dans Xcode.").into(),
                    (_, Some(_)) if on => tr("Connecting to its screen…", "Connexion à son écran…").into(),
                    (_, Some(d)) => d.runtime.clone().into(),
                };
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(14.))
                    .pb(px(50.))
                    .child(icon("smartphone", 34., k.faint))
                    .child(div().max_w(px(320.)).text_center().text_color(k.dim).child(text))
                    .when(device.is_some() && !on, |d| {
                        let wait = s.booting;
                        d.child(button("sim-boot", if wait { Weight::Plain } else { Weight::Main }, k).child(if wait { tr("Starting…", "Démarrage…") } else { tr("Turn on", "Allumer") }).on_click(cx.listener(move |s, _, _, cx| if !wait { s.boot(cx) })))
                    })
                    .when(s.trouble.is_some() && on, |d| d.child(button("sim-again", Weight::Plain, k).child(tr("Try again", "Réessayer")).on_click(cx.listener(|s, _, _, cx| s.refresh_devices(cx)))))
                    .into_any_element()
            }
        };
        div().id("phone-pane").test_support().flex().flex_col().size_full().child(bar).child(body).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::locate;
    use gpui_kit::{Bounds, point, px, size};

    #[test]
    fn a_touch_knows_its_place_and_its_edge() {
        let screen = Bounds { origin: point(px(100.), px(50.)), size: size(px(200.), px(400.)) };
        assert_eq!(locate(point(px(200.), px(250.)), screen), (0.5, 0.5, 0));
        assert_eq!(locate(point(px(200.), px(445.)), screen).2, 3);
        assert_eq!(locate(point(px(104.), px(250.)), screen).2, 2);
        assert_eq!(locate(point(px(20.), px(250.)), screen).0, 0.);
    }
}
