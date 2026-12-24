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
    let notes = [
        (523.25f32, 0.00f32),
        (659.25, 0.16),
        (783.99, 0.32),
        (987.77, 0.50),
        (1174.66, 0.70),
        (1567.98, 0.95),
    ];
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
        let f = if i + fade > n {
            (n - i) as f32 / fade as f32
        } else {
            1.0
        };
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
    tone_a(buf, start, f0, f1, dur, decay, amp, 900.0, true);
}

/// Como `tone`, com a velocidade da subida (`attack`: menor = mais suave) e opção de brilho (2º harmônico).
fn tone_a(buf: &mut Vec<f32>, start: f32, f0: f32, f1: f32, dur: f32, decay: f32, amp: f32, attack: f32, bright: bool) {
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
        let env = (1.0 - (-t * attack).exp()) * (-t * decay).exp();
        buf[from + i] += (ph.sin() + if bright { 0.25 * (ph * 2.0).sin() } else { 0.0 }) * env * amp;
    }
}

fn mono_wav(samples: &[f32]) -> Vec<u8> {
    let peak = samples.iter().fold(0f32, |m, &x| m.max(x.abs())).max(1e-6);
    let g = (0.7f32 / peak).min(1.0);
    let n = samples.len();
    let fade = (0.01 * RATE as f32) as usize;
    let mut pcm = Vec::with_capacity(n * 2);
    for (i, &x) in samples.iter().enumerate() {
        let f = if i + fade > n {
            (n - i) as f32 / fade as f32
        } else {
            1.0
        };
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
        // Todos os efeitos são da família do tique de navegação (o que ficou bom): sine curto e seco, ataque rápido,
        // queda rápida, no máximo ~0,2 s. Nada de notas longas nem varreduras de frequência.
        // confirmação: dois tiques ascendentes
        Sfx::Select => {
            tone(&mut b, 0.0, 988.0, 988.0, 0.07, 70.0, 0.5);
            tone(&mut b, 0.045, 1319.0, 1319.0, 0.09, 60.0, 0.55);
        }
        // voltar: dois tiques descendentes
        Sfx::Back => {
            tone(&mut b, 0.0, 740.0, 740.0, 0.06, 75.0, 0.5);
            tone(&mut b, 0.04, 494.0, 494.0, 0.09, 60.0, 0.5);
        }
        // trocar de aba (LB/RB): tique duplo agudo, bem curto
        Sfx::Tab => {
            tone(&mut b, 0.0, 1100.0, 1100.0, 0.05, 90.0, 0.5);
            tone(&mut b, 0.035, 1650.0, 1650.0, 0.05, 90.0, 0.4);
        }
        // abrir menu / configurações: três tiques ascendentes
        Sfx::Open => {
            tone(&mut b, 0.0, 784.0, 784.0, 0.06, 65.0, 0.45);
            tone(&mut b, 0.045, 1047.0, 1047.0, 0.07, 60.0, 0.45);
            tone(&mut b, 0.09, 1568.0, 1568.0, 0.1, 50.0, 0.4);
        }
        // favoritar: três tiques agudos em escada
        Sfx::Fav => {
            tone(&mut b, 0.0, 1568.0, 1568.0, 0.06, 70.0, 0.4);
            tone(&mut b, 0.04, 2093.0, 2093.0, 0.06, 70.0, 0.4);
            tone(&mut b, 0.08, 2637.0, 2637.0, 0.1, 50.0, 0.4);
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

#[cfg(windows)]
fn play_mem(w: &'static [u8]) {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    let ok = unsafe {
        PlaySoundW(
            w.as_ptr() as *const u16,
            std::ptr::null_mut(),
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        )
    };
    crate::paths::dbg(&format!("sound len={} ok={ok}", w.len()));
}

// ---------------- mixer dos efeitos ----------------
// O PlaySound trata um tique de 50 ms como "ocupado" por ~250 ms e, ao ser reiniciado várias vezes seguidas,
// acaba calando (só o primeiro som se ouvia ao navegar rápido). Os efeitos vão por um fluxo contínuo
// (waveOut) em que os tiques se sobrepõem.

/// Um efeito em execução: amostras e posição.
pub(crate) type Voice = (&'static [i16], usize);
const MAX_VOICES: usize = 8;
/// Amostras por bloco enviado ao driver (~5,8 ms).
const BLOCK: usize = 256;

/// Mistura o próximo bloco de todas as vozes em `out` (soma com limite) e descarta as que acabaram.
pub(crate) fn mix_block(voices: &mut Vec<Voice>, out: &mut [i16]) {
    let mut acc = vec![0i32; out.len()];
    for (data, pos) in voices.iter_mut() {
        let n = (data.len() - *pos).min(out.len());
        for (a, &x) in acc.iter_mut().zip(&data[*pos..*pos + n]) {
            *a += x as i32;
        }
        *pos += n;
    }
    voices.retain(|(d, p)| *p < d.len());
    for (o, a) in out.iter_mut().zip(acc) {
        *o = a.clamp(-32768, 32767) as i16;
    }
}

fn pcm_of(wav: &[u8]) -> Vec<i16> {
    wav[44..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| i16::from_le_bytes([c[0], c[1]]))
        .collect()
}

#[cfg(windows)]
struct WaveOut {
    hwo: windows_sys::Win32::Media::Audio::HWAVEOUT,
    hdr: Vec<windows_sys::Win32::Media::Audio::WAVEHDR>,
    _bufs: Vec<Box<[i16]>>,
    queued: Vec<bool>,
    next: usize,
    /// Sinalizado pelo driver a cada bloco concluído (acorda a thread na hora certa, sem dormir "no escuro").
    event: windows_sys::Win32::Foundation::HANDLE,
    last_feed: std::time::Instant,
    /// Vezes em que a fila do driver esvaziou com som ainda para tocar (= picotes).
    pub underruns: u32,
}

#[cfg(windows)]
impl WaveOut {
    fn open() -> Option<WaveOut> {
        use windows_sys::Win32::Media::Audio::*;
        let fmt = WAVEFORMATEX {
            wFormatTag: 1,
            nChannels: 1,
            nSamplesPerSec: RATE,
            nAvgBytesPerSec: RATE * 2,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut hwo: HWAVEOUT = std::ptr::null_mut();
        let event =
            unsafe { windows_sys::Win32::System::Threading::CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()) };
        let r = unsafe { waveOutOpen(&mut hwo, WAVE_MAPPER, &fmt, event as usize, 0, CALLBACK_EVENT) };
        crate::paths::dbg(&format!("waveOutOpen={r}"));
        if r != 0 {
            return None;
        }
        let mut bufs: Vec<Box<[i16]>> = (0..4).map(|_| vec![0i16; BLOCK].into_boxed_slice()).collect();
        let mut hdr = Vec::new();
        for b in bufs.iter_mut() {
            let mut h: WAVEHDR = unsafe { std::mem::zeroed() };
            h.lpData = b.as_mut_ptr() as *mut u8;
            h.dwBufferLength = (BLOCK * 2) as u32;
            hdr.push(h);
        }
        for h in hdr.iter_mut() {
            if unsafe { waveOutPrepareHeader(hwo, h, std::mem::size_of::<WAVEHDR>() as u32) } != 0 {
                return None;
            }
        }
        Some(WaveOut {
            hwo,
            hdr,
            _bufs: bufs,
            queued: vec![false; 4],
            next: 0,
            event,
            last_feed: std::time::Instant::now(),
            underruns: 0,
        })
    }

    /// Quantos blocos ainda estão tocando no driver.
    fn in_flight(&self) -> usize {
        (0..self.hdr.len())
            .filter(|&i| self.queued[i] && self.hdr[i].dwFlags & windows_sys::Win32::Media::Audio::WHDR_DONE == 0)
            .count()
    }

    /// Enche todos os blocos livres e, se ainda há som, espera o driver terminar um bloco (máx. 20 ms).
    fn pump(&mut self, voices: &mut Vec<Voice>) {
        while !voices.is_empty() && self.feed(voices) {}
        if !voices.is_empty() {
            unsafe { windows_sys::Win32::System::Threading::WaitForSingleObject(self.event, 20) };
        }
    }

    /// Mistura e envia o próximo bloco. false = os 4 blocos ainda estão tocando (tentar daqui a pouco).
    fn feed(&mut self, voices: &mut Vec<Voice>) -> bool {
        use windows_sys::Win32::Media::Audio::*;
        let i = self.next;
        let flags = self.hdr[i].dwFlags;
        if self.queued[i] && flags & WHDR_DONE == 0 {
            return false;
        }
        // fila vazia logo depois de ter alimentado: o som picotou
        if self.in_flight() == 0 && self.last_feed.elapsed() < Duration::from_millis(15) {
            self.underruns += 1;
        }
        self.last_feed = std::time::Instant::now();
        let data = self.hdr[i].lpData as *mut i16;
        let out = unsafe { std::slice::from_raw_parts_mut(data, BLOCK) };
        mix_block(voices, out);
        let r = unsafe { waveOutWrite(self.hwo, &mut self.hdr[i], std::mem::size_of::<WAVEHDR>() as u32) };
        self.queued[i] = r == 0;
        self.next = (i + 1) % self.hdr.len();
        true
    }
}

#[cfg(not(windows))]
fn play_mem(w: &'static [u8]) {
    crate::audio::play_once(w);
    crate::paths::dbg(&format!("sound len={}", w.len()));
}

/// Os efeitos num fluxo contínuo do ALSA, em que os tiques se sobrepõem.
#[cfg(not(windows))]
struct WaveOut(crate::audio::Out);

#[cfg(not(windows))]
impl WaveOut {
    fn open() -> Option<WaveOut> {
        crate::audio::Out::open(RATE, 1).map(WaveOut)
    }
    fn pump(&mut self, voices: &mut Vec<Voice>) {
        let mut out = [0i16; BLOCK];
        mix_block(voices, &mut out);
        self.0.write(&out);
    }
}

fn effect_index(s: Sfx) -> usize {
    match s {
        Sfx::Move => 0,
        Sfx::Select => 1,
        Sfx::Back => 2,
        Sfx::Tab => 3,
        Sfx::Open => 4,
        Sfx::Fav => 5,
    }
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
        let fx: Vec<&'static [i16]> = [Sfx::Move, Sfx::Select, Sfx::Back, Sfx::Tab, Sfx::Open, Sfx::Fav]
            .into_iter()
            .map(|s| &*Box::leak(pcm_of(&sfx_wav(s)).into_boxed_slice()))
            .collect();
        let mut out = WaveOut::open();
        let mut voices: Vec<Voice> = vec![];
        let add = |m: Msg, voices: &mut Vec<Voice>| match m {
            Msg::Startup => play_mem(startup),
            Msg::Fx(s) => {
                if voices.len() >= MAX_VOICES {
                    voices.remove(0);
                }
                voices.push((fx[effect_index(s)], 0));
            }
        };
        loop {
            if voices.is_empty() {
                match rx.recv() {
                    Ok(m) => add(m, &mut voices),
                    Err(_) => break,
                }
            }
            while let Ok(m) = rx.try_recv() {
                add(m, &mut voices);
            }
            match out.as_mut() {
                Some(w) => w.pump(&mut voices),
                None => voices.clear(),
            }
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

/// Efeito de cada ação do menu (vale para todas as telas, inclusive Configurações).
pub fn sfx_for(a: crate::input::Act, closes_screen: bool) -> Sfx {
    use crate::input::Act;
    if closes_screen && matches!(a, Act::Settings | Act::Menu | Act::Search) {
        return Sfx::Back; // o mesmo botão que abre a tela, usado para sair dela
    }
    match a {
        Act::Up | Act::Down | Act::Left | Act::Right | Act::PageUp | Act::PageDown | Act::Letter => Sfx::Move,
        Act::Accept => Sfx::Select,
        Act::Back => Sfx::Back,
        Act::TabPrev | Act::TabNext => Sfx::Tab,
        Act::Settings | Act::Menu | Act::Search => Sfx::Open,
        Act::Fav => Sfx::Fav,
    }
}

/// Toca um efeito (não bloqueia). Nos primeiros segundos fica quieto para não cortar a música de abertura.
pub fn play(s: Sfx) {
    if BORN.get().is_none_or(|b| b.elapsed() < Duration::from_millis(3200)) {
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
        for s in [
            super::Sfx::Move,
            super::Sfx::Select,
            super::Sfx::Back,
            super::Sfx::Tab,
            super::Sfx::Open,
            super::Sfx::Fav,
        ] {
            let w = super::sfx_wav(s);
            assert_eq!(&w[0..4], b"RIFF");
            assert!(w.len() > 1000 && w.len() < 40_000, "{s:?} {}", w.len());
        }
    }

    fn u32at(w: &[u8], o: usize) -> u32 {
        u32::from_le_bytes([w[o], w[o + 1], w[o + 2], w[o + 3]])
    }
    fn u16at(w: &[u8], o: usize) -> u16 {
        u16::from_le_bytes([w[o], w[o + 1]])
    }
    fn samples(w: &[u8]) -> Vec<i16> {
        w[44..].chunks(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect()
    }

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
        for s in [
            super::Sfx::Move,
            super::Sfx::Select,
            super::Sfx::Back,
            super::Sfx::Tab,
            super::Sfx::Open,
            super::Sfx::Fav,
        ] {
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
    fn no_effect_clicks_or_pops() {
        // um "estalo" é um degrau brusco entre amostras vizinhas (início sem subida, fim cortado, soma estourada)
        for s in [
            super::Sfx::Move,
            super::Sfx::Select,
            super::Sfx::Back,
            super::Sfx::Tab,
            super::Sfx::Open,
            super::Sfx::Fav,
        ] {
            let x = samples(&super::sfx_wav(s));
            let step = x.windows(2).map(|w| (w[1] as i32 - w[0] as i32).abs()).max().unwrap();
            assert!(step < 9000, "{s:?}: degrau de {step} (estalo)");
            assert!(x[0].abs() < 900, "{s:?}: começa em {} (estalo no início)", x[0]);
            assert!(
                x[x.len() - 1].abs() < 300,
                "{s:?}: termina em {} (estalo no fim)",
                x[x.len() - 1]
            );
        }
    }

    fn rms(x: &[i16]) -> f64 {
        (x.iter().map(|&v| (v as f64) * (v as f64)).sum::<f64>() / x.len() as f64).sqrt()
    }

    #[test]
    fn every_effect_is_in_the_family_of_the_navigation_tick() {
        // O tique de navegação é o som aprovado: os outros precisam ser curtos, secos e do mesmo volume,
        // sem notas longas nem varreduras de frequência (soavam "travados").
        let tick = samples(&super::sfx_wav(super::Sfx::Move));
        let tick_peak = tick.iter().map(|&v| (v as i32).abs()).max().unwrap() as f64;
        for s in [
            super::Sfx::Select,
            super::Sfx::Back,
            super::Sfx::Tab,
            super::Sfx::Open,
            super::Sfx::Fav,
        ] {
            let x = samples(&super::sfx_wav(s));
            let secs = x.len() as f32 / super::RATE as f32;
            assert!(secs < 0.26, "{s:?} dura {secs}s: longo demais");
            let peak = x.iter().map(|&v| (v as i32).abs()).max().unwrap() as f64;
            assert!(
                peak <= tick_peak * 1.1 && peak >= tick_peak * 0.45,
                "{s:?}: volume {peak} fora da faixa do tique ({tick_peak})"
            );
            // a energia cai depressa: nos últimos 40% do som quase não resta nada (nada de nota "sustentada")
            let tail = &x[x.len() * 6 / 10..];
            assert!(
                rms(tail) < rms(&x) * 0.35,
                "{s:?}: o som se sustenta (rms final {} de {})",
                rms(tail),
                rms(&x)
            );
        }
    }

    #[test]
    fn the_navigation_tick_is_unchanged() {
        // o usuário aprovou este som: qualquer mudança nele deve ser proposital (atualize os números aqui)
        let w = super::sfx_wav(super::Sfx::Move);
        assert_eq!(w.len(), 4454, "tamanho do tique mudou");
        let x = samples(&w);
        let peak = x.iter().map(|&v| (v as i32).abs()).max().unwrap();
        assert!((17500..=18300).contains(&peak), "volume do tique mudou: {peak}");
    }

    #[test]
    fn each_menu_action_has_its_own_sound_in_every_screen() {
        use crate::input::Act;
        let name = |s: super::Sfx| format!("{s:?}");
        // navegação (inclui ◄► e cima/baixo da tela de Configurações) = tique aprovado
        for a in [
            Act::Up,
            Act::Down,
            Act::Left,
            Act::Right,
            Act::PageUp,
            Act::PageDown,
            Act::Letter,
        ] {
            assert_eq!(name(super::sfx_for(a, false)), "Move", "{a:?}");
        }
        assert_eq!(name(super::sfx_for(Act::Accept, false)), "Select");
        assert_eq!(name(super::sfx_for(Act::Back, false)), "Back");
        assert_eq!(name(super::sfx_for(Act::TabPrev, false)), "Tab");
        assert_eq!(name(super::sfx_for(Act::TabNext, false)), "Tab");
        for a in [Act::Settings, Act::Menu, Act::Search] {
            assert_eq!(name(super::sfx_for(a, false)), "Open", "{a:?}");
        }
        assert_eq!(name(super::sfx_for(Act::Fav, false)), "Fav");
    }

    #[test]
    fn effects_are_different_from_each_other() {
        let all: Vec<Vec<u8>> = [
            super::Sfx::Move,
            super::Sfx::Select,
            super::Sfx::Back,
            super::Sfx::Tab,
            super::Sfx::Open,
            super::Sfx::Fav,
        ]
        .into_iter()
        .map(super::sfx_wav)
        .collect();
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
        let (l, r): (Vec<i16>, Vec<i16>) = (
            s.iter().step_by(2).copied().collect(),
            s.iter().skip(1).step_by(2).copied().collect(),
        );
        assert!(l.iter().any(|&x| x.abs() > 3000) && r.iter().any(|&x| x.abs() > 3000));
        assert!(s[s.len() - 20..].iter().all(|&x| x.abs() < 300), "corte seco no fim");
    }

    #[test]
    fn effects_are_silent_until_the_jingle_has_started_and_never_panic() {
        // sem init()/start_startup() (como num teste ou com AURORA_MUTE) tocar não pode quebrar nada
        for s in [
            super::Sfx::Move,
            super::Sfx::Select,
            super::Sfx::Back,
            super::Sfx::Tab,
            super::Sfx::Open,
            super::Sfx::Fav,
        ] {
            super::play(s);
        }
        super::start_startup();
        super::play(super::Sfx::Move);
    }

    #[test]
    fn mixer_sums_overlapping_ticks_and_drops_finished_ones() {
        static A: [i16; 4] = [100, 100, 100, 100];
        static B: [i16; 2] = [50, -50];
        let mut v: Vec<super::Voice> = vec![(&A, 0), (&B, 0)];
        let mut out = [0i16; 3];
        super::mix_block(&mut v, &mut out);
        assert_eq!(out, [150, 50, 100]);
        assert_eq!(v.len(), 1, "o efeito curto terminou e saiu");
        super::mix_block(&mut v, &mut out);
        assert_eq!(out, [100, 0, 0], "completa com silêncio");
        assert!(v.is_empty());
        super::mix_block(&mut v, &mut out);
        assert_eq!(out, [0, 0, 0]);
    }

    #[test]
    fn mixer_never_wraps_around_when_many_ticks_overlap() {
        static LOUD: [i16; 2] = [30000, -30000];
        let mut v: Vec<super::Voice> = (0..5).map(|_| (&LOUD[..], 0)).collect();
        let mut out = [0i16; 2];
        super::mix_block(&mut v, &mut out);
        assert_eq!(out, [32767, -32768]);
    }

    #[test]
    fn every_effect_decodes_to_samples() {
        for s in [
            super::Sfx::Move,
            super::Sfx::Select,
            super::Sfx::Back,
            super::Sfx::Tab,
            super::Sfx::Open,
            super::Sfx::Fav,
        ] {
            let pcm = super::pcm_of(&super::sfx_wav(s));
            assert!(pcm.len() > 2000 && pcm.iter().any(|&x| x.abs() > 8000), "{s:?}");
            assert!(super::effect_index(s) < 6);
        }
    }

    #[cfg(windows)]
    /// Medição no aparelho de som real: 40 tiques a cada 45 ms (segurar a direção) e 10 trocas de aba.
    /// Conta quantas vezes a fila do driver esvaziou com som para tocar (picote).
    #[test]
    #[ignore]
    fn rapid_ticks_probe() {
        let tick: &'static [i16] = Box::leak(super::pcm_of(&super::sfx_wav(super::Sfx::Move)).into_boxed_slice());
        let tab: &'static [i16] = Box::leak(super::pcm_of(&super::sfx_wav(super::Sfx::Tab)).into_boxed_slice());
        let mut result = vec![];
        for old_style in [true, false] {
            let Some(mut w) = super::WaveOut::open() else {
                println!("sem dispositivo de áudio");
                return;
            };
            let mut voices: Vec<super::Voice> = vec![];
            let t0 = std::time::Instant::now();
            let (mut ticks, mut tabs) = (0, 0);
            while t0.elapsed() < std::time::Duration::from_millis(3200) {
                let ms = t0.elapsed().as_millis() as u64;
                if ticks < 40 && ms >= ticks * 45 {
                    voices.push((tick, 0));
                    ticks += 1;
                }
                if tabs < 10 && ms >= 1900 + tabs * 120 {
                    voices.push((tab, 0));
                    tabs += 1;
                }
                if voices.is_empty() {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                } else if old_style {
                    w.feed(&mut voices); // laço antigo: dorme 2 ms (na prática ~15 ms) entre tentativas
                    std::thread::sleep(std::time::Duration::from_millis(2));
                } else {
                    w.pump(&mut voices);
                }
            }
            println!(
                "{}: picotes {}, vozes restantes {}",
                if old_style {
                    "laço antigo (sleep)"
                } else {
                    "laço novo (evento do driver)"
                },
                w.underruns,
                voices.len()
            );
            result.push((w.underruns, voices.len()));
            std::thread::sleep(std::time::Duration::from_millis(300));
        }
        assert!(result[1].1 == 0, "sons presos");
        assert!(result[1].0 <= 2, "o som picotou {} vezes", result[1].0);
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
