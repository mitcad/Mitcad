// SPDX-License-Identifier: MIT
// Wing Structure's rows, its check and its view choice (WingStructureInputs.hpp,
// mitcad#7196; app/command-notes/wing-structure.md).
#include "WingStructureInputs.hpp"

#include <algorithm>
#include <cmath>
#include <iterator>
#include <optional>
#include <utility>

#include <QCoreApplication>
#include <QObject>
#include <QRegularExpression>
#include <QSet>
#include <QStringList>

#include <Bnd_Box.hxx>
#include <gp_Dir.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "../framework/ModelMessages.hpp"
#include "../framework/NoticePlaces.hpp"
#include "../framework/UserText.hpp"
#include "WingStructureRows.hpp"

// The panel shows a choice's labels translated in the context Choice.
[[maybe_unused]] static const char* const kWingStructureChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "All Panels"),
    QT_TRANSLATE_NOOP("Choice", "Chosen Panels"),
    QT_TRANSLATE_NOOP("Choice", "Both Halves"),
    QT_TRANSLATE_NOOP("Choice", "First Half"),
    QT_TRANSLATE_NOOP("Choice", "Mirrored Half"),
    QT_TRANSLATE_NOOP("Choice", "Maximum Spacing"),
    QT_TRANSLATE_NOOP("Choice", "Exact Spacing"),
    QT_TRANSLATE_NOOP("Choice", "Number of Ribs"),
    QT_TRANSLATE_NOOP("Choice", "Chosen Places"),
    QT_TRANSLATE_NOOP("Choice", "Share of Length"),
    QT_TRANSLATE_NOOP("Choice", "Share of Panel"),
    QT_TRANSLATE_NOOP("Choice", "Share of Chord"),
    QT_TRANSLATE_NOOP("Choice", "Distance"),
    QT_TRANSLATE_NOOP("Choice", "Flat"),
    QT_TRANSLATE_NOOP("Choice", "Conforming"),
    QT_TRANSLATE_NOOP("Choice", "Parallel to Root"),
    QT_TRANSLATE_NOOP("Choice", "Square to Span"),
    QT_TRANSLATE_NOOP("Choice", "Square to Spar"),
    QT_TRANSLATE_NOOP("Choice", "Own Angle"),
    QT_TRANSLATE_NOOP("Choice", "As the Group"),
    QT_TRANSLATE_NOOP("Choice", "As the Spar"),
    QT_TRANSLATE_NOOP("Choice", "Round Rod"),
    QT_TRANSLATE_NOOP("Choice", "Round Tube"),
    QT_TRANSLATE_NOOP("Choice", "Rectangular Bar"),
    QT_TRANSLATE_NOOP("Choice", "Square Tube"),
    QT_TRANSLATE_NOOP("Choice", "Rectangular Tube"),
    QT_TRANSLATE_NOOP("Choice", "Upper Cap"),
    QT_TRANSLATE_NOOP("Choice", "Lower Cap"),
    QT_TRANSLATE_NOOP("Choice", "Web"),
    QT_TRANSLATE_NOOP("Choice", "Chord Line"),
    QT_TRANSLATE_NOOP("Choice", "Camber Line"),
    QT_TRANSLATE_NOOP("Choice", "Middle"),
    QT_TRANSLATE_NOOP("Choice", "Upper Surface"),
    QT_TRANSLATE_NOOP("Choice", "Lower Surface"),
    QT_TRANSLATE_NOOP("Choice", "Straight"),
    QT_TRANSLATE_NOOP("Choice", "One per Panel"),
    QT_TRANSLATE_NOOP("Choice", "Follow the Wing"),
    QT_TRANSLATE_NOOP("Choice", "Sketch or Edges"),
    QT_TRANSLATE_NOOP("Choice", "Hole"),
    QT_TRANSLATE_NOOP("Choice", "Slot from Above"),
    QT_TRANSLATE_NOOP("Choice", "Slot from Below"),
    QT_TRANSLATE_NOOP("Choice", "Upper Recess"),
    QT_TRANSLATE_NOOP("Choice", "Lower Recess"),
    QT_TRANSLATE_NOOP("Choice", "None"),
    QT_TRANSLATE_NOOP("Choice", "Bodies"),
    QT_TRANSLATE_NOOP("Choice", "Components"),
    QT_TRANSLATE_NOOP("Choice", "Joined"),
    QT_TRANSLATE_NOOP("Choice", "Reference"),
    QT_TRANSLATE_NOOP("Choice", "Physical Body"),
    QT_TRANSLATE_NOOP("Choice", "All"),
    QT_TRANSLATE_NOOP("Choice", "Outer Shape"),
    QT_TRANSLATE_NOOP("Choice", "Transparent Outer Shape"),
    QT_TRANSLATE_NOOP("Choice", "Structure Only"),
    QT_TRANSLATE_NOOP("Choice", "Ribs Only"),
    QT_TRANSLATE_NOOP("Choice", "Spars Only"),
    QT_TRANSLATE_NOOP("Choice", "Without Skins"),
    QT_TRANSLATE_NOOP("Choice", "Selected Panel"),
    QT_TRANSLATE_NOOP("Choice", "Selected Rib"),
    QT_TRANSLATE_NOOP("Choice", "Interference"),
};

namespace mitcad::cmd {

using namespace wingstructure;

namespace {

// The views of a preview (the choice View).
const QString kViewAll = QStringLiteral("all");
const QString kViewOuter = QStringLiteral("outer");
const QString kViewTransparent = QStringLiteral("transparent");
const QString kViewStructure = QStringLiteral("structure");
const QString kViewRibs = QStringLiteral("ribs");
const QString kViewSpars = QStringLiteral("spars");
const QString kViewOnePanel = QStringLiteral("panel");
const QString kViewOneRib = QStringLiteral("rib");
const QString kViewInterference = QStringLiteral("interference");
const QString kViewNoSkins = QStringLiteral("no_skins");

} // namespace

namespace wingstructure {

QString word(const char* choice) { return QCoreApplication::translate("Choice", choice); }
QString word(const QString& choice) { return word(choice.toUtf8().constData()); }

Shown is(const QString& key, const QString& value) {
  return [key, value](const CommandState& state) { return state.choice(key) == value; };
}

Shown inRow(const QString& list, Shown also) {
  return [list, also = std::move(also)](const CommandState& state) {
    return state.rows(list) > 0 && (!also || also(state));
  };
}

QVector<InputDef> ofRows(QVector<InputDef> inputs) {
  for (InputDef& input : inputs) {
    input.withoutRepeat();
  }
  return inputs;
}

} // namespace wingstructure

namespace {

Options orientations(bool ofGroup) {
  Options options{{QStringLiteral("root"), QStringLiteral("Parallel to Root")},
                  {QStringLiteral("span"), QStringLiteral("Square to Span")},
                  {QStringLiteral("spar"), QStringLiteral("Square to Spar")},
                  {QStringLiteral("angle"), QStringLiteral("Own Angle")}};
  if (!ofGroup) {
    options.prepend({kInherited, QStringLiteral("As the Group")});
  }
  return options;
}

Options modes(bool ofGroup) {
  Options options{{QStringLiteral("flat"), QStringLiteral("Flat")},
                  {QStringLiteral("conforming"), QStringLiteral("Conforming")}};
  if (!ofGroup) {
    options.prepend({kInherited, QStringLiteral("As the Group")});
  }
  return options;
}

Options cutouts() {
  return {{QStringLiteral("hole"), QStringLiteral("Hole")},
          {QStringLiteral("slot_above"), QStringLiteral("Slot from Above")},
          {QStringLiteral("slot_below"), QStringLiteral("Slot from Below")},
          {QStringLiteral("recess_upper"), QStringLiteral("Upper Recess")},
          {QStringLiteral("recess_lower"), QStringLiteral("Lower Recess")},
          {QStringLiteral("none"), QStringLiteral("None")}};
}

const Options& sparTypes() {
  static const Options types{{QStringLiteral("rod"), QStringLiteral("Round Rod")},
                             {QStringLiteral("tube"), QStringLiteral("Round Tube")},
                             {QStringLiteral("rectangle"), QStringLiteral("Rectangular Bar")},
                             {QStringLiteral("square_tube"), QStringLiteral("Square Tube")},
                             {QStringLiteral("rectangular_tube"), QStringLiteral("Rectangular Tube")},
                             {QStringLiteral("upper_cap"), QStringLiteral("Upper Cap")},
                             {QStringLiteral("lower_cap"), QStringLiteral("Lower Cap")},
                             {QStringLiteral("web"), QStringLiteral("Web")}};
  return types;
}

const Options& sparPaths() {
  static const Options paths{{QStringLiteral("straight"), QStringLiteral("Straight")},
                             {QStringLiteral("per_panel"), QStringLiteral("One per Panel")},
                             {QStringLiteral("follow"), QStringLiteral("Follow the Wing")},
                             {QStringLiteral("custom"), QStringLiteral("Sketch or Edges")}};
  return paths;
}

const Options& outputs() {
  static const Options made{{QStringLiteral("bodies"), QStringLiteral("Bodies")},
                            {QStringLiteral("components"), QStringLiteral("Components")},
                            {QStringLiteral("joined"), QStringLiteral("Joined")}};
  return made;
}

const Options& views() {
  static const Options looks{{kViewAll, QStringLiteral("All")},
                             {kViewOuter, QStringLiteral("Outer Shape")},
                             {kViewTransparent, QStringLiteral("Transparent Outer Shape")},
                             {kViewStructure, QStringLiteral("Structure Only")},
                             {kViewRibs, QStringLiteral("Ribs Only")},
                             {kViewSpars, QStringLiteral("Spars Only")},
                             {kViewNoSkins, QStringLiteral("Without Skins")},
                             {kViewOnePanel, QStringLiteral("Selected Panel")},
                             {kViewOneRib, QStringLiteral("Selected Rib")},
                             {kViewInterference, QStringLiteral("Interference")}};
  return looks;
}

} // namespace

namespace wingstructure {

QString labelOf(const Options& options, const QString& value) {
  for (const auto& option : options) {
    if (option.first == value) {
      return option.second;
    }
  }
  return value;
}

Options withLost(Options options, const QString& value, const QString& label) {
  if (!value.isEmpty() && std::none_of(options.begin(), options.end(),
                                       [&value](const QPair<QString, QString>& each) { return each.first == value; })) {
    options.append({value, label});
  }
  return options;
}

// ---------------------------------------------------------------------------
// Panels

QStringList structurePanels(const WingStructureShared& shared, const CommandState& state) {
  QStringList chosen;
  const bool some = state.choice(kPanelsUse) == kChosen;
  for (int i = 0; some && i < state.rows(kPanels); ++i) {
    chosen << state.row(kPanels, i).choice(kPanel);
  }
  QStringList panels;
  for (const auto& panel : shared.source.panels) {
    if (!some || chosen.contains(panel.first)) {
      panels << panel.first;
    }
  }
  return panels;
}

// The panels to choose from: the wing's, or the structure's.
static Options panelOptions(const WingStructureShared& shared, const CommandState& state, bool ofStructure) {
  Options options;
  const QStringList within = structurePanels(shared, state);
  for (const auto& panel : shared.source.panels) {
    if (!ofStructure || within.contains(panel.first)) {
      options.append(panel);
    }
  }
  return options;
}

InputDef panelChoice(const SharedPtr& shared, const QString& id, const QString& label, bool ofStructure) {
  return choiceInput(id, label, {}, QString()).withChoices([shared, id, ofStructure](const CommandState& state) {
    const QString value = state.choice(id);
    return withLost(panelOptions(*shared, state.whole(), ofStructure), value, shared->source.panelName(value));
  });
}

InputDef panelList(const SharedPtr& shared, const QString& list, bool ofStructure) {
  return listInput(list, QObject::tr("Panels"),
                   {panelChoice(shared, kPanel, QObject::tr("Panel"), ofStructure)
                        .withTooltip(QObject::tr("A section of the wing by its name"))},
                   QObject::tr("Add Panel"), QObject::tr("Panel %1"), 0)
      .withOnRowAdded([shared, list, ofStructure](CommandState& state, int row) {
        QStringList taken;
        for (int i = 0; i < row; ++i) {
          taken << state.row(list, i).choice(kPanel);
        }
        for (const auto& panel : panelOptions(*shared, state, ofStructure)) {
          if (!taken.contains(panel.first)) {
            state.setChoice(CommandState::rowKey(list, row, kPanel), panel.first);
            return;
          }
        }
      });
}

Changed startsList(const InputDef& list, const QString& use) {
  return [id = list.id, added = list.onRowAdded, use](CommandState& state, const CommandContext&) {
    if (state.choice(use) == kChosen && state.rows(id) == 0) {
      state.setRows(id, 1);
      added(state, 0);
    }
  };
}

} // namespace wingstructure

namespace {

// ---------------------------------------------------------------------------
// Ribs by their keys

struct KeyParts {
  QString group;    // r1
  QString place;    // root, tip, p1, p1.3, x1
  bool outer = false;
  bool mirrored = false;
};

KeyParts partsOf(QString key) {
  KeyParts parts;
  if (key.endsWith(QStringLiteral(":m"))) {
    parts.mirrored = true;
    key.chop(2);
  }
  if (key.endsWith(QLatin1Char('+'))) {
    parts.outer = true;
    key.chop(1);
  }
  parts.group = key.section(QLatin1Char(':'), 0, 0);
  parts.place = key.section(QLatin1Char(':'), 1);
  return parts;
}

// The key of both halves.
QString ofBothHalves(const QString& key) { return key.endsWith(QStringLiteral(":m")) ? key.chopped(2) : key; }

// Where a rib is, in words, for one the model gives no name for. Not to be
// taken for a rib's name: Rib 3 is another one than that at place 3.
QString placeWords(const WingStructureShared& shared, const QString& place) {
  if (place == QStringLiteral("root")) {
    return QObject::tr("The rib at the root");
  }
  if (place == QStringLiteral("tip")) {
    return QObject::tr("The rib at the tip");
  }
  if (place.startsWith(QLatin1Char('x'))) {
    return QObject::tr("An extra rib");
  }
  const QString panel = shared.source.panelName(place.section(QLatin1Char('.'), 0, 0));
  const QString number = place.section(QLatin1Char('.'), 1);
  return number.isEmpty() ? QObject::tr("The rib at the end of %1").arg(panel)
                          : QObject::tr("The rib at place %1 inside %2").arg(number, panel);
}

// The same for a line of a table or a choice, which has room for less.
QString placeName(const WingStructureShared& shared, const QString& place) {
  if (place == QStringLiteral("root")) {
    return QObject::tr("Rib at the root");
  }
  if (place == QStringLiteral("tip")) {
    return QObject::tr("Rib at the tip");
  }
  if (place.startsWith(QLatin1Char('x'))) {
    return QObject::tr("Extra rib");
  }
  const QString panel = shared.source.panelName(place.section(QLatin1Char('.'), 0, 0));
  const QString number = place.section(QLatin1Char('.'), 1);
  return number.isEmpty() ? QObject::tr("End of %1").arg(panel)
                          : QObject::tr("Place %1 in %2", "a rib's place in a panel").arg(number, panel);
}

// A rib as a choice names it: "Rib 4 (Inner)".
QString ribLabel(const WingStructureShared& shared, const WingStructureInfo::Rib& rib) {
  const KeyParts parts = partsOf(rib.key);
  QString place = rib.panel.isEmpty() ? QObject::tr("extra") : shared.source.panelName(rib.panel);
  if (parts.place == QStringLiteral("root")) {
    place = QObject::tr("root");
  } else if (parts.place == QStringLiteral("tip")) {
    place = QObject::tr("tip");
  } else if (parts.place.startsWith(QLatin1Char('p'))) {
    const QString own = parts.place.section(QLatin1Char('.'), 0, 0);
    place = parts.place.contains(QLatin1Char('.'))
                ? shared.source.panelName(rib.panel.isEmpty() ? own : rib.panel)
                : QObject::tr("end of %1").arg(shared.source.panelName(own));
  }
  return QObject::tr("%1 (%2)", "a rib's name and where it is").arg(rib.name, place);
}

QString ribText(const WingStructureShared& shared, const QString& value) {
  const WingRibRef meant = WingRibRef::fromChoice(value);
  if (meant.key.isEmpty()) {
    return QObject::tr("No rib yet");
  }
  if (const WingStructureInfo::Rib* rib = shared.info.rib(meant); rib != nullptr) {
    return ribLabel(shared, *rib);
  }
  return placeName(shared, partsOf(meant.key).place);
}

// Whether the model says that a single rib's rib is not there any more.
bool isLost(const WingStructureShared& shared, const WingRibRef& meant) {
  return std::any_of(shared.info.unresolved.begin(), shared.info.unresolved.end(),
                     [&meant](const WingStructureInfo::Unresolved& lost) {
                       return !lost.excluded && lost.rib == meant.key;
                     }) &&
         !shared.info.keyNow(meant);
}

// A rib as a new choice of it names it, with `key` for it.
QString ribChoice(const QString& key, const WingStructureInfo::Rib& rib) {
  return WingRibRef{key, rib.of, rib.between, rib.share}.choice();
}

// Every rib once for both halves; the one a choice means now stands under
// the choice's own value, though the stretch was divided otherwise then.
Options ribOptions(const WingStructureShared& shared, const QString& value) {
  const WingStructureInfo::Rib* now =
      value.isEmpty() ? nullptr : shared.info.rib(WingRibRef::fromChoice(value));
  Options options;
  QStringList keys;
  for (const WingStructureInfo::Rib& rib : shared.info.ribs) {
    const QString key = ofBothHalves(rib.key);
    if (keys.contains(key)) {
      continue;
    }
    keys << key;
    const bool chosen = now != nullptr && ofBothHalves(now->key) == key;
    options.append({chosen ? value : ribChoice(key, rib), ribLabel(shared, rib)});
  }
  return withLost(options, value, ribText(shared, value));
}

// The number in a rib's name, its mark in the view: "Rib 4 (mirrored)" is 4.
QString numberIn(const QString& name) {
  static const QRegularExpression pattern(QStringLiteral(R"((\d+)\D*$)"));
  const QRegularExpressionMatch match = pattern.match(name);
  return match.hasMatch() ? match.captured(1) : name;
}

// The section a rib lies in, empty when nothing says; and whether it is one
// of a shared boundary, which is the next section's too.
bool ribInPanel(const WingStructureShared& shared, const QStringList& panels, qint64 number, const QString& panel) {
  const WingStructureBody body = WingStructureBody::of(number).value_or(WingStructureBody());
  const int place = body.place % 400;
  const auto known = std::find_if(shared.info.ribs.begin(), shared.info.ribs.end(),
                                  [number](const WingStructureInfo::Rib& rib) { return rib.body == number; });
  if (body.panel == 0) {
    if (place == 0 || place == 1) {
      return !panels.isEmpty() && panel == (place == 0 ? panels.first() : panels.last());
    }
    return known == shared.info.ribs.end() || known->panel == panel;
  }
  const QString own = QStringLiteral("p%1").arg(body.panel);
  if (place == 0) {
    return panel == own || panels.indexOf(panel) == panels.indexOf(own) + 1;
  }
  return panel == (known == shared.info.ribs.end() || known->panel.isEmpty() ? own : known->panel);
}

// ---------------------------------------------------------------------------
// Rows

// Keeps the greatest number of an id in `counter`, so that one of a row
// taken out is not given again.
void remember(CommandState& state, const QString& counter, const QString& id) {
  const int number = id.mid(1).toInt();
  if (number > state.text(counter).toInt()) {
    state.setText(counter, QString::number(number));
  }
}

QString lastKey(const EditedRows& rows) { return rows.list() + QStringLiteral("#last"); }

} // namespace

namespace wingstructure {

void rememberRows(CommandState& state, const EditedRows& rows, const QString& id) {
  for (int i = 0; i < rows.count(state); ++i) {
    remember(state, lastKey(rows), rows.at(state, i).text(id));
  }
}

QString nextId(CommandState& state, const EditedRows& rows, const QString& id, QChar letter) {
  rememberRows(state, rows, id);
  const int number = state.text(lastKey(rows)).toInt() + 1;
  state.setText(lastKey(rows), QString::number(number));
  return letter + QString::number(number);
}

QString rowMark(const CommandState& state, const QString& list) {
  if (list.isEmpty() || state.rows(list) == 0) {
    return {};
  }
  if (list == kRibs) {
    return QStringLiteral("group:") + state.text(kRibId);
  }
  if (list == kSpars) {
    return QStringLiteral("spar:") + state.text(kSparId);
  }
  if (const QString id = WingStructureParts::idKey(list); !id.isEmpty()) {
    return QStringLiteral("part:") + state.text(id);
  }
  const QString rib = state.choice(kOwnRib);
  return rib.isEmpty() ? QString() : QStringLiteral("rib:") + rib;
}

void markRow(CommandState& state, const QString& list) {
  state.setText(kMarkedFinding, QString());
  state.setText(kMarkedList, list);
  const QString mark = rowMark(state, list);
  state.setText(kMarked, mark);
  if (list == kOverrides && !mark.isEmpty()) {
    state.setChoice(kViewRib, state.choice(kOwnRib));
  }
}

InputNote rowsNote(const CommandState& state, const EditedRows& rows, const QString& none, const QString& name,
                   const QStringList& actions, const QStringList& icons, const QList<int>& needRow) {
  InputNote note;
  const int count = rows.count(state);
  note.text = count == 0 ? none
                         : QObject::tr("%1 selected, %2 in all", "a row's name and how many there are")
                               .arg(name)
                               .arg(count);
  note.actions = actions;
  note.icons = icons;
  if (count == 0) {
    note.unavailable = needRow;
  }
  return note;
}

} // namespace wingstructure

namespace {

// The shape's values that a group and a single rib both have. `prefix` is
// the row's; a single rib's fields are empty for the group's values.
struct ShapeField {
  QString id;
  ValueKind kind;
  const char* plain;
  const char* label;
  const char* tooltip;
};

std::vector<ShapeField> shapeFields() {
  return {
      {kChordStart, ValueKind::Ratio, "0 %", QT_TRANSLATE_NOOP("QObject", "Chord Start"),
       QT_TRANSLATE_NOOP("QObject", "Where on the chord the rib starts, 0\u00a0% the leading edge")},
      {kChordEnd, ValueKind::Ratio, "100 %", QT_TRANSLATE_NOOP("QObject", "Chord End"),
       QT_TRANSLATE_NOOP("QObject", "Where on the chord the rib ends, 100\u00a0% the trailing edge")},
      {kLeadingSetback, ValueKind::Length, "0 mm", QT_TRANSLATE_NOOP("QObject", "Leading Edge Setback"),
       QT_TRANSLATE_NOOP("QObject", "How far behind the leading edge the rib starts")},
      {kTrailingSetback, ValueKind::Length, "0 mm", QT_TRANSLATE_NOOP("QObject", "Trailing Edge Setback"),
       QT_TRANSLATE_NOOP("QObject", "How far in front of the trailing edge the rib ends")},
      {kClearance, ValueKind::Length, "0 mm", QT_TRANSLATE_NOOP("QObject", "Clearance"),
       QT_TRANSLATE_NOOP("QObject", "Room all round between the rib and the inside of the skin")},
  };
}

// The first group row whose id is `id`; -1 without.
int groupRow(const CommandState& state, const EditedRows& ribs, const QString& id) {
  for (int i = 0; i < ribs.count(state); ++i) {
    if (ribs.at(state, i).text(kRibId) == id) {
      return i;
    }
  }
  return -1;
}

} // namespace

namespace wingstructure {

InputDef materialChoice(const SharedPtr& shared, const QString& id, bool ofGroup) {
  return choiceInput(id, QObject::tr("Material"), {}, ofGroup ? kNoMaterial : kInherited)
      .withChoices([shared, id, ofGroup](const CommandState& state) {
        Options options = shared->materials;
        if (options.isEmpty()) {
          options.append({kNoMaterial, word("None")});
        }
        if (!ofGroup) {
          options.first() = {kInherited, word("As the Group")};
        }
        return withLost(options, state.choice(id), QObject::tr("Missing material"));
      })
      .withChoicePicker([shared](const CommandState&) { return shared->materialRows; });
}

InputDef sparChoice(const RowsPtr& spars, const QString& id, const QString& label) {
  return choiceInput(id, label, {}, QString()).withChoices([spars, id](const CommandState& state) {
    const CommandState all = state.whole();
    Options options;
    for (int i = 0; i < spars->count(all); ++i) {
      const CommandState row = spars->at(all, i);
      options.append({row.text(kSparId), markedSpar(row)});
    }
    return withLost(options, state.choice(id), QObject::tr("Removed spar"));
  });
}

Options ribKeyOptions(const WingStructureShared& shared, const QString& value) {
  Options options;
  QStringList keys;
  for (const WingStructureInfo::Rib& rib : shared.info.ribs) {
    const QString key = ofBothHalves(rib.key);
    if (!keys.contains(key)) {
      keys << key;
      options.append({key, ribLabel(shared, rib)});
    }
  }
  return withLost(options, value, ribText(shared, value));
}

QString ribGroupOf(const QString& key) { return partsOf(key).group; }

QString sizesInWords(const QStringList& sizes) {
  static const QRegularExpression pattern(QStringLiteral(R"(^\s*([0-9.,]+)\s*([^0-9.,\s]+)\s*$)"));
  const QString times = QStringLiteral(" \u00d7 ");
  QStringList numbers;
  QStringList units;
  for (const QString& size : sizes) {
    const QRegularExpressionMatch match = pattern.match(size);
    numbers << match.captured(1);
    units << match.captured(2);
  }
  units.removeDuplicates();
  if (units.size() != 1 || units.first().isEmpty()) {
    return sizes.join(times);
  }
  return numbers.join(times) + QLatin1Char(' ') + units.first();
}

} // namespace wingstructure

namespace {

QString firstSpar(const CommandState& state, const EditedRows& spars) {
  return spars.count(state) == 0 ? QString() : spars.at(state, 0).text(kSparId);
}

// Square to a spar: the first one, until another is chosen.
std::function<void(CommandState&, const CommandContext&)> choosesSpar(const RowsPtr& spars, const QString& prefix) {
  return [spars, prefix](CommandState& state, const CommandContext&) {
    const QString key = prefix + kOrientationSpar;
    if (state.choice(prefix + kOrientation) == QStringLiteral("spar") && state.choice(key).isEmpty()) {
      state.setChoice(key, firstSpar(state, *spars));
    }
  };
}

// The places of a group's ribs of their own: positions along the length
// divided, or extra ribs in a panel.
std::vector<InputDef> placeInputs(const SharedPtr& shared, bool ofPanels) {
  const QString share = ofPanels ? QStringLiteral("Share of Panel") : QStringLiteral("Share of Length");
  std::vector<InputDef> children;
  if (ofPanels) {
    children.push_back(panelChoice(shared, kPanel, QObject::tr("Panel"), true)
                           .withTooltip(QObject::tr("The section of the wing the rib is in")));
  }
  children.push_back(choiceInput(kPlaceBy, QObject::tr("Place By"),
                                 {{kByRatio, share}, {kByDistance, QStringLiteral("Distance")}},
                                 kByRatio)
                         .withTooltip(QObject::tr("How the place is given, from the inner end")));
  children.push_back(valueInput(kPlaceRatio, QObject::tr("Share"), ValueKind::Ratio, QStringLiteral("50 %"))
                         .withStepMinimum(0.0)
                         .withTooltip(QObject::tr("0\u00a0% the inner end, 100\u00a0% the outer one"))
                         .withVisible(is(kPlaceBy, kByRatio)));
  children.push_back(valueInput(kPlaceDistance, QObject::tr("Distance"), ValueKind::Length, QStringLiteral("0 mm"))
                         .withStepMinimum(0.0)
                         .withTooltip(QObject::tr("Along the span from the inner end"))
                         .withVisible(is(kPlaceBy, kByDistance)));
  return children;
}

// A new place: an id no other of the group has or had, in the first panel.
std::function<void(CommandState&, int)> addsPlace(const SharedPtr& shared, const QString& list) {
  return [shared, list](CommandState& state, int row) {
    for (const QString& each : {kRibPositions, kRibExtra}) {
      for (int i = 0; i < state.rows(each); ++i) {
        remember(state, kRibLastPlace, state.row(each, i).text(kPlaceId));
      }
    }
    const int number = state.text(kRibLastPlace).toInt() + 1;
    state.setText(kRibLastPlace, QString::number(number));
    const auto key = [&list, row](const QString& id) { return CommandState::rowKey(list, row, id); };
    state.setText(key(kPlaceId), QStringLiteral("x%1").arg(number));
    state.setChoice(key(kPlaceBy), kByRatio);
    if (state.text(key(kPlaceRatio)).isEmpty()) {
      state.setText(key(kPlaceRatio), QStringLiteral("50 %"));
      state.setText(key(kPlaceDistance), QStringLiteral("0 mm"));
    }
    if (list == kRibExtra && state.choice(key(kPanel)).isEmpty()) {
      state.setChoice(key(kPanel), structurePanels(*shared, state).value(0));
    }
  };
}

// The boundaries that can have two ribs.
Options boundaryOptions(const WingStructureShared& shared, const CommandState& state) {
  Options options{{QStringLiteral("root"), QObject::tr("Root")}, {QStringLiteral("tip"), QObject::tr("Tip")}};
  const QStringList panels = structurePanels(shared, state);
  for (int i = 0; i + 1 < panels.size(); ++i) {
    options.append({panels.at(i), QObject::tr("End of %1").arg(shared.source.panelName(panels.at(i)))});
  }
  return options;
}

// The inner ribs of the group shown, by their places, for the exclusions;
// `value`: the one chosen, which the model leaves out and does not name.
Options insideOptions(const WingStructureShared& shared, const QString& group, const QString& value) {
  WingRibRef chosen = WingRibRef::fromChoice(value);
  if (!chosen.key.contains(QLatin1Char(':'))) {
    chosen.key.prepend(group + QLatin1Char(':'));
  }
  const std::optional<QString> now = value.isEmpty() ? std::nullopt : shared.info.keyNow(chosen);
  const QString place = now ? partsOf(*now).place : QString();
  Options options;
  QStringList places;
  for (const WingStructureInfo::Rib& rib : shared.info.ribs) {
    const KeyParts parts = partsOf(rib.key);
    if (parts.group == group && parts.place.contains(QLatin1Char('.')) && !places.contains(parts.place)) {
      places << parts.place;
      options.append({parts.place == place ? value : ribChoice(parts.place, rib), placeName(shared, parts.place)});
    }
  }
  const bool lost = std::any_of(shared.info.unresolved.begin(), shared.info.unresolved.end(),
                                [&](const auto& each) { return each.excluded && each.rib == chosen.key; });
  const QString words = placeName(shared, now ? place : partsOf(chosen.key).place);
  return withLost(options, value,
                  !now && lost ? QObject::tr("%1, gone", "a rib's place, Place 3 in Panel 1").arg(words) : words);
}

QString sizesText(const CommandState& spar) {
  QStringList sizes;
  for (const QString& size : sparSizes(spar.choice(kSparType))) {
    if (!size.endsWith(QStringLiteral("_margin"))) {
      sizes << spar.text(kSparPrefix + size);
    }
  }
  return sizesInWords(sizes);
}

} // namespace

QString sparSectionText(const QString& type) {
  if (type == QStringLiteral("rod")) {
    return QObject::tr("Rod", "a spar's section, short");
  }
  if (type == QStringLiteral("tube")) {
    return QObject::tr("Tube", "a spar's section, short");
  }
  if (type == QStringLiteral("rectangle")) {
    return QObject::tr("Bar", "a spar's section, short");
  }
  if (type == QStringLiteral("rectangular_tube")) {
    return QObject::tr("Rect. Tube", "a spar's section, short");
  }
  return word(labelOf(sparTypes(), type));
}

namespace {

// How a group's ribs are placed, short: the table has four columns.
QString ribsText(const CommandState& group) {
  const QString type = group.choice(kRibDistribution);
  if (type == QStringLiteral("count")) {
    return QObject::tr("%1 per panel", "a number of ribs").arg(group.text(kRibCount));
  }
  if (type == QStringLiteral("positions")) {
    return QObject::tr("%n place(s)", nullptr, group.rows(kRibPositions));
  }
  return type == QStringLiteral("spacing") ? QObject::tr("Every %1").arg(group.text(kRibSpacing))
                                           : QStringLiteral("\u2264 %1").arg(group.text(kRibSpacing));
}

// The rib a finding is about; none for a rib that is not there any more,
// whose key can be another one's now.
const WingStructureInfo::Rib* findingRib(const WingStructureShared& shared, const EditedRows& overrides,
                                         const CommandState& state, const WingStructureInfo::Finding& finding) {
  if (finding.rib.isEmpty()) {
    return nullptr;
  }
  if (finding.kind == QStringLiteral("unresolved_override")) {
    if (std::any_of(shared.info.unresolved.begin(), shared.info.unresolved.end(),
                    [&finding](const WingStructureInfo::Unresolved& lost) { return lost.rib == finding.rib; })) {
      return nullptr;
    }
    // One about a single rib's cutout has the key as the definition does.
    for (int i = 0; !finding.spars.isEmpty() && i < overrides.count(state); ++i) {
      const WingRibRef meant = WingRibRef::fromChoice(overrides.at(state, i).choice(kOwnRib));
      if (meant.key == finding.rib) {
        return shared.info.rib(meant);
      }
    }
  }
  return shared.info.rib({finding.rib});
}

// What a finding is about, in the names of the tables and the view: "Rib 4,
// S1, S2".
QString aboutText(const WingStructureShared& shared, const EditedRows& overrides, const CommandState& state,
                  const WingStructureInfo::Finding& finding) {
  QStringList about;
  if (const WingStructureInfo::Rib* rib = findingRib(shared, overrides, state, finding); rib != nullptr) {
    about << rib->name;
  } else if (!finding.rib.isEmpty()) {
    about << placeName(shared, partsOf(finding.rib).place);
  }
  for (const QString& other : finding.spars + finding.parts) {
    about << other.toUpper();
  }
  return about.join(QStringLiteral(", "));
}

// The names of what a single rib has of its own.
QString ownText(const CommandState& own) {
  QStringList names;
  const auto add = [&own, &names](const QString& field, const QString& name) {
    const QString choice = own.choice(kOwnPrefix + field);
    if (!own.text(kOwnPrefix + field).trimmed().isEmpty() || (!choice.isEmpty() && choice != kInherited)) {
      names << name;
    }
  };
  add(kThickness, QObject::tr("Thickness"));
  add(kMaterial, QObject::tr("Material"));
  add(kMode, QObject::tr("Shape"));
  add(kOrientation, QObject::tr("Orientation"));
  for (const ShapeField& field : shapeFields()) {
    add(field.id, QObject::tr(field.label));
  }
  add(kUpperAllowance, QObject::tr("Upper Allowance"));
  add(kLowerAllowance, QObject::tr("Lower Allowance"));
  if (own.rows(kOwnCutouts) > 0) {
    names << QObject::tr("Cutouts");
  }
  if (own.rows(kOwnOpenings) > 0) {
    names << QObject::tr("Openings");
  }
  return names.isEmpty() ? QObject::tr("None yet") : names.join(QStringLiteral(", "));
}

// Whether a value field is more than a bare zero ("0 mm"): read when the
// panel opens, before the values are.
bool given(const CommandState& state, const QString& key) {
  bool number = false;
  const double value = state.text(key).trimmed().section(QLatin1Char(' '), 0, 0).toDouble(&number);
  return !number || value > 0.0 || value < 0.0;
}

} // namespace

QString ribGroupName(const CommandState& row) {
  const QString name = row.text(kRibName).trimmed();
  return name.isEmpty() ? QObject::tr("Rib") : name;
}

QString sparName(const CommandState& row) {
  const QString name = row.text(kSparName).trimmed();
  return name.isEmpty() ? QObject::tr("Spar") : name;
}

QString ribGroupMark(const CommandState& row) { return row.text(kRibId).toUpper(); }

QString sparMark(const CommandState& row) { return row.text(kSparId).toUpper(); }

QString markedRibGroup(const CommandState& row) {
  return QObject::tr("%1 (%2)", "a row's mark, R2, and its name").arg(ribGroupMark(row), ribGroupName(row));
}

QString markedSpar(const CommandState& row) {
  return QObject::tr("%1 (%2)", "a row's mark, R2, and its name").arg(sparMark(row), sparName(row));
}

// ---------------------------------------------------------------------------
// The inputs of a row

namespace {

QVector<InputDef> sparEndInputs(const SharedPtr& shared, const QString& prefix, bool start) {
  const auto shown = [&prefix](const QString& key, const QString& value) {
    return inRow(kSpars, is(prefix + key, value));
  };
  const QString panelLabel = start ? QObject::tr("Start Panel") : QObject::tr("End Panel");
  InputDef panel = panelChoice(shared, prefix + kPanel, panelLabel, true)
                       .withTooltip(start ? QObject::tr("The section of the wing the spar starts in")
                                          : QObject::tr("The section of the wing the spar ends in"))
                       .withVisible(inRow(kSpars));
  if (start) {
    panel.withHeading(
        QObject::tr("Spar start and end"), [](const CommandState&) { return true; },
        [shared](const CommandState& state, const CommandContext&) {
          return state.rows(kSpars) == 0
                     ? QString()
                     : QObject::tr("%1 to %2", "the panels a spar starts and ends in")
                           .arg(shared->source.panelName(state.choice(kSparStart + kPanel)),
                                shared->source.panelName(state.choice(kSparEnd + kPanel)));
        });
  }
  return {
      panel,
      choiceInput(prefix + kAt, start ? QObject::tr("Start By") : QObject::tr("End By"),
                  {{kByRatio, QStringLiteral("Share of Panel")}, {kByDistance, QStringLiteral("Distance")}}, kByRatio)
          .withTooltip(QObject::tr("How the place along the panel is given, from its inner end"))
          .withVisible(inRow(kSpars)),
      valueInput(prefix + kAtRatio, start ? QObject::tr("Start") : QObject::tr("End"), ValueKind::Ratio,
                 start ? QStringLiteral("0 %") : QStringLiteral("100 %"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("Along the panel: 0\u00a0% its inner end, 100\u00a0% its outer one"))
          .withVisible(shown(kAt, kByRatio)),
      valueInput(prefix + kAtDistance, start ? QObject::tr("Start") : QObject::tr("End"), ValueKind::Length,
                 QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("Along the span from the panel's inner end"))
          .withVisible(shown(kAt, kByDistance)),
      choiceInput(prefix + kChord, start ? QObject::tr("Start on Chord By") : QObject::tr("End on Chord By"),
                  {{kByRatio, QStringLiteral("Share of Chord")}, {kByDistance, QStringLiteral("Distance")}}, kByRatio)
          .withTooltip(QObject::tr("How the place on the chord is given, from the leading edge"))
          .withVisible(inRow(kSpars)),
      valueInput(prefix + kChordRatio, start ? QObject::tr("Start on Chord") : QObject::tr("End on Chord"),
                 ValueKind::Ratio, QStringLiteral("30 %"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("On the chord: 0\u00a0% the leading edge, 100\u00a0% the trailing edge"))
          .withVisible(shown(kChord, kByRatio)),
      valueInput(prefix + kChordDistance, start ? QObject::tr("Start on Chord") : QObject::tr("End on Chord"),
                 ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("From the leading edge along the chord"))
          .withVisible(shown(kChord, kByDistance)),
  };
}

QVector<InputDef> sparInputs(const SharedPtr& shared) {
  const auto size = [](const QString& field, const QString& label, const QString& text, const QString& tooltip) {
    return valueInput(kSparPrefix + field, label, ValueKind::Length, text)
        .withStepMinimum(0.0, !field.endsWith(QStringLiteral("_margin")))
        .withTooltip(tooltip)
        .withVisible(inRow(
            kSpars, [field](const CommandState& state) { return sparSizes(state.choice(kSparType)).contains(field); }));
  };
  const Shown follows = inRow(kSpars, is(kSparPath, QStringLiteral("follow")));
  const Shown own = inRow(kSpars, is(kSparPath, QStringLiteral("custom")));
  const Shown inside =
      inRow(kSpars, [](const CommandState& state) { return !sparOnSurface(state.choice(kSparType)); });
  QVector<InputDef> inputs{
      textInput(kSparName, QObject::tr("Name"))
          .withPlaceholder(QObject::tr("Spar"))
          .withTooltip(QObject::tr("The spar's name in the table and in its body's name"))
          .withVisible(inRow(kSpars)),
      choiceInput(kSparType, QObject::tr("Section"), sparTypes(), QStringLiteral("tube"))
          .withTooltip(QObject::tr("The shape the spar has across its length"))
          .withOnChange([](CommandState& state, const CommandContext&) {
            if (sparOnSurface(state.choice(kSparType)) && state.choice(kSparPath) == QStringLiteral("custom")) {
              state.setChoice(kSparPath, QStringLiteral("straight"));
            }
          })
          .withVisible(inRow(kSpars)),
      size(QStringLiteral("diameter"), QObject::tr("Diameter"), QStringLiteral("10 mm"), QObject::tr("The outside")),
      size(QStringLiteral("width"), QObject::tr("Width"), QStringLiteral("10 mm"),
           QObject::tr("Along the chord, the outside")),
      size(QStringLiteral("height"), QObject::tr("Height"), QStringLiteral("10 mm"),
           QObject::tr("Across the chord, the outside")),
      size(QStringLiteral("wall"), QObject::tr("Wall"), QStringLiteral("1 mm"),
           QObject::tr("The thickness of the tube's wall")),
      size(kThickness, QObject::tr("Thickness"), QStringLiteral("2 mm"),
           QObject::tr("A cap's across the chord, a web's along it")),
      size(QStringLiteral("lower_margin"), QObject::tr("Lower Margin"), QStringLiteral("0 mm"),
           QObject::tr("From the web's lower edge to the inside of the skin")),
      size(QStringLiteral("upper_margin"), QObject::tr("Upper Margin"), QStringLiteral("0 mm"),
           QObject::tr("From the web's upper edge to the inside of the skin")),
      materialChoice(shared, kSparMaterial, true)
          .withTooltip(QObject::tr("The spar's; None: the one any new body has"))
          .withVisible(inRow(kSpars)),
  };
  inputs += sparEndInputs(shared, kSparStart, true);
  inputs += sparEndInputs(shared, kSparEnd, false);
  inputs += {
      choiceInput(kSparPath, QObject::tr("Path"), sparPaths(), QStringLiteral("straight"))
          .withHeading(
              QObject::tr("Spar path and cutout"), [](const CommandState&) { return true; },
              [](const CommandState& state, const CommandContext&) {
                return state.rows(kSpars) == 0 ? QString() : word(labelOf(sparPaths(), state.choice(kSparPath)));
              })
          .withChoices([](const CommandState& state) {
            Options paths = sparPaths();
            if (sparOnSurface(state.choice(kSparType))) {
              paths.removeLast(); // it follows the wing's surface, not a curve
            }
            for (auto& path : paths) {
              path.second = word(path.second);
            }
            return paths;
          })
          .withTooltip(QObject::tr("One straight line, a line in every panel, along the wing, or a curve of yours"))
          .withVisible(inRow(kSpars)),
      selectionInput(kSparCurves, QObject::tr("Curves"),
                     SelectKind::SketchCurve | SelectKind::Edge | SelectKind::Feature, 1, 0)
          .withAccepts([](const SelectionItem& item) {
            // A feature only for its curve, as a sweep's path.
            return item.kind != SelectKind::Feature || isFeatureCurve(item);
          })
          .withTooltip(QObject::tr("Sketch curves or edges that make the spar's axis"))
          .withVisible(own),
      checkInput(kSparChain, QObject::tr("Chain Selection"), true)
          .withTooltip(QObject::tr("Take the curves joined to the picked ones too"))
          .withVisible(own),
      checkInput(kFollowSweep, QObject::tr("Follow Sweep"), true)
          .withTooltip(QObject::tr("Off: the spar goes straight on along the chord"))
          .withVisible(follows),
      checkInput(kFollowDihedral, QObject::tr("Follow Dihedral"), true)
          .withTooltip(QObject::tr("Off: the spar goes straight on in height"))
          .withVisible(follows),
      checkInput(kFollowTwist, QObject::tr("Follow Twist"), true)
          .withTooltip(QObject::tr("Off: the spar's section keeps its angle"))
          .withVisible(follows),
      choiceInput(kSparVertical, QObject::tr("Height From"),
                  {{QStringLiteral("middle"), QStringLiteral("Middle")},
                   {QStringLiteral("chord"), QStringLiteral("Chord Line")},
                   {QStringLiteral("camber"), QStringLiteral("Camber Line")},
                   {QStringLiteral("upper"), QStringLiteral("Upper Surface")},
                   {QStringLiteral("lower"), QStringLiteral("Lower Surface")}},
                  QStringLiteral("middle"))
          .withTooltip(QObject::tr("What the spar's height is measured from; Middle: halfway between the surfaces"))
          .withVisible(inside),
      valueInput(kSparOffset, QObject::tr("Height Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Up from there; negative: down"))
          .withVisible(inside),
      valueInput(kSparRotation, QObject::tr("Rotation Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("Of the spar's section about its axis"))
          .withVisible(inside),
      choiceInput(kSparCutout, QObject::tr("Cutout"), cutouts(), QStringLiteral("hole"))
          .withTooltip(QObject::tr("What the spar cuts in the ribs: a hole, a slot from an edge, a recess, or nothing"))
          .withVisible(inRow(kSpars)),
      valueInput(kSparClearance, QObject::tr("Cutout Clearance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("Room all round the spar in the ribs; the spar keeps its size"))
          .withVisible(inRow(kSpars, [](const CommandState& state) {
            return state.choice(kSparCutout) != QStringLiteral("none");
          })),
  };
  return ofRows(inputs);
}

QVector<InputDef> ribInputs(const SharedPtr& shared, const RowsPtr& spars) {
  const auto divided = [](const QString& type) { return inRow(kRibs, is(kRibDistribution, type)); };
  const Shown doubled = inRow(kRibs, [](const CommandState& state) { return state.rows(kRibDoubled) > 0; });
  const Shown severalPanels =
      inRow(kRibs, [shared](const CommandState& state) { return structurePanels(*shared, state).size() > 1; });
  const Shown panelsAsked = inRow(kRibs, [shared](const CommandState& state) {
    return shared->source.panels.size() > 1 || state.choice(kRibPanelsUse) == kChosen;
  });
  const InputDef panels = panelList(shared, kRibPanels, true)
                              .withHeading(QObject::tr("Group panels"))
                              .withTooltip(QObject::tr("The panels this group's ribs are in"))
                              .withVisible(inRow(kRibs, is(kRibPanelsUse, kChosen)));
  const auto addPosition = addsPlace(shared, kRibPositions);
  QVector<InputDef> inputs{
      textInput(kRibName, QObject::tr("Name"))
          .withPlaceholder(QObject::tr("Rib"))
          .withTooltip(QObject::tr("The group's name in the table and, with a number, its ribs' names"))
          .withVisible(inRow(kRibs)),
      choiceInput(kRibPanelsUse, QObject::tr("Group Panels"),
                  {{kAll, QStringLiteral("All Panels")}, {kChosen, QStringLiteral("Chosen Panels")}}, kAll)
          .withTooltip(QObject::tr("The panels this group's ribs are in; All Panels: all of the structure's"))
          .withOnChange(startsList(panels, kRibPanelsUse))
          .withVisible(panelsAsked),
      choiceInput(kRibDistribution, QObject::tr("Distribution"),
                  {{QStringLiteral("max_spacing"), QStringLiteral("Maximum Spacing")},
                   {QStringLiteral("spacing"), QStringLiteral("Exact Spacing")},
                   {QStringLiteral("count"), QStringLiteral("Number of Ribs")},
                   {QStringLiteral("positions"), QStringLiteral("Chosen Places")}},
                  QStringLiteral("max_spacing"))
          .withTooltip(QObject::tr("Maximum Spacing: even spaces, none wider; Exact Spacing: what is left at the end"))
          .withOnChange([addPosition](CommandState& state, const CommandContext&) {
            if (state.choice(kRibDistribution) == QStringLiteral("positions") && state.rows(kRibPositions) == 0) {
              state.setRows(kRibPositions, 1);
              addPosition(state, 0);
            }
          })
          .withVisible(inRow(kRibs)),
      valueInput(kRibSpacing, QObject::tr("Spacing"), ValueKind::Length, QStringLiteral("50 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("From one rib's middle to the next one's along the span"))
          .withVisible(inRow(kRibs, [](const CommandState& state) {
            const QString type = state.choice(kRibDistribution);
            return type == QStringLiteral("max_spacing") || type == QStringLiteral("spacing");
          })),
      valueInput(kRibCount, QObject::tr("Ribs"), ValueKind::Unitless, QStringLiteral("6"))
          .withStepMinimum(2.0)
          .withTooltip(QObject::tr("In each panel, the ones at its two ends among them"))
          .withVisible(divided(QStringLiteral("count"))),
      valueInput(kRibThickness, QObject::tr("Thickness"), ValueKind::Length, QStringLiteral("2 mm"))
          .withStepMinimum(0.0, true)
          .withTooltip(QObject::tr("Of each rib, half on either side of its place"))
          .withVisible(inRow(kRibs)),
      materialChoice(shared, kRibMaterial, true)
          .withTooltip(QObject::tr("The ribs'; None: the one any new body has"))
          .withVisible(inRow(kRibs)),
      // A list ends the section it is in (InputDef::heading): each has one of
      // its own, after the plain fields, so that a folded section hides all.
      panels,
      listInput(kRibPositions, QObject::tr("Places"), placeInputs(shared, false), QObject::tr("Add Place"),
                QObject::tr("Place %1"), 0)
          .withHeading(QObject::tr("Rib places"))
          .withOnRowAdded(addPosition)
          .withTooltip(QObject::tr("A rib at each place, along the panels that are divided"))
          .withVisible(divided(QStringLiteral("positions"))),
      // The ends.
      checkInput(kRibRoot, QObject::tr("Rib at Root"), true)
          .withHeading(
              QObject::tr("Rib ends and boundaries"),
              [](const CommandState& state) {
                return state.checked(kRibRoot) && state.checked(kRibTip) && state.checked(kRibBoundary) &&
                       !given(state, kRibStartOffset) && !given(state, kRibEndOffset);
              },
              [](const CommandState& state, const CommandContext&) {
                if (state.rows(kRibs) == 0) {
                  return QString();
                }
                QStringList without;
                if (!state.checked(kRibRoot)) {
                  without << QObject::tr("no rib at the root");
                }
                if (!state.checked(kRibTip)) {
                  without << QObject::tr("no rib at the tip");
                }
                if (given(state, kRibStartOffset) || given(state, kRibEndOffset)) {
                  without << QObject::tr("with an offset");
                }
                return without.isEmpty() ? QObject::tr("a rib at each end") : without.join(QStringLiteral(", "));
              })
          .withTooltip(QObject::tr("Whether the wing's root has a rib"))
          .withVisible(inRow(kRibs)),
      checkInput(kRibTip, QObject::tr("Rib at Tip"), true)
          .withTooltip(QObject::tr("Whether the last panel's outer end has a rib"))
          .withVisible(inRow(kRibs)),
      checkInput(kRibBoundary, QObject::tr("Ribs Between Panels"), true)
          .withTooltip(QObject::tr("A rib where two panels meet; off: the ribs are divided over the panels together"))
          .withVisible(severalPanels),
      valueInput(kRibStartOffset, QObject::tr("Start Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far from the root the first rib is"))
          .withVisible(inRow(kRibs)),
      valueInput(kRibEndOffset, QObject::tr("End Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("How far from the tip the last rib is"))
          .withVisible(inRow(kRibs)),
      listInput(kRibDoubled, QObject::tr("Doubled Ribs"),
                {choiceInput(kBoundary, QObject::tr("Where"), {}, QString())
                     .withChoices([shared](const CommandState& state) {
                       const QString value = state.choice(kBoundary);
                       return withLost(boundaryOptions(*shared, state.whole()), value,
                                       QObject::tr("End of %1").arg(shared->source.panelName(value)));
                     })
                     .withTooltip(QObject::tr("The end that has two ribs side by side"))},
                QObject::tr("Add Doubled Rib"), QObject::tr("Pair %1"), 0)
          .withHeading(
              QObject::tr("Doubled ribs"), [](const CommandState& state) { return state.rows(kRibDoubled) == 0; },
              [](const CommandState& state, const CommandContext&) {
                const int count = state.rows(kRibDoubled);
                return count == 0 ? QObject::tr("none") : QObject::tr("%n pair(s)", nullptr, count);
              })
          .withOnRowAdded([shared](CommandState& state, int row) {
            QStringList taken;
            for (int i = 0; i < row; ++i) {
              taken << state.row(kRibDoubled, i).choice(kBoundary);
            }
            // The shared ends first: there a wing comes apart.
            Options options = boundaryOptions(*shared, state);
            std::rotate(options.begin(), options.begin() + 2, options.end());
            for (const auto& option : std::as_const(options)) {
              if (!taken.contains(option.first)) {
                state.setChoice(CommandState::rowKey(kRibDoubled, row, kBoundary), option.first);
                return;
              }
            }
          })
          .withTooltip(QObject::tr("Ends with two ribs, one on each side, for a wing that comes apart there"))
          .withVisible(inRow(kRibs)),
      valueInput(kRibDoubleGap, QObject::tr("Gap in Pair"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("Between the two ribs of a pair"))
          .withVisible(doubled),
      // The shape.
      choiceInput(kRibPrefix + kMode, QObject::tr("Shape"), modes(true), QStringLiteral("flat"))
          .withHeading(
              QObject::tr("Rib shape"),
              [](const CommandState& state) {
                return state.choice(kRibPrefix + kMode) == QStringLiteral("flat") &&
                       state.choice(kRibPrefix + kOrientation) == QStringLiteral("root") &&
                       state.choice(kRibGrain) == QStringLiteral("chord") &&
                       !given(state, kRibPrefix + kLeadingSetback) && !given(state, kRibPrefix + kTrailingSetback);
              },
              [](const CommandState& state, const CommandContext&) {
                if (state.rows(kRibs) == 0) {
                  return QString();
                }
                return QStringLiteral("%1, %2").arg(
                    word(labelOf(modes(true), state.choice(kRibPrefix + kMode))),
                    word(labelOf(orientations(true), state.choice(kRibPrefix + kOrientation))));
              })
          .withTooltip(QObject::tr("Flat: a plate of even thickness; Conforming: its edge follows the skin"))
          .withVisible(inRow(kRibs)),
      choiceInput(kRibPrefix + kOrientation, QObject::tr("Orientation"), orientations(true), QStringLiteral("root"))
          .withTooltip(QObject::tr("The plane of the ribs: from the root, the span, a spar or by an angle"))
          .withOnChange(choosesSpar(spars, kRibPrefix))
          .withVisible(inRow(kRibs)),
      sparChoice(spars, kRibPrefix + kOrientationSpar, QObject::tr("Spar"))
          .withTooltip(QObject::tr("The straight spar the ribs are square to"))
          .withVisible(inRow(kRibs, is(kRibPrefix + kOrientation, QStringLiteral("spar")))),
      valueInput(kRibPrefix + kOrientationAngle, QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("From the root's plane; positive: the trailing edge goes outwards"))
          .withVisible(inRow(kRibs, is(kRibPrefix + kOrientation, QStringLiteral("angle")))),
  };
  for (const ShapeField& field : shapeFields()) {
    inputs.append(valueInput(kRibPrefix + field.id, QObject::tr(field.label), field.kind, QLatin1String(field.plain))
                      .withStepMinimum(0.0)
                      .withTooltip(QObject::tr(field.tooltip))
                      .withVisible(inRow(kRibs)));
  }
  const auto allowance = [](const QString& field, const QString& skin, const QString& label, const QString& tooltip) {
    return valueInput(kRibPrefix + field, label, ValueKind::Length, QString())
        .withStepMinimum(0.0)
        .withAuto([skin](const CommandState& state, const CommandContext&) { return state.text(skin); })
        .withTooltip(tooltip)
        .withVisible(inRow(kRibs));
  };
  inputs += {
      allowance(kUpperAllowance, kSkinUpper, QObject::tr("Upper Allowance"),
                QObject::tr("Under the upper surface; empty: the skin's")),
      allowance(kLowerAllowance, kSkinLower, QObject::tr("Lower Allowance"),
                QObject::tr("Above the lower surface; empty: the skin's")),
      choiceInput(kRibGrain, QObject::tr("Grain"), grains(), QStringLiteral("chord"))
          .withTooltip(QObject::tr("The way the wood's grain runs in the ribs"))
          .withVisible(inRow(kRibs)),
      // Ribs out of the row.
      listInput(kRibExtra, QObject::tr("Extra Ribs"), placeInputs(shared, true), QObject::tr("Add Extra Rib"),
                QObject::tr("Extra rib %1"), 0)
          .withHeading(
              QObject::tr("Extra ribs"), [](const CommandState& state) { return state.rows(kRibExtra) == 0; },
              [](const CommandState& state, const CommandContext&) {
                const int count = state.rows(kRibExtra);
                return count == 0 ? QObject::tr("none") : QObject::tr("%n rib(s)", nullptr, count);
              })
          .withOnRowAdded(addsPlace(shared, kRibExtra))
          .withTooltip(QObject::tr("Ribs beside the evenly placed ones"))
          .withVisible(inRow(kRibs)),
      listInput(kRibExclude, QObject::tr("Left Out Ribs"),
                {choiceInput(kRib, QObject::tr("Rib"), {}, QString())
                     .withChoices([shared](const CommandState& state) {
                       return insideOptions(*shared, state.whole().text(kRibId), state.choice(kRib));
                     })
                     .withTooltip(QObject::tr("Counted from the panel's inner end, that end's own rib not counted"))},
                QObject::tr("Leave Out Rib"), QObject::tr("Left out rib %1"), 0)
          .withHeading(
              QObject::tr("Left out ribs"), [](const CommandState& state) { return state.rows(kRibExclude) == 0; },
              [](const CommandState& state, const CommandContext&) {
                const int count = state.rows(kRibExclude);
                return count == 0 ? QObject::tr("none") : QObject::tr("%n rib(s)", nullptr, count);
              })
          .withOnRowAdded([shared](CommandState& state, int row) {
            const Options options = insideOptions(*shared, state.text(kRibId), QString());
            if (!options.isEmpty()) {
              state.setChoice(CommandState::rowKey(kRibExclude, row, kRib), options.first().first);
            }
          })
          .withTooltip(QObject::tr("Evenly placed ribs that are not made"))
          .withVisible(inRow(kRibs)),
  };
  return ofRows(inputs);
}

QVector<InputDef> ownInputs(const SharedPtr& shared, const RowsPtr& ribs, const RowsPtr& spars,
                            const WingStructureParts& parts) {
  // What an empty field takes: the group's value.
  const auto ofGroup = [ribs](const QString& field) {
    return [ribs, field](const CommandState& state, const CommandContext&) {
      const QString group = partsOf(WingRibRef::fromChoice(state.choice(kOwnRib)).key).group;
      const int row = groupRow(state, *ribs, group);
      const QString text = row < 0 ? QString() : ribs->at(state, row).text(kRibPrefix + field);
      if (!text.isEmpty()) {
        return text;
      }
      return field == kUpperAllowance   ? state.text(kSkinUpper)
             : field == kLowerAllowance ? state.text(kSkinLower)
                                        : QString();
    };
  };
  const auto own = [ofGroup](const QString& field, const QString& label, ValueKind kind, const QString& tooltip) {
    return valueInput(kOwnPrefix + field, label, kind, QString())
        .withStepMinimum(0.0, field == kThickness)
        .withAuto(ofGroup(field))
        .withTooltip(tooltip)
        .withVisible(inRow(kOverrides));
  };
  QVector<InputDef> inputs{
      choiceInput(kOwnRib, QObject::tr("Rib"), {}, QString())
          .withChoices([shared](const CommandState& state) { return ribOptions(*shared, state.choice(kOwnRib)); })
          .withOnChange([](CommandState& state, const CommandContext&) { markRow(state, kOverrides); })
          .withTooltip(QObject::tr("The rib with values of its own; it keeps them while others come and go"))
          .withVisible(inRow(kOverrides)),
      own(kThickness, QObject::tr("Thickness"), ValueKind::Length, QObject::tr("This rib's; empty: the group's")),
      materialChoice(shared, kOwnPrefix + kMaterial, false)
          .withTooltip(QObject::tr("This rib's material"))
          .withVisible(inRow(kOverrides)),
      choiceInput(kOwnPrefix + kMode, QObject::tr("Shape"), modes(false), kInherited)
          .withTooltip(QObject::tr("Flat: a plate of even thickness; Conforming: its edge follows the skin"))
          .withVisible(inRow(kOverrides)),
      choiceInput(kOwnPrefix + kOrientation, QObject::tr("Orientation"), orientations(false), kInherited)
          .withTooltip(QObject::tr("This rib's plane"))
          .withOnChange(choosesSpar(spars, kOwnPrefix))
          .withVisible(inRow(kOverrides)),
      sparChoice(spars, kOwnPrefix + kOrientationSpar, QObject::tr("Spar"))
          .withTooltip(QObject::tr("The straight spar the rib is square to"))
          .withVisible(inRow(kOverrides, is(kOwnPrefix + kOrientation, QStringLiteral("spar")))),
      valueInput(kOwnPrefix + kOrientationAngle, QObject::tr("Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(QObject::tr("From the root's plane; positive: the trailing edge goes outwards"))
          .withVisible(inRow(kOverrides, is(kOwnPrefix + kOrientation, QStringLiteral("angle")))),
  };
  for (const ShapeField& field : shapeFields()) {
    inputs.append(own(field.id, QObject::tr(field.label), field.kind, QObject::tr(field.tooltip)));
  }
  inputs += {
      own(kUpperAllowance, QObject::tr("Upper Allowance"), ValueKind::Length,
          QObject::tr("Under the upper surface; empty: the group's or the skin's")),
      own(kLowerAllowance, QObject::tr("Lower Allowance"), ValueKind::Length,
          QObject::tr("Above the lower surface; empty: the group's or the skin's")),
      listInput(kOwnCutouts, QObject::tr("Own Cutouts"),
                {sparChoice(spars, kSpar, QObject::tr("Spar"))
                     .withTooltip(QObject::tr("The spar whose cutout is another one in this rib")),
                 choiceInput(kCutout, QObject::tr("Cutout"),
                             Options{{kInherited, QStringLiteral("As the Spar")}} + cutouts(), kInherited)
                     .withTooltip(QObject::tr("What the spar cuts in this rib")),
                 valueInput(kClearance, QObject::tr("Clearance"), ValueKind::Length, QString())
                     .withStepMinimum(0.0)
                     .withAuto([](const CommandState&, const CommandContext&) { return QString(); })
                     .withTooltip(QObject::tr("Room round the spar in this rib; empty: the spar's"))},
                QObject::tr("Add Cutout"), QObject::tr("Cutout %1"), 0)
          .withHeading(
              QObject::tr("Own cutouts"), [](const CommandState& state) { return state.rows(kOwnCutouts) == 0; },
              [](const CommandState& state, const CommandContext&) {
                const int count = state.rows(kOwnCutouts);
                return count == 0 ? QObject::tr("none") : QObject::tr("%n cutout(s)", nullptr, count);
              })
          .withOnRowAdded([spars](CommandState& state, int row) {
            QStringList taken;
            for (int i = 0; i < row; ++i) {
              taken << state.row(kOwnCutouts, i).choice(kSpar);
            }
            for (int i = 0; i < spars->count(state); ++i) {
              const QString id = spars->at(state, i).text(kSparId);
              if (!taken.contains(id)) {
                state.setChoice(CommandState::rowKey(kOwnCutouts, row, kSpar), id);
                return;
              }
            }
          })
          .withTooltip(QObject::tr("Cutouts of this rib that are not as the spars say"))
          .withVisible(inRow(kOverrides, [](const CommandState& state) {
            return state.rows(kSpars) > 0 || state.rows(kOwnCutouts) > 0;
          })),
      parts.ownOpenings(),
  };
  return ofRows(inputs);
}

} // namespace

// ---------------------------------------------------------------------------
// The panel

WingStructurePanel::WingStructurePanel() : m_shared(std::make_shared<WingStructureShared>()) {
  m_spars = std::make_shared<const EditedRows>(kSpars, QObject::tr("Spar"), sparInputs(m_shared),
                                               QStringList{kSparId, kSparGiven}, markedSpar);
  m_ribs = std::make_shared<const EditedRows>(kRibs, QObject::tr("Rib group"), ribInputs(m_shared, m_spars),
                                              QStringList{kRibId, kRibLastPlace}, markedRibGroup);
  const SharedPtr shared = m_shared;
  m_parts = WingStructureParts(m_shared, m_ribs, m_spars);
  m_overrides = std::make_shared<const EditedRows>(
      kOverrides, QObject::tr("Single rib"), ownInputs(m_shared, m_ribs, m_spars, m_parts), QStringList(),
      [shared](const CommandState& row) { return ribText(*shared, row.choice(kOwnRib)); });
}

std::vector<std::shared_ptr<const EditedRows>> WingStructurePanel::rows() const {
  std::vector<std::shared_ptr<const EditedRows>> all{m_ribs, m_overrides, m_spars};
  for (const RowsPtr& rows : m_parts.rows()) {
    all.push_back(rows);
  }
  return all;
}

QVector<InputDef> WingStructurePanel::tableInputs(const QString& list) const {
  const WingStructurePanel panel = *this;
  const SharedPtr shared = m_shared;
  const QString actions = list + QStringLiteral("_actions");
  RowsPtr rows = m_ribs;
  InputDef table;
  std::function<InputNote(const CommandState&)> note;
  QString tooltip;
  if (list == kSpars) {
    rows = m_spars;
    table = rows->table(QObject::tr("Spars"),
                        {QObject::tr("Mark"), QObject::tr("Name"), QObject::tr("Section"), QObject::tr("Size")},
                        [](const CommandState& row, int) {
                          return QStringList{sparMark(row), sparName(row), sparSectionText(row.choice(kSparType)),
                                             sizesText(row)};
                        });
    table.withFittedRows(1) // Name takes the width left
        .withHeading(QObject::tr("Spars"))
        .withTooltip(QObject::tr("The spars; a click on a spar's mark in the view selects it too"));
    note = [rows](const CommandState& state) {
      return rowsNote(state, *rows, QObject::tr("No spars"), markedSpar(state),
                      {QObject::tr("Add Spar"), QObject::tr("Duplicate Spar"), QObject::tr("Remove Spar")},
                      {QString(), QStringLiteral("copy"), QStringLiteral("delete")}, {Duplicate, Remove});
    };
    tooltip = QObject::tr("A new spar goes from the root to the tip at 30\u00a0% of the chord");
  } else if (list == kRibs) {
    table = rows->table(QObject::tr("Rib Groups"),
                        {QObject::tr("Mark"), QObject::tr("Name"), QObject::tr("Ribs"), QObject::tr("Thickness")},
                        [](const CommandState& row, int) {
                          return QStringList{ribGroupMark(row), ribGroupName(row), ribsText(row),
                                             row.text(kRibThickness)};
                        });
    table.withFittedRows(1) // Name takes the width left
        .withHeading(QObject::tr("Ribs"))
        .withTooltip(QObject::tr("Ribs placed together; a click on a group's mark in the view selects it too"));
    note = [rows](const CommandState& state) {
      return rowsNote(state, *rows, QObject::tr("No ribs"), markedRibGroup(state),
                      {QObject::tr("Add Rib Group"), QObject::tr("Duplicate Rib Group"),
                       QObject::tr("Remove Rib Group")},
                      {QString(), QStringLiteral("copy"), QStringLiteral("delete")}, {Duplicate, Remove});
    };
    tooltip = QObject::tr("Another group has a spacing, a thickness and panels of its own");
  } else if (m_parts.rows(list)) {
    rows = m_parts.rows(list);
    table = m_parts.table(list);
    note = [parts = m_parts, list](const CommandState& state) { return parts.note(list, state); };
    tooltip = WingStructureParts::noteTooltip(list);
  } else {
    rows = m_overrides;
    table = rows->table(QObject::tr("Single Ribs"), {QObject::tr("Rib"), QObject::tr("Own Values")},
                        [shared](const CommandState& row, int) {
                          const QString rib = row.choice(kOwnRib);
                          // The panel shows a leading warning sign as its icon.
                          const bool lost = isLost(*shared, WingRibRef::fromChoice(rib));
                          return QStringList{(lost ? QString(QChar(0x26A0)) : QString()) + ribText(*shared, rib),
                                             ownText(row)};
                        });
    table
        .withFittedRows(0) // Rib takes the width left
        .withHeading(
            QObject::tr("Single ribs"), [rows](const CommandState& state) { return rows->count(state) == 0; },
            [rows](const CommandState& state, const CommandContext&) {
              const int count = rows->count(state);
              return count == 0 ? QObject::tr("none with values of its own")
                                : QObject::tr("%n with values of its own", nullptr, count);
            })
        .withTooltip(QObject::tr("Ribs with values of their own; a click on one's mark in the view selects it too"));
    note = [rows, shared](const CommandState& state) {
      // The two that single ribs have: no copy, two of one rib mean nothing.
      return rowsNote(state, *rows, QObject::tr("Every rib is as its group"),
                      ribText(*shared, state.choice(kOwnRib)),
                      {QObject::tr("Add Single Rib"), QObject::tr("Remove Single Rib")},
                      {QString(), QStringLiteral("delete")}, {1});
    };
    tooltip = QObject::tr("Gives one rib a thickness, a material or a shape of its own");
  }

  table = rows->inView(table, [panel, list](const CommandState& state, const CommandContext&) {
    return panel.places(state, list);
  });
  // The row chosen, in the table or by its mark, is highlighted.
  const auto changed = table.onChange;
  table.withOnChange([changed, list](CommandState& state, const CommandContext& context) {
    changed(state, context);
    markRow(state, list);
  });
  const auto toggled = table.onToggle;
  table.withOnToggle([toggled, list](int element, CommandState& state) {
    toggled(element, state);
    markRow(state, list);
  });
  const bool single = list == kOverrides;
  table.withRowKeys(actions, {{Qt::Key_Insert, Add}, {Qt::Key_Delete, single ? 1 : static_cast<int>(Remove)}});
  return {table, noteInput(actions, note, nullptr)
                     .withTooltip(tooltip)
                     .withNoteEdit([panel, list, single](int action, CommandState& state, const CommandContext&) {
                       panel.doAction(list, single && action == 1 ? static_cast<int>(Remove) : action, state);
                     })};
}

QVector<InputDef> WingStructurePanel::checkInputs() const {
  const WingStructurePanel panel = *this;
  const SharedPtr shared = m_shared;
  const RowsPtr overrides = m_overrides;
  const Shown lost = [panel](const CommandState& state) { return panel.lostRow(state) >= 0; };
  const auto lostText = [panel, shared, overrides](const CommandState& state) {
    const int row = panel.lostRow(state);
    return row < 0 ? QString()
                   : placeWords(*shared,
                                partsOf(WingRibRef::fromChoice(overrides->at(state, row).choice(kOwnRib)).key).place);
  };
  return {
      noteInput(
          QStringLiteral("check"),
          [shared](const CommandState&) {
            InputNote note;
            const QString limit = QObject::tr("This checks how the structure fits, not how strong the wing is.");
            if (!shared->infoError.isEmpty()) {
              note.text = limit;
              note.notice = QObject::tr("The fit was not checked: %1").arg(shared->infoError);
              note.noticeLevel = NoticeLevel::Warning;
            } else if (shared->infoOf.isEmpty()) {
              note.text = limit;
            } else {
              note.text = shared->info.findings.empty()
                              ? QObject::tr("Everything fits. This checks how the structure fits, not how "
                                            "strong the wing is.")
                              : QObject::tr("Point at a line to see its place. This checks how the structure "
                                            "fits, not how strong the wing is.");
            }
            return note;
          },
          nullptr)
          .withHeading(QObject::tr("Check")),
      noteInput(
          QStringLiteral("lost"),
          [lostText](const CommandState& state) {
            InputNote note;
            note.notice = QObject::tr("%1 has values of its own, but the ribs are divided otherwise now and it is not "
                                      "there any more. Choose a rib for the values, or remove them.")
                              .arg(lostText(state));
            note.noticeLevel = NoticeLevel::Warning;
            note.actions = {QObject::tr("Remove Values")};
            return note;
          },
          nullptr)
          .withNoteEdit([panel](int, CommandState& state, const CommandContext&) { panel.removeLost(state); })
          .withTooltip(QObject::tr("Takes the single rib's values out of the structure"))
          .withVisible(lost),
      choiceInput(kLostRib, QObject::tr("Values Go To"), {}, QString())
          .withoutRepeat()
          .withoutMakeDefault()
          .withChoices([panel, shared, overrides](const CommandState& state) {
            Options options{{QString(), QObject::tr("Choose a rib")}};
            const int row = panel.lostRow(state);
            if (row < 0) {
              return options;
            }
            const QString key = WingRibRef::fromChoice(overrides->at(state, row).choice(kOwnRib)).key;
            QStringList offered;
            for (const WingStructureInfo::Unresolved& each : shared->info.unresolved) {
              if (each.rib == key && !each.excluded) {
                offered = each.choices;
              }
            }
            for (const auto& option : ribOptions(*shared, QString())) {
              const QString rib = WingRibRef::fromChoice(option.first).key;
              if (offered.isEmpty() || offered.contains(rib) || offered.contains(rib + QStringLiteral(":m"))) {
                options.append(option);
              }
            }
            return options;
          })
          .withOnChange([panel](CommandState& state, const CommandContext&) {
            panel.giveLost(state, state.choice(kLostRib));
          })
          .withTooltip(QObject::tr("The rib that gets the values of the one that is gone"))
          .withVisible(lost),
      // Last, with a heading of its own: rows of columns end a section.
      choiceInput(kFindings, QObject::tr("Findings"), {}, QString())
          .withHeading(QObject::tr("Findings"))
          .withChoiceColumns({QObject::tr("Finding")})
          .withFittedRows()
          .withoutRepeat()
          .withoutMakeDefault()
          .withChoices([shared, overrides](const CommandState& state) {
            // What differs first: a long line is cut at its end.
            Options options;
            for (std::size_t i = 0; i < shared->info.findings.size(); ++i) {
              const WingStructureInfo::Finding& finding = shared->info.findings[i];
              const QString about = aboutText(*shared, *overrides, state, finding);
              const QString said = modelMessage(userText(finding.message));
              options.append({QString::number(i + 1),
                              about.isEmpty() ? said
                                              : QObject::tr("%1: %2", "a rib and spars, Rib 4, S1, and what is wrong")
                                                    .arg(about, said)});
            }
            return options;
          })
          .withChoicePlaces([shared](const CommandState&, const QString& value) {
            const int index = value.toInt() - 1;
            return index < 0 || index >= static_cast<int>(shared->info.findings.size())
                       ? QJsonArray()
                       : placesInOccurrence(shared->info.findings[static_cast<std::size_t>(index)].places,
                                            shared->occurrence);
          })
          .withOnChange([shared, overrides](CommandState& state, const CommandContext&) {
            // The member it is about, highlighted as a row of its list is.
            const int index = state.choice(kFindings).toInt() - 1;
            if (index < 0 || index >= static_cast<int>(shared->info.findings.size())) {
              return;
            }
            const WingStructureInfo::Finding& finding = shared->info.findings[static_cast<std::size_t>(index)];
            QString mark;
            if (const WingStructureInfo::Rib* rib = findingRib(*shared, *overrides, state, finding); rib != nullptr) {
              mark = QStringLiteral("rib:") + rib->key;
              state.setChoice(kViewRib, ribChoice(rib->key, *rib));
            } else if (finding.rib.isEmpty() && !finding.parts.isEmpty()) {
              // The part does not fit the spar, not the other way round.
              mark = QStringLiteral("part:") + finding.parts.first();
            } else if (finding.rib.isEmpty() && !finding.spars.isEmpty()) {
              mark = QStringLiteral("spar:") + finding.spars.first();
            }
            state.setText(kMarked, mark);
            state.setText(kMarkedFinding, QStringLiteral("1"));
          })
          .withTooltip(QObject::tr("Places that do not fit; the pointer on a line shows where"))
          .withVisible([shared](const CommandState&) { return !shared->info.findings.empty(); }),
  };
}

QVector<InputDef> WingStructurePanel::viewInputs() const {
  const SharedPtr shared = m_shared;
  return {
      choiceInput(kView, QObject::tr("View"), views(), kViewTransparent)
          .withHeading(QObject::tr("Preview"))
          .withChoices([](const CommandState& state) {
            Options shown;
            for (const auto& view : views()) {
              // A skin covers what is under it; without one there is nothing to leave out.
              if (view.first != kViewNoSkins || state.rows(kSkins) > 0 || state.choice(kView) == kViewNoSkins) {
                shown.append({view.first, word(view.second)});
              }
            }
            return shown;
          })
          .withoutRepeat()
          .withoutMakeDefault()
          .withTooltip(QObject::tr("What is shown while this panel is open; it changes nothing that OK makes"))
          .withOnChange([shared](CommandState& state, const CommandContext&) {
            if (state.choice(kView) == kViewOnePanel && state.choice(kViewPanel).isEmpty()) {
              state.setChoice(kViewPanel, structurePanels(*shared, state).value(0));
            }
            if (state.choice(kView) == kViewOneRib && state.choice(kViewRib).isEmpty() && !shared->info.ribs.empty()) {
              state.setChoice(kViewRib, ribOptions(*shared, QString()).first().first);
            }
          }),
      panelChoice(shared, kViewPanel, QObject::tr("Shown Panel"), true)
          .withoutRepeat()
          .withoutMakeDefault()
          .withTooltip(QObject::tr("The section of the wing whose ribs and spars are shown"))
          .withVisible(is(kView, kViewOnePanel)),
      choiceInput(kViewRib, QObject::tr("Shown Rib"), {}, QString())
          .withoutRepeat()
          .withoutMakeDefault()
          .withChoices([shared](const CommandState& state) { return ribOptions(*shared, state.choice(kViewRib)); })
          .withTooltip(QObject::tr("The rib that is shown alone"))
          .withVisible(is(kView, kViewOneRib)),
  };
}

QVector<InputDef> WingStructurePanel::inputs() const {
  const SharedPtr shared = m_shared;
  const InputDef panels = panelList(shared, kPanels, false)
                              .withHeading(QObject::tr("Chosen panels"))
                              .withoutRepeat()
                              .withTooltip(QObject::tr("The sections of the wing that get ribs and spars"))
                              .withVisible(is(kPanelsUse, kChosen));
  QVector<InputDef> inputs{
      choiceInput(kPanelsUse, QObject::tr("Panels"),
                  {{kAll, QStringLiteral("All Panels")}, {kChosen, QStringLiteral("Chosen Panels")}}, kAll)
          .withHeading(QObject::tr("Panels"))
          .withoutRepeat()
          .withTooltip(QObject::tr("The sections of the wing the structure reaches over"))
          .withOnChange(startsList(panels, kPanelsUse)),
      choiceInput(kSides, QObject::tr("Sides"),
                  {{QStringLiteral("both"), QStringLiteral("Both Halves")},
                   {QStringLiteral("first"), QStringLiteral("First Half")},
                   {QStringLiteral("mirrored"), QStringLiteral("Mirrored Half")}},
                  QStringLiteral("both"))
          .withTooltip(QObject::tr("Which half of the wing the structure is made in"))
          .withVisible([shared](const CommandState&) { return shared->source.bothHalves; }),
      panels,
  };
  inputs += tableInputs(kRibs);
  inputs += ribInputs(shared, m_spars);
  inputs += tableInputs(kOverrides);
  inputs += ownInputs(shared, m_ribs, m_spars, m_parts);
  inputs += tableInputs(kSpars);
  inputs += sparInputs(shared);
  for (const QString& list : WingStructureParts::lists()) {
    inputs += tableInputs(list);
    inputs += m_parts.inputs(list);
  }
  inputs += {
      valueInput(kSkinUpper, QObject::tr("Upper Skin"), ValueKind::Length, QStringLiteral("0 mm"))
          .withHeading(QObject::tr("Skin allowance"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("Room for a skin between the upper surface and the ribs, square to the surface")),
      valueInput(kSkinLower, QObject::tr("Lower Skin"), ValueKind::Length, QStringLiteral("0 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("Room for a skin between the lower surface and the ribs, square to the surface")),
      choiceInput(kOutput, QObject::tr("Make"), outputs(), QStringLiteral("bodies"))
          .withHeading(
              QObject::tr("Output"), [](const CommandState&) { return true; },
              [](const CommandState& state, const CommandContext&) {
                return word(labelOf(outputs(), state.choice(kOutput)));
              })
          .withTooltip(QObject::tr("A body or a component for each rib and spar, or one body of all that touch")),
      choiceInput(kSourceUse, QObject::tr("Wing Is"),
                  {{QStringLiteral("reference"), QStringLiteral("Reference")},
                   {QStringLiteral("physical"), QStringLiteral("Physical Body")}},
                  QStringLiteral("reference"))
          .withTooltip(QObject::tr("Reference: the wing's body is left out of the mass, the Bill of Materials "
                                   "and exports")),
      valueInput(kMinimumMaterial, QObject::tr("Minimum Material"), ValueKind::Length, QStringLiteral("2 mm"))
          .withStepMinimum(0.0)
          .withTooltip(QObject::tr("Less than this between a cutout and an edge is told in the check")),
  };
  inputs += checkInputs();
  inputs += viewInputs();
  return inputs;
}

// ---------------------------------------------------------------------------
// Edits

void WingStructurePanel::setSpacing(CommandState& state, const QString& text) const {
  const QString before = m_shared->spacing;
  m_shared->spacing = text;
  if (text.isEmpty() || text == before) {
    return;
  }
  // Those the user has not touched.
  const int now = m_ribs->current(state);
  for (int i = 0; !before.isEmpty() && i < m_ribs->count(state); ++i) {
    const QString key = i == now ? kRibSpacing : CommandState::rowKey(kRibs, i, kRibSpacing);
    if (state.text(key) == before) {
      state.setText(key, text);
      state.setValue(key, std::nan(""));
    }
  }
}

void WingStructurePanel::addRibs(CommandState& state) const {
  const QString id = nextId(state, *m_ribs, kRibId, QLatin1Char('r'));
  m_ribs->add(state, m_ribs->count(state));
  state.setText(kRibId, id);
  if (m_shared->spacing.isEmpty()) {
    m_shared->spacing = state.text(kRibSpacing);
  } else {
    state.setText(kRibSpacing, m_shared->spacing);
    state.setValue(kRibSpacing, std::nan(""));
  }
}

void WingStructurePanel::addSpar(CommandState& state) const {
  const QString id = nextId(state, *m_spars, kSparId, QLatin1Char('s'));
  m_spars->add(state, m_spars->count(state));
  state.setText(kSparId, id);
  const QStringList panels = structurePanels(*m_shared, state);
  state.setChoice(kSparStart + kPanel, panels.value(0));
  state.setChoice(kSparEnd + kPanel, panels.isEmpty() ? QString() : panels.last());
}

void WingStructurePanel::addOverride(CommandState& state) const {
  // The highlighted rib, or the first one that has no values of its own.
  QStringList taken;
  for (int i = 0; i < m_overrides->count(state); ++i) {
    const WingRibRef meant = WingRibRef::fromChoice(m_overrides->at(state, i).choice(kOwnRib));
    if (const std::optional<QString> now = m_shared->info.keyNow(meant)) {
      taken << ofBothHalves(*now);
    }
  }
  const QString marked = state.text(kMarked);
  QString chosen;
  for (const auto& option : ribOptions(*m_shared, QString())) {
    const QString key = WingRibRef::fromChoice(option.first).key;
    const bool wanted = marked == QStringLiteral("rib:") + key;
    if (!taken.contains(key) && (chosen.isEmpty() || wanted)) {
      chosen = option.first;
    }
  }
  m_overrides->add(state, m_overrides->count(state));
  state.setChoice(kOwnRib, chosen);
}

void WingStructurePanel::doAction(const QString& list, int action, CommandState& state) const {
  if (action == Add) {
    if (list == kRibs) {
      addRibs(state);
    } else if (list == kSpars) {
      addSpar(state);
    } else if (m_parts.rows(list)) {
      m_parts.add(list, state);
    } else {
      addOverride(state);
    }
  } else if (m_parts.rows(list)) {
    if (action == Duplicate) {
      m_parts.duplicate(list, state);
    } else if (action == Remove) {
      m_parts.remove(list, state);
    }
  } else if (list == kRibs && m_ribs->count(state) > 0) {
    const QString id = state.text(kRibId);
    if (action == Duplicate) {
      const QString copy = nextId(state, *m_ribs, kRibId, QLatin1Char('r'));
      m_ribs->duplicate(state, m_ribs->current(state));
      state.setText(kRibId, copy);
    } else if (action == Remove) {
      rememberRows(state, *m_ribs, kRibId);
      m_ribs->remove(state, m_ribs->current(state));
      // The own values of its ribs go with it.
      for (int i = m_overrides->count(state) - 1; i >= 0; --i) {
        if (partsOf(WingRibRef::fromChoice(m_overrides->at(state, i).choice(kOwnRib)).key).group == id) {
          m_overrides->remove(state, i);
        }
      }
      m_parts.groupRemoved(id, state);
    }
  } else if (list == kSpars && m_spars->count(state) > 0) {
    const QString id = state.text(kSparId);
    if (action == Duplicate) {
      const QString copy = nextId(state, *m_spars, kSparId, QLatin1Char('s'));
      m_spars->duplicate(state, m_spars->current(state));
      state.setText(kSparId, copy);
    } else if (action == Remove) {
      rememberRows(state, *m_spars, kSparId);
      m_spars->remove(state, m_spars->current(state));
      // So do its cutouts of single ribs.
      const int now = m_overrides->current(state);
      for (int i = 0; i < m_overrides->count(state); ++i) {
        const QString cut = i == now ? kOwnCutouts : CommandState::rowKey(kOverrides, i, kOwnCutouts);
        for (int k = state.rows(cut) - 1; k >= 0; --k) {
          if (state.choice(CommandState::rowKey(cut, k, kSpar)) == id) {
            state.removeRow(cut, k);
          }
        }
      }
    }
  } else if (list == kOverrides && action == Remove && m_overrides->count(state) > 0) {
    m_overrides->remove(state, m_overrides->current(state));
  }
  markRow(state, list);
}

int WingStructurePanel::lostRow(const CommandState& state) const {
  for (int i = 0; !m_shared->info.unresolved.empty() && i < m_overrides->count(state); ++i) {
    if (isLost(*m_shared, WingRibRef::fromChoice(m_overrides->at(state, i).choice(kOwnRib)))) {
      return i;
    }
  }
  return -1;
}

void WingStructurePanel::giveLost(CommandState& state, const QString& rib) const {
  const int row = lostRow(state);
  if (row < 0 || rib.isEmpty()) {
    return;
  }
  m_overrides->choose(state, row);
  state.setChoice(kOwnRib, rib);
  state.setChoice(kLostRib, QString());
  markRow(state, kOverrides);
}

void WingStructurePanel::removeLost(CommandState& state) const {
  if (const int row = lostRow(state); row >= 0) {
    m_overrides->remove(state, row);
    markRow(state, kOverrides);
  }
}

void WingStructurePanel::start(CommandState& state) const {
  addRibs(state);
  markRow(state, kRibs);
}

namespace {

// The line chosen in Findings stays with its finding when the next check
// has it too; else nothing is chosen, and the row selected before it is
// highlighted again.
void followFinding(CommandState& state, const std::vector<WingStructureInfo::Finding>& before,
                   const std::vector<WingStructureInfo::Finding>& now) {
  if (state.choice(kFindings).isEmpty()) {
    return;
  }
  const int chosen = state.choice(kFindings).toInt() - 1;
  if (chosen >= 0 && chosen < static_cast<int>(before.size())) {
    const WingStructureInfo::Finding& one = before[static_cast<std::size_t>(chosen)];
    const auto it = std::find_if(now.begin(), now.end(), [&one](const WingStructureInfo::Finding& other) {
      return other.kind == one.kind && other.message == one.message && other.rib == one.rib &&
             other.spars == one.spars && other.parts == one.parts;
    });
    if (it != now.end()) {
      state.setChoice(kFindings, QString::number(it - now.begin() + 1));
      return;
    }
  }
  state.setChoice(kFindings, QString());
  if (!state.text(kMarkedFinding).isEmpty()) {
    state.setText(kMarkedFinding, QString());
    state.setText(kMarked, rowMark(state, state.text(kMarkedList)));
  }
}

} // namespace

void WingStructurePanel::tellInfo(CommandState& state, const QJsonObject& answer, const QString& failure) const {
  WingStructureShared& shared = *m_shared;
  const QString told = answer.value(QStringLiteral("error")).toString();
  std::vector<WingStructureInfo::Finding> before;
  before.swap(shared.info.findings);
  if (failure.isEmpty() && told.isEmpty()) {
    shared.info = readWingStructureInfo(answer);
    shared.infoError.clear();
    shared.infoAbout.clear();
    followFinding(state, before, shared.info.findings);
    return;
  }
  followFinding(state, before, {});
  shared.infoError = failure.isEmpty() ? modelMessage(userText(told)) : failure;
  shared.info.unresolved.clear();
  shared.info.found.clear();
  shared.info.spars.clear();
  shared.info.parts.clear();
  for (WingStructureInfo::Rib& rib : shared.info.ribs) {
    rib.outline.clear();
    rib.openings.clear();
  }
  // The part first: with a spar too, it is the part that does not suit it.
  const QString aboutBefore = shared.infoAbout;
  shared.infoAbout.clear();
  if (!told.isEmpty()) {
    const QString part = answer.value(QStringLiteral("parts")).toArray().at(0).toString();
    shared.infoAbout = part.isEmpty() ? answer.value(QStringLiteral("spars")).toArray().at(0).toString() : part;
  }
  const QString partList = WingStructureParts::listOf(shared.infoAbout);
  const QString list = partList.isEmpty() ? kSpars : partList;
  const RowsPtr rows = partList.isEmpty() ? m_spars : m_parts.rows(partList);
  const QString id = partList.isEmpty() ? kSparId : WingStructureParts::idKey(partList);
  for (int i = 0; !shared.infoAbout.isEmpty() && i < rows->count(state); ++i) {
    if (rows->at(state, i).text(id) != shared.infoAbout) {
      continue;
    }
    shared.infoError = QObject::tr("%1: %2", "a spar, S2 (Main), and what is wrong with it")
                           .arg(rows->nameOf(state, i), shared.infoError);
    // Once: the user may go on in another row.
    if (shared.infoAbout != aboutBefore) {
      if (i != rows->current(state)) {
        rows->choose(state, i);
      }
      markRow(state, list);
    }
    break;
  }
}

QJsonArray WingStructurePanel::showWing(const QJsonArray& bodies, const QString& uid, bool show) {
  QJsonArray commands;
  for (const QJsonValue& entry : bodies) {
    const QJsonObject body = entry.toObject();
    const QString id = body.value(QStringLiteral("uid")).toString();
    if (!uid.isEmpty() && id.startsWith(uid + QLatin1Char('.')) &&
        body.value(QStringLiteral("visible")).toBool(true) != show) {
      commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_body_visible")},
                                  {QStringLiteral("uid"), id},
                                  {QStringLiteral("visible"), show}});
    }
  }
  return commands;
}

// ---------------------------------------------------------------------------
// The view

bool WingStructurePanel::shows(const CommandState& state, qint64 number) const {
  const std::optional<WingStructureBody> body = WingStructureBody::of(number);
  const QString view = state.choice(kView);
  if (view == kViewOuter) {
    return false;
  }
  if (!body || body->kind == WingStructureBody::Kind::Joined) {
    return true;
  }
  using Kind = WingStructureBody::Kind;
  const bool rib = body->kind == Kind::Rib;
  if (view == kViewRibs || view == kViewSpars) {
    return body->kind == (view == kViewRibs ? Kind::Rib : Kind::Spar);
  }
  if (view == kViewNoSkins) {
    return body->kind != Kind::Skin;
  }
  if (view == kViewOneRib) {
    const WingStructureInfo::Rib* one = m_shared->info.rib(WingRibRef::fromChoice(state.choice(kViewRib)));
    return one != nullptr && one->body == number;
  }
  if (view == kViewInterference) {
    return m_shared->info.found.contains(number);
  }
  if (view != kViewOnePanel) {
    return true;
  }
  const QStringList panels = structurePanels(*m_shared, state);
  const QString panel = state.choice(kViewPanel).isEmpty() ? panels.value(0) : state.choice(kViewPanel);
  if (rib) {
    return ribInPanel(*m_shared, panels, number, panel);
  }
  if (body->panel > 0) {
    return panel == QStringLiteral("p%1").arg(body->panel);
  }
  if (body->kind == Kind::Joint) {
    // In the panels on both sides of it.
    const RowsPtr joints = m_parts.rows(kJoints);
    for (int i = 0; i < joints->count(state); ++i) {
      const CommandState joint = joints->at(state, i);
      if (joint.text(WingStructureParts::idKey(kJoints)) == QStringLiteral("j%1").arg(body->part)) {
        const qsizetype inner = panels.indexOf(joint.choice(kJointAt)); // -1 at the root
        const qsizetype at = panels.indexOf(panel);
        return at == inner || at == inner + 1;
      }
    }
    return true;
  }
  if (body->kind != Kind::Spar) {
    return true;
  }
  // One body of several panels: those from its start to its end.
  for (int i = 0; i < m_spars->count(state); ++i) {
    const CommandState spar = m_spars->at(state, i);
    if (spar.text(kSparId) == QStringLiteral("s%1").arg(body->spar)) {
      const qsizetype at = panels.indexOf(panel);
      const qsizetype start = panels.indexOf(spar.choice(kSparStart + kPanel));
      const qsizetype end = panels.indexOf(spar.choice(kSparEnd + kPanel));
      return at >= std::min(start, end) && at <= std::max(start, end);
    }
  }
  return true;
}

CommandDef::PreviewLooks WingStructurePanel::looks(const CommandState& state) const {
  const QString view = state.choice(kView);
  CommandDef::PreviewLooks looks;
  looks.name = labelOf(views(), view);
  if (view == kViewOnePanel) {
    looks.name += QStringLiteral(": ") + m_shared->source.panelName(state.choice(kViewPanel));
  } else if (view == kViewOneRib) {
    looks.name += QStringLiteral(": ") + ribText(*m_shared, state.choice(kViewRib));
  } else if (view == kViewInterference) {
    QList<qint64> members = m_shared->info.found.values();
    std::sort(members.begin(), members.end());
    QStringList names;
    for (const qint64 member : std::as_const(members)) {
      names << QString::number(member);
    }
    looks.name += QStringLiteral(": ") + (names.isEmpty() ? QStringLiteral("none") : names.join(QLatin1Char(' ')));
  }
  using Look = CommandDef::PreviewLook;
  const bool alone =
      view == kViewStructure || view == kViewRibs || view == kViewSpars || view == kViewNoSkins;
  const Look wing = alone ? Look::Hidden : view == kViewAll || view == kViewOuter ? Look::Shown : Look::SeeThrough;
  for (const auto& [uid, shape] : m_shared->wingBodies) {
    looks.beside.push_back({uid, m_shared->occurrence, shape, m_shared->world});
  }
  const QString source = m_shared->source.uid + QLatin1Char('.');
  const WingStructurePanel panel = *this;
  looks.of = [panel, state, wing, source](const QString& uid, bool made) {
    if (!made) {
      return uid.startsWith(source) ? wing : Look::Shown;
    }
    const std::optional<qint64> number = wingStructureBodyNumber(uid);
    return !number || panel.shows(state, *number) ? Look::Shown : Look::Hidden;
  };
  return looks;
}

CommandDef::PreviewTone WingStructurePanel::tone(const QString& uid) {
  const std::optional<qint64> number = wingStructureBodyNumber(uid);
  const std::optional<WingStructureBody> body = number ? WingStructureBody::of(*number) : std::nullopt;
  // What lies in the ribs or turns beside them stands out from them.
  using Kind = WingStructureBody::Kind;
  return body && (body->kind == Kind::Spar || body->kind == Kind::Joint || body->kind == Kind::Control)
             ? CommandDef::PreviewTone::Part
             : CommandDef::PreviewTone::Plain;
}

namespace {

// The ends of spars nearer each other than this share of the structure's size
// have their dots off different ways or on lines of different lengths.
constexpr double kEndsClose = 0.25;

// The diagonal of the box round every rib and spar.
double structureSize(const WingStructureInfo& info) {
  Bnd_Box box;
  for (const WingStructureInfo::Rib& rib : info.ribs) {
    for (const gp_Pnt& point : rib.outline) {
      box.Add(point);
    }
  }
  for (const WingStructureInfo::Spar& spar : info.spars) {
    for (const std::vector<gp_Pnt>& axis : spar.axes) {
      for (const gp_Pnt& point : axis) {
        box.Add(point);
      }
    }
  }
  return box.IsVoid() ? 0.0 : std::sqrt(box.SquareExtent());
}

// The outermost piece of a spar that is shown, on the first half that has
// one; its axis ends at the outer end. Null when none is.
const std::vector<gp_Pnt>* outerPiece(const WingStructureInfo::Spar& spar,
                                      const std::function<bool(qint64)>& shown) {
  const std::vector<gp_Pnt>* piece = nullptr;
  bool half = false;
  for (std::size_t i = 0; i < spar.axes.size(); ++i) {
    const auto at = static_cast<qsizetype>(i);
    const bool mirrored = at < spar.mirrored.size() && spar.mirrored.at(at);
    const bool hidden = at < spar.bodies.size() && !shown(spar.bodies.at(at));
    if (hidden || spar.axes[i].empty() || (piece != nullptr && mirrored != half)) {
      continue;
    }
    piece = &spar.axes[i];
    half = mirrored;
  }
  return piece;
}

// The direction in which an axis would go on past its last point.
std::optional<gp_Dir> wayOn(const std::vector<gp_Pnt>& axis) {
  for (std::size_t i = axis.size(); i > 1; --i) {
    const gp_Vec way(axis[i - 2], axis.back());
    if (way.Magnitude() > 1e-9) {
      return gp_Dir(way);
    }
  }
  return std::nullopt;
}

// Where a spar's dot stands (EditedRows::Place): off its end, that way, on a
// line of that length.
struct SparEnd {
  gp_Pnt at;
  gp_Dir away;
  int line = 0;
};

// The dot of a spar that ends at `at` going `way`, clear of those of the spars
// that end within `reach` of it: on past the end along the spar; off to the side where
// they all lie on the other one; and on a longer line than one that goes the
// same way. The lines are pixels on the screen, so the dots are apart at any
// zoom.
SparEnd standing(const gp_Pnt& at, const gp_Dir& way, const std::vector<SparEnd>& before, double reach) {
  std::vector<SparEnd> beside;
  std::copy_if(before.begin(), before.end(), std::back_inserter(beside),
               [&at, reach](const SparEnd& other) { return at.Distance(other.at) < reach; });
  SparEnd end{at, way};
  // From another spar's end to this one, square to the spar.
  const auto across = [&at, &way](const SparEnd& other) {
    const gp_Vec along(way);
    const gp_Vec between(other.at, at);
    return between - along * between.Dot(along);
  };
  const auto nearest = std::min_element(beside.begin(), beside.end(), [&at](const SparEnd& a, const SparEnd& b) {
    return at.Distance(a.at) < at.Distance(b.at);
  });
  if (nearest != beside.end()) {
    const gp_Vec side = across(*nearest);
    if (side.Magnitude() > 1e-9 && std::all_of(beside.begin(), beside.end(), [&](const SparEnd& other) {
          return across(other).Dot(side) > 0.0;
        })) {
      end.away = gp_Dir(side);
    }
  }
  while (std::any_of(beside.begin(), beside.end(), [&end](const SparEnd& other) {
    return other.line == end.line && other.away.Dot(end.away) > 0.5;
  })) {
    ++end.line;
  }
  return end;
}

} // namespace

std::vector<EditedRows::Place> WingStructurePanel::places(const CommandState& state, const QString& list) const {
  const WingStructureInfo& info = m_shared->info;
  std::vector<EditedRows::Place> places;
  const auto placeAt = [&](int row, gp_Pnt at, const QString& text) {
    places.push_back({row, at.Transformed(m_shared->world), text});
  };
  // The middle of a rib's outline.
  const auto middle = [](const std::vector<gp_Pnt>& outline) {
    gp_XYZ sum(0.0, 0.0, 0.0);
    for (const gp_Pnt& point : outline) {
      sum += point.XYZ();
    }
    return gp_Pnt(sum / static_cast<double>(outline.size()));
  };
  if (list == kSpars) {
    std::vector<SparEnd> ends;
    const double reach = kEndsClose * structureSize(info);
    for (int i = 0; i < m_spars->count(state); ++i) {
      const CommandState row = m_spars->at(state, i);
      const QString id = row.text(kSparId);
      const auto spar = std::find_if(info.spars.begin(), info.spars.end(),
                                     [&id](const WingStructureInfo::Spar& one) { return one.id == id; });
      const std::vector<gp_Pnt>* piece =
          spar == info.spars.end()
              ? nullptr
              : outerPiece(*spar, [this, &state](qint64 body) { return shows(state, body); });
      if (piece == nullptr) {
        continue;
      }
      const gp_Pnt at = piece->back().Transformed(m_shared->world);
      const std::optional<gp_Dir> way = wayOn(*piece);
      if (!way) {
        places.push_back({i, at, sparMark(row)}); // a point: no way off it
        continue;
      }
      ends.push_back(standing(at, way->Transformed(m_shared->world), ends, reach));
      places.push_back({i, at, sparMark(row), ends.back().away, ends.back().line});
    }
    return places;
  }
  if (const RowsPtr rows = m_parts.rows(list)) {
    for (int i = 0; i < rows->count(state); ++i) {
      const CommandState row = rows->at(state, i);
      const QString id = row.text(WingStructureParts::idKey(list));
      std::optional<gp_Pnt> at;
      if (list == kLightening) {
        // In the first of them that is shown.
        for (const WingStructureInfo::Rib& rib : info.ribs) {
          for (const auto& opening : rib.openings) {
            if (!at && opening.first == id && !opening.second.empty() && shows(state, rib.body)) {
              at = middle(opening.second);
            }
          }
        }
      }
      for (const WingStructureInfo::Part& part : info.parts) {
        for (const WingStructureInfo::Part::Member& member : part.members) {
          if (!at && part.id == id && member.at && shows(state, member.body)) {
            at = member.at;
          }
        }
      }
      if (at) {
        placeAt(i, *at, WingStructureParts::mark(list, row));
      }
    }
    return places;
  }
  // The ribs with values of their own, each with a mark, and the others.
  QSet<qint64> own;
  for (int i = 0; i < m_overrides->count(state); ++i) {
    const WingStructureInfo::Rib* rib =
        info.rib(WingRibRef::fromChoice(m_overrides->at(state, i).choice(kOwnRib)));
    if (rib == nullptr) {
      continue;
    }
    own.insert(rib->body);
    if (list == kOverrides && !rib->outline.empty() && shows(state, rib->body)) {
      placeAt(i, middle(rib->outline), numberIn(rib->name));
    }
  }
  if (list == kOverrides) {
    return places;
  }
  // One mark for a group, however many ribs it has: any of them would
  // select the same row. The middle one of those shown, where no single
  // rib's mark is.
  for (int i = 0; i < m_ribs->count(state); ++i) {
    const QString id = m_ribs->at(state, i).text(kRibId);
    std::vector<const WingStructureInfo::Rib*> shown;
    for (const WingStructureInfo::Rib& rib : info.ribs) {
      const KeyParts parts = partsOf(rib.key);
      if (parts.group == id && !rib.outline.empty() && !own.contains(rib.body) && shows(state, rib.body)) {
        shown.push_back(&rib);
      }
    }
    if (!shown.empty()) {
      placeAt(i, middle(shown[shown.size() / 2]->outline), ribGroupMark(m_ribs->at(state, i)));
    }
  }
  return places;
}

std::vector<std::vector<gp_Pnt>> WingStructurePanel::marked(const CommandState& state) const {
  const QString marked = state.text(kMarked);
  const QString kind = marked.section(QLatin1Char(':'), 0, 0);
  const QString what = marked.section(QLatin1Char(':'), 1);
  std::vector<std::vector<gp_Pnt>> lines;
  const auto add = [&](const std::vector<gp_Pnt>& points, bool closed) {
    if (points.size() < 2) {
      return;
    }
    std::vector<gp_Pnt> line;
    line.reserve(points.size() + 1);
    for (const gp_Pnt& point : points) {
      line.push_back(point.Transformed(m_shared->world));
    }
    if (closed && line.front().Distance(line.back()) > 1e-9) {
      line.push_back(line.front());
    }
    lines.push_back(std::move(line));
  };
  if (kind == QStringLiteral("spar")) {
    for (const WingStructureInfo::Spar& spar : m_shared->info.spars) {
      for (std::size_t i = 0; spar.id == what && i < spar.axes.size(); ++i) {
        const auto at = static_cast<qsizetype>(i);
        if (at >= spar.bodies.size() || shows(state, spar.bodies.at(at))) {
          add(spar.axes[i], false);
        }
      }
    }
  } else if (kind == QStringLiteral("rib")) {
    if (const WingStructureInfo::Rib* rib = m_shared->info.rib(WingRibRef::fromChoice(what));
        rib != nullptr && shows(state, rib->body)) {
      add(rib->outline, true);
    }
  } else if (kind == QStringLiteral("group")) {
    for (const WingStructureInfo::Rib& rib : m_shared->info.ribs) {
      if (partsOf(rib.key).group == what && shows(state, rib.body)) {
        add(rib.outline, true);
      }
    }
  } else if (kind == QStringLiteral("part")) {
    for (const WingStructureInfo::Part& part : m_shared->info.parts) {
      for (const WingStructureInfo::Part::Member& member : part.members) {
        for (const std::vector<gp_Pnt>& line : member.lines) {
          if (part.id == what && shows(state, member.body)) {
            add(line, line.size() > 2); // two points are an axis
          }
        }
      }
    }
    for (const WingStructureInfo::Rib& rib : m_shared->info.ribs) {
      for (const auto& opening : rib.openings) {
        if (opening.first == what && shows(state, rib.body)) {
          add(opening.second, true);
        }
      }
    }
  }
  return lines;
}

} // namespace mitcad::cmd
