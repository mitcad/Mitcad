// SPDX-License-Identifier: MIT
// Suggest with AI in MitCad Cloud's publish forms (mitcad#2609), the parts
// in Qt Core: the chat message the button sends (its line in the chat and
// the agent's context: the design, the form as it is, the gallery's
// categories and the task), and what cloud_publish_suggest fills: only the
// fields given, the tags as typed ones are kept (at most 8), the category
// one of the gallery's or a refusal naming them, the extra categories (at
// most 3) as the description's last line, replaced and never doubled; a
// refusal fills nothing.
#include "UnitTests.hpp"
#include "cloud/PublishSuggest.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "publish_suggest.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::publish_suggest;

QVector<Category> gallery() {
  return {{QStringLiteral("Mechanical"), QStringLiteral("Mechanical")},
          {QStringLiteral("Household"), QStringLiteral("Household")},
          {QStringLiteral("Tools"), QStringLiteral("Tools")}};
}

void messageOfTheAddCard() {
  FormState state;
  state.form = Form::AddCard;
  state.design = QStringLiteral("Bench");
  state.title = QStringLiteral("Bench");
  state.description = QStringLiteral("Old words");
  state.tags = {QStringLiteral("outdoor")};
  state.category = QStringLiteral("Mechanical");
  state.categories = gallery();
  const Message sent = message(state);
  CHECK(sent.text == QStringLiteral("Suggest a title, a description, tags and a category for publishing “Bench” in "
                                    "the MitCad Cloud Community gallery."));
  // The design, the form as it is, the categories with ids and names.
  CHECK(sent.context.contains(QStringLiteral("Design: Bench")));
  CHECK(sent.context.contains(
      QStringLiteral("The form now: {\"category\":\"Mechanical\",\"description\":\"Old words\",\"tags\":[\"outdoor\"],"
                     "\"title\":\"Bench\"}")));
  CHECK(sent.context.contains(QStringLiteral("{\"id\":\"Household\",\"name\":\"Household\"}")));
  // The task: look, change nothing, one short question unless the name and
  // the look say it, then the tool with its limits; never publish.
  CHECK(sent.context.contains(QStringLiteral("ui_screenshot or model_render")));
  CHECK(sent.context.contains(QStringLiteral("model_query")));
  CHECK(sent.context.contains(QStringLiteral("Change nothing")));
  CHECK(sent.context.contains(QStringLiteral("one short message what it is and what it is used for")));
  CHECK(sent.context.contains(QStringLiteral("Skip the question when the name and the look already say it")));
  CHECK(sent.context.contains(QStringLiteral("call cloud_publish_suggest once")));
  CHECK(sent.context.contains(QStringLiteral("up to 8 tags")));
  CHECK(sent.context.contains(QStringLiteral("up to 3 extra_categories")));
  CHECK(sent.context.contains(QStringLiteral("Never publish")));
  CHECK(!sent.context.contains(QStringLiteral("Project:")));
}

void messageOfTheProjectCard() {
  FormState state;
  state.form = Form::ProjectCard;
  state.design = QStringLiteral("Garden");
  state.designs = {QStringLiteral("parts/Bench.mitcad"), QStringLiteral("table.mitcad")};
  state.categories = gallery();
  const Message sent = message(state);
  CHECK(sent.text.contains(QStringLiteral("“Garden”")));
  CHECK(sent.context.contains(QStringLiteral("Project: Garden")));
  CHECK(sent.context.contains(QStringLiteral("parts/Bench.mitcad, table.mitcad")));
  CHECK(sent.context.contains(QStringLiteral("Publish… form")));
}

void extraCategories() {
  // Trimmed, empty and repeated ones out, at most three.
  CHECK(cleanExtras({QStringLiteral(" Furniture "), QString(), QStringLiteral("  "), QStringLiteral("furniture"),
                     QStringLiteral("Garden"), QStringLiteral("Outdoor"), QStringLiteral("Fourth")}) ==
        QStringList({QStringLiteral("Furniture"), QStringLiteral("Garden"), QStringLiteral("Outdoor")}));
  CHECK(extrasLine({}).isEmpty());
  CHECK(extrasLine({QStringLiteral("A"), QStringLiteral("B")}) == QStringLiteral("Extra categories: A, B"));
  // Added as the last line after an empty one.
  CHECK(withExtras(QStringLiteral("A bench."), {QStringLiteral("Furniture")}) ==
        QStringLiteral("A bench.\n\nExtra categories: Furniture"));
  CHECK(withExtras(QString(), {QStringLiteral("Furniture")}) == QStringLiteral("Extra categories: Furniture"));
  // Replaced, never doubled.
  const QString once =
      withExtras(QStringLiteral("A bench.\n"), {QStringLiteral("Furniture"), QStringLiteral("Garden")});
  const QString again = withExtras(once, {QStringLiteral("Outdoor")});
  CHECK(again == QStringLiteral("A bench.\n\nExtra categories: Outdoor"));
  CHECK(again.count(QStringLiteral("Extra categories:")) == 1);
  CHECK(withExtras(QStringLiteral("A bench.\nextra categories: old\nMore."), {QStringLiteral("New")}) ==
        QStringLiteral("A bench.\nMore.\n\nExtra categories: New"));
  // None: the old line taken out.
  CHECK(withExtras(once, {}) == QStringLiteral("A bench."));
}

void filled() {
  const QJsonObject arguments{
      {QStringLiteral("title"), QStringLiteral(" Garden Bench ")},
      {QStringLiteral("description"), QStringLiteral("A slatted bench for the garden.")},
      {QStringLiteral("tags"), QJsonArray{QStringLiteral("Outdoor"), QStringLiteral("slatted seat"),
                                          QStringLiteral("outdoor"), QStringLiteral("a, b"), QStringLiteral("c"),
                                          QStringLiteral("d"), QStringLiteral("e"), QStringLiteral("f"),
                                          QStringLiteral("g")}},
      {QStringLiteral("category"), QStringLiteral("household")},
      {QStringLiteral("extra_categories"),
       QJsonArray{QStringLiteral("Furniture"), QStringLiteral(" Garden "), QString()}}};
  const Fill done = fill(arguments, QStringLiteral("Old words"), gallery(), true);
  CHECK(done.error.isEmpty());
  CHECK(done.title.value_or(QString()) == QStringLiteral("Garden Bench"));
  // The tags as typed ones are kept, at most eight.
  CHECK(done.tags.value_or(QStringList()) ==
        QStringList({QStringLiteral("outdoor"), QStringLiteral("slatted-seat"), QStringLiteral("a"),
                     QStringLiteral("b"), QStringLiteral("c"), QStringLiteral("d"), QStringLiteral("e"),
                     QStringLiteral("f")}));
  // The category by its name in any case, kept as its id.
  CHECK(done.category.value_or(QString()) == QStringLiteral("Household"));
  CHECK(done.description.value_or(QString()) ==
        QStringLiteral("A slatted bench for the garden.\n\nExtra categories: Furniture, Garden"));
  CHECK(done.fields() == QStringList({QStringLiteral("title"), QStringLiteral("description"), QStringLiteral("tags"),
                                      QStringLiteral("category")}));
  CHECK(filledLine(Form::AddCard, done) ==
        QStringLiteral("Start page add card: AI filled title, description, tags, category (2 extra categories)"));
  const QJsonObject result = done.result(Form::AddCard);
  CHECK(result.value(QStringLiteral("form")).toString() == QStringLiteral("add_card"));
  CHECK(result.value(QStringLiteral("published")).toBool(true) == false);
  CHECK(result.value(QStringLiteral("extra_categories")).toArray().size() == 2);
  CHECK(result.value(QStringLiteral("category")).toString() == QStringLiteral("Household"));
}

void onlyTheGivenFields() {
  // Only the extra categories: the form's description keeps its words and
  // gets the line; nothing else is filled.
  const QJsonObject onlyExtras{{QStringLiteral("extra_categories"), QJsonArray{QStringLiteral("Furniture")}}};
  const Fill extras = fill(onlyExtras, QStringLiteral("A bench.\n\nExtra categories: Old"), gallery(), true);
  CHECK(extras.error.isEmpty());
  CHECK(!extras.title && !extras.tags && !extras.category);
  CHECK(extras.description.value_or(QString()) == QStringLiteral("A bench.\n\nExtra categories: Furniture"));
  CHECK(filledLine(Form::ProjectCard, extras) ==
        QStringLiteral("Start page project card: AI filled description (1 extra category)"));
  // A title alone; an empty text is left as it is.
  const QJsonObject onlyTitle{{QStringLiteral("title"), QStringLiteral("Hook")},
                              {QStringLiteral("description"), QStringLiteral("  ")}};
  const Fill title = fill(onlyTitle, QStringLiteral("Old"), gallery(), false);
  CHECK(title.fields() == QStringList({QStringLiteral("title")}));
  CHECK(filledLine(Form::ProjectCard, title) == QStringLiteral("Start page project card: AI filled title"));
  // A project card's title is not a project's name: a slash is fine there.
  const QJsonObject slashed{{QStringLiteral("title"), QStringLiteral("Hook / clip")}};
  CHECK(fill(slashed, QString(), gallery(), false).error.isEmpty());
}

void refusals() {
  // An unknown category names the gallery's; nothing is filled.
  const QJsonObject furniture{{QStringLiteral("title"), QStringLiteral("Bench")},
                              {QStringLiteral("category"), QStringLiteral("Furniture")}};
  const Fill unknown = fill(furniture, QString(), gallery(), true);
  CHECK(unknown.error.contains(QStringLiteral("Unknown category \"Furniture\"")));
  CHECK(unknown.error.contains(QStringLiteral("Mechanical, Household, Tools")));
  CHECK(unknown.fields().isEmpty());
  // The categories not read yet.
  const QJsonObject tools{{QStringLiteral("category"), QStringLiteral("Tools")}};
  CHECK(fill(tools, QString(), {}, true).error.contains(QStringLiteral("not read yet")));
  // The add card's title is the new project's name.
  const QJsonObject named{{QStringLiteral("title"), QStringLiteral("Bench/2")}};
  const Fill slash = fill(named, QString(), gallery(), true);
  CHECK(slash.error.startsWith(QStringLiteral("The title is also the new project's name: ")));
  CHECK(slash.fields().isEmpty());
  // Nothing given.
  CHECK(fill(QJsonObject(), QString(), gallery(), true).error.startsWith(QStringLiteral("Nothing to fill")));
}

int publishSuggestTests() {
  failures = 0;
  messageOfTheAddCard();
  messageOfTheProjectCard();
  extraCategories();
  filled();
  onlyTheGivenFields();
  refusals();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(publishSuggestTests);
