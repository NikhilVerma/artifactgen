use artifactgen::MeshData;
use artifactgen::glam::{Vec2, Vec3};
use artifactgen::rock::RockKind;
use artifactgen::skin::*;

fn all() -> Vec<Material> {
    let mut m: Vec<Material> = Style::ALL.iter().map(|s| Material::Masonry(Masonry::of(*s, RockKind::Granite))).collect();
    m.extend(RockKind::ALL.iter().map(|k| Material::Cliff(Cliff::of(*k))));
    m.extend(TreeKind::ALL.iter().map(|t| Material::Bark(Bark { tree: *t, ..Default::default() })));
    m.extend(Cover::ALL.iter().map(|c| Material::Roof(Roof::of(*c))));
    m.extend([Material::Road(Road::default()), Material::Ice(Ice::default())]);
    m.extend([Material::Plaster(Plaster::default()), Material::Metal(Metal::default())]);
    m
}
fn small(material: Material, variant: u32) -> Sheet {
    generate_sheet(&SheetParams { material, metres: Vec2::splat(4.0), texture_size: 256, variant, ..Default::default() })
}
/// The step from the last pixel back to the first is like any other step.
#[test]
fn sheets_repeat_without_a_seam() {
    for m in all() {
        let s = small(m.clone(), 0).height;
        let n = s.width;
        let step = |a: u32| (0..n).map(|y| (s.metres(a, y) - s.metres((a + 1) % n, y)).abs()).sum::<f32>() / n as f32;
        let rise = |a: u32| (0..n).map(|x| (s.metres(x, a) - s.metres(x, (a + 1) % n)).abs()).sum::<f32>() / n as f32;
        for f in [&step as &dyn Fn(u32) -> f32, &rise] {
            let most = (0..n - 1).map(f).fold(0.0, f32::max);
            assert!(f(n - 1) <= most * 1.25, "{m:?}: {} at the border, {most} inside", f(n - 1));
        }
    }
}
/// Any variant fits beside any other: their border pixels agree, and their middles do not.
#[test]
fn variants_share_their_edges() {
    for m in all() {
        let (a, b) = (small(m.clone(), 0).height, small(m.clone(), 7).height);
        let n = a.width;
        let deep = a.high - a.low;
        let off = |x: u32, y: u32| (a.metres(x, y) - b.metres(x, y)).abs() / deep;
        let edge = (0..n).flat_map(|i| [off(0, i), off(n - 1, i), off(i, 0), off(i, n - 1)]).sum::<f32>() / (4 * n) as f32;
        let middle = (0..n).map(|i| off(i, n / 2) + off(n / 2, i)).sum::<f32>() / (2 * n) as f32;
        assert!(edge < 0.012, "{m:?}: borders differ by {edge}");
        assert!(middle > edge * 3.0 && middle > 0.01, "{m:?}: middles differ by {middle}");
    }
}
fn cube(size: Vec3) -> MeshData {
    let mut m = MeshData::default();
    for ax in 0..3 {
        for sg in [-1.0f32, 1.0] {
            let e = |k: usize, v: f32| Vec3::from_array(std::array::from_fn(|i| if i == k { v } else { 0.0 }));
            let (n, u) = (e(ax, sg), e((ax + 1) % 3, 1.0));
            let v = n.cross(u);
            let b = m.pos.len() as u32;
            m.pos.extend([(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(a, d)| (n + u * a + v * d) * size * 0.5));
            m.idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
        }
    }
    m
}
#[test]
fn a_given_mesh_keeps_its_shape() {
    let m = cube(Vec3::new(2.0, 1.5, 1.0));
    for material in all() {
        let w = weather(&m, &WeatherParams { material: material.clone(), texture_size: 256, growth: Growth { moss: 0.5, ..Default::default() }, ..Default::default() }).unwrap();
        assert_eq!(w.mesh.tris(), 12);
        for (a, b) in m.idx.iter().zip(&w.mesh.idx) {
            assert!(m.pos[*a as usize].distance(w.mesh.pos[*b as usize]) < 1e-5);
        }
        assert!(w.mesh.uv.iter().all(|u| u.min_element() >= 0.0 && u.max_element() <= 1.0));
        assert!(w.height.high - w.height.low < 2.0, "{material:?}");
    }
    assert!(weather(&MeshData::default(), &WeatherParams::default()).is_err());
}
/// The foot, the ledge and the corners all leave their mark.
#[test]
fn growth_knows_the_shape() {
    let w = weather(&cube(Vec3::new(2.0, 2.0, 2.0)), &WeatherParams { texture_size: 512, ..Default::default() }).unwrap();
    let mask = &w.mask.mips[0];
    let (mut low, mut high) = ((0f32, 0f32), (0f32, 0f32));
    // Read the dirt and the runs at places on the walls, through the mesh's own UVs.
    for t in w.mesh.idx.chunks_exact(3) {
        let v = [0, 1, 2].map(|k| t[k] as usize);
        if w.mesh.nrm[v[0]].y.abs() > 0.5 { continue }
        for i in 0..400 {
            let (a, b) = ((i % 20) as f32 / 20.0, (i / 20) as f32 / 20.0);
            let c = if a + b > 1.0 { [1.0 - a, 1.0 - b, a + b - 1.0] } else { [a, b, 1.0 - a - b] };
            let y = (0..3).map(|k| w.mesh.pos[v[k]].y * c[k]).sum::<f32>() + 1.0;
            let uv = (0..3).map(|k| w.mesh.uv[v[k]] * c[k]).sum::<Vec2>() * 511.0;
            let o = (uv.y as usize * 512 + uv.x as usize) * 4;
            let s = if y < 0.15 { &mut low } else if y > 1.4 { &mut high } else { continue };
            *s = (s.0 + mask[o + 1] as f32 - mask[o + 2] as f32, s.1 + 1.0);
        }
    }
    assert!(low.0 / low.1 > high.0 / high.1 + 20.0, "soil gathers at the foot and water at the top: {low:?} {high:?}");
}

#[test]
fn a_big_surface_fits_the_card() {
    // Measured small and scaled up: every map grows by the same factor.
    let mut s = generate_sheet(&SheetParams { texture_size: 256, ..Default::default() });
    s.tex.compress_small();
    let mut h = s.height.tex();
    h.halve();
    h.compress(artifactgen::TexFormat::Bc4);
    let mb = [&s.tex.albedo, &s.tex.normal, &s.tex.orm, &h].iter().map(|t| t.bytes()).sum::<usize>() as f32 * 256.0 / 1e6;
    assert!(mb < 45.0, "{mb} MB at 4096");
}

/// Which shift each tap has, as a name.
fn shift(t: &Tap, at: Vec2, lay: &Laying) -> (i32, i32) {
    let s = (t.uv * lay.metres - lay.place(at).0) * 1000.0;
    // A whole tile further is the same place.
    ((s.x.round() as i32).rem_euclid((lay.metres.x * 1000.0).round() as i32), (s.y.round() as i32).rem_euclid((lay.metres.y * 1000.0).round() as i32))
}
/// Walk over a laid cliff in tiny steps. What is seen may never jump, on large and on small tiles.
#[test]
fn a_laid_cliff_has_no_grid_and_no_jumps() {
    for (kind, metres) in [(RockKind::Granite, Vec2::splat(32.0)), (RockKind::Granite, Vec2::new(32.0, 1.0)), (RockKind::Granite, Vec2::new(32.0, 0.5)), (RockKind::Granite, Vec2::new(3.0, 8.0)), (RockKind::Slate, Vec2::splat(32.0)), (RockKind::Slate, Vec2::new(8.0, 3.0))] {
        let lay = SheetParams { material: Material::Cliff(Cliff::of(kind)), metres, ..Default::default() }.laying().unwrap();
        // The worst case for blending: some pieces are wide open, others shut.
        let open = |s: (i32, i32)| 0.5 + 0.5 * ((s.0 + s.1 * 3) as f32 * 0.013).sin();
        let same = |a: i32, b: i32, m: f32| { let m = (m * 1000.0).round() as i32; let d = (a - b).rem_euclid(m); d.min(m - d) <= 3 };
        let mut seen = std::collections::BTreeSet::new();
        for (from, step) in [(Vec2::new(4.0, -3.0), Vec2::new(0.0, 2e-5)), (Vec2::new(-20.0, 3.3), Vec2::new(1e-4, 0.0)), (Vec2::new(-9.0, -7.0), Vec2::new(1e-4, 5e-5))] {
            let mut last: Vec<((i32, i32), f32)> = vec![];
            for i in 0..200_000 {
                let at = from + step * i as f32;
                let taps = lay.taps(at);
                let w = taps.map(|t| t.weight);
                assert!((w.iter().sum::<f32>() - 1.0).abs() < 1e-4 && w.iter().all(|w| *w >= 0.0));
                let names = taps.map(|t| shift(&t, at, &lay));
                let now: Vec<_> = names.into_iter().zip(meet(w, names.map(open))).filter(|n| n.1 > 0.0).collect();
                let share = |list: &[((i32, i32), f32)], n: (i32, i32)| list.iter().filter(|o| same(o.0.0, n.0, metres.x) && same(o.0.1, n.1, metres.y)).map(|o| o.1).sum::<f32>();
                if i > 0 {
                    let change = now.iter().chain(&last).map(|n| (share(&now, n.0) - share(&last, n.0)).abs()).fold(0.0, f32::max);
                    assert!(change < 0.1, "{metres}: a jump of {change} at {at}");
                }
                last = now;
            }
        }
        for i in 0..20_000 {
            let at = Vec2::new((i % 200) as f32 * 1.03, (i / 200) as f32 * 0.61) - 40.0;
            let t = lay.taps(at)[0];
            if t.weight == 1.0 { let n = shift(&t, at, &lay); seen.insert((n.0 / 100, n.1 / 100)); }
        }
        assert!(seen.len() > 30, "{metres}: only {} shifts", seen.len());
    }
}
/// Wherever a wall goes on as another piece of the tile, both sides must be joint. In a bond that place moves with the course.
#[test]
fn a_laid_wall_changes_only_at_joints() {
    // The last one is as crooked as ashlar can be.
    for (style, regular) in Style::ALL.map(|s| (s, Masonry::of(s, RockKind::Granite).regular)).into_iter().chain([(Style::Ashlar, 0.0)]) {
        let p = SheetParams { material: Material::Masonry(Masonry { regular, ..Masonry::of(style, RockKind::Granite) }), metres: Vec2::new(8.0, 4.0), texture_size: 2048, ..Default::default() };
        let lay = p.laying().unwrap();
        let s = generate_sheet(&p);
        let (w, h) = (s.mask.size as usize, s.mask.height as usize);
        // Red of the mask is the joint. A joint may be crooked by a pixel or two.
        let red = |uv: Vec2| {
            let (x, y) = ((uv.x.rem_euclid(1.0) * w as f32) as usize, (uv.y.rem_euclid(1.0) * h as f32) as usize);
            (0..9).map(|k| s.mask.mips[0][((y + h + k / 3 - 1) % h * w + (x + w + k % 3 - 1) % w) * 4] as f32 / 255.0).fold(0.0, f32::max)
        };
        let all = (0..4000).map(|i| red(Vec2::new(i as f32 * 0.618, i as f32 * 0.414))).sum::<f32>() / 4000.0;
        let mut shifts = std::collections::BTreeSet::new();
        for (name, step) in [("down", Vec2::new(0.0, 0.002)), ("along", Vec2::new(0.002, 0.0))] {
            let (mut n, mut joint) = (0, 0.0);
            for line in 0..60 {
                let from = Vec2::new(line as f32 * 1.37 - 20.0, line as f32 * 0.731 - 9.0);
                let tap = |i: i32| { let at = from + step * i as f32; let t = lay.taps(at)[0]; assert_eq!(t.weight, 1.0); (t, shift(&t, at, &lay)) };
                let mut last = tap(0);
                for i in 1..8000 {
                    let now = tap(i);
                    if (now.1.0 - last.1.0).abs() > 2 || (now.1.1 - last.1.1).abs() > 2 {
                        n += 1;
                        joint += red(now.0.uv).min(red(last.0.uv));
                        shifts.insert((now.1.0 / 5, now.1.1 / 5));
                    }
                    last = now;
                }
            }
            assert!(n > 30, "{style:?}: only {n} changes {name}");
            assert!(joint / n as f32 > all + (1.0 - all) * 0.6, "{style:?}: joint {} where the wall changes {name}, {all} everywhere", joint / n as f32);
        }
        assert!(shifts.len() > 8, "{style:?}: {} shifts", shifts.len());
        if matches!(style, Style::Brick | Style::Ashlar) {
            // Two courses share a band. They must not change at the same place, or one joint would run through both.
            let course = lay.band * 0.5;
            let ends = |y: f32| (0..16_000i32).filter(|i| { let a = Vec2::new(*i as f32 * 0.001, y); (shift(&lay.taps(a)[0], a, &lay).1 - shift(&lay.taps(a + Vec2::X * 0.001)[0], a + Vec2::X * 0.001, &lay).1).abs() > 2 }).collect::<Vec<_>>();
            let mut n = 0;
            for band in 0..12 {
                let (a, b) = (ends(lay.band * band as f32 + course * 0.5), ends(lay.band * band as f32 + course * 1.5));
                for i in &a { for j in &b { n += 1; assert!((*i - *j).abs() as f32 * 0.001 > lay.stone * 0.4, "{style:?}: a joint through both courses") } }
            }
            assert!(n > 4, "{style:?}: {n}");
        }
    }
}
/// Tiles that cannot be shifted say so, and nonsense does not panic.
#[test]
fn laying_knows_its_limits() {
    let wall = |style, x, y| SheetParams { material: Material::Masonry(Masonry::of(style, RockKind::Granite)), metres: Vec2::new(x, y), ..Default::default() };
    assert!(SheetParams { material: Material::Road(Road::default()), ..Default::default() }.laying().is_none());
    assert!(wall(Style::Rubble, 2.0, 0.9).laying().is_none() && wall(Style::Cut, 2.0, 0.8).laying().is_none());
    assert!(wall(Style::Cut, 0.0, 5.0).laying().is_none() && wall(Style::Cut, 20.0, f32::NAN).laying().is_none());
    assert!(wall(Style::Brick, 20.0, 9000.0).laying().is_none(), "too many bands to count");
    assert!(wall(Style::Cut, 20.0, 5.0).spread(Vec2::new(0.0, 60.0), 64).is_none());
    for far in [Vec2::new(0.0, 4e8), Vec2::splat(-1e30)] {
        wall(Style::Brick, 20.0, 5.0).laying().unwrap().taps(far);
        SheetParams { material: Material::Cliff(Cliff::default()), ..Default::default() }.laying().unwrap().taps(far);
    }
    let odd = SheetParams { material: Material::Cliff(Cliff { cracks: -0.01, ledges: -1.0, age: -1.0, ..Default::default() }), texture_size: 128, ..Default::default() }.broad_over(Vec2::new(60.0, 30.0), 128);
    assert!(odd.mean().min_element() > 0.05 && odd.mean().is_finite() && odd.height.high.is_finite(), "{}", odd.mean());
}
/// The shader only sees `uniform()`. Whatever slip somebody sets, it must read the tile where Rust reads it.
#[test]
fn slip_is_the_same_for_the_shader() {
    let lay = SheetParams { material: Material::Cliff(Cliff::of(RockKind::Limestone)), metres: Vec2::splat(16.0), ..Default::default() }.laying().unwrap();
    let spots = |l: Laying| -> Vec<Vec2> { (0..400).flat_map(|i| l.taps(Vec2::new(i as f32 * 1.37, i as f32 * 0.73)).map(|t| t.uv)).collect() };
    let still = spots(Laying { slip: 0.0, ..lay });
    for slip in [-1.0, -0.0, 0.0, 1.0, 16.0, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        let l = Laying { slip, ..lay };
        let sent = l.uniform()[1].x;
        assert!(sent.is_finite() && sent >= 0.0, "slip {slip} goes out as {sent}");
        // Rust with the slip that was sent is what the shader does.
        assert_eq!(spots(l), spots(Laying { slip: sent, ..lay }), "slip {slip}");
        assert_eq!(spots(l) == still, !(slip.is_finite() && slip > 0.0), "slip {slip}");
    }
}
/// More than a cliff can use does no more than the most it can use, in the wide layer as well as up close.
#[test]
fn cliff_limits_hold_in_the_wide_layer() {
    for kind in [RockKind::Limestone, RockKind::Granite] {
        let sheets = |ledges, cracks, age| {
            let p = SheetParams { material: Material::Cliff(Cliff { ledges, cracks, age, ..Cliff::of(kind) }), metres: Vec2::splat(16.0), growth: Growth::NONE, texture_size: 128, ..Default::default() };
            let s = p.spread(Vec2::new(60.0, 30.0), 128).unwrap();
            [p.broad_over(Vec2::new(60.0, 30.0), 128), s.wide, s.near]
        };
        let most = sheets(4.0, 3.0, 1.0);
        for (ledges, cracks, age) in [(1e9, 1e9, 1e9), (f32::INFINITY, f32::INFINITY, f32::INFINITY), (f32::INFINITY, 3.0, 1.0), (4.0, 1e9, 1.0), (4.0, 3.0, 1e9)] {
            for (name, a, b) in sheets(ledges, cracks, age).iter().zip(&most).zip(["broad", "wide", "near"]).map(|((a, b), n)| (n, a, b)) {
                let what = format!("{kind:?} {name} with ledges {ledges}, cracks {cracks}, age {age}");
                assert!((a.height.low, a.height.high) == (b.height.low, b.height.high) && a.height.data == b.height.data, "{what}: {} to {} m, not {} to {} m", a.height.low, a.height.high, b.height.low, b.height.high);
                assert!(a.tex.albedo.mips[0] == b.tex.albedo.mips[0] && a.tex.normal.mips[0] == b.tex.normal.mips[0], "{what}: colour or normals differ");
                for n in a.tex.normal.mips[0].chunks_exact(4) {
                    let long = Vec3::new(n[0] as f32, n[1] as f32, n[2] as f32) / 127.5 - 1.0;
                    assert!((long.length() - 1.0).abs() < 0.02, "{what}: a normal is {} long", long.length());
                }
            }
        }
    }
}
/// Moss has causes: the foot of the wall, water from above, joints. No band can cut it, and it does not fade away with distance.
#[test]
fn moss_grows_where_it_is_damp() {
    let p = SheetParams { metres: Vec2::new(8.0, 4.0), texture_size: 1024, growth: Growth { moss: 0.45, ..Default::default() }, ..Default::default() };
    let whole = Vec2::new(24.0, 12.0);
    let s = p.spread(whole, 1024).unwrap();
    // Neither layer has moss painted on, so nothing can be cut when the tile shifts.
    for m in [&s.near.mask, &s.wide.mask] { assert!(m.mips[0].chunks_exact(4).all(|m| m[3] == 0)) }
    let read = |t: &artifactgen::Tex, uv: Vec2, l: usize, k: usize| { let (w, h) = ((t.size as usize >> l).max(1), (t.height as usize >> l).max(1)); t.mips[l][(((uv.y.rem_euclid(1.0) * h as f32) as usize).min(h - 1) * w + ((uv.x.rem_euclid(1.0) * w as f32) as usize).min(w - 1)) * 4 + k] as f32 / 255.0 };
    // How much moss there is between two heights, on places that `want` picks by their joints. `l`: level of the near tile.
    let share = |lo: f32, hi: f32, l: usize, want: &dyn Fn(f32) -> bool| {
        let (mut sum, mut n) = (0.0, 0.0);
        for i in 0..40_000 {
            let at = Vec2::new((i as f32 * 0.618_034).fract() * whole.x, whole.y - lo - (hi - lo) * (i as f32 + 0.5) / 40_000.0);
            let t = s.laying.taps(at)[0];
            if !want(read(&s.near.mask, t.uv, 0, 0)) { continue }
            sum += moss(read(&s.wide.tex.orm, at / whole, 0, 2), read(&s.near.tex.orm, t.uv, l, 2), 0.0078 * (1 << l) as f32).1;
            n += 1.0;
        }
        sum / n
    };
    let any = |_: f32| true;
    let (foot, middle, top) = (share(0.0, 0.5, 0, &any), share(4.0, 8.0, 0, &any), share(11.5, 12.0, 0, &any));
    assert!(foot > 0.25 && middle < 0.06 && top > middle * 2.0 && top < foot, "foot {foot}, middle {middle}, top {top}");
    let (joints, faces) = (share(0.2, 1.2, 0, &|r| r > 0.7), share(0.2, 1.2, 0, &|r| r < 0.2));
    assert!(joints > faces * 1.5, "joints {joints}, faces {faces}");
    for (lo, hi) in [(0.0, 1.0), (0.5, 2.0)] {
        let (near, far) = (share(lo, hi, 0, &any), share(lo, hi, 4, &any));
        assert!((near - far).abs() < 0.10, "from {lo} m: {near} near by, {far} from afar");
    }
    let bare = SheetParams { growth: Growth::default(), texture_size: 256, ..p }.spread(whole, 256).unwrap();
    assert!([&bare.near, &bare.wide].iter().all(|s| s.tex.orm.mips[0].chunks_exact(4).all(|c| c[2] == 0)), "no moss asked, none given");
}
/// Slate splits along steep planes: two metres down for each metre along. The pieces of a laid slate cliff must meet along those
/// planes, and inside a band the planes must run on from one piece to the next.
#[test]
fn slate_is_laid_along_its_splits() {
    let p = SheetParams { material: Material::Cliff(Cliff::of(RockKind::Slate)), metres: Vec2::splat(32.0), ..Default::default() };
    let lay = p.laying().unwrap();
    let down = Vec2::new(1.0, 2.0).normalize();
    // Which plane of the tile a place shows, against the plane it lies in: the same for a whole band.
    let plane = |t: &Tap, at: Vec2| { let s = t.uv * lay.metres - lay.place(at).0; (s.y - 2.0 * s.x).rem_euclid(32.0) };
    let far = |a: f32, b: f32| { let d = (a - b).rem_euclid(32.0); d.min(32.0 - d) > 0.02 };
    // Follows a line in the bent bands, and counts how often the plane changes.
    let count = |from: Vec2, dir: Vec2| {
        let (mut n, mut last) = (0, None);
        for i in 0..6000 {
            let want = from + dir * 0.01 * i as f32;
            let mut at = want;
            for _ in 0..4 { at += want - lay.place(at).0 }
            let top = lay.taps(at).into_iter().max_by(|a, b| a.weight.total_cmp(&b.weight)).unwrap();
            let now = plane(&top, at);
            if last.is_some_and(|l| far(l, now)) { n += 1 }
            last = Some(now);
        }
        n
    };
    // Every border, the ends of pieces too: steps to a place's neighbours along the splits change the piece far less often.
    let piece = |at: Vec2| { let top = lay.taps(at).into_iter().max_by(|a, b| a.weight.total_cmp(&b.weight)).unwrap(); shift(&top, at, &lay) };
    let ends = |dir: Vec2| (0..60_000).filter(|i| { let at = Vec2::new((i % 300) as f32 * 0.37 - 50.0, (i / 300) as f32 * 0.41 - 40.0); let (a, b) = (piece(at), piece(at + dir * 0.25)); (a.0 - b.0).abs() > 3 && (a.0 - b.0).abs() < 31_997 }).count();
    let (with, against) = (ends(down), ends(Vec2::new(-down.y, down.x)));
    assert!(with * 3 < against && against > 2000, "{with} pieces end along the splits, {against} across them");
    let (mut along, mut across) = (0, 0);
    for line in 0..40 {
        let from = Vec2::new(line as f32 * 3.7 - 70.0, line as f32 * 1.3 - 30.0);
        along += count(from, down);
        across += count(from, Vec2::new(-down.y, down.x));
    }
    assert!(across > 200, "only {across} changes across the slabs");
    // A line that runs beside a ragged border may still touch it.
    assert!(along * 4 < across, "{along} changes along the slabs, {across} across them");
}
/// Stones of one wall differ as much as asked: in hue only when `vary` is high. Their shape stays.
#[test]
fn stones_differ_as_much_as_asked() {
    let with = |style, vary: Option<f32>| {
        let m = Masonry::of(style, RockKind::Sandstone);
        generate_sheet(&SheetParams { material: Material::Masonry(Masonry { vary: vary.unwrap_or(m.vary), ..m }), metres: Vec2::splat(if style == Style::Brick { 2.0 } else { 8.0 }), texture_size: 512, growth: Growth::NONE, ..Default::default() })
    };
    let spread = |v: Vec<f32>| { let mean = v.iter().sum::<f32>() / v.len() as f32; (v.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / v.len() as f32).sqrt() };
    // Stone differs in hue: red against blue on places as large as a stone. Brick differs in how burnt it is: red, away from joints.
    let hue = |s: &Sheet| spread(s.tex.albedo.mips[4].chunks_exact(4).map(|c| c[0] as f32 / c[2] as f32).collect());
    let burnt = |s: &Sheet| spread(s.tex.albedo.mips[0].chunks_exact(4).zip(s.mask.mips[0].chunks_exact(4)).filter(|c| c.1[0] < 80).map(|c| c.0[0] as f32).collect());
    for (style, less) in [(Style::Cut, 0.6), (Style::Brick, 0.85)] {
        let [none, usual, full] = [Some(0.0), None, Some(1.0)].map(|v| with(style, v));
        let hue = |s: &Sheet| if style == Style::Brick { burnt(s) } else { hue(s) };
        assert!(hue(&none) < hue(&full) * less, "{style:?}: {} at 0, {} at 1", hue(&none), hue(&full));
        if style == Style::Cut { assert!(hue(&usual) < hue(&full) * 0.75, "{} is not calm, 1 gives {}", hue(&usual), hue(&full)) }
        assert!(none.height.data == full.height.data && usual.tex.normal.mips[0] == full.tex.normal.mips[0]);
    }
}
/// One strength for the relief: height, slopes and shade all follow it, the pattern stays.
#[test]
fn relief_has_a_strength() {
    for material in [Material::Masonry(Masonry::default()), Material::Cliff(Cliff::of(RockKind::Granite))] {
        let with = |relief| generate_sheet(&SheetParams { material: material.clone(), relief, metres: Vec2::splat(6.0), texture_size: 512, growth: Growth::NONE, ..Default::default() });
        let (full, calm, flat) = (with(1.0), with(0.6), with(-1.0));
        let deep = |s: &Sheet| s.height.high - s.height.low;
        assert!((deep(&calm) / deep(&full) - 0.6).abs() < 0.01 && deep(&flat) < 1e-4);
        // Mean slope from the normal map, away from the steepest places.
        let slope = |s: &Sheet| s.tex.normal.mips[0].chunks_exact(4).map(|c| { let n = Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32) / 127.5 - 1.0; (n.x / n.z.max(0.05)).abs().min(2.0) }).sum::<f32>();
        let ratio = slope(&calm) / slope(&full);
        assert!((0.5..0.75).contains(&ratio), "{material:?}: slopes {ratio}");
        let shut = |s: &Sheet| s.tex.orm.mips[0].chunks_exact(4).map(|c| 255.0 - c[0] as f32).sum::<f32>();
        assert!(shut(&calm) < shut(&full) * 0.8 && shut(&flat) < 1.0, "{material:?}: shade {} of {}", shut(&calm), shut(&full));
    }
}
/// Moss is part of the relief: a flat sheet stays flat below it, and a calm one has calm cushions.
#[test]
fn moss_follows_the_relief() {
    let deep = |relief| {
        // Smooth steel, so what stands out is moss.
        let material = Material::Metal(Metal { plate: Vec2::ZERO, dents: 0.0, rust: 0.0, ..Default::default() });
        let s = generate_sheet(&SheetParams { material, relief, metres: Vec2::splat(2.0), texture_size: 256, growth: Growth { moss: 1.0, ..Growth::NONE }, ..Default::default() });
        assert!(s.mask.mips[0].chunks_exact(4).any(|m| m[3] > 200), "no moss to look at");
        s.height.high - s.height.low
    };
    let (full, calm, flat) = (deep(1.0), deep(0.6), deep(0.0));
    assert!(full > 0.005 && flat < 1e-4 && (calm / full - 0.6).abs() < 0.02, "{full} m at 1, {calm} at 0.6, {flat} at 0");
}
/// A sheet used alone knows no foot, but it knows which rims look up, and moss sits there.
#[test]
fn moss_on_one_layer_sits_on_upper_rims() {
    for style in [Style::Cut, Style::Rubble] {
        let p = SheetParams { material: Material::Masonry(Masonry::of(style, RockKind::Limestone)), metres: Vec2::splat(4.0), texture_size: 512, relief: 0.6, growth: Growth { moss: 0.6, ..Growth::NONE }, ..Default::default() };
        let (s, bare) = (generate_sheet(&p), generate_sheet(&SheetParams { growth: Growth::NONE, ..p.clone() }));
        let (mut up, mut down) = ((0.0, 0.0), (0.0, 0.0));
        for (m, n) in s.mask.mips[0].chunks_exact(4).zip(bare.tex.normal.mips[0].chunks_exact(4)) {
            // Joints hold moss on either side, so only stone counts. Green points up.
            if m[0] > 128 { continue }
            let to = if n[1] > 190 { &mut up } else if n[1] < 65 { &mut down } else { continue };
            *to = (to.0 + m[3] as f32 / 255.0, to.1 + 1.0);
        }
        let (up, down) = (up.0 / up.1, down.0 / down.1);
        assert!(up > down * 1.3, "{style:?}: {up} on upper rims, {down} on lower ones");
    }
}
/// Settings saved before `vary` came had stones as mixed as 1 gives, brick too. New ones start calm.
#[test]
fn old_settings_keep_their_colours() {
    let old: Masonry = serde_json::from_str(r#"{"style":"Brick"}"#).unwrap();
    assert_eq!((old.vary, old.style), (1.0, Style::Brick));
    assert_eq!(serde_json::from_str::<Masonry>(r#"{"style":"Cut"}"#).unwrap().vary, 1.0);
    assert_eq!((Masonry::default().vary, Masonry::of(Style::Brick, RockKind::Granite).vary), (0.3, 1.0));
    let new = Masonry { vary: 0.4, ..Default::default() };
    assert_eq!(serde_json::from_str::<Masonry>(&serde_json::to_string(&new).unwrap()).unwrap(), new);
}
/// Numbers without sense give a sheet all the same: no panic, and normals that still have a length.
#[test]
fn sheets_survive_nonsense() {
    let sound = |s: &Sheet, what: &str| {
        assert!(s.height.low.is_finite() && s.height.high.is_finite() && s.mean().is_finite(), "{what}");
        let long = |c: &[u8]| (Vec3::new(c[0] as f32, c[1] as f32, c[2] as f32) / 127.5 - 1.0).length();
        assert!(s.tex.normal.mips[0].chunks_exact(4).all(|c| (long(c) - 1.0).abs() < 0.05), "{what}: broken normals");
    };
    let cliff = |c: Cliff| SheetParams { material: Material::Cliff(c), metres: Vec2::splat(8.0), texture_size: 64, ..Default::default() };
    let granite = Cliff::of(RockKind::Granite);
    for wide in [1e-7, 1e-5, 0.0, -1.0, f32::NAN, f32::INFINITY] {
        sound(&cliff(granite.clone()).broad_over(Vec2::new(wide, 8.0), 64), &format!("{wide} m wide"));
        sound(&SheetParams { metres: Vec2::new(wide, 8.0), ..cliff(granite.clone()) }.broad(64), &format!("{wide} m wide, repeating"));
        sound(&generate_sheet(&SheetParams { metres: Vec2::new(8.0, wide), ..cliff(granite.clone()) }), &format!("{wide} m tall"));
    }
    for block in [0.0, -1.0, f32::NAN, f32::INFINITY] {
        sound(&generate_sheet(&cliff(Cliff { block, ..granite.clone() })), &format!("blocks of {block} m"));
        let wall = Material::Masonry(Masonry { block: Vec2::splat(block), ..Default::default() });
        sound(&generate_sheet(&SheetParams { material: wall, ..cliff(granite.clone()) }), &format!("stones of {block} m"));
    }
    for relief in [1e30, f32::INFINITY, f32::NAN] {
        sound(&generate_sheet(&SheetParams { relief, ..cliff(granite.clone()) }), &format!("relief {relief}"));
    }
    // A long strip, since the largest picture takes long.
    let s = generate_sheet(&SheetParams { metres: Vec2::new(128.0, 1.0), texture_size: u32::MAX, ..cliff(granite) });
    assert_eq!((s.height.width, s.height.height), (8192, 64));
}
/// Shaders divide by the average colour, so it is never zero.
#[test]
fn a_black_cliff_has_a_colour_to_divide_by() {
    let p = SheetParams { material: Material::Cliff(Cliff { tint: Vec3::new(1.0, 0.0, 0.0), ..Default::default() }), growth: Growth::NONE, texture_size: 64, ..Default::default() };
    assert!(p.spread(Vec2::splat(60.0), 64).unwrap().mean.min_element() > 0.0);
    assert!(p.broad(64).mean().min_element() > 0.0);
}

/// Height of a cliff at one place on a tile, without a picture in between.
fn cliff_height(kind: RockKind, seed: u32, variant: u32, metres: Vec2, x: f32, y: f32) -> f32 {
    let s = Space { wrap: Some(metres), seed, variant, least: 0.01 };
    Material::Cliff(Cliff::of(kind)).at(&s, &Spot::flat(x, y)).height
}
/// The highest tear along a line, in metres, and where. Sides of blocks are steep, so half a millimetre may climb a lot. But seen
/// 64 times closer a side climbs 64 times less, and a tear stays as high as it was. Looks closer wherever the line is steep or bends.
fn tear(long: f32, at: impl Fn(f32) -> f32) -> (f32, f32) {
    const STEP: f32 = 0.0005;
    let (mut last, mut climb) = (at(0.0), 0f32);
    let mut worst = (0.0, 0.0);
    // One step past the end, so the place where a tile starts again counts too.
    for i in 1..=(long / STEP) as u32 + 1 {
        let t = i as f32 * STEP;
        let h = at(t);
        let d = h - last;
        if d.abs() > 0.0015 || (d - climb).abs() > 0.0005 {
            let near: Vec<f32> = (0..=64).map(|k| at(t - STEP + k as f32 * STEP / 64.0)).collect();
            let (k, mut up) = near.windows(2).map(|h| (h[1] - h[0]).abs()).enumerate().fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a });
            if up > 0.0003 {
                // Three times more it goes into the half that climbs more, down to a thousandth of a millimetre.
                let (mut a, mut b) = (t - STEP + k as f32 * STEP / 64.0, t - STEP + (k + 1) as f32 * STEP / 64.0);
                for _ in 0..3 {
                    let m = 0.5 * (a + b);
                    let (one, two) = ((at(m) - at(a)).abs(), (at(b) - at(m)).abs());
                    if one > two { (b, up) = (m, one) } else { (a, up) = (m, two) }
                }
            }
            if up > worst.0 { worst = (up, t) }
        }
        (last, climb) = (h, d);
    }
    worst
}
#[test]
fn a_tear_is_told_from_a_steep_side() {
    let ramp = |t: f32| 12.0 * (0.02 - (t - 0.5).abs()).max(0.0);
    assert!(tear(1.0, ramp).0 < 0.0005, "a steep side is no tear");
    for at in [0.2503, 0.4903, 0.5103, 1.0] {
        for step in [0.001, -0.001] {
            let got = tear(1.0, |t| ramp(t) + if t >= at { step } else { 0.0 });
            assert!(got.0 > 0.0008, "missed a tear of a millimetre at {at}: {got:?}");
        }
    }
}
#[test]
fn a_cliff_has_no_torn_faces() {
    use rayon::prelude::*;
    for kind in [RockKind::Limestone, RockKind::Granite] {
        for metres in [Vec2::splat(16.0), Vec2::new(4.0, 8.0)] {
            let worst = (0..64u32).into_par_iter().map(|line| {
                let seed = [50, 1, 2, 3][line as usize % 4];
                let upright = line % 8 >= 4;
                let (long, wide) = if upright { (metres.y, metres.x) } else { (metres.x, metres.y) };
                let off = (line as f32 + 0.37) / 64.0 * wide;
                let (up, at) = tear(long, |t| { let t = t.rem_euclid(long); let (x, y) = if upright { (off, t) } else { (t, off) }; cliff_height(kind, seed, 7, metres, x, y) });
                (up, at, off, seed)
            }).reduce(|| (0.0, 0.0, 0.0, 0), |a, b| if b.0 > a.0 { b } else { a });
            assert!(worst.0 < 0.0005, "{kind:?} {metres}: height jumps by {} m at {} on line {} of seed {}", worst.0, worst.1, worst.2, worst.3);
        }
    }
}
/// What is baked must agree as well: the pixels at the rim look further in for smoothing, normals, occlusion and streaks.
#[test]
fn baked_cliff_variants_agree_at_the_rim() {
    let damp = Growth { moss: 0.5, ..Growth::NONE };
    for kind in [RockKind::Limestone, RockKind::Granite] {
        for (metres, seed, size, growth) in [(Vec2::splat(16.0), 2, 64, Growth::NONE), (Vec2::splat(16.0), 2, 2048, Growth::NONE), (Vec2::splat(8.0), 5, 1024, damp.clone()), (Vec2::new(18.0, 9.0), 3, 1024, damp.clone())] {
            let bake = |variant| generate_sheet(&SheetParams { material: Material::Cliff(Cliff::of(kind)), metres, seed, variant, growth: growth.clone(), texture_size: size, ..Default::default() });
            let (a, b) = (bake(0), bake(7));
            let (w, h) = (a.height.width as usize, a.height.height as usize);
            let rim: Vec<usize> = (0..w).flat_map(|i| [i, (h - 1) * w + i]).chain((0..h).flat_map(|i| [i * w, i * w + w - 1])).collect();
            let high = |s: &Sheet, o: usize| s.height.metres((o % w) as u32, (o / w) as u32);
            let height = rim.iter().map(|&o| (high(&a, o) - high(&b, o)).abs()).fold(0.0, f32::max);
            let most = |a: &artifactgen::Tex, b: &artifactgen::Tex| rim.iter().flat_map(|&o| (0..3).map(move |c| o * 4 + c)).map(|o| a.mips[0][o].abs_diff(b.mips[0][o])).max().unwrap();
            let got = (height, most(&a.tex.normal, &b.tex.normal), most(&a.tex.albedo, &b.tex.albedo), most(&a.tex.orm, &b.tex.orm));
            let what = format!("{kind:?} {metres} m, {w} by {h}: height {} m, normal {}, colour {}, orm {} of 255", got.0, got.1, got.2, got.3);
            println!("{what}");
            assert!(got.0 < 0.001 && got.1 <= 3 && got.2 <= 6 && got.3 <= 8, "rims differ: {what}");
        }
    }
}
/// Any two variants may lie side by side, so they agree along the whole rim, at its worst spot too.
#[test]
fn cliff_variants_agree_at_the_worst_spot() {
    use rayon::prelude::*;
    for kind in [RockKind::Limestone, RockKind::Granite] {
        let w = 16.0;
        let worst = (0..80_000u32).into_par_iter().map(|i| {
            let (seed, t) = ([50, 1, 2, 3][i as usize % 4], i as f32 / 80_000.0 * w);
            [(0.002, t), (w - 0.002, t), (t, 0.002), (t, w - 0.002)].iter().map(|&(x, y)| (cliff_height(kind, seed, 0, Vec2::splat(w), x, y) - cliff_height(kind, seed, 7, Vec2::splat(w), x, y)).abs()).fold(0.0, f32::max)
        }).reduce(|| 0.0, f32::max);
        assert!(worst < 0.001, "{kind:?}: variants differ by {worst} m at the rim");
        let inside = (0..2000).map(|i| (cliff_height(kind, 1, 0, Vec2::splat(w), 8.0 + (i % 40) as f32 * 0.1, 5.0 + (i / 40) as f32 * 0.1) - cliff_height(kind, 1, 7, Vec2::splat(w), 8.0 + (i % 40) as f32 * 0.1, 5.0 + (i / 40) as f32 * 0.1)).abs()).fold(0.0, f32::max);
        assert!(inside > 0.01, "{kind:?}: variants are the same");
    }
}
/// Every step of `ledges` and `cracks` shows, from nothing to twice the usual.
#[test]
fn cliff_settings_work_over_their_whole_range() {
    for kind in [RockKind::Limestone, RockKind::Granite] {
        let bake = |c: Cliff| generate_sheet(&SheetParams { material: Material::Cliff(c), metres: Vec2::splat(16.0), growth: Growth::NONE, texture_size: 512, ..Default::default() });
        let apart = |a: &Sheet, b: &Sheet| { let n = a.height.width * a.height.height; (0..n).map(|i| (a.height.metres(i % a.height.width, i / a.height.width) - b.height.metres(i % a.height.width, i / a.height.width)).abs() as f64).sum::<f64>() / n as f64 };
        let l = [0.0, 0.5, 1.0, 2.0].map(|ledges| bake(Cliff { ledges, ..Cliff::of(kind) }));
        let c = [0.0, 0.7, 1.5, 2.0].map(|cracks| bake(Cliff { cracks, ..Cliff::of(kind) }));
        for k in 0..3 {
            let a = apart(&l[k], &l[k + 1]);
            assert!(a > 5e-4, "{kind:?}: ledges do nothing at step {k}: {a}");
        }
        // How much of the sky open joints take away. The mask counts closed joints as well, so it can't tell.
        let shut = |s: &Sheet| s.tex.orm.mips[0].chunks_exact(4).map(|p| 255.0 - p[0] as f64).sum::<f64>();
        let open = c.each_ref().map(shut);
        println!("{kind:?} cracks {open:?}");
        // Age rounds the lips.
        let (new, old) = (bake(Cliff { age: 0.0, ..Cliff::of(kind) }), bake(Cliff { age: 1.0, ..Cliff::of(kind) }));
        assert!(apart(&new, &old) > 1e-3, "{kind:?}: age leaves the shape alone");
        // Even at the far ends of all settings at once it stays a wall.
        for (ledges, cracks, age) in [(1e9, 1e9, 1e9), (0.0, 1e9, 0.0), (1e9, 0.0, 1.0), (0.0, 0.0, 0.0)] {
            let s = bake(Cliff { ledges, cracks, age, ..Cliff::of(kind) });
            let deep = s.height.high - s.height.low;
            assert!(deep > 0.3 && deep < 4.0, "{kind:?} with ledges {ledges}, cracks {cracks}, age {age} is {deep} m deep");
            assert!(s.tex.albedo.mips[0].chunks_exact(4).any(|p| p[0] > 40), "{kind:?} with ledges {ledges}, cracks {cracks}, age {age} is black");
        }
        assert!(open.windows(2).all(|o| o[1] > o[0] * 1.03), "{kind:?}: cracks do nothing: {open:?}");
    }
}
/// Steps too steep for the grid are smoothed. Normals, export and occlusion must all see that, whatever the relief is.
#[test]
fn a_cliff_has_one_height_for_everything() {
    for kind in [RockKind::Limestone, RockKind::Granite] {
        let bake = |relief: f32| generate_sheet(&SheetParams { material: Material::Cliff(Cliff::of(kind)), metres: Vec2::splat(16.0), growth: Growth::NONE, texture_size: 512, relief, ..Default::default() });
        let (a, b) = (bake(1.0), bake(0.99999));
        let height = (0..512 * 512).map(|i| (a.height.metres(i % 512, i / 512) - b.height.metres(i % 512, i / 512)).abs()).fold(0.0, f32::max);
        let normal = a.tex.normal.mips[0].iter().zip(&b.tex.normal.mips[0]).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(height < 1e-4 && normal <= 1, "{kind:?}: heights differ by {height} m and normals by {normal} of 255");
    }
}
/// Occlusion comes from the height and from nothing else: what is flat sees the whole sky.
#[test]
fn a_flat_cliff_has_no_shade() {
    let base = SheetParams { metres: Vec2::splat(8.0), texture_size: 256, seed: 2, ..Default::default() };
    for kind in RockKind::ALL {
        for (sheet, cliff) in [(0.0, 1.0), (1.0, 0.0)] {
            let s = generate_sheet(&SheetParams { relief: sheet, material: Material::Cliff(Cliff { relief: cliff, ..Cliff::of(kind) }), ..base.clone() });
            assert!(s.tex.orm.mips[0].chunks_exact(4).all(|c| c[0] == 255), "{kind:?} keeps shade without relief");
        }
    }
}
/// Others build a `Look` by hand, field by field. A new field would break them.
#[test]
fn a_look_keeps_its_fields() {
    let Look { color, height, rough, metal, grip } = Look { color: Vec3::ONE, height: 0.0, rough: 0.5, metal: 0.0, grip: 0.0 };
    assert!(color == Vec3::ONE && height + metal + grip == 0.0 && rough == 0.5);
}
