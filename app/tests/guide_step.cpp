// SPDX-License-Identifier: MIT
// The in-app tutorials' guide steps (mitcad#2012, tutorials/GuideStep): a
// step read from its JSON and refused with the reason, the commands it
// allows (its own, the ones it names, Leave Tutorial, the camera's unless
// navigation is off), its picks and the values that complete it; the
// toolbar's places and their done conditions (mitcad#2370).
#include "UnitTests.hpp"
#include "tutorials/GuideStep.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "guide_step.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonObject json(const char* text) { return QJsonDocument::fromJson(QByteArray(text)).object(); }

GuideStep parsed(const char* text, QString* error = nullptr) {
  QString reason;
  GuideStep step = GuideStep::parse(json(text), &reason);
  if (error != nullptr) {
    *error = reason;
  }
  return step;
}

void commandSteps() {
  QString error;
  const GuideStep step = parsed(R"({"id": "sketch", "text": "Start a sketch.",
                                   "target": {"command": "sketch.create"},
                                   "done": {"started": "sketch.create"}})",
                                &error);
  CHECK(error.isEmpty());
  CHECK(step.id == QStringLiteral("sketch"));
  CHECK(step.target == GuideStep::Target::Command);
  CHECK(step.targetName == QStringLiteral("sketch.create"));
  CHECK(step.done == GuideStep::Done::Started);
  CHECK(step.commands() == QStringList{QStringLiteral("sketch.create")});
  CHECK(step.allowsCommand(QStringLiteral("sketch.create")));
  CHECK(!step.allowsCommand(QStringLiteral("solid.fillet")));
  CHECK(step.allowsCommand(QStringLiteral("help.leave_tutorial")));
  CHECK(step.allowsCommand(QStringLiteral("view.home"))); // navigation by default
  CHECK(!step.takesPicks());
  // Back to JSON and read again: the same step.
  const GuideStep again = GuideStep::parse(step.toJson(), &error);
  CHECK(error.isEmpty());
  CHECK(again.toJson() == step.toJson());

  const GuideStep held = parsed(R"({"text": "Extrude it.", "target": {"command": "solid.extrude"},
                                   "done": {"command": "solid.extrude"}, "navigation": false,
                                   "allow": ["edit.undo"]})",
                                &error);
  CHECK(error.isEmpty());
  CHECK(held.id == QStringLiteral("step"));
  CHECK(held.done == GuideStep::Done::Finished);
  CHECK(held.allowsCommand(QStringLiteral("edit.undo")));
  CHECK(!held.allowsCommand(QStringLiteral("view.home")));
  CHECK(!held.toJson().value(QStringLiteral("navigation")).toBool(true));
  CHECK(held.commands() == QStringList{QStringLiteral("solid.extrude")});
}

void inputAndPickSteps() {
  QString error;
  const GuideStep value = parsed(R"({"text": "Type 20 mm.", "target": {"input": "distance"},
                                    "done": {"input": "distance", "value": "20 mm"}})",
                                 &error);
  CHECK(error.isEmpty());
  CHECK(value.target == GuideStep::Target::Input);
  CHECK(value.done == GuideStep::Done::Value);
  CHECK(value.doneName == QStringLiteral("distance"));
  CHECK(value.commands().isEmpty());
  CHECK(guideValueMatches(QStringLiteral("20"), value.value));
  CHECK(guideValueMatches(QStringLiteral(" 20 MM"), value.value));
  CHECK(guideValueMatches(QStringLiteral("20mm"), value.value));
  CHECK(!guideValueMatches(QStringLiteral("2"), value.value));
  CHECK(!guideValueMatches(QStringLiteral("200"), value.value));
  CHECK(!guideValueMatches(QString(), value.value));
  CHECK(!guideValueMatches(QStringLiteral("20 in"), value.value));
  CHECK(guideValueMatches(QStringLiteral("20\u00a0mm"), value.value));
  CHECK(guideValueMatches(QStringLiteral("20.0 mm"), value.value));
  CHECK(guideValueMatches(QStringLiteral("20,0"), value.value));

  const GuideStep pick = parsed(R"({"text": "Pick the top face.", "target": {"view": "face"},
                                   "done": {"pick": ["face"]}})",
                                &error);
  CHECK(error.isEmpty());
  CHECK(pick.takesPicks());
  CHECK(pick.pickMatches(QStringLiteral("face")));
  CHECK(!pick.pickMatches(QStringLiteral("edge")));
  const GuideStep any = parsed(R"({"text": "Pick a row.", "target": {"browser": "Sketch1"},
                                  "done": {"pick": true}})",
                               &error);
  CHECK(error.isEmpty());
  CHECK(any.target == GuideStep::Target::Browser);
  CHECK(any.pickMatches(QStringLiteral("sketch")));
}

void modeSteps() {
  QString error;
  const GuideStep sketch = parsed(R"({"id": "sketch", "text": "Click Create Sketch, then a plane.",
                                     "target": {"command": "sketch.create"}, "done": {"mode": "sketch"}})",
                                  &error);
  CHECK(error.isEmpty());
  CHECK(sketch.done == GuideStep::Done::Mode);
  CHECK(sketch.doneName == QStringLiteral("sketch"));
  CHECK(sketch.commands() == QStringList{QStringLiteral("sketch.create")});
  CHECK(GuideStep::parse(sketch.toJson(), &error).toJson() == sketch.toJson());
  CHECK(parsed(R"({"text": "x", "target": {"command": "a"}, "done": {"mode": "drawing"}})", &error).id.isEmpty());
  CHECK(error.contains(QStringLiteral("pick_plane")));
}

// The toolbar's places (mitcad#2370): the workspace selector opened, a
// workspace chosen, a tab activated, the timeline without done.
void toolbarSteps() {
  QString error;
  const GuideStep selector = parsed(R"({"id": "selector", "text": "Click the workspace selector.",
                                       "target": {"workspace_selector": true},
                                       "done": {"opened": "workspace_selector"}})",
                                    &error);
  CHECK(error.isEmpty());
  CHECK(selector.target == GuideStep::Target::WorkspaceSelector);
  CHECK(selector.targetName.isEmpty());
  CHECK(selector.done == GuideStep::Done::Opened);
  CHECK(selector.doneName == QLatin1String(kGuideWorkspaceSelector));
  CHECK(selector.commands().isEmpty());
  CHECK(!selector.takesPicks());
  CHECK(GuideStep::parse(selector.toJson(), &error).toJson() == selector.toJson());

  const GuideStep workspace = parsed(R"({"id": "design", "text": "Choose Design.",
                                        "target": {"workspace": " Design "}, "done": {"chosen": "Design"}})",
                                     &error);
  CHECK(error.isEmpty());
  CHECK(workspace.target == GuideStep::Target::Workspace);
  CHECK(workspace.targetName == QStringLiteral("Design")); // MainWindow resolves it to DESIGN
  CHECK(workspace.done == GuideStep::Done::Chosen);
  CHECK(workspace.doneName == QStringLiteral("Design"));
  CHECK(workspace.commands().isEmpty());
  CHECK(GuideStep::parse(workspace.toJson(), &error).toJson() == workspace.toJson());

  const GuideStep tab = parsed(R"({"text": "Open the Surface tab.", "target": {"tab": "Surface"},
                                  "done": {"activated": "Surface"}, "allow": ["view.fit"]})",
                               &error);
  CHECK(error.isEmpty());
  CHECK(tab.target == GuideStep::Target::Tab);
  CHECK(tab.done == GuideStep::Done::Activated);
  CHECK(tab.doneName == QStringLiteral("Surface"));
  CHECK(tab.allowsCommand(QStringLiteral("view.fit")));
  CHECK(!tab.allowsCommand(QStringLiteral("solid.extrude")));
  CHECK(GuideStep::parse(tab.toJson(), &error).toJson() == tab.toJson());
  CHECK(tab.toJson().value(QStringLiteral("allow")).toArray() == QJsonArray{QStringLiteral("view.fit")});

  // A place to point at: no done, ended by the page.
  const GuideStep timeline = parsed(R"({"id": "timeline", "text": "This is the timeline.",
                                       "target": {"timeline": true}})",
                                    &error);
  CHECK(error.isEmpty());
  CHECK(timeline.target == GuideStep::Target::Timeline);
  CHECK(timeline.done == GuideStep::Done::None);
  CHECK(timeline.commands().isEmpty());
  CHECK(!timeline.toJson().contains(QStringLiteral("done")));
  CHECK(timeline.toJson().value(QStringLiteral("target")).toObject().value(QStringLiteral("timeline")).toBool());
  CHECK(GuideStep::parse(timeline.toJson(), &error).toJson() == timeline.toJson());
  // Any target may go without done; a timeline step may have one.
  CHECK(parsed(R"({"text": "x", "target": {"command": "solid.extrude"}})", &error).done == GuideStep::Done::None);
  CHECK(parsed(R"({"text": "x", "target": {"timeline": true}, "done": {"mode": "sketch"}})", &error).done ==
        GuideStep::Done::Mode);

  // Refused: the selector and the timeline are true, a workspace and a tab
  // are names, opened names the selector, done is an object.
  CHECK(parsed(R"({"text": "x", "target": {"workspace_selector": "Design"}})", &error).id.isEmpty());
  CHECK(error.contains(QStringLiteral("workspace_selector is true")));
  CHECK(parsed(R"({"text": "x", "target": {"timeline": false}})", &error).id.isEmpty());
  CHECK(parsed(R"({"text": "x", "target": {"workspace": ""}, "done": {"chosen": "Design"}})", &error).id.isEmpty());
  CHECK(parsed(R"({"text": "x", "target": {"tab": 3}, "done": {"activated": "Solid"}})", &error).id.isEmpty());
  CHECK(parsed(R"({"text": "x", "target": {"workspace_selector": true}, "done": {"opened": "menu"}})", &error)
            .id.isEmpty());
  CHECK(error.contains(QStringLiteral("workspace_selector")));
  CHECK(parsed(R"({"text": "x", "target": {"tab": "Solid"}, "done": {"activated": ""}})", &error).id.isEmpty());
  CHECK(parsed(R"({"text": "x", "target": {"tab": "Solid"}, "done": "Solid"})", &error).id.isEmpty());
  CHECK(error.contains(QStringLiteral("object")));
  CHECK(parsed(R"({"text": "x", "target": {"tab": "Solid", "timeline": true}})", &error).id.isEmpty());
  CHECK(error.contains(QStringLiteral("exactly one")));
}

// A step done by a navigation of the view (mitcad#2369).
void navigateSteps() {
  QString error;
  const GuideStep orbit = parsed(R"({"id": "orbit", "text": "Orbit the view.", "target": {"view": true},
                                    "done": {"navigate": "orbit"}})",
                                 &error);
  CHECK(error.isEmpty());
  CHECK(orbit.done == GuideStep::Done::Navigate);
  CHECK(orbit.doneName == QStringLiteral("orbit"));
  CHECK(orbit.navigation);
  CHECK(orbit.commands().isEmpty());
  CHECK(orbit.toJson().value(QStringLiteral("done")).toObject().value(QStringLiteral("navigate")).toString() ==
        QStringLiteral("orbit"));
  CHECK(GuideStep::parse(orbit.toJson(), &error).toJson() == orbit.toJson());
  for (const char* text : {R"({"text": "x", "target": {"view": true}, "done": {"navigate": "pan"}})",
                           R"({"text": "x", "target": {"command": "a"}, "done": {"navigate": "zoom"}})"}) {
    CHECK(!parsed(text, &error).id.isEmpty());
  }
  CHECK(guideNavigationActions() ==
        (QStringList{QStringLiteral("orbit"), QStringLiteral("pan"), QStringLiteral("zoom")}));
  CHECK(parsed(R"({"text": "x", "target": {"view": true}, "done": {"navigate": "roll"}})", &error).id.isEmpty());
  CHECK(error.contains(QStringLiteral("orbit, pan, zoom")));
  CHECK(parsed(R"({"text": "x", "target": {"view": true}, "done": {"navigate": "orbit"}, "navigation": false})",
               &error)
            .id.isEmpty());
  CHECK(error.contains(QStringLiteral("navigation")));
  CHECK(parsed(R"({"text": "x", "target": {"view": true}, "done": {"navigate": "orbit", "value": "1"}})", &error)
            .id.isEmpty());
  // The arrow keys' turns are the camera's commands, allowed with navigation.
  CHECK(orbit.allowsCommand(QStringLiteral("view.turn_left")));
  CHECK(orbit.allowsCommand(QStringLiteral("view.turn_down")));
  CHECK(!orbit.allowsCommand(QStringLiteral("sketch.create")));
}

void refusals() {
  QString error;
  CHECK(parsed(R"({"target": {"command": "a"}, "done": {"command": "a"}})", &error).id.isEmpty());
  CHECK(error.contains(QStringLiteral("text")));
  CHECK(parsed(R"({"text": "x", "target": {"command": "a", "input": "b"}, "done": {"command": "a"}})", &error)
            .id.isEmpty());
  CHECK(error.contains(QStringLiteral("exactly one")));
  CHECK(parsed(R"({"text": "x", "target": {"command": "a"}, "done": {}})", &error).id.isEmpty());
  CHECK(parsed(R"({"text": "x", "target": {"view": "wall"}, "done": {"pick": true}})", &error).id.isEmpty());
  CHECK(error.contains(QStringLiteral("wall")));
  CHECK(parsed(R"({"text": "x", "target": {"input": "d"}, "done": {"input": "d"}})", &error).id.isEmpty());
  CHECK(parsed(R"({"text": "x", "target": {"command": "a"}, "done": {"command": "a"}, "at": [10, 20]})", &error)
            .id.isEmpty());
  CHECK(error.contains(QStringLiteral("\"at\"")));
  CHECK(parsed(R"({"text": "x", "target": {"command": "a"}, "done": {"command": "a"}, "navigation": "no"})", &error)
            .id.isEmpty());
  CHECK(parsed(R"({"text": "x", "target": {"command": "a"}, "done": {"command": "a"}, "allow": "b"})", &error)
            .id.isEmpty());
}

// "hold": true (mitcad#2368): read and written back; while held only Leave
// Tutorial and the camera's commands run, not the step's own nor the ones it
// allows.
void holdSteps() {
  QString error;
  const GuideStep held = parsed(R"({"id": "tool", "text": "Pick the rectangle tool.",
                                   "target": {"command": "sketch.rectangle"},
                                   "done": {"command": "sketch.rectangle"}, "allow": ["edit.undo"],
                                   "hold": true})",
                                &error);
  CHECK(error.isEmpty());
  CHECK(held.hold);
  CHECK(held.toJson().value(QStringLiteral("hold")).toBool());
  CHECK(GuideStep::parse(held.toJson(), &error).toJson() == held.toJson());
  CHECK(held.allowsCommand(QStringLiteral("sketch.rectangle")));
  CHECK(!held.allowsCommandWhileHeld(QStringLiteral("sketch.rectangle")));
  CHECK(!held.allowsCommandWhileHeld(QStringLiteral("edit.undo")));
  CHECK(!held.allowsCommandWhileHeld(QStringLiteral("solid.extrude")));
  CHECK(held.allowsCommandWhileHeld(QStringLiteral("help.leave_tutorial")));
  CHECK(held.allowsCommandWhileHeld(QStringLiteral("view.fit")));

  const GuideStep still = parsed(R"({"text": "x", "target": {"command": "a"}, "done": {"command": "a"},
                                    "navigation": false, "hold": true})",
                                 &error);
  CHECK(error.isEmpty());
  CHECK(!still.allowsCommandWhileHeld(QStringLiteral("view.fit")));
  CHECK(still.allowsCommandWhileHeld(QStringLiteral("help.leave_tutorial")));

  // No hold by default, and none written.
  const GuideStep plain = parsed(R"({"text": "x", "target": {"command": "a"}, "done": {"command": "a"}})", &error);
  CHECK(error.isEmpty());
  CHECK(!plain.hold);
  CHECK(!plain.toJson().contains(QStringLiteral("hold")));
  CHECK(parsed(R"({"text": "x", "target": {"command": "a"}, "done": {"command": "a"}, "hold": "yes"})", &error)
            .id.isEmpty());
  CHECK(error.contains(QStringLiteral("hold")));
}

// The learner's sketch input (mitcad#2440): a plane as target and done, a
// drawing tool's point by its snap or its coordinates, a value box's value;
// each read, written back and refused with the reason.
void sketchInputSteps() {
  QString error;
  const GuideStep plane = parsed(R"({"id": "plane", "text": "Pick the XY plane.", "target": {"plane": "XY"},
                                    "done": {"plane": "xy"}, "allow": ["sketch.create"]})",
                                 &error);
  CHECK(error.isEmpty());
  CHECK(plane.target == GuideStep::Target::Plane);
  CHECK(plane.done == GuideStep::Done::Plane);
  CHECK(plane.takesPicks());
  CHECK(plane.plane() == QStringLiteral("XY"));
  CHECK(plane.planeMatches({QStringLiteral("xy")}));
  CHECK(!plane.planeMatches({QStringLiteral("xz")}));
  CHECK(!plane.planeMatches({QStringLiteral("face"), QStringLiteral("F2:top")}));
  CHECK(plane.allowsCommand(QStringLiteral("sketch.create")));
  CHECK(GuideStep::parse(plane.toJson(), &error).toJson() == plane.toJson());
  CHECK(plane.toJson().value(QStringLiteral("done")).toObject().value(QStringLiteral("plane")).toString() ==
        QStringLiteral("xy"));
  // A construction plane by its name or uid, any face, a face by its
  // reference; no plane named: any plane.
  const GuideStep named = parsed(R"({"text": "x", "target": {"command": "sketch.create"},
                                    "done": {"plane": "Plane1"}})",
                                 &error);
  CHECK(error.isEmpty());
  CHECK(named.target == GuideStep::Target::Command);
  CHECK(!named.takesPicks());
  CHECK(named.planeMatches({QStringLiteral("F4"), QStringLiteral("plane1")}));
  CHECK(!named.planeMatches({QStringLiteral("F5"), QStringLiteral("Plane2")}));
  const GuideStep face = parsed(R"({"text": "x", "target": {"plane": "face"}, "done": {"mode": "sketch"}})", &error);
  CHECK(error.isEmpty());
  CHECK(face.plane() == QStringLiteral("face"));
  CHECK(face.planeMatches({QStringLiteral("face"), QStringLiteral("F2:top")}));
  CHECK(!face.planeMatches({QStringLiteral("yz")}));
  const GuideStep top = parsed(R"({"text": "x", "target": {"view": "face"}, "done": {"plane": "F2:top"}})", &error);
  CHECK(error.isEmpty());
  CHECK(top.planeMatches({QStringLiteral("face"), QStringLiteral("F2:top")}));
  CHECK(!top.planeMatches({QStringLiteral("face"), QStringLiteral("F2:bottom")}));
  CHECK(named.toJson().contains(QStringLiteral("done")));
  const GuideStep anyPlane = parsed(R"({"text": "x", "target": {"command": "a"}, "done": {"command": "a"}})", &error);
  CHECK(anyPlane.plane().isEmpty());
  CHECK(anyPlane.planeMatches({QStringLiteral("yz")}));
  CHECK(parsed(R"({"text": "x", "target": {"plane": "XY"}, "done": {"plane": "XZ"}})", &error).id.isEmpty());
  CHECK(error.contains(QStringLiteral("one plane")));
  CHECK(parsed(R"({"text": "x", "target": {"plane": ""}})", &error).id.isEmpty());
  CHECK(parsed(R"({"text": "x", "target": {"command": "a"}, "done": {"plane": ""}})", &error).id.isEmpty());

  // A point by its snap: the origin, held back elsewhere.
  const GuideStep origin = parsed(R"({"id": "corner", "text": "Click the origin.", "target": {"view": true},
                                     "done": {"point": "origin"}})",
                                  &error);
  CHECK(error.isEmpty());
  CHECK(origin.done == GuideStep::Done::Point);
  CHECK(origin.pointPlaces == QStringList{QStringLiteral("origin")});
  CHECK(!origin.pointAtGiven);
  CHECK(origin.pointMatches({{QStringLiteral("origin"), QStringLiteral("x_axis"), QStringLiteral("y_axis"),
                              QStringLiteral("point")},
                             QPointF(0, 0)}));
  CHECK(!origin.pointMatches({{QStringLiteral("grid")}, QPointF(10, 5)}));
  CHECK(!origin.pointMatches({{QStringLiteral("x_axis")}, QPointF(10, 0)}));
  CHECK(GuideStep::parse(origin.toJson(), &error).toJson() == origin.toJson());
  CHECK(origin.toJson().value(QStringLiteral("done")).toObject().value(QStringLiteral("point")).toString() ==
        QStringLiteral("origin"));
  // Several places: any of them.
  const GuideStep axes = parsed(R"({"text": "x", "target": {"view": true}, "done": {"point": ["x_axis", "y_axis"]}})",
                                &error);
  CHECK(error.isEmpty());
  CHECK(axes.pointMatches({{QStringLiteral("y_axis"), QStringLiteral("point")}, QPointF(0, 7)}));
  CHECK(!axes.pointMatches({{QStringLiteral("curve")}, QPointF(3, 7)}));
  CHECK(GuideStep::parse(axes.toJson(), &error).toJson() == axes.toJson());
  // Coordinates: where it snapped, within the tolerance.
  const GuideStep at = parsed(R"({"text": "x", "target": {"view": true}, "done": {"point": [20, -10.5]}})", &error);
  CHECK(error.isEmpty());
  CHECK(at.pointAtGiven);
  CHECK(at.pointMatches({{QStringLiteral("grid")}, QPointF(20, -10.5)}));
  CHECK(at.pointMatches({{QStringLiteral("free")}, QPointF(20.0005, -10.5)}));
  CHECK(!at.pointMatches({{QStringLiteral("grid")}, QPointF(20, -10)}));
  CHECK(GuideStep::parse(at.toJson(), &error).toJson() == at.toJson());
  // Only a Point step matches a point.
  CHECK(!plane.pointMatches({{QStringLiteral("origin")}, QPointF(0, 0)}));
  CHECK(parsed(R"({"text": "x", "target": {"view": true}, "done": {"point": "corner"}})", &error).id.isEmpty());
  CHECK(error.contains(QStringLiteral("corner")) && error.contains(QStringLiteral("x_axis")));
  CHECK(parsed(R"({"text": "x", "target": {"view": true}, "done": {"point": []}})", &error).id.isEmpty());
  CHECK(parsed(R"({"text": "x", "target": {"view": true}, "done": {"point": [1, 2, 3]}})", &error).id.isEmpty());
  CHECK(parsed(R"({"text": "x", "target": {"view": true}, "done": {"point": true}})", &error).id.isEmpty());
  CHECK(parsed(R"({"text": "x", "target": {"view": true}, "done": {"point": "origin", "value": "1"}})", &error)
            .id.isEmpty());

  // A value box's value: read, written back; it needs its value.
  const GuideStep width = parsed(R"({"id": "width", "text": "Type the width 40.", "target": {"field": "width"},
                                    "done": {"field": "width", "value": "40 mm"}})",
                                 &error);
  CHECK(error.isEmpty());
  CHECK(width.target == GuideStep::Target::Field);
  CHECK(width.targetName == QStringLiteral("width"));
  CHECK(width.done == GuideStep::Done::Field);
  CHECK(width.doneName == QStringLiteral("width"));
  CHECK(width.value == QStringLiteral("40 mm"));
  CHECK(width.commands().isEmpty());
  CHECK(!width.takesPicks());
  CHECK(guideValueMatches(QStringLiteral("40"), width.value));
  CHECK(!guideValueMatches(QStringLiteral("4"), width.value));
  CHECK(GuideStep::parse(width.toJson(), &error).toJson() == width.toJson());
  CHECK(parsed(R"({"text": "x", "target": {"field": "width"}, "done": {"field": "width"}})", &error).id.isEmpty());
  CHECK(error.contains(QStringLiteral("field")));
  CHECK(parsed(R"({"text": "x", "target": {"field": ""}, "done": {"field": "width", "value": "1"}})", &error)
            .id.isEmpty());
}

GuideEntity entity(const char* text) {
  QString error;
  const GuideEntity read = GuideEntity::parse(json(text), &error);
  if (!read.isValid()) {
    std::fprintf(stderr, "guide_step.cpp: %s refused: %s\n", text, qPrintable(error));
  }
  return read;
}

// An exact entity as a step's target and its done pick (mitcad#3254, GitHub
// mitcad/Mitcad#941): the rectangle's right side outlined and waited for,
// another side of the same kind a mismatch; each kind's identity.
void entitySteps() {
  QString error;
  const GuideStep right = parsed(R"({"id": "right", "text": "Select the right side of the rectangle.",
                                    "target": {"entity": {"sketch": "Sketch1", "curve": "c3"}},
                                    "done": {"pick": true}})",
                                 &error);
  CHECK(error.isEmpty());
  CHECK(right.target == GuideStep::Target::Entity);
  CHECK(right.done == GuideStep::Done::Pick);
  CHECK(right.exactPick());
  CHECK(right.takesPicks());
  CHECK(right.entity == (GuideEntity{QStringLiteral("sketch_curve"), QStringLiteral("Sketch1"), QStringLiteral("c3"),
                                     QString()}));
  CHECK(right.pickKinds == QStringList{QStringLiteral("sketch_curve")});
  CHECK(right.entity.text() == QStringLiteral("sketch curve c3 of Sketch1"));
  // Back to JSON and read again: the same step, its done pick the entity.
  const QJsonObject again = right.toJson();
  CHECK(again.value(QStringLiteral("target")).toObject().value(QStringLiteral("entity")).toObject() ==
        json(R"({"sketch": "Sketch1", "curve": "c3"})"));
  CHECK(again.value(QStringLiteral("done")).toObject().value(QStringLiteral("pick")).toObject() ==
        json(R"({"sketch": "Sketch1", "curve": "c3"})"));
  const GuideStep reread = GuideStep::parse(again, &error);
  CHECK(error.isEmpty());
  CHECK(reread.entity == right.entity && reread.exactPick() && reread.target == GuideStep::Target::Entity);
  // The done pick's own entity, with a view target; the kind given as the
  // entity's.
  const GuideStep viewPick = parsed(R"({"text": "x", "target": {"view": true},
                                       "done": {"pick": {"sketch": "F1", "point": "p2"}}})",
                                    &error);
  CHECK(error.isEmpty());
  CHECK(viewPick.target == GuideStep::Target::View && viewPick.exactPick());
  CHECK(viewPick.entity.kind == QStringLiteral("sketch_point"));
  CHECK(parsed(R"({"text": "x", "target": {"entity": {"body": "F2.b0", "face": "F2:top"}},
                  "done": {"pick": "face"}})",
               &error)
            .exactPick());
  // An entity target without a done pick only points at it.
  const GuideStep outlined = parsed(R"({"text": "x", "target": {"entity": {"body": "Body1"}}})", &error);
  CHECK(error.isEmpty());
  CHECK(outlined.target == GuideStep::Target::Entity && outlined.done == GuideStep::Done::None);
  CHECK(!outlined.exactPick() && outlined.takesPicks());
  // Refused with the reason: another entity, another kind.
  CHECK(parsed(R"({"text": "x", "target": {"entity": {"sketch": "F1", "curve": "c3"}},
                  "done": {"pick": {"sketch": "F1", "curve": "c4"}}})",
               &error)
            .id.isEmpty());
  CHECK(error.contains(QStringLiteral("one entity")));
  CHECK(parsed(R"({"text": "x", "target": {"entity": {"sketch": "F1", "curve": "c3"}},
                  "done": {"pick": "face"}})",
               &error)
            .id.isEmpty());
  CHECK(error.contains(QStringLiteral("sketch_curve")));

  // Each kind by its reference (core/model-api's "References to geometry"),
  // in an occurrence too.
  const struct {
    const char* reference;
    const char* kind;
    const char* owner;
    const char* name;
    const char* occurrence;
  } kinds[] = {
      {R"({"sketch": "F1", "curve": "c3"})", "sketch_curve", "F1", "c3", ""},
      {R"({"sketch": "F1", "point": "p2"})", "sketch_point", "F1", "p2", ""},
      {R"({"sketch": "F1", "region": "r{c1,c2,c3,c4}"})", "profile", "F1", "r{c1,c2,c3,c4}", ""},
      {R"j({"body": "F2.b0", "face": "F2:end(r{c5})"})j", "face", "F2.b0", "F2:end(r{c5})", ""},
      {R"({"body": "F2.b0", "edge": "E{F2:top|F2:side(c3)}"})", "edge", "F2.b0", "E{F2:top|F2:side(c3)}", ""},
      {R"({"body": "F2.b0", "vertex": "V{a|b|c}"})", "vertex", "F2.b0", "V{a|b|c}", ""},
      {R"({"body": "F2.b0"})", "body", "F2.b0", "", ""},
      {R"({"body": "F2.b0", "face": "F2:top", "occurrence": "O1/O4"})", "face", "F2.b0", "F2:top", "O1/O4"},
      {R"({"sketch": "Sketch1", "curve": "c3", "occurrence": "O2"})", "sketch_curve", "Sketch1", "c3", "O2"},
  };
  for (const auto& expected : kinds) {
    const GuideEntity read = entity(expected.reference);
    CHECK(read.kind == QLatin1String(expected.kind));
    CHECK(read.owner == QLatin1String(expected.owner));
    CHECK(read.name == QLatin1String(expected.name));
    CHECK(read.occurrence == QLatin1String(expected.occurrence));
    CHECK(read.toJson() == json(expected.reference));
    CHECK(GuideEntity::parse(read.toJson(), &error) == read);
  }
  // Not an entity: refused with the reason.
  const char* const wrongs[] = {R"({"sketch": "F1"})",
                                R"({"sketch": "F1", "face": "F1:top"})",
                                R"({"body": "F2.b0", "curve": "c3"})",
                                R"({"sketch": "F1", "curve": "c3", "point": "p2"})",
                                R"({"body": "F2.b0", "face": "a", "edge": "b"})",
                                R"({"sketch": "F1", "body": "F2.b0"})",
                                R"({"curve": "c3"})",
                                R"({"sketch": "F1", "curve": ""})",
                                R"({"sketch": "F1", "curve": 3})",
                                R"({"sketch": "F1", "curve": "c3", "layer": "a"})",
                                R"("c3")"};
  for (const char* wrong : wrongs) {
    error.clear();
    const QJsonDocument document = QJsonDocument::fromJson(QByteArray("[") + wrong + "]");
    CHECK(!GuideEntity::parse(document.array().at(0), &error).isValid());
    CHECK(!error.isEmpty());
  }
  CHECK(parsed(R"({"text": "x", "target": {"entity": {"sketch": "F1"}}})", &error).id.isEmpty());

  // A fresh pick: the right side after a pick of the left one (the same
  // kind), not a pick the step started with; another occurrence of the
  // same face is another entity.
  const GuideEntity wanted{QStringLiteral("sketch_curve"), QStringLiteral("F1"), QStringLiteral("c3"), QString()};
  const GuideEntity left{QStringLiteral("sketch_curve"), QStringLiteral("F1"), QStringLiteral("c1"), QString()};
  const GuideEntity top{QStringLiteral("sketch_curve"), QStringLiteral("F1"), QStringLiteral("c2"), QString()};
  GuideFreshPick fresh = guideFreshPick({}, {left}, wanted);
  CHECK(fresh.picked == left && !fresh.matches);
  fresh = guideFreshPick({left}, {top}, wanted);
  CHECK(fresh.picked == top && !fresh.matches);
  fresh = guideFreshPick({top}, {wanted}, wanted);
  CHECK(fresh.picked == wanted && fresh.matches);
  fresh = guideFreshPick({left}, {left, wanted}, wanted); // added with Shift
  CHECK(fresh.matches);
  fresh = guideFreshPick({wanted}, {wanted}, wanted); // picked as the step started
  CHECK(!fresh.picked.isValid() && !fresh.matches);
  fresh = guideFreshPick({left, top}, {left}, wanted); // one taken away
  CHECK(!fresh.picked.isValid());
  fresh = guideFreshPick({}, {wanted}, GuideEntity()); // the design has no such entity
  CHECK(fresh.picked == wanted && !fresh.matches);
  const GuideEntity face{QStringLiteral("face"), QStringLiteral("F2.b0"), QStringLiteral("F2:top"),
                         QStringLiteral("O1")};
  GuideEntity otherPlace = face;
  otherPlace.occurrence = QStringLiteral("O2");
  CHECK(face != otherPlace);
  fresh = guideFreshPick({}, {otherPlace}, face);
  CHECK(fresh.picked == otherPlace && !fresh.matches);
  fresh = guideFreshPick({otherPlace}, {otherPlace, face}, face);
  CHECK(fresh.matches);
  GuideEntity root = face;
  root.occurrence.clear();
  CHECK(!guideFreshPick({}, {root}, face).matches);
  // The same name in a vertex and an edge of the body: two entities.
  CHECK((GuideEntity{QStringLiteral("edge"), QStringLiteral("F2.b0"), QStringLiteral("x"), QString()}) !=
        (GuideEntity{QStringLiteral("vertex"), QStringLiteral("F2.b0"), QStringLiteral("x"), QString()}));

  // Kind-only steps as before: any new pick of the kind.
  const GuideStep kindOnly =
      parsed(R"({"text": "x", "target": {"view": "sketch_curve"}, "done": {"pick": "sketch_curve"}})", &error);
  CHECK(error.isEmpty());
  CHECK(!kindOnly.exactPick() && !kindOnly.entity.isValid());
  CHECK(kindOnly.pickMatches(QStringLiteral("sketch_curve")));
  CHECK(kindOnly.toJson().value(QStringLiteral("done")).toObject().value(QStringLiteral("pick")).isArray());
}

// The interactive tool on (mitcad#3253, GitHub mitcad/Mitcad#940): a tool
// entered, a tool left with its outcome and the mode after it, selection.
void toolSteps() {
  QString error;
  // Rectangle left by Esc with the sketch still open: any outcome.
  const GuideStep left = parsed(R"({"id": "esc", "text": "Press Esc to leave Rectangle.",
                                   "target": {"view": true},
                                   "done": {"tool_left": "sketch.rectangle", "in": "sketch"}})",
                                &error);
  CHECK(error.isEmpty());
  CHECK(left.done == GuideStep::Done::ToolLeft);
  CHECK(left.doneName == QStringLiteral("sketch.rectangle"));
  CHECK(left.outcome.isEmpty());
  CHECK(left.modeAfter == QStringLiteral("sketch"));
  // Its tool's command is the step's own: checked to exist, allowed.
  CHECK(left.commands() == QStringList{QStringLiteral("sketch.rectangle")});
  CHECK(left.allowsCommand(QStringLiteral("sketch.rectangle")));
  CHECK(!left.allowsCommand(QStringLiteral("sketch.finish")));
  CHECK(left.waitsForTool(QStringLiteral("sketch.rectangle")));
  CHECK(!left.waitsForTool(QStringLiteral("sketch.circle")));
  CHECK(!left.waitsForTool(QStringLiteral("selection")));
  CHECK(left.outcomeMatches(QStringLiteral("ended")));
  CHECK(left.outcomeMatches(QStringLiteral("cancel")));
  CHECK(left.modeAfterMatches(QStringLiteral("sketch")));
  CHECK(!left.modeAfterMatches(QStringLiteral("idle")));
  CHECK(GuideStep::parse(left.toJson(), &error).toJson() == left.toJson());
  CHECK(left.toJson().value(QStringLiteral("done")).toObject().value(QStringLiteral("in")).toString() ==
        QStringLiteral("sketch"));
  CHECK(!left.toJson().value(QStringLiteral("done")).toObject().contains(QStringLiteral("outcome")));

  // A panel's OK, not its Cancel; any mode after it.
  const GuideStep commit = parsed(R"({"text": "Extrude it and click OK.", "target": {"command": "solid.extrude"},
                                     "done": {"tool_left": "solid.extrude", "outcome": "commit"}})",
                                  &error);
  CHECK(error.isEmpty());
  CHECK(commit.outcome == QStringLiteral("commit"));
  CHECK(commit.modeAfter.isEmpty());
  CHECK(commit.outcomeMatches(QStringLiteral("commit")));
  CHECK(!commit.outcomeMatches(QStringLiteral("cancel")));
  CHECK(!commit.outcomeMatches(QStringLiteral("ended")));
  CHECK(commit.modeAfterMatches(QStringLiteral("idle")));
  CHECK(commit.modeAfterMatches(QStringLiteral("sketch")));
  CHECK(commit.commands() == QStringList{QStringLiteral("solid.extrude")});
  CHECK(GuideStep::parse(commit.toJson(), &error).toJson() == commit.toJson());
  CHECK(commit.toJson().value(QStringLiteral("done")).toObject().value(QStringLiteral("outcome")).toString() ==
        QStringLiteral("commit"));
  const GuideStep cancel = parsed(R"({"text": "Cancel it.", "target": {"view": true},
                                     "done": {"tool_left": "solid.extrude", "outcome": "cancel"}})",
                                  &error);
  CHECK(error.isEmpty());
  CHECK(cancel.outcomeMatches(QStringLiteral("cancel")));
  CHECK(!cancel.outcomeMatches(QStringLiteral("commit")));

  // A tool entered; selection (no tool) is no command.
  const GuideStep entered = parsed(R"({"text": "Pick Circle.", "target": {"command": "sketch.circle"},
                                      "done": {"tool_entered": "sketch.circle"}})",
                                   &error);
  CHECK(error.isEmpty());
  CHECK(entered.done == GuideStep::Done::ToolEntered);
  CHECK(entered.waitsForTool(QStringLiteral("sketch.circle")));
  CHECK(entered.commands() == QStringList{QStringLiteral("sketch.circle")});
  CHECK(GuideStep::parse(entered.toJson(), &error).toJson() == entered.toJson());
  const GuideStep selection =
      parsed(R"({"text": "Back to selecting.", "target": {"view": true}, "done": {"tool_entered": "selection"}})",
             &error);
  CHECK(error.isEmpty());
  CHECK(selection.waitsForTool(QString::fromLatin1(kGuideSelectionTool)));
  CHECK(selection.commands().isEmpty());
  CHECK(!selection.allowsCommand(QStringLiteral("selection")));
  // Another step waits for no tool.
  const GuideStep started = parsed(R"({"text": "x", "target": {"command": "sketch.circle"},
                                      "done": {"started": "sketch.circle"}})",
                                   &error);
  CHECK(!started.waitsForTool(QStringLiteral("sketch.circle")));
  CHECK(started.outcome.isEmpty());

  // Refused: an outcome or a mode it does not know, an outcome or an in
  // without tool_left, an outcome for selection, no tool named.
  CHECK(parsed(R"({"text": "x", "target": {"view": true},
                   "done": {"tool_left": "solid.extrude", "outcome": "ok"}})",
               &error)
            .id.isEmpty());
  CHECK(error.contains(QStringLiteral("commit, cancel, ended")));
  CHECK(parsed(R"({"text": "x", "target": {"view": true}, "done": {"tool_left": "sketch.line", "in": "drawing"}})",
               &error)
            .id.isEmpty());
  CHECK(error.contains(QStringLiteral("pick_plane")));
  CHECK(parsed(R"({"text": "x", "target": {"view": true},
                   "done": {"tool_entered": "sketch.line", "outcome": "commit"}})",
               &error)
            .id.isEmpty());
  CHECK(error.contains(QStringLiteral("tool_left")));
  CHECK(parsed(R"({"text": "x", "target": {"command": "sketch.create"}, "done": {"mode": "sketch", "in": "sketch"}})",
               &error)
            .id.isEmpty());
  CHECK(parsed(R"({"text": "x", "target": {"view": true},
                   "done": {"tool_left": "selection", "outcome": "ended"}})",
               &error)
            .id.isEmpty());
  CHECK(error.contains(QStringLiteral("selection")));
  CHECK(parsed(R"({"text": "x", "target": {"view": true}, "done": {"tool_left": ""}})", &error).id.isEmpty());
  CHECK(parsed(R"({"text": "x", "target": {"view": true},
                   "done": {"tool_left": "sketch.line", "tool_entered": "sketch.line"}})",
               &error)
            .id.isEmpty());
  CHECK(guideToolOutcomes() ==
        QStringList({QStringLiteral("commit"), QStringLiteral("cancel"), QStringLiteral("ended")}));
}

// The panel's OK as a step's target and held while the step is shown
// (mitcad#3862, GitHub mitcad/Mitcad#1316): read and written back; OK is
// the only button a step names; holdCommit is true or false; a step with
// it allows what one without it allows (only OK is held, by the window).
void panelOkSteps() {
  QString error;
  const GuideStep cut = parsed(R"({"id": "cut", "text": "Set Distance to 30 mm, Operation to Cut and Extent to All, then click OK.",
                                    "target": {"panel_button": "ok"}, "holdCommit": true,
                                    "done": {"command": "solid.extrude"}})",
                               &error);
  CHECK(cut.id == QStringLiteral("cut"));
  CHECK(cut.target == GuideStep::Target::PanelButton);
  CHECK(cut.targetName == QLatin1String(kGuidePanelOk));
  CHECK(cut.holdCommit);
  CHECK(!cut.hold);
  CHECK(cut.done == GuideStep::Done::Finished);
  CHECK(cut.doneName == QStringLiteral("solid.extrude"));
  CHECK(cut.commands() == QStringList{QStringLiteral("solid.extrude")});
  CHECK(cut.allowsCommand(QStringLiteral("solid.extrude")));
  CHECK(!cut.allowsCommand(QStringLiteral("solid.fillet")));
  CHECK(!cut.takesPicks());
  // Written back as read: the page's state shows the step it started.
  const QJsonObject written = cut.toJson();
  CHECK(written.value(QStringLiteral("target")).toObject().value(QStringLiteral("panel_button")).toString() ==
        QStringLiteral("ok"));
  CHECK(written.value(QStringLiteral("holdCommit")).toBool());
  const GuideStep again = GuideStep::parse(written, &error);
  CHECK(again.target == GuideStep::Target::PanelButton && again.holdCommit && again.id == cut.id);
  // OK in any case of letters; no other button.
  CHECK(parsed(R"({"text": "x", "target": {"panel_button": "OK"}})", &error).target ==
        GuideStep::Target::PanelButton);
  CHECK(parsed(R"({"text": "x", "target": {"panel_button": "cancel"}})", &error).id.isEmpty());
  CHECK(error.contains(QStringLiteral("panel_button")));
  CHECK(parsed(R"({"text": "x", "target": {"panel_button": ""}})", &error).id.isEmpty());
  CHECK(parsed(R"({"text": "x", "target": {"panel_button": true}})", &error).id.isEmpty());
  // holdCommit with any target and done, with hold too; not by default.
  const GuideStep onInput =
      parsed(R"({"text": "x", "target": {"input": "operation"}, "holdCommit": true, "hold": true})", &error);
  CHECK(onInput.holdCommit && onInput.hold && onInput.target == GuideStep::Target::Input);
  CHECK(onInput.done == GuideStep::Done::None);
  const GuideStep plain = parsed(R"({"text": "x", "target": {"panel_button": "ok"}})", &error);
  CHECK(!plain.holdCommit);
  CHECK(!plain.toJson().contains(QStringLiteral("holdCommit")));
  CHECK(parsed(R"({"text": "x", "target": {"panel_button": "ok"}, "holdCommit": "yes"})", &error).id.isEmpty());
  CHECK(error.contains(QStringLiteral("holdCommit")));
  // The reporter's spelling only: no snake_case twin.
  CHECK(parsed(R"({"text": "x", "target": {"panel_button": "ok"}, "hold_commit": true})", &error).id.isEmpty());
  CHECK(error.contains(QStringLiteral("hold_commit")));
}

} // namespace

int guideStepTests() {
  failures = 0;
  commandSteps();
  inputAndPickSteps();
  modeSteps();
  toolbarSteps();
  navigateSteps();
  refusals();
  holdSteps();
  sketchInputSteps();
  entitySteps();
  toolSteps();
  panelOkSteps();
  return failures;
}
MITCAD_UNIT_TEST(guideStepTests);
