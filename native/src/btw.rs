//! A question on the side, `/btw`: Claude answers from what it already knows, without stopping its work.
//! The conversation keeps nothing of it, unless the user sends it there.

use crate::app::*;
use crate::engine::{i18n::tr, rt};
use crate::files::linked;
use crate::ink::Ink;
use crate::motion::enter;
use crate::view::{Cx, Weight, button, icon, lift, spark, tool};
use gpui_kit::component::input::Textarea;
use gpui_kit::component::text::TextView;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::{Value, json};
use std::time::Duration;

pub const COMMAND: &str = "btw";
/// Earlier questions sent along with a new one, as many as the CLI keeps in the terminal.
const REMEMBERED: usize = 20;

pub struct Ask {
    pub question: SharedString,
    /// None while Claude thinks; an error says why there is no answer.
    pub answer: Option<Result<SharedString, SharedString>>,
}

/// The questions asked beside one conversation.
#[derive(Default)]
pub struct Btw {
    pub open: bool,
    pub asks: Vec<Ask>,
    pub scroll: ScrollHandle,
}

impl Btw {
    pub fn waiting(&self) -> bool {
        self.asks.last().is_some_and(|a| a.answer.is_none())
    }

    /// What was asked and answered, for Claude to follow.
    fn history(&self) -> Value {
        let known: Vec<_> = self.asks.iter().filter_map(|a| Some((&a.question, a.answer.as_ref()?.as_ref().ok()?))).collect();
        known.iter().skip(known.len().saturating_sub(REMEMBERED)).map(|(q, a)| json!({ "question": q.as_ref(), "response": a.as_ref() })).collect()
    }
}

/// The question typed after `/btw`, empty when there is only the command.
pub fn typed(text: &str) -> Option<&str> {
    let rest = text.strip_prefix('/')?.strip_prefix(COMMAND)?;
    (rest.is_empty() || rest.starts_with(char::is_whitespace)).then(|| rest.trim())
}

impl Shell {
    fn btw_open(&self) -> bool {
        matches!(&self.page, Page::Convo(sid) if self.btw.get(sid).is_some_and(|b| b.open))
    }

    /// The panel has the keyboard: ⌘↵ and ⌘⌫ are about its text, never about a request that waits.
    /// Even when its field is empty: the same key pressed twice must not answer the request.
    pub fn in_btw(&self, window: &Window, cx: &App) -> bool {
        self.settings.is_none() && self.btw_open() && self.btw_input.read(cx).focus_handle(cx).is_focused(window)
    }

    pub fn toggle_btw(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.close_btw(window, cx) {
            self.open_btw(window, cx);
        }
    }

    fn open_btw(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Page::Convo(sid) = self.page.clone() else { return };
        // They share the same corner.
        self.find = None;
        self.assist = None;
        self.btw.entry(sid).or_default().open = true;
        self.btw_input.update(cx, |i, cx| i.focus(window, cx));
        cx.notify();
    }

    /// False when it wasn't open. The questions stay, for the next time.
    pub fn close_btw(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.btw_open() {
            return false;
        }
        if let Page::Convo(sid) = &self.page {
            if let Some(b) = self.btw.get_mut(sid) {
                b.open = false;
            }
        }
        self.input.update(cx, |i, cx| i.focus(window, cx));
        cx.notify();
        true
    }

    /// `/btw` in the message field: with a question it is asked, alone it only opens the panel.
    pub fn btw_from_field(&mut self, question: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Page::Convo(sid) = self.page.clone() else {
            return self.say(tr("A side question needs a conversation to ask about.", "Une question en aparté porte sur une conversation : ouvres-en une."), cx);
        };
        if !question.is_empty() && self.btw.get(&sid).is_some_and(Btw::waiting) {
            // Nothing typed is lost: it stays in the field until the previous one is answered.
            return self.open_btw(window, cx);
        }
        self.input.update(cx, |i, cx| i.set_value("", window, cx));
        self.open_btw(window, cx);
        self.ask_btw(sid, question.to_string(), cx);
    }

    pub fn submit_btw(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Page::Convo(sid) = self.page.clone() else { return };
        let question = self.btw_input.read(cx).value().trim().to_string();
        if question.is_empty() || self.btw.get(&sid).is_some_and(Btw::waiting) {
            return;
        }
        self.btw_input.update(cx, |i, cx| i.set_value("", window, cx));
        self.ask_btw(sid, question, cx);
    }

    fn ask_btw(&mut self, sid: String, question: String, cx: &mut Context<Self>) {
        if question.is_empty() {
            return;
        }
        let b = self.btw.entry(sid.clone()).or_default();
        let history = b.history();
        b.asks.push(Ask { question: question.clone().into(), answer: None });
        b.scroll.scroll_to_bottom();
        cx.notify();
        let hub = self.hub.clone();
        cx.spawn(async move |this, cx| {
            let answer = match hub {
                Some(hub) => {
                    let key = sid.clone();
                    rt::spawn(async move { hub.ask_aside(&key, &question, history).await }).await.unwrap_or_else(|e| Err(e.to_string()))
                }
                None => {
                    cx.background_executor().timer(Duration::from_millis(900)).await;
                    Ok(crate::demo::ASIDE.to_string())
                }
            };
            let _ = this.update(cx, |this, cx| {
                // The conversation may be gone meanwhile.
                let Some(b) = this.btw.get_mut(&sid) else { return };
                let last = b.asks.len().saturating_sub(1);
                if let Some(ask) = b.asks.last_mut() {
                    ask.answer = Some(answer.map(Into::into).map_err(Into::into));
                }
                // A long answer is read from its question.
                b.scroll.scroll_to_top_of_item(last);
                cx.notify();
            });
        })
        .detach();
    }

    /// The answer matters after all: the conversation gets it, as a message.
    fn keep_btw(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Page::Convo(sid) = self.page.clone() else { return };
        let Some(Ask { question, answer: Some(Ok(answer)) }) = self.btw.get(&sid).and_then(|b| b.asks.get(at)) else { return };
        let text = tr(format!("I asked you on the side: {question}\n\nYou answered: {answer}"), format!("Je t'ai demandé en aparté : {question}\n\nTu as répondu : {answer}"));
        self.close_btw(window, cx);
        self.send(sid, text, cx);
    }

    pub fn btw_view(&self, sid: &str, k: &Ink, cx: &mut Cx) -> Option<AnyElement> {
        let b = self.btw.get(sid).filter(|b| b.open)?;
        let ready = !b.waiting() && !self.btw_input.read(cx).value().trim().is_empty();
        let head = div()
            .flex_none()
            .h(px(40.))
            .pl(px(14.))
            .pr(px(6.))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(icon("message-circle-question-mark", 14., k.faint))
            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(tr("Side question", "Question en aparté")))
            .child(tool("btw-close", "x", k).on_click(cx.listener(|s, _, w, cx| {
                s.close_btw(w, cx);
            })));
        let asks = b.asks.iter().enumerate().map(|(i, ask)| {
            let id = |what: &str| SharedString::from(format!("btw-{sid}-{i}-{what}"));
            div()
                .flex_none()
                .pb(px(14.))
                .child(div().pb(px(6.)).text_color(k.dim).font_weight(FontWeight::MEDIUM).child(ask.question.clone()))
                .child(match &ask.answer {
                    None => div().flex().items_center().gap(px(8.)).text_color(k.faint).child(spark(self.beat, k.dim)).child(tr("Thinking", "Réfléchit")).into_any_element(),
                    Some(Err(why)) => div().flex().gap(px(8.)).text_color(k.dim).child(icon("circle-alert", 14., k.removed).mt(px(2.))).child(div().min_w_0().child(why.clone())).into_any_element(),
                    Some(Ok(text)) => div()
                        .child(div().line_height(relative(1.55)).text_color(k.soft).child(linked(TextView::markdown(id("answer"), text.clone()), cx.weak_entity()).selectable(true)))
                        .child(div().flex().pt(px(6.)).ml(px(-10.)).child(button(id("keep"), Weight::Ghost, k).h(px(26.)).px(px(10.)).text_size(px(12.)).child(icon("corner-down-right", 13., k.faint)).child(tr("Send to chat", "Envoyer dans la conversation")).on_click(cx.listener(move |s, _, w, cx| s.keep_btw(i, w, cx)))))
                        .into_any_element(),
                })
        });
        let field = div()
            .flex_none()
            .m(px(8.))
            .mt_0()
            .pr(px(5.))
            .flex()
            .items_end()
            .rounded(px(11.))
            .bg(k.fill)
            .child(div().id("btw-field").test_support().flex_1().min_w_0().child(Textarea::new(&self.btw_input).appearance(false).bordered(false).text_size(px(13.)).line_height(px(20.))))
            .child(
                div()
                    .id("btw-send")
                    .test_support()
                    .flex_none()
                    .size(px(26.))
                    .mb(px(5.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .map(|d| if ready { d.bg(k.ink).cursor_pointer().hover(|s| s.opacity(0.88)).active(|s| s.opacity(0.65)) } else { d.bg(k.fill_strong) })
                    .child(icon("arrow-up", 14., if ready { k.card } else { k.faint }))
                    .on_click(cx.listener(|s, _, w, cx| s.submit_btw(w, cx))),
            );
        let panel = div()
            .occlude()
            .w(px((self.sheet_width - 32.).min(380.)))
            .max_h_full()
            .flex()
            .flex_col()
            .rounded(px(16.))
            .bg(k.card)
            .border_1()
            .border_color(k.line)
            .shadow(lift(k))
            .child(head)
            .child(if b.asks.is_empty() {
                div().px(px(14.)).pb(px(12.)).text_color(k.faint).child(tr("Claude answers from what it already knows, and keeps working. Nothing is added to the conversation.", "Claude répond avec ce qu'il sait déjà, sans s'arrêter de travailler. Rien ne s'ajoute à la conversation.")).into_any_element()
            } else {
                div().id("btw-asks").test_support().flex_1().min_h_0().overflow_y_scroll().track_scroll(&b.scroll).flex().flex_col().px(px(14.)).children(asks).into_any_element()
            })
            .child(field);
        let place = div().absolute().top(px(8.)).bottom(px(12.)).right(px(16.)).max_h(px(460.)).flex().flex_col().child(enter(panel, "btw-in", -6.));
        // Drawn last: a tall panel reaches the character, which stays behind it.
        Some(deferred(place).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::{Ask, Btw, REMEMBERED, typed};
    use serde_json::json;

    #[test]
    fn only_the_whole_command_counts() {
        assert_eq!(typed("/btw which file was that?"), Some("which file was that?"));
        assert_eq!(typed("/btw\nwhich one?"), Some("which one?"));
        assert_eq!(typed("/btw"), Some(""));
        assert_eq!(typed("/btwice"), None);
        assert_eq!(typed("see /btw"), None);
        assert_eq!(typed("btw, which one?"), None);
    }

    #[test]
    fn history_holds_only_what_was_answered() {
        let ask = |q: &str, answer| Ask { question: q.to_string().into(), answer };
        let mut b = Btw { asks: vec![ask("a", Some(Ok("1".into()))), ask("b", Some(Err("no".into()))), ask("c", None)], ..Default::default() };
        assert!(b.waiting());
        assert_eq!(b.history(), json!([{ "question": "a", "response": "1" }]));
        b.asks = (0..25).map(|i| ask(&i.to_string(), Some(Ok("ok".into())))).collect();
        assert!(!b.waiting());
        let sent = b.history();
        assert_eq!((sent.as_array().unwrap().len(), sent[0]["question"].as_str()), (REMEMBERED, Some("5")));
    }
}
