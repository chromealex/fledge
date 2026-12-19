// See pic.fdg. The image crate.
use image::{codecs::jpeg::JpegEncoder, ImageFormat, RgbImage, RgbaImage};
use std::io::Cursor;

fn write(img: &RgbaImage, rgb: &Option<RgbImage>, png: bool) -> Vec<u8> {
    let mut out = Vec::new();
    if let Some(rgb) = rgb {
        rgb.write_to(&mut Cursor::new(&mut out), ImageFormat::Png).unwrap();
    } else if png {
        img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png).unwrap();
    } else {
        let rgb = image::DynamicImage::ImageRgba8(img.clone()).to_rgb8(); // JPEG has no alpha
        JpegEncoder::new_with_quality(&mut out, 91).encode_image(&rgb).unwrap();
    }
    out
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mode = a[1].as_str();
    let mut img = image::open(&a[2]).unwrap().to_rgba8();
    let rgb = mode.ends_with("rgb").then(|| image::DynamicImage::ImageRgba8(img.clone()).to_rgb8());
    if let Some(kind) = mode.strip_prefix("save-") {
        return std::fs::write(&a[3], write(&img, &rgb, kind == "png")).unwrap();
    }
    let n: usize = a[3].parse().unwrap();
    if mode == "read" {
        for _ in 1..n {
            img = image::open(&a[2]).unwrap().to_rgba8();
        }
        return println!("{}x{}", img.width(), img.height());
    }
    let mut len = 0;
    for _ in 0..n {
        len = write(&img, &rgb, mode == "png").len();
    }
    println!("{len}");
}
