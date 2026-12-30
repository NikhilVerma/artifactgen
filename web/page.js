// Starts the playground, and runs its bakes in workers so the page never freezes.
const $ = id => document.getElementById(id);
const stop = (title, text) => { $('title').textContent = title; $('say').textContent = text; $('ring').remove(); $('hint').textContent = ''; $('cover').classList.remove('gone'); };

const queue = [], running = new Map();
let app, seen = false, bakerModule, idle = [], started = 0;
const most = Math.max(1, Math.min(6, (navigator.hardwareConcurrency || 4) - 1));

function tell() {
  const names = [...running.values(), ...queue].map(j => j.name), text = 'Making ' + [...new Set(names)].join(', ');
  $('work').hidden = !names.length || !seen;
  $('doing').textContent = text;
  if (!seen && names.length) { $('title').textContent = 'Growing your scene'; $('say').textContent = text; }
}
async function worker() {
  if (idle.length) return idle.pop();
  started++;
  const w = new Worker('worker.js', { type: 'module' });
  w.postMessage({ module: await bakerModule });
  return w;
}
function end(w, id, broken) {
  running.delete(id);
  // A crashed baker may hold broken memory. Take a new one.
  if (broken) { w.terminate(); started--; } else idle.push(w);
  next(); tell();
}
async function next() {
  while (queue.length && running.size < most) {
    const job = queue.shift();
    running.set(job.id, job);
    const w = job.worker = await worker();
    if (job.dropped) { end(w, job.id); continue; }
    w.onmessage = e => { if (e.data.bytes) app.baked(job.id, e.data.bytes); else app.bake_failed(job.id, e.data.error); end(w, job.id, !e.data.bytes); };
    w.onerror = e => { app.bake_failed(job.id, e.message || 'the worker stopped'); end(w, job.id, true); };
    w.postMessage({ job: job.job });
  }
}
window.page = {
  scene: () => decodeURIComponent(location.hash.slice(1)).replaceAll('-', ' '),
  bake(id, job, name) { queue.push({ id, job, name }); next(); tell(); },
  cancel(id) {
    const i = queue.findIndex(j => j.id === id), job = running.get(id);
    if (i >= 0) queue.splice(i, 1);
    else if (job?.worker) end(job.worker, id, true);
    else if (job) job.dropped = true;
    tell();
  },
  async sky(name) {
    const r = await fetch(`skies/${name}.hdr`);
    app.sky_ready(name, r.ok ? new Uint8Array(await r.arrayBuffer()) : new Uint8Array());
  },
  save(name, bytes) {
    const a = document.createElement('a');
    a.href = URL.createObjectURL(new Blob([bytes], { type: 'model/gltf-binary' }));
    a.download = name; a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 60000);
  },
  shown(what) {
    document.body.dataset.shown = what;
    if (!seen) { seen = true; $('cover').classList.add('gone'); }
    $('lost').hidden = true;
    tell();
  },
  // A tab from before an update may meet new workers, or a phone may run out of memory. Both are cured by a fresh page.
  lost(why) {
    console.error(why);
    if (!seen && $('ring')) stop('This scene did not work', 'Loading the page again may help.');
    $('why').textContent = seen ? 'This scene did not work, so the one before it stays. Loading the page again may help.' : why;
    $('lost').hidden = false;
  },
};
// The right button moves the camera.
$('view').addEventListener('contextmenu', e => e.preventDefault());

// `zipped`: the file is gzip. Some hosts refuse files over 25 MB, and not every host zips .wasm on the way.
async function load(url, say, zipped) {
  const r = await fetch(url), all = +r.headers.get('content-length'), coded = r.headers.get('content-encoding');
  if (!r.ok) throw new Error(`${url}: ${r.status}`);
  let got = 0;
  const count = new TransformStream({ transform(c, t) { got += c.length; say(all && !coded ? Math.min(99, got / all * 100 | 0) + '%' : (got / 1e6 | 0) + ' MB'); t.enqueue(c); } });
  const raw = r.body.pipeThrough(count);
  return new Response(zipped ? raw.pipeThrough(new DecompressionStream('gzip')) : raw, { headers: { 'content-type': 'application/wasm' } });
}
if (!navigator.gpu || !await navigator.gpu.requestAdapter().catch(() => null)) {
  stop('This browser cannot show it', 'The playground needs WebGPU. Try a recent Chrome, Edge or Safari on a computer, or get the desktop version.');
} else {
  try {
    bakerModule = WebAssembly.compileStreaming(await load('baker_bg.wasm', () => {}));
    app = await import('./playground.js');
    await app.default({ module_or_path: await load('playground.pack', p => $('say').textContent = `Fetching the program: ${p}`, true) });
  } catch (e) {
    // Winit leaves its start function by throwing. That is not a fault.
    if (!String(e).includes('Using exceptions for control flow')) { console.error(e); stop('It did not start', String(e.message || e)); }
  }
}
