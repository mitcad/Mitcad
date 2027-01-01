# Component libraries

MitCad's component libraries hold fasteners and other standard components.
Each component library is a plain git repository. No server is
necessary. To publish a library, push it to a git host or to a shared
folder, or send it to the Community library of MitCad Cloud
([The Library Manager and the Community library](#the-library-manager-and-the-community-library)).

This page gives the formats, so that you can make and publish a library.
The application's side is in the
[user guide](user-guide/libraries.md#component-libraries). The commands are in
[reference/linked-designs.md](../core/model-api/src/reference/linked-designs.md#component-libraries).

## A library repository

```
my-parts/                        a git repository, also a MitCad project
  mitcad-library.json            the manifest (required)
  mitcad-library-index.json      what the lists show of the designs
                                 (optional, [The index](#the-index))
  LICENSE                        the licence's text or a note naming it
  README.md
  SOURCES.md                     where data such as dimension tables came from
  .mitcad/project.json           MitCad's project marker
  screws/iso4762.mitcad          the components' designs
  previews/iso4762.png           preview images (PNG, at most 512 KB)
```

The designs are ordinary MitCad designs (`.mitcad` files). A design can
have a configuration table
([Configuration tables](#configuration-tables)). Then one design stands
for a family of sizes.

A library holds data only:

- MitCad runs nothing in it.
- MitCad refuses symbolic links.
- Paths stay in the repository.

### `mitcad-library.json`

```json
{
  "format": "mitcad-library",
  "version": 1,
  "id": "mitcad-parts",
  "name": "MitCad parts",
  "description": "ISO metric screws, nuts and washers, and the Build tab's components.",
  "library_version": "2.0.0",
  "min_mitcad": "0.97.0",
  "license": "MIT",
  "authors": ["MitCad contributors"],
  "homepage": "",
  "sources": ["ISO 4762", "ISO 4032", "Tabulated for this library; see SOURCES.md"],
  "units": "mm",
  "categories": [{"id": "screws", "name": "General fasteners/Screws"},
                 {"id": "nuts", "name": "General fasteners/Nuts"}],
  "components": [
    {"id": "iso4762", "path": "screws/iso4762.mitcad", "category": "screws",
     "name": "Hexagon socket head cap screw", "standard": "ISO 4762",
     "keywords": ["socket head", "cap screw", "DIN 912"],
     "preview": "previews/iso4762.png", "license": "CC0-1.0", "designation": "ISO 4762 {Size}x{Length}",
     "description": "190 sizes, M1.6x2.5 to M24x200."}
  ]
}
```

| Field | Meaning |
|---|---|
| `format`, `version` | `mitcad-library`, 1 |
| `id` | 2 to 64 characters of `a-z`, `0-9` and `-`. It is the same for every version |
| `name`, `description` | For people |
| `library_version` | The library's own version. It is the same as its tag (`v1.0.0`) |
| `min_mitcad` | Optional: the oldest MitCad that can use this version (`0.97.0`, [Versions for a newer MitCad](#versions-for-a-newer-mitcad)) |
| `license` | An SPDX licence expression for every component without a licence of its own |
| `non_printable` | Optional, `true` or `false`: the components are not for print services ([Not for print services](#not-for-print-services)). Printable when left out |
| `not_sectioned` | Optional, `true` or `false`: the components are drawn whole in drawing sections ([Not sectioned in drawings](#not-sectioned-in-drawings)). Cut when left out |
| `authors`, `homepage`, `sources` | For the attribution and the data's origin |
| `units` | `mm` |
| `categories` | `id` and `name` of the groups that components belong to. Optional: `parent` ([Groups](#groups)) |
| `components` | Required: `id`, `path` (a `.mitcad` file) and `name`. Optional: `category` (one id or a list, [Groups](#groups)), `categories`, `standard`, `description`, `keywords` (or `tags`), `preview` (a PNG), `row_previews`, `license` (instead of the library's), `non_printable` and `not_sectioned` (instead of the library's), `designation`, `supplier`, `part_number`, `supplier_url`, `rows` (the rows' standards and suppliers' articles, [Standards and suppliers of rows](#standards-and-suppliers-of-rows)), `build` and `mounts` ([Mount frames](#mount-frames)), `parts` ([Parts](#parts)), `unit_system` ([Metric and inch components](#metric-and-inch-components)), `standards_regions` ([Standards by region](#standards-by-region)) |
| `suppliers` | Optional: the suppliers the rows' articles name, each `id`, `name` and `url` ([Standards and suppliers of rows](#standards-and-suppliers-of-rows)) |
| `connections` | Optional: the ways of joining two slot profiles that the library offers ([Connections](#connections)). A MitCad that does not know them ignores them |
| `replaces` | Optional: the ids the library had before (`["mitcad-fasteners"]`). `library check` refuses one that is no library id or the library's own id |
| `materials`, `printers`, `processes` | Optional: the library's materials and print profiles, each `id` and `path` ([Materials and print profiles](#materials-and-print-profiles)) |

Three fields tell who sells the component:

- `supplier`: who sells the component (`Motedis`)
- `part_number`: the supplier's article number
- `supplier_url`: the product page. It must be an https address.

A configuration row can have its own `part_number` and `supplier_url`.
The row's values come first. For example, a sheet sold in widths has a
number and a page for each width. MitCad shows these fields where you
select and list the component: Insert from Library, Components in This Design, the parts
list and the Build tab's cut list. `build` makes the component a part of
the Build tab ([Build components](#build-components)).

`row_previews` gives single configuration rows a picture of their own:
`{"<row name>": "previews/<id>-<row>.png"}`. For example, each timber
size shows its section from its end. A row without a picture of its own
shows `preview`. The Build tab's pickers list every row as an entry of
its own. A picker shows a row's picture in its tile (`library_preview`
with `config`).

`library check` makes sure that every key of `row_previews` names a
configuration row of the design. It also makes sure that every path
names a PNG image in the folder.

`designation` is the name of a part in a bill of materials. MitCad
replaces these placeholders in braces: `{standard}`, `{name}`,
`{config}` and the options' names (`{Size}`: the option's value, a
number without its unit). Without `designation`, the name is
`{standard} {config}`. The own `designation` of the row of the part's
combination comes first; a combination that is no row of an open table
takes the pattern, with `{config}` empty.

MitCad ignores unknown fields. Thus newer libraries stay readable.

### Not for print services

Some suppliers do not allow their parts to be printed as a service.
`non_printable` says so (mitcad#2214):

```json
{
  "format": "mitcad-library",
  "version": 1,
  "id": "example-handles",
  "name": "Example handles",
  "license": "CC-BY-4.0",
  "non_printable": true,
  "components": [
    {"id": "handle-120", "path": "handles/handle-120.mitcad", "name": "Handle 120"},
    {"id": "spacer", "path": "handles/spacer.mitcad", "name": "Spacer", "non_printable": false}
  ]
}
```

- On the library, `"non_printable": true` covers every component.
- On a component, it is used instead of the library's: `true` for one
  component of a printable library, `false` for one component of a
  non-printable library.
- Left out: the library's value. Without either, the component is
  printable.
- The value is `true` or `false`. Any other value (`"yes"`, `1`, `null`)
  refuses the manifest with the reason
  (`non_printable is true or false, not "yes"`).

The library's authors set the flag by hand. MitCad never sets it, and
never infers it from `supplier` or `license`. The libraries that come
with MitCad are printable.

The flag goes with the component into the design. Each inserted part's
library record keeps `non_printable`, and so does a Build source's
record. Thus the flag holds when you open the design without the
library, and it goes with a copy of the part. Only the bodies of such a
component and its occurrences are not for print services, also when the
component is in a subassembly. The design, its own bodies and the other
components stay printable. A design is never non-printable as a whole.

The flag is only for print services, such as a future MitCad cloud print
service. It does not stop your own export or **Send to Slicer**. Insert
from Library, the Build tab's pickers and the component's properties
show "Not for print services" for such a part. The `print_service_check`
query tells which bodies a print service may take
([reference/printing.md](../core/model-api/src/reference/printing.md#print-service-check),
[print-service.md](print-service.md)).

### Not sectioned in drawings

By ISO 128-44, some parts are not cut when a section's plane runs along
them: balls, rollers, pins, keys, shafts and fasteners. A drawing draws
them whole in their outline, without hatching, while the parts beside
them are cut. `not_sectioned` says so of a library's components
(mitcad#3135). It works like `non_printable`:

- On the library, `"not_sectioned": true` covers every component.
- On a component, it is used instead of the library's, both ways.
- Left out: the library's value. Without either, the component is cut.
- Any value other than `true` or `false` refuses the manifest with the
  reason (`not_sectioned is true or false, not "yes"`).

Each inserted part's library record keeps the flag, and so does a Build
source's record, so it holds without the library. Every body of such a
component and of its occurrences is drawn whole, also in a subassembly.
A drawing sheet can still cut such a part (**Edit Hatching…** on a
section view, `edit_drawing_hatch` with `"sectioned": true`). The
library that comes with MitCad marks its screws, nuts, washers and other
fasteners, its shafts and axles, its lead screws and threaded rods, and
any part of a category of pins, dowels or keys as not sectioned
(`tools/libraries/make-profile-library.py`, `is_not_sectioned`; a group
file's own `not_sectioned` on a part wins). A design kept as a command
script says it with `not_sectioned` in its `designs.json` entry
(mitcad#3228).

**Rolling elements of a bearing.** The flag belongs to the whole
component: set on a bearing it would leave its rings uncut too, while by
ISO 128-44 only the balls or rollers are drawn whole. So a bearing stays
cut, and the drawing sheet sets its rolling elements not sectioned, each
a body of its own: **Edit Hatching…** on a ball the section cuts, with
Section set to Not Sectioned (`edit_drawing_hatch` with `body` and
`"sectioned": false`). Only the balls a section's plane passes through
are cut, so a section through a bearing's axis needs this for two of
them; the choice holds in every view of the sheet, after saving too
(`tools/cli/section-hatch-bearing-test.py`). The bearings that come with
MitCad model their rings and seals only, no balls, and are cut as a
whole.

### Metric and inch components

The pickers have a **Units** filter that shows metric or inch components
([the user guide](user-guide/libraries.md#component-picker)). A component
says which it is in `unit_system` (mitcad#7713):

```json
{"id": "inch-hex-nut", "path": "nuts/inch-hex-nut.mitcad", "name": "Hex nut, inch",
 "standard": "ASME B18.2.2", "unit_system": "inch"}
```

- `metric`: hidden while the filter shows inch components only.
- `inch`: hidden while it shows metric components only.
- `both`: never hidden. Use it for a component that has rows of both, or
  that people in both systems use.
- Any other value refuses the manifest with the reason (`unit_system is
  metric, inch or both, not "imperial"`).

**Left out**, MitCad reads it from clear signs only:

| Sign | System |
|---|---|
| An ASME (or ANSI) B18 standard, in `standard` or in a row's `standards` | inch. One whose number ends in M (`ASME B18.2.3.1M`) is metric |
| An ISO, DIN or EN standard of a fastener, in the same places (`ISO 4762`, `DIN EN ISO 7380-1`, `EN 24017`) | metric |
| The keyword `inch`, when the component names no ISO, DIN or EN standard of another kind | inch |
| Signs of both | both |

The name and the shape of a component are no sign, and neither is the
library's `units`, which are always mm. A component without a sign is always
shown.

**Piping is never hidden.** Pipe threads and pipe sizes in inches (G 1/2,
R 3/4) are ordinary also where all else is metric. A component with a
`piping` block ([Piping components](#piping-components)) counts as `both`,
whatever its `unit_system` says. Without the block and the field, a
component is piping by its standard (such as ISO 228 or EN 10226) or by a
word such as `pipe` or `plumbing` in its keywords or its category's name.

`make-fastener-library.py` writes the field for its metric and its inch
fasteners. The code and the lists of standards: `core/vcs/src/library/units.rs`.

### Standards by region

The pickers have a **Standards** filter that shows the components of one
region's standards ([the user guide](user-guide/libraries.md#component-picker)).
A component says where its standards are of in `standards_regions`
(mitcad#7833), a list:

```json
{"id": "lumber-dimensional", "path": "lumber/dimensional.mitcad", "name": "Dimensional lumber",
 "standards_regions": ["north_america"]}
```

- The regions are `international`, `europe`, `north_america`, `japan`,
  `korea`, `china` and `india`. Anything else refuses the manifest with the
  reason (`standards_regions is a list of international, europe,
  north_america, japan, korea, china and india, not "asia"`).
- A component shows under each of its regions. One with `international` shows
  under every region.
- An empty list says that the region is not known. Such a component always
  shows.
- The field wins over what the standards say. `library_add` keeps it.

**Left out**, MitCad reads it from `standard` and from the rows' `standards`,
by the body that each standard names:

| Region | Bodies |
|---|---|
| `international` | ISO, IEC |
| `europe` | EN, DIN, BS, NF, SFS, SS, UNI |
| `north_america` | ASME, ANSI, ASTM, NEMA, AISC, SAE, AWWA, MSS, API |
| `japan` | JIS |
| `korea` | KS |
| `china` | GB, GB/T, JB/T |
| `india` | IS |

- A body counts in capital letters, before the number of its standard.
- Several standards, separated by `/`, `,`, `;` or a parenthesis, give all
  of their regions: `EN 10220 / ISO 4200` is `international` and `europe`.
- A European edition of an ISO or IEC standard (`EN ISO 1127`, `DIN ISO 286`)
  is `international` alone. Another country's edition is also of that country:
  `KS C IEC 60072-1` is `international` and `korea`.
- The name, the keywords, the material and the supplier are no sign. A
  component without a standard of these bodies is not known, and always shows.

The region is apart from `unit_system`: a flange to ASME B16.5 is never
hidden by its units, but it is hidden while the filter shows Europe. Write
the field when a component is made for one region and names none of these
bodies. `make-profile-library.py` copies it from the profile's description
(the nominal inch sizes of dimensional lumber have it). Leave it out for a
supplier's component that follows no standard.

A row's standards also give the name that a new placement starts with: with
Standards on Japan, a pin tagged `ISO 2338` and `JIS B 1354` is placed as
JIS B 1354 ([Standards and suppliers of rows](#standards-and-suppliers-of-rows)).
A part placed by a Build command is named the same way.
The list of bodies: `core/model/src/standards_region.rs`; the manifest's side:
`core/vcs/src/library/regions.rs`.

### Standards and suppliers of rows

One component can stand for a fastener of several standards. A screw's
length is often in two standards (M6x10 is ISO 4762 and DIN 912), only
in one (M6x8 is DIN 912 only), or in none (a supplier's own length). The
component's `rows` tags each configuration row with its standards and
the suppliers' articles of it. The library's `suppliers` names the
suppliers once:

```json
"suppliers": [{"id": "wurth", "name": "Würth", "url": "https://www.wurth.fi"},
              {"id": "etra", "name": "Etra", "url": "https://www.etra.fi"}],
"components": [
  {"id": "iso4762", "path": "screws/iso4762.mitcad", "name": "Hexagon socket head cap screw",
   "standard": "ISO 4762 / DIN 912", "designation": "{standard} {Size}x{Length}",
   "rows": {
     "M6x8":  {"standards": ["DIN 912"]},
     "M6x10": {"standards": ["ISO 4762", "DIN 912"],
               "supplier_parts": [{"supplier": "wurth", "part_number": "0083 6 10", "material": "12.9",
                                   "finish": "plain", "checked": "2026-10-30"}]},
     "M6x6 8.8 zinc plated":  {"standards": ["non-standard"],
               "supplier_parts": [{"supplier": "wurth", "part_number": "0084 6 6", "material": "8.8",
                                   "finish": "zinc-plated", "checked": "2026-10-30"}]},
     "M6x10 8.8 zinc plated": {"standards": ["ISO 4762", "DIN 912"],
               "supplier_parts": [{"supplier": "wurth", "part_number": "0084 6 10", "material": "8.8",
                                   "finish": "zinc-plated", "checked": "2026-10-30"}]}}}]
```

| Field | Meaning |
|---|---|
| `suppliers` | The library's suppliers. `id`: 2 to 64 characters of `a-z`, `0-9` and `-`, the same in every version (the rows refer to it). `name`: for people. `url`: the supplier's own site (https) |
| `rows` | A component's rows by the row's name (as the design's table names them). Each has `standards` and `supplier_parts`, both optional |
| `standards` | The standards the row belongs to, in the component's order (`["ISO 4762", "DIN 912"]`). `["non-standard"]`: a length outside every standard's table |
| `supplier_parts` | One entry per article: a supplier sells one size in several materials and finishes. A row whose option names the material has the articles of that material only. `supplier`: an id of `suppliers`. `part_number`: in the supplier's own form (below). `material` (`8.8`, `A2`, `Grade 8`, `18-8`), `finish` (`zinc-plated`, `plain`, `black-oxide`, `zinc-yellow-chromate-plated`, `passivated`). `checked`: the date the entry was read from the supplier's catalogue (`YYYY-MM-DD`). No price, no pack size and no address |

**Part numbers.** A part number is written as the supplier's catalogue
writes it, so that an address made from it later finds the article:

| Supplier | Form |
|---|---|
| Würth (`wurth`) | The article number in its groups, separated by single spaces: `0084 6 10` |
| Etra (`etra`) | The product code as the catalogue writes it, without spaces added or left out |
| McMaster-Carr (`mcmaster`) | The part number as its site writes it, in one group: `91292A137`. It names one pack; the libraries do not record the pack's size |
| Motedis (`motedis`) | The article number as its product page writes it, spaces and hyphens too: `9572`, `SC-AJ8`, `MGN 12HA-CA CS` |

**Designations.** In a pattern, `{standard}` is the standard the row is
named by: the standard chosen in the Standard filter when the row has
it, else the row's first (`ISO 4762 M6x10`, `DIN 912 M6x8`). A row of no
standard is named without one and marked: `M6x6 (non-standard)`. A row
without `standards` takes the component's `standard`, as before. The
design keeps the rows' standards and articles with the part's source, so a
part whose row an option chose, or that is changed to another row, is named
by that row's standard and lists that row's articles, a Build part too. The part records the standard it is named by and its row's articles
(reference/linked-designs.md, [Library rows' standards, suppliers](../core/model-api/src/reference/linked-designs.md#library-rows-standards-suppliers)).

**Filters.** Place Component, Components in This Design, Edit Options and the
Build tab's component picker show a Standard and a Supplier filter above the
size choosers when the rows name standards or articles. They narrow the
sizes to the rows that match. The part grid's Supplier filter hides the
components that the supplier sells in no size
([the user guide](user-guide/libraries.md#component-libraries)).

**What MitCad shows.** The same three dialogs show the chosen row's
articles behind a button, **Supplier Articles (n)…**, shown only when
the row has articles. It opens a table with one line per article and
the columns Supplier (the supplier's `name`, a link to its `url`), Part
number, Material, Finish, Checked and Product page (the row's or the
component's `supplier_url`). A column that no article fills is hidden,
so the table shows what the library gives and nothing more. When the
Supplier filter names a supplier, its articles come first; the others
follow. The bills of materials keep one text per part in their column
Supplier part numbers (`Würth 0084 6 10 (8.8 zinc-plated); …`).

**Checks.** `library check` refuses an article of a supplier that
`suppliers` does not list, a `checked` that is no date, an article
without a part number, a supplier without an id or a name, and a row
name that the design's table does not have.
MitCad of before mitcad#949
ignores `rows` and `suppliers`, and reads the library as before.

### Shops and product links

A library stores its suppliers' part numbers and no addresses. MitCad
makes the product links when it shows the articles (mitcad#950), from its
own list of the suppliers' shops by region
(`core/model-leaves/src/supplier_shops.rs`; the commands are in reference/linked-designs.md,
[Suppliers' shops and product links](../core/model-api/src/reference/linked-designs.md#suppliers-shops-and-product-links)).
The list lives in MitCad, not in a library: a design keeps the library
version it was inserted from, so addresses stored with that version would
never follow a shop that moves, and the parts list shows the articles a
design keeps also without its library. A library's supplier id
(`suppliers[].id`) names MitCad's supplier of that id; a supplier the list
does not have gets no links, and its part numbers are shown as before.

Per supplier the list has:

- how its canonical part number (the groups separated by single spaces,
  as the rows write it) is written in its shops' addresses: each group
  but the last filled with spaces to a width, and the text between the
  groups;
- its shops, at most one per region (an ISO 3166-1 alpha-2 code), each
  with a product address pattern; `{part_number}` in it is the part
  number in that form, percent-encoded;
- whether its part number means a pack and not a piece
  (`numbers_are_packs`; McMaster-Carr's do). The size of the pack is
  recorded in no library: the order list
  ([the user guide](user-guide/build-tab.md#ordering-from-a-design)) then
  works the packs out from Pieces in Pack of the user's own part numbers or
  asks for them, and never writes the pieces as the quantity;
- its upload forms: the files its shop takes an order from (the file's
  type, the separator, the columns in their order, a heading row or none,
  the most lines in one file, and whether the quantity counts pieces or
  packs). A form whose quantity is not known to be one or the other is
  kept in the list but not offered: a wrong guess would order a hundred
  times too much or too little.

A part number already in the shop's form, as a person copies it from the
shop into Property Sets (`00846  8`), stays as it is.

| Supplier | Region | Shop | Part number in the address |
|---|---|---|---|
| Würth (`wurth`) | FI | Würth eShop: `https://eshop.wurth.fi/product/{part_number}.sku/fi/FI/EUR/` | The shop's article key: the second group filled to three characters when a third follows (`0084 6 8` is `00846  8`, in the address `00846%20%208`); two groups are joined (`0317 910` is `0317910`) |
| Würth | AE | Würth eShop: `https://eshop.wurth.ae/product/{part_number}.sku/en/US/AED/` | The same |
| Würth | AT | Würth eShop: `https://eshop.wuerth.at/product/{part_number}.sku/de/DE/EUR/` | The same |
| Würth | AU | Würth eShop: `https://eshop.wurth.com.au/product/{part_number}.sku/en/GB/AUD/` | The same |
| Würth | CH | Würth eShop: `https://eshop.wuerth-ag.ch/product/{part_number}.sku/de/DE/CHF/` | The same |
| Würth | DK | Würth eShop: `https://eshop.wuerth.dk/product/{part_number}.sku/da/DK/DKK/` | The same |
| Würth | GB | Würth eShop: `https://eshop.wurth.co.uk/product/{part_number}.sku/en/GB/GBP/` | The same |
| Würth | GR | Würth eShop: `https://eshop.wurth.gr/product/{part_number}.sku/el/GR/EUR/` | The same |
| Würth | HU | Würth eShop: `https://eshop.wurth.hu/product/{part_number}.sku/hu/HU/HUF/` | The same |
| Würth | IE | Würth eShop: `https://eshop.wurth.ie/product/{part_number}.sku/en/GB/EUR/` | The same |
| Würth | IN | Würth eShop: `https://eshop.wuerth.in/product/{part_number}.sku/en/US/INR/` | The same |
| Würth | IT | Würth eShop: `https://eshop.wuerth.it/product/{part_number}.sku/it/IT/EUR/` | The same |
| Würth | LV | Würth eShop: `https://e-veikals.wurth.lv/product/{part_number}.sku/lv/LV/EUR/` | The same |
| Würth | NL | Würth eShop: `https://eshop.wurth.nl/-/{part_number}.sku/nl/NL/EUR/` | The same |
| Würth | NZ | Würth eShop: `https://eshop.wurth.co.nz/product/{part_number}.sku/en/GB/NZD/` | The same |
| Würth | PL | Würth eShop: `https://eshop.wurth.pl/product/{part_number}.sku/pl/PL/PLN/` | The same |
| Würth | PT | Würth eShop: `https://eshop.wurth.pt/product/{part_number}.sku/pt/PT/EUR/` | The same |
| Würth | TR | Würth eShop: `https://eshop.wurth.com.tr/product/{part_number}.sku/tr/TR/TRY/` | The same |
| Würth | ZA | Würth eShop: `https://eshop.wurth.co.za/product/{part_number}.sku/en/GB/ZAR/` | The same |
| Etra (`etra`) | | none: its product addresses are not known | As written |
| McMaster-Carr (`mcmaster`) | US | McMaster-Carr: `https://www.mcmaster.com/product/{part_number}` | As written (`91292A137`) |

The end of a Würth address is the shop's own language, country and
currency, as its own links have it; it is not always the region's code
(Austria's is `de/DE/EUR`). A shop does not sell every article: a link to
one it lacks opens the shop's "not found" page.

**How a region is added** (mitcad#6167). The shop's address comes from a
page of the supplier's own (its country's site, or a shop page that a web
search finds), never from a guessed host name. Three of the library's
articles of different kinds are then opened there, one at a time. The
region is added when the number, the standard, the material and the finish
are those of the library. On 2026-12-22 these were compared: the screw
`0084 6 20`, the nut `0317 6` and the washer `5149 6`; in LV, PT, TR and
ZA, which do not sell that washer, the washer `0409 6`. No number
differed. In NL only the screw could be read: the shop refused the other
two pages. A shop that refuses automated reads is not read another way.
Left out:

| Country | Why |
|---|---|
| Belgium, Mongolia, Norway, Slovakia | The first page or two showed the same articles, then the shop refused the reads: fewer than three compared |
| Czechia, Estonia, France, Germany, Malaysia, the United States | The shop refuses automated reads |
| Canada | Its shop writes the numbers differently (`084.6..20`) |
| Bosnia and Herzegovina, Croatia, Slovenia | Another shop system, whose addresses write the numbers in another form |
| Belarus, Bulgaria, Iceland, Lithuania, Malta, Romania, Serbia, Spain, Sweden | The product addresses have names or the shop's own ids in them, so the part number alone does not make one |
| Ukraine | The shop closes the connection on automated reads, and the product addresses a web search lists have the product's name after the number |
| Singapore | No shop was found: web searches show only a trading company and an electronics company of the supplier's there |
| Thailand | None of the three articles was found |

An article whose part number is the supplier's in one country only has
`region` (`"region": "SE"`), and links only there; without it the part
number is the same in every region. Use it only where a supplier's part
numbers differ by country. `library check` refuses a `region` that is no
region code.

**What the user chooses.** Preferences › Suppliers: the **Region** whose
shops the links go to (None: no links; until it is chosen, the system's
country when a shop sells there), and the **Shops you buy from**, the
region's shops with a check box each. The part grid's and the size
choosers' Supplier filters start with the shops checked instead of All
(several as one entry, *Your shops (Würth, Etra)*), until the user
chooses another; with none checked they start with All, as before. In the
Supplier Articles table a part number with a link is in the link color
and opens the product in the shop; the bills of materials get a column
Product Pages with the links of each part's articles, also in their CSV
and PDF ([the user guide](user-guide/libraries.md#component-libraries)).

A new supplier or shop is a change to MitCad's list: its id as the
libraries name it, the part number's form, whether a number means a pack,
and the shop's pattern, written from the shop's own product addresses
(nothing copied from a catalogue).
A new upload form is an entry of its supplier in the same list, written
from the shop's own instructions; the code that writes the files is one
for all.

| Supplier | Upload form | Offered |
|---|---|---|
| Würth (`wurth`) | Order template: CSV, one article a line, a comma and the quantity, no heading, a file name of letters, digits and `_` | No: the shop's page does not say whether the quantity is pieces or packs |

### The user's own part numbers

A library has the part numbers of the suppliers its makers know. A user
who buys elsewhere keeps a list of their own, **My Part Numbers**
(Preferences › Suppliers): one file, `part-numbers.json`, in the user's
library folder beside their materials ([Materials and print
profiles](#materials-and-print-profiles)), never in a library or a design.

```json
{"format": "mitcad-part-numbers", "version": 1,
 "numbers": [
  {"designation": "ISO 4762 M6x20", "supplier": "Screw Shop",
   "part_number": "0061 6 20", "material": "A2", "pack": 100,
   "product_page": "https://shop.example/0061-6-20",
   "also": ["DIN 912 M6x20"]}
]}
```

An entry is for one size of one component, by the designation the bill of
materials shows; `also` has the size's other designations, which the
import reads from the libraries. The numbers are put beside the library's
articles when they are shown: in Supplier Articles, the Supplier filters
and the bills of materials, before the library's number of the same
supplier and marked as the user's. The list is filled from a CSV file,
whose rows must have a designation that a fetched library has; the format,
the commands and the rules are in reference/linked-designs.md,
[My Part Numbers](../core/model-api/src/reference/linked-designs.md#my-part-numbers).

### Groups

The categories make the tree of groups. Insert from Library and the
Build tab's component picker show this tree:

```json
"categories": [
  {"id": "wood", "name": "Wood"},
  {"id": "dimensioned-timber", "name": "Dimensioned timber", "parent": "wood"},
  {"id": "sheets", "name": "Wood/Sheets"},
  {"id": "slot-screws", "name": "Slot profile/Screws"},
  {"id": "general-screws", "name": "General fasteners/Screws"}],
"components": [
  {"id": "hammer-screw-b8", "path": "slot-screws/hammer-screw-b8.mitcad", "name": "Hammer-head screw B8",
   "category": ["slot-screws", "general-screws"]}]
```

**Parents and paths.** A category's `parent` is the `id` of another
category in the same library. A category's `name` can be a path of
names, such as `Wood/Sheets`. The names between the slashes are
trimmed. A category with both puts the path under the parent. A
category with neither is a group at the top. Thus libraries made
before the tree, and your own libraries, show as they did.

**Groups are known by their names.** The `Wood` of two libraries is
one group. This is so when one library names it by a parent and the
other by a path. It is also so when the two spellings differ in case.
The first spelling shows. A group lists its own components and those of its
subgroups.

**A component's categories.** A component's `category` is one id or a
list of ids. It can also be `category` and a list `categories`. The
first category is the component's home. The home is the folder that
`library add` puts the component in. It is also the group that a view
of one group shows the component in. Each of the other categories
lists the component too. The component keeps one tile with one star and one count of uses. It is in Favourites and in In this
design once.

**The order of the groups.** The groups show in the order of the
libraries' `categories`, then by name. A group has the place of the
first category that names it. A category that the list lacks is a
group of its id at the top. It comes after the others.

**The curated groups of a Community library.** (mitcad#6930.) The
curators of MitCad Cloud can put a category in another group than the
manifest does. MitCad shows the components of such a library in the
curated groups, before and after you get the library:

- Each category of a component goes to its curated group. MitCad finds
  it by the path of the category in the manifest. A category that the
  curators have not placed keeps the path of the manifest.
- MitCad keeps the placement in the library cache, in the file
  `mitcad-placement.json` beside the clone of the library. The tree is
  thus the same offline. Without that file, the groups of the manifest
  show.
- MitCad reads the placement when it gets the library, when Insert from
  Library reads the catalog (once for each window), and with Update.
- The files of the library do not change. A library from another source,
  and a folder of your own, keep the groups of their manifest.
- When the curators move a group, its star and the group that you had
  open move with it.

The curated groups come after the groups of the other libraries, by
name.

**What `library check` warns of.** `library check` warns of:

- A `parent` that is no category of the library. MitCad shows the
  group at the top.
- Categories that are each other's parents, a cycle. MitCad cuts the
  path where it closes.
- A component's category that the list lacks.

These are warnings. The library stays usable.

**The commands.** `library_show` and `library_search` give each
component its `category` (the home), its `categories` (every one, the
home first) and its `groups`. `groups` has one entry for each
category: `{"category", "path": [names from the top], "order": [each
name's place]}`. `pipe_ends` is true for a component that goes on a pipe: it
has a `piping` block, or a mount frame with a `port` or a pipe thread. For a library of MitCad Cloud, `groups` has the curated
groups. `library_search`'s `category` finds a component by any
of its categories. `library_add` takes `category` as one id or a list.
For a new home category, it takes `category_name` (a path name) and
`category_parent`.

### Configuration tables

A design's top-level `configurations` block holds the table. The
`set_configurations` command writes it:

```json
"configurations": {
  "options": ["Size", "Length"],
  "closed": true,
  "parameters": ["d", "dk", "k", "s", "t", "L"],
  "default": "M5x16",
  "rows": [
    {"name": "M5x16",
     "values": {"Size": "'M5'", "Length": "'16'", "d": "5 mm", "dk": "8.5 mm",
                "k": "5 mm", "s": "4 mm", "t": "2.5 mm", "L": "16 mm"}}
  ]
}
```

The options (Size, then Length) are user parameters of the design (here
text parameters) in the order the application offers them. A row is a
preset: it sets the options' values and, in a closed table, the
expressions of the table's other parameters, usually user parameters
that the design's features use. A closed table allows only its rows'
combinations, each unique. An open table (`"closed": false`, the
default) sets options only and allows every combination its rules
allow; its rows are named presets. When MitCad applies a row, it changes
parameter expressions only, as Edit Parameters does. Rules, the
cascade and the `configure` command are in
[reference/parameters.md](../core/model-api/src/reference/parameters.md#configurations-options-rows-and-rules)
and [configurations.md](configurations.md).

A table written before mitcad#798 has `selectors` and rows with
`select` (`{"Size": "M5", "Length": "16"}`). MitCad still reads it, as
a closed table whose options are text parameters made from the
selectors, and writes the form above. Library components keep working
without being published again.

### Purchased items

A design lists what is bought or cut beside its printed or machined
bodies as purchased items (mitcad#2913): magnets, pins cut from
filament, screws. Each has a designation, a quantity and optionally a
length, the quantity and the length expressions of the design's
parameters, and optionally a supplier, a part number and a product page.
The design file keeps them in its top-level `purchased_items`:

```json
"purchased_items": [
  {"designation": "Magnet 6x2", "quantity": "if(Magnets; Cells * 4; 0)",
   "supplier": "Magnet shop", "part_number": "N52-6x2"},
  {"designation": "Hinge pin", "quantity": "2", "length": "Width - 2 mm"}
]
```

The commands `add_purchased_item`, `edit_purchased_item` and
`remove_purchased_item` write them
([reference/linked-designs.md](../core/model-api/src/reference/linked-designs.md#purchased-items-of-a-design)).
The quantity is a count per placement of the design (a unitless
parameter or number); a quantity of 0 (a switch of the design turned
off) leaves the item out. When the design is inserted with options, the
inserting design's bill of materials lists its items as purchased rows of
the inserted component, worked out with the component's options, as many
times as the component is placed: a case with four magnets per cell
lists twelve for three cells, and twenty-four when it is placed twice. A
pin cut to a length is listed with the length in its designation
(`Hinge pin, 148 mm`).

A design inserted without options, linked or copied, lists its items
too (mitcad#2941), worked out with its own parameters when it is
inserted and again whenever its file or library part is read again. The
items of designs inside an inserted design come along at every level and
count every placement: a design with two pins placed twice in a design
that is placed twice lists eight. A parts list on a drawing view lists
the purchased items of what the view shows the same way, each as a row
of its own. A design inserted without options always lists the items
its own parameters give; give it options when what it needs to buy
depends on them.

A library part inserted with options lists the items of the designs
inside it too, as its options give them (mitcad#2950). Converted to
features, a part keeps its items as they were when it was converted. A
component saved as a design of its own takes its items into the new
design, and a design placed before its items were listed takes them
when the design that holds it is opened.

### Mount frames

Any component can say where it mounts. Examples: a light fitting on a
ceiling or a wall, a screw in a hole, a bin on the cells of a
baseplate. Its design marks a Joint Origin as a **mount frame**. In
the application, this is Joint Origin's Mount Frame check
([app/COMMANDS.md](../app/COMMANDS-2.md#joints)). In the commands, it is
the `mount` of a `joint_origin`
([reference/linked-designs.md](../core/model-api/src/reference/linked-designs.md#mount-frames)). The
mark gives the frame's name, what it mounts on and how the component can
move after you put it. A joint origin named `mount:<name>`, as Build's
components name theirs ([Build components](#build-components)), is a face frame of
that name. It is fixed.

| `kind` | The frame | Placed on | `joint` (how it moves) |
|---|---|---|---|
| `face` | On the face that the component lies with. Its z points out of the component | A flat face or a plane, where you click, face to face | `rigid` (fixed), `planar` (free on the face: it slides and turns), `revolute` (it turns) |
| `shaft` | On a screw's or a pin's axis, at the face that bears on the hole's rim (under a head). Its z goes along the shank towards the tip | A hole: its round face or its rim, at the end towards the viewer, coaxial; or a `hole` frame of another component, by itself or by a click on that hole's rim. In Place Component a click on a hole chooses the size: a screw's by the hole's thread, else by its diameter, a pin's with `diameter` in the component's sizes by the diameter (*Sizes by the hole* below) | `rigid`, `revolute`, `cylindrical` (it turns and slides), `slider` (it slides along the axis) |
| `hole` | On the axis of the component's hole. Its z points out of the face that goes on. Optionally `diameter` (a length above 0, also a shaft's): Build's Mount Component sizes the profile's hole and the screw by it ([Mount Component](user-guide/build-tab.md#mount-component)) | A shaft: its round face or its end rim, or a `shaft` frame of another component. A pin placed in the hole goes on this frame, and its size is chosen by the hole's `diameter` here | As `shaft` |
| `grid` | At a corner of a grid of cells on the component's face. Its x and y go along the cells. Its z points out of the component. It has `pitch` (two lengths) and `cells` (two counts), and optionally `height` (a length: the free height above the cells, up to a lid or the drawer above; like the others a number or an expression of the parameters) and `system` (the name of the system its cells are made for, [Systems](#systems-of-mount-frames)) | Other components stand on it. With `height`, one that reaches higher is refused. Beside it, another component with a grid of its pitch, by an edge frame ([Boards edge to edge](#boards-edge-to-edge)) | `rigid` |
| `foot` | In the middle of the face with which a component stands on a grid. Its z points out of the component. It has `footprint` (the cells that it covers along its x and y), optionally `pitch` (the grid that it fits), optionally `height` (the component's height above the foot, only where its own bounds do not give the right one) and optionally `systems` (the grid systems that it fits) | A grid's cells: those under the click, with its footprint turned in quarter turns; elsewhere a flat face or a plane, by the part's face frame when it has one, else as a face frame itself, at the click and turned by any angle | `rigid` |

**Values that follow the parameters.** A grid's `pitch`, `cells` and
`height` and a foot's `footprint` and `height` can be expressions of
the design's parameters instead of numbers (mitcad#2691; the heights
mitcad#2949): a cable tray whose number of slots is an option gives its
grid `"cells": ["Cols", "Rows"]` and `"pitch": ["Pitch", "Pitch"]`, and
a case whose depth is an option gives its grid `"height": "Depth - 8
mm"`, so that its ceiling follows it. In the Mount Frame fields you type the
expression as in any other value field, or open the Formula Editor. The
values are read again with the parameters, so a configured component's
grid has the cells of its row or options. Cells and a footprint must
come out as whole numbers of 1 or more (`round(…)` or `floor(…)` make
one), a pitch and a height as lengths above 0. Joint Origin does not take another
value, and a parameter change that brings one in makes the Joint Origin
fail with the value that is wrong. A design whose frames have plain
numbers is read and saved as before.

**Threaded ends.** A `shaft` or a `hole` frame can say that it is on a
thread (mitcad#6756): a pipe's end, a plug's, a socket's. Its `thread` has:

- `side`: `outside` on a `shaft` frame, `inside` on a `hole` frame, either
  on a `face` frame;
- the thread's size: `features`, the design's thread features, so that you
  do not write it twice, or `designation` (`R 1/2`, `M10x1.5`);
- `length`: the usable length of the thread;
- `shoulder` (outside) or `rim` (inside): where it is along the frame's z,
  which points out of the component. An outside end without a shoulder goes
  in by the smaller of the two usable lengths;
- `gap`: how far a joint leaves the shoulder off the rim by default.

Each value can be a column of the table or an expression, so that every
row has its own. Two components joined on such frames stand with the
shoulder at the rim plus the gap, whatever the lengths of their threads
are; Place Component does the same, also in a tapped or a plain hole, and
on a pipe's end, of a body without such a frame. All the fields:
[Threaded ends](../core/model-api/src/reference/linked-designs.md#threaded-ends).

```json
{"id": "plug", "path": "plugs/plug.mitcad", "name": "Plug",
 "mounts": [{"name": "end", "kind": "shaft", "joint": "rigid",
             "thread": {"side": "outside", "designation": "R 1/2", "length": 13, "shoulder": -13, "gap": 2}}]}
```

**Pipe ends.** A frame can say that it is an end of a piping component
(mitcad#7161): its `port` has the way of joining, the size, the pipe's
outside diameter and what the joint needs. The format is under
[Piping components](#piping-components).

**Sizes by the hole.** Place Component chooses a component's size by the
hole that is clicked (mitcad#6920), when its sizes tell what goes into the
hole. For a component of your library:

- a **pin** or an axle: `diameter` on its `shaft` frame, a parameter that the
  size sets;
- a **screw**: a thread feature on the shank, cosmetic or modeled, and an
  option whose values are the threads' names (`M8`, `M8x1`, `1/4-20 UNC`),
  or a thread whose size follows the table's columns;
- a **pipe's end**: `thread` on its frame, with a size for each row, or
  `diameter`, the thread's outside diameter, on a frame of a design that has
  pipe threads (`G`, `R`, `Rp`, `Rc`, `NPT`);
- a **press end** or another bore: `diameter` on its `hole` frame, that of
  the pipe or the shaft it goes onto.

The other options (length, material) stay as chosen, so give each size the
same ones where the standard has them. A component without these is placed
in the size that the user chose. All the rules:
[Placing on a hole frame](../core/model-api/src/reference/linked-designs.md#placing-on-a-hole-frame).

**The end that fits.** With Mount Frame on *Automatic*, Place Component
compares every frame of the component with the place that is clicked and
takes the one that fits it (mitcad#7310): by the thread, else by the
diameter, else the first of the right kind. For a component with several
ends, make sure that each frame tells what it is:

- a frame for each end, at the end, its z pointing out of the component;
- `kind`: `shaft` for an end that goes into something, `hole` for one that
  goes onto something;
- `thread` on a threaded end, with its `side`;
- `diameter` on an end without a thread, a value that the size sets.

An end that gives neither is taken only by its kind. The order of the frames
matters between ends that fit equally well, a nipple's, and where none fits:
put the end that is used most first. The rules:
[The frame that fits](../core/model-api/src/reference/linked-designs.md#the-frame-that-fits).

**Publishing writes them.** `library_add` (Publish to Library,
`mitcad-cli library add`) writes the design's mount frames into the
component's `mounts`. It does not write them when the command gives
them. It does not write them for a Build component, whose frames are
`build.frames`. The design stays what counts. The block tells the
application before it reads the design:

```json
{"id": "bin1x1", "path": "bins/bin1x1.mitcad", "name": "Bin 1x1",
 "mounts": [{"name": "foot", "kind": "foot", "joint": "rigid", "footprint": [1, 1], "pitch": [42, 42]}]}
{"id": "baseplate", "path": "baseplates/baseplate.mitcad", "name": "Baseplate 3x2",
 "mounts": [{"name": "grid", "kind": "grid", "joint": "rigid", "pitch": [42, 42], "cells": [3, 2]}]}
{"id": "lamp", "path": "lamps/lamp.mitcad", "name": "Ceiling lamp",
 "mounts": [{"name": "ceiling", "kind": "face", "joint": "planar"},
            {"name": "wall", "kind": "face", "joint": "rigid"}]}
```

A length is a number in mm or a text with a unit, as in Build's
blocks. A frame whose values follow the design's parameters is listed
with the numbers that they give with the parameters as saved (the
design's default). `library check` checks the block:

- Each name (letters, digits, `_`, `-`, `+`, `.`) occurs once.
- The kind is known.
- The joint is one that the kind takes.
- A grid has `pitch` and `cells`. A foot has `footprint`. The counts
  are 1 or more.
- No other kind has `cells` or `footprint`. Only a grid or a foot has
  `height`, a length above 0.
- Only a grid has `system` and only a foot `systems`: names (a list of
  them for `systems` and `system_options`).
- Only a hole or a shaft has `diameter`, a length above 0.
- A grid and a foot have no `thread`. A shaft's is `outside`, a hole's
  `inside`, a face's either; its `length` is above 0 and its `gap` 0 or
  more.
- A grid and a foot have no `port`. A `port` has what its way of joining
  needs ([Piping components](#piping-components)).
- A grid or a foot has no `groove`. A `groove` has a known `standard`,
  and only a key's has `length`.

It also checks the design:

- Every listed frame is a mount frame of the design that says the
  same: kind, joint, cells, footprint, pitch, height, system and
  systems (a system's name without regard to case), diameter, thread,
  groove, and the same `system_options`.
- Every mount of the design is a sound one.
- The options that a frame's `groove` names are parameters of the design
  that take a length.
- A mount frame of the design that the block leaves out is a warning.

**Retaining rings and keys** (mitcad#6397) say which groove they go into.
The frame of such a component has `groove`: the `standard` (`din_471`,
`din_472`, `din_6799`, `din_6885_1` or `asme_b17_1`), and the names of the
design's options that take the groove's `size` and, for a key, the
keyway's `length`:

```json
{"id": "din471", "path": "rings/din471.mitcad", "name": "Retaining ring DIN 471",
 "mounts": [{"name": "groove", "kind": "shaft", "joint": "rigid",
             "groove": {"standard": "din_471", "size": "Size"}}]}
{"id": "din6885a", "path": "keys/din6885a.mitcad", "name": "Parallel key DIN 6885-1 A",
 "mounts": [{"name": "keyway", "kind": "face", "joint": "rigid",
             "groove": {"standard": "din_6885_1", "size": "Width", "length": "Length"}}]}
```

A click on a face of a groove that Shaft Groove made puts the frame into
the groove and gives the options the groove's values. The component then
follows the groove when the shaft changes. A groove of another standard is
refused. Make the frame so:

- A ring's frame is on its axis, on the face that bears on the groove's
  far wall. Its z points out of the ring.
- A key's frame is in the middle of its underside. Its z points out of the
  key, and its x goes along the key.

Publish to Library writes `groove` into `mounts`.

**A mount setup** (mitcad#4345) is a face frame and hole frames with
their diameters: what Build's Mount Component puts a component on a
profile by. Mount Component's setup step (the command
`build_mount_setup`, [reference/linked-designs.md](../core/model-api/src/reference/linked-designs.md#mount-component))
makes it from a picked flat face and holes, as `mount:<name>` joint
origins of the component itself, so that a STEP model or any design can
have one; a mesh has no faces and holes and is refused. Publish to
Library writes the frames, with `diameter`, into `mounts`, and `library
check` accepts them as any other mount frames. A component can have more
face frames and hole frames than its mount setup: Mount Component takes the
first face that has hole frames with a diameter in its plane, and those
holes (mitcad#6095). Holes on a part that a joint moves against the face's
part are not among them: a hinge that lies flat is mounted by the holes of
one leaf (mitcad#7928).

**Placing a component.** Insert from Library opens Place Component for
every component; its sizes and options are chosen there. A component
without mount frames shows at the origin, and Place puts it there: the
message band says so (`Inserted <name> at the origin: no mount frame; join
it with Joint.`), and you join it later with Joint. For a component with
mount frames, a click on a
face, a hole or a grid snaps the selected frame to it, with *Automatic*
the one that fits it (*The end that fits* above), and makes the
joint that the frame asks for. What was selected before Insert from
Library is the click when the frame takes it (mitcad#1197): a hole's rim
or round face, or an axis, for a `shaft` or `hole` frame, a flat face or
a plane for a `face` or `grid` frame. The component shows there at once,
and Place (Enter) places it. Enter without a click still drops the
component in at the origin
([app/COMMANDS.md](../app/COMMANDS-2.md#component-libraries)). A
component's mount frames are then its joint origins, ready for Joint.

**Replacing a component** (mitcad#6931). Replace Component pairs the frames
of the two components by their names, whatever order they were made in: a
tube on a fitting's `end_b` goes to the `end_b` of the fitting that takes
its place. A frame may be on the component itself in one design and on a
part inside it in the other: the name is looked for in the whole of the
replacement (mitcad#6933). So give the same names to the frames of
components that can stand for each other. A frame whose name the replacement does not have is
paired by order among the frames left on both sides, and the dialog says
to check it. When no frame is left, what was on it is marked as broken
([How mount frames are paired](../core/model-api/src/reference/linked-designs.md#how-mount-frames-are-paired)).

**The fasteners of mitcad-parts** have a mount frame (mitcad#1197), at
the origin of each design (an ISO or inch part's z is -Z, a wood fastener's +Z):

| Part | Frame | Where |
|---|---|---|
| The screws ISO 4762, ISO 4017, the inch hex cap screw | `seat`, `shaft`, `rigid` | On the axis under the head, z along the shank to the tip |
| The countersunk screw ISO 10642 | `seat`, `shaft`, `rigid` | On the axis at the head's top, where its cone meets the face |
| The nut ISO 4032, the washer ISO 7089, the inch nut and washer | `seat`, `hole`, `rigid` | On the axis on the bearing face, z out of it |
| The wood fasteners (Build parts) | `axis`, `shaft`, `rigid` | Their Build frame `axis`: a countersunk head's top, else the head's underside, z to the tip |

So a hole's rim or round face, selected or clicked, seats a screw with
its head on the face, and a nut or a washer with its bearing face on it.
The slot nuts and slot screws of the Build tab have none: Build places
them in a profile's slot.
On a grid, the foot goes on the cells the click looks at: where the way
from the viewer through the click meets the grid's plane (mitcad#3997),
so that a click through a hole or on a part already standing there takes
the cell seen. While the pointer is over a part with a grid, Place
Component draws the grid's cells, crosses the taken ones and outlines
the cells the footprint would cover, in the error colour with the reason
when it does not fit there; a grid of another system is drawn dimmed.
The panel names the cells from 1 (`cell (3, 1)`, `cells 3–4 of row 1`).
Rotate turns its footprint in quarter turns. MitCad refuses a cell that another
component stands on, and names that component. Several cells can be
chosen before Place (mitcad#3997): clicks add free cells and take chosen
ones out, a drag over a block of cells adds the free cells in it,
and Fill Free Cells adds every free cell the footprint fits on; Place
makes them all as one undo step
([app/COMMANDS-2.md](../app/COMMANDS-2.md#component-libraries)). Away from a grid (on a
part's flat face or a plane) a part with a face frame stands by it (a
Gridfinity bin by its `base` under its bottom, since its foot is at the
height it seats in a socket); a part with only a foot stands by the foot
like a face frame. Either way at the click, turned by any angle.

A grid inside a case or a drawer has a ceiling: the lid, or the drawer
above. Its frame's `height` gives the free height above the cells
(mitcad#2912). A component that reaches higher is refused, in the
preview too: `Bin 2x1x9 is 63 mm tall; Case:1's grid has room for 42
mm`. An Offset (a gap under the component) counts too. How high a
component reaches above its foot comes from its own bounds, in the
size or options that you insert it in, so a library needs no new field
for it. Only where the bounds are not right (a handle that folds down,
say) the foot frame gives its own `height`. Nothing of this is tied to
one grid system.

#### Systems of mount frames

Grids of the same pitch are not always made for the same parts: a
snap for openGrid Lite boards does not hold in an openGrid board,
though both have 28 mm cells. A grid frame's `system` names what its
cells are made for (`"openGrid Lite"`, `"Gridfinity"`), and a foot
frame's `systems` lists the systems it fits (an openGrid snap:
`["openGrid", "openGrid Heavy"]`) (mitcad#3997). Names are compared
without regard to case. These are fields of their own, apart from the
Build blocks' `system` objects (type, slot, grid), which stay as they
are.

- Place Component refuses a foot on a grid only when both name systems
  and the foot's do not include the grid's, and says so in words: `This
  component is made for another grid system than the grid it is placed
  on.`
- A grid without a system, or a foot without systems, keeps the pitch
  and footprint rule, so a library without them places as before.
- Like `pitch` and `cells`, a system can follow the design's parameters:
  in the file `{"param": "System"}` (a text parameter, or a text
  expression of them); in a command or the Mount Frame fields the
  parameter's name (or the expression) as a plain string is taken as one
  when it refers to the design's parameters and gives a text. A board
  whose published choice `System` picks its kind gives its grid
  `"system": "System"`.
- `library_add` writes the names the design gives with its parameters
  as saved. A system that follows a parameter also gets `system_options`:
  every name the parameter's choices and the design's rows give it.

```json
{"id": "board", "path": "boards/board.mitcad", "name": "openGrid board",
 "mounts": [{"name": "openGrid", "kind": "grid", "joint": "rigid", "pitch": [28, 28], "cells": [3, 2],
             "system": "openGrid", "system_options": ["openGrid", "openGrid Lite", "openGrid Heavy"]}]}
{"id": "snap", "path": "snaps/snap.mitcad", "name": "openGrid snap",
 "mounts": [{"name": "Snap", "kind": "foot", "joint": "rigid", "footprint": [1, 1], "pitch": [28, 28],
             "systems": ["openGrid", "openGrid Heavy"]}]}
```

The component picker's **System** list gathers these systems beside the
Build systems, from every library: one choice shows the boards, the
snaps and everything else made for that system, and a configured board
under each system its `system_options` give. A component that names no
system shows under every choice.

#### Boards edge to edge

Wall boards with a grid of cells (openGrid) join edge to edge. Each
board design gives its edges `face` frames: on the side face of the edge,
z out of it along the face's normal, at the front face and at the centre
of the first cell along the edge (a board 3 x 2 cells of 28 mm with its
front at z = 0: `LeftEdge` at (0, 14), `RightEdge` at (84, 14),
`BottomEdge` at (14, 0), `TopEdge` at (14, 56)). Two such frames mated
give flush fronts whatever the boards' thicknesses, and the pitch goes on
across the seam.

In Place Component with Mount Frame left on Automatic, a click on the
side face of a placed component that carries one of its edge frames
places the new component beside it (mitcad#3997): when both have a
`grid` frame of the same pitch, the new one keeps the target's
orientation (its grid's axes the target grid's; a board of cells that are
not square turned a quarter where its pitch then fits) and goes by its own face
frame that faces the target's frame (the target's `RightEdge` meets the
new board's `LeftEdge`), chosen by where the frames are, not by their
names. Along the edge, the click picks a cell of the target's grid: the
new board's first edge cell goes on it. The joint is rigid, between the
two mount frames, so a board on a target's right edge stays there when
the target gets more columns. Systems do not keep boards of one pitch
apart here: a Lite board goes beside a Heavy one. A frame, a Rotate or a
Flip chosen by hand places as before, and so does a click on the front
face (a snap on the cells) or on a component without such frames (a
Gridfinity baseplate). Before the click, the edge under the pointer shows
its cells as zones and the preview follows the pointer cell by cell; the
panel shows the cell from 1 with the edge's count (`edge BottomEdge, cell
3 of 3`). A component inserted from a library has its origin and mount
frames hidden for it alone until they are shown (Place Component's **Show
Origins**, **Show Origins** in its Browser menu, the eye of a frame's
row); a design with no such setting for it has them hidden (mitcad#7679).
They still work for placing and Joint.

**Gridfinity** is an open system of bins on baseplates, with 42 mm
cells and 7 mm height units. MitCad has it as configurable designs in
the Community library ([The Gridfinity designs](#the-gridfinity-designs)): the
baseplate's top has a `grid` frame at the corner of its first cell, with
`pitch` [42, 42] and `cells` its size, both expressions of its options,
and `system` its `System` parameter (`Gridfinity`). Each bin has a
`foot` frame in its middle, at the height of a baseplate's top when it
stands in the sockets, with `footprint` its size in cells, `pitch`
[42, 42] and `systems` its `System`. The carry case has a `grid` frame
like the baseplate's on the grid inside it, and the lidded bin one on its
stackable lid. Ready-made Gridfinity models
are third-party files. They stay out of MitCad's repositories.

### Flow data

A component of pipework or ductwork can say how a liquid or a gas flows
through it (mitcad#7193): the loss of a pipe, a bend, a tee or a valve, and
what a pump or a fan raises. MitCad keeps these data with the part, in its
size and options, and gives them with the `flow_data` query. MitCad does not
calculate with them yet. Libraries give them now, so that a design made
today can be calculated later without its libraries.

The commands `set_flow_data`, `edit_flow_data` and `remove_flow_data` write
them
([reference/linked-designs.md](../core/model-api/src/reference/linked-designs.md#flow-data-of-components)).
The design file keeps them in its top-level `flow`, with a block for each
component by its uid. The design itself, which a library's component is, is
`C0`:

```json
"flow": {
  "version": 1,
  "sources": {"sheet": {"kind": "maker", "text": "Data sheet, edition J", "date": "2026-12-26"}},
  "components": {
    "C0": {
      "ends": {"end_a": {"bore": "D", "mark": "A"}, "end_b": {"bore": "D", "mark": "B"}},
      "paths": [{"id": "main", "from": "end_a", "to": "end_b",
                 "laws": [{"kind": "kv", "kv": 8, "source": "sheet"}]}]
    }
  }
}
```

An older MitCad opens such a design and warns about the field that it does
not know. When it saves the design, the flow data are lost.

#### The block

| Key | What it is |
|---|---|
| `ends` | an object by the names of the component's [mount frames](#mount-frames): `bore`, the inside diameter, and `mark`, the maker's letter for the end. An end is never called an inlet or an outlet by its shape |
| `nodes` | names of places inside, where paths meet |
| `closed` | ends that nothing flows through |
| `positions` | what is set on the component: `id`, `default`, and a `range` of two numbers with its `unit` (`share` for 0 to 1, or `deg`), or `values`, a list of names |
| `paths` | the ways through it: `id`, `from`, `to` (an end or a node each) and `laws`, one after another. `one_way` for a check valve. `when`, a condition |
| `junctions` | the losses where paths meet in a node |
| `stores` | open surfaces and gas cushions |

Each value is a number or an expression of the design's parameters
(`"D"`, `"if(Size == 'DN20'; 6.3; 10)"`). A text is what is written, or
`{"param": "Model & ' 3'"}` for a text that an expression gives.

The units are fixed. An expression that gives a length or an angle is
converted. A number without a unit is already in the unit of the table:

| Value | Unit |
|---|---|
| diameters, lengths, radii, levels, roughness | mm |
| angles | degrees |
| flow | m³/h |
| pressure | kPa, above the air around |
| a pump's head and NPSH | m of the liquid that it was measured with |
| Kv | m³/h of water at 1 bar |
| power, speed | W, rpm |
| temperature, density, viscosity | °C, kg/m³, mm²/s |
| volume | litres |

#### Laws

A law gives the drop of **total pressure** from `from` to `to`, without the
difference of height. The laws of a path add up. A flow the other way has the
same loss, except in a path that is `one_way`.

- `pipe`: friction of a straight pipe, by `diameter`, `length` and
  `roughness`.
- `local`: a loss at one place. `of` says what it is: `bend` (`angle`,
  `radius`), `expansion`, `contraction` (`diameter_to`, and `length` for a
  cone), or another word. `zeta` is the maker's coefficient with the velocity in
  `diameter`. Leave it out when the maker gives none: a calculation then uses
  a published formula for a bend, an expansion or a contraction, and says so.
  Do not write a coefficient that you worked out yourself.
- `kv`: a valve or another part with a flow coefficient. `kv` is one number.
  A valve that can be set has `by`, the id of a position, and `points` with
  `position` and `kv`. A Kv of 0 at a position means that nothing goes through.
- `curve`: a maker's points of `flow` and `pressure`, measured with `fluid`.
  `times` repeats it: a hose's curve for one metre, `times` its metres.
- `mover`: a pump or a fan, below.

`"laws": []` is a path without a loss. `"laws": null` is a path whose loss is
not known: a calculation then says that the path is not calculated.

A **pipe** goes over its whole cut length. A **fitting** goes over the way between
the places where the ends of seated pipes stand:

```json
{"ends": {"end_a": {"bore": "D"}, "end_b": {"bore": "D"}},
 "paths": [{"id": "main", "from": "end_a", "to": "end_b", "laws": [
   {"kind": "pipe", "diameter": "D", "length": "Length", "roughness": 0.045, "source": "table"}]}]}
```

A **bend** says its angle and radius:

```json
{"ends": {"end_a": {"bore": "D"}, "end_b": {"bore": "D"}},
 "paths": [{"id": "main", "from": "end_a", "to": "end_b", "laws": [
   {"kind": "local", "of": "bend", "angle": "Angle", "radius": "R", "diameter": "D",
    "zeta": 0.6, "source": "sheet"}]}]}
```

A **tee** has a node in which its three paths meet, and a junction there. Each
of the junction's `losses` is for one leg and one way of the flow: `common` is
the end that all of the flow goes through, `to` the leg that a part of it goes
to, or `from` the leg that a part of it comes from. `share` is the leg's part of
the flow, `zeta` the coefficient with the velocity in the **common** end. It
can be negative. `branch` says which end is the branch, and `angle` is the
angle between the branch and the run:

```json
{"ends": {"end_a": {"bore": "D"}, "end_b": {"bore": "D"}, "end_c": {"bore": "D"}},
 "nodes": ["mid"],
 "paths": [{"id": "a", "from": "end_a", "to": "mid", "laws": []},
           {"id": "b", "from": "mid", "to": "end_b", "laws": []},
           {"id": "c", "from": "mid", "to": "end_c", "laws": []}],
 "junctions": [{"node": "mid", "angle": 90, "branch": "end_c", "source": "sheet", "losses": [
   {"common": "end_a", "to": "end_b", "share": [0, 0.5, 1], "zeta": [0.4, 0.02, 0]},
   {"common": "end_a", "to": "end_c", "share": [0, 0.5, 1], "zeta": [0.95, 0.9, 1.3]},
   {"common": "end_b", "from": "end_c", "share": [0, 0.5, 1], "zeta": [-1.2, 0.1, 0.9]}]}]}
```

A calculation works out a missing way by a published formula when the junction
has its `branch` and `angle`, and says so. Without them it gives no number for
that way.

A **two-way valve** has a position:

```json
{"ends": {"end_a": {"bore": "D"}, "end_b": {"bore": "D"}},
 "positions": [{"id": "opening", "unit": "share", "range": [0, 1], "default": 1}],
 "paths": [{"id": "main", "from": "end_a", "to": "end_b", "laws": [
   {"kind": "kv", "by": "opening", "points": {"position": [0, 0.5, 1], "kv": [0, 5, 10]},
    "source": "sheet"}]}]}
```

A **three-way valve** has a path from each leg to the common end, each with its own Kv
over the same position:

```json
{"ends": {"a": {"bore": "D", "mark": "A"}, "b": {"bore": "D", "mark": "B"},
          "ab": {"bore": "D", "mark": "AB"}},
 "positions": [{"id": "opening", "unit": "share", "range": [0, 1], "default": 0.5}],
 "paths": [
   {"id": "a", "from": "a", "to": "ab", "laws": [
     {"kind": "kv", "by": "opening", "points": {"position": [0, 0.5, 1], "kv": [0, 3, 6]}, "source": "sheet"}]},
   {"id": "b", "from": "b", "to": "ab", "laws": [
     {"kind": "kv", "by": "opening", "points": {"position": [0, 0.5, 1], "kv": [6, 3, 0]}, "source": "sheet"}]}]}
```

A **check valve** is `one_way`. Its `opening` is the pressure in kPa that opens it,
which adds to the loss of its laws:

```json
{"ends": {"end_a": {"bore": "D"}, "end_b": {"bore": "D"}},
 "paths": [{"id": "main", "from": "end_a", "to": "end_b", "one_way": {"opening": 2}, "laws": [
   {"kind": "kv", "kv": 12, "source": "sheet"}]}]}
```

A **pump** has the settings that a person can choose. `rise` is `head` (m) or
`pressure` (kPa). `basis` is `total` or `static`: a fan's static rise is without the
velocity pressure at its outlet. `fluid` is what the maker measured with.

```json
{"ends": {"inlet": {"bore": 25}, "outlet": {"bore": 25}},
 "paths": [{"id": "main", "from": "inlet", "to": "outlet", "laws": [
   {"kind": "mover", "rise": "head", "basis": "total",
    "fluid": {"name": "water", "temperature": 20}, "default": "2", "source": "sheet",
    "settings": [
      {"id": "1", "name": "Speed 1", "type": "fixed", "last_point": "zero_rise",
       "points": {"table": "Curves", "key": "1"}},
      {"id": "2", "name": "Speed 2", "type": "fixed", "last_point": "zero_rise",
       "points": {"flow": [0, 1.5, 3.2], "head": [6, 4.6, 0], "power": [20, 38, 45]}},
      {"id": "cp", "name": "Constant pressure", "type": "constant_pressure",
       "set": [0.5, 6], "limit": "2"}],
    "off": {"kind": "kv", "kv": 6}}]}]}
```

- `fixed`: a curve. `last_point` is `zero_rise` when the curve ends where the
  pump raises nothing, and `printed` when the maker only stops drawing there.
  `power` and `npsh` can have `null` where the maker gives none. `speed` is the
  curve's speed in rpm.
- `constant_pressure`: `set` is the range in the unit of `rise`. `limit` is the
  setting whose curve the pump cannot go above.
- `proportional_pressure`: also `at_no_flow`, the part of the set value that is
  left without a flow.
- `speed`: a speed that is set, between the two `speeds` of the law, worked out
  from the curve of `limit` by the affinity laws. That curve needs its `speed`.
- `off`: what goes through the pump when it stands. Without it, a calculation
  with a stopped pump gives no number.

A curve that rises with the flow needs `"rising": true` in its setting, so that
`library check` sees that you mean it.

A **tank** has an open surface: its `level` above the end `datum`, from the
lowest to the highest. An expansion vessel is a `gas` store with its `volume` and
the `precharge` it can be filled to:

```json
{"ends": {"outlet": {"bore": 25}},
 "stores": [{"id": "water", "at": "outlet", "kind": "open", "datum": "outlet",
             "level": [100, 1400], "default": 1000}]}
```

#### Points in a table

A curve can be in a design table: one row for each point, and a column that says
which curve the point is of. `key` picks the rows. It is a text, a number, or
`{"param": …}`. Without `key` all the rows are read.

| `Key` | `Flow_m3h` | `Head_m` | `Power_W` |
|---|---|---|---|
| 1 | 0 | 4 | 12 |
| 1 | 1 | 3 | 18 |
| 2 | 0 | 6 | 20 |

The columns are `Key`, `Flow_m3h`, `Head_m`, `Pressure_kPa`, `Power_W`,
`NPSH_m`, `Position`, `Kv`, `Share` and `Zeta`, without units. Another name of a
column is given with `columns`, `{"flow": "Q"}`. MitCad writes that when you rename a
column.

#### Sources

Each law and each junction names a `source`, one of the design's `sources` by its
id: `text` (the document and its edition), and `kind`, `date`, `page`, `url` when
you know them. A `note` beside it is free text. Take 6 to 12 points of a curve
at flows that you choose, not all of a maker's exported table. Do not copy a
maker's texts or pictures.

#### What follows what

- When you rename a mount frame, a parameter, a table or a column, MitCad
  rewrites the flow data. What they use cannot be deleted.
- A path, a junction or a store whose `when` is false is left out. So is a path to an
  end whose mount frame is suppressed in the row.
- A part that is inserted with options gives its data in its row and options. One
  inserted without options keeps the values that its design gave it, and takes the
  new ones when its design or its row changes. A copy with its features keeps the
  expressions, and the parameters and tables that they use come with it.
- The data of a component take the place of those of the components inside it.
- A mirrored component has no mount frames of its own, so it is not calculated.
- MitCad keeps a key that it does not know as it was written. In `paths`,
  `junctions` and `stores` such a key makes that part "not calculated", so that no
  wrong number comes from it.
- The ids of settings and positions are a promise, as the names of mount frames
  are: keep them the same in later versions of the library.

#### What `library check` says

It looks at the data in every row of the design's table.

- **Refused:** an end without a mount frame or a `bore`, or in no path, store or
  `closed`; a name in a path, a store or a junction that is neither an end nor a node; flows,
  shares or positions that do not rise; a pump's curve that rises without
  `rising`; a pressure that falls with the flow; a Kv of 0 without a position;
  both `kv` and `points`; a law or a junction without a source; a position or a
  mover without its default; a `limit` that is not a curve; a length where a
  plain number belongs; a table, a column or a row that is not there; a law or a
  key that MitCad does not know.
- **Warned about:** values that look like another unit. For example a Kv higher than
  the bore lets through (a Cv in gallons a minute), a flow far too fast for
  the bore (litres a minute as m³/h), a roughness in micrometres.
- **Printed:** the drop of each path at 1 m/s, or what a pump raises there. Compare
  one with the maker's sheet. A Cv of a throttling valve typed as its Kv is
  only seen here.

[The index](#the-index) says which laws a component has and whether all
of its paths are known.

#### What version 1 leaves out

Regulators and relief valves, thermostatic valves, limits of pressure and temperature,
liquid content, heat (insulation, radiators, heat exchangers), a pump's own
automatic mode, coefficients that change with the Reynolds number, crosses, tables of two
variables, and rectangular ducts. Compressed air at large differences of
pressure does not fit the laws. These come later as new kinds and keys. `version`
rises only when a key changes its meaning.

### Driver data

A component can be a loudspeaker driver or a passive radiator (mitcad#7998), an
[unfinished feature](experimental.md) that only `--experimental` shows.
Its driver data are the values of its data sheet, the faces of its cone and the
curves measured of it. A loudspeaker study reads them from the component, so
one driver has them once, however many studies and designs use it.

The commands `set_driver_data`, `edit_driver_data`, `set_driver_cone` and
`remove_driver_data` write them
([reference/linked-designs.md](../core/model-api/src/reference/linked-designs.md#driver-data-of-components)).
The design file keeps them in its top-level `loudspeakers`, with a block for each
component by its uid. The design itself, which a library's component is, is
`C0`:

```json
"loudspeakers": {
  "version": 1,
  "components": {
    "C0": {
      "kind": "driver",
      "values": {"re": 5.6, "le": 0.5, "fs": 45, "qms": 4, "qes": 0.42, "vas": 14,
                 "sd": 133, "xmax": 5, "impedance": 8, "power": 60},
      "source": "Data sheet, edition 3",
      "cone": [{"at": [0, 0, -12.4], "normal": [0, 0, 1]}]
    }
  }
}
```

| Key | What it is |
|---|---|
| `kind` | `driver` (the default) or `passive_radiator`, a cone without a motor |
| `values` | the values given, by the keys of the table below |
| `source` | where the values are from, in words |
| `cone` | places on the faces that move, each `at` (a point, mm) and `normal` (the way out of the body, length 1) in the component's own axes |
| `closed_back` | true of a driver that is closed at its back, as a dome tweeter: its values have its own chamber in them, and it does not meet the air of the box |
| `response` | the measured level: `points` of frequency (Hz), level (dB) and phase (degrees), `used_above` (the frequency from which the curve takes the model's place; without it the curve is only compared with) and `file` (its name) |
| `impedance` | the measured impedance: the same with Ω instead of dB |

| Value | Unit | What it is |
|---|---|---|
| `re` | Ω | resistance of the voice coil |
| `le` | mH | inductance of the voice coil; may be 0 |
| `bl` | N/A | force factor |
| `mms` | g | moving mass, with the air it moves |
| `cms` | mm/N | compliance of the suspension |
| `vas` | L | the volume of air as compliant as the suspension |
| `rms` | kg/s | mechanical resistance of the suspension |
| `fs` | Hz | resonance frequency in free air |
| `qms`, `qes`, `qts` | | mechanical, electrical and total Q at the resonance |
| `sd` | cm² | area of the cone |
| `xmax` | mm | the largest excursion, one way |
| `impedance` | Ω | rated impedance |
| `power` | W | rated power |
| `sensitivity` | dB | level at 1 m for 2.83 V |
| `diameter` | mm | diameter of the voice coil |

- **Units are fixed**, and the values are numbers, not expressions. They are
  the numbers of a data sheet, which no parameter of a design changes. A
  driver with several versions is a design for each.
- **Give what the data sheet gives.** The other values are worked out from them
  each time and are not written. Values that contradict each other stay as
  given, and the difference is told.
- **A passive radiator** has only `mms`, `cms`, `vas`, `rms`, `fs`, `qms`,
  `sd` and `xmax`, and no closed back.
- **The cone is given by places**, because the names of faces are not the same in a design
  that the driver is linked or copied to. The component's axes are.
- **A key that this version does not know** is kept as it is and told as not
  used. `version` rises only when a key changes its meaning.
- **Links and copies** have the block as the flow data have theirs
  ([Flow data](#flow-data)): a linked driver's data change only in its own
  design, and a copy's are its own. A mirrored driver has the values, not
  the cone.
- **An older version of MitCad** opens the design. It shows a notice of a key it
  does not know, and it leaves the driver data out when it saves the design.

### Parts

One design can make several components that share their options. A
box and its lid are one example. Others are the two halves of an
enclosure and the jaws of a clamp. The component's `parts` names them
(mitcad#2909):

```json
{"id": "case", "path": "cases/case.mitcad", "name": "Carry case",
 "parts": [{"id": "shell", "name": "Shell", "bodies": ["Shell"]},
           {"id": "lid", "name": "Lid", "bodies": ["Lid"], "mounts": ["hinge"]}]}
```

| Field | Meaning |
|---|---|
| `id` | 2 to 64 characters of `a-z`, `0-9` and `-`, once in the component |
| `name` | For people. The part's component is named after the whole and the part: `Carry case Lid` |
| `bodies` | The design's bodies that make the part, by the names the design gives them |
| `mounts` | Optional: mount frames that are the part's own, wherever they lie |

**Inserting.** Insert from Library makes one component of each part.
Each has the same row and the same options. Its **Part** list inserts
one part alone instead, and the `insert_component` command does the same
with `library.part`. A part inserted alone is placed by its own mount
frames. The bill of materials has a row of each part, and a 3MF file has
an object of each.

**The options stay shared.** Edit Options on one part changes the
options of every part inserted with it. A new version or row reaches
them all too. So one configured design stays underneath. A case
inserted twice is two cases: each keeps its own options.

**Mount frames.** Each part has its own frames:

- the frames its `mounts` names;
- then the frames on its bodies;
- a frame on no part's body (a fixed plane, a datum) goes with the
  first part.

**Copies.** A copy takes the whole design in one component, as for a
design without parts.

**Publishing.** `library add` takes `parts`: the command's field, or
`--part <id>[:<name>]=<body>[,<body>...]` of `mitcad-cli library add`.
A new design of the component keeps the parts it had. `library check`
checks them:

- Each part has an id once, a name and bodies.
- A body or a frame is in one part only.
- A Build component has no parts.
- Every body a part names is a body the design names.
- Every frame a part names is a mount frame of the design.
- A shown body in no part is a warning: the parts are inserted without
  it. One part only is a warning too.

### Components that move

A library design can be made of components joined by joints: a box
whose lid turns on a hinge, a folding stand, a clamp. Its parts keep
their components and joints when they are inserted, so that they open
and close in the design:

- **Linked** (the default), the part brings its components and joints,
  read only. Make its occurrence Flexible (the Browser row's Flexible).
  Then Drive Joint, a drag and Animate Joint move it for that occurrence
  alone. The joint's limits hold: a value past them is refused.
- **As a copy**, the design comes with its history, components and
  joints included. Its joints are the copy's own and drive as any
  assembled component's do.
- A new version (Components in This Design › Update) and a design read
  again when it opens update the part in place. The joints stay the
  same joints, and a flexible occurrence keeps its values within the new
  limits.
- Only a design with at least one joint keeps its components. A design
  without joints comes in as one component with its bodies, as before.
- **With options** (Insert Component's options, or values bound to this
  design's parameters), the part keeps its components and joints too. It
  is read in those options: a limit an option sets (a lid that opens as
  far as the option Open) is the limit there. Edit Options, a change of
  a parameter the options use and a new version read it again in place.
  The joints stay the same joints.
- **A design of several parts** (see *Parts*) is inserted as a component
  per part. A joint of the design between two of its parts (the lid's
  hinge on the shell) joins the two parts in your design. It is a joint
  of your design, named as the design names it, with its limits, so
  Drive Joint moves the parts within them. Its origins follow the parts'
  options. A part inserted alone has nothing to join.

To make such a design, give each part a component of its own. Join the
parts with Joint and give the joint its limits (a hinge from 0° to
90°). Ground the part that stays. A generator makes the same design with
commands in a script (`mitcad-cli run`): `create_component` for each
part, its features while it is active, `ground_occurrence` and
`add_joint` with its `limits`
([commands](../core/model-api/src/reference/assemblies.md#joints-in-library-designs),
[with options and parts](../core/model-api/src/reference/assemblies.md#joints-of-library-designs-with-options)).
To let an option set a limit, give the limit as the parameter's name
(`"max": "Open"`).

### Piping components

A pipe, a fitting or a flange that the Build tab's Piping tool places
(mitcad#7161) has two things: its design says of each end how it is joined,
and the manifest says what the component is.

**The ends.** Each end of the component is a mount frame
([Mount frames](#mount-frames)) with a `port`. The frame lies at the end with
its z out of the component: at a pipe's cut end, at the rim of a socket, on a
flange's sealing face. On a flange its x axis lies midway between two bolt
holes.

```json
{"type": "joint_origin", "geometry": "F5",
 "mount": {"name": "end_a", "kind": "hole",
           "port": {"joint": "press", "side": "inside", "size": "Size",
                    "diameter": "D", "depth": "Depth"}}}
```

| Field of `port` | Value |
|---|---|
| `joint` | `thread`, `press`, `butt_weld`, `socket_weld`, `flange`, `solder`, `compression`, `push_fit`, `glue` or `groove` |
| `side` | `outside` for an end that goes into the other, `inside` for one that takes it. None for a butt weld and a flange. An outside end is on a `shaft` or a `face` frame, an inside one on a `hole` or a `face` frame, the others on a `face` frame |
| `size` | The size as the library writes it (`DN 25`, `22`, `1`) |
| `diameter` | The outside diameter of the pipe that the end is, or is for. A thread's and a flange's may be left out |
| `wall` | The wall of a welded end |
| `depth` | How far the pipe goes into a socket, required on an inside end; on an outside end the longest that it can go in. Not for a thread |
| `gap` | A butt weld's root gap, or the thickness of a flange's gasket: the joint's own unless another is given |
| `class` | A flange's pressure class (`PN 16`, `Class 150`) |
| `standard` | The standard that the end is made to (`EN 1092-1`) |
| `bolts` | A flange's bolt circle: `count`, `circle` (its diameter), `size` (`M16`), `hole` (the holes' diameter) and `thickness` (from the sealing face to the face that the bolt's head or the nut bears on) |

Each value is a number, a text, or a parameter or an expression of the
design, so every row has its own. A threaded end also has the frame's
`thread` ([Threaded ends](#mount-frames)); the `port` does not repeat it. The
frames stay with the component in the design, so a pipe line goes on from it
without the library.

**The block.** `piping` in the manifest says what the component is:

```json
{"id": "elbow-90", "path": "press/elbow-90.mitcad", "name": "Press elbow 90°",
 "piping": {"shape": "elbow_90",
            "material": {"option": "Grade", "values": {"1.4404": "Stainless steel", "E195": "Steel"}},
            "ends": [{"name": "end_a", "joint": "press", "side": "inside"},
                     {"name": "end_b", "joint": "press", "side": "inside"}]}}
```

- `shape`: `pipe`, `elbow_90`, `elbow_45`, `tee`, `cross`, `reducer`,
  `coupling`, `nipple`, `union`, `cap`, `flange` or `gasket`. A gasket is
  placed with a flange and is not in the panel; its ends are of the joint
  `flange`, their `gap` is its thickness.
- `material`: the name that the panel lists the component under (`Stainless
  steel`, `Steel`, `Malleable iron`, `Cast iron`, `Brass`, `Bronze`,
  `Copper`, `Aluminum`, `PVC`, `Polypropylene`, `Polyethylene`, or another).
- One design can have several shapes or materials: `option` names the
  option that it follows and `values` gives the shape or the material of
  each of the option's values.
- `length`, for a pipe: the `parameter` that sets its length, an option of
  the design, and the shortest and longest length (`"min": "50 mm"`,
  `"max": "6 m"`).
- `ends`: every pipe end of the design with its `joint` and `side`. When an
  option that the rows leave open changes how the ends join (a pipe with
  threads at both ends, at one end or at none), list them as they are in one
  of its choices, best the one that the design is saved with. Piping takes the
  joints of each choice from the design.

A component's `rows` give the standards and suppliers of its sizes
([Standards and suppliers of rows](#standards-and-suppliers-of-rows)), which
the panel's **Standard** and **Supplier** filter by. A component with a
`build` block or `parts` has no `piping`.

**The options.** Each row of the design's table is a size, in each of the
listed values of the options that the rows leave open (an `open` option of a
closed table: a material, the form of a flange's face) as far as the design's
rules allow them. The panel asks for the options in the order of the table, so
write them in the order in which they decide: the size, the wall, the ends,
the material. It does not ask for one that follows from the others.

`library check` checks the block and compares it with the design in each of
its sizes: the ends are the design's pipe ends, the shape has as many ends as
it should, the options that it names are the design's and all their values are
listed. The block's joints and sides are, all together, those of one choice of
the open options, and every row that has that choice has them there. An option
that the rows give cannot change a joint: leave it open, or make a component
of each. `library index` keeps the ends of every size in the index.

An index written before MitCad kept the values of the open options
(mitcad#7429) has the rows alone, with those options as the design is saved.
`library check` says that it does not match. The library works all the same:
once it is on the computer, Piping reads such a design itself and offers every
choice (`library index` spares that). A library that MitCad Cloud only offers
has no design on the computer, so Piping shows its rows with the saved options;
its other choices are there when the library is. A library without this data is
as before.

A design has at most 5000 sizes, its rows times the values of its open options:
`library check` refuses more. Of such a component in a library that is on the
computer already, Piping offers the rows with the saved options.

**In the Community library.** Piping lists the components of a library that
is not on the computer when MitCad Cloud lets the account download it, and
gets the library when one of them is placed. It finds these libraries by the
curated group **Piping** at the top: a library whose components are there,
or in a group below it. It reads the library's manifest and index only, so a
library published without an index is not listed before it is on the
computer. A version that needs a newer MitCad is not listed; Piping has the
components of the newest version that this MitCad can use.

#### Bolts, nuts and washers

The bolts, nuts and washers of a flange pair come from any library on the
computer. MitCad takes a component for one of them by its `standard`, or by
the `standards` of its rows, not by its id or name:

| What | Standards |
|---|---|
| Bolt | ISO 4014, ISO 4017, ISO 8676, ISO 8765, DIN 931, DIN 933, DIN 960, DIN 961, ASME B18.2.1 |
| Nut | ISO 4032, ISO 4033, ISO 8673, ISO 8674, DIN 934, ASME B18.2.2 |
| Washer | ISO 7089, ISO 7090, ISO 7091, DIN 125, DIN 126, ASME B18.21.1, ASME B18.22.1 |

The thread and the length of a row are values of its options, whatever the
options are called: the thread as `M16`, `M16x1.5`, `1/2-13 UNC` or `1 1/8-8
UN` (a washer's size also as `7/8`), the length as `60`, `60 mm` or `2 1/4 in`;
or both in one, as `M16x60` and `1/2-13 UNC x 2 1/4 in`. The component has a
mount frame at the face that bears on the flange.

### Build components

A component with a `build` block is placed by the Build tab.
It is a slot profile, a connector, a nut, a panel or a linear part. The
design stays an ordinary design. The `build` block says how MitCad cuts the
component, where it mounts and what it fits. `library check` checks its
rules. Example:

```json
{"id": "p30x30-b8", "path": "profiles/p30x30-b8.mitcad", "name": "Profile 30x30 B-type slot 8",
 "category": "profiles", "supplier": "Motedis", "part_number": "P30_N8_B",
 "supplier_url": "https://www.motedis.com/en/Profile-30x30-B-Type-Slot-8",
 "designation": "Profile 30x30 B8 L={L}",
 "build": {
   "role": "profile",
   "system": {"type": "B", "slot": 8, "grid": 30},
   "length": {"parameter": "L", "min": "10 mm", "max": "6000 mm", "stock": ["6000 mm"]},
   "section": {"width": "30 mm", "height": "30 mm"},
   "slot": {"depth": "9 mm", "opening": "8.2 mm", "inner_width": "16.5 mm"},
   "mass_per_metre": "0.9 kg",
   "frames": [
     {"name": "end_a", "kind": "end"}, {"name": "end_b", "kind": "end"},
     {"name": "core", "kind": "bore", "diameter": "6.8 mm"},
     {"name": "slot_x+_1", "kind": "slot"}, {"name": "slot_x-_1", "kind": "slot"},
     {"name": "slot_y+_1", "kind": "slot"}, {"name": "slot_y-_1", "kind": "slot"}]}}
```

A value is a number (mm, kg) or a text with a unit: `"9 mm"`, `"6 m"`,
`"0.9 kg"`, `"900 g"`. MitCad keeps unknown fields and ignores them.

The fields of the block:

- `role`: `profile`, `connector`, `fastener`, `panel`, `linear` or
  `cap`. Every role but `fastener` has `frames`.
- **Caps and end caps** (mitcad#2243): a `cap` is a library part that
  fits a slot system's profile end (a plastic cover cap); Build places it
  on the end with Profile, its `end` frame on the profile's end frame, and
  it is listed with its supplier and part number. For a slot profile such
  a cap is the first offer. Build's **End Cap** makes a plate instead,
  with no library part: the outer section of any profile or tube cut to
  length (a steel tube, a bar, an angle; a slot profile too), a component
  of role `end_cap` that is no library's
  ([End caps](../core/model-api/src/reference/build.md#end-caps)). A library
  needs nothing for it but the profile's `end_a` and `end_b` frames; the
  plate takes its outline from the profile's geometry.
- `system`: `type` (`I` or `B`), `slot` (the slot width in mm: 5, 6, 8,
  10) and `grid` (the series: 20, 30, 40, 45 and others). A profile with
  slot frames has `system`. A profile without slots (a steel tube,
  mitcad#873) has no `system` and no `slot`. A connector, a nut or a cap lists the systems that it fits
  in `systems`. `systems` is an array of the same objects. A system
  without `grid` fits every series of its type and slot.
- `length`: for cut-to-length components (profiles, rails, shafts, screws,
  racks, cut plates). `parameter` is the design's user parameter that
  sets the length. `min` and `max` are its limits. `stock` lists the
  stock lengths that the component is sold in. `default` (optional) is the
  length that the design has. A profile has `length`.
- **The length as an option** (mitcad#1950): `make-profile-library.py`
  makes `parameter` an option of an open configuration table, its `min`
  and `max` the parameter's limits, so that Insert from Library and
  Derived Component offer the length (`length_table`). Each `stock`
  length is a row that sets the length, named by it (`1980 mm`), unless a
  row of the group file sets it already; a component without rows also
  gets a row of its design's length when that is no stock length, as its
  default, so that it is inserted at that length as before. A tube of a
  typed size has the length after its size and wall. Rows that set only
  the length (a rail's `Stock` rows, `"values": {"L": "600 mm"}`) are its
  rows of lengths, with their part numbers; every such row sets the
  length. Rows that each set one other size (a panel's width `W`) make
  that size an option too, limited to the rows' values by a rule (a
  designation names it `{W}`). Rows that set several other sizes (a
  timber board's or a steel tube's `sizes`) stay a closed table chosen by
  its rows, with the length an **open option** beside them
  (`"open": ["L"]`, [reference/parameters.md](../core/model-api/src/reference/parameters.md#open-options-of-a-closed-table)):
  the rows leave it out, and the pickers offer the `stock` lengths, which
  cannot be such rows, from `build.length`. BUILD gives a component its
  length itself: its component picker leaves the length out of the
  options and makes no tiles of the rows that set only the length, unless
  a row has its own part number. Test: `cli.profile-length-options`.
  A library version written before its parts cut to length had the
  option (the parts library 2.11.0 and older) is read with it all the
  same (mitcad#4462): MitCad makes `parameter` an option of the design's
  table when the table neither has it nor sets it in its rows, with `min`
  and `max` as its limits, so Insert from Library and Derived Component
  offer the length at any version
  ([reference/linked-designs.md](../core/model-api/src/reference/linked-designs.md#parts-cut-to-length)).
  A design with components joined by joints that is cut to length (a
  piano hinge, a rail with its carriage) is read the same way when it is
  linked with its components and options (mitcad#5168): its insert, Edit
  Options and another version offer the length too. The parts library
  has no such design up to 2.13.0; a library of your own may.
- `length.pitch`: for rails and racks,
  `{"distance": "60 mm", "first": "20 mm"}`. It is the hole spacing,
  kept from end A. The design's holes are a pattern that starts at
  `first` and repeats at `distance`, with as many holes as fit the
  length.
- Profiles have `section` (the outer size), `slot` (the depth from the
  face, the opening and the inner width) and `mass_per_metre`. MitCad
  uses `slot` to size panels and to fit nuts.
- `material` (mitcad#3660): what the placed part is made of. A block with
  a `density` alone (kg/m³) is the built-in material of that density: an
  aluminium slot profile's `{"density": 2700}` is Aluminum, a steel
  tube's `{"density": 7850}` Steel. `make-profile-library.py` gives every
  profile one (its `density`, else aluminium's), and the aluminium plates,
  brackets, bars and collars get it in their group file; a part sold in
  aluminium and steel has it in each `Material` row's `build`. A part
  without a `material` gets none from its library. In MitCad's parts
  library (mitcad#3675) the laser-cut plates of a plain LP number are
  aluminium (the supplier's AlMg3) and those of an SB number steel (the
  default Steel where the block names no material); a
  lead screw nut in an aluminium housing is of its housing, its main
  body; the stainless tube is the built-in Stainless Steel
  (`{"density": 8000}`), while its rows' mass per metre stays at its
  standard's 7970 kg/m³. A part without a build block carries no
  material; its group file says why in `no_material`.
- `area_parameter` (optional; mitcad#1328): a section of a typed size,
  whose design's sizes are options that any value within their limits
  can take. It names the design's parameter whose value is the section's
  area in mm². The cut list's mass is that area in the part's combination
  times `material.density` and the length, in place of
  `mass_per_metre`. Each typed size is a row and a stock entry of its
  own in the cut list.
- **Text options** (mitcad#6280): a profile's configuration options can
  be texts (Size `HEB 200`, Material `Steel S355J2`), and `designation`
  names them (`{Size} EN 10365, {Material}, L={L}`). Bind the body's
  material to the option in the design
  ([Bindings](configurations.md#bindings-appearance-material-suppression-visibility)),
  or give each row its `material` in the block's `rows`: the placed
  part's material follows the option. The block and the part number are
  those of the row whose values the options have. Parts of other texts
  are rows and stock entries of their own in the cut list
  ([Text options of a placed part](../core/model-api/src/reference/build.md#text-options-of-a-placed-part)).
- `frames` names the design's **mount frames**. Each frame is a
  `joint_origin` feature of the design, named `mount:<name>`
  (`mount:slot_x+_1`), or one with a `mount` of that name
  ([Mount frames](#mount-frames)). A frame is where another component mates.
  Its x axis goes along the slot or the rail. Its z axis points as the
  rules below give. `name` can have letters, digits, `_`, `-`, `+` and
  `.`. `kind` is one of `end`, `slot`, `bore`, `face`, `rail`, `shaft`,
  `hole`, `tongue` and `groove`. `tongue` and `groove` are a profiled
  board's edges ([Timber components](#timber-components)). `accepts` (optional)
  lists the roles that can mate there
  (`["connector", "panel", "linear"]`). By default, everything that
  fits the system can mate there. `diameter` (optional) is a bore's or
  a hole's diameter.
- Caps have `section` (`width`, `height`). It is the same as their
  profile's section.
- Nuts (role `fastener`) list `systems` without `grid`. A nut fits every
  series of its slot. A nut has one `slot` frame.

**The direction of a frame's z axis.** Two frames that mate face each
other. Their z axes are opposite. Thus every joint that Build makes
between them is flipped
([Joints Build makes](../core/model-api/src/reference/build.md#placement)).

- These frames point out of their component, towards the component that mates
  there:
  - A profile's `end_a`, `end_b` and slot frames
  - A bracket's or a plate's `face` frames
  - A cap's `end` frame
  - A carriage's `rail` frame
  - A rail's `rail` frame
- A component that sits inside a slot points into the profile. Examples: a
  nut, an inner bracket, a slot-insert arm of a connector. Its frame is
  opposite the slot frame that it mates with, as a bracket's face frame
  is.
- A `bore` or `shaft` frame lies on its axis. A profile's `core` points
  out of end A. A bearing's or a nut's bore points along the axis about
  which the component turns or slides.

**Profile designs** obey one layout. Thus MitCad places and cuts every
profile the same way:

- The cross-section's sketch lies on the XY plane. The profile's centre
  is at the origin.
- One extrusion of `L` along +Z makes the body. End A is at z = 0. End B
  is at z = L.
- Slot frames sit on the face, at the slot's centre line, at z = 0.
  Their names are `slot_<side>_<n>`. `side` is the outward direction
  (`x+`, `x-`, `y+`, `y-`). `n` counts the slots of that side from the
  side's lower coordinate. A square profile has 1. The long sides of a
  30x60 have 1 and 2. A closed side has no frame. MitCad works out the
  middle of a side with two or more slots from these frames itself
  (`side_x+`, midway between the side's first and last slot,
  mitcad#2002): a profile placed on it stands centred across the side.
  A library does not list it.
- `end_a` points along −Z at the origin. `end_b` points along +Z at
  z = L. Both have x along +X.
- `core` is the central bore's axis at z = 0. It points out of end A, as
  `end_a` does.
- A profile without a central bore names its bores `core_1`, `core_2`
  and so on. A 40x80 has two. MitCad counts them from the lower y, then
  from the lower x. Beside a central bore, the other bores of its size are
  named the same way: a 20x60 has `core`, `core_1` and `core_2`.
- `end_b` follows the length. Its joint origin lies on a construction
  plane offset from XY by `L`. `end_a` is XY turned over. The slot frames
  are fixed planes at z = 0.

**Connectors** add a `connector` block:

```json
"connector": {
  "junctions": ["L", "T"],
  "space": "inner_corner",
  "mates": [{"frame": "mount_a", "to": "slot"}, {"frame": "mount_b", "to": "slot"}],
  "fasteners": [{"frame": "mount_a", "nut": {"library": "mitcad-parts", "component": "tnut-b8", "config": "M6"},
                 "screw": {"library": "mitcad-parts", "component": "iso4762", "config": "M6x12"}}],
  "machining": [{"on": "b", "frame": "end", "hole": {"diameter": "6.8 mm", "depth": "15 mm", "thread": "M8"}}]}
```

- `junctions`: where the connector can go. `L` is a corner. `T` is an
  end on a side. `cross`, `inline` (end to end on one axis) and
  `surface` (on a face, for panels' clamps and plates) are the others.
- `space`: `inner_corner` (inside the angle of an L or a T), `outer` (on
  the outside faces), `end` (in the profile's end, as an automatic
  connector) or `through` (through both profiles, as a cube connector's
  arms).
- `mates`: which of the connector's frames mate with which frame kind of
  the two profiles. Profile `a` is the one whose end meets. Profile `b`
  is the other.
- `fasteners`: the nut and the screw that each mate brings, and
  optionally a `washer`. They are library references. A configuration
  row is given by its name.
- `fasteners[].frames` (mitcad#3653): the **hole frames** of the entry's
  face (`frame`). A hole frame has kind `hole`. It lies at a through
  hole's centre on the face, its z as the face frame's (into the
  profile) and its x along an elongated hole. It has the hole's
  `diameter` and, for an elongated hole, its `length`, along which Build
  moves a fastener whose head would touch another. Build puts the
  entry's nut, screw and washer into each hole frame that lies over a
  slot. A hole over no slot stays empty: over an end, over a closed
  side, or a mounting plate's holes for a device. An entry without
  `frames` puts its hardware on the face frame's origin, in the middle
  of the face. A connector on a profile's end (a cube connector) keeps
  it that way: its screw goes into the end's bore.
- `machining`: what the connector must have cut into a profile. `on` is
  `a` or `b`. `frame` is its `end` or `slot` frame. The cut is a hole
  with `diameter`, `depth` and an optional `thread`.
- `envelope` (optional): `{"x", "y", "z"}`, the room that an
  `inner_corner` connector takes. A junction whose inner corner is
  smaller does not take the connector.

`library_build_candidates`
([reference/linked-designs.md](../core/model-api/src/reference/linked-designs.md#library-commands))
offers connectors to a junction. A connector is offered when:

- Its `junctions` hold the junction's kind.
- Its `systems` fit both profiles' systems.
- Its `envelope` fits the junction's free room.

A connector that fails one of these conditions comes apart as
`refused`. Each refused entry is `{"id", "name", "library", "reason"}`.
Connector's picker leaves it out. Two kinds of connector come first: a connector
that names the profiles' series, and a connector made for one kind of
junction only.

A connector's hole may also have `kind`, `from_end`, `past_core` and
`through`, as a connection's.

#### Connections

A **connection** (mitcad#7472) is a way of joining a profile's end to
another profile's slot: the parts, and every hole both profiles need. It
is an entry of the manifest's `connections`, beside `components`. A
connector component is a connection as it is, and stays in `components`.

```json
"connections": [
  {"id": "standard-i5", "name": "Standard connector, slot 5",
   "description": "A plate in the slot, held by a screw in the other profile's core; it does not turn.",
   "preview": "previews/connection-standard-i5.png",
   "systems": [{"type": "I", "slot": 5, "grid": 20}], "junctions": ["L", "T"], "space": "end",
   "part": {"library": "mitcad-parts", "component": "standard-connector20-i5"},
   "frame": "seat", "along": "mount_b",
   "screws": [{"screw": {"library": "mitcad-parts", "component": "iso7380-1", "config": "M5x12"},
               "seat": "lip", "under": "1 mm"}],
   "machining": [
     {"on": "a", "frame": "end", "hole": {"diameter": "4.2 mm", "depth": "15 mm", "thread": "M5"}},
     {"on": "b", "frame": "slot", "hole": {"diameter": "4.5 mm", "through": true}}],
   "supplier": "Motedis", "supplier_url": "https://…",
   "source": "The supplier's drawing of the connection …"}]
```

Profile `a` is the one whose end meets, `b` the one with the slot. A
connection is made at every core bore of a's end that lies on a slot of b.

| Field | |
|---|---|
| `id`, `name` | Required. The id is no component's |
| `description`, `preview` | For the picker. The preview is a PNG of two profiles joined by the connection |
| `systems` | Required: the slot systems it fits, as a connector's. **Both** profiles must be of one |
| `only`, `not` | Component ids of the library's profiles: the only ones it fits, and those it does not, for exceptions to `systems` |
| `junctions`, `space` | As a connector's |
| `part` | The connector's body, a library reference. Left out for a screw alone |
| `frame` | The body's mount frame it is held by: its origin lies on the core's axis, where the body bears |
| `along` | The body's mount frame whose z goes into b's slot and whose x lies along the slot |
| `bears_on` | What `frame` lies on: `lip` (the inside of the slot's lips, the default) or `end` (a's end) |
| `screws` | The screws on the core's axis, each a library reference (another library's too). `config` names the row that is taken when it is long enough and not too long; else the longest row of its size that is. `seat`: `lip` (the head inside b's near slot) or `far` (the head on the floor of the far side's slot). `under`: what lies between the seat and the head's underside, a plate |
| `machining` | The holes, below |
| `mountable` | `true`: the supplier also sells the connector mounted in the profile |
| `supplier`, `supplier_url` | Who sells it |
| `source` | Required: where its sizes come from. A size that no source gives is left out, and so is a connection that needs it |

A hole of `machining` is `{"on", "frame", "hole"}`:

- `on: "a"`, `frame: "end"`: into the end, on the core's axis.
- `on: "a"`, `frame: "side"`: across the profile through the core's axis,
  `turn` `along` b (the default) or `across` it. Its distance from the
  end is `hole.from_end`, or `from_seat`: the distance from where the body
  bears, so that it follows the thickness of b's slot lips. Where cores lie
  on one line across the profile, each hole goes in from the side nearer its
  core.
- `on: "b"`, `frame: "slot"`: through b from the side that a meets, on
  the screw's axis.
- `on: "b"`, `frame: "far"`: into b from its far side, on the same axis.

The `hole` has `diameter`, and:

- `depth`, or `through: true`; a hole across a may have `past_core`
  instead: how far it goes past the core's axis, whatever the profile's
  width.
- `thread` (`M5`), with `diameter` the hole that is tapped. The profile's
  core bore, by the `diameter` its frame lists, must be within 0.35 mm of
  it. A bore drawn as wide as this hole or wider is not drilled: the thread
  goes on its wall.
- `kind`: `{"type": "counterbore", "diameter", "depth"}` (the depth of the
  slot when `depth` is left out), or `{"type": "countersink", "diameter",
  "angle"}`.

`library check` refuses a field that the format does not have, a missing
source, a system, junction, frame or profile that does not exist, a part
or row that the library does not have, and a hole without its sizes. It
warns of a connection that fits no profile of the library, or has no
preview. `library_build_candidates` offers a junction's connections, and
the near fits with the reason in words.

**Machining codes.** A supplier sells a profile cut and machined, each
end by a code. The profile's `build` block lists them, and the cut list
names the code of each end:

```json
"machining_codes": [
  {"code": "M6", "name": "Thread M6 in the core", "holes": [{"at": "end", "thread": "M6"}]},
  {"code": "D5,5V", "name": "Access hole 5.5 mm, vertical",
   "holes": [{"at": "side", "diameter": "5.5 mm", "through": true, "from_end": "10 mm", "axis": "y"}]},
  {"code": "D9 SSV mounted", "holes": [{"at": "side", "diameter": "9 mm", "from_end": "8.5 mm"}],
   "mounted": true}]
```

A code stands for an end whose holes are its `holes`: `at` (`end` or
`side`), `diameter`, `thread`, `kind` (`counterbore`, `countersink`; left
out: simple), `through`, `from_end` (a side hole needs it) and `axis`:
the axis of the section that a side hole runs along, `x` or `y`. The code
with the most of the end's holes is taken; the holes it does not have are
listed as the user's own work. A code is never taken for holes that are
only near it. Without an `axis` the code is for a hole either way; the two
ends of one piece then take it only for holes that run the same way.
`mounted`: the connector comes in the end, of the connection that
`connection` names (any when left out). The slot's `lip`
(`"slot": {…, "lip": "1.8 mm"}`) is the thickness of its lips; MitCad
measures the profile when it is left out.

**Panels** add a `panel` block:

- `mount`: `slot` (in the slots of the frame around the panel) or
  `surface` (on the faces, held by clamps).
- `thickness`: a value, or the parameter that sets it.
- `width` and `height`: the parameters that size the panel. A fixed
  width is a configuration row's value and not a parameter. For
  example, a sheet is sold in widths.
- `clearance`: the room left in the slot's depth. The default is
  0.5 mm.
- `clamp`: a library reference to the clamp that a surface panel uses.

**Linear parts** add a `linear` block:

- `kind`: `rail`, `carriage`, `shaft`, `bearing`, `screw`, `nut`,
  `pulley`, `gear`, `rack`, `belt` or `plate`.
- `mate`: for a component that moves on another component,
  `{"frame": "rail", "on": "rail", "joint": "slider", "axis": "x"}`.
  `joint` and `axis` are the joint kind and its axis, as
  [joints](../core/model-api/src/reference/assemblies.md#kinds-and-frames) have
  them.
- `size` (a text or a number): what components that go together share.
  Examples:
  - A carriage and its rail (`HGW15`)
  - A bearing and its shaft (`8 mm`)
  - A lead screw nut and its spindle (`Tr8x1.5`)
  - A pulley and its belt (`GT2`)

  Two sizes are the same when both are lengths of the same value (`8`,
  `"8 mm"`). Otherwise two sizes are the same when they are the same
  text, without case.
- Drive data: `lead` and `pitch` for screws (lengths), `module` (a
  length) and `teeth` (a count) for gears, racks and pulleys.

Rules for linear parts:

- A component whose `mate.on` is `slot` (a slider, a motor plate) goes on a
  profile's side, as a profile does. It goes on the slot of the side
  that you click, at the click's snaps.
- A lead screw nut mates with a `cylindrical` joint for now. It slides
  and turns on its spindle.
- A rack is a solid of its length, not a cut-to-length component. Its teeth
  cannot be made from an end section.

`library_build_candidates` and `library_search` take a picker's `kind`
and `size`. A carriage for a rail is
`{"role": "linear", "kind": "carriage", "size": "HGW15"}`. A part of
another size comes apart with the reason. A component without a size fits
any size.

**What `library check` checks.** `library check` checks the rules above.
In the design, it makes sure that:

- The parameters that the block names (`length.parameter`, a panel's
  `thickness`, `width` and `height`) are user parameters.
- Every listed frame is a `mount:<name>` joint origin. An unlisted joint
  origin is a warning.
- The rows' own `supplier_url` values are https addresses.
- A profile obeys the layout:
  - An extrusion by its length along +Z of a section on XY
  - `end_a`, `end_b` and the slot frames where the layout puts them
  - `end_b` on a plane parallel to XY, offset by the length
- A profile's slot frames lie on slots (mitcad#3656). The section is
  read from the extrusion's sketch. A slot frame on a side of the section
  lies on an opening of the outline that holds a slot of the profile's
  system, measured as the generator's automatic frames are. A frame on a
  narrower or shallower groove, or on a closed part of a side, is an
  error. An opening that holds a slot and has no slot frame is a
  warning. A section without openings on its sides, or with curves that
  the check does not read (ellipses, conics, splines through points), is
  not checked.

A library reference must name a component (and row) of the library
itself, or of a fetched library. A reference to a library that is not
fetched is a warning.

A slot connector's hole frames (mitcad#3653):

- Each frame that `fasteners[].frames` names is a frame of kind `hole`
  that the part lists.
- A fastener entry of a face on a slot without hole frames is a
  warning.
- In the application and in `mitcad-cli library check`, each hole frame
  lies on a hole of the design, within 0.5 mm of the hole's centre. A
  frame off its hole, or on material, is an error. The hole is measured
  every half millimetre behind the face, up to 20 mm (as far as
  `connector_holes.py` reads loops), until the opening widens past it.
  Its centre is where it is narrowest across and, of those depths, the
  shortest (mitcad#3734): a bore behind a deep recess on the face, or an
  elongated hole whose end slopes into the bracket's corner, is
  measured at its bore, as `connector_holes.py` takes its narrowest
  loop.

**Not expressible yet.** These components are in the library in the nearest
form:

- A profile with a different system on one side. Example: a 30x45
  B-type slot 8 with one slot-10 side. `system` is one for the whole
  profile.
- A junction of three profiles at a corner (a cube connector 3D, a
  corner connector 3D). Junctions are of two profiles, so these
  connectors list `L`.
- Slot frames on angled faces (the 45° sides of an R40/80). The layout
  names the `x+`, `x-`, `y+` and `y-` sides only. Automatic frames find
  only those.

### Timber components

Timber construction uses Build components of its own:

- Members: sawn, planed and dimensioned timber
- Wood screws and nails
- Brackets, joist hangers and post bases, fitted by the members'
  sections
- Sheets laid on a member's face

None of them has a slot system. The slot path does not offer them. The
pickers list them only where timber is asked for (refer to **Pickers**
below). How the Build tab places and lists them is in
[reference/build.md](../core/model-api/src/reference/build.md#build-timber-construction).

```json
{"id": "timber-dimensioned", "path": "dimensioned-timber/timber-dimensioned.mitcad", "name": "Dimensioned timber",
 "category": "dimensioned-timber", "license": "MIT", "designation": "Dimensioned timber {Thickness}x{Width} L={L}",
 "build": {
   "role": "profile", "kind": "timber",
   "material": {"species": "spruce", "finish": "dimensioned", "grade": "", "density": 450, "moisture": 20},
   "availability": "standard",
   "section": {"width": "98 mm", "height": "48 mm"}, "nominal": {"width": "98 mm", "height": "48 mm"},
   "tolerance": {"thickness": [-1.0, 1.0], "width": [-1.0, 1.0]},
   "length": {"parameter": "L", "min": 100, "max": 6000, "default": 3000,
              "stock": [2700, 3000, 3300, 3600, 3900, 4200, 4500, 4800, 5100, 5400]},
   "frames": [{"name": "end_a", "kind": "end"}, {"name": "end_b", "kind": "end"},
              {"name": "face_xp", "kind": "face"}, {"name": "face_xn", "kind": "face"},
              {"name": "face_yp", "kind": "face"}, {"name": "face_yn", "kind": "face"}],
   "rows": {"48x98": {"section": {"width": "98 mm", "height": "48 mm"}, "availability": "standard", "...": "..."},
            "48x248": {"section": {"width": "248 mm", "height": "48 mm"},
                       "nominal": {"width": "248 mm", "height": "48 mm"},
                       "availability": "less common", "material": {"species": "spruce", "density": 450},
                       "tolerance": {"thickness": [-1.0, 1.0], "width": [-1.5, 1.5]}}}}}
```

**Configuration rows' own blocks.** A component sold in sizes of different
data gives each row a block of its own in `build.rows`:
`{"<row name>": {a partial build block}}`. For example, a timber
family's sizes differ in section, species and availability. A wood
screw's sizes differ in length. A reader of a row merges its block over
the component's block: objects key by key, other values (numbers, texts,
lists) replaced. The component's own fields are those of its default row.
Thus a reader that knows nothing of rows sees a whole component.

`library check` makes sure that every key names a configuration row of
the design. It checks the rows' fields as the component's.

**Values.** A length or a mass is given as elsewhere in the block. A
`density` is in kg/m³ (a number, or a text with the unit `kg/m3`). A
`moisture` is in %.

**A member** (`role: "profile"`, `kind: "timber"`) has the layout of a
profile ([Build components](#build-components)):

- The section lies on XY, centred at the origin. Its width W goes along
  X. Its thickness T goes along Y. The extrusion by `L` goes along +Z.
- `section` `{width, height}` is the actual size (W, T). `nominal` is
  the nominal size, at 20 % moisture. A re-sawn size is 2 mm narrower
  than its nominal width. Lumber sold by a nominal size in inches
  (mitcad#3210) adds the `name` it is sold by to its `nominal`:
  `{"width": "101.6 mm", "height": "50.8 mm", "name": "2x4"}` for a 2x4,
  whose `section` is the dressed 88.9 x 38.1 mm. The cut list shows that
  name as the nominal section.
- `material`: `species` (`spruce`, `pine` and others), `finish` (`sawn`,
  `planed`, `dimensioned`), `grade` (`""` by default, `C24` and others),
  `density` and `moisture`.
- `availability`: `standard` or `less common`. The picker lists the
  standard sizes first.
- `tolerance` `{thickness, width}`: each `[minus, plus]` in mm.
- `length`: as a profile's. Its `stock` lists the lengths sold.
- Frames: `end_a`, `end_b`, and a `face` frame on each side: `face_xp`,
  `face_xn`, `face_yp`, `face_yn` (the side that faces +X, −X, +Y, −Y).
  A face frame is at z = 0 on the side's centre line. Its z points out
  of the side. Its x goes along +Z, as a profile's slot frames. The face
  frames follow the width and the thickness of the row.
- A member has no `system`, no `slot`, no slot frames and no
  `mass_per_metre`. Its mass is the density times the volume.
- A placed member is made of its `material` (mitcad#1817), as it shows
  its design's appearance: the species with the row's density becomes a
  material of the design (`Spruce`, 450 kg/m³ as 0.45 g/cm³, of the
  class Wood; `Pine`, 520 kg/m³, for a pine row), which Physical
  Properties, the computed properties, the cut list and the parts list
  all use. A sheet's or a connector's `material` names its `product`
  (`Plywood - spruce`, `Steel, galvanised`); a block with a density only
  is the built-in material of that density, if one has it. A material the
  component's design gives its bodies itself comes first. A design that
  placed members before gets their material when it opens; a member
  without one is never steel.

**A profiled board** is a member as above whose section is shaped. It
has a `board` block. Each row has its own, through `build.rows`:

```json
"board": {"profile": "tongue_and_groove", "cover": "112 mm", "area": 3123.5,
          "tongue": {"length": "8 mm", "thickness": "8 mm"}}
```

- `profile` is the shape (the table below).
- `cover` is the width that the board covers in a floor, a wall or a
  deck. Without it, the cover is the board's width.
- `area` is the section's area in mm². The board's mass and volume come
  from it.
- `tongue` `{length, thickness}`, `overlap`, `edge_radius` and `grooves`
  (a count) are the sizes of its joint or its edges.

The section lies as a member's: its box is centred on the origin.
`section.width` is the full width, over a tongue, along X. The thickness
goes along Y. The visible face points towards +Y. The face frames are on
the box's sides.

A board that joins the next board has two more frames:

- `groove` (kind `groove`) on the box's −X side, with z along −X
- `tongue` (kind `tongue`), the cover width on from `groove`, with z
  along +X

Both are at y = 0, with x along +Z. The edge with the tongue goes under
the next board. Thus a board whose `groove` frame mates another board's
`tongue` frame lies beside it, tongue into groove. A row of boards steps
by the cover width.

The profiles are MitCad's own parametric sections. No manufacturer's
drawing is used. Their sizes and cover widths are those of public
product lists:

| `profile` | The section | Joins the next |
|---|---|---|
| `tongue_and_groove` | A tongue `TL` long and `TT` thick on the +X edge. Its centre is `TO` from the board's middle (below the middle in a floorboard). A groove on the −X edge, `GC` (1 mm) deeper and `GW` (0.5 mm) wider. Panel boards have a V-joint: the face's edges are chamfered `VB` wide at the angle `VA` to the face. Cover: W − TL | Yes |
| `shiplap` | Rebated. A lip `LT` thick and `LW` wide on the back of the +X edge. The −X edge's front laps over the lip of the board before it. Cover: W − LW | Yes |
| `feather_edge` | A wedge from the thick edge `T` to the thin edge `TN`. It overlaps the board under it by `O`. The section lies as the board is laid on a wall: turned by the angle at which its thick edge rests on the face of the board under it. Thus the boards of a row touch along that line only. They are the cover width apart: `sqrt((W - O)² + v²)`, where v is the board's thickness `O` from its thin edge | Yes |
| `deck` | The four long edges are rounded by `R`. A grooved board has `grooves` grooves `GG` wide and `GD` deep on the face, evenly over the width. Cover: its width | No. A deck keeps a gap |

**A wood fastener** (`role: "fastener"`) has:

- `wood`
  `{kind: "screw" | "nail", head: "countersunk" | "flat" | "pan" | "washer", diameter, length}`.
  Each row's diameter and length are in its own block.
- `material` `{product, density}`.
- The frame `axis` (kind `shaft`). It is on the axis at the head's
  bearing surface. Its z goes along the shank towards the tip. The tip
  is at z = `length`. A countersunk head lies under that surface
  (z > 0). The other heads lie on it (z < 0).

Timber's generated fasteners seat by `wood.seat`:

- `head_top`: the default for wood screws and nails
- `head_underside`: the default for pan, hex, washer, button and socket
  heads
- A named mount frame whose z points along the shaft

A `head_top` frame, when present, is exact even for an oblique source.
An older axis-aligned source does not need a new frame. Its body bounds
supply its head top. `head_underside` uses the axis bearing frame that
the source already has, unless the source lists a frame with that name.
When you select a row, the row can replace `seat`.

A head behind the axis drives the tip deeper by its height. The nominal
length still refers to the axis-to-tip distance. Metal connector hole
frames keep their bearing placement. Generic non-wood bolts and washers
use the connector frames that they already have, unchanged.

`wood.default: true` marks the wood fastener that the tools start
with when you have not selected one. `library check` accepts true or
false. The tools are Timber's frames and spacing sets, and a timber
junction's Connector. The wood picker (`library_build_candidates` with
`kind: wood`) lists the marked fastener first. MitCad's library marks
**Wood screw, countersunk**. It is driven flush (`seat: head_top`).
The library does not mark the pan-head **Connector screw**. That screw
bears on a metal connector's plate. On bare wood it stands proud.

Without a mark, the tools take the first screw that is driven flush
(`seat: head_top`, or a countersunk or bugle head without a seat).
Then they take the first screw, then the first wood fastener, in the
picker's order. A fastener that you selected stays the tool's while
the application runs.

**A bracket, a joist hanger or a post base** (`role: "connector"`) has:

- `connector.placement: "outer"`: on the members' outer faces. `space`
  is `outer`.
- `junctions`: as other connectors (`L`, `T`). A post base has
  `surface`.
- `fit` `{kind, section, width}`. `kind` is `angle`, `hanger` or
  `post_base`. `section` `[a, b]` is the actual section of the member
  that it carries (the joist, the post), either way round. `width`
  `[min, max]` is the range of that member's smaller dimension (a
  bracket).
- No `systems`.
- `mates`: its first frame, `mount`, places it. The design is built in
  that frame's coordinates. The frame is the design's origin and axes:
  - A hanger: at the middle of the joist's end, on the carrier's face.
    Its z points into the carrier. Its x goes up the joist's section.
    The seat is half the joist's height below, at −x.
  - An angle bracket: on the carrier's face, at the middle of the edge
    where the selected side of member a meets it. Its z points into the
    carrier. Its x is that side's outward normal. One arm lies on the
    carrier in the plane z = 0, towards +x. One arm lies on member a in
    the plane x = 0, towards −z.
  - A post base: at the middle of the post's end. Its z points into the
    post, along its axis. Its x is the post's +X. Its base plate is
    under it, at z < 0.
- `fasteners`:
  `[{"on": "a" | "b", "frames": [hole frames], "count": n, "screw" (or "nail"): {library reference with its row}}]`.
  There is one entry for each member that the fasteners go into. `a` is
  the member whose end meets (the joist, the post). `b` is the carrier.
  A hole frame (kind `hole`, with its `diameter`) lies on the
  connector's surface that the fastener's head bears on. Its z points
  out of that surface, towards the head. Thus it faces the fastener's
  `axis` frame.

**A sheet** (`role: "panel"`) has:

- `panel.mount: "face"`: laid on a member's face.
- `thickness`: its parameter.
- `width` and `height`: the parameters that the Build tab sets from the
  faces that the sheet covers.
- `stock`: `[[width, height], …]`, the sheet sizes sold, in mm.
- `material`
  `{product: "plywood" | "osb" | "chipboard" | "mdf", species, finish, grade, density}`.
- Thicknesses as rows.
- The design is a box from the origin. Its width goes along X, its
  height along Y and its thickness along +Z. Its back is on z = 0. Its
  `face` frame is at the origin, with z along +Z.

**Pickers.** `library_search` and `library_build_candidates` take `kind`
for timber too:

- `timber`: members
- `wood`: wood fasteners
- `outer`, `angle`, `hanger`, `post_base`: outer connectors
- `mount` `face`: sheets

A timber component is listed only when it is asked for:

- `role: "profile"` without `kind` (the Profile picker) lists no timber.
- `role: "panel"` without `mount` lists no sheets.
- `role: "fastener"` without `kind` lists no wood fasteners.
- A slot system's picker or junction lists none of them.

A junction of two members is offered wood fasteners and outer
connectors. `build_junctions` gives such a junction `wood`, with the
members' `sections`. An outer connector is offered when its `junctions`
hold the junction's kind and its `fit` holds member a's section (with a
tolerance of 1 mm) or its smaller dimension. The `fit` can come from the
component or from one of its rows. A connector that does not fit is refused,
with the reason (`it fits 48 × 148, the member is 48 × 123`).
`mitcad-cli library search` and `library candidates` take `--kind` and
`--mount`.

### Versions

A library's versions are its commits. Released versions are tags
(`v1.0.0`). MitCad lists the tags, newest first, and the default
branch's tip as "latest, unreleased". The newest tag is found by its
numbers, part by part: `v2.10.0` and `v2.11.0` are newer than `v2.9.0`, and
a pre-release such as `v3.0.0-rc1` comes before `v3.0.0`. Insert from
Library, the BUILD pickers and Piping read each library at its newest
version; after Update the log says which one (`Library fetched: … ; the pickers read v2.11.0 (…)`).

A design records, for each component, the commit of the version that you
selected. When you open the design, MitCad reads that commit, also after
the library has moved on. Only Components in This Design › Update changes it. Keep
old tags. Designs refer to their commits.

#### Versions for a newer MitCad

A version can use something that older MitCads do not have. Its manifest
then names the oldest MitCad that can use it in `min_mitcad`
(mitcad#7272). Set it in the version that starts to need it, and keep the
versions before it: an older MitCad goes on with those.

A MitCad older than a version's `min_mitcad`:

- uses the newest version that it can use, wherever MitCad reads a library
  at its newest version (Insert from Library, the pickers, the materials and
  print profiles, a component inserted without a version). It says that a
  newer version waits for a newer MitCad.
- lists the library with its components when no version works, says
  `<library> needs MitCad 0.97.0 or newer.` and inserts nothing from it.
  Piping leaves such a library out.
- downloads nothing of such a version from MitCad Cloud, and never changes
  a component to it. The fetch of a git library brings every version, as
  always.
- shows a design that already has a component of such a version with the
  bodies saved in the design, and says why.

The numbers are compared part by part; a missing part counts as 0, and a
label after `-` is not compared. A manifest without the field, or with an
empty one, works with every MitCad. A value that is no version (`soon`, or a
number without quotes) stops nothing either: `library check` warns of it,
and MitCad writes it into its log once. The field is read also when the
rest of the manifest has a form that this MitCad does not know.

A MitCad released before mitcad#7272 does not look at the field: for its
users the field changes nothing.

### The index

(mitcad#6102.) The manifest does not say what sizes a design has: the
lists read that from the design. A library can have an index file beside
its manifest, `mitcad-library-index.json`, that keeps this part of every
design:

```json
{
  "format": "mitcad-library-index",
  "version": 1,
  "designs": {
    "screws/iso4762.mitcad": {"design": "<the id git gives the file>", "choices": {…}},
    "cases/case.mitcad": {"design": "…", "frames": [{"name": "foot"}, {"name": "hinge", "body": "Lid"}]}
  }
}
```

- `threads`: `any` (the design has a thread), `choice` (it has a cosmetic
  thread, so that inserting it offers **Modeled threads**, mitcad#6716)
  and `conditional` (another row or other options may have other threads:
  MitCad then asks the design). An index written before MitCad kept them
  has none: MitCad reads the design when you select the component. Write
  the index again to spare that.
- `flow`: the design's [flow data](#flow-data) (mitcad#7193): `any` (it has
  them), `laws` (the kinds of its laws) and `all_known` (every path is
  known in every row). An index written before MitCad kept them has none:
  MitCad does not know then whether the component has flow data. Write the
  index again.
- `pipe_ends`: the pipe ends of a piping component's design in each of its
  sizes ([Piping components](#piping-components)), so that the Piping panel
  opens without reading a design. An index written before MitCad kept them,
  or before it kept the values of the open options, does not have them all:
  MitCad then reads the design.
- `choices`: the design's user parameters, their groups and form
  properties, the tables that they look values up in and the
  configuration table, as a design file without features. A design with
  no user parameters and no table has none.
- `frames`: the mount frames of a design of several parts
  ([Parts](#parts)), each with the body that it lies on.

MitCad works out sizes, options, form fields and part numbers from it as
from the design, so a library shows the same with and without an index.
Insert from Library, the search by part number, the Build pickers, the
slot nut that Mount Component chooses and the installed libraries read it.
A part that is inserted is read from its design.

`mitcad-cli library index <folder>` writes the file from all the designs
of the folder. When a design cannot be read, it names the design and
writes nothing. Write the index again when a design has changed:
`library add` and Publish to Library do so in a library that has one, and
`library check` says when the index does not match the designs. An entry
whose design has changed since is not used: MitCad reads that design. A
library without an index works as before.

The index of the parts library 2.13.0 (780 designs, 61 MB) is about
570 KB, 63 KB compressed.

### What is kept of a version

(mitcad#7269.) While MitCad runs, it keeps what it read of the last eight
versions of libraries that it used: the manifest, the index, and of each
design that it had to read the table, options, threads and mount frames.
The details of a component, its sizes and options, the Build pickers and
the installed libraries take it from there, so a design is read once.

- A version never changes, so what is kept stays right. When you update a
  library, its new version is another one and is read.
- MitCad always reads the folder of a library that you are making from its
  files.
- Your own part numbers are not kept with a version. A change in the list
  shows at once.

Insert from Library asks for the selected component alone (`library_show`
with `component`) and reads that design only. A search for a supplier's
part number needs the sizes of every design: in a library without an index
MitCad reads them for the first such search, while the window stays usable.
Write [an index](#the-index) to spare that.

## Licences

Every item must have a licence. Insert from Library lists items of every
licence and says in the details when an item has none. The commands and
`mitcad-cli library search` leave items without a licence out, unless you ask
for them. `library check` accepts these licences. This
is not legal advice.

| SPDX | What you must know |
|---|---|
| CC0-1.0 | No conditions |
| CC-BY-4.0 | Credit the authors when you share designs that contain it |
| CC-BY-SA-4.0 | Credit the authors. Designs that you share with it can need the same licence |
| MIT, BSD-2-Clause, BSD-3-Clause | Keep the copyright and licence notice |
| Apache-2.0 | Keep the copyright, licence and notice files |
| CERN-OHL-P-2.0, -W-2.0, -S-2.0 | Permissive, weakly and strongly reciprocal hardware licences |

MitCad's own closed libraries, for the subscribers of MitCad Cloud, and
its free ones under the same terms have a licence of their own, the MitCad Part Library Licence
(`LicenseRef-MitCad-Part-Library-1.0`, [its
text](https://cloud.mitcad.org/legal/part-library-licence)): use the
components in your designs with no conditions; do not pass on the library,
or its components on their own. A user has full rights to a component in a
design of theirs. The one exception is a design whose main purpose is to
publish or pass on the components.
MitCad knows it as it knows the ones above, and offers it for no library
or project ([Libraries for Pro and Enterprise
subscribers](#libraries-for-pro-and-enterprise-subscribers)).

MitCad records the licence, the library, its URL and the version with
each component in the design, also for a copied component. Components in This Design › Components
List shows them. The Bill of Materials there, and its CSV, names no licence
for a component under the MitCad Part Library Licence, which asks nothing
of the design.

## Making and publishing a library

In the application, Tools › Libraries › Publish to Library publishes to
the Community library of MitCad Cloud first (mitcad#2907):

1. It adds the open design to a library of your own, as a component with
   an image of the view as its preview: the bodies shown, seen from the
   view's direction, fitted in a square on a transparent background,
   without the view's orientation cube, grid, origin, construction
   geometry, sketches and highlights (mitcad#5612). A new library gets only a name
   and a licence: its id is made from the name (lower case letters,
   digits and `-`, unique), and MitCad makes its folder in the Mitcad
   documents folder, `Libraries/<id>`, with the manifest, a licence note
   and a git repository. The component's id is made from its name in the
   same way, unique in the library.
2. It records the design as a version of the library's project.
3. It sends the library to MitCad Cloud as a new version, in review
   (`library_submit`, as Submit to Community Library does). When the
   library's version was sent before, the version is raised by a patch
   step first (0.1.0 to 0.1.1), so that publishing a second component
   just works. Each component's 3D view and table of sizes go with the
   version (mitcad#8141, below).

Save to Library Only does steps 1 and 2 without an account. The git
route is behind the dialog's Git library (advanced) section: a library
folder that you select, pushed to a remote that you give.

From the command line:

```
mitcad-cli library init my-parts --id my-parts --name "My parts" --license CC-BY-4.0 --author "You" \
    --homepage https://example.org/you/my-parts
mitcad-cli library add my-parts bracket.mitcad --id bracket-20 --name "Bracket 20" --category brackets \
    --preview bracket.png
mitcad-cli library index my-parts
mitcad-cli library check my-parts
mitcad-cli version save my-parts/mitcad-library.json my-parts/brackets/bracket-20.mitcad ...
git -C my-parts tag v1.0.0
mitcad-cli remote add my-parts https://example.org/you/my-parts.git
```

Publish to Library's group is a place in the tree of groups: a path of
names (`Fasteners/Screws`) typed or chosen with the group picker. The
category that has that path is used, else a new one is made for it
(mitcad#2776).

### The Library Manager and the Community library

(mitcad#2776.) Manage › Libraries › Library Manager… (also Tools ›
Libraries) puts a library of your own together: its components with
their previews, each component's places in the tree of groups (the first
its home) and its details, and the library's own details (name, license,
homepage, version, authors, sources). Every edit is written to
`mitcad-library.json` at once, and `library check` runs again; what the
Community library still needs is listed in words.

Submit to Community Library… sends the **whole library** as a new
version to the Community library of MitCad Cloud. A design is not the
unit sent: add designs with Publish to Library first, one at a time, or
one design with a configuration table for a family of sizes (Publish to
Library also sends the library's new version at once).

- The version goes to **review** before it is public. A curator checks
  its components, their groups and licenses. Until a curator approves
  it, only you (and the managers of the library's project) see it. A
  rejection gives the curator's reason, also for single components. The
  answer comes as a notice.
- Placement stays in the manifest: `categories` and each component's
  `category` are your proposal. A category that matches no group of the
  curated Community tree is proposed as a new group; the curators
  approve it, rename it or merge it into a group, and record where each
  category went (the placement). At the next version, the Submit dialog
  offers that placement as an update of your manifest, so a corrected
  group is not proposed again. The earlier path of a group that the
  curators moved still leads to it: it proposes no new group, and MitCad
  does not mark it as proposed.
- Publish Design to MitCad Cloud is different: it makes one design a
  project of its own, public at once.

**The library's files** that are sent are the manifest, its index and
licence, each component's design and pictures (`preview`,
`row_previews`), and the picture (`preview`) of each of its
[connections](#connections) (mitcad#8177). MitCad Cloud refuses a version
that lacks one of the pictures its manifest names. The Submit dialog lists
the components and the connections that are new, changed or removed since
the last approved version; a connection is changed when its entry in the
manifest or its picture differs.

**What is sent of each component** (mitcad#8141), by Publish to Library and
by Submit to Community Library, for the component's page on MitCad Cloud:

- Its **table of sizes**: the options, sizes and dimensions as Insert from
  Library shows them, and the default size. A component with one size has
  none.
- Its **3D view**: the component as it is inserted by default, in its
  default size, with its appearances and only what the design shows, as a
  binary glTF file. A view over 8 MB is made again with a coarser mesh.

The application makes the views in the background before it sends the
library (`app/library/LibrarySending`, `app/web/ComponentView`): the dialog
says which component it is at, and Cancel stops it with nothing sent. A view
is made again only when the component's design, or a design it links, has
changed since the library was last sent. A component whose view cannot be
made is sent without it, and the dialog names it with the reason; a view
never stops a library. Libraries for Pro and Enterprise subscribers send the
same: who sees a view is decided by MitCad Cloud. Without the application,
`library_submit` with `make_views` in `mitcad-cli cloud command` sends both
(core/model-api/src/reference/linked-designs.md, "What is sent of each
component").

Insert from Library (one window with no tabs, mitcad#4070) lists the
Community library's components in the same tree of groups as the
installed ones, with the library's name and the badges Community and
Verified, and has a Source filter (All, Installed, My own,
Community). Designs published to MitCad Cloud are not library
components: Insert from Community… shows them in a window of its own.

A Community library component is shown before its library is fetched,
from the catalogue (`GET /library-components`): its picture (the
catalogue's `preview_url`), the library's version and its number of
sizes (the rows of its configuration table). While an account is signed in,
the picture is asked for with its sign-in; when MitCad Cloud answers that
there were too many requests, the pictures still to come are asked for once
the time it names has passed, those in sight first, and their tiles show the
ordinary placeholder until then (mitcad#7304). The Version row lists the
library's versions from `library_info` (`GET /libraries/{ref}`, newest
first, hidden versions left out). Nothing is fetched when a component is
selected: a library's files need an account, count against the daily
download limit and can be large. The window's main button is Download
while the component's library, or the version chosen, is not on this
computer, and Insert otherwise (mitcad#6917). Download fetches it:

1. The button's tooltip names the library, the version and its size (from
   `library_info`). There is no question before the download; without an
   account MitCad asks to sign in.
2. The library's version is fetched with progress
   (`community_library_fetch`), with all the files MitCad Cloud has of
   it, the components' and the connections' pictures too: it becomes a commit of a clone in the
   library cache at the library's address (`<MitCad Cloud>/libraries/<id>`,
   made the same on every computer). A version whose tag is already in
   the cache is not downloaded again.
3. The library is then an installed library, and the same component is
   selected as an installed one, with its picture, versions, size table
   or options and mount frames. Its Community tile is gone. It stays in
   its curated group ([Groups](#groups)). Nothing has been inserted; the
   button is now Insert. After a failed download it stays Download.
4. Insert opens Place Component as for every library component, which has
   its size or options (mitcad#6923), and the design pins the version as it
   pins every library component.

The **Insert** buttons of a component's page on the web open Insert from
Library on that component (mitcad#6182;
`mitcad://library/insert?library=…&version=…&component=…[&row=…][&copy=1]`):
its library's version, its size and Linked or Copy are those of the page.
Nothing is fetched before Download, which works as above. An older version is
kept chosen, also when a newer one is there; the size is chosen when the
library is on this computer, as its table comes with it.

A Community library fetched once keeps offering MitCad Cloud's newer
approved versions (mitcad#4192). Its components are listed as installed
ones, and their Version row lists the versions in the library cache
together with `library_info`'s versions (newest first, hidden ones left
out). A version not in the cache yet is marked as such, e.g.
`0.2.0 (not downloaded)`:

- The newest version is chosen for a new insert, as for any library.
  While a version not downloaded is chosen, its details and picture come
  from the catalogue (`GET /library-components?library=<id>`).
- Its component's tile shows the same picture (mitcad#6793): that of the
  version Version chooses by itself. The window asks for the versions of
  the Community libraries whose components it lists, then for the pictures
  of a newer version. Until a picture has come, and when it cannot be
  fetched, the tile keeps the picture of the version in the cache. A
  version chosen by hand changes the details only.
- Download on it gets it as above (then the component is selected as
  installed at that version); Insert places it. A version in the cache is
  never downloaded again.
- **Update** in Insert from Library fetches the enabled Library Sources.
  While MitCad Cloud is on, it also reads the Community catalogue and each
  fetched Community library's `library_info` again, fetches the pictures
  that are new or changed, and downloads the newest version of every
  Community library in the cache that has a newer one (mitcad#6917), one
  after another, with progress and Cancel. It asks nothing but, once and
  without an account, to sign in. A library that is not in the cache is
  not downloaded, and older versions stay in the cache. A version that
  needs a subscription is not asked for. When the daily download limit is
  used up, Update stops; another failure does not stop the other
  libraries. One report at the end names what was updated, with the
  versions, and what was not, with the reason, or says that nothing is
  newer. A Community library is not a git source, so it is never fetched
  as one; Auto-update fetches git sources only.
- Components in This Design › **Check for Newer Versions** asks MitCad
  Cloud for the versions of the parts' Community libraries. A newer one
  is named in the part's Status ("a newer version in the Community
  library: 0.2.0 (not downloaded)") and listed in its Version drop-down.
  It is fetched only when you choose it (the same question first), or with
  **Choose Newest for All** (one question for all libraries); the
  part changes to it with Update. While MitCad Cloud is off, the versions
  are not asked for, and a warning says so (mitcad#6204).

Designs that use an older version keep it: each part pins its version's
commit, which stays in the cache.

A Community component can be voted up and down and reported in Insert from
Library (mitcad#1962), before and after its library is fetched. The votes,
the account's own vote and the number of open reports are MitCad Cloud's
(`GET /library-components`, `GET /libraries/{ref}/components/{key}`);
nothing of them is kept on this computer. A vote (`PUT …/vote`) needs an
account, one per component; a report (`POST /reports`) needs none. The
rules of who may vote are the service's.

### Libraries for Pro and Enterprise subscribers

MitCad's own libraries can be for the subscribers of MitCad Cloud
(mitcad#6093). A version's access level is `everyone`, `pro` or
`enterprise`; an Enterprise subscription opens the Pro libraries too.

- **Shown when MitCad Cloud says so.** Its answer of the groups tells
  whether the application shows these libraries to the caller
  (`subscriber_libraries_shown`; missing or false: hidden). While they are
  hidden, MitCad has no check box, badge or text for them, and a version in
  the library cache is listed as any other library's: without the check box
  there would be no way to it.
- **Seen without a subscription:** the pictures, the details, the versions
  and the sizes, signed in or not. **Show Pro and Enterprise libraries** in
  the filters of Insert from Library lists them (off at first, remembered; the search
  asks with `subscriber`), with a badge Pro or Enterprise in the picture's
  corner. Off, none of them is in that list, those in the library cache
  neither (mitcad#7159). The version that the component's tile inserts
  decides: a library whose newer version is open to everyone stays in the
  list.
- **Downloaded with a subscription only.** MitCad Cloud decides, before
  any file goes out. MitCad then says which subscription the library needs
  and downloads nothing.
- **Used without one, for good.** A version in the library cache is
  inserted, changed to another size, given other options and copied
  whatever became of the subscription, also signed out and offline. The
  check box changes nothing in a design: its components keep working, and
  Components in This Design changes their size and version.
  MitCad never asks MitCad Cloud whether it may, and never removes a
  library because a subscription ended.
- **Newer versions** are listed in Version as
  `1.1.0 (needs Pro or Enterprise)`. The version chosen for a new insert is
  the newest that is in the cache or can be downloaded, so nothing asks for
  a subscription until such a version is chosen. Check for Newer Versions
  and Update name it the same way.
- **A design on another computer** shows the bodies saved in it. Its
  message says that the library is not on the computer, and its Status in
  Components in This Design that getting it needs a subscription. Changing
  the size needs the library.
- **Published designs** may contain the components, linked or as copies,
  with no conditions. The publish forms say nothing about them; MitCad
  tells MitCad Cloud which components the designs use, for its counts.

The level a version was got with is kept beside its clone in the cache
(`mitcad-access.json`), not in the version's commit, which stays the same
on every computer. It is only told; reading a version never looks at it.

## MitCad's component library

`mitcad-parts` ("MitCad components", MIT) is the one library of the components
that MitCad offers. It is kept in a repository of its own
(`https://github.com/mitcad/parts.git`). It holds:

- The metric fasteners, one component per kind, each for its ISO
  standard and the DIN standard that the ISO one replaced (mitcad#949):
  - Hexagon socket head cap screw, ISO 4762 / DIN 912, M1.6 to M24
  - Hexagon head screw, thread to the head, ISO 4017 / DIN 933, M1.6 to
    M24
  - Hexagon socket countersunk head screw, ISO 10642 / DIN 7991, M3 to
    M20
  - Hexagon nut, ISO 4032 / DIN 934, M1.6 to M24
  - Plain washer, ISO 7089 / DIN 125, M1.6 to M24

  The component ids stay (`iso4762`, `iso4017`, `iso10642`, `iso4032`,
  `iso7089`), and so do the rows of earlier versions. Each row names its
  standards in the component's `rows` ([Standards and suppliers of
  rows](#standards-and-suppliers-of-rows)):
  - A length in both standards' tables names both (`M6x10`: ISO 4762,
    DIN 912).
  - The DIN tables' own lengths are rows tagged DIN only (`M6x8`:
    DIN 912; `M5x7`: DIN 933).
  - A DIN size whose dimensions differ from the ISO one is a size of its
    own, its rows tagged DIN only: DIN 933 at M10, M12 and M14 (across
    flats 17, 19, 22 against ISO 4017's 16, 18, 21; size `M10 DIN 933`,
    row `M10x20 DIN 933`) and DIN 934 from M5 (lower nuts, and 17, 19, 22
    across flats at M10, M12, M14; row `M10 DIN 934`). The ISO size keeps
    its rows and their names, tagged ISO only.
  - The suppliers' lengths outside every table are rows tagged
    `non-standard` (socket head and hexagon head screws: `M6x6`), with
    the supplier's head (`M12x220 DIN 933`). The earlier rows that are in
    no table stay the same way (ISO 4017 `M10x16`, `M12x20`).
  - DIN 7991's head gives the countersink of ISO 10642's theoretical head,
    which the library models: the countersunk screw's rows are ISO 10642's,
    tagged DIN 7991 too where its table has the length. DIN 125-1 washers
    are ISO 7089's in every size.

  The ISO lengths are the standards' preferred ones. ISO 4017 has M16,
  M20 and M24 up to 200 mm (ISO 4017:2011 Table 1, product grade B over
  150 mm; up to 150 before mitcad#949). ISO 10642 M14 has the standard's
  head, dk 30.8 and k 8.4.

  The rows list Würth's and Etra's articles (`supplier_parts`): every
  article of the groups read from their catalogues on 2026-10-30, in
  steel 8.8, 10.9 and 12.9 zinc-plated or plain and stainless A2 and A4
  (screws), class 6 and 8, A2 and A4 (nuts), steel 200 HV, A2 and A4
  (washers). The articles are kept in
  `tools/libraries/fastener_suppliers.py` with the catalogue page of each
  group. A countersunk screw's length that no row has is left out. The
  part numbers are in each supplier's form:
  - Würth: the article number in its groups, separated by single spaces
    (`0084 6 8`). They are the groups of the article key of Würth's shop
    (`00846  8`, in the product address `.../00846%20%208.sku/...`): the
    first four digits, the next three characters without their filling
    spaces, then the rest. Back to the key: the middle group filled with
    spaces to three characters when a third group follows.
  - Etra: the product code as Etra's catalogue writes it, digits only
    (`701200206008`).

  McMaster-Carr's articles (mitcad#6180, mitcad#6333) are in a table of
  their own, `tools/libraries/mcmaster_articles.py`, read from its product
  and table pages on 2026-12-22 and 2026-12-23: each number in full, as the
  page shows it, and none worked out from another one. An article is in the
  table only when its standard, thread, length, strength class and finish
  are its row's; the table's heading lists those that fit only nearly. Each
  is on the row of its own material (the option Material below); 18-8
  stainless steel is a material of its own, not A2-70, which is stronger.
  The sizes without an article are those whose number was not seen or that
  fit only nearly. The articles per component: `iso4762` 11, `iso4017` 123,
  `iso10642` 88, `iso4032` 15, `iso7089` 4, `inch-hex-cap-screw` 34,
  `inch-hex-nut` 8, `inch-plain-washer` 18. Tests: ctest
  `cli.supplier-articles` holds the table against the generator's rows,
  `cli.fastener-tables` checks that every article is on its row, and
  `tools/ui-supplier-us-test.sh` shows them in the United States.

  The fasteners are simplified for assemblies: cosmetic threads, the heads' top
  edges rounded or chamfered, and no other chamfers or fillets
  ([Previews](#previews)). Each names CC0-1.0 as its own licence.
- The inch fasteners (mitcad#3195), one component per kind beside the
  metric ones, in the sizes 1/4 to 3/4 in (1/4, 5/16, 3/8, 7/16, 1/2,
  5/8, 3/4):
  - Hex cap screw, inch, ASME B18.2.1 (`inch-hex-cap-screw`): the finished
    hex bolt, in the UNC and UNF thread of each size, options Size (the
    thread as the thread table names it, `1/4-20 UNC`) and Length (`2 in`;
    common stock lengths from 1/2 to 6 in). Row `1/4-20 UNC x 2 in`,
    designation `ASME B18.2.1 hex cap screw 1/4-20 UNC x 2 in`. The
    cosmetic thread is 2 D + 1/4 in long from the tip (the whole shank
    when it is shorter), as the standard has it.
  - Hex nut, inch, ASME B18.2.2 (`inch-hex-nut`): one row per thread of
    the screws (`1/4-20 UNC`, `1/4-28 UNF`).
  - Plain washer, inch, ASME B18.22.1 type A (`inch-plain-washer`):
    options Size (`1/4`) and Series (`Narrow`, `Wide`), the standard's
    preferred sizes; row `1/4 Narrow`.

  The values are the standards' basic dimensions in inches, written in
  the design and its rows as exact expressions in inches (`0.15625 in`,
  a pitch `1 in / 13`), so that the model has them exactly at 25.4 mm per
  inch (L of `1/4-20 UNC x 2 in` is 50.8 mm). The designs are made as the
  metric ones (the hex cap screw as ISO 4017's, its head's top edges
  chamfered; the nut and the washer as ISO 4032's and ISO 7089's), with
  the same mount frame `seat`. Each row names its standard, and lists
  McMaster-Carr's article where one is known. Their last option is Material
  (mitcad#6333, below): Steel Grade 5, zinc plated, whose rows have the
  names above; Steel Grade 8, zinc yellow-chromate plated; and Stainless
  steel 18-8 (`1/4-20 UNC x 2 in 18-8`). The thread
  feature's designation is the default row's (`1/4-20 UNC`), as with the
  metric screws; the tip's chamfer follows each row's size and pitch.
- Blind rivet nuts (mitcad#4346), open end, round body, M4 to M10, for a
  thread in sheet metal and in tube walls, set from one side:
  - Blind rivet nut, flat head (`rivet-nut-flat`) and Blind rivet nut,
    reduced head (`rivet-nut-reduced`), category `rivet-nuts` (*General
    fasteners/Rivet nuts*). Options Size (`M5`), Grip (the walls the nut
    holds, `0.5-3` mm) and Material (`Steel`, `Aluminum`); row `M5 0.5-3
    Steel` (the default), designation `Blind rivet nut M5 flat head, grip
    0.5-3 mm, Steel`. Each size has two grips:

    | Size | Mounting hole | Flat head | Reduced head | Grips (body length) |
    |---|---|---|---|---|
    | M4 | 6 mm | 9 x 0.8 mm | 7 x 0.5 mm | 0.5-3 (10), 3-4.5 (11.5) |
    | M5 | 7 mm | 10 x 1 mm | 8 x 0.6 mm | 0.5-3 (11.5), 3-5.5 (14) |
    | M6 | 9 mm | 12 x 1.5 mm | 10 x 0.6 mm | 0.5-3 (14.5), 3-5.5 (17) |
    | M8 | 11 mm | 15 x 1.5 mm | 12 x 0.6 mm | 0.5-3 (16), 3-5.5 (18.5) |
    | M10 | 13 mm | 18 x 2 mm | 14 x 0.8 mm | 1-3.5 (22), 3.5-6 (24.5) |

  - Parameters: `d` (thread), `dh` (mounting hole), `d1` (body), `dk`,
    `k` (head diameter and height), `L` (body length under the head),
    `gmin` and `gmax` (the grip range). The body is as wide as the hole;
    steel and aluminum nuts have the same dimensions.
  - Mount frames: `seat` (shaft) on the axis under the head, z along the
    body, as a screw's: the nut goes into its mounting hole, the head on
    the wall; `screw` (hole) on the head's top, z out of it, as a nut's:
    the screw goes into the nut there.
  - The rows are the model's rivet nut table
    (`core/model-leaves/data/hole_sizes.json`, `rivet_nut`), the one the Hole's
    Rivet Nut option takes its mounting hole from and the model chooses a
    grip from for a wall (`RivetNut::grip_for`, for Mount Component's
    rivet nuts in tube walls). No standard tabulates rivet
    nuts: the values are MitCad's own tabulation of what rivet nut makers'
    catalogues commonly publish (`SOURCES.md`); check a maker's data sheet
    for critical work. A hexagon body is not made: its hexagon hole needs a
    punch, and the Hole cuts round holes.
- More metric screws (mitcad#6003), each a component of its own beside
  the others, with its standards and the DIN ones they replaced in its
  rows, the designation `{standard} {Size}x{Length}`, the head's dress-up
  and a cosmetic thread over the whole shank, a mount frame `seat`
  (shaft) and a preview:
  - Hexagon socket set screws, cup point ISO 4029 / DIN 916 (`iso4029`),
    flat point ISO 4026 / DIN 913 (`iso4026`), cone point ISO 4027 / DIN
    914 (`iso4027`) and dog point ISO 4028 / DIN 915 (`iso4028`), M3 to
    M24 (not M14), lengths of the ISO standards' range (a dog point from
    one length up). The DIN tables have the same dimensions and shorter
    length ranges: a row names the DIN standard too where its table has
    the length. The `seat` frame is on the axis at the
    socket's end, z along the shank: a click on a tapped hole's rim, a
    Pulley's set screw hole included, seats the screw flush with the
    hole's entry. The points are 45-degree chamfers down to the point's
    diameter (the cone's truncation, the cup's rim with a conical
    recess), the dog a cylinder of the long dog's length. Keywords `set
    screw`, `grub screw`, `cup point` and the others.
  - Hexagon socket button head screw, ISO 7380-1 (`iso7380-1`), M3 to
    M16; the dome is a sphere through the head's rim and its flat top.
    M6x14 and M8x18, which a supplier of slot profiles names for its
    connectors (mitcad#7472), are non-standard.
  - Hexagon socket head cap screw with a low head, DIN 7984 (`din7984`,
    mitcad#7472), M3 to M12, for where an ISO 4762 head is too high.
  - Hexagon flange screws (mitcad#8143), the head of DIN 6921: smooth
    (`din6921`), M5 to M20, and with a serrated underside
    (`din6921-serrated`), M5 to M12. Two components of one standard:
    row `M6x20` of each, designations `DIN 6921 M6x20` and `DIN 6921 M6x20
    serrated`, so a parts list tells them apart. The head is the flange (`dc`,
    its edge `c`), a cone of 25 degrees above it and the hexagon up to `k`.
    The serrations are 24 teeth, each a wall and a flat ramp `hs` high, cut up
    into the flange, so that they end on the plane where the smooth flange
    lies: both have their `seat` there, and Mount Component seats both alike.
    The walls hold against loosening a right-hand thread. The smooth ones have
    a plain shank from the lengths where EN 1665 has one (parameter `b`, the
    thread's length); the serrated ones are threaded to the head, in the
    lengths that dealers list. There is no serrated M16: those published have
    another head (flange 31 or 32 mm, 22 mm across flats), not DIN 6921's.
    The smooth M20 starts at 65 mm: no table read has a shorter one. EN 1665, which replaced DIN 6921, has other heads from
    M10 on and is not made. The serrated one's preview stands on its head, so
    that the serrations are seen. Test: `cli.flange_screws`.
  - Pan head screw (`pan-head-screw`), M2 to M10, options Size, Length
    and **Drive**: Phillips (cross recess H, ISO 7045 / DIN 7985, the
    default), Slotted (ISO 1580 / DIN 85) and Torx (hexalobular socket,
    ISO 14583). Each drive's rows have its standard's head and are named
    by it (`ISO 7045 M5x12`, `ISO 1580 M5x12`, `ISO 14583 M5x12`); the
    rows are `M5x12 Phillips`. The design has every drive's recess, each
    suppressed unless the row's Drive names it (`suppress_feature` with
    the condition `Drive <> 'Slotted'`); the recesses are simplified: a
    slot across the head, two crossing slots of the recess's diameter, a
    six-pointed star of the socket's size. The head's top edge is
    rounded as the head is made, before the drive cuts it. The heads of
    DIN 85 at M3 and M5 and of DIN 7985 at M2.5, M3 and M5 differ from
    the ISO ones and are sizes of their own (`M5 DIN 85`, row `M5x12 DIN
    85 Slotted`, designation `DIN 85 M5x12`).
  - Hexagon socket head shoulder screw, ISO 7379 (`iso7379`), options
    **Shoulder** (the shoulder's diameter, 6 to 25 mm) and Length (the
    shoulder's), row `8x20`, designation `ISO 7379 8x20`; the thread
    (M5 to M20) and its length below the shoulder. Its `seat` is under
    the head where the shoulder starts. ISO 7379 has the shoulders 6.5,
    8, 10, 13, 16, 20 and 25; the rows of the shoulders 6, 12 and 24,
    which makers also sell, are non-standard (`Shoulder screw 6x20
    (non-standard)`).
  - Tapping screws with cross recess, C point, on the ISO 1478 forming
    screw threads of the thread table (sizes `ST2.2` to `ST6.3`, the
    thread feature `ST3.5x1.3`): pan head ISO 7049 / DIN 7981
    (`iso7049`) and countersunk head ISO 7050 / DIN 7982 (`iso7050`). The
    DIN heads differ and are sizes of their own (`ST3.5 DIN 7981`, row
    `ST3.5x13 DIN 7981`), but DIN 7982's ST2.9, which is ISO 7050's.
  - Knurled thumb screws, high with a collar DIN 464 (`din464`) and low
    DIN 653 (`din653`), M3 to M10; the knurl is not modelled.
  - Hexagon head bolt with a partial thread, ISO 4014 (`iso4014`,
    mitcad#6122), M1.6 to M24, with the fine pitch sizes of ISO 8765: the
    head of ISO 4017, the row's thread length `b` (2d + 6 mm, over 125 mm
    long 2d + 12 mm, over 200 mm 2d + 25 mm). Found by `DIN 931` and `DIN
    960` too, the standards that these replaced; no row names them.
  - Countersunk head screw (`countersunk-head-screw`, mitcad#6122), M2 to
    M10, options Size, Length and Drive: Phillips (ISO 7046-1, the
    default), Slotted (ISO 2009) and Torx (ISO 14581), made and named as
    the pan head screw's drives. Its head, like ISO 7050's, is the
    90-degree cone below a rim of the actual head diameter `dk`; the
    cross recess narrows down to its flat end `gc`, so that it stays in
    the cone. DIN 963 and DIN 965 have other heads and are not made.
  - Hexalobular socket head cap screw, ISO 14579 (`iso14579`,
    mitcad#6122), M2 to M20: the head, lengths and thread length of ISO
    4762.

  These are components of their own rather than a Drive of `iso4762` and
  `iso10642`: those designs' rows, options and faces stay as designs use
  them, and ISO 10642's head is another than ISO 7046-1's.

  The dimensions were compared with at least two published sources each
  (mitcad#6122); `SOURCES.md` in the library names what could not be
  confirmed. A length or size of the earlier versions that its standard
  does not have stays, as a non-standard row (`M8x70 Torx`, designation
  `M8x70 Torx (non-standard)`).

  The metric fine pitch sizes are extra sizes named by their designation
  (`M8x1`, `M10x1.25`, `M10x1`, `M12x1.5`, `M12x1.25`, `M14x1.5`,
  `M16x1.5`, `M20x1.5`, `M24x2`), after their coarse size: in the socket
  head cap screws (ISO 12474, rows `M8x1x20`, designation `ISO 12474
  M8x1x20`), the hexagon head screws threaded to the head (ISO 8676) and
  the nuts (ISO 8673), each with its coarse size's head and lengths
  (`M24x2x220`, `M24x2x240`, `M16x1.5x180` and `M16x1.5x200` are
  non-standard); and the hexagon head bolts (ISO 8765). The coarse sizes
  keep their names and rows. A fine screw's thread feature
  keeps the default row's designation, as every row's does; the pitch
  `P` and the tip's chamfer follow the row.

  Every fastener but the rivet nuts has the option **Material**
  (mitcad#6242; the inch ones mitcad#6333), its last: the material, strength
  class and surface as fasteners are sold (`Steel 8.8, zinc plated`, `Steel
  12.9, plain`, `Stainless steel A2-70`). A component offers the materials
  of its suppliers' articles. One without articles offers those of its
  standard, and of its drive's standard: ISO 7046-1 is for steel of class
  4.8 alone, so the Phillips countersunk screw has no stainless steel. The
  inch fasteners offer the three they are sold in, also where no article is
  known (18-8 nuts).

  | Component | Its own material | The others |
  |---|---|---|
  | `iso4762` | Steel 12.9, plain | Steel 8.8 (zinc plated, plain), Steel 10.9 (zinc plated), A2-70, A4-70, A4-80, 18-8 |
  | `iso4017` | Steel 8.8, zinc plated | Steel 8.8 (plain), Steel 10.9 (zinc plated, plain), A2-70, A4-70, A4-80 |
  | `iso10642` | Steel 10.9, plain | Steel 8.8 and 10.9 (zinc plated), A2, A4, 18-8 |
  | `iso4032` | Steel 8, zinc plated | Steel 8 (plain), Steel 6 (zinc plated, plain), A2, A2-70, A4, A4-70, A4-80, 18-8 |
  | `iso7089` | Steel 200 HV, zinc plated | A2, A4, 18-8 |
  | `inch-hex-cap-screw`, `inch-hex-nut`, `inch-plain-washer` | Steel Grade 5, zinc plated | Steel Grade 8 (zinc yellow-chromate plated), 18-8 |
  | `iso4026`, `iso4027`, `iso4028`, `iso4029` | Steel 45H, plain | Steel 45H (zinc plated), A2-21H, A4-21H |
  | `iso7380-1` | Steel 10.9, plain | Steel 8.8 (zinc plated, plain), Steel 10.9 (zinc plated), Steel 12.9 (plain), A2-70, A4-70 |
  | `iso14579` | Steel 12.9, plain | Steel 8.8 and 10.9 (zinc plated, plain), A2-70, A4-70 |
  | `din7984` | Steel 8.8, zinc plated | Steel 8.8 (plain), A2-70, A4-70 |
  | `iso4014` | Steel 8.8, zinc plated | Steel 8.8 (plain), Steel 10.9 (zinc plated, plain), A2-70, A4-70 |
  | `din6921`, `din6921-serrated` | Steel 8.8, zinc plated | Steel 8.8 (plain), Steel 10.9 (zinc plated, plain), A2-70 |
  | `pan-head-screw` | Steel 4.8, zinc plated | Steel 4.8 (plain), A2-70, A4-70 (not Torx) |
  | `countersunk-head-screw` | Steel 4.8, zinc plated | Steel 4.8 (plain), A2-70 and A4-70 (not Phillips) |
  | `iso7379` | Steel 12.9, plain | none |
  | `iso7049`, `iso7050` | Case-hardened steel, zinc plated | Case-hardened steel (plain), A2-20H, A4-20H |
  | `din464`, `din653` | Steel 5.8, zinc plated | Steel 5.8 (plain), A1 |

  - **Rows.** The rows of a component's own material keep the names and
    designations they had (`M6x10`, `ISO 4762 M6x10`). The other materials'
    rows are named with the class and the surface (`M6x10 A2-70`, `M6x20 8.8
    zinc plated`) and designated with them after a comma (`ISO 4762 M6x20,
    8.8 zinc plated`, `DIN 933 M10x20, 8.8 plain`, `M6x6, A2-70
    (non-standard)`). The dimensions are the same.
  - **Articles.** Each supplier's article is on the rows of its own material
    and no other. An article that the supplier sells as A2 or A4 without a
    strength class has a material of its own (Stainless steel A2), not
    A2-70's, and so has one sold as 18-8. An article in black oxide is on
    the rows of the plain steel.
  - **Physical material.** The option sets the body's material
    (`set_body_material` with the expression `switch(Material; 'Steel 12.9,
    plain'; 'steel_12_9'; …)`), one per strength class and without the
    surface: Steel 12.9, Stainless steel A2-70. Each has its density,
    Young's modulus and Poisson's ratio, and a screw's class its least
    tensile strength and yield strength by ISO 898-1 or ISO 3506-1 (Steel
    12.9: 1220 and 1100 MPa; Steel 8.8: 800 and 640 MPa, the lower of its two
    by diameter). A nut's, washer's, set screw's and tapping screw's class is
    a proof load or a hardness, so these have no strengths, and neither do
    A1, A2 and A4 without a class. A stainless nut's material is one of its
    own (Stainless steel A2-70, nut), so that it never stands for a screw's.
    The inch screws' grades have the strengths of SAE J429 (Steel Grade 5:
    827 and 634 MPa, 120,000 and 92,000 psi; Steel Grade 8: 1034 and
    896 MPa, 150,000 and 130,000 psi). Stainless steel 18-8 has the tensile
    strength that the supplier states for its screws (482 MPa, 70,000 psi)
    and no yield strength. SAE J429 is for screws alone, so the nuts and
    washers of these names have materials of their own without strengths
    (Steel Grade 8, nut).
  - **Appearance.** The body's appearance follows the surface
    (`set_body_appearance` with an expression): black oxide for plain steel,
    zinc plated, zinc yellow-chromate plated, stainless steel.

  A part inserted or updated in a row of another material thus has that
  material's mass, strength and look (`bodies`' `material` and
  `appearance`). A library part linked in a row has its design's bindings
  settled in the row (the material, the drive's suppressions), as a part
  with options has. `SOURCES.md` in the library names where the values are
  from.

  The manifest has a line for each configuration row
  (`tools/libraries/library_manifest.py`), so that the thousands of rows stay
  inside the 4 MiB that MitCad reads. A generator refuses to write a larger
  one.

  The screws are in groups of their head type under *General
  fasteners/Screws*, beside their home `screws`: Socket head (with ISO
  14579), Hexagon head (with the inch hex cap screw and ISO 4014),
  Countersunk (with ISO 7050 and the countersunk head screw), Button
  head, Pan head (with ISO 7049), Set screws, Shoulder screws, Tapping
  screws and Thumb screws (categories `socket-head-screws` to
  `thumb-screws`). Each metric fastener has its thread sizes (`M5`,
  `ST3.5`; a fine pitch size such as `M8x1` is found by its rows' names, as
  MitCad Cloud takes at most 32 keywords of a component), its drives
  (`Torx`, `Phillips`, `slotted`) and its
  materials as keywords, so that a search of several words (every word
  must be in the component's texts) such as `torx M5` finds the pan
  head, countersunk head and socket head screws with a Torx drive in M5.
  ISO 4017 keeps its keyword `set screw`.
- The Build tab's slot profiles, connectors, nuts, caps, panels and
  linear parts. Every component names its `supplier` and, when it has one,
  its `part_number`. The slot system's own parts are made parametric from
  the supplier's CAD files; sheets and plates that the supplier sells
  without a CAD file are modelled from their dimensions.
- The machine elements among them, 201 components (mitcad#6750), are
  drawn from the standards' values and from dimensions that the makers
  publish, never from a CAD file
  ([Machine elements](#machine-elements-drawn-from-dimensions)):
  - Ball bearings, linear bearings and plain bushes
  - Shaft supports, linear bearing housings, pillow blocks and flange
    bearings
  - Guide rails and carriages, and the supported rail
  - Gears, racks, timing belts and pulleys
  - Precision shafts h6, threaded rods DIN 976, trapezoidal lead screws, a
    hexagon bar and a toothed bar T10
  - The flange nut DIN 6923, two star knobs and the 4 mm aluminium
    plate

  The screws, the rods and the parts with threaded holes or clamp screws
  (slot nuts, thread plates, feet, handles, shaft supports, carriages) have
  their threads as cosmetic thread features or tapped holes. Some nuts have
  their thread's turns in the supplier's solid (the trapezoidal nuts), and
  some of the supplier's data does not say the size of a hole's thread: such
  a part has none.
- The timber components ([Timber components](#timber-components)). They are MitCad's
  own, in industry-standard sizes, and name no supplier:
  - Sawn, planed and dimensioned timber. Each is one component, with its
    sizes as rows. The less common sizes are marked.
  - US dimensional lumber, surfaced dry, in nominal inch sizes 1x2 to
    6x6 (`lumber-dimensional`, category `dimensional-lumber`,
    mitcad#3210). Its rows are named by the nominal size (`2x4`) and
    made at the dressed size of the American Softwood Lumber Standard
    PS 20 (a 2x4 is 1-1/2 x 3-1/2 in, 38.1 x 88.9 mm).
  - Wood screws, connector screws, ring shank nails and structural
    screws
  - Angle brackets, joist hangers and post bases
  - Spruce and birch plywood, OSB, chipboard and MDF sheets (MDF 3 to
    30 mm, in 1220 x 2440, 1220 x 2800 and 2070 x 2800 sheets: mitcad#2604)

  Their group files' notes give the grounds of the densities.
- The profiled boards. They are MitCad's own parametric sections, in
  industry-standard sizes and cover widths, and name no supplier:
  - Tongue and groove floorboards and panel boards with a V-joint
    (category `tongue-and-groove`)
  - Shiplap and feather-edge cladding boards (`cladding`)
  - Deck boards with rounded edges, smooth or grooved (`decking`)

  Each is one component with its sizes as rows.
- The steel tubes (mitcad#873). They are MitCad's own, in the sizes of
  the standards, and name no supplier:
  - Round tubes to EN 10219-2 (outside diameters of EN 10220 series 1),
    21.3x2 to 323.9x16
  - Square tubes to EN 10219-2, 20x20x2 to 300x300x16
  - Square furniture tubes to EN 10305-5 Table 6, 15x15x1 to 100x100x4
  - Rectangular tubes to EN 10219-2, 40x20x2 to 400x300x16 (mitcad#892)
  - Rectangular furniture tubes to EN 10305-5 Table 6, 20x10x1 to
    120x60x4 (mitcad#892)
  - Round stainless steel tubes in the sizes of EN ISO 1127 Table 3
    (EN 10216-5 seamless, EN 10217-7 welded), 6x1 to 323.9x12.5, at the
    standard's conventional density 7970 kg/m³ (mitcad#892)
  - Square and rectangular tubes to ASTM A500 (HSS) in inch sizes,
    1x1x0.065 to 12x12x7/8 and 1-1/2x3/4x0.083 to 12x10x5/8, named in
    inches (`HSS 3x3x3/16`) and sized in mm (mitcad#1328)
  - A square and a rectangular tube of a typed size: sides 10 to 400 mm
    and a wall of 0.5 to 20 mm, with EN 10219-2's corner radii
    (mitcad#1328)

  Each is one component with its outside size and wall thickness as rows.
  The section is exact, with the standard's corner radii. Thus a row's
  mass per metre is the standard's. The Build tab cuts them to length as
  profiles. A tube of a typed size takes any size its options' limits and
  rules allow; its rows are presets. ASTM A513 mechanical tubing is not
  in the library: no published size table with the corner radii for
  calculation could be checked.
- The base library of materials and print profiles (mitcad#640,
  [Materials and print profiles](#materials-and-print-profiles)): the
  generic filaments PLA, PETG, ABS, ASA, TPU and PA, the common Bambu Lab
  and QIDI printers with a 0.4 mm nozzle, and four process profiles for
  that nozzle.

Its categories are those of both kinds of component, in seven main groups
([Groups](#groups)), in this order:

- **Wood**: sawn, planed and dimensioned timber, tongue and groove,
  cladding and deck boards, sheets, wood fasteners and timber
  connectors
- **Slot profile**: profiles, connectors, mounting plates, panels,
  caps, covers, tubes and spacers, accessories, and the nuts and
  screws made for the slot (`slot-nuts`, `slot-screws`)
- **Steel**: the steel tubes (`steel-tubes`, `Steel/Tubes`)
- **Motion**: the linear parts (rails, carriages, shafts, lead screws
  and threaded rods, belts, gears), ball bearings and motors
- **General fasteners**: the ISO and inch screws, nuts and washers (`screws`,
  `nuts`, `washers`) and the blind rivet nuts (`rivet-nuts`)
- **Hardware**: handles and knobs, feet and base plates, castors and
  wheels, cabinet hinges and drawer slides (`cabinet-hardware`:
  a 35 mm concealed cup hinge in full overlay, half overlay and inset, a
  butt hinge 25 to 75 mm and a ball-bearing drawer slide 250 to 550 mm,
  generic parts modelled from their dimensions, mitcad#2604; the concealed
  hinge's mount frame `door` and the slide's `side` are where Casework
  places them) and hinges (`hinges`: the butt hinge again).
  The butt hinge (mitcad#7928) is two leaves with knuckles, a pin and
  countersunk screw holes, three steel bodies in two components. A
  revolute joint turns the second leaf from 0° (folded) to 180° (flat, as
  it is inserted); make its occurrence Flexible to turn it. Each leaf has
  a mount frame on its back and one on each screw hole, so Mount Component
  takes the first leaf with its holes. SOURCES.md says where its sizes
  come from
- **Workshop**: clamps and grippers (`workshop`)

The Gridfinity designs ([The Gridfinity designs](#the-gridfinity-designs))
are not in this library: MitCad Cloud's Community library publishes them
(mitcad#4435).

`make-profile-library.py` names each category under its main group
(`MAIN_GROUPS`: `Wood/Dimensioned timber`) and lists them in that
order. `make-fastener-library.py` names its own `General fasteners/…`.
`LICENSE` says which licence applies to what. `SOURCES.md` says where
both kinds of component come from.

**The fastener library before it.** Up to 1.0.0, the repository was the
fastener library `mitcad-fasteners`
(`https://github.com/mitcad/fasteners.git`). That address redirects to
the components repository. At 2.0.0, the repository became the component library,
with the new id.

Designs made with `mitcad-fasteners` continue to work. MitCad reads a
component at the commit that its design recorded. It reads it from any clone
that has that commit, with the recorded id in its manifest there. Thus
a clone of the components repository reads them under their old id and
address. Components in This Design › Update moves such a component to the components
library's versions.

Three generators make the library with `mitcad-cli`:

```
tools/libraries/make-parts-library.py --cli <mitcad-cli> --source <folder of the supplier's files>
    --out <clone of the parts repository> [--groups <folder>] [--version 2.14.0] [--work <folder>]
    [--render-worker <mitcad-render>] [--no-render] [--rerender] [--designs <folder>]... [--commit]
tools/libraries/make-fastener-library.py --cli <mitcad-cli> --out <folder> [--sizes M3,M5,1/4]
    [--standards iso4762,iso4032] [--version 1.0.0] [--render-worker <mitcad-render>] [--no-render]
    [--rerender] [--merge] [--commit] [--jobs 4]
tools/libraries/make-profile-library.py --cli <mitcad-cli> --source <folder of the supplier's files>
    --out <folder> [--groups <folder>] [--only id,id] [--version 1.0.0] [--work <folder>]
    [--render-worker <mitcad-render>] [--no-render] [--rerender] [--merge] [--commit]
tools/libraries/profiles/*.json       the BUILD parts, one file per group
tools/libraries/library_previews.py   the fasteners' studio and finishes (both generators use it)
tools/libraries/library_manifest.py   the manifest's text: a line per configuration row, inside the size MitCad reads
tools/libraries/library_tags.py       the version tags: a tag the --out repository has is refused
tools/libraries/script_designs.py --cli <mitcad-cli> --out <library folder> [--designs <folder>]...
    [--work <folder>] [--render-worker <mitcad-render>] [--no-render] [--no-rows] [--jobs N]
tools/libraries/<folder>/designs.json the designs kept as command scripts, and their manifest entries
```

- `make-parts-library.py` makes the library: first the fasteners, then
  the Build components into the same manifest (`--merge`), then the
  designs kept as command scripts ([Designs kept as command
  scripts](#designs-kept-as-command-scripts)), then one `LICENSE`,
  `README.md` and `SOURCES.md`. Then it checks the folder.
  `--out` is a clone of the components repository, so that its versions
  stay. `--commit` records the result on top of them and tags it. The
  default tag is `v2.14.0`, the next version to publish. 2.14.0 adds the
  connections of slot profiles (mitcad#7472), set, button, pan, shoulder,
  tapping and thumb screws and fine pitch sizes (mitcad#6003, mitcad#6122),
  hexagon flange screws, smooth and serrated (mitcad#8143),
  the fasteners' option Material (mitcad#6242, mitcad#6333) and the machine
  elements drawn from standards' dimensions (mitcad#6750). 2.13.0 added the
  inch hex cap screws, hex nuts and plain washers (mitcad#3195), the US
  dimensional lumber in
  nominal inch sizes (mitcad#3210), the slot connectors' hole frames
  (mitcad#3653) and the metal Build parts' materials (mitcad#3660,
  mitcad#3675). 2.12.0 gave every
  part cut to length a length option with its stock lengths (mitcad#1950).
  2.11.0 added the
  square and rectangular steel tubes to ASTM A500 (HSS) in inch sizes and
  the square and rectangular steel tubes of a typed size; the library's
  `README.md` lists what each recent version added.
- A version is tagged once. With `--commit`, each of the three
  generators refuses a `--version` whose tag (`v<version>`) the
  repository in `--out` already has. It names the tag and stops before
  it makes anything, so a published version never gets other contents.
  Fetch the clone's tags first, and give the next version. A folder that
  is no git repository of its own has no tags
  (`tools/libraries/library_tags.py`; test `cli.library-tags`).
- `make-fastener-library.py` builds the fasteners from the standards'
  dimension tables. Each screw, nut and washer has the option Material, which
  sets its physical material and appearance, and each fastener has a
  rendered preview ([Previews](#previews)). `--jobs N` makes N parts at the
  same time (default 1). The library is the same for every N. A change to a
  design is one `mitcad-cli run`, whose own report (`--json`) tells what it
  made; the design is not opened again to look (mitcad#7010).
- `make-profile-library.py` makes the Build components
  ([The Build components](#the-build-components)).
- The group files' `connections` (`profiles/connections.json`) are the
  manifest's, checked by the generator (a source, no unknown field, a
  profile that takes them; `cli.library_connections`, and with the real
  kernel on the library's own profiles `cli.build_connections`). One whose part or
  screw is not in the library is left out with a message. Each gets a
  picture of two profiles joined by it, cut open so that the connector and
  the screws show.
- `connector_holes.py` (mitcad#3653) reads the through holes of each slot
  connector's faces from the supplier's STEP file. The faces are those
  its fasteners go on. With `--write`, it lists one hole frame per hole
  in the group files: in `frames`, `build.frames` and the entry's
  `fasteners[].frames`. A hole is read from the inner loops of the flat
  faces parallel to the face, on it and up to 20 mm behind it. Loops
  that overlap make one hole. The narrowest of them, 3.9 mm to 14.5 mm
  across, is its bore: its extent gives the centre and size. A loop on
  the face alone is a recess or a groove, not a hole.
  `make-profile-library.py` reads the same holes when it makes a part.
  It warns of a hole frame that lies on none of them, and of a face with
  holes and no hole frames. Sources placed by `place` or by
  transformations are not read; their fasteners stay on the face frames.
- Each of these two makes a library `mitcad-parts` of its own components on
  its own. Their tests do this. With `--merge`, each keeps the other's
  components in the manifest at `--out`.

### Designs kept as command scripts

A configurable design whose geometry is all MitCad's own (no supplier's
file) is kept in the repository as data: a **command script**, the JSON
list of model commands that `mitcad-cli run` takes
([reference/core.md](../core/model-api/src/reference/core.md#scripts)), which makes
the design on a new document: its tables, parameters with their form
fields, features, bindings, mount frames and configurations. A folder of
`tools/libraries` with a `designs.json` holds such designs (mitcad#2691):

```json
{"categories": [{"id": "storage", "name": "Workshop/Storage"}],
 "sources": "SOURCES.md",
 "components": [{"id": "cable-box", "script": "cable-box.json", "name": "Cable box",
                 "category": "storage", "designation": "Cable box {Width}x{Depth}",
                 "description": "A cable box of any size.", "keywords": ["box"], "license": "MIT"}]}
```

`tools/libraries/script_designs.py` builds them. For each component it
runs the script (`run --save`) and refuses the design when a feature
fails, also in any of its configuration rows (each row applied in turn;
`--no-rows` leaves that out); `--jobs N` makes N designs at the same time. It makes the manifest entry with `library
add` in a library of its work folder, so that the mount frames are listed
as the application lists them (with the numbers their expressions give in
the design's default row), renders a preview with the threads modeled
when a render worker is there, and copies the entry, the design and the preview into the library
at `--out`. An entry with `"threaded": true` is refused without a thread
feature in its script, and when its picture could not show the thread.
The entry takes `description` and the other fields of
`designs.json`; the folder's categories join the library's, and its
`SOURCES.md` becomes a section of the library's. Nothing in the step
knows what the designs are. On its own it adds them to a library of
one's own (`mitcad-cli library init` first). Test:
`cli.gridfinity_library` ([The Gridfinity
designs](#the-gridfinity-designs) lists what it checks).

**Which folders go into the parts library (mitcad#4435).**
`make-parts-library.py` builds only the folders that its list
`PARTS_DESIGN_FOLDERS` names (none at 2.14.0), not every folder with a
`designs.json`. A folder with a `designs.json` that the list does not
name is left out, and the generator prints `<folder>: left out, not a
folder of the parts library's designs`. Such a folder given with
`--designs` is refused before anything is made. Thus a new folder of
designs that is published elsewhere never goes into the parts
repository by default. The Gridfinity designs are such a folder: MitCad
Cloud's Community library publishes them under the MitCad account. So
are the pneumatic cylinder designs (`tools/libraries/pneumatic-cylinders`,
mitcad#4955).
Test: `cli.parts-library-folders`
(`tools/cli/parts-library-folders-test.py`): a folder outside the list,
and the Gridfinity folder, are left out and refused with `--designs`.
A dry generation of 2.14.0 (its generators, the library index and the
library check replaced by stand-ins) has no `gridfinity/` folder, no Gridfinity design
or preview, and a manifest, `README.md` and `SOURCES.md` without them.

### The Gridfinity designs

Gridfinity is an open modular storage system: bins of 42 mm cells and 7 mm
height units stand in the sockets of a baseplate. MitCad has it as five
configurable designs of its own, which MitCad Cloud's Community library
publishes as a library under the MitCad account (not the parts library,
mitcad#4435; `script_designs.py --designs tools/libraries/gridfinity`
builds that library's folder). They are made only of what any design
can use: typed and published parameters with labels and help, parameter
groups as the form's sections, defaults by formula, a design table read
with `XLOOKUP`, options, rules and rows, `suppressed_when` bindings,
ruled lofts, extrusions, rectangular patterns, a table pattern, a move
and Remove Body by option, and mount frames whose values are expressions.
The scripts are in `tools/libraries/gridfinity` (`gridfinity-bin.json`,
`gridfinity-baseplate.json`, `gridfinity-drawer.json`,
`gridfinity-case.json`, `gridfinity-lidded-bin.json`), written by
`generate.py`; the test below fails when a script is not what it writes.

A design opens with its bodies alone (mitcad#5614): its sketches hide as
features use them, and `generate.py` hides its construction planes and
axes (the stations' planes that host the profile sketches, the case's
hinge planes and axis) with `set_feature_visible` after its last feature
(`Script.hide_construction`), so the published file stores them hidden.
Its mount frames (the base, foot and grid frames) hide the same way
(mitcad#5865): a joint origin is drawn as a plane square, which beside
the body looks like a second, misplaced one. Place Component finds a
design's mount frames by their mount, shown or not, and placing the
design gives its component mount frames of its own in the assembly.

**Credit.** The dimensions and the logic of how bins and baseplates fit
are taken from gridfinity-rebuilt-openscad (MIT licence, Kenneth Hodson,
Arthur Moore and contributors; `src/core/standard.scad` and
`src/core/gridfinity-baseplate.scad`). No code of it is copied; the
values, their sources and MitCad's own choices are listed in
`tools/libraries/gridfinity/SOURCES.md`. No third-party Gridfinity models are in the
repositories.

**The system as data.** Each design has the table `Grid_Systems`, one
row per grid system (`Gridfinity` for now): the pitch, the height unit,
the gap, the foot's, the socket's and the stacking lip's profile
stations, the corner radii, the magnet and screw holes, the thinnest wall
and the divider. Its parameter `System` names the row, and every
dimension is an `XLOOKUP` of it (`Pitch = XLOOKUP(System;
Grid_Systems.System; Grid_Systems.Pitch)`), so that another system is a
row, not another design.

**Gridfinity Bin** (`gridfinity-bin`, designation `Gridfinity Bin
{Width}x{Depth}x{Height}`). Centred on the origin, the feet's bottom at
z = 0.

| Group | Options |
|---|---|
| Size | Width, Depth (cells), Height (7 mm units); Inside height and Outside height shown beside them (`Inner_H`, `Outer_H`, by formula) |
| Base | Base (feet or flat), Holes (none, magnets, screws, both), Half grid, Holes in the corners only; Baseplate (a note, shown for a flat base, that it does not fit a baseplate) |
| Walls | Stacking lip (standard, flat top, none), Lip notches, Wall, Floor and Divider thickness |
| Interior | Custom compartments, Compartments across and deep (Dividers X and Y), Scoop, Label shelf |

- The body is the outline (42 n − 0.5 mm, corner radius 3.75 mm)
  extruded from the top of the feet. One foot is a ruled loft through
  the four stations of the foot's profile, patterned over the cells (21 mm
  ones with Half grid). The stacking lip is a ruled loft cut through its
  stations; Lip notches add a tongue in the lip at each inner grid line,
  the shape two neighbouring baseplate sockets leave between them, so
  that a smaller bin stacked on top keeps to its cells.
- Wall thickness is by formula, `if(Height < 8; Wall_Min; if(Height < 16;
  1.2 mm; 1.6 mm))` (0.8 to 3 mm); Floor thickness is thick enough for
  the deepest hole; Divider thickness is the table's divider. A value
  typed in its place overrides the formula, and a reset brings it back.
- Compartments are one pocket from the floor up, patterned Compartments
  across by deep, or (Custom compartments) one per row of the design's
  table `Compartments` (`X`, `Y`, `W`, `H` in cells) by a table pattern
  whose first row is the pocket itself. The scoop runs along the front
  wall, the label shelf along the back wall.
- Rules: half grid takes holes in the corners only; a flat base has no
  half grid; lip notches need a lip and more than one cell (each adjusts
  the option it restricts); the holes need a thick enough base and a label
  shelf needs room (each refuses with its message).
- Rows: `1x1x3`, `1x1 Small Parts`, `2x1x6 Dividers`, `1x2x3 Half Grid
  Magnets`, `2x3x6 Magnets`, `3x2x6 Notched`.
- Its `foot` mount frame is in the middle of the bin, 4.65 mm (a socket's
  profile) above the feet's bottom, z down; its `footprint` is `[Width,
  Depth]` and its `pitch` `[Pitch, Pitch]`. Placed on a baseplate's grid,
  the bin seats in the sockets with the clearance between the foot's and
  the socket's profiles, nothing overlapping.

**Gridfinity Baseplate** (`gridfinity-baseplate`, designation
`Gridfinity Baseplate {Width}x{Depth}`): Width and Depth in cells, Holes
(none: open sockets 5 mm high; magnets, screws or both: a floor of 3.6 mm
under the sockets with the holes in each cell's corners). Its corner is at
the origin, its cells along +X and +Y. A socket is a ruled loft cut
through the socket profile's stations, 0.1 mm inside its cell so that a
flat of 0.2 mm stays on the ridges, patterned over the cells. Its `grid`
mount frame is on the plate's top at the corner, `cells` `[Width, Depth]`
and `pitch` `[Pitch, Pitch]`. Rows: `3x2`, `3x2 Magnets`, `4x3`, `5x4
Magnets`, `4x4 Screws`.

**Gridfinity Drawer Baseplate** (`gridfinity-drawer`, designation
`Gridfinity Drawer Baseplate {Drawer_W}x{Drawer_D}`): the drawer's inside
Drawer_W, Drawer_D and Drawer_H, Padding (both sides, cells at the start,
cells at the end) and Holes. Its cells are `floor(Drawer_W / Pitch)` by
`floor(Drawer_D / Pitch)`; the plate fills the drawer and the leftover
(shown as Leftover across and deep) is its padding; Highest bin is the
tallest bin with a lip the drawer's height takes. The grid frame starts
after the padding. Bins go on it with Place Component.

**Gridfinity Carry Case** (`gridfinity-case`, designation `Gridfinity
Carry Case {Width}x{Depth}x{Height}`). MitCad's own design: no case
generator with a licence MitCad can follow was found, so only the grid's
values come from the table `Grid_Systems` (the sources and MitCad's own
choices are in `SOURCES.md`). Centred on the origin, its bottom at z = 0.

| Group | Options |
|---|---|
| Size | Width, Depth (cells), Height (the tallest bin it holds, 7 mm units, its lip included); Inside height, Outside width, depth and height shown beside them |
| Shell | Wall thickness, Magnet holes, Floor thickness (by formula, thicker for the magnets), Corner radius (by formula, the wall and 4 mm) |
| Lid | Show (closed, open, shell only, lid only), Lid depth, Lid thickness, Hinge, Pin hole, Latches, Handle |

- The shell is the outline extruded to the rim, with a tongue of half the
  wall round the rim and the inside cut from the grid's top up. Its floor
  has a baseplate's sockets (a ruled loft cut, patterned over the cells)
  and optionally magnet holes. The lid is the outline from the rim up,
  its inside the shell's, with a recess round its rim over the tongue.
- The hinge is knuckles along the back wall's straight part, the shell's
  under the rim and the lid's over it, alternating, with a pin hole
  through them all. Latches are a catch on the shell's wall and a tab
  with a window on the lid, one in the middle of the front or two from
  four cells across, on the back too without a hinge. The handle is a
  bridge on the lid's top.
- Show turns the lid half a turn about the hinge's axis (Open: a Move,
  suppressed otherwise) or removes one body (Remove Body), so that the
  shell and the lid can be placed or printed alone.
- Rules: a handle needs three cells across and Open needs a hinge (each
  adjusts the option); the lid takes the tongue, the shell keeps a wall
  over the grid, the corner radius fits the wall and the grid, magnets
  need a thick enough floor and the hinge fits the lid (each refuses with
  its message).
- Rows: `4x3x6`, `6x4x6`, `8x5x9`, `3x2x6 Magnets`, `2x2x3 Plain`.
- Its `base` mount frame (face, planar) is in the middle of its underside;
  its `grid` frame is at the first cell's corner on the grid's top inside
  the case, `cells` `[Width, Depth]` and `pitch` `[Pitch, Pitch]`, so bins
  go in with Place Component as on a baseplate (no grid frame with the lid
  alone).

**Gridfinity Lidded Bin** (`gridfinity-lidded-bin`, designation
`Gridfinity Lidded Bin {Width}x{Depth}x{Height}`, mitcad#7933). MitCad's own
design: a bin with a lid of its own on a printed hinge, which snaps shut and
is printed in one piece. Centred on the origin, the feet's bottom at z = 0,
the hinge at the back (+y), the latch at the front. Its two components, Bin
and Lid, are joined by the revolute joint `Lid turns`.

| Group | Options |
|---|---|
| Size | Width, Depth (1 to 6 cells), Height (7 mm units, the closed lid included); shown beside them Inside height, Outside height, Room behind, lid open (`Open_Room`) and Height, lid upright (`Print_H`) |
| Lid | Lid top (flat, stackable), Label place, Shown (closed, open, for printing), Hinge clearance |
| Base, Walls, Interior | the Gridfinity Bin's, without its stacking lip, scoop and label shelf |

- The bin's feet, holes, floor, walls and compartments come from the same
  functions of `generate.py` as the Gridfinity Bin's (`base_options`,
  `cell_parameters`, `bin_body`, `bin_feet`, `bin_holes`,
  `bin_compartments`, `bin_frames`).
- Closed, all of it is inside the bin's own cells and as high as a
  Gridfinity Bin of the same Height; the rim of a stackable lid is a stacking
  lip on top of that. So the Carry Case's and the Drawer Baseplate's heights
  hold for it.
- **The hinge.** A ridge along the inside of the back wall carries the bin's
  knuckles, two for each cell of the width; the lid has one more and the pin,
  one with it. The knuckles, 7 mm across, touch the back's line and the lid's
  top from inside. 0.4 mm are free round the pin and between the knuckles. The
  joint goes from 0 to 110 degrees; `Shown` sets where it rests (closed 0,
  open 110, for printing 90). With a bin of the same height right behind it,
  the lid opens to about 97 degrees and leans on that bin.
- **The latch.** A piece of the front wall, 12 mm wide, stands free on its
  root and has a catch on its top that reaches 0.9 mm over a bar of the lid.
  Pushed in 1.1 mm with a thumb it lets the lid go; a wall behind it stops it
  at 1.2 mm. One, or two from four cells across. The parameter `Latch_Strain`
  has the strain at its root (0.7 to 0.83 % in the rows), which a rule keeps
  at 1.0 % at the most.
- **Printing.** Shown *For printing* the lid stands upright, and neither
  component needs supports. The bin has a [print
  orientation](../core/model-api/src/reference/printing.md#a-bodys-print-orientation),
  the design's down; the lid has none, so the component picked in 3D Print
  goes as one object with the lid in its place. A bin that stands closed in a
  design is printed closed: MitCad does not say so, and the design's
  description, the help of Shown and the user guide do. An inserted bin starts
  Flexible; a lid driven or dragged there keeps that position of its own, which
  Shown does not change, until the placement is made rigid.
- Rules: half grid takes holes in the corners only and a flat base has no half
  grid (each adjusts); a flat base has no holes; the holes need a thick enough
  base; the latch needs height (3 units are too low); the hinge needs room at
  the back, which many compartments deep do not leave (each refuses with its
  message).
- Rows: `1x1x4`, `1x1x6 Stackable`, `2x1x4 Label`, `2x1x6`, `2x1x6
  Stackable`, `2x2x6`, `3x2x6 Compartments`, `4x2x6 Stackable Magnets`.
- Mount frames: `foot` and `base` as the Gridfinity Bin's; a stackable lid has
  a `grid` frame, in the component Lid, at its first cell's corner and so high
  that a bin placed on it stands in the rim as in a stacking lip.
- The clearances, the latch's numbers and the guides they come from are in
  `SOURCES.md`. Nobody has printed it yet.

**Test.** `cli.gridfinity_library` (`tools/cli/gridfinity-library-test.cmake`,
the scripts in `tools/cli/tests/gridfinity`) builds the five designs into
a library, checks it, and opens and configures each design (`bins.json`,
`baseplate.json`, `drawer.json`, `case.json`, each first checking that
the opened design shows no construction plane, axis or point and no
sketch in the `timeline` query, mitcad#5614: the case closed, open,
without a hinge and on a narrower grid with nothing overlapping, and its
rows). In the library's folder it stacks bins
linked with their options on a bin with lip
notches (`seated.json`), and places them on the grid by their foot frames
(`place.json`), and seats bins in a closed 3 x 2 x 6 carry case under its
lid without overlapping (`case-seated.json`). It puts a 3 x 2 baseplate and bins 1x1x3, 2x1x6 and 1x2x3
seated in its sockets, nothing overlapping, on a print plate each, and exports them as one 3MF.
The cmake script reads the four plates in that file (`export.json`). Last
it edits the bin. A pocket cut into the floor of the first compartment
stays when Width goes from 2 to 3. Wall Thickness typed as 2 mm keeps the
outside and thickens the walls, and clearing it brings the formula back
(`edits.json`).

The parts that do not depend on each other run side by side (mitcad#8044):
`script_designs.py --jobs 4` makes four designs at a time, then four
processes of the cmake script (`-DPART=opened`, `case`, `lidded`, `placed`)
run the scripts, and the test's `PROCESSORS` books four cores. The 7 x 6
baseplates and the 6 x 6 lidded bin, whose times are limited or told, run
alone before them, and the library is committed and fetched after them.

The lidded bin (mitcad#7933) is opened (`lidded-bin.json`): its boxes, no
overlap closed, at 45 and 90 degrees and open, the joint's limits, the gaps
of its hinge, the overlap of its latch, no overhang *For printing* but the half
millimetre between two feet, and each refusal. `lidded-6x6.json` sets it to
6 x 6 cells, and the test tells the time of that. `lidded-placed.json` puts it
on a baseplate, into the carry case and under another bin. `lidded-moved.json` drives, drags and plays the lid of one
with another right behind it.
`lidded-export.json` sends one *For printing* to a 3MF, which
`tools/cli/gridfinity-lidded-bin-3mf.py` reads back: one object, the bin on the
bed and the lid upright on it. Last the library is committed and
fetched, and a lidded bin inserted from it is one row of the bill of materials.

A 7 x 6 baseplate recomputes within a few seconds (mitcad#2866): the test
sets the baseplate to 7 x 6 cells, open (`baseplate-7x6.json`) and with
magnet and screw holes (`baseplate-7x6-holes.json`). It runs each with
`--timings` and adds up the steps' times. Each run stays under 20 seconds,
a generous limit for a loaded test machine. On a failure the message lists
every step's time and each feature's time in the last recompute.

**The usability review's pictures on Linux** (mitcad#2866):
`tools/ui-gridfinity-review-look.sh <dir>` builds the designs into a library
of its own and captures the windows the designs use. These are Insert from
Library on the bin, Place Component's card with the bin's form, the
Edit Options card, the Configuration panel with the baseplate's form, and
Edit Parameters' Parameters and Form tabs. Form Properties is captured too.
Each is taken in the Floating and Docked layouts, in a narrow and a wide
window, on the light and dark themes, on a hidden display
(`tools/ui-scripts/gridfinity-review-library.mitcad-ui`,
`gridfinity-review-design.mitcad-ui`). The lidded bin is taken in the 3D view
(`gridfinity-review-lidded.mitcad-ui`, on the design made from
`gridfinity-review-lidded.json`): closed, open, for printing, with a bin on its
stackable lid, among neighbors, and its hinge and its latch close and cut
across. It is a one-off look, not a test. The
UI tests `tools/ui-gridfinity-review-pictures-<layout>-<width>-test.sh` (four:
floating or docked, narrow or wide) run it in the checks (mitcad#5767), each for
its light and dark variant, with the test's log folder as its folder. A reviewer judges the pictures against
[ui-conventions.md](ui-conventions.md).

So that each picture shows what it is for (mitcad#5577): Insert from
Library is taken a second time scrolled to the end of its details (Linked
or Copy; the form is on the card, mitcad#6923), and Place Component's and
Edit Options' cards are
taken scrolled too (the `-lower` picture, and the cards' `-walls` and
`-interior` ones below: in the narrow window the top shows only Preset
and the headings). The hidden
display draws no title bars, so `<dir>/dialog-titles.txt` names the window
of each dialog picture by its title, from the test driver's log. The
review library has no render worker for the studio pictures: the bin, the
lidded bin, the baseplate and the drawer baseplate get a thumbnail made from their 3D view
(all four in one start of MitCad, mitcad#7640: `gridfinity-review-thumbnail.mitcad-ui` and
`tools/libraries/view_preview.py`, as Publish to Library takes a preview
from the view), and the carry case is left without one, so Insert from
Library shows a design without a thumbnail beside those with one.

So that the pictures can be judged (mitcad#5612): the wide Docked variant
opens the Command panel 480 px wide (its remembered width), so it shows a
wide Docked card; the narrow one keeps the 300 px it opens with. The
cards' second and
third pictures are scrolled to the end of the Walls section and of the
Interior section (`-walls`, `-interior`), where the logs tell of elided
labels. A picture that a scroll left unchanged (the whole form in sight)
is moved to `<dir>/same/` and named in `<dir>/same-pictures.txt`. The
wide dialogs are asked for 1600 x 1000 (the narrow ones keep their least
size), and Form Properties, whose size is its own, is kept in the narrow
variants only. Edit Parameters is also taken as it opens, at its default
1200 x 530, before that resize (`edit-parameters-default`, mitcad#5896:
the width its columns are fitted for), in the narrow variants only; the
look checks that the picture is 1200 px wide. Each variant has a settings
folder of its own (mitcad#6162), as the Parameters window otherwise reopens
at the size the variant before left it at. The review library has an author and a web address, so its
attribution reads like a published library's. The thumbnails are Publish
to Library's own preview (the test driver's `save-library-preview`): the
bodies alone, fitted, laid over the tiles' background.

Edit Parameters is taken a second time with a parameter's row selected
(`-selected`, mitcad#5852): one click on the Depth row's Name, the table
focused, so that the selected row's band can be judged. The look fails
when that picture is the same as the one before the click.

Not in these designs yet: half cells of a drawer's leftover, wall and
floor patterns, labels as separate pieces, a frame of its own for each
compartment, a split for the print bed, a warning (rather than a note)
for a flat base, and for the carry case a print orientation for the lid, a
hinge that moves (a joint between the shell and the lid) and the pins and
magnets in a bill of materials. The ticket mitcad#2691 tracks them.

### The pneumatic cylinder designs

MitCad has configurable designs of the standard pneumatic cylinders,
kept as command scripts in `tools/libraries/pneumatic-cylinders`
(mitcad#4955) and published, as the Gridfinity designs are, as a library
of MitCad Cloud's Community library (not the parts library:
`PARTS_DESIGN_FOLDERS` leaves the folder out). `generate.py` writes the
scripts; `SOURCES.md` lists the standards, which values are theirs and
which are MitCad's own; the folder's `LICENSE` is MIT.
The Community library's `pneumatic-cylinders` (0.1.0: mitcad#5111) is
built as Gridfinity's: `mitcad-cli library init <dir> --id
pneumatic-cylinders --name "Pneumatic cylinders" --license MIT`, then
`script_designs.py --designs tools/libraries/pneumatic-cylinders` with a
render worker; the folder's `LICENSE` and `SOURCES.md` are copied into
the library folder, and the manifest's `sources` names the standards.
The version is `library_version` in the folder's `designs.json`, which
`script_designs.py` writes into the manifest when it builds that folder
alone (mitcad#6271); its section in `CHANGES.md` is the text of the
version's notes. A change of the designs after a version is published
raises it.
The designs refer to no stored B-rep files (they are built from
primitives), so the folder has no `.mitcad/brep` to send.

| Design | Script | Designation | Bores | Frames |
|---|---|---|---|---|
| ISO 15552 Cylinder | `iso15552-cylinder.json` | `ISO 15552 cylinder {Bore}x{Stroke}` | 32 to 125 | `front`, `rear` (face), `rod` (shaft, on the Rod) |
| ISO 6432 Cylinder | `iso6432-cylinder.json` | `ISO 6432 cylinder {Bore}x{Stroke}` | 8 to 25 | `front` (face), `clevis` (hole, revolute), `rod` |
| ISO 21287 Compact Cylinder | `iso21287-cylinder.json` | `ISO 21287 compact cylinder {Bore}x{Stroke}` | 20 to 100 | `front`, `rear`, `rod` |
| ISO 15552 Foot Mounting | `iso15552-foot.json` | `ISO 15552 foot mounting {Bore}` | 32 to 125 | `cylinder`, `base` (face), `hole_1`, `hole_2` (hole with `diameter`, on the base) |
| ISO 15552 Flange Mounting | `iso15552-flange.json` | `ISO 15552 flange mounting {Bore}` | 32 to 125 | `cylinder`, `mount` (face), `hole_1` to `hole_4` (hole with `diameter`, on the mount face) |
| ISO 15552 Rear Clevis | `iso15552-rear-clevis.json` | `ISO 15552 rear clevis {Bore}` | 32 to 125 | `cylinder` (face), `pin` (hole, revolute) |
| ISO 15552 Rod Clevis (ISO 8140) | `iso15552-rod-clevis.json` | `ISO 15552 rod clevis {Bore}` | 32 to 125 | `rod` (hole), `pin` (hole, revolute) |
| ISO 15552 Rod Eye (ISO 8139) | `iso15552-rod-eye.json` | `ISO 15552 rod eye {Bore}` | 32 to 125 | `rod` (hole), `eye` (hole, revolute) |

- **The standard as data.** Each design has its standard's table
  (`ISO_15552`, `ISO_6432`, `ISO_21287`, `ISO_15552_Mountings`), one row
  per bore, and every dimension is an `XLOOKUP` of the option Bore, whose
  `values` are the table's bores. A cylinder's other option is Stroke (a
  length, 1 to 2000 mm, default 100 mm); its rows are each bore at 100 mm
  and the smallest at 50 mm, an open table. A mounting's rows are its
  bores, a closed table.
- **The motion.** A cylinder's root holds no bodies of its own, the
  components Barrel (grounded) and Rod, and the slider `Rod stroke` along
  z from the Barrel's origin plane to the Rod's, `limits: {tz: {min: 0,
  max: "Stroke", rest: 0}}`. It has no `parts`, so that it is inserted as
  a design linked with its components and options ([Joints of library
  parts with options](../core/model-api/src/reference/assemblies.md#joints-of-library-designs-with-options)):
  one component, read only, a Purchased line in the bill of materials
  when it comes from the library, Flexible by default; its rod is driven
  by Drive Joint, drags, Animate and motion study keys for the flexible
  occurrence, within the Stroke its options give.
- **The frames.** The covers' face frames are the root's, `front` first
  (the one Place Component takes by default); the rod end's `rod` frame
  is the Rod's, at the shoulder, z towards the tip, so that, inserted, it
  rides on the Rod ([reference/linked-designs.md](../core/model-api/src/reference/linked-designs.md#a-design-linked-with-its-components)):
  a rod clevis or a rod eye joined to it follows the rod. The mountings'
  frames meet the cylinder's face to face (a mounting's `cylinder` frame
  on a cover's frame, a rod clevis's `rod` hole frame on the `rod` shaft
  frame). The foot's and the flange's hole frames lie at their own mounting
  holes on the face they stand on, z out of it, with the holes' diameter
  (`Foot_Hole`, `Flange_Hole`): with that face they are a mount setup, so
  that Build's Mount Component puts them on a profile at once
  (mitcad#6095).
- **The values checked** (mitcad#5108): every table value was checked
  against the standards' dimension tables (ISO 15552, ISO 21287, ISO 6432,
  ISO 8140, ISO 8139) and the ISO 15552 mountings' against makers'
  catalogue tables; where a standard gives only a largest or a least value
  the table holds one within it, and `SOURCES.md` names what was checked,
  what changed and what is MitCad's own. The slider moves the rod out of
  the front cover along +z as its value grows from 0 to Stroke; the
  covers' face frames point out of their faces, the `rod` frame towards
  the rod's tip, and the turning frames (the ISO 6432 `clevis`, the
  mountings' `pin` and `eye`) along their pins: a frame on a sketch point
  has the component's axes, so these are turned by a frame override to
  the sketch plane's normal, the axis a revolute joint turns about.
- **The geometry** is box and cylinder primitives whose places and sizes
  are expressions (no sketches but a hexagon nut's and points for the
  turning frames and the mount holes' frames): the covers or the body with the mounting holes'
  core holes, the bore, the rod's hole, a port in each cover; a piston
  that leaves the stroke and 1 mm in the bore, the rod and its thread.
  The rod's end, the mounting holes, the ports, the round cylinder's nose
  and nut, the rod clevis and the rod eye have cosmetic thread features
  whose sizes follow the bore (mitcad#6716).
  The pictures show the cylinders with the rod half out (`preview`'s
  commands drive the slider to half the stroke) in their aluminium and
  steel finishes.
- **The materials** (mitcad#6271). Every body has a physical material with
  its density, Young's modulus and Poisson's ratio, its look following it
  (`MATERIALS` and `Script.make_of` in `generate.py`): the ISO 15552 and ISO
  21287 barrels EN AW-6063 T5, the ISO 6432 barrel stainless steel 1.4301,
  the rods C45 (ISO 15552) and 1.4305, the rear clevis EN AC-46100, the nut
  and the other mountings unalloyed steel. The standards fix no materials: these
  are typical of makers' catalogues, and `SOURCES.md` gives each
  value's kind of source and the strengths left empty for want of one.
  There is no option Material: a cylinder is ordered by its bore and
  stroke. A look or a material set by hand on an inserted cylinder stays at
  Update Link ([Materials of inserted
  components](../core/model-api/src/reference/linked-designs.md#materials-of-inserted-components)).

**Test.** `cli.pneumatic_cylinders_library`
(`tools/cli/pneumatic-cylinders-library-test.cmake`, the scripts in
`tools/cli/tests/pneumatic-cylinders`) builds the eight designs and every
row into a library and checks it. Its
`tools/cli/pneumatic-cylinders-materials-test.py` fails when a body of any
design has no material of its own, checks each one's name and density, the
masses of an inserted cylinder's aluminium and steel bodies, and Update
Link from the designs without materials (mitcad#6271). In the library's folder the test inserts each
cylinder with its options, finds its frames (the rod end's on
`Cylinder:1/Rod:1`) with their places and directions, checks the Rod's
box retracted and at the stroke (out of the front along +z, mitcad#5108),
drives the rod to the stroke, is refused 1 mm past
it, and after a longer stroke drives it further (`stroke-15552.json`,
`stroke-6432.json`, `stroke-21287.json`). It places an ISO 15552 cylinder
on a plate by its rear frame and inserts a rod clevis and a flange
(`mount-a.json`, which also checks the rod clevis's `rod` and `pin`
frames), reads the frames' joint origins from the inserts'
answers, joins the clevis to the rod end's frame and the flange to the
front frame without overlaps, and drives the rod: the clevis follows it
to the stroke and back, the rod's thread in the clevis's the only
overlap and a threaded joint (`mount-b.json.in`); a motion study keyed for the
flexible occurrence moves the clevis and holds at the stroke
(`study.json.in`). It puts the foot and the flange for the bores 32, 63
and 125 on a profile with `build_mount` and no mount setup step
(`mount-profile.json`): each lies on the face with its holes, and the
profile gets 2 and 4 holes at the standard's spacing, for M6, M8 and M14
screws.

Not in these designs yet: bores of ISO 15552 over 125 mm, ISO 15552's
other mountings (trunnions, clevis brackets), cushioning screws, sensor
slots and tie rods, the ISO 6432 front
mounting parts, and the cylinders' joints between their parts when
inserted with `parts`.

### Previews

This section tells how the library's pictures are made.

**Fasteners.** The fasteners are the ISO and inch screws, nuts and washers, and
the Build components whose `build.role` is `fastener` or whose category is
one of nuts, screws, washers, bolts, nails or fasteners (such as
`nuts`, `screws` and `wood-fasteners`). The generators render them
with `mitcad-cli render` ([rendering.md](rendering.md#final-render))
in one studio setup, `STUDIO` in `tools/libraries/library_previews.py`.

The studio turns a copy of the design so that the component's axis is Z,
with its head up. The axis goes along a long component's longest extent, or
across a flat component's thinnest. The head is on the side that the component's
mass lies on. A group file's `"preview": {"up": [x, y, z]}` names the
axis instead. A design made of components (a pneumatic cylinder: its Barrel
and its Rod on a slider) is measured where its occurrences place its
bodies, a rod driven out by the entry's `preview` commands included, and
turned by a move of the occurrences placed in its root (the grounded ones
too), its root's own bodies by a move of them (mitcad#5111). Before, the
turn of its bodies failed, as a feature moves only the bodies of its own
component, and the camera was fitted to the bodies in their components'
coordinates: the cylinder stood on end, cut off. Test:
`cli.pneumatic_cylinders_preview`
(`tools/cli/pneumatic-cylinders-preview-test.py`, no render worker
needed: each cylinder staged, lying after the turn, the camera on the
middle of what is staged). The camera sees the component in perspective from three times
its size away, from the front right and above: 25 degrees for a long
component, 35 for a compact one, 50 for a nut or a washer. A component at least
2.2 times longer than wide lies across the tile.

The render settings are:

- The `studio` environment, its strength by the rule below
- Three softboxes. They are area lights in the component's frame. The component
  sizes them. Their power is set so that each gives the same light on
  every component, by the rule below. Each is placed where the camera sees it mirrored: a
  broad key streak along the left of a shank and a head's side, and a
  narrow rim streak near their right edge. These come from lights
  below the component, as a cylinder seen from above mirrors. A small
  softbox is mirrored in part of a head's top.
- No ground
- The `neutral` view transform, its exposure by the rule below
- 64 samples, denoised, with Cycles' fixed seed and no time limit
- 512 x 512 pixels with a transparent background

**Light and dark components.** The studio has two strengths of the same
lights (mitcad#8140), as one strength does not suit both: a light component
(zinc plating, light paint) is nearly white on the nearly white background
in the strong lights, and a dark one (black oxide, dark plastic, rubber)
loses its shape in the soft ones.

| Lights | `studio` environment | Exposure | Softboxes |
|---|---|---|---|
| Strong: every component's first render | Twice its strength | A quarter stop brighter | Full irradiance |
| Soft: a light component | Its own strength | As it is | Half the irradiance |

The rule is fixed, and no component has a setting for it. The generator
renders the component in the strong lights and measures the picture's
contrast ratios against the background (`standing`). The median tells the
three cases apart:

| Median contrast in the strong lights | Component | Lights |
|---|---|---|
| Less than 2:1 | Light | Soft |
| 2:1 or more, less than 3:1 | Light when more than 20 % of its pixels are under 1.3:1 | Soft when it is light, else strong |
| 3:1 or more | Dark | Strong |

The nearly white pixels of a dark component do not count, because they are
the softboxes that a glossy metal mirrors. A component that stands out by
both limits is not made darker either: a zinc plated wood screw (2.2:1, 18 %
of its pixels under 1.3:1) looks like dark steel in the soft lights.

The generator renders a light component again in the soft lights and
keeps that picture. Every other component keeps its first picture. A light
component thus takes two renders. The limits and both strengths are in
`STUDIO` (`light_component`), so a change of them renders every picture
again.

The generator lays the render over the tiles' background (sRGB 246,
247, 249, that of the drawn pictures). It crops the render to the component
with 6 % around it. Then it averages the picture down to 256 x 256, an
RGB PNG of a few tens of KB. The component picker and Insert from Library
show that plain light background see-through (mitcad#5851,
`pictureOnTile` in `app/library/PartGridLook`), so that the picture sits
on the dark theme's tile too, and a selected tile's band shows around the
design: the regions of it that reach the picture's border and the openings
of it inside the design of at least a few pixels (a baseplate's cells) are
see-through, a smaller spot of its colour (a highlight) stays, and the
design's smoothed edge is unmixed from it, so that no light fringe stays. A
picture that is see-through already, or whose background is not plain and
light, is shown as it is.

**Finishes.** A fastener's surface is its `appearance`. A screw's, a nut's
or a washer's follows its option Material: plain steel is black oxide, and a
zinc plated, a yellow-chromate plated or a stainless one has that look. The
picture shows its default row: the ISO socket screws (ISO 4762, ISO 10642)
are black oxide, and the other components of the library's first versions,
the inch ones too, zinc plated steel. A Build fastener without an
`appearance` gets one by what its name, part number or id says: `stainless`, `A2` or `A4`
give stainless steel, `brass` gives brass, `black` or `oxide` give
black oxide. Otherwise it gets zinc plated steel. An `appearance` can
name a finish:

- `zinc_plated`: the design's `zinc_plated`, a light silver, roughness
  0.27
- `stainless`: the design's `stainless_steel`, roughness 0.22
- `black_oxide`: the design's `black_oxide`, a dark grey metal,
  roughness 0.22
- `zinc_yellow_chromate`: the design's `zinc_yellow_chromate`, a pale gold,
  roughness 0.3
- `brass`: the design's `brass_polished`

The designs keep the finish. Thus a placed component shows it too.

**Threads and heads.** Every design of a part that has a thread in
reality has a cosmetic thread feature (`modeled: false`): a screw on its
shank, a nut or a rivet nut in its bore. The `threads` query lists it.
The view shows it. It has no geometry. Who inserts the component can have
it modeled ([Modeled
Threads](../core/model-api/src/reference/linked-designs.md#modeled-threads-of-a-library-component),
mitcad#6716). A screw's thread cone chamfers the tip. That is the thread's `chamfer`, at the free end only: about the
thread's depth at 45 degrees. The head's top edge is rounded or
chamfered. Each is one feature. Thus assemblies stay light:

| Screw | Thread | Head |
|---|---|---|
| ISO 4762 | ISO metric coarse, over b = 2d + 12 mm from the tip (the whole shank when it is shorter) | The top edge rounded, radius 0.06 dk |
| ISO 10642 | ISO metric coarse, over b = 2d + 12 mm, at most the shank under the head | The top edge rounded, radius 0.03 dk |
| ISO 4017 | ISO metric coarse, to the head | The hexagon's six top edges chamfered 0.06 s |
| Wood screws, connector and structural screws | The nearest ISO 1478 forming screw thread (`ST4.8` for a 5 mm screw). It is a stand-in for the wood screw's own thread, which the thread feature has no profile of. It goes over 60 % of the length from the tip (the connector screw's to the head) | The head's outer edge rounded, radius 0.08 of its diameter |
| Nuts, rivet nuts | ISO metric or Unified, all through. The bore is the thread's minor diameter, `d - 1.0825317547 * P` | None |
| The slot systems' screws (made from the supplier's solids) | ISO metric coarse of the size in the name (`M8x20`), on the solid's cylindrical faces of that diameter. A self-forming screw (`S7x25`) gets the metric coarse thread of its diameter as a stand-in. A part whose solid models its thread itself (`"thread": "source"` in its group file: the `S12x30` self-forming screw's shank is thread rings, no plain cylinder) keeps that thread and gets none of its own | The supplier's |

**The thread's size follows the row** (mitcad#6716). A configuration row
sets parameters only, and a designation is no parameter. Thus the thread
is a custom one of the row's parameters: `"thread": {"standard":
"custom"}, "custom": {"major": "d", "pitch": "P"}`, for the inch
fasteners with `"basis": "unified"`. MitCad names it by the standard's
size that it has (`M5x0.8`, `1/4-20 UNC`) where it draws, checks and
lists a linked component's threads. A tapping screw's thread form has no
custom size: its design has a thread feature for each size, and each has
a condition that leaves it out of the other sizes' rows (`and(Size <>
'ST2.2'; Size <> 'ST2.2 DIN 7981')`: `and` is a function). The features
added to a design that was published come after all of its others, so that
the features before them keep their uids, which designs refer to. The
generator leaves out a feature that it cannot
make (an edge or a face not found) and warns. The component stays as it
was. The tip's chamfer diameter is an expression of the row's own
size. For ISO threads it is `d - 1.182532 * P`, the minor diameter
less a tenth of a pitch. For wood screws it is `0.58 * D`, and a wood
screw of several diameters has a thread feature for each. Nails and
washers have no thread.

**A threaded part without its thread is told.** The fastener generator
expects a thread on every component but the washers. The profile
generator expects one where the part's name speaks of a thread, a screw,
a nut or a bolt: its group file gives the thread (its
fields `threads`, `thread` and `no_thread`, below) or says why there is
none. A
`designs.json` entry says `"threaded": true`, and its script then has a
thread feature. A part without its thread is a warning, or a failure with
`--strict` (a script's design is refused). Test: `cli.library_threads`.

The **previews** make the component's cosmetic thread modelled on the
rendered copy only (`edit_feature` with `modeled: true`: the same
faces, size, length and chamfer). Thus the picture shows the thread's
profile. When the copy cannot model the thread, the generator prints
`rendered without its thread (why)`. With `--strict` (all three
generators), a generator fails after it has made the library when a
fastener's preview was drawn, was rendered without its thread, or a
thread or a rounding was left out. The render-step test runs with
`--strict`.

**Only what changed is rendered.** A rendered PNG carries a `tEXt`
chunk `Mitcad preview` with the key that it was made from. The key is
a digest of the studio setup and the design file. A generator keeps
the picture in `--out` whose key matches. It renders the others.
`--rerender` renders them all.

**Without a render worker.** With `--no-render`, or when no worker is
found (`mitcad-cli render --list-devices` fails), the generators say
so once. Then they draw the pictures as before: an ISO fastener's
outline from the side, drawn from its dimensions, and a Build
fastener's bounds as a box. When a render fails, the generator draws
that component's picture and warns, with the component's name.

**Other parts.** A section component's picture is its section seen from end
B, drawn from its curves. The generator renders a `board`'s rows from
their ends (`row_previews`, [The Build components](#the-build-components)). It
renders the other Build components from the iso view, a machine element
from its kind's view, with the design's own
render settings and with the threads modelled. Fasteners have no `row_previews`. Their rows differ
in size only.

**The render worker.** The render worker is `--render-worker`. Without
it, the worker is `MITCAD_RENDER_WORKER`. Without that, it is
`mitcad-render` next to `mitcad-cli` (a package). In a build folder,
it is `app/mitcad-render` beside `tools/cli/mitcad-cli`. To rebuild
the library with rendered previews, run this from a build folder and
a clone of the components repository (on Windows, elsewhere the same
without `.exe`):

```
python tools\libraries\make-parts-library.py --cli build\dev\tools\cli\mitcad-cli.exe
    --render-worker build\dev\app\mitcad-render.exe --source <folder of the supplier's files>
    --out <clone of the parts repository> --work <folder outside it>
```

It prints `preview <id>: rendered|kept|drawn (<finish>)` for every
fastener (`kept, the same picture as rendered` when a new render shows
the library's picture). It ends with the library's index
([The index](#the-index)), the library check and the size of the
library's history. `--commit` records and tags the result; a version
the clone has already tagged is refused before the build starts. To
publish a version is the maintainers' step.

**An application release does not publish the library.** The library is
versioned on its own. When a feature of the application needs components
of a new library version, publish that version too. Otherwise a **Fetch**
gets the previous version, and the new components are not available
(mitcad#3567: the 0.81.0 notes named the US dimensional lumber of
2.13.0, but only 2.12.0 had been published). The sequence is:

1. Fetch the clone's tags, then run `make-parts-library.py` with
   `--commit` (the default `--version`, the next one). Before the push,
   check the result: `python3 tools/cli/profile-materials-test.py
   --libraries tools/libraries --library <clone>` (every Build part of
   the group files is in the manifest with its material, each row's too,
   or none when the part says why; mitcad#3734), and the ctests
   `build.profiles`, `build.timber` and `cli.profile-slot-frames-library`
   with `MITCAD_PROFILES_LIBRARY` set to a packed copy of the clone
   (`git clone --no-local <clone> <copy>`; the first two's placed parts,
   among them the metal parts' materials on a placed part, and the slot
   frames of every profile's section). The tests fetch the folder they are given as a
   library, and the clone itself holds the new commit's objects
   unpacked: 2.13.0's clone measured 217 MB, while its packed history,
   what a fetch from the repository gets, is 181 MB. The generator
   reports the packed size itself before it records the version
   ([the size of the library's history](#the-size-of-the-librarys-history)).
2. Push the new commit and its tag to the components repository.
3. Mirror the components repository to the address that the
   application fetches from.
4. Check that the address has the new tag. Then do a **Fetch** in the
   application, from an earlier version's cache and from a new source.

#### The size of the library's history

A Fetch clones the library's whole history, and a file written in a
version stays in every later Fetch, even when a later version changes it
again (mitcad#4270). The parts library's packed history was 181 MB at
2.13.0. Of that, 121 MB were previews, all versions' copies of about
1000 pictures of 36 MB, and 68 MB were designs. Most of it came from
files written again without a change:

- 2.8.0 and 2.12.0 each wrote about 790 previews again, about 32 MB
  packed each time, and showed the same pictures: the Build parts'
  pictures are rendered on every run, and a render differs from the
  earlier one by its sampling noise. A PNG of a render does not compress
  against its earlier copy, so each such copy is stored whole.
- 2.8.0 wrote 333 designs again, 30 MB packed: their bodies' stored data
  differed in the last bits of some numbers (another build of the
  importer), so the whole compressed data of each body changed.
- 2.13.0 changed about 540 pictures and 590 designs for the parts'
  materials and colours: 22 MB of pictures, real changes. Its designs
  added only 1.7 MB, as a design whose bodies did not change is stored as
  its difference to the earlier copy.

So the generators keep the library's file when the new one holds or
shows the same (`tools/libraries/library_keep.py`):

- **A preview** whose new picture shows the same as the library's keeps
  the library's bytes. Two pictures are the same when, of their squares
  of 4 by 4 pixels, none differs in its mean colour by more than 8 levels
  of 255 and at most 0.5 % by more than 2. Of the 1600 previews of
  unchanged parts that 2.8.0 and 2.12.0 wrote again, all but 3 are the
  same by this rule; of the 557 that 2.13.0 wrote again, the 537 whose
  part's colour had changed are not (even a small part covering 0.3 % of
  its picture, and plates whose shade moved by 6 levels over a fifth of
  the picture), the 20 others were identical.
- **A design** that is the library's apart from the picture every save
  draws into the file (`preview`; the library's own picture of a
  component is the file in `previews/`) and its bodies' stored data,
  each body's data of the same size, and whose bodies have the same
  properties (`mitcad-cli info --json --properties`: volume, centre,
  bounds, mass and inertia within a relative 1e-7) keeps the library's
  bytes; the generators print `design <id>: kept (the same design)`. A
  fastener whose design is kept keeps its picture without a render (its
  key is the design file's).

`make-parts-library.py` measures, before it records anything, the pack a
Fetch would get: the clone's branches and tags with the folder's files
as they would be committed, and without them
(`tools/libraries/library_size.py`; the folder's objects go into a
temporary folder of `--work`, the clone is only read). It prints

```
packed history with 2.14.0: 182.0 MB of the 500.0 MB a fetched library may have (181.3 MB before it; 2.14.0 adds 0.7 MB)
room left: 318.0 MB, 454 more versions of the same growth
```

and a warning when less than a tenth of the limit is left or less than
three more versions of the same growth would fit. A version over the
limit stops the generator before it records anything (without `--commit`
the files are written, not recorded): a Fetch of it would be refused.
The limit is read from `MAX_LIBRARY_SIZE` in the Rust source. A dry run
(without `--commit`) on a clone reports the same, so the size can be
checked before a version is recorded.

### The Build components

`make-profile-library.py` makes them from the group files.

The supplier's files are not part of MitCad. `--source` points at a copy
of them. Only the designs made from them go into the library.

A group file is a JSON array of components. The generator also reads
`{"categories": [{"id", "name"}], "parts": [...], "left_out": [...]}`.
`categories` names the categories for the manifest, under their main
group ([MitCad's component library](#mitcads-component-library)). A name with
a slash is kept as it is. `left_out` lists
the supplier's files that the group makes no part of, each
`{"source", "reason"}`. Examples: an assembly, a copy of another component's
file, a file that holds another product.

The generator reads the files in the order of their names. Every
supplier file is the `source` of a component or of a row, or it is left out
with its reason. Each entry is one library component:

```json
{"id": "p30x30-b8", "name": "Profile 30x30 B-type slot 8", "category": "profiles",
 "source": "aluminium-profiles/Profile-30x30-B-Type-Slot-8/P30_N8_B.stp",
 "make": "section",
 "supplier": "Motedis", "part_number": "P30_N8_B",
 "supplier_url": "https://www.motedis.com/en/Profile-30x30-B-Type-Slot-8",
 "designation": "Profile 30x30 B8 L={L}",
 "rows": [],
 "build": {"role": "profile", "system": {"type": "B", "slot": 8, "grid": 30}, "...": "as above"},
 "frames": {"auto": "profile"}}
```

**The fields of an entry:**

- `id`, `name` and `make` are required.
- `category`: the folder and the category. The default is the role.
- `categories` (a list of ids): more categories that show the component,
  beside its `category`. The butt hinge is in `cabinet-hardware` and in
  `hinges`.
- `source`: a path in `--source`. It is required, except for `model`.
  For `model`, it names the file that the dimensions come from, and the
  generator does not import it.
- `supplier`, `part_number`, `supplier_url`, `designation`,
  `description`, `keywords`, `standard` and `license` go to the manifest
  as they are.
- `checked` (a date, `YYYY-MM-DD`): when the part numbers of the entry's
  rows were read from its supplier's pages. With it, the manifest's `rows`
  give each row's number as an article of the supplier
  ([Machine elements](#machine-elements-drawn-from-dimensions)).
- `no_standard` (a text): why the component has no `standard`. It goes to
  SOURCES.md, not to the manifest. The generator refuses it beside a
  `standard`.
- `build` goes to the manifest with what the generator fills in (refer
  to **What the generator fills in** below).

**`make: "section"`** (profiles and other cut-to-length components: rails,
shafts, belts, spindles):

- The component is the cross-section at the source's end face, put on XY at
  the centre of its bounds. The section is a sketch of fixed lines,
  arcs, circles and splines. The generator extrudes it by the length
  parameter along +Z.
- `place` `{"z": [0, 1, 0], "x": [0, 0, 1]}` names the source's
  directions that become the component's z and x. The component's z is the
  profile's axis, along a model axis. The component's y is z × x.
- Without `place`, the component goes along the source's longest extent, or
  along `axis` (`x`, `y`, `z`). Then x and y go along the source's next
  axes in turn (y and z for an x axis). A source that is a short slice,
  shorter than its section is wide, needs `axis`.
- The core bores are the circles inside the section. Without any, they are
  the cores drawn as pieces (mitcad#7472): four arcs or more on one centre,
  the innermost ring of each. The manifest has the `diameter` that the group
  file lists (the supplier's size, for the thread), else the drawn one.
- The generator takes the section at the end where the component's z starts:
  the planar faces lowest along z that face −z. It projects several
  faces into one sketch, each as its own region. It finds them without
  an assumption about their area. It extrudes the section along the
  component's whole length.
- A component with `build.length.pitch` (a rail) keeps its holes. The
  generator finds the holes across the component nearest end A in the
  source. These are circular edges whose axes are square to the component's
  axis, through or to their depth. A counterbore's two diameters and
  depth are among them. They become `hole` features at `first` from
  end A, and a rectangular pattern along Z at `distance`. The pattern's count is
  `max(1, floor((L - first) / distance) + 1)`. Thus a shorter component keeps
  the holes that fit. A counterbore without depth (a chamfer's edge) is
  a plain hole. When the source has no holes, or holes that cannot be
  placed (one that cuts nothing), the generator makes the component without
  them and warns.
- The generator warns when the design's volume per length and the
  source's differ. Then the design does not have holes or machining that
  the source has.
- `place` can also turn the centred section about Z (`rotate`, degrees)
  and move it (`shift`, [x, y]).
- The length parameter (`build.length.parameter`, default `L`) is the
  source's length, unless `build.length.default` gives another.

**`make: "solid"`** (connectors, nuts, caps, carriages, racks and
others): the source's bodies as a base feature, in the source's
coordinates, or moved by `place`. `place` is one of:

- `{"z", "x"}` as for a section
- `{"matrix": [[...], [...], [...]]}`, rows of a rotation and a
  translation
- `{"rotate": {"axis": "z" or [x, y, z], "angle": degrees}}`

Then `"translate": [x, y, z]` moves it.

`move_bodies` (mitcad#7472) moves single bodies of a source of several:
`[{"at": [24, -14.43, 4], "by": [-0.5, 0, 0]}]`. `at` is a point that the
bounds of one body alone hold, `by` the way it goes. The slot 10 quick
connector's 0° file has its bolt drawn unclamped.

**`make: "model"`** (no source: sheets, plates, shafts and screws sold
without a CAD file): `dimensions` gives `shape` (`plate`, `angle`, `rod`
or `none`) and its sizes. Each size is a parameter named in
`parameters`, or a value. A value becomes a user parameter `W`, `T`,
`L`, `A` or `B`. `parameters` (`{name: default}`) are user parameters,
such as a sheet's `W` that its rows set. The shapes:

- A `plate` (`width`, `thickness`, `length`) is centred on x = 0 across
  its width. It goes from y = 0 to its thickness and from z = 0 to its
  length.
- An `angle` (`legs` [a, b], `width`, `thickness`) is centred on x = 0
  across its width. Its first leg is in the XZ plane up to z = a, with
  its thickness along +Y. Its second leg is in the XY plane up to y = b,
  with its thickness along +Z.
- A `rod` (`diameter`, `length`) is a cylinder on the Z axis from z = 0
  to its length. This is the layout of a section component. Thus its `end_a`,
  `end_b` and `shaft` frames are those of a shaft. With `thread`, the
  rod has a cosmetic thread over its whole side. `thread` is a thread
  size as the
  [thread feature](../core/model-api/src/reference/holes-machine-elements.md#thread) takes it:
  `standard`, `designation`, `class`, `right_handed`. The thread follows
  the length. The `threads` query lists it. Examples:
  `{"standard": "trapezoidal", "designation": "Tr8x1.5", "class": "7e"}`
  for a lead screw, `{"designation": "M8"}` for a threaded rod.
- `commands` (optional) add more. They are MitCad commands as
  `mitcad-cli run` takes them.

**A component with parts that move** (mitcad#7928): the `commands` of a
`model` can make components and a joint between them, as a script does
([Components that move](#components-that-move)). The butt hinge is the
example.

- `create_component` starts a part, its features follow, and
  `activate_component` with `C0` ends it. The last commands are
  `ground_occurrence` for the part that stays and `add_joint` with its
  `limits`.
- The commands make the mount frames too, in the parts: joint origins with
  a `mount`. The first part's come first, because Place Component starts
  with the first frame. An inserted component keeps the order, so Mount
  Component takes the first part too. The entry has no `frames`. The
  generator lists the frames in the manifest's `mounts`, as `library add`
  does.
- Every body gets its material with `set_body_material`. `appearance`
  covers every body.
- Each command runs at the values of `dimensions.parameters`, and one that
  adds a failing feature leaves the component out. A feature that only some
  rows use is suppressed by a command after it. Thus give the values of a
  row that uses every feature, not those of the default row. The butt hinge
  starts as the 75 mm size, which has five knuckles. The generator sets the
  default row at the end.
- The generator sets each row in turn. It leaves the component out, and
  says why, when a feature fails in a row or a joint does not hold. It
  also leaves out a design that has components but no joint that moves
  them: such a design belongs in the root.

The [timber components](#timber-components)' shapes:

- A `board` (`width`, `thickness`, `length`) is a rectangle centred on
  XY, with its width along X. The generator sketches it with its sides
  dimensioned by the parameters. It extrudes it by the length along +Z
  (the profile layout). Without `frames`, the board has `end_a`, `end_b`
  and the four face frames. The face frames lie on planes offset by
  `W / 2` and `T / 2`. Thus they follow a row's size.
- A `board` with a `profile` is a profiled board
  ([Timber components](#timber-components)). `profile` is `tongue_and_groove`
  (with `"v_joint": true` for panel boards), `shiplap`, `feather_edge`
  or `deck` (with `"grooves": n` for a grooved face). Its `width` and
  `thickness` are the parameters `W` and `T`. Its profile's parameters
  are user parameters with defaults of their own:
  - `TL`, `TT`, `TO`, `GC`, `GW`, `VB` and `VA` for tongue and groove
  - `LW` and `LT` for shiplap
  - `TN` and `O` for feather edge
  - `R`, `GG` and `GD` for deck

  `parameters` can replace the defaults (an angle as `"45 deg"`). A
  feather-edge board's turn, cover and box parameters (`FA`, `COV`,
  `HX`, `HY`, `YC`) are derived from them.

  The section is a sketch of its points, and of a deck board's corner
  arcs. Each point is dimensioned from a fixed point at the origin by
  signed horizontal and vertical distances. Their values are expressions
  of those parameters. Thus a row, or a changed tongue or radius,
  reshapes the section.

  Its face frames follow the box. Its `groove` and `tongue` frames
  follow the cover width. The generator checks the design's volume
  against the area that it calculates for the `board` block.
- A `fastener` (`diameter`, `length`, `head_diameter`, `head_height`,
  `head`: `countersunk`, `flat`, `pan`, `washer`) is a shank on the Z
  axis from z = 0 to its length, and a cylindrical head. The head is
  under z = 0. A countersunk head is in z > 0. The `axis` frame is at
  the origin.
- A `sheet` (`width`, `height`, `thickness`) is a box from the origin,
  with a `face` frame there.
- A `bracket` (`legs` [on the carrier, on the member], `width`,
  `thickness`, `hole`, `holes` `{"b": [[x, y], …], "a": [[depth, y], …]}`),
  a `hanger` (`width` and `height` of the joist, `hanger_height`,
  `depth`, `flange`, `thickness`, `hole`) and a `post_base` (`width` of
  the post, `height`, `plate`, `plate_thickness`, `side`, `thickness`,
  `hole`) are steel plates of those fixed sizes (boxes joined). They are
  built in their `mount` frame's coordinates. Their screw holes are cut.
  The holes are made frames `hole_a_<n>` (into member a) and
  `hole_b_<n>` (into b). A frame's origin can also name a parameter in
  its x or y, when its z is along X or Y.

The steel tubes' shapes (mitcad#873). Each size names a parameter of the
design, and the rows set them:

- A `round_tube` (`diameter`, `thickness`, `length`) is a circle of the
  diameter on XY, extruded by the length along +Z. Its bore, of the
  diameter less twice the thickness, is cut along all of it. Its frames
  are `end_a`, `end_b` and `axis` (kind `shaft`, on the Z axis).
- A `square_tube` (`size`, `thickness`, `outer_radius`, `inner_radius`,
  `length`) is a square of the size centred on XY, its corners rounded by
  the outer radius, extruded by the length along +Z. Its bore is a square
  of the size less twice the thickness, its corners rounded by the inner
  radius, cut along all of it. An inner radius of 0 is a sharp corner.
  When some rows have sharp corners and others rounded ones, the design
  has both bores. A condition of the inner radius suppresses the one that
  a row does not use ([Bindings](configurations.md#bindings-appearance-material-suppression-visibility)).
  Its frames are `end_a`, `end_b` and the four face frames, on planes
  offset by half the size. Thus they follow a row.
- A `rect_tube` (`width`, `height`, `thickness`, `outer_radius`,
  `inner_radius`, `length`; mitcad#892) is a `square_tube` of the width
  along X and the height along Y. Its face frames are offset by half the
  width (`face_xp`, `face_xn`) and half the height (`face_yp`, `face_yn`).
- The section's points are dimensioned from a fixed point at the origin,
  as a profiled board's are. The generator checks the design's volume
  against the exact area of the section in its default row. With both
  bores, it also checks a row of the other kind of corner.

The machine elements' shapes are in a section of their own:
[Machine elements](#machine-elements-drawn-from-dimensions).

**`sizes`** (instead of `rows`, for a `board`, a `fastener`, a `sheet`
or a tube) makes the rows from a compact table:

- A board's
  `{"species": {name: density}, "species_default", "resawn": 2, "tolerance": {"thickness": [[up_to, minus, plus], …], "width": …}, "rows": [{"thickness", "widths": [...], "species", "availability", "resawn": true}]}`
  makes a row `<thickness>x<width>` for each width. The selectors are
  Thickness and Width. The values are W and T. Each row has its own
  block: section, nominal, availability, material and tolerance. The
  tolerance is the first rule whose `up_to` is the size or more, or
  null.
- A board's sizes in nominal inches (mitcad#3210: lumber):
  `{"unit": "in", "dressed": {"2": "1-1/2", "4": "3-1/2", …}, "species", "species_default", "rows": [{"thickness": "2", "widths": ["4", "6"], "species", "availability"}]}`.
  The rows give nominal sizes as text. `dressed` gives the dressed
  (actual) size of each nominal size in inches, written as the tube
  tables write inches (`3/4`, `1-1/2`). A row `<thickness>x<width>`
  (`2x4`) is made for each width. The selector is Size, whose value is
  the row's name. The values W and T are the dressed sizes in mm. The
  row's block has the dressed `section`, the `nominal` in mm with its
  `name` (the row's name), the availability and the material. The
  tolerance rules' lengths are inches. The rows go by the nominal
  thickness, then the width. A nominal size that `dressed` lacks, a
  dressed size not under its nominal size, a re-sawn row and a profiled
  board are refused.
- A profiled board's rows also take `profile` and `covers`. `profile`
  holds its profile's parameters, in `sizes` for every row and in a row
  for its widths. `covers` has one entry for each width: a tongue and
  groove board's or a shiplap's cover width. The cover sets `TL` or `LW`
  to the width less the cover. Every profile parameter is a value of the
  row. The generator calculates the row's `board` block (profile, cover,
  area, joint) from them. It refuses sizes that make no section:
  - A tongue over half the width
  - A groove outside the thickness
  - A V-joint that reaches the groove
  - A radius over half the thickness
  - Grooves that do not fit
- A fastener's
  `{"rows": [{"diameter", "head": [diameter, height], "lengths": [...]}]}`
  makes a row `<d>x<length>`. The selectors are Diameter and Length. The
  values are D, L, DK and K, and `wood.diameter` and `wood.length`.
- A sheet's `{"rows": [{"thickness", "availability"}]}` makes a row of
  each thickness (T).
- A round tube's `{"rows": [{"diameter", "thicknesses": [...]}]}` makes a
  row `<D>x<T>` for each wall thickness. The options are Diameter and
  Thickness.
- A square tube's
  `{"radii": [[up_to, outer, inner], …], "tolerance": {"thickness": [[up_to, plus_minus, factor], …]}, "rows": [{"size", "thicknesses": [...], "tolerance"}]}`
  makes a row `<B>x<B>x<T>` for each wall thickness. The options are Size
  and Thickness. The corner radii are the first rule of `radii` whose
  `up_to` is the thickness or more, or null. `outer` and `inner` are
  factors of the thickness: `[[6, 2.0, 1.0], [10, 2.5, 1.5], [null, 3.0, 2.0]]`
  for EN 10219-2. An inner factor of 0 makes a sharp corner. The
  thickness tolerance is plus or minus `plus_minus`, or `factor` times
  the thickness when that is smaller. A row's `tolerance` is plus or
  minus that on its size.
- A rectangular tube's sizes are a square tube's whose rows have
  `width` and `height` for `size`. They make a row `<W>x<H>x<T>`; the
  options are Size (`<W>x<H>`) and Thickness. A row's `tolerance` is on
  both sides.
- A tube's rows are sorted by size, then by wall. The values are its
  sizes' parameters (a square tube's radii too). Each row has its own
  block: `section`, `mass_per_metre` (the exact area times the density,
  which the component or its group file names), `tolerance` and `tube`
  (`shape`, `thickness`, a square tube's `outer_radius` and
  `inner_radius`, and `area` in mm²).
- A tube's sizes in inches (mitcad#1328: ASTM A500) have `"unit": "in"`.
  Their sizes and walls are texts as the tables write them: a decimal
  (`"0.120"`), a fraction (`"3/16"`) or a whole number and a fraction
  (`"2-1/2"`). The rows' names and options are those texts
  (`3x3x3/16`, Size `4x2`, Thickness `3/16`), so that a designation
  `HSS {Size}x{Size}x{Thickness} L={L}` reads in inches. Their values and
  blocks are millimetres, 25.4 mm to the inch. The rules' lengths
  (`up_to`, `plus_minus`, a row's `tolerance`) are inches.

**`typed`** (instead of `sizes` or `rows`, for a `square_tube` or a
`rect_tube`; mitcad#1328) makes a tube of a typed size: an open
configuration table whose options are its sizes, so that any size within
their limits and its rules can be typed.

```json
"typed": {
  "options": [{"name": "B", "min": 10, "max": 400}, {"name": "T", "min": 0.5, "max": 20}],
  "radii": [[6, 2.0, 1.0], [10, 2.5, 1.5], [null, 3.0, 2.0]],
  "area": "A",
  "default": "40x40x3",
  "rows": [{"B": 20, "T": 2}, {"B": 40, "T": 3}],
  "rules": [{"name": "Wall under a third of the side",
             "then": [{"require": "T < B / 3", "message": "the wall T is a third of the side B or more"}]}]
}
```

- `options` are the shape's sides and wall, in that order (a square
  tube's `size` and `thickness`, a rectangular one's `width`, `height`
  and `thickness`, by their parameters' names), each with its `min` and
  `max` in mm: the parameters' limits.
- `radii` are a square tube's rules. The corner radii become formulas
  of the wall: `RO = if(T <= 6 mm; 2 * T; if(T <= 10 mm; 2.5 * T; 3 * T))`.
  The last rule's `up_to` is null.
- `area` names a parameter whose formula is the section's exact area in
  mm². The component's `build.area_parameter` names it, and the cut list's
  mass is its value in the part's combination times the density and the
  length ([Build components](#build-components)).
- `rows` (`{option: mm}`) are the table's named presets, `<B>x<B>x<T>` or
  `<W>x<H>x<T>`. `default` is one of them. Each has its own build block,
  as a tube's `sizes` make it.
- `rules` are the table's rules
  ([reference/parameters.md](../core/model-api/src/reference/parameters.md#rules)). They should
  refuse the sizes that make no section, such as corners that do not fit
  the side: `and(RO < B / 2; RI < B / 2 - T)`.
- `designation` names the options: `Square tube {B}x{B}x{T} L={L}`. A
  size typed reads `Square tube 76.2x76.2x4.8 L=500`.
- The generator checks the design's volume and its area parameter
  against the exact area in each row.

A row's `build`, as `sizes` makes it or as written, is the row's own
block: the manifest's `build.rows`. The component's block takes its default
row's.

**`density`** (a component's or the group file's, kg/m³): a section's mass
per metre is its volume per length times the density. When neither
names a density, it is aluminium's, 2.7 g/cm³. A component's
`build.material.density` defaults to it, and a profile without a
`build.material` gets `{"density": …}` of it (mitcad#3660), so that it is
placed as the built-in material of that density (Aluminum) and not left
without one. Test: `cli.profile_materials`.

**`no_material`** (a text; mitcad#3675): why the part has no library
material, for a part that the supplier's data gives a metal but that has
no build block to carry it (it mounts on no slot profile), or whose metal
the supplier leaves open. The generator refuses it beside a
`build.material`; the manifest does not get it.

**`threads`** (mitcad#6716): the threads that a part made from its source
(`section` or `solid`) has in reality, a list. The generator finds each
thread's hole or shank in the solid by its diameter and adds a cosmetic
thread feature. Each has:

- `designation`: a metric or trapezoidal size (`M6`, `M10x1.25`,
  `Tr8x1.5`). A size that the thread table does not have is a custom
  thread of that name.
- `external` (true): on a shank. Without it, in the holes of that size's
  bore.
- `diameter` (mm): the hole as the source draws it, when that is not the
  thread's bore. The generator fills the hole and bores it at the
  thread's minor diameter.
- `by`: the option whose value is each row's size, for a part of several
  thread sizes with one solid (`{"designation": "M6", "by": "Thread"}`).
  Each row then has its own bore and thread. The bore is rounded to
  0.001 mm, as ISO 724 lists the minor diameters and the files draw them
  (M6: 4.917 mm).
- `through` (true, a `section` with `diameter`): the hole along the
  whole part.

**`thread`**: `"source"` for a part whose solid has the turns of its
thread. It keeps them and gets no thread feature. They are always
modeled, so that inserting it offers no choice.

**`no_thread`** (a text): why a part whose name speaks of a thread has
none (a plate with clearance holes for M6). The generator refuses it
beside a thread; the manifest does not get it.

**`appearance`**: a library appearance's id (`steel_satin`), a
finish's name (`zinc_plated`, `stainless`, `black_oxide` or `brass`,
[Previews](#previews)), or one of the design's own
`{"id", "name", "based_on", "base_color", "roughness", "texture", "size"}`.
A fastener without an `appearance` gets a finish.
The generator draws and embeds the texture: `grain` (wood, with the
grain along the image's height), `strands` (OSB) or `particles`
(chipboard). The texture repeats every `size` mm. It is projected as a
box in the body's coordinates. Thus a board's grain goes along its
length and a sheet's along its height. Every body of the design takes
the appearance. A design's own appearance has a name no library
appearance has (the model refuses another `OSB`): the OSB, chipboard
and MDF sheets take the built-in `panel_osb`, `panel_chipboard` and
`panel_mdf` (mitcad#3734; they were left out of the library while their
own appearances had those names).

A `board` with a `grain` gets a second appearance of its own,
`<id>-end`, on the two caps of its extrusion. It shows growth rings (a
400 mm tile, with the pith off the section). The members placed from
the board show the rings on their ends.

**`data_source`** (a part of no source file): what its sizes are, for
SOURCES.md (`industry-standard sizes of sawn timber`).

**`preview`** (`{"from": [x, y, z], "up": [x, y, z]}`, in the design's
coordinates; optional): the direction the picture is seen from and what is
up in it. A machine element has a view of its kind without it. A part more
than five times as long as its next size is shown as a piece of its end,
and a rod with a thread as a short piece with the thread cut, in the
picture only. A fastener takes `up` alone.

**`rows`**: configuration rows (`name`, `select`, `values`,
`part_number`, `supplier_url`, `designation`, `source`) for components sold
in sizes. `values` can be empty: one solid for every thread size, or a
rail's stock lengths that only carry their part numbers. The row's
`part_number`, `supplier_url` and `designation` go into the design's
table.

A row's `source` is the supplier's file of that row's product: another
thread, colour or stock length of the same component. The design is made
from the component's `source` and stands for every row. SOURCES.md lists the
row's file. `default` names the default row. Without it, the first row
is the default.

**`frames`**:

- `{"auto": "profile"}` (the default for `section`) finds the ends,
  bores and slots of a profile from its section. It names them by the
  layout above. A slot is a gap between the straight pieces of the
  outline on a side that holds a slot of the profile's system
  (mitcad#3656). Its neck (the narrowest width in the first half of its
  depth) is at least 85 % of `build.slot.opening`, or of the system's
  slot width without it. Its depth (from the side to the first curve
  straight in from its middle) is at least 75 % of `build.slot.depth`. A
  gap that runs through the section has no depth to test. A narrower or
  shallower groove gets no frame: a groove between two slots, a shallow
  groove backed by a wall, a marking notch. The generator reports each
  one. The slots of a side are numbered without them. A bore is a circle
  inside the outline.
- `{"auto": "profile", "add": [...]}` adds frames to those found.
- A frame found that `build.frames` does not list, or a frame listed and
  not found, is reported as a warning.
- Otherwise `frames` is a list of `{"name", "kind", "origin", "z", "x"}`
  in the component's coordinates after `place`. `x` defaults to +X, or to +Z
  when `z` is along X or Y. `diameter` and `accepts` are as in the
  manifest.
- The origin is in mm. Its z can instead name the length parameter
  (`[0, 0, "L"]` for `end_b`, `[10, 0, "L / 2"]`), when the frame's z is
  along ±Z. Then the frame lies on a plane offset by that expression
  from XY, or from a plane through its x and y. Thus it follows the
  length.
- `end_a` and `end_b` without an origin, in a component with a length, are XY
  turned over and the plane at the length.
- The manifest's `build.frames` are the frames made in the design, no
  more and no fewer. A warning names the frames that the group file's
  `build.frames` listed and the design does not have, and the frames
  that it adds. `accepts`, `diameter` and `kind` of a frame listed in
  `build.frames` are kept for the frame of the same name.

**What the generator fills in:**

- `build.frames`.
- For a profile, `build.section` (the section's bounds),
  `build.slot.opening` (the narrowest slot found) and
  `build.mass_per_metre` (the design's volume per length in aluminium,
  2.7 g/cm³). Each only when the group file has none.
- `build.length.parameter` for a section.
- `build.rows` (the rows' own blocks) and the default row's fields.
- An outer connector's `fasteners` `frames` and `count`, when an entry
  names only the member (`on`) that they go into.
- A profiled board's `build.board`: its rows', and without rows, the
  component's.
- A tube's rows' `section`, `mass_per_metre`, `tolerance` and `tube`,
  from its `sizes`; a typed size's from its `typed.rows`, and its
  `area_parameter` (mitcad#1328).

**The designs.** The designs hold their features in the root, as a
component: no components, occurrences, active component or root policy. Each
starts from a blank design that `mitcad-cli` makes, not from MCP's
`document_create`, whose root is an assembly. A design that has them is
left out, unless a joint moves its components (see **A component with parts
that move** above). Their timelines:

- A section component has `Section` (the sketch) and `Profile` (the
  extrusion). With a pitch, it also has `Hole plane <n>`, `Hole <n>` and
  `Holes at the pitch`.
- A solid has its base feature and `Placed` (the move, with `place`).
- A model has its boxes and `Centred`. A rod has its `Rod` and, with a
  thread, `Thread`. A tube has `Section` and `Tube` (its outside), then
  `Bore section` and `Bore`, and `Sharp bore section` and `Sharp bore`.
- Then the joint origins come: `mount:end_a`, `End B plane` and
  `mount:end_b`, then the others in their order. A joint origin that
  follows a parameter comes after its plane (`Plane of <name>`).
- The configuration table comes last.

**How the generator runs.** The generator imports a source with
`mitcad-cli import`. It models with `mitcad-cli mcp --workspace`:
commands, and the queries whose answers it needs (the end face, the
section's curves, its regions). It works in a temporary folder in
`--work`. The default is the folder above `--out`, not in a MitCad
project.

The generator draws a section's preview as the section seen from end B.
It renders a fastener's preview in the studio ([Previews](#previews)).
It renders the other previews with `mitcad-cli render`. With
`--no-render`, or when a render fails, it draws their bounds as a box.
It checks every rendered preview's framing (mitcad#4275,
`library_previews.framing_problem`). A part fitted in the iso view spans
at least 39 % of the picture's width or height, a long, thin part along
its length as much as a compact one. A part that spans less than 30 % was
framed with something far beyond it. The generator then prints `warning
<id>: the preview is framed wrongly: …`, and with `--strict` it fails.
An empty picture gets the same warning.
It renders a `board`'s rows each from beyond its end B, as a piece 1.2
times its larger side long. Thus the tiles show the sections
(`row_previews`). The component's picture is its default row's.

Then the generator writes the manifest, an MIT `LICENSE`, `README.md`
and `SOURCES.md` (the source file, supplier, part number and URL of each
component). It checks the folder with `library check`. Errors stop it. With
`--commit`, it records and tags the result (`v<version>`); a version
whose tag the folder's repository already has is refused before it
makes anything.

A component that the generator cannot make is reported by id on one line
(`left out <id>: <reason>`) and left out. The causes:

- A file that is not there
- A source that `mitcad-cli import` cannot read
- No end face
- A section with an ellipse
- Regions that do not make the end faces' areas
- A body that fails

A program's failure is reported with its exit status and the last lines
of its output. The run fails only on a broken group file:

- Not JSON
- A component without `id`, `name` or a known `make`
- An id used twice
- A frame without a name, kind or numbers

MitCad lists the library among its default libraries (Library Sources…), as
MitCad's one library of components. MitCad fetches it when you ask.

**Tests:**

- ctest `cli.profile-library` (`tools/cli/profile-library-test.cmake`)
  runs the generator on these components:
  - Two slot profiles. One is turned to go along Y and placed back,
    with a frame at half its length.
  - A bracket that the test makes and writes as STEP
  - A rail with two counterbored holes at a pitch. The test counts its
    holes at three lengths by the volume.
  - A panel and an angle modelled from their dimensions
  - A shaft and a Tr8x1.5 lead screw modelled as rods. The test checks
    their length, end B and thread at two lengths.
  - One part of every machine element kind
    (`tools/cli/profile-library-kinds-test.py`). The test checks that its
    bodies are valid solids, its bounds, its round faces, tapped holes and
    mount frames, and a row's article number in the manifest.

  It has a row's own file and a file left out in SOURCES.md.
- ctest `cli.parts-from-standards`
  (`tools/cli/parts-from-standards-test.py`) reads the group files only.
  Of the 201 machine elements, none names a source file. Each has its
  standard or the reason it has none, and the article numbers, rows, `build`
  block and mount frames it had in 2.13.0.
- ctest `build.profiles` (`tools/cli/build-profiles-test.cmake`) runs on
  the generated library that `MITCAD_PROFILES_LIBRARY` names. It
  places:
  - A profile of each system
  - Linear parts on a frame
  - Slot nuts in their M5 rows and a cover cap
  - A precision shaft with its bearing and support
  - A lead screw with its nut
  - The steel tubes in the standards' check sizes. Their cut-list masses
    are within 1 % of the standards'. A square tube goes on another's
    face. The ASTM A500 tubes in inch rows (HSS 3x3x3/16, 4x4x1/4,
    4x2x1/4, 8x4x3/8) within 1 % of the tables' weights (mitcad#1328).
  - The tubes of a typed size in a preset row and in sizes typed (76.2 x
    76.2 x 4.8 mm, 101.6 x 50.8 x 4.8 mm): their designations, sizes and
    masses by their exact areas.
- ctest `cli.timber-library` (`tools/cli/timber-library-test.cmake`)
  runs the generator on small timber group files: a board family with a
  re-sawn and a less common size, wood screws, a bracket, a hanger, a
  post base and a sheet. It checks:
  - Their manifest fields and rows' blocks
  - The board's section and face frames that follow a row
  - The fastener's head
  - The connectors' holes
  - The pickers

  It also runs on profiled boards: tongue and groove with and without a
  V-joint, shiplap, feather-edge and a grooved deck board. It checks
  their `board` blocks per row, their volumes, and their `tongue` and
  `groove` frames that follow a row and a changed parameter.

  It also runs on a round, a square and a furniture tube, a rectangular
  tube and a rectangular furniture tube (mitcad#892). It checks
  their rows' corner radii, masses per metre and tolerances, and their
  volumes against the exact areas (compared with the standards' masses
  when they were written). It checks
  that the furniture tube's rows switch its bores, and that the tubes are
  among the profiles in the pickers.

  It also runs on an inch square and an inch rectangular tube and a
  square tube of a typed size (mitcad#1328). It checks the inch rows'
  names, sizes in mm (HSS 3x3x3/16: 76.2 mm, a 4.7625 mm wall), corner
  radii and masses within 1 % of the tables' weights; that the typed
  size takes 76.2 x 76.2 x 4.8 with its exact area and area parameter,
  takes a preset over 6 mm with the wider corners, and refuses a wall of
  a third of its side. BUILD places the inch tube with its cut-list
  designation and mass, and the typed size in a size typed and in a
  preset, each its own row and stock.

  Rust: `core/model-tests/build-frames/src/options_tests.rs`
  (`a_typed_size_s_cut_list_mass_and_stock_follow_its_options`) checks
  the cut list's mass by `area_parameter` and the rows and stock per
  typed size.
- ctest `build.timber` (`tools/cli/build-timber-test.cmake`, on
  `MITCAD_PROFILES_LIBRARY`) checks every timber part of the generated
  library:
  - The sizes and their marking
  - The sections, densities and masses of rows of each family
  - The fasteners' and connectors' frames
  - The profiled boards' rows, covers, areas (the designs' volumes) and
    frames

  It places a floorboard on another's tongue and a shiplap row that
  steps by its cover.
- ctest `cli.library-previews` (`tools/cli/library-previews-test.py`)
  renders two screws and a nut in the studio: an ISO 4762 screw (black
  oxide) and an inch hex nut (zinc plated), both by the fastener
  generator, and the countersunk wood screw of `timber-fasteners.json`
  (zinc plated, by the profile generator). It checks:
  - Each is a 256 x 256 PNG within 512 KB, and not blank.
  - The zinc plated screw and nut stand out from the background: a
    median contrast of at least 2:1, and at most 20 % of the pixels
    under 1.3:1.
  - Each reads as metal. The zinc plated screw is a light silvery grey
    with near-white highlights. The black oxide one is a dark grey
    with visible highlights. Only its thread grooves in deep shadow
    can be black. Neither is flat (the lumas inside their edges).
  - `library check` passes.
  - A second run keeps the picture.
  - Without a worker, the generator draws it.
  - The rule for the strong and the soft lights, on made pictures and
    without a worker: a dark component with 25 % of nearly white pixels
    keeps the strong lights.

  The test is skipped where the render worker cannot render.

### The loudspeaker driver designs

`tools/libraries/loudspeaker-drivers` (mitcad#7998) has typical drivers for
loudspeaker studies: woofers of 80, 100, 130, 165, 200, 250 and 300 mm, a dome
tweeter of 25 mm and passive radiators of 130, 165, 200 and 250 mm. Each is a
design of its own with its frame, basket or closed back, cone, screw holes, the
parameters of its fixing (`Cutout_D`, `Screw_Circle_D`, `Screw_Hole_D`), the
frame `cutout` on its back, and its [driver data](#driver-data) with the faces
of its cone.

- **They are no maker's drivers.** The values are MitCad's own, usual ones for
  the size and consistent with each other. Each design's source says so, and
  `SOURCES.md` tells what was chosen and what follows from it.
- `generate.py` writes the scripts and `designs.json`. Change a value in its
  tables and run it; `cli.loudspeaker_drivers_library` fails when the scripts
  kept are not what it writes.
- `script_designs.py --experimental --designs tools/libraries/loudspeaker-drivers`
  builds the library's folder: driver data is an
  [unfinished feature](experimental.md). The parts library leaves it out (mitcad#4435).

The test builds the library, checks each driver's size and holds its data to the
definitions of the values, and makes a two-way box and one with a passive
radiator of the drivers.

## Materials and print profiles

Materials and printer and process profiles of 3D printing (mitcad#640)
are items of libraries too: one JSON file each, in MitCad's own format.

```
materials/pla.json                    a material: density, appearance, filament
materials/acme/petg-hf.json           a vendor's material, id acme/petg-hf
print/printers/bambu-lab-a1.json      a printer profile
print/processes/standard-0-20.json    a process profile
```

```json
{"format": "mitcad-print-item", "version": 1,
 "material": {"id": "petg", "name": "PETG", "class": "plastic", "density": 1.27, "appearance": "plastic_clear",
              "filament": {"filament_type": "PETG", "temperature": 240, "bed_temperature": 75},
              "version": 1}}
{"format": "mitcad-print-item", "version": 1,
 "profile": {"id": "bambu-lab-a1", "name": "Bambu Lab A1 (0.4 nozzle)", "kind": "printer",
             "values": {"bed_shape": [[0, 0], [256, 0], [256, 256], [0, 256]], "max_print_height": 256,
                        "nozzle_diameter": 0.4, "filament_slots": 4,
                        "printer_settings_id": {"bambu_studio": "Bambu Lab A1 0.4 nozzle"}},
             "version": 1}}
```

- An item is one `material` (with an `appearance` object beside it when
  its default appearance is not one of MitCad's library appearances, and
  an `appearances` list of the others of its list that are not, in the
  list's order, mitcad#1067) or one `profile`. The fields are those of the design's materials and profiles
  ([reference/printing.md](../core/model-api/src/reference/printing.md#print-profiles)):
  values of the print settings' key map by MitCad's keys.
- A material's `class` (`metal`, `plastic` (General Plastic),
  `fdm_plastic`, `resin`, `other`, mitcad#1102) is the group it is listed
  in; a material with print settings is an FDM plastic whatever it
  stores (a filament keeps `plastic`, which older versions read); a file
  without one is grouped as MitCad works it out (a metal or a resin by
  its id or the built-in it is based on). An item with a material of
  class `fdm_plastic` or `resin`, or an appearance with a `class`, does
  not open in versions from before mitcad#1102.
- The file is named after the item's id in its kind's folder; a vendor's
  item `<vendor>/<product>` is in the vendor's folder.
- `version` (an integer) counts up with each change of the item. A
  design keeps a complete copy of the items it uses with the version it
  copied (the app never shows the copy as such, mitcad#655). An edit made
  in the design writes the item's file and the copy together, one undo
  step that writes the file back too. When another design changed the
  item (a newer version with other values), the design asks once: it
  takes the change, or keeps its values and remembers that version as
  declined until the item changes again.
- Values are a library's own: a printer carries what MitCad uses (the
  bed, the printable height, the nozzle, the filament slots, the printer
  model and the slicers' preset names), never a slicer's machine
  settings or system presets.

Three libraries hold them; the same kind and id in several: the nearest
wins.

| Library | Where | |
|---|---|---|
| project | `print-library/` in the project's folder | versioned with the project |
| user | `print-library` in the platform's data folder under `Mitcad/Mitcad`, beside `libraries` (`MITCAD_PRINT_LIBRARY_DIR` replaces it) | the user's own |
| base | MitCad's component library, its newest version fetched | read only |

The user's and the project's folders also hold the Flex types, one file
for a type in `flex-types/` (the model reference, "Flex types"), and the
sheet rules, one file for each in `sheet-rules/` (the model reference,
"The Sheet Rules Library").

The user's and the project's library are managed in the application by
the Materials, Printers and Processes managers
([user guide](user-guide/appearances-and-rendering.md#where-print-items-live), mitcad#704,
mitcad#1135), which list each item where it lives (`library_items` with
`by_place`) and make, duplicate (also from the base library and the
built-in materials), copy, rename, edit and delete the items of each
library, and import a slicer's project or preset into one. They run the
library commands of
[reference/printing.md](../core/model-api/src/reference/printing.md#print-profiles) (*Items
where they live*, `import_print_profile` with `into`): on the open
design's model, or with no design open on a model of their own, so that
the empty window does not become a changed design. A library can also be written by hand
in this format, or with `mitcad-cli run` and the same commands.

A library repository lists its items in its manifest, each with its id
and path:

```json
"materials": [{"id": "pla", "path": "materials/pla.json"}],
"printers": [{"id": "bambu-lab-a1", "path": "print/printers/bambu-lab-a1.json"}],
"processes": [{"id": "standard-0-20", "path": "print/processes/standard-0-20.json"}]
```

The check of a manifest refuses paths outside their folders and an id
listed twice. MitCad's component library takes its items from
`tools/libraries/print-library/` (with their `SOURCES.md`):
`make-parts-library.py` copies them and lists them in the manifest.

## Where libraries are kept

The application and CLI share fetched bare clones in the platform's data
folder under `Mitcad/Mitcad/libraries`: `%LOCALAPPDATA%` on Windows,
`~/Library/Application Support` on macOS, and `$XDG_DATA_HOME` (or
`~/.local/share`) on Linux. `MITCAD_LIBRARIES_DIR` replaces that folder.
The default configuration also reads the earlier CLI cache under
`mitcad/libraries`, preserving versions already fetched there without moving
or deleting them; new fetches use the shared folder. Explicit overrides do
not add this legacy cache. There is
one clone for each repository: the forms of one repository's URL (with or
without `www.`, `.git` or a trailing slash, the host in any letter case,
over https, http or SSH) are one repository, and fetching another form
updates the clone that is there (mitcad#1436). Of two clones an older
MitCad made for two forms, the pickers and the search read one.
Removing a source in Library Sources leaves its clone on disk, so designs
keep their parts' versions, but marks it (a file `mitcad-source-removed`
in the clone): the pickers and the search leave it out until the source
is added again or fetched. MitCad makes and updates the clones only when
you ask, or at start-up for a source with Auto-update (the check box in
Libraries). These commands ask for it:

- Libraries › Fetch
- Update in the library browser
- Components in This Design › Check for Newer Versions
- Insert from Library › Download, for a Community library
- Components in This Design › a version not downloaded, chosen in Version
  (Get Library)
- Components in This Design › Get Missing Libraries

A source with Auto-update is fetched in the background when MitCad
starts, without a dialog. The setting `autoUpdate` is kept with the
source's `url` and `enabled` (`libraries/sources`) and is off when it is
missing. The CLI and the MCP server do not fetch at start-up.

Updates add branches and tags. They remove nothing. Git's automatic
garbage collection is off there. Thus the versions that designs use
stay readable.

### Fetching without git

Libraries need no git program (mitcad#1224). MitCad fetches `https://`
and `http://` addresses itself, with the git library it is built with
(gix and its HTTP client: rustls with the system's root certificates, no
OpenSSL). The clone it makes is the bare clone `git clone --bare` would
make: `remote.origin.url`, the branches and tags, and HEAD on the
remote's default branch. Either way of fetching can update a clone the
other made.

| Address | Use the installed git program off (default) | on |
|---|---|---|
| `https://`, `http://` | MitCad itself, no git needed | git |
| SSH (`ssh://`, `git@host:path`) | refused: "needs the installed git program" (`unsupported`) | git |
| a folder, `file://` | git (`git_missing` without it) | git |

**Use the installed git program** is an advanced setting in Libraries
(`libraries/useGit`, off by default; the command's `use_git`,
`mitcad-cli library fetch --git`). Turn it on for SSH addresses or for a
library that needs a sign-in: git signs in with its SSH keys or its
credential helper. MitCad's own transfer fetches public repositories
only; a server that asks for a sign-in gives the error `auth_failed`,
which says to turn the setting on. It asks for no password and runs no
credential helper. Proxies come from the environment (`HTTPS_PROXY`,
`NO_PROXY`). An address that cannot be reached is `network` ("the server
cannot be reached"), one without a repository `not_found`. Progress
(the phase and its percentage) and Cancel work as with git, and a
transfer that shows no progress for five minutes is stopped. A fetch's
answer says which way it took (`transport`: `built_in` or `git`), and
its log has a line `built-in fetch (no git program) <url>: ok` or the
git commands.

Cloud projects still need the installed git program (Cloud in
Preferences); without it they say so, and libraries over `https://`
work all the same. Git itself is not shipped with MitCad: it is
GPL-2.0-only ([licence policy](development.md#licence-policy)).

A clone may have at most 500 MB, a new one and an updated one alike
(mitcad#938). An update fetches the branches and tags under
`refs/incoming/` first. Only when the clone is 500 MB or less then do
they replace `refs/heads/` and `refs/tags/`. A larger clone gives the
error `too_large` ("the versions fetched before stay"): the fetched
references and the object files the fetch brought are removed again, so
the clone has the versions it had before, and the next fetch (also an
Auto-update at start-up) tries again.

The limit is `MAX_LIBRARY_SIZE` (`core/vcs/src/library/mod.rs`, its one
place). It protects the computer's disk: a fetch of a repository that is
no library-sized one, an address given by mistake or a history of
gigabytes, is stopped before it fills the cache. It was 200 MB until
mitcad#4270 raised it to 500 MB: a clone holds every version's history,
and the parts library's had grown to 181 MB at 2.13.0. Its growth was
mostly copies of unchanged files (see
[the size of the library's history](#the-size-of-the-librarys-history));
but 2.13.0 alone changed the picture of some 500 parts (their materials),
real changes of 22 MB, and a version that changes every picture adds
about 35 MB. 500 MB leaves room for many such versions and still stops a
repository of gigabytes. MitCad versions released before keep the 200 MB:
a library version past it is not taken there (`too_large`, the versions
fetched before stay), and the generator notes when a version passes it.

A design whose library is not on the computer keeps the bodies saved
with it, and says so. Components in This Design › Get Missing Libraries shows their
addresses and then fetches them. A Community library is got from MitCad
Cloud at the versions the design uses, after a sign-in; its address is
never one of the Library Sources (mitcad#6099).

## Machine elements drawn from dimensions

201 components of the parts library are parts that a standard describes, or
whose sizes the makers of a pattern agree on (mitcad#6750): bearings,
shafts, supports, guides, gears, belts and pulleys. MitCad draws them from
those values. The supplier gives only what is needed to buy them, its
article number.

**Where a dimension comes from.** From the standard's table. Where the
table is not open to read, or no standard has the part, from a value on
which the published data of two independent makers agree. The component's
line in `SOURCES.md` (its group entry's `data_source`) names the standard
and what is not the standard's, and says so of a dimension that no second
source confirms. The body round the fitting dimensions is MitCad's own
plain shape, without a maker's name or lettering. The manifest's `standard`
is the standard of the whole part (a ball bearing's ISO 15), or that of
its fitting dimensions (a carriage's ISO 12090-1). A part whose size its
standard does not have, or that has none, has `no_standard` instead in its
group entry: the reason.

**The kinds.** Each is a `dimensions.shape` of a `model` entry, drawn by a
function of its name in `tools/libraries/standard_parts.py`, whose text
says how it lies and what each size means. A further size of a kind is one
entry:

```json
{"id": "sk10", "name": "Shaft support SH10/SK10", "category": "linear", "make": "model",
 "dimensions": {"shape": "shaft_support", "bore": 10, "axis_height": 20, "width": 42, "length": 14,
                "height": 32.8, "foot_height": 6, "block_width": 18, "hole_spacing": 32, "hole_diameter": 5.5,
                "clamp_screw": "M4", "color": [192, 192, 192], "place": {"origin": [0, 20, 7]}},
 "supplier": "Motedis", "part_number": "SH10", "checked": "2026-10-16",
 "no_standard": "...", "data_source": "...",
 "rows": [{"name": "10 mm", "values": {"Bore": "10 mm"}, "part_number": "SH10"}],
 "build": {"...": "as above"}, "frames": ["..."]}
```

| `shape` | The part |
|---|---|
| `ball_bearing` | Two rings and the seals between them, no balls |
| `linear_bearing` | A linear ball bearing with its two circlip grooves; with a `slit` (adjustable clearance), or with `tracks` in its bore (a plain linear bearing) |
| `flanged_bush` | A plain bush with a flange |
| `shaft_support`, `shaft_flange` | A shaft clamped in a block, on a foot or on a flange with two holes; the clamp screw a body of its own |
| `bearing_housing` | A block with a linear bearing in it and four tapped holes; closed with an adjusting slit, or `open` for a supported rail |
| `pillow_block`, `flange_bearing` | The small bearing units on a foot or on a flange |
| `guide_rail`, `supported_rail` | A profiled rail, and a shaft on its support, with their screw holes at `build.length.pitch` |
| `rail_carriage` | A guide carriage: the steel block with its channel and tapped holes, and the two end caps |
| `spur_gear`, `gear_rack` | MitCad's [gear](../core/model-api/src/reference/holes-machine-elements.md#gear) feature: the basic rack of ISO 53 |
| `toothed_pulley` | MitCad's [pulley](../core/model-api/src/reference/holes-machine-elements.md#pulley) feature with its flanges and hub; one of fewer teeth than the feature takes has its grooves cut |
| `timing_belt` | A belt laid out straight with its teeth: a piece of one sold by the metre, or a closed belt over its pitch length |
| `toothed_bar`, `hexagon_bar` | A bar with the grooves of a T10 pulley, and a hexagon bar |
| `flange_nut` | A hexagon nut with a flange; its thread, `thread_size` and `pitch`, in a `bore` of its minor diameter |

- Threads (mitcad#6716) are thread data, as every library part's. The
  holes `tapped` and those of a pulley's `set_screw` are tapped holes. A
  `clamp_screw` has a thread on its shank and one in the part of the
  block that it is screwed into. No other field is needed: a kind with
  one of these sizes has its thread.
- Sizes are numbers in mm. Each becomes a user parameter of the design
  (`Bore`, `AxisHeight`; the length of a part cut to length is `L`). The
  sketches follow them.
- `place` `{"origin", "z", "x"}` puts the kind's own coordinates into the
  design's: where its origin lies, and where its z and x go.
- `color` (sRGB, 0 to 255) is the part's; seals, end caps and clamp
  screws have their own. Without it the part has the look of its material.
- The precision shafts, threaded rods and lead screws are the shape `rod`,
  the plate is a `plate`, and the star knobs are `none` with `commands`.

**Article numbers.** Motedis is one of the library's `suppliers`. Each
article number is on the row of its size, as `supplier_parts` with the date
it was read ([Standards and suppliers of rows](#standards-and-suppliers-of-rows)):

- A part of one size has that size as its one row (`8x15x24`). One row is
  no option to choose, and the designation does not have the row's name.
  Thus the part's name and its options are as they were without a row.
- A part cut to length has the number on the row of the stock length that
  is sold under it, or of 1000 mm for one sold by the metre.
- The component's own `supplier`, `part_number` and `supplier_url` stay.
  The Build tab's lists and the product page read them.
- The precision shafts, the threaded rods M6 to M12 and the carriage
  MGN12HA have no article number. They name the supplier only, so that the
  Supplier filter finds them.

The library's version 2.13.0 and those before have these parts made from the
supplier's CAD files. In a design, a part stays as it is until you update it. The
new bodies lie at the same mount frames. The frames that were wrong by the
dimensions, and are corrected, are: the axis height of `sk40`
(60 mm), `kp001` (19 mm) and `kp08` (15 mm), the mounting face of `scj8uu`,
and the rail's place under the carriages `carriage-hrc15fn`,
`carriage-hrc20fn`, `carriage-hrc20fl`, `carriage-hrc25fn` and
`carriage-hrc25fl` (9, 10 and 13 mm below the mounting face).
