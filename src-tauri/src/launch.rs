#![cfg_attr(not(windows), allow(dead_code, unused_imports))]
//! Abre terminais, editor e Explorer.

use crate::config::{Editor, Settings, Shell, Terminal};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Um terminal a abrir: pasta, comando opcional e título da aba/janela.
#[derive(Debug, Clone)]
pub struct Tab {
    pub dir: PathBuf,
    pub command: Option<String>,
    pub title: String,
}

/// Comando sem janela de console piscando (para git, taskkill etc.).
pub fn hidden_command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    c.creation_flags(CREATE_NO_WINDOW);
    c.stdin(Stdio::null());
    c
}

fn check_dir(dir: &Path) -> Result<(), String> {
    if dir.is_dir() {
        Ok(())
    } else {
        Err(format!("A pasta não existe mais: {}", dir.display()))
    }
}

/// Abre um ou mais terminais. Com Windows Terminal, vários ficam como abas da mesma janela.
/// Retorna um aviso quando precisou usar outro terminal.
pub fn open_tabs(tabs: &[Tab], settings: &Settings, new_window: bool) -> Result<Option<String>, String> {
    if tabs.is_empty() {
        return Ok(None);
    }
    for t in tabs {
        check_dir(&t.dir)?;
    }
    imp::open_tabs(tabs, settings, new_window)
}

/// Texto para o título: sem caracteres que confundem cmd/wt.
pub fn safe_title(t: &str) -> String {
    let s: String = t
        .chars()
        .filter(|c| !matches!(c, '&' | '|' | '<' | '>' | '^' | '"' | ';' | '%' | '\n' | '\r'))
        .collect();
    let s = s.trim().to_string();
    if s.is_empty() { "terminal".into() } else { s }
}

/// Script PowerShell codificado para `-EncodedCommand` (UTF-16LE em base64): evita qualquer
/// problema de aspas no comando do usuário.
pub fn ps_encoded(title: &str, command: Option<&str>) -> String {
    use base64::Engine;
    let mut script = format!("$Host.UI.RawUI.WindowTitle = '{}'", title.replace('\'', "''"));
    if let Some(c) = command.filter(|c| !c.trim().is_empty()) {
        script.push('\n');
        script.push_str(c);
    }
    let bytes: Vec<u8> = script.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

/// Argumentos do shell para rodar dentro do Windows Terminal.
pub fn shell_args(shell: Shell, tab: &Tab) -> Vec<String> {
    match shell {
        Shell::Powershell | Shell::Pwsh => {
            let exe = if shell == Shell::Pwsh { "pwsh.exe" } else { "powershell.exe" };
            let mut v = vec![exe.to_string(), "-NoLogo".into(), "-NoExit".into(), "-ExecutionPolicy".into(), "Bypass".into()];
            v.push("-EncodedCommand".into());
            v.push(ps_encoded(&tab.title, tab.command.as_deref()));
            v
        }
        Shell::Cmd => {
            let mut v = vec!["cmd.exe".to_string(), "/K".into()];
            if let Some(c) = tab.command.as_deref().filter(|c| !c.trim().is_empty()) {
                // O Windows Terminal usa ";" para separar comandos: precisa escapar.
                v.push(c.replace(';', "\\;"));
            }
            v
        }
    }
}

/// Monta a linha do `wt.exe` com uma aba por item, todas na mesma janela.
pub fn wt_args(tabs: &[Tab], shell: Shell, window: &str) -> Vec<String> {
    let mut args = vec!["-w".to_string(), window.to_string()];
    for (i, t) in tabs.iter().enumerate() {
        if i > 0 {
            args.push(";".into());
        }
        args.push("nt".into());
        args.push("-d".into());
        args.push(wt_dir(&t.dir));
        args.push("--title".into());
        args.push(safe_title(&t.title));
        args.push("--suppressApplicationTitle".into());
        args.extend(shell_args(shell, t));
    }
    args
}

/// O Windows Terminal se perde com barra no final dentro de aspas (`"C:\x\"`).
fn wt_dir(dir: &Path) -> String {
    let s = dir.display().to_string().replace(';', "\\;");
    let t = s.trim_end_matches(['\\', '/']);
    if t.ends_with(':') { format!("{t}\\.") } else { t.to_string() }
}

pub fn open_editor(dir: &Path, editor: Editor) -> Result<(), String> {
    check_dir(dir)?;
    imp::open_editor(dir, editor)
}

pub fn open_explorer(dir: &Path) -> Result<(), String> {
    check_dir(dir)?;
    imp::open_explorer(dir)
}

/// Arquivo no programa padrão do Windows (explorer.exe resolve a associação).
pub fn open_file(file: &Path) -> Result<(), String> {
    imp::open_explorer(file)
}

#[cfg(windows)]
mod imp {
    use super::*;

    fn spawn(mut c: Command) -> std::io::Result<()> {
        c.spawn().map(|_| ())
    }

    fn console(shell: Shell, tab: &Tab) -> Command {
        match shell {
            Shell::Cmd => {
                let mut c = Command::new("cmd.exe");
                let mut line = format!("/K title {}", safe_title(&tab.title));
                if let Some(cmd) = tab.command.as_deref().filter(|c| !c.trim().is_empty()) {
                    line.push_str(" & ");
                    line.push_str(cmd);
                }
                c.raw_arg(line);
                c.current_dir(&tab.dir).creation_flags(CREATE_NEW_CONSOLE);
                c
            }
            _ => {
                let exe = if shell == Shell::Pwsh { "pwsh.exe" } else { "powershell.exe" };
                let mut c = Command::new(exe);
                c.args(["-NoLogo", "-NoExit", "-ExecutionPolicy", "Bypass", "-EncodedCommand"]);
                c.arg(ps_encoded(&tab.title, tab.command.as_deref()));
                c.current_dir(&tab.dir).creation_flags(CREATE_NEW_CONSOLE);
                c
            }
        }
    }

    fn open_consoles(tabs: &[Tab], shell: Shell) -> Result<Option<String>, String> {
        let mut warning = None;
        for t in tabs {
            match spawn(console(shell, t)) {
                Ok(()) => {}
                Err(_) if shell == Shell::Pwsh => {
                    spawn(console(Shell::Powershell, t)).map_err(|e| format!("Não foi possível abrir o PowerShell: {e}"))?;
                    warning = Some("PowerShell 7 (pwsh) não encontrado; usei o Windows PowerShell.".into());
                }
                Err(e) => return Err(format!("Não foi possível abrir o terminal: {e}")),
            }
        }
        Ok(warning)
    }

    pub fn open_tabs(tabs: &[Tab], s: &Settings, new_window: bool) -> Result<Option<String>, String> {
        match s.terminal {
            Terminal::Wt => {
                let window = if new_window || !s.wt_reuse_window { "new" } else { "0" };
                let mut c = Command::new("wt.exe");
                c.args(wt_args(tabs, s.shell, window));
                match spawn(c) {
                    Ok(()) => Ok(None),
                    Err(_) => {
                        let w = open_consoles(tabs, s.shell)?;
                        Ok(Some(w.unwrap_or_else(|| {
                            "Windows Terminal não encontrado; abri no terminal comum. Instale pela Microsoft Store ou troque nas configurações.".into()
                        })))
                    }
                }
            }
            Terminal::Powershell => open_consoles(tabs, Shell::Powershell),
            Terminal::Pwsh => open_consoles(tabs, Shell::Pwsh),
            Terminal::Cmd => open_consoles(tabs, Shell::Cmd),
        }
    }

    fn editor_candidates(editor: Editor) -> Vec<PathBuf> {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
        let pf = std::env::var_os("ProgramFiles").map(PathBuf::from);
        let mut v = vec![];
        match editor {
            Editor::Cursor => {
                if let Some(l) = &local {
                    v.push(l.join("Programs").join("cursor").join("Cursor.exe"));
                    v.push(l.join("Programs").join("Cursor").join("Cursor.exe"));
                }
                if let Some(p) = &pf {
                    v.push(p.join("Cursor").join("Cursor.exe"));
                }
            }
            Editor::Code => {
                if let Some(l) = &local {
                    v.push(l.join("Programs").join("Microsoft VS Code").join("Code.exe"));
                }
                if let Some(p) = &pf {
                    v.push(p.join("Microsoft VS Code").join("Code.exe"));
                }
            }
        }
        v
    }

    pub fn open_editor(dir: &Path, editor: Editor) -> Result<(), String> {
        let label = match editor {
            Editor::Cursor => "Cursor",
            Editor::Code => "VS Code",
        };
        if let Some(exe) = editor_candidates(editor).into_iter().find(|p| p.is_file()) {
            let mut c = Command::new(exe);
            c.arg(dir).current_dir(dir).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
            return spawn(c).map_err(|e| format!("Não foi possível abrir o {label}: {e}"));
        }
        // Atalho de linha de comando (code.cmd / cursor.cmd) no PATH.
        let cli = match editor {
            Editor::Cursor => "cursor",
            Editor::Code => "code",
        };
        let mut c = hidden_command("cmd.exe");
        c.raw_arg(format!("/C {cli} \"{}\"", dir.display()));
        c.current_dir(dir).stdout(Stdio::null()).stderr(Stdio::null());
        let status = c.status().map_err(|e| format!("Não foi possível abrir o {label}: {e}"))?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("{label} não encontrado. Instale ou troque o editor nas configurações."))
        }
    }

    pub fn open_explorer(dir: &Path) -> Result<(), String> {
        Command::new("explorer.exe")
            .arg(dir)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Não foi possível abrir o Explorer: {e}"))
    }
}

/// Fora do Windows (desenvolvimento e testes): roda o comando em segundo plano na pasta.
#[cfg(not(windows))]
mod imp {
    use super::*;

    pub fn open_tabs(tabs: &[Tab], _s: &Settings, _new_window: bool) -> Result<Option<String>, String> {
        for t in tabs {
            let cmd = t.command.clone().unwrap_or_else(|| "true".into());
            Command::new("sh")
                .arg("-c")
                .arg(cmd)
                .current_dir(&t.dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map_err(|e| e.to_string())?;
        }
        Ok(Some("Fora do Windows: comando rodando em segundo plano, sem janela.".into()))
    }

    pub fn open_editor(dir: &Path, editor: Editor) -> Result<(), String> {
        let cli = match editor {
            Editor::Cursor => "cursor",
            Editor::Code => "code",
        };
        Command::new(cli).arg(dir).spawn().map(|_| ()).map_err(|e| e.to_string())
    }

    pub fn open_explorer(dir: &Path) -> Result<(), String> {
        Command::new("xdg-open").arg(dir).spawn().map(|_| ()).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tab(cmd: Option<&str>) -> Tab {
        Tab { dir: PathBuf::from("C:\\Proj\\web\\"), command: cmd.map(String::from), title: "web · dev".into() }
    }

    #[test]
    fn encoded_command_is_utf16_base64() {
        use base64::Engine;
        let enc = ps_encoded("it's", Some("npm run dev"));
        let raw = base64::engine::general_purpose::STANDARD.decode(enc).unwrap();
        let units: Vec<u16> = raw.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let s = String::from_utf16(&units).unwrap();
        assert_eq!(s, "$Host.UI.RawUI.WindowTitle = 'it''s'\nnpm run dev");
    }

    #[test]
    fn wt_multi_tab() {
        let a = wt_args(&[tab(Some("npm run dev")), tab(None)], Shell::Cmd, "new");
        assert_eq!(&a[..2], &["-w", "new"]);
        assert_eq!(a.iter().filter(|x| *x == "nt").count(), 2);
        assert!(a.contains(&";".to_string()));
        assert!(a.contains(&"C:\\Proj\\web".to_string()));
        let ps = wt_args(&[tab(Some("a; b"))], Shell::Powershell, "0");
        assert!(ps.iter().any(|x| x == "-EncodedCommand"));
        let cmd = wt_args(&[tab(Some("a; b"))], Shell::Cmd, "0");
        assert_eq!(cmd.last().unwrap(), "a\\; b");
    }

    #[test]
    fn wt_root_dir() {
        assert_eq!(wt_dir(Path::new("C:\\")), "C:\\.");
    }

    /// Abre consoles de verdade no Windows e confere que o comando rodou na pasta certa.
    #[cfg(windows)]
    #[test]
    fn real_consoles_run_in_folder() {
        use crate::config::Settings;
        use std::time::{Duration, Instant};
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().join("pasta com espaço");
        std::fs::create_dir_all(&base).unwrap();
        let wait = |f: &Path| {
            let t = Instant::now();
            while t.elapsed() < Duration::from_secs(40) {
                // Consoles gravam na página de código local: lê sem exigir UTF-8.
                if let Ok(b) = std::fs::read(f) {
                    let s = String::from_utf8_lossy(&b).into_owned();
                    if !s.trim().is_empty() {
                        return s;
                    }
                }
                std::thread::sleep(Duration::from_millis(250));
            }
            panic!("o terminal não criou {}", f.display());
        };
        let cases: Vec<(Terminal, &str, &str)> = vec![
            (Terminal::Powershell, "ps.txt", "Set-Content -Path ps.txt -Value \"$PWD|a;b & 'c'\"; exit"),
            (Terminal::Cmd, "cmd.txt", "echo %CD%^|ok> cmd.txt & exit"),
        ];
        for (term, file, cmd) in cases {
            let settings = Settings { terminal: term, ..Default::default() };
            let tab = Tab { dir: base.clone(), command: Some(cmd.into()), title: "teste".into() };
            open_tabs(&[tab], &settings, false).unwrap();
            let out = wait(&base.join(file));
            println!("{term:?}: {out}");
            assert!(out.contains("pasta com espa"), "{term:?} rodou fora da pasta: {out}");
            if term == Terminal::Powershell {
                assert!(out.contains("a;b & 'c'"), "aspas/especiais quebraram: {out}");
            }
        }
    }

    /// Windows Terminal: duas abas numa chamada só (como num perfil), com PowerShell e CMD.
    #[cfg(windows)]
    #[test]
    fn real_windows_terminal_tabs() {
        use crate::config::Settings;
        use std::time::{Duration, Instant};
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("aba um");
        for shell in [Shell::Powershell, Shell::Cmd] {
            // PowerShell aceita até ";" no nome da pasta; no CMD dentro do WT, nomes comuns.
            let b = dir.path().join(if shell == Shell::Cmd { "aba dois" } else { "aba;dois" });
            std::fs::create_dir_all(&a).unwrap();
            std::fs::create_dir_all(&b).unwrap();
            let (ca, cb) = match shell {
                // Sem "exit": se a primeira aba fechar na hora, o WT fecha a janela antes de abrir a segunda.
                Shell::Cmd => ("echo ok> wt-a.txt", "echo ok> wt-b.txt"),
                _ => ("Set-Content wt-a.txt ok", "Set-Content wt-b.txt ok"),
            };
            let settings = Settings { terminal: Terminal::Wt, shell, ..Default::default() };
            let tabs = [
                Tab { dir: a.clone(), command: Some(ca.into()), title: "A".into() },
                Tab { dir: b.clone(), command: Some(cb.into()), title: "B".into() },
            ];
            let warn = open_tabs(&tabs, &settings, true).unwrap();
            println!("{shell:?}: aviso = {warn:?}");
            for f in [a.join("wt-a.txt"), b.join("wt-b.txt")] {
                let t = Instant::now();
                while !f.exists() && t.elapsed() < Duration::from_secs(40) {
                    std::thread::sleep(Duration::from_millis(250));
                }
                assert!(f.exists(), "{shell:?}: a aba não rodou o comando ({})", f.display());
                std::fs::remove_file(&f).unwrap();
            }
        }
    }

    #[test]
    fn missing_dir_is_an_error() {
        let tab = Tab { dir: PathBuf::from("/nao/existe/mesmo"), command: None, title: "x".into() };
        let e = open_tabs(&[tab], &Settings::default(), false).unwrap_err();
        assert!(e.contains("não existe"));
    }

    #[test]
    fn titles() {
        assert_eq!(safe_title("a & b; \"c\""), "a  b c");
        assert_eq!(safe_title("   "), "terminal");
    }
}
