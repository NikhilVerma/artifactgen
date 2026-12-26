"""Gets the other skies named in skies/credits.json from Poly Haven (CC0, about 6 MB each)."""
import json, os, urllib.request
d = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'skies')
for n in json.load(open(os.path.join(d, 'credits.json'))):
    f = os.path.join(d, n + '.hdr')
    if os.path.exists(f): continue
    r = urllib.request.Request(f'https://dl.polyhaven.org/file/ph-assets/HDRIs/hdr/2k/{n}_2k.hdr', headers={'User-Agent': 'artifactgen-sky-fetch/1.0'})
    b = urllib.request.urlopen(r, timeout=120).read()
    assert b.startswith(b'#?'), f'{n}: not a sky'
    open(f, 'wb').write(b); print(n)
