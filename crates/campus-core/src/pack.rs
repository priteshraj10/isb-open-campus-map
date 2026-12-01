//! Compact binary the viewer uploads straight to the GPU.
//!
//! Layout (little endian, every block padded to 4 bytes):
//! `"ISB2"`, u32 version (2), u32 layer count (3), then per layer (buildings, ground, roads):
//! u32 vertices, u32 indices, u32 flags (bit 0 = has uv);
//! i16 position ×3 (decimetres), i8 normal ×3 (×127), u8 colour ×3, [i16 uv ×2 (decimetres)], u32 index.
//! Then: u32 n + u16 building owner per building triangle;
//! u32 n + f32 ×6 per tree (x, y, z, scale, kind, tint);
//! u32 n + f32 ×8 per decor item (kind, x, y, z, rot, sx, sy, sz);
//! u32 n + f32 ×2 per network node; u32 n + u32 ×3 per edge (a, b, class << 16 | width_dm).

use crate::scene::Scene;

pub const MAGIC: &[u8; 4] = b"ISB2";
pub const VERSION: u32 = 2;

struct Out(Vec<u8>);
impl Out {
    fn pad(&mut self) {
        while self.0.len() % 4 != 0 {
            self.0.push(0);
        }
    }
    fn u32(&mut self, v: u32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn f32(&mut self, v: f32) {
        self.0.extend_from_slice(&v.to_le_bytes());
    }
    fn dm(&mut self, v: f32) {
        self.0
            .extend_from_slice(&((v * 10.0).round().clamp(-32767.0, 32767.0) as i16).to_le_bytes());
    }
}

pub fn pack(s: &Scene) -> Vec<u8> {
    let mut o = Out(Vec::with_capacity(4 << 20));
    o.0.extend_from_slice(MAGIC);
    o.u32(VERSION);
    o.u32(3);
    for (i, m) in [&s.buildings, &s.ground, &s.roads].into_iter().enumerate() {
        let has_uv = i == 0;
        o.u32(m.vcount());
        o.u32(m.idx.len() as u32);
        o.u32(has_uv as u32);
        m.pos.iter().for_each(|v| o.dm(*v));
        o.pad();
        o.0.extend(
            m.nrm
                .iter()
                .map(|v| ((v * 127.0).round().clamp(-127.0, 127.0) as i8) as u8),
        );
        o.pad();
        o.0.extend(
            m.col
                .iter()
                .map(|v| (v * 255.0).round().clamp(0.0, 255.0) as u8),
        );
        o.pad();
        if has_uv {
            m.uv.iter().for_each(|v| o.dm(*v));
            o.pad();
        }
        m.idx.iter().for_each(|v| o.u32(*v));
    }
    o.u32(s.tri_owner.len() as u32);
    for v in &s.tri_owner {
        o.0.extend_from_slice(&(*v as u16).to_le_bytes());
    }
    o.pad();
    o.u32((s.trees.len() / 6) as u32);
    s.trees.iter().for_each(|v| o.f32(*v));
    o.u32(s.decor.len() as u32);
    for d in &s.decor {
        for v in [
            d.kind as f32,
            d.pos[0],
            d.pos[1],
            d.pos[2],
            d.rot,
            d.scale[0],
            d.scale[1],
            d.scale[2],
        ] {
            o.f32(v);
        }
    }
    o.u32(s.network.nodes.len() as u32);
    for n in &s.network.nodes {
        o.f32(n[0]);
        o.f32(n[1]);
    }
    o.u32(s.network.edges.len() as u32);
    for e in &s.network.edges {
        o.u32(e.a);
        o.u32(e.b);
        o.u32(((e.class as u32) << 16) | ((e.width * 10.0).round() as u32 & 0xffff));
    }
    o.0
}
