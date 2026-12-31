// The page in another language. The program speaks English; `languages/<code>.json` has a translation for each of its
// texts, with `{}` for names and numbers in between: { "Save": "Speichern", "{} new, {} gone": "{} neu, {} weg" }.
// A text without a translation stays English. What is written by users has `translate="no"`.

const ATTRIBUTES = ["aria-label", "title", "placeholder"];

let exact = new Map();
let patterns = [];
/** What the program said, for texts and attributes that show something else now. */
const originals = new WeakMap();
let observer;

function hear(changes) {
  for (const { type, target, attributeName, addedNodes } of changes) {
    if (type === "childList") addedNodes.forEach(translate);
    else change(target, attributeName);
  }
}

/** Speaks a language from now on. */
export async function speak(language) {
  observer?.disconnect();
  const answer = language === "en" ? null : await fetch(`languages/${language}.json`);
  if (answer && !answer.ok) throw new DOMException(`There is no language ${language}`, "NotFoundError");
  const words = answer ? Object.entries(await answer.json()) : [];
  exact = new Map(words.filter(([text]) => !text.includes("{}")));
  patterns = words.filter(([text]) => text.includes("{}")).map(([text, other]) => [
    new RegExp(`^${text.split("{}").map(RegExp.escape ?? escape).join("(.+?)")}$`, "s"),
    other,
  ]);
  const root = document.documentElement;
  root.lang = language;
  root.dir = new Intl.Locale(language).getTextInfo?.().direction ?? "ltr";
  translate(document.body);
  if (words.length) {
    observer = new MutationObserver(hear);
    observer.observe(document.body, { subtree: true, childList: true, characterData: true, attributeFilter: ATTRIBUTES });
  }
}

const escape = (text) => text.replace(/[\\^$.*+?()[\]{}|]/g, "\\$&");

/** A text in the language that is spoken. */
export function said(text) {
  const words = text.trim();
  const found = exact.get(words);
  if (found) return text.replace(words, () => found);
  for (const [pattern, other] of patterns) {
    const parts = words.match(pattern);
    // What was in between may be a text of the program as well.
    if (parts) return other.split("{}").reduce((all, next, at) => all + said(parts[at]) + next);
  }
  return text;
}

function translate(node) {
  if (node.nodeType === Node.TEXT_NODE) return change(node, null);
  if (node.nodeType !== Node.ELEMENT_NODE || node.closest("[translate=no]")) return;
  const all = document.createTreeWalker(node, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT, (inner) =>
    inner.translate === false ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_ACCEPT,
  );
  for (let inner = node; inner; inner = all.nextNode()) {
    if (inner.nodeType === Node.TEXT_NODE) change(inner, null);
    else ATTRIBUTES.filter((name) => inner.hasAttribute(name)).forEach((name) => change(inner, name));
  }
}

/** Shows a text or an attribute in the language. If it isn't what was shown the last time, the program changed it. */
function change(node, attribute) {
  if ((attribute ? node : node.parentElement)?.closest("[translate=no]")) return;
  const now = attribute ? node.getAttribute(attribute) : node.data;
  if (now === null) return;
  const known = originals.get(node) ?? originals.set(node, {}).get(node);
  const slot = attribute ?? "text";
  const original = known[slot]?.shown === now ? known[slot].original : now;
  const shown = said(original);
  known[slot] = { original, shown };
  if (shown === now) return;
  if (attribute) node.setAttribute(attribute, shown);
  else node.data = shown;
}
