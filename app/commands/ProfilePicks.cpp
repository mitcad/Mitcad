// SPDX-License-Identifier: MIT
#include "ProfilePicks.hpp"

#include <algorithm>
#include <exception>
#include <utility>

#include <QDebug>
#include <QJsonObject>
#include <QJsonValue>
#include <QObject>
#include <QStringList>

#include "../framework/Command.hpp"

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
// for a sketch the model cannot answer for. The kind is read from the
// `feature` query first, as sketchCurveType does with isSpatialSketch.
QJsonObject planarSketchOf(const QString& uid, const CommandContext& context) {
  try {
    if (context.queryObject({{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), uid}})
            .value(QStringLiteral("type"))
            .toString() == QStringLiteral("spatial_sketch")) {
      return QJsonObject();
    }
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

// newestProfile's start, of the outline set first for Extrude and Revolve
// (`outlines`, mitcad#2194); of `only`'s regions when given (Extrude's
// Sketch, mitcad#3642), else of the active component's sketches.
void startProfiles(CommandState& state, const CommandContext& context, bool outlines,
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
  // The sketch's outline set (mitcad#2194): a plate less its holes, every
  // separate outline. When none of it is unused (the plate extruded
  // already), the region alone, so that the next Extrude takes a hole's
  // disc as a boss; when its closed curves cross, the region alone too,
  // and the panel says why no more (crossingNote).
  if (outlines) {
    const OutlinePick pick = sketchOutline(all, sketch);
    if (pick.crossing) {
      markCrossing(state, sketch);
    } else if (!pick.items.isEmpty()) {
      profiles = pick.items;
      return;
    }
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

void newestProfile(CommandState& state, const CommandContext& context) { startProfiles(state, context, false); }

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
  for (const SelectionItem& sketch : sketches) {
    const OutlinePick pick = sketchOutline(all, sketch.owner, sketch.occurrence);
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
  profiles = kept;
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
  startProfiles(state, context, true);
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
  startProfiles(state, context, true, sketch);
  for (SelectionItem& item : state.items(QStringLiteral("profiles"))) {
    if (item.owner == sketch && item.occurrence.isEmpty()) {
      item.occurrence = occurrence;
    }
  }
}

} // namespace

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
    newestOutline(state, context);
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
  SelectionItem profile{SelectKind::Profile, item.owner, QStringLiteral("r{%1}").arg(item.name), QString(),
                        item.occurrence};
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
