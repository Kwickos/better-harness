//! Small movements: things come in from close by, sides slide, chevrons turn. Short, and never in
//! the way: nothing waits for an animation to end.

use crate::view::icon;
use gpui_kit::*;
use std::time::{Duration, Instant};

/// Quick to answer, no bounce.
pub const SPRING: SpringConfig = SpringConfig::new(420., 41., 1.);
/// A side stays drawn this long after it closes, while it slides away.
pub const SLIDE: Duration = Duration::from_millis(320);

fn ease_out(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

/// Fades in over a few pixels. `dy` > 0 comes from below.
/// Leaves the position of `el` alone: a layer that is `absolute` must stay so, or it takes no room.
pub fn enter(el: Div, id: impl Into<ElementId>, dy: f32) -> AnyElement {
    el.with_animation(id, Animation::new(Duration::from_millis(200)).with_easing(ease_out), move |d, t| d.opacity(t).top(px(dy * (1. - t)))).into_any_element()
}

/// Same, only if it just happened: a row scrolled back into view doesn't play again.
pub fn enter_if(el: Div, since: Option<Instant>, id: impl Into<ElementId>, dy: f32) -> AnyElement {
    match since {
        Some(at) if at.elapsed() < Duration::from_millis(400) => enter(el, id, dy),
        _ => el.into_any_element(),
    }
}

/// A chevron that points right, and turns down when open.
pub fn chevron(id: impl Into<ElementId>, open: bool, size: f32, color: Hsla) -> impl IntoElement {
    icon("chevron-right", size, color).with_spring(id, SpringAnimation::new(SPRING).to(if open { 0.25f32 } else { 0. }).with_epsilon(0.002), |s, turn| s.with_transformation(Transformation::rotate(percentage(turn.clamp(0., 1.)))))
}

/// Takes `width` when open, nothing when closed, and slides in between. The content keeps its
/// width: it is uncovered, not squeezed.
pub fn slide(id: &'static str, open: bool, animate: bool, width: Pixels, content: impl IntoElement) -> AnyElement {
    let spring = SpringAnimation::new(SPRING).to(if open { 1.0f32 } else { 0. }).with_epsilon(0.002);
    let spring = if animate && open { spring.from(0.) } else { spring };
    div().flex_none().h_full().overflow_hidden().child(div().w(width).h_full().child(content)).with_spring(id, spring, move |d, t| { let t = t.clamp(0., 1.); d.w(width * t).opacity(t) }).into_any_element()
}
