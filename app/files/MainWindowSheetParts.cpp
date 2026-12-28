// SPDX-License-Identifier: MIT
// Insert Sheet Parts (mitcad#5795, app/COMMANDS.md "Insert Sheet Parts"): the
// Sheet Parts tab's Insert Sheet Parts… opens a DXF, DWG or SVG drawing of
// flat parts and reads it into a source sketch (`sheet.insert_source`, one
// undo step), then a panel chooses its profiles: the outermost outlines with
// their holes are chosen already, a click on a profile of the drawing adds
// or takes it away (Extrude's way: the source sketch's profiles go first).
// Open outlines are marked at their loose ends, the reason beside each.
// Changing the Plane, the Unit of a file that names none, Gap Tolerance or
// Layer of Bend Lines reads the drawing again. OK makes each chosen profile
// a component with its sheet part (`sheet.parts_from_sketch`), one undo step
// with the source sketch, which is kept hidden; Cancel takes the source
// sketch away again.
#include "../MainWindow.hpp"

#include <cmath>
#include <exception>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QDebug>
#include <QDir>
#include <QFileInfo>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QRegularExpression>
#include <QSet>
#include <QStringList>

#include <gp_Ax3.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../framework/CommandRegistry.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/ModelShapes.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

// What the Insert Sheet Parts panel works on (MainWindow::m_sheetParts while
// it is open): the drawing, its source sketch and the settings of its layers.
struct SheetPartsSource {
  QString path; // the drawing's file, absolute
  QString name; // its file name
  int depth = 0; // the undo depth before the source sketch
  bool made = false; // the source sketch is in the design
  QJsonObject info; // the sheet_source_info query's answer
  QJsonObject answer; // sheet.insert_source's answer
  QString sketch; // the source sketch's uid
  // Read with: the plane, the unit of a file that names none, the gap
  // tolerance (mm) and the layers of bend lines.
  QString plane = QStringLiteral("xy");
  QString unit = QStringLiteral("mm");
  double gap = 0.01;
  QSet<QString> bendLayers;
  // The file's layers in its order, and each one's settings: the thickness
  // as typed, the material's id (empty: none given).
  QStringList layers;
  QHash<QString, QString> thickness;
  QHash<QString, QString> material;
  QVector<QPair<QString, QString>> materials; // (id, name) of the design's materials
  // The source sketch's plane in the design, for the marks.
  gp_Pnt origin;
  gp_Vec x{1.0, 0.0, 0.0};
  gp_Vec y{0.0, 1.0, 0.0};
  gp_Trsf placement;
};

namespace {

const QString kPanelId = QStringLiteral("sheet.insert_parts_panel");

// The labels of the fixed choices for the catalogues: the panel looks them
// up in the context Choice (mitcad#2737).
[[maybe_unused]] static const char* const kSheetPartsChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "XY plane"),    QT_TRANSLATE_NOOP("Choice", "XZ plane"),
    QT_TRANSLATE_NOOP("Choice", "YZ plane"),    QT_TRANSLATE_NOOP("Choice", "Millimeters"),
    QT_TRANSLATE_NOOP("Choice", "Centimeters"), QT_TRANSLATE_NOOP("Choice", "Meters"),
    QT_TRANSLATE_NOOP("Choice", "Inches"),      QT_TRANSLATE_NOOP("Choice", "Feet"),
    QT_TRANSLATE_NOOP("Choice", "None: the design's default"),
    QT_TRANSLATE_NOOP("Choice", "Left of the Line"),
    QT_TRANSLATE_NOOP("Choice", "Right of the Line"),
};

// A length input's millimetres: its evaluated value, else the number its
// text starts with; NaN when it has none.
double lengthOf(const CommandState& state, const QString& id) {
  const double value = state.value(id);
  if (std::isfinite(value)) {
    return value;
  }
  static const QRegularExpression number(QStringLiteral("^\\s*([-+]?[0-9]*[.,]?[0-9]+)"));
  const QRegularExpressionMatch match = number.match(state.text(id));
  if (!match.hasMatch()) {
    return std::nan("");
  }
  bool ok = false;
  const double read = match.captured(1).replace(QLatin1Char(','), QLatin1Char('.')).toDouble(&ok);
  return ok ? read : std::nan("");
}

// A layer's thickness to start with: the number its name carries, as
// millimetres ("PLY10", "Steel 1.5"); none without one.
QString thicknessFromName(const QString& layer) {
  static const QRegularExpression number(QStringLiteral("([0-9]+(?:[.,][0-9]+)?)"));
  const QRegularExpressionMatch match = number.match(layer);
  if (!match.hasMatch()) {
    return QString();
  }
  QString digits = match.captured(1);
  digits.replace(QLatin1Char(','), QLatin1Char('.'));
  return digits + QStringLiteral(" mm");
}

// The source answer's region by its key; empty when it is not one.
QJsonObject regionOf(const SheetPartsSource& source, const QString& key) {
  for (const QJsonValue& value : source.answer.value(QStringLiteral("regions")).toArray()) {
    const QJsonObject region = value.toObject();
    if (region.value(QStringLiteral("region")).toString() == key) {
      return region;
    }
  }
  return QJsonObject();
}

// The open end of a curve of the source sketch: why its outline does not
// close; empty when it has none.
QString openEndReason(const SheetPartsSource& source, const QString& curve) {
  for (const QJsonValue& value : source.answer.value(QStringLiteral("open_ends")).toArray()) {
    const QJsonObject end = value.toObject();
    if (end.value(QStringLiteral("curve")).toString() == curve) {
      return end.value(QStringLiteral("reason")).toString();
    }
  }
  return QString();
}

// The chosen profiles' layers, in the file's order.
QStringList chosenLayers(const SheetPartsSource& source, const Selection& profiles) {
  QSet<QString> used;
  for (const SelectionItem& item : profiles) {
    used.insert(regionOf(source, item.name).value(QStringLiteral("layer")).toString());
  }
  QStringList layers;
  for (const QString& layer : source.layers) {
    if (used.contains(layer)) {
      layers.append(layer);
    }
  }
  return layers;
}

// The profiles the source sketch's answer chooses at first: the outermost
// outlines with their holes.
Selection automaticProfiles(const SheetPartsSource& source) {
  Selection profiles;
  for (const QJsonValue& key : source.answer.value(QStringLiteral("automatic")).toArray()) {
    profiles.append({SelectKind::Profile, source.sketch, key.toString(), QStringLiteral("plane")});
  }
  return profiles;
}

// The Bend Lines list: one row per line, each with its own Fixed Side and
// Angle (the children's ids below).
const QString kBends = QStringLiteral("bends");
const QString kBendLine = QStringLiteral("line");
const QString kBendSide = QStringLiteral("stationary_side");
const QString kBendAngle = QStringLiteral("angle");
const QString kBendAngleDefault = QStringLiteral("90 deg");

// The Bend Lines rows: one for each line the source sketch's answer read
// from layers of bend lines, the left side fixed and 90 degrees at first.
void setBendRows(CommandState& state, const SheetPartsSource* source) {
  const QJsonArray curves =
      source != nullptr ? source->answer.value(QStringLiteral("bend_lines")).toArray() : QJsonArray();
  state.setRows(kBends, static_cast<int>(curves.size()));
  for (int i = 0; i < curves.size(); ++i) {
    Selection line;
    line.append({SelectKind::SketchCurve, source->sketch, curves.at(i).toString(), QStringLiteral("line")});
    state.setItems(CommandState::rowKey(kBends, i, kBendLine), line);
    state.setChoice(CommandState::rowKey(kBends, i, kBendSide), QStringLiteral("left"));
    state.setText(CommandState::rowKey(kBends, i, kBendAngle), kBendAngleDefault);
  }
}

// What the panel's first note says of the drawing read: its curves and
// profiles, and what was mended or left open.
InputNote sourceNote(const SheetPartsSource& source) {
  InputNote note;
  const QJsonObject& answer = source.answer;
  note.text = MainWindow::tr("%1: %2 curves, %3 profiles.")
                  .arg(source.name)
                  .arg(answer.value(QStringLiteral("curves")).toInt())
                  .arg(answer.value(QStringLiteral("regions")).toArray().size());
  QStringList notices;
  const int duplicates = answer.value(QStringLiteral("duplicates_removed")).toInt();
  if (duplicates > 0) {
    notices.append(MainWindow::tr("%n duplicate curves removed.", nullptr, duplicates));
  }
  const int gaps = answer.value(QStringLiteral("gaps_closed")).toInt();
  if (gaps > 0) {
    notices.append(MainWindow::tr("%n gaps closed.", nullptr, gaps));
  }
  const int open = answer.value(QStringLiteral("open_ends")).toArray().size();
  if (open > 0) {
    notices.append(MainWindow::tr("%n curve ends meet no other curve: their outlines are marked and make no "
                                  "sheet part.",
                                  nullptr, open));
  }
  note.notice = notices.join(QLatin1Char(' '));
  return note;
}

} // namespace

void MainWindow::registerSheetPartsCommands() {
  CommandDef insert;
  insert.id = QStringLiteral("sheet.insert_parts");
  insert.name = tr("Insert Sheet Parts…");
  insert.icon = QStringLiteral("insert-sheet-parts");
  insert.tooltip = tr("Makes a component with a sheet part of each profile of a DXF, DWG or SVG file");
  insert.kind = CommandDef::Kind::Action;
  insert.mode = CommandDef::Mode::Model;
  insert.keywords = {QStringLiteral("dxf"),   QStringLiteral("dwg"),       QStringLiteral("svg"),
                     QStringLiteral("sheet"), QStringLiteral("cut sheet"), QStringLiteral("plywood"),
                     QStringLiteral("laser"), QStringLiteral("panels"),    QStringLiteral("nest")};
  insert.run = [this] { insertSheetParts(); };
  m_registry->add(insert);
  m_registry->add(sheetPartsPanelCommand());
}

void MainWindow::insertSheetParts() {
  const QString chosen = dialogOpenFileName(this, tr("Insert Sheet Parts"), dialogFolder(DialogGroup::Import),
                                            tr("Drawings (*.dxf *.dwg *.svg);;All files (*)"));
  if (chosen.isEmpty()) {
    return;
  }
  rememberDialogFolder(DialogGroup::Import, chosen);
  QString error;
  if (!startSheetParts(chosen, &error) && !error.isEmpty()) {
    qWarning().noquote() << QStringLiteral("Could not insert sheet parts from %1: %2")
                                .arg(chosen, logname::text(error));
    sheetWarning(this, tr("Insert Sheet Parts"),
                 tr("Could not insert sheet parts from %1:\n%2").arg(QDir::toNativeSeparators(chosen), error));
  }
}

bool MainWindow::startSheetParts(const QString& path, QString* error) {
  if (!canChangeModel()) {
    *error = changeBlockedReason();
    return false;
  }
  if (m_mode != Mode::Idle) {
    *error = tr("Finish the open command first, then insert the sheet parts.");
    return false;
  }
  const CommandDef* def = m_registry->find(kPanelId);
  if (def == nullptr) {
    *error = tr("Sheet parts cannot be inserted here.");
    return false;
  }
  auto source = std::make_shared<SheetPartsSource>();
  source->path = QFileInfo(path).absoluteFilePath();
  source->name = QFileInfo(path).fileName();
  try {
    source->info = queryObject({{QStringLiteral("query"), QStringLiteral("sheet_source_info")},
                                {QStringLiteral("path"), source->path}});
  } catch (const std::exception& e) {
    *error = errorText(e);
    return false;
  }
  for (const QJsonValue& value : source->info.value(QStringLiteral("layers")).toArray()) {
    const QString layer = value.toObject().value(QStringLiteral("name")).toString();
    source->layers.append(layer);
    source->thickness.insert(layer, thicknessFromName(layer));
  }
  try {
    for (const QJsonValue& value : queryArray(QStringLiteral("materials"))) {
      const QJsonObject material = value.toObject();
      const QString id = material.value(QStringLiteral("id")).toString();
      if (!id.isEmpty()) {
        const QString shown = material.value(QStringLiteral("name")).toString();
        source->materials.append({id, shown.isEmpty() ? id : shown});
      }
    }
  } catch (const std::exception&) {
    // Without the design's materials the sheet parts take none.
  }
  source->depth = undoDepth();
  m_sheetParts = source;
  if (!readSheetSource(error)) {
    m_sheetParts.reset();
    return false;
  }
  m_viewer->fitAll();
  startFeatureCommand(*def, QString(), QJsonObject());
  if (!(m_session && m_session->def().id == kPanelId)) {
    takeBackSheetSource();
    m_sheetParts.reset();
    *error = QString(); // the start said why
    return false;
  }
  return true;
}

bool MainWindow::readSheetSource(QString* error) {
  if (!m_sheetParts) {
    return false;
  }
  SheetPartsSource& source = *m_sheetParts;
  takeBackSheetSource();
  QJsonArray bends;
  for (const QString& layer : source.layers) {
    if (source.bendLayers.contains(layer)) {
      bends.append(layer);
    }
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("sheet.insert_source")},
                      {QStringLiteral("path"), source.path},
                      {QStringLiteral("plane"), source.plane},
                      {QStringLiteral("gap_tolerance"), source.gap},
                      {QStringLiteral("bend_layers"), bends}};
  if (source.info.value(QStringLiteral("unitless")).toBool()) {
    command.insert(QStringLiteral("unit"), source.unit);
  }
  QJsonObject answer;
  if (!runCommand(command, &answer)) {
    *error = m_lastError;
    refreshScene();
    return false;
  }
  source.made = true;
  source.answer = answer;
  source.sketch = answer.value(QStringLiteral("sketch")).toString();
  // Where the marks of its open ends are drawn.
  geometry::Frame frame;
  try {
    if (sketchFrame(queryObject({{QStringLiteral("query"), QStringLiteral("sketch")},
                                 {QStringLiteral("uid"), source.sketch}}),
                    frame)) {
      const gp_Ax3 plane = toAx3(frame);
      source.origin = plane.Location();
      source.x = gp_Vec(plane.XDirection());
      source.y = gp_Vec(plane.YDirection());
    }
  } catch (const std::exception&) {
    // The marks then lie on the XY plane.
  }
  source.placement = sketchPlacement(source.sketch);
  refreshScene();
  qInfo().noquote() << QStringLiteral("Insert Sheet Parts source %1: %2 curves, %3 profiles, %4 chosen, "
                                      "%5 open ends, %6 duplicates removed, %7 gaps closed, %8 bend lines")
                           .arg(logname::file(source.name))
                           .arg(answer.value(QStringLiteral("curves")).toInt())
                           .arg(answer.value(QStringLiteral("regions")).toArray().size())
                           .arg(answer.value(QStringLiteral("automatic")).toArray().size())
                           .arg(answer.value(QStringLiteral("open_ends")).toArray().size())
                           .arg(answer.value(QStringLiteral("duplicates_removed")).toInt())
                           .arg(answer.value(QStringLiteral("gaps_closed")).toInt())
                           .arg(answer.value(QStringLiteral("bend_lines")).toArray().size());
  return true;
}

void MainWindow::takeBackSheetSource() {
  if (!m_sheetParts || !m_sheetParts->made) {
    return;
  }
  // Taken back as if never made: nothing to redo.
  takeBack(undoSteps(m_sheetParts->depth));
  m_sheetParts->made = false;
  m_sheetParts->answer = QJsonObject();
  m_sheetParts->sketch.clear();
  refreshScene();
}

CommandDef MainWindow::sheetPartsPanelCommand() {
  CommandDef def;
  def.id = kPanelId;
  def.name = tr("Insert Sheet Parts");
  def.icon = QStringLiteral("insert-sheet-parts");
  def.tooltip = tr("Chooses the profiles of the drawing that become sheet parts");
  // Opened by Insert Sheet Parts… once the drawing is read.
  def.hiddenInUi = true;
  def.mode = CommandDef::Mode::Model;
  const auto noAction = [](int, const CommandState&, const CommandContext&) {};
  // The drawing read again with the panel's reading settings: the
  // profiles chosen afresh, as the new source sketch's.
  const auto readAgain = [this](CommandState& state) {
    if (!m_sheetParts) {
      return;
    }
    QString error;
    if (!readSheetSource(&error)) {
      showHint(error.isEmpty() ? tr("The drawing could not be read with these settings.") : error);
      state.setItems(QStringLiteral("profiles"), Selection());
      setBendRows(state, nullptr);
      return;
    }
    state.setItems(QStringLiteral("profiles"), automaticProfiles(*m_sheetParts));
    setBendRows(state, m_sheetParts.get());
  };
  // The layer's settings shown in its rows.
  const auto showLayer = [this](CommandState& state) {
    if (!m_sheetParts) {
      return;
    }
    const QString layer = state.choice(QStringLiteral("layer"));
    state.setText(QStringLiteral("thickness"), m_sheetParts->thickness.value(layer));
    state.setChoice(QStringLiteral("material"), m_sheetParts->material.value(layer));
    state.setChecked(QStringLiteral("bend_layer"), m_sheetParts->bendLayers.contains(layer));
  };
  def.inputs = {
      noteInput(
          QStringLiteral("file"),
          [this](const CommandState&) { return m_sheetParts ? sourceNote(*m_sheetParts) : InputNote(); }, noAction,
          tr("File")),
      choiceInput(QStringLiteral("plane"), tr("Plane"),
                  {{QStringLiteral("xy"), QStringLiteral("XY plane")},
                   {QStringLiteral("xz"), QStringLiteral("XZ plane")},
                   {QStringLiteral("yz"), QStringLiteral("YZ plane")}},
                  QStringLiteral("xy"))
          .withTooltip(tr("The plane the drawing and its sheet parts lie on"))
          .withOnChange([this, readAgain](CommandState& state, const CommandContext&) {
            if (m_sheetParts) {
              m_sheetParts->plane = state.choice(QStringLiteral("plane"));
              readAgain(state);
            }
          }),
      choiceInput(QStringLiteral("unit"), tr("Unit"),
                  {{QStringLiteral("mm"), QStringLiteral("Millimeters")},
                   {QStringLiteral("cm"), QStringLiteral("Centimeters")},
                   {QStringLiteral("m"), QStringLiteral("Meters")},
                   {QStringLiteral("in"), QStringLiteral("Inches")},
                   {QStringLiteral("ft"), QStringLiteral("Feet")}},
                  QStringLiteral("mm"))
          .withVisible([this](const CommandState&) {
            return m_sheetParts && m_sheetParts->info.value(QStringLiteral("unitless")).toBool();
          })
          .withTooltip(tr("The unit of the drawing's numbers: the file names none"))
          .withOnChange([this, readAgain](CommandState& state, const CommandContext&) {
            if (m_sheetParts) {
              m_sheetParts->unit = state.choice(QStringLiteral("unit"));
              readAgain(state);
            }
          }),
      choiceInput(QStringLiteral("layer"), tr("Layers"), {}, QString())
          .withChoices([this](const CommandState&) {
            QVector<QPair<QString, QString>> layers;
            if (m_sheetParts) {
              for (const QString& layer : m_sheetParts->layers) {
                layers.append({layer, layer});
              }
            }
            return layers;
          })
          .withTooltip(tr("The layer whose thickness, material and bend lines the rows below set"))
          .withOnChange([showLayer](CommandState& state, const CommandContext&) { showLayer(state); }),
      valueInput(QStringLiteral("thickness"), tr("Thickness"), ValueKind::Length, QString())
          .withTooltip(tr("The thickness of the layer's sheet parts: a parameter shared by them"))
          .withOnChange([this](CommandState& state, const CommandContext&) {
            if (m_sheetParts) {
              m_sheetParts->thickness.insert(state.choice(QStringLiteral("layer")),
                                             state.text(QStringLiteral("thickness")).trimmed());
            }
          }),
      choiceInput(QStringLiteral("material"), tr("Material"), {}, QString())
          .withChoices([this](const CommandState&) {
            QVector<QPair<QString, QString>> materials{{QString(), QStringLiteral("None: the design's default")}};
            if (m_sheetParts) {
              materials += m_sheetParts->materials;
            }
            return materials;
          })
          .withTooltip(tr("The material of the layer's sheet parts, on their components"))
          .withOnChange([this](CommandState& state, const CommandContext&) {
            if (m_sheetParts) {
              m_sheetParts->material.insert(state.choice(QStringLiteral("layer")),
                                            state.choice(QStringLiteral("material")));
            }
          }),
      checkInput(QStringLiteral("bend_layer"), tr("Layer of Bend Lines"))
          .withTooltip(tr("The layer's lines are bend lines: each folds the sheet part it crosses"))
          .withOnChange([this, readAgain](CommandState& state, const CommandContext&) {
            if (!m_sheetParts) {
              return;
            }
            const QString layer = state.choice(QStringLiteral("layer"));
            if (state.checked(QStringLiteral("bend_layer"))) {
              m_sheetParts->bendLayers.insert(layer);
            } else {
              m_sheetParts->bendLayers.remove(layer);
            }
            readAgain(state);
          }),
      // Every profile of the chosen layer added to Profiles (its outlines,
      // each with its holes, from the source sketch's record), and
      // Profiles emptied.
      flipInput(QStringLiteral("layer_profiles"), tr("Add the Layer's Profiles"))
          .withFlipAction()
          .withTooltip(tr("Adds every outline of the chosen layer, each with its holes, to Profiles"))
          .withOnChange([this](CommandState& state, const CommandContext&) {
            if (!m_sheetParts || !m_sheetParts->made) {
              return;
            }
            const QString layer = state.choice(QStringLiteral("layer"));
            Selection profiles = state.items(QStringLiteral("profiles"));
            for (const QJsonValue& value : m_sheetParts->answer.value(QStringLiteral("regions")).toArray()) {
              const QJsonObject region = value.toObject();
              if (region.value(QStringLiteral("layer")).toString() != layer ||
                  !region.value(QStringLiteral("automatic")).toBool()) {
                continue;
              }
              const SelectionItem item{SelectKind::Profile, m_sheetParts->sketch,
                                       region.value(QStringLiteral("region")).toString(), QStringLiteral("plane")};
              if (!profiles.contains(item)) {
                profiles.append(item);
              }
            }
            state.setItems(QStringLiteral("profiles"), profiles);
            qDebug().noquote() << QStringLiteral("Insert Sheet Parts: the profiles of %1 added, %2 profiles")
                                      .arg(layer)
                                      .arg(profiles.size());
          }),
      flipInput(QStringLiteral("clear_profiles"), tr("Clear Profiles"))
          .withFlipAction()
          .withTooltip(tr("Takes every profile out of Profiles, to choose them by clicks"))
          .withOnChange([](CommandState& state, const CommandContext&) {
            state.setItems(QStringLiteral("profiles"), Selection());
            qDebug().noquote() << QStringLiteral("Insert Sheet Parts: Profiles cleared");
          }),
      selectionInput(QStringLiteral("profiles"), tr("Profiles"), SelectKind::Profile, 1, 0)
          .withProfilesFirstOf([this](const CommandState&) { return m_sheetParts ? m_sheetParts->sketch : QString(); })
          .withPickRule([](const CommandState&) { return SelectFilter(SelectKind::Profile); },
                        [this](const SelectionItem& item, const CommandState&) {
                          return m_sheetParts && item.owner == m_sheetParts->sketch;
                        })
          .withRefusedHint([](const SelectionItem&, const CommandState&) {
            return tr("Not a profile of the drawing: click inside one of its outlines.");
          })
          .withTooltip(tr("The profiles that become sheet parts, each with its holes: a click adds or takes one away")),
      // One row per bend line, each with the side that stays and how far
      // it folds (the lines of a layer of bend lines are rows at first).
      listInput(kBends, tr("Bend Lines"),
                {selectionInput(kBendLine, tr("Bend Line"), SelectKind::SketchCurve, 1, 1)
                     .withPickRule([](const CommandState&) { return SelectFilter(SelectKind::SketchCurve); },
                                   [this](const SelectionItem& item, const CommandState&) {
                                     return m_sheetParts && item.owner == m_sheetParts->sketch &&
                                            openEndReason(*m_sheetParts, item.name).isEmpty();
                                   })
                     .withRefusedHint([this](const SelectionItem& item, const CommandState&) {
                       if (m_sheetParts && item.owner == m_sheetParts->sketch) {
                         const QString reason = openEndReason(*m_sheetParts, item.name);
                         if (!reason.isEmpty()) {
                           return reason;
                         }
                       }
                       return tr("Not a line of the drawing: click a line across a profile.");
                     })
                     .withTooltip(tr("A straight line across a profile, along which its sheet part is folded")),
                 choiceInput(kBendSide, tr("Fixed Side"),
                             {{QStringLiteral("left"), QStringLiteral("Left of the Line")},
                              {QStringLiteral("right"), QStringLiteral("Right of the Line")}},
                             QStringLiteral("left"))
                     .withTooltip(tr("The side of this bend line, seen along its direction, that stays; the other "
                                     "side folds")),
                 valueInput(kBendAngle, tr("Angle"), ValueKind::Angle, kBendAngleDefault)
                     .withTooltip(tr("How far this bend line folds its sheet part"))},
                tr("Add Bend Line"), tr("Bend Line %1"), 0)
          .withTooltip(tr("Lines along which a sheet part folds, each with its side and angle; Laser Sheet uses "
                          "Kerf Bend")),
      noteInput(
          QStringLiteral("bend_note"),
          [](const CommandState& state) {
            InputNote note;
            if (state.rows(kBends) > 0) {
              note.text = tr("The blank is kept as drawn: the folded size follows the Sheet Rules' bend "
                             "allowance, not the drawing's.");
            }
            return note;
          },
          noAction),
      valueInput(QStringLiteral("gap"), tr("Gap Tolerance"), ValueKind::Length, QStringLiteral("0.01 mm"))
          .withTooltip(tr("Gaps between curve ends up to this are closed, so that their outlines close"))
          .withOnCommit([this, readAgain](CommandState& state, const CommandContext&) {
            const double gap = lengthOf(state, QStringLiteral("gap"));
            if (!m_sheetParts || !std::isfinite(gap) || gap < 0.0 || gap > 10.0 ||
                std::abs(gap - m_sheetParts->gap) < 1e-12) {
              return;
            }
            m_sheetParts->gap = gap;
            readAgain(state);
          }),
      checkInput(QStringLiteral("layout"), tr("Keep Layout"))
          .withTooltip(tr("A cut sheet with the sheet parts where the drawing has them, and a nest placing "
                          "them the same way")),
      checkInput(QStringLiteral("same_shapes"), tr("Same Shapes as One Component"), true)
          .withTooltip(tr("Profiles of the same shape, also turned or mirrored, become occurrences of one "
                          "component")),
  };
  def.init = [this, showLayer](CommandState& state, const CommandContext&) {
    if (!m_sheetParts) {
      return;
    }
    state.setItems(QStringLiteral("profiles"), automaticProfiles(*m_sheetParts));
    setBendRows(state, m_sheetParts.get());
    if (m_sheetParts->info.value(QStringLiteral("unitless")).toBool()) {
      state.setChoice(QStringLiteral("unit"), m_sheetParts->unit);
    }
    // The first layer of a chosen profile shown first.
    const QStringList used = chosenLayers(*m_sheetParts, state.items(QStringLiteral("profiles")));
    if (!used.isEmpty() || !m_sheetParts->layers.isEmpty()) {
      state.setChoice(QStringLiteral("layer"), used.isEmpty() ? m_sheetParts->layers.first() : used.first());
      showLayer(state);
    }
    qDebug().noquote() << QStringLiteral("Insert Sheet Parts panel opened: %1 layers, %2 profiles chosen")
                              .arg(m_sheetParts->layers.size())
                              .arg(state.items(QStringLiteral("profiles")).size());
  };
  def.ended = [this](bool committed) {
    if (!committed && m_sheetParts) {
      takeBackSheetSource();
      qDebug().noquote() << QStringLiteral("Insert Sheet Parts cancelled: nothing of %1 kept")
                                .arg(logname::file(m_sheetParts->name));
    }
    m_sheetParts.reset();
  };
  def.build = [this](const CommandState& state, const CommandContext&) -> Built {
    if (!m_sheetParts || !m_sheetParts->made) {
      return Built::failure(tr("The drawing is not read: change a setting that reads it, or choose it again."));
    }
    const Selection& profiles = state.items(QStringLiteral("profiles"));
    if (profiles.isEmpty()) {
      return Built::failure(tr("Choose the profiles that become sheet parts."), QStringLiteral("profiles"));
    }
    for (const QString& layer : chosenLayers(*m_sheetParts, profiles)) {
      if (m_sheetParts->thickness.value(layer).isEmpty()) {
        return Built::failure(tr("A layer of the chosen profiles has no thickness: choose it under Layers and "
                                 "give it one."),
                              QStringLiteral("thickness"));
      }
    }
    for (int i = 0; i < state.rows(kBends); ++i) {
      if (state.row(kBends, i).items(kBendLine).isEmpty()) {
        return Built::failure(tr("A row of Bend Lines has no line: click a line across a profile, or remove the row."),
                              CommandState::rowKey(kBends, i, kBendLine));
      }
    }
    return Built::of(QJsonObject());
  };
  def.accept = [this](const CommandState& state, const CommandContext&) { return makeSheetParts(state); };
  // The open outlines: a mark in the error colour at each loose end, the
  // reason beside it.
  def.pickMarkers = [this](const CommandState&, const CommandContext&) {
    std::vector<PreviewMarker> marks;
    if (!m_sheetParts || !m_sheetParts->made) {
      return marks;
    }
    const SheetPartsSource& source = *m_sheetParts;
    for (const QJsonValue& value : source.answer.value(QStringLiteral("open_ends")).toArray()) {
      const QJsonObject end = value.toObject();
      const QJsonArray at = end.value(QStringLiteral("at")).toArray();
      PreviewMarker mark;
      mark.label = end.value(QStringLiteral("reason")).toString();
      mark.point = source.origin.Translated(source.x * at.at(0).toDouble() + source.y * at.at(1).toDouble());
      mark.point.Transform(source.placement);
      mark.input = QStringLiteral("profiles");
      mark.refused = true;
      marks.push_back(mark);
    }
    return marks;
  };
  def.describe = [this](const CommandState&, const CommandContext&) {
    return QStringLiteral("Inserted sheet parts from %1").arg(m_sheetParts ? m_sheetParts->name : QString());
  };
  return def;
}

bool MainWindow::makeSheetParts(const CommandState& state) {
  if (!m_sheetParts || !m_sheetParts->made) {
    return false;
  }
  const SheetPartsSource& source = *m_sheetParts;
  const Selection& profiles = state.items(QStringLiteral("profiles"));
  QJsonArray chosen;
  for (const SelectionItem& item : profiles) {
    QJsonObject profile{{QStringLiteral("region"), item.name}};
    const QString layer = regionOf(source, item.name).value(QStringLiteral("layer")).toString();
    if (!layer.isEmpty()) {
      profile.insert(QStringLiteral("layer"), layer);
    }
    chosen.append(profile);
  }
  QJsonArray layers;
  for (const QString& layer : chosenLayers(source, profiles)) {
    QJsonObject settings{{QStringLiteral("name"), layer},
                         {QStringLiteral("thickness"), source.thickness.value(layer)}};
    const QString material = source.material.value(layer);
    if (!material.isEmpty()) {
      settings.insert(QStringLiteral("material"), material);
    }
    layers.append(settings);
  }
  // Each row's line with its own fixed side and angle.
  QJsonArray bends;
  for (int i = 0; i < state.rows(kBends); ++i) {
    const CommandState row = state.row(kBends, i);
    const Selection& line = row.items(kBendLine);
    if (line.isEmpty()) {
      continue;
    }
    const QString side = row.choice(kBendSide);
    const QString angle = row.expression(kBendAngle);
    QJsonObject bend{{QStringLiteral("curve"), line.first().name},
                     {QStringLiteral("stationary_side"),
                      side == QStringLiteral("right") ? QStringLiteral("right") : QStringLiteral("left")}};
    if (!angle.isEmpty()) {
      bend.insert(QStringLiteral("angle"), angle);
    }
    bends.append(bend);
  }
  const bool layout = state.checked(QStringLiteral("layout"));
  const bool sameShapes = state.checked(QStringLiteral("same_shapes"));
  const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("sheet.parts_from_sketch")},
                            {QStringLiteral("sketch"), source.sketch},
                            {QStringLiteral("profiles"), chosen},
                            {QStringLiteral("layers"), layers},
                            {QStringLiteral("bend_lines"), bends},
                            {QStringLiteral("texts"), source.answer.value(QStringLiteral("texts"))},
                            {QStringLiteral("keep_layout"), layout},
                            {QStringLiteral("same_shapes"), sameShapes},
                            {QStringLiteral("with_source_step"), true}};
  qDebug().noquote() << QStringLiteral("Insert Sheet Parts: %1 profiles, %2 layers, %3 bend lines, layout %4, "
                                       "same shapes %5")
                            .arg(chosen.size())
                            .arg(layers.size())
                            .arg(bends.size())
                            .arg(layout ? QStringLiteral("on") : QStringLiteral("off"))
                            .arg(sameShapes ? QStringLiteral("on") : QStringLiteral("off"));
  QJsonObject result;
  if (!runCommand(command, &result)) {
    return false; // refused: shown, the panel stays
  }
  refreshScene();
  QStringList names;
  for (const QJsonValue& value : result.value(QStringLiteral("components")).toArray()) {
    names.append(value.toObject().value(QStringLiteral("name")).toString());
  }
  const QJsonObject layoutResult = result.value(QStringLiteral("layout")).toObject();
  qInfo().noquote() << QStringLiteral("Inserted sheet parts from %1: %2 parts in %3 components (%4), cut sheet %5, "
                                      "%6 nests, %7 warnings")
                           .arg(logname::file(source.name))
                           .arg(result.value(QStringLiteral("parts")).toInt())
                           .arg(names.size())
                           .arg(names.join(QStringLiteral(", ")))
                           .arg(layoutResult.isEmpty() ? QStringLiteral("none")
                                                       : layoutResult.value(QStringLiteral("cut_sheet")).toString())
                           .arg(layoutResult.value(QStringLiteral("nests")).toArray().size())
                           .arg(result.value(QStringLiteral("warnings")).toArray().size());
  const QString inserted =
      tr("Inserted %n sheet parts from %1.", nullptr, result.value(QStringLiteral("parts")).toInt()).arg(source.name);
  // What the model left out or could not place as asked (mitcad#6136): a
  // warning beside what was made, in words.
  const QStringList warnings =
      modelMessages(shownTexts(result, QStringLiteral("warnings"), QStringLiteral("warning_messages")));
  if (warnings.isEmpty()) {
    showHint(inserted);
  } else {
    showWarning(inserted + QLatin1Char(' ') + warnings.join(QLatin1Char(' ')));
  }
  return true;
}

} // namespace mitcad
