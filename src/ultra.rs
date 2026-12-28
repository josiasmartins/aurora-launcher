//! Modo ultra desempenho: o que cada emulador abre mão da imagem (e, no PS2, de um pouco da precisão) para rodar
//! em PC fraco. Só entram opções conferidas no código oficial de cada projeto. A resolução nativa e o VSync
//! desligado vêm do perfil gráfico (`gfx.rs`), que também devolve os valores originais quando o modo é desligado.
use crate::gfx::Kind;

/// (formato do arquivo, seção, chave, valor)
pub(crate) type Tweak = (Kind, Option<&'static str>, &'static str, &'static str);

pub(crate) fn tweaks(emu: &str, threads: usize) -> Vec<Tweak> {
    use Kind::{Ini, Qt, Yaml};
    let mut v: Vec<Tweak> = vec![];
    let mut add = |kind, section, list: &[(&'static str, &'static str)]| {
        v.extend(list.iter().map(|&(k, val)| (kind, Some(section), k, val)));
    };
    match emu {
        // Pcsx2Config.cpp
        "pcsx2" => {
            // sem isto o PCSX2 escreve na tela do jogo que o ritmo do processador não é o padrão
            add(Ini, "EmuCore", &[("WarnAboutUnsafeSettings", "false")]);
            // a VU1 em thread própria só ajuda se sobrar núcleo para ela
            let mtvu = if threads >= 4 { "true" } else { "false" };
            add(
                Ini,
                "EmuCore/Speedhacks",
                &[
                    ("EECycleRate", "-1"),
                    ("EECycleSkip", "1"),
                    ("vuThread", mtvu),
                    ("vu1Instant", "true"),
                    ("IntcStat", "true"),
                    ("WaitLoop", "true"),
                    ("vuFlagHack", "true"),
                ],
            );
            add(
                Ini,
                "EmuCore/GS",
                &[
                    ("accurate_blending_unit", "0"),
                    ("MaxAnisotropy", "0"),
                    ("TriFilter", "0"),
                    ("dithering_ps2", "0"),
                    // leitura da placa de vídeo sem esperar por ela
                    ("HWDownloadMode", "3"),
                    ("fxaa", "false"),
                    ("ShadeBoost", "false"),
                ],
            );
        }
        // settings.cpp
        "duckstation" => add(
            Ini,
            "GPU",
            &[
                ("Multisamples", "1"),
                ("PerSampleShading", "false"),
                ("TextureFilter", "Nearest"),
                ("SpriteTextureFilter", "Nearest"),
                ("DitheringMode", "Unscaled"),
                ("PGXPEnable", "false"),
                ("UseThread", "true"),
            ],
        ),
        // Config.cpp
        "ppsspp" => add(
            Ini,
            "Graphics",
            &[
                ("FrameSkip", "1"),
                ("AutoFrameSkip", "True"),
                ("AnisotropyLevel", "0"),
                ("MultiSampleLevel", "0"),
                ("TexScalingLevel", "1"),
                ("TexHardwareScaling", "False"),
            ],
        ),
        // system_config.h
        "rpcs3" => add(
            Yaml,
            "Video",
            &[
                ("MSAA", "Disabled"),
                ("Anisotropic Filter Override", "1"),
                ("Shader Mode", "Async Recompiler (multi-threaded)"),
            ],
        ),
        // settings.h
        "azahar" => add(
            Qt,
            "Renderer",
            &[
                ("use_hw_shader", "true"),
                ("use_disk_shader_cache", "true"),
                ("async_shader_compilation", "true"),
                ("shaders_accurate_mul", "false"),
                ("texture_filter", "0"),
            ],
        ),
        // Config.cpp: o 3D por software em thread própria e o compilador JIT
        "melonds" => {
            add(Ini, "3D.Soft", &[("Threaded", "true")]);
            add(Ini, "JIT", &[("Enable", "true")]);
        }
        // option.cpp
        "flycast" => add(
            Ini,
            "config",
            &[
                ("rend.ThreadedRendering", "yes"),
                ("rend.AnisotropicFiltering", "1"),
                ("pvr.AutoSkipFrame", "1"),
            ],
        ),
        // Settings.cpp do GLideN64: o perfil do usuário grava "grupo\chave"
        "project64" => add(Ini, "User", &[("frameBufferEmulation\\nativeResFactor", "1")]),
        _ => {}
    }
    // config.h (chaves soltas, sem seção)
    if emu == "vita3k" {
        v.extend(
            [
                ("high-accuracy", "false"),
                ("disable-surface-sync", "true"),
                ("anisotropic-filtering", "1"),
            ]
            .map(|(k, val)| (Yaml, None, k, val)),
        );
    }
    v
}

/// Dolphin não tem o arquivo alterado: as opções vão na linha de comando e valem só para aquela abertura.
/// `ShaderCompilationMode=3` = pula o desenho enquanto o shader compila, em vez de travar o jogo.
pub(crate) const DOLPHIN: [&str; 5] = [
    "Graphics.Settings.ShaderCompilationMode=3",
    "Graphics.Settings.MSAA=1",
    "Graphics.Settings.SSAA=False",
    "Graphics.Hacks.EFBScaledCopy=False",
    "Dolphin.Core.CPUThread=True",
];

/// Resolução usada no modo ultra onde dá para ficar abaixo da nativa.
pub(crate) fn below_native(emu: &str) -> Option<&'static str> {
    match emu {
        "rpcs3" => Some("50"),
        "eden" => Some("2"),
        "yuzu" | "suyu" | "citron" | "sudachi" => Some("1"),
        _ => None,
    }
}
