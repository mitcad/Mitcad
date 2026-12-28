// SPDX-License-Identifier: MIT
#include "TextProfiles.hpp"

#include <algorithm>
#include <exception>
#include <memory>
#include <utility>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QRegularExpression>
#include <QSet>

#include "Command.hpp"

namespace mitcad {

namespace {

// Where a profile is: its sketch and the occurrence it was picked at.
struct Place {
  QString sketch;
  QString occurrence;
};

// Whether `item` is a profile at `place`; an entry without an occurrence is
// at any (the command's own, until the view places it).
bool isAt(const SelectionItem& item, const Place& place) {
  return item.kind == SelectKind::Profile && item.owner == place.sketch &&
         (item.occurrence == place.occurrence || item.occurrence.isEmpty() || place.occurrence.isEmpty());
}

bool holdsLetter(const Selection& items, const Place& place) {
  return std::any_of(items.cbegin(), items.cend(), [&place](const SelectionItem& item) {
    return isAt(item, place) && (isWholeTextProfile(item) || namesLetter(item.name));
  });
}

// The regions `item` means, read off `texts` where they list its key.
QStringList regionsOf(const SelectionItem& item, const QVector<TextProfile>& texts, const ItemResolver& resolve) {
  for (const TextProfile& text : texts) {
    if (text.ink.contains(item.name) || text.openings.contains(item.name)) {
      return {item.name};
    }
    if (item.name == textProfileItem(item.owner, text.text).name) {
      return text.ink;
    }
  }
  const QStringList regions = resolve ? resolve(item) : QStringList();
  return regions.isEmpty() ? QStringList{item.name} : regions;
}

bool allIn(const QStringList& regions, const QStringList& all) {
  return std::all_of(regions.cbegin(), regions.cend(),
                     [&all](const QString& region) { return all.contains(region); });
}

bool anyIn(const QStringList& regions, const QStringList& all) {
  return std::any_of(regions.cbegin(), regions.cend(),
                     [&all](const QString& region) { return all.contains(region); });
}

// `items` with the letters of `text` at `place` as the text, when they are
// all there and one of them is not in `before`.
Selection withText(const Selection& before, const Selection& items, const Place& place, const TextProfile& text,
                   const QVector<TextProfile>& texts, const ItemResolver& resolve) {
  if (text.ink.isEmpty()) {
    return items;
  }
  const SelectionItem whole = textProfileItem(place.sketch, text.text, place.occurrence);
  QSet<QString> covered;
  QSet<qsizetype> letters; // the entries that are nothing but letters of the text
  bool added = false;
  bool held = false;
  for (qsizetype i = 0; i < items.size(); ++i) {
    const SelectionItem& item = items.at(i);
    if (!isAt(item, place)) {
      continue;
    }
    const QStringList regions = regionsOf(item, texts, resolve);
    if (!anyIn(regions, text.ink)) {
      continue;
    }
    covered.unite(QSet<QString>(regions.cbegin(), regions.cend()));
    added = added || !before.contains(item);
    if (item.name == whole.name) {
      held = true;
    } else if (!isWholeTextProfile(item) && allIn(regions, text.ink)) {
      letters.insert(i);
    }
  }
  const bool complete = std::all_of(text.ink.cbegin(), text.ink.cend(),
                                    [&covered](const QString& region) { return covered.contains(region); });
  if (!added || !complete || letters.isEmpty()) {
    return items;
  }
  Selection result;
  for (qsizetype i = 0; i < items.size(); ++i) {
    if (!letters.contains(i)) {
      result.append(items.at(i));
    } else if (!held) {
      SelectionItem entry = whole;
      if (entry.occurrence.isEmpty()) {
        entry.occurrence = items.at(i).occurrence;
      }
      result.append(entry);
      held = true;
    }
  }
  return result;
}

} // namespace

bool namesLetter(const QString& region) {
  static const QRegularExpression letter(QStringLiteral("\\bt\\d+\\.g\\d"));
  return letter.match(region).hasMatch();
}

QVector<TextProfile> textProfilesOf(const QString& sketch, const CommandContext& context) {
  QVector<TextProfile> texts;
  const auto of = [&texts](const QString& id) -> TextProfile& {
    const auto known =
        std::find_if(texts.begin(), texts.end(), [&id](const TextProfile& text) { return text.text == id; });
    if (known != texts.end()) {
      return *known;
    }
    texts.append(TextProfile{id, {}, {}, true});
    return texts.last();
  };
  try {
    const QJsonArray rows = context
                                .query({{QStringLiteral("query"), QStringLiteral("profiles")},
                                        {QStringLiteral("sketch"), sketch},
                                        {QStringLiteral("texts"), true}})
                                .toArray();
    for (const QJsonValue& value : rows) {
      const QJsonObject row = value.toObject();
      if (row.value(QStringLiteral("sketch")).toString() != sketch) {
        continue;
      }
      const QString region = row.value(QStringLiteral("region")).toString();
      for (const QJsonValue& id : row.value(QStringLiteral("text_ink")).toArray()) {
        TextProfile& text = of(id.toString());
        text.ink << region;
        text.unused = text.unused && !row.value(QStringLiteral("consumed")).toBool();
      }
      for (const QJsonValue& id : row.value(QStringLiteral("text_openings")).toArray()) {
        of(id.toString()).openings << region;
      }
    }
  } catch (const std::exception&) {
    return {}; // a sketch the model does not know: its regions stay as picked
  }
  texts.erase(std::remove_if(texts.begin(), texts.end(), [](const TextProfile& text) { return text.ink.isEmpty(); }),
              texts.end());
  return texts;
}

ItemResolver profileResolver(const CommandContext& context) {
  auto known = std::make_shared<QHash<QString, QStringList>>();
  const CommandContext* model = &context;
  return [model, known](const SelectionItem& item) -> QStringList {
    if (item.kind != SelectKind::Profile) {
      return {};
    }
    const QString key = item.owner + QLatin1Char('|') + item.name;
    const auto found = known->constFind(key);
    if (found != known->cend()) {
      return found.value();
    }
    // Every region the key means now, the main one first: all pieces of a
    // region a sketch edit split (mitcad#407, #410).
    QStringList regions;
    try {
      const QJsonObject answer = model->query({{QStringLiteral("query"), QStringLiteral("profile")},
                                               {QStringLiteral("sketch"), item.owner},
                                               {QStringLiteral("region"), item.name}})
                                     .toObject();
      for (const QJsonValue& region : answer.value(QStringLiteral("regions")).toArray()) {
        regions << region.toString();
      }
      const QString main = answer.value(QStringLiteral("region")).toString();
      if (regions.isEmpty() && !main.isEmpty()) {
        regions << main;
      }
    } catch (const std::exception&) {
      // A sketch or key the model does not know: only equal keys are one.
    }
    known->insert(key, regions);
    return regions;
  };
}

SelectionItem textProfileItem(const QString& sketch, const QString& text, const QString& occurrence) {
  return {SelectKind::Profile, sketch, QStringLiteral("r{%1}").arg(text), QStringLiteral("plane"), occurrence};
}

Selection withWholeTexts(const Selection& before, const Selection& after, const ItemResolver& resolve,
                         const TextProfilesOf& texts) {
  QVector<Place> places;
  for (const SelectionItem& item : after) {
    const bool known = std::any_of(places.cbegin(), places.cend(), [&item](const Place& place) {
      return place.sketch == item.owner && place.occurrence == item.occurrence;
    });
    if (item.kind == SelectKind::Profile && !known && !before.contains(item)) {
      places.append(Place{item.owner, item.occurrence});
    }
  }
  Selection items = after;
  for (const Place& place : std::as_const(places)) {
    if (!holdsLetter(items, place)) {
      continue;
    }
    const QVector<TextProfile> all = texts(place.sketch);
    for (const TextProfile& text : all) {
      items = withText(before, items, place, text, all, resolve);
    }
  }
  return items;
}

Selection withWholeTexts(const Selection& before, const Selection& after, const CommandContext& context) {
  return withWholeTexts(before, after, profileResolver(context),
                        [&context](const QString& sketch) { return textProfilesOf(sketch, context); });
}

Selection withoutFramedOpenings(const Selection& framed, const ItemResolver& resolve, const TextProfilesOf& texts) {
  Selection kept;
  QHash<QString, QVector<TextProfile>> known;
  for (const SelectionItem& item : framed) {
    const Place place{item.owner, item.occurrence};
    if (item.kind != SelectKind::Profile || !holdsLetter(framed, place)) {
      kept.append(item);
      continue;
    }
    if (!known.contains(item.owner)) {
      known.insert(item.owner, texts(item.owner));
    }
    const QVector<TextProfile> all = known.value(item.owner);
    const QStringList regions = regionsOf(item, all, resolve);
    const bool opening = std::any_of(all.cbegin(), all.cend(), [&](const TextProfile& text) {
      return allIn(regions, text.openings) &&
             std::any_of(framed.cbegin(), framed.cend(), [&](const SelectionItem& other) {
               return isAt(other, place) && anyIn(regionsOf(other, all, resolve), text.ink);
             });
    });
    if (!opening) {
      kept.append(item);
    }
  }
  return kept;
}

Selection withLettersOfTexts(const Selection& items, const CommandContext& context) {
  const ItemResolver resolve = profileResolver(context);
  Selection letters;
  for (const SelectionItem& item : items) {
    const QStringList regions = isWholeTextProfile(item) ? resolve(item) : QStringList();
    if (regions.isEmpty()) {
      letters.append(item);
      continue;
    }
    for (const QString& region : regions) {
      SelectionItem letter = item;
      letter.name = region;
      letter.at.reset();
      letters.append(letter);
    }
  }
  return letters;
}

} // namespace mitcad
