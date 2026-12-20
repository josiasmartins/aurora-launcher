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

/// Toca o som de abertura sem bloquear nada (thread própria; toca de forma assíncrona).
pub fn play_startup() {
    if std::env::var_os("AURORA_MUTE").is_some() {
        return;
    }
    std::thread::spawn(|| {
        use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
        let wav: &'static [u8] = Box::leak(startup_wav().into_boxed_slice());
        unsafe {
            PlaySoundW(wav.as_ptr() as *const u16, std::ptr::null_mut(), SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
        }
    });
}

#[cfg(test)]
mod tests {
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
