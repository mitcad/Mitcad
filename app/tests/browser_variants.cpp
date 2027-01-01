// SPDX-License-Identifier: MIT
// A component's variants in the Browser (browser/BrowserVariants,
// mitcad#2691) from a synthetic snapshot: a cable box whose Label is kept
// per occurrence has the variants "Cable box 60 (Shelf A)" and "Cable box
// 60 (Shelf B)"; their occurrences among their siblings are one entry
// named "Cable box 60" where the first of them is, the other occurrences
// stand alone, a family with one occurrence in a group gets no row of its
// own, and each occurrence's row shows its own values after its name. The
// family's row reads "Cable box 60 · 4"; an occurrence keeping the name
// MitCad gave it is named after the family with its number among the
// family's siblings ("Cable box 60:3 — Label = Shelf B"; under the
// family's row only ":3 — Shelf B"), one the user named keeps its name;
// every variant has the family's color.
#include "UnitTests.hpp"
#include "browser/BrowserVariants.hpp"
#include "browser/ComponentColors.hpp"

#include <cstdio>

#include <QString>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_variants.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

DocumentSnapshot::Component component(const QString& uid, const QString& name, const QString& label,
                                      const QString& family) {
  DocumentSnapshot::Component made;
  made.uid = uid;
  made.name = name;
  if (!label.isNull()) {
    made.perOccurrence = {{QStringLiteral("Label"), label}};
  }
  if (!family.isEmpty()) {
    made.variantsOf = family;
    made.variantsName = QStringLiteral("Cable box 60");
  }
  return made;
}

DocumentSnapshot::Occurrence occurrence(const QString& uid, const QString& name, const QString& component) {
  DocumentSnapshot::Occurrence made;
  made.uid = uid;
  made.path = uid;
  made.name = name;
  made.component = component;
  return made;
}

// C1 Cable box 60 (Label Cables), its variants C2 (Shelf A) and C3 (Shelf
// B); C4 a shelf board without options; C5 a lid that keeps a label of
// its own but has no variants.
DocumentSnapshot design() {
  DocumentSnapshot snapshot;
  const QString family = QStringLiteral("C1");
  snapshot.components = {
      component(QStringLiteral("C0"), QStringLiteral("Root"), QString(), QString()),
      component(QStringLiteral("C1"), QStringLiteral("Cable box 60"), QStringLiteral("Cables"), family),
      component(QStringLiteral("C2"), QStringLiteral("Cable box 60 (Shelf A)"), QStringLiteral("Shelf A"), family),
      component(QStringLiteral("C3"), QStringLiteral("Cable box 60 (Shelf B)"), QStringLiteral("Shelf B"), family),
      component(QStringLiteral("C4"), QStringLiteral("Shelf board"), QString(), QString()),
      component(QStringLiteral("C5"), QStringLiteral("Lid"), QString(), QString())};
  // The lid's label is empty: nothing to show.
  snapshot.components[5].perOccurrence = {{QStringLiteral("Label"), QString()}};
  snapshot.occurrences = {
      occurrence(QStringLiteral("O1"), QStringLiteral("Shelf board:1"), QStringLiteral("C4")),
      occurrence(QStringLiteral("O2"), QStringLiteral("Cable box 60 (Shelf A):1"), QStringLiteral("C2")),
      occurrence(QStringLiteral("O3"), QStringLiteral("Lid:1"), QStringLiteral("C5")),
      occurrence(QStringLiteral("O4"), QStringLiteral("Cable box 60:1"), QStringLiteral("C1")),
      occurrence(QStringLiteral("O5"), QStringLiteral("Cable box 60 (Shelf B):1"), QStringLiteral("C3")),
      occurrence(QStringLiteral("O6"), QStringLiteral("Cable box 60 (Shelf A):2"), QStringLiteral("C2"))};
  return snapshot;
}

QVector<const DocumentSnapshot::Occurrence*> groupOf(const DocumentSnapshot& snapshot, const QVector<int>& places) {
  QVector<const DocumentSnapshot::Occurrence*> group;
  for (const int place : places) {
    group.append(&snapshot.occurrences[place]);
  }
  return group;
}

void entryTests() {
  const DocumentSnapshot snapshot = design();
  const QVector<browser_variants::Entry> entries =
      browser_variants::entries(snapshot, groupOf(snapshot, {0, 1, 2, 3, 4, 5}));
  // The board, the family where its first occurrence is, the lid.
  CHECK(entries.size() == 3);
  if (entries.size() == 3) {
    CHECK(entries[0].family.isEmpty() && entries[0].occurrences == QVector<int>({0}));
    CHECK(entries[1].family == QStringLiteral("C1"));
    CHECK(entries[1].name == QStringLiteral("Cable box 60"));
    CHECK(entries[1].occurrences == QVector<int>({1, 3, 4, 5}));
    CHECK(entries[2].family.isEmpty() && entries[2].occurrences == QVector<int>({2}));
  }

  // One occurrence of the family in a group (another folder's): alone.
  const QVector<browser_variants::Entry> alone =
      browser_variants::entries(snapshot, groupOf(snapshot, {0, 4}));
  CHECK(alone.size() == 2);
  if (alone.size() == 2) {
    CHECK(alone[0].family.isEmpty() && alone[1].family.isEmpty());
    CHECK(alone[1].occurrences == QVector<int>({1}));
  }

  // Without variants every occurrence stands alone, in its order.
  DocumentSnapshot plain = design();
  for (DocumentSnapshot::Component& c : plain.components) {
    c.variantsOf.clear();
    c.variantsName.clear();
  }
  const QVector<browser_variants::Entry> each = browser_variants::entries(plain, groupOf(plain, {0, 1, 2, 3, 4, 5}));
  CHECK(each.size() == 6);
  for (qsizetype i = 0; i < each.size(); ++i) {
    CHECK(each[i].family.isEmpty() && each[i].occurrences == QVector<int>({static_cast<int>(i)}));
  }
  CHECK(browser_variants::entries(snapshot, {}).isEmpty());

  // The family's name falls back on its first component's.
  DocumentSnapshot unnamed = design();
  for (DocumentSnapshot::Component& c : unnamed.components) {
    c.variantsName.clear();
  }
  const QVector<browser_variants::Entry> fallback =
      browser_variants::entries(unnamed, groupOf(unnamed, {1, 3}));
  CHECK(fallback.size() == 1 && fallback.first().name == QStringLiteral("Cable box 60"));
}

void textTests() {
  const DocumentSnapshot snapshot = design();
  CHECK(browser_variants::valuesText(snapshot.components[2]) == QStringLiteral("Label = Shelf A"));
  CHECK(browser_variants::valuesText(snapshot.components[4]).isEmpty());
  CHECK(browser_variants::valuesText(snapshot.components[5]).isEmpty());
  DocumentSnapshot::Component two = snapshot.components[2];
  two.perOccurrence.append(qMakePair(QStringLiteral("Slot"), QStringLiteral("2")));
  CHECK(browser_variants::valuesText(two) == QStringLiteral("Label = Shelf A, Slot = 2"));

  const QString dash(QChar(0x2014));
  CHECK(browser_variants::rowText(snapshot, snapshot.occurrences[1]) ==
        QStringLiteral("Cable box 60 (Shelf A):1 ") + dash + QStringLiteral(" Label = Shelf A"));
  CHECK(browser_variants::rowText(snapshot, snapshot.occurrences[3]) ==
        QStringLiteral("Cable box 60:1 ") + dash + QStringLiteral(" Label = Cables"));
  CHECK(browser_variants::rowText(snapshot, snapshot.occurrences[0]) == QStringLiteral("Shelf board:1"));
  CHECK(browser_variants::rowText(snapshot, snapshot.occurrences[2]) == QStringLiteral("Lid:1"));
  // The milestone of the linked design it shows (mitcad#8118) comes last.
  DocumentSnapshot marked = design();
  for (DocumentSnapshot::Component& component : marked.components) {
    component.milestone = QStringLiteral("Before fillets");
  }
  CHECK(browser_variants::rowText(marked, marked.occurrences[2]) == QStringLiteral("Lid:1 · Before fillets"));
  CHECK(browser_variants::rowText(marked, marked.occurrences[3]) ==
        QStringLiteral("Cable box 60:1 ") + dash + QStringLiteral(" Label = Cables · Before fillets"));
}

void familyTests() {
  DocumentSnapshot snapshot = design();
  const QString dash(QChar(0x2014));
  // Numbered within the family among the siblings, whichever variant.
  const QVector<int> numbers = browser_variants::familyNumbers(snapshot, snapshot.occurrences);
  CHECK(numbers == QVector<int>({0, 1, 0, 2, 3, 4}));
  CHECK(browser_variants::rowText(snapshot, snapshot.occurrences[1], numbers[1]) ==
        QStringLiteral("Cable box 60:1 ") + dash + QStringLiteral(" Label = Shelf A"));
  CHECK(browser_variants::rowText(snapshot, snapshot.occurrences[3], numbers[3]) ==
        QStringLiteral("Cable box 60:2 ") + dash + QStringLiteral(" Label = Cables"));
  CHECK(browser_variants::rowText(snapshot, snapshot.occurrences[4], numbers[4]) ==
        QStringLiteral("Cable box 60:3 ") + dash + QStringLiteral(" Label = Shelf B"));
  CHECK(browser_variants::shownName(snapshot, snapshot.occurrences[5], numbers[5]) ==
        QStringLiteral("Cable box 60:4"));
  // Under the family's row only what differs: the number and the values.
  CHECK(browser_variants::rowName(snapshot, snapshot.occurrences[4], numbers[4], true) == QStringLiteral(":3"));
  CHECK(browser_variants::rowText(snapshot, snapshot.occurrences[1], numbers[1], true) ==
        QStringLiteral(":1 ") + dash + QStringLiteral(" Shelf A"));
  {
    // With two values of its own, each with its name.
    DocumentSnapshot two = snapshot;
    two.components[2].perOccurrence.append(qMakePair(QStringLiteral("Slot"), QStringLiteral("2")));
    CHECK(browser_variants::rowText(two, two.occurrences[1], numbers[1], true) ==
          QStringLiteral(":1 ") + dash + QStringLiteral(" Label = Shelf A, Slot = 2"));
  }
  CHECK(browser_variants::rowName(snapshot, snapshot.occurrences[4], numbers[4], false) ==
        QStringLiteral("Cable box 60:3"));
  // An occurrence of no family keeps its name.
  CHECK(browser_variants::shownName(snapshot, snapshot.occurrences[0], numbers[0]) ==
        QStringLiteral("Shelf board:1"));
  // By its path, as Edit Options… names it.
  CHECK(browser_variants::shownName(snapshot, QStringLiteral("O5")) == QStringLiteral("Cable box 60:3"));
  CHECK(browser_variants::shownName(snapshot, QStringLiteral("O3")) == QStringLiteral("Lid:1"));
  CHECK(browser_variants::shownName(snapshot, QStringLiteral("O9")).isEmpty());
  // In a subassembly: numbered among its own siblings.
  snapshot.occurrences[0].children = {occurrence(QStringLiteral("O7"), QStringLiteral("Cable box 60 (Shelf B):2"),
                                                 QStringLiteral("C3"))};
  CHECK(browser_variants::shownName(snapshot, QStringLiteral("O1/O7")) == QStringLiteral("Cable box 60:1"));
  // A name the user gave stays, its values after it.
  DocumentSnapshot::Occurrence named = snapshot.occurrences[1];
  named.name = QStringLiteral("East shelf box");
  CHECK(browser_variants::rowText(snapshot, named, 1) ==
        QStringLiteral("East shelf box ") + dash + QStringLiteral(" Label = Shelf A"));
  // ... under the family's row too.
  CHECK(browser_variants::rowName(snapshot, named, 1, true) == QStringLiteral("East shelf box"));
  named.name = QStringLiteral("Cable box 60 (Shelf A):first");
  CHECK(browser_variants::shownName(snapshot, named, 1) == named.name);
  // The family's row.
  const QVector<browser_variants::Entry> entries =
      browser_variants::entries(snapshot, groupOf(snapshot, {0, 1, 2, 3, 4, 5}));
  CHECK(entries.size() == 3 && browser_variants::familyRowText(entries[1]) == QStringLiteral("Cable box 60 · 4"));
  // One color for the family: every variant takes its first component's;
  // the others keep their own places in the palette.
  CHECK(componentColorIndex(snapshot.components, QStringLiteral("C1")) == 0);
  CHECK(componentColorIndex(snapshot.components, QStringLiteral("C2")) == 0);
  CHECK(componentColorIndex(snapshot.components, QStringLiteral("C3")) == 0);
  CHECK(componentColorIndex(snapshot.components, QStringLiteral("C4")) == 3);
  CHECK(componentColorIndex(snapshot.components, QStringLiteral("C0")) == -1);
  CHECK(componentRowColor(snapshot.components, QStringLiteral("C3")) ==
        componentRowColor(snapshot.components, QStringLiteral("C1")));
  CHECK(componentRowColor(snapshot.components, QStringLiteral("C4")) !=
        componentRowColor(snapshot.components, QStringLiteral("C1")));
  // All of them in one pass, as the view, the Browser and the Timeline ask.
  const QHash<QString, int> indices = componentColorIndices(snapshot.components);
  for (const DocumentSnapshot::Component& component : std::as_const(snapshot.components)) {
    CHECK(indices.value(component.uid, -1) == componentColorIndex(snapshot.components, component.uid));
  }
}

} // namespace

int browserVariantsTests() {
  entryTests();
  textTests();
  familyTests();
  return failures;
}
MITCAD_UNIT_TEST(browserVariantsTests);
