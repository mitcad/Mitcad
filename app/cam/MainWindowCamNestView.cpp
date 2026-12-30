// SPDX-License-Identifier: MIT
// The parts nested on stock sheets in the 3D view (mitcad#3698, follow-up of
// mitcad#3362; app/COMMANDS.md "Nest Parts"). Each copy on the sheet of a
// visible nest setup is drawn where the nest places it (`cam_nests`: its
// body, its occurrence and its placement), in its source's look. A copy is
// the source's body drawn once more: a click on it picks the body's own face,
// edge or vertex with its occurrence, as a click on the source does, so an
// operation of the sheet's setup picked there machines every copy of that
// part on the sheet (the model's `cam_nest_moves`). The selected faces and
// edges are highlighted on the shown copies of their bodies too, and only
// there while the source body is hidden (mitcad#3758). A pose drawn without
// the normal refresh (a joint's drag or animation, a motion study's or an
// explode view's playback, the pose back after it) keeps the copies on
// their sheets (mitcad#3758).

#include "../MainWindow.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <utility>
#include <vector>

#include <TopLoc_Location.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Mat.hxx>
#include <gp_Trsf.hxx>
#include <gp_XYZ.hxx>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QSet>
#include <QStringList>
#include <QtLogging>

#include "../browser/ComponentColors.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

namespace {

// A copy's placement (`{"linear": rows, "translation": [x, y, z]}`, from its
// body's component to its place in the design) as a transformation.
gp_Trsf copyPlacement(const QJsonObject& placement) {
  const QJsonArray linear = placement.value(QStringLiteral("linear")).toArray();
  const QJsonArray translation = placement.value(QStringLiteral("translation")).toArray();
  const auto at = [&linear](int row, int column) { return linear.at(row).toArray().at(column).toDouble(); };
  gp_Trsf trsf;
  if (linear.size() == 3 && translation.size() == 3) {
    trsf.SetValues(at(0, 0), at(0, 1), at(0, 2), translation.at(0).toDouble(), at(1, 0), at(1, 1), at(1, 2),
                   translation.at(1).toDouble(), at(2, 0), at(2, 1), at(2, 2), translation.at(2).toDouble());
  }
  return trsf;
}

} // namespace

void MainWindow::appendNestCopies(std::vector<BodyDisplay>& bodies) {
  m_nestCopies.clear();
  // The sheets whose setups are visible (their eyes on), by nest.
  QHash<int, QSet<QString>> shownSheets;
  QHash<QString, QString> setupNames; // "1/S01" -> "Nest 1 S01"
  for (const QJsonValue& value : std::as_const(m_snapshot.camSetups)) {
    const QJsonObject setup = value.toObject();
    const QJsonObject sheet = setup.value(QStringLiteral("nest")).toObject();
    if (sheet.isEmpty() || !setup.value(QStringLiteral("visible")).toBool(true)) {
      continue;
    }
    const int nest = sheet.value(QStringLiteral("nest")).toInt();
    const QString id = sheet.value(QStringLiteral("sheet")).toString();
    shownSheets[nest].insert(id);
    setupNames.insert(QStringLiteral("%1/%2").arg(nest).arg(id), setup.value(QStringLiteral("name")).toString());
  }
  QJsonArray nests;
  if (!shownSheets.isEmpty()) {
    try {
      nests = queryObject({{QStringLiteral("query"), QStringLiteral("cam_nests")}})
                  .value(QStringLiteral("nests"))
                  .toArray();
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("Nest copies not read: %1")
                                  .arg(logname::text(QString::fromUtf8(e.what())));
    }
  }
  // The design's bodies as shown, for their copies' looks.
  QHash<QString, std::size_t> shownAt;
  for (std::size_t i = 0; i < bodies.size(); ++i) {
    if (bodies[i].nestCopy.empty()) {
      shownAt.insert(QString::fromStdString(bodies[i].uid) + QLatin1Char('@') +
                         QString::fromStdString(bodies[i].occurrence),
                     i);
    }
  }
  QHash<QString, int> perSheet; // "Nest 1 S01" -> copies drawn
  QStringList order;
  std::vector<BodyDisplay> copies;
  for (const QJsonValue& value : std::as_const(nests)) {
    const QJsonObject nest = value.toObject();
    const int id = nest.value(QStringLiteral("id")).toInt();
    const auto sheets = shownSheets.constFind(id);
    if (sheets == shownSheets.cend()) {
      continue;
    }
    for (const QJsonValue& entry :
         nest.value(QStringLiteral("layout")).toObject().value(QStringLiteral("copies")).toArray()) {
      const QJsonObject copy = entry.toObject();
      const QString sheet = copy.value(QStringLiteral("sheet")).toString();
      if (!sheets->contains(sheet)) {
        continue;
      }
      const QString uid = copy.value(QStringLiteral("body")).toString();
      const QString occurrence = copy.value(QStringLiteral("occurrence")).toString();
      std::shared_ptr<geometry::Shape> shape = bodyShape(uid);
      if (!shape) {
        continue; // the body is not there at the timeline marker
      }
      BodyDisplay display;
      // In its source's look where the design shows the source; the shape
      // is the body's own, never a section's clip of it.
      const auto source = shownAt.constFind(uid + QLatin1Char('@') + occurrence);
      const bool sourceShown = source != shownAt.cend();
      if (sourceShown) {
        const BodyDisplay& shown = bodies[source.value()];
        display.color = shown.color;
        display.appearance = shown.appearance;
        display.faceLooks = shown.faceLooks;
        display.grain = shown.grain;
      }
      display.uid = uid.toStdString();
      display.occurrence = occurrence.toStdString();
      const QString component = m_snapshot.bodies.value(uid).component;
      display.component = component.toStdString();
      display.componentColor = componentColorIndex(m_snapshot.components, component);
      display.shape = shape;
      const gp_Trsf placement = copyPlacement(copy.value(QStringLiteral("placement")).toObject());
      display.placement = TopLoc_Location(placement);
      const QString key = QStringLiteral("%1/%2").arg(id).arg(copy.value(QStringLiteral("key")).toString());
      display.nestCopy = key.toStdString();
      copies.push_back(std::move(display));
      m_nestCopies.push_back({uid, occurrence, key, placement, sourceShown});
      const QString name = setupNames.value(QStringLiteral("%1/%2").arg(id).arg(sheet));
      if (!perSheet.contains(name)) {
        order << name;
      }
      ++perSheet[name];
    }
  }
  bodies.insert(bodies.end(), copies.begin(), copies.end());
  // Kept for the poses drawn without this refresh (mitcad#3758).
  m_nestCopyBodies = std::move(copies);
  // For UI tests: what is drawn of which sheets, when it changes.
  QStringList parts;
  for (const QString& name : std::as_const(order)) {
    parts << QStringLiteral("%1 %2").arg(name).arg(perSheet.value(name));
  }
  const QString line = parts.isEmpty() ? QStringLiteral("none") : parts.join(QStringLiteral(", "));
  if (line != m_loggedNestCopies) {
    m_loggedNestCopies = line;
    qInfo().noquote() << QStringLiteral("Nest copies shown: %1").arg(line);
  }
}

void MainWindow::addNestCopyHighlights(std::vector<HighlightDisplay>& highlights) {
  int drawn = 0;
  if (!m_nestCopies.empty()) {
    // Copies: the shapes' reads may wait with the window's events running
    // (mitcad#7748, SelectionPasses.hpp).
    const Selection selection = m_selection;
    const std::vector<NestCopyShown> copies = m_nestCopies;
    for (const SelectionItem& item : selection) {
      if (item.kind != SelectKind::Face && item.kind != SelectKind::Edge && item.kind != SelectKind::Vertex) {
        continue;
      }
      // The item in its body's component, placed as each copy is.
      SelectionItem own = item;
      own.occurrence.clear();
      TopoDS_Shape shape;
      for (const NestCopyShown& copy : copies) {
        if (copy.body != item.owner || copy.occurrence != item.occurrence) {
          continue;
        }
        if (shape.IsNull()) {
          shape = itemShape(own);
          if (shape.IsNull()) {
            break;
          }
        }
        HighlightDisplay shown{item, shape.Moved(TopLoc_Location(copy.placement)), selectionColor()};
        shown.fillColor = selectedFaceColor(); // as the selection's own (mitcad#4295)
        shown.pickable = false; // the copy under it takes the click
        shown.body = bodyShape(item.owner);
        highlights.push_back(std::move(shown));
        ++drawn;
      }
    }
  }
  const QString line = QString::number(drawn);
  if (line != m_loggedNestCopyHighlights) {
    m_loggedNestCopyHighlights = line;
    qDebug().noquote() << QStringLiteral("Nest copies highlighted: %1").arg(line);
  }
}

bool MainWindow::onHiddenNestSource(const SelectionItem& item) const {
  if (item.kind != SelectKind::Face && item.kind != SelectKind::Edge && item.kind != SelectKind::Vertex) {
    return false;
  }
  return std::any_of(m_nestCopies.cbegin(), m_nestCopies.cend(), [&item](const NestCopyShown& copy) {
    return !copy.sourceShown && copy.body == item.owner && copy.occurrence == item.occurrence;
  });
}

void MainWindow::appendShownNestCopies(std::vector<BodyDisplay>& bodies) const {
  const bool drawn = std::any_of(bodies.cbegin(), bodies.cend(),
                                 [](const BodyDisplay& body) { return !body.nestCopy.empty(); });
  if (!drawn) {
    bodies.insert(bodies.end(), m_nestCopyBodies.cbegin(), m_nestCopyBodies.cend());
  }
}

std::vector<BodyDisplay> MainWindow::poseBackBodies() {
  std::vector<BodyDisplay> bodies = modelBodies();
  appendShownNestCopies(bodies);
  logPoseNestCopies(bodies, QStringLiteral("the pose back"));
  return bodies;
}

namespace {

// Whether two placements are the same, to a micrometre and its share of a
// turn.
bool samePlacement(const gp_Trsf& a, const gp_Trsf& b) {
  constexpr double kTolerance = 1e-6;
  if (!a.TranslationPart().IsEqual(b.TranslationPart(), kTolerance)) {
    return false;
  }
  const gp_Mat ma = a.VectorialPart();
  const gp_Mat mb = b.VectorialPart();
  for (int row = 1; row <= 3; ++row) {
    for (int column = 1; column <= 3; ++column) {
      if (std::abs(ma.Value(row, column) - mb.Value(row, column)) > kTolerance) {
        return false;
      }
    }
  }
  return true;
}

} // namespace

void MainWindow::logPoseNestCopies(const std::vector<BodyDisplay>& bodies, const QString& what) {
  if (m_nestCopies.empty()) {
    return;
  }
  int onSheets = 0;
  for (const BodyDisplay& body : bodies) {
    if (body.nestCopy.empty()) {
      continue;
    }
    const QString key = QString::fromStdString(body.nestCopy);
    const auto copy = std::find_if(m_nestCopies.cbegin(), m_nestCopies.cend(),
                                   [&key](const NestCopyShown& shown) { return shown.key == key; });
    if (copy != m_nestCopies.cend() && samePlacement(body.placement.Transformation(), copy->placement)) {
      ++onSheets;
    }
  }
  // For UI tests: "4 of 4 on their sheets (a playback frame)".
  const QString line = QStringLiteral("%1 of %2 on their sheets (%3)")
                           .arg(onSheets)
                           .arg(static_cast<qlonglong>(m_nestCopies.size()))
                           .arg(what);
  if (line != m_loggedPoseNestCopies) {
    m_loggedPoseNestCopies = line;
    qDebug().noquote() << QStringLiteral("Nest copies in a pose: %1").arg(line);
  }
}

} // namespace mitcad
