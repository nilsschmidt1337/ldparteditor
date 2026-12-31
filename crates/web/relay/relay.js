// Gives the page single files of parts that wait for their release at LDraw.org, which other pages may not read there.
//
// It answers `GET …/relay/parts/s/12345s01.dat` with that file and nothing else: no other place, no other kind of
// file, nothing about whoever asks. It has the usual `fetch` handler, so it runs wherever such programs do (Cloudflare
// Workers, Deno, Bun, Node), and has to be reached under `relay/` beside the page. Without it the page uses the
// unofficial parts of its own library.

const SOURCE = "https://library.ldraw.org/library/unofficial/";
/** The paths of parts, subparts and primitives. */
const FILE = /\/relay\/((?:parts|parts\/s|p|p\/48|p\/8)\/[a-z0-9_-][a-z0-9._-]{0,63}\.dat)$/;
/** The largest part has 2 MB. */
const LARGEST = 8 * 1024 * 1024;
const PATIENCE = 10_000;
const HOUR = 3600;

const answer = (status, body, seconds = 0) =>
  new Response(body, {
    status,
    headers: {
      "Content-Type": "text/plain; charset=utf-8",
      "Cache-Control": seconds ? `public, max-age=${seconds}` : "no-store",
      "X-Content-Type-Options": "nosniff",
    },
  });

/** The content, unless it is larger than anything that belongs here. */
async function read(body) {
  const parts = [];
  let size = 0;
  for await (const part of body) {
    size += part.length;
    if (size > LARGEST) return null;
    parts.push(part);
  }
  return new Blob(parts);
}

/** Answers one request. `ask` reaches the internet, and is another one in tests. */
export async function relay(request, ask = fetch) {
  if (request.method !== "GET") return answer(405, "Only GET");
  const path = new URL(request.url).pathname.match(FILE)?.[1];
  if (!path) return answer(404, "There is no such file");
  try {
    // Nothing of the request goes on, and nobody can lead elsewhere.
    const there = await ask(SOURCE + path, { redirect: "error", signal: AbortSignal.timeout(PATIENCE) });
    if (there.status === 404) return answer(404, "There is no such file", HOUR);
    const content = there.ok && there.body ? await read(there.body) : null;
    return content ? answer(200, content, HOUR) : answer(502, "LDraw.org gave no file");
  } catch {
    return answer(504, "LDraw.org can't be reached");
  }
}

export default { fetch: (request) => relay(request) };
