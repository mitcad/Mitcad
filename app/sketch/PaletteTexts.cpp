// SPDX-License-Identifier: MIT
#include "PaletteTexts.hpp"

#include <utility>

#include <QJsonObject>
#include <QJsonValue>

#include "../browser/FeatureStatus.hpp"

namespace mitcad::sketch {

std::vector<PaletteNotice> paletteNotices(const QJsonArray& notices, const QStringList& warnings,
                                          const ShownText& shown) {
  std::vector<PaletteNotice> out;
  for (const QJsonValue& value : notices) {
    const QJsonObject notice = value.toObject();
    const NoticeLevel level = noticeLevelFromModel(notice.value(QStringLiteral("level")).toString());
    if (level == NoticeLevel::Error) {
      continue; // the status says it
    }
    const QString english = notice.value(QStringLiteral("message")).toString();
    if (level == NoticeLevel::Warning && warnings.contains(english)) {
      continue; // the warnings below list it
    }
    PaletteNotice item;
    item.level = level;
    item.english = english;
    item.shown = shown ? shown(english) : english;
    item.target = notice.value(QStringLiteral("target")).toString();
    out.push_back(std::move(item));
  }
  return out;
}

QString paletteWarningText(const QString& english, bool acknowledged, const ShownText& shown) {
  const QString text = shown ? shown(english) : english;
  return acknowledged ? acknowledgedWarningText(text) : text;
}

} // namespace mitcad::sketch
