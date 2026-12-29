//! 3D notes: some noteskins draw a MilkShape model (`Def.Model`) instead of a
//! picture. The model is flat towards the player, so it is painted once into
//! a sprite sheet, and from there on is a picture like any other: a row per
//! note colour, and a column per step of its texture's movement.
//!
//! As RageModelGeometry, Model::DrawPrimitives and AnimatedTexture do it: y
//! points up, nearer (higher z) covers farther, the note's colour and the
//! texture's velocity move the texture, except on vertices flagged not to.

use crate::config::ini::Ini;
use macroquad::prelude::{Color, Image};
use std::path::{Path, PathBuf};

/// Pixels of one picture in the sheet, across and down.
const CELL: usize = 128;
/// Samples per pixel, across and down.
const SS: usize = 2;
/// Steps of a moving texture.
pub const STEPS: u32 = 32;

#[derive(Debug, Clone, Copy)]
struct Vertex {
    p: [f32; 3],
    t: [f32; 2],
    /// how much of the texture's movement it takes (0 or 1)
    moves: [f32; 2],
}

#[derive(Debug, Clone, Default)]
struct Mesh {
    material: i32,
    vertices: Vec<Vertex>,
    triangles: Vec<[usize; 3]>,
}

#[derive(Debug, Clone, Default)]
struct Material {
    texture: Option<PathBuf>,
    velocity: [f32; 2],
    offset: [f32; 2],
    color: [f32; 4],
}

#[derive(Debug, Clone, Default)]
pub struct Model {
    meshes: Vec<Mesh>,
    materials: Vec<Material>,
    /// Texture movement per note colour, and how many colours there are.
    pub spacing: [f32; 2],
    pub colors: u32,
}

fn numbers(line: &str) -> Vec<f32> {
    line.split_whitespace().map_while(|w| w.parse().ok()).collect()
}

/// `"name" 0 1` → the name and what follows. Some files leave out the last quote.
fn quoted(line: &str) -> Option<(&str, &str)> {
    let rest = line.trim().strip_prefix('"')?;
    Some(rest.split_once('"').unwrap_or((rest, "")))
}

impl Model {
    /// The meshes of one file with the materials of another (often the same).
    pub fn load(meshes: &Path, materials: &Path) -> Option<Model> {
        let read = |p: &Path| Model::parse(&crate::config::read_text(p).ok()?, p.parent()?);
        let mut m = read(meshes)?;
        if materials != meshes {
            m.materials = read(materials)?.materials;
        }
        m.colors = 1;
        m.meshes.iter().any(|m| !m.triangles.is_empty()).then_some(m)
    }

    fn parse(text: &str, dir: &Path) -> Option<Model> {
        let mut lines = text.lines().filter(|l| !l.starts_with("//"));
        let mut out = Model::default();
        while let Some(line) = lines.next() {
            if let Some(n) = line.strip_prefix("Meshes:") {
                for _ in 0..n.trim().parse::<usize>().ok()? {
                    let head = numbers(quoted(lines.next()?)?.1);
                    let mut mesh = Mesh { material: *head.get(1)? as i32, ..Default::default() };
                    for _ in 0..lines.next()?.trim().parse::<usize>().ok()? {
                        let v = numbers(lines.next()?);
                        if v.len() < 6 {
                            return None;
                        }
                        let flags = v[0] as i32;
                        let t = if flags & 4 != 0 { [v[1] / v[4], v[2] / v[5]] } else { [v[4], v[5]] };
                        let moves = [(flags & 1 == 0) as u8 as f32, (flags & 2 == 0) as u8 as f32];
                        mesh.vertices.push(Vertex { p: [v[1], v[2], v[3]], t, moves });
                    }
                    for _ in 0..lines.next()?.trim().parse::<usize>().ok()? {
                        lines.next()?; // normals: nothing is lit
                    }
                    for _ in 0..lines.next()?.trim().parse::<usize>().ok()? {
                        let t = numbers(lines.next()?);
                        let tri = [*t.get(1)? as usize, *t.get(2)? as usize, *t.get(3)? as usize];
                        if tri.iter().any(|i| *i >= mesh.vertices.len()) {
                            return None;
                        }
                        mesh.triangles.push(tri);
                    }
                    out.meshes.push(mesh);
                }
            } else if let Some(n) = line.strip_prefix("Materials:") {
                for _ in 0..n.trim().parse::<usize>().ok()? {
                    lines.next()?; // name
                    let mut color = [0.0f32; 4];
                    for i in 0..4 {
                        // ambient, diffuse, specular, emissive; without lights
                        // the colour is all of them but specular
                        let c = numbers(lines.next()?);
                        for (k, v) in c.iter().take(4).enumerate().filter(|_| i != 2) {
                            color[k] = (color[k] + v).min(1.0);
                        }
                    }
                    lines.next()?; // shininess
                    lines.next()?; // transparency
                    let texture = quoted(lines.next()?).map(|q| q.0.trim().replace('\\', "/")).unwrap_or_default();
                    lines.next()?; // alpha texture
                    out.materials.push(Material::load(&texture, dir, color));
                }
            }
        }
        Some(out)
    }

    /// Half the side of the square it fills, in noteskin units (a column is 64).
    fn half(&self) -> f32 {
        let far = self.meshes.iter().flat_map(|m| &m.vertices).flat_map(|v| [v.p[0].abs(), v.p[1].abs()]).fold(1.0, f32::max);
        far.ceil() + 1.0
    }

    pub fn units(&self) -> (f32, f32) {
        (self.half() * 2.0, self.half() * 2.0)
    }

    /// Columns of the sheet.
    pub fn steps(&self) -> u32 {
        if self.materials.iter().any(|m| m.velocity != [0.0, 0.0]) { STEPS } else { 1 }
    }

    /// The sprite sheet: `steps()` across, `colors` down.
    pub fn paint(&self) -> Image {
        #[derive(Clone, Copy)]
        struct Hit {
            z: f32,
            t: [f32; 2],
            moves: [f32; 2],
            material: i32,
        }
        let n = CELL * SS;
        let mut hits: Vec<Option<Hit>> = vec![None; n * n];
        let half = self.half();
        let scale = n as f32 / (half * 2.0);
        for mesh in &self.meshes {
            for tri in &mesh.triangles {
                let v = tri.map(|i| mesh.vertices[i]);
                let p = v.map(|v| [(v.p[0] + half) * scale, (half - v.p[1]) * scale]);
                let area = (p[1][0] - p[0][0]) * (p[2][1] - p[0][1]) - (p[2][0] - p[0][0]) * (p[1][1] - p[0][1]);
                if area.abs() < 1e-6 {
                    continue;
                }
                let span = |k: usize| {
                    let lo = p.iter().map(|q| q[k]).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
                    let hi = p.iter().map(|q| q[k]).fold(f32::MIN, f32::max).ceil().max(0.0) as usize;
                    lo..hi.min(n)
                };
                for y in span(1) {
                    for x in span(0) {
                        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                        let edge = |a: [f32; 2], b: [f32; 2]| ((b[0] - a[0]) * (py - a[1]) - (px - a[0]) * (b[1] - a[1])) / area;
                        let w = [edge(p[1], p[2]), edge(p[2], p[0]), edge(p[0], p[1])];
                        if w.iter().any(|w| *w < -1e-4) {
                            continue;
                        }
                        let mix = |f: fn(&Vertex) -> f32| w[0] * f(&v[0]) + w[1] * f(&v[1]) + w[2] * f(&v[2]);
                        let z = mix(|v| v.p[2]);
                        let at = &mut hits[y * n + x];
                        if at.is_none_or(|h| z >= h.z) {
                            *at = Some(Hit { z, t: [mix(|v| v.t[0]), mix(|v| v.t[1])], moves: v[0].moves, material: mesh.material });
                        }
                    }
                }
            }
        }

        let textures: Vec<Option<Image>> = self.materials.iter().map(|m| crate::osk::load_image(m.texture.as_ref()?)).collect();
        let (cols, rows) = (self.steps() as usize, self.colors.max(1) as usize);
        let mut out = Image::gen_image_color((cols * CELL) as u16, (rows * CELL) as u16, Color::new(0.0, 0.0, 0.0, 0.0));
        let width = cols * CELL;
        for y in 0..CELL {
            for x in 0..CELL {
                let samples: Vec<Hit> = (0..SS * SS).filter_map(|s| hits[(y * SS + s / SS) * n + x * SS + s % SS]).collect();
                if samples.is_empty() {
                    continue;
                }
                for row in 0..rows {
                    for col in 0..cols {
                        let mut sum = [0.0f32; 4];
                        for h in &samples {
                            let mat = self.materials.get(h.material as usize);
                            let mut c = mat.map(|m| m.color).unwrap_or([1.0; 4]);
                            if let (Some(m), Some(Some(tex))) = (mat, textures.get(h.material as usize)) {
                                let into = col as f32 / cols as f32;
                                let at = |k: usize, size: u16| {
                                    let moved = m.velocity[k] * into + m.offset[k] + self.spacing[k] * row as f32;
                                    let t = (h.t[k] + moved * h.moves[k]).rem_euclid(1.0);
                                    ((t * size as f32) as usize).min(size.max(1) as usize - 1)
                                };
                                let i = (at(1, tex.height) * tex.width as usize + at(0, tex.width)) * 4;
                                for k in 0..4 {
                                    c[k] *= tex.bytes[i + k] as f32 / 255.0;
                                }
                            }
                            for k in 0..3 {
                                sum[k] += c[k] * c[3];
                            }
                            sum[3] += c[3];
                        }
                        if sum[3] <= 0.0 {
                            continue;
                        }
                        let i = ((row * CELL + y) * width + col * CELL + x) * 4;
                        for k in 0..3 {
                            out.bytes[i + k] = (sum[k] / sum[3] * 255.0).round() as u8;
                        }
                        out.bytes[i + 3] = (sum[3] / (SS * SS) as f32 * 255.0).round() as u8;
                    }
                }
            }
        }
        out
    }
}

impl Material {
    /// `texture`: a picture, or an .ini with an [AnimatedTexture].
    fn load(texture: &str, dir: &Path, color: [f32; 4]) -> Material {
        let mut m = Material { color, ..Default::default() };
        if texture.is_empty() {
            return m;
        }
        let path = dir.join(texture);
        if !texture.to_lowercase().ends_with(".ini") {
            m.texture = Some(path);
            return m;
        }
        let Ok(ini) = Ini::load(&path) else { return m };
        let get = |k: &str| ini.get("AnimatedTexture", k).and_then(|v| v.trim().parse().ok()).unwrap_or(0.0);
        m.velocity = [get("TexVelocityX"), get("TexVelocityY")];
        m.offset = [get("TexOffsetX"), get("TexOffsetY")];
        m.texture = ini.get("AnimatedTexture", "Frame0000").map(|f| path.with_file_name(f.trim()));
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square covering the top half, whose texture's columns are the colours.
    #[test]
    fn paints_a_model() {
        let dir = std::env::temp_dir().join(format!("etterna-rs-model-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut tex = Image::gen_image_color(2, 1, Color::new(1.0, 0.0, 0.0, 1.0));
        tex.bytes[4..8].copy_from_slice(&[0, 0, 255, 255]);
        crate::osk::save_png(&tex, &dir.join("t.png")).unwrap();
        let text = "// MilkShape 3D ASCII\n\nFrames: 30\nFrame: 1\n\nMeshes: 1\n\"a\" 0 0\n4\n\
            0 -31.0 0.0 0.0 0.25 0.5 -1\n0 31.0 0.0 0.0 0.25 0.5 -1\n0 31.0 31.0 0.0 0.25 0.5 -1\n0 -31.0 31.0 0.0 0.25 0.5 -1\n\
            1\n0.0 0.0 1.0\n2\n0 0 1 2 0 0 0 1\n0 0 2 3 0 0 0 1\n\nMaterials: 1\n\"a\"\n1 1 1 1\n1 1 1 1\n0 0 0 1\n0 0 0 1\n0.0\n1.0\n\"t.png\n\"\"\n";
        let mut m = Model::parse(text, &dir).unwrap();
        m.spacing = [0.5, 0.0];
        m.colors = 2;
        assert_eq!((m.units(), m.steps()), ((64.0, 64.0), 1));
        let img = m.paint();
        assert_eq!((img.width, img.height), (128, 256));
        let at = |x: usize, y: usize| -> [u8; 4] { img.bytes[(y * 128 + x) * 4..][..4].try_into().unwrap() };
        assert_eq!(at(64, 32), [255, 0, 0, 255]);
        assert_eq!(at(64, 96)[3], 0, "y points up");
        assert_eq!(at(64, 128 + 32), [0, 0, 255, 255]);
        std::fs::remove_dir_all(dir).ok();
    }
}
