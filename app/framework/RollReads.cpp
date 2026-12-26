// SPDX-License-Identifier: MIT
#include "RollReads.hpp"

#include <exception>
#include <memory>

#include "Command.hpp"

namespace mitcad {
namespace {

// The model with its profiles' answer known: the snapshot asks for them
// with their hashes, as the job read them already.
class WithProfiles final : public CommandContext {
public:
  WithProfiles(const CommandContext& model, const QueryAnswer& profiles) : m_model(model), m_profiles(profiles) {}

  QJsonValue query(const QJsonObject& request) const override {
    return isProfilesRead(request) ? m_profiles.value : m_model.query(request);
  }
  QueryAnswer queryAnswer(const QJsonObject& request) const override {
    return isProfilesRead(request) ? m_profiles : m_model.queryAnswer(request);
  }
  std::shared_ptr<geometry::Shape> bodyShape(const QString& uid) const override { return m_model.bodyShape(uid); }
  TopoDS_Shape itemShape(const SelectionItem& item) const override { return m_model.itemShape(item); }
  TopoDS_Shape analysisShape(const QJsonObject& request) const override { return m_model.analysisShape(request); }

private:
  static bool isProfilesRead(const QJsonObject& request) {
    return request.size() == 2 && request.value(QStringLiteral("query")).toString() == QStringLiteral("profiles") &&
           request.value(QStringLiteral("hashes")).toBool();
  }

  const CommandContext& m_model;
  const QueryAnswer& m_profiles;
};

} // namespace

QVector<RollReads::Region> RollReads::regionsToBuild(const QJsonArray& profiles) const {
  QHash<QString, bool> shown; // by sketch: also its used profiles
  for (const Sketch& sketch : sketches) {
    shown.insert(sketch.uid, sketch.usedProfiles);
  }
  QVector<Region> regions;
  for (const QJsonValue& value : profiles) {
    const QJsonObject profile = value.toObject();
    const QString sketch = profile.value(QStringLiteral("sketch")).toString();
    const auto entry = shown.constFind(sketch);
    if (entry == shown.cend() || (!entry.value() && profile.value(QStringLiteral("consumed")).toBool())) {
      continue;
    }
    const QString hash = profile.value(QStringLiteral("hash")).toString();
    if (hash.isEmpty()) {
      continue; // nothing to know the same geometry by
    }
    const QString region = profile.value(QStringLiteral("region")).toString();
    const QString key = sketch + QLatin1Char('|') + region;
    const QString kept = keptFaces.value(key);
    if (kept == hash || kept.startsWith(hash + QLatin1Char('|'))) {
      continue;
    }
    regions.append({key, sketch, region, hash});
  }
  return regions;
}

void RollReads::read(const CommandContext& model, const QueryAnswer& profiles, const SketchRead& sketchRead) {
  try {
    snapshot = DocumentSnapshot::read(WithProfiles(model, profiles));
  } catch (const std::exception&) {
    snapshot.reset(); // the refresh reads it, and logs why it cannot
  }
  for (const Sketch& sketch : sketches) {
    try {
      const QJsonObject answer = model.queryObject(
          {{QStringLiteral("query"), QStringLiteral("sketch")}, {QStringLiteral("uid"), sketch.uid}});
      sketchAnswers.insert(sketch.uid, answer);
      if (sketchRead) {
        sketchRead(sketch.uid, answer);
      }
    } catch (const std::exception&) {
      // Not there at this place of the timeline: not shown either.
    }
  }
}

} // namespace mitcad
