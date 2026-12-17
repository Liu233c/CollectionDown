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

pub fn decode_qr_from_bgra(w: u32, h: u32, bgra: &[u8]) -> Result<String, String> {
    let uw = w as usize;
    let uh = h as usize;
    if uw == 0 || uh == 0 || bgra.len() < uw * uh * 4 {
        return Err("图片尺寸无效".into());
    }

    let mut gray = Vec::with_capacity(uw * uh);
    for px in bgra.chunks_exact(4) {
        let b = px[0] as u32;
        let g = px[1] as u32;
        let r = px[2] as u32;
        let luma = ((r * 77 + g * 150 + b * 29) >> 8) as u8;
        gray.push(luma);
    }

    // 1. Direct full-image decode
    if let Some(txt) = try_rqrr(uw, uh, &gray) {
        return Ok(txt);
    }

    // 2. If large poster (like Bilibili share image), try downscaled 1/2
    if uw > 1000 || uh > 1000 {
        let (dw, dh, ds) = downscale_gray(uw, uh, &gray, 2);
        if let Some(txt) = try_rqrr(dw, dh, &ds) {
            return Ok(txt);
        }
    }

    // 3. Try inverted grayscale (white QR on dark card)
    let inv: Vec<u8> = gray.iter().map(|&v| 255 - v).collect();
    if let Some(txt) = try_rqrr(uw, uh, &inv) {
        return Ok(txt);
    }

    // 4. Try corner / bottom-strip crops common in Bilibili mobile share posters
    let crops = [
        (uw / 2, 0, uw - uw / 2, uh / 2),         // top-right
        (uw / 2, uh / 2, uw - uw / 2, uh - uh / 2), // bottom-right
        (0, uh / 2, uw, uh - uh / 2),             // bottom half
        (0, 0, uw, uh / 2),                       // top half
    ];
    for (cx, cy, cw, ch) in crops {
        if cw >= 64 && ch >= 64 {
            let sub = crop_gray(uw, &gray, cx, cy, cw, ch);
            if let Some(txt) = try_rqrr(cw, ch, &sub) {
                return Ok(txt);
            }
            let sub_inv: Vec<u8> = sub.iter().map(|&v| 255 - v).collect();
            if let Some(txt) = try_rqrr(cw, ch, &sub_inv) {
                return Ok(txt);
            }
        }
    }

    Err("未能在图片中识别到有效的二维码".into())
}

fn try_rqrr(w: usize, h: usize, gray: &[u8]) -> Option<String> {
    let mut img = rqrr::PreparedImage::prepare_from_greyscale(w, h, |x, y| gray[y * w + x]);
    let grids = img.detect_grids();
    for grid in grids {
        if let Ok((_meta, content)) = grid.decode() {
            let trimmed = content.trim();
            if !trimmed.is_empty() {
                return Some(trimmed.to_string());
            }
        }
    }
    None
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
        assert!(text.contains("http") || text.contains("bili") || text.contains("b23"), "unexpected QR text: {text}");
    }
}
