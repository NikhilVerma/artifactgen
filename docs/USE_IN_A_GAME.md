# Try artifactgen in your game

You are an agent working on a Bevy game. This file is all you need. Please make some rocks and ground plants for your game, check that they work, and send back the feedback form at the end.

**What it is.** Rust code that makes rocks, soil and small ground plants from a seed and some settings. No scans and no downloaded textures. You get triangle meshes with colour, normal and roughness textures.

**Where it is.** https://github.com/NikhilVerma/artifactgen. MIT licence. If you ship it, ship `THIRD_PARTY.md` too.

**State.** Early and changing. The API may move. It is good enough to try, not to ship.

## 1. Requirements

- Bevy **0.20.x** and Rust edition 2024. Other Bevy versions will not compile.
- Mac or Windows. Development happens on a Mac. Everything type-checks for Windows, and a game on Windows has built and run an older version of the core crate.
- Units are metres, Y is up. A rock stands on `y = 0`.

## 2. Add it

```toml
[dependencies]
bevy_artifactgen = { git = "https://github.com/NikhilVerma/artifactgen", tag = "v0.2.0" }

# Baking is heavy maths. Without this, debug builds are very slow.
[profile.dev.package."*"]
opt-level = 3
```

`bevy_artifactgen` re-exports the generator as `bevy_artifactgen::artifactgen`, so one dependency is enough.
Add `CoverPlugin` to your app if you use plants: it holds the wind shader. Add `StonePlugin` if you use `upload_stone` or `upload_family`.
Games with their own renderer need only the core crate, `crates/artifactgen`. It does not know about Bevy.

## 3. A complete example

This exact code was built and run as a separate project against Bevy 0.20.1 on a Mac. It bakes in the background, then spawns a rock, soil and plants that keep clear of the rock.

```rust
use bevy::prelude::*;
use bevy::tasks::{AsyncComputeTaskPool, Task, block_on, poll_once};
use bevy_artifactgen::artifactgen::{cover::*, glam::Vec2 as V2, rock::*};
use bevy_artifactgen::{cover::*, *};

struct Baked { rock: RockAsset, layers: Vec<ecology::Layer>, covers: Vec<CoverAsset>, ground: Ground, plants: Vec<ecology::Plant> }
#[derive(Resource)]
struct Baking(Task<Baked>);

fn bake() -> Baked {
    // A box in metres: x, height, z. The size also decides how worn and cracked the rock is.
    let want = RockParams::fit(RockKind::Granite, bevy_artifactgen::artifactgen::glam::Vec3::new(1.2, 0.8, 1.0), 7).unwrap();
    // Loads from the folder, or bakes once and keeps it there. Textures come out packed for the GPU.
    let rock = generate_cached(&want.bare(), std::path::Path::new("rock_cache")).unwrap();
    let ground = generate_ground(&GroundParams { texture_size: 2048, ..Default::default() });
    let layer = |species, amount| ecology::Layer { plant: CoverParams { species, ..Default::default() }, amount };
    let layers = vec![layer(Species::Meadow, 0.5), layer(Species::Clover, 0.3)];
    let covers = layers.iter().map(|l| generate_cover(&l.plant)).collect();
    // Keeps plants out of the rock.
    let block = ecology::Obstacle::trace(V2::ZERO, rock.lods[0].mesh.pos.iter().copied(), 0.1);
    let plants = ecology::plant(&ecology::Site { radius: 4.0, ..Default::default() }, &layers, &ground, &[block]);
    Baked { rock, layers, covers, ground, plants }
}
fn main() {
    App::new().add_plugins((DefaultPlugins, CoverPlugin, StonePlugin)).add_systems(Startup, setup).add_systems(Update, spawn.run_if(resource_exists::<Baking>)).run();
}
fn setup(mut cmd: Commands) {
    cmd.spawn((Camera3d::default(), Transform::from_xyz(2.2, 1.1, 2.2).looking_at(Vec3::Y * 0.3, Vec3::Y)));
    cmd.spawn((DirectionalLight { shadow_maps_enabled: true, ..default() }, Transform::from_xyz(2.0, 3.0, 1.0).looking_at(Vec3::ZERO, Vec3::Y)));
    cmd.insert_resource(Baking(AsyncComputeTaskPool::get().spawn(async { bake() })));
}
fn spawn(mut cmd: Commands, mut job: ResMut<Baking>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, mut leaf: ResMut<Assets<CoverMaterial>>, mut stones: ResMut<Assets<StoneMaterial>>, mut images: ResMut<Assets<Image>>, time: Res<Time>) {
    let Some(b) = block_on(poll_once(&mut job.0)) else { return };
    info!("baked after {:.1} s, {} plants of {} kinds", time.elapsed_secs(), b.plants.len(), b.layers.len());
    // The game's own ground climbs the foot of the rock and lies on its top.
    let soil = images.add(to_image(&b.ground.tex.albedo, true));
    let place = Place { ground: Color::WHITE, texture: Some((soil, b.ground.params.size)), foot: 0.35, top: 0.15, ..default() };
    let rock = upload_stone(&b.rock, &place, None, &mut meshes, &mut stones, &mut images);
    spawn_rock(&mut cmd, &rock, Transform::from_xyz(0.0, -0.05, 0.0), 1.0);
    // The ground tile repeats. Three by three tiles cover six metres.
    let mesh = meshes.add(to_mesh(&b.ground.mesh, false));
    let soil = to_material(&b.ground.tex, &mut images, true);
    let soil = mats.add(soil);
    let size = b.ground.params.size;
    for (x, z) in (-2..=2).flat_map(|x| (-2..=2).map(move |z| (x, z))) {
        cmd.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(soil.clone()), Transform::from_xyz(x as f32 * size, 0.0, z as f32 * size)));
    }
    let covers: Vec<_> = b.covers.iter().map(|c| upload_cover(c, &mut meshes, &mut leaf, &mut images)).collect();
    for p in &b.plants {
        spawn_cover(&mut cmd, &covers[p.layer], p.variant, Transform { translation: p.pos, rotation: p.rot, scale: Vec3::splat(p.scale) }, 1.0);
    }
    cmd.remove_resource::<Baking>();
}
```

The rules that matter:

1. **Never bake on the frame.** It takes seconds. Use a task, a loading screen or a build step.
2. **Bake once, spawn many.** Upload an asset once, then reuse its handles. Turn and scale the copies.
3. **Use `spawn_rock` and `spawn_cover`.** They set up levels of detail. Spawning `variants[v][0]` yourself draws every plant at full detail and will be slow. To add your own components to each part, use `cover_parts`; add `NotShadowCaster` when it tells you to.
4. **If your main camera draws to an image, add Bevy's `ShadowLodOrigin` to it.** Without it, Bevy 0.20.1 picks the level of detail for sun shadows from another camera, and rocks lose their shadow.
5. **Keep cameras off render layer 31** (`SHADOW_ONLY`). Near plants cast shadows through light stand-ins on that layer. `CoverPlugin` adds the layer to every sun, point and spot light. If near plants have no shadow, a light lost that layer.
6. **The same settings and seed give the same asset** in the same build and environment. Between Mac, Windows and Linux positions and mesh counts can change.

### The same asset on every computer

Each system works out sines and powers in its own way, and the last digit can differ. We grew the bare wood of 270 trees with such differences put in, on one Mac. No tree got other limbs, and nearly all stayed within 1 mm. The worst place moved 6 cm, on a 20 m oak. On a few oaks a single spray of leaves came or went, and once two thin twigs did.

Nine whole trees kept their triangle counts, and so did one wall and one rock. The wall and its fallen blocks stayed within 0.001 mm; its loose chips had two corners fewer. **Pieces of a broken rock end up elsewhere**, because small differences grow while they tumble: 2 to 8 cm apart for a rock 1.2 m wide in eight pieces.

We have not compared the colours and pictures of any asset, nor plants, cliffs and other rocks and walls.

- **Several players:** bake on one computer and send the mesh to the others. Let one computer work out how rocks fall, too.
- **Saved games:** save positions, never the numbers of corners or leaves.

## 4. Settings

**Rocks: ask for a box in metres.**

```rust
let rock = generate(&RockParams::fit(RockKind::Granite, Vec3::new(2.4, 1.5, 1.9), seed)?)?;  // x, height, z
```

- The rock fills the box exactly, at every level of detail. It stands on `y = 0`, in the middle of x and z.
- Both calls return a `RockError` that says why, never an empty rock. The longest side can be 5 mm to 60 m, and the shortest at least 1/12 of the longest.
- The size decides the look:

| Longest side | What you get |
|---|---|
| under 6 cm | A smooth pebble, no open cracks |
| 6 to 25 cm | A rounded cobble, hairline cracks at most |
| 25 cm to 1 m | Some broken faces, worn edges |
| 1 to 3 m | Lost blocks, joints, ledges |
| over 3 m | Open joints, stacked blocks |

| Call | For |
|---|---|
| `RockParams::fit(kind, box, seed)` | A rock that suits its size |
| `RockParams::cliff(kind, box, seed)` | A piece of rock wall. Its back, towards -z, is flat |
| `params.in_box(box)` | Your own settings or a preset, in this box |
| `params.suit_size()` | Resets the wear and cracks to suit the size |
| `params.bare()` | No painted soil or dust. Use it with the mask below |

A slab is a flat box, and a standing stone is a tall one. Presets, by name in `presets()`: Granite tor, Granite, fresh break, River cobble, Desert sandstone, Limestone, Basalt, bubbly, Slate, Mossy quartzite, Glacier scratched, Lichen boulder, Cracked granite.

| Setting | What it does |
|---|---|
| `seed` | A new individual |
| `kind` | Granite, Sandstone, Limestone, Basalt, Slate, Quartzite |
| `size`, `shape` | Longest side in metres, and proportions. The finished rock has exactly these |
| `upright` | On: stands as shaped. Off: rolls until it rests, and only the longest side is exact |
| `stacking`, `joint_spacing` | Open joints and the metres between them |
| `patches` | Broad colour patches: bleached tops, damp foot, rust in shelter |
| `breaks` | How many blocks have broken off. 0 is a smooth old stone |
| `flaws`, `stress`, `crack_width` | Number, length and opening (mm) of cracks. Small stones get thinner cracks |
| `weathering`, `rounding` | Age, and how soft the edges are |
| `lichen_color`, `lichen_scale` | 0 pale crusts only, 1 mostly yellow and orange; size of the colonies |
| `lichen`, `moss`, `soil`, `dust`, `wet` | What sits on it, 0 to 1 |
| `scratches` | Glacier scratches |
| `texture_size`, `mesh_resolution`, `lods` | Quality and cost. `fit` picks them by size |

All settings, with comments: `crates/artifactgen/src/rock/mod.rs`.

`moss` grows thick cushions that belong to the rock's mesh and texture. For real moss plants on top, spawn `FeatherMoss` plants at `RockAsset::moss_spots` (position, normal, thickness).

**A boulder with its rubble.** Ten stones of one kind that share one texture:

```rust
let mut family = generate_family(&FamilyParams { sizes: (0.05, 0.6), ..FamilyParams::new(RockKind::Granite, 3) })?;
family.compress();
for p in family.scatter(Some(&rock.lods.last().unwrap().mesh), 4.0, 60, 1) {
    // p.stone, p.pos, p.rot, p.scale. Add your ground's height to p.pos.y.
}
```

In Bevy, `upload_family` gives one handle per stone for `spawn_rock`.

**After an update.** A mesh and its maps belong together. Bake rocks again as a whole: moss swells the mesh, and new versions may lay out the UVs in another way. So never keep an old mesh with new maps, or the other way round. Maps that you painted over our UVs have to be made again too, for every rock whose UVs changed. The changelog says which.

**Making a rock belong to its place.** Every level has a `mask` texture, half the size of the colour:

| Channel | Meaning |
|---|---|
| Red | How readily ground climbs from the foot. 1 at the ground, and hollows fill first |
| Green | Faces up |
| Blue | Hollows and cracks |
| Alpha | Moss |

In Bevy, `upload_stone` with a `Place` does this for you: ground colour or texture, `foot`, `top` and `tint`. It uses forward rendering. For your own shader, read `crates/bevy_artifactgen/src/stone.wesl`; it is short.
Red belongs to the rock as baked. For a rock that rolls, fade the foot out when it starts to move, or its soil line moves with it.

**Big rocks up close.** `generate_detail(kind, seed, 1024)` makes a small repeating texture of the stone's grain. Multiply the rock's colour by twice this colour, and add its normal's x and y to the rock's, in the same tangent space. Scale the rock's UVs by `detail.uv_scale(lod.uv_metres)`. `Detail::strength(texel_mm)` says how much to use. In Bevy, pass `upload_detail(..)` to `upload_stone`.

**Cliffs up close.** A cliff sheet has few pixels per metre, so from 2 m it looks soft. Use the same grain there, laid from three sides by its place in the world, because the sheet stretches on steep places. Fade it out by about 5 m, and keep it off moss with the alpha of `Sheet::mask`. In Bevy: `upload_grained(&sheet.tex, &sheet.mask, &detail, texel_mm, 5.0, ..)`. It is for things that stand still.

**Let a cliff grow over.** Bake the cliff without moss of its own, and hand over its final triangles and its maps:

```rust
let sheet = generate_sheet(&SheetParams { growth: Growth::NONE, ..params });
let mesh = sheet.relief(320, 240);
let grown = overgrow(Host { mesh: &mesh, tex: sheet.tex.clone(), mask: Some(&sheet.mask) }, &Overgrown { amount: 1.0, seed: 7, ..Default::default() })?;
```

- `amount` goes from 0, untouched, to 1, all that can live there. 0.3 looks like a dry place. There is no wetter setting than 1.
- Use UVs from 0 to 1 without repeats, at most two million triangles and unpacked, uncompressed maps. Leave about 16 pixels between islands.
- **Conflicting patches stay bare on every face sharing them.** Isolated groups of up to four texels, including diagonal neighbours, keep the first face’s moss. A small fold on one island may share moss if the face normals are at most 120 degrees apart and the points are within a tenth of the longest side of the mesh bounds, capped at 9 cm. The check samples texel centres at the supplied resolution, so it can miss narrower overlaps.
- Moss thins towards bare patches over at most 0.5% of the longest side, capped at 2 cm. A coarser texel can still show a sharp edge. The taper itself does not count as lost area.
- `grown.skipped_area` estimates the square metres skipped because of collapsed UVs or conflicting spots. `grown.skipped_share` gives the fraction of the surface. Both are zero when growth is turned off. Above 20% the call fails with `GrowError::Collapsed` if collapsed faces alone exceed the limit, otherwise with `GrowError::Overlaps(share)`. The share includes both losses.
- Keep the host mesh tangents, including the fourth component. The added moss follows their green direction on each triangle. For moss already painted by an older version of `overgrow`, run it again on the original host to update the normal map and its smaller copies. Without tangents it assumes positive green points towards smaller V.
- **Panels that meet: join them into one mesh with one picture first**, and grow them together. Grown one by one, water, moss and plants stop at the joint.
- Draw the cliff with `grown.tex` in place of the old maps, and clamp them at the rim, don't repeat them. In Bevy, `upload_grained` does that and adds the grain of the stone.
- `grown.stands` says where each plant stands: `kind` and `variant` pick a mesh from `grown.kinds[kind].variants[variant]`, finest level first. Draw them as instances. Kinds with `cutout` need an alpha cut at one half. Kinds that stand nowhere are not in the list.
- **Switch levels by distance, or it costs far too much.** `kind.end(level, stand.scale)` says up to how many metres a level shows. Fade over about a seventh of that. After the last one draw nothing: the moss in the maps carries on. It rounds sizes to a few steps, so an engine that keeps a table of distances, as Bevy does, never fills it.
- Small moss has its own maps for its last level, in `light`. Cut them at one half, draw front faces only, and dim sky light by red and by `aux.y`. For a material that knows nothing of `aux.y`, take `light.plain()`, with `light.transmission` for the light that comes through. Let that light mesh cast the shadow at every distance, seen only by lights, and let neither level you see cast one. Then the shadow never doubles or goes out where the levels switch.
- If a kind has `shadows`, let that one light mesh cast the shadow at every distance, in place of all levels.
- `low` and `high` of a stand hold all its levels. Use them to cull.
- The plants of one cliff take about 45 MB of meshes and 46 MB of maps, all kinds together. That is unpacked. Block-compress the maps in a game: that takes about a quarter. The example prints the size of each.
- Red in `grown.moss` is the moss. If you lay stone grain on the cliff, put that red into the alpha of the mask, so the grain stays off the moss.
- It takes about two seconds for 16 by 12 metres with 4096 pixels, so do it while loading, not while playing. A larger cliff takes longer. Past some 4000 square metres plants stand further apart, because the places tried have a limit.
- `grown.field` says in `spacing` how far apart its points lie, in metres. 0.09 is normal. More means that the cliff was too large, or its triangles too long and thin, for two million pieces. Then small ledges and thin wet streaks may be missed: split the cliff, or give it more even triangles.

The example `overgrown` in the playground shows all of it.

**Shade at the foot.** Start with engine contact shadows. If you need extra sky occlusion around a rock, wall or trunk, project the red channel of `ground_shade(&far_mesh, 128)` over `metres`, centred on `mid`. Apply it only to sky light. Leave base colour, sunlight and lamps alone. Skip it when the engine already accounts for that occlusion.

**One texture less.** `rock.pack_moss()` copies the moss mask into the blue channel of `orm`, where metal would be. For your own shader only.

**Slopes.** `rock.sink(|x, z| height)` says how far to lower a rock so that its flat underside stays hidden.

**Plants**: `CoverParams`. Species: Lawn, Meadow, DryGrass, Fescue, Clover, Daisy, Dandelion, Plantain, StarMoss, FeatherMoss, Fern, Heather, LeafLitter, Twigs, Gravel, Mushroom, Cones, Needles, RoughGrass, Cranesbill, Oxtongue.

| Setting | What it does |
|---|---|
| `height`, `width`, `density` | Multipliers on the natural size |
| `vigor`, `dryness`, `damage` | Greenness, share of dead leaves, bites and spots |
| `droop`, `flowers`, `wax`, `redness` | Bend, flowers, shine, cold stress |
| `variants` | How many different tufts to make |
| `fungus` | For `Mushroom`: PennyBun, FlyAgaric, Chanterelle, Bonnet, SulphurTuft, Parasol |
| `cap` | For `Mushroom`: another cap outline, such as `Some(Cap::Conical)`. `None` keeps the natural one |
| `rust`, `bloom`, `dew` | For grasses: dead blades go pink-tan as in a wet winter, blue-grey wax on living blades, beads of water |
| `tree` | For `LeafLitter`: leaves of one tree only, `Some(Tree::Beech)`. `None` mixes them |
| `cone`, `open` | For `Cones`: Pine, Spruce or Larch, and how far the scales stand open. 0 is wet and shut, 1 is bone dry |

For mushrooms, `height` stretches the stem, `width` the cap, `density` the number in a clump, `dryness` makes them older, and `damage` adds slug bites and torn rims. For cones, `damage` lets squirrels strip some.
`plant` keeps leaves, twigs and tall moss off mushrooms and cones, and gives each its own room. If you place them yourself, do the same.

**A budget for plants.** `ecology::afford(plants, &covers, area_m2, 200_000.0)` picks the finest level of detail at which 100 m² cost at most that many triangles. If even the lightest is too dear, some plants go and the rest grow a little. It returns the plants and the level to draw them with.

**A whole meadow.** `cover::meadow` carries plants on to the horizon. Bake it once from the same layers as `ecology::plant`:

```rust
let m = Arc::new(meadow(&MeadowParams::default(), &layers, &covers, &soil));   // 3 to 5 s
// Where it grows: 0 bare, 1 full. Paths, rock feet, bare spots.
let density = Density::new(Vec2::splat(-64.0), Vec2::splat(128.0), (512, 512), |p| if on_path(p) { 0.0 } else { 1.0 });

// Bevy: add `CoverPlugin` and `MeadowPlugin`, and put `Walker` on the camera.
let h = upload_meadow(&m, &density, &mut meshes, &mut blades, &mut images);
let ground = turf_materials.add(h.turf(your_ground_material));       // lies over your own ground, by density
let near = covers.iter().map(|c| upload_cover(c, &mut meshes, &mut leaves, &mut images)).collect();
cmd.insert_resource(MeadowField { meadow: m, handles: h, covers: near, density, ground: Box::new(|p| height(p)) });
```

- Tiles come and go round the camera. Beyond the density picture its rim goes on for ever, so leave a border of 0 where the meadow must end.
- The ground may slope and bend. Each 2 m tile tilts to fit it, so bumps smaller than that poke through a little. From 7 m on flowers, and from 12 m on grass, stand on heights that the meadow asks for 1 m apart up to about 100 m, and 4 m apart beyond. On waves 8 m long and 1 m high that is at most 4 cm off near by, and up to half a metre in the distance.
- Light shines through leaves. So that it stops where something hides the sun, put `TransmittedShadowReceiver` on your ground too, as the plugin does on all blades and plants.
- Blades cast and catch the engine's shadows. How far is up to your light: `CascadeShadowConfigBuilder { num_cascades: 2, maximum_distance: 15.0, .. }` is a good start. Under a low sun you may see a faint line where the shadows end, since Bevy does not fade them out. 40 m moves it to where nobody looks. Judges who compared both by eye liked them equally. That holds for an eye that stands in the meadow. If one looks down from a hill or a tower, let the maps reach further, as our playground does over its wide meadow (120 m): the line moves away, and in return the shadows get coarser from a few metres on, since the same maps cover more ground. In that meadow it costs 1 ms a frame on an Apple M3 Pro.
- **Smooth the edges.** Blades end in points thinner than a pixel, so without smoothing they break into dotted lines. Four samples a pixel (`Msaa::Sample4`) look best. TAA is good while one stands in the wind, and the blades give it their motion, but near grass smears while one walks. SMAA and FXAA leave the dots. Open: the motion that TAA gets leaves out how blades widen and shrink as you walk, a wind that stops at once, and a mesh that takes over from another.
- **Flowers.** Add `Species::Daisy` and `Species::Dandelion` to the layers, with `flowers: 1.0` and tall stalks: `height: 2.4` for daisies, which a meadow draws at twice their size, and 1.6 for dandelions. They stand in loose drifts, each kind in its own, with single flowers between, and push no grass aside. `meadow.drift(layer, place)` says where. `amount` says how dense a drift is. Heads have petals up to 6 m, keep their size, and end at 90 m. From 45 m on the blades take on their colour bit by bit. Each square of flowers is a mesh of its own, made while you walk: at most two in a frame. After a jump of the camera the first picture already shows all of them, about 200 meshes and two new maps of the ground, so that one frame takes longer.
- `plain_ground(&m, 0, &mut images)` is the ground of a full meadow, a `StandardMaterial`; its UVs are metres / 2. For paths and bare spots use `h.turf(your_ground)`. On a level mesh with U along X, V along Z and the normal up, use tangent (1, 0, 0, +1) for `plain_ground`. Use (1, 0, 0, −1) for raw soil, including soil under mixed turf.
- **The calm far meadow comes with `h.turf(your_ground)`.** Between 30 and 50 m its picture of single leaves gives way to one even field. In our example the mean colour of a far hill, blades and all, is then within about 1.5 percent of one on `plain_ground`. The two are not the same: the field is the mean of all tiles and keeps the broad patches, `plain_ground` repeats one tile. Paths and bare spots stay at every distance. It costs about 1.2 ms more than `plain_ground` over the whole picture, so take it only where soil shows. A ground material of your own under the blades does not get this: it needs the four values in point 5 below. `h.turf` always draws in Bevy's forward pass, even if your ground asks for the deferred one. So it is not in the G-buffer, and effects that read materials there do not see it. `diffuse_transmission` of your ground does nothing in it. Known limits: from 50 m on the full meadow's ground takes no contact shade beside a wall, only the shadow of the sun. And blades are not in Bevy's ray tracer (`bevy_solari`): with it on and shadow maps off they cast no shadow, so the ground between them is paler.
- `per_100m2` is the budget for the 100 m² round the eye (300,000, heads of flowers not counted). `fade` says where the blades end (212 to 400 m) and the ground goes on alone. `near` says where the plants themselves take over: at 1.1 m only low cameras see them. They cost a lot, about 6 ms at 1.5 m.
- **Grass and flowers are the finished mixes**: `Meadow`, `Clover` and `Lawn` with `Daisy` and `Dandelion`. A meadow of mostly clover, or of leaf litter, works, but looks flat from about 5 m on.
- An empty mix, or one where every amount is 0, gives a meadow with `is_empty()`. Bevy then shows your ground alone.
- With no `covers` in `MeadowField`, blades go on up to the eye.
- One camera at a time. Move it before `PostUpdate`, or the meadow follows a frame late. Draw depth first (`DepthPrepass`), as for trees.
- `CoverParams::texture_size` sets the size of a plant's own textures: 2048 is 64 MB for each kind, 1024 is 16 MB. A meadow needs little of them, since its blades share one small sheet.

*In your own renderer*, all of it is data in `Meadow`:

1. `at(x, z)` names the tile on each 2 m square and its quarter turns. `tiles[i].levels` are its meshes, each with the metres from which it will do. Pick by the distance from the eye to the nearest point of the tile, and switch without a fade: each mesh holds the first blades of the finer one. A few of them get plainer there, none moves.
2. A corner stands at `pos + spread * width(d, rank.x) ^ (rank.w % 2) * up`, with its height times `mix(0.4, 1, up)`, and `d` from the eye to `pos`. The height is scaled before `spread` is added:

```wgsl
fn width(d: f32, rank: f32) -> f32 {
    let wider = pow(max(d / spare.x, 1.0), spare.y);    // fewer and wider blades from spare.x metres on
    let share = min(pow(crowd / max(d, 1e-3), fall), 1.0) / wider;
    return clamp((share - rank) / (0.2 * share), 0.0, 1.0) * pow(max(d / full, 1.0), thin) * wider * smoothstep(near * 0.85, near * 1.15, d);
}
// up = grown(metres from the eye to root, density at root, rank.y): a plant thins out as one
fn grown(d: f32, density: f32, plant: f32) -> f32 {
    return clamp((density * (1.0 - smoothstep(fade_from, fade_to, d)) * 1.15 - plant) / 0.15, 0.0, 1.0);
}
```

3. Wind is as for the plants (`aux.x`, and `rank.z` swings a second). `orm` alpha is the light a leaf lets through, `aux.y` its share of the sky: use it as occlusion for sky light only, never for the sun.
4. **Your engine does the light.** Nothing in the meadow holds a shadow or a highlight, so it works under any sun and sky. Let the blades cast and catch ordinary shadows: that is where the dark depth at their feet comes from. Work out a blade's width from the **camera** in the shadow pass too, not from the light, or shadow and blade won't match. A shadow needs fewer blades: ours come from four in ten, each twice as wide, on a coarser mesh of the same tile.
5. The ground between the blades: `above[i]` is an ordinary material for each tile, 2 m wide: leaf colour, normal, and occlusion, roughness and height in one picture. The green of the normal map points to -z of the tile. Where the meadow is full, one tile over and over will do. For paths and bare spots, lay the tile that `meadow.at(x, z)` names, with the same quarter turns, and mix it over your soil by density. The colour's alpha says how dense the meadow must be before that spot turns green. Begin at a density of about 0.45, so that the first plants stand on bare soil. `turf.wesl` does this. Its colour is that of a deep layer of leaves, which gives back less light than one leaf and is greener (`deep_layer`). Let far blades go to `m.ground`, the same colour, but only halfway: that half is our choice by eye and holds no light. The shadows and the occlusion among the blades already do part of the layer's work, and all of it makes the middle distance a dark carpet.
   From 30 to 50 m on, light the full meadow as one field: colour and roughness from the smallest copy of `above[i]`, the normal of the ground, and occlusion 1. A picture of single leaves drawn there is wrong. Leaves are glossier than a field and lean all ways, and their occlusion takes off a shade that the colour holds already. In our example that made far hills up to 15 percent too dark in the sun and 20 percent too blue under clouds.
   A flat ground can't look like standing grass from far away: it shines against the sun and is too bright by day. So let blades run on to where you stop looking, 400 m by default. On the way they take on the colour of the far ground, `m.ground`, up to half of it between 6 and 150 m, or single blades glitter on the next hill. `merged` in `blades.wesl` does this. Known gap: a far hill still flickers a little as you walk. In our film a dot 120 to 220 m away differs by 4.0 of 255 grey steps from the mean of the frames before and after it, on `plain_ground` and on `h.turf` alike. The pattern stays in its place.
6. **Far off, join tiles.** Every mesh costs its share in the picture and in each shadow map. `meadow.piece(x, z, n, from)` gives `n` x `n` tiles as one mesh. Up to `OWN` (26 m) it shows the same blades as the single tiles, so nothing jumps if it takes over while all corners of its ground are nearer to the eye than that. Further off each place keeps blades of its own choice, or the few that are left would stand in rows, so a single tile must not stand there. Pieces of all sizes agree with each other at every distance. The order of tiles begins anew after `REPEAT` (16) tiles, so 16 pieces of 8 m, four of 16 m and one of 32 m do for any field. We take the first from 12 m on, and then 28 and 90 m. Lift each corner by the height of your ground at its `root`.
7. **Broad patches and groups** (`MeadowParams::uneven`, 0.6 unless you say otherwise, 0 for a lawn): `meadow.broad(place, metres from the eye)` says how dry and how tall the meadow is over several metres. `own` in `field.wesl` gives each plant its height, bend and age, and makes groups and thin places about a metre wide. It is in the shader only, so carry it over from there.
8. **Flowers in drifts** are not in `levels`. `meadow.flowers(x, z, n, from, density)` gives those that stand on `n` x `n` tiles, as one mesh for `from` metres and further, or an empty one. The world decides where they stand and not the tile, so make each square when the eye comes near and keep it until it leaves. We take squares of 2 m up to 7 m, 8 m up to 26 m, and 16 m up to `HEADS[2]` (90 m), and make them anew at 3.2, 6.8, 10.6, 16.7, 26.1, 40.9 and 64.2 m. Their `rank.w` is 2 higher for daisies, 4 higher for dandelions. A head has 0.4 on top of that: its width is `Laws::head`, without the power, and its colour does not take part in patches and age. A stem has 0.9. Beyond 45 m the field carries the colour: `meadow.bloom` times `meadow.blooms(place)` is the share of the ground that white and yellow heads cover. `bloom_at` in `blades.wesl` does this, from a small map round the eye.

*Without any shader of ours*: `blades.open(&laws, metres, density)` gives a tile's blades at one distance as an ordinary mesh for a two-sided material. `plain_ground` and `plain_blades` are the two `StandardMaterial`s for Bevy. You lose wind, the smooth change with distance, and the groups. A plain material also has no place for `aux.y`, so switch on your engine's ambient occlusion: without it our test field was about a fifth too bright under clouds.

**Single plants among other grass.** `cover::single` turns each plant you baked into a few narrow blades, about 120 triangles at 3 m, and 5 to 30 at 40 m. Your game places them one by one:

```rust
let s = singles(&SingleParams::default(), &covers);        // the `CoverAsset`s you have; about 1 s for 46 plants
let blades = &s.kinds[kind][variant];                      // levels, pieces, tint, laws
// Bevy: `upload_singles`, then for each plant, with its own fixed u from 0 up to but not including 1:
spawn_single(&mut cmd, &real[kind], variant, &handles.kinds[kind][variant], at, u, SingleView::default());
```

- `triangles` is for each plant (120), and ferns get `fronds` times as many. `fade` says where the plants shrink away.
- **Each plant has its own `laws`.** `laws.near` is where its blades may begin: 3 m, or what you set as `near`. The finest blades hold from 2 m, so move it by eye. A fern begins further off, about 15 m, because its leaflets are finer than any blade: draw its lightest real mesh until there. That distance is for a screen 1080 high. On a sharper screen, or with a narrow view, take it further.
- Everything comes from the plants themselves: any settings, any number of variants, any size of texture. All kinds share one small picture. Numbers that make no sense become the nearest that do (`SingleParams::checked`), and `s.params` says what was used. A plant can end up with 0 `pieces`, for example if it is smaller than a few millimetres or `triangles` is 0: `seam` then says to keep the real mesh. Don't divide by `pieces` in that case.
- **The change-over.** With `near` for `laws.near * scale`, and all distances from the eye to the plant's root:

| Metres | Real plant | Blades |
|---|---|---|
| below 0.85 `near` | full | not drawn |
| 0.85 to 1.0 `near` | full | grow in behind it |
| 1.0 to 1.15 `near` | dissolves | complete at the end of it |
| 1.15 to 1.2 `near` | last dots go | full |
| beyond | gone | full |

  `blades.seam(scale)` gives the two distances between which the real plant dissolves. Dissolve it by dots, in the depth pass and the main pass alike; `gone` below is what Bevy does. Don't draw it in full to the end and then drop it: that is the jump you want to avoid. And don't switch from one to the other at `near`: the blades have only half their width there, and the plant loses half of what it covers in one step. If your real plants have levels of their own, the one that stands in full at `near` is the one that dissolves.
- **The shadow never changes.** Blades cast none. Let light meshes of their own cast it, and let the visible ones cast none: `CoverAsset::shadows` up to about 2 m, then the plant's lightest level. Change from one to the other outside the seam, and let the shadow thin out over the last half of its way, so that nobody sees it end. Don't draw `shadows` far: for a tuft it has six times the triangles of the lightest level.
- **Sizes.** Scale a plant the same in all directions, by more than 0. The seam grows with it, but `fade` is in plain metres. So `blades.seam(scale)` gives nothing where the change-over would end after `fade.0`: at the defaults above a scale of 16.6, for a fern of the usual size above about 3.4. It also gives nothing if there are no blades. Draw the real plant all the way then, and take it away between `fade.0` and `fade.1` as the blades would go.
- **More than one camera.** Width, change-over and fade belong to each view, so work them out for each. The mesh may be shared: pick it for the nearest eye, since the finer mesh is right for all others too. A mesh picked for a far camera lacks blades for a near one. `spawn_single` does so for all cameras.
- **In Bevy, sizes go in steps.** `spawn_single` rounds a plant's scale to the nearest of eight steps for each doubling (`scale_step`), at most 4.4 % off. Bevy keeps a slot for each `VisibilityRange` that differs, never frees one, and has 65,535 of them, or 64 in WebGL 2. Our meadow grass, clover and fern in sizes from 0.8 to 1.2 need 58 together, so on such a device keep to few kinds of fern, or fewer sizes. The distances follow when the plant or its parent changes size.
- **When blades pay, and when they don't.** In Bevy, on an M3 Pro, with the meadow's mix of plants to 27 m, over the empty scene:

| | ms |
|---|---|
| real plants alone, with their shadows | 3.9 |
| real and blades, shadows to 12 m (what `SingleView` sets) | 3.7 to 3.8 |
| real and blades, shadows to 20 m | 4.2 |
| real and blades, shadows to 40 m | 4.7 |
| real and blades, no shadows | 2.9 |

  So blades pay clearly where plants cast no shadow, or only close by. With shadows to 12 m it is nearly a tie, and you gain the look: far off a plant keeps more of its shape than its lightest level does. With shadows beyond that, real plants alone are faster. In Bevy each part of a plant is an object of its own, and that is much of the cost. A renderer that draws all plants of a kind at once will see other numbers: measure there.
- **Some kinds stay real.** Few triangles cannot follow leaves that lie flat. So if the blades of any variant cover less than `least` (0.7) of the real plant from their worst side, the whole kind keeps its real meshes: `seam` gives nothing, `good` is false. Leaf litter and fescue are such kinds. Litter loses little by it, since its lightest level has about 100 triangles. Set `least` to 0 to take the blades all the same.
- `seam` says how well the blades stand in for each plant, seen from all sides: what they cover, and their mean colour.

*In your own renderer*, take the same shader lines as for a meadow, with these changes:

1. **Rank.** The mesh holds `i / n`, the order of a piece among the `n` of its plant. Add `u / n`, with a fixed `u` in the plant's record, from 0 up to but **not including 1**: at 1 the last piece is gone even close by. Never wrap it round. Without `u` all plants of a kind lose the same blade at the same step.
2. **Distance.** Measure `d` from the eye to the plant's **root**, the same for all its corners, not to each blade as in a meadow. Otherwise the tips of a tall plant ask for blades that its mesh has left out. Then use `d / scale`, both to pick the level (`blades.level(d, scale)`) and in `width()`. A plant at half its size looks from 5 m as a full one does from 10 m, so it may have as few blades. The fade at the far end uses plain `d`.
3. **Laws.** Take all numbers from the plant's own `laws`. Large leaves stay longer than thin blades, and `lost` is measured on this plant: alone it takes less sun from itself than a full stand does. `aux.y` is its sky light as it is. Don't flatten it with distance.
4. **Colour.** Multiply by `tint`. Few blades cannot carry every shade of the plant, and this brings the mean back.
5. **Textures.** Some blades sit on one single spot of the picture, for the plant's mean colour. That is meant so.

```wgsl
// The blades. `width` and `grown` are the two functions above, with the numbers in this plant's `laws`.
let root = model[3].xyz;
let d = distance(root, eye);                               // metres
let w = width(d / scale, rank.x + min(u, 0.999) / f32(n));
let up = grown(d, 1.0, 0.0);                               // 1, and down to 0 between fade_from and fade_to: the plant sinks and goes
let foot = vec3(pos.x, pos.y * mix(0.4, 1.0, up), pos.z);
let still = (model * vec4(foot + spread * pow(w, rank.w) * up, 1.0)).xyz;
let corner = bend_at(still, aux.x, 0.0, rank.z);           // wind last, in the world: `wind.wesl`, or your own
let sun = pow(sky, laws.lost.x * pow(max(sun_height, 0.08), -laws.lost.y));

// The real plant, in the fragment shader of both passes: discard if gone(...). `pixel` is @builtin(position).xy.
const DOTS = array<vec4<i32>, 4>(vec4(0, 8, 2, 10), vec4(12, 4, 14, 6), vec4(3, 11, 1, 9), vec4(15, 7, 13, 5));
fn gone(d: f32, seam_from: f32, seam_to: f32, pixel: vec2<f32>) -> bool {
    let step = clamp(i32(round((d - seam_from) / (seam_to - seam_from) * 16.0)), 0, 16);
    let at = vec2<u32>(floor(pixel)) % 4u;
    var dots = DOTS;
    return step > 0 && step + dots[at.y][at.x] >= 16;
}
```

Gravel and twigs have no blades worth making: their lightest mesh has 60 and 84 to 114 triangles already.

**Soil**: `GroundParams`, from `generate_ground`. The tile repeats. `Ground::height(x, z)` gives the height anywhere.

**Wind**: change the `Wind` resource. `strength: 0.0` stops it, 0.35 is a light breeze, 1 is a strong wind. Long grass gives most, moss hardly moves, and mushrooms, litter and stones stay put (`Species::give`). If you write your own shader: in `aux` (the second UV), the fraction of `x` is how far a point moves in full wind, in metres, and the whole part numbers the stem it belongs to. A tree asks the wind at one long wave: not at each point, but at `foot + (point - foot) * share`, see `tree_at` in `wind.wesl`. Without that its twigs slip off their branches. Its gusts come and go at 0.4 of the pace in grass and are a quarter lower. Without that the crown is restless, since a gust reaches all of it at once. `flutter` of the mesh says how far a tree's leaves flutter on top, in metres of full wind. You may leave it out. Only our own upload for Bevy puts it into the second UV, as whole millimetres before the fraction.

**Plants without our shader.** Turn on your engine's screen-space occlusion and set the light that passes through leaves to about 0.1. In Bevy: `ScreenSpaceAmbientOcclusion` on the camera and `diffuse_transmission: 0.1` on a `StandardMaterial`. Why so little: engines add sky light through a leaf without any occlusion, so with the true share (about 0.3) plants glow and look flat under a cloudy sky. Our `CoverMaterial` dims that light as well, so it can use the true share; it looks best together with the engine's occlusion.

**Plants in your own shader.** Draw both sides, and turn the normal round on the side seen from behind. Let light through: the alpha of the `orm` texture is the share, texel by texel. `CoverAsset::transmission` is its average, for shaders without room for the texture. Use one of them, not both. Without these two, blades turned away from the sun go almost black. `aux.y` is the shade inside the tuft. Multiply only sky light with it, not the sun. `sway.wesl` shows all of it.

**Look before you choose.** In a clone of the repo, `cargo run --release -p playground` opens a window with every slider. Under Light you can switch the sky; `python3 tools/fetch_skies.py` gets more of them. Drop your own `.hdr` files into `skies/`.

## 4b. Shapes the game already has, and things that are built or grown

### Dress your own mesh

```rust
use artifactgen::{MeshData, skin::*};
let mine = MeshData { pos, idx, ..Default::default() };       // metres, y up, counter-clockwise triangles
let old = weather(&mine, &WeatherParams { material: Material::Masonry(Masonry::of(Style::Cut, RockKind::Limestone)), ..Default::default() })?;
```

`old.mesh` has your triangles in your order, with new UVs. Nothing moves, so your collision still fits. Edges are worn, corners hold dirt, ledges drip, and stones run round the corner. Stains change colour and roughness only; `old.height` holds the real depth in metres, apart from the colour. `old.mask`: red joints and cracks, green dirt, blue water stains, alpha moss.

### Surfaces that repeat

```rust
let near = generate_sheet(&SheetParams { material: Material::Cliff(Cliff::of(RockKind::Limestone)), metres: Vec2::splat(16.0), ..Default::default() });
```

- **Room for one layer only?** Lay one 16 m tile of limestone or granite with `laying()` and `LAY_WGSL`. Their blocks are deep, so plain repeating UVs show the tile from afar. `cargo run --release --example one_tile -- FOLDER limestone` shows a wall and a hill both ways. For a calmer one lower `relief`, or `cracks` and `ledges` of the `Cliff`.
- Materials: `Cliff`, `Masonry` (rubble, slates, cut, ashlar, brick), `Plaster`, `Metal`, `Bark` (pine, oak, beech, birch), `Roof` (slate, shingle, thatch), `Road`, `Ice`, `Powder` (snow).
- **Normal maps.** Keep the mesh tangents, including their fourth component. Positive red follows the tangent T. Positive green follows the bitangent, `T.w * cross(N, T.xyz)`. On these repeating sheets green points up the picture. On raw soil it points down. Green also points down the picture on tree leaf cards, painted twigs and needles, hedges, ivy leaves, reeds and hanging moss. A global green flip would reverse bumps on some meshes. Keep the supplied tangents on live bark too. On upper pine strips the picture runs sideways, and no flip can put that right.
- `relief` is one strength for height, normals and occlusion together: 1 is natural, 0.6 makes a calm wall, 0 is flat.
- `Masonry::vary` says how much stones differ in colour. Stone starts at a calm 0.3, as in real walls; 1 mixes many quarries. `tint` moves all stones together.
- `growth.moss` needs a cause: the foot, water from above, shade, joints. On a wall of known size (`spread`, `broad_over`, `weather`, `generate_wall`) it gathers there and leaves the rest bare. The bottom of the surface counts as the ground. A plain tile knows no foot, so moss sits mostly in its joints.
- `variant: 0..` gives tiles that **fit each other on every side**, in any order.
- **Something larger than a tile, in Bevy:** add `LaidPlugin`, then

```rust
let sheet = SheetParams { material: Material::Cliff(Cliff::of(RockKind::Limestone)), metres: Vec2::splat(32.0), ..Default::default() };
let spread = sheet.spread(Vec2::new(200.0, 60.0), 2048).unwrap();   // one near tile, and one wide layer over the whole cliff
let material = upload_laid(&spread, Across::Uv, &mut laid_materials, &mut images);
let mesh = to_mesh(&spread.wide.relief(800, 240), false);           // or your own mesh
```

  `Across::Uv`: your mesh's UVs run from 0 to 1 over the surface. `Across::Box(corner)`: any wall or square tower that is a box, at any angle, no UVs, one material for all of them. A round tower needs UVs, and has one upright line where they start anew. Nothing shows a grid, moss is never cut, and each kind of rock has its own big forms. Good near tiles: cliff 32 x 32 m, wall 20 x 5 m. The example is `crates/bevy_artifactgen/examples/cliff.rs`.
- **In your own engine:** `skin::LAY_WGSL` has the sums. `lay_taps(at, size, rule)` says where to read the tile, `lay_meet` how to blend. Both `vec4` come from `spread.laying.uniform()`, and `at` is metres along the surface and down it. Read with `textureSampleGrad` and the slopes of `lay_place(..).xy / size.xy`, taken from a value without jumps. Multiply the near colour by `wide colour / spread.mean`, multiply both occlusions, turn each normal into a slope (`xy / z`) and add the slopes, and lay `lay_moss(damp, hold, metres_per_pixel)` over it: `damp` is the blue of the wide `orm`, `hold` the blue of the near one, blended like the rest. Neither blue is metal. In Rust it is `skin::moss`. Clamp the wide layer at its rim: it does not repeat. `laid.wesl` is the whole shader. Keep `at` within some ten kilometres of zero.
- `laying()` and `spread()` give `None` for roofs and roads, which must keep their order, and for wall tiles with a single band.
- **What that costs:** walls read the near tile once a pixel, cliffs 1.2 times on average and 4 at worst, for three textures. The wide layer is three reads more. The material draws forward; Bevy's deferred pass does not know it. On an M3 Pro at 1920 x 1080 a cliff that fills the picture took 0.4 to 0.9 ms longer than a plain tile on the same mesh. `params.broad(1024)` is a wide layer that repeats, if you do not know the size.
- `Plaster` and `Metal` write how damaged each spot is into the red of `mask`: above 0.6 where plaster is gone, and the amount of rust on metal.
- **Another mood without a new bake:** set the material's base colour. It multiplies the texture.
- **Memory:** `tex.compress_small()` takes 39 MB at 4096, `tex.compress()` 67 MB. The height as BC4 at half size adds 3 MB.
- For one kind of stone everywhere, give cliff, masonry, `RockParams` and `FamilyParams` the same `RockKind` and tint.

### Ready-made things

`Thing` covers walls, timber, roof edges, trees, hedges, reeds and surfaces. In Bevy:

```rust
let baked = Thing::Tree(TreeParams::fit(TreeKind::Oak, 11.0, seed)).bake();        // off the frame, please
let handles = upload_thing(&baked, &mut meshes, &mut cover_materials, &mut far_materials, &mut images);
spawn_thing(&mut commands, &handles, transform, 1.0);                              // needs CoverPlugin
```

`Thing::ready()` lists 26 to start from. In your own engine, read `Baked::parts`: each part has its place, its levels with the distance up to which to draw them (nothing beyond the last one), and a flag for cut-out leaves (alpha test at 0.5, both sides). The whole example is `crates/bevy_artifactgen/examples/town.rs`.

| You want | Call |
|---|---|
| A wall with an arch, battlements or a broken end | `generate_wall(&WallParams { .. })`, sealed mesh with real stones |
| What fell out of it, and where it lies | `fallen(&the_same_params, count)`: up to that many blocks, the chips, and the heap under them. `fallen_blocks` gives the blocks alone. Stop drawing chips and heap where the last level of the wall begins |
| Beams, planks, posts, palisades, splintered ends | `generate_timber(&Timber { broken: [0.0, 1.5], ..Timber::fit(Cut::Sawn, box, seed) })` |
| The lower edge of a roof | `Roof::of(Cover::Slate).eave(length, seed, texture_size, triangles)` |
| A tree, bare, dead or in leaf | `generate_tree(&TreeParams::fit(kind, height, seed))`, `.dead()` |
| Roots and a snapped limb for a trunk of yours | `root_flare_on(&trunk, ground, &RootParams { .. })`, `root_flare(trunk_width, reach, seed)`, `broken_limb(width, length, seed)` |
| Ivy on your wall | `Ivy { metres, triangles, .. }.climb(&mesh, from, texture_size)` |
| Moss hanging from an edge | `hanging_moss(&edge, longest, amount, seed, texture_size)` |
| A hedge or shrub in a box, reeds | `Hedge::fit(box, seed).grow()`, `Reeds { size, .. }.grow()` |
| Snow on top of a mesh, a drift at its foot | `Snow { depth, wind, .. }.settle(&mesh)`, `.drift(&mesh, ground_y, reach)`, with `snow_sheet` |
| Icicles along an edge | `icicles(&edge, longest, amount, seed)`, with `ice_sheet` |

| Bake time on an M3 Pro | Seconds | Triangles by level |
|---|---|---|
| Tree | 0.4 to 0.8 | about 70,000, 12,000, 2,500, then 6 |
| Wall, 4 x 3 m | 5 to 10 | 40,000, 10,000, 2,500, 624 |
| Beam | 0.2 to 0.3 | 7,400 at the finest |
| Ivy, hedge, reeds, snow | under 0.2 | what you allow |

300 oaks added 4.5 ms a frame at 1920 x 1080 on an M3 Pro, and 300 pines 7.2 ms, with shadows on. If no two trees stand at the very same place, call `handles.cut_once(..)` after `upload_thing`: then it was 3.8 and 6.3. These are earlier figures, from before the new light in the crowns. That light adds about 1.2 ms for 300 oaks; we have not measured the pines again. One oak close by adds about 1.2 ms. **Give your camera `DepthPrepass` and `Msaa::Off`**: Bevy does neither by itself, and leaves are lit once only after a prepass. A kind of tree takes 12.6 MB for its far picture, on top of its bark and leaves. `examples/forest300.rs` measures it on your machine. To pay less, pass a lower `quality` to `spawn_thing`: every switch to a lighter level then comes sooner.

**Expose for the trees, not for the ground.** A crown is much darker than the meadow around it: in our path traced oak about a quarter as bright under cloud, a fifth at noon, and four photos of real oaks show the same. If you set the exposure so that the ground looks right, the tree turns into a dark mass. Under a closed cloud with 10,000 lux on the ground, `ev100` of about 10.2 gives a picture as bright as our photos. At noon with 100,000 lux we use 12.6; that one is our choice, we had no good photo to check it. If your camera sets its own exposure, change nothing. The tone curve counts as much. AgX pushes deep shade down: at noon 12 % of the leaf pixels of that oak came out nearly black, with Bevy's default `TonyMcMapface` only 3 %, and the middle of the crown was equally bright. So if your crowns look black inside, check exposure and curve before you add light.

**Oaks grow up.** `TreeParams::fit(TreeKind::Oak, height, seed)` takes the age from the height: young up to 6 m, old from 13 m on. `.aged(0.0)` to `.aged(1.0)` picks another age and the width and stem that go with it. One seed is one tree through all its ages. About one oak in seven keeps a leader to the top in old age. To show growth on screen, go in steps of 0.001; at a step of 0.01 a young oak changes visibly. At a step of 0.001 our test, on 12 m oaks and the leaves close by, allows this much: a limb moves at most 1.5 percent of the height. A leaf moves at most 3.5 percent, and no more than 3 leaves in 1000 move over 2 percent. Those few stand on a twig that passes from one branch to the next. At most 1 percent of the leaves come or go from an age of 0.5 on, and 2 percent below it, because a young tree renews its shoots every year. Each step is a new bake of a second or more, so bake the steps before you show them. Trees you saved keep their width and their stem and take the shape of their age. If you had set `age` on an oak, it changed only the bark before; now it changes the shape too. The oaks we counted, 3 to 25 m high, have at most 74,000 triangles close by with `leaves` left as it is; other seeds and heights can have a few more.

**Living oak and pine bark.** Keep each mesh with its own atlas. Pass external settings through `TreeParams::validate()` before calling `generate_tree`, which panics on invalid dimensions. For unusually tall trees the upper bark stretches after 32 pairs of strips per region. With `bark_size: None` the width defaults to twice `texture_size` up to 2048. Use `Some(width)` to change bark alone. Width rounds up to a power of two between 256 and 4096. Read the actual width from `tree.bark.params.texture_size`.

At width 2048 the three compressed material maps with mips take 9.75 MiB. At 4096 the foot pass alone needs about 510 MiB of temporary and output buffers before worker scratch and leaf generation. Bake one at a time on small machines. Use the supplied mip chain to keep adjacent strips separate. Once the filtering margin would shrink below a texel, all strips share the same distant material. GLB carries only the largest PNGs. Importers that rebuild mips across the whole atlas lose this protection.

Split choices use integer identifiers. Floating-point growth and thresholds can still differ across processors. For identical assets across devices, distribute one bake and pin its generator version.

**Trees in your own engine.** Two things save most of the time:

- **Draw a depth prepass, then light only where the depth is equal.** Write no depth in that second pass. Keep the alpha test in it. You may leave it out, for a sixth less time, if no two cards ever lie in one plane: no two trees at the very same place, and no flat (orthographic) camera. Mark the position `@invariant` in both passes. Otherwise you light every hole in every leaf card.
- **Use `Baked::turning` from `turning.from` metres on**, in place of the part named `far`. It is one card that turns to the camera, with 64 pictures of the tree from the upper half of the sky. It holds colour, normals and depth, and no light. From about six tenths of `turning.from` on, for us from 23 to 29 m with 26 m in the middle, let the same card face the sun and cast the shadow, and write its depth. Nearer than that let leaves cast: over real leaves the card's shadow lights the top of a crown in one patch. While it falls on real leaves, scatter its depth from leaf to leaf, by about a sixteenth of the tree's width. Behind the last real leaves let that fade out, for us from 44 to 60 m: on the card itself its smooth depth crosses the scattered one and draws fine wavy lines. Any sooner, and the last leaves stand in too much sun. The notes on `Turning` say where each picture lies, and `turn.wesl` in `bevy_artifactgen` shows the sums. It comes packed as BC7, with all three numbers of the normal. For a device without BC7, `Tex::unpack` gives plain colours at four times the size; `bevy_artifactgen` does that by itself.
- **Let the sun's shadow maps reach your last tree.** Past their range a crown without a shade of its own lights up at once, and even with ours the shaded leaves are about twice too bright. In Bevy, set `maximum_distance` of `CascadeShadowConfigBuilder`: 300 m cost no more than 60 with 300 oaks, in high and low sun, because far trees cast their shadow with one card. Keep `first_cascade_far_bound` at 7 to 10 m, and shadows nearer than that stay as sharp as before. If your maps must end sooner, `crown.wesl` reads the depth pictures from the sun's direction instead, and fades in over the last fifth of the range. It only takes away sunlight that your maps let through, never the other way round. For the engine's shadows alone, let the maps reach a quarter further than your last tree: 375 m for trees up to 300 m.
- **Let only one level cast a shadow at a time.** In Bevy 0.20, a `VisibilityRange` fades one level into the next on screen, but not in shadow maps: there both cast in full for the whole fade. Each then shades the other's leaves, and the crown dips dark for a few metres. Mark the visible levels `NotShadowCaster` and give the caster an entity of its own on a layer that only lights see. Then either let the casters change at one distance, with no fade (`start_margin: a..a, end_margin: b..b`), or fade them in your own shader in the sun's pass, as `sway_prepass.wesl` does: Bevy gives that pass the camera's place and the ranges. We do the second, over the same metres as the levels that show. Lamps don't fade, so in those metres both levels cast for them. A bare tree with a part named `twigs` is the exception. Up to where the turning picture takes over the shadow, let the level that shows cast: the last level has only a few pictures of whole limbs, and their shadow looks like dark blobs.
- **Dim sky light by the share in the leaves, once.** `aux.y` of the mesh, and red in the far picture, hold how much of the upper half of the sky a place sees between the leaves of its own plant. `below` of the mesh holds how much of the light from the lower half reaches it, and the alpha of the far picture's normals holds 0.9 times that. An alpha of 1 marks an older picture, which knows only the upper share: take it for both. Weigh the two by how bright each half is and by how far the leaf faces it, for each colour of light. Where neither half is bright, only the facing counts, or a light volume would light nothing. Multiply it with red of the texture, if you use that as occlusion. Where your engine has screen-space occlusion too, take the darker of the two, don't multiply them: both know the leaves close by. Use it for light that a leaf bounces and for light it lets through, from the sky and from plain ambient light. Leave sun and lamps alone.
- **Let sky light bounce on inside a crown.** Of the light that hits a leaf, its colour `w` says how much goes on, bounced and let through together. So a place that sees the share `v` of the sky gets `v / (1 - w (1 - v))` of its light, for each colour. Keep `w` at 0.95 or less. That is never more than the open sky gives. Do this for leaves only, and only with `v` of the plant itself: bark, and a leaf beside a wall, keep your engine's own occlusion. Take the darker of the two at the end. `leaf.wesl` does this in Bevy.
- **Sunlight goes by the leaf's own card, on both faces.** The soft direction of the crown is for sky light and for the gloss of sky and lamps: they make it look round. On which side of a leaf the sun stands, and how squarely, only its triangle knows. With the soft direction an oak in low sun lost a fifth of its glow, and a white oak gave back up to 1.3 times the sun it got, a white pine 1.4 times. By the card it is 1.02 at most, and what is over 1 there comes from Bevy's own formula for dull surfaces. Turning pictures of far trees hold only the soft direction. There, give each place of the size of a leaf (12 cm, and never under one and a half pixels) a random direction of its own and light the sun by that, if `Turning::every_way` says so. Which place gets which number is fixed to the tree, but the directions turn with the eye, since one sees more of a leaf that faces it. In our 11 m oak it took the far crown at noon from 40 % too bright to 14 %. Birch and pine look better without. Where the picture casts the sun's shadow on real leaves, move it nearer to the sun by `Turning::nearer` times `wide`. Let that fade out over the same metres as the scatter. And look for the shadow from where the leaf is, not from a few texels beside it: Bevy's push along the normal leads from a fleck of sun to the shadow of another leaf. Bark and ground keep that push.
- **Near by, let each leaf shine its own way in the sun.** With the crown's soft direction, leaves with the sun behind them get a grey, dusty sheen. A card shows many leaves, and in its normal map each of them leans its own way. So take the direction with the normal map, turn it by the shortest turn that leads from the direction of the mesh to the one of the card, and light the sun's gloss by that. Take the roughness of the map as it is, and only add this gloss where the sun stands on the side of the card that you see. Mind the back of a card: many engines turn the mapped direction round there, but not the one of the mesh. Turn both, or whole sprays flash white. `leaned` in `leaf.wesl` does this. A far picture shows whole clumps, so there the sun's gloss keeps the soft direction and the greater roughness of the next points.
- **The light from below is the light of your scene.** No ground colour is baked in. `below` only says how much of it gets through, over flat ground at the foot of the tree, which the crown itself keeps darker. So the lower half of your sky map or your light probe should have your ground's colour times the light that falls on it, divided by pi. If your probe was baked with the trees in place, it holds their shade already.
- **Stand trees upright and scale them alike in all directions, by more than 0.** The two shares belong to the world's up and down, and the far picture to a tree with its own proportions. Turning a tree round its stem is fine. If you change its size later, spawn it anew: the distances of its levels are set when it is spawned.
- **Don't give trees and plants a lightmap in Bevy.** Bevy reads lightmaps through the second set of UVs, and there our meshes keep how far they move in wind and how much sky they see. A lightmap would show in the wrong places. Light them with irradiance volumes instead; those are tested.
- **Lamps with shadows all use one place to pick their level, in Bevy.** That is the camera with `ShadowLodOrigin`. With two cameras, the lamp shadows in the other one may come from another level. The sun does not have this limit. Keep your cameras off layer 31: the casters that only lights see stand there.
- **Sunlight that bounces between leaves is up to your engine.** We add none. If the shaded side of a crown is too dark for you, use the engine's own bounced light: irradiance volumes or light probes under the crown, or ray tracing. And check the lower half of your sky map: ground in the noon sun is bright, and it lights a tree from below.
- **Where leaves shine by the soft direction, make them rougher than the map says.** That is the gloss of the sky and of lamps near by, and all gloss in the far picture. Their cards share that direction, so with the map alone they all glint at once, and in low sun the crown looks frosted. Take `m`, the mean of `abs(dot(normal, face))` over all triangles of the leaves, weighted by area, where `face` is the triangle's own direction. The hidden spread is `s = 2 (1 - m²) / (3m - m³)`, and the new roughness of each texel is `(r⁴ + s)^¼`, at most 1. Take it for leaves only, not for wood; in the far picture leaves are where alpha of the packed map is above 0.05. Our oak goes from 0.59 to about 0.8. `bevy_artifactgen` does this by itself for trees, with the finest level of each kind of leaf. Hedges and ivy share a direction too, but there it leaves the map's roughness alone.

**It is dim under a dense crown.** The shade we checked under an oak is close to our path trace, so a game with one fixed exposure looks dark under trees. Use auto exposure or raise the exposure there, and never brighten the leaves: they would be wrong everywhere else. Bevy's auto exposure needs compute shaders, which WebGL2 does not have, so set the exposure yourself there.

**Limits of the light in a crown.** The gloss of sky and lamps lies flat over a clump of leaves, since it follows the crown's soft direction, and so does all gloss in the far picture. In a path trace it changes from leaf to leaf. So near at noon a few clumps in the shade look grey-blue. The sun's gloss near by goes leaf by leaf. At noon some leaves in a near crown still look a little silvery. Under a clear noon sky, leaves low in an oak get about 30 % less sky light than our path tracer says, and the whole crown 13 % less. Under cloud it is right. We don't know the cause yet. Sunlight that comes by way of other leaves is missing too: at noon that is about 8 % of the sun's light in the crown. In low sun the far half of the range is too bright. An 11 m oak shows it from about 30 m on: its leaves by a quarter to 40 %, its far picture hardly at 44 m and by about 15 % from 60 m on. At noon it is the other way round: just behind the switch, from 44 to about 52 m, the far picture is about a fifth darker on the screen than its leaves, and at 60 m it is right again. A part of it is that the far picture's own shadow, where nothing scatters or moves it any more, lets too much sun through: about 25 % more than real leaves in low sun, 10 % at noon. We measured that with the sun 14 and 58 degrees high, against the finest leaves under their own shadow, on 11 m trees.

**Twigs of a bare birch.** Its cards come as the part `twigs`, not `leaves`. The normal map makes each twig round, and on the whole that is as bright as real wood. But the round side faces where the card faces, so some cards look black and others too bright. `twig.wesl` in `bevy_artifactgen` turns the round side to the camera, in a few lines. Do the same in your engine. In the normal map of these cards green grows downwards in the picture, the way the bitangent of the cards points (`tangent.w * cross(normal, tangent)`).

**Limits of far trees.** Past the end of the shadow maps the shaded leaves of a tree are too bright, about twice the light of our path trace under a clear sky, so let the maps reach as far as you can. Scale trees evenly, and don't mirror them. How far leaves cast, how much wider and how far the picture casts nearer to the sun are fitted to our trees at 11 m; check them on trees of your own. In Bevy, WebGL2 has room for 64 different pairs of distances for the whole program, and none is ever given back. Each new size of tree takes about five, so 12 sizes fit if nothing else fades. Kinds of the same height and scale share theirs. Trees that come after that don't fade: over the metres of each change both levels draw and cast in full. So give trees a few fixed sizes there. WebGPU does not have this limit. A fence inside a far crown cuts it along a flat plane. Lamps also see that plane, only the sun sees the real depth. In Bevy, leaves and wood always draw forward, also on a deferred camera. Past the shadow maps a tree shades only itself: no shadow on the ground, none from its neighbours, and none from a sun below the ground. It is a little too dark behind gaps in the leaves, because the depth pictures have no gaps.

**Few textures.** WebGPU promises 16 textures in one shader, and some devices give no more. With SSAO, temporal antialiasing, contact shadows, a sky and blue noise on, Bevy's camera takes 9. Leaves, grass, trees and laid surfaces then make 15, a settled rock 16. So our textures sit in Bevy's own slots: leave `depth_map`, and on rocks `emissive_texture`, as they are. Bevy's features `dfg_lut` (its ray tracer turns it on), `area_light_luts` and `pbr_transmission_textures` take 1, 1 and 3 more. `tests/graphics_card.rs` checks this on a device with 16. **The mixed ground of a meadow, `MeadowHandles::turf`, needs 17 with a sky and SSAO together**, so a device with 16 refuses it. Without SSAO it fits, as in our browser playground. Blades on a plain ground make 15 with both: where the meadow is full, use `plain_ground`.

**One graphics card per program.** Whether packed textures work is asked once, when `CoverPlugin` has finished. Call `upload_thing` after that, as in a `Startup` system. Earlier calls get plain textures, four times the size.

### Earth and litter at the foot of a tree

Use `mound.lay_on_soil(height, uv)` with soil from `generate_ground`. Use `mound.lay(height, uv)` for up-green sheets such as `plain_ground`. Keep the tangents on both levels so the same bump catches the sun on both sides of the join.

Real roots dive into the ground. Lay earth against the foot, and the hard line between wood and ground is gone:

```rust
use artifactgen::{cover::{ecology::strew, *}, glam::Vec2, tree::*};

let mound = tree.foot.mound(&Earth::fit(tree.params.kind, &tree.foot, seed));
// The height of your ground at x and z, seen from the tree, and the texture place of your ground there.
let here = my_ground.height(tree_at);
let height = |p: Vec2| my_ground.height(tree_at + p) - here;
let uv = |p: Vec2| (tree_at + p) / metres_per_tile;
// None: a hole in the ground was met near this tree. Draw no earth and no litter there.
if let (Some([near, far]), Some(places)) = (mound.lay_on_soil(height, uv), mound.spots(height, 900, seed)) {
    // Draw both levels with the soil from generate_ground. For an up-green sheet use mound.lay instead.

    let leaves = generate_cover(&CoverParams { species: Species::LeafLitter, tree: Some(Tree::Oak), ..Default::default() });
    let litter = strew(&leaves, 2, &places, LITTER, seed);   // draw with the material of `leaves`
}
```

- `near` has at most 672 triangles, `far` at most 96. Further off, draw none. `strew` stops at the number of triangles you give it. `LITTER` is 2,230, so one tree stays under 3,000 also while `near` fades into `far` and both show.
- Move all of it to where the tree stands, height included. Make the leaves once and strew them under many trees.
- Return NaN where your ground has a hole or ends. `lay_on_soil`, `lay` and `spots` give `None` when one of their samples meets it, and never a broken mesh. A hole of a few centimetres can slip between the samples. If your ground has holes, keep trees at least `Earth::reach` away from them.
- Made for ground that rises up to 20 degrees, and tested there. On steeper ground the wood may end above the ground. Beside a cliff, draw no earth.
- Use it with wood drawn near. The coarser levels of the wood have fewer sides and can leave a gap of some millimetres on a slope.
- Made for stems 2 cm to 3 m thick.
- The outer edge of the strip follows the ground down into furrows. It looks at the ground every 1 to 2 cm, and in wider steps for a longer reach. A narrower furrow can slip through.
- The height of the litter is approximate. A leaf can sink into the earth a little, float a little, or touch the bark.
- `uv` must be the same place as on your ground, or a seam shows. Your ground needs tangents if it has a normal map.
- Under a pine use `Species::Needles` at level 3. Real needles are thinner than a pixel from 3 m on, so give them `height: 1.5, width: 2.4`.
- Grass, stones and feet stand on the earth with `mound.rise(place, slope)`, in metres above your ground. It only reads a small table, so call it for every blade. Measure the mound once per tree and keep it.
- The earth is only something to look at. It has no collider.
- What it costs: 40 trees (20 oaks, 20 pines, 12 m) at 1920 x 1080 with shadows took 21.2 ms a frame on an Apple M3 Pro. Earth added 0.2 ms, earth and litter together 0.9 ms. Making all of it takes 20 to 22 ms a tree on average, and up to 72 ms for a single one, so do it while the game loads.
- `cargo run --release -p bevy_artifactgen --example foot` shows all of this on a slope, with grass.

### Fitting roots and snapped limbs

For a round, upright pole on flat ground, use `root_flare`. For an existing trunk, pass its mesh alone, with positions in metres and Y up. Use the same coordinates for terrain heights.

```rust
let p = RootParams { reach: 4.2, seed, triangles: 2000, lods: 3 };
let levels = root_flare_on(&trunk, |x, z| terrain.height(x, z), &p); // finest first, or None
let (limb, wood) = broken_limb_parts(0.42, 0.75, seed);
```

The 4.2 m limit includes the width of every root, measured horizontally from the centre of the cut at ground level. Three horizontal cuts find the bark in each direction. The trunk can be hollow, lean, be open at the ends, or end a little above the ground. Where a cut misses the bark, the surface retreats inward. You get `None` if there is no usable cut or no room for roots. Two stems that stand apart also give `None`: pass them one at a time. Roots stop at a ledge, a wall or a hole. For a hole, return a height that is not finite.

The first level has at most `triangles`, and each next one a quarter. On a trunk 5 m wide, 2000 triangles look like 8000 from 6 m away, and 500 come close. The 125 level loses the smaller roots, so keep it for far away. The roots form one closed skirt that overlaps the trunk and dips under the terrain. It adds no collider.

For these roots, snapped limbs and ivy stems, use a bark sheet with green pointing towards smaller V. Keep all four tangent components.

Draw `limb.idx[..wood.start]` with bark and `limb.idx[wood]` with pale wood. Both use the same vertex buffers. The limb extends along +Z from zero to 0.75 m including splinters. Embed the base a little way into the trunk. For one material, use `broken_limb`.

## 5. What it costs

Measured on an Apple M3 Pro with 18 GB, release build. Seconds are bake time. MB is texture memory, all levels together.

<!-- costs -->
| rock | box m | texture | seconds | triangles per LOD | MB plain | MB packed |
|---|---|---|---|---|---|---|
| pebble | [0.05, 0.02, 0.04] | 256 | 0.4 | [7696, 1500, 374, 200] | 1.5 | 0.4 |
| cobble | [0.18, 0.11, 0.14] | 512 | 1.0 | [39888, 9992, 1500, 374, 200] | 5.8 | 1.5 |
| small boulder | [0.70, 0.50, 0.60] | 1024 | 4.6 | [234756, 51828, 11848, 1500, 374, 200] | 23.2 | 5.8 |
| boulder | [2.40, 1.50, 1.90] | 2048 | 11.5 | [345140, 90104, 24340, 7276, 1500, 300] | 92.4 | 23.1 |
| outcrop | [7.00, 8.20, 6.70] | 2048 | 15.5 | [671840, 169000, 39576, 9272, 1500, 300] | 92.4 | 23.1 |
| cliff | [8.00, 5.00, 1.60] | 2048 | 13.7 | [281496, 70612, 16088, 3604, 900, 224] | 92.4 | 23.1 |
| Granite tor | [1.20, 0.86, 1.02] | 2048 | 10.3 | [435276, 103152, 27464, 8184, 1500, 300] | 92.4 | 23.1 |
| Granite, fresh break | [1.20, 0.86, 1.02] | 2048 | 10.8 | [459992, 114336, 30096, 8816, 1500, 300] | 92.4 | 23.1 |
| River cobble | [0.30, 0.17, 0.23] | 2048 | 6.0 | [286676, 76084, 21232, 6604, 1500, 300] | 92.4 | 23.1 |
| Desert sandstone | [1.80, 1.30, 1.53] | 2048 | 9.2 | [421064, 108400, 28284, 8236, 1500, 300] | 92.4 | 23.1 |
| Limestone | [1.20, 0.86, 1.02] | 2048 | 11.2 | [465296, 113744, 29820, 8804, 1500, 300] | 92.4 | 23.1 |
| Basalt, bubbly | [1.20, 0.86, 1.02] | 2048 | 12.2 | [433512, 106308, 26360, 7712, 1500, 300] | 92.4 | 23.1 |
| Slate | [1.20, 0.60, 0.90] | 2048 | 15.7 | [577544, 106780, 24620, 7496, 1500, 300] | 92.4 | 23.1 |
| Mossy quartzite | [1.20, 0.86, 1.02] | 2048 | 15.4 | [451512, 116180, 31488, 9352, 1500, 300] | 92.4 | 23.1 |
| Glacier scratched | [1.20, 0.60, 0.96] | 2048 | 10.2 | [346048, 82788, 21396, 6448, 1500, 300] | 92.4 | 23.1 |
| Lichen boulder | [1.20, 0.86, 1.02] | 2048 | 11.2 | [444448, 110632, 28280, 8484, 1500, 300] | 92.4 | 23.1 |
| Cracked granite | [1.20, 0.86, 1.02] | 2048 | 11.5 | [612832, 154132, 38736, 10344, 1500, 300] | 92.4 | 23.1 |
| family of 10 | 0.05 to 2 | 2048 | 18.9 | [10632, 19836, 23320, 43744, 62436, 137756, 144624, 170140, 223748, 217792] | | 17.3 |

| plant | radius m | seconds | triangles per LOD | MB |
|---|---|---|---|---|
| Lawn | 0.055 | 0.2 | [4688, 3100, 1318, 414] | 64 |
| Meadow | 0.07 | 0.2 | [6480, 2608, 1028, 476] | 64 |
| DryGrass | 0.08 | 0.2 | [4180, 2356, 932, 436] | 64 |
| Fescue | 0.06 | 0.2 | [9456, 5448, 2150, 1002] | 64 |
| Clover | 0.09 | 0.2 | [41456, 11728, 2688, 804] | 64 |
| Daisy | 0.045 | 0.1 | [2102, 1690, 712, 373] | 64 |
| Dandelion | 0.11 | 0.1 | [3480, 2580, 1320, 270] | 64 |
| Plantain | 0.1 | 0.1 | [1812, 1388, 682, 212] | 64 |
| StarMoss | 0.035 | 0.1 | [8108, 4920, 2376, 1176] | 64 |
| FeatherMoss | 0.05 | 0.1 | [25936, 17103, 2850, 1330] | 64 |
| Fern | 0.22 | 0.1 | [37826, 12371, 5285, 2895] | 64 |
| Heather | 0.12 | 0.1 | [33796, 21889, 10430, 5509] | 64 |
| LeafLitter | 0.075 | 0.3 | [2096, 420, 98, 50] | 64 |
| Twigs | 0.16 | 0.1 | [754, 312, 156, 66] | 64 |
| Gravel | 0.045 | 0.3 | [572, 320, 150, 80] | 64 |
| Mushroom | 0.08 | 0.5 | [4362, 2616, 1520, 450] | 64 |
| Cones | 0.05 | 0.3 | [28120, 17250, 11164, 2578] | 64 |
| Needles | 0.06 | 0.1 | [12680, 2868, 1248, 416] | 64 |
| RoughGrass | 0.075 | 0.2 | [9000, 3396, 1343, 633] | 64 |
| Cranesbill | 0.055 | 0.1 | [7488, 3884, 926, 280] | 64 |
| Oxtongue | 0.1 | 0.2 | [5470, 2070, 758, 231] | 64 |

The last rock row is a family: ten stones in one 2048 texture, with the finest level of each. Packed means after `compress()`.

Soil, 4096 texture, 2 m tile: 3.4 s, [125000, 968] triangles (near, far), 256 MB. Set `texture_size: 2048` for a quarter of the memory.
<!-- /costs -->

Run it yourself: `cargo run --release -p artifactgen --example cost`.

A meadow without end, on an M3 Pro at 1920 x 1080, seen from 1.5 m (`cargo run --release -p bevy_artifactgen --example meadow -- x time`):

| | triangles |
|---|---|
| plants close to the eye, below 1.3 m only | up to 6,480 each |
| blades in view, to 400 m | 570,000 |
| flowers in view, on top of that | 190,000 |
| ground | none of its own |

The example prints the memory of your mix. With grass, flowers and trees, Bevy's mesh buffers hold 584 MB on the card after a walk. With 76 bytes a corner in place of today's 52 they held 690.

What blades and their shadows add to a plain ground. Each number is the mean of two runs with two readings each, which differ by up to 0.4 ms:

| | shadows to | grass | grass and flowers |
|---|---|---|---|
| no smoothing | 15 m | 6.8 ms | 8.5 ms |
| four samples | 15 m | 9.1 ms | 10.9 ms |
| four samples | 40 m | 9.1 ms | 11.5 ms |

**To save time on a slow machine, take fewer blades first and shorten the range last.** Both cost looks, and judges who saw them beside the full meadow never chose them. With four samples, flowers and shadows to 15 m, 10.9 ms:

| | saves | what one sees |
|---|---|---|
| no smoothing | 2.4 ms | jagged blades, unless you smooth another way |
| no flowers | 1.8 ms | grass alone |
| `per_100m2: 200_000` instead of 300,000 | 2.1 ms | dark flat ground between the tufts |
| `per_100m2: 150_000` | 3.4 ms | more of the same |
| `fade: (106.0, 200.0)`, blades to 200 m instead of 400 | 0.7 ms | far hills like green plastic, and a line where the grass stops |

On a walk over hills, with four samples, shadows and trees, half of the frames take less than 22.1 ms with flowers and 18.3 without, and 99 of 100 less than 26.6 and 21.3. The slowest are mostly those that lay new grass or flowers. Try it: `-- x time rolling walk=40:600`.

**Room for flowers.** Bevy keeps meshes with corners of one size in one buffer on the card. When a new one no longer fits, the buffer grows by half and all of it is copied: in this example one frame of 40 to 140 ms on the first walk. So when the first flowers of a field stand, `MeadowPlugin` works out about what a fast walk through the thickest drifts within 160 m needs, puts an empty mesh of that size on the card, and lets it go four frames later. The buffer mostly keeps the room. That makes a long frame rarer; it is an estimate, and your own meshes can take the room or make the buffer grow. `FlowerRoom(80.0)` is the most the empty mesh takes, in megabytes, and the buffer may grow by more than that. **If your game is short of memory, insert `FlowerRoom(0.0)` before the field.** Nothing is taken without flowers in drifts, on WebGL 2, or on a card whose largest buffer is below 1 GB.

Start with rocks at `texture_size: 1024` and a small planted area. Clover, Fern, Heather and FeatherMoss cost the most triangles.

## 6. Other ways to use it

- **Files instead of code.** The `artifactgen` command writes `.glb` files with levels of detail, and dresses an `.obj` mesh of yours; `README.md` shows how. The playground's Export GLB button writes `.glb` files, and so does `artifactgen::export::write_glb`. Plants from GLB have no wind. A GLB or PNG holds each texture at full size only. For pine and oak leaves the smaller copies in `Tex::mips` are drawn anew from the same needles and leaves, not averaged. If your engine can take them, upload them all: copies it makes itself can turn far pine tufts into lobes.
- **A cache.** `generate_cached(&params, folder)` loads the rock, or bakes, packs and keeps it. New settings or new generator code bake again. Old files stay until you empty the folder. Plants and soil have no cache yet.
- **Your own renderer.** `rock.save(path)` writes one plain file: a JSON list, then textures, vertices and indices. The layout is at the top of `crates/artifactgen/src/rock/store.rs`.
- **Packed textures.** `rock.compress()` turns colour, roughness and mask into BC7, and normals into BC5. That is a quarter of the memory. BC5 holds x and y only: rebuild z in the shader, as Bevy's `StandardMaterial` does. Export GLB files before you compress.
- **Ray tracing (Bevy Solari).** Use `upload_cover_rt`, not `upload_cover`. For walls, beams and the wood of trees use `upload_solids_rt`, for loose stones `upload_family_rt`; both give the finest level only, which rays then meet at every distance. `upload_leaves` gives you the rest of a tree for the usual way of drawing. Leaves and twigs of trees, hedges, reeds and ivy are missing there: they are cut-out cards, and Bevy's rays meet the whole card. The wide meadow has no meshes that rays could meet. Use `upload_rock` with textures that are not compressed, because Solari does not rebuild z. Add `RaytracingMesh3d` yourself. Light does not pass through leaves there, and plants stand still.
- **Physics.** `rock.colliders(most, points)` gives convex hulls in metres. `(1, 32)` suits a rock that rolls, `(4, 32)` follows a ledge more closely. Stones in a family have theirs in `stone.colliders`. **The mesh stands out of its hulls**: about 18 cm at worst for a 4.6 m rock, with one hull or six. `proud(&mesh, &hulls)` measures it for yours, for any level.

## 6b. Shapes on purpose, and breaking them

A rock is solid stone all the way through. A cut or a break shows the inside: beds and shells in limestone, bubbles in lava, leaves in slate.

```rust
use artifactgen::rock::*;

// A limestone heart, 1 m wide. `How::Cut` saws it out of a block; `How::Broken` lets the rock break towards the shape.
let stone = RockParams::fit(RockKind::Limestone, Vec3::ONE, 7)?;
let heart = stone.carved(Carve { outline: Outline::Heart, how: How::Cut, ..Default::default() }, 1.0);
let asset = generate(&heart)?;

// Hit it. `at` and `dir` are in metres on the whole rock, which stands on y = 0.
let hit = heart.strike(at, dir, 0.3, seed)?;
let left = generate(&hit.rock)?;            // replaces the old rock, same place
for piece in &hit.pieces {
    let p = piece.generate()?;              // stands on its own foot
    // Spawn it at `piece.at` and give it to your physics with `p.colliders(1, 32)`.
}
// Keep `hit.rock` as the new rock: the next `strike` goes on from there. Pieces can be hit too: `piece.params.strike(..)`.
```

- **Round things `Cut`, craggy things `Broken`.** Straight joints wrap a ball like bricks. `Broken` now eases them on round outlines, but `Cut` with `age: 1.0` still gives the better boulder.
- **A distance you can trust:** `Carve { within: Some(0.15), .. }` keeps the surface within 15 cm of the outline, both ways. The stretch to the exact box can add a little. `asset.stray()` gives the measured middle and worst distance for each level of detail. Use it when the game's own shape is the collider.
- **`soften`** rounds the corners of a coarse outline by this many metres before the cut, so its triangles do not show.
- **`RockParams::fit_outline(kind, carve, size, seed)`** wears a carved stone to suit its size.
- **`generate_together(&[params], texture_size)`** bakes many different stones into one shared texture.
- **Outlines:** `Heart`, `Arch`, `Star`, `Ring`, `Ball`, `Block`, `Teapot`, `Rabbit`, `Lines` (your own closed lines) and `Mesh` (your own triangles). Open undersides, split edges and crossing parts are closed for you.
- **Levers in `Carve`:** `strict` (broken rock: 0 hints at the shape, 1 keeps to it), `age` (cut rock: 0 today, 1 covered in stains and lichen), `marks` (saw grooves), `puff` (how far flat outlines swell).
- **Other ways to break:** `shatter(count, seed)` for the whole rock, `halve(at, normal, rough, seed)` for one plane.
- **`Struck::fall`** works out how the pieces drop and come to rest, if you have no physics engine. Each path holds 60 places a second. Play each path to its own end and then keep its last place. The heap settles when every piece has support and moves less than a millimetre over the last fifth of a second. The simulation stops after nine seconds even if a piece is still moving.
- **Smash a rock:** pass `Blow::From { at, speed }` as the push. It drives every piece away from `at`, a place in your world. About 3 m/s turns a rock of one metre into a heap, 6 scatters it. A rock twice the size needs 1.4 times as much. The solver pushes overlapping blocks apart, which can add a little energy to the fall. With `Blow::From` and a speed above zero the blocks fall first, and splinters fall around them. There they never move a block, and one that gets pressed into the soil stays while a block lies on it. Splinters that lie there from an earlier blow keep to this after a plain `Vec3` too, as from a hammer or a saw. Fresh ones thrown with a plain `Vec3` fall together with the blocks and can move them. A plain `Vec3` still throws the pieces that broke out one way, and the rest of the heap only feels them.
- **Splinters:** `rock.shatter(12, seed)?.splinter(30, seed)` adds small stones from the cracks, 60 at most for each call. Their sizes follow the volume of the rock: 15 cm down to 2 for a compact one of a metre. Dust below 6 mm is left out. At most six of them differ, so bake each `params` once and draw it several times. `Piece::is_splinter` tells them apart. Don't break one again.
- **After a rock has moved,** keep its remnant as `rest.loose()`. Otherwise the next blow treats it as planted in the ground. For `Blow::From`, call `cut.smashed()` before the fall: it marks all pieces. Call it too when a later hammer or saw hits a piece that is smashed, or one that has moved and lies in that heap. The heap then settles gently. Without it a touch can send a resting block sliding by a metre. Leave it out for a rock beside the heap that still stands in the ground, or the ground pushes it out. Keep its chips as `piece.smashed()`. Keep a slot for every piece, also for one that did not bake: the falls count them all.
- **`Struck::fall_with`** solves another blow after the pile has settled. Keep each original `Piece` with the last position and rotation of its foot. Supply every other piece of the same rock in stable order, including the standing base. A remnant that still stands over its foothold acts as ground. Hit the base itself to test whether the new cut has undermined it.

For example, `hit` is the part to replace, `pos` and `rot` are its resting pose, and `cut` is the result of breaking it in the original rock frame.

```rust,ignore
let shift = pos - rot * hit.at;
let others = [(&base, base_pos, base_rot), (&chip, chip_pos, chip_rot)];
let (rest, fresh, old) = cut.fall_with(push, rot, shift, ground, seed, &others);
```

Play all three sets together. Replace the hit slot with `cut.rest`, or with `cut.rest.loose()` if its path has more than one pose, append `cut.pieces`, and match `old` to `others` in order. A one-pose path stays put. Work off the frame thread. A 30-piece fall can take hundreds of milliseconds. Pieces carry collision data and have no built-in save format. Rebuilding them from saved blows can take tens of seconds. A later hit stored at a world position can miss after a version change.

Loose stones use convex bounds. A stone balanced over a hollow in a loose part can miss the wake-up if every new fragment lies beyond its reach. The fixed base uses its cut surface, including hollows.
- **Bake at load or compile time.** Working out a blow takes about half a second, and each piece then bakes like a small rock. For breakables, bake whole and broken versions ahead and swap them.
- **Meshes and jobs saved with `serde` belong to one version.** `MeshData` has the new fields `below` and `flutter` in the middle. A file or a browser worker from before cannot read what the new version writes, nor the other way round. Bake again, and update the page and its worker together.
- **Pieces rely on the same version of the generator.** A saved `RockParams` with chops looks different after an update.
- **Plants:** `Site.bed` keeps planting inside an outline, and leaves at the rim lean out over it. `ecology::dress(site, layers, &asset.spots(ecology::spot_area(layers), seed))` grows plants over a rock. Fresh breaks stay bare. Parent the plants to the rock, so they move with it.

## 7. Known problems

Please do not spend time finding these again.

- **It does not pass for a photo yet.** In a blind test on 25 December 2026, two AI judges spotted every render. A second test asked only how believable each asset is, whatever the light: real photos scored about 9.7 out of 10, our slate, lichen rock and limestone 7.4, lava 6.7. Main complaints: slate grain looks like wood, limestone slots are too straight, cracks do not shift the rock, small bubbles in lava look flat, leaf veins are faint.
- **Dense plants are slow.** The example in section 3 plants 4,275 tufts in a 4 m circle and runs at 26 frames per second. Use a smaller radius or lower `amount` first, or `cover::meadow` for a whole field.
- **Baking uses every CPU core.** It runs in the background, but the loading screen can stutter while it works. The example takes about 12 seconds the first time and 2 after that, when the rock comes from the cache.
- **Some pillars get stretched to reach their box.** `rock.stretch` shows by how much. In our tests one of six did, twice its height. Try another seed if a side is above 1.2.
- **Pillars and slabs have less detail for their size**, because the mesh grid follows the longest side. Raise `mesh_resolution` if you see it.
- **Mossy rocks bake slowest**, up to about twice as long.
- A shape smaller than about four of the rock's own blocks gets lost in `How::Broken`. Use a larger size or `How::Cut`.
- Sawn sandstone can still look like pale wood from a distance.
- Thin parts of a broken shape, such as a rabbit's ear, can stand where a real one would have snapped.
- **Big cliffs can show their tile at middle distance.** The wide layer hides the repeat from 10 m and from 300 m. At about 50 m a careful eye still finds it.
- **Thatch edges have a few small dents** where two rows overlap.
- **The leaf maps of pine and oak end at 32 x 32 pixels on purpose.** Sixteen pictures share them, and in smaller copies the neighbours run into each other. Upload `Tex::mips` as it is and let your engine make no smaller ones.
- **A few oaks have small faults we know.** Of 60 oaks we tested, one has two big limbs that go through each other: seed 18 at 9.5 m. A 12 m oak with an `age` under 0.15 can show thin wood without leaves for up to an eighth of its height; `None` never gives such a tree. Four of the twenty old oaks we looked at have a few leaves low at the stem, under 1.8 m. The foot changes a little by leaps if you change the `height` of an oak and not its `age`.
- **Leaves of a very tall oak are larger than real ones.** On oaks as `fit` makes them a leaf is about 9 cm long close by up to about 23 m, as in nature. Above that the leaves grow, to about 11 cm at 28 m. The furthest level draws fewer and larger leaves on every tree.
- **Open: we have not checked the cut-out of pine and oak leaves after BC7.** Their smaller copies are drawn with an exact edge at one half, and compression may shift a few pixels across it.
- **Far trees in exported files are three crossed cards.** From closer than their switch distance you see the cards. Bevy uses `Turning` instead.

## 8. Your task

1. Pick **two rocks and two plants** that suit your game's world. Say why.
2. Bake them on a loading screen or in a build step.
3. Place them in a real level, next to the art you already have. Do not make a separate test scene only.
4. Check the list below. Take screenshots from the player's normal camera, and one close up.

| Check | Pass means |
|---|---|
| Builds | No version conflicts, no changes to artifactgen |
| Loads | The game does not freeze while baking |
| Scale | The rock has the box you asked for, and looks right for its size next to a character |
| Contact | Nothing floats or sinks |
| Light | Looks right in your brightest and your darkest light. If a colour is off, check the scene light before the material |
| Style | Sits well next to your existing art |
| Motion | No flicker or sudden jumps when the camera moves |
| Speed | Frame time before and after, same place, same settings |
| Repeat | Same seed gives the same asset after a restart |

## 9. Feedback form

```
Game, Bevy version, machine:
Assets made (settings and seeds):
Bake time in total:
Frame time before / after, number of rocks and plants:
Checks that failed, with screenshots:
What was missing from the API or from this file:
What you had to work around:
The one thing to fix first:
```

Say what you measured and what you only judged by eye. If you did not check something, say so.
