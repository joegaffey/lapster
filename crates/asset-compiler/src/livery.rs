//! Baked livery overlays.
//!
//! A livery is a transparent, unwrapped copy of the body mesh drawn just above
//! the painted body. The body mesh keeps the runtime-recolourable vertex
//! colours, while this overlay samples a generated RGBA decal atlas.

use anyhow::{bail, Result};
use glam::Vec3;
use sha2::{Digest, Sha256};
use sim_types::{Aabb, CarVisual, MaterialRef, MeshBuffers, MeshRef, TextureRef};

use crate::mesh::bounds;

const TEXTURE_WIDTH: u32 = 1024;
const TEXTURE_HEIGHT: u32 = 512;
const LIFT: f32 = 0.004;

const BLACK: [u8; 4] = [12, 12, 12, 255];
const WHITE: [u8; 4] = [245, 245, 245, 255];

/// Append the requested livery overlay to an imported car visual.
pub fn apply_livery(visual: &mut CarVisual, livery: &str) -> Result<()> {
    match livery {
        "drift" => apply_drift_livery(visual),
        other => bail!("unsupported livery {other:?}; expected \"drift\""),
    }
}

fn apply_drift_livery(visual: &mut CarVisual) -> Result<()> {
    if visual.meshes.iter().any(|mesh| mesh.name == "body_livery") {
        return Ok(());
    }

    let body_index = visual
        .meshes
        .iter()
        .position(|mesh| mesh.name == "body")
        .ok_or_else(|| anyhow::anyhow!("livery requires a body mesh"))?;
    let body = visual
        .mesh_buffers
        .get(body_index)
        .ok_or_else(|| anyhow::anyhow!("body mesh has no buffer"))?;
    let body_bounds = bounds(body);

    let rgba8 = generate_drift_texture();
    let texture_index = visual.textures.len() as u32;
    visual.textures.push(TextureRef {
        name: format!("drift_livery_{TEXTURE_WIDTH}x{TEXTURE_HEIGHT}"),
        mime: String::from("image/png"),
        hash: Sha256::digest(&rgba8).into(),
        width: TEXTURE_WIDTH,
        height: TEXTURE_HEIGHT,
        rgba8,
    });

    let material = visual.materials.len() as u16;
    visual.materials.push(MaterialRef {
        name: String::from("drift_livery"),
        base_color: [1.0, 1.0, 1.0, 0.999],
        metallic: 0.0,
        roughness: 0.45,
        base_color_texture: Some(texture_index),
        outline: false,
    });

    let livery = build_livery_mesh(body, &body_bounds);
    visual.meshes.push(MeshRef {
        name: String::from("body_livery"),
        vertex_offset: 0,
        vertex_count: livery.positions.len() as u32,
        index_offset: 0,
        index_count: livery.indices.len() as u32,
        material,
        bounds: body_bounds,
        lod: 0,
    });
    visual.mesh_buffers.push(livery);
    Ok(())
}

/// Red-dominant body colours that runtime paint may recolour. This mirrors the
/// renderer's paint classification so the overlay only covers painted panels,
/// not trim, glass or lights.
fn is_paint_color(color: [f32; 3]) -> bool {
    color[0] > 0.2 && color[0] > color[1] * 1.8 && color[0] > color[2] * 1.8
}

fn is_paint_triangle(source: &MeshBuffers, indices: [u32; 3]) -> bool {
    indices.into_iter().all(|index| {
        source
            .colors
            .get(index as usize)
            .is_some_and(|color| is_paint_color(*color))
    })
}

fn build_livery_mesh(source: &MeshBuffers, body_bounds: &Aabb) -> MeshBuffers {
    let mut output = MeshBuffers {
        positions: Vec::with_capacity(source.indices.len()),
        normals: Vec::with_capacity(source.indices.len()),
        uvs: Vec::with_capacity(source.indices.len()),
        colors: Vec::with_capacity(source.indices.len()),
        indices: Vec::with_capacity(source.indices.len()),
    };

    for triangle in 0..source.indices.len() / 3 {
        let [ia, ib, ic] = [
            source.indices[triangle * 3],
            source.indices[triangle * 3 + 1],
            source.indices[triangle * 3 + 2],
        ];
        if !is_paint_triangle(source, [ia, ib, ic]) {
            continue;
        }
        let Some(&pa) = source.positions.get(ia as usize) else {
            continue;
        };
        let Some(&pb) = source.positions.get(ib as usize) else {
            continue;
        };
        let Some(&pc) = source.positions.get(ic as usize) else {
            continue;
        };
        let a = Vec3::from_array(pa);
        let b = Vec3::from_array(pb);
        let c = Vec3::from_array(pc);
        let geometric = (b - a).cross(c - a).normalize_or_zero();

        let base = output.positions.len() as u32;
        for index in [ia, ib, ic] {
            let position = Vec3::from_array(source.positions[index as usize]);
            let normal = source
                .normals
                .get(index as usize)
                .copied()
                .map(Vec3::from_array)
                .unwrap_or(geometric);
            let normal = if normal.length_squared() > 0.0 {
                normal.normalize()
            } else {
                geometric
            };
            let lifted = position + normal * LIFT;
            output.positions.push(lifted.to_array());
            output.normals.push(normal.to_array());
            output.colors.push([1.0, 1.0, 1.0]);
            output.uvs.push(face_uv(geometric, position, body_bounds));
        }
        output
            .indices
            .extend_from_slice(&[base, base + 1, base + 2]);
    }

    output
}

fn face_uv(normal: Vec3, position: Vec3, body_bounds: &Aabb) -> [f32; 2] {
    let size = Vec3::from_array(body_bounds.max) - Vec3::from_array(body_bounds.min);
    let axes = size.max(Vec3::splat(1.0e-5));
    let local = (position - Vec3::from_array(body_bounds.min)) / axes;
    let nx = local.x.clamp(0.0, 1.0);
    let ny = local.y.clamp(0.0, 1.0);
    let nz = local.z.clamp(0.0, 1.0);

    let dominant = normal.abs();
    if dominant.y >= dominant.x && dominant.y >= dominant.z {
        // Hood, roof and boot: the left half of the atlas carries the stripes.
        [0.5 * nx, nz]
    } else if dominant.x >= dominant.z {
        // Both flanks sample the right half. Flip Z on the negative-X side so
        // the design reads left-to-right when viewed from outside either side.
        let across = if normal.x >= 0.0 { 1.0 - nz } else { nz };
        [0.5 + 0.5 * across, ny]
    } else {
        // Bumpers and tail panels stay on a transparent 8x8 corner.
        [4.0 / TEXTURE_WIDTH as f32, 4.0 / TEXTURE_HEIGHT as f32]
    }
}

fn generate_drift_texture() -> Vec<u8> {
    let mut pixels = vec![0u8; (TEXTURE_WIDTH * TEXTURE_HEIGHT * 4) as usize];

    draw_stripes(&mut pixels);
    draw_side_design(&mut pixels);

    pixels
}

fn draw_stripes(pixels: &mut [u8]) {
    let half = TEXTURE_WIDTH / 2;
    for &start_ratio in &[0.28f32, 0.56f32] {
        let start = (half as f32 * start_ratio).round() as u32;
        let width = 58;
        fill_rect(pixels, start, 0, width, TEXTURE_HEIGHT, BLACK);
        // Thin white pinstripe inside each bold black band.
        fill_rect(pixels, start + width / 2 - 2, 0, 4, TEXTURE_HEIGHT, WHITE);
    }
}

fn draw_side_design(pixels: &mut [u8]) {
    let left = TEXTURE_WIDTH / 2;
    let strip_top = TEXTURE_HEIGHT - 54;

    let cell = 16;
    let mut y = strip_top;
    let mut row = 0;
    while y < TEXTURE_HEIGHT {
        let mut x = left;
        let mut column = 0;
        while x < TEXTURE_WIDTH {
            let color = if (row + column) & 1 == 0 {
                BLACK
            } else {
                WHITE
            };
            fill_rect(
                pixels,
                x,
                y,
                cell.min(TEXTURE_WIDTH - x),
                cell.min(TEXTURE_HEIGHT - y),
                color,
            );
            x += cell;
            column += 1;
        }
        y += cell;
        row += 1;
    }

    let text = "DRIFT";
    let scale = 10u32;
    let spacing = scale;
    let glyph_width = 5 * scale;
    let text_width = text.len() as u32 * glyph_width + (text.len() as u32 - 1) * spacing;
    let start_x = left + (left - text_width) / 2;
    let start_y = 126i32;

    // Black outline first, then the white face on top.
    for (dx, dy) in [
        (-3i32, -3i32),
        (0, -3),
        (3, -3),
        (-3, 0),
        (3, 0),
        (-3, 3),
        (0, 3),
        (3, 3),
    ] {
        draw_text(
            pixels,
            text,
            start_x as i32 + dx,
            start_y + dy,
            scale,
            spacing,
            BLACK,
        );
    }
    draw_text(pixels, text, start_x as i32, start_y, scale, spacing, WHITE);

    // Simple roundel with a blocky "7" on the right of the text.
    let cx = left as f32 + 450.0;
    let cy = 190.0;
    fill_circle(pixels, cx, cy, 42.0, BLACK);
    fill_circle(pixels, cx, cy, 34.0, WHITE);
    fill_rect(pixels, cx as u32 - 14, cy as u32 - 20, 30, 7, BLACK);
    fill_rect(pixels, cx as u32 + 9, cy as u32 - 16, 7, 22, BLACK);
    fill_rect(pixels, cx as u32 - 4, cy as u32 + 2, 20, 7, BLACK);
    fill_rect(pixels, cx as u32 - 14, cy as u32 + 8, 7, 16, BLACK);
}

fn draw_text(
    pixels: &mut [u8],
    text: &str,
    start_x: i32,
    start_y: i32,
    scale: u32,
    spacing: u32,
    color: [u8; 4],
) {
    let mut x = start_x;
    for ch in text.chars() {
        if let Some(rows) = glyph(ch) {
            for (row, bits) in rows.iter().enumerate() {
                for (col, bit) in bits.iter().enumerate() {
                    if *bit {
                        let px = x + (col as i32 * scale as i32);
                        let py = start_y + (row as i32 * scale as i32);
                        fill_rect_i(pixels, px, py, scale as i32, scale as i32, color);
                    }
                }
            }
        }
        x += (5 * scale + spacing) as i32;
    }
}

fn glyph(ch: char) -> Option<[[bool; 5]; 7]> {
    let rows: [[u8; 5]; 7] = match ch {
        'D' => [
            [1, 1, 1, 1, 0],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 1, 1, 1, 0],
        ],
        'R' => [
            [1, 1, 1, 1, 0],
            [1, 0, 0, 0, 1],
            [1, 0, 0, 0, 1],
            [1, 1, 1, 1, 0],
            [1, 0, 1, 0, 0],
            [1, 0, 0, 1, 0],
            [1, 0, 0, 0, 1],
        ],
        'I' => [
            [1, 1, 1, 1, 1],
            [0, 0, 1, 0, 0],
            [0, 0, 1, 0, 0],
            [0, 0, 1, 0, 0],
            [0, 0, 1, 0, 0],
            [0, 0, 1, 0, 0],
            [1, 1, 1, 1, 1],
        ],
        'F' => [
            [1, 1, 1, 1, 1],
            [1, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
            [1, 1, 1, 1, 0],
            [1, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
        ],
        'T' => [
            [1, 1, 1, 1, 1],
            [0, 0, 1, 0, 0],
            [0, 0, 1, 0, 0],
            [0, 0, 1, 0, 0],
            [0, 0, 1, 0, 0],
            [0, 0, 1, 0, 0],
            [0, 0, 1, 0, 0],
        ],
        _ => return None,
    };
    let mut output = [[false; 5]; 7];
    for (y, row) in rows.iter().enumerate() {
        for (x, value) in row.iter().enumerate() {
            output[y][x] = *value == 1;
        }
    }
    Some(output)
}

fn fill_rect(pixels: &mut [u8], x: u32, y: u32, width: u32, height: u32, color: [u8; 4]) {
    fill_rect_i(
        pixels,
        x as i32,
        y as i32,
        width as i32,
        height as i32,
        color,
    );
}

fn fill_rect_i(pixels: &mut [u8], x: i32, y: i32, width: i32, height: i32, color: [u8; 4]) {
    for py in y..y + height {
        for px in x..x + width {
            set_pixel(pixels, px, py, color);
        }
    }
}

fn fill_circle(pixels: &mut [u8], cx: f32, cy: f32, radius: f32, color: [u8; 4]) {
    let min_x = (cx - radius).floor().max(0.0) as i32;
    let max_x = (cx + radius).ceil().min(TEXTURE_WIDTH as f32 - 1.0) as i32;
    let min_y = (cy - radius).floor().max(0.0) as i32;
    let max_y = (cy + radius).ceil().min(TEXTURE_HEIGHT as f32 - 1.0) as i32;
    for py in min_y..=max_y {
        for px in min_x..=max_x {
            let dx = px as f32 + 0.5 - cx;
            let dy = py as f32 + 0.5 - cy;
            if dx * dx + dy * dy <= radius * radius {
                set_pixel(pixels, px, py, color);
            }
        }
    }
}

fn set_pixel(pixels: &mut [u8], x: i32, y: i32, color: [u8; 4]) {
    if x < 0 || y < 0 || x >= TEXTURE_WIDTH as i32 || y >= TEXTURE_HEIGHT as i32 {
        return;
    }
    let index = ((y as u32 * TEXTURE_WIDTH + x as u32) * 4) as usize;
    pixels[index..index + 4].copy_from_slice(&color);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn triangle_mesh(colors: [[f32; 3]; 9]) -> MeshBuffers {
        MeshBuffers {
            positions: vec![
                [0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0],
                [0.0, 1.0, 0.0],
                [2.0, 0.0, 0.0],
                [3.0, 0.0, 0.0],
                [2.0, 1.0, 0.0],
                [4.0, 0.0, 0.0],
                [5.0, 0.0, 0.0],
                [4.0, 1.0, 0.0],
            ],
            normals: vec![[0.0, 0.0, 1.0]; 9],
            uvs: vec![[0.0, 0.0]; 9],
            colors: colors.to_vec(),
            indices: vec![0, 1, 2, 3, 4, 5, 6, 7, 8],
        }
    }

    #[test]
    fn livery_mesh_keeps_only_painted_triangles() {
        let paint = [0.7, 0.1, 0.1];
        let trim = [0.05, 0.05, 0.05];
        let glass = [0.1, 0.4, 0.8];
        let source = triangle_mesh([paint, paint, paint, trim, trim, trim, glass, glass, glass]);
        let body_bounds = bounds(&source);

        let livery = build_livery_mesh(&source, &body_bounds);

        assert_eq!(
            livery.indices,
            vec![0, 1, 2],
            "only the painted triangle should be duplicated into the overlay"
        );
        assert_eq!(livery.positions.len(), 3);
        assert!(
            livery.colors.iter().all(|color| *color == [1.0, 1.0, 1.0]),
            "the overlay keeps white vertex colours"
        );
        assert!(
            livery
                .positions
                .iter()
                .all(|position| (position[2] - LIFT).abs() < 1.0e-6),
            "overlay positions are lifted along the body normal"
        );
    }

    #[test]
    fn paint_predicate_matches_renderer_rule() {
        assert!(is_paint_color([0.7, 0.1, 0.1]));
        assert!(!is_paint_color([0.2, 0.1, 0.1]), "too dark to be paint");
        assert!(!is_paint_color([0.7, 0.4, 0.1]), "orange trim is not paint");
        assert!(!is_paint_color([0.7, 0.1, 0.4]), "purple trim is not paint");
    }
}
