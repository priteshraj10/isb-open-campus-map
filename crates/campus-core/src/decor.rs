//! Rule-based scenery placed as instances: street lamps, benches, rooftop solar arrays and
//! plant, parked cars, Deccan granite boulders. Everything here is generated, not mapped.

use crate::geom::{extent, from_axes, principal_axis, Poly, P2};
use crate::site::Site;

pub const LAMP: u8 = 0;
pub const BENCH: u8 = 1;
pub const SOLAR: u8 = 2;
pub const PARKED_CAR: u8 = 3;
pub const BOULDER: u8 = 4;
pub const ROOF_UNIT: u8 = 5;
pub const POI_PIN: u8 = 6;

/// One instance: kind, position, rotation about +Y, scale.
#[derive(Clone, Copy, Debug)]
pub struct Item {
    pub kind: u8,
    pub pos: [f32; 3],
    pub rot: f32,
    pub scale: [f32; 3],
}

pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn yaw(dx: f64, dz: f64) -> f32 {
    dx.atan2(dz) as f32
}

/// Lamps and benches along campus roads and paths.
pub fn street_furniture(
    site: &Site,
    roads: &[(Vec<P2>, f64, u8)],
    rng: &mut Rng,
    out: &mut Vec<Item>,
) {
    for (line, w, net) in roads {
        let (spacing, kind) = match *net {
            crate::style::NET_WALK => (38.0, BENCH),
            _ => (30.0, LAMP),
        };
        let mut acc = rng.next() * spacing;
        for s in line.windows(2) {
            let (a, b) = (s[0], s[1]);
            let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
            let l = (dx * dx + dz * dz).sqrt();
            if l < 1.0 {
                continue;
            }
            let (nx, nz) = (-dz / l, dx / l);
            while acc < l {
                let t = acc / l;
                let side = if (acc as i64 / 7) % 2 == 0 { 1.0 } else { -1.0 };
                let off = w / 2.0 + if kind == LAMP { 1.1 } else { 1.4 };
                let p = [
                    a[0] + dx * t + nx * off * side,
                    a[1] + dz * t + nz * off * side,
                ];
                if site.in_campus(p)
                    && !site.in_building(p, 1.0)
                    && !site.in_blocker(p)
                    && site.road_clearance(p) > 0.4
                {
                    let r = yaw(dx, dz)
                        + if side > 0.0 {
                            std::f32::consts::FRAC_PI_2
                        } else {
                            -std::f32::consts::FRAC_PI_2
                        };
                    out.push(Item {
                        kind,
                        pos: [p[0] as f32, 0.0, p[1] as f32],
                        rot: r,
                        scale: [1.0, 1.0, 1.0],
                    });
                }
                acc += spacing * (0.85 + rng.next() * 0.3);
            }
            acc -= l;
        }
    }
}

/// Rows of solar panels and a few plant boxes on large flat roofs (as seen across the campus).
pub fn rooftops(roof: &Poly, height: f32, inside: bool, rng: &mut Rng, out: &mut Vec<Item>) {
    let area = roof.area();
    if !inside || area < 250.0 {
        return;
    }
    let u = principal_axis(&roof.outer);
    let e = extent(&roof.outer, u);
    let (row_w, row_gap, seg) = (2.2, 1.6, 4.4);
    let y = height + 0.05;
    let mut b = e[2] + 2.2;
    while b < e[3] - 2.2 {
        let mut a = e[0] + 2.2;
        while a < e[1] - 2.2 {
            let p = from_axes(u, a + seg / 2.0, b + row_w / 2.0);
            let corners = [
                from_axes(u, a, b),
                from_axes(u, a + seg, b),
                from_axes(u, a, b + row_w),
                from_axes(u, a + seg, b + row_w),
            ];
            if corners.iter().all(|c| roof.contains(*c)) && rng.next() < 0.5 {
                out.push(Item {
                    kind: SOLAR,
                    pos: [p[0] as f32, y, p[1] as f32],
                    rot: yaw(u[0], u[1]),
                    scale: [seg as f32 * 0.96, 1.0, row_w as f32],
                });
            }
            a += seg;
        }
        b += row_w + row_gap * 2.2;
    }
    // A couple of AC / plant boxes near the roof edges
    let n = ((area / 900.0) as usize).clamp(1, 6);
    for _ in 0..n {
        let p = from_axes(
            u,
            e[0] + 1.6 + rng.next() * (e[1] - e[0] - 3.2),
            e[2] + 1.4 + rng.next() * (e[3] - e[2] - 2.8),
        );
        if roof.contains(p) {
            let s = 1.2 + rng.next() as f32 * 1.4;
            out.push(Item {
                kind: ROOF_UNIT,
                pos: [p[0] as f32, y, p[1] as f32],
                rot: yaw(u[0], u[1]),
                scale: [s, 1.0 + s * 0.4, s * 0.8],
            });
        }
    }
}

/// Parked cars filling a parking area in rows along its main axis.
pub fn parking(lot: &Poly, rng: &mut Rng, out: &mut Vec<Item>) {
    let u = principal_axis(&lot.outer);
    let e = extent(&lot.outer, u);
    let (bay_w, bay_l, aisle) = (2.6, 5.2, 6.0);
    let mut b = e[2] + 0.4;
    let mut row = 0;
    while b + bay_l < e[3] {
        let mut a = e[0] + 0.5;
        while a + bay_w < e[1] {
            let c = from_axes(u, a + bay_w / 2.0, b + bay_l / 2.0);
            let ok = [from_axes(u, a, b), from_axes(u, a + bay_w, b + bay_l)]
                .iter()
                .all(|q| lot.contains(*q))
                && lot.contains(c);
            if ok && rng.next() < 0.68 {
                let flip = if row % 2 == 0 {
                    0.0
                } else {
                    std::f32::consts::PI
                };
                out.push(Item {
                    kind: PARKED_CAR,
                    pos: [c[0] as f32, 0.1, c[1] as f32],
                    rot: yaw(-u[1], u[0]) + flip,
                    scale: [1.0, 1.0, 1.0],
                });
            }
            a += bay_w;
        }
        b += bay_l + if row % 2 == 0 { 0.2 } else { aisle };
        row += 1;
    }
}

/// Granite boulder clusters — the Deccan plateau's signature, common across Gachibowli.
pub fn boulders(site: &Site, areas: &[(Poly, f64)], rng: &mut Rng, out: &mut Vec<Item>) {
    for (poly, per_1000) in areas {
        let n = (poly.area() / 1000.0 * per_1000) as usize;
        let bb = poly.bbox();
        let mut placed = 0;
        let mut tries = 0;
        while placed < n && tries < n * 8 + 8 {
            tries += 1;
            let c = [
                bb[0] + rng.next() * (bb[2] - bb[0]),
                bb[1] + rng.next() * (bb[3] - bb[1]),
            ];
            if !poly.contains(c) || !site.free(c, 4.0) {
                continue;
            }
            let k = 1 + (rng.next() * 3.0) as usize;
            for j in 0..k {
                let s = (if j == 0 { 2.2 } else { 1.0 }) + rng.next() * 2.4;
                let p = [
                    c[0] + (rng.next() - 0.5) * s * 1.6,
                    c[1] + (rng.next() - 0.5) * s * 1.6,
                ];
                let y = if j > 0 && rng.next() < 0.35 {
                    s as f32 * 0.6
                } else {
                    -(s as f32) * 0.18
                };
                out.push(Item {
                    kind: BOULDER,
                    pos: [p[0] as f32, y, p[1] as f32],
                    rot: (rng.next() * 6.283) as f32,
                    scale: [
                        s as f32 * (0.9 + rng.next() as f32 * 0.4),
                        s as f32 * (0.6 + rng.next() as f32 * 0.3),
                        s as f32,
                    ],
                });
            }
            placed += 1;
        }
    }
}

/// White line markings for a pitch: outline inset 1 m plus a centre line across the short axis.
pub fn court_lines(lot: &Poly) -> Vec<Vec<P2>> {
    let u = principal_axis(&lot.outer);
    let e = extent(&lot.outer, u);
    let i = 1.0;
    let (a0, a1, b0, b1) = (e[0] + i, e[1] - i, e[2] + i, e[3] - i);
    if a1 - a0 < 4.0 || b1 - b0 < 3.0 {
        return vec![];
    }
    let p = |a, b| from_axes(u, a, b);
    let mid = (a0 + a1) / 2.0;
    vec![
        vec![p(a0, b0), p(a1, b0), p(a1, b1), p(a0, b1), p(a0, b0)],
        vec![p(mid, b0), p(mid, b1)],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(s: f64) -> Poly {
        Poly::new(vec![[0.0, 0.0], [s, 0.0], [s, s], [0.0, s]], vec![]).unwrap()
    }

    #[test]
    fn solar_rows_stay_on_roof() {
        let roof = square(40.0);
        let mut out = vec![];
        rooftops(&roof, 12.0, true, &mut Rng(1), &mut out);
        let panels: Vec<_> = out.iter().filter(|i| i.kind == SOLAR).collect();
        assert!(panels.len() > 20);
        assert!(panels.iter().all(|i| i.pos[0] > 0.0
            && i.pos[0] < 40.0
            && i.pos[2] > 0.0
            && i.pos[2] < 40.0
            && i.pos[1] > 12.0));
    }

    #[test]
    fn small_or_outside_roofs_get_nothing() {
        let mut out = vec![];
        rooftops(&square(10.0), 6.0, true, &mut Rng(1), &mut out);
        rooftops(&square(40.0), 6.0, false, &mut Rng(1), &mut out);
        assert!(out.is_empty());
    }

    #[test]
    fn parking_fills_rows() {
        let mut out = vec![];
        parking(&square(30.0), &mut Rng(3), &mut out);
        assert!(out.len() > 10 && out.iter().all(|i| i.kind == PARKED_CAR));
    }

    #[test]
    fn court_has_outline_and_centre() {
        let l = court_lines(&square(20.0));
        assert_eq!(l.len(), 2);
        assert_eq!(l[0].len(), 5);
    }
}
