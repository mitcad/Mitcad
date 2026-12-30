// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QDialog>
#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QPair>
#include <QPointer>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVariantMap>

#include "../print/PrintKeys.hpp"

class QCheckBox;
class QComboBox;
class QLabel;
class QModelIndex;
class QPoint;
class QPushButton;
class QTreeWidget;
class QTreeWidgetItem;

namespace mitcad {

class DocumentHost;

// What Property Sets shows (mitcad#496): a body, an occurrence (a path
// from the root, "O1/O4", or its uid) and a component (C0 the root);
// fields left empty are not shown, and the component follows from the
// occurrence or the body.
struct PropertyTarget {
  QString body;
  QString occurrence;
  QString component;

  bool isEmpty() const { return body.isEmpty() && occurrence.isEmpty() && component.isEmpty(); }
};

// Property Sets (mitcad#496): the typed properties of a body, an
// occurrence and its component, a table per level with the sets foldable,
// from the model's `property_sets` query (stored values, those a library
// part gives and the computed ones). Each value shows its type and its
// source (user, rvt, ifc, ipt, f3d, library, computed), both in words
// (PropertyTexts.hpp, mitcad#5575), with units as "mm²"; an imported value
// the user changed shows the value its source gave. Values are edited in
// place (double-click or F2): a value of an own type with allowed values,
// and a yes/no, as a choice. An occurrence lists its component's values
// as inherited; editing one sets the occurrence's own value over it. Add
// and Remove set and remove a property; Types... defines and removes the
// design's own types. Each change is one model command, one undo step.
// Several rows are selected with Ctrl+click and Shift+click (mitcad#7004):
// Remove, a value, Decimals… and Type… then reach every selected property
// that takes them, as one undo step, or none with the row and the reason.
// Property Forms… fills in the properties of a saved form at once
// (PropertyFormsDialog, mitcad#3247).
class PropertySetsDialog : public QDialog {
  Q_OBJECT

public:
  PropertySetsDialog(DocumentHost& host, QWidget* parent = nullptr);

  // What to show; refreshes.
  void setTarget(const PropertyTarget& target);
  // Shows the properties as the model has them now.
  void refresh();
  // Material… of the print settings' Filament row (mitcad#655): the
  // Materials window for the bodies (uids) or the component.
  std::function<void(const QStringList& bodies, const QString& component)> openMaterial;
  // Edit… beside a Printer or Process profile: the profile editor of the
  // kind and the item ("<place>/<id>").
  std::function<void(const QString& kind, const QString& key)> openProfile;
  // Own settings' pencil below the root (mitcad#655): the level's own
  // process settings in the settings form, `owner` its uid, `name` as the
  // design shows it and `occurrence` the path of the occurrence shown (empty:
  // none). Process's pencil opens the process (openProfile).
  std::function<void(const QString& owner, const QString& name, const QString& occurrence)> openOwnSettings;

private:
  enum Column { kKey, kValue, kType, kSource };

  // A property's row as a command names it, kept while the table is built
  // again (mitcad#7004).
  struct PropertyRow {
    QString name;  // rowName
    QString label; // as a message names it, with its level and set where needed
    QString owner;
    QString set;
    QString key;
    QString base;         // its type's base type
    QVariantMap property; // as the query gave it
  };
  using RowTest = bool (*)(const QTreeWidgetItem*);

  static PropertyRow rowOf(const QTreeWidgetItem* item);
  // The rows an action on `item` reaches: every selected one that `takes`
  // it when `item` is one of the selected rows, else `item` alone.
  QList<PropertyRow> rowsWith(const QTreeWidgetItem* item, RowTest takes) const;
  // Runs a command per row as one undo step named `step`, or none: the
  // message line then names the row that refused and why. `what` is what
  // the log says of it ("set: W-20").
  bool runTogether(const QList<PropertyRow>& rows, const QJsonArray& commands, const QString& step,
                   const QString& what);
  void edit(QTreeWidgetItem* item, int column);
  void editChoice(QTreeWidgetItem* item, const QStringList& choices);
  void cellEdited(QTreeWidgetItem* item, int column);
  // Whether `typed` is the value the row shows, or as it is written.
  static bool leftAsItWas(const QTreeWidgetItem* item, const QString& typed);
  // Return on a value left as it was: with several rows edited, the others
  // get it (mitcad#7004). True when it did so.
  bool enteredAsItWas(const QModelIndex& index, const QString& typed);
  void setValues(const QList<PropertyRow>& rows, const QString& typed);
  // The first row whose Part number another part of the project has as
  // `typed`, while the project numbers its parts (mitcad#3538); -1: none.
  int takenNumber(const QList<PropertyRow>& rows, const QString& typed) const;
  void addProperty();
  // Removes the selected properties that are stored on their level; the
  // message line says how many others stay and why.
  void removeProperties();
  void editTypes();
  // The design's number formats (mitcad#4791): its Decimals of masses,
  // areas and volumes (the one Physical Properties shows) and its
  // Thousands separator, each a model command.
  void designDecimalsChosen();
  void thousandsToggled(bool on);
  // A row's right-click menu, for the selected rows it is one of
  // (mitcad#7004): Decimals… of a number or quantity stored on the row's
  // level (mitcad#4791), its own decimals in a small dialog, Type… of a
  // stored property, and Remove.
  void rowMenu(const QPoint& at);
  void editDecimals(const QList<PropertyRow>& rows);
  void editType(const QList<PropertyRow>& rows);
  // The design's own types: name and base type.
  QList<QPair<QString, QString>> ownTypes() const;
  // Property Forms (mitcad#3247) for the levels shown.
  void openForms();
  // The print settings the most specific level prints with (mitcad#640,
  // mitcad#655; the `print_settings` query), titled Print settings: Printer
  // and Process with the profile chosen (plain; a click opens a drop-down of
  // the choosable items, Edit opens Printers and Processes) and Material
  // (a click or Edit opens Materials), each value under a category ›
  // sub-group heading in the key table's order with the icon of the owner
  // that gives it, the level's own bold. The values are a summary, set in
  // the windows Edit opens. At 100 % infill in a pattern that does not work
  // at it the pattern's row warns, with what to do under it (mitcad#7761).
  // Edit and ↺ follow the value as shown, elided to leave them room inside
  // the Value column; a click on one does its action only, never also the
  // value's (mitcad#827). The profile drop-down is opaque and ends when its
  // list closes, with a choice or without one.
  void addPrintSettings(const QJsonArray& levels, const QSet<QString>& folded, const QString& current,
                        QStringList& rows);
  // Opens a print profile's drop-down (the delegate's editor).
  void editPrint(QTreeWidgetItem* item);
  // The native table mounts real profile drop-downs and glyph actions;
  // its cells do not run Qt delegate painting or mouse hit tests.
  void createNativePrintCells();
  // Materials for the body or the component shown (Material's row).
  void openPrintMaterial();
  // Own settings of the level shown (`owner`) in the settings form.
  void openLevelOwnSettings(const QString& owner);
  // Sets (null: removes) a print value or profile of the shown level, later.
  void setPrint(const QString& set, const QString& key, const QJsonObject& value, const QString& shown);
  // The message line: a refusal, or (`error` false) what was done.
  void say(const QString& message, bool error = true);
  void updateButtons();
  // The row's id in logs and refusals: "<level> <set>/<key>".
  static QString rowName(const QTreeWidgetItem* item);
  void logLayout();

  DocumentHost& m_host;
  PropertyTarget m_target;
  QTreeWidget* m_table = nullptr;
  QLabel* m_title = nullptr;
  QLabel* m_message = nullptr;
  QCheckBox* m_computed = nullptr;
  QComboBox* m_decimals = nullptr;  // the design's Decimals (mitcad#4791)
  QCheckBox* m_thousands = nullptr; // the design's Thousands separator
  QPushButton* m_add = nullptr;
  QPushButton* m_remove = nullptr;
  QPushButton* m_types = nullptr;
  QPushButton* m_forms = nullptr;
  QPushButton* m_close = nullptr;
  // The levels as the last answer gave them.
  QJsonObject m_answer;
  bool m_building = false;
  // The rows the open value editor sets, when they are several.
  QList<PropertyRow> m_editing;
  qsizetype m_loggedSelection = 0; // selected properties as logged last
  QString m_logged;     // the cells' places
  QString m_loggedRows; // the properties as shown
  QString m_loggedFormat; // the design's number formats as shown
  // Shown for another body, occurrence or component since the last
  // refresh: its levels from the top, not the last one's current row.
  bool m_newTarget = false;
  PrintKeyTable m_keys;     // print_keys (mitcad#655)
  // The print block's widgets by the name their place is logged under.
  QList<QPair<QString, QPointer<QWidget>>> m_printWidgets;
};

} // namespace mitcad
