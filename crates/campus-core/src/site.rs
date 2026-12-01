//! Spatial index of things that block placement (buildings, roads, water, pitches…).

use crate::geom::{bbox, seg_dist, Poly, P2};

pub struct Grid {
    b: [f64; 4],
    cell: f64,
    nx: usize,
    nz: usize,
    polys: Vec<Vec<u32>>,
    segs: Vec<Vec<u32>>,
    areas: Vec<Vec<u32>>,
}

impl Grid {
    fn new(b: [f64; 4], cell: f64) -> Self {
        let nx = (((b[2] - b[0]) / cell).ceil() as usize).max(1);
        let nz = (((b[3] - b[1]) / cell).ceil() as usize).max(1);
        Grid {
            b,
            cell,
            nx,
            nz,
            polys: vec![Vec::new(); nx * nz],
            segs: vec![Vec::new(); nx * nz],
            areas: vec![Vec::new(); nx * nz],
        }
    }
    fn cells(&self, bb: [f64; 4]) -> impl Iterator<Item = usize> + '_ {
        let c =
            |v: f64, o: f64, n: usize| (((v - o) / self.cell).floor().max(0.0) as usize).min(n - 1);
        let (x0, x1) = (c(bb[0], self.b[0], self.nx), c(bb[2], self.b[0], self.nx));
        let (z0, z1) = (c(bb[1], self.b[1], self.nz), c(bb[3], self.b[1], self.nz));
        (z0..=z1).flat_map(move |z| (x0..=x1).map(move |x| z * self.nx + x))
    }
    fn cell(&self, p: P2) -> Option<usize> {
        if p[0] < self.b[0] || p[1] < self.b[1] || p[0] >= self.b[2] || p[1] >= self.b[3] {
            return None;
        }
        let x = ((p[0] - self.b[0]) / self.cell) as usize;
        let z = ((p[1] - self.b[1]) / self.cell) as usize;
        Some(z.min(self.nz - 1) * self.nx + x.min(self.nx - 1))
    }
}

pub struct Site {
    pub world: [f64; 4],
    pub boundary: Vec<Poly>,
    pub buildings: Vec<Poly>,
    pub segs: Vec<(P2, P2, f64)>,
    pub blockers: Vec<Poly>,
    grid: Grid,
}

impl Site {
    pub fn new(
        world: [f64; 4],
        boundary: Vec<Poly>,
        buildings: Vec<Poly>,
        roads: &[(Vec<P2>, f64)],
        blockers: Vec<Poly>,
    ) -> Site {
        let mut grid = Grid::new(world, 16.0);
        for (i, p) in buildings.iter().enumerate() {
            let bb = p.bbox();
            for c in grid
                .cells([bb[0] - 2.0, bb[1] - 2.0, bb[2] + 2.0, bb[3] + 2.0])
                .collect::<Vec<_>>()
            {
                grid.polys[c].push(i as u32);
            }
        }
        let mut segs = Vec::new();
        for (line, w) in roads {
            for s in line.windows(2) {
                let i = segs.len() as u32;
                segs.push((s[0], s[1], *w));
                let bb = bbox(s);
                let pad = w / 2.0 + 4.0;
                for c in grid
                    .cells([bb[0] - pad, bb[1] - pad, bb[2] + pad, bb[3] + pad])
                    .collect::<Vec<_>>()
                {
                    grid.segs[c].push(i);
                }
            }
        }
        for (i, p) in blockers.iter().enumerate() {
            let bb = p.bbox();
            for c in grid.cells(bb).collect::<Vec<_>>() {
                grid.areas[c].push(i as u32);
            }
        }
        Site {
            world,
            boundary,
            buildings,
            segs,
            blockers,
            grid,
        }
    }

    pub fn in_campus(&self, p: P2) -> bool {
        self.boundary.is_empty() || self.boundary.iter().any(|q| q.contains(p))
    }

    /// Distance from `p` to the nearest road edge (negative = on the road). `f64::MAX` if none nearby.
    pub fn road_clearance(&self, p: P2) -> f64 {
        let Some(c) = self.grid.cell(p) else {
            return f64::MAX;
        };
        self.grid.segs[c]
            .iter()
            .map(|&i| {
                let (a, b, w) = self.segs[i as usize];
                seg_dist(p, a, b) - w / 2.0
            })
            .fold(f64::MAX, f64::min)
    }

    pub fn in_building(&self, p: P2, margin: f64) -> bool {
        let Some(c) = self.grid.cell(p) else {
            return true;
        };
        self.grid.polys[c].iter().any(|&i| {
            let q = &self.buildings[i as usize];
            let bb = q.bbox();
            p[0] > bb[0] - margin
                && p[0] < bb[2] + margin
                && p[1] > bb[1] - margin
                && p[1] < bb[3] + margin
                && (q.contains(p)
                    || (margin > 0.0
                        && q.outer
                            .iter()
                            .zip(q.outer.iter().cycle().skip(1))
                            .any(|(a, b)| seg_dist(p, *a, *b) < margin)))
        })
    }

    pub fn in_blocker(&self, p: P2) -> bool {
        let Some(c) = self.grid.cell(p) else {
            return true;
        };
        self.grid.areas[c]
            .iter()
            .any(|&i| self.blockers[i as usize].contains(p))
    }

    /// Free ground: not in a building (with margin), off roads by `clearance`, not on water/pitches.
    pub fn free(&self, p: P2, clearance: f64) -> bool {
        self.grid.cell(p).is_some()
            && !self.in_building(p, 2.0)
            && self.road_clearance(p) > clearance
            && !self.in_blocker(p)
    }
}
