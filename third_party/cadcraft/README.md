# CADCraft: the drafting store

The 2D drafting of the Drawing workspace (`core/drafting`, mitcad#4729)
keeps a drafting space's entities in a copy-on-write store adapted from
CADCraft's, where MitCad had nothing of the kind (mitcad#4732).

- Source: https://github.com/storytold/cadcraft, commit
  `8273ef22d6170d81c2aeec8bcf5d53d9f8c02ff0` (the file is unchanged at
  `f4a74503`, the newest commit read on 14.12.2026).
- Licence: MIT OR Apache-2.0, Copyright (c) 2026 ArtCraft Team and the
  CADCraft contributors; used under MIT. Both licence texts are here
  (`LICENSE-MIT`, `LICENSE-APACHE`, copied from the repository at that
  commit). The adapted file keeps the licence and copyright in its header.
- Nothing of CADCraft is a dependency: no crate of it is built or linked.
  The file is compiled into `mitcad-drafting` with `#[path]`
  (`core/drafting/src/lib.rs`), as `core/model` does with SolidCraft's.
- The packages carry `LICENSE-MIT` with their third-party notices
  (`licenses/cadcraft`, on macOS `CADCraft-MIT.txt`; mitcad#4734), since
  `core/model` links `mitcad-drafting` into the application.
- Only the store is taken as code. The shape of CADCraft's entity model
  and tables (`crates/doc`, DXF-shaped) guided `core/drafting`'s own
  entities and tables (mitcad#4733), written anew on `core/geom2d`; its
  spatial index (`crates/engine/src/spatial.rs`) is not used, the store's
  chunks carry an index of MitCad's own on `rstar` (`core/drafting/src/index.rs`).
  No code of CADCraft's readers and fonts (`crates/io`, `crates/fonts`)
  is used anywhere (`docs/development.md`, "Licence policy").

## Files

| Here | From | SHA-256 of the source file |
|---|---|---|
| `store.rs` | `crates/doc/src/store.rs` at `8273ef22` | `b5a31f1b9fd7665d501411aa1871f882684ebd87b8a0159ddeda29e8cd8aaa1b` |

## What MitCad changed

In `store.rs` (mitcad#4732):

- Generic over the entity: `Store<E>` for any `E: StoreItem` (a handle and
  an extent) instead of CADCraft's `Entity`; the handles are
  `core/drafting`'s own `Handle`.
- A content token per chunk (`ChunkToken`), new on every edit of the
  chunk and shared by clones, beside the store's token: CADCraft's one
  token covers the whole store, so a view would draw every tile again
  after any edit. A saved chunk's digest and a view's tile are kept under
  it.
- Equality by pointers and tokens before content: CADCraft's `PartialEq`
  compares every entity; MitCad's compares the store tokens, then chunk by
  chunk the shared pointers and tokens, and the entities only of chunks
  that differ.
- Each chunk carries its spatial index (an `rstar` tree of its entities'
  rectangles, its unbounded entities and its bounds), copied with the
  chunk on write and kept up to date by every edit; a chunk's tree is
  loaded again in bulk when places in it move instead of removing entries
  from it.
- Edits of many entities grouped by chunk (`remove_many`, `modify_many`):
  each chunk is copied and indexed once.
- A store built from chunks as they were saved (`from_chunks`), so that a
  space read and saved again writes the same chunks, and from a list of
  entities (`from_items`); a handle met twice is refused.
- 256 handle shards instead of 64, for stores of a million entities.
- CADCraft's tests use its entity; MitCad's own tests of the adapted file
  are in `core/drafting/src/store_tests.rs` and `query_tests.rs`.
