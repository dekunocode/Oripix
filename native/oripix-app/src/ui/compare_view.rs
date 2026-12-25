use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use gpui::{
    Bounds, ContentMask, Corners, CursorStyle, MouseButton, Pixels, Point, RenderImage, ScrollDelta,
    SharedString, canvas, div, fill, point, prelude::*, px, quad, rgb, rgba, size,
};
use smallvec::smallvec;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareViewMode {
    Split = 0,
    SideBySide = 1,
    Diff = 2,
}

impl CompareViewMode {
    pub fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::SideBySide,
            2 => Self::Diff,
            _ => Self::Split,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BackdropMode {
    Checkerboard = 0,
    Light = 1,
    Dark = 2,
    GreenScreen = 3,
}

impl BackdropMode {
    pub fn from_index(idx: usize) -> Self {
        match idx {
            1 => Self::Light,
            2 => Self::Dark,
            3 => Self::GreenScreen,
            _ => Self::Checkerboard,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompareDragKind {
    None,
    Divider,
    Pan,
}

pub struct CompareCanvasState {
    pub split_ratio: f32,
    pub zoom_factor: f32,
    pub is_fit: bool,
    pub pan_x: f32,
    pub pan_y: f32,
    pub drag_kind: CompareDragKind,
    pub last_mouse: Option<Point<Pixels>>,
    pub last_bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl Default for CompareCanvasState {
    fn default() -> Self {
        Self {
            split_ratio: 0.5,
            zoom_factor: 1.0,
            is_fit: true,
            pan_x: 0.0,
            pan_y: 0.0,
            drag_kind: CompareDragKind::None,
            last_mouse: None,
            last_bounds: Rc::new(Cell::new(None)),
        }
    }
}

impl CompareCanvasState {
    pub fn reset_fit(&mut self) {
        self.is_fit = true;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
    }

    pub fn set_zoom(&mut self, factor: f32) {
        self.is_fit = false;
        self.zoom_factor = factor.clamp(0.1, 16.0);
    }

    pub fn effective_scale(&self, img_w: u32, img_h: u32, viewport_w: f32, viewport_h: f32) -> f32 {
        if !self.is_fit {
            return self.zoom_factor;
        }
        let avail_w = (viewport_w - 20.0).max(32.0);
        let avail_h = (viewport_h - 42.0).max(32.0);
        let sx = avail_w / (img_w.max(1) as f32);
        let sy = avail_h / (img_h.max(1) as f32);
        sx.min(sy).clamp(0.05, 8.0)
    }

    pub fn is_near_divider(&self, mouse_x: Pixels) -> bool {
        let Some(bounds) = self.last_bounds.get() else {
            return false;
        };
        let split_x = f32::from(bounds.origin.x) + f32::from(bounds.size.width) * self.split_ratio;
        (f32::from(mouse_x) - split_x).abs() <= 16.0
    }

    pub fn update_split_from_x(&mut self, mouse_x: Pixels) {
        if let Some(bounds) = self.last_bounds.get() {
            let w = f32::from(bounds.size.width).max(1.0);
            self.split_ratio = ((f32::from(mouse_x) - f32::from(bounds.origin.x)) / w).clamp(0.02, 0.98);
        }
    }

    pub fn handle_wheel(
        &mut self,
        delta: ScrollDelta,
        mouse_pos: Point<Pixels>,
        img_size: (u32, u32),
        mode: CompareViewMode,
    ) {
        let Some(bounds) = self.last_bounds.get() else {
            return;
        };
        let dy = match delta {
            ScrollDelta::Lines(pt) => pt.y,
            ScrollDelta::Pixels(pt) => f32::from(pt.y) / 24.0,
        };
        if dy.abs() < 0.001 {
            return;
        }

        let (vp_origin_x, vp_w) = if mode == CompareViewMode::SideBySide {
            let half = f32::from(bounds.size.width) * 0.5;
            if f32::from(mouse_pos.x) <= f32::from(bounds.origin.x) + half {
                (f32::from(bounds.origin.x), half)
            } else {
                (f32::from(bounds.origin.x) + half, half)
            }
        } else {
            (f32::from(bounds.origin.x), f32::from(bounds.size.width))
        };
        let vp_origin_y = f32::from(bounds.origin.y);
        let vp_h = f32::from(bounds.size.height);

        let old_scale = self.effective_scale(img_size.0, img_size.1, vp_w, vp_h);
        let step = if dy > 0.0 { 1.15 } else { 1.0 / 1.15 };
        let new_scale = (old_scale * step).clamp(0.1, 16.0);

        let center_x = vp_origin_x + vp_w * 0.5;
        let center_y = vp_origin_y + vp_h * 0.5;
        let from_cx = f32::from(mouse_pos.x) - center_x - self.pan_x;
        let from_cy = f32::from(mouse_pos.y) - center_y - self.pan_y;
        let ratio = new_scale / old_scale.max(0.001);
        self.pan_x = f32::from(mouse_pos.x) - center_x - from_cx * ratio;
        self.pan_y = f32::from(mouse_pos.y) - center_y - from_cy * ratio;
        self.is_fit = false;
        self.zoom_factor = new_scale;
    }
}

fn checkerboard_tile() -> Arc<RenderImage> {
    static TILE: OnceLock<Arc<RenderImage>> = OnceLock::new();
    Arc::clone(TILE.get_or_init(|| {
        const SIZE: u32 = 256;
        const CELL: u32 = 10;
        let mut bgra = Vec::with_capacity((SIZE * SIZE * 4) as usize);
        for y in 0..SIZE {
            for x in 0..SIZE {
                let dark = ((x / CELL) + (y / CELL)) % 2 == 1;
                let c = if dark { 200u8 } else { 232u8 };
                bgra.extend_from_slice(&[c, c, c, 255]);
            }
        }
        let img = image::RgbaImage::from_raw(SIZE, SIZE, bgra).expect("valid checkerboard");
        Arc::new(RenderImage::new(smallvec![image::Frame::new(img)]))
    }))
}

pub struct ComparePaintInput {
    pub before: Option<Arc<RenderImage>>,
    pub after: Option<Arc<RenderImage>>,
    pub diff: Option<Arc<RenderImage>>,
    pub img_size: (u32, u32),
    pub view_mode: CompareViewMode,
    pub backdrop: BackdropMode,
    pub split_ratio: f32,
    pub zoom_factor: f32,
    pub is_fit: bool,
    pub pan_x: f32,
    pub pan_y: f32,
    pub hold_original: bool,
    pub is_dragging_divider: bool,
    pub accent: gpui::Hsla,
    pub before_label: SharedString,
    pub after_label: SharedString,
    pub diff_banner: SharedString,
    pub original_overlay: SharedString,
    pub empty_message: SharedString,
    pub computing_text: Option<SharedString>,
}

fn compute_dest_bounds(
    viewport: Bounds<Pixels>,
    img_w: u32,
    img_h: u32,
    scale: f32,
    pan_x: f32,
    pan_y: f32,
    is_fit: bool,
) -> Bounds<Pixels> {
    let w = (img_w as f32) * scale;
    let h = (img_h as f32) * scale;
    let cx = f32::from(viewport.origin.x) + f32::from(viewport.size.width) * 0.5 + pan_x;
    let top_reserve = if is_fit { 28.0 } else { 0.0 };
    let usable_h = (f32::from(viewport.size.height) - top_reserve).max(1.0);
    let cy = f32::from(viewport.origin.y) + top_reserve + usable_h * 0.5 + pan_y;
    Bounds::new(point(px(cx - w * 0.5), px(cy - h * 0.5)), size(px(w), px(h)))
}

fn paint_backdrop(bounds: Bounds<Pixels>, mode: BackdropMode, window: &mut gpui::Window) {
    match mode {
        BackdropMode::Light => window.paint_quad(fill(bounds, rgb(0xf3f3f3))),
        BackdropMode::Dark => window.paint_quad(fill(bounds, rgb(0x191919))),
        BackdropMode::GreenScreen => window.paint_quad(fill(bounds, rgb(0x00c853))),
        BackdropMode::Checkerboard => {
            let tile = checkerboard_tile();
            let tile_px = 256.0f32;
            let start_x = f32::from(bounds.origin.x);
            let start_y = f32::from(bounds.origin.y);
            let end_x = f32::from(bounds.right());
            let end_y = f32::from(bounds.bottom());
            let mut y = start_y;
            while y < end_y {
                let mut x = start_x;
                while x < end_x {
                    let tile_rect = Bounds::new(point(px(x), px(y)), size(px(tile_px), px(tile_px)));
                    let _ = window.paint_image(
                        bounds,
                        tile_rect,
                        Corners::default(),
                        Arc::clone(&tile),
                        0,
                        false,
                    );
                    x += tile_px;
                }
                y += tile_px;
            }
        }
    }
}

pub fn render_compare_canvas<V: 'static>(
    input: ComparePaintInput,
    bounds_slot: Rc<Cell<Option<Bounds<Pixels>>>>,
    on_down: impl Fn(&mut V, &gpui::MouseDownEvent, &mut gpui::Window, &mut gpui::Context<V>) + 'static,
    on_wheel: impl Fn(&mut V, &gpui::ScrollEvent, &mut gpui::Window, &mut gpui::Context<V>) + 'static,
    cx: &mut gpui::Context<V>,
) -> impl IntoElement {
    let has_image = input.before.is_some();
    let mode = input.view_mode;
    let hold_original = input.hold_original;
    let before_label = input.before_label.clone();
    let after_label = input.after_label.clone();
    let diff_banner = input.diff_banner.clone();
    let original_overlay = input.original_overlay.clone();
    let empty_message = input.empty_message.clone();
    let computing_text = input.computing_text.clone();
    let is_dragging_divider = input.is_dragging_divider;
    let accent = input.accent;

    let bounds_prepaint = Rc::clone(&bounds_slot);

    div()
        .id("compare-canvas-host")
        .relative()
        .flex_1()
        .w_full()
        .h_full()
        .overflow_hidden()
        .cursor(if has_image {
            CursorStyle::OpenHand
        } else {
            CursorStyle::Arrow
        })
        .on_mouse_down(MouseButton::Left, cx.listener(on_down))
        .on_scroll(cx.listener(on_wheel))
        .child(
            canvas(
                move |bounds, _window, _cx| {
                    bounds_prepaint.set(Some(bounds));
                },
                move |bounds, (), window, _cx| {
                    window.with_content_mask(Some(ContentMask { bounds }), |window| {
                        paint_backdrop(bounds, input.backdrop, window);

                        let Some(before) = input.before.as_ref() else {
                            return;
                        };
                        let after = input.after.as_ref().unwrap_or(before);
                        let (img_w, img_h) = input.img_size;

                        let scale_for = |vp_w: f32, vp_h: f32| -> f32 {
                            if !input.is_fit {
                                return input.zoom_factor;
                            }
                            let avail_w = (vp_w - 20.0).max(32.0);
                            let avail_h = (vp_h - 42.0).max(32.0);
                            (avail_w / img_w.max(1) as f32)
                                .min(avail_h / img_h.max(1) as f32)
                                .clamp(0.05, 8.0)
                        };

                        if input.hold_original {
                            let vp_w = if input.view_mode == CompareViewMode::SideBySide {
                                f32::from(bounds.size.width) * 0.5
                            } else {
                                f32::from(bounds.size.width)
                            };
                            let scale = scale_for(vp_w, f32::from(bounds.size.height));
                            let dest = compute_dest_bounds(
                                bounds,
                                img_w,
                                img_h,
                                scale,
                                input.pan_x,
                                input.pan_y,
                                input.is_fit,
                            );
                            let _ = window.paint_image(
                                bounds,
                                dest,
                                Corners::default(),
                                Arc::clone(before),
                                0,
                                false,
                            );
                            return;
                        }

                        match input.view_mode {
                            CompareViewMode::Split => {
                                let bw = f32::from(bounds.size.width);
                                let bh = f32::from(bounds.size.height);
                                let scale = scale_for(bw, bh);
                                let dest = compute_dest_bounds(
                                    bounds,
                                    img_w,
                                    img_h,
                                    scale,
                                    input.pan_x,
                                    input.pan_y,
                                    input.is_fit,
                                );
                                let split_w = (bw * input.split_ratio).clamp(1.0, (bw - 1.0).max(1.0));
                                let split_x = f32::from(bounds.origin.x) + split_w;

                                let left_clip = Bounds::new(bounds.origin, size(px(split_w), bounds.size.height));
                                let right_clip = Bounds::new(
                                    point(px(split_x), bounds.origin.y),
                                    size(px((bw - split_w).max(0.0)), bounds.size.height),
                                );

                                let _ = window.paint_image(
                                    left_clip,
                                    dest,
                                    Corners::default(),
                                    Arc::clone(before),
                                    0,
                                    false,
                                );
                                let _ = window.paint_image(
                                    right_clip,
                                    dest,
                                    Corners::default(),
                                    Arc::clone(after),
                                    0,
                                    false,
                                );

                                // Vertical divider shadow + inner line
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(px(split_x - 1.5), bounds.origin.y),
                                        size(px(3.0), bounds.size.height),
                                    ),
                                    rgba(0x00000099),
                                ));
                                let line_color: gpui::Hsla = if is_dragging_divider {
                                    accent
                                } else {
                                    rgb(0xffffff).into()
                                };
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(px(split_x - 0.75), bounds.origin.y),
                                        size(px(1.5), bounds.size.height),
                                    ),
                                    line_color,
                                ));

                                // Center handle pill
                                let mid_y = f32::from(bounds.origin.y) + bh * 0.5;
                                let pill_bg: gpui::Hsla = if is_dragging_divider {
                                    accent
                                } else {
                                    rgba(0x141418cc).into()
                                };
                                window.paint_quad(quad(
                                    Bounds::new(
                                        point(px(split_x - 16.0), px(mid_y - 12.0)),
                                        size(px(32.0), px(24.0)),
                                    ),
                                    px(12.0),
                                    pill_bg,
                                    px(1.5),
                                    rgb(0xffffff),
                                    gpui::BorderStyle::Solid,
                                ));
                                // Two small vertical grip notches inside handle
                                for dx in [-4.0f32, 2.5f32] {
                                    window.paint_quad(fill(
                                        Bounds::new(
                                            point(px(split_x + dx), px(mid_y - 5.0)),
                                            size(px(1.5), px(10.0)),
                                        ),
                                        rgb(0xffffff),
                                    ));
                                }
                            }
                            CompareViewMode::SideBySide => {
                                let bw = f32::from(bounds.size.width);
                                let bh = f32::from(bounds.size.height);
                                let half_w = bw * 0.5;
                                let left_half =
                                    Bounds::new(bounds.origin, size(px(half_w), bounds.size.height));
                                let right_half = Bounds::new(
                                    point(px(f32::from(bounds.origin.x) + half_w), bounds.origin.y),
                                    size(px(bw - half_w), bounds.size.height),
                                );
                                let scale = scale_for(half_w, bh);
                                let dest_l = compute_dest_bounds(
                                    left_half,
                                    img_w,
                                    img_h,
                                    scale,
                                    input.pan_x,
                                    input.pan_y,
                                    input.is_fit,
                                );
                                let dest_r = compute_dest_bounds(
                                    right_half,
                                    img_w,
                                    img_h,
                                    scale,
                                    input.pan_x,
                                    input.pan_y,
                                    input.is_fit,
                                );

                                let _ = window.paint_image(
                                    left_half,
                                    dest_l,
                                    Corners::default(),
                                    Arc::clone(before),
                                    0,
                                    false,
                                );
                                let _ = window.paint_image(
                                    right_half,
                                    dest_r,
                                    Corners::default(),
                                    Arc::clone(after),
                                    0,
                                    false,
                                );
                                window.paint_quad(fill(
                                    Bounds::new(
                                        point(px(f32::from(bounds.origin.x) + half_w - 0.5), bounds.origin.y),
                                        size(px(1.0), bounds.size.height),
                                    ),
                                    rgba(0xffffff99),
                                ));
                            }
                            CompareViewMode::Diff => {
                                let target = input.diff.as_ref().unwrap_or(after);
                                let scale = scale_for(
                                    f32::from(bounds.size.width),
                                    f32::from(bounds.size.height),
                                );
                                let dest = compute_dest_bounds(
                                    bounds,
                                    img_w,
                                    img_h,
                                    scale,
                                    input.pan_x,
                                    input.pan_y,
                                    input.is_fit,
                                );
                                let _ = window.paint_image(
                                    bounds,
                                    dest,
                                    Corners::default(),
                                    Arc::clone(target),
                                    0,
                                    false,
                                );
                            }
                        }
                    });
                },
            )
            .w_full()
            .h_full(),
        )
        // Floating corner labels & empty/computing overlays
        .when(!has_image, |el| {
            el.child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(16.0))
                    .child(
                        div()
                            .px(px(14.0))
                            .py(px(8.0))
                            .rounded(px(8.0))
                            .bg(rgba(0x141418cc))
                            .text_size(px(12.0))
                            .text_color(rgb(0xe2e8f0))
                            .child(empty_message),
                    ),
            )
        })
        .when(has_image && hold_original, |el| {
            el.child(floating_pill(original_overlay).top(px(8.0)).left(px(8.0)))
        })
        .when(has_image && !hold_original && mode == CompareViewMode::Split, |el| {
            el.child(floating_pill(before_label.clone()).top(px(6.0)).left(px(6.0)))
                .child(floating_pill(after_label.clone()).top(px(6.0)).right(px(6.0)))
        })
        .when(has_image && !hold_original && mode == CompareViewMode::SideBySide, |el| {
            el.child(floating_pill(before_label).top(px(6.0)).left(px(6.0)))
                .child(floating_pill(after_label).top(px(6.0)).right(px(6.0)))
        })
        .when(has_image && !hold_original && mode == CompareViewMode::Diff, |el| {
            el.child(floating_pill(diff_banner).top(px(6.0)).left(px(6.0)))
        })
        .when_some(computing_text, |el, text| {
            el.child(
                div()
                    .absolute()
                    .bottom(px(8.0))
                    .right(px(8.0))
                    .px(px(10.0))
                    .py(px(5.0))
                    .rounded(px(10.0))
                    .bg(rgba(0x141418dd))
                    .text_size(px(11.0))
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(rgb(0xffffff))
                    .child(text),
            )
        })
}

fn floating_pill(text: SharedString) -> gpui::Div {
    div()
        .absolute()
        .px(px(8.0))
        .py(px(4.0))
        .rounded(px(6.0))
        .bg(rgba(0x141418cc))
        .text_size(px(11.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .text_color(rgb(0xffffff))
        .child(text)
}
