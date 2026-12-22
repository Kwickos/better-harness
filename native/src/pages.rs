//! The pages Claude published from this conversation, shown from their file on this computer.

use crate::app::*;
use crate::engine::artifacts;
use crate::engine::events::ArtifactRef;
use crate::engine::i18n::tr;
use crate::engine::rt;
use crate::ink::Ink;
use crate::side::{Side, head};
use crate::view::{Cx, Weight, button, fading, hint, icon, tool};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

#[derive(Default)]
pub struct Gallery {
    /// Address of the page on screen.
    open: String,
    /// Its file is still there, and drawn.
    pub shown: bool,
    deleting: bool,
}

pub fn title(p: &ArtifactRef) -> String {
    p.title.clone().filter(|t| !t.is_empty()).or_else(|| p.path.as_ref().and_then(|p| p.rsplit('/').next()).map(str::to_string)).unwrap_or_else(|| tr("Page", "Page").into())
}

impl Shell {
    fn published(&self) -> &[ArtifactRef] {
        let c = if let Page::Convo(sid) = &self.page { self.convos.get(sid) } else { None };
        c.map_or(&[], |c| &c.artifacts)
    }

    pub fn first_page(&mut self, cx: &mut Context<Self>) {
        let last = self.published().last().map(|p| p.url.clone());
        let known = self.published().iter().any(|p| p.url == self.gallery.open);
        if let (Some(url), false, Some(w)) = (last, known, cx.active_window()) {
            let me = cx.entity();
            cx.defer(move |cx| drop(w.update(cx, |_, w, cx| me.update(cx, |s, cx| s.show_page(&url, w, cx)))));
        }
    }

    pub fn show_page(&mut self, url: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.gallery.open = url.to_string();
        self.open_side(Side::Pages, window, cx);
        let file = self.published().iter().find(|p| p.url == url).and_then(|p| artifacts::local_page(p.path.as_deref()?));
        self.gallery.shown = file.is_some();
        if let Some(file) = file {
            // Published again since: read from the disk each time.
            self.local_url.clear();
            self.show_local(file, window, cx);
        }
        cx.notify();
    }

    fn page_items(&self) -> Vec<Item> {
        self.published().iter().map(|p| { let url = p.url.clone(); item(title(p), "", move |s, w, cx| s.show_page(&url, w, cx)).on(p.url == self.gallery.open) }).collect()
    }

    fn delete_page(&mut self, url: String, cx: &mut Context<Self>) {
        let Some(hub) = self.hub.clone() else { return };
        self.gallery.deleting = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let gone = url.clone();
            let done = rt::spawn(async move { artifacts::delete(&hub, &gone).await }).await;
            let _ = this.update(cx, |s, cx| {
                s.gallery.deleting = false;
                match done {
                    Ok(Ok(_)) => {
                        for c in s.convos.values_mut() {
                            c.artifacts.retain(|a| a.url != url);
                        }
                        s.gallery = Gallery::default();
                        if s.published().is_empty() { s.close_side(cx) } else { s.first_page(cx) }
                    }
                    Ok(Err(e)) => s.say(e, cx),
                    Err(e) => s.say(e.to_string(), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn pages_view(&self, k: &Ink, cx: &mut Cx) -> AnyElement {
        let Some(p) = self.published().iter().find(|p| p.url == self.gallery.open).or(self.published().last()).cloned() else { return div().into_any_element() };
        let many = self.published().len() > 1;
        let (out, out2, gone) = (p.url.clone(), p.url.clone(), p.url.clone());
        div()
            .id("pages-pane")
            .test_support()
            .flex()
            .flex_col()
            .size_full()
            .child(
                head()
                    .child(div().id("page-pick").test_support().relative().child(self.spot("page-pick")).min_w_0().flex().items_center().gap(px(6.)).font_weight(FontWeight::MEDIUM).child(div().min_w_0().child(fading(title(&p)))).when(many, |d| d.cursor_pointer().child(icon("chevron-down", 12., k.faint)).on_click(cx.listener(|s, _, _, cx| s.open_menu("page-pick", s.page_items(), cx)))))
                    .child(div().flex_1())
                    .child(hint(tool("page-out", "external-link", k), tr("Open on claude.ai", "Ouvrir sur claude.ai"), "").on_click(move |_, _, cx| cx.open_url(&out)))
                    .child(hint(tool("page-delete", "trash", k).when(self.gallery.deleting, |d| d.opacity(0.4)).child(self.spot("page-delete")), tr("Delete from claude.ai", "Supprimer de claude.ai"), "").on_click(cx.listener(move |s, _, _, cx| {
                        let url = gone.clone();
                        s.open_menu("page-delete", vec![note(tr("Its link stops working for everyone", "Son lien ne marchera plus pour personne"), "").icon("circle-alert"), item(tr("Delete this page", "Supprimer cette page"), "", move |s, _, cx| s.delete_page(url.clone(), cx)).icon("trash").section(" ")], cx);
                    })))
                    .child(tool("close-pages", "x", k).on_click(cx.listener(|s, _, _, cx| s.close_side(cx)))),
            )
            .child(if self.gallery.shown {
                self.local_view(k)
            } else {
                div()
                    .flex_1()
                    .child(crate::settings::blank("gallery", tr("Its file is no longer on this computer.", "Son fichier n'est plus sur cet ordinateur."), k))
                    .child(div().mt(px(-30.)).flex().justify_center().child(button("page-see", Weight::Plain, k).child(tr("Open on claude.ai", "Ouvrir sur claude.ai")).on_click(move |_, _, cx| cx.open_url(&out2))))
                    .into_any_element()
            })
            .into_any_element()
    }
}
