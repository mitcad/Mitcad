// SPDX-License-Identifier: MIT
#pragma once

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad {

// The context menus' Material ▸ submenu (mitcad#1046, app/COMMANDS.md
// "Material ▸ in the context menus"): which materials it offers, and the
// materials last assigned from the libraries, kept in the local settings
// ("materials/recent", the items' keys "<place>/<id>", the newest first).
// Plain Qt Core: the controller builds the menu from these lists, and tests
// use them without one.

// How many library materials the submenu remembers and offers.
constexpr int kRecentMaterials = 8;

// A material the user can choose, as the `library_items` query gives it.
struct MaterialChoice {
  QString key;           // "<place>/<id>" (LibraryItem::key)
  bool inDesign = false; // the design's own, a copy of a library item, or a built-in its bodies or components use
  // Material ▸'s library groups (mitcad#4924): its group (`metals`, ...)
  // and whether it is offered there (MitCad's library's, not hidden).
  QString group = QString();
  bool grouped = false;
  // My library's, offered under My Library ▸ (mitcad#8222).
  bool mine = false;
};

// The submenu's rows, as indices into the items: the design's materials
// (in the items' order) and, after them, the recent library materials not
// in the design (the newest first, at most `limit`).
struct MaterialMenuRows {
  QVector<int> design;
  QVector<int> recent;
};

// The rows: an item is the design's when it is in the design or one of the
// targets is made of it (`current`, keys); a recent key whose item is
// gone, or is the design's, is left out.
MaterialMenuRows materialMenuRows(const QVector<MaterialChoice>& items, const QStringList& current,
                                  const QStringList& recent, int limit = kRecentMaterials);

// The material all targets have (keys, one per target); empty when they
// differ, when one has none, or for no targets: then nothing is checked.
QString commonMaterial(const QStringList& perTarget);

// The recent list with `key` first (moved there when it was in it), at
// most `limit` long.
QStringList withRecentMaterial(const QStringList& recent, const QString& key, int limit = kRecentMaterials);

// Whether an item of `place` comes from a library (built-in, the base
// library, My library, the project's): the design's own (`design`) does not.
bool isLibraryPlace(const QString& place);

// The recent list in the settings, and a material assigned from a library
// put first in it (none for the design's own items).
QStringList recentMaterials();
void rememberRecentMaterial(const QString& place, const QString& key);

// The appearances a material offers (mitcad#1055), its default first, from
// its fields: `appearance` and `appearances` (the `materials` query's, a
// `library_items` row's or its `item`'s; the list with or without the
// default).
QStringList materialAppearances(const QJsonObject& fields);

// Whether assigning a material that offers `offered` asks about a body's
// appearance (a row of the `bodies` query): only one set by hand that the
// material does not offer (mitcad#1067); one it offers stays the body's.
bool asksToReplaceAppearance(const QJsonObject& body, const QStringList& offered);

// The appearances last given by the Appearance tool (mitcad#1685,
// app/COMMANDS.md "Material and Appearance tools"), which its picker lists
// first under Recent: kept in the local settings ("appearances/recent",
// the appearances' ids, the newest first), per user.
constexpr int kRecentAppearances = 5;
QStringList recentAppearances();
void rememberRecentAppearance(const QString& id);
// The picker's Recent rows: the recent ids that are among `known` (the
// appearances it lists), in the recent list's order, at most `limit`.
QStringList recentAppearanceRows(const QStringList& known, const QStringList& recent,
                                 int limit = kRecentAppearances);

// ---------------------------------------------------------------------------
// The context menus' Appearance ▸ submenu (mitcad#4924, app/COMMANDS-3.md
// "Appearance › in the context menus") and Material ▸'s library groups.

// An appearance the menu can offer, as the `appearances` query lists it.
struct AppearanceChoice {
  QString id;
  bool library = true; // the library's; false: the design's own
};

// Appearance ▸'s rows above the library's classes, as ids: the design's
// (its own appearances and the library's ones it uses, in the query's
// order) and, after them, the recent ones not among them (the newest
// first, at most `limit`).
struct AppearanceMenuRows {
  QStringList design;
  QStringList recent;
};
AppearanceMenuRows appearanceMenuRows(const QVector<AppearanceChoice>& known, const QStringList& used,
                                      const QStringList& recent, int limit = kRecentAppearances);

// The appearances the design uses, from the `bodies` and the `materials`
// queries' rows: the bodies' own and their faces' own, and the default
// appearance (and the components' appearances) of each material the
// design has (its own, a copy, or a built-in one its bodies or components
// name), each once in that order.
QStringList usedAppearances(const QJsonArray& bodies, const QJsonArray& materials);

// The appearance a target shows: a face's own (`face`: its name, as
// assigned or as the body's `face_appearances` find it now), else the
// body's own (a row of the `bodies` query), else its material's
// (`materialLook`).
QString targetAppearance(const QJsonObject& body, const QString& face, const QString& materialLook);

// Material ▸'s library groups (mitcad#4924): the library materials not
// among the design's rows, by group (`MaterialChoice::group`, an unknown
// or empty one is `other`) in the order of `groups`, each in the items'
// order; empty groups left out. Only the items with `grouped` set.
struct MaterialGroupRows {
  QString group;
  QVector<int> items;
};
QVector<MaterialGroupRows> materialLibraryGroups(const QVector<MaterialChoice>& items, const MaterialMenuRows& rows,
                                                 const QStringList& groups);

// Material ▸ My Library ▸ (mitcad#8222): all of My library's materials
// (`mine`), also those the design has or that were assigned last, by group
// as materialLibraryGroups lists MitCad's; empty when My library has none.
QVector<MaterialGroupRows> myLibraryGroups(const QVector<MaterialChoice>& items, const QStringList& groups);

// A pick of a material's appearance: for each body one command that gives
// it both, `material` the fields that name the material (nameItem). One
// body's is an undo step as it is; several run together as one.
QJsonArray materialLookCommands(const QStringList& bodies, const QJsonObject& material, const QString& appearance);

// Appearance ▸'s Clear Face Appearances (mitcad#5475): what it takes away
// for the menu's targets, from the `bodies` query's rows. A body target
// (`face` empty) whose faces have appearances or bindings of their own
// loses all of them (`clear_face_appearances`); a face target loses only
// its own (`set_face_appearance` with no appearance, by the names as
// assigned that find the face: the face itself, a name it is found by now,
// a binding's), unless its body is a target too. Targets with nothing of
// their own add nothing; with nothing at all the entry is not shown.
struct AppearanceTarget {
  QString body;
  QString face; // empty: the body
};
struct FaceAppearanceNames {
  QString body;
  QStringList faces; // as picked, each once
};
struct FaceAppearanceClearing {
  QStringList bodies;                  // in the targets' order, each once
  QVector<FaceAppearanceNames> faces;  // per body, in the targets' order
  int pickedFaces = 0;                 // the face targets that lose their own
  bool isEmpty() const { return bodies.isEmpty() && faces.isEmpty(); }
};
FaceAppearanceClearing faceAppearanceClearing(const QJsonArray& bodies, const QVector<AppearanceTarget>& targets);

} // namespace mitcad
