//! 2D polygon helpers (x east, z south, metres) and an indexed mesh builder.

pub type P2 = [f64; 2];

#[derive(Clone, Debug, Default)]
pub struct Poly {
    pub outer: Vec<P2>,
    pub holes: Vec<Vec<P2>>,
}

/// Signed area with north-up orientation (positive = counter-clockwise seen from above).
pub fn signed_area(r: &[P2]) -> f64 {
    let n = r.len();
    let mut a = 0.0;
    for i in 0..n {
        let p = r[i];
        let q = r[(i + 1) % n];
        a += p[0] * (-q[1]) - q[0] * (-p[1]);
    }
    a * 0.5
}

pub fn normalize_ring(mut r: Vec<P2>, ccw: bool) -> Vec<P2> {
    if r.len() > 1 && r.first() == r.last() {
        r.pop();
    }
    r.dedup();
    if (signed_area(&r) > 0.0) != ccw {
        r.reverse();
    }
    r
}

impl Poly {
    pub fn new(outer: Vec<P2>, holes: Vec<Vec<P2>>) -> Option<Poly> {
        let outer = normalize_ring(outer, true);
        if outer.len() < 3 || signed_area(&outer).abs() < 0.5 {
            return None;
        }
        let holes = holes
            .into_iter()
            .map(|h| normalize_ring(h, false))
            .filter(|h| h.len() >= 3)
            .collect();
        Some(Poly { outer, holes })
    }
    pub fn area(&self) -> f64 {
        signed_area(&self.outer) - self.holes.iter().map(|h| signed_area(h).abs()).sum::<f64>()
    }
    pub fn bbox(&self) -> [f64; 4] {
        bbox(&self.outer)
    }
    pub fn contains(&self, p: P2) -> bool {
        let mut inside = ring_contains(&self.outer, p);
        for h in &self.holes {
            if ring_contains(h, p) {
                inside = !inside;
            }
        }
        inside
    }
    /// Area-weighted centroid of the outer ring.
    pub fn centroid(&self) -> P2 {
        let r = &self.outer;
        let (mut cx, mut cz, mut a) = (0.0, 0.0, 0.0);
        for i in 0..r.len() {
            let p = r[i];
            let q = r[(i + 1) % r.len()];
            let c = p[0] * q[1] - q[0] * p[1];
            cx += (p[0] + q[0]) * c;
            cz += (p[1] + q[1]) * c;
            a += c;
        }
        if a.abs() < 1e-9 {
            let b = self.bbox();
            return [(b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0];
        }
        [cx / (3.0 * a), cz / (3.0 * a)]
    }
}

pub fn bbox(r: &[P2]) -> [f64; 4] {
    let mut b = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    for p in r {
        b[0] = b[0].min(p[0]);
        b[1] = b[1].min(p[1]);
        b[2] = b[2].max(p[0]);
        b[3] = b[3].max(p[1]);
    }
    b
}

pub fn ring_contains(r: &[P2], p: P2) -> bool {
    let mut c = false;
    let n = r.len();
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (r[i], r[j]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            c = !c;
        }
        j = i;
    }
    c
}

pub fn seg_dist(p: P2, a: P2, b: P2) -> f64 {
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let l2 = dx * dx + dz * dz;
    let t = if l2 < 1e-12 {
        0.0
    } else {
        (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / l2).clamp(0.0, 1.0)
    };
    let (x, z) = (a[0] + t * dx - p[0], a[1] + t * dz - p[1]);
    (x * x + z * z).sqrt()
}

/// Join open way segments (multipolygon members) into closed rings.
pub fn assemble_rings(mut segs: Vec<Vec<P2>>) -> Vec<Vec<P2>> {
    let close = |a: P2, b: P2| (a[0] - b[0]).abs() < 0.05 && (a[1] - b[1]).abs() < 0.05;
    let mut rings = Vec::new();
    segs.retain(|s| s.len() >= 2);
    while let Some(mut cur) = segs.pop() {
        loop {
            if cur.len() > 2 && close(cur[0], *cur.last().unwrap()) {
                rings.push(cur);
                break;
            }
            let end = *cur.last().unwrap();
            let pos = segs
                .iter()
                .position(|s| close(s[0], end) || close(*s.last().unwrap(), end));
            match pos {
                Some(i) => {
                    let mut s = segs.swap_remove(i);
                    if !close(s[0], end) {
                        s.reverse();
                    }
                    cur.extend(s.into_iter().skip(1));
                }
                None => break, // unclosed; drop
            }
        }
    }
    rings
}

#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub pos: Vec<f32>,
    pub nrm: Vec<f32>,
    pub col: Vec<f32>,
    pub uv: Vec<f32>,
    pub idx: Vec<u32>,
}

impl Mesh {
    pub fn vcount(&self) -> u32 {
        (self.pos.len() / 3) as u32
    }
    pub fn v(&mut self, p: [f32; 3], n: [f32; 3], c: [f32; 3], uv: [f32; 2]) -> u32 {
        let i = self.vcount();
        self.pos.extend_from_slice(&p);
        self.nrm.extend_from_slice(&n);
        self.col.extend_from_slice(&c);
        self.uv.extend_from_slice(&uv);
        i
    }
    fn p(&self, i: u32) -> [f32; 3] {
        let k = i as usize * 3;
        [self.pos[k], self.pos[k + 1], self.pos[k + 2]]
    }
    /// Push a triangle, flipping winding so its face normal agrees with `want`.
    pub fn tri(&mut self, a: u32, b: u32, c: u32, want: [f32; 3]) {
        let (pa, pb, pc) = (self.p(a), self.p(b), self.p(c));
        let u = [pb[0] - pa[0], pb[1] - pa[1], pb[2] - pa[2]];
        let w = [pc[0] - pa[0], pc[1] - pa[1], pc[2] - pa[2]];
        let n = [
            u[1] * w[2] - u[2] * w[1],
            u[2] * w[0] - u[0] * w[2],
            u[0] * w[1] - u[1] * w[0],
        ];
        if n[0] * want[0] + n[1] * want[1] + n[2] * want[2] >= 0.0 {
            self.idx.extend_from_slice(&[a, b, c]);
        } else {
            self.idx.extend_from_slice(&[a, c, b]);
        }
    }

    /// Horizontal polygon (with holes) at height `y`, facing up.
    pub fn flat(&mut self, poly: &Poly, y: f32, c: [f32; 3], uv_flag: f32) -> bool {
        self.flat_dir(poly, y, c, uv_flag, 1.0)
    }

    /// Horizontal polygon facing up (`dir` = 1) or down (`dir` = -1).
    pub fn flat_dir(&mut self, poly: &Poly, y: f32, c: [f32; 3], uv_flag: f32, dir: f32) -> bool {
        let mut data: Vec<f64> = Vec::new();
        let mut holes = Vec::new();
        let mut all: Vec<P2> = Vec::new();
        for p in &poly.outer {
            data.extend_from_slice(p);
            all.push(*p);
        }
        for h in &poly.holes {
            holes.push(all.len());
            for p in h {
                data.extend_from_slice(p);
                all.push(*p);
            }
        }
        let tris = match earcutr::earcut(&data, &holes, 2) {
            Ok(t) if !t.is_empty() => t,
            _ => return false,
        };
        let base = self.vcount();
        for p in &all {
            self.v(
                [p[0] as f32, y, p[1] as f32],
                [0.0, dir, 0.0],
                c,
                [uv_flag, uv_flag],
            );
        }
        for t in tris.chunks_exact(3) {
            self.tri(
                base + t[0] as u32,
                base + t[1] as u32,
                base + t[2] as u32,
                [0.0, dir, 0.0],
            );
        }
        true
    }

    /// Vertical walls for a ring from y0 to y1. UVs carry metres along the wall and height,
    /// which the viewer's shader turns into window rows.
    pub fn walls(&mut self, ring: &[P2], y0: f32, y1: f32, c: [f32; 3]) {
        self.walls_uv(ring, y0, y1, c, false)
    }

    /// Walls without the window pattern (parapets, drums' upper rims).
    pub fn walls_flagged(&mut self, ring: &[P2], y0: f32, y1: f32, c: [f32; 3]) {
        self.walls_uv(ring, y0, y1, c, true)
    }

    fn walls_uv(&mut self, ring: &[P2], y0: f32, y1: f32, c: [f32; 3], plain: bool) {
        let n = ring.len();
        let mut u = 0.0f32;
        for i in 0..n {
            let a = ring[i];
            let b = ring[(i + 1) % n];
            let (dx, dz) = ((b[0] - a[0]) as f32, (b[1] - a[1]) as f32);
            let len = (dx * dx + dz * dz).sqrt();
            if len < 0.01 {
                continue;
            }
            let nn = [-dz / len, 0.0, dx / len];
            let (ax, az, bx, bz) = (a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32);
            let uv = |uu: f32, vv: f32| if plain { [-2.0, -2.0] } else { [uu, vv] };
            let i0 = self.v([ax, y0, az], nn, c, uv(u, y0));
            let i1 = self.v([bx, y0, bz], nn, c, uv(u + len, y0));
            let i2 = self.v([bx, y1, bz], nn, c, uv(u + len, y1));
            let i3 = self.v([ax, y1, az], nn, c, uv(u, y1));
            self.tri(i0, i1, i2, nn);
            self.tri(i0, i2, i3, nn);
            u += len;
        }
    }

    /// A flat ribbon along a polyline with round joints, at height `y`.
    pub fn ribbon(&mut self, line: &[P2], w: f32, y: f32, c: [f32; 3]) {
        let up = [0.0, 1.0, 0.0];
        let h = (w / 2.0) as f64;
        for s in line.windows(2) {
            let (a, b) = (s[0], s[1]);
            let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
            let len = (dx * dx + dz * dz).sqrt();
            if len < 1e-3 {
                continue;
            }
            let (ox, oz) = (-dz / len * h, dx / len * h);
            let q = [
                [a[0] + ox, a[1] + oz],
                [b[0] + ox, b[1] + oz],
                [b[0] - ox, b[1] - oz],
                [a[0] - ox, a[1] - oz],
            ];
            let ids: Vec<u32> = q
                .iter()
                .map(|p| self.v([p[0] as f32, y, p[1] as f32], up, c, [-1.0, -1.0]))
                .collect();
            self.tri(ids[0], ids[1], ids[2], up);
            self.tri(ids[0], ids[2], ids[3], up);
        }
        if w >= 3.0 {
            for p in line.iter().skip(1).take(line.len().saturating_sub(2)) {
                self.disc(*p, h, y, c, 8);
            }
        }
    }

    pub fn disc(&mut self, p: P2, r: f64, y: f32, c: [f32; 3], seg: usize) {
        let up = [0.0, 1.0, 0.0];
        let ctr = self.v([p[0] as f32, y, p[1] as f32], up, c, [-1.0, -1.0]);
        let first = self.vcount();
        for i in 0..seg {
            let t = i as f64 / seg as f64 * std::f64::consts::TAU;
            self.v(
                [(p[0] + r * t.cos()) as f32, y, (p[1] + r * t.sin()) as f32],
                up,
                c,
                [-1.0, -1.0],
            );
        }
        for i in 0..seg as u32 {
            self.tri(ctr, first + i, first + (i + 1) % seg as u32, up);
        }
    }
}

/// Andrew's monotone chain convex hull.
pub fn convex_hull(mut p: Vec<P2>) -> Vec<P2> {
    p.sort_by(|a, b| {
        a[0].partial_cmp(&b[0])
            .unwrap()
            .then(a[1].partial_cmp(&b[1]).unwrap())
    });
    p.dedup();
    if p.len() < 3 {
        return p;
    }
    let cross = |o: P2, a: P2, b: P2| (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0]);
    let mut lo: Vec<P2> = Vec::new();
    for &q in &p {
        while lo.len() >= 2 && cross(lo[lo.len() - 2], lo[lo.len() - 1], q) <= 0.0 {
            lo.pop();
        }
        lo.push(q);
    }
    let mut up: Vec<P2> = Vec::new();
    for &q in p.iter().rev() {
        while up.len() >= 2 && cross(up[up.len() - 2], up[up.len() - 1], q) <= 0.0 {
            up.pop();
        }
        up.push(q);
    }
    lo.pop();
    up.pop();
    lo.extend(up);
    lo
}

/// Unit direction of the longest edge of a ring (a good "main axis" for rectangles).
pub fn principal_axis(r: &[P2]) -> P2 {
    let mut best = (0.0, [1.0, 0.0]);
    for i in 0..r.len() {
        let (a, b) = (r[i], r[(i + 1) % r.len()]);
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let l = (dx * dx + dz * dz).sqrt();
        if l > best.0 {
            best = (l, [dx / l, dz / l]);
        }
    }
    best.1
}

/// Extent of a ring along axis `u` and its perpendicular: (min_u, max_u, min_v, max_v).
pub fn extent(r: &[P2], u: P2) -> [f64; 4] {
    let v = [-u[1], u[0]];
    let mut e = [f64::MAX, f64::MIN, f64::MAX, f64::MIN];
    for p in r {
        let a = p[0] * u[0] + p[1] * u[1];
        let b = p[0] * v[0] + p[1] * v[1];
        e[0] = e[0].min(a);
        e[1] = e[1].max(a);
        e[2] = e[2].min(b);
        e[3] = e[3].max(b);
    }
    e
}

/// Point from axis coordinates (a along `u`, b along its perpendicular).
pub fn from_axes(u: P2, a: f64, b: f64) -> P2 {
    [u[0] * a - u[1] * b, u[1] * a + u[0] * b]
}

pub fn circle(c: P2, r: f64, n: usize) -> Vec<P2> {
    (0..n)
        .map(|i| {
            let t = i as f64 / n as f64 * std::f64::consts::TAU;
            [c[0] + r * t.cos(), c[1] + r * t.sin()]
        })
        .collect()
}

impl Mesh {
    /// Hemispherical dome sitting at height `y0`, flattened to `h` tall.
    pub fn dome(
        &mut self,
        c: P2,
        r: f64,
        y0: f32,
        h: f32,
        col: [f32; 3],
        seg: usize,
        rings: usize,
    ) {
        let mut rows: Vec<Vec<u32>> = Vec::new();
        for j in 0..=rings {
            let phi = j as f64 / rings as f64 * std::f64::consts::FRAC_PI_2;
            let (rr, yy) = (r * phi.cos(), h as f64 * phi.sin());
            let mut row = Vec::new();
            for i in 0..seg {
                let t = i as f64 / seg as f64 * std::f64::consts::TAU;
                let (x, z) = (t.cos(), t.sin());
                let n = [
                    (x * phi.cos()) as f32,
                    (phi.sin() * (r / h as f64).min(3.0)) as f32,
                    (z * phi.cos()) as f32,
                ];
                let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                row.push(self.v(
                    [
                        (c[0] + rr * x) as f32,
                        y0 + yy as f32,
                        (c[1] + rr * z) as f32,
                    ],
                    [n[0] / l, n[1] / l, n[2] / l],
                    col,
                    [-2.0, -2.0],
                ));
            }
            rows.push(row);
        }
        for j in 0..rings {
            for i in 0..seg {
                let (a, b) = (rows[j][i], rows[j][(i + 1) % seg]);
                let (c2, d) = (rows[j + 1][i], rows[j + 1][(i + 1) % seg]);
                let p = self.pos_of(a);
                let out = [p[0] - c[0] as f32, 0.5, p[2] - c[1] as f32];
                self.tri(a, b, d, out);
                self.tri(a, d, c2, out);
            }
        }
    }

    pub fn pos_of(&self, i: u32) -> [f32; 3] {
        let k = i as usize * 3;
        [self.pos[k], self.pos[k + 1], self.pos[k + 2]]
    }
}
