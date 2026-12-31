// What the browser offers besides the page itself: places for files, what stays for the next time, other windows.
// Everything here gives a promise or an answer at once, and nothing holds state that belongs to the editor.

/** Waits for something, and lets its error say as `file` what it is about. Browsers only say that something is gone. */
async function about(file, work) {
  try {
    return await work;
  } catch (error) {
    throw Object.assign(error, { file });
  }
}

/** A colour of the styles as it is seen now on the page behind it: red, green and blue. */
export function seenColour(name) {
  const context = new OffscreenCanvas(1, 1).getContext("2d");
  const probe = document.body.appendChild(document.createElement("i"));
  for (const each of ["panel", name]) {
    probe.style.color = `var(--${each})`;
    context.fillStyle = getComputedStyle(probe).color;
    context.fillRect(0, 0, 1, 1);
  }
  probe.remove();
  return context.getImageData(0, 0, 1, 1).data.slice(0, 3);
}

/** The paths of all files below a folder. */
export async function files(folder) {
  const found = [];
  const walk = async (folder, before) => {
    const inner = [];
    for await (const [name, handle] of folder.entries()) {
      if (handle.kind === "directory") inner.push(walk(handle, `${before}${name}/`));
      // Chrome keeps what it is writing under such a name.
      else if (!name.endsWith(".crswap")) found.push(before + name);
    }
    await Promise.all(inner);
  };
  await about(folder.name, walk(folder, ""));
  return found.sort();
}

/** The names of all folders right in a folder. */
export async function folders(folder) {
  const names = [];
  for await (const { kind, name } of folder.values()) if (kind === "directory") names.push(name);
  return names.sort();
}

/** Follows a path of folders. */
export const folderIn = (folder, path, create) => about(path, follow(folder, path, create));

async function follow(folder, path, create) {
  for (const name of path.split("/").filter(Boolean)) folder = await folder.getDirectoryHandle(name, { create });
  return folder;
}

/** A folder in the browser's own storage. */
export const own = async (path, create) => folderIn(await navigator.storage.getDirectory(), path, create);

/** The folder of a file, and its name in there. */
async function placeOf(folder, path, create) {
  const end = path.lastIndexOf("/") + 1;
  return [await folderIn(folder, path.slice(0, end), create), path.slice(end)];
}

async function fileIn(folder, path, create) {
  const [place, name] = await placeOf(folder, path, create);
  return place.getFileHandle(name, { create });
}

export const readIn = (folder, path) => about(path, fileIn(folder, path, false).then(read));
export const writeIn = (folder, path, content) =>
  about(path, fileIn(folder, path, true).then((handle) => write(handle, content)));

/** Removes a file, or a folder with everything in it. */
export const removeIn = (folder, path) =>
  about(path, placeOf(folder, path, false).then(([place, name]) => place.removeEntry(name, { recursive: true })));

/** The content of a file. */
export const read = (handle) => about(handle.name, handle.getFile().then(contentOf));

/** Replaces a file. The browser writes beside it and puts all of it in place on `close`. */
export const write = (handle, content) => about(handle.name, replace(handle, content));

async function replace(handle, content) {
  const stream = await handle.createWritable();
  try {
    await stream.write(content);
    await stream.close();
  } catch (error) {
    await stream.abort().catch(() => {});
    throw error;
  }
}

/** The path of a file as seen from a folder, if it is in there. */
export const pathIn = async (folder, handle) => (await folder.resolve(handle))?.join("/");

export const isSame = (one, other) => one.isSameEntry(other);

let watcher;

/** From now on the window hears `fileschanged` whenever files below this folder change, where the browser can tell. */
export async function watch(folder) {
  watcher?.disconnect();
  watcher = folder && "FileSystemObserver" in window && new FileSystemObserver(() => dispatchEvent(new Event("fileschanged")));
  await watcher?.observe?.(folder, { recursive: true });
}

/** Whether a file or folder may be used, after asking if `ask` is set. Asking needs a press right before. */
export async function isAllowed(handle, ask) {
  const mode = { mode: "readwrite" };
  try {
    if (!handle.queryPermission || (await handle.queryPermission(mode)) === "granted") return true;
    return ask && (await handle.requestPermission(mode)) === "granted";
  } catch {
    return false;
  }
}

export const canPickFiles = () => "showOpenFilePicker" in window;
export const canPickFolders = () => "showDirectoryPicker" in window;

/**
 * Lets somebody choose files. Gives `[name, content, handle]` for each; without a handle it can't be written. Nothing
 * if they changed their mind.
 */
export async function pick(endings, many) {
  if (canPickFiles()) return chosen(await unlessAborted(window.showOpenFilePicker({ multiple: many })));
  const input = Object.assign(document.createElement("input"), { type: "file", multiple: many, accept: endings });
  const files = new Promise((done) => {
    input.onchange = () => done([...input.files]);
    input.oncancel = () => done(null);
  });
  input.click();
  return (await files) && Promise.all((await files).map(async (file) => [file.name, await contentOf(file)]));
}

const bytes = async (from) => new Uint8Array(await from.arrayBuffer());
const contentOf = (file) => about(file.name, bytes(file));
const chosen = async (handles) => handles && Promise.all(handles.map(async (handle) => [handle.name, await read(handle), handle]));

/**
 * The same for what was dropped, and folders as they are where the browser lets a page use them. It has to be asked for
 * while the event is there.
 */
export async function dropped(event) {
  const items = [...event.dataTransfer.items].filter((item) => item.kind === "file");
  const all = items.map(async (item) => {
    const file = item.getAsFile();
    const isFolder = item.webkitGetAsEntry?.()?.isDirectory;
    const handle = await item.getAsFileSystemHandle?.();
    if (handle?.kind === "directory") return handle;
    if (isFolder) throw new Error("This browser can't use folders. Drop the files in it");
    return [file.name, await contentOf(file), handle ?? undefined];
  });
  return Promise.all(all);
}

export const pickFolder = () => unlessAborted(window.showDirectoryPicker({ mode: "readwrite" }));

/** Lets somebody choose where a new file goes, first in the folder of another one if there is one. */
export const pickNew = (name, beside) =>
  unlessAborted(window.showSaveFilePicker({ suggestedName: name, ...(beside && { startIn: beside }) }));

const unlessAborted = (choice) =>
  choice.catch((error) => {
    if (error.name === "AbortError") return null;
    throw error;
  });

/** Gives a file to the person, who finds it where downloads go. */
export function download(name, content) {
  const address = URL.createObjectURL(new Blob([content]));
  const link = Object.assign(document.createElement("a"), { href: address, download: name });
  link.click();
  // The browser has taken it over by the next turn.
  requestAnimationFrame(() => URL.revokeObjectURL(address));
}

// Files and folders that were allowed before, by name. Without them they only have to be chosen again.

async function inStore(mode, use) {
  let database;
  try {
    return await new Promise((done, fail) => {
      const opening = indexedDB.open("part-editor", 1);
      opening.onupgradeneeded = () => opening.result.createObjectStore("handles");
      opening.onerror = () => fail(opening.error);
      opening.onsuccess = () => {
        database = opening.result;
        const change = database.transaction("handles", mode);
        const request = use(change.objectStore("handles"));
        change.oncomplete = () => done(request.result);
        change.onerror = change.onabort = () => fail(change.error);
      };
    });
  } catch (error) {
    console.warn("The browser doesn't remember files and folders:", error.message);
  } finally {
    database?.close();
  }
}

export const remember = (name, handle) => inStore("readwrite", (store) => store.put(handle, name));
export const forget = (name) => inStore("readwrite", (store) => store.delete(name));
export const remembered = (name) => inStore("readonly", (store) => store.get(name));

/** The names that begin like this, without that beginning. */
export async function allRemembered(beginning) {
  const names = (await inStore("readonly", (store) => store.getAllKeys())) ?? [];
  return names.filter((name) => name.startsWith(beginning)).map((name) => name.slice(beginning.length));
}

// What comes with the page. A file of the parts library never changes under its name, so it is fetched once and kept.

const LIBRARY = "library";

async function load(path, cache) {
  const answer = await fetch(path, { cache }).catch((error) => {
    throw Object.assign(new DOMException(error.message, "NetworkError"), { file: path });
  });
  if (!answer.ok) throw Object.assign(new DOMException(`${path}: ${answer.status}`, "NotFoundError"), { file: path });
  return answer;
}

/** The content of a file of the page. One that `stays` is kept. */
export async function fetched(path, stays) {
  const kept = stays ? await caches.open(LIBRARY).catch(() => null) : null;
  let answer = await kept?.match(path);
  if (!answer) {
    answer = await load(path, stays ? "default" : "no-cache");
    await kept?.put(path, answer.clone()).catch((error) => console.warn("The library can't be kept:", error.message));
  }
  return bytes(answer);
}

/** Lets a file of the library be on the device, or says why it can't. */
export async function keep(path) {
  const kept = await caches.open(LIBRARY);
  if (!(await kept.match(path))) await kept.put(path, await load(path, "default"));
}

/** Throws away what is kept of a file. */
export async function unkeep(path) {
  await (await caches.open(LIBRARY)).delete(path);
}

/** Throws away what is kept and doesn't begin with one of these. */
export async function keepOnly(beginnings) {
  const kept = await caches.open(LIBRARY);
  const base = new URL(".", location.href).href;
  for (const { url } of await kept.keys()) {
    if (!beginnings.some((beginning) => url.startsWith(base + beginning))) await kept.delete(url);
  }
}

/** Asks the browser not to throw anything away when it runs out of space. Some browsers ask the user, who may take long. */
export const persist = () => void navigator.storage.persist?.().catch(() => {});

/** The address of a file that belongs to this version of the page. */
export const beside = (file) => new URL(file, import.meta.url).href;

// Windows of this program. Browsers do other work while they open or print one, which Rust can't take while it waits, so
// both begin after it is done.

/** Opens a window, or finds it again by its name. Says whether the browser allows it. */
export async function openWindow(address, name) {
  await null;
  const opened = window.open(address, name, "popup,width=1200,height=800");
  opened?.focus();
  return Boolean(opened);
}

export async function print() {
  await null;
  window.print();
}

/** Holds a name as long as this window lives. */
export const hold = (name) => new Promise((done) => void navigator.locks.request(name, () => (done(), new Promise(() => {}))));

/** All names that windows hold. */
export const held = async () => (await navigator.locks.query()).held.map((lock) => lock.name);

/** From now on the window hears `opened` with the files that the system opens with this program. */
export function takeOpened() {
  window.launchQueue?.setConsumer(async ({ files }) => {
    if (files?.length) dispatchEvent(new CustomEvent("opened", { detail: await chosen(files) }));
  });
}
