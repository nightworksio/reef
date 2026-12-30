// The Worker's main module: Reef as `just worker` built it into `build/`, told
// the project's `reef.toml`, which wrangler embeds from beside this file. A
// variable of a Worker holds five kilobytes, and a project's settings may be
// more, so they are no variable of wrangler.toml's.
import worker, { Held as Kept } from "./build/worker.js";
import project from "./reef.toml";

const told = (env) => ({ ...env, REEF_TOML: project });

// The Durable Object that keeps the state where reef.toml says so.
export class Held extends Kept {
  constructor(ctx, env) {
    super(ctx, told(env));
  }
}

export default {
  fetch: (request, env, ctx) => worker.fetch(request, told(env), ctx),
  scheduled: (event, env, ctx) => worker.scheduled(event, told(env), ctx),
};
