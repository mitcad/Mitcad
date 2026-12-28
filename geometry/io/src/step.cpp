// SPDX-License-Identifier: MIT
#include "mitcad/io/step.hpp"

#include <algorithm>
#include <cstdio>
#include <istream>
#include <iterator>
#include <memory>
#include <optional>
#include <streambuf>
#include <stdexcept>
#include <string>
#include <vector>

#include <BRepBuilderAPI_Copy.hxx>
#include <DESTEP_Parameters.hxx>
#include <IFSelect_ReturnStatus.hxx>
#include <Interface_InterfaceModel.hxx>
#include <Interface_Protocol.hxx>
#include <Message_ProgressScope.hxx>
#include <StepData_StepModel.hxx>
#include <StepRepr_NextAssemblyUsageOccurrence.hxx>
#include <StepRepr_RepresentationContext.hxx>
#include <StepVisual_MechanicalDesignGeometricPresentationRepresentation.hxx>
#include <StepVisual_StyledItem.hxx>
#include <OSD_FileSystem.hxx>
#include <STEPControl_Reader.hxx>
#include <STEPCAFControl_Reader.hxx>
#include <STEPCAFControl_Writer.hxx>
#include <STEPConstruct.hxx>
#include <STEPControl_Writer.hxx>
#include <NCollection_HArray1.hxx>
#include <StepRepr_RepresentationItem.hxx>
#include <StepShape_ClosedShell.hxx>
#include <StepShape_ConnectedFaceSet.hxx>
#include <StepShape_ManifoldSolidBrep.hxx>
#include <StepShape_OpenShell.hxx>
#include <StepShape_Shell.hxx>
#include <StepShape_ShellBasedSurfaceModel.hxx>
#include <TCollection_AsciiString.hxx>
#include <TCollection_HAsciiString.hxx>
#include <TopLoc_Location.hxx>
#include <Transfer_FinderProcess.hxx>
#include <UnitsMethods_LengthUnit.hxx>
#include <XSControl_TransferWriter.hxx>
#include <XSControl_WorkSession.hxx>

#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/guard.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "step_annotations.hpp"
#include "step_names.hpp"
#include "xcaf.hpp"

namespace mitcad::io {

namespace {

UnitsMethods_LengthUnit occt_unit(LengthUnit unit) {
  switch (unit) {
  case LengthUnit::Millimeter:
    return UnitsMethods_LengthUnit_Millimeter;
  case LengthUnit::Centimeter:
    return UnitsMethods_LengthUnit_Centimeter;
  case LengthUnit::Meter:
    return UnitsMethods_LengthUnit_Meter;
  case LengthUnit::Inch:
    return UnitsMethods_LengthUnit_Inch;
  case LengthUnit::Foot:
    return UnitsMethods_LengthUnit_Foot;
  }
  return UnitsMethods_LengthUnit_Millimeter;
}

// A file opened for reading as OCCT opens it (UTF-8 paths on every
// platform), or null.
std::shared_ptr<std::istream> open_file(const std::string& path) {
  std::shared_ptr<std::istream> stream = OSD_FileSystem::DefaultFileSystem()->OpenIStream(
      TCollection_AsciiString(path.c_str()), std::ios::in | std::ios::binary);
  if (!stream || stream->fail()) {
    return nullptr;
  }
  return stream;
}

// Whether a file has a byte outside ASCII, read in blocks.
bool has_byte_outside_ascii(std::istream& stream) {
  std::string block(1 << 20, '\0');
  while (stream) {
    stream.read(block.data(), static_cast<std::streamsize>(block.size()));
    const std::size_t count = static_cast<std::size_t>(stream.gcount());
    for (std::size_t i = 0; i < count; ++i) {
      if (static_cast<unsigned char>(block[i]) >= 0x80) {
        return true;
      }
    }
  }
  return false;
}

// The text of a STEP file with its names in raw bytes of another code page
// than UTF-8 rewritten as STEP escapes (mitcad#1002, recode_step_names),
// or nothing when no name needs it. A file in ASCII is only scanned.
std::optional<std::string> recoded_step_text(const std::string& path) {
  std::shared_ptr<std::istream> stream = open_file(path);
  if (!stream || !has_byte_outside_ascii(*stream)) {
    return std::nullopt;
  }
  stream = open_file(path);
  if (!stream) {
    return std::nullopt;
  }
  std::string text{std::istreambuf_iterator<char>(*stream), std::istreambuf_iterator<char>()};
  stream.reset();
  const detail::StepNameRecoding recoding = detail::recode_step_names(text, step_name_language());
  if (recoding.not_ascii > 0) {
    std::fprintf(stderr, "%s\n", detail::describe(recoding).c_str());
  }
  if (recoding.decoded == 0) {
    return std::nullopt;
  }
  return text;
}

// Reads a text in memory as a stream, without copying it.
class TextBuffer : public std::streambuf {
public:
  explicit TextBuffer(std::string& text) {
    char* begin = text.data();
    setg(begin, begin, begin + text.size());
  }
};

// The presentations of the parts' colours in a fixed order (mitcad#3747).
// OCCT's writer adds them (MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_
// REPRESENTATION, one per part with a coloured body, and with each the
// styles and colours it is the first to use) last, in the order of a map
// keyed by the parts' shapes, whose hash is the shapes' place in memory: a
// design of two coloured parts was written with them in one order or the
// other from one write to the next. Here they are taken in the order of
// the numbers of their representation contexts and of the items they
// colour (entities written before them, so numbered the same in every
// write), each added with what it uses as OCCT adds it; the entities
// before the first of them keep their numbers. A model that holds reports
// (of a read, not a write) is left as it is.
void order_presentations(const occ::handle<Interface_InterfaceModel>& model) {
  if (model.IsNull() || model->Protocol().IsNull()) {
    return;
  }
  struct Presentation {
    std::vector<int> key;
    occ::handle<Standard_Transient> entity;
  };
  std::vector<Presentation> presentations;
  std::vector<occ::handle<Standard_Transient>> entities;
  const int count = model->NbEntities();
  entities.reserve(static_cast<std::size_t>(count));
  std::size_t first = 0;
  for (int i = 1; i <= count; ++i) {
    if (model->IsReportEntity(i)) {
      return;
    }
    entities.push_back(model->Value(i));
    const occ::handle<StepVisual_MechanicalDesignGeometricPresentationRepresentation> presentation =
        occ::down_cast<StepVisual_MechanicalDesignGeometricPresentationRepresentation>(entities.back());
    if (presentation.IsNull()) {
      continue;
    }
    if (presentations.empty()) {
      first = entities.size() - 1;
    }
    Presentation entry;
    entry.entity = presentation;
    entry.key.push_back(model->Number(presentation->ContextOfItems()));
    if (const occ::handle<NCollection_HArray1<occ::handle<StepRepr_RepresentationItem>>> items =
            presentation->Items();
        !items.IsNull()) {
      for (int k = items->Lower(); k <= items->Upper(); ++k) {
        const occ::handle<StepVisual_StyledItem> styled = occ::down_cast<StepVisual_StyledItem>(items->Value(k));
        entry.key.push_back(styled.IsNull() || styled->Item().IsNull() ? 0 : model->Number(styled->Item()));
      }
    }
    presentations.push_back(std::move(entry));
  }
  if (presentations.size() < 2) {
    return;
  }
  std::stable_sort(presentations.begin(), presentations.end(),
                   [](const Presentation& a, const Presentation& b) { return a.key < b.key; });
  model->ClearEntities();
  for (std::size_t i = 0; i < first; ++i) {
    model->AddEntity(entities[i]);
  }
  for (const Presentation& presentation : presentations) {
    model->AddWithRefs(presentation.entity);
  }
  // Anything after the first presentation that none of them uses, in its
  // order (OCCT adds nothing else there; kept should that change).
  for (std::size_t i = first; i < entities.size(); ++i) {
    if (!model->Contains(entities[i])) {
      model->AddEntity(entities[i]);
    }
  }
  if (model->NbEntities() != count) {
    // Not expected: the references reached more or fewer entities than
    // OCCT added. The file is then written as OCCT ordered it.
    model->ClearEntities();
    for (const occ::handle<Standard_Transient>& entity : entities) {
      model->AddEntity(entity);
    }
  }
}

// The assembly's occurrences (NEXT_ASSEMBLY_USAGE_OCCURRENCE) numbered 1,
// 2, … in the file's order (mitcad#3747). OCCT numbers them by a counter
// that runs on through the program's life, so a second export of the same
// design in one session got other numbers. An id that is not a number
// (not OCCT's counter) is kept; the numbers stay unique in the file.
void number_occurrences(const occ::handle<Interface_InterfaceModel>& model) {
  if (model.IsNull()) {
    return;
  }
  int number = 0;
  for (int i = 1; i <= model->NbEntities(); ++i) {
    const occ::handle<StepRepr_NextAssemblyUsageOccurrence> occurrence =
        occ::down_cast<StepRepr_NextAssemblyUsageOccurrence>(model->Value(i));
    if (occurrence.IsNull()) {
      continue;
    }
    const occ::handle<TCollection_HAsciiString> id = occurrence->Id();
    if (id.IsNull() || id->IsEmpty() || !id->IsIntegerValue()) {
      continue;
    }
    occurrence->SetId(new TCollection_HAsciiString(++number));
  }
}

// Writes a document to a STEP file (the caller holds the exchange lock),
// naming the representation items of `items` once it is transferred, with
// the annotations of `parts` (mitcad#7236). Returns the annotations that
// did not become data.
std::vector<StepUnwritten> write_document(const occ::handle<TDocStd_Document>& document, const std::string& path,
                                          const StepWriteOptions& options,
                                          const std::vector<detail::ItemName>& items,
                                          const std::vector<detail::AnnotatedPart>& parts = {},
                                          const std::vector<StepView>& views = {}) {
  DESTEP_Parameters parameters;
  parameters.WriteSchema = options.schema == StepSchema::AP242
                               ? DESTEP_Parameters::WriteMode_StepSchema_AP242DIS
                               : DESTEP_Parameters::WriteMode_StepSchema_AP214IS;
  parameters.WriteUnit = occt_unit(options.unit);
  parameters.WriteColor = true;
  parameters.WriteName = true;

  STEPCAFControl_Writer writer;
  writer.SetColorMode(true);
  writer.SetNameMode(true);
  writer.SetLayerMode(false);
  writer.SetPropsMode(false);
  if (!writer.Transfer(document, parameters)) {
    throw Error("cannot write STEP file " + path);
  }
  // Before the entities are ordered: the session's graph, which finds the
  // faces' products, numbers them as they were transferred.
  std::vector<StepUnwritten> unwritten;
  if (!parts.empty()) {
    unwritten = detail::add_annotations(writer.ChangeWriter().WS(), parts, views, millimeters(options.unit));
  }
  // The same design, the same file (mitcad#3747).
  order_presentations(writer.ChangeWriter().Model());
  number_occurrences(writer.ChangeWriter().Model());
  // XCAF's writer names products and instances only: the solids and sheets
  // of a part made of several bodies get their bodies' names here
  // (read_step reads them back as the bodies' names). Their shells carry
  // the name too (mitcad#2897): the reader names a sheet by its shell, and
  // a solid by its own item only when its part holds several solids; on
  // the design's part, the solids whose shells carry the same name are the
  // pieces of one body (mitcad#2958), so a component's part leaves its
  // solids' shells unnamed.
  if (!items.empty()) {
    const occ::handle<Transfer_FinderProcess> process = writer.ChangeWriter().WS()->TransferWriter()->FinderProcess();
    for (const detail::ItemName& item : items) {
      TopLoc_Location location;
      const occ::handle<StepRepr_RepresentationItem> found = STEPConstruct::FindEntity(process, item.shape, location);
      TCollection_AsciiString name(detail::extended(item.name));
      name.LeftAdjust();
      name.RightAdjust();
      if (found.IsNull() || name.IsEmpty()) {
        continue;
      }
      found->SetName(new TCollection_HAsciiString(name));
      if (const occ::handle<StepShape_ManifoldSolidBrep> solid = occ::down_cast<StepShape_ManifoldSolidBrep>(found);
          !solid.IsNull() && item.name_shell) {
        if (const occ::handle<StepShape_ConnectedFaceSet> outer = solid->Outer(); !outer.IsNull()) {
          outer->SetName(new TCollection_HAsciiString(name));
        }
      } else if (const occ::handle<StepShape_ShellBasedSurfaceModel> sheet =
                     occ::down_cast<StepShape_ShellBasedSurfaceModel>(found);
                 !sheet.IsNull()) {
        const occ::handle<NCollection_HArray1<StepShape_Shell>> shells = sheet->SbsmBoundary();
        if (shells.IsNull()) {
          continue;
        }
        for (int i = shells->Lower(); i <= shells->Upper(); ++i) {
          const StepShape_Shell& shell = shells->Value(i);
          if (const occ::handle<StepShape_OpenShell> open = shell.OpenShell(); !open.IsNull()) {
            open->SetName(new TCollection_HAsciiString(name));
          } else if (const occ::handle<StepShape_ClosedShell> closed = shell.ClosedShell(); !closed.IsNull()) {
            closed->SetName(new TCollection_HAsciiString(name));
          }
        }
      }
    }
  }
  if (writer.Write(path.c_str()) != IFSelect_RetDone) {
    throw Error("cannot write STEP file " + path);
  }
  return unwritten;
}

// The tree with the bodies of annotated definitions apart from those of
// the others (mitcad#7236): two definitions of one component share their
// shapes, and a shape's entity is then found in the first one's product, so
// that the second's annotations would go to the first. Their topology is
// copied, face by face in the same order; the geometry is shared and the
// bodies given are left as they are.
StepTree with_shapes_apart(const StepTree& tree) {
  StepTree apart = tree;
  for (std::size_t d = 0; d < apart.definitions.size(); ++d) {
    if (apart.definitions[d].annotations.empty()) {
      continue;
    }
    for (Body& body : apart.definitions[d].bodies) {
      bool shared = false;
      for (std::size_t other = 0; other < apart.definitions.size() && !shared; ++other) {
        shared = other != d && std::any_of(apart.definitions[other].bodies.begin(),
                                           apart.definitions[other].bodies.end(),
                                           [&](const Body& b) { return b.shape.IsPartner(body.shape); });
      }
      if (shared) {
        body.shape = BRepBuilderAPI_Copy(body.shape, false, false).Shape();
      }
    }
  }
  return apart;
}

} // namespace

void write_step(const std::string& path, const std::vector<Body>& bodies,
                const StepWriteOptions& options) {
  detail::require_shapes(bodies);
  const auto lock = detail::exchange_lock();
  const occ::handle<TDocStd_Document> document = detail::new_document();
  // Bodies that move go into an assembly named after the file, as the
  // instances of their parts (mitcad#19); otherwise the parts alone.
  if (std::any_of(bodies.begin(), bodies.end(), detail::placed)) {
    detail::add_assembly(document, bodies, detail::file_stem(path));
  } else {
    detail::add_bodies(document, bodies);
  }
  write_document(document, path, options, {});
}

std::vector<StepUnwritten> write_step_tree(const std::string& path, const StepTree& tree,
                                           const StepWriteOptions& options) {
  const auto lock = detail::exchange_lock();
  const occ::handle<TDocStd_Document> document = detail::new_document();
  const bool annotated =
      std::any_of(tree.definitions.begin(), tree.definitions.end(),
                  [](const StepTree::Definition& definition) { return !definition.annotations.empty(); });
  if (!annotated) {
    write_document(document, path, options, detail::add_tree(document, tree, detail::file_stem(path)));
    return {};
  }
  if (options.schema != StepSchema::AP242) {
    throw Error("annotations are written to STEP AP242 files only");
  }
  const StepTree apart = with_shapes_apart(tree);
  const std::vector<detail::ItemName> items = detail::add_tree(document, apart, detail::file_stem(path));
  std::vector<detail::AnnotatedPart> parts;
  for (std::size_t d = 0; d < apart.definitions.size(); ++d) {
    if (apart.definitions[d].annotations.empty()) {
      continue;
    }
    detail::AnnotatedPart part;
    part.definition = d;
    part.bodies = detail::written_shapes(apart, d, part.moved);
    part.annotations = &apart.definitions[d].annotations;
    parts.push_back(std::move(part));
  }
  return write_document(document, path, options, items, parts, apart.views);
}

namespace {

// A STEP file read into a new document (the caller holds the exchange
// lock), in two steps (mitcad#2032): OCCT parses the file into its
// entities (ReadFile, ReadStream), which takes no progress range and
// cannot be stopped, then transfers them into the document within `range`
// (detail::stoppable_transfer), which the command's memory guard and the
// user's cancel stop. The file's annotations go to `annotations` when it
// is given (mitcad#7236).
occ::handle<TDocStd_Document> read_step_document(const std::string& path, const Message_ProgressRange& range,
                                                 detail::FileAnnotations* annotations = nullptr) {
  const occ::handle<TDocStd_Document> document = detail::new_document();

  DESTEP_Parameters parameters;
  parameters.ReadColor = true;
  parameters.ReadName = true;
  parameters.ReadSubshapeNames = true;
  parameters.ReadLayer = false;
  parameters.ReadProps = false;
  parameters.ReadMetadata = false;

  STEPCAFControl_Reader reader;
  reader.SetColorMode(true);
  reader.SetNameMode(true);
  reader.SetLayerMode(false);
  reader.SetPropsMode(false);
  reader.SetGDTMode(false);
  reader.SetMatMode(false);
  reader.SetViewMode(false);
  reader.SetMetaMode(false);
  // Names in raw bytes of another code page than UTF-8 are rewritten as
  // escapes first, and OCCT reads the rewritten text (under the file's
  // name, for the files an assembly refers to).
  std::optional<std::string> recoded = recoded_step_text(path);
  IFSelect_ReturnStatus parsed = IFSelect_RetVoid;
  bool done = false;
  // The parse and the transfer are one of the geometry's operations
  // (guard.hpp, mitcad#2028): a crash or an exception inside OCCT's reader
  // is an error that says in words that the file could not be read, with
  // OCCT's message only in its detail (user_error.hpp), and the caller's
  // exchange lock and the document are released as it unwinds. A stop
  // (Cancelled) passes as it is. MITCAD_TEST_OCCT_CRASH=step crashes it.
  try {
    geometry::run_operation("step", [&] {
      if (recoded) {
        TextBuffer buffer(*recoded);
        std::istream stream(&buffer);
        parsed = reader.ChangeReader().ReadStream(path.c_str(), parameters, stream);
      } else {
        parsed = reader.ChangeReader().ReadFile(path.c_str(), parameters);
      }
      // (The parsed entities are the reader's own: the text is not needed
      // for the transfer.)
      recoded.reset();
      if (parsed != IFSelect_RetDone) {
        return;
      }
      Message_ProgressScope scope(range, nullptr, annotations == nullptr ? 1.0 : 1.1);
      done = detail::stoppable_transfer(scope.Next(1.0), [&](const Message_ProgressRange& transfer) {
        return reader.Transfer(document, transfer);
      });
      if (done && annotations != nullptr) {
        *annotations = detail::read_annotations(reader.ChangeReader().WS(), scope.Next(0.1));
      }
    });
  } catch (const Cancelled&) {
    throw;
  } catch (const geometry::Cancelled&) {
    throw;
  } catch (const std::runtime_error& failure) {
    const std::string what = failure.what();
    // An allocation that failed stays "out of memory" for the model
    // (KernelError::OUT_OF_MEMORY).
    const bool memory = what.size() >= 13 && what.compare(what.size() - 13, 13, "out of memory") == 0;
    const std::string message =
        memory ? "the STEP file could not be read: out of memory" : "the STEP file could not be read";
    throw Error(geometry::placed_error(message, "cannot read STEP file " + path + ": " + what));
  }
  if (parsed != IFSelect_RetDone || !done) {
    throw Error("cannot read STEP file " + path);
  }
  return document;
}

} // namespace

std::vector<Body> read_step(const std::string& path, const Message_ProgressRange& range) {
  const auto lock = detail::exchange_lock();
  std::vector<Body> bodies = detail::document_bodies(read_step_document(path, range));
  if (bodies.empty()) {
    throw Error("STEP file " + path + " has no shapes");
  }
  return bodies;
}

StepRead read_step_structured(const std::string& path, bool keep_assembly, const Message_ProgressRange& range,
                              bool annotations) {
  const auto lock = detail::exchange_lock();
  detail::FileAnnotations file;
  const occ::handle<TDocStd_Document> document = read_step_document(path, range, annotations ? &file : nullptr);
  StepRead read;
  std::vector<bool> found;
  // What is on no body read is said.
  const auto report = [&] {
    found.resize(file.annotations.size(), false);
    read.annotation_report = std::move(file.report);
    for (std::size_t i = 0; i < file.annotations.size(); ++i) {
      const detail::FileAnnotation& one = file.annotations[i];
      const std::string name = one.annotation.name.empty() ? std::string("An annotation") : one.annotation.name;
      if (!found[i]) {
        read.annotation_report.left_out.push_back(name + ": the face or edge it is about is on no body read");
      }
    }
  };
  if (keep_assembly) {
    read.assembly = detail::document_assembly(document);
    if (read.assembly) {
      for (StepAssembly::Node& node : read.assembly->nodes) {
        node.annotations = detail::annotations_on(file, node.bodies, found);
      }
      report();
      return read;
    }
  }
  read.bodies = detail::document_bodies(document);
  if (read.bodies.empty()) {
    throw Error("STEP file " + path + " has no shapes");
  }
  read.annotations = detail::annotations_on(file, read.bodies, found);
  report();
  return read;
}

} // namespace mitcad::io
