// SPDX-License-Identifier: MIT
// The BUILD tab (mitcad#375; the model's side in reference/build.md, "BUILD:
// profile assemblies"; app/COMMANDS.md, "BUILD"): frames of slot profiles
// with their connectors, panels and linear parts.
//
//   PLACE    Profile, Panel, Casework, Linear Component, Gear Drive, Mount
//            Component (mitcad#4609: the PROFILE group before): the part as
//            a tile that opens the part picker, then clicks; Place (Enter)
//            keeps the panel open for the next one.
//   TIMBER   Timber (loose members), Wall, Floor / Roof (mitcad#520).
//   CONNECT  Connector (a junction, the fitting connectors), Fasteners,
//            Wood Joint, Weld, Frame Plate, Swap Fastener.
//   MODIFY   Length (bind, detach), Ends (mitres, copes), Flip, Rotate 90 deg,
//            Spacing Set, Timber Frame.
//   OUTPUT   Cut List, Parts List.
//
// Everything goes through the model's BUILD commands and queries
// (build_place, build_edit, build_connect, build_panel, build_remove;
// build_preview, build_parts, build_junctions, build_cut_list) and the
// library commands (library_build_candidates, library_search,
// library_show): the commands are ordinary panels (apply with inspect as
// their preview, CommandDef), so live MCP fills them as any other.
#include "Commands.hpp"
#include "framework/ModelMessages.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <functional>
#include <limits>
#include <memory>
#include <mutex>
#include <optional>
#include <utility>
#include <vector>

#include <QByteArray>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QHash>
#include <QImage>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QMap>
#include <QPointer>
#include <QStringList>
#include <QWidget>
#include <QtLogging>

#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopoDS_Compound.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "../browser/DocumentHost.hpp"
#include "../build/BuildCatalog.hpp"
#include "../build/BuildLists.hpp"
#include "../build/BuildModel.hpp"
#include "../build/Connections.hpp"
#include "../build/CutListTables.hpp"
#include "../build/DesignRead.hpp"
#include "../build/FastenerClashes.hpp"
#include "../build/OpeningsWindow.hpp"
#include "../build/PurchasedItemDialog.hpp"
#include "../build/TimberFrameTexts.hpp"
#include "../build/TimberOpenings.hpp"
#include "../files/Libraries.hpp"
#include "../files/LibraryAutoUpdate.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/Theme.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "../framework/KeyNames.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/ModelShapes.hpp"
#include "../framework/NoticePlaces.hpp"
#include "../library/JunctionParts.hpp"
#include "../library/PartFavourites.hpp"
#include "../library/PartPicker.hpp"
#include "../library/UsedParts.hpp"
#include "../mcp/LogNames.hpp"
#include "BuildDeleteCommand.hpp"
#include "BuildEndCapCommand.hpp"
#include "BuildTrimExtendCommand.hpp"
#include "BuildFramePlateCommand.hpp"
#include "BuildMountCommand.hpp"
#include "BuildPipingCommand.hpp"
#include "BuildGearDriveCommand.hpp"
#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

// The labels of this file's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737).
[[maybe_unused]] static const char* const kBuildCommandsChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Straight"),
    QT_TRANSLATE_NOOP("Choice", "Auto: by the click"),
    QT_TRANSLATE_NOOP("Choice", "Auto: from the members"),
    QT_TRANSLATE_NOOP("Choice", "Housing: a pocket in the member it meets"),
    QT_TRANSLATE_NOOP("Choice", "Half-lap: both cut over their overlap"),
    QT_TRANSLATE_NOOP("Choice", "Notch: a cut the other's size"),
    QT_TRANSLATE_NOOP("Choice", "As it is"),
    QT_TRANSLATE_NOOP("Choice", "A bore"),
    QT_TRANSLATE_NOOP("Choice", "None"),
};

namespace mitcad {
namespace {

// The key a Shift + click is made with, as the system names it.
QString shiftKey() { return nativeModifierText(Qt::ShiftModifier); }

using build::BuildPart;
using build::Part;
using cmd::Choices;

constexpr double kNaN = std::numeric_limits<double>::quiet_NaN();
constexpr double kPi = 3.14159265358979323846;
constexpr SelectFilter kPartKinds = SelectKind::Face | SelectKind::Body;
// A member picked to name it (its frame, its set, the walls a roof stands
// on): a click on a face or its body; an edge of it selected before the
// command (the view's context menu offers its BUILD commands for an edge
// as for a face) is taken as its body (InputDef::alsoTakes, mitcad#522),
// wherever it is placed (a frame's own component). The view picks faces
// and bodies only, so a narrow face is not lost to its edges.
SelectionItem memberBody(const SelectionItem& item) {
  if (item.kind != SelectKind::Edge) {
    return item;
  }
  SelectionItem body;
  body.kind = SelectKind::Body;
  body.owner = item.owner;
  body.occurrence = item.occurrence;
  return body;
}
InputDef memberInput(const QString& id, const QString& label, int min, int max) {
  return selectionInput(id, label, kPartKinds, min, max).withAlsoTakes(SelectKind::Edge).withConvert(memberBody);
}

// What the definitions share while the application runs: the parts of the
// pickers, the junctions, the design's BUILD parts, the preview shown last
// (the length's handle stands on it). Read and written on the UI thread;
// an inspection may read it on the model's worker (the AppKit frontend).
struct Shared {
  build::Catalog catalog;
  mutable std::mutex mutex;
  // The preview shown last: the new part's frame and length.
  build::Frame frame;
  double length = kNaN;
  bool bound = false;
  // build_junctions, and each junction's label for the choice.
  QJsonArray junctions;
  Choices junctionChoices;
  // The design's BUILD parts and which component each occurrence path places.
  QVector<BuildPart> parts;
  QHash<QString, QString> components;
  // Where each occurrence path places its component in the design (the
  // Timber tool's snaps to the members, mitcad#478).
  QHash<QString, gp_Trsf> worlds;
  // The part chosen or placed last in this design, per role: the picker
  // starts with it while the design has parts of the role (mitcad#452);
  // `design` is the design they were chosen in (DocumentHost::designId),
  // and another design starts without them.
  QHash<QString, QString> lastPart;
  QString design;
  // The system of the part chosen last, per role (mitcad#427): the part
  // picker opens filtered to it.
  QHash<QString, QString> lastSystem;
  // How the Timber tool placed last (mitcad#478): its next start's.
  QString timberHow;
  // What the TIMBER group's next starts take (mitcad#485, mitcad#520).
  // Shared by Timber, Wall and Floor / Roof: the part chosen last (empty
  // the first time: a dimensioned 48x98, else the picker's first) and the
  // fastener of frames and spacing sets (mitcad#497: the wood fastener,
  // empty the default one, mitcad#516; its size, "auto" or a row; how many
  // at each junction). Each tool's own: Timber's length typed last (empty:
  // the part's default), a ground placement's direction and lie, whether a
  // set is fastened (off the first time); Wall's Fasteners (on) and Corner
  // (mitcad#510: "butt" or "lapped"); Floor / Roof's kind (a floor the
  // first time) and Fasteners (on).
  struct TimberMemory {
    QString length;
    QString axis = QStringLiteral("x");
    QString lie = QStringLiteral("flat");
    QString part;
    QString fastener;
    QString fastenerSize = QStringLiteral("auto");
    QString fastenerCount = QStringLiteral("2");
    bool setFasteners = false;
    bool wallFasteners = true;
    QString wallCorner = QStringLiteral("butt");
    QString floorRoofKind = QStringLiteral("floor");
    bool floorRoofFasteners = true;
  };
  TimberMemory timber;
  // The configuration rows of a source's component (Fasteners' sizes).
  QHash<QString, Choices> rows;
  // The library's preview image of a part, by "<library>|<component>",
  // read once (library_preview); null when it has none.
  QHash<QString, QImage> thumbnails;
  // The side placement shown last (mitcad#417): its reference and offset
  // from it, its width along the slot and the target's length. A change of
  // From keeps the part where this puts it.
  struct Side {
    QString from;
    double offset = kNaN;
    double width = kNaN;
    double length = kNaN;
    // The offset is to a tilted part's foot long point (mitcad#444), not
    // to its faces.
    bool longPoint = false;
    // A set's members as the model lays them out from the offset
    // (mitcad#492); -1 without a set.
    int setCount = -1;
    // The free stretch between profiles it stands in (mitcad#1401), from
    // end A; NaN without one.
    double gapStart = kNaN;
    double gapEnd = kNaN;
  };
  Side side;
  // Where the profile shown last meets another one (mitcad#7472): what its
  // connection is chosen by (build_preview's `meets`, empty when it meets
  // none), and whether its other end meets a profile too; `fresh` until
  // the panel's rows followed it.
  struct Joining {
    QJsonObject meets;
    bool otherEnd = false;
  };
  Joining joining;
  bool joiningFresh = false;
  // The connection chosen last, by the systems it joins (build::systemsOf).
  QHash<QString, QString> lastConnection;
  // Where the part shown last stands on a slot (mitcad#444): the foot's
  // long point, the slot's normal and its direction along the part it is
  // on; the tilt's handle turns about their cross. Invalid off a side.
  struct Foot {
    bool valid = false;
    gp_Pnt point;
    gp_Dir normal;
    gp_Dir along;
  };
  Foot foot;
  // The part picker (mitcad#418): the main window it belongs to, the host
  // its choices go through and the picker once wired. UI thread only.
  QWidget* window = nullptr;
  DocumentHost* host = nullptr;
  QPointer<PartPicker> picker;
  // The Openings window (mitcad#519), wired once like the picker, and the
  // sizes the frame shown last was laid out with: the window checks its
  // rows against them. Written by the inspections (on the model's worker
  // with the AppKit frontend), read on the UI thread.
  QPointer<OpeningsWindow> openings;
  struct OpeningsSizes {
    build::WallSize wall;
    double floorLength = kNaN;
    double floorWidth = kNaN;
  };
  OpeningsSizes openingSizes;

  void setOpeningsSizes(const OpeningsSizes& shown) {
    const std::lock_guard<std::mutex> lock(mutex);
    openingSizes = shown;
  }
  OpeningsSizes openingsSizes() const {
    const std::lock_guard<std::mutex> lock(mutex);
    return openingSizes;
  }

  void setSide(const Side& shown) {
    const std::lock_guard<std::mutex> lock(mutex);
    side = shown;
  }
  Side shownSide() const {
    const std::lock_guard<std::mutex> lock(mutex);
    return side;
  }
  void setJoining(const Joining& shown) {
    const std::lock_guard<std::mutex> lock(mutex);
    joiningFresh = joiningFresh || shown.meets.isEmpty() != joining.meets.isEmpty() || shown.otherEnd != joining.otherEnd ||
                   build::systemsOf(shown.meets) != build::systemsOf(joining.meets);
    joining = shown;
  }
  Joining shownJoining() const {
    const std::lock_guard<std::mutex> lock(mutex);
    return joining;
  }
  bool takeFreshJoining() {
    const std::lock_guard<std::mutex> lock(mutex);
    return std::exchange(joiningFresh, false);
  }
  void setFoot(const Foot& shown) {
    const std::lock_guard<std::mutex> lock(mutex);
    foot = shown;
  }
  Foot shownFoot() const {
    const std::lock_guard<std::mutex> lock(mutex);
    return foot;
  }

  QImage thumbnail(const Part& part) {
    // A row with a picture of its own (mitcad#484) by its row.
    const QString row = part.ownPreview ? part.config : QString();
    const QString key = part.library + QLatin1Char('|') + part.component + QLatin1Char('|') + row;
    {
      const std::lock_guard<std::mutex> lock(mutex);
      const auto found = thumbnails.constFind(key);
      if (found != thumbnails.cend()) {
        return found.value();
      }
    }
    QJsonObject request{{QStringLiteral("cmd"), QStringLiteral("library_preview")},
                        {QStringLiteral("rev"), part.rev},
                        {QStringLiteral("component"), part.component}};
    if (!row.isEmpty()) {
      request.insert(QStringLiteral("config"), row);
    }
    if (!part.url.isEmpty()) {
      request.insert(QStringLiteral("url"), part.url);
    } else {
      request.insert(QStringLiteral("id"), part.library);
    }
    const QJsonObject answer = libraryCommand(request);
    QImage image;
    const QJsonValue png = answer.value(QStringLiteral("png"));
    if (png.isString()) {
      image = QImage::fromData(QByteArray::fromBase64(png.toString().toLatin1()), "PNG");
    }
    qInfo().noquote() << QStringLiteral("BUILD preview image of %1/%2%3: %4")
                             .arg(part.library, part.component,
                                  row.isEmpty() ? QString() : QStringLiteral(" (%1)").arg(row),
                                  image.isNull() ? QStringLiteral("none")
                                                 : QStringLiteral("%1x%2").arg(image.width()).arg(image.height()));
    const std::lock_guard<std::mutex> lock(mutex);
    thumbnails.insert(key, image);
    return image;
  }

  void setPreview(const build::Frame& shown, double shownLength, bool shownBound) {
    const std::lock_guard<std::mutex> lock(mutex);
    frame = shown;
    length = shownLength;
    bound = shownBound;
  }
  std::pair<build::Frame, double> preview() const {
    const std::lock_guard<std::mutex> lock(mutex);
    return {frame, length};
  }
  // Whether the preview shown last had its length bound (an auto length
  // with a target): then the length has no handle.
  bool previewBound() const {
    const std::lock_guard<std::mutex> lock(mutex);
    return bound;
  }
  // Nothing previewed (the tool waits for a pick, or the model could not
  // place the part): no handle stays where the part shown before was, such
  // as the length's at the free end of a part just placed, which would take
  // a click on that end (mitcad#1105) though nothing is shown there.
  void clearPreview() {
    const std::lock_guard<std::mutex> lock(mutex);
    frame = build::Frame();
    length = kNaN;
    bound = false;
    foot = Foot();
    joiningFresh = joiningFresh || !joining.meets.isEmpty();
    joining = Joining();
  }
  // Whether the design has parts a part of `role` goes on (mitcad#394):
  // profiles for a profile, profiles and linear parts (a rail for its
  // carriage) for a linear part. Without them a placement is a ground
  // placement.
  bool hasTargets(const QString& role) const {
    const std::lock_guard<std::mutex> lock(mutex);
    return std::any_of(parts.begin(), parts.end(), [&role](const BuildPart& part) {
      return targets(role, part.role);
    });
  }
  static bool targets(const QString& role, const QString& target) {
    return target == QStringLiteral("profile") ||
           (role == QStringLiteral("linear") && target == QStringLiteral("linear"));
  }
  QJsonObject junction(const QString& id) const {
    const std::lock_guard<std::mutex> lock(mutex);
    for (const QJsonValue& value : junctions) {
      if (str(value.toObject(), "id") == id) {
        return value.toObject();
      }
    }
    return {};
  }
  Choices junctionOptions() const {
    const std::lock_guard<std::mutex> lock(mutex);
    return junctionChoices;
  }
  QVector<BuildPart> designParts() const {
    const std::lock_guard<std::mutex> lock(mutex);
    return parts;
  }
  // The BUILD part an item's occurrence path places (the innermost).
  std::optional<BuildPart> partAt(const QString& occurrence) const {
    const std::lock_guard<std::mutex> lock(mutex);
    QStringList steps = occurrence.split(QLatin1Char('/'), Qt::SkipEmptyParts);
    while (!steps.isEmpty()) {
      const QString component = components.value(steps.join(QLatin1Char('/')));
      for (const BuildPart& part : parts) {
        if (part.component == component) {
          return part;
        }
      }
      steps.removeLast();
    }
    return std::nullopt;
  }
  // The occurrence paths that place these components (mitcad#5579: a
  // frame's profiles, previewed where they are).
  QStringList pathsOf(const QStringList& placed) const {
    const std::lock_guard<std::mutex> lock(mutex);
    QStringList paths;
    for (auto it = components.cbegin(); it != components.cend(); ++it) {
      if (placed.contains(it.value())) {
        paths << it.key();
      }
    }
    return paths;
  }

  // Reads the junctions and the design's parts again (a command starts, a
  // part was placed or connected).
  void refreshDesign(const CommandContext& context) {
    ScopedTiming timing("BUILD design read");
    const build::DesignRead read = build::readDesign(context);
    timing.setDetail(QStringLiteral("%1 parts, %2 junctions").arg(read.parts.size()).arg(read.junctions.size()));
    const QVector<BuildPart> designParts = build::buildPartsOf(read.parts);
    QHash<QString, QString> placed;
    QHash<QString, gp_Trsf> placements;
    const std::function<void(const QJsonArray&, const QString&)> walk = [&](const QJsonArray& level,
                                                                            const QString& parent) {
      for (const QJsonValue& value : level) {
        const QJsonObject node = value.toObject();
        const QString path = parent.isEmpty() ? str(node, "uid") : parent + QLatin1Char('/') + str(node, "uid");
        placed.insert(path, str(node, "component"));
        placements.insert(path, trsfOf(node.value(QStringLiteral("world")).toArray()));
        walk(node.value(QStringLiteral("children")).toArray(), path);
      }
    };
    walk(read.components.value(QStringLiteral("occurrences")).toArray(), QString());
    const std::lock_guard<std::mutex> lock(mutex);
    junctions = read.junctions;
    junctionChoices = read.junctionChoices;
    parts = designParts;
    components = placed;
    worlds = placements;
  }

  // Whether the design has timber members (mitcad#478), and slot profiles
  // (profiles that are no timber).
  bool hasTimber() const {
    const std::lock_guard<std::mutex> lock(mutex);
    return std::any_of(parts.begin(), parts.end(), [](const BuildPart& part) { return part.isTimber(); });
  }
  bool hasSlotProfiles() const {
    const std::lock_guard<std::mutex> lock(mutex);
    return std::any_of(parts.begin(), parts.end(), [](const BuildPart& part) {
      return part.role == QStringLiteral("profile") && !part.isTimber();
    });
  }
  // The occurrence paths that place a component, and where.
  QVector<std::pair<QString, gp_Trsf>> placementsOf(const QString& component) const {
    const std::lock_guard<std::mutex> lock(mutex);
    QVector<std::pair<QString, gp_Trsf>> found;
    for (auto it = components.cbegin(); it != components.cend(); ++it) {
      if (it.value() == component) {
        found.append({it.key(), worlds.value(it.key())});
      }
    }
    return found;
  }
};

using SharedPtr = std::shared_ptr<Shared>;

// --- The picker

const QString kSearch = QStringLiteral("search");
const QString kSystem = QStringLiteral("system");
const QString kPart = QStringLiteral("part");

// Profile's Custom Sketch Profile (mitcad#5762, GitHub #1807; app/COMMANDS.md,
// "Profile: Custom Sketch Profile"), and Profile Frame's (mitcad#6248,
// GitHub #1883): a closed region of a sketch of the design is the section
// instead of the Component, one of the two at a time; no library needed.
// Its pick is Section's own, apart from Place On and Lines.
const QString kSketchSection = QStringLiteral("sketch_section");
const QString kSectionPick = QStringLiteral("section_pick");

// Custom Sketch Profile is on and no region is picked yet.
bool waitsForSection(const CommandState& state) {
  return state.checked(kSketchSection) && state.items(kSectionPick).isEmpty();
}

QString sectionAskText() { return QObject::tr("Click a closed sketch region: the profile's section."); }

// The picked region as the part placed: a profile cut to length, 1000 mm
// unless a length is typed (the model makes its source, build_place's
// `part.section`).
bool sectionPart(const CommandState& state, Part& part) {
  const Selection& picked = state.items(kSectionPick);
  if (picked.isEmpty() || picked.first().kind != SelectKind::Profile) {
    return false;
  }
  const SelectionItem& region = picked.first();
  part = Part();
  part.key = QStringLiteral("section:%1|%2").arg(region.owner, region.name);
  part.name = QObject::tr("Custom sketch profile");
  part.section = {{QStringLiteral("sketch"), region.owner}, {QStringLiteral("region"), region.name}};
  part.build = {{QStringLiteral("role"), QStringLiteral("profile")},
                {QStringLiteral("length"), QJsonObject{{QStringLiteral("parameter"), QStringLiteral("L")},
                                                       {QStringLiteral("default"), QStringLiteral("1000 mm")}}}};
  return true;
}

// Custom Sketch Profile's check box and its Section, right below the
// command's Component, which stays shown but off while the box is checked:
// one source at a time. `logged` starts their log lines; `changed` runs when
// either changes.
using SectionChanged = std::function<void(CommandState&, const CommandContext&)>;

QVector<InputDef> sectionInputs(const QString& logged, const SectionChanged& changed) {
  InputDef pick =
      selectionInput(kSectionPick, QObject::tr("Section"), SelectKind::Profile, 1, 1)
          .withVisible([](const CommandState& state) { return state.checked(kSketchSection); })
          .withOnPick(
              [logged](const SelectionItem& item, CommandState&, const CommandContext&) {
                qInfo().noquote() << QStringLiteral("%1 section: %2 picked").arg(logged, item.logDescription());
              },
              false)
          .withOnChange(changed)
          .withTooltip(QObject::tr("The closed sketch region, with its holes, that is the profile's section"));
  // Not Profile's first selection: a face or a plane selected before the
  // command is still where the part goes (Place On).
  pick.notPrimary = true;
  return {checkInput(kSketchSection, QObject::tr("Custom Sketch Profile"), false)
              .withTooltip(QObject::tr("Uses a closed region of a sketch in this design as the section, instead of a "
                                       "library component"))
              .withOnChange([logged, changed](CommandState& state, const CommandContext& context) {
                qInfo().noquote() << QStringLiteral("%1: Custom Sketch Profile %2")
                                         .arg(logged, state.checked(kSketchSection) ? QStringLiteral("on")
                                                                                    : QStringLiteral("off"));
                changed(state, context);
              }),
          pick};
}

bool chosenPart(const Shared& shared, const CommandState& state, Part& part) {
  if (state.checked(kSketchSection)) {
    return sectionPart(state, part);
  }
  return shared.catalog.find(state.choice(kPart), part);
}

// A carriage's travel limits (mitcad#2088): Min and Max of its slide along
// its rail, from the rail's End A; empty for the default (flush with End A,
// flush with End B, following the rail's length).
const QString kTravelMin = QStringLiteral("travel_min");
const QString kTravelMax = QStringLiteral("travel_max");

// Whether the chosen part slides on another (its `linear.mate`: a carriage
// on its rail), so that it gets travel limits.
bool slidesOnMate(const Shared& shared, const CommandState& state) {
  Part part;
  return chosenPart(shared, state, part) &&
         part.build.value(QStringLiteral("linear")).toObject().value(QStringLiteral("mate")).isObject();
}

// `limits` as build_place and build_edit take them from the Min and Max
// value fields `min` and `max`: each as typed (units, expressions), or null
// while the field is empty, for its default.
QJsonObject travelLimits(const CommandState& state, const QString& min, const QString& max) {
  const auto value = [&state](const QString& id) {
    return state.text(id).trimmed().isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(state.expression(id));
  };
  return QJsonObject{{QStringLiteral("min"), value(min)}, {QStringLiteral("max"), value(max)}};
}

// What an empty Min or Max field shows: the default it stands for.
std::function<QString(const CommandState&, const CommandContext&)> travelDefault(bool max) {
  return [max](const CommandState&, const CommandContext&) {
    return max ? QObject::tr("Flush with End B") : QObject::tr("Flush with End A");
  };
}

// A cut-to-length part starts with its default length (its stock length,
// else 500 mm, mitcad#394), unless a length was typed: the length shown
// follows the chosen part while it is the default one.
void followPart(const Shared& shared, CommandState& state, const CommandContext& context) {
  Part part;
  if (!chosenPart(shared, state, part) || !part.cutToLength()) {
    return;
  }
  const QString shown = cmd::lengthText(part.defaultLength(), context);
  const QString before = state.object(QStringLiteral("length_default")).value(QStringLiteral("text")).toString();
  const QString typed = state.text(QStringLiteral("length")).trimmed();
  if (typed.isEmpty() || typed == before) {
    state.setText(QStringLiteral("length"), shown);
    state.setValue(QStringLiteral("length"), kNaN);
    state.setObject(QStringLiteral("length_default"), {{QStringLiteral("text"), shown}});
  }
}

// The first part the search and the system leave, when the chosen one is
// not among them any more.
void followFilter(const Shared& shared, const QString& role, CommandState& state, const CommandContext& context) {
  const QVector<Part> parts = shared.catalog.parts(role);
  const Choices shown = build::partChoices(parts, state.text(kSearch), state.choice(kSystem), QString());
  const bool kept = std::any_of(shown.begin(), shown.end(),
                                [&state](const auto& option) { return option.first == state.choice(kPart); });
  if (!kept && !shown.isEmpty()) {
    state.setChoice(kPart, shown.first().first);
  }
  followPart(shared, state, context);
}

// --- The part picker (mitcad#418; app/COMMANDS.md, "Component picker")
//
// The parts a command takes as pictures, in a floating window of the main
// window: the Part tile (Connector's Connector; mitcad#427, the button
// beside the drop-down where a frontend has no tiles) opens it, a tile
// clicked there is chosen as the drop-down chooses it (the same key, so the
// preview follows at once), and it closes with the command unless pinned;
// a pinned picker that is open follows the next command that chooses
// parts. In this design reads `library_usage` (usedLibraryParts); the main
// window tells it when the design changed.

// The button beside the field that opens it.
const QString kButtonText = QStringLiteral("…");
QString buttonTip() {
  return QObject::tr("Opens the component picker: the components as pictures");
}

// The id and the picker's title of a role's command.
// Timber's pickers (mitcad#478): "timber" is the Timber command's, "sheet"
// Panel's on a member's face.
QString commandOf(const QString& role) {
  return role == QStringLiteral("profile")                                 ? QStringLiteral("build.profile")
         : role == QStringLiteral("panel") || role == QStringLiteral("sheet") ? QStringLiteral("build.panel")
         : role == QStringLiteral("timber")                                ? QStringLiteral("build.timber")
                                                                           : QStringLiteral("build.linear");
}
QString titleOf(const QString& role) {
  return role == QStringLiteral("profile")                                 ? QObject::tr("Profile")
         : role == QStringLiteral("panel") || role == QStringLiteral("sheet") ? QObject::tr("Panel")
         : role == QStringLiteral("timber")                                ? QObject::tr("Timber")
                                                                           : QObject::tr("Linear Component");
}
// What a placement goes on, in the panel's texts: a profile's side, a
// member's side (timber).
QString partWord(const QString& role) {
  return role == QStringLiteral("timber") ? QObject::tr("member") : QObject::tr("profile");
}

// The main window's picker, wired the first time it is met: its choice
// goes into the BUILD command it was asked for (DocumentHost::
// chooseInCommand). Without `create` only a picker that is there already.
PartPicker* partPicker(Shared& shared, bool create) {
  if (shared.window == nullptr || shared.host == nullptr) {
    return nullptr;
  }
  PartPicker* picker = nullptr;
  if (create) {
    picker = PartPicker::of(shared.window);
  } else {
    // The main window's own (PartPicker::of), also in a document frame.
    picker = shared.window->findChild<PartPicker*>(QString(), Qt::FindDirectChildrenOnly);
  }
  if (picker != nullptr && shared.picker.data() != picker) {
    shared.picker = picker;
    DocumentHost* host = shared.host;
    picker->setDesignParts([host] { return usedLibraryParts(host->model()); });
    // Libraries updated in the background at start-up (mitcad#576): an open
    // picker of a role lists the new versions. A closed one reads the
    // catalog when its command starts. `shared` lives as long as the
    // commands do, which outlive the picker (a child of the window).
    QObject::connect(&LibraryAutoUpdate::instance(), &LibraryAutoUpdate::updated, picker, [&shared, picker, host] {
      if (!picker->isVisible() || !picker->input().isEmpty() || picker->role().isEmpty()) {
        return;
      }
      host->whenIdle(picker, [&shared, picker, host] {
        const QString role = picker->role();
        if (!picker->isVisible() || role.isEmpty()) {
          return;
        }
        shared.catalog.refresh(role, host->model());
        picker->refreshParts(pickerParts(shared.catalog.parts(role)));
      });
    });
    QObject::connect(picker, &PartPicker::chosen, picker, [host, picker](const PickerPart& part, const QString& command) {
      if (!command.startsWith(QStringLiteral("build."))) {
        return; // another caller's
      }
      // The part, or another input it was asked for (a fastener, mitcad#497).
      const QString input = picker->input().isEmpty() ? kPart : picker->input();
      if (!host->chooseInCommand(command, input, part.key)) {
        qInfo().noquote() << QStringLiteral("BUILD picker: %1 not chosen, %2 does not run").arg(part.name, command);
      }
    });
  }
  return picker;
}

// The picker while it shows the parts of `command`, else null.
PartPicker* shownPicker(const Shared& shared, const QString& command) {
  PartPicker* picker = shared.picker.data();
  return picker != nullptr && picker->isVisible() && picker->command() == command ? picker : nullptr;
}

// An open, pinned picker: the command that starts takes it over.
PartPicker* pinnedPicker(Shared& shared) {
  PartPicker* picker = partPicker(shared, false);
  return picker != nullptr && picker->isVisible() && picker->isPinned() ? picker : nullptr;
}

// What a role's command asks the picker for: its catalog's parts (the
// design's sources and library_build_candidates of the role) with their
// keys, the part chosen and the panel's System. `command`: the command the
// choice goes into when the role has several (mitcad#520: Timber, Wall and
// Floor / Roof choose timber), else the role's own.
PickerRequest roleRequest(const Shared& shared, const QString& role, const CommandState& state,
                          const QString& command = QString()) {
  PickerRequest request;
  request.command = command.isEmpty() ? commandOf(role) : command;
  request.title = titleOf(role);
  request.parts = pickerParts(shared.catalog.parts(role));
  request.current = state.choice(kPart);
  request.system = state.choice(kSystem);
  request.role = role;
  return request;
}

// The part chosen (in the part picker, or live MCP's `part`) sets the
// hidden System (mitcad#427): the part's own system, unless it fits
// several; the picker opens filtered to it, also the next time.
void systemFromPart(Shared& shared, const QString& role, CommandState& state) {
  Part part;
  if (!chosenPart(shared, state, part)) {
    return;
  }
  const QString own = part.systemText();
  if (!own.isEmpty() && !own.contains(QLatin1Char(','))) {
    state.setChoice(kSystem, own);
  }
  shared.lastPart.insert(role, part.key);
  shared.lastSystem.insert(role, state.choice(kSystem));
  if (role == QStringLiteral("timber")) {
    shared.timber.part = part.key; // mitcad#485
  }
}

// The picker open for the command shows what its panel chose: the part
// and, with `system`, the system (set through live MCP's `system` or
// `search`; a part chosen in the picker leaves the picker's filter alone).
void syncPicker(const Shared& shared, const QString& role, const CommandState& state, bool system,
                const QString& command = QString()) {
  PartPicker* picker = shownPicker(shared, command.isEmpty() ? commandOf(role) : command);
  if (picker != nullptr && picker->input().isEmpty()) { // not a fastener's (mitcad#497)
    if (system) {
      picker->grid()->setSystem(state.choice(kSystem));
    }
    picker->setCurrent(state.choice(kPart));
  }
}

// The tile of the part chosen (mitcad#427): the library's picture of it,
// its name, and its supplier and part number (else its system) under it.
ChoiceTile partTile(Shared& shared, const CommandState& state) {
  Part part;
  if (!chosenPart(shared, state, part)) {
    return {QImage(), QObject::tr("No component"), QString()};
  }
  QString detail = part.connection ? part.description
                                   : QStringList{part.supplier, part.partNumber}.join(QLatin1Char(' ')).trimmed();
  if (detail.isEmpty()) {
    detail = part.connection ? part.supplier : part.systemText();
  }
  const QString title = part.config.isEmpty() ? part.name : QStringLiteral("%1 (%2)").arg(part.name, part.config);
  return {shared.thumbnail(part), title, detail};
}

// The role of a command's picker in a state: fixed, or Panel's, which
// lists sheets on a timber member's face (mitcad#478).
using RoleOf = std::function<QString(const CommandState&)>;

// `command`: the command the picker's choice goes into, when not the role's
// own (roleRequest).
QVector<InputDef> pickerInputs(const SharedPtr& shared, const RoleOf& roleOf, const QString& command = QString()) {
  // Search and System are not shown (mitcad#427: the part picker has
  // them); they stay as inputs for live MCP: Search chooses the first part
  // its words match, System the first part of that system.
  const auto hidden = [](const CommandState&) { return false; };
  return {
      textInput(kSearch, QObject::tr("Search"))
          .withVisible(hidden)
          .withTooltip(QObject::tr("Words of the component's name, size, system, slots, supplier or part number"))
          .withOnChange([shared, roleOf, command](CommandState& state, const CommandContext& context) {
            const QString role = roleOf(state);
            followFilter(*shared, role, state, context);
            syncPicker(*shared, role, state, true, command);
          }),
      choiceInput(kSystem, QObject::tr("System"), {}, QString())
          .withVisible(hidden)
          .withChoices([shared, roleOf](const CommandState& state) {
            return build::systemChoices(shared->catalog.parts(roleOf(state)));
          })
          .withOnChange([shared, roleOf, command](CommandState& state, const CommandContext& context) {
            const QString role = roleOf(state);
            followFilter(*shared, role, state, context);
            shared->lastSystem.insert(role, state.choice(kSystem));
            syncPicker(*shared, role, state, true, command);
          })
          .withTooltip(QObject::tr("The profile system: type, slot width and grid, so B8 30 is B-type slot 8 on a 30 "
                                   "mm grid")),
      // The part as a tile (mitcad#427): a click on it, or Enter or Space,
      // opens the part picker, whose choice sets it. Every part of the
      // role is a choice (live MCP's `part`).
      choiceInput(kPart, QObject::tr("Component"), {}, QString())
          .withChoices([shared, roleOf](const CommandState& state) {
            return build::partChoices(shared->catalog.parts(roleOf(state)), QString(), QString(), state.choice(kPart));
          })
          .withChoiceTile([shared](const CommandState& state) { return partTile(*shared, state); })
          .withOnChange([shared, roleOf, command](CommandState& state, const CommandContext& context) {
            const QString role = roleOf(state);
            followPart(*shared, state, context);
            systemFromPart(*shared, role, state);
            syncPicker(*shared, role, state, false, command);
          })
          .withButton(kButtonText, buttonTip(),
                      [shared, roleOf, command](const CommandState& state, const CommandContext&) {
                        if (PartPicker* picker = partPicker(*shared, true)) {
                          picker->ask(roleRequest(*shared, roleOf(state), state, command));
                        }
                      })
          .withTooltip(QObject::tr("The component chosen; a click (or Enter) opens the component picker")),
  };
}

QVector<InputDef> pickerInputs(const SharedPtr& shared, const QString& role, const QString& command = QString()) {
  return pickerInputs(shared, [role](const CommandState&) { return role; }, command);
}

// The command ended: its picker closes unless pinned.
std::function<void(bool)> pickerEnded(const SharedPtr& shared, const QString& command) {
  return [shared, command](bool) {
    if (PartPicker* picker = shared->picker.data()) {
      picker->commandEnded(command);
    }
  };
}

// --- Connections (mitcad#7472; app/command-notes/build-connections.md)
//
// Profile's and Profile Frame's Connection: how the profiles are joined
// where they meet, a tile that opens the part picker with the connections
// that fit there (build::Catalog::forJunction), and None. The connection
// chosen last is taken again where profiles of the same systems meet.

const QString kConnection = QStringLiteral("connection");
const QString kConnectionFlip = QStringLiteral("connection_flip");
const QString kConnectionMounted = QStringLiteral("connection_mounted");
const QString kBothEnds = QStringLiteral("both_ends");

bool connectionChosen(const CommandState& state) {
  const QString key = state.choice(kConnection);
  return !key.isEmpty() && key != build::kNoConnection;
}

// The connection chosen, when it goes where the profiles meet.
std::optional<Part> chosenConnection(Shared& shared, const CommandState& state, const QJsonObject& meets) {
  if (!connectionChosen(state) || meets.isEmpty()) {
    return std::nullopt;
  }
  const QVector<Part> parts = shared.catalog.forJunction(meets);
  const QString key = state.choice(kConnection);
  // A connector component read from the design has no row ("lib|id|").
  const bool anyRow = key.endsWith(QLatin1Char('|'));
  const auto found = std::find_if(parts.cbegin(), parts.cend(), [&key, anyRow](const Part& part) {
    return part.key == key || (anyRow && part.key.startsWith(key));
  });
  return found == parts.cend() ? std::nullopt : std::optional<Part>(*found);
}

// Where profiles of other systems meet than before, the connection chosen
// last there (None the first time).
void followConnection(const Shared& shared, CommandState& state, const QJsonObject& meets) {
  const QString systems = build::systemsOf(meets);
  const QString known = QStringLiteral("connection_systems");
  if (systems.isEmpty() || str(state.object(known), "systems") == systems) {
    return;
  }
  state.setObject(known, {{QStringLiteral("systems"), systems}});
  state.setChoice(kConnection, shared.lastConnection.value(systems, build::kNoConnection));
}

// A command's `connection` as the panel has it.
QJsonObject connectionFields(const CommandState& state, const Part& part, const QString& flip) {
  QJsonObject way = part.connectionRef();
  if (part.mountable && state.checked(kConnectionMounted)) {
    way.insert(QStringLiteral("mounted"), true);
  }
  if (part.flips && state.checked(flip)) {
    way.insert(QStringLiteral("flip"), true);
  }
  return way;
}

// build_place's connection fields; none without a connection that fits.
void addConnection(Shared& shared, const CommandState& state, const QJsonObject& meets, QJsonObject& fields) {
  if (const std::optional<Part> part = chosenConnection(shared, state, meets)) {
    fields.insert(kConnection, connectionFields(state, *part, kConnectionFlip));
    fields.insert(kBothEnds, state.checked(kBothEnds));
  }
}

// The picker's None: the profiles are not joined.
PickerPart noConnectionPart(const QString& description) {
  PickerPart none;
  none.key = build::kNoConnection;
  none.name = QObject::tr("None");
  none.description = description;
  none.preview = false;
  return none;
}

// What the picker and the panel say where nothing fits (mitcad#8172).
QString noConnectionFits() { return QObject::tr("No connection of the fetched libraries fits these profiles."); }
QString noConnectorFits() { return QObject::tr("No connector of the fetched libraries fits this junction."); }

// What the picker says when it has no component to list where the profiles
// meet: `nothing`, or the libraries' error, with which nobody knows what fits.
void sayWhenEmpty(Shared& shared, const QJsonObject& junction, const QString& nothing, PickerRequest& request) {
  QStringList notes;
  shared.catalog.forJunction(junction, &notes);
  request.nothing = nothing;
  // What waits for a newer MitCad is a note too, but then the picker lists it.
  request.problem = notes.value(0);
}

// Connection's and Connector's tiles where profiles meet: what fits, best
// first, then what would but for a library that needs a newer MitCad, greyed.
// What does not fit is left out (mitcad#8172).
QList<PickerPart> junctionParts(Shared& shared, const QJsonObject& junction) {
  return pickerParts(shared.catalog.forJunction(junction)) + waitingAtJunction(junction);
}

// The tile of the connection chosen, or None.
ChoiceTile connectionTile(Shared& shared, const CommandState& state, const QJsonObject& meets) {
  const std::optional<Part> part = chosenConnection(shared, state, meets);
  if (!part) {
    if (state.choice(kConnection).isEmpty()) {
      return {QImage(), QObject::tr("Different connections"), QObject::tr("The joints are not all joined the same way")};
    }
    QString why = connectionChosen(state) ? shared.catalog.refusal(meets, state.choice(kConnection)) : QString();
    if (QStringList notes; why.isEmpty() && !meets.isEmpty() && shared.catalog.forJunction(meets, &notes).isEmpty()) {
      why = notes.isEmpty() ? noConnectionFits() : notes.first();
    }
    return {QImage(), QObject::tr("None"), why.isEmpty() ? QObject::tr("The profiles are not joined") : why};
  }
  return {shared.thumbnail(*part), part->name,
          part->description.isEmpty() ? part->supplier : part->description};
}

Choices connectionChoices(Shared& shared, const QJsonObject& meets) {
  Choices choices{{build::kNoConnection, QStringLiteral("None")}};
  if (!meets.isEmpty()) {
    for (const Part& part : shared.catalog.forJunction(meets)) {
      choices.append({part.key, part.label()});
    }
  }
  return choices;
}

// What Connection asks the part picker for: None and the connections that fit.
PickerRequest connectionRequest(Shared& shared, const QString& command, const CommandState& state, const QJsonObject& meets) {
  PickerRequest request;
  request.command = command;
  request.title = QObject::tr("Connection");
  request.input = kConnection;
  request.current = chosenConnection(shared, state, meets) ? state.choice(kConnection) : build::kNoConnection;
  request.parts = {noConnectionPart(QObject::tr("The profiles are placed without a connection"))};
  request.parts += junctionParts(shared, meets);
  sayWhenEmpty(shared, meets, noConnectionFits(), request);
  return request;
}

// Connection and its options, shown while `meetsOf` says that profiles
// meet.
QVector<InputDef> connectionInputs(const SharedPtr& shared, const QString& command,
                                   const std::function<QJsonObject(const CommandState&)>& meetsOf) {
  const auto chosen = [shared, meetsOf](const CommandState& state) {
    return chosenConnection(*shared, state, meetsOf(state));
  };
  return {
      choiceInput(kConnection, QObject::tr("Connection"), {{build::kNoConnection, QStringLiteral("None")}},
                  build::kNoConnection)
          .withVisible([meetsOf](const CommandState& state) { return !meetsOf(state).isEmpty(); })
          .withChoices([shared, meetsOf](const CommandState& state) { return connectionChoices(*shared, meetsOf(state)); })
          .withChoiceTile([shared, meetsOf](const CommandState& state) {
            return connectionTile(*shared, state, meetsOf(state));
          })
          .withButton(kButtonText, buttonTip(),
                      [shared, command, meetsOf](const CommandState& state, const CommandContext&) {
                        if (PartPicker* picker = partPicker(*shared, true)) {
                          picker->ask(connectionRequest(*shared, command, state, meetsOf(state)));
                        }
                      })
          .withOnChange([shared, meetsOf](CommandState& state, const CommandContext&) {
            const QString systems = build::systemsOf(meetsOf(state));
            if (!systems.isEmpty()) {
              shared->lastConnection.insert(systems, state.choice(kConnection));
            }
            qInfo().noquote() << QStringLiteral("BUILD connection chosen for %1: %2")
                                     .arg(systems, state.choice(kConnection));
            if (PartPicker* picker = shared->picker.data();
                picker != nullptr && picker->isVisible() && picker->input() == kConnection) {
              picker->setCurrent(state.choice(kConnection));
            }
          })
          .withTooltip(QObject::tr("How the profiles are joined, with parts and holes; a click (or Enter) opens the picker")),
      checkInput(kConnectionFlip, QObject::tr("Flip Connection"), false)
          .withVisible([chosen](const CommandState& state) {
            const std::optional<Part> part = chosen(state);
            return part && part->flips;
          })
          .withTooltip(QObject::tr("Puts the hole across the profile on its other side")),
      checkInput(kConnectionMounted, QObject::tr("Delivered Mounted"), false)
          .withVisible([chosen](const CommandState& state) {
            const std::optional<Part> part = chosen(state);
            return part && part->mountable;
          })
          .withTooltip(QObject::tr("On: the supplier mounts the connector in the profile, and the cut list gives the "
                                   "code for it")),
  };
}

// The part the picker shows first within a system (mitcad#452): its first
// favourite, as the picker lists the starred parts first (pickerOrder, in
// the catalog's order), else its first part; a system none of the parts
// fits leaves them all. A part made for no system fits any, as in the
// picker's filter.
QString pickerFirst(const QVector<Part>& parts, const QString& system) {
  QVector<const Part*> shown;
  QList<OrderedPart> order;
  for (const Part& part : parts) {
    const QStringList systems = part.systemText().split(QStringLiteral(", "), Qt::SkipEmptyParts);
    if (system.isEmpty() || systems.isEmpty() || systems.contains(system)) {
      shown.append(&part);
      order.append({part.library, part.component, QString(), part.config, part.defaultRow});
    }
  }
  if (shown.isEmpty()) {
    return system.isEmpty() ? QString() : pickerFirst(parts, QString());
  }
  const QList<int> ordered = pickerOrder(order, false);
  return shown.at(ordered.isEmpty() ? 0 : ordered.first())->key;
}

// The part of the role the design placed last (build_parts lists them in
// the order they were made), as the catalog's key of its source; empty
// when the design has none of the role. `any`: whether it has one at all.
QString placedLast(const Shared& shared, const QString& role, bool& any) {
  const QVector<BuildPart> placed = shared.designParts();
  const QVector<Part> parts = shared.catalog.parts(role);
  any = false;
  // Timber's pickers (mitcad#478): members are profiles, sheets panels.
  const bool timber = role == QStringLiteral("timber");
  const QString partRole = timber ? QStringLiteral("profile") : role == QStringLiteral("sheet") ? QStringLiteral("panel") : role;
  for (auto it = placed.crbegin(); it != placed.crend(); ++it) {
    if (it->role != partRole || (partRole == QStringLiteral("profile") && it->isTimber() != timber)) {
      continue;
    }
    any = true;
    for (const Part& part : parts) {
      if (!part.source.isEmpty() && part.source == it->source && part.config == it->config) {
        return part.key;
      }
    }
  }
  return {};
}

// The Timber tool's first part (mitcad#485): the first dimensioned timber
// (`material.finish`) 48 x 98 in section; empty when the catalog has none.
QString dimensioned48x98(const QVector<Part>& parts) {
  for (const Part& part : parts) {
    const double thin = std::min(part.sectionWidth(), part.sectionHeight());
    const double wide = std::max(part.sectionWidth(), part.sectionHeight());
    if (part.isTimber() && std::abs(thin - 48.0) < 0.5 && std::abs(wide - 98.0) < 0.5 &&
        part.build.value(QStringLiteral("material")).toObject().value(QStringLiteral("finish")).toString() ==
            QStringLiteral("dimensioned")) {
      return part.key;
    }
  }
  return {};
}

// The picker's parts read again; the part chosen in the panel stays. Else
// (mitcad#452) a design with parts of the role starts with the one chosen
// or placed last in it, and a design without them (a new one) with the
// picker's first part: its first favourite within the system it opens
// with, else its first part. A part of another design does not carry over.
void startPicker(Shared& shared, const QString& role, CommandState& state, const CommandContext& context) {
  shared.catalog.refresh(role, context);
  shared.refreshDesign(context);
  const QString design = shared.host != nullptr ? shared.host->designId() : QString();
  if (design != shared.design) {
    shared.design = design;
    shared.lastPart.clear();
  }
  const QVector<Part> parts = shared.catalog.parts(role);
  // The part picker opens filtered to the system chosen last (mitcad#427).
  if (state.choice(kSystem).isEmpty()) {
    state.setChoice(kSystem, shared.lastSystem.value(role));
  }
  Part known;
  if (!state.choice(kPart).isEmpty() && shared.catalog.find(state.choice(kPart), known)) {
    followPart(shared, state, context);
    return;
  }
  // The Timber tool starts with the part chosen last in it, in any design
  // (mitcad#485).
  const bool timber = role == QStringLiteral("timber");
  if (timber && !shared.timber.part.isEmpty() && shared.catalog.find(shared.timber.part, known)) {
    state.setChoice(kPart, known.key);
    qInfo().noquote() << QStringLiteral("BUILD %1 starts with %2/%3: chosen last in the tool")
                             .arg(role, known.library, known.component);
    followPart(shared, state, context);
    return;
  }
  bool inDesign = false;
  QString chosen = placedLast(shared, role, inDesign);
  QString why = QStringLiteral("placed last in this design");
  const QString last = shared.lastPart.value(role);
  if (inDesign && !last.isEmpty() && shared.catalog.find(last, known)) {
    chosen = last;
    why = QStringLiteral("chosen last in this design");
  } else if (chosen.isEmpty() && timber && !dimensioned48x98(parts).isEmpty()) {
    // The Timber tool's first time (mitcad#485).
    chosen = dimensioned48x98(parts);
    why = QStringLiteral("the first time's dimensioned 48x98");
  } else if (chosen.isEmpty()) {
    chosen = pickerFirst(parts, state.choice(kSystem));
    const bool starred = shared.catalog.find(chosen, known) &&
                         PartFavourites::instance().starred(known.library, known.component, known.config, known.defaultRow);
    why = starred ? QStringLiteral("the first favourite") : QStringLiteral("the picker's first part");
  }
  if (!chosen.isEmpty()) {
    state.setChoice(kPart, chosen);
    if (shared.catalog.find(chosen, known)) {
      qInfo().noquote() << QStringLiteral("BUILD %1 starts with %2/%3: %4").arg(role, known.library, known.component, why);
    }
  }
  followPart(shared, state, context);
}

// Why the picker is empty.
QString noPartsText(const Shared& shared, const QString& role) {
  const QString problem = shared.catalog.problem(role);
  QString text = QObject::tr("No %1 components: add MitCad's component library in Tools › Libraries and fetch it "
                             "(or Update in Insert from Library).")
                     .arg(titleOf(role));
  if (!problem.isEmpty()) {
    text += QLatin1Char(' ') + problem;
  }
  return text;
}

// Profile's: the region still to pick while Custom Sketch Profile is on
// (mitcad#5762), else noPartsText().
QString noPartsText(const Shared& shared, const QString& role, const CommandState& state) {
  return state.checked(kSketchSection) ? sectionAskText() : noPartsText(shared, role);
}

// --- Placing a part (Profile, Linear Component)
//
// The panel grows as the placement needs it (mitcad#394): at first the
// part, its length and, for a ground placement, its direction (X, Y, Z);
// an end pick adds the corner's direction and the mitre, a side pick the
// offset, a pick on another part rotate and flip; once the design has a
// part to go on, Placement shows as four icon buttons (mitcad#427: no More).
// Only what the placement can use highlights: in a ground placement
// (the design has no part to go on, or Placement "On a plane") planes,
// points and faces that are no BUILD part's, with the origin's planes
// shown and Enter placing the part at the origin (a plane clicked then
// waits for the click that says where on it, mitcad#1196: kOnPlane); else
// only the faces of the parts it goes on, construction geometry hidden. The parts go into
// the BUILD host (the `build_host` query), shown as "Adds to".

// Placement's icon buttons (mitcad#427), their labels the tooltips.
const Choices kPlaces = {{QStringLiteral("auto"), QStringLiteral("Automatic: where the click is")},
                         {QStringLiteral("side"), QStringLiteral("On a profile's side")},
                         {QStringLiteral("end"), QStringLiteral("On a profile's end")},
                         {QStringLiteral("plane"), QStringLiteral("On a plane (as the first part)")},
                         {QStringLiteral("parallel"), QStringLiteral("Parallel: along a profile, long faces in contact")}};
// The labels above explain the icons; the names they go by in a drop-down list
// (InputDef::choiceListNames, mitcad#7660).
const QHash<QString, QString> kPlaceNames = {
    {QStringLiteral("auto"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Automatic"))},
    {QStringLiteral("plane"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "On a plane"))},
    {QStringLiteral("parallel"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Parallel"))}};
const QHash<QString, QString> kPlaceIcons = {{QStringLiteral("auto"), QStringLiteral("build-place-auto")},
                                             {QStringLiteral("side"), QStringLiteral("build-place-side")},
                                             {QStringLiteral("end"), QStringLiteral("build-place-end")},
                                             {QStringLiteral("plane"), QStringLiteral("build-place-plane")},
                                             {QStringLiteral("parallel"), QStringLiteral("build-place-parallel")}};
// Parallel (mitcad#2201; Profile only): along the profile picked, a long
// face on the side picked; Across centres it on the side or puts it on the
// slot nearest the click; its Length matches the target's or is typed.
const QString kParallel = QStringLiteral("parallel");
const QString kAcross = QStringLiteral("across");
const Choices kAcrosses = {{QStringLiteral("middle"), QStringLiteral("Centered on the side")},
                           {QStringLiteral("slot"), QStringLiteral("On the slot nearest the click")}};
const QString kMatch = QStringLiteral("match");
const Choices kParallelFroms = {{QStringLiteral("a"), QStringLiteral("End A")},
                                {QStringLiteral("b"), QStringLiteral("End B")},
                                {QStringLiteral("middle"), QStringLiteral("Middle")}};
// A ground placement's axis (at.direction): +X, +Y, +Z, -X, -Y or -Z of
// the host, or a picked face's outward normal (mitcad#2000: no
// at.direction; offered while a face is picked, and chosen by the pick).
const QString kFaceNormal = QStringLiteral("normal");
const Choices kAxes = {{kFaceNormal, QStringLiteral("Face normal: out of the picked face")},
                       {QStringLiteral("x"), QStringLiteral("Along X")},
                       {QStringLiteral("y"), QStringLiteral("Along Y")},
                       {QStringLiteral("z"), QStringLiteral("Along Z (standing)")},
                       {QStringLiteral("-x"), QStringLiteral("Along -X")},
                       {QStringLiteral("-y"), QStringLiteral("Along -Y")},
                       {QStringLiteral("-z"), QStringLiteral("Along -Z (hanging)")}};
// (InputDef::choiceListNames, as kPlaceNames.)
const QHash<QString, QString> kAxisNames = {
    {kFaceNormal, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Face normal"))}};
const QHash<QString, QString> kAxisIcons = {{kFaceNormal, QStringLiteral("build-axis-normal")},
                                            {QStringLiteral("x"), QStringLiteral("build-axis-x")},
                                            {QStringLiteral("y"), QStringLiteral("build-axis-y")},
                                            {QStringLiteral("z"), QStringLiteral("build-axis-z")},
                                            {QStringLiteral("-x"), QStringLiteral("build-axis-minus-x")},
                                            {QStringLiteral("-y"), QStringLiteral("build-axis-minus-y")},
                                            {QStringLiteral("-z"), QStringLiteral("build-axis-minus-z")}};
// An end placement's axis (at.direction, mitcad#417): Auto (the click's
// zone of the end face decides), Straight, or one of the four turns square
// to the part it meets (`end.turns` of the preview, "turn0".."turn3").
const QString kAuto = QStringLiteral("auto");
const QString kStraight = QStringLiteral("straight");
const QString kTurn = QStringLiteral("turn");
// What a side placement's offset is measured from (at.from).
const Choices kFroms = {{QStringLiteral("a"), QStringLiteral("End A")},
                        {QStringLiteral("b"), QStringLiteral("End B")},
                        {QStringLiteral("middle"), QStringLiteral("Middle")}};
// A part on a profile's side may also be centred in the free stretch
// between the profiles standing on it (mitcad#1401); a wall's From has
// only kFroms.
const Choices kSideFroms = {{QStringLiteral("a"), QStringLiteral("End A")},
                            {QStringLiteral("b"), QStringLiteral("End B")},
                            {QStringLiteral("middle"), QStringLiteral("Middle")},
                            {QStringLiteral("gap"), QStringLiteral("Middle of Gap")}};
const Choices kEnds = {{QStringLiteral("a"), QStringLiteral("End A")}, {QStringLiteral("b"), QStringLiteral("End B")}};
// State kept besides the inputs (mitcad#417): whether the side's Offset
// and From were typed (sent as at.offset and at.from; a click leaves them
// to the click), what the preview said of the end picked last (its zone,
// direction, turns and mitre), and the side or end face under the mouse.
const QString kOffsetTyped = QStringLiteral("offset_typed");
// On a plane or a face (mitcad#2046): off it along its normal, and turned
// about the component's axis by any angle.
const QString kGroundOffset = QStringLiteral("ground_offset");
const QString kGroundRotate = QStringLiteral("ground_rotate");
const QString kEndPick = QStringLiteral("end_pick");
// The face a click would pick: the hover shows only that (mitcad#489,
// mitcad#508).
const QString kHoverPick = QStringLiteral("hover_pick");
// Whether the panel placed something since it opened (mitcad#513): then a
// place that would go to a default (a ground placement at the origin, a
// frame from the origin along Direction) waits for a click instead, and
// nothing is previewed there on top of what was just placed.
const QString kPlacedOne = QStringLiteral("placed_one");
const QString kTyped = QStringLiteral("typed");
// To a face picked anywhere, plus an offset (mitcad#1630): the face in
// kLengthFace, the offset in kLengthOffset.
const QString kToFace = QStringLiteral("to_face");
const QString kLengthFace = QStringLiteral("length_face");
const QString kLengthOffset = QStringLiteral("length_offset");
const Choices kLengthModes = {{QStringLiteral("face"), QStringLiteral("Auto: to the face")},
                              {QStringLiteral("centre"), QStringLiteral("Auto: to the center")},
                              {QStringLiteral("through"), QStringLiteral("Auto: through")},
                              {kTyped, QStringLiteral("Typed length")},
                              {kToFace, QStringLiteral("Auto: to a face")}};
// The length mode's icon buttons (mitcad#427), their labels the tooltips;
// kLengthModes names the bound length in the inspection.
const Choices kLengthButtons = {{QStringLiteral("face"), QStringLiteral("Auto: to the face it meets")},
                                {QStringLiteral("centre"), QStringLiteral("Auto: to its center")},
                                {QStringLiteral("through"), QStringLiteral("Auto: through it")},
                                {kTyped, QStringLiteral("Typed length")},
                                {kToFace, QStringLiteral("Auto: to a face you pick, plus an offset")},
                                {kMatch, QStringLiteral("Match target: as long as the profile it lies along")}};
// (InputDef::choiceListNames, as kPlaceNames.)
const QHash<QString, QString> kLengthNames = {
    {QStringLiteral("face"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Auto: to the face"))},
    {QStringLiteral("centre"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Auto: to its center"))},
    {QStringLiteral("through"), QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Auto: through it"))},
    {kToFace, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Auto: to a picked face"))},
    {kMatch, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Match target"))}};
const QHash<QString, QString> kLengthIcons = {{QStringLiteral("face"), QStringLiteral("build-length-face")},
                                              {QStringLiteral("centre"), QStringLiteral("build-length-centre")},
                                              {QStringLiteral("through"), QStringLiteral("build-length-through")},
                                              {kTyped, QStringLiteral("build-length-typed")},
                                              {kToFace, QStringLiteral("build-length-to-face")},
                                              {kMatch, QStringLiteral("build-length-match")}};
const QStringList kAutoModes = {QStringLiteral("face"), QStringLiteral("centre"), QStringLiteral("through")};
// Auto: the model's default (mitcad#427: none on a square corner, as the
// panel's turns are; shared on a corner at another angle at offset 0),
// its label saying which.
const Choices kMitres = {{QStringLiteral("auto"), QStringLiteral("Auto")},
                         {QStringLiteral("none"), QStringLiteral("None")},
                         {QStringLiteral("shared"), QStringLiteral("Shared: both on the bisector")},
                         {QStringLiteral("new"), QStringLiteral("Cut the new component")},
                         {QStringLiteral("existing"), QStringLiteral("Cut the existing component")}};
const Choices kRotations = {{QStringLiteral("0"), QStringLiteral("0°")},
                            {QStringLiteral("90"), QStringLiteral("90°")},
                            {QStringLiteral("180"), QStringLiteral("180°")},
                            {QStringLiteral("270"), QStringLiteral("270°")}};
// The axis of the profile an end's cut turns about, as the Cut List's end
// columns write it (mitcad#7793).
const Choices kTilts = {{QStringLiteral("x"), QStringLiteral("+X")},
                        {QStringLiteral("-x"), QStringLiteral("-X")},
                        {QStringLiteral("y"), QStringLiteral("+Y")},
                        {QStringLiteral("-y"), QStringLiteral("-Y")}};
const QString kAt = QStringLiteral("at");

// How a placement goes now: on the ground (a plane, a face, a point or the
// origin), waiting for a pick on a part, on a part's side or end, or along
// a profile in parallel (mitcad#2201).
enum class Against { Ground, Pick, Side, End, Parallel };

bool isEndFace(const SelectionItem& item) {
  return item.name.endsWith(QStringLiteral(":end_a")) || item.name.endsWith(QStringLiteral(":end_b"));
}

Against against(const Shared& shared, const QString& role, const CommandState& state) {
  const QString place = state.choice(QStringLiteral("place"));
  if (place == QStringLiteral("plane") || (place != QStringLiteral("side") && place != QStringLiteral("end") &&
                                            place != kParallel && !shared.hasTargets(role))) {
    return Against::Ground;
  }
  const Selection& items = state.items(kAt);
  const std::optional<BuildPart> part = items.isEmpty() ? std::nullopt : shared.partAt(items.first().occurrence);
  if (!part) {
    return Against::Pick;
  }
  if (place == kParallel) {
    return Against::Parallel;
  }
  if (place == QStringLiteral("side")) {
    return Against::Side;
  }
  if (place == QStringLiteral("end")) {
    return Against::End;
  }
  return isEndFace(items.first()) ? Against::End : Against::Side;
}

// A face picked for a ground placement (mitcad#2000): Direction offers
// Face normal, and Rotate turns the part on it.
bool groundFace(const Shared& shared, const QString& role, const CommandState& state) {
  const Selection& items = state.items(kAt);
  return !items.isEmpty() && items.first().kind == SelectKind::Face &&
         against(shared, role, state) == Against::Ground;
}

// A plane or a face picked for a ground placement (mitcad#2046): Offset
// moves the part off it along its normal, Rotate turns it by any angle.
bool groundPlaced(const Shared& shared, const QString& role, const CommandState& state) {
  const Selection& items = state.items(kAt);
  return !items.isEmpty() && (items.first().kind == SelectKind::Face || items.first().kind == SelectKind::Plane) &&
         against(shared, role, state) == Against::Ground;
}

// A planar face there: the part goes to its centre of area, its sides
// along its longest straight edge (the model's, without at.point).
bool snapsToFaceCentre(const Shared& shared, const QString& role, const CommandState& state) {
  return groundFace(shared, role, state) && state.items(kAt).first().geometry == QStringLiteral("plane");
}

// The first part on a chosen plane (mitcad#1196; Profile and Linear
// Component): in a ground placement a click on an origin or construction
// plane (its icon in the view or its browser row) chooses the plane, and
// the pick waits for the point: the preview follows the mouse on that
// plane wherever it is in the view (the pointer's ray against the plane,
// CommandDef::cursorPlane), the next click places the part there, Enter
// at the plane's origin, Esc takes the plane out again. Nothing else
// takes a click meanwhile, no other plane and no face. Kept while the
// point is awaited: {item (the plane's describe()), origin, normal, x}, the
// plane in the design. A face keeps its one click.
const QString kOnPlane = QStringLiteral("on_plane");
const QString kAtPick = QStringLiteral("at_pick");

bool awaitsPoint(const CommandState& state) {
  const Selection& items = state.items(kAt);
  return !items.isEmpty() && items.first().kind == SelectKind::Plane &&
         str(state.object(kOnPlane), "item") == items.first().logDescription();
}

// The chosen plane while its point is awaited.
std::optional<gp_Ax3> awaitedPlane(const CommandState& state) {
  if (!awaitsPoint(state)) {
    return std::nullopt;
  }
  const QJsonObject plane = state.object(kOnPlane);
  const std::optional<gp_Pnt> origin = pointFrom(plane.value(QStringLiteral("origin")));
  const QJsonArray normal = plane.value(QStringLiteral("normal")).toArray();
  const QJsonArray x = plane.value(QStringLiteral("x")).toArray();
  if (!origin || normal.size() < 3 || x.size() < 3) {
    return std::nullopt;
  }
  const gp_Vec n(normal[0].toDouble(), normal[1].toDouble(), normal[2].toDouble());
  const gp_Vec along(x[0].toDouble(), x[1].toDouble(), x[2].toDouble());
  if (n.Magnitude() < 1e-12 || along.Magnitude() < 1e-12 || n.Crossed(along).Magnitude() < 1e-12) {
    return std::nullopt;
  }
  return gp_Ax3(*origin, gp_Dir(n), gp_Dir(along));
}

// A point in tenths of a millimetre, no negative zero, as the inspection
// logs end A.
QString tenthsText(const gp_Pnt& point) {
  const auto tenths = [](double v) { return QString::number(std::round(v * 10.0) / 10.0 + 0.0, 'f', 1); };
  return QStringLiteral("%1, %2, %3").arg(tenths(point.X()), tenths(point.Y()), tenths(point.Z()));
}

// A plane clicked in a ground placement: chosen, its frame kept, its pick
// without a point (the plane's origin until the mouse or a click says
// where). A plane the model cannot tell the frame of stays a pick at the
// click, as before.
void choosePlane(const SelectionItem& item, CommandState& state, const CommandContext& context) {
  const std::optional<gp_Ax3> plane = build::planeOf(item, context);
  if (!plane) {
    state.setObject(kOnPlane, {});
    return;
  }
  const gp_Dir& normal = plane->Direction();
  const gp_Dir& x = plane->XDirection();
  state.setObject(kOnPlane, QJsonObject{{QStringLiteral("item"), item.logDescription()},
                                        {QStringLiteral("origin"), build::pointJson(plane->Location())},
                                        {QStringLiteral("normal"), QJsonArray{normal.X(), normal.Y(), normal.Z()}},
                                        {QStringLiteral("x"), QJsonArray{x.X(), x.Y(), x.Z()}}});
  state.setObject(kAtPick, QJsonObject{{QStringLiteral("item"), item.logDescription()}});
  qInfo().noquote() << QStringLiteral("BUILD plane chosen: %1; the next click places on it, Enter at its origin")
                           .arg(item.logDescription());
}

// The mouse on the chosen plane (none: off the view): the preview there,
// else at the plane's origin, where Enter places it. True when it moved.
bool followOnPlane(const std::optional<gp_Pnt>& point, CommandState& state) {
  if (!awaitsPoint(state)) {
    return false;
  }
  const QString item = state.items(kAt).first().logDescription();
  const QJsonObject pick = state.object(kAtPick);
  const std::optional<gp_Pnt> was = pointFrom(pick.value(QStringLiteral("point")));
  if (point ? (was && was->Distance(*point) < 1e-6) : !was) {
    return false;
  }
  QJsonObject now{{QStringLiteral("item"), item}};
  if (point) {
    now.insert(QStringLiteral("point"), build::pointJson(*point));
  }
  // Logged when the preview starts to follow and when it goes back to the
  // origin, not on every move.
  if (!was || !point) {
    qInfo().noquote() << (point ? QStringLiteral("BUILD on %1: the preview follows the mouse").arg(item)
                                : QStringLiteral("BUILD on %1: the mouse off the view, the preview at its origin").arg(item));
  }
  state.setObject(kAtPick, now);
  return true;
}

// The click that says where on the chosen plane: the part goes there.
bool placeOnPlane(const gp_Pnt& point, CommandState& state) {
  if (!awaitsPoint(state)) {
    return false;
  }
  const QString item = state.items(kAt).first().logDescription();
  state.setObject(kAtPick, QJsonObject{{QStringLiteral("item"), item}, {QStringLiteral("point"), build::pointJson(point)}});
  state.setObject(kOnPlane, {});
  qInfo().noquote() << QStringLiteral("BUILD plane click: %1 at %2").arg(item, tenthsText(point));
  return true;
}

// What the pick input takes now (InputDef::withPickRule).
SelectFilter pickKinds(const Shared& shared, const QString& role, const CommandState& state) {
  if (against(shared, role, state) == Against::Ground) {
    return SelectKind::Face | SelectKind::Plane | SelectKind::Point | SelectKind::Vertex;
  }
  return SelectKind::Face;
}

bool pickTakes(const Shared& shared, const QString& role, const SelectionItem& item, const CommandState& state) {
  if (awaitsPoint(state)) {
    return false; // the click goes to the chosen plane (mitcad#1196)
  }
  const std::optional<BuildPart> part = shared.partAt(item.occurrence);
  if (against(shared, role, state) == Against::Ground) {
    return !part; // planes, points and faces of other components
  }
  return item.kind == SelectKind::Face && part && Shared::targets(role, part->role);
}

// What `build_place` (and its preview) gets from the panel, the auto
// length's target found.
struct Placement {
  QJsonObject fields;
  QString problem;
  QJsonObject target;     // what the auto length runs to, or empty
  QString lengthNote;     // how the length was chosen, for the panel
  Against how = Against::Ground;
  bool toFace = false; // the length to a picked face (mitcad#1630)
  // The problem only says which pick comes next (mitcad#2819): a hint in
  // the panel, not a failure.
  bool asks = false;

  // Whether the length is bound: an auto length's target, or a face.
  bool bound() const { return toFace || !target.isEmpty(); }
};

QString angleValue(const QString& degrees) { return degrees + QStringLiteral(" deg"); }

QJsonArray axisVector(const QString& axis) {
  const double sign = axis.startsWith(QLatin1Char('-')) ? -1.0 : 1.0;
  const QChar letter = axis.isEmpty() ? QLatin1Char('z') : axis.at(axis.size() - 1);
  return QJsonArray{letter == QLatin1Char('x') ? sign : 0.0, letter == QLatin1Char('y') ? sign : 0.0,
                    letter == QLatin1Char('z') ? sign : 0.0};
}

// --- An end's directions (mitcad#417)

double dotOf(const QJsonArray& a, const QJsonArray& b) {
  if (a.size() < 3 || b.size() < 3) {
    return 0.0;
  }
  return a[0].toDouble() * b[0].toDouble() + a[1].toDouble() * b[1].toDouble() + a[2].toDouble() * b[2].toDouble();
}

// The host axis a direction runs along ("+X", "-Y"), else empty.
QString axisName(const QJsonArray& direction) {
  if (direction.size() < 3) {
    return QString();
  }
  const QString letters = QStringLiteral("XYZ");
  for (int i = 0; i < 3; ++i) {
    const double component = direction[i].toDouble();
    if (std::abs(std::abs(component) - 1.0) < 1e-6) {
      return QString(component > 0.0 ? QLatin1Char('+') : QLatin1Char('-')) + letters.at(i);
    }
  }
  return QString();
}

// A turn of an end by the host axis it runs along, else "Side 1".."Side 4".
QString turnName(const QJsonArray& turns, int index) {
  const QString axis = axisName(turns.at(index).toArray());
  return axis.isEmpty() ? QObject::tr("Side %1").arg(index + 1) : axis;
}

// Straight on from an end: the end frame's z, square to its x and y (the
// first two turns), as the preview gives it.
QJsonArray straightOf(const QJsonObject& end) {
  const QJsonArray turns = end.value(QStringLiteral("turns")).toArray();
  if (turns.size() < 2) {
    return str(end, "zone") == kStraight ? end.value(QStringLiteral("direction")).toArray() : QJsonArray();
  }
  const QJsonArray x = turns.at(0).toArray();
  const QJsonArray y = turns.at(1).toArray();
  if (x.size() < 3 || y.size() < 3) {
    return QJsonArray();
  }
  const gp_Vec z = gp_Vec(x[0].toDouble(), x[1].toDouble(), x[2].toDouble())
                       .Crossed(gp_Vec(y[0].toDouble(), y[1].toDouble(), y[2].toDouble()));
  if (z.Magnitude() < 1e-12) {
    return QJsonArray();
  }
  const gp_Vec unit = z.Normalized();
  return QJsonArray{unit.X(), unit.Y(), unit.Z()};
}

// A direction of an end by name: the turn it is, else the axis it runs
// along, else "straight on".
QString directionText(const QJsonArray& direction, const QJsonArray& turns) {
  for (int i = 0; i < turns.size(); ++i) {
    if (dotOf(direction, turns.at(i).toArray()) > 1.0 - 1e-6) {
      return turnName(turns, i);
    }
  }
  const QString axis = axisName(direction);
  return axis.isEmpty() ? QObject::tr("straight on") : axis;
}

// What the preview said of the end picked now (kept by the click), or
// empty when the pick is another one.
QJsonObject endPick(const CommandState& state) {
  const QJsonObject end = state.object(kEndPick);
  const Selection& items = state.items(kAt);
  if (end.isEmpty() || items.isEmpty() || str(end, "item") != items.first().logDescription() ||
      str(end, "occurrence") != items.first().occurrence) {
    return {};
  }
  return end;
}

// Whether the end placement turns the new part (a corner): a turn chosen,
// or Auto with the click in the band along an edge.
bool turnsCorner(const CommandState& state) {
  const QString direction = state.choice(QStringLiteral("direction"));
  if (direction.startsWith(kTurn)) {
    return true;
  }
  if (direction == kStraight) {
    return false;
  }
  return str(endPick(state), "zone") == QStringLiteral("edge");
}

Choices directionChoices(const CommandState& state) {
  const QJsonObject end = endPick(state);
  const QJsonArray turns = end.value(QStringLiteral("turns")).toArray();
  QString clicked;
  if (!end.isEmpty()) {
    clicked = str(end, "zone") == QStringLiteral("edge")
                  ? directionText(end.value(QStringLiteral("direction")).toArray(), turns)
                  : QObject::tr("straight");
  }
  Choices choices{{kAuto, clicked.isEmpty() ? QObject::tr("Auto: by the click")
                                            : QObject::tr("Auto: by the click (%1)").arg(clicked)},
                  {kStraight, QStringLiteral("Straight")}};
  for (int i = 0; i < turns.size() && i < 4; ++i) {
    choices.append({kTurn + QString::number(i), turnName(turns, i)});
  }
  return choices;
}

// The mitre Auto takes: what the click's preview said while Direction and
// the corner's offset are as then, else none: the panel's turns are square
// to the part they meet, and a square corner lies on the end face without
// a mitre (mitcad#427; only a corner at another angle is shared).
QString autoMitre(const CommandState& state) {
  const bool offset = cmd::nonZero(state, QStringLiteral("corner_offset"));
  const QJsonObject end = endPick(state);
  const QString clicked = end.value(QStringLiteral("mitre")).toObject().value(QStringLiteral("cut")).toString();
  if (!clicked.isEmpty() && state.choice(QStringLiteral("direction")) == kAuto && !offset) {
    return clicked;
  }
  return QStringLiteral("none");
}

Choices mitreChoices(const CommandState& state) {
  const bool offset = turnsCorner(state) && cmd::nonZero(state, QStringLiteral("corner_offset"));
  Choices choices;
  for (const auto& option : kMitres) {
    if (option.first == kAuto) {
      choices.append({kAuto, QObject::tr("Auto (%1)").arg(autoMitre(state))});
    } else if (option.first != QStringLiteral("shared") || !offset) {
      // A shared mitre meets only at offset 0.
      choices.append(option);
    }
  }
  return choices;
}

// The auto length: the face the ray from the new end meets, as the preview
// of the fields without a length names it (reference/build.md, `build_preview`'s
// `length.target`); the fields' length binds to it in `mode`. An empty
// target when nothing is in the way (the fields as they were); false with
// the problem when the preview is refused. Profile's and Timber's.
bool bindAutoLength(QJsonObject& fields, const QString& mode, const CommandContext& context, QJsonObject& target,
                    QString& problem) {
  QJsonObject probe = fields;
  probe.remove(QStringLiteral("length"));
  probe.insert(QStringLiteral("query"), QStringLiteral("build_preview"));
  QJsonObject first;
  try {
    first = context.queryObject(probe);
  } catch (const std::exception& error) {
    problem = errorText(error);
    return false;
  }
  target = first.value(QStringLiteral("length")).toObject().value(QStringLiteral("target")).toObject();
  if (!target.isEmpty()) {
    fields.insert(QStringLiteral("length"), QJsonObject{{QStringLiteral("bind"), target},
                                                        {QStringLiteral("mode"), mode},
                                                        {QStringLiteral("add"), 0}});
  }
  return true;
}

using build::faceTargetOf;

// How a length to a face reads in the panel (mitcad#1630): "bound, to the
// face of Part3", "bound, to a plane", with its offset when it has one.
QString toFaceNote(const SelectionItem& item, const QString& offset, const CommandContext& context) {
  QString note;
  if (item.kind == SelectKind::Plane) {
    note = QObject::tr("bound, to a plane");
  } else if (const std::optional<BuildPart> part = build::partOf(item, context)) {
    note = QObject::tr("bound, to the face of %1").arg(part->shownName());
  } else {
    note = QObject::tr("bound, to a face");
  }
  const QString trimmed = offset.trimmed();
  if (!trimmed.isEmpty() && trimmed != QStringLiteral("0") && trimmed != QStringLiteral("0 mm")) {
    note += QObject::tr(", offset %1").arg(trimmed);
  }
  return note;
}

// The panel's fields; with an auto length the preview names its target
// first (reference/build.md, `build_preview`'s `length.target`), and the length
// binds to it.
Placement placement(const Shared& shared, const QString& role, const CommandState& state,
                    const CommandContext& context, const Part& part, bool profile) {
  Placement result;
  result.how = against(shared, role, state);
  if (result.how == Against::Pick) {
    result.problem = QObject::tr("Click a %1's side or end.").arg(partWord(role));
    result.asks = true;
    return result;
  }
  // After Place (mitcad#513): the next one on the ground waits for a click,
  // not previewed at the origin on top of the one placed there.
  if (result.how == Against::Ground && state.items(kAt).isEmpty() && state.checked(kPlacedOne)) {
    result.problem = QObject::tr("Click a plane or a face where the next one goes.");
    result.asks = true;
    return result;
  }
  QJsonObject fields{{QStringLiteral("part"), part.ref()}};
  std::optional<QJsonObject> at = QJsonObject();
  if (!state.items(kAt).isEmpty()) {
    at = build::atOf(kAt, state, context, result.problem);
    if (!at) {
      return result;
    }
  }
  const QString place = state.choice(QStringLiteral("place"));
  // The click's least snap distance on the screen (mitcad#417).
  if (const std::optional<double> snap = build::pickSnap(kAt, state)) {
    at->insert(QStringLiteral("snap"), *snap);
  }
  if (result.how == Against::Ground) {
    // On the picked plane, face or point, else (Enter) at the origin,
    // along +X, +Y, +Z, -X, -Y or -Z, or a face's outward normal (no
    // direction, mitcad#2000); a timber member flat or on edge
    // (mitcad#485).
    const QString axis = state.choice(QStringLiteral("axis"));
    if (axis != kFaceNormal) {
      at->insert(QStringLiteral("direction"), axisVector(axis));
    }
    // A planar face: at its centre of area, its sides along its longest
    // straight edge (mitcad#2000).
    if (snapsToFaceCentre(shared, role, state)) {
      at->remove(QStringLiteral("point"));
    }
    // On a plane or a face: off it along its normal and turned by any
    // angle (mitcad#2046).
    if (groundPlaced(shared, role, state)) {
      if (cmd::nonZero(state, kGroundOffset)) {
        at->insert(QStringLiteral("offset"), state.expression(kGroundOffset));
      }
      if (cmd::nonZero(state, kGroundRotate)) {
        fields.insert(QStringLiteral("rotate"), state.expression(kGroundRotate));
      }
    }
    if (role == QStringLiteral("timber")) {
      const QString lie = state.choice(QStringLiteral("lie"));
      fields.insert(QStringLiteral("lie"), lie.isEmpty() ? QStringLiteral("flat") : lie);
    }
  } else if (result.how == Against::Parallel) {
    // Along the profile picked (mitcad#2201): the side the click picked,
    // centred on it or on the slot nearest the click, from End A, End B or
    // the Middle at the Offset (End A, 0 by default: flush), turned about
    // its axis in quarter turns; no flip, no tilt.
    at->insert(QStringLiteral("place"), kParallel);
    at->insert(kAcross, state.choice(kAcross).isEmpty() ? QStringLiteral("middle") : state.choice(kAcross));
    const QString offset = state.expression(QStringLiteral("offset"));
    at->insert(QStringLiteral("offset"), offset.isEmpty() ? QStringLiteral("0 mm") : offset);
    const QString from = state.choice(QStringLiteral("from"));
    at->insert(QStringLiteral("from"), from == QStringLiteral("b") || from == QStringLiteral("middle")
                                           ? from
                                           : QStringLiteral("a"));
    fields.insert(QStringLiteral("rotate"), angleValue(state.choice(QStringLiteral("rotate"))));
  } else {
    at->insert(QStringLiteral("place"), place == QStringLiteral("side") || place == QStringLiteral("end")
                                            ? place
                                            : QStringLiteral("auto"));
    if (result.how == Against::End) {
      // The new part's axis in the host's coordinates: Straight or a turn
      // (a corner) as chosen; Auto leaves it to the click's zone.
      const QString direction = state.choice(QStringLiteral("direction"));
      const QJsonObject end = endPick(state);
      QJsonArray axis;
      if (direction == kStraight) {
        axis = end.value(QStringLiteral("straight")).toArray();
      } else if (direction.startsWith(kTurn)) {
        axis = end.value(QStringLiteral("turns")).toArray().at(direction.mid(kTurn.size()).toInt()).toArray();
      }
      if (axis.size() >= 3) {
        at->insert(QStringLiteral("direction"), axis);
      }
      // A corner's offset: the new part's end from the target's outer side.
      const QString offset = state.expression(QStringLiteral("corner_offset"));
      if (turnsCorner(state) && !offset.isEmpty()) {
        at->insert(QStringLiteral("offset"), offset);
      }
    }
    // A side's offset as typed (or kept by a change of From) from its
    // reference; else the click decides both (mitcad#417).
    if (result.how == Against::Side && state.checked(kOffsetTyped)) {
      at->insert(QStringLiteral("offset"), state.expression(QStringLiteral("offset")));
      at->insert(QStringLiteral("from"), state.choice(QStringLiteral("from")));
    }
    fields.insert(QStringLiteral("rotate"), angleValue(state.choice(QStringLiteral("rotate"))));
    fields.insert(QStringLiteral("flip"), state.checked(QStringLiteral("flip")));
    // A carriage's travel limits as typed (mitcad#2088); none typed: the
    // defaults.
    if (role == QStringLiteral("linear") && slidesOnMate(shared, state) &&
        !(state.text(kTravelMin).trimmed().isEmpty() && state.text(kTravelMax).trimmed().isEmpty())) {
      fields.insert(QStringLiteral("limits"), travelLimits(state, kTravelMin, kTravelMax));
    }
    // A profile on a side leans along the part it stands on (mitcad#444).
    if (profile && result.how == Against::Side && cmd::nonZero(state, QStringLiteral("tilt"))) {
      fields.insert(QStringLiteral("tilt"), state.expression(QStringLiteral("tilt")));
    }
    // Auto (or nothing chosen) leaves the mitre to the model; None says
    // so (a corner at an angle other than 90 degrees defaults to shared).
    const QString mitre = state.choice(QStringLiteral("mitre"));
    if (profile && result.how == Against::End && !mitre.isEmpty() && mitre != kAuto) {
      QJsonObject cut{{QStringLiteral("cut"), mitre}};
      if (mitre == QStringLiteral("new") || mitre == QStringLiteral("existing")) {
        cut.insert(QStringLiteral("angle"), state.expression(QStringLiteral("mitre_angle")));
      }
      fields.insert(QStringLiteral("mitre"), cut);
    }
  }
  fields.insert(kAt, *at);
  if (part.cutToLength()) {
    const QString mode = state.choice(QStringLiteral("length_mode"));
    if (result.how == Against::Parallel) {
      // In parallel (mitcad#2201): the target's length (no length sent),
      // else the typed one.
      if (mode == kTyped) {
        fields.insert(QStringLiteral("length"), state.expression(QStringLiteral("length")));
        result.lengthNote = QObject::tr("typed");
      } else {
        result.lengthNote = QObject::tr("matches the profile it lies along");
      }
    } else if (mode == kToFace) {
      // To a face picked anywhere, plus the offset (mitcad#1630); on the
      // ground too.
      const Selection& faces = state.items(kLengthFace);
      if (faces.isEmpty()) {
        result.problem = QObject::tr("Pick the face the length ends at.");
        result.asks = true;
        return result;
      }
      const std::optional<QJsonObject> face = faceTargetOf(faces.first(), context, result.problem);
      if (!face) {
        return result;
      }
      const QString offset = state.expression(kLengthOffset);
      fields.insert(QStringLiteral("length"),
                    QJsonObject{{QStringLiteral("mode"), kToFace},
                                {QStringLiteral("face"), *face},
                                {QStringLiteral("offset"), offset.isEmpty() ? QStringLiteral("0 mm") : offset}});
      result.toFace = true;
      // Highlighted as the auto length's target; a fixed plane is no item.
      if (!face->value(QStringLiteral("geometry")).isObject() ||
          face->value(QStringLiteral("geometry")).toObject().contains(QStringLiteral("body"))) {
        result.target = *face;
      }
      result.lengthNote = toFaceNote(faces.first(), offset, context);
    } else if (mode == kTyped || result.how == Against::Ground) {
      fields.insert(QStringLiteral("length"), state.expression(QStringLiteral("length")));
      result.lengthNote = QObject::tr("typed");
    } else {
      if (!bindAutoLength(fields, mode, context, result.target, result.problem)) {
        return result;
      }
      if (result.target.isEmpty()) {
        // Nothing in the way: the typed length.
        fields.insert(QStringLiteral("length"), state.expression(QStringLiteral("length")));
        result.lengthNote = QObject::tr("typed: nothing in the way for an auto length");
      } else {
        result.lengthNote = QObject::tr("bound, %1").arg(cmd::shownLabel(kLengthModes, mode).toLower());
      }
    }
  }
  result.fields = fields;
  return result;
}

QString problemsOf(const QJsonObject& answer) {
  const QJsonValue problems = answer.value(QStringLiteral("problems"));
  if (problems.isString()) {
    return problems.toString();
  }
  QStringList texts;
  for (const QJsonValue& problem : problems.toArray()) {
    texts << (problem.isString() ? problem.toString()
                                 : str(problem.toObject(), "message").isEmpty() ? str(problem.toObject(), "reason")
                                                                                : str(problem.toObject(), "message"));
  }
  return texts.join(QStringLiteral(" "));
}

QStringList warningsOf(const QJsonObject& answer) {
  QStringList texts;
  for (const QJsonValue& warning : answer.value(QStringLiteral("warnings")).toArray()) {
    texts << mitcad::modelMessage(warning.toString());
  }
  return texts;
}

// The preview's markers (previewMarkers): {"markers": [{label, point}]}, a
// marker's `logged` its label in the log where that is another.
std::vector<PreviewMarker> markersOf(const QJsonObject& report) {
  std::vector<PreviewMarker> markers;
  for (const QJsonValue& value : report.value(QStringLiteral("markers")).toArray()) {
    const QJsonObject marker = value.toObject();
    if (const std::optional<gp_Pnt> point = pointFrom(marker.value(QStringLiteral("point")))) {
      markers.push_back({str(marker, "label"), *point});
      markers.back().logged = str(marker, "logged");
    }
  }
  return markers;
}

QJsonObject marker(const QString& label, const gp_Pnt& point) {
  return {{QStringLiteral("label"), label}, {QStringLiteral("point"), build::pointJson(point)}};
}

// A side snap's name in the view: "flush A", "middle", ...
QString snapText(const QString& kind) {
  if (kind == QStringLiteral("end_a")) {
    return QObject::tr("flush A");
  }
  if (kind == QStringLiteral("end_b")) {
    return QObject::tr("flush B");
  }
  if (kind == QStringLiteral("middle")) {
    return QObject::tr("middle");
  }
  if (kind == QStringLiteral("gap")) {
    return QObject::tr("middle of gap");
  }
  if (kind == QStringLiteral("grid")) {
    return QObject::tr("grid");
  }
  if (kind == QStringLiteral("clamped")) {
    return QObject::tr("kept on the component");
  }
  if (kind == QStringLiteral("inline")) {
    return QObject::tr("in line");
  }
  if (kind == QStringLiteral("flush_face")) {
    return QObject::tr("flush");
  }
  return kind;
}

// How a part stands across a side with several slots (mitcad#2002): the
// preview's side.across, "middle" or "slot"; empty on a side with one slot.
QString acrossText(const QJsonObject& side) {
  const QString across = str(side, "across");
  if (across == QStringLiteral("middle")) {
    return QObject::tr("centered on the side");
  }
  if (across == QStringLiteral("slot")) {
    return QObject::tr("on a slot");
  }
  return {};
}

// How many line-ups with other profiles a side's preview marks, the
// nearest to where the part stands (mitcad#1886).
constexpr std::size_t kLineUpMarkers = 6;

// A side snap's name with the profile a line-up is with (mitcad#1886):
// "in line with Profile 3", "flush with Profile 3"; the others as above.
QString snapText(const QJsonObject& snap) {
  const QString kind = str(snap, "kind");
  const QString with = str(snap.value(QStringLiteral("with")).toObject(), "name");
  if (with.isEmpty()) {
    return snapText(kind);
  }
  if (kind == QStringLiteral("inline")) {
    return QObject::tr("in line with %1").arg(with);
  }
  if (kind == QStringLiteral("flush_face")) {
    return QObject::tr("flush with %1").arg(with);
  }
  return snapText(kind);
}

QString targetText(const QJsonObject& target, const CommandContext& context) {
  const std::optional<SelectionItem> item = build::itemOfTarget(target, context);
  const QString occurrence = build::rootPath(str(target, "occurrence"), context);
  const QString component = build::componentAt(occurrence, context);
  const QString name = component.isEmpty() ? occurrence : cmd::componentName(component, context);
  return item ? QObject::tr("%1 of %2").arg(item->name.isEmpty() ? item->owner : item->name, name) : name;
}

// Which ends of a part are trimmed to a face (mitcad#8196), as a line of the
// panels that change them; empty for a part with none.
QString trimmedText(const BuildPart& part) {
  const QJsonObject trims = part.raw.value(QStringLiteral("trims")).toObject();
  QStringList ends;
  for (const QString& end : {QStringLiteral("a"), QStringLiteral("b")}) {
    if (trims.value(end).isObject()) {
      ends << build::endLabel(end);
    }
  }
  //: %1 is "End A", "End B" or both
  return ends.isEmpty() ? QString()
                        : QObject::tr("%1 trimmed to a face: a new value here ends that")
                              .arg(ends.join(QStringLiteral(", ")));
}

// A part's ends in a sentence, an end by the name the choices and the marks
// in the view give it, its cut as the Cut List writes it: "End A 45° about
// +X, End B 30° about -Y"; "square ends".
QString endsText(const QJsonObject& ends) {
  QStringList shown;
  for (const QString& end : {QStringLiteral("a"), QStringLiteral("b")}) {
    const QString cut = build::endCutText(ends.value(end));
    if (!cut.isEmpty()) {
      shown << QStringLiteral("%1 %2").arg(build::endLabel(end), cut);
    }
  }
  return shown.isEmpty() ? QObject::tr("square ends") : shown.join(QStringLiteral(", "));
}

// The same for the log lines: "ends A 45 deg (x)", "square ends".
QString endsLog(const QJsonObject& ends) {
  QStringList shown;
  for (const char* end : {"a", "b"}) {
    const QJsonObject cut = ends.value(QLatin1String(end)).toObject();
    // Angles in radians, as the replies give them.
    const double angle = cut.value(QStringLiteral("angle")).toDouble();
    if (!std::isfinite(angle) || std::abs(angle) < 1e-9) {
      continue;
    }
    shown << QStringLiteral("%1 %2 deg%3")
                 .arg(QString::fromLatin1(end).toUpper(), QString::number(angle * 180.0 / kPi, 'g', 4),
                      str(cut, "tilt").isEmpty() ? QString() : QStringLiteral(" (%1)").arg(str(cut, "tilt")));
  }
  return shown.isEmpty() ? QStringLiteral("square ends")
                         : QStringLiteral("ends %1").arg(shown.join(QStringLiteral(", ")));
}

// A side's reference in a sentence: "End A", "End B", "the middle", "the
// middle of the gap".
QString fromText(const QString& from) {
  if (from == QStringLiteral("middle")) {
    return QObject::tr("the middle");
  }
  if (from == QStringLiteral("gap")) {
    return QObject::tr("the middle of the gap");
  }
  return build::endLabel(from);
}

// The side placement of a preview's answer (`side`, mitcad#417), with the
// target's length from the snaps (end B's near face is the length less the
// width from end A), else from the target's own length.
Shared::Side sideOf(const QJsonObject& answer, double targetLength) {
  const QJsonObject side = answer.value(QStringLiteral("side")).toObject();
  Shared::Side shown;
  if (side.isEmpty()) {
    return shown;
  }
  shown.from = str(side, "from").isEmpty() ? QStringLiteral("a") : str(side, "from");
  shown.offset = side.value(QStringLiteral("offset")).toDouble(kNaN);
  shown.width = side.value(QStringLiteral("width")).toDouble(kNaN);
  shown.longPoint = side.value(QStringLiteral("long_point")).toBool();
  shown.length = targetLength;
  const QJsonObject gap = side.value(QStringLiteral("gap")).toObject();
  shown.gapStart = gap.value(QStringLiteral("start")).toDouble(kNaN);
  shown.gapEnd = gap.value(QStringLiteral("end")).toDouble(kNaN);
  for (const QJsonValue& value : answer.value(QStringLiteral("snaps")).toArray()) {
    const QJsonObject snap = value.toObject();
    const double offset = snap.value(QStringLiteral("offset")).toDouble(kNaN);
    if (str(snap, "kind") == QStringLiteral("end_b") && std::isfinite(offset) && std::isfinite(shown.width)) {
      shown.length = offset + shown.width;
    }
  }
  return shown;
}

// Whether the face under the mouse is one a click there places on: a side
// or an end face (as Placement allows) of a part the new one goes on.
bool hoverTakes(const Shared& shared, const QString& role, const SelectionItem& item, const CommandState& state) {
  const QString place = state.choice(QStringLiteral("place"));
  const QString wanted = isEndFace(item) ? QStringLiteral("end") : QStringLiteral("side");
  if (!item.isValid() || item.kind != SelectKind::Face || !item.at ||
      !(place.isEmpty() || place == kAuto || place == wanted) || !shared.hasTargets(role)) {
    return false;
  }
  const std::optional<BuildPart> part = shared.partAt(item.occurrence);
  return part && Shared::targets(role, part->role);
}

// The face a click would pick, and nothing else (mitcad#489, mitcad#508: a
// preview that followed the mouse ran the placement and the inspection on
// every move and lagged): the view's hover highlights the face, the log
// names it once as the mouse comes onto it, and the preview stays where
// the click and the panel's inputs put it, before the first click too.
// Profile, Linear Component and Timber's modes that place on a member's face.
void hoverPickOnly(const Shared& shared, const QString& role, const SelectionItem& item, CommandState& state) {
  const QString shown = state.object(kHoverPick).value(QStringLiteral("item")).toString();
  const QString now = hoverTakes(shared, role, item, state) ? item.logDescription() : QString();
  if (now != shown) {
    state.setObject(kHoverPick, now.isEmpty() ? QJsonObject() : QJsonObject{{QStringLiteral("item"), now}});
    qInfo().noquote() << (now.isEmpty() ? QStringLiteral("BUILD hover pick: off the parts' faces")
                                        : QStringLiteral("BUILD hover pick: %1, no preview").arg(now));
  }
}

// The end face's zones as markers (mitcad#417): "straight" in its middle,
// "turn <name>" in the middle of the band along each edge a click there
// turns towards; the one the placement takes marked "> ". Nothing when the
// view has no shape for the face.
void addEndMarkers(QJsonArray& markers, const QJsonObject& end, const SelectionItem& face,
                   const CommandContext& context) {
  const QJsonArray turns = end.value(QStringLiteral("turns")).toArray();
  const TopoDS_Shape shape = turns.size() == 4 ? context.itemShape(face) : TopoDS_Shape();
  if (shape.IsNull()) {
    return;
  }
  std::vector<gp_Pnt> corners;
  for (TopExp_Explorer vertices(shape, TopAbs_VERTEX); vertices.More(); vertices.Next()) {
    corners.push_back(BRep_Tool::Pnt(TopoDS::Vertex(vertices.Current())));
  }
  if (corners.empty()) {
    return;
  }
  gp_XYZ sum(0.0, 0.0, 0.0);
  for (const gp_Pnt& corner : corners) {
    sum += corner.XYZ();
  }
  const gp_Pnt middle(sum / static_cast<double>(corners.size()));
  // The turns are in the host's coordinates, the face in the design's.
  gp_Trsf toDesign;
  if (const std::optional<gp_Trsf> placed = build::worldOf(build::buildHost(context).path, context)) {
    toDesign = *placed;
  }
  const QJsonArray direction = end.value(QStringLiteral("direction")).toArray();
  const bool turned = str(end, "zone") != kStraight && dotOf(direction, straightOf(end)) < 1.0 - 1e-6;
  markers.append(marker(turned ? QObject::tr("straight") : QObject::tr("> straight"), middle));
  for (int i = 0; i < 4; ++i) {
    const QJsonArray turn = turns.at(i).toArray();
    if (turn.size() < 3) {
      continue;
    }
    const gp_Vec along = gp_Vec(turn[0].toDouble(), turn[1].toDouble(), turn[2].toDouble()).Transformed(toDesign);
    if (along.Magnitude() < 1e-12) {
      continue;
    }
    const gp_Vec unit = along.Normalized();
    double reach = 0.0;
    for (const gp_Pnt& corner : corners) {
      reach = std::max(reach, gp_Vec(middle, corner).Dot(unit));
    }
    const bool taken = turned && dotOf(direction, turn) > 1.0 - 1e-6;
    markers.append(marker(QStringLiteral("%1turn %2").arg(taken ? QStringLiteral("> ") : QString(), turnName(turns, i)),
                          middle.Translated(unit * (0.75 * reach))));
  }
}

// How far a shape's vertices reach along an axis: the length of the
// preview's body (mitcad#431), logged beside the length the panel shows.
// NaN without vertices.
double extentAlong(const TopoDS_Shape& shape, const gp_Dir& axis) {
  double low = std::numeric_limits<double>::infinity();
  double high = -low;
  for (TopExp_Explorer it(shape, TopAbs_VERTEX); it.More(); it.Next()) {
    const double at = BRep_Tool::Pnt(TopoDS::Vertex(it.Current())).XYZ().Dot(axis.XYZ());
    low = std::min(low, at);
    high = std::max(high, at);
  }
  return high >= low ? high - low : kNaN;
}

// How many bodies a preview's shape has: a spacing set's members
// (mitcad#487), logged for the UI tests.
int bodiesOf(const TopoDS_Shape& shape) {
  int count = 0;
  for (TopExp_Explorer it(shape, TopAbs_SOLID); it.More(); it.Next()) {
    ++count;
  }
  return count;
}

// A spacing set's preview in the log: how many members the model lays out
// and how many bodies the view shows (mitcad#487).
QString setPreviewLog(const QJsonObject& answer, const TopoDS_Shape& shape) {
  const QJsonObject spacing = answer.value(QStringLiteral("spacing")).toObject();
  return QStringLiteral("; set preview %1 member(s), %2 body(ies)")
      .arg(spacing.value(QStringLiteral("count")).toInt())
      .arg(bodiesOf(shape));
}

// The auto length's target highlighted: its face, else (a frame of the part
// in the way) the part.
void highlightTarget(Inspection& result, const QJsonObject& target, const CommandContext& context) {
  if (target.isEmpty()) {
    return;
  }
  if (const std::optional<SelectionItem> item = build::itemOfTarget(target, context)) {
    result.highlights.append(*item);
  } else if (const QString path = build::rootPath(str(target, "occurrence"), context); !path.isEmpty()) {
    result.highlights.append(SelectionItem{SelectKind::Component, QString(), QString(), QString(), path});
  }
}

// The inspection of a placement: what build_preview says, the new part's
// shape (the model's, else its section along the frame), the auto
// length's target highlighted, the length at the free end, the side's
// snaps and an end face's zones, where the part goes ("Adds to") and the
// first part's hint: where the click and the panel's inputs put it, never
// where the mouse is (mitcad#508). With `spacing` (Timber's set between
// two members) the set's every member (mitcad#487).
// A placement with the connection chosen (mitcad#7472): build_place's
// fields with it, what the model says of it and, in words, why it does not
// go there; the placement as it was when it cannot be made at all.
struct Joined {
  QJsonObject fields;
  QJsonObject answer; // build_preview's `connection`; empty without one
  QString line;       // for the panel, rich text
  QJsonArray notices;
  QString log;
};

Joined joinedOf(Shared& shared, const CommandState& state, const QJsonObject& meets, const QJsonObject& fields,
                const CommandContext& context) {
  Joined joined;
  joined.fields = fields;
  const auto without = [&joined, &fields](const QString& why) {
    joined.fields = fields;
    joined.answer = QJsonObject();
    joined.notices = QJsonArray{
        QJsonObject{{QStringLiteral("level"), QStringLiteral("warning")},
                    {QStringLiteral("message"), QObject::tr("%1 The profile is placed without it.").arg(why)},
                    {QStringLiteral("places"), QJsonArray()}}};
    joined.log = QStringLiteral("; connection refused: %1").arg(logname::text(why));
  };
  const auto sentence = [](QString text) {
    text = text.trimmed();
    return text.endsWith(QLatin1Char('.')) ? text : text + QLatin1Char('.');
  };
  bool otherEnd = false;
  if (!meets.isEmpty() && connectionChosen(state)) {
    const std::optional<Part> part = chosenConnection(shared, state, meets);
    if (!part) {
      const QString why = shared.catalog.refusal(meets, state.choice(kConnection));
      without(why.isEmpty() ? QObject::tr("The connection chosen does not go here.") : sentence(why));
    } else {
      addConnection(shared, state, meets, joined.fields);
      QJsonObject request = joined.fields;
      request.insert(QStringLiteral("query"), QStringLiteral("build_preview"));
      QString problem;
      try {
        joined.answer = context.queryObject(request).value(kConnection).toObject();
        problem = modelMessage(str(joined.answer, "problem"));
      } catch (const std::exception& error) {
        problem = errorText(error);
      }
      if (!problem.isEmpty()) {
        without(sentence(QStringLiteral("%1: %2").arg(part->name, problem)));
      } else {
        otherEnd = joined.answer.value(QStringLiteral("other_end")).toBool();
        joined.notices = build::connectionNotices(joined.answer);
        const QString about = build::connectionText(joined.answer, context.lengthFormat());
        joined.line = QObject::tr("Connection: %1").arg(about.isEmpty() ? part->name : about).toHtmlEscaped();
        joined.log = QStringLiteral("; connection %1: %2 made, %3 part(s), %4 hole(s)%5; other end %6")
                         .arg(part->component)
                         .arg(joined.answer.value(QStringLiteral("count")).toInt())
                         .arg(joined.answer.value(QStringLiteral("parts")).toArray().size())
                         .arg(joined.answer.value(QStringLiteral("holes")).toArray().size())
                         .arg(joined.notices.isEmpty()
                                  ? QString()
                                  : QStringLiteral(", warned: ") +
                                        logname::text(build::noticeTexts(joined.notices).join(QLatin1Char(' '))),
                              otherEnd ? QStringLiteral("yes") : QStringLiteral("no"));
      }
    }
  }
  shared.setJoining({meets, otherEnd});
  return joined;
}

// The connection in the panel's preview: its parts are in the shape, its
// holes in both profiles as lines.
void showJoined(Inspection& result, const Joined& joined) {
  result.notices = joined.notices;
  const TopoDS_Shape holes = build::holeOutlines(joined.answer.value(QStringLiteral("holes")).toArray());
  if (!holes.IsNull()) {
    result.coloredEdges.emplace_back(holes, ColorRole::PreviewRemove);
  }
}

Inspection inspectPlacement(const SharedPtr& shared, const QString& role, const CommandState& state,
                            const CommandContext& context, bool profile, const QJsonObject& spacing = QJsonObject()) {
  Inspection result;
  Part part;
  if (!chosenPart(*shared, state, part)) {
    result.error = noPartsText(*shared, role, state);
    // A wait for the section's region, not a failure (mitcad#5762).
    if (waitsForSection(state)) {
      result.asks = true;
      result.viewHint = QObject::tr("Click a closed sketch region");
    }
    shared->clearPreview();
    return result;
  }
  const build::Host host = build::buildHost(context);
  const QString addsTo = QObject::tr("Adds to: %1").arg(host.name);
  const Placement placed = placement(*shared, role, state, context, part, profile);
  if (placed.how == Against::Ground && state.items(kAt).isEmpty()) {
    // The first part: a click or Enter (mitcad#394); Shift + click places
    // it at once (mitcad#451). After Place only a click (mitcad#513).
    result.viewHint = state.checked(kPlacedOne)
                          //: %1 a modifier's name: "Shift+click places at once".
                          ? QObject::tr("Click a plane or a face for the next one; %1+click places at once")
                                .arg(shiftKey())
                          //: %1 a modifier's name: "Shift+click places at once".
                          : QObject::tr("Click a plane or a face, or press Enter; %1+click places at once")
                                .arg(shiftKey());
  } else if (placed.how == Against::Pick) {
    //: %1 a component's kind, %2 a modifier's name: "Click a profile's side or end; Shift+click places at once".
    result.viewHint = QObject::tr("Click a %1's side or end; %2+click places at once").arg(partWord(role), shiftKey());
  } else if (awaitsPoint(state)) {
    // A chosen plane (mitcad#1196): the preview follows the mouse on it.
    result.viewHint =
        QObject::tr("Click where on the plane it goes, or press Enter for the plane's origin; Esc picks another plane");
  }
  if (!placed.problem.isEmpty()) {
    result.text = QStringLiteral("<b>%1</b><br>%2").arg(part.name.toHtmlEscaped(), addsTo.toHtmlEscaped());
    result.error = placed.problem;
    // A pick still to come is guidance, not a failure (mitcad#2819); a
    // target the placement cannot use stays an error.
    result.asks = placed.asks;
    result.log = QStringLiteral("waiting: %1; adds to %2; part %3")
                     .arg(logname::text(placed.problem), host.name, part.name);
    shared->clearPreview(); // nothing shown: no handles where the last part was
    return result;
  }
  // A set: the model answers its first member and lays out the others.
  QJsonObject fields = placed.fields;
  if (!spacing.isEmpty()) {
    fields.insert(QStringLiteral("spacing"), spacing);
  }
  QJsonObject request = fields;
  request.insert(QStringLiteral("query"), QStringLiteral("build_preview"));
  QJsonObject answer;
  try {
    answer = context.queryObject(request);
  } catch (const std::exception& error) {
    result.error = errorText(error);
    shared->clearPreview();
    return result;
  }
  const build::Frame frame = build::frameOf(answer.value(QStringLiteral("frame")));
  double length = build::lengthOf(answer.value(QStringLiteral("length")));
  if (!std::isfinite(length) && !placed.bound()) {
    length = state.value(QStringLiteral("length"));
  }
  shared->setPreview(frame, length, placed.bound());
  // The connection where it meets another profile (mitcad#7472).
  const Joined joined =
      joinedOf(*shared, state, answer.value(QStringLiteral("meets")).toObject(), fields, context);
  showJoined(result, joined);
  // The model's shape of the new part (a set's every member) and of its
  // connection, else its section along the axis.
  QJsonObject shapeRequest = joined.fields;
  shapeRequest.insert(QStringLiteral("shape"), QStringLiteral("build_preview"));
  result.shape = context.analysisShape(shapeRequest);
  const double bodyLength =
      result.shape.IsNull() || !frame.valid || !joined.answer.isEmpty() ? kNaN : extentAlong(result.shape, frame.z);
  if (result.shape.IsNull() && part.sectionWidth() > 0.0) {
    result.shape = build::boxAlong(frame, part.sectionWidth(), part.sectionHeight(), length);
  }
  highlightTarget(result, placed.target, context);
  const QString place = str(answer, "place");
  const QJsonObject ends = answer.value(QStringLiteral("ends")).toObject();
  const QJsonObject side = answer.value(QStringLiteral("side")).toObject();
  const QJsonObject end = answer.value(QStringLiteral("end")).toObject();
  QStringList lines;
  lines << QStringLiteral("<b>%1</b>").arg(part.name.toHtmlEscaped());
  const QString seller = QStringList{part.supplier, part.partNumber}.join(QLatin1Char(' ')).trimmed();
  if (!seller.isEmpty()) {
    lines << seller.toHtmlEscaped();
  }
  lines << addsTo.toHtmlEscaped();
  if (!place.isEmpty()) {
    lines << (place == QStringLiteral("end")        ? QObject::tr("On the end")
              : place == QStringLiteral("side")     ? QObject::tr("On the side")
              : place == kParallel                  ? QObject::tr("Along the profile, a long face on its side")
              : place == QStringLiteral("frame")    ? QObject::tr("On the component's frame")
              : place == QStringLiteral("grounded") ? QObject::tr("At the origin")
                                                    : QObject::tr("On the picked geometry"));
  }
  // Off the plane or face and turned (mitcad#2046), as typed.
  const bool offPicked = placed.how == Against::Ground && groundPlaced(*shared, role, state);
  if (offPicked && (cmd::nonZero(state, kGroundOffset) || cmd::nonZero(state, kGroundRotate))) {
    const auto typed = [&state](const QString& key) {
      const double value = state.value(key);
      return std::isfinite(value) ? value : 0.0;
    };
    const QString rotated =
        QString::number(std::round(typed(kGroundRotate) * 180.0 / kPi * 100.0) / 100.0 + 0.0) + QStringLiteral("°");
    lines << QObject::tr("Offset %1 along the normal, rotated %2")
                 .arg(cmd::lengthText(typed(kGroundOffset), context), rotated)
                 .toHtmlEscaped();
  }
  // On a side (mitcad#417): the offset from the reference the placement is
  // bound to, which a change of From keeps in place.
  QString sideLog;
  if (!side.isEmpty()) {
    Shared::Side shown = sideOf(answer, [&] {
      const Selection& items = state.items(kAt);
      const std::optional<BuildPart> target = items.isEmpty() ? std::nullopt : shared->partAt(items.first().occurrence);
      return target ? target->length : kNaN;
    }());
    shown.setCount = spacing.isEmpty()
                         ? -1
                         : answer.value(QStringLiteral("spacing")).toObject().value(QStringLiteral("count")).toInt(-1);
    shared->setSide(shown);
    const QString kind = str(side, "kind");
    const QString from = fromText(shown.from);
    lines << (kind.isEmpty() ? QObject::tr("%1 mm from %2").arg(shown.offset, 0, 'f', 1).arg(from)
                             : QObject::tr("%1 mm from %2 (%3)").arg(shown.offset, 0, 'f', 1).arg(from, snapText(side)));
    // Across a side with several slots (mitcad#2002), apart from the snap
    // along it: centered between the slots, or on the slot nearest the
    // click.
    const QString across = acrossText(side);
    if (place == kParallel) {
      // In parallel (mitcad#2201) Across chooses, not the click.
      if (!across.isEmpty()) {
        lines << (str(side, "across") == QStringLiteral("middle") ? QObject::tr("Across: centered on the side")
                                                                  : QObject::tr("Across: on the slot nearest the click"));
      }
    } else if (!across.isEmpty()) {
      lines << (str(side, "across") == QStringLiteral("middle")
                    ? QObject::tr("Across: centered on the side (click near a slot to place on it)")
                    : QObject::tr("Across: on a slot (click near the side's center line to center it)"));
    }
    sideLog = QStringLiteral("; snap %1 at %2 mm from %3")
                  .arg(kind.isEmpty() ? QStringLiteral("none") : kind)
                  .arg(shown.offset, 0, 'f', 1)
                  .arg(shown.from);
    if (!across.isEmpty()) {
      sideLog += QStringLiteral("; across %1").arg(str(side, "across"));
    }
    // A tilt (mitcad#444): its handle at the foot.
    const double tilt = answer.value(QStringLiteral("tilt")).toDouble(0.0) * 180.0 / kPi;
    if (std::abs(tilt) > 1e-9) {
      lines << QObject::tr("Tilted %1° towards %2, its foot cut to lie on the side")
                   .arg(std::abs(tilt), 0, 'f', 1)
                   .arg(build::endLabel(tilt > 0.0 ? QStringLiteral("b") : QStringLiteral("a")));
      sideLog += QStringLiteral("; tilt %1 deg").arg(tilt, 0, 'f', 2);
    }
    Shared::Foot foot;
    const std::optional<gp_Pnt> point = pointFrom(side.value(QStringLiteral("foot")));
    const QJsonArray normal = side.value(QStringLiteral("normal")).toArray();
    const QJsonArray along = side.value(QStringLiteral("along")).toArray();
    if (point && normal.size() >= 3 && along.size() >= 3) {
      const gp_Vec n(normal[0].toDouble(), normal[1].toDouble(), normal[2].toDouble());
      const gp_Vec a(along[0].toDouble(), along[1].toDouble(), along[2].toDouble());
      if (n.Magnitude() > 1e-9 && a.Magnitude() > 1e-9) {
        foot = Shared::Foot{true, *point, gp_Dir(n), gp_Dir(a)};
      }
    }
    shared->setFoot(foot);
  } else {
    shared->setFoot({});
  }
  // On an end (mitcad#417): straight on or turned, a corner's offset and
  // the mitre the placement takes.
  QString endLog;
  if (!end.isEmpty()) {
    const QJsonArray turns = end.value(QStringLiteral("turns")).toArray();
    const QString towards = directionText(end.value(QStringLiteral("direction")).toArray(), turns);
    const QJsonObject mitre = end.value(QStringLiteral("mitre")).toObject();
    const QString cut = str(mitre, "cut").isEmpty() ? QStringLiteral("none") : str(mitre, "cut");
    const QJsonValue offset = end.value(QStringLiteral("offset"));
    const bool straight = dotOf(end.value(QStringLiteral("direction")).toArray(), straightOf(end)) > 1.0 - 1e-6;
    lines << (straight ? QObject::tr("Straight on (%1), miter %2").arg(towards, cut)
                       : QObject::tr("Turned to %1 at %2 mm from the outer side, miter %3")
                             .arg(towards)
                             .arg(offset.toDouble(), 0, 'f', 1)
                             .arg(cut));
    // A corner placement miters both components (mitcad#1940): said where
    // the end is picked, so that a corner is not placed square and mitered
    // later by hand.
    result.viewHint = straight ? QObject::tr("Click near an edge of the end to turn a corner; Miter Shared then "
                                             "miters both components")
                      : cut == QStringLiteral("shared")
                          ? QObject::tr("A corner: both components are mitered on the bisector")
                          : QObject::tr("A corner: Miter Shared miters both components on the bisector");
    endLog = QStringLiteral("; end %1 towards %2, mitre %3%4")
                 .arg(str(end, "zone"), towards, cut,
                      offset.isDouble() ? QStringLiteral(", offset %1 mm").arg(offset.toDouble(), 0, 'f', 1)
                                        : QString());
  }
  if (part.cutToLength()) {
    QString shown = std::isfinite(length) ? QObject::tr("Length %1 mm").arg(length, 0, 'f', 1) : QObject::tr("Length");
    if (!placed.target.isEmpty() && !placed.toFace) {
      shown += QObject::tr(", to %1 (Tab: face, center, through; typing a length detaches it)")
                   .arg(targetText(placed.target, context).toHtmlEscaped());
    } else if (!placed.lengthNote.isEmpty()) {
      shown += QStringLiteral(" (%1)").arg(placed.lengthNote.toHtmlEscaped());
    }
    lines << shown;
    lines << endsText(ends);
  }
  if (!joined.line.isEmpty()) {
    lines << joined.line;
  }
  result.text = lines.join(QStringLiteral("<br>"));
  result.error = problemsOf(answer);
  const QJsonValue snap = placed.fields.value(kAt).toObject().value(QStringLiteral("snap"));
  result.log = QStringLiteral("place %1, length %2 mm (%3%4), %5; adds to %6%7%8")
                   .arg(place.isEmpty() ? QStringLiteral("first") : place,
                        std::isfinite(length) ? QString::number(length, 'f', 2) : QStringLiteral("?"),
                        placed.lengthNote,
                        placed.target.isEmpty() ? QString()
                                                : QStringLiteral(" to ") + targetText(placed.target, context),
                        endsLog(ends), host.name, sideLog, endLog);
  if (snap.isDouble()) {
    result.log += QStringLiteral("; least snap %1 mm").arg(snap.toDouble(), 0, 'f', 2);
  }
  if (placed.how == Against::Ground) {
    result.log += QStringLiteral("; along %1").arg(state.choice(QStringLiteral("axis")));
    if (placed.fields.contains(QStringLiteral("lie"))) {
      result.log += QStringLiteral(", %1").arg(str(placed.fields, "lie"));
    }
    // Where it runs from end A and its frame's x (mitcad#2000: on a face
    // along its normal, its sides along the face's longest edge), to a
    // thousandth, no negative zero.
    if (frame.valid) {
      const auto unitText = [](const gp_Dir& d) {
        const auto one = [](double v) { return QString::number(std::round(v * 1000.0) / 1000.0 + 0.0, 'f', 3); };
        return QStringLiteral("%1, %2, %3").arg(one(d.X()), one(d.Y()), one(d.Z()));
      };
      result.log += QStringLiteral("; runs %1; x %2").arg(unitText(frame.z), unitText(frame.x));
    }
  }
  // How a member lies (mitcad#485): the design's axis its thickness (the
  // section's smaller side) runs along.
  if (part.isTimber() && frame.valid && part.sectionWidth() > 0.0 &&
      std::abs(part.sectionWidth() - part.sectionHeight()) > 1e-6) {
    const gp_Dir thin = part.sectionWidth() < part.sectionHeight() ? frame.x : frame.z.Crossed(frame.x);
    const QString axis = std::abs(thin.X()) > 1.0 - 1e-6   ? QStringLiteral("X")
                         : std::abs(thin.Y()) > 1.0 - 1e-6 ? QStringLiteral("Y")
                         : std::abs(thin.Z()) > 1.0 - 1e-6 ? QStringLiteral("Z")
                                                           : QStringLiteral("none of X, Y, Z");
    result.log += QStringLiteral("; thickness along %1").arg(axis);
  }
  // Where its end A goes (mitcad#492: a member lying on a plane rests on
  // it), in tenths of a millimetre, no negative zero.
  if (frame.valid) {
    const auto tenths = [](double v) { return QString::number(std::round(v * 10.0) / 10.0 + 0.0, 'f', 1); };
    result.log += QStringLiteral("; end A at %1, %2, %3")
                      .arg(tenths(frame.origin.X()), tenths(frame.origin.Y()), tenths(frame.origin.Z()));
  }
  if (offPicked) {
    result.log += QStringLiteral("; offset %1, rotate %2")
                      .arg(state.expression(kGroundOffset), state.expression(kGroundRotate));
  }
  // A corner the length closes, bound (mitcad#485) or typed to end there
  // (mitcad#492).
  if (const QJsonObject closing = answer.value(QStringLiteral("closing")).toObject(); !closing.isEmpty()) {
    const QString name = cmd::componentName(str(closing, "component"), context);
    const QString atEnd = str(closing, "end").toUpper();
    const bool mitred = str(closing, "mitre") == QStringLiteral("shared");
    //: %1 is "End A" or "End B", %2 a component's name
    lines.append((mitred ? QObject::tr("Closes the corner at %1 of %2: a shared miter")
                         : QObject::tr("Closes the corner at %1 of %2: a square butt"))
                     .arg(build::endLabel(str(closing, "end")), name.toHtmlEscaped()));
    result.text = lines.join(QStringLiteral("<br>"));
    result.log += QStringLiteral("; closes the corner at end %1 of %2, %3")
                      .arg(atEnd, name, mitred ? QStringLiteral("shared mitre") : QStringLiteral("square butt"));
  }
  if (std::isfinite(bodyLength)) {
    result.log += QStringLiteral("; body %1 mm").arg(bodyLength, 0, 'f', 2);
  }
  if (!spacing.isEmpty()) {
    result.log += setPreviewLog(answer, result.shape);
  }
  // In parallel (mitcad#2201): the target's frame it lies on, how it
  // stands across the side, its turn and its length.
  if (const QJsonObject parallel = answer.value(kParallel).toObject(); !parallel.isEmpty()) {
    result.log += QStringLiteral("; parallel on %1, across %2, rotate %3 deg, length %4")
                      .arg(str(parallel, "frame"),
                           str(parallel, "across").isEmpty() ? QStringLiteral("the only slot") : str(parallel, "across"))
                      .arg(parallel.value(QStringLiteral("rotate")).toDouble() * 180.0 / kPi, 0, 'f', 0)
                      .arg(str(parallel, "length"));
  }
  // The part previewed (mitcad#418: a part chosen in the picker).
  result.log += QStringLiteral("; part %1").arg(part.name);
  result.log += joined.log;
  // The length at the free end, and the side's snaps: the ends and the
  // middle, the one taken marked; an end face's zones.
  QJsonArray markers;
  if (frame.valid && std::isfinite(length) && part.cutToLength()) {
    markers.append(marker(QStringLiteral("%1 mm").arg(length, 0, 'f', 1),
                          frame.origin.Translated(gp_Vec(frame.z) * length)));
  }
  // The line-ups with other profiles (mitcad#1886): a frame may have many,
  // so only the kLineUpMarkers nearest where the part stands are marked,
  // and not the one it stands on (the snap taken is marked below).
  const std::optional<gp_Pnt> standsAt = pointFrom(side.value(QStringLiteral("point")));
  std::vector<std::pair<double, QJsonObject>> lineUps;
  for (const QJsonValue& value : answer.value(QStringLiteral("snaps")).toArray()) {
    const QJsonObject snapped = value.toObject();
    const QString kind = str(snapped, "kind");
    const std::optional<gp_Pnt> point = pointFrom(snapped.value(QStringLiteral("point")));
    if (!point || kind == QStringLiteral("grid")) {
      continue;
    }
    if (kind == QStringLiteral("inline") || kind == QStringLiteral("flush_face")) {
      const double away = standsAt ? point->Distance(*standsAt) : 0.0;
      if (away > 1e-6 || kind != str(side, "kind")) {
        lineUps.emplace_back(away, snapped);
      }
    } else if (kind != str(side, "kind")) {
      markers.append(marker(snapText(kind), *point));
    }
  }
  std::stable_sort(lineUps.begin(), lineUps.end(), [](const auto& p, const auto& q) { return p.first < q.first; });
  for (std::size_t i = 0; i < lineUps.size() && i < kLineUpMarkers; ++i) {
    if (const std::optional<gp_Pnt> point = pointFrom(lineUps[i].second.value(QStringLiteral("point")))) {
      markers.append(marker(snapText(lineUps[i].second), *point));
    }
  }
  // The snap taken along the side and, on a side with several slots, how
  // the part stands across it (mitcad#2002).
  if (standsAt) {
    QStringList taken;
    if (!str(side, "kind").isEmpty()) {
      taken << snapText(side);
    }
    if (const QString across = acrossText(side); !across.isEmpty()) {
      taken << across;
    }
    if (!taken.isEmpty()) {
      markers.append(marker(QStringLiteral("> %1").arg(taken.join(QStringLiteral(", "))), *standsAt));
    }
  }
  if (!end.isEmpty() && !state.items(kAt).isEmpty() && isEndFace(state.items(kAt).first())) {
    addEndMarkers(markers, end, state.items(kAt).first(), context);
  }
  result.report = {{QStringLiteral("markers"), markers}};
  // The box at the cursor shows the auto length while it is bound; typing
  // there detaches it (the length input's onChange).
  if (placed.bound() && std::isfinite(length)) {
    result.report.insert(QStringLiteral("cursor"),
                         QJsonObject{{QStringLiteral("length"), cmd::lengthText(std::round(length * 10.0) / 10.0, context)}});
  }
  return result;
}

bool shownForCut(const Shared& shared, const CommandState& state) {
  Part part;
  return chosenPart(shared, state, part) && part.cutToLength();
}

// A click on a part fills the panel from what the preview makes of it
// (mitcad#417): on a side From and Offset with the reference and the
// offset the click resolved to (a flush end, the middle, else the nearer
// end), left to the click until typed; on an end Direction's choices (the
// end's turns), Direction Auto again.
void fillFromClick(const Shared& shared, const QString& role, bool profile, CommandState& state,
                   const CommandContext& context) {
  const Against how = against(shared, role, state);
  Part part;
  if ((how != Against::Side && how != Against::End) || !chosenPart(shared, state, part)) {
    return;
  }
  if (how == Against::End) {
    state.setChoice(QStringLiteral("direction"), kAuto);
  }
  // Asked with the mitre Auto: the answer's mitre is what Auto takes.
  CommandState probe = state;
  probe.setChoice(QStringLiteral("mitre"), kAuto);
  const Placement placed = placement(shared, role, probe, context, part, profile);
  if (!placed.problem.isEmpty()) {
    return;
  }
  QJsonObject request = placed.fields;
  request.insert(QStringLiteral("query"), QStringLiteral("build_preview"));
  QJsonObject answer;
  try {
    answer = context.queryObject(request);
  } catch (const std::exception& error) {
    qInfo().noquote() << QStringLiteral("BUILD click not placed: %1").arg(logname::text(errorText(error)));
    return;
  }
  followConnection(shared, state, answer.value(QStringLiteral("meets")).toObject()); // mitcad#7472
  if (how == Against::Side) {
    const QJsonObject side = answer.value(QStringLiteral("side")).toObject();
    const QJsonValue offset = side.value(QStringLiteral("offset"));
    if (str(side, "from").isEmpty() || !offset.isDouble()) {
      return;
    }
    state.setChoice(QStringLiteral("from"), str(side, "from"));
    state.setText(QStringLiteral("offset"), cmd::lengthText(std::round(offset.toDouble() * 100.0) / 100.0, context));
    state.setValue(QStringLiteral("offset"), kNaN);
    // A line-up says which profile it is with (mitcad#1886).
    const QString with = str(side.value(QStringLiteral("with")).toObject(), "name");
    qInfo().noquote() << QStringLiteral("BUILD side click: From %1, Offset %2 (%3%4)")
                             .arg(cmd::label(kSideFroms, str(side, "from")), state.text(QStringLiteral("offset")),
                                  str(side, "kind").isEmpty() ? QStringLiteral("between snaps") : str(side, "kind"),
                                  with.isEmpty() ? QString() : QStringLiteral(" with %1").arg(with));
    return;
  }
  QJsonObject end = answer.value(QStringLiteral("end")).toObject();
  if (end.isEmpty()) {
    return;
  }
  const SelectionItem& item = state.items(kAt).first();
  end.insert(QStringLiteral("item"), item.logDescription());
  end.insert(QStringLiteral("occurrence"), item.occurrence);
  end.insert(QStringLiteral("straight"), straightOf(end));
  state.setObject(kEndPick, end);
  const QJsonArray turns = end.value(QStringLiteral("turns")).toArray();
  QStringList names;
  for (int i = 0; i < turns.size(); ++i) {
    names << turnName(turns, i);
  }
  qInfo().noquote() << QStringLiteral("BUILD end click: %1 towards %2, mitre %3; turns %4")
                           .arg(str(end, "zone"), directionText(end.value(QStringLiteral("direction")).toArray(), turns),
                                str(end.value(QStringLiteral("mitre")).toObject(), "cut"),
                                names.join(QStringLiteral(", ")));
}

// From changed (mitcad#417): the part stays where it is, its offset from
// the new reference recomputed from the side shown last: from end A the
// near face, from end B the far face (towards A), from the middle the
// part's centre (towards B), from the middle of the gap the part's centre
// from the middle of the free stretch it stands in (mitcad#1401). Sent as
// typed from then on.
void keepPlace(const Shared& shared, CommandState& state, const CommandContext& context) {
  const Shared::Side side = shared.shownSide();
  const QString to = state.choice(QStringLiteral("from"));
  state.setChecked(kOffsetTyped, true);
  // A tilted part's offset is to its foot's long point, a point (mitcad#444).
  const double width = side.longPoint ? 0.0 : side.width;
  const double length = side.length;
  const QString gap = QStringLiteral("gap");
  const double gapMiddle = (side.gapStart + side.gapEnd) / 2.0;
  const bool known = std::isfinite(side.offset) && std::isfinite(width) &&
                     (std::isfinite(length) || (side.from == QStringLiteral("a") && to == QStringLiteral("a"))) &&
                     ((side.from != gap && to != gap) || std::isfinite(gapMiddle));
  if (side.from.isEmpty() || side.from == to || !known) {
    return;
  }
  // The near face from end A, then the offset from the new reference.
  const double nearFace = side.from == QStringLiteral("b")        ? length - side.offset - width
                          : side.from == QStringLiteral("middle") ? length / 2.0 + side.offset - width / 2.0
                          : side.from == gap                      ? gapMiddle + side.offset - width / 2.0
                                                                  : side.offset;
  const double offset = to == QStringLiteral("b")        ? length - nearFace - width
                        : to == QStringLiteral("middle") ? nearFace + width / 2.0 - length / 2.0
                        : to == gap                      ? nearFace + width / 2.0 - gapMiddle
                                                         : nearFace;
  state.setText(QStringLiteral("offset"), cmd::lengthText(std::round(offset * 100.0) / 100.0, context));
  state.setValue(QStringLiteral("offset"), kNaN);
  qInfo().noquote() << QStringLiteral("BUILD From %1 keeps the part in place: Offset %2")
                           .arg(cmd::label(kSideFroms, to), state.text(QStringLiteral("offset")));
}

// The inputs where and how a part goes, after the picker; with
// `planeThenPoint` a plane picked for a ground placement waits for the
// click that says where on it (mitcad#1196, kOnPlane).
QVector<InputDef> placementInputs(const SharedPtr& shared, const QString& role, bool profile,
                                  bool planeThenPoint = false) {
  const auto cut = [shared](const CommandState& state) { return shownForCut(*shared, state); };
  const auto how = [shared, role](const CommandState& state) { return against(*shared, role, state); };
  const auto ground = [how](const CommandState& state) { return how(state) == Against::Ground; };
  const auto onSide = [how](const CommandState& state) { return how(state) == Against::Side; };
  const auto onEnd = [how](const CommandState& state) { return how(state) == Against::End; };
  // In parallel (mitcad#2201): Offset, From, Across and Rotate, no Flip.
  const auto inParallel = [how](const CommandState& state) { return how(state) == Against::Parallel; };
  const auto alongSide = [how](const CommandState& state) {
    return how(state) == Against::Side || how(state) == Against::Parallel;
  };
  const auto onPart = [how](const CommandState& state) {
    return how(state) == Against::Side || how(state) == Against::End || how(state) == Against::Parallel;
  };
  const auto flips = [how](const CommandState& state) {
    return how(state) == Against::Side || how(state) == Against::End;
  };
  const auto cornered = [onEnd](const CommandState& state) { return onEnd(state) && turnsCorner(state); };
  QVector<InputDef> inputs = {
      selectionInput(kAt, QObject::tr("Place On"),
                     SelectKind::Face | SelectKind::Plane | SelectKind::Point | SelectKind::Vertex, 0, 1)
          .withOnPick([shared, role, profile, planeThenPoint](const SelectionItem& item, CommandState& state,
                                                              const CommandContext& context) {
            // A new click: where it was, its snap distance, and what it
            // places fills the panel (mitcad#417). A click on the face
            // picked already places it again there (near the other end, on
            // another zone of the end face) rather than taking it out.
            build::recordPick(kAt, item, state, context);
            state.setChecked(kOffsetTyped, false);
            // A plane for the first part waits for where on it (mitcad#1196).
            if (planeThenPoint && item.kind == SelectKind::Plane && against(*shared, role, state) == Against::Ground) {
              choosePlane(item, state, context);
            } else {
              state.setObject(kOnPlane, {});
            }
            // A face for a ground placement runs along its outward normal
            // by default (mitcad#2000); another pick takes Z for it. Timber
            // keeps its own Direction (lying, as remembered, mitcad#485).
            if (role != QStringLiteral("timber") && against(*shared, role, state) == Against::Ground) {
              if (item.kind == SelectKind::Face) {
                state.setChoice(QStringLiteral("axis"), kFaceNormal);
                qInfo().noquote() << QStringLiteral("BUILD face picked: Direction Face normal%1")
                                         .arg(snapsToFaceCentre(*shared, role, state)
                                                  ? QStringLiteral(", at the face's center along its longest edge")
                                                  : QString());
              } else if (state.choice(QStringLiteral("axis")) == kFaceNormal) {
                state.setChoice(QStringLiteral("axis"), QStringLiteral("z"));
              }
            }
            fillFromClick(*shared, role, profile, state, context);
          },
                      true)
          .withPickRule([shared, role](const CommandState& state) { return pickKinds(*shared, role, state); },
                        [shared, role](const SelectionItem& item, const CommandState& state) {
                          return pickTakes(*shared, role, item, state);
                        })
          .withHiddenConstruction()
          // Shift + click: the pick and Place in one (mitcad#451).
          .withShiftClickApplies()
          .withTooltip(QObject::tr("Where the component goes: a plane, a point, a face, or a profile's side or end")),
      // Icon buttons (mitcad#427), each one's tooltip naming it; Tab steps
      // face, centre, through. On the ground only a typed length or one to
      // a face picked anywhere (mitcad#1630): nothing is in the way there.
      choiceInput(QStringLiteral("length_mode"), QObject::tr("Length"), kLengthButtons, QStringLiteral("face"))
          .withChoiceIcons(kLengthIcons)
          .withChoiceListNames(kLengthNames)
          .withVisible(cut)
          .withTooltip(QObject::tr("How the component's length is found: up to what it meets, typed, or to a face"))
          // In parallel the target's length or a typed one (mitcad#2201);
          // Match target nowhere else.
          .withChoiceOffered([ground, inParallel](const CommandState& state, const QString& mode) {
            if (inParallel(state)) {
              return mode == kMatch || mode == kTyped;
            }
            return mode != kMatch && (!ground(state) || mode == kTyped || mode == kToFace);
          })
          .withTabCycle(kAutoModes)
          .withOnChange([shared](CommandState& state, const CommandContext& context) {
            // Typed from where the auto length is.
            if (state.choice(QStringLiteral("length_mode")) == kTyped) {
              const double shown = shared->preview().second;
              if (std::isfinite(shown) && shown > 0.0) {
                state.setText(QStringLiteral("length"), cmd::lengthText(std::round(shown * 10.0) / 10.0, context));
                state.setValue(QStringLiteral("length"), kNaN);
              }
            }
          }),
      valueInput(QStringLiteral("length"), QObject::tr("Length"), ValueKind::Length, QString())
          .withVisible(cut)
          .withCursorBox()
          .withOnChange([](CommandState& state, const CommandContext&) {
            // Typing a length detaches it from the auto length.
            if (state.choice(QStringLiteral("length_mode")) != kTyped) {
              state.setChoice(QStringLiteral("length_mode"), kTyped);
              qInfo().noquote() << QStringLiteral("BUILD length typed: detached from the auto length");
            }
          })
          .withManipulator([shared](const CommandState& state, const CommandContext&) -> std::optional<Manipulator> {
            // A handle at the free end while the length is a number (typed,
            // or nothing in the way): dragging it types the length.
            if (state.choice(QStringLiteral("length_mode")) != kTyped && shared->previewBound()) {
              return std::nullopt;
            }
            const build::Frame frame = shared->preview().first;
            if (!frame.valid) {
              return std::nullopt;
            }
            return cmd::arrow(frame.origin, frame.z);
          })
          .withTooltip(QObject::tr("The component's length: typed, in the box at the cursor, or dragged by its handle")),
      // To a face (mitcad#1630): shown with its mode, the face then takes
      // the next click; it stays for the next component placed.
      selectionInput(kLengthFace, QObject::tr("To Face"), SelectKind::Face | SelectKind::Plane, 1, 1)
          .withVisible([cut](const CommandState& state) {
            return cut(state) && state.choice(QStringLiteral("length_mode")) == kToFace;
          })
          .withOnPick(
              [](const SelectionItem& item, CommandState&, const CommandContext&) {
                qInfo().noquote() << QStringLiteral("BUILD length to a face: %1").arg(item.logDescription());
              },
              false)
          .withTooltip(QObject::tr("The face, plane or profile end the length ends at, beside the component too")),
      valueInput(kLengthOffset, QObject::tr("Face Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withVisible([cut](const CommandState& state) {
            return cut(state) && state.choice(QStringLiteral("length_mode")) == kToFace;
          })
          .withTooltip(QObject::tr("How far past the face's plane the component ends; negative ends it short")),
      choiceInput(QStringLiteral("axis"), QObject::tr("Direction"), kAxes, QStringLiteral("z"))
          .withChoiceIcons(kAxisIcons)
          .withChoiceListNames(kAxisNames)
          .withVisible(ground)
          // Face normal while a face is picked (mitcad#2000).
          .withChoiceOffered([shared, role](const CommandState& state, const QString& axis) {
            return axis != kFaceNormal || groundFace(*shared, role, state);
          })
          .withTooltip(QObject::tr("The axis the component runs along from where it goes")),
      // On a plane or a face (mitcad#2046).
      valueInput(kGroundOffset, QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withVisible([shared, role](const CommandState& state) { return groundPlaced(*shared, role, state); })
          .withTooltip(QObject::tr("Off the plane or face along its normal; negative goes into it")),
      valueInput(kGroundRotate, QObject::tr("Rotate"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withVisible([shared, role](const CommandState& state) { return groundPlaced(*shared, role, state); })
          .withTooltip(QObject::tr("About the component's axis, at any angle")),
      // On an end (mitcad#417): the click's zone of the end face decides
      // (its inner half straight on, the band along an edge turned towards
      // that edge), or as chosen.
      choiceInput(QStringLiteral("direction"), QObject::tr("Direction"),
                  Choices{{kAuto, QStringLiteral("Auto: by the click")}}, kAuto)
          .withChoices([](const CommandState& state) { return directionChoices(state); })
          .withVisible(onEnd)
          .withTooltip(QObject::tr("On an end: by the click, straight on, or turned to a side of the component it meets")),
      valueInput(QStringLiteral("corner_offset"), QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withVisible(cornered)
          .withOnChange([](CommandState& state, const CommandContext&) {
            // A shared mitre meets only at offset 0.
            if (state.choice(QStringLiteral("mitre")) == QStringLiteral("shared") &&
                cmd::nonZero(state, QStringLiteral("corner_offset"))) {
              state.setChoice(QStringLiteral("mitre"), kAuto);
              qInfo().noquote() << QStringLiteral("BUILD corner offset: the shared mitre goes (it needs offset 0)");
            }
          })
          .withTooltip(QObject::tr("The new component's end from the corner's outer side, positive towards the turn")),
  };
  if (profile) {
    const auto mitred = [onEnd](const CommandState& state) {
      const QString mitre = state.choice(QStringLiteral("mitre"));
      return onEnd(state) && (mitre == QStringLiteral("new") || mitre == QStringLiteral("existing"));
    };
    inputs.append(choiceInput(QStringLiteral("mitre"), QObject::tr("Miter"), kMitres, kAuto)
                      .withChoices([](const CommandState& state) { return mitreChoices(state); })
                      .withVisible([cut, onEnd](const CommandState& state) { return cut(state) && onEnd(state); })
                      .withTooltip(
                          QObject::tr("The end cut: none, shared on the bisector, the new component or the existing one")));
    inputs.append(valueInput(QStringLiteral("mitre_angle"), QObject::tr("Miter Angle"), ValueKind::Angle,
                             QStringLiteral("45 deg"))
                      .withVisible(mitred)
                      .withTooltip(QObject::tr("The end cut's angle from square, on the component Miter cuts")));
  }
  // On a side (mitcad#417): the click fills both; a typed offset moves
  // the part from its reference, a change of From keeps it in place.
  inputs.append(valueInput(QStringLiteral("offset"), QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
                    .withVisible(alongSide)
                    .withOnChange([](CommandState& state, const CommandContext&) {
                      if (!state.checked(kOffsetTyped)) {
                        state.setChecked(kOffsetTyped, true);
                        qInfo().noquote() << QStringLiteral("BUILD side offset typed: from %1")
                                                 .arg(fromText(state.choice(QStringLiteral("from"))));
                      }
                    })
                    .withTooltip(QObject::tr("The distance from the reference From names; 0 is flush, or centered")));
  inputs.append(choiceInput(QStringLiteral("from"), QObject::tr("From"), kSideFroms, QStringLiteral("a"))
                    .withVisible(alongSide)
                    // In parallel no Middle of Gap (mitcad#2201).
                    .withChoiceOffered([inParallel](const CommandState& state, const QString& from) {
                      return !inParallel(state) || from != QStringLiteral("gap");
                    })
                    .withOnChange([shared](CommandState& state, const CommandContext& context) {
                      keepPlace(*shared, state, context);
                    })
                    .withTooltip(QObject::tr("What the offset is measured from; the component stays bound to it when "
                                             "what it is on changes length")));
  // In parallel (mitcad#2201): centred on the side picked, or on its slot
  // nearest the click.
  inputs.append(choiceInput(kAcross, QObject::tr("Across"), kAcrosses, QStringLiteral("middle"))
                    .withVisible(inParallel)
                    .withTooltip(QObject::tr("Centered on the side, or its cross-section's center on the slot "
                                             "nearest the click")));
  // On a part's side or end; on a plane or a face Rotate takes any angle
  // (kGroundRotate, mitcad#2046). In parallel it turns the face that rests
  // on the side (mitcad#2201).
  inputs.append(choiceInput(QStringLiteral("rotate"), QObject::tr("Rotate"), kRotations, QStringLiteral("0"))
                    .withVisible(onPart)
                    .withTooltip(QObject::tr("About the component's axis, in 90 degree steps")));
  if (profile) {
    // On a side (mitcad#444): a brace leaning along the part it stands on,
    // its foot cut to lie on the side; dragged by the arc at the foot, its
    // angle in the box at the cursor while the arc is dragged.
    inputs.append(valueInput(QStringLiteral("tilt"), QObject::tr("Tilt"), ValueKind::Angle, QStringLiteral("0 deg"))
                      .withVisible([cut, onSide](const CommandState& state) { return cut(state) && onSide(state); })
                      .withCursorBox()
                      .withManipulator([shared](const CommandState&, const CommandContext&) -> std::optional<Manipulator> {
                        const Shared::Foot foot = shared->shownFoot();
                        if (!foot.valid) {
                          return std::nullopt;
                        }
                        // Turning about the slot's cross axis: 0 upright,
                        // positive towards end B of the part it is on.
                        const gp_Vec across = gp_Vec(foot.normal).Crossed(gp_Vec(foot.along));
                        if (across.Magnitude() < 1e-9) {
                          return std::nullopt;
                        }
                        Manipulator handle = cmd::ring(foot.point, gp_Dir(across));
                        handle.reference = foot.normal;
                        return handle;
                      })
                      .withTooltip(
                          QObject::tr("The lean along the component it stands on, up to 80 degrees; 0 stands square")));
  }
  inputs.append(flipInput(QStringLiteral("flip"), QObject::tr("Flip")).withVisible(flips));
  if (role == QStringLiteral("linear")) {
    // A carriage's travel on its rail (mitcad#2088); empty: flush with
    // the rail's ends.
    const auto slides = [shared, onPart](const CommandState& state) {
      return onPart(state) && slidesOnMate(*shared, state);
    };
    inputs.append(valueInput(kTravelMin, QObject::tr("Min"), ValueKind::Length, QString())
                      .withVisible(slides)
                      .withAuto(travelDefault(false))
                      .withTooltip(QObject::tr("How near the rail's End A the component may slide, from End A; "
                                               "empty: flush with End A")));
    inputs.append(valueInput(kTravelMax, QObject::tr("Max"), ValueKind::Length, QString())
                      .withVisible(slides)
                      .withAuto(travelDefault(true))
                      .withTooltip(QObject::tr("How far from the rail's End A the component may slide; empty: flush with End B")));
  }
  // Placement as icon buttons (mitcad#427: shown directly, no More), once
  // the design has a part to go on; each button's tooltip names it.
  inputs.append(choiceInput(QStringLiteral("place"), QObject::tr("Placement"), kPlaces, QStringLiteral("auto"))
                    .withChoiceIcons(kPlaceIcons)
                    .withChoiceListNames(kPlaceNames)
                    .withVisible([shared, role](const CommandState&) { return shared->hasTargets(role); })
                    .withTooltip(QObject::tr("What a click in Place On places the component on; Automatic: by "
                                             "where the click is"))
                    // Parallel is Profile's (mitcad#2201).
                    .withChoiceOffered([role](const CommandState&, const QString& place) {
                      return place != kParallel || role == QStringLiteral("profile");
                    })
                    .withOnChange([shared, role](CommandState& state, const CommandContext& context) {
                      // In parallel the length matches the target and the
                      // profile is flush with its end A by default;
                      // elsewhere Match target is no mode (mitcad#2201).
                      const QString mode = state.choice(QStringLiteral("length_mode"));
                      if (state.choice(QStringLiteral("place")) == kParallel) {
                        if (mode != kTyped) {
                          state.setChoice(QStringLiteral("length_mode"), kMatch);
                        }
                        state.setChoice(QStringLiteral("from"), QStringLiteral("a"));
                        state.setText(QStringLiteral("offset"), cmd::lengthText(0.0, context));
                        state.setValue(QStringLiteral("offset"), kNaN);
                        state.setChecked(kOffsetTyped, false);
                        qInfo().noquote() << QStringLiteral("BUILD placement parallel: length %1")
                                                 .arg(state.choice(QStringLiteral("length_mode")));
                      } else if (mode == kMatch) {
                        state.setChoice(QStringLiteral("length_mode"), QStringLiteral("face"));
                      }
                      // What the pick takes changes with it: a pick it no
                      // longer takes is picked again.
                      const Selection& items = state.items(kAt);
                      if (!items.isEmpty() && !pickTakes(*shared, role, items.first(), state)) {
                        state.setItems(kAt, {});
                        state.setObject(QStringLiteral("at_pick"), {});
                        state.setObject(kOnPlane, {});
                      }
                    }));
  if (role == QStringLiteral("profile")) {
    // How it is joined to the profile it meets (mitcad#7472); on a plane or
    // a face it meets none.
    inputs += connectionInputs(shared, commandOf(role),
                               [shared](const CommandState&) { return shared->shownJoining().meets; });
    inputs.append(checkInput(kBothEnds, QObject::tr("Both Ends"), true)
                      .withVisible([shared](const CommandState& state) {
                        const Shared::Joining joining = shared->shownJoining();
                        return joining.otherEnd && chosenConnection(*shared, state, joining.meets).has_value();
                      })
                      .withTooltip(QObject::tr("Joins the profile's other end too, to the profile it meets there")));
  }
  return inputs;
}

// Places a part (build_place with the fields): logs it, shows its warnings
// (else `note`: why its connection was left out), and readies the panel for
// the next one (picked again; the part stays).
bool placeNow(Shared& shared, DocumentHost& host, const QString& role, const Part& part, QJsonObject command,
              const QString& lengthNote, CommandState& state, const CommandContext& context,
              const QString& note = QString()) {
  command.insert(QStringLiteral("cmd"), QStringLiteral("build_place"));
  QJsonObject result;
  if (!host.runModelCommand(command, &result)) {
    return false;
  }
  const QStringList warnings = warningsOf(result);
  // A spacing set (mitcad#478): its count.
  const QJsonValue count = result.value(QStringLiteral("count"));
  // A set fastened to its hosts (mitcad#497): the junctions fastened.
  const QJsonValue fastened = result.value(QStringLiteral("fasteners"));
  // Profiles along sketch lines (mitcad#1965): their count.
  const bool onLines = result.contains(QStringLiteral("members"));
  QString set = !count.isDouble() ? QString()
                : onLines         ? QStringLiteral("; %1 profile(s) along sketch lines").arg(count.toInt())
                                  : QStringLiteral("; a set of %1").arg(count.toInt());
  // The profiles placed earlier that they were joined to (mitcad#7751).
  const qsizetype joined = result.value(QStringLiteral("existing")).toArray().size();
  if (joined > 0) {
    set += QStringLiteral(", joined to %1 existing").arg(joined);
  }
  if (fastened.isDouble()) {
    set += QStringLiteral(", %1 junction(s) fastened").arg(fastened.toInt());
  }
  qInfo().noquote() << QStringLiteral("Placed %1 as %2 (%3), length %4%5%6")
                           .arg(part.name, str(result, "name"), str(result, "occurrence"), lengthNote, set,
                                warnings.isEmpty() ? QString() : QStringLiteral("; ") + logname::text(warnings.join(QStringLiteral("; "))));
  if (const QJsonArray connected = result.value(QStringLiteral("connections")).toArray(); !connected.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Placed with %1 connection(s), leading component(s) %2")
                             .arg(connected.size())
                             .arg(QString::fromUtf8(QJsonDocument(connected).toJson(QJsonDocument::Compact)));
  }
  if (!warnings.isEmpty()) {
    // Those of the connections with their places (mitcad#7472).
    host.showPlacedStatus(warnings.join(QLatin1Char(' ')), NoticeLevel::Warning,
                          noticePlaces(result.value(QStringLiteral("notices")).toArray()));
  } else if (!note.isEmpty()) {
    host.showStatus(note, NoticeLevel::Warning);
  }
  // The next one: picked again; the part stays; nothing previewed before
  // the click (mitcad#513).
  state.setChecked(kPlacedOne, true);
  state.setItems(kAt, {});
  state.setObject(QStringLiteral("at_pick"), {});
  state.setObject(kOnPlane, {});
  state.setObject(kHoverPick, {});
  state.setObject(kEndPick, {});
  state.setChecked(kOffsetTyped, false);
  // A sketch's section (mitcad#5762) is no catalog part to start with next
  // time; the region stays picked for the next one.
  if (part.section.isEmpty()) {
    shared.lastPart.insert(role, part.key);
  }
  if (role == QStringLiteral("timber")) {
    shared.timber.part = part.key; // mitcad#485
  }
  shared.catalog.refresh(role, context); // its source is the design's now
  shared.refreshDesign(context);
  return true;
}

// --- Profile along sketch lines (mitcad#1965; app/COMMANDS.md, Profile)
//
// Profile's Method: By clicks (the placements above) or Along sketch
// lines: the sketch lines (or whole sketches) picked get one profile each,
// following its line, its section aligned to it; the corners mitered (an
// L) and butted (a T) (build_place with `lines`).

const QString kProfileHow = QStringLiteral("profile_how");
const QString kByClicks = QStringLiteral("click");
const QString kAlongLines = QStringLiteral("lines");
const Choices kProfileHows = {{kByClicks, QStringLiteral("By clicks: on a plane, a face, a side or an end")},
                              {kAlongLines, QStringLiteral("Along sketch lines: a profile on each line")}};
const QString kLinesPick = QStringLiteral("lines_pick");
const QString kLinesChain = QStringLiteral("lines_chain");
const QString kLinesAlign = QStringLiteral("lines_align");
const QString kLinesCorners = QStringLiteral("lines_corners");
// The inspection's points of the section to align by (alignTargets).
const QString kAlignPoints = QStringLiteral("align_points");
// Corners also with the profiles placed earlier along lines of the same
// sketch (mitcad#7751); off at first, for a shared miter cuts those too.
const QString kLinesExisting = QStringLiteral("lines_existing");
// Corners (mitcad#2200): the L's mitered, butted (the line picked first runs
// through) or left square, as icon buttons, their labels the tooltips; the
// T's stop at the other profile's near side unless Square.
const QString kCornersMitre = QStringLiteral("mitre");
const QString kCornersButt = QStringLiteral("butt");
const QString kCornersSquare = QStringLiteral("none");
const Choices kLinesCornerKinds = {
    {kCornersMitre, QStringLiteral("Miter: the ends that meet cut on the bisector, to the outer corner")},
    {kCornersButt, QStringLiteral("Butt: the line picked first runs through, the other stops at its side")},
    {kCornersSquare, QStringLiteral("Square: every end as drawn")}};
// (InputDef::choiceListNames, as kPlaceNames.)
const QHash<QString, QString> kLinesCornerNames = {
    {kCornersMitre, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Miter"))},
    {kCornersButt, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Butt"))},
    {kCornersSquare, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Square"))}};
const QHash<QString, QString> kLinesCornerIcons = {{kCornersMitre, QStringLiteral("build-joint-mitre")},
                                                   {kCornersButt, QStringLiteral("build-joint-butt")},
                                                   {kCornersSquare, QStringLiteral("build-joint-square")}};
const Choices kLineAligns ={{QStringLiteral("center"), QStringLiteral("Centered on the line")},
                             {QStringLiteral("above"), QStringLiteral("On top of the sketch plane")},
                             {QStringLiteral("below"), QStringLiteral("Under the sketch plane")},
                             {QStringLiteral("left_above"), QStringLiteral("Corner: left, on top")},
                             {QStringLiteral("right_above"), QStringLiteral("Corner: right, on top")},
                             {QStringLiteral("left_below"), QStringLiteral("Corner: left, under")},
                             {QStringLiteral("right_below"), QStringLiteral("Corner: right, under")}};

bool alongLines(const CommandState& state) { return state.choice(kProfileHow) == kAlongLines; }

// build_preview's answer of the fields and, `shaped`, its bodies; below.
struct Previewed {
  QJsonObject answer;
  TopoDS_Shape shape;
  QString error;
};
Previewed previewOf(QJsonObject fields, const CommandContext& context, bool shaped = true);

// The inspection and the placing of profiles along sketch lines, below.
Inspection inspectLines(const SharedPtr& shared, const CommandState& state, const CommandContext& context);
bool placeLines(const SharedPtr& shared, DocumentHost& host, CommandState& state, const CommandContext& context);

// Align picked in the view (mitcad#7752): a pick target at each point of
// the first profile's section that an alignment puts on its line, where the
// preview shows it (build_preview's `align_points`), the element its place
// in Align's list; a click on one chooses that alignment for every line.
std::vector<Manipulator> alignTargets(const CommandState& state, const QJsonObject& report) {
  std::vector<Manipulator> targets;
  const QString chosen = state.choice(kLinesAlign).isEmpty() ? QStringLiteral("center") : state.choice(kLinesAlign);
  for (const QJsonValue& value : report.value(kAlignPoints).toArray()) {
    const QJsonObject point = value.toObject();
    const QString align = str(point, "align");
    const auto option = std::find_if(kLineAligns.begin(), kLineAligns.end(),
                                     [&align](const auto& each) { return each.first == align; });
    const std::optional<gp_Pnt> at = pointFrom(point.value(QStringLiteral("at")));
    if (option == kLineAligns.end() || !at) {
      continue;
    }
    Manipulator target;
    target.kind = Manipulator::Kind::Toggle;
    target.origin = *at;
    target.element = static_cast<int>(option - kLineAligns.begin());
    target.on = align == chosen;
    target.target = cmd::shownLabel(kLineAligns, align);
    targets.push_back(target);
  }
  return targets;
}

void pickAlign(int element, CommandState& state) {
  if (element < 0 || element >= kLineAligns.size()) {
    return;
  }
  state.setChoice(kLinesAlign, kLineAligns.at(element).first);
  qInfo().noquote() << QStringLiteral("BUILD profile align picked in the view: %1").arg(state.choice(kLinesAlign));
}

// Profile's inputs of Along sketch lines; the placement inputs by clicks
// hidden with it, but Rotate and Flip, which it shares.
void addLineInputs(QVector<InputDef>& inputs) {
  for (InputDef& input : inputs) {
    if (input.id == kProfileHow) {
      continue;
    }
    const std::function<bool(const CommandState&)> own = input.visible;
    if (input.id == QStringLiteral("rotate") || input.id == QStringLiteral("flip")) {
      input.visible = [own](const CommandState& state) { return alongLines(state) || !own || own(state); };
    } else if (input.id == kAt || input.id == QStringLiteral("length_mode") || input.id == QStringLiteral("length") ||
               input.id == kLengthFace || input.id == kLengthOffset || input.id == QStringLiteral("axis") ||
               input.id == QStringLiteral("direction") || input.id == QStringLiteral("corner_offset") ||
               input.id == QStringLiteral("mitre") || input.id == QStringLiteral("mitre_angle") ||
               input.id == QStringLiteral("offset") || input.id == QStringLiteral("from") ||
               input.id == QStringLiteral("tilt") || input.id == QStringLiteral("place")) {
      input.visible = [own](const CommandState& state) { return !alongLines(state) && (!own || own(state)); };
    }
  }
  const auto lines = [](const CommandState& state) { return alongLines(state); };
  InputDef linesPick =
      selectionInput(kLinesPick, QObject::tr("Lines"), SelectKind::SketchCurve | SelectKind::Sketch, 1, 0)
          .withVisible(lines)
          .withOnPick(
              [](const SelectionItem& item, CommandState&, const CommandContext&) {
                qInfo().noquote() << QStringLiteral("BUILD profile along sketch lines: %1 picked").arg(item.logDescription());
              },
              false)
          .withTooltip(QObject::tr("The sketch lines the profiles go along, or a whole sketch from the Browser"));
  // Not Profile's first selection, though it comes first in the panel: a
  // face or a plane selected before the command is still where the part
  // goes (At), and the view's context menu still offers Profile for it.
  linesPick.notPrimary = true;
  QVector<InputDef> added = {
      linesPick,
      checkInput(kLinesChain, QObject::tr("Chain"), false)
          .withVisible(lines)
          .withTooltip(QObject::tr("Adds the lines joined end to end to the picked ones")),
      choiceInput(kLinesAlign, QObject::tr("Align"), kLineAligns, QStringLiteral("center"))
          .withVisible(lines)
          .withToggles([](const CommandState& state, const CommandContext&, const QJsonObject& report) {
            return alignTargets(state, report);
          })
          .withOnToggle([](int element, CommandState& state) { pickAlign(element, state); })
          .withTooltip(QObject::tr("How each profile's section sits on its line: choose here or click a point in the view")),
      choiceInput(kLinesCorners, QObject::tr("Corners"), kLinesCornerKinds, kCornersMitre)
          .withChoiceIcons(kLinesCornerIcons)
          .withChoiceListNames(kLinesCornerNames)
          .withVisible(lines)
          .withTooltip(QObject::tr("Where a line ends on another one's side, it stops at that side unless Square")),
      checkInput(kLinesExisting, QObject::tr("Include Existing Profiles"), false)
          .withVisible(lines)
          .withTooltip(QObject::tr("Corners also joins profiles placed earlier on the same sketch; it can cut them")),
  };
  // After Method and Place On (hidden along lines), before the other
  // placement inputs by clicks: Place On stays the first selection input,
  // the one a face picked before the command fills and the view's context
  // menu offers Profile by (mitcad#494; mitcad#2024).
  int at = 0;
  while (at < inputs.size() && inputs[at].id != kAt) {
    ++at;
  }
  at = at < inputs.size() ? at + 1 : static_cast<int>(inputs.size());
  for (int i = 0; i < added.size(); ++i) {
    inputs.insert(at + i, added[i]);
  }
}

CommandDef placeCommand(const SharedPtr& shared, DocumentHost& host, const QString& role) {
  const bool profile = role == QStringLiteral("profile");
  CommandDef def;
  def.id = profile ? QStringLiteral("build.profile") : QStringLiteral("build.linear");
  def.name = profile ? QObject::tr("Profile") : QObject::tr("Linear Component");
  def.icon = profile ? QStringLiteral("build-profile") : QStringLiteral("build-linear");
  def.tooltip = profile ? QObject::tr("Places slot profiles; their length runs to the component in the way")
                        : QObject::tr("Places rails, carriages, bearings and motor plates");
  def.keywords = profile ? QStringList{QStringLiteral("aluminium"), QStringLiteral("extrusion"), QStringLiteral("frame"),
                                       QStringLiteral("slot"), QStringLiteral("build")}
                         : QStringList{QStringLiteral("rail"), QStringLiteral("carriage"), QStringLiteral("guide"),
                                       QStringLiteral("bearing"), QStringLiteral("nema"), QStringLiteral("build")};
  def.okLabel = QObject::tr("Place");
  def.repeats = true;
  // Repeat keeps a side's offset typed only when it was typed at the OK
  // (mitcad#1845): one a click filled is filled by the next click.
  def.repeatState = {kOffsetTyped};
  // A slot profile or a rail is of no timber member's system: on a member's
  // face the view's context menu offers it under More (mitcad#494).
  def.completes = [&host](const Selection& selection) {
    return std::none_of(selection.begin(), selection.end(), [&host](const SelectionItem& item) {
      const std::optional<BuildPart> part = build::partOf(item, host.model());
      return part && part->isTimber();
    });
  };
  def.inputs = pickerInputs(shared, role);
  if (profile) {
    // Custom Sketch Profile (mitcad#5762) right below Component: on, a
    // closed region of a sketch is the section and Component stays shown
    // but off, so one source is active at a time.
    for (InputDef& input : def.inputs) {
      if (input.id == kPart) {
        input.enabled = [](const CommandState& state) { return !state.checked(kSketchSection); };
      }
    }
    def.inputs += sectionInputs(QStringLiteral("BUILD profile"),
                                [shared](CommandState& state, const CommandContext& context) {
                                  followPart(*shared, state, context);
                                });
    // Method (mitcad#1965): by clicks, or along sketch lines.
    def.inputs.append(choiceInput(kProfileHow, QObject::tr("Method"), kProfileHows, kByClicks)
                          .withTooltip(QObject::tr("Where the profiles go: by clicks, or one along each sketch line")));
  }
  def.inputs += placementInputs(shared, role, profile, true);
  if (profile) {
    addLineInputs(def.inputs);
    // Another component, or lines picked: the connection chosen last where
    // such profiles meet (mitcad#7472).
    const auto follow = [shared](CommandState& state) {
      Part part;
      if (chosenPart(*shared, state, part)) {
        followConnection(*shared, state, build::meetingOf(part));
      }
    };
    for (InputDef& input : def.inputs) {
      if (input.id == kPart) {
        input.onChange = [own = input.onChange, follow](CommandState& state, const CommandContext& context) {
          if (own) {
            own(state, context);
          }
          follow(state);
        };
      } else if (input.id == kLinesPick) {
        input.onPick = [own = input.onPick, follow](const SelectionItem& item, CommandState& state,
                                                    const CommandContext& context) {
          if (own) {
            own(item, state, context);
          }
          follow(state);
        };
      }
    }
    // Connection and Both Ends show once the preview says what is met.
    def.inspected = [shared](const Inspection&) { return shared->takeFreshJoining(); };
  }
  def.init = [shared, role](CommandState& state, const CommandContext& context) {
    startPicker(*shared, role, state, context);
    qInfo().noquote() << QStringLiteral("BUILD %1 adds to %2%3")
                             .arg(role, build::buildHost(context).name,
                                  shared->hasTargets(role) ? QString() : QStringLiteral(" (a ground placement)"));
    if (PartPicker* picker = pinnedPicker(*shared)) {
      picker->ask(roleRequest(*shared, role, state));
    }
  };
  def.ended = pickerEnded(shared, def.id);
  def.inspect = [shared, role, profile](const CommandState& state, const CommandContext& context) {
    if (profile && alongLines(state)) {
      return inspectLines(shared, state, context);
    }
    return inspectPlacement(shared, role, state, context, profile);
  };
  def.previewMarkers = markersOf;
  // The mouse on a side or an end face shows only the face a click picks;
  // the preview stays the click's (mitcad#508: following the mouse lagged).
  def.hoverPreview = [shared, role](const SelectionItem& item, CommandState& state, const CommandContext&) {
    if (!alongLines(state)) {
      hoverPickOnly(*shared, role, item, state);
    }
    return false;
  };
  // A chosen plane (mitcad#1196): the preview follows the mouse on it, the
  // next click places the part there; Esc takes the plane out again.
  def.cursorPlane = [](const CommandState& state) { return awaitedPlane(state); };
  def.cursorPlaneMoved = [](const std::optional<gp_Pnt>& point, CommandState& state, const CommandContext&) {
    return followOnPlane(point, state);
  };
  def.cursorPlaneClicked = [](const gp_Pnt& point, CommandState& state, const CommandContext&) {
    return placeOnPlane(point, state);
  };
  def.escape = [](CommandState& state, const CommandContext&) {
    if (!awaitsPoint(state)) {
      return false;
    }
    qInfo().noquote() << QStringLiteral("BUILD plane choice taken out (Esc): %1").arg(state.items(kAt).first().logDescription());
    state.setItems(kAt, {});
    state.setObject(kAtPick, {});
    state.setObject(kOnPlane, {});
    return true;
  };
  def.apply = [shared, &host, role, profile](CommandState& state, const CommandContext& context) {
    // Along sketch lines (mitcad#1965).
    if (profile && alongLines(state)) {
      return placeLines(shared, host, state, context);
    }
    Part part;
    if (!chosenPart(*shared, state, part)) {
      host.showStatus(noPartsText(*shared, role, state), NoticeLevel::Error);
      return false;
    }
    // Enter (or Place) before the click on a chosen plane: at the plane's
    // origin, wherever the preview follows the mouse (mitcad#1196).
    CommandState placing = state;
    if (awaitsPoint(state)) {
      placing.setObject(kAtPick, QJsonObject{{QStringLiteral("item"), state.items(kAt).first().logDescription()}});
      qInfo().noquote() << QStringLiteral("BUILD on %1: placed at its origin").arg(state.items(kAt).first().logDescription());
    }
    const Placement placed = placement(*shared, role, placing, context, part, profile);
    if (!placed.problem.isEmpty()) {
      host.showStatus(placed.problem, NoticeLevel::Error);
      return false;
    }
    if (!profile || !connectionChosen(state)) {
      return placeNow(*shared, host, role, part, placed.fields, placed.lengthNote, state, context);
    }
    // With its connection where it goes now (a Shift+click places before
    // the preview followed it), else without, saying why (mitcad#7472).
    const Previewed plain = previewOf(placed.fields, context, false);
    const Joined joined =
        joinedOf(*shared, state, plain.answer.value(QStringLiteral("meets")).toObject(), placed.fields, context);
    const QString left =
        joined.answer.isEmpty() ? build::noticeTexts(joined.notices).join(QLatin1Char(' ')) : QString();
    return placeNow(*shared, host, role, part, joined.fields, placed.lengthNote, state, context, left);
  };
  return def;
}

// --- Timber (mitcad#478; app/COMMANDS.md, "Timber")
//
// The BUILD tab's TIMBER group (mitcad#520): Timber for loose members,
// Wall and Floor / Roof for frames (below, "Timber frames"). A timber
// member is mostly drawn from point to point and repeated at a spacing
// (studs at 600, joists at 400, deck boards with a gap), which Profile's
// slot clicks do not need. Timber drives the same model commands as
// Profile (build_place with `to`, `lie` and `spacing`; reference/build.md, "BUILD:
// timber construction"); the group's pickers list timber only, Profile's
// none. Timber's modes:
//
//   On a member as Profile places: on a side or an end (a free offset, no
//               slot grid), or on a plane (the first one); the default
//               (mitcad#485).
//   Spacing     repeated: between two members (on a member's side, its
//               length bound to the member it meets) or over the picked
//               supporting faces (a board row), at a centre distance or with
//               a gap.
//   Two points  a member from a click to a second click (mitcad#485: the
//               points give its length; nothing follows the mouse); snapped
//               to the ends, the sides and the centre lines of the other
//               members; flat or on edge.
//   Along an edge  a member along a straight edge, lying on the face
//               beside it, flush with the edge (mitcad#1814): Inset, Start,
//               End and Lift move it; it follows the body the edge is on
//               (build_place with `along`).

const QString kTimberRole = QStringLiteral("timber");
// The TIMBER group's commands (mitcad#520).
const QString kTimberCommand = QStringLiteral("build.timber");
const QString kWallCommand = QStringLiteral("build.wall");
const QString kFloorRoofCommand = QStringLiteral("build.floor_roof");
const QString kHow = QStringLiteral("how");
const QString kPoints = QStringLiteral("points");
const QString kOnMember = QStringLiteral("member");
const QString kSpacing = QStringLiteral("spacing");
// Along an edge (mitcad#1814): the edge, the face it lies on, the offsets.
const QString kAlong = QStringLiteral("along");
const QString kAlongEdge = QStringLiteral("along_edge");
const QString kAlongFace = QStringLiteral("along_face");
const QString kAlongInset = QStringLiteral("along_inset");
const QString kAlongStart = QStringLiteral("along_start");
const QString kAlongEnd = QStringLiteral("along_end");
const QString kAlongLift = QStringLiteral("along_lift");
// The buttons' order (mitcad#485): On a member first, Two points, then
// Along an edge (mitcad#1814).
const Choices kHows = {{kOnMember, QStringLiteral("On a member's side or end, or on a plane")},
                       {kSpacing, QStringLiteral("Spacing: repeated at a center distance, or a board row with a gap")},
                       {kPoints, QStringLiteral("Two points: from a click to a second click")},
                       {kAlong, QStringLiteral("Along an edge: on a face, flush with its edge")}};
// (InputDef::choiceListNames, as kPlaceNames.)
const QHash<QString, QString> kHowNames = {
    {kOnMember, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "On a member or plane"))},
    {kSpacing, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Spacing"))},
    {kPoints, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Two points"))},
    {kAlong, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Along an edge"))}};
const QHash<QString, QString> kHowIcons = {{kPoints, QStringLiteral("build-timber-points")},
                                           {kOnMember, QStringLiteral("build-place-auto")},
                                           {kSpacing, QStringLiteral("build-timber-spacing")},
                                           {kAlong, QStringLiteral("build-timber-edge")}};
const QString kStart = QStringLiteral("start");
const QString kEndPoint = QStringLiteral("end");
const QString kLie = QStringLiteral("lie");
const Choices kLies = {{QStringLiteral("flat"), QStringLiteral("Flat")}, {QStringLiteral("edge"), QStringLiteral("On edge")}};
const QString kOver = QStringLiteral("over");
const QString kBetween = QStringLiteral("side");
const QString kOverFaces = QStringLiteral("faces");
const Choices kOvers = {{kBetween, QStringLiteral("Between two members: on a member's side, to the member it meets")},
                        {kOverFaces, QStringLiteral("Over the supporting faces: a board row, battens")}};
const QString kFaces = QStringLiteral("faces");
const QString kSpacingMode = QStringLiteral("spacing_mode");
const QString kCentre = QStringLiteral("centre");
const QString kGap = QStringLiteral("gap");
const Choices kSpacingModes = {{kCentre, QStringLiteral("Center distance")}, {kGap, QStringLiteral("Gap: a board row")}};
const QString kDistance = QStringLiteral("distance");
const QString kFit = QStringLiteral("fit");
const Choices kFits = {{QStringLiteral("cut"), QStringLiteral("The last board cut to what is left")},
                       {QStringLiteral("spread"), QStringLiteral("The gaps spread evenly")}};
// The snap distance without a view's (an inspection on the model's worker).
constexpr double kDefaultSnap = 10.0;

// A member of the design as the snaps see it (a timber member or a
// profile): its occurrence path, where it places the member, its length
// and its section (0 when unknown) about its axis (its component's +Z).
struct Member {
  QString path;
  gp_Trsf world;
  double length = 0.0;
  double width = 0.0;  // along its X
  double height = 0.0; // along its Y
};

QVector<Member> membersOf(const Shared& shared) {
  QVector<Member> members;
  for (const BuildPart& part : shared.designParts()) {
    if (part.role != QStringLiteral("profile") || !std::isfinite(part.length) || part.length <= 0.0) {
      continue;
    }
    // The section of its source's row in the catalog, when it is there.
    double width = 0.0;
    double height = 0.0;
    for (const QString& role : {kTimberRole, QStringLiteral("profile")}) {
      for (const Part& known : shared.catalog.parts(role)) {
        if (known.source == part.source && (known.config == part.config || width <= 0.0) && known.sectionWidth() > 0.0) {
          width = known.sectionWidth();
          height = known.sectionHeight();
        }
      }
    }
    for (const auto& placed : shared.placementsOf(part.component)) {
      members.append({placed.first, placed.second, part.length, width, height});
    }
  }
  return members;
}

// The member an occurrence path is in (the longest path it starts with).
std::optional<Member> memberAt(const QVector<Member>& members, const QString& occurrence) {
  std::optional<Member> found;
  for (const Member& member : members) {
    if ((occurrence == member.path || occurrence.startsWith(member.path + QLatin1Char('/'))) &&
        (!found || member.path.size() > found->path.size())) {
      found = member;
    }
  }
  return found;
}

// A point snapped to the members (mitcad#478): to an end's middle within
// `distance`, else to the nearest of their centre lines and their sides'
// centre lines; `kind` says which ("end", "centre line", "side"), empty
// when none is that near.
struct Snapped {
  gp_Pnt point;
  QString kind;
};

Snapped snapToMembers(const QVector<Member>& members, const gp_Pnt& point, double distance) {
  Snapped best{point, QString()};
  double nearest = distance;
  for (const Member& member : members) {
    for (const double z : {0.0, member.length}) {
      const gp_Pnt end = gp_Pnt(0.0, 0.0, z).Transformed(member.world);
      const double d = point.Distance(end);
      if (d <= nearest) {
        nearest = d;
        best = {end, QStringLiteral("end")};
      }
    }
  }
  if (!best.kind.isEmpty()) {
    return best;
  }
  for (const Member& member : members) {
    const gp_Dir axis = gp_Dir(0.0, 0.0, 1.0).Transformed(member.world);
    QVector<std::pair<gp_Pnt, QString>> lines{{gp_Pnt(0.0, 0.0, 0.0), QStringLiteral("center line")}};
    if (member.width > 0.0 && member.height > 0.0) {
      lines.append({gp_Pnt(member.width / 2.0, 0.0, 0.0), QStringLiteral("side")});
      lines.append({gp_Pnt(-member.width / 2.0, 0.0, 0.0), QStringLiteral("side")});
      lines.append({gp_Pnt(0.0, member.height / 2.0, 0.0), QStringLiteral("side")});
      lines.append({gp_Pnt(0.0, -member.height / 2.0, 0.0), QStringLiteral("side")});
    }
    for (const auto& line : lines) {
      const gp_Pnt origin = line.first.Transformed(member.world);
      const double t = std::clamp(gp_Vec(origin, point).Dot(gp_Vec(axis)), 0.0, member.length);
      const gp_Pnt on = origin.Translated(gp_Vec(axis) * t);
      const double d = point.Distance(on);
      if (d <= nearest) {
        nearest = d;
        best = {on, line.second};
      }
    }
  }
  return best;
}

// The plane an item lies in, in the design: a datum plane (moved by its
// occurrence) or a planar face (its outward normal); none for points.
std::optional<cmd::PlaneFrame> planeOfItem(const SelectionItem& item, const CommandContext& context) {
  std::optional<cmd::PlaneFrame> frame = cmd::frameOf(item, context);
  if (frame && item.kind == SelectKind::Plane && !item.occurrence.isEmpty()) {
    if (const std::optional<gp_Trsf> placed = build::worldOf(item.occurrence, context)) {
      frame->origin.Transform(*placed);
      frame->normal.Transform(*placed);
      frame->x.Transform(*placed);
      frame->y.Transform(*placed);
    }
  }
  return frame;
}

// A direction of the design in the BUILD host's coordinates.
gp_Vec vectorInHost(const gp_Vec& world, const CommandContext& context) {
  const QString path = build::buildHost(context).path;
  if (path.isEmpty()) {
    return world;
  }
  const std::optional<gp_Trsf> placement = build::worldOf(path, context);
  return placement ? world.Transformed(placement->Inverted()) : world;
}

QJsonArray vectorJson(const gp_Vec& vector) { return QJsonArray{vector.X(), vector.Y(), vector.Z()}; }

// How many members a set lays out (reference/build.md, *Spacing sets*), for the
// panel: over `span` with `width` along the set; 0 when it cannot say.
// Boards that join (`cover` above 0, mitcad#477) step by their cover width
// with no gap.
int setCount(const QString& mode, double distance, const QString& fit, double span, double width, double cover = 0.0) {
  constexpr double kTolerance = 1e-6;
  if (!(width > 0.0) || !(span >= width - kTolerance) || !std::isfinite(distance)) {
    return 0;
  }
  if (mode == kGap && cover > kTolerance && cover <= width + kTolerance) {
    return std::max(1, static_cast<int>(std::ceil((span - (width - cover)) / cover - kTolerance)));
  }
  if (mode == kGap) {
    const double step = width + std::max(distance, 0.0);
    return fit == QStringLiteral("spread") ? std::max(1, static_cast<int>(std::floor((span + distance) / step + kTolerance)))
                                           : std::max(1, static_cast<int>(std::ceil(span / step - kTolerance)));
  }
  if (!(distance > 0.0)) {
    return 0;
  }
  const double free = span - width;
  return free <= kTolerance ? 1 : static_cast<int>(std::ceil(free / distance - kTolerance)) + 1;
}

QString howOf(const CommandState& state) {
  const QString how = state.choice(kHow);
  return how == kSpacing || how == kPoints || how == kAlong ? how : kOnMember;
}

// Whether the panel places as Profile does: on a member, or a set between
// two members.
bool placesOnMember(const CommandState& state) {
  const QString how = howOf(state);
  return how == kOnMember || (how == kSpacing && state.choice(kOver) != kOverFaces);
}

// The spacing's fields for build_place (reference/build.md, *Spacing sets*).
QJsonObject spacingFields(const CommandState& state) {
  const QString mode = state.choice(kSpacingMode).isEmpty() ? kCentre : state.choice(kSpacingMode);
  QJsonObject spacing{{QStringLiteral("mode"), mode}, {QStringLiteral("distance"), state.expression(kDistance)}};
  if (mode == kGap) {
    spacing.insert(QStringLiteral("fit"), state.choice(kFit).isEmpty() ? QStringLiteral("cut") : state.choice(kFit));
  }
  return spacing;
}

// The members' width along a set: a flat board's larger side, an edge
// one's smaller.
double widthAcross(const Part& part, const QString& lie) {
  const double w = part.sectionWidth();
  const double t = part.sectionHeight();
  return lie == QStringLiteral("edge") ? std::min(w, t) : std::max(w, t);
}

// A member by two points (mitcad#485): build_place's fields (`at`, `to`,
// `lie`; the points give the length), the points in the design with the
// snaps they took. Nothing until the end is clicked: no direction follows
// the mouse. It runs between the points in 3D (mitcad#509): it lies on the
// start's plane or face only when the end is on that plane too
// (`onPlane`), else it is free between them.
struct PointsPlacement {
  QJsonObject fields;
  QString problem;
  gp_Pnt start;
  gp_Pnt end;
  QString startSnap;
  QString endSnap;
  bool onPlane = false;
  // The problem only says which click comes next (mitcad#2854): a hint in
  // the panel, not a failure.
  bool asks = false;
};

// How near the end's plane or point must be to the start's plane for the
// member to lie on it (mitcad#509), mm.
constexpr double kCoplanar = 0.01;

// Whether the end clicked is on the start's plane (mitcad#509): the end's
// plane or face is that plane (parallel, through it), or, when the end was
// clicked on no plane, its point is on it.
bool endOnPlane(const cmd::PlaneFrame& plane, const SelectionItem* endItem, const gp_Pnt& end,
                const CommandContext& context) {
  const gp_Vec normal(plane.normal);
  const auto onIt = [&](const gp_Pnt& point) {
    return std::abs(gp_Vec(plane.origin, point).Dot(normal)) <= kCoplanar;
  };
  if (endItem) {
    if (const std::optional<cmd::PlaneFrame> other = planeOfItem(*endItem, context)) {
      return std::abs(gp_Vec(other->normal).Dot(normal)) >= 1.0 - 1e-9 && onIt(other->origin);
    }
  }
  return onIt(end);
}

// `at` for the start's item: the plane or face it lies on (its occurrence
// from the host) when `onPlane`, or only the point (free between the
// points, mitcad#509).
QJsonObject startAt(const SelectionItem& item, const gp_Pnt& start, bool onPlane, const CommandContext& context) {
  QJsonObject at{{QStringLiteral("point"), build::pointJson(build::inHost(start, context))}};
  if (!onPlane || (item.kind != SelectKind::Plane && item.kind != SelectKind::Face)) {
    return at; // a point: grounded through the two points
  }
  const std::optional<QString> path = build::pathFromHost(item, context);
  if (path) {
    at.insert(QStringLiteral("geometry"), item.reference());
    if (!path->isEmpty()) {
      at.insert(QStringLiteral("occurrence"), *path);
    }
  } else if (item.kind == SelectKind::Plane &&
             QStringList{QStringLiteral("xy"), QStringLiteral("xz"), QStringLiteral("yz")}.contains(item.owner)) {
    // The root's origin plane while a new design's Component1 is the host
    // (mitcad#421): the host's own plane there.
    at.insert(QStringLiteral("geometry"), item.owner);
  }
  return at;
}

PointsPlacement pointsPlacement(const Shared& shared, const CommandState& state, const CommandContext& context,
                                const Part& part) {
  PointsPlacement result;
  const Selection& starts = state.items(kStart);
  if (starts.isEmpty()) {
    result.problem = QObject::tr("Click where the member starts: a plane, a face or another member.");
    result.asks = true;
    return result;
  }
  const QVector<Member> members = membersOf(shared);
  const std::optional<gp_Pnt> start = build::pickPoint(kStart, state, context);
  if (!start) {
    result.problem = QObject::tr("Click where the member starts.");
    return result;
  }
  const Snapped first = snapToMembers(members, *start, build::pickSnap(kStart, state).value_or(kDefaultSnap));
  result.start = first.point;
  result.startSnap = first.kind;
  const std::optional<gp_Pnt> end = build::pickPoint(kEndPoint, state, context);
  if (!end) {
    result.problem = QObject::tr("Click where the member ends.");
    // No end picked yet is a wait; an end picked that gives no point is not.
    result.asks = state.items(kEndPoint).isEmpty();
    return result;
  }
  const Snapped last = snapToMembers(members, *end, build::pickSnap(kEndPoint, state).value_or(kDefaultSnap));
  result.end = last.point;
  result.endSnap = last.kind;
  // On the start's plane only when the end is on it too (mitcad#509): then
  // the end, as snapped, is moved onto the plane through the start, as
  // before. Else the member is free between the points in 3D: the end is
  // not moved (a click on another member's side gave a member a few
  // millimetres long, its end moved beside the start).
  const Selection& ends = state.items(kEndPoint);
  if (const std::optional<cmd::PlaneFrame> plane = planeOfItem(starts.first(), context)) {
    result.onPlane = endOnPlane(*plane, ends.isEmpty() ? nullptr : &ends.first(), *end, context);
    if (result.onPlane) {
      const gp_Vec normal(plane->normal);
      result.end.Translate(normal * -gp_Vec(result.start, result.end).Dot(normal));
    }
  }
  if (result.start.Distance(result.end) < 1.0) {
    result.problem = QObject::tr("The end is where the member starts: click where it ends.");
    return result;
  }
  QJsonObject at = startAt(starts.first(), result.start, result.onPlane, context);
  if (const std::optional<double> snap = build::pickSnap(kStart, state)) {
    at.insert(QStringLiteral("snap"), *snap);
  }
  result.fields = {{QStringLiteral("part"), part.ref()},
                   {kAt, at},
                   {QStringLiteral("to"), QJsonObject{{QStringLiteral("point"), build::pointJson(build::inHost(result.end, context))}}},
                   {kLie, state.choice(kLie).isEmpty() ? QStringLiteral("flat") : state.choice(kLie)}};
  return result;
}

// A board row (or battens) over the picked supporting faces: the first
// member by two points across them at their start, repeated along them to
// their end (reference/build.md, *Spacing sets*: `along` and `length`).
struct RowPlacement {
  QJsonObject fields;
  QString problem;
  double span = kNaN;
  double width = kNaN;
  double cover = 0.0;  // a board that joins the next: its step (mitcad#477)
  bool asks = false;   // the problem only asks for the faces (mitcad#2854)
};

RowPlacement rowPlacement(const Shared& shared, const CommandState& state, const CommandContext& context,
                          const Part& part) {
  RowPlacement result;
  const Selection& faces = state.items(kFaces);
  if (faces.isEmpty()) {
    result.problem = QObject::tr("Click the faces the members lie on (the joists' top faces).");
    result.asks = true;
    return result;
  }
  const QVector<Member> members = membersOf(shared);
  const std::optional<Member> carrier = memberAt(members, faces.first().occurrence);
  const std::optional<cmd::PlaneFrame> plane = planeOfItem(faces.first(), context);
  if (!carrier || !plane) {
    result.problem = QObject::tr("Click flat faces of the members the row lies on.");
    return result;
  }
  // Along the members that carry it, across them in the face's plane.
  gp_Vec along = gp_Vec(gp_Dir(0.0, 0.0, 1.0).Transformed(carrier->world));
  along -= gp_Vec(plane->normal) * along.Dot(gp_Vec(plane->normal));
  if (along.Magnitude() < 1e-9) {
    result.problem = QObject::tr("The members run square to the face: click their side faces.");
    return result;
  }
  along.Normalize();
  const gp_Vec across = gp_Vec(plane->normal).Crossed(along);
  double lowAlong = std::numeric_limits<double>::infinity();
  double highAlong = -lowAlong;
  double lowAcross = lowAlong;
  double highAcross = -lowAlong;
  for (const SelectionItem& face : faces) {
    const TopoDS_Shape shape = context.itemShape(face);
    for (TopExp_Explorer it(shape, TopAbs_VERTEX); it.More(); it.Next()) {
      const gp_Vec p(BRep_Tool::Pnt(TopoDS::Vertex(it.Current())).XYZ());
      lowAlong = std::min(lowAlong, p.Dot(along));
      highAlong = std::max(highAlong, p.Dot(along));
      lowAcross = std::min(lowAcross, p.Dot(across));
      highAcross = std::max(highAcross, p.Dot(across));
    }
  }
  if (!(highAlong > lowAlong) || !(highAcross > lowAcross)) {
    result.problem = QObject::tr("The faces have no extent to lay members over.");
    return result;
  }
  const QString lie = state.choice(kLie).isEmpty() ? QStringLiteral("flat") : state.choice(kLie);
  result.width = widthAcross(part, lie);
  // Boards that join lying flat: edge to edge, the cover width apart.
  if (lie == QStringLiteral("flat") && part.sectionWidth() >= part.sectionHeight()) {
    result.cover = part.joinedCover();
  }
  result.span = highAlong - lowAlong;
  // The first member's axis half its width in from the start, across all
  // the faces, on the first face's plane.
  const gp_Vec origin(plane->origin.XYZ());
  const auto at = [&](double a, double c) {
    return gp_Pnt((origin + along * (a - origin.Dot(along)) + across * (c - origin.Dot(across))).XYZ());
  };
  const double first = lowAlong + (std::isfinite(result.width) ? result.width / 2.0 : 0.0);
  const gp_Pnt start = at(first, lowAcross);
  const gp_Pnt end = at(first, highAcross);
  QJsonObject firstAt = startAt(faces.first(), start, true, context);
  QJsonObject spacing = spacingFields(state);
  spacing.insert(QStringLiteral("along"), vectorJson(vectorInHost(along, context)));
  spacing.insert(QStringLiteral("length"), result.span);
  result.fields = {{QStringLiteral("part"), part.ref()},
                   {kAt, firstAt},
                   {QStringLiteral("to"), QJsonObject{{QStringLiteral("point"), build::pointJson(build::inHost(end, context))}}},
                   {kLie, lie},
                   {QStringLiteral("spacing"), spacing}};
  return result;
}

// The preview's shape and frame of build_place's fields: a set's first
// member's frame, the shape every member's (mitcad#487).
Previewed previewOf(QJsonObject fields, const CommandContext& context, bool shaped) {
  Previewed result;
  QJsonObject request = fields;
  request.insert(QStringLiteral("query"), QStringLiteral("build_preview"));
  try {
    result.answer = context.queryObject(request);
  } catch (const std::exception& error) {
    result.error = errorText(error);
    return result;
  }
  if (shaped) {
    fields.insert(QStringLiteral("shape"), QStringLiteral("build_preview"));
    result.shape = context.analysisShape(fields);
  }
  result.error = problemsOf(result.answer);
  return result;
}

// The spacing in a sentence: "centre distance 400 mm", "gap 5 mm, the last
// board cut".
QString spacingText(const CommandState& state) {
  const QString mode = state.choice(kSpacingMode).isEmpty() ? kCentre : state.choice(kSpacingMode);
  if (mode == kGap) {
    return QObject::tr("gap %1, %2")
        .arg(state.text(kDistance), state.choice(kFit) == QStringLiteral("spread") ? QObject::tr("the gaps spread")
                                                                                   : QObject::tr("the last board cut"));
  }
  return QObject::tr("center distance %1").arg(state.text(kDistance));
}

// The inspection of a member from a click (its length typed, bound, or to
// the end) or a board row over faces.
Inspection inspectTimber(const SharedPtr& shared, const CommandState& state, const CommandContext& context) {
  Inspection result;
  Part part;
  if (!chosenPart(*shared, state, part)) {
    result.error = noPartsText(*shared, kTimberRole);
    return result;
  }
  const build::Host host = build::buildHost(context);
  const QString addsTo = QObject::tr("Adds to: %1").arg(host.name);
  const QString how = howOf(state);
  const bool row = how == kSpacing;
  QJsonObject fields;
  QString problem;
  bool asks = false; // the problem only says which click comes next (mitcad#2854)
  QJsonArray markers;
  QStringList lines{QStringLiteral("<b>%1</b>").arg(part.name.toHtmlEscaped()), addsTo.toHtmlEscaped()};
  QString logged;
  PointsPlacement points;
  if (row) {
    const RowPlacement placed = rowPlacement(*shared, state, context, part);
    fields = placed.fields;
    problem = placed.problem;
    asks = placed.asks;
    if (problem.isEmpty()) {
      const int count = setCount(state.choice(kSpacingMode), state.value(kDistance), state.choice(kFit), placed.span,
                                 placed.width, placed.cover);
      // Boards that join are laid edge to edge (mitcad#477).
      const bool joined = placed.cover > 0.0 && state.choice(kSpacingMode) == kGap;
      const QString spacing = joined ? QObject::tr("edge to edge, cover %1 mm").arg(placed.cover, 0, 'g', 6)
                                     : spacingText(state);
      // Each count in a text of its own (mitcad#1758).
      const QString over = QObject::tr("Over %n face(s)", "Timber row: the faces the row goes over",
                                       static_cast<int>(state.items(kFaces).size()));
      lines << QObject::tr("%1, %2 mm: %n member(s), %3", "Timber row: over the faces, the span, the members",
                           count)
                   .arg(over)
                   .arg(placed.span, 0, 'f', 1)
                   .arg(spacing.toHtmlEscaped());
      logged = QStringLiteral("row over %1 face(s), span %2 mm, %3 member(s), %4")
                .arg(state.items(kFaces).size())
                .arg(placed.span, 0, 'f', 1)
                .arg(count)
                .arg(spacing);
    } else {
      result.viewHint = QObject::tr("Click the faces the members lie on; Enter places the row");
    }
  } else {
    points = pointsPlacement(*shared, state, context, part);
    fields = points.fields;
    problem = points.problem;
    asks = points.asks;
    if (state.items(kStart).isEmpty()) {
      result.viewHint = QObject::tr("Click where the member starts: a plane, a face or a member");
    } else if (state.items(kEndPoint).isEmpty()) {
      //: %1 a modifier's name: "Shift+click places at once".
      result.viewHint = QObject::tr("Click where it ends; %1+click places at once").arg(shiftKey());
    }
    if (!problem.isEmpty() && !state.items(kStart).isEmpty()) {
      // The start alone: its snap.
      const std::optional<gp_Pnt> start = build::pickPoint(kStart, state, context);
      if (start) {
        const Snapped first =
            snapToMembers(membersOf(*shared), *start, build::pickSnap(kStart, state).value_or(kDefaultSnap));
        markers.append(marker(first.kind.isEmpty() ? QObject::tr("start") : QStringLiteral("> ") + first.kind, first.point));
      }
    }
  }
  result.report = {{QStringLiteral("markers"), markers}};
  if (!problem.isEmpty()) {
    result.text = lines.join(QStringLiteral("<br>"));
    result.error = problem;
    // A click still to come is guidance, not a failure (mitcad#2854).
    result.asks = asks;
    result.log = QStringLiteral("waiting: %1; adds to %2; part %3").arg(logname::text(problem), host.name, part.name);
    return result;
  }
  const Previewed preview = previewOf(fields, context);
  result.shape = preview.shape;
  const build::Frame frame = build::frameOf(preview.answer.value(QStringLiteral("frame")));
  double length = build::lengthOf(preview.answer.value(QStringLiteral("length")));
  if (!row) {
    // From the start to the end clicked: their distance, as the preview
    // says.
    if (!std::isfinite(length)) {
      length = points.start.Distance(points.end);
    }
    const QString lie = state.choice(kLie).isEmpty() ? QStringLiteral("flat") : state.choice(kLie);
    lines << (std::isfinite(length) ? QObject::tr("Length %1 mm (by two points)").arg(length, 0, 'f', 1)
                                    : QObject::tr("Length"));
    lines << QObject::tr("%1 (Tab: flat or on edge)").arg(cmd::shownLabel(kLies, lie));
    // What each point is on, as the model found it, its end cut back to
    // the member it is in, and the plane it lies on or none (mitcad#509).
    const QJsonObject between = preview.answer.value(QStringLiteral("points")).toObject();
    const auto pointLine = [](const QString& what, const QString& kind, const QJsonObject& point) {
      const QString name = str(point, "name");
      QString line = !name.isEmpty()   ? QObject::tr("%1: on %2").arg(what, name.toHtmlEscaped())
                     : kind.isEmpty() ? QObject::tr("%1: where clicked").arg(what)
                                      : QObject::tr("%1: on a member").arg(what);
      if (!kind.isEmpty()) {
        line += QObject::tr(", its %1").arg(kind);
      }
      if (point.value(QStringLiteral("cut")).toBool()) {
        line += QObject::tr("; cut back to its face");
      }
      return line;
    };
    const QJsonObject startOn = between.value(QStringLiteral("start")).toObject();
    const QJsonObject endOn = between.value(QStringLiteral("end")).toObject();
    lines << pointLine(QObject::tr("Start"), points.startSnap, startOn)
          << pointLine(QObject::tr("End"), points.endSnap, endOn);
    lines << (points.onPlane ? QObject::tr("Lies on the start's plane: the end is on it too")
                             : QObject::tr("Free between the points: turned by Lie about its axis, up along +Z"));
    // The log's "<name>[ cut]" or "none" of a point.
    const auto onLog = [](const QJsonObject& point) {
      const QString name = str(point, "name");
      return (name.isEmpty() ? QStringLiteral("none") : name) +
             (point.value(QStringLiteral("cut")).toBool() ? QStringLiteral(" cut") : QString());
    };
    markers.append(marker(points.startSnap.isEmpty() ? QObject::tr("start") : QStringLiteral("> ") + points.startSnap,
                          points.start));
    markers.append(marker(points.endSnap.isEmpty() ? QObject::tr("end") : QStringLiteral("> ") + points.endSnap,
                          points.end));
    markers.append(marker(QStringLiteral("%1 mm").arg(length, 0, 'f', 1),
                          points.start.Translated(gp_Vec(points.start, points.end) * 0.5)));
    result.report.insert(QStringLiteral("markers"), markers);
    logged = QStringLiteral("points, length %1 mm, %2; start snap %3, end snap %4; length by two points; "
                            "start on %5, end on %6; %7")
                 .arg(length, 0, 'f', 2)
                 .arg(lie, points.startSnap.isEmpty() ? QStringLiteral("none") : points.startSnap,
                      points.endSnap.isEmpty() ? QStringLiteral("none") : points.endSnap, onLog(startOn), onLog(endOn),
                      points.onPlane ? QStringLiteral("on the start's plane") : QStringLiteral("free"));
  }
  shared->setPreview(frame, length, false);
  if (result.shape.IsNull() && part.sectionWidth() > 0.0 && std::isfinite(length)) {
    result.shape = build::boxAlong(frame, part.sectionWidth(), part.sectionHeight(), length);
  }
  result.text = lines.join(QStringLiteral("<br>"));
  result.error = preview.error;
  result.log = QStringLiteral("%1; adds to %2; part %3").arg(logged, host.name, part.name);
  if (row) {
    result.log += setPreviewLog(preview.answer, result.shape);
  }
  return result;
}

// Between two members: what Profile's placement previews with the set's
// every member (mitcad#487), and the set's count from the side it stands
// along.
Inspection inspectSetOnSide(const SharedPtr& shared, const CommandState& state, const CommandContext& context) {
  Inspection result = inspectPlacement(shared, kTimberRole, state, context, true, spacingFields(state));
  Part part;
  if (!result.error.isEmpty() || !chosenPart(*shared, state, part)) {
    return result;
  }
  // The set as the model lays it out: from the typed Offset and From
  // (mitcad#492), else the whole side, from end A to end B.
  const Shared::Side side = shared->shownSide();
  // Boards that join step by their cover width when their width runs along
  // the side (mitcad#477).
  const double cover = std::abs(side.width - part.sectionWidth()) < 1e-3 ? part.joinedCover() : 0.0;
  const int count = side.setCount >= 0 ? side.setCount
                                       : setCount(state.choice(kSpacingMode), state.value(kDistance),
                                                  state.choice(kFit), side.length, side.width, cover);
  result.text += QStringLiteral("<br>") +
                 QObject::tr("A set along the member: %n member(s), %1", nullptr, count)
                     .arg(spacingText(state).toHtmlEscaped());
  result.log += QStringLiteral("; set of %1, %2").arg(count).arg(spacingText(state));
  return result;
}

// --- Timber: a member along an edge (mitcad#1814)

// The face picked for a member along an edge (in the Edge field, picked
// first, or in Face): kept in Face, and the Edge field given the face's
// straight edge nearest to the click when it has none (mitcad#1814).
void takeAlongFace(const SelectionItem& face, CommandState& state, const CommandContext& context) {
  state.setItems(kAlongFace, {face});
  build::recordPick(kAlongFace, face, state, context);
  const Selection edges = state.items(kAlongEdge);
  if (!edges.isEmpty() && edges.first().kind == SelectKind::Edge) {
    return;
  }
  const std::optional<SelectionItem> edge = build::nearestStraightEdge(face, kAlongFace, state, context);
  state.setItems(kAlongEdge, edge ? Selection{*edge} : Selection{});
  qInfo().noquote() << QStringLiteral("BUILD timber along an edge: %1 picked first, %2")
                           .arg(face.logDescription(),
                                edge ? QStringLiteral("its nearest straight edge %1").arg(edge->logDescription())
                                     : QStringLiteral("it has no straight edge"));
}

// A member along an edge: build_place's fields (`along`: the edge, the face
// and the offsets as typed; `lie`), or why there are none yet.
struct AlongPlacement {
  QJsonObject fields;
  QString problem;
  // The problem only says which pick comes next (mitcad#2854): a hint in
  // the panel, not a failure.
  bool asks = false;
};

AlongPlacement alongPlacement(const CommandState& state, const CommandContext& context, const Part& part) {
  AlongPlacement result;
  const Selection& edges = state.items(kAlongEdge);
  const Selection& faces = state.items(kAlongFace);
  if (edges.isEmpty() && faces.isEmpty()) {
    result.problem = QObject::tr("Click the straight edge the member runs along, or the face it lies on.");
    result.asks = true;
    return result;
  }
  if (faces.isEmpty()) {
    result.problem = QObject::tr("Click the face beside the edge that the member lies on.");
    result.asks = true;
    return result;
  }
  if (edges.isEmpty()) {
    // The face is kept; only the edge is still to be clicked.
    result.problem = QObject::tr("The face has no straight edge: click the edge the member runs along.");
    result.asks = true;
    return result;
  }
  const SelectionItem& edge = edges.first();
  const SelectionItem& face = faces.first();
  if (edge.occurrence != face.occurrence) {
    result.problem = QObject::tr("Pick the edge and the face of the same part.");
    return result;
  }
  const std::optional<QString> path = build::pathFromHost(face, context);
  if (!path) {
    result.problem = QObject::tr("The face is not in the component the member goes into.");
    return result;
  }
  QJsonObject along{{QStringLiteral("edge"), edge.reference()},
                    {QStringLiteral("face"), face.reference()},
                    {QStringLiteral("inset"), state.expression(kAlongInset)},
                    {QStringLiteral("start"), state.expression(kAlongStart)},
                    {QStringLiteral("end"), state.expression(kAlongEnd)},
                    {QStringLiteral("lift"), state.expression(kAlongLift)}};
  if (!path->isEmpty()) {
    along.insert(QStringLiteral("occurrence"), *path);
  }
  result.fields = {{QStringLiteral("part"), part.ref()},
                   {QStringLiteral("along"), along},
                   {kLie, state.choice(kLie).isEmpty() ? QStringLiteral("flat") : state.choice(kLie)}};
  return result;
}

// The inspection of a member along an edge: its length and where its end A
// goes, as the model previews it; the model's refusal (a curved edge,
// offsets that leave nothing) in its words.
Inspection inspectAlong(const SharedPtr& shared, const CommandState& state, const CommandContext& context) {
  Inspection result;
  Part part;
  if (!chosenPart(*shared, state, part)) {
    result.error = noPartsText(*shared, kTimberRole);
    return result;
  }
  const build::Host host = build::buildHost(context);
  QStringList lines{QStringLiteral("<b>%1</b>").arg(part.name.toHtmlEscaped()),
                    QObject::tr("Adds to: %1").arg(host.name).toHtmlEscaped()};
  const AlongPlacement placed = alongPlacement(state, context, part);
  if (!placed.problem.isEmpty()) {
    result.viewHint = state.items(kAlongFace).isEmpty()
                          ? QObject::tr("Click the straight edge the member runs along, or the face beside it")
                          : QObject::tr("Click the straight edge the member runs along");
    result.text = lines.join(QStringLiteral("<br>"));
    result.error = placed.problem;
    // A pick still to come is guidance, not a failure (mitcad#2854); an
    // edge and a face that do not go together stay an error.
    result.asks = placed.asks;
    result.log = QStringLiteral("waiting: %1; adds to %2; part %3")
                     .arg(logname::text(placed.problem), host.name, part.name);
    return result;
  }
  const Previewed preview = previewOf(placed.fields, context);
  const QString refused = userText(preview.error);
  if (!refused.isEmpty()) {
    result.text = lines.join(QStringLiteral("<br>"));
    result.error = refused;
    result.log = QStringLiteral("along an edge refused: %1; adds to %2; part %3")
                     .arg(logname::text(refused), host.name, part.name);
    return result;
  }
  result.shape = preview.shape;
  const build::Frame frame = build::frameOf(preview.answer.value(QStringLiteral("frame")));
  const double length = build::lengthOf(preview.answer.value(QStringLiteral("length")));
  const QString lie = state.choice(kLie).isEmpty() ? QStringLiteral("flat") : state.choice(kLie);
  lines << (std::isfinite(length) ? QObject::tr("Length %1 mm (along the edge)").arg(length, 0, 'f', 1)
                                  : QObject::tr("Length"));
  lines << QObject::tr("%1 (Tab: flat or on edge)").arg(cmd::shownLabel(kLies, lie));
  lines << QObject::tr("On the face, its side flush with the edge; it follows the part when the part changes");
  const gp_Pnt endA = frame.origin;
  result.log = QStringLiteral("along an edge, length %1 mm, %2; end A at %3, %4, %5; inset %6, start %7, end %8, "
                              "lift %9; adds to %10; part %11")
                   .arg(length, 0, 'f', 2)
                   .arg(lie)
                   .arg(endA.X(), 0, 'f', 2)
                   .arg(endA.Y(), 0, 'f', 2)
                   .arg(endA.Z(), 0, 'f', 2)
                   .arg(state.text(kAlongInset), state.text(kAlongStart), state.text(kAlongEnd),
                        state.text(kAlongLift), host.name, part.name);
  QJsonArray markers;
  if (frame.valid && std::isfinite(length)) {
    markers.append(marker(QStringLiteral("%1 mm").arg(length, 0, 'f', 1),
                          endA.Translated(gp_Vec(frame.z) * (length / 2.0))));
  }
  result.report = {{QStringLiteral("markers"), markers}};
  shared->setPreview(frame, length, false);
  if (result.shape.IsNull() && part.sectionWidth() > 0.0 && std::isfinite(length)) {
    result.shape = build::boxAlong(frame, part.sectionWidth(), part.sectionHeight(), length);
  }
  result.text = lines.join(QStringLiteral("<br>"));
  return result;
}

// --- Profile along sketch lines (mitcad#1965), declared with Profile's
// inputs above.

// build_place's fields for profiles along the picked sketch lines, or why
// there are none yet.
struct LinesPlacement {
  QJsonObject fields;
  QString problem;
  bool asks = false; // the problem only asks for the lines (mitcad#2854)
};

LinesPlacement linesPlacement(const CommandState& state, const CommandContext& context, const Part& part) {
  LinesPlacement result;
  const Selection& picked = state.items(kLinesPick);
  if (picked.isEmpty()) {
    result.problem = QObject::tr("Click the sketch lines the profiles go along, or select a sketch in the Browser.");
    result.asks = true;
    return result;
  }
  QJsonArray curves;
  std::optional<QString> path;
  for (const SelectionItem& item : picked) {
    const std::optional<QString> here = build::pathFromHost(item, context);
    if (!here) {
      result.problem = QObject::tr("The sketch is not in the component the profiles go into.");
      return result;
    }
    if (path && *path != *here) {
      result.problem = QObject::tr("Pick lines of sketches in one component.");
      return result;
    }
    path = here;
    curves.append(item.reference());
  }
  QJsonObject lines{{QStringLiteral("curves"), curves},
                    {QStringLiteral("chain"), state.checked(kLinesChain)},
                    {QStringLiteral("align"), state.choice(kLinesAlign).isEmpty() ? QStringLiteral("center")
                                                                                  : state.choice(kLinesAlign)},
                    {QStringLiteral("corners"), state.choice(kLinesCorners).isEmpty() ? kCornersMitre
                                                                                      : state.choice(kLinesCorners)}};
  if (path && !path->isEmpty()) {
    lines.insert(QStringLiteral("occurrence"), *path);
  }
  if (state.checked(kLinesExisting)) {
    lines.insert(QStringLiteral("existing"), true); // mitcad#7751
  }
  result.fields = {{QStringLiteral("part"), part.ref()},
                   {QStringLiteral("lines"), lines},
                   {QStringLiteral("rotate"), angleValue(state.choice(QStringLiteral("rotate")).isEmpty()
                                                             ? QStringLiteral("0")
                                                             : state.choice(QStringLiteral("rotate")))},
                   {QStringLiteral("flip"), state.checked(QStringLiteral("flip"))}};
  return result;
}

// What a placing along sketch lines does to the profiles placed earlier
// (mitcad#7751: Include Existing Profiles), told apart from the new ones: in
// the panel's text, the view's markers and the log; the ones it changes are
// drawn changed in the preview's shape and left out where they are now. Why
// some are not joined is the panel's message, and the pointer over it paints
// them (mitcad#7888).
void describeExisting(const QJsonObject& along, bool square, QStringList& lines, QJsonArray& markers, QString& logged,
                      Inspection& result) {
  QStringList changed;
  QStringList lengths;
  int kept = 0;
  const QJsonArray existing = along.value(QStringLiteral("existing")).toArray();
  for (const QJsonValue& value : existing) {
    const QJsonObject profile = value.toObject();
    if (!profile.value(QStringLiteral("changed")).toBool()) {
      ++kept;
      continue;
    }
    const double was = build::lengthOf(profile.value(QStringLiteral("was")));
    const double length = build::lengthOf(profile.value(QStringLiteral("length")));
    result.hides << str(profile, "occurrence");
    if (!std::isfinite(was) || !std::isfinite(length)) {
      continue;
    }
    changed << (std::abs(was - length) > 0.05
                    ? unitsJoined(QObject::tr("%1: %2 mm, now %3 mm",
                                              "an existing profile: its name, its new length, its length now"),
                                  "23")
                          .arg(str(profile, "name").toHtmlEscaped(), QString::number(length, 'f', 1),
                               QString::number(was, 'f', 1))
                    : unitsJoined(QObject::tr("%1: %2 mm, its end cut", "an existing profile: its name, its length"),
                                  "2")
                          .arg(str(profile, "name").toHtmlEscaped(), QString::number(length, 'f', 1)));
    lengths << QStringLiteral("%1 to %2").arg(was, 0, 'f', 1).arg(length, 0, 'f', 1);
    const build::Frame frame = build::frameOf(profile.value(QStringLiteral("frame")));
    if (frame.valid) {
      const QString label = unitsJoined(QObject::tr("Existing: %1 mm"), "1").arg(length, 0, 'f', 1);
      QJsonObject standing = marker(label, frame.origin.Translated(gp_Vec(frame.z) * (length / 2.0)));
      standing.insert(QStringLiteral("logged"), withPlainSpaces(label));
      markers.append(standing);
    }
  }
  if (!changed.isEmpty()) {
    lines << QObject::tr("Changes %n existing profile(s):", nullptr, static_cast<int>(changed.size()));
    lines << changed;
  }
  if (kept > 0) {
    lines << QObject::tr("Meets %n existing profile(s) that stay as they are", nullptr, kept);
  }
  // The reasons with their profiles as places; a connection's trial placing
  // may have given the same ones already.
  const QJsonArray reasons = along.value(QStringLiteral("notices")).toArray();
  for (const QJsonValue& reason : reasons) {
    if (!result.notices.contains(reason)) {
      result.notices.append(reason);
    }
  }
  const QStringList notes = build::noticeTexts(reasons);
  if (square) {
    lines << QObject::tr("Existing profiles stay as they are");
  } else if (existing.isEmpty() && notes.isEmpty()) {
    lines << QObject::tr("No existing profile on the same sketch meets the new ones: no joint with one is possible");
  }
  const int leftOut = along.value(QStringLiteral("left_out")).toInt();
  if (leftOut > 0) {
    lines << QObject::tr("%n line(s) left out: each has a profile already", nullptr, leftOut);
  }
  logged = QStringLiteral("; existing: %1 changed%2, %3 as they are, %4 line(s) left out")
               .arg(QString::number(lengths.size()),
                    lengths.isEmpty() ? QString()
                                      : QStringLiteral(" (%1 mm)").arg(lengths.join(QStringLiteral(", "))),
                    QString::number(kept), QString::number(leftOut));
  if (!notes.isEmpty()) {
    logged += QStringLiteral("; not joined: ") + logname::text(notes.join(QStringLiteral("; ")));
  }
}

// The inspection of profiles along sketch lines: how many and their
// lengths, as the model previews them (each end as its joint makes it, the
// cut ends shown, mitcad#5893); the
// model's refusal (an arc among the lines) in its words.
Inspection inspectLines(const SharedPtr& shared, const CommandState& state, const CommandContext& context) {
  Inspection result;
  Part part;
  if (!chosenPart(*shared, state, part)) {
    result.error = noPartsText(*shared, QStringLiteral("profile"), state);
    result.asks = waitsForSection(state); // a wait for the region (mitcad#5762)
    shared->clearPreview();
    return result;
  }
  const build::Host host = build::buildHost(context);
  QStringList lines{QStringLiteral("<b>%1</b>").arg(part.name.toHtmlEscaped()),
                    QObject::tr("Adds to: %1").arg(host.name).toHtmlEscaped()};
  const LinesPlacement placed = linesPlacement(state, context, part);
  if (!placed.problem.isEmpty()) {
    result.viewHint = QObject::tr("Click the sketch lines, or select a sketch in the Browser");
    result.text = lines.join(QStringLiteral("<br>"));
    result.error = placed.problem;
    result.asks = placed.asks; // a wait for the lines, not a failure (mitcad#2854)
    result.log = QStringLiteral("along sketch lines waiting: %1; adds to %2; part %3")
                     .arg(logname::text(placed.problem), host.name, part.name);
    shared->clearPreview();
    return result;
  }
  const Previewed preview = previewOf(placed.fields, context);
  const QString refused = userText(preview.error);
  if (!refused.isEmpty()) {
    result.text = lines.join(QStringLiteral("<br>"));
    result.error = refused;
    result.log = QStringLiteral("along sketch lines refused: %1; adds to %2; part %3")
                     .arg(logname::text(refused), host.name, part.name);
    shared->clearPreview();
    return result;
  }
  result.shape = preview.shape;
  const QJsonObject along = preview.answer.value(QStringLiteral("lines")).toObject();
  // The connection at their joints (mitcad#7472).
  const Joined joined =
      joinedOf(*shared, state,
               along.value(QStringLiteral("joints")).toArray().isEmpty() ? QJsonObject() : build::meetingOf(part),
               placed.fields, context);
  showJoined(result, joined);
  if (!joined.answer.isEmpty()) {
    QJsonObject shapeRequest = joined.fields;
    shapeRequest.insert(QStringLiteral("shape"), QStringLiteral("build_preview"));
    result.shape = context.analysisShape(shapeRequest);
  }
  const int count = along.value(QStringLiteral("count")).toInt();
  const QJsonArray lengths = along.value(QStringLiteral("lengths")).toArray();
  const QJsonArray frames = along.value(QStringLiteral("frames")).toArray();
  QStringList shown;
  QJsonArray markers;
  for (int i = 0; i < lengths.size(); ++i) {
    const double length = build::lengthOf(lengths.at(i));
    if (!std::isfinite(length)) {
      continue;
    }
    shown << QStringLiteral("%1").arg(length, 0, 'f', 1);
    if (i < frames.size()) {
      const build::Frame frame = build::frameOf(frames.at(i));
      if (frame.valid) {
        markers.append(marker(QStringLiteral("%1 mm").arg(length, 0, 'f', 1),
                              frame.origin.Translated(gp_Vec(frame.z) * (length / 2.0))));
      }
    }
  }
  const QString corners = state.choice(kLinesCorners).isEmpty() ? kCornersMitre : state.choice(kLinesCorners);
  const bool withExisting = state.checked(kLinesExisting);
  lines << QObject::tr("%n profile(s), one on each line", nullptr, count);
  lines << QObject::tr("Each follows its line when the sketch changes");
  if (corners == kCornersButt && withExisting) {
    lines << QObject::tr("Corners: butts where two lines meet at their ends, an existing profile running through, else "
                         "the line picked first (marked in the view); a line ending on another one's side stops at "
                         "that side");
  } else if (corners == kCornersButt) {
    lines << QObject::tr("Corners: butts where two lines meet at their ends, the line picked first running through "
                         "(marked in the view); a line ending on another one's side stops at that side");
  } else if (corners == kCornersSquare) {
    lines << QObject::tr("Corners: left square, every end as drawn");
  } else {
    lines << QObject::tr("Corners: miters where two lines meet at their ends; a line ending on another one's side "
                         "stops at that side");
  }
  // The joints (mitcad#2200): which profile runs through each, marked on it
  // beside the joint; the profiles numbered in the lines' order in the log.
  QStringList joints;
  bool three = false;
  const QJsonArray existing = along.value(QStringLiteral("existing")).toArray();
  for (const QJsonValue& value : along.value(QStringLiteral("joints")).toArray()) {
    const QJsonObject joint = value.toObject();
    const QString kind = str(joint, "kind");
    three = three || kind == QStringLiteral("three");
    const QJsonValue through = joint.value(QStringLiteral("through"));
    QString text = QStringLiteral("%1 %2").arg(kind, str(joint, "condition"));
    if (through.isDouble()) {
      const int i = through.toInt();
      // The new profiles first, then the existing ones (mitcad#7751).
      const bool isNew = i < count;
      const QJsonObject old = isNew ? QJsonObject() : existing.at(i - count).toObject();
      text += isNew ? QStringLiteral(" through %1").arg(i + 1) : QStringLiteral(" through an existing one");
      const std::optional<gp_Pnt> at = pointFrom(joint.value(QStringLiteral("at")));
      if (at && (isNew ? i < frames.size() && i < lengths.size() : !old.isEmpty()) && kind != QStringLiteral("T")) {
        const build::Frame frame = build::frameOf(isNew ? frames.at(i) : old.value(QStringLiteral("frame")));
        const double length = build::lengthOf(isNew ? lengths.at(i) : old.value(QStringLiteral("length")));
        if (frame.valid && std::isfinite(length)) {
          const gp_Vec towards(*at, frame.origin.Translated(gp_Vec(frame.z) * (length / 2.0)));
          if (towards.Magnitude() > 1e-6) {
            const double by = std::min(60.0, towards.Magnitude() / 2.0);
            markers.append(marker(QObject::tr("Runs through"), at->Translated(towards.Normalized() * by)));
          }
        }
      }
    }
    joints << text;
  }
  if (three) {
    lines << (withExisting
                  ? QObject::tr("Three or more ends at a point: an existing profile, else the line picked first, runs "
                                "through, the others stop at its side")
                  : QObject::tr("Three or more ends at a point: the line picked first runs through, the others stop at "
                                "its side"));
  }
  QString existingLog;
  if (withExisting) {
    describeExisting(along, corners == kCornersSquare, lines, markers, existingLog, result);
  }
  if (!joined.line.isEmpty()) {
    lines << joined.line;
  }
  result.report = {{QStringLiteral("markers"), markers}, {kAlignPoints, along.value(kAlignPoints)}};
  result.text = lines.join(QStringLiteral("<br>"));
  result.log = QStringLiteral("along sketch lines: %1 profile(s), lengths %2 mm (ends as their joints make them); "
                              "align %3, rotate %4, flip %5, corners %6; adds to %7; part %8; joints: %9")
                   .arg(count)
                   .arg(shown.join(QStringLiteral(", ")))
                   .arg(state.choice(kLinesAlign), state.choice(QStringLiteral("rotate")),
                        state.checked(QStringLiteral("flip")) ? QStringLiteral("on") : QStringLiteral("off"), corners,
                        host.name, part.name,
                        joints.isEmpty() ? QStringLiteral("none") : joints.join(QStringLiteral(", "))) +
               existingLog + joined.log;
  return result;
}

// Places the profiles along the picked lines (Place): one undo step; the
// lines picked again for the next ones.
bool placeLines(const SharedPtr& shared, DocumentHost& host, CommandState& state, const CommandContext& context) {
  Part part;
  if (!chosenPart(*shared, state, part)) {
    host.showStatus(noPartsText(*shared, QStringLiteral("profile"), state), NoticeLevel::Error);
    return false;
  }
  const LinesPlacement placed = linesPlacement(state, context, part);
  if (!placed.problem.isEmpty()) {
    host.showStatus(placed.problem, NoticeLevel::Error);
    return false;
  }
  QJsonObject fields = placed.fields;
  QString left;
  if (connectionChosen(state)) {
    // Every joint with the connection (mitcad#7472).
    const Joined joined = joinedOf(*shared, state, shared->shownJoining().meets, placed.fields, context);
    fields = joined.fields;
    left = joined.answer.isEmpty() ? build::noticeTexts(joined.notices).join(QLatin1Char(' ')) : QString();
  }
  if (!placeNow(*shared, host, QStringLiteral("profile"), part, fields,
                QStringLiteral("along sketch lines"), state, context, left)) {
    return false;
  }
  state.setItems(kLinesPick, {});
  return true;
}

// Shows an input of Profile's placement only while the Timber panel places
// as Profile does (on a member, or a set between two members).
InputDef onMemberOnly(InputDef input) {
  const std::function<bool(const CommandState&)> own = input.visible;
  input.visible = [own](const CommandState& state) { return placesOnMember(state) && (!own || own(state)); };
  return input;
}

// --- Timber frames (mitcad#479; app/COMMANDS.md, "Timber", Wall and Floor
// / Roof)
//
// The TIMBER group's Wall and Floor / Roof (mitcad#520; the Timber tool's
// Frame mode before) make a wall, a floor or a roof frame from a few values
// (build_frame; reference/build.md, "BUILD: timber frames"), its members of the
// part chosen and two wood screws at each junction; Timber Frame (MODIFY)
// lays a frame out again with other values. Each tool shows only its
// kind's inputs; Floor / Roof chooses between its two kinds at the top.

const QString kFrameKind = QStringLiteral("frame_kind");
const QString kWall = QStringLiteral("wall");
const QString kFloor = QStringLiteral("floor");
const QString kRoof = QStringLiteral("roof");
// Floor / Roof's kinds (mitcad#520), two icon buttons, their labels the
// tooltips; Wall has no kind to choose.
const Choices kFloorRoofKinds = {{kFloor, QStringLiteral("Floor or ceiling: joists within an outline")},
                                 {kRoof, QStringLiteral("Roof: rafters on two wall frames")}};
// (InputDef::choiceListNames, as kPlaceNames.)
const QHash<QString, QString> kFloorRoofNames = {
    {kFloor, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Floor or ceiling"))},
    {kRoof, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Roof"))}};
const QHash<QString, QString> kFloorRoofIcons = {{kFloor, QStringLiteral("build-floor")},
                                                 {kRoof, QStringLiteral("build-roof")}};
const QString kFrameLength = QStringLiteral("frame_length");
const QString kFrameWidth = QStringLiteral("frame_width");
const QString kFrameAlong = QStringLiteral("frame_along");
const Choices kFrameAlongs = {{QStringLiteral("x"), QStringLiteral("+X")},
                              {QStringLiteral("y"), QStringLiteral("+Y")},
                              {QStringLiteral("-x"), QStringLiteral("-X")},
                              {QStringLiteral("-y"), QStringLiteral("-Y")}};
const QString kFrameHeight = QStringLiteral("frame_height");
const QString kFrameSpacing = QStringLiteral("frame_spacing");
const QString kFrameTop = QStringLiteral("frame_top");
const Choices kFrameTops = {{QStringLiteral("1"), QStringLiteral("One")}, {QStringLiteral("2"), QStringLiteral("Two")}};
const QString kFrameOpenings = QStringLiteral("frame_openings");
const QString kFrameBlocking = QStringLiteral("frame_blocking");
const QString kFrameWalls = QStringLiteral("frame_walls");
const QString kFrameRoof = QStringLiteral("frame_roof");
const Choices kFrameRoofs = {{QStringLiteral("gable"), QStringLiteral("Gable")},
                             {QStringLiteral("mono"), QStringLiteral("Mono-pitch")}};
const QString kFramePitch = QStringLiteral("frame_pitch");
const QString kFramePitchAuto = QStringLiteral("frame_pitch_auto");
const QString kFrameOverhang = QStringLiteral("frame_overhang");
const QString kFrameFasteners = QStringLiteral("frame_fasteners");
// How a wall meets the walls it starts or ends on (mitcad#510).
const QString kFrameCorner = QStringLiteral("frame_corner");
const QString kButt = QStringLiteral("butt");
const QString kLapped = QStringLiteral("lapped");
// Butt, Lapped plates and Straight (mitcad#524: a wall in line beyond an end
// face) as icon buttons with the joints' symbols.
const Choices kFrameCorners = {{kButt, QStringLiteral("Butt")},
                               {kLapped, QStringLiteral("Lapped plates")},
                               {kStraight, QStringLiteral("Straight")}};
const QHash<QString, QString> kFrameCornerIcons = {{kButt, QStringLiteral("build-corner-butt")},
                                                   {kLapped, QStringLiteral("build-corner-lapped")},
                                                   {kStraight, QStringLiteral("build-corner-straight")}};
// Where a wall started on another wall's side goes along it (mitcad#514):
// From and Offset as a side placement's (kFroms); a Start click fills them
// from where the model put it, typed they are sent (`from`, `offset`).
const QString kFrameFrom = QStringLiteral("frame_from");
const QString kFrameOffset = QStringLiteral("frame_offset");
const QString kFrameOffsetTyped = QStringLiteral("frame_offset_typed");
// Its length without an End (mitcad#515): to the wall its run meets, else
// Length; or Length as typed.
const QString kFrameLengthMode = QStringLiteral("frame_length_mode");
const Choices kFrameLengthModes = {{kAuto, QStringLiteral("Auto: to the wall it meets")},
                                   {kTyped, QStringLiteral("Typed length")}};
const QString kWoodRole = QStringLiteral("wood");

QString frameKindOf(const CommandState& state) {
  return state.choice(kFrameKind).isEmpty() ? kWall : state.choice(kFrameKind);
}

// A frame's defaults by its kind: studs and rafters at 600, joists at 400;
// a wall 3600 long, a floor 4000.
QString defaultFrameSpacing(const QString& kind) {
  return kind == kFloor ? QStringLiteral("400 mm") : QStringLiteral("600 mm");
}
QString defaultFrameLength(const QString& kind) {
  return kind == kFloor ? QStringLiteral("4000 mm") : QStringLiteral("3600 mm");
}
// A default as the panel shows it, in the design's unit (mitcad#1165): a
// value that follows a choice while it is the other choice's default
// compares with and writes these.
QString shownDefault(const QString& text, const CommandContext& context) {
  return defaultLengthText(text, context.lengthUnit());
}

// A value input's millimetres: its value, else its text (or the default)
// read as a length.
double millimetresOf(const CommandState& state, const QString& id, double fallback) {
  const double value = state.value(id);
  if (std::isfinite(value)) {
    return value;
  }
  const double typed = build::millimetres(QJsonValue(state.text(id).trimmed()));
  return std::isfinite(typed) ? typed : fallback;
}

// A value input's expression for the model, else its default.
QString expressionOr(const CommandState& state, const QString& id, const QString& fallback) {
  const QString typed = state.expression(id).trimmed();
  return typed.isEmpty() ? fallback : typed;
}

// A frame's openings as the panel's text keeps them, separated by ';': a
// wall's "offset widthxheight [sill]" (no sill, or 0: a door), a floor's "a
// b widthxlength" (from the outline's corner, across and along the joists);
// build/TimberOpenings (mitcad#519) reads and writes them.
QJsonArray openingsOf(const QString& text, bool floor, QString& problem) {
  QString format;
  const std::vector<build::OpeningRow> rows = build::openingRows(text, floor, &format);
  if (!format.isEmpty()) {
    problem = QObject::tr("Openings: %1").arg(format);
    return {};
  }
  return build::openingsJson(rows);
}

// The Openings text of a frame's definition (the reverse).
QString openingsText(const QJsonArray& openings) { return build::openingsText(build::openingRowsOf(openings)); }

// --- The Openings window (mitcad#519; app/COMMANDS.md, "Timber", Openings)
//
// Wall's, Floor / Roof's floor's and Timber Frame's Openings is a tile with
// the openings' summary; a click on it opens the Openings window beside the
// panel, whose rows write the command's text (frame_openings, hidden: the
// command's data, live MCP's), a wall's kind (frame_bearing, hidden) and
// the row selected (frame_opening_selected, hidden: its opening is marked
// in the view) through the main window (DocumentHost::chooseInCommand).

const QString kFrameOpeningsWindow = QStringLiteral("frame_openings_window");
const QString kFrameBearing = QStringLiteral("frame_bearing");
const QString kLoadBearing = QStringLiteral("load_bearing");
const QString kPartition = QStringLiteral("partition");
const Choices kBearings = {{kPartition, QStringLiteral("Non-load-bearing: a flat header, no trimmers")},
                           {kLoadBearing, QStringLiteral("Load-bearing: trimmer studs and a header on edge")}};
const QString kFrameOpeningSelected = QStringLiteral("frame_opening_selected");

bool loadBearingOf(const CommandState& state) { return state.choice(kFrameBearing) == kLoadBearing; }

// The main window's Openings window, wired the first time it is met: what
// it writes goes into the command it shows. Without `create` only one that
// is there already.
OpeningsWindow* openingsWindow(Shared& shared, bool create) {
  if (shared.window == nullptr || shared.host == nullptr) {
    return nullptr;
  }
  OpeningsWindow* window = nullptr;
  if (create) {
    window = OpeningsWindow::of(shared.window);
  } else if (QWidget* top = shared.window->window()) {
    window = top->findChild<OpeningsWindow*>(QString(), Qt::FindDirectChildrenOnly);
  }
  if (window != nullptr && shared.openings.data() != window) {
    shared.openings = window;
    DocumentHost* host = shared.host;
    const auto into = [host](const QString& command, const QString& input, const QString& value) {
      if (!host->chooseInCommand(command, input, value)) {
        qInfo().noquote() << QStringLiteral("BUILD openings: %1 not written, %2 does not run").arg(input, command);
      }
    };
    QObject::connect(window, &OpeningsWindow::textChanged, window, [into](const QString& command, const QString& text) {
      into(command, kFrameOpenings, text);
    });
    QObject::connect(window, &OpeningsWindow::bearingChanged, window, [into](const QString& command, bool bearing) {
      into(command, kFrameBearing, bearing ? kLoadBearing : kPartition);
    });
    QObject::connect(window, &OpeningsWindow::selectedChanged, window, [into](const QString& command, int row) {
      into(command, kFrameOpeningSelected, QString::number(row));
    });
  }
  return window;
}

// What the window shows of a command's state: its openings' text, a
// wall's kind and the sizes the preview shown last laid the frame out
// with (inspectFrame, frameCommand's inspect).
OpeningsWindow::Target openingsTarget(const Shared& shared, const QString& command, const CommandState& state,
                                      bool floor) {
  OpeningsWindow::Target target;
  target.command = command;
  target.floor = floor;
  target.text = state.text(kFrameOpenings);
  target.loadBearing = loadBearingOf(state);
  const Shared::OpeningsSizes sizes = shared.openingsSizes();
  target.wall = sizes.wall;
  target.floorLength = sizes.floorLength;
  target.floorWidth = sizes.floorWidth;
  return target;
}

// The Openings tile, and the hidden inputs the window writes, shown while
// `shown` holds; `floorOf` says whether the state's frame is a floor.
QVector<InputDef> openingsInputs(const SharedPtr& shared, const QString& command,
                                 const std::function<bool(const CommandState&)>& shown,
                                 const std::function<bool(const CommandState&)>& floorOf) {
  const auto hidden = [](const CommandState&) { return false; };
  return {
      choiceInput(kFrameOpeningsWindow, QObject::tr("Openings"), {}, QString())
          .withVisible(shown)
          .withChoiceTile([shared, command, shown, floorOf](const CommandState& state) {
            const bool floor = floorOf(state);
            // The window in step with the panel (live MCP, a member picked);
            // closed while the frame has no openings (Floor / Roof's roof).
            if (OpeningsWindow* window = shared->openings.data()) {
              if (!shown || shown(state)) {
                window->follow(openingsTarget(*shared, command, state, floor));
              } else {
                window->commandEnded(command);
              }
            }
            const std::vector<build::OpeningRow> rows = build::openingRows(state.text(kFrameOpenings), floor);
            const QString title =
                rows.empty() ? QObject::tr("Add openings…") : build::openingsSummary(rows);
            const QString detail = floor || rows.empty() ? QString()
                                   : loadBearingOf(state) ? QObject::tr("Load-bearing")
                                                          : QObject::tr("Non-load-bearing");
            return ChoiceTile{QImage(), title, detail};
          })
          .withButton(kButtonText, QObject::tr("Opens the Openings window: the windows and doors as rows"),
                      [shared, command, floorOf](const CommandState& state, const CommandContext&) {
                        if (OpeningsWindow* window = openingsWindow(*shared, true)) {
                          window->open(openingsTarget(*shared, command, state, floorOf(state)));
                        }
                      })
          .withTooltip(QObject::tr("The openings; a click (or Enter) opens the Openings window")),
      textInput(kFrameOpenings, QObject::tr("Openings Text"))
          .withVisible(hidden)
          .withTooltip(QObject::tr("Openings separated by ';', such as \"600 900x1200 900\"")),
      choiceInput(kFrameBearing, QObject::tr("Wall Kind"), kBearings, kPartition)
          .withVisible(hidden)
          .withTooltip(QObject::tr("A partition's openings get a flat header, a load-bearing wall's trimmers")),
      choiceInput(kFrameOpeningSelected, QObject::tr("Opening Marked"), {}, QStringLiteral("0"))
          .withVisible(hidden)
          .withTooltip(QObject::tr("The opening marked in the view, from 1")),
  };
}

// The preview's openings as markers in the view (mitcad#519): "opening 2"
// at the middle of its framing's members, "> opening 2" for the one the
// Openings window selected.
QJsonArray openingMarkers(const QJsonObject& preview, int selected) {
  QMap<int, std::pair<gp_XYZ, gp_XYZ>> boxes;
  const QString prefix = QStringLiteral("opening.");
  for (const QJsonValue& value : preview.value(QStringLiteral("members")).toArray()) {
    const QJsonObject member = value.toObject();
    const QString key = str(member, "member");
    if (!key.startsWith(prefix)) {
      continue;
    }
    bool ok = false;
    const int number = key.mid(prefix.size()).section(QLatin1Char('.'), 0, 0).toInt(&ok);
    if (!ok) {
      continue;
    }
    for (const char* end : {"start", "end"}) {
      const std::optional<gp_Pnt> point = pointFrom(member.value(QLatin1String(end)));
      if (!point) {
        continue;
      }
      const auto found = boxes.find(number);
      if (found == boxes.end()) {
        boxes.insert(number, {point->XYZ(), point->XYZ()});
        continue;
      }
      gp_XYZ& lo = found->first;
      gp_XYZ& hi = found->second;
      lo.SetCoord(std::min(lo.X(), point->X()), std::min(lo.Y(), point->Y()), std::min(lo.Z(), point->Z()));
      hi.SetCoord(std::max(hi.X(), point->X()), std::max(hi.Y(), point->Y()), std::max(hi.Z(), point->Z()));
    }
  }
  QJsonArray markers;
  for (auto it = boxes.cbegin(); it != boxes.cend(); ++it) {
    const gp_Pnt middle((it.value().first + it.value().second) * 0.5);
    const QString label = QStringLiteral("opening %1").arg(it.key());
    markers.append(marker(it.key() == selected ? QStringLiteral("> ") + label : label, middle));
  }
  return markers;
}

// The openings in the inspection (mitcad#519): "2 openings, non-load-bearing:
// 1 flat header each, no trimmers"; empty without openings.
QString openingsLine(int openings, bool wall, bool loadBearing) {
  if (openings == 0) {
    return {};
  }
  const QString count = openings == 1 ? QObject::tr("1 opening") : QObject::tr("%1 openings").arg(openings);
  if (!wall) {
    return QObject::tr("%1, framed with trimmer and header joists").arg(count);
  }
  return loadBearing ? QObject::tr("%1, load-bearing: a header on edge and trimmer studs each").arg(count)
                     : QObject::tr("%1, non-load-bearing: 1 flat header each, no trimmers").arg(count);
}

// A frame's command ended: its part picker and its Openings window close
// (the picker unless pinned).
std::function<void(bool)> frameEnded(const SharedPtr& shared, const QString& command) {
  return [shared, command](bool) {
    if (PartPicker* picker = shared->picker.data()) {
      picker->commandEnded(command);
    }
    if (OpeningsWindow* window = shared->openings.data()) {
      window->commandEnded(command);
    }
  };
}

// --- The fastener of a frame or a spacing set (mitcad#497; app/COMMANDS.md,
// "Timber", Fasteners)
//
// A wood fastener of the libraries (Fastener: its tile opens the part
// picker of wood fasteners), its size (Auto: sized from the members, or one
// of its rows) and how many at each junction (Count). A frame is fastened
// by default, a spacing set when its Fasteners is on; the choice is
// remembered for the next Timber start (mitcad#485).

const QString kSetFasteners = QStringLiteral("set_fasteners");
const QString kWoodFastener = QStringLiteral("fastener");
const QString kWoodSize = QStringLiteral("fastener_size");
const QString kWoodCount = QStringLiteral("fastener_count");
const QString kWoodAuto = QStringLiteral("auto");

// A wood fastener's key in Fastener: its library and component (its rows
// are Size's).
QString woodKey(const Part& part) { return part.library + QLatin1Char('|') + part.component; }

// The libraries' wood fasteners, each once and without a row, in the
// catalog's order.
QVector<Part> woodFasteners(const Shared& shared) {
  QVector<Part> fasteners;
  for (Part part : shared.catalog.parts(kWoodRole)) {
    const QString key = woodKey(part);
    if (std::any_of(fasteners.begin(), fasteners.end(), [&key](const Part& known) { return known.key == key; })) {
      continue;
    }
    part.config.clear();
    part.partNumber.clear();
    part.ownPreview = false;
    part.key = key;
    fasteners.append(part);
  }
  return fasteners;
}

std::optional<Part> woodFastener(const Shared& shared, const QString& key) {
  for (const Part& part : woodFasteners(shared)) {
    if (part.key == key) {
      return part;
    }
  }
  return std::nullopt;
}

// A wood fastener's rows (Size's choices besides Auto).
QStringList woodRows(const Shared& shared, const QString& key) {
  QStringList rows;
  for (const Part& part : shared.catalog.parts(kWoodRole)) {
    if (woodKey(part) == key && !part.config.isEmpty() && !rows.contains(part.config)) {
      rows << part.config;
    }
  }
  return rows;
}

Choices woodSizeChoices(const Shared& shared, const QString& key) {
  // In the interface language: the panel shows this list as it is
  // (mitcad#3938).
  Choices sizes{{kWoodAuto, QCoreApplication::translate("Choice", "Auto: from the members")}};
  for (const QString& row : woodRows(shared, key)) {
    sizes.append({row, row});
  }
  return sizes;
}

// How well a wood fastener suits the default (mitcad#516), 0 best: the one
// a library marks `wood.default` (Mitcad's library: the countersunk wood
// screw), then a screw driven flush (seated by its head's top: `wood.seat`
// head_top, or a countersunk or bugle head without a seat, the model's
// rule, mitcad#512), then another screw, then a nail.
int woodDefaultRank(const Part& part) {
  const QJsonObject wood = part.build.value(QStringLiteral("wood")).toObject();
  if (wood.value(QStringLiteral("default")).toBool()) {
    return 0;
  }
  if (str(wood, "kind") != QStringLiteral("screw")) {
    return 3;
  }
  const QString seat = str(wood, "seat");
  const QString head = str(wood, "head").toLower();
  const bool flush = seat == QStringLiteral("head_top") ||
                     (seat.isEmpty() && (head.contains(QStringLiteral("countersunk")) || head.contains(QStringLiteral("bugle"))));
  return flush ? 1 : 2;
}

// The wood fastener a frame, a spacing set or a timber junction starts
// with where none is chosen (mitcad#516): the first of the best rank, in
// the catalog's order; parts.cend() without one. Not the catalog's order
// alone: by name the pan-head connector screw came first, and every
// frame's screws stood proud of the wood.
QVector<Part>::const_iterator defaultWoodFastener(const QVector<Part>& parts) {
  auto best = parts.cend();
  int bestRank = 4;
  for (auto it = parts.cbegin(); it != parts.cend(); ++it) {
    if (!it->isWoodFastener()) {
      continue;
    }
    const int rank = woodDefaultRank(*it);
    if (rank < bestRank) {
      best = it;
      bestRank = rank;
    }
  }
  return best;
}

// The fastener the tool starts with: the one chosen last, else the
// default wood fastener (defaultWoodFastener).
QString startingWoodFastener(const Shared& shared) {
  const QVector<Part> fasteners = woodFasteners(shared);
  if (std::any_of(fasteners.begin(), fasteners.end(),
                  [&shared](const Part& part) { return part.key == shared.timber.fastener; })) {
    return shared.timber.fastener;
  }
  const auto chosen = defaultWoodFastener(fasteners);
  return chosen == fasteners.cend() ? QString() : chosen->key;
}

// Fastener, Size and Count as the tool remembers them, the wood fasteners
// read (a mode that fastens is shown).
void startFasteners(Shared& shared, CommandState& state, const CommandContext& context) {
  shared.catalog.refresh(kWoodRole, context);
  if (!woodFastener(shared, state.choice(kWoodFastener))) {
    state.setChoice(kWoodFastener, startingWoodFastener(shared));
  }
  const QString size = shared.timber.fastenerSize;
  state.setChoice(kWoodSize, woodRows(shared, state.choice(kWoodFastener)).contains(size) ? size : kWoodAuto);
}

// How many at each junction (at least one; 2 when not a number).
int woodCount(const CommandState& state) {
  double count = state.value(kWoodCount);
  if (!std::isfinite(count)) {
    bool ok = false;
    count = state.text(kWoodCount).trimmed().toDouble(&ok);
    if (!ok) {
      count = 2.0;
    }
  }
  return std::max(1, static_cast<int>(std::lround(count)));
}

// The fastener's `part` for the model: its row unless Auto.
std::optional<QJsonObject> woodFastenerRef(const Shared& shared, const CommandState& state) {
  const std::optional<Part> part = woodFastener(shared, state.choice(kWoodFastener));
  if (!part) {
    return std::nullopt;
  }
  QJsonObject ref = part->ref();
  ref.remove(QStringLiteral("config"));
  const QString size = state.choice(kWoodSize);
  if (!size.isEmpty() && size != kWoodAuto) {
    ref.insert(QStringLiteral("config"), size);
  }
  return ref;
}

// The fastener in words: "3 x Ring nail 3.1x90 at each junction", "2 x
// Wood screw at each junction, sized from the members"; empty without one.
QString woodText(const Shared& shared, const CommandState& state) {
  const std::optional<Part> part = woodFastener(shared, state.choice(kWoodFastener));
  if (!part) {
    return {};
  }
  const QString size = state.choice(kWoodSize);
  const bool sized = size.isEmpty() || size == kWoodAuto;
  return sized ? QObject::tr("%1 × %2 at each junction, sized from the members").arg(woodCount(state)).arg(part->name)
               : QObject::tr("%1 × %2 %3 at each junction").arg(woodCount(state)).arg(part->name, size);
}

// The fastener's tile (as the part's, mitcad#427).
ChoiceTile woodTile(Shared& shared, const CommandState& state) {
  const std::optional<Part> part = woodFastener(shared, state.choice(kWoodFastener));
  if (!part) {
    return {QImage(), QObject::tr("No wood fasteners"), QString()};
  }
  const QString kind = str(part->build.value(QStringLiteral("wood")).toObject(), "kind");
  return {shared.thumbnail(*part), part->name, kind == QStringLiteral("nail") ? QObject::tr("Nail") : QObject::tr("Screw")};
}

// What Fastener asks the part picker for: the wood fasteners, chosen into
// Fastener of `command`.
PickerRequest woodRequest(const Shared& shared, const QString& command, const CommandState& state) {
  PickerRequest request;
  request.command = command;
  request.title = QObject::tr("Fastener");
  request.parts = pickerParts(woodFasteners(shared));
  request.current = state.choice(kWoodFastener);
  request.input = kWoodFastener;
  return request;
}

// Fastener, Size and Count, shown while `shown` holds.
QVector<InputDef> woodInputs(const SharedPtr& shared, const QString& command,
                             const std::function<bool(const CommandState&)>& shown) {
  return {
      choiceInput(kWoodFastener, QObject::tr("Fastener"), {}, QString())
          .withVisible(shown)
          .withChoices([shared](const CommandState&) {
            Choices choices;
            for (const Part& part : woodFasteners(*shared)) {
              choices.append({part.key, part.name});
            }
            return choices;
          })
          .withChoiceTile([shared](const CommandState& state) { return woodTile(*shared, state); })
          .withButton(kButtonText, buttonTip(),
                      [shared, command](const CommandState& state, const CommandContext&) {
                        if (PartPicker* picker = partPicker(*shared, true)) {
                          picker->ask(woodRequest(*shared, command, state));
                        }
                      })
          .withOnChange([shared](CommandState& state, const CommandContext&) {
            // Another fastener: Auto unless it has the row chosen.
            if (!woodRows(*shared, state.choice(kWoodFastener)).contains(state.choice(kWoodSize))) {
              state.setChoice(kWoodSize, kWoodAuto);
            }
            shared->timber.fastener = state.choice(kWoodFastener);
            if (PartPicker* picker = shared->picker.data();
                picker != nullptr && picker->isVisible() && picker->input() == kWoodFastener) {
              picker->setCurrent(state.choice(kWoodFastener));
            }
          })
          .withTooltip(QObject::tr("The wood screw or nail; a click (or Enter) opens the component picker")),
      choiceInput(kWoodSize, QObject::tr("Size"), {{kWoodAuto, QStringLiteral("Auto: from the members")}}, kWoodAuto)
          .withVisible(shown)
          .withChoices([shared](const CommandState& state) {
            return woodSizeChoices(*shared, state.choice(kWoodFastener));
          })
          .withTooltip(QObject::tr("The fastener's size, or Auto: sized from the members it joins")),
      valueInput(kWoodCount, QObject::tr("Count"), ValueKind::Unitless, QStringLiteral("2"))
          .withVisible(shown)
          .withTooltip(QObject::tr("How many at each junction, in a row along the contact")),
  };
}

// The lead of the timber frame a BUILD part is a member of (empty: none). A
// frame along sketch lines' profiles (mitcad#5579) are Profile Frame's.
QString frameLeadOf(const BuildPart& part) {
  return str(part.raw, "frame_kind") == QStringLiteral("lines") ? QString() : str(part.raw, "frame");
}

// A frame's definition as its lead's record keeps it.
QJsonObject frameDefinition(const BuildPart& lead) {
  return lead.raw.value(QStringLiteral("framing")).toObject().value(QStringLiteral("definition")).toObject();
}

// The wall frame a Start or End click is on (a corner or T-junction with
// it): its lead and its base's height in the host.
std::optional<std::pair<QString, double>> wallClicked(const Shared& shared, const CommandState& state,
                                                      const QString& key) {
  const Selection& items = state.items(key);
  const std::optional<BuildPart> member = items.isEmpty() ? std::nullopt : shared.partAt(items.first().occurrence);
  const QString lead = member ? frameLeadOf(*member) : QString();
  if (lead.isEmpty()) {
    return std::nullopt;
  }
  for (const BuildPart& part : shared.designParts()) {
    if (part.component != lead) {
      continue;
    }
    const QJsonObject definition = frameDefinition(part);
    if (str(definition, "kind") != kWall) {
      return std::nullopt;
    }
    const std::optional<gp_Pnt> base = pointFrom(definition.value(QStringLiteral("start")));
    return std::make_pair(lead, base ? base->Z() : 0.0);
  }
  return std::nullopt;
}

// A frame from the panel: build_frame's fields.
struct FramePlacement {
  QJsonObject fields;
  QString problem;
  QString what; // "wall 3600 x 2400 mm", for the panel and the log
  // The problem only says which click comes next (mitcad#2854): a hint in
  // the panel, not a failure.
  bool asks = false;
};

// A wall's size for the panel and the log: "wall 3600 x 2400 mm".
QString wallWhat(double length, double height) {
  return QObject::tr("wall %1 × %2 mm").arg(length, 0, 'f', 0).arg(height, 0, 'f', 0);
}

// A wall's Corner (mitcad#510): Butt unless Lapped plates or Straight
// (mitcad#524) is chosen.
QString frameCornerOf(const CommandState& state) {
  const QString corner = state.choice(kFrameCorner);
  return corner == kLapped || corner == kStraight ? corner : kButt;
}

// A Start on another body's face (case B, mitcad#524): a face not of a
// timber wall frame's member (those are case A, wallClicked), as the model
// takes it (`face`: the body, the face's name, its occurrence from the
// root).
std::optional<QJsonObject> faceClicked(const Shared& shared, const CommandState& state) {
  const Selection& items = state.items(kStart);
  if (items.isEmpty() || items.first().kind != SelectKind::Face || items.first().name.isEmpty() ||
      wallClicked(shared, state, kStart)) {
    return std::nullopt;
  }
  const SelectionItem& item = items.first();
  return QJsonObject{{QStringLiteral("body"), item.owner},
                     {QStringLiteral("face"), item.name},
                     {QStringLiteral("occurrence"), item.occurrence}};
}

// From as the model takes it: "a", "b" or "middle" (mitcad#514).
QString frameFromOf(const CommandState& state) {
  const QString from = state.choice(kFrameFrom);
  return from == QStringLiteral("b") || from == QStringLiteral("middle") ? from : QStringLiteral("a");
}

// Where along a wall's side (the junction's `from` and `offset`,
// mitcad#514): "flush with End A", "1200 mm from End B", "at the middle",
// "300 mm from the middle"; empty without them.
QString sidePlaceText(const QJsonObject& junction) {
  const QString from = str(junction, "from");
  const QJsonValue offset = junction.value(QStringLiteral("offset"));
  if (from.isEmpty() || !offset.isDouble()) {
    return {};
  }
  const double mm = offset.toDouble();
  const bool zero = std::abs(mm) < 0.05;
  if (from == QStringLiteral("middle")) {
    return zero ? QObject::tr("at the middle") : QObject::tr("%1 mm from the middle").arg(mm, 0, 'f', 0);
  }
  const QString end = build::endLabel(from);
  return zero ? QObject::tr("flush with %1").arg(end) : QObject::tr("%1 mm from %2").arg(mm, 0, 'f', 0).arg(end);
}

// Where a wall started on another wall's side meets it (the answer's
// `junction`, mitcad#493, mitcad#510, mitcad#514): butting "Wall 2: from
// Wall 1's side, flush with End A (butt)", "Wall 2: from Wall 1's side,
// 1200 mm from End B (butt)", "Wall 2: from Wall 1's End A (butt corner)";
// lapped "Wall 2: an L corner at Wall 1's End B (lapped plates)", "Wall 2:
// a T on Wall 1, at the middle"; and the wall its end butts against with
// the wall's length between the faces (mitcad#515): "Wall 4: from Wall 2's
// side, 1200 mm from End A, to Wall 1's side (butt), 2952 mm"; empty
// without one.
QString junctionText(const QJsonValue& value, const QString& name) {
  const QJsonObject junction = value.toObject();
  if (junction.isEmpty()) {
    return {};
  }
  const QString wall = str(junction, "wall");
  const QString kind = str(junction, "kind");
  const QString end = build::endLabel(str(junction, "end"));
  const QString place = sidePlaceText(junction);
  const QJsonObject to = junction.value(QStringLiteral("to")).toObject();
  const QString toWall = str(to, "wall");
  // ", to Wall 1's side" before the corner, ", 2952 mm" after it.
  const QString toText = toWall.isEmpty()                         ? QString()
                         : to.value(QStringLiteral("face")).toBool() ? QObject::tr(", to a face of %1").arg(toWall)
                                                                     : QObject::tr(", to %1's side").arg(toWall);
  const QString run = toWall.isEmpty() ? QString()
                                       : QObject::tr(", %1 mm").arg(junction.value(QStringLiteral("run")).toDouble(), 0, 'f', 0);
  // On another body's face (mitcad#524): where its base is.
  const QJsonObject base = junction.value(QStringLiteral("base")).toObject();
  const double z = base.value(QStringLiteral("z")).toDouble();
  const QString baseText = str(base, "on") == QStringLiteral("floor")
                               ? QObject::tr(", base on %1's top (z %2 mm)").arg(str(base, "body")).arg(z, 0, 'f', 0)
                           : str(base, "on") == QStringLiteral("face")
                               ? QObject::tr(", base at the face's bottom edge (z %1 mm)").arg(z, 0, 'f', 0)
                               : QObject::tr(", base at z %1 mm").arg(z, 0, 'f', 0);
  if (kind == QStringLiteral("face")) {
    return QObject::tr("%1: from a face of %2, %3%4%5%6").arg(name, wall, place, toText, run, baseText);
  }
  if (kind == QStringLiteral("face_end")) {
    return QObject::tr("%1: from the end face of %2 (butt corner)%3%4%5").arg(name, wall, toText, run, baseText);
  }
  if (kind == QStringLiteral("face_straight")) {
    return QObject::tr("%1: in line beyond the end face of %2 (straight)%3%4%5")
        .arg(name, wall, toText, run, baseText);
  }
  if (kind == QStringLiteral("straight")) {
    return QObject::tr("%1: in line beyond %2's %3 (straight)%4%5").arg(name, wall, end, toText, run);
  }
  if (kind == QStringLiteral("side")) {
    return QObject::tr("%1: from %2's side, %3%4 (butt)%5").arg(name, wall, place, toText, run);
  }
  if (kind == QStringLiteral("end")) {
    return QObject::tr("%1: from %2's %3%4 (butt corner)%5").arg(name, wall, end, toText, run);
  }
  if (kind == QStringLiteral("L")) {
    return QObject::tr("%1: an L corner at %2's %3%4 (lapped plates)%5").arg(name, wall, end, toText, run);
  }
  return QObject::tr("%1: a T on %2, %3%4%5").arg(name, wall, place, toText, run);
}

// What Length Auto did (mitcad#536), from the answer's `junction` and the
// wall's `length` as worked out: "Length Auto: the run met a face of Body3,
// the wall 7819 mm", "Length Auto: the run met Wall 2's side, the wall 3453
// mm", "Length Auto: the run met no wall or face, Length 3600 mm"; empty
// without Auto.
QString autoEndText(const QJsonObject& fields, const QJsonObject& answer) {
  if (!fields.value(QStringLiteral("auto_end")).toBool()) {
    return {};
  }
  const QJsonObject junction = answer.value(QStringLiteral("junction")).toObject();
  const QJsonValue worked = answer.value(QStringLiteral("length"));
  const double length = junction.contains(QStringLiteral("length")) ? junction.value(QStringLiteral("length")).toDouble()
                        : worked.isDouble()                         ? worked.toDouble()
                                                                    : kNaN;
  const QString mm = std::isfinite(length) ? QObject::tr("%1 mm").arg(length, 0, 'f', 0) : QObject::tr("?");
  const QJsonObject to = junction.value(QStringLiteral("to")).toObject();
  if (to.value(QStringLiteral("auto")).toBool()) {
    const QString met = to.value(QStringLiteral("face")).toBool()
                            ? QObject::tr("a face of %1").arg(str(to, "wall"))
                            : QObject::tr("%1's side").arg(str(to, "wall"));
    return QObject::tr("Length Auto: the run met %1, the wall %2").arg(met, mm);
  }
  return QObject::tr("Length Auto: the run met no wall or face, Length %1").arg(mm);
}

FramePlacement framePlacement(const Shared& shared, const CommandState& state, const CommandContext& context,
                              const Part& part) {
  FramePlacement result;
  const QString kind = frameKindOf(state);
  if (!part.isTimber() || !part.cutToLength()) {
    result.problem = QObject::tr("Choose timber for the frame's members.");
    return result;
  }
  QJsonObject fields{{QStringLiteral("kind"), kind},
                     {QStringLiteral("part"), part.ref()},
                     {QStringLiteral("spacing"), expressionOr(state, kFrameSpacing, defaultFrameSpacing(kind))}};
  // The fastener chosen, its size and count (mitcad#497).
  if (state.checked(kFrameFasteners)) {
    if (const std::optional<QJsonObject> fastener = woodFastenerRef(shared, state)) {
      fields.insert(QStringLiteral("fastener"), *fastener);
      fields.insert(QStringLiteral("fastener_count"), woodCount(state));
    }
  }
  if (kind == kRoof) {
    QStringList walls;
    for (const SelectionItem& item : state.items(kFrameWalls)) {
      const std::optional<BuildPart> member = shared.partAt(item.occurrence);
      const QString lead = member ? frameLeadOf(*member) : QString();
      if (!lead.isEmpty() && !walls.contains(lead)) {
        walls << lead;
      }
    }
    if (walls.size() < 2) {
      result.problem = QObject::tr("Pick a member of each of the two wall frames the roof stands on.");
      result.asks = true;
      return result;
    }
    const QString roof = state.choice(kFrameRoof).isEmpty() ? QStringLiteral("gable") : state.choice(kFrameRoof);
    fields.insert(QStringLiteral("walls"), QJsonArray{walls[0], walls[1]});
    fields.insert(QStringLiteral("roof"), roof);
    fields.insert(QStringLiteral("overhang"), expressionOr(state, kFrameOverhang, QStringLiteral("300 mm")));
    if (roof == QStringLiteral("gable") || !state.checked(kFramePitchAuto)) {
      fields.insert(QStringLiteral("pitch"), expressionOr(state, kFramePitch, QStringLiteral("30 deg")));
    }
    result.what = QObject::tr("%1 roof").arg(cmd::shownLabel(kFrameRoofs, roof).toLower());
    result.fields = fields;
    return result;
  }
  // After Place (mitcad#513): the next wall or floor waits for a click, not
  // previewed from the origin on top of the one placed there.
  if (state.checked(kPlacedOne) && state.items(kStart).isEmpty() && state.items(kEndPoint).isEmpty()) {
    result.problem = kind == kFloor ? QObject::tr("Click where the next floor starts.")
                                    : QObject::tr("Click where the next wall starts.");
    result.asks = true;
    return result;
  }
  // From the start clicked (else the host's origin) to the end clicked
  // (else Length along Direction), level with the start.
  gp_Pnt start(0.0, 0.0, 0.0);
  if (const std::optional<gp_Pnt> picked = build::pickPoint(kStart, state, context)) {
    start = build::inHost(*picked, context);
  }
  const QString axis = state.choice(kFrameAlong).isEmpty() ? QStringLiteral("x") : state.choice(kFrameAlong);
  const gp_Vec along = axis == QStringLiteral("y")    ? gp_Vec(0, 1, 0)
                       : axis == QStringLiteral("-x") ? gp_Vec(-1, 0, 0)
                       : axis == QStringLiteral("-y") ? gp_Vec(0, -1, 0)
                                                      : gp_Vec(1, 0, 0);
  const gp_Vec left = gp_Vec(0, 0, 1).Crossed(along);
  const double length = millimetresOf(state, kFrameLength, kind == kFloor ? 4000.0 : 3600.0);
  const double width = millimetresOf(state, kFrameWidth, 3000.0);
  std::optional<gp_Pnt> end;
  if (const std::optional<gp_Pnt> picked = build::pickPoint(kEndPoint, state, context)) {
    end = build::inHost(*picked, context);
    end->SetZ(start.Z());
  }
  QString problem;
  const QJsonArray openings = openingsOf(state.text(kFrameOpenings), kind == kFloor, problem);
  if (!problem.isEmpty()) {
    result.problem = problem;
    return result;
  }
  if (!openings.isEmpty()) {
    fields.insert(QStringLiteral("openings"), openings);
  }
  if (kind == kFloor) {
    QVector<gp_Pnt> corners;
    if (end) {
      corners = {start, gp_Pnt(end->X(), start.Y(), start.Z()), *end, gp_Pnt(start.X(), end->Y(), start.Z())};
    } else {
      corners = {start, start.Translated(along * length), start.Translated(along * length + left * width),
                 start.Translated(left * width)};
    }
    const double a = corners[0].Distance(corners[1]);
    const double b = corners[1].Distance(corners[2]);
    if (a < 1.0 || b < 1.0) {
      result.problem = QObject::tr("Click two opposite corners of the floor, or give its length and width.");
      return result;
    }
    QJsonArray outline;
    for (const gp_Pnt& corner : corners) {
      outline.append(build::pointJson(corner));
    }
    fields.insert(QStringLiteral("outline"), outline);
    if (state.checked(kFrameBlocking)) {
      fields.insert(QStringLiteral("blocking"), 1);
    }
    result.what = QObject::tr("floor %1 × %2 mm").arg(a, 0, 'f', 0).arg(b, 0, 'f', 0);
  } else {
    // A start or end on another wall frame: a corner or a T-junction with
    // it, at its base's height.
    QJsonObject joins;
    const std::optional<std::pair<QString, double>> startWall = wallClicked(shared, state, kStart);
    const std::optional<std::pair<QString, double>> endWall = wallClicked(shared, state, kEndPoint);
    if (startWall) {
      joins.insert(QStringLiteral("start"), startWall->first);
      start.SetZ(startWall->second);
    } else if (endWall) {
      start.SetZ(endWall->second);
    }
    if (endWall) {
      joins.insert(QStringLiteral("end"), endWall->first);
    }
    const QString height = expressionOr(state, kFrameHeight, QStringLiteral("2400 mm"));
    const QJsonObject plates{{QStringLiteral("top"), state.choice(kFrameTop) == QStringLiteral("2") ? 2 : 1}};
    // How it meets the walls it starts or ends on (mitcad#510).
    fields.insert(QStringLiteral("corner"), frameCornerOf(state));
    // Its openings framed by its kind (mitcad#519): a new wall a partition
    // unless Load-bearing is chosen.
    fields.insert(QStringLiteral("load_bearing"), loadBearingOf(state));
    if (startWall) {
      // A start on another wall's side or end face (mitcad#493, mitcad#510):
      // square to it, from the side or the end butting, else an L corner
      // near one of its ends or a T, as the model works it out; as far as
      // the end clicked is along it, else Length.
      fields.insert(QStringLiteral("joins"), joins);
      fields.insert(QStringLiteral("square"), true);
      fields.insert(QStringLiteral("start"), build::pointJson(start));
      if (end) {
        fields.insert(QStringLiteral("end"), build::pointJson(*end));
      } else {
        fields.insert(QStringLiteral("length"), expressionOr(state, kFrameLength, defaultFrameLength(kind)));
        // Auto: to the wall its run meets, else Length (mitcad#515).
        fields.insert(QStringLiteral("auto_end"), state.choice(kFrameLengthMode) != kTyped);
      }
      // Where along that wall: From and Offset once typed, else the click,
      // snapped (mitcad#514).
      if (state.checked(kFrameOffsetTyped)) {
        fields.insert(QStringLiteral("from"), frameFromOf(state));
        fields.insert(QStringLiteral("offset"), expressionOr(state, kFrameOffset, QStringLiteral("0 mm")));
      }
      if (const std::optional<double> snap = build::pickSnap(kStart, state)) {
        fields.insert(QStringLiteral("snap"), *snap);
      }
      fields.insert(QStringLiteral("height"), height);
      fields.insert(QStringLiteral("plates"), plates);
      // The length the model works out replaces it (inspectFrame).
      result.what = wallWhat(length, millimetresOf(state, kFrameHeight, 2400.0));
      result.fields = fields;
      return result;
    }
    if (const std::optional<QJsonObject> face = faceClicked(shared, state)) {
      // A start on another body's face (case B, mitcad#524): square from
      // it on its outward side, on the floor under the click, the body not
      // changed; as far as the end clicked, else to the wall or face its
      // run meets (Auto), else Length.
      fields.insert(QStringLiteral("square"), true);
      fields.insert(QStringLiteral("face"), *face);
      fields.insert(QStringLiteral("start"), build::pointJson(start));
      if (!joins.isEmpty()) {
        fields.insert(QStringLiteral("joins"), joins);
      }
      if (end) {
        fields.insert(QStringLiteral("end"), build::pointJson(*end));
      } else {
        fields.insert(QStringLiteral("length"), expressionOr(state, kFrameLength, defaultFrameLength(kind)));
        fields.insert(QStringLiteral("auto_end"), state.choice(kFrameLengthMode) != kTyped);
      }
      if (state.checked(kFrameOffsetTyped)) {
        fields.insert(QStringLiteral("from"), frameFromOf(state));
        fields.insert(QStringLiteral("offset"), expressionOr(state, kFrameOffset, QStringLiteral("0 mm")));
      }
      if (const std::optional<double> snap = build::pickSnap(kStart, state)) {
        fields.insert(QStringLiteral("snap"), *snap);
      }
      fields.insert(QStringLiteral("height"), height);
      fields.insert(QStringLiteral("plates"), plates);
      result.what = wallWhat(length, millimetresOf(state, kFrameHeight, 2400.0));
      result.fields = fields;
      return result;
    }
    gp_Pnt last = end ? *end : start.Translated(along * length);
    last.SetZ(start.Z());
    if (start.Distance(last) < 1.0) {
      result.problem = QObject::tr("Click where the wall ends, or give its length.");
      return result;
    }
    if (!joins.isEmpty()) {
      fields.insert(QStringLiteral("joins"), joins);
    }
    fields.insert(QStringLiteral("start"), build::pointJson(start));
    fields.insert(QStringLiteral("end"), build::pointJson(last));
    fields.insert(QStringLiteral("height"), height);
    fields.insert(QStringLiteral("plates"), plates);
    result.what = wallWhat(start.Distance(last), millimetresOf(state, kFrameHeight, 2400.0));
  }
  result.fields = fields;
  return result;
}

// A frame's preview (build_preview with `frame`, and `component` for a
// frame laid out again): its members as boxes, their roles counted.
struct FramePreview {
  QJsonObject answer;
  TopoDS_Shape shape;
  build::FrameText counts; // "5 stud, 2 king stud, ..."
  QString error;
};

FramePreview previewFrame(const QJsonObject& frame, const QString& component, const CommandContext& context) {
  FramePreview result;
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("build_preview")}, {QStringLiteral("frame"), frame}};
  if (!component.isEmpty()) {
    request.insert(QStringLiteral("component"), component);
  }
  try {
    result.answer = context.queryObject(request);
  } catch (const std::exception& error) {
    result.error = errorText(error);
    return result;
  }
  result.error = problemsOf(result.answer);
  result.counts = build::frameMemberCounts(result.answer.value(QStringLiteral("roles")).toObject());
  BRep_Builder builder;
  TopoDS_Compound boxes;
  builder.MakeCompound(boxes);
  bool any = false;
  for (const QJsonValue& value : result.answer.value(QStringLiteral("members")).toArray()) {
    const QJsonObject member = value.toObject();
    const std::optional<gp_Pnt> from = pointFrom(member.value(QStringLiteral("start")));
    const std::optional<gp_Pnt> to = pointFrom(member.value(QStringLiteral("end")));
    const std::optional<gp_Pnt> x = pointFrom(member.value(QStringLiteral("x")));
    const QJsonArray section = member.value(QStringLiteral("section")).toArray();
    if (!from || !to || !x || section.size() < 2 || from->Distance(*to) < 1e-6 ||
        gp_Vec(x->XYZ()).Magnitude() < 1e-9) {
      continue;
    }
    build::Frame at;
    at.origin = *from;
    at.z = gp_Dir(gp_Vec(*from, *to));
    at.x = gp_Dir(gp_Vec(x->XYZ()));
    at.valid = true;
    const TopoDS_Shape box = build::boxAlong(at, section[0].toDouble(), section[1].toDouble(), from->Distance(*to));
    if (!box.IsNull()) {
      builder.Add(boxes, box);
      any = true;
    }
  }
  if (any) {
    result.shape = boxes;
  }
  return result;
}

// The inspection of Wall and Floor / Roof (mitcad#520).
Inspection inspectFrame(const SharedPtr& shared, const CommandState& state, const CommandContext& context) {
  Inspection result;
  Part part;
  if (!chosenPart(*shared, state, part)) {
    result.error = noPartsText(*shared, kTimberRole);
    return result;
  }
  const build::Host host = build::buildHost(context);
  const QString kind = frameKindOf(state);
  QStringList lines{QStringLiteral("<b>%1</b>").arg(part.name.toHtmlEscaped()),
                    QObject::tr("Adds to: %1").arg(host.name).toHtmlEscaped()};
  const FramePlacement placed = framePlacement(*shared, state, context, part);
  if (kind != kRoof && state.items(kStart).isEmpty()) {
    // After Place only a click (mitcad#513).
    const QString what = kind == kFloor ? QObject::tr("floor") : QObject::tr("wall");
    result.viewHint = state.checked(kPlacedOne)
                          ? QObject::tr("Click where the next %1 starts").arg(what)
                          : QObject::tr("Click where the %1 starts, or press Enter: from the origin along Direction")
                                .arg(what);
  } else if (kind == kRoof && state.items(kFrameWalls).size() < 2) {
    result.viewHint = QObject::tr("Click a member of each of the two walls the roof stands on");
  } else if (placed.fields.value(QStringLiteral("square")).toBool() && state.items(kEndPoint).isEmpty()) {
    result.viewHint = QObject::tr("Click where the wall ends, or press Enter: Length square to the wall clicked");
  }
  if (!placed.problem.isEmpty()) {
    result.text = lines.join(QStringLiteral("<br>"));
    result.error = placed.problem;
    // A click still to come is guidance, not a failure (mitcad#2854); a
    // part that is no timber, openings that do not fit or a wall of no
    // length stay errors.
    result.asks = placed.asks;
    result.log = QStringLiteral("frame %1 waiting: %2; adds to %3; part %4")
                     .arg(kind, logname::text(placed.problem), host.name, part.name);
    return result;
  }
  const FramePreview preview = previewFrame(placed.fields, QString(), context);
  result.shape = preview.shape;
  const int count = preview.answer.value(QStringLiteral("count")).toInt();
  const QString name = str(preview.answer, "name");
  // A wall started on another wall's side: the corner or T it makes, its
  // length as the model works it out (mitcad#493).
  const QJsonValue junction = preview.answer.value(QStringLiteral("junction"));
  const QString joined = junctionText(junction, name);
  // Its run meets a wall (mitcad#515): Enter places it to that wall.
  const QJsonObject metWall = junction.toObject().value(QStringLiteral("to")).toObject();
  if (metWall.value(QStringLiteral("auto")).toBool() && state.items(kEndPoint).isEmpty()) {
    // Or another body's face (mitcad#524).
    result.viewHint = metWall.value(QStringLiteral("face")).toBool()
                          ? QObject::tr("Click where the wall ends, or press Enter: to a face of %1").arg(str(metWall, "wall"))
                          : QObject::tr("Click where the wall ends, or press Enter: to %1's side").arg(str(metWall, "wall"));
  }
  const QString what =
      joined.isEmpty() ? placed.what
                       : wallWhat(junction.toObject().value(QStringLiteral("length")).toDouble(),
                                  millimetresOf(state, kFrameHeight, 2400.0));
  // The frame is a component of its own in the host (mitcad#522).
  const QString addsTo = QObject::tr("%1 in %2").arg(name, host.name);
  lines[1] = QObject::tr("Adds to: %1").arg(addsTo).toHtmlEscaped();
  lines << QObject::tr("%1, %2: %n member(s)", nullptr, count).arg(name, what).toHtmlEscaped();
  if (!joined.isEmpty()) {
    lines << joined.toHtmlEscaped();
  }
  // What Length Auto ran to and the wall's length, also when the preview
  // is refused (mitcad#536).
  const QString autoEnd = autoEndText(placed.fields, preview.answer);
  if (!autoEnd.isEmpty()) {
    lines << autoEnd.toHtmlEscaped();
  }
  if (!preview.counts.shown.isEmpty()) {
    lines << preview.counts.shown.toHtmlEscaped();
  }
  // Plates longer than their timber comes, spliced over studs (mitcad#536).
  const build::FrameText spliced = build::frameSplices(preview.answer.value(QStringLiteral("splices")).toArray());
  if (!spliced.shown.isEmpty()) {
    lines << spliced.shown.toHtmlEscaped();
  }
  // The openings by the wall's kind, marked in the view, and the sizes the
  // Openings window checks its rows against (mitcad#519).
  const int openings = static_cast<int>(placed.fields.value(QStringLiteral("openings")).toArray().size());
  const bool loadBearing = placed.fields.value(QStringLiteral("load_bearing")).toBool(true);
  const QString openingText = openingsLine(openings, kind == kWall, loadBearing);
  if (!openingText.isEmpty()) {
    lines << openingText.toHtmlEscaped();
  }
  const int marked = state.choice(kFrameOpeningSelected).toInt();
  QJsonArray markers = openingMarkers(preview.answer, marked);
  // The ends From names, of the wall or the face it starts on (mitcad#6293).
  for (const QJsonValue& end : build::fromEndMarkers(preview.answer.value(QStringLiteral("from_ends")))) {
    markers.append(end);
  }
  result.report = {{QStringLiteral("markers"), markers}};
  {
    Shared::OpeningsSizes sizes;
    if (kind == kWall) {
      const std::optional<gp_Pnt> from = pointFrom(placed.fields.value(QStringLiteral("start")));
      const std::optional<gp_Pnt> to = pointFrom(placed.fields.value(QStringLiteral("end")));
      sizes.wall.length = !joined.isEmpty() ? junction.toObject().value(QStringLiteral("length")).toDouble()
                          : from && to   ? std::hypot(to->X() - from->X(), to->Y() - from->Y())
                                         : kNaN;
      sizes.wall.height = millimetresOf(state, kFrameHeight, 2400.0);
      sizes.wall.topPlates = state.choice(kFrameTop) == QStringLiteral("2") ? 2 : 1;
      sizes.wall.studThick = std::min(part.sectionWidth(), part.sectionHeight());
      sizes.wall.studDepth = std::max(part.sectionWidth(), part.sectionHeight());
      sizes.wall.loadBearing = loadBearing;
    } else if (kind == kFloor) {
      const QJsonArray outline = placed.fields.value(QStringLiteral("outline")).toArray();
      if (outline.size() == 4) {
        const gp_Pnt p0 = pointFrom(outline[0]).value_or(gp_Pnt());
        const gp_Pnt p1 = pointFrom(outline[1]).value_or(gp_Pnt());
        const gp_Pnt p2 = pointFrom(outline[2]).value_or(gp_Pnt());
        sizes.floorLength = p0.Distance(p1);
        sizes.floorWidth = p1.Distance(p2);
      }
    }
    shared->setOpeningsSizes(sizes);
  }
  const bool fastened = placed.fields.contains(QStringLiteral("fastener"));
  const QString fastening = woodText(*shared, state); // mitcad#497
  lines << (fastened ? fastening.toHtmlEscaped()
                     : state.checked(kFrameFasteners) ? QObject::tr("No wood fasteners in the libraries: no fasteners")
                                                      : QObject::tr("No fasteners"));
  QStringList warnings;
  for (const QJsonValue& warning : preview.answer.value(QStringLiteral("warnings")).toArray()) {
    warnings << mitcad::modelMessage(warning.toString());
    lines << QStringLiteral("<i>%1</i>").arg(mitcad::modelMessage(warning.toString()).toHtmlEscaped());
  }
  result.text = lines.join(QStringLiteral("<br>"));
  result.error = preview.error;
  result.log = QStringLiteral("frame %1 %2, %3, %4 member(s) (%5); fasteners %6%7; adds to %8; part %9")
                   .arg(kind, name, what)
                   .arg(count)
                   .arg(preview.counts.logged, fastened ? QStringLiteral("yes") : QStringLiteral("no"),
                        warnings.isEmpty() ? QString() : QStringLiteral("; warnings: ") + logname::text(warnings.join(QStringLiteral(" / "))),
                        addsTo, part.name);
  if (!joined.isEmpty()) {
    result.log += QStringLiteral("; %1").arg(joined);
  }
  if (kind == kWall) {
    result.log += QStringLiteral("; corner %1").arg(frameCornerOf(state)); // mitcad#510
  }
  if (openings > 0) {
    // mitcad#519: their framing by the wall's kind, the one marked.
    result.log += QStringLiteral("; openings %1%2%3")
                      .arg(openings)
                      .arg(kind != kWall ? QString()
                           : loadBearing ? QStringLiteral(", load-bearing")
                                         : QStringLiteral(", non-load-bearing"),
                           marked > 0 ? QStringLiteral(", opening %1 marked").arg(marked) : QString());
  }
  if (placed.fields.contains(QStringLiteral("auto_end"))) {
    // Without an End on a wall started on another (mitcad#515).
    result.log += placed.fields.value(QStringLiteral("auto_end")).toBool() ? QStringLiteral("; length auto")
                                                                         : QStringLiteral("; length typed");
  }
  if (!autoEnd.isEmpty()) {
    result.log += QStringLiteral("; %1").arg(autoEnd); // mitcad#536
  }
  if (!spliced.logged.isEmpty()) {
    result.log += QStringLiteral("; spliced %1").arg(spliced.logged); // mitcad#536
  }
  if (!result.error.isEmpty()) {
    // A refused preview's inspection logs only its reason: what it still
    // names, for UI tests (mitcad#536).
    qInfo().noquote() << QStringLiteral("Frame preview refused: %1; reason: %2")
                             .arg(result.log, logname::text(result.error));
  }
  if (fastened) {
    result.log += QStringLiteral("; fastener %1").arg(fastening); // mitcad#497
  }
  return result;
}

// Log measured geometry after the model has placed it, so UI acceptance
// checks seating rather than the requested metadata or preview alone: of
// the parts as refreshDesign read them last. For UI tests only, as the
// joints below (MITCAD_LOG_VOLUMES, mitcad#6088).
void logTimberSeating(const Shared& shared) {
  if (!volumesLogged()) {
    return;
  }
  for (const BuildPart& placed : shared.designParts()) {
    const QJsonObject& part = placed.raw;
    const QJsonObject seat = part.value(QStringLiteral("seating")).toObject();
    if (seat.isEmpty()) {
      continue;
    }
    const double distance = seat.value(QStringLiteral("head_top_distance")).toDouble();
    qInfo().noquote() << QStringLiteral("Timber fastener %1: head top %2 mm from entry face")
                             .arg(str(part, "component"))
                             .arg(std::abs(distance) <= 1e-6 ? 0.0 : distance, 0, 'g', 12);
    // Its shaft through its junction's members (mitcad#521: none beside
    // them).
    if (seat.contains(QStringLiteral("members"))) {
      qInfo().noquote() << QStringLiteral("Fastener shaft %1 through %2 of %3 junction member(s)")
                               .arg(str(part, "component"))
                               .arg(seat.value(QStringLiteral("members")).toInt())
                               .arg(seat.value(QStringLiteral("of")).toInt());
    }
  }
}

// For UI tests (mitcad#522): how many joints each component holds, the
// BUILD host's first (a frame's own component holds its members' joints,
// the host only those between frames). Its query runs for them only
// (MITCAD_LOG_VOLUMES, mitcad#6088).
void logJointsByComponent(const CommandContext& context) {
  if (!volumesLogged()) {
    return;
  }
  const build::Host host = build::buildHost(context);
  QMap<QString, int> counts;
  try {
    const QJsonArray joints =
        context.queryObject({{QStringLiteral("query"), QStringLiteral("joints")}}).value(QStringLiteral("joints")).toArray();
    for (const QJsonValue& value : joints) {
      counts[str(value.toObject(), "component")] += 1;
    }
  } catch (const std::exception&) {
    return;
  }
  const QHash<QString, QString> names = build::componentNames(cmd::componentsOf(context));
  QStringList parts{QStringLiteral("%1 %2").arg(host.name).arg(counts.value(host.component))};
  for (auto it = counts.cbegin(); it != counts.cend(); ++it) {
    if (it.key() != host.component) {
      parts << QStringLiteral("%1 %2").arg(names.value(it.key(), it.key())).arg(it.value());
    }
  }
  qInfo().noquote() << QStringLiteral("Joints by component: %1").arg(parts.join(QStringLiteral(", ")));
}

// Places the frame Wall or Floor / Roof shows.
bool applyFrame(Shared& shared, DocumentHost& host, CommandState& state, const CommandContext& context,
                const Part& part) {
  const FramePlacement placed = framePlacement(shared, state, context, part);
  if (!placed.problem.isEmpty()) {
    host.showStatus(placed.problem, NoticeLevel::Error);
    return false;
  }
  QJsonObject command = placed.fields;
  command.insert(QStringLiteral("cmd"), QStringLiteral("build_frame"));
  QJsonObject result;
  QElapsedTimer clock;
  clock.start();
  if (!host.runModelCommand(command, &result)) {
    return false;
  }
  const qint64 placedMs = clock.restart();
  qInfo().noquote() << QStringLiteral("Placed frame %1 (%2, lead %3): %4 member(s), %5 junction(s) fastened")
                           .arg(str(result, "name"), str(result, "kind"), str(result, "frame"))
                           .arg(result.value(QStringLiteral("count")).toInt())
                           .arg(result.value(QStringLiteral("fasteners")).toInt());
  const QString joined = junctionText(result.value(QStringLiteral("junction")), str(result, "name"));
  if (!joined.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Frame junction: %1").arg(joined);
  }
  for (const QJsonValue& warning : result.value(QStringLiteral("warnings")).toArray()) {
    qInfo().noquote() << QStringLiteral("Frame warning: %1").arg(logname::text(warning.toString()));
  }
  // Its plates made of pieces over studs (mitcad#536).
  const build::FrameText spliced = build::frameSplices(result.value(QStringLiteral("splices")).toArray());
  if (!spliced.logged.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Frame spliced: %1").arg(spliced.logged);
  }
  // Its own component in the host (mitcad#522).
  const QString component = str(result, "frame_component");
  if (!component.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Frame component %1 (%2) in %3")
                             .arg(cmd::componentName(component, context), component, build::buildHost(context).name);
  }
  clock.restart();
  shared.refreshDesign(context);
  const qint64 readMs = clock.restart();
  logJointsByComponent(context);
  logTimberSeating(shared);
  // Where the wait after Place goes (mitcad#6088).
  qDebug().noquote() << QStringLiteral("Frame placing: the command and the window's refresh %1 ms, the design read "
                                       "again %2 ms, the UI tests' log lines %3 ms")
                            .arg(placedMs)
                            .arg(readMs)
                            .arg(clock.elapsed());
  // The next one waits for a click (mitcad#513).
  state.setChecked(kPlacedOne, true);
  state.setItems(kStart, {});
  state.setItems(kEndPoint, {});
  state.setObject(kStart + QStringLiteral("_pick"), {});
  state.setObject(kEndPoint + QStringLiteral("_pick"), {});
  state.setItems(kFrameWalls, {});
  // The next wall: where along a wall by its click, its length Auto again
  // (mitcad#514, mitcad#515).
  state.setChecked(kFrameOffsetTyped, false);
  state.setChoice(kFrameLengthMode, kAuto);
  return true;
}

// A Start click on another wall (mitcad#514): From and Offset filled from
// where the model puts the new wall (snapped flush with an end, centred,
// else from the nearer end), left to the click until typed.
void fillFrameStart(const Shared& shared, CommandState& state, const CommandContext& context) {
  state.setChecked(kFrameOffsetTyped, false);
  Part part;
  // On a wall frame (mitcad#514) or another body's face (mitcad#524).
  const bool onStart = wallClicked(shared, state, kStart) || faceClicked(shared, state);
  if (frameKindOf(state) != kWall || !onStart || !chosenPart(shared, state, part)) {
    return;
  }
  const FramePlacement placed = framePlacement(shared, state, context, part);
  if (!placed.problem.isEmpty()) {
    return;
  }
  const FramePreview preview = previewFrame(placed.fields, QString(), context);
  const QJsonObject junction = preview.answer.value(QStringLiteral("junction")).toObject();
  const QJsonValue offset = junction.value(QStringLiteral("offset"));
  if (str(junction, "from").isEmpty() || !offset.isDouble()) {
    qInfo().noquote() << QStringLiteral("BUILD frame start click: %1")
                             .arg(preview.error.isEmpty() ? str(junction, "kind") : logname::text(preview.error));
    return;
  }
  state.setChoice(kFrameFrom, str(junction, "from"));
  state.setText(kFrameOffset, cmd::lengthText(std::round(offset.toDouble() * 100.0) / 100.0, context));
  state.setValue(kFrameOffset, kNaN);
  qInfo().noquote() << QStringLiteral("BUILD frame start click: From %1, Offset %2 (%3)")
                           .arg(cmd::label(kFroms, str(junction, "from")), state.text(kFrameOffset),
                                str(junction, "kind"));
}

// The wall frame a timber member is in (its lead), else empty (also for
// its fasteners): Floor / Roof's Walls and the view's context menu
// (mitcad#520). A definition without a kind is a wall's.
QString wallLeadOf(const QVector<BuildPart>& parts, const std::optional<BuildPart>& member) {
  const QString lead = member && member->isTimber() ? frameLeadOf(*member) : QString();
  if (lead.isEmpty()) {
    return {};
  }
  for (const BuildPart& part : parts) {
    if (part.component == lead) {
      const QString kind = str(frameDefinition(part), "kind");
      return kind.isEmpty() || kind == kWall ? lead : QString();
    }
  }
  return {};
}

// Start and End of a wall or a floor (mitcad#479): a click each; Start on
// another wall fills From and Offset (mitcad#514).
InputDef frameStartInput(const SharedPtr& shared, const QString& tooltip,
                         const std::function<bool(const CommandState&)>& shown) {
  InputDef input = selectionInput(kStart, QObject::tr("Start"),
                                  SelectKind::Face | SelectKind::Plane | SelectKind::Point | SelectKind::Vertex, 0, 1)
                       .withOnPick([shared](const SelectionItem& item, CommandState& state,
                                            const CommandContext& context) {
                         build::recordPick(kStart, item, state, context);
                         fillFrameStart(*shared, state, context);
                       },
                                   false)
                       .withTooltip(tooltip);
  if (shown) {
    input.withVisible(shown);
  }
  return input;
}

InputDef frameEndInput(const QString& tooltip, const std::function<bool(const CommandState&)>& shown) {
  InputDef input = selectionInput(kEndPoint, QObject::tr("End"),
                                  SelectKind::Face | SelectKind::Plane | SelectKind::Point | SelectKind::Vertex, 0, 1)
                       .withOnPick([](const SelectionItem& item, CommandState& state, const CommandContext& context) {
                         build::recordPick(kEndPoint, item, state, context);
                       },
                                   false)
                       .withShiftClickApplies()
                       .withTooltip(tooltip);
  if (shown) {
    input.withVisible(shown);
  }
  return input;
}

// The fastener chosen, its size and count, remembered for the TIMBER
// group's next starts (mitcad#497, shared by its tools).
void rememberFastener(Shared& shared, const CommandState& state) {
  shared.timber.fastener = state.choice(kWoodFastener);
  shared.timber.fastenerSize = state.choice(kWoodSize).isEmpty() ? kWoodAuto : state.choice(kWoodSize);
  shared.timber.fastenerCount = QString::number(woodCount(state));
}

// What Wall and Floor / Roof start with: the part (startPicker), whether
// they are fastened and with what (the fastener shared, the switch each
// tool's own), logged; a pinned part picker follows.
void startFrameTool(Shared& shared, const QString& command, bool fastened, CommandState& state,
                    const CommandContext& context) {
  startPicker(shared, kTimberRole, state, context);
  state.setChecked(kFrameFasteners, fastened);
  state.setText(kWoodCount, shared.timber.fastenerCount);
  state.setValue(kWoodCount, kNaN);
  startFasteners(shared, state, context);
  qInfo().noquote() << QStringLiteral("BUILD %1 adds to %2; fasteners %3; %4")
                           .arg(command.mid(6), build::buildHost(context).name,
                                fastened ? QStringLiteral("on") : QStringLiteral("off"), woodText(shared, state));
  if (PartPicker* picker = pinnedPicker(shared)) {
    picker->ask(roleRequest(shared, kTimberRole, state, command));
  }
}

// Fasteners and, under it while it is on, Fastener, Size and Count
// (mitcad#497).
QVector<InputDef> frameFastenerInputs(const SharedPtr& shared, const QString& command, const QString& tooltip) {
  QVector<InputDef> inputs{checkInput(kFrameFasteners, QObject::tr("Fasteners"), true).withTooltip(tooltip)};
  inputs += woodInputs(shared, command, [](const CommandState& state) { return state.checked(kFrameFasteners); });
  return inputs;
}

// --- Wall (mitcad#520; app/COMMANDS.md, "Timber", Wall)

CommandDef wallCommand(const SharedPtr& shared, DocumentHost& host) {
  CommandDef def;
  def.id = kWallCommand;
  def.name = QObject::tr("Wall");
  def.icon = QStringLiteral("build-wall");
  def.tooltip = QObject::tr("Places a timber wall frame: plates, studs and the framing of its openings");
  def.keywords = {QStringLiteral("frame"),  QStringLiteral("stud"),   QStringLiteral("plate"),
                  QStringLiteral("header"), QStringLiteral("window"), QStringLiteral("door"),
                  QStringLiteral("timber"), QStringLiteral("wood"),   QStringLiteral("build")};
  def.okLabel = QObject::tr("Place");
  def.repeats = true;
  // Repeat keeps the offset along the wall typed only when it was typed at
  // the OK (mitcad#1845): one a click filled is filled by the next click.
  def.repeatState = {kFrameOffsetTyped};
  // Without an End clicked; started on another wall (mitcad#514, mitcad#515).
  const auto noEnd = [](const CommandState& state) { return state.items(kEndPoint).isEmpty(); };
  // Or on another body's face (mitcad#524): the same From, Offset and Length.
  const auto onWall = [shared](const CommandState& state) {
    return wallClicked(*shared, state, kStart).has_value() || faceClicked(*shared, state).has_value();
  };
  const auto onFace = [shared](const CommandState& state) { return faceClicked(*shared, state).has_value(); };
  def.inputs = pickerInputs(shared, kTimberRole, def.id);
  def.inputs.append(frameStartInput(
      shared, QObject::tr("Where the wall's center line starts: a plane, a face or another wall's member"), {}));
  def.inputs.append(
      //: %1 a modifier's name: "(Shift+click places)".
      frameEndInput(QObject::tr("Where the wall's center line ends, level with its start (%1+click places)")
                        .arg(shiftKey()),
                    {}));
  def.inputs.append(choiceInput(kFrameLengthMode, QObject::tr("Length"), kFrameLengthModes, kAuto)
                        .withVisible([onWall, noEnd](const CommandState& state) { return onWall(state) && noEnd(state); })
                        .withOnChange([](CommandState& state, const CommandContext&) {
                          qInfo().noquote() << QStringLiteral("BUILD frame length: %1")
                                                   .arg(cmd::label(kFrameLengthModes, state.choice(kFrameLengthMode)));
                        })
                        .withTooltip(QObject::tr("Without an end clicked: to the wall its run meets, or else Length; "
                                                 "or always Length as typed")));
  def.inputs.append(valueInput(kFrameLength, QObject::tr("Length"), ValueKind::Length, defaultFrameLength(kWall))
                        .withVisible(noEnd)
                        .withOnChange([](CommandState& state, const CommandContext&) {
                          // Typing a length detaches it from the wall the run
                          // meets (mitcad#515).
                          if (state.choice(kFrameLengthMode) != kTyped) {
                            state.setChoice(kFrameLengthMode, kTyped);
                            qInfo().noquote() << QStringLiteral("BUILD frame length typed: Typed length");
                          }
                        })
                        .withTooltip(QObject::tr("Without an end clicked: how far it runs from its start along "
                                                 "Direction, or square to a wall clicked")));
  // A wall started on another wall's side runs square to it (mitcad#493).
  def.inputs.append(choiceInput(kFrameAlong, QObject::tr("Direction"), kFrameAlongs, QStringLiteral("x"))
                        .withVisible([onWall, noEnd](const CommandState& state) { return noEnd(state) && !onWall(state); })
                        .withTooltip(QObject::tr("Without an end clicked: the way the wall runs from its start")));
  // Where along the wall clicked (mitcad#514): the click fills both; typed,
  // they move the wall.
  def.inputs.append(choiceInput(kFrameFrom, QObject::tr("From"), kFroms, QStringLiteral("a"))
                        .withVisible(onWall)
                        .withOnChange([](CommandState& state, const CommandContext&) {
                          state.setChecked(kFrameOffsetTyped, true);
                          qInfo().noquote() << QStringLiteral("BUILD frame From %1, Offset %2: typed")
                                                   .arg(cmd::label(kFroms, frameFromOf(state)), state.text(kFrameOffset));
                        })
                        .withTooltip(QObject::tr("What the offset along the wall clicked is measured from")));
  def.inputs.append(valueInput(kFrameOffset, QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
                        .withVisible(onWall)
                        .withOnChange([](CommandState& state, const CommandContext&) {
                          if (!state.checked(kFrameOffsetTyped)) {
                            state.setChecked(kFrameOffsetTyped, true);
                            qInfo().noquote() << QStringLiteral("BUILD frame offset typed: from %1")
                                                     .arg(cmd::label(kFroms, frameFromOf(state)));
                          }
                        })
                        .withTooltip(QObject::tr("From the end named to the wall's near face, 0 flush; from the "
                                                 "middle to its center")));
  def.inputs.append(valueInput(kFrameHeight, QObject::tr("Height"), ValueKind::Length, QStringLiteral("2400 mm"))
                        .withTooltip(QObject::tr("From the underside of the bottom plate to the top of the top plate")));
  def.inputs.append(valueInput(kFrameSpacing, QObject::tr("Spacing"), ValueKind::Length, defaultFrameSpacing(kWall))
                        .withTooltip(QObject::tr("The studs' center distance, from the start")));
  def.inputs.append(choiceInput(kFrameTop, QObject::tr("Top Plates"), kFrameTops, QStringLiteral("1"))
                        .withTooltip(QObject::tr("One or two top plates")));
  // Butting square, the lapped L corner of mitcad#493 (mitcad#510), or in
  // line beyond an end face (mitcad#524): icon buttons, Lapped plates not
  // offered on another body's face (nothing to lap).
  def.inputs.append(choiceInput(kFrameCorner, QObject::tr("Corner"), kFrameCorners, kButt)
                        .withChoiceIcons(kFrameCornerIcons)
                        .withChoiceOffered([onFace](const CommandState& state, const QString& value) {
                          return value != kLapped || !onFace(state);
                        })
                        .withTooltip(QObject::tr("How the wall meets what it starts or ends on: Butt, Lapped plates or "
                                                 "Straight")));
  // Openings: a tile that opens the Openings window (mitcad#519).
  def.inputs += openingsInputs(shared, def.id, {}, [](const CommandState&) { return false; });
  def.inputs += frameFastenerInputs(shared, def.id, QObject::tr("The fastener below at each junction of the wall's members"));
  def.init = [shared](CommandState& state, const CommandContext& context) {
    const Shared::TimberMemory& memory = shared->timber;
    startFrameTool(*shared, kWallCommand, memory.wallFasteners, state, context);
    // The Corner chosen last (mitcad#510).
    state.setChoice(kFrameCorner, memory.wallCorner);
    // A member's face selected before Wall (the view's context menu, BUILD
    // > Wall, mitcad#520) is where it starts, as a click there.
    const Selection start = state.items(kStart);
    if (start.size() == 1) {
      build::recordPick(kStart, start.first(), state, context);
      fillFrameStart(*shared, state, context);
    }
  };
  def.ended = frameEnded(shared, def.id);
  def.previewMarkers = markersOf; // the openings (mitcad#519)
  def.inspect = [shared](const CommandState& state, const CommandContext& context) {
    return inspectFrame(shared, state, context);
  };
  def.apply = [shared, &host](CommandState& state, const CommandContext& context) {
    Part part;
    if (!chosenPart(*shared, state, part)) {
      host.showStatus(noPartsText(*shared, kTimberRole), NoticeLevel::Error);
      return false;
    }
    // What the next start takes: the Fasteners switch, the Corner and the
    // fastener (mitcad#497, mitcad#510).
    shared->timber.wallFasteners = state.checked(kFrameFasteners);
    shared->timber.wallCorner = frameCornerOf(state);
    if (state.checked(kFrameFasteners)) {
      rememberFastener(*shared, state);
    }
    return applyFrame(*shared, host, state, context, part);
  };
  return def;
}

// --- Floor / Roof (mitcad#520; app/COMMANDS.md, "Timber", Floor / Roof)

CommandDef floorRoofCommand(const SharedPtr& shared, DocumentHost& host) {
  CommandDef def;
  def.id = kFloorRoofCommand;
  def.name = QObject::tr("Floor / Roof");
  def.icon = QStringLiteral("build-floor-roof");
  def.tooltip = QObject::tr("Places a timber floor or ceiling frame, or a roof on two wall frames");
  def.keywords = {QStringLiteral("floor"),  QStringLiteral("ceiling"), QStringLiteral("joist"),
                  QStringLiteral("roof"),   QStringLiteral("rafter"),  QStringLiteral("gable"),
                  QStringLiteral("frame"),  QStringLiteral("timber"),  QStringLiteral("build")};
  def.okLabel = QObject::tr("Place");
  def.repeats = true;
  // The view's context menu (mitcad#494, mitcad#520) offers it on wall
  // frames' members, for the roof on them: first when the selection names
  // two walls.
  const auto walls = [&host](const Selection& selection) {
    const QVector<BuildPart> parts = build::buildParts(host.model());
    QStringList leads;
    for (const SelectionItem& item : selection) {
      const QString lead = wallLeadOf(parts, build::partOf(item, host.model()));
      if (lead.isEmpty()) {
        return QStringList();
      }
      if (!leads.contains(lead)) {
        leads << lead;
      }
    }
    return leads;
  };
  def.offeredFor = [walls](const Selection& selection) { return !walls(selection).isEmpty(); };
  def.completes = [walls](const Selection& selection) { return walls(selection).size() == 2; };
  const auto kindIs = [](const QString& kind) {
    return [kind](const CommandState& state) { return frameKindOf(state) == kind; };
  };
  const auto floorNoEnd = [](const CommandState& state) {
    return frameKindOf(state) == kFloor && state.items(kEndPoint).isEmpty();
  };
  def.inputs = pickerInputs(shared, kTimberRole, def.id);
  def.inputs.append(choiceInput(kFrameKind, QObject::tr("Kind"), kFloorRoofKinds, kFloor)
                        .withChoiceIcons(kFloorRoofIcons)
                        .withChoiceListNames(kFloorRoofNames)
                        .withOnChange([shared](CommandState& state, const CommandContext& context) {
                          // The spacing follows the kind while it is the
                          // other kind's default: joists at 400, rafters at
                          // 600.
                          const QString kind = frameKindOf(state);
                          const QString spacing = state.text(kFrameSpacing).trimmed();
                          if (spacing.isEmpty() || spacing == shownDefault(defaultFrameSpacing(kRoof), context) ||
                              spacing == shownDefault(defaultFrameSpacing(kFloor), context)) {
                            state.setText(kFrameSpacing, shownDefault(defaultFrameSpacing(kind), context));
                            state.setValue(kFrameSpacing, kNaN);
                          }
                          shared->timber.floorRoofKind = kind;
                        })
                        .withTooltip(QObject::tr("A floor or ceiling, or a roof on two wall frames")));
  // The roof's walls first: the selection input the view's context menu
  // gives wall members to (mitcad#520).
  def.inputs.append(memberInput(kFrameWalls, QObject::tr("Walls"), 0, 2)
                        .withVisible(kindIs(kRoof))
                        .withTooltip(QObject::tr("A member of each of the two wall frames the roof stands on")));
  def.inputs.append(frameStartInput(shared, QObject::tr("A corner of the floor: a plane, a face or a point"),
                                    kindIs(kFloor)));
  //: %1 a modifier's name: "(Shift+click places)".
  def.inputs.append(frameEndInput(QObject::tr("The opposite corner, level with the first (%1+click places)").arg(shiftKey()),
                                  kindIs(kFloor)));
  def.inputs.append(valueInput(kFrameLength, QObject::tr("Length"), ValueKind::Length, defaultFrameLength(kFloor))
                        .withVisible(floorNoEnd)
                        .withTooltip(QObject::tr("Without an end clicked: the floor's size along Direction")));
  def.inputs.append(valueInput(kFrameWidth, QObject::tr("Width"), ValueKind::Length, QStringLiteral("3000 mm"))
                        .withVisible(floorNoEnd)
                        .withTooltip(QObject::tr("Without an end clicked: the floor's size to the left of Direction")));
  def.inputs.append(choiceInput(kFrameAlong, QObject::tr("Direction"), kFrameAlongs, QStringLiteral("x"))
                        .withVisible(floorNoEnd)
                        .withTooltip(QObject::tr("Without an end clicked: the way the floor's length runs")));
  def.inputs.append(valueInput(kFrameSpacing, QObject::tr("Spacing"), ValueKind::Length, defaultFrameSpacing(kFloor))
                        .withTooltip(QObject::tr("The joists' or rafters' center distance, from the start")));
  // A floor's Openings: the tile that opens the Openings window
  // (mitcad#519).
  def.inputs += openingsInputs(shared, def.id, kindIs(kFloor), kindIs(kFloor));
  def.inputs.append(checkInput(kFrameBlocking, QObject::tr("Blocking"), false)
                        .withVisible(kindIs(kFloor))
                        .withTooltip(QObject::tr("A row of blocking between the joists, halfway along them")));
  def.inputs.append(choiceInput(kFrameRoof, QObject::tr("Roof"), kFrameRoofs, QStringLiteral("gable"))
                        .withVisible(kindIs(kRoof))
                        .withTooltip(QObject::tr("Two slopes meeting at a ridge, or one slope")));
  def.inputs.append(checkInput(kFramePitchAuto, QObject::tr("Pitch from Walls"), true)
                        .withVisible([](const CommandState& state) {
                          return frameKindOf(state) == kRoof && state.choice(kFrameRoof) == QStringLiteral("mono");
                        })
                        .withTooltip(QObject::tr("A mono-pitch roof's pitch from the walls' heights")));
  def.inputs.append(valueInput(kFramePitch, QObject::tr("Pitch", "a roof's slope"), ValueKind::Angle, QStringLiteral("30 deg"))
                        .withVisible([](const CommandState& state) {
                          return frameKindOf(state) == kRoof &&
                                 (state.choice(kFrameRoof) != QStringLiteral("mono") || !state.checked(kFramePitchAuto));
                        })
                        .withTooltip(QObject::tr("The roof's slope")));
  def.inputs.append(valueInput(kFrameOverhang, QObject::tr("Overhang"), ValueKind::Length, QStringLiteral("300 mm"))
                        .withVisible(kindIs(kRoof))
                        .withTooltip(QObject::tr("How far the rafters run beyond the walls' outer faces")));
  def.inputs += frameFastenerInputs(shared, def.id,
                                    QObject::tr("The fastener below at each junction of the frame's members"));
  def.init = [shared](CommandState& state, const CommandContext& context) {
    const Shared::TimberMemory& memory = shared->timber;
    startFrameTool(*shared, kFloorRoofCommand, memory.floorRoofFasteners, state, context);
    // What was selected before: a member of each of two walls is a roof's
    // (the view's context menu, mitcad#520); anything else is the floor's
    // start. Else the kind used last.
    const Selection picked = state.items(kFrameWalls);
    QString kind = memory.floorRoofKind == kRoof ? kRoof : kFloor;
    if (!picked.isEmpty()) {
      const QVector<BuildPart> parts = shared->designParts();
      const bool onWalls = std::all_of(picked.begin(), picked.end(), [&](const SelectionItem& item) {
        return !wallLeadOf(parts, shared->partAt(item.occurrence)).isEmpty();
      });
      kind = onWalls ? kRoof : kFloor;
      if (!onWalls) {
        state.setItems(kFrameWalls, {});
        if (state.items(kStart).isEmpty() && picked.first().kind == SelectKind::Face) {
          state.setItems(kStart, {picked.first()});
        }
      }
    }
    state.setChoice(kFrameKind, kind);
    state.setText(kFrameSpacing, shownDefault(defaultFrameSpacing(kind), context));
    state.setValue(kFrameSpacing, kNaN);
    qInfo().noquote() << QStringLiteral("BUILD floor_roof kind %1%2")
                             .arg(kind, picked.isEmpty() ? QString()
                                                         : QStringLiteral(", %1 item(s) selected before").arg(picked.size()));
  };
  def.ended = frameEnded(shared, def.id);
  def.previewMarkers = markersOf; // the openings (mitcad#519)
  def.inspect = [shared](const CommandState& state, const CommandContext& context) {
    return inspectFrame(shared, state, context);
  };
  def.apply = [shared, &host](CommandState& state, const CommandContext& context) {
    Part part;
    if (!chosenPart(*shared, state, part)) {
      host.showStatus(noPartsText(*shared, kTimberRole), NoticeLevel::Error);
      return false;
    }
    shared->timber.floorRoofKind = frameKindOf(state);
    shared->timber.floorRoofFasteners = state.checked(kFrameFasteners);
    if (state.checked(kFrameFasteners)) {
      rememberFastener(*shared, state);
    }
    return applyFrame(*shared, host, state, context, part);
  };
  return def;
}

// --- Timber: loose members (mitcad#478, mitcad#520)

CommandDef timberCommand(const SharedPtr& shared, DocumentHost& host) {
  const QString role = kTimberRole;
  CommandDef def;
  def.id = kTimberCommand;
  def.name = QObject::tr("Timber");
  def.icon = QStringLiteral("build-timber");
  def.tooltip = QObject::tr("Places loose timber: on a member, at a spacing, by two points or along an edge");
  def.keywords = {QStringLiteral("wood"),   QStringLiteral("lumber"), QStringLiteral("stud"),
                  QStringLiteral("joist"),  QStringLiteral("rafter"), QStringLiteral("deck"),
                  QStringLiteral("board"),  QStringLiteral("batten"), QStringLiteral("build")};
  def.okLabel = QObject::tr("Place");
  def.repeats = true;
  const auto how = [](const QString& wanted) {
    return [wanted](const CommandState& state) { return howOf(state) == wanted; };
  };
  const auto overFaces = [](const CommandState& state) {
    return howOf(state) == kSpacing && state.choice(kOver) == kOverFaces;
  };
  def.inputs = pickerInputs(shared, role, def.id);
  // On a member first and the default, Two points last (mitcad#485).
  def.inputs.append(choiceInput(kHow, QObject::tr("Mode"), kHows, kOnMember)
                        .withChoiceIcons(kHowIcons)
                        .withChoiceListNames(kHowNames)
                        .withOnChange([shared](CommandState& state, const CommandContext& context) {
                          shared->timberHow = howOf(state);
                          state.setObject(kHoverPick, {});
                          // A set's fastener (mitcad#497).
                          if (howOf(state) == kSpacing) {
                            startFasteners(*shared, state, context);
                          }
                        })
                        .withTooltip(QObject::tr("How the member is placed: on a member, at a spacing, by two "
                                                 "points or along an edge")));
  // Start and End of a member by two points.
  def.inputs.append(selectionInput(kStart, QObject::tr("Start"),
                                   SelectKind::Face | SelectKind::Plane | SelectKind::Point | SelectKind::Vertex, 0, 1)
                        .withVisible(how(kPoints))
                        .withOnPick([](const SelectionItem& item, CommandState& state, const CommandContext& context) {
                          build::recordPick(kStart, item, state, context);
                        },
                                    false)
                        .withTooltip(
                            QObject::tr("Where the member starts: a plane or a face it lies on, or another member")));
  def.inputs.append(selectionInput(kEndPoint, QObject::tr("End"),
                                   SelectKind::Face | SelectKind::Plane | SelectKind::Point | SelectKind::Vertex, 0, 1)
                        .withVisible(how(kPoints))
                        .withOnPick([](const SelectionItem& item, CommandState& state, const CommandContext& context) {
                          build::recordPick(kEndPoint, item, state, context);
                        },
                                    false)
                        .withShiftClickApplies()
                        //: %1 a modifier's name: "(Shift+click places)".
                        .withTooltip(QObject::tr("Where the member ends, moved onto the start's plane (%1+click places)")
                                         .arg(shiftKey())));
  // Along an edge (mitcad#1814): the edge, the face beside it (a face
  // clicked first goes to Face and offers its edge nearest to the click),
  // and the four offsets.
  def.inputs.append(selectionInput(kAlongEdge, QObject::tr("Edge"), SelectKind::Edge | SelectKind::Face, 0, 1)
                        .withVisible(how(kAlong))
                        .withOnPick([](const SelectionItem& item, CommandState& state, const CommandContext& context) {
                          if (item.kind == SelectKind::Face) {
                            state.setItems(kAlongEdge, {});
                            takeAlongFace(item, state, context);
                          } else {
                            build::recordPick(kAlongEdge, item, state, context);
                          }
                        },
                                    false)
                        .withTooltip(
                            QObject::tr("The straight edge the member runs along; a clicked face offers its nearest edge")));
  def.inputs.append(selectionInput(kAlongFace, QObject::tr("Face"), SelectKind::Face, 0, 1)
                        .withVisible(how(kAlong))
                        .withOnPick([](const SelectionItem& item, CommandState& state, const CommandContext& context) {
                          takeAlongFace(item, state, context);
                        },
                                    false)
                        .withTooltip(QObject::tr("The face the member lies on, beside the edge: it decides which side "
                                                 "of the edge the member is on")));
  def.inputs.append(valueInput(kAlongInset, QObject::tr("Inset"), ValueKind::Length, QStringLiteral("0 mm"))
                        .withVisible(how(kAlong))
                        .withTooltip(QObject::tr("Across the face, away from the edge: 0 is flush, negative out over "
                                                 "the edge")));
  def.inputs.append(valueInput(kAlongStart, QObject::tr("Start"), ValueKind::Length, QStringLiteral("0 mm"))
                        .withVisible(how(kAlong))
                        .withTooltip(QObject::tr("Along the edge at its start: positive shortens the member, negative "
                                                 "runs past the edge's end")));
  def.inputs.append(valueInput(kAlongEnd, QObject::tr("End"), ValueKind::Length, QStringLiteral("0 mm"))
                        .withVisible(how(kAlong))
                        .withTooltip(QObject::tr("Along the edge at its end: positive shortens the member, negative "
                                                 "runs past the edge's end")));
  def.inputs.append(valueInput(kAlongLift, QObject::tr("Lift"), ValueKind::Length, QStringLiteral("0 mm"))
                        .withVisible(how(kAlong))
                        .withTooltip(QObject::tr("Off the face along its normal: 0 rests on it")));
  def.inputs.append(choiceInput(kOver, QObject::tr("Spacing On"), kOvers, kBetween)
                        .withVisible(how(kSpacing))
                        .withTooltip(QObject::tr("Between two members, or over the faces the members lie on")));
  def.inputs.append(selectionInput(kFaces, QObject::tr("Supporting Faces"), SelectKind::Face, 0, 0)
                        .withVisible(overFaces)
                        .withTooltip(QObject::tr("The faces the row lies on, such as the joists' top faces")));
  // Profile's placement inputs (two points give the length, mitcad#485).
  for (InputDef& input : placementInputs(shared, role, true)) {
    def.inputs.append(onMemberOnly(std::move(input)));
  }
  // Flat or on edge: by two points, over faces, and on the ground
  // (mitcad#485); Tab steps it (one key) where Length's mode, before it, is
  // not shown.
  def.inputs.append(choiceInput(kLie, QObject::tr("Lie"), kLies, QStringLiteral("flat"))
                        .withVisible([shared, overFaces](const CommandState& state) {
                          return howOf(state) == kPoints || howOf(state) == kAlong || overFaces(state) ||
                                 (howOf(state) == kOnMember && against(*shared, kTimberRole, state) == Against::Ground);
                        })
                        .withTabCycle({QStringLiteral("flat"), QStringLiteral("edge")})
                        .withTooltip(QObject::tr("Flat: the thinner side across the plane it lies on; on edge: the "
                                                 "wider (Tab turns it)")));
  def.inputs.append(choiceInput(kSpacingMode, QObject::tr("Spacing"), kSpacingModes, kCentre)
                        .withVisible(how(kSpacing))
                        .withOnChange([](CommandState& state, const CommandContext& context) {
                          // The distance follows the mode while it is the other's default.
                          const bool gap = state.choice(kSpacingMode) == kGap;
                          const QString typed = state.text(kDistance).trimmed();
                          const QString centre = shownDefault(QStringLiteral("400 mm"), context);
                          const QString between = shownDefault(QStringLiteral("5 mm"), context);
                          if (typed.isEmpty() || typed == (gap ? centre : between)) {
                            state.setText(kDistance, gap ? between : centre);
                            state.setValue(kDistance, kNaN);
                          }
                        })
                        .withTooltip(QObject::tr("A center distance of studs, joists or rafters, or a gap between "
                                                 "boards of a deck, fence or cladding")));
  def.inputs.append(valueInput(kDistance, QObject::tr("Distance"), ValueKind::Length, QStringLiteral("400 mm"))
                        .withVisible(how(kSpacing))
                        .withTooltip(QObject::tr("The center distance, or the gap between boards")));
  def.inputs.append(choiceInput(kFit, QObject::tr("Last Board"), kFits, QStringLiteral("cut"))
                        .withVisible([](const CommandState& state) {
                          return howOf(state) == kSpacing && state.choice(kSpacingMode) == kGap;
                        })
                        .withTooltip(QObject::tr("Where whole boards do not fill the span: the last one cut, or the "
                                                 "gaps spread")));
  // A spacing set fastened to its hosts (mitcad#497), off by default.
  def.inputs.append(checkInput(kSetFasteners, QObject::tr("Fasteners"), false)
                        .withVisible(how(kSpacing))
                        .withOnChange([shared](CommandState& state, const CommandContext&) {
                          shared->timber.setFasteners = state.checked(kSetFasteners);
                        })
                        .withTooltip(QObject::tr("Each member fastened to the members it stands on, reaches or "
                                                 "crosses")));
  // The fastener, its size and count (mitcad#497): under the set's
  // Fasteners while it is on.
  def.inputs += woodInputs(shared, def.id, [](const CommandState& state) {
    return howOf(state) == kSpacing && state.checked(kSetFasteners);
  });
  def.init = [shared, role](CommandState& state, const CommandContext& context) {
    startPicker(*shared, role, state, context);
    // The profiles' sections for the snaps, when the design has them.
    if (shared->hasSlotProfiles()) {
      shared->catalog.refresh(QStringLiteral("profile"), context);
    }
    if (!shared->timberHow.isEmpty()) {
      state.setChoice(kHow, shared->timberHow);
    }
    // A set's fastener as chosen last (mitcad#497).
    const Shared::TimberMemory& memory = shared->timber;
    state.setChecked(kSetFasteners, memory.setFasteners);
    state.setText(kWoodCount, memory.fastenerCount);
    state.setValue(kWoodCount, kNaN);
    if (howOf(state) == kSpacing) {
      startFasteners(*shared, state, context);
      qInfo().noquote() << QStringLiteral("BUILD timber fasteners: set %1; %2")
                               .arg(state.checked(kSetFasteners) ? QStringLiteral("on") : QStringLiteral("off"),
                                    woodText(*shared, state));
    }
    // A typed length (Auto stays a choice), and what the tool remembers:
    // the length typed last (the first time the part's default), the
    // ground placement's direction and lie (mitcad#485).
    state.setChoice(QStringLiteral("length_mode"), kTyped);
    if (!memory.length.isEmpty()) {
      state.setText(QStringLiteral("length"), memory.length);
      state.setValue(QStringLiteral("length"), kNaN);
    }
    state.setChoice(QStringLiteral("axis"), memory.axis);
    state.setChoice(kLie, memory.lie);
    qInfo().noquote() << QStringLiteral("BUILD timber adds to %1, %2")
                             .arg(build::buildHost(context).name, howOf(state));
    qInfo().noquote() << QStringLiteral("BUILD timber starts: length %1 (%2), typed; along %3, %4")
                             .arg(state.text(QStringLiteral("length")),
                                  memory.length.isEmpty() ? QStringLiteral("the part's default")
                                                          : QStringLiteral("typed last"),
                                  memory.axis, memory.lie);
    if (PartPicker* picker = pinnedPicker(*shared)) {
      picker->ask(roleRequest(*shared, role, state, kTimberCommand));
    }
  };
  def.ended = pickerEnded(shared, def.id);
  def.inspect = [shared, role](const CommandState& state, const CommandContext& context) {
    if (howOf(state) == kOnMember) {
      return inspectPlacement(shared, role, state, context, true);
    }
    // Along an edge (mitcad#1814).
    if (howOf(state) == kAlong) {
      return inspectAlong(shared, state, context);
    }
    Inspection result =
        placesOnMember(state) ? inspectSetOnSide(shared, state, context) : inspectTimber(shared, state, context);
    // A set fastened to its hosts (mitcad#497).
    if (howOf(state) == kSpacing) {
      const QString with = state.checked(kSetFasteners) ? woodText(*shared, state) : QString();
      result.text += QStringLiteral("<br>") +
                     (with.isEmpty() ? QObject::tr("No fasteners")
                                     : QObject::tr("Fastened to its hosts: %1").arg(with).toHtmlEscaped());
      result.log += QStringLiteral("; fasteners %1").arg(with.isEmpty() ? QStringLiteral("no") : with);
    }
    return result;
  };
  def.previewMarkers = markersOf;
  // No mode's preview follows the mouse (mitcad#485, mitcad#489,
  // mitcad#508): Two points and a row over faces show nothing for it; on a
  // member and a set between two members only the face a click picks, the
  // preview staying where the click put it.
  def.hoverPreview = [shared, role](const SelectionItem& item, CommandState& state, const CommandContext&) {
    if (placesOnMember(state)) {
      hoverPickOnly(*shared, role, item, state);
    }
    return false;
  };
  def.apply = [shared, &host, role](CommandState& state, const CommandContext& context) {
    Part part;
    if (!chosenPart(*shared, state, part)) {
      host.showStatus(noPartsText(*shared, role), NoticeLevel::Error);
      return false;
    }
    // What the next start takes (mitcad#485): the length typed, the ground
    // placement's direction and lie.
    if (placesOnMember(state) && state.choice(QStringLiteral("length_mode")) == kTyped &&
        !state.text(QStringLiteral("length")).trimmed().isEmpty()) {
      shared->timber.length = state.text(QStringLiteral("length")).trimmed();
    }
    // A face's normal is the pick's, not a direction to keep (mitcad#2000).
    if (!state.choice(QStringLiteral("axis")).isEmpty() && state.choice(QStringLiteral("axis")) != kFaceNormal) {
      shared->timber.axis = state.choice(QStringLiteral("axis"));
    }
    if (!state.choice(kLie).isEmpty()) {
      shared->timber.lie = state.choice(kLie);
    }
    // A set's fasteners (mitcad#497): whether it is fastened, with what, in
    // which size and how many.
    if (howOf(state) == kSpacing) {
      shared->timber.setFasteners = state.checked(kSetFasteners);
      if (state.checked(kSetFasteners)) {
        rememberFastener(*shared, state);
      }
    }
    const auto fastenSet = [shared, &state](QJsonObject& fields) {
      if (!state.checked(kSetFasteners)) {
        return;
      }
      const std::optional<QJsonObject> fastener = woodFastenerRef(*shared, state);
      if (!fastener) {
        return;
      }
      QJsonObject spacing = fields.value(QStringLiteral("spacing")).toObject();
      spacing.insert(QStringLiteral("fastener"), *fastener);
      spacing.insert(QStringLiteral("fastener_count"), woodCount(state));
      fields.insert(QStringLiteral("spacing"), spacing);
    };
    if (placesOnMember(state)) {
      const Placement placed = placement(*shared, role, state, context, part, true);
      if (!placed.problem.isEmpty()) {
        host.showStatus(placed.problem, NoticeLevel::Error);
        return false;
      }
      QJsonObject fields = placed.fields;
      if (howOf(state) == kSpacing) {
        fields.insert(QStringLiteral("spacing"), spacingFields(state));
        fastenSet(fields);
      }
      return placeNow(*shared, host, role, part, fields, placed.lengthNote, state, context);
    }
    if (howOf(state) == kSpacing) {
      RowPlacement placed = rowPlacement(*shared, state, context, part);
      if (!placed.problem.isEmpty()) {
        host.showStatus(placed.problem, NoticeLevel::Error);
        return false;
      }
      fastenSet(placed.fields);
      if (!placeNow(*shared, host, role, part, placed.fields, QObject::tr("across the faces"), state, context)) {
        return false;
      }
      state.setItems(kFaces, {});
      return true;
    }
    // Along an edge (mitcad#1814): its length and end A as the model
    // previews them, logged with the placement; the edge and the face
    // picked again for the next one.
    if (howOf(state) == kAlong) {
      const AlongPlacement along = alongPlacement(state, context, part);
      if (!along.problem.isEmpty()) {
        host.showStatus(along.problem, NoticeLevel::Error);
        return false;
      }
      double length = kNaN;
      build::Frame frame;
      try {
        QJsonObject request = along.fields;
        request.insert(QStringLiteral("query"), QStringLiteral("build_preview"));
        const QJsonObject answer = context.queryObject(request);
        length = build::lengthOf(answer.value(QStringLiteral("length")));
        frame = build::frameOf(answer.value(QStringLiteral("frame")));
      } catch (const std::exception&) {
        // build_place says why.
      }
      const QString note = QStringLiteral("along an edge, %1 mm; end A at %2, %3, %4")
                               .arg(length, 0, 'f', 2)
                               .arg(frame.origin.X(), 0, 'f', 2)
                               .arg(frame.origin.Y(), 0, 'f', 2)
                               .arg(frame.origin.Z(), 0, 'f', 2);
      if (!placeNow(*shared, host, role, part, along.fields, note, state, context)) {
        return false;
      }
      state.setItems(kAlongEdge, {});
      state.setItems(kAlongFace, {});
      state.setObject(kAlongEdge + QStringLiteral("_pick"), {});
      state.setObject(kAlongFace + QStringLiteral("_pick"), {});
      return true;
    }
    // Two points: from the start to the end clicked.
    const PointsPlacement placed = pointsPlacement(*shared, state, context, part);
    if (!placed.problem.isEmpty()) {
      host.showStatus(placed.problem, NoticeLevel::Error);
      return false;
    }
    // Its length as the model places it: the points' distance less the ends
    // cut back to the members they are in (mitcad#509).
    double length = placed.start.Distance(placed.end);
    try {
      QJsonObject request = placed.fields;
      request.insert(QStringLiteral("query"), QStringLiteral("build_preview"));
      const double shown = build::lengthOf(context.queryObject(request).value(QStringLiteral("length")));
      if (std::isfinite(shown)) {
        length = shown;
      }
    } catch (const std::exception&) {
      // build_place says why.
    }
    const QString note = QObject::tr("by two points, %1 mm").arg(length, 0, 'f', 1);
    if (!placeNow(*shared, host, role, part, placed.fields, note, state, context)) {
      return false;
    }
    state.setItems(kStart, {});
    state.setItems(kEndPoint, {});
    state.setObject(kStart + QStringLiteral("_pick"), {});
    state.setObject(kEndPoint + QStringLiteral("_pick"), {});
    return true;
  };
  // A part's face selected before Timber (the view's context menu, BUILD >
  // Timber, mitcad#494) is where it goes, On a member, as a click there
  // places it; the selection would else wait in Start, hidden.
  std::function<void(const SelectionItem&, CommandState&, const CommandContext&)> pickAt;
  for (const InputDef& input : def.inputs) {
    if (input.id == kAt) {
      pickAt = input.onPick;
    }
  }
  def.init = [init = def.init, pickAt](CommandState& state, const CommandContext& context) {
    init(state, context);
    const Selection start = state.items(kStart);
    if (start.size() != 1 || start.first().kind != SelectKind::Face || !state.items(kAt).isEmpty() ||
        !build::partOf(start.first(), context)) {
      return;
    }
    state.setItems(kStart, {});
    state.setItems(kAt, start);
    state.setChoice(kHow, kOnMember);
    if (pickAt) {
      pickAt(start.first(), state, context);
    }
  };
  return def;
}

// --- A spacing set edited as one (mitcad#478)

// The lead of the set a picked member is in.
std::optional<BuildPart> setLeadOf(const Shared& shared, const CommandState& state) {
  const Selection& items = state.items(kPart);
  const std::optional<BuildPart> picked = items.isEmpty() ? std::nullopt : shared.partAt(items.first().occurrence);
  if (picked && !picked->spacing.isEmpty()) {
    return picked; // the lead itself
  }
  if (!picked || picked->set.isEmpty()) {
    return std::nullopt;
  }
  for (const BuildPart& part : shared.designParts()) {
    if (part.component == picked->set) {
      return part;
    }
  }
  return std::nullopt;
}

CommandDef spacingCommand(const SharedPtr& shared, DocumentHost& host, const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("build.spacing");
  def.name = QObject::tr("Spacing Set");
  def.icon = QStringLiteral("build-timber-spacing");
  def.tooltip = QObject::tr("Changes a spacing set's distance, count and members' size");
  def.keywords = {QStringLiteral("spacing"), QStringLiteral("joists"), QStringLiteral("studs"),
                  QStringLiteral("boards"), QStringLiteral("set"), QStringLiteral("build")};
  // The view's context menu offers it for members of a set only (mitcad#494).
  def.offeredFor = [&context](const Selection& selection) {
    return std::all_of(selection.begin(), selection.end(), [&context](const SelectionItem& item) {
      const std::optional<BuildPart> part = build::partOf(item, context);
      return part && (!part->set.isEmpty() || !part->spacing.isEmpty());
    });
  };
  const QString kSize = QStringLiteral("size");
  const QString kCount = QStringLiteral("count");
  def.inputs = {
      memberInput(kPart, QObject::tr("Member"), 1, 1)
          .withOnPick([shared, kSize, kCount](const SelectionItem&, CommandState& state, const CommandContext& model) {
            shared->refreshDesign(model);
            const std::optional<BuildPart> lead = setLeadOf(*shared, state);
            if (!lead) {
              return;
            }
            // The set's definition as the panel's values.
            const QJsonObject spacing =
                lead->spacing.value(QStringLiteral("definition")).toObject().value(QStringLiteral("spacing")).toObject();
            const QJsonObject definition = spacing.isEmpty() ? lead->spacing.value(QStringLiteral("definition")).toObject()
                                                             : spacing;
            const QString mode = str(definition, "mode").isEmpty() ? kCentre : str(definition, "mode");
            state.setChoice(kSpacingMode, mode);
            const QJsonValue distance = definition.value(QStringLiteral("distance"));
            if (!distance.isUndefined() && !distance.isNull()) {
              state.setText(kDistance, distance.isDouble() ? cmd::lengthText(distance.toDouble(), model) : distance.toString());
              state.setValue(kDistance, kNaN);
            }
            state.setChoice(kFit, str(definition, "fit").isEmpty() ? QStringLiteral("cut") : str(definition, "fit"));
            state.setText(kCount, QString::number(definition.value(QStringLiteral("count")).toInt(0)));
            state.setValue(kCount, kNaN);
            state.setChoice(kSize, lead->config);
          },
                      false)
          .withTooltip(QObject::tr("A member of the set")),
      choiceInput(kSpacingMode, QObject::tr("Spacing"), kSpacingModes, kCentre)
          .withTooltip(QObject::tr("A center distance for studs, joists or rafters, or a gap between deck, "
                                   "fence or cladding boards")),
      valueInput(kDistance, QObject::tr("Distance"), ValueKind::Length, QStringLiteral("400 mm"))
          .withTooltip(QObject::tr("The center distance, or the gap between boards")),
      choiceInput(kFit, QObject::tr("Last Board"), kFits, QStringLiteral("cut"))
          .withVisible([](const CommandState& state) { return state.choice(kSpacingMode) == kGap; })
          .withTooltip(QObject::tr("Where whole boards do not fill the span: the last one cut, or the gaps spread")),
      valueInput(kCount, QObject::tr("Count"), ValueKind::Unitless, QStringLiteral("0"))
          .withTooltip(QObject::tr("A fixed count, spread evenly over the span; 0: from the distance")),
      choiceInput(kSize, QObject::tr("Size"), {}, QString())
          .withChoices([shared](const CommandState& state) {
            // The rows of the set's source in the Timber picker's catalog.
            Choices sizes;
            const std::optional<BuildPart> lead = setLeadOf(*shared, state);
            if (!lead) {
              return sizes;
            }
            for (const Part& part : shared->catalog.parts(kTimberRole)) {
              if (part.source == lead->source && !part.config.isEmpty()) {
                sizes.append({part.config, part.lessCommon() ? QObject::tr("%1 (less common)").arg(part.config) : part.config});
              }
            }
            if (sizes.isEmpty() && !lead->config.isEmpty()) {
              sizes.append({lead->config, lead->config});
            }
            return sizes;
          })
          .withTooltip(QObject::tr("The members' size: every member of the set is made in it")),
  };
  def.enabled = [&context] {
    const QVector<BuildPart> parts = build::buildParts(context);
    return std::any_of(parts.begin(), parts.end(), [](const BuildPart& part) { return !part.set.isEmpty(); });
  };
  def.init = [shared](CommandState&, const CommandContext& model) {
    shared->refreshDesign(model);
    shared->catalog.refresh(kTimberRole, model);
  };
  def.inspect = [shared](const CommandState& state, const CommandContext&) {
    Inspection result;
    const std::optional<BuildPart> lead = setLeadOf(*shared, state);
    if (!lead) {
      result.error = QObject::tr("Pick a member of a spacing set.");
      return result;
    }
    const int count = lead->spacing.value(QStringLiteral("count")).toInt();
    result.text = QObject::tr("<b>%1</b><br>A set of %n member(s); %2", nullptr, count)
                      .arg(lead->shownName().toHtmlEscaped(), spacingText(state).toHtmlEscaped());
    result.log = QStringLiteral("set %1 of %2 member(s): %3").arg(lead->component).arg(count).arg(spacingText(state));
    return result;
  };
  def.apply = [shared, &host, kSize, kCount](CommandState& state, const CommandContext& model) {
    const std::optional<BuildPart> lead = setLeadOf(*shared, state);
    if (!lead) {
      host.showStatus(QObject::tr("Pick a member of a spacing set."), NoticeLevel::Error);
      return false;
    }
    QJsonObject spacing = spacingFields(state);
    const double count = state.value(kCount);
    spacing.insert(QStringLiteral("count"), std::isfinite(count) ? std::max(0, static_cast<int>(std::lround(count))) : 0);
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("build_edit")},
                        {QStringLiteral("component"), lead->component},
                        {QStringLiteral("spacing"), spacing}};
    if (!state.choice(kSize).isEmpty() && state.choice(kSize) != lead->config) {
      command.insert(QStringLiteral("config"), state.choice(kSize));
    }
    QJsonObject result;
    if (!host.runModelCommand(command, &result)) {
      return false;
    }
    qInfo().noquote() << QStringLiteral("Spacing set of %1: %2 member(s), %3")
                             .arg(lead->shownName())
                             .arg(result.value(QStringLiteral("count")).toInt())
                             .arg(spacingText(state));
    shared->refreshDesign(model);
    return true;
  };
  return def;
}

// --- A timber frame laid out again (mitcad#479)

// The lead of the frame a picked member is in.
std::optional<BuildPart> frameOfPick(const Shared& shared, const CommandState& state) {
  const Selection& items = state.items(kPart);
  const std::optional<BuildPart> picked = items.isEmpty() ? std::nullopt : shared.partAt(items.first().occurrence);
  const QString lead = picked ? frameLeadOf(*picked) : QString();
  if (lead.isEmpty()) {
    return std::nullopt;
  }
  for (const BuildPart& part : shared.designParts()) {
    if (part.component == lead) {
      return part;
    }
  }
  return std::nullopt;
}

// A definition's value as a value input shows it: an expression as it is,
// a number in mm (or radians, shown in degrees).
QString valueText(const QJsonValue& value, const QString& fallback, bool angle, const CommandContext& context) {
  if (value.isString()) {
    return value.toString();
  }
  if (value.isDouble()) {
    return angle ? QStringLiteral("%1 deg").arg(value.toDouble() * 180.0 / kPi, 0, 'g', 10)
                 : cmd::lengthText(value.toDouble(), context);
  }
  return fallback;
}

// A frame's outline is a rectangle (four points, square corners): its
// Length and Width can be changed.
bool isRectangle(const QJsonArray& outline) {
  if (outline.size() != 4) {
    return false;
  }
  QVector<gp_Pnt> p;
  for (const QJsonValue& value : outline) {
    p.append(pointFrom(value).value_or(gp_Pnt()));
  }
  for (int i = 0; i < 4; ++i) {
    const gp_Vec a(p[i], p[(i + 1) % 4]);
    const gp_Vec b(p[(i + 1) % 4], p[(i + 2) % 4]);
    if (a.Magnitude() < 1.0 || b.Magnitude() < 1.0 || std::abs(a.Normalized().Dot(b.Normalized())) > 1e-6) {
      return false;
    }
  }
  return true;
}

// The fields of build_edit's `frame` from the panel.
QJsonObject frameEditFields(const BuildPart& lead, const CommandState& state, QString& problem) {
  const QJsonObject definition = frameDefinition(lead);
  const QString kind = str(definition, "kind").isEmpty() ? kWall : str(definition, "kind");
  QJsonObject frame{{QStringLiteral("spacing"), expressionOr(state, kFrameSpacing, defaultFrameSpacing(kind))}};
  if (kind == kRoof) {
    frame.insert(QStringLiteral("pitch"), expressionOr(state, kFramePitch, QStringLiteral("30 deg")));
    frame.insert(QStringLiteral("overhang"), expressionOr(state, kFrameOverhang, QStringLiteral("300 mm")));
    return frame;
  }
  const QJsonArray openings = openingsOf(state.text(kFrameOpenings), kind == kFloor, problem);
  if (!problem.isEmpty()) {
    return {};
  }
  frame.insert(QStringLiteral("openings"), openings);
  if (kind == kWall) {
    frame.insert(QStringLiteral("length"), expressionOr(state, kFrameLength, defaultFrameLength(kind)));
    frame.insert(QStringLiteral("height"), expressionOr(state, kFrameHeight, QStringLiteral("2400 mm")));
    frame.insert(QStringLiteral("plates"),
                 QJsonObject{{QStringLiteral("top"), state.choice(kFrameTop) == QStringLiteral("2") ? 2 : 1}});
    frame.insert(QStringLiteral("corner"), frameCornerOf(state)); // mitcad#510
    frame.insert(QStringLiteral("load_bearing"), loadBearingOf(state)); // mitcad#519
    return frame;
  }
  frame.insert(QStringLiteral("blocking"), state.checked(kFrameBlocking) ? 1 : 0);
  const QJsonArray outline = definition.value(QStringLiteral("outline")).toArray();
  if (isRectangle(outline)) {
    const gp_Pnt p0 = pointFrom(outline[0]).value_or(gp_Pnt());
    const gp_Dir e0(gp_Vec(p0, pointFrom(outline[1]).value_or(gp_Pnt())));
    const gp_Dir e1(gp_Vec(pointFrom(outline[1]).value_or(gp_Pnt()), pointFrom(outline[2]).value_or(gp_Pnt())));
    const double length = millimetresOf(state, kFrameLength, 4000.0);
    const double width = millimetresOf(state, kFrameWidth, 3000.0);
    if (!(length > 1.0) || !(width > 1.0)) {
      problem = QObject::tr("A floor's length and width must be greater than zero.");
      return {};
    }
    frame.insert(QStringLiteral("outline"),
                 QJsonArray{build::pointJson(p0), build::pointJson(p0.Translated(gp_Vec(e0) * length)),
                            build::pointJson(p0.Translated(gp_Vec(e0) * length + gp_Vec(e1) * width)),
                            build::pointJson(p0.Translated(gp_Vec(e1) * width))});
  }
  return frame;
}

CommandDef frameCommand(const SharedPtr& shared, DocumentHost& host, const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("build.frame");
  def.name = QObject::tr("Timber Frame");
  def.icon = QStringLiteral("build-timber-frame");
  def.tooltip = QObject::tr("Changes a timber frame's length, height, spacing, openings and members' size");
  def.keywords = {QStringLiteral("frame"), QStringLiteral("wall"), QStringLiteral("floor"), QStringLiteral("roof"),
                  QStringLiteral("studs"), QStringLiteral("joists"), QStringLiteral("rafters"), QStringLiteral("build")};
  // Only a frame's member completes it; another is offered under More in
  // the view's context menu (mitcad#494).
  def.completes = [&context](const Selection& selection) {
    return std::all_of(selection.begin(), selection.end(), [&context](const SelectionItem& item) {
      const std::optional<BuildPart> part = build::partOf(item, context);
      return part && !frameLeadOf(*part).isEmpty();
    });
  };
  const QString kSize = QStringLiteral("size");
  const QString kRectangle = QStringLiteral("frame_rectangle");
  const auto kindIs = [](const QString& kind) {
    return [kind](const CommandState& state) { return state.choice(kFrameKind) == kind; };
  };
  def.inputs = {
      memberInput(kPart, QObject::tr("Member"), 1, 1)
          .withOnPick([shared, kSize, kRectangle](const SelectionItem&, CommandState& state, const CommandContext& model) {
            shared->refreshDesign(model);
            const std::optional<BuildPart> lead = frameOfPick(*shared, state);
            if (!lead) {
              state.setChoice(kFrameKind, QString());
              return;
            }
            // The frame's definition as the panel's values.
            const QJsonObject definition = frameDefinition(*lead);
            const QString kind = str(definition, "kind").isEmpty() ? kWall : str(definition, "kind");
            state.setChoice(kFrameKind, kind);
            const auto set = [&state](const QString& id, const QString& text) {
              state.setText(id, text);
              state.setValue(id, kNaN);
            };
            set(kFrameSpacing, valueText(definition.value(QStringLiteral("spacing")), defaultFrameSpacing(kind), false, model));
            set(kFrameOpenings, openingsText(definition.value(QStringLiteral("openings")).toArray()));
            if (kind == kWall) {
              const std::optional<gp_Pnt> start = pointFrom(definition.value(QStringLiteral("start")));
              const std::optional<gp_Pnt> end = pointFrom(definition.value(QStringLiteral("end")));
              if (start && end) {
                const double length = std::hypot(end->X() - start->X(), end->Y() - start->Y());
                set(kFrameLength, cmd::lengthText(length, model));
              }
              set(kFrameHeight, valueText(definition.value(QStringLiteral("height")), QStringLiteral("2400 mm"), false, model));
              const int top = definition.value(QStringLiteral("plates")).toObject().value(QStringLiteral("top")).toInt(1);
              state.setChoice(kFrameTop, QString::number(top));
              // Left out: lapped, as saved before mitcad#510.
              const QString corner = str(definition, "corner");
              state.setChoice(kFrameCorner, corner == kButt || corner == kStraight ? corner : kLapped);
              // Left out: load-bearing, as saved before mitcad#519.
              state.setChoice(kFrameBearing,
                              definition.value(QStringLiteral("load_bearing")).toBool(true) ? kLoadBearing : kPartition);
            } else if (kind == kFloor) {
              const QJsonArray outline = definition.value(QStringLiteral("outline")).toArray();
              const bool rectangle = isRectangle(outline);
              state.setChoice(kRectangle, rectangle ? QStringLiteral("yes") : QString());
              if (rectangle) {
                const gp_Pnt p0 = pointFrom(outline[0]).value_or(gp_Pnt());
                const gp_Pnt p1 = pointFrom(outline[1]).value_or(gp_Pnt());
                const gp_Pnt p2 = pointFrom(outline[2]).value_or(gp_Pnt());
                set(kFrameLength, cmd::lengthText(p0.Distance(p1), model));
                set(kFrameWidth, cmd::lengthText(p1.Distance(p2), model));
              }
              state.setChecked(kFrameBlocking, definition.value(QStringLiteral("blocking")).toInt() > 0);
            } else {
              set(kFramePitch, valueText(definition.value(QStringLiteral("pitch")), QStringLiteral("30 deg"), true, model));
              set(kFrameOverhang, valueText(definition.value(QStringLiteral("overhang")), QStringLiteral("300 mm"), false, model));
            }
            state.setChoice(kSize, lead->config);
          },
                      false)
          .withTooltip(QObject::tr("A member of the frame")),
      valueInput(kFrameLength, QObject::tr("Length"), ValueKind::Length, QStringLiteral("3600 mm"))
          .withVisible([kRectangle](const CommandState& state) {
            return state.choice(kFrameKind) == kWall ||
                   (state.choice(kFrameKind) == kFloor && !state.choice(kRectangle).isEmpty());
          })
          .withTooltip(QObject::tr("A wall's length from its start, which moves its end; a floor's first side")),
      valueInput(kFrameWidth, QObject::tr("Width"), ValueKind::Length, QStringLiteral("3000 mm"))
          .withVisible([kRectangle](const CommandState& state) {
            return state.choice(kFrameKind) == kFloor && !state.choice(kRectangle).isEmpty();
          })
          .withTooltip(QObject::tr("A rectangular floor's second side, square to its first")),
      valueInput(kFrameHeight, QObject::tr("Height"), ValueKind::Length, QStringLiteral("2400 mm"))
          .withVisible(kindIs(kWall))
          .withTooltip(QObject::tr("From the underside of the bottom plate to the top of the top plate")),
      valueInput(kFrameSpacing, QObject::tr("Spacing"), ValueKind::Length, QStringLiteral("600 mm"))
          .withVisible([](const CommandState& state) { return !state.choice(kFrameKind).isEmpty(); })
          .withTooltip(QObject::tr("The studs', joists' or rafters' center distance, from the start")),
      choiceInput(kFrameTop, QObject::tr("Top Plates"), kFrameTops, QStringLiteral("1"))
          .withVisible(kindIs(kWall))
          .withTooltip(QObject::tr("One top plate on the studs, or two, the second lying on the first")),
      choiceInput(kFrameCorner, QObject::tr("Corner"), kFrameCorners, kButt)
          .withChoiceIcons(kFrameCornerIcons)
          .withVisible(kindIs(kWall))
          .withTooltip(QObject::tr("How the wall meets the walls it joins: Butt, Lapped plates or Straight")),
      checkInput(kFrameBlocking, QObject::tr("Blocking"), false)
          .withVisible(kindIs(kFloor))
          .withTooltip(QObject::tr("A row of blocking between the joists, halfway along them")),
      valueInput(kFramePitch, QObject::tr("Pitch", "a roof's slope"), ValueKind::Angle, QStringLiteral("30 deg"))
          .withVisible(kindIs(kRoof))
          .withTooltip(QObject::tr("The roof's slope from the horizontal")),
      valueInput(kFrameOverhang, QObject::tr("Overhang"), ValueKind::Length, QStringLiteral("300 mm"))
          .withVisible(kindIs(kRoof))
          .withTooltip(QObject::tr("How far the rafters run beyond the walls' outer faces")),
      choiceInput(kSize, QObject::tr("Size"), {}, QString())
          .withChoices([shared](const CommandState& state) {
            // The rows of the members' source in the Timber picker's catalog.
            Choices sizes;
            const std::optional<BuildPart> lead = frameOfPick(*shared, state);
            if (!lead) {
              return sizes;
            }
            for (const Part& part : shared->catalog.parts(kTimberRole)) {
              if (part.source == lead->source && !part.config.isEmpty()) {
                sizes.append({part.config, part.lessCommon() ? QObject::tr("%1 (less common)").arg(part.config) : part.config});
              }
            }
            if (sizes.isEmpty() && !lead->config.isEmpty()) {
              sizes.append({lead->config, lead->config});
            }
            return sizes;
          })
          .withVisible([](const CommandState& state) { return !state.choice(kFrameKind).isEmpty(); })
          .withTooltip(QObject::tr("The size of the studs, joists or rafters")),
  };
  // A wall's or a floor's Openings, the tile that opens the Openings window
  // as Wall's and Floor / Roof's do (mitcad#519), before Blocking.
  {
    int at = def.inputIndex(kFrameBlocking);
    for (const InputDef& input :
         openingsInputs(shared, def.id,
                        [](const CommandState& state) {
                          return state.choice(kFrameKind) == kWall || state.choice(kFrameKind) == kFloor;
                        },
                        kindIs(kFloor))) {
      def.inputs.insert(at++, input);
    }
  }
  def.ended = frameEnded(shared, def.id);
  def.previewMarkers = markersOf;
  def.enabled = [&context] {
    const QVector<BuildPart> parts = build::buildParts(context);
    return std::any_of(parts.begin(), parts.end(), [](const BuildPart& part) { return !frameLeadOf(part).isEmpty(); });
  };
  def.init = [shared](CommandState&, const CommandContext& model) {
    shared->refreshDesign(model);
    shared->catalog.refresh(kTimberRole, model);
  };
  def.inspect = [shared](const CommandState& state, const CommandContext& model) {
    Inspection result;
    const std::optional<BuildPart> lead = frameOfPick(*shared, state);
    if (!lead) {
      result.error = QObject::tr("Pick a member of a timber frame.");
      return result;
    }
    const QString name = str(frameDefinition(*lead), "name");
    QString problem;
    const QJsonObject frame = frameEditFields(*lead, state, problem);
    if (!problem.isEmpty()) {
      result.error = problem;
      result.log = QStringLiteral("frame %1 waiting: %2").arg(name, logname::text(problem));
      return result;
    }
    const FramePreview preview = previewFrame(frame, lead->component, model);
    result.shape = preview.shape;
    const int count = preview.answer.value(QStringLiteral("count")).toInt();
    QStringList lines{QStringLiteral("<b>%1</b>").arg(name.toHtmlEscaped()),
                      QObject::tr("%n member(s): %1", nullptr, count).arg(preview.counts.shown).toHtmlEscaped()};
    // The openings by the wall's kind, marked in the view, and the sizes the
    // Openings window checks its rows against (mitcad#519).
    const QString kind = state.choice(kFrameKind);
    const int openings = static_cast<int>(frame.value(QStringLiteral("openings")).toArray().size());
    const QString openingText = openingsLine(openings, kind == kWall, loadBearingOf(state));
    if (!openingText.isEmpty()) {
      lines << openingText.toHtmlEscaped();
    }
    const int marked = state.choice(kFrameOpeningSelected).toInt();
    result.report = {{QStringLiteral("markers"), openingMarkers(preview.answer, marked)}};
    Shared::OpeningsSizes sizes;
    const Part* timber = nullptr;
    const QVector<Part> parts = shared->catalog.parts(kTimberRole);
    for (const Part& part : parts) {
      if (part.source == lead->source && (part.config == lead->config || timber == nullptr)) {
        timber = &part;
      }
    }
    if (kind == kWall) {
      sizes.wall.length = millimetresOf(state, kFrameLength, kNaN);
      sizes.wall.height = millimetresOf(state, kFrameHeight, 2400.0);
      sizes.wall.topPlates = state.choice(kFrameTop) == QStringLiteral("2") ? 2 : 1;
      if (timber != nullptr) {
        sizes.wall.studThick = std::min(timber->sectionWidth(), timber->sectionHeight());
        sizes.wall.studDepth = std::max(timber->sectionWidth(), timber->sectionHeight());
      }
      sizes.wall.loadBearing = loadBearingOf(state);
    } else if (kind == kFloor) {
      sizes.floorLength = millimetresOf(state, kFrameLength, kNaN);
      sizes.floorWidth = millimetresOf(state, kFrameWidth, kNaN);
    }
    shared->setOpeningsSizes(sizes);
    for (const QJsonValue& warning : preview.answer.value(QStringLiteral("warnings")).toArray()) {
      lines << QStringLiteral("<i>%1</i>").arg(mitcad::modelMessage(warning.toString()).toHtmlEscaped());
    }
    result.text = lines.join(QStringLiteral("<br>"));
    result.error = preview.error;
    result.log = QStringLiteral("frame %1 laid out again: %2 member(s) (%3)").arg(name).arg(count).arg(preview.counts.logged);
    if (openings > 0) {
      result.log += QStringLiteral("; openings %1%2%3")
                        .arg(openings)
                        .arg(kind != kWall          ? QString()
                             : loadBearingOf(state) ? QStringLiteral(", load-bearing")
                                                    : QStringLiteral(", non-load-bearing"),
                             marked > 0 ? QStringLiteral(", opening %1 marked").arg(marked) : QString());
    }
    return result;
  };
  def.apply = [shared, &host, kSize](CommandState& state, const CommandContext& model) {
    const std::optional<BuildPart> lead = frameOfPick(*shared, state);
    if (!lead) {
      host.showStatus(QObject::tr("Pick a member of a timber frame."), NoticeLevel::Error);
      return false;
    }
    QString problem;
    const QJsonObject frame = frameEditFields(*lead, state, problem);
    if (!problem.isEmpty()) {
      host.showStatus(problem, NoticeLevel::Error);
      return false;
    }
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("build_edit")},
                        {QStringLiteral("component"), lead->component},
                        {QStringLiteral("frame"), frame}};
    if (!state.choice(kSize).isEmpty() && state.choice(kSize) != lead->config) {
      command.insert(QStringLiteral("config"), state.choice(kSize));
    }
    QJsonObject result;
    if (!host.runModelCommand(command, &result)) {
      return false;
    }
    qInfo().noquote() << QStringLiteral("Timber frame %1: %2 member(s), %3 junction(s) fastened")
                             .arg(str(result, "name"))
                             .arg(result.value(QStringLiteral("count")).toInt())
                             .arg(result.value(QStringLiteral("fasteners")).toInt());
    // Laid out again in its own component (mitcad#522).
    const QString component = str(result, "frame_component");
    if (!component.isEmpty()) {
      qInfo().noquote() << QStringLiteral("Frame component %1 (%2) in %3")
                               .arg(cmd::componentName(component, model), component, build::buildHost(model).name);
    }
    logJointsByComponent(model);
    shared->refreshDesign(model);
    return true;
  };
  return def;
}

// --- A frame along sketch lines edited as one (mitcad#5579; app/COMMANDS.md,
// "Profile Frame")
//
// Profile's Along sketch lines makes its profiles one frame: a component of
// its own and one folded timeline group. Profile Frame picks a profile of
// such a frame (or starts from its timeline group's Edit Frame) and gives
// every profile of the frame the Component and Size chosen, or a closed
// region of a sketch as Profile's Custom Sketch Profile does (mitcad#6248)
// (build_edit with `set`), previewed where they would be (the command
// applied and taken back); one undo step. One profile's row stays Derived
// Component's.

const QString kLineFrameCommand = QStringLiteral("build.line_frame");
const QString kLineFrameMember = QStringLiteral("frame_member");
const QString kLineFrameSize = QStringLiteral("frame_size");
const QString kLineFrameStart = QStringLiteral("frame_start");
const QString kLineFrameRole = QStringLiteral("profile");
// Corners (mitcad#5893): Profile's Corners buttons; none pressed while the
// frame's joints are mixed or changed one by one, which stay until one is
// clicked.
const QString kLineFrameCorners = QStringLiteral("frame_corners");

// The Corners chosen that the frame's joints do not have now: what the
// edit gives `corners`; empty for none.
QString changedCorners(const CommandState& state) {
  const QString corners = state.choice(kLineFrameCorners);
  return corners.isEmpty() || corners == str(state.object(kLineFrameStart), "corners") ? QString() : corners;
}

// Whether a BUILD part is a profile of a frame along sketch lines.
bool inLineFrame(const BuildPart& part) { return str(part.raw, "frame_kind") == QStringLiteral("lines"); }

// The lead of the frame along sketch lines the profile an occurrence path
// places is in.
std::optional<BuildPart> lineFrameAt(const Shared& shared, const QString& occurrence) {
  const std::optional<BuildPart> picked = shared.partAt(occurrence);
  const QString lead = picked && inLineFrame(*picked) ? str(picked->raw, "frame") : QString();
  if (lead.isEmpty()) {
    return std::nullopt;
  }
  for (const BuildPart& part : shared.designParts()) {
    if (part.component == lead) {
      return part;
    }
  }
  return std::nullopt;
}

std::optional<BuildPart> lineFrameOfPick(const Shared& shared, const CommandState& state) {
  const Selection& items = state.items(kLineFrameMember);
  return items.isEmpty() ? std::nullopt : lineFrameAt(shared, items.first().occurrence);
}

// The profiles of the frame `lead` leads, in the order of their lines.
QVector<BuildPart> lineFrameMembers(const Shared& shared, const BuildPart& lead) {
  QVector<BuildPart> members;
  for (const BuildPart& part : shared.designParts()) {
    if (str(part.raw, "frame") == lead.component) {
      members.append(part);
    }
  }
  return members;
}

// Whether two catalog parts are rows of one component.
bool sameComponent(const Part& a, const Part& b) {
  return (!a.source.isEmpty() && a.source == b.source) ||
         (!a.component.isEmpty() && a.library == b.library && a.component == b.component);
}

// The rows of the component chosen, as the Size choice lists them.
Choices lineFrameSizes(const Shared& shared, const CommandState& state) {
  Choices sizes;
  Part chosen;
  if (!chosenPart(shared, state, chosen)) {
    return sizes;
  }
  QStringList seen;
  for (const Part& part : shared.catalog.parts(kLineFrameRole)) {
    if (sameComponent(part, chosen) && !part.config.isEmpty() && !seen.contains(part.config)) {
      seen << part.config;
      sizes.append({part.config, part.lessCommon() ? QObject::tr("%1 (less common)").arg(part.config) : part.config});
    }
  }
  const QJsonObject start = state.object(kLineFrameStart);
  const QJsonValue rows = start.value(QStringLiteral("rows"));
  if (chosen.source.isEmpty() || chosen.source != str(start, "source") || !rows.isArray()) {
    return sizes;
  }
  // Changes to the same component use the saved source's rows. Keep the
  // picker labels for rows that also exist in the current catalog.
  Choices pinned;
  for (const QJsonValue& row : rows.toArray()) {
    const QString name = row.toString();
    const auto listed = std::find_if(sizes.cbegin(), sizes.cend(), [&name](const auto& option) {
      return option.first == name;
    });
    pinned.append({name, listed == sizes.cend() ? name : listed->second});
  }
  return pinned;
}

// The junctions between a frame's profiles (mitcad#7472).
QVector<QJsonObject> lineFrameJoints(const Shared& shared, const BuildPart& lead) {
  QStringList members;
  for (const BuildPart& member : lineFrameMembers(shared, lead)) {
    members << member.component;
  }
  QVector<QJsonObject> joints;
  for (const auto& option : shared.junctionOptions()) {
    const QJsonObject junction = shared.junction(option.first);
    if (members.contains(str(junction.value(QStringLiteral("a")).toObject(), "component")) &&
        members.contains(str(junction.value(QStringLiteral("b")).toObject(), "component"))) {
      joints.append(junction);
    }
  }
  return joints;
}

// The connection at every joint of the frame, as Connection's value: None
// when none has one, empty while they differ.
QString lineFrameConnection(const Shared& shared, const BuildPart& lead) {
  std::optional<QString> all;
  for (const QJsonObject& joint : lineFrameJoints(shared, lead)) {
    const QJsonObject now = joint.value(QStringLiteral("connection")).toObject();
    // A connector component on its own is one of the candidates' rows.
    const QString key = now.isEmpty() ? build::kNoConnection
                        : now.value(QStringLiteral("connector")).toBool()
                            ? QStringLiteral("%1|%2|").arg(str(now, "library"), str(now, "id"))
                            : build::connectionKey(str(now, "library"), str(now, "id"));
    if (all && *all != key) {
      return {};
    }
    all = key;
  }
  return all.value_or(build::kNoConnection);
}

// The Component and the Size the frame's lead is made in, or the sketch
// region that is its section (mitcad#6248), as the panel's values.
void followLineFrame(const Shared& shared, CommandState& state, const CommandContext& context) {
  const std::optional<BuildPart> lead = lineFrameOfPick(shared, state);
  if (!lead) {
    state.setObject(kLineFrameStart, {});
    return;
  }
  // The catalog can list a newer version of this component. Use the
  // configurations from the placed profile's saved source.
  QJsonObject configure;
  try {
    configure = context.queryObject({{QStringLiteral("query"), QStringLiteral("configure")},
                                     {QStringLiteral("component"), lead->component}});
  } catch (const std::exception& error) {
    qWarning().noquote() << QStringLiteral("BUILD profile frame %1: its rows not read: %2")
                               .arg(lead->component, logname::text(errorText(error)));
  }
  const QString size = lead->config.isEmpty() ? str(configure, "default_row") : lead->config;
  // How its joints are treated now (mitcad#5893): `custom` when mixed or
  // changed one by one, then no Corners button pressed.
  const QString corners = str(lead->raw.value(QStringLiteral("framing")).toObject(), "corners");
  const QJsonObject section = lead->raw.value(QStringLiteral("section")).toObject();
  state.setChecked(kSketchSection, !section.isEmpty());
  state.setItems(kSectionPick, section.isEmpty() ? Selection() : cmd::profilesOf(QJsonArray{section}));
  // What connects its joints now (mitcad#7472): one connection, None, or
  // nothing chosen while they differ.
  const QString connection = lineFrameConnection(shared, *lead);
  state.setObject(kLineFrameStart, {{QStringLiteral("connection"), connection},
                                    {QStringLiteral("source"), lead->source},
                                    {QStringLiteral("section"), section},
                                    {QStringLiteral("size"), size},
                                    {QStringLiteral("rows"), configure.value(QStringLiteral("rows"))},
                                    {QStringLiteral("corners"), corners}});
  state.setChoice(kLineFrameCorners, corners == QStringLiteral("custom") ? QString() : corners);
  const QVector<Part> parts = shared.catalog.parts(kLineFrameRole);
  QString any;
  QString key;
  for (const Part& part : parts) {
    if (part.source.isEmpty() || part.source != lead->source) {
      continue;
    }
    if (any.isEmpty()) {
      any = part.key;
    }
    if (part.config == size) {
      key = part.key;
      break;
    }
  }
  if (key.isEmpty()) {
    key = any;
  }
  state.setChoice(kPart, key);
  state.setChoice(kLineFrameSize, size);
  state.setChoice(kConnection, connection);
  qInfo().noquote() << QStringLiteral("BUILD profile frame %1: connection %2")
                           .arg(str(lead->raw, "frame_name"), connection.isEmpty() ? QStringLiteral("mixed") : connection);
  qInfo().noquote() << QStringLiteral("BUILD profile frame %1: %2 profile(s) of %3")
                           .arg(str(lead->raw, "frame_name"))
                           .arg(lineFrameMembers(shared, *lead).size())
                           .arg(lead->designation.isEmpty() ? lead->shownName() : lead->designation);
  qInfo().noquote() << QStringLiteral("BUILD profile frame %1: corners %2")
                           .arg(str(lead->raw, "frame_name"), corners.isEmpty() ? QStringLiteral("unknown") : corners);
  if (!section.isEmpty()) {
    qInfo().noquote() << QStringLiteral("BUILD profile frame %1: Custom Sketch Profile of %2")
                             .arg(str(lead->raw, "frame_name"), str(section, "sketch"));
  }
}

CommandDef lineFrameCommand(const SharedPtr& shared, const CommandContext& context) {
  CommandDef def;
  def.id = kLineFrameCommand;
  def.name = QObject::tr("Profile Frame");
  // Under its button one word, the frame's profiles it changes: the name
  // (and two words) are too wide there in some languages.
  def.shortLabel = QCoreApplication::translate("RibbonLabel", "Profiles");
  def.icon = QStringLiteral("build-profile");
  def.tooltip = QObject::tr("Changes the component, size, corners and connection of every profile of a frame");
  def.keywords = {QStringLiteral("frame"), QStringLiteral("weldment"), QStringLiteral("profile"),
                  QStringLiteral("tube"),  QStringLiteral("size"),     QStringLiteral("swap"),
                  QStringLiteral("build")};
  def.okLabel = QObject::tr("Change");
  // The view's context menu offers it for a frame's profiles only.
  def.offeredFor = [&context](const Selection& selection) {
    return !selection.isEmpty() && std::all_of(selection.begin(), selection.end(), [&context](const SelectionItem& item) {
      const std::optional<BuildPart> part = build::partOf(item, context);
      return part && inLineFrame(*part);
    });
  };
  QVector<InputDef> picker = pickerInputs(shared, kLineFrameRole, kLineFrameCommand);
  // Another component chosen: its own row is the Size.
  InputDef& component = picker.last();
  component.label = QObject::tr("Component");
  component.tooltip = QObject::tr("The component every profile of the frame is made of; a click (or Enter) opens "
                                  "the component picker");
  component.enabled = [](const CommandState& state) { return !state.checked(kSketchSection); };
  const auto chosen = component.onChange;
  component.onChange = [shared, chosen](CommandState& state, const CommandContext& model) {
    if (chosen) {
      chosen(state, model);
    }
    Part part;
    if (chosenPart(*shared, state, part)) {
      state.setChoice(kLineFrameSize, part.config);
    }
  };
  def.inputs = {
      memberInput(kLineFrameMember, QObject::tr("Frame"), 1, 1)
          .withOnPick([shared](const SelectionItem&, CommandState& state, const CommandContext& model) {
            shared->refreshDesign(model);
            followLineFrame(*shared, state, model);
          },
                      false)
          .withTooltip(QObject::tr("A profile of the frame along sketch lines")),
  };
  def.inputs += picker;
  // Profile's Custom Sketch Profile (mitcad#6248, GitHub #1883): the region
  // picked is every profile's section. A sketch's region has no sizes.
  def.inputs += sectionInputs(QStringLiteral("BUILD profile frame"), [](CommandState&, const CommandContext&) {});
  def.inputs.append(choiceInput(kLineFrameSize, QObject::tr("Size"), {}, QString())
                        .withVisible([](const CommandState& state) { return !state.checked(kSketchSection); })
                        .withChoices([shared](const CommandState& state) { return lineFrameSizes(*shared, state); })
                        .withTooltip(QObject::tr("The profiles' size: every profile of the frame is made in it")));
  // Profile's Corners (mitcad#5893): every joint of the frame treated anew
  // as placing treats it, previewed with its cut ends.
  def.inputs.append(choiceInput(kLineFrameCorners, QObject::tr("Corners"), kLinesCornerKinds, QString())
                        .withChoiceIcons(kLinesCornerIcons)
                        .withChoiceListNames(kLinesCornerNames)
                        .withOnChange([](CommandState& state, const CommandContext&) {
                          qInfo().noquote() << QStringLiteral("BUILD profile frame corners: %1")
                                                   .arg(state.choice(kLineFrameCorners));
                        })
                        .withTooltip(QObject::tr("How the frame's profiles meet at its joints; none chosen while they "
                                                 "differ")));
  // Profile's Connection for every joint (mitcad#7472); a joint that cannot
  // take it is named in the preview's warnings.
  def.inputs += connectionInputs(shared, kLineFrameCommand, [shared](const CommandState& state) {
    const std::optional<BuildPart> lead = lineFrameOfPick(*shared, state);
    Part part;
    if (!lead || !chosenPart(*shared, state, part) || lineFrameJoints(*shared, *lead).isEmpty()) {
      return QJsonObject();
    }
    return build::meetingOf(part);
  });
  def.enabled = [&context] {
    const QVector<BuildPart> parts = build::buildParts(context);
    return std::any_of(parts.begin(), parts.end(), [](const BuildPart& part) { return inLineFrame(part); });
  };
  // A profile selected before it (the view's context menu, the timeline
  // group's Edit Frame) is its Frame.
  def.preselect = [shared](const Selection& selection, CommandState& state, const CommandContext& model) {
    shared->refreshDesign(model);
    Selection items;
    for (const SelectionItem& item : selection) {
      if (lineFrameAt(*shared, item.occurrence)) {
        items.append(item);
        break;
      }
    }
    state.setItems(kLineFrameMember, items);
  };
  def.init = [shared](CommandState& state, const CommandContext& model) {
    shared->refreshDesign(model);
    shared->catalog.refresh(kLineFrameRole, model);
    followLineFrame(*shared, state, model);
  };
  def.ended = pickerEnded(shared, def.id);
  // build_edit with `set` of the frame's lead, previewed where the
  // profiles would be (mitcad#4606's model commands, applied and taken
  // back): one undo step.
  def.modelCommand = true;
  def.previewModelCommands = true;
  // The joints its corners cannot make (mitcad#5983), in the panel while it
  // previews and on the status line after Change, as Profile's placing.
  def.previewModelWarnings = true;
  def.previewModelOccurrences = [shared](const CommandState& state) {
    const std::optional<BuildPart> lead = lineFrameOfPick(*shared, state);
    QStringList members;
    if (lead) {
      for (const BuildPart& member : lineFrameMembers(*shared, *lead)) {
        members << member.component;
      }
    }
    return shared->pathsOf(members);
  };
  def.build = [shared](const CommandState& state, const CommandContext&) {
    const std::optional<BuildPart> lead = lineFrameOfPick(*shared, state);
    if (!lead) {
      return Built::failure(QObject::tr("Pick a profile of a frame along sketch lines."), kLineFrameMember);
    }
    // Custom Sketch Profile without a region does not come here: the panel
    // asks for its Section first, as Profile's does.
    Part part;
    if (!chosenPart(*shared, state, part)) {
      const QString choose = QObject::tr("Choose the component the frame's profiles are made of.");
      // None chosen yet, as after Custom Sketch Profile is turned off: the
      // panel waits for it, no failure (mitcad#6445). One chosen that the
      // libraries no longer list stays an error.
      return state.choice(kPart).isEmpty() ? Built::asking(choose, kPart) : Built::failure(choose, kPart);
    }
    const bool sketched = state.checked(kSketchSection);
    const QJsonObject start = state.object(kLineFrameStart);
    const QString size = sketched ? QString() : state.choice(kLineFrameSize);
    const QString config = size.isEmpty() ? part.config : size;
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("build_edit")},
                        {QStringLiteral("component"), lead->component},
                        {QStringLiteral("set"), true}};
    // Corners chosen (mitcad#5893): every joint treated anew in the same
    // step; none chosen, the joints as they are, mixed ones too.
    const QString corners = changedCorners(state);
    if (!corners.isEmpty()) {
      command.insert(QStringLiteral("corners"), corners);
    }
    // Another connection at every joint, or none (mitcad#7472).
    const QString connection = state.choice(kConnection);
    bool connects = false;
    if (!connection.isEmpty() && connection != str(start, "connection")) {
      if (connection == build::kNoConnection) {
        command.insert(kConnection, QJsonValue());
        connects = true;
      } else if (const std::optional<Part> way = chosenConnection(*shared, state, build::meetingOf(part))) {
        command.insert(kConnection, connectionFields(state, *way, kConnectionFlip));
        connects = true;
      }
    }
    bool swapped = true;
    if (sketched ? part.section == start.value(QStringLiteral("section")).toObject()
                 : !part.source.isEmpty() && part.source == lead->source) {
      // The same component: its row, the profiles' option values kept. The
      // same sketch region has no other row.
      if (size.isEmpty() || size == str(start, "size")) {
        if (corners.isEmpty() && !connects) {
          // The frame as it is, also when the panel opens: it waits for a
          // change, no failure (mitcad#6447).
          return Built::asking(
              QObject::tr("The frame's profiles are of this component, size, corners and connection: choose another."),
              sketched ? kSectionPick : kPart);
        }
        swapped = false; // the corners or the connection alone
      } else {
        command.insert(QStringLiteral("config"), config);
      }
    } else {
      QJsonObject ref = part.ref();
      ref.remove(QStringLiteral("config"));
      if (!config.isEmpty()) {
        ref.insert(QStringLiteral("config"), config);
      }
      command.insert(QStringLiteral("part"), ref);
    }
    if (swapped) {
      qInfo().noquote() << QStringLiteral("BUILD profile frame %1: %2 profile(s) become %3%4")
                               .arg(str(lead->raw, "frame_name"))
                               .arg(lineFrameMembers(*shared, *lead).size())
                               .arg(part.name, config.isEmpty() ? QString() : QStringLiteral(" ") + config);
    }
    if (!corners.isEmpty()) {
      qInfo().noquote() << QStringLiteral("BUILD profile frame %1: %2 profile(s) take corners %3")
                               .arg(str(lead->raw, "frame_name"))
                               .arg(lineFrameMembers(*shared, *lead).size())
                               .arg(corners);
    }
    return Built::of({{QStringLiteral("commands"), QJsonArray{command}},
                      {QStringLiteral("label"), QStringLiteral("Profile Frame")}});
  };
  return def;
}

// --- Panels

// A panel's thickness is a parameter of its own (else a fixed value).
bool thicknessIsParameter(const Part& part) {
  const QJsonValue thickness = part.build.value(QStringLiteral("panel")).toObject().value(QStringLiteral("thickness"));
  return thickness.isString() && !std::isfinite(build::millimetres(thickness));
}

// Panel's picker (mitcad#478): sheets (`mount: face`) on a timber member's
// face, slot panels on a profile's as before; without a pick, sheets only
// in a design of timber without slot profiles.
const QString kPanelRole = QStringLiteral("panel_role");

QString panelRole(const Shared& shared, const CommandState& state) {
  const Selection& items = state.items(QStringLiteral("at"));
  if (!items.isEmpty()) {
    if (const std::optional<BuildPart> part = shared.partAt(items.first().occurrence)) {
      return part->isTimber() ? QStringLiteral("sheet") : QStringLiteral("panel");
    }
  }
  return shared.hasTimber() && !shared.hasSlotProfiles() ? QStringLiteral("sheet") : QStringLiteral("panel");
}

// A pick that changes the picker's role chooses a part of the new one, as
// the command would start with it.
void followPanelRole(Shared& shared, CommandState& state, const CommandContext& context) {
  const QString role = panelRole(shared, state);
  if (role == str(state.object(kPanelRole), "role")) {
    return;
  }
  state.setObject(kPanelRole, {{QStringLiteral("role"), role}});
  state.setChoice(kPart, QString());
  startPicker(shared, role, state, context);
  if (PartPicker* picker = shownPicker(shared, commandOf(role))) {
    picker->ask(roleRequest(shared, role, state));
  }
  qInfo().noquote() << QStringLiteral("BUILD panel picker: %1").arg(role == QStringLiteral("sheet") ? QStringLiteral("sheets on a face")
                                                                                                   : QStringLiteral("slot panels"));
}

QJsonObject panelFields(const CommandState& state, const CommandContext& context, const Part& part, QString& problem) {
  std::optional<QJsonObject> at = build::atOf(QStringLiteral("at"), state, context, problem);
  if (!at) {
    return {};
  }
  QJsonObject fields{{QStringLiteral("part"), part.ref()}, {QStringLiteral("at"), *at}};
  if (thicknessIsParameter(part)) {
    fields.insert(QStringLiteral("thickness"), state.expression(QStringLiteral("thickness")));
  }
  return fields;
}

CommandDef panelCommand(const SharedPtr& shared, DocumentHost& host) {
  // Slot panels, or sheets on a timber member's face (mitcad#478).
  const RoleOf roleOf = [shared](const CommandState& state) { return panelRole(*shared, state); };
  CommandDef def;
  def.id = QStringLiteral("build.panel");
  def.name = QObject::tr("Panel");
  def.icon = QStringLiteral("build-panel");
  def.tooltip = QObject::tr("Fills a frame with a sheet, in its slots or on its face");
  def.keywords = {QStringLiteral("sheet"), QStringLiteral("plate"), QStringLiteral("infill"), QStringLiteral("build")};
  def.okLabel = QObject::tr("Place");
  def.repeats = true;
  def.inputs = pickerInputs(shared, roleOf);
  def.inputs.append(selectionInput(QStringLiteral("at"), QObject::tr("Frame Face"), SelectKind::Face, 1, 1)
                        .withOnPick([shared](const SelectionItem& item, CommandState& state, const CommandContext& context) {
                          build::recordPick(QStringLiteral("at"), item, state, context);
                          followPanelRole(*shared, state, context);
                        },
                                    false)
                        // Shift + click: the pick and Place in one (mitcad#451).
                        .withShiftClickApplies()
                        .withTooltip(
                            QObject::tr("A face of a frame's profile, inside or outside, or a timber member's face")));
  def.inputs.append(valueInput(QStringLiteral("thickness"), QObject::tr("Thickness"), ValueKind::Length,
                               QStringLiteral("3 mm"))
                        .withVisible([shared](const CommandState& state) {
                          Part part;
                          return chosenPart(*shared, state, part) && thicknessIsParameter(part);
                        })
                        .withTooltip(QObject::tr("The sheet's thickness, for a sheet whose source leaves it open")));
  def.init = [shared](CommandState& state, const CommandContext& context) {
    shared->refreshDesign(context);
    const QString role = panelRole(*shared, state);
    state.setObject(kPanelRole, {{QStringLiteral("role"), role}});
    startPicker(*shared, role, state, context);
    if (PartPicker* picker = pinnedPicker(*shared)) {
      picker->ask(roleRequest(*shared, role, state));
    }
  };
  def.ended = pickerEnded(shared, def.id);
  def.inspect = [shared](const CommandState& state, const CommandContext& context) {
    Inspection result;
    Part part;
    if (!chosenPart(*shared, state, part)) {
      result.error = noPartsText(*shared, panelRole(*shared, state));
      return result;
    }
    QString problem;
    QJsonObject request = panelFields(state, context, part, problem);
    if (!problem.isEmpty()) {
      result.error = problem;
      // Nothing picked yet is a wait for the click, not a failure
      // (mitcad#2854); a place outside the component stays an error.
      result.asks = state.items(QStringLiteral("at")).isEmpty();
      return result;
    }
    QJsonObject shapeRequest = request;
    request.insert(QStringLiteral("query"), QStringLiteral("build_preview"));
    QJsonObject answer;
    try {
      answer = context.queryObject(request);
    } catch (const std::exception& error) {
      result.error = errorText(error);
      return result;
    }
    shapeRequest.insert(QStringLiteral("shape"), QStringLiteral("build_preview"));
    result.shape = context.analysisShape(shapeRequest);
    QStringList lines{QStringLiteral("<b>%1</b>").arg(part.name.toHtmlEscaped())};
    const QString seller = QStringList{part.supplier, part.partNumber}.join(QLatin1Char(' ')).trimmed();
    if (!seller.isEmpty()) {
      lines << seller.toHtmlEscaped();
    }
    const bool fits = !answer.contains(QStringLiteral("fits")) || answer.value(QStringLiteral("fits")).toBool();
    if (!fits) {
      lines << QObject::tr("Does not fit: %1").arg(str(answer, "reason").toHtmlEscaped());
    }
    result.text = lines.join(QStringLiteral("<br>"));
    result.error = problemsOf(answer);
    result.log = QStringLiteral("panel %1%2").arg(part.name, fits ? QString() : QStringLiteral(", does not fit: ") + str(answer, "reason"));
    return result;
  };
  def.apply = [shared, &host](CommandState& state, const CommandContext& context) {
    const QString role = panelRole(*shared, state);
    Part part;
    if (!chosenPart(*shared, state, part)) {
      host.showStatus(noPartsText(*shared, role), NoticeLevel::Error);
      return false;
    }
    QString problem;
    QJsonObject command = panelFields(state, context, part, problem);
    if (!problem.isEmpty()) {
      host.showStatus(problem, NoticeLevel::Error);
      return false;
    }
    command.insert(QStringLiteral("cmd"), QStringLiteral("build_panel"));
    QJsonObject result;
    if (!host.runModelCommand(command, &result)) {
      return false;
    }
    const bool fits = !result.contains(QStringLiteral("fits")) || result.value(QStringLiteral("fits")).toBool();
    qInfo().noquote() << QStringLiteral("Placed panel %1 as %2 (%3)%4; %5 clamp(s)")
                             .arg(part.name, str(result, "name").isEmpty() ? str(result, "component") : str(result, "name"),
                                  str(result, "occurrence"),
                                  fits ? QStringLiteral(", fits") : QStringLiteral(", does not fit: ") + str(result, "reason"))
                             .arg(result.value(QStringLiteral("adds")).toArray().size());
    if (!fits) {
      host.showStatus(QObject::tr("%1 does not fit: %2").arg(part.name, str(result, "reason")), NoticeLevel::Information);
    }
    state.setItems(QStringLiteral("at"), {});
    state.setObject(QStringLiteral("at_pick"), {});
    shared->lastPart.insert(role, part.key);
    shared->catalog.refresh(role, context);
    shared->refreshDesign(context);
    return true;
  };
  return def;
}

// --- Connectors

const QString kJunction = QStringLiteral("junction");

// A slot connector's side and slot (mitcad#3654): Flip (F over the view)
// puts its legs the other way round between the profiles; Slot, on a side
// with two or more slots, which one it goes on, or each (Tab steps it).
const QString kFlip = QStringLiteral("flip");
const QString kSlot = QStringLiteral("slot");
const QString kSlotDefault = QStringLiteral("default");
const QString kSlotEach = QStringLiteral("each");

// Two profiles' junction that is connected (mitcad#7472): its present
// connection shows, another replaces it and None takes it away.
bool isConnected(const QJsonObject& junction) {
  return !junction.value(QStringLiteral("connectors")).toArray().isEmpty() &&
         !junction.value(QStringLiteral("wood")).isObject();
}

// The junction nearest to a point, not connected yet before connected ones;
// `clicked`: the nearest one, connected or not, a click there chooses it.
QString nearestJunction(const Shared& shared, const std::optional<gp_Pnt>& point, bool clicked = false) {
  QString best;
  double bestDistance = std::numeric_limits<double>::infinity();
  for (const auto& option : shared.junctionOptions()) {
    const QJsonObject junction = shared.junction(option.first);
    const std::optional<gp_Pnt> at = build::junctionPoint(junction);
    double distance = point && at ? point->Distance(*at) : 0.0;
    if (!junction.value(QStringLiteral("connectors")).toArray().isEmpty()) {
      // A connected one only when no other is there; of a click's at the
      // same point the one not connected yet.
      distance += clicked && point && isConnected(junction) ? 1e-3 : 1e9;
    }
    if (best.isEmpty() || distance < bestDistance) {
      best = option.first;
      bestDistance = distance;
    }
  }
  return best;
}

// --- Timber junctions (mitcad#478): a junction of two members (its `wood`)
// is offered wood fasteners, the outer connectors that fit it and the
// joinery kinds, a wood screw (two, sized from the members) by default so
// that one click finishes a joint; a slot junction its connectors only.

const QString kJointPrefix = QStringLiteral("joint:");

bool isWoodJunction(const QJsonObject& junction) { return junction.value(QStringLiteral("wood")).isObject(); }

// The joinery a junction takes: a housing where an end meets a side, a
// notch or a half-lap where members cross; none where ends meet in line.
Choices jointChoices(const QJsonObject& junction) {
  Choices joints;
  if (!isWoodJunction(junction) || str(junction, "kind") == QStringLiteral("inline")) {
    return joints;
  }
  const bool end = str(junction.value(QStringLiteral("a")).toObject(), "at").startsWith(QStringLiteral("end_"));
  // In the interface language (mitcad#3938): shown as they are in the
  // part's list and its tile.
  if (end) {
    joints.append({kJointPrefix + QStringLiteral("housing"),
                   QCoreApplication::translate("Choice", "Housing: a pocket in the member it meets")});
  } else {
    joints.append({kJointPrefix + QStringLiteral("half_lap"),
                   QCoreApplication::translate("Choice", "Half-lap: both cut over their overlap")});
  }
  joints.append(
      {kJointPrefix + QStringLiteral("notch"), QCoreApplication::translate("Choice", "Notch: a cut the other's size")});
  return joints;
}

bool isJoint(const QString& key) { return key.startsWith(kJointPrefix); }

// Whether the Connector panel has a wood fastener at a timber junction.
bool woodFastenerChosen(const Shared& shared, const CommandState& state) {
  Part part;
  return isWoodJunction(shared.junction(state.choice(kJunction))) && shared.catalog.find(state.choice(kPart), part) &&
         part.isWoodFastener();
}

// The part a junction starts with: of a timber junction the default wood
// fastener (defaultWoodFastener, mitcad#516: the countersunk wood screw,
// not the pan-head connector screw), else an outer connector, else a
// joint; else the best fitting connector.
QString defaultConnector(const QVector<Part>& parts, const QJsonObject& junction) {
  if (isWoodJunction(junction)) {
    const auto fastener = defaultWoodFastener(parts);
    if (fastener != parts.cend()) {
      return fastener->key;
    }
    if (parts.isEmpty()) {
      const Choices joints = jointChoices(junction);
      return joints.isEmpty() ? QString() : joints.first().first;
    }
  }
  return parts.isEmpty() ? QString() : parts.first().key;
}

// What joins the profiles of a connected junction when no library fetched
// here lists it any more.
const QString kJoinedNow = QStringLiteral("now");
const QString kAllSimilar = QStringLiteral("all_similar");

QJsonObject connectionOf(const QJsonObject& junction) {
  return isConnected(junction) ? junction.value(kConnection).toObject() : QJsonObject();
}

// What a connected junction is joined by, as Connector's choice; empty for
// one that is not connected.
QString joinedNow(Shared& shared, const QJsonObject& junction) {
  if (!isConnected(junction)) {
    return {};
  }
  const QVector<Part> parts = shared.catalog.forJunction(junction);
  const Part* part = build::connectionNow(parts, junction);
  return part != nullptr ? part->key : kJoinedNow;
}

// The junctions All Similar Junctions takes with this one (their ids, this
// one left out): of the same kind between profiles of the same two systems
// (`alike`), joined as this one is now.
QStringList similarJunctions(const Shared& shared, const QJsonObject& junction) {
  QStringList similar;
  const QString alike = str(junction, "alike");
  if (alike.isEmpty() || isWoodJunction(junction)) {
    return similar;
  }
  const auto joined = [](const QJsonObject& one) {
    const QJsonObject now = connectionOf(one);
    return QStringList{isConnected(one) ? QStringLiteral("connected") : QString(), str(now, "library"), str(now, "id")};
  };
  for (const auto& option : shared.junctionOptions()) {
    const QJsonObject other = shared.junction(option.first);
    if (option.first != str(junction, "id") && str(other, "alike") == alike && !isWoodJunction(other) &&
        joined(other) == joined(junction)) {
      similar << option.first;
    }
  }
  return similar;
}

void chooseConnector(Shared& shared, CommandState& state) {
  const QJsonObject junction = shared.junction(state.choice(kJunction));
  if (junction.isEmpty()) {
    return;
  }
  // A connected one: what joins it now, as it is (mitcad#7472).
  if (isConnected(junction)) {
    const QJsonObject now = connectionOf(junction);
    state.setChoice(kPart, joinedNow(shared, junction));
    state.setChecked(kFlip, now.value(kFlip).toBool());
    state.setChecked(kConnectionMounted, now.value(QStringLiteral("mounted")).toBool());
    state.setChoice(kSlot, kSlotDefault);
    return;
  }
  const QVector<Part> parts = shared.catalog.forJunction(junction);
  const QString chosen = state.choice(kPart);
  const Choices joints = jointChoices(junction);
  const bool kept = std::any_of(parts.begin(), parts.end(), [&chosen](const Part& part) { return part.key == chosen; }) ||
                    std::any_of(joints.begin(), joints.end(), [&chosen](const auto& joint) { return joint.first == chosen; });
  if (!kept) {
    state.setChoice(kPart, defaultConnector(parts, junction));
  }
}

const QString kConnectorCommand = QStringLiteral("build.connector");

// What Connector asks the part picker for (mitcad#418): the connectors
// that fit the junction, best first (the drop-down's keys).
PickerRequest connectorRequest(Shared& shared, const CommandState& state) {
  PickerRequest request;
  request.command = kConnectorCommand;
  request.title = QObject::tr("Connector");
  request.current = state.choice(kPart);
  const QJsonObject junction = shared.junction(state.choice(kJunction));
  if (junction.isEmpty()) {
    return request;
  }
  if (isConnected(junction)) {
    request.parts = {noConnectionPart(QObject::tr("Takes away what joins the profiles, with its holes"))};
  }
  request.parts += junctionParts(shared, junction);
  sayWhenEmpty(shared, junction, noConnectorFits(), request);
  return request;
}

// The picker open for Connector follows it: another junction's connectors
// (`junction`), else the connector chosen.
void syncConnectorPicker(Shared& shared, const CommandState& state, bool junction) {
  if (PartPicker* picker = shownPicker(shared, kConnectorCommand)) {
    if (junction) {
      const PickerRequest request = connectorRequest(shared, state);
      picker->setNothing(request.nothing, request.problem);
      picker->setParts(request.parts, state.choice(kPart));
    } else {
      picker->setCurrent(state.choice(kPart));
    }
  }
}

// The chosen connector at its junction, from the preview of its default
// placement: {slots, flips}.
const QString kConnectorSide = QStringLiteral("connector_side");

// Slot's options: the default, each slot by its number, each slot.
Choices slotChoices(const CommandState& state) {
  const int slotCount = state.object(kConnectorSide).value(QStringLiteral("slots")).toInt();
  Choices choices{{kSlotDefault, QCoreApplication::translate("Choice", "Default")}};
  for (int number = 1; number <= slotCount; ++number) {
    choices.append({QString::number(number), QObject::tr("Slot %1").arg(number)});
  }
  if (slotCount >= 2) {
    choices.append({kSlotEach, QCoreApplication::translate("Choice", "Each Slot")});
  }
  return choices;
}

// Whether the chosen part is a library's connection (mitcad#7472), which
// brings its own screws and holes.
bool connectionPartChosen(const Shared& shared, const CommandState& state) {
  Part part;
  return shared.catalog.find(state.choice(kPart), part) && part.connection;
}

// Whether nothing is placed: a connected junction as it is, or its
// connection taken away.
bool placesNothing(const CommandState& state) {
  return state.choice(kPart) == build::kNoConnection || state.choice(kPart) == kJoinedNow;
}

// Whether the chosen part is a slot connector (not a timber junction's
// part, not a joint, not a connection).
bool slotConnectorChosen(const Shared& shared, const CommandState& state) {
  const QJsonObject junction = shared.junction(state.choice(kJunction));
  return !junction.isEmpty() && !isWoodJunction(junction) && !isJoint(state.choice(kPart)) && !placesNothing(state) &&
         !connectionPartChosen(shared, state);
}

// The chosen connector's side at its junction (mitcad#3654): how many
// slots it has and whether the connector flips, from the preview of its
// default placement; Flip and Slot follow them. A slot no longer there goes
// back to the default, Flip off where the connector does not flip.
void syncConnectorSide(const Shared& shared, CommandState& state, const CommandContext& model) {
  const QJsonObject junction = shared.junction(state.choice(kJunction));
  Part part;
  int slotCount = 0;
  bool flips = false;
  if (slotConnectorChosen(shared, state) && shared.catalog.find(state.choice(kPart), part)) {
    const QJsonObject request{{QStringLiteral("query"), QStringLiteral("build_preview")},
                              {kJunction, str(junction, "id")},
                              {QStringLiteral("part"), part.ref()},
                              {QStringLiteral("fasteners"), false},
                              {QStringLiteral("machining"), false}};
    try {
      const QJsonObject answer = model.queryObject(request);
      slotCount = answer.value(QStringLiteral("slots")).toInt();
      flips = answer.value(QStringLiteral("flips")).toBool();
    } catch (const std::exception&) {
      // The inspection shows why it does not go there.
    }
  } else if (shared.catalog.find(state.choice(kPart), part) && part.connection) {
    flips = part.flips; // the hole across the profile, from its other side
  }
  state.setObject(kConnectorSide, {{QStringLiteral("slots"), slotCount}, {QStringLiteral("flips"), flips}});
  const QString slot = state.choice(kSlot);
  bool numbered = false;
  const int number = slot.toInt(&numbered);
  if ((slot == kSlotEach && slotCount < 2) || (numbered && (number < 1 || number > slotCount))) {
    state.setChoice(kSlot, kSlotDefault);
  }
  if (!flips && state.checked(kFlip)) {
    state.setChecked(kFlip, false);
  }
}

// build_connect's fields, also its preview's.
QJsonObject connectFields(const CommandState& state, const QJsonObject& junction, const Part& part) {
  if (isWoodJunction(junction)) {
    // A timber junction (mitcad#478): a wood fastener with its count (no
    // row: the model sizes it, unless a size is chosen); an outer connector
    // with its screws.
    QJsonObject fields{{kJunction, str(junction, "id")}, {QStringLiteral("part"), part.ref()}};
    if (part.isWoodFastener()) {
      const double count = state.value(QStringLiteral("count"));
      fields.insert(QStringLiteral("count"), std::isfinite(count) && count >= 1.0 ? static_cast<int>(std::lround(count)) : 2);
      const QString size = state.choice(QStringLiteral("size"));
      if (!size.isEmpty() && size != kAuto) {
        QJsonObject ref = part.ref();
        ref.insert(QStringLiteral("config"), size);
        fields.insert(QStringLiteral("part"), ref);
      }
    }
    return fields;
  }
  if (part.connection) {
    return {{kJunction, str(junction, "id")}, {kConnection, connectionFields(state, part, kFlip)}};
  }
  QJsonObject fields{{kJunction, str(junction, "id")},
                     {QStringLiteral("part"), part.ref()},
                     {QStringLiteral("fasteners"), state.checked(QStringLiteral("fasteners"))},
                     {QStringLiteral("machining"), state.checked(QStringLiteral("machining"))}};
  // Its side and slot (mitcad#3654); left out, the default.
  if (state.checked(kFlip)) {
    fields.insert(kFlip, true);
  }
  const QString slot = state.choice(kSlot);
  bool numbered = false;
  const int number = slot.toInt(&numbered);
  if (slot == kSlotEach) {
    fields.insert(kSlot, kSlotEach);
  } else if (numbered && number >= 1) {
    fields.insert(kSlot, number);
  }
  return fields;
}

// Which junctions build_connect takes and what goes there first
// (mitcad#7472): the connection of a connected one, in the same step; with
// All Similar Junctions the ones like it too.
void addReach(const Shared& shared, const CommandState& state, const QJsonObject& junction, QJsonObject& fields) {
  if (isConnected(junction) && !fields.contains(QStringLiteral("disconnect"))) {
    fields.insert(QStringLiteral("replace"), true);
  }
  if (state.checked(kAllSimilar)) {
    const QStringList similar = similarJunctions(shared, junction);
    if (!similar.isEmpty()) {
      fields.insert(QStringLiteral("junctions"), QJsonArray::fromStringList(similar));
    }
  }
}

// Whether Connect would leave a connected junction as it is.
bool joinedAlready(Shared& shared, const CommandState& state, const QJsonObject& junction) {
  if (!isConnected(junction)) {
    return false;
  }
  const QString chosen = state.choice(kPart);
  if (chosen == kJoinedNow) {
    return true;
  }
  const QJsonObject now = connectionOf(junction);
  const QString slot = state.choice(kSlot);
  return chosen == joinedNow(shared, junction) && state.checked(kFlip) == now.value(kFlip).toBool() &&
         (!connectionPartChosen(shared, state) ||
          state.checked(kConnectionMounted) == now.value(QStringLiteral("mounted")).toBool()) &&
         (slot.isEmpty() || slot == kSlotDefault);
}

// What a connector's side and slot were (mitcad#3654), for the logs:
// ", flipped, slot 2", ", each slot (2)"; empty for the default.
QString sideText(const QJsonObject& fields, int count) {
  QString text;
  if (fields.value(kFlip).toBool()) {
    text += QStringLiteral(", flipped");
  }
  if (fields.value(kSlot).toString() == kSlotEach) {
    text += QStringLiteral(", each slot (%1)").arg(count);
  } else if (fields.value(kSlot).isDouble()) {
    text += QStringLiteral(", slot %1").arg(fields.value(kSlot).toInt());
  }
  return text;
}

// build_connect's fields of a joint (mitcad#478): its kind and, when typed,
// its depth.
QJsonObject jointFields(const CommandState& state, const QJsonObject& junction) {
  QJsonObject joint{{QStringLiteral("kind"), state.choice(kPart).mid(kJointPrefix.size())}};
  if (state.checked(QStringLiteral("own_depth"))) {
    joint.insert(QStringLiteral("depth"), state.expression(QStringLiteral("depth")));
  }
  return {{kJunction, str(junction, "id")}, {QStringLiteral("joint"), joint}};
}

// Holes to machine for a log line, [{end, hole: {diameter, depth, thread}}]
// in millimetres: "D6.8 x 15 M8 at end a". The panels show them as the Cut
// List does (build::machiningText).
QString holesLog(const QJsonValue& machining) {
  QStringList holes;
  for (const QJsonValue& value : machining.toArray()) {
    const QJsonObject entry = value.toObject();
    // {end, hole: {...}} (build_edit's, build_parts'), or flat {at, diameter, depth,
    // thread} (build_preview's of a connector, the cut list's).
    const QJsonObject hole = entry.value(QStringLiteral("hole")).isObject() ? entry.value(QStringLiteral("hole")).toObject() : entry;
    // A reply's millimetres, or a value as a command was given it.
    const auto amount = [](const QJsonValue& value) {
      return value.isDouble() ? QString::number(value.toDouble(), 'g', 4) : value.toString();
    };
    QString shown = QStringLiteral("D%1").arg(amount(hole.value(QStringLiteral("diameter"))));
    if (!hole.value(QStringLiteral("depth")).isUndefined()) {
      shown += QStringLiteral(" x %1").arg(amount(hole.value(QStringLiteral("depth"))));
    }
    if (!str(hole, "thread").isEmpty()) {
      shown += QLatin1Char(' ') + str(hole, "thread");
    }
    if (!str(entry, "end").isEmpty()) {
      shown += QStringLiteral(" at end ") + str(entry, "end");
    } else if (!str(entry, "at").isEmpty()) {
      shown += QStringLiteral(" at ") + str(entry, "at");
    }
    holes << shown;
  }
  return holes.join(QStringLiteral("; "));
}

// Where the parts stand that a connected junction's change takes away: left
// out of the view while the preview shows what comes there.
QStringList connectorPaths(const Shared& shared, const CommandState& state, const QJsonObject& junction) {
  QStringList components;
  const auto add = [&components](const QJsonObject& one) {
    for (const QJsonValue& component : one.value(QStringLiteral("connectors")).toArray()) {
      components << component.toString();
    }
  };
  if (isConnected(junction)) {
    add(junction);
    if (state.checked(kAllSimilar)) {
      for (const QString& id : similarJunctions(shared, junction)) {
        add(shared.junction(id));
      }
    }
  }
  return components.isEmpty() ? QStringList() : shared.pathsOf(components);
}

CommandDef connectorCommand(const SharedPtr& shared, DocumentHost& host, const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("build.connector");
  def.name = QObject::tr("Connector");
  def.icon = QStringLiteral("build-connector");
  def.tooltip = QObject::tr("Connects two profiles where they meet, or changes how they are connected");
  def.keywords = {QStringLiteral("bracket"), QStringLiteral("corner"), QStringLiteral("angle"),
                  QStringLiteral("junction"), QStringLiteral("build")};
  def.okLabel = QObject::tr("Connect");
  def.repeats = true;
  // A connector component's own nuts, screws and end machining: a
  // connection (mitcad#7472) always brings its own.
  const auto bringsParts = [shared](const CommandState& state) {
    return !isWoodJunction(shared->junction(state.choice(kJunction))) && !connectionPartChosen(*shared, state) &&
           !placesNothing(state);
  };
  def.inputs = {
      selectionInput(QStringLiteral("at"), QObject::tr("Near"), kPartKinds, 0, 1)
          .withOnPick([shared](const SelectionItem& item, CommandState& state, const CommandContext& model) {
            build::recordPick(QStringLiteral("at"), item, state, model);
            const QString before = state.choice(kJunction);
            state.setChoice(kJunction,
                            nearestJunction(*shared, build::pickPoint(QStringLiteral("at"), state, model), true));
            chooseConnector(*shared, state);
            syncConnectorSide(*shared, state, model);
            syncConnectorPicker(*shared, state, state.choice(kJunction) != before);
          },
                      false)
          // Shift + click: the junction chosen and Connect in one (mitcad#451).
          .withShiftClickApplies()
          //: %1 a modifier's name: "Shift+click connects it at once".
          .withTooltip(QObject::tr("A click on a profile near a junction chooses it, connected or not; %1+click "
                                   "connects it at once")
                           .arg(shiftKey())),
      choiceInput(kJunction, QObject::tr("Junction"), {}, QString())
          .withChoices([shared](const CommandState&) { return shared->junctionOptions(); })
          .withTooltip(QObject::tr("Where two profiles meet, to connect; a click near one in the view chooses it"))
          .withOnChange([shared](CommandState& state, const CommandContext& model) {
            chooseConnector(*shared, state);
            syncConnectorSide(*shared, state, model);
            syncConnectorPicker(*shared, state, true);
          }),
      choiceInput(kPart, QObject::tr("Connector"), {}, QString())
          .withOnChange([shared](CommandState& state, const CommandContext& model) {
            syncConnectorSide(*shared, state, model);
            syncConnectorPicker(*shared, state, false);
          })
          // A tile that opens the part picker (mitcad#427); a joint (mitcad#478)
          // is no library part: its name.
          .withChoiceTile([shared](const CommandState& state) {
            if (isJoint(state.choice(kPart))) {
              const Choices joints = jointChoices(shared->junction(state.choice(kJunction)));
              return ChoiceTile{QImage(), cmd::shownLabel(joints, state.choice(kPart)),
                                QObject::tr("Joinery: cut in the members")};
            }
            if (state.choice(kPart) == build::kNoConnection) {
              return ChoiceTile{QImage(), QObject::tr("None"),
                                QObject::tr("Takes away what joins the profiles, with its holes")};
            }
            if (state.choice(kPart) == kJoinedNow) {
              const QString name = str(connectionOf(shared->junction(state.choice(kJunction))), "name");
              return ChoiceTile{QImage(), name.isEmpty() ? QObject::tr("Connected") : name,
                                QObject::tr("What joins the profiles now")};
            }
            return partTile(*shared, state);
          })
          .withButton(kButtonText, buttonTip(),
                      [shared](const CommandState& state, const CommandContext&) {
                        if (PartPicker* picker = partPicker(*shared, true)) {
                          picker->ask(connectorRequest(*shared, state));
                        }
                      })
          .withChoices([shared](const CommandState& state) {
            Choices choices;
            const QJsonObject junction = shared->junction(state.choice(kJunction));
            if (junction.isEmpty()) {
              return choices;
            }
            if (isConnected(junction)) {
              choices.append({build::kNoConnection, QStringLiteral("None")});
              if (joinedNow(*shared, junction) == kJoinedNow) {
                choices.append({kJoinedNow, str(connectionOf(junction), "name")});
              }
            }
            for (const Part& part : shared->catalog.forJunction(junction)) {
              // A wood fastener without a row is sized from the members.
              choices.append({part.key, isWoodJunction(junction) && part.isWoodFastener()
                                            ? QObject::tr("%1 (sized from the members)").arg(part.label())
                                            : part.label()});
            }
            // A timber junction's joinery (mitcad#478).
            choices += jointChoices(junction);
            return choices;
          })
          // Each connector with the library's picture of it.
          .withChoiceImages([shared](const QString& key) {
            Part part;
            return shared->catalog.find(key, part) ? shared->thumbnail(part) : QImage();
          })
          .withTooltip(QObject::tr("The connector chosen; a click (or Enter) opens the component picker")),
      // A timber junction (mitcad#478): a wood fastener's count and size, a
      // joint's depth; the nuts and the end machining are the slots'.
      valueInput(QStringLiteral("count"), QObject::tr("Count"), ValueKind::Unitless, QStringLiteral("2")).withStepMinimum(1)
          .withVisible([shared](const CommandState& state) { return woodFastenerChosen(*shared, state); })
          .withTooltip(QObject::tr("How many screws or nails, in a row along the contact")),
      choiceInput(QStringLiteral("size"), QObject::tr("Size"), {{kAuto, QStringLiteral("Auto: from the members")}}, kAuto)
          .withChoices([shared](const CommandState& state) {
            // Auto in the interface language (mitcad#3938).
            Choices sizes{{kAuto, QCoreApplication::translate("Choice", "Auto: from the members")}};
            for (const QString& row : shared->catalog.rowsOf(state.choice(kPart))) {
              sizes.append({row, row});
            }
            return sizes;
          })
          .withVisible([shared](const CommandState& state) { return woodFastenerChosen(*shared, state); })
          .withTooltip(QObject::tr("The fastener's size, or Auto: sized from the members it joins")),
      checkInput(QStringLiteral("own_depth"), QObject::tr("Own Depth"), false)
          .withVisible([](const CommandState& state) { return isJoint(state.choice(kPart)); })
          .withTooltip(QObject::tr("Off: the joint's default depth, half and half for a half-lap, a third for a "
                                   "housing")),
      valueInput(QStringLiteral("depth"), QObject::tr("Depth"), ValueKind::Length, QStringLiteral("10 mm"))
          .withVisible([](const CommandState& state) {
            return isJoint(state.choice(kPart)) && state.checked(QStringLiteral("own_depth"));
          })
          .withTooltip(QObject::tr("The cut's depth")),
      checkInput(QStringLiteral("fasteners"), QObject::tr("With Nuts and Screws"), true)
          .withVisible([bringsParts](const CommandState& state) { return bringsParts(state); })
          .withTooltip(QObject::tr("The connector's nuts and screws placed with it")),
      checkInput(QStringLiteral("machining"), QObject::tr("With End Machining"), true)
          .withVisible([bringsParts](const CommandState& state) { return bringsParts(state); })
          .withTooltip(QObject::tr("The machining the connector needs cut into the profiles, such as a bore in "
                                   "an end")),
      // A slot connector's side and slot (mitcad#3654).
      checkInput(kFlip, QObject::tr("Flip"), false)
          .withViewKey(Qt::Key_F)
          .withVisible([shared](const CommandState& state) {
            return (slotConnectorChosen(*shared, state) || connectionPartChosen(*shared, state)) &&
                   state.object(kConnectorSide).value(QStringLiteral("flips")).toBool();
          })
          .withTooltip(
              QObject::tr("Puts the connector's legs, or a connection's cross hole, the other way round "
                          "(F over the view)")),
      checkInput(kConnectionMounted, QObject::tr("Delivered Mounted"), false)
          .withVisible([shared](const CommandState& state) {
            Part part;
            return shared->catalog.find(state.choice(kPart), part) && part.mountable;
          })
          .withTooltip(QObject::tr("On: the supplier mounts the connector in the profile, and the cut list gives the "
                                   "code for it")),
      choiceInput(kSlot, QObject::tr("Slot"), {{kSlotDefault, QCoreApplication::translate("Choice", "Default")}},
                  kSlotDefault)
          .withChoices(slotChoices)
          .withTabCycleFor([](const CommandState& state) {
            QStringList cycle;
            for (const auto& choice : slotChoices(state)) {
              cycle << choice.first;
            }
            return cycle;
          })
          .withVisible([shared](const CommandState& state) {
            return slotConnectorChosen(*shared, state) &&
                   state.object(kConnectorSide).value(QStringLiteral("slots")).toInt() >= 2;
          })
          .withTooltip(
              QObject::tr("Which slot of the side the connector goes on, or each (Tab steps it); Default: the first")),
      // Every junction like the one chosen, in one step (mitcad#7472).
      checkInput(kAllSimilar, QObject::tr("All Similar Junctions"), false)
          .withLabel([shared](const CommandState& state) {
            const qsizetype count = similarJunctions(*shared, shared->junction(state.choice(kJunction))).size() + 1;
            return QObject::tr("All Similar Junctions (%1)").arg(count);
          })
          .withVisible([shared](const CommandState& state) {
            return !similarJunctions(*shared, shared->junction(state.choice(kJunction))).isEmpty();
          })
          .withTooltip(QObject::tr("On: the same at every junction of this kind and these systems that is joined as "
                                   "this one")),
      checkInput(QStringLiteral("all_junctions"), QObject::tr("Show All Junctions"), false)
          .withTooltip(QObject::tr("Off: a profile's junctions show while the mouse is over it")),
  };
  def.enabled = [&context] { return build::hasBuildParts(context); };
  def.init = [shared](CommandState& state, const CommandContext& model) {
    shared->catalog.refresh(QStringLiteral("connector"), model);
    shared->refreshDesign(model);
    if (shared->junction(state.choice(kJunction)).isEmpty()) {
      state.setChoice(kJunction, nearestJunction(*shared, std::nullopt));
    }
    chooseConnector(*shared, state);
    syncConnectorSide(*shared, state, model);
    if (PartPicker* picker = pinnedPicker(*shared)) {
      picker->ask(connectorRequest(*shared, state));
    }
  };
  def.ended = pickerEnded(shared, def.id);
  def.inspect = [shared](const CommandState& state, const CommandContext& model) {
    Inspection result;
    if (state.items(QStringLiteral("at")).isEmpty()) {
      //: %1 a modifier's name: "Shift+click connects at once".
      result.viewHint = QObject::tr("Click a profile near a junction; %1+click connects at once").arg(shiftKey());
    }
    const QJsonObject junction = shared->junction(state.choice(kJunction));
    // The junctions with their parts, for the markers of the hover
    // (connectorMarkers); the chosen one's label first.
    QJsonArray junctions;
    for (const auto& option : shared->junctionOptions()) {
      const QJsonObject other = shared->junction(option.first);
      const std::optional<gp_Pnt> at = build::junctionPoint(other);
      if (!at) {
        continue;
      }
      QString shown = str(other, "kind");
      if (!other.value(QStringLiteral("connectors")).toArray().isEmpty()) {
        shown += QObject::tr(" (connected)");
      }
      if (option.first == state.choice(kJunction)) {
        shown = QStringLiteral("> ") + shown;
      }
      QJsonObject entry = marker(shown, *at);
      entry.insert(QStringLiteral("id"), option.first);
      QJsonArray parts;
      for (const char* side : {"a", "b"}) {
        parts.append(build::rootPath(str(other.value(QLatin1String(side)).toObject(), "occurrence"), model));
      }
      entry.insert(QStringLiteral("parts"), parts);
      junctions.append(entry);
    }
    result.report = {{QStringLiteral("junctions"), junctions}};
    if (junction.isEmpty()) {
      result.error = QObject::tr("No junctions: place profiles that meet first.");
      return result;
    }
    for (const char* side : {"a", "b"}) {
      const QString path = build::rootPath(str(junction.value(QLatin1String(side)).toObject(), "occurrence"), model);
      if (!path.isEmpty()) {
        result.highlights.append(SelectionItem{SelectKind::Component, QString(), QString(), QString(), path});
      }
    }
    QStringList notes;
    const QVector<Part> parts = shared->catalog.forJunction(junction, &notes);
    const Choices joints = jointChoices(junction);
    QStringList lines{QStringLiteral("<b>%1</b>").arg(build::junctionText(junction, model).toHtmlEscaped())};
    QStringList systems;
    for (const QJsonValue& system : junction.value(QStringLiteral("systems")).toArray()) {
      systems << (system.isString() ? system.toString()
                                    : QString::fromUtf8(QJsonDocument(system.toObject()).toJson(QJsonDocument::Compact)));
    }
    if (!systems.isEmpty()) {
      lines << QObject::tr("Systems: %1").arg(systems.join(QStringLiteral(", ")).toHtmlEscaped());
    }
    for (const Part& part : parts) {
      const QString shown = part.label().toHtmlEscaped();
      lines << (part.key == state.choice(kPart) ? QStringLiteral("<b>%1</b>").arg(shown) : shown);
    }
    // Not what does not fit (mitcad#8172).
    const auto quiet = [](const QString& note) {
      return QStringLiteral("<span style=\"color: %1\">%2</span>")
          .arg(themeColor(quietTextRole()).name(), note.toHtmlEscaped());
    };
    // At a connected junction the message is about the change it waits for.
    const bool otherMessage = isJoint(state.choice(kPart)) || state.choice(kPart) == build::kNoConnection ||
                              joinedAlready(*shared, state, junction);
    const JunctionSays says =
        junctionSays(notes, !parts.isEmpty() || !joints.isEmpty(), otherMessage, noConnectorFits());
    for (const QString& note : says.quiet) {
      lines << quiet(note);
    }
    QString preview;
    Part part;
    if (isWoodJunction(junction)) {
      // A timber junction (mitcad#478): the members' sections and the
      // joinery it takes.
      const QJsonObject sections =
          junction.value(QStringLiteral("wood")).toObject().value(QStringLiteral("sections")).toObject();
      const auto section = [&sections](const char* side) {
        const QJsonArray size = sections.value(QLatin1String(side)).toArray();
        return size.size() == 2 ? keptOnOneLine(QStringLiteral("%1 × %2 mm").arg(size[0].toDouble()).arg(size[1].toDouble()))
                                : QString();
      };
      lines << QObject::tr("Timber: %1 and %2").arg(section("a"), section("b"));
      for (const auto& joint : joints) {
        const QString shown = cmd::shownLabel(joints, joint.first).toHtmlEscaped();
        lines << (joint.first == state.choice(kPart) ? QStringLiteral("<b>%1</b>").arg(shown) : shown);
      }
    }
    if (isJoint(state.choice(kPart))) {
      // The joint's cuts (build_preview with `joint`).
      QJsonObject request = jointFields(state, junction);
      request.insert(QStringLiteral("query"), QStringLiteral("build_preview"));
      QJsonObject answer;
      try {
        answer = model.queryObject(request);
      } catch (const std::exception& error) {
        result.error = errorText(error);
      }
      // Each member's cut as the Cut List names it (mitcad#7789), and in the
      // reply's words for the log.
      QStringList shownCuts;
      QStringList cuts;
      for (const QJsonValue& value : answer.value(QStringLiteral("cuts")).toArray()) {
        const QJsonObject cut = value.toObject();
        const QString member = cmd::componentName(str(cut, "component"), model);
        shownCuts << QStringLiteral("%1: %2").arg(member, build::joineryText(cut, model.lengthFormat()));
        QStringList size;
        for (const QJsonValue& side : cut.value(QStringLiteral("size")).toArray()) {
          size << QString::number(side.toDouble(), 'f', 1);
        }
        cuts << QStringLiteral("%1 in %2 (%3 mm)")
                    .arg(str(cut, "kind"), member, size.join(QStringLiteral(" x ")));
      }
      lines << QObject::tr("Preview: %1").arg(shownCuts.isEmpty() ? QObject::tr("no cut")
                                                                    : shownCuts.join(QStringLiteral("; ")).toHtmlEscaped());
      if (result.error.isEmpty()) {
        result.error = problemsOf(answer);
      }
      const QStringList warnings = warningsOf(answer);
      for (const QString& warning : warnings) {
        lines << QStringLiteral("<span style=\"color: %1\">%2</span>")
                     .arg(warningColor().name(), warning.toHtmlEscaped());
      }
      preview = QStringLiteral(", preview %1: %2").arg(state.choice(kPart).mid(kJointPrefix.size()), cuts.join(QStringLiteral("; ")));
    } else if (joinedAlready(*shared, state, junction)) {
      // A connected junction as it is (mitcad#7472): waits for a change.
      result.error = QObject::tr("The profiles are joined this way already: choose another connection, or None to "
                                 "take it away.");
      result.asks = true;
    } else if (state.choice(kPart) == build::kNoConnection) {
      const int count = state.checked(kAllSimilar) ? static_cast<int>(similarJunctions(*shared, junction).size()) + 1 : 1;
      lines << QObject::tr("Takes away what joins the profiles at %n junction(s), with its holes", nullptr, count);
      result.hides = connectorPaths(*shared, state, junction);
      preview = QStringLiteral(", takes away %1 connection(s)").arg(count);
    } else if (parts.isEmpty() && joints.isEmpty()) {
      result.error = says.error;
    } else if (shared->catalog.find(state.choice(kPart), part) && (part.connection || state.checked(kAllSimilar))) {
      // A connection where it goes, or a connector at several junctions, as
      // the command would make them (mitcad#7472).
      QJsonObject fields = connectFields(state, junction, part);
      addReach(*shared, state, junction, fields);
      const Previewed shown = previewOf(fields, model);
      result.shape = shown.shape;
      result.error = shown.error;
      result.hides = connectorPaths(*shared, state, junction);
      const QJsonObject made = shown.answer.value(kConnection).toObject();
      result.notices = build::connectionNotices(made);
      const QJsonArray holes = made.value(QStringLiteral("holes")).toArray();
      if (const TopoDS_Shape outlines = build::holeOutlines(holes); !outlines.IsNull()) {
        result.coloredEdges.emplace_back(outlines, ColorRole::PreviewRemove);
      }
      const int junctionCount = static_cast<int>(fields.value(QStringLiteral("junctions")).toArray().size()) + 1;
      if (junctionCount > 1) {
        lines << QObject::tr("At %n junction(s)", nullptr, junctionCount);
      }
      if (result.error.isEmpty()) {
        lines << QObject::tr("Preview: %1").arg(build::connectionText(made, model.lengthFormat()).toHtmlEscaped());
      }
      preview = QStringLiteral(", preview %1 at %2 junction(s): %3 part(s), %4 hole(s)%5")
                    .arg(part.name)
                    .arg(junctionCount)
                    .arg(made.value(QStringLiteral("parts")).toArray().size())
                    .arg(holes.size())
                    .arg(result.notices.isEmpty()
                             ? QString()
                             : QStringLiteral(", warned: ") +
                                   logname::text(build::noticeTexts(result.notices).join(QLatin1Char(' '))));
    } else if (shared->catalog.find(state.choice(kPart), part)) {
      // The chosen connector where it goes, with its fasteners and the
      // machining it needs (build_preview of build_connect's fields).
      const QJsonObject fields = connectFields(state, junction, part);
      QJsonObject request = fields;
      request.insert(QStringLiteral("query"), QStringLiteral("build_preview"));
      QJsonObject answer;
      try {
        answer = model.queryObject(request);
      } catch (const std::exception& error) {
        result.error = errorText(error);
      }
      QJsonObject shapeRequest = fields;
      shapeRequest.insert(QStringLiteral("shape"), QStringLiteral("build_preview"));
      result.shape = model.analysisShape(shapeRequest);
      result.hides = connectorPaths(*shared, state, junction); // those it replaces
      QJsonArray markers;
      int fasteners = 0;
      for (const QJsonValue& value : answer.value(QStringLiteral("fasteners")).toArray()) {
        const QJsonObject fastener = value.toObject();
        // {frame, at}: the fastener's frame and the connector's frame it
        // goes on; of wood fasteners (mitcad#478) the frame's name and the
        // frame where it goes.
        const bool wood = fastener.value(QStringLiteral("at")).isObject();
        const build::Frame frame =
            build::frameOf(fastener.value(wood ? QStringLiteral("at") : QStringLiteral("frame")));
        if (frame.valid) {
          const QString at = wood ? QString() : str(fastener, "at");
          markers.append(marker(at.isEmpty() ? QObject::tr("fastener") : QObject::tr("fastener %1").arg(at), frame.origin));
          ++fasteners;
        }
      }
      // A wood fastener's size, from the members unless chosen, and the
      // warnings of its embedment and edge distances.
      const QJsonObject size = answer.value(QStringLiteral("size")).toObject();
      if (!size.isEmpty()) {
        lines << QObject::tr("Size %1 (%2)")
                     .arg(str(size, "config"),
                          keptOnOneLine(QStringLiteral("Ø%1 × %2 mm")
                                            .arg(size.value(QStringLiteral("diameter")).toDouble(), 0, 'g', 3)
                                            .arg(size.value(QStringLiteral("length")).toDouble(), 0, 'g', 4)));
      }
      // The fasteners that touch (mitcad#3655) are the panel's message, with
      // their places.
      result.notices = build::clashNotices(answer);
      const QStringList clashing = build::noticeTexts(result.notices);
      for (const QString& warning : warningsOf(answer)) {
        if (!clashing.contains(warning)) {
          lines << QStringLiteral("<span style=\"color: %1\">%2</span>")
                       .arg(warningColor().name(), warning.toHtmlEscaped());
        }
      }
      // The holes it machines: {component, at, point, diameter, depth, thread}.
      for (const QJsonValue& value : answer.value(QStringLiteral("machining")).toArray()) {
        const QJsonObject hole = value.toObject();
        if (const std::optional<gp_Pnt> point = pointFrom(hole.value(QStringLiteral("point")))) {
          const double diameter = hole.value(QStringLiteral("diameter")).toDouble();
          //: %1 is a hole's size: "Ø6.8 mm"
          markers.append(marker(QObject::tr("bore %1").arg(build::holeSizeText(diameter, kNaN, model.lengthFormat())), *point));
        }
      }
      result.report.insert(QStringLiteral("markers"), markers);
      const QJsonValue machining = answer.value(QStringLiteral("machining"));
      const QString holes = build::machiningText(machining, model.lengthFormat());
      lines << QObject::tr("Preview: %1, %n fastener(s)%2", nullptr, fasteners)
                   .arg(part.name.toHtmlEscaped(),
                        holes.isEmpty() ? QString() : QObject::tr(", machining %1").arg(holes.toHtmlEscaped()));
      // Its side and slot (mitcad#3654): which slot of how many, flipped.
      const int slotCount = answer.value(QStringLiteral("slots")).toInt();
      const int placed = static_cast<int>(answer.value(QStringLiteral("frames")).toArray().size());
      if (slotCount >= 2) {
        lines << (placed > 1 ? QObject::tr("On each of the %1 slots on this side").arg(slotCount)
                             : QObject::tr("On slot %1 of %2 on this side")
                                   .arg(answer.value(QStringLiteral("slot")).toInt())
                                   .arg(slotCount));
      }
      if (answer.value(kFlip).toBool()) {
        lines << QObject::tr("Flipped: its legs the other way round");
      }
      if (result.error.isEmpty()) {
        result.error = problemsOf(answer);
      }
      preview = QStringLiteral(", preview %1 with %2 fastener(s)%3")
                    .arg(part.name)
                    .arg(fasteners)
                    .arg(holes.isEmpty() ? QString() : QStringLiteral(", machining ") + holesLog(machining));
      // Its side for the logs (mitcad#3654): "slot 1 of 2 slot_x+_1, flip
      // off, leans 0,1,0", and how many connectors Each makes.
      if (!answer.value(QStringLiteral("slot_frame")).toString().isEmpty()) {
        const QJsonArray leans = answer.value(QStringLiteral("leans")).toArray();
        preview += QStringLiteral(", slot %1 of %2 %3, flip %4, leans %5")
                       .arg(answer.value(QStringLiteral("slot")).toInt())
                       .arg(slotCount)
                       .arg(str(answer, "slot_frame"),
                            answer.value(kFlip).toBool() ? QStringLiteral("on") : QStringLiteral("off"),
                            leans.size() == 3 ? QStringLiteral("%1,%2,%3")
                                                    .arg(std::lround(leans[0].toDouble()))
                                                    .arg(std::lround(leans[1].toDouble()))
                                                    .arg(std::lround(leans[2].toDouble()))
                                              : QStringLiteral("none"));
        if (placed > 1) {
          preview += QStringLiteral(", %1 connectors").arg(placed);
        }
      }
      if (!size.isEmpty()) {
        preview += QStringLiteral(", size %1").arg(str(size, "config"));
      }
    }
    result.text = lines.join(QStringLiteral("<br>"));
    result.log = QStringLiteral("junction %1 (%2): %3 fit%4")
                     .arg(str(junction, "id"), str(junction, "kind"))
                     .arg(parts.size())
                     .arg(preview);
    return result;
  };
  // The junctions show on the hover of their profiles (all of them with
  // Show All Junctions), the chosen one always; the connector's fasteners.
  def.hover = [](const SelectionItem& item, CommandState& state, const CommandContext&) {
    const QString occurrence = item.isValid() ? item.occurrence : QString();
    if (state.object(QStringLiteral("hover")).value(QStringLiteral("occurrence")).toString() == occurrence) {
      return false;
    }
    state.setObject(QStringLiteral("hover"), {{QStringLiteral("occurrence"), occurrence}});
    return true;
  };
  def.previewMarkersIn = [](const QJsonObject& report, const CommandState& state) {
    std::vector<PreviewMarker> markers = markersOf(report);
    const bool all = state.checked(QStringLiteral("all_junctions"));
    const QString hovered = state.object(QStringLiteral("hover")).value(QStringLiteral("occurrence")).toString();
    for (const QJsonValue& value : report.value(QStringLiteral("junctions")).toArray()) {
      const QJsonObject entry = value.toObject();
      bool shown = all || str(entry, "id") == state.choice(kJunction);
      for (const QJsonValue& part : entry.value(QStringLiteral("parts")).toArray()) {
        const QString path = part.toString();
        shown = shown || (!path.isEmpty() && !hovered.isEmpty() &&
                          (hovered == path || hovered.startsWith(path + QLatin1Char('/'))));
      }
      const std::optional<gp_Pnt> point = pointFrom(entry.value(QStringLiteral("point")));
      if (shown && point) {
        markers.push_back({str(entry, "label"), *point});
      }
    }
    return markers;
  };
  def.apply = [shared, &host](CommandState& state, const CommandContext& model) {
    const QJsonObject junction = shared->junction(state.choice(kJunction));
    Part part;
    const bool joint = !junction.isEmpty() && isJoint(state.choice(kPart));
    // None at a connected junction (mitcad#7472).
    const bool none = isConnected(junction) && state.choice(kPart) == build::kNoConnection;
    if (junction.isEmpty() || (!joint && !none && !shared->catalog.find(state.choice(kPart), part))) {
      host.showStatus(QObject::tr("Choose a junction and a connector."), NoticeLevel::Error);
      return false;
    }
    if (joinedAlready(*shared, state, junction)) {
      host.showStatus(QObject::tr("The profiles are joined this way already."), NoticeLevel::Information);
      return false;
    }
    QJsonObject command = joint  ? jointFields(state, junction)
                          : none ? QJsonObject{{kJunction, str(junction, "id")}, {QStringLiteral("disconnect"), true}}
                                 : connectFields(state, junction, part);
    if (!joint) {
      addReach(*shared, state, junction, command);
    }
    const int reached = static_cast<int>(command.value(QStringLiteral("junctions")).toArray().size()) + 1;
    command.insert(QStringLiteral("cmd"), QStringLiteral("build_connect"));
    QJsonObject result;
    if (!host.runModelCommand(command, &result)) {
      return false;
    }
    // A timber junction's warnings (embedment, edge distances; mitcad#478),
    // a slot connector's fasteners that touch (mitcad#3655).
    const QJsonArray clashes = part.connection ? build::connectionNotices(result) : build::clashNotices(result);
    const QStringList warnings = isWoodJunction(junction) ? warningsOf(result) : build::noticeTexts(clashes);
    if (none) {
      qInfo().noquote() << QStringLiteral("Connection taken away at %1 junction(s) like %2 (%3)")
                               .arg(reached)
                               .arg(str(junction, "id"), str(junction, "kind"));
    } else if (joint) {
      // Joinery (mitcad#478): the members cut, no part made.
      qInfo().noquote() << QStringLiteral("Connected %1 at junction %2 (%3): %4 cut(s)%5")
                               .arg(state.choice(kPart).mid(kJointPrefix.size()), str(junction, "id"),
                                    str(junction, "kind"))
                               .arg(result.value(QStringLiteral("cuts")).toArray().size())
                               .arg(warnings.isEmpty() ? QString() : QStringLiteral("; ") + logname::text(warnings.join(QStringLiteral("; "))));
    } else {
      const int count = result.value(QStringLiteral("count")).toInt(1);
      qInfo().noquote() << QStringLiteral("Connected %1 at junction %2 (%3) as %4: %5 added%6%7")
                               .arg(part.name, str(junction, "id"), str(junction, "kind"), str(result, "component"))
                               .arg(result.value(QStringLiteral("adds")).toArray().size())
                               .arg(sideText(command, count) +
                                    (reached > 1 ? QStringLiteral(", at %1 junctions").arg(reached) : QString()) +
                                    (command.contains(QStringLiteral("replace"))
                                         ? QStringLiteral(", in place of the one there")
                                         : QString()))
                               .arg(warnings.isEmpty() ? QString() : QStringLiteral("; ") + logname::text(warnings.join(QStringLiteral("; "))));
    }
    if (!warnings.isEmpty()) {
      host.showPlacedStatus(warnings.join(QLatin1Char(' ')), NoticeLevel::Warning, noticePlaces(clashes));
    }
    state.setItems(QStringLiteral("at"), {});
    state.setChecked(kAllSimilar, false);
    shared->catalog.refresh(QStringLiteral("connector"), model);
    shared->refreshDesign(model);
    // The next junction not connected yet.
    state.setChoice(kJunction, nearestJunction(*shared, build::junctionPoint(junction)));
    chooseConnector(*shared, state);
    syncConnectorSide(*shared, state, model);
    syncConnectorPicker(*shared, state, true);
    return true;
  };
  return def;
}

// --- Fasteners

// The connector of a picked part: itself, or the connector that added it
// (a nut, a screw).
std::optional<BuildPart> connectorOf(const Shared& shared, const CommandState& state) {
  const Selection& items = state.items(QStringLiteral("connector"));
  if (items.isEmpty()) {
    return std::nullopt;
  }
  const std::optional<BuildPart> picked = shared.partAt(items.first().occurrence);
  if (!picked) {
    return std::nullopt;
  }
  if (picked->role == QStringLiteral("connector") || picked->addedBy.isEmpty()) {
    return picked;
  }
  for (const BuildPart& part : shared.designParts()) {
    if (part.component == picked->addedBy) {
      return part;
    }
  }
  return picked;
}

// The connector's fasteners, by source and row: "<source>|<row>".
QHash<QString, QVector<BuildPart>> fastenersOf(const Shared& shared, const BuildPart& connector) {
  QHash<QString, QVector<BuildPart>> groups;
  for (const BuildPart& part : shared.designParts()) {
    if (part.addedBy == connector.component && part.role == QStringLiteral("fastener")) {
      groups[part.source + QLatin1Char('|') + part.config].append(part);
    }
  }
  return groups;
}

// The configuration rows of a source's library component (library_show),
// asked once per source.
Choices rowsOfSource(Shared& shared, const QString& source, const CommandContext& context) {
  {
    const std::lock_guard<std::mutex> lock(shared.mutex);
    const auto found = shared.rows.constFind(source);
    if (found != shared.rows.cend()) {
      return found.value();
    }
  }
  Choices rows;
  try {
    for (const QJsonValue& value : context.queryObject({{QStringLiteral("query"), QStringLiteral("library_parts")}})
                                       .value(QStringLiteral("parts"))
                                       .toArray()) {
      const QJsonObject entry = value.toObject();
      if (str(entry, "source") != source) {
        continue;
      }
      const QJsonObject record = entry.value(QStringLiteral("library")).toObject();
      const QJsonObject shown =
          libraryCommand(componentQuestion(str(record, "url"), {}, str(record, "rev"), str(record, "component")));
      for (const QJsonValue& component : shown.value(QStringLiteral("components")).toArray()) {
        if (str(component.toObject(), "id") != str(record, "component")) {
          continue;
        }
        for (const QJsonValue& row : component.toObject()
                                         .value(QStringLiteral("configurations"))
                                         .toObject()
                                         .value(QStringLiteral("rows"))
                                         .toArray()) {
          rows.append({str(row.toObject(), "name"), str(row.toObject(), "name")});
        }
      }
    }
  } catch (const std::exception&) {
    // Its own row then.
  }
  const std::lock_guard<std::mutex> lock(shared.mutex);
  shared.rows.insert(source, rows);
  return rows;
}

CommandDef fastenersCommand(const SharedPtr& shared, DocumentHost& host, const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("build.fasteners");
  def.name = QObject::tr("Fasteners");
  // Its whole name under its button, translated where a language's is long
  // (mitcad#2791).
  def.shortLabel = QCoreApplication::translate("RibbonLabel", "Fasteners");
  def.icon = QStringLiteral("build-fasteners");
  def.tooltip = QObject::tr("The nuts and screws of a connector: another size, taken off, or added again");
  def.keywords = {QStringLiteral("nut"), QStringLiteral("screw"), QStringLiteral("t-nut"), QStringLiteral("bolt"),
                  QStringLiteral("build")};
  const QString kFastener = QStringLiteral("fastener");
  const QString kSize = QStringLiteral("size");
  def.inputs = {
      selectionInput(QStringLiteral("connector"), QObject::tr("Connector"), kPartKinds, 1, 1)
          .withOnPick([shared, kFastener, kSize](const SelectionItem&, CommandState& state, const CommandContext&) {
            const std::optional<BuildPart> connector = connectorOf(*shared, state);
            const QHash<QString, QVector<BuildPart>> groups =
                connector ? fastenersOf(*shared, *connector) : QHash<QString, QVector<BuildPart>>();
            state.setChecked(QStringLiteral("with"), !groups.isEmpty() || !connector);
            if (!groups.isEmpty()) {
              const QString first = groups.keys().first();
              state.setChoice(kFastener, first);
              state.setChoice(kSize, first.section(QLatin1Char('|'), 1));
            }
          },
                      false)
          .withTooltip(QObject::tr("A connector, or one of its nuts or screws")),
      checkInput(QStringLiteral("with"), QObject::tr("With Nuts and Screws"), true)
          .withTooltip(QObject::tr("Off: they are taken off. On for a connector without them: they are put "
                                   "into it again")),
      choiceInput(kFastener, QObject::tr("Fastener"), {}, QString())
          .withChoices([shared](const CommandState& state) {
            Choices choices;
            if (const std::optional<BuildPart> connector = connectorOf(*shared, state)) {
              const QHash<QString, QVector<BuildPart>> groups = fastenersOf(*shared, *connector);
              for (auto it = groups.cbegin(); it != groups.cend(); ++it) {
                choices.append({it.key(), QStringLiteral("%1 x %2").arg(it.value().size()).arg(it.value().first().shownName())});
              }
            }
            return choices;
          })
          .withVisible([](const CommandState& state) { return state.checked(QStringLiteral("with")); })
          .withTooltip(QObject::tr("The connector's nuts or screws of one kind, to give another size")),
      choiceInput(kSize, QObject::tr("Size"), {}, QString())
          .withChoices([shared, &context, kFastener](const CommandState& state) {
            const QString source = state.choice(kFastener).section(QLatin1Char('|'), 0, 0);
            return source.isEmpty() ? Choices() : rowsOfSource(*shared, source, context);
          })
          .withVisible([](const CommandState& state) { return state.checked(QStringLiteral("with")); })
          .withTooltip(QObject::tr("The size every fastener of that kind takes, a row of its library component")),
  };
  def.enabled = [&context] { return build::hasBuildParts(context); };
  def.init = [shared](CommandState&, const CommandContext& model) { shared->refreshDesign(model); };
  def.inspect = [shared](const CommandState& state, const CommandContext&) {
    Inspection result;
    const std::optional<BuildPart> connector = connectorOf(*shared, state);
    if (!connector) {
      result.error = QObject::tr("Pick a connector of the Build tab.");
      return result;
    }
    QStringList lines{QStringLiteral("<b>%1</b>").arg(connector->shownName().toHtmlEscaped())};
    const QHash<QString, QVector<BuildPart>> groups = fastenersOf(*shared, *connector);
    for (auto it = groups.cbegin(); it != groups.cend(); ++it) {
      lines << QStringLiteral("%1 x %2").arg(it.value().size()).arg(it.value().first().shownName().toHtmlEscaped());
    }
    if (groups.isEmpty()) {
      lines << QObject::tr("No nuts or screws");
    }
    result.text = lines.join(QStringLiteral("<br>"));
    result.log = QStringLiteral("connector %1: %2 kind(s) of fastener").arg(connector->component).arg(groups.size());
    return result;
  };
  def.apply = [shared, &host, kFastener, kSize](CommandState& state, const CommandContext& model) {
    const std::optional<BuildPart> connector = connectorOf(*shared, state);
    if (!connector) {
      host.showStatus(QObject::tr("Pick a connector of the Build tab."), NoticeLevel::Error);
      return false;
    }
    const QHash<QString, QVector<BuildPart>> groups = fastenersOf(*shared, *connector);
    QJsonArray commands;
    if (!state.checked(QStringLiteral("with"))) {
      for (const QVector<BuildPart>& group : groups) {
        for (const BuildPart& fastener : group) {
          commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("build_remove")},
                                      {QStringLiteral("component"), fastener.component}});
        }
      }
    } else if (groups.isEmpty()) {
      // Put into the connector where it stands (mitcad#6316): removed and
      // connected again, it would lose its source when nothing else uses
      // it, and its Flip and Slot.
      commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("build_edit")},
                                  {QStringLiteral("component"), connector->component},
                                  {QStringLiteral("fasteners"), true}});
    } else {
      const QString size = state.choice(kSize);
      for (const BuildPart& fastener : groups.value(state.choice(kFastener))) {
        if (!size.isEmpty() && fastener.config != size) {
          commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("build_edit")},
                                      {QStringLiteral("component"), fastener.component},
                                      {QStringLiteral("config"), size}});
        }
      }
    }
    if (commands.isEmpty()) {
      return true; // nothing to change
    }
    const QString label = QObject::tr("Fasteners of %1").arg(connector->shownName());
    if (!host.runNamedModelCommands(commands, label)) {
      return false;
    }
    qInfo().noquote() << QStringLiteral("%1: %2 command(s)").arg(label).arg(commands.size());
    // Its fasteners that touch where they are now (mitcad#6316).
    if (state.checked(QStringLiteral("with"))) {
      build::warnOfClashes(host, model, QStringList{connector->component});
    }
    return true;
  };
  return def;
}

// --- Swap Fastener (mitcad#497; app/COMMANDS.md, "Swap Fastener")
//
// The fasteners selected made from another fastener where they are, in
// their joints and junctions (build_swap_fasteners, one undo step). Its
// Fastener offers the compatible ones: wood fasteners for wood screws and
// nails (with Size: Auto, sized from the members, or a row), the other
// fasteners of the first one's slot system for a connector's nuts and
// screws. In the view's context menu under BUILD for fasteners only.

const QString kSwapCommand = QStringLiteral("build.swap_fastener");
const QString kSwapItems = QStringLiteral("fasteners");
const QString kSlotFastenerRole = QStringLiteral("fastener");
// A fastener is small: a right-click on it may hit any of its items.
constexpr SelectFilter kFastenerKinds = SelectKind::Face | SelectKind::Body | SelectKind::Edge | SelectKind::Vertex;

// The fasteners the items belong to, each once (from the design's parts
// as read last).
QVector<BuildPart> swapTargets(const Shared& shared, const Selection& items) {
  QVector<BuildPart> found;
  for (const SelectionItem& item : items) {
    const std::optional<BuildPart> part = shared.partAt(item.occurrence);
    if (part && part->role == QStringLiteral("fastener") &&
        std::none_of(found.begin(), found.end(), [&part](const BuildPart& known) { return known.component == part->component; })) {
      found.append(*part);
    }
  }
  return found;
}

// The libraries' part a fastener of the design is made from (its source):
// a wood fastener's without its row, another's in its row.
std::optional<Part> sourcePart(const Shared& shared, const BuildPart& fastener) {
  for (const Part& part : woodFasteners(shared)) {
    if (!fastener.source.isEmpty() && part.source == fastener.source) {
      return part;
    }
  }
  for (const Part& part : shared.catalog.parts(kWoodRole)) {
    if (!fastener.source.isEmpty() && part.source == fastener.source) {
      return woodFastener(shared, woodKey(part));
    }
  }
  for (const Part& part : shared.catalog.parts(kSlotFastenerRole)) {
    if (!fastener.source.isEmpty() && part.source == fastener.source &&
        (part.config == fastener.config || fastener.config.isEmpty())) {
      return part;
    }
  }
  return std::nullopt;
}

// Whether the fasteners selected are wood screws and nails (a `wood`
// block, or driven at a junction of members).
bool swapsWood(const Shared& shared, const QVector<BuildPart>& targets) {
  if (targets.isEmpty()) {
    return true;
  }
  const std::optional<Part> part = sourcePart(shared, targets.first());
  return part ? part->isWoodFastener() : !str(targets.first().raw, "junction").isEmpty();
}

// What may replace the fasteners selected: wood fasteners for wood ones,
// else the other fasteners that share the first one's slot system.
QVector<Part> swapCandidates(const Shared& shared, const QVector<BuildPart>& targets) {
  if (swapsWood(shared, targets)) {
    return woodFasteners(shared);
  }
  const std::optional<Part> own = targets.isEmpty() ? std::nullopt : sourcePart(shared, targets.first());
  const QStringList systems = own ? own->systemText().split(QStringLiteral(", "), Qt::SkipEmptyParts) : QStringList();
  QVector<Part> candidates;
  for (const Part& part : shared.catalog.parts(kSlotFastenerRole)) {
    if (part.isWoodFastener()) {
      continue;
    }
    const QStringList theirs = part.systemText().split(QStringLiteral(", "), Qt::SkipEmptyParts);
    if (systems.isEmpty() || theirs.isEmpty() ||
        std::any_of(theirs.begin(), theirs.end(), [&systems](const QString& s) { return systems.contains(s); })) {
      candidates.append(part);
    }
  }
  return candidates;
}

std::optional<Part> swapPart(const Shared& shared, const CommandState& state) {
  for (const Part& part : swapCandidates(shared, swapTargets(shared, state.items(kSwapItems)))) {
    if (part.key == state.choice(kPart)) {
      return part;
    }
  }
  return std::nullopt;
}

// The selection read: Fastener stays when it fits, else the fasteners' own
// part (then Size alone changes them).
void followSwapSelection(Shared& shared, CommandState& state) {
  const QVector<BuildPart> targets = swapTargets(shared, state.items(kSwapItems));
  if (swapPart(shared, state)) {
    return;
  }
  const std::optional<Part> own = targets.isEmpty() ? std::nullopt : sourcePart(shared, targets.first());
  const QVector<Part> candidates = swapCandidates(shared, targets);
  state.setChoice(kPart, own ? own->key : candidates.isEmpty() ? QString() : candidates.first().key);
  state.setChoice(kWoodSize, kWoodAuto);
}

PickerRequest swapRequest(const Shared& shared, const CommandState& state) {
  PickerRequest request;
  request.command = kSwapCommand;
  request.title = QObject::tr("Swap Fastener");
  request.parts = pickerParts(swapCandidates(shared, swapTargets(shared, state.items(kSwapItems))));
  request.current = state.choice(kPart);
  return request;
}

CommandDef swapFastenerCommand(const SharedPtr& shared, DocumentHost& host, const CommandContext& context) {
  CommandDef def;
  def.id = kSwapCommand;
  def.name = QObject::tr("Swap Fastener");
  def.icon = QStringLiteral("build-fasteners");
  def.tooltip = QObject::tr("Replaces the fasteners selected with another fastener or size, where they are");
  def.keywords = {QStringLiteral("screw"), QStringLiteral("nail"), QStringLiteral("nut"), QStringLiteral("replace"),
                  QStringLiteral("fastener"), QStringLiteral("build")};
  def.okLabel = QObject::tr("Swap");
  // The view's context menu offers it for fasteners only (mitcad#494).
  def.offeredFor = [&context](const Selection& selection) {
    return !selection.isEmpty() && std::all_of(selection.begin(), selection.end(), [&context](const SelectionItem& item) {
      const std::optional<BuildPart> part = build::partOf(item, context);
      return part && part->role == QStringLiteral("fastener");
    });
  };
  def.inputs = {
      selectionInput(kSwapItems, QObject::tr("Fasteners"), kFastenerKinds, 1, 0)
          .withPickRule([](const CommandState&) { return kFastenerKinds; },
                        [shared](const SelectionItem& item, const CommandState&) {
                          const std::optional<BuildPart> part = shared->partAt(item.occurrence);
                          return part && part->role == QStringLiteral("fastener");
                        })
          .withOnPick([shared](const SelectionItem&, CommandState& state, const CommandContext&) {
            followSwapSelection(*shared, state);
            if (PartPicker* picker = shownPicker(*shared, kSwapCommand)) {
              picker->setParts(swapRequest(*shared, state).parts, state.choice(kPart));
            }
          })
          .withTooltip(QObject::tr("The fasteners to swap: wood screws and nails, or a connector's nuts and screws")),
      choiceInput(kPart, QObject::tr("Fastener"), {}, QString())
          .withChoices([shared](const CommandState& state) {
            Choices choices;
            for (const Part& part : swapCandidates(*shared, swapTargets(*shared, state.items(kSwapItems)))) {
              choices.append({part.key, part.config.isEmpty() || part.isWoodFastener()
                                            ? part.name
                                            : QStringLiteral("%1 (%2)").arg(part.name, part.config)});
            }
            return choices;
          })
          .withChoiceTile([shared](const CommandState& state) {
            const std::optional<Part> part = swapPart(*shared, state);
            if (!part) {
              return ChoiceTile{QImage(), QObject::tr("No fastener"), QString()};
            }
            return ChoiceTile{shared->thumbnail(*part),
                              part->config.isEmpty() ? part->name : QStringLiteral("%1 (%2)").arg(part->name, part->config),
                              part->isWoodFastener() ? QObject::tr("Wood fastener") : part->systemText()};
          })
          .withButton(kButtonText, buttonTip(),
                      [shared](const CommandState& state, const CommandContext&) {
                        if (PartPicker* picker = partPicker(*shared, true)) {
                          picker->ask(swapRequest(*shared, state));
                        }
                      })
          .withOnChange([shared](CommandState& state, const CommandContext&) {
            if (!woodRows(*shared, state.choice(kPart)).contains(state.choice(kWoodSize))) {
              state.setChoice(kWoodSize, kWoodAuto);
            }
            if (PartPicker* picker = shownPicker(*shared, kSwapCommand)) {
              picker->setCurrent(state.choice(kPart));
            }
          })
          .withTooltip(QObject::tr("The fastener they become; a click (or Enter) opens the component picker")),
      choiceInput(kWoodSize, QObject::tr("Size"), {{kWoodAuto, QStringLiteral("Auto: from the members")}}, kWoodAuto)
          .withVisible([shared](const CommandState& state) {
            const std::optional<Part> part = swapPart(*shared, state);
            return part && part->isWoodFastener();
          })
          .withChoices([shared](const CommandState& state) { return woodSizeChoices(*shared, state.choice(kPart)); })
          .withTooltip(QObject::tr("The fastener's size, or Auto: sized from the members each joins")),
  };
  def.enabled = [&context] {
    const QVector<BuildPart> parts = build::buildParts(context);
    return std::any_of(parts.begin(), parts.end(),
                       [](const BuildPart& part) { return part.role == QStringLiteral("fastener"); });
  };
  // The fasteners selected before it (the view's context menu) are its
  // Fasteners, read against the design as it is now.
  def.preselect = [shared](const Selection& selection, CommandState& state, const CommandContext& model) {
    shared->refreshDesign(model);
    Selection items;
    for (const SelectionItem& item : selection) {
      const std::optional<BuildPart> part = shared->partAt(item.occurrence);
      if (part && part->role == QStringLiteral("fastener") && kFastenerKinds.testFlag(item.kind)) {
        items.append(item);
      }
    }
    state.setItems(kSwapItems, items);
  };
  def.init = [shared](CommandState& state, const CommandContext& model) {
    shared->refreshDesign(model);
    shared->catalog.refresh(kWoodRole, model);
    shared->catalog.refresh(kSlotFastenerRole, model);
    followSwapSelection(*shared, state);
    qInfo().noquote() << QStringLiteral("BUILD swap fastener starts with %1 fastener(s), %2")
                             .arg(swapTargets(*shared, state.items(kSwapItems)).size())
                             .arg(state.choice(kPart));
    if (PartPicker* picker = pinnedPicker(*shared)) {
      picker->ask(swapRequest(*shared, state));
    }
  };
  def.ended = pickerEnded(shared, def.id);
  def.inspect = [shared](const CommandState& state, const CommandContext&) {
    Inspection result;
    const QVector<BuildPart> targets = swapTargets(*shared, state.items(kSwapItems));
    if (targets.isEmpty()) {
      result.error = QObject::tr("Select the fasteners to swap: wood screws and nails, or a connector's nuts and screws.");
      return result;
    }
    // What they are now, by kind: "2 × Wood screw 5x80".
    QStringList kinds;
    QHash<QString, int> counts;
    for (const BuildPart& part : targets) {
      const QString shown = part.designation.isEmpty() ? part.shownName() : part.designation;
      if (!counts.contains(shown)) {
        kinds << shown;
      }
      counts[shown] += 1;
    }
    QStringList now;
    for (const QString& kind : kinds) {
      now << QStringLiteral("%1 × %2").arg(counts.value(kind)).arg(kind);
    }
    const std::optional<Part> part = swapPart(*shared, state);
    const bool wood = swapsWood(*shared, targets);
    QString becomes = QObject::tr("no fastener of the libraries fits");
    if (part) {
      const QString size = state.choice(kWoodSize);
      becomes = !part->isWoodFastener() ? (part->config.isEmpty() ? part->name : QStringLiteral("%1 %2").arg(part->name, part->config))
                : size.isEmpty() || size == kWoodAuto ? QObject::tr("%1, sized from the members").arg(part->name)
                                                      : QStringLiteral("%1 %2").arg(part->name, size);
    }
    result.text = QStringLiteral("<b>%1</b><br>%2").arg(QObject::tr("%n fastener(s)", nullptr, static_cast<int>(targets.size())),
                                                        QObject::tr("%1 become %2").arg(now.join(QStringLiteral(", ")), becomes)
                                                            .toHtmlEscaped());
    if (!part) {
      result.error = QObject::tr("No %1 fastener in the libraries to swap them for.")
                         .arg(wood ? QObject::tr("wood") : QObject::tr("slot"));
    }
    result.log = QStringLiteral("swap %1 fastener(s) (%2, %3) for %4")
                     .arg(targets.size())
                     .arg(wood ? QStringLiteral("wood") : QStringLiteral("slot"), now.join(QStringLiteral(", ")), becomes);
    return result;
  };
  def.apply = [shared, &host](CommandState& state, const CommandContext& model) {
    const QVector<BuildPart> targets = swapTargets(*shared, state.items(kSwapItems));
    const std::optional<Part> part = swapPart(*shared, state);
    if (targets.isEmpty() || !part) {
      host.showStatus(QObject::tr("Select the fasteners to swap and the fastener they become."), NoticeLevel::Error);
      return false;
    }
    QJsonObject ref = part->ref();
    if (part->isWoodFastener()) {
      ref.remove(QStringLiteral("config"));
      const QString size = state.choice(kWoodSize);
      if (!size.isEmpty() && size != kWoodAuto) {
        ref.insert(QStringLiteral("config"), size);
      }
    }
    QJsonArray components;
    for (const BuildPart& target : targets) {
      components.append(target.component);
    }
    QJsonObject result;
    if (!host.runModelCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("build_swap_fasteners")},
                                          {kSwapItems, components},
                                          {QStringLiteral("part"), ref}},
                              &result)) {
      return false;
    }
    // The warnings of the new size (embedment, edges, ends; a connector's
    // fasteners that touch, with their places, mitcad#6316).
    const QStringList warnings = warningsOf(result);
    QStringList sizes;
    for (const QJsonValue& value : result.value(QStringLiteral("sizes")).toArray()) {
      const QString config = str(value.toObject(), "config");
      if (!config.isEmpty() && !sizes.contains(config)) {
        sizes << config;
      }
    }
    qInfo().noquote() << QStringLiteral("Swapped %1 fastener(s) for %2%3%4")
                             .arg(result.value(QStringLiteral("count")).toInt())
                             .arg(str(result, "designation"),
                                  sizes.isEmpty() ? QString() : QStringLiteral(" (%1)").arg(sizes.join(QStringLiteral(", "))),
                                  warnings.isEmpty() ? QString() : QStringLiteral("; ") + logname::text(warnings.join(QStringLiteral("; "))));
    if (!warnings.isEmpty()) {
      host.showPlacedStatus(warnings.join(QLatin1Char(' ')), NoticeLevel::Warning,
                            noticePlaces(build::clashNotices(result)));
    }
    shared->refreshDesign(model);
    logTimberSeating(*shared);
    shared->catalog.refresh(kWoodRole, model);
    return true;
  };
  return def;
}

// --- MODIFY: a part picked

QString partsText(const QVector<BuildPart>& parts) {
  QStringList names;
  for (const BuildPart& part : parts) {
    names << part.shownName();
  }
  return names.join(QStringLiteral(", "));
}

const Choices kLengthEdits = {{kTyped, QStringLiteral("Detached: this length")},
                              {QStringLiteral("face"), QStringLiteral("Bound: to the face")},
                              {QStringLiteral("centre"), QStringLiteral("Bound: to the center")},
                              {QStringLiteral("through"), QStringLiteral("Bound: through")},
                              {kToFace, QStringLiteral("Bound: to a face, plus an offset")},
                              {kMatch, QStringLiteral("Match target: as long as the profile it lies along")}};
// A profile placed in parallel (mitcad#2201): its length is the target's
// or typed, never bound; kept by the pick.
const QString kLengthParallel = QStringLiteral("parallel");

CommandDef lengthCommand(DocumentHost& host, const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("build.length");
  def.name = QObject::tr("Length");
  def.icon = QStringLiteral("build-length");
  def.tooltip = QObject::tr("Binds a component's length to the component it runs to, or makes it a number");
  def.keywords = {QStringLiteral("bind"), QStringLiteral("detach"), QStringLiteral("cut"), QStringLiteral("build")};
  const auto typed = [](const CommandState& state) { return state.choice(QStringLiteral("mode")) == kTyped; };
  const auto bound = [](const CommandState& state) {
    return state.choice(QStringLiteral("mode")) != kTyped && state.choice(QStringLiteral("mode")) != kMatch;
  };
  def.inputs = {
      selectionInput(kPart, QObject::tr("Component"), kPartKinds, 1, 1)
          .withOnPick([](const SelectionItem& item, CommandState& state, const CommandContext& model) {
            if (const std::optional<BuildPart> part = build::partOf(item, model)) {
              if (std::isfinite(part->length)) {
                state.setText(QStringLiteral("length"), cmd::lengthText(part->length, model));
                state.setValue(QStringLiteral("length"), kNaN);
              }
              // In parallel (mitcad#2201): the target's length or typed.
              const QJsonObject parallel = part->raw.value(kParallel).toObject();
              state.setChecked(kLengthParallel, !parallel.isEmpty());
              if (!parallel.isEmpty()) {
                state.setChoice(QStringLiteral("mode"), str(parallel, "length") == kMatch ? kMatch : kTyped);
                qInfo().noquote() << QStringLiteral("BUILD length of %1: in parallel, %2")
                                         .arg(part->component, str(parallel, "length"));
                return;
              }
              const QString mode = str(part->bound, "mode");
              state.setChoice(QStringLiteral("mode"), part->bound.isEmpty() ? kTyped : (mode.isEmpty() ? QStringLiteral("face") : mode));
              // A length to a face keeps its offset (mitcad#1630).
              const QJsonValue add = part->bound.value(QStringLiteral("add"));
              if (mode == kToFace && add.isDouble()) {
                state.setText(kLengthOffset, cmd::lengthText(add.toDouble(), model));
                state.setValue(kLengthOffset, kNaN);
              }
            }
          },
                      false)
          // A component selected before the command shows its mode too
          // (mitcad#3168).
          .withOnPickPreselected()
          .withTooltip(QObject::tr("The Build component whose length is bound or detached")),
      choiceInput(QStringLiteral("mode"), QObject::tr("Length"), kLengthEdits, kTyped)
          // A profile placed in parallel: the target's length or typed;
          // Match target for no other part (mitcad#2201).
          .withChoiceOffered([](const CommandState& state, const QString& mode) {
            return state.checked(kLengthParallel) ? (mode == kMatch || mode == kTyped) : mode != kMatch;
          })
          .withTooltip(QObject::tr("Detached: a number. Bound: it follows the face it runs to when that moves")),
      valueInput(QStringLiteral("length"), QObject::tr("Value"), ValueKind::Length, QStringLiteral("500 mm"))
          .withVisible(typed)
          .withTooltip(QObject::tr("The detached component's length, from End A to End B")),
      // To a face (mitcad#1630) also a plane anywhere; the auto modes a face.
      selectionInput(QStringLiteral("target"), QObject::tr("Bound To"), SelectKind::Face | SelectKind::Plane, 0, 1)
          .withVisible(bound)
          .withPickRule(
              [](const CommandState& state) {
                return state.choice(QStringLiteral("mode")) == kToFace
                           ? SelectFilter(SelectKind::Face | SelectKind::Plane)
                           : SelectFilter(SelectKind::Face);
              },
              [](const SelectionItem&, const CommandState&) { return true; })
          .withTooltip(QObject::tr("The face the length runs to; none: the one it is bound to now"))
          .withActiveAfterPreselection(), // after a bound component selected before (mitcad#3168)
      valueInput(kLengthOffset, QObject::tr("Face Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withVisible([](const CommandState& state) { return state.choice(QStringLiteral("mode")) == kToFace; })
          .withTooltip(QObject::tr("How far past the face's plane the component ends; negative ends it short")),
  };
  def.enabled = [&context] { return build::hasBuildParts(context); };
  def.inspect = [](const CommandState& state, const CommandContext& model) {
    Inspection result;
    const QVector<BuildPart> parts = build::partsOf(state.items(kPart), model);
    if (parts.isEmpty()) {
      result.error = QObject::tr("Pick a component of the Build tab.");
      return result;
    }
    const BuildPart& part = parts.first();
    QStringList lines{QStringLiteral("<b>%1</b>").arg(part.shownName().toHtmlEscaped())};
    if (std::isfinite(part.length)) {
      lines << QObject::tr("Length %1 mm").arg(part.length, 0, 'f', 1);
    }
    if (const QString trimmed = trimmedText(part); !trimmed.isEmpty()) {
      lines << trimmed; // mitcad#8196
    }
    // In parallel (mitcad#2201): the target's length or a number.
    const QJsonObject parallel = part.raw.value(kParallel).toObject();
    if (!parallel.isEmpty()) {
      lines << (str(parallel, "length") == kMatch ? QObject::tr("Matches the profile it lies along")
                                                  : QObject::tr("A number (typed)"));
      result.text = lines.join(QStringLiteral("<br>"));
      result.log = QStringLiteral("%1: %2 mm, parallel, %3")
                       .arg(part.component, QString::number(part.length, 'f', 2), str(parallel, "length"));
      return result;
    }
    if (!part.bound.isEmpty()) {
      const QJsonObject to = part.bound.value(QStringLiteral("to")).toObject();
      lines << QObject::tr("Bound (%1) to %2").arg(str(part.bound, "mode"), targetText(to, model).toHtmlEscaped());
      // A length to a face's offset past it (mitcad#1630).
      const double add = part.bound.value(QStringLiteral("add")).toDouble();
      if (str(part.bound, "mode") == kToFace && std::abs(add) > 1e-9) {
        lines << QObject::tr("Offset %1 mm").arg(add, 0, 'f', 1);
      }
      if (const std::optional<SelectionItem> target = build::itemOfTarget(to, model)) {
        result.highlights.append(*target);
      }
    } else {
      lines << QObject::tr("A number (detached)");
    }
    result.text = lines.join(QStringLiteral("<br>"));
    result.log = QStringLiteral("%1: %2 mm, %3").arg(part.component, QString::number(part.length, 'f', 2),
                                                     part.bound.isEmpty() ? QStringLiteral("detached")
                                                                          : QStringLiteral("bound ") + str(part.bound, "mode"));
    return result;
  };
  def.apply = [&host](CommandState& state, const CommandContext& model) {
    const QVector<BuildPart> parts = build::partsOf(state.items(kPart), model);
    if (parts.isEmpty()) {
      host.showStatus(QObject::tr("Pick a component of the Build tab."), NoticeLevel::Error);
      return false;
    }
    const BuildPart& part = parts.first();
    const QString mode = state.choice(QStringLiteral("mode"));
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("build_edit")}, {QStringLiteral("component"), part.component}};
    if (mode == kTyped) {
      command.insert(QStringLiteral("length"), state.expression(QStringLiteral("length")));
    } else if (mode == kMatch) {
      // In parallel: the target's length again (mitcad#2201).
      command.insert(QStringLiteral("length"), QJsonObject{{kMatch, QStringLiteral("target")}});
    } else {
      QJsonObject bind;
      const Selection& targets = state.items(QStringLiteral("target"));
      if (!targets.isEmpty() && mode == kToFace) {
        // To a face (mitcad#1630): a plane above the host as a fixed one.
        QString problem;
        const std::optional<QJsonObject> face = faceTargetOf(targets.first(), model, problem);
        if (!face) {
          host.showStatus(problem, NoticeLevel::Error);
          return false;
        }
        bind = *face;
      } else if (!targets.isEmpty()) {
        const std::optional<QString> path = build::pathFromHost(targets.first(), model);
        if (!path) {
          host.showStatus(QObject::tr("%1 is not in %2, where the Build tab places components.").arg(model.itemText(targets.first()), build::buildHost(model).name), NoticeLevel::Error);
          return false;
        }
        bind.insert(QStringLiteral("geometry"), targets.first().reference());
        if (!path->isEmpty()) {
          bind.insert(QStringLiteral("occurrence"), *path);
        }
      } else {
        bind = part.bound.value(QStringLiteral("to")).toObject();
      }
      if (bind.isEmpty()) {
        host.showStatus(QObject::tr("Pick the face %1's length runs to.").arg(part.shownName()), NoticeLevel::Error);
        return false;
      }
      if (mode == kToFace) {
        const QString offset = state.expression(kLengthOffset);
        command.insert(QStringLiteral("length"),
                       QJsonObject{{QStringLiteral("mode"), kToFace},
                                   {QStringLiteral("face"), bind},
                                   {QStringLiteral("offset"), offset.isEmpty() ? QStringLiteral("0 mm") : offset}});
      } else {
        command.insert(QStringLiteral("length"), QJsonObject{{QStringLiteral("bind"), bind},
                                                             {QStringLiteral("mode"), mode},
                                                             {QStringLiteral("add"), 0}});
      }
    }
    QJsonObject result;
    if (!host.runModelCommand(command, &result)) {
      return false;
    }
    qInfo().noquote() << QStringLiteral("Length of %1: %2").arg(part.shownName(),
                                                               mode == kTyped   ? state.expression(QStringLiteral("length"))
                                                               : mode == kMatch ? QStringLiteral("matches the target")
                                                                                : QStringLiteral("bound, ") + mode);
    return true;
  };
  return def;
}

// The end of a part a pick is nearer to: its end face's name, else where
// the click was along the part (end A at z = 0 of its component).
QString endOfPick(const SelectionItem& item, const BuildPart& part) {
  if (item.name.endsWith(QStringLiteral(":end_b"))) {
    return QStringLiteral("b");
  }
  if (item.name.endsWith(QStringLiteral(":end_a"))) {
    return QStringLiteral("a");
  }
  if (item.at && std::isfinite(part.length)) {
    return (*item.at)[2] > part.length / 2.0 ? QStringLiteral("b") : QStringLiteral("a");
  }
  return QStringLiteral("a");
}

// The ends of the profiles and the ends they meet (mitcad#1940, the
// build_end_meets query): of `component`'s ends the end each meets, of the
// others where they are; every end where it is without `component`.
const QString kEndMeets = QStringLiteral("end_meets");

QJsonArray endMeets(const CommandContext& model, const QString& component) {
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("build_end_meets")}};
  if (component.isEmpty()) {
    query.insert(QStringLiteral("meets"), false);
  } else {
    query.insert(QStringLiteral("component"), component);
  }
  try {
    return model.queryObject(query).value(QStringLiteral("ends")).toArray();
  } catch (const std::exception&) {
    return {};
  }
}

// Keeps the picked part's ends in the state, so that the inputs that
// follow them (About's turns, Also the Component It Meets) read no model.
void keepEndMeets(CommandState& state, const CommandContext& model, const QString& component) {
  state.setObject(kEndMeets, {{QStringLiteral("component"), component},
                              {QStringLiteral("ends"), endMeets(model, component)}});
}

// The kept entry of the part's chosen end; empty when none is kept.
QJsonObject chosenEnd(const CommandState& state) {
  const QJsonObject kept = state.object(kEndMeets);
  const QString component = str(kept, "component");
  for (const QJsonValue& value : kept.value(QStringLiteral("ends")).toArray()) {
    const QJsonObject end = value.toObject();
    if (str(end, "component") == component && str(end, "end") == state.choice(QStringLiteral("end"))) {
      return end;
    }
  }
  return {};
}

// The end the chosen end meets in a corner (its `meets`); empty: none.
QJsonObject meetsOf(const CommandState& state) {
  return chosenEnd(state).value(QStringLiteral("meets")).toObject();
}

// The joint the chosen end is in, an L or a T, with its condition
// (mitcad#2200, build_end_meets' `joint`); empty: none.
QJsonObject jointOf(const CommandState& state) {
  return chosenEnd(state).value(QStringLiteral("joint")).toObject();
}

// The member the chosen end can be coped to, or is (mitcad#7286,
// build_end_meets' `cope`); empty: it comes to none.
QJsonObject copeOf(const CommandState& state) {
  return chosenEnd(state).value(QStringLiteral("cope")).toObject();
}

bool isCoped(const QJsonObject& cope) { return cope.value(QStringLiteral("coped")).toBool(); }

// Joint (mitcad#2200): the condition to give the chosen end's joint, as icon
// buttons, their labels the tooltips; As it is leaves it. The choice stays
// for the next end picked; the ones that fit the joint's kind are offered.
const QString kJoint = QStringLiteral("joint");
const QString kJointKeep = QStringLiteral("keep");
const QString kJointMitre = QStringLiteral("mitre");
const QString kJointButt = QStringLiteral("butt");
const QString kJointSquare = QStringLiteral("square");
const QString kJointNear = QStringLiteral("near_side");
const QString kJointFar = QStringLiteral("far_side");
const QString kJointCope = QStringLiteral("cope");
const Choices kJoints = {
    {kJointKeep, QStringLiteral("As it is")},
    {kJointMitre, QStringLiteral("Miter: both ends cut on the bisector, to the outer corner")},
    {kJointButt, QStringLiteral("Butt: one runs through to the outer corner, the other stops at its side")},
    {kJointSquare, QStringLiteral("Square: as drawn")},
    {kJointNear, QStringLiteral("Near Side: to the side of the component it meets")},
    {kJointFar, QStringLiteral("Far Side: through to the far side of the component it meets")},
    {kJointCope, QStringLiteral("Cope: cut to the outer surface of the component it meets")}};
// (InputDef::choiceListNames, as kPlaceNames.)
const QHash<QString, QString> kJointNames = {
    {kJointMitre, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Miter"))},
    {kJointButt, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Butt"))},
    {kJointSquare, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Square"))},
    {kJointNear, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Near Side"))},
    {kJointFar, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Far Side"))},
    {kJointCope, QString::fromLatin1(QT_TRANSLATE_NOOP("Choice", "Cope"))}};
const QHash<QString, QString> kJointIcons = {{kJointKeep, QStringLiteral("build-joint-keep")},
                                             {kJointMitre, QStringLiteral("build-joint-mitre")},
                                             {kJointButt, QStringLiteral("build-joint-butt")},
                                             {kJointSquare, QStringLiteral("build-joint-square")},
                                             {kJointNear, QStringLiteral("build-joint-near-side")},
                                             {kJointFar, QStringLiteral("build-joint-far-side")},
                                             {kJointCope, QStringLiteral("build-joint-cope")}};
// The room a cope leaves for the weld (mitcad#7286).
const QString kJointGap = QStringLiteral("joint_gap");
// A butt's profile that runs through: as it is, this one or the other.
const QString kJointThrough = QStringLiteral("joint_through");
const QString kThroughThis = QStringLiteral("this");
const QString kThroughOther = QStringLiteral("other");
const Choices kJointThroughs = {{kJointKeep, QStringLiteral("As it is")},
                                {kThroughThis, QStringLiteral("This component")},
                                {kThroughOther, QStringLiteral("The component it meets")}};

// Whether the chosen end's joint keeps a condition: both profiles along
// sketch lines.
bool keepsJoint(const CommandState& state) {
  const QJsonObject joint = jointOf(state);
  return !joint.isEmpty() && str(joint, "problem").isEmpty();
}

// Whether Joint has something to choose for the chosen end: a joint kept, or
// a member it can be coped to, also one whose axis it passes beside.
bool takesJoint(const CommandState& state) {
  const QJsonObject cope = copeOf(state);
  return keepsJoint(state) || (!cope.isEmpty() && (isCoped(cope) || str(cope, "problem").isEmpty()));
}

// Whether a joint condition fits the chosen end's joint: an L takes Miter,
// Butt and Square, a T Near Side, Far Side and Square, both of them and an
// end beside another member's axis Cope.
bool jointFits(const CommandState& state, const QString& condition) {
  if (condition == kJointKeep) {
    return true;
  }
  if (condition == kJointCope) {
    return !copeOf(state).isEmpty();
  }
  if (!keepsJoint(state)) {
    return condition == kJointSquare && isCoped(copeOf(state));
  }
  if (condition == kJointSquare) {
    return true;
  }
  const bool l = str(jointOf(state), "kind") == QStringLiteral("L");
  return l ? (condition == kJointMitre || condition == kJointButt) : (condition == kJointNear || condition == kJointFar);
}

// Whether OK sets the joint's condition: one is chosen, and it fits.
bool setsJoint(const CommandState& state) {
  const QString condition = state.choice(kJoint);
  return takesJoint(state) && !condition.isEmpty() && condition != kJointKeep && jointFits(state, condition);
}

// Whether OK copes the chosen end.
bool setsCope(const CommandState& state) { return state.choice(kJoint) == kJointCope && setsJoint(state); }

// A condition in the panel's words.
QString conditionText(const QString& condition) {
  if (condition == kJointMitre) {
    return QObject::tr("Miter");
  }
  if (condition == kJointButt) {
    return QObject::tr("Butt");
  }
  if (condition == kJointNear) {
    return QObject::tr("Near Side");
  }
  if (condition == kJointFar) {
    return QObject::tr("Far Side");
  }
  if (condition == kJointCope) {
    return QObject::tr("Cope");
  }
  return QObject::tr("Square");
}

// Whether Also the Component It Meets can be taken: an end meets this one
// and its shared miter would not be refused.
bool sharesMitre(const CommandState& state) {
  const QJsonObject meets = meetsOf(state);
  return !meets.isEmpty() && meets.value(QStringLiteral("problem")).toString().isEmpty() && !setsJoint(state);
}

// About's options: turns relative to what the end meets, the cut leaning
// towards it first; the part's own axes for an end that meets nothing.
QVector<QPair<QString, QString>> tiltChoices(const CommandState& state) {
  const QJsonObject meets = meetsOf(state);
  QVector<QPair<QString, QString>> options;
  if (meets.isEmpty()) {
    for (const auto& [value, label] : kTilts) {
      options.append({value, QCoreApplication::translate("Choice", label.toUtf8().constData())});
    }
    return options;
  }
  const QJsonArray across = meets.value(QStringLiteral("across")).toArray();
  const QVector<QPair<QString, QString>> turns = {
      {str(meets, "tilt"), QObject::tr("Towards the component it meets")},
      {str(meets, "away"), QObject::tr("Away from the component it meets")},
      {across.at(0).toString(), QObject::tr("Across the corner, one way")},
      {across.at(1).toString(), QObject::tr("Across the corner, the other way")}};
  for (const auto& turn : turns) {
    const bool listed = std::any_of(options.begin(), options.end(),
                                    [&turn](const auto& option) { return option.first == turn.first; });
    if (!turn.first.isEmpty() && !listed) {
      options.append(turn);
    }
  }
  return options;
}

// The chosen tilt's label as About shows it.
QString tiltText(const CommandState& state) {
  const QString tilt = state.choice(QStringLiteral("tilt"));
  for (const auto& [value, label] : tiltChoices(state)) {
    if (value == tilt) {
      return label;
    }
  }
  return tilt;
}

// About follows the chosen end: its cut's own tilt, else for an end that
// meets another one the turn towards it.
void followEnd(const BuildPart& part, CommandState& state) {
  const QJsonObject cut = part.ends.value(state.choice(QStringLiteral("end"))).toObject();
  if (!str(cut, "tilt").isEmpty()) {
    state.setChoice(QStringLiteral("tilt"), str(cut, "tilt"));
  } else if (!meetsOf(state).isEmpty()) {
    state.setChoice(QStringLiteral("tilt"), str(meetsOf(state), "tilt"));
  }
  if (!sharesMitre(state)) {
    state.setChecked(QStringLiteral("shared"), false);
  }
  // A coped end's own gap; else the one typed stays for the next end.
  if (const QJsonObject cope = copeOf(state); isCoped(cope)) {
    state.setText(kJointGap, QStringLiteral("%1 mm").arg(cmd::number(cope.value(QStringLiteral("gap")).toDouble())));
  }
}

CommandDef endsCommand(DocumentHost& host, const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("build.ends");
  def.name = QObject::tr("Ends");
  def.icon = QStringLiteral("build-ends");
  def.tooltip = QObject::tr("A component's end cut: a miter's angle and the axis it turns about, or a cope");
  def.keywords = {QStringLiteral("mitre"), QStringLiteral("miter"), QStringLiteral("angle"), QStringLiteral("cut"),
                  QStringLiteral("bore"), QStringLiteral("tap"), QStringLiteral("machining"), QStringLiteral("build"),
                  QStringLiteral("cope"), QStringLiteral("notch"), QStringLiteral("saddle")};
  const Choices kMachining = {{QStringLiteral("keep"), QStringLiteral("As it is")},
                              {QStringLiteral("bore"), QStringLiteral("A bore")},
                              {QStringLiteral("none"), QStringLiteral("None")}};
  const auto bore = [](const CommandState& state) { return state.choice(QStringLiteral("machining")) == QStringLiteral("bore"); };
  // The shared miter's angle and tilt are the corner's (mitcad#1940); a
  // joint's condition makes its own cuts (mitcad#2200).
  const auto ownCut = [](const CommandState& state) {
    return !state.checked(QStringLiteral("shared")) && !setsJoint(state);
  };
  def.inputs = {
      // None needed to inspect (mitcad#1940): the ends' labels and the
      // view's hint show before the pick; Apply still asks for one.
      selectionInput(kPart, QObject::tr("Component"), kPartKinds, 0, 1)
          .withOnPick([](const SelectionItem& item, CommandState& state, const CommandContext& model) {
            if (const std::optional<BuildPart> part = build::partOf(item, model)) {
              // The end nearer the click (its A or B label in the view).
              const QString end = endOfPick(item, *part);
              state.setChoice(QStringLiteral("end"), end);
              keepEndMeets(state, model, part->component);
              followEnd(*part, state);
              const QJsonObject meets = meetsOf(state);
              qInfo().noquote() << QStringLiteral("BUILD ends of %1: end %2 picked, %3")
                                       .arg(part->component, end,
                                            meets.isEmpty() ? QStringLiteral("meets no end")
                                                            : QStringLiteral("meets end %1 of %2")
                                                                  .arg(str(meets, "end"), str(meets, "component")));
              // The joint it is in and its condition (mitcad#2200).
              const QJsonObject joint = jointOf(state);
              if (!joint.isEmpty()) {
                qInfo().noquote() << QStringLiteral("BUILD ends of %1: end %2 in %3 with %4: %5%6%7")
                                         .arg(part->component, end, str(joint, "kind"), str(joint, "component"),
                                              str(joint, "condition"),
                                              str(joint, "through").isEmpty()
                                                  ? QString()
                                                  : QStringLiteral(", %1 runs through").arg(str(joint, "through")),
                                              str(joint, "problem").isEmpty() ? QString()
                                                                              : QStringLiteral(" (not kept)"));
              }
            }
          },
                      false)
          // Shift + click applies the panel's values to the end at once
          // (mitcad#2200, as BUILD's placements, mitcad#451).
          .withShiftClickApplies()
          //: %1 a modifier's name: "Shift+click applies at once".
          .withTooltip(
              QObject::tr("Near the end to cut: the ends show A and B; %1+click applies at once").arg(shiftKey())),
      choiceInput(QStringLiteral("end"), QObject::tr("End"), kEnds, QStringLiteral("a"))
          .withTooltip(QObject::tr("The component's end the cut and the machining are for; the click chooses it"))
          .withOnChange([](CommandState& state, const CommandContext& model) {
            const QVector<BuildPart> parts = build::partsOf(state.items(kPart), model);
            if (!parts.isEmpty()) {
              followEnd(parts.first(), state);
            }
          }),
      // The joint's condition (mitcad#2200): for an end of a profile along a
      // sketch line meeting another one in an L or a T.
      choiceInput(kJoint, QObject::tr("Joint"), kJoints, kJointKeep)
          .withChoiceIcons(kJointIcons)
          .withChoiceListNames(kJointNames)
          .withChoiceOffered(
              [](const CommandState& state, const QString& value) { return jointFits(state, value); })
          .withVisible(takesJoint)
          .withTooltip(QObject::tr("The condition kept with the joint; the ends follow when the lines move")),
      choiceInput(kJointThrough, QObject::tr("Runs Through"), kJointThroughs, kJointKeep)
          .withVisible([](const CommandState& state) {
            return setsJoint(state) && state.choice(kJoint) == kJointButt;
          })
          .withTooltip(QObject::tr("The component that runs through to the outer corner; As it is keeps it")),
      valueInput(kJointGap, QObject::tr("Gap"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withVisible(setsCope)
          .withTooltip(QObject::tr("The room left for the weld, the same all round the coped end")),
      valueInput(QStringLiteral("angle"), QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("45 deg"))
          .withTooltip(QObject::tr("From square, 0 up to 90 degrees"))
          .withEnabled(ownCut),
      choiceInput(QStringLiteral("tilt"), QObject::tr("About"), kTilts, QStringLiteral("x"))
          .withChoices(tiltChoices)
          .withTooltip(QObject::tr("Which way the cut leans; the arrow in the view shows it"))
          .withEnabled(ownCut),
      checkInput(QStringLiteral("shared"), QObject::tr("Also the Component It Meets"), false)
          .withTooltip(QObject::tr("Both ends cut on the bisector, as a corner placement does"))
          .withEnabled(sharesMitre),
      // End machining (build_edit's `machining`): a bore in this end.
      choiceInput(QStringLiteral("machining"), QObject::tr("End Machining"), kMachining, QStringLiteral("keep"))
          .withHeading(QObject::tr("End machining"))
          .withTooltip(QObject::tr("A bore in the chosen end, tapped when a thread is given; None takes the end "
                                   "machining away")),
      valueInput(QStringLiteral("bore_diameter"), QObject::tr("Diameter"), ValueKind::Length, QStringLiteral("6.8 mm"))
          .withVisible(bore)
          .withTooltip(QObject::tr("The bore's diameter; for a thread, its tap drill's")),
      valueInput(QStringLiteral("bore_depth"), QObject::tr("Depth"), ValueKind::Length, QStringLiteral("15 mm"))
          .withVisible(bore)
          .withTooltip(QObject::tr("How deep the bore goes into the end, from its end face")),
      textInput(QStringLiteral("bore_thread"), QObject::tr("Thread"), QStringLiteral("M8"))
          .withVisible(bore)
          .withTooltip(QObject::tr("Empty: a plain bore")),
  };
  def.enabled = [&context] { return build::hasBuildParts(context); };
  // The panel stays for the next end, its Joint as chosen (mitcad#2200).
  def.repeats = true;
  // The ends' A and B labels (mitcad#1940): every profile's while the
  // panel is open, the picked one's as End A and End B (mitcad#6293), the
  // chosen end's marked.
  def.previewMarkers = markersOf;
  def.inspect = [](const CommandState& state, const CommandContext& model) {
    Inspection result;
    const QVector<BuildPart> parts = build::partsOf(state.items(kPart), model);
    const QString picked = parts.isEmpty() ? QString() : parts.first().component;
    QJsonArray markers;
    const QJsonArray ends = endMeets(model, QString());
    for (const QJsonValue& value : ends) {
      const QJsonObject end = value.toObject();
      const std::optional<gp_Pnt> point = pointFrom(end.value(QStringLiteral("point")));
      if (!point) {
        continue;
      }
      // The picked component's by the End choice's names (mitcad#6293), the
      // others' by their letters.
      const bool own = !picked.isEmpty() && str(end, "component") == picked;
      const QString label = own ? build::endLabel(str(end, "end")) : str(end, "end").toUpper();
      const bool chosen = own && str(end, "end") == state.choice(QStringLiteral("end"));
      markers.append(marker(chosen ? QStringLiteral("> %1").arg(label) : label, *point));
    }
    result.report = {{QStringLiteral("markers"), markers}};
    if (parts.isEmpty()) {
      //: %1 a modifier's name: "Shift+click applies at once".
      result.viewHint =
          QObject::tr("Click a component near the end to cut: A or B; %1+click applies at once").arg(shiftKey());
      result.error = QObject::tr("Pick a component of the Build tab, near the end to cut.");
      // Its pick is optional (0 to 1), so this inspection runs before the
      // first click: nothing picked yet is a wait, not a failure
      // (mitcad#2893); a pick that is no Build component stays an error.
      result.asks = state.items(kPart).isEmpty();
      result.log = QStringLiteral("waiting for a component; %1 end labels").arg(markers.size());
      return result;
    }
    const BuildPart& part = parts.first();
    QStringList lines{QStringLiteral("<b>%1</b>").arg(part.shownName().toHtmlEscaped()), endsText(part.ends)};
    if (const QString trimmed = trimmedText(part); !trimmed.isEmpty()) {
      lines << trimmed; // mitcad#8196
    }
    const QString machining = build::machiningText(part.machining, model.lengthFormat());
    if (!machining.isEmpty()) {
      lines << QObject::tr("Machining: %1").arg(machining.toHtmlEscaped());
    }
    const QJsonObject end = chosenEnd(state);
    const QJsonObject meets = end.value(QStringLiteral("meets")).toObject();
    // The joint and its condition (mitcad#2200): what it is now, what OK
    // makes it.
    const QJsonObject joint = end.value(QStringLiteral("joint")).toObject();
    QString jointLog;
    if (!joint.isEmpty()) {
      const QString other = cmd::componentName(str(joint, "component"), model);
      const QString now = conditionText(str(joint, "condition"));
      const QString through = str(joint, "through");
      QString line = str(joint, "kind") == QStringLiteral("L")
                         //: %1 is "End A" or "End B", %2 a component's name, %3 a condition ("Miter")
                         ? QObject::tr("Joint: an L with %1 of %2: %3")
                               .arg(build::endLabel(str(joint, "end")), other.toHtmlEscaped(), now)
                         : QObject::tr("Joint: a T with the side of %1: %2").arg(other.toHtmlEscaped(), now);
      if (!through.isEmpty()) {
        line += QObject::tr(", %1 runs through").arg(cmd::componentName(through, model).toHtmlEscaped());
      }
      lines << line;
      // A miter whose cut leans away since the lines moved (mitcad#2234).
      const QString warning = str(joint, "warning");
      if (!warning.isEmpty()) {
        lines << QObject::tr("Joint: %1").arg(mitcad::modelMessage(warning).toHtmlEscaped());
      }
      const QString problem = str(joint, "problem");
      const QString chosen = state.choice(kJoint);
      if (!problem.isEmpty()) {
        lines << QObject::tr("Joint: %1").arg(mitcad::modelMessage(problem).toHtmlEscaped());
      } else if (setsJoint(state) && !setsCope(state)) {
        lines << QObject::tr("OK makes it %1, both components in one step").arg(conditionText(chosen));
      } else if (!chosen.isEmpty() && chosen != kJointKeep && !setsCope(state)) {
        lines << QObject::tr("Joint: %1 is not for this joint; it stays as it is").arg(conditionText(chosen));
      }
      jointLog = QStringLiteral(", joint %1 with %2: %3%4%5")
                     .arg(str(joint, "kind"), str(joint, "component"), str(joint, "condition"),
                          through.isEmpty() ? QString() : QStringLiteral(" through %1").arg(through),
                          setsJoint(state) ? QStringLiteral(", set %1").arg(chosen) : QString());
    }
    // The cope (mitcad#7286): what the end is cut to, what OK makes of it,
    // or why it cannot be.
    if (const QJsonObject cope = end.value(QStringLiteral("cope")).toObject(); !cope.isEmpty()) {
      QStringList names;
      for (const QJsonValue& to : cope.value(QStringLiteral("components")).toArray()) {
        names << cmd::componentName(to.toString(), model).toHtmlEscaped();
      }
      const QString others = names.join(QStringLiteral(", "));
      const QString degrees =
          cmd::number(std::round(cope.value(QStringLiteral("angle")).toDouble() * 1800.0 / kPi) / 10.0);
      const QString refused = str(cope, "problem");
      if (isCoped(cope)) {
        lines << QObject::tr("Coped to %1 at %2°, gap %3 mm")
                     .arg(others, degrees, cmd::number(cope.value(QStringLiteral("gap")).toDouble()));
      }
      if (setsCope(state)) {
        if (refused.isEmpty()) {
          lines << QObject::tr("OK cuts it to the outer surface of %1").arg(names.value(0));
        } else {
          result.error = mitcad::modelMessage(refused);
        }
      }
      if (isCoped(cope) || setsCope(state)) {
        jointLog += QStringLiteral(", cope to %1 at %2 deg%3%4")
                        .arg(cope.value(QStringLiteral("components")).toArray().first().toString(), degrees,
                             isCoped(cope) ? QStringLiteral(", now") : QString(),
                             refused.isEmpty() ? QString() : QStringLiteral(" (refused: %1)").arg(logname::text(refused)));
      }
    }
    QString meetLog;
    if (meets.isEmpty()) {
      // Why Also the Component It Meets is not offered, in words.
      const QString why = str(end, "why");
      if (!why.isEmpty()) {
        lines << QObject::tr("Also the Component It Meets: %1").arg(mitcad::modelMessage(why).toHtmlEscaped());
      }
      meetLog = QStringLiteral("meets nothing (%1)").arg(why);
    } else {
      const QString other = cmd::componentName(str(meets, "component"), model);
      const QString problem = str(meets, "problem");
      if (!problem.isEmpty()) {
        lines << QObject::tr("Meets %1 of %2; Also the Component It Meets: %3")
                     .arg(build::endLabel(str(meets, "end")), other.toHtmlEscaped(),
                          mitcad::modelMessage(problem).toHtmlEscaped());
      } else if (state.checked(QStringLiteral("shared"))) {
        const double degrees = meets.value(QStringLiteral("angle")).toDouble() * 180.0 / kPi;
        lines << QObject::tr("Shared miter with %1 of %2: both cut at %3°, to the outer corner")
                     .arg(build::endLabel(str(meets, "end")), other.toHtmlEscaped())
                     .arg(degrees, 0, 'f', 1);
        for (const auto& [name, key] : {std::pair<QString, const char*>(part.shownName(), "lengthen"),
                                        std::pair<QString, const char*>(other, "other_lengthen")}) {
          const double by = meets.value(QLatin1String(key)).toDouble();
          if (std::abs(by) > 1e-6) {
            lines << (by > 0.0 ? QObject::tr("%1: %2 mm longer") : QObject::tr("%1: %2 mm shorter"))
                         .arg(name.toHtmlEscaped())
                         .arg(std::abs(by), 0, 'f', 1);
          }
        }
      } else {
        lines << QObject::tr("Meets %1 of %2").arg(build::endLabel(str(meets, "end")), other.toHtmlEscaped());
      }
      meetLog = QStringLiteral("meets end %1 of %2%3")
                    .arg(str(meets, "end"), str(meets, "component"),
                         problem.isEmpty() ? QString() : QStringLiteral(" (not shared: %1)").arg(problem));
    }
    // The arrow: where the cut's outward normal leans, from the end.
    const std::optional<gp_Pnt> point = pointFrom(end.value(QStringLiteral("point")));
    const QString tilt = state.checked(QStringLiteral("shared")) ? str(meets, "tilt") : state.choice(QStringLiteral("tilt"));
    const QJsonArray lean = end.value(QStringLiteral("leans")).toObject().value(tilt).toArray();
    const QJsonArray out = end.value(QStringLiteral("out")).toArray();
    if (point && lean.size() == 3 && out.size() == 3) {
      const gp_Vec along(lean.at(0).toDouble(), lean.at(1).toDouble(), lean.at(2).toDouble());
      const gp_Vec beyond(out.at(0).toDouble(), out.at(1).toDouble(), out.at(2).toDouble());
      if (along.Magnitude() > 1e-9) {
        result.shape = build::arrowAlong(point->Translated(beyond * 3.0), gp_Dir(along), 40.0);
      }
    }
    if (!state.checked(QStringLiteral("shared")) && !setsJoint(state)) {
      // An end that meets nothing has an axis chosen, not a direction.
      lines << (meets.isEmpty() ? QObject::tr("The cut turns about %1") : QObject::tr("Leans: %1"))
                   .arg(tiltText(state).toHtmlEscaped());
    }
    result.text = lines.join(QStringLiteral("<br>"));
    result.log = QStringLiteral("%1 end %2: %3; %4; about %5%6%7; %8 end labels")
                     .arg(part.component, state.choice(QStringLiteral("end")), endsLog(part.ends) + jointLog, meetLog,
                          state.choice(QStringLiteral("tilt")),
                          state.checked(QStringLiteral("shared")) ? QStringLiteral(", shared") : QString(),
                          machining.isEmpty() ? QString() : QStringLiteral("; machining ") + withPlainSpaces(machining))
                     .arg(markers.size());
    return result;
  };
  def.apply = [&host](CommandState& state, const CommandContext& model) {
    const QVector<BuildPart> parts = build::partsOf(state.items(kPart), model);
    if (parts.isEmpty()) {
      host.showStatus(QObject::tr("Pick a component of the Build tab."), NoticeLevel::Error);
      return false;
    }
    const BuildPart& part = parts.first();
    const QString end = state.choice(QStringLiteral("end"));
    // The joint's condition (mitcad#2200): kept with the joint, both
    // components in one step; then no cut of the panel's own.
    const bool joint = setsJoint(state);
    const bool shared = state.checked(QStringLiteral("shared")) && !joint;
    QJsonArray commands;
    QString jointDone;
    if (joint) {
      const QString condition = state.choice(kJoint);
      QJsonObject fields{{QStringLiteral("end"), end}, {QStringLiteral("condition"), condition}};
      const QString through = state.choice(kJointThrough);
      if (condition == kJointButt && through == kThroughThis) {
        fields.insert(QStringLiteral("through"), part.component);
      } else if (condition == kJointButt && through == kThroughOther) {
        fields.insert(QStringLiteral("through"), str(jointOf(state), "component"));
      } else if (condition == kJointCope) {
        fields.insert(QStringLiteral("gap"), state.expression(kJointGap));
      }
      commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("build_edit")},
                                  {QStringLiteral("component"), part.component},
                                  {kJoint, fields}});
      const QString met = condition == kJointCope || jointOf(state).isEmpty()
                              ? copeOf(state).value(QStringLiteral("components")).toArray().first().toString()
                              : str(jointOf(state), "component");
      jointDone = QStringLiteral("joint %1 with %2%3")
                      .arg(condition, met,
                           fields.contains(QStringLiteral("through"))
                               ? QStringLiteral(", %1 runs through").arg(str(fields, "through"))
                           : condition == kJointCope ? QStringLiteral(", gap %1").arg(state.expression(kJointGap))
                                                     : QString());
    }
    if (shared) {
      // The corner's shared miter (mitcad#1940): the model cuts and moves
      // both ends as a corner placement does.
      commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("build_edit")},
                                  {QStringLiteral("component"), part.component},
                                  {QStringLiteral("shared_mitre"), end}});
    }
    QJsonObject edit{{QStringLiteral("cmd"), QStringLiteral("build_edit")}, {QStringLiteral("component"), part.component}};
    if (!shared && !joint) {
      const QJsonObject cut{{QStringLiteral("angle"), state.expression(QStringLiteral("angle"))},
                            {QStringLiteral("tilt"), state.choice(QStringLiteral("tilt"))}};
      edit.insert(QStringLiteral("ends"), QJsonObject{{end, cut}});
    }
    // `machining` is the part's whole list: the other end's entries stay,
    // this end's are replaced (a bore) or left out (none).
    const QString machining = state.choice(QStringLiteral("machining"));
    QJsonArray added;
    if (machining != QStringLiteral("keep")) {
      QJsonArray list;
      for (const QJsonValue& value : part.machining) {
        if (str(value.toObject(), "end") != end) {
          list.append(value);
        }
      }
      if (machining == QStringLiteral("bore")) {
        QJsonObject hole{{QStringLiteral("diameter"), state.expression(QStringLiteral("bore_diameter"))},
                         {QStringLiteral("depth"), state.expression(QStringLiteral("bore_depth"))}};
        if (!state.text(QStringLiteral("bore_thread")).trimmed().isEmpty()) {
          hole.insert(QStringLiteral("thread"), state.text(QStringLiteral("bore_thread")).trimmed());
        }
        const QJsonObject entry{{QStringLiteral("end"), end}, {QStringLiteral("hole"), hole}};
        list.append(entry);
        added.append(entry);
      }
      edit.insert(QStringLiteral("machining"), list);
    }
    if (edit.size() > 2) {
      commands.append(edit);
    }
    if (!host.runModelCommands(commands, QObject::tr("Ends of %1").arg(part.shownName()))) {
      return false;
    }
    const QJsonObject meets = meetsOf(state);
    qInfo().noquote() << QStringLiteral("Ends of %1: end %2 %3%4")
                             .arg(part.shownName(), end,
                                  joint    ? jointDone
                                  : shared ? QStringLiteral("shared miter with end %1 of %2")
                                                 .arg(str(meets, "end"), str(meets, "component"))
                                           : QStringLiteral("%1 about %2")
                                                 .arg(state.expression(QStringLiteral("angle")),
                                                      state.choice(QStringLiteral("tilt"))),
                                  machining == QStringLiteral("keep")
                                      ? QString()
                                      : QStringLiteral(", machining ") +
                                            (machining == QStringLiteral("none")
                                                 ? QStringLiteral("none at end ") + end
                                                 : holesLog(added)));
    // The ends moved: what they meet now.
    keepEndMeets(state, model, part.component);
    return true;
  };
  return def;
}

// Whether a part is on a plane or a face (build_parts' `ground`,
// mitcad#2046).
bool groundOf(const BuildPart& part) {
  return part.raw.value(QStringLiteral("ground")).toBool();
}

// A part's turn about its axis in degrees, to a millionth, no negative
// zero: on a plane or a face any angle (build_parts' `rotate`, radians,
// mitcad#2046), else the quarter turn BuildPart keeps.
double rotateDegrees(const BuildPart& part) {
  if (!groundOf(part)) {
    return part.rotate;
  }
  const double degrees = part.raw.value(QStringLiteral("rotate")).toDouble(0.0) * 180.0 / kPi;
  return std::round(degrees * 1e6) / 1e6 + 0.0;
}

// The turn a quarter further, 0 up to 360 degrees.
double quarterOn(const BuildPart& part) {
  const double turned = std::fmod(rotateDegrees(part) + 90.0, 360.0);
  return std::round((turned < 0.0 ? turned + 360.0 : turned) * 1e6) / 1e6 + 0.0;
}

// The turn as Rotate takes it ("30 deg").
QString rotateText(const BuildPart& part) {
  return QString::number(rotateDegrees(part)) + QStringLiteral(" deg");
}

// Flip and Rotate 90 deg: build_edit of each part picked, one undo step;
// a part on a plane or a face turns a quarter from any angle (mitcad#2046).
CommandDef turnCommand(DocumentHost& host, const CommandContext& context, bool rotate) {
  CommandDef def;
  def.id = rotate ? QStringLiteral("build.rotate") : QStringLiteral("build.flip");
  def.name = rotate ? QObject::tr("Rotate 90°") : QObject::tr("Flip");
  def.icon = rotate ? QStringLiteral("build-rotate") : QStringLiteral("flip");
  def.tooltip = rotate ? QObject::tr("Turns components a quarter turn about their axes; Enter turns them again")
                       : QObject::tr("Turns components end for end: the other end first");
  def.keywords = rotate ? QStringList{QStringLiteral("turn"), QStringLiteral("90"), QStringLiteral("build")}
                        : QStringList{QStringLiteral("reverse"), QStringLiteral("other end"), QStringLiteral("build")};
  def.okLabel = rotate ? QObject::tr("Rotate") : QObject::tr("Flip");
  // Rotate turns again on each Enter.
  def.repeats = rotate;
  def.inputs = {selectionInput(QStringLiteral("parts"), QObject::tr("Components"), kPartKinds, 1, 0)
                    .withTooltip(rotate ? QObject::tr("The components to turn a quarter turn about their axes")
                                        : QObject::tr("The components to turn end for end"))};
  def.enabled = [&context] { return build::hasBuildParts(context); };
  def.inspect = [rotate](const CommandState& state, const CommandContext& model) {
    Inspection result;
    const QVector<BuildPart> parts = build::partsOf(state.items(QStringLiteral("parts")), model);
    if (parts.isEmpty()) {
      result.error = QObject::tr("Pick components of the Build tab.");
      return result;
    }
    QStringList lines;
    for (const BuildPart& part : parts) {
      const QString line = rotate ? QObject::tr("%1: %2°, then %3°")
                                        .arg(part.shownName())
                                        .arg(rotateDegrees(part))
                                        .arg(quarterOn(part))
                                  : QObject::tr("%1: %2").arg(part.shownName(), part.flip ? QObject::tr("flipped, then as placed")
                                                                                          : QObject::tr("the other end first"));
      lines << line.toHtmlEscaped();
    }
    result.text = lines.join(QStringLiteral("<br>"));
    result.log = QStringLiteral("%1 part(s): %2").arg(parts.size()).arg(partsText(parts));
    return result;
  };
  def.apply = [&host, rotate](CommandState& state, const CommandContext& model) {
    const QVector<BuildPart> parts = build::partsOf(state.items(QStringLiteral("parts")), model);
    if (parts.isEmpty()) {
      host.showStatus(QObject::tr("Pick components of the Build tab."), NoticeLevel::Error);
      return false;
    }
    QJsonArray commands;
    for (const BuildPart& part : parts) {
      QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("build_edit")}, {QStringLiteral("component"), part.component}};
      if (rotate) {
        command.insert(QStringLiteral("rotate"), angleValue(QString::number(quarterOn(part))));
      } else {
        command.insert(QStringLiteral("flip"), !part.flip);
      }
      commands.append(command);
    }
    const QString label = rotate ? QObject::tr("Rotate %1 90°").arg(partsText(parts))
                                 : QObject::tr("Flip %1").arg(partsText(parts));
    if (!host.runModelCommands(commands, label)) {
      return false;
    }
    qInfo().noquote() << label;
    if (rotate) {
      // Each part's turn, from and to (mitcad#2046: any angle on a plane
      // or a face).
      for (const BuildPart& part : parts) {
        qInfo().noquote() << QStringLiteral("BUILD rotate %1: %2 deg to %3 deg")
                                 .arg(part.component)
                                 .arg(rotateDegrees(part))
                                 .arg(quarterOn(part));
      }
    } else {
      // A flipped connector's fasteners are placed anew: those that touch
      // once every part is flipped (mitcad#6316).
      QStringList flipped;
      for (const BuildPart& part : parts) {
        flipped << part.component;
      }
      build::warnOfClashes(host, model, flipped);
    }
    return true;
  };
  return def;
}

// Placement (mitcad#1885, GitHub mitcad/Mitcad#354): where a component on a
// side or a rail is, its Offset and From as Profile places it, changed by
// build_edit's `at` in one undo step, so that a part placed from the wrong
// reference is fixed without removing it. A new From with the Offset as
// loaded keeps the part where it is, measured from the new reference (`at`
// with `from` alone); a typed Offset is from the From chosen.
const QString kPlacementOffset = QStringLiteral("offset");
const QString kPlacementFrom = QStringLiteral("from");
// The Offset's text as the pick loaded it.
const QString kPlacementLoaded = QStringLiteral("loaded_offset");
// A component on a plane or a face (mitcad#2046): its Offset is along the
// normal, Rotate turns it about its axis by any angle; no From.
const QString kPlacementRotate = QStringLiteral("rotate");
const QString kPlacementGround = QStringLiteral("on_ground");
// A carriage on its rail (mitcad#2088): its travel limits, Min and Max,
// empty for a default, and their texts as the pick loaded them.
const QString kPlacementSlides = QStringLiteral("slides");
const QString kPlacementMin = QStringLiteral("min");
const QString kPlacementMax = QStringLiteral("max");
const QString kPlacementMinLoaded = QStringLiteral("loaded_min");
const QString kPlacementMaxLoaded = QStringLiteral("loaded_max");
// A profile placed in parallel (mitcad#2201): also its Across and its
// quarter turn (Turn); no Middle of Gap.
const QString kPlacementParallel = QStringLiteral("parallel");
const QString kPlacementTurn = QStringLiteral("turn");

// A part's build_parts `parallel` (mitcad#2201); empty for another part.
QJsonObject parallelOf(const BuildPart& part) {
  return part.raw.value(kParallel).toObject();
}

// Its Across as Placement offers it: `middle` also on a side with one slot.
QString acrossOf(const BuildPart& part) {
  const QString across = str(parallelOf(part), "across");
  return across.isEmpty() ? QStringLiteral("middle") : across;
}

// A travel limit's text as Placement shows it: empty while it is the
// default (build_parts' `limits`), else its length.
QString travelText(const QJsonObject& limits, const char* key, const char* fallback, const CommandContext& model) {
  const QJsonValue value = limits.value(QLatin1String(key));
  const double fallbackValue = limits.value(QLatin1String(fallback)).toDouble();
  if (!value.isDouble() || std::abs(value.toDouble() - fallbackValue) < 1e-6) {
    return QString();
  }
  return cmd::lengthText(value.toDouble(), model);
}

// Whether Min or Max changed since the pick: then build_edit sends both.
bool travelChanged(const CommandState& state) {
  return state.text(kPlacementMin).trimmed() != state.text(kPlacementMinLoaded).trimmed() ||
         state.text(kPlacementMax).trimmed() != state.text(kPlacementMaxLoaded).trimmed();
}

// What a part on a side or a rail is placed from (build_parts' `from`);
// empty for a part placed otherwise.
QString sideFromOf(const BuildPart& part) {
  return str(part.raw, "from");
}

// Whether the Offset is as the pick loaded it: then only From is sent.
bool placementKeepsPlace(const CommandState& state) {
  return state.text(kPlacementOffset).trimmed() == state.text(kPlacementLoaded).trimmed();
}

CommandDef placementCommand(DocumentHost& host, const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("build.placement");
  def.name = QObject::tr("Placement");
  def.icon = QStringLiteral("build-place-side");
  def.tooltip = QObject::tr("Moves a component along its side or rail, or off the plane or face it is on");
  def.keywords = {QStringLiteral("offset"), QStringLiteral("from"), QStringLiteral("side"), QStringLiteral("move"),
                  QStringLiteral("rotate"), QStringLiteral("plane"), QStringLiteral("face"), QStringLiteral("build")};
  def.inputs = {
      selectionInput(kPart, QObject::tr("Component"), kPartKinds, 1, 1)
          .withOnPick(
              [](const SelectionItem& item, CommandState& state, const CommandContext& model) {
                const std::optional<BuildPart> part = build::partOf(item, model);
                if (!part) {
                  return;
                }
                const QString from = sideFromOf(*part);
                if (!from.isEmpty()) {
                  state.setChoice(kPlacementFrom, from);
                }
                // In parallel (mitcad#2201): its Across and its turn.
                const bool parallel = !parallelOf(*part).isEmpty();
                state.setChecked(kPlacementParallel, parallel);
                if (parallel) {
                  state.setChoice(kAcross, acrossOf(*part));
                  state.setChoice(kPlacementTurn, QString::number(part->rotate));
                  qInfo().noquote() << QStringLiteral("BUILD placement of %1: in parallel on %2, across %3, turn %4")
                                           .arg(part->component, str(parallelOf(*part), "frame"), acrossOf(*part))
                                           .arg(part->rotate);
                }
                // Its offset from that reference, or off its plane or face
                // (build_parts' `offset`), and there its turn (mitcad#2046).
                const QJsonValue offset = part->raw.value(QStringLiteral("offset"));
                if (offset.isDouble()) {
                  state.setText(kPlacementOffset, cmd::lengthText(offset.toDouble(), model));
                  state.setValue(kPlacementOffset, kNaN);
                }
                state.setText(kPlacementLoaded, state.text(kPlacementOffset));
                // A carriage's travel limits (mitcad#2088), empty while
                // they are the defaults.
                const QJsonObject limits = part->raw.value(QStringLiteral("limits")).toObject();
                const bool slides = part->raw.value(QStringLiteral("slides")).toBool() && !limits.isEmpty();
                state.setChecked(kPlacementSlides, slides);
                state.setText(kPlacementMin, slides ? travelText(limits, "min", "default_min", model) : QString());
                state.setValue(kPlacementMin, kNaN);
                state.setText(kPlacementMax, slides ? travelText(limits, "max", "default_max", model) : QString());
                state.setValue(kPlacementMax, kNaN);
                state.setText(kPlacementMinLoaded, state.text(kPlacementMin));
                state.setText(kPlacementMaxLoaded, state.text(kPlacementMax));
                if (slides) {
                  qInfo().noquote() << QStringLiteral("BUILD travel of %1: min %2, max %3")
                                           .arg(part->component)
                                           .arg(limits.value(QStringLiteral("min")).toDouble())
                                           .arg(limits.value(QStringLiteral("max")).toDouble());
                }
                const bool ground = groundOf(*part);
                state.setChecked(kPlacementGround, ground);
                if (ground) {
                  state.setText(kPlacementRotate, rotateText(*part));
                  state.setValue(kPlacementRotate, kNaN);
                  qInfo().noquote()
                      << QStringLiteral("BUILD placement of %1: on a plane or a face, offset %2, rotate %3")
                             .arg(part->component, state.text(kPlacementOffset), state.text(kPlacementRotate));
                  return;
                }
                qInfo().noquote() << QStringLiteral("BUILD placement of %1: from %2, offset %3")
                                         .arg(part->component, from.isEmpty() ? QStringLiteral("none") : from,
                                              state.text(kPlacementOffset));
              },
              false)
          .withTooltip(QObject::tr("The component to move: on a profile's side, a rail, a plane or a face")),
      valueInput(kPlacementOffset, QObject::tr("Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("The distance from the reference From names, or off the plane or face along "
                                   "its normal")),
      choiceInput(kPlacementFrom, QObject::tr("From"), kSideFroms, QStringLiteral("a"))
          .withVisible([](const CommandState& state) { return !state.checked(kPlacementGround); })
          // In parallel no Middle of Gap (mitcad#2201).
          .withChoiceOffered([](const CommandState& state, const QString& from) {
            return !state.checked(kPlacementParallel) || from != QStringLiteral("gap");
          })
          .withTooltip(QObject::tr("What the offset is measured from; the component stays bound to it when "
                                   "what it is on changes length")),
      // In parallel (mitcad#2201): centred on the side or on one slot, and
      // the face that rests on the side turned in quarter turns.
      choiceInput(kAcross, QObject::tr("Across"), kAcrosses, QStringLiteral("middle"))
          .withVisible([](const CommandState& state) { return state.checked(kPlacementParallel); })
          .withTooltip(QObject::tr("Centered on the side, or its cross-section's center on a slot of the side")),
      choiceInput(kPlacementTurn, QObject::tr("Rotate"), kRotations, QStringLiteral("0"))
          .withVisible([](const CommandState& state) { return state.checked(kPlacementParallel); })
          .withTooltip(QObject::tr("About the component's axis, in 90 degree steps: the face that rests on the side")),
      valueInput(kPlacementRotate, QObject::tr("Rotate"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withVisible([](const CommandState& state) { return state.checked(kPlacementGround); })
          .withTooltip(QObject::tr("About the component's axis, at any angle")),
      valueInput(kPlacementMin, QObject::tr("Min"), ValueKind::Length, QString())
          .withVisible([](const CommandState& state) { return state.checked(kPlacementSlides); })
          .withAuto(travelDefault(false))
          .withTooltip(QObject::tr("How near the rail's End A the component may slide, from End A; empty: "
                                   "flush with End A")),
      valueInput(kPlacementMax, QObject::tr("Max"), ValueKind::Length, QString())
          .withVisible([](const CommandState& state) { return state.checked(kPlacementSlides); })
          .withAuto(travelDefault(true))
          .withTooltip(QObject::tr("How far from the rail's End A the component may slide; empty: flush with End B")),
      textInput(kPlacementLoaded, kPlacementLoaded).withVisible([](const CommandState&) { return false; }),
      textInput(kPlacementMinLoaded, kPlacementMinLoaded).withVisible([](const CommandState&) { return false; }),
      textInput(kPlacementMaxLoaded, kPlacementMaxLoaded).withVisible([](const CommandState&) { return false; }),
  };
  def.enabled = [&context] { return build::hasBuildParts(context); };
  // The ends From names, of what the component is on (mitcad#6293).
  def.previewMarkers = markersOf;
  def.inspect = [](const CommandState& state, const CommandContext& model) {
    Inspection result;
    const QVector<BuildPart> parts = build::partsOf(state.items(kPart), model);
    if (parts.isEmpty()) {
      result.error = QObject::tr("Pick a component of the Build tab.");
      return result;
    }
    const BuildPart& part = parts.first();
    // On a plane or a face (mitcad#2046): off it and turned.
    if (groundOf(part)) {
      // The turn in degrees as typed, "°" once evaluated.
      const double turn = state.value(kPlacementRotate);
      const double degrees = std::round(turn * 180.0 / kPi * 100.0) / 100.0 + 0.0;
      const QString rotated =
          std::isfinite(turn) ? QString::number(degrees) + QStringLiteral("°") : state.text(kPlacementRotate);
      const QString line =
          QObject::tr("Offset %1 along the normal, rotated %2").arg(state.text(kPlacementOffset), rotated);
      result.text = QStringLiteral("<b>%1</b><br>%2").arg(part.shownName().toHtmlEscaped(), line.toHtmlEscaped());
      result.log = QStringLiteral("%1 on a plane or a face, offset %2, rotate %3")
                       .arg(part.component, state.expression(kPlacementOffset), state.expression(kPlacementRotate));
      return result;
    }
    if (sideFromOf(part).isEmpty()) {
      // Said in words: where its place is changed instead.
      result.error = QObject::tr("%1 is not on a side, a rail, a plane or a face: its place is set by its joint, "
                                 "which Joint edits.")
                         .arg(part.shownName());
      result.log = QStringLiteral("%1 is not on a side, a rail, a plane or a face").arg(part.component);
      return result;
    }
    result.report = {{QStringLiteral("markers"), build::fromEndMarkers(part.raw.value(QStringLiteral("from_ends")))}};
    // The choice's label in the interface language, as the panel shows it.
    const QString from = cmd::shownLabel(kSideFroms, state.choice(kPlacementFrom));
    const bool keeps = placementKeepsPlace(state);
    const QString line = keeps ? QObject::tr("Measured from %1, where it is now").arg(from)
                               : QObject::tr("%1 from %2").arg(state.text(kPlacementOffset), from);
    result.text = QStringLiteral("<b>%1</b><br>%2").arg(part.shownName().toHtmlEscaped(), line.toHtmlEscaped());
    result.log = QStringLiteral("%1 from %2, offset %3%4")
                     .arg(part.component, state.choice(kPlacementFrom), state.text(kPlacementOffset),
                          keeps ? QStringLiteral(" (kept in place)") : QString());
    // In parallel (mitcad#2201): how it stands across the side and its turn.
    if (!parallelOf(part).isEmpty()) {
      const QString across = state.choice(kAcross) == QStringLiteral("slot") ? QObject::tr("on a slot of the side")
                                                                            : QObject::tr("centered on the side");
      const QString turned = QObject::tr("Along the profile, %1, rotated %2°").arg(across, state.choice(kPlacementTurn));
      result.text += QStringLiteral("<br>") + turned.toHtmlEscaped();
      result.log += QStringLiteral(", parallel across %1, turn %2").arg(state.choice(kAcross), state.choice(kPlacementTurn));
    }
    // A carriage's travel (mitcad#2088): its limits, the defaults named.
    if (state.checked(kPlacementSlides)) {
      const QString min = state.text(kPlacementMin).trimmed();
      const QString max = state.text(kPlacementMax).trimmed();
      const QString travel =
          QObject::tr("Travel from %1 to %2")
              .arg(min.isEmpty() ? QObject::tr("flush with End A") : min,
                   max.isEmpty() ? QObject::tr("flush with End B") : max);
      result.text += QStringLiteral("<br>") + travel.toHtmlEscaped();
      result.log += QStringLiteral(", travel %1 to %2")
                        .arg(min.isEmpty() ? QStringLiteral("default") : min,
                             max.isEmpty() ? QStringLiteral("default") : max);
    }
    return result;
  };
  def.apply = [&host](CommandState& state, const CommandContext& model) {
    const QVector<BuildPart> parts = build::partsOf(state.items(kPart), model);
    if (parts.isEmpty()) {
      host.showStatus(QObject::tr("Pick a component of the Build tab."), NoticeLevel::Error);
      return false;
    }
    const BuildPart& part = parts.first();
    // On a plane or a face (mitcad#2046): its Offset along the normal and
    // its turn, in one undo step.
    if (groundOf(part)) {
      const QString offset = state.expression(kPlacementOffset);
      const QString rotate = state.expression(kPlacementRotate);
      if (!host.runModelCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("build_edit")},
                                            {QStringLiteral("component"), part.component},
                                            {QStringLiteral("at"), QJsonObject{{QStringLiteral("offset"), offset}}},
                                            {QStringLiteral("rotate"), rotate}})) {
        return false;
      }
      qInfo().noquote() << QStringLiteral("Placement of %1: offset %2, rotate %3").arg(part.component, offset, rotate);
      return true;
    }
    if (sideFromOf(part).isEmpty()) {
      host.showStatus(QObject::tr("%1 is not on a side, a rail, a plane or a face: its place is set by its joint, "
                                  "which Joint edits.")
                          .arg(part.shownName()),
                      NoticeLevel::Error);
      return false;
    }
    // A new From alone keeps the part in place; an Offset is from it.
    const bool keeps = placementKeepsPlace(state);
    QJsonObject at{{QStringLiteral("from"), state.choice(kPlacementFrom)}};
    if (!keeps) {
      at.insert(QStringLiteral("offset"), state.expression(kPlacementOffset));
    }
    // In parallel (mitcad#2201): its Across and its turn, when changed.
    const bool parallel = !parallelOf(part).isEmpty();
    const bool acrossChanged = parallel && state.choice(kAcross) != acrossOf(part);
    const bool turnChanged = parallel && state.choice(kPlacementTurn) != QString::number(part.rotate);
    if (acrossChanged) {
      at.insert(kAcross, state.choice(kAcross));
    }
    QJsonObject edit{{QStringLiteral("cmd"), QStringLiteral("build_edit")},
                     {QStringLiteral("component"), part.component},
                     {QStringLiteral("at"), at}};
    if (turnChanged) {
      edit.insert(QStringLiteral("rotate"), angleValue(state.choice(kPlacementTurn)));
    }
    // A carriage's travel limits, when Min or Max changed (mitcad#2088):
    // both, an empty one its default.
    const bool travel = state.checked(kPlacementSlides) && travelChanged(state);
    if (travel) {
      edit.insert(QStringLiteral("limits"), travelLimits(state, kPlacementMin, kPlacementMax));
    }
    QJsonObject result;
    if (!host.runModelCommand(edit, &result)) {
      return false;
    }
    qInfo().noquote() << QStringLiteral("Placement of %1: from %2, %3%4")
                             .arg(part.component, state.choice(kPlacementFrom),
                                  keeps ? QStringLiteral("kept in place")
                                        : QStringLiteral("offset ") + state.expression(kPlacementOffset),
                                  travel ? QStringLiteral(", travel %1 to %2")
                                               .arg(state.text(kPlacementMin).trimmed().isEmpty()
                                                        ? QStringLiteral("default")
                                                        : state.text(kPlacementMin).trimmed(),
                                                    state.text(kPlacementMax).trimmed().isEmpty()
                                                        ? QStringLiteral("default")
                                                        : state.text(kPlacementMax).trimmed())
                                         : QString());
    if (acrossChanged || turnChanged) {
      qInfo().noquote() << QStringLiteral("Placement of %1 in parallel: across %2, turn %3 deg")
                               .arg(part.component, state.choice(kAcross), state.choice(kPlacementTurn));
    }
    return true;
  };
  return def;
}

// --- OUTPUT

CommandDef listCommand(const CommandContext& context, QWidget* window, std::function<QString()> design, bool cut,
                       DocumentHost* host) {
  CommandDef def;
  def.id = cut ? QStringLiteral("build.cut_list") : QStringLiteral("build.parts_list");
  def.name = cut ? QObject::tr("Cut List") : QObject::tr("Bill of Materials");
  def.icon = cut ? QStringLiteral("build-cut-list") : QStringLiteral("parts-list");
  def.tooltip = cut ? QObject::tr("The components to cut, with their lengths, end angles and stock")
                    : QObject::tr("Every component with its quantity, supplier and part number, as CSV or PDF");
  def.keywords = cut ? QStringList{QStringLiteral("saw"), QStringLiteral("lengths"), QStringLiteral("csv"),
                                   QStringLiteral("pdf"), QStringLiteral("build")}
                     : QStringList{QStringLiteral("parts list"), QStringLiteral("bom"), QStringLiteral("csv"),
                                   QStringLiteral("pdf"), QStringLiteral("build")};
  def.kind = CommandDef::Kind::Action;
  // The window's host: the Bill of Materials' cells set in place, its
  // Project scope and part numbering (mitcad#3538).
  def.run = [&context, window, design, cut, host] {
    build::BuildListsDialog dialog(context, design(),
                                   cut ? build::BuildListsDialog::Page::CutList : build::BuildListsDialog::Page::PartsList,
                                   window, host);
    prepareModal(&dialog);
    execDialog(&dialog);
  };
  if (cut) {
    def.enabled = [&context] { return build::hasBuildParts(context); };
  }
  return def;
}

// The Welds list (mitcad#2644): the design's welds with their lengths and
// masses, the lists' window on its Welds tab.
CommandDef weldsListCommand(const CommandContext& context, QWidget* window, std::function<QString()> design) {
  CommandDef def;
  def.id = QStringLiteral("build.welds");
  def.name = QObject::tr("Welds");
  def.icon = QStringLiteral("welds-list");
  def.tooltip = QObject::tr("The design's welds with their lengths and masses, as CSV or PDF");
  def.keywords = {QStringLiteral("weld"), QStringLiteral("weldment"), QStringLiteral("mass"), QStringLiteral("csv"),
                  QStringLiteral("pdf"), QStringLiteral("build")};
  def.kind = CommandDef::Kind::Action;
  def.run = [&context, window, design] {
    build::BuildListsDialog dialog(context, design(), build::BuildListsDialog::Page::Welds, window);
    prepareModal(&dialog);
    execDialog(&dialog);
  };
  return def;
}

} // namespace

void registerBuildCommands(CommandRegistry& registry, const CommandContext& context, DocumentHost& host,
                           QWidget* window, std::function<QString()> designName,
                           std::function<CloudCommunity*()> community) {
  const auto shared = std::make_shared<Shared>();
  // The part picker's window and the host its choices go through (mitcad#418).
  shared->window = window;
  shared->host = &host;
  // PLACE
  registry.add(placeCommand(shared, host, QStringLiteral("profile")));
  registry.add(panelCommand(shared, host));
  registry.add(placeCommand(shared, host, QStringLiteral("linear")));
  // TIMBER (mitcad#520): loose members, walls, floors and roofs.
  registry.add(timberCommand(shared, host)); // mitcad#478
  registry.add(wallCommand(shared, host));
  registry.add(floorRoofCommand(shared, host));
  // CONNECT
  registry.add(connectorCommand(shared, host, context));
  registry.add(fastenersCommand(shared, host, context));
  registry.add(swapFastenerCommand(shared, host, context)); // mitcad#497
  // MODIFY
  registry.add(lengthCommand(host, context));
  registry.add(endsCommand(host, context));
  registry.add(buildTrimExtendCommand(host, context)); // mitcad#8196
  registry.add(buildEndCapCommand(host, context)); // mitcad#2243
  registry.add(buildFramePlateCommand(host, context)); // mitcad#7286
  registry.add(turnCommand(host, context, false));
  registry.add(turnCommand(host, context, true));
  registry.add(spacingCommand(shared, host, context)); // mitcad#478
  registry.add(frameCommand(shared, host, context));   // mitcad#479
  registry.add(placementCommand(host, context));       // mitcad#1885
  // OUTPUT
  registry.add(listCommand(context, window, designName, true, &host));
  registry.add(listCommand(context, window, designName, false, &host));
  // CONNECT: Wood Joint, a woodworking joint between two parts (mitcad#2604).
  registry.add(cmd::woodJointCommand(context));
  // CONNECT: Weld, and OUTPUT: the Welds list (mitcad#2644).
  registry.add(cmd::weldCommand(context));
  registry.add(weldsListCommand(context, window, designName));
  // PLACE: Gear Drive, gears placed as components on joints with motion
  // links (mitcad#2608).
  registry.add(buildGearDriveCommand(host, context));
  // PLACE: Casework, a cabinet, a box or a drawer of wooden panels joined
  // by Wood Joints (mitcad#2604).
  registry.add(cmd::caseworkCommand(context));
  // PLACE: Mount Component, any component on a profile, its holes cut
  // into the profile (mitcad#4345; in CONNECT before mitcad#4609).
  // Its Screw from the component picker (mitcad#4533).
  MountScrewPicker screws;
  screws.ask = [shared](const QVector<Part>& parts, const QString& current) {
    if (PartPicker* picker = partPicker(*shared, true)) {
      PickerRequest request;
      request.command = QStringLiteral("build.mount");
      request.title = QObject::tr("Screw");
      request.parts = pickerParts(parts);
      request.current = current;
      request.input = QStringLiteral("screw");
      picker->ask(request);
    }
  };
  screws.thumbnail = [shared](const Part& part) { return shared->thumbnail(part); };
  screws.close = [shared] {
    if (PartPicker* picker = shared->picker.data()) {
      picker->inputHidden(QStringLiteral("build.mount"), QStringLiteral("screw"));
    }
  };
  registry.add(buildMountCommand(host, context, screws));
  // Mount Setup of a replacement, opened by Replace Component (mitcad#4374).
  registry.add(buildMountSetupCommand(host, context));
  // OUTPUT: Add Purchased Item…, a row of the Bill of Materials for
  // something bought but not modeled (mitcad#5005).
  registry.add(build::purchasedItemCommand(host, window));
  // MODIFY: Profile Frame, every profile of a frame along sketch lines made
  // of another component or size (mitcad#5579).
  registry.add(lineFrameCommand(shared, context));
  // PIPING: Piping, pipe lines of library components joined end by end, and
  // its panel for a placed one (mitcad#7161).
  PipingHooks piping;
  piping.window = window;
  piping.ask = [shared](const QString& command, const QVector<Part>& parts, const QString& current) {
    if (PartPicker* picker = partPicker(*shared, true)) {
      PickerRequest request;
      request.command = command;
      request.title = QObject::tr("Component");
      request.parts = pickerParts(parts);
      request.current = current;
      request.input = QStringLiteral("component");
      picker->ask(request);
    }
  };
  piping.ended = [shared](const QString& command) { pickerEnded(shared, command)(true); };
  piping.thumbnail = [shared](const Part& part) { return shared->thumbnail(part); };
  piping.community = std::move(community);
  registerPipingCommands(registry, host, piping);
  // DELETE, the tab's last group: Delete, components, bodies and Build
  // operations picked by clicks and deleted in one step (mitcad#7845).
  registry.add(buildDeleteCommand(host, context));
}

} // namespace mitcad
