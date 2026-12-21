//! Capas em 3D: só são buscadas e mostradas com "Capas em 3D" ligado, e só dos consoles que têm fonte pronta.
mod common;
use common::*;
use std::path::PathBuf;

/// Mesmo cálculo do Aurora para o id do jogo (hash do caminho em minúsculas).
fn game_id(path: &std::path::Path) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in path.to_string_lossy().to_lowercase().bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

/// Um PNG com transparência de verdade (uma "caixa" pequena).
fn png_with_alpha() -> Vec<u8> {
    let mut img = image::RgbaImage::new(120, 160);
    for (x, y, p) in img.enumerate_pixels_mut() {
        *p = if x > 10 && x < 110 && y > 8 && y < 150 {
            image::Rgba([200, 40, 40, 255])
        } else {
            image::Rgba([0, 0, 0, 0])
        };
    }
    let mut out = vec![];
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

struct Setup {
    cover_3d: bool,
    system_dir: &'static str,
    rom: &'static str,
    seed_3d: bool,
}

fn setup(s: &'static Setup) -> impl FnOnce(&PathBuf, &PathBuf) {
    move |data, roms| {
        std::fs::create_dir_all(roms.join(s.system_dir)).unwrap();
        let rom = roms.join(s.system_dir).join(s.rom);
        std::fs::write(&rom, b"rom").unwrap();
        let id = game_id(&rom);
        std::fs::create_dir_all(data.join("covers")).unwrap();
        if s.seed_3d {
            std::fs::write(data.join("covers").join(format!("{id}.3d2.png")), png_with_alpha()).unwrap();
        }
        // a capa plana já existe e a lista de capas está em cache: sem rede nenhuma para o que não é 3D
        let mut flat = image::RgbImage::new(60, 80);
        for p in flat.pixels_mut() {
            *p = image::Rgb([30, 80, 160]);
        }
        flat.save(data.join("covers").join(format!("{id}.jpg"))).unwrap();
        std::fs::write(data.join("covers").join(format!("{id}.nobox")), "").unwrap();
        std::fs::write(
            data.join("config.toml"),
            format!(
                "first_run_done = true\naccount_asked = true\ncover_3d = {}\nrom_dirs = [{:?}]\n",
                s.cover_3d,
                roms.to_string_lossy()
            ),
        )
        .unwrap();
    }
}

#[test]
fn e2e_cover_3d_on_shows_the_ready_made_3d_cover() {
    if skip() {
        return;
    }
    static S: Setup = Setup {
        cover_3d: true,
        system_dir: "GBA",
        rom: "Jogo.gba",
        seed_3d: true,
    };
    let mut r = start_with("c3d-on", "wait,wait,wait,wait", setup(&S));
    let log = wait_log(&mut r, "script done", 30);
    assert!(
        log.contains("capa 3D: textura carregada"),
        "a capa 3D pronta não foi carregada\n{log}"
    );
    assert!(
        !log.contains("capa 3D: buscando"),
        "já existia: não devia baixar de novo\n{log}"
    );
}

#[test]
fn e2e_cover_3d_off_never_loads_or_downloads_3d_covers() {
    if skip() {
        return;
    }
    static S: Setup = Setup {
        cover_3d: false,
        system_dir: "GBA",
        rom: "Jogo.gba",
        seed_3d: true,
    };
    let mut r = start_with("c3d-off", "wait,wait,wait,wait", |d, roms| {
        setup(&S)(d, roms);
        // um segundo jogo, sem capa 3D: com a opção desligada também não pode ser buscado
        std::fs::write(roms.join("GBA").join("Sem Capa Xyz.gba"), b"rom").unwrap();
    });
    let log = wait_log(&mut r, "script done", 30);
    assert!(
        !log.contains("capa 3D"),
        "com a opção desligada nada de 3D acontece\n{log}"
    );
}

#[test]
fn e2e_cover_3d_is_searched_only_for_consoles_with_a_source() {
    if skip() {
        return;
    }
    static WITH: Setup = Setup {
        cover_3d: true,
        system_dir: "GBA",
        rom: "Jogo Sem Capa 3D Xyz.gba",
        seed_3d: false,
    };
    let mut r = start_with("c3d-src", "wait,wait,wait", setup(&WITH));
    let log = wait_log(&mut r, "script done", 30);
    assert!(
        log.contains("capa 3D: buscando Jogo Sem Capa 3D Xyz (gba)"),
        "GBA tem fonte\n{log}"
    );
    drop(r);
    static XBOX: Setup = Setup {
        cover_3d: true,
        system_dir: "X360",
        rom: "Jogo.xex",
        seed_3d: false,
    };
    let mut r2 = start_with("c3d-x360", "wait,wait,wait", setup(&XBOX));
    let log2 = wait_log(&mut r2, "script done", 30);
    assert!(
        log2.contains("capa 3D: buscando Jogo (x360)"),
        "Xbox 360 tem fonte (LaunchBox)\n{log2}"
    );
}

/// PSP, PS3, Vita, Switch e 3DS vêm do VGS Covers (pelo título): a busca também começa para eles.
#[test]
fn e2e_cover_3d_is_searched_for_vgs_consoles_too() {
    if skip() {
        return;
    }
    static S: Setup = Setup {
        cover_3d: true,
        system_dir: "3DS",
        rom: "Jogo Tres Ds Xyz.3ds",
        seed_3d: false,
    };
    let mut r = start_with("c3d-vgs", "wait,wait,wait", setup(&S));
    let log = wait_log(&mut r, "script done", 30);
    assert!(
        log.contains("capa 3D: buscando Jogo Tres Ds Xyz (3ds)"),
        "3DS tem fonte (VGS)\n{log}"
    );
}

#[test]
fn e2e_turning_the_option_on_starts_the_3d_search() {
    if skip() {
        return;
    }
    static S: Setup = Setup {
        cover_3d: false,
        system_dir: "GBA",
        rom: "Outro Jogo Xyz.gba",
        seed_3d: false,
    };
    let mut r = start_with("c3d-toggle", "settings,to:Capas em 3D,accept,wait,wait,back", setup(&S));
    let log = wait_log(&mut r, "script done", 30);
    assert!(
        log.contains("capa 3D: buscando Outro Jogo Xyz"),
        "ligar a opção devia buscar as capas\n{log}"
    );
}
