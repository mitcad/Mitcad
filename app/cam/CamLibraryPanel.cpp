// SPDX-License-Identifier: MIT
#include "CamLibraryPanel.hpp"

#include <algorithm>
#include <utility>

#include <QCheckBox>
#include <QHBoxLayout>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPushButton>
#include <QSplitter>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/InputTurn.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"
#include "../platform/MacDialogs.hpp"
#include "../print/LibraryPlaceList.hpp"
#include "CamLibraryItems.hpp"

namespace mitcad {

namespace {

const int kKeyRole = librarylist::keyRole();
constexpr int kKindRole = Qt::UserRole + 20; // an item row's kind

QString text(const QJsonObject& object, const char* field) { return object.value(QLatin1String(field)).toString(); }

} // namespace

CamLibraryPanel::CamLibraryPanel(CamMachinesDialog::Host host, CamLibraryKind kind, QWidget* page, QWidget* parent)
    : QWidget(parent), m_host(std::move(host)), m_kind(std::move(kind)), m_page(page) {
  const auto named = [this](QWidget* widget, const char* part) {
    widget->setObjectName(m_kind.names + QLatin1String(part));
  };
  auto* layout = new QVBoxLayout(this);
  auto* splitter = new QSplitter(Qt::Horizontal);
  splitter->setChildrenCollapsible(false);
  auto* side = new QWidget;
  auto* sideBox = new QVBoxLayout(side);
  sideBox->setContentsMargins(0, 0, 0, 0);
  m_search = new QLineEdit;
  named(m_search, "Search");
  m_search->setPlaceholderText(m_kind.search);
  m_search->setAccessibleName(m_kind.search);
  m_search->setClearButtonEnabled(true);
  sideBox->addWidget(m_search);
  m_list = librarylist::makeList(m_kind.listName, m_kind.byPlace);
  sideBox->addWidget(m_list, 1);
  m_showHidden = makeShowHiddenBox();
  named(m_showHidden, "ShowHidden");
  sideBox->addWidget(m_showHidden, 0, Qt::AlignLeft);
  splitter->addWidget(side);

  auto* editor = new QWidget;
  auto* editorBox = new QVBoxLayout(editor);
  editorBox->setContentsMargins(8, 0, 0, 0);
  editorBox->addLayout(itemHeader(&m_name, &m_used, &m_builtIn, &m_headerDuplicate, &m_copyTo, &m_editing));
  named(m_name, "Name");
  named(m_used, "Used");
  named(m_builtIn, "BuiltIn");
  named(m_headerDuplicate, "BuiltInDuplicate");
  named(m_copyTo, "CopyTo");
  named(m_editing, "Editing");
  editorBox->addWidget(m_editing);
  m_nothing = new QLabel(m_kind.nothing);
  m_nothing->setAlignment(Qt::AlignCenter);
  setRoleStyleSheet(m_nothing, ColorRole::TextSecondary);
  editorBox->addWidget(m_nothing, 1);
  editorBox->addWidget(m_page, 1);
  splitter->addWidget(editor);
  splitter->setStretchFactor(0, 0);
  splitter->setStretchFactor(1, 1);
  splitter->setSizes({260, 860});
  layout->addWidget(splitter, 1);

  m_message = new QLabel;
  named(m_message, "Message");
  m_message->setWordWrap(true);
  m_message->hide();
  layout->addWidget(m_message);
  m_buttons = new QHBoxLayout;
  m_new = new QPushButton(m_kind.newLabel);
  named(m_new, "New");
  m_new->setToolTip(m_kind.newTip);
  m_new->setVisible(!m_kind.newLabel.isEmpty());
  m_duplicate = new QPushButton(tr("Duplicate"));
  named(m_duplicate, "Duplicate");
  m_duplicate->setVisible(m_kind.duplicates);
  m_delete = new QPushButton(tr("Delete"));
  named(m_delete, "Delete");
  m_delete->setVisible(m_kind.deletes);
  m_hide = makeHideButton();
  named(m_hide, "Hide");
  for (QPushButton* button : {m_new, m_duplicate, m_delete, m_hide}) {
    m_buttons->addWidget(button);
  }
  m_buttons->addStretch(1);
  layout->addLayout(m_buttons);
  // Enter in a field saves it: no button takes Enter.
  for (QPushButton* button : {m_headerDuplicate, m_copyTo, m_new, m_duplicate, m_delete, m_hide}) {
    mac::auxiliaryButton(button);
  }

  connect(m_search, &QLineEdit::textChanged, this, [this] {
    rebuild();
    logGroups();
  });
  connect(m_list, &QTreeWidget::currentItemChanged, this, [this](QTreeWidgetItem* row) { choose(row); });
  connect(m_list, &QWidget::customContextMenuRequested, this, &CamLibraryPanel::menu);
  const auto folded = [this](const QTreeWidgetItem* row, bool fold) {
    if (m_building || row->parent() != nullptr) {
      return; // a sub-group is no place
    }
    const QString place = row->data(1, kKeyRole).toString();
    if (fold) {
      m_folded.insert(place);
    } else {
      m_folded.remove(place);
    }
    logGroups();
  };
  connect(m_list, &QTreeWidget::itemCollapsed, this, [folded](QTreeWidgetItem* row) { folded(row, true); });
  connect(m_list, &QTreeWidget::itemExpanded, this, [folded](QTreeWidgetItem* row) { folded(row, false); });
  connect(m_showHidden, &QCheckBox::toggled, this, [this](bool on) {
    qInfo().noquote() << QStringLiteral("%1 show hidden: %2")
                             .arg(m_kind.log, on ? QStringLiteral("on") : QStringLiteral("off"));
    if (const LibraryItem* item = current(); !on && item != nullptr && item->hidden) {
      m_key.clear(); // out of sight with the others
    }
    rebuild();
    showCurrent();
    logGroups();
  });
  connect(m_name, &QLineEdit::editingFinished, this, &CamLibraryPanel::rename);
  connect(m_copyTo, &QPushButton::clicked, this, &CamLibraryPanel::copyTo);
  connect(m_duplicate, &QPushButton::clicked, this, &CamLibraryPanel::duplicate);
  connect(m_headerDuplicate, &QPushButton::clicked, this, &CamLibraryPanel::duplicate);
  connect(m_delete, &QPushButton::clicked, this, &CamLibraryPanel::remove);
  connect(m_hide, &QPushButton::clicked, this, &CamLibraryPanel::toggleHidden);
  connect(m_new, &QPushButton::clicked, this, [this] {
    if (newItem) {
      newItem(m_new);
    }
  });
}

void CamLibraryPanel::addButton(QPushButton* button) {
  mac::auxiliaryButton(button);
  m_buttons->insertWidget(m_buttons->count() - 1, button);
}

void CamLibraryPanel::say(const QString& message, bool error) {
  m_message->setText(message);
  m_message->setVisible(!message.isEmpty());
  if (error) {
    setErrorStyleSheet(m_message);
  } else {
    m_message->setStyleSheet(QString());
  }
  if (!message.isEmpty()) {
    qInfo().noquote() << QStringLiteral("%1: %2").arg(m_kind.log, logname::text(message));
  }
}

bool CamLibraryPanel::run(const QJsonObject& command, QJsonObject* result) {
  if (m_host.run(command, result)) {
    return true;
  }
  const QString reason = m_host.lastError ? m_host.lastError() : QString();
  qInfo().noquote() << QStringLiteral("%1: %2 refused: %3").arg(m_kind.log, text(command, "cmd"), logname::text(reason));
  say(modelMessage(userText(reason)), true);
  return false;
}

QString CamLibraryPanel::askWhere(QPushButton* anchor, bool inDesign) {
  QStringList writable = places;
  writable.removeAll(QStringLiteral("mitcad"));
  if (!inDesign) {
    writable.removeAll(QStringLiteral("design"));
  }
  return choosePlaceAmong(anchor, m_kind.log + QStringLiteral(" new"), writable, writable.value(0));
}

const LibraryItem* CamLibraryPanel::current() const {
  const auto at = std::find_if(m_items.cbegin(), m_items.cend(), [this](const LibraryItem& item) {
    return !m_key.isEmpty() && item.key() == m_key && (m_itemKind.isEmpty() || item.kind == m_itemKind);
  });
  return at != m_items.cend() ? &*at : nullptr;
}

const LibraryItem* CamLibraryPanel::itemOf(const QTreeWidgetItem* row) const {
  if (row == nullptr) {
    return nullptr;
  }
  const QString key = row->data(0, kKeyRole).toString();
  const QString kind = row->data(0, kKindRole).toString();
  const auto at = std::find_if(m_items.cbegin(), m_items.cend(), [&key, &kind](const LibraryItem& item) {
    return !key.isEmpty() && item.key() == key && item.kind == kind;
  });
  return at != m_items.cend() ? &*at : nullptr;
}

void CamLibraryPanel::refresh() {
  m_items = read ? read() : QVector<LibraryItem>();
  if (!m_opened) {
    m_opened = true;
    // The built-ins out of the way while the user has their own.
    if (hasOwnLibraryItems(m_items) ||
        std::any_of(m_items.cbegin(), m_items.cend(),
                    [](const LibraryItem& item) { return item.place == QStringLiteral("design"); })) {
      m_folded.insert(QStringLiteral("mitcad"));
    }
  }
  // One hidden out of the list is not kept either, whoever preferred it: a
  // tab's page may still have it, or the other tab hid it.
  if (const LibraryItem* item = current(); item == nullptr || (item->hidden && !m_showHidden->isChecked())) {
    m_key.clear();
    m_itemKind.clear();
  }
  rebuild();
  showCurrent();
  logGroups();
}

bool CamLibraryPanel::select(const QString& key, const QString& kind) {
  const auto at = std::find_if(m_items.cbegin(), m_items.cend(), [&key, &kind](const LibraryItem& item) {
    return item.key() == key && (kind.isEmpty() || item.kind == kind);
  });
  if (at == m_items.cend()) {
    return false;
  }
  m_key = key;
  m_itemKind = at->kind;
  rebuild();
  if (m_list->currentItem() != nullptr) {
    m_list->scrollToItem(m_list->currentItem());
  }
  qInfo().noquote() << QStringLiteral("%1 selected: %2 (%3)").arg(m_kind.log, at->name, at->place);
  showCurrent();
  return true;
}

void CamLibraryPanel::prefer(const QString& key, const QString& kind) {
  m_key = key;
  m_itemKind = kind;
}

bool CamLibraryPanel::canDuplicate(const LibraryItem& item) const {
  return m_kind.duplicates && !(elsewhere && elsewhere(item)) && !(duplicable && !duplicable(item));
}

void CamLibraryPanel::selectFirst(const QStringList& wanted) {
  for (const QString& place : wanted) {
    for (const LibraryItem& item : std::as_const(m_items)) {
      if (item.place == place && !item.hidden) {
        select(QString(item.key()), QString(item.kind));
        return;
      }
    }
  }
}

void CamLibraryPanel::rebuild() {
  m_building = true;
  m_list->clear();
  const LibraryItem* chosen = current();
  QTreeWidgetItem* selected = nullptr;
  for (const QString& place : std::as_const(places)) {
    QTreeWidgetItem* heading = librarylist::addPlace(
        m_list, place, librarylist::listedCount(m_items, place, m_search->text(), m_showHidden));
    QTreeWidgetItem* group = nullptr;
    QString groupTitle;
    for (const LibraryItem& item : std::as_const(m_items)) {
      if (item.place != place || !librarylist::listed(item, m_search->text(), m_showHidden)) {
        continue;
      }
      if (!item.group.isEmpty() && item.group != groupTitle) {
        groupTitle = item.group;
        group = librarylist::addGroup(heading, groupTitle, groupTitle,
                                      QStringLiteral("camLibrary.group.") + place + QLatin1Char('.') + groupTitle);
      }
      QTreeWidgetItem* row = librarylist::addItem(item.group.isEmpty() ? heading : group, item,
                                                  QStringLiteral("camLibrary.item.") + item.key());
      row->setData(0, kKindRole, item.kind);
      if (item.shadowed) {
        row->setToolTip(0, tr("%1: this project has one of the name, which its designs use").arg(item.name));
      }
      if (item.hidden) {
        markHiddenRow(row, m_list->palette());
      }
      if (&item == chosen) {
        selected = row;
      }
    }
  }
  librarylist::unfold(m_list, m_folded, selected, !m_search->text().trimmed().isEmpty());
  m_list->setCurrentItem(selected);
  librarylist::offerShowHidden(m_showHidden, m_items);
  m_building = false;
}

void CamLibraryPanel::choose(const QTreeWidgetItem* row) {
  const LibraryItem* item = m_building ? nullptr : itemOf(row);
  if (item == nullptr) {
    return; // a heading, or the list being filled
  }
  m_key = item->key();
  m_itemKind = item->kind;
  say(QString());
  qInfo().noquote() << QStringLiteral("%1 selected: %2 (%3)").arg(m_kind.log, item->name, item->place);
  showCurrent();
}

void CamLibraryPanel::showCurrent() {
  const LibraryItem* item = current();
  const bool any = item != nullptr;
  m_nothing->setVisible(!any);
  m_name->setVisible(any);
  m_editing->setVisible(any);
  m_page->setVisible(any);
  m_used->setVisible(false);
  m_builtIn->setVisible(any && item->readOnly);
  // A kind that has one of it a place is copied, never duplicated.
  const bool foreign = any && elsewhere && elsewhere(*item);
  m_headerDuplicate->setVisible(any && canDuplicate(*item));
  m_duplicate->setEnabled(any && canDuplicate(*item));
  m_delete->setEnabled(any && !item->readOnly && !foreign);
  showHideButton(m_hide, m_kind.hides && !foreign ? item : nullptr);
  if (!any) {
    m_name->clear();
    m_copyTo->hide();
    emit shown();
    return;
  }
  if (!m_name->hasFocus() || !m_name->isModified()) {
    m_name->setText(item->name);
    m_name->setModified(false);
  }
  // A design's holder is named by its tools: named in a library.
  const bool designs = item->place == QStringLiteral("design");
  m_name->setReadOnly(item->readOnly || foreign || !m_kind.renames || (designs && !renameItem));
  const QStringList to = targets ? targets(*item) : copyTargets(*item, m_host.design, !m_host.projectFolder.isEmpty());
  m_copyTo->setVisible(!to.isEmpty());
  QString line = item->readOnly && !canDuplicate(*item) ? tr("Built-in: read only.") : editingLine(*item);
  if (item->shadowed) {
    line += QStringLiteral(". ") + tr("This project's own of the name is the one its designs use.");
  }
  m_editing->setText(line);
  if (item->key() + line != m_loggedEditing) {
    m_loggedEditing = item->key() + line;
    qInfo().noquote() << QStringLiteral("%1 editing: %2").arg(m_kind.log, line);
  }
  emit shown();
}

QJsonObject CamLibraryPanel::command(const char* name, const LibraryItem& item) const {
  QJsonObject made{{QStringLiteral("cmd"), QString::fromLatin1(name)},
                   {QStringLiteral("kind"), camlibrary::commandKind(item)},
                   {QStringLiteral("id"), item.id},
                   {QStringLiteral("library"), item.library.isEmpty() ? QStringLiteral("design") : item.library}};
  if (!m_host.projectFolder.isEmpty()) {
    made.insert(QStringLiteral("project"), m_host.projectFolder);
  }
  return made;
}

QString CamLibraryPanel::broughtText(const QJsonObject& result) {
  QStringList names;
  for (const QJsonValue& value : result.value(QStringLiteral("brought")).toArray()) {
    names << text(value.toObject(), "name");
  }
  return names.isEmpty() ? QString() : tr("Copied with it: %1.").arg(names.join(QStringLiteral(", ")));
}

bool CamLibraryPanel::copyInto(const LibraryItem& item, const QString& place) {
  QJsonObject copy = command("cam_item_copy", item);
  copy.insert(QStringLiteral("to"), place);
  const bool beside = place == item.place;
  // One of its name there: asked, and only the one read is replaced. A
  // machine or a tool library is known by its id too.
  const bool byId = item.kind != QStringLiteral("holder") && item.kind != QStringLiteral("fixture") &&
                    item.kind != QStringLiteral("template");
  const auto same = std::find_if(m_items.cbegin(), m_items.cend(), [&](const LibraryItem& other) {
    return other.place == place && other.kind == item.kind &&
           (other.name.compare(item.name, Qt::CaseInsensitive) == 0 || (byId && other.id == item.id));
  });
  if (!beside && same != m_items.cend()) {
    if (sheetQuestion(this, tr("Copy to %1").arg(placeName(place)),
                      tr("%1 has %2 already. Replace it?").arg(placeName(place), same->name)) != QMessageBox::Yes) {
      return false;
    }
    copy.insert(QStringLiteral("replace"), true);
    if (const QString revision = text(same->row, "revision"); !revision.isEmpty()) {
      copy.insert(QStringLiteral("expected_revision"), revision);
    }
  }
  QJsonObject result;
  if (!run(copy, &result)) {
    refresh();
    return false;
  }
  const QString name = text(result, "name");
  m_key = place + QLatin1Char('/') + text(result, "id");
  m_itemKind = item.kind;
  qInfo().noquote() << QStringLiteral("%1 %2: %3")
                           .arg(m_kind.log, beside ? QStringLiteral("duplicated as") : QStringLiteral("copied to ") + place,
                                name);
  refresh();
  QStringList said{beside ? tr("Made %1.").arg(name) : tr("Copied %1 to %2.").arg(name, placeName(place))};
  if (const QString brought = broughtText(result); !brought.isEmpty()) {
    said << brought;
  }
  say(said.join(QLatin1Char(' ')));
  emit changed();
  return true;
}

void CamLibraryPanel::copyTo() {
  const LibraryItem* item = current();
  if (item == nullptr) {
    return;
  }
  const LibraryItem source = *item;
  const QStringList to = targets ? targets(source) : copyTargets(source, m_host.design, !m_host.projectFolder.isEmpty());
  const QString place = choosePlaceAmong(m_copyTo, m_kind.log + QStringLiteral(" copy_to"), to, to.value(0));
  if (place.isEmpty()) {
    return;
  }
  if (copyItem && copyItem(source, place)) {
    emit changed();
    return;
  }
  copyInto(source, place);
}

void CamLibraryPanel::duplicate() {
  const LibraryItem* item = current();
  if (item == nullptr || !canDuplicate(*item)) {
    return;
  }
  const LibraryItem source = *item;
  if (duplicateItem && duplicateItem(source)) {
    emit changed();
    return;
  }
  // A design's holder or a built-in has no place beside itself: asked.
  if (source.library.isEmpty() || source.readOnly) {
    const QString place = askWhere(source.readOnly ? m_headerDuplicate : m_duplicate, bool(copyItem));
    if (place.isEmpty()) {
      return;
    }
    if (copyItem && copyItem(source, place)) {
      emit changed();
      return;
    }
    copyInto(source, place);
    return;
  }
  copyInto(source, source.place);
}

void CamLibraryPanel::remove() {
  const LibraryItem* item = current();
  if (item == nullptr || item->readOnly || (elsewhere && elsewhere(*item))) {
    return;
  }
  const LibraryItem target = *item;
  if (deleteItem && deleteItem(target)) {
    emit changed();
    return;
  }
  if (!confirmDelete(this, target, m_kind.log, {}, QString(), camlibrary::usesOf(m_host, target))) {
    return;
  }
  QJsonObject gone = command("cam_item_delete", target);
  if (const QString revision = text(target.row, "revision"); !revision.isEmpty()) {
    gone.insert(QStringLiteral("expected_revision"), revision);
  }
  if (run(gone)) {
    qInfo().noquote() << QStringLiteral("%1 deleted: %2 (%3)").arg(m_kind.log, target.name, target.place);
    say(tr("Deleted %1 from %2.").arg(target.name, placeName(target.place)));
    emit changed();
  }
  refresh();
}

void CamLibraryPanel::rename() {
  const LibraryItem* item = current();
  const QString name = m_name->text().trimmed();
  if (item == nullptr || m_name->isReadOnly() || name.isEmpty() || name == item->name) {
    return;
  }
  const LibraryItem target = *item;
  // Not while the field still handles its signal.
  TestSync::singleShot(0, this, onceReadable(this, [this, target, name] {
    m_name->setModified(false);
    if (renameItem && renameItem(target, name)) {
      emit changed();
      return;
    }
    QJsonObject named = command("cam_item_rename", target);
    named.insert(QStringLiteral("name"), name);
    if (const QString revision = text(target.row, "revision"); !revision.isEmpty()) {
      named.insert(QStringLiteral("expected_revision"), revision);
    }
    QJsonObject result;
    if (run(named, &result)) {
      m_key = target.place + QLatin1Char('/') + text(result, "id");
      qInfo().noquote() << QStringLiteral("%1 renamed: %2 to %3").arg(m_kind.log, target.name, name);
      say(QString());
      emit changed();
    }
    refresh();
  }));
}

void CamLibraryPanel::toggleHidden() {
  const LibraryItem* item = current();
  if (item == nullptr || !canHide(*item)) {
    return;
  }
  LibraryItem target = *item;
  target.kind = camlibrary::commandKind(target); // a crib is hidden with its machine
  setItemHidden(target, !target.hidden, m_kind.log);
  refresh(); // out of the list: nothing selected
  emit changed();
}

void CamLibraryPanel::menu(const QPoint& at) {
  QTreeWidgetItem* row = m_list->itemAt(at);
  if (itemOf(row) == nullptr) {
    return; // a heading
  }
  m_list->setCurrentItem(row);
  const LibraryItem* item = current();
  if (item == nullptr || !canDuplicate(*item) || !m_kind.deletes) {
    return; // nothing of the menu's is offered for it
  }
  const LibraryItem target = *item;
  const ItemMenuChoice choice = itemContextMenu(this, target, m_list->viewport()->mapToGlobal(at));
  if (choice == ItemMenuChoice::Duplicate) {
    duplicate();
  } else if (choice == ItemMenuChoice::Hide) {
    toggleHidden();
  } else if (choice == ItemMenuChoice::Delete) {
    remove();
  }
}

void CamLibraryPanel::logGroups() {
  QStringList changedItems;
  for (const LibraryItem& item : std::as_const(m_items)) {
    if (!item.changes.isEmpty()) {
      changedItems << QStringLiteral("%1 %2").arg(item.name).arg(item.changes.changes.size());
    }
  }
  const auto joined = [](const QStringList& names, const QString& between) {
    return names.isEmpty() ? QStringLiteral("none") : names.join(between);
  };
  const QStringList lines{
      QStringLiteral("%1 groups: %2").arg(m_kind.log, librarylist::counts(m_list).join(QStringLiteral(" | "))),
      QStringLiteral("%1 folded: %2").arg(m_kind.log, joined(librarylist::foldedPlaces(m_list), QStringLiteral(" | "))),
      QStringLiteral("%1 grayed: %2").arg(m_kind.log, joined(librarylist::grayed(m_list, m_items), QStringLiteral(", "))),
      QStringLiteral("%1 changed copies: %2").arg(m_kind.log, joined(changedItems, QStringLiteral(", ")))};
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged == m_loggedGroups) {
    return;
  }
  m_loggedGroups = logged;
  for (const QString& line : lines) {
    qInfo().noquote() << line;
  }
}

} // namespace mitcad
