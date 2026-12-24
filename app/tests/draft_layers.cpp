// SPDX-License-Identifier: MIT
// The 2D drafting layer list (mitcad#4743): its rows from the model's
// `drafting_layers` answer (names, toggles, colors in words, line weights),
// VP Freeze shown only for a viewport, Plot Style only in a drawing of
// named plot styles (mitcad#5225), what a click on a cell asks for
// (the other state of a toggle, Current for a layer not current), a name
// edited in place, layer 0's name kept, and the selection kept when the
// rows are filled again; the Transparency column (mitcad#5224); every
// signal naming the layer by its name, also where a layer is named as
// another's handle (mitcad#5311); the drawing panel's compact form without
// a sideways scroll bar (mitcad#5543). The
// model's side is tested in
// core/model-tests/api/src/drafting_layers_4743_tests.rs.
#include "UnitTests.hpp"
#include "drawings/DraftLayerList.hpp"

#include <QCoreApplication>
#include <QHeaderView>
#include <QJsonArray>
#include <QJsonObject>
#include <QScrollBar>
#include <QStringList>
#include <QTreeWidgetItem>

#include <cstdio>

namespace {

QJsonObject probeLayer(const QString& handle, const QString& name, int color, bool frozen, bool current) {
  return QJsonObject{{QStringLiteral("handle"), handle},
                     {QStringLiteral("name"), name},
                     {QStringLiteral("color"), color},
                     {QStringLiteral("rgb"), QStringLiteral("#ff0000")},
                     {QStringLiteral("linetype"), QStringLiteral("DASHED")},
                     {QStringLiteral("lineweight"), 35},
                     {QStringLiteral("on"), true},
                     {QStringLiteral("frozen"), frozen},
                     {QStringLiteral("locked"), false},
                     {QStringLiteral("plot"), true},
                     {QStringLiteral("description"), QStringLiteral("Outer walls")},
                     {QStringLiteral("current"), current},
                     {QStringLiteral("viewport_frozen"), true}};
}

} // namespace

int draftLayersTests() {
  using namespace mitcad;
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "draft_layers: %s\n", message);
      ++failures;
    }
  };

  // The names of colors, line weights and line types.
  check(draftColorName(256) == QStringLiteral("ByLayer") && draftColorName(0) == QStringLiteral("ByBlock"),
        "by layer and by block are named");
  check(draftColorName(1) == QStringLiteral("Red") && draftColorName(8) == QStringLiteral("Gray"),
        "the index colors 1 to 8 are named in words");
  check(draftColorName(30) == QStringLiteral("Color 30"), "another index is Color N");
  check(draftColorName(QStringLiteral("#112233")) == QStringLiteral("#112233"), "a true color is its #rrggbb");
  check(draftLineweightName(35) == QStringLiteral("0.35\u00a0mm") &&
            draftLineweightName(-3) == QStringLiteral("Default") &&
            draftLineweightName(-1) == QStringLiteral("ByLayer"),
        "line weights are named in mm after a nonbreaking space, Default and ByLayer");
  check(draftLinetypeName(QStringLiteral("BYLAYER")) == QStringLiteral("ByLayer") &&
            draftLinetypeName(QStringLiteral("DASHED")) == QStringLiteral("DASHED"),
        "a line type keeps its name, ByLayer and ByBlock in words");
  check(!draftSwatch(QStringLiteral("#00ff00"), 12, Qt::black).isNull() &&
            draftSwatch(QStringLiteral("green-ish"), 12, Qt::black).isNull(),
        "a swatch only of a valid color");

  DraftLayerList list;
  QStringList asked;
  // The signals name the layer by its name (mitcad#5311).
  QObject::connect(&list, &DraftLayerList::toggled, [&asked](const QString& layer, const QString& key, bool value) {
    asked << QStringLiteral("%1 %2 %3").arg(layer, key, value ? QStringLiteral("true") : QStringLiteral("false"));
  });
  QObject::connect(&list, &DraftLayerList::renamed, [&asked](const QString& layer, const QString& name) {
    asked << QStringLiteral("%1 name %2").arg(layer, name);
  });
  QObject::connect(&list, &DraftLayerList::currentChosen,
                   [&asked](const QString& layer) { asked << QStringLiteral("%1 current").arg(layer); });

  QJsonObject wallsLayer = probeLayer(QStringLiteral("2A"), QStringLiteral("Walls"), 1, true, false);
  wallsLayer.insert(QStringLiteral("transparency"), 50);
  const QJsonArray layers{probeLayer(QStringLiteral("10"), QStringLiteral("0"), 7, false, true), wallsLayer};
  list.setLayers(layers, false);
  check(list.topLevelItemCount() == 2, "a row per layer");
  check(list.isColumnHidden(DraftLayerList::ViewportFreezeColumn), "VP Freeze only in a viewport");
  check(list.isColumnHidden(DraftLayerList::PlotStyleColumn), "Plot Style only in a named drawing");
  const QTreeWidgetItem* walls = list.topLevelItem(1);
  check(walls->text(DraftLayerList::NameColumn) == QStringLiteral("Walls") && list.handleOf(1) == QStringLiteral("2A"),
        "the row's name and handle");
  check(walls->data(DraftLayerList::FreezeColumn, Qt::CheckStateRole).toInt() == Qt::Checked &&
            walls->data(DraftLayerList::OnColumn, Qt::CheckStateRole).toInt() == Qt::Checked &&
            walls->data(DraftLayerList::CurrentColumn, Qt::CheckStateRole).toInt() == Qt::Unchecked,
        "the toggles show the layer's states");
  check(!walls->flags().testFlag(Qt::ItemIsUserCheckable), "a toggle is turned by the list's click, not Qt's");
  check(walls->text(DraftLayerList::ColorColumn) == QStringLiteral("Red") &&
            !walls->icon(DraftLayerList::ColorColumn).isNull(),
        "the color in words beside its swatch");
  check(walls->text(DraftLayerList::LinetypeColumn) == QStringLiteral("DASHED") &&
            walls->text(DraftLayerList::LineweightColumn) == QStringLiteral("0.35\u00a0mm"),
        "the line type and weight");
  // The transparency in percent after Line Weight, before Plot
  // (mitcad#5224); a layer without one is opaque.
  check(DraftLayerList::TransparencyColumn == DraftLayerList::LineweightColumn + 1 &&
            DraftLayerList::PlotColumn == DraftLayerList::TransparencyColumn + 1,
        "Transparency comes after Line Weight, before Plot");
  check(list.headerItem()->text(DraftLayerList::TransparencyColumn) == QStringLiteral("Transparency"),
        "the Transparency column's heading");
  check(walls->text(DraftLayerList::TransparencyColumn) == QStringLiteral("50") &&
            list.topLevelItem(0)->text(DraftLayerList::TransparencyColumn) == QStringLiteral("0"),
        "the transparency in percent, 0 opaque");
  check(DraftLayerList::toggleKey(DraftLayerList::TransparencyColumn).isEmpty(),
        "the transparency is no toggle");
  check(!list.topLevelItem(0)->flags().testFlag(Qt::ItemIsEditable) && walls->flags().testFlag(Qt::ItemIsEditable),
        "layer 0 keeps its name, another is edited in place");

  // A click on a toggle asks for its other state; on Current, for the
  // layer to be made current, but not the current one again.
  list.clickCell(1, DraftLayerList::FreezeColumn);
  list.clickCell(1, DraftLayerList::OnColumn);
  list.clickCell(1, DraftLayerList::CurrentColumn);
  list.clickCell(0, DraftLayerList::CurrentColumn);
  list.clickCell(1, DraftLayerList::ColorColumn);
  list.clickCell(1, DraftLayerList::ViewportFreezeColumn);
  const QStringList clicked{QStringLiteral("Walls frozen false"), QStringLiteral("Walls on false"),
                            QStringLiteral("Walls current")};
  check(asked == clicked, "clicks ask for the other states and Current, nothing else");
  asked.clear();

  // A name edited in place: the old name and the new one.
  list.topLevelItem(1)->setText(DraftLayerList::NameColumn, QStringLiteral(" Outer "));
  check(asked == QStringList({QStringLiteral("Walls name Outer")}), "a name edited is asked for, trimmed");
  asked.clear();

  // A viewport's VP Freeze; the selection kept as the rows are filled again.
  list.selectHandle(QStringLiteral("2A"));
  list.setLayers(layers, true);
  check(!list.isColumnHidden(DraftLayerList::ViewportFreezeColumn), "VP Freeze shown for a viewport");
  check(list.selectedHandle() == QStringLiteral("2A"), "the selected layer stays selected");
  check(asked.isEmpty(), "filling the rows asks for nothing");
  list.clickCell(1, DraftLayerList::ViewportFreezeColumn);
  check(asked == QStringList({QStringLiteral("Walls viewport_frozen false")}), "VP Freeze turned in the viewport");
  asked.clear();

  // A layer named as another layer's handle (mitcad#5311): Walls' handle
  // is A while a layer is named A. The commands take a layer by name
  // first, so every signal and the selection name Walls by its name, and
  // a rename names it by its name before the edit.
  {
    QJsonObject aLayer = probeLayer(QStringLiteral("2B"), QStringLiteral("A"), 7, false, false);
    aLayer.insert(QStringLiteral("viewport_frozen"), false);
    QJsonObject wallsA = probeLayer(QStringLiteral("A"), QStringLiteral("Walls"), 1, false, false);
    wallsA.insert(QStringLiteral("viewport_frozen"), false);
    const QJsonArray clash{probeLayer(QStringLiteral("10"), QStringLiteral("0"), 7, false, true), aLayer, wallsA};
    list.setLayers(clash, true);
    check(list.handleOf(2) == QStringLiteral("A") && list.nameOf(2) == QStringLiteral("Walls") &&
              list.nameOf(1) == QStringLiteral("A"),
          "each row's handle and name kept apart");
    list.selectHandle(QStringLiteral("A"));
    check(list.selectedHandle() == QStringLiteral("A") && list.selectedName() == QStringLiteral("Walls"),
          "the layer of handle A selected is named Walls");
    list.clickCell(2, DraftLayerList::OnColumn);
    list.clickCell(2, DraftLayerList::FreezeColumn);
    list.clickCell(2, DraftLayerList::LockColumn);
    list.clickCell(2, DraftLayerList::PlotColumn);
    list.clickCell(2, DraftLayerList::ViewportFreezeColumn);
    list.clickCell(2, DraftLayerList::CurrentColumn);
    const QStringList byName{QStringLiteral("Walls on false"),
                             QStringLiteral("Walls frozen true"),
                             QStringLiteral("Walls locked true"),
                             QStringLiteral("Walls plot false"),
                             QStringLiteral("Walls viewport_frozen true"),
                             QStringLiteral("Walls current")};
    check(asked == byName, "Walls' toggles and Current name Walls, not its handle A");
    asked.clear();
    list.topLevelItem(2)->setText(DraftLayerList::NameColumn, QStringLiteral("Outer"));
    check(asked == QStringList({QStringLiteral("Walls name Outer")}), "a rename of Walls names it Walls, not A");
    check(list.selectedName() == QStringLiteral("Walls"), "the name edited is the model's until the rows are filled");
    asked.clear();
    list.setLayers(layers, false);
  }
  check(DraftLayerList::toggleKey(DraftLayerList::LockColumn) == QStringLiteral("locked") &&
            DraftLayerList::toggleKey(DraftLayerList::PlotColumn) == QStringLiteral("plot") &&
            DraftLayerList::toggleKey(DraftLayerList::NameColumn).isEmpty(),
        "the toggles' keys are the commands' fields");

  // A drawing of named plot styles: each layer's style, Normal for none;
  // a click on it asks for nothing.
  QJsonArray named = layers;
  QJsonObject styled = named.at(1).toObject();
  styled.insert(QStringLiteral("plot_style"), QStringLiteral("Thick"));
  named.replace(1, styled);
  list.setLayers(named, false, true);
  check(!list.isColumnHidden(DraftLayerList::PlotStyleColumn), "Plot Style shown in a named drawing");
  check(list.topLevelItem(1)->text(DraftLayerList::PlotStyleColumn) == QStringLiteral("Thick") &&
            list.topLevelItem(0)->text(DraftLayerList::PlotStyleColumn) == QStringLiteral("Normal"),
        "each layer's plot style, Normal for none");
  asked.clear();
  list.clickCell(1, DraftLayerList::PlotStyleColumn);
  check(asked.isEmpty() && DraftLayerList::toggleKey(DraftLayerList::PlotStyleColumn).isEmpty(),
        "the plot style is no toggle");

  // The compact list of the drawing panel (mitcad#5543): Current as a
  // mark, On, Freeze and Lock as icons, the name last with its swatch,
  // elided, its whole name on hover; no header and never a sideways
  // scroll bar, also with 40 long names in a narrow list.
  {
    DraftLayerList compact;
    QStringList compactAsked;
    QObject::connect(&compact, &DraftLayerList::toggled,
                     [&compactAsked](const QString& layer, const QString& key, bool value) {
                       compactAsked << QStringLiteral("%1 %2 %3")
                                           .arg(layer, key, value ? QStringLiteral("true") : QStringLiteral("false"));
                     });
    QObject::connect(&compact, &DraftLayerList::currentChosen,
                     [&compactAsked](const QString& layer) { compactAsked << QStringLiteral("%1 current").arg(layer); });
    compact.setCompact(true);
    check(compact.isCompact() && compact.isHeaderHidden(), "the compact list has no header");
    check(compact.horizontalScrollBarPolicy() == Qt::ScrollBarAlwaysOff, "the compact list never scrolls sideways");
    check(compact.textElideMode() == Qt::ElideRight, "the compact list elides its names");
    QJsonArray many{probeLayer(QStringLiteral("10"), QStringLiteral("0"), 7, false, true)};
    for (int i = 1; i <= 40; ++i) {
      many.append(probeLayer(QStringLiteral("%1").arg(0x100 + i, 0, 16),
                             QStringLiteral("A-Very-Long-Layer-Name-For-Walls-And-Doors-Number-%1").arg(i), 1,
                             i % 3 == 0, false));
    }
    compact.setLayers(many, false, true);
    for (const int hidden : {DraftLayerList::ColorColumn, DraftLayerList::LinetypeColumn,
                             DraftLayerList::LineweightColumn, DraftLayerList::TransparencyColumn,
                             DraftLayerList::PlotColumn, DraftLayerList::PlotStyleColumn,
                             DraftLayerList::ViewportFreezeColumn}) {
      check(compact.isColumnHidden(hidden), "the compact list leaves the other columns to Layer Properties");
    }
    for (const int shown : {DraftLayerList::NameColumn, DraftLayerList::CurrentColumn, DraftLayerList::OnColumn,
                            DraftLayerList::FreezeColumn, DraftLayerList::LockColumn}) {
      check(!compact.isColumnHidden(shown), "the compact list shows Current, On, Freeze, Lock and the name");
    }
    check(compact.header()->visualIndex(DraftLayerList::NameColumn) ==
              compact.header()->count() - 1,
          "the name comes last, taking the width the icons leave");
    compact.resize(200, 240);
    compact.show();
    QCoreApplication::processEvents();
    check(!compact.horizontalScrollBar()->isVisible(), "40 long names at 200 px: no sideways scroll bar");
    const QTreeWidgetItem* third = compact.topLevelItem(3);
    check(third->toolTip(DraftLayerList::NameColumn).startsWith(third->text(DraftLayerList::NameColumn)),
          "the whole name on hover");
    check(!third->icon(DraftLayerList::NameColumn).isNull(), "the name beside its color's swatch");
    check(!third->icon(DraftLayerList::FreezeColumn).isNull() && !third->icon(DraftLayerList::OnColumn).isNull() &&
              !third->icon(DraftLayerList::LockColumn).isNull(),
          "the states drawn as icons");
    check(third->data(DraftLayerList::FreezeColumn, Qt::CheckStateRole).isNull(), "no check boxes in the compact list");
    check(compact.stateOf(3, DraftLayerList::FreezeColumn) && !compact.stateOf(1, DraftLayerList::FreezeColumn) &&
              compact.stateOf(0, DraftLayerList::CurrentColumn),
          "each row's states kept");
    check(compact.topLevelItem(0)->font(DraftLayerList::NameColumn).bold() &&
              !third->font(DraftLayerList::NameColumn).bold() &&
              !compact.topLevelItem(0)->icon(DraftLayerList::CurrentColumn).isNull() &&
              third->icon(DraftLayerList::CurrentColumn).isNull(),
          "the current layer marked and in bold");
    const QString thirdName = compact.nameOf(3);
    compact.clickCell(3, DraftLayerList::FreezeColumn);
    compact.clickCell(3, DraftLayerList::LockColumn);
    compact.clickCell(3, DraftLayerList::CurrentColumn);
    compact.clickCell(3, DraftLayerList::PlotColumn);
    check(compactAsked == QStringList({QStringLiteral("%1 frozen false").arg(thirdName),
                                       QStringLiteral("%1 locked true").arg(thirdName),
                                       QStringLiteral("%1 current").arg(thirdName)}),
          "the compact icons ask as the check boxes do; Plot is Layer Properties'");
    // A viewport's: VP Freeze shown, before the name.
    compact.setLayers(many, true);
    check(!compact.isColumnHidden(DraftLayerList::ViewportFreezeColumn) &&
              compact.header()->visualIndex(DraftLayerList::ViewportFreezeColumn) <
                  compact.header()->visualIndex(DraftLayerList::NameColumn),
          "a viewport's VP Freeze before the name");
    QCoreApplication::processEvents();
    check(!compact.horizontalScrollBar()->isVisible(), "a viewport's compact list: no sideways scroll bar");
  }
  // The current-layer choice's picture: four icons wide.
  check(draftLayerStatesIconSize(16) == QSize(4 * 16 + 6, 16) &&
            !draftLayerStatesIcon(probeLayer(QStringLiteral("2A"), QStringLiteral("Walls"), 1, true, false), 16,
                                  Qt::black)
                 .isNull(),
        "a layer's states and swatch as one picture");
  return failures;
}
MITCAD_UNIT_TEST(draftLayersTests);
