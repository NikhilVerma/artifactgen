# Changes

The same settings and seed give the same asset on the same version. A new version may change shapes. That is always listed here.

## Unreleased

- `root_flare_on` fits a continuous ring of buttresses to the trunk and terrain within a set distance and a set number of triangles, with lighter levels. `root_flare` uses the same closed shape and `broken_limb` includes splinters in its length. Both change shape for existing seeds. `broken_limb_parts` separates exposed wood for shading.
- Wind: every blade and stem now moves as one from a fixed root, and springs back at its own speed. Each kind of plant has its own stiffness: moss hardly moves, and mushrooms, cones, litter and stones stay put
- **Dress a mesh you already have** (`skin::weather`): stone, brick, plaster, metal, bark and more on its own shape, worn and stained where it should be
- **Surfaces that repeat** (`generate_sheet`): cliffs, masonry, plaster over brick, rusted metal, bark, roofs, roads, ice, snow. Variants fit each other. `laying` spreads one tile over a large cliff or wall without a grid, in Rust and WGSL, `broad_over` adds the big forms of each kind of rock, and `LaidMaterial` does it all in Bevy
- **Moss has causes**: it gathers at the foot, in joints, under ledges and where water runs down, with bare wall between. Every wall, sheet and dressed mesh with `moss` above 0 looks different for the same seed. On a laid surface it follows the joints of the stones you see, through `lay_moss`: the blue of the wide `orm` now says how damp it is, not where moss is
- `Masonry::vary`: how much stones differ in colour. **Stone walls are calmer for the same seed.** `vary: 1.0` gives the old mix. Shapes do not change
- `SheetParams::relief`: one strength for height, normals and occlusion, and for the cushions of moss on it
- **Mossy sheets look different for the same seed**: on a sheet used alone, moss now also sits on the upper rims of stones, as it does on a laid one
- Settings saved without `vary` load as 1, so old bricks and stones keep their mix
- **Limestone and granite cliffs look different for the same seed**: a heap of broken blocks with real depth, 0.3 to 6 m wide and up to 1.4 m from the deepest gap to the highest face. Each block has tilted faces and worn or fresh edges, `age` rounds them, and long joints run through the wall. Rubble lies in broken zones, large blocks stay whole elsewhere, and granite has rolled shoulders and clefts that pinch shut. Colour has a cause and no light in it: grey crust on old faces, warm fresh breaks, water stains over several blocks, rust from seams, lichen. Height, normals and occlusion come from the same field in metres, so `height` is fit for parallax. One tile repeats more plainly than before, so lay it with `laying()`. **`Laying` has a new field `slip`**: on limestone and granite each piece also moves up or down on its own, so no mark walks along a band. It travels in `rule.x`, so take `lay.wgsl` and `uniform()` from the same version. Masonry and the other rocks lay as before. Variants of these two agree along their whole rim and differ inside, `ledges` acts on granite too, and `cracks` acts above 1.5. A tile bakes 1.3 to 1.4 times as long, a limestone variant other than 0 about 1.75 times. Granite from 300 m has corners that come and go and fewer wet streaks. Slate, sandstone, basalt and quartzite cliffs do not change
- **Built things:** walls with arches, battlements and broken ends, fallen blocks, timber with splintered ends, roof edges
- **Broken walls come down stone by stone.** A stone falls when too little lies under it or it reaches out too far, a long one snaps where its seat ends, and fallen blocks lie on a broad face, so the break is steep and toothed, with a packed core, a ragged top and a low stump. `fallen` lays blocks, chips and a heap where they landed. Chips and heap are not drawn far away. A wall with `broken` above 0, and its fallen blocks, look different for the same seed. Whole walls do not change
- **Grown things:** pine, oak, beech and birch, in leaf, bare or dead, down to a six-triangle far tree; hedges, reeds, ivy and hanging moss that climb what you give them; loose roots and broken limbs for a trunk of yours
- **Forests cost much less in Bevy**: 300 oaks add 4.5 ms instead of 10.0 on an M3 Pro, 300 pines 7.2 instead of 11.1, and 3.8 and 6.3 with `ThingHandles::cut_once`. Leaves are lit once per pixel, and `Turning` is a far tree that faces the camera and the sun, 12.6 MB a kind. Trees keep their own shade where the sun's shadow maps end. `upload_thing` now also takes `Assets<FarMaterial>`. Every material draws on devices that allow only 16 textures in a shader, as WebGPU promises. For that `Stone` and `Laid` lost their texture fields, and the crate no longer turns on Bevy's `pbr_transmission_textures`. Meshes and textures of old seeds stay the same, but far trees look different in Bevy: smaller leaves, no crossed cards
- **Snow** that settles, drifts and hangs in icicles
- `thing::Thing` asks for any of these in one way. `artifactgen build` and `artifactgen dress`, the Blender panel and the playground use it
- Rocks: small stones are no longer cubes, boulders touch their box in points, `within` keeps a carved stone close to its outline, open outlines are closed, `ground_shade` makes the dark foot. **The same seed gives another rock than in 0.1.0**
- `compress_small`: 39 MB a surface at 4096 instead of 67
- **Meadows to the horizon** (`cover::meadow`, `MeadowPlugin` in Bevy): real plants close to the eye, their blades as few triangles to 400 m with ordinary shadows, and ground as an ordinary material between them. Your engine does all the light. About 300,000 triangles for the 100 m² round the eye. Daisies and dandelions stand in loose drifts, with petals close by and their colour on the next hill. A density map makes paths, bare spots and borders. All of it is plain data for other engines. Plants of old seeds do not change
- **Single plants as blades** (`cover::single`, `upload_singles` and `spawn_single` in Bevy): every variant of a plant you baked, as about 120 triangles near by and 5 far off, for games that place plants one by one. Judged alone, from all sides, with the shade and the mean colour of the real plant. Real plant and blades overlap where one takes over, and one shadow runs through. Kinds whose blades would cover too little, such as leaf litter, keep their real meshes. The guide says when blades save time and when they don't
- **Meadow tiles for your own renderer.** If you followed `cover::meadow` before its release:
  - **No light is baked in any more.** `Meadow::answer`, `Answer`, `SUNS`, `TURNS` and `VIEWS` are gone. `Meadow::above` holds a `PbrTextures` for each tile: leaf colour, normal, occlusion, roughness and height. Blades cast ordinary shadows, and `Laws::lost` is 0 for a meadow
  - Tiles repeat after `REPEAT` (16), so `Meadow::piece` can join them. **The same seed lays its tiles in another order**
  - Blades go to 400 m (`fade`), and with `uneven` above 0 plants stand in groups and differ in height, bend and age. **Your meadow looks different**
  - `Laws` has `spare`: from 8 m on fewer and wider blades stand. **Without it in your shader blades pop.** Far off, blades take on `far.color`. The guide has the lines
  - **Daisies and dandelions in a meadow look different**: they stand in drifts (`Meadow::drift`) and on top of the grass, not in its place. They are no longer in `Tile::levels`: `Meadow::flowers` gives those of a square as one mesh, and `Meadow::blooms` their colour far off. Their `rank.w` is 2 or 4 higher, so take it `% 2`. Daisies are twice as large. `Meadow` lists the `species` of its layers
  - The ground of a meadow has the colour of a deep layer of its leaves, worked out from their own colour (`deep_layer`): darker and greener than one leaf, in any light. Before it was a fixed tint. What leaves hide from each other in there is part of that colour, so the occlusion of `Meadow::above` goes to 1 from afar and holds only what the blades above hide close by. **A meadow with the same seed looks a little different**
  - Bevy: light through leaves stops where something hides the sun. Put `TransmittedShadowReceiver` on your ground. Known gap: motion vectors for TAA do not know that blades change their width as you walk
  - Bevy: plants close by lose the plain ambient light that leaves hide, as they did that of an environment map. **Plants from `CoverHandles` are a little darker inside under `AmbientLight`**
  - New: `Blades::open`, and in Bevy `plain_ground` and `plain_blades`, for renderers without our shaders
  - Bevy: single plants are drawn as before, but for rounding: 52 of 6.2 million colour values in our test picture differ, by 5 of 255 at most
  - `Meadow::above` is **one for each tile**. Lay the one that `at` names, turned like the tile. One picture everywhere showed as rows of pale bands
  - New `MeadowParams::uneven`, 0.6 by default: drier, darker, taller and lower patches several metres wide. **Your meadow looks different with it.** Set it to 0 for the even look, or if your renderer does not draw `Meadow::broad` yet
  - Pick a tile's level by the distance to its **nearest point** (`apart`), not to its middle. By the middle, blades go too early
  - `SUN_LOST` is gone. Each single plant has its own `Laws::lost`, two numbers, and `Laws::sunlit` uses them. Code that lists every field of `Laws` needs `lost`
  - Blades of the same seed look different: thinner near the eye, and they keep their shape from one mesh to the next. The budget now counts from the eye of one who stands (`EYE`)
  - The shader takes a plant's `MeshTag` and scale into account for single plants only
- Bevy: `spawn_cover` rounds the distances of its levels to a few steps, at most 4.4 % off (`scale_step`). Before, plants that each had a size of their own could use up Bevy's list of ranges
- **Leaf litter looks different far off for the same seed**: its lightest level now keeps the lobes of each leaf, and has more triangles for it (72 to 136 a plant). All other plants, and the nearer levels, stay as they were
- `CoverParams::texture_size`: smaller textures for a plant. The default stays 2048. Code that lists every field of `CoverParams` needs the new one
- Bevy: plants that fade between two levels no longer leave black holes when the camera draws depth first
- Plants: `afford` keeps a patch within a triangle budget
- `aux.x` now also numbers the stem in its whole part. Take the fraction to get the metres

## 0.1.0

First public release.

- Six kinds of rock, eleven presets, exact sizes in metres, up to six levels of detail, colliders and a mask for blending with the ground
- Rocks cut or broken into a shape, and hammer, saw and shatter with a real inside
- Lichen, moss, water stains, glacier scratches, lava bubbles, limestone channels
- 21 kinds of ground cover: grasses, weeds, mosses, fern, heather, leaf litter, twigs, gravel, six mushrooms, three cones, pine needles
- Soil that tiles, and planting where species compete for light and water
- Bevy 0.20 crate, `artifactgen` command, Blender add-on, desktop playground and browser playground
