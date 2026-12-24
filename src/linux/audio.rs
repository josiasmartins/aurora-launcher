//! Som no Linux pelo ALSA (o PipeWire e o PulseAudio atendem por ele). `AURORA_AUDIO_DEVICE` troca a saída
//! (os testes gravam num arquivo).
use alsa::pcm::{Access, Format, HwParams, PCM};
use alsa::{Direction, ValueOr};
use std::sync::atomic::{AtomicU64, Ordering};

pub struct Out {
    pcm: PCM,
    channels: usize,
}

impl Out {
    pub fn open(rate: u32, channels: u16) -> Option<Out> {
        let device = std::env::var("AURORA_AUDIO_DEVICE").unwrap_or_else(|_| "default".into());
        let pcm = PCM::new(&device, Direction::Playback, false).ok()?;
        {
            let hw = HwParams::any(&pcm).ok()?;
            hw.set_channels(channels.into()).ok()?;
            hw.set_rate(rate, ValueOr::Nearest).ok()?;
            hw.set_format(Format::s16()).ok()?;
            hw.set_access(Access::RWInterleaved).ok()?;
            let _ = hw.set_buffer_time_near(60_000, ValueOr::Nearest);
            pcm.hw_params(&hw).ok()?;
        }
        {
            // começa a tocar já no primeiro bloco: um tique curto não pode ficar esperando o buffer encher
            let sw = pcm.sw_params_current().ok()?;
            sw.set_start_threshold(1).ok()?;
            pcm.sw_params(&sw).ok()?;
        }
        Some(Out {
            pcm,
            channels: channels.max(1).into(),
        })
    }

    /// Envia as amostras (espera se o driver estiver cheio). Depois de um silêncio o fluxo é retomado sozinho.
    pub fn write(&self, mut samples: &[i16]) {
        let Ok(io) = self.pcm.io_i16() else { return };
        let mut failures = 0;
        while samples.len() >= self.channels && failures < 3 {
            match io.writei(samples) {
                Ok(frames) => samples = &samples[frames * self.channels..],
                Err(e) => {
                    failures += 1;
                    if self.pcm.try_recover(e, true).is_err() {
                        return;
                    }
                }
            }
        }
    }

    pub fn finish(&self) {
        let _ = self.pcm.drain();
    }
}

/// (canais, taxa, amostras) de um WAV PCM de 16 bits com o cabeçalho de 44 bytes que o Aurora monta.
fn parse(wav: &[u8]) -> Option<(u16, u32, Vec<i16>)> {
    let head = wav.get(..44)?;
    let channels = u16::from_le_bytes([head[22], head[23]]);
    let rate = u32::from_le_bytes([head[24], head[25], head[26], head[27]]);
    let samples = wav[44..]
        .chunks_exact(2)
        .map(|c| i16::from_le_bytes([c[0], c[1]]))
        .collect();
    (channels > 0 && rate > 0).then_some((channels, rate, samples))
}

/// Cada pedido de música (ou de parar) invalida o anterior.
static MUSIC: AtomicU64 = AtomicU64::new(0);

/// Toca uma vez, sem bloquear.
pub fn play_once(wav: &[u8]) {
    let Some((channels, rate, samples)) = parse(wav) else {
        return;
    };
    std::thread::spawn(move || {
        if let Some(out) = Out::open(rate, channels) {
            out.write(&samples);
            out.finish();
        }
    });
}

/// Toca em repetição até `stop_music` ou outra música.
pub fn loop_music(wav: &[u8]) -> bool {
    let my = MUSIC.fetch_add(1, Ordering::SeqCst) + 1;
    let Some((channels, rate, samples)) = parse(wav) else {
        return false;
    };
    let Some(out) = Out::open(rate, channels) else {
        return false;
    };
    std::thread::spawn(move || {
        // blocos curtos (~50 ms): parar é quase imediato
        let block = (rate as usize / 20) * channels as usize;
        'music: while !samples.is_empty() {
            for chunk in samples.chunks(block) {
                if MUSIC.load(Ordering::SeqCst) != my {
                    break 'music;
                }
                out.write(chunk);
            }
        }
    });
    true
}

pub fn stop_music() {
    MUSIC.fetch_add(1, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(channels: u16, samples: &[i16]) -> Vec<u8> {
        let mut w = vec![0u8; 44];
        w[22..24].copy_from_slice(&channels.to_le_bytes());
        w[24..28].copy_from_slice(&44_100u32.to_le_bytes());
        w.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
        w
    }

    fn heard(path: &std::path::Path) -> usize {
        let bytes = std::fs::read(path).unwrap_or_default();
        bytes.chunks_exact(2).filter(|c| *c != [0, 0]).count()
    }

    #[test]
    fn a_sound_reaches_the_output_and_stopped_music_goes_quiet() {
        let dir = std::env::temp_dir().join(format!("aurora-audio-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("out.raw");
        std::env::set_var("AURORA_AUDIO_DEVICE", format!("file:{},raw", file.display()));
        let tone: Vec<i16> = (0..4410)
            .map(|i| if (i / 50) % 2 == 0 { 9000 } else { -9000 })
            .collect();
        let wait = || std::thread::sleep(std::time::Duration::from_millis(300));

        play_once(&wav(1, &tone));
        wait();
        assert!(
            heard(&file) >= tone.len(),
            "o efeito não saiu inteiro: {}",
            heard(&file)
        );

        assert!(loop_music(&wav(2, &tone)));
        wait();
        assert!(heard(&file) > tone.len(), "a música não tocou em repetição");
        stop_music();
        wait();
        let size = std::fs::metadata(&file).unwrap().len();
        wait();
        assert_eq!(
            std::fs::metadata(&file).unwrap().len(),
            size,
            "continuou tocando depois de parar"
        );
        assert!(!loop_music(b"isto nao e um wav"));
        std::env::remove_var("AURORA_AUDIO_DEVICE");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
