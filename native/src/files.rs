//! The project's files beside the conversation: a tree to walk, and the file a click opened —
//! code to edit, a picture, a PDF, a video, a page.

use crate::app::*;
use crate::engine::artifacts::file_url;
use crate::engine::file_view::{self, FileView};
use crate::engine::i18n::tr;
use crate::engine::{files_tool, rt};
use crate::ink::Ink;
use crate::motion::{chevron, enter};
use crate::side::{Side, head};
use crate::view::{Cx, MONO, Weight, button, fading, hint, icon, tool};
use gpui_kit::component::input::{Editor, EditorState, InputEvent, Textarea};
use gpui_kit::component::text::TextView;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

#[derive(Clone)]
pub struct Leaf {
    path: String,
    depth: usize,
    dir: bool,
}

#[derive(Default)]
pub struct Doc {
    cwd: String,
    open: HashSet<String>,
    tree: Rc<Vec<Leaf>>,
    found: Option<Rc<Vec<Leaf>>>,
    pub file: Option<FileView>,
    editor: Option<Entity<EditorState>>,
    pub dirty: bool,
    /// Markdown and HTML show what they make; this shows what they are made of.
    source: bool,
    /// What was typed and not saved, by file: going to another file loses nothing.
    drafts: HashMap<String, String>,
    watch: Option<Subscription>,
}

impl Doc {
    fn ends(&self, ends: &[&str]) -> bool {
        self.file.as_ref().is_some_and(|f| Path::new(&f.name).extension().and_then(|e| e.to_str()).is_some_and(|e| ends.contains(&e.to_lowercase().as_str())))
    }
    fn markdown(&self) -> bool {
        self.ends(&["md", "markdown", "mdx"])
    }
    fn html(&self) -> bool {
        self.ends(&["html", "htm"])
    }
    pub fn in_web(&self) -> bool {
        self.file.as_ref().is_some_and(|f| matches!(f.kind, "pdf" | "video" | "audio")) || self.html() && !self.source
    }
}

const HIDDEN: [&str; 3] = [".git", ".DS_Store", "node_modules"];

/// The folder's content, and that of its open folders: folders first, by name.
fn walk(dir: &Path, depth: usize, open: &HashSet<String>, out: &mut Vec<Leaf>) {
    let mut all: Vec<(bool, String, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            (!HIDDEN.contains(&name.as_str())).then(|| (!e.path().is_dir(), name.to_lowercase(), e.path()))
        })
        .collect();
    all.sort();
    for (file, _, path) in all {
        let name = path.display().to_string();
        let unfolded = !file && open.contains(&name);
        out.push(Leaf { path: name, depth, dir: !file });
        if unfolded && depth < 20 && out.len() < 5000 {
            walk(&path, depth + 1, open, out);
        }
    }
}

/// The kit's name of a language, from the end of the file's name.
fn language(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("").to_lowercase().as_str() {
        "rs" => "rust",
        "ts" | "mts" | "cts" => "typescript",
        "tsx" => "tsx",
        "js" | "mjs" | "cjs" | "jsx" => "javascript",
        "py" => "python",
        "json" | "jsonc" => "json",
        "md" | "markdown" | "mdx" => "markdown",
        "html" | "htm" | "vue" | "svelte" => "html",
        "css" | "scss" => "css",
        "sh" | "bash" | "zsh" | "env" => "bash",
        "toml" => "toml",
        "yml" | "yaml" => "yaml",
        "swift" => "swift",
        "go" => "go",
        "java" | "kt" => "java",
        "c" | "h" => "c",
        "cpp" | "cc" | "hpp" => "cpp",
        "rb" => "ruby",
        "sql" => "sql",
        _ => "text",
    }
}

fn weight(bytes: u64) -> String {
    match bytes {
        0..1024 => format!("{bytes} {}", tr("bytes", "octets")),
        1024..1_048_576 => format!("{} {}", bytes / 1024, tr("KB", "Ko")),
        _ => format!("{} {}", crate::engine::i18n::decimal(bytes as f64 / 1_048_576.), tr("MB", "Mo")),
    }
}

impl Shell {
    pub fn list_files(&mut self, cx: &mut Context<Self>) {
        let cwd = self.cwd();
        if self.doc.cwd != cwd {
            self.doc = Doc { cwd: cwd.clone(), drafts: std::mem::take(&mut self.doc.drafts), ..Default::default() };
        }
        let open = self.doc.open.clone();
        cx.spawn(async move |this, cx| {
            let dir = cwd.clone();
            let tree = rt::spawn_blocking(move || {
                let mut out = vec![];
                walk(Path::new(&dir), 0, &open, &mut out);
                out
            })
            .await
            .unwrap_or_default();
            let _ = this.update(cx, |s, cx| {
                if s.doc.cwd == cwd {
                    s.doc.tree = Rc::new(tree);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn search_files(&mut self, cx: &mut Context<Self>) {
        let q = self.doc_search.read(cx).value().trim().to_string();
        if q.is_empty() {
            self.doc.found = None;
            return cx.notify();
        }
        let cwd = self.cwd();
        cx.spawn(async move |this, cx| {
            let (dir, query) = (cwd.clone(), q.clone());
            let found = rt::spawn_blocking(move || crate::engine::mentions::search(&dir, &query, true)).await.unwrap_or_default();
            let _ = this.update(cx, |s, cx| {
                if s.doc_search.read(cx).value().trim() == q {
                    let leaf = |p: String| Leaf { dir: p.ends_with('/'), path: files_tool::resolve(&cwd, p.trim_end_matches('/')).display().to_string(), depth: 0 };
                    s.doc.found = Some(Rc::new(found.into_iter().map(leaf).filter(|l| !l.dir).collect()));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub fn open_first_found(&mut self, cx: &mut Context<Self>) {
        let first = self.doc.found.as_ref().and_then(|f| f.first()).map(|l| l.path.clone());
        if let (Some(path), Some(w)) = (first, cx.active_window()) {
            let me = cx.entity();
            cx.defer(move |cx| drop(w.update(cx, |_, w, cx| me.update(cx, |s, cx| s.show_file(&path, w, cx)))));
        }
    }

    /// Any file of the conversation: shown here, whatever it is.
    pub fn show_file(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        let cwd = self.cwd();
        self.reading += 1;
        let asked = self.reading;
        let name = path.to_string();
        let done = Rc::new(Cell::new(false));
        let waits = done.clone();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(700)).await;
            let _ = this.update(cx, |s, cx| {
                if s.reading == asked && !waits.get() {
                    s.say(tr("Getting the file…", "Récupération du fichier…"), cx);
                }
            });
        })
        .detach();
        cx.spawn_in(window, async move |this, cx| {
            let read = rt::spawn_blocking(move || {
                file_view::open(&cwd, &name).or_else(|e| {
                    // "main.rs:42" names a line, not a file.
                    let bare = name.rsplit_once([':', '#']).map(|(p, _)| p).ok_or(e.clone())?;
                    file_view::open(&cwd, bare).map_err(|_| e)
                })
            })
            .await;
            done.set(true);
            let Ok(read) = read else { return };
            let _ = this.update_in(cx, |s, window, cx| {
                if s.reading != asked {
                    return;
                }
                match read {
                    // A picture is looked at, not worked on: over the window rather than beside.
                    Ok(file) if file.kind == "image" => s.preview_file(file.path, cx),
                    Ok(file) => {
                        s.keep_draft(cx);
                        s.open_side(Side::Files, window, cx);
                        s.put_file(file, window, cx);
                    }
                    Err(e) => s.say(e, cx),
                }
            });
        })
        .detach();
    }

    fn keep_draft(&mut self, cx: &App) {
        if let (true, Some(f), Some(e)) = (self.doc.dirty, &self.doc.file, &self.doc.editor) {
            self.doc.drafts.insert(f.path.clone(), e.read(cx).value().to_string());
        }
    }

    fn put_file(&mut self, file: FileView, window: &mut Window, cx: &mut Context<Self>) {
        let d = &mut self.doc;
        let draft = d.drafts.remove(&file.path);
        d.dirty = draft.is_some();
        d.source = d.dirty;
        d.editor = None;
        d.watch = None;
        if let Some(text) = &file.text {
            let (text, name) = (draft.unwrap_or_else(|| text.clone()), language(&file.name));
            let editor = cx.new(|cx| EditorState::new(window, cx).language(name).line_number(true).soft_wrap(false).searchable(true).default_value(text));
            d.watch = Some(cx.subscribe(&editor, |s: &mut Shell, e, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    let same = s.doc.file.as_ref().and_then(|f| f.text.as_deref()) == Some(e.read(cx).value().as_ref());
                    s.doc.dirty = !same;
                    cx.notify();
                }
            }));
            d.editor = Some(editor);
        }
        let url = file_url(Path::new(&file.path));
        d.file = Some(file);
        if d.in_web() {
            self.show_local(url, window, cx);
        }
        cx.notify();
    }

    fn leave_file(&mut self, cx: &mut Context<Self>) {
        self.keep_draft(cx);
        (self.doc.file, self.doc.editor, self.doc.watch, self.doc.dirty) = (None, None, None, false);
        self.list_files(cx);
        cx.notify();
    }

    /// Claude may have rewritten the file on screen.
    pub fn reread_doc(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.side != Some(Side::Files) {
            return;
        }
        let (Some(f), false) = (&self.doc.file, self.doc.dirty) else { return self.list_files(cx) };
        let (path, seen, source) = (f.path.clone(), f.modified, self.doc.source);
        cx.spawn_in(window, async move |this, cx| {
            let from = path.clone();
            let Ok(Ok(new)) = rt::spawn_blocking(move || file_view::open("", &from)).await else { return };
            let _ = this.update_in(cx, |s, window, cx| {
                // Left, saved or typed in meanwhile: what is on screen wins.
                let same = !s.doc.dirty && s.doc.file.as_ref().is_some_and(|f| f.path == path && f.modified == seen);
                if same && new.modified != seen {
                    s.local_url.clear();
                    s.put_file(new, window, cx);
                    s.doc.source = source;
                }
            });
        })
        .detach();
    }

    pub fn save_doc(&mut self, force: bool, cx: &mut Context<Self>) {
        let (Some(f), Some(e), false) = (&self.doc.file, &self.doc.editor, self.saving) else { return };
        let text = e.read(cx).value().to_string();
        let (path, seen) = (f.path.clone(), (!force).then_some(f.modified));
        self.saving = true;
        cx.spawn(async move |this, cx| {
            let (to, what) = (path.clone(), text.clone());
            let done = rt::spawn_blocking(move || file_view::save(&to, &what, seen)).await;
            let _ = this.update(cx, |s, cx| {
                s.saving = false;
                if let Ok(done) = done {
                    s.saved(path, text, done, cx);
                }
            });
        })
        .detach();
    }

    fn saved(&mut self, path: String, text: String, done: Result<u64, String>, cx: &mut Context<Self>) {
        // Another file may be on screen by now.
        let here = self.doc.file.as_ref().is_some_and(|f| f.path == path);
        match done {
            Ok(at) if here => {
                let typed = self.doc.editor.as_ref().is_some_and(|e| e.read(cx).value().as_ref() != text.as_str());
                if let Some(f) = &mut self.doc.file {
                    (f.modified, f.text, self.doc.dirty) = (at, Some(text), typed);
                }
                self.local_url.clear();
            }
            Ok(_) => {
                if self.doc.drafts.get(&path) == Some(&text) {
                    self.doc.drafts.remove(&path);
                }
            }
            Err(e) if e == "conflict" && !here => self.say(tr("This file changed on disk meanwhile", "Ce fichier a changé sur le disque entre-temps"), cx),
            Err(e) if e == "conflict" => {
                let items = vec![
                    note(tr("This file changed on disk meanwhile", "Ce fichier a changé sur le disque entre-temps"), "").icon("circle-alert"),
                    item(tr("Keep my version", "Garder ma version"), "", |s, _, cx| s.save_doc(true, cx)).section(" "),
                    item(tr("Take the one on disk", "Prendre celle du disque"), "", move |s, w, cx| {
                        s.doc.dirty = false;
                        s.show_file(&path, w, cx);
                    })
                    .section(" "),
                ];
                self.open_menu("doc-save", items, cx);
            }
            Err(e) => self.say(e, cx),
        }
        cx.notify();
    }

    // ---------- drawing ----------

    pub fn files_view(&self, k: &Ink, cx: &mut Cx) -> AnyElement {
        let body = div().id("files-pane").test_support().flex().flex_col().size_full();
        match &self.doc.file {
            Some(f) => body.child(self.file_head(f, k, cx)).child(self.file_body(f, k, cx)).into_any_element(),
            None => {
                let found = self.doc.found.clone();
                let searching = found.is_some();
                let leaves = found.unwrap_or_else(|| self.doc.tree.clone());
                let none = leaves.is_empty();
                let (k2, open, cwd) = (*k, self.doc.open.clone(), self.doc.cwd.clone());
                let me = cx.entity();
                body.child(head().child(icon("search", 14., k.faint)).child(div().id("file-search").test_support().flex_1().min_w_0().child(Textarea::new(&self.doc_search).appearance(false).bordered(false).text_size(px(13.)).line_height(px(19.)))).child(tool("close-files", "x", k).on_click(cx.listener(|s, _, _, cx| s.close_side(cx)))))
                    .when(none, |d| d.child(crate::settings::blank("folder", if searching { tr("No file by that name", "Aucun fichier à ce nom") } else { tr("This folder is empty", "Ce dossier est vide") }, k)))
                    .child(
                        uniform_list("file-tree", leaves.len(), move |range, _, _| {
                            range
                                .map(|i| {
                                    let l = leaves[i].clone();
                                    let k = k2;
                                    let name = l.path.rsplit('/').next().unwrap_or("").to_string();
                                    let under = if searching { l.path.strip_prefix(&cwd).unwrap_or(&l.path).trim_matches('/').strip_suffix(&name).unwrap_or("").trim_matches('/').to_string() } else { String::new() };
                                    let unfolded = open.contains(&l.path);
                                    let me = me.clone();
                                    div().px(px(8.)).child(
                                        div()
                                            .id(("leaf", i))
                                            .test_support()
                                            .h(px(28.))
                                            .pl(px(8. + 14. * l.depth as f32))
                                            .pr(px(8.))
                                            .flex()
                                            .items_center()
                                            .gap(px(7.))
                                            .rounded(px(7.))
                                            .cursor_pointer()
                                            .text_color(k.soft)
                                            .hover(move |s| s.bg(k.fill))
                                            .active(move |s| s.bg(k.fill_strong))
                                            .child(div().w(px(11.)).flex_none().when(l.dir, |d| d.child(chevron(SharedString::from(format!("turn{}", l.path)), unfolded, 11., k.faint))))
                                            .child(icon(if !l.dir { "file" } else if unfolded { "folder-open" } else { "folder" }, 14., if l.dir { k.dim } else { k.faint }))
                                            .child(div().min_w_0().child(fading(name)))
                                            .child(div().flex_1().min_w_0().text_size(px(12.)).text_color(k.faint).child(fading(under)))
                                            .on_click(move |_, w, cx| {
                                                me.update(cx, |s, cx| {
                                                    if !l.dir {
                                                        return s.show_file(&l.path, w, cx);
                                                    }
                                                    if !s.doc.open.remove(&l.path) {
                                                        s.doc.open.insert(l.path.clone());
                                                    }
                                                    s.list_files(cx);
                                                })
                                            }),
                                    )
                                })
                                .collect::<Vec<_>>()
                        })
                        .flex_1()
                        .min_h_0()
                        .pt(px(8.)),
                    )
                    .into_any_element()
            }
        }
    }

    fn file_head(&self, f: &FileView, k: &Ink, cx: &mut Cx) -> impl IntoElement + use<> {
        let d = &self.doc;
        let (reveal, out) = (f.path.clone(), f.path.clone());
        let dir = Path::new(&f.path).parent().map(|p| p.display().to_string()).unwrap_or_default();
        let dir = dir.strip_prefix(&d.cwd).unwrap_or(&dir).trim_start_matches('/').to_string();
        head()
            .pl(px(8.))
            .child(tool("file-back", "arrow-left", k).on_click(cx.listener(|s, _, _, cx| s.leave_file(cx))))
            .child(div().pl(px(6.)).min_w_0().font_weight(FontWeight::MEDIUM).child(fading(f.name.clone())))
            .child(div().flex_1().min_w_0().pl(px(6.)).text_size(px(12.)).text_color(k.faint).child(fading(dir)))
            .when(d.dirty, |h| h.child(enter(div().relative().child(self.spot("doc-save")).child(button("save-file", Weight::Main, k).h(px(26.)).child(tr("Save", "Enregistrer")).child(div().text_size(px(11.)).opacity(0.6).child("⌘S")).on_click(cx.listener(|s, _, _, cx| s.save_doc(false, cx)))), "save-in", 0.)))
            .when(d.markdown() || d.html(), |h| {
                h.child(hint(tool("file-source", if d.source { "eye" } else { "pencil" }, k), if d.source { tr("Show the result", "Voir le résultat") } else { tr("Edit the source", "Modifier la source") }, "").on_click(cx.listener(|s, _, w, cx| {
                    s.doc.source = !s.doc.source;
                    if let (true, Some(f)) = (s.doc.in_web(), &s.doc.file) {
                        let url = file_url(Path::new(&f.path));
                        s.show_local(url, w, cx);
                    }
                    cx.notify();
                })))
            })
            .child(hint(tool("file-finder", "folder-open", k), tr("Show in Finder", "Afficher dans le Finder"), "").on_click(move |_, _, _| drop(std::process::Command::new("/usr/bin/open").arg("-R").arg(&reveal).spawn())))
            .when(files_tool::safe_to_open(Path::new(&f.path)), |h| h.child(hint(tool("file-out", "external-link", k), tr("Open in its app", "Ouvrir dans son app"), "").on_click(move |_, _, _| drop(std::process::Command::new("/usr/bin/open").arg(&out).spawn()))))
            .child(tool("close-file", "x", k).on_click(cx.listener(|s, _, _, cx| s.close_side(cx))))
    }

    fn file_body(&self, f: &FileView, k: &Ink, cx: &mut Cx) -> AnyElement {
        let d = &self.doc;
        let path = PathBuf::from(&f.path);
        if d.in_web() {
            return self.local_view(k);
        }
        if let (true, false, Some(e)) = (d.markdown(), d.source, &d.editor) {
            let text = e.read(cx).value().to_string();
            return div().id("file-read").flex_1().min_h_0().overflow_y_scroll().px(px(22.)).py(px(16.)).text_size(px(self.prefs.text)).line_height(relative(1.6)).text_color(k.soft).child(linked(TextView::markdown(SharedString::from(f.path.clone()), text), cx.weak_entity()).selectable(true)).into_any_element();
        }
        if let Some(e) = &d.editor {
            return div().id("file-edit").test_support().flex_1().min_h_0().py(px(6.)).font_family(MONO).child(Editor::new(e).appearance(false).bordered(false).readonly(f.readonly).h(relative(1.)).text_size(px(12.)).line_height(px(19.))).into_any_element();
        }
        if f.kind == "image" {
            return div().flex_1().min_h_0().p(px(20.)).flex().items_center().justify_center().child(img(path).max_w_full().max_h_full().object_fit(ObjectFit::ScaleDown).rounded(px(8.))).into_any_element();
        }
        div()
            .flex_1()
            .child(crate::settings::blank("file", if f.kind == "large" { tr("Too big to show here", "Trop gros pour s'afficher ici") } else { tr("No preview for this kind of file", "Pas d'aperçu pour ce type de fichier") }, k))
            .child(div().mt(px(-40.)).text_center().text_color(k.faint).child(weight(f.size)))
            .into_any_element()
    }
}

/// Links to files open beside the conversation, the others in the browser.
pub fn linked(view: TextView, me: WeakEntity<Shell>) -> TextView {
    let me = Pin(me);
    view.on_link_click(move |url, _, w, cx| {
        let web = url.contains("://") && !url.starts_with("file://") || url.starts_with("mailto:");
        if web {
            return cx.open_url(url);
        }
        let _ = me.get().update(cx, |s, cx| s.show_file(url, w, cx));
    })
}

/// The kit wants handlers that can change threads; they are only ever called on the main one.
struct Pin(WeakEntity<Shell>);
impl Pin {
    fn get(&self) -> &WeakEntity<Shell> {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::walk;

    #[test]
    fn folders_first_and_only_the_open_ones() {
        let root = std::env::temp_dir().join(format!("bh-tree-{}", std::process::id()));
        std::fs::create_dir_all(root.join("src/deep")).unwrap();
        std::fs::create_dir_all(root.join(".git")).unwrap();
        for f in ["b.txt", "A.txt", "src/main.rs"] {
            std::fs::write(root.join(f), "").unwrap();
        }
        let names = |open: &[&str]| {
            let open = open.iter().map(|o| root.join(o).display().to_string()).collect();
            let mut out = vec![];
            walk(&root, 0, &open, &mut out);
            out.iter().map(|l| format!("{}{}", " ".repeat(l.depth), l.path.rsplit('/').next().unwrap())).collect::<Vec<_>>()
        };
        assert_eq!(names(&[]), ["src", "A.txt", "b.txt"]);
        assert_eq!(names(&["src"]), ["src", " deep", " main.rs", "A.txt", "b.txt"]);
        std::fs::remove_dir_all(root).unwrap();
    }
}
