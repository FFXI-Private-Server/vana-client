// One of the client's threads: shares its memory and runs a job at a time.
import init, { web_init, web_thread_run } from './pkg/vana_client.js';
import './broke.js';

let ready;
onmessage = async ({ data }) => {
  if (data.compiled) {
    ready = init({ module_or_path: data.compiled, memory: data.memory });
    await ready;
    web_init();
    return postMessage({});
  }
  await ready;
  web_thread_run(data.job);
  postMessage({});
};
