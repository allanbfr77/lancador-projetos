//! Ícone na bandeja do sistema.

use crate::{lock, show_window, toggle_quick, AppState};
use tauri::menu::{IsMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

const TRAY_ID: &str = "principal";

fn build_menu(app: &AppHandle, running: usize) -> tauri::Result<Menu<Wry>> {
    let st = app.state::<AppState>();
    let (profiles, hotkey) = {
        let c = lock(&st.config);
        (c.profiles.clone(), c.settings.hotkey.clone())
    };
    let show = MenuItem::with_id(app, "show", "Abrir Lançador", true, None::<&str>)?;
    let quick = MenuItem::with_id(app, "quick", format!("Busca rápida   {hotkey}"), true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let profile_items: Vec<MenuItem<Wry>> = profiles
        .iter()
        .map(|p| MenuItem::with_id(app, format!("profile:{}", p.id), &p.name, true, None::<&str>))
        .collect::<tauri::Result<_>>()?;
    let refs: Vec<&dyn IsMenuItem<Wry>> = profile_items.iter().map(|i| i as &dyn IsMenuItem<Wry>).collect();
    let sub = Submenu::with_id_and_items(app, "profiles", "Abrir perfil", !profiles.is_empty(), &refs)?;
    let stop_label = match running {
        0 => "Nada rodando".to_string(),
        1 => "Parar tudo (1 rodando)".to_string(),
        n => format!("Parar tudo ({n} rodando)"),
    };
    let stop = MenuItem::with_id(app, "stop_all", stop_label, running > 0, None::<&str>)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Sair", true, None::<&str>)?;
    Menu::with_items(app, &[&show, &quick, &sep1, &sub, &stop, &sep2, &quit])
}

fn tooltip(running: usize) -> String {
    match running {
        0 => "Lançador de projetos".into(),
        1 => "Lançador de projetos · 1 rodando".into(),
        n => format!("Lançador de projetos · {n} rodando"),
    }
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    let menu = build_menu(app, 0)?;
    let mut b = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(tooltip(0))
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, ev| {
            let id = ev.id().as_ref().to_string();
            match id.as_str() {
                "show" => show_window(app, "main"),
                "quick" => toggle_quick(app),
                "quit" => app.exit(0),
                "stop_all" => {
                    let a = app.clone();
                    std::thread::spawn(move || {
                        crate::stop_where(&a, |_| true);
                        refresh(&a, true);
                    });
                }
                _ => {
                    if let Some(pid) = id.strip_prefix("profile:") {
                        let st = app.state::<AppState>();
                        if let Err(e) = crate::launch_profile_inner(app, &st, pid) {
                            *lock(&st.warning) = Some(e);
                            crate::notify(app);
                            show_window(app, "main");
                        }
                    }
                }
            }
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                show_window(tray.app_handle(), "main");
            }
        });
    if let Some(icon) = app.default_window_icon() {
        b = b.icon(icon.clone());
    }
    b.build(app)?;
    Ok(())
}

/// Atualiza o menu e a dica quando o número de projetos rodando ou os perfis mudam.
pub fn update(app: &AppHandle, running: usize) {
    let st = app.state::<AppState>();
    let sig = {
        let c = lock(&st.config);
        let names: Vec<String> = c.profiles.iter().map(|p| format!("{}={}", p.id, p.name)).collect();
        format!("{running}|{}|{}", names.join(","), c.settings.hotkey)
    };
    {
        let mut last = lock(&st.tray_sig);
        if *last == sig {
            return;
        }
        *last = sig;
    }
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        if let Ok(menu) = build_menu(app, running) {
            let _ = tray.set_menu(Some(menu));
        }
        let _ = tray.set_tooltip(Some(tooltip(running)));
    }
}

/// Lê o que está rodando e atualiza a bandeja.
pub fn refresh(app: &AppHandle, force: bool) {
    if force {
        lock(&app.state::<AppState>().tray_sig).clear();
    }
    let st = app.state::<AppState>();
    let n = crate::running_inner(&st).1.iter().filter(|r| r.is_running()).count();
    update(app, n);
}

/// Com a janela escondida, a interface não consulta; a bandeja se atualiza sozinha.
pub fn start_background(app: AppHandle) {
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(8));
        let hidden = app.get_webview_window("main").map(|w| !w.is_visible().unwrap_or(true)).unwrap_or(true);
        if hidden {
            refresh(&app, false);
        }
    });
}
