//! Offscreen editor render for the README image and layout review. Rasterises the egui meshes on
//! the CPU, so it needs no window, GPU or display server.
use std::collections::HashMap;
use std::path::Path;

use egui::epaint::{ClippedPrimitive, ImageData, Primitive, Vertex};
use egui::{Color32, ColorImage, TextureId, TexturesDelta};

#[derive(Default)]
pub struct Textures(HashMap<TextureId, ColorImage>);

impl Textures {
    pub fn update(&mut self, delta: &TexturesDelta) {
        for (id, d) in delta
            .set
            .iter()
            .flat_map(|(id, ds)| ds.iter().map(move |d| (id, d)))
        {
            let ImageData::Color(img) = &d.image;
            let Some([px, py]) = d.pos else {
                self.0.insert(*id, (**img).clone());
                continue;
            };
            let dst = self.0.get_mut(id).unwrap();
            for y in 0..img.size[1] {
                for x in 0..img.size[0] {
                    dst[(px + x, py + y)] = img[(x, y)];
                }
            }
        }
    }
}

fn sample(img: &ColorImage, u: f32, v: f32) -> [f32; 4] {
    let [w, h] = img.size;
    let x = (u * w as f32 - 0.5).clamp(0.0, (w - 1) as f32);
    let y = (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let (x0, y0) = (x as usize, y as usize);
    let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
    let (fx, fy) = (x - x0 as f32, y - y0 as f32);
    let px = |x, y| img[(x, y)].to_array().map(f32::from);
    let (a, b, c, d) = (px(x0, y0), px(x1, y0), px(x0, y1), px(x1, y1));
    std::array::from_fn(|i| {
        (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy
    })
}

pub fn rasterize(
    prims: &[ClippedPrimitive],
    tex: &Textures,
    size: [usize; 2],
    ppp: f32,
) -> ColorImage {
    // Horizontal strips on their own threads keep the unoptimised test build quick.
    let strip_h = size[1].div_ceil(8);
    let render = |top: usize| strip(prims, tex, size, ppp, top..(top + strip_h).min(size[1]));
    let pixels = std::thread::scope(|s| {
        let jobs: Vec<_> = (0..size[1])
            .step_by(strip_h)
            .map(|top| s.spawn(move || render(top)))
            .collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap()).collect()
    });
    ColorImage::new(size, pixels)
}

fn strip(
    prims: &[ClippedPrimitive],
    tex: &Textures,
    size: [usize; 2],
    ppp: f32,
    rows: std::ops::Range<usize>,
) -> Vec<Color32> {
    let mut out = ColorImage::filled(size, Color32::BLACK);
    for prim in prims {
        let Primitive::Mesh(mesh) = &prim.primitive else {
            continue;
        };
        let img = &tex.0[&mesh.texture_id];
        let edge = |v: f32, max: usize| (v * ppp).round().clamp(0.0, max as f32) as usize;
        let clip = [
            edge(prim.clip_rect.min.x, size[0]),
            edge(prim.clip_rect.min.y, size[1]).max(rows.start),
            edge(prim.clip_rect.max.x, size[0]),
            edge(prim.clip_rect.max.y, size[1]).min(rows.end),
        ];
        for t in mesh.indices.as_chunks::<3>().0 {
            let tri = [0, 1, 2].map(|i| mesh.vertices[t[i] as usize]);
            triangle(&mut out, img, tri, clip, ppp);
        }
    }
    out.pixels[rows.start * size[0]..rows.end * size[0]].to_vec()
}

fn triangle(
    out: &mut ColorImage,
    img: &ColorImage,
    mut t: [Vertex; 3],
    clip: [usize; 4],
    ppp: f32,
) {
    let pos = |v: &Vertex| [(v.pos.x * ppp) as f64, (v.pos.y * ppp) as f64];
    let cross = |a: [f64; 2], b: [f64; 2], p: [f64; 2]| {
        (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
    };
    let mut area = cross(pos(&t[0]), pos(&t[1]), pos(&t[2]));
    if area == 0.0 {
        return;
    }
    if area < 0.0 {
        t.swap(1, 2);
        area = -area;
    }
    let p = [pos(&t[0]), pos(&t[1]), pos(&t[2])];
    let lo = |i: usize| {
        p.iter()
            .map(|q| q[i])
            .fold(f64::MAX, f64::min)
            .floor()
            .max(0.0) as usize
    };
    let hi = |i: usize| p.iter().map(|q| q[i]).fold(0.0, f64::max).ceil() as usize;
    // A pixel on a shared edge belongs to one triangle only, or translucent seams show.
    let owns = |a: [f64; 2], b: [f64; 2]| b[1] < a[1] || (b[1] == a[1] && b[0] > a[0]);
    // Untextured shapes all point at one white texel.
    let flat =
        (t[0].uv == t[1].uv && t[1].uv == t[2].uv).then(|| sample(img, t[0].uv.x, t[0].uv.y));
    let colors = t.each_ref().map(|v| v.color.to_array().map(f32::from));
    for y in lo(1).max(clip[1])..hi(1).min(clip[3]) {
        for x in lo(0).max(clip[0])..hi(0).min(clip[2]) {
            let c = [x as f64 + 0.5, y as f64 + 0.5];
            let w: [f64; 3] = std::array::from_fn(|i| cross(p[(i + 1) % 3], p[(i + 2) % 3], c));
            let inside =
                (0..3).all(|i| w[i] > 0.0 || (w[i] == 0.0 && owns(p[(i + 1) % 3], p[(i + 2) % 3])));
            if !inside {
                continue;
            }
            let k = w.map(|w| (w / area) as f32);
            let texel = flat.unwrap_or_else(|| {
                let u = t[0].uv.x * k[0] + t[1].uv.x * k[1] + t[2].uv.x * k[2];
                let v = t[0].uv.y * k[0] + t[1].uv.y * k[1] + t[2].uv.y * k[2];
                sample(img, u, v)
            });
            let src: [f32; 4] = std::array::from_fn(|i| {
                let c = colors[0][i] * k[0] + colors[1][i] * k[1] + colors[2][i] * k[2];
                texel[i] * c / 255.0
            });
            let dst = out[(x, y)].to_array();
            let px: [u8; 4] = std::array::from_fn(|i| {
                (src[i] + f32::from(dst[i]) * (1.0 - src[3] / 255.0)).round() as u8
            });
            out[(x, y)] = Color32::from_rgba_premultiplied(px[0], px[1], px[2], px[3]);
        }
    }
}

pub fn write_png(path: &Path, img: &ColorImage) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut enc = png::Encoder::new(file, img.size[0] as u32, img.size[1] as u32);
    enc.set_color(png::ColorType::Rgb);
    enc.set_compression(png::Compression::High);
    let rgb: Vec<u8> = img
        .pixels
        .iter()
        .flat_map(|c| [c.r(), c.g(), c.b()])
        .collect();
    enc.write_header().unwrap().write_image_data(&rgb).unwrap();
}
