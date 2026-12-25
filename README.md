# sable_sunrise

A client-only port of [Sable](https://github.com/ryanhcode/sable) for [Sunrise](https://github.com/sunrise-org/sunrise).
The goal: join a normal NeoForge 1.21.1 server running Sable 2.0.7 from the Sunrise 26.3 client, and see, walk on and
use its moving sub-levels.

**Status: early. The workspace and CI exist; no gameplay works yet.** [TODO.md](TODO.md) is the plan.

It runs on top of [sunrise-neoforge-bridge](https://github.com/horizon-rust-mod-rewrites/sunrise-neoforge-bridge),
which joins the server and translates the vanilla protocol. This mod adds only what Sable needs. The server keeps doing
all physics, assembly and saving.

## AI assistance

Most of this repository, code and documentation, is written by AI coding agents (Claude Code) working under a human
maintainer's direction. Commits made that way carry a `Co-Authored-By` line. [AGENTS.md](AGENTS.md) holds the rules the
agents follow. Sable's own repository asks AI assistants not to work on its code. This is a separate implementation, and
nothing from here is sent to Sable.

## Building

Rust runs on GitHub Actions, not on contributors' machines. Push a branch and read the result:

- `core-and-protocol` formats, lints and tests the game-independent crates.
- `sunrise-integration` builds the mod and uploads `sable_sunrise.smod`.

To play, both `sable_sunrise.smod` and a `.smod` of the bridge built from the commit in
[scripts/pins.txt](scripts/pins.txt) must be installed in the Sunrise build pinned there.

## Documents

| File | What it holds |
|---|---|
| [AGENTS.md](AGENTS.md) | Rules and workflow for anyone, human or agent, changing the code |
| [ARCHITECTURE.md](ARCHITECTURE.md) | Crates, data flow, and where each part of Sable's client goes |
| [PROTOCOL.md](PROTOCOL.md) | Every Sable packet and every change to vanilla packets |
| [TODO.md](TODO.md) | Ordered tasks with acceptance criteria |
| [BLOCKERS.md](BLOCKERS.md) | What the bridge or Sunrise cannot do yet |
| [DECISIONS.md](DECISIONS.md) | Choices made, and the pinned versions |
| [NOTICE.md](NOTICE.md) | Licences of the projects this one refers to |

## Licence

[MIT](LICENSE) for the code in this repository. Sable is a separate work under the PolyForm Shield License 1.0.0; see
[NOTICE.md](NOTICE.md).
