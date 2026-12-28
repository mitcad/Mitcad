# mitcad-drafting

The 2D drafting of MitCad's Drawing workspace (mitcad#4729): pure 2D, no
OCCT, below the model. A drawing will hold one model space and each of
its sheets a paper space (mitcad#4734); a space holds from ten thousand
to a million entities, so nothing here walks every entity per command,
per mouse move or per repaint.

| Module | What it holds |
|---|---|
| `store` | The entity store (`Store<E>`, mitcad#4732, adapted from CADCraft: [third_party/cadcraft](../../third_party/cadcraft/README.md)): entities in draw order in copy-on-write chunks of up to `CHUNK_MAX` (1024), a handle index, a content token per chunk (`ChunkToken`) and one for the store, equality by pointers and tokens first, draw order moves, edits of many entities grouped by chunk, a store built from chunks as saved (`from_chunks`) |
| `index` | The spatial index each chunk carries: an `rstar` R-tree of its bounded entities' rectangles, its unbounded entities (construction lines, rays) and its bounds; private, reached through the store's chunks (`ChunkView::candidates`) |
| `query` | The queries (`Spatial`, implemented by the entity): `pick` (the nearest within a tolerance, the topmost of equals), `pick_all` (nearest first, for cycling), `window` (wholly inside), `crossing` (touching) and `view` (what a view's rectangle shows, by chunk with its token, with a level-of-detail cut that leaves out and counts entities smaller than a given size) |
| `rect` | `Rect`, `Extent` and the tests of segments, lines, rays, curves and polygons against a rectangle |
| `handle` | `Handle` (DXF group 5, written in hexadecimal digits) and `HandleSeed` (`$HANDSEED`) |
| `entity` | The entities (mitcad#4733): `Entity` (handle, `Common` properties, `EntityKind`), one kind per DXF entity type (`LINE`, `LWPOLYLINE`, `CIRCLE`, `ARC`, `ELLIPSE`, `SPLINE`, `POINT`, `XLINE`, `RAY`, `TEXT`, `MTEXT`, `HATCH`, `DIMENSION`, `LEADER`, `INSERT`, `WIPEOUT`, and from the follow-up of mitcad#4733 `ATTDEF`, `SOLID`, `TRACE`, `IMAGE`, `MLINE`, `REGION`, `TOLERANCE`, `ARC_DIMENSION`, `MULTILEADER`, `ACAD_TABLE`, `VIEWPORT` and `UNKNOWN`, any other type kept as the file has it), each field a DXF group; `Color`, `LinetypeRef`, `Lineweight`, `Transparency` and `PlotStyleRef` by layer, by block or their own; other applications' data with each entity (`Common::attached`) |
| `kinds` | The further entities' structs (`AttDef`, `Solid`, `Image`, `MLine`, `Region`, `Tolerance`, `ArcDimension`, `MLeader`, `TableEntity`, `Viewport`) and what each takes on the plane; a region's loops beside its body as the file has it (mitcad#5218) |
| `styles` | The further table entries: multiline, multileader and table styles, groups and image definitions (`MLineStyle`, `MLeaderStyle`, `TableStyle`, `Group`, `ImageDef`) |
| `raw` | What is kept as the file has it: `RawGroup` (a DXF group), `Attached` (an extension dictionary, reactors, other applications' 102 groups and extended data by application), `RawEntity` (an unknown entity with the records that follow it) and `RawObject` (a table record or object by handle) |
| `wide` | The area a polyline's width covers (mitcad#6196): each segment's band and the joints at its corners, for the renderer and the outline |
| `outline` | What an entity takes on the plane (`Outline`): its curves on `mitcad-geom2d` (a polyline's bulges as arcs, the area its width covers), a hatch's area, the box of a text, a dimension or a block reference, a point or a line without end, an unknown entity's proxy graphics (`proxy`, mitcad#4752); a text's box laid out in its style's font, width factor and slant as kept in `Entity::text_face` (`TextFace`, set by `Drafting::place`, mitcad#5015; `text_box`, `mtext_box`, `drawn_box`); the entity's `StoreItem` and `Spatial` from `Entity::outline` |
| `tables` | `Tables`: layers, line types, text styles, dimension styles and blocks (`BlockDef` with its own `Store<Entity>`), each a `Table` by handle with case-free names, the current layer and styles, and a block reference's extent (`Tables::insert_extent`); also the further styles, groups, image definitions and the file's `CLASSES`; `Tables::new` and `Tables::for_measurement` give a new drawing its defaults (its line types from the ISO or the imperial set, `ISO_LINETYPES`, `IMPERIAL_LINETYPES`, mitcad#4900), `Tables::load_linetype` another of the set, `Tables::empty` none (a file's own) |
| `space` | `Drafting`: the header, the tables (shared by snapshots), the model space and the paper spaces by sheet key, each a `Store<Entity>`, the raw objects (`Drafting::objects`, a `Store<RawObject>`) and the handle seed; `SpaceId`; `Drafting::new_in` (a new drawing in a unit), `Drafting::mm_per_unit` (a space's millimeters per unit) |
| `save` | The saved form: `SavedDrafting` (a manifest of tables, blocks and each space's chunks), chunk files `.mitcad/drafting/<aa>/<sha256>.json` with one entity per line in a `ChunkStore`, `save` writing only the chunks whose tokens changed (`SaveCache`), `save_inline` for a design of one file, `load` checking every chunk file, `FileError` in words; the raw objects in chunk files of their own (`mitcad-drafting-objects`); version 3 with the header, versions 1 and 2 still load (millimeters, their `CHAIN` named `CENTER`) |
| `command` | The command state machine (mitcad#4735): `Command` (a sequence of `Request`s, each asking for one `Value`: a point, a distance, an angle, a number, a text, a selection or an option), the `CommandLine` that turns typed text, clicks, selections, options, Enter, Cancel (Esc, keeping what was done), Back (`U`) and Repeat into those values, runs transparent commands during another and takes snap overrides (`SnapOverride`) and the point modifiers `FROM` and `M2P` at a point prompt; typed coordinates (`x,y`, `@dx,dy`, `@d<a`, `d<a`, direct distance, `#` absolute, `*` world, `Ucs`) in the drawing's units and formats, options by name or a beginning, and the `Registry` of the commands by id, name and alias (`COMMANDS`, the classic `ALIASES`, the user's alias file) |
| `units` | A drawing's unit and formats (mitcad#4900): `DrawingUnits` (the unit, `$INSUNITS`'s `Units`; `LengthFormat`, `AngleFormat`, their precisions, the base angle and direction), lengths and angles read as typed (`12'6"`, `3 1/2`, `45d30'`, `N45dE`) and shown in each format, the conversion to millimeters |
| `header` | The drawing's header (mitcad#4900): `Header` (the units, `Measurement`, the line type scales, the annotation scale, the point style, the line weight display, every other variable kept raw as `HeaderVar`), read from DXF variables and given back (`read_var`, `to_dxf`), the dash scale and point size the renderer takes |
| `dxf` | The drafting DXF reader (mitcad#4736, file fidelity in the follow-up of mitcad#4733): an ASCII DXF file's model space, tables, blocks and objects into a `Drafting` with the file's handles, block references kept as references (`read`, `read_file`, `DxfRead` with the entities read and refused by type, the file's defects with their lines and the handles it used twice), on `mitcad-dxf`'s tokenizer; `sample_drawing(n)`, a generated drawing of n entities |
| `snap` | The snaps (mitcad#4738): `snap` (where a pointer lands in a space: the object snaps `SnapKind` of the entities the index finds near the pointer, ranked; then the guides of `snap/guides.rs`: object snap tracking from acquired and temporary points, polar tracking, ortho and the grid, in the UCS), `SnapSettings` (the drawing's running snaps, tracking, polar angle, ortho, grid, kept in its `Header`), `SnapAsk` and `Snapped` (the point, the snap or guide, its lines and hint), and `Tracker` (points acquired by resting on them for `DWELL`) |
| `layers` | Layers and the properties they drive (mitcad#4743): `resolve` (an entity's color, line type, line weight, transparency and visibility as drawn, by layer through its layer and by block through the reference it is drawn through, a layer-0 entity of a block on the reference's layer), `Resolved::shown_in` (with a viewport's own frozen layers); `Tables::add_layer`, `edit_layer` (`LayerEdit`, checked before anything is set), `set_current_layer`, `isolate_layers`, `unisolate_layers` (the states given back, `Tables::isolation`, saved) and `layer_previous` (the states before each change, 32 at most, not saved); `common_properties`, `PropertyChange` and `match_properties` (`MatchProperty`) of a selection; the names the UI shows (`color_name`, `linetype_name`, `lineweight_name`) |
| `properties` | An entity's own geometry for the Properties palette (mitcad#4743): `geometry` (a line's, circle's, arc's, ellipse's, point's, polyline's, construction line's, text's and block reference's values, each `GeometryField` with its kind, value, text in the drawing's formats and whether it can be set) and `set_geometry` (one typed again, in the drawing's units); `properties::palette` (mitcad#5217): every kind's own rows besides its geometry (`rows`: a text's style and justification, a hatch's pattern, a dimension's style and overrides, a block reference's attributes and dynamic properties, and so on), merged over a selection of one kind (`selection_rows`, none where the entities differ, without keeping each entity's rows) with their choices (`add_choices`), set from typed text (`set_row`, `set_dynamic_row`), and the transparency and plot style forms the palette shows and takes |

| `properties` | An entity's own geometry for the Properties palette (mitcad#4743): `geometry` (a line's, circle's, arc's, ellipse's, point's, polyline's, construction line's, text's and block reference's values, a multiline text's line spacing, background mask and columns from mitcad#5222, each `GeometryField` with its kind, value, text in the drawing's formats and whether it can be set) and `set_geometry` (one typed again, in the drawing's units) |
| `render` | The drafting renderer (mitcad#4737): what a view of a space's window shows at its pixel size (`render_view`, `ViewSpec`), tessellated within half a pixel, as tiles by chunk token (`ViewTiles`, `Tile`, `PenGroup`, `TextRun`): only the tiles of chunks the asker does not hold, with every shown chunk's token in draw order; colors, line weights, transparency and line types resolved by layer and by block, dashes by the line type scales, points by `$PDMODE`, block references expanded, hatches filled or their pattern lines cut to the boundary; a multiline text from its kept layout, its runs wholly outside the window left out of the tile (mitcad#5321) |
| `select` | Selection (mitcad#4739): `in_window` (a window or a crossing through the spatial index, `WindowKind::of_drag`), `under` and `picked` (the entities under a click, nearest first, for cycling; a dimension found on its own lines and text, not the box round its points, `near`, mitcad#5351), `under_of` (only of the types an entity step takes, `Request::types`), `all`, `selectable` (shown and not on a locked layer), `Selection` (the selected entities in order, the previous selection) with MitCad's and the classic click rules (`ClickRule`, `Modifiers`) |
| `grips` | Grips (mitcad#4739): each kind's grips (`grips`, `Grip`, `GripKind`, `grip_at`), `stretch` (a grip dragged), `GRIP_LIMIT`; the hot grip's move, rotation, scaling and mirror are `modify::transform`'s |
| `transform` | The modify commands' transforms (mitcad#4741): `Similarity` (a move, a turn, a uniform scale, a mirror and what they make together) and `EntityKind::transform`, exact for every kind (arcs' angles swapped by a mirror, ellipses' parameters mirrored, bulges' signs, block references' scale, hatches, dimensions, text by `$MIRRTEXT`), `EntityKind::refuses` (a region whose body was not read, an unknown entity, a viewport turned or mirrored; a region with loops maps them, a mirror turning each loop round, mitcad#5218), `transform_xdata` (extended data by its group codes), `Entity::transform` and `transform_common` (an entity with its extended data and its annotative representations' offsets, mitcad#4901); `Placement` (an affine map, a block reference's: `place_kind`, `place_common` place an entity by it, through `EntityKind::transform` when it is a similarity, else only the kinds that stay what they are, mitcad#4747). The one set of per-kind transforms: Move, Rotate, Scale, Mirror, Align, Stretch, the hot grip's modes, Explode, the block editor and Paste use it, and the moves make associative hatches follow their boundaries (`hatch::follow::follow_edited`) |
| `modify` | What the modify commands do to a space (mitcad#4741): `transform` (the selection by handle, in draw order, or copies on top with new handles; a hatch's and a leader's links, a dimension's or a table's block), `erase`, `draw_order` (`Order`), `stretch` by a crossing window (`EntityKind::stretch`), `selection_extent`, `path_stations` (a path array's places); `mirror_text` (`$MIRRTEXT`) |
| `text` | Texts (mitcad#4744): the single-line codes (`%%c`, `%%d`, `%%p`, `%%u`, `\U+`) and the multiline formatting codes parsed into paragraphs and spans (`parse_line`, `parse_mtext`, `plain_mtext`), the fonts' metrics (`FontKind`, `FontMetrics`, the sheets' font `SheetFont`, moved here from `mitcad-model-drawing`, and a shape font's widths from mitcad#4903's font library, `style_shape_fonts`, `ShapeMetrics`), the layout of a text and a multiline text into runs (`lay_out_text`, `lay_out_mtext`: alignment, fit, aligned, wrapping, line spacing, stacks), and text styles (`TextStyleUse`, the style a text is written and drawn with; `Tables::add_text_style`, `edit_text_style` with `TextStyleEdit`, `set_current_text_style`, `text_style_for`; `Tables::text_face` and `Drafting::text_style_changed`, what a text's box takes from its style, followed when it changes, mitcad#5015); a multiline text's paragraph properties (`\p`: indents, tab stops, spacing before and after, its own line spacing; `ParagraphProps`), the three stacks (`StackKind`), its columns, background mask and line spacing style (`frame`: `Columns`, `Mask`, `SpacingStyle`), the paragraphs laid out with their indents, tabs, lists and stacks flowing from column to column (`paragraphs`), and the paragraphs as the in-place editor shows and gives them back (`rich`: `to_rich`, `from_rich`, mitcad#5222); a multiline text's layout kept by its text, style metrics and look, so that it is laid out once per change, not per view or pick (`cache`: `laid_mtext`, `layouts_made`, mitcad#5321) |
| `hatch` | Hatching (mitcad#4746): `pat` (pattern definition files, `.pat`: `PatternDef`, its lines on a drawing), `library` (our own definitions of the standard and ISO patterns in `patterns.pat`, `SOLID`, user-defined lines, the user's own file), `boundary` (a hatch's loops around a picked point with its islands, `Islands`, or of selected objects: the curves split at their crossings into faces with `mitcad-geom2d`), `follow` (an associative hatch finding its loops again from its sources after an edit) |
| `blocks` | Blocks (mitcad#4747): `define_block` (of a space's entities, `Originals` Convert, Keep or Delete), `insert_block` (`InsertSpec`: scale, rotation, a rectangular array, attribute values), `set_attributes`, `explode` (keeping the look), `open_block_edit` and `close_block_edit` (a block edited in place, `BlockEdit` in the tables, saved), `block_changed` (references' extents and attributes follow in every space and nesting block); `Placement`, `place_kind` (re-exported from `transform`) |
| `inquiry` | Measure and List (mitcad#4750): `Report` (rows of a key, a name, the value shown in the drawing's formats and the value itself; List's groups by entity), `distance_report`, `angle_report` (`angle_at`, `angle_between`, an arc's sweep), `radius_report`, `area_report` (`points_area`, `entity_area`: circles, ellipses, polylines closed by their chord, splines, hatches less their holes, wipeouts, solids), `entity_length`, `list_report`, `show_area` |
| `clipboard` | Copy and paste (mitcad#4750): `Clip` (the entities in draw order with the layers, line types, styles, image definitions and nested blocks they need, the base point and the space's unit; `ClipSource`, a drawing's or a sketch's, mitcad#4754), `copy`, `paste` (new handles, references between the entities and to the tables remapped, the target's entries kept by name, anonymous blocks renamed, scaled by the units' ratio), `lower_left`; the paste's move and scale are `transform`'s |
| `annotation` | Annotation scaling (mitcad#4901): `AnnoScale` (paper to drawing units, typed `1:50` or `1/4" = 1'-0"`), the standard metric and imperial lists and the drawing's own (`Tables::scales`, `ScaleEntry` with its file's `SCALE` object), `Annotative` (an object's representations, `ScaleRep`, the first its default) on `Common::annotative`, the `Annotate` trait each annotative kind implements (its anchor and paper-sized parts), `shown` (what a view of a scale draws), `Drafting::annotate_new` (new objects of an annotative style), `Drafting::dimension_scale`, the scale list and object scale edits, the DXF reading of annotative objects' context data (`annotation/dxf.rs`), and the context data through the transforms (`annotation/context.rs`, mitcad#5015: `ScaleRep::moved` composed by `transform_common`, `map_context` by the object's class, `context_object`, `Drafting::copy_context_data` for a copy) |
| `shx` | Shape fonts and shape files (mitcad#4903): MitCad's own reader of compiled shape fonts (`read_shx`: text fonts, Unicode fonts, big fonts, extended big fonts) and shape sources (`compile_shp`) into a `ShapeFont`, the pen of the shape description language (`ShapeFont::glyph`, `Glyph`), a line of text drawn with a style's fonts (`outline_text`, `measure_text`, `fit_width_factor`, `StyleFonts`, `TextShape`, `TextOutline`), a complex line type's shape (`ShapeFont::shape_outline`), and the font folders with the substitution of a missing font (`FontLibrary`, `FontMap`, `Resolution`); MitCad's own font MitCad Lines (`fonts/mitcad-lines.shp`) |
| `plot` | Plotting (mitcad#4749): `PlotPens` (the plot settings' pens: a plot style table's color, gray, screening and line weight per pen, by color index or by plot style name, line weights off or scaled), plot style tables (`table.rs`: `PlotStyleTable`, `read_table` of `.ctb` and `.stb` files, MitCad's `monochrome.ctb` and `grayscale.ctb`), page setups (`setup.rs`: `PlotSettings` kept in `Tables::plot_settings` by paper space, `PageSetup` read from a file's `PLOTSETTINGS` and `LAYOUT` objects, `$PSTYLEMODE`, the `ACAD_PLOTSTYLENAME` names), `plot_view` (a view drawn by the renderer with the pens) |
| `proxy` | Proxy graphics (mitcad#4752): an unknown entity's `ACAD_PROXY_ENTITY` graphics (92 and its 310 groups) read into curves (`curves`): lines, polylines, polygons, circles and arcs through their points or by center, under the model transforms they push and pop; other primitives skipped by their size |
| `sketch_interop` | Sketch interop (mitcad#4754): a sketch's curves and points as a drafting clip in millimeters (`sketch_clip`, `SketchPiece`; the curve's entity by its shape, `kind_of_curve`; construction geometry on the layer `construction` with MitCad's mark `SKETCH_APP`, mitcad#5190, the rest on `0`) and a clip as the sketch's DXF drawing (`clip_drawing`, `SketchDrawing`: block references expanded, texts as text, each entity's `SketchRole`, the kinds a sketch has no place for counted in `left_out`), which the sketch's own DXF import (`mitcad-dxf`, `mitcad_model::sketch::dxf`) inserts |
| `dynamic` | Dynamic blocks (mitcad#4755, mitcad#5191): read from the objects a DXF or DWG file kept (`DynamicBlock`, `DynamicReference`, `NodeKind`, `dynamic_blocks`, `dynamic_block`, `reference`), their parameters and actions decoded (`layout`), a reference's values (`ReferenceValue`) and a value or visibility state set (`set_dynamic_value`, `ValueChange`, `set_visibility_state`, `StateSet`); every version from R2004 (`versions`), a reference's own grips (`DynamicGrip`, `GripShape`, `dynamic_grips`, `grip_value`, `flipped_value`, `grip_choices`) and constraint values solved (mitcad#5230); see "Dynamic blocks" below |
| `xref` | External references (mitcad#4755): `attach`, `reload`, `bind` (`BindMode`), `detach`, dependent names (`<reference>|<entry>`), paths stored relative (`stored_path`, `resolved`); an opened file's references loaded (`load_opened`), base points, nested references (`read_reference`, mitcad#5192); see "External references" below |
| `purge` | Purge (mitcad#4757): `purge` (the table entries and blocks nothing uses, round after round; zero-length geometry and empty texts of the spaces when asked; `PurgeKind`, `PurgeOptions` with `*` and `?` wildcards, `Purged` with its `Report`), `purgeable` (the same on a copy), `zero_length`, `empty_text`; what uses an entry is gathered with the clipboard's `Needs` |
| `audit` | Audit (mitcad#4757): `audit` (each `Defect` found, named in words, and fixed when asked: the handle seed, layer 0, current entries, blocks holding themselves, invalid geometry, missing blocks, images, layers, line types, styles and entities, lost constraints), `check` (on a copy), `invalid_geometry`, `Audited` with its `Report` |
| `overkill` | Overkill (mitcad#4757): `overkill` (of the entities given, duplicates within a tolerance and agreeing in the properties not ignored erased, the first in draw order kept; collinear lines and arcs of one circle within, overlapping or meeting end to end combined; bound entities kept), `OverkillOptions`, `Ignore`, `Overkilled` with its `Report` |
| `layers::manage`, `layers::states` | Layer delete, merge and tools, layer states (mitcad#5224): `delete_layers` (`LayerEntities` moved or erased; layer 0, Defpoints, the current layer and a reference's layers refused), `merge_layers` (every space and block), a deleted layer forgotten by viewports, Unisolate, Layer Previous and the states; `Tables::all_layers` (`AllLayers`), `picked_layers` (`PickedLayers`), `edit_layers`, `change_to_current`, each one Layer Previous step; `save_layer_state`, `restore_layer_state` (a `StateProperty` mask, the layers not in it turned off when asked, VP Freeze for the caller's viewport), `rename_layer_state`, `describe_layer_state`, `delete_layer_state`, `import_layer_states` (by layer name), read and written in place in `Drafting::objects` as DXF keeps them (the LAYER table's `ACAD_LAYERSTATES` dictionary of `XRECORD`s); the Layer command and the layer tools of the command line in `command/layer_cmds.rs` |
| `region` | Regions (mitcad#5218, "Regions" below): a region's loops (`RegionLoop`, the area on each loop's left), `Region::area`, `perimeter`, `contains`; Boundary (`boundary_at`, `BoundaryObject`, `loop_polyline`), Region (`make_regions`), the booleans (`combine`, `region_boolean`, `RegionOp`); `sat`: the body a file keeps read into loops (the text form, a newer file's binary form) and written from them: the text form up to R2010 (`sat_text`, `body_groups`), the binary form for the data storage section from R2013 (`sab_bytes`, `stored_groups`, mitcad#5369; `written` and `unwritten` choose per version, keeping a file's stored body, mitcad#5251, mitcad#6171) |
| `drafted_curves` | The lines, arcs, circles and polyline segments a view of the model space shows (mitcad#6831): `CurveView` (the tables, the space, the window and the layers the view freezes) with `curves` (those in a rectangle, block references' contents too, nested, arrayed and clipped), `nearest` (to a click) and `curve` (where one is now, or why it is not shown, in words); `DraftedItem` names one: its entity, a polyline's segment and the references it is seen through (`ReferenceCopy`), so that a drawing sketch finds it again after an edit |
| `turn` | `Turn` (mitcad#6837): how far a sheet's view of the model space is turned, degrees counter-clockwise, its quarter turns exact |
| `matching` | Match Properties' special properties (mitcad#5228, mitcad#5324): `match_entity` copies the general properties and the special ones (`MatchProperty::Text` … `Multileader`) between entities of the kinds that have them, for the command line's Match Properties and `drafting_match_properties` alike; `copies` tells whether a property passes from one kind to another |

## The store

An undo snapshot is a clone of the store: it copies the chunk and shard
pointers, about a thousand of each for a million entities. An edit copies
the one chunk (and handle shard) it touches, gives that chunk a new
content token and loads that chunk's index again, so

- comparing a space with its snapshot looks at the edited chunk only
  (`PartialEq`, `same_as`);
- a view keeps what it drew of a chunk (a tile) under the chunk's token
  and draws again only the chunks whose tokens changed;
- a save writes again only the chunks whose tokens changed (mitcad#4733).

New entities go on top of the draw order into the last chunk; a chunk
that grows past twice `CHUNK_MAX` through moves in the draw order is
split. An entity's `StoreItem::extent` is computed when it is added or
edited and kept in its chunk's index.

## The queries

Each query asks each chunk's index for candidates (a chunk whose bounds
miss the rectangle and that holds no unbounded entity is passed over at
once) and tests only those exactly through `Spatial`. A pick looks within
a square of the tolerance around the point; the window and crossing
queries and the view within their rectangle. Results are in draw order;
`view` gives them by chunk with the chunk's token.

## Entities, tables and the saved form

Entities are DXF's, so that the DXF and DWG readers and writers map
them one to one; they differ where MitCad's JSON does: radians, 2D
points, and table entries named by handle (a rename touches
the table only). Texts and dimensions are found by boxes from their
points and letter heights until the text layout and the dimension
drawing give their outlines; a block reference by the rectangle of its
block's entities, worked out when it is added (`Drafting::add`,
`Drafting::place`) and kept with it, so the index needs no tables.

A save keeps each store's chunks: a chunk file is named by the SHA-256
of its bytes, and the `SaveCache` remembers the file of each chunk
token, so the next save encodes and writes only the chunks edited since.
Reading builds the stores from the chunks as saved and fills the cache,
so a drawing read and saved again writes nothing. The form is in
`core/model-api/src/reference/drafting.md`, "2D drafting". Version control and
the design file reach the chunk files with the drawing in the design
(mitcad#4734): `SavedDrafting::references` lists them.

## Tests

`cargo test -p mitcad-drafting`, the ctest `core.drafting`. The store's
and the queries' tests use a small entity of lines, arcs, circles and
construction lines (`src/test_shapes.rs`): a store of a million entities
built and edited (one chunk copied, one token changed), each kind of edit
changing exactly the tokens of the chunks it touches, and every query
checked against a scan of all entities on random drawings, after rounds
of removals, moves and insertions, and on a million entities.
The entities' tests (`src/entity_tests.rs`) write and read every kind
and the properties' forms and check what each kind takes on the plane;
the saved form's (`src/save_tests.rs`) save the entities of five
chunks, edit one and save again (one chunk file written, one line of
the manifest changed), read it back, and refuse damaged and missing
chunk files.

## Units and the header

A drawing's lengths are in its own unit, as a DXF file has them
(mitcad#4900): the reader converts nothing, so an inch, a meter or a
unitless file is read, saved, opened and written with its values
unchanged. The model space and blocks are in the drawing's unit, a
sheet's paper space in paper millimeters; where they meet the sheets or
the 3D model the conversion is explicit (`Drafting::mm_per_unit`, a
model space viewport's projection). The JSON of the drafting commands
is in the drawing's unit too, the one exception to MitCad's millimeters
(`core/model-api/src/reference/drafting.md`, "Drawing units and header
variables"). The header keeps every variable of the file, those MitCad
uses as fields and the rest raw; the line types of a new drawing come
from the set of its measurement, and a line weight is one of the 24
standard ones. Tests: `src/units/tests.rs` (every format shown and read
back), `src/header/tests.rs` (the variables read, kept and given back),
`src/dxf/tests.rs` (`lengths_keep_the_file_unit`), `src/save_tests.rs`
(version 2 loading).

## The command line

A command asks for one value per step; the `CommandLine` keeps the
drawing as it was when the command started (a clone: chunk pointers
only) and the values the command took. Back starts the command again
from that drawing and gives it every value but the last; a refusal does
the same with all of them, so a command that changed the drawing before
it refused leaves nothing behind. A command that ends (finished, Esc,
or another started) and changed the drawing hands the start out
(`Response::before`) for the model's one undo step; what it did stays.
A transparent command runs on a `Running` of its own while the command
it interrupts waits; when it ends, its values go into that command's
list as one entry, given again with the rest after a Back. Commands must
therefore follow from their start drawing and their values alone. The
tests (`src/command/tests.rs`) drive a test polyline, a probe of every
kind of value and a transparent setting through every input form, Back
and `U`, Esc, Repeat and the empty Enter, refusals, aliases and the
alias file, snap overrides, `FROM` and `M2P`, `#` and `*` with a turned
user coordinate system, an inch drawing's feet and inches, and a command
on a hundred thousand lines that changes one chunk token.

The draw commands (mitcad#4740) are `src/command/draw*.rs`: Line,
Polyline, Circle and Donut, Arc, the closed shapes (Rectangle, Polygon,
Revision Cloud, Wipeout), Ellipse, Spline (its fit-point interpolation,
a natural cubic with chord-length knots, its own small solve) and Point,
Construction Line and Ray. What they share is in `src/command/draw.rs`:
`add_entity`, `put_entity` (a command's one entity changed in place as it
goes on, a polyline growing by a segment), plane geometry (a circle
through three points, bulges, the circle tangent to two curves for Ttr)
and the tests' `Typist`, a command line typed into. Ttr picks with the
store's index (`Store::pick`); no command walks every entity. Each module
tests its own command through the command line.

## The DXF reader

`dxf::read` keeps a file's entities as DXF has them (the entity model is
DXF's), where `mitcad-dxf`'s reader, which stays for DXF into a sketch,
flattens them. It reuses that crate's tokenizer (`mitcad_dxf::tokenize`,
`sections`, `records`) and was written from the DXF reference alone,
never from another program's reader. Lengths are kept as the file has
them, `$INSUNITS` the drawing's unit (none: unitless), and the `HEADER`
section's variables go into the header; an entity seen from below (extrusion
0, 0, -1) is mirrored, one tilted out of the plane is not read. Block
definitions are read before the entities, every block named first, and
the extents of references in blocks are worked out innermost first.

Nothing of the file is dropped: entities, table entries and objects keep the file's
handles, and new handles start past the file's (`$HANDSEED` and every
handle it uses); a handle used twice is given a new one, counted and
said. Other applications' extended data, extension dictionaries,
reactors and 102 groups stay with what carries them. An entity it does
not read, or reads with a defect, becomes an `UNKNOWN` entity with its
groups (but the common properties) and the records that follow it; it
is drawn and found by nothing, saved and loaded as it is. Table records
and objects MitCad does not model (`VPORT`, `APPID`, the layouts'
blocks, a 3D `VIEW`, dictionaries, `XRECORD`s, multileader and table
styles, …) are raw objects by handle, the `CLASSES` kept in the tables.
Named views (`VIEW` records that look straight down, mitcad#5226,
`named_views.rs`) are MitCad's table `tables.views`, and the `*ACTIVE`
viewport's window is the model space's active view
(`tables.active_view`), the viewport itself kept raw and its window
written over it. Raw groups are
the file's text, in the file's units. The tables have the file's
entries only: what DXF needs and the file lacks (layer `0`, line type
`Continuous`, a `Standard` style for a text or tolerance without one)
is added, and said; a new MitCad drawing keeps its defaults.

The tests (`src/dxf/tests.rs`) read every entity kind, the tables,
nested blocks, units, a mirrored arc, what is not read and the file's
defects, a generated drawing of a hundred thousand entities, and the
2D DXF corpus
when `MITCAD_DXF2D_CORPUS` names it (`dxf-2d/` of the test files: each
file's counts reported; a file that does not read or has defective
entities must be in its `known.txt` with the defect).
`src/dxf/fidelity_tests.rs` reads a file's handles, other applications'
data, an unknown entity and raw objects, saves them in one file and in
chunk files and loads them the same, counts a handle used twice, and
reads each further kind.

## The DWG read

`dwg::read` (mitcad#4752) reads a `.dwg` drawing of R13 to R2018:
`mitcad-dwg` decodes its objects into DXF's groups (`to_dxf::convert`)
and the DXF reader reads them (`dxf::read_pairs`, what `dxf::read` does
after the file's lines), so that a `.dwg` opens as a `.dxf` does, its
layouts as sheets. `DwgRead` adds what the 2D read leaves or draws
otherwise (3D entities, flattened ones, those drawn by their proxy
graphics, objects kept as stored, entities kept without proxy graphics
and so drawn by nothing) and `notes` says it in words; `plane_entities`
is its 2D content (File › Open of a `.dwg` adds a drawing only with some,
beside the 3D import). An unknown entity with proxy graphics
(`ACAD_PROXY_ENTITY` and its 310 groups) is drawn by them: `proxy.rs`
reads their lines, polylines, polygons, circles and arcs under their
model transforms (texts, meshes and others skipped) as the entity's
outline, so it is drawn and found as plain geometry, read only. Tests:
`src/proxy.rs`; `src/dwg/tests.rs` (the 2D test drawing of every
version: its dimension style table, arc length dimension, multileader and
its style, table and its style; the 2D DWG
corpus under `MITCAD_DWG2D_CORPUS`, `mitcad_testfiles/dwg-2d/` and the
sample drawings, each folder with its `known.txt`).

## The DWG write

`dwg::write` (mitcad#4877) writes a drawing as a `.dwg` file: the DXF
writer writes it in the form of the version chosen (`dxf::in_version`;
by default the drawing's own, R2000 when its own is not one written),
and `mitcad-dwg`'s `from_dxf::write` writes those groups as the file's
objects: the model space, each sheet's paper space as a layout with its
viewports, the tables, blocks, groups, styles, MitCad's constraint
records and every object kept, the named views and every viewport
table entry (the active viewport, a tiled configuration's tiles, the
named configurations; read from a `.dwg` or `.dxf` and kept as raw
objects, mitcad#4877); fields and the field list from R2004, each
field's evaluated text as it was (fields are not evaluated); regions in
every version, tables with their styles from R2004, multileaders with
their styles and context data from R2007 (mitcad#6601). In R2000 and
R2004, which have
no multileaders, the `.dwg` has each multileader as the DXF writer's
form of the version gives it, its older equivalent: a leader with its
multiline text or block reference, linked both ways;
the multileader styles an R2004 drawing's DXF groups carry are left out
of it, said. Objects a `.dwg` gave that the read kept as stored
(proxies, the format's constraint groups) go back as they were when the
file is written in the version they came in; into another version they go
as proxies with their data, but into R2000, and from R2007 on into R2004:
there they are left out, said (mitcad#6601). The 3D entities of a mixed
drawing go back into its own file unchanged: `dwg::read_with_bodies`
gives them beside the drawing, which holds a raw object of each at its
place, and `dwg::write_with_bodies` puts them back; one that cannot go
back unchanged is counted in `DwgWritten::bodies_left_out` for the save to
ask (mitcad#6601, `core/dwg/README.md`). `read` and `write` leave them to
the 3D import. R2000 is
written whole, R2004 to R2018 with the sections the DWG read reads;
`DwgWritten::left_out` names what was left out (`core/dwg/README.md`,
"2D drawings from DXF's groups"), `DwgWritten::notes` in words what the
version's form left out or wrote otherwise (mitcad#5249). A multiline
text's columns go as the version keeps them: a text per column in R2000
and R2004, the text with its linked column texts in R2007 to R2013
(`ACAD_MTEXT_COLUMNS`, read back into one text), and in R2018 the
text's own fields, written from the R2018 groups' embedded object and
read back as it, so the text comes back as one text in columns with no
note (mitcad#5254; tests in `src/dxf/mtext_tests.rs`).
Tests: `src/dwg/write_tests.rs` (the 2D test
drawing of every version written, compared with the drawing in the
version's form, MitCad's constraints and a kept constraint group, each
read back by the DWG read; tables and their styles back from
R2004 on, fields and the field list back, regions back in every version,
with `MITCAD_DXF_PROBE_DIR` kept as `4877/tables-<version>`,
`4877/table-fields-<version>` and `4877/regions-<version>`),
`src/dwg/view_tests.rs` (the views' test
drawing of every version and a `.dxf` drawing's views and viewports
through `.dwg` and `.dxf`) and `src/dwg/mleader_tests.rs` (an annotative
multileader with a scale added back from R2007 on with its style and
context data, kept as
`4877/mleader-annotative-<version>.dwg` with `MITCAD_DXF_PROBE_DIR`; in
R2000 and R2004 the `.dxf`'s and the `.dwg`'s leader with its hook line
and its text, linked both ways, kept as `4877/mleader-<version>.dwg` and
`.dxf`).

## The renderer

`render_view` (mitcad#4737) draws a window of a space at a pixel size
(the drawing's length of one pixel). It asks the store's `view` for the
entities the window shows, by chunk, without those smaller than a pixel
(an extent without size, a point, is never left out), so a view never
walks the whole space: a hundred thousand lines zoomed in draw only the
few in the window. Each chunk becomes a tile; a view keeps its tiles by
chunk token for one window and pixel size and asks again with the tokens
it holds, so that an edit brings back only the tiles of the chunks it
changed. `style_key` names what the tiles depend on besides their chunks
(the header's scales and point style, the layers, line types and blocks);
a view drops its tiles when it changes.

- **Pens:** colors by layer and by block resolved (indexed ones to red,
  green and blue by `indexed_rgb`; color 7 is the view's ink, given as no
  color so that the app chooses it by the background it draws on, black
  or white, mitcad#5227: `app/drawings/DraftBackground.hpp`), line
  weights (entity, layer, block, the default 0.25 mm) given only when
  `$LWDISPLAY` is on, transparency; a locked layer's entities (and a
  block's drawn through a reference on one) at half their opacity. A
  tile groups its shapes by pen.
- **Dashes:** a line type's pattern times `Header::dash_scale`
  (`$LTSCALE`, the entity's own scale, `$PSLTSCALE` in a model space
  viewport, `$MSLTSCALE` with the annotation scale in the model space);
  in a paper space in paper millimeters. A pattern shorter than two pixels
  is drawn continuous, and so is a curve of more than 20 000 periods.
  Each segment of a polyline starts the pattern anew, or with
  `Polyline::linetype_gen` the pattern runs on over all its vertices, a
  dash going round a corner (mitcad#6468); the modify commands that make a
  polyline anew keep the setting beside its width.
- **Polylines with a width** (mitcad#6196) are filled at their size in the
  drawing's units, in block references scaled with them: `wide` gives
  each segment's band (from its start width to its end width, along a line
  or an arc, square at its ends) and each corner's joint (a miter up to
  four half widths from the vertex, else cut straight across). A tile keeps
  them as `PenGroup::bands`, rings that overlap, all counter-clockwise, for
  the nonzero rule, so that a polyline crossing itself or another stays
  filled and a see-through one is painted once. A dashed line type dashes
  the band along each segment; a segment narrower than a pixel is drawn as
  its line. The views, the PDF and the SVG fill the same bands, a clip
  boundary cuts them (`Region::cut_bands`), and `Outline` finds a click
  by them.
- **Curves** within half a pixel at every zoom: arcs and ellipses by their
  radius, a spline (mitcad#6468, `render/spline.rs`) by its second
  derivative in each knot span, a span the window does not show as one
  chord. Snaps and picks take the curves themselves.
- **Points** by `$PDMODE` (dot, nothing, plus, cross, tick, with a circle
  or a square) and `Header::point_size`.
- **Block references** with their blocks' entities moved, scaled and
  turned (a dimension's block too), arrays of copies, by-block properties
  and layer 0 from the reference, up to `MAX_DEPTH` (8) deep, attributes as
  texts; a block's entities are found through its own index.
- **Hatches:** solid ones filled; a pattern's lines cut to the boundary
  loops (even-odd), filled where they are denser than the screen shows.
  Only the lines and dashes the window shows are made (mitcad#6468), each
  where the whole pattern has it, so a large hatch zoomed in, or a part of
  it in a plotted viewport, has its lines however many the whole has.
  In a block reference a family's dashes are scaled by what the reference
  does to lengths along that family's lines, so with unequal X and Y scales
  a brick pattern's joints stay as high as their courses (mitcad#6492,
  `render/hatch_scale_tests.rs`).
- **Texts** as runs from their baseline's start with their height, turn
  and box width, a multiline text a run per line; the app paints them.
- Construction lines are cut to the window; other kinds are drawn by their
  outline.

Tests: `render/tests.rs` (dashes by each scale, point styles, line
weights, colors and layers, a polyline's pattern over its vertices,
splines at each zoom, windows and culling, tiles by token after an edit, a
hundred thousand lines, block references, construction lines, hatches, a
large one zoomed in, texts), `render/wide_tests.rs` (polylines with a
width: constant, tapered, on an arc, closed, dashed, in a scaled reference,
clipped, picked).

A pattern's line `k` has its origin at `base + offset * k`, and its dashes
start there: `offset` holds the stagger along the line as well as the
distance across it, so the joints of a brick pattern stand half a brick
apart from course to course (mitcad#6483, `render/hatch_stagger_tests.rs`:
a brick bond whole and zoomed in on a part of a large one, a stagger of a
third turned in a mirrored reference).

## Selection and grips

`select` (mitcad#4739) answers a click, a window and a crossing through
the store's spatial index, never by walking a space: a window takes the
entities wholly inside it, a crossing those it touches too; a drag from
left to right is a window, one from right to left a crossing. Entities
that are not shown or are on a locked layer are never selected. A
`Selection` keeps the selected entities in the order they were taken and
what the last command took (previous); `ClickRule::Mitcad` (a click
replaces, Ctrl or Shift toggles) is the default and `ClickRule::Classic`
(a click adds, Shift removes) the preference's.

The command line keeps a selection (`CommandLine::selection`): a command
whose first step asks for one takes it at once (noun-verb); at a
selection prompt the view's clicks and windows add to it and Enter gives
it (verb-noun), and `ALL`, `P`, `W` and `C` are typed there. Grip Edit
(`grip_edit`, `command/grip.rs`) is the hot grip: its selection, the grip,
then Stretch, Move, Rotate, Scale or Mirror about it (Enter goes on to the
next), each value typed or given by the pointer. `render_selected` draws
the selected entities the window shows for the view's highlight, at most
`HIGHLIGHT_LIMIT`.

Tests: `select/tests.rs` (windows and crossings against a scan of every
entity, the click rules, cycling, previous, locked layers, the highlight),
`grips/tests.rs` (each kind's grips, stretching, the similarities, a
mirrored arc and text), `command/grip/tests.rs` (noun-verb and verb-noun,
a grip stretched by a typed distance, the modes, locked layers).
## The modify commands

The transform group of the modify commands (mitcad#4741) is in
`command/modify_cmds.rs` (Erase, Move, Copy, Rotate, Scale, Mirror,
Stretch, Align, Draw Order) and `command/array_cmd.rs` (rectangular,
polar and path arrays), on `modify.rs` and `transform.rs`. Each command
selects first through `command/select.rs` (`Selecting`): the selection
request's handles add to the set, Enter ends it, a handle not in the
space or one the command cannot take is refused. The selection ticket
(mitcad#4739) replaces that step; the commands only take its handles.

- **One undo step:** the command line keeps the drawing a command started
  on; Copy's copies and an array's items are made within the one
  command.
- **By handle, by chunk:** the selection is found through the store's
  handle index and sorted by draw position; mapped entities replace
  theirs through `Store::modify_many` (one write per chunk), copies are
  appended. Nothing walks the space: a move of one line among 100 000
  changes one chunk's token.
- **Exact:** a similarity maps every kind without approximation; what
  cannot be (a region whose body was not read, an unknown entity, a viewport's upright
  window) is refused before anything changes.
- **Blocks of drawn lines:** a dimension's, an arc dimension's or a
  table's block is mapped with it, in place when it is the program's own
  (anonymous) and not copied, else as a new anonymous block (`*D…`).
- **Arrays** make at most `MAX_ARRAY_ENTITIES` (100 000) entities; a
  path array spaces its items by length along the path's curves.

Tests: `transform/tests.rs` (every kind moved and back, the geometric
kinds' extents turned, scaled and mirrored, each kind's rules,
`$MIRRTEXT`, extended data), `modify/tests.rs` (handles and draw order,
links, blocks, erase, draw order, stretch, path places),
`command/modify_tests.rs` (each command through the command line, Back,
Copy, Reference, the arrays, 100 000 lines).

## Modify commands

The geometry group of the modify commands (mitcad#4742), in
`command/modify/`: Offset, Trim, Extend, Fillet, Chamfer, Break, Break at
Point, Join, Explode and Lengthen, appended to `COMMANDS` (the classic
aliases `O`, `TR`, `EX`, `F`, `CHA`, `BR`, `J`, `X`, `LEN`).

- **The one-object prompt** (`command/pick.rs`): `Ask::Entity` asks for
  one entity and where it was picked; the line's `Input::Pick` (a click
  on an entity) answers it as `Value::Pick`, a typed or clicked point as
  the nearest entity through the index (`picked`). Selection sets are
  mitcad#4739's; this is the smallest prompt the commands need.
- **Geometry** is `mitcad-geom2d`'s: `intersect::intersections` for the
  cuts, `offset::compute` (curves) and `bulge::BulgePath::offset`
  (polylines, corners sharp, arcs and widths kept), `meet::meet_results`
  and `fillet::fillet_at` for two objects' corner, `BulgePath`'s
  `piece`, `fillet_vertex`, `chamfer_vertex`, `move_end` and `append` for
  polylines. `modify::Shape` is an entity as a curve or a bulge path with
  one parameter along it.
- **Scale:** the edges near an object come from the space's index
  (`Store::crossing` round its bounds); Extend looks along the end's run
  piece by piece and stops at the first piece with an edge.
- **Settings** in the header as raw variables: `$OFFSETDIST` (-1:
  Through), `$FILLETRAD`, `$CHAMFERA`, `$CHAMFERB`.
- **Results** keep the handle of the object changed. An offset copy is
  added with the object's properties at the top of the draw order; a
  second piece (Trim, Break) is added just above the object with its
  properties; a fillet arc or a chamfer line just above the second
  object, with the properties the two share (the current ones
  otherwise); an exploded object's parts take its place.

Tests: `command/modify/tests.rs` (each command, polylines with arcs and
widths among them).

## Texts, leaders and tables

Texts are laid out by `text` in the font metrics of their style (the
sheets' font until a style names another; shape fonts through the
source mitcad#4903 sets) and drawn by `render/annotation.rs` as runs:
a single-line text by its alignment, a multiline text by its box,
wrapping, paragraphs and formatting codes, with underline, overline and
strike-through as lines. A leader draws its lines and arrowhead, a
multileader its leader lines, doglegs, arrowheads and text or block, a
table its block when the file brought one, else its cells by its table
style's cell styles (title, header, data). The DXF reader decodes
`LEADER`, `MULTILEADER` (its context data, leaders and lines),
`ACAD_TABLE` (rows, columns, cells), `MLEADERSTYLE` and `TABLESTYLE`
(`dxf/read/annotation.rs`), keeping what is not drawn (the annotative
scaling's groups of mitcad#4901 among them) with the entity as the file
has it. The commands Text, Multiline Text, Leader, Multileader, Table,
Text Style and Edit Text are in `command/draw_text.rs`, `annotate.rs` and
`text_tools.rs`. Picking takes a text's box in the sheets' font and the
upright look; a style's width factor and a shape font can make the drawn
text a little wider or narrower than that box.

## Hatches

A hatch's boundary around a picked point (`hatch::boundary::loops_at`)
looks only at the entities the space's index finds in a square around
the point, starting at a sixty-fourth of the space's size and growing
four times until the area found fits in it (or the square covers the
space). Their curves (an infinite line cut to a margin around the
square) are split where they cross (`mitcad-geom2d`'s intersections, a
sweep along x), the pieces joined at shared points and those hanging
loose dropped; walking each piece's sides gives the faces,
counter-clockwise ones bounded and clockwise ones the outsides of groups
of curves. The smallest bounded face holding the point is the outer loop;
the outsides of other groups inside it are the islands (normal: all;
outer: those not inside another; ignored: none). Selected objects
(`loops_of`) give the outsides of their groups, nested by depth.

A loop keeps its sources, and each source names the hatch among its
reactors (DXF's link both ways). After an edit, `hatch::follow` looks
only into the chunks whose tokens changed, takes the reactors of the
entities whose geometry changed or that went, and finds each such
hatch's loops again from their sources alone: the bounded face holding
the old loop's inside (preferring faces using every source) for a loop
around a point, the outside for an island or a selected loop. A source
gone, or no face found, ends the association; the loops stay.
`Document::set_drawing` runs it, so the hatch follows in the edit's own
undo step. The transforms (Move, Rotate, Scale, Mirror, Align, Stretch,
the hot grip's modes) know what they changed and run
`follow::follow_edited` on it themselves; a hatch an edit changed itself
(moved with its boundary, or already followed) is left as the edit made
it, so a hatch selected with its boundary is moved once.

The pattern library reads `hatch/patterns.pat`, our own metric
definitions in the `.pat` form (no other program's file); a pattern of
a drawing in another unit is scaled to it. The DXF reader keeps a
clockwise arc's angles as the arc's own (DXF writes them turned, 360°
less each); a writer turns them back. A spline edge's count of no fit
points (97, the group of the loop's own count of boundary objects too) is
read past wherever the edge stands in its loop (mitcad#6546).

Tests: `hatch/tests.rs` (pattern files and the library, a picked
point's islands, crossing curves, a search that grows, selected
objects, a hatch after a stretch, a moved island and an erase, the
Hatch and Gradient commands, the DXF reader and the 2D DXF corpus's
hatches, a gradient drawn, rings of reversed edges).

## Blocks

A block is defined once (`BlockDef` in the tables, with its own
`Store<Entity>`); a reference (`INSERT`) names it, so ten thousand
references keep one definition, and a change of the block shows in all
of them through the renderer and the snaps. `blocks.rs` defines, inserts,
explodes and edits blocks:

- `define_block` takes a space's entities by handle into a new block at
  a base point; the originals are converted into a reference, kept or
  deleted. A block cannot hold a reference of itself, directly or through
  another block (`holds`).
- `insert_block` places a reference with a scale, a rotation, columns
  and rows, and its attributes: each non-constant `ATTDEF` of the block
  becomes an `ATTRIB` placed by the reference, its value given or its
  default. `set_attributes` sets them again by tag.
- `explode` gives the block's entities placed by each reference (layer
  `0` and by-block properties become the reference's, values texts);
  curves under unequal scales are refused, as are more than
  `MAX_EXPLODED_COPIES` copies.
- `open_block_edit` copies a block's entities into its space where a
  reference shows them (or at their own place by name); `close_block_edit`
  maps them back by the inverse placement, saves or discards, and
  `block_changed` updates the references' extents and attributes in every
  space, innermost blocks first. The renderer hides the reference edited
  through and fades the rest of the space while `Tables::block_edit` is
  set; edited in a sheet's paper space, also what the sheet's model space
  viewports show (`render_view_holding`'s `sheet`, mitcad#6121).
  What a sheet draws itself of its paper space (its lines, arcs,
  circles and plain texts) fades by the same rule, `faded_on_screen`, to
  the same opacity, `faded_alpha` (mitcad#6137).
- The snaps reach into references (`snap_in`): the near rectangle is
  mapped into each copy's block coordinates, the block's chunks are
  queried, nested references followed to the renderer's depth; at most
  4096 copies of an array are looked at. What is not drawn offers no snap,
  in a block or outside one (`layers::shown_layer`, mitcad#6468); a
  viewport's frozen layers count too (`snap_in_viewport`).

Tests: `blocks/tests.rs` (ten thousand references and one definition, the
originals, attribute values, explode, mirrored arcs, nested blocks, a
block edited through a reference and saved, the renderer while editing,
snaps into references, the command line) and the model tests
`drafting_blocks_4747_tests.rs`.

**Blocks of another file** (mitcad#5810, `blocks/import.rs`): Insert takes
a block of a `.dxf`, `.dwg` or `.mitcad` file. `insertable` says which
blocks a person chooses from (named, neither anonymous nor an external
reference, nor one an external reference brought); `read_block_file`
reads a file's drawings (`SourceDrawing`: a DXF or DWG file's one
through `xref::read_drawing`, a design's each through the model's
`xref::DesignReader`, which `XrefFiles::designs` hands the command line,
as this crate reads no design file); `import_block` copies the block
with the blocks it holds and the entries they use through the clipboard
(a reference copied from a scratch space of the file's drawing, pasted
into one of the drawing's, both dropped), merged by name as XREF Bind's
Insert mode merges, and gives the scale from the file's unit to the
space's. A block whose name the drawing has is the drawing's own
(`Imported::kept`, the note `KEPT`); one holding an external reference is
refused in words. The command line's `InsertCommand` takes a file at
Block name (where it is given files), asks Drawing of the design when
more than one of a design's drawings has blocks, then Block name in the
file, and copies the block when the reference is placed, in the same
step. Tests: `blocks/import/tests.rs` and the model tests
`drafting_blocks_5810_tests.rs`.

## Measure, inquiry and the clipboard

The command line's Distance, Measure, Area and List
(`command/inquiry_cmds.rs`) report through `Command::report`, which the
`CommandLine` hands on in its `Response` (`report`); they change
nothing. Every value is shown with the drawing's `DrawingUnits`; an area
in feet and inches as square inches and square feet.

CopyClip and CopyBase (`command/clip_cmds.rs`) end with a `Clip`
(`Command::copied`), which the `CommandLine` keeps as its clipboard and
hands on in its `Response` (`clipboard`); PasteClip is given it when it
starts (`Command::given_clipboard`) and pastes with `clipboard::paste`.
The clipboard is the command line's, one per design; `set_clipboard`
gives it a clip from elsewhere. A clip carries its `source`: a sketch's
curves come as `ClipSource::Sketch` (mitcad#4754, "Sketch interop"
below) and paste as a drawing's do.

Tests: `inquiry/tests.rs` (distances in each format, angles, radii,
areas of corners, circles, ellipses, polylines with arcs and hatches
with holes, List), `clipboard/tests.rs` (within a drawing, to another
with nested blocks, hatch boundaries and line types, the target's
entries kept, units scaled, a dimension's anonymous block, regions whose body was not
read left out, the JSON), `command/inquiry_cmds/tests.rs`,
`command/clip_cmds/tests.rs`.

## Sketch interop

`src/sketch_interop.rs` (mitcad#4754) carries geometry between a sketch
and a drawing through the clipboard's `Clip`, with no format of its own.

- **Sketch to drawing:** `sketch_clip` makes a clip of a sketch's curves
  and points (`SketchPiece`, on `mitcad-geom2d`'s `Curve2`) in
  millimeters (`mm_per_unit` 1, `ClipSource::Sketch`): a line a `LINE`, a
  circle a `CIRCLE`, an arc an `ARC`, an ellipse or elliptical arc an
  `ELLIPSE` (its major axis the longer, `ellipse_axes`), a NURBS a
  `SPLINE` with its weights (`kind_of_curve`); construction pieces on the
  layer `construction`, the rest on `0`, the layers the sketch's DXF
  export uses. `clipboard::paste` then scales it into the drawing's unit.
- **Drawing to sketch:** `clip_drawing` turns a clip into a `mitcad-dxf`
  `Drawing` in millimeters for the sketch's own DXF import
  (`mitcad_model::sketch::dxf::insert_drawing`), which stays the one DXF
  reader for sketches: each entity's outline (`Outline::Curves`) as lines,
  arcs, circles, ellipses and splines, points as points, texts and
  multiline texts as text (their codes resolved), block references
  expanded with their placement (columns and rows, nested up to 16 deep).
  What a sketch has no place for (hatches, dimensions, leaders, images,
  lines without end) is counted in `left_out`.
- **Construction geometry there and back** (mitcad#5190): a construction
  piece and a center line (`SketchPiece::CenterLine`) carry MitCad's
  extended data `SKETCH_APP` (`MITCAD_SKETCH`, a 1000 group
  `construction` or `centerline`, `SketchRole`), which `clipboard::paste`
  keeps (other applications' data it leaves out) and the saved form and
  the DXF writer and reader keep. `clip_drawing` gives each drawing
  entity's role in `SketchDrawing::roles` (an unmarked block entity its
  reference's), and `mitcad_model::sketch::dxf::insert_drawing_as` makes
  them construction curves and points and center lines. The mark decides,
  never the layer's name: a drawing's own entities on a layer named
  `construction` stay profile geometry.

The model API's `drafting_from_sketch`, `drafting_to_sketch` and
`drafting_clip_outline` (`core/model-api/src/drafting_sketch.rs`) and the
sketch's `sketch_fragment` answer's `clip` use these.

Tests: `sketch_interop/tests.rs` (each curve kind into its entity, a
curve without size refused, the layers, a sketch clip pasted into an
inch drawing, an inch drawing's clip with a block reference into
millimeters, a sketch's curves through a drawing and back unchanged; the
marks through a paste, a copy and a DXF file, the layer `construction`
without a mark profile geometry, a block reference's mark given to its
block's unmarked entities).

## User coordinate systems

`src/ucs.rs` (mitcad#4902): a UCS ([`command::Ucs`]) is an origin and
its x axis's angle in a space's coordinates. Each place a command runs in
([`UcsPlace`]: the model space, a sheet's paper space, a model space
viewport) has its current one and up to ten before it for Previous
([`UcsState`] in `Header::ucs`, saved; the model space's is also
`$UCSORG`, `$UCSXDIR`, `$UCSYDIR` and `$UCSNAME`). The named ones are
DXF's `UCS` table ([`NamedUcs`] in `Tables::ucss`, read by the DXF reader;
one tilted out of the plane stays raw; `NamedUcs::dxf_groups` gives the
record back for the writer). `ucs_of_entity` gives the UCS an entity
gives, `nearest_entity` finds the entity a point picks through the
spatial index.

The commands `ucs` and `ucs_icon` (`src/command/ucs_cmd.rs`) set them;
[`command::Context::viewport`] says which viewport a command runs
through. The caller gives the command line the place's current UCS
before each input (`CommandLine::set_ucs`), so that typed coordinates are
read in it and `*` gives the world's.

Tests: `ucs/tests.rs` (each option of `ucs`, typed input in the UCS and
the world's, ortho in a turned UCS, a viewport's and a paper space's own
UCS, the header variables and the `UCS` table read and written, the saved
form, the icon's setting).

## Shape fonts

`shx` (mitcad#4903) reads compiled shape fonts and shape sources from the
format's published facts alone: the header line naming the kind, the
little-endian layouts of the three kinds of compiled file, the source's
`*number,bytes,name` lines, and the shape description language's vectors
(a length and one of 16 directions) and special codes 0 to 14 (pen up
and down, scale, the position stack, subshapes, moves, octant,
fractional and bulge arcs, vertical-only commands). No other program's
reader was used. A damaged file is refused in words, or read as far as
it holds (a big font's entry outside the file is left out).

- **Texts:** `outline_text` draws a line of text with a style's font and
  big font at a height (the font's `above` units), width factor,
  obliquing angle, backward or upside down: its strokes in the text's
  frame, its width as the fonts measure it, its bounds and the characters
  neither font has (counted, advanced by half the height). Asian
  characters are found in the big font by the drawing's code page
  (`BigEncoding`, through `encoding_rs`); a text font's bytes are the
  Windows Latin code page's, the degree, plus-minus and diameter signs at
  127, 128 and 129 where the font has nothing else there.
- **Fonts:** `FontLibrary` finds a font in the folders the application
  gives it (`.shx`, else a `.shp` compiled), any case, and keeps what it
  read. A missing font is substituted by the user's font map, then the
  established alternatives of its family (`TEXT_ALTERNATIVES`, big fonts
  of one code page, `BIG_GROUPS`), then, for a text font, `simplex.shx`
  when it is there, else **MitCad Lines**; a big font or shape file with
  no stand-in is missing. Each `Resolution` says how it was found, for
  the one report of substitutions (`drafting_fonts`).
- **MitCad Lines:** MitCad's own single-stroke Unicode font, MIT like the
  rest: printable ASCII, the degree, plus-minus, micro, multiplication,
  diameter and empty set signs and the accented letters `ÄÅÉÖÜäåéöü`
  (made of their base letters as subshapes), on a grid 12 units above and
  4 below. Written by `tools/drafting-fonts/make-lines-shp.py` into
  `fonts/mitcad-lines.shp` and compiled when first used; no vendor font
  is shipped.

Tests: `shx/tests.rs` (each kind compiled, written as a compiled file by
the tests' own writer and read back the same; texts measured with each
kind; every pen code; obliquing, backward, upside down, fitted and
placed texts; damaged files and sources refused; the library's steps
with fonts in a temporary folder; MitCad Lines' characters and widths).

## Dimensions

A dimension (mitcad#4745, `dimension`) keeps its DXF points (10, 11, 13
to 16, an arc length's 17), its style and its own variables (the `ACAD`
extended data's `DSTYLE` overrides, `dimension::style`). `DimVars` are
its style's variables with the overrides over them; `dimension::value`
measures a dimension from its points and writes its value by them
(decimals, zeros, separator, DIMLFAC, DIMRND, DIMPOST, DIMLUNIT's
scientific, engineering, architectural and fractional lengths in the
drawing's unit, angles in degrees, degrees, minutes and seconds,
gradians or radians, tolerances and limits).

A dimension read from a file keeps its `*D` block and is drawn by it.
One without a block (made by a command, or edited: a point moved, an
override set, followed) is drawn by `dimension::layout`: `DimInput` (its
shape in drawing units and its paper scale, `mm_per_unit / DIMSCALE`, or
the annotation factor for an annotative one, its arrows, text gap and
extension past the line (DIMASZ, DIMGAP, DIMEXE) and its oblique angle)
goes to the layout
installed with `layout::install`, which is the sheets' dimension drawing
(`mitcad-model-drawing`'s `annotate::drafting`), so that the drafting
and the sheets dimension by one standard; `Drawn` (lines, arcs, fills,
texts) is what the renderer tessellates and what a writer or Explode can
make entities of (`Drawn::entities`). Without a layout installed (this
crate's own tests) a dimension without a block is not drawn.

Associativity follows the hatches' (`dimension::follow`): a tied point's
`DimLink` names its entity and its place on it (an end, the middle, the
center, a vertex, the insertion point, an angle on a circle), the entity
names the dimension among its reactors, and after an edit the chunks
whose tokens changed are looked into for the dimensions to move. A
dimension moved with its entities is left as the edit made it; one moved
alone lets them go. A copy (Copy, paste, a block made of it) is tied to
the copies of its entities (`follow::relink`), else to nothing.

Tests: `dimension/tests.rs` (values, overrides, grips, following a move
and a stretch, Baseline and Continue), `command/dim_cmds_tests.rs`,
`dxf/dimension_tests.rs` (every kind read, the 2D DXF corpus's
dimensions).

A style's own variables are set by their DXF names
(`dimension::style_edit`, mitcad#5031; `dimension::style::VARIABLES`
lists the names): `set_variable` checks the value, writes it into the
style's field or, for those without one (DIMTOL, DIMTP, DIMTM, DIMLIM,
DIMTDEC, DIMTZIN, …), into its `extra` by DXF group, where the reader
puts a file's and the writer writes them from, and drops the `*D` block
of each of the style's dimensions without an override of the variable
(in the model space, the paper spaces and the named blocks), so that
they are drawn again; those without a block are drawn again anyway (the
renderer's tile key holds the style's fields). It is one walk over the
spaces per style edit, never per repaint. Dimension Style
(`command/dim_cmds.rs`) takes its option Variable, a variable's name and
then its value (a variable's name at its first prompt goes there too); `drafting_edit_dim_style` in `mitcad-model-api` sets
several at once. Tests: `dimension/style_edit_tests.rs` (dimensions
drawn again but one with an override, refusals, the tolerance and limit
texts, the style through DXF).

## The DXF writer

`dxf::write_bytes` writes a drawing as an ASCII DXF file
(`write.rs` and `write/`, mitcad#4748); `dxf::write_block` writes one
block as a drawing of its own. It writes what the reader reads, so that
a file read and written again has the same entities, tables and
objects: the header's variables with `$HANDSEED` past every handle,
the classes, every table (complex line types' shapes and texts, named
UCSs, `$PUCS*`), the blocks with their records, the model space, each
layout's paper space with its viewports and their UCS, and the objects.
Handles and other applications' data stay; the raw objects go back as
they were, a dictionary with the entries MitCad added or removed; what
DXF needs and a drawing made in MitCad lacks (`*ACTIVE`, the line
types `ByBlock`, `ByLayer` and `Continuous`, the layouts' blocks and
`LAYOUT` objects, the named dictionaries, `SCALE` objects) is made.
Annotative objects get the `AcadAnnotative` data and a context data
object per scale; one made in MitCad is written from its
representation (`annotation::at_representation`), its sizes at its own
scale (mitcad#5085). Text is UTF-8 from R2007 (`AC1021`) on, else
Windows-1252 with `\U+XXXX`. Dimensions plug in through
`dxf::dimension_groups` and `dstyle_xdata`; one without a block gets an
anonymous `*D` block of its drawn picture (`write/dimension_blocks.rs`,
by the installed layout), an annotative one a block per scale.

Paper spaces are kept in paper millimeters (`Drafting::papers`, by the
layout block's name); the reader scales a file's paper space by
`mm_per_unit`, the writer back. A plain viewport (seen from above, not
turned, not the layout's own) is a sheet's model space viewport:
`dxf::viewport_window` gives its window and scale, `viewport_ucs` its own
UCS, and `ViewportOut::of_window` writes it back. Its view center (DXF 12)
is measured from its view target (17): `viewport_middle` gives the model
space's point in its middle, and `show_middle` puts one there, the target
kept (mitcad#6841). One turned by quarter turns (DXF 51) is made a plain one
when the sheets are made (`dxf::untwisted`, mitcad#6837), the sheet's view
keeping its `Turn`, and `ViewportOut::turned` writes the turn again. One with
`round` (a detail of a model space view) is written after the others, as a
`VIEWPORT` of its own that a `CIRCLE` clips, never over one the paper space
has.

A layout's paper is its sheet's size both ways (mitcad#5032,
`read/layouts.rs`, `write/objects.rs`): `dxf::layout_paper` reads a
`LAYOUT`'s paper size (DXF 44, 45, millimeters; under 60 each way in a
layout plotted in inches, inches) turned by its rotation (73), else its
limits (10/20 to 11/21), into `LayoutRead::paper`; `layout_object` finds
a paper space's `LAYOUT`. `LayoutOut::paper` (`PaperOut`) gives a new
layout its paper, name, units and limits; on a file's layout it sets
only the paper size, name and limits, and None writes the layout as the
file had it. Which sheet size a paper is, and whether a sheet's size
was changed, is the model API's (`drafting_dxf.rs`). Tests:
`src/dxf/layout_paper_tests.rs`.

A paper space a `LAYOUT` names (through its block record) is a layout
also when nothing is drawn on it (mitcad#5084): the reader makes it an
empty store in `Drafting::papers` and lists it in `DxfRead::layouts`, so
that it becomes a sheet; an empty paper space block no `LAYOUT` names is
kept raw as before. Written back, a file's layout keeps its `LAYOUT`
object with its tab order (71), and a new layout gets a tab after the
highest of the file's layouts (`dxf::read::layout_tab`). Tests:
`src/dxf/empty_layout_tests.rs` (with the 2D DXF corpus: each file opens
with Layout1 and Layout2 and is written back with those two only).

Written with the drawing's sheets (`WriteOptions::complete`, which the
model API's `drafting_export_dxf` sets, mitcad#5105,
`write/gone_layouts.rs`), the layouts are the sheets' only: a layout of
the file that no sheet shows (a paper space block record a `LAYOUT`
names, or whose paper space the drawing has) is left out with its
`LAYOUT` object (so its `ACAD_LAYOUT` entry), block record, block and
what they own, down the tree as `write/orphans.rs` does; a paper space
no sheet shows is not written. When the file's `*Paper_Space` was such
a layout, the first sheet's layout takes the block name (its record and
`BLOCK` renamed, its entities in the ENTITIES section). The tab orders
are the sheets' places, 1, 2, …, written into a file's `LAYOUT` only
where its number changes (`write/objects.rs`, `set_layout_tab`); a new
layout's is its place. Tests: `src/dxf/sheet_layout_tests.rs` (deleted,
the first deleted, moved, a new sheet in its place; `AC1027` and
`AC1015`).

Tests: `src/dxf/write_tests.rs` (units and header kept, the fidelity
file written back, every further kind (the region MitCad cannot read left
out of R2013 and kept in R2010), leaders, multileaders, tables and their
styles, complex line types, UCSs, annotative scales, clockwise hatch
edges, layouts, write block, and the 2D DXF corpus of
`MITCAD_DXF2D_CORPUS`: each file read, written and read again with the
same entities per space and block), `src/dxf/viewports.rs`.

Objects whose owner is gone are not written (mitcad#5065,
`write/orphans.rs`): an erase takes nothing out of `Drafting::objects`
(an undo puts the snapshot back, and the objects with it), and the
writer, once per write and by handle lookups, leaves out an object
whose owner (its 330 outside the `{…}` groups, before its first
subclass marker) is no handle of `Drafting::handles`, with what it owns
down the tree (an erased entity's extension dictionary, its context
data manager, list and context data), and a context data object no
representation names that its owner's list does not list (an erased
copy's, `Drafting::copy_context_data`). What an entity of the drawing
names (its extension dictionary, its representations' context data) is
always written; a copy's objects whose original is gone go under the
copy's own list. Tests: `src/dxf/orphan_tests.rs`.

A kept object goes under its own type only with its type's subclass
groups (mitcad#5165, `write/kept_objects.rs`): a strict reader discards
a drawing with a `MATERIAL` or `VISUALSTYLE` that has none, as the
`.dwg` conversion keeps an object it does not decode (its head and its
stored bytes). An object of a kind whose subclass markers are known
(from real files' OBJECTS sections and the kinds the conversion
decodes) without them in their order, or of any other kind without a
subclass marker at all, is written as an `ACAD_PROXY_OBJECT`: its head
(reactors, extension dictionary, owner), `AcDbProxyObject` with its
class's number (DXF 91: the file's class, else a class of a known kind
written after the file's: materials, visual styles, cell style maps,
view styles and the dynamic blocks' evaluation graphs and their nodes,
mitcad#5205, else a fixed type's number) and no data,
then other applications' groups and its extended data. The drawing
keeps the object as it was. A placeholder has no subclass and stays as
it is. A block's draw order (`SORTENTSTABLE`, mitcad#6406) keeps each
entity's sort handle, a group 5 after its subclass marker, and is written
without the entities the file does not have (`W::draw_order`); the
drawing keeps their entries for an undone erase
(`src/dxf/draw_order_tests.rs`). Tests: `src/dxf/kept_object_tests.rs`
(every version, R2000 to
R2018, with `MITCAD_DXF_PROBE_DIR` under `5165/<version>/`, named in
`5165/manifest-<drawing>.tsv`).

The version written (mitcad#5131, `write/versions.rs`): a drawing is
written in its own `$ACADVER`, or in one chosen
(`WriteOptions::version`, a `DxfVersion` from R2000 to R2018;
`written_version`; `write_block_in` for a block). A version chosen
writes the drawing in that version's form (`in_version`, a copy of what
changes only): entities of kinds the version lacks left out in every
space and block (`ACAD_TABLE` and `ARC_DIMENSION` before R2004,
R2007's 3D and underlay kinds before R2007, `MESH`, `PDFUNDERLAY` and
`NURBSURFACE` before R2010, `GEOPOSITIONMARKER` before R2013), their
objects then left out as an erased entity's are; a `MULTILEADER` before
R2007 written as its older equivalent, leaders with its text or block
reference under new handles where it was in the draw order
(`write/mleader_older.rs`, mitcad#4877, counted as
`multileaders_as_leaders`); true
colors (entities, layers, a gradient's first color) as the nearest index
color (`nearest_index`) and gradient fills as solid fills before R2004;
transparency of entities and layers left out before R2010. `LeftOut`
counts each, and its `notes` say them in words. The header's variables,
the classes and the raw objects stay as the drawing has them (the
classes' instance counts and a dimension's `280` follow the version);
the drawing itself does not change. Tests: `src/dxf/version_tests.rs`.

The strict reader's probe set (mitcad#5193): with `MITCAD_DXF_PROBE_DIR`
set and `--ignored` given (the checks do not run it),
`core/model-tests/api/src/drafting_dxf_probe_5193_tests.rs` opens
every drawing of the 2D corpora (`MITCAD_DXF2D_CORPUS`,
`MITCAD_DWG2D_CORPUS`) and the five sample drawings of
`MITCAD_DWG_SAMPLES/a` (the three `*_example-imperial.dwg`, both
`blocks_and_tables_-_*.dwg`) as a drawing and exports it with
`drafting_export_dxf` in each version, under `5193/<version>/`; the
`kept_object` tests write theirs under `5165/` and the changed dynamic
block references of mitcad#5205 go under `5191/` (R2010 and R2018,
`drafting_dynamic_5191_tests.rs`). Each folder's `manifest*.tsv` names
its files (file, version and what it holds, tab separated, the file
relative to the manifest's folder); the probe opens the files the
manifests under the folder name, one result line each, and a file of an
earlier run that no manifest names is not probed. Batch L's exports
(mitcad#5312) go there too: the clips (`5215/`, the api test
`drafting_xref_edit_5215_tests.rs`), regions (`5218/`,
`src/region/tests.rs`; regions alone, for a picture, `6171/`,
`src/region/stored_6171_tests.rs`), images and a PDF underlay (`5219/`,
`drafting_images_5219_tests.rs`), rich multiline texts (`5222/`,
`src/dxf/mtext_tests.rs`, a manifest per file), Write Block's block,
objects and entire drawing (`5223/`, `src/dxf/wblock_tests.rs`, a
manifest per file), layer states (`5224/`, `src/layers/tests.rs`) and
plot styles (`5225/`, `drafting_plot_styles_5225_tests.rs`).

A multiline text's codes are kept as a file holds them, in DXF's caret
notation (`^I` a tab). The writer (`write.rs`, `caret_safe`, mitcad#5312)
writes a caret that starts no character of the notation (`@` to `_`,
`?`, a space), as a tolerance stack's divider in `\S+0.1^-0.1;`, as
`^ `, the notation's caret, so that a reader decoding the notation does
not take `^-` for a character of its own; the stack reads back the same
(its parts trimmed). A long text's pieces (groups 3) never end in a
caret.

The annotative decomposition's mark (mitcad#5154): the extended data of
the application `AcadAnnotativeDecomposition`, which the format's own
program gives the layers (`Dim @ 48`) and objects it makes when it saves
annotative objects in a format without them, is not written, on a
decoded record (`W::xdata`) or a raw one (`without_decomposition`), in
any version. MitCad keeps those layers and objects as the drawing's own;
a strict reader opening a file of R2000 to R2013 with such a layer
stopped at an errors prompt. Tests: `src/dxf/decomposition_tests.rs`.

## Plotting

A sheet is plotted through the renderer (`render.rs`, `render_plot`), so
that a plot shows what the drafting view shows: line types with their
scales (`$PSLTSCALE` in a viewport), line weights, points, hatches,
texts in their shape fonts and annotative objects at the viewport's
scale. Plotting changes three things: the pens come from `PlotPens` (a
group's color and line weight after the plot style table), layers that
do not plot are left out, and locked layers are not faded.

- **Plot style tables** (`plot/table.rs`): a `.ctb` or `.stb` file is a
  header line, `pmzlibcodec`, three 32-bit lengths and a zlib stream of
  the table's text (`key=value` lines and `name{ … }` blocks); plain
  text is read too. A color-dependent table has 255 styles, one per color
  index (an object of a true color takes its nearest index); a named one
  styles by name, `Normal` first. A style's color is the object's (-1,
  or 0xC3FFFFFF: the indexed mode's marker with white's bytes) or the red,
  green and blue of its low three bytes whatever its top byte (0xFF or
  0xC2 a true color, 0xC3 one chosen by index: black is 0xC3000000), with
  gray (`color_policy` bit 2) and screening (0 to 100); its line weight
  an index into the table's `custom_lineweight_table` (millimeters, also
  when `custom_lineweight_display_units` shows inches), 0 the object's.
  The text is in the Windows Latin code page. MitCad's own tables are
  written in code (`PlotStyleTable::monochrome`, `grayscale`); no other
  maker's table is shipped. The reader was checked against the tables
  another program installs (mitcad#5035; never committed):
  `plot/table_tests.rs` writes tables of the same shape, and its corpus
  test reads every `.ctb` and `.stb` under `MITCAD_PLOT_STYLES` (skipped
  without it), each style compared with what the table's text says.
- A style's own line type (`linetype` 0 to 30, `plot::table::fixed_linetype`)
  dashes its objects in multiples of the pen's width on paper (ISO
  128's types 02 to 15 as 17 to 30); 31 and above plot the object's own.
- **Page setups** (`plot/setup.rs`): a DXF or `.dwg` file's `PLOTSETTINGS` objects
  (named page setups) and its layouts' plot settings stay raw objects;
  `page_setups` reads them: device (2), paper name (4) and size (44,
  45), margins (40 to 43), flags (70: 16 a standard scale, 32 plot
  styles, 64 scaled line weights, 128 line weights), rotation (73), the
  standard scale type (75, 0 fit) and the table (7).
- A sheet's `PlotSettings` are kept in `Tables::plot_settings` by its
  paper space's key and saved with the tables. `mitcad-model-drawing`'s
  `plot.rs` plots a sheet with them (each viewport placed and clipped,
  the paper and its quarter turns) for the PDF and SVG writers.
- A gradient hatch's colors take the table's style as a solid fill's
  would (`PlotPens::color`, by the color's index or the hatch's plot
  style name) in `render.rs`' `gradient_fill`; the writers lay the
  gradient out as the drafting view paints it (`mitcad-model-drawing`'s
  `plot_gradient.rs`: a PDF mesh shading, an SVG gradient, a solid fill
  when its colors are one, mitcad#5034).

Tests: `plot/tests.rs` (tables read compressed and as text, damaged ones
refused in words, MitCad's tables, page setups from raw objects, the plot
style mode and names, pens through `plot_view` by color, by true color,
by name and by layer, line weights off, a missing table, layers not
plotted and locked, a style's own line type, a gradient's colors through
the monochrome and grayscale tables) and `plot/table_tests.rs` (tables
in the shape real ones have: colors chosen by index, a weight table
shown in inches, a value ending in a brace, the Windows Latin code page;
the corpus of `MITCAD_PLOT_STYLES`).

## Agents and mitcad-cli

Agents reach this crate only through the model API (mitcad#4751): MCP's
`model_command` with `drafting_command_line` (one input a call, the same
`CommandLine` the application's command line drives) and the entity
commands, and `model_query` with `drafting_query`, which reads a window
in draw order, narrowed by entity type and layer and in pages
(`offset`, `limit`, with the `total`; MCP asks 500 at a time). Their
guide is `core/mcp/guide/mitcad-modeling/references/drafting-2d.md`.
`mitcad-cli convert <file.dxf> <out.mitcad>` reads a DXF file with
`dxf::read_file` (through `drafting_import_dxf`) into a new design
(`tools/cli/drafting.cpp`); `mitcad-cli run --open` draws on it and
checks it. `mitcad-cli convert <file.mitcad> <out.dxf>` writes a drawing
with `drafting_export_dxf` (mitcad#4748); `mitcad-cli plot` and
`convert <file.dxf> <out.pdf>` plot through `export_drawing`
(mitcad#4749), a file drawn only in its model space shown on its sheet
(`drafting_import_dxf`'s `fit_model`).
A `mitcad-cli run` script's export writes each dimension's `*D` block as
`command` does: `run_script_steps` installs the dimension layout
(mitcad#5033), tested in a process of its own by
`cli.drafting_dimension_blocks` (mitcad#5086).

## Constraints

Optional constraints (mitcad#4753) live in `constraint.rs`: a
`Store<Constraint>` of their own in `Drafting::constraints`, each with
the parts it holds (`Ref`: an entity and `Part`), its space and, for a
dimensional one, `Dimensional` (name, expression, value, form). Each
entity lists the constraints on it (`Entity::constrained_by`), so a group
(the entities joined by constraints) is found from its entities without
walking the space. `constraint/build.rs` maps a group to a
`mitcad_solver::System` as `core/sketch/src/solve.rs` does (a polyline's
vertices and segments one by one, a bulged segment as an arc about its
own center) and reads the solved geometry back; `constraint/expression.rs`
works the dimensional constraints' expressions out with `mitcad-expr`
over the drawing's own names and the design's parameters (the command
line's `set_parameters`, the model's parameter table). Lookups in the
design's tables go through the same `Lookup`; `looks_up` and
`rename_table` serve the model's table delete and rename (mitcad#6720),
`uses_parameter` its parameter delete (mitcad#6738).
`constraint/copied.rs` serves a drawing copied with its component
(mitcad#6726): what the expressions read of the design, and the
expressions with the names this has in the copy.

`keep(before, after)` runs after each command step (`command/line.rs`)
and in `Document::set_drawing`: it looks only into the chunks the edit
changed (`ChunkToken`s), removes the constraints on removed entities or
lost parts, and solves again only the groups of changed entities, from
the geometry before the edit with the changed entities dragged to where
the edit put them. A group whose constraints hold already is left alone,
so keeping twice changes nothing. The commands are
`command/constraint_cmds.rs` (`GCON`, `DCON`, `DELCON`). Saved form 4
adds a `constraints` chunk list to the manifest; form 3 still loads.
DXF and DWG: a `.dwg` drawing's constraint groups MitCad has a form for
are read as its constraints, the others kept raw and written back
unchanged until the drawing changes what they hold; MitCad's go in
records of its own (mitcad#5117, "The format's constraint objects" and
"MitCad's constraint records" below).

What a view draws of them is `constraint/marks.rs`: `marks(drafting,
space, window, pixel)` gives the geometric constraints' symbols (one per
object or point held, by the point held or the curve's middle), the
dynamic dimensional constraints' shapes and labels, the fully constrained
entities' outlines and the conflicting constraints, from the groups with
an object in the window only, each solved on its own copy; a group that
does not hold on its geometry as drawn is marked conflicting whole
(`keep_counted` counts the groups an edit could not follow, for the
command line's `unsolved_message`). The header's `constraint_display`
(Constraint Bar, Dynamic Constraint Display) hides them. `annotational`
makes each annotational dimensional constraint the dimension it is drawn
as, which `render/constraints.rs` draws into a tile of its own after the
chunks' tiles (token `constraints-<n>`): views draw it and plots plot it;
the rest is the view's own, never plotted.

How each group stands is kept between views (`constraint/standing.rs`,
mitcad#5132, in `Drafting`'s cache shared by its copies): a group is
solved the first time a view looks into it and again only when it, or an
entity it holds, changes, checked by the stores' content and chunk tokens
and then by the kept `Arc`s of the entities and constraints in the chunks
that changed; a window's groups come from a spatial index of the
constrained entities. The annotational constraints' dimensions are kept
with their groups, and their tile's number changes only when they change,
so a view holding the tile (`render_view_holding`'s `held`) is sent its
token alone. `standing::counts` counts the solves and the groups looked
into, for the tests (`constraint/standing_tests.rs`).

## The format's constraint objects

A drawing's constraints and parameters are objects of the associative
framework (mitcad#5117). What is known of them, from the three `.dwg`
samples `mitcad_testfiles/dwg/samples/a/*_example-imperial.dwg` (R2010,
the only files in the test data holding them):

- The drawing and each space with constraints have an
  `ACAD_ASSOCNETWORK` dictionary (the drawing's an entry of the named
  object dictionary, a space's an entry of its block record's extension
  dictionary) naming its `ACDBASSOCNETWORK`. The drawing's network names
  the spaces' networks; a space's network lists its constraint groups and
  variables.
- An `ACDBASSOC2DCONSTRAINTGROUP` owns its dependencies:
  `ACDBASSOCGEOMDEPENDENCY` on a line, circle or arc (a subentity named
  `AcDbAssocSingleEdgePersSubentId`), `ACDBASSOCVALUEDEPENDENCY` on a
  variable, and `ACDBASSOCDEPENDENCY` on a dimension or a block's
  constraint parameter, which owns an `ASSOCDIMDEPENDENCYBODY`
  (`ACDBASSOCDIMDEPENDENCYBODY` in later files) with its `name=expression`.
- An `ACDBASSOCVARIABLE` has its name, expression and evaluator
  (`AcDbCalc:1.0`), e.g. `BOLTHOLE` = `1`, `BHtopLeftHalf` = `BOLTHOLE/2`.
- The group's constraints are nodes inside its own data, by class:
  geometry (`AcConstrainedImplicitPoint`, `AcConstrainedBoundedLine`,
  `AcConstrainedArc`, `AcConstrainedCircle`, `AcConstrainedDatumLine`,
  `AcConstrainedRigidSet`) and constraints (`AcPointCoincidenceConstraint`,
  `AcPointCurveConstraint`, `AcHorizontalConstraint`,
  `AcVerticalConstraint`, `AcParallelConstraint`,
  `AcPerpendicularConstraint`, `AcColinearConstraint`,
  `AcTangentConstraint`, `AcConcentricConstraint`, `AcMidPointConstraint`,
  `AcCenterPointConstraint`, `AcEqualLengthConstraint`,
  `AcEqualRadiusConstraint`, `AcFixedConstraint`, `AcDistanceConstraint`,
  `AcRadiusDiameterConstraint`). The mechanical sample has one group
  (about 27 KB of data), 17 variables, 54 geometry and 30 value
  dependencies, 17 dimension dependencies.

The bit layout of an object of R2010 (each `.dwg` object keeps its
stored bytes in `mitcad-dwg`'s `{MITCAD_DWG` group: 70 its type, 90 its
handle stream's size in bits, 310 its bytes from its type on), read from
all eight groups of the three samples (every one reads to its end, every
node handle taken, the links symmetric):

- Every object: its type (OT), its handle, its extended data, BL its
  reactors' count, B no extension dictionary; its strings (TU) in the
  string stream before the handles; its handles: its owner, its
  reactors, its extension dictionary, then its own.
- A dependency's first handle of its own is what it depends on: an
  entity (geometry), a variable (value), a dimension or a block's
  constraint parameter (dimension). A variable's strings are its name,
  its expression, its evaluator and its description.
- A geometry dependency's data (all 114 of the samples): BS 1, BL 0,
  four B (all 1), BL -10000, B (1 only in the one depending on a block
  reference), BL a number not known, BL 0, then by its subentity's class
  (its one string): `AcDbAssocSingleEdgePersSubentId` (a line, arc or
  circle, 103 of them) the bits `10`; `AcDbAssocEdgePersSubentId` (a
  polyline's segment, 10 of them) B 1, BL 0, BL the id of the segment's
  start vertex, BL that of its end vertex, B 0. Those ids are the
  polyline's vertex ids (a `.dwg` polyline's, flag 1024; 201 to 205 in
  the two polylines, the closing segment 205 to 201): each of the ten
  names the segment whose ends its line node stores. The one depending
  on a block reference names a path (its handles: the reference, the
  polyline in its block, the reference) and has more data, not read.
- A constraint group's data: BS 1, eight BL (status, indexes, numbers),
  seven bits not known, BL a number above every node's id (one more than
  the highest in seven of the eight groups, 523 where the highest is 510:
  the next id to give, it seems; a BL of one byte in six groups, of four
  in two, which made the 17 or 41 bits that were read as one run
  before), BL its node count (one class name per node in its strings, in
  the nodes' order), then the nodes. Its handles: its network, two none,
  its dependencies (code 3), then each node's in the nodes' order.
- A node: BL its id, BL n and n BL the nodes it is linked with. A
  geometry node (`AcConstrained…`) then: BL the id of the rigid set
  holding it, 0 for none (the samples' one rigid set, node 768, holds
  exactly the three nodes with 768: a line of a block reference and its
  two implicit points), one handle (its geometry dependency, none for
  implicit points, datum lines and rigid sets), and
  - an implicit point: RC which (0 its curve's start, 1 its end, 2 a
    line's middle, 3 a curve's center; checked against the entities and
    the distances' values), BL -1, BL its curve's node;
  - a line: 3BD a point, 3BD its direction, B, 3BD its start, 3BD its
    end (its entity's ends, start first, in all 86 lines); a datum line:
    the point and the direction only;
  - a circle: 3BD its center, 3BD its normal, 3BD its reference axis,
    BD its radius, BD 0, BD 2π; an arc: the same, then 3BD its start and
    3BD its end (its entity's, in all nine arcs);
  - a rigid set: B, 16 BD its matrix, BL n and n BL its members. The
    samples' one is the block reference's: its matrix, row by row, a move
    to the reference's insertion point (scale 1, not turned), its members
    the line of the polyline in the reference's block, placed, and its
    two implicit points.
- A constraint node then: BL 0, B implied (the format's own: each
  point on its own curve, a line's middle, a curve's center, a
  polyline's shared vertex); a horizontal or vertical one BL its datum
  line's node; a distance or radius-diameter one two handles (its value
  dependency, its dimension dependency) and RC 1, a distance then 3BD
  its direction ((1,0,0) horizontal, (0,1,0) vertical in all 52).
- A dynamic constraint's dimension is on the layer
  `*LayerNameForDynamicConstraint` (all 44 in the spaces' groups).

Not known: the group's seven bits before its next id; the number in
each geometry dependency; a block reference's dependency beyond its
path; an annotational constraint's form (every dimension of the samples'
groups is dynamic); the layout of the kinds the samples lack (angle,
symmetric, smooth, …: no group of the three holds one); the objects of
other versions; and the objects' DXF groups. The test data has no other
file holding constraint objects: of its `.dwg` files of R2013 and R2018
(`dwg-2d/`, `dwg/eurotruss/`, `dwg/samples/g/`, the 30x80 profile of
`motedis/`) some list the classes, but none holds a constraint group,
dependency or variable object (at most a network and the subentity
manager), and none
of its DXF files holds an associative object (mitcad#5117, read-only
dumps of the files' objects; the GitHub reporters' files were not
looked at). Files of R2007 and before cannot hold them.

What MitCad does with them (`dxf/native_constraints.rs`,
`dxf/constraints.rs`):

- a DWG read (and a DXF read of an AC1024 drawing whose proxies keep
  their bytes) reads a group of a space as MitCad's constraints when its
  network holds only it and variables, its geometry is lines, arcs,
  circles and polylines' segments of that space, its kinds have a MitCad
  form and its dimensional constraints are dynamic: coincident (point coincidence,
  point on curve), collinear, concentric, equal (length, radius), fix,
  parallel, perpendicular, tangent, horizontal, vertical, horizontal and
  vertical distance, radius or diameter by its dimension's kind. The
  names and expressions are the variables' (an expression MitCad's
  expressions do not read, or that does not give what the geometry
  measures, becomes its value; both counted). The group's network with
  all it owns, its dictionary's entry, the reactors naming them and the
  dynamic dimensions leave the drawing (`NativeRead::notes`). A line or
  arc node on a polyline's segment holds that segment (`segment N`) and
  its implicit start and end points are the segment's vertices
  (`vertex N`; a clockwise arc segment's node starts at the segment's
  end). The dependency names the segment by its vertices' ids, which
  MitCad's polylines do not keep, so the segment is the one whose
  geometry is the node's (exactly one; a polyline with it twice keeps the
  group). The format's own coincidence of two segments' ends at the
  vertex they share is one vertex of MitCad's polyline and is not read;
- a group of a block, with a rigid set, with a node on a polyline
  segment's middle or an arc segment's center (no part of MitCad's
  polylines), with a kind or an annotational dimension MitCad has no form
  for, or of a layout not known, is kept as it is and counted in the import's notes; a DXF
  file's are kept as raw objects with their dictionaries
  (`FileConstraints::read_note`); a `.dwg` drawing's come as
  `ACAD_PROXY_OBJECT`s of their class (`mitcad-dwg`'s
  `to_dxf::objects::associative`): an object of a known class without
  its own groups makes a strict reader discard the file;
- the writer writes the kept ones back as they were read, except a
  group that no longer holds (`native_constraints::stale`, compared with
  the geometry its nodes store): an entity it depends on erased; a line,
  arc or circle moved or resized; a polyline without a segment that is
  the node's line or arc (any segment, a closed one's closing one too:
  MitCad's polylines keep no vertex ids, so the segment a dependency
  names is not known); a block reference whose block, placed by it (by any copy of an
  array), has no line, arc, circle or polyline that is the node's (a
  reference whose block holds references, or none of those, or an array
  of over 10 000 copies is not compared). Its network is left out with
  all it owns and the reactors naming them, and so are its dynamic
  constraints' dimensions (on `*LayerNameForDynamicConstraint`, with the
  objects they own: they showed the group, and written alone they would
  be plain dimensions the drawing never had; the drawing itself keeps
  them, so that an undo brings the group back whole); a dimension not on
  that layer (an annotational one's) stays. The export's notes count the
  groups and the dimensions. MitCad's own constraints are written
  in its records (below), not in the format's form, whose DXF groups are
  not known.
  Tests: `src/dxf/constraint_tests.rs`, `src/dxf/native_constraint_tests.rs`
  (the samples with `MITCAD_DWG_SAMPLES` set to
  `mitcad_testfiles/dwg/samples`), `src/dwg/tests.rs`
  (`a_constraint_group_is_kept_and_said`).

## MitCad's constraint records

MitCad's constraints go into a DXF file in a form of its own
(mitcad#5117, `dxf/constraints.rs`, `dxf/write/constraints.rs`): the
named object dictionary's entry `MITCAD_CONSTRAINTS` names a dictionary
with an `XRECORD` per constraint, under the constraint's own handle.
After `100 AcDbXrecord` and `280 1`:

| Groups | What |
|---|---|
| `1 MITCAD_CONSTRAINT`, `70 1` | the mark and the form's version |
| `2` | the kind's id (`perpendicular`, `horizontal_distance`) |
| `330`, `300`, `90`, `40`… | per part: the entity's handle, the part (`start`, `vertex 2`), how many numbers follow, the entity's geometry when written (`constraint::build::numbers`) |
| `301`, `302`, `140`, `71` | a dimensional one's name, expression, value (drawing unit, radians), form (0 dynamic, 1 annotational) |
| `10`, `20`, `30`; `340` | its label's place and its dimension style, when set |

Other programs keep the records or drop them; the format's own
constraints do not see them. The read (`restore`, at the end of the DXF
read, so the DWG read too) takes the dictionary, its records and the
entry out of the raw objects and makes the constraints, linked to their
entities; a record whose entity is gone, lacks the part or has other
geometry (beyond rounding), or whose name is taken, is left out and
counted in the warnings. The writer makes the records anew from the
constraints on each write, so a round trip has one copy. Only a
constraint holding an entity no longer in its space cannot be written
(`not_carried`). Tests: `src/dxf/constraint_tests.rs` (AC1015 and
AC1027).

## Dynamic blocks

Read (mitcad#4755, `src/dynamic.rs`), their parameters and actions
decoded and a reference's values set (mitcad#5191,
`src/dynamic/layout.rs`, `src/dynamic/values.rs`). Only what the R2010
samples in `mitcad_testfiles/dwg/samples` (`architectural_example-imperial`,
`civil_example-imperial`, `visualization_-_sun_and_sky_demo`,
`title_block-iso`, `-ansi`, `-arch`) show the layout of is decoded; the
rest stays as the file has it and is counted by class (`kept`).

- **A dynamic block:** its block record's extension dictionary has
  `ACAD_ENHANCEDBLOCK`, an `ACAD_EVALUATION_GRAPH`. The graph's nodes
  are the code-3 handles in its stored bytes; without
  stored bytes (a DXF file, which no sample has with dynamic blocks)
  the objects owned by the graph, by class only (`read` false). Its
  name is `AcDbDynamicBlockTrueName`'s, its GUID
  `AcDbDynamicBlockGUID`'s.
- **A node:** its class, a kind by the class's ending (`PARAMETER`,
  `ACTION`, `GRIP`), its strings from the string stream (the first is
  its name), and its handles split into the block's entities and the
  graph's other nodes.
- **The visibility parameter** (`BLOCKVISIBILITYPARAMETER`): strings
  name, label, description, then the states' names; the data ends with
  BL the entities governed, BL the states, and per state BL entities and
  BL nodes; the handles are the governed entities, then per state its
  entities and nodes. The data's start is not decoded: each start bit
  is tried and a parse is taken only when exactly one ends within 8 bits
  of the data's end and its counts add up to the handles.
- **Kinds no sample holds** stay as stored and are not decoded: the
  point, polar, rotation and array parameters and the rotate, polar
  stretch and array actions (mitcad#5230: still no file MitCad may use
  shows their layout; files with them are to be converted where a
  converter runs). The
  grips and the other constraint parameters are held but not decoded
  (nothing MitCad sets needs them).

### Parameter and action layouts (mitcad#5191)

Facts read from the samples' stored bytes (R2010: the strings, T, come
from the string stream in their order, apart from the data). Every node
of the samples' graphs below reads to its data's end in its layout;
`layout.rs` decodes a node only when it does, else the node stays as
stored.

- **Every node** starts with an evaluation expression: BL -1, BL, BL,
  BS -9999, BL its id in the graph (the number other nodes name it by);
  then its element: T its name, BL, BL, BL.
- **A parameter** then has B, B. A one-point parameter: 3BD its point,
  two property lists (each BL n, then n times BL node id and T the
  connection's name), BL its grip's id. A two-point parameter: 3BD base,
  3BD end, four property lists, four BL grip ids, BS where a change is
  taken from (0 the base: the end moves; 1 the middle: both move).
- **A value set:** BL flags (8: a list), BD minimum, BD maximum, BD
  increment, BL n, n BD the listed values.

| Parameter class | After the parameter's part |
|---|---|
| `BLOCKLINEARPARAMETER` | two-point; T label, T description, BD the label's offset, a value set |
| `BLOCKXYPARAMETER` | two-point; T vertical label, T horizontal label, T vertical description, T horizontal description, BD, BD, the horizontal and the vertical value sets |
| `BLOCKFLIPPARAMETER` | two-point (its line); T label, T description, T the unflipped state's name, T the flipped one's, 3BD the label's point, a connection (BL, T) |
| `BLOCKALIGNMENTPARAMETER` | two-point; B |
| `BLOCKBASEPOINTPARAMETER` | one-point; 3BD |
| `BLOCKLOOKUPPARAMETER` | one-point; T label, T description, BL its lookup action's id |
| `BLOCKVISIBILITYPARAMETER` | one-point; B, B, BL the entities governed, BL the states, per state BL entities and BL nodes; T label, T description, T each state's name. Handles: the governed entities, then per state its entities and nodes |
| `BLOCKHORIZONTALCONSTRAINTPARAMETER`, `BLOCKVERTICALCONSTRAINTPARAMETER` | two-point; BD offset, a value set. Their strings go on (connections and an expression), not decoded |

- **An action** after its element: 3BD where it is shown, BL n its
  selection (the first n handles: entities of the block and nodes), BL m
  and m BL the ids of the nodes it depends on (whose points it moves).

| Action class | Then |
|---|---|
| `BLOCKMOVEACTION` | connection x, connection y (a parameter's id and `EndXDelta`, `BaseYDelta`, …), BD multiplier, BD angle, RC which distances (0 both, 1 x only, 2 y only) |
| `BLOCKSTRETCHACTION` | connection x, connection y; BL n, n times 2RD the frame's corners; BL n entities stretched (their handles follow the selection's), each BL k and k BL point indexes; BL n nodes, each BL id, BL k and k BL point indexes; BD multiplier, BD angle, RC which distances |
| `BLOCKFLIPACTION` | four connections (`Flip`, `UpdatedFlip`, `UpdatedBase`, `UpdatedEnd`), the first naming its flip parameter |
| `BLOCKSCALEACTION` | 3BD its base, connection x, connection y, B whether its base is the parameter's base plus an offset, 3BD the offset, three connections (the first naming its parameter), RC the scale type (0 uniform) |
| `BLOCKLOOKUPACTION` | BL rows, BL columns, rows × columns T cells, row by row; per column BL its parameter's id, BL the value's type code (40, 1), BL its unit type, B whether it is a lookup property, B whether a row is chosen by it (reverse), T what it shows for no row, T its connection (`UpdatedDistance`, `lookupString`); then B |

- **A reference's values** (`ACAD_ENHANCEDBLOCKDATA`'s records, one per
  node, named by its id): a distance's record holds the parameter's
  points (10/20/30 groups) as the reference has them, an XY
  parameter's the same; a flip's record ends with a 70 group, 1 when
  flipped; the visibility record names the state in group 1. The
  architectural door's reference holds Door Size 30 by its record's
  points (0,0 to -30,0, after a flip), the wall 6, the hinge flipped and
  the state `Open 30°`; the civil sample's reference holds its two
  constraint parameters' distances (70 and 40).

- **A reference's state:** a reference of an anonymous `*U` block tagged
  with `AcDbBlockRepBTag` (1070 1, 1005 the dynamic block) is the
  dynamic block's; its extension dictionary's
  `AcDbBlockRepresentation` › `AppDataCache` › `ACAD_ENHANCEDBLOCKDATA`
  records hold the current state's name in group 1.

**A reference's values** (`src/dynamic/values.rs`,
`DynamicReference::values`): each parameter's from the reference's
record, else MitCad's extended data `MITCAD_DYNAMIC_VALUES` (per
parameter 1071 its id, then 1040 a distance, two 1040 an XY
parameter's, or 1000 a flip's state), else the block's own (its
points). A lookup parameter's value is the row whose cells the other
parameters' values match, else its text for no row. Alignment and base
point parameters have none.

**Setting a value or a state** (`set_dynamic_value`,
`set_visibility_state`): the reference then shows a new anonymous block
tagged `AcDbBlockRepBTag`, built from the dynamic block's entities that
the visibility state shows: for every parameter whose value is not the
block's own, in the graph's order, its actions are applied (a move or
stretch by the change of the parameter's points, connection by
connection, times the multiplier and turned by the angle; a stretch
moves what its frame holds of the entities it stretches and moves its
other selected entities whole; a flip mirrors about the parameter's
line as moved; a uniform scale by the ratio of the distances about the
parameter's base plus the offset), the nodes they depend on moving with
them; a base point parameter then takes the block back to its base. A
lookup row sets the parameters its columns name. The value goes into
the reference's record of the parameter when it has one, else into
MitCad's extended data; a state into the record that named the former
state, else `MITCAD_VISIBILITY_STATE` (no record of the file's layout is
made up). The other values are kept. A value outside its list (the
block's own is always taken), a constraint parameter whose block's
constraint group MitCad does not read or solve (below), and a parameter
with an action of a class not decoded are refused in words; such a
value held already gives way to the block's own when the reference is
built again (`reset`). The former anonymous block stays.

### Versions, polygons, scales, constraint values and grips (mitcad#5230)

- **Every version** (`src/dynamic/versions.rs`): the nodes' data is the
  same from R2004 on; the object's frame around it is read as
  `mitcad-dwg` reads every object, in the version of the drawing's
  `$ACADVER` (R2010 without one, a drawing made in MitCad):

  | Version | Frame |
  |---|---|
  | R2004 | type (BS), the data's size in bits (RL), handle, extended data, reactors, the flag of no extension dictionary; the texts (T) inline, 8-bit characters |
  | R2007 | as R2004, the texts in the string stream at the data's end (16-bit characters) |
  | R2010 | type (OT); the data's end from the handle stream's size, kept beside the bytes (`{MITCAD_DWG` 90) |
  | R2013, R2018 | as R2010, one more flag after the extension dictionary's |

  The handles (owner, reactors, the extension dictionary when there is
  one, then the node's own) follow the data in every version. Before
  R2004 nothing is read (`read` false). No sample of R2004, R2007, R2013
  or R2018 with dynamic blocks is in `mitcad_testfiles`: the frames are
  the reader's own, checked by the synthetic door kept in each version
  (`values_tests.rs`); a file of another version that shows a layout
  difference is to be recorded here.
- **A flip parameter's label point** is kept (`label_at`): its grip is
  there.
- **A stretch frame of any polygon**: more than two corners make a
  polygon; a point in it or on its edges (within 1e-9 of the frame's
  size) stretches (`EntityKind::stretch_where`).
- **Scale types** (`BLOCKSCALEACTION`'s last RC): 0 the ratio of the
  parameter's distance (an XY parameter's diagonal), 1 of an XY
  parameter's horizontal distance, 2 of its vertical one; the scale is
  the same in both directions.
- **Constraint values** (`src/dxf/native_constraints/block.rs`): a
  horizontal or vertical constraint parameter is set when a constraint
  group of the drawing (`ACDBASSOC2DCONSTRAINTGROUP`, read as "The
  format's constraint objects" says, mitcad#5117) has a distance whose
  dimension dependency names the parameter's node, and its geometry
  nodes' entities are the block's, where the group has them. The group's
  constraints are made MitCad's on the block's entities as built (the
  distance at the value, every other dimensional constraint at what the
  entities measure, a radius or diameter by its dimension entity), and
  the drafting solver moves the entities; the parameter's end goes to
  the value along its axis. A rigid set, an implied constraint without
  a MitCad form, a kind with none, or an entity off the group's place
  leaves the parameter refused as before; a system that does not
  converge, or one that collapses a line or circle, refuses the value.
- **Grips** (`src/dynamic/grips.rs`, `dynamic_grips`): each parameter
  the reference can set, of the visibility state shown, at its points as
  the reference's values build them, placed by the reference: an arrow
  pair at a distance's end (at its base too when a change is taken from
  its middle) pointing along it, an arrow at a flip's label point across
  its line (the other way when flipped), a triangle at a lookup's or
  visibility's point, a square at a base point away from the insertion
  point. `grip_value` gives the value a distance's grip dragged to a
  point sets (the distance along the parameter from its base, from its
  middle doubled; snapped to the nearest listed value, else to the
  increment from the minimum and within the range), `flipped_value` a
  flip's other state, `grip_choices` a lookup's rows or the states. Grip
  Edit (`src/command/grip.rs`) sets them with `set_dynamic_value`, one
  undo step each.

Tests: `src/dynamic/values_tests.rs` (`the_nodes_read_in_every_version_as_in_r2010`),
`src/dynamic/grips_tests.rs` (the door's grips, their values snapped,
Grip Edit dragging, choosing and flipping), `src/dynamic/constraint_tests.rs`
(a constraint value solved; a group with a rigid set refused),
`src/dynamic/frame_scale_tests.rs` (mitcad#5326: a stretch frame of six
corners in an L, lines inside, crossing and outside it and one from its
notch, which stays where a bounding rectangle would move it; an XY
parameter's scales by its diagonal, horizontal and vertical distance;
each set as a value and built from a reference's record as its stored
block shows it).

### The other constraint parameters (mitcad#5327)

The aligned, linear, angular, radial and diametric constraint parameters
(`BLOCKALIGNEDCONSTRAINTPARAMETER`, `BLOCKLINEARCONSTRAINTPARAMETER`,
`BLOCKANGULARCONSTRAINTPARAMETER`, `BLOCKRADIALCONSTRAINTPARAMETER`,
`BLOCKDIAMETRICCONSTRAINTPARAMETER`) and the block properties table
(`BLOCKPROPERTIESTABLE`) are still not decoded: no file MitCad may use
holds one. Checked on 16.12.2026 by the classes' object counts (the
classes section's count after the item class id) of the 36 DWG files
under `mitcad_testfiles/dwg` and `dwg-2d`, and the DXF files of
`dxf-2d`:

| Files | What they hold |
|---|---|
| `dwg/samples/a`: the architectural, civil and mechanical examples (R2010) | horizontal and vertical constraint parameters only (one each in the architectural and civil examples); a properties table class with no object; the mechanical example a constraint group, no dynamic block |
| `dwg-2d`: both files (R2018) | every dynamic block class listed, no object of any (their DXF twins in `dxf-2d` list 6 classes, no dynamic block) |
| the other R2004, R2010, R2013 and R2018 files | no constraint parameter class |
| the R2000 and R2007 files | none can: constraint parameters came with R2010 |

Checked again on 22.12.2026: no DWG or DXF file has been added to
`mitcad_testfiles` since. The public, MIT-licensed dynamic block samples
of the ACadSharp library (`samples/dynamic-blocks`, one DWG and one DXF
per kind: alignment, base point, flip, linear, lookup, point, polar,
rotation, visibility and XY parameters) hold none of these kinds either:
their DXF files have no constraint parameter and no constraint group,
and the lookup sample lists the properties table class with no object.
They do hold rotation, polar and point parameters and an array action
(mitcad#5241's kinds), so they are candidates for that ticket once stored
in `mitcad_testfiles` with their journal.

A file holding each kind (made by a program that authors dynamic blocks
and saved as DWG or DXF, or a public file whose licence allows keeping
it) is to be stored in `mitcad_testfiles` with its journal; its layout
is then recorded here and decoded in `layout.rs`, and the solving of
`dxf/native_constraints/block.rs` takes the group's distance, angle,
radius or diameter whose dimension names the node.

Until then a value named by such a node is refused in words naming it
(`set_dynamic_value`): a constraint parameter as driven by the block's
constraints in a form MitCad does not read, any other node MitCad does
not read (a rotation, point, polar or array parameter, a node whose data
did not read in its layout) as a parameter MitCad does not read. Test:
`src/dynamic/constraint_tests.rs`
(`a_parameter_held_but_not_read_is_refused_by_its_name`).

Tests: `src/dynamic/tests.rs` (a synthetic door block; with
`MITCAD_DWG_SAMPLES` the four samples' states; the state set through
the records, through MitCad's data and on the command line),
`src/dynamic/values_tests.rs` (a door whose graph holds every decoded
kind, also as `tools/ui-scripts/drafting-dynamic-door.dxf`; each kind
decoded; a distance, a flip, a lookup row and an XY value set; a
visibility state set on a stretched reference keeps the stretch; the
values in the records; refusals; written as DXF and read back; Dynamic
Value on the command line; with `MITCAD_DWG_SAMPLES` the samples'
parameters, actions and references' values).

## External references

`src/xref.rs` (mitcad#4755). An external reference is a block with a
path (DXF 70 bit 4, group 1; bit 8 an overlay). Its content is loaded
through the clipboard (`Clip`, `paste`) into a scratch paper space and
moved into the block, so the model space is never touched; the paste's
needs are named `<reference>|<entry>` first, except layer `0`,
`Defpoints`, `ByLayer`, `ByBlock` and `Continuous`. Reload and detach
take the content out with the entries it needed that no other entity
needs (a set difference of the clipboard's `Needs`), never the current
ones. Bind renames `<reference>|<entry>` to `<reference>$<n>$<entry>`,
or (Insert) loads again under the entries' own names. Paths are stored
relative to the design's folder with `/` and `..` when on its drive.
The DXF writer writes an external reference's block without entities,
and dependent layers, line types and blocks with flags 48.

Since mitcad#5192:

- **Opened files.** A file names a reference's block and its dependent
  entries without their entities; `load_opened` (`load_opened_files`
  with the file reader) loads each empty reference from its file, a
  relative path against the opened file's folder, and returns a
  `Loading` (`loaded`, `missing`, `loops`, `overlays`) whose `notes` say
  the references not found and those in a loop in words. The clipboard's
  `paste_with(fill)` lets the drawing's empty blocks of the clip's names
  (`Site|Door`) take the clip's entities instead of keeping their own.
- **Base point.** `base_point` reads `$INSBASE`; `load` scales it to
  the drawing's unit and makes it the block's base point, on attach,
  reload and an insert bind.
- **Nested references.** `read_reference` reads a drawing for an
  attachment and `nest`s it: its overlays detached, its attachments
  loaded from their files (against its folder) with theirs in turn. A
  file met again along the chain of files is a loop: refused in words
  for an attachment, counted for an opened file. In `load`, a nested
  reference's block keeps its name and its entries theirs
  (`name_entries` leaves a name with `|`), its path is `rebased` on the
  parent's stored path, and one whose name a block of the drawing that
  is no reference has is renamed ` (2)`, … with its entries
  (`place_nested`). `unload` takes the nested references only its
  content holds, with the entries named as theirs; bind leaves them
  references.
- **Further entries.** Multiline, multileader and table styles and image
  definitions are named, bound and taken out as layers are.

Since mitcad#5215:

- **Clipping** (`src/xref/clip.rs`). A block reference's `Common::xclip`
  (`XClip`: a rectangle's two corners or a polygon, in the block's
  coordinates; `inverted`, `on`, a file's front and back clip planes
  kept) moves with the reference as its block does. `Region` places it
  in the space (counter-clockwise, cut into convex pieces by ear
  clipping): the renderer cuts what a clipped reference's block drew
  (`cut_polyline`, `cut_rings`; a text gets the ring as a clip path the
  painters apply), the snaps keep the points it shows, and
  `Tables::insert_extent_clipped` makes the extent the spatial index
  keeps; nothing walks every entity. The clip frame is `$XCLIPFRAME`
  (`clip_frame`, `set_clip_frame`). DXF: `clip/dxf.rs` reads the
  reference's extension dictionary, `ACAD_FILTER` and the `SPATIAL`
  spatial filter (with `ACAD_INVERTEDCLIP_ROUNDTRIP` for inverted);
  `dxf/write/clips.rs` writes them; `mitcad-dwg` decodes and writes
  `SPATIAL_FILTER` and `$XCLIPFRAME`.
- **Open Reference and edit in place** (`src/xref/edit.rs`).
  `references_at` gives the chains of references under a point (the
  space's reference, then each nested one), `chain_placement` their
  map; `reference_file` is Open Reference's file. `open_edit` checks the
  file (found, writable, folder writable, not in `XrefFiles::unsaved`,
  a DWG version written, not changed since loaded: `BlockDef::xref_stamp`
  is the SHA-256 of the file a reference was loaded from) and pairs the
  file's model space handles with the block's entities (the file read
  again and copied as loading copies it), then opens the block as Edit
  Block does (`Drafting::open_edit_at`) with `BlockEdit::xref`.
  `BlockEdit::locks` is what `select::selectable` and `locked_changed`
  (the command line after each value, `Document::set_drawing` for every
  edit) keep from changing. `close_edit` maps the changed and new
  entities back to block coordinates, copies them from a scratch paper
  space through the clipboard, strips `<reference>|` from their entries,
  pastes them into the file's drawing read again at the inverse unit
  scale (a changed one under its file handle, `Store::replace`), takes
  the erased out, copies the file to `<name>.bak`, writes it with the
  DXF or DWG writer in its own version, and reloads every reference of
  it (`reload_file`). Edit Block (`open_block_edit`) refuses an
  external reference; `close_block_edit` refuses a reference edit.
  Since mitcad#5313 a `.dwg` reference is written as Save would write it
  when the edit opens (`check_dwg_whole`) and refused when
  `DwgWritten::left_out` is not empty (a region without a shape, a table
  in R2000: said in
  words by `left_out_in_words`); Save makes the `.dwg` bytes before the
  `.bak` and refuses, writing nothing, when the writer left anything out
  after all (`dwg_bytes_whole`). Since mitcad#6601 the file's 3D bodies go
  back into it as they were stored; when one cannot, `close_edit_or_ask`
  writes nothing and gives `NotSaved::AsksAboutBodies`, for the command
  line to ask and to save without it when told to (`leave_out_bodies`);
  `close_edit` refuses in the same words. A reference with a table does
  not open (`place_kind` refuses it: its drawn block is the file's).

Not modeled: an overlay of a nested drawing (taken out, as files have
none), unloading a reference without detaching it, a clip's front and
back planes applied (3D), and the handles of a reference's entities
kept when its file changed since it was loaded (Edit Reference then
asks for a reload).

The command line's Attach External Reference, External References and
Visibility State are `src/command/xref_cmds.rs`; they read files only
through the `XrefFiles` their caller gives (`CommandLine::set_files`,
`Command::given_files`).

Tests: `src/xref/tests.rs` (the command line too, on files in a
temporary folder; since mitcad#5192 an opened file's references, the
base point, nested references and overlays, a loop, the further
styles, `rebased`), `src/dwg/write_tests.rs` (the base point through
DWG). Since mitcad#5215: `src/xref/clip/tests.rs`,
`src/xref/edit/tests.rs` and `src/command/xref_edit_cmds_tests.rs`
(Clip External Reference, Clip Frame, Open Reference, Edit Reference
and Close Reference, in `src/command/xref_edit_cmds.rs`).

Since mitcad#5314, picks and selection of a clipped reference
(`src/xref/clip/area.rs`): a block reference is found by its block's
box, a clipped one by what its boundary shows of that box (within a
rectangle or a polygon, outside an inverted one). `ClipArea` is that
part in the reference's own coordinates (the block's less its base
point): the box, the boundary and the sides of what shows (the box's
where its inside shows, the boundary's where one side shows and the
other does not). `Drafting::place` (through `Tables::clip_area`) keeps
it as `Entity::clip_area`, beside the extent, which is the extent of
those sides placed (`Tables::insert_extent_clipped`), so a move, a turn
or a scale of the reference needs nothing worked out again. `Spatial`
for an entity asks it for a pick's distance (zero within what shows) and
a crossing's touch; a window takes the reference when the extent lies in
it. An array's copies are found by arithmetic in the reference's turned
frame (the nearest copy, then those whose box could be nearer), so a
pick tests a few copies and never the block's entities. A reference
whose clip shows nothing is found at its insertion point, as one of an
empty block. Tests: `src/xref/clip/area/tests.rs`.

## Images and PDF underlays

`src/underlay.rs` (mitcad#5219). An image file is an `ImageDef` of
`tables.image_defs` (its stored `path`, `pixels`, `pixel_size`,
`loaded`, and `found`, the absolute file where it was last found, for
the views), placed as `EntityKind::Image` (`at`, the pixel vectors `u`
and `v`, the `clip` in pixels, its flags, brightness, contrast, fade);
a PDF page is a `PdfDef` of `tables.pdf_defs` (`path`, `page`, and its
`content`, a `PdfPage` of paths, colors, widths and layers in
millimetres) placed as `EntityKind::PdfUnderlay` (`at`, `scale`,
`rotation`, `clip_polygon` in the page's millimetres, flags, contrast,
fade, `layers_off`). `attach_image` and `attach_pdf` share one
definition per file (`unique_name`: `site`, `site (2)`; a page
`plan - 2`); `clip` takes a `ClipEdit` (new boundary, on, off, delete,
invert), `adjust` an `Adjust`, `set_transparency`, `set_underlay_layer`;
`detach_image` and `detach_pdf` take a definition out with its entities.
`load_files` finds each file as `xref::find_file` finds a reference's
(relative to the drawing's folder, then by its name there), reads each
image's header and each page, and returns `Loaded` with the counts and
the `notes` in words. `attachments` lists them for the `drafting_images`
query. `snap_geometry` gives an underlay's segments near a point and
its circles' centers for `PDFOSNAP` (`snap/points.rs`, `underlay_near`).

- `underlay/image_file.rs` reads an image's size and resolution from
  its header (PNG `pHYs`, JPEG `JFIF`/`Exif`, BMP, TIFF, GIF) without
  decoding it; the pixels are the views' (`app/drawings/DraftImages.cpp`)
  and the plots' (`core/model-drawing/src/plot_image.rs`).
- `underlay/pdf_file.rs` and `pdf_page.rs`: MitCad's own PDF reader
  (cross reference tables and streams, object streams, `FlateDecode`
  through `miniz_oxide`, LZW and run-length), which reads a page's
  content stream with its forms into paths (lines, Béziers flattened,
  fills), colors, widths and optional content groups as layers.
  `samples.rs` writes the tests' PNG and PDF files (`pdf_page` any page,
  `square_font` a TrueType font of one glyph to embed).
- What else a page paints (mitcad#5319), from the format's
  specification:
  - Texts (`pdf_font.rs`): a font's codes (by its CMap's code ranges for
    a composite font), widths, characters (`/ToUnicode`, else the glyph
    names) and, where the file embeds the font's program, its glyphs'
    outlines, read by the `skrifa` and `read-fonts` crates (TrueType and
    OpenType, bare CFF also CID-keyed, Type 1) and made into areas of the
    non-zero rule; drawn among the paths as filled, stroked or clipping
    as the text's rendering mode says, Type 3 glyphs run as content. A
    text whose font is not embedded is kept as a `PdfText` (one shown
    string, cut at a `TJ` gap) and drawn as a text run in a font MitCad
    has, by its font's name, at its place, size, width and slant. Every
    text's insertion point is snapped to (`text_snaps`), a run's box for
    Nearest as well.
  - Images (`pdf_image.rs`): decoded once when the page is read (1 to
    16 bits, decode ranges, the color spaces of `pdf_color.rs`, soft
    masks, masks and color keys as alpha, stencil masks in the fill
    color) into a PNG file's bytes, a JPEG one kept as it is; kept in the
    page (`PdfImage`, base 64, each image's bytes once) and handed to the
    views and plots as an attached image's file, written once into
    `pdf-images` in MitCad's folder of the user's cache (`image_file`,
    `MITCAD_PDF_IMAGE_DIR`), so that the views' pyramid draws it at their
    resolution. JPEG 2000, JBIG2 and fax images, and a JPEG with a mask,
    are counted, not drawn.
  - Shadings (`pdf_shading.rs`, with the functions of `pdf_function.rs`):
    `sh` and shading patterns' fills, as areas of one color each: axial
    bands, radial bands (what each band's circles pass over, a later one
    over an earlier), function-based cells, triangle and patch meshes cut
    finer where their colors change; a tiling pattern is counted.
  - Clipping paths and a form's bounding box (`pdf_clip.rs`): applied to
    what is painted after them; a fill is cut by an exact boolean of
    areas (slabs between vertices and crossings, their trapezoids'
    outline linked into rings), a convex clip by Sutherland and
    Hodgman's, a stroke where it crosses; a text run and an image keep
    the clip's rings to be drawn within (`RunClip`, `ImagePaint`'s
    `page_clip`).
  - Dash patterns (`d`, `/D`): a stroke cut into its dashes, measured in
    the space the pattern is given in.
  What is still not drawn is counted with why (`left_out_note`).
- `render/underlay.rs` draws them: an image as an `ImagePaint` of its
  pen group (the corners, the file as found, the clip ring in the space,
  the adjustments) under its frame (`IMAGEFRAME`, `header.image_frame`),
  or the frame with its path in words when the file was not found; an
  underlay as its page's paths through its transform, clipped
  (`inside_ring`, inverted too), faded, with its contrast or in
  monochrome, its turned-off layers left out. The style key hashes the
  definitions, so the tiles change when a file is found or a page read.
- DXF: the reader reads `IMAGE`, `IMAGEDEF`, `PDFUNDERLAY` (340, 10,
  41/42, 50, 280–282, the 11 clip points), `PDFDEFINITION` (1, 2) and
  `RASTERVARIABLES` (70 into `image_frame`, the object kept raw); an
  underlay's `layers_off` are its `MITCAD` extended data (1000
  `ULAYERS`, then the names). The writer (`write/objects.rs`,
  `plan_images`) gives each image an `IMAGEDEF_REACTOR`, writes
  `ACAD_IMAGE_DICT`, `ACAD_IMAGE_VARS` with a `RASTERVARIABLES` when the
  file had none, in every version, and `ACAD_PDFDEFINITIONS` with the
  `PDFDEFINITION`s and the `PDFUNDERLAY`s in R2010 and later (an older
  version leaves the underlays out), with their classes.
- `audit.rs` erases an image or underlay whose definition is gone.

The command line's commands are `src/command/image_cmds.rs` (Attach
Image, Image Clip, Image Adjust, Image Frame, Transparency, Attach PDF,
PDF Clip, PDF Adjust, Underlay Layers, PDF Object Snap); they read files
only through the `XrefFiles` their caller gives, as the external
reference commands do, and `xref_cmds.rs`'s Detach takes a definition's
name (`detach_named`).

Tests: `src/underlay/tests.rs` (reading the samples, placing, sharing,
clipping and inverting, adjusting, the views' paint, a missing file,
the page's paths and layers, snaps, detach, DXF in every version and
back), `src/command/image_cmds_tests.rs` (the command line).

## Plot to a printer

`command/plot_cmd.rs` (mitcad#4756): **Plot** (`plot`, alias `print`)
asks `Sheets to plot [Current/All] <Current>` on a sheet's paper space,
only `All` on the model space (plotted through the sheets' viewports).
It changes nothing in the drawing; when it finishes, the command's
`plot` hook (`Command::plot`, a `PlotRequest` with its `PlotScope`) is
taken by the command line into `Response::plot`, as `view` and
`copied` are. The model API (`drafting_line.rs`, `plot_request`) adds
the sheets it names, and the application prints them through Qt
PrintSupport with their plot settings ("Plotting" above). Tests:
`command/plot_cmd_tests.rs`.

## Purge, audit and overkill

The command line's Purge (`PU`), Audit and Overkill
(`command/cleanup_cmds.rs`, mitcad#4757) report through
`Command::report` and say what they did through `Command::note` (the
`Response`'s `message`). Purge and Audit look at the whole drawing, every
space and block, as saving does; Overkill only at the entities selected,
through the space's spatial index.

What uses an entry (`purge.rs`, `Used`): the entities of every space and
block (through the clipboard's `Needs`, which a clip gathers the same
way), the entries that stay (a layer's line type, a style's text style
and arrow blocks), the current entries, hard pointers of the data kept
as the file has it (raw objects' and unknown entities' 330 to 349 and
390 groups, other applications' 1005 extended data), header and
dictionary variables naming it, and what the caller gives as used
outside the drafting data (`CommandLine::set_used_outside`: the layers
the sheets' model space views freeze, which `mitcad-model-api` passes).
Purged layers leave the isolation and layer history states too.

Audit's fixes (`audit.rs`) run in an order that leaves no new defect:
the handle seed first (so that what is made takes free handles), blocks
holding themselves, the fallbacks made (layer 0, the `Standard` text and
dimension styles), the entities, the entries, the current entries, the
constraints; then the blocks changed tell their references
(`Drafting::block_changed`). The check alone runs the same on a copy.

Overkill (`overkill.rs`) compares an entity's JSON with numbers within
the tolerance and the properties ignored left out; lines are grouped by
their carrier line and arcs by their circle (a union of overlapping
intervals), the longest of each group kept and made to reach over the
others.

Tests: `purge/tests.rs` (wildcards, nested blocks round after round,
names, current entries and uses outside kept, pointers and variables,
zero-length geometry and empty texts, groups), `audit/tests.rs` (a
sound drawing, every entity defect found and fixed, blocks holding
themselves, missing layer 0, current entries and the handle seed,
invalid geometry), `overkill/tests.rs` (duplicates, a bound entity,
overlapping and end-to-end lines, arcs closing a circle, a negative
tolerance), `command/cleanup_cmds/tests.rs`.

## Quick Select and Select Similar

`quick_select` (mitcad#5216) selects the entities of a space by their
type and properties: `quick_select` with a `Filter` (scope, type,
property, operator, value, how it is applied) and `similar::select_similar`
(the same type and alike in the properties `Compare` names; by default
the layer and the name). A condition is compiled once for the space (a
layer or line type condition as the set of entries whose names meet it,
a value read in the space's units and the drawing's formats; an own value
by `properties::own_values`, the Properties palette's rows). Each chunk
of the store is summarized once by its content token (`summary.rs`: the
bits of its entities' kinds, its layers); a chunk without the type,
without the layers asked for, or whose every layer is off, frozen or
locked is passed over unwalked. What cannot be clicked is never found
(`selectable_on`). The command line's `qselect` and `selectsimilar`
(`command/select_cmds.rs`) are transparent commands that run only with
no command running or at a selection prompt; what they find goes to
`Selection::found` (the selection and the previous selection).

Tests: `quick_select/tests.rs` (each operator and way of applying, the
types and the common properties, names, styles and texts, layers off,
frozen and locked, Select Similar by each property, a sheet, chunks
passed over against a walk), `command/select_cmds_tests.rs` (the steps,
noun-verb and verb-noun, Esc and Previous, Back, the settings).

## Regions

`src/region.rs` (mitcad#5218). A region is no longer kept only as its
file's body: its loops (`Region::loops`, edges end to end as a hatch's,
each loop with the area on its left) are read from the body and drawn,
picked and snapped to through its outline (its loops' curves), mapped by
the transforms (a mirror turns each loop round), exploded into its
curves, measured (`area`, `perimeter`, integrated along the curves) and
taken by Hatch as a boundary object. A region whose body does not read
keeps the old behaviour: no loops, no place, refused by the transforms,
left out of the clipboard; the reader lists it by its handle
(`DxfRead::unread_regions`, mitcad#5317) and the DXF and DWG imports
count such regions in words in their notes (`unread_regions_note`: *3
regions could not be read: they are kept as stored and not drawn*).

- **Boundary** takes Hatch's search around a point (`loops_at`, the
  outermost islands); a loop becomes a polyline (bulges; elliptical and
  spline pieces as arcs fitted through three points and halved until
  within 0.01 mm, `ARC_TOLERANCE_MM`, in the space's unit) or a region.
- **Region** takes each closed object's loop and chains open objects end
  to end (within a billionth of the space's size); the objects used are
  erased.
- **The booleans** run on the hatch boundary's graph
  (`hatch::boundary::Graph`, its pieces and `next` opened to the crate):
  every half piece is classified (the result on its left or not) by the
  regions' own edges' directions or by a point-in-region test of its
  middle; the half pieces with the result on their left only are walked
  around their faces' corners into loops, consecutive pieces of one
  curve joined again. The result replaces the first region kept.
- **The body** (`region/sat.rs`): read through `mitcad_asm` (the text
  form unmasked, `0x9F - c`, DXF's caret `^ ` undone; a newer file's
  `ACDSDATA` records by their entity's handle, 320, and bytes, 310) into
  its neutral B-rep, whose planar faces' loops are taken in the drawing's
  plane (a face reversed or a plane facing down turns its loops round; a
  body placement that is a similarity in the plane applied). Written
  from the loops in the text form of version 400, laid out as the bodies
  of R2000 drawings a strict writer saved (mitcad#5369): the header
  counts the records that follow (version 400 has no end marker, so a
  count of 0 gives a strict reader no record: "cannot restore"), the
  body carries an identity placement (`transform`), one lump, shell and
  double-sided face per outer loop with its holes, each edge with its
  own vertex and curve (`straight-curve`, `ellipse-curve`, an exact
  `intcurve-curve` ending, as a version-400 exact curve does, with its
  safe interval and three discontinuity counts after the parameter curves
  and then an empty interval, `F 1 F 0`; mitcad#6446),
  masked, a group 1 per line. A spline's record goes over many lines as a
  strict writer's do (mitcad#6387): five knots a line, a control point a
  line, a line per closing field, so no line passes 255 characters and
  none is cut into groups 3. Before mitcad#6387 a long spline was one line
  cut inside a number, and until mitcad#6446 every spline lacked its last
  interval: the strict viewer restored no body with a spline from the text
  form (R2000 to R2010), while the binary form, which had the interval,
  opened. A body MitCad wrote so is written anew by a
  save (`sat::faulty_by_mitcad`), another writer's is kept. The `.dwg` writer's region layout takes these lines as they are
  up to R2010, and the data section's body from R2013 on (mitcad#4877).
- **The body in R2013 and later** (mitcad#5251, mitcad#5369): these
  files keep bodies in their data storage section. The entity holds only
  `AcDbModelerGeometry`, 290 1 (it has a body there) and the body's
  identifier (2), made from its handle and its bytes
  (`sat::stored_groups`, mitcad#6288), and the writer collects each
  region's body by
  its handle as it writes the entity (`sat::written`, `W::asm_data`) for
  the `ACDSDATA` section after `OBJECTS` (`dxf/write/data_storage.rs`,
  written only when a region has a body there): its version and its
  writer's number (70 2, 71 8), the six schemas files of these versions carry
  (the bodies', the thumbnails' and four of single properties), and a
  record per region (`ACDSRECORD`: the bodies' schema, 90 0; the
  identifier naming the entity by its handle, 320; the data, 94 its size,
  310 its bytes in upper-case hexadecimal, 127 to a group). A region read
  from such a file keeps its bytes (`Region::stored`, hexadecimal text in
  the saved form) and its entity's groups and is written back with them;
  a move, scale or mirror clears them (`sat::written` picks the body per
  version: the file's form when it has the version's, else one from the
  loops, else none). No `3DSOLID` or `BODY` is
  kept (they are not read), so regions are the section's only bodies. A
  body made from the loops is in the binary form of version 21800,
  R2013's (`sat::sab_bytes`):
  the older magic (`OLDER_MAGIC` of `mitcad_asm`), the version, no record count, two entities saved
  (the header record and the body), the flags 12, the product, modeller
  version and date, units 1 and the tolerances; the header record with
  the release, then the records the text form numbers, each with its
  attribute, history and pattern fields: the body (no placement), lump,
  shell, a forward double-sided face (`out`), the plane, loops, coedges
  (forward, no parameter curve), edges with their parameters along their
  curves (a line from 0 to its length, an arc from 0 by its turn about
  the normal up or down, an elliptical arc's parameters, negated about
  the downward normal, a spline's knot domain) and the convexity
  `unknown`, the curves (straight, ellipse, `exact_int_cur`, the binary
  form's name for the text form's `exactcur`: its version 21500, its full
  form 0, the B-spline, fit tolerance 0, no surfaces or parameter curves,
  an unbounded safe interval, four counts of 0, an empty interval from 1
  to 0 and two values of 0), vertices (end 0) and points, and the end
  marker `End-of-ASM-data`.
- **Checked against strict writers' bodies** (mitcad#6171): the `.dwg`
  drawings of R2013 and R2018 in the test files hold bodies and the data
  storage section in binary form. From them: the older magic with version
  21800, no record count, two entities, the flags 12 (R2018's bodies: 22300
  and 4) and the marker `End-of-ASM-data`; bodies without a placement
  (written so by a strict writer too); the exact spline's layout above,
  the same with the versions 21500 and 22502; and the section's six
  schemas, its version 2 and the numbers 2 to 5 of the four single
  properties.
- **Checked against a strict writer's DXF files** (mitcad#6288): one
  drawing with three regions, one with a hole, saved in R2010, R2013 and
  R2018 (a public set under CC0; not in the repository). As MitCad wrote
  them already: every group code of the section, `HandleAttribute` 1
  (282), the region's entity without group 70, and bodies of version
  21800 with the flags 12, in the R2018 file too. Corrected from them: the
  entity's 290, which is 1 when the body is in the section (MitCad wrote
  0), its identifier, which each region has (MitCad wrote a null one),
  and the section's 71, which is 8 beside six schemas (so not their
  count). A region read with 290 0 gets its groups anew when it is saved
  (`says_stored`). Not in them: a spline, so its version 21500 inside a
  body of version 21800 rests on the `.dwg` drawings.
- **Regions left out** (mitcad#6171): a region with no body and no loops
  that make one (`LeftOut::regions`, *1 region without a shape left out*),
  and one whose body MitCad could not read in a version that keeps bodies
  in the other place (`LeftOut::unread_regions`, *1 region that could not
  be read left out: a DXF file of R2013 keeps a region's shape in another
  form*): an entity with the text in R2013 or later, or without any body
  before it, is none a strict reader takes. `sat::unwritten` says which;
  `in_version` counts them for a version chosen, `regions_left_out` for
  the drawing's own (`drafting_export_dxf` and Write Block without a
  version), the `.dwg` writer in its `left_out`. A `.dxf` reference that
  holds one is not edited in place (`xref/edit.rs`, `check_dxf_whole`).

Tests: `region/tests.rs` (Boundary as polylines and regions with an
island, a point outside refused, Region of each closed kind and a loop
of lines, the booleans overlapping, touching, disjoint and with a hole,
the command line's Boundary and Subtract, a region moved, scaled,
mirrored, exploded and measured, a file's region read from the text form
and from a data storage record and drawn, an unreadable body kept, a
made region written and read back in R2000, R2010 and R2018, the
written body's layout (a square's whole text, the header's
record count, the placement; mitcad#5369), an ellipse and a long spline
read back from it and from JSON, Hatch taking a region, regions whose
body is damaged counted by their handles and in the note and written
back as stored; the strict reader's probe drawing of mitcad#5312: regions
made by Boundary, Region and each boolean, a round and a square hole
among them, written in R2000, R2010, R2013 and R2018 and read back with
their loops and areas, kept with `MITCAD_DXF_PROBE_DIR` as
`5218/<version>/regions.dxf` named in `5218/manifest.tsv`; the binary
body of mitcad#5369: a square's header and records token by token, every
region made each way read back from its binary body with its pointers in
range, ellipses, a spline, a clockwise arc and clockwise round and
elliptical holes read back with their areas and the spline's record end,
a made region in the data storage section of R2013 and R2018 (the
entity's groups, the section after the objects with its schemas, the
record by the region's handle, the bytes in groups of 127, read back and
written again), and a region read from an R2000 file written in R2018's
data storage); `region/data_storage_tests.rs` (mitcad#5251: a made
region with a hole written as R2013 and R2018 with the section's data
record and read back with its loops, and as R2010 with its body in the
entity, a file's region
kept through a DXF save in its own version and R2013 and through the
saved form, written from its loops as R2010 and once moved);
`region/stored_6171_tests.rs` (mitcad#6171: an unread region of an older
file left out from R2013 on and one of a newer file before it, kept in
the other versions, one without a body left out of all, the counts and
words, the drawing's own version with a block, the `.dwg` writer's count;
the strict reader's drawings of regions alone, with a spline and a
rational spline, kept with `MITCAD_DXF_PROBE_DIR` as
`6171/<version>/curves.dxf`, and beside it a file for each of its five
bodies alone and one for a long spline (mitcad#6387), all named in
`6171/manifest.tsv`; a spline's record line by line, and a body MitCad
wrote without a spline's last interval, its line cut or not, written anew
while another writer's is kept; mitcad#6446);
`region/strict_layout_6288_tests.rs` (mitcad#6288: the entity's flag and
identifiers, the section's groups one by one up to its first record, a
file laid out as the strict writer's read and kept, a region written
with 290 0 repaired by a save).

## Edit Spline

`spline_edit.rs` (mitcad#5220) changes a `SPLINE`'s fit data and control
data, one `SplineEdit` at a time (`apply` for the spline alone,
`edit_spline` for Join and Convert to polyline, which change other
entities). The command line's Edit Spline (`command/spline_edit_cmd.rs`),
a fit point's grip (`grips.rs`) and `drafting_edit_spline` use it.

- **Fit data** (`fit`, `start_tangent`, `end_tangent`, `fit_tolerance`,
  `kinks`): after each change `refit` works the control points out again
  (`spline_edit/fit.rs`): the cubic B-spline through the fit points at
  chord-length parameters with end rows for a tangent (the derivative
  the spline's chord length long) or no bend, or, closed, the first and
  second derivatives equal at the seam; with a tolerance, the fewest
  control points (knots by averaging, The NURBS Book 9.69; their count
  searched by halves) whose least squares curve, bordered by the end
  points and end conditions as hard rows, passes every fit point within
  it; with kinks, pieces between them each free of bend, joined by knots
  of full multiplicity (a closed spline's piece across its first point
  fitted whole and cut there). DXF keeps no kinks: `kinks_of` finds them
  from such knots at fit points when a file is read.
- **Control data**: knot insertion and removal and pieces are
  `mitcad-geom2d`'s `Nurbs`; degree elevation, reversal, lines and arcs
  as splines, splines joined end to end (Join) and a periodic spline of
  control points (Close) are `spline_edit/nurbs.rs`. Elevation
  interpolates the curve at the higher degree's Greville abscissae in
  homogeneous coordinates with each knot once more per degree added,
  which gives the same curve exactly. A control point edit drops the
  fit data; a periodic spline is clamped first (still closed).
- **Grips**: a spline with fit points has their grips (`GripKind::Fit`),
  else its control points' (a periodic spline's wrapped ones once).

Tests: `spline_edit/tests.rs` (each edit, the shape within 0.000 001
where it is kept, grips, transforms, the DXF round trip of every edit in
every version), `command/spline_edit_cmd_tests.rs`.

## Edit Polyline

Edit Polyline (`pedit.rs`, mitcad#5221) holds the polyline edits the
command line's Edit Polyline (`command/pedit_cmd.rs`, `PE`), the
polyline grips' options (`command/grip.rs`) and the model's
`drafting_edit_polyline` (`edit_polylines`) share: close and open,
width, join with a fuzz distance (`join_paths`, `join_all`: the nearest
end each time, a gap closed by extending the end segments to where
their lines meet or by a segment), the vertex edits, fit, spline fit,
decurve, reverse, Ltype gen.

A fitted polyline keeps its frame and its vertices' tangents in
`Polyline::curve` (`PolylineCurve`): a curve fit puts two arcs on each
frame segment (a biarc, tangent where they meet and at the frame's
vertices: a tangent given, else the direction through the neighbours),
a spline fit the points of a quadratic or cubic B-spline of the frame
(`$SPLINETYPE`, `$SPLINESEGS` points to a frame segment; the command
line's Variable sets both, `variables.rs`, mitcad#5320, and DXF and
DWG write and read them with the header). The vertex
edits, the grips and Stretch of a fitted polyline edit its frame and
fit it again (`edit_frame`); Decurve gives the frame back. DXF writes
such a polyline as a 2D `POLYLINE` with its frame (curve-fit and
spline-fit flags, the fit's and the frame's vertices) and reads it back
so; Ltype gen is the 70 bit 128 of either form.

The command keeps the edits of its run as snapshots of the entities
they touched (Undo takes the last back); the whole run is one undo step.

Tests: `pedit/tests.rs` (fits written and read back and decurved, a
file's fitted polylines, Ltype gen, tangents reversed, a closed
polyline broken, the model's refusals), `command/pedit_cmd_tests.rs`
(every option through the command line, a line made a polyline,
Multiple with a fuzz distance, the grips' Add Vertex, Remove Vertex and
Convert).

## Recover

Recover (`recover.rs`, mitcad#5229) reads a damaged file as far as it
can be read, then runs Audit with its fixes; `Recovery` counts the
repairs by kind (`Repair`, each said in words with its count) and keeps
where each fault was in `details`, for the log and agents only.

A DXF file's groups are mended before the reader reads them
(`dxf/recover.rs`, `mend`): lines that are no group are skipped and
reading goes on at the next `0` line followed by a record's name (a
value line that reads as a code cannot start a record); the file's
structure is walked once, a section, table or block definition that
breaks off is closed where the next one starts or the file ends (the
last entry, which the end cut short, left out), groups outside any
section and ends with nothing to end are left out, and a missing
`HEADER`, `TABLES` or `EOF` is made. The groups then go through
`read_pairs` as a whole file's do. A DWG file is read by
`mitcad_dwg::recover` (core/dwg/README.md, "Recover") and converted as
`dwg::read` converts it.

The command line's Recover (`command/recover_cmd.rs`) asks for the file
and reads none: its `RecoverRequest` (the `Response`'s `recover`, as
Plot's `plot`) is the app's to open, so that the file is read where
files are read (`XrefFiles`, refused without them).

Tests: `dxf/recover_tests.rs` (a whole file, a file cut at a chosen
byte, a line's bytes changed, a section's, a table's and a block's end
removed, missing sections and end, groups outside sections, files beyond
recovery), `command/recover_cmd_tests.rs`, `core/dwg/src/recover_tests.rs`,
`core/model-tests/api/src/drafting_recover_5229_tests.rs`.

## A sheet's rectangles and text styles in its paper space

A drawing keeps what is drawn on a sheet itself (its lines, arcs, texts
and hatches, mitcad#729) as entities of the sheet's paper space
(mitcad#4734; `core/model/src/drawing/drafting_def.rs`). What such an
item has that a drafting entity has no field for travels as MitCad's
extended data `SHEET_ITEM_APP` (`MITCAD_SHEET_ITEM`, mitcad#5618): a
side of a rectangle drawn on the sheet (mitcad#5357) carries a 1000 group
`rectangle` and a 1071 group with the rectangle's id (its first side's),
so that the four sides stay one rectangle, selected and edited by its
corners; a text in a style (mitcad#5430) carries a 1000 group for each of
`bold`, `italic` and `underline` it has. An item edited is given its own
data again (a side made loose, a text set back to Normal, carry none);
other applications' extended data on the entity stays. The drawing's
saved form, its DXF and its DWG keep it as any application's, so a
design saved before the paper space (its sheet's own `sketch` list with
the rectangle's tie) opens with its rectangles whole. Sides given new
numbers when they are put in the paper space (a number taken) are tied to
their first side's new number.

Tests: `drafting_def.rs` (`sheet_items_round_trip_through_the_paper_space`,
`a_sheet_items_extended_data_follows_its_edits`),
`core/model-tests/drawing/src/sheet_paper_space_5618_tests.rs`,
`core/model-tests/drawing/src/drawn_rectangle_5357_tests.rs`.

## Drafting alone in a project's store (mitcad#5929)

A design whose drawings' chunk files are its only data in the project's
store reads them when it opens (`core/model/src/file/mod.rs`,
`needs_store`), as one with B-rep data does; a chunk file missing or
damaged leaves the drawing unread, its references kept, with a warning
that names the drawing and what to do, and the copies, Remove Project and
report packages take the chunk files along (`refers_to_store`,
`drafting_references`).

Tests: `core/model-tests/files-designs/src/drafting_only_store_reported_5929_tests.rs`,
`core/vcs/src/tests/drafting_4734.rs`.

## Sketch Mode's Dimension

The Model tab's Sketch Mode (mitcad#5926) runs the drafting commands with
the Design sketch's tools; its Dimension is the command
`sketch_dimension` (`command/sketch_dim_cmd.rs`): what is picked gives the
kind (a line its length, a circle its diameter, an arc its radius, a
second line clicked at the placement step the angle, *Points* a distance),
then the label's place, then the value or expression. It adds a
dimensional constraint through `constraint::add` as `DCON` does, but in
the annotational form (`Form::Annotational`, `text_at` the place clicked),
so that the renderer draws and plots it in every view of the model space.
The view's marks (`constraint::marks::marks`) give each annotational
constraint's label as a `LabelMark` (`labels`), where the app picks it and
edits its value; the renderer, not the marks, draws it.

Tests: `command/sketch_dim_cmd_tests.rs`,
`core/model-tests/api/src/drafting_sketch_mode_5926_tests.rs`.

## Quick Select's dialog choices and the dash before a command

The app's Quick Select dialog (mitcad#5453) offers what the command line's
Quick Select offers as options, step by step: `quick_select::types_present`,
`properties` and `operators` as before, and `quick_select::choices::values`,
the values a property can be chosen from (the drawing's layers, line types,
the standard line weights, the standard colors with the other colors the
entities looked at have, a block reference's blocks, a hatch's patterns, an
image's files, a type's styles; none where the value is typed), each written
as Quick Select reads it back. `Filter::append` adds what include or exclude
finds to the selection (the dialog's Append to current selection). The
command line's `Registry::find` passes a dash before a command's name over
(`-qselect`, as the established programs type a command's command line form;
an alias of its own with the dash comes first), so that the app can open a
dialog for the name typed alone and run the steps for the name with the dash.

Tests: `src/quick_select/choices_tests.rs`,
`core/model-tests/api/src/drafting_dialogs_5453_tests.rs`.

## Symbols

`symbols.rs` (mitcad#6225) holds a symbol of the Symbol Library: a block as
a `Clip` (its entities, the blocks it holds, layers, line types and styles)
with an id, a version, a name, a group, search words, a size and, when it
was made in a sketch, that sketch's own block (`SketchForm`, opaque JSON
here), so that it goes into another sketch with its constraints.

- `from_drafting` makes one of selected entities, `Drafting::place_symbol`
  places it as a block reference and marks its block with where it came from
  (`SymbolMark`: library, id, version). A block of the same mark is used
  again; a newer version comes beside it under a free name, so that nothing
  placed changes. `Drafting::update_symbol` puts the library's form into the
  marked block.
- A Paper Size symbol is an annotative block; a True Size one is drawn in
  the drawing's unit, and on a sheet at the scale of the view beside it
  (`SymbolPlaces`, given by the caller).
- `symbols/search.rs` ranks a search: every word found, the best match
  first, then the ones used last.
- `symbols/standard.rs` reads the MitCad set from `symbols/standard/*.txt`,
  15 kB of text with the connections of each symbol on a 2.5 mm grid; its
  header describes the format. A symbol is added as a few lines there, its
  name in `app/symbols/SymbolTexts.cpp`.
- `library_text` and `read_library` are the library file's form, also of a
  single symbol in My Library's folder.
- `command/symbol_cmd.rs` is the command line's `symbol` (`SY`).

Tests: `src/symbols/tests.rs` (the set read whole, on its grid and at its
size), `src/command/symbol_cmd_tests.rs`,
`core/model-tests/api/src/symbols_6225_tests.rs`, My Library's
`core/model-tests/api/tests/my_library`.
