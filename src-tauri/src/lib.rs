mod autostart;
mod config;
mod ecosystem;
mod git;
mod launch;
mod projects;
mod running;
mod tray;

use config::{Config, Link, Profile, ProjectMeta, Settings};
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
    probe: Mutex<running::Probe>,
    tray_sig: Mutex<String>,
    /// Última análise do ecossistema e a lista de projetos que ela cobriu.
    eco: Mutex<Option<(String, ecosystem::Analysis)>>,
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
            c.links.retain(|l| !config::same_path(&l.from, &path) && !config::same_path(&l.to, &path));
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
        for l in c.links.iter_mut() {
            if config::same_path(&l.from, &old) {
                l.from = new.clone();
            }
            if config::same_path(&l.to, &old) {
                l.to = new.clone();
            }
        }
        Ok(())
    })
    .await
}

fn project_label(state: &AppState, path: &str) -> String {
    let projects = lock(&state.projects);
    if let Some(p) = projects.iter().find(|p| config::same_path(&p.path, path)) {
        return p.name.clone();
    }
    // Subpasta de um projeto: "Lyra / server"
    for p in projects.iter() {
        if let Some(part) = p.parts.iter().find(|x| config::same_path(&x.path, path)) {
            return format!("{} / {}", p.name, part.name);
        }
    }
    Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Abre o terminal na pasta; com `command`, já roda o comando.
#[tauri::command]
fn launch(
    app: AppHandle,
    state: State<AppState>,
    path: String,
    command: Option<String>,
    name: Option<String>,
    dir: Option<String>,
) -> Res<Option<String>> {
    let settings = lock(&state.config).settings.clone();
    let label = project_label(&state, &path);
    let title = match name.as_deref().or(command.as_deref()) {
        Some(n) if !n.is_empty() => format!("{label} · {n}"),
        _ => label,
    };
    let dir = dir.filter(|d| !d.trim().is_empty());
    let tab = launch::Tab {
        dir: PathBuf::from(dir.as_deref().unwrap_or(&path)),
        command: command.clone().filter(|c| !c.trim().is_empty()),
        title,
    };
    let warn = launch::open_tabs(&[tab], &settings, false)?;
    let _ = mutate(&app, &state, |c| {
        config::push_recent_in(c, &path, command, dir);
        Ok(())
    });
    Ok(warn)
}

/// Abre um arquivo no programa padrão (ex.: index.html no navegador).
#[tauri::command]
fn open_file(path: String) -> Res<()> {
    if !Path::new(&path).is_file() {
        return Err(format!("Arquivo não encontrado: {path}"));
    }
    launch::open_file(Path::new(&path))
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
async fn update_meta(app: AppHandle, path: String, meta: ProjectMeta) -> Res<()> {
    let state = app.state::<AppState>();
    let old_name = {
        let c = lock(&state.config);
        config::find_meta_key(&c, &path).and_then(|k| c.projects.get(&k).and_then(|m| m.name.clone()))
    };
    let rename = meta.name.as_ref().filter(|n| !n.trim().is_empty()) != old_name.as_ref();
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
        rescan(app.clone()).await?;
    }
    Ok(())
}

#[tauri::command]
fn clear_recents(app: AppHandle, state: State<AppState>) -> Res<()> {
    mutate(&app, &state, |c| {
        c.recents.clear();
        Ok(())
    })
}

fn running_inner(state: &AppState) -> (Vec<running::Proc>, Vec<running::Running>) {
    let paths: Vec<String> = lock(&state.projects).iter().filter(|p| p.exists).map(|p| p.path.clone()).collect();
    let (procs, ports) = lock(&state.probe).snapshot();
    let list = running::compute(&procs, &ports, &paths, std::process::id());
    (procs, list)
}

/// Projetos com processos rodando, terminais abertos e portas em escuta.
#[tauri::command]
async fn running_status(app: AppHandle) -> Res<Vec<running::Running>> {
    tauri::async_runtime::spawn_blocking(move || {
        let list = running_inner(&app.state::<AppState>()).1;
        update_tray(&app, list.iter().filter(|r| r.is_running()).count());
        list
    })
    .await
    .map_err(|e| e.to_string())
}

fn stop_where(app: &AppHandle, filter: impl Fn(&str) -> bool) -> usize {
    let state = app.state::<AppState>();
    let (procs, list) = running_inner(&state);
    let mut stopped = 0;
    for r in list.iter().filter(|r| r.is_running() && filter(&r.path)) {
        for pid in running::stop_roots(&procs, r) {
            running::kill_tree(pid, &procs);
        }
        stopped += 1;
    }
    stopped
}

#[tauri::command]
async fn stop_project(app: AppHandle, path: String) -> Res<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let n = stop_where(&app, |p| config::same_path(p, &path));
        if n == 0 { "Nada rodando neste projeto.".to_string() } else { "Parado.".to_string() }
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn stop_all(app: AppHandle) -> Res<String> {
    tauri::async_runtime::spawn_blocking(move || {
        let n = stop_where(&app, |_| true);
        match n {
            0 => "Nada rodando.".to_string(),
            1 => "1 projeto parado.".to_string(),
            n => format!("{n} projetos parados."),
        }
    })
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn save_profile(app: AppHandle, state: State<AppState>, profile: Profile) -> Res<String> {
    let mut profile = profile;
    if profile.name.trim().is_empty() {
        return Err("Dê um nome ao perfil.".into());
    }
    profile.items.retain(|i| !i.project.trim().is_empty());
    if profile.id.is_empty() {
        profile.id = format!("p{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0));
    }
    let id = profile.id.clone();
    mutate(&app, &state, |c| {
        match c.profiles.iter_mut().find(|p| p.id == profile.id) {
            Some(p) => *p = profile,
            None => c.profiles.push(profile),
        }
        Ok(())
    })?;
    Ok(id)
}

#[tauri::command]
fn delete_profile(app: AppHandle, state: State<AppState>, id: String) -> Res<()> {
    mutate(&app, &state, |c| {
        c.profiles.retain(|p| p.id != id);
        Ok(())
    })
}

/// Abre todos os terminais do perfil (no Windows Terminal, como abas de uma janela nova).
#[tauri::command]
fn launch_profile(app: AppHandle, state: State<AppState>, id: String) -> Res<Option<String>> {
    launch_profile_inner(&app, &state, &id)
}

fn launch_profile_inner(app: &AppHandle, state: &AppState, id: &str) -> Res<Option<String>> {
    let cfg = lock(&state.config).clone();
    let profile = cfg.profiles.iter().find(|p| p.id == id).ok_or("Perfil não encontrado.")?;
    let mut missing = vec![];
    let mut tabs = vec![];
    for item in &profile.items {
        if !Path::new(&item.project).is_dir() {
            missing.push(project_label(state, &item.project));
            continue;
        }
        let label = project_label(state, &item.project);
        let title = item.title.clone().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| {
            if item.command.trim().is_empty() { label.clone() } else { format!("{label} · {}", item.command) }
        });
        tabs.push(launch::Tab {
            dir: PathBuf::from(&item.project),
            command: Some(item.command.clone()).filter(|c| !c.trim().is_empty()),
            title,
        });
    }
    if tabs.is_empty() {
        return Err(if missing.is_empty() { "O perfil está vazio.".into() } else { format!("Pastas não encontradas: {}", missing.join(", ")) });
    }
    let warn = launch::open_tabs(&tabs, &cfg.settings, true)?;
    let _ = mutate(app, state, |c| {
        for t in tabs.iter().rev() {
            config::push_recent(c, &t.dir.display().to_string(), t.command.clone());
        }
        Ok(())
    });
    let mut msgs: Vec<String> = warn.into_iter().collect();
    if !missing.is_empty() {
        msgs.push(format!("Pulado (pasta não encontrada): {}", missing.join(", ")));
    }
    Ok(if msgs.is_empty() { None } else { Some(msgs.join("\n")) })
}

/// Analisa o ecossistema (manifestos, .env, código). Usa a última análise se a lista de projetos
/// não mudou, a não ser que `force` seja verdadeiro.
#[tauri::command]
async fn ecosystem_analyze(app: AppHandle, force: bool) -> Res<ecosystem::Analysis> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let projects = lock(&state.projects).clone();
        let sig: String = projects.iter().map(|p| format!("{}|{}|{}", p.path, p.exists, p.parts.len())).collect::<Vec<_>>().join(";");
        if !force {
            if let Some((s, a)) = lock(&state.eco).as_ref() {
                if *s == sig {
                    return a.clone();
                }
            }
        }
        let a = ecosystem::analyze(&projects);
        *lock(&state.eco) = Some((sig, a.clone()));
        a
    })
    .await
    .map_err(|e| e.to_string())
}

/// Confirma ou descarta uma conexão detectada (verdict vazio = volta a "não validada").
#[tauri::command]
fn review_link(app: AppHandle, state: State<AppState>, id: String, verdict: Option<String>) -> Res<()> {
    mutate(&app, &state, |c| {
        match verdict.as_deref() {
            Some(v @ ("confirmed" | "rejected")) => {
                c.link_reviews.insert(id, v.to_string());
            }
            None => {
                c.link_reviews.remove(&id);
            }
            Some(other) => return Err(format!("Revisão inválida: {other}")),
        }
        Ok(())
    })
}

#[tauri::command]
fn save_link(app: AppHandle, state: State<AppState>, link: Link) -> Res<String> {
    let mut link = link;
    if link.from.trim().is_empty() || link.to.trim().is_empty() {
        return Err("Escolha os dois projetos da conexão.".into());
    }
    if config::same_path(&link.from, &link.to) {
        return Err("A conexão precisa ligar dois projetos diferentes.".into());
    }
    if link.id.is_empty() {
        link.id = format!("l{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0));
    }
    if link.kind.trim().is_empty() {
        link.kind = "outro".into();
    }
    let id = link.id.clone();
    mutate(&app, &state, |c| {
        match c.links.iter_mut().find(|l| l.id == link.id) {
            Some(l) => *l = link,
            None => c.links.push(link),
        }
        Ok(())
    })?;
    Ok(id)
}

#[tauri::command]
fn delete_link(app: AppHandle, state: State<AppState>, id: String) -> Res<()> {
    mutate(&app, &state, |c| {
        c.links.retain(|l| l.id != id);
        Ok(())
    })
}

fn update_tray(app: &AppHandle, running: usize) {
    tray::update(app, running);
}

#[tauri::command]
fn save_settings(app: AppHandle, state: State<AppState>, settings: Settings) -> Res<()> {
    let old = lock(&state.config).settings.clone();
    if old.hotkey != settings.hotkey {
        register_hotkey(&app, &settings.hotkey).inspect_err(|_| {
            let _ = register_hotkey(&app, &old.hotkey);
        })?;
    }
    if old.start_with_windows != settings.start_with_windows {
        set_autostart(&app, settings.start_with_windows)?;
    }
    mutate(&app, &state, |c| {
        c.settings = settings;
        Ok(())
    })?;
    // Fora da thread principal: ler processos leva alguns milissegundos.
    let a = app.clone();
    std::thread::spawn(move || tray::refresh(&a, true));
    Ok(())
}

fn set_autostart(_app: &AppHandle, on: bool) -> Res<()> {
    autostart::set(on).map_err(|e| format!("Não foi possível alterar o início com o Windows: {e}"))
}

#[tauri::command]
fn export_config(state: State<AppState>, path: String) -> Res<()> {
    let c = lock(&state.config).clone();
    config::save(Path::new(&path), &c)
}

/// Troca a configuração pela de um arquivo (guarda uma cópia da atual antes).
#[tauri::command]
async fn import_config(app: AppHandle, path: String) -> Res<String> {
    let loaded = config::load(Path::new(&path));
    if let Some(w) = loaded.warning {
        return Err(format!("Arquivo inválido. {w}"));
    }
    if !Path::new(&path).is_file() {
        return Err("Arquivo não encontrado.".into());
    }
    let state = app.state::<AppState>();
    let backup = state.config_path.with_extension(format!("antes-de-importar-{}.json", config::now_secs()));
    let _ = std::fs::copy(&state.config_path, &backup);
    let mut next = loaded.config;
    let old = lock(&state.config).settings.clone();
    if old.hotkey != next.settings.hotkey {
        if let Err(e) = register_hotkey(&app, &next.settings.hotkey) {
            next.settings.hotkey = old.hotkey.clone();
            let _ = register_hotkey(&app, &old.hotkey);
            *lock(&state.warning) = Some(e);
        }
    }
    if old.start_with_windows != next.settings.start_with_windows {
        let _ = set_autostart(&app, next.settings.start_with_windows);
    }
    mutate(&app, &state, |c| {
        *c = next;
        Ok(())
    })?;
    rescan(app.clone()).await?;
    tray::refresh(&app, true);
    Ok(format!("Configuração importada. A anterior foi guardada em {}", backup.display()))
}

#[tauri::command]
fn open_config_folder(state: State<AppState>) -> Res<()> {
    let dir = state.config_path.parent().map(Path::to_path_buf).unwrap_or_default();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    launch::open_explorer(&dir)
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
        .map_err(|_| format!("Atalho inválido: {hotkey}. Exemplo: Ctrl+Alt+P"))?;
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    gs.on_shortcut(sc, |app, _sc, ev| {
        if ev.state() == ShortcutState::Pressed {
            toggle_quick(app);
        }
    })
    .map_err(|_| {
        format!("O atalho {} já é usado por outro programa. Escolha outro em Configurações → Atalho da busca rápida.", hotkey.replace("Space", "Espaço"))
    })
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
        probe: Mutex::new(running::Probe::new()),
        tray_sig: Mutex::new(String::new()),
        eco: Mutex::new(None),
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
            let mut result = register_hotkey(&handle, &hotkey);
            // O padrão antigo (Ctrl+Alt+Espaço) costuma estar ocupado: passa para o novo padrão.
            if result.is_err() && hotkey == config::OLD_DEFAULT_HOTKEY && register_hotkey(&handle, config::DEFAULT_HOTKEY).is_ok() {
                let _ = mutate(&handle, &st, |c| {
                    c.settings.hotkey = config::DEFAULT_HOTKEY.into();
                    Ok(())
                });
                result = Ok(());
            }
            if let Err(e) = result {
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
            if let Err(e) = tray::create(&handle) {
                eprintln!("bandeja indisponível: {e}");
            }
            tray::start_background(handle.clone());
            // Mantém o registro do "iniciar com o Windows" apontando para este executável.
            if lock(&st.config).settings.start_with_windows {
                let _ = set_autostart(&handle, true);
            }
            if let Some(main) = app.get_webview_window("main") {
                let h = handle.clone();
                let m2 = main.clone();
                main.on_window_event(move |ev| {
                    if let tauri::WindowEvent::CloseRequested { api, .. } = ev {
                        let to_tray = lock(&h.state::<AppState>().config).settings.close_to_tray
                            && h.tray_by_id("principal").is_some();
                        if to_tray {
                            api.prevent_close();
                            let _ = m2.hide();
                        } else {
                            h.exit(0);
                        }
                    }
                });
                // Iniciado com o Windows: fica só na bandeja.
                let minimized = std::env::args().any(|a| a == "--minimized");
                if !minimized {
                    let _ = main.show();
                    let _ = main.set_focus();
                }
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
            open_file,
            save_settings,
            git_info,
            update_meta,
            clear_recents,
            running_status,
            stop_project,
            stop_all,
            save_profile,
            delete_profile,
            launch_profile,
            export_config,
            import_config,
            open_config_folder,
            show_main,
            hide_quick,
            ecosystem_analyze,
            review_link,
            save_link,
            delete_link,
        ])
        .run(tauri::generate_context!())
        .expect("erro ao iniciar o Lançador de projetos");
}
