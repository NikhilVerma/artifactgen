# artifactgen

**Rocks, walls, trees, moss, grass and mushrooms made by code.** No scans, no photo textures, no AI images. A seed and some settings go in. A mesh with PBR textures comes out.

![A mossy granite boulder with lichen, clover, grass and fly agarics, rendered in Blender](docs/blender.jpg)
<sub>Everything on the ground here is generated. Rendered in Blender with Cycles. The sky is a CC0 photo from Poly Haven.</sub>

**[Try it in your browser](https://nikhil-verma.com/artifactgen/)**. Nothing to install. It needs WebGPU: a recent Chrome, Edge or Safari on a computer. Your machine makes every leaf and stone on the spot, so bigger scenes take a while to appear. The desktop version is faster and sharper.

![Nine generated assets](docs/gallery.jpg)

![Oak, beech, birch and an old Scots pine in leaf, and oak, beech and birch without leaves](docs/trees.jpg)
<sub>Oak, beech, birch and an old Scots pine. Below: oak, beech and birch without leaves. Drawn in Bevy. The sky and the trees in the distance are a CC0 photo from Poly Haven.</sub>

## Use it

| You work in | Do this |
|---|---|
| **Blender** 4.2 or later | Install the add-on, see [below](#blender). It adds an Artifactgen tab beside the viewport |
| **Unity, Unreal, Godot, three.js** | Make `.glb` files with the [command](#any-other-tool), or press Export GLB in the playground |
| **Bevy** 0.20 | Add `bevy_artifactgen`. Read [the game guide](docs/USE_IN_A_GAME.md). You can hand that file to a coding agent as it is |
| **Your own Rust engine** | Add `artifactgen`. It knows nothing about Bevy |

Ready-made programs for Mac (Apple chips), Windows and Linux are on the [releases page](https://github.com/NikhilVerma/artifactgen/releases). We have not paid Apple or Microsoft to sign them, so your system warns you the first time. On a Mac, run `xattr -dr com.apple.quarantine` on the unpacked folder. To build from source you need [Rust](https://rustup.rs) 1.95 or later.

### The playground

```
git clone --branch v0.2.1 https://github.com/NikhilVerma/artifactgen && cd artifactgen
cargo run --release -p playground
```

Drag to orbit, right-drag to move, scroll to zoom. Pick a scene, move the sliders, change the seed. Under **Break it** you can hit rocks with a hammer.

![Rocks cut and broken into shapes](docs/shapes_and_breaking.jpg)

### Blender

1. Get `artifactgen-blender-addon.zip` and the program for your system from the releases page.
2. In Blender: Edit, Preferences, Get Extensions, the arrow at the top right, Install from Disk. Pick the zip.
3. Open the add-on's settings and point it at the `artifactgen` program.
4. Press N in the viewport and open the Artifactgen tab. Pick, press Make, and it lands on the 3D cursor. **Dress** puts stone, bark or plaster on the mesh you selected, and hides the original.

### Any other tool

```
cargo install --git https://github.com/NikhilVerma/artifactgen --tag v0.2.1 artifactgen-cli

artifactgen rock granite --size 1.2,0.8,1 --seed 7 --set moss=0.6 --out boulder.glb
artifactgen plant clover --variants 4 --lods
artifactgen ground --texture 2048
artifactgen build "Castle gate" --lods
artifactgen build oak --size 9,12,9 --seed 4
artifactgen dress tower.obj --material "Limestone blocks" --set growth.moss=0.7
artifactgen list             # everything it can make
artifactgen knobs rock       # every setting
```

`--lods` adds lighter versions named `_LOD0`, `_LOD1` and so on, the names Unity looks for.

### Bevy

```toml
bevy_artifactgen = { git = "https://github.com/NikhilVerma/artifactgen", tag = "v0.2.1" }
```

## What it makes

- **Rocks:** granite, sandstone, limestone, basalt, slate and quartzite, from pebbles to cliffs, in the exact size you ask for. Cracks, lichen, moss, water stains, lava bubbles, glacier scratches. You can saw or break them into any shape, and the inside is real.
- **Ground cover:** lawn, meadow, dry grass, rough winter grass, fescue, clover, daisy, dandelion, plantain, cranesbill, oxtongue, two mosses, fern, heather, leaf litter, twigs, gravel, pine needles, six mushrooms and three cones.
- **Soil** that tiles, and planting where species compete for light and water.
- **A meadow to the horizon**, with flowers in drifts, that moves in the wind.
- **Your own meshes, dressed:** stone blocks, brick, plaster, metal or bark on a shape you already have, worn at the edges and dirty in the corners. The shape stays as it is.
- **Walls and timber:** arches, battlements, broken ends with the fallen blocks beside them, beams with splinters, roof edges.
- **Trees and climbers:** pine, oak, beech and birch, in leaf, bare or dead, with far versions. Crown and bark change with age: an old Scots pine has thick plates, a young one thin peeling skin. Hedges, reeds, and ivy that climbs the wall you give it.
- **Surfaces that repeat:** cliffs, masonry, roofs, trodden roads, ice. And snow that settles on things.

![The bark of an oak, an old Scots pine, a beech and a birch from close by](docs/bark.jpg)
<sub>The bark of oak, old Scots pine, beech and birch. Oak and pine with the largest bark picture, 4096.</sub>

![A gate with ivy, a ruined wall, a snowed-in arch, a wide meadow, a hedge, reeds and a broken beam](docs/built_and_grown.jpg)
<sub>Bark, walls and plants here are drawn in Bevy. The skies and the trees in the distance are CC0 photos from Poly Haven.</sub>

## How it works

**Rock.** Joints cut a block out of bedrock. Flaws grow into cracks under stress, bend towards each other and stop where they meet. Blocks fall from edges, chips break off, and weather rounds what sticks out. Rain finds paths down the surface. Lichen spreads from spores, and moss settles where water stays.

**Plants.** Leaf colour comes from a model of light in a leaf: chlorophyll, water and dry matter, not picked greens. Blades die from the tip down. Ground plants are real geometry, with no flat picture cards. Tree, hedge and ivy leaves are cards, cut from leaves that the code paints. Far away a whole tree is one picture that turns towards you, and moss on a cliff uses small cards.

**Light.** Far cliff ledges, moss cushions and lava pits get their lighting from the scene. Use the normal map to see the fine relief. The red channel of the ORM map gives optional sky visibility. A pit smaller than a triangle can show up in the maps but cannot cast a mesh shadow.

## Is it as good as a photo?

Not yet. Here is a phone photo of a winter field (left) and our copy of it (right).

![Phone photo of winter grass next to our version](docs/walk_vs_photo.jpg)

In late December 2026 we asked two AI models to score each asset against real photos and to ignore the light. Real photos got about 9.5 out of 10. Our slate, limestone and lichen rocks got about 7.4, lava 6.7, mushrooms and cones 5.8. Some have changed since, and we have not scored the trees this way. More pairs: [rocks and plants](docs/render_vs_photo.jpg), [mushrooms and cones](docs/mushrooms_and_cones.jpg).

What it does badly today:

- **It is slow to make.** A plant takes under a second. On an M3 Pro laptop a detailed boulder takes 9 to 16 seconds, and a wall of 4 x 3 m takes 5 to 10. Bake when your game loads or builds, never while it runs.
- **A bare oak has too few fine twigs.** Beech and birch have many more.
- **Dense planting is slow to draw.** Seven of our own close-up scenes run at 11 to 38 frames a second at 1920 x 1080 on an M3 Pro. Fly agarics and winter turf are the slowest.
- **Little has been tried outside a Mac.** Windows and Linux are built and tested by CI, not yet by many hands.

## Join in

The best gift is a photo of a rock or a patch of ground that we cannot make yet. [Open an issue](https://github.com/NikhilVerma/artifactgen/issues) with it. For code, start with [CONTRIBUTING.md](CONTRIBUTING.md). What we read, tried and measured is in [docs/research.md](docs/research.md).

## Licence

[MIT](LICENSE). What you make with it is yours.

The mushrooms and cones contain code ported from Infinigen (BSD 3-Clause). If you ship this code in a game or a tool, ship [THIRD_PARTY.md](THIRD_PARTY.md) too. Meshes and textures you export need no notice. Photos in the comparison pictures belong to their authors: [picture credits](docs/IMAGE_CREDITS.md). We also learn from many photos that are not in this project: [thank you to the photographers](docs/REFERENCE_CREDITS.md).
