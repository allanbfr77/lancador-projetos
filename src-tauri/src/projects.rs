//! Varredura de pastas e detecção do tipo de projeto e dos seus comandos.

use crate::config::{clean_path, path_key, same_path, Config};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Script {
    /// Nome mostrado no botão.
    pub name: String,
    /// Comando completo para o terminal.
    pub command: String,
    /// Origem: "npm", "cargo", "deno", "python", "go", "dotnet", "docker", "supabase"
    /// ou "browser" (abre um arquivo no navegador; `command` é o caminho do arquivo).
    pub source: String,
    /// Subpasta onde roda (projetos com partes, ex.: `controller` e `server`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dir: Option<String>,
}

/// Subpasta com projeto próprio (ex.: frontend, backend).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub path: String,
    pub name: String,
    pub folder: String,
    pub kinds: Vec<String>,
    pub package_manager: Option<String>,
    pub scripts: Vec<Script>,
    /// Pasta existe no disco.
    pub exists: bool,
    /// "scan" ou "manual" (ou "meta": só existe por causa de dados salvos).
    pub source: String,
    /// node_modules ausente num projeto Node.
    pub needs_install: bool,
    pub has_git: bool,
    /// Subpastas com scripts próprios.
    pub parts: Vec<Part>,
}

pub(crate) const SKIP_DIRS: &[&str] = &[
    "node_modules", "target", "dist", "build", "out", "vendor", "coverage", "bin", "obj",
    "__pycache__", "venv", "env", "appdata", "$recycle.bin", "system volume information",
    "windows", "program files", "program files (x86)", "programdata",
];

/// Arquivos que indicam que a pasta é um projeto.
fn is_project_dir(dir: &Path) -> bool {
    const MARKERS: &[&str] = &[
        "package.json", "Cargo.toml", "pyproject.toml", "requirements.txt", "go.mod", "deno.json",
        "deno.jsonc", "composer.json", ".git", "manage.py",
    ];
    if MARKERS.iter().any(|m| dir.join(m).exists()) {
        return true;
    }
    has_ext(dir, &["sln", "csproj"])
}

fn has_ext(dir: &Path, exts: &[&str]) -> bool {
    first_with_ext(dir, exts).is_some()
}

fn first_with_ext(dir: &Path, exts: &[&str]) -> Option<PathBuf> {
    let rd = fs::read_dir(dir).ok()?;
    for e in rd.flatten() {
        let p = e.path();
        if let Some(x) = p.extension().and_then(|x| x.to_str()) {
            if exts.iter().any(|w| w.eq_ignore_ascii_case(x)) && p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Varre uma raiz até `depth` níveis. Não desce dentro de projetos encontrados.
pub fn scan_root(root: &Path, depth: u32) -> Vec<PathBuf> {
    let mut out = vec![];
    walk(root, depth, &mut out);
    out
}

fn walk(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    if is_project_dir(dir) {
        out.push(dir.to_path_buf());
        return;
    }
    if depth == 0 {
        return;
    }
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut subs: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.path())
        .filter(|p| {
            let n = p.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
            !n.starts_with('.') && !n.starts_with('$') && !SKIP_DIRS.contains(&n.as_str())
        })
        .collect();
    subs.sort();
    for s in subs {
        walk(&s, depth - 1, out);
    }
}

/// Lê tudo o que interessa de uma pasta de projeto.
pub fn detect(path: &Path) -> Project {
    let folder = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(String::from)
        .unwrap_or_else(|| path.display().to_string());
    let mut p = Project {
        path: clean_path(&path.display().to_string()),
        name: folder.clone(),
        folder,
        kinds: vec![],
        package_manager: None,
        scripts: vec![],
        exists: path.is_dir(),
        source: "scan".into(),
        needs_install: false,
        has_git: path.join(".git").exists(),
        parts: vec![],
    };
    if !p.exists {
        return p;
    }
    detect_all(path, &mut p);
    // Subpastas com projeto próprio (ex.: Lyra\controller e Lyra\server).
    detect_parts(path, &mut p);
    // Site estático: abrir o index.html no navegador.
    if p.scripts.is_empty() {
        if let Some(f) = ["index.html", "public/index.html", "src/index.html"].iter().map(|f| path.join(f)).find(|f| f.is_file()) {
            p.kinds.push("web".into());
            p.scripts.push(Script {
                name: "abrir index.html".into(),
                command: clean_path(&f.display().to_string()),
                source: "browser".into(),
                dir: None,
            });
        }
    }
    if p.has_git {
        p.kinds.push("git".into());
    }
    p
}

fn script(name: &str, command: String, source: &str) -> Script {
    Script { name: name.into(), command, source: source.into(), dir: None }
}

fn detect_all(path: &Path, p: &mut Project) {
    detect_node(path, p);
    detect_deno(path, p);
    detect_rust(path, p);
    detect_python(path, p);
    detect_go(path, p);
    detect_dotnet(path, p);
    detect_extras(path, p);
}

const MAX_PARTS: usize = 8;
/// Subpastas que fazem parte do projeto principal, não são partes independentes.
const PART_SKIP: &[&str] = &[
    "src-tauri", "src", "test", "tests", "docs", "examples", "example", "e2e", "fixtures", "scripts", "public", "assets",
];

fn detect_parts(root: &Path, p: &mut Project) {
    let Ok(rd) = fs::read_dir(root) else { return };
    let mut subs: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false))
        .map(|e| e.path())
        .filter(|d| {
            let n = d.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
            !n.starts_with('.') && !SKIP_DIRS.contains(&n.as_str()) && !PART_SKIP.contains(&n.as_str())
        })
        .collect();
    subs.sort();
    for sub in subs {
        if p.parts.len() >= MAX_PARTS {
            break;
        }
        let name = sub.file_name().and_then(|n| n.to_str()).unwrap_or("").to_string();
        let mut tmp = Project {
            path: String::new(),
            name: String::new(),
            folder: String::new(),
            kinds: vec![],
            package_manager: None,
            scripts: vec![],
            exists: true,
            source: String::new(),
            needs_install: false,
            has_git: false,
            parts: vec![],
        };
        detect_all(&sub, &mut tmp);
        if tmp.scripts.is_empty() {
            continue;
        }
        let dir = clean_path(&sub.display().to_string());
        for s in tmp.scripts {
            p.scripts.push(Script { name: format!("{name} · {}", s.name), command: s.command, source: s.source, dir: Some(dir.clone()) });
        }
        for k in tmp.kinds {
            if !p.kinds.contains(&k) {
                p.kinds.push(k);
            }
        }
        if p.package_manager.is_none() {
            p.package_manager = tmp.package_manager;
        }
        p.needs_install |= tmp.needs_install;
        p.parts.push(Part { name, path: dir });
    }
}

fn detect_node(dir: &Path, p: &mut Project) {
    let Ok(text) = fs::read_to_string(dir.join("package.json")) else { return };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}')) else {
        p.kinds.push("node".into());
        return;
    };
    p.kinds.push("node".into());
    if let Some(n) = json.get("name").and_then(|n| n.as_str()) {
        if !n.trim().is_empty() {
            p.name = n.trim().to_string();
        }
    }
    let pm = package_manager(dir, &json);
    if let Some(scripts) = json.get("scripts").and_then(|s| s.as_object()) {
        for (name, val) in scripts {
            if !val.is_string() {
                continue;
            }
            p.scripts.push(script(name, run_script_cmd(&pm, name), "npm"));
        }
    }
    let has_deps = ["dependencies", "devDependencies"]
        .iter()
        .any(|k| json.get(*k).and_then(|d| d.as_object()).map(|o| !o.is_empty()).unwrap_or(false));
    p.needs_install = has_deps && !dir.join("node_modules").is_dir();
    if p.needs_install {
        p.scripts.push(script("install", format!("{pm} install"), "npm"));
    }
    p.package_manager = Some(pm);
}

fn package_manager(dir: &Path, json: &serde_json::Value) -> String {
    if let Some(pm) = json.get("packageManager").and_then(|v| v.as_str()) {
        let name = pm.split('@').next().unwrap_or("");
        if ["npm", "pnpm", "yarn", "bun"].contains(&name) {
            return name.into();
        }
    }
    let locks = [
        ("bun.lock", "bun"),
        ("bun.lockb", "bun"),
        ("pnpm-lock.yaml", "pnpm"),
        ("yarn.lock", "yarn"),
        ("package-lock.json", "npm"),
    ];
    for (file, pm) in locks {
        if dir.join(file).exists() {
            return pm.into();
        }
    }
    "npm".into()
}

pub fn run_script_cmd(pm: &str, name: &str) -> String {
    match pm {
        "yarn" => format!("yarn {name}"),
        "pnpm" => format!("pnpm {name}"),
        "bun" => format!("bun run {name}"),
        _ => match name {
            "start" | "test" => format!("npm {name}"),
            _ => format!("npm run {name}"),
        },
    }
}

fn detect_deno(dir: &Path, p: &mut Project) {
    for f in ["deno.json", "deno.jsonc"] {
        let Ok(text) = fs::read_to_string(dir.join(f)) else { continue };
        p.kinds.push("deno".into());
        let clean = strip_jsonc(&text);
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&clean) {
            if let Some(tasks) = json.get("tasks").and_then(|t| t.as_object()) {
                for name in tasks.keys() {
                    p.scripts.push(script(name, format!("deno task {name}"), "deno"));
                }
            }
        }
        return;
    }
}

/// Remove comentários `//` e `/* */` fora de strings (para deno.jsonc).
fn strip_jsonc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    let mut in_str = false;
    while let Some(c) = chars.next() {
        if in_str {
            out.push(c);
            if c == '\\' {
                if let Some(n) = chars.next() {
                    out.push(n);
                }
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match (c, chars.peek()) {
            ('"', _) => {
                in_str = true;
                out.push(c);
            }
            ('/', Some('/')) => {
                for n in chars.by_ref() {
                    if n == '\n' {
                        out.push('\n');
                        break;
                    }
                }
            }
            ('/', Some('*')) => {
                chars.next();
                let mut prev = ' ';
                for n in chars.by_ref() {
                    if prev == '*' && n == '/' {
                        break;
                    }
                    prev = n;
                }
            }
            _ => out.push(c),
        }
    }
    out
}

fn detect_rust(dir: &Path, p: &mut Project) {
    let Ok(text) = fs::read_to_string(dir.join("Cargo.toml")) else { return };
    p.kinds.push("rust".into());
    let parsed: Option<toml::Table> = text.parse().ok();
    let pkg_name = parsed
        .as_ref()
        .and_then(|t| t.get("package"))
        .and_then(|pk| pk.get("name"))
        .and_then(|n| n.as_str())
        .map(String::from);
    let is_node = p.kinds.iter().any(|k| k == "node");
    if let Some(n) = &pkg_name {
        if !is_node {
            p.name = n.clone();
        }
    }
    let bins: Vec<String> = parsed
        .as_ref()
        .and_then(|t| t.get("bin"))
        .and_then(|b| b.as_array())
        .map(|a| a.iter().filter_map(|b| b.get("name")?.as_str().map(String::from)).collect())
        .unwrap_or_default();
    let has_main = dir.join("src").join("main.rs").exists() || dir.join("src").join("bin").is_dir();
    let is_workspace = parsed.as_ref().map(|t| t.contains_key("workspace")).unwrap_or(false);
    if bins.len() > 1 {
        for b in &bins {
            p.scripts.push(script(&format!("run {b}"), format!("cargo run --bin {b}"), "cargo"));
        }
    } else if has_main || !bins.is_empty() || is_workspace {
        p.scripts.push(script("cargo run", "cargo run".into(), "cargo"));
    }
    p.scripts.push(script("cargo build", "cargo build --release".into(), "cargo"));
    p.scripts.push(script("cargo test", "cargo test".into(), "cargo"));
    p.scripts.push(script("cargo check", "cargo check".into(), "cargo"));
}

fn detect_python(dir: &Path, p: &mut Project) {
    let has_py = ["pyproject.toml", "requirements.txt", "manage.py", "main.py", "app.py"]
        .iter()
        .any(|f| dir.join(f).exists());
    if !has_py || !(dir.join("pyproject.toml").exists() || dir.join("requirements.txt").exists() || dir.join("manage.py").exists()) {
        return;
    }
    p.kinds.push("python".into());
    let uv = dir.join("uv.lock").exists();
    let py = if uv { "uv run" } else { "python" };
    if let Ok(text) = fs::read_to_string(dir.join("pyproject.toml")) {
        if let Ok(t) = text.parse::<toml::Table>() {
            if let Some(n) = t.get("project").and_then(|x| x.get("name")).and_then(|x| x.as_str()) {
                if p.kinds.len() == 1 {
                    p.name = n.into();
                }
            }
            if let Some(scripts) = t.get("project").and_then(|x| x.get("scripts")).and_then(|x| x.as_table()) {
                for name in scripts.keys() {
                    let cmd = if uv { format!("uv run {name}") } else { name.clone() };
                    p.scripts.push(script(name, cmd, "python"));
                }
            }
        }
    }
    if dir.join("manage.py").exists() {
        p.scripts.push(script("runserver", format!("{py} manage.py runserver"), "python"));
    }
    for f in ["main.py", "app.py"] {
        if dir.join(f).exists() {
            p.scripts.push(script(f, format!("{py} {f}"), "python"));
        }
    }
    if uv {
        p.scripts.push(script("uv sync", "uv sync".into(), "python"));
    } else if dir.join("requirements.txt").exists() {
        p.scripts.push(script("pip install", "pip install -r requirements.txt".into(), "python"));
    }
}

fn detect_go(dir: &Path, p: &mut Project) {
    if !dir.join("go.mod").exists() {
        return;
    }
    p.kinds.push("go".into());
    p.scripts.push(script("go run", "go run .".into(), "go"));
    p.scripts.push(script("go build", "go build".into(), "go"));
    p.scripts.push(script("go test", "go test ./...".into(), "go"));
}

fn detect_dotnet(dir: &Path, p: &mut Project) {
    if !has_ext(dir, &["sln", "csproj"]) {
        return;
    }
    p.kinds.push("dotnet".into());
    if has_ext(dir, &["csproj"]) {
        p.scripts.push(script("dotnet run", "dotnet run".into(), "dotnet"));
        p.scripts.push(script("dotnet watch", "dotnet watch".into(), "dotnet"));
    }
    p.scripts.push(script("dotnet build", "dotnet build".into(), "dotnet"));
}

fn detect_extras(dir: &Path, p: &mut Project) {
    let compose = ["docker-compose.yml", "docker-compose.yaml", "compose.yml", "compose.yaml"]
        .iter()
        .any(|f| dir.join(f).exists());
    if compose {
        p.kinds.push("docker".into());
        p.scripts.push(script("compose up", "docker compose up".into(), "docker"));
    }
    if dir.join("supabase").join("config.toml").exists() {
        p.kinds.push("supabase".into());
        p.scripts.push(script("supabase start", "supabase start".into(), "supabase"));
    }
}

/// Monta a lista completa a partir da configuração.
pub fn collect(config: &Config) -> Vec<Project> {
    let mut paths: Vec<(PathBuf, &'static str)> = vec![];
    let push = |paths: &mut Vec<(PathBuf, &'static str)>, p: PathBuf, src: &'static str| {
        let k = path_key(&p.display().to_string());
        if !paths.iter().any(|(q, _)| path_key(&q.display().to_string()) == k) {
            paths.push((p, src));
        }
    };
    for m in &config.manual {
        push(&mut paths, PathBuf::from(m), "manual");
    }
    for root in &config.roots {
        let r = Path::new(root);
        if r.is_dir() {
            for p in scan_root(r, config.scan_depth) {
                push(&mut paths, p, "scan");
            }
        }
    }
    // Projetos com dados salvos que a varredura não achou (pasta movida ou apagada).
    for key in config.projects.keys() {
        push(&mut paths, PathBuf::from(key), "meta");
    }
    let mut list: Vec<Project> = paths
        .into_iter()
        .filter(|(p, src)| {
            *src == "manual" || !config.hidden.iter().any(|h| same_path(h, &p.display().to_string()))
        })
        .map(|(p, src)| {
            let mut proj = detect(&p);
            proj.source = src.into();
            proj
        })
        .collect();
    // Pasta que existe mas saiu do alcance da varredura e só tinha dados salvos: mantém.
    for proj in list.iter_mut() {
        if let Some(meta) = config.projects.iter().find(|(k, _)| same_path(k, &proj.path)).map(|(_, m)| m) {
            if let Some(n) = &meta.name {
                if !n.trim().is_empty() {
                    proj.name = n.clone();
                }
            }
        }
    }
    list.sort_by_key(|p| p.name.to_lowercase());
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{create_dir_all, write};

    fn tree() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        create_dir_all(r.join("web/node_modules/x")).unwrap();
        write(
            r.join("web/package.json"),
            r#"{"name":"meu-site","scripts":{"dev":"vite","build":"vite build","start":"node s.js"},"dependencies":{"a":"1"}}"#,
        )
        .unwrap();
        write(r.join("web/node_modules/x/package.json"), "{}").unwrap();
        create_dir_all(r.join("grupo/bot")).unwrap();
        write(r.join("grupo/bot/package.json"), r#"{"scripts":{"dev:start":"bun x"},"dependencies":{"a":"1"}}"#).unwrap();
        write(r.join("grupo/bot/bun.lock"), "").unwrap();
        create_dir_all(r.join("cli/src")).unwrap();
        write(r.join("cli/Cargo.toml"), "[package]\nname = \"minha-cli\"\nversion = \"0.1.0\"\n").unwrap();
        write(r.join("cli/src/main.rs"), "fn main(){}").unwrap();
        create_dir_all(r.join("nada/sub")).unwrap();
        create_dir_all(r.join(".oculto/x")).unwrap();
        write(r.join(".oculto/x/package.json"), "{}").unwrap();
        d
    }

    #[test]
    fn scans_and_detects() {
        let d = tree();
        let found = scan_root(d.path(), 3);
        let names: Vec<String> = found.iter().map(|p| p.file_name().unwrap().to_string_lossy().into()).collect();
        assert_eq!(names, vec!["cli", "bot", "web"]);

        let web = detect(&d.path().join("web"));
        assert_eq!(web.name, "meu-site");
        assert_eq!(web.package_manager.as_deref(), Some("npm"));
        let cmds: Vec<&str> = web.scripts.iter().map(|s| s.command.as_str()).collect();
        assert_eq!(cmds, vec!["npm run dev", "npm run build", "npm start"]);
        assert!(!web.needs_install);

        let bot = detect(&d.path().join("grupo/bot"));
        assert_eq!(bot.package_manager.as_deref(), Some("bun"));
        assert_eq!(bot.scripts[0].command, "bun run dev:start");
        assert!(bot.needs_install);
        assert_eq!(bot.scripts.last().unwrap().command, "bun install");

        let cli = detect(&d.path().join("cli"));
        assert_eq!(cli.name, "minha-cli");
        assert_eq!(cli.scripts[0].command, "cargo run");
    }

    #[test]
    fn depth_limit() {
        let d = tree();
        let found = scan_root(d.path(), 1);
        assert_eq!(found.len(), 2); // cli e web; bot está a 2 níveis
    }

    #[test]
    fn missing_folders_do_not_break() {
        let d = tree();
        let mut c = Config::default();
        c.roots.push(d.path().display().to_string());
        c.roots.push("/nao/existe/raiz".into());
        c.manual.push("/nao/existe/manual".into());
        c.projects.insert(
            "/nao/existe/favorito".into(),
            crate::config::ProjectMeta { favorite: true, ..Default::default() },
        );
        let list = collect(&c);
        assert_eq!(list.len(), 5);
        let missing: Vec<_> = list.iter().filter(|p| !p.exists).map(|p| p.source.as_str()).collect();
        assert_eq!(missing.len(), 2);
        assert!(missing.contains(&"manual") && missing.contains(&"meta"));
    }

    #[test]
    fn hidden_and_dedupe() {
        let d = tree();
        let mut c = Config::default();
        let web = d.path().join("web").display().to_string();
        c.roots.push(d.path().display().to_string());
        c.manual.push(web.clone());
        let list = collect(&c);
        assert_eq!(list.iter().filter(|p| same_path(&p.path, &web)).count(), 1);
        c.manual.clear();
        c.hidden.push(web.clone());
        assert!(!collect(&c).iter().any(|p| same_path(&p.path, &web)));
    }

    #[test]
    fn parts_and_static_sites() {
        let d = tempfile::tempdir().unwrap();
        let lyra = d.path().join("Lyra");
        for (sub, script) in [("controller", "start"), ("server", "start")] {
            create_dir_all(lyra.join(sub)).unwrap();
            write(lyra.join(sub).join("package.json"), format!(r#"{{"scripts":{{"{script}":"node ."}}}}"#)).unwrap();
        }
        create_dir_all(lyra.join(".git")).unwrap();
        create_dir_all(lyra.join("docs")).unwrap();
        // A raiz também tem scripts: as subpastas aparecem mesmo assim.
        write(lyra.join("package.json"), r#"{"scripts":{"dev":"vite"}}"#).unwrap();
        create_dir_all(lyra.join("src-tauri")).unwrap();
        write(lyra.join("src-tauri").join("Cargo.toml"), "[package]\nname=\"x\"").unwrap();
        let p = detect(&lyra);
        assert_eq!(p.parts.iter().map(|x| x.name.as_str()).collect::<Vec<_>>(), vec!["controller", "server"]);
        let names: Vec<&str> = p.scripts.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, vec!["dev", "controller · start", "server · start"]);
        assert_eq!(p.scripts[1].command, "npm start");
        assert!(p.scripts[2].dir.as_deref().unwrap().ends_with("server"));

        let site = d.path().join("site");
        create_dir_all(site.join(".git")).unwrap();
        write(site.join("index.html"), "<html>").unwrap();
        let s = detect(&site);
        assert_eq!(s.scripts.len(), 1);
        assert_eq!(s.scripts[0].source, "browser");
        assert!(s.scripts[0].command.ends_with("index.html"));
    }

    #[test]
    fn jsonc() {
        let s = strip_jsonc("{ // c\n \"a\": \"//x\", /* b */ \"t\": {} }");
        let v: serde_json::Value = serde_json::from_str(&s).unwrap();
        assert_eq!(v["a"], "//x");
    }
}
