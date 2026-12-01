//! Road and footpath network for moving traffic: OSM ways become a graph whose nodes
//! are polyline vertices. Ways that share an OSM node share the exact coordinate, so
//! snapping to a 25 cm grid joins them at intersections.

use crate::geom::P2;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug)]
pub struct Edge {
    pub a: u32,
    pub b: u32,
    /// `style::NET_*`
    pub class: u8,
    /// Carriageway width in metres (for lane offsets).
    pub width: f32,
}

#[derive(Default, Debug)]
pub struct Network {
    pub nodes: Vec<[f32; 2]>,
    pub edges: Vec<Edge>,
    index: HashMap<(i64, i64), u32>,
}

impl Network {
    fn node(&mut self, p: P2) -> u32 {
        let key = ((p[0] * 4.0).round() as i64, (p[1] * 4.0).round() as i64);
        if let Some(&i) = self.index.get(&key) {
            return i;
        }
        let i = self.nodes.len() as u32;
        self.nodes.push([p[0] as f32, p[1] as f32]);
        self.index.insert(key, i);
        i
    }

    /// Add a polyline. Segments longer than `max_seg` are split so agents can turn
    /// and so long straight roads still have intermediate nodes.
    pub fn add(&mut self, line: &[P2], class: u8, width: f64, keep: impl Fn(P2) -> bool) {
        let max_seg = 40.0;
        for s in line.windows(2) {
            let (a, b) = (s[0], s[1]);
            let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
            if !keep(mid) {
                continue;
            }
            let l = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
            if l < 0.3 {
                continue;
            }
            let n = (l / max_seg).ceil().max(1.0) as usize;
            let mut prev = self.node(a);
            for k in 1..=n {
                let t = k as f64 / n as f64;
                let p = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                let cur = self.node(p);
                if cur != prev {
                    self.edges.push(Edge {
                        a: prev,
                        b: cur,
                        class,
                        width: width as f32,
                    });
                }
                prev = cur;
            }
        }
    }

    /// Node degree per class mask, useful for tests and stats.
    pub fn degree(&self, node: u32) -> usize {
        self.edges
            .iter()
            .filter(|e| e.a == node || e.b == node)
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_vertices_join() {
        let mut n = Network::default();
        n.add(&[[0.0, 0.0], [10.0, 0.0]], 1, 6.0, |_| true);
        n.add(&[[10.0, 0.0], [10.0, 10.0]], 2, 2.0, |_| true);
        assert_eq!(n.nodes.len(), 3);
        assert_eq!(n.degree(1), 2);
    }

    #[test]
    fn long_segments_split() {
        let mut n = Network::default();
        n.add(&[[0.0, 0.0], [100.0, 0.0]], 1, 6.0, |_| true);
        assert_eq!(n.edges.len(), 3);
    }

    #[test]
    fn keep_filters_segments() {
        let mut n = Network::default();
        n.add(&[[0.0, 0.0], [10.0, 0.0], [20.0, 0.0]], 1, 6.0, |p| {
            p[0] < 10.0
        });
        assert_eq!(n.edges.len(), 1);
    }
}
