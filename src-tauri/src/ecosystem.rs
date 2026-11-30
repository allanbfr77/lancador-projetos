//! Ecossistema: o que cada projeto declara e o que ele usa de outros projetos e serviços.
//!
//! Lê manifestos (package.json, Cargo.toml, pyproject.toml, go.mod), arquivos .env, configurações e o
//! código-fonte, procurando:
//! - dependências declaradas entre projetos (pelo nome do pacote, caminho local ou repositório git);
//! - portas em que cada projeto sobe (`--port 5173`, `PORT=3000`, `listen(3000)`, docker compose...);
//! - referências a `localhost:PORTA` e a serviços externos (Supabase, OpenAI, Discord...);
//! - menções ao nome de outro projeto no README (só como hipótese).
//!
//! Valores de .env nunca saem daqui: guarda apenas host e porta, e os trechos mostrados como evidência
//! têm senhas e tokens mascarados.

use crate::config::{clean_path, path_key};
use crate::projects::{Project, SKIP_DIRS};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Evidence {
    /// Arquivo relativo à pasta do projeto.
    pub file: String,
    pub line: u32,
    /// Trecho da linha (sem segredos).
    pub text: String,
}

/// Porta em que a unidade sobe.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PortDecl {
    pub port: u16,
    /// false = porta padrão da ferramenta (ex.: Vite 5173), não escrita no projeto.
    pub explicit: bool,
    pub evidence: Evidence,
}

/// Referência a `localhost:PORTA` (algo local que a unidade chama).
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PortRef {
    pub port: u16,
    pub evidence: Evidence,
}

/// Serviço externo usado pela unidade.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HostRef {
    pub host: String,
    /// Nome amigável (ex.: "Supabase · abcd").
    pub label: String,
    /// database, ai, messaging, hosting, payments, api, lan
    pub category: String,
    pub evidence: Vec<Evidence>,
}

/// Projeto ou subpasta (parte) analisada.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Unit {
    pub path: String,
    /// Projeto principal, quando é uma parte (ex.: Lyra\server → Lyra).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub name: String,
    /// Nomes publicados (package.json, Cargo.toml, pyproject, módulo Go).
    pub packages: Vec<String>,
    pub ports: Vec<PortDecl>,
    pub refs: Vec<PortRef>,
    pub hosts: Vec<HostRef>,
    pub files: u32,
    /// Passou do limite de arquivos lidos.
    pub truncated: bool,
}

/// Conexão encontrada só olhando os arquivos.
#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StaticEdge {
    pub from: String,
    pub to: String,
    /// dependency | mention
    pub kind: String,
    /// confirmed | probable | hypothesis
    pub confidence: String,
    pub label: String,
    pub evidence: Vec<Evidence>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Analysis {
    pub units: Vec<Unit>,
    pub edges: Vec<StaticEdge>,
    /// Segundos desde 1970.
    pub at: u64,
    pub ms: u64,
    pub files: u32,
}

const MAX_FILES: u32 = 1500;
const MAX_FILE_BYTES: u64 = 256 * 1024;
const MAX_DEPTH: u32 = 8;
const EXTRA_SKIP: &[&str] = &[
    ".git", ".svelte-kit", ".next", ".nuxt", ".output", ".turbo", ".vercel", ".netlify", ".cache", ".venv",
    "site-packages", ".parcel-cache", ".angular", ".expo", ".gradle", ".idea", ".vscode", ".temp", "gen",
    "storybook-static", ".pytest_cache", ".mypy_cache", "migrations", "__snapshots__",
    // Testes e exemplos citam portas e endereços que não são conexões reais.
    "test", "tests", "__tests__", "__mocks__", "mocks", "mock", "fixtures", "e2e", "spec", "examples", "example",
    "stories", "cypress", "playwright", "benches",
];
const CODE_EXT: &[&str] = &[
    "js", "mjs", "cjs", "ts", "mts", "cts", "jsx", "tsx", "svelte", "vue", "astro", "py", "rs", "go", "cs",
    "php", "rb", "java", "kt", "dart", "lua", "toml", "yaml", "yml", "ini", "cfg", "html", "htm", "ps1", "sh",
    "bat", "cmd",
];

/// Analisa todos os projetos que existem no disco (e as partes de cada um).
pub fn analyze(projects: &[Project]) -> Analysis {
    let started = std::time::Instant::now();
    let mut units: Vec<Unit> = vec![];
    let mut manifests: Vec<Manifest> = vec![];
    let mut readmes: Vec<(usize, String)> = vec![];
    for p in projects.iter().filter(|p| p.exists) {
        let parts: Vec<PathBuf> = p.parts.iter().map(|x| PathBuf::from(&x.path)).collect();
        let mut list = vec![(PathBuf::from(&p.path), None::<String>, p.name.clone(), parts)];
        for part in &p.parts {
            list.push((PathBuf::from(&part.path), Some(p.path.clone()), format!("{} / {}", p.name, part.name), vec![]));
        }
        for (dir, parent, name, exclude) in list {
            let (unit, manifest, readme) = analyze_unit(&dir, parent, name, &exclude);
            if let Some(r) = readme {
                readmes.push((units.len(), r));
            }
            units.push(unit);
            manifests.push(manifest);
        }
    }
    // O remote do git fica na pasta do projeto; as partes usam o do projeto principal.
    let remotes: HashMap<String, String> = projects
        .iter()
        .filter(|p| p.exists && p.has_git)
        .filter_map(|p| {
            let url = crate::git::remote_url(Path::new(&p.path)).and_then(|r| crate::git::web_url(&r))?;
            Some((norm_repo(&url), p.path.clone()))
        })
        .collect();
    let mut edges = dependency_edges(&units, &manifests, &remotes);
    edges.extend(mention_edges(&units, &readmes, &edges));
    let files = units.iter().map(|u| u.files).sum();
    Analysis { units, edges, at: crate::config::now_secs(), ms: started.elapsed().as_millis() as u64, files }
}

/// Dependência declarada num manifesto.
#[derive(Debug, Clone)]
struct Dep {
    name: String,
    /// Versão, caminho, url git...
    spec: DepSpec,
    evidence: Evidence,
    /// Origem (package.json, Cargo.toml...)
    source: &'static str,
}

#[derive(Debug, Clone, Default, PartialEq)]
enum DepSpec {
    #[default]
    Version,
    Path(PathBuf),
    Git(String),
    Workspace,
    /// Módulo Go (o caminho já identifica o projeto).
    Module,
}

#[derive(Debug, Default)]
struct Manifest {
    deps: Vec<Dep>,
}

fn analyze_unit(dir: &Path, parent: Option<String>, name: String, exclude: &[PathBuf]) -> (Unit, Manifest, Option<String>) {
    let mut u = Unit {
        path: clean_path(&dir.display().to_string()),
        parent,
        name,
        packages: vec![],
        ports: vec![],
        refs: vec![],
        hosts: vec![],
        files: 0,
        truncated: false,
    };
    let mut m = Manifest::default();
    let mut defaults: Vec<PortDecl> = vec![];
    read_manifests(dir, &mut u, &mut m, &mut defaults);

    let exclude: HashSet<String> = exclude.iter().map(|p| path_key(&p.display().to_string())).collect();
    let mut files = vec![];
    collect_files(dir, 0, &exclude, &mut files, &mut u.truncated);
    let mut hosts: BTreeMap<String, HostRef> = BTreeMap::new();
    for f in &files {
        let Ok(text) = fs::read_to_string(f) else { continue };
        u.files += 1;
        let rel = rel_path(dir, f);
        scan_text(&rel, &text, file_kind(f), &mut u, &mut hosts);
    }
    u.hosts = hosts.into_values().collect();
    // Porta padrão só quando o projeto não escreve nenhuma.
    if !u.ports.iter().any(|p| p.explicit) {
        u.ports.extend(defaults);
    }
    dedupe_ports(&mut u);
    let readme = ["README.md", "readme.md", "Readme.md", "README.MD", "README.txt", "README"]
        .iter()
        .map(|f| dir.join(f))
        .find(|f| f.is_file())
        .and_then(|f| fs::read_to_string(f).ok())
        .map(|t| t.chars().take(64 * 1024).collect());
    (u, m, readme)
}

fn dedupe_ports(u: &mut Unit) {
    let mut seen = HashSet::new();
    u.ports.retain(|p| seen.insert(p.port));
    // Referência à própria porta não é conexão com outro projeto.
    let own: HashSet<u16> = u.ports.iter().map(|p| p.port).collect();
    let mut seen = HashSet::new();
    u.refs.retain(|r| !own.contains(&r.port) && seen.insert(r.port));
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum FileKind {
    Env,
    Compose,
    /// vite.config, astro.config... (`port:` aqui é a porta do próprio projeto)
    ToolConfig,
    Html,
    Code,
}

fn file_kind(f: &Path) -> FileKind {
    let name = f.file_name().and_then(|n| n.to_str()).unwrap_or("").to_lowercase();
    if name.starts_with(".env") || name.ends_with(".env") {
        FileKind::Env
    } else if name.contains("compose") && (name.ends_with(".yml") || name.ends_with(".yaml")) {
        FileKind::Compose
    } else if name.contains(".config.") || name.starts_with("vite.") || name == "angular.json" {
        FileKind::ToolConfig
    } else if name.ends_with(".html") || name.ends_with(".htm") {
        FileKind::Html
    } else {
        FileKind::Code
    }
}

fn collect_files(dir: &Path, depth: u32, exclude: &HashSet<String>, out: &mut Vec<PathBuf>, truncated: &mut bool) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    let mut subdirs = vec![];
    for e in entries {
        let p = e.path();
        let Ok(t) = e.file_type() else { continue };
        let name = e.file_name().to_string_lossy().to_lowercase();
        if t.is_dir() {
            if SKIP_DIRS.contains(&name.as_str()) || EXTRA_SKIP.contains(&name.as_str()) || (name.starts_with('.') && name != ".github") {
                continue;
            }
            if exclude.contains(&path_key(&p.display().to_string())) {
                continue;
            }
            subdirs.push(p);
            continue;
        }
        if !t.is_file() || !wanted_file(&name) {
            continue;
        }
        if e.metadata().map(|m| m.len() > MAX_FILE_BYTES).unwrap_or(true) {
            continue;
        }
        if out.len() as u32 >= MAX_FILES {
            *truncated = true;
            return;
        }
        out.push(p);
    }
    if depth >= MAX_DEPTH {
        return;
    }
    for s in subdirs {
        collect_files(&s, depth + 1, exclude, out, truncated);
    }
}

fn wanted_file(name: &str) -> bool {
    if name.starts_with(".env") || name.ends_with(".env") {
        return true;
    }
    if name.ends_with(".min.js") || name.ends_with(".d.ts") || name.ends_with(".map") || name.contains("lock") {
        return false;
    }
    let stem = name.split('.').next().unwrap_or("");
    if name.contains(".test.") || name.contains(".spec.") || stem.ends_with("_test") || stem.starts_with("test_") || stem.ends_with("_spec")
        || ["mock", "fixture", "smoke", "stub"].iter().any(|k| stem.contains(k))
    {
        return false;
    }
    if name == "angular.json" {
        return true;
    }
    let ext = name.rsplit('.').next().unwrap_or("");
    name.contains('.') && CODE_EXT.contains(&ext)
}

fn rel_path(root: &Path, f: &Path) -> String {
    f.strip_prefix(root).unwrap_or(f).to_string_lossy().replace('\\', "/")
}

// ---------- Manifestos ----------

fn read_manifests(dir: &Path, u: &mut Unit, m: &mut Manifest, defaults: &mut Vec<PortDecl>) {
    read_package_json(dir, u, m, defaults);
    read_cargo(dir, u, m);
    read_python(dir, u, m, defaults);
    read_go(dir, u, m);
    if dir.join("supabase").join("config.toml").is_file() {
        let ev = Evidence { file: "supabase/config.toml".into(), line: 0, text: "Supabase local (portas padrão)".into() };
        defaults.push(PortDecl { port: 54321, explicit: false, evidence: ev.clone() });
        defaults.push(PortDecl { port: 54322, explicit: false, evidence: ev });
    }
}

fn line_of(text: &str, needle: &str) -> (u32, String) {
    for (i, l) in text.lines().enumerate() {
        if l.contains(needle) {
            return (i as u32 + 1, snippet(l));
        }
    }
    (0, needle.to_string())
}

fn read_package_json(dir: &Path, u: &mut Unit, m: &mut Manifest, defaults: &mut Vec<PortDecl>) {
    let Ok(text) = fs::read_to_string(dir.join("package.json")) else { return };
    let text = text.trim_start_matches('\u{feff}').to_string();
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&text) else { return };
    if let Some(n) = json.get("name").and_then(|n| n.as_str()).filter(|n| !n.trim().is_empty()) {
        u.packages.push(n.trim().to_string());
    }
    let mut all_deps: Vec<String> = vec![];
    for key in ["dependencies", "devDependencies", "peerDependencies", "optionalDependencies"] {
        let Some(obj) = json.get(key).and_then(|d| d.as_object()) else { continue };
        for (name, spec) in obj {
            all_deps.push(name.clone());
            let spec = spec.as_str().unwrap_or("").trim();
            let (line, txt) = line_of(&text, &format!("\"{name}\""));
            let evidence = Evidence { file: "package.json".into(), line, text: txt };
            let spec = npm_spec(dir, spec);
            m.deps.push(Dep { name: name.clone(), spec, evidence, source: "package.json" });
        }
    }
    if let Some(scripts) = json.get("scripts").and_then(|s| s.as_object()) {
        for (name, cmd) in scripts {
            let Some(cmd) = cmd.as_str() else { continue };
            if let Some(port) = cli_port(cmd) {
                let (line, txt) = line_of(&text, &format!("\"{name}\""));
                u.ports.push(PortDecl { port, explicit: true, evidence: Evidence { file: "package.json".into(), line, text: txt } });
            }
        }
    }
    let tools: [(&str, u16, &str); 7] = [
        ("next", 3000, "Next.js"),
        ("nuxt", 3000, "Nuxt"),
        ("react-scripts", 3000, "Create React App"),
        ("astro", 4321, "Astro"),
        ("@angular/core", 4200, "Angular"),
        ("vite", 5173, "Vite"),
        ("@remix-run/dev", 3000, "Remix"),
    ];
    if let Some((dep, port, label)) = tools.iter().find(|(d, _, _)| all_deps.iter().any(|x| x == d)) {
        let (line, _) = line_of(&text, &format!("\"{dep}\""));
        defaults.push(PortDecl {
            port: *port,
            explicit: false,
            evidence: Evidence { file: "package.json".into(), line, text: format!("{label}: porta padrão {port}") },
        });
    }
}

fn npm_spec(dir: &Path, spec: &str) -> DepSpec {
    for pre in ["file:", "link:", "portal:"] {
        if let Some(p) = spec.strip_prefix(pre) {
            return DepSpec::Path(normalize(&dir.join(p)));
        }
    }
    if spec.starts_with("workspace:") {
        return DepSpec::Workspace;
    }
    if let Some(rest) = spec.strip_prefix("github:") {
        return DepSpec::Git(format!("https://github.com/{}", rest.split('#').next().unwrap_or(rest)));
    }
    if spec.starts_with("git+") || spec.starts_with("git:") || spec.starts_with("git@") || spec.ends_with(".git") {
        let s = spec.trim_start_matches("git+");
        return DepSpec::Git(crate::git::web_url(s.split('#').next().unwrap_or(s)).unwrap_or_else(|| s.to_string()));
    }
    // Atalho "dono/repo".
    let short = spec.split('#').next().unwrap_or(spec);
    if short.matches('/').count() == 1 && !short.starts_with('@') && !short.contains(':') && !short.starts_with('.') {
        return DepSpec::Git(format!("https://github.com/{short}"));
    }
    if spec.starts_with("./") || spec.starts_with("../") {
        return DepSpec::Path(normalize(&dir.join(spec)));
    }
    DepSpec::Version
}

fn read_cargo(dir: &Path, u: &mut Unit, m: &mut Manifest) {
    let Ok(text) = fs::read_to_string(dir.join("Cargo.toml")) else { return };
    let Ok(t) = text.parse::<toml::Table>() else { return };
    if let Some(n) = t.get("package").and_then(|p| p.get("name")).and_then(|n| n.as_str()) {
        u.packages.push(n.to_string());
    }
    let mut tables: Vec<&toml::Table> = vec![];
    for key in ["dependencies", "dev-dependencies", "build-dependencies"] {
        if let Some(d) = t.get(key).and_then(|d| d.as_table()) {
            tables.push(d);
        }
    }
    if let Some(targets) = t.get("target").and_then(|x| x.as_table()) {
        for v in targets.values() {
            for key in ["dependencies", "dev-dependencies"] {
                if let Some(d) = v.get(key).and_then(|d| d.as_table()) {
                    tables.push(d);
                }
            }
        }
    }
    for d in tables {
        for (key, val) in d {
            let name = val.get("package").and_then(|p| p.as_str()).unwrap_or(key).to_string();
            let spec = if let Some(p) = val.get("path").and_then(|p| p.as_str()) {
                DepSpec::Path(normalize(&dir.join(p)))
            } else if let Some(g) = val.get("git").and_then(|p| p.as_str()) {
                DepSpec::Git(crate::git::web_url(g).unwrap_or_else(|| g.to_string()))
            } else if val.get("workspace").and_then(|w| w.as_bool()).unwrap_or(false) {
                DepSpec::Workspace
            } else {
                DepSpec::Version
            };
            let (line, txt) = line_of(&text, key);
            m.deps.push(Dep { name, spec, evidence: Evidence { file: "Cargo.toml".into(), line, text: txt }, source: "Cargo.toml" });
        }
    }
}

fn py_name(s: &str) -> String {
    s.trim().to_lowercase().replace(['_', '.'], "-")
}

fn read_python(dir: &Path, u: &mut Unit, m: &mut Manifest, defaults: &mut Vec<PortDecl>) {
    let mut names: Vec<(String, DepSpec, Evidence)> = vec![];
    if let Ok(text) = fs::read_to_string(dir.join("pyproject.toml")) {
        if let Ok(t) = text.parse::<toml::Table>() {
            if let Some(n) = t.get("project").and_then(|p| p.get("name")).and_then(|n| n.as_str()) {
                u.packages.push(n.to_string());
            }
            if let Some(n) = t.get("tool").and_then(|p| p.get("poetry")).and_then(|p| p.get("name")).and_then(|n| n.as_str()) {
                u.packages.push(n.to_string());
            }
            if let Some(list) = t.get("project").and_then(|p| p.get("dependencies")).and_then(|d| d.as_array()) {
                for d in list.iter().filter_map(|d| d.as_str()) {
                    let n: String = d.chars().take_while(|c| c.is_alphanumeric() || "-_.".contains(*c)).collect();
                    let (line, txt) = line_of(&text, d);
                    names.push((n, DepSpec::Version, Evidence { file: "pyproject.toml".into(), line, text: txt }));
                }
            }
            if let Some(tab) = t.get("tool").and_then(|p| p.get("poetry")).and_then(|p| p.get("dependencies")).and_then(|d| d.as_table()) {
                for (k, v) in tab {
                    let spec = v.get("path").and_then(|p| p.as_str()).map(|p| DepSpec::Path(normalize(&dir.join(p)))).unwrap_or(DepSpec::Version);
                    let (line, txt) = line_of(&text, k);
                    names.push((k.clone(), spec, Evidence { file: "pyproject.toml".into(), line, text: txt }));
                }
            }
        }
    }
    let mut req_text = String::new();
    if let Ok(text) = fs::read_to_string(dir.join("requirements.txt")) {
        for (i, l) in text.lines().enumerate() {
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') || l.starts_with('-') {
                continue;
            }
            let n: String = l.chars().take_while(|c| c.is_alphanumeric() || "-_.".contains(*c)).collect();
            names.push((n, DepSpec::Version, Evidence { file: "requirements.txt".into(), line: i as u32 + 1, text: snippet(l) }));
        }
        req_text = text.to_lowercase();
    }
    let all: String = names.iter().map(|(n, _, _)| py_name(n)).collect::<Vec<_>>().join(" ") + " " + &req_text;
    let has = |n: &str| all.split(|c: char| c.is_whitespace() || "=<>~![;".contains(c)).any(|w| w == n);
    let default = if dir.join("manage.py").is_file() {
        Some((8000, "Django: porta padrão 8000"))
    } else if has("fastapi") || has("uvicorn") {
        Some((8000, "FastAPI/Uvicorn: porta padrão 8000"))
    } else if has("flask") {
        Some((5000, "Flask: porta padrão 5000"))
    } else {
        None
    };
    if let Some((port, text)) = default {
        defaults.push(PortDecl { port, explicit: false, evidence: Evidence { file: String::new(), line: 0, text: text.into() } });
    }
    for (n, spec, evidence) in names {
        if !n.is_empty() {
            m.deps.push(Dep { name: py_name(&n), spec, evidence, source: "Python" });
        }
    }
}

fn read_go(dir: &Path, u: &mut Unit, m: &mut Manifest) {
    let Ok(text) = fs::read_to_string(dir.join("go.mod")) else { return };
    let mut in_require = false;
    for (i, raw) in text.lines().enumerate() {
        let l = raw.split("//").next().unwrap_or("").trim();
        let ev = || Evidence { file: "go.mod".into(), line: i as u32 + 1, text: snippet(raw) };
        if let Some(name) = l.strip_prefix("module ") {
            u.packages.push(name.trim().to_string());
        } else if l.starts_with("require (") {
            in_require = true;
        } else if in_require && l == ")" {
            in_require = false;
        } else if let Some(rest) = l.strip_prefix("require ").or(if in_require { Some(l) } else { None }) {
            if let Some(name) = rest.split_whitespace().next().filter(|n| !n.is_empty()) {
                m.deps.push(Dep { name: name.into(), spec: DepSpec::Module, evidence: ev(), source: "go.mod" });
            }
        } else if let Some(rest) = l.strip_prefix("replace ") {
            if let Some((left, right)) = rest.split_once("=>") {
                let name = left.split_whitespace().next().unwrap_or("").to_string();
                let target = right.split_whitespace().next().unwrap_or("");
                if target.starts_with('.') || target.starts_with('/') || target.contains(":\\") {
                    m.deps.push(Dep { name, spec: DepSpec::Path(normalize(&dir.join(target))), evidence: ev(), source: "go.mod" });
                }
            }
        }
    }
}

/// Junta `..` e `.` sem tocar no disco (canonicalize no Windows devolve `\\?\`).
fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn norm_repo(url: &str) -> String {
    url.trim().trim_end_matches('/').trim_end_matches(".git").to_lowercase()
}

// ---------- Conexões ----------

fn dependency_edges(units: &[Unit], manifests: &[Manifest], remotes: &HashMap<String, String>) -> Vec<StaticEdge> {
    let mut by_pkg: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, u) in units.iter().enumerate() {
        for p in &u.packages {
            by_pkg.entry(p.to_lowercase()).or_default().push(i);
            by_pkg.entry(py_name(p)).or_default().push(i);
        }
    }
    for v in by_pkg.values_mut() {
        v.dedup();
    }
    let by_path: HashMap<String, usize> = units.iter().enumerate().map(|(i, u)| (path_key(&u.path), i)).collect();
    let mut edges: Vec<StaticEdge> = vec![];
    for (i, m) in manifests.iter().enumerate() {
        let from = &units[i];
        for d in &m.deps {
            let (target, confidence, how): (Option<usize>, &str, String) = match &d.spec {
                DepSpec::Path(p) => (by_path.get(&path_key(&p.display().to_string())).copied(), "confirmed", "caminho local".into()),
                DepSpec::Git(url) => {
                    let t = remotes.get(&norm_repo(url)).and_then(|p| by_path.get(&path_key(p)).copied());
                    (t, "confirmed", "repositório git".into())
                }
                DepSpec::Workspace => (by_pkg.get(&d.name.to_lowercase()).and_then(|v| v.first().copied()), "confirmed", "workspace".into()),
                DepSpec::Module => (by_pkg.get(&d.name.to_lowercase()).and_then(|v| v.first().copied()), "confirmed", "módulo Go".into()),
                DepSpec::Version => {
                    let v = by_pkg.get(&d.name.to_lowercase()).or_else(|| by_pkg.get(&py_name(&d.name)));
                    // Mesmo nome de pacote: pode ser o seu projeto ou um pacote público homônimo.
                    (v.and_then(|v| v.first().copied()), "probable", "mesmo nome de pacote".into())
                }
            };
            let Some(t) = target.filter(|t| *t != i) else { continue };
            let to = &units[t];
            let label = format!("{} declara {} ({})", d.source, d.name, how);
            push_edge(&mut edges, StaticEdge {
                from: from.path.clone(),
                to: to.path.clone(),
                kind: "dependency".into(),
                confidence: confidence.into(),
                label,
                evidence: vec![d.evidence.clone()],
            });
        }
    }
    edges
}

fn push_edge(edges: &mut Vec<StaticEdge>, e: StaticEdge) {
    if let Some(x) = edges.iter_mut().find(|x| x.from == e.from && x.to == e.to && x.kind == e.kind) {
        if rank(&e.confidence) > rank(&x.confidence) {
            x.confidence = e.confidence.clone();
            x.label = e.label.clone();
        }
        for ev in e.evidence {
            if x.evidence.len() < 5 && !x.evidence.contains(&ev) {
                x.evidence.push(ev);
            }
        }
        return;
    }
    edges.push(e);
}

fn rank(c: &str) -> u8 {
    match c {
        "confirmed" => 3,
        "probable" => 2,
        _ => 1,
    }
}

/// Nomes genéricos demais para valer como menção.
const GENERIC: &[&str] = &[
    "app", "api", "web", "site", "server", "client", "frontend", "backend", "front", "back", "bot", "core", "docs",
    "test", "tests", "admin", "painel", "panel", "main", "src", "lib", "utils", "common", "shared", "config", "mobile",
    "desktop", "service", "worker", "controller", "dashboard", "landing", "projeto", "project", "demo", "exemplo",
    "example", "teste", "novo", "data", "home", "blog", "chat", "game", "jogo", "scripts", "tools",
];

fn mention_edges(units: &[Unit], readmes: &[(usize, String)], existing: &[StaticEdge]) -> Vec<StaticEdge> {
    let mut out: Vec<StaticEdge> = vec![];
    let family = |a: &Unit, b: &Unit| {
        let ra = a.parent.as_deref().unwrap_or(&a.path);
        let rb = b.parent.as_deref().unwrap_or(&b.path);
        path_key(ra) == path_key(rb)
    };
    for (i, text) in readmes {
        let from = &units[*i];
        let lower = text.to_lowercase();
        for to in units.iter() {
            if family(from, to) || existing.iter().any(|e| e.from == from.path && e.to == to.path) {
                continue;
            }
            let short = to.name.rsplit(" / ").next().unwrap_or(&to.name).to_string();
            let mut names: Vec<String> = to.packages.iter().map(|p| p.to_lowercase()).collect();
            if to.parent.is_none() {
                names.push(short.to_lowercase());
                if let Some(folder) = Path::new(&to.path).file_name().and_then(|f| f.to_str()) {
                    names.push(folder.to_lowercase());
                }
            }
            names.sort();
            names.dedup();
            for n in names.iter().filter(|n| n.chars().count() >= 4 && !GENERIC.contains(&n.as_str())) {
                if let Some(pos) = find_word(&lower, n) {
                    let line = lower[..pos].matches('\n').count() as u32 + 1;
                    let raw = text.lines().nth(line as usize - 1).unwrap_or("");
                    out.push(StaticEdge {
                        from: from.path.clone(),
                        to: to.path.clone(),
                        kind: "mention".into(),
                        confidence: "hypothesis".into(),
                        label: format!("O README cita \"{n}\""),
                        evidence: vec![Evidence { file: "README.md".into(), line, text: snippet(raw) }],
                    });
                    break;
                }
            }
        }
    }
    out
}

/// Posição de `w` como palavra inteira (não dentro de outra palavra).
fn find_word(hay: &str, w: &str) -> Option<usize> {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut start = 0;
    while let Some(off) = hay[start..].find(w) {
        let pos = start + off;
        let before = hay[..pos].chars().next_back();
        let after = hay[pos + w.len()..].chars().next();
        if !before.map(is_word).unwrap_or(false) && !after.map(is_word).unwrap_or(false) {
            return Some(pos);
        }
        start = pos + w.len().max(1);
        while !hay.is_char_boundary(start) {
            start += 1;
        }
    }
    None
}

// ---------- Leitura de arquivos ----------

const SELF_PORT_KEYS: &[&str] = &["PORT", "SERVER_PORT", "APP_PORT", "HTTP_PORT", "VITE_PORT", "DEV_PORT", "WEB_PORT"];

fn scan_text(rel: &str, text: &str, kind: FileKind, u: &mut Unit, hosts: &mut BTreeMap<String, HostRef>) {
    for (i, raw) in text.lines().enumerate() {
        if raw.len() > 2000 {
            continue;
        }
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        // Rust: o módulo de testes costuma ficar no fim do arquivo.
        if line.starts_with("#[cfg(test)]") {
            break;
        }
        // Texto de exemplo em campos de formulário.
        if line.contains("placeholder") {
            continue;
        }
        let n = i as u32 + 1;
        let ev = |t: String| Evidence { file: rel.to_string(), line: n, text: t };
        if kind == FileKind::Env {
            scan_env_line(line, &ev, u, hosts);
            continue;
        }
        let comment = is_comment(line);
        if kind == FileKind::Compose {
            if let Some(port) = compose_port(line) {
                u.ports.push(PortDecl { port, explicit: true, evidence: ev(snippet(line)) });
                continue;
            }
        }
        let declares = !comment && declares_own_port(line, kind);
        if declares {
            if let Some(port) = declared_port(line).filter(|p| *p > 0) {
                u.ports.push(PortDecl { port, explicit: true, evidence: ev(snippet(line)) });
            }
        }
        for (port, _) in local_ports(line) {
            if declares || comment {
                continue;
            }
            u.refs.push(PortRef { port, evidence: ev(snippet(line)) });
        }
        if comment {
            continue;
        }
        if kind == FileKind::Html && !["fetch", "axios", "api", "xmlhttprequest", "websocket", "createclient"].iter().any(|k| line.to_lowercase().contains(k)) {
            continue;
        }
        for (host, port) in urls(line) {
            add_host(hosts, u, &host, port, ev(snippet(line)));
        }
    }
}

fn scan_env_line(line: &str, ev: &dyn Fn(String) -> Evidence, u: &mut Unit, hosts: &mut BTreeMap<String, HostRef>) {
    if line.starts_with('#') {
        return;
    }
    let line = line.strip_prefix("export ").unwrap_or(line);
    let Some((key, val)) = line.split_once('=') else { return };
    let key = key.trim();
    let val = val.trim().trim_matches(|c| c == '"' || c == '\'');
    if SELF_PORT_KEYS.contains(&key) {
        if let Ok(port) = val.parse::<u16>() {
            u.ports.push(PortDecl { port, explicit: true, evidence: ev(format!("{key}={port}")) });
        }
        return;
    }
    if key.ends_with("_PORT") {
        if let Ok(port) = val.parse::<u16>() {
            u.refs.push(PortRef { port, evidence: ev(format!("{key}={port}")) });
        }
        return;
    }
    for (host, port) in urls(val) {
        let shown = match port {
            Some(p) => format!("{key} → {host}:{p}"),
            None => format!("{key} → {host}"),
        };
        if is_local(&host) {
            if let Some(p) = port {
                u.refs.push(PortRef { port: p, evidence: ev(shown) });
            }
        } else {
            add_host(hosts, u, &host, port, ev(shown));
        }
    }
}

fn add_host(hosts: &mut BTreeMap<String, HostRef>, u: &mut Unit, host: &str, port: Option<u16>, ev: Evidence) {
    if is_local(host) {
        if let Some(p) = port {
            if !u.refs.iter().any(|r| r.port == p && r.evidence.file == ev.file && r.evidence.line == ev.line) {
                u.refs.push(PortRef { port: p, evidence: ev });
            }
        }
        return;
    }
    let Some((label, category)) = classify_host(host) else { return };
    let h = hosts.entry(host.to_string()).or_insert_with(|| HostRef { host: host.to_string(), label, category, evidence: vec![] });
    if h.evidence.len() < 4 && !h.evidence.iter().any(|e| e.file == ev.file && e.line == ev.line) {
        h.evidence.push(ev);
    }
}

fn is_comment(line: &str) -> bool {
    line.starts_with("//") || line.starts_with('#') || line.starts_with("/*") || line.starts_with('*') || line.starts_with("<!--") || line.starts_with("--") || line.starts_with("REM ") || line.starts_with("::")
}

/// Linha que configura ou anuncia a porta do próprio projeto.
fn declares_own_port(line: &str, kind: FileKind) -> bool {
    let l = line.to_lowercase();
    let listen = ["listen(", ".listen ", "bind(", "serve(", "app.run(", "uvicorn.run(", "run(host", "--port", "addr::from", "socketaddr", "tcplistener", "listenandserve", "server.listen", "with_port"]
        .iter()
        .any(|k| l.contains(k));
    let logs = ["console.log", "console.info", "println!", "print(", "logger.", "log.info", "info!(", "log::info"]
        .iter()
        .any(|k| l.contains(k))
        && ["listen", "running on", "running at", "rodando", "started", "iniciado", "ready on", "escutando", "ouvindo", "disponível em", "available at"].iter().any(|k| l.contains(k));
    let port_var = has_word(line, "PORT") && line.chars().any(|c| c.is_ascii_digit());
    let tool_cfg = kind == FileKind::ToolConfig && l.contains("port") && !l.contains("proxy") && !l.contains("target");
    listen || logs || port_var || tool_cfg
}

fn has_word(s: &str, w: &str) -> bool {
    find_word(s, w).is_some()
}

/// Porta declarada na linha: `localhost:N` se houver, senão o primeiro número plausível.
fn declared_port(line: &str) -> Option<u16> {
    if let Some((p, _)) = local_ports(line).into_iter().next() {
        return Some(p);
    }
    numbers(line).into_iter().find(|n| (1024..=65535).contains(n) || *n == 80 || *n == 443 || *n == 8080).map(|n| n as u16)
}

fn numbers(s: &str) -> Vec<u32> {
    // Ignora números colados em letras ou pontos (versões, hex, nomes como node18).
    let chars: Vec<char> = s.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i < chars.len() {
        if !chars[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        let start = i;
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
        let before = if start > 0 { Some(chars[start - 1]) } else { None };
        let after = chars.get(i).copied();
        let glued_before = before.map(|c| c.is_alphanumeric() || "._#".contains(c)).unwrap_or(false);
        let glued_after = after.map(|c| c.is_alphanumeric() || c == '.').unwrap_or(false);
        if !glued_before && !glued_after && i - start <= 5 {
            if let Ok(n) = chars[start..i].iter().collect::<String>().parse() {
                out.push(n);
            }
        }
    }
    out
}

/// `--port 5173`, `--port=5173`, `-p 3000`, `PORT=3000 node ...`
fn cli_port(cmd: &str) -> Option<u16> {
    let toks: Vec<&str> = cmd.split_whitespace().collect();
    for (i, t) in toks.iter().enumerate() {
        if let Some(v) = t.strip_prefix("--port=").or_else(|| t.strip_prefix("PORT=")) {
            if let Ok(p) = v.trim_matches(|c| c == '"' || c == '\'').parse::<u16>() {
                return Some(p);
            }
        }
        if (*t == "--port" || *t == "-p" || *t == "--listen" || *t == "-l") && i + 1 < toks.len() {
            if let Ok(p) = toks[i + 1].trim_matches(|c| c == '"' || c == '\'').parse::<u16>() {
                if p >= 80 {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// `- "5432:5432"` ou `- 8080:80` (porta do host) num docker compose.
fn compose_port(line: &str) -> Option<u16> {
    let v = line.strip_prefix('-')?.trim().trim_matches(|c| c == '"' || c == '\'');
    let parts: Vec<&str> = v.split(':').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let host = parts[parts.len() - 2];
    let container = parts[parts.len() - 1].split('/').next()?;
    container.parse::<u16>().ok()?;
    host.parse::<u16>().ok()
}

const LOCAL_HOSTS: &[&str] = &["localhost", "127.0.0.1", "0.0.0.0", "[::1]", "::1", "host.docker.internal"];

fn is_local(h: &str) -> bool {
    LOCAL_HOSTS.contains(&h)
}

/// Todas as ocorrências de `localhost:PORTA` (e afins) na linha.
fn local_ports(line: &str) -> Vec<(u16, usize)> {
    let lower = line.to_lowercase();
    let mut out = vec![];
    for h in LOCAL_HOSTS {
        let needle = format!("{h}:");
        let mut start = 0;
        while let Some(off) = lower[start..].find(&needle) {
            let pos = start + off;
            let digits: String = lower[pos + needle.len()..].chars().take_while(|c| c.is_ascii_digit()).collect();
            if let Ok(p) = digits.parse::<u16>() {
                if p > 0 && !out.iter().any(|(q, _)| *q == p) {
                    out.push((p, pos));
                }
            }
            start = pos + needle.len();
        }
    }
    out
}

const SCHEMES: &[&str] = &[
    "https://", "http://", "wss://", "ws://", "postgres://", "postgresql://", "mongodb+srv://", "mongodb://", "rediss://",
    "redis://", "mysql://", "amqps://", "amqp://", "mqtt://",
];

/// Hosts (sem usuário/senha) de URLs na linha.
fn urls(line: &str) -> Vec<(String, Option<u16>)> {
    let lower = line.to_lowercase();
    let mut out: Vec<(String, Option<u16>)> = vec![];
    let mut start = 0;
    while let Some(off) = lower[start..].find("://") {
        let pos = start + off;
        start = pos + 3;
        let scheme_start = lower[..pos].rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '+')).map(|i| i + 1).unwrap_or(0);
        let scheme = format!("{}://", &lower[scheme_start..pos]);
        if !SCHEMES.contains(&scheme.as_str()) {
            continue;
        }
        let rest = &lower[pos + 3..];
        let end = rest.find(|c: char| "/?#\"'` )(,;<>\\${}|*".contains(c) || c.is_whitespace()).unwrap_or(rest.len());
        let mut auth = &rest[..end];
        if let Some(at) = auth.rfind('@') {
            auth = &auth[at + 1..];
        }
        if auth.is_empty() || auth.contains('%') {
            continue;
        }
        let (host, port) = if let Some(stripped) = auth.strip_prefix('[') {
            let (h, p) = stripped.split_once(']').unwrap_or((stripped, ""));
            (format!("[{h}]"), p.strip_prefix(':').and_then(|x| x.parse().ok()))
        } else {
            match auth.rsplit_once(':') {
                Some((h, p)) => (h.to_string(), p.parse::<u16>().ok()),
                None => (auth.to_string(), None),
            }
        };
        let port = port.or(match scheme.as_str() {
            "postgres://" | "postgresql://" => Some(5432),
            "redis://" | "rediss://" => Some(6379),
            "mongodb://" => Some(27017),
            "mysql://" => Some(3306),
            "amqp://" => Some(5672),
            _ => None,
        });
        if !out.iter().any(|(h, _)| *h == host) {
            out.push((host, port));
        }
    }
    out
}

const IGNORED_DOMAINS: &[&str] = &[
    "w3.org", "schema.org", "json-schema.org", "github.com", "githubusercontent.com", "github.io", "gitlab.com", "npmjs.com",
    "npmjs.org", "unpkg.com", "jsdelivr.net", "cdnjs.cloudflare.com", "fonts.googleapis.com", "fonts.gstatic.com",
    "gstatic.com", "mozilla.org", "stackoverflow.com", "example.com", "example.org", "example.net", "opensource.org",
    "creativecommons.org", "apache.org", "shields.io", "docs.rs", "crates.io", "rust-lang.org", "pypi.org", "python.org",
    "nodejs.org", "reactjs.org", "react.dev", "vuejs.org", "svelte.dev", "vitejs.dev", "vite.dev", "tauri.app",
    "tailwindcss.com", "typescriptlang.org", "eslint.org", "prettier.io", "youtube.com", "youtu.be", "twitter.com",
    "x.com", "facebook.com", "instagram.com", "wa.me", "whatsapp.com", "t.me", "linkedin.com", "google.com", "goo.gl",
    "bit.ly", "wikipedia.org", "microsoft.com", "aka.ms", "apple.com", "unsplash.com", "placeholder.com", "placehold.co",
    "picsum.photos", "googletagmanager.com", "google-analytics.com", "gravatar.com", "jquery.com", "bootstrapcdn.com",
    "fontawesome.com", "go.dev", "golang.org", "pkg.go.dev", "deno.land", "jsr.io", "esm.sh", "skypack.dev", "yarnpkg.com",
    "rustup.rs", "visualstudio.com", "code.visualstudio.com", "sentry.io", "gnu.org", "mit-license.org", "vercel.com",
    "netlify.com", "supabase.com", "openai.com", "anthropic.com", "docs.anthropic.com", "tiktok.com", "spotify.com",
    "fonts.cdnfonts.com", "cloudflare.com", "localtest.me", "your-domain.com", "seudominio.com", "dominio.com",
];

/// Nome e categoria de um host externo; None para links de documentação, CDN, redes sociais etc.
fn classify_host(host: &str) -> Option<(String, String)> {
    let h = host.trim_end_matches('.');
    if !h.contains('.') || h.len() > 120 || !h.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '[' || c == ']' || c == ':') {
        return None;
    }
    let tld = h.rsplit('.').next().unwrap_or("");
    let is_ip = h.split('.').count() == 4 && h.split('.').all(|x| x.parse::<u8>().is_ok());
    if !is_ip && (tld.len() < 2 || !tld.chars().all(|c| c.is_ascii_alphabetic())) {
        return None;
    }
    if ["your", "seu-", "sua-", "xxx", "example", "exemplo", "placeholder", "dummy", "changeme"].iter().any(|k| h.contains(k)) {
        return None;
    }
    if is_ip {
        let lan = h.starts_with("192.168.") || h.starts_with("10.") || (h.starts_with("172.") && h.split('.').nth(1).and_then(|x| x.parse::<u8>().ok()).map(|x| (16..=31).contains(&x)).unwrap_or(false));
        return Some((format!("{} {h}", if lan { "Rede local" } else { "IP" }), "lan".into()));
    }
    let ends = |d: &str| h == d || h.ends_with(&format!(".{d}"));
    let sub = h.split('.').next().unwrap_or("");
    let known: &[(&str, &str, &str)] = &[
        ("supabase.co", "Supabase", "database"),
        ("supabase.in", "Supabase", "database"),
        ("api.openai.com", "OpenAI", "ai"),
        ("api.anthropic.com", "Anthropic", "ai"),
        ("generativelanguage.googleapis.com", "Google Gemini", "ai"),
        ("api.groq.com", "Groq", "ai"),
        ("api.mistral.ai", "Mistral", "ai"),
        ("openrouter.ai", "OpenRouter", "ai"),
        ("huggingface.co", "Hugging Face", "ai"),
        ("api.replicate.com", "Replicate", "ai"),
        ("api.elevenlabs.io", "ElevenLabs", "ai"),
        ("api.deepseek.com", "DeepSeek", "ai"),
        ("discord.com", "Discord", "messaging"),
        ("discordapp.com", "Discord", "messaging"),
        ("api.telegram.org", "Telegram", "messaging"),
        ("graph.facebook.com", "Meta Graph API", "messaging"),
        ("graph.instagram.com", "Instagram API", "messaging"),
        ("api.twilio.com", "Twilio", "messaging"),
        ("api.resend.com", "Resend", "messaging"),
        ("api.sendgrid.com", "SendGrid", "messaging"),
        ("slack.com", "Slack", "messaging"),
        ("api.github.com", "GitHub API", "api"),
        ("firebaseio.com", "Firebase", "database"),
        ("firebaseapp.com", "Firebase", "hosting"),
        ("firestore.googleapis.com", "Firestore", "database"),
        ("googleapis.com", "Google APIs", "api"),
        ("mongodb.net", "MongoDB Atlas", "database"),
        ("neon.tech", "Neon", "database"),
        ("upstash.io", "Upstash", "database"),
        ("planetscale.com", "PlanetScale", "database"),
        ("turso.io", "Turso", "database"),
        ("api.stripe.com", "Stripe", "payments"),
        ("api.mercadopago.com", "Mercado Pago", "payments"),
        ("vercel.app", "Vercel", "hosting"),
        ("netlify.app", "Netlify", "hosting"),
        ("onrender.com", "Render", "hosting"),
        ("railway.app", "Railway", "hosting"),
        ("up.railway.app", "Railway", "hosting"),
        ("herokuapp.com", "Heroku", "hosting"),
        ("fly.dev", "Fly.io", "hosting"),
        ("workers.dev", "Cloudflare Workers", "hosting"),
        ("pages.dev", "Cloudflare Pages", "hosting"),
        ("ngrok-free.app", "ngrok", "hosting"),
        ("ngrok.io", "ngrok", "hosting"),
        ("ngrok.app", "ngrok", "hosting"),
        ("api.spotify.com", "Spotify API", "api"),
        ("api.notion.com", "Notion API", "api"),
        ("sheets.googleapis.com", "Google Sheets", "api"),
        ("api.cloudinary.com", "Cloudinary", "api"),
        ("res.cloudinary.com", "Cloudinary", "api"),
    ];
    let mut best: Option<&(&str, &str, &str)> = None;
    for k in known {
        if ends(k.0) && best.map(|b| k.0.len() > b.0.len()).unwrap_or(true) {
            best = Some(k);
        }
    }
    if let Some((d, label, cat)) = best {
        // Projeto específico (ex.: abcd.supabase.co, meu-app.vercel.app).
        let named = ["supabase.co", "supabase.in", "vercel.app", "netlify.app", "onrender.com", "herokuapp.com", "fly.dev", "workers.dev", "pages.dev", "firebaseio.com", "firebaseapp.com", "up.railway.app", "railway.app"];
        let label = if named.contains(d) && h != *d { format!("{label} · {sub}") } else { label.to_string() };
        return Some((label, cat.to_string()));
    }
    if IGNORED_DOMAINS.iter().any(|d| ends(d)) {
        return None;
    }
    Some((h.to_string(), if sub.starts_with("api") || h.contains(".api.") { "api" } else { "external" }.into()))
}

/// Trecho curto da linha, sem senhas e tokens.
pub fn snippet(line: &str) -> String {
    let mut s: String = line.split_whitespace().collect::<Vec<_>>().join(" ");
    // usuário:senha@ em URLs
    let mut out = String::with_capacity(s.len());
    let mut rest = s.as_str();
    while let Some(i) = rest.find("://") {
        out.push_str(&rest[..i + 3]);
        rest = &rest[i + 3..];
        let end = rest.find(|c: char| "/?#\"'` ".contains(c)).unwrap_or(rest.len());
        if let Some(at) = rest[..end].rfind('@') {
            out.push_str("•••@");
            rest = &rest[at + 1..];
        }
    }
    out.push_str(rest);
    s = out;
    // Tokens longos (chaves, JWT).
    let masked: Vec<String> = s
        .split_inclusive(|c: char| !(c.is_ascii_alphanumeric() || "-_.".contains(c)))
        .map(|tok| {
            let core: String = tok.chars().filter(|c| c.is_ascii_alphanumeric() || "-_.".contains(*c)).collect();
            let has_digit = core.chars().any(|c| c.is_ascii_digit());
            let has_alpha = core.chars().any(|c| c.is_ascii_alphabetic());
            let jwt = core.starts_with("eyJ") && core.len() >= 20;
            if jwt || (core.len() >= 28 && has_digit && has_alpha && !core.contains('.')) {
                tok.replace(&core, "•••")
            } else {
                tok.to_string()
            }
        })
        .collect();
    let s = masked.concat();
    // Valores de chaves que parecem segredo.
    let lower = s.to_lowercase();
    let secret = ["password", "senha", "secret", "token", "apikey", "api_key", "service_role", "private_key", "anon_key"].iter().any(|k| lower.contains(k));
    let s = if secret {
        match s.find(['=', ':']) {
            Some(i) if !s[i + 1..].trim_start().starts_with("//") => format!("{}{} •••", &s[..i], &s[i..i + 1]),
            _ => s,
        }
    } else {
        s
    };
    if s.chars().count() > 140 {
        format!("{}…", s.chars().take(139).collect::<String>())
    } else {
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::{create_dir_all, write};

    fn unit_by<'a>(a: &'a Analysis, end: &str) -> &'a Unit {
        a.units.iter().find(|u| u.path.ends_with(end)).unwrap_or_else(|| panic!("sem unidade {end}"))
    }

    #[test]
    fn finds_ports_refs_hosts_and_deps() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        // API: sobe na 3000, usa Supabase e OpenAI.
        create_dir_all(r.join("api/src")).unwrap();
        write(r.join("api/package.json"), r#"{"name":"@igreja/api","scripts":{"dev":"node src/index.js"},"dependencies":{"express":"4"}}"#).unwrap();
        write(r.join("api/src/index.js"), "const PORT = process.env.PORT || 3000;\napp.listen(PORT, () => console.log(`rodando em http://localhost:${PORT}`));\nconst s = createClient('https://abcdefghijklmnop.supabase.co', key);\n// docs: https://github.com/x/y\nfetch('https://api.openai.com/v1/chat')").unwrap();
        write(r.join("api/.env"), "SUPABASE_URL=https://abcdefghijklmnop.supabase.co\nDATABASE_URL=postgres://user:senhaSecreta@db.exemplo-real.com:6543/x\nSERVICE_ROLE_KEY=eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9abc123def456").unwrap();
        // Site: Vite (5173 padrão), chama a API na 3000, depende do pacote da API.
        create_dir_all(r.join("site/src")).unwrap();
        write(r.join("site/package.json"), r#"{"name":"site","scripts":{"dev":"vite"},"dependencies":{"@igreja/api":"workspace:*"},"devDependencies":{"vite":"5"}}"#).unwrap();
        write(r.join("site/src/api.ts"), "export const BASE = import.meta.env.VITE_API ?? 'http://localhost:3000/api';").unwrap();
        write(r.join("site/README.md"), "# Site\nUsa o bot-escala para montar as escalas.").unwrap();
        // Bot com Cargo + caminho local + porta pelo compose
        create_dir_all(r.join("bot-escala/src")).unwrap();
        write(r.join("bot-escala/Cargo.toml"), "[package]\nname = \"bot-escala\"\n[dependencies]\nutil = { path = \"../util\" }\n").unwrap();
        write(r.join("bot-escala/src/main.rs"), "fn main(){ let _ = \"https://abcdefghijklmnop.supabase.co\"; }").unwrap();
        write(r.join("bot-escala/docker-compose.yml"), "services:\n  db:\n    image: postgres\n    ports:\n      - \"5432:5432\"\n").unwrap();
        create_dir_all(r.join("util/src")).unwrap();
        write(r.join("util/Cargo.toml"), "[package]\nname = \"util\"\n").unwrap();

        let projects: Vec<Project> = ["api", "site", "bot-escala", "util"].iter().map(|n| crate::projects::detect(&r.join(n))).collect();
        let a = analyze(&projects);

        let api = unit_by(&a, "api");
        assert!(api.ports.iter().any(|p| p.port == 3000 && p.explicit), "{:?}", api.ports);
        assert!(api.refs.is_empty(), "a própria porta não é referência: {:?}", api.refs);
        let hosts: Vec<&str> = api.hosts.iter().map(|h| h.host.as_str()).collect();
        assert!(hosts.contains(&"abcdefghijklmnop.supabase.co") && hosts.contains(&"api.openai.com"), "{hosts:?}");
        assert!(!hosts.contains(&"github.com"));
        let sup = api.hosts.iter().find(|h| h.host.ends_with("supabase.co")).unwrap();
        assert_eq!(sup.label, "Supabase · abcdefghijklmnop");
        // Nada de segredo nas evidências.
        let all: String = api.hosts.iter().flat_map(|h| h.evidence.iter().map(|e| e.text.clone())).collect::<Vec<_>>().join("\n");
        assert!(!all.contains("senhaSecreta") && !all.contains("eyJhbGci"), "{all}");

        let site = unit_by(&a, "site");
        assert!(site.ports.iter().any(|p| p.port == 5173 && !p.explicit));
        assert_eq!(site.refs.iter().map(|r| r.port).collect::<Vec<_>>(), vec![3000]);

        let bot = unit_by(&a, "bot-escala");
        assert!(bot.ports.iter().any(|p| p.port == 5432 && p.explicit));

        let dep = a.edges.iter().find(|e| e.kind == "dependency" && e.from.ends_with("site")).expect("site → api");
        assert!(dep.to.ends_with("api") && dep.confidence == "confirmed");
        let path_dep = a.edges.iter().find(|e| e.from.ends_with("bot-escala") && e.to.ends_with("util")).expect("bot → util");
        assert_eq!(path_dep.confidence, "confirmed");
        let mention = a.edges.iter().find(|e| e.kind == "mention").expect("menção no README");
        assert!(mention.from.ends_with("site") && mention.to.ends_with("bot-escala") && mention.confidence == "hypothesis");
    }

    #[test]
    fn parts_are_units() {
        let d = tempfile::tempdir().unwrap();
        let lyra = d.path().join("Lyra");
        create_dir_all(lyra.join("server")).unwrap();
        create_dir_all(lyra.join("controller")).unwrap();
        write(lyra.join("server/package.json"), r#"{"scripts":{"start":"node index.js"}}"#).unwrap();
        write(lyra.join("server/index.js"), "server.listen(8080)").unwrap();
        write(lyra.join("controller/package.json"), r#"{"scripts":{"start":"node c.js"}}"#).unwrap();
        write(lyra.join("controller/c.js"), "const ws = new WebSocket('ws://localhost:8080')").unwrap();
        let p = crate::projects::detect(&lyra);
        let a = analyze(&[p]);
        assert_eq!(a.units.len(), 3);
        let server = unit_by(&a, "server");
        assert_eq!(server.parent.as_deref().map(|x| x.ends_with("Lyra")), Some(true));
        assert!(server.ports.iter().any(|p| p.port == 8080));
        let ctrl = unit_by(&a, "controller");
        assert_eq!(ctrl.refs.iter().map(|r| r.port).collect::<Vec<_>>(), vec![8080]);
        // A raiz não conta os arquivos das partes.
        let root = a.units.iter().find(|u| u.parent.is_none()).unwrap();
        assert!(root.refs.is_empty() && root.ports.is_empty());
    }

    /// Diagnóstico manual: ECO_DIR=/pasta cargo test eco_dump -- --ignored --nocapture
    #[test]
    #[ignore]
    fn eco_dump() {
        let Ok(dir) = std::env::var("ECO_DIR") else { return };
        let mut c = crate::config::Config::default();
        c.roots.push(dir);
        let a = analyze(&crate::projects::collect(&c));
        println!("{}", serde_json::to_string_pretty(&a).unwrap());
    }

    #[test]
    fn helpers() {
        assert_eq!(cli_port("vite --port 5174"), Some(5174));
        assert_eq!(cli_port("next dev -p 3001"), Some(3001));
        assert_eq!(cli_port("cross-env PORT=4000 node x"), Some(4000));
        assert_eq!(cli_port("vite build"), None);
        assert_eq!(compose_port("- \"5432:5432\""), Some(5432));
        assert_eq!(compose_port("- 8080:80/tcp"), Some(8080));
        assert_eq!(compose_port("- 127.0.0.1:6379:6379"), Some(6379));
        assert_eq!(compose_port("- node_modules"), None);
        assert_eq!(urls("x = 'postgres://u:p@db.host.com/x'"), vec![("db.host.com".to_string(), Some(5432))]);
        assert_eq!(urls("fetch(`http://localhost:3000/a`)"), vec![("localhost".to_string(), Some(3000))]);
        assert_eq!(local_ports("ws://127.0.0.1:8080 e localhost:5173").iter().map(|x| x.0).collect::<Vec<_>>(), vec![5173, 8080]);
        assert!(classify_host("cdn.jsdelivr.net").is_none());
        assert!(classify_host("your-project.supabase.co").is_none());
        assert_eq!(classify_host("meu-app.vercel.app").unwrap().0, "Vercel · meu-app");
        assert_eq!(classify_host("192.168.0.10").unwrap().1, "lan");
        assert_eq!(declared_port("app.run(host='0.0.0.0', port=5000)"), Some(5000));
        assert_eq!(numbers("v1.2.3 node18 3000"), vec![3000]);
        let s = snippet("const db = 'postgres://admin:SuperSecreta@host.com:5432/x'");
        assert!(!s.contains("SuperSecreta") && s.contains("•••@host.com"), "{s}");
        let s = snippet("OPENAI_API_KEY: sk-proj-abcdefghijklmnopqrstuvwxyz0123456789");
        assert!(!s.contains("abcdefghij"), "{s}");
        assert_eq!(find_word("superlyra lyra", "lyra"), Some(10));
        assert_eq!(find_word("usa o lyra-server", "lyra"), Some(6));
    }
}
