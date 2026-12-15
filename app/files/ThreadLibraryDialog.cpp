// SPDX-License-Identifier: MIT
// The Thread Library window (mitcad#4520; ThreadLibraryDialog.hpp).
#include "ThreadLibraryDialog.hpp"

#include <algorithm>

#include <QComboBox>
#include <QDebug>
#include <QDesktopServices>
#include <QDialogButtonBox>
#include <QDir>
#include <QDoubleSpinBox>
#include <QFileDialog>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QInputDialog>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPushButton>
#include <QSignalBlocker>
#include <QTreeWidget>
#include <QUrl>
#include <QVBoxLayout>

#include "../browser/DocumentHost.hpp"
#include "../framework/PanelTree.hpp"

namespace mitcad {

namespace {

const QString kUser = QStringLiteral("user");
const QString kProject = QStringLiteral("project");

QString placeTitle(const QString& library) {
  return library == kProject ? QObject::tr("This project") : QObject::tr("My library");
}

QString basisTitle(const QString& basis) {
  if (basis == QStringLiteral("unified")) {
    return QObject::tr("Unified");
  }
  if (basis == QStringLiteral("whitworth")) {
    return QObject::tr("Whitworth");
  }
  if (basis == QStringLiteral("trapezoidal")) {
    return QObject::tr("Trapezoidal");
  }
  return QObject::tr("ISO Metric");
}

// A stored value as the list keeps it: `0.8 in`, `36 TPI`, `0.5 mm`.
QString storedText(const QJsonObject& value) {
  if (value.contains(QStringLiteral("in"))) {
    return QObject::tr("%1 in").arg(value.value(QStringLiteral("in")).toDouble());
  }
  if (value.contains(QStringLiteral("tpi"))) {
    return QObject::tr("%1 TPI").arg(value.value(QStringLiteral("tpi")).toDouble());
  }
  return QObject::tr("%1 mm").arg(value.value(QStringLiteral("mm")).toDouble());
}

// The size's form (New Size, Edit): Based On, Designation, Major Diameter
// in mm or in, Pitch in mm, in or threads per inch.
class SizeForm : public QDialog {
public:
  SizeForm(const QString& title, const QJsonObject& size, QWidget* parent) : QDialog(parent) {
    setWindowTitle(title);
    auto* form = new QFormLayout;
    m_basis = new QComboBox(this);
    for (const QString& basis : {QStringLiteral("iso_metric"), QStringLiteral("unified"), QStringLiteral("whitworth"),
                                 QStringLiteral("trapezoidal")}) {
      m_basis->addItem(basisTitle(basis), basis);
    }
    m_basis->setToolTip(QObject::tr("The standard whose profile and classes the size takes"));
    m_designation = new QLineEdit(this);
    m_designation->setToolTip(QObject::tr("The size's name, unique within its list, such as RMS 0.8 in - 36"));
    m_major = number(this);
    m_majorUnit = units(this, {QStringLiteral("mm"), QStringLiteral("in")});
    m_pitch = number(this);
    m_pitchUnit = units(this, {QStringLiteral("mm"), QStringLiteral("in"), QStringLiteral("tpi")});
    // Named for the UI tests (mitcad#4647, tools/ui-thread-library-test.sh).
    m_basis->setObjectName(QStringLiteral("threadSizeBasis"));
    m_designation->setObjectName(QStringLiteral("threadSizeDesignation"));
    m_major->setObjectName(QStringLiteral("threadSizeMajor"));
    m_majorUnit->setObjectName(QStringLiteral("threadSizeMajorUnit"));
    m_pitch->setObjectName(QStringLiteral("threadSizePitch"));
    m_pitchUnit->setObjectName(QStringLiteral("threadSizePitchUnit"));
    form->addRow(QObject::tr("Based On"), m_basis);
    form->addRow(QObject::tr("Designation"), m_designation);
    form->addRow(QObject::tr("Major Diameter"), row(m_major, m_majorUnit));
    form->addRow(QObject::tr("Pitch"), row(m_pitch, m_pitchUnit));
    auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, this);
    connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
    auto* layout = new QVBoxLayout(this);
    layout->addLayout(form);
    layout->addWidget(buttons);
    // The size's values as stored.
    m_basis->setCurrentIndex(std::max(0, m_basis->findData(size.value(QStringLiteral("basis")).toString())));
    m_designation->setText(size.value(QStringLiteral("designation")).toString());
    load(size.value(QStringLiteral("major")).toObject(), m_major, m_majorUnit);
    load(size.value(QStringLiteral("pitch")).toObject(), m_pitch, m_pitchUnit);
  }

  // The fields as a command's `size`.
  QJsonObject size() const {
    return {{QStringLiteral("basis"), m_basis->currentData().toString()},
            {QStringLiteral("designation"), m_designation->text().trimmed()},
            {QStringLiteral("major"), QJsonObject{{m_majorUnit->currentData().toString(), m_major->value()}}},
            {QStringLiteral("pitch"), QJsonObject{{m_pitchUnit->currentData().toString(), m_pitch->value()}}}};
  }

private:
  static QDoubleSpinBox* number(QWidget* parent) {
    auto* box = new QDoubleSpinBox(parent);
    box->setDecimals(6);
    box->setRange(0.0, 100000.0);
    return box;
  }

  static QComboBox* units(QWidget* parent, const QStringList& ids) {
    auto* box = new QComboBox(parent);
    for (const QString& id : ids) {
      box->addItem(id == QStringLiteral("tpi") ? QObject::tr("threads per inch") : id, id);
    }
    return box;
  }

  static QWidget* row(QWidget* value, QWidget* unit) {
    auto* widget = new QWidget;
    auto* layout = new QHBoxLayout(widget);
    layout->setContentsMargins(0, 0, 0, 0);
    layout->addWidget(value, 1);
    layout->addWidget(unit);
    return widget;
  }

  static void load(const QJsonObject& value, QDoubleSpinBox* number, QComboBox* unit) {
    for (auto it = value.begin(); it != value.end(); ++it) {
      unit->setCurrentIndex(std::max(0, unit->findData(it.key())));
      number->setValue(it.value().toDouble());
    }
  }

  QComboBox* m_basis = nullptr;
  QLineEdit* m_designation = nullptr;
  QDoubleSpinBox* m_major = nullptr;
  QComboBox* m_majorUnit = nullptr;
  QDoubleSpinBox* m_pitch = nullptr;
  QComboBox* m_pitchUnit = nullptr;
};

constexpr int kDataRole = Qt::UserRole + 1;

} // namespace

ThreadLibraryDialog::ThreadLibraryDialog(DocumentHost& host, Query query, QWidget* parent)
    : QDialog(parent), m_host(host), m_query(std::move(query)) {
  setObjectName(QStringLiteral("threadLibrary"));
  setWindowTitle(tr("Thread Library"));
  m_tree = new QTreeWidget(this);
  panel::setCompactIndentation(m_tree, panel::Indent::Tree);
  m_tree->setObjectName(QStringLiteral("threadLibraryTree"));
  m_tree->setHeaderLabels({tr("Designation"), tr("Based On"), tr("Major Diameter"), tr("Pitch"), tr("Version"),
                           tr("Status")});
  m_tree->header()->setSectionResizeMode(QHeaderView::ResizeToContents);
  m_problems = new QLabel(this);
  m_problems->setWordWrap(true);
  m_problems->setObjectName(QStringLiteral("threadLibraryProblems"));
  m_updates = new QTreeWidget(this);
  panel::setCompactIndentation(m_updates, panel::Indent::Flat);
  m_updates->setObjectName(QStringLiteral("threadLibraryUpdates"));
  m_updates->setHeaderLabels({tr("Thread"), tr("Size"), tr("Version")});
  m_updates->setSelectionMode(QAbstractItemView::ExtendedSelection);
  m_updates->setMaximumHeight(120);

  const auto button = [this](const QString& text, const QString& tip, void (ThreadLibraryDialog::*slot)()) {
    auto* made = new QPushButton(text, this);
    made->setToolTip(tip);
    connect(made, &QPushButton::clicked, this, slot);
    return made;
  };
  auto* newList = button(tr("New List"), tr("An empty list of thread sizes in the selected place"),
                         &ThreadLibraryDialog::newList);
  m_newSize = button(tr("New Size"), tr("A thread size of your own in the selected list"),
                     &ThreadLibraryDialog::newSize);
  m_duplicate = button(tr("Duplicate"), tr("A copy of the selected size, or of a built-in size, under a new id"),
                       &ThreadLibraryDialog::duplicate);
  m_edit = button(tr("Edit"), tr("Change the selected size; a change of its values raises its version"),
                  &ThreadLibraryDialog::editSize);
  m_delete = button(tr("Delete"), tr("Delete the selected size or list; designs keep their copies"),
                    &ThreadLibraryDialog::remove);
  m_copy = button(tr("Copy to Other Place"), tr("Copy the selected size with its id and version to the other place"),
                  &ThreadLibraryDialog::copyToOtherPlace);
  m_export = button(tr("Export List…"), tr("Write the selected list as stored to a file of your choice"),
                    &ThreadLibraryDialog::exportList);
  auto* import = button(tr("Import List…"), tr("Read a list file into My library or This project"),
                        &ThreadLibraryDialog::importList);
  auto* folder = button(tr("Show Folder"), tr("Open the folder of the selected place's thread lists"),
                        &ThreadLibraryDialog::showFolder);
  auto* reread = button(tr("Refresh"), tr("Read the thread lists again, also those put in the folder by hand"),
                         &ThreadLibraryDialog::refresh);
  m_update = new QPushButton(tr("Update"), this);
  m_update->setToolTip(tr("Take the newer library size for the selected threads"));
  connect(m_update, &QPushButton::clicked, this, [this] { update(false); });
  m_updateAll = new QPushButton(tr("Update All"), this);
  m_updateAll->setToolTip(tr("Take the newer library sizes for every listed thread"));
  connect(m_updateAll, &QPushButton::clicked, this, [this] { update(true); });
  m_keep = button(tr("Keep These"), tr("Keep the selected threads' own values; this version is not offered again"),
                  &ThreadLibraryDialog::keep);

  auto* edits = new QHBoxLayout;
  for (QPushButton* each : {newList, m_newSize, m_duplicate, m_edit, m_delete, m_copy}) {
    edits->addWidget(each);
  }
  edits->addStretch(1);
  auto* files = new QHBoxLayout;
  for (QPushButton* each : {m_export, import, folder, reread}) {
    files->addWidget(each);
  }
  files->addStretch(1);
  auto* updates = new QHBoxLayout;
  for (QPushButton* each : {m_update, m_updateAll, m_keep}) {
    updates->addWidget(each);
  }
  updates->addStretch(1);
  auto* close = new QDialogButtonBox(QDialogButtonBox::Close, this);
  connect(close, &QDialogButtonBox::rejected, this, &QDialog::reject);

  auto* layout = new QVBoxLayout(this);
  layout->addWidget(m_tree, 1);
  layout->addLayout(edits);
  layout->addLayout(files);
  layout->addWidget(m_problems);
  layout->addWidget(new QLabel(tr("Newer library sizes for threads of this design"), this));
  layout->addWidget(m_updates);
  layout->addLayout(updates);
  layout->addWidget(close);
  connect(m_tree, &QTreeWidget::itemSelectionChanged, this, &ThreadLibraryDialog::updateButtons);
  connect(m_tree, &QTreeWidget::itemSelectionChanged, this, &ThreadLibraryDialog::logSelection);
  connect(m_tree, &QTreeWidget::itemDoubleClicked, this, [this] { editSize(); });
  connect(m_updates, &QTreeWidget::itemSelectionChanged, this, &ThreadLibraryDialog::updateButtons);
  resize(780, 560);
  refresh();
}

QJsonObject ThreadLibraryDialog::query(const QJsonObject& request) const {
  const QJsonValue answer = m_query ? m_query(request) : QJsonValue();
  return answer.toObject();
}

QJsonObject ThreadLibraryDialog::withProject(QJsonObject command) const {
  const QString project = m_host.projectFolder();
  if (!project.isEmpty()) {
    command.insert(QStringLiteral("project"), project);
  }
  return command;
}

bool ThreadLibraryDialog::run(const QJsonObject& command, QJsonObject* result) {
  const bool done = m_host.runModelCommand(withProject(command), result);
  qDebug().noquote() << QStringLiteral("Thread library %1: %2")
                            .arg(command.value(QStringLiteral("cmd")).toString(),
                                 done ? QStringLiteral("done") : QStringLiteral("refused"));
  refresh();
  return done;
}

void ThreadLibraryDialog::refresh() {
  m_library = query(withProject({{QStringLiteral("query"), QStringLiteral("thread_library")}}));
  const QJsonObject before = selected();
  // The row selected before is selected again and made the current one, so
  // that the keys go on from it (mitcad#4647); the selection is logged once
  // the tree is whole.
  QTreeWidgetItem* current = nullptr;
  const QSignalBlocker quiet(m_tree);
  m_tree->clear();
  for (const QJsonValue& placeValue : m_library.value(QStringLiteral("places")).toArray()) {
    const QJsonObject place = placeValue.toObject();
    const QString library = place.value(QStringLiteral("library")).toString();
    auto* placeItem = new QTreeWidgetItem(m_tree, {placeTitle(library)});
    placeItem->setData(0, kDataRole, QJsonObject{{QStringLiteral("library"), library}});
    if (!before.contains(QStringLiteral("list")) && before.value(QStringLiteral("library")).toString() == library) {
      current = placeItem;
    }
    if (place.value(QStringLiteral("folder")).isNull()) {
      placeItem->setText(5, library == kProject ? tr("The design is in no project") : tr("No folder"));
    }
    for (const QJsonValue& listValue : place.value(QStringLiteral("lists")).toArray()) {
      const QJsonObject list = listValue.toObject();
      const QString name = list.value(QStringLiteral("name")).toString();
      const QString stamp = list.value(QStringLiteral("stamp")).toString();
      auto* listItem = new QTreeWidgetItem(placeItem, {name});
      listItem->setData(0, kDataRole,
                        QJsonObject{{QStringLiteral("library"), library},
                                    {QStringLiteral("list"), name},
                                    {QStringLiteral("stamp"), stamp}});
      for (const QJsonValue& sizeValue : list.value(QStringLiteral("sizes")).toArray()) {
        const QJsonObject size = sizeValue.toObject();
        QString status;
        if (size.value(QStringLiteral("conflict")).isString()) {
          status = tr("Conflicting: correct its id or version");
        } else if (size.value(QStringLiteral("shadowed")).toBool()) {
          status = tr("Shadowed by This project's size of the same id");
        }
        auto* sizeItem = new QTreeWidgetItem(
            listItem, {size.value(QStringLiteral("designation")).toString(),
                       basisTitle(size.value(QStringLiteral("basis")).toString()),
                       storedText(size.value(QStringLiteral("major")).toObject()),
                       storedText(size.value(QStringLiteral("pitch")).toObject()),
                       QString::number(size.value(QStringLiteral("version")).toInt()), status});
        if (size.value(QStringLiteral("conflict")).isString()) {
          sizeItem->setToolTip(5, size.value(QStringLiteral("conflict")).toString());
        }
        sizeItem->setData(0, kDataRole,
                          QJsonObject{{QStringLiteral("library"), library},
                                      {QStringLiteral("list"), name},
                                      {QStringLiteral("stamp"), stamp},
                                      {QStringLiteral("id"), size.value(QStringLiteral("id")).toString()},
                                      {QStringLiteral("size"), size}});
        if (before.value(QStringLiteral("id")) == size.value(QStringLiteral("id")) &&
            before.value(QStringLiteral("library")).toString() == library) {
          current = sizeItem;
        }
      }
      if (before.value(QStringLiteral("list")).toString() == name && !before.contains(QStringLiteral("id")) &&
          before.value(QStringLiteral("library")).toString() == library) {
        current = listItem;
      }
    }
  }
  m_tree->expandAll();
  if (current != nullptr) {
    m_tree->setCurrentItem(current);
    current->setSelected(true);
  }
  // The lists that did not load, each with its file and record.
  QStringList problems;
  for (const QJsonValue& problem : m_library.value(QStringLiteral("problems")).toArray()) {
    const QJsonObject p = problem.toObject();
    problems << tr("%1: not loaded: %2").arg(placeTitle(p.value(QStringLiteral("library")).toString()),
                                             p.value(QStringLiteral("text")).toString());
  }
  m_problems->setText(problems.join(QLatin1Char('\n')));
  m_problems->setVisible(!problems.isEmpty());
  m_updates->clear();
  for (const QJsonValue& updateValue : m_library.value(QStringLiteral("updates")).toArray()) {
    const QJsonObject update = updateValue.toObject();
    const QJsonObject size = update.value(QStringLiteral("size")).toObject();
    auto* item = new QTreeWidgetItem(
        m_updates, {update.value(QStringLiteral("name")).toString(),
                    tr("%1 (%2)").arg(size.value(QStringLiteral("designation")).toString(),
                                      placeTitle(update.value(QStringLiteral("library")).toString())),
                    tr("%1 to %2").arg(update.value(QStringLiteral("from_version")).toInt())
                        .arg(size.value(QStringLiteral("version")).toInt())});
    item->setData(0, kDataRole, update.value(QStringLiteral("feature")).toString());
  }
  updateButtons();
  logTree();
  logSelection();
}

void ThreadLibraryDialog::logTree() const {
  // `Thread library: My library: Shop [M10x1 shop v2, M8x1 shop v1
  // (shadowed)] | This project: no lists`, the lists as the tree shows them;
  // a place without a folder `no folder` or `in no project`; the lists that
  // did not load and the updates offered counted at the end.
  QStringList places;
  for (const QJsonValue& placeValue : m_library.value(QStringLiteral("places")).toArray()) {
    const QJsonObject place = placeValue.toObject();
    const bool project = place.value(QStringLiteral("library")).toString() == kProject;
    QString shown;
    if (place.value(QStringLiteral("folder")).isNull()) {
      shown = project ? QStringLiteral("in no project") : QStringLiteral("no folder");
    } else {
      QStringList lists;
      for (const QJsonValue& listValue : place.value(QStringLiteral("lists")).toArray()) {
        const QJsonObject list = listValue.toObject();
        QStringList sizes;
        for (const QJsonValue& sizeValue : list.value(QStringLiteral("sizes")).toArray()) {
          const QJsonObject size = sizeValue.toObject();
          QString text = QStringLiteral("%1 v%2")
                             .arg(size.value(QStringLiteral("designation")).toString())
                             .arg(size.value(QStringLiteral("version")).toInt());
          if (size.value(QStringLiteral("conflict")).isString()) {
            text += QStringLiteral(" (conflicting)");
          } else if (size.value(QStringLiteral("shadowed")).toBool()) {
            text += QStringLiteral(" (shadowed)");
          }
          sizes << text;
        }
        lists << QStringLiteral("%1 [%2]").arg(list.value(QStringLiteral("name")).toString(),
                                               sizes.join(QStringLiteral(", ")));
      }
      shown = lists.isEmpty() ? QStringLiteral("no lists") : lists.join(QStringLiteral("; "));
    }
    places << QStringLiteral("%1: %2").arg(project ? QStringLiteral("This project") : QStringLiteral("My library"),
                                           shown);
  }
  const qsizetype problems = m_library.value(QStringLiteral("problems")).toArray().size();
  if (problems > 0) {
    places << QStringLiteral("%1 list(s) not loaded").arg(problems);
  }
  const qsizetype updates = m_library.value(QStringLiteral("updates")).toArray().size();
  if (updates > 0) {
    places << QStringLiteral("%1 update(s)").arg(updates);
  }
  qDebug().noquote() << QStringLiteral("Thread library: %1").arg(places.join(QStringLiteral(" | ")));
}

void ThreadLibraryDialog::logSelection() const {
  // `Thread library selected: My library / Shop / M10x1 shop`, or none.
  const QList<QTreeWidgetItem*> items = m_tree->selectedItems();
  QStringList path;
  for (const QTreeWidgetItem* item = items.isEmpty() ? nullptr : items.first(); item != nullptr;
       item = item->parent()) {
    path.prepend(item->text(0));
  }
  qDebug().noquote() << QStringLiteral("Thread library selected: %1")
                            .arg(path.isEmpty() ? QStringLiteral("none") : path.join(QStringLiteral(" / ")));
}

QJsonObject ThreadLibraryDialog::selected() const {
  const QList<QTreeWidgetItem*> items = m_tree != nullptr ? m_tree->selectedItems() : QList<QTreeWidgetItem*>();
  return items.isEmpty() ? QJsonObject() : items.first()->data(0, kDataRole).toJsonObject();
}

QString ThreadLibraryDialog::selectedPlace() const {
  const QString library = selected().value(QStringLiteral("library")).toString();
  return library.isEmpty() ? kUser : library;
}

void ThreadLibraryDialog::updateButtons() {
  const QJsonObject chosen = selected();
  const bool size = chosen.contains(QStringLiteral("id"));
  const bool list = chosen.contains(QStringLiteral("list"));
  m_newSize->setEnabled(list);
  m_edit->setEnabled(size);
  m_delete->setEnabled(list);
  m_copy->setEnabled(size);
  m_export->setEnabled(list);
  const bool updates = m_updates->topLevelItemCount() > 0;
  m_update->setEnabled(!m_updates->selectedItems().isEmpty());
  m_updateAll->setEnabled(updates);
  m_keep->setEnabled(!m_updates->selectedItems().isEmpty());
}

void ThreadLibraryDialog::newList() {
  bool ok = false;
  const QString name = QInputDialog::getText(this, tr("New List"), tr("Name of the list"), QLineEdit::Normal,
                                             QString(), &ok)
                           .trimmed();
  if (ok && !name.isEmpty()) {
    run({{QStringLiteral("cmd"), QStringLiteral("thread_library.new_list")},
         {QStringLiteral("library"), selectedPlace()},
         {QStringLiteral("name"), name}});
  }
}

void ThreadLibraryDialog::newSize() {
  const QJsonObject chosen = selected();
  SizeForm form(tr("New Size"),
                {{QStringLiteral("major"), QJsonObject{{QStringLiteral("mm"), 10.0}}},
                 {QStringLiteral("pitch"), QJsonObject{{QStringLiteral("mm"), 1.0}}}},
                this);
  if (form.exec() != QDialog::Accepted) {
    return;
  }
  run({{QStringLiteral("cmd"), QStringLiteral("thread_library.new_size")},
       {QStringLiteral("library"), chosen.value(QStringLiteral("library"))},
       {QStringLiteral("list"), chosen.value(QStringLiteral("list"))},
       {QStringLiteral("stamp"), chosen.value(QStringLiteral("stamp"))},
       {QStringLiteral("size"), form.size()}});
}

void ThreadLibraryDialog::duplicate() {
  const QJsonObject chosen = selected();
  QJsonObject from;
  if (chosen.contains(QStringLiteral("id"))) {
    from = {{QStringLiteral("library"), chosen.value(QStringLiteral("library"))},
            {QStringLiteral("id"), chosen.value(QStringLiteral("id"))}};
  } else {
    // A built-in size: straight, one start, of the four bases (the model
    // refuses the others in words).
    const QJsonObject sizes = query({{QStringLiteral("query"), QStringLiteral("thread_sizes")}});
    QStringList labels;
    QVector<QJsonObject> sources;
    for (const QJsonValue& standardValue : sizes.value(QStringLiteral("standards")).toArray()) {
      const QJsonObject standard = standardValue.toObject();
      const QString id = standard.value(QStringLiteral("standard")).toString();
      if (id != QStringLiteral("iso_metric") && id != QStringLiteral("unified") && id != QStringLiteral("whitworth") &&
          id != QStringLiteral("trapezoidal")) {
        continue;
      }
      for (const QJsonValue& sizeValue : standard.value(QStringLiteral("sizes")).toArray()) {
        for (const QJsonValue& designation : sizeValue.toObject().value(QStringLiteral("designations")).toArray()) {
          labels << tr("%1 (%2)").arg(designation.toString(), basisTitle(id));
          sources.append({{QStringLiteral("standard"), id}, {QStringLiteral("designation"), designation.toString()}});
        }
      }
    }
    bool ok = false;
    const QString label = QInputDialog::getItem(this, tr("Duplicate"), tr("Built-in size"), labels, 0, false, &ok);
    if (!ok || labels.indexOf(label) < 0) {
      return;
    }
    from = sources.at(labels.indexOf(label));
  }
  QString list = chosen.value(QStringLiteral("list")).toString();
  if (list.isEmpty()) {
    bool ok = false;
    list = QInputDialog::getText(this, tr("Duplicate"), tr("Into the list"), QLineEdit::Normal, tr("My Threads"), &ok)
               .trimmed();
    if (!ok || list.isEmpty()) {
      return;
    }
  }
  run({{QStringLiteral("cmd"), QStringLiteral("thread_library.duplicate_size")},
       {QStringLiteral("from"), from},
       {QStringLiteral("library"), selectedPlace()},
       {QStringLiteral("list"), list}});
}

void ThreadLibraryDialog::editSize() {
  const QJsonObject chosen = selected();
  if (!chosen.contains(QStringLiteral("id"))) {
    return;
  }
  SizeForm form(tr("Edit Size"), chosen.value(QStringLiteral("size")).toObject(), this);
  if (form.exec() != QDialog::Accepted) {
    return;
  }
  run({{QStringLiteral("cmd"), QStringLiteral("thread_library.edit_size")},
       {QStringLiteral("library"), chosen.value(QStringLiteral("library"))},
       {QStringLiteral("id"), chosen.value(QStringLiteral("id"))},
       {QStringLiteral("stamp"), chosen.value(QStringLiteral("stamp"))},
       {QStringLiteral("size"), form.size()}});
}

void ThreadLibraryDialog::remove() {
  const QJsonObject chosen = selected();
  const bool size = chosen.contains(QStringLiteral("id"));
  if (!chosen.contains(QStringLiteral("list"))) {
    return;
  }
  const QString what = size ? chosen.value(QStringLiteral("size")).toObject().value(QStringLiteral("designation")).toString()
                            : chosen.value(QStringLiteral("list")).toString();
  const QString question = size ? tr("Delete the thread size %1? Designs that use it keep their copies.").arg(what)
                                : tr("Delete the thread list %1 and its sizes? Designs that use them keep their copies.")
                                      .arg(what);
  if (QMessageBox::question(this, tr("Delete"), question) != QMessageBox::Yes) {
    return;
  }
  QJsonObject command{{QStringLiteral("library"), chosen.value(QStringLiteral("library"))},
                      {QStringLiteral("stamp"), chosen.value(QStringLiteral("stamp"))}};
  if (size) {
    command.insert(QStringLiteral("cmd"), QStringLiteral("thread_library.delete_size"));
    command.insert(QStringLiteral("id"), chosen.value(QStringLiteral("id")));
  } else {
    command.insert(QStringLiteral("cmd"), QStringLiteral("thread_library.delete_list"));
    command.insert(QStringLiteral("list"), chosen.value(QStringLiteral("list")));
  }
  run(command);
}

void ThreadLibraryDialog::copyToOtherPlace() {
  const QJsonObject chosen = selected();
  if (!chosen.contains(QStringLiteral("id"))) {
    return;
  }
  const QString from = chosen.value(QStringLiteral("library")).toString();
  run({{QStringLiteral("cmd"), QStringLiteral("thread_library.copy_size")},
       {QStringLiteral("library"), from},
       {QStringLiteral("id"), chosen.value(QStringLiteral("id"))},
       {QStringLiteral("to"), from == kUser ? kProject : kUser},
       {QStringLiteral("list"), chosen.value(QStringLiteral("list"))}});
}

void ThreadLibraryDialog::exportList() {
  const QJsonObject chosen = selected();
  if (!chosen.contains(QStringLiteral("list"))) {
    return;
  }
  const QString path = QFileDialog::getSaveFileName(this, tr("Export List"),
                                                    chosen.value(QStringLiteral("list")).toString() +
                                                        QStringLiteral(".json"),
                                                    tr("Thread lists (*.json)"));
  if (path.isEmpty()) {
    return;
  }
  run({{QStringLiteral("cmd"), QStringLiteral("thread_library.export_list")},
       {QStringLiteral("library"), chosen.value(QStringLiteral("library"))},
       {QStringLiteral("list"), chosen.value(QStringLiteral("list"))},
       {QStringLiteral("path"), path}});
}

void ThreadLibraryDialog::importList() {
  const QString path = QFileDialog::getOpenFileName(this, tr("Import List"), QString(), tr("Thread lists (*.json)"));
  if (path.isEmpty()) {
    return;
  }
  const QString place = selectedPlace();
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("thread_library.import_list")},
                      {QStringLiteral("library"), place},
                      {QStringLiteral("path"), path}};
  // The clashes first: one choice for the whole file.
  const QJsonValue planned = m_query ? m_query(withProject({{QStringLiteral("query"), QStringLiteral("thread_library_import")},
                                                            {QStringLiteral("library"), place},
                                                            {QStringLiteral("path"), path}}))
                                     : QJsonValue();
  const QJsonObject plan = planned.toObject();
  if (plan.contains(QStringLiteral("error"))) {
    qDebug().noquote() << QStringLiteral("Thread library import refused: %1")
                              .arg(plan.value(QStringLiteral("error")).toObject().value(QStringLiteral("message")).toString());
    QMessageBox::warning(this, tr("Import List"),
                         tr("Nothing was imported: %1")
                             .arg(plan.value(QStringLiteral("error")).toObject().value(QStringLiteral("message")).toString()));
    return;
  }
  const int clashes = plan.value(QStringLiteral("clashes")).toArray().size();
  if (clashes > 0) {
    qDebug().noquote() << QStringLiteral("Thread library import asked: %1 clash(es)").arg(clashes);
    QMessageBox ask(QMessageBox::Question, tr("Import List"),
                    tr("Sizes of the file have the id of a size of %1 with other values (%2 in all). Keep "
                       "the existing sizes, replace them with the file's, or keep both?")
                        .arg(placeTitle(place))
                        .arg(clashes),
                    QMessageBox::Cancel, this);
    QPushButton* keepExisting = ask.addButton(tr("Keep Existing"), QMessageBox::AcceptRole);
    QPushButton* replace = ask.addButton(tr("Replace"), QMessageBox::AcceptRole);
    QPushButton* keepBoth = ask.addButton(tr("Keep Both"), QMessageBox::AcceptRole);
    ask.exec();
    if (ask.clickedButton() == keepExisting) {
      command.insert(QStringLiteral("clashes"), QStringLiteral("keep_existing"));
    } else if (ask.clickedButton() == replace) {
      command.insert(QStringLiteral("clashes"), QStringLiteral("replace"));
    } else if (ask.clickedButton() == keepBoth) {
      command.insert(QStringLiteral("clashes"), QStringLiteral("keep_both"));
    } else {
      return;
    }
  }
  run(command);
}

void ThreadLibraryDialog::showFolder() {
  const QString place = selectedPlace();
  for (const QJsonValue& placeValue : m_library.value(QStringLiteral("places")).toArray()) {
    const QJsonObject each = placeValue.toObject();
    if (each.value(QStringLiteral("library")).toString() != place) {
      continue;
    }
    const QString folder = each.value(QStringLiteral("folder")).toString();
    if (folder.isEmpty()) {
      QMessageBox::information(this, tr("Show Folder"),
                               place == kProject ? tr("The design is in no project.")
                                                 : tr("There is no folder for My library."));
      return;
    }
    QDir().mkpath(folder);
    QDesktopServices::openUrl(QUrl::fromLocalFile(folder));
  }
}

void ThreadLibraryDialog::update(bool all) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("thread_library.update")}};
  if (!all) {
    QJsonArray features;
    for (const QTreeWidgetItem* item : m_updates->selectedItems()) {
      features.append(item->data(0, kDataRole).toString());
    }
    command.insert(QStringLiteral("features"), features);
  }
  run(command);
}

void ThreadLibraryDialog::keep() {
  QJsonArray features;
  for (const QTreeWidgetItem* item : m_updates->selectedItems()) {
    features.append(item->data(0, kDataRole).toString());
  }
  run({{QStringLiteral("cmd"), QStringLiteral("thread_library.keep")}, {QStringLiteral("features"), features}});
}

} // namespace mitcad
