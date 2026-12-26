// SPDX-License-Identifier: MIT
// A cut's context seen where it places the cut's component (mitcad#5413).
// Extrude and Revolve took the profile's occurrence as the context of a
// Cut beside the feature's own component: a root feature on a sketch of a
// linked design (component C1 at O1) was saved with {C0, O1}, which the
// model refuses ("occurrence O1 no longer places component C0"). The
// context now keeps the profile's occurrence only where it places the
// component, a start of it that does otherwise, else the component's own
// path; a stored scope with such a context is repaired when its editor
// opens, explicit own targets with it. Where a component is seen
// (mitcad#6471): its first shown occurrence, which a new feature's links
// and cut context lead to; the first one before, also when it was hidden.
#include "UnitTests.hpp"
#include "commands/CutContext.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonDocument>

namespace {

using mitcad::cmd::contextPathToWrite;
using mitcad::cmd::cutContextPath;
using mitcad::cmd::firstOccurrencePath;
using mitcad::cmd::repairCutContext;
using mitcad::cmd::seenOccurrencePath;

QJsonObject occurrence(const QString& uid, const QString& component, const QJsonArray& children = {}) {
  return {{QStringLiteral("uid"), uid}, {QStringLiteral("component"), component}, {QStringLiteral("children"), children}};
}

QJsonObject hidden(QJsonObject placed) {
  placed.insert(QStringLiteral("visible"), false);
  return placed;
}

QJsonObject target(const QString& component, const QString& at) {
  return {{QStringLiteral("component"), component}, {QStringLiteral("occurrence"), at}};
}

// A scope with `context`, automatic or explicit with `included`.
QJsonObject scope(const QJsonObject& context, const QJsonArray& included = {}, bool explicitTargets = false) {
  QJsonObject targets{{QStringLiteral("type"), explicitTargets ? QStringLiteral("explicit") : QStringLiteral("automatic")},
                      {QStringLiteral("excluded_bodies"), QJsonArray()}};
  if (explicitTargets) {
    targets.insert(QStringLiteral("included"), included);
  } else {
    targets.insert(QStringLiteral("excluded"), QJsonArray());
  }
  return {{QStringLiteral("context"), context}, {QStringLiteral("targets"), targets}};
}

QString text(const QJsonObject& value) {
  return QString::fromUtf8(QJsonDocument(value).toJson(QJsonDocument::Compact));
}

} // namespace

int cutContextTests() {
  int failures = 0;
  const auto check = [&failures](bool ok, const char* message, const QString& detail = QString()) {
    if (!ok) {
      std::fprintf(stderr, "cut context: %s %s\n", message, qPrintable(detail));
      ++failures;
    }
  };

  // The reported design: the root (C0) and the linked master sketch design
  // (C1) placed once, at O1.
  const QJsonObject linked{{QStringLiteral("active"), QStringLiteral("C0")},
                           {QStringLiteral("occurrences"), QJsonArray{occurrence(QStringLiteral("O1"), QStringLiteral("C1"))}}};

  // A new Extrude or Revolve Cut in the root from the linked Sketch3, seen
  // at O1: the root's own empty path, not O1.
  check(cutContextPath(linked, QStringLiteral("C0"), QStringLiteral("O1")).isEmpty(),
        "a root cut from a linked design's sketch is seen at the root",
        cutContextPath(linked, QStringLiteral("C0"), QStringLiteral("O1")));
  check(cutContextPath(linked, QStringLiteral("C0"), QString()).isEmpty(), "a root cut from a root sketch stays at the root");
  // The linked component's own cut (edited in place) keeps the occurrence.
  check(cutContextPath(linked, QStringLiteral("C1"), QStringLiteral("O1")) == QStringLiteral("O1"),
        "a cut in the component the profile is seen at keeps that occurrence");

  // An assembly: A (C1) at O1 with B (C2) inside it at O1/O2, A placed a
  // second time at O3, and C (C3) at O4.
  const QJsonObject assembly{
      {QStringLiteral("occurrences"),
       QJsonArray{occurrence(QStringLiteral("O1"), QStringLiteral("C1"),
                             QJsonArray{occurrence(QStringLiteral("O2"), QStringLiteral("C2"))}),
                  occurrence(QStringLiteral("O3"), QStringLiteral("C1"),
                             QJsonArray{occurrence(QStringLiteral("O5"), QStringLiteral("C2"))}),
                  occurrence(QStringLiteral("O4"), QStringLiteral("C3"))}}};
  // A profile of the cut's own component at its second occurrence.
  check(cutContextPath(assembly, QStringLiteral("C1"), QStringLiteral("O3")) == QStringLiteral("O3"),
        "the own component's profile keeps its occurrence");
  check(cutContextPath(assembly, QStringLiteral("C2"), QStringLiteral("O3/O5")) == QStringLiteral("O3/O5"),
        "a nested component's own profile keeps its whole path");
  // A cut of A from a sketch of B inside it: A where B is seen.
  check(cutContextPath(assembly, QStringLiteral("C1"), QStringLiteral("O3/O5")) == QStringLiteral("O3"),
        "a cut from a sub-component's sketch is seen at the start of its path that places the cut's component",
        cutContextPath(assembly, QStringLiteral("C1"), QStringLiteral("O3/O5")));
  // A root cut from B's sketch, and a cut of C from A's.
  check(cutContextPath(assembly, QStringLiteral("C0"), QStringLiteral("O1/O2")).isEmpty(),
        "a root cut from a nested sketch is seen at the root");
  check(cutContextPath(assembly, QStringLiteral("C3"), QStringLiteral("O1")) == QStringLiteral("O4"),
        "a cut of a component the profile's path does not pass is seen at its first occurrence");
  check(cutContextPath(assembly, QStringLiteral("C1"), QStringLiteral("O9")) == QStringLiteral("O1"),
        "a path the tree does not list leaves the component's first occurrence");

  // Frame (C2) placed twice, its first occurrence hidden (mitcad#6471): it
  // is seen at the second, where the view draws a new plane, sweep or
  // extrusion of it; the first stays the model's own choice.
  const QJsonObject motor = occurrence(QStringLiteral("O1"), QStringLiteral("C1"));
  const QJsonObject frame = occurrence(QStringLiteral("O2"), QStringLiteral("C2"));
  const QJsonObject copy = occurrence(QStringLiteral("O3"), QStringLiteral("C2"));
  const auto design = [](const QJsonArray& occurrences) {
    return QJsonObject{{QStringLiteral("occurrences"), occurrences}};
  };
  const QJsonObject firstHidden = design(QJsonArray{motor, hidden(frame), copy});
  check(seenOccurrencePath(firstHidden, QStringLiteral("C2")) == QStringLiteral("O3"),
        "a component whose first occurrence is hidden is seen at the shown one",
        seenOccurrencePath(firstHidden, QStringLiteral("C2")));
  check(firstOccurrencePath(firstHidden, QStringLiteral("C2")) == QStringLiteral("O2"),
        "the first occurrence is the first, shown or hidden");
  check(seenOccurrencePath(design(QJsonArray{motor, frame, copy}), QStringLiteral("C2")) == QStringLiteral("O2"),
        "a component shown everywhere is seen at its first occurrence");
  check(seenOccurrencePath(design(QJsonArray{motor, hidden(frame), hidden(copy)}), QStringLiteral("C2")) ==
            QStringLiteral("O2"),
        "a component shown nowhere is seen at its first occurrence");
  check(seenOccurrencePath(firstHidden, QStringLiteral("C0")).isEmpty() &&
            seenOccurrencePath(firstHidden, QStringLiteral("C9")).isEmpty() &&
            seenOccurrencePath(QJsonObject(), QStringLiteral("C2")).isEmpty(),
        "the root and a component placed nowhere have no path");
  // Hidden with the assembly that holds it (mitcad#1194's design).
  const QJsonObject inHidden = design(
      QJsonArray{hidden(occurrence(QStringLiteral("O1"), QStringLiteral("C1"),
                                   QJsonArray{occurrence(QStringLiteral("O2"), QStringLiteral("C2"))})),
                 occurrence(QStringLiteral("O4"), QStringLiteral("C3"),
                            QJsonArray{occurrence(QStringLiteral("O5"), QStringLiteral("C2"))})});
  check(seenOccurrencePath(inHidden, QStringLiteral("C2")) == QStringLiteral("O4/O5"),
        "an occurrence in a hidden assembly is not seen", seenOccurrencePath(inHidden, QStringLiteral("C2")));
  // What a new pattern of components, Move or Move Face says of where it is
  // seen (mitcad#6481): the shown occurrence, only where the model would
  // take another, so that any other definition is written as before.
  check(contextPathToWrite(firstHidden, QStringLiteral("C2")) == QStringLiteral("O3"),
        "a definition names the shown occurrence when the first is hidden",
        contextPathToWrite(firstHidden, QStringLiteral("C2")));
  check(contextPathToWrite(inHidden, QStringLiteral("C2")) == QStringLiteral("O4/O5"),
        "a definition names the occurrence outside a hidden assembly");
  check(contextPathToWrite(design(QJsonArray{motor, frame, copy}), QStringLiteral("C2")).isEmpty() &&
            contextPathToWrite(design(QJsonArray{motor, frame, hidden(copy)}), QStringLiteral("C2")).isEmpty() &&
            contextPathToWrite(design(QJsonArray{motor, hidden(frame), hidden(copy)}), QStringLiteral("C2")).isEmpty(),
        "a definition names no occurrence when the component is seen at its first");
  check(contextPathToWrite(firstHidden, QStringLiteral("C0")).isEmpty() &&
            contextPathToWrite(QJsonObject(), QStringLiteral("C2")).isEmpty(),
        "a definition in the root names no occurrence");
  // A cut of Frame from Motor's sketch: where Frame is seen; an edited
  // feature's where its links lead, hidden since or not; the profile's own
  // occurrence still first; a home that places another component not used.
  check(cutContextPath(firstHidden, QStringLiteral("C2"), QStringLiteral("O1")) == QStringLiteral("O3"),
        "a cut from another component's sketch is seen where its component is",
        cutContextPath(firstHidden, QStringLiteral("C2"), QStringLiteral("O1")));
  check(cutContextPath(firstHidden, QStringLiteral("C2"), QStringLiteral("O1"), QStringLiteral("O2")) ==
            QStringLiteral("O2"),
        "a cut whose links lead to an occurrence keeps it");
  check(cutContextPath(firstHidden, QStringLiteral("C2"), QStringLiteral("O2"), QStringLiteral("O3")) ==
            QStringLiteral("O2"),
        "a profile of the cut's component keeps its occurrence");
  check(cutContextPath(firstHidden, QStringLiteral("C2"), QStringLiteral("O1"), QStringLiteral("O1")) ==
            QStringLiteral("O3"),
        "a home of another component is not used");
  // A stored scope's repair goes to the first, as the links saved with it.
  QJsonObject stored = scope(target(QStringLiteral("C2"), QStringLiteral("O1")));
  check(repairCutContext(stored, firstHidden) && stored == scope(target(QStringLiteral("C2"), QStringLiteral("O2"))),
        "a stored scope is repaired to the first occurrence", text(stored));

  // The reporter's Extrude1 and Extrude2, saved with {C0, O1}: repaired to
  // the root, the targets as they were.
  QJsonObject saved = scope(target(QStringLiteral("C0"), QStringLiteral("O1")));
  saved.insert(QStringLiteral("initialize_on_cut"), true);
  QJsonObject repaired = saved;
  check(repairCutContext(repaired, linked), "a saved context at an occurrence of another component is repaired");
  QJsonObject expected = scope(target(QStringLiteral("C0"), QString()));
  expected.insert(QStringLiteral("initialize_on_cut"), true);
  check(repaired == expected, "the saved root context becomes the root's empty path", text(repaired));

  // Turned to Cut when the editor kept the stored scope (a deliberate one,
  // without `initialize_on_cut`): the repaired scope is the one built.
  QJsonObject chosen = scope(target(QStringLiteral("C0"), QStringLiteral("O1")));
  check(repairCutContext(chosen, linked) && chosen == scope(target(QStringLiteral("C0"), QString())),
        "a chosen scope's context is repaired for its Cut", text(chosen));

  // An explicit scope that included its own component at the bad context
  // (ownTargetAtContext, mitcad#4588): the own target moves with it, other
  // targets stay.
  QJsonObject own = scope(target(QStringLiteral("C0"), QStringLiteral("O1/O2")),
                          QJsonArray{target(QStringLiteral("C0"), QStringLiteral("O1/O2")),
                                     target(QStringLiteral("C3"), QStringLiteral("O4"))},
                          true);
  check(repairCutContext(own, assembly), "an explicit scope's bad context is repaired");
  check(own == scope(target(QStringLiteral("C0"), QString()),
                     QJsonArray{target(QStringLiteral("C0"), QString()), target(QStringLiteral("C3"), QStringLiteral("O4"))},
                     true),
        "the own target moves with the context, the others stay", text(own));

  // A sub-component's scope saved at its sub-component's path: the
  // component's occurrence on that path.
  QJsonObject nested = scope(target(QStringLiteral("C1"), QStringLiteral("O3/O5")));
  check(repairCutContext(nested, assembly) && nested == scope(target(QStringLiteral("C1"), QStringLiteral("O3"))),
        "a sub-component's context goes to its occurrence on the saved path", text(nested));

  // Unchanged: good contexts, a path the tree does not list, a component
  // placed nowhere, no scope.
  for (const QJsonObject& good : {scope(target(QStringLiteral("C0"), QString())),
                                  scope(target(QStringLiteral("C4"), QString())),
                                  scope(target(QStringLiteral("C1"), QStringLiteral("O3"))),
                                  scope(target(QStringLiteral("C2"), QStringLiteral("O1/O2"))),
                                  scope(target(QStringLiteral("C0"), QStringLiteral("O9"))), QJsonObject()}) {
    QJsonObject kept = good;
    check(!repairCutContext(kept, assembly) && kept == good, "a context to keep stays as it is", text(good));
  }
  return failures;
}

MITCAD_UNIT_TEST(cutContextTests);
