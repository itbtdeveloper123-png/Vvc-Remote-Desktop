#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod autostart;
mod capture;
mod input;
mod relay;
mod store;
mod updater;
mod web_api;

use std::net::SocketAddr;
use std::sync::mpsc;

use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::window::{Icon as WindowIcon, WindowBuilder};
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{
    Icon as TrayIconImage, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent,
};
use wry::WebViewBuilder;

use crate::relay::AppRuntime;
use crate::store::load_data;
use crate::web_api::build_router;

const ICON_PNG: &[u8] = include_bytes!("../../assets/icon.png");

fn load_icon_rgba() -> Option<(Vec<u8>, u32, u32)> {
    let img = image::load_from_memory_with_format(ICON_PNG, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    let (w, h) = img.dimensions();
    Some((img.into_raw(), w, h))
}

fn main() {
    let (port_tx, port_rx) = mpsc::channel::<u16>();

    // Background Tokio runtime: local axum API + Home VPS relay client
    std::thread::Builder::new()
        .name("vvc-backend".to_string())
        .spawn(move || {
            let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .expect("Failed to create tokio runtime");

            rt.block_on(async move {
                let data = load_data();
                let app_rt = AppRuntime::start(data);
                let router = build_router(app_rt);

                let addr = SocketAddr::from(([127, 0, 0, 1], 0));
                let listener = tokio::net::TcpListener::bind(addr)
                    .await
                    .expect("Failed to bind local UI server");
                let port = listener.local_addr().expect("local_addr").port();
                let _ = port_tx.send(port);

                let _ = axum::serve(listener, router).await;
            });
        })
        .expect("Failed to spawn backend thread");

    let port = port_rx.recv().expect("Failed to start local server");
    let url = format!("http://127.0.0.1:{port}/");

    let start_hidden = std::env::args().any(|a| a == "--background" || a == "--minimized");

    let event_loop = EventLoop::new();
    let icon_rgba = load_icon_rgba();

    let mut win_builder = WindowBuilder::new()
        .with_title("Vvc Remote")
        .with_inner_size(LogicalSize::new(1120.0, 720.0))
        .with_min_inner_size(LogicalSize::new(860.0, 560.0))
        .with_visible(!start_hidden);

    if let Some((ref rgba, w, h)) = icon_rgba {
        if let Ok(win_icon) = WindowIcon::from_rgba(rgba.clone(), w, h) {
            win_builder = win_builder.with_window_icon(Some(win_icon));
        }
    }

    let window = win_builder.build(&event_loop).expect("Failed to create window");

    // Native Windows System Tray icon (from clean PNG bytes)
    let menu = Menu::new();
    let show_item = MenuItem::new("Show Vvc Remote", true, None);
    let exit_item = MenuItem::new("Exit", true, None);
    let show_id = show_item.id().clone();
    let exit_id = exit_item.id().clone();
    let _ = menu.append(&show_item);
    let _ = menu.append(&exit_item);

    let _tray = icon_rgba.and_then(|(rgba, w, h)| {
        let tray_img = TrayIconImage::from_rgba(rgba, w, h).ok()?;
        TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Vvc Remote")
            .with_icon(tray_img)
            .build()
            .ok()
    });

    // Embed exact original React UI inside native Edge WebView2
    let _webview = WebViewBuilder::new()
        .with_url(&url)
        .with_background_color((7, 9, 14, 255))
        .build(&window)
        .expect("Failed to create WebView2 view");

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == show_id {
                window.set_visible(true);
                window.set_minimized(false);
                window.set_focus();
            } else if ev.id == exit_id {
                *control_flow = ControlFlow::Exit;
            }
        }

        while let Ok(ev) = TrayIconEvent::receiver().try_recv() {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = ev
            {
                window.set_visible(true);
                window.set_minimized(false);
                window.set_focus();
            }
        }

        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            // Hide to System Tray so background remote host stays online 24/7.
            // Use Tray -> Exit to fully quit.
            window.set_visible(false);
        }
    });
}
