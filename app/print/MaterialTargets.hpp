// SPDX-License-Identifier: MIT
#pragma once

#include <QHash>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad {

// What a Material pick on a component, or on some bodies, changes
// (mitcad#3365, GitHub mitcad/Mitcad#1131; app/COMMANDS.md "Material on a
// component's bodies"): the model's `material_targets` answer read, and the
// words of the question asked before a pick replaces mixed materials or
// bindings. Plain Qt Core: the context menus and the Material tool use it,
// and the unit test material_targets reads it without them.

struct MaterialTargetBody {
  QString uid;
  QString name;
  QString component;
  bool visible = true;
  QString material;     // what it is made of (id); empty: none
  QString materialName; // its name
  QString source;       // body, component or default
  QString own;          // its own assignment (id); empty: none
  QString expression;   // its material binding; empty: none
  // A body a linked design makes: the linked component, what its source
  // gives it (id and name, empty: none) and whether a material set here
  // overrides that.
  QString linked;
  QString given;
  QString givenName;
  bool overridden = false;
};

struct MaterialTargets {
  bool valid = false; // read from an answer
  QString component;  // the component asked for; empty: bodies
  QString defaultMaterial;
  // The design's root follows the Assembly policy: a linked design's
  // materials are edited in that design.
  bool sourceEdits = false;
  QVector<MaterialTargetBody> bodies;
  QString shared; // the material every body is made of; empty: none or they differ
  bool mixed = false;
  int bindings = 0;
  int overrides = 0;
  QString sourceLink; // the first linked component among them; empty: none

  QStringList uids() const;
  // The bodies' materials (ids), one per body, for the menu's check mark.
  QStringList perBody() const;
  // A Material edit goes to the source design: Edit in Place or Open
  // Linked Design, never an override set here.
  bool routesToSource() const { return sourceEdits && !sourceLink.isEmpty(); }
  // The component those two actions take (mitcad#7209): the one every body
  // is of, which a linked design may have as its own or link in turn from
  // another file; for bodies of several, sourceLink.
  QString sourceComponent() const;
  // A pick asks first: the bodies are made of different materials, or a
  // binding drives one of them.
  bool asksFirst() const { return mixed || bindings > 0; }
};

MaterialTargets readMaterialTargets(const QJsonObject& answer);

// The bodies' materials as the question lists them, each once with how
// many bodies have it, in the bodies' order: "Nylon (2 bodies)", "Water
// (1 body)", "No material (1 body)".
QStringList currentMaterialLines(const MaterialTargets& targets);

// What a pick of `material` (an id; the design's copy) replaces: the
// bodies made of another material and the bindings it removes.
struct MaterialReplacement {
  int bodies = 0;
  int bindings = 0;
  int hidden = 0; // hidden bodies among the targets, assigned too
};
MaterialReplacement replacedBy(const MaterialTargets& targets, const QString& material);

// The question's text, and its informative text for a pick of `material`
// (an id) named `materialName`: what the bodies are made of now, what
// the pick replaces, hidden bodies included.
QString askAssignText(const MaterialTargets& targets);
QString askAssignDetails(const MaterialTargets& targets, const QString& material, const QString& materialName);

// The question for the bodies of several components chosen together (the
// selection card's Component row, mitcad#4398), asked once for all of them.
QString askAssignTextForComponents(const MaterialTargets& targets);
// The bodies a pick changes, each named with its component's name from
// `componentNames` (uid to name; the uid when not there): "Bodies: Body1
// in Base, Body1 in Lid." The first `limit` named, then how many more.
QString targetBodiesLine(const MaterialTargets& targets, const QHash<QString, QString>& componentNames,
                         int limit = 10);

// The materials a linked design's source gives the bodies, each once, in
// the bodies' order ("No material" for a body it gives none).
QStringList sourceMaterialNames(const MaterialTargets& targets);

// The Material tool started from the question's Choose Bodies… with the
// material picked (a library item's key): kept until the tool's start
// takes it (once).
void presetMaterialToolChoice(const QString& key);
QString takeMaterialToolPreset();

} // namespace mitcad
