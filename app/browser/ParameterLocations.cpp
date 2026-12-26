// SPDX-License-Identifier: MIT
#include "ParameterLocations.hpp"

#include <algorithm>

#include <QCoreApplication>
#include <QCryptographicHash>
#include <QDir>
#include <QJsonArray>
#include <QSet>
#include <QSettings>

#include "../framework/WhereUsedDialog.hpp"
#include "ParameterSort.hpp"

namespace mitcad {
namespace {

// Between the names of a path, child first (docs/ui-conventions.md, "What
// a text says": a model path in Edit Parameters).
const QString& pathSeparator() {
  static const QString separator = QStringLiteral(" – ");
  return separator;
}

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

ModelPlace::Kind placeKind(const QString& kind) {
  if (kind == QStringLiteral("sketch")) {
    return ModelPlace::Kind::Sketch;
  }
  if (kind == QStringLiteral("body")) {
    return ModelPlace::Kind::Body;
  }
  if (kind == QStringLiteral("component")) {
    return ModelPlace::Kind::Component;
  }
  return ModelPlace::Kind::Feature;
}

const char* placeKindName(ModelPlace::Kind kind) {
  switch (kind) {
  case ModelPlace::Kind::Sketch:
    return "sketch";
  case ModelPlace::Kind::Body:
    return "body";
  case ModelPlace::Kind::Component:
    return "component";
  case ModelPlace::Kind::Feature:
    break;
  }
  return "feature";
}

// The settings' group of a design's file, as 3D Print's placement keeps
// its per design (Print3d.cpp): the path is no key QSettings takes as it is.
QString settingsKey(const QString& file) {
  return QStringLiteral("parameters/grouping/%1")
      .arg(QString::fromLatin1(
          QCryptographicHash::hash(QDir::cleanPath(file).toUtf8(), QCryptographicHash::Sha1).toHex()));
}

// The choices of designs without a file, by their ids, for the session.
QHash<QString, QString>& unsavedChoices() {
  static QHash<QString, QString> choices;
  return choices;
}

// Whether label a comes before b in `order`, natural and case-insensitive;
// equal labels by their keys, so that the order is the same each time.
bool labelBefore(const QString& a, const QString& aKey, const QString& b, const QString& bKey, Qt::SortOrder order) {
  const int compared = naturalCompare(a, b);
  if (compared != 0) {
    return order == Qt::AscendingOrder ? compared < 0 : compared > 0;
  }
  return aKey < bKey;
}

int kindRank(ParameterHeading::Kind kind) {
  switch (kind) {
  case ParameterHeading::Kind::Path:
    return 0;
  case ParameterHeading::Kind::Formula:
    return 1;
  case ParameterHeading::Kind::Other:
    return 2;
  case ParameterHeading::Kind::NotUsed:
  case ParameterHeading::Kind::Parameter:
    break;
  }
  return 3;
}

// A reference's heading or use: its kind, key and label; false for a
// model reference without a path (none is expected).
struct Place {
  ParameterHeading::Kind kind = ParameterHeading::Kind::Path;
  QString key;
  QString label;
  ModelPath path;
};

QVector<Place> placesOf(const ParameterReference& reference) {
  QVector<Place> places;
  if (reference.kind == QStringLiteral("formula")) {
    places.append({ParameterHeading::Kind::Formula, QStringLiteral("formula ") + reference.parameter, reference.words,
                   ModelPath()});
  } else if (reference.kind == QStringLiteral("other") || reference.paths.isEmpty()) {
    places.append({ParameterHeading::Kind::Other, QStringLiteral("other ") + reference.words, reference.words,
                   ModelPath()});
  } else {
    for (const ModelPath& path : reference.paths) {
      places.append({ParameterHeading::Kind::Path, QStringLiteral("path ") + modelPathKey(path),
                     modelPathLabel(path), path});
    }
  }
  return places;
}

template <typename Item>
void sortByKindAndLabel(QVector<Item>& items, Qt::SortOrder order) {
  std::stable_sort(items.begin(), items.end(), [order](const Item& a, const Item& b) {
    const int left = kindRank(a.kind);
    const int right = kindRank(b.kind);
    if (left != right) {
      return left < right;
    }
    return labelBefore(a.label, a.key, b.label, b.key, order);
  });
}

} // namespace

QString ParameterGroupingChoice::text() const {
  const QString grouped = grouping == ParameterGrouping::Location ? QStringLiteral("location")
                          : grouping == ParameterGrouping::Name   ? QStringLiteral("name")
                                                                  : QStringLiteral("none");
  return QStringLiteral("%1 %2").arg(grouped,
                                     scope == ParameterGroupScope::All ? QStringLiteral("all") : QStringLiteral("user"));
}

ParameterGroupingChoice ParameterGroupingChoice::fromText(const QString& text) {
  ParameterGroupingChoice choice;
  const QStringList parts = text.split(QLatin1Char(' '), Qt::SkipEmptyParts);
  if (!parts.isEmpty()) {
    if (parts.first() == QStringLiteral("location")) {
      choice.grouping = ParameterGrouping::Location;
    } else if (parts.first() == QStringLiteral("name")) {
      choice.grouping = ParameterGrouping::Name;
    }
  }
  if (parts.size() > 1 && parts.at(1) == QStringLiteral("all")) {
    choice.scope = ParameterGroupScope::All;
  }
  return choice;
}

ParameterGroupingChoice ParameterGroupingChoice::load(const QString& file, const QString& design) {
  if (!file.isEmpty()) {
    return fromText(QSettings().value(settingsKey(file)).toString());
  }
  return fromText(unsavedChoices().value(design));
}

void ParameterGroupingChoice::save(const QString& file, const QString& design) const {
  if (!file.isEmpty()) {
    QSettings().setValue(settingsKey(file), text());
  } else if (!design.isEmpty()) {
    unsavedChoices().insert(design, text());
  }
}

QString modelPathKey(const ModelPath& path) {
  QStringList parts;
  for (const ModelPlace& place : path) {
    parts << QStringLiteral("%1:%2@%3").arg(QLatin1String(placeKindName(place.kind)), place.uid, place.occurrence);
  }
  return parts.join(QLatin1Char('|'));
}

QString modelPathLabel(const ModelPath& path) {
  QStringList names;
  for (const ModelPlace& place : path) {
    names << place.name;
  }
  return names.join(pathSeparator());
}

QVector<QPair<int, int>> modelPathSpans(const ModelPath& path) {
  QVector<QPair<int, int>> spans;
  int at = 0;
  for (const ModelPlace& place : path) {
    spans.append({at, static_cast<int>(place.name.size())});
    at += static_cast<int>(place.name.size() + pathSeparator().size());
  }
  return spans;
}

QHash<QString, QVector<ParameterReference>> readParameterLocations(const QJsonObject& answer) {
  QHash<QString, QVector<ParameterReference>> found;
  for (const QJsonValue& value : answer.value(QStringLiteral("parameters")).toArray()) {
    const QJsonObject parameter = value.toObject();
    QVector<ParameterReference>& references = found[text(parameter, "name")];
    for (const QJsonValue& entry : parameter.value(QStringLiteral("references")).toArray()) {
      const QJsonObject use = entry.toObject();
      ParameterReference reference;
      reference.kind = text(use, "kind");
      reference.own = use.value(QStringLiteral("own")).toBool();
      reference.parameter = text(use, "parameter");
      // Where Used's words of the use (mitcad#3112): every one is direct.
      QJsonObject direct = use;
      direct.insert(QStringLiteral("via"), QJsonArray());
      const WhereUsedRow row = whereUsedRow(direct);
      reference.words = row.use;
      reference.value = row.value;
      for (const QJsonValue& pathValue : use.value(QStringLiteral("paths")).toArray()) {
        ModelPath path;
        for (const QJsonValue& placeValue : pathValue.toArray()) {
          const QJsonObject object = placeValue.toObject();
          ModelPlace place;
          place.kind = placeKind(text(object, "kind"));
          place.uid = text(object, "uid");
          place.name = text(object, "name");
          place.occurrence = text(object, "occurrence");
          place.feature = text(object, "feature");
          path.append(place);
        }
        if (!path.isEmpty()) {
          reference.paths.append(path);
        }
      }
      references.append(reference);
    }
  }
  return found;
}

bool featureHasValues(const QHash<QString, QVector<ParameterReference>>& references, const QString& uid) {
  for (const QVector<ParameterReference>& uses : references) {
    for (const ParameterReference& use : uses) {
      if (use.kind != QStringLiteral("field")) {
        continue;
      }
      for (const ModelPath& path : use.paths) {
        for (const ModelPlace& place : path) {
          if (place.kind == ModelPlace::Kind::Feature && place.uid == uid) {
            return true;
          }
        }
      }
    }
  }
  return false;
}

QVector<ParameterHeading> locationHeadings(const QStringList& names,
                                           const QHash<QString, QVector<ParameterReference>>& references,
                                           Qt::SortOrder order) {
  QVector<ParameterHeading> headings;
  QHash<QString, int> byKey;
  ParameterHeading notUsed;
  notUsed.kind = ParameterHeading::Kind::NotUsed;
  notUsed.key = QStringLiteral("not used");
  notUsed.label = notUsedLabel();
  for (const QString& name : names) {
    const QVector<ParameterReference> own = references.value(name);
    if (own.isEmpty()) {
      notUsed.parameters << name;
      continue;
    }
    for (const ParameterReference& reference : own) {
      for (const Place& place : placesOf(reference)) {
        auto at = byKey.constFind(place.key);
        if (at == byKey.cend()) {
          ParameterHeading heading;
          heading.kind = place.kind;
          heading.key = place.key;
          heading.label = place.label;
          heading.path = place.path;
          at = byKey.insert(place.key, static_cast<int>(headings.size()));
          headings.append(heading);
        }
        QStringList& under = headings[at.value()].parameters;
        if (!under.contains(name)) {
          under << name;
        }
      }
    }
  }
  sortByKindAndLabel(headings, order);
  if (!notUsed.parameters.isEmpty()) {
    headings.append(notUsed);
  }
  return headings;
}

QVector<ParameterHeading> nameHeadings(const QStringList& names,
                                       const QHash<QString, QVector<ParameterReference>>& references,
                                       Qt::SortOrder order) {
  QVector<ParameterHeading> headings;
  for (const QString& name : names) {
    ParameterHeading heading;
    heading.kind = ParameterHeading::Kind::Parameter;
    heading.key = QStringLiteral("parameter ") + name;
    heading.label = name;
    heading.parameters << name;
    QHash<QString, int> byKey;
    for (const ParameterReference& reference : references.value(name)) {
      for (const Place& place : placesOf(reference)) {
        // The same place used twice (two fields of one feature): one row,
        // with both uses in its words.
        const QString detail = place.kind == ParameterHeading::Kind::Path ? reference.words : QString();
        const auto at = byKey.constFind(place.key);
        if (at != byKey.cend()) {
          QString& words = heading.uses[at.value()].detail;
          if (!detail.isEmpty() && !words.split(QStringLiteral("; ")).contains(detail)) {
            words = words.isEmpty() ? detail : words + QStringLiteral("; ") + detail;
          }
          continue;
        }
        byKey.insert(place.key, static_cast<int>(heading.uses.size()));
        heading.uses.append({place.kind, place.key, place.label, detail, place.path});
      }
    }
    sortByKindAndLabel(heading.uses, order);
    headings.append(heading);
  }
  return headings;
}

QString notUsedLabel() { return QCoreApplication::translate("mitcad::ParametersDialog", "Not Used"); }

QString noUsesLabel() { return QCoreApplication::translate("mitcad::ParametersDialog", "No uses"); }

} // namespace mitcad
