// image workloads with the image crate (png, zune-jpeg); see img.fdg. Pixels are RGBA as in Fledge.
use image::codecs::png::{CompressionType, FilterType as PngFilter, PngEncoder};
use image::{codecs::jpeg::JpegEncoder, imageops::FilterType, ExtendedColorType, ImageEncoder, ImageFormat};
use std::io::Cursor;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (work, dir) = (a[1].as_str(), &a[2]);
    let file = if work == "png-read" { "big.png" } else { "big.jpg" };
    let img = image::open(format!("{dir}/{file}")).unwrap().to_rgba8();
    match work {
        "resize" => {
            let s = image::imageops::resize(&img, 1000, 750, FilterType::Triangle);
            let m = image::imageops::resize(&img, 2000, 1500, FilterType::Triangle);
            println!("{}x{} {}x{}", s.width(), s.height(), m.width(), m.height());
        }
        "png-write" => {
            let mut out = Cursor::new(Vec::new());
            img.write_to(&mut out, ImageFormat::Png).unwrap();
            println!("{}", !out.get_ref().is_empty());
        }
        "png-small" => {
            // the crate's strongest: best compression, adaptive filters; RGB, as opaque pictures are written by Fledge
            let mut out = Vec::new();
            let rgb = image::DynamicImage::ImageRgba8(img).to_rgb8();
            PngEncoder::new_with_quality(&mut out, CompressionType::Best, PngFilter::Adaptive).write_image(&rgb, rgb.width(), rgb.height(), ExtendedColorType::Rgb8).unwrap();
            println!("{}", out.len());
        }
        "jpeg-write" => {
            let mut out = Vec::new();
            let rgb = image::DynamicImage::ImageRgba8(img).to_rgb8(); // JPEG has no alpha
            JpegEncoder::new_with_quality(&mut out, 91).encode_image(&rgb).unwrap();
            println!("{}", !out.is_empty());
        }
        _ => println!("{}x{}", img.width(), img.height()),
    }
}
