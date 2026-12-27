#![cfg_attr(not(test), windows_subsystem = "windows")]

mod engine;
mod i18n;
mod presets;
mod sample_image;
mod sendto;
mod settings;
mod ui;
#[cfg(not(feature = "offline"))]
mod updater;
mod win32;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use gpui::{
    App, Bounds, TitlebarOptions, Window, WindowBounds, WindowOptions, prelude::*, px, size,
};
use gpui_platform::application;

use crate::i18n::Localizer;
use crate::settings::{MIN_WINDOW_HEIGHT, MIN_WINDOW_WIDTH, load_settings};
use crate::ui::app_view::{self, OripixView};
use crate::ui::command_palette;
use crate::ui::text_input;

pub(crate) fn capture_window_size(window: &Window) -> (f64, f64, bool) {
    let (b, maximized) = match window.window_bounds() {
        WindowBounds::Maximized(b) => (b, true),
        WindowBounds::Windowed(b) | WindowBounds::Fullscreen(b) => (b, false),
    };
    (f32::from(b.size.width) as f64, f32::from(b.size.height) as f64, maximized)
}

fn main() {
    #[cfg(not(feature = "offline"))]
    updater::cleanup_old_binary();

    let cli_paths: Vec<PathBuf> = std::env::args_os()
        .skip(1)
        .filter_map(|a| {
            let p = PathBuf::from(a);
            p.exists().then_some(p)
        })
        .collect();

    let initial_settings = load_settings();
    let initial_loc = Localizer::new(initial_settings.language);
    let initial_title = initial_loc.get("window.title").to_string();

    application().run(move |cx: &mut App| {
        text_input::register_key_bindings(cx);
        command_palette::register_key_bindings(cx);
        app_view::register_key_bindings(cx);

        let (work_w, work_h) = cx
            .displays()
            .into_iter()
            .next()
            .map(|d| {
                let b = d.bounds();
                (f32::from(b.size.width), f32::from(b.size.height))
            })
            .unwrap_or((1920.0, 1080.0));

        let (w, h) = initial_settings.resolved_window_size(work_w, work_h);
        let centered = Bounds::centered(None, size(px(w), px(h)), cx);
        let window_bounds = if initial_settings.window_maximized {
            WindowBounds::Maximized(centered)
        } else {
            WindowBounds::Windowed(centered)
        };

        let settings_for_view = initial_settings.clone();
        let cli_for_view = cli_paths.clone();

        cx.open_window(
            WindowOptions {
                window_bounds: Some(window_bounds),
                window_min_size: Some(size(px(MIN_WINDOW_WIDTH), px(MIN_WINDOW_HEIGHT))),
                titlebar: Some(TitlebarOptions {
                    title: Some(initial_title.into()),
                    ..Default::default()
                }),
                is_resizable: true,
                is_minimizable: true,
                ..Default::default()
            },
            move |window, cx| {
                if let Some(hwnd) = win32::extract_hwnd(window) {
                    win32::set_window_icon_from_resource(hwnd);
                }
                let view = cx.new(|cx| OripixView::new(window, cx, settings_for_view, cli_for_view));
                let view_for_close = view.clone();
                let close_prompt_open = Arc::new(AtomicBool::new(false));
                let force_close = Arc::new(AtomicBool::new(false));

                window.on_window_should_close(cx, move |window, cx| {
                    if force_close.load(Ordering::SeqCst) {
                        return true;
                    }
                    let (is_running, title, msg) = view_for_close.read_with(cx, |v, _| {
                        let loc = v.loc();
                        (
                            v.is_running,
                            loc.get("confirm.close_running_title").to_string(),
                            loc.get("confirm.close_running_message").to_string(),
                        )
                    });

                    if !is_running {
                        let (w, h, maximized) = capture_window_size(window);
                        view_for_close.update(cx, |v, _| v.shutdown_and_save(w, h, maximized));
                        return true;
                    }

                    // Running batch: async MessageBoxW on dedicated thread (gpui-windows-dev Pattern C)
                    if close_prompt_open.swap(true, Ordering::SeqCst) {
                        return false;
                    }
                    let rx = win32::confirm_dialog_async(win32::extract_hwnd(window), title, msg);
                    let prompt_flag = Arc::clone(&close_prompt_open);
                    let force_flag = Arc::clone(&force_close);
                    let view_handle = view_for_close.clone();

                    window
                        .spawn(cx, async move |cx| {
                            let confirmed = rx.recv().await.unwrap_or(false);
                            prompt_flag.store(false, Ordering::SeqCst);
                            if confirmed {
                                force_flag.store(true, Ordering::SeqCst);
                                let _ = cx.update(|window, cx| {
                                    let (w, h, maximized) = capture_window_size(window);
                                    view_handle.update(cx, |v, _| {
                                        v.cancel_running_batch();
                                        v.shutdown_and_save(w, h, maximized);
                                    });
                                    window.remove_window();
                                });
                            }
                        })
                        .detach();

                    false
                });

                view
            },
        )
        .detach_and_log_err(cx);

        cx.activate(true);
    });
}
