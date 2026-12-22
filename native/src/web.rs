//! Web views: a WKWebView that the kit shows in the window, where the side panel leaves room for it.
//! One per project for the browser; one more for local files the window can't draw (PDF, video, HTML).

use crate::engine::events::UiEvent;
use block2::RcBlock;
use crate::engine::i18n::tr;
use gpui_kit::*;
use objc2::encode::{Encode, Encoding};
use objc2::{class, msg_send, runtime::AnyObject};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::ptr::NonNull;
use tokio::sync::mpsc::UnboundedSender;
use wry::{NewWindowResponse, PageLoadEvent, WebView, WebViewBuilder, WebViewExtMacOS};

pub struct Web {
    /// The page in the window, once it has been shown. Before `view`: it is let go first.
    shown: Option<NativeView>,
    view: WebView,
    /// Beside the window, for Claude.
    parked: bool,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Area {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

unsafe impl Encode for Area {
    const ENCODING: Encoding = Encoding::Struct("CGRect", &[Encoding::Struct("CGPoint", &[f64::ENCODING, f64::ENCODING]), Encoding::Struct("CGSize", &[f64::ENCODING, f64::ENCODING])]);
}

/// "localhost:3000" → "http://localhost:3000", "example.com" → "https://example.com".
pub fn normalize(typed: &str) -> Result<String, String> {
    let s = typed.trim();
    let local = ["localhost", "127.", "0.0.0.0", "["].iter().any(|p| s.starts_with(p));
    match s.split_once("://") {
        _ if s.is_empty() || s.contains(char::is_whitespace) => Err(tr(format!("Invalid address: {s}"), format!("Adresse invalide : {s}"))),
        Some(("http" | "https", rest)) if !rest.is_empty() => Ok(s.into()),
        Some((other, _)) => Err(tr(format!("Unsupported address: {other}"), format!("Adresse non prise en charge : {other}"))),
        None if s.contains(':') && !local && !s.rsplit(':').next().is_some_and(|p| p.starts_with(|c: char| c.is_ascii_digit())) => Err(tr(format!("Invalid address: {s}"), format!("Adresse invalide : {s}"))),
        None => Ok(format!("{}://{s}", if local { "http" } else { "https" })),
    }
}

impl Web {
    /// A tab of the browser of the folder `key`.
    pub fn open(key: &str, tab: u64, url: &str, window: &Window, tx: UnboundedSender<UiEvent>) -> Result<Self, String> {
        let (other, titled) = (tx.clone(), tx.clone());
        let (key, key2, key3) = (key.to_string(), key.to_string(), key.to_string());
        let builder = WebViewBuilder::new()
            .with_initialization_script(include_str!("page-start.js"))
            .with_navigation_handler(|url| ["http://", "https://", "about:", "blob:", "data:"].iter().any(|s| url.starts_with(s)))
            .with_on_page_load_handler(move |ev, url| {
                let _ = tx.send(UiEvent::Browser { key: key.clone(), tab, url, loading: matches!(ev, PageLoadEvent::Started) });
            })
            .with_document_title_changed_handler(move |title| {
                let _ = titled.send(UiEvent::BrowserTitle { key: key3.clone(), tab, title });
            })
            // What asks for a new window gets a tab.
            .with_new_window_req_handler(move |url, _| {
                let _ = other.send(UiEvent::BrowserGo { key: key2.clone(), tab, url });
                NewWindowResponse::Deny
            });
        Self::build(builder, url, window)
    }

    /// A local file. Its links to the web open in the user's browser.
    pub fn file(url: &str, window: &Window) -> Result<Self, String> {
        let out = |url: &str| {
            if url.starts_with("http") {
                let _ = std::process::Command::new("/usr/bin/open").arg(url).spawn();
            }
        };
        let builder = WebViewBuilder::new()
            .with_navigation_handler(move |url| {
                let inside = !url.starts_with("http");
                if !inside {
                    out(&url);
                }
                inside
            })
            .with_new_window_req_handler(move |url, _| {
                out(&url);
                NewWindowResponse::Deny
            });
        Self::build(builder, url, window)
    }

    fn build(builder: WebViewBuilder, url: &str, window: &Window) -> Result<Self, String> {
        let view = builder.with_url(url).with_focused(false).build_as_child(window).map_err(|e| e.to_string())?;
        let web = Self { shown: None, view, parked: false };
        web.leave();
        Ok(web)
    }

    fn native(&self) -> *const AnyObject {
        let web = self.view.webview();
        (&*web as *const wry::WryWebView).cast()
    }

    /// Out of the window: it stops drawing.
    fn leave(&self) {
        let _: () = unsafe { msg_send![self.native(), removeFromSuperview] };
    }

    /// The page as an element, once `show` has been called.
    pub fn shown(&self) -> Option<NativeView> {
        self.shown.clone()
    }

    /// Gives the page to the kit, which shows it wherever it is painted, and hides it otherwise.
    pub fn show(&mut self, window: &mut Window, cx: &mut App) {
        if self.shown.is_some() {
            return;
        }
        self.leave();
        self.parked = false;
        // SAFETY: a live view, that has just left its parent, on the main thread.
        self.shown = NonNull::new(self.native().cast_mut().cast()).and_then(|v| unsafe { NativeView::new(v, window, cx) }.ok());
    }

    /// Out of sight but still drawing: the picture of a hidden page would be blank.
    pub fn park(&mut self, window: &Window) {
        let Ok(RawWindowHandle::AppKit(h)) = HasWindowHandle::window_handle(window).map(|h| h.as_raw()) else { return };
        if self.parked {
            return;
        }
        let was = self.frame();
        self.shown = None;
        let (width, height) = if was.width > 50. { (was.width, was.height) } else { (900., 700.) };
        unsafe {
            let front: *mut AnyObject = h.ns_view.as_ptr().cast();
            let holder: *mut AnyObject = msg_send![front, superview];
            let _: () = msg_send![self.native(), setFrame: Area { x: -20000., y: 0., width, height }];
            let _: () = msg_send![holder, addSubview: self.native()];
        }
        self.parked = true;
    }

    /// No longer needed beside the window.
    fn unpark(&mut self) {
        if std::mem::take(&mut self.parked) {
            self.leave();
        }
    }

    fn frame(&self) -> Area {
        unsafe { msg_send![self.native(), frame] }
    }

    /// Width on screen, in points.
    pub fn width(&self) -> f64 {
        self.frame().width
    }

    /// Where the page goes in this frame. `here`: on screen. `held`: Claude works in it.
    pub fn tend(&mut self, here: bool, held: bool, window: &mut Window, cx: &mut App) {
        match (here, held) {
            (true, _) => self.show(window, cx),
            (_, true) => self.park(window),
            _ => self.unpark(),
        }
    }

    pub fn go(&self, url: &str) {
        let _ = self.view.load_url(url);
    }

    pub fn back(&self) {
        let _ = self.view.go_back();
    }

    pub fn reload(&self) {
        let _ = self.view.reload();
    }

    /// Runs `page.js` on the page; `done` gets its text, or what went wrong.
    pub fn act(&self, args: &serde_json::Value, done: impl Fn(Result<String, String>) + Send + 'static) {
        // The value of a promise doesn't come back: it is left on the page, and read again.
        let js = format!("window.__bhOut = null; ({})({args}).then((r) => (window.__bhOut = r)); true", include_str!("page.js").trim_end());
        if self.view.evaluate_script(&js).is_err() {
            done(Err("The page is not available.".into()));
            return;
        }
        done(Ok(String::new()));
    }

    /// What `act` left, once there: `None` while it works.
    pub fn outcome(&self, done: impl Fn(Option<Result<String, String>>) + Send + 'static) {
        let read = move |json: String| {
            let v: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
            done(match (v["text"].as_str(), v["error"].as_str()) {
                (Some(t), _) => Some(Ok(t.into())),
                (_, Some(e)) => Some(Err(e.into())),
                _ => None,
            });
        };
        let _ = self.view.evaluate_script_with_callback("window.__bhOut", read);
    }

    pub fn loaded(&self, done: impl Fn(bool) + Send + 'static) {
        let _ = self.view.evaluate_script_with_callback("document.readyState === 'complete' && location.href !== 'about:blank'", move |v| done(v == "true"));
    }

    /// What is on screen as a JPEG at most `width` pixels wide, with its size.
    pub fn picture(&self, width: f64, done: impl Fn(Option<(Vec<u8>, f64, f64)>) + 'static) {
        let web = self.native();
        unsafe {
            let host: *mut AnyObject = msg_send![web, window];
            let scale: f64 = if host.is_null() { 2. } else { msg_send![host, backingScaleFactor] };
            let conf: *mut AnyObject = msg_send![class!(WKSnapshotConfiguration), new];
            let number: *mut AnyObject = msg_send![class!(NSNumber), numberWithDouble: width / scale];
            let _: () = msg_send![conf, setSnapshotWidth: number];
            let block = RcBlock::new(move |image: *mut AnyObject, _: *mut AnyObject| done(jpeg(image)));
            let _: () = msg_send![web, takeSnapshotWithConfiguration: conf, completionHandler: &*block];
            let _: () = msg_send![conf, release];
        }
    }

}

/// An `NSImage` as JPEG bytes, with its size in pixels.
unsafe fn jpeg(image: *mut AnyObject) -> Option<(Vec<u8>, f64, f64)> {
    unsafe {
        if image.is_null() {
            return None;
        }
        let tiff: *mut AnyObject = msg_send![image, TIFFRepresentation];
        let map: *mut AnyObject = msg_send![class!(NSBitmapImageRep), imageRepWithData: tiff];
        if map.is_null() {
            return None;
        }
        let (w, h): (isize, isize) = (msg_send![map, pixelsWide], msg_send![map, pixelsHigh]);
        let none: *mut AnyObject = msg_send![class!(NSDictionary), dictionary];
        const JPEG: usize = 3;
        let data: *mut AnyObject = msg_send![map, representationUsingType: JPEG, properties: none];
        if data.is_null() {
            return None;
        }
        let (bytes, len): (*const std::ffi::c_void, usize) = (msg_send![data, bytes], msg_send![data, length]);
        Some((std::slice::from_raw_parts(bytes.cast::<u8>(), len).to_vec(), w as f64, h as f64))
    }
}

#[cfg(test)]
mod tests {
    use super::normalize;

    #[test]
    fn addresses() {
        assert_eq!(normalize("localhost:5173").unwrap(), "http://localhost:5173");
        assert_eq!(normalize(" example.com ").unwrap(), "https://example.com");
        assert_eq!(normalize("http://127.0.0.1:8080/a").unwrap(), "http://127.0.0.1:8080/a");
        assert!(normalize("file:///etc/passwd").is_err());
        assert!(normalize("javascript:alert(1)").is_err());
        assert!(normalize("two words").is_err());
    }
}
