# mitcad-par: the .par, .psm and .asm reader

`core/par` reads `.par` files (components), `.psm` files (sheet metal
components) and `.asm` files (assemblies) for the import of these formats
(mitcad#6766): the bodies as they were last saved, exact, with their names
and colours, and an assembly's linked files with their placements. It reads
no feature history. The geometry is XT data, read and converted by
[core/xt](../xt/README.md); the bodies are built by the import,
`core/ffi-imports/src/par_import.rs`, with OCCT.

| Module | Contents |
|---|---|
| `document` | The compound file (`mitcad-cfb`), the kind of document by its class id, the release that saved it, the material's name. |
| `bodies` | A component's kernel streams: which of them are the present state, each body's name, colour and whether it is shown. |
| `styles` | The style library: the colours the bodies and faces name by key. |
| `store` | The object store that the assembly's references are kept in. |
| `assembly` | The references: linked files, placements, boxes, hidden and suppressed ones. |
| `write` | Small documents of our own, for the tests here and the import's test files (`mitcad-cli import-par --write-test`). |

## Where the knowledge comes from

The reported files of GitHub #1183 (six components and an assembly, all
of release 219), read byte by byte, and the open description of the format
by the cadmpeg project (CC BY 4.0,
<https://github.com/cadmpeg/cadmpeg>). No code of another reader is used.
The container is the published compound file format, the property sets are
the published property set format, and the links are published file
monikers.

**Seen in the reported files:** the class ids of a component and an
assembly, the release, `STREAM0.X_B`, a body's number and style
attributes, the list of bodies, the style library, the object store, the
references with placements, boxes and links, and the display list up to its
end.

**From the open description only,** because no file at hand has it: the
class ids of sheet metal and of a family of assemblies, partitions with
their changes (`P_B`, `D_B`), construction bodies, flat patterns and
simplified copies, styles on faces, a material's name with a value, the
hidden flag, the list of the references that take part, and the older
forms of the list of bodies and of a reference. The tests cover these with
documents of our own.

## A component

- The kernel streams lie in one storage of the root. `STREAM<n>.P_B` (a
  partition) or `STREAM<n>.X_B` (a transmit of bodies) holds the bodies as
  they were last saved; where both are there, the partition is read.
  Streams deeper down belong to documents kept inside this one.
- `STREAM<n>.D_B` holds the changes between the partition's marks. They
  normally lead back from it (`mitcad_xt::read::deltas_lead_back`). Where
  they lead forward, the partition is not the present state: the whole
  file is refused in words, its construction bodies too, and the older
  state is never passed off as the present one.
- `CNSTRCT<n>.P_B` holds construction bodies. They come in, hidden where
  the document hides them.
- `STREAM<n>FLAT<m>.P_B` and `STREAM<n>S<m>.P_B` are the flat pattern and
  a simplified copy: other states of the same bodies, no bodies of their
  own. The same holds for bodies with these roles in another stream. A
  flat pattern is reported as not brought in.
- A body's attribute `…/BODY_ID_ATTRIB` gives its number and role, its
  attribute `…/Styles`, or a face's, the key of its style.
- `PartsLiteData` lists the bodies: number, name, whether it is shown,
  whether it is construction.
- `Display/Styles/Library<n>` is a run of zlib blocks with the styles'
  records; `DefaultStyles` names the styles of bodies that name none.
  Transparency is read only to say that the body came in opaque.

## An assembly

- The object store (`PSMcluster0`, with its tables `PSMclustertable`,
  `PSMspacemap` and `PSMtypetable`) holds numbered objects of named
  classes. An object counts only when its frame repeats its form and
  number.
- The `References Collection Object` lists the references, in order, with
  their names. A `JAsmReference` has the number of its link's site, its
  rotation and translation (metres) and the box of the file's bodies. A
  one closes the placement, rounded in some references
  (0.9999999999999997): within 1e-9 it counts as 1. A reference with
  another number there is not read, and the import says so.
- `JSite<n>/\x01Ole` has two file monikers: the file's path when it was
  saved, and the path from the assembly's folder.
- `IOT/Default`, the display list, flags hidden references.
  `Preview/Structure/IOT` lists the references that take part; one it
  leaves out is suppressed. The reported assembly has no such list: then
  nothing is known of suppressed components, and all of them come in.

## Releases

`TESTED_RELEASE` is 219. Files of other releases are read in the same way.
Where one does not read, the reason names the release of the file and the
tested one.

## Tests

`core.par` (`src/tests.rs`), on documents of our own: a body with its
name, colours and material, a base with changes that lead back and with
changes that lead forward, flat pattern and construction streams, cut and
damaged files, other kinds of document, another release, an assembly's
references in both list forms, hidden and suppressed ones, links and
folders. The import's tests are in `tools/cli/ctests/import-par.cmake`.
