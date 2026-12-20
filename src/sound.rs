//! Som de abertura estilo console, sintetizado em código (sem arquivos nem bibliotecas de áudio).
//! Gerado em outra thread e tocado pelo Windows (PlaySoundW) a partir da memória.

const RATE: u32 = 44_100;
const SECS: f32 = 3.4;

/// Sintetiza o jingle: arpejo ascendente cintilante + "pad" grave + eco estéreo. Devolve um WAV 16-bit estéreo.
pub fn startup_wav() -> Vec<u8> {
    let n = (RATE as f32 * SECS) as usize;
    let mut l = vec![0f32; n];
    let mut r = vec![0f32; n];
    let tau = std::f32::consts::TAU;
    let sr = RATE as f32;

    // notas (Hz): Dó maior com 9ª/lídia, subindo — soa "aurora"
    let notes = [(523.25f32, 0.00f32), (659.25, 0.16), (783.99, 0.32), (987.77, 0.50), (1174.66, 0.70), (1567.98, 0.95)];
    for (k, &(f, start)) in notes.iter().enumerate() {
        let s0 = (start * sr) as usize;
        let pan = if k % 2 == 0 { 0.38 } else { 0.62 };
        for i in s0..n {
            let t = (i - s0) as f32 / sr;
            let env = (1.0 - (-t * 220.0).exp()) * (-t * (1.5 + k as f32 * 0.12)).exp();
            if env < 1e-4 && t > 0.1 {
                break;
            }
            // fundamental + harmônicos suaves + leve desafinação (chorus)
            let v = (tau * f * t).sin()
                + 0.35 * (tau * f * 2.0 * t).sin()
                + 0.12 * (tau * f * 3.0 * t).sin()
                + 0.5 * (tau * f * 1.004 * t).sin();
            let a = v * env * 0.16;
            l[i] += a * (1.0 - pan);
            r[i] += a * pan;
        }
    }
    // pad grave com entrada lenta (dá "corpo")
    for &f in &[130.81f32, 196.0, 261.63] {
        for i in 0..n {
            let t = i as f32 / sr;
            let env = (1.0 - (-t * 5.0).exp()) * (-t * 0.9).exp();
            let v = (tau * f * t).sin() * 0.5 + (tau * f * 1.003 * t).sin() * 0.4;
            let a = v * env * 0.11;
            l[i] += a;
            r[i] += a;
        }
    }
    // eco ping-pong
    let (d1, d2) = ((0.21 * sr) as usize, (0.34 * sr) as usize);
    for i in 0..n {
        if i >= d1 {
            r[i] += l[i - d1] * 0.32;
        }
        if i >= d2 {
            l[i] += r[i - d2] * 0.24;
        }
    }
    // normaliza + fade-out final
    let peak = l.iter().chain(r.iter()).fold(0f32, |m, &x| m.max(x.abs())).max(1e-6);
    let g = 0.8 / peak;
    let fade = (0.45 * sr) as usize;
    let mut pcm: Vec<u8> = Vec::with_capacity(n * 4);
    for i in 0..n {
        let f = if i + fade > n { (n - i) as f32 / fade as f32 } else { 1.0 };
        for s in [l[i], r[i]] {
            let v = ((s * g * f).clamp(-1.0, 1.0) * 32767.0) as i16;
            pcm.extend_from_slice(&v.to_le_bytes());
        }
    }
    let mut w = Vec::with_capacity(44 + pcm.len());
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes()); // PCM
    w.extend_from_slice(&2u16.to_le_bytes()); // estéreo
    w.extend_from_slice(&RATE.to_le_bytes());
    w.extend_from_slice(&(RATE * 4).to_le_bytes());
    w.extend_from_slice(&4u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    w.extend_from_slice(&pcm);
    w
}

// ---------------- efeitos de navegação ----------------

#[derive(Clone, Copy, Debug)]
pub enum Sfx {
    Move,
    Select,
    Back,
    Tab,
    Open,
    Fav,
}

/// Tom com varredura de frequência (f0 -> f1), envelope de ataque rápido e queda exponencial.
fn tone(buf: &mut Vec<f32>, start: f32, f0: f32, f1: f32, dur: f32, decay: f32, amp: f32) {
    let sr = RATE as f32;
    let from = (start * sr) as usize;
    let n = (dur * sr) as usize;
    if buf.len() < from + n {
        buf.resize(from + n, 0.0);
    }
    let mut ph = 0f32;
    for i in 0..n {
        let t = i as f32 / sr;
        let f = f0 + (f1 - f0) * (i as f32 / n as f32);
        ph += std::f32::consts::TAU * f / sr;
        let env = (1.0 - (-t * 900.0).exp()) * (-t * decay).exp();
        buf[from + i] += (ph.sin() + 0.25 * (ph * 2.0).sin()) * env * amp;
    }
}

fn mono_wav(samples: &[f32]) -> Vec<u8> {
    let peak = samples.iter().fold(0f32, |m, &x| m.max(x.abs())).max(1e-6);
    let g = (0.7f32 / peak).min(1.0);
    let n = samples.len();
    let fade = (0.01 * RATE as f32) as usize;
    let mut pcm = Vec::with_capacity(n * 2);
    for (i, &x) in samples.iter().enumerate() {
        let f = if i + fade > n { (n - i) as f32 / fade as f32 } else { 1.0 };
        pcm.extend_from_slice(&(((x * g * f).clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    let mut w = Vec::with_capacity(44 + pcm.len());
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes());
    w.extend_from_slice(&RATE.to_le_bytes());
    w.extend_from_slice(&(RATE * 2).to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    w.extend_from_slice(&pcm);
    w
}

pub fn sfx_wav(s: Sfx) -> Vec<u8> {
    let mut b = Vec::new();
    match s {
        // "tique" curto e suave ao mover o foco
        Sfx::Move => {
            tone(&mut b, 0.0, 1500.0, 1250.0, 0.05, 90.0, 0.5);
            tone(&mut b, 0.0, 750.0, 700.0, 0.05, 90.0, 0.25);
        }
        // confirmação: dois toques ascendentes
        Sfx::Select => {
            tone(&mut b, 0.0, 880.0, 880.0, 0.09, 28.0, 0.5);
            tone(&mut b, 0.055, 1320.0, 1320.0, 0.14, 24.0, 0.55);
        }
        // voltar: descendente
        Sfx::Back => {
            tone(&mut b, 0.0, 740.0, 740.0, 0.08, 30.0, 0.5);
            tone(&mut b, 0.05, 494.0, 440.0, 0.13, 26.0, 0.5);
        }
        // trocar de aba: varredura rápida
        Sfx::Tab => {
            tone(&mut b, 0.0, 520.0, 980.0, 0.09, 38.0, 0.45);
            tone(&mut b, 0.03, 1040.0, 1040.0, 0.06, 60.0, 0.2);
        }
        // abrir menu: acorde curto e brilhante
        Sfx::Open => {
            tone(&mut b, 0.0, 523.0, 523.0, 0.2, 14.0, 0.35);
            tone(&mut b, 0.02, 784.0, 784.0, 0.2, 14.0, 0.35);
            tone(&mut b, 0.04, 1047.0, 1047.0, 0.2, 16.0, 0.3);
        }
        // favoritar: brilho em arpejo
        Sfx::Fav => {
            tone(&mut b, 0.0, 1568.0, 1568.0, 0.08, 30.0, 0.4);
            tone(&mut b, 0.045, 2093.0, 2093.0, 0.08, 30.0, 0.4);
            tone(&mut b, 0.09, 2637.0, 2637.0, 0.16, 22.0, 0.4);
        }
    }
    mono_wav(&b)
}

enum Msg {
    Startup,
    Fx(Sfx),
}

static TX: std::sync::OnceLock<std::sync::mpsc::Sender<Msg>> = std::sync::OnceLock::new();
static BORN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

fn play_mem(w: &'static [u8]) {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    let ok = unsafe { PlaySoundW(w.as_ptr() as *const u16, std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
    crate::paths::dbg(&format!("sound len={} ok={ok}", w.len()));
}

/// Inicia a thread de áudio e toca a abertura. Tudo é sintetizado lá, sem atrasar a janela.
pub fn init() {
    if std::env::var_os("AURORA_MUTE").is_some() {
        return;
    }
    let (tx, rx) = std::sync::mpsc::channel::<Msg>();
    let _ = TX.set(tx);
    std::thread::spawn(move || {
        let startup: &'static [u8] = Box::leak(startup_wav().into_boxed_slice());
        let mk = |s| -> &'static [u8] { Box::leak(sfx_wav(s).into_boxed_slice()) };
        let (mv, sel, back, tab, open, fav) = (mk(Sfx::Move), mk(Sfx::Select), mk(Sfx::Back), mk(Sfx::Tab), mk(Sfx::Open), mk(Sfx::Fav));
        while let Ok(m) = rx.recv() {
            play_mem(match m {
                Msg::Startup => startup,
                Msg::Fx(Sfx::Move) => mv,
                Msg::Fx(Sfx::Select) => sel,
                Msg::Fx(Sfx::Back) => back,
                Msg::Fx(Sfx::Tab) => tab,
                Msg::Fx(Sfx::Open) => open,
                Msg::Fx(Sfx::Fav) => fav,
            });
        }
    });
}

/// Toca a música de abertura (chamado quando a animação de abertura começa) e liga os efeitos 3,2 s depois.
pub fn start_startup() {
    let _ = BORN.set(std::time::Instant::now());
    if let Some(tx) = TX.get() {
        let _ = tx.send(Msg::Startup);
    }
}

/// Toca um efeito (não bloqueia). Nos primeiros segundos fica quieto para não cortar a música de abertura.
pub fn play(s: Sfx) {
    if BORN.get().map_or(true, |b| b.elapsed() < Duration::from_millis(3200)) {
        return;
    }
    if let Some(tx) = TX.get() {
        let _ = tx.send(Msg::Fx(s));
    }
}

use std::time::Duration;

#[cfg(test)]
mod tests {
    #[test]
    fn sfx_are_short_and_valid() {
        for s in [super::Sfx::Move, super::Sfx::Select, super::Sfx::Back, super::Sfx::Tab, super::Sfx::Open, super::Sfx::Fav] {
            let w = super::sfx_wav(s);
            assert_eq!(&w[0..4], b"RIFF");
            assert!(w.len() > 1000 && w.len() < 40_000, "{s:?} {}", w.len());
        }
    }

    fn u32at(w: &[u8], o: usize) -> u32 { u32::from_le_bytes([w[o], w[o + 1], w[o + 2], w[o + 3]]) }
    fn u16at(w: &[u8], o: usize) -> u16 { u16::from_le_bytes([w[o], w[o + 1]]) }
    fn samples(w: &[u8]) -> Vec<i16> { w[44..].chunks(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect() }

    /// O que o PlaySoundW exige: cabeçalho coerente com o tamanho real do arquivo.
    fn assert_playable(w: &[u8], channels: u16) {
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        assert_eq!(&w[36..40], b"data");
        assert_eq!(u32at(w, 4) as usize, w.len() - 8, "tamanho RIFF");
        assert_eq!(u32at(w, 40) as usize, w.len() - 44, "tamanho dos dados");
        assert_eq!(u16at(w, 20), 1, "PCM");
        assert_eq!(u16at(w, 22), channels);
        assert_eq!(u32at(w, 24), super::RATE);
        assert_eq!(u16at(w, 34), 16, "16 bits");
        assert_eq!(u32at(w, 28), super::RATE * channels as u32 * 2, "bytes por segundo");
        assert_eq!(u16at(w, 32), channels * 2, "bloco");
        assert_eq!((w.len() - 44) % (channels as usize * 2), 0, "quadros inteiros");
    }

    #[test]
    fn every_effect_is_a_playable_audible_wav() {
        for s in [super::Sfx::Move, super::Sfx::Select, super::Sfx::Back, super::Sfx::Tab, super::Sfx::Open, super::Sfx::Fav] {
            let w = super::sfx_wav(s);
            assert_playable(&w, 1);
            let peak = samples(&w).iter().map(|&x| (x as i32).abs()).max().unwrap();
            assert!(peak > 8000, "{s:?} quase mudo (pico {peak})"); // som mudo = "não toca"
            assert!(peak < 32767, "{s:?} estourou (clipping)");
            let secs = (w.len() - 44) as f32 / (super::RATE * 2) as f32;
            assert!(secs > 0.04 && secs < 0.5, "{s:?} dura {secs}s");
        }
    }

    #[test]
    fn effects_are_different_from_each_other() {
        let all: Vec<Vec<u8>> = [super::Sfx::Move, super::Sfx::Select, super::Sfx::Back, super::Sfx::Tab, super::Sfx::Open, super::Sfx::Fav].into_iter().map(super::sfx_wav).collect();
        for i in 0..all.len() {
            for j in i + 1..all.len() {
                assert_ne!(all[i], all[j], "efeitos {i} e {j} iguais");
            }
        }
    }

    #[test]
    fn startup_jingle_is_a_playable_stereo_wav_of_about_three_seconds() {
        let w = super::startup_wav();
        assert_playable(&w, 2);
        let secs = (w.len() - 44) as f32 / (super::RATE * 4) as f32;
        assert!((3.3..3.5).contains(&secs), "dura {secs}s");
        let s = samples(&w);
        let peak = s.iter().map(|&x| (x as i32).abs()).max().unwrap();
        assert!(peak > 20000 && peak < 32767, "volume {peak}");
        // os dois canais têm som (estéreo de verdade) e o final desaparece sem estalo
        let (l, r): (Vec<i16>, Vec<i16>) = (s.iter().step_by(2).copied().collect(), s.iter().skip(1).step_by(2).copied().collect());
        assert!(l.iter().any(|&x| x.abs() > 3000) && r.iter().any(|&x| x.abs() > 3000));
        assert!(s[s.len() - 20..].iter().all(|&x| x.abs() < 300), "corte seco no fim");
    }

    #[test]
    fn effects_are_silent_until_the_jingle_has_started_and_never_panic() {
        // sem init()/start_startup() (como num teste ou com AURORA_MUTE) tocar não pode quebrar nada
        for s in [super::Sfx::Move, super::Sfx::Select, super::Sfx::Back, super::Sfx::Tab, super::Sfx::Open, super::Sfx::Fav] {
            super::play(s);
        }
        super::start_startup();
        super::play(super::Sfx::Move);
    }

    #[test]
    fn wav_is_valid_and_fast() {
        let t = std::time::Instant::now();
        let w = super::startup_wav();
        println!("gerado em {:?}, {} bytes", t.elapsed(), w.len());
        assert_eq!(&w[0..4], b"RIFF");
        assert!(w.len() > 500_000);
        std::fs::write(std::env::temp_dir().join("aurora-startup.wav"), &w).unwrap();
    }
}
