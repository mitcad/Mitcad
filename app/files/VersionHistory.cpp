// SPDX-License-Identifier: MIT
#include "VersionHistory.hpp"

#include <algorithm>
#include <exception>
#include <utility>

#include <QCursor>
#include <QDialogButtonBox>
#include <QDir>
#include <QFileInfo>
#include <QFont>
#include <QFontDatabase>
#include <QHBoxLayout>
#include <QHash>
#include <QHeaderView>
#include <QJsonArray>
#include <QKeyEvent>
#include <QLabel>
#include <QMessageBox>
#include <QMouseEvent>
#include <QPixmap>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QRadioButton>
#include <QStandardPaths>
#include <QTextBlock>
#include <QTextCharFormat>
#include <QTextCursor>
#include <QTextDocument>
#include <QThread>
#include <QToolTip>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/TestSync.hpp"
#include "../platform/MacDialogs.hpp"
#include "VersionComparison.hpp"
#include "mitcad_bridge/lib.h"
#include "../mcp/LogNames.hpp"

namespace mitcad {
namespace {

// The preview's size (the longer side), as saved and as shown.
constexpr int kPreviewSize = 256;
// At most this many versions are named in one line of the log.
constexpr int kLoggedVersions = 30;

// A model message in the interface language, for the comparison's parts.
QString shownModelText(const QString& english) { return modelMessage(english); }

// A version's changes in the interface language (mitcad#3077): the model's
// summary for a person is its parts joined by ", " ("features added: 1",
// "d3 20 mm -> 25 mm"), each part a model message of its own or one of the
// diff's fixed words (VersionComparison.cpp); a part that is neither stays
// as it is.
QString shownChanges(const QString& english) { return shownVersionChanges(english, shownModelText); }

// The whole comparison in the interface language, part by part
// (mitcad#3148).
QString shownComparison(const VersionComparisonAnswer& answer) {
  return shownVersionComparison(answer.text, withCamLabels(answer.cam, shownModelText));
}

enum Column { kVersion, kRelease, kSaved, kAuthor, kDescription, kChanges, kColumns };

// A comparison's text in one line of the log.
QString oneLine(const QString& text) {
  return text.split(QLatin1Char('\n'), Qt::SkipEmptyParts).join(QStringLiteral(" | "));
}

// The versions named in the log: "v3 abc1234 <text>", the newest first.
template <typename Text> QString logged(const std::vector<FileVersion>& versions, Text text) {
  QStringList parts;
  for (const FileVersion& version : versions) {
    if (parts.size() == kLoggedVersions) {
      parts << QStringLiteral("... %1 more").arg(versions.size() - kLoggedVersions);
      break;
    }
    parts << text(version);
  }
  return parts.join(QStringLiteral(" | "));
}

} // namespace

QString FileVersion::label() const { return QStringLiteral("v%1").arg(number); }

QString FileVersion::labelWithId() const { return QStringLiteral("v%1 (%2)").arg(number).arg(shortId); }

std::vector<FileVersion> fileVersions(const QJsonObject& history) {
  const QJsonArray list = history.value(QStringLiteral("versions")).toArray();
  std::vector<FileVersion> out;
  out.reserve(static_cast<std::size_t>(list.size()));
  for (qsizetype i = 0; i < list.size(); ++i) {
    const QJsonObject entry = list[i].toObject();
    FileVersion version;
    version.number = static_cast<int>(list.size() - i);
    version.id = entry.value(QStringLiteral("id")).toString();
    version.shortId = entry.value(QStringLiteral("short_id")).toString();
    version.time = QDateTime::fromSecsSinceEpoch(entry.value(QStringLiteral("time")).toInteger()).toLocalTime();
    const QJsonObject author = entry.value(QStringLiteral("author")).toObject();
    version.authorName = author.value(QStringLiteral("name")).toString();
    version.authorEmail = author.value(QStringLiteral("email")).toString();
    version.summary = entry.value(QStringLiteral("summary")).toString();
    version.message = entry.value(QStringLiteral("message")).toString();
    version.path = entry.value(QStringLiteral("path")).toString();
    version.renamedFrom = entry.value(QStringLiteral("renamed_from")).toString();
    version.blob = entry.value(QStringLiteral("blob")).toString(); // null: deleted
    out.push_back(version);
  }
  return out;
}

std::vector<FileRelease> fileReleases(const QJsonObject& releases) {
  std::vector<FileRelease> out;
  for (const QJsonValue& value : releases.value(QStringLiteral("releases")).toArray()) {
    const QJsonObject entry = value.toObject();
    FileRelease release;
    release.id = entry.value(QStringLiteral("id")).toString();
    release.name = entry.value(QStringLiteral("name")).toString();
    release.version = entry.value(QStringLiteral("version")).toString();
    release.number = entry.value(QStringLiteral("number")).toInt();
    release.markedBy = entry.value(QStringLiteral("marked_by")).toString();
    release.marked = QDateTime::fromSecsSinceEpoch(entry.value(QStringLiteral("marked")).toInteger()).toLocalTime();
    release.current = entry.value(QStringLiteral("current")).toBool();
    out.push_back(release);
  }
  return out;
}

QString nextReleaseName(const std::vector<FileRelease>& releases) {
  qint64 highest = 0;
  for (const FileRelease& release : releases) {
    if (release.name.startsWith(QLatin1Char('R'))) {
      bool number = false;
      const qint64 n = release.name.mid(1).toLongLong(&number);
      if (number && n > highest) {
        highest = n;
      }
    }
  }
  return QStringLiteral("R%1").arg(highest + 1);
}

QString versionThumbnailPath(const QString& blob) {
  QString folder = qEnvironmentVariable("MITCAD_THUMBNAIL_DIR"); // tests
  if (folder.isEmpty()) {
    const QString data = QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation);
    if (!data.isEmpty()) {
      folder = QDir(data).filePath(QStringLiteral("thumbnails"));
    }
  }
  if (folder.isEmpty() || blob.isEmpty()) {
    return {};
  }
  return QDir(folder).filePath(QStringLiteral("%1.png").arg(blob));
}

VersionHistoryDialog::VersionHistoryDialog(QWidget* parent, const QString& file, bool modified,
                                           VersionHistoryHost host)
    : QDialog(parent), m_file(file), m_name(QFileInfo(file).fileName()), m_modified(modified),
      m_host(std::move(host)) {
  setWindowTitle(tr("Version History - %1").arg(m_name));
  auto* layout = new QVBoxLayout(this);
  m_heading = new QLabel(tr("Reading the versions of %1…").arg(m_name));
  m_heading->setWordWrap(true);
  layout->addWidget(m_heading);
  // The design's current release (mitcad#3548), once its releases are read.
  m_currentRelease = new QLabel;
  m_currentRelease->setObjectName(QStringLiteral("versionHistoryCurrentRelease"));
  m_currentRelease->setWordWrap(true);
  m_currentRelease->setVisible(false);
  layout->addWidget(m_currentRelease);

  m_list = new QTreeWidget;
  panel::setCompactIndentation(m_list, panel::Indent::Flat);
  m_list->setColumnCount(kColumns);
  m_list->setHeaderLabels(
      {tr("Version"), tr("Release"), tr("Saved"), tr("Author"), tr("Description"), tr("Changes")});
  m_list->setRootIsDecorated(false);
  m_list->setUniformRowHeights(true);
  m_list->setAllColumnsShowFocus(true);
  m_list->setSelectionMode(QAbstractItemView::SingleSelection);
  m_list->header()->setStretchLastSection(true);
  layout->addWidget(m_list, 3);

  auto* middle = new QHBoxLayout;
  m_details = new QPlainTextEdit;
  m_details->setReadOnly(true);
  middle->addWidget(m_details, 1);
  m_preview = new QLabel(tr("No preview"));
  m_preview->setFixedSize(kPreviewSize, kPreviewSize);
  m_preview->setAlignment(Qt::AlignCenter);
  m_preview->setFrameShape(QFrame::StyledPanel);
  mac::stylePreview(m_preview);
  m_preview->setToolTip(tr("The view as it was when this version was saved on this computer"));
  middle->addWidget(m_preview);
  layout->addLayout(middle, 2);

  auto* compareRow = new QHBoxLayout;
  compareRow->addWidget(new QLabel(tr("Compare with:")));
  m_withBefore = new QRadioButton(tr("the &previous version"));
  m_withOpen = new QRadioButton(modified ? tr("the open &design (with its unsaved changes)") : tr("the open &design"));
  m_withBefore->setChecked(true);
  compareRow->addWidget(m_withBefore);
  compareRow->addWidget(m_withOpen);
  compareRow->addStretch(1);
  m_geometry = new QPushButton(tr("Compare &Geometry"));
  m_geometry->setToolTip(tr("Computes both designs and compares their bodies' volumes and areas"));
  compareRow->addWidget(m_geometry);
  layout->addLayout(compareRow);

  m_comparison = new QPlainTextEdit;
  m_comparison->setObjectName(QStringLiteral("versionHistoryComparison"));
  m_comparison->setReadOnly(true);
  m_comparison->setLineWrapMode(QPlainTextEdit::NoWrap);
  m_comparison->setFont(QFontDatabase::systemFont(QFontDatabase::FixedFont));
  // A click on a setup or an operation of the comparison, or Enter on its
  // line, selects its row in the Browser (mitcad#7223).
  m_comparison->setTextInteractionFlags(Qt::TextSelectableByMouse | Qt::TextSelectableByKeyboard);
  m_comparison->installEventFilter(this);
  m_comparison->viewport()->installEventFilter(this);
  m_comparison->viewport()->setMouseTracking(true);
  layout->addWidget(m_comparison, 3);

  auto* buttons = new QDialogButtonBox;
  m_open = new QPushButton(tr("&Open"));
  m_open->setToolTip(tr("Opens this version as a new, untitled design; the file stays as it is"));
  m_restore = new QPushButton(tr("&Restore…"));
  m_restore->setToolTip(tr("Makes this version the latest by recording it as a new version"));
  m_copy = new QPushButton(tr("Save &Copy As…"));
  m_copy->setToolTip(tr("Saves this version as a file of its own"));
  // mitcad#3548.
  m_markRelease = new QPushButton(tr("&Mark as Release…"));
  m_markRelease->setObjectName(QStringLiteral("versionHistoryMarkRelease"));
  m_markRelease->setToolTip(tr("Marks this version as the design's current release; the file stays as it is"));
  auto* close = new QPushButton(tr("Close"));
  for (QPushButton* button : {m_geometry, m_open, m_restore, m_copy, m_markRelease, close}) {
    button->setAutoDefault(false); // Enter in the list opens nothing
  }
  buttons->addButton(m_open, QDialogButtonBox::ActionRole);
  buttons->addButton(m_restore, QDialogButtonBox::ActionRole);
  buttons->addButton(m_copy, QDialogButtonBox::ActionRole);
  buttons->addButton(m_markRelease, QDialogButtonBox::ActionRole);
  buttons->addButton(close, QDialogButtonBox::RejectRole);
  layout->addWidget(buttons);
  mac::styleDialogButtons(buttons, close);
  mac::styleListTree(m_list);
  mac::styleDialog(this);

  connect(m_list, &QTreeWidget::currentItemChanged, this, &VersionHistoryDialog::selected);
  connect(m_withBefore, &QRadioButton::toggled, this, [this](bool on) {
    if (on) {
      selected();
    }
  });
  connect(m_withOpen, &QRadioButton::toggled, this, [this](bool on) {
    if (on) {
      selected();
    }
  });
  connect(m_geometry, &QPushButton::clicked, this, &VersionHistoryDialog::compareGeometry);
  connect(m_open, &QPushButton::clicked, this, [this] { finish(Choice::Open); });
  connect(m_restore, &QPushButton::clicked, this, [this] { finish(Choice::Restore); });
  connect(m_copy, &QPushButton::clicked, this, [this] {
    if (const FileVersion* version = current(); version != nullptr && m_host.saveCopy) {
      qInfo().noquote() << QStringLiteral("Version History save copy %1").arg(version->labelWithId());
      m_host.saveCopy(this, *version);
    }
  });
  connect(m_markRelease, &QPushButton::clicked, this, &VersionHistoryDialog::markRelease);
  connect(close, &QPushButton::clicked, this, &QDialog::reject);
  selected(); // nothing yet: the buttons off
  resize(980, 760);
  m_list->setFocus();
  qInfo().noquote() << QStringLiteral("Version History dialog: %1, reading its versions").arg(logname::file(m_name));

  // The history on a thread of its own, with a project of its own (a
  // project is used by one thread): the list, then what each version
  // changed, which reads every version.
  const QByteArray path = file.toUtf8();
  m_loader = QThread::create([this, path] {
    try {
      const rust::Box<Project> project = open_project(rustStr(path));
      const auto history = [&](bool summaries) {
        const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("history")},
                                  {QStringLiteral("path"), QString::fromUtf8(path)},
                                  {QStringLiteral("summaries"), summaries}};
        return parseObject(project->command(rustStr(compactJson(command))));
      };
      const QJsonObject list = history(false);
      QMetaObject::invokeMethod(this, [this, list] { showVersions(list); }, Qt::QueuedConnection);
      if (QThread::currentThread()->isInterruptionRequested()) {
        return;
      }
      // Its releases (mitcad#3548): a failure leaves them unknown, the
      // versions as they are.
      try {
        const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("releases")},
                                  {QStringLiteral("path"), QString::fromUtf8(path)}};
        const QJsonObject releases = parseObject(project->command(rustStr(compactJson(command))));
        QMetaObject::invokeMethod(this, [this, releases] { showReleases(releases); }, Qt::QueuedConnection);
      } catch (const std::exception& e) {
        qWarning().noquote() << QStringLiteral("Version History releases not read: %1")
                                    .arg(logname::text(errorText(e)));
      }
      if (QThread::currentThread()->isInterruptionRequested()) {
        return;
      }
      const QJsonObject changes = history(true);
      QMetaObject::invokeMethod(this, [this, changes] { showChanges(changes); }, Qt::QueuedConnection);
    } catch (const std::exception& e) {
      const QString error = errorText(e);
      QMetaObject::invokeMethod(this, [this, error] { showLoadError(error); }, Qt::QueuedConnection);
    }
  });
  m_loader->start();
}

VersionHistoryDialog::~VersionHistoryDialog() {
  // What it posts after this is dropped with the dialog.
  m_loader->requestInterruption();
  m_loader->wait();
  delete m_loader;
}

void VersionHistoryDialog::showVersions(const QJsonObject& history) {
  m_versions = fileVersions(history);
  m_changes.assign(m_versions.size(), QString());
  const QSignalBlocker blocker(m_list);
  m_list->clear();
  for (const FileVersion& version : m_versions) {
    auto* item = new QTreeWidgetItem(m_list);
    item->setText(kVersion, version.number == versionCount() ? tr("%1 (latest)").arg(version.label())
                                                              : version.label());
    item->setToolTip(kVersion, version.id);
    item->setText(kSaved, version.time.toString(QStringLiteral("yyyy-MM-dd HH:mm")));
    item->setText(kAuthor, version.authorName);
    item->setToolTip(kAuthor, QStringLiteral("%1 <%2>").arg(version.authorName, version.authorEmail));
    QString description = version.summary;
    if (version.deleted()) {
      description += tr(" (deleted)");
    } else if (!version.renamedFrom.isEmpty()) {
      description += tr(" (renamed from %1)").arg(version.renamedFrom);
    }
    item->setText(kDescription, description);
    item->setToolTip(kDescription, version.message);
    item->setText(kChanges, tr("…"));
  }
  for (int column = 0; column < kChanges; ++column) {
    m_list->resizeColumnToContents(column);
  }
  m_list->setColumnWidth(kDescription, std::min(m_list->columnWidth(kDescription), 360));
  const QString root = QFileInfo(m_file).absolutePath();
  if (m_versions.empty()) {
    m_heading->setText(tr("%1 has no version yet: Save records the first.").arg(m_name));
  } else {
    m_heading->setText(tr("%1 has %n version(s), the newest first. Open shows one as a new design, Restore makes "
                          "one the latest version again; the history is never rewritten.",
                          nullptr, versionCount())
                           .arg(m_name));
  }
  m_heading->setToolTip(QDir::toNativeSeparators(root));
  qInfo().noquote() << QStringLiteral("Version History: %1 versions of %2: %3")
                           .arg(versionCount())
                           .arg(logname::file(m_name),
                                logged(m_versions, [](const FileVersion& version) {
                                  QString text = QStringLiteral("%1 %2 %3").arg(version.label(), version.shortId,
                                                                                version.summary);
                                  if (version.deleted()) {
                                    text += QStringLiteral(" (deleted)");
                                  } else if (!version.renamedFrom.isEmpty()) {
                                    text += QStringLiteral(" (renamed from %1)").arg(version.renamedFrom);
                                  }
                                  return text;
                                }));
  if (m_list->topLevelItemCount() > 0) {
    m_list->setCurrentItem(m_list->topLevelItem(0));
  }
  selected();
}

void VersionHistoryDialog::showChanges(const QJsonObject& history) {
  // By id: the list is the one shown, unless a version came meanwhile.
  QHash<QString, QJsonObject> byId;
  for (const QJsonValue& entry : history.value(QStringLiteral("versions")).toArray()) {
    byId.insert(entry.toObject().value(QStringLiteral("id")).toString(), entry.toObject());
  }
  for (std::size_t row = 0; row < m_versions.size(); ++row) {
    const FileVersion& version = m_versions[row];
    const QJsonObject entry = byId.value(version.id);
    QString text;
    if (version.deleted()) {
      text = tr("deleted");
    } else if (entry.isEmpty()) {
      text = tr("not in the history any more");
    } else if (entry.value(QStringLiteral("changes")).isString()) {
      text = shownChanges(entry.value(QStringLiteral("changes")).toString());
    } else if (entry.contains(QStringLiteral("changes_error"))) {
      text = tr("cannot compare: %1").arg(entry.value(QStringLiteral("changes_error")).toString());
    } else if (row + 1 == m_versions.size()) {
      text = tr("first version");
    } else {
      text = tr("added again");
    }
    m_changes[row] = text;
    if (QTreeWidgetItem* item = m_list->topLevelItem(static_cast<int>(row))) {
      item->setText(kChanges, text);
      item->setToolTip(kChanges, text);
    }
  }
  std::size_t row = 0;
  qInfo().noquote() << QStringLiteral("Version History changes: %1").arg(logged(m_versions, [&](const FileVersion& v) {
    return QStringLiteral("%1 %2").arg(v.label(), m_changes[row++]);
  }));
}

void VersionHistoryDialog::showLoadError(const QString& error) {
  m_heading->setText(tr("Could not read the versions of %1: %2").arg(m_name, error));
  qWarning().noquote() << QStringLiteral("Version History failed: %1").arg(logname::text(error));
}

const FileVersion* VersionHistoryDialog::current() const {
  const int row = m_list->indexOfTopLevelItem(m_list->currentItem());
  if (row < 0 || static_cast<std::size_t>(row) >= m_versions.size()) {
    return nullptr;
  }
  return &m_versions[static_cast<std::size_t>(row)];
}

const FileVersion* VersionHistoryDialog::before(const FileVersion& version) const {
  // Newest first: the one before is the next row.
  const auto row = static_cast<std::size_t>(versionCount() - version.number) + 1;
  return row < m_versions.size() ? &m_versions[row] : nullptr;
}

void VersionHistoryDialog::selected() {
  const FileVersion* version = current();
  const bool there = version != nullptr && !version->deleted();
  m_open->setEnabled(there);
  m_copy->setEnabled(there);
  // The latest version is the file's content already.
  m_restore->setEnabled(there && version->number != versionCount());
  // Mark as Release (mitcad#3548): once the releases are read; not for
  // the current release itself.
  const FileRelease* release = version != nullptr ? releaseOf(*version) : nullptr;
  m_markRelease->setEnabled(there && m_releasesRead && m_host.markRelease &&
                            (release == nullptr || !release->current));
  m_markRelease->setToolTip(release != nullptr && release->current
                                ? tr("This version is the design's current release")
                            : release != nullptr
                                ? tr("Makes this version's release the design's current release again")
                                : tr("Marks this version as the design's current release; the file stays as it is"));
  const FileVersion* older = there ? before(*version) : nullptr;
  m_geometry->setEnabled(there && (m_withOpen->isChecked() || (older != nullptr && !older->deleted())));
  if (version == nullptr) {
    m_details->clear();
    m_comparison->clear();
    m_preview->setPixmap(QPixmap());
    m_preview->setText(tr("No preview"));
    return;
  }
  QString details = tr("%1 of %2, %3").arg(version->label(), version->path, version->id) + QLatin1Char('\n');
  details += tr("Saved %1 by %2 <%3>")
                 .arg(version->time.toString(QStringLiteral("yyyy-MM-dd HH:mm:ss")), version->authorName,
                      version->authorEmail) +
             QLatin1Char('\n');
  if (!version->renamedFrom.isEmpty()) {
    details += tr("Renamed from %1").arg(version->renamedFrom) + QLatin1Char('\n');
  }
  if (version->deleted()) {
    details += tr("This version deleted the file.") + QLatin1Char('\n');
  }
  if (release != nullptr) {
    const QString when = release->marked.toString(QStringLiteral("yyyy-MM-dd HH:mm"));
    details += (release->current ? tr("Release %1, the current release, marked %2 by %3")
                                 : tr("Release %1, marked %2 by %3"))
                   .arg(release->name, when, release->markedBy) +
               QLatin1Char('\n');
  }
  details += QLatin1Char('\n') + version->message;
  m_details->setPlainText(details);
  const QPixmap preview(versionThumbnailPath(version->blob));
  if (preview.isNull()) {
    m_preview->setPixmap(QPixmap());
    m_preview->setText(version->deleted() ? QString() : tr("No preview"));
  } else {
    m_preview->setPixmap(preview.scaled(m_preview->contentsRect().size(), Qt::KeepAspectRatio,
                                        Qt::SmoothTransformation));
  }
  qInfo().noquote() << QStringLiteral("Version History selected %1: %2")
                           .arg(version->labelWithId(),
                                preview.isNull() ? QStringLiteral("no preview") : QStringLiteral("preview"));
  compare();
}

void VersionHistoryDialog::showComparison(const QString& heading, const QString& text, const QJsonObject& cam) {
  const QString shown = heading.isEmpty() ? text : heading + QLatin1Char('\n') + text;
  m_comparison->setPlainText(shown);
  m_camLines = camComparisonLines(shown, cam);
  // Their names as links are drawn.
  QTextCharFormat link;
  link.setForeground(palette().brush(QPalette::Link));
  link.setFontUnderline(true);
  for (const CamComparisonLine& line : std::as_const(m_camLines)) {
    const QTextBlock block = m_comparison->document()->findBlockByNumber(line.line);
    const qsizetype at = block.text().indexOf(line.name);
    if (at < 0) {
      continue;
    }
    QTextCursor cursor(block);
    cursor.setPosition(block.position() + static_cast<int>(at));
    cursor.setPosition(cursor.position() + static_cast<int>(line.name.size()), QTextCursor::KeepAnchor);
    cursor.mergeCharFormat(link);
  }
  if (!m_camLines.isEmpty() && uiPlacesLogged()) {
    TestSync::singleShot(0, this, [this] { logCamLines(); });
  }
}

void VersionHistoryDialog::logCamLines() const {
  if (!isVisible() || parentWidget() == nullptr) {
    return;
  }
  // In the main window's coordinates, as the other logged places.
  const QPoint origin = parentWidget()->window()->mapToGlobal(QPoint(0, 0));
  for (const CamComparisonLine& line : m_camLines) {
    const QTextBlock block = m_comparison->document()->findBlockByNumber(line.line);
    const qsizetype at = block.text().indexOf(line.name);
    if (at < 0) {
      continue;
    }
    QTextCursor cursor(block);
    cursor.setPosition(block.position() + static_cast<int>(at + line.name.size() / 2));
    const QPoint middle = m_comparison->cursorRect(cursor).center();
    if (!m_comparison->viewport()->rect().contains(middle)) {
      continue;
    }
    const QPoint place = m_comparison->viewport()->mapToGlobal(middle) - origin;
    qDebug().noquote() << QStringLiteral("Version History line %1 at %2,%3").arg(line.name).arg(place.x()).arg(place.y());
  }
}

const CamComparisonLine* VersionHistoryDialog::camLineAt(const QPoint& position) const {
  const QTextCursor cursor = m_comparison->cursorForPosition(position);
  // Not beside the text: the cursor is then at the nearest line's end.
  const QRect row = m_comparison->cursorRect(cursor);
  if (position.y() < row.top() || position.y() > row.bottom() ||
      (cursor.atBlockEnd() && position.x() > row.right() + row.height())) {
    return nullptr;
  }
  const auto found = std::find_if(m_camLines.cbegin(), m_camLines.cend(), [&cursor](const CamComparisonLine& line) {
    return line.line == cursor.blockNumber();
  });
  return found == m_camLines.cend() ? nullptr : &*found;
}

void VersionHistoryDialog::selectCamLine(const CamComparisonLine& line) {
  const bool selected = m_host.selectCam && m_host.selectCam(line.target);
  qInfo().noquote() << QStringLiteral("Version History selects %1: %2")
                           .arg(line.name, selected ? QStringLiteral("in the Browser")
                                                    : QStringLiteral("not in the open design"));
  if (!selected) {
    QToolTip::showText(QCursor::pos(), tr("%1 is not in the open design.").arg(line.name), m_comparison);
  }
}

bool VersionHistoryDialog::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_comparison->viewport()) {
    if (event->type() == QEvent::MouseMove) {
      const auto* mouse = static_cast<QMouseEvent*>(event);
      const bool over = mouse->buttons() == Qt::NoButton && camLineAt(mouse->position().toPoint()) != nullptr;
      m_comparison->viewport()->setCursor(over ? Qt::PointingHandCursor : Qt::IBeamCursor);
    } else if (event->type() == QEvent::MouseButtonRelease) {
      // Not the end of a selection of the text.
      const auto* mouse = static_cast<QMouseEvent*>(event);
      const CamComparisonLine* line = mouse->button() == Qt::LeftButton && !m_comparison->textCursor().hasSelection()
                                          ? camLineAt(mouse->position().toPoint())
                                          : nullptr;
      if (line != nullptr) {
        selectCamLine(*line);
      }
    }
  } else if (watched == m_comparison && event->type() == QEvent::KeyPress) {
    const auto* key = static_cast<QKeyEvent*>(event);
    if (key->key() == Qt::Key_Return || key->key() == Qt::Key_Enter) {
      const int block = m_comparison->textCursor().blockNumber();
      for (const CamComparisonLine& line : std::as_const(m_camLines)) {
        if (line.line == block) {
          selectCamLine(line);
          return true;
        }
      }
    }
  }
  return QDialog::eventFilter(watched, event);
}

void VersionHistoryDialog::compare() {
  const FileVersion* version = current();
  if (version == nullptr) {
    return;
  }
  if (version->deleted()) {
    showComparison(QString(), tr("%1 deleted %2: there is no design to compare.").arg(version->label(), m_name));
    return;
  }
  QString heading;
  QString text;
  QString with;
  VersionComparisonAnswer compared;
  if (m_withOpen->isChecked()) {
    with = QStringLiteral("the open design");
    heading = m_modified ? tr("Changes from %1 to the open design (with its unsaved changes):").arg(version->labelWithId())
                         : tr("Changes from %1 to the open design:").arg(version->labelWithId());
    // The model's text for a person, in the interface language part by
    // part (mitcad#3148); an error of the application's stays its own.
    compared = m_host.compareWithOpen ? m_host.compareWithOpen(*version) : VersionComparisonAnswer();
    text = shownComparison(compared);
  } else {
    const FileVersion* older = before(*version);
    if (older == nullptr || older->deleted()) {
      showComparison(QString(), older == nullptr ? tr("%1 is the first version of %2.").arg(version->label(), m_name)
                                                 : tr("%1 added %2 again.").arg(version->label(), m_name));
      qInfo().noquote() << QStringLiteral("Version History compare %1: nothing before it").arg(version->label());
      return;
    }
    with = older->label();
    heading = tr("Changes from %1 to %2:").arg(older->labelWithId(), version->labelWithId());
    // Nothing computed: the two versions' design files, read from their
    // commits (P12c, the version history's diff command).
    try {
      const QByteArray path = m_file.toUtf8();
      const rust::Box<Project> project = open_project(rustStr(path));
      const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("diff")},
                                {QStringLiteral("path"), m_file},
                                {QStringLiteral("from"), older->id},
                                {QStringLiteral("to"), version->id}};
      // For a person (mitcad#1741): names, no internal ids; `text` is the
      // agents'.
      const QJsonObject answer = parseObject(project->command(rustStr(compactJson(command))));
      compared.text =
          answer.value(QStringLiteral("plain_text")).toString(answer.value(QStringLiteral("text")).toString());
      compared.cam = answer.value(QStringLiteral("cam")).toObject();
      // In the interface language, part by part (mitcad#3148).
      text = shownComparison(compared);
    } catch (const std::exception& e) {
      text = tr("Could not compare them: %1").arg(errorText(e));
    }
  }
  showComparison(heading, text, compared.cam);
  qInfo().noquote() << QStringLiteral("Version History compare %1 with %2: %3")
                           .arg(version->label(), with, logname::text(oneLine(heading + QLatin1Char('\n') + text)));
}

void VersionHistoryDialog::compareGeometry() {
  const FileVersion* version = current();
  if (version == nullptr || version->deleted() || !m_host.compareGeometry) {
    return;
  }
  const bool withOpen = m_withOpen->isChecked();
  const FileVersion* older = withOpen ? nullptr : before(*version);
  if (!withOpen && older == nullptr) {
    return;
  }
  const QString with = withOpen ? QStringLiteral("the open design") : older->label();
  const QString heading =
      withOpen ? tr("Changes from %1 to the open design, with the geometry:").arg(version->labelWithId())
               : tr("Changes from %1 to %2, with the geometry:").arg(older->labelWithId(), version->labelWithId());
  qInfo().noquote() << QStringLiteral("Version History geometry %1 with %2: computing").arg(version->label(), with);
  std::optional<QString> text;
  QJsonObject cam;
  try {
    if (const std::optional<VersionComparisonAnswer> compared = m_host.compareGeometry(older, *version)) {
      // In the interface language, part by part (mitcad#3148).
      text = shownComparison(*compared);
      cam = compared->cam;
    }
  } catch (const std::exception& e) {
    text = tr("Could not compare the geometry: %1").arg(errorText(e));
  }
  if (!text) {
    qInfo().noquote() << QStringLiteral("Version History geometry %1 with %2: cancelled").arg(version->label(), with);
    return;
  }
  showComparison(heading, *text, cam);
  qInfo().noquote() << QStringLiteral("Version History geometry %1 with %2: %3")
                           .arg(version->label(), with, logname::text(oneLine(*text)));
}

const FileRelease* VersionHistoryDialog::releaseOf(const FileVersion& version) const {
  // The last that marks it: the one that became current last.
  const FileRelease* found = nullptr;
  for (const FileRelease& release : m_releases) {
    if (release.version == version.id) {
      found = &release;
    }
  }
  return found;
}

void VersionHistoryDialog::showReleases(const QJsonObject& releases) {
  m_releases = fileReleases(releases);
  m_releasesRead = true;
  const FileRelease* current = nullptr;
  for (std::size_t row = 0; row < m_versions.size(); ++row) {
    QTreeWidgetItem* item = m_list->topLevelItem(static_cast<int>(row));
    if (item == nullptr) {
      continue;
    }
    const FileRelease* release = releaseOf(m_versions[row]);
    QFont font = item->font(kRelease);
    font.setBold(release != nullptr && release->current);
    item->setFont(kRelease, font);
    if (release == nullptr) {
      item->setText(kRelease, QString());
      item->setToolTip(kRelease, QString());
      continue;
    }
    item->setText(kRelease, release->current ? tr("%1 (current)").arg(release->name) : release->name);
    item->setToolTip(kRelease, release->current ? tr("The design's current release") : tr("An earlier release"));
    if (release->current) {
      current = release;
    }
  }
  m_list->resizeColumnToContents(kRelease);
  if (current != nullptr) {
    m_currentRelease->setText(tr("Current release: %1, version v%2. Open shows it as a new design.")
                                  .arg(current->name, QString::number(current->number)));
  } else if (!m_releases.empty()) {
    m_currentRelease->setText(tr("The current release is not among these versions."));
  } else {
    m_currentRelease->setText(tr("No release yet: Mark as Release marks the selected version as one."));
  }
  m_currentRelease->setVisible(!m_versions.empty());
  QStringList logged;
  for (const FileRelease& release : m_releases) {
    logged << QStringLiteral("%1 v%2 %3%4")
                  .arg(release.name, QString::number(release.number), release.version.left(7),
                       release.current ? QStringLiteral(" (current)") : QString());
  }
  qInfo().noquote() << QStringLiteral("Version History releases of %1: %2")
                           .arg(logname::file(m_name),
                                logged.isEmpty() ? QStringLiteral("none") : logged.join(QStringLiteral(" | ")));
  selected();
}

void VersionHistoryDialog::readReleases() {
  try {
    const rust::Box<Project> project = open_project(rustStr(m_file.toUtf8()));
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("releases")}, {QStringLiteral("path"), m_file}};
    showReleases(parseObject(project->command(rustStr(compactJson(command)))));
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Version History releases not read: %1").arg(logname::text(errorText(e)));
  }
}

void VersionHistoryDialog::markRelease() {
  const FileVersion* version = current();
  if (version == nullptr || version->deleted() || !m_host.markRelease) {
    return;
  }
  const FileVersion chosen = *version;
  const FileRelease* release = releaseOf(chosen);
  if (release != nullptr && release->current) {
    return;
  }
  QString name;
  if (release != nullptr) {
    // Its own release made current again, under its own name.
    qInfo().noquote() << QStringLiteral("Version History make current %1 (%2)").arg(release->name, chosen.labelWithId());
    if (sheetQuestion(this, tr("Mark as Release"),
                      tr("Make release %1 (%2) the current release of %3 again?")
                          .arg(release->name, chosen.label(), m_name)) != QMessageBox::Yes) {
      qInfo().noquote() << QStringLiteral("Version History mark release cancelled");
      return;
    }
    name = release->name;
  } else {
    qInfo().noquote() << QStringLiteral("Version History mark release dialog: %1, %2 offered")
                             .arg(chosen.labelWithId(), nextReleaseName(m_releases));
    bool accepted = false;
    name = dialogText(this, tr("Mark as Release"),
                      tr("The name of the release of %1 of %2; drawings with the {release} field show it:")
                          .arg(chosen.label(), m_name),
                      nextReleaseName(m_releases), &accepted)
               .trimmed();
    if (!accepted) {
      qInfo().noquote() << QStringLiteral("Version History mark release cancelled");
      return;
    }
  }
  const VersionReleaseResult result = m_host.markRelease(chosen, name);
  if (!result.marked) {
    if (!result.message.isEmpty()) {
      sheetWarning(this, tr("Mark as Release"), result.message);
    }
    return;
  }
  qInfo().noquote() << QStringLiteral("Version History marked: %1").arg(logname::text(result.message));
  readReleases();
  // The version marked stays selected.
  for (std::size_t row = 0; row < m_versions.size(); ++row) {
    if (m_versions[row].id == chosen.id) {
      m_list->setCurrentItem(m_list->topLevelItem(static_cast<int>(row)));
      break;
    }
  }
}

void VersionHistoryDialog::finish(Choice choice) {
  const FileVersion* version = current();
  if (version == nullptr) {
    return;
  }
  m_choice = choice;
  m_chosen = *version;
  qInfo().noquote() << QStringLiteral("Version History %1 %2")
                           .arg(choice == Choice::Open ? QStringLiteral("open") : QStringLiteral("restore"),
                                version->labelWithId());
  accept();
}

} // namespace mitcad
