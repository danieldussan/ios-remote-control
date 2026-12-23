// Usage: bun rust/probes/serve.ts <clip.h265> [--once]
// Loopback only, free port. --once exits after the first result (or 90 s).
const [clip, mode] = Bun.argv.slice(2);
if (!clip) throw new Error("usage: serve.ts <clip.h265> [--once]");
const once = mode === "--once";

const server = Bun.serve({
  hostname: "127.0.0.1",
  port: 0,
  async fetch(req) {
    const { pathname } = new URL(req.url);
    if (req.method === "POST" && pathname === "/result") {
      console.log(await req.text());
      if (once) setTimeout(() => process.exit(0), 100);
      return new Response("ok");
    }
    if (pathname === "/") return new Response(Bun.file(`${import.meta.dir}/webcodecs.html`));
    if (pathname === "/clip.h265") return new Response(Bun.file(clip));
    return new Response("not found", { status: 404 });
  },
});
console.error(`http://127.0.0.1:${server.port}/`);
if (once) setTimeout(() => process.exit(1), 90_000);
