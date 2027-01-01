// SPDX-License-Identifier: MIT
// A placed component whose source has features that failed (mitcad#7658) on
// its Browser row: the snapshot's reading of the `components` query's
// `source_failures`, and a BrowserPanel's row: its name in the warning's
// colour and the failed features with their reasons in its tooltip, the
// first five of more; unmarked, but told in the tooltip, once the feature's
// warning is acknowledged; neither when nothing failed. The same mark on a
// linked component whose file is not there (mitcad#7826), with where the
// file is expected, and on one whose file changed (mitcad#8096), with how it
// is taken: for one inside a linked design, by way of that design.
#include "UnitTests.hpp"
#include "browser/BrowserPanel.hpp"
#include "browser/DocumentSnapshot.hpp"
#include "framework/Command.hpp"

#include <cstdio>
#include <memory>

#include <QDir>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_source_failures.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// A model that answers the `components` and the `timeline` query: Knob (C1),
// whose source has `failed` features that failed.
class KnobModel : public CommandContext {
public:
  explicit KnobModel(int failed) : m_failed(failed) {}

  QJsonValue query(const QJsonObject& query) const override {
    const QString asked = query.value(QStringLiteral("query")).toString();
    if (asked == QStringLiteral("components")) {
      QJsonObject knob{{QStringLiteral("uid"), QStringLiteral("C1")}, {QStringLiteral("name"), QStringLiteral("Knob")}};
      if (m_failed > 0) {
        QJsonArray list;
        for (int number = 1; number <= m_failed; ++number) {
          list.append(QJsonObject{{QStringLiteral("feature"), QStringLiteral("Lobe %1").arg(number)},
                                  {QStringLiteral("message"), QStringLiteral("it touches nothing")}});
        }
        const QJsonObject failed{{QStringLiteral("source"), QStringLiteral("Star knob")},
                                 {QStringLiteral("feature"), QStringLiteral("F1")},
                                 {QStringLiteral("failures"), list}};
        knob.insert(QStringLiteral("source_failures"), failed);
      }
      const QJsonObject root{{QStringLiteral("uid"), QStringLiteral("C0")},
                             {QStringLiteral("name"), QStringLiteral("Root")}};
      return QJsonObject{{QStringLiteral("active"), QStringLiteral("C0")},
                         {QStringLiteral("components"), QJsonArray{root, knob}}};
    }
    return QJsonValue();
  }
  std::shared_ptr<geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }

private:
  int m_failed;
};

// The row of Knob:1 in a panel of that design; its feature has a warning
// when something failed. `missing`: its linked file, which is not there;
// `changed`: its linked file, which changed, linked in the component
// `linkedIn` when that is not empty.
BrowserPanel::PresentationRow knobRow(int failed, bool acknowledged, const QString& missing = QString(),
                                      const QString& changed = QString(), const QString& linkedIn = QString()) {
  DocumentSnapshot snapshot = DocumentSnapshot::read(KnobModel(failed));
  for (DocumentSnapshot::Component& component : snapshot.components) {
    if (component.uid == QStringLiteral("C1")) {
      component.missingLinkFile = missing;
      component.changedLinkFile = changed;
      component.changedLinkIn = linkedIn;
    }
  }
  DocumentSnapshot::Feature feature;
  feature.uid = QStringLiteral("F1");
  feature.name = QStringLiteral("Knob bodies");
  feature.type = QStringLiteral("derived_part");
  feature.component = QStringLiteral("C1");
  feature.status = failed > 0 ? QStringLiteral("warning") : QStringLiteral("ok");
  feature.acknowledged = acknowledged;
  snapshot.features.append(feature);
  DocumentSnapshot::Occurrence placed;
  placed.uid = QStringLiteral("O1");
  placed.path = placed.uid;
  placed.name = QStringLiteral("Knob:1");
  placed.component = QStringLiteral("C1");
  snapshot.occurrences.append(placed);
  BrowserPanel panel;
  panel.rebuild(snapshot, false);
  for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
    if (row.node.path == QStringLiteral("Root/Knob:1")) {
      return row;
    }
  }
  check(false, "the row of Knob:1", __LINE__);
  return BrowserPanel::PresentationRow();
}

} // namespace

int browserSourceFailuresFailures() {
  failures = 0;
  const QString warning = QStringLiteral("warning");
  const QString told = QStringLiteral("These features in Star knob could not be built:");
  const QString lobe = QStringLiteral("Lobe %1: it touches nothing");

  const BrowserPanel::PresentationRow whole = knobRow(0, false);
  CHECK(whole.tone.isEmpty());
  CHECK(!whole.tooltip.contains(QStringLiteral("could not be built")));

  const BrowserPanel::PresentationRow two = knobRow(2, false);
  CHECK(two.tone == warning);
  CHECK(two.tooltip.contains(told + QLatin1Char('\n') + lobe.arg(1) + QLatin1Char('\n') + lobe.arg(2)));

  const BrowserPanel::PresentationRow seven = knobRow(7, false);
  CHECK(seven.tone == warning);
  CHECK(seven.tooltip.contains(lobe.arg(5)));
  CHECK(!seven.tooltip.contains(lobe.arg(6)));
  CHECK(seven.tooltip.contains(QStringLiteral("and 2 more")));

  const BrowserPanel::PresentationRow known = knobRow(2, true);
  CHECK(known.tone.isEmpty());
  CHECK(known.tooltip.contains(told));

  const QString file = QStringLiteral("/work/parts/knob.mitcad");
  const BrowserPanel::PresentationRow lost = knobRow(0, false, file);
  CHECK(lost.tone == warning);
  CHECK(lost.tooltip.contains(QDir::toNativeSeparators(file)));
  // Beside what else is said of the row.
  const BrowserPanel::PresentationRow both = knobRow(2, true, file);
  CHECK(both.tone == warning);
  CHECK(both.tooltip.contains(told));
  CHECK(both.tooltip.contains(QDir::toNativeSeparators(file)));

  const BrowserPanel::PresentationRow stale = knobRow(0, false, QString(), file);
  CHECK(stale.tone == warning);
  CHECK(stale.tooltip.contains(QStringLiteral("The linked file changed: ") + QDir::toNativeSeparators(file)));
  CHECK(stale.tooltip.contains(QStringLiteral("Right-click it and choose Update Link")));
  // Inside a linked design (here the root stands for it): its own Update
  // Link would not take the file.
  const BrowserPanel::PresentationRow inside = knobRow(0, false, QString(), file, QStringLiteral("C0"));
  CHECK(inside.tone == warning);
  CHECK(inside.tooltip.contains(QStringLiteral("It is linked in Root. Right-click Root and choose Update All Links")));
  CHECK(!inside.tooltip.contains(QStringLiteral("Right-click it and choose Update Link")));
  return failures;
}

MITCAD_UNIT_TEST(browserSourceFailuresFailures);
