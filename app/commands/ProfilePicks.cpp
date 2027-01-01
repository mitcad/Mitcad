// SPDX-License-Identifier: MIT
#include "ProfilePicks.hpp"

#include <algorithm>
#include <exception>
#include <functional>
#include <utility>

#include <QDebug>
#include <QJsonObject>
#include <QJsonValue>
#include <QObject>
#include <QStringList>

#include "../framework/Command.hpp"
#include "../framework/TextProfiles.hpp"
#include "SketchCurvePicks.hpp"

namespace mitcad::cmd {
namespace {

// The root component's uid.
const QString kRootComponent = QStringLiteral("C0");

// The active component's uid, the root's when the model cannot say.
QString activeComponentOf(const CommandContext& context) {
  try {
    const QString active =
        context.queryObject({{QStringLiteral("query"), QStringLiteral("components")}})
            .value(QStringLiteral("active"))
            .toString();
    return active.isEmpty() ? kRootComponent : active;
  } catch (const std::exception&) {
    return kRootComponent;
  }
}

bool sameFace(const SelectionItem& a, const SelectionItem& b) {
  // The view's pick names the occurrence that an edited definition's item
  // may leave empty (the root's, or the profiles' own).
  return a.kind == SelectKind::Face && b.kind == SelectKind::Face && a.owner == b.owner && a.name == b.name &&
         (a.occurrence.isEmpty() || b.occurrence.isEmpty() || a.occurrence == b.occurrence);
}

bool isFace(const SelectionItem& item) { return item.kind == SelectKind::Face; }

// The planar `sketch` query's answer for the sketch of an automatic
// profile; empty for a 3D sketch, which that query refuses (mitcad#2087:
// Helix after Convert to 3D Sketch threw out of the command's start), and
// for a sketch the model cannot answer for. The kind is read first, without
// what the sketch draws (isSpatialSketch, mitcad#6639).
QJsonObject planarSketchOf(const QString& uid, const CommandContext& context) {
  if (isSpatialSketch(uid, context)) {
    return QJsonObject();
  }
  try {
    return context.queryObject({{QStringLiteral("query"), QStringLiteral("sketch")}, {QStringLiteral("uid"), uid}});
  } catch (const std::exception&) {
    return QJsonObject(); // not a feature, or one just taken back
  }
}

} // namespace

bool profilesTake(const SelectionItem& item, const Selection& held) {
  if (isFace(item)) {
    return std::all_of(held.begin(), held.end(), [&item](const SelectionItem& kept) { return sameFace(kept, item); });
  }
  return std::none_of(held.begin(), held.end(), isFace);
}

bool faceEndsExtrude(const SelectionItem& item, const CommandState& state) {
  const Selection& held = state.items(QStringLiteral("profiles"));
  if (!isFace(item) || item.geometry == QStringLiteral("mesh") || !state.startsNewFeature() || held.isEmpty() ||
      !std::all_of(held.begin(), held.end(),
                   [](const SelectionItem& kept) { return kept.kind == SelectKind::Profile; })) {
    return false;
  }
  // A wrapped extrusion goes a distance only; a Start Object still to be
  // picked is what the face is most likely for (profilesRefused says so).
  if (state.choice(QStringLiteral("type")) != QStringLiteral("solid") ||
      state.choice(QStringLiteral("direction")) != QStringLiteral("one_side") ||
      !state.items(QStringLiteral("wrap")).isEmpty() ||
      (state.choice(QStringLiteral("start")) == QStringLiteral("object") &&
       state.items(QStringLiteral("start_object")).isEmpty())) {
    return false;
  }
  const QString extent = state.choice(QStringLiteral("extent"));
  return extent == QStringLiteral("distance")
             ? state.value(QStringLiteral("distance")) == 0.0
             : extent == QStringLiteral("to_object") && state.checked(QString::fromLatin1(kFaceEnd));
}

std::function<bool(CommandState&)> endExtrudeAtFace(const SelectionItem& face, CommandState& state) {
  const QString extent = QStringLiteral("extent");
  const QString object = QStringLiteral("object");
  const QString extend = QStringLiteral("object_extend");
  const QString toObject = QStringLiteral("to_object");
  const QString clicked = QString::fromLatin1(kFaceEnd);
  const QString extentBefore = state.choice(extent);
  const Selection objectBefore = std::as_const(state).items(object);
  const QString extendBefore = state.choice(extend);
  const bool again = state.checked(clicked) && extentBefore == toObject;
  if (again && objectBefore.size() == 1 && sameFace(objectBefore.first(), face)) {
    return nullptr;
  }
  state.setChoice(extent, toObject);
  state.setItems(object, {face});
  if (!again) {
    state.setChoice(extend, QStringLiteral("selected")); // another face keeps the Extend chosen since
  }
  state.setChecked(clicked, true);
  return [=](CommandState& now) {
    if (now.choice(extent) != toObject || !now.checked(clicked)) {
      return false;
    }
    now.setChoice(extent, extentBefore);
    now.setItems(object, objectBefore);
    now.setChoice(extend, extendBefore);
    now.setChecked(clicked, again);
    return true;
  };
}

bool undoFaceEnd(CommandState& state) {
  const QString clicked = QString::fromLatin1(kFaceEnd);
  if (!state.checked(clicked) || state.choice(QStringLiteral("extent")) != QStringLiteral("to_object")) {
    return false;
  }
  state.setChoice(QStringLiteral("extent"), QStringLiteral("distance"));
  state.setItems(QStringLiteral("object"), Selection());
  state.setChecked(clicked, false);
  return true;
}

QString profilesRefused(const SelectionItem& item, const Selection& held, bool planar, ProfilesCommand command,
                        const QString& start) {
  if (profilesTake(item, held) || (isFace(item) && !planar)) {
    return QString();
  }
  const bool extrude = command == ProfilesCommand::Extrude;
  if (!isFace(item)) {
    return extrude ? QObject::tr("Profiles holds a face, which is extruded alone: click the face to remove it "
                                 "first, or clear Profiles.")
                   : QObject::tr("Profiles holds a face, which is revolved alone: click the face to remove it "
                                 "first, or clear Profiles.");
  }
  if (std::all_of(held.begin(), held.end(), isFace)) {
    return QObject::tr("Profiles takes one planar face: click the selected face to remove it first.");
  }
  if (!extrude) {
    return QObject::tr("Profiles holds sketch profiles, which a face does not join: to revolve the face, clear "
                       "Profiles first.");
  }
  return start == QStringLiteral("object")
             ? QObject::tr("Profiles holds sketch profiles, which a face does not join. To start at this face, "
                           "click Start Object, then the face; to extrude the face, clear Profiles first.")
             : QObject::tr("Profiles holds sketch profiles, which a face does not join. To start at this face, "
                           "set Start to Object; to extrude the face, clear Profiles first.");
}

std::optional<SelectionItem> automaticProfile(const QJsonArray& profiles, const QString& component,
                                              const QStringList& hidden) {
  // An unused row of `component`'s sketches (mitcad#3642); a row without
  // its component is the root's.
  const auto unused = [&component](const QJsonValue& value) {
    const QJsonObject row = value.toObject();
    return !row.value(QStringLiteral("consumed")).toBool() &&
           (component.isEmpty() || row.value(QStringLiteral("component")).toString(kRootComponent) == component);
  };
  // The newest sketch with an unused row, a drawn one before a hidden one
  // (mitcad#5378).
  QString sketch;
  QString drawnSketch;
  for (const QJsonValue& value : profiles) {
    if (unused(value)) {
      sketch = value.toObject().value(QStringLiteral("sketch")).toString();
      if (!hidden.contains(sketch)) {
        drawnSketch = sketch;
      }
    }
  }
  if (!drawnSketch.isEmpty()) {
    sketch = drawnSketch;
  }
  if (sketch.isEmpty()) {
    return std::nullopt;
  }
  std::optional<SelectionItem> drawn;
  std::optional<SelectionItem> leftover;
  for (const QJsonValue& value : profiles) {
    const QJsonObject profile = value.toObject();
    if (!unused(value) || profile.value(QStringLiteral("sketch")).toString() != sketch) {
      continue;
    }
    const SelectionItem item{SelectKind::Profile, sketch, profile.value(QStringLiteral("region")).toString(),
                             QStringLiteral("plane")};
    if (profile.value(QStringLiteral("face_bounded")).toBool()) {
      leftover = item;
    } else {
      drawn = item;
    }
  }
  return drawn ? drawn : leftover;
}

namespace {

// The state's text naming the sketch whose closed curves cross (crossingSketch).
const char* const kCrossing = "profiles_crossing";
// The state's text of what else Profiles held then (othersOf): the note
// stays while that is so.
const char* const kCrossingOthers = "profiles_crossing_others";

// The entries of `profiles` other than regions of `sketch`, as one text.
QString othersOf(const Selection& profiles, const QString& sketch) {
  QStringList others;
  for (const SelectionItem& item : profiles) {
    if (item.kind != SelectKind::Profile || item.owner != sketch) {
      others << SelectionItem::kindName(item.kind) + QLatin1Char('|') + item.owner + QLatin1Char('|') + item.name;
    }
  }
  others.sort();
  return others.join(QLatin1Char('\n'));
}

// Marks `sketch` as the one whose closed curves cross, with what else
// Profiles hold now; an empty `sketch` takes the mark away.
void markCrossing(CommandState& state, const QString& sketch) {
  state.setText(QString::fromLatin1(kCrossing), sketch);
  state.setText(QString::fromLatin1(kCrossingOthers),
                sketch.isEmpty() ? QString() : othersOf(state.items(QStringLiteral("profiles")), sketch));
}

// A QR code's free dark regions in `profiles` when `chosen` is a region of
// the code (mitcad#473), else nothing changed; whether it was. `model` is
// the planar `sketch` query's answer for its sketch, `all` the `profiles`
// query.
bool codeRegions(Selection& profiles, const SelectionItem& chosen, const QJsonObject& model, const QJsonArray& all);

// The rows of `sketch` in `profiles`, the model's `profiles` query.
QJsonArray rowsOf(const QJsonArray& profiles, const QString& sketch) {
  QJsonArray rows;
  for (const QJsonValue& value : profiles) {
    if (value.toObject().value(QStringLiteral("sketch")).toString() == sketch) {
      rows.append(value);
    }
  }
  return rows;
}

// The sketches of the rows of `all` that the view does not draw
// (CommandContext::sketchDrawn, mitcad#5378), each once.
QStringList hiddenSketches(const QJsonArray& all, const CommandContext& context) {
  QStringList asked;
  QStringList hidden;
  for (const QJsonValue& value : all) {
    const QString sketch = value.toObject().value(QStringLiteral("sketch")).toString();
    if (sketch.isEmpty() || asked.contains(sketch)) {
      continue;
    }
    asked << sketch;
    if (!context.sketchDrawn(sketch)) {
      hidden << sketch;
    }
  }
  return hidden;
}

// The profile a command takes by itself: of the active component's
// sketches (mitcad#3642), not of a newer sketch of another component,
// which the log names; of a sketch the view draws before a newer hidden
// one (mitcad#5378), which the log names too.
std::optional<SelectionItem> activeComponentProfile(const QJsonArray& all, const CommandContext& context) {
  const QString active = activeComponentOf(context);
  const QStringList hidden = hiddenSketches(all, context);
  const std::optional<SelectionItem> chosen = automaticProfile(all, active, hidden);
  const std::optional<SelectionItem> anywhere = automaticProfile(all, QString(), hidden);
  if (anywhere && (!chosen || chosen->owner != anywhere->owner)) {
    qDebug().noquote() << QStringLiteral("Profiles: the newest unused profile is of %1 in another component than "
                                         "the active %2: %3")
                              .arg(anywhere->owner, active,
                                   chosen ? QStringLiteral("%1 taken instead").arg(chosen->owner)
                                          : QStringLiteral("none taken"));
  }
  if (chosen && !hidden.isEmpty()) {
    const std::optional<SelectionItem> newest = automaticProfile(all, active);
    if (newest && newest->owner != chosen->owner) {
      qDebug().noquote() << QStringLiteral("Profiles: the newest sketch with unused profiles, %1, is hidden: %2 "
                                           "taken, which the view shows")
                                .arg(newest->owner, chosen->owner);
    }
  }
  return chosen;
}

// The texts of `sketch` (mitcad#7368), whose rows of the `profiles` query
// are `rows`: asked for only where a region is a letter's.
QVector<TextProfile> textsOf(const QString& sketch, const QJsonArray& rows, const CommandContext& context) {
  const bool letters = std::any_of(rows.begin(), rows.end(), [](const QJsonValue& value) {
    return namesLetter(value.toObject().value(QStringLiteral("region")).toString());
  });
  return letters ? textProfilesOf(sketch, context) : QVector<TextProfile>();
}

// The one text that is all a sketch draws, none of its letters used yet:
// every region of `rows`, the sketch's, but the leftover of the face it lies
// on is a letter of it or an opening in one. Null for any other sketch.
const TextProfile* textAlone(const QJsonArray& rows, const QVector<TextProfile>& texts) {
  if (texts.size() != 1 || !texts.first().unused) {
    return nullptr;
  }
  const TextProfile& text = texts.first();
  const bool alone = std::all_of(rows.begin(), rows.end(), [&text](const QJsonValue& value) {
    const QJsonObject row = value.toObject();
    const QString region = row.value(QStringLiteral("region")).toString();
    // The leftover has no place in or out of the outline set (mitcad#2903).
    const bool leftover = row.value(QStringLiteral("face_bounded")).toBool() ||
                          (!row.contains(QStringLiteral("outline")) && !row.contains(QStringLiteral("curves_cross")));
    return leftover || text.ink.contains(region) || text.openings.contains(region);
  });
  return alone ? &text : nullptr;
}

// The one unused text that `region` is a letter of or an opening in; null
// for any other region, and for one that two texts share.
const TextProfile* textWith(const QString& region, const QVector<TextProfile>& texts) {
  const TextProfile* found = nullptr;
  for (const TextProfile& text : texts) {
    if (!text.ink.contains(region) && !text.openings.contains(region)) {
      continue;
    }
    if (found != nullptr) {
      return nullptr;
    }
    found = &text;
  }
  return found != nullptr && found->unused ? found : nullptr;
}

// `items`, regions of one sketch by their current keys, with each complete
// text of `texts` as the text.
Selection lettersAsTexts(const Selection& items, const QVector<TextProfile>& texts) {
  return withWholeTexts({}, items, ItemResolver(), [&texts](const QString&) { return texts; });
}

// What a command's start takes of a sketch: a region alone, or the outline
// set first (Extrude and Revolve, mitcad#2194); a text's letters as the
// text (mitcad#7368) but for an input of one region per entry.
struct StartRule {
  bool outlines = false;
  bool wholeTexts = true;
};

// newestProfile's start by `rule`; of `only`'s regions when given (Extrude's
// Sketch, mitcad#3642), else of the active component's sketches.
void startProfiles(CommandState& state, const CommandContext& context, const StartRule& rule,
                   const QString& only = QString()) {
  Selection& profiles = state.items(QStringLiteral("profiles"));
  if (!profiles.isEmpty()) {
    return;
  }
  // A profile the sketch's own curves bound, before the leftover region
  // of the face it lies on (mitcad#1226).
  const QJsonArray all = context.queryArray(QStringLiteral("profiles"));
  const std::optional<SelectionItem> chosen =
      only.isEmpty() ? activeComponentProfile(all, context) : automaticProfile(rowsOf(all, only));
  if (!chosen) {
    return;
  }
  // A region of a QR code brings the code's other dark regions: the code
  // extrudes whole (mitcad#473). Only a planar sketch holds a code: a 3D
  // sketch's region is taken alone, on purpose, since the `sketch3d`
  // query gives plain region keys with no link to a text.
  const QString sketch = chosen->owner;
  const QJsonObject model = planarSketchOf(sketch, context);
  if (!model.isEmpty() && codeRegions(profiles, *chosen, model, all)) {
    return;
  }
  // A sketch of one text: the text, also where a line across it makes its
  // closed curves cross (mitcad#7368).
  const QJsonArray rows = rowsOf(all, sketch);
  const QVector<TextProfile> texts = rule.wholeTexts ? textsOf(sketch, rows, context) : QVector<TextProfile>();
  if (const TextProfile* text = textAlone(rows, texts)) {
    profiles.append(textProfileItem(sketch, text->text));
    return;
  }
  // The sketch's outline set (mitcad#2194): a plate less its holes, every
  // separate outline. When none of it is unused (the plate extruded
  // already), the region alone, so that the next Extrude takes a hole's
  // disc as a boss; when its closed curves cross, the region alone too,
  // and the panel says why no more (crossingNote).
  bool crossing = false;
  if (rule.outlines) {
    const OutlinePick pick = sketchOutline(all, sketch);
    crossing = pick.crossing;
    if (crossing) {
      markCrossing(state, sketch);
    } else if (!pick.items.isEmpty()) {
      profiles = lettersAsTexts(pick.items, texts);
      return;
    }
  }
  // A letter brings its text, but not where the areas are to be clicked.
  if (const TextProfile* text = crossing ? nullptr : textWith(chosen->name, texts)) {
    profiles.append(textProfileItem(sketch, text->text));
    return;
  }
  profiles.append(*chosen);
}

bool codeRegions(Selection& profiles, const SelectionItem& chosen, const QJsonObject& model, const QJsonArray& all) {
  const QString sketch = chosen.owner;
  const QJsonArray regions = model.value(QStringLiteral("regions")).toArray();
  QString text;
  for (const QJsonValue& value : regions) {
    const QJsonObject region = value.toObject();
    if (region.value(QStringLiteral("key")).toString() == chosen.name) {
      text = region.value(QStringLiteral("text")).toString();
    }
  }
  bool code = false;
  for (const QJsonValue& value : model.value(QStringLiteral("texts")).toArray()) {
    const QJsonObject t = value.toObject();
    code = code || (!text.isEmpty() && t.value(QStringLiteral("id")).toString() == text &&
                    t.value(QStringLiteral("code")).isObject());
  }
  if (!code) {
    return false;
  }
  profiles.clear();
  for (const QJsonValue& value : regions) {
    const QJsonObject region = value.toObject();
    const QString key = region.value(QStringLiteral("key")).toString();
    const bool free = std::any_of(all.begin(), all.end(), [&](const QJsonValue& entry) {
      const QJsonObject profile = entry.toObject();
      return !profile.value(QStringLiteral("consumed")).toBool() &&
             profile.value(QStringLiteral("sketch")).toString() == sketch &&
             profile.value(QStringLiteral("region")).toString() == key;
    });
    if (free && region.value(QStringLiteral("text")).toString() == text &&
        region.value(QStringLiteral("letter")).toBool()) {
      profiles.append({SelectKind::Profile, sketch, key, QStringLiteral("plane")});
    }
  }
  if (profiles.isEmpty()) {
    profiles.append(chosen);
  }
  return true;
}

bool sameProfile(const SelectionItem& a, const SelectionItem& b) {
  return a.kind == b.kind && a.owner == b.owner && a.name == b.name;
}

} // namespace

void newestProfile(CommandState& state, const CommandContext& context) { startProfiles(state, context, StartRule()); }

void newestRegion(CommandState& state, const CommandContext& context) {
  startProfiles(state, context, StartRule{false, false});
}

OutlinePick sketchOutline(const QJsonArray& profiles, const QString& sketch, const QString& occurrence) {
  OutlinePick pick;
  for (const QJsonValue& value : profiles) {
    const QJsonObject row = value.toObject();
    if (row.value(QStringLiteral("sketch")).toString() != sketch) {
      continue;
    }
    if (row.value(QStringLiteral("curves_cross")).toBool()) {
      pick.crossing = true;
    } else if (row.value(QStringLiteral("outline")).toBool() && !row.value(QStringLiteral("consumed")).toBool()) {
      pick.items.append({SelectKind::Profile, sketch, row.value(QStringLiteral("region")).toString(),
                         QStringLiteral("plane"), occurrence});
    }
  }
  if (pick.crossing) {
    pick.items.clear();
  }
  return pick;
}

QString crossingSketch(const CommandState& state) { return state.text(QString::fromLatin1(kCrossing)); }

void expandWholeSketches(CommandState& state, const CommandContext& context) {
  Selection& profiles = state.items(QStringLiteral("profiles"));
  Selection sketches;
  Selection kept;
  for (const SelectionItem& item : profiles) {
    (item.kind == SelectKind::Sketch ? sketches : kept).append(item);
  }
  if (sketches.isEmpty()) {
    return;
  }
  const QJsonArray all = context.queryArray(QStringLiteral("profiles"));
  // The note follows the sketch picked last.
  QString crossing;
  const Selection before = kept;
  for (const SelectionItem& sketch : sketches) {
    OutlinePick pick = sketchOutline(all, sketch.owner, sketch.occurrence);
    // Its texts whole (mitcad#7368).
    const QJsonArray rows = rowsOf(all, sketch.owner);
    const QVector<TextProfile> texts = textsOf(sketch.owner, rows, context);
    if (const TextProfile* text = textAlone(rows, texts)) {
      pick = OutlinePick{{textProfileItem(sketch.owner, text->text, sketch.occurrence)}, false};
    } else {
      pick.items = lettersAsTexts(pick.items, texts);
    }
    crossing = pick.crossing ? sketch.owner : QString();
    int added = 0;
    for (const SelectionItem& item : pick.items) {
      const bool held = std::any_of(kept.begin(), kept.end(),
                                    [&item](const SelectionItem& entry) { return sameProfile(entry, item); });
      if (!held) {
        kept.append(item);
        ++added;
      }
    }
    qDebug().noquote() << QStringLiteral("Profiles: the whole sketch %1 taken as %2 of its outline set%3")
                              .arg(context.featureName(sketch.owner))
                              .arg(added)
                              .arg(pick.crossing ? QStringLiteral(": none, its closed curves cross") : QString());
  }
  // With letters picked before, which the whole text takes in.
  profiles = withWholeTexts(before, kept, context);
  markCrossing(state, crossing);
}

void newestOutline(CommandState& state, const CommandContext& context) {
  const Selection& held = state.items(QStringLiteral("profiles"));
  const bool whole = std::any_of(held.begin(), held.end(),
                                 [](const SelectionItem& item) { return item.kind == SelectKind::Sketch; });
  expandWholeSketches(state, context);
  // A whole sketch selected before is what the user meant: when it gives
  // nothing (its closed curves cross, or its areas are used), Profiles
  // wait for clicks rather than take another sketch's.
  if (whole) {
    return;
  }
  startProfiles(state, context, StartRule{true, true});
}

namespace {

// The state's text naming the sketch Extrude's Sketch held last
// (mitcad#3642): Profiles were filled for it, and its picks leave when
// another sketch is chosen.
const char* const kSketchHeld = "sketch_held";

bool ofSketch(const SelectionItem& item, const QString& sketch) {
  return (item.kind == SelectKind::Profile || item.kind == SelectKind::SketchCurve ||
          item.kind == SelectKind::Sketch) &&
         item.owner == sketch;
}

// The state's text of the areas Extrude took into Profiles by itself
// (areasOf, mitcad#7363): Profiles that hold others are the user's.
const char* const kAreasTaken = "profiles_areas_taken";

// The areas of `profiles` as one text; empty when they hold anything but
// areas of `sketch`.
QString areasOf(const Selection& profiles, const QString& sketch) {
  QStringList areas;
  for (const SelectionItem& item : profiles) {
    if (item.kind != SelectKind::Profile || item.owner != sketch) {
      return QString();
    }
    areas << item.name;
  }
  areas.sort();
  return areas.join(QLatin1Char('\n'));
}

// The cutouts of `sketch` in `profiles`, the model's `profiles` query
// (mitcad#7363): the unused areas its own curves bound inside its outline
// set's, which Show profiles leaves unfilled.
Selection sketchCutouts(const QJsonArray& profiles, const QString& sketch, const QString& occurrence) {
  Selection cutouts;
  for (const QJsonValue& value : rowsOf(profiles, sketch)) {
    const QJsonObject row = value.toObject();
    if (unfilledProfile(row) && !row.value(QStringLiteral("consumed")).toBool()) {
      cutouts.append({SelectKind::Profile, sketch, row.value(QStringLiteral("region")).toString(),
                      QStringLiteral("plane"), occurrence});
    }
  }
  return cutouts;
}

// Whether `sketch` lies on a face of a body that is valid sheet metal.
bool onSheetFace(const QString& sketch, const CommandContext& context) {
  const QString body = planarSketchOf(sketch, context)
                           .value(QStringLiteral("plane"))
                           .toObject()
                           .value(QStringLiteral("body"))
                           .toString();
  if (body.isEmpty()) {
    return false;
  }
  try {
    const QJsonArray sheets = context.queryArray(QStringLiteral("sheet_bodies"));
    return std::any_of(sheets.begin(), sheets.end(), [&body](const QJsonValue& value) {
      const QJsonObject sheet = value.toObject();
      return sheet.value(QStringLiteral("body")).toString() == body &&
             sheet.value(QStringLiteral("status")).toString() == QStringLiteral("valid");
    });
  } catch (const std::exception&) {
    return false;
  }
}

// Profiles were filled by the command itself: remembered, then as the
// Operation takes them (profilesForOperation).
void areasTaken(CommandState& state, const CommandContext& context, const QString& sketch) {
  state.setText(QString::fromLatin1(kAreasTaken), areasOf(state.items(QStringLiteral("profiles")), sketch));
  profilesForOperation(state, context);
}

// The state's texts of the inputs (toolInputs) an automatic Cut took the
// cutouts with, and of those with which the cutouts then suggested another
// Operation (profilesForAutoOperation, mitcad#7363).
const char* const kCutoutsTried = "profiles_cutouts_tried";
const char* const kCutoutsMissed = "profiles_cutouts_missed";

// The inputs beside Profiles that place Extrude's tool, as one text.
QString toolInputs(const CommandState& state) {
  QStringList inputs{state.items(QString::fromLatin1(kSketchInput)).first().owner,
                     state.checked(QStringLiteral("flip")) ? QStringLiteral("flip") : QString()};
  for (const char* const choice : {"type", "direction", "start", "extent", "extent2"}) {
    inputs << state.choice(QString::fromLatin1(choice));
  }
  for (const char* const value : {"start_offset", "distance", "distance2", "offset", "offset2", "taper", "taper2",
                                  "profile_offset", "thickness", "thickness2"}) {
    inputs << state.expression(QString::fromLatin1(value));
  }
  return inputs.join(QLatin1Char('\n'));
}

// Extrude's Sketch set to `sketch` at `occurrence` (empty: none), without
// its reaction (sketchChosen).
void holdSketch(CommandState& state, const QString& sketch, const QString& occurrence = QString()) {
  Selection held;
  if (!sketch.isEmpty()) {
    held.append({SelectKind::Sketch, sketch, QString(), QString(), occurrence});
  }
  state.setItems(QString::fromLatin1(kSketchInput), held);
  state.setText(QString::fromLatin1(kSketchHeld), sketch);
}

// Profiles of `sketch` as Extrude's Sketch fills them with Manual Profile
// Selection off: as the command's start takes them of that sketch alone
// (its outline set, a QR code whole, else its newest unused region), at
// `occurrence`.
void fillFromSketch(CommandState& state, const CommandContext& context, const QString& sketch,
                    const QString& occurrence) {
  markCrossing(state, QString());
  startProfiles(state, context, StartRule{true, true}, sketch);
  for (SelectionItem& item : state.items(QStringLiteral("profiles"))) {
    if (item.owner == sketch && item.occurrence.isEmpty()) {
      item.occurrence = occurrence;
    }
  }
  areasTaken(state, context, sketch);
}

} // namespace

void profilesForOperation(CommandState& state, const CommandContext& context) {
  const Selection& held = state.items(QString::fromLatin1(kSketchInput));
  if (held.isEmpty() || state.checked(QString::fromLatin1(kManualProfiles))) {
    return;
  }
  const QString sketch = held.first().owner;
  const QString occurrence = held.first().occurrence;
  Selection& profiles = state.items(QStringLiteral("profiles"));
  const QString areas = areasOf(profiles, sketch);
  if (areas.isEmpty() || areas != state.text(QString::fromLatin1(kAreasTaken))) {
    return;
  }
  const QJsonArray all = context.queryArray(QStringLiteral("profiles"));
  const Selection outline = sketchOutline(all, sketch, occurrence).items;
  const Selection cutouts = sketchCutouts(all, sketch, occurrence);
  if (outline.isEmpty() || cutouts.isEmpty()) {
    return;
  }
  const bool cut = state.choice(QStringLiteral("operation")) == QStringLiteral("cut");
  if (cut ? areas != areasOf(outline, sketch) || !onSheetFace(sketch, context) : areas != areasOf(cutouts, sketch)) {
    return;
  }
  profiles = cut ? cutouts : outline;
  state.setText(QString::fromLatin1(kAreasTaken), areasOf(profiles, sketch));
  qDebug().noquote() << QStringLiteral("Extrude Profiles: %1 of %2 taken, %3 areas")
                            .arg(cut ? QStringLiteral("the cutouts") : QStringLiteral("the outline set"), sketch)
                            .arg(static_cast<qlonglong>(profiles.size()));
}

void profilesForAutoOperation(CommandState& state, const CommandContext& context) {
  if (state.items(QString::fromLatin1(kSketchInput)).isEmpty()) {
    return;
  }
  const QString tried = QString::fromLatin1(kCutoutsTried);
  const QString missed = QString::fromLatin1(kCutoutsMissed);
  const QString inputs = toolInputs(state);
  const bool cut = state.choice(QStringLiteral("operation")) == QStringLiteral("cut");
  if (cut && state.text(missed) == inputs) {
    return;
  }
  const QString taken = QString::fromLatin1(kAreasTaken);
  const QString before = state.text(taken);
  profilesForOperation(state, context);
  if (state.text(taken) == before) {
    return;
  }
  if (cut) {
    state.setText(tried, inputs);
  } else if (state.text(tried) == inputs) {
    // Nothing but the areas changed since the Cut took them.
    state.setText(missed, inputs);
    qDebug().noquote() << QStringLiteral("Extrude Profiles: the cutouts are no cut here, the outline set stays");
  }
}

SelectionItem sketchOfPick(const SelectionItem& picked) {
  if (picked.kind != SelectKind::Profile && picked.kind != SelectKind::SketchCurve) {
    return picked;
  }
  return {SelectKind::Sketch, picked.owner, QString(), QString(), picked.occurrence};
}

void followProfilesSketch(CommandState& state) {
  QString sketch;
  QString occurrence;
  bool several = false;
  const Selection profiles = state.items(QStringLiteral("profiles"));
  for (const SelectionItem& item : profiles) {
    // A body face, or body edges a thin extrusion follows (mitcad#3535):
    // no sketch.
    if (item.kind == SelectKind::Face || item.kind == SelectKind::Edge) {
      holdSketch(state, QString());
      return;
    }
    if (item.kind != SelectKind::Profile && item.kind != SelectKind::SketchCurve && item.kind != SelectKind::Sketch) {
      continue;
    }
    if (sketch.isEmpty()) {
      sketch = item.owner;
      occurrence = item.occurrence;
    } else if (item.owner != sketch) {
      several = true;
    }
  }
  if (!sketch.isEmpty() && !several) {
    holdSketch(state, sketch, occurrence);
  }
}

void startSketchProfiles(CommandState& state, const CommandContext& context) {
  Selection& profiles = state.items(QStringLiteral("profiles"));
  const bool manual = state.checked(QString::fromLatin1(kManualProfiles));
  if (manual) {
    // A whole sketch selected before: the Sketch, its regions left for
    // clicks; regions selected before stay as they are.
    std::optional<SelectionItem> whole;
    for (const SelectionItem& item : profiles) {
      if (item.kind == SelectKind::Sketch) {
        whole = item;
      }
    }
    if (whole) {
      profiles.erase(std::remove_if(profiles.begin(), profiles.end(),
                                    [](const SelectionItem& item) { return item.kind == SelectKind::Sketch; }),
                     profiles.end());
      holdSketch(state, whole->owner, whole->occurrence);
      qDebug().noquote() << QStringLiteral("Extrude Sketch: %1 selected before, its areas left for clicks")
                                .arg(whole->owner);
      return;
    }
    if (profiles.isEmpty()) {
      // The sketch the command would take regions of, none of them taken.
      const std::optional<SelectionItem> chosen =
          activeComponentProfile(context.queryArray(QStringLiteral("profiles")), context);
      holdSketch(state, chosen ? chosen->owner : QString());
      qDebug().noquote() << QStringLiteral("Extrude Sketch: %1, its areas left for clicks")
                                .arg(chosen ? chosen->owner : QStringLiteral("none"));
      return;
    }
  } else {
    // Areas selected before are the user's; a whole sketch's are taken here.
    const bool own = std::all_of(profiles.begin(), profiles.end(),
                                 [](const SelectionItem& item) { return item.kind == SelectKind::Sketch; });
    newestOutline(state, context);
    followProfilesSketch(state);
    const Selection held = state.items(QString::fromLatin1(kSketchInput));
    if (own && !held.isEmpty()) {
      areasTaken(state, context, held.first().owner);
    }
    return;
  }
  followProfilesSketch(state);
}

void sketchChosen(CommandState& state, const CommandContext& context) {
  const Selection& held = state.items(QString::fromLatin1(kSketchInput));
  const QString sketch = held.isEmpty() ? QString() : held.first().owner;
  const QString occurrence = held.isEmpty() ? QString() : held.first().occurrence;
  const QString before = state.text(QString::fromLatin1(kSketchHeld));
  state.setText(QString::fromLatin1(kSketchHeld), sketch);
  if (sketch == before) {
    return;
  }
  Selection& profiles = state.items(QStringLiteral("profiles"));
  const auto left = profiles.size();
  if (sketch.isEmpty()) {
    // The Sketch cleared: the picks of the sketch it held leave.
    profiles.erase(std::remove_if(profiles.begin(), profiles.end(),
                                  [&before](const SelectionItem& item) { return ofSketch(item, before); }),
                   profiles.end());
  } else {
    // Another sketch: Profiles start again with it.
    profiles.clear();
  }
  markCrossing(state, QString());
  const bool manual = state.checked(QString::fromLatin1(kManualProfiles));
  if (!sketch.isEmpty() && !manual) {
    fillFromSketch(state, context, sketch, occurrence);
  }
  qDebug().noquote() << QStringLiteral("Extrude Sketch: %1 chosen (before %2), %3 picks left out, %4 taken")
                            .arg(sketch.isEmpty() ? QStringLiteral("none") : sketch,
                                 before.isEmpty() ? QStringLiteral("none") : before)
                            .arg(static_cast<qlonglong>(left - (sketch.isEmpty() ? profiles.size() : 0)))
                            .arg(manual || sketch.isEmpty() ? QStringLiteral("none by itself")
                                                            : QString::number(profiles.size()));
}

bool manualSketchPick(const SelectionItem& picked, CommandState& state, const CommandContext& context) {
  if (picked.kind != SelectKind::Sketch || !state.checked(QString::fromLatin1(kManualProfiles))) {
    return false;
  }
  Selection& profiles = state.items(QStringLiteral("profiles"));
  profiles.erase(std::remove_if(profiles.begin(), profiles.end(),
                                [](const SelectionItem& item) { return item.kind == SelectKind::Sketch; }),
                 profiles.end());
  state.setItems(QString::fromLatin1(kSketchInput),
                 {SelectionItem{SelectKind::Sketch, picked.owner, QString(), QString(), picked.occurrence}});
  sketchChosen(state, context);
  return true;
}

void manualProfilesChanged(CommandState& state, const CommandContext& context) {
  const Selection& held = state.items(QString::fromLatin1(kSketchInput));
  if (held.isEmpty()) {
    return;
  }
  const QString sketch = held.first().owner;
  const QString occurrence = held.first().occurrence;
  Selection& profiles = state.items(QStringLiteral("profiles"));
  // The Sketch's regions leave either way: on, for clicks; off, for its
  // outline set.
  profiles.erase(std::remove_if(profiles.begin(), profiles.end(),
                                [&sketch](const SelectionItem& item) {
                                  return item.kind == SelectKind::Profile && item.owner == sketch;
                                }),
                 profiles.end());
  markCrossing(state, QString());
  const bool manual = state.checked(QString::fromLatin1(kManualProfiles));
  if (!manual) {
    fillFromSketch(state, context, sketch, occurrence);
  }
  qDebug().noquote() << QStringLiteral("Extrude Manual Profile Selection %1: Profiles hold %2 of %3")
                            .arg(manual ? QStringLiteral("on") : QStringLiteral("off"))
                            .arg(static_cast<qlonglong>(profiles.size()))
                            .arg(sketch);
}

QString manualProfilesNote(const CommandState& state) {
  if (!state.checked(QString::fromLatin1(kManualProfiles)) || state.items(QString::fromLatin1(kSketchInput)).isEmpty() ||
      !state.items(QStringLiteral("profiles")).isEmpty()) {
    return QString();
  }
  return QObject::tr("Click the areas of the selected sketch that you want to extrude.");
}

QString crossingNote(const CommandState& state, const CommandContext& context) {
  const QString sketch = crossingSketch(state);
  // While Profiles hold what they held besides the sketch's own regions
  // when it was marked (the regions clicked since are the sketch's).
  if (sketch.isEmpty() ||
      othersOf(state.items(QStringLiteral("profiles")), sketch) != state.text(QString::fromLatin1(kCrossingOthers))) {
    return QString();
  }
  return QObject::tr("The closed curves of %1 cross each other, so which areas are meant is not clear: click "
                     "the areas you want in the view.")
      .arg(context.featureName(sketch));
}

bool unfilledProfile(const QJsonObject& row) {
  return !row.value(QStringLiteral("curves_cross")).toBool() && row.contains(QStringLiteral("outline")) &&
         !row.value(QStringLiteral("outline")).toBool();
}

void keepCurvesOrProfiles(CommandState& state, const SelectionItem& picked, const QString& command) {
  // Points (Sweep's, mitcad#4115) go beside profiles and curves alike.
  const auto point = [](const SelectionItem& item) {
    return item.kind == SelectKind::Point || item.kind == SelectKind::Vertex || item.kind == SelectKind::SketchPoint;
  };
  if (picked.kind == SelectKind::Face || point(picked)) {
    return;
  }
  const bool curve = picked.kind == SelectKind::SketchCurve;
  // The other kind: profiles and whole sketches beside a curve, curves
  // beside a profile.
  const auto other = [curve, point](const SelectionItem& item) {
    return item.kind != SelectKind::Face && !point(item) && (item.kind == SelectKind::SketchCurve) != curve;
  };
  Selection& profiles = state.items(QStringLiteral("profiles"));
  const auto others = std::count_if(profiles.begin(), profiles.end(), other);
  if (others == 0) {
    return;
  }
  profiles.erase(std::remove_if(profiles.begin(), profiles.end(), other), profiles.end());
  qDebug().noquote() << QStringLiteral("%1 Profiles: %2 taken, %3 other picks left out")
                            .arg(command, curve ? QStringLiteral("sketch curve") : QStringLiteral("profile"))
                            .arg(static_cast<qlonglong>(others));
}

bool isTextOutlinePick(const SelectionItem& item) {
  return isTextOutline(item);
}

SelectionItem wholeTextProfile(const SelectionItem& item) {
  if (!isTextOutlinePick(item)) {
    return item;
  }
  SelectionItem profile = textProfileItem(item.owner, item.name, item.occurrence);
  profile.at = item.at;
  return profile;
}

QString severalSketchesText(const Selection& items, const CommandContext& context) {
  QStringList sketches;
  bool areas = true;
  bool curves = true;
  bool points = true;
  for (const SelectionItem& item : items) {
    if (!sketches.contains(item.owner)) {
      sketches << item.owner;
    }
    areas = areas && item.kind == SelectKind::Profile;
    curves = curves && item.kind == SelectKind::SketchCurve;
    points = points && item.kind == SelectKind::SketchPoint;
  }
  if (sketches.size() < 2) {
    return QString();
  }
  QStringList names;
  for (const QString& sketch : std::as_const(sketches)) {
    names << context.featureName(sketch);
  }
  // "bottom and top", "A, B and C".
  const QString last = names.takeLast();
  const QString named = QObject::tr("%1 and %2").arg(names.join(QStringLiteral(", ")), last);
  if (areas) {
    return QObject::tr("The selection holds areas of %1: select areas of one sketch.").arg(named);
  }
  if (curves) {
    return QObject::tr("The selection holds curves of %1: select curves of one sketch.").arg(named);
  }
  if (points) {
    return QObject::tr("The selection holds points of %1: select points of one sketch.").arg(named);
  }
  return QObject::tr("The selection holds items of %1: select items of one sketch.").arg(named);
}

} // namespace mitcad::cmd
