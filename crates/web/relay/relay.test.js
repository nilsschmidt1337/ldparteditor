// node --test crates/web/relay
import assert from "node:assert/strict";
import { test } from "node:test";

import { relay } from "./relay.js";

const ask = (path, options) => new Request(`https://editor.example/${path}`, options);
const nobody = () => assert.fail("it asked for something");

test("a file comes from the unofficial library, and nothing about whoever asks goes there", async () => {
  const asked = [];
  const there = async (...all) => (asked.push(all), new Response("0 Hinge\r\n"));
  const request = ask("app/relay/parts/s/123s01.dat", { headers: { Cookie: "a=b", Authorization: "secret" } });
  const answer = await relay(request, there);
  assert.equal(await answer.text(), "0 Hinge\r\n");
  assert.deepEqual([answer.status, answer.headers.get("content-type")], [200, "text/plain; charset=utf-8"]);
  const [[address, options]] = asked;
  assert.equal(address, "https://library.ldraw.org/library/unofficial/parts/s/123s01.dat");
  assert.deepEqual([options.redirect, options.headers, options.body], ["error", undefined, undefined]);
});

test("every folder of the library can be read", async () => {
  for (const path of ["parts/1.dat", "parts/s/1s01.dat", "p/a.dat", "p/48/1-4cyli.dat", "p/8/4-4edge.dat"]) {
    assert.equal((await relay(ask(`relay/${path}`), async () => new Response("0"))).status, 200, path);
  }
});

test("it reads nothing else", async () => {
  for (const path of [
    "relay/", "relay/parts/", "relay/parts/a.txt", "relay/../../etc/a.dat", "relay/parts/..%2f..%2fa.dat", "relay/other/a.dat",
    "relay/parts/.dat", "relay/parts/a.dat/b", "relay/parts/s/s/a.dat", "relay/https://example.org/a.dat", "parts/a.dat",
    `relay/parts/${"a".repeat(80)}.dat`, "relay/parts/a@b.dat",
  ]) {
    assert.equal((await relay(ask(path), nobody)).status, 404, path);
  }
  for (const method of ["POST", "PUT", "DELETE", "OPTIONS"]) assert.equal((await relay(ask("relay/parts/a.dat", { method }), nobody)).status, 405);
});

test("it says what went wrong", async () => {
  const file = ask("relay/parts/a.dat");
  const status = async (there) => (await relay(file, there)).status;
  assert.equal(await status(async () => new Response("no", { status: 404 })), 404);
  assert.equal(await status(async () => new Response("no", { status: 500 })), 502);
  assert.equal(await status(async () => { throw new TypeError("no net"); }), 504);
  const endless = new ReadableStream({ pull: (into) => into.enqueue(new Uint8Array(1024 * 1024)) });
  assert.equal(await status(async () => new Response(endless)), 502);
});
