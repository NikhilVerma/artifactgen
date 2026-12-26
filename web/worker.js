import init, { bake } from './baker.js';
let ready;
onmessage = async e => {
  if (e.data.module) { ready = init({ module_or_path: e.data.module }); return; }
  try {
    await ready;
    const bytes = bake(e.data.job);
    postMessage({ bytes }, [bytes.buffer]);
  } catch (x) { postMessage({ error: String(x) }); }
};
