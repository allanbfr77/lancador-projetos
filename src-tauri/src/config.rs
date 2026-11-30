//! Configuração em um arquivo JSON simples.
//!
//! Local: `%APPDATA%\LancadorDeProjetos\config.json`. Se existir um `config.json`
//! ao lado do executável, ele é usado no lugar (modo portátil).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const CONFIG_VERSION: u32 = 1;
pub const MAX_RECENTS: usize = 12;
/// Ctrl+Alt+Espaço é usado pelo app do Claude no Windows.
pub const DEFAULT_HOTKEY: &str = "Ctrl+Alt+P";
pub const OLD_DEFAULT_HOTKEY: &str = "Ctrl+Alt+Space";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Config {
    pub version: u32,
    /// Pastas raiz varridas automaticamente.
    pub roots: Vec<String>,
    /// Profundidade máxima da varredura a partir de cada raiz.
    pub scan_depth: u32,
    /// Pastas adicionadas à mão.
    pub manual: Vec<String>,
    /// Pastas que a varredura encontrou mas o usuário escondeu.
    pub hidden: Vec<String>,
    /// Dados por projeto, chave = caminho da pasta.
    pub projects: BTreeMap<String, ProjectMeta>,
    pub groups: Vec<String>,
    pub profiles: Vec<Profile>,
    pub recents: Vec<Recent>,
    pub settings: Settings,
    /// Conexões criadas à mão no Ecossistema.
    pub links: Vec<Link>,
    /// Revisão das conexões detectadas: id da conexão → "confirmed" ou "rejected".
    pub link_reviews: BTreeMap<String, String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            version: CONFIG_VERSION,
            roots: vec![],
            scan_depth: 3,
            manual: vec![],
            hidden: vec![],
            projects: BTreeMap::new(),
            groups: vec![],
            profiles: vec![],
            recents: vec![],
            settings: Settings::default(),
            links: vec![],
            link_reviews: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ProjectMeta {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "is_false")]
    pub favorite: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub notes: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<CustomCommand>,
    /// URL fixa do localhost (quando a detecção de porta não basta).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Script escolhido como botão principal do cartão.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub main: Option<String>,
}

impl ProjectMeta {
    pub fn is_empty(&self) -> bool {
        self == &ProjectMeta::default()
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct CustomCommand {
    pub name: String,
    pub cmd: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub items: Vec<ProfileItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct ProfileItem {
    pub project: String,
    /// Comando a rodar; vazio = só abre o terminal na pasta.
    pub command: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

/// Conexão entre dois projetos informada pelo usuário (`from` usa/chama `to`).
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Link {
    pub id: String,
    pub from: String,
    pub to: String,
    /// api, dados, dependencia, evento, outro
    pub kind: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Recent {
    pub path: String,
    /// Segundos desde 1970.
    pub at: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// Subpasta onde o comando rodou.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dir: Option<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Terminal {
    /// Windows Terminal
    #[default]
    Wt,
    Powershell,
    Pwsh,
    Cmd,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Shell {
    #[default]
    Powershell,
    Pwsh,
    Cmd,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum Editor {
    Cursor,
    #[default]
    Code,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub terminal: Terminal,
    /// Shell usado dentro do Windows Terminal.
    pub shell: Shell,
    /// Windows Terminal: abre como nova aba na última janela (true) ou em janela nova.
    pub wt_reuse_window: bool,
    pub editor: Editor,
    pub hotkey: String,
    pub start_with_windows: bool,
    pub start_minimized: bool,
    pub close_to_tray: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            terminal: Terminal::Wt,
            shell: Shell::Powershell,
            wt_reuse_window: true,
            editor: Editor::Code,
            hotkey: DEFAULT_HOTKEY.into(),
            start_with_windows: false,
            start_minimized: false,
            close_to_tray: true,
        }
    }
}

/// Resultado da leitura: a config e um aviso, se houve problema.
pub struct Loaded {
    pub config: Config,
    pub warning: Option<String>,
}

pub fn config_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let portable = dir.join("config.json");
            if portable.is_file() {
                return portable;
            }
        }
    }
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("LancadorDeProjetos")
        .join("config.json")
}

pub fn load(path: &Path) -> Loaded {
    let text = match fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Loaded { config: Config::default(), warning: None }
        }
        Err(e) => {
            return Loaded {
                config: Config::default(),
                warning: Some(format!("Não foi possível ler a configuração ({e}). Usando padrões.")),
            }
        }
    };
    let text = text.trim_start_matches('\u{feff}');
    match serde_json::from_str::<Config>(text) {
        Ok(mut c) => {
            normalize(&mut c);
            Loaded { config: c, warning: None }
        }
        Err(e) => {
            // Guarda o arquivo com problema e começa do zero, sem perder nada.
            let backup = path.with_extension(format!("invalido-{}.json", now_secs()));
            let _ = fs::copy(path, &backup);
            Loaded {
                config: Config::default(),
                warning: Some(format!(
                    "A configuração tinha um erro ({e}). Uma cópia foi guardada em {} e o app começou com padrões.",
                    backup.display()
                )),
            }
        }
    }
}

/// Grava de forma atômica (arquivo temporário + renomear).
pub fn save(path: &Path, config: &Config) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("Não foi possível criar {}: {e}", dir.display()))?;
    }
    let json = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).map_err(|e| format!("Não foi possível gravar a configuração: {e}"))?;
    fs::rename(&tmp, path).map_err(|e| format!("Não foi possível gravar a configuração: {e}"))?;
    Ok(())
}

/// Limpa duplicatas e entradas vazias depois de ler ou importar.
pub fn normalize(c: &mut Config) {
    c.version = CONFIG_VERSION;
    c.scan_depth = c.scan_depth.clamp(1, 6);
    dedupe_paths(&mut c.roots);
    dedupe_paths(&mut c.manual);
    dedupe_paths(&mut c.hidden);
    c.projects.retain(|_, m| !m.is_empty());
    // Grupo sem nenhum projeto some sozinho.
    let used: Vec<String> = c.projects.values().filter_map(|m| m.group.clone()).collect();
    c.groups.retain(|g| !g.trim().is_empty() && used.contains(g));
    c.groups.dedup();
    for g in used {
        if !c.groups.contains(&g) {
            c.groups.push(g);
        }
    }
    c.recents.truncate(MAX_RECENTS);
    c.links.retain(|l| !l.from.trim().is_empty() && !l.to.trim().is_empty() && !same_path(&l.from, &l.to));
    c.link_reviews.retain(|_, v| v == "confirmed" || v == "rejected");
    if c.settings.hotkey.trim().is_empty() {
        c.settings.hotkey = Settings::default().hotkey;
    }
}

fn dedupe_paths(v: &mut Vec<String>) {
    let mut seen: Vec<String> = vec![];
    v.retain(|p| {
        let k = path_key(p);
        if k.is_empty() || seen.contains(&k) {
            false
        } else {
            seen.push(k);
            true
        }
    });
    for p in v.iter_mut() {
        *p = clean_path(p);
    }
}

/// Caminho limpo para exibir e guardar (sem barra no fim, separador do sistema).
pub fn clean_path(p: &str) -> String {
    let mut s = p.trim().to_string();
    if cfg!(windows) {
        s = s.replace('/', "\\");
    }
    while s.len() > 1 && (s.ends_with('\\') || s.ends_with('/')) && !s.ends_with(":\\") {
        s.pop();
    }
    s
}

/// Chave de comparação: no Windows, sem diferença entre maiúsculas e barras.
pub fn path_key(p: &str) -> String {
    let s = clean_path(p);
    if cfg!(windows) {
        s.replace('/', "\\").to_lowercase()
    } else {
        s
    }
}

pub fn same_path(a: &str, b: &str) -> bool {
    path_key(a) == path_key(b)
}

/// Encontra a chave existente em `projects` que corresponde ao caminho.
pub fn find_meta_key(c: &Config, path: &str) -> Option<String> {
    c.projects.keys().find(|k| same_path(k, path)).cloned()
}

pub fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

pub fn push_recent(c: &mut Config, path: &str, command: Option<String>) {
    push_recent_in(c, path, command, None);
}

pub fn push_recent_in(c: &mut Config, path: &str, command: Option<String>, dir: Option<String>) {
    c.recents.retain(|r| !same_path(&r.path, path));
    c.recents.insert(0, Recent { path: clean_path(path), at: now_secs(), command, dir });
    c.recents.truncate(MAX_RECENTS);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_and_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sub").join("config.json");
        let l = load(&p);
        assert!(l.warning.is_none());
        let mut c = l.config;
        c.roots.push("C:/Projetos/".into());
        c.projects.insert("x".into(), ProjectMeta { favorite: true, ..Default::default() });
        save(&p, &c).unwrap();
        let back = load(&p).config;
        assert_eq!(back.projects.len(), 1);
        assert_eq!(back.settings.hotkey, DEFAULT_HOTKEY);
    }

    #[test]
    fn partial_json_fills_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(&p, r#"{"roots":["/a"],"settings":{"terminal":"cmd"}}"#).unwrap();
        let c = load(&p).config;
        assert_eq!(c.settings.terminal, Terminal::Cmd);
        assert_eq!(c.settings.editor, Editor::Code);
        assert_eq!(c.scan_depth, 3);
        assert!(c.links.is_empty() && c.link_reviews.is_empty());
    }

    #[test]
    fn links_are_cleaned() {
        let mut c = Config::default();
        c.links.push(Link { id: "a".into(), from: "/x".into(), to: "/x/".into(), ..Default::default() });
        c.links.push(Link { id: "b".into(), from: "/x".into(), to: "/y".into(), kind: "api".into(), ..Default::default() });
        c.link_reviews.insert("e1".into(), "confirmed".into());
        c.link_reviews.insert("e2".into(), "talvez".into());
        normalize(&mut c);
        assert_eq!(c.links.len(), 1);
        assert_eq!(c.link_reviews.len(), 1);
    }

    #[test]
    fn broken_json_is_backed_up() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("config.json");
        fs::write(&p, "{ quebrado").unwrap();
        let l = load(&p);
        assert!(l.warning.is_some());
        assert_eq!(l.config, Config::default());
        let backups = fs::read_dir(dir.path()).unwrap().count();
        assert_eq!(backups, 2);
    }

    #[test]
    fn recents_dedupe() {
        let mut c = Config::default();
        push_recent(&mut c, "/a", None);
        push_recent(&mut c, "/b", None);
        push_recent(&mut c, "/a", Some("npm run dev".into()));
        assert_eq!(c.recents.len(), 2);
        assert!(same_path(&c.recents[0].path, "/a"));
    }
}
