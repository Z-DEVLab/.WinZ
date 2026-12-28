//! Pictures the shell has for a file, a folder or an app.
use windows::core::HSTRING;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO, BITMAPINFOHEADER,
    BI_RGB, DIB_RGB_COLORS, HBITMAP,
};
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, SIIGBF_ICONONLY,
    SIIGBF_THUMBNAILONLY,
};

/// Premultiplied BGRA.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub w: u32,
    pub h: u32,
    pub bgra: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Icon,
    /// The same for a store app, which would otherwise come on a plate in the accent colour.
    Bare,
    /// What is in the file; nothing when the shell cannot show that.
    Content,
}

/// Slow; COM has to be ready on the calling thread.
pub fn of(name: &str, px: i32, kind: Kind) -> Option<Image> {
    let flags = match kind {
        Kind::Icon => SIIGBF_ICONONLY | SIIGBF_BIGGERSIZEOK,
        Kind::Bare => SIIGBF_BIGGERSIZEOK,
        Kind::Content => SIIGBF_THUMBNAILONLY | SIIGBF_BIGGERSIZEOK,
    };
    // SAFETY: the bitmap belongs to this function and is freed exactly once.
    unsafe {
        let item: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(name), None).ok()?;
        let bitmap = item.GetImage(SIZE { cx: px, cy: px }, flags).ok()?;
        let out = pixels(bitmap);
        let _ = DeleteObject(bitmap.into());
        out
    }
}

unsafe fn pixels(bitmap: HBITMAP) -> Option<Image> {
    let mut info = BITMAP::default();
    let read = GetObjectW(
        bitmap.into(),
        std::mem::size_of::<BITMAP>() as i32,
        Some((&raw mut info).cast()),
    );
    let (w, h) = (info.bmWidth, info.bmHeight.abs());
    if read == 0 || w <= 0 || h <= 0 || w > 1024 || h > 1024 {
        return None;
    }
    let mut header = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bgra = vec![0u8; (w * h * 4) as usize];
    let dc = GetDC(None);
    let lines = GetDIBits(
        dc,
        bitmap,
        0,
        h as u32,
        Some(bgra.as_mut_ptr().cast()),
        &mut header,
        DIB_RGB_COLORS,
    );
    ReleaseDC(None, dc);
    if lines == 0 {
        return None;
    }
    if bgra.as_chunks::<4>().0.iter().all(|px| px[3] == 0) {
        bgra.as_chunks_mut::<4>()
            .0
            .iter_mut()
            .for_each(|px| px[3] = 255);
    }
    premultiply(&mut bgra);
    Some(Image {
        w: w as u32,
        h: h as u32,
        bgra,
    })
}

/// The shell hands out both kinds of pictures; no colour of a premultiplied one exceeds its alpha.
fn premultiply(bgra: &mut [u8]) {
    let pixels = bgra.as_chunks_mut::<4>().0;
    let ready = pixels
        .iter()
        .all(|px| px[..3].iter().all(|color| *color <= px[3]));
    if ready {
        return;
    }
    for px in pixels {
        let alpha = u16::from(px[3]);
        for color in &mut px[..3] {
            *color = ((u16::from(*color) * alpha + 127) / 255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clear_corners_do_not_shine_white() {
        let mut plain = [255, 255, 255, 0, 200, 100, 0, 128];
        premultiply(&mut plain);
        assert_eq!(plain, [0, 0, 0, 0, 100, 50, 0, 128]);
        let once = plain;
        premultiply(&mut plain);
        assert_eq!(plain, once, "only once");
    }
}
