# Helping out

Thank you for looking. Photos, bug reports and code are all welcome.

**The most useful thing you can send is a photo.** Take a picture of a rock or a patch of ground, close and in soft light, and open an issue with it. Say whether we may keep it in the repo. Then we can see what our version lacks.

## The rules

- **No scans and no photo textures.** Everything comes from code, a seed and settings.
- **No light in the colour.** Never paint a shadow or a highlight into a texture. Assets must hold up under any light, ray tracing included.
- **Copy nothing you may not.** Do not port GPL code or data: this project is MIT. If you port code under a licence that allows it, add its notice to `THIRD_PARTY.md`.
- **Compare with real photos**, not with other renders. Show a before and an after in your pull request.

## Working on it

```
cargo run --release -p playground      # see it
cargo test --release --workspace       # about two minutes
sh tools/build_web.sh                  # the browser version, into dist/web
```

`--release` matters. Baking is heavy maths.

| Where | What |
|---|---|
| `crates/artifactgen` | The generator. Knows nothing about Bevy |
| `crates/bevy_artifactgen` | Hands the results to Bevy |
| `crates/cli` | The `artifactgen` command |
| `crates/playground` | The window with all the sliders |
| `crates/baker`, `web/` | The browser version |
| `integrations/blender` | The Blender add-on |
| `docs/research.md` | What we read, tried and measured, dead ends included |

A new plant is one `Species` in `cover/species.rs`: its leaf chemistry, its outline, its tissue and how it grows. Add it to a scene in `crates/playground/scenes.json`. The tests pick it up by themselves.

## Publishing the playground

The browser playground lives at [nikhil-verma.com/artifactgen](https://nikhil-verma.com/artifactgen/), inside the website's own repository. Run `sh tools/build_web.sh`, then `sh tools/sync_site.sh /path/to/the/website`, and commit there.
