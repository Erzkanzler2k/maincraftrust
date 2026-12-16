// Shared file-source reader for Minecraft-style data/resource/shader packs:
// folders and .zip/.jar archives (central directory scan, stored + deflate entries).
// Also decodes 16x16 PNG textures for the atlas compatibility layer.

use std::fs;
use std::io::Read;
use std::path::Path;

pub const MAX_ENTRIES: usize = 6000;
pub const MAX_FILE: usize = 16 * 1024 * 1024;

pub fn wanted(name: &str) -> bool {
    let n = name;
    n == "mod.json"
        || n == "pack.mcmeta"
        || n == "pack.json"
        || n == "fabric.mod.json"
        || n == "mcmod.info"
        || (n.starts_with("data/") && n.ends_with(".json"))
        || (n.starts_with("assets/") && (n.ends_with(".png") || n.ends_with(".json")))
        || n.starts_with("shaders/")
        || n.starts_with("META-INF/")
}

pub fn read_source(path: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    if path.is_dir() {
        let mut out = Vec::new();
        walk(path, path, 0, &mut out)?;
        Ok(out)
    } else {
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        read_zip(&bytes)
    }
}

fn walk(root: &Path, dir: &Path, depth: usize, out: &mut Vec<(String, Vec<u8>)>) -> Result<(), String> {
    if depth > 8 || out.len() >= MAX_ENTRIES {
        return Ok(());
    }
    let rd = fs::read_dir(dir).map_err(|e| e.to_string())?;
    let mut entries: Vec<_> = rd.flatten().collect();
    entries.sort_by_key(|e| e.file_name());
    for ent in entries {
        if out.len() >= MAX_ENTRIES {
            break;
        }
        let name = ent.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let p = ent.path();
        if p.is_dir() {
            walk(root, &p, depth + 1, out)?;
        } else if p.is_file() {
            let rel = p
                .strip_prefix(root)
                .map(|r| r.to_string_lossy().replace('\\', "/"))
                .unwrap_or_else(|_| name.clone());
            if !wanted(&rel) {
                continue;
            }
            if let Ok(md) = fs::metadata(&p) {
                if md.len() as usize > MAX_FILE {
                    continue;
                }
            }
            if let Ok(bytes) = fs::read(&p) {
                out.push((rel, bytes));
            }
        }
    }
    Ok(())
}

pub fn read_zip(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    if bytes.len() < 22 {
        return Err("not a zip archive".into());
    }
    // End of central directory record: 0x06054b50, searched from the end of the file.
    let mut eocd = None;
    let start = bytes.len().saturating_sub(65557);
    for i in (start..=bytes.len() - 22).rev() {
        if bytes[i] == 0x50 && bytes[i + 1] == 0x4b && bytes[i + 2] == 0x05 && bytes[i + 3] == 0x06 {
            eocd = Some(i);
            break;
        }
    }
    let eocd = eocd.ok_or_else(|| "zip: missing end of central directory".to_string())?;
    let count = u16::from_le_bytes([bytes[eocd + 10], bytes[eocd + 11]]) as usize;
    let cd_off = u32::from_le_bytes(bytes[eocd + 16..eocd + 20].try_into().unwrap()) as usize;
    let mut p = cd_off;
    let mut out = Vec::new();
    for _ in 0..count.min(MAX_ENTRIES) {
        if p + 46 > bytes.len() || bytes[p..p + 4] != [0x50, 0x4b, 0x01, 0x02] {
            break;
        }
        let method = u16::from_le_bytes([bytes[p + 10], bytes[p + 11]]);
        let comp_size = u32::from_le_bytes(bytes[p + 20..p + 24].try_into().unwrap()) as usize;
        let uncomp_size = u32::from_le_bytes(bytes[p + 24..p + 28].try_into().unwrap()) as usize;
        let name_len = u16::from_le_bytes([bytes[p + 28], bytes[p + 29]]) as usize;
        let extra_len = u16::from_le_bytes([bytes[p + 30], bytes[p + 31]]) as usize;
        let comment_len = u16::from_le_bytes([bytes[p + 32], bytes[p + 33]]) as usize;
        let local_off = u32::from_le_bytes(bytes[p + 42..p + 46].try_into().unwrap()) as usize;
        if p + 46 + name_len > bytes.len() {
            break;
        }
        let name = String::from_utf8_lossy(&bytes[p + 46..p + 46 + name_len]).replace('\\', "/");
        p += 46 + name_len + extra_len + comment_len;
        if name.ends_with('/') || !wanted(&name) {
            continue;
        }
        if uncomp_size > MAX_FILE || comp_size > MAX_FILE {
            continue;
        }
        if local_off + 30 > bytes.len() || bytes[local_off..local_off + 4] != [0x50, 0x4b, 0x03, 0x04] {
            continue;
        }
        let ln = u16::from_le_bytes([bytes[local_off + 26], bytes[local_off + 27]]) as usize;
        let le = u16::from_le_bytes([bytes[local_off + 28], bytes[local_off + 29]]) as usize;
        let dstart = local_off + 30 + ln + le;
        if dstart + comp_size > bytes.len() {
            continue;
        }
        let data = &bytes[dstart..dstart + comp_size];
        let content = match method {
            0 => data.to_vec(),
            8 => {
                let mut d = flate2::read::DeflateDecoder::new(data);
                let mut v = Vec::with_capacity(uncomp_size.min(MAX_FILE));
                let mut buf = [0u8; 8192];
                let mut ok = true;
                loop {
                    match d.read(&mut buf) {
                        Ok(0) => break,
                        Ok(n) => {
                            if v.len() + n > MAX_FILE {
                                ok = false;
                                break;
                            }
                            v.extend_from_slice(&buf[..n]);
                        }
                        Err(_) => {
                            ok = false;
                            break;
                        }
                    }
                }
                if !ok {
                    continue;
                }
                v
            }
            _ => continue,
        };
        out.push((name, content));
    }
    Ok(out)
}

/// Decode any PNG into a 16x16 RGBA8 tile (nearest-neighbour resample), or None.
pub fn decode_png_16(bytes: &[u8]) -> Option<[u8; 1024]> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let w = info.width as usize;
    let h = info.height as usize;
    if w == 0 || h == 0 {
        return None;
    }
    let bpp = match info.color_type {
        png::ColorType::Rgba => 4,
        png::ColorType::Rgb => 3,
        png::ColorType::GrayscaleAlpha => 2,
        png::ColorType::Grayscale | png::ColorType::Indexed => 1,
    };
    let data = &buf[..info.buffer_size()];
    if data.len() < w * h * bpp {
        return None;
    }
    let px = |x: usize, y: usize| -> [u8; 4] {
        let i = (y * w + x) * bpp;
        match info.color_type {
            png::ColorType::Rgba => [data[i], data[i + 1], data[i + 2], data[i + 3]],
            png::ColorType::Rgb => [data[i], data[i + 1], data[i + 2], 255],
            png::ColorType::GrayscaleAlpha => [data[i], data[i], data[i], data[i + 1]],
            png::ColorType::Grayscale | png::ColorType::Indexed => [data[i], data[i], data[i], 255],
        }
    };
    let mut out = [0u8; 1024];
    for y in 0..16 {
        for x in 0..16 {
            let sx = (x * w / 16).min(w - 1);
            let sy = (y * h / 16).min(h - 1);
            let c = px(sx, sy);
            let o = (y * 16 + x) * 4;
            out[o..o + 4].copy_from_slice(&c);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, data) in entries {
            let off = out.len() as u32;
            let crc = crc32(data);
            out.extend_from_slice(&[0x50, 0x4b, 0x03, 0x04]);
            out.extend_from_slice(&20u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(data.len() as u32).to_le_bytes());
            out.extend_from_slice(&(name.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(name.as_bytes());
            out.extend_from_slice(data);
            central.extend_from_slice(&[0x50, 0x4b, 0x01, 0x02]);
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&off.to_le_bytes());
            central.extend_from_slice(name.as_bytes());
        }
        let cd_off = out.len() as u32;
        out.extend_from_slice(&central);
        let n = entries.len() as u16;
        out.extend_from_slice(&[0x50, 0x4b, 0x05, 0x06]);
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&n.to_le_bytes());
        out.extend_from_slice(&n.to_le_bytes());
        out.extend_from_slice(&(central.len() as u32).to_le_bytes());
        out.extend_from_slice(&cd_off.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    fn crc32(data: &[u8]) -> u32 {
        let mut crc = 0xFFFF_FFFFu32;
        for &b in data {
            crc ^= b as u32;
            for _ in 0..8 {
                crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
            }
        }
        !crc
    }

    #[test]
    fn zip_source_reads_data_entries() {
        let z = stored_zip(&[
            ("pack.mcmeta", b"{}"),
            ("data/demo/recipe/test.json", b"{}"),
            ("data/demo/function/ignored.mcfunction", b"noop"),
        ]);
        let files = read_zip(&z).unwrap();
        assert!(files.iter().any(|(n, _)| n == "pack.mcmeta"));
        assert!(files.iter().any(|(n, _)| n == "data/demo/recipe/test.json"));
        assert!(!files.iter().any(|(n, _)| n.ends_with(".mcfunction")));
    }
}
