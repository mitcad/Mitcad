// SPDX-License-Identifier: MIT
// The inputs of what a Wing Structure has beside its ribs and spars
// (WingStructureParts.hpp, mitcad#7785;
// app/command-notes/wing-structure-parts.md).
#include "WingStructureParts.hpp"

#include <algorithm>
#include <functional>
#include <initializer_list>
#include <utility>

#include <QObject>
#include <QtGlobal>

#include "WingStructureInputs.hpp"
#include "WingStructureRows.hpp"

// The panel shows a choice's labels translated in the context Choice.
[[maybe_unused]] static const char* const kWingPartChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "Leading Edge"),
    QT_TRANSLATE_NOOP("Choice", "Trailing Edge"),
    QT_TRANSLATE_NOOP("Choice", "Fitted to the Wing"),
    QT_TRANSLATE_NOOP("Choice", "Triangular"),
    QT_TRANSLATE_NOOP("Choice", "Rectangular"),
    QT_TRANSLATE_NOOP("Choice", "Round"),
    QT_TRANSLATE_NOOP("Choice", "Sketch Profile"),
    QT_TRANSLATE_NOOP("Choice", "Along the Span"),
    QT_TRANSLATE_NOOP("Choice", "Along the Chord"),
    QT_TRANSLATE_NOOP("Choice", "Diagonal"),
    QT_TRANSLATE_NOOP("Choice", "Sheeting"),
    QT_TRANSLATE_NOOP("Choice", "Hollow Shell"),
    QT_TRANSLATE_NOOP("Choice", "Both Surfaces"),
    QT_TRANSLATE_NOOP("Choice", "At a Spar"),
    QT_TRANSLATE_NOOP("Choice", "Ellipse"),
    QT_TRANSLATE_NOOP("Choice", "Rounded Rectangle"),
    QT_TRANSLATE_NOOP("Choice", "Along the Rib"),
    QT_TRANSLATE_NOOP("Choice", "All Groups"),
    QT_TRANSLATE_NOOP("Choice", "Chosen Groups"),
    QT_TRANSLATE_NOOP("Choice", "Angled"),
    QT_TRANSLATE_NOOP("Choice", "Aileron"),
    QT_TRANSLATE_NOOP("Choice", "Flap"),
};

namespace mitcad::cmd {

using namespace wingstructure;

namespace wingstructure {

const Options& grains() {
  static const Options ways{{QStringLiteral("span"), QStringLiteral("Along the Span")},
                            {QStringLiteral("chord"), QStringLiteral("Along the Chord")},
                            {QStringLiteral("diagonal"), QStringLiteral("Diagonal")}};
  return ways;
}

} // namespace wingstructure

namespace {

const QString kByEdge = QStringLiteral("edge");
const QString kBySpar = QStringLiteral("spar");
const QString kLightLast = QStringLiteral("light_last"); // the last kept part's number, no input

// What the lists have alike.
struct ListWords {
  QString list;
  QString prefix;
  QChar letter;
};

const QVector<ListWords>& listWords() {
  static const QVector<ListWords> words{{kEdges, kEdgePrefix, QLatin1Char('e')},
                                        {kSkins, kSkinPrefix, QLatin1Char('k')},
                                        {kLightening, kLightPrefix, QLatin1Char('l')},
                                        {kJoints, kJointPrefix, QLatin1Char('j')},
                                        {kControls, kControlPrefix, QLatin1Char('c')}};
  return words;
}

const ListWords* wordsOf(const QString& list) {
  const auto it = std::find_if(listWords().begin(), listWords().end(),
                               [&list](const ListWords& one) { return one.list == list; });
  return it == listWords().end() ? nullptr : &*it;
}

const Options& edgeSides() {
  static const Options sides{{QStringLiteral("leading"), QStringLiteral("Leading Edge")},
                             {QStringLiteral("trailing"), QStringLiteral("Trailing Edge")}};
  return sides;
}

const Options& edgeTypes() {
  static const Options types{{QStringLiteral("fitted"), QStringLiteral("Fitted to the Wing")},
                             {QStringLiteral("triangular"), QStringLiteral("Triangular")},
                             {QStringLiteral("rectangle"), QStringLiteral("Rectangular")},
                             {QStringLiteral("round"), QStringLiteral("Round")},
                             {QStringLiteral("sketch"), QStringLiteral("Sketch Profile")}};
  return types;
}

const Options& skinSides() {
  static const Options sides{{QStringLiteral("both"), QStringLiteral("Both Surfaces")},
                             {QStringLiteral("upper"), QStringLiteral("Upper Surface")},
                             {QStringLiteral("lower"), QStringLiteral("Lower Surface")}};
  return sides;
}

const Options& holeShapes() {
  static const Options shapes{{QStringLiteral("round"), QStringLiteral("Round")},
                              {QStringLiteral("ellipse"), QStringLiteral("Ellipse")},
                              {QStringLiteral("rounded_rectangle"), QStringLiteral("Rounded Rectangle")},
                              {QStringLiteral("outline"), QStringLiteral("Along the Rib")},
                              {QStringLiteral("sketch"), QStringLiteral("Sketch Profile")}};
  return shapes;
}

const Options& joinerTypes() {
  static const Options types{{QStringLiteral("rod"), QStringLiteral("Round Rod")},
                             {QStringLiteral("tube"), QStringLiteral("Round Tube")},
                             {QStringLiteral("rectangle"), QStringLiteral("Rectangular Bar")},
                             {QStringLiteral("square_tube"), QStringLiteral("Square Tube")},
                             {QStringLiteral("rectangular_tube"), QStringLiteral("Rectangular Tube")}};
  return types;
}

const Options& chordWays() {
  static const Options ways{{kByRatio, QStringLiteral("Share of Chord")}, {kByDistance, QStringLiteral("Distance")}};
  return ways;
}

Options inWords(Options options) {
  for (auto& option : options) {
    option.second = word(option.second);
  }
  return options;
}

// A value of an entry of `list`.
InputDef length(const QString& list, const QString& id, const QString& label, const QString& text,
                const QString& tooltip, Shown also = nullptr, bool aboveZero = false) {
  return valueInput(id, label, ValueKind::Length, text)
      .withStepMinimum(0.0, aboveZero)
      .withTooltip(tooltip)
      .withVisible(inRow(list, std::move(also)));
}

InputDef share(const QString& list, const QString& id, const QString& label, const QString& text,
               const QString& tooltip, Shown also = nullptr) {
  return valueInput(id, label, ValueKind::Ratio, text)
      .withStepMinimum(0.0)
      .withTooltip(tooltip)
      .withVisible(inRow(list, std::move(also)));
}

// What an empty field takes: another one's text.
std::function<QString(const CommandState&, const CommandContext&)> as(const QString& key) {
  return [key](const CommandState& state, const CommandContext&) { return state.text(key); };
}

// An empty limit: none.
QString unlimited(const CommandState&, const CommandContext&) { return QObject::tr("No limit"); }

InputDef named(const QString& list, const QString& prefix, const QString& tooltip) {
  return textInput(prefix + kPartName, QObject::tr("Name")).withTooltip(tooltip).withVisible(inRow(list));
}

InputDef grain(const QString& list, const QString& id, const QString& without, const QString& tooltip) {
  return choiceInput(id, QObject::tr("Grain"), grains(), without).withTooltip(tooltip).withVisible(inRow(list));
}

// A section's or a shape's picked profile.
InputDef profile(const QString& list, const QString& prefix, const QString& tooltip) {
  return selectionInput(prefix + kPartProfile, QObject::tr("Profile"), SelectKind::Profile, 1, 1)
      .withTooltip(tooltip)
      .withVisible(inRow(list, is(prefix + kPartType, QStringLiteral("sketch"))));
}

// Where an entry starts or ends along the span.
QVector<InputDef> spanPlace(const SharedPtr& shared, const QString& list, const QString& prefix, bool start,
                            const QString& text) {
  return {
      panelChoice(shared, prefix + kPanel, start ? QObject::tr("Start Panel") : QObject::tr("End Panel"), true)
          .withTooltip(start ? QObject::tr("The section of the wing it starts in")
                             : QObject::tr("The section of the wing it ends in"))
          .withVisible(inRow(list)),
      choiceInput(prefix + kAt, start ? QObject::tr("Start By") : QObject::tr("End By"),
                  {{kByRatio, QStringLiteral("Share of Panel")}, {kByDistance, QStringLiteral("Distance")}}, kByRatio)
          .withTooltip(QObject::tr("How the place along the panel is given, from its inner end"))
          .withVisible(inRow(list)),
      share(list, prefix + kAtRatio, start ? QObject::tr("Start") : QObject::tr("End"), text,
            QObject::tr("Along the panel: 0\u00a0% its inner end, 100\u00a0% its outer one"),
            is(prefix + kAt, kByRatio)),
      length(list, prefix + kAtDistance, start ? QObject::tr("Start") : QObject::tr("End"), QStringLiteral("0 mm"),
             QObject::tr("Along the span from the panel's inner end"), is(prefix + kAt, kByDistance)),
  };
}

// "Inner to Outer", what a folded place section says.
std::function<QString(const CommandState&, const CommandContext&)> placeSummary(const SharedPtr& shared,
                                                                                const QString& list,
                                                                                const QString& prefix) {
  return [shared, list, prefix](const CommandState& state, const CommandContext&) {
    return state.rows(list) == 0
               ? QString()
               : QObject::tr("%1 to %2", "the panels a spar starts and ends in")
                     .arg(shared->source.panelName(state.choice(prefix + kPartStart + kPanel)),
                          shared->source.panelName(state.choice(prefix + kPartEnd + kPanel)));
  };
}

const auto kFolded = [](const CommandState&) { return true; };

// A list in an entry is folded while it is empty, and says how many it has.
InputDef foldedList(InputDef list, const QString& heading) {
  const QString id = list.id;
  return list.withHeading(
      heading, [id](const CommandState& state) { return state.rows(id) == 0; },
      [id](const CommandState& state, const CommandContext&) {
        const int count = state.rows(id);
        return count == 0 ? QObject::tr("none") : QString::number(count);
      });
}

// The rib groups as a choice of one of them.
InputDef groupChoice(const RowsPtr& ribs, const QString& id) {
  return choiceInput(id, QObject::tr("Rib Group"), {}, QString()).withChoices([ribs, id](const CommandState& state) {
    const CommandState all = state.whole();
    Options options;
    for (int i = 0; i < ribs->count(all); ++i) {
      const CommandState row = ribs->at(all, i);
      options.append({row.text(kRibId), markedRibGroup(row)});
    }
    return withLost(options, state.choice(id), QObject::tr("Removed rib group"));
  });
}

// The first of `options` that no row of `list` before `row` has.
QString firstFree(const CommandState& state, const QString& list, const QString& child, int row,
                  const Options& options) {
  QStringList taken;
  for (int i = 0; i < row; ++i) {
    taken << state.row(list, i).choice(child);
  }
  for (const auto& option : options) {
    if (!taken.contains(option.first)) {
      return option.first;
    }
  }
  return QString();
}

// Where a joint can be: the root and between two panels.
Options jointPlaces(const WingStructureShared& shared, const CommandState& state) {
  Options places{{QStringLiteral("root"), QObject::tr("Root")}};
  const QStringList panels = structurePanels(shared, state);
  for (int i = 0; i + 1 < panels.size(); ++i) {
    places.append({panels.at(i), QObject::tr("End of %1").arg(shared.source.panelName(panels.at(i)))});
  }
  return places;
}

QString jointPlace(const WingStructureShared& shared, const QString& at) {
  return at == QStringLiteral("root") ? QObject::tr("Root")
                                      : QObject::tr("End of %1").arg(shared.source.panelName(at));
}

} // namespace

// ---------------------------------------------------------------------------
// What an entry is called

const QStringList& WingStructureParts::lists() {
  static const QStringList all{kEdges, kSkins, kLightening, kJoints, kControls};
  return all;
}

QString WingStructureParts::idKey(const QString& list) {
  const ListWords* words = wordsOf(list);
  return words == nullptr ? QString() : words->prefix + kPartId;
}

QString WingStructureParts::listOf(const QString& id) {
  for (const ListWords& words : listWords()) {
    if (id.startsWith(words.letter)) {
      return words.list;
    }
  }
  return QString();
}

QString WingStructureParts::name(const QString& list, const CommandState& row) {
  const ListWords* words = wordsOf(list);
  const QString own = words == nullptr ? QString() : row.text(words->prefix + kPartName).trimmed();
  if (!own.isEmpty()) {
    return own;
  }
  if (list == kEdges) {
    return row.choice(kEdgePrefix + kSide) == QStringLiteral("trailing") ? QObject::tr("Trailing Edge")
                                                                         : QObject::tr("Leading Edge");
  }
  if (list == kSkins) {
    return row.choice(kSkinPrefix + kForm) == QStringLiteral("shell") ? QObject::tr("Shell") : QObject::tr("Skin");
  }
  if (list == kLightening) {
    return QObject::tr("Openings");
  }
  if (list == kJoints) {
    return QObject::tr("Joiner");
  }
  return row.choice(kControlKind) == QStringLiteral("flap") ? QObject::tr("Flap") : QObject::tr("Aileron");
}

QString WingStructureParts::mark(const QString& list, const CommandState& row) {
  return row.text(idKey(list)).toUpper();
}

QString WingStructureParts::marked(const QString& list, const CommandState& row) {
  return QObject::tr("%1 (%2)", "a row's mark, R2, and its name").arg(mark(list, row), name(list, row));
}

// ---------------------------------------------------------------------------
// The lists

WingStructureParts::WingStructureParts(std::shared_ptr<WingStructureShared> shared, Rows ribs, Rows spars)
    : m_shared(std::move(shared)), m_ribs(std::move(ribs)), m_spars(std::move(spars)) {
  for (const ListWords& words : listWords()) {
    const QString list = words.list;
    QStringList more{words.prefix + kPartId, words.prefix + kPartGiven};
    if (list == kLightening) {
      more << kLightLast;
    }
    const QString rowName = list == kEdges        ? QObject::tr("Edge stock")
                            : list == kSkins      ? QObject::tr("Skin")
                            : list == kLightening ? QObject::tr("Lightening")
                            : list == kJoints     ? QObject::tr("Joint")
                                                  : QObject::tr("Control surface");
    m_rows.push_back(std::make_shared<const EditedRows>(
        list, rowName, inputs(list), more, [list](const CommandState& row) { return marked(list, row); }));
  }
}

WingStructureParts::Rows WingStructureParts::rows(const QString& list) const {
  const qsizetype at = lists().indexOf(list);
  return at < 0 || at >= static_cast<qsizetype>(m_rows.size()) ? nullptr : m_rows[static_cast<std::size_t>(at)];
}

InputDef WingStructureParts::table(const QString& list) const {
  const Rows own = rows(list);
  const SharedPtr shared = m_shared;
  QString title;
  QStringList columns{QObject::tr("Mark"), QObject::tr("Name")};
  QString tooltip;
  std::function<QStringList(const CommandState&)> cells; // after the mark and the name
  if (list == kEdges) {
    title = QObject::tr("Edge stock");
    columns << QObject::tr("Section") << QObject::tr("Size");
    tooltip = QObject::tr("The stock along the leading and the trailing edge; a click on a mark in the view selects it "
                          "too");
    cells = [](const CommandState& row) {
      const QString type = row.choice(kEdgePrefix + kPartType);
      const QString width = row.text(kEdgePrefix + QStringLiteral("width"));
      if (type == QStringLiteral("rectangle")) {
        return QStringList{QObject::tr("Bar", "a spar's section, short"),
                           sizesInWords({width, row.text(kEdgePrefix + QStringLiteral("height"))})};
      }
      if (type == QStringLiteral("round")) {
        return QStringList{word("Round"), row.text(kEdgePrefix + QStringLiteral("diameter"))};
      }
      if (type == QStringLiteral("sketch")) {
        return QStringList{QObject::tr("Sketch", "edge stock's section, short"), QString()};
      }
      return QStringList{type == QStringLiteral("triangular")
                             ? QObject::tr("Triangle", "edge stock's section, short")
                             : QObject::tr("Fitted", "edge stock's section, short"),
                         width};
    };
  } else if (list == kSkins) {
    title = QObject::tr("Skins");
    columns << QObject::tr("Sides") << QObject::tr("Thickness");
    tooltip = QObject::tr("Sheeting on the ribs or a hollow shell; a click on a mark in the view selects it too");
    cells = [](const CommandState& row) {
      const QString sides = row.choice(kSkinPrefix + QStringLiteral("sides"));
      return QStringList{sides == QStringLiteral("upper")   ? QObject::tr("Upper", "a skin's side, short")
                         : sides == QStringLiteral("lower") ? QObject::tr("Lower", "a skin's side, short")
                                                            : QObject::tr("Both", "a skin's sides, short"),
                         row.text(kSkinPrefix + kThickness)};
    };
  } else if (list == kLightening) {
    title = QObject::tr("Lightening openings");
    columns << QObject::tr("Shape") << QObject::tr("Edge");
    tooltip = QObject::tr("Openings that make the ribs lighter; a click on a mark in the view selects them too");
    cells = [](const CommandState& row) {
      const QString shape = row.choice(kLightPrefix + kPartType);
      return QStringList{shape == QStringLiteral("rounded_rectangle") ? QObject::tr("Rectangle", "an opening, short")
                         : shape == QStringLiteral("sketch")          ? QObject::tr("Sketch", "an opening, short")
                                                             : word(labelOf(holeShapes(), shape)),
                         row.text(kLightPrefix + QStringLiteral("edge_width"))};
    };
  } else if (list == kJoints) {
    title = QObject::tr("Joints");
    columns << QObject::tr("Place") << QObject::tr("Joiner");
    tooltip = QObject::tr("Where the wing comes apart; a click on a mark in the view selects the joint too");
    cells = [shared](const CommandState& row) {
      return QStringList{jointPlace(*shared, row.choice(kJointAt)),
                         sparSectionText(row.choice(kJointPrefix + kPartType))};
    };
  } else {
    title = QObject::tr("Control surfaces");
    columns << QObject::tr("Hinge") << QObject::tr("Gap");
    tooltip = QObject::tr("Ailerons and flaps cut from the wing; a click on a mark in the view selects one too");
    cells = [](const CommandState& row) {
      return QStringList{row.text(kControlPrefix + QStringLiteral("hinge_ratio")),
                         row.text(kControlPrefix + QStringLiteral("gap"))};
    };
  }
  InputDef table = own->table(title, columns, [list, cells](const CommandState& row, int) {
    return QStringList{mark(list, row), name(list, row)} + cells(row);
  });
  table
      .withFittedRows(1) // Name takes the width left
      .withHeading(
          title, [own](const CommandState& state) { return own->count(state) == 0; },
          [own](const CommandState& state, const CommandContext&) {
            const int count = own->count(state);
            return count == 0 ? QObject::tr("none") : QString::number(count);
          })
      .withTooltip(tooltip);
  return table;
}

InputNote WingStructureParts::note(const QString& list, const CommandState& state) const {
  const Rows own = rows(list);
  QString none;
  QStringList actions;
  if (list == kEdges) {
    none = QObject::tr("No edge stock");
    actions = {QObject::tr("Add Edge Stock"), QObject::tr("Duplicate Edge Stock"), QObject::tr("Remove Edge Stock")};
  } else if (list == kSkins) {
    none = QObject::tr("No skins");
    actions = {QObject::tr("Add Skin"), QObject::tr("Duplicate Skin"), QObject::tr("Remove Skin")};
  } else if (list == kLightening) {
    none = QObject::tr("No openings");
    actions = {QObject::tr("Add Openings"), QObject::tr("Duplicate Openings"), QObject::tr("Remove Openings")};
  } else if (list == kJoints) {
    none = QObject::tr("No joints");
    actions = {QObject::tr("Add Joint"), QObject::tr("Duplicate Joint"), QObject::tr("Remove Joint")};
  } else {
    none = QObject::tr("No control surfaces");
    actions = {QObject::tr("Add Control Surface"), QObject::tr("Duplicate Control Surface"),
               QObject::tr("Remove Control Surface")};
  }
  return rowsNote(state, *own, none, marked(list, state), actions,
                  {QString(), QStringLiteral("copy"), QStringLiteral("delete")}, {Duplicate, Remove});
}

QString WingStructureParts::noteTooltip(const QString& list) {
  if (list == kEdges) {
    return QObject::tr("New stock goes along the leading edge, the next along the trailing edge");
  }
  if (list == kSkins) {
    return QObject::tr("A new skin covers both surfaces of every panel");
  }
  if (list == kLightening) {
    return QObject::tr("New openings are in every rib, between its spars");
  }
  if (list == kJoints) {
    return QObject::tr("A new joint is where two panels meet, or at the root of a wing with one panel");
  }
  return QObject::tr("A new control surface is an aileron in the outer panel");
}

QVector<InputDef> WingStructureParts::inputs(const QString& list) const {
  return ofRows(list == kEdges        ? edgeInputs()
                : list == kSkins      ? skinInputs()
                : list == kLightening ? lightInputs()
                : list == kJoints     ? jointInputs()
                                      : controlInputs());
}

// ---------------------------------------------------------------------------
// The inputs of an entry

QVector<InputDef> WingStructureParts::edgeInputs() const {
  const QString prefix = kEdgePrefix;
  const auto type = [prefix](std::initializer_list<const char*> types) -> Shown {
    QStringList any;
    for (const char* one : types) {
      any << QLatin1String(one);
    }
    return [prefix, any](const CommandState& state) { return any.contains(state.choice(prefix + kPartType)); };
  };
  QVector<InputDef> inputs{
      named(kEdges, prefix, QObject::tr("The stock's name in the table and in its bodies' names"))
          .withPlaceholder(QObject::tr("By its edge")),
      choiceInput(prefix + kSide, QObject::tr("Edge"), edgeSides(), QStringLiteral("leading"))
          .withTooltip(QObject::tr("Which edge of the wing the stock makes"))
          .withOnChange([prefix](CommandState& state, const CommandContext&) {
            // Triangular stock is for a trailing edge.
            if (state.choice(prefix + kSide) == QStringLiteral("leading") &&
                state.choice(prefix + kPartType) == QStringLiteral("triangular")) {
              state.setChoice(prefix + kPartType, QStringLiteral("fitted"));
            }
          })
          .withVisible(inRow(kEdges)),
      choiceInput(prefix + kPartType, QObject::tr("Section"), {}, QStringLiteral("fitted"))
          .withChoices([prefix](const CommandState& state) {
            Options types = edgeTypes();
            if (state.choice(prefix + kSide) != QStringLiteral("trailing") &&
                state.choice(prefix + kPartType) != QStringLiteral("triangular")) {
              types.removeAt(1);
            }
            return inWords(types);
          })
          .withTooltip(QObject::tr("Fitted to the Wing: its front or rear part; the others: a bar set into it"))
          .withVisible(inRow(kEdges)),
      length(kEdges, prefix + QStringLiteral("width"), QObject::tr("Width"), QStringLiteral("10 mm"),
             QObject::tr("Along the chord"), type({"fitted", "triangular", "rectangle"}), true),
      length(kEdges, prefix + QStringLiteral("end_width"), QObject::tr("End Width"), QString(),
             QObject::tr("Along the chord at its outer end; empty: the same width"), type({"fitted", "triangular"}),
             true)
          .withAuto(as(prefix + QStringLiteral("width"))),
      length(kEdges, prefix + QStringLiteral("height"), QObject::tr("Height"), QStringLiteral("5 mm"),
             QObject::tr("Across the chord"), type({"rectangle"}), true),
      length(kEdges, prefix + QStringLiteral("diameter"), QObject::tr("Diameter"), QStringLiteral("5 mm"),
             QObject::tr("Of the round bar"), type({"round"}), true),
      profile(kEdges, prefix,
              QObject::tr("A closed profile: the sketch's origin is on the edge, its x axis goes into the wing")),
      materialChoice(m_shared, prefix + kMaterial, true)
          .withTooltip(QObject::tr("The stock's; None: the one any new body has"))
          .withVisible(inRow(kEdges)),
      grain(kEdges, prefix + kGrain, QStringLiteral("span"), QObject::tr("The way the wood's grain runs in the stock")),
  };
  QVector<InputDef> start = spanPlace(m_shared, kEdges, prefix + kPartStart, true, QStringLiteral("0 %"));
  start.first().withHeading(QObject::tr("Edge stock place and allowances"), kFolded,
                            placeSummary(m_shared, kEdges, prefix));
  inputs += start;
  inputs += spanPlace(m_shared, kEdges, prefix + kPartEnd, false, QStringLiteral("100 %"));
  inputs += {
      length(kEdges, prefix + kClearance, QObject::tr("Clearance"), QStringLiteral("0 mm"),
             QObject::tr("Room between the stock and the ribs")),
      length(kEdges, prefix + QStringLiteral("machining_allowance"), QObject::tr("Machining Allowance"),
             QStringLiteral("0 mm"), QObject::tr("Left on every side of the blank that the stock is cut from")),
  };
  return inputs;
}

QVector<InputDef> WingStructureParts::skinInputs() const {
  const QString prefix = kSkinPrefix;
  const SharedPtr shared = m_shared;
  const RowsPtr spars = m_spars;
  const Shown sheet = is(prefix + kForm, QStringLiteral("sheet"));
  const Shown shell = is(prefix + kForm, QStringLiteral("shell"));
  const InputDef panels = panelList(m_shared, kSkinPanels, true)
                              .withHeading(QObject::tr("Skin panels"))
                              .withTooltip(QObject::tr("The panels the skin is in"))
                              .withVisible(inRow(kSkins, is(kSkinPanelsUse, kChosen)));
  QVector<InputDef> inputs{
      named(kSkins, prefix, QObject::tr("The skin's name in the table and in its bodies' names"))
          .withPlaceholder(QObject::tr("By its form")),
      choiceInput(prefix + kForm, QObject::tr("Form"),
                  {{QStringLiteral("sheet"), QStringLiteral("Sheeting")},
                   {QStringLiteral("shell"), QStringLiteral("Hollow Shell")}},
                  QStringLiteral("sheet"))
          .withTooltip(QObject::tr("Sheeting: a sheet on each surface; Hollow Shell: one closed body all round"))
          .withOnChange([prefix](CommandState& state, const CommandContext&) {
            // A shell goes all round.
            if (state.choice(prefix + kForm) == QStringLiteral("shell")) {
              state.setChoice(prefix + QStringLiteral("sides"), QStringLiteral("both"));
              state.setChoice(prefix + kPartStart + kLimit, kByEdge);
              state.setChoice(prefix + kPartEnd + kLimit, kByEdge);
            }
          })
          .withVisible(inRow(kSkins)),
      choiceInput(prefix + QStringLiteral("sides"), QObject::tr("Surfaces"), skinSides(), QStringLiteral("both"))
          .withTooltip(QObject::tr("The surfaces of the wing that the sheeting covers"))
          .withVisible(inRow(kSkins, sheet)),
      length(kSkins, prefix + kThickness, QObject::tr("Thickness"), QStringLiteral("1.5 mm"),
             QObject::tr("Of the skin, square to the wing's surface"), nullptr, true),
      length(kSkins, prefix + QStringLiteral("lower_thickness"), QObject::tr("Lower Thickness"), QString(),
             QObject::tr("Of the skin on the lower surface; empty: the same thickness"),
             is(prefix + QStringLiteral("sides"), QStringLiteral("both")), true)
          .withAuto(as(prefix + kThickness)),
      length(kSkins, prefix + QStringLiteral("root_wall"), QObject::tr("Root Wall"), QString(),
             QObject::tr("The wall that closes the shell at its inner end; empty: the skin's thickness"), shell, true)
          .withAuto(as(prefix + kThickness)),
      length(kSkins, prefix + QStringLiteral("tip_wall"), QObject::tr("Tip Wall"), QString(),
             QObject::tr("The wall that closes the shell at its outer end; empty: the skin's thickness"), shell, true)
          .withAuto(as(prefix + kThickness)),
  };
  // Where the sheeting starts and ends on the chord.
  for (const bool start : {true, false}) {
    const QString at = prefix + (start ? kPartStart : kPartEnd);
    const auto by = [&](const QString& way) -> Shown {
      return [sheet, way, key = at + kLimit](const CommandState& state) {
        return sheet(state) && state.choice(key) == way;
      };
    };
    inputs += {
        choiceInput(at + kLimit, start ? QObject::tr("Front Limit") : QObject::tr("Rear Limit"),
                    {{kByEdge, start ? QStringLiteral("Leading Edge") : QStringLiteral("Trailing Edge")},
                     {kByRatio, QStringLiteral("Share of Chord")},
                     {kByDistance, QStringLiteral("Distance")},
                     {kBySpar, QStringLiteral("At a Spar")}},
                    kByEdge)
            .withTooltip(start ? QObject::tr("Where on the chord the sheeting starts")
                               : QObject::tr("Where on the chord the sheeting ends"))
            .withOnChange([at, spars](CommandState& state, const CommandContext&) {
              if (state.choice(at + kLimit) == kBySpar && state.choice(at + kSpar).isEmpty() &&
                  spars->count(state) > 0) {
                state.setChoice(at + kSpar, spars->at(state, 0).text(kSparId));
              }
            })
            .withVisible(inRow(kSkins, sheet)),
        share(kSkins, at + kPlaceRatio, start ? QObject::tr("Front Share") : QObject::tr("Rear Share"),
              start ? QStringLiteral("0 %") : QStringLiteral("30 %"),
              QObject::tr("On the chord: 0\u00a0% the leading edge, 100\u00a0% the trailing edge"), by(kByRatio)),
        length(kSkins, at + kPlaceDistance, start ? QObject::tr("Front Distance") : QObject::tr("Rear Distance"),
               start ? QStringLiteral("0 mm") : QStringLiteral("50 mm"),
               QObject::tr("From the leading edge along the chord"), by(kByDistance)),
        sparChoice(m_spars, at + kSpar, start ? QObject::tr("Front Spar") : QObject::tr("Rear Spar"))
            .withTooltip(QObject::tr("The spar in whose middle the sheeting ends"))
            .withVisible(inRow(kSkins, by(kBySpar))),
    };
  }
  inputs += {
      choiceInput(kSkinPanelsUse, QObject::tr("Skin Panels"),
                  {{kAll, QStringLiteral("All Panels")}, {kChosen, QStringLiteral("Chosen Panels")}}, kAll)
          .withTooltip(QObject::tr("The panels the skin is in; All Panels: all of the structure's"))
          .withOnChange(startsList(panels, kSkinPanelsUse))
          .withVisible(inRow(kSkins,
                             [shared](const CommandState& state) {
                               return shared->source.panels.size() > 1 || state.choice(kSkinPanelsUse) == kChosen;
                             })),
      materialChoice(m_shared, prefix + kMaterial, true)
          .withTooltip(QObject::tr("The skin's; None: the one any new body has"))
          .withVisible(inRow(kSkins)),
      grain(kSkins, prefix + kGrain, QStringLiteral("span"), QObject::tr("The way the wood's grain runs in the skin")),
      panels,
  };
  return inputs;
}

QVector<InputDef> WingStructureParts::lightInputs() const {
  const QString prefix = kLightPrefix;
  const SharedPtr shared = m_shared;
  const RowsPtr ribs = m_ribs;
  const Shown rounded = [prefix](const CommandState& state) {
    const QString shape = state.choice(prefix + kPartType);
    return shape == QStringLiteral("rounded_rectangle") || shape == QStringLiteral("outline");
  };
  const InputDef groups =
      listInput(kLightRibs, QObject::tr("Rib Groups"),
                {groupChoice(m_ribs, kGroup).withTooltip(QObject::tr("A rib group that gets the openings"))},
                QObject::tr("Add Group"), QObject::tr("Group %1"), 0)
          .withHeading(QObject::tr("Lightened rib groups"))
          .withOnRowAdded([ribs](CommandState& state, int row) {
            Options options;
            for (int i = 0; i < ribs->count(state); ++i) {
              options.append({ribs->at(state, i).text(kRibId), QString()});
            }
            state.setChoice(CommandState::rowKey(kLightRibs, row, kGroup),
                            firstFree(state, kLightRibs, kGroup, row, options));
          })
          .withTooltip(QObject::tr("The rib groups that get the openings"))
          .withVisible(inRow(kLightening, is(kLightRibsUse, kChosen)));
  return {
      named(kLightening, prefix, QObject::tr("The openings' name in the table"))
          .withPlaceholder(QObject::tr("Openings")),
      choiceInput(prefix + kPartType, QObject::tr("Shape"), holeShapes(), QStringLiteral("round"))
          .withTooltip(QObject::tr("One opening between two spars; Along the Rib: it follows the rib's edge"))
          .withVisible(inRow(kLightening)),
      length(kLightening, prefix + QStringLiteral("corner_radius"), QObject::tr("Corner Radius"),
             QStringLiteral("3 mm"), QObject::tr("Of the openings' corners"), rounded, true),
      profile(kLightening, prefix, QObject::tr("A closed profile put into the middle of each space between spars")),
      length(kLightening, prefix + QStringLiteral("edge_width"), QObject::tr("Edge Width"), QStringLiteral("5 mm"),
             QObject::tr("The least material between an opening and the rib's edge"), nullptr, true),
      length(kLightening, prefix + QStringLiteral("web_width"), QObject::tr("Web Width"), QStringLiteral("5 mm"),
             QObject::tr("The least material between an opening and a spar's cutout or another opening"), nullptr,
             true),
      choiceInput(kLightRibsUse, QObject::tr("In Ribs Of"),
                  {{kAll, QStringLiteral("All Groups")}, {kChosen, QStringLiteral("Chosen Groups")}}, kAll)
          .withTooltip(QObject::tr("The rib groups that get the openings"))
          .withOnChange(startsList(groups, kLightRibsUse))
          .withVisible(inRow(kLightening,
                             [ribs](const CommandState& state) {
                               return ribs->count(state) > 1 || state.choice(kLightRibsUse) == kChosen;
                             })),
      groups,
      share(kLightening, prefix + kChordStart, QObject::tr("Chord Start"), QStringLiteral("0 %"),
            QObject::tr("Where on the chord the openings start, 0\u00a0% the leading edge"))
          .withHeading(QObject::tr("Limits of the openings"), kFolded,
                       [prefix](const CommandState& state, const CommandContext&) {
                         return state.rows(kLightening) == 0
                                    ? QString()
                                    : QObject::tr("%1 to %2 of the chord", "shares of the chord")
                                          .arg(state.text(prefix + kChordStart), state.text(prefix + kChordEnd));
                       }),
      share(kLightening, prefix + kChordEnd, QObject::tr("Chord End"), QStringLiteral("100 %"),
            QObject::tr("Where on the chord the openings end, 100\u00a0% the trailing edge")),
      length(kLightening, prefix + QStringLiteral("maximum_width"), QObject::tr("Maximum Width"), QString(),
             QObject::tr("The widest an opening gets along the chord; empty: no limit"), nullptr, true)
          .withAuto(unlimited),
      length(kLightening, prefix + QStringLiteral("maximum_height"), QObject::tr("Maximum Height"), QString(),
             QObject::tr("The highest an opening gets; empty: no limit"), nullptr, true)
          .withAuto(unlimited),
      length(kLightening, prefix + QStringLiteral("minimum_size"), QObject::tr("Minimum Size"), QStringLiteral("3 mm"),
             QObject::tr("An opening that would be smaller is left out")),
      foldedList(
          listInput(kLightKept, QObject::tr("Kept Parts"),
                    {valueInput(kKeptStart, QObject::tr("From"), ValueKind::Ratio, QStringLiteral("45 %"))
                         .withStepMinimum(0.0)
                         .withTooltip(QObject::tr("On the chord: 0\u00a0% the leading edge, 100\u00a0% the trailing edge")),
                     valueInput(kKeptEnd, QObject::tr("To"), ValueKind::Ratio, QStringLiteral("55 %"))
                         .withStepMinimum(0.0)
                         .withTooltip(
                             QObject::tr("On the chord: 0\u00a0% the leading edge, 100\u00a0% the trailing edge"))},
                    QObject::tr("Add Kept Part"), QObject::tr("Kept part %1"), 0),
          QObject::tr("Parts of the chord that stay whole"))
          .withOnRowAdded([](CommandState& state, int row) {
            int last = state.text(kLightLast).toInt();
            for (int i = 0; i < state.rows(kLightKept); ++i) {
              last = std::max(last, state.row(kLightKept, i).text(kPlaceId).mid(1).toInt());
            }
            state.setText(kLightLast, QString::number(last + 1));
            const auto key = [row](const QString& id) { return CommandState::rowKey(kLightKept, row, id); };
            state.setText(key(kPlaceId), QStringLiteral("x%1").arg(last + 1));
            if (state.text(key(kKeptStart)).isEmpty()) {
              state.setText(key(kKeptStart), QStringLiteral("45 %"));
              state.setText(key(kKeptEnd), QStringLiteral("55 %"));
            }
          })
          .withTooltip(QObject::tr("Parts of the chord without openings"))
          .withVisible(inRow(kLightening)),
      foldedList(listInput(kLightExclude, QObject::tr("Whole Ribs"),
                           {choiceInput(kRib, QObject::tr("Rib"), {}, QString())
                                .withChoices([shared](const CommandState& state) {
                                  return ribKeyOptions(*shared, state.choice(kRib));
                                })
                                .withTooltip(QObject::tr("A rib that gets no openings"))},
                           QObject::tr("Add Whole Rib"), QObject::tr("Whole rib %1"), 0),
                 QObject::tr("Ribs without openings"))
          .withOnRowAdded([shared](CommandState& state, int row) {
            state.setChoice(CommandState::rowKey(kLightExclude, row, kRib),
                            firstFree(state, kLightExclude, kRib, row, ribKeyOptions(*shared, QString())));
          })
          .withTooltip(QObject::tr("Ribs that get no openings"))
          .withVisible(inRow(kLightening)),
  };
}

QVector<InputDef> WingStructureParts::jointInputs() const {
  const QString prefix = kJointPrefix;
  const SharedPtr shared = m_shared;
  const auto size = [&prefix](const char* field, const QString& label, const QString& text, const QString& tooltip) {
    const QString id = QLatin1String(field);
    return length(
        kJoints, prefix + id, label, text, tooltip,
        [type = prefix + kPartType, id](const CommandState& state) {
          return sparSizes(state.choice(type)).contains(id);
        },
        true);
  };
  const Shown sleeved = [](const CommandState& state) { return state.checked(kJointSleeve); };
  return {
      named(kJoints, prefix, QObject::tr("The joiner's name in the table and in its bodies' names"))
          .withPlaceholder(QObject::tr("Joiner")),
      choiceInput(kJointAt, QObject::tr("Place"), {}, QStringLiteral("root"))
          .withChoices([shared](const CommandState& state) {
            const QString at = state.choice(kJointAt);
            return withLost(jointPlaces(*shared, state), at, jointPlace(*shared, at));
          })
          .withTooltip(QObject::tr("Where the wing comes apart"))
          .withVisible(inRow(kJoints)),
      choiceInput(prefix + kForm, QObject::tr("Form"),
                  {{QStringLiteral("straight"), QStringLiteral("Straight")},
                   {QStringLiteral("angled"), QStringLiteral("Angled")}},
                  QStringLiteral("straight"))
          .withTooltip(QObject::tr("Angled: bent at the joint, along the panel on each side"))
          .withVisible(inRow(kJoints)),
      choiceInput(prefix + kPartType, QObject::tr("Section"), joinerTypes(), QStringLiteral("rod"))
          .withTooltip(QObject::tr("The shape the joiner has across its length"))
          .withVisible(inRow(kJoints)),
      size("diameter", QObject::tr("Diameter"), QStringLiteral("8 mm"), QObject::tr("The outside")),
      size("width", QObject::tr("Width"), QStringLiteral("8 mm"), QObject::tr("Along the chord, the outside")),
      size("height", QObject::tr("Height"), QStringLiteral("8 mm"), QObject::tr("Across the chord, the outside")),
      size("wall", QObject::tr("Wall"), QStringLiteral("1 mm"), QObject::tr("The thickness of the tube's wall")),
      choiceInput(prefix + kChord, QObject::tr("On Chord By"), chordWays(), kByRatio)
          .withTooltip(QObject::tr("How the place on the chord is given, from the leading edge"))
          .withVisible(inRow(kJoints)),
      share(kJoints, prefix + kChordRatio, QObject::tr("On Chord"), QStringLiteral("30 %"),
            QObject::tr("On the chord: 0\u00a0% the leading edge, 100\u00a0% the trailing edge"),
            is(prefix + kChord, kByRatio)),
      length(kJoints, prefix + kChordDistance, QObject::tr("On Chord"), QStringLiteral("0 mm"),
             QObject::tr("From the leading edge along the chord"), is(prefix + kChord, kByDistance)),
      length(kJoints, prefix + QStringLiteral("inner_depth"), QObject::tr("Inner Depth"), QStringLiteral("60 mm"),
             QObject::tr("How far the joiner goes into the side nearer the root"), nullptr, true),
      length(kJoints, prefix + QStringLiteral("outer_depth"), QObject::tr("Outer Depth"), QStringLiteral("60 mm"),
             QObject::tr("How far the joiner goes into the outer side"), nullptr, true),
      materialChoice(m_shared, prefix + kMaterial, true)
          .withTooltip(QObject::tr("The joiner's; None: the one any new body has"))
          .withVisible(inRow(kJoints)),
      choiceInput(prefix + QStringLiteral("reference"), QObject::tr("Height From"),
                  {{QStringLiteral("middle"), QStringLiteral("Middle")},
                   {QStringLiteral("chord"), QStringLiteral("Chord Line")},
                   {QStringLiteral("camber"), QStringLiteral("Camber Line")},
                   {QStringLiteral("upper"), QStringLiteral("Upper Surface")},
                   {QStringLiteral("lower"), QStringLiteral("Lower Surface")}},
                  QStringLiteral("middle"))
          .withHeading(QObject::tr("Joint height, fit and sleeves"), kFolded,
                       [](const CommandState& state, const CommandContext&) {
                         return state.rows(kJoints) == 0     ? QString()
                                : state.checked(kJointSleeve) ? QObject::tr("with sleeves")
                                                              : QObject::tr("without sleeves");
                       })
          .withTooltip(QObject::tr("What the joiner's height is measured from; Middle: halfway between the surfaces"))
          .withVisible(inRow(kJoints)),
      valueInput(prefix + QStringLiteral("offset"), QObject::tr("Height Offset"), ValueKind::Length,
                 QStringLiteral("0 mm"))
          .withTooltip(QObject::tr("Up from there; negative: down"))
          .withVisible(inRow(kJoints)),
      length(kJoints, prefix + QStringLiteral("minimum_depth"), QObject::tr("Minimum Depth"), QString(),
             QObject::tr("The check tells of a joiner that goes in less than this; empty: 1.5 times its height"))
          .withAuto([](const CommandState&, const CommandContext&) {
            return QObject::tr("1.5 \u00d7 height", "how far a joiner goes in at least");
          }),
      length(kJoints, prefix + kClearance, QObject::tr("Clearance"), QStringLiteral("0 mm"),
             QObject::tr("Room all round the joiner in its sleeves or in the ribs; the joiner keeps its size")),
      checkInput(kJointSleeve, QObject::tr("Sleeves"))
          .withTooltip(QObject::tr("A tube in each side that the joiner slides into"))
          .withVisible(inRow(kJoints)),
      length(kJoints, prefix + QStringLiteral("sleeve_wall"), QObject::tr("Sleeve Wall"), QStringLiteral("1 mm"),
             QObject::tr("The thickness of the sleeves' walls"), sleeved, true),
      materialChoice(m_shared, prefix + QStringLiteral("sleeve_material"), true)
          .withLabel([](const CommandState&) { return QObject::tr("Sleeve Material"); })
          .withTooltip(QObject::tr("The sleeves'; None: the one any new body has"))
          .withVisible(inRow(kJoints, sleeved)),
      materialChoice(m_shared, prefix + QStringLiteral("pin_material"), true)
          .withLabel([](const CommandState&) { return QObject::tr("Pin Material"); })
          .withTooltip(QObject::tr("The pins'; None: the one any new body has"))
          .withVisible(inRow(kJoints, [](const CommandState& state) { return state.rows(kJointPins) > 0; })),
      foldedList(
          listInput(kJointPins, QObject::tr("Pins"),
                    {choiceInput(kChord, QObject::tr("On Chord By"), chordWays(), kByRatio)
                         .withTooltip(QObject::tr("How the place on the chord is given, from the leading edge")),
                     valueInput(kChordRatio, QObject::tr("On Chord"), ValueKind::Ratio, QStringLiteral("70 %"))
                         .withStepMinimum(0.0)
                         .withTooltip(QObject::tr("On the chord: 0\u00a0% the leading edge, 100\u00a0% the trailing edge"))
                         .withVisible(is(kChord, kByRatio)),
                     valueInput(kChordDistance, QObject::tr("On Chord"), ValueKind::Length, QStringLiteral("0 mm"))
                         .withStepMinimum(0.0)
                         .withTooltip(QObject::tr("From the leading edge along the chord"))
                         .withVisible(is(kChord, kByDistance)),
                     valueInput(QStringLiteral("diameter"), QObject::tr("Diameter"), ValueKind::Length,
                                QStringLiteral("3 mm"))
                         .withStepMinimum(0.0, true)
                         .withTooltip(QObject::tr("Of the pin")),
                     valueInput(QStringLiteral("depth"), QObject::tr("Depth"), ValueKind::Length,
                                QStringLiteral("10 mm"))
                         .withStepMinimum(0.0, true)
                         .withTooltip(QObject::tr("How far the pin goes into each side")),
                     valueInput(kClearance, QObject::tr("Clearance"), ValueKind::Length, QStringLiteral("0 mm"))
                         .withStepMinimum(0.0)
                         .withTooltip(QObject::tr("Room all round the pin"))},
                    QObject::tr("Add Pin"), QObject::tr("Pin %1"), 0),
          QObject::tr("Joint pins"))
          .withOnRowAdded([](CommandState& state, int row) {
            // A joint has eight pins at most, x1 to x8: the first number free.
            QStringList taken;
            for (int i = 0; i < state.rows(kJointPins); ++i) {
              taken << state.row(kJointPins, i).text(kPlaceId);
            }
            int number = 1;
            while (taken.contains(QStringLiteral("x%1").arg(number))) {
              ++number;
            }
            const auto key = [row](const QString& id) { return CommandState::rowKey(kJointPins, row, id); };
            state.setText(key(kPlaceId), QStringLiteral("x%1").arg(number));
            state.setChoice(key(kChord), kByRatio);
            for (const auto& [id, text] : {std::pair{kChordRatio, QStringLiteral("70 %")},
                                           std::pair{kChordDistance, QStringLiteral("0 mm")},
                                           std::pair{QStringLiteral("diameter"), QStringLiteral("3 mm")},
                                           std::pair{QStringLiteral("depth"), QStringLiteral("10 mm")},
                                           std::pair{kClearance, QStringLiteral("0 mm")}}) {
              if (state.text(key(id)).isEmpty()) {
                state.setText(key(id), text);
              }
            }
          })
          .withTooltip(QObject::tr("Pins beside the joiner that keep the two sides from turning"))
          .withVisible(inRow(kJoints)),
  };
}

QVector<InputDef> WingStructureParts::controlInputs() const {
  const QString prefix = kControlPrefix;
  const Shown hinged = [](const CommandState& state) { return state.checked(kControlHinged); };
  const auto angle = [&prefix](const char* field, const QString& label, const QString& text, const QString& tooltip) {
    return valueInput(prefix + QLatin1String(field), label, ValueKind::Angle, text)
        .withTooltip(tooltip)
        .withVisible(inRow(kControls));
  };
  const auto hinge = [&hinged](const char* field, const QString& label, const QString& text, const QString& tooltip) {
    return length(kControls, kHingePrefix + QLatin1String(field), label, text, tooltip, hinged, true);
  };
  QVector<InputDef> inputs{
      named(kControls, prefix, QObject::tr("The control surface's name in the table and in its bodies' names"))
          .withPlaceholder(QObject::tr("By its kind")),
      choiceInput(kControlKind, QObject::tr("Kind"),
                  {{QStringLiteral("aileron"), QStringLiteral("Aileron")},
                   {QStringLiteral("flap"), QStringLiteral("Flap")}},
                  QStringLiteral("aileron"))
          .withTooltip(QObject::tr("Ailerons move against each other on the two halves, flaps together"))
          .withVisible(inRow(kControls)),
  };
  inputs += spanPlace(m_shared, kControls, prefix + kPartStart, true, QStringLiteral("20 %"));
  inputs += spanPlace(m_shared, kControls, prefix + kPartEnd, false, QStringLiteral("95 %"));
  inputs += {
      share(kControls, prefix + QStringLiteral("hinge_ratio"), QObject::tr("Hinge Line"), QStringLiteral("75 %"),
            QObject::tr("Where on the chord the surface turns, 100\u00a0% the trailing edge")),
      share(kControls, prefix + QStringLiteral("hinge_end_ratio"), QObject::tr("Hinge Line at End"), QString(),
            QObject::tr("The same at its outer end; empty: as at the start"))
          .withAuto(as(prefix + QStringLiteral("hinge_ratio"))),
      choiceInput(prefix + QStringLiteral("height"), QObject::tr("Hinge Height"),
                  {{QStringLiteral("upper"), QStringLiteral("Upper Surface")},
                   {QStringLiteral("middle"), QStringLiteral("Middle")},
                   {QStringLiteral("lower"), QStringLiteral("Lower Surface")}},
                  QStringLiteral("middle"))
          .withTooltip(QObject::tr("How high in the wing the surface turns"))
          .withVisible(inRow(kControls)),
      length(kControls, prefix + QStringLiteral("gap"), QObject::tr("Gap"), QStringLiteral("0.5 mm"),
             QObject::tr("From the wing to the hinge line"), nullptr, true),
      materialChoice(m_shared, prefix + kMaterial, true)
          .withTooltip(QObject::tr("The control surface's; None: the one any new body has"))
          .withVisible(inRow(kControls)),
      angle("bevel_angle", QObject::tr("Bevel Angle"), QStringLiteral("30 deg"),
            QObject::tr("Of the surface's front, from the hinge line to both surfaces, so that it can turn"))
          .withHeading(QObject::tr("Control surface travel"), kFolded,
                       [prefix](const CommandState& state, const CommandContext&) {
                         return state.rows(kControls) == 0
                                    ? QString()
                                    : QObject::tr("%1 up, %2 down", "how far a control surface turns")
                                          .arg(state.text(prefix + QStringLiteral("up_angle")),
                                               state.text(prefix + QStringLiteral("down_angle")));
                       }),
      length(kControls, prefix + QStringLiteral("end_clearance"), QObject::tr("End Clearance"), QStringLiteral("1 mm"),
             QObject::tr("Room between each end of the surface and the wing")),
      angle("neutral_angle", QObject::tr("Neutral Angle"), QStringLiteral("0 deg"),
            QObject::tr("The surface at rest; positive: its trailing edge down")),
      angle("up_angle", QObject::tr("Travel Up"), QStringLiteral("20 deg"),
            QObject::tr("How far the trailing edge goes up from neutral")),
      angle("down_angle", QObject::tr("Travel Down"), QStringLiteral("20 deg"),
            QObject::tr("How far the trailing edge goes down from neutral")),
      checkInput(kControlHinged, QObject::tr("Flat Hinges"))
          .withHeading(
              QObject::tr("Control surface hinges"),
              [](const CommandState& state) { return !state.checked(kControlHinged); },
              [](const CommandState& state, const CommandContext&) {
                return state.rows(kControls) == 0      ? QString()
                       : state.checked(kControlHinged) ? state.text(kHingePrefix + QStringLiteral("count"))
                                                       : QObject::tr("none");
              })
          .withTooltip(QObject::tr("Hinges of two leaves and a pin with their recesses, evenly spaced"))
          .withVisible(inRow(kControls)),
      valueInput(kHingePrefix + QStringLiteral("count"), QObject::tr("Hinges"), ValueKind::Unitless,
                 QStringLiteral("3"))
          .withStepMinimum(1.0)
          .withTooltip(QObject::tr("How many, 24 at most"))
          .withVisible(inRow(kControls, hinged)),
      hinge("width", QObject::tr("Hinge Width"), QStringLiteral("12 mm"), QObject::tr("Along the hinge line")),
      hinge("leaf", QObject::tr("Leaf Length"), QStringLiteral("10 mm"),
            QObject::tr("From the hinge line into the wing and into the surface")),
      hinge("thickness", QObject::tr("Leaf Thickness"), QStringLiteral("0.5 mm"), QObject::tr("Of each leaf")),
      hinge("pin_diameter", QObject::tr("Pin Diameter"), QStringLiteral("1 mm"), QObject::tr("Of the hinge pin")),
      length(kControls, kHingePrefix + kClearance, QObject::tr("Hinge Clearance"), QStringLiteral("0 mm"),
             QObject::tr("Room round the hinge in its recesses"), hinged),
      materialChoice(m_shared, kHingePrefix + kMaterial, true)
          .withLabel([](const CommandState&) { return QObject::tr("Hinge Material"); })
          .withTooltip(QObject::tr("The hinges'; None: the one any new body has"))
          .withVisible(inRow(kControls, hinged)),
  };
  return inputs;
}

InputDef WingStructureParts::ownOpenings() const {
  const Rows openings = rows(kLightening);
  const auto limit = [](const char* field, const QString& label, const QString& tooltip) {
    return valueInput(QLatin1String(field), label, ValueKind::Length, QString())
        .withStepMinimum(0.0, true)
        .withAuto([](const CommandState&, const CommandContext&) { return QObject::tr("As the openings"); })
        .withTooltip(tooltip);
  };
  const auto options = [openings](const CommandState& all) {
    Options choices;
    for (int i = 0; i < openings->count(all); ++i) {
      const CommandState row = openings->at(all, i);
      choices.append({row.text(idKey(kLightening)), marked(kLightening, row)});
    }
    return choices;
  };
  return foldedList(
             listInput(kOwnOpenings, QObject::tr("Own Openings"),
                       {choiceInput(kOpening, QObject::tr("Openings"), {}, QString())
                            .withChoices([options](const CommandState& state) {
                              return withLost(options(state.whole()), state.choice(kOpening),
                                              QObject::tr("Removed openings"));
                            })
                            .withTooltip(QObject::tr("The openings that are others in this rib")),
                        limit("edge_width", QObject::tr("Edge Width"),
                              QObject::tr("The least material to the rib's edge in this rib")),
                        limit("web_width", QObject::tr("Web Width"),
                              QObject::tr("The least material between openings in this rib")),
                        limit("maximum_width", QObject::tr("Maximum Width"),
                              QObject::tr("The widest an opening gets in this rib")),
                        limit("maximum_height", QObject::tr("Maximum Height"),
                              QObject::tr("The highest an opening gets in this rib"))},
                       QObject::tr("Add Own Openings"), QObject::tr("Openings %1"), 0),
             QObject::tr("Own openings"))
      .withOnRowAdded([options](CommandState& state, int row) {
        state.setChoice(CommandState::rowKey(kOwnOpenings, row, kOpening),
                        firstFree(state, kOwnOpenings, kOpening, row, options(state)));
      })
      .withTooltip(QObject::tr("Lightening openings of this rib that are not as the others'"))
      .withVisible(inRow(kOverrides, [](const CommandState& state) {
        return state.rows(kLightening) > 0 || state.rows(kOwnOpenings) > 0;
      }));
}

// ---------------------------------------------------------------------------
// The buttons under a table

void WingStructureParts::add(const QString& list, CommandState& state) const {
  const Rows own = rows(list);
  const ListWords* words = wordsOf(list);
  if (!own || words == nullptr) {
    return;
  }
  // What the entries before have.
  bool leading = false;
  QStringList places;
  for (int i = 0; i < own->count(state); ++i) {
    const CommandState row = own->at(state, i);
    leading = leading || (list == kEdges && row.choice(kEdgePrefix + kSide) == QStringLiteral("leading"));
    places << row.choice(kJointAt);
  }
  const QString id = nextId(state, *own, words->prefix + kPartId, words->letter);
  own->add(state, own->count(state));
  state.setText(words->prefix + kPartId, id);
  const QStringList panels = structurePanels(*m_shared, state);
  const QString inner = panels.value(0);
  const QString outer = panels.isEmpty() ? QString() : panels.last();
  if (list == kEdges) {
    state.setChoice(kEdgePrefix + kPartStart + kPanel, inner);
    state.setChoice(kEdgePrefix + kPartEnd + kPanel, outer);
    if (leading) {
      state.setChoice(kEdgePrefix + kSide, QStringLiteral("trailing"));
    }
  } else if (list == kControls) {
    state.setChoice(kControlPrefix + kPartStart + kPanel, outer);
    state.setChoice(kControlPrefix + kPartEnd + kPanel, outer);
  } else if (list == kJoints) {
    // Between two panels first: there a wing comes apart.
    Options options = jointPlaces(*m_shared, state);
    if (options.size() > 1) {
      std::rotate(options.begin(), options.begin() + 1, options.end());
    }
    const auto it = std::find_if(options.begin(), options.end(), [&places](const QPair<QString, QString>& option) {
      return !places.contains(option.first);
    });
    state.setChoice(kJointAt, it == options.end() ? options.first().first : it->first);
  }
}

void WingStructureParts::duplicate(const QString& list, CommandState& state) const {
  const Rows own = rows(list);
  const ListWords* words = wordsOf(list);
  if (!own || words == nullptr || own->count(state) == 0) {
    return;
  }
  const QString id = nextId(state, *own, words->prefix + kPartId, words->letter);
  own->duplicate(state, own->current(state));
  state.setText(words->prefix + kPartId, id);
}

void WingStructureParts::remove(const QString& list, CommandState& state) const {
  const Rows own = rows(list);
  if (!own || own->count(state) == 0) {
    return;
  }
  const QString id = state.text(idKey(list));
  rememberRows(state, *own, idKey(list));
  own->remove(state, own->current(state));
  if (list != kLightening) {
    return;
  }
  // The limits that single ribs have of these openings go with them.
  const int now = state.rows(kOverrides) > 0 ? state.currentRow(kOverrides) : -1;
  for (int i = 0; i < state.rows(kOverrides); ++i) {
    const QString openings = i == now ? kOwnOpenings : CommandState::rowKey(kOverrides, i, kOwnOpenings);
    for (int k = state.rows(openings) - 1; k >= 0; --k) {
      if (state.choice(CommandState::rowKey(openings, k, kOpening)) == id) {
        state.removeRow(openings, k);
      }
    }
  }
}

void WingStructureParts::groupRemoved(const QString& group, CommandState& state) const {
  const Rows own = rows(kLightening);
  const int now = own->current(state);
  for (int i = 0; i < own->count(state); ++i) {
    const auto key = [&](const QString& list) {
      return i == now ? list : CommandState::rowKey(kLightening, i, list);
    };
    const QString groups = key(kLightRibs);
    for (int k = state.rows(groups) - 1; k >= 0; --k) {
      if (state.choice(CommandState::rowKey(groups, k, kGroup)) == group) {
        state.removeRow(groups, k);
      }
    }
    const QString excluded = key(kLightExclude);
    for (int k = state.rows(excluded) - 1; k >= 0; --k) {
      if (ribGroupOf(state.choice(CommandState::rowKey(excluded, k, kRib))) == group) {
        state.removeRow(excluded, k);
      }
    }
  }
}

} // namespace mitcad::cmd
