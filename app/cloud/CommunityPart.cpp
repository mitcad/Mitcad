// SPDX-License-Identifier: MIT
#include "CommunityPart.hpp"

#include <QCoreApplication>
#include <QDir>
#include <QFileInfo>
#include <QJsonValue>
#include <QStandardPaths>

namespace mitcad::community {
namespace {

// The context lupdate gives tr() in this namespace, where the catalogue keeps these texts.
QString tr(const char* text) { return QCoreApplication::translate("mitcad::community", text); }

} // namespace

Part readPart(const QJsonObject& answer) {
  Part part;
  if (answer.value(QStringLiteral("error")).isObject()) {
    return part;
  }
  part.root = answer.value(QStringLiteral("root")).toString();
  for (const QJsonValue& value : answer.value(QStringLiteral("designs")).toArray()) {
    if (!value.toString().isEmpty()) {
      part.designs << value.toString();
    }
  }
  part.cached = answer.value(QStringLiteral("cached")).toBool();
  const QJsonObject record = answer.value(QStringLiteral("part")).toObject();
  part.service = record.value(QStringLiteral("service")).toString();
  const QJsonObject origin = record.value(QStringLiteral("publication")).toObject();
  part.publicationId = origin.value(QStringLiteral("id")).toString();
  part.shortId = origin.value(QStringLiteral("short_id")).toString();
  if (part.shortId.isEmpty()) {
    part.shortId = part.publicationId;
  }
  const QString url = origin.value(QStringLiteral("url")).toString();
  part.url = url.startsWith(QLatin1String("https://")) || url.startsWith(QLatin1String("http://")) ? url : QString();
  part.title = origin.value(QStringLiteral("title")).toString();
  part.licence = origin.value(QStringLiteral("licence")).toString();
  part.author = origin.value(QStringLiteral("author")).toString();
  part.projectId = origin.value(QStringLiteral("project_id")).toString();
  part.publishedAt = origin.value(QStringLiteral("created_at")).toString();
  part.attributionLine = origin.value(QStringLiteral("attribution_line")).toString();
  part.draft = origin.value(QStringLiteral("state")).toString() == QLatin1String("draft");
  part.read = !part.root.isEmpty() && !part.designs.isEmpty();
  return part;
}

QString partsFolder() {
  const QString given = qEnvironmentVariable("MITCAD_COMMUNITY_PARTS_DIR"); // tests
  if (!given.isEmpty()) {
    return QDir::cleanPath(given);
  }
  const QString data = QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation);
  return data.isEmpty() ? QString() : QDir(data).filePath(QStringLiteral("community-parts"));
}

QString partDesign(const Part& part, const QString& chosen) {
  if (part.designs.isEmpty()) {
    return {};
  }
  if (!chosen.isEmpty()) {
    // The paths in the answer are the folder's own joined with the
    // publication's, with '/' or the system's separator.
    const QString wanted = QDir::cleanPath(QDir(QDir::fromNativeSeparators(part.root)).filePath(chosen));
    for (const QString& design : part.designs) {
      if (QDir::cleanPath(QDir::fromNativeSeparators(design)) == wanted) {
        return design;
      }
    }
  }
  return part.designs.constFirst();
}

QString propertySet() { return QStringLiteral("Community"); }

QVector<PartProperty> partProperties(const Part& part, const Meta& meta) {
  QVector<PartProperty> properties;
  const auto add = [&properties](const QString& key, const QString& value) {
    if (!value.trimmed().isEmpty()) {
      properties.append({key, value.trimmed()});
    }
  };
  add(QStringLiteral("Title"), part.title);
  add(QStringLiteral("Author"), part.author);
  add(QStringLiteral("License"), part.licence);
  // The attribution where the license asks for it; a license the gallery
  // does not name keeps it too, to be safe.
  const Licence* licence = meta.licence(part.licence);
  if (licence == nullptr || licence->attribution) {
    add(QStringLiteral("Attribution"), part.attributionLine);
  }
  add(QStringLiteral("Page"), part.url);
  add(QStringLiteral("Publication"), part.publicationId);
  add(QStringLiteral("Project"), part.projectId);
  add(QStringLiteral("Published"), part.publishedAt.left(10));
  add(QStringLiteral("State"), part.draft ? tr("Draft") : tr("Published"));
  return properties;
}

QJsonArray propertyCommands(const QString& component, const Part& part, const Meta& meta) {
  QJsonArray commands;
  for (const PartProperty& property : partProperties(part, meta)) {
    commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_property")},
                                {QStringLiteral("owner"), component},
                                {QStringLiteral("set"), propertySet()},
                                {QStringLiteral("key"), property.key},
                                {QStringLiteral("type"), QStringLiteral("text")},
                                {QStringLiteral("value"), property.value}});
  }
  return commands;
}

QString insertLabel(const Part& part) {
  const QString title = part.title.isEmpty() ? QFileInfo(partDesign(part, QString())).completeBaseName() : part.title;
  return tr("Insert %1 from the Community").arg(title);
}

QString insertCardsLine(const QVector<Card>& cards, qint64 total) {
  QStringList keys;
  for (const Card& card : cards) {
    keys << QStringLiteral("%1 %2%3").arg(card.shortId, card.title,
                                          card.draft ? QStringLiteral(" (draft)") : QString());
  }
  QString line = QStringLiteral("Insert from Community cards: %1 of %2").arg(cards.size()).arg(total);
  if (!keys.isEmpty()) {
    line += QStringLiteral(" (%1)").arg(keys.join(QStringLiteral(" | ")));
  }
  return line;
}

} // namespace mitcad::community
