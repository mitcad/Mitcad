// SPDX-License-Identifier: MIT
// What a sketch lies on, in words (mitcad#4296, GitHub mitcad/Mitcad#1456):
// sketchPlaneText's line for the Browser's sketch tooltip, the Timeline's
// tooltip, the idle card and the Sketch Palette. An origin plane of the
// root and of a component, a construction plane, a face of a body in the
// sketch's component and in another one (linked, mitcad#100), a curved
// (developed, mitcad#1768) face, a body and a plane that are gone (marked
// lost), Redefine Sketch Plane's placement where it is not zero, and a 3D
// sketch and another feature without a line. No uid, occurrence path or
// topological name in any text.
#include "UnitTests.hpp"
#include "browser/DocumentSnapshot.hpp"
#include "framework/Selection.hpp"

#include <cstdio>
#include <utility>

#include <QJsonObject>
#include <QRegularExpression>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "sketch_plane_text.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

mitcad::DocumentSnapshot::Feature feature(const char* uid, const char* name, const char* type,
                                          const char* component) {
  mitcad::DocumentSnapshot::Feature made;
  made.uid = QString::fromLatin1(uid);
  made.name = QString::fromLatin1(name);
  made.type = QString::fromLatin1(type);
  made.component = QString::fromLatin1(component);
  return made;
}

mitcad::DocumentSnapshot::Occurrence occurrence(const char* uid, const char* name, const char* path,
                                                const char* component) {
  mitcad::DocumentSnapshot::Occurrence made;
  made.uid = QString::fromLatin1(uid);
  made.name = QString::fromLatin1(name);
  made.path = QString::fromLatin1(path);
  made.component = QString::fromLatin1(component);
  return made;
}

// A design: the root with Sketch1, Plane1 and an assembly Group:1 of
// Bracket:1 (Sketch2) and Plate:1 (Extrude1's Body1, Sketch4); a 3D sketch
// in the root.
mitcad::DocumentSnapshot design() {
  mitcad::DocumentSnapshot snapshot;
  for (const auto& [uid, name] : {std::pair{"C0", "Root"}, std::pair{"C1", "Bracket"}, std::pair{"C2", "Plate"},
                                  std::pair{"C3", "Group"}}) {
    mitcad::DocumentSnapshot::Component component;
    component.uid = QString::fromLatin1(uid);
    component.name = QString::fromLatin1(name);
    snapshot.components.append(component);
  }
  mitcad::DocumentSnapshot::Occurrence group = occurrence("O1", "Group:1", "O1", "C3");
  group.children.append(occurrence("O2", "Bracket:1", "O1/O2", "C1"));
  group.children.append(occurrence("O3", "Plate:1", "O1/O3", "C2"));
  snapshot.occurrences.append(group);
  snapshot.features.append(feature("F1", "Sketch1", "sketch", "C0"));
  snapshot.features.append(feature("F2", "Extrude1", "extrude", "C2"));
  snapshot.features.append(feature("F3", "Plane1", "construction_plane", "C0"));
  snapshot.features.append(feature("F4", "Sketch2", "sketch", "C1"));
  snapshot.features.append(feature("F5", "Sketch3", "spatial_sketch", "C0"));
  snapshot.features.append(feature("F6", "Sketch4", "sketch", "C2"));
  mitcad::DocumentSnapshot::Body body;
  body.uid = QStringLiteral("F2.b0");
  body.name = QStringLiteral("Body1");
  body.component = QStringLiteral("C2");
  snapshot.bodies.insert(body.uid, body);
  return snapshot;
}

QJsonObject sketchOn(const QJsonValue& plane) {
  QJsonObject definition{{QStringLiteral("type"), QStringLiteral("sketch")}};
  if (!plane.isUndefined()) {
    definition.insert(QStringLiteral("plane"), plane);
  }
  return definition;
}

QJsonObject faceOf(const char* body, bool developed = false) {
  QJsonObject face{{QStringLiteral("face"), QStringLiteral("F2:end(r{c1})")},
                   {QStringLiteral("body"), QString::fromLatin1(body)}};
  if (developed) {
    face.insert(QStringLiteral("developed"), QJsonObject{{QStringLiteral("angle"), 0.5}});
  }
  return face;
}

// No uid ("F2", "C1", "O1", "F2.b0"), occurrence path or topological name.
bool inWords(const QString& text) {
  static const QRegularExpression ids(QStringLiteral("\\b[FCO]\\d+\\b|\\.b\\d|/|\\(|\\{|:end"));
  return !ids.match(text).hasMatch();
}

} // namespace

int sketchPlaneTextTests() {
  using mitcad::sketchPlaneText;
  using mitcad::SketchPlaneText;
  const mitcad::DocumentSnapshot snapshot = design();
  QStringList texts;
  const auto text = [&](const QJsonObject& definition, const char* sketch) {
    const SketchPlaneText plane = sketchPlaneText(definition, QString::fromLatin1(sketch), snapshot);
    texts << plane.text;
    return plane;
  };

  // An origin plane of the root, also when the definition leaves it out
  // (the default XY).
  SketchPlaneText plane = text(sketchOn(QStringLiteral("xy")), "F1");
  CHECK(plane.text == QStringLiteral("On: XY plane of Origin"));
  CHECK(!plane.lost);
  CHECK(text(sketchOn(QJsonValue::Undefined), "F1").text == QStringLiteral("On: XY plane of Origin"));
  CHECK(text(sketchOn(QStringLiteral("yz")), "F1").text == QStringLiteral("On: YZ plane of Origin"));

  // An origin plane of a sketch's component not in the root: its
  // occurrence's name.
  CHECK(text(sketchOn(QStringLiteral("xz")), "F4").text == QStringLiteral("On: XZ plane of Bracket:1's Origin"));
  // Another component's origin plane, linked: the occurrence it was picked
  // at.
  QJsonObject linkedOrigin = sketchOn(QStringLiteral("xy"));
  linkedOrigin.insert(QStringLiteral("plane_link"),
                      QJsonObject{{QStringLiteral("source"), QStringLiteral("O1/O3")},
                                  {QStringLiteral("target"), QString()}});
  CHECK(text(linkedOrigin, "F1").text == QStringLiteral("On: XY plane of Plate:1's Origin"));

  // A construction plane by its name.
  CHECK(text(sketchOn(QStringLiteral("F3")), "F1").text == QStringLiteral("On: Plane1"));

  // A face of a body of the sketch's own component, and a curved one.
  plane = text(sketchOn(faceOf("F2.b0")), "F6");
  CHECK(plane.text == QStringLiteral("On: a face of Body1"));
  CHECK(!plane.lost);
  CHECK(text(sketchOn(faceOf("F2.b0", true)), "F6").text == QStringLiteral("On: a curved face of Body1"));

  // A face of a body in another component, linked (mitcad#100): with the
  // path of names it was picked at.
  QJsonObject linkedFace = sketchOn(faceOf("F2.b0"));
  linkedFace.insert(QStringLiteral("plane_link"),
                    QJsonObject{{QStringLiteral("source"), QStringLiteral("O1/O3")},
                                {QStringLiteral("target"), QStringLiteral("O1/O2")}});
  CHECK(text(linkedFace, "F4").text == QStringLiteral("On: a face of Body1 in Group:1 › Plate:1"));

  // A body that is gone, and a construction plane that is gone: lost.
  plane = text(sketchOn(faceOf("F9.b0")), "F1");
  CHECK(plane.text == QStringLiteral("On: a face that is gone"));
  CHECK(plane.lost);
  plane = text(sketchOn(faceOf("F9.b0", true)), "F1");
  CHECK(plane.text == QStringLiteral("On: a curved face that is gone"));
  CHECK(plane.lost);
  plane = text(sketchOn(QStringLiteral("F8")), "F1");
  CHECK(plane.text == QStringLiteral("On: a plane that is gone"));
  CHECK(plane.lost);

  // Redefine Sketch Plane's placement (mitcad#787): the values that are not
  // zero, as their parameters' expressions, and the flip.
  QJsonObject placed = sketchOn(QStringLiteral("xy"));
  placed.insert(QStringLiteral("placement"),
                QJsonObject{{QStringLiteral("offset"), QStringLiteral("d1")},
                            {QStringLiteral("x"), QStringLiteral("d3")},
                            {QStringLiteral("angle"), QStringLiteral("d2")},
                            {QStringLiteral("flip"), true}});
  const auto expression = [](const QJsonValue& value) {
    const QString name = value.toString();
    return name == QLatin1String("d1")   ? QStringLiteral("5 mm")
           : name == QLatin1String("d2") ? QStringLiteral("30 deg")
                                         : QStringLiteral("0 mm");
  };
  plane = sketchPlaneText(placed, QStringLiteral("F1"), snapshot, expression);
  texts << plane.text;
  CHECK(plane.text == QStringLiteral("On: XY plane of Origin, offset 5 mm, angle 30 deg, flipped"));
  // Without a value's text: a number as stored.
  QJsonObject numbers = sketchOn(QStringLiteral("F3"));
  numbers.insert(QStringLiteral("placement"),
                 QJsonObject{{QStringLiteral("y"), 2.5}, {QStringLiteral("offset"), 0}});
  CHECK(text(numbers, "F1").text == QStringLiteral("On: Plane1, y 2.5"));
  // A curved face takes no placement (mitcad#1768).
  QJsonObject developed = sketchOn(faceOf("F2.b0", true));
  developed.insert(QStringLiteral("placement"), QJsonObject{{QStringLiteral("offset"), 5}});
  CHECK(text(developed, "F6").text == QStringLiteral("On: a curved face of Body1"));

  // A 3D sketch has no plane; another feature has none either.
  plane = text(QJsonObject{{QStringLiteral("type"), QStringLiteral("spatial_sketch")}}, "F5");
  CHECK(plane.text.isEmpty());
  CHECK(!plane.lost);
  CHECK(text(QJsonObject{}, "F5").text.isEmpty());
  CHECK(text(QJsonObject{{QStringLiteral("type"), QStringLiteral("extrude")}}, "F2").text.isEmpty());

  // In words: never a uid, a path or a topological name.
  for (const QString& shown : std::as_const(texts)) {
    if (!inWords(shown)) {
      std::fprintf(stderr, "sketch_plane_text.cpp: not in words: %s\n", qPrintable(shown));
      ++failures;
    }
  }
  return failures;
}
MITCAD_UNIT_TEST(sketchPlaneTextTests);
