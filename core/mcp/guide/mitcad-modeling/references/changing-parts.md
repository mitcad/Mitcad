# Changing a profile or a part for another

<!-- SPDX-License-Identifier: MIT -->

A placed part is held by joints, lengths, cuts and other parts that name
its faces. Change it in its place with one command, and all of that
follows. The fields are in the reference (`model_reference` with section
"Another part for placed profiles", "Replace Component", "BUILD: choosing
and swapping fasteners").

## Which command

| What changes | Command |
|---|---|
| Placed profiles cut to length to another part, one or many at once | `build_edit` with `components` and `part` |
| The same part in another size (a row of its table) or with other options | `build_edit` with `config` or `parameters` |
| A timber frame's members | `build_edit` with `frame` |
| The members along sketch lines, all of one frame | `build_edit` with `set` and `part` |
| Screws, nuts, nails | `build_swap_fasteners` |
| Any other component, by a library's component or one of the design | `replace_component` |
| The options of a component inserted from a library | `set_component_parameters` |

Name every profile of the change in one command:

```json
{"cmd": "build_edit", "components": ["C2", "C3", "C4"],
 "part": {"library": "example-profiles", "component": "p20x20"}}
```

It is one undo step, all or nothing, and the order of the list does not
matter. The query `installed_libraries` with `search` finds the library and
the component; a part the design has already is `{"source": "S2"}`.

## What stays and what follows

- The components keep their ids, joints, offsets, turns, end cuts, holes,
  lengths and the parameters that drive them. A name you gave stays; an
  automatic one follows the new part.
- Another section size works: what was flush stays flush, what was in the
  middle stays in the middle, corners close and bound lengths end at the
  new side.
- Options of the new part start from its defaults: give the ones you want in
  `parameters`.

## What to check afterwards

1. The answer's `unmatched`: each row is a feature that named a face the new
   part does not have, with the reason. Pick a face for it again.
2. The answer's `warnings`, and those of each entry of `components`: a
   connector or a nut made for another slot stays where it is and is named
   here. Swap it with `build_swap_fasteners`, or place another.
3. The query `build_cut_list`: the new part's rows and lengths; `left_out`
   lists the Build parts that it cannot list, with the reason.
4. The `timeline` for failed features, then a picture, as always.

## What not to do

- **Do not delete the part and place another.** Its joints, the lengths bound
  to it, its cuts and what is mounted on it go with it, and you would have to
  make each again.
- **Do not give the derived part another `source` with `edit_feature`.** The
  part is then made of the new source, but nothing is seated again for its
  section, and references to faces it does not have fail. The answer warns
  and names `build_edit`.
- `replace_component` with anything but a library's profile cut to length
  makes a placed profile an ordinary component: it leaves the cut list, and
  the answer says so.
