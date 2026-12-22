// SPDX-License-Identifier: MIT
// The design policy on the Browser's component rows (mitcad#4042): the
// preference (off without a saved choice, saved and read back, its windows
// told once per change, Restore Defaults saving off, carried by settings
// export and import); the snapshot's reading of the `components` query's
// `policy` (its preset and the settings it does not allow); the badge's
// words and tooltips; and a BrowserPanel's rows in the Docked, the
// Floating Card and the Floating Rows layout: the Root and each component's
// occurrences with their badge after the name (and the Classic radio
// button), its word seen on its pill, its tooltip, none on a component
// without a policy or on other rows, none while the preference is off.
#include "UnitTests.hpp"
#include "browser/BrowserPanel.hpp"
#include "browser/BrowserPolicy.hpp"
#include "browser/BrowserPreferences.hpp"
#include "browser/DocumentSnapshot.hpp"
#include "framework/ChromeStyle.hpp"
#include "framework/Command.hpp"
#include "framework/SettingsTransfer.hpp"

#include <algorithm>
#include <cstdio>
#include <memory>
#include <utility>

#include <QColor>
#include <QCoreApplication>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QObject>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_design_policy.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kPolicyKey = QStringLiteral("browser/showDesignPolicy");

// What the settings file holds now, as the next start reads it.
QVariant savedValue(const QString& key) {
  QSettings settings;
  settings.sync();
  return settings.value(key);
}

void preferenceTests() {
  QSettings().remove(kPolicyKey);
  int told = 0;
  const QMetaObject::Connection counting =
      QObject::connect(&BrowserPreferencesNotifier::instance(), &BrowserPreferencesNotifier::showDesignPolicyChanged,
                       [&told] { ++told; });

  // The default: off, nothing saved.
  CHECK(!QSettings().contains(kPolicyKey));
  CHECK(!browserShowDesignPolicy());

  // On saved (the next start reads it) and read back; the windows told once
  // per change.
  setBrowserShowDesignPolicy(true);
  CHECK(savedValue(kPolicyKey).toBool());
  CHECK(browserShowDesignPolicy());
  CHECK(told == 1);
  setBrowserShowDesignPolicy(true); // no change
  CHECK(told == 1);

  // Off again (Restore Defaults saves off).
  setBrowserShowDesignPolicy(false);
  CHECK(savedValue(kPolicyKey).isValid() && !savedValue(kPolicyKey).toBool());
  CHECK(!browserShowDesignPolicy());
  CHECK(told == 2);

  // Off saved over no choice (Restore Defaults on fresh settings): the value
  // written, the windows not told (nothing changed for them).
  QSettings().remove(kPolicyKey);
  setBrowserShowDesignPolicy(false);
  CHECK(QSettings().contains(kPolicyKey));
  CHECK(told == 2);
  QSettings().remove(kPolicyKey);

  // Settings export and import carry it, with the other preferences.
  CHECK(settingsGroupOf(kPolicyKey) == QStringLiteral("preferences"));
  QObject::disconnect(counting);
}

// A model whose `components` query gives five components: the root
// (Hybrid), Bracket (the part preset), Frame (Assembly), Plate (custom: no
// references from others, nor its sketches on others) and Old (no policy in
// the answer); every other query has an empty answer.
class ComponentsModel : public CommandContext {
public:
  QJsonValue query(const QJsonObject& query) const override {
    if (query.value(QStringLiteral("query")).toString() != QStringLiteral("components")) {
      return QJsonValue();
    }
    const auto policy = [](const QJsonValue& preset, const QStringList& off) {
      QJsonObject settings{{QStringLiteral("preset"), preset}};
      for (const char* key : {"sketches", "features", "components", "attach_to_others", "attachments_from_others",
                              "first_sketch_attaches", "first_sketch_attachments_from_others", "reference_others",
                              "references_from_others"}) {
        settings.insert(QLatin1String(key), !off.contains(QLatin1String(key)));
      }
      return settings;
    };
    const auto component = [](const QString& uid, const QString& name, const QJsonValue& settings) {
      QJsonObject made{{QStringLiteral("uid"), uid}, {QStringLiteral("name"), name}};
      if (!settings.isUndefined()) {
        made.insert(QStringLiteral("policy"), settings);
      }
      return made;
    };
    const QJsonArray components{
        component(QStringLiteral("C0"), QStringLiteral("Root"), policy(QStringLiteral("hybrid"), {})),
        component(QStringLiteral("C1"), QStringLiteral("Bracket"),
                  policy(QStringLiteral("part"), {QStringLiteral("components"), QStringLiteral("reference_others")})),
        component(QStringLiteral("C2"), QStringLiteral("Frame"),
                  policy(QStringLiteral("assembly"), {QStringLiteral("sketches"), QStringLiteral("features")})),
        component(QStringLiteral("C3"), QStringLiteral("Plate"),
                  policy(QJsonValue::Null,
                         {QStringLiteral("attach_to_others"), QStringLiteral("references_from_others")})),
        component(QStringLiteral("C4"), QStringLiteral("Old"), QJsonValue::Undefined),
    };
    return QJsonObject{{QStringLiteral("active"), QStringLiteral("C0")}, {QStringLiteral("components"), components}};
  }
  std::shared_ptr<geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }
};

void snapshotTests() {
  const ComponentsModel model;
  const DocumentSnapshot snapshot = DocumentSnapshot::read(model);
  CHECK(snapshot.components.size() == 5);
  if (snapshot.components.size() != 5) {
    return;
  }
  const DocumentSnapshot::Component& root = snapshot.components.at(0);
  CHECK(root.policyKnown && root.policyPreset == QStringLiteral("hybrid") && root.policyOff.isEmpty());
  const DocumentSnapshot::Component& bracket = snapshot.components.at(1);
  CHECK(bracket.policyKnown && bracket.policyPreset == QStringLiteral("part"));
  CHECK(bracket.policyOff == QStringList({QStringLiteral("components"), QStringLiteral("reference_others")}));
  const DocumentSnapshot::Component& frame = snapshot.components.at(2);
  CHECK(frame.policyKnown && frame.policyPreset == QStringLiteral("assembly"));
  // A policy that is no preset: its preset null, its settings in the
  // model's order.
  const DocumentSnapshot::Component& plate = snapshot.components.at(3);
  CHECK(plate.policyKnown && plate.policyPreset.isEmpty());
  CHECK(plate.policyOff ==
        QStringList({QStringLiteral("attach_to_others"), QStringLiteral("references_from_others")}));
  // No policy in the answer: none known, no badge.
  const DocumentSnapshot::Component& old = snapshot.components.at(4);
  CHECK(!old.policyKnown && old.policyPreset.isEmpty() && old.policyOff.isEmpty());
}

void wordsTests() {
  CHECK(browserPolicyKind(QStringLiteral("hybrid"), true) == QStringLiteral("hybrid"));
  CHECK(browserPolicyKind(QStringLiteral("part"), true) == QStringLiteral("part"));
  CHECK(browserPolicyKind(QStringLiteral("assembly"), true) == QStringLiteral("assembly"));
  CHECK(browserPolicyKind(QString(), true) == QStringLiteral("custom"));
  CHECK(browserPolicyKind(QStringLiteral("hybrid"), false).isEmpty());
  // The presets' names as the Design Policy dialog gives them: the part
  // preset is Component (docs/naming.md).
  CHECK(browserPolicyText(QStringLiteral("hybrid")) == QStringLiteral("Hybrid"));
  CHECK(browserPolicyText(QStringLiteral("part")) == QStringLiteral("Component"));
  CHECK(browserPolicyText(QStringLiteral("assembly")) == QStringLiteral("Assembly"));
  CHECK(browserPolicyText(QStringLiteral("custom")) == QStringLiteral("Custom"));
  CHECK(browserPolicyText(QString()).isEmpty());
  // Drawing Only (mitcad#5815): a preset of its own.
  CHECK(browserPolicyKind(QStringLiteral("drawing"), true) == QStringLiteral("drawing"));
  CHECK(browserPolicyText(QStringLiteral("drawing")) == QStringLiteral("Drawing Only"));
  CHECK(browserPolicyTip(QStringLiteral("drawing"), {}).contains(QStringLiteral("no model geometry")));
  CHECK(browserPolicyTip(QStringLiteral("part"), {}) ==
        QStringLiteral("Design policy: Component. Sketches and features, no components."));
  CHECK(browserPolicyTip(QStringLiteral("custom"), {QStringLiteral("references_from_others")}) ==
        QStringLiteral("Design policy: Custom. Not allowed: references from other components."));
  CHECK(browserPolicyTip(QString(), {}).isEmpty());
}

DocumentSnapshot::Component component(const QString& uid, const QString& name, const QString& preset, bool known,
                                       const QStringList& off = {}) {
  DocumentSnapshot::Component made;
  made.uid = uid;
  made.name = name;
  made.policyKnown = known;
  made.policyPreset = preset;
  made.policyOff = off;
  return made;
}

DocumentSnapshot::Occurrence occurrence(const QString& uid, const QString& name, const QString& componentUid) {
  DocumentSnapshot::Occurrence made;
  made.uid = uid;
  made.name = name;
  made.path = uid;
  made.component = componentUid;
  made.visible = true;
  return made;
}

// The root (Hybrid) with Bracket (the part preset) placed twice, Frame
// (Assembly), Plate (custom) and Old (no policy known) once each.
DocumentSnapshot design() {
  DocumentSnapshot snapshot;
  snapshot.components.append(component(QStringLiteral("C0"), QStringLiteral("Root"), QStringLiteral("hybrid"), true));
  snapshot.components.append(component(QStringLiteral("C1"), QStringLiteral("Bracket"), QStringLiteral("part"), true,
                                       {QStringLiteral("components")}));
  snapshot.components.append(
      component(QStringLiteral("C2"), QStringLiteral("Frame"), QStringLiteral("assembly"), true));
  snapshot.components.append(component(QStringLiteral("C3"), QStringLiteral("Plate"), QString(), true,
                                       {QStringLiteral("references_from_others")}));
  snapshot.components.append(component(QStringLiteral("C4"), QStringLiteral("Old"), QString(), false));
  snapshot.occurrences.append(occurrence(QStringLiteral("O1"), QStringLiteral("Bracket:1"), QStringLiteral("C1")));
  snapshot.occurrences.append(occurrence(QStringLiteral("O2"), QStringLiteral("Bracket:2"), QStringLiteral("C1")));
  snapshot.occurrences.append(occurrence(QStringLiteral("O3"), QStringLiteral("Frame:1"), QStringLiteral("C2")));
  snapshot.occurrences.append(occurrence(QStringLiteral("O4"), QStringLiteral("Plate:1"), QStringLiteral("C3")));
  snapshot.occurrences.append(occurrence(QStringLiteral("O5"), QStringLiteral("Old:1"), QStringLiteral("C4")));
  snapshot.activeComponent = QStringLiteral("C0");
  return snapshot;
}

// A row's path as the panel names it: its name after its parents' names.
QString pathOf(const QTreeWidgetItem* item) {
  QString path = item->text(0);
  for (const QTreeWidgetItem* parent = item->parent(); parent != nullptr; parent = parent->parent()) {
    path = parent->text(0) + QLatin1Char('/') + path;
  }
  return path;
}

QTreeWidgetItem* rowAt(QTreeWidget* tree, const QString& path) {
  for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
    if (pathOf(*it) == path) {
      return *it;
    }
  }
  return nullptr;
}

void panelTests(ChromeStyle style, bool rows, const char* name) {
  const ChromeStyle was = chromeStyle();
  setChromeStyle(style);
  {
    BrowserPanel panel;
    panel.resize(420, 640);
    panel.setRowsBackground(rows);
    panel.rebuild(design(), false);
    panel.show();
    auto* tree = panel.findChild<QTreeWidget*>();
    CHECK(tree != nullptr);
    if (tree != nullptr) {
      tree->expandAll();
    }
    QCoreApplication::processEvents();

    // Off, the default: no badge.
    CHECK(!panel.showDesignPolicy());
    CHECK(panel.policyBadge(QStringLiteral("Root/Frame:1")).isEmpty());
    CHECK(panel.rowPlaces(QStringLiteral("Root/Frame:1")).policy.isEmpty());

    // On: each component's row and the Root's.
    panel.setShowDesignPolicy(true);
    QCoreApplication::processEvents();
    CHECK(panel.showDesignPolicy());
    const QStringList paths = {QStringLiteral("Root"), QStringLiteral("Root/Bracket:1"),
                               QStringLiteral("Root/Bracket:2"), QStringLiteral("Root/Frame:1"),
                               QStringLiteral("Root/Plate:1"), QStringLiteral("Root/Old:1")};
    const QStringList words = {QStringLiteral("Hybrid"),   QStringLiteral("Component"), QStringLiteral("Component"),
                               QStringLiteral("Assembly"), QStringLiteral("Custom"),    QString()};
    for (int i = 0; i < paths.size(); ++i) {
      const QString shown = panel.policyBadge(paths.at(i));
      if (shown != words.at(i)) {
        std::fprintf(stderr, "browser_design_policy.cpp: %s: %s shows \"%s\", not \"%s\"\n", name,
                     qPrintable(paths.at(i)), qPrintable(shown), qPrintable(words.at(i)));
        ++failures;
      }
      // Laid out after the name and the Classic radio button, a badge only
      // where there is a word.
      const BrowserPanel::RowPlaces places = panel.rowPlaces(paths.at(i));
      CHECK(places.policy.isEmpty() == words.at(i).isEmpty());
      if (!places.policy.isEmpty()) {
        CHECK(places.policy.left() > places.name.right());
        CHECK(places.radio.isEmpty() || places.policy.left() > places.radio.right());
        CHECK(places.policy.width() > 0 && places.policy.height() > 0);
      }
    }
    // Each badge's word is drawn in a colour of its own on its pill: the
    // badge's inside has both light and dark pixels (a Component badge's
    // word once vanished into its solid pill with the Rows background).
    if (tree != nullptr) {
      for (int i = 0; i + 1 < paths.size(); ++i) {
        // Scrolled into sight, as the card is short.
        if (QTreeWidgetItem* item = rowAt(tree, paths.at(i)); item != nullptr) {
          tree->scrollToItem(item);
        }
        QCoreApplication::processEvents();
        const QImage image = tree->viewport()->grab().toImage();
        const qreal ratio = image.devicePixelRatio();
        const QRect badge = panel.rowPlaces(paths.at(i)).policy.adjusted(3, 2, -3, -2);
        int lightest = 0;
        int darkest = 255;
        for (int y = badge.top(); y <= badge.bottom(); ++y) {
          for (int x = badge.left(); x <= badge.right(); ++x) {
            const int lightness = QColor(image.pixel(qRound(x * ratio), qRound(y * ratio))).lightness();
            lightest = std::max(lightest, lightness);
            darkest = std::min(darkest, lightness);
          }
        }
        if (badge.isEmpty() || lightest - darkest < 100) {
          std::fprintf(stderr, "browser_design_policy.cpp: %s: %s's badge word not seen (%d..%d)\n", name,
                       qPrintable(paths.at(i)), darkest, lightest);
          ++failures;
        }
      }
    }
    CHECK(panel.policyTip(QStringLiteral("Root/Plate:1")) ==
          QStringLiteral("Design policy: Custom. Not allowed: references from other components."));
    CHECK(panel.policyTip(QStringLiteral("Root/Frame:1")) ==
          QStringLiteral("Design policy: Assembly. Components, no sketches or features."));
    CHECK(panel.policyTip(QStringLiteral("Root/Old:1")).isEmpty());

    // Off: no badge, the rows as before.
    const QRect before = panel.rowPlaces(QStringLiteral("Root/Frame:1")).name;
    panel.setShowDesignPolicy(false);
    QCoreApplication::processEvents();
    CHECK(!panel.showDesignPolicy());
    for (const QString& path : paths) {
      CHECK(panel.policyBadge(path).isEmpty());
      CHECK(panel.rowPlaces(path).policy.isEmpty());
    }
    CHECK(panel.rowPlaces(QStringLiteral("Root/Frame:1")).name.left() == before.left());

    // On again: the badges back.
    panel.setShowDesignPolicy(true);
    QCoreApplication::processEvents();
    CHECK(panel.policyBadge(QStringLiteral("Root/Frame:1")) == QStringLiteral("Assembly"));
    CHECK(!panel.rowPlaces(QStringLiteral("Root/Frame:1")).policy.isEmpty());

    // A rebuild with a changed policy (set_policy, Undo) shows it at once.
    DocumentSnapshot changed = design();
    changed.components[2].policyPreset = QStringLiteral("hybrid");
    panel.rebuild(changed, false);
    QCoreApplication::processEvents();
    CHECK(panel.policyBadge(QStringLiteral("Root/Frame:1")) == QStringLiteral("Hybrid"));
  }
  setChromeStyle(was);
}

void browserDesignPolicyTests() {
  preferenceTests();
  snapshotTests();
  wordsTests();
  panelTests(ChromeStyle::Docked, false, "Docked");
  panelTests(ChromeStyle::Floating, false, "Floating Card");
  panelTests(ChromeStyle::Floating, true, "Floating Rows");
}

} // namespace

int browserDesignPolicyFailures() {
  failures = 0;
  // The settings in a folder of their own, as the other preference tests.
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("browser_design_policy"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QTemporaryDir directory;
  CHECK(directory.isValid());
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());

  browserDesignPolicyTests();

  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}

MITCAD_UNIT_TEST(browserDesignPolicyFailures);
