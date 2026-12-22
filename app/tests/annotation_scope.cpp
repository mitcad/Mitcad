// SPDX-License-Identifier: MIT
// Annotations scoped to the model view (mitcad#3248, GitHub
// mitcad/Mitcad#891): annotationsInView leaves out those on bodies the view
// does not show (the model's `geometry_hidden`) and, while a feature's edit
// is open, those of other features, showing the edited feature's as they
// were drawn when the edit began; those on no feature stay, and every light
// bulb decides as before.
#include "UnitTests.hpp"
#include "view/MeasurementDrawing.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "annotation_scope.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QStringList namesOf(const QJsonArray& annotations) {
  QStringList names;
  for (const QJsonValue& value : annotations) {
    names << value.toObject().value(QStringLiteral("name")).toString();
  }
  return names;
}

// A note as the `annotations` query lists it, on the features named.
QJsonObject note(const QString& name, const QStringList& features) {
  return QJsonObject{{QStringLiteral("name"), name},
                     {QStringLiteral("kind"), QStringLiteral("note")},
                     {QStringLiteral("visible"), true},
                     {QStringLiteral("features"), QJsonArray::fromStringList(features)},
                     {QStringLiteral("drawing"), QJsonObject{{QStringLiteral("align"), QStringLiteral("start")}}}};
}

// The same, rolled back with a feature after the timeline marker.
QJsonObject rolledBack(QJsonObject annotation) {
  annotation.remove(QStringLiteral("drawing"));
  annotation.insert(QStringLiteral("error"), QStringLiteral("a pick is not there"));
  annotation.insert(QStringLiteral("rolled_back"), true);
  return annotation;
}

QJsonObject hiddenGeometry(QJsonObject annotation) {
  annotation.insert(QStringLiteral("geometry_hidden"), true);
  return annotation;
}

} // namespace

int annotationScopeTests() {
  using namespace mitcad;
  const QJsonObject note1 = note(QStringLiteral("Note1"), {QStringLiteral("F2")});
  const QJsonObject note2 = note(QStringLiteral("Note2"), {QStringLiteral("F4")});
  const QJsonObject gap = note(QStringLiteral("Gap"), {QStringLiteral("F2"), QStringLiteral("F4")});
  const QJsonObject planes = note(QStringLiteral("Planes"), {});

  // Outside an edit, everything shown: the document-wide overview.
  const QJsonArray all{note1, note2, gap, planes};
  CHECK(namesOf(annotationsInView(all, AnnotationScope{})) ==
        QStringList({QStringLiteral("Note1"), QStringLiteral("Note2"), QStringLiteral("Gap"),
                     QStringLiteral("Planes")}));

  // Body2 hidden or isolated out: its note and the dimension across both
  // bodies go; back when the model says the bodies are shown again.
  const QJsonArray body2Hidden{note1, hiddenGeometry(note2), hiddenGeometry(gap), planes};
  CHECK(namesOf(annotationsInView(body2Hidden, AnnotationScope{})) ==
        QStringList({QStringLiteral("Note1"), QStringLiteral("Planes")}));

  // A note's own light bulb is left to measurementDisplays: kept here, as
  // it is.
  QJsonObject note1Off = note1;
  note1Off.insert(QStringLiteral("visible"), false);
  const QJsonArray scoped = annotationsInView(QJsonArray{note1Off}, AnnotationScope{});
  CHECK(scoped.size() == 1 && !scoped.at(0).toObject().value(QStringLiteral("visible")).toBool(true));

  // Body2's extrusion (F4) edited: the timeline rolled back to just before
  // it, its annotations rolled back. Its note and the dimension shown as
  // they were when the edit began, Body1's note left out, the origin's
  // annotation kept.
  const QJsonArray editing{note1, rolledBack(note2), rolledBack(gap), planes};
  const AnnotationScope editF4{QStringLiteral("F4"), all};
  const QJsonArray inEdit = annotationsInView(editing, editF4);
  CHECK(namesOf(inEdit) == QStringList({QStringLiteral("Note2"), QStringLiteral("Gap"), QStringLiteral("Planes")}));
  for (const QJsonValue& value : inEdit) {
    CHECK(!value.toObject().contains(QStringLiteral("error")));
    CHECK(!value.toObject().value(QStringLiteral("rolled_back")).toBool());
  }

  // Its light bulb switched off during the edit: that one decides.
  QJsonObject note2Off = rolledBack(note2);
  note2Off.insert(QStringLiteral("visible"), false);
  const QJsonArray offInEdit = annotationsInView(QJsonArray{note2Off}, editF4);
  CHECK(offInEdit.size() == 1 && !offInEdit.at(0).toObject().value(QStringLiteral("visible")).toBool(true));

  // Broken before the edit began, or not listed then: nothing to show.
  CHECK(annotationsInView(QJsonArray{rolledBack(note2)}, AnnotationScope{QStringLiteral("F4"), QJsonArray{}}).isEmpty());
  CHECK(annotationsInView(QJsonArray{rolledBack(note2)},
                          AnnotationScope{QStringLiteral("F4"), QJsonArray{rolledBack(note2)}})
            .isEmpty());

  // Its body hidden before the edit began: still not shown.
  CHECK(annotationsInView(QJsonArray{rolledBack(note2)},
                          AnnotationScope{QStringLiteral("F4"), QJsonArray{hiddenGeometry(note2)}})
            .isEmpty());

  // Body1's extrusion (F2) edited, nothing of it rolled back: its note as
  // it is now, Body2's left out, the dimension across both kept.
  CHECK(namesOf(annotationsInView(all, AnnotationScope{QStringLiteral("F2"), all})) ==
        QStringList({QStringLiteral("Note1"), QStringLiteral("Gap"), QStringLiteral("Planes")}));

  // The edit ended: the normal model view again, from the same list.
  CHECK(namesOf(annotationsInView(all, AnnotationScope{})).size() == 4);

  // A note on a sketch's construction line (mitcad#5780): hidden with the
  // sketch outside its editing, its own light bulb kept; while the sketch
  // is open drawn live, as the sketch is now, also when the sketch's light
  // bulb is off and also over a feature's edit, never a snapshot from
  // before the edit.
  QJsonObject onSketch = note(QStringLiteral("Explained"), {QStringLiteral("F1")});
  const QJsonArray sketchHidden{note1, hiddenGeometry(onSketch)};
  CHECK(namesOf(annotationsInView(sketchHidden, AnnotationScope{})) == QStringList({QStringLiteral("Note1")}));
  AnnotationScope sketchOpen;
  sketchOpen.openSketch = QStringLiteral("F1");
  CHECK(namesOf(annotationsInView(sketchHidden, sketchOpen)) ==
        QStringList({QStringLiteral("Note1"), QStringLiteral("Explained")}));
  QJsonObject live = onSketch;
  live.insert(QStringLiteral("drawing"), QJsonObject{{QStringLiteral("align"), QStringLiteral("live")}});
  QJsonObject before = onSketch;
  before.insert(QStringLiteral("drawing"), QJsonObject{{QStringLiteral("align"), QStringLiteral("before")}});
  AnnotationScope sketchEdited{QStringLiteral("F1"), QJsonArray{before}};
  sketchEdited.openSketch = QStringLiteral("F1");
  const QJsonArray drawnLive = annotationsInView(QJsonArray{live}, sketchEdited);
  CHECK(drawnLive.size() == 1 && drawnLive.at(0)
                                         .toObject()
                                         .value(QStringLiteral("drawing"))
                                         .toObject()
                                         .value(QStringLiteral("align"))
                                         .toString() == QStringLiteral("live"));
  // Another sketch open: the note goes with its own sketch's light bulb.
  sketchOpen.openSketch = QStringLiteral("F7");
  CHECK(namesOf(annotationsInView(sketchHidden, sketchOpen)) == QStringList({QStringLiteral("Note1")}));
  return failures;
}
MITCAD_UNIT_TEST(annotationScopeTests);
