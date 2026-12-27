# Changes

The same settings and seed give the same asset on the same version. A new version may change shapes. That is always listed here.

## Unreleased

- **All baked moss looks different for the same seed**, on rocks, walls, sheets and dressed meshes. They now share one moss: tufts of half a centimetre to three, sharp stars in one place and soft velvet in the next, on cushions of ten centimetres. Each cushion and tuft has its own green, young growth is paler, old leaves are browner, and the colour holds no shade. On rocks the moss stands up from the stone at its rim, so **meshes of mossy rocks change too**, by up to 7 mm. A mossy rock takes about 1.3 times as long to bake
- **Texture layout of rocks changed**: steep patches that smeared into streaks get their own piece of the texture. UVs differ for the same seed, shapes do not
- **Existing seeds change** on far and broad cliffs of all six stones, rocks and surfaces with baked moss, pitted basalt rocks and split wooden shingles. Ledges, moss gaps, bubbles and splits lose their painted shadows. Long cracks on distant granite now have depth. Moss on sheets and rocks and lava bubbles affect the optional sky occlusion map. Moss species blend on rocks, and fine shoot relief fades on coarser maps.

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
- **Limestone cliffs changed once more for the same seed**: blocks look worn, not cut. Tops roll over, undersides stay sharp, and at an upright joint mostly one side crumbles while the other stays hard. A joint opens a few centimetres and narrows to a hair. Neighbours and the parts of a broken block differ more in depth, the middle blocks are angular and bedded, and thin level beds run on through one block after another. Fewer faces are upright, so coarse parallax shows fewer ribs. Colour holds only dirt, and occlusion comes from the height alone. Mean colour stays. A tile bakes 1.4 to 1.6 times as long as in the entry above. Granite and all other rocks do not change. `examples/leaning.rs` shows a tile the way a game does: on a leaning wall, laid from the world's axes, with coarse parallax in true metres, under two suns and a cloudy sky. It also prints how strong the shapes of each size are
- **Built things:** walls with arches, battlements and broken ends, fallen blocks, timber with splintered ends, roof edges
- **Broken walls come down stone by stone.** A stone falls when too little lies under it or it reaches out too far, a long one snaps where its seat ends, and fallen blocks lie on a broad face, so the break is steep and toothed, with a packed core, a ragged top and a low stump. `fallen` lays blocks, chips and a heap where they landed. Chips and heap are not drawn far away. A wall with `broken` above 0, and its fallen blocks, look different for the same seed. Whole walls do not change
- **Grown things:** pine, oak, beech and birch, in leaf, bare or dead, down to a six-triangle far tree; hedges, reeds, ivy and hanging moss that climb what you give them; loose roots and broken limbs for a trunk of yours
- **Forests cost much less in Bevy**: 300 oaks add 4.5 ms instead of 10.0 on an M3 Pro, 300 pines 7.2 instead of 11.1, and 3.8 and 6.3 with `ThingHandles::cut_once`. Leaves are lit once per pixel, and `Turning` is a far tree that faces the camera and the sun, 12.6 MB a kind. Trees keep their own shade where the sun's shadow maps end. `upload_thing` now also takes `Assets<FarMaterial>`. Every material draws on devices that allow only 16 textures in a shader, as WebGPU promises. For that `Stone` and `Laid` lost their texture fields, and the crate no longer turns on Bevy's `pbr_transmission_textures`. Meshes and textures of old seeds stay the same, but far trees look different in Bevy: smaller leaves, no crossed cards
- **Snow** that settles, drifts and hangs in icicles
- `thing::Thing` asks for any of these in one way. `artifactgen build` and `artifactgen dress`, the Blender panel and the playground use it
- Rocks: small stones are no longer cubes, boulders touch their box in points, `within` keeps a carved stone close to its outline, open outlines are closed, `ground_shade` makes the dark foot. **The same seed gives another rock than in 0.1.0**
- `compress_small`: 39 MB a surface at 4096 instead of 67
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
