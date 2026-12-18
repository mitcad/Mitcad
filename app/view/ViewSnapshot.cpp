// SPDX-License-Identifier: MIT
// View > Export Snapshot (mitcad#649, mitcad#702; app/COMMANDS.md
// "Annotations"): a picture of the view, larger than the view, with the
// shown annotations (or one group's) drawn over it.
#include <algorithm>
#include <map>
#include <optional>

#include <QDir>
#include <QFileInfo>
#include <QImage>
#include <QPixmap>
#include <QWidget>
#include <QtLogging>

#include "../browser/DocumentHost.hpp"
#include "../framework/DialogFolders.hpp"
#include "QuickSnapshot.hpp"
#include "SnapshotDialog.hpp"
#include "ViewController.hpp"

namespace mitcad {

void ViewController::exportSnapshot() {
  const QString name = (m_documentName.isEmpty() ? tr("Snapshot") : m_documentName) + QStringLiteral(".png");
  const QString folder = dialogStartFolder(DialogGroup::Export, m_host.documentFolder());
  const QString start = folder.isEmpty() ? name : QDir(folder).filePath(name);
  const int shown = static_cast<int>(m_viewer.measurements().size());
  // The groups of the shown annotations, each with how many it shows.
  std::map<QString, int> counts;
  for (const MeasurementDisplay& m : m_viewer.measurements()) {
    if (!m.group.isEmpty()) {
      ++counts[m.group];
    }
  }
  QList<QPair<QString, int>> groups;
  for (const auto& [group, count] : counts) {
    groups.append(qMakePair(group, count));
  }
  const std::optional<SnapshotChoice> choice = askSnapshot(m_window, start, m_viewer.size(), shown, groups);
  if (!choice) {
    return;
  }
  rememberDialogFolder(DialogGroup::Export, choice->path);
  const SnapshotChoice chosen = *choice;
  // The view's shapes are read only while no model job writes into them.
  m_host.whenIdle(this, [this, chosen] {
    const QImage image = m_viewer.snapshot(chosen.size, chosen.transparent, chosen.measurements, chosen.group);
    const QString shownPath = QDir::toNativeSeparators(chosen.path);
    if (image.isNull() || !image.save(chosen.path)) {
      m_host.showStatus(tr("The snapshot cannot be saved as %1.").arg(shownPath), NoticeLevel::Error);
      qWarning().noquote() << QStringLiteral("Snapshot not saved: %1 (%2)")
                                  .arg(chosen.path, image.isNull() ? QStringLiteral("the view rendered no picture")
                                                                   : QStringLiteral("the file cannot be written"));
      return;
    }
    m_host.showStatus(tr("Snapshot saved as %1.").arg(shownPath), NoticeLevel::Information);
    int drawn = 0;
    if (chosen.measurements) {
      for (const MeasurementDisplay& m : m_viewer.measurements()) {
        drawn += chosen.group.isEmpty() || m.group == chosen.group ? 1 : 0;
      }
    }
    qInfo().noquote() << QStringLiteral("Snapshot saved %1: %2 x %3, %4, %5 annotation(s)%6")
                             .arg(chosen.path)
                             .arg(image.width())
                             .arg(image.height())
                             .arg(image.hasAlphaChannel() ? QStringLiteral("transparent") : QStringLiteral("opaque"))
                             .arg(drawn)
                             .arg(chosen.group.isEmpty() ? QString() : QStringLiteral(" of group ") + chosen.group);
  });
}

void ViewController::quickSnapshot() {
  // The design's folder; an unsaved design's: the folder Export last
  // used. With neither, Export Snapshot's dialog asks once (it remembers
  // the folder for the next time).
  QString folder = m_host.documentFolder();
  if (folder.isEmpty()) {
    folder = dialogStartFolder(DialogGroup::Export, QString());
  }
  if (folder.isEmpty() || !QFileInfo(folder).isDir()) {
    qInfo().noquote() << "Quick snapshot: no folder yet, Export Snapshot asks";
    exportSnapshot();
    return;
  }
  const QString format = quickSnapshotFormat();
  // The view's shapes are read only while no model job writes into them.
  m_host.whenIdle(this, [this, folder, format] {
    // The open drawing's sheet as shown, else the 3D view at its own size
    // (its pixels), opaque, with the annotations it shows; the rendered
    // view keeps its image (view/Snapshot.cpp).
    QWidget* sheet = shownSheet ? shownSheet() : nullptr;
    QImage image;
    QString what;
    if (sheet != nullptr && sheet->isVisible()) {
      image = sheet->grab().toImage().convertToFormat(QImage::Format_RGB32);
      what = QStringLiteral("the drawing's sheet");
    } else {
      const double ratio = m_viewer.devicePixelRatioF();
      const QSize size(std::max(1, qRound(m_viewer.width() * ratio)), std::max(1, qRound(m_viewer.height() * ratio)));
      image = m_viewer.snapshot(size, false, true);
      what = QStringLiteral("the view of %1 x %2 at %3, %4 annotation(s)")
                 .arg(m_viewer.width())
                 .arg(m_viewer.height())
                 .arg(ratio)
                 .arg(static_cast<int>(m_viewer.measurements().size()));
    }
    // Never a file that is there: the next number of the series.
    const QString path = quickSnapshotPath(folder, m_documentName, format);
    const QString shownPath = QDir::toNativeSeparators(path);
    const bool jpeg = format == QLatin1String("jpeg");
    if (image.isNull() || QFileInfo::exists(path) || !image.save(path, jpeg ? "JPG" : "PNG", jpeg ? 90 : -1)) {
      m_host.showStatus(tr("The snapshot cannot be saved as %1.").arg(shownPath), NoticeLevel::Error);
      qWarning().noquote() << QStringLiteral("Quick snapshot not saved: %1 (%2)")
                                  .arg(path, image.isNull() ? QStringLiteral("the view rendered no picture")
                                                            : QStringLiteral("the file cannot be written"));
      return;
    }
    m_host.showStatus(tr("Snapshot saved as %1.").arg(shownPath), NoticeLevel::Information);
    qInfo().noquote() << QStringLiteral("Quick snapshot saved %1: %2 x %3, %4")
                             .arg(path)
                             .arg(image.width())
                             .arg(image.height())
                             .arg(what);
  });
}

} // namespace mitcad
