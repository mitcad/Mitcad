// SPDX-License-Identifier: MIT
#pragma once

// Suggest with AI in MitCad Cloud's publish forms (mitcad#2609), the parts
// in plain Qt Core: the chat message the button sends (its text, shown in
// the chat, and the context the agent reads: the design, the form as it is,
// the gallery's categories and the task) and what the live MCP tool
// cloud_publish_suggest fills in the open form (only the fields given; the
// tags normalised as typed ones are, at most 8; the category one of the
// gallery's, else a refusal naming them; at most 3 extra categories as the
// description's last line, "Extra categories: A, B", replaced and never
// doubled). The forms are the Start page's add card in its publish form
// (files/StartAddCard.hpp, whose title is the new project's name) and a
// cloud project's Publish… (files/StartProjectCard.hpp). Nothing here
// publishes, saves or changes a design.
//
// Logs for UI tests (the forms write them): "Start page add card: AI
// suggestion asked" ("Start page project card: ..."), "Start page add card:
// AI filled title, description, tags, category (2 extra categories)" (the
// fields actually filled).

#include <optional>

#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad::publish_suggest {

// The most tags and extra categories a suggestion fills.
constexpr int kMaxTags = 8;
constexpr int kMaxExtras = 3;

// The publish forms.
enum class Form { AddCard, ProjectCard };

// A category of the gallery as a form's Category lists it.
struct Category {
  QString id;
  QString name;
};

// A form as the agent is told it.
struct FormState {
  Form form = Form::AddCard;
  QString design; // the design's name (the add card), the project's (the project card)
  QString title;
  QString description;
  QStringList tags;
  QString category; // its id ("" none chosen)
  QVector<Category> categories;
  QStringList designs; // the project card's designs, as paths in the project
};

// The chat message of Suggest with AI: `text` the user's line in the chat,
// `context` what the agent reads with it.
struct Message {
  QString text;
  QString context;
};
Message message(const FormState& state);

// Extra categories as a suggestion gives them: trimmed, the empty and the
// repeated ones (any case) left out, at most kMaxExtras.
QStringList cleanExtras(const QStringList& extras);
// `description` with its "Extra categories: ..." line (any of them) taken
// out and, with `extras`, "Extra categories: A, B" as its last line after an
// empty one.
QString withExtras(const QString& description, const QStringList& extras);
// The line itself ("" without extras).
QString extrasLine(const QStringList& extras);

// What a cloud_publish_suggest call fills: the fields given, or a refusal
// in words, which fills nothing.
struct Fill {
  QString error;
  std::optional<QString> title;
  std::optional<QString> description;
  std::optional<QStringList> tags;
  std::optional<QString> category; // the category's id
  QStringList extras;               // put in the description

  // "title", "description", "tags", "category": the fields filled, in
  // the form's order.
  QStringList fields() const;
  // The tool's answer.
  QJsonObject result(Form form) const;
};

// `arguments` are the tool's ({title?, description?, tags?, category?,
// extra_categories?}); `description` the form's description now (the
// extra categories go into it when no new one is given); `categories` the
// form's Category; `titleIsName`: the title is also the new project's name
// (the add card), so it is checked as one.
Fill fill(const QJsonObject& arguments, const QString& description, const QVector<Category>& categories,
          bool titleIsName);

// The refusal when no publish form is open.
QString noFormText();

// The forms' log lines.
QString askedLine(Form form);
QString filledLine(Form form, const Fill& filled);

} // namespace mitcad::publish_suggest
