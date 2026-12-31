//! What each agent of the conversation is at, and what one of them does, step by step.

use crate::app::*;
use crate::convo::{Agent, Convo, Step, lasted, wording};
use crate::engine::i18n::tr;
use crate::ink::Ink;
use crate::side::{Side, head};
use crate::view::{Cx, fading, hint, icon, spark, tool};
use gpui_kit::prelude::FluentBuilder;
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

fn since(t: Option<Instant>) -> String {
    t.map(|t| lasted(t.elapsed().as_millis() as u64)).unwrap_or_default()
}

/// Under the conversation as long as some are at work, the turn over or not. A click on one opens
/// it, the rest opens the pane.
pub fn crew(c: &Convo, beat: usize, k: &Ink, cx: &mut Cx) -> Option<impl IntoElement + use<>> {
    let all: Vec<_> = c.crew().collect();
    let title = match all.len() {
        0 => return None,
        1 => tr("1 agent at work", "1 agent au travail").to_string(),
        n => format!("{n} {}", tr("agents at work", "agents au travail")),
    };
    let more = all.len().saturating_sub(NAMED);
    let hover = k.fill_strong;
    let line = |id: SharedString| div().id(id).test_support().h(px(26.)).px(px(8.)).flex().items_center().gap(px(10.)).rounded(px(8.)).cursor_pointer().hover(move |s| s.bg(hover)).active(|s| s.opacity(0.7));
    let row = |id: SharedString| line(id).pl(px(31.));
    Some(
        div()
            .id("crew")
            .test_support()
            .p(px(6.))
            .rounded(px(14.))
            .bg(k.fill)
            .child(line("crew-all".into()).child(spark(beat, k.ink)).child(div().flex_1().font_weight(FontWeight::MEDIUM).child(title)).child(icon("chevron-right", 14., k.faint)).on_click(cx.listener(|s, _, w, cx| s.open_agent(None, w, cx))))
            .children(all.iter().take(NAMED).map(|a| {
                let id = a.id.clone();
                row(format!("crew-{id}").into())
                    .child(div().flex_none().max_w(relative(0.5)).text_color(k.soft).child(fading(a.mission.clone())))
                    .child(div().flex_1().min_w_0().text_color(k.faint).child(fading(doing(a))))
                    .child(div().flex_none().text_size(px(12.)).text_color(k.faint).child(since(a.talk.started)))
                    .on_click(cx.listener(move |s, _, w, cx| s.open_agent(Some(id.clone()), w, cx)))
            }))
            .children((more > 0).then(|| row("crew-more".into()).text_color(k.faint).child(format!("{} {more} {}", tr("and", "et"), if more > 1 { tr("more", "autres") } else { tr("more", "autre") })).on_click(cx.listener(|s, _, w, cx| s.open_agent(None, w, cx))))),
    )
}

impl Shell {
    /// The pane on this agent, or on all of them.
    pub fn open_agent(&mut self, id: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let Page::Convo(sid) = &self.page else { return };
        let Some(c) = self.convos.get_mut(sid) else { return };
        c.agent = id;
        self.open_side(Side::Agents, window, cx);
    }

    /// What it was asked, what it does and its report, as they come.
    fn agent_view(&self, sid: &str, a: &Agent, k: &Ink, cx: &mut Cx) -> AnyElement {
        div()
            .id("agent-pane")
            .test_support()
            .flex()
            .flex_col()
            .size_full()
            .child(
                head()
                    .pl(px(8.))
                    .child(hint(tool("all-agents", "arrow-left", k), tr("All the agents", "Tous les agents"), "").on_click(cx.listener(|s, _, w, cx| s.open_agent(None, w, cx))))
                    .child(div().flex_1().min_w_0().pl(px(4.)).font_weight(FontWeight::MEDIUM).child(fading(a.mission.clone())))
                    .when(a.done == Some(false), |d| d.child(div().flex_none().px(px(8.)).flex().items_center().gap(px(6.)).text_size(px(12.)).text_color(k.dim).child(icon("x", 13., k.removed)).child(tr("Could not finish", "N'a pas pu finir"))))
                    .child(tool("close-agents", "x", k).on_click(cx.listener(|s, _, _, cx| s.close_side(cx)))),
            )
            .child(self.sheet(format!("{sid}/{}", a.id).into(), k, cx))
            .into_any_element()
    }

    pub fn agents_view(&self, k: &Ink, cx: &mut Cx) -> AnyElement {
        let Page::Convo(sid) = &self.page else { return div().into_any_element() };
        let Some(c) = self.convos.get(sid) else { return div().into_any_element() };
        if let Some(a) = c.agent.as_ref().and_then(|id| c.agents.iter().find(|a| a.id == *id)) {
            return self.agent_view(sid, a, k, cx);
        }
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
                .rounded(px(10.))
                .child(div().w(px(16.)).flex_none().flex().justify_center().child(side))
                .child(div().flex_1().min_w_0().child(div().font_weight(FontWeight::MEDIUM).child(fading(name))).child(div().text_size(px(12.)).text_color(k.faint).child(fading(about))))
                .child(div().flex_none().text_size(px(12.)).text_color(k.faint).child(time))
        };
        let busy = |on: bool| if on { spark(self.beat, k.ink).into_any_element() } else { icon("check", 14., k.faint).into_any_element() };
        let hover = k.fill;
        div()
            .id("agents-pane")
            .test_support()
            .flex()
            .flex_col()
            .size_full()
            .child(head().child(div().flex_1().font_weight(FontWeight::MEDIUM).child(tr("Agents at work", "Agents au travail"))).child(tool("close-agents", "x", k).on_click(cx.listener(|s, _, _, cx| s.close_side(cx)))))
            .child(
                div().id("agent-list").flex_1().min_h_0().overflow_y_scroll().p(px(8.)).child(row(0, "Claude".into(), main, busy(c.started.is_some()), since(c.started))).children(c.agents.iter().enumerate().rev().map(|(i, a)| {
                    let about = match a.done {
                        Some(true) => tr("Handed in its report", "A rendu son rapport").into(),
                        Some(false) => tr("Could not finish", "N'a pas pu finir").into(),
                        None => doing(a),
                    };
                    let steps = match a.talk.steps().count() {
                        0 => String::new(),
                        1 => format!("1 {}", tr("step", "étape")),
                        n => format!("{n} {}", tr("steps", "étapes")),
                    };
                    let side = if a.done.is_none() { since(a.talk.started) } else { steps };
                    let mark = if a.done == Some(false) { icon("x", 14., k.removed).into_any_element() } else { busy(a.done.is_none()) };
                    let id = a.id.clone();
                    row(i + 1, a.mission.clone(), about, mark, side)
                        .cursor_pointer()
                        .hover(move |s| s.bg(hover))
                        .active(|s| s.opacity(0.7))
                        .on_click(cx.listener(move |s, _, w, cx| s.open_agent(Some(id.clone()), w, cx)))
                })),
            )
            .into_any_element()
    }
}
