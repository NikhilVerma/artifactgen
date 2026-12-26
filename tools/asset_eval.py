"""Is the asset a believable example of the real thing? asset_eval.py plan.json outdir [calls_per_family]
plan.json: {"clover": {"about": "white clover growing in turf", "refs": [photos], "real": [other photos], "ours": [renders]}}
A judge sees reference photos of the subject and ONE unnamed candidate, which is either a render or a photo kept out of the
references. Both get the same questions. Light, shadow, exposure, camera and background are ruled out, and every complaint is
labelled 'asset' or 'picture'; picture complaints are listed apart and never count. Read our score against the real one.
A file may end in :x,y,w (shares of the picture) to crop it to the subject."""
import sys, os, re, json, random, shutil, subprocess, collections
from concurrent.futures import ThreadPoolExecutor
from PIL import Image
PARTS = {'shape': 'overall form, silhouette, proportions, edges', 'surface': 'relief, texture and fine detail at the scale of the picture', 'material': 'what it seems made of: colour range between parts, how matt, waxy or translucent', 'variation': 'how far individuals, parts and marks differ from each other, as real ones do', 'growth': 'how it grew, broke, weathered or settled: arrangement, joins, contact with what it sits on'}
plan, out, N = json.load(open(sys.argv[1])), os.path.abspath(sys.argv[2]), int(sys.argv[3]) if len(sys.argv) > 3 else 2
shutil.rmtree(out, ignore_errors=True); os.makedirs(out)
R = random.Random(4)
def put(src, dst):
    f, _, c = src.partition(':'); im = Image.open(f).convert('RGB')
    if c:
        x, y, w = map(float, c.split(',')); side = w * im.width; im = im.crop((int(x * im.width), int(y * im.height), int(x * im.width + side), int(min(im.height, y * im.height + side * .75))))
    im.thumbnail((1100, 1100), Image.LANCZOS); im.save(dst, quality=88)
def ask(job):
    n, fam, subject, kind, cand = job; s = plan[subject]; d = f'{out}/{n}'; os.makedirs(d)
    refs = [r for r in s['refs'] if r.split(':')[0] != cand.split(':')[0]]; names = []
    for i, r in enumerate(refs[:4]): put(r, f'{d}/ref{i+1}.jpg'); names.append(f'ref{i+1}.jpg')
    put(cand, f'{d}/candidate.jpg'); names.append('candidate.jpg')
    q = f"""Look at the image files {', '.join(names)} in the current folder. The ref images are photographs of {s['about']}, taken in different places and light. The candidate shows one more example. It may or may not be real.
Judge only the physical thing: could this object exist as an example of {s['about']}? Real examples differ a lot, so do not ask for a match with any one reference.
Rule out everything that belongs to the picture and not to the thing: light direction, shadows, brightness, contrast, colour cast, sky, blur, lens, framing, resolution and background. Imagine it under the same light as the references first.
Score each part from 0 (impossible) through 5 (doubtful) to 10 (fully believable): {'; '.join(f'{k} = {v}' for k, v in PARTS.items())}.
Then name up to three faults. Label each 'asset' if it would remain under any light and camera, else 'picture'.
Reply with only JSON: {{"scores": {{{', '.join(f'"{k}": 0' for k in PARTS)}}}, "faults": [{{"about": "asset", "what": "...", "where": "..."}}]}}"""
    if fam == 'claude': t = subprocess.run(['claude', '--model', 'opus', '-p', q, '--allowedTools', 'Read'], cwd=d, capture_output=True, text=True, stdin=subprocess.DEVNULL).stdout
    else:
        subprocess.run(['codex', 'exec', '--skip-git-repo-check', '-s', 'read-only', '-o', 'reply.txt', *[x for f in names for x in ('-i', f)], '-'], cwd=d, input=q, capture_output=True, text=True)
        t = open(d + '/reply.txt').read() if os.path.exists(d + '/reply.txt') else ''
    try:
        j = json.loads(re.search(r'\{.*\}', t, re.S).group()); return dict(fam=fam, subject=subject, kind=kind, file=cand, scores={k: float(j['scores'][k]) for k in PARTS}, faults=j.get('faults', []))
    except Exception as e: print('no answer', fam, subject, cand, repr(e)[:80]); return None
jobs = [(fam, s, k, c) for s, v in plan.items() for k in ('real', 'ours') for c in v[k] for fam in ('claude', 'codex') for _ in range(N)]
R.shuffle(jobs)
with ThreadPoolExecutor(6) as ex: res = [r for r in ex.map(ask, [(i, *j) for i, j in enumerate(jobs)]) if r]
json.dump(res, open(out + '.json', 'w'), indent=1)
mean = lambda v: sum(v) / len(v) if v else float('nan')
print(f"{'':14}{'':6}" + ''.join(f'{k:>11}' for k in PARTS) + f"{'all':>8}{'n':>4}")
for s in [*plan, None]:
    for kind in ('real', 'ours'):
        v = [r for r in res if r['kind'] == kind and s in (None, r['subject'])]
        print(f"{s or 'EVERYTHING':14}{kind:6}" + ''.join(f"{mean([r['scores'][k] for r in v]):11.1f}" for k in PARTS) + f"{mean([mean(list(r['scores'].values())) for r in v]):8.1f}{len(v):4}")
print('\nAsset faults in ours:')
for r in res:
    if r['kind'] == 'ours':
        for f in r['faults']:
            if f.get('about') == 'asset': print(f"- {r['subject']} ({r['fam']}, {os.path.basename(r['file'])[:24]}): {f['what'][:170]}")
print('\nIgnored as picture faults:', sum(f.get('about') != 'asset' for r in res if r['kind'] == 'ours' for f in r['faults']))
