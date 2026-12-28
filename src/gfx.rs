//! Perfis gráficos: o Aurora ajusta a configuração do emulador antes de abrir o jogo.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// 1 = a resolução original do console.
const NATIVE: u16 = 1;
const HEIGHTS: [u16; 6] = [0, NATIVE, 720, 1080, 1440, 2160];

#[derive(Clone, Copy, Serialize, Deserialize, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Gfx {
    /// Multiplicador das versões antigas (só lido para converter em `res`).
    pub scale: u8,
    /// Altura desejada: 0 = padrão do emulador, 1 = nativa, 720, 1080, 1440 ou 2160.
    pub res: u16,
    /// 0 = padrão, 1 = Vulkan, 2 = DirectX, 3 = OpenGL.
    pub backend: u8,
    /// 0 = padrão, 1 = ligado, 2 = desligado.
    pub vsync: u8,
    /// Modo ultra desempenho: passa por cima da resolução e do VSync (ver `ultra.rs`).
    pub ultra: bool,
}

fn cyc(v: u8, max: u8, d: i32) -> u8 {
    (v as i32 + d).rem_euclid(max as i32 + 1) as u8
}

impl Gfx {
    pub fn is_default(&self) -> bool {
        !self.ultra && self.height() == 0 && self.backend == 0 && self.vsync == 0
    }
    /// O que vale de fato ao abrir o jogo.
    pub fn effective(&self) -> Gfx {
        if self.ultra {
            Gfx {
                res: NATIVE,
                scale: 0,
                vsync: 2,
                ..*self
            }
        } else {
            *self
        }
    }
    pub fn height(&self) -> u16 {
        match (self.res, self.scale) {
            (0, 1) => NATIVE,
            (0, 2) => 720,
            (0, 3) => 1080,
            (0, 4) => 1440,
            (0, 5..) => 2160,
            (r, _) => r,
        }
    }
    pub fn scale_label(&self) -> String {
        if self.ultra {
            return "Mínima (modo ultra)".into();
        }
        match self.height() {
            NATIVE => "Nativa do console",
            720 => "720p (HD)",
            1080 => "1080p (Full HD)",
            1440 => "2K (1440p)",
            2160 => "4K (2160p)",
            _ => "Padrão do emulador",
        }
        .into()
    }
    pub fn backend_label(&self) -> &'static str {
        ["Padrão do emulador", "Vulkan", "DirectX", "OpenGL"][self.backend as usize % 4]
    }
    pub fn ultra_label(&self) -> &'static str {
        if self.ultra {
            "Ligado"
        } else {
            "Desligado"
        }
    }
    pub fn vsync_label(&self) -> &'static str {
        if self.ultra {
            return "Desligado (modo ultra)";
        }
        ["Padrão do emulador", "Ligado", "Desligado"][self.vsync as usize % 3]
    }
    pub fn cycle_scale(&mut self, d: i32) {
        if self.ultra {
            return;
        }
        let i = HEIGHTS.iter().position(|&h| h == self.height()).unwrap_or(0) as u8;
        (self.res, self.scale) = (HEIGHTS[cyc(i, 5, d) as usize], 0);
    }
    pub fn cycle_backend(&mut self, d: i32) {
        self.backend = cyc(self.backend, 3, d);
    }
    pub fn cycle_vsync(&mut self, d: i32) {
        if self.ultra {
            return;
        }
        self.vsync = cyc(self.vsync, 2, d);
    }
    #[cfg(test)]
    pub fn summary(&self) -> String {
        format!(
            "{} · {} · VSync: {}",
            self.scale_label(),
            self.backend_label(),
            self.vsync_label()
        )
    }
}

/// Valores originais do emulador, guardados antes da primeira alteração (emulador -> chave -> valor).
pub type Saved = HashMap<String, HashMap<String, String>>;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Kind {
    Ini,
    Yaml,
    Qt,
}

struct Setting {
    kind: Kind,
    section: Option<&'static str>,
    key: &'static str,
    /// None = voltar ao valor original do emulador.
    val: Option<String>,
    quote: bool,
}

fn docs() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|u| u.document_dir().map(|p| p.to_path_buf()))
        .unwrap_or_default()
}
fn appdata() -> PathBuf {
    std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default()
}

/// Onde pode estar o `qt-config.ini` do Azahar, do mais provável ao menos. Com a pasta `user` ao lado do programa ele
/// é portátil: só ela vale e o `%APPDATA%` é ignorado (mexer lá seria mexer na instalação de outro Azahar).
pub(crate) fn azahar_candidates(dir: &Path, appdata: &Path) -> Vec<PathBuf> {
    let portable = dir.join("user/config/qt-config.ini");
    if dir.join("user").is_dir() {
        vec![portable]
    } else {
        vec![appdata.join("Azahar/config/qt-config.ini"), portable]
    }
}

pub fn config_path(emu: &str, exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?;
    let c: Vec<PathBuf> = match emu {
        "pcsx2" => {
            let (a, b) = (dir.join("inis/PCSX2.ini"), docs().join("PCSX2/inis/PCSX2.ini"));
            // portátil: só o arquivo dele vale, mesmo que ainda não exista (o dos Documentos é de outra instalação)
            if dir.join("portable.ini").exists() || dir.join("portable.txt").exists() {
                vec![a]
            } else {
                vec![b, a]
            }
        }
        "rpcs3" => vec![dir.join("config/config.yml")],
        "ppsspp" => vec![
            dir.join("memstick/PSP/SYSTEM/ppsspp.ini"),
            docs().join("PPSSPP/PSP/SYSTEM/ppsspp.ini"),
        ],
        "duckstation" => crate::duck::data_dir(exe)
            .map(|d| d.join("settings.ini"))
            .into_iter()
            .collect(),
        "vita3k" => vec![dir.join("config.yml")],
        "flycast" => vec![dir.join("emu.cfg")],
        "project64" => vec![dir.join("Plugin/GFX/GLideN64/GLideN64.ini")],
        "melonds" => {
            let (a, b) = (dir.join("melonDS.toml"), appdata().join("melonDS/melonDS.toml"));
            if b.exists() && !a.exists() {
                vec![b]
            } else {
                vec![a, b]
            }
        }
        "azahar" => azahar_candidates(dir, &appdata()),
        "xenia" => vec![dir.join("xenia-canary.config.toml"), dir.join("xenia.config.toml")],
        "ryujinx" => vec![dir.join("portable/Config.json"), appdata().join("Ryujinx/Config.json")],
        "eden" | "yuzu" | "suyu" | "citron" | "sudachi" => {
            vec![
                dir.join("user/config/qt-config.ini"),
                appdata().join(emu).join("config/qt-config.ini"),
            ]
        }
        _ => vec![],
    };
    // estes aceitam um arquivo novo só com as nossas chaves
    let fresh = CREATABLE.contains(&emu).then(|| c.first().cloned()).flatten();
    c.into_iter().find(|p| p.exists()).or(fresh)
}

const CREATABLE: [&str; 6] = ["duckstation", "ppsspp", "vita3k", "flycast", "melonds", "azahar"];

/// Multiplicador de cada emulador para nativa, 720p, 1080p, 1440p e 2160p (a resolução nativa muda por console).
fn scale_for(emu: &str, height: u16) -> Option<&'static str> {
    let i = HEIGHTS.iter().position(|&h| h == height).filter(|&i| i > 0)? - 1;
    let t: [&str; 5] = match emu {
        "dolphin" | "pcsx2" => ["1", "2", "3", "4", "6"],
        "duckstation" => ["1", "3", "5", "6", "9"],
        "ppsspp" => ["1", "3", "4", "6", "8"],
        "rpcs3" => ["100", "100", "150", "200", "300"],
        "xenia" => ["1", "1", "2", "2", "3"],
        "vita3k" => ["1", "1.5", "2", "2.75", "4"],
        "azahar" => ["1", "3", "5", "6", "9"],
        "melonds" => ["1", "4", "6", "8", "11"],
        "flycast" => ["480", "720", "1080", "1440", "2160"],
        "ryujinx" => ["1", "1", "1", "2", "2"],
        // Eden/Yuzu: índices de 1x (nativa), 0,75x, 1x, 1,5x e 2x (o Eden tem um nível a mais no começo)
        "eden" => ["3", "2", "3", "5", "6"],
        "yuzu" | "suyu" | "citron" | "sudachi" => ["2", "1", "2", "3", "4"],
        _ => return None,
    };
    Some(t[i])
}

/// Opções passadas na linha de comando (o Dolphin assim não precisa ter o arquivo dele alterado).
pub fn args(emu: &str, g: &Gfx) -> Vec<String> {
    if emu != "dolphin" {
        return vec![];
    }
    let g = g.effective();
    let mut v = vec![];
    if g.ultra {
        v.extend(
            crate::ultra::DOLPHIN
                .iter()
                .flat_map(|kv| ["-C".to_string(), kv.to_string()]),
        );
    }
    let mut set = |kv: String| v.extend(["-C".to_string(), kv]);
    if let Some(s) = scale_for(emu, g.height()) {
        set(format!("Graphics.Settings.InternalResolution={s}"));
    }
    if let 1..=3 = g.backend {
        set(format!(
            "Dolphin.Core.GFXBackend={}",
            ["Vulkan", "D3D", "OGL"][g.backend as usize - 1]
        ));
    }
    if let 1 | 2 = g.vsync {
        set(format!(
            "Graphics.Hardware.VSync={}",
            if g.vsync == 1 { "True" } else { "False" }
        ));
    }
    v
}

fn settings_for(emu: &str, g: &Gfx) -> Vec<Setting> {
    let on = |b: u8, t: &str, f: &str| -> Option<String> {
        match b {
            1 => Some(t.into()),
            2 => Some(f.into()),
            _ => None,
        }
    };
    let scale: Option<String> = scale_for(emu, g.height()).map(str::to_string);
    let pick = |a: [Option<&str>; 3]| -> Option<String> {
        a.get((g.backend as usize).wrapping_sub(1))
            .copied()
            .flatten()
            .map(str::to_string)
    };
    let mut v = vec![];
    match emu {
        "pcsx2" => {
            let s = Some("EmuCore/GS");
            v.push(Setting {
                kind: Kind::Ini,
                section: s,
                key: "upscale_multiplier",
                val: scale.clone(),
                quote: false,
            });
            v.push(Setting {
                kind: Kind::Ini,
                section: s,
                key: "Renderer",
                val: match g.backend {
                    1 => Some("14".into()),
                    2 => Some("15".into()),
                    3 => Some("12".into()),
                    _ => None,
                },
                quote: false,
            });
            v.push(Setting {
                kind: Kind::Ini,
                section: s,
                key: "VsyncEnable",
                val: on(g.vsync, "true", "false"),
                quote: false,
            });
        }
        "rpcs3" => {
            let s = Some("Video");
            v.push(Setting {
                kind: Kind::Yaml,
                section: s,
                key: "Resolution Scale",
                val: scale.clone(),
                quote: false,
            });
            v.push(Setting {
                kind: Kind::Yaml,
                section: s,
                key: "Renderer",
                val: match g.backend {
                    1 => Some("Vulkan".into()),
                    2 => Some("D3D12".into()),
                    3 => Some("OpenGL".into()),
                    _ => None,
                },
                quote: false,
            });
            v.push(Setting {
                kind: Kind::Yaml,
                section: s,
                key: "VSync Mode",
                val: on(g.vsync, "Enabled", "Disabled"),
                quote: false,
            });
        }
        "ppsspp" => {
            let s = Some("Graphics");
            v.push(Setting {
                kind: Kind::Ini,
                section: s,
                key: "InternalResolution",
                val: scale.clone(),
                quote: false,
            });
            v.push(Setting {
                kind: Kind::Ini,
                section: s,
                key: "GraphicsBackend",
                val: match g.backend {
                    1 => Some("3 (VULKAN)".into()),
                    2 => Some("2 (DIRECT3D11)".into()),
                    3 => Some("0 (OPENGL)".into()),
                    _ => None,
                },
                quote: false,
            });
            v.push(Setting {
                kind: Kind::Ini,
                section: s,
                key: "VerticalSync",
                val: on(g.vsync, "True", "False"),
                quote: false,
            });
        }
        "xenia" => {
            for k in ["draw_resolution_scale_x", "draw_resolution_scale_y"] {
                v.push(Setting {
                    kind: Kind::Ini,
                    section: None,
                    key: k,
                    val: scale.clone(),
                    quote: false,
                });
            }
            v.push(Setting {
                kind: Kind::Ini,
                section: None,
                key: "gpu",
                val: match g.backend {
                    1 => Some("vulkan".into()),
                    2 => Some("d3d12".into()),
                    _ => None,
                },
                quote: true,
            });
            v.push(Setting {
                kind: Kind::Ini,
                section: None,
                key: "vsync",
                val: on(g.vsync, "true", "false"),
                quote: false,
            });
        }
        "eden" | "yuzu" | "suyu" | "citron" | "sudachi" => {
            let s = Some("Renderer");
            v.push(Setting {
                kind: Kind::Qt,
                section: s,
                key: "resolution_setup",
                val: scale.clone(),
                quote: false,
            });
            v.push(Setting {
                kind: Kind::Qt,
                section: s,
                key: "backend",
                val: match g.backend {
                    1 => Some("1".into()),
                    3 => Some("0".into()),
                    _ => None,
                },
                quote: false,
            });
            v.push(Setting {
                kind: Kind::Qt,
                section: s,
                key: "use_vsync",
                val: on(g.vsync, "true", "false"),
                quote: false,
            });
        }
        "duckstation" => {
            v.push(Setting {
                kind: Kind::Ini,
                section: Some("GPU"),
                key: "ResolutionScale",
                val: scale,
                quote: false,
            });
            v.push(Setting {
                kind: Kind::Ini,
                section: Some("GPU"),
                key: "Renderer",
                val: pick([Some("Vulkan"), Some("D3D11"), Some("OpenGL")]),
                quote: false,
            });
            v.push(Setting {
                kind: Kind::Ini,
                section: Some("Display"),
                key: "VSync",
                val: on(g.vsync, "true", "false"),
                quote: false,
            });
        }
        "vita3k" => {
            v.push(Setting {
                kind: Kind::Yaml,
                section: None,
                key: "resolution-multiplier",
                val: scale,
                quote: false,
            });
            v.push(Setting {
                kind: Kind::Yaml,
                section: None,
                key: "backend-renderer",
                val: pick([Some("Vulkan"), None, Some("OpenGL")]),
                quote: false,
            });
            v.push(Setting {
                kind: Kind::Yaml,
                section: None,
                key: "v-sync",
                val: on(g.vsync, "true", "false"),
                quote: false,
            });
        }
        "flycast" => {
            let s = Some("config");
            v.push(Setting {
                kind: Kind::Ini,
                section: s,
                key: "rend.Resolution",
                val: scale,
                quote: false,
            });
            v.push(Setting {
                kind: Kind::Ini,
                section: s,
                key: "pvr.rend",
                val: pick([Some("4"), Some("2"), Some("0")]),
                quote: false,
            });
            v.push(Setting {
                kind: Kind::Ini,
                section: s,
                key: "rend.vsync",
                val: on(g.vsync, "yes", "no"),
                quote: false,
            });
        }
        "melonds" => {
            // a resolução maior só existe no renderizador OpenGL
            v.push(Setting {
                kind: Kind::Ini,
                section: Some("3D"),
                key: "Renderer",
                val: scale.as_ref().map(|_| "1".into()),
                quote: false,
            });
            v.push(Setting {
                kind: Kind::Ini,
                section: Some("3D.GL"),
                key: "ScaleFactor",
                val: scale,
                quote: false,
            });
            v.push(Setting {
                kind: Kind::Ini,
                section: Some("Screen"),
                key: "VSync",
                val: on(g.vsync, "true", "false"),
                quote: false,
            });
        }
        "azahar" => {
            let s = Some("Renderer");
            v.push(Setting {
                kind: Kind::Qt,
                section: s,
                key: "resolution_factor",
                val: scale,
                quote: false,
            });
            v.push(Setting {
                kind: Kind::Qt,
                section: s,
                key: "graphics_api",
                val: pick([Some("2"), None, Some("1")]),
                quote: false,
            });
            v.push(Setting {
                kind: Kind::Qt,
                section: s,
                key: "use_vsync",
                val: on(g.vsync, "true", "false"),
                quote: false,
            });
        }
        _ => {}
    }
    v
}

const ABSENT: &str = "\u{1}";

/// O perfil gráfico mais as opções do modo ultra. Desligado, elas entram sem valor: voltam ao que era antes.
fn all_settings(emu: &str, g: &Gfx) -> Vec<Setting> {
    let mut v = settings_for(emu, &g.effective());
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let below = crate::ultra::below_native(emu).filter(|_| g.ultra);
    for s in &mut v {
        if let (Some(low), "Resolution Scale" | "resolution_setup") = (below, s.key) {
            s.val = Some(low.into());
        }
        // no DS, a nativa é mais leve no renderizador por software
        if g.ultra && emu == "melonds" && s.key == "Renderer" {
            s.val = Some("0".into());
        }
    }
    for (kind, section, key, val) in crate::ultra::tweaks(emu, threads) {
        v.push(Setting {
            kind,
            section,
            key,
            val: g.ultra.then(|| val.to_string()),
            quote: false,
        });
    }
    v
}

/// Acrescenta a chave que o arquivo ainda não tem.
fn add_key(text: &str, s: &Setting, val: &str) -> String {
    let val = if s.quote { format!("\"{val}\"") } else { val.to_string() };
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let mut new = match s.kind {
        Kind::Yaml => vec![],
        Kind::Qt => vec![format!("{}\\default=false", s.key), format!("{}={val}", s.key)],
        Kind::Ini => vec![format!("{} = {val}", s.key)],
    };
    match s.section {
        None if s.kind == Kind::Yaml => lines.push(format!("{}: {val}", s.key)),
        // chave sem seção vai antes da primeira
        None => lines.splice(0..0, new.drain(..)).for_each(drop),
        Some(sec) => {
            let head = format!("[{sec}]");
            let at = match lines.iter().position(|l| l.trim() == head) {
                Some(i) => i + 1,
                None => {
                    lines.push(head);
                    lines.len()
                }
            };
            lines.splice(at..at, new.drain(..)).for_each(drop);
        }
    }
    lines.join("\n") + "\n"
}

/// Tira uma chave que o Aurora tinha acrescentado.
fn drop_key(text: &str, s: &Setting) -> String {
    let mut inside = s.section.is_none();
    let keep: Vec<&str> = text
        .lines()
        .filter(|l| {
            let t = l.trim();
            if let (Some(sec), true) = (s.section, t.starts_with('[')) {
                inside = t == format!("[{sec}]");
            }
            let rest = t
                .strip_prefix(s.key)
                .map(|r| r.trim_start_matches("\\default").trim_start());
            !(inside && rest.is_some_and(|r| r.starts_with('=') || r.starts_with(':')))
        })
        .collect();
    keep.join("\n") + "\n"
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
        let in_sec = match s.section {
            None => true,
            Some(sec) => cur.as_deref() == Some(sec),
        };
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
                    let nv = if s.quote {
                        format!("\"{newval}\"")
                    } else {
                        newval.to_string()
                    };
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
        (
            "graphics_backend",
            match g.backend {
                1 => Some("Vulkan".into()),
                3 => Some("OpenGl".into()),
                _ => None,
            },
        ),
        (
            "enable_vsync",
            match g.vsync {
                1 => Some(true.into()),
                2 => Some(false.into()),
                _ => None,
            },
        ),
    ];
    for (k, val) in want {
        let Some(cur) = v.get(k).cloned() else { continue };
        saved.entry(k.to_string()).or_insert_with(|| cur.to_string());
        let target = match val {
            Some(x) => x,
            None => match saved.get(k).and_then(|s| serde_json::from_str(s).ok()) {
                Some(x) => x,
                None => continue,
            },
        };
        if cur != target {
            v[k] = target;
            n += 1;
        }
    }
    if n > 0 {
        std::fs::write(path, serde_json::to_string_pretty(&v).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    }
    Ok(n)
}

/// PPSSPP: uma abertura interrompida deixa uma marca, e na vez seguinte ele mostra a janela
/// "Graphics Error". Tira a marca e, por segurança, passa para o Direct3D 11.
pub fn ppsspp_quiet(exe: &Path) {
    let Some(dir) = exe.parent() else { return };
    for system in [dir.join("memstick/PSP/SYSTEM"), docs().join("PPSSPP/PSP/SYSTEM")] {
        if std::fs::remove_file(system.join("FailedGraphicsBackends.txt")).is_err() {
            continue;
        }
        let ini = system.join("ppsspp.ini");
        let text = std::fs::read_to_string(&ini).unwrap_or_default();
        let s = Setting {
            kind: Kind::Ini,
            section: Some("Graphics"),
            key: "GraphicsBackend",
            val: None,
            quote: false,
        };
        let d3d = "2 (DIRECT3D11)";
        let new = patch_text(&text, &s, d3d).map_or_else(|| add_key(&text, &s, d3d), |(t, _)| t);
        let _ = std::fs::write(&ini, new);
    }
}

/// Na tela cheia exclusiva nenhuma janela aparece por cima do jogo; com o painel ligado, PCSX2 e RPCS3 usam sem borda.
pub fn overlay_friendly(emu: &str, exe: &Path) {
    let (s, v) = match emu {
        "pcsx2" => (
            Setting {
                kind: Kind::Ini,
                section: Some("EmuCore/GS"),
                key: "ExclusiveFullscreenControl",
                val: None,
                quote: false,
            },
            "0",
        ),
        "rpcs3" => (
            Setting {
                kind: Kind::Yaml,
                section: Some("Video"),
                key: "Exclusive Fullscreen Mode",
                val: None,
                quote: false,
            },
            "Disable",
        ),
        _ => return,
    };
    let Some(ini) = config_path(emu, exe) else { return };
    let Ok(text) = std::fs::read_to_string(&ini) else {
        return;
    };
    let new = patch_text(&text, &s, v).map_or_else(|| text.clone(), |(t, _)| t);
    if new != text {
        let _ = std::fs::write(&ini, new);
    }
}

/// Aplica o perfil no emulador. Devolve quantas opções foram alteradas.
pub fn apply(emu: &str, exe: &Path, g: &Gfx, saved: &mut Saved) -> Result<usize, String> {
    // o Dolphin recebe tudo na linha de comando (`args`)
    if emu == "dolphin" {
        return Ok(0);
    }
    let Some(path) = config_path(emu, exe) else {
        return Err(format!("config. gráfica do {emu} não encontrada"));
    };
    let bak = path.with_extension(format!(
        "{}.aurora.bak",
        path.extension()
            .map(|e| e.to_string_lossy().to_string())
            .unwrap_or_default()
    ));
    if !bak.exists() {
        let _ = std::fs::copy(&path, &bak);
    }
    let store = saved.entry(emu.to_string()).or_default();
    if emu == "ryujinx" {
        return apply_json(&path, g, store);
    }
    let mut text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && CREATABLE.contains(&emu) => String::new(),
        Err(e) => return Err(e.to_string()),
    };
    let mut n = 0;
    for s in all_settings(emu, g) {
        let id = format!("{}.{}", s.section.unwrap_or(""), s.key);
        let newval = match &s.val {
            Some(v) => v.clone(),
            None => match store.get(&id) {
                Some(o) if o == ABSENT => {
                    store.remove(&id);
                    text = drop_key(&text, &s);
                    n += 1;
                    continue;
                }
                // devolvido uma vez, o valor volta a ser de quem usa: a Aurora não o reescreve mais
                Some(_) => {
                    n += 1;
                    store.remove(&id).unwrap_or_default()
                }
                None => continue,
            },
        };
        // Para restaurar, o valor original já vem sem aspas.
        match patch_text(&text, &s, &newval) {
            Some((nt, old)) => {
                if s.val.is_some() {
                    store.entry(id).or_insert(old.clone());
                }
                if old != newval {
                    n += 1;
                }
                text = nt;
            }
            // uma seção que falta no YAML não é criada por nós: o arquivo ficaria inválido
            None if s.val.is_some() && !(s.kind == Kind::Yaml && s.section.is_some()) => {
                store.entry(id).or_insert_with(|| ABSENT.to_string());
                text = add_key(&text, &s, &newval);
                n += 1;
            }
            None => {}
        }
    }
    if n > 0 {
        if let Some(d) = path.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        std::fs::write(&path, text).map_err(|e| e.to_string())?;
    }
    Ok(n)
}

#[cfg(test)]
mod rpcs3_default_tests {
    use super::*;

    #[test]
    fn without_a_pad_player_one_goes_to_the_keyboard_and_comes_back_with_it() {
        let fresh = rpcs3_switch("", false).expect("instalação nova sem controle");
        assert!(
            fresh.contains("Handler: Keyboard") && fresh.contains("Cross: K"),
            "{fresh}"
        );
        assert!(rpcs3_switch(&fresh, false).is_none());
        let pad = rpcs3_switch(&fresh, true).unwrap();
        assert_eq!(pad, RPCS3_XINPUT_DEFAULT);
        assert_eq!(rpcs3_switch(&pad, false).unwrap(), fresh);
        assert!(
            rpcs3_switch("", true).is_none(),
            "com controle quem cria é o fix_rpcs3_pad"
        );
        let user = "Player 1 Input:\n  Handler: SDL\n  Device: x\n";
        assert!(rpcs3_switch(user, false).is_none() && rpcs3_switch(user, true).is_none());
    }

    #[test]
    fn the_new_default_is_already_xinput_for_player_one() {
        assert!(RPCS3_XINPUT_DEFAULT.starts_with("Player 1 Input:\n  Handler: XInput\n  Device: 'XInput Pad #1'"));
        assert!(RPCS3_XINPUT_DEFAULT.contains("Cross: A") && RPCS3_XINPUT_DEFAULT.contains("Circle: B"));
        assert!(
            rpcs3_pad_text(RPCS3_XINPUT_DEFAULT).is_none(),
            "já está certo: não precisa mexer de novo"
        );
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn azahar_next_to_a_user_folder_is_portable_and_never_reads_appdata() {
        let root = std::env::temp_dir().join(format!("aurora-azcand-{}", std::process::id()));
        let (emu, roaming) = (root.join("azahar"), root.join("Roaming"));
        std::fs::create_dir_all(&emu).unwrap();
        let portable = emu.join("user/config/qt-config.ini");
        // sem a pasta `user`: o do %APPDATA% vem primeiro
        let c = azahar_candidates(&emu, &roaming);
        assert_eq!(c.first().unwrap(), &roaming.join("Azahar/config/qt-config.ini"));
        assert!(c.contains(&portable));
        // com a pasta `user`: só o portátil, mesmo que o do %APPDATA% exista
        std::fs::create_dir_all(emu.join("user")).unwrap();
        std::fs::create_dir_all(roaming.join("Azahar/config")).unwrap();
        std::fs::write(roaming.join("Azahar/config/qt-config.ini"), "x").unwrap();
        assert_eq!(azahar_candidates(&emu, &roaming), vec![portable]);
        let _ = std::fs::remove_dir_all(root);
    }

    use super::*;

    fn dry(emu: &str, path: &str) {
        let Ok(mut text) = std::fs::read_to_string(path) else {
            println!("{emu}: arquivo ausente");
            return;
        };
        let g = Gfx {
            res: 1080,
            backend: 1,
            vsync: 2,
            ..Default::default()
        };
        for s in settings_for(emu, &g) {
            let v = s.val.clone().unwrap_or_default();
            match patch_text(&text, &s, &v) {
                Some((nt, old)) => {
                    println!("{emu}: {} {old:?} -> {v:?}", s.key);
                    text = nt;
                }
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
    fn fixed_resolutions() {
        let mut g: Gfx = serde_json::from_str(r#"{"scale":3,"backend":0,"vsync":0}"#).unwrap();
        assert_eq!(g.height(), 1080);
        assert_eq!(scale_for("dolphin", NATIVE), Some("1"));
        g.cycle_scale(1);
        assert_eq!((g.height(), g.scale_label()), (1440, "2K (1440p)".to_string()));
        assert!(args("dolphin", &g).contains(&"Graphics.Settings.InternalResolution=4".to_string()));
    }

    #[test]
    fn creates_keys_and_restores() {
        let dir = std::env::temp_dir().join(format!("aurora-gfx-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("flycast.exe");
        let mut saved = Saved::default();
        apply(
            "flycast",
            &exe,
            &Gfx {
                res: 1080,
                ..Default::default()
            },
            &mut saved,
        )
        .unwrap();
        assert!(std::fs::read_to_string(dir.join("emu.cfg"))
            .unwrap()
            .contains("[config]\nrend.Resolution = 1080"));
        apply("flycast", &exe, &Gfx::default(), &mut saved).unwrap();
        assert!(!std::fs::read_to_string(dir.join("emu.cfg"))
            .unwrap()
            .contains("Resolution"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    const RPCS3_SDL_PAD: &str = "Player 1 Input:\n  Handler: SDLGamepad\n  Device: 'Xbox One Controller'\n  Config:\n    Left Stick Left: LS X-\n    Cross: South\n    Circle: East\n    Square: West\n    Triangle: North\nPlayer 2 Input:\n  Handler: \"Null\"\n  Device: \"Null\"\n";

    #[test]
    fn rpcs3_player1_is_moved_to_xinput_and_buttons_renamed() {
        let t = rpcs3_pad_text(RPCS3_SDL_PAD).expect("deveria corrigir");
        assert!(t.contains("Handler: XInput") && t.contains("Device: 'XInput Pad #1'"));
        assert!(
            t.contains("Cross: A") && t.contains("Circle: B") && t.contains("Square: X") && t.contains("Triangle: Y")
        );
        // o jogador 2 não é tocado
        assert!(t.contains("Player 2 Input:\n  Handler: \"Null\""));
        // já estando certo, não reescreve (e não cria .bak à toa)
        assert!(rpcs3_pad_text(&t).is_none());
    }

    #[test]
    fn rpcs3_pad_fix_leaves_unrelated_files_alone() {
        assert!(rpcs3_pad_text("").is_none());
        assert!(rpcs3_pad_text("Player 1 Input:\n  Handler: XInput\n  Device: 'XInput Pad #1'\n").is_none());
    }

    #[test]
    fn every_emulator_scale_table_covers_every_resolution() {
        for emu in [
            "dolphin",
            "pcsx2",
            "duckstation",
            "ppsspp",
            "rpcs3",
            "xenia",
            "vita3k",
            "azahar",
            "melonds",
            "flycast",
            "ryujinx",
            "eden",
            "yuzu",
            "suyu",
            "citron",
            "sudachi",
        ] {
            for h in [NATIVE, 720, 1080, 1440, 2160] {
                assert!(scale_for(emu, h).is_some(), "{emu} sem escala para {h}");
            }
            assert!(scale_for(emu, 0).is_none(), "{emu}: 0 = padrão do emulador, não altera");
        }
    }

    #[test]
    fn settings_never_panic_for_any_combination() {
        for emu in [
            "pcsx2",
            "rpcs3",
            "ppsspp",
            "duckstation",
            "vita3k",
            "flycast",
            "melonds",
            "azahar",
            "xenia",
            "eden",
            "yuzu",
            "ryujinx",
            "dolphin",
            "desconhecido",
        ] {
            for res in [0u16, 1, 720, 1080, 1440, 2160] {
                for backend in 0..4u8 {
                    for vsync in 0..3u8 {
                        let g = Gfx {
                            res,
                            backend,
                            vsync,
                            scale: 0,
                            ultra: vsync == 1,
                        };
                        let _ = settings_for(emu, &g);
                        let _ = args(emu, &g);
                        let _ = g.summary();
                    }
                }
            }
        }
    }

    #[test]
    fn default_profile_changes_nothing() {
        assert!(Gfx::default().is_default());
        for emu in ["dolphin", "pcsx2", "rpcs3"] {
            assert!(args(emu, &Gfx::default()).is_empty());
            assert!(
                settings_for(emu, &Gfx::default()).iter().all(|s| s.val.is_none()),
                "{emu}"
            );
        }
    }

    #[test]
    fn old_scale_setting_is_converted() {
        for (scale, h) in [(1u8, NATIVE), (2, 720), (3, 1080), (4, 1440), (5, 2160), (9, 2160)] {
            assert_eq!(
                Gfx {
                    scale,
                    ..Default::default()
                }
                .height(),
                h,
                "scale {scale}"
            );
        }
        assert_eq!(
            Gfx {
                res: 720,
                scale: 3,
                ..Default::default()
            }
            .height(),
            720
        ); // res novo vence
    }

    #[test]
    fn cycling_wraps_around_both_ways() {
        let mut g = Gfx::default();
        g.cycle_scale(-1);
        assert_eq!(g.height(), 2160);
        g.cycle_scale(1);
        assert_eq!(g.height(), 0);
        g.cycle_backend(-1);
        assert_eq!(g.backend_label(), "OpenGL");
        g.cycle_vsync(1);
        g.cycle_vsync(1);
        g.cycle_vsync(1);
        assert_eq!(g.vsync, 0);
    }

    fn ultra() -> Gfx {
        Gfx {
            ultra: true,
            res: 2160,
            vsync: 1,
            ..Default::default()
        }
    }

    /// Uma pasta só deste teste, com o arquivo de configuração já escrito pelo "emulador".
    fn emulator_with(name: &str, file: &str, text: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("aurora-ultra-{name}-{}", std::process::id()));
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(dir.join("portable.ini"), "").unwrap();
        std::fs::write(&path, text).unwrap();
        (dir.join(format!("{name}.exe")), path)
    }

    #[test]
    fn ultra_makes_ps2_lighter_and_turning_it_off_puts_back_what_was_there() {
        let before = "[EmuCore/GS]\nupscale_multiplier = 3\nVsyncEnable = true\n";
        let (exe, ini) = emulator_with("pcsx2", "inis/PCSX2.ini", before);
        let mut saved = Saved::default();
        apply("pcsx2", &exe, &ultra(), &mut saved).unwrap();
        let t = std::fs::read_to_string(&ini).unwrap();
        for line in [
            "upscale_multiplier = 1",
            "VsyncEnable = false",
            "EECycleRate = -1",
            "EECycleSkip = 1",
            "accurate_blending_unit = 0",
            "HWDownloadMode = 3",
        ] {
            assert!(t.lines().any(|l| l == line), "{line}\n{t}");
        }
        apply("pcsx2", &exe, &Gfx::default(), &mut saved).unwrap();
        let t = std::fs::read_to_string(&ini).unwrap();
        assert!(
            t.contains("upscale_multiplier = 3") && t.contains("VsyncEnable = true"),
            "{t}"
        );
        assert!(!t.contains("EECycle") && !t.contains("HWDownloadMode"), "{t}");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }

    #[test]
    fn ultra_drops_ps3_below_native_and_never_breaks_a_short_yaml() {
        let full =
            "Video:\n  Resolution Scale: 100\n  MSAA: Auto\n  Shader Mode: Legacy\n  Anisotropic Filter Override: 0\n";
        let (exe, yml) = emulator_with("rpcs3", "config/config.yml", full);
        let mut saved = Saved::default();
        apply("rpcs3", &exe, &ultra(), &mut saved).unwrap();
        let t = std::fs::read_to_string(&yml).unwrap();
        assert!(
            t.contains("  Resolution Scale: 50") && t.contains("  MSAA: Disabled"),
            "{t}"
        );
        apply("rpcs3", &exe, &Gfx::default(), &mut saved).unwrap();
        assert_eq!(std::fs::read_to_string(&yml).unwrap(), full);
        // sem a seção, nada de "[Video]" solto dentro do YAML
        std::fs::write(&yml, "Core:\n  PPU Threads: 2\n").unwrap();
        apply("rpcs3", &exe, &ultra(), &mut Saved::default()).unwrap();
        assert!(!std::fs::read_to_string(&yml).unwrap().contains("[Video]"));
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }

    #[test]
    fn ultra_keeps_ds_on_the_software_renderer_with_its_compiler_on() {
        let (exe, toml) = emulator_with("melonds", "melonDS.toml", "[3D]\nRenderer = 1\n");
        apply("melonds", &exe, &ultra(), &mut Saved::default()).unwrap();
        let t = std::fs::read_to_string(&toml).unwrap();
        assert!(t.contains("Renderer = 0") && t.contains("[JIT]\nEnable = true"), "{t}");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }

    #[test]
    fn ultra_is_off_until_someone_turns_it_on() {
        assert!(!Gfx::default().ultra);
        assert!(!crate::config::Config::default().gfx_global.ultra);
        // configuração gravada por uma versão anterior, sem a opção
        assert!(!serde_json::from_str::<Gfx>(r#"{"res":1080}"#).unwrap().ultra);
    }

    #[test]
    fn once_given_back_a_value_belongs_to_the_user_again() {
        let (exe, ini) = emulator_with("pcsx2-back", "inis/PCSX2.ini", "[EmuCore/GS]\nTriFilter = -1\n");
        let mut saved = Saved::default();
        let line = |t: &str| std::fs::read_to_string(&ini).unwrap().lines().any(|l| l == t);
        apply("pcsx2", &exe, &ultra(), &mut saved).unwrap();
        apply("pcsx2", &exe, &Gfx::default(), &mut saved).unwrap();
        assert!(line("TriFilter = -1"));
        // o usuário muda no próprio emulador: a próxima abertura não desfaz
        std::fs::write(&ini, "[EmuCore/GS]\nTriFilter = 2\n").unwrap();
        apply("pcsx2", &exe, &Gfx::default(), &mut saved).unwrap();
        assert!(line("TriFilter = 2"));
        // ligando e desligando outra vez, volta o valor de agora, não o antigo
        apply("pcsx2", &exe, &ultra(), &mut saved).unwrap();
        apply("pcsx2", &exe, &Gfx::default(), &mut saved).unwrap();
        assert!(line("TriFilter = 2"));
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }

    #[test]
    fn ultra_tells_dolphin_on_the_command_line() {
        let a = args("dolphin", &ultra());
        for kv in [
            "Graphics.Settings.InternalResolution=1",
            "Graphics.Settings.ShaderCompilationMode=3",
            "Graphics.Hardware.VSync=False",
        ] {
            assert!(a.contains(&kv.to_string()), "{kv}: {a:?}");
        }
    }

    #[test]
    fn dolphin_gets_options_on_the_command_line_not_in_its_files() {
        let a = args(
            "dolphin",
            &Gfx {
                res: 1080,
                backend: 1,
                vsync: 1,
                ..Default::default()
            },
        );
        assert_eq!(a.iter().filter(|x| *x == "-C").count(), 3);
        assert!(a.contains(&"Dolphin.Core.GFXBackend=Vulkan".to_string()));
        assert!(a.contains(&"Graphics.Hardware.VSync=True".to_string()));
    }

    #[test]
    fn qt_and_restore() {
        let t = "[Renderer]\nbackend\\default=true\nbackend=0\nuse_vsync\\default=true\nuse_vsync=true\n";
        let s = Setting {
            kind: Kind::Qt,
            section: Some("Renderer"),
            key: "backend",
            val: None,
            quote: false,
        };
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
    let path = dir
        .join("config")
        .join("input_configs")
        .join("global")
        .join("Default.yml");
    let Ok(text) = std::fs::read_to_string(&path) else {
        // RPCS3 recém-instalado: o arquivo só nasce quando alguém abre as configurações de controle,
        // e sem ele o Jogador 1 fica sem controle nenhum. Cria já com o controle Xbox.
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        return std::fs::write(&path, RPCS3_XINPUT_DEFAULT).is_ok();
    };
    // o bloco de teclado do Aurora volta inteiro para o controle (só trocar o "Handler" deixaria as teclas)
    let Some(fixed) = rpcs3_switch(&text, true).or_else(|| rpcs3_pad_text(&text)) else {
        return false;
    };
    let bak = path.with_extension("yml.aurora.bak");
    if !bak.exists() {
        let _ = std::fs::copy(&path, &bak);
    }
    std::fs::write(&path, fixed).is_ok()
}

/// Jogador 1 do RPCS3 no teclado (nomes de tecla do `keyboard_pad_handler.cpp`; as setas são os próprios símbolos).
pub(crate) const RPCS3_KEYBOARD: &str = "Player 1 Input:
  Handler: Keyboard
  Device: Keyboard
  Config:
    Left Stick Left: A
    Left Stick Down: S
    Left Stick Right: D
    Left Stick Up: W
    Right Stick Left: F
    Right Stick Down: G
    Right Stick Right: H
    Right Stick Up: T
    Start: Return
    Select: Backspace
    PS Button: Home
    Square: J
    Cross: K
    Circle: L
    Triangle: I
    Left: ←
    Down: ↓
    Right: →
    Up: ↑
    R1: E
    R2: 3
    R3: 4
    L1: Q
    L2: 1
    L3: 2
  Buddy Device: \"\"
";

/// Troca o Jogador 1 entre o teclado e o controle Xbox. Só mexe no bloco que o próprio Aurora escreveu (ou num
/// Jogador 1 sem nada); um mapeamento do usuário fica. None = nada a mudar.
pub(crate) fn rpcs3_switch(text: &str, pad: bool) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.iter().position(|l| l.starts_with("Player 1 Input:"));
    let (before, block, after) = match start {
        Some(a) => {
            let b = lines[a + 1..]
                .iter()
                .position(|l| !l.is_empty() && !l.starts_with(' '))
                .map_or(lines.len(), |n| a + 1 + n);
            (&lines[..a], &lines[a..b], &lines[b..])
        }
        None => (&lines[..], &lines[..0], &lines[..0]),
    };
    let block: String = block.iter().map(|l| format!("{l}\n")).collect();
    let empty = block.is_empty() || block.contains("Handler: \"Null\"") || block.contains("Handler: Null");
    let (from, to) = if pad {
        (RPCS3_KEYBOARD, RPCS3_XINPUT_DEFAULT)
    } else {
        (RPCS3_XINPUT_DEFAULT, RPCS3_KEYBOARD)
    };
    if block != from && !(empty && !pad) {
        return None;
    }
    let join = |v: &[&str]| v.iter().map(|l| format!("{l}\n")).collect::<String>();
    Some(join(before) + to + &join(after))
}

/// Antes de abrir o jogo: sem controle nenhum o RPCS3 passa para o teclado; com controle, volta.
pub fn rpcs3_keyboard(exe: &Path, any_pad: bool) {
    let Some(dir) = exe.parent() else { return };
    let path = dir
        .join("config")
        .join("input_configs")
        .join("global")
        .join("Default.yml");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    if let Some(new) = rpcs3_switch(&text, any_pad) {
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(&path, new);
    }
}

/// Configuração de controle do RPCS3 para o Jogador 1 no controle Xbox (o que ele mesmo grava ao escolher XInput).
pub(crate) const RPCS3_XINPUT_DEFAULT: &str = "Player 1 Input:
  Handler: XInput
  Device: 'XInput Pad #1'
  Config:
    Left Stick Left: LS X-
    Left Stick Down: LS Y-
    Left Stick Right: LS X+
    Left Stick Up: LS Y+
    Right Stick Left: RS X-
    Right Stick Down: RS Y-
    Right Stick Right: RS X+
    Right Stick Up: RS Y+
    Start: Start
    Select: Back
    PS Button: Guide
    Square: X
    Cross: A
    Circle: B
    Triangle: Y
    Left: Left
    Down: Down
    Right: Right
    Up: Up
    R1: RB
    R2: RT
    R3: RS
    L1: LB
    L2: LT
    L3: LS
  Buddy Device: \"\"
";

/// Novo texto do Default.yml com o Jogador 1 no XInput; None se já estava certo.
pub(crate) fn rpcs3_pad_text(text: &str) -> Option<String> {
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
    changed.then(|| out.join("\n") + "\n")
}
