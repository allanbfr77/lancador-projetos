mod config;
mod git;
mod launch;
mod projects;

use config::{Config, ProjectMeta, Settings};
use projects::Project;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

pub struct AppState {
    config_path: PathBuf,
    config: Mutex<Config>,
    projects: Mutex<Vec<Project>>,
    warning: Mutex<Option<String>>,
    quick_shown: Mutex<std::time::Instant>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Snapshot {
    config: Config,
    projects: Vec<Project>,
    config_path: String,
    warning: Option<String>,
    platform: &'static str,
}

type Res<T> = Result<T, String>;

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn snapshot(state: &AppState) -> Snapshot {
    Snapshot {
        config: lock(&state.config).clone(),
        projects: lock(&state.projects).clone(),
        config_path: state.config_path.display().to_string(),
        warning: lock(&state.warning).clone(),
        platform: if cfg!(windows) { "windows" } else { "other" },
    }
}

fn notify(app: &AppHandle) {
    let _ = app.emit("state-changed", ());
}

/// Altera a config, grava no disco e avisa as janelas.
fn mutate<F: FnOnce(&mut Config) -> Res<()>>(app: &AppHandle, state: &AppState, f: F) -> Res<()> {
    {
        let mut c = lock(&state.config);
        let mut next = c.clone();
        f(&mut next)?;
        config::normalize(&mut next);
        config::save(&state.config_path, &next)?;
        *c = next;
    }
    notify(app);
    Ok(())
}

fn rescan_inner(state: &AppState) {
    let cfg = lock(&state.config).clone();
    let list = projects::collect(&cfg);
    *lock(&state.projects) = list;
}

#[tauri::command]
fn get_state(state: State<AppState>) -> Snapshot {
    snapshot(&state)
}

#[tauri::command]
fn dismiss_warning(app: AppHandle, state: State<AppState>) {
    *lock(&state.warning) = None;
    notify(&app);
}

#[tauri::command]
async fn rescan(app: AppHandle) -> Res<()> {
    let a = app.clone();
    tauri::async_runtime::spawn_blocking(move || rescan_inner(&a.state::<AppState>()))
        .await
        .map_err(|e| e.to_string())?;
    notify(&app);
    Ok(())
}

async fn mutate_and_rescan<F>(app: AppHandle, f: F) -> Res<()>
where
    F: FnOnce(&mut Config) -> Res<()>,
{
    mutate(&app, &app.state::<AppState>(), f)?;
    rescan(app).await
}

#[tauri::command]
async fn add_root(app: AppHandle, path: String) -> Res<()> {
    if !Path::new(&path).is_dir() {
        return Err("Pasta não encontrada.".into());
    }
    mutate_and_rescan(app, |c| {
        c.roots.push(path);
        Ok(())
    })
    .await
}

#[tauri::command]
async fn remove_root(app: AppHandle, path: String) -> Res<()> {
    mutate_and_rescan(app, |c| {
        c.roots.retain(|r| !config::same_path(r, &path));
        Ok(())
    })
    .await
}

#[tauri::command]
async fn set_scan_depth(app: AppHandle, depth: u32) -> Res<()> {
    mutate_and_rescan(app, |c| {
        c.scan_depth = depth;
        Ok(())
    })
    .await
}

#[tauri::command]
async fn add_project(app: AppHandle, path: String) -> Res<()> {
    if !Path::new(&path).is_dir() {
        return Err("Pasta não encontrada.".into());
    }
    mutate_and_rescan(app, |c| {
        c.hidden.retain(|h| !config::same_path(h, &path));
        if !c.manual.iter().any(|m| config::same_path(m, &path)) {
            c.manual.push(path);
        }
        Ok(())
    })
    .await
}

/// Tira o projeto da lista. Manuais saem da lista; os da varredura ficam escondidos.
/// Os dados salvos (notas, comandos) só são apagados se `forget` for verdadeiro.
#[tauri::command]
async fn remove_project(app: AppHandle, path: String, forget: bool) -> Res<()> {
    mutate_and_rescan(app, |c| {
        let was_manual = c.manual.iter().any(|m| config::same_path(m, &path));
        c.manual.retain(|m| !config::same_path(m, &path));
        let under_root = c.roots.iter().any(|r| config::path_key(&path).starts_with(&config::path_key(r)));
        if (!was_manual || under_root) && Path::new(&path).exists() {
            c.hidden.push(path.clone());
        }
        if forget {
            c.projects.retain(|k, _| !config::same_path(k, &path));
            c.recents.retain(|r| !config::same_path(&r.path, &path));
            for p in c.profiles.iter_mut() {
                p.items.retain(|i| !config::same_path(&i.project, &path));
            }
        }
        Ok(())
    })
    .await
}

/// Pasta movida: aponta os dados salvos para o novo lugar.
#[tauri::command]
async fn relink_project(app: AppHandle, old: String, new: String) -> Res<()> {
    if !Path::new(&new).is_dir() {
        return Err("Pasta não encontrada.".into());
    }
    mutate_and_rescan(app, |c| {
        if let Some(k) = config::find_meta_key(c, &old) {
            if let Some(m) = c.projects.remove(&k) {
                c.projects.insert(config::clean_path(&new), m);
            }
        }
        for m in c.manual.iter_mut() {
            if config::same_path(m, &old) {
                *m = new.clone();
            }
        }
        let new_in_root = c.roots.iter().any(|r| config::path_key(&new).starts_with(&config::path_key(r)));
        if !new_in_root && !c.manual.iter().any(|m| config::same_path(m, &new)) {
            c.manual.push(new.clone());
        }
        for r in c.recents.iter_mut() {
            if config::same_path(&r.path, &old) {
                r.path = new.clone();
            }
        }
        for p in c.profiles.iter_mut() {
            for i in p.items.iter_mut() {
                if config::same_path(&i.project, &old) {
                    i.project = new.clone();
                }
            }
        }
        Ok(())
    })
    .await
}

fn project_label(state: &AppState, path: &str) -> String {
    lock(&state.projects)
        .iter()
        .find(|p| config::same_path(&p.path, path))
        .map(|p| p.name.clone())
        .unwrap_or_else(|| {
            Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
        })
}

/// Abre o terminal na pasta; com `command`, já roda o comando.
#[tauri::command]
fn launch(app: AppHandle, state: State<AppState>, path: String, command: Option<String>, name: Option<String>) -> Res<Option<String>> {
    let settings = lock(&state.config).settings.clone();
    let label = project_label(&state, &path);
    let title = match name.as_deref().or(command.as_deref()) {
        Some(n) if !n.is_empty() => format!("{label} · {n}"),
        _ => label,
    };
    let tab = launch::Tab { dir: PathBuf::from(&path), command: command.clone().filter(|c| !c.trim().is_empty()), title };
    let warn = launch::open_tabs(&[tab], &settings, false)?;
    let _ = mutate(&app, &state, |c| {
        config::push_recent(c, &path, command);
        Ok(())
    });
    Ok(warn)
}

#[tauri::command]
fn open_editor(app: AppHandle, state: State<AppState>, path: String) -> Res<()> {
    let editor = lock(&state.config).settings.editor;
    launch::open_editor(Path::new(&path), editor)?;
    let _ = mutate(&app, &state, |c| {
        config::push_recent(c, &path, None);
        Ok(())
    });
    Ok(())
}

#[tauri::command]
fn open_explorer(path: String) -> Res<()> {
    launch::open_explorer(Path::new(&path))
}

#[tauri::command]
async fn git_info(paths: Vec<String>) -> Res<Vec<git::GitInfo>> {
    tauri::async_runtime::spawn_blocking(move || git::info_many(paths))
        .await
        .map_err(|e| e.to_string())
}

/// Grava os dados de um projeto (favorito, grupo, notas, comandos, nome).
#[tauri::command]
fn update_meta(app: AppHandle, state: State<AppState>, path: String, meta: ProjectMeta) -> Res<()> {
    let rename = meta.name.is_some();
    mutate(&app, &state, |c| {
        let key = config::find_meta_key(c, &path).unwrap_or_else(|| config::clean_path(&path));
        let mut meta = meta;
        meta.name = meta.name.filter(|n| !n.trim().is_empty());
        meta.group = meta.group.map(|g| g.trim().to_string()).filter(|g| !g.is_empty());
        meta.commands.retain(|c| !c.cmd.trim().is_empty());
        for cmd in meta.commands.iter_mut() {
            if cmd.name.trim().is_empty() {
                cmd.name = cmd.cmd.chars().take(24).collect();
            }
        }
        if let Some(g) = &meta.group {
            if !c.groups.contains(g) {
                c.groups.push(g.clone());
            }
        }
        if meta.is_empty() {
            c.projects.remove(&key);
        } else {
            c.projects.insert(key, meta);
        }
        Ok(())
    })?;
    if rename {
        rescan_inner(&state);
        notify(&app);
    }
    Ok(())
}

/// Ordem dos grupos; grupos removidos saem dos projetos.
#[tauri::command]
fn set_groups(app: AppHandle, state: State<AppState>, groups: Vec<String>, rename: Option<(String, String)>) -> Res<()> {
    mutate(&app, &state, |c| {
        if let Some((old, new)) = &rename {
            for m in c.projects.values_mut() {
                if m.group.as_deref() == Some(old.as_str()) {
                    m.group = Some(new.clone()).filter(|g| !g.trim().is_empty());
                }
            }
        }
        for m in c.projects.values_mut() {
            if m.group.as_ref().is_some_and(|g| !groups.contains(g)) {
                m.group = None;
            }
        }
        c.groups = groups;
        Ok(())
    })
}

#[tauri::command]
fn clear_recents(app: AppHandle, state: State<AppState>) -> Res<()> {
    mutate(&app, &state, |c| {
        c.recents.clear();
        Ok(())
    })
}

#[tauri::command]
fn save_settings(app: AppHandle, state: State<AppState>, settings: Settings) -> Res<()> {
    let old = lock(&state.config).settings.clone();
    if old.hotkey != settings.hotkey {
        register_hotkey(&app, &settings.hotkey).inspect_err(|_| {
            let _ = register_hotkey(&app, &old.hotkey);
        })?;
    }
    mutate(&app, &state, |c| {
        c.settings = settings;
        Ok(())
    })
}

#[tauri::command]
fn show_main(app: AppHandle) {
    show_window(&app, "main");
}

#[tauri::command]
fn hide_quick(app: AppHandle) {
    if let Some(w) = app.get_webview_window("quick") {
        let _ = w.hide();
    }
}

fn show_window(app: &AppHandle, label: &str) {
    if let Some(w) = app.get_webview_window(label) {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
}

fn toggle_quick(app: &AppHandle) {
    let Some(w) = app.get_webview_window("quick") else { return };
    if w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) {
        let _ = w.hide();
        return;
    }
    center_on_cursor_monitor(app, &w);
    *lock(&app.state::<AppState>().quick_shown) = std::time::Instant::now();
    let _ = w.show();
    let _ = w.set_focus();
    let _ = w.emit("quick-open", ());
}

/// Centraliza a busca no monitor onde está o mouse, um pouco acima do meio.
fn center_on_cursor_monitor(app: &AppHandle, w: &WebviewWindow) {
    let monitor = app
        .cursor_position()
        .ok()
        .and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten())
        .or_else(|| w.primary_monitor().ok().flatten());
    let (Some(m), Ok(size)) = (monitor, w.outer_size()) else {
        let _ = w.center();
        return;
    };
    let area = m.work_area();
    let x = area.position.x + (area.size.width as i32 - size.width as i32) / 2;
    let y = area.position.y + (area.size.height as i32 - size.height as i32) / 3;
    let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
}

fn register_hotkey(app: &AppHandle, hotkey: &str) -> Res<()> {
    let sc: Shortcut = hotkey
        .parse()
        .map_err(|_| format!("Atalho inválido: {hotkey}. Exemplo: Ctrl+Alt+Space"))?;
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    gs.on_shortcut(sc, |app, _sc, ev| {
        if ev.state() == ShortcutState::Pressed {
            toggle_quick(app);
        }
    })
    .map_err(|e| format!("Não foi possível usar o atalho {hotkey} (talvez outro programa já use): {e}"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let config_path = config::config_path();
    let loaded = config::load(&config_path);
    let state = AppState {
        config_path,
        config: Mutex::new(loaded.config),
        projects: Mutex::new(vec![]),
        warning: Mutex::new(loaded.warning),
        quick_shown: Mutex::new(std::time::Instant::now()),
    };

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_window(app, "main")))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(state)
        .setup(|app| {
            let handle = app.handle().clone();
            let st = app.state::<AppState>();
            rescan_inner(&st);
            let hotkey = lock(&st.config).settings.hotkey.clone();
            if let Err(e) = register_hotkey(&handle, &hotkey) {
                let mut w = lock(&st.warning);
                *w = Some(match w.take() {
                    Some(prev) => format!("{prev}\n{e}"),
                    None => e,
                });
            }
            if let Some(q) = app.get_webview_window("quick") {
                let q2 = q.clone();
                q.on_window_event(move |ev| {
                    if let tauri::WindowEvent::Focused(false) = ev {
                        // O foco oscila ao abrir (atalho global, troca de janela): só esconde
                        // se continuar sem foco um instante depois.
                        let q3 = q2.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_millis(180));
                            let st = q3.state::<AppState>();
                            let recent = lock(&st.quick_shown).elapsed() < std::time::Duration::from_millis(600);
                            if !recent && !q3.is_focused().unwrap_or(true) {
                                let _ = q3.hide();
                            }
                        });
                    }
                });
            }
            if let Some(main) = app.get_webview_window("main") {
                let h = handle.clone();
                main.on_window_event(move |ev| {
                    if let tauri::WindowEvent::CloseRequested { .. } = ev {
                        h.exit(0);
                    }
                });
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            dismiss_warning,
            rescan,
            add_root,
            remove_root,
            set_scan_depth,
            add_project,
            remove_project,
            relink_project,
            launch,
            open_editor,
            open_explorer,
            save_settings,
            git_info,
            update_meta,
            set_groups,
            clear_recents,
            show_main,
            hide_quick,
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o Lançador de projetos");
}
