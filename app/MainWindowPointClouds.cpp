// SPDX-License-Identifier: MIT
// Point clouds (mitcad#2240, app/COMMANDS.md "Point Clouds"): Insert >
// Point Cloud reads a scan's PLY, XYZ, PTS or CSV file into a point cloud
// item of the design (the model's `insert_point_cloud`), Move Point Cloud
// moves one in its component, and the shown clouds are drawn in the view
// (view/PointCloudView.cpp), asked of the model again only when a cloud's
// entry changes. Of a cloud that a shown Point Cloud Deviation colours the
// deviation draws the measured points (MainWindowPrintAnalysis.cpp) and
// the window the others, dimmed (mitcad#2265). The point cloud tools
// (mitcad#2516, commands/PointCloudTools.cpp) are registered here too.
// All Points (mitcad#3363) streams every point of a survey scan into a
// point data file the model keeps beside the design; the view draws its
// display sample, and Extract Contours and Terrain Volume read every point.
#include "MainWindow.hpp"

#include <cmath>
#include <exception>
#include <iterator>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QMetaObject>
#include <QSet>
#include <QThreadPool>
#include <QtLogging>
#include <QtMath>

#include "commands/CommandSupport.hpp"
#include "commands/PointCloudTools.hpp"
#include "framework/AppSettings.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/DialogFolders.hpp"
#include "framework/Dialogs.hpp"
#include "framework/Json.hpp"
#include "sketch/Sketch3dController.hpp"
#include "view/PointClouds.hpp"
#include "mcp/LogNames.hpp"

// The labels of this file's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737).
[[maybe_unused]] static const char* const kMainWindowPointCloudsChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Millimeters"),
    QT_TRANSLATE_NOOP("Choice", "Centimeters"),
    QT_TRANSLATE_NOOP("Choice", "Meters"),
    QT_TRANSLATE_NOOP("Choice", "Inches"),
    QT_TRANSLATE_NOOP("Choice", "Feet"),
};

namespace mitcad {
namespace {

const QString kInsertCloudId = QStringLiteral("insert.point_cloud");
const QString kMoveCloudId = QStringLiteral("insert.move_point_cloud");

// The length units a point cloud file may be in.
QVector<QPair<QString, QString>> unitChoices() {
  return {{QStringLiteral("mm"), QStringLiteral("Millimeters")},
          {QStringLiteral("cm"), QStringLiteral("Centimeters")},
          {QStringLiteral("m"), QStringLiteral("Meters")},
          {QStringLiteral("in"), QStringLiteral("Inches")},
          {QStringLiteral("ft"), QStringLiteral("Feet")}};
}

// The design's point clouds' names, for a panel's Point Cloud choice.
QVector<QPair<QString, QString>> cloudChoices(const CommandState& state) {
  QVector<QPair<QString, QString>> choices;
  for (const QJsonValue& name : state.object(QStringLiteral("clouds")).value(QStringLiteral("names")).toArray()) {
    choices.append({name.toString(), name.toString()});
  }
  return choices;
}

void keepNames(CommandState& state, const CommandContext& context) {
  QJsonArray names;
  try {
    for (const QJsonValue& cloud : context.queryArray(QStringLiteral("point_clouds"))) {
      names.append(cloud.toObject().value(QStringLiteral("name")).toString());
    }
  } catch (const std::exception&) {
  }
  state.setObject(QStringLiteral("clouds"), {{QStringLiteral("names"), names}});
}

} // namespace

void MainWindow::registerPointCloudCommands() {
  // Insert > Point Cloud: the file, its unit and the most points kept, or
  // all of them (mitcad#3363).
  CommandDef insert;
  insert.id = kInsertCloudId;
  insert.name = tr("Point Cloud");
  insert.icon = QStringLiteral("point-cloud");
  insert.tooltip = tr("Brings a scan's points in as a reference: PLY, XYZ, PTS or CSV");
  insert.keywords = {QStringLiteral("scan"), QStringLiteral("ply"), QStringLiteral("xyz"), QStringLiteral("pts"),
                     QStringLiteral("csv"), QStringLiteral("lidar"), QStringLiteral("points"),
                     QStringLiteral("insert point cloud")};
  insert.modelCommand = true;
  insert.inputs = {
      textInput(QStringLiteral("file"), tr("File"))
          .withTooltip(tr("The point cloud file's path: PLY, XYZ, PTS, CSV or TXT")),
      noteInput(
          QStringLiteral("choose"),
          [](const CommandState&) { return InputNote{QString(), {tr("Choose File…")}, {}}; },
          [this](int, const CommandState&, const CommandContext&) {
            const QString path = dialogOpenFileName(
                this, tr("Insert Point Cloud"), dialogFolder(DialogGroup::Import),
                tr("Point clouds (*.ply *.xyz *.pts *.csv *.txt);;All files (*)"));
            if (!path.isEmpty()) {
              rememberDialogFolder(DialogGroup::Import, path);
              qDebug().noquote() << QStringLiteral("Point Cloud file chosen: %1")
                                        .arg(logname::file(QFileInfo(path).fileName()));
              // Into File as if typed (mitcad#2474): the panel is evaluated
              // again at once, its message and OK follow the file.
              if (!chooseInCommand(kInsertCloudId, QStringLiteral("file"), QDir::toNativeSeparators(path))) {
                qInfo().noquote() << QStringLiteral("Point Cloud: the file chosen was not taken");
              }
            }
          })
          .withFieldColumn(),
      choiceInput(QStringLiteral("unit"), tr("Unit"), unitChoices(), QStringLiteral("mm"))
          .withTooltip(tr("The length unit the file's numbers are in: point cloud files do not say")),
      valueInput(QStringLiteral("max_points"), tr("Most Points"), ValueKind::Unitless, QStringLiteral("2000000"))
          .withTooltip(tr("A file with more points is thinned evenly to this many, with a warning"))
          .withEnabled([](const CommandState& state) { return !state.checked(QStringLiteral("all_points")); }),
      checkInput(QStringLiteral("all_points"), tr("All Points"), false)
          .withTooltip(tr("Keeps every point and its color on disk beside the design, for contours and volumes")),
  };
  insert.build = [](const CommandState& state, const CommandContext&) -> Built {
    const QString file = state.text(QStringLiteral("file")).trimmed();
    if (file.isEmpty()) {
      return Built::failure(tr("Choose a point cloud file."), QStringLiteral("file"));
    }
    if (!QFileInfo(file).isFile()) {
      return Built::failure(tr("There is no file %1.").arg(file), QStringLiteral("file"));
    }
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("insert_point_cloud")},
                        {QStringLiteral("path"), QFileInfo(file).absoluteFilePath()},
                        {QStringLiteral("unit"), state.choice(QStringLiteral("unit"))}};
    if (state.checked(QStringLiteral("all_points"))) {
      command.insert(QStringLiteral("all_points"), true);
    } else {
      const double most = state.value(QStringLiteral("max_points"));
      if (!(most >= 1.0 && most <= 20000000.0)) {
        return Built::failure(tr("Most Points: from 1 to 20000000."), QStringLiteral("max_points"));
      }
      command.insert(QStringLiteral("max_points"), static_cast<qint64>(std::llround(most)));
    }
    // One command: its undo step is the model's ("Insert PointCloud1").
    return Built::of({{QStringLiteral("commands"), QJsonArray{command}}});
  };
  insert.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Inserted point cloud from %1%2")
        .arg(QFileInfo(state.text(QStringLiteral("file")).trimmed()).fileName(),
             state.checked(QStringLiteral("all_points")) ? QStringLiteral(", all points") : QString());
  };
  m_registry->add(insert);

  // Move Point Cloud: distances along the design's axes, then a turn about
  // Z through the design's origin, in the cloud's component.
  CommandDef move;
  move.id = kMoveCloudId;
  move.name = tr("Move Point Cloud");
  move.icon = QStringLiteral("point-cloud");
  move.tooltip = tr("Moves a point cloud onto the design: a turn about Z, then along X, Y and Z");
  move.keywords = {QStringLiteral("scan"), QStringLiteral("align"), QStringLiteral("place"),
                   QStringLiteral("point cloud")};
  move.modelCommand = true;
  move.editedKind = QStringLiteral("point cloud");
  move.inputs = {
      choiceInput(QStringLiteral("cloud"), tr("Point Cloud"), {}, QString())
          .withChoices(cloudChoices)
          .withTooltip(tr("The point cloud that moves, of those inserted in the design")),
      valueInput(QStringLiteral("angle"), tr("Turn About Z"), ValueKind::Angle, QStringLiteral("0 deg"))
          .withTooltip(tr("Turns the cloud about the Z axis through its component's origin, before the move")),
      valueInput(QStringLiteral("dx"), tr("X Distance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(tr("How far the cloud moves along X, after the turn")),
      valueInput(QStringLiteral("dy"), tr("Y Distance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(tr("How far the cloud moves along Y, after the turn")),
      valueInput(QStringLiteral("dz"), tr("Z Distance"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(tr("How far the cloud moves along Z, after the turn")),
  };
  move.preselect = [](const Selection&, CommandState& state, const CommandContext& context) {
    keepNames(state, context);
    const QJsonArray names = state.object(QStringLiteral("clouds")).value(QStringLiteral("names")).toArray();
    if (state.choice(QStringLiteral("cloud")).isEmpty() && !names.isEmpty()) {
      state.setChoice(QStringLiteral("cloud"), names.first().toString());
    }
  };
  move.load = [](const QJsonObject& cloud, CommandState& state, const CommandContext& context) {
    keepNames(state, context);
    state.setChoice(QStringLiteral("cloud"), cloud.value(QStringLiteral("name")).toString());
  };
  move.build = [](const CommandState& state, const CommandContext&) -> Built {
    const QString cloud = state.choice(QStringLiteral("cloud"));
    if (cloud.isEmpty()) {
      return Built::failure(tr("Insert a point cloud first (Insert › Point Cloud)."), QStringLiteral("cloud"));
    }
    const double angle = state.value(QStringLiteral("angle"));
    const double dx = state.value(QStringLiteral("dx"));
    const double dy = state.value(QStringLiteral("dy"));
    const double dz = state.value(QStringLiteral("dz"));
    if (!std::isfinite(angle) || !std::isfinite(dx) || !std::isfinite(dy) || !std::isfinite(dz)) {
      return Built::failure(tr("Check the values."), QStringLiteral("dx"));
    }
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("move_point_cloud")},
                        {QStringLiteral("name"), cloud},
                        {QStringLiteral("translate"), QJsonArray{dx, dy, dz}}};
    if (angle != 0.0) {
      command.insert(QStringLiteral("rotate"), QJsonObject{{QStringLiteral("axis"), QJsonArray{0, 0, 1}},
                                                           {QStringLiteral("angle"), qRadiansToDegrees(angle)}});
    }
    return Built::of({{QStringLiteral("commands"), QJsonArray{command}}});
  };
  move.describe = [](const CommandState& state, const CommandContext&) {
    return QStringLiteral("Moved point cloud %1").arg(state.choice(QStringLiteral("cloud")));
  };
  m_registry->add(move);

  // The point cloud tools (mitcad#2516): each starts with the cloud whose
  // Browser row opened it, taken once.
  const ChosenCloud chosen = [this] { return std::exchange(m_pointCloudForTool, QString()); };
  m_registry->add(pointCloudAlignCommand(*this, chosen));
  m_registry->add(pointCloudFilterCommand(chosen));
  m_registry->add(pointCloudReconstructCommand(chosen));
  // A survey's ground (mitcad#3363).
  m_registry->add(pointCloudContoursCommand(chosen));
  m_registry->add(pointCloudTerrainVolumeCommand(chosen));
  // How the view draws a cloud for the session (mitcad#3533): not in a 3D
  // sketch, which takes only its own commands.
  CommandDef display = pointCloudDisplayCommand(pointCloudDisplayLink(), chosen);
  display.enabled = [this] { return m_sketch3d == nullptr || !m_sketch3d->isActive(); };
  display.disabledReason = [] { return tr("finish the 3D sketch first"); };
  m_registry->add(display);
}

void MainWindow::startPointCloudTool(const QString& command, const QString& name) {
  if (m_mode != Mode::Idle || !canChangeModel()) {
    return;
  }
  const CommandDef* def = m_registry->find(command);
  if (def == nullptr) {
    return;
  }
  m_pointCloudForTool = name;
  startFeatureCommand(*def);
  m_pointCloudForTool.clear();
}

void MainWindow::movePointCloud(const QString& name) {
  if (m_mode != Mode::Idle || !canChangeModel()) {
    return;
  }
  const CommandDef* def = m_registry->find(kMoveCloudId);
  if (def == nullptr) {
    return;
  }
  startFeatureCommand(*def, QString(), {{QStringLiteral("name"), name}});
}

void MainWindow::followPointClouds() {
  // Each shown cloud's points, asked again only when its entry (its
  // placement, its occurrence's, its points' count) changed.
  QHash<QString, PointCloudDrawn> points;
  QHash<QString, QByteArray> keys;
  for (const QJsonValue& value : m_snapshot.pointClouds) {
    const QJsonObject entry = value.toObject();
    if (!entry.value(QStringLiteral("visible")).toBool(true)) {
      continue;
    }
    const QString name = entry.value(QStringLiteral("name")).toString();
    const QByteArray key = compactJson(entry);
    if (m_pointCloudKeys.value(name) == key && m_pointCloudPoints.contains(name)) {
      points.insert(name, m_pointCloudPoints.value(name));
      keys.insert(name, key);
      continue;
    }
    try {
      points.insert(name, pointCloudDrawnOf(queryObject(
                              {{QStringLiteral("query"), QStringLiteral("point_cloud_points")},
                               {QStringLiteral("name"), name}})));
      keys.insert(name, key);
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Point cloud %1 not read: %2")
                                  .arg(logname::file(name), logname::text(errorText(e)));
    }
  }
  m_pointCloudPoints = points;
  m_pointCloudKeys = keys;
  // The display of a cloud no longer in the design goes (mitcad#3533); a
  // hidden cloud keeps its.
  QSet<QString> names;
  for (const QJsonValue& value : m_snapshot.pointClouds) {
    names.insert(value.toObject().value(QStringLiteral("name")).toString());
  }
  for (auto it = m_pointCloudDisplays.begin(); it != m_pointCloudDisplays.end();) {
    it = names.contains(it.key()) ? std::next(it) : m_pointCloudDisplays.erase(it);
  }
  drawPointClouds();
}

void MainWindow::drawPointClouds() {
  // Each with its display (mitcad#3533, MainWindowPointCloudDisplay.cpp):
  // the points its clip keeps, in its look; of the cloud a deviation
  // colours the points it did not measure, dimmed (mitcad#2265).
  std::vector<PointCloudDrawn> drawn;
  for (const QString& name : shownPointClouds(m_snapshot.pointClouds)) {
    std::optional<PointCloudDrawn> cloud = displayedPointCloud(name);
    if (!cloud || (cloud->unmeasured && cloud->count() == 0)) {
      continue;
    }
    drawn.push_back(std::move(*cloud));
  }
  m_viewer->setPointClouds(drawn);
}

void MainWindow::sweepPointData(bool wait) {
  // The point data folder swept of what no design needs (mitcad#3434): the
  // model keeps every file a design of this or another MitCad holds, and
  // those the recovery folder's autosaved designs name.
  const std::string recovery = recoveryDirectory().toStdString();
  const auto sweep = [recovery] {
    const QJsonObject swept = parseObject(sweep_point_data(rust::Str(recovery.data(), recovery.size())));
    const qsizetype removed = swept.value(QStringLiteral("removed")).toArray().size();
    if (removed == 0) {
      return QString();
    }
    return QStringLiteral("Point data swept: %1 file(s), %2 MB removed")
        .arg(removed)
        .arg(swept.value(QStringLiteral("bytes")).toDouble() / (1024.0 * 1024.0), 0, 'f', 1);
  };
  if (wait) {
    if (const QString line = sweep(); !line.isEmpty()) {
      qInfo().noquote() << line;
    }
    return;
  }
  QThreadPool::globalInstance()->start([sweep] {
    const QString line = sweep();
    if (line.isEmpty() || QCoreApplication::instance() == nullptr) {
      return;
    }
    // Logged on the UI thread, where the log's readers are.
    QMetaObject::invokeMethod(
        QCoreApplication::instance(), [line] { qInfo().noquote() << line; }, Qt::QueuedConnection);
  });
}

} // namespace mitcad
