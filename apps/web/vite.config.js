import adapter from "@sveltejs/adapter-static";
import { sveltekit } from "@sveltejs/kit/vite";

export default {
  plugins: [
    sveltekit({
      adapter: adapter(),
      csp: {
        mode: "hash",
        directives: {
          "script-src": ["self"],
          "object-src": ["none"],
          "base-uri": ["none"],
        },
      },
    }),
  ],
};
