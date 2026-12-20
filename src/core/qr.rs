use std::path::Path;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnLoad,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};

pub fn decode_qr_from_file(path: &Path) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("无法读取图片文件: {e}"))?;
    decode_qr_from_bytes(&bytes)
}

pub fn decode_qr_from_bytes(bytes: &[u8]) -> Result<String, String> {
    let (w, h, bgra) = decode_bgra_with_wic(bytes)?;
    decode_qr_from_bgra(w, h, &bgra)
}

#[inline]
fn is_bili_qr_payload(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    lower.contains("bilibili.com")
        || lower.contains("b23.tv")
        || lower.contains("act_id=")
        || lower.contains("item_id=")
        || lower.contains("bilibili://")
}

#[inline]
fn bgra_to_luma_on_white(b: u8, g: u8, r: u8, a: u8) -> u8 {
    let alpha = a as u32;
    let inv_a = 255 - alpha;
    let rc = (r as u32 * alpha + 255 * inv_a) / 255;
    let gc = (g as u32 * alpha + 255 * inv_a) / 255;
    let bc = (b as u32 * alpha + 255 * inv_a) / 255;
    ((rc * 77 + gc * 150 + bc * 29) >> 8) as u8
}

pub fn decode_qr_from_bgra(w: u32, h: u32, bgra: &[u8]) -> Result<String, String> {
    let uw = w as usize;
    let uh = h as usize;
    if uw == 0 || uh == 0 || bgra.len() < uw * uh * 4 {
        return Err("图片尺寸无效".into());
    }

    // 1. Composite transparent pixels onto white background before luminance conversion
    let mut gray = Vec::with_capacity(uw * uh);
    for px in bgra.chunks_exact(4) {
        gray.push(bgra_to_luma_on_white(px[0], px[1], px[2], px[3]));
    }

    let mut fallback: Option<String> = None;
    let mut accept = |cand: Option<String>| -> Option<String> {
        let s = cand?;
        if is_bili_qr_payload(&s) {
            return Some(s);
        }
        if fallback.is_none() {
            fallback = Some(s);
        }
        None
    };

    // Pass 1: Direct full-image decode (with quiet-zone padding for tight crops)
    if let Some(hit) = accept(try_rqrr(uw, uh, &gray)) {
        return Ok(hit);
    }
    let (pw, ph, padded) = pad_quiet_zone(uw, uh, &gray, 16, 255);
    if let Some(hit) = accept(try_rqrr(pw, ph, &padded)) {
        return Ok(hit);
    }

    // Pass 2: Multi-scale full image (downscale large mobile screenshots, upscale tiny QRs)
    let max_dim = uw.max(uh);
    if max_dim > 1000 {
        for factor in [2usize, 3usize] {
            if uw / factor >= 120 && uh / factor >= 120 {
                let (dw, dh, ds) = downscale_gray(uw, uh, &gray, factor);
                if let Some(hit) = accept(try_rqrr(dw, dh, &ds)) {
                    return Ok(hit);
                }
            }
        }
    } else if max_dim < 360 {
        let (sw, sh, up) = upscale_gray_2x(pw, ph, &padded);
        if let Some(hit) = accept(try_rqrr(sw, sh, &up)) {
            return Ok(hit);
        }
    }

    // Pass 3: Contrast-stretched + sharpened full image (for compressed/low-contrast screenshots)
    let enhanced = enhance_contrast_and_sharpen(uw, uh, &gray);
    if let Some(hit) = accept(try_rqrr(uw, uh, &enhanced)) {
        return Ok(hit);
    }

    // Pass 4: Inverted grayscale (white QR on dark card)
    let inv: Vec<u8> = gray.iter().map(|&v| 255 - v).collect();
    if let Some(hit) = accept(try_rqrr(uw, uh, &inv)) {
        return Ok(hit);
    }
    let (ipw, iph, inv_pad) = pad_quiet_zone(uw, uh, &inv, 16, 255);
    if let Some(hit) = accept(try_rqrr(ipw, iph, &inv_pad)) {
        return Ok(hit);
    }

    // Pass 5: Common Bilibili mobile share poster regions (with quiet-zone padding, enhance, and 2x upscale)
    let crops = [
        (uw / 2, 0, uw - uw / 2, uh / 2),             // top-right
        (uw / 2, uh / 2, uw - uw / 2, uh - uh / 2),   // bottom-right
        (0, uh / 2, uw / 2, uh - uh / 2),             // bottom-left
        (0, uh * 2 / 3, uw, uh - uh * 2 / 3),         // bottom third (long posters)
        (0, uh / 2, uw, uh - uh / 2),                 // bottom half
        (0, 0, uw, uh / 2),                           // top half
    ];
    for (cx, cy, cw, ch) in crops {
        if cw < 64 || ch < 64 {
            continue;
        }
        let sub = crop_gray(uw, &gray, cx, cy, cw, ch);
        let (spw, sph, sp) = pad_quiet_zone(cw, ch, &sub, 16, 255);
        if let Some(hit) = accept(try_rqrr(spw, sph, &sp)) {
            return Ok(hit);
        }

        let sub_enh = enhance_contrast_and_sharpen(spw, sph, &sp);
        if let Some(hit) = accept(try_rqrr(spw, sph, &sub_enh)) {
            return Ok(hit);
        }

        if spw < 420 && sph < 420 {
            let (upw, uph, up) = upscale_gray_2x(spw, sph, &sub_enh);
            if let Some(hit) = accept(try_rqrr(upw, uph, &up)) {
                return Ok(hit);
            }
        }

        let sub_inv: Vec<u8> = sub.iter().map(|&v| 255 - v).collect();
        let (sipw, siph, sip) = pad_quiet_zone(cw, ch, &sub_inv, 16, 255);
        if let Some(hit) = accept(try_rqrr(sipw, siph, &sip)) {
            return Ok(hit);
        }
    }

    if let Some(fb) = fallback {
        return Ok(fb);
    }

    Err("未能在图片中识别到有效的二维码".into())
}

fn try_rqrr(w: usize, h: usize, gray: &[u8]) -> Option<String> {
    let mut img = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| gray[y * w + x]);
    let grids = img.detect_grids();
    let mut first_valid: Option<String> = None;
    for grid in grids {
        if let Ok((_meta, content)) = grid.decode() {
            let trimmed = content.trim();
            if !trimmed.is_empty() {
                if is_bili_qr_payload(trimmed) {
                    return Some(trimmed.to_string());
                }
                if first_valid.is_none() {
                    first_valid = Some(trimmed.to_string());
                }
            }
        }
    }
    first_valid
}

fn pad_quiet_zone(w: usize, h: usize, gray: &[u8], border: usize, fill: u8) -> (usize, usize, Vec<u8>) {
    let nw = w + border * 2;
    let nh = h + border * 2;
    let mut out = vec![fill; nw * nh];
    for y in 0..h {
        let src_start = y * w;
        let dst_start = (y + border) * nw + border;
        out[dst_start..dst_start + w].copy_from_slice(&gray[src_start..src_start + w]);
    }
    (nw, nh, out)
}

fn downscale_gray(w: usize, h: usize, gray: &[u8], factor: usize) -> (usize, usize, Vec<u8>) {
    let nw = (w / factor).max(1);
    let nh = (h / factor).max(1);
    let mut out = vec![0u8; nw * nh];
    for y in 0..nh {
        for x in 0..nw {
            let mut sum = 0u32;
            let mut cnt = 0u32;
            for dy in 0..factor {
                for dx in 0..factor {
                    let sx = (x * factor + dx).min(w - 1);
                    let sy = (y * factor + dy).min(h - 1);
                    sum += gray[sy * w + sx] as u32;
                    cnt += 1;
                }
            }
            out[y * nw + x] = (sum / cnt.max(1)) as u8;
        }
    }
    (nw, nh, out)
}

fn upscale_gray_2x(w: usize, h: usize, gray: &[u8]) -> (usize, usize, Vec<u8>) {
    let nw = w * 2;
    let nh = h * 2;
    let mut out = vec![0u8; nw * nh];
    for y in 0..h {
        let y1 = (y + 1).min(h - 1);
        for x in 0..w {
            let x1 = (x + 1).min(w - 1);
            let p00 = gray[y * w + x] as u32;
            let p10 = gray[y * w + x1] as u32;
            let p01 = gray[y1 * w + x] as u32;
            let p11 = gray[y1 * w + x1] as u32;
            let dx = x * 2;
            let dy = y * 2;
            out[dy * nw + dx] = p00 as u8;
            out[dy * nw + dx + 1] = ((p00 + p10) >> 1) as u8;
            out[(dy + 1) * nw + dx] = ((p00 + p01) >> 1) as u8;
            out[(dy + 1) * nw + dx + 1] = ((p00 + p10 + p01 + p11) >> 2) as u8;
        }
    }
    (nw, nh, out)
}

fn enhance_contrast_and_sharpen(w: usize, h: usize, gray: &[u8]) -> Vec<u8> {
    if gray.is_empty() || w < 3 || h < 3 {
        return gray.to_vec();
    }
    let mut hist = [0u32; 256];
    for &v in gray {
        hist[v as usize] += 1;
    }
    let total = gray.len() as u32;
    let low_cut = total / 50; // 2% percentile
    let high_cut = total - low_cut;
    let mut acc = 0u32;
    let mut lo = 0u8;
    let mut hi = 255u8;
    for (i, &c) in hist.iter().enumerate() {
        acc += c;
        if acc >= low_cut {
            lo = i as u8;
            break;
        }
    }
    acc = 0;
    for (i, &c) in hist.iter().enumerate() {
        acc += c;
        if acc >= high_cut {
            hi = i as u8;
            break;
        }
    }
    let span = (hi as i32 - lo as i32).max(1);
    let mut stretched = vec![0u8; gray.len()];
    for (dst, &v) in stretched.iter_mut().zip(gray.iter()) {
        let s = ((v as i32 - lo as i32) * 255 / span).clamp(0, 255);
        *dst = s as u8;
    }

    // Mild 3x3 unsharp mask to recover blurred QR module edges
    let mut out = stretched.clone();
    for y in 1..(h - 1) {
        let row = y * w;
        for x in 1..(w - 1) {
            let c = stretched[row + x] as i32;
            let n = stretched[row - w + x] as i32;
            let s = stretched[row + w + x] as i32;
            let l = stretched[row + x - 1] as i32;
            let r = stretched[row + x + 1] as i32;
            let sharp = (c * 5 - n - s - l - r).clamp(0, 255);
            out[row + x] = sharp as u8;
        }
    }
    out
}

fn crop_gray(w: usize, gray: &[u8], cx: usize, cy: usize, cw: usize, ch: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(cw * ch);
    for row in cy..(cy + ch) {
        let start = row * w + cx;
        out.extend_from_slice(&gray[start..start + cw]);
    }
    out
}

fn decode_bgra_with_wic(bytes: &[u8]) -> Result<(u32, u32, Vec<u8>), String> {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)
                .map_err(|e| format!("WIC 初始化失败: {e}"))?;
        let stream = factory
            .CreateStream()
            .map_err(|e| format!("创建流失败: {e}"))?;
        stream
            .InitializeFromMemory(bytes)
            .map_err(|e| format!("加载图片内存失败: {e}"))?;
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)
            .map_err(|e| format!("无法解码图片格式: {e}"))?;
        let frame = decoder
            .GetFrame(0)
            .map_err(|e| format!("读取图片帧失败: {e}"))?;
        let mut w = 0u32;
        let mut h = 0u32;
        frame
            .GetSize(&mut w, &mut h)
            .map_err(|e| format!("获取图片尺寸失败: {e}"))?;
        if w == 0 || h == 0 || w > 12000 || h > 12000 {
            return Err("图片尺寸超出范围".into());
        }
        let converter = factory
            .CreateFormatConverter()
            .map_err(|e| format!("创建像素转换器失败: {e}"))?;
        converter
            .Initialize(
                &frame,
                &GUID_WICPixelFormat32bppBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .map_err(|e| format!("转换像素格式失败: {e}"))?;
        let stride = w * 4;
        let mut bgra = vec![0u8; (stride * h) as usize];
        converter
            .CopyPixels(std::ptr::null(), stride, &mut bgra)
            .map_err(|e| format!("读取像素数据失败: {e}"))?;
        Ok((w, h, bgra))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn decodes_embedded_screenshot_qr() {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/Screenshot.jpg");
        let text = decode_qr_from_file(&p).expect("should decode QR code from assets/Screenshot.jpg");
        assert!(
            is_bili_qr_payload(&text) || text.contains("http"),
            "unexpected QR text: {text}"
        );
    }

    #[test]
    fn alpha_compositing_turns_transparent_black_to_white() {
        assert_eq!(bgra_to_luma_on_white(0, 0, 0, 0), 255);
        assert_eq!(bgra_to_luma_on_white(0, 0, 0, 255), 0);
        assert!(bgra_to_luma_on_white(0, 0, 0, 128) > 120);
    }

    #[test]
    fn recognizes_bilibili_qr_priority() {
        assert!(is_bili_qr_payload("https://b23.tv/abc123"));
        assert!(is_bili_qr_payload("https://www.bilibili.com/h5/mall/suit/detail?id=416047501"));
        assert!(!is_bili_qr_payload("https://example.com/promo"));
    }
}
