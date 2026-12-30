# Research notes

What I read, what I took from it, and where it lives in the code.
The papers and photos themselves sit in `references/`. Git ignores that folder, because the papers have their own copyright.
Notes marked **(summary)** come from an abstract or search excerpt, not the full paper.

## Rock: how cracks form

| Idea | Source | Where I use it |
|---|---|---|
| Cracks nucleate at flaws, grow, and stop when they meet a larger crack. This gives T-junctions and a power law of sizes. | [Davy, Le Goc, Darcel 2013](https://hal-insu.archives-ouvertes.fr/insu-00843306/file/PL03146.pdf) (summary), [Lavoine et al. 2020](https://www.frontiersin.org/articles/10.3389/fphy.2020.00009) (summary) | `rock/fracture.rs`, flaw loop in `rock/field.rs` |
| Broken faces go mirror, mist, hackle, moving away from the flaw. | [Rock fracture](https://wikipedia.com/wiki/Rock_fracture), [Bahat 1979](https://www.cambridge.org/core/product/24C90DBCFE6DFADFB55A6CF2F672AEBB) (summary) | `Crack::micro` |
| Broken faces are self-affine. The exponent is near 0.8 for granite and near 0.5 for sandstone. Published values for basalt disagree. | [Review of single fractures](https://arxiv.org/pdf/0903.4534), [Ponson et al.](https://ar5iv.arxiv.org/html/0704.2925) (summary) | `RockField::hurst` |
| Rock wears by how much air surrounds a voxel, divided by its hardness. | [Beardall et al. 2007, Goblins](https://students.cs.byu.edu/~jones/cgnp/papers/goblins.pdf) (read) | weathering loop in `rock/field.rs` |
| Joint sets cut blocks from bedrock. | [Paris et al. 2020, Implicit Blocks](https://hal.archives-ouvertes.fr/hal-02926218) (summary) | bounding joints in `rock/field.rs` |
| Freeze and thaw break shards off along cracks. | [CEIG 2024](https://diglib.eg.org/bitstream/handle/10.2312/ceig20241139/01_ceig20241139.pdf) (summary) | chips |
| Two-mica granite averages 31% quartz, 26% K-feldspar, 31% plagioclase, 10% mica. | [USGS OFR 84-173](https://pubs.usgs.gov/of/1984/0173/report.pdf) | `rock/material.rs` |

Textbook physics, used without a paper: stress intensity `K = s sqrt(pi a)`, Charles' law for slow cracks,
and the elliptical opening of a loaded crack. The stress relief around a crack uses the on-axis shape for a penny crack.
It is a fast stand-in, not a full stress solve.

## Ground cover: how leaves look and grow

| Idea | Source | Where I use it |
|---|---|---|
| PROSPECT-D: leaf colour and see-through light follow from chlorophyll, carotenoids, anthocyanins, brown pigment, water and dry matter. | Féret et al. 2017; our own absorption curves since 26 December, see the end | `cover/optics.rs` |
| Usual ranges: structure 1-3, chlorophyll 0-100 ug/cm2, carotenoids 0-30, dry matter 0.002-0.02 g/cm2. | [WUR glossary](https://rtm-suite.wur.nl/toolsrtm/articles/parameter-glossary.html), [Fluspect](https://pmc.ncbi.nlm.nih.gov/articles/PMC6594113/table/nph15782-tbl-0001) | species table |
| Leaf veins grow towards sources of auxin, and a source dies when a vein reaches it. | [Runions et al. 2005](https://algorithmicbotany.org/papers/venation.sig2005.pdf), [2007](https://algorithmicbotany.org/papers/colonization.egwnp2007.pdf) | `cover/leaf.rs` |
| Grass as many single curved blades, in clumps. | [Ghost of Tsushima, GDC 2021](https://gdcvault.com/play/1027214/contactUs) (summary) | `cover/` |

## Renderer

Bevy 0.20 ships a ray tracer (Solari) and a reference path tracer. Both need a plain `StandardMaterial`
and exactly position, normal, UV and tangent. They skip custom shaders. So the look must live in geometry and plain PBR textures.

## Findings from building it

- **Leaves need surface scatter.** The leaf optics model alone gives almost no blue (7/255). Photos show 20-55. A wax and hair scatter term closes the gap.
- **Rock breaks along joints at every size.** Smooth noise reads as clay. Flat facets, and blocks lost along the same three joint directions from 46 cm down to 2 cm, read as rock.
- **Blocks fall from edges, not from flat faces.** Without that rule the surface looks like masonry.
- **Do not outline crystals.** Grooves around Worley cells read as dried mud. Quartzite breaks through its grains, so it is sugary with small conchoidal steps.
- **Dead leaves are paper thin.** Strong vein relief reads as cardboard. The shape belongs in the mesh.
- **Bevy raster lights the back of leaves with unshaded sky** (`diffuse_occlusion = 1.0` for transmitted light in `pbr_functions.wesl`, 0.20.1). Deep grass glows. `sway.wesl` removes the blocked share.
- **Bevy's ray tracers ignore diffuse transmission and never flip a normal.** A single-sheet leaf goes black from behind. `two_sided` gives it a real back.
- **Bubbles smaller than five mesh cells belong in the normal map.**

## Blind test

a script shuffles renders and photos, strips the names, and asks a fresh model to judge each one.

| Round | Renders taken for photos | Mean "photo" score, renders | Mean score, photos |
|---|---|---|---|
| 1 | 0 of 8 | 5% | 98% |
| 2 | 0 of 8 | 6% | 98% |
| 3 | 0 of 8 | 7% | 98% |
| 4 | 0 of 8 | 9% | 98% |

| 5 | 0 of 8 | 8% | 97% |
| 6 | 0 of 8 | 9% | 97% |
| 7 | 0 of 8 | 7% | 98% |
| 8 | 0 of 8 | 6% | 98% |

Rounds 4 to 8 are flat. The photo-or-render question sits near zero, so it cannot show smaller gains.
a script asks a finer one: which of two versions is closer to the photo? At first one session judged each pair twice, swapped (the counts just below).

- Round 6 against round 1: new version picked 12 of 14 (meadow lost both).
- Round 6 against round 4: 10 of 14 (basalt and meadow lost).
- After fixing those two, against round 4: 4 of 4.
- The forest floor has no matching photo, so it was not paired.

**Those counts are weak evidence.** Lawn and meadow renders from the same code went from 4-0 to 0-4 between two sessions.
a script now uses separate judges, each seeing every pair once. With six judges, picks for the final version:

| | against round 4 | against round 7 |
|---|---|---|
| Lava | 6 of 6 | 2 of 6 (same picture: this is the noise) |
| Lichen boulder | 6 of 6 | 6 of 6 |
| Limestone | 6 of 6 | 4 of 6 (same rock) |
| Slate | 6 of 6 | 2 of 6 (same rock) |
| Clover | 6 of 6 | 5 of 6 |
| Lawn | 6 of 6 | 4 of 6 |
| Meadow | 3 of 6 | 4 of 6 |

Tried and dropped in the last pass:

- Wrinkles all over limestone. They hide the fine crack network. Varying them by face did not help.
- Flat breaks on limestone and slate. They lost every session. The knob stays, and other rocks use it.
- Flat breaks that skin a whole face. They remove the cracks on it. Each break may now take only a corner.

What moved it: crowded round bubbles with dark insides, one lichen species in fine grains with ragged gaps, slate that snaps along joints and rusts by face,
straight side veins in dead leaves, separate folded clover florets, rougher thin blades.
What the judge still sees: soft limestone, slate layers that smear at corners, grey clover petals, repeated oak leaves, grass without tufts.

Closest in round 4: meadow (22%), lawn (12%), slate (10%). Weakest: clover flowers and leaf litter (3%), basalt bubbles (4%).
Side by side: `docs/render_vs_photo.jpg`. Same scene under other lights and renderers: `docs/relighting.jpg`.

Photo credits (Wikimedia Commons):
- [Mono Lake - Lake Russell-era rounded boulder of Aurora-Bodie basaltic rock.JPG](https://commons.wikimedia.org/wiki/File:Mono_Lake_-_Lake_Russell-era_rounded_boulder_of_Aurora-Bodie_basaltic_rock.JPG), Daniel Mayer (mav), CC BY-SA 3.0
- [Trifolium repens - whole plant, flowers, leaves (19068031951).jpg](https://commons.wikimedia.org/wiki/File:Trifolium_repens_-_whole_plant,_flowers,_leaves_(19068031951).jpg), NY State IPM Program  at Cornell University from New York, USA, CC BY 2.0
- [Lichen-covered boulders - geograph.org.uk - 7332720.jpg](https://commons.wikimedia.org/wiki/File:Lichen-covered_boulders_-_geograph.org.uk_-_7332720.jpg), Richard Sutcliffe, CC BY-SA 2.0
- [Limestone boulder A 20261022 01.jpg](https://commons.wikimedia.org/wiki/File:Limestone_boulder_A_20261022_01.jpg), Jstuby, CC0
- [Dülmen, Wiese am Strandbadweg -- 2015 -- 8738.jpg](https://commons.wikimedia.org/wiki/File:D%C3%BClmen,_Wiese_am_Strandbadweg_--_2015_--_8738.jpg), Dietmar Rabich, CC BY-SA 4.0
- [Closeup Grass Blades (29250762721).jpg](https://commons.wikimedia.org/wiki/File:Closeup_Grass_Blades_(29250762721).jpg), Jonathan Cutrer from San Angelo, United States, CC BY 2.0
- [Slate-phyllite outcrop - geograph.org.uk - 5399841.jpg](https://commons.wikimedia.org/wiki/File:Slate-phyllite_outcrop_-_geograph.org.uk_-_5399841.jpg), Lairich Rig, CC BY-SA 2.0
- [Leafy forest path, cropped](https://commons.wikimedia.org/wiki/File:Ukraine,_Krym,_Kuybysheve_-_%D0%9F%D0%B5%D1%80%D0%B5%D0%B2%D0%B0%D0%BB_%D0%91%D0%B5%D1%88-%D0%99%D0%BE%D0%BB%D1%8C_(%D0%A1%D0%B5%D0%B2%D0%B0%D1%81%D1%82%D0%BE%D0%BF%D0%BE%D0%BB%D1%8C)_WMID2204166.jpg), kaevi, CC BY-SA 3.0

## Last pass: what six judges said

Final version against round 4: **6 of 6 for all eight subjects**.

Blind photo-or-render, six separate judges: the meadow scores 80, 50, 35, 84, 50 and 62% (mean 60%). Two of those are exact coin flips.
Real photos score about 97%. The other seven renders were caught every time. So the meadow is borderline, not solved.

| Tried | Result | Kept? |
|---|---|---|
| Rock grid 208 instead of 112 | 6x slower simulation, faces look as soft (by eye). The grid is not the cause | No. Knob stays |
| Offset between the two sides of a crack | Lava 0 of 6, limestone 2 of 6, twice | No. Off by default, knob stays |
| Every leaf different (`varied`, four sheets) | Lawn 6 of 6, dead leaves 5 of 6, meadow 6 of 6 along with narrower dead blades | Yes. Four times the texture memory |
| New oak shapes and rolled leaves from the pass before | 0 of 6 against the older shapes | No. Restored |
| Tufts in tall meadow grass | 1 of 6 against round 4 | No. Lawn keeps them |
| Paler, drier, upright meadow | 6 of 6 | Yes |

Lesson: never keep a change on looks alone. Two of the losses above had been kept without a test.

## Copying what worked

Six judges, each variant against the version before it:

| Tried | Picks | Kept? |
|---|---|---|
| Lawn: paler, drier, finer, longer blades, some fescue and dry grass, camera a little further back | 6 of 6 | Yes |
| Limestone: no rain dissolving, almost no weathering, less relief, rougher breaks | 6 of 6 | Yes, preset changed |
| Same rock recipe on the lichen boulder | 6 of 6 | Yes, in the scene |
| Same on slate, two versions | 1 and 1 of 6 | No |
| Same on lava, also darker | 0 of 6 | No |
| Clover: paler, two versions | 0 and 1 of 6 | No |
| Clover: darker | 1 of 6 | No |

Photo-or-render, six new judges, mean score: meadow 41%, lawn 17%, lichen boulder 8%, slate 6%, forest floor 6%, limestone 6%, lava 4%, clover 4%. Real photos 97%.
The same meadow picture got 60% from the six judges before, so over twelve judges it is about 50%.
The judges prefer the new limestone every time, but still call it "clay-like" when asked if it is a photo.

## New shapes for lava, slate and clover: no gain

Each new model against the version before it. Small leads vanished when more judges looked.

| Tried | Picks | Kept? |
|---|---|---|
| Lava: overlapping hollow bubbles, holes only where the centre lies inside the rock | 1 of 6, then 2 of 6 with smaller pores | No |
| Lava: separate bubbles plus the same rule | 3 of 6; 4 of 6 on a finer mesh; 4 of 12 with fewer medium holes | No |
| Slate: sheets parted by frost, everywhere | 3 of 6 and 0 of 6. Tears combs into the flat top | No |
| Slate: parted only on broken edges | 5 of 6, then 6 of 12 | No. Knob `splits` stays, off |
| Clover: rounder toothed leaflets, tight heads | 4 of 6 | No |
| Same leaflets, old heads | 4 of 6 | No |
| Same leaflets, looser heads | 4 of 6, then 4 of 12 | No |

Photo-or-render, three judges, with the new shapes in the set: lava 4%, clover 4%, slate 5%. Same as the old ones.
The meadow scored 32, 82 and 50%. Over all fifteen judges it averages 51%, from 24 to 84%.

Lesson: six judges cannot tell 4 of 6 from a coin flip. Use twelve or more before keeping a small lead.

## 25 December 2026: judging the asset, not the picture

**Photo or render?** Eight subjects, two views each, two judge families (Claude, Codex). Renders called photos: 0 of 35. Photos called photos: 45 of 45.

**Is it a believable example?** `tools/asset_eval.py`. Judges see reference photos and one unnamed candidate, a render or a held-back photo. They score shape, surface, material, variation and growth, and rule out light, shadow, camera and background. Every subject is rendered under two real skies. Four scores per subject, so moves under about half a point mean little.

| | real | before | after |
|---|---|---|---|
| lava | 9.9 | 6.2 | 6.5 |
| clover | 9.8 | 6.4 | 6.8 |
| lichen rock | 9.8 | 7.1 | 7.2 |
| limestone | 9.4 | 7.0 | 7.3 |
| meadow | 9.6 | 8.1 | 7.8 |
| lawn | 9.5 | 5.8 | 6.8 |
| leaf litter | 9.6 | 5.6 | 6.8 |
| slate | 9.9 | 7.5 | 6.8 |
| all | 9.7 | 6.7 | 7.0 |

What changed between the two: blocks now fall out to a free side (closed ends left troughs), torn blade ends, sheaths and stronger ribs in lawn grass, an outline of its own for every dead leaf, stronger veins, lava pores without a size cap pile-up, a raised lichen crust.

**Blue clover flowers** were light, not colour. Under an overcast and a sunrise sky the same material is white and cream.
**Root cause of the rounded "clay" rocks**: the shape lived on a 2.3 cm grid. `rock/solid.rs` now keeps breaks exact.
**Gaussian splats** (reviewed with Codex, not built): poor for rocks and near blades, promising as a middle level of detail for clover and moss. Bevy's ray tracer takes triangles only. Pass mark for a trial: twice as fast as triangle levels on dense clover, without flicker.

## 25 December 2026: first feedback from a real game

Full list and answers: `FEEDBACK_ROUND_1.md`. What we learned:

- **Holes had two causes.** Mesh blocks computed their shared corners from different origins, so rounding could give one side "rock" and the other "air". And blocks beside deep cracks were skipped as empty. Shared corners now use one formula, and the mesher follows the surface into any block it enters. Every rock is sealed.
- **An exact box.** Try the breaks without cracks twice and enlarge the starting block by what was lost. After weathering, stretch the smooth shape to the box, but not the grain, cracks or texture. The last correction is about 1 to 2 %.
- **Thin rocks fell apart.** Cracks, the rot beside them and weathering all had fixed depths. They now shrink with the thinnest side.
- **Far levels** come from joining corners by least error (Garland and Heckbert 1997). It never closes a tunnel, so a rock full of cracks starts again from a surface too coarse to show them.
- **Streaks in the texture** came from merging small pieces by the angle of one triangle. The whole piece decides now, and a test measures the stretch.
- **Crystals larger than life:** far textures drew each crystal at least one texel wide. They now fade to the average colour.
- **Metal allows 16 samplers** per shader and Bevy uses nearly all of them. The rock material adds none.
- **Scores did not move:** the four rocks score 7.0 of 10 (6.95 before, real photos 9.7). This work made rocks usable, not more real. The complaints stay: slate layers too even, lichen like paint, small lava bubbles flat, limestone slots too regular.

## 25 December 2026: lichen, slate and plant speed

Picture: `slate_and_lichen.jpg`. Asset-only scores (8 per subject, so moves under about 0.5 mean little):

| | before | now | real |
|---|---|---|---|
| lichen rock | 6.8 | 7.3 | 10.0 |
| limestone | 7.4 | 7.7 | 9.2 |
| slate | 7.0 | 7.3 | 9.8 |

- **Why lichen looked painted.** The bake compared the height of three neighbouring points but looked up lichen for only one, so rims and lobes had no slope. `rock/lichen.rs` now looks at all three.
- **How it grows now.** Each spore drops onto the skin first, so a colony is a true disc with an even rim. Three forms: flat crusts, black specks, leafy rosettes with overlapping lobes. Spores crowd beside their parents and on edges and wet paths. Margins crumble into single plates; old hearts fall out.
- **Slate.** Open joints with shifted blocks and knife edges did the most. Leaves now break off differently in each joint column, and some bands stay solid. Still open: the fine grain reads as wood.
- **Bake speed.** Looking for spores at every texel took 56 s; planting them once took it back. Asking for the full surface normal inside `layers` doubled slate's time; the weathering grid's normal is enough there.
- **Plant speed.** With shadows off, clover fell from 80 to 34 ms a frame. Near plants now cast shadows through a light mesh with every leaf in place, and there is one more level of detail. Clover in the window: 103 to 50 ms. The guide's example: 22 to 26 fps. Distant grass tiles thin out at 4.5 and 11 m.
- **Lesson: a covered window is not drawn**, so its frame times are worthless. `playground --time in.json` measures without a window.
- Windowless, 1920x1080, M3 Pro: clover 56 ms, lawn 72, meadow 74, forest floor 62. The camera effects alone take about 29.

## Shapes on purpose: solid stone, cut and broken

- **The outline is a distance field, and the rock is a volume.** Material is a function of the point in space, so any cut shows the right slice. Bubbles moved from "planted on the skin" to jittered lattices in six sizes that fill the rock; nothing is stored.
- **Broken shapes grow by loss.** From the spot that stands out furthest, a box along the joints grows until it meets the outline, then drops out. Big ones go first. How far a box may bite varies from place to place; with one fixed limit every step has the same size and the edge looks like pixels.
- **Removed boxes, not kept ones.** A union of kept blocks has a zero distance on every inner seam, and surface roughness then tears it open there.
- **Rock and piece share one face.** Relief is read from the same noise on both sides, with the sign turned on one. Without the turned sign, bumps faced bumps and 2 % of the volume vanished.
- **Shards tile space** only if every pair uses the same yardstick (one stretched metric) and every shard carries its own offset. Bending each plane by itself leaves gaps where three meet.
- **Which parts are loose must not depend on resolution.** A neck thinner than one cell joined on a finer grid and an ear chip baked as a whole second rabbit. Parts are now told apart on one fixed grid, and any thread between them is cut halfway.
- **An outside critic found that bug, not the tests.** All tests were green at that moment. The exact blows are now in `tests/carve.rs`.


## 26 December 2026: who else makes this, and what they have

Read from project pages, code lists and search excerpts. Nobody's tool was installed or tried.
Superhive (Blender shop) and Epic's site refuse automated reading, so notes marked **(excerpt)** come from search results only.
Feature claims are the sellers' own.

### Closest relatives

| Who | What it is | Has, and we do not | We have, and I saw no sign of it there |
|---|---|---|---|
| [LITHI](https://lithi.li/) (Blender, 12 Dec 2026, $79) | Rock generator with baked game files | Six-sided basalt columns, spires, mesas, buttes, big cliffs with ledges and talus. Gneiss and shale. Snow. Hand sculpting and painted masks. Height map, FBX, 8K. 72 presets | Solid inside, breaking, real plants, use inside a game. Collision is not mentioned in the pages read |
| [procgena](https://github.com/phayes/procgena) (Rust + Bevy, began 22 Nov 2026, no licence, so do not copy code) | Studio for a whole world | Mushrooms, logs, stumps, sticks, fruit, shrubs, flowers, snow clumps on any mesh, terrain, biomes, far-away pictures (impostors) | Geology: its stones are a carved sphere with noise. Solid inside, breaking |
| [Verdant](https://github.com/vanlueckn/verdant) (Rust + Bevy, Apache 2.0, Dec 2026) | Plants | Bushes, hedges, reeds, wheat, bracken, nettle, many flowers, saved recipes, far levels with cards and voxels, 500,000 plants | Rocks, soil, plants that react to place |
| [Infinigen](https://github.com/princeton-vl/infinigen) (Blender, Princeton, BSD-3) | Generators for research pictures | Coral (10 kinds), seashells (8), cactus, succulents, mushrooms, pine cones, needles, seaweed, urchins, ivy, slime mould, snow layer, creatures. 2.0 adds crystal and ridged boulders, canyons, volcanoes, mud, lava, ice | Made for games: levels, colliders, load-time use, breaking |
| Leafmould (Blender) **(excerpt)** | Forest floor | Needles, cones, nuts, bark, moss, logs, stumps, mushrooms, 6 seasons, 48 presets | Not known |
| Rampart, Bondwork (Blender) **(excerpt)** | Stone and brick walls | Brick by brick walls along a line, broken corners, rubble, 25 brick patterns | Not known |
| Houdini 22 **(excerpt)** | Pro effects tool | Break styles for glass, wood, concrete, and metal that bends and tears | Runs inside a game without Houdini |
| Unreal 5.8 **(excerpt)** | Engine | Plant editor and 3D terrain with overhangs, both experimental | Interior of a break is a material someone assigns by hand |

InfiniDream ([arXiv 2610.26853](https://arxiv.org/abs/2610.26853)) lets a coding agent rewrite Infinigen's generators from a picture. Worth reading in full before adding many kinds.

[Megascans is free again](https://quixel.com/news/update-megascans-are-going-free-again) (Nov 2026, about 23,000 scans). So "cheaper than scans" is no reason to exist. Shapes on demand, breaking and endless variety are.

### What artists say

Thin evidence: one [Polycount thread](https://forums.polycount.com/discussion/231742/workflow-nowadays-taking-megascans-into-account) with two replies, and one [tool author](https://80.lv/articles/creating-a-procedural-wall-generator-for-unreal-in-houdini/). They ask for: colours that match across a set, few flexible assets, masks for wear, no visible repeats, a fast preview, collision that fits, their own pieces as input.

### How crowded each new kind is (one search each, mostly Blender)

- **Many tools:** crystals, mushrooms, ice, coral, brick walls.
- **A few:** skulls, seashells, caves, rubble.
- **None found:** lichen as its own tool (LITHI and Infinigen have it as a layer), fossils in rock, rocks you break open to find something. Ready-cut geodes do exist (Gemforge, Lithic Loom). One search each does not prove there are none.

### Infinigen: what we may port (read in the source, commit 3a33ea7, 26 December 2026)

The `LICENSE` file is BSD 3-Clause, "Copyright (c) 2023, Princeton University". A port must keep that notice and text, in the code and in what ships with a game.
Not covered by it: the separate `infinigen_gpl` repo (GPL-3.0), and Blender add-ons it calls. Do not read those while writing our version.

| Part | Where the method lives | Verdict |
|---|---|---|
| Spiral shells (conch, auger, volute, nautilus) | `mollusk/snail.py`: a cross-section turned, shrunk and shifted step by step; pitch solved from the shrink per turn | Port |
| Scallop, clam, mussel | `mollusk/shell.py`: radius by angle, ribs as a cosine of angle | Port, ribs need more care |
| Mushrooms | `mushroom/cap.py`, `stem.py`: nine cap outlines spun round, gills, rings | Port the shapes. Colours are random, so make our own |
| Pine cones | `monocot/pinecone.py`, `growth.py`: 64 to 96 scales on a spiral | Port that file. The faster `perf` version can call GPL code |
| Brain and honeycomb coral | `corals/reaction_diffusion.py` | Port |
| Cauliflower coral | `corals/laplacian.py` | Port |
| Snow on ground | `terrain/land_process/snowfall.py`: loose snow slides off steep slopes, then a mask by slope | Good idea, but works on height maps only. Ours must work on any rock |
| Boulders, v1 | `rocks/boulder.py`: hull of 32 random points, pushed-out faces, bevel, noise | Ours is ahead |
| Boulders, v2 (ridged, crystal, cauliflower...) | Settings for Blender's A.N.T. Landscape add-on | Method is not in the repo |
| Small rocks | Blender's Extra Mesh Objects add-on | Method is not in the repo |
| Snow on objects | Blender's Real Snow add-on | Method is not in the repo |
| Lichen, leather and table coral | `infinigen_gpl/extras/diff_growth.py` | GPL. Write our own from papers on differential growth |
| Terrain noise | Headers include `infinigen_gpl/bnodes` | GPL. Use our own noise |
| Terrain erosion | `soil_machine`, by Nick McDonald. GitHub shows no licence on his [repo](https://github.com/weigert/SoilMachine) | Leave it. Not Princeton's to license, as far as I can tell |

## Mushrooms and cones, 26 December 2026

Ported from Infinigen at 3a33ea7: nine cap outlines, gill layout, stem outline, ring, pushing a clump apart, and the spiral of cone scales. The notice is in `THIRD_PARTY.md`.
Ours: six real mushroom kinds that age from button to flat, pores, warts, slug bites, torn rims, three cone kinds that open when dry, squirrel damage, needles, and litter that keeps clear of them.

Judged by Claude and Codex against real photos, light ruled out, 0 to 10 (`tools/forest_eval_plan.py`, `tools/asset_eval.py`):

| | round 1 | round 2 | round 3 | real photos |
|---|---|---|---|---|
| penny bun | 5.9 | 5.9 | 6.1 | 9.9 |
| fly agaric | 5.9 | 6.4 | 6.2 | 9.1 |
| chanterelle | 5.4 | 5.3 | 5.1 | 9.5 |
| sulphur tuft | 6.1 | 6.2 | 6.3 | 8.8 |
| parasol | 4.9 | 5.2 | 5.7 | 9.6 |
| cones | 5.6 | 6.1 | 5.8 | 9.8 |
| all | 5.6 | 5.9 | 5.8 | 9.5 |

Two votes per mushroom picture and six for cones, so steps of 0.3 are noise. Bonnets were not judged. Weak points: chanterelle ridges stop in a ring at the stem, fly agaric warts are too rounded and rings too stiff, parasol scales lie too flat, spruce tips look folded, and a clump's members look too alike.
Speed, 1.2 m planted, 1920 x 1080: 155 ms a frame, 148 without mushrooms, 37 without moss. Moss is the cost.

## A real photo as the target: winter turf, 26 December 2026

A phone photo of a winter field showed what our grass lacked. Picture: `walk_vs_photo.jpg`. Added: `RoughGrass` with long flopped blades that swing sideways, dead blades that go pink-tan and spotted in the wet (`rust`), blue-grey wax (`bloom`), beads of water (`dew`), `Cranesbill`, `Oxtongue`, weeds that live between the grass, long tufts next to short turf, and fallen leaves that the grass holds up.
Still missing: rotting broad leaves lying about, the pale mildew on old leaves, and enough black gaps between blades.

## Leaf pigments without GPL data, 26 December 2026

The first version used the PROSPECT-D table. Both packages that carry it are GPL-3, so it cannot ship under MIT. `cover/spectra.rs` now holds our own curves: bell-shaped bands where textbooks place each pigment's peaks. We set their shape by the known look of a healthy leaf's spectrum, and checked that the leaves in our scenes keep their colour. Mean change on twelve test leaves: 4.6 of 255.

## In the browser, 26 December 2026

The generator is a 1.1 MB program that runs in up to six workers, one asset each, without shared memory, so any static host will do. The playground is 31 MB, 10.6 MB zipped. First picture on an M3 Pro, from a local server: clover 5 s, winter turf 7 s, lichen boulder 7 s rough and 35 s full. Bevy's experimental soft shadows do not compile in browsers, and wasm-opt's `--all-features` emits code that Chrome refuses.

## Far moss, 26 December 2026

A far tile merged every moss plant at 5,220 triangles each. Each kind now has a budget per square metre for the nearest far tile. Fly agaric scene: 143 to 89 ms a frame at 1920 x 1080. Mushrooms no longer widen with distance, which had turned them into plates.

## Movement, 26 December 2026

In motion the grass looked as if it had no spine. Cause: the shader worked out the wind, and a fast flutter, at every point by itself, so ripples ran along each blade. Every plant also had the same give, moss included.
Now the mesh carries the bent shape of a rod fixed at the root, and a number for each stem. The shader sets one lean for the whole stem: a gust that travels with the wind, and a spring at the plant's own speed that comes in bursts. Blades that lie down stay down.
To judge it, `playground --film shots.json folder` saves 120 frames, a thirtieth of a second apart. We stack one row of pixels over time: springy stems draw smooth curves, jelly draws zigzags, and moss draws straight lines.

## Walls, timber, trees and surfaces, 26 December 2026

A game asked for them, because boulders fill little of its picture and most of its shapes cannot be swapped. What we learned:

- **One set of materials for every form.** A material answers one question: what does this spot look like, given its place, its edges and its shelter? A flat tile, a wall mesh and a mesh from a game ask the same question, so they match.
- **A mesh grid must not see what is thinner than its cells.** Thatch had pits, because a 12 mm grid caught 7 mm straws at random. The mesh now carries bundles, and the texture carries straws.
- **A ruin is what still stands, not a line that was cut.** A sloped cut through whole stones gave a staircase. Now the worst held stone falls, then all it carried, until enough is gone. Three things make the outline: patches of bad mortar bite caves, a stone held down from above may jut out, and the heap shelters the lowest courses, so a stump stays. Weight must count for little: with much of it the slope comes back. Frost needs its own way in from above, or the top stays level. And a stone must balance everything that rests on it: with only its own weight, a battlement hung on a thin slab.
- **Balance alone lets stones hang.** Mortar held blocks over nothing, and a strip along one side passed for a seat. Now a stone needs about half its bed under it and reaches out a fifth of its length at most, small ones up to 12 cm. Dropping every stone that fails that opens a V up the whole wall, because each lost brick takes the two above it. Long stones snap where their seat ends instead, and the break stays steep.
- **Tiles that fit each other repeat their borders.** Four variants hid the inside of a tile, not its edge, and on a 16 m cliff tile the shared part was most of it. All variants had the same beds as well. So we gave up the grid: each band of rock or stones takes its own shift out of one large tile (`skin/lay.rs`). Bands meet along beds and joints, where nature has a break anyway. How much the picture matches itself one tile further along fell from 0.63 to 0.02 at 50 m.
- **A fade can hide the cure.** The near tile used to fade out with distance to hide its grid, which left a far cliff plain. Without a grid it only softens, and the cliff keeps its grain at 300 m.
- **Even strength looks woven.** Our first far cliff had level beds and upright cracks of one spacing and strength everywhere, and read as cloth. Photos of Malham Cove, the Verdon and El Capitan show the opposite: a few strong ledges that come and go, stains that hang from them in groups, and calm rock between. Granite has long streaks and hardly a level line. So each kind now has forms of its own (`skin/forms.rs`), and near tiles have calm areas.
- **A cliff is a heap of blocks, not a plane with cracks.** Drawn joints gave a net when there were many and plaster with scratches when there were few. Now every block is a small hull with tilted faces and steep sides, the highest one wins, and a joint is where two blocks meet. A scan has a net as well, and nobody minds, because it has depth.
- **Blocks need long joints to line up along.** Without them each one sits alone, like a dry stone wall. A block behind a joint must stop at every joint in between, not only at its own two.
- **A bulge must stay small.** Faces that fall away towards their rim sink below the rubble, and a cliff turns into a river bed.
- **Real limestone gets its contrast from water, not from the stone.** Our tile had a fifth of the spread of a scan in linear light. Long dark stains over many faces, a grey crust, rust at seams and lichen brought it to half, at 4 mm, 12 cm and 1 m alike. The 1 m part is what the eye counts from afar, so keep that one low.
- **A slope and a tear look alike until you halve the step.** A steep side climbs half as much, a tear stays. Test the test with a tear made on purpose.
- **Rounded edges depend on their order.** A smooth minimum of three is not the same in another order, so the order must not change from spot to spot.
- **A search over neighbouring cells must fade its seeds out before it loses them.** Soft weights over 3 x 3 cells tore faces by up to 5 cm where a cell ended. An average over a coarse picture did not see it, a walk in half millimetres did.
- **One tile alone always repeats; it must not be counted.** `tools/repeats.py` scores any single tile near 1, so it now also says how loud spots of 1 to 4 m are. What made ours loud was how far whole faces leaned, not the cracks.
- **Bands must follow the rock.** Level bands across steep slate cut every slab at the same heights, like shingles. Slate bands now run down the splits, and their pieces end in long points. A piece that moves along a steep split must move down with it, or the splits do not line up.
- **Pieces that sink at every border make grooves, not steps.** Neighbours must meet halfway.
- **BC1 colour is good enough for big stone surfaces**: above 30 dB on test blocks, against 38 for BC7, at half the size.
- **A cut-out needs its cut in every pass.** Our wind shader cut the leaves in the depth and shadow passes only, so trees showed as square cards.
- A forest cost too much: 300 oaks added 10 ms a frame, 300 pines 11 ms. See below.

## What a forest costs, 26 December 2026

M3 Pro, 1920 x 1080, windowless, median of 60 frames, two runs each. `playground --time` can leave parts out (`"off": [...]`). Times per pass come from Xcode's Metal System Trace, because Bevy reports no GPU times on a Mac. The clock runs lower while tracing, so those read higher.

| ms added | before | after |
|---|---|---|
| one oak | 1.8 | 1.2 |
| 300 oaks | 10.0 | 4.5, or 3.8 with `cut_once` |
| 300 pines | 11.1 | 7.2, or 6.3 with `cut_once` |

The passes below were traced before the last changes, at 3.5 and 5.8 ms.

| ms added by pass, traced | oaks before | oaks after | pines before | pines after |
|---|---|---|---|---|
| lighting, pixels | 5.1 | 1.9 | 5.8 | 3.2 |
| depth prepass, pixels | 4.2 | 1.1 | 4.4 | 2.2 |
| shadow maps, pixels | 3.1 | 1.2 | 3.8 | 2.3 |
| all vertex work | -0.4 | -1.0 | 0.9 | -0.4 |

- **It was pixels, not triangles.** Leaf cards overlap about ten deep, and each hole is tested, and was even lit, before it is thrown away.
- **Lighting where the depth is equal** took 3 to 4 ms off and changes nothing in the picture.
- **A card that turns** replaced the levels from 4 tree heights on, and the shadows from 1.6 on. The old far tree showed its crossed cards from above and had a seam from the side.
- **No gain:** drawing outer leaves first, and cutting cards closer to their leaves.
- **Do not skip the leaf normal map in the prepass.** Bevy lights with those normals, and the crowns turned pale.
- **A broken shader makes fast frames.** Look at the picture before you believe the time.
- **The empty scene took 31 ms, and 15 of them were Bevy filtering the sky's light again every frame**, though it never changes. The playground now filters it once and keeps it: 16.5 ms.
- **Crowns lit up at once where the shadow maps end.** Trees now read their own depth pictures from the sun's direction there.
- **Cutting leaves a second time in the lighting pass** costs 0.7 to 0.9 ms for 300 trees. Trees at the very same place and flat cameras need it, so it is the default.
- **Without a window, frames pile up.** The processor runs ahead of the card, and the next thing you measure pays. Wait for the card in each frame.
- **Compare the files before you believe that two builds take the same time.** Once they were the same build.

## Light through tree leaves (28 December 2026)

Of the light a leaf passes on, how much goes through it? In green, medians, with 0.04 taken off for the gloss of its skin (a usual value, not measured here): ANGERS 0.66 (93 leaves with 35 to 70 micrograms of chlorophyll per cm2), LOPEX 0.61 and 0.65 (14 and 17 fresh leaves). With 0.03 or 0.05 for the gloss it is 0.58 to 0.72. Neither file names the species. We use 0.65 for oak, beech and birch. Sources: Jacquemoud et al. 2003 (ANGERS), Hosgood et al. 1993 (LOPEX93), both listed at https://data.ecosis.org. Only our averages are kept, not the tables.

## Gloss of tree leaves (30 December 2026)

- **How rough a leaf is: 0.35, for beech, and we have not read the paper.** The number comes from search excerpts of papers by Bousquet, Jacquemoud and others (2005 and later). One excerpt says about 0.35 for beech at all wavelengths, another gives 0.32 with a refractive index of 1.42 and does not name the leaf clearly. The papers themselves did not open for us. Whoever can open them should check: https://www.ipgp.fr/~jacquemoud/publications/bousquet2005a.pdf and bousquet2005b.pdf.
- **What we did read:** Habel et al. 2007 quote the range of those fits as 0.078 to 0.5 for roughness and 1.2 to 1.7 for the refractive index (https://www.cg.tuwien.ac.at/research/publications/2007/Habel_2007_RTT/Habel_2007_RTT-Preprint.pdf). Our trees have an index of 1.50, Bevy's usual one, which mirrors 0.04 of the light from straight ahead.
- **We found no value for oak and birch.** The one for beech stands in for them. A paper on red oak, maple and sweetgum fits light through the leaf, and its roughness says nothing about the gloss (Roth et al. 2021, "Leaf Bidirectional Transmittance Distribution Function Estimates and Models for Select Deciduous Tree Species", https://doi.org/10.1109/TGRS.2021.3052877).
- **The paper's roughness counts as `alpha` here.** Engines store its root: 0.592. We did not check whether their formula and the GGX formula of engines mean quite the same by it.
- **How much a leaf is bent.** We measured six scanned sets by ambientCG (CC0, https://ambientcg.com, LeafSet012, 014, 016, 018, 023, 024) and use none of their pictures. The spread `s = 2 (1 - m²) / (3m - m³)`, with `m` the length of the mean direction over one leaf: green oak 0.045 to 0.050 without its rim, which a scan rounds off, autumn oak 0.064 to 0.070, four other sets of green leaves 0.023 to 0.051. Our painted oak leaf has 0.046.

## Meadows, 27 December 2026

Goal: grass to the horizon without a line, a pop or a change of colour, for 200,000 triangles per 100 m². Judged beside the truth: the full plants everywhere, at a hundred times the triangles and more.

- **Far blades may be few, because one looks along the ground.** A look from 1.5 m up crosses more meadow the further off it lands. So blades keep their true width to 4 m and still thin out as `1 / d^1.4`. Our first try kept the covered area the same with fewer and wider blades. It read as young reeds.
- **Ranks instead of levels.** Each blade narrows to nothing before its rank goes, so meshes change unseen. Over 120 frames of walking, the change from frame to frame shows no spike.
- **What fills the gaps matters more than more blades.** Soil between blades looked bald, plain green looked painted. A picture of the same plants from above, lit as a whole, made it a meadow.
- **One flat colour cannot follow the sun.** Tuned to fit by day, it gives a third of the light at low sun and a thirteenth against the sun, because light comes through the blades there. A table of 100 colours, measured on the plants for any sun and any view, brings the glow back. It holds no light of its own.
- **Choose blades by what one sees of them.** Picked by their size, fallen leaves lay on top of everything. Now we look at the tile from three heights and count.
- **Faces must look the way their normals do.** Half of ours did not, and the field was about 15 percent too dark.
- **Large leaves must not grow or tilt like blades.** Few blades hide little, so a fallen leaf far off stood out as a black plate. Now large leaves hardly grow with distance and lie flatter.
- **Entities cost more than triangles.** Six levels for each of 10,000 tiles took 9 of 10.5 ms. One entity for each tile, with its mesh swapped, takes under 2.
- **Still visible:** on dead flat ground, a thin band past the last blades is smoother than the rest. On hills it is hard to find.
