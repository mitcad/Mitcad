// SPDX-License-Identifier: MIT
// Linked component editing from the Browser (mitcad#3617): the linked design
// a row stands for (the component itself, the design a component of a
// design linked with its components is part of, none for a library part, a
// plain component or the root), the linked design a refusal names (by its
// name and path, none when ambiguous: two components named alike from one
// file are never told apart by a guess), the source commands offered for it
// (Open Linked Design and Edit in Place; no Edit in Place in a read-only
// window, nothing for a MitCad Cloud file without access, a library part or
// a component that is gone), what Open Linked Design opens for a selection,
// by its command and the context menus alike (mitcad#6574: a linked
// component, a body, face, edge or vertex of it, a component or body inside
// a design linked with its components; nothing for no selection, several
// items or an unlinked one), the owner read from the model's refusal of a
// component of a design linked with its components, and the preference
// that starts Edit in Place from a linked component's row (off without a
// saved choice, saved and read back, the windows told once per change,
// carried by settings export and import).
#include "UnitTests.hpp"
#include "browser/BrowserPreferences.hpp"
#include "browser/DocumentSnapshot.hpp"
#include "files/LinkedFiles.hpp"
#include "files/LinkedSource.hpp"
#include "framework/Selection.hpp"
#include "framework/SettingsTransfer.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QObject>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "linked_source_3617.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

DocumentSnapshot::Component component(const QString& uid, const QString& name, const QString& link = QString(),
                                      bool library = false, const QString& linkedIn = QString()) {
  DocumentSnapshot::Component c;
  c.uid = uid;
  c.name = name;
  c.linked = !link.isEmpty();
  c.library = library;
  c.link = link;
  c.linkedIn = linkedIn;
  return c;
}

DocumentSnapshot snapshot() {
  DocumentSnapshot s;
  s.components = {
      component(QStringLiteral("C0"), QStringLiteral("holder")),
      component(QStringLiteral("C1"), QStringLiteral("part"), QStringLiteral("part.mitcad")),
      component(QStringLiteral("C2"), QStringLiteral("M5 screw"), QStringLiteral("library/screw.mitcad"), true),
      component(QStringLiteral("C3"), QStringLiteral("frame"), QStringLiteral("../frame.mitcad")),
      component(QStringLiteral("C4"), QStringLiteral("pin"), QString(), false, QStringLiteral("C3")),
      component(QStringLiteral("C5"), QStringLiteral("Plate")),
      component(QStringLiteral("C6"), QStringLiteral("twin"), QStringLiteral("twin.mitcad")),
      component(QStringLiteral("C7"), QStringLiteral("twin"), QStringLiteral("twin.mitcad")),
      component(QStringLiteral("C8"), QStringLiteral("other"), QStringLiteral("twin.mitcad")),
      component(QStringLiteral("C9"), QStringLiteral("gear"), QString(), false, QStringLiteral("C2")),
  };
  return s;
}

void ownerTests() {
  const DocumentSnapshot s = snapshot();
  CHECK(linkedSourceOwner(s, QStringLiteral("C1")) == QStringLiteral("C1"));
  // A component of a design linked with its components: that design.
  CHECK(linkedSourceOwner(s, QStringLiteral("C4")) == QStringLiteral("C3"));
  CHECK(linkedSourceOwner(s, QStringLiteral("C3")) == QStringLiteral("C3"));
  // Not linked designs: a library part, inside one, a plain component, the
  // root, one that is gone, none.
  CHECK(linkedSourceOwner(s, QStringLiteral("C2")).isEmpty());
  CHECK(linkedSourceOwner(s, QStringLiteral("C9")).isEmpty());
  CHECK(linkedSourceOwner(s, QStringLiteral("C5")).isEmpty());
  CHECK(linkedSourceOwner(s, QStringLiteral("C0")).isEmpty());
  CHECK(linkedSourceOwner(s, QStringLiteral("C99")).isEmpty());
  CHECK(linkedSourceOwner(s, QString()).isEmpty());
}

void refusalOwnerTests() {
  const DocumentSnapshot s = snapshot();
  CHECK(linkedRefusalOwner(s, QStringLiteral("part"), QStringLiteral("part.mitcad")) == QStringLiteral("C1"));
  CHECK(linkedRefusalOwner(s, QStringLiteral("frame"), QStringLiteral("../frame.mitcad")) == QStringLiteral("C3"));
  // Two components named alike from one file: ambiguous, none.
  CHECK(linkedRefusalOwner(s, QStringLiteral("twin"), QStringLiteral("twin.mitcad")).isEmpty());
  // Another name from the same file is one component.
  CHECK(linkedRefusalOwner(s, QStringLiteral("other"), QStringLiteral("twin.mitcad")) == QStringLiteral("C8"));
  // The name or the path not matching, a library part, nothing given.
  CHECK(linkedRefusalOwner(s, QStringLiteral("part"), QStringLiteral("other.mitcad")).isEmpty());
  CHECK(linkedRefusalOwner(s, QStringLiteral("Part"), QStringLiteral("part.mitcad")).isEmpty());
  CHECK(linkedRefusalOwner(s, QStringLiteral("M5 screw"), QStringLiteral("library/screw.mitcad")).isEmpty());
  CHECK(linkedRefusalOwner(s, QString(), QStringLiteral("part.mitcad")).isEmpty());
  CHECK(linkedRefusalOwner(s, QStringLiteral("part"), QString()).isEmpty());

  // The model's refusal of a component of a design linked with its
  // components names the design as the owner; the notice's text stays.
  const auto inner = linkedRefusal(QStringLiteral(
      "pin is part of frame, which is linked from ../frame.mitcad; it changes only with that file"));
  CHECK(inner.has_value());
  if (inner) {
    CHECK(inner->component == QStringLiteral("pin is part of frame, which"));
    CHECK(inner->owner == QStringLiteral("frame"));
    CHECK(inner->path == QStringLiteral("../frame.mitcad"));
    CHECK(linkedRefusalOwner(s, inner->owner, inner->path) == QStringLiteral("C3"));
    // And the component inside it (mitcad#3894), which Edit in Place makes
    // active.
    CHECK(inner->part == QStringLiteral("pin"));
    CHECK(linkedRefusalPart(s, QStringLiteral("C3"), inner->part) == QStringLiteral("C4"));
  }
  const auto own = linkedRefusal(QStringLiteral("part is linked from part.mitcad; it changes only with that file"));
  CHECK(own.has_value());
  if (own) {
    CHECK(own->owner == QStringLiteral("part"));
    CHECK(own->part.isEmpty());
    CHECK(linkedRefusalOwner(s, own->owner, own->path) == QStringLiteral("C1"));
  }
  // After a command's own words, a design name with a comma in it.
  const auto worded = linkedRefusal(QStringLiteral(
      "Extrude1: lug is part of frame, rev B, which is linked from frame.mitcad; it changes only with that file"));
  CHECK(worded.has_value());
  if (worded) {
    CHECK(worded->part == QStringLiteral("lug"));
    CHECK(worded->owner == QStringLiteral("frame, rev B"));
  }
}

// The component inside a linked design a refusal names (mitcad#3894): the
// one of that name whose design is the owner; none for another owner's,
// an unknown name, nothing given, or two components named alike.
void refusalPartTests() {
  DocumentSnapshot s = snapshot();
  CHECK(linkedRefusalPart(s, QStringLiteral("C3"), QStringLiteral("pin")) == QStringLiteral("C4"));
  CHECK(linkedRefusalPart(s, QStringLiteral("C1"), QStringLiteral("pin")).isEmpty());
  CHECK(linkedRefusalPart(s, QStringLiteral("C3"), QStringLiteral("Pin")).isEmpty());
  CHECK(linkedRefusalPart(s, QStringLiteral("C3"), QString()).isEmpty());
  CHECK(linkedRefusalPart(s, QString(), QStringLiteral("pin")).isEmpty());
  // The design's own name is not one of its components.
  CHECK(linkedRefusalPart(s, QStringLiteral("C3"), QStringLiteral("frame")).isEmpty());
  s.components.append(component(QStringLiteral("C10"), QStringLiteral("pin"), QString(), false, QStringLiteral("C3")));
  CHECK(linkedRefusalPart(s, QStringLiteral("C3"), QStringLiteral("pin")).isEmpty());
}

void commandTests() {
  const DocumentSnapshot s = snapshot();
  const auto readable = [](const QString&) { return false; };
  const LinkedSourceCommands both = linkedSourceCommands(s, QStringLiteral("C1"), false, readable);
  CHECK(both.open && both.editInPlace);
  // A read-only window: Open Linked Design only.
  const LinkedSourceCommands readOnly = linkedSourceCommands(s, QStringLiteral("C1"), true, readable);
  CHECK(readOnly.open && !readOnly.editInPlace);
  // A MitCad Cloud file the user cannot read: neither.
  const LinkedSourceCommands locked = linkedSourceCommands(
      s, QStringLiteral("C1"), false, [](const QString& link) { return link == QStringLiteral("part.mitcad"); });
  CHECK(!locked.open && !locked.editInPlace);
  // No check of access given: readable.
  CHECK(linkedSourceCommands(s, QStringLiteral("C3"), false, {}).editInPlace);
  // Not linked designs, a component that is gone, none: nothing.
  for (const char* uid : {"C2", "C4", "C5", "C0", "C99", ""}) {
    const LinkedSourceCommands none = linkedSourceCommands(s, QString::fromLatin1(uid), false, readable);
    CHECK(!none.open && !none.editInPlace);
  }
}

SelectionItem picked(SelectKind kind, const QString& owner, const QString& name = QString()) {
  SelectionItem item;
  item.kind = kind;
  item.owner = owner;
  item.name = name;
  return item;
}

// Open Linked Design on a selection (mitcad#6574).
void openSelectionTests() {
  DocumentSnapshot s = snapshot();
  const auto addBody = [&s](const char* uid, const char* component) {
    DocumentSnapshot::Body body;
    body.uid = QString::fromLatin1(uid);
    body.component = QString::fromLatin1(component);
    s.bodies.insert(body.uid, body);
  };
  addBody("F1.b0", "C1"); // of the linked part
  addBody("F2.b0", "C4"); // of pin, inside frame
  addBody("F3.b0", "C5"); // of the plain component
  addBody("F4.b0", "C2"); // of the library part
  addBody("F5.b0", "C0"); // of the root
  const auto opened = [&s](const Selection& selection) {
    return linkedDesignToOpen(s, selectedComponent(s, selection), [](const QString&) { return false; });
  };
  const QString part = QStringLiteral("C1");
  const QString frame = QStringLiteral("C3");
  // The linked component, a body of it, and what lies on that body.
  CHECK(opened(Selection{picked(SelectKind::Component, part)}) == part);
  CHECK(opened(Selection{picked(SelectKind::Body, QStringLiteral("F1.b0"))}) == part);
  for (const SelectKind kind : {SelectKind::Face, SelectKind::Edge, SelectKind::Vertex}) {
    CHECK(opened(Selection{picked(kind, QStringLiteral("F1.b0"), QStringLiteral("F1:top"))}) == part);
  }
  // Inside a design linked with its components: that design.
  CHECK(opened(Selection{picked(SelectKind::Component, QStringLiteral("C4"))}) == frame);
  CHECK(opened(Selection{picked(SelectKind::Body, QStringLiteral("F2.b0"))}) == frame);
  // Nothing: no selection, several items, a plain component, the root, a
  // library part and their bodies, a body that is gone, another kind.
  CHECK(opened(Selection()).isEmpty());
  const Selection two{picked(SelectKind::Component, part), picked(SelectKind::Component, frame)};
  CHECK(opened(two).isEmpty());
  for (const char* uid : {"C0", "C2", "C5", "C9", "C99"}) {
    CHECK(opened(Selection{picked(SelectKind::Component, QString::fromLatin1(uid))}).isEmpty());
  }
  for (const char* uid : {"F3.b0", "F4.b0", "F5.b0", "F99.b0"}) {
    CHECK(opened(Selection{picked(SelectKind::Body, QString::fromLatin1(uid))}).isEmpty());
  }
  CHECK(opened(Selection{picked(SelectKind::Sketch, QStringLiteral("F1"))}).isEmpty());
  // A MitCad Cloud file the user cannot read, also from inside it.
  const auto locked = [](const QString& link) { return link == QStringLiteral("../frame.mitcad"); };
  CHECK(linkedDesignToOpen(s, frame, locked).isEmpty());
  CHECK(linkedDesignToOpen(s, QStringLiteral("C4"), locked).isEmpty());
  CHECK(linkedDesignToOpen(s, part, locked) == part);
}

void preferenceTests() {
  const QString key = QStringLiteral("browser/linkedRowEditInPlace");
  int told = 0;
  const QMetaObject::Connection counting = QObject::connect(
      &BrowserPreferencesNotifier::instance(), &BrowserPreferencesNotifier::linkedRowEditChanged, [&told] { ++told; });
  // Off by default: no row gesture loads a source.
  CHECK(!QSettings().contains(key));
  CHECK(!browserLinkedRowEditInPlace());
  setBrowserLinkedRowEditInPlace(true);
  CHECK(browserLinkedRowEditInPlace());
  CHECK(QSettings().value(key).toBool());
  CHECK(told == 1);
  setBrowserLinkedRowEditInPlace(true); // no change
  CHECK(told == 1);
  // Off again (Restore Defaults saves off).
  setBrowserLinkedRowEditInPlace(false);
  CHECK(!browserLinkedRowEditInPlace());
  CHECK(QSettings().contains(key));
  CHECK(told == 2);
  // Settings export and import carry it, with the other preferences.
  CHECK(settingsGroupOf(key) == QStringLiteral("preferences"));
  QSettings().remove(key);
  QObject::disconnect(counting);
}

} // namespace

int linkedSource3617Tests() {
  ownerTests();
  refusalOwnerTests();
  refusalPartTests();
  commandTests();
  openSelectionTests();

  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("linked_source_3617"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QTemporaryDir directory;
  CHECK(directory.isValid());
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  preferenceTests();
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}

MITCAD_UNIT_TEST(linkedSource3617Tests);
