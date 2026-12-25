//! WAV and AIFF in (mono, or mixed to mono for analysis), WAV out.

pub struct Sound {
    pub rate: u32,
    pub channels: usize,
    pub pcm: Vec<f32>,
}

fn int(b: &[u8], bits: usize, big: bool) -> f32 {
    let n = bits.div_ceil(8);
    let mut v: i32 = 0;
    for i in 0..n {
        let x = if big { b[i] } else { b[n - 1 - i] } as i32;
        v = (v << 8) | x;
    }
    let sh = 32 - 8 * n as u32;
    ((v << sh) >> sh) as f32 / (1u32 << (8 * n - 1)) as f32
}

fn mix(b: &[u8], ch: usize, size: usize, get: impl Fn(&[u8]) -> f32) -> Vec<f32> {
    b.chunks_exact(ch * size)
        .map(|f| f.chunks_exact(size).map(&get).sum::<f32>() / ch as f32)
        .collect()
}

pub fn read(b: &[u8]) -> Result<Sound, String> {
    let le16 = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
    let le32 = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let be16 = |o: usize| u16::from_be_bytes([b[o], b[o + 1]]);
    let be32 = |o: usize| u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let bad = |m: &str| Err(m.to_string());
    if b.len() < 44 {
        return bad("not a sound file");
    }
    let mut o = 12;
    if &b[..4] == b"RIFF" && &b[8..12] == b"WAVE" {
        let mut fmt = None;
        while o + 8 <= b.len() {
            let len = le32(o + 4) as usize;
            let (d, end) = (o + 8, (o + 8 + len).min(b.len()));
            match &b[o..o + 4] {
                b"fmt " if len >= 16 => {
                    let mut tag = le16(d);
                    if tag == 0xfffe && len >= 26 {
                        tag = le16(d + 24);
                    }
                    fmt = Some((tag, le16(d + 2) as usize, le32(d + 4), le16(d + 14) as usize));
                }
                b"data" => {
                    let Some((tag, ch, rate, bits)) = fmt else { return bad("WAV without a format") };
                    let s = &b[d..end];
                    let pcm = match (tag, bits) {
                        (1, 16 | 24 | 32) => mix(s, ch, bits / 8, |f| int(f, bits, false)),
                        (3, 32) => mix(s, ch, 4, |f| f32::from_le_bytes([f[0], f[1], f[2], f[3]])),
                        (3, 64) => mix(s, ch, 8, |f| f64::from_le_bytes(f.try_into().unwrap()) as f32),
                        _ => return Err(format!("WAV format {tag}/{bits} bits is not read")),
                    };
                    return Ok(Sound { rate, channels: ch, pcm });
                }
                _ => {}
            }
            o += 8 + len + (len & 1);
        }
        return bad("WAV without sound");
    }
    if &b[..4] == b"FORM" && (&b[8..12] == b"AIFF" || &b[8..12] == b"AIFC") {
        let mut fmt = None;
        while o + 8 <= b.len() {
            let len = be32(o + 4) as usize;
            let (d, end) = (o + 8, (o + 8 + len).min(b.len()));
            match &b[o..o + 4] {
                b"COMM" => {
                    let e = (be16(d + 8) & 0x7fff) as i32 - 16383 - 31;
                    let rate = (be32(d + 10) as f64 * 2f64.powi(e)).round() as u32;
                    if len >= 22 && !matches!(&b[d + 18..d + 22], b"NONE" | b"in24" | b"in32") {
                        return bad("compressed AIFF is not read");
                    }
                    fmt = Some((be16(d) as usize, rate, be16(d + 6) as usize));
                }
                b"SSND" => {
                    let Some((ch, rate, bits)) = fmt else { return bad("AIFF without a format") };
                    let s = &b[(d + 8 + be32(d) as usize).min(end)..end];
                    return Ok(Sound { rate, channels: ch, pcm: mix(s, ch, bits.div_ceil(8), |f| int(f, bits, true)) });
                }
                _ => {}
            }
            o += 8 + len + (len & 1);
        }
        return bad("AIFF without sound");
    }
    bad("only WAV and AIFF are read")
}

/// 32-bit float, or 24-bit with a triangular dither.
pub fn wav(pcm: &[f32], rate: u32, int24: bool) -> Vec<u8> {
    let size = if int24 { 3 } else { 4 };
    let data = pcm.len() * size;
    let mut o = Vec::with_capacity(44 + data);
    o.extend(b"RIFF");
    o.extend((36 + data as u32).to_le_bytes());
    o.extend(b"WAVEfmt ");
    o.extend(16u32.to_le_bytes());
    o.extend(if int24 { 1u16 } else { 3 }.to_le_bytes());
    o.extend(1u16.to_le_bytes());
    o.extend(rate.to_le_bytes());
    o.extend((rate * size as u32).to_le_bytes());
    o.extend((size as u16).to_le_bytes());
    o.extend((8 * size as u16).to_le_bytes());
    o.extend(b"data");
    o.extend((data as u32).to_le_bytes());
    let mut seed = 0x2545f491u32;
    let mut rnd = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f64 / u32::MAX as f64
    };
    for &v in pcm {
        if int24 {
            let q = (v as f64 * 8388608.0 + rnd() - rnd()).round().clamp(-8388608.0, 8388607.0) as i32;
            o.extend(&q.to_le_bytes()[..3]);
        } else {
            o.extend(v.to_le_bytes());
        }
    }
    o
}
