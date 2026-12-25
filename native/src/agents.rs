//! What each agent of the conversation is at.

use crate::app::*;
use crate::convo::{Step, lasted, wording};
use crate::engine::i18n::tr;
use crate::ink::Ink;
use crate::side::head;
use crate::view::{Cx, fading, icon, spark, tool};
use gpui_kit::*;
use std::time::Instant;

fn said(s: &Step) -> String {
    let (verb, what) = wording(s);
    let what: String = what.lines().next().unwrap_or("").chars().take(38).collect();
    format!("{verb} {what}").trim().to_string()
}

impl Shell {
    pub fn agents_view(&self, k: &Ink, cx: &mut Cx) -> AnyElement {
        let Page::Convo(sid) = &self.page else { return div().into_any_element() };
        let Some(c) = self.convos.get(sid) else { return div().into_any_element() };
        let now = c.running().map(said);
        let main = match () {
            _ if c.started.is_none() => tr("Resting", "Se repose").to_string(),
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
