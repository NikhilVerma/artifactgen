//! Plant parts as real geometry. No alpha cards: every edge is a mesh edge, so ray tracing and shadows get it right.
use super::leaf::slot_uv;
use crate::mesh::MeshData;
use crate::util::*;
use glam::{Quat, Vec2, Vec3};

pub struct Builder {
    pub m: MeshData,
    /// 1 full detail, lower for distance.
    pub detail: f32,
    /// Share of the parts that stay at this detail.
    pub share: f32,
    /// Canopy height and how fast light fades inside it.
    pub canopy: f32,
    pub shade: f32,
    /// How far a stem gives in full wind, as a share of its height. See `Species::give`.
    pub sway: f32,
    /// The stem or blade being built. Everything on it moves together.
    pub strand: f32,
    /// How much has been eaten from the edges, 0..1.
    pub bites: f32,
    pub cols: usize,
    /// Which of the sheets this part takes its look from.
    pub page: usize,
    pub pages: usize,
}
#[derive(Clone, Copy)]
pub struct Station {
    pub p: Vec3,
    pub along: Vec3,
    pub side: Vec3,
    /// Half width in metres.
    pub w: f32,
    /// Edge lift as a share of the half width.
    pub fold: f32,
    pub v: f32,
    /// Share of the slot width used here.
    pub u: f32,
    /// Left and right margins against the outline: growth is never even, and things bite.
    pub edge: (f32, f32),
    /// How ragged this end is, in metres.
    jag: f32,
}
/// How a leaflet has grown out of the plane. All are shares of its half width, except `teeth` and `notch`.
pub struct Leaflet {
    pub fold: f32,
    pub cup: f32,
    pub wave: f32,
    pub droop: f32,
    pub teeth: f32,
    pub notch: f32,
    /// Strength of the small dents and wrinkles.
    pub crumple: f32,
    /// Evenly spaced stations, for outlines with lobes.
    pub lobed: bool,
    /// Share of one side that has rotted away. The sign picks the side.
    pub torn: f32,
}
pub struct Blade {
    pub base: Vec3,
    pub turn: f32,
    /// Lean from upright at the base, radians.
    pub lean: f32,
    pub len: f32,
    pub width: f32,
    /// Weight over stiffness: 0 stands straight, 5 hangs over.
    pub flop: f32,
    pub curl: f32,
    pub twist: f32,
    /// How far the blade swings sideways on its way to the tip, radians.
    pub veer: f32,
    pub fold: f32,
    /// Where the blade has creased, if it has.
    pub kink: Option<f32>,
    pub slot: usize,
    pub stations: usize,
    /// Cut straight by a mower.
    pub cut: bool,
}

impl Builder {
    pub fn new(detail: f32, canopy: f32, shade: f32) -> Builder {
        Builder { m: MeshData::default(), detail, share: detail.sqrt(), canopy, shade, sway: 1.0, strand: 0.0, bites: 0.0, cols: super::leaf::LEAF_COLS, page: 0, pages: 1 }
    }
    /// Picks a sheet for the next part, so parts age apart.
    pub fn flip(&mut self, key: u32) {
        self.page = hash_u32(key ^ 0x9a6e) as usize % self.pages;
    }
    /// Starts a new stem: it and all it carries move as one.
    pub fn stand(&mut self, key: u32) {
        self.strand = (hash_u32(key ^ 0x57e3) % 64) as f32;
    }
    /// Keeps a stable share of the parts at lower detail, so levels match up.
    pub fn keep(&self, id: u32) -> bool {
        // The first part always stays, so a small clump never vanishes.
        id == 0 || unit(hash_u32(id ^ 0xd3)) < self.share * 1.0001
    }
    /// Kept parts grow a little to cover for the missing ones.
    pub fn fat(&self) -> f32 {
        self.share.powf(-0.64)
    }
    fn aux(&self, p: Vec3) -> Vec2 {
        let h = (p.y / self.canopy).clamp(0.0, 1.0);
        // Beer-Lambert: light fades with the leaf area above.
        // Rooted at the ground, a stem bends more and more towards its top. Above the crowd it goes on as a straight line.
        let (y, c) = (p.y.max(0.0), self.canopy.max(0.01));
        let reach = if y < c { y * y / c } else { 2.0 * y - c };
        Vec2::new(self.strand + (self.sway * reach).min(0.99), (-self.shade * 0.42 * (1.0 - h).powf(1.4)).exp())
    }
    pub(super) fn strip(&mut self, st: &[Station], slot: usize, half: usize, pointed: bool) {
        // Zero means only the two edges survive. A midrib needs a third vertex.
        let row = (half * 2 + 1).max(2);
        let first = self.m.pos.len() as u32;
        for (i, s) in st.iter().enumerate() {
            let tip = pointed && i + 1 == st.len();
            let n = s.side.cross(s.along).normalize_or(Vec3::Y);
            for k in 0..if tip { 1 } else { row } {
                let u = if tip { 0.0 } else if half == 0 { 2.0 * k as f32 - 1.0 } else { k as f32 / half as f32 - 1.0 };
                let u = u * if u < 0.0 { s.edge.0 } else { s.edge.1 };
                // A torn end is ragged: every strand let go at its own length.
                let rag = if s.jag > 0.0 { s.jag * (unit(hash3(k as i32, slot as i32, (s.p.x * 9e4) as i32, 77)) - 0.75) } else { 0.0 };
                let p = s.p + s.side * (s.w * u) + n * (s.fold * s.w * u.abs()) + s.along * rag;
                // Fold tilts each half towards the other; smooth over the midrib.
                let nn = (n - s.side * (s.fold * u.signum() * u.abs().min(1.0) * if half > 1 { 1.0 } else { 0.8 })).normalize();
                let t = (s.side - nn * s.side.dot(nn)).normalize_or(s.side);
                let w = if nn.cross(t).dot(s.along) > 0.0 { -1.0 } else { 1.0 };
                let a = self.aux(p);
                // A slot ends at 1.11. An edge that grew wider must not show the leaf next to it.
                self.m.push(p, nn, slot_uv(self.cols, (self.page, self.pages), slot, (u * s.u).clamp(-1.08, 1.08), s.v), t.extend(w), a);
            }
        }
        for i in 0..st.len().saturating_sub(1) as u32 {
            for k in 0..row as u32 - 1 {
                let a = first + i * row as u32 + k;
                let (b, c, d) = (a + 1, a + row as u32, a + row as u32 + 1);
                if pointed && i as usize + 2 == st.len() {
                    self.m.idx.extend([a, b, c]);
                } else {
                    self.m.idx.extend([a, b, d, a, d, c]);
                }
            }
        }
    }
    /// Petals stand packed in a head and light bounces between them, so each side is lit as part of the whole ball.
    /// Turns the sheet added since `v0`/`i0` into two sides whose normals lean towards `out`.
    pub fn plump(&mut self, v0: usize, i0: usize, out: Vec3, share: f32) {
        let m = &mut self.m;
        let n = (m.pos.len() - v0) as u32;
        for t in i0 / 3..m.idx.len() / 3 {
            let [a, b, c] = [m.idx[t * 3], m.idx[t * 3 + 1], m.idx[t * 3 + 2]];
            let [p, q, r] = [a, b, c].map(|i| m.pos[i as usize]);
            let up = m.nrm[a as usize] + m.nrm[b as usize] + m.nrm[c as usize];
            let (b, c) = if (q - p).cross(r - p).dot(up) >= 0.0 { (b, c) } else { (c, b) };
            m.idx[t * 3 + 1] = b;
            m.idx[t * 3 + 2] = c;
            m.idx.extend([a + n, c + n, b + n]);
        }
        for i in v0..v0 + n as usize {
            let (p, d, t) = (m.pos[i], m.nrm[i], m.tan[i]);
            let set = |d: Vec3| {
                let d = d.lerp(out, share).normalize_or(out);
                let x = t.truncate();
                (d, (x - d * x.dot(d)).normalize_or(basis(d).0))
            };
            let ((d1, t1), (d2, t2)) = (set(d), set(-d));
            (m.nrm[i], m.tan[i]) = (d1, t1.extend(t.w));
            let (uv, aux) = (m.uv[i], m.aux[i]);
            m.push(p - d * 0.00006, d2, uv, t2.extend(-t.w), aux);
        }
    }
    /// Keep the original spacing of the teeth where they are widest. On
    /// the three tallest fronds take the teeth almost to the tip.
    pub fn fern_leaflet(&mut self, mut st: Vec<Station>, slot: usize, upright: bool) {
        let n = st.len() - 1;
        // Teeth peak at odd stations. Reserve two spans for the taper.
        let spans = (n as f32 * if upright { 0.94 } else { 0.52 }) as usize | 1;
        let peak = spans - 2;
        // Average the peak and the two adjacent valleys in the smooth taper.
        let i = (peak + n) / 2;
        let mut shoulder = st[i];
        shoulder.w = (st[i - 1].w + 2.0 * st[i].w + st[i + 1].w) * 0.25;
        let tip = st[n];
        st.truncate(peak + 1);
        st.extend([shoulder, tip]);
        self.strip(&st, slot, 0, true);
    }
    /// A distant fallen needle keeps its bow. Spread the two edges of the
    /// round section along the ground and retain their curved normals.
    pub fn fallen_needle(&mut self, path: &[Vec3], width: f32, slot: usize) {
        let n = path.len() - 1;
        let st: Vec<_> = (0..=n).map(|i| {
            let along = (path[(i + 1).min(n)] - path[i.saturating_sub(1)]).normalize_or(Vec3::X);
            let side = along.cross(Vec3::Y).normalize_or(Vec3::Z);
            let v = i as f32 / n as f32;
            let w = width * (0.00071 - 0.00019 * v * v);
            Station { p: path[i], along, side, w, fold: 0.65, v, u: 1.0, edge: (1.0, 1.0), jag: 0.0 }
        }).collect();
        self.strip(&st, slot, 0, false);
    }
    /// A blade is a cantilever. It bends until its stiffness balances the weight beyond each point.
    pub fn blade(&mut self, b: &Blade, simplify: bool) {
        // Keep the entire cantilever solution. Short thatch needs fewer spans.
        let far = simplify && self.detail <= super::LOD_DETAIL[2];
        let distant = self.detail == super::LOD_DETAIL[3];
        let n = if !simplify {
            ((b.stations as f32 * self.detail.sqrt()).round() as usize).max(3)
        } else if distant && b.stations == 10 {
            // Cut lawn retains the full width of its end.
            2
        } else if b.stations == 6 {
            if distant { 2 } else { 3 }
        } else if distant { 3 } else if far { 6 } else { 7 };
        const M: usize = 16;
        let ds = 1.0 / M as f32;
        let shape = |v: f32| if b.cut { (0.55 + 0.9 * v).min(1.0) * (1.0 - 0.28 * v * v) } else { ((v * 5.0 + 0.55).min(1.0)) * (1.0 - v.powf(2.6)).max(0.0).powf(0.75) };
        let mut th = [b.lean; M + 1];
        for _ in 0..28 {
            let mut x = [0f32; M + 1];
            for i in 1..=M {
                x[i] = x[i - 1] + th[i - 1].sin() * ds;
            }
            let mut t = b.lean;
            for i in 0..=M {
                let v = i as f32 * ds;
                let load: f32 = (i + 1..=M).map(|k| (shape(k as f32 * ds) + 0.1) * (x[k] - x[i]) * ds).sum();
                let thick = 1.0 - 0.72 * v;
                let mut stiff = (shape(v) + 0.15) * thick.powi(3) + 0.02;
                if let Some(k) = b.kink
                    && (v - k).abs() < ds * 0.75
                {
                    stiff *= 0.22;
                }
                t += (b.curl + b.flop * load / stiff).clamp(-14.0, 14.0) * ds;
                th[i] = lerp(th[i], t.min(2.9), 0.4);
            }
        }
        let heading = |v: f32| { let a = b.turn + b.veer * v * (0.5 + 0.5 * v); Vec3::new(a.cos(), 0.0, a.sin()) };
        let mut pts = [(b.base, th[0]); M + 1];
        for i in 1..=M {
            let a = th[i - 1];
            let mut p = pts[i - 1].0 + (heading((i as f32 - 0.5) * ds) * a.sin() + Vec3::Y * a.cos()) * (b.len * ds);
            p.y = p.y.max(0.0015 + 0.002 * unit(hash_u32(i as u32 ^ b.slot as u32)));
            pts[i] = (p, th[i]);
        }
        let id = b.turn * 13.7 + b.len * 900.0;
        // Where a station lies along the blade, 0..1. A cut blade ends early on the picture, not in the wind.
        let place = |i: usize| if n == 2 && i == 1 { 0.43 } else { i as f32 / n as f32 };
        let st: Vec<Station> = (0..=n)
            .map(|i| {
                let v = place(i);
                let f = v * M as f32;
                let k = (f as usize).min(M - 1);
                let q = f - k as f32;
                let p = pts[k].0.lerp(pts[k + 1].0, q);
                let a = lerp(pts[k].1, pts[k + 1].1, q);
                let out = heading(v);
                let along = out * a.sin() + Vec3::Y * a.cos();
                let side = Quat::from_axis_angle(along, b.twist * v) * Vec3::Y.cross(out);
                Station { p, along, side, w: b.width * 0.5 * shape(v).max(0.02), fold: b.fold * (1.0 - 0.6 * v), v: v * if b.cut { 0.8 } else { 1.0 }, u: shape(v).max(0.05), edge: (1.0 + 0.09 * noise(Vec3::new(v * 5.0, id, 1.0), 416), 1.0 + 0.09 * noise(Vec3::new(v * 5.0, id, 7.0), 416)), jag: 0.0 }
            })
            .collect();
        let mut st = st;
        if b.cut && let Some(e) = st.last_mut() {
            e.jag = b.width * 1.1;
        }
        if b.cut && let Some(e) = st.last_mut() {
            // The mower tears at a slant, never square.
            e.edge = if b.twist > 0.0 { (1.0, b.twist.min(0.8)) } else { ((-b.twist).min(0.8), 1.0) };
        }
        let from = self.m.pos.len();
        if far {
            if n == 3 {
                // Straight chords cut inside a curved blade. Move the two bends
                // towards the arc by the average error of the adjoining midpoints.
                let error = |i: usize| {
                    let f = (i as f32 + 0.5) * M as f32 / 3.0;
                    let k = f as usize;
                    pts[k].0.lerp(pts[k + 1].0, f.fract()) - st[i].p.lerp(st[i + 1].p, 0.5)
                };
                let [a, b, c] = [0, 1, 2].map(error);
                st[1].p += (a + b) * 0.4;
                st[2].p += (b + c) * 0.4;
            }
            // Compensate for the taper and the missing midrib. Centre the flat
            // ribbon halfway between the old crease and the raised edges.
            let width = if b.cut { if n == 2 { 1.18 } else { 1.04 } } else if n == 2 { 1.38 } else if n == 3 { 1.16 + 0.2 * (b.fold - 0.65).max(0.0) } else { 1.07 };
            for s in &mut st {
                s.p -= s.side.cross(s.along) * (s.fold * s.w * (width - 0.5));
                s.w *= width;
            }
        }
        let half = if far { 0 } else if !simplify && b.width > 0.004 && self.detail > 0.5 { 2 } else { 1 };
        self.strip(&st, b.slot, half, far && !b.cut);
        // The shape a rod takes when wind pushes evenly along it: still at the root, most at the tip. A blade that lies down is held by what it lies on.
        let top = pts.iter().map(|p| p.0.y - b.base.y).fold(0.0, f32::max) / b.len.max(1e-4);
        let give = self.sway * b.len * ((top - 0.12) / 0.5).clamp(0.0, 1.0);
        let row = (half * 2 + 1).max(2);
        self.stand(b.turn.to_bits());
        for (i, a) in self.m.aux[from..].iter_mut().enumerate() {
            let v = place(i / row);
            a.x = self.strand + (give * (6.0 * v * v - 4.0 * v.powi(3) + v.powi(4)) / 3.0).min(0.99);
        }
        self.strand = 0.0;
    }
    /// A broad leaf over a curved midrib. `outline(v)` gives the half width as a share of the widest point.
    #[allow(clippy::too_many_arguments)]
    pub fn leaf(&mut self, base: Vec3, along: Vec3, up: Vec3, len: f32, width: f32, droop: f32, fold: f32, wave: f32, slot: usize, stations: usize, half: usize, outline: &dyn Fn(f32) -> f32, seed: u32) {
        let n = if half == 0 { stations } else { ((stations as f32 * self.detail.sqrt()).round() as usize).max(3) };
        let half = if self.detail < 0.5 { half.min(1) } else { half };
        let st = self.leaf_stations(base, along, up, len, width, droop, fold, wave, n, outline, seed);
        // A ribbon tapering to a point only needs one vertex at its tip.
        self.strip(&st, slot, half, half == 0 && outline(1.0) == 0.0);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn leaf_stations(&self, base: Vec3, along: Vec3, up: Vec3, len: f32, width: f32, droop: f32, fold: f32, wave: f32, n: usize, outline: &dyn Fn(f32) -> f32, seed: u32) -> Vec<Station> {
        let mut d = along.normalize_or(Vec3::Y);
        let side = d.cross(up).normalize_or(d.cross(Vec3::X).normalize_or(Vec3::Z));
        let mut p = base;
        let mut st = Vec::with_capacity(n + 1);
        for i in 0..=n {
            let v = i as f32 / n as f32;
            let o = outline(v).max(0.015);
            let wear = |k: f32| {
                let e = 1.0 + 0.16 * noise(Vec3::new(v * 4.0, k, seed as f32 * 0.61 % 89.0), 402);
                let bite = noise(Vec3::new(v * 5.5, k + 5.0, seed as f32 * 0.23 % 83.0), 403) + self.bites - 0.95;
                e * (1.0 - (bite * 4.0).clamp(0.0, 0.75))
            };
            let w1 = noise(Vec3::new(v * 3.5, seed as f32 * 0.37 % 97.0, 0.5), 401) * wave;
            let s = Quat::from_axis_angle(d, w1 * 1.2) * side;
            // `strip` lifts edges along side x along. That points to the leaf's lower face here, so flip both.
            st.push(Station { p, along: d, side: s, w: width * 0.5 * o, fold: fold * (1.0 + w1 * 2.0), v, u: o, edge: (wear(0.0), wear(9.0)), jag: 0.0 });
            d = (Quat::from_axis_angle(side, -droop / n as f32 * (0.5 + v)) * d).normalize();
            p += d * (len / n as f32);
        }
        st
    }
    /// Keep the original bend and compensate the two chords for lost margin area.
    pub fn short_rosette(&mut self, st: &[Station], slot: usize, shoulder: usize, pointed: bool) {
        let n = st.len() - 1;
        let mut short = [st[0], st[shoulder], st[n]];
        // Blunt ends represent the first and last small bands of a broad leaf.
        short[0].w = st[1].w;
        short[0].u = st[1].u;
        short[2].w = if pointed { 0.0 } else { st[n - 1].w };
        short[2].u = st[n - 1].u;
        let area = |samples: &[Station]| {
            let width = |s: &Station| s.w * (s.edge.0 + s.edge.1);
            samples.windows(2).map(|pair| (width(&pair[0]) + width(&pair[1])) * (pair[1].v - pair[0].v)).sum::<f32>()
        };
        // The triangular daisy tip also loses the convex sides of its spoon.
        let gain = (area(st) / area(&short).max(1e-8)).clamp(0.7, 1.5) * if pointed { 1.10 } else { 1.0 };
        for s in &mut short {
            s.w *= gain;
            s.fold *= 0.5;
        }
        self.strip(&short, slot, 0, pointed);
    }
    /// A whole leaflet as a curved skin: cupped, puckered, folded along the midrib, with a toothed and rolled margin.
    /// `x` runs across, `y` along, both in metres; the normals come from the finished surface.
    #[allow(clippy::too_many_arguments)]
    pub fn leaflet(&mut self, base: Vec3, along: Vec3, up: Vec3, len: f32, width: f32, f: &Leaflet, slot: usize, seed: u32, outline: &dyn Fn(f32) -> f32) {
        let (fine, mid) = (self.detail > 0.9, self.detail > 0.5);
        // Stations crowd towards the round end, so the margin is sampled evenly.
        let (a, b) = if f.lobed { if fine { (0, 40) } else if mid { (0, 24) } else if self.detail > 0.2 { (0, 14) } else { (0, 9) } } else if fine { (12, 22) } else if mid { (5, 8) } else if self.detail > 0.2 { (3, 5) } else { (2, 2) };
        let n = a + b;
        // Only the clover uses the unlobed leaflet at these levels.
        let clover = !f.lobed && self.detail <= super::LOD_DETAIL[2];
        let small = clover && self.detail < 0.2;
        let litter = f.lobed && super::LOD_DETAIL[1..].contains(&self.detail);
        let (a, b, n) = if litter { (0, 40, 40) } else if clover && !small { (2, 3, 5) } else { (a, b, n) };
        let us: &[f32] = if fine { &[-1.0, -0.95, -0.55, 0.0, 0.55, 0.95, 1.0] } else if mid { &[-1.0, -0.5, 0.0, 0.5, 1.0] } else { &[-1.0, 0.0, 1.0] };
        let peak = 0.58;
        let along = along.normalize_or(Vec3::X);
        let side = along.cross(up).normalize_or(basis(along).0);
        let up = side.cross(along);
        let sd = Vec3::new(unit(hash_u32(seed)) * 90.0, unit(hash_u32(seed ^ 1)) * 90.0, 0.0);
        let station = |i: f32| if f.lobed { i / n as f32 } else if i <= a as f32 { peak * i / a as f32 } else { peak + (1.0 - peak) * ((i - a as f32) / b as f32 * std::f32::consts::FRAC_PI_2).sin() };
        let at = |u: f32, i: f32, tooth: f32| -> (Vec3, f32, f32) {
            let v = station(i);
            // The two halves of a lobed leaf never mirror each other.
            let o = if f.lobed { let skew = u.signum() * 0.030 * (1.0 + noise(sd + Vec3::new(v * 3.0, 6.0, 1.0), 409)) * (v * 6.0).min(1.0) * ((1.0 - v) * 6.0).min(1.0); let warp = 0.035 * noise(sd + Vec3::new(v * 2.6, 2.0, u.signum()), 410) * (v * 8.0).min(1.0) * ((1.0 - v) * 8.0).min(1.0); if u == 0.0 { outline(v) } else { outline(v + skew + warp) * (1.0 + 0.16 * noise(sd + Vec3::new(v * 6.0, 8.0, u.signum()), 418) + 0.09 * noise(sd + Vec3::new(v * 21.0, 8.0, u.signum()), 419)) } } else { outline(v) }.max(0.012);
            let lop = 1.0 + 0.07 * noise(sd + Vec3::new(v * 2.0, u.signum() * 3.0, 5.0), 404);
            let bite = (noise(sd + Vec3::new(v * 5.5, u.signum() * 7.0, 9.0), 403) + self.bites - 0.95).max(0.0);
            let u_out = if f.torn != 0.0 && u.signum() == f.torn.signum() { 1.0 - f.torn.abs() * (0.8 + 0.5 * noise(sd + Vec3::new(v * 9.0, 4.0, 2.0), 408)).clamp(0.0, 0.95 / f.torn.abs().max(0.95)) } else { 1.0 };
            let u = u * u_out;
            let w = u * o * lop * (1.0 - (bite * 4.0).min(0.7) * u.abs()) * (1.0 - tooth * smoothstep(0.9, 1.0, u.abs()));
            let x = w * width * 0.5;
            // The sides grow past the midrib, which leaves a shallow notch at the tip.
            let y = len * v * (1.0 + f.notch * (u.abs().min(0.6) / 0.6 - 1.0) * smoothstep(0.6, 1.0, v)) - len * (tooth * 0.6 * smoothstep(0.8, 1.0, v)).min(0.4 * (v - station((i - 1.0).max(0.0)))) * smoothstep(0.6, 1.0, u.abs());
            let r = y / len;
            let half = width * 0.5;
            let pucker = f.crumple * noise(sd + Vec3::new(x, y, 0.0) * (2.6 / len), 405) * 0.030 + f.crumple * noise(sd + Vec3::new(x, y, 3.0) * (7.0 / len), 406) * 0.010;
            let crisp = if f.lobed { 0.35 * noise(sd + Vec3::new(r * 11.0, u.signum() * 2.0, 5.0), 417) * u.abs().powi(3) } else { 0.0 };
            let rim = (noise(sd + Vec3::new(r * 3.0, u.signum() * 2.0, 1.0), 407) + crisp) * f.wave * w * w;
            // The margin rolls under by a fraction of a millimetre, so it catches light as an edge and not as a cut.
            let roll = -0.00028 * smoothstep(0.93, 1.0, u.abs()) * o.min(1.0);
            let z = half * (f.fold * ((w * w + 0.002).sqrt() - 0.045) + f.cup * w * w + rim) + len * (pucker - f.droop * 0.5 * r * r) + roll;
            (base + side * x + along * y + up * z, u * o, v)
        };
        // Sample the surviving piece of each torn leaf on the same grid as
        // the near mesh. A coarse grid over the whole leaf can skip a fragment.
        let (start, end, spans) = if litter {
            let alive = |i: &usize| outline(station(*i as f32)) >= 0.004;
            let start = (0..=n).find(alive).unwrap_or(0).saturating_sub(1);
            let end = ((0..=n).rfind(alive).unwrap_or(n) + 1).min(n);
            let stride = if mid { 2 } else if self.detail > 0.2 { 4 } else { 10 };
            (start, end, (end - start).div_ceil(stride).max(2))
        } else { (0, n, n) };
        let us = if litter && mid { &[-1.0, 0.0, 1.0][..] } else if litter { &[-1.0, 1.0][..] } else { us };
        let first = self.m.pos.len() as u32;
        for step in 0..=spans {
            let i = start + ((end - start) * step + spans / 2) / spans;
            let depth = if fine && i > 3 { if i % 2 == 0 { f.teeth * (0.6 + 0.8 * unit(hash_u32(seed ^ i as u32))) } else { 0.0 } } else { 0.0 };
            for &u in us {
                if small && !matches!((i, u == 0.), (0 | 2 | 4, true) | (1 | 3, false)) { continue; }
                let (mut p, mut tu, tv) = at(u, i as f32, depth);
                // The six-sided clover outline cuts across the shoulders.
                // Sample their full breadth so the pale mark keeps its area.
                if small { tu = (tu * 1.19).clamp(-1.0, 1.0); }
                if litter && !mid {
                    // Average the ragged edges over the width of one sample.
                    let radius = (end - start) / (2 * spans);
                    let range = i.saturating_sub(radius).max(start)..=(i + radius).min(end);
                    let mut sum = Vec3::ZERO;
                    let mut tex = 0.0;
                    let count = range.clone().count() as f32;
                    for j in range {
                        let (q, x, _) = at(u, j as f32, 0.0);
                        sum += q;
                        tex += x;
                    }
                    let delta = sum / count - p;
                    p += delta - along * delta.dot(along);
                    tu = tex / count;
                }
                let e = 0.35;
                let (i0, i1) = ((i as f32 - e).max(0.02), (i as f32 + e).min(n as f32 - 0.02));
                let dv = at(u, i1, 0.0).0 - at(u, i0, 0.0).0;
                let (u0, u1) = ((u - 0.05).max(-1.0), (u + 0.05).min(1.0));
                let ii = (i as f32).clamp(0.3, n as f32 - 0.3);
                let du = at(u1, ii, 0.0).0 - at(u0, ii, 0.0).0;
                let nn = du.cross(dv).normalize_or(up);
                let nn = if nn.dot(up) < 0.0 { -nn } else { nn };
                let t = (du - nn * du.dot(nn)).normalize_or(side);
                let w = if nn.cross(t).dot(along) > 0.0 { -1.0 } else { 1.0 };
                let x = self.aux(p);
                self.m.push(p, nn, slot_uv(self.cols, (self.page, self.pages), slot, tu, tv), t.extend(w), x);
            }
        }
        let row = us.len() as u32;
        if small {
            // Six points around the margin and a low centre to retain the fold.
            let rim = [0, 2, 5, 6, 4, 1];
            for i in 0..rim.len() {
                self.m.idx.extend([first + 3, first + rim[i], first + rim[(i + 1) % rim.len()]]);
            }
            return;
        }
        for i in 0..spans as u32 {
            // Where a piece has broken off there is nothing, not a thin strip.
            if f.lobed && !litter && outline(station(i as f32)) < 0.004 && outline(station(i as f32 + 1.0)) < 0.004 {
                continue;
            }
            for k in 0..row - 1 {
                let a = first + i * row + k;
                self.m.idx.extend([a, a + 1, a + row + 1, a, a + row + 1, a + row]);
            }
        }
    }
    /// A closed, flattened pod along a gently rising arc. `shape(v)` gives its radius as a share of `r`.
    /// Petals wrapped around each other look like this from outside.
    pub fn pod(&mut self, base: Vec3, dir: Vec3, up: Vec3, len: f32, r: Vec2, arc: f32, slot: usize, shape: &dyn Fn(f32) -> f32) {
        let (n, sides) = if self.detail > 0.9 { (7, 7) } else if self.detail > 0.5 { (5, 5) } else if self.detail > 0.2 { (4, 4) } else { (3, 3) };
        let side = dir.cross(up).normalize_or(basis(dir).0);
        let up = side.cross(dir).normalize_or(up);
        let at = |v: f32, a: f32| {
            let c = base + dir * (len * v) + up * (len * arc * v * v);
            c + (side * (a.cos() * r.x) + up * (a.sin() * r.y)) * shape(v).max(0.02)
        };
        let first = self.m.pos.len() as u32;
        for i in 0..=n {
            // Closer rings near the rounded end.
            let t = i as f32 / n as f32;
            let v = t * (1.35 - 0.35 * t);
            for k in 0..=sides {
                let a = k as f32 / sides as f32 * std::f32::consts::TAU;
                let vv = v.clamp(0.03, 0.97);
                let dv = at(vv + 0.03, a) - at(vv - 0.03, a);
                let da = at(vv, a + 0.1) - at(vv, a - 0.1);
                let p = at(v, a);
                let out = side * a.cos() + up * a.sin() + dir * smoothstep(0.85, 1.0, v) * 1.5;
                let nn = da.cross(dv).normalize_or(out);
                let nn = if nn.dot(out) < 0.0 { -nn } else { nn }.lerp(dir, smoothstep(0.93, 1.0, v)).normalize_or(out);
                // The picture runs out and back around the pod, so its direction turns round halfway.
                let da = if k * 2 < sides { -da } else { da };
                let t = (da - nn * da.dot(nn)).normalize_or(basis(nn).0);
                let w = if nn.cross(t).dot(dir) > 0.0 { -1.0 } else { 1.0 };
                let x = self.aux(p);
                self.m.push(p, nn, slot_uv(self.cols, (self.page, self.pages), slot, (k as f32 / sides as f32 * 2.0 - 1.0).abs() * 1.6 - 0.8, v), t.extend(w), x);
            }
        }
        let row = sides as u32 + 1;
        for i in 0..n as u32 {
            for k in 0..sides as u32 {
                let a = first + i * row + k;
                self.m.idx.extend([a, a + 1, a + row + 1, a, a + row + 1, a + row]);
            }
        }
    }
    pub fn tube(&mut self, pts: &[Vec3], r0: f32, r1: f32, slot: usize, sides: usize) {
        let sides = if self.detail < 0.5 { 3 } else if self.detail < 0.9 { sides.min(4) } else { sides };
        let first = self.m.pos.len() as u32;
        let n = pts.len();
        let mut u = basis((pts[1] - pts[0]).normalize_or(Vec3::Y)).0;
        for i in 0..n {
            let d = (pts[(i + 1).min(n - 1)] - pts[i.saturating_sub(1)]).normalize_or(Vec3::Y);
            u = (u - d * u.dot(d)).normalize_or(basis(d).0);
            let w = d.cross(u);
            let v = i as f32 / (n - 1) as f32;
            let r = lerp(r0, r1, v);
            for k in 0..=sides {
                let a = k as f32 / sides as f32 * std::f32::consts::TAU;
                let nn = u * a.cos() + w * a.sin();
                let t = w * a.cos() - u * a.sin();
                let sign = if nn.cross(t).dot(d) > 0.0 { -1.0 } else { 1.0 };
                let p = pts[i] + nn * r;
                let x = self.aux(p);
                self.m.push(p, nn, slot_uv(self.cols, (self.page, self.pages), slot, k as f32 / sides as f32 * 2.0 - 1.0, v), t.extend(sign), x);
            }
        }
        let row = sides as u32 + 1;
        for i in 0..n as u32 - 1 {
            for k in 0..sides as u32 {
                let a = first + i * row + k;
                self.m.idx.extend([a, a + 1, a + row + 1, a, a + row + 1, a + row]);
            }
        }
    }
    /// Any smooth skin over a grid. `at(x, y)`, both 0..1, gives the point, its place in the slot and how much sky it sees.
    /// `out` says roughly which way the skin faces; zero means away from its own axis.
    pub fn surface(&mut self, cols: usize, rows: usize, slot: usize, out: Vec3, at: &dyn Fn(f32, f32) -> (Vec3, Vec2, f32)) {
        self.surface_grid(cols, rows, slot, out, false, at);
    }
    /// Give a surface the current stem's motion without replacing its sky exposure.
    pub fn attach_surface(&mut self, from: usize) {
        for i in from..self.m.pos.len() {
            self.m.aux[i].x = self.aux(self.m.pos[i]).x;
        }
    }
    /// A radial grid starts with a fan. Its first ring is one point.
    pub fn surface_grid(&mut self, cols: usize, rows: usize, slot: usize, out: Vec3, fan: bool, at: &dyn Fn(f32, f32) -> (Vec3, Vec2, f32)) {
        let first = self.m.pos.len();
        let (ex, ey) = (0.25 / cols as f32, 0.25 / rows as f32);
        let mut vote = 0.0;
        let mut grid = Vec::with_capacity((cols + 1) * (rows + 1));
        for j in 0..=rows {
            let y = j as f32 / rows as f32;
            // At the very ends a round skin closes to a point and has no slope.
            let yy = y.clamp(ey * 1.05, 1.0 - ey * 1.05);
            let mid = if out == Vec3::ZERO { (0..8).map(|k| at(k as f32 / 8.0, y).0).sum::<Vec3>() / 8.0 } else { Vec3::ZERO };
            for i in 0..=cols {
                let x = i as f32 / cols as f32;
                let (p, uv, sky) = at(x, y);
                let ((a, ua, _), (b, ub, _)) = (at(x + ex, yy), at(x - ex, yy));
                let ((c, uc, _), (d, ud, _)) = (at(x, yy + ey), at(x, yy - ey));
                let (px, py, wx, wy) = (a - b, c - d, ua - ub, uc - ud);
                let n = px.cross(py);
                vote += n.normalize_or_zero().dot(if out == Vec3::ZERO { (p - mid).normalize_or_zero() } else { out });
                // The directions on the skin in which the picture runs across and up.
                let det = wx.x * wy.y - wx.y * wy.x;
                let (s, t) = if det.abs() > 1e-12 { ((px * wy.y - py * wx.y) / det, (py * wx.x - px * wy.x) / det) } else { (px, py) };
                grid.push((p, uv, sky, n, s, t));
            }
        }
        let sign = if vote < 0.0 { -1.0 } else { 1.0 };
        let back = if out == Vec3::ZERO { Vec3::Y } else { out.normalize() };
        for (p, uv, sky, n, s, t) in grid {
            let n = (n * sign).normalize_or(back);
            let s = (s - n * s.dot(n)).normalize_or(basis(n).0);
            let w = if n.cross(s).dot(t) > 0.0 { -1.0 } else { 1.0 };
            self.m.push(p, n, slot_uv(self.cols, (self.page, self.pages), slot, uv.x, uv.y), s.extend(w), Vec2::new(0.0, sky));
        }
        let row = cols as u32 + 1;
        for j in 0..rows as u32 {
            for i in 0..cols as u32 {
                let a = first as u32 + j * row + i;
                if !fan || j != 0 { self.m.idx.extend([a, a + 1, a + row + 1]); }
                self.m.idx.extend([a, a + row + 1, a + row]);
            }
        }
    }
    /// A stem that leans, sways and rises. Returns its points.
    pub fn stem_path(&self, base: Vec3, turn: f32, lean: f32, len: f32, bend: f32, n: usize, rng: &mut Rng) -> Vec<Vec3> {
        let mut p = base;
        let mut a = lean;
        let mut t = turn;
        let mut out = vec![p];
        for _ in 0..n {
            let d = Vec3::new(t.cos() * a.sin(), a.cos(), t.sin() * a.sin());
            p += d * (len / n as f32);
            p.y = p.y.max(0.001);
            out.push(p);
            a += bend / n as f32 + rng.normal() * 0.03;
            t += rng.normal() * 0.06;
        }
        out
    }
    /// A broken stone: a ball cut by random planes.
    pub fn stone(&mut self, at: Vec3, r: f32, slot: usize, rng: &mut Rng) {
        let far = self.detail <= super::LOD_DETAIL[2];
        // Coarse inscribed polygons lose projected area. Compensate in radius.
        let (rows, cols, radius_scale) = if self.detail > 0.9 && r > 0.004 {
            (9, 14, 1.0)
        } else if !far {
            (5, 8, 1.0)
        } else if self.detail == super::LOD_DETAIL[2] {
            (4, 5, 1.11)
        } else {
            (3, 4, 1.23)
        };
        let cuts: Vec<(Vec3, f32)> = (0..11).map(|_| (rng.dir(), rng.range(0.58, 0.98))).collect();
        let squash = Vec3::new(1.0, rng.range(0.5, 0.85), rng.range(0.65, 1.0));
        let turn = Quat::from_axis_angle(Vec3::Y, rng.range(0.0, 6.28)) * Quat::from_axis_angle(Vec3::X, rng.normal() * 0.3);
        let seed = rng.u32();
        let shape = |d: Vec3| {
            let mut t = 1f32;
            for (n, o) in &cuts {
                let c = n.dot(d);
                if c > 0.05 {
                    t = -smax(-t, -(o / c), 0.05);
                }
            }
            turn * (d * squash * t * (1.0 + 0.05 * noise(d * 4.0, seed))) * r
        };
        let dir = |i: f32, k: f32| {
            let (a, b) = (i / rows as f32 * std::f32::consts::PI, k / cols as f32 * std::f32::consts::TAU);
            Vec3::new(a.sin() * b.cos(), a.cos(), a.sin() * b.sin())
        };
        let first = self.m.pos.len() as u32;
        for i in 0..=rows {
            for k in 0..=cols {
                let (fi, fk) = ((i as f32).clamp(0.02, rows as f32 - 0.02), k as f32);
                let p = if far {
                    // Collapse the tiny rings at the two poles to single points.
                    shape(dir(i as f32, fk)) * radius_scale
                } else { shape(dir(fi, fk)) };
                let (du, dv) = (shape(dir(fi, fk + 0.2)) - shape(dir(fi, fk - 0.2)), shape(dir(fi + 0.2, fk)) - shape(dir(fi - 0.2, fk)));
                let n = du.cross(dv).normalize_or(p.normalize_or(Vec3::Y));
                let n = if n.dot(p) < 0.0 { -n } else { n };
                let t = (du - n * du.dot(n)).normalize_or(basis(n).0);
                let w = if n.cross(t).dot(dv) > 0.0 { 1.0 } else { -1.0 };
                self.m.push(at + p, n, slot_uv(self.cols, (self.page, self.pages), slot, fk / cols as f32 * 2.0 - 1.0, 1.0 - fi / rows as f32), t.extend(w), Vec2::new(0.0, (0.45 + 0.55 * n.y.max(-0.3)).clamp(0.2, 1.0)));
            }
        }
        let row = cols as u32 + 1;
        for i in 0..rows as u32 {
            for k in 0..cols as u32 {
                let a = first + i * row + k;
                if !far || i != 0 { self.m.idx.extend([a, a + 1, a + row + 1]); }
                if !far || i + 1 != rows { self.m.idx.extend([a, a + row + 1, a + row]); }
            }
        }
    }
    /// Drops of water on the strip of blade added since `from`. `much` is the cover, 0..1.
    pub fn beads(&mut self, from: usize, much: f32, grow: f32, slot: usize, seed: u32) {
        let to = self.m.pos.len();
        let mut r = Rng::new(seed as u64 ^ 0xdee);
        // Dew comes in patches: some blades are covered, others dry.
        let count = (much * 80.0 * (r.f() * 1.7 - 0.45).clamp(0.0, 1.0)) as usize;
        if to - from < 6 {
            return;
        }
        let row = (from + 1..to).find(|i| self.m.uv[*i].y != self.m.uv[from].y).map_or(3, |i| i - from);
        let rows = (to - from) / row;
        for _ in 0..count {
            let (v, u) = (r.range(0.1, 0.97) * (rows - 1) as f32, r.range(0.05, 0.95) * (row - 1) as f32);
            let (i, k) = ((v as usize).min(rows - 2), (u as usize).min(row - 2));
            let at = |i: usize, k: usize| from + i * row + k;
            let (a, b, c, d) = (at(i, k), at(i, k + 1), at(i + 1, k), at(i + 1, k + 1));
            let m = |f: &dyn Fn(usize) -> Vec3| f(a).lerp(f(b), u.fract()).lerp(f(c).lerp(f(d), u.fract()), v.fract());
            let (p, n) = (m(&|i| self.m.pos[i]), m(&|i| self.m.nrm[i]).normalize_or(Vec3::Y));
            let n = if n.y < 0.0 { -n } else { n };
            // Both rows carry the same strand key. Use the longitudinal
            // position on the mesh, independent of the blade texture.
            let sway = lerp(self.m.aux[a].x, self.m.aux[c].x, v.fract());
            let size = r.log_normal(0.00045, 0.38).min(0.0010) * grow;
            let (x, y) = basis(n);
            let first = self.m.pos.len() as u32;
            // A low dome: a ring on the skin and a top.
            for j in 0..5 {
                let e = j as f32 / 5.0 * std::f32::consts::TAU;
                let d = x * e.cos() + y * e.sin();
                let nn = (d + n * 0.35).normalize();
                self.m.push(p + d * size, nn, slot_uv(self.cols, (self.page, self.pages), slot, 0.0, 0.5), basis(nn).0.extend(1.0), Vec2::new(sway, 1.0));
            }
            self.m.push(p + n * size * 0.95, n, slot_uv(self.cols, (self.page, self.pages), slot, 0.0, 0.6), x.extend(1.0), Vec2::new(sway, 1.0));
            for j in 0..5 {
                self.m.idx.extend([first + j, first + (j + 1) % 5, first + 5]);
            }
        }
    }
    /// Distant sprays use one triangle per surviving scale. Spread the foot across
    /// the shoot and keep the real tip, atlas slot, bend and wind anchor.
    #[allow(clippy::too_many_arguments)]
    pub fn pointed(&mut self, base: Vec3, dir: Vec3, up: Vec3, len: f32, width: f32, slot: usize, bend: f32) {
        let side = dir.cross(up).normalize_or(basis(dir).0);
        let n = side.cross(dir).normalize_or(up);
        let first = self.m.pos.len() as u32;
        let tip = base + dir * len + n * (len * bend);
        for (u, v) in [(-1.0, 0.0), (1.0, 0.0), (0.0, 1.0)] {
            let p = if v == 1.0 { tip } else { base + side * (0.5 * width * u) };
            let nn = (n + side * (0.25 * u) - dir * bend).normalize_or(n);
            let t = (side - nn * side.dot(nn)).normalize_or(side);
            let w = if nn.cross(t).dot(dir) > 0.0 { -1.0 } else { 1.0 };
            // Match the diamond’s mean longitudinal texture coordinate (about 0.48).
            let uv = slot_uv(self.cols, (self.page, self.pages), slot, 0.9 * u, 0.22 + 0.78 * v);
            self.m.push(p, nn, uv, t.extend(w), self.aux(p));
        }
        self.m.idx.extend([first, first + 1, first + 2]);
    }
    /// Small pointed scale: two triangles with a fold. Used for spikelets, buds and moss leaves.
    pub fn scale(&mut self, base: Vec3, dir: Vec3, up: Vec3, len: f32, width: f32, slot: usize, bend: f32) {
        let side = dir.cross(up).normalize_or(basis(dir).0);
        let n = side.cross(dir).normalize_or(up);
        let first = self.m.pos.len() as u32;
        let mid = base + dir * (len * 0.45) - n * (width * 0.12);
        let tip = base + dir * len + n * (len * bend);
        let nm = (n + dir * -bend * 0.5).normalize_or(n);
        for (p, u, v, nn) in [(base, 0.0, 0.0, n), (mid + side * width * 0.5, 0.9, 0.45, (n + side * 0.35).normalize()), (mid - side * width * 0.5, -0.9, 0.45, (n - side * 0.35).normalize()), (tip, 0.0, 1.0, nm)] {
            let t = (side - nn * side.dot(nn)).normalize_or(side);
            let w = if nn.cross(t).dot(dir) > 0.0 { -1.0 } else { 1.0 };
            let a = self.aux(p);
            self.m.push(p, nn, slot_uv(self.cols, (self.page, self.pages), slot, u, v), t.extend(w), a);
        }
        self.m.idx.extend([first, first + 1, first + 3, first, first + 3, first + 2]);
    }
}

#[cfg(test)]
mod wind_attachments {
    use super::*;
    use crate::cover::{CoverParams, Species, generate_cover};

    #[test]
    fn cranesbill_leaves_follow_the_end_of_their_stalk() {
        let plant = generate_cover(&CoverParams { species: Species::Cranesbill, variants: 1, ..Default::default() });
        let topology = [(6, 4, 56, 4), (3, 3, 42, 3), (2, 3, 14, 2), (1, 3, 10, 1)];
        for (m, (spans, sides, cols, rows)) in plant.variants[0].iter().zip(topology) {
            let first = (spans + 1) * (sides + 1);
            let stride = first + (cols + 1) * (rows + 1);
            // The fixed eight-sided crown follows the seventeen living stalks.
            assert_eq!(m.pos.len(), stride * 17 + 18);
            for start in (0..stride * 17).step_by(stride) {
                assert!(m.pos[start..start + sides].iter().all(|p| p.length() < 0.0025));
                let leaf = start + first;
                // Ignore the duplicated seam vertex in the last stalk ring.
                let ring = leaf - sides - 1..leaf - 1;
                let tip = m.aux[ring.clone()].iter().map(|a| a.x).sum::<f32>() / sides as f32;
                let centre = m.pos[ring].iter().copied().sum::<Vec3>() / sides as f32;
                assert!((m.aux[leaf].x - tip).abs() < 0.00002, "leaf {} vs stalk {tip}", m.aux[leaf].x);
                assert!(m.pos[leaf].distance(centre) < 1e-6);
                assert!(m.aux[leaf..start + stride].iter().all(|a| a.x.floor() == tip.floor()));
            }
        }
    }

    #[test]
    fn dew_follows_the_blade_between_rows_even_near_the_tip() {
        // Horizontal strip with deliberately non-uniform sway and a short UV range.
        for detail in [1.0, 0.60] {
            let mut near_tip = false;
            for seed in 0..8 {
                let mut b = Builder::new(detail, 0.2, 1.0);
                let travel = [0.0, 0.025, 0.12];
                for (j, x) in travel.iter().enumerate() {
                    for k in 0..3 {
                        let p = Vec3::new(k as f32 * 0.002, 0.0, j as f32 * 0.1);
                        b.m.push(p, Vec3::Y, Vec2::new(k as f32, 0.03 * j as f32), Vec3::X.extend(1.0), Vec2::new(7.0 + x, 1.0));
                    }
                }
                b.beads(0, 1.0, 1.0, 0, seed);
                for i in (9..b.m.pos.len()).step_by(6) {
                    let row = b.m.pos[i + 5].z / 0.1;
                    near_tip |= row > 1.8;
                    let j = row as usize;
                    let expected = 7.0 + lerp(travel[j], travel[j + 1], row.fract());
                    for a in &b.m.aux[i..i + 6] {
                        assert!((a.x - expected).abs() < 1e-6, "row {row}, {} vs {expected}", a.x);
                    }
                }
            }
            assert!(near_tip);
        }
    }
}
