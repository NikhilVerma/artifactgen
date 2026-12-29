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
bevy_artifactgen = { git = "https://github.com/NikhilVerma/artifactgen" }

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
6. **The same settings and seed give the same asset** on the same version.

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
- **Every place on the mesh needs a spot of its own in the picture.** UVs from 0 to 1, no repeats, no two faces on one spot, at most two million triangles, maps and mask not packed or compressed yet. Otherwise you get a `GrowError` that says what is wrong. The check for overlaps is approximate: it looks at a grid of 1024 x 1024 points and lets half a percent pass, so it can miss thin overlaps. Leave a gap of some 16 pixels between the pieces of an atlas.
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

**Soil**: `GroundParams`, from `generate_ground`. The tile repeats. `Ground::height(x, z)` gives the height anywhere.

**Wind**: change the `Wind` resource. `strength: 0.0` stops it, 0.35 is a light breeze, 1 is a strong wind. Long grass gives most, moss hardly moves, and mushrooms, litter and stones stay put (`Species::give`). If you write your own shader: in `aux` (the second UV), the fraction of `x` is how far a point moves in full wind, in metres, and the whole part numbers the stem it belongs to.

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
- **Normal maps:** red points to the right of the picture and green points **up** it, as in OpenGL, glTF, Bevy, Unity, Godot and Blender. For Unreal and other DirectX-style engines turn the green round: `g = 1 - g`. This holds for every normal map that artifactgen makes.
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

300 oaks add 4.5 ms a frame at 1920 x 1080 on an M3 Pro, and 300 pines 7.2 ms, with shadows on. If no two trees stand at the very same place, call `handles.cut_once(..)` after `upload_thing`: then it is 3.8 and 6.3. One oak close by adds about 1.2 ms. **Give your camera `DepthPrepass` and `Msaa::Off`**: Bevy does neither by itself, and leaves are lit once only after a prepass. A kind of tree takes 12.6 MB for its far picture, on top of its bark and leaves. `examples/forest300.rs` measures it on your machine. To pay less, pass a lower `quality` to `spawn_thing`: every switch to a lighter level then comes sooner.

**Trees in your own engine.** Two things save most of the time:

- **Draw a depth prepass, then light only where the depth is equal.** Write no depth in that second pass. Keep the alpha test in it. You may leave it out, for a sixth less time, if no two cards ever lie in one plane: no two trees at the very same place, and no flat (orthographic) camera. Mark the position `@invariant` in both passes. Otherwise you light every hole in every leaf card.
- **Use `Baked::turning` from `turning.from` metres on**, in place of the part named `far`. It is one card that turns to the camera, with 64 pictures of the tree from the upper half of the sky. It holds colour, normals and depth, and no light. From the end of the first level on, let the same card face the sun and cast the shadow, and write its depth. The notes on `Turning` say where each picture lies, and `turn.wesl` in `bevy_artifactgen` shows the sums. It comes packed as BC7, with all three numbers of the normal. For a device without BC7, `Tex::unpack` gives plain colours at four times the size; `bevy_artifactgen` does that by itself.
- **Let the sun's shadow maps reach your last tree.** Past their range every crown lights up at once. In Bevy, set `maximum_distance` of `CascadeShadowConfigBuilder`: 300 m cost no more than 60 with 300 oaks, in high and low sun, because far trees cast their shadow with one card. Keep `first_cascade_far_bound` at 7 to 10 m, and shadows nearer than that stay as sharp as before. If your maps must end sooner, `crown.wesl` reads the depth pictures from the sun's direction instead, and fades in over the last fifth of the range. It only takes away sunlight that your maps let through, never the other way round. For the engine's shadows alone, let the maps reach a quarter further than your last tree: 375 m for trees up to 300 m.
- **Dim sky light by the share in the leaves, once.** `aux.y` of the mesh, and red in the far picture, hold how much of the sky a place sees between the leaves of its own plant. Multiply it with red of the texture, if you use that as occlusion. Where your engine has screen-space occlusion too, take the darker of the two, don't multiply them: both know the leaves close by. Use it for light that a leaf bounces and for light it lets through, from the sky and from plain ambient light. Leave sun and lamps alone.
- **Let sky light bounce on inside a crown.** Of the light that hits a leaf, its colour `w` says how much goes on, bounced and let through together. So a place that sees the share `v` of the sky gets `v / (1 - w (1 - v))` of its light, for each colour. Keep `w` at 0.95 or less. That is never more than the open sky gives. Do this for leaves only, and only with `v` of the plant itself: bark, and a leaf beside a wall, keep your engine's own occlusion. Take the darker of the two at the end. `leaf.wesl` does this in Bevy.
- **Sunlight that bounces between leaves is up to your engine.** We add none. If the shaded side of a crown is too dark for you, use the engine's own bounced light: irradiance volumes or light probes under the crown, or ray tracing. And check the lower half of your sky map: ground in the noon sun is bright, and it lights a tree from below.
- **Make the leaves of trees, hedges and ivy rougher than the map says.** Their cards share the soft direction of the crown, so with the map alone they all glint at once, and in low sun the crown looks frosted. Take `m`, the mean of `abs(dot(normal, face))` over all triangles of the leaves, weighted by area, where `face` is the triangle's own direction. The hidden spread is `s = 2 (1 - m²) / (3m - m³)`, and the new roughness of each texel is `(r⁴ + s)^¼`, at most 1. Take it for leaves only, not for wood; in the far picture leaves are where alpha of the packed map is above 0.05. Our oak goes from 0.55 to about 0.8. `bevy_artifactgen` does this by itself in `upload_thing`, with the finest level of each kind of leaf.

**Limits of far trees.** Scale trees evenly. A fence inside a far crown cuts it along a flat plane. Lamps also see that plane, only the sun sees the real depth. In Bevy, leaves and wood always draw forward, also on a deferred camera. Past the shadow maps a tree shades only itself: no shadow on the ground, none from its neighbours, and none from a sun below the ground. It is a little too dark behind gaps in the leaves, because the depth pictures have no gaps.

**Few textures.** WebGPU promises 16 textures in one shader, and some devices give no more. With SSAO, temporal antialiasing, contact shadows, a sky and blue noise on, Bevy's camera takes 9. Leaves, grass, trees and laid surfaces then make 15, a settled rock 16. So our textures sit in Bevy's own slots: leave `depth_map`, and on rocks `emissive_texture`, as they are. Bevy's features `dfg_lut` (its ray tracer turns it on), `area_light_luts` and `pbr_transmission_textures` take 1, 1 and 3 more. `tests/graphics_card.rs` checks this on a device with 16.

**One graphics card per program.** Whether packed textures work is asked once, when `CoverPlugin` has finished. Call `upload_thing` after that, as in a `Startup` system. Earlier calls get plain textures, four times the size.

### Fitting roots and snapped limbs

For a round, upright pole on flat ground, use `root_flare`. For an existing trunk, pass its mesh alone, with positions in metres and Y up. Use the same coordinates for terrain heights.

```rust
let p = RootParams { reach: 4.2, seed, triangles: 2000, lods: 3 };
let levels = root_flare_on(&trunk, |x, z| terrain.height(x, z), &p); // finest first, or None
let (limb, wood) = broken_limb_parts(0.42, 0.75, seed);
```

The 4.2 m limit includes the width of every root, measured horizontally from the centre of the cut at ground level. Three horizontal cuts find the bark in each direction. The trunk can be hollow, lean, be open at the ends, or end a little above the ground. Where a cut misses the bark, the surface retreats inward. You get `None` if there is no usable cut or no room for roots. Two stems that stand apart also give `None`: pass them one at a time. Roots stop at a ledge, a wall or a hole. For a hole, return a height that is not finite.

The first level has at most `triangles`, and each next one a quarter. On a trunk 5 m wide, 2000 triangles look like 8000 from 6 m away, and 500 come close. The 125 level loses the smaller roots, so keep it for far away. The roots form one closed skirt that overlaps the trunk and dips under the terrain. It adds no collider.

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

Start with rocks at `texture_size: 1024` and a small planted area. Clover, Fern, Heather and FeatherMoss cost the most triangles.

## 6. Other ways to use it

- **Files instead of code.** The `artifactgen` command writes `.glb` files with levels of detail, and dresses an `.obj` mesh of yours; `README.md` shows how. The playground's Export GLB button writes `.glb` files, and so does `artifactgen::export::write_glb`. Plants from GLB have no wind. A GLB or PNG holds each texture at full size only. For pine and oak leaves the smaller copies in `Tex::mips` are drawn anew from the same needles and leaves, not averaged. If your engine can take them, upload them all: copies it makes itself can turn far pine tufts into lobes.
- **A cache.** `generate_cached(&params, folder)` loads the rock, or bakes, packs and keeps it. New settings or new generator code bake again. Old files stay until you empty the folder. Plants and soil have no cache yet.
- **Your own renderer.** `rock.save(path)` writes one plain file: a JSON list, then textures, vertices and indices. The layout is at the top of `crates/artifactgen/src/rock/store.rs`.
- **Packed textures.** `rock.compress()` turns colour, roughness and mask into BC7, and normals into BC5. That is a quarter of the memory. BC5 holds x and y only: rebuild z in the shader, as Bevy's `StandardMaterial` does. Export GLB files before you compress.
- **Ray tracing (Bevy Solari).** Use `upload_cover_rt`, not `upload_cover`. Use `upload_rock` with textures that are not compressed, because Solari does not rebuild z. Add `RaytracingMesh3d` yourself. Light does not pass through leaves there, and plants stand still.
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
- **`Struck::fall`** works out how the pieces drop and come to rest, if you have no physics engine.
- **Bake at load or compile time.** Working out a blow takes about half a second, and each piece then bakes like a small rock. For breakables, bake whole and broken versions ahead and swap them.
- **Pieces rely on the same version of the generator.** A saved `RockParams` with chops looks different after an update.
- **Plants:** `Site.bed` keeps planting inside an outline, and leaves at the rim lean out over it. `ecology::dress(site, layers, &asset.spots(ecology::spot_area(layers), seed))` grows plants over a rock. Fresh breaks stay bare. Parent the plants to the rock, so they move with it.

## 7. Known problems

Please do not spend time finding these again.

- **It does not pass for a photo yet.** In a blind test on 25 December 2026, two AI judges spotted every render. A second test asked only how believable each asset is, whatever the light: real photos scored about 9.7 out of 10, our slate, lichen rock and limestone 7.4, lava 6.7. Main complaints: slate grain looks like wood, limestone slots are too straight, cracks do not shift the rock, small bubbles in lava look flat, leaf veins are faint.
- **Dense plants are slow.** The example in section 3 plants 4,275 tufts in a 4 m circle and runs at 26 frames per second. Use a smaller radius or lower `amount` first.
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
