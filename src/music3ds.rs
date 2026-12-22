//! Música do 3DS: o "banner" do jogo (ExeFS) guarda um som curto (CWAV) que o Home Menu toca ao destacar o jogo.
//! Lê `.3ds`/`.cci`/`.cxi` **sem criptografia** (jogo já descriptografado); jogo criptografado fica sem música,
//! pois abri-lo exigiria chaves do console, que o Aurora não usa.
use crate::gamemusic::Pcm;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const MEDIA_UNIT: u64 = 0x200;
const MAX_BANNER: u64 = 8 << 20;

fn u16_le(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(o..o + 2)?.try_into().ok()?))
}

fn u32_le(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(o..o + 4)?.try_into().ok()?))
}

/// Lê o CWAV do banner de um `.3ds`/`.cci`/`.cxi` descriptografado.
pub fn banner_cwav(path: &Path) -> Result<Vec<u8>, &'static str> {
    let mut f = std::fs::File::open(path).map_err(|_| "não abriu o arquivo")?;
    let mut head = [0u8; 0x200];
    f.read_exact(&mut head).map_err(|_| "arquivo curto demais")?;
    // .3ds/.cci: contêiner NCSD, o jogo é a partição 0; .cxi: o NCCH direto
    let ncch = match &head[0x100..0x104] {
        b"NCSD" => u32_le(&head, 0x120).ok_or("cabeçalho inválido")? as u64 * MEDIA_UNIT,
        b"NCCH" => 0,
        _ => return Err("não é um jogo de 3DS"),
    };
    f.seek(SeekFrom::Start(ncch)).map_err(|_| "posição inválida")?;
    f.read_exact(&mut head).map_err(|_| "partição curta demais")?;
    if &head[0x100..0x104] != b"NCCH" {
        return Err("partição sem NCCH");
    }
    if head[0x188 + 7] & 0x04 == 0 {
        return Err("criptografado");
    }
    let exefs = u32_le(&head, 0x1A0).ok_or("cabeçalho inválido")? as u64 * MEDIA_UNIT;
    if exefs == 0 {
        return Err("sem ExeFS");
    }
    let mut hdr = [0u8; 0x200];
    f.seek(SeekFrom::Start(ncch + exefs)).map_err(|_| "posição inválida")?;
    f.read_exact(&mut hdr).map_err(|_| "ExeFS curto demais")?;
    let (off, size) = (0..10)
        .find_map(|i| {
            let e = &hdr[i * 16..i * 16 + 16];
            if e[..8] != *b"banner\0\0" {
                return None;
            }
            Some((u32_le(e, 8)? as u64, u32_le(e, 12)? as u64))
        })
        .ok_or("sem banner")?;
    if size < 0x88 || size > MAX_BANNER {
        return Err("banner com tamanho estranho");
    }
    let mut banner = vec![0u8; size as usize];
    f.seek(SeekFrom::Start(ncch + exefs + 0x200 + off))
        .map_err(|_| "posição inválida")?;
    f.read_exact(&mut banner).map_err(|_| "banner incompleto")?;
    if &banner[..4] != b"CBMD" {
        return Err("banner desconhecido");
    }
    let cwav = u32_le(&banner, 0x84).ok_or("banner curto")? as usize;
    if cwav == 0 || cwav >= banner.len() {
        return Err("banner sem som");
    }
    Ok(banner[cwav..].to_vec())
}

/// Decodifica um CWAV (PCM 8/16 bits ou DSP-ADPCM) para PCM de 16 bits.
pub fn decode_cwav(w: &[u8]) -> Option<Pcm> {
    if w.get(..4)? != b"CWAV" {
        return None;
    }
    // tabela de blocos do cabeçalho: (tipo, posição) de INFO (0x7000) e DATA (0x7001)
    let nblocks = u16_le(w, 0x10)? as usize;
    let (mut info, mut data) = (None, None);
    for i in 0..nblocks.min(8) {
        let o = 0x14 + i * 12;
        match u16_le(w, o)? {
            0x7000 => info = Some(u32_le(w, o + 4)? as usize),
            0x7001 => data = Some(u32_le(w, o + 4)? as usize),
            _ => {}
        }
    }
    let (info, data) = (info?, data?);
    if w.get(info..info + 4)? != b"INFO" || w.get(data..data + 4)? != b"DATA" {
        return None;
    }
    let enc = *w.get(info + 8)?;
    let rate = u32_le(w, info + 0x0C)?;
    let frames = u32_le(w, info + 0x14)? as usize; // fim do trecho = número de amostras
    let channels = u32_le(w, info + 0x1C)? as usize;
    if channels == 0 || channels > 2 || frames == 0 || frames > 48_000 * 60 || rate == 0 || rate > 96_000 {
        return None;
    }
    let table = info + 0x20;
    let mut chans: Vec<Vec<i16>> = vec![];
    for c in 0..channels {
        let ci = table + u32_le(w, table + c * 8 + 4)? as usize;
        let start = data + 8 + u32_le(w, ci + 4)? as usize;
        let pcm = match enc {
            0 => w
                .get(start..start + frames)?
                .iter()
                .map(|&b| (b as i8 as i16) << 8)
                .collect(),
            1 => w
                .get(start..start + frames * 2)?
                .chunks_exact(2)
                .map(|p| i16::from_le_bytes([p[0], p[1]]))
                .collect(),
            2 => {
                // parâmetros do DSP-ADPCM: 16 coeficientes, ganho, ps, 2 amostras de história
                let ai = ci + u32_le(w, ci + 12)? as usize;
                let mut coef = [0i16; 16];
                for (k, c) in coef.iter_mut().enumerate() {
                    *c = u16_le(w, ai + k * 2)? as i16;
                }
                let bytes = frames.div_ceil(14) * 8;
                dsp_adpcm(w.get(start..start + bytes)?, &coef, frames)
            }
            _ => return None,
        };
        chans.push(pcm);
    }
    let mut samples = Vec::with_capacity(frames * channels);
    for i in 0..frames {
        for c in &chans {
            samples.push(c[i]);
        }
    }
    Some(Pcm {
        rate,
        channels: channels as u16,
        samples,
    })
}

/// DSP-ADPCM (o mesmo do GameCube/Wii): quadros de 8 bytes = 14 amostras.
pub fn dsp_adpcm(data: &[u8], coef: &[i16; 16], frames: usize) -> Vec<i16> {
    let (mut h1, mut h2) = (0i32, 0i32);
    let mut out = Vec::with_capacity(frames);
    'outer: for frame in data.chunks_exact(8) {
        let scale = 1i32 << (frame[0] & 0x0F);
        let idx = ((frame[0] >> 4) & 7) as usize;
        let (c1, c2) = (coef[idx * 2] as i32, coef[idx * 2 + 1] as i32);
        for n in 0..14 {
            if out.len() >= frames {
                break 'outer;
            }
            let b = frame[1 + n / 2];
            let nib = if n % 2 == 0 { b >> 4 } else { b & 0x0F } as i32;
            let nib = if nib >= 8 { nib - 16 } else { nib };
            let s = ((nib * scale) << 11) + 1024 + c1 * h1 + c2 * h2;
            let s = (s >> 11).clamp(-32768, 32767);
            h2 = h1;
            h1 = s;
            out.push(s as i16);
        }
    }
    out
}

/// A música do jogo: o som do banner, seguido de um respiro de silêncio (é curto e toca em loop).
pub fn game_pcm(path: &Path) -> Result<Pcm, &'static str> {
    let cwav = banner_cwav(path)?;
    let mut pcm = decode_cwav(&cwav).ok_or("não consegui decodificar o som do banner")?;
    let gap = pcm.rate as usize * pcm.channels as usize * 3 / 2;
    pcm.samples.extend(std::iter::repeat_n(0, gap));
    Ok(pcm)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// CWAV mínimo: 2 canais, `enc` e as amostras de cada canal.
    pub(crate) fn make_cwav(enc: u8, rate: u32, frames: u32, ch: [&[u8]; 2], dsp: Option<[i16; 16]>) -> Vec<u8> {
        let mut info = vec![0u8; 0x60];
        info[..4].copy_from_slice(b"INFO");
        info[4..8].copy_from_slice(&0x60u32.to_le_bytes());
        info[8] = enc;
        info[0x0C..0x10].copy_from_slice(&rate.to_le_bytes());
        info[0x14..0x18].copy_from_slice(&frames.to_le_bytes());
        info[0x1C..0x20].copy_from_slice(&2u32.to_le_bytes());
        // tabela de canais em 0x20: dois (tipo, posição); informação de cada canal em 0x34 e 0x48 (posição relativa a 0x20)
        for (i, off) in [0x14u32, 0x28].iter().enumerate() {
            info[0x20 + i * 8..0x22 + i * 8].copy_from_slice(&0x7100u16.to_le_bytes());
            info[0x24 + i * 8..0x28 + i * 8].copy_from_slice(&off.to_le_bytes());
        }
        let pad = |n: usize| (n + 0x1F) & !0x1F;
        let off1 = pad(ch[0].len());
        for (i, off) in [0usize, off1].iter().enumerate() {
            let ci = 0x34 + i * 0x14;
            info[ci..ci + 2].copy_from_slice(&0x1F00u16.to_le_bytes());
            info[ci + 4..ci + 8].copy_from_slice(&((0x18 + off) as u32).to_le_bytes());
            if dsp.is_some() {
                info[ci + 8..ci + 10].copy_from_slice(&0x0300u16.to_le_bytes());
                info[ci + 12..ci + 16].copy_from_slice(&(0x80u32).to_le_bytes());
            }
        }
        let mut body = vec![0u8; 0x18];
        body.extend_from_slice(ch[0]);
        body.resize(0x18 + off1, 0);
        body.extend_from_slice(ch[1]);
        let mut data = b"DATA".to_vec();
        data.extend_from_slice(&((body.len() + 8) as u32).to_le_bytes());
        data.extend(body);
        // os parâmetros do DSP ficam num bloco extra depois do DATA; as posições são relativas à informação do canal
        let mut w = b"CWAV".to_vec();
        w.extend_from_slice(&[0xFF, 0xFE, 0x40, 0x00, 0, 0, 0, 1]);
        w.extend_from_slice(&[0; 4]);
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&[0, 0]);
        let info_pos = 0x40u32;
        let data_pos = info_pos + info.len() as u32;
        for (t, p, s) in [
            (0x7000u16, info_pos, info.len() as u32),
            (0x7001, data_pos, data.len() as u32),
        ] {
            w.extend_from_slice(&t.to_le_bytes());
            w.extend_from_slice(&[0, 0]);
            w.extend_from_slice(&p.to_le_bytes());
            w.extend_from_slice(&s.to_le_bytes());
        }
        w.resize(0x40, 0);
        if let Some(coef) = dsp {
            // parâmetros no fim do INFO: os de cada canal ficam a 0x80 da informação do canal (0x34 / 0x48)
            for (i, ci) in [0x34usize, 0x48].iter().enumerate() {
                let at = ci + 0x80 - 0; // relativo ao INFO
                let _ = (i, at);
            }
            let mut info2 = info.clone();
            info2.resize(0x60 + 0x100, 0);
            for (c, ci) in [0x34usize, 0x48].iter().enumerate() {
                let rel = 0x60 + c * 0x30; // dentro do INFO
                info2[ci + 12..ci + 16].copy_from_slice(&((rel - ci) as u32).to_le_bytes());
                for (k, v) in coef.iter().enumerate() {
                    info2[rel + k * 2..rel + k * 2 + 2].copy_from_slice(&v.to_le_bytes());
                }
            }
            let info2 = info2[..0x60 + 0x60].to_vec();
            let data_pos2 = info_pos + info2.len() as u32;
            let mut w2 = w[..0x14].to_vec();
            for (t, p, s) in [
                (0x7000u16, info_pos, info2.len() as u32),
                (0x7001, data_pos2, data.len() as u32),
            ] {
                w2.extend_from_slice(&t.to_le_bytes());
                w2.extend_from_slice(&[0, 0]);
                w2.extend_from_slice(&p.to_le_bytes());
                w2.extend_from_slice(&s.to_le_bytes());
            }
            w2.resize(0x40, 0);
            w2.extend(info2);
            w2.extend(data);
            return w2;
        }
        w.extend(info);
        w.extend(data);
        w
    }

    #[test]
    fn pcm16_stereo_cwav_decodes_each_channel() {
        let l: Vec<u8> = [100i16, -200, 300].iter().flat_map(|s| s.to_le_bytes()).collect();
        let r: Vec<u8> = [-1i16, 2, -3].iter().flat_map(|s| s.to_le_bytes()).collect();
        let w = make_cwav(1, 48_000, 3, [&l, &r], None);
        let p = decode_cwav(&w).expect("decodificou");
        assert_eq!((p.rate, p.channels), (48_000, 2));
        assert_eq!(p.samples, [100, -1, -200, 2, 300, -3], "intercalado esquerda/direita");
    }

    #[test]
    fn pcm8_cwav_is_scaled_to_16_bits() {
        let w = make_cwav(0, 32_000, 2, [&[0x10, 0xF0], &[0x7F, 0x80]], None);
        let p = decode_cwav(&w).unwrap();
        assert_eq!(p.samples, [0x1000, 0x7F00, -0x1000, -0x8000]);
    }

    #[test]
    fn dsp_adpcm_follows_the_gamecube_formula() {
        // coeficientes zerados: amostra = nibble * escala. Quadro: escala 2^1, nibbles 1,2,-1,-2,0...
        let frame = [0x01u8, 0x12, 0xFE, 0, 0, 0, 0, 0];
        let out = dsp_adpcm(&frame, &[0; 16], 14);
        assert_eq!(&out[..4], &[2, 4, -2, -4]);
        assert_eq!(out.len(), 14);
        // com o coeficiente 1.0 (0x0800) no primeiro par, a história soma: s = nib*scale + h1
        let mut c = [0i16; 16];
        c[0] = 0x0800;
        let frame = [0x00u8, 0x11, 0x10, 0, 0, 0, 0, 0];
        let out = dsp_adpcm(&frame, &c, 4);
        assert_eq!(&out, &[1, 2, 3, 3], "1, 1+1, 1+2, 0+3");
        // para antes do fim do quadro quando o trecho acaba
        assert_eq!(dsp_adpcm(&[0u8; 16], &[0; 16], 20).len(), 20);
    }

    #[test]
    fn dsp_cwav_decodes_through_the_channel_parameters() {
        let mut coef = [0i16; 16];
        coef[0] = 0;
        let frame = [0x01u8, 0x12, 0xFE, 0, 0, 0, 0, 0];
        let w = make_cwav(2, 32_000, 14, [&frame, &frame], Some(coef));
        let p = decode_cwav(&w).expect("DSP-ADPCM");
        assert_eq!(&p.samples[..8], &[2, 2, 4, 4, -2, -2, -4, -4]);
    }

    #[test]
    fn broken_cwav_is_rejected_without_panicking() {
        assert!(decode_cwav(b"nada").is_none());
        assert!(decode_cwav(&[b'C', b'W', b'A', b'V']).is_none());
        let mut w = make_cwav(1, 48_000, 3, [&[0; 6], &[0; 6]], None);
        w.truncate(w.len() - 8);
        assert!(decode_cwav(&w).is_none(), "amostras cortadas");
        let w = make_cwav(9, 48_000, 3, [&[0; 6], &[0; 6]], None);
        assert!(decode_cwav(&w).is_none(), "codificação desconhecida");
    }

    /// Um `.3ds` mínimo: NCSD -> NCCH (sem criptografia) -> ExeFS com `banner` -> CBMD -> CWAV.
    pub(crate) fn make_3ds(cwav: &[u8], crypto: bool) -> Vec<u8> {
        let mut banner = vec![0u8; 0x88];
        banner[..4].copy_from_slice(b"CBMD");
        banner[0x84..0x88].copy_from_slice(&0x88u32.to_le_bytes());
        banner.extend_from_slice(cwav);
        let mut exefs = vec![0u8; 0x200];
        exefs[..8].copy_from_slice(b".code\0\0\0");
        exefs[8..12].copy_from_slice(&0u32.to_le_bytes());
        exefs[12..16].copy_from_slice(&0x10u32.to_le_bytes());
        exefs[16..24].copy_from_slice(b"banner\0\0");
        exefs[24..28].copy_from_slice(&0x200u32.to_le_bytes());
        exefs[28..32].copy_from_slice(&(banner.len() as u32).to_le_bytes());
        exefs.resize(0x200 + 0x200, 0xAA);
        exefs.extend_from_slice(&banner);
        let mut ncch = vec![0u8; 0x200];
        ncch[0x100..0x104].copy_from_slice(b"NCCH");
        ncch[0x188 + 7] = if crypto { 0 } else { 0x04 };
        ncch[0x1A0..0x1A4].copy_from_slice(&1u32.to_le_bytes()); // ExeFS em 0x200
        ncch[0x1A4..0x1A8].copy_from_slice(&((exefs.len() as u32).div_ceil(0x200)).to_le_bytes());
        ncch.extend(exefs);
        let mut f = vec![0u8; 0x4000];
        f[0x100..0x104].copy_from_slice(b"NCSD");
        f[0x120..0x124].copy_from_slice(&(0x4000u32 / 0x200).to_le_bytes());
        f[0x124..0x128].copy_from_slice(&((ncch.len() as u32).div_ceil(0x200)).to_le_bytes());
        f.extend(ncch);
        f
    }

    fn tmp(name: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!("aurora-3ds-{}-{name}", std::process::id()))
    }

    #[test]
    fn a_decrypted_3ds_file_yields_its_banner_sound() {
        let l: Vec<u8> = [1000i16, -1000, 500, -500]
            .iter()
            .flat_map(|s| s.to_le_bytes())
            .collect();
        let w = make_cwav(1, 48_000, 4, [&l, &l], None);
        let p = tmp("ok.3ds");
        std::fs::write(&p, make_3ds(&w, false)).unwrap();
        let pcm = game_pcm(&p).expect("tem som");
        assert_eq!((pcm.rate, pcm.channels), (48_000, 2));
        assert_eq!(&pcm.samples[..4], &[1000, 1000, -1000, -1000]);
        assert!(pcm.samples.len() > 8, "respiro de silêncio depois do som");
        assert!(pcm.samples[8..].iter().all(|&s| s == 0));
        let _ = std::fs::remove_file(p);
    }

    #[test]
    fn an_encrypted_3ds_file_is_left_silent() {
        let w = make_cwav(1, 48_000, 1, [&[0, 0], &[0, 0]], None);
        let p = tmp("enc.3ds");
        std::fs::write(&p, make_3ds(&w, true)).unwrap();
        assert_eq!(banner_cwav(&p).err(), Some("criptografado"));
        let _ = std::fs::remove_file(p);
    }

    #[test]
    fn files_that_are_not_3ds_games_do_not_panic() {
        let p = tmp("lixo.3ds");
        std::fs::write(&p, vec![7u8; 100]).unwrap();
        assert!(game_pcm(&p).is_err());
        std::fs::write(&p, vec![0u8; 0x400]).unwrap();
        assert!(game_pcm(&p).is_err());
        assert!(game_pcm(&tmp("nao-existe.3ds")).is_err());
        let _ = std::fs::remove_file(p);
    }

    /// Arquivo real (descriptografado) de 3DS: `AURORA_REAL_3DS=caminho cargo test ... -- --ignored`.
    #[test]
    #[ignore]
    fn real_3ds_banner_sound() {
        let Some(p) = std::env::var_os("AURORA_REAL_3DS") else {
            return;
        };
        let pcm = game_pcm(Path::new(&p)).expect("o banner tem som");
        let n = pcm.samples.len();
        let rms = (pcm.samples.iter().map(|&s| (s as f64).powi(2)).sum::<f64>() / n as f64).sqrt();
        let peak = pcm.samples.iter().map(|&s| (s as i32).abs()).max().unwrap();
        println!(
            "3DS: {:.2} s, {} Hz, {} canais, RMS {rms:.0}, pico {peak}",
            n as f32 / (pcm.rate as f32 * pcm.channels as f32),
            pcm.rate,
            pcm.channels
        );
        assert!(rms > 200.0 && peak < 32767, "som audível e sem estourar");
    }
}
