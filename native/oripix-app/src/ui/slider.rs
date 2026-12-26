use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    Bounds, CursorStyle, MouseButton, Pixels, canvas, div, prelude::*, px,
};

use crate::ui::theme::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliderId {
    TargetSsim2,
    TargetSizeKb,
    MaxColors,
    Dithering,
    OptimizationLevel,
    JpegQuality,
    WebPQuality,
    WebPMethod,
}

impl SliderId {
    pub fn range_and_step(self) -> (f64, f64, f64) {
        match self {
            Self::TargetSsim2 => (65.0, 95.0, 1.0),
            Self::TargetSizeKb => (50.0, 2000.0, 10.0),
            Self::MaxColors => (2.0, 256.0, 1.0),
            Self::Dithering => (0.0, 100.0, 5.0),
            Self::OptimizationLevel => (0.0, 6.0, 1.0),
            Self::JpegQuality => (10.0, 100.0, 1.0),
            Self::WebPQuality => (10.0, 100.0, 1.0),
            Self::WebPMethod => (0.0, 6.0, 1.0),
        }
    }

    pub fn value_from_x(self, x: Pixels, bounds: Bounds<Pixels>) -> f64 {
        let (min, max, step) = self.range_and_step();
        let w = f32::from(bounds.size.width).max(1.0);
        let rel = ((f32::from(x) - f32::from(bounds.origin.x)) / w).clamp(0.0, 1.0) as f64;
        let raw = min + rel * (max - min);
        let snapped = (raw / step).round() * step;
        snapped.clamp(min, max)
    }
}

pub fn render_slider_track(
    id: &'static str,
    slider_id: SliderId,
    value: f64,
    disabled: bool,
    theme: Theme,
    bounds_slot: Rc<Cell<Option<Bounds<Pixels>>>>,
    on_start: impl Fn(f64, &mut gpui::Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let (min, max, _) = slider_id.range_and_step();
    let ratio = ((value - min) / (max - min).max(1.0)).clamp(0.0, 1.0) as f32;
    let bounds_for_prepaint = Rc::clone(&bounds_slot);
    let bounds_for_down = Rc::clone(&bounds_slot);

    let fill_color = if disabled {
        theme.border_subtle
    } else {
        theme.accent
    };
    let track_bg = theme.border;
    let thumb_bg = if disabled {
        theme.border_subtle
    } else {
        theme.accent
    };
    let thumb_ring = theme.card_bg;

    div()
        .id(id)
        .relative()
        .w_full()
        .h(px(20.0))
        .flex()
        .items_center()
        .when(!disabled, |el| el.cursor(CursorStyle::PointingHand))
        .when(disabled, |el| el.opacity(0.5))
        .on_mouse_down(MouseButton::Left, move |ev, window, cx| {
            if disabled {
                return;
            }
            cx.stop_propagation();
            if let Some(b) = bounds_for_down.get() {
                let next_val = slider_id.value_from_x(ev.position.x, b);
                on_start(next_val, window, cx);
            }
        })
        .child(
            canvas(
                move |bounds, _window, _cx| {
                    bounds_for_prepaint.set(Some(bounds));
                },
                move |bounds, (), window, _cx| {
                    let cy = bounds.origin.y + bounds.size.height * 0.5;
                    let track_h = px(4.0);
                    let track_rect = Bounds::new(
                        gpui::point(bounds.origin.x, cy - track_h * 0.5),
                        gpui::size(bounds.size.width, track_h),
                    );
                    window.paint_quad(gpui::quad(
                        track_rect,
                        px(2.0),
                        track_bg,
                        px(0.0),
                        gpui::transparent_black(),
                        gpui::BorderStyle::Solid,
                    ));

                    let filled_w = bounds.size.width * ratio;
                    if filled_w > px(0.0) {
                        let fill_rect = Bounds::new(
                            gpui::point(bounds.origin.x, cy - track_h * 0.5),
                            gpui::size(filled_w, track_h),
                        );
                        window.paint_quad(gpui::quad(
                            fill_rect,
                            px(2.0),
                            fill_color,
                            px(0.0),
                            gpui::transparent_black(),
                            gpui::BorderStyle::Solid,
                        ));
                    }

                    let thumb_d = px(13.0);
                    let thumb_x = (bounds.origin.x + filled_w - thumb_d * 0.5)
                        .clamp(bounds.origin.x, bounds.right() - thumb_d);
                    let thumb_rect = Bounds::new(
                        gpui::point(thumb_x, cy - thumb_d * 0.5),
                        gpui::size(thumb_d, thumb_d),
                    );
                    window.paint_quad(gpui::quad(
                        thumb_rect,
                        px(999.0),
                        thumb_bg,
                        px(2.0),
                        thumb_ring,
                        gpui::BorderStyle::Solid,
                    ));
                },
            )
            .w_full()
            .h_full(),
        )
}
