//! Música do jogo: o som que o XMB/PSP toca ao destacar o jogo (`SND0.AT3`, ATRAC3+) é lido de dentro do próprio
//! jogo (ISO ou pasta), decodificado em Rust puro (`libatrac`) e tocado em loop enquanto o jogo está selecionado.
//! Nada é baixado: o arquivo já faz parte do jogo do usuário.
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

/// Consoles cujo jogo guarda a música em `SND0.AT3`.
pub fn supported(system: &str) -> bool {
    folder_for(system).is_some() || system == "3ds"
}

fn folder_for(system: &str) -> Option<&'static str> {
    match system {
        "psp" => Some("PSP_GAME"),
        "ps3" => Some("PS3_GAME"),
        _ => None,
    }
}

const SECTOR: u64 = 2048;

fn u32_le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

/// Procura `parts` (pastas e arquivo) numa imagem ISO 9660 de setores de 2048 bytes: (posição, tamanho).
pub fn iso_find<R: Read + Seek>(f: &mut R, parts: &[&str]) -> Option<(u64, u32)> {
    let mut pvd = [0u8; 2048];
    f.seek(SeekFrom::Start(16 * SECTOR)).ok()?;
    f.read_exact(&mut pvd).ok()?;
    if &pvd[1..6] != b"CD001" {
        return None;
    }
    let (mut lba, mut len) = (u32_le(&pvd, 156 + 2) as u64, u32_le(&pvd, 156 + 10) as usize);
    for (i, want) in parts.iter().enumerate() {
        if len == 0 || len > 4 << 20 {
            return None;
        }
        let mut dir = vec![0u8; len];
        f.seek(SeekFrom::Start(lba * SECTOR)).ok()?;
        f.read_exact(&mut dir).ok()?;
        let mut o = 0;
        let mut found = None;
        while o + 33 < dir.len() {
            let rl = dir[o] as usize;
            if rl == 0 {
                o = (o / 2048 + 1) * 2048; // o resto do setor está vazio
                continue;
            }
            let nl = dir[o + 32] as usize;
            if o + 33 + nl <= dir.len() {
                let name = String::from_utf8_lossy(&dir[o + 33..o + 33 + nl]).to_string();
                let name = name.split(';').next().unwrap_or("").to_string();
                if name.eq_ignore_ascii_case(want) {
                    found = Some((u32_le(&dir, o + 2) as u64, u32_le(&dir, o + 10)));
                    break;
                }
            }
            o += rl;
        }
        let (l, n) = found?;
        if i + 1 == parts.len() {
            return Some((l * SECTOR, n));
        }
        lba = l;
        len = n as usize;
    }
    None
}

/// Lê o `SND0.AT3` do jogo: dentro de um `.iso` ou numa pasta de jogo (PS3_GAME/SND0.AT3).
pub fn snd0_bytes(path: &Path, system: &str) -> Option<Vec<u8>> {
    let folder = folder_for(system)?;
    const MAX: u32 = 16 << 20;
    if path.is_file() && path.extension().is_some_and(|e| e.eq_ignore_ascii_case("iso")) {
        let mut f = std::fs::File::open(path).ok()?;
        let (pos, size) = iso_find(&mut f, &[folder, "SND0.AT3"])?;
        if size == 0 || size > MAX {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        f.seek(SeekFrom::Start(pos)).ok()?;
        f.read_exact(&mut buf).ok()?;
        return Some(buf);
    }
    // pasta de jogo (ou um arquivo dentro dela, como o EBOOT.BIN): sobe até achar PS3_GAME/PSP_GAME
    let mut dir = if path.is_dir() { Some(path) } else { path.parent() };
    for _ in 0..4 {
        let d = dir?;
        let cand = d.join(folder).join("SND0.AT3");
        if cand.is_file() {
            let meta = std::fs::metadata(&cand).ok()?;
            return (meta.len() > 0 && meta.len() <= MAX as u64)
                .then(|| std::fs::read(cand).ok())
                .flatten();
        }
        dir = d.parent();
    }
    None
}

/// PCM decodificado: taxa, canais e amostras intercaladas.
pub struct Pcm {
    pub rate: u32,
    pub channels: u16,
    pub samples: Vec<i16>,
}

/// Decodifica um arquivo ATRAC3+ (RIFF "fmt " 0xFFFE) para PCM.
pub fn decode(at3: &[u8]) -> Option<Pcm> {
    let w = libatrac::AtracWave::parse(at3).ok()?;
    let ch = w.channels() as usize;
    if ch == 0 || ch > 2 {
        return None;
    }
    let mut dec = libatrac::Atrac3PlusDecoder::new(w.channels(), w.block_align() as usize).ok()?;
    let mut samples: Vec<i16> = Vec::with_capacity(w.packet_count() * 2048 * ch);
    let mut out = vec![0i16; ch * 2048];
    let mut bad = 0;
    for p in w.packets() {
        match dec.decode_i16(p, &mut out) {
            Ok(n) => samples.extend_from_slice(&out[..n * ch]),
            Err(_) => {
                bad += 1;
                samples.extend(std::iter::repeat_n(0, 2048 * ch));
            }
        }
    }
    (bad * 4 < w.packet_count().max(1) && !samples.is_empty()).then_some(Pcm {
        rate: w.sample_rate(),
        channels: w.channels(),
        samples,
    })
}

/// WAV 16-bit com ganho e entrada suave (fade-in) no começo.
pub fn to_wav(pcm: &Pcm, gain: f32, fade_ms: u32) -> Vec<u8> {
    let ch = pcm.channels as usize;
    let fade = (pcm.rate as u64 * fade_ms as u64 / 1000) as usize * ch;
    let mut data = Vec::with_capacity(pcm.samples.len() * 2);
    for (i, s) in pcm.samples.iter().enumerate() {
        let f = if fade > 0 && i < fade {
            i as f32 / fade as f32
        } else {
            1.0
        };
        let v = (*s as f32 * gain * f).clamp(-32768.0, 32767.0) as i16;
        data.extend_from_slice(&v.to_le_bytes());
    }
    let mut o = Vec::with_capacity(44 + data.len());
    o.extend_from_slice(b"RIFF");
    o.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    o.extend_from_slice(b"WAVEfmt ");
    o.extend_from_slice(&16u32.to_le_bytes());
    o.extend_from_slice(&1u16.to_le_bytes());
    o.extend_from_slice(&pcm.channels.to_le_bytes());
    o.extend_from_slice(&pcm.rate.to_le_bytes());
    o.extend_from_slice(&(pcm.rate * pcm.channels as u32 * 2).to_le_bytes());
    o.extend_from_slice(&(pcm.channels * 2).to_le_bytes());
    o.extend_from_slice(&16u16.to_le_bytes());
    o.extend_from_slice(b"data");
    o.extend_from_slice(&(data.len() as u32).to_le_bytes());
    o.extend_from_slice(&data);
    o
}

// ---------------- reprodução ----------------

static GENERATION: AtomicU64 = AtomicU64::new(0);
/// O WAV tocando agora (precisa ficar vivo enquanto o Windows lê da memória).
static PLAYING: Mutex<Option<Vec<u8>>> = Mutex::new(None);

fn mute() -> bool {
    std::env::var_os("AURORA_MUTE").is_some()
}

/// Para a música (e invalida qualquer pedido ainda em andamento).
pub fn stop() {
    GENERATION.fetch_add(1, Ordering::SeqCst);
    halt();
}

/// Buffers já parados mas que o Windows ainda pode estar lendo. O `PlaySoundW` assíncrono lê o WAV da memória em outra
/// thread (wdmaud.drv) e mesmo depois do pedido de parar ela pode terminar um bloco: liberar o buffer na hora fazia o
/// programa fechar sozinho (acesso inválido dentro do driver de áudio). Ficam aqui até haver outros mais novos.
static RETIRED: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());
/// Quantos buffers parados são guardados antes de o mais antigo ser liberado.
const KEEP_RETIRED: usize = 3;

/// Põe `wav` na lista de parados e devolve o que passou do limite (o mais antigo), que aí sim pode ser liberado.
fn retire_into(list: &mut Vec<Vec<u8>>, wav: Vec<u8>) -> Option<Vec<u8>> {
    list.push(wav);
    (list.len() > KEEP_RETIRED).then(|| list.remove(0))
}

/// Guarda um buffer parado em vez de liberá-lo; só o mais antigo (já bem longe de ser lido) é devolvido ao sistema.
fn retire(wav: Vec<u8>) {
    let old = retire_into(&mut RETIRED.lock().unwrap_or_else(|e| e.into_inner()), wav);
    drop(old); // fora do cadeado
}

fn halt() {
    let mut p = PLAYING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(wav) = p.take() {
        crate::paths::dbg("música: parada");
        #[cfg(windows)]
        if !mute() {
            use windows_sys::Win32::Media::Audio::PlaySoundW;
            unsafe { PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0) };
        }
        #[cfg(not(windows))]
        crate::audio::stop_music();
        retire(wav); // só depois de parar, e sem liberar já
    }
}

/// Toca `wav` só se o pedido `my` ainda vale. A conferência é feita com o cadeado: preparar o áudio leva um tempo, e se o
/// usuário mudou de jogo nesse meio a música antiga começaria e ninguém mais a pararia.
fn start(my: u64, wav: Vec<u8>) {
    let mut p = PLAYING.lock().unwrap_or_else(|e| e.into_inner());
    if GENERATION.load(Ordering::SeqCst) != my {
        return;
    }
    #[cfg(windows)]
    if !mute() {
        use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_LOOP, SND_MEMORY, SND_NODEFAULT};
        unsafe { PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0) };
        if let Some(old) = p.replace(wav) {
            retire(old);
        }
        let w = p.as_ref().unwrap();
        let ok = unsafe {
            PlaySoundW(
                w.as_ptr() as *const u16,
                std::ptr::null_mut(),
                SND_MEMORY | SND_ASYNC | SND_LOOP | SND_NODEFAULT,
            )
        };
        crate::paths::dbg(&format!("música: PlaySound ok={ok} ({} bytes)", w.len()));
        return;
    }
    #[cfg(not(windows))]
    if !mute() {
        let ok = crate::audio::loop_music(&wav);
        crate::paths::dbg(&format!("música: ALSA ok={ok} ({} bytes)", wav.len()));
    }
    if let Some(old) = p.replace(wav) {
        retire(old);
    }
}

/// Lê, decodifica e toca (em segundo plano) a música do jogo. Se outro pedido chegar antes, este é descartado.
pub fn play_game(path: std::path::PathBuf, system: String, title: String) {
    let my = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    halt();
    std::thread::spawn(move || {
        let pcm = if system == "3ds" {
            match crate::music3ds::game_pcm(&path) {
                Ok(p) => p,
                Err(e) => {
                    crate::paths::dbg(&format!("música: {title} sem som no banner ({e})"));
                    return;
                }
            }
        } else {
            let Some(at3) = snd0_bytes(&path, &system) else {
                crate::paths::dbg(&format!("música: {title} não tem SND0.AT3"));
                return;
            };
            let Some(pcm) = decode(&at3) else {
                crate::paths::dbg(&format!("música: não consegui decodificar a de {title}"));
                return;
            };
            pcm
        };
        finish(my, &title, pcm);
    });
}

/// Última etapa: se o pedido ainda vale, prepara o áudio e toca.
fn finish(my: u64, title: &str, pcm: Pcm) {
    if GENERATION.load(Ordering::SeqCst) != my {
        return;
    }
    crate::paths::dbg(&format!(
        "música: tocando {title} ({:.0} s, {} Hz)",
        pcm.samples.len() as f32 / (pcm.rate as f32 * pcm.channels as f32),
        pcm.rate
    ));
    start(my, to_wav(&pcm, 0.55, 900));
}

#[cfg(test)]
mod tests {
    #[test]
    fn music_that_gets_ready_after_the_game_changed_never_starts() {
        let old = super::GENERATION.load(std::sync::atomic::Ordering::SeqCst);
        super::stop(); // o usuário mudou de jogo enquanto o áudio era preparado
        super::start(old, vec![9u8; 2048]);
        let playing = super::PLAYING.lock().unwrap_or_else(|e| e.into_inner());
        assert!(
            !playing.as_ref().is_some_and(|w| w.len() == 2048),
            "a música do jogo anterior começou depois da troca"
        );
    }

    #[cfg(windows)]
    /// Volume (0 a 1) que ESTE processo está mandando para a saída de som agora, lido do mixer do Windows.
    fn peak() -> f32 {
        use windows::core::Interface;
        use windows::Win32::Media::Audio::Endpoints::IAudioMeterInformation;
        use windows::Win32::Media::Audio::*;
        use windows::Win32::System::Com::*;
        let mut top = 0.0f32;
        for _ in 0..8 {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                let en: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).unwrap();
                let dev = en.GetDefaultAudioEndpoint(eRender, eConsole).unwrap();
                let mgr: IAudioSessionManager2 = dev.Activate(CLSCTX_ALL, None).unwrap();
                let list = mgr.GetSessionEnumerator().unwrap();
                for i in 0..list.GetCount().unwrap() {
                    let ctl = list.GetSession(i).unwrap();
                    let c2: IAudioSessionControl2 = ctl.cast().unwrap();
                    if c2.GetProcessId().unwrap_or(0) == std::process::id() {
                        let m: IAudioMeterInformation = ctl.cast().unwrap();
                        top = top.max(m.GetPeakValue().unwrap_or(0.0));
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        top
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    fn tone() -> crate::gamemusic::Pcm {
        // 20 s de um tom baixinho, como uma música de jogo
        let samples = (0..48_000 * 20 * 2)
            .map(|i| (((i / 2) % 100) as i16 - 50) * 40)
            .collect();
        super::Pcm {
            samples,
            rate: 48_000,
            channels: 2,
        }
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    fn settle() {
        std::thread::sleep(std::time::Duration::from_millis(500));
    }

    #[cfg(windows)]
    /// Com o áudio de verdade: o som para quando a música para, mesmo depois de trocas rápidas, e uma música que ficou
    /// pronta tarde (o usuário já mudou de jogo) não começa a tocar.
    /// `cargo test --release --bin aurora real_audio_silence -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_audio_silence_after_changing_game() {
        let play = || {
            let now = super::GENERATION.load(std::sync::atomic::Ordering::SeqCst);
            super::start(now, super::to_wav(&tone(), 0.55, 900))
        };
        play();
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let on = peak();
        println!("tocando: {on}");
        assert!(on > 0.001, "o medidor não ouviu nada: {on}");
        super::stop();
        settle();
        let off = peak();
        println!("depois de parar: {off}");
        assert!(off < 0.001, "continuou tocando depois de parar: {off}");
        // trocas rápidas de jogo e por fim um jogo sem música
        for round in 0..5 {
            for i in 0..40u64 {
                play();
                std::thread::sleep(std::time::Duration::from_millis(i % 9 * 12));
                if i % 3 == 0 {
                    super::stop();
                }
            }
            super::stop();
            settle();
            let off = peak();
            println!("rodada {round}: {off}");
            assert!(off < 0.001, "rodada {round}: continuou tocando: {off}");
        }
        // o usuário mudou de jogo enquanto a música anterior ainda estava sendo preparada
        let mine = super::GENERATION.load(std::sync::atomic::Ordering::SeqCst);
        super::stop();
        super::finish(mine, "Jogo antigo", tone());
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let late = peak();
        println!("música que ficou pronta tarde: {late}");
        super::stop();
        assert!(
            late < 0.001,
            "a música do jogo anterior começou depois da troca: {late}"
        );
    }

    #[cfg(windows)]
    /// Com o driver de áudio de verdade: troca/para a música centenas de vezes seguidas, soltando o buffer logo em
    /// seguida (como o programa fazia). Sem a correção o processo morre com acesso inválido em wdmaud.drv.
    /// `cargo test --release --bin aurora real_audio_stress -- --ignored --nocapture` (toca de verdade, em volume baixo).
    #[test]
    #[ignore]
    fn real_audio_stress_switching_music_never_crashes() {
        if std::env::var_os("AURORA_MUTE").is_some() {
            return;
        }
        let wav = |n: u8| -> Vec<u8> {
            let samples = 48_000usize * 2 * 20; // 20 s estéreo (~3,8 MB, como as músicas reais), quase silêncio
            let mut v = Vec::with_capacity(44 + samples * 2);
            v.extend_from_slice(b"RIFF");
            v.extend_from_slice(&((36 + samples * 2) as u32).to_le_bytes());
            v.extend_from_slice(b"WAVEfmt ");
            v.extend_from_slice(&16u32.to_le_bytes());
            v.extend_from_slice(&1u16.to_le_bytes());
            v.extend_from_slice(&2u16.to_le_bytes());
            v.extend_from_slice(&48_000u32.to_le_bytes());
            v.extend_from_slice(&(48_000u32 * 4).to_le_bytes());
            v.extend_from_slice(&4u16.to_le_bytes());
            v.extend_from_slice(&16u16.to_le_bytes());
            v.extend_from_slice(b"data");
            v.extend_from_slice(&((samples * 2) as u32).to_le_bytes());
            for i in 0..samples {
                v.extend_from_slice(&(((i as i32 % 64) - 32) as i16 * (n as i16 % 3)).to_le_bytes());
            }
            v
        };
        // ritmos variados: do "para logo depois de começar" (milissegundos) ao tempo de uma música tocando de fato
        for round in 0..600u32 {
            super::start(
                super::GENERATION.load(std::sync::atomic::Ordering::SeqCst),
                wav(round as u8),
            );
            let ms = [0u64, 1, 3, 8, 20, 60, 150][(round % 7) as usize];
            std::thread::sleep(std::time::Duration::from_millis(ms));
            if round % 2 == 0 {
                if std::env::var_os("AURORA_OLD_ORDER").is_some() {
                    // a ordem antiga: o buffer é liberado ANTES de o Windows ser mandado parar (aqui com 2 ms de folga
                    // para a janela da corrida, que no programa é de microssegundos, ficar visível)
                    let taken = PLAYING.lock().unwrap().take();
                    drop(taken);
                    std::thread::sleep(std::time::Duration::from_millis(2));
                    unsafe { windows_sys::Win32::Media::Audio::PlaySoundW(std::ptr::null(), std::ptr::null_mut(), 0) };
                } else {
                    super::halt();
                }
            }
        }
        super::halt();
        println!("600 trocas sem fechar");
    }

    #[test]
    fn a_stopped_song_is_kept_alive_so_the_windows_audio_thread_never_reads_freed_memory() {
        // Regressão: o programa fechava sozinho (acesso inválido em wdmaud.drv) ao trocar ou parar a música, porque o
        // buffer ia para o lixo antes de o PlaySound assíncrono terminar de ler.
        let mut list = Vec::new();
        let bufs: Vec<Vec<u8>> = (0..6).map(|i| vec![i as u8; 1000]).collect();
        let ptrs: Vec<*const u8> = bufs.iter().map(|b| b.as_ptr()).collect();
        let mut freed = Vec::new();
        for b in bufs {
            if let Some(old) = retire_into(&mut list, b) {
                freed.push(old.as_ptr());
            }
        }
        assert_eq!(list.len(), KEEP_RETIRED, "só os mais recentes ficam guardados");
        // nada é liberado enquanto couber na lista; depois, só do mais antigo para o mais novo
        assert_eq!(
            freed,
            ptrs[..6 - KEEP_RETIRED],
            "libera apenas os mais antigos, na ordem"
        );
        let kept: Vec<*const u8> = list.iter().map(|b| b.as_ptr()).collect();
        assert_eq!(
            kept,
            ptrs[6 - KEEP_RETIRED..],
            "os últimos continuam na memória, no mesmo lugar"
        );
        assert!(
            KEEP_RETIRED >= 2,
            "o buffer parado agora e o anterior precisam sobreviver"
        );
    }

    #[test]
    fn stopping_and_replacing_music_many_times_never_frees_the_buffer_in_use() {
        // O que o Windows ainda lê (o último parado) fica vivo depois de `halt` e depois de `start` trocar a faixa.
        let ptr = {
            let mut p = PLAYING.lock().unwrap_or_else(|e| e.into_inner());
            *p = Some(vec![7u8; 4096]);
            p.as_ref().unwrap().as_ptr()
        };
        super::halt();
        let still = RETIRED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .any(|b| b.as_ptr() == ptr);
        assert!(
            still,
            "o buffer parado não foi guardado (seria liberado e lido pelo driver de áudio)"
        );
    }

    use super::*;
    use std::io::Cursor;

    /// ISO mínima: PVD + raiz com PSP_GAME, e PSP_GAME com SND0.AT3.
    fn tiny_iso(payload: &[u8]) -> Vec<u8> {
        let mut img = vec![0u8; 24 * 2048 + payload.len().max(2048)];
        let put = |img: &mut Vec<u8>, at: usize, b: &[u8]| img[at..at + b.len()].copy_from_slice(b);
        let rec = |lba: u32, len: u32, name: &str, dir: bool| -> Vec<u8> {
            let mut r = vec![0u8; 33 + name.len() + (name.len() + 1) % 2];
            r[0] = r.len() as u8;
            r[2..6].copy_from_slice(&lba.to_le_bytes());
            r[10..14].copy_from_slice(&len.to_le_bytes());
            r[25] = if dir { 2 } else { 0 };
            r[32] = name.len() as u8;
            r[33..33 + name.len()].copy_from_slice(name.as_bytes());
            r
        };
        // setor 16: descritor primário; a entrada da raiz fica em 156 (setor 20)
        put(&mut img, 16 * 2048 + 1, b"CD001");
        let root = rec(20, 2048, "\0", true);
        put(&mut img, 16 * 2048 + 156, &root);
        // raiz (setor 20): PSP_GAME -> setor 21
        let d = rec(21, 2048, "PSP_GAME", true);
        put(&mut img, 20 * 2048, &d);
        // PSP_GAME (setor 21): SND0.AT3;1 -> setor 22
        let f = rec(22, payload.len() as u32, "SND0.AT3;1", false);
        put(&mut img, 21 * 2048, &f);
        put(&mut img, 22 * 2048, payload);
        img
    }

    #[test]
    fn only_psp_ps3_and_3ds_have_game_music() {
        assert!(supported("psp") && supported("ps3") && supported("3ds"));
        for s in ["ps2", "ps1", "gba", "switch", "x360", "psvita"] {
            assert!(!supported(s), "{s}");
        }
    }

    #[test]
    fn snd0_is_found_inside_an_iso_and_matches_the_bytes() {
        let payload: Vec<u8> = (0..5000u32).map(|i| (i % 251) as u8).collect();
        let img = tiny_iso(&payload);
        let (pos, size) = iso_find(&mut Cursor::new(&img), &["PSP_GAME", "SND0.AT3"]).unwrap();
        assert_eq!(size as usize, payload.len());
        assert_eq!(&img[pos as usize..pos as usize + size as usize], &payload[..]);
        assert!(iso_find(&mut Cursor::new(&img), &["PS3_GAME", "SND0.AT3"]).is_none());
        assert!(iso_find(&mut Cursor::new(&[0u8; 40000][..]), &["PSP_GAME", "SND0.AT3"]).is_none());
    }

    #[test]
    fn snd0_is_read_from_an_iso_file_and_from_a_game_folder() {
        let dir = std::env::temp_dir().join(format!("aurora-snd0-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Jogo").join("PS3_GAME").join("USRDIR")).unwrap();
        std::fs::write(dir.join("Jogo").join("PS3_GAME").join("SND0.AT3"), b"RIFFfake").unwrap();
        std::fs::write(dir.join("Jogo").join("PS3_GAME").join("USRDIR").join("EBOOT.BIN"), b"x").unwrap();
        // pasta, e um arquivo dentro dela
        assert_eq!(snd0_bytes(&dir.join("Jogo"), "ps3").as_deref(), Some(&b"RIFFfake"[..]));
        let eboot = dir.join("Jogo").join("PS3_GAME").join("USRDIR").join("EBOOT.BIN");
        assert_eq!(snd0_bytes(&eboot, "ps3").as_deref(), Some(&b"RIFFfake"[..]));
        // ISO
        std::fs::write(dir.join("a.iso"), tiny_iso(b"conteudo")).unwrap();
        assert_eq!(snd0_bytes(&dir.join("a.iso"), "psp").as_deref(), Some(&b"conteudo"[..]));
        assert!(snd0_bytes(&dir.join("a.iso"), "gba").is_none(), "console sem música");
        assert!(snd0_bytes(&dir.join("nao-existe.iso"), "psp").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// ATRAC3+ estéreo de 376 bytes por quadro só com silêncio (mesmo cabeçalho dos SND0.AT3 do PSP).
    fn silent_at3(frames: usize) -> Vec<u8> {
        let extra = hex("2200000803000000bfaa23e958cb7144a119fffa01e4ce620100282e0000000000000000");
        let mut fmt = vec![];
        fmt.extend_from_slice(&0xFFFEu16.to_le_bytes());
        fmt.extend_from_slice(&2u16.to_le_bytes());
        fmt.extend_from_slice(&44100u32.to_le_bytes());
        fmt.extend_from_slice(&8096u32.to_le_bytes());
        fmt.extend_from_slice(&376u16.to_le_bytes());
        fmt.extend_from_slice(&0u16.to_le_bytes());
        fmt.extend_from_slice(&extra);
        let mut data = vec![];
        for _ in 0..frames {
            let mut f = vec![0u8; 376];
            f[0] = 0b0110_0000;
            data.extend_from_slice(&f);
        }
        let mut o = b"RIFF".to_vec();
        o.extend_from_slice(&((4 + 8 + fmt.len() + 8 + data.len()) as u32).to_le_bytes());
        o.extend_from_slice(b"WAVEfmt ");
        o.extend_from_slice(&(fmt.len() as u32).to_le_bytes());
        o.extend_from_slice(&fmt);
        o.extend_from_slice(b"data");
        o.extend_from_slice(&(data.len() as u32).to_le_bytes());
        o.extend_from_slice(&data);
        o
    }

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn a_silent_atrac3plus_file_decodes_to_its_length() {
        let pcm = decode(&silent_at3(6)).expect("decodifica");
        assert_eq!((pcm.rate, pcm.channels), (44100, 2));
        assert_eq!(pcm.samples.len(), 6 * 2048 * 2);
        assert!(pcm.samples.iter().all(|s| *s == 0));
    }

    #[test]
    fn garbage_is_not_decoded() {
        assert!(decode(b"isto nao e um arquivo de audio").is_none());
        assert!(decode(&[]).is_none());
    }

    #[test]
    fn the_wav_has_a_valid_header_a_fade_in_and_keeps_the_length() {
        let pcm = Pcm {
            rate: 44100,
            channels: 2,
            samples: vec![10000; 44100 * 2],
        };
        let w = to_wav(&pcm, 0.5, 500);
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        assert_eq!(w.len(), 44 + pcm.samples.len() * 2);
        let s = |i: usize| i16::from_le_bytes([w[44 + i * 2], w[45 + i * 2]]);
        assert_eq!(s(0), 0, "começa em silêncio");
        assert!(s(20000) > 0 && s(20000) < 5000, "sobe devagar: {}", s(20000));
        assert_eq!(s(80000), 5000, "depois do fade fica no ganho (0,5 de 10000)");
    }

    /// Com os jogos reais do PC (ignorado por padrão): decodifica a música do PSP e do PS3.
    #[test]
    #[ignore]
    fn real_games_play_their_music() {
        for (p, sys) in [
            (r"D:\PSP\God of War - Chains of Olympus (USA).iso", "psp"),
            (r"D:\PS3\games\Bleach - Soul Resurreccion (USA).iso", "ps3"),
        ] {
            let at3 = snd0_bytes(Path::new(p), sys).unwrap_or_else(|| panic!("sem SND0 em {p}"));
            let pcm = decode(&at3).unwrap_or_else(|| panic!("não decodificou {p}"));
            let secs = pcm.samples.len() as f32 / (pcm.rate as f32 * pcm.channels as f32);
            let rms = (pcm.samples.iter().map(|s| (*s as f64).powi(2)).sum::<f64>() / pcm.samples.len() as f64).sqrt();
            println!(
                "{sys} {p}: {secs:.1}s {} Hz {} canais RMS {rms:.0}",
                pcm.rate, pcm.channels
            );
            assert!(secs > 3.0 && rms > 500.0, "{p}");
        }
        assert!(snd0_bytes(
            Path::new(r"D:\PS3\games\Call of Duty - Black Ops III (USA) (En,Fr,Es,Pt).iso"),
            "ps3"
        )
        .is_none());
    }
}
