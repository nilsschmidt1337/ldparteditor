# Antistud

Make and correct parts for the [LDraw](https://www.ldraw.org) library, in the browser.

**[Open Antistud](https://codebypeete.github.io/antistud/)**. There is nothing to install, and it also works offline after the first visit.

![Antistud with bricks that say HAPPY 2027!, its text below, the library on the left and the tools on the right](.github/antistud.png)

An antistud is the hollow underside of a brick: the side nobody looks at, and the one that makes it hold.

## What it is

A complete rewrite of [LDPartEditor](https://github.com/nilsschmidt1337/ldparteditor) by Nils Schmidt, in Rust. It does what the original does and is compared with it: the tests run the original's own code and expect the same results. Files keep their exact text, except for what you change.

- Your parts stay on your device. The page talks to nobody but the place it comes from.
- The mouse works as in the original. "New controls" in the settings has an easier way.
- Everything the page does is also a command: `cargo run --release -p cli -- help`.

Most of it was written by Claude, an AI by Anthropic.

## Build it

You need [Rust](https://rustup.rs), Node, and `wasm-bindgen-cli` in the version of `Cargo.lock`.

```sh
npm ci --prefix crates/web
crates/web/build
cargo run --release -p cli -- pack dist/packs --library complete.zip   # from library.ldraw.org
cargo run --release -p cli -- serve
```

How it is built and why is in [ARCHITECTURE.md](.agentfiles/ARCHITECTURE.md), how to check it in [verify](.agentfiles/verify/README.md).

## Credits

LDPartEditor and Antistud have the [MIT licence](LICENSE). The parts are by the LDraw community; each file names its author and its licence, mostly CC BY 4.0.

LDraw™ is a trademark of the Estate of James Jessiman. LEGO® is a trademark of the LEGO Group of companies, which does not sponsor, authorize or endorse this program.
