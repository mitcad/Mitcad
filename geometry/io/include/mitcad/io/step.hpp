// SPDX-License-Identifier: MIT
#pragma once

// STEP (ISO 10303-21) export and import of solids with names and colours.

#include <cstddef>
#include <optional>
#include <string>
#include <vector>

#include <Message_ProgressRange.hxx>

#include "mitcad/io/body.hpp"
#include "mitcad/io/step_annotation.hpp"

namespace mitcad::io {

enum class StepSchema {
  AP214, // AP214 IS (automotive design), the most widely read
  AP242, // AP242 DIS (managed model based 3D engineering)
};

struct StepWriteOptions {
  StepSchema schema = StepSchema::AP214;
  // Unit of the file; the bodies are in millimetres and are converted.
  LengthUnit unit = LengthUnit::Millimeter;
};

// Writes each body as a product (part) with its name and colour. When a
// body has placements that move it (or several), the parts go into one
// assembly named after the file, an instance of a part per placement
// (named after it), and bodies without placements once as they are.
void write_step(const std::string& path, const std::vector<Body>& bodies,
                const StepWriteOptions& options = {});

// Reads the parts of a STEP file, with assembly placements applied, as
// bodies in millimetres. A part made of several solids gives one body per
// solid; a part whose sheets (shells outside its solids, faces outside any
// shell) each carry a name of their own gives one body per sheet as well,
// beside its solids (mitcad#2897; otherwise a part of one solid or none
// is one body, and the sheets beside several solids are left out). Items
// that are the pieces of one body as write_step_tree names them
// (mitcad#2958: the sheets of one name, and the solids whose item and
// shell both carry that name) are one body; other solids are a body each.
// The bodies take names from the solids and sheets when the file names
// them (a lone solid also through its shell), otherwise from the part
// (with " (2)", " (3)", ... for the further items); a part whose items are
// all one body takes the part's name.
// Colours of instances, solids and parts are read in that priority; a body
// without one takes the colour most of its faces have.
// Names written as raw bytes that are not UTF-8 are decoded with one code
// page for the file (detail::recode_step_names: GBK, Shift-JIS, CP1252,
// CP1250, ISO-8859-2, CP1251, CP1253, CP1254 or CP1257, the user's
// language's first, set_step_name_language); names in UTF-8 and STEP's
// escapes are read as they are. The choice goes to stderr
// ("STEP names: GBK (12 of 40 names not ASCII)") when a name is not ASCII.
// The read parses the file, which nothing can stop (OCCT gives the parsing
// no progress range), then transfers it into shapes within `range`
// (mitcad#2032): a user break of the range before the transfer, during it
// or by its end throws Cancelled.
std::vector<Body> read_step(const std::string& path,
                            const Message_ProgressRange& range = Message_ProgressRange());

// The assembly structure of a STEP file (mitcad#1274): each distinct part
// and assembly of the file once, as a node, and the instances that place
// them. A part's node has its bodies in its own coordinates (split into
// solids and named as read_step names them, coloured by the part, its
// solids or else its first coloured instance), an assembly's node the
// instances of its components. The placements are rigid (rotation and
// translation, millimetres); the placement's name is the instance's name
// in the file (may be empty).
struct StepAssembly {
  struct Instance {
    std::size_t node = 0;
    Placement placement;
  };
  struct Node {
    std::string name;
    std::vector<Body> bodies;
    std::vector<Instance> instances;
    // The annotations on its bodies (mitcad#7236), when they were asked for.
    std::vector<StepAnnotation> annotations;
  };
  std::vector<Node> nodes;
  // The instances placed in the design: the components of the file's top
  // assembly when it has one alone, else each of the file's top shapes
  // once where it is.
  std::vector<Instance> roots;
};

// What read_step_structured read: the structure, or the bodies as
// read_step gives them (files without an assembly, or when it was not
// asked for).
struct StepRead {
  std::optional<StepAssembly> assembly;
  std::vector<Body> bodies;
  // The annotations on `bodies`, and what of the file's annotations was
  // not read (mitcad#7236), when they were asked for.
  std::vector<StepAnnotation> annotations;
  StepAnnotationReport annotation_report;
};

// Reads a STEP file once: with `keep_assembly` and a file whose top shapes
// include an assembly, its structure; otherwise the bodies of read_step.
// An instance whose location is not a rigid motion (a mirror or a scale)
// gets a node of its own holding the part's bodies moved there. Its
// transfer stops within `range` as read_step's does. With `annotations`
// the 3D annotations that are in the file as data come with the bodies
// they are on (mitcad#7236; AP242 files: others have none).
StepRead read_step_structured(const std::string& path, bool keep_assembly,
                              const Message_ProgressRange& range = Message_ProgressRange(),
                              bool annotations = false);

// A design's component tree to write (mitcad#1915): each component once,
// as a definition with its bodies and the instances of the definitions it
// places.
struct StepTree {
  struct Instance {
    std::size_t definition = 0;
    // The placement in the parent definition (rigid, millimetres); its
    // name is the instance's (an occurrence's, such as "Pin:2").
    Placement placement;
  };
  struct Definition {
    std::string name;
    // In the definition's coordinates, each at its placements in it (none:
    // once as it is).
    std::vector<Body> bodies;
    std::vector<Instance> instances;
    // Its one body, when it has a name, is a part of its own named after
    // the body, placed once in the definition's assembly, rather than the
    // definition's part taking the definition's name (a Reference Geometry
    // body alone in a component, mitcad#3441). Without it the structure
    // is as described below.
    bool body_product = false;
    // Its 3D annotations (mitcad#7236), about its bodies' faces and edges
    // (StepPick::body is the index in `bodies`), their pictures in the
    // bodies' coordinates. AP242 only: AP214 has no entities for them.
    std::vector<StepAnnotation> annotations;
  };
  // definitions[0] is the design: the file's top assembly, named after
  // the file.
  std::vector<Definition> definitions;
  // Named views of the design with the annotations of definitions[0] they
  // show (mitcad#7236); one that shows none of them is not written.
  std::vector<StepView> views;
};

// Writes a component tree as STEP assemblies: definitions[0] as the top
// assembly named after the file, every other definition it reaches once,
// instanced by each of its instances (named after them) at their
// placements, as read_step_structured reads a file back. A definition
// that holds bodies only, each once as it is, is a part named after the
// definition: its one body, or bodies that are each one solid as the
// solids of one part, each solid named and coloured as its body (so that
// read_step gives the bodies back apart, with their names). Any other is
// an assembly: its instances first, then a part per body (named after the
// body) at each of the body's placements. A design that places no
// definition (its own bodies only, mitcad#2861) is no assembly: one body,
// or bodies made of solids and sheets (shells or faces), one each
// (mitcad#2897) or several (mitcad#2958), each at most once, are one
// top-level part holding every solid and sheet directly, each moved to
// its placement (a coordinate system's frame) within the part, each solid
// and sheet named and coloured as its body (a face outside any shell
// written as an open shell holding it; a body of several pieces has each
// named so, also alone, so that read_step makes one body of them), the
// part named after its one body or else the file. Bodies that cannot
// share the part that way (two of the same name, one without a name
// other than one solid, one with edges outside its faces), each once as they
// are, are a top-level part each. Throws Error for an instance of a
// definition that does not exist or one placed inside itself, and for
// annotations in an AP214 file. Returns the annotations that did not become
// data (mitcad#7236); a tree without annotations writes the file it always
// did.
std::vector<StepUnwritten> write_step_tree(const std::string& path, const StepTree& tree,
                                           const StepWriteOptions& options = {});

// The user's language for reading names written as raw bytes (mitcad#5274),
// for every STEP read of the process: a locale name such as "hu_HU",
// "hu-HU", "sr-Latn-RS", "sr_RS@latin" or "zh_CN" (the app passes the
// system's locale at its start). The legacy code page of its language
// (CP1250 for hu, cs, pl, sk, sl, hr, ro and Serbian in Latin letters,
// CP1251 for ru, uk, bg and the other Cyrillic ones, CP1252 for de, fr, en
// and the other Western ones, CP1253 for el, CP1254 for tr, CP1257 for lt,
// lv and et, GBK for zh in simplified characters, Shift-JIS for ja) is
// tried first and wins ties. Empty: no language. Until it is set, the
// language of the environment's locale (LC_ALL, LC_CTYPE or LANG, the first
// set) is used.
void set_step_name_language(const std::string& language);
// The language set_step_name_language set, or the environment's.
std::string step_name_language();

} // namespace mitcad::io
