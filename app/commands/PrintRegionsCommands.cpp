// SPDX-License-Identifier: MIT
// Print Regions (mitcad#3837, GitHub mitcad/Mitcad#1116; app/COMMANDS.md
// "Print Regions"), on 3D Print's Prepare group after Split for Print Bed:
// areas of a solid or mesh body picked for multicolour printing, or split
// into closed pieces printed on their own (the `print_regions` feature).
//
// The panel keeps the regions while the command is open, in its state:
// each region a color and a list of picks in the feature's form. A pick
// goes to the region chosen in Region, adding to it or taking out of it
// (Mode), by the tool in Paint With:
// - Angle: a click on the body grows an area from there up to edges
//   sharper than the angle;
// - Height: the band between From and To (kept with the mark in To, or
//   when another tool, region or mode is chosen);
// - Lasso: clicks round an area on a plane facing the view, closed by a
//   click on its first point;
// - Brush: clicks on the body, each taking the triangles within the radius.
// Region's list also offers New Region, Merge with Previous and Delete
// Region; Backspace takes the last lasso point or the region's last pick
// back. Nothing is written to the design until OK adds the feature, whose
// colors become appearances of the new body's faces, or of the pieces.
#include <algorithm>
#include <cmath>
#include <limits>
#include <optional>

#include <QDebug>
#include <QJsonArray>
#include <QJsonObject>

#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "CommandFactories.hpp"
#include "CommandSupport.hpp"

namespace mitcad::cmd {

namespace {

const QString kBody = QStringLiteral("body");
const QString kRegion = QStringLiteral("region");
const QString kColor = QStringLiteral("color");
const QString kTool = QStringLiteral("tool");
const QString kMode = QStringLiteral("mode");
const QString kAngle = QStringLiteral("angle");
const QString kFrom = QStringLiteral("from");
const QString kTo = QStringLiteral("to");
const QString kPaint = QStringLiteral("paint");
const QString kRadius = QStringLiteral("radius");
const QString kResult = QStringLiteral("result");
// State objects: the regions ({"list": [{"color": key, "picks": [...]}],
// "current": index}), the lasso being drawn ({"normal", "points"}).
const QString kRegions = QStringLiteral("regions");
const QString kLasso = QStringLiteral("lasso");
// Whether the band in From and To is a pick being made (Height chosen or
// its values changed since it was last kept).
const QString kBandOpen = QStringLiteral("band_open");

const QString kNewRegion = QStringLiteral("new");
const QString kMergeRegion = QStringLiteral("merge");
const QString kDeleteRegion = QStringLiteral("delete");

// The colors a region can have: key, label, sRGB.
struct RegionColor {
  const char* key;
  const char* label;
  double r;
  double g;
  double b;
};

const RegionColor kColors[] = {
    {"red", QT_TRANSLATE_NOOP("Choice", "Red"), 0.86, 0.16, 0.16},
    {"orange", QT_TRANSLATE_NOOP("Choice", "Orange"), 0.96, 0.55, 0.10},
    {"yellow", QT_TRANSLATE_NOOP("Choice", "Yellow"), 0.96, 0.84, 0.16},
    {"green", QT_TRANSLATE_NOOP("Choice", "Green"), 0.20, 0.66, 0.26},
    {"blue", QT_TRANSLATE_NOOP("Choice", "Blue"), 0.16, 0.36, 0.86},
    {"purple", QT_TRANSLATE_NOOP("Choice", "Purple"), 0.56, 0.26, 0.70},
    {"white", QT_TRANSLATE_NOOP("Choice", "White"), 0.96, 0.96, 0.96},
    {"gray", QT_TRANSLATE_NOOP("Choice", "Gray"), 0.56, 0.56, 0.56},
    {"black", QT_TRANSLATE_NOOP("Choice", "Black"), 0.10, 0.10, 0.10},
};
constexpr int kColorCount = static_cast<int>(sizeof(kColors) / sizeof(kColors[0]));

// The tools, modes and results, for the catalogues: the panel looks the
// labels up in the context Choice (mitcad#2737).
[[maybe_unused]] const char* const kChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Angle"),  QT_TRANSLATE_NOOP("Choice", "Height"),
    QT_TRANSLATE_NOOP("Choice", "Lasso"),  QT_TRANSLATE_NOOP("Choice", "Brush"),
    QT_TRANSLATE_NOOP("Choice", "Add"),    QT_TRANSLATE_NOOP("Choice", "Remove"),
    QT_TRANSLATE_NOOP("Choice", "Colors"), QT_TRANSLATE_NOOP("Choice", "Split into Pieces"),
    QT_TRANSLATE_NOOP("Choice", "New Region"), QT_TRANSLATE_NOOP("Choice", "Merge with Previous"),
    QT_TRANSLATE_NOOP("Choice", "Delete Region"),
};

const Choices kTools = {
    {QStringLiteral("angle"), QStringLiteral("Angle")},
    {QStringLiteral("height"), QStringLiteral("Height")},
    {QStringLiteral("lasso"), QStringLiteral("Lasso")},
    {QStringLiteral("brush"), QStringLiteral("Brush")},
};

const Choices kModes = {
    {QStringLiteral("add"), QStringLiteral("Add")},
    {QStringLiteral("remove"), QStringLiteral("Remove")},
};

const Choices kResults = {
    {QStringLiteral("colors"), QStringLiteral("Colors")},
    {QStringLiteral("split"), QStringLiteral("Split into Pieces")},
};

Choices colorChoices() {
  Choices choices;
  for (const RegionColor& color : kColors) {
    choices.append({QString::fromLatin1(color.key), QString::fromLatin1(color.label)});
  }
  return choices;
}

int colorIndex(const QString& key) {
  for (int i = 0; i < kColorCount; ++i) {
    if (key == QLatin1String(kColors[i].key)) {
      return i;
    }
  }
  return 0;
}

QJsonArray colorJson(const QString& key) {
  const RegionColor& color = kColors[colorIndex(key)];
  return QJsonArray{color.r, color.g, color.b};
}

// The color of the list nearest to an sRGB triple (a feature's color).
QString nearestColor(const QJsonArray& rgb) {
  int best = 0;
  double bestDistance = std::numeric_limits<double>::infinity();
  for (int i = 0; i < kColorCount; ++i) {
    const double dr = rgb.at(0).toDouble() - kColors[i].r;
    const double dg = rgb.at(1).toDouble() - kColors[i].g;
    const double db = rgb.at(2).toDouble() - kColors[i].b;
    const double distance = dr * dr + dg * dg + db * db;
    if (distance < bestDistance) {
      bestDistance = distance;
      best = i;
    }
  }
  return QString::fromLatin1(kColors[best].key);
}

bool tool(const CommandState& state, const char* name) {
  return state.choice(kTool) == QLatin1String(name);
}

bool removing(const CommandState& state) { return state.choice(kMode) == QStringLiteral("remove"); }

QString bodyOf(const CommandState& state) {
  const Selection& items = state.items(kBody);
  return items.isEmpty() ? QString() : items.first().owner;
}

// The picked face's body.
SelectionItem bodyItemOf(const SelectionItem& item) {
  SelectionItem body{SelectKind::Body, item.owner, QString(),
                     item.geometry == QStringLiteral("mesh") ? QStringLiteral("mesh") : QString()};
  body.occurrence = item.occurrence;
  return body;
}

QJsonArray regionList(const CommandState& state) {
  return state.object(kRegions).value(QStringLiteral("list")).toArray();
}

int currentRegion(const CommandState& state) {
  const int count = static_cast<int>(regionList(state).size());
  const int current = state.object(kRegions).value(QStringLiteral("current")).toInt();
  return current >= 0 && current < count ? current : 0;
}

void setRegions(CommandState& state, const QJsonArray& list, int current) {
  state.setObject(kRegions, QJsonObject{{QStringLiteral("list"), list}, {QStringLiteral("current"), current}});
  state.setChoice(kRegion, QString::number(current));
  const QJsonObject region = list.at(current).toObject();
  state.setChoice(kColor, region.value(QStringLiteral("color")).toString());
}

QJsonObject newRegion(int index) {
  return QJsonObject{{QStringLiteral("color"), QString::fromLatin1(kColors[index % kColorCount].key)},
                     {QStringLiteral("picks"), QJsonArray()}};
}

// The pick appended to the current region's picks.
void addPick(CommandState& state, QJsonObject pick) {
  if (removing(state)) {
    pick.insert(QStringLiteral("remove"), true);
  }
  QJsonArray list = regionList(state);
  const int current = currentRegion(state);
  if (list.isEmpty()) {
    list.append(newRegion(0));
  }
  QJsonObject region = list.at(current).toObject();
  QJsonArray picks = region.value(QStringLiteral("picks")).toArray();
  picks.append(pick);
  region.insert(QStringLiteral("picks"), picks);
  list.replace(current, region);
  setRegions(state, list, current);
  qDebug().noquote() << QStringLiteral("Print Regions: region %1 has %2 picks").arg(current + 1).arg(picks.size());
}

// The band in From and To, when it is one (bottom below top).
std::optional<QJsonObject> pendingBand(const CommandState& state) {
  const double from = state.value(kFrom);
  const double to = state.value(kTo);
  if (!std::isfinite(from) || !std::isfinite(to) || !(from < to)) {
    return std::nullopt;
  }
  return QJsonObject{{QStringLiteral("height"), QJsonObject{{QStringLiteral("from"), from}, {QStringLiteral("to"), to}}}};
}

QJsonArray lassoPoints(const CommandState& state) {
  return state.object(kLasso).value(QStringLiteral("points")).toArray();
}

// The pick being made (an open band, a lasso of three points or more) put
// into the current region, so that it stays when the tool, the region or
// the mode changes.
void keepPending(CommandState& state) {
  if (state.checked(kBandOpen)) {
    if (const std::optional<QJsonObject> band = pendingBand(state)) {
      addPick(state, *band);
    }
    state.setChecked(kBandOpen, false);
  }
  if (lassoPoints(state).size() >= 3) {
    addPick(state, QJsonObject{{QStringLiteral("lasso"), state.object(kLasso)}});
  }
  state.setObject(kLasso, QJsonObject());
}

// The regions as the feature takes them, the pick being made with them.
QJsonArray regionsWithPending(const CommandState& state) {
  QJsonArray list = regionList(state);
  if (list.isEmpty()) {
    list.append(newRegion(0));
  }
  const int current = currentRegion(state);
  QJsonObject region = list.at(current).toObject();
  QJsonArray picks = region.value(QStringLiteral("picks")).toArray();
  QJsonObject pending;
  if (state.checked(kBandOpen)) {
    if (const std::optional<QJsonObject> band = pendingBand(state)) {
      pending = *band;
    }
  } else if (lassoPoints(state).size() >= 3) {
    pending = QJsonObject{{QStringLiteral("lasso"), state.object(kLasso)}};
  }
  if (!pending.isEmpty()) {
    if (removing(state)) {
      pending.insert(QStringLiteral("remove"), true);
    }
    picks.append(pending);
    region.insert(QStringLiteral("picks"), picks);
    list.replace(current, region);
  }
  return list;
}

// Region's choice: a new region, the current one merged into the one
// before it, or deleted; else the region to paint.
void regionChosen(CommandState& state, const CommandContext&) {
  QJsonArray list = regionList(state);
  if (list.isEmpty()) {
    list.append(newRegion(0));
  }
  int current = currentRegion(state);
  const QString chosen = state.choice(kRegion);
  keepPending(state);
  list = regionList(state);
  if (list.isEmpty()) {
    list.append(newRegion(0));
  }
  if (chosen == kNewRegion) {
    list.append(newRegion(static_cast<int>(list.size())));
    current = static_cast<int>(list.size()) - 1;
  } else if (chosen == kMergeRegion) {
    if (current > 0) {
      QJsonObject into = list.at(current - 1).toObject();
      QJsonArray picks = into.value(QStringLiteral("picks")).toArray();
      for (const QJsonValue& pick : list.at(current).toObject().value(QStringLiteral("picks")).toArray()) {
        picks.append(pick);
      }
      into.insert(QStringLiteral("picks"), picks);
      list.replace(current - 1, into);
      list.removeAt(current);
      current -= 1;
      qDebug().noquote() << QStringLiteral("Print Regions: merged into region %1").arg(current + 1);
    }
  } else if (chosen == kDeleteRegion) {
    if (list.size() > 1) {
      list.removeAt(current);
      current = std::max(0, current - 1);
    }
  } else {
    bool number = false;
    const int index = chosen.toInt(&number);
    if (number && index >= 0 && index < list.size()) {
      current = index;
    }
  }
  setRegions(state, list, current);
}

Choices regionChoices(const CommandState& state) {
  Choices choices;
  const qsizetype count = std::max<qsizetype>(1, regionList(state).size());
  for (qsizetype i = 0; i < count; ++i) {
    choices.append({QString::number(i), QObject::tr("Region %1").arg(i + 1)});
  }
  choices.append({kNewRegion, QStringLiteral("New Region")});
  if (count > 1) {
    if (currentRegion(state) > 0) {
      choices.append({kMergeRegion, QStringLiteral("Merge with Previous")});
    }
    choices.append({kDeleteRegion, QStringLiteral("Delete Region")});
  }
  return choices;
}

// A click on the body: an angle growth from there, or a brush's touch
// (the brush's clicks in a row one stroke).
void paintAt(const SelectionItem& item, CommandState& state, const CommandContext&) {
  if (!item.at || item.owner != bodyOf(state)) {
    qDebug().noquote() << QStringLiteral("Print Regions: the click is not on the body");
    return;
  }
  const QJsonArray point{(*item.at)[0], (*item.at)[1], (*item.at)[2]};
  if (tool(state, "angle")) {
    const double angle = state.value(kAngle);
    if (!std::isfinite(angle) || angle <= 0.0) {
      return;
    }
    addPick(state, QJsonObject{{QStringLiteral("angle"),
                                QJsonObject{{QStringLiteral("seed"), point}, {QStringLiteral("angle"), angle}}}});
    return;
  }
  if (!tool(state, "brush")) {
    return;
  }
  QJsonArray list = regionList(state);
  const int current = currentRegion(state);
  QJsonObject region = list.at(current).toObject();
  QJsonArray picks = region.value(QStringLiteral("picks")).toArray();
  if (!picks.isEmpty()) {
    QJsonObject last = picks.last().toObject();
    if (last.contains(QStringLiteral("brush")) && last.value(QStringLiteral("remove")).toBool() == removing(state)) {
      QJsonArray points = last.value(QStringLiteral("brush")).toArray();
      points.append(point);
      last.insert(QStringLiteral("brush"), points);
      picks.replace(picks.size() - 1, last);
      region.insert(QStringLiteral("picks"), picks);
      list.replace(current, region);
      setRegions(state, list, current);
      return;
    }
  }
  // A stroke of one point, [[x, y, z]]: appended, never QJsonArray{point},
  // which MSVC takes as a copy of the point itself ([x, y, z]).
  QJsonArray stroke;
  stroke.append(point);
  addPick(state, QJsonObject{{QStringLiteral("brush"), stroke}});
}

} // namespace

CommandDef printRegionsCommand(const CommandContext& context) {
  CommandDef def;
  def.id = QStringLiteral("make.print_regions");
  def.name = QObject::tr("Print Regions");
  def.icon = QStringLiteral("print-regions");
  def.tooltip = QObject::tr("Paints areas of a body for multicolor printing, or splits it into pieces");
  def.keywords = {QStringLiteral("print"),     QStringLiteral("regions"),    QStringLiteral("color"),
                  QStringLiteral("multicolor"), QStringLiteral("facegroup"), QStringLiteral("paint"),
                  QStringLiteral("split"),     QStringLiteral("pieces"),     QStringLiteral("3mf"),
                  QStringLiteral("obj")};
  def.featureType = QStringLiteral("print_regions");
  const auto shown = [](const char* name) {
    return [name](const CommandState& state) { return tool(state, name); };
  };
  def.inputs = {
      selectionInput(kBody, QObject::tr("Body"), SelectKind::Body | SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("The solid or mesh body whose areas are painted"))
          .withConvert(bodyItemOf),
      choiceInput(kRegion, QObject::tr("Region"), {}, QStringLiteral("0"))
          .withTooltip(QObject::tr("The region the picks go to; also adds, merges and deletes regions"))
          .withChoices(regionChoices)
          .withOnChange(regionChosen),
      choiceInput(kColor, QObject::tr("Color"), colorChoices(), QStringLiteral("red"))
          .withTooltip(QObject::tr("The color the region is printed in"))
          .withOnChange([](CommandState& state, const CommandContext&) {
            QJsonArray list = regionList(state);
            if (list.isEmpty()) {
              list.append(newRegion(0));
            }
            const int current = currentRegion(state);
            QJsonObject region = list.at(current).toObject();
            region.insert(QStringLiteral("color"), state.choice(kColor));
            list.replace(current, region);
            setRegions(state, list, current);
          }),
      choiceInput(kTool, QObject::tr("Paint With"), kTools, QStringLiteral("angle"))
          .withTooltip(QObject::tr("Angle: grow from a click. Height: a band. Lasso: click round. Brush: click over"))
          .withOnChange([](CommandState& state, const CommandContext&) {
            // The band or lasso of the tool before stays in the region; the
            // band in From and To is a new pick when Height is chosen.
            keepPending(state);
            state.setChecked(kBandOpen, tool(state, "height"));
          }),
      choiceInput(kMode, QObject::tr("Mode"), kModes, QStringLiteral("add"))
          .withTooltip(QObject::tr("Whether a pick adds to the region or takes out of it"))
          .withOnChange([](CommandState& state, const CommandContext&) {
            keepPending(state);
            state.setChecked(kBandOpen, tool(state, "height"));
          }),
      valueInput(kAngle, QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("20 deg"))
          .withTooltip(QObject::tr("The area grows across edges whose sides differ by up to this"))
          .withVisible(shown("angle")),
      valueInput(kFrom, QObject::tr("From"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("The band's bottom, a height along Z"))
          .withVisible(shown("height"))
          .withOnChange([](CommandState& state, const CommandContext&) { state.setChecked(kBandOpen, true); }),
      valueInput(kTo, QObject::tr("To"), ValueKind::Length, QStringLiteral("10 mm"))
          .withTooltip(QObject::tr("The band's top, a height along Z"))
          .withVisible(shown("height"))
          .withOnChange([](CommandState& state, const CommandContext&) { state.setChecked(kBandOpen, true); })
          .withMark(
              [](const CommandState& state) {
                return pendingBand(state) ? FieldMark{QObject::tr("Keep this band in the region and pick another"),
                                                      QStringLiteral("add"), QObject::tr("Keep Band")}
                                          : FieldMark{};
              },
              [](CommandState& state, const CommandContext&) {
                if (const std::optional<QJsonObject> band = pendingBand(state)) {
                  addPick(state, *band);
                  state.setChecked(kBandOpen, false);
                }
              }),
      selectionInput(kPaint, QObject::tr("On Body"), SelectKind::Face, 0, 1)
          .withTooltip(QObject::tr("Click on the body: each click is a pick of the region"))
          .withVisible([](const CommandState& state) { return tool(state, "angle") || tool(state, "brush"); })
          .withActiveWhenShown()
          .withOnPick(paintAt),
      valueInput(kRadius, QObject::tr("Brush Radius"), ValueKind::Length, QStringLiteral("2 mm"))
          .withTooltip(QObject::tr("The triangles within this of a brush click are picked"))
          .withVisible(shown("brush")),
      choiceInput(kResult, QObject::tr("Result"), kResults, QStringLiteral("colors"))
          .withTooltip(QObject::tr("Colors: one body colored by region. Split: a closed body per piece")),
  };
  def.enabled = [&context] { return hasBodies(context); };
  def.init = [](CommandState& state, const CommandContext&) {
    if (regionList(state).isEmpty()) {
      setRegions(state, QJsonArray{newRegion(0)}, 0);
    }
    state.setChecked(kBandOpen, false);
  };
  // The lasso: clicks on a plane through the body's middle, facing the view
  // when the lasso began (as Remove Region's).
  def.cursorPlane = [&context](const CommandState& state) -> std::optional<gp_Ax3> {
    if (!tool(state, "lasso") || state.items(kBody).isEmpty()) {
      return std::nullopt;
    }
    const std::optional<gp_Pnt> centre = centerOf(state.items(kBody), context);
    if (!centre) {
      return std::nullopt;
    }
    const QJsonArray normal = state.object(kLasso).value(QStringLiteral("normal")).toArray();
    if (normal.size() == 3) {
      const gp_Vec n(normal.at(0).toDouble(), normal.at(1).toDouble(), normal.at(2).toDouble());
      if (n.Magnitude() > 1e-12) {
        return gp_Ax3(*centre, gp_Dir(n));
      }
    }
    const std::optional<gp_Dir> toward = context.towardViewer(*centre);
    if (!toward) {
      return std::nullopt;
    }
    return gp_Ax3(*centre, *toward);
  };
  def.cursorPlaneMoved = [](const std::optional<gp_Pnt>&, CommandState&, const CommandContext&) { return false; };
  def.cursorPlaneClicked = [&context](const gp_Pnt& point, CommandState& state, const CommandContext&) {
    QJsonObject lasso = state.object(kLasso);
    QJsonArray points = lasso.value(QStringLiteral("points")).toArray();
    if (points.size() >= 3) {
      // A click on the first point closes the lasso: it is kept.
      const QJsonArray first = points.first().toArray();
      const gp_Pnt start(first.at(0).toDouble(), first.at(1).toDouble(), first.at(2).toDouble());
      const double pixel = context.pixelSize(start);
      const double reach = std::isfinite(pixel) && pixel > 0.0 ? 8.0 * pixel : 0.0;
      if (point.Distance(start) <= reach) {
        keepPending(state);
        return true;
      }
    }
    if (points.isEmpty()) {
      const std::optional<gp_Pnt> centre = centerOf(state.items(kBody), context);
      const std::optional<gp_Dir> toward = centre ? context.towardViewer(*centre) : std::nullopt;
      if (!toward) {
        return false;
      }
      lasso.insert(QStringLiteral("normal"), QJsonArray{toward->X(), toward->Y(), toward->Z()});
    }
    points.append(QJsonArray{point.X(), point.Y(), point.Z()});
    lasso.insert(QStringLiteral("points"), points);
    state.setObject(kLasso, lasso);
    return true;
  };
  // Backspace takes the last lasso point back, else the region's last pick.
  def.backspace = [](CommandState& state, const CommandContext&) {
    QJsonObject lasso = state.object(kLasso);
    QJsonArray points = lasso.value(QStringLiteral("points")).toArray();
    if (!points.isEmpty()) {
      points.removeLast();
      if (points.isEmpty()) {
        lasso = QJsonObject();
      } else {
        lasso.insert(QStringLiteral("points"), points);
      }
      state.setObject(kLasso, lasso);
      return true;
    }
    QJsonArray list = regionList(state);
    const int current = currentRegion(state);
    QJsonObject region = list.at(current).toObject();
    QJsonArray picks = region.value(QStringLiteral("picks")).toArray();
    if (picks.isEmpty()) {
      return false;
    }
    picks.removeLast();
    region.insert(QStringLiteral("picks"), picks);
    list.replace(current, region);
    setRegions(state, list, current);
    return true;
  };
  def.build = [](const CommandState& state, const CommandContext&) {
    Built result;
    const QString body = bodyOf(state);
    if (body.isEmpty()) {
      return result;
    }
    const QJsonArray list = regionsWithPending(state);
    QJsonArray regions;
    bool brush = false;
    for (const QJsonValue& entry : list) {
      const QJsonObject region = entry.toObject();
      const QJsonArray picks = region.value(QStringLiteral("picks")).toArray();
      if (picks.isEmpty()) {
        return Built::asking(QObject::tr("Pick an area of the body for each region: click it, set a height band, "
                                         "or draw a lasso or brush over it."),
                             kPaint);
      }
      for (const QJsonValue& pick : picks) {
        brush = brush || pick.toObject().contains(QStringLiteral("brush"));
      }
      regions.append(QJsonObject{{QStringLiteral("color"), colorJson(region.value(QStringLiteral("color")).toString())},
                                 {QStringLiteral("picks"), picks}});
    }
    result.def = {{QStringLiteral("type"), QStringLiteral("print_regions")},
                  {QStringLiteral("body"), body},
                  {QStringLiteral("regions"), regions}};
    if (brush) {
      result.def.insert(QStringLiteral("radius"), state.expression(kRadius));
    }
    if (state.choice(kResult) == QStringLiteral("split")) {
      result.def.insert(QStringLiteral("split"), true);
    }
    return result;
  };
  def.load = [](const QJsonObject& feature, CommandState& state, const CommandContext& context) {
    const QString body = str(feature, "body");
    state.setItems(kBody, {SelectionItem{SelectKind::Body, body, QString(), QString()}});
    QJsonArray list;
    for (const QJsonValue& entry : feature.value(QStringLiteral("regions")).toArray()) {
      const QJsonObject region = entry.toObject();
      list.append(QJsonObject{{QStringLiteral("color"), nearestColor(region.value(QStringLiteral("color")).toArray())},
                              {QStringLiteral("picks"), region.value(QStringLiteral("picks")).toArray()}});
    }
    if (list.isEmpty()) {
      list.append(newRegion(0));
    }
    setRegions(state, list, 0);
    state.setChoice(kTool, QStringLiteral("angle"));
    state.setChoice(kMode, QStringLiteral("add"));
    state.setChecked(kBandOpen, false);
    state.setObject(kLasso, QJsonObject());
    state.setChoice(kResult,
                    feature.value(QStringLiteral("split")).toBool() ? QStringLiteral("split") : QStringLiteral("colors"));
    if (feature.contains(QStringLiteral("radius"))) {
      loadValue(state, kRadius, feature.value(QStringLiteral("radius")), feature, context);
    }
  };
  def.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Added print regions of %1: %2 regions%3")
        .arg(bodyOf(state))
        .arg(regionsWithPending(state).size())
        .arg(state.choice(kResult) == QStringLiteral("split") ? QStringLiteral(", split") : QString());
  };
  return def;
}

} // namespace mitcad::cmd
