//! The background picture. A copy is kept, no larger than a screen needs, so the original can move or go.
use base64::Engine;
use image::{codecs::jpeg::JpegEncoder, DynamicImage, ImageDecoder, ImageReader};
use std::path::{Path, PathBuf};

const LONGEST: u32 = 2560;

fn place(dir: &Path) -> PathBuf {
    dir.join("background.jpg")
}

/// Slow, so not while anything waits.
pub fn copy(from: &Path, dir: &Path) -> Result<(), String> {
    let r = ImageReader::open(from).and_then(|r| r.with_guessed_format()).map_err(|e| e.to_string())?;
    let mut d = r.into_decoder().map_err(|e| e.to_string())?;
    let turn = d.orientation().map_err(|e| e.to_string())?;
    let mut i = DynamicImage::from_decoder(d).map_err(|e| e.to_string())?;
    i.apply_orientation(turn);
    if i.width().max(i.height()) > LONGEST {
        i = i.thumbnail(LONGEST, LONGEST);
    }
    let mut out = vec![];
    i.to_rgb8()
        .write_with_encoder(JpegEncoder::new_with_quality(&mut out, 90))
        .map_err(|e| e.to_string())?;
    let new = place(dir).with_extension("new");
    std::fs::write(&new, out)
        .and_then(|()| std::fs::rename(new, place(dir)))
        .map_err(|e| e.to_string())
}

/// For the page, which can't read files.
pub fn link(dir: &Path) -> Option<String> {
    let b = std::fs::read(place(dir)).ok()?;
    Some(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures() {
        let dir = std::env::temp_dir().join(format!("cli-desktop-picture-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("wide.png");
        DynamicImage::new_rgba8(3000, 10).save(&f).unwrap();
        copy(&f, &dir).unwrap();
        assert_eq!(image::open(place(&dir)).unwrap().width(), LONGEST);
        std::fs::write(&f, "not a picture").unwrap();
        assert!(copy(&f, &dir).is_err());
        assert!(link(&dir).unwrap().starts_with("data:image/jpeg;base64,/9j/"), "the last one stays");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
