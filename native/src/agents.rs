//! What each agent of the conversation is at.

use crate::app::*;
use crate::convo::{Agent, Convo, Step, lasted, wording};
use crate::engine::i18n::tr;
use crate::ink::Ink;
use crate::side::{Side, head};
use crate::view::{Cx, fading, icon, spark, tool};
use gpui_kit::*;
use std::time::Instant;

/// Agents named under the conversation; the pane has them all.
const NAMED: usize = 4;

fn said(s: &Step) -> String {
    let (verb, what) = wording(s);
    let what: String = what.lines().next().unwrap_or("").chars().take(38).collect();
    format!("{verb} {what}").trim().to_string()
}

/// What an agent at work is doing.
fn doing(a: &Agent) -> String {
    a.step().map(said).unwrap_or_else(|| tr("Getting started", "Se met en route").into())
}

fn since(t: Instant) -> String {
    lasted(t.elapsed().as_millis() as u64)
}

/// Under the conversation as long as some are at work, the turn over or not. A click opens the pane.
pub fn crew(c: &Convo, beat: usize, k: &Ink, cx: &mut Cx) -> Option<impl IntoElement + use<>> {
    let all: Vec<_> = c.crew().collect();
    let title = match all.len() {
        0 => return None,
        1 => tr("1 agent at work", "1 agent au travail").to_string(),
        n => format!("{n} {}", tr("agents at work", "agents au travail")),
    };
    let more = all.len().saturating_sub(NAMED);
    let (hover, row) = (k.fill_strong, || div().h(px(24.)).pl(px(23.)).flex().items_center().gap(px(10.)));
    Some(
        div()
            .id("crew")
            .test_support()
            .px(px(14.))
            .py(px(9.))
            .rounded(px(14.))
            .bg(k.fill)
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .active(|s| s.opacity(0.7))
            .child(div().h(px(24.)).flex().items_center().gap(px(10.)).child(spark(beat, k.ink)).child(div().flex_1().font_weight(FontWeight::MEDIUM).child(title)).child(icon("chevron-right", 14., k.faint)))
            .children(all.iter().take(NAMED).map(|a| {
                row()
                    .child(div().flex_none().max_w(relative(0.5)).text_color(k.soft).child(fading(a.mission.clone())))
                    .child(div().flex_1().min_w_0().text_color(k.faint).child(fading(doing(a))))
                    .child(div().flex_none().text_size(px(12.)).text_color(k.faint).child(since(a.started)))
            }))
            .children((more > 0).then(|| row().text_color(k.faint).child(format!("{} {more} {}", tr("and", "et"), if more > 1 { tr("more", "autres") } else { tr("more", "autre") }))))
            .on_click(cx.listener(|s, _, w, cx| s.open_side(Side::Agents, w, cx))),
    )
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
        let time = |t: Option<Instant>| t.map(since).unwrap_or_default();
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
                        None => doing(a),
                    };
                    let steps = match a.steps.len() {
                        0 => String::new(),
                        1 => format!("1 {}", tr("step", "étape")),
                        n => format!("{n} {}", tr("steps", "étapes")),
                    };
                    let side = if a.done.is_none() { time(Some(a.started)) } else { steps };
                    let mark = if a.done == Some(false) { icon("x", 14., k.removed).into_any_element() } else { busy(a.done.is_none()) };
                    row(i + 1, a.mission.clone(), about, mark, side)
                })),
            )
            .into_any_element()
    }
}
