// "Instalar site como app": cria atalhos que abrem o site numa janela própria do Orla.

use std::path::{Path, PathBuf};

/// Nome que o Windows aceita como nome de arquivo.
pub fn safe_name(s: &str) -> String {
    let n: String = s.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { ' ' } else { c }).collect();
    let n: String = n.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(60).collect();
    let n = n.trim_matches(['.', ' ']).to_string();
    if n.is_empty() { "Site".into() } else { n }
}

/// Um .ico pode guardar um PNG direto: basta o cabeçalho.
pub fn write_ico(png: &[u8], to: &Path) -> std::io::Result<()> {
    if png.len() < 24 || !png.starts_with(b"\x89PNG") {
        return Err(std::io::Error::other("ícone inválido"));
    }
    let side = |i: usize| match u32::from_be_bytes([png[i], png[i + 1], png[i + 2], png[i + 3]]) {
        n if n < 256 => n as u8,
        _ => 0,
    };
    let mut b = vec![0, 0, 1, 0, 1, 0, side(16), side(20), 0, 0, 1, 0, 32, 0];
    b.extend((png.len() as u32).to_le_bytes());
    b.extend(22u32.to_le_bytes());
    b.extend(png);
    std::fs::write(to, b)
}

#[cfg(windows)]
pub fn shortcut(exe: &Path, url: &str, icon: Option<&Path>, name: &str, folders: &[PathBuf]) -> Result<(), String> {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::System::Com::*;
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    let (exe, name, folders) = (exe.to_path_buf(), safe_name(name), folders.to_vec());
    let (url, icon) = (url.to_string(), icon.map(Path::to_path_buf));
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let run = || -> windows::core::Result<()> {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            link.SetPath(&HSTRING::from(exe.as_path()))?;
            // Url já vem normalizada (aspas e espaços codificados).
            link.SetArguments(&HSTRING::from(format!("--app=\"{url}\"")))?;
            link.SetIconLocation(&HSTRING::from(icon.as_deref().unwrap_or(&exe)), 0)?;
            for f in &folders {
                link.cast::<IPersistFile>()?.Save(&HSTRING::from(f.join(format!("{name}.lnk")).as_path()), true)?;
            }
            Ok(())
        };
        let r = run().map_err(|e| e.message());
        CoUninitialize();
        r
    })
    .join()
    .map_err(|_| "falhou".to_string())?
}

#[cfg(not(windows))]
pub fn shortcut(_: &Path, _: &str, _: Option<&Path>, _: &str, _: &[PathBuf]) -> Result<(), String> {
    Err("ainda não disponível neste sistema".into())
}

#[cfg(test)]
mod tests {
    #[test]
    fn nomes_de_arquivo() {
        assert_eq!(super::safe_name("a/b: \"c\"?"), "a b c");
        assert_eq!(super::safe_name(" .. "), "Site");
    }

    #[cfg(windows)]
    #[test]
    fn cria_atalho() {
        let d = std::env::temp_dir();
        let exe = std::env::current_exe().unwrap();
        let n = format!("orla-teste-{}", std::process::id());
        super::shortcut(&exe, "https://example.com/", None, &n, &[d.clone()]).unwrap();
        let f = d.join(format!("{n}.lnk"));
        assert!(f.exists());
        std::fs::remove_file(f).unwrap();
    }
}
