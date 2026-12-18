# SPDX-License-Identifier: MIT
"""Maps the old reference's headings to topic files (mitcad#5291).

    python3 -I tools/reference-move/map.py [--ref REF] [--report] [--leftovers FILE]

Reads the old files (`core/model-api/src/commands.md`, `commands-3.md`,
`commands-2.md`, whole: from the working tree, or from git REF once they
are stubs) and `manifest.tsv`, and writes `manifest.tsv` with a row for
every heading. Rows already there keep their topic, whatever made it
(`by`: `script`, `sonnet`, `hand`); a new heading gets one from the rules
below (`script`) or `?` when they do not decide. A `##` section goes whole
to one topic: its subsections follow it. The subsections of the hubs
(`HUBS`) each get a topic of their own.

The rules: a section's names (its table rows, the names its heading
lists, its examples and the names its prose quotes, as
`core/mcp/src/reference.rs` finds them) vote by `NAME_RULES`, and its
heading by `TITLE_RULES` (the rule that matches earliest in the heading).
Where the two agree, or only the heading speaks, that is the topic; else
the row is `?`, for classifying by hand (`--leftovers FILE` writes those
rows with the script's guesses and each one's first lines). `--report`
prints each topic's size in tokens, a token taken as four bytes.

Then it writes `owners.tsv`: every name an external client may use
(command, query, feature type), the topic that owns it (the topic of its
main section: the first with its table rows or with a heading that lists
it, else its first example, else the first that names it) and every
section, in any topic, that names it (`how`: `row`, `heading`, `example`
or `prose`).
"""

import argparse
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import names as api_names  # noqa: E402
import reflib  # noqa: E402

# The `##` sections whose subsections go to topics of their own, and the
# topic of each one's own text (before its first subsection).
HUBS = {
    "Feature definitions": "core",
    "Commands": "core",
    "Queries": "core",
    "Sketch commands": "sketch-geometry",
}

# Name rules: the first whose pattern matches a name gives its topic.
NAME_RULES = [
    (r"^sketch3d\b|^curve_on_face$|^curve_through_points$|^composite_curve$|^helix_curve$|"
     r"^isoparametric_curve$|^intersection_curve$|^feature_curves$", "sketch-3d"),
    (r"^sketch\.(project|clean_up_projections|clean_up_stale_projections|convert_projected|"
     r"project_again|freeze_projection|set_projection_link|project_sketch_again)$|"
     r"^update_assembly_projections$|^assembly_projection_sources$|^profiles?$|"
     r"^autoselect_profiles$|^sketch_supports$|^set_projection_position$|^reference_edges$|"
     r"^reference_faces$", "sketch-projections"),
    (r"^sketch\.(add_constraint|add_dimension|set_dimension|set_driven|set_signed|set_diameter|"
     r"auto_constrain|set_dimension_text|add_equal_spacing|edit_equal_spacing|set_fixed|drag)$|"
     r"^constraint_row$|^set_sketch_dimensions_shown$", "sketch-constraints"),
    (r"^sketch|^paste_sketch$|^set_sketch|sketch_block|^equation_curve$|^blend_curve$|"
     r"^offset_curve$", "sketch-geometry"),
    (r"^(set_table|rename_table|rename_table_column|delete_table|import_table_csv|tables|table_csv|"
     r"table_csv_preview|set_annotation_text_height|annotation_text_height|add_annotation|"
     r"edit_annotation|delete_annotation|annotations|geometric_characteristics|next_datum_letter|"
     r"welds|propose_drawing_welds|add_drawing_annotation|edit_drawing_annotation|"
     r"delete_drawing_annotation|add_drawing_revision|edit_drawing_revision|"
     r"delete_drawing_revision|edit_drawing_title_block|edit_drawing_line|edit_drawing_hatch|"
     r"drawing_hatch|drawing_snap)$", "drawing-annotations"),
    (r"drawing|title_block|^add_shop_drawings$", "drawing-views"),
    (r"^sheet_|flat_pattern|^flat_point$|bend_table|^set_bend_order$|^bend_table$", "sheet-metal"),
    (r"^print_|^set_print|^support_regions$|^print_regions$|^split_for_bed$|plate|filament|"
     r"purge|^build_volume$|^place_frame$|^printable_|^printed_fit_parameters$", "printing"),
    (r"^cam_|^board|kerf|nest|cut_sheet|flat_pack|standard_box|glue_flap|^router_edge$",
     "manufacturing"),
    (r"^build_|casework|finger_joint|mortise_tenon|wood_joint|t_nut_slot|cell_grid|panelize|"
     r"^end_cap$|set_body_grain", "build"),
    (r"gear|belt|pulley|bearing|thread|^hole|shaft_spline|snap_fit|^lip$|^boss$|pocket_insert|"
     r"^rest$|^groove$|plastic_rule", "holes-machine-elements"),
    (r"librar|^insert_component$|purchased_item|save_component_as_design|^mount|"
     r"^derive$|derived_part|^convert_derived_part$|^set_hybrid_assembly$", "linked-designs"),
    (r"component|occurrence|joint|motion|study|contact|assembly|^ground_|rigid_group|"
     r"constraint_set|as_built|transfer_bodies|body_transfer|explode|^flex|^gravity|"
     r"^instances$|^interference$|move_to_component|move_history_into_component|"
     r"seat_frame|end_ports|capture_position|^link_gears$|parts_list|find_repeated_parts|"
     r"^pose_|^placement_features$", "assemblies"),
    (r"parameter|configur|property|properties|^formula_help$|^evaluate$|^set_units$|"
     r"^set_design_summary$|physical_decimals|length_display|thousands_separator", "parameters"),
    (r"^construction_|coordinate_system|datum|measure|analys|center_of_mass|check_geometry|"
     r"^section$|^section_plane$|curvature_comb|edge_continuity|minimum_distance|"
     r"symmetry_check|^faces$|^edges$|plane_geometry|tangent_chains|face_run|"
     r"construction_set|selection_set|surrounding_bodies|^terrain_volume$|^edge_frame$",
     "construction-measure"),
    (r"fillet|chamfer|^dogbone$", "dress-ups"),
    (r"shell|draft|offset_face|thicken|move_face|press_pull|replace_face|delete_face",
     "face-features"),
    (r"^form|sweep|loft|pipe|helix|coil|emboss|wrap|surface|^boundary|^patch$|ruled|knurl|"
     r"stitch|^blend|^rib$|^web$|midsurface|^fill_cavity$", "sweeps-surfaces"),
    (r"import|export|^dxf|step|^mesh|point_cloud|extract_contours", "import-export"),
    (r"appearance|material|render|texture|decal|named_view|_visible$|isolation|set_view_show|"
     r"transparent|color|display|comment|design_review|auto_fix|image_reference|^set_selectable$|"
     r"folder|acknowledge_warnings|^set_origin_visible$", "app-and-agents"),
    (r"^undo$|^redo$|merge_undo|changes_since_saved|^document$|project_policy|"
     r"unused_resources|^discard_history$", "documents"),
    (r"extrude|revolve|^box$|cylinder|cone|sphere|torus|combine|split|remove_body|mirror|"
     r"pattern|^move$|^align$|^scale$|bounding_solid|^base$|keep_pieces|envelope|placeholder|"
     r"clone_body|paste_bodies|copy_bodies|body|bodies|reorient_design|bound_length|"
     r"^intersection$|^trim$|^copy_|^paste_", "solid-features"),
    (r"feature|timeline|recompute|dependents|can_reorder|reattach|detach_reference|"
     r"link_reference|set_marker|group|^policy$|^policies$|^set_policy$|^cache$|^report$|"
     r"^freeze_datum$", "core"),
]

# Title rules: of the rules that match a heading (case-insensitive), the
# one that matches earliest in it gives its topic; on a tie, the first.
TITLE_RULES = [
    (r"\bdimensions? (in|on|of) (a |the )?drawing|hole callout|title block|revision table|"
     r"balloon|thread symbol|weld (bead|symbol)|\bleaders?\b|drawing annotation|"
     r"dimension spacing|extension line|decimal separator|\barrows?\b|line widths|"
     r"tables? on drawing|\bbom\b|bill of materials|re-attach|\bannotations?\b", "drawing-annotations"),
    (r"\bdrawings?\b|section views?|detail views?|auxiliary views?|shaded (drawing )?views?|"
     r"hidden (lines?|edges?|views?)|flat pattern views?|drawing view|local sections?|"
     r"\bbreaks?\b|snap to grid|cross-sections? beside|out-of-date views|shop drawings",
     "drawing-views"),
    (r"^build\b|\bbuild:|timber|casework|cabinet|\bwalls?\b|profile assembl|wood joints?|"
     r"panel joints?|members?\b|\bboxes\b|finger joint", "build"),
    (r"sheet metal|sheet-metal|\bflanges?\b|\bbends?\b|unfold|refold|flat pattern|relief|"
     r"sheet cut|\bhems?\b|\bsheet_|convert to sheet|\bpunch|\bseams?\b|\bsheet process|"
     r"\bfolded sheet", "sheet-metal"),
    (r"\bprint|slicer|filament|support regions|\bplates?\b|purge|\bnozzle", "printing"),
    (r"\bcam\b|cam:|toolpath|router|spindle|\bposts?\b|machin|\bboards?\b|kicad|copper|"
     r"simulat|\bnest|cut sheets?|flat pack|kerf|lathe|turning|adaptive clearing|milling|"
     r"g-code|plasma|silkscreen|solder", "manufacturing"),
    (r"\.f3d|\.ipt|\.iam|\.sld|\bimports?\b|\bexports?\b|\bstep\b|\biges\b|\bstl\b|3mf|\bdxf\b|"
     r"\bdwg\b|\bsvg\b|usdz|gltf|freecad|\bifc\b|\.rvt|\.3dm|\.serp|\.solidcraft|\.sc\b|"
     r"\bmesh|point clouds?|\burdf\b|\bobj\b|import reports?", "import-export"),
    (r"3d sketch|sketch3d|spatial_sketch|curve on face|curves on faces|projected curve|"
     r"convert to curve|3d equation curve|intersection curve|curve features?", "sketch-3d"),
    (r"\bproject(ion|ions|ed|ing)?\b|\bprofiles?\b|project again|profile selection|"
     r"autoselect", "sketch-projections"),
    (r"\b(constraint|constraints|dimension|dimensions|dof|degrees of freedom)\b|"
     r"auto constrain|conflicting", "sketch-constraints"),
    (r"sketch|spline|conic|equation curve|blend curve|\boffsets?\b|\btexts?\b", "sketch-geometry"),
    (r"librar|linked design|\blinks?\b|\blinked\b|replace component|mount component|"
     r"\bmounts?\b|purchased items?|skeleton|save as component|saving a component|"
     r"design presets?|options of inserted|inserted (as|components)", "linked-designs"),
    (r"\bjoints?\b|assembl|\bcomponents?\b|occurrence|motion|contact|explode|\bflex|"
     r"gravity|interference|rigid group|\bposes?\b|positions of|hanging cables|free move",
     "assemblies"),
    (r"\bholes?\b|thread|\bgears?\b|fastener|\bscrews?\b|bearing|pulley|\bbelts?\b|snap fit|"
     r"\bboss|\blips?\b|\bpins?\b|shaft spline", "holes-machine-elements"),
    (r"fillet|chamfer|rounding|setback", "dress-ups"),
    (r"\bshell\b|\bdraft\b|offset face|thicken|press pull|move face|replace face|delete face|"
     r"defeatur", "face-features"),
    (r"sweep|\bloft|\bpipe\b|helix|\bcoil|emboss|wrap|surface|network|knurl|\bpatch|form bod|"
     r"\bform\b|boundary fill|ruled|\bribs?\b|stitch|fill a loop", "sweeps-surfaces"),
    (r"parameter|configur|propert|\bforms?\b", "parameters"),
    (r"measur|analys|check geometry|construction (planes?|axis|axes|points?)|datum|"
     r"center of mass|curvature|continuity|minimum distance|selection sets?|construction sets?",
     "construction-measure"),
    (r"appearance|render|texture|camera|comment|tutorial|review|optimize design|feedback|decal|"
     r"named view|visib|image reference|trace image|material|colou?rs?|\beyes?\b|folders?|"
     r"display", "app-and-agents"),
    (r"\bfiles?\b|\bsav(e|ing)\b|version history|\bprojects?\b|repositor|edit lock|\bundo\b|"
     r"live update|cloud|\bopen(ed)?\b|revisions?\b", "documents"),
    (r"pattern|mirror|extrude|extrusion|revolve|boolean|\bsplit|combine|\bjoin|primitive|"
     r"\bmove\b|\bcopy\b|\bcopies\b|\bbod(y|ies)\b|envelope|reorient", "solid-features"),
    (r"\bvalues?\b|\bunits?\b|expression|identit|\bnames?\b|error|script|policy|cache|progress|"
     r"recompute|adding to the api|preview|references|timeline|\bqueries\b|\bcommands?\b",
     "core"),
]

WEIGHTS = {"row": 3, "heading": 3, "example": 2, "prose": 1}


def name_topic(name):
    for pattern, topic in NAME_RULES:
        if re.search(pattern, name):
            return topic
    return None


def title_topic(title):
    best = None
    for order, (pattern, topic) in enumerate(TITLE_RULES):
        match = re.search(pattern, title, re.IGNORECASE)
        if match and (best is None or (match.start(), order) < best[0]):
            best = ((match.start(), order), topic)
    return best[1] if best else None


def subtree_names(doc, heading):
    out = []
    for other in doc.headings[heading.index:]:
        if other.index != heading.index and other.level <= heading.level:
            break
        out.extend(api_names.own_names(doc, other))
    return out


def vote(found, known):
    """The topic most of a section's names have, and its weight."""
    weights = {}
    order = []
    for _, name, how in found:
        if name not in known:
            continue
        topic = name_topic(name)
        if not topic:
            continue
        if topic not in weights:
            order.append(topic)
        weights[topic] = weights.get(topic, 0) + WEIGHTS[how]
    if not weights:
        return None, 0
    best = max(weights.values())
    return next(topic for topic in order if weights[topic] == best), best


def classify(doc, heading, known, topics_of):
    """A new heading's topic, `by`, and the guesses (by title, by names)."""
    if heading.level == 1:
        return "core", "script", None, None
    parent = doc.headings[heading.parent] if heading.parent is not None else None
    if parent is not None and parent.level > 1:
        if not (parent.level == 2 and parent.title in HUBS):
            return topics_of[parent.index], "script", None, None
    elif heading.title in HUBS:
        return HUBS[heading.title], "script", None, None
    by_title = title_topic(heading.title)
    by_names, weight = vote(subtree_names(doc, heading), known)
    if weight < 2:
        by_names = None
    if by_title and (by_names is None or by_names == by_title):
        return by_title, "script", by_title, by_names
    return "?", "?", by_title, by_names


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--ref", help="read the old files from this git ref")
    parser.add_argument("--report", action="store_true")
    parser.add_argument("--leftovers")
    args = parser.parse_args()

    commands, queries, features = api_names.permitted()
    known = set(commands) | set(queries) | set(features)
    topics = [topic for topic, _, _ in reflib.read_topics()]
    rows = {row.key(): row for row in reflib.read_manifest()}
    out = []
    docs = {}
    sizes = {}
    guesses = {}
    for source in reflib.OLD_FILES:
        is_stub, text = reflib.split_stub(source, reflib.read_old(source, args.ref))
        if is_stub:
            reflib.fail(f"{source} is a stub: map.py reads the old files whole (pass --ref)")
        doc = reflib.Doc(text)
        docs[source] = doc
        topics_of = {}
        for heading in doc.headings:
            key = (source, heading.title, heading.occurrence)
            row = rows.get(key)
            if row is None:
                topic, by, by_title, by_names = classify(doc, heading, known, topics_of)
                row = reflib.Row(source, heading.occurrence, heading.level, topic, by, heading.title)
                guesses[key] = (by_title, by_names)
            elif row.topic != "?" and row.topic not in topics:
                reflib.fail(f"manifest.tsv: unknown topic {row.topic} for {heading.title}")
            row.level = heading.level
            topics_of[heading.index] = row.topic
            out.append(row)
            size = sum(len(line) + 1 for line in doc.lines[heading.line:doc.own_end(heading)])
            sizes[row.topic] = sizes.get(row.topic, 0) + size
    # The rows of sections written in the topic files keep their places.
    out.extend(row for row in rows.values() if row.source not in reflib.OLD_FILES)
    reflib.write_manifest(out)

    if args.report:
        for topic in topics + ["?"]:
            print(f"{topic:24s} {sizes.get(topic, 0) // 4:8d}")
        print("unclassified", sum(1 for row in out if row.topic == "?"))
    if args.leftovers:
        write_leftovers(args.leftovers, docs, out, guesses)
    write_owners(docs, out, commands, queries, features)


def write_leftovers(path, docs, rows, guesses):
    by_key = {row.key(): row for row in rows}
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("source\toccurrence\theading\tpath\tby_title\tby_names\tstart\n")
        for source in reflib.OLD_FILES:
            doc = docs[source]
            for heading in doc.headings:
                key = (source, heading.title, heading.occurrence)
                if by_key[key].topic != "?":
                    continue
                path_text = " > ".join(h.title for h in doc.ancestors(heading) if h.level > 1)
                body = " ".join(
                    line.strip()
                    for line in doc.lines[heading.line + 1:doc.own_end(heading)]
                    if line.strip()
                )[:400].replace("\t", " ")
                by_title, by_names = guesses.get(key, (None, None))
                handle.write(
                    f"{source}\t{heading.occurrence}\t{heading.title}\t{path_text}\t"
                    f"{by_title or '-'}\t{by_names or '-'}\t{body}\n"
                )


def write_owners(docs, rows, commands, queries, features):
    """owners.tsv: each permitted name's owning topic and its sections."""
    topic_of = {row.key(): row.topic for row in rows}
    kinds = {}
    for name in features:
        kinds.setdefault(name, []).append("feature")
    for name in queries:
        kinds.setdefault(name, []).append("query")
    for name in commands:
        kinds.setdefault(name, []).append("command")
    rank_of = {"row": 0, "heading": 0, "example": 1, "prose": 2}
    found = {}
    order = 0
    for source in reflib.OLD_FILES:
        doc = docs[source]
        for heading in doc.headings:
            topic = topic_of[(source, heading.title, heading.occurrence)]
            hows = {}
            for kind, name, how in api_names.own_names(doc, heading):
                if name not in kinds or (kind != "any" and kind not in kinds[name]):
                    continue
                if name not in hows or rank_of[how] < rank_of[hows[name]]:
                    hows[name] = how
            for name, how in hows.items():
                found.setdefault(name, []).append((rank_of[how], order, topic, how, heading.title))
            order += 1
    with open(reflib.OWNERS, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("name\tkind\towner\ttopic\thow\tsection\n")
        for name in sorted(kinds):
            places = found.get(name, [])
            owner = min(places)[2] if places else name_topic(name) or "?"
            kind = "/".join(kinds[name])
            if not places:
                handle.write(f"{name}\t{kind}\t{owner}\t-\t-\t-\n")
            for _, _, topic, how, title in places:
                handle.write(f"{name}\t{kind}\t{owner}\t{topic}\t{how}\t{title}\n")


if __name__ == "__main__":
    main()
