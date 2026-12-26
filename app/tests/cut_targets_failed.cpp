// SPDX-License-Identifier: MIT
// The Affected components row of a component where the cut's boolean failed
// (mitcad#5895, GitHub mitcad/Mitcad#1842): the row says so in plain words,
// the kernel's text without its `[placed: …]` tail, its coordinates or the
// row's name again, never "outside current cut", in the error colour; the
// pointer over it gives the places its reason names.
#include "UnitTests.hpp"
#include "framework/CutTargetsPanel.hpp"
#include "framework/Theme.hpp"

#include <cstdio>
#include <QAbstractItemView>
#include <QCoreApplication>
#include <QEvent>
#include <QHideEvent>
#include <QJsonArray>
#include <QJsonObject>
#include <QTreeWidget>

namespace {

// The failed boolean's reason as a model before mitcad#5895 gave it: the
// row's name, then the kernel's text with its tail.
const char* const kKernelText =
    "Cut produced an invalid shape: the tool body runs along a curved face of the body right on its seam, the "
    "line where the face's surface closes on itself, within a few times the geometry kernel's modelling tolerance "
    "of the face, and the geometry kernel cannot build the faces on both sides of that line; to build it, move "
    "the tool body about 0.1 mm off that line (with an offset or a sketch dimension of the feature) or turn it a "
    "little";
const char* const kTail =
    "\n[placed: {\"message\":\"x\",\"places\":[{\"kind\":\"point\",\"at\":[-19.349999999623467,4.5,0.0]}],"
    "\"detail\":\"the tool body lies within 1e-07 mm of the face's seam along part of its length\"}]";

QJsonObject failedRow(const QString& reason) {
  return {{QStringLiteral("component"), QStringLiteral("C2")},
          {QStringLiteral("occurrence"), QStringLiteral("O2")},
          {QStringLiteral("path_name"), QStringLiteral("Root / Housing")},
          {QStringLiteral("eligible"), false},
          {QStringLiteral("checked"), false},
          {QStringLiteral("intersects"), false},
          {QStringLiteral("failed"), true},
          {QStringLiteral("reason"), reason},
          {QStringLiteral("bodies"),
           QJsonArray{QJsonObject{{QStringLiteral("body"), QStringLiteral("F4.b0")}, {QStringLiteral("checked"), false}}}}};
}

int cutTargetsFailedTests() {
  int failures = 0;
  const auto check = [&failures](bool ok, const char* message) {
    if (!ok) {
      std::fprintf(stderr, "cut targets failed: %s\n", message);
      ++failures;
    }
  };
  const QString kernel = QString::fromUtf8(kKernelText);
  const QString tail = QString::fromUtf8(kTail);
  // The words: the tail and the row's name before it gone.
  check(mitcad::cutRowText(QStringLiteral("Root / Housing: ") + kernel + tail, QStringLiteral("Root / Housing")) ==
            kernel,
        "the old reason in plain words, without the row's name");
  check(mitcad::cutRowText(kernel + tail, QStringLiteral("Root / Housing")) == kernel, "the new reason in plain words");
  check(mitcad::cutRowText(QString(), QStringLiteral("Root / Housing")).isEmpty(), "no reason, no words");
  check(mitcad::cutRowText(QStringLiteral("Linked component: machined here"), QStringLiteral("Root / Housing")) ==
            QStringLiteral("Linked component: machined here"),
        "another reason as it is");

  for (const QString& reason : {QString(QStringLiteral("Root / Housing: ") + kernel + tail), QString(kernel + tail)}) {
    const QJsonObject scope{
        {QStringLiteral("context"),
         QJsonObject{{QStringLiteral("component"), QStringLiteral("C0")}, {QStringLiteral("occurrence"), QString()}}},
        {QStringLiteral("targets"), QJsonObject{{QStringLiteral("type"), QStringLiteral("automatic")}}}};
    const QJsonObject report{{QStringLiteral("rows"), QJsonArray{failedRow(reason)}},
                             {QStringLiteral("selected_components"), 0},
                             {QStringLiteral("selected_bodies"), 0}};
    mitcad::CutTargetsPanel panel;
    auto* tree = panel.findChild<QTreeWidget*>(QStringLiteral("cut_targets_list"));
    check(tree != nullptr, "the list");
    if (tree == nullptr) {
      return failures;
    }
    QJsonArray hovered;
    int hovers = 0;
    QObject::connect(&panel, &mitcad::CutTargetsPanel::placesHovered, &panel,
                     [&hovered, &hovers](const QJsonArray& places) {
                       hovered = places;
                       ++hovers;
                     });
    panel.setScope(scope);
    panel.setPreview(report);
    check(tree->topLevelItemCount() == 1, "one row");
    if (tree->topLevelItemCount() != 1) {
      return failures;
    }
    QTreeWidgetItem* item = tree->topLevelItem(0);
    const QString text = item->text(0);
    check(!text.contains(QStringLiteral("[placed")), "no placed tail");
    check(!text.contains(QStringLiteral("19.34")) && !text.contains(QStringLiteral("e-07")), "no coordinates");
    check(text.count(QStringLiteral("Root / Housing")) == 1, "the row's name once");
    check(!text.contains(QStringLiteral("outside current cut")), "not outside the cut");
    check(text.startsWith(QStringLiteral("Root / Housing — the cut failed here\n")), "marked failed");
    check(text.endsWith(QStringLiteral("or turn it a little")), "what to do last");
    check(item->foreground(0).color() == mitcad::errorColor(panel.palette()), "in the error colour");
    check(!item->icon(0).isNull(), "with the error icon");
    // The pointer over it: the reason's places; leaving: none.
    emit tree->entered(tree->model()->index(0, 0));
    check(hovers == 1 && hovered.size() == 1 &&
              hovered.at(0).toObject().value(QStringLiteral("kind")).toString() == QStringLiteral("point"),
          "the pointer over the row gives its places");
    QEvent leave(QEvent::Leave);
    QCoreApplication::sendEvent(tree->viewport(), &leave);
    check(hovered.isEmpty(), "leaving gives none");
    // The panel hidden while the pointer is over the row: none either.
    emit tree->entered(tree->model()->index(0, 0));
    check(hovered.size() == 1, "the pointer over the row again gives its places");
    QHideEvent hide;
    QCoreApplication::sendEvent(&panel, &hide);
    check(hovered.isEmpty(), "a hidden panel gives none");
  }
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(cutTargetsFailedTests);
