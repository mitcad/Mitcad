// SPDX-License-Identifier: MIT
// Cosmetic threads in the 3D view (app/COMMANDS.md, "Cosmetic threads of
// linked components"): the design's own, read where the bodies are shown,
// and those of the bodies made in other designs (linked designs, library
// components; mitcad#6716). The model may have to work a library
// component's design out to know its threads, so these are read off the UI
// thread, for the bodies shown only and once per geometry, and drawn when
// they have come (view/ThreadRings.hpp).
#include "MainWindow.hpp"

#include <algorithm>
#include <exception>
#include <memory>
#include <mutex>
#include <utility>
#include <vector>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QtLogging>

#include "OcctViewer.hpp"
#include "framework/DocumentSession.hpp"
#include "view/ThreadRings.hpp"

namespace mitcad {
namespace {

// Whether a feature's bodies are made in another design: a base feature (a
// linked design's; an imported one's have no threads, which the model says
// at once) or a derived part.
bool madeElsewhere(const DocumentSnapshot::Feature& feature) {
  return feature.type == QStringLiteral("base") || feature.type == QStringLiteral("derived_part");
}

// Whether a feature copies bodies or faces: a copy of a body made in another
// design has its threads too, on a body of its own or on one it was joined
// to (mitcad#6615).
bool copiesBodies(const DocumentSnapshot::Feature& feature) {
  return feature.type.endsWith(QStringLiteral("pattern")) || feature.type == QStringLiteral("pattern_at_points") ||
         feature.type == QStringLiteral("mirror") || feature.type == QStringLiteral("derive") ||
         feature.type == QStringLiteral("move");
}

} // namespace

void MainWindow::showThreads(const std::vector<BodyDisplay>& bodies) {
  // Only thread features and holes make threads.
  const bool threaded =
      std::any_of(m_snapshot.features.cbegin(), m_snapshot.features.cend(), [](const auto& feature) {
        return feature.type == QStringLiteral("thread") || feature.type == QStringLiteral("hole");
      });
  QJsonArray threads;
  if (threaded) {
    try {
      // Only the cosmetic ones, which the view draws: measuring modelled
      // threads cost an open 0.3-0.6 s (mitcad#878).
      threads = query({{QStringLiteral("query"), QStringLiteral("threads")}, {QStringLiteral("cosmetic"), true}})
                    .toArray();
    } catch (const std::exception&) {
      // Drawn again after the next change.
    }
  }
  // The section's plane does not clip the rings of a body that it never cuts
  // (shown flat), could not cut, or cut before an explode view moved it
  // (mitcad#8186).
  const QStringList& failed = m_sectionState.outcome.failed;
  const auto whole = [&failed](const BodyDisplay& body) {
    return body.flat || body.exploded || (!body.sectioned && failed.contains(QString::fromStdString(body.uid)));
  };
  m_ownThreads.clear();
  m_ownThreadCount = 0;
  // Each thread's rings as drawn, for tests (mitcad#5546).
  QStringList ringLines;
  for (const QJsonValue& value : std::as_const(threads)) {
    const QJsonObject thread = value.toObject();
    const QString body = thread.value(QStringLiteral("body")).toString();
    // On the folded body, and on its Flat Pattern's developed solid while
    // the body is shown flat (mitcad#5757); made once each, placed for every
    // occurrence.
    const std::vector<ThreadRing> folded = threadRings(thread);
    const std::vector<ThreadRing> developed = threadRings(thread, true);
    std::shared_ptr<const ThreadRingSet> foldedSet;
    std::shared_ptr<const ThreadRingSet> developedSet;
    // The rings it is logged with: the first placement's.
    const std::vector<ThreadRing>* logged = nullptr;
    bool loggedFlat = false;
    for (const BodyDisplay& shownBody : bodies) {
      if (QString::fromStdString(shownBody.uid) != body) {
        continue;
      }
      const std::vector<ThreadRing>& rings = shownBody.flat ? developed : folded;
      if (rings.empty()) {
        continue;
      }
      std::shared_ptr<const ThreadRingSet>& set = shownBody.flat ? developedSet : foldedSet;
      if (!set) {
        set = std::make_shared<const ThreadRingSet>(rings);
      }
      m_ownThreads.push_back({set, shownBody.placement, whole(shownBody)});
      ++m_ownThreadCount;
      if (logged == nullptr) {
        logged = &rings;
        loggedFlat = shownBody.flat;
      }
    }
    if (logged != nullptr) {
      // Its first and its last ring in the design's coordinates (where a
      // tapering thread's lie on its cone, mitcad#5546), on the Flat
      // Pattern's developed solid while the body is shown flat
      // (mitcad#5757).
      const auto at = [](const gp_Pnt& p) {
        return QStringLiteral("%1,%2,%3")
            .arg(p.X(), 0, 'f', 2)
            .arg(p.Y(), 0, 'f', 2)
            .arg(p.Z(), 0, 'f', 2);
      };
      const ThreadRing& first = logged->front();
      const ThreadRing& last = logged->back();
      ringLines << QStringLiteral("Cosmetic thread rings %1 on %2: %3, first at %4 radius %5, last at %6 radius %7%8")
                       .arg(thread.value(QStringLiteral("feature")).toString(), body)
                       .arg(static_cast<qulonglong>(logged->size()))
                       .arg(at(first.center))
                       .arg(first.radius, 0, 'f', 2)
                       .arg(at(last.center))
                       .arg(last.radius, 0, 'f', 2)
                       .arg(loggedFlat ? QStringLiteral(", on the Flat Pattern") : QString());
    }
  }
  // The bodies made in other designs; one shown flat has no place for them.
  QHash<QString, const DocumentSnapshot::Feature*> features;
  bool linked = false;
  bool copied = false;
  for (const DocumentSnapshot::Feature& feature : std::as_const(m_snapshot.features)) {
    features.insert(feature.uid, &feature);
    linked = linked || madeElsewhere(feature);
    copied = copied || copiesBodies(feature);
  }
  m_linkedBodies.clear();
  if (linked) {
    for (const BodyDisplay& body : bodies) {
      if (body.flat || !body.shape) {
        continue;
      }
      const QString uid = QString::fromStdString(body.uid);
      const DocumentSnapshot::Feature* maker = features.value(uid.section(QLatin1Char('.'), 0, 0));
      // A piece an assembly cut machined stands for a body of the component
      // it machines, which may be a linked one.
      const auto entry = m_snapshot.bodies.constFind(uid);
      const bool machined = maker != nullptr && entry != m_snapshot.bodies.cend() &&
                            entry->component != maker->component && entry->component != maker->madeComponent &&
                            !maker->madeComponents.contains(entry->component);
      // Any body may have a copy of a linked one's faces once something is
      // copied; the model says at once which have none.
      if (maker == nullptr || machined || copied || madeElsewhere(*maker)) {
        // The uncut shape when a section cuts it: its threads are the
        // body's, and the view clips their rings.
        m_linkedBodies.push_back({uid, body.uncut ? body.uncut : body.shape, body.placement, whole(body)});
      }
    }
  }
  m_linkedThreads.keepOnly([this](const QString& uid) { return m_snapshot.bodies.contains(uid); });
  drawThreads();
  const QString ringsLogged = ringLines.join(QLatin1Char('\n'));
  if (ringsLogged != m_loggedThreadRings) {
    m_loggedThreadRings = ringsLogged;
    for (const QString& line : std::as_const(ringLines)) {
      qDebug().noquote() << line;
    }
  }
  if (!m_linkedThreads.unknown(m_linkedBodies).bodies.empty()) {
    readLinkedThreads();
  }
}

void MainWindow::drawThreads() {
  int linked = 0;
  std::vector<PlacedThreadRings> shown = m_linkedThreads.placed(m_linkedBodies, &linked);
  const auto placements = static_cast<qulonglong>(shown.size());
  shown.insert(shown.end(), m_ownThreads.begin(), m_ownThreads.end());
  m_viewer->setThreads(shown);
  const QString logged = QStringLiteral("Cosmetic threads shown: %1").arg(m_ownThreadCount + linked);
  if (logged != m_loggedThreads) {
    m_loggedThreads = logged;
    qDebug().noquote() << logged;
  }
  // For tests: how many times rings were made for the linked bodies, and
  // for how many places they are drawn now.
  if (m_linkedThreadsAnswered > 0) {
    const QString placed = QStringLiteral("Linked thread rings: %1 made, %2 placed")
                               .arg(m_linkedThreads.built())
                               .arg(placements);
    if (placed != m_loggedLinkedThreads) {
      m_loggedLinkedThreads = placed;
      qDebug().noquote() << placed;
    }
  }
}

void MainWindow::readLinkedThreads() {
  if (m_linkedThreadsAsked) {
    return;
  }
  m_linkedThreadsAsked = true;
  // Once the model is free, and after what shows the bodies now.
  m_documentSession->whenIdle(this, [this] {
    m_linkedThreadsAsked = false;
    const auto request = std::make_shared<const LinkedThreadRings::Request>(m_linkedThreads.unknown(m_linkedBodies));
    if (request->bodies.empty()) {
      return;
    }
    struct Answer {
      std::mutex lock;
      bool read = false;
      QJsonArray threads;
    };
    auto answer = std::make_shared<Answer>();
    const auto read = [answer](int, const QJsonValue& threads, const QString&) {
      // A refusal is an answer of no threads: it is not asked again.
      const std::lock_guard<std::mutex> guard(answer->lock);
      answer->read = true;
      answer->threads = threads.toArray();
    };
    const auto done = [this, request, answer](const DocumentSession::AsyncResult& outcome) {
      m_linkedThreadsAsked = false;
      {
        const std::lock_guard<std::mutex> guard(answer->lock);
        // One that gave way before the answer is asked again; one that
        // could not run is not.
        if (answer->read || !outcome.cancelled) {
          m_linkedThreads.take(*request, answer->threads);
          ++m_linkedThreadsAnswered;
        }
      }
      drawThreads();
      // Those shown since, or those of a read that gave way to a command.
      if (!m_linkedThreads.unknown(m_linkedBodies).bodies.empty()) {
        readLinkedThreads();
      }
    };
    m_linkedThreadsAsked = true;
    // It gives way as the selection card's reads do (mitcad#4944): the view
    // keeps a click made meanwhile, which stops it.
    const bool keepClicks = m_mode == Mode::Idle && !m_session;
    if (keepClicks) {
      m_viewer->setKeepsBusyClicks(true, true);
    }
    m_cardReadsStarting = true;
    const bool started = m_documentSession->queriesAsync(
        QStringLiteral("threads of linked components"),
        {QJsonObject{{QStringLiteral("query"), QStringLiteral("threads")},
                     {QStringLiteral("linked"), true},
                     {QStringLiteral("bodies"), QJsonArray::fromStringList(request->uids())}}},
        read, this, done);
    m_cardReadsStarting = false;
    if (started) {
      m_cardReadsJob = m_documentSession->activeJob();
    }
    if (m_cardReadsJob == nullptr && keepClicks) {
      m_viewer->setKeepsBusyClicks(false); // no job holds the view
    }
    if (!started) {
      m_linkedThreadsAsked = false;
      readLinkedThreads();
    }
  });
}

} // namespace mitcad
