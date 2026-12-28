// SPDX-License-Identifier: MIT
#include "DrawingPackDialog.hpp"

#include <initializer_list>
#include <utility>

#include <QCheckBox>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QDir>
#include <QFileInfo>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QHash>
#include <QHeaderView>
#include <QIcon>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QLocale>
#include <QPushButton>
#include <QSet>
#include <QStyle>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/ModelMessages.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

constexpr int kNameColumn = 0;
constexpr int kVersionColumn = 1;
constexpr int kFirstKindColumn = 2;

constexpr int kPathRole = Qt::UserRole;        // the design's path, on each of its rows
constexpr int kRowRole = Qt::UserRole + 1;     // the survey's row
constexpr int kReadRole = Qt::UserRole + 2;    // a design's row: read
constexpr int kVersionRole = Qt::UserRole + 3; // a design's row: the version read ("" the saved file)
constexpr int kSurveyRole = Qt::UserRole + 4;  // a design's row: what it offers
constexpr int kKeyRole = Qt::UserRole + 5;     // "design", a component's or a body's uid
constexpr int kUnsavedRole = Qt::UserRole + 6; // a design's row: open with unsaved changes

// The Files list's columns.
constexpr int kFileColumn = 0;
constexpr int kFromColumn = 1;
constexpr int kStatusColumn = 2;
constexpr int kTakenColumn = 3;

int columnOf(pack::Kind kind) { return kFirstKindColumn + static_cast<int>(kind); }

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

// A kind's column header.
QString kindColumn(pack::Kind kind) {
  switch (kind) {
  case pack::Kind::Step:
    return DrawingPackDialog::tr("STEP");
  case pack::Kind::ThreeMf:
    return DrawingPackDialog::tr("3MF");
  case pack::Kind::Drawings:
    return DrawingPackDialog::tr("Drawing PDFs");
  case pack::Kind::Faces:
    return DrawingPackDialog::tr("Face DXFs");
  case pack::Kind::FlatPatterns:
    return DrawingPackDialog::tr("Flat Pattern DXFs");
  }
  return QString();
}

// One file of a kind, as the Files list says what it is.
QString kindFile(pack::Kind kind) {
  switch (kind) {
  case pack::Kind::Step:
    return DrawingPackDialog::tr("STEP");
  case pack::Kind::ThreeMf:
    return DrawingPackDialog::tr("3MF");
  case pack::Kind::Drawings:
    return DrawingPackDialog::tr("drawing PDF");
  case pack::Kind::Faces:
    return DrawingPackDialog::tr("face DXF");
  case pack::Kind::FlatPatterns:
    return DrawingPackDialog::tr("Flat Pattern DXF");
  }
  return QString();
}

QString kindTip(pack::Kind kind) {
  switch (kind) {
  case pack::Kind::Step:
    return DrawingPackDialog::tr("The bodies as a STEP file, as Export writes them");
  case pack::Kind::ThreeMf:
    return DrawingPackDialog::tr("The bodies as a 3MF file in the view's colors, as Export writes them");
  case pack::Kind::Drawings:
    return DrawingPackDialog::tr("Each drawing as a PDF file, as the drawing's Export writes it");
  case pack::Kind::Faces:
    return DrawingPackDialog::tr("Planar faces as DXF outlines: those checked under a body or picked in the design's window");
  case pack::Kind::FlatPatterns:
    return DrawingPackDialog::tr("Each sheet-metal body's Flat Pattern as a DXF file");
  }
  return QString();
}

QList<QTreeWidgetItem*> rowsOf(QTreeWidgetItem* design) {
  QList<QTreeWidgetItem*> rows{design};
  for (int i = 0; i < rows.size(); ++i) {
    for (int j = 0; j < rows.at(i)->childCount(); ++j) {
      rows << rows.at(i)->child(j);
    }
  }
  return rows;
}

} // namespace

DrawingPackDialog::DrawingPackDialog(const QString& project, const QVector<DrawingPackDesign>& designs,
                                     const QVector<pack::PickedFace>& faces, const QString& startFolder,
                                     const QString& stamp, DrawingPackHost host, QWidget* parent)
    : QDialog(parent), m_project(project), m_faces(faces), m_host(std::move(host)), m_stampText(stamp) {
  setObjectName(QStringLiteral("drawingPackDialog"));
  setWindowTitle(tr("Export Drawing Pack"));
  auto* layout = new QVBoxLayout(this);

  auto* form = new QFormLayout;
  m_folder = new QLineEdit(QDir::toNativeSeparators(startFolder));
  m_folder->setObjectName(QStringLiteral("drawingPackFolder"));
  m_folder->setToolTip(tr("The folder the pack's files are written to"));
  m_chooseFolder = new QPushButton(tr("C&hoose…"));
  m_chooseFolder->setObjectName(QStringLiteral("drawingPackChooseFolder"));
  m_chooseFolder->setToolTip(tr("Chooses the folder in the system's dialog"));
  auto* folderRow = new QHBoxLayout;
  folderRow->addWidget(m_folder, 1);
  folderRow->addWidget(m_chooseFolder);
  form->addRow(tr("&Folder:"), folderRow);
  m_prefix = new QLineEdit;
  m_prefix->setObjectName(QStringLiteral("drawingPackPrefix"));
  m_prefix->setPlaceholderText(tr("A pack number, such as DP-0042"));
  m_prefix->setToolTip(tr("Put before every file's name, with the date and time when checked"));
  form->addRow(tr("Pack &prefix:"), m_prefix);
  m_dated = new QCheckBox(tr("Add the &date and time: %1").arg(stamp));
  m_dated->setObjectName(QStringLiteral("drawingPackDated"));
  m_dated->setToolTip(tr("One date and time for the whole pack, after the prefix"));
  m_dated->setChecked(true);
  form->addRow(QString(), m_dated);
  m_schema = new QComboBox;
  m_schema->setObjectName(QStringLiteral("drawingPackSchema"));
  m_schema->addItem(tr("AP214"), QStringLiteral("ap214"));
  m_schema->addItem(tr("AP242"), QStringLiteral("ap242"));
  m_schema->setToolTip(tr("The STEP files' schema, in millimeters"));
  form->addRow(tr("&STEP schema:"), m_schema);
  m_refinement = new QComboBox;
  m_refinement->setObjectName(QStringLiteral("drawingPackRefinement"));
  m_refinement->addItem(tr("Low"), QStringLiteral("low"));
  m_refinement->addItem(tr("Medium"), QStringLiteral("medium"));
  m_refinement->addItem(tr("High"), QStringLiteral("high"));
  m_refinement->setCurrentIndex(1);
  m_refinement->setToolTip(tr("How finely the 3MF files' triangles follow the bodies"));
  form->addRow(tr("3MF &refinement:"), m_refinement);
  layout->addLayout(form);

  m_designs = new QTreeWidget;
  m_designs->setObjectName(QStringLiteral("drawingPackDesigns"));
  panel::setCompactIndentation(m_designs, panel::Indent::Tree);
  QStringList headers{tr("Design"), tr("Version")};
  for (int i = 0; i < pack::kKindCount; ++i) {
    headers << kindColumn(static_cast<pack::Kind>(i));
  }
  m_designs->setColumnCount(static_cast<int>(headers.size()));
  m_designs->setHeaderLabels(headers);
  m_designs->header()->setStretchLastSection(false);
  m_designs->header()->setSectionResizeMode(kNameColumn, QHeaderView::Stretch);
  for (int column = kVersionColumn; column < m_designs->columnCount(); ++column) {
    m_designs->header()->setSectionResizeMode(column, QHeaderView::ResizeToContents);
  }
  for (int i = 0; i < pack::kKindCount; ++i) {
    m_designs->headerItem()->setToolTip(columnOf(static_cast<pack::Kind>(i)), kindTip(static_cast<pack::Kind>(i)));
  }
  m_designs->setToolTip(tr("Check a design to read it, then what to export of it, its components and bodies"));
  m_designs->setMinimumSize(720, 240);
  for (const DrawingPackDesign& design : designs) {
    auto* item = new QTreeWidgetItem(m_designs);
    item->setText(kNameColumn, QDir::toNativeSeparators(design.path));
    item->setData(kNameColumn, kPathRole, design.path);
    item->setData(kNameColumn, kKeyRole, QStringLiteral("design"));
    item->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable | Qt::ItemIsUserCheckable);
    item->setCheckState(kNameColumn, Qt::Unchecked);
    item->setData(kNameColumn, kUnsavedRole, design.unsaved);
    if (design.unsaved) {
      item->setToolTip(kNameColumn, tr("Open with unsaved changes: its saved file is exported"));
    }
  }
  layout->addWidget(m_designs, 3);

  m_files = new QTreeWidget;
  m_files->setObjectName(QStringLiteral("drawingPackFiles"));
  panel::setCompactIndentation(m_files, panel::Indent::Flat);
  m_files->setRootIsDecorated(false);
  m_files->setColumnCount(4);
  m_files->setHeaderLabels({tr("File"), tr("From"), tr("Status"), tr("If Taken")});
  m_files->header()->setStretchLastSection(false);
  m_files->header()->setSectionResizeMode(kFileColumn, QHeaderView::Stretch);
  m_files->header()->setSectionResizeMode(kFromColumn, QHeaderView::ResizeToContents);
  m_files->header()->setSectionResizeMode(kStatusColumn, QHeaderView::ResizeToContents);
  m_files->header()->setSectionResizeMode(kTakenColumn, QHeaderView::ResizeToContents);
  m_files->setToolTip(tr("The files the pack writes, named before anything is written"));
  m_files->setMinimumHeight(140);
  layout->addWidget(m_files, 2);

  // The message line takes no room while it is empty (docs/ui-conventions.md).
  m_message = new QLabel;
  m_message->setObjectName(QStringLiteral("drawingPackMessage"));
  m_message->setWordWrap(true);
  m_message->hide();
  layout->addWidget(m_message);

  auto* buttons = new QDialogButtonBox;
  m_retry = buttons->addButton(tr("Re&try Failed"), QDialogButtonBox::ActionRole);
  m_retry->setObjectName(QStringLiteral("drawingPackRetry"));
  m_retry->setToolTip(tr("Writes the files that failed again; the written ones stay as they are"));
  m_retry->hide();
  m_export = buttons->addButton(tr("&Export"), QDialogButtonBox::ActionRole);
  m_export->setObjectName(QStringLiteral("drawingPackExport"));
  m_close = buttons->addButton(QDialogButtonBox::Close);
  m_close->setObjectName(QStringLiteral("drawingPackClose"));
  m_export->setDefault(true);
  layout->addWidget(buttons);

  connect(m_export, &QPushButton::clicked, this, [this] { exportPack(); });
  connect(m_retry, &QPushButton::clicked, this, [this] { retryFailed(); });
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  connect(m_chooseFolder, &QPushButton::clicked, this, [this] {
    if (!m_host.chooseFolder) {
      return;
    }
    const QString chosen = m_host.chooseFolder(folder());
    if (!chosen.isEmpty()) {
      m_folder->setText(QDir::toNativeSeparators(chosen));
    }
  });
  const auto changed = [this] {
    if (!m_building && !m_running) {
      rename();
      showOutputs();
      refresh();
    }
  };
  connect(m_folder, &QLineEdit::textChanged, this, changed);
  connect(m_prefix, &QLineEdit::textChanged, this, changed);
  connect(m_dated, &QCheckBox::toggled, this, changed);
  connect(m_designs, &QTreeWidget::itemChanged, this, [this](QTreeWidgetItem* item, int column) {
    if (m_building || m_running) {
      return;
    }
    if (item->parent() == nullptr && column == kNameColumn) {
      const bool included = item->checkState(kNameColumn) == Qt::Checked;
      if (included && !item->data(kNameColumn, kReadRole).toBool()) {
        readDesign(item);
      }
    }
    collectOutputs();
    rename();
    showOutputs();
    refresh();
  });

  qInfo().noquote() << QStringLiteral("Export Drawing Pack opened: %1 design(s) in %2, %3 face(s) picked")
                           .arg(designs.size())
                           .arg(logname::project(project))
                           .arg(faces.size());
  rename();
  showOutputs();
  refresh();
}

QString DrawingPackDialog::folder() const { return QDir::fromNativeSeparators(m_folder->text().trimmed()); }

QString DrawingPackDialog::prefix() const { return m_prefix->text().trimmed(); }

bool DrawingPackDialog::dated() const { return m_dated->isChecked(); }

pack::Options DrawingPackDialog::options() const {
  pack::Options options;
  options.schema = m_schema->currentData().toString();
  options.refinement = m_refinement->currentData().toString();
  return options;
}

void DrawingPackDialog::setChoices(const QString& prefix, bool dated, const pack::Options& options) {
  m_building = true;
  m_prefix->setText(prefix);
  m_dated->setChecked(dated);
  const int schema = m_schema->findData(options.schema);
  if (schema >= 0) {
    m_schema->setCurrentIndex(schema);
  }
  const int refinement = m_refinement->findData(options.refinement);
  if (refinement >= 0) {
    m_refinement->setCurrentIndex(refinement);
  }
  m_building = false;
  rename();
  showOutputs();
  refresh();
}

QTreeWidgetItem* DrawingPackDialog::designItem(const QString& path) const {
  for (int i = 0; i < m_designs->topLevelItemCount(); ++i) {
    QTreeWidgetItem* item = m_designs->topLevelItem(i);
    if (item->data(kNameColumn, kPathRole).toString() == path) {
      return item;
    }
  }
  return nullptr;
}

QVector<pack::PickedFace> DrawingPackDialog::facesOf(const QString& path) const {
  QVector<pack::PickedFace> faces;
  for (const pack::PickedFace& face : m_faces) {
    if (face.design == path) {
      faces.append(face);
    }
  }
  return faces;
}

void DrawingPackDialog::readDesign(QTreeWidgetItem* design) {
  const QString path = design->data(kNameColumn, kPathRole).toString();
  // The saved versions, once: the Version column's choice.
  auto* versions = qobject_cast<QComboBox*>(m_designs->itemWidget(design, kVersionColumn));
  if (versions == nullptr && m_host.versions) {
    const QVector<DrawingPackVersion> saved = m_host.versions(path);
    if (!saved.isEmpty()) {
      versions = new QComboBox;
      versions->setObjectName(QStringLiteral("drawingPackVersion"));
      versions->addItem(tr("Saved file"), QString());
      for (const DrawingPackVersion& version : saved) {
        versions->addItem(version.label, version.id);
      }
      versions->setToolTip(tr("The saved file, or a saved version, that the pack exports"));
      m_designs->setItemWidget(design, kVersionColumn, versions);
      connect(versions, &QComboBox::currentIndexChanged, this, [this, design] {
        if (m_ran || m_running) {
          return;
        }
        readDesign(design);
        collectOutputs();
        rename();
        showOutputs();
        refresh();
      });
    }
  }
  const QString version = versions != nullptr ? versions->currentData().toString() : QString();
  QJsonObject survey;
  QString error;
  const bool read = m_host.read && m_host.read(path, version, survey, error);
  m_building = true;
  qDeleteAll(design->takeChildren());
  for (int i = 0; i < pack::kKindCount; ++i) {
    const int column = columnOf(static_cast<pack::Kind>(i));
    design->setData(column, Qt::CheckStateRole, QVariant());
    design->setText(column, QString());
    design->setToolTip(column, QString());
  }
  design->setIcon(kNameColumn, QIcon());
  m_building = false;
  if (!read) {
    m_building = true;
    design->setData(kNameColumn, kReadRole, false);
    if (error.isEmpty()) {
      // Cancelled: the design is left out again.
      design->setCheckState(kNameColumn, Qt::Unchecked);
      qInfo().noquote() << QStringLiteral("Export Drawing Pack read %1: cancelled").arg(path);
    } else {
      design->setIcon(kNameColumn, style()->standardIcon(QStyle::SP_MessageBoxWarning));
      design->setToolTip(kNameColumn, error);
      qInfo().noquote() << QStringLiteral("Export Drawing Pack read %1: %2").arg(path, logname::text(error));
    }
    m_building = false;
    return;
  }
  fillDesign(design, survey);
  m_building = true;
  design->setData(kNameColumn, kVersionRole, version);
  m_building = false;
  qInfo().noquote() << QStringLiteral("Export Drawing Pack read %1 (%2): %3 row(s)")
                           .arg(path, version.isEmpty() ? QStringLiteral("saved file") : version)
                           .arg(survey.value(QStringLiteral("rows")).toArray().size());
}

void DrawingPackDialog::setKindCell(QTreeWidgetItem* item, const QJsonObject& row, pack::Kind kind, bool checked) {
  const int column = columnOf(kind);
  const QString path = item->data(kNameColumn, kPathRole).toString();
  QTreeWidgetItem* design = item;
  while (design->parent() != nullptr) {
    design = design->parent();
  }
  const QJsonArray rows = design->data(kNameColumn, kSurveyRole).toJsonObject().value(QStringLiteral("rows")).toArray();
  const QJsonArray items = pack::itemsOf(row, kind, rows, facesOf(path));
  if (items.isEmpty()) {
    item->setData(column, Qt::CheckStateRole, QVariant());
    item->setText(column, QStringLiteral("—"));
    const QString note = pack::noteOf(row, kind);
    QString why = note.isEmpty() ? QString() : modelMessage(note);
    if (kind == pack::Kind::Faces && note.isEmpty()) {
      why = text(row, "row") == QLatin1String("body")
                ? tr("No planar face picked in the design's window: check the faces under the body")
                : tr("No planar face picked in the design's window: check the faces under its bodies");
    }
    item->setToolTip(column, why);
    return;
  }
  item->setCheckState(column, checked ? Qt::Checked : Qt::Unchecked);
  item->setText(column, items.size() > 1 ? QString::number(items.size()) : QString());
  QStringList names;
  for (const QJsonValue& value : items) {
    const QString name = text(value.toObject(), "name");
    if (!name.isEmpty()) {
      names << name;
    }
  }
  if (text(row, "row") == QLatin1String("face")) {
    item->setToolTip(column, tr("The face's outline as a DXF file, as Export Face as DXF… writes it"));
    return;
  }
  item->setToolTip(column, names.isEmpty() ? kindTip(kind) : names.join(QStringLiteral(", ")));
}

void DrawingPackDialog::fillDesign(QTreeWidgetItem* design, const QJsonObject& survey) {
  m_building = true;
  const QString path = design->data(kNameColumn, kPathRole).toString();
  design->setData(kNameColumn, kReadRole, true);
  design->setData(kNameColumn, kSurveyRole, survey);
  QHash<QString, QTreeWidgetItem*> components;
  for (const QJsonValue& value : survey.value(QStringLiteral("rows")).toArray()) {
    const QJsonObject row = value.toObject();
    const QString which = text(row, "row");
    QTreeWidgetItem* item = design;
    if (which == QLatin1String("component")) {
      item = new QTreeWidgetItem(design);
      item->setData(kNameColumn, kKeyRole, text(row, "component"));
      components.insert(text(row, "component"), item);
    } else if (which == QLatin1String("body")) {
      item = new QTreeWidgetItem(components.value(text(row, "component"), design));
      item->setData(kNameColumn, kKeyRole, text(row, "body"));
    }
    item->setData(kNameColumn, kRowRole, row);
    item->setData(kNameColumn, kPathRole, path);
    if (item != design) {
      item->setText(kNameColumn, text(row, "name"));
      item->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable | Qt::ItemIsUserCheckable);
      const QString number = text(row, "part_number");
      if (!number.isEmpty()) {
        item->setToolTip(kNameColumn, tr("Part number %1").arg(number));
      }
    }
    // The design's own: its STEP, its drawings, its Flat Patterns and the
    // faces picked, checked to start with; the rest left to choose.
    const bool whole = item == design;
    for (int i = 0; i < pack::kKindCount; ++i) {
      const auto kind = static_cast<pack::Kind>(i);
      setKindCell(item, row, kind, whole && kind != pack::Kind::ThreeMf);
    }
    // A body's planar faces under it (mitcad#3531), the largest first, each
    // with its Face DXFs box alone, left to choose: so a design that is not
    // open in a window gives its faces too.
    for (const QJsonValue& offered : pack::offeredFaces(row)) {
      const QJsonObject faceRow = offered.toObject();
      const QJsonObject faceItem = faceRow.value(QStringLiteral("item")).toObject();
      auto* face = new QTreeWidgetItem(item);
      face->setData(kNameColumn, kKeyRole, pack::faceKey(faceItem));
      face->setData(kNameColumn, kRowRole, faceRow);
      face->setData(kNameColumn, kPathRole, path);
      //: Export Drawing Pack: a planar face under its body; %1 its number, the largest face first.
      face->setText(kNameColumn, tr("Face %1").arg(faceItem.value(QStringLiteral("index")).toInt()));
      //: Export Drawing Pack: a planar face's tooltip; %1 its area in square millimeters.
      face->setToolTip(kNameColumn, tr("A planar face of %1 mm²; the largest faces come first")
                                        .arg(QLocale().toString(faceItem.value(QStringLiteral("area")).toDouble(),
                                                                'f', 1)));
      face->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable | Qt::ItemIsUserCheckable);
      setKindCell(face, faceRow, pack::Kind::Faces, false);
    }
  }
  design->setExpanded(true);
  m_building = false;
}

void DrawingPackDialog::collectOutputs() {
  // The choices made for taken names stay with their files.
  QHash<QString, QString> chosen;
  const auto keyOf = [](const pack::Output& output) {
    return QStringLiteral("%1|%2|%3").arg(output.design, output.from, text(output.item, "stem"));
  };
  for (const pack::Output& output : std::as_const(m_outputs)) {
    if (!output.resolution.isEmpty()) {
      chosen.insert(keyOf(output), output.resolution);
    }
  }
  QVector<pack::Output> outputs;
  for (int i = 0; i < m_designs->topLevelItemCount(); ++i) {
    QTreeWidgetItem* design = m_designs->topLevelItem(i);
    if (design->checkState(kNameColumn) != Qt::Checked || !design->data(kNameColumn, kReadRole).toBool()) {
      continue;
    }
    const QString path = design->data(kNameColumn, kPathRole).toString();
    const QString version = design->data(kNameColumn, kVersionRole).toString();
    const QString file = QFileInfo(path).fileName();
    const QJsonArray rows = design->data(kNameColumn, kSurveyRole).toJsonObject().value(QStringLiteral("rows")).toArray();
    // A face checked twice (picked in the window and under its body) is
    // one file.
    QSet<QString> faces;
    for (QTreeWidgetItem* item : rowsOf(design)) {
      const QJsonObject row = item->data(kNameColumn, kRowRole).toJsonObject();
      for (int k = 0; k < pack::kKindCount; ++k) {
        const auto kind = static_cast<pack::Kind>(k);
        if (item->data(columnOf(kind), Qt::CheckStateRole).toInt() != Qt::Checked) {
          continue;
        }
        for (const QJsonValue& value : pack::itemsOf(row, kind, rows, facesOf(path))) {
          pack::Output output;
          output.design = path;
          output.version = version;
          output.item = value.toObject();
          if (kind == pack::Kind::Faces) {
            const QString face = pack::faceKey(output.item);
            if (faces.contains(face)) {
              continue;
            }
            faces.insert(face);
          }
          QString own = text(output.item, "name");
          if (output.item.contains(QStringLiteral("index"))) {
            //: Export Drawing Pack's Files list: %1 the body, %2 the number of its planar face.
            own = tr("%1, face %2").arg(own).arg(output.item.value(QStringLiteral("index")).toInt());
          }
          //: Export Drawing Pack's Files list: %1 the design file, %2 the item, %3 the kind of file.
          output.from = tr("%1: %2 (%3)").arg(file, own.isEmpty() ? text(row, "name") : own, kindFile(kind));
          output.resolution = chosen.value(keyOf(output));
          outputs.append(output);
        }
      }
    }
  }
  m_outputs = outputs;
}

void DrawingPackDialog::rename() {
  m_unresolved = 0;
  if (m_host.name && !m_outputs.isEmpty()) {
    m_unresolved = m_host.name(m_outputs, prefix(), dated() ? m_stampText : QString(), folder());
  }
}

void DrawingPackDialog::showOutputs() {
  m_building = true;
  m_files->clear();
  for (int i = 0; i < m_outputs.size(); ++i) {
    const pack::Output& output = m_outputs.at(i);
    auto* item = new QTreeWidgetItem(m_files);
    item->setText(kFileColumn, output.name);
    item->setText(kFromColumn, output.from);
    QString status;
    bool warn = false;
    switch (output.state) {
    case pack::Output::State::Waiting:
      if (output.conflict.isEmpty()) {
        status = output.write ? tr("Ready") : QString();
      } else if (output.resolution == QLatin1String("number")) {
        status = tr("Name taken: a number is added");
      } else if (output.resolution == QLatin1String("replace") && output.write) {
        status = tr("Replaces the file in the folder");
      } else if (output.resolution == QLatin1String("skip")) {
        status = tr("Name taken: skipped");
      } else {
        warn = true;
        status = output.conflict == QLatin1String("exists") ? tr("A file of this name is in the folder")
                                                            : tr("The pack has this name twice");
      }
      break;
    case pack::Output::State::Written:
      // With what was left out of it (mitcad#7196).
      warn = !output.note.isEmpty();
      status = warn ? tr("Written. %1").arg(output.note) : tr("Written");
      break;
    case pack::Output::State::Failed:
      warn = true;
      status = tr("Failed: %1").arg(modelMessage(userText(output.error)));
      break;
    case pack::Output::State::Skipped:
      status = tr("Skipped");
      break;
    }
    item->setText(kStatusColumn, status);
    item->setToolTip(kStatusColumn, status);
    if (warn) {
      item->setIcon(kStatusColumn, style()->standardIcon(QStyle::SP_MessageBoxWarning));
    }
    if (output.state == pack::Output::State::Waiting && !output.conflict.isEmpty()) {
      auto* taken = new QComboBox;
      taken->setObjectName(QStringLiteral("drawingPackTaken"));
      taken->addItem(tr("Not chosen"), QString());
      taken->addItem(tr("Add a number"), QStringLiteral("number"));
      taken->addItem(tr("Skip"), QStringLiteral("skip"));
      if (output.conflict == QLatin1String("exists")) {
        taken->addItem(tr("Replace"), QStringLiteral("replace"));
      }
      const int at = taken->findData(output.resolution);
      taken->setCurrentIndex(at >= 0 ? at : 0);
      taken->setToolTip(tr("What happens to this file, whose name is taken"));
      m_files->setItemWidget(item, kTakenColumn, taken);
      connect(taken, &QComboBox::currentIndexChanged, this,
              [this, i, taken] { resolve(i, taken->currentData().toString()); });
    }
  }
  m_building = false;
  const QString line = QStringLiteral("Export Drawing Pack files: %1")
                           .arg(m_outputs.isEmpty() ? QStringLiteral("none")
                                                    : pack::describe(m_outputs).join(QStringLiteral(" | ")));
  if (line != m_logged) {
    m_logged = line;
    qInfo().noquote() << line;
  }
}

void DrawingPackDialog::refresh() {
  int waiting = 0;
  int failed = 0;
  QStringList unsaved;
  for (const pack::Output& output : std::as_const(m_outputs)) {
    if (output.state == pack::Output::State::Waiting && output.write) {
      ++waiting;
    }
    if (output.state == pack::Output::State::Failed) {
      ++failed;
    }
  }
  for (int i = 0; i < m_designs->topLevelItemCount(); ++i) {
    const QTreeWidgetItem* design = m_designs->topLevelItem(i);
    if (design->checkState(kNameColumn) == Qt::Checked && design->data(kNameColumn, kUnsavedRole).toBool() &&
        design->data(kNameColumn, kReadRole).toBool()) {
      unsaved << QFileInfo(design->data(kNameColumn, kPathRole).toString()).fileName();
    }
  }
  QString message;
  if (m_ran) {
    message = m_runMessage;
    if (m_unresolved > 0) {
      message = tr("%n file name(s) are taken: choose what to do with them under If Taken.", nullptr, m_unresolved);
    }
  } else if (folder().isEmpty()) {
    message = tr("Choose the folder the pack is written to.");
  } else if (m_outputs.isEmpty()) {
    message = tr("Check the designs to export, then what to export of them.");
  } else if (m_unresolved > 0) {
    message = tr("%n file name(s) are taken: choose what to do with them under If Taken.", nullptr, m_unresolved);
  } else if (!unsaved.isEmpty()) {
    message = tr("Open with unsaved changes: %1. Their saved files are exported.").arg(unsaved.join(QStringLiteral(", ")));
  }
  m_message->setText(message);
  m_message->setVisible(!message.isEmpty());
  const bool ready = !m_running && !folder().isEmpty() && m_unresolved == 0 && waiting > 0;
  m_export->setEnabled(!m_ran && ready);
  m_export->setToolTip(m_ran ? tr("The pack is written; Retry Failed writes the files that failed")
                             : tr("Writes the pack's files into the folder"));
  m_retry->setVisible(m_ran);
  m_retry->setEnabled(m_ran && !m_running && m_unresolved == 0 && (failed > 0 || waiting > 0));
  // What the pack is made of is fixed once it is written.
  for (QWidget* widget : std::initializer_list<QWidget*>{m_folder, m_chooseFolder, m_prefix, m_dated, m_schema,
                                                         m_refinement, m_designs}) {
    widget->setEnabled(!m_ran && !m_running);
  }
}

void DrawingPackDialog::includeDesign(const QString& path, bool included) {
  if (QTreeWidgetItem* design = designItem(path)) {
    design->setCheckState(kNameColumn, included ? Qt::Checked : Qt::Unchecked);
  }
}

bool DrawingPackDialog::checkKind(const QString& path, const QString& row, pack::Kind kind, bool checked) {
  QTreeWidgetItem* design = designItem(path);
  if (design == nullptr) {
    return false;
  }
  for (QTreeWidgetItem* item : rowsOf(design)) {
    if (item->data(kNameColumn, kKeyRole).toString() == row &&
        item->data(columnOf(kind), Qt::CheckStateRole).isValid()) {
      item->setCheckState(columnOf(kind), checked ? Qt::Checked : Qt::Unchecked);
      return true;
    }
  }
  return false;
}

void DrawingPackDialog::resolve(int output, const QString& resolution) {
  if (output < 0 || output >= m_outputs.size() || m_running) {
    return;
  }
  m_outputs[output].resolution = resolution;
  qInfo().noquote() << QStringLiteral("Export Drawing Pack: %1 %2")
                           .arg(m_outputs.at(output).name, resolution.isEmpty() ? QStringLiteral("not chosen")
                                                                                 : resolution);
  // The list is made again after the combo box's own signal.
  QMetaObject::invokeMethod(
      this,
      [this] {
        rename();
        showOutputs();
        refresh();
      },
      Qt::QueuedConnection);
}

QString DrawingPackDialog::message() const { return m_message->text(); }

bool DrawingPackDialog::exportEnabled() const { return m_export->isEnabled(); }

void DrawingPackDialog::exportPack() {
  if (!m_export->isEnabled()) {
    return;
  }
  writeWaiting(false);
}

void DrawingPackDialog::retryFailed() {
  if (!m_retry->isEnabled()) {
    return;
  }
  writeWaiting(true);
}

void DrawingPackDialog::writeWaiting(bool failedOnly) {
  const QString target = folder();
  if (!QDir().mkpath(target)) {
    m_message->setText(tr("Could not make the folder %1.").arg(QDir::toNativeSeparators(target)));
    m_message->show();
    return;
  }
  if (failedOnly) {
    for (pack::Output& output : m_outputs) {
      if (output.state == pack::Output::State::Failed) {
        output.state = pack::Output::State::Waiting;
        output.error.clear();
      }
    }
  }
  // Named once more against the folder as it is now.
  rename();
  if (m_unresolved > 0) {
    showOutputs();
    refresh();
    return;
  }
  m_running = true;
  refresh();
  // Design by design, in the list's order, each read once.
  QStringList order;
  for (const pack::Output& output : std::as_const(m_outputs)) {
    const QString key = output.design + QLatin1Char('\n') + output.version;
    if (output.state == pack::Output::State::Waiting && !order.contains(key)) {
      order << key;
    }
  }
  bool cancelled = false;
  for (const QString& key : std::as_const(order)) {
    QVector<pack::Output*> mine;
    for (pack::Output& output : m_outputs) {
      if (output.state == pack::Output::State::Waiting &&
          output.design + QLatin1Char('\n') + output.version == key) {
        mine.append(&output);
      }
    }
    const pack::Output* first = mine.first();
    if (!m_host.write || !m_host.write(first->design, first->version, mine, target, options())) {
      cancelled = true;
      break;
    }
  }
  m_running = false;
  m_ran = true;
  int written = 0;
  int failed = 0;
  int total = 0;
  for (const pack::Output& output : std::as_const(m_outputs)) {
    if (output.state == pack::Output::State::Written) {
      ++written;
    }
    if (output.state == pack::Output::State::Failed) {
      ++failed;
    }
    if (output.state != pack::Output::State::Skipped) {
      ++total;
    }
  }
  qInfo().noquote() << QStringLiteral("Export Drawing Pack: wrote %1 of %2, %3 failed%4 into %5")
                           .arg(written)
                           .arg(total)
                           .arg(failed)
                           .arg(cancelled ? QStringLiteral(", stopped") : QString(), target);
  const QString wrote = tr("Wrote %n file(s) into the folder.", nullptr, written);
  if (cancelled) {
    m_runMessage = tr("Stopped. %1 Retry Failed writes the others.").arg(wrote);
  } else if (failed > 0) {
    //: Export Drawing Pack's message after a run: %1 the files written, %2 the files that failed.
    m_runMessage = tr("%1 %2").arg(wrote, tr("%n file(s) failed: Retry Failed writes them again.", nullptr, failed));
  } else {
    m_runMessage = wrote;
  }
  showOutputs();
  refresh();
}

} // namespace mitcad
