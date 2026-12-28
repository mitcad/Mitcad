// SPDX-License-Identifier: MIT
#pragma once

// A tab of the CNC Libraries window (mitcad#7226), laid out as the print
// managers (print/ProfilesDialog.hpp) with their code: on the left a search
// and the items by place (print/LibraryPlaceList.hpp), Show hidden; on the
// right the selected item's header (itemHeader: its name, Built-in with
// Duplicate, Copy to ▾), the line that says where it is edited and whom
// that reaches (editingLine), then the tab's own page; under both New,
// Duplicate, Delete or Hide.
//
// Copies, duplicates, names and deletes of a library's items are the same
// commands for every kind (`cam_item_copy`, `cam_item_rename`,
// `cam_item_delete`); what a kind does its own way, a design's machine for
// one, its tab answers with the hooks.
//
// Logged with the tab's name, as the print managers: "CNC Holders groups:
// This design 1 | My library 2", "CNC Holders selected: ER16 long (user)",
// "CNC Holders copied to project: ER16 long".

#include <functional>

#include <QJsonObject>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVector>
#include <QWidget>

#include "../print/PrintLibrary.hpp"
#include "CamMachinesDialog.hpp"

class QCheckBox;
class QHBoxLayout;
class QLabel;
class QLineEdit;
class QPushButton;
class QTreeWidget;

namespace mitcad {

// What a tab lists, in words.
struct CamLibraryKind {
  QString log;       // "CNC Holders"
  QString names;     // its controls' object names: "camHolders" + "Search", "New", "Copy", ...
  QString listName;  // the list's own object name
  QString search;    // "Search holders"
  QString byPlace;   // "Holders by place"
  QString nothing;   // "No holder selected"
  QString newLabel;  // empty: no New (its items are saved from a design)
  QString newTip;
  bool renames = true;    // its Name can be changed here
  bool duplicates = true; // else one of it a place
  bool deletes = true;
  bool hides = true;      // its built-in items can be hidden
};

class CamLibraryPanel : public QWidget {
  Q_OBJECT

public:
  // `page` the tab's own, under the header.
  CamLibraryPanel(CamMachinesDialog::Host host, CamLibraryKind kind, QWidget* page, QWidget* parent = nullptr);

  // The items and the places listed; read again after every change.
  std::function<QVector<LibraryItem>()> read;
  QStringList places;
  // A kind's own ways: each true when it did (or asked and was refused),
  // false for the shared command.
  std::function<bool(const LibraryItem& item, const QString& place)> copyItem;
  std::function<bool(const LibraryItem& item)> duplicateItem;
  std::function<bool(const LibraryItem& item)> deleteItem;
  std::function<bool(const LibraryItem& item, const QString& name)> renameItem;
  std::function<void(QPushButton* anchor)> newItem;
  // Items another tab makes, names, copies and deletes (a machine's tools
  // in the Tools tab): this one only shows them. Unset: none.
  std::function<bool(const LibraryItem& item)> elsewhere;
  // Whether a copy can be made of an item; unset: of every one.
  std::function<bool(const LibraryItem& item)> duplicable;
  // The places an item can be copied to; unset: copyTargets.
  std::function<QStringList(const LibraryItem& item)> targets;

  // Reads the items again, keeping the one selected unless it is gone or
  // hidden out of the list.
  void refresh();
  const LibraryItem* current() const;
  const QVector<LibraryItem>& items() const { return m_items; }
  // Selects an item by its key ("<place>/<id>", for the Tools tab's two
  // kinds "<place>/<id>" of `kind`); false when it is not there.
  bool select(const QString& key, const QString& kind = QString());
  // The item refresh selects when it is there; nothing is read or shown.
  void prefer(const QString& key, const QString& kind);
  // The first item of the first of `places` that has one, at an opening.
  void selectFirst(const QStringList& places);

  QTreeWidget* list() const { return m_list; }
  // The item of a row of the list; null for a heading.
  const LibraryItem* itemOf(const QTreeWidgetItem* row) const;
  // A button of the tab's own after New, Duplicate and Delete.
  void addButton(QPushButton* button);
  // A line under the tab: what was done, or an error in words.
  void say(const QString& message, bool error = false);
  // A command, its refusal said; true when it ran.
  bool run(const QJsonObject& command, QJsonObject* result = nullptr);
  // Asks where among the writable places (the design's too with
  // `inDesign`); empty when not chosen.
  QString askWhere(QPushButton* anchor, bool inDesign = true);

signals:
  // Another item is shown (or the same one, read again).
  void shown();
  // An item was copied, made, named, hidden or deleted.
  void changed();

private:
  void rebuild();
  void showCurrent();
  bool canDuplicate(const LibraryItem& item) const;
  void choose(const QTreeWidgetItem* row);
  void copyTo();
  void duplicate();
  void remove();
  void rename();
  void toggleHidden();
  void menu(const QPoint& at);
  // The commands' `library` and `project` of an item.
  QJsonObject command(const char* name, const LibraryItem& item) const;
  // Runs cam_item_copy into `place`, asking to replace an item of the name.
  bool copyInto(const LibraryItem& item, const QString& place);
  // "Brought along: ER16 long" of an answer's `brought`; empty for none.
  static QString broughtText(const QJsonObject& result);
  void logGroups();

  CamMachinesDialog::Host m_host;
  CamLibraryKind m_kind;
  QVector<LibraryItem> m_items;
  QString m_key;      // the selected item's
  QString m_itemKind; // ... of the Tools tab's two kinds
  QSet<QString> m_folded;
  bool m_opened = false; // read once: Built-in folds at the first reading
  bool m_building = false;
  QString m_loggedGroups;
  QString m_loggedEditing;
  QLineEdit* m_search = nullptr;
  QTreeWidget* m_list = nullptr;
  QCheckBox* m_showHidden = nullptr;
  QLineEdit* m_name = nullptr;
  QLabel* m_used = nullptr;
  QWidget* m_builtIn = nullptr;
  QPushButton* m_headerDuplicate = nullptr;
  QPushButton* m_copyTo = nullptr;
  QLabel* m_editing = nullptr;
  QLabel* m_nothing = nullptr;
  QWidget* m_page = nullptr;
  QLabel* m_message = nullptr;
  QHBoxLayout* m_buttons = nullptr;
  QPushButton* m_new = nullptr;
  QPushButton* m_duplicate = nullptr;
  QPushButton* m_delete = nullptr;
  QPushButton* m_hide = nullptr;
};

} // namespace mitcad
