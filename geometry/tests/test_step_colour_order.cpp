// SPDX-License-Identifier: MIT
// The same design gives the same STEP file (mitcad#3747): a component tree
// of three parts with coloured bodies (two in the same colour, as every
// body has a colour since mitcad#3677) written twelve times, each time from
// new shapes, has the presentations of its parts' colours in the order of
// their representation contexts, its three occurrences numbered 1, 2 and
// 3, and every file's DATA section is the first one's. OCCT's writer adds
// those presentations in the order of a map keyed by the shapes' place in
// memory, and numbers the occurrences by a counter that runs on through
// the program's life (here 4, 5, 6 in the second write); the writer puts
// the presentations in order and numbers the occurrences in each file.
//   test_geometry_base step_colour_order <directory>

#include <cstddef>
#include <cstdio>
#include <filesystem>
#include <fstream>
#include <initializer_list>
#include <optional>
#include <sstream>
#include <string>
#include <vector>

#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <TopoDS_Shape.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/io/step.hpp"

namespace {

std::string read_text(const std::string& path) {
  std::ifstream in(path, std::ios::binary);
  std::ostringstream text;
  text << in.rdbuf();
  return text.str();
}

// The DATA section (the HEADER holds the time of writing).
std::string data_section(const std::string& text) {
  const std::size_t start = text.find("\nDATA;");
  return start == std::string::npos ? std::string() : text.substr(start);
}

// The entity numbers of the representation contexts of the colours'
// presentations, in the order the file has them.
std::vector<long> presentation_contexts(const std::string& text) {
  const std::string kind = "MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION(";
  std::vector<long> contexts;
  for (std::size_t at = text.find(kind); at != std::string::npos; at = text.find(kind, at + 1)) {
    const std::size_t end = text.find(';', at);
    const std::size_t hash = text.rfind('#', end);
    if (end == std::string::npos || hash == std::string::npos || hash < at) {
      contexts.push_back(-1);
      continue;
    }
    contexts.push_back(std::stol(text.substr(hash + 1, end - hash - 1)));
  }
  return contexts;
}

mitcad::io::Body body(const std::string& name, const TopoDS_Shape& shape, const mitcad::io::Color& color) {
  mitcad::io::Body made;
  made.name = name;
  made.shape = shape;
  made.color = color;
  return made;
}

mitcad::io::StepTree::Instance instance(std::size_t definition, const std::string& name, double z) {
  mitcad::io::StepTree::Instance placed;
  placed.definition = definition;
  placed.placement.name = name;
  placed.placement.translation = {0.0, 0.0, z};
  return placed;
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(step_colour_order) {
  const std::string dir = argc > 1 ? argv[1] : "step-colour-order";
  const mitcad::io::Color grey{0.8, 0.8, 0.8};
  const mitcad::io::Color red{0.9, 0.1, 0.1};
  // Every write's shapes kept, so that each write's are new ones elsewhere
  // in memory.
  std::vector<TopoDS_Shape> kept;
  std::string first;
  for (int pass = 0; pass < 12; ++pass) {
    const TopoDS_Shape plate = BRepPrimAPI_MakeBox(40.0, 30.0, 5.0).Shape();
    const TopoDS_Shape spacer = BRepPrimAPI_MakeCylinder(4.0, 10.0).Shape();
    const TopoDS_Shape pin = BRepPrimAPI_MakeCylinder(1.5, 20.0).Shape();
    kept.insert(kept.end(), {plate, spacer, pin});

    mitcad::io::StepTree tree;
    tree.definitions.resize(4);
    tree.definitions[0].instances = {instance(1, "Plate:1", 0.0), instance(2, "Spacer:1", 5.0),
                                     instance(3, "Pin:1", 15.0)};
    tree.definitions[1].name = "Plate";
    tree.definitions[1].bodies = {body("Body1", plate, grey)};
    tree.definitions[2].name = "Spacer";
    tree.definitions[2].bodies = {body("Body2", spacer, grey)};
    tree.definitions[3].name = "Pin";
    tree.definitions[3].bodies = {body("Body3", pin, red)};

    const std::filesystem::path folder = std::filesystem::path(dir) / std::to_string(pass);
    std::filesystem::create_directories(folder);
    // One name for every write: the top assembly is named after the file.
    const std::string path = (folder / "assembly.step").string();
    mitcad::io::write_step_tree(path, tree);
    const std::string data = data_section(read_text(path));
    CHECK(!data.empty());

    const std::vector<long> contexts = presentation_contexts(data);
    CHECK(contexts.size() == 3);
    for (std::size_t i = 1; i < contexts.size(); ++i) {
      if (contexts[i - 1] >= contexts[i]) {
        std::fprintf(stderr, "write %d: the presentation of context #%ld after that of #%ld\n", pass,
                     contexts[i], contexts[i - 1]);
      }
      CHECK(contexts[i - 1] < contexts[i]);
    }
    for (const char* id : {"'1'", "'2'", "'3'"}) {
      const bool numbered = data.find(std::string("NEXT_ASSEMBLY_USAGE_OCCURRENCE(") + id) != std::string::npos;
      if (!numbered) {
        std::fprintf(stderr, "write %d: no occurrence numbered %s\n", pass, id);
      }
      CHECK(numbered);
    }
    if (pass == 0) {
      first = data;
    } else if (data != first) {
      std::fprintf(stderr, "write %d: the DATA section is not the first write's\n", pass);
      CHECK(data == first);
    }
  }
  return test::failures == 0 ? 0 : 1;
}
