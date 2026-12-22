//! A line of text that melts away at the edge instead of ending in "…". It fades itself rather
//! than being covered by a gradient: it works on glass, where there is no color to cover it with.

use gpui_kit::*;

const LENGTH: f32 = 34.;
const SLICES: usize = 12;

pub struct Fading {
    text: SharedString,
}

/// Size, weight and color come from the parent, like any text.
pub fn fading(text: impl Into<SharedString>) -> Fading {
    let text = text.into();
    // A title taken from a message can span lines: here it is one.
    let text = if text.contains(['\n', '\r']) { text.replace(['\n', '\r'], " ").into() } else { text };
    Fading { text }
}

/// What is left of a line `width` wide `at` this distance from its start: 1 before the fade, 0 at the edge.
fn left(at: f32, width: f32) -> f32 {
    let t = ((width - at) / LENGTH).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Element for Fading {
    type RequestLayoutState = (Pixels, Pixels, TextStyle);
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, Self::RequestLayoutState) {
        let style = window.text_style();
        let size = style.font_size.to_pixels(window.rem_size());
        let height = style.line_height_in_pixels(window.rem_size());
        let line = window.text_system().shape_line(self.text.clone(), size, &[style.to_run(self.text.len())], None);
        let mut layout = Style::default();
        layout.size = gpui_kit::size(line.width.ceil().into(), height.into());
        layout.max_size.width = relative(1.).into();
        layout.min_size.width = px(0.).into();
        layout.flex_shrink = 1.;
        (window.request_layout(layout, [], cx), (size, height, style))
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut Self::RequestLayoutState, _: &mut Window, _: &mut App) {}

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, state: &mut Self::RequestLayoutState, _: &mut (), window: &mut Window, cx: &mut App) {
        let (size, height, style) = state;
        let slice = |from: f32, to: f32, alpha: f32, window: &mut Window, cx: &mut App| {
            let mut run = style.to_run(self.text.len());
            run.color.a *= alpha;
            let line = window.text_system().shape_line(self.text.clone(), *size, &[run], None);
            let wide = line.width > bounds.size.width + px(1.);
            // Room above and below: accents and tails go past the line.
            let mask = Bounds::from_corners(point(bounds.left() + px(from), bounds.top() - px(3.)), point(bounds.left() + px(to), bounds.bottom() + px(3.)));
            if alpha > 0. {
                window.with_content_mask(Some(ContentMask { bounds: mask }), |window| {
                    let _ = line.paint(bounds.origin, *height, TextAlign::Left, None, window, cx);
                });
            }
            wide
        };
        let width = f32::from(bounds.size.width);
        let edge = (width - LENGTH).max(0.);
        if !slice(0., edge, 1., window, cx) {
            slice(edge, width + 2., 1., window, cx);
            return;
        }
        let step = (width - edge) / SLICES as f32;
        for i in 0..SLICES {
            let from = edge + step * i as f32;
            slice(from, from + step, left(from + step / 2., width), window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::left;

    #[test]
    fn fades_only_at_the_edge() {
        assert_eq!(left(0., 200.), 1.);
        assert_eq!(left(200., 200.), 0.);
        assert!(left(180., 200.) < left(170., 200.));
    }
}
