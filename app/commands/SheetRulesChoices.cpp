// SPDX-License-Identifier: MIT
#include "SheetRulesChoices.hpp"

#include <algorithm>
#include <exception>
#include <initializer_list>
#include <utility>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonValue>
#include <QObject>

#include "../browser/DocumentHost.hpp"
#include "../framework/Command.hpp"
#include "SheetLimitInputs.hpp"

namespace mitcad::cmd {
namespace {

const QString kPrefix = QStringLiteral("library:");

struct Read {
  // As the query lists them: by place, category and name.
  QVector<LibraryRules> rules;
  QString body;
};

Read& read() {
  static Read libraries;
  return libraries;
}

QString text(const QJsonObject& object, const char* field) { return object.value(QLatin1String(field)).toString(); }

// `library:<place>:<id>` taken apart; an id has no colon.
bool parts(const QString& choice, QString& library, QString& id) {
  if (!choice.startsWith(kPrefix)) {
    return false;
  }
  const QString rest = choice.mid(kPrefix.size());
  const qsizetype colon = rest.indexOf(QLatin1Char(':'));
  if (colon <= 0) {
    return false;
  }
  library = rest.left(colon);
  id = rest.mid(colon + 1);
  return !id.isEmpty();
}

} // namespace

QString sheetRulesShownName(const QString& library, const QString& category, const QString& name) {
  if (library != QStringLiteral("built_in") || category.isEmpty() || !name.startsWith(category)) {
    return name;
  }
  return QCoreApplication::translate("Choice", category.toUtf8().constData()) + name.mid(category.size());
}

QString sheetRulesAllowanceText(const QJsonObject& rules) {
  const QJsonObject allowance = rules.value(QStringLiteral("allowance")).toObject();
  const QString type = text(allowance, "type");
  const char* name = nullptr;
  if (type == QStringLiteral("bend_allowance")) {
    name = "Bend Allowance";
  } else if (type == QStringLiteral("bend_deduction")) {
    name = "Bend Deduction";
  } else if (type == QStringLiteral("crease_table")) {
    name = "Crease Table";
  } else if (type == QStringLiteral("kerf_bend")) {
    name = "Kerf Bend";
  } else if (type == QStringLiteral("bend_table")) {
    name = "Bend Table";
  } else if (type == QStringLiteral("equation")) {
    name = "Equation";
  } else {
    return QObject::tr("K %1").arg(QString::number(allowance.value(QStringLiteral("k")).toDouble(), 'g', 6));
  }
  return QCoreApplication::translate("Choice", name);
}

QString sheetRulesProject(const CommandContext& context) {
  const auto* host = dynamic_cast<const DocumentHost*>(&context);
  return host != nullptr ? host->projectFolder() : QString();
}

void readSheetRulesLibrary(const CommandContext& context, const QString& body) {
  Read& libraries = read();
  libraries = Read();
  libraries.body = body;
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("sheet_rules_library")}};
  const QString project = sheetRulesProject(context);
  if (!project.isEmpty()) {
    request.insert(QStringLiteral("project"), project);
  }
  if (!body.isEmpty()) {
    request.insert(QStringLiteral("body"), body);
  }
  QJsonObject answer;
  try {
    answer = context.queryObject(request);
  } catch (const std::exception&) {
    return; // the design's own rules and New Rules are offered all the same
  }
  for (const QJsonValue& placeValue : answer.value(QStringLiteral("places")).toArray()) {
    for (const QJsonValue& value : placeValue.toObject().value(QStringLiteral("rules")).toArray()) {
      const QJsonObject item = value.toObject();
      LibraryRules rules;
      rules.library = text(item, "library");
      rules.id = text(item, "id");
      rules.key = kPrefix + rules.library + QLatin1Char(':') + rules.id;
      rules.name = text(item, "name");
      rules.shownName = sheetRulesShownName(rules.library, text(item, "category"), rules.name);
      rules.version = item.value(QStringLiteral("version")).toInt();
      rules.forMaterial = item.value(QStringLiteral("for_material")).toBool();
      rules.rules = item.value(QStringLiteral("rules")).toObject();
      libraries.rules.append(rules);
    }
  }
  // Those for the sheet's material first in each place.
  auto place = libraries.rules.begin();
  while (place != libraries.rules.end()) {
    const QString library = place->library;
    const auto end = std::find_if(place, libraries.rules.end(),
                                  [&library](const LibraryRules& rules) { return rules.library != library; });
    std::stable_partition(place, end, [](const LibraryRules& rules) { return rules.forMaterial; });
    place = end;
  }
}

Choices libraryRulesChoices(const CommandContext& context, const QString& body) {
  if (read().body != body) {
    readSheetRulesLibrary(context, body);
  }
  Choices choices;
  QString library;
  for (const LibraryRules& rules : std::as_const(read().rules)) {
    if (rules.library != library) {
      library = rules.library;
      choices.append({choiceHeadingPrefix() + library, sheetRulesPlaceName(library)});
    }
    choices.append({rules.key, rules.shownName});
  }
  return choices;
}

bool isLibraryRules(const QString& choice) { return choice.startsWith(kPrefix); }

const LibraryRules* libraryRulesOf(const QString& choice) {
  if (!isLibraryRules(choice)) {
    return nullptr;
  }
  const QVector<LibraryRules>& rules = std::as_const(read()).rules;
  const auto found =
      std::find_if(rules.cbegin(), rules.cend(), [&choice](const LibraryRules& each) { return each.key == choice; });
  return found != rules.cend() ? &*found : nullptr;
}

QJsonObject libraryRulesValue(const QString& choice, const CommandContext& context) {
  QString library;
  QString id;
  if (!parts(choice, library, id)) {
    return {};
  }
  QJsonObject named{{QStringLiteral("library"), library}, {QStringLiteral("id"), id}};
  const QString project = sheetRulesProject(context);
  if (!project.isEmpty()) {
    named.insert(QStringLiteral("project"), project);
  }
  return {{QStringLiteral("library_rules"), named}};
}

QString libraryRulesName(const QString& choice) {
  const LibraryRules* rules = libraryRulesOf(choice);
  return rules != nullptr ? rules->name : choice;
}

QJsonObject rulesAsTexts(const QJsonObject& rules) {
  const auto lengths = [](QJsonObject object, std::initializer_list<const char*> fields) {
    for (const char* field : fields) {
      const QString key = QLatin1String(field);
      if (object.value(key).isDouble()) {
        object.insert(key, QStringLiteral("%1 mm").arg(QString::number(object.value(key).toDouble(), 'g', 12)));
      }
    }
    return object;
  };
  QJsonObject texts = lengths(rules, {"thickness", "bend_radius", "kerf"});
  for (const char* relief : {"bend_relief", "corner_relief"}) {
    const QString key = QLatin1String(relief);
    texts.insert(key, lengths(rules.value(key).toObject(), {"width", "depth"}));
  }
  QJsonObject allowance = lengths(rules.value(QStringLiteral("allowance")).toObject(),
                                  {"allowance", "deduction", "slit_length", "gap", "pitch", "slit_width"});
  if (text(allowance, "type") == QStringLiteral("crease_table")) {
    QJsonArray rows;
    for (const QJsonValue& row : allowance.value(QStringLiteral("rows")).toArray()) {
      rows.append(lengths(row.toObject(), {"thickness", "allowance", "deduction"}));
    }
    allowance.insert(QStringLiteral("rows"), rows);
  }
  texts.insert(QStringLiteral("allowance"), allowance);
  // The limits for the Manufacturing Check (mitcad#7292).
  const QString limits = QStringLiteral("manufacturing");
  if (texts.contains(limits)) {
    texts.insert(limits, sheetLimitsAsTexts(texts.value(limits).toObject()));
  }
  return texts;
}

} // namespace mitcad::cmd
