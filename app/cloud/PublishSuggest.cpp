// SPDX-License-Identifier: MIT
#include "PublishSuggest.hpp"

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonValue>

#include "SpaceData.hpp"

namespace mitcad::publish_suggest {
namespace {

// The context lupdate gives tr() in this namespace, where the catalogue keeps these texts.
QString tr(const char* text) { return QCoreApplication::translate("mitcad::publish_suggest", text); }

const QString kExtrasPrefix = QStringLiteral("Extra categories:");

QString compact(const QJsonValue& value) {
  if (value.isArray()) {
    return QString::fromUtf8(QJsonDocument(value.toArray()).toJson(QJsonDocument::Compact));
  }
  return QString::fromUtf8(QJsonDocument(value.toObject()).toJson(QJsonDocument::Compact));
}

QStringList strings(const QJsonValue& value) {
  QStringList out;
  for (const QJsonValue& entry : value.toArray()) {
    if (entry.isString()) {
      out << entry.toString();
    }
  }
  return out;
}

bool isExtrasLine(const QString& line) {
  return line.trimmed().startsWith(kExtrasPrefix, Qt::CaseInsensitive);
}

} // namespace

Message message(const FormState& state) {
  Message out;
  out.text = tr("Suggest a title, a description, tags and a category for publishing “%1” in the MitCad Cloud "
                "Community gallery.")
                 .arg(state.design);
  QJsonArray categories;
  for (const Category& category : state.categories) {
    categories.append(QJsonObject{{QStringLiteral("id"), category.id}, {QStringLiteral("name"), category.name}});
  }
  const QJsonObject form{{QStringLiteral("title"), state.title},
                         {QStringLiteral("description"), state.description},
                         {QStringLiteral("tags"), QJsonArray::fromStringList(state.tags)},
                         {QStringLiteral("category"), state.category}};
  const bool addCard = state.form == Form::AddCard;
  QStringList lines;
  lines << (addCard ? QStringLiteral("The user pressed Suggest with AI in MitCad Cloud's publish form on the Start "
                                     "page (Publish Design to MitCad Cloud): a copy of the open design becomes a "
                                     "project of its own, named after the form's title, and is published in the "
                                     "Community gallery when the user presses Publish.")
                    : QStringLiteral("The user pressed Suggest with AI in a MitCad Cloud project's Publish… form on "
                                     "the Start page: the project's designs are published in the Community gallery "
                                     "when the user presses Publish."));
  lines << (addCard ? QStringLiteral("Design: %1").arg(state.design) : QStringLiteral("Project: %1").arg(state.design));
  if (!addCard && !state.designs.isEmpty()) {
    lines << QStringLiteral("The project's designs (the open design may not be one of them): %1")
                 .arg(state.designs.join(QStringLiteral(", ")));
  }
  lines << QStringLiteral("The form now: %1").arg(compact(form));
  lines << QStringLiteral("The gallery's categories (the form's Category): %1").arg(compact(categories));
  lines << QStringLiteral("The task:");
  lines << QStringLiteral("1. Look at the part: the attached view; take more views with ui_screenshot or model_render "
                          "and read sizes with model_query if they help. Change nothing: no model_command, no saves.");
  lines << QStringLiteral("2. Ask the user in one short message what it is and what it is used for, then end your "
                          "turn and wait for the answer. Skip the question when the name and the look already say "
                          "it.");
  lines << QStringLiteral("3. Then call cloud_publish_suggest once with a title, a description of a few sentences, "
                          "up to %1 tags, the best category from the list above (its id) and up to %2 "
                          "extra_categories that would fit better but are not in the list.")
               .arg(kMaxTags)
               .arg(kMaxExtras);
  lines << QStringLiteral("4. Tell the user in one line that the form is filled and that they check it before "
                          "Publish. Never publish, save or change the design.");
  out.context = lines.join(QLatin1Char('\n'));
  return out;
}

QStringList cleanExtras(const QStringList& extras) {
  QStringList out;
  for (const QString& raw : extras) {
    const QString name = raw.simplified();
    if (name.isEmpty() || out.contains(name, Qt::CaseInsensitive)) {
      continue;
    }
    out << name;
    if (out.size() == kMaxExtras) {
      break;
    }
  }
  return out;
}

QString extrasLine(const QStringList& extras) {
  return extras.isEmpty() ? QString() : kExtrasPrefix + QLatin1Char(' ') + extras.join(QStringLiteral(", "));
}

QString withExtras(const QString& description, const QStringList& extras) {
  QStringList kept;
  for (const QString& line : description.split(QLatin1Char('\n'))) {
    if (!isExtrasLine(line)) {
      kept << line;
    }
  }
  // The text without the old line, its trailing empty lines and spaces
  // left out.
  QString text = kept.join(QLatin1Char('\n'));
  while (!text.isEmpty() && text.back().isSpace()) {
    text.chop(1);
  }
  const QString line = extrasLine(extras);
  if (line.isEmpty()) {
    return text;
  }
  return text.isEmpty() ? line : text + QStringLiteral("\n\n") + line;
}

QStringList Fill::fields() const {
  QStringList out;
  if (title) {
    out << QStringLiteral("title");
  }
  if (description) {
    out << QStringLiteral("description");
  }
  if (tags) {
    out << QStringLiteral("tags");
  }
  if (category) {
    out << QStringLiteral("category");
  }
  return out;
}

QJsonObject Fill::result(Form form) const {
  QJsonObject out{{QStringLiteral("form"), form == Form::AddCard ? QStringLiteral("add_card")
                                                                  : QStringLiteral("project_card")},
                  {QStringLiteral("filled"), QJsonArray::fromStringList(fields())},
                  {QStringLiteral("extra_categories"), QJsonArray::fromStringList(extras)},
                  {QStringLiteral("published"), false},
                  {QStringLiteral("note"), QStringLiteral("Only the form was filled: the user checks it and presses "
                                                          "Publish; nothing was published or saved.")}};
  if (title) {
    out.insert(QStringLiteral("title"), *title);
  }
  if (description) {
    out.insert(QStringLiteral("description"), *description);
  }
  if (tags) {
    out.insert(QStringLiteral("tags"), QJsonArray::fromStringList(*tags));
  }
  if (category) {
    out.insert(QStringLiteral("category"), *category);
  }
  return out;
}

Fill fill(const QJsonObject& arguments, const QString& description, const QVector<Category>& categories,
          bool titleIsName) {
  Fill out;
  const auto refuse = [](const QString& error) {
    Fill refused;
    refused.error = error;
    return refused;
  };
  // An empty text is left as it is.
  const QString title = arguments.value(QStringLiteral("title")).toString().trimmed();
  if (!title.isEmpty()) {
    if (titleIsName) {
      const QString problem = spaces::nameProblem(title);
      if (!problem.isEmpty()) {
        return refuse(QStringLiteral("The title is also the new project's name: %1").arg(problem));
      }
    }
    out.title = title;
  }
  const QString category = arguments.value(QStringLiteral("category")).toString().trimmed();
  if (!category.isEmpty()) {
    // By its id, else by its id or name in any case.
    const Category* found = nullptr;
    for (const Category& entry : categories) {
      if (entry.id == category) {
        found = &entry;
        break;
      }
    }
    for (const Category& entry : categories) {
      if (found == nullptr && (entry.id.compare(category, Qt::CaseInsensitive) == 0 ||
                               entry.name.compare(category, Qt::CaseInsensitive) == 0)) {
        found = &entry;
      }
    }
    if (categories.isEmpty()) {
      return refuse(QStringLiteral("The gallery's categories are not read yet: call again in a moment."));
    }
    if (found == nullptr) {
      QStringList allowed;
      for (const Category& entry : categories) {
        allowed << entry.id;
      }
      return refuse(QStringLiteral("Unknown category \"%1\": the gallery's categories are %2. One that is not in "
                                   "the list goes in extra_categories.")
                        .arg(category, allowed.join(QStringLiteral(", "))));
    }
    out.category = found->id;
  }
  if (arguments.contains(QStringLiteral("tags"))) {
    // As typed ones are kept (lower case, spaces as hyphens), at most 8.
    out.tags = spaces::tagsFromText(strings(arguments.value(QStringLiteral("tags"))).join(QLatin1Char(',')))
                   .mid(0, kMaxTags);
  }
  const QString given = arguments.value(QStringLiteral("description")).toString().trimmed();
  const bool extrasGiven = arguments.contains(QStringLiteral("extra_categories"));
  out.extras = cleanExtras(strings(arguments.value(QStringLiteral("extra_categories"))));
  if (!given.isEmpty() || extrasGiven) {
    const QString base = given.isEmpty() ? description : given;
    out.description = extrasGiven ? withExtras(base, out.extras) : base;
  }
  if (out.fields().isEmpty()) {
    return refuse(QStringLiteral("Nothing to fill: give a title, a description, tags, a category or "
                                 "extra_categories."));
  }
  return out;
}

QString noFormText() {
  return QStringLiteral("No publish form is open on the Start page: the user opens Publish Design to MitCad Cloud… "
                        "or a cloud project's Publish… there and presses Suggest with AI. Nothing was changed.");
}

QString askedLine(Form form) {
  return form == Form::AddCard ? QStringLiteral("Start page add card: AI suggestion asked")
                               : QStringLiteral("Start page project card: AI suggestion asked");
}

QString filledLine(Form form, const Fill& filled) {
  QString line = (form == Form::AddCard ? QStringLiteral("Start page add card: AI filled %1")
                                        : QStringLiteral("Start page project card: AI filled %1"))
                     .arg(filled.fields().join(QStringLiteral(", ")));
  if (filled.extras.size() == 1) {
    line += QStringLiteral(" (1 extra category)");
  } else if (filled.extras.size() > 1) {
    line += QStringLiteral(" (%1 extra categories)").arg(filled.extras.size());
  }
  return line;
}

} // namespace mitcad::publish_suggest
