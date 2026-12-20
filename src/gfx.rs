//! Perfis gráficos: o Aurora ajusta a configuração do emulador antes de abrir o jogo.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Serialize, Deserialize, Default, PartialEq, Debug)]
pub struct Gfx {
    /// 0 = padrão do emulador, 1..=6 = multiplicador de resolução.
    pub scale: u8,
    /// 0 = padrão, 1 = Vulkan, 2 = DirectX, 3 = OpenGL.
    pub backend: u8,
    /// 0 = padrão, 1 = ligado, 2 = desligado.
    pub vsync: u8,
}

fn cyc(v: u8, max: u8, d: i32) -> u8 {
    (v as i32 + d).rem_euclid(max as i32 + 1) as u8
}

impl Gfx {
    pub fn is_default(&self) -> bool {
        self.scale == 0 && self.backend == 0 && self.vsync == 0
    }
    pub fn scale_label(&self) -> String {
        if self.scale == 0 { "Padrão do emulador".into() } else { format!("{}x nativa", self.scale) }
    }
    pub fn backend_label(&self) -> &'static str {
        ["Padrão do emulador", "Vulkan", "DirectX", "OpenGL"][self.backend as usize % 4]
    }
    pub fn vsync_label(&self) -> &'static str {
        ["Padrão do emulador", "Ligado", "Desligado"][self.vsync as usize % 3]
    }
    pub fn cycle_scale(&mut self, d: i32) { self.scale = cyc(self.scale, 6, d); }
    pub fn cycle_backend(&mut self, d: i32) { self.backend = cyc(self.backend, 3, d); }
    pub fn cycle_vsync(&mut self, d: i32) { self.vsync = cyc(self.vsync, 2, d); }
    pub fn summary(&self) -> String {
        format!("{} · {} · VSync: {}", self.scale_label(), self.backend_label(), self.vsync_label())
    }
}

/// Valores originais do emulador, guardados antes da primeira alteração (emulador -> chave -> valor).
pub type Saved = HashMap<String, HashMap<String, String>>;

#[derive(Clone, Copy, PartialEq)]
enum Kind { Ini, Yaml, Qt }

struct Setting {
    kind: Kind,
    section: Option<&'static str>,
    key: &'static str,
    /// None = voltar ao valor original do emulador.
    val: Option<String>,
    quote: bool,
}

fn docs() -> PathBuf {
    directories::UserDirs::new().and_then(|u| u.document_dir().map(|p| p.to_path_buf())).unwrap_or_default()
}
fn appdata() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default()
}

pub fn config_path(emu: &str, exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    let c: Vec<PathBuf> = match emu {
        "pcsx2" => {
            let (a, b) = (dir.join("inis/PCSX2.ini"), docs().join("PCSX2/inis/PCSX2.ini"));
            if dir.join("portable.ini").exists() { vec![a, b] } else { vec![b, a] }
        }
        "rpcs3" => vec![dir.join("config/config.yml")],
        "ppsspp" => vec![dir.join("memstick/PSP/SYSTEM/ppsspp.ini"), docs().join("PPSSPP/PSP/SYSTEM/ppsspp.ini")],
        "xenia" => vec![dir.join("xenia-canary.config.toml"), dir.join("xenia.config.toml")],
        "ryujinx" => vec![dir.join("portable/Config.json"), appdata().join("Ryujinx/Config.json")],
        "eden" | "yuzu" | "suyu" | "citron" | "sudachi" => {
            vec![dir.join("user/config/qt-config.ini"), appdata().join(emu).join("config/qt-config.ini")]
        }
        _ => vec![],
    };
    c.into_iter().find(|p| p.exists())
}

fn settings_for(emu: &str, g: &Gfx) -> Vec<Setting> {
    let on = |b: u8, t: &str, f: &str| -> Option<String> { match b { 1 => Some(t.into()), 2 => Some(f.into()), _ => None } };
    let scale = if g.scale == 0 { None } else { Some(g.scale) };
    let mut v = vec![];
    match emu {
        "pcsx2" => {
            let s = Some("EmuCore/GS");
            v.push(Setting { kind: Kind::Ini, section: s, key: "upscale_multiplier", val: scale.map(|x| x.to_string()), quote: false });
            v.push(Setting { kind: Kind::Ini, section: s, key: "Renderer", val: match g.backend { 1 => Some("14".into()), 2 => Some("15".into()), 3 => Some("12".into()), _ => None }, quote: false });
            v.push(Setting { kind: Kind::Ini, section: s, key: "VsyncEnable", val: on(g.vsync, "true", "false"), quote: false });
        }
        "rpcs3" => {
            let s = Some("Video");
            v.push(Setting { kind: Kind::Yaml, section: s, key: "Resolution Scale", val: scale.map(|x| (x as u32 * 100).to_string()), quote: false });
            v.push(Setting { kind: Kind::Yaml, section: s, key: "Renderer", val: match g.backend { 1 => Some("Vulkan".into()), 2 => Some("D3D12".into()), 3 => Some("OpenGL".into()), _ => None }, quote: false });
            v.push(Setting { kind: Kind::Yaml, section: s, key: "VSync Mode", val: on(g.vsync, "Enabled", "Disabled"), quote: false });
        }
        "ppsspp" => {
            let s = Some("Graphics");
            v.push(Setting { kind: Kind::Ini, section: s, key: "InternalResolution", val: scale.map(|x| x.to_string()), quote: false });
            v.push(Setting { kind: Kind::Ini, section: s, key: "GraphicsBackend", val: match g.backend { 1 => Some("3 (VULKAN)".into()), 2 => Some("2 (DIRECT3D11)".into()), 3 => Some("0 (OPENGL)".into()), _ => None }, quote: false });
            v.push(Setting { kind: Kind::Ini, section: s, key: "VSync", val: on(g.vsync, "True", "False"), quote: false });
        }
        "xenia" => {
            for k in ["draw_resolution_scale_x", "draw_resolution_scale_y"] {
                v.push(Setting { kind: Kind::Ini, section: None, key: k, val: scale.map(|x| x.to_string()), quote: false });
            }
            v.push(Setting { kind: Kind::Ini, section: None, key: "gpu", val: match g.backend { 1 => Some("vulkan".into()), 2 => Some("d3d12".into()), _ => None }, quote: true });
            v.push(Setting { kind: Kind::Ini, section: None, key: "vsync", val: on(g.vsync, "true", "false"), quote: false });
        }
        "eden" | "yuzu" | "suyu" | "citron" | "sudachi" => {
            let s = Some("Renderer");
            v.push(Setting { kind: Kind::Qt, section: s, key: "backend", val: match g.backend { 1 => Some("1".into()), 3 => Some("0".into()), _ => None }, quote: false });
            v.push(Setting { kind: Kind::Qt, section: s, key: "use_vsync", val: on(g.vsync, "true", "false"), quote: false });
        }
        _ => {}
    }
    v
}

/// Troca o valor de `key` (dentro de `section`) e devolve (novo texto, valor antigo).
fn patch_text(text: &str, s: &Setting, newval: &str) -> Option<(String, String)> {
    let nl = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out: Vec<String> = vec![];
    let mut cur: Option<String> = None;
    let mut old = None;
    for line in text.lines() {
        let t = line.trim_start();
        let indent = &line[..line.len() - t.len()];
        let mut replaced = false;
        if s.kind == Kind::Yaml {
            if indent.is_empty() && !t.is_empty() && !t.starts_with('#') {
                cur = t.strip_suffix(':').map(|x| x.to_string());
            }
        } else if t.starts_with('[') && t.contains(']') {
            cur = Some(t[1..t.find(']').unwrap()].to_string());
        }
        let in_sec = match s.section { None => true, Some(sec) => cur.as_deref() == Some(sec) };
        if in_sec && old.is_none() {
            if s.kind == Kind::Yaml {
                if let Some(rest) = t.strip_prefix(s.key).and_then(|r| r.strip_prefix(':')) {
                    old = Some(rest.trim().to_string());
                    out.push(format!("{indent}{}: {newval}", s.key));
                    replaced = true;
                }
            } else if let Some(rest) = t.strip_prefix(s.key) {
                let r2 = rest.trim_start();
                if let Some(v) = r2.strip_prefix('=') {
                    let sep = if rest.starts_with(' ') { " = " } else { "=" };
                    let o = v.trim().trim_matches('"').to_string();
                    old = Some(o);
                    let nv = if s.quote { format!("\"{newval}\"") } else { newval.to_string() };
                    out.push(format!("{indent}{}{sep}{nv}", s.key));
                    replaced = true;
                }
            }
        }
        // Qt: "chave\default=true" -> false
        if !replaced && s.kind == Kind::Qt && in_sec {
            let dk = format!("{}\\default", s.key);
            if let Some(rest) = t.strip_prefix(dk.as_str()) {
                if rest.trim_start().starts_with('=') {
                    out.push(format!("{indent}{dk}=false"));
                    replaced = true;
                }
            }
        }
        if !replaced {
            out.push(line.to_string());
        }
    }
    let old = old?;
    let mut res = out.join(nl);
    if text.ends_with('\n') {
        res.push_str(nl);
    }
    Some((res, old))
}

fn apply_json(path: &Path, g: &Gfx, saved: &mut HashMap<String, String>) -> Result<usize, String> {
    let txt = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut v: serde_json::Value = serde_json::from_str(&txt).map_err(|e| e.to_string())?;
    let mut n = 0;
    let want: Vec<(&str, Option<serde_json::Value>)> = vec![
        ("res_scale", (g.scale != 0).then(|| serde_json::json!(g.scale))),
        ("graphics_backend", match g.backend { 1 => Some("Vulkan".into()), 3 => Some("OpenGl".into()), _ => None }),
        ("enable_vsync", match g.vsync { 1 => Some(true.into()), 2 => Some(false.into()), _ => None }),
    ];
    for (k, val) in want {
        let Some(cur) = v.get(k).cloned() else { continue };
        saved.entry(k.to_string()).or_insert_with(|| cur.to_string());
        let target = match val {
            Some(x) => x,
            None => match saved.get(k).and_then(|s| serde_json::from_str(s).ok()) { Some(x) => x, None => continue },
        };
        if cur != target {
            v[k] = target;
            n += 1;
        }
    }
    if n > 0 {
        std::fs::write(path, serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    }
    Ok(n)
}

/// Aplica o perfil no emulador. Devolve quantas opções foram alteradas.
pub fn apply(emu: &str, exe: &Path, g: &Gfx, saved: &mut Saved) -> Result<usize, String> {
    let Some(path) = config_path(emu, exe) else { return Err(format!("config. gráfica do {emu} não encontrada")) };
    let bak = path.with_extension(format!("{}.aurora.bak", path.extension().map(|e| e.to_string_lossy().to_string()).unwrap_or_default()));
    if !bak.exists() {
        let _ = std::fs::copy(&path, &bak);
    }
    let store = saved.entry(emu.to_string()).or_default();
    if emu == "ryujinx" {
        return apply_json(&path, g, store);
    }
    let mut text = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut n = 0;
    for s in settings_for(emu, g) {
        let id = format!("{}.{}", s.section.unwrap_or(""), s.key);
        let newval = match &s.val {
            Some(v) => v.clone(),
            None => match store.get(&id) { Some(o) => o.clone(), None => continue },
        };
        // Para restaurar, o valor original já vem sem aspas.
        if let Some((nt, old)) = patch_text(&text, &s, &newval) {
            store.entry(id).or_insert(old.clone());
            if old != newval {
                n += 1;
            }
            text = nt;
        }
    }
    if n > 0 {
        std::fs::write(&path, text).map_err(|e| e.to_string())?;
    }
    Ok(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dry(emu: &str, path: &str) {
        let Ok(mut text) = std::fs::read_to_string(path) else { println!("{emu}: arquivo ausente"); return };
        let g = Gfx { scale: 3, backend: 1, vsync: 2 };
        for s in settings_for(emu, &g) {
            let v = s.val.clone().unwrap_or_default();
            match patch_text(&text, &s, &v) {
                Some((nt, old)) => { println!("{emu}: {} {old:?} -> {v:?}", s.key); text = nt; }
                None => println!("{emu}: chave {} não encontrada", s.key),
            }
        }
    }

    #[test]
    fn real_configs() {
        let docs = std::env::var("USERPROFILE").unwrap();
        dry("pcsx2", &format!("{docs}\\Documents\\PCSX2\\inis\\PCSX2.ini"));
        dry("rpcs3", "D:\\PS3\\RPCS3\\config\\config.yml");
    }

    #[test]
    fn qt_and_restore() {
        let t = "[Renderer]\nbackend\\default=true\nbackend=0\nuse_vsync\\default=true\nuse_vsync=true\n";
        let s = Setting { kind: Kind::Qt, section: Some("Renderer"), key: "backend", val: None, quote: false };
        let (n, old) = patch_text(t, &s, "1").unwrap();
        assert_eq!(old, "0");
        assert!(n.contains("backend\\default=false") && n.contains("backend=1"));
    }
}

/// Há um controle XInput (Xbox) conectado?
pub fn xinput_connected() -> bool {
    use windows_sys::Win32::UI::Input::XboxController::{XInputGetState, XINPUT_STATE};
    (0..4u32).any(|i| {
        let mut st: XINPUT_STATE = unsafe { std::mem::zeroed() };
        unsafe { XInputGetState(i, &mut st) == 0 }
    })
}

/// RPCS3: se o Jogador 1 não usa XInput (ex.: ficou ligado a outro controle via SDL),
/// religa para o controle Xbox conectado. Devolve true se alterou.
pub fn fix_rpcs3_pad(exe: &Path) -> bool {
    if !xinput_connected() {
        return false;
    }
    let Some(dir) = exe.parent() else { return false };
    let path = dir.join("config").join("input_configs").join("global").join("Default.yml");
    let Ok(text) = std::fs::read_to_string(&path) else { return false };
    let mut in_p1 = false;
    let mut changed = false;
    let mut out = Vec::new();
    for line in text.lines() {
        if !line.starts_with(' ') && !line.is_empty() {
            in_p1 = line.starts_with("Player 1 Input:");
        }
        let mut l = line.to_string();
        if in_p1 {
            let t = line.trim_start();
            if t.starts_with("Handler:") && !t.contains("XInput") {
                l = "  Handler: XInput".into();
                changed = true;
            } else if t.starts_with("Device:") && !t.contains("'XInput Pad #1'") {
                l = "  Device: 'XInput Pad #1'".into();
                changed = true;
            } else if line.starts_with("    ") && !line.starts_with("     ") {
                if let Some((k, v)) = line.split_once(": ") {
                    let nv = match v.trim() {
                        "South" => "A",
                        "East" => "B",
                        "West" => "X",
                        "North" => "Y",
                        o => o,
                    };
                    if nv != v.trim() {
                        l = format!("{k}: {nv}");
                    }
                }
            }
        }
        out.push(l);
    }
    if !changed {
        return false;
    }
    let bak = path.with_extension("yml.aurora.bak");
    if !bak.exists() {
        let _ = std::fs::copy(&path, &bak);
    }
    std::fs::write(&path, out.join("\n") + "\n").is_ok()
}
