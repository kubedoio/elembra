import adapter from "@sveltejs/adapter-static";
export default {
  kit: {
    adapter: adapter(),
    csp: {
      mode: "hash",
      directives: {
        "script-src": ["self"],
        "object-src": ["none"],
        "base-uri": ["none"],
      },
    },
  },
};
