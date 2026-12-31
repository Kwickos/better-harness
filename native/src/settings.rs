//! The settings screen: it takes the place of the conversation, one tab per subject.

use crate::app::*;
use crate::engine::i18n::tr;
use crate::engine::cli_updates::CliUpdateState;
use crate::engine::updates::UpdateState;
use crate::engine::{history, mcp, rt, settings::Settings};
use crate::ink::{self, Ink};
use crate::view::{Cx, Weight, button, cap, chip, fading, icon, tool};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState, SliderValue};
use gpui_kit::component::switch::Switch;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

#[derive(Clone, Copy, PartialEq)]
pub enum Tab {
    Look,
    Talks,
    Tools,
    Archives,
    Keys,
}

pub struct Sliders {
    glass: Entity<SliderState>,
    sheet: Entity<SliderState>,
    blur: Entity<SliderState>,
    text: Entity<SliderState>,
}

impl Sliders {
    pub fn new(p: &Prefs, cx: &mut Context<Shell>) -> Self {
        let mut make = |max: f32, min: f32, step: f32, value: f32| cx.new(|_| SliderState::new().min(min).max(max).step(step).default_value(value));
        Self { glass: make(100., 0., 1., p.glass * 100.), sheet: make(100., 0., 1., p.sheet * 100.), blur: make(80., 0., 1., p.blur), text: make(19., 12., 0.5, p.text) }
    }

    pub fn watch(&self, window: &mut Window, cx: &mut Context<Shell>) -> Vec<Subscription> {
        type Put = fn(&mut Prefs, f32);
        let all: [(&Entity<SliderState>, Put); 4] = [(&self.glass, |p, v| p.glass = v / 100.), (&self.sheet, |p, v| p.sheet = v / 100.), (&self.blur, |p, v| p.blur = v), (&self.text, |p, v| p.text = v)];
        all.map(|(slider, put)| {
            cx.subscribe_in(slider, window, move |s: &mut Shell, _, ev: &SliderEvent, window, cx| {
                let (value, end) = match ev {
                    SliderEvent::Change(v) => (v, false),
                    SliderEvent::Release(v) => (v, true),
                };
                let SliderValue::Single(v) = value else { return };
                put(&mut s.prefs, *v);
                if end {
                    s.save_prefs();
                }
                s.show_glass(window, cx);
            })
        })
        .into()
    }

    fn set(&self, p: &Prefs, window: &mut Window, cx: &mut App) {
        for (slider, v) in [(&self.glass, p.glass * 100.), (&self.sheet, p.sheet * 100.), (&self.blur, p.blur)] {
            slider.update(cx, |s, cx| s.set_value(v, window, cx));
        }
    }
}

impl Shell {
    pub fn show_glass(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.set_global(ink::Glass { window: self.prefs.glass, sheet: self.prefs.sheet });
        crate::glass::blur(window, self.prefs.blur);
        cx.notify();
    }

    pub fn toggle_settings(&mut self, cx: &mut Context<Self>) {
        match self.settings {
            Some(_) => self.settings = None,
            None => self.settings_tab(Tab::Look, cx),
        }
        cx.notify();
    }

    pub fn settings_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.settings = Some(tab);
        self.measure(cx);
        match (tab, &self.hub) {
            (Tab::Tools, Some(_)) => {
                let cwd = self.cwd();
                cx.spawn(async move |this, cx| {
                    let list = rt::spawn_blocking(move || mcp::list(&cwd)).await.unwrap_or_default();
                    let _ = this.update(cx, |this, cx| {
                        this.mcp = list;
                        cx.notify();
                    });
                })
                .detach();
            }
            (Tab::Archives, Some(hub)) => {
                let hub = hub.clone();
                self.load_trees(cx);
                cx.spawn(async move |this, cx| {
                    let list = rt::spawn_blocking(move || history::entries(&hub.archived())).await.unwrap_or_default();
                    let _ = this.update(cx, |this, cx| {
                        this.archived = list;
                        cx.notify();
                    });
                })
                .detach();
            }
            _ => {}
        }
        cx.notify();
    }

    /// Changes the engine's settings, and keeps them.
    pub fn set(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Settings)) {
        let Some(hub) = self.hub.clone() else { return };
        let mut s = hub.settings.lock().unwrap().clone();
        change(&mut s);
        if let Err(e) = hub.save_settings(s) {
            self.say(e, cx);
        }
        cx.notify();
    }

    /// The app's own version, and where its next one stands.
    fn about(&self, k: &Ink, cx: &mut Cx) -> Div {
        let version = env!("CARGO_PKG_VERSION");
        let live = self.releases.as_ref().is_some_and(|u| u.enabled());
        let line = match &self.release {
            _ if !live => tr(format!("{version}, test build: no updates"), format!("{version}, version d'essai : pas de mises à jour")),
            UpdateState::Idle | UpdateState::Checking => version.into(),
            UpdateState::UpToDate => format!("{version}, {}", tr("up to date", "à jour")),
            UpdateState::Downloading { version: next } => tr(format!("{version}, downloading {next}"), format!("{version}, téléchargement de la {next}")),
            UpdateState::Ready { version: next } => tr(format!("{version}. {next} installs when you quit"), format!("{version}. La {next} s'installera quand tu quitteras")),
            UpdateState::Error { message } => message.clone(),
        };
        let action = match &self.release {
            UpdateState::Ready { .. } => button("app-restart", Weight::Main, k).child(tr("Restart", "Redémarrer")).on_click(cx.listener(|s, _, _, cx| s.restart_updated(cx))),
            UpdateState::Checking | UpdateState::Downloading { .. } => button("app-check", Weight::Plain, k).child(tr("Checking…", "Vérification…")),
            _ => button("app-check", Weight::Plain, k).child(tr("Check now", "Vérifier")).on_click(cx.listener(|s, _, _, _| {
                if let Some(u) = s.releases.clone() {
                    rt::spawn(async move { u.check().await });
                }
            })),
        };
        let beta = self.engine().update_channel == "beta";
        group("Better Harness", k)
            .child(if live { row(tr("Version", "Version"), line, action, k) } else { row(tr("Version", "Version"), line, div(), k) })
            .child(row(tr("Try betas", "Essayer les bêtas"), tr("New versions earlier, less tested", "Les nouveautés plus tôt, moins testées"), Switch::new("beta").checked(beta).color(k.ink).on_click(cx.listener(|s, on: &bool, _, cx| {
                let on = *on;
                s.set(cx, |c| c.update_channel = if on { "beta" } else { "stable" }.into());
                if let Some(u) = s.releases.clone() {
                    rt::spawn(async move { u.switch_channel().await });
                }
            })), k))
    }

    /// Quits, lets the new version in, and comes back.
    pub fn restart_updated(&mut self, cx: &mut Context<Self>) {
        if let Some(u) = &self.releases {
            u.restart_after();
            cx.quit();
        }
    }

    fn cli_line(&self) -> String {
        match &self.cli {
            CliUpdateState::Idle | CliUpdateState::Checking => tr("Not checked since the app opened", "Pas vérifiée depuis l'ouverture de l'app").into(),
            CliUpdateState::UpToDate { version } => format!("{version}, {}", tr("up to date", "à jour")),
            CliUpdateState::Updated { from, version } => format!("{from} → {version}. {}", tr("New conversations use it", "Les nouvelles conversations l'utilisent")),
            CliUpdateState::Error { message } => message.clone(),
        }
    }

    /// Takes a copy off the disk: what it holds is told first.
    fn ask_remove_tree(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(t) = self.tree_states.get(i) else { return };
        let path = t.worktree.path.clone();
        let about = match (t.dirty, t.commits) {
            (0, 0) => tr("It holds nothing new", "Elle ne contient rien de nouveau").to_string(),
            (0, n) => format!("{n} {}", tr("commits stay on its branch", "commits restent sur sa branche")),
            (n, _) => format!("{n} {}", tr("unsaved files go to the Trash", "fichiers non commités vont à la Corbeille")),
        };
        let items = vec![
            note(about, "").icon("info"),
            item(tr("Remove this copy", "Supprimer cette copie"), "", move |s, _, cx| {
                let (Some(hub), path) = (s.hub.clone(), path.clone()) else { return };
                cx.spawn(async move |this, cx| {
                    let done = rt::spawn(async move { hub.remove_worktree(&path).await }).await;
                    let _ = this.update(cx, |s, cx| {
                        if let Ok(Err(e)) = done {
                            s.say(e, cx);
                        }
                        s.load_trees(cx);
                    });
                })
                .detach();
            })
            .icon("trash")
            .section(" "),
        ];
        self.open_menu(TREES[i.min(TREES.len() - 1)], items, cx);
    }

    pub fn load_trees(&mut self, cx: &mut Context<Self>) {
        let Some(hub) = self.hub.clone() else { return };
        cx.spawn(async move |this, cx| {
            let list = rt::spawn(async move { hub.worktree_states().await }).await.unwrap_or_default();
            let _ = this.update(cx, |s, cx| {
                s.tree_states = list;
                cx.notify();
            });
        })
        .detach();
    }

    fn restore(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(hub) = self.hub.clone() else { return };
        cx.spawn(async move |this, cx| {
            let done = rt::spawn(async move { hub.set_archived(&id, false).await.map(|_| ()) }).await;
            let _ = this.update(cx, |this, cx| {
                if let Ok(Err(e)) = done {
                    this.say(e, cx);
                }
                this.settings_tab(Tab::Archives, cx);
                this.load_history(cx);
            });
        })
        .detach();
    }

    fn engine(&self) -> Settings {
        self.hub.as_ref().map(|h| h.settings.lock().unwrap().clone()).unwrap_or_default()
    }

    // ---------- drawing ----------

    pub fn settings_view(&self, tab: Tab, k: &Ink, cx: &mut Cx) -> impl IntoElement + use<> {
        let tabs = [
            (Tab::Look, "swatch-book", tr("Appearance", "Apparence")),
            (Tab::Talks, "message-square", tr("Conversations", "Conversations")),
            (Tab::Tools, "plug", tr("Connectors", "Connecteurs")),
            (Tab::Archives, "archive", tr("Archives", "Archives")),
            (Tab::Keys, "keyboard", tr("Shortcuts", "Raccourcis")),
        ];
        let body = match tab {
            Tab::Look => self.look(k, cx),
            Tab::Talks => self.talks(k, cx),
            Tab::Tools => self.connectors(k, cx),
            Tab::Archives => self.archives(k, cx),
            Tab::Keys => keys(k),
        };
        let page = || div().w_full().max_w(px(680.)).mx_auto().px(px(24.));
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                page()
                    .flex_none()
                    .pt(px(10.))
                    .pb(px(4.))
                    .child(div().flex().items_center().child(div().flex_1().text_size(px(21.)).font_weight(FontWeight::MEDIUM).child(tr("Settings", "Réglages"))).child(tool("close-settings", "x", k).on_click(cx.listener(|s, _, _, cx| s.toggle_settings(cx)))))
                    .child(div().flex().flex_wrap().gap(px(4.)).pt(px(14.)).ml(px(-8.)).children(tabs.into_iter().map(|(t, name, label)| {
                        let on = t == tab;
                        chip(SharedString::from(format!("tab-{name}")), k)
                            .when(on, |d| d.bg(k.fill_strong).text_color(k.ink))
                            .child(label)
                            .on_click(cx.listener(move |s, _, _, cx| s.settings_tab(t, cx)))
                    }))),
            )
            .child(div().id("settings-body").flex_1().min_h_0().overflow_y_scroll().child(page().pb(px(40.)).child(body)))
    }

    fn look(&self, k: &Ink, cx: &mut Cx) -> AnyElement {
        let p = &self.prefs;
        let slide = |slider: &Entity<SliderState>, value: String| div().flex().items_center().gap(px(12.)).child(div().w(px(200.)).child(Slider::new(slider).bg(k.ink))).child(div().w(px(44.)).text_right().text_color(k.dim).child(value)).into_any_element();
        let theme = [("system", tr("System", "Système")), ("light", tr("Light", "Clair")), ("dark", tr("Dark", "Sombre"))];
        let theme = div().flex().p(px(2.)).gap(px(2.)).rounded(px(10.)).bg(k.fill).children(theme.into_iter().map(|(id, label)| {
            let on = p.theme == id;
            chip(SharedString::from(format!("theme-{id}")), k).when(on, |d| d.bg(k.fill_strong).text_color(k.ink)).child(label).on_click(cx.listener(move |s, _, w, cx| {
                s.prefs.theme = id.into();
                s.save_prefs();
                s.apply_theme(w, cx);
            }))
        }));
        let looks = [("solid", tr("Solid", "Opaque"), 0., 0., 30.), ("frosted", tr("Frosted", "Givré"), 0.2, 0., 30.), ("glass", tr("Glass", "Verre"), 0.5, 0.35, 34.), ("clear", tr("Clear", "Cristal"), 0.8, 0.7, 12.)];
        let looks = div().flex().gap(px(4.)).children(looks.into_iter().map(|(id, label, glass, sheet, blur)| {
            let near = |a: f32, b: f32| (a - b).abs() < 0.005;
            let on = near(p.glass, glass) && near(p.sheet, sheet) && near(p.blur, blur);
            chip(SharedString::from(format!("glass-{id}")), k).bg(if on { k.fill_strong } else { k.fill }).when(on, |d| d.text_color(k.ink)).child(label).on_click(cx.listener(move |s, _, w, cx| {
                (s.prefs.glass, s.prefs.sheet, s.prefs.blur) = (glass, sheet, blur);
                s.save_prefs();
                s.sliders.set(&s.prefs, w, cx);
                s.show_glass(w, cx);
            }))
        }));
        div()
            .child(group(tr("Theme", "Thème"), k).child(row(tr("Colors", "Couleurs"), "", theme, k)).child(row(tr("Text size", "Taille du texte"), "", slide(&self.sliders.text, format!("{}", p.text)), k)))
            .child(
                group(tr("Glass", "Verre"), k)
                    .child(row(tr("Style", "Style"), "", looks, k))
                    .child(row(tr("Sidebar", "Barre latérale"), tr("How much of the desktop shows through", "Ce qu'on voit du bureau à travers"), slide(&self.sliders.glass, format!("{:.0} %", p.glass * 100.)), k))
                    .child(row(tr("Conversation", "Conversation"), tr("Same, for the main panel", "Pareil, pour le panneau principal"), slide(&self.sliders.sheet, format!("{:.0} %", p.sheet * 100.)), k))
                    .child(row(tr("Blur", "Flou"), tr("From sharp to milky", "De net à laiteux"), slide(&self.sliders.blur, format!("{:.0}", p.blur)), k)),
            )
            .child(div().pt(px(18.)).px(px(16.)).text_size(px(12.)).text_color(k.faint).child(tr("Icons: Solar by 480 Design. CC BY 4.0", "Icônes : Solar par 480 Design. CC BY 4.0")))
            .into_any_element()
    }

    fn talks(&self, k: &Ink, cx: &mut Cx) -> AnyElement {
        let s = self.engine();
        let (model, effort, mode) = self.in_use(true);
        let effort = effort.unwrap_or_default();
        let choose = |id: &'static str, label: SharedString| chip(id, k).bg(k.fill).text_color(k.ink).child(self.spot(id)).child(label).child(icon("chevron-down", 12., k.faint));
        let lang = match s.language.as_str() {
            "fr" => "Français",
            "system" => tr("System", "Système"),
            _ => "English",
        };
        div()
            .child(
                group(tr("New conversations start with", "Les nouvelles conversations démarrent avec"), k)
                    .child(row(tr("Model", "Modèle"), "", choose("default-model", model.map(|m| self.model_label(&m)).unwrap_or_else(|| tr("Default", "Par défaut").into()).into()).on_click(cx.listener(|s, _, _, cx| s.open_menu("default-model", s.model_items(true), cx))), k))
                    .child(row(tr("Effort", "Effort"), "", choose("default-effort", effort_name(&effort).into()).on_click(cx.listener(|s, _, _, cx| s.open_menu("default-effort", s.effort_items(true), cx))), k))
                    .child(row(tr("Permissions", "Autorisations"), "", choose("default-mode", mode_name(&mode).into()).on_click(cx.listener(|s, _, _, cx| s.open_menu("default-mode", s.mode_items(true), cx))), k))
                    .child(row(tr("A separate copy of the project", "Une copie à part du projet"), tr("Each one works in its own git worktree", "Chacune travaille dans son propre worktree git"), Switch::new("worktree-default").checked(s.worktree_default).color(k.ink).on_click(cx.listener(|s, on: &bool, _, cx| {
                        let on = *on;
                        s.choice.worktree = on;
                        s.set(cx, |c| c.worktree_default = on);
                    })), k)),
            )
            .child(
                group(tr("In a conversation", "Pendant une conversation"), k)
                    .child(row(tr("Next step", "Étape suivante"), tr("A box with buttons when Claude leaves you a decision", "Un encadré avec des boutons quand Claude te laisse une décision"), Switch::new("next-step").checked(s.next_step).color(k.ink).on_click(cx.listener(|s, on: &bool, _, cx| {
                        let on = *on;
                        s.set(cx, |c| c.next_step = on);
                    })), k))
                    .child(row(tr("Keep the Mac awake", "Garder le Mac éveillé"), tr("As long as Claude works. The screen can still turn off", "Tant que Claude travaille. L'écran peut quand même s'éteindre"), Switch::new("keep-awake").checked(s.keep_awake).color(k.ink).on_click(cx.listener(|s, on: &bool, _, cx| {
                        let on = *on;
                        s.set(cx, |c| c.keep_awake = on);
                    })), k))
                    .child(row(tr("Language", "Langue"), "", choose("language", lang.into()).on_click(cx.listener(move |s, _, _, cx| {
                        let now = s.engine().language;
                        let items = [("system", tr("System", "Système")), ("fr", "Français"), ("en", "English")].map(|(id, name)| {
                            item(name, "", move |s, w, cx| {
                                s.set(cx, |c| c.language = id.into());
                                crate::speak(id);
                                crate::menus(cx);
                                s.placeholder(w, cx);
                                s.refresh(cx);
                            })
                            .icon("globe")
                            .on(now == id)
                        });
                        s.open_menu("language", items.to_vec(), cx);
                    })), k)),
            )
            .child(self.about(k, cx))
            .child(
                group("Claude Code", k)
                    .child(row(tr("Keep it up to date", "Le garder à jour"), tr("Checks every six hours", "Vérifie toutes les six heures"), Switch::new("cli-auto").checked(s.cli_auto_update).color(k.ink).on_click(cx.listener(|s, on: &bool, _, cx| {
                        let on = *on;
                        s.set(cx, |c| c.cli_auto_update = on);
                    })), k))
                    .child(row(tr("Version", "Version"), self.cli_line(), button("cli-check", Weight::Plain, k).child(if self.cli == CliUpdateState::Checking { tr("Checking…", "Vérification…") } else { tr("Check now", "Vérifier") }).on_click(cx.listener(|s, _, _, _| {
                        if let Some(u) = s.updates.clone() {
                            rt::spawn(async move { drop(u.check().await) });
                        }
                    })), k))
                    .when(self.metrics.total_rss_mb > 0., |d| {
                        let m = &self.metrics;
                        let size = |mb: f64| if mb < 1000. { format!("{mb:.0} {}", tr("MB", "Mo")) } else { format!("{} {}", crate::engine::i18n::decimal(mb / 1024.), tr("GB", "Go")) };
                        let about = format!("{} {}, {} {}", tr("App", "App"), size(m.harness.rss_mb), tr("conversations", "conversations"), size(m.total_rss_mb - m.harness.rss_mb));
                        d.child(row(tr("Memory", "Mémoire"), about, div(), k))
                    }),
            )
            .into_any_element()
    }

    fn connectors(&self, k: &Ink, cx: &mut Cx) -> AnyElement {
        let s = self.engine();
        let every = s.mcp_mode != "selected";
        let hint = tr("Each one starts with every conversation: fewer of them, faster start", "Chacun démarre avec chaque conversation : moins il y en a, plus vite ça part");
        div()
            .child(group("", k).child(row(tr("Use all connectors", "Utiliser tous les connecteurs"), hint, Switch::new("mcp-all").checked(every).color(k.ink).on_click(cx.listener(|s, on: &bool, _, cx| {
                let on = *on;
                let names: Vec<String> = s.mcp.iter().map(|m| m.name.clone()).collect();
                s.set(cx, |c| {
                    c.mcp_mode = if on { "all".into() } else { "selected".into() };
                    if !on && c.mcp_selected.is_empty() {
                        c.mcp_selected = names;
                    }
                });
            })), k)))
            .child(if self.mcp.is_empty() {
                blank("plug", tr("No MCP connector set up for this project.", "Aucun connecteur MCP configuré pour ce projet."), k)
            } else {
                let mut g = group(SharedString::from(format!("{} {}", tr("Available in", "Disponibles dans"), project(&self.cwd()))), k);
                for (i, m) in self.mcp.iter().enumerate() {
                    let (name, on) = (m.name.clone(), every || s.mcp_selected.contains(&m.name));
                    g = g.child(row(
                        m.name.clone(),
                        m.detail.clone(),
                        Switch::new(("mcp", i)).checked(on).color(k.ink).on_click(cx.listener(move |s, on: &bool, _, cx| {
                            let (on, name) = (*on, name.clone());
                            let all: Vec<String> = s.mcp.iter().map(|m| m.name.clone()).collect();
                            s.set(cx, |c| {
                                // Turning one off among "all" is choosing the others.
                                if c.mcp_mode != "selected" {
                                    c.mcp_mode = "selected".into();
                                    c.mcp_selected = all;
                                }
                                c.mcp_selected.retain(|n| *n != name);
                                if on {
                                    c.mcp_selected.push(name);
                                }
                            });
                        })),
                        k,
                    ));
                }
                g.into_any_element()
            })
            .child(div().pt(px(12.)).px(px(4.)).text_size(px(12.)).text_color(k.faint).child(tr("Counts for conversations started from now on.", "Compte pour les conversations lancées à partir de maintenant.")))
            .into_any_element()
    }

    fn archives(&self, k: &Ink, cx: &mut Cx) -> AnyElement {
        let trees = self.trees_view(k, cx);
        if self.archived.is_empty() {
            return div().children(trees).child(blank("archive", tr("Nothing archived. Right-click a conversation to put it away.", "Rien d'archivé. Clic droit sur une conversation pour la ranger."), k)).into_any_element();
        }
        let mut g = group(if trees.is_some() { tr("Archived conversations", "Conversations archivées") } else { "" }, k);
        for (i, e) in self.archived.iter().enumerate() {
            let id = e.cli_id.clone();
            g = g.child(row(e.title.clone(), project(&e.cwd), button(SharedString::from(format!("restore-{i}")), Weight::Plain, k).child(tr("Restore", "Restaurer")).on_click(cx.listener(move |s, _, _, cx| s.restore(id.clone(), cx))), k));
        }
        div().children(trees).child(g).into_any_element()
    }

    /// The copies of projects made for a conversation.
    fn trees_view(&self, k: &Ink, cx: &mut Cx) -> Option<AnyElement> {
        if self.tree_states.is_empty() {
            return None;
        }
        let mut g = group(tr("Separate copies of projects", "Copies à part des projets"), k);
        for (i, t) in self.tree_states.iter().enumerate().take(TREES.len()) {
            let held = match (t.dirty, t.commits) {
                (0, 0) => tr("nothing new", "rien de nouveau").to_string(),
                (0, c) => format!("{c} {}", if c > 1 { tr("commits", "commits") } else { tr("commit", "commit") }),
                (d, c) => format!("{d} {}, {c} commits", tr("unsaved files", "fichiers non commités")),
            };
            g = g.child(row(t.worktree.branch.clone(), format!("{} · {held}", project(&t.worktree.repo)), tool(SharedString::from(TREES[i]), "trash", k).child(self.spot(TREES[i])).on_click(cx.listener(move |s, _, _, cx| s.ask_remove_tree(i, cx))), k));
        }
        Some(g.into_any_element())
    }
}

/// Menus are named for good: one per row.
const TREES: [&str; 12] = ["tree-0", "tree-1", "tree-2", "tree-3", "tree-4", "tree-5", "tree-6", "tree-7", "tree-8", "tree-9", "tree-10", "tree-11"];

fn group(title: impl Into<SharedString>, k: &Ink) -> Div {
    let title = title.into();
    let card = div().rounded(px(14.)).bg(k.fill).px(px(16.)).py(px(4.));
    match title.is_empty() {
        true => card.mt(px(6.)),
        // The title sits above the card, outside of it.
        false => card.relative().mt(px(50.)).child(div().absolute().top(px(-26.)).left(px(16.)).text_size(px(12.)).font_weight(FontWeight::MEDIUM).text_color(k.dim).child(title)),
    }
}

fn row(name: impl Into<SharedString>, about: impl Into<SharedString>, control: impl IntoElement, k: &Ink) -> Div {
    let about = about.into();
    div().min_h(px(44.)).py(px(7.)).flex().items_center().gap(px(20.)).child(div().flex_1().min_w_0().child(fading(name)).when(!about.is_empty(), |d| d.child(div().text_size(px(12.)).text_color(k.faint).child(about)))).child(div().flex_none().child(control))
}

pub fn blank(name: &str, text: &'static str, k: &Ink) -> AnyElement {
    div().py(px(56.)).flex().flex_col().items_center().gap(px(12.)).text_color(k.faint).child(icon(name, 26., k.faint)).child(div().max_w(px(360.)).text_center().child(text)).into_any_element()
}

fn keys(k: &Ink) -> AnyElement {
    let all: [(&'static str, &[(&'static str, &'static str)]); 3] = [
        (
            tr("Everywhere", "Partout"),
            &[
                ("⌘K", tr("Search", "Rechercher")),
                ("⌘N", tr("New conversation", "Nouvelle conversation")),
                ("⇧⌘N", tr("New conversation without a project", "Nouvelle conversation sans projet")),
                ("⌘O", tr("Another folder", "Un autre dossier")),
                ("⌘1 – ⌘9", tr("Open a conversation of the sidebar", "Ouvrir une conversation de la barre latérale")),
                ("⌘B", tr("Show or hide the sidebar", "Afficher ou masquer la barre latérale")),
                ("⌘,", tr("Settings", "Réglages")),
            ],
        ),
        (
            tr("In a conversation", "Dans une conversation"),
            &[
                ("⌘F", tr("Find in the conversation", "Chercher dans la conversation")),
                ("⇧⌘F", tr("Files", "Fichiers")),
                ("⌘D", tr("Changes", "Changements")),
                ("⇧⌘T", tr("Terminal", "Terminal")),
                ("⇧⌘B", tr("Browser and servers", "Navigateur et serveurs")),
                ("⌘T ⌘W", tr("New tab, close the tab", "Nouvel onglet, fermer l'onglet")),
                ("⇧⌘S", tr("iOS simulator", "Simulateur iOS")),
                ("⇧⌘A", tr("Agents at work", "Agents au travail")),
                ("⇧⌘I", tr("Model", "Modèle")),
                ("⇧⌘E", tr("Effort", "Effort")),
                ("⇧⌘M", tr("Permissions", "Autorisations")),
                ("⌘;", tr("Side question", "Question en aparté")),
                ("⌘.", tr("Stop Claude", "Arrêter Claude")),
            ],
        ),
        (
            tr("When Claude asks", "Quand Claude demande"),
            &[("⌘↵", tr("Allow", "Autoriser")), ("⇧⌘↵", tr("Always allow", "Toujours autoriser")), ("⌘⌫", tr("Deny", "Refuser"))],
        ),
    ];
    div()
        .children(all.into_iter().map(|(title, keys)| {
            let mut g = group(title, k).py(px(6.));
            for (key, what) in keys {
                g = g.child(div().h(px(32.)).flex().items_center().child(div().flex_1().child(*what)).child(cap(*key, k)));
            }
            g
        }))
        .into_any_element()
}
