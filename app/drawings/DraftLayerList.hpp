// SPDX-License-Identifier: MIT
// The 2D drafting layer list (mitcad#4743, docs/ui-conventions.md "The
// drafting layers"): a row per layer from the model's `drafting_layers`
// answer, its name first, then whether it is current, On, Freeze, Lock,
// its color (a swatch and the color's name), line type and line weight,
// its transparency in percent (mitcad#5224), Plot, in a drawing of named plot
// styles its Plot Style (mitcad#5225), and in a model space viewport its VP
// Freeze. A click on a toggle's
// cell asks for the other state, on Current to make the layer current; a
// name is edited in place (but layer 0's). The list changes nothing
// itself: it says what was asked (its signals), and the answer fills it
// again. It knows no drawing, so that another list of layers can show it.
// Compact (mitcad#5543: the drawing panel's list, which never scrolls
// sideways) it shows only Current as a mark, On, Freeze and Lock as icons
// a click turns, in a viewport VP Freeze, and the name last with its
// color's swatch, elided to the panel's width with the whole name in its
// tooltip; the other columns are the Layer Properties dialog's (the full
// list) and the selected layer's fields below the panel's list.
#pragma once

#include <QColor>
#include <QIcon>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QList>
#include <QPair>
#include <QPoint>
#include <QSize>
#include <QString>
#include <QStringList>
#include <QTreeWidget>

namespace mitcad {

// A drafting color's name in words, as the model keeps it (256 by layer,
// 0 by block, an index or "#rrggbb"): ByLayer, ByBlock, Red, Yellow,
// Green, Cyan, Blue, Magenta, White, Gray, Color N, or the true color's
// "#rrggbb".
QString draftColorName(const QJsonValue& color);
// A line weight's name (-1 by layer, -2 by block, -3 the default, else
// hundredths of a millimeter): ByLayer, ByBlock, Default, "0.35 mm".
QString draftLineweightName(int weight);
// A line type's name: ByLayer and ByBlock in words, a loaded one's own.
QString draftLinetypeName(const QString& name);
// A color's swatch `side` pixels square with its edge in `edge`, so that
// a light swatch shows on a light list; null for no valid "#rrggbb".
QIcon draftSwatch(const QString& rgb, int side, const QColor& edge);

// A layer's states and color as one picture `side` pixels high (mitcad#5543:
// the current-layer choice's entries): On, Freeze and Lock as the compact
// list draws them, then its swatch, of a `drafting_layers` layer.
QIcon draftLayerStatesIcon(const QJsonObject& layer, int side, const QColor& edge);
// That picture's size for icons `side` pixels high.
QSize draftLayerStatesIconSize(int side);

// A row of the Properties section (mitcad#5217): of a `drafting_properties`
// answer's `rows` (a selection of one kind: its geometry and its kind's
// values) or one entity's `geometry`.
struct DraftPropertyRow {
  // How it is shown: its value only (worked out, read only, or on a
  // locked layer), a choice of its list, or a field to type it in.
  enum class Field { Shown, Choice, Typed };
  QString key;
  // Its label, translated where the app knows it.
  QString label;
  // Its value as the model shows it; empty where the entities differ.
  QString shown;
  // The field's object name: "draftGeometry_" and its key, every
  // character that is no letter or digit as '_'.
  QString fieldName;
  Field field = Field::Shown;
  // The values it takes (the model's) and how they are shown.
  QStringList choices;
  QStringList choiceTexts;
};
// An answer's rows; with `locked` every one shown only.
QList<DraftPropertyRow> draftPropertyRows(const QJsonObject& answer, bool locked);
// A row's label as the app shows it: the model's English one translated
// where the app knows it, else as the model has it.
QString draftRowLabel(const QString& label);
// A choice's value as shown: Yes and No translated, others as they are.
QString draftChoiceText(const QString& value);
// A row's field's object name.
QString draftRowFieldName(const QString& key);
// The `geometry` of `drafting_set_properties` a row typed or chosen
// sets; empty when it is what the row shows (or nothing typed where the
// entities differ).
QJsonObject draftRowChange(const DraftPropertyRow& row, const QString& typed);

class DraftLayerList : public QTreeWidget {
  Q_OBJECT
public:
  // Its columns, in order.
  enum Column {
    NameColumn = 0,
    CurrentColumn,
    OnColumn,
    FreezeColumn,
    LockColumn,
    ColorColumn,
    LinetypeColumn,
    LineweightColumn,
    TransparencyColumn,
    PlotColumn,
    PlotStyleColumn,
    ViewportFreezeColumn,
    ColumnCount
  };

  explicit DraftLayerList(QWidget* parent = nullptr);

  // The compact list of the drawing panel (mitcad#5543): see above. Set
  // before setLayers.
  void setCompact(bool compact);
  bool isCompact() const { return m_compact; }
  // Whether a row's toggle is on (Current, On, Freeze, Lock, Plot, VP
  // Freeze), in either form.
  bool stateOf(int row, int column) const;

  // Fills the rows from `drafting_layers`' `layers`, keeping the selected
  // layer; with `viewport` (the answer of a query with `view`) its VP
  // Freeze column is shown, with `namedStyles` (a drawing of named plot
  // styles, mitcad#5225) its Plot Style column.
  void setLayers(const QJsonArray& layers, bool viewport, bool namedStyles = false);
  // The selected layer's handle, empty with none.
  QString selectedHandle() const;
  // Selects the layer of this handle (none when it has no row).
  void selectHandle(const QString& handle);
  // The handle of a row.
  QString handleOf(int row) const;
  // The selected layer's name as the model has it (not as an edit in
  // place shows it), empty with none. The layer commands are sent with
  // it, not the handle (mitcad#5311): they take a layer by name first,
  // and a layer may be named as another's handle ("A").
  QString selectedName() const;
  // The name of a row, as selectedName.
  QString nameOf(int row) const;
  // The toggle's key of a column, as `drafting_edit_layer` and
  // `drafting_viewport_layers` name it (`on`, `frozen`, `locked`, `plot`,
  // `viewport_frozen`); empty for a column without one.
  static QString toggleKey(int column);
  // A click on a row's cell: a toggle asks for its other state, Current
  // for the layer to be made current (what a click on the list does).
  void clickCell(int row, int column);
  // Each toggle cell's middle in the viewport, named `<layer>/<key>`
  // (`Walls/frozen`), Current's (`Walls/current`) and the name's
  // (`Walls/name`, a double-click edits it): the drawing panel logs them
  // for the UI tests, which click there.
  QList<QPair<QString, QPoint>> cellCenters() const;

signals:
  // The signals name the layer by its name as the model has it (see
  // selectedName).
  // A toggle clicked: the state asked for.
  void toggled(const QString& layer, const QString& key, bool value);
  // A name edited in place: the layer's name before and the new one.
  void renamed(const QString& layer, const QString& name);
  // Current clicked on a layer that is not current.
  void currentChosen(const QString& layer);

protected:
  // A selected row as the panels' inset translucent band of the accent
  // (UI conventions, States; mitcad#5347), not the style's square
  // highlight that hid the row's check boxes.
  void drawRow(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override;

private:
  // The compact form's columns: their widths and order.
  void layOutCompact();

  bool m_filling = false;
  bool m_compact = false;
};

} // namespace mitcad
