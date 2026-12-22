//! Room for a web page in the window. The kit shows the page beneath what we draw, so menus and
//! search lie over it, and gives it the clicks and keys that are meant for it.

use crate::ink::Ink;
use crate::web::Web;
use gpui_kit::*;
use std::cell::RefCell;
use std::rc::Rc;

/// Room left around a page, and its corners: they follow the panel's, that much further in.
const MARGIN: f32 = 8.;
const CORNER: f32 = 6.;

pub type Slot = Rc<RefCell<Option<Web>>>;

pub fn room(slot: &Slot, k: &Ink) -> AnyElement {
    let page = slot.borrow().as_ref().and_then(Web::shown);
    let mine = page.clone();
    div()
        .flex_1()
        .min_h_0()
        .w_full()
        .px(px(MARGIN))
        .pb(px(MARGIN))
        .child(
            div()
                .relative()
                .size_full()
                // A page keeps the keyboard until something else asks for it: a click on a button
                // doesn't, and Space would still scroll the page.
                .on_mouse_down_out(move |_, window, cx| {
                    if mine.as_ref().is_some_and(|p| p.focus_handle(cx).is_focused(window)) {
                        window.blur(cx);
                    }
                })
                .children(page)
                .child(corners([k.glass, k.panel])),
        )
        .into_any_element()
}

/// The kit cuts a page square: what is around it is painted again over its corners.
fn corners(colors: [Hsla; 2]) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |b, _, window, _| {
            let c = px(CORNER);
            // How far the handles of a curve reach to draw a quarter of a circle.
            let k = c * 0.4477;
            for color in colors {
                for (x, y, right, down) in [(b.left(), b.top(), 1., 1.), (b.right(), b.top(), -1., 1.), (b.right(), b.bottom(), -1., -1.), (b.left(), b.bottom(), 1., -1.)] {
                    let at = |dx: Pixels, dy: Pixels| point(x + dx * right, y + dy * down);
                    let mut path = PathBuilder::fill();
                    path.move_to(at(px(0.), px(0.)));
                    path.line_to(at(c, px(0.)));
                    path.cubic_bezier_to(at(px(0.), c), at(k, px(0.)), at(px(0.), k));
                    path.close();
                    if let Ok(path) = path.build() {
                        window.paint_path(path, color);
                    }
                }
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}
