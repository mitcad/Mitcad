// SPDX-License-Identifier: MIT
// Refine with AI in Send Feedback (mitcad#2626), the parts in Qt Core: the
// chat message the button sends for a wish (its line in the chat and the
// agent's context: the form as typed so far, the screenshot, the design's
// name, the similar reports, the task pointing at the guide), the
// description's shape that feedback_refine's fields make ("What: …", "Why:
// …", "How it would be used: …", "Existing features: …"), the user's own
// earlier text kept below it unless replaced, the refusals (the kind not
// Wish, empty or too long texts) and the note's life (shown on a fill, gone
// with the user's first edit, not with the fill's own changes).
#include "UnitTests.hpp"
#include "report/FeedbackRefine.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "feedback_refine.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::feedback_refine;

QJsonObject wish() {
  return {{QStringLiteral("summary"), QStringLiteral("Hole positions from a table")},
          {QStringLiteral("what"), QStringLiteral("Holes placed from a table of X and Y coordinates.")},
          {QStringLiteral("why"), QStringLiteral("My customers send drilling tables.")},
          {QStringLiteral("how"), QStringLiteral("On a plate's face, paste the table\nand pick the hole size.")}};
}

QJsonObject hole(bool tried, const QJsonValue& enough, const QString& missing) {
  QJsonObject entry{{QStringLiteral("name"), QStringLiteral("Hole")},
                    {QStringLiteral("where"), QStringLiteral("Design › Solid")},
                    {QStringLiteral("tried"), tried}};
  if (!enough.isUndefined()) {
    entry.insert(QStringLiteral("enough"), enough);
  }
  if (!missing.isEmpty()) {
    entry.insert(QStringLiteral("missing"), missing);
  }
  return entry;
}

void theDescriptionsShape() {
  // The block from the tool's fields; a field's line breaks become spaces.
  Fill filled = fill(wish(), QStringLiteral("wish"), QString());
  CHECK(filled.error.isEmpty());
  CHECK(filled.summary == QStringLiteral("Hole positions from a table"));
  CHECK(filled.description == QStringLiteral("What: Holes placed from a table of X and Y coordinates.\n"
                                             "Why: My customers send drilling tables.\n"
                                             "How it would be used: On a plate's face, paste the table and pick "
                                             "the hole size.\n"
                                             "Existing features: none found"));
  CHECK(filled.existing == 0);
  CHECK(!filled.userTextKept);
  // One existing feature on the same line, in the ticket's shape.
  QJsonObject one = wish();
  one.insert(QStringLiteral("existing"),
             QJsonArray{hole(true, false, QStringLiteral("each hole is placed by hand"))});
  filled = fill(one, QStringLiteral("wish"), QString());
  CHECK(filled.description.endsWith(QStringLiteral(
      "\nExisting features: Hole (Design › Solid) — tried: yes; enough: no, because each hole is placed by hand")));
  CHECK(filled.existing == 1);
  // Several on lines of their own; enough yes, not known, no without why.
  QJsonObject several = wish();
  several.insert(QStringLiteral("existing"),
                 QJsonArray{hole(false, true, QString()), hole(false, QJsonValue(QJsonValue::Undefined), QString()),
                            hole(true, false, QString())});
  filled = fill(several, QStringLiteral("wish"), QString());
  CHECK(filled.description.endsWith(QStringLiteral("\nExisting features:\n"
                                                   "- Hole (Design › Solid) — tried: no; enough: yes\n"
                                                   "- Hole (Design › Solid) — tried: no; enough: not known\n"
                                                   "- Hole (Design › Solid) — tried: yes; enough: no")));
  CHECK(filled.existing == 3);
  // The tool's answer: the form's fields, nothing sent.
  const QJsonObject result = filled.result();
  CHECK(result.value(QStringLiteral("form")).toString() == QStringLiteral("send_feedback"));
  CHECK(result.value(QStringLiteral("filled")).toArray() ==
        QJsonArray({QStringLiteral("summary"), QStringLiteral("description")}));
  CHECK(result.value(QStringLiteral("description")).toString() == filled.description);
  CHECK(result.value(QStringLiteral("existing")).toInt() == 3);
  CHECK(result.value(QStringLiteral("sent")) == QJsonValue(false));
  CHECK(filledLine(filled) ==
        QStringLiteral("Feedback: AI filled the summary and the description (3 existing features; the user's text "
                       "not kept)"));
}

void theUsersOwnText() {
  // The user's earlier text stays below the block under its heading.
  const QString typed = QStringLiteral("I want holes from a spreadsheet.\nForty of them.");
  Fill filled = fill(wish(), QStringLiteral("wish"), typed);
  CHECK(filled.userTextKept);
  CHECK(filled.description.endsWith(QStringLiteral("\n\nIn my own words:\n") + typed));
  CHECK(filledLine(filled).endsWith(QStringLiteral("the user's text kept)")));
  // A second fill keeps the same text once, not the first fill's block.
  CHECK(userText(filled.description) == typed);
  const Fill again = fill(wish(), QStringLiteral("wish"), filled.description);
  CHECK(again.description == filled.description);
  CHECK(again.description.count(QStringLiteral("What: ")) == 1);
  // The agent's fields hold the user's text with their answers: replaced.
  QJsonObject replacing = wish();
  replacing.insert(QStringLiteral("replaces_user_text"), true);
  const Fill replaced = fill(replacing, QStringLiteral("wish"), typed);
  CHECK(!replaced.userTextKept);
  CHECK(!replaced.description.contains(QStringLiteral("In my own words:")));
  // A filled block without the user's text, and a text of the user's own.
  CHECK(userText(replaced.description).isEmpty());
  CHECK(userText(QStringLiteral("  What I want: holes.  ")) == QStringLiteral("What I want: holes."));
  CHECK(userText(QString()).isEmpty());
}

void refusals() {
  const auto refused = [](const Fill& filled, const QString& words) {
    return filled.error.contains(words) && filled.error.endsWith(QStringLiteral("Nothing was changed.")) &&
           filled.description.isEmpty() && filled.summary.isEmpty();
  };
  // Only a wish: a tweak or a feature (the form's kinds, mitcad#2563).
  CHECK(refused(fill(wish(), QStringLiteral("bug"), QString()),
                QStringLiteral("The Send Feedback form's kind is Bug, not Tweak or Feature")));
  CHECK(refused(fill(wish(), QStringLiteral("other"), QString()), QStringLiteral("kind is Other, not Tweak or Feature")));
  // Empty texts, by their names, spaces only too.
  QJsonObject empty = wish();
  empty.insert(QStringLiteral("why"), QStringLiteral("   "));
  CHECK(refused(fill(empty, QStringLiteral("wish"), QString()), QStringLiteral("Why is empty")));
  QJsonObject noSummary = wish();
  noSummary.remove(QStringLiteral("summary"));
  CHECK(refused(fill(noSummary, QStringLiteral("wish"), QString()), QStringLiteral("The summary is empty")));
  // Too long for the form.
  QJsonObject longSummary = wish();
  longSummary.insert(QStringLiteral("summary"), QString(kMaxSummary + 1, QLatin1Char('x')));
  CHECK(refused(fill(longSummary, QStringLiteral("wish"), QString()),
                QStringLiteral("The summary is longer than the form takes (at most 200 characters)")));
  QJsonObject longHow = wish();
  longHow.insert(QStringLiteral("how"), QString(kMaxField + 1, QLatin1Char('x')));
  CHECK(refused(fill(longHow, QStringLiteral("wish"), QString()),
                QStringLiteral("How it would be used is longer than the form takes (at most 2000 characters)")));
  // The description a fill would make, within its limit.
  QJsonObject full = wish();
  full.insert(QStringLiteral("what"), QString(kMaxField, QLatin1Char('w')));
  full.insert(QStringLiteral("why"), QString(kMaxField, QLatin1Char('y')));
  full.insert(QStringLiteral("how"), QString(kMaxField, QLatin1Char('h')));
  CHECK(fill(full, QStringLiteral("wish"), QString()).error.isEmpty());
  CHECK(refused(fill(full, QStringLiteral("wish"), QString(3000, QLatin1Char('u'))),
                QStringLiteral("The description would be longer than the form takes (at most 8000 characters)")));
  // Existing features: at most 5, each with its name and place.
  QJsonObject many = wish();
  QJsonArray six;
  for (int i = 0; i < kMaxExisting + 1; ++i) {
    six.append(hole(true, true, QString()));
  }
  many.insert(QStringLiteral("existing"), six);
  CHECK(refused(fill(many, QStringLiteral("wish"), QString()), QStringLiteral("at most 5 existing features")));
  QJsonObject nameless = wish();
  QJsonObject entry = hole(true, true, QString());
  entry.insert(QStringLiteral("where"), QString());
  nameless.insert(QStringLiteral("existing"), QJsonArray{entry});
  CHECK(refused(fill(nameless, QStringLiteral("wish"), QString()), QStringLiteral("needs its name and where")));
  // No form.
  CHECK(noFormText().startsWith(QStringLiteral("No Send Feedback form is open")));
  CHECK(diagnosticsLine() == QStringLiteral("Pre-triaged by an AI agent"));
}

void theNotesLife() {
  Note note;
  CHECK(!note.shown());
  // Edits before a fill take nothing away.
  CHECK(!note.changed());
  // The fill's own changes of the summary and the description are no edits.
  note.fillStarted();
  CHECK(!note.changed());
  CHECK(!note.changed());
  note.fillDone();
  CHECK(note.shown());
  // The user's first edit takes the note away; later ones do nothing.
  CHECK(note.changed());
  CHECK(!note.shown());
  CHECK(!note.changed());
  // A second fill shows it again.
  note.fillStarted();
  note.fillDone();
  CHECK(note.shown());
}

void theMessage() {
  FormState state;
  state.summary = QStringLiteral(" Hole positions from a table ");
  state.description = QStringLiteral("Forty holes.");
  state.design = QStringLiteral("Plate.mitcad");
  state.screenshot = true;
  state.cloud = true;
  state.similar = {Similar{QStringLiteral("Import hole tables"), 4}};
  Message asked = message(state);
  CHECK(asked.text == QStringLiteral("Help me make my wish “Hole positions from a table” clear before I send it."));
  CHECK(asked.context.contains(QStringLiteral("Refine with AI in MitCad's Send Feedback form")));
  CHECK(asked.context.contains(QStringLiteral("model_reference {\"guide\": \"feature-request\"}")));
  CHECK(asked.context.contains(QStringLiteral("only its name")) &&
        asked.context.contains(QStringLiteral("Plate.mitcad")));
  CHECK(asked.context.contains(
      QStringLiteral("The form now: {\"description\":\"Forty holes.\",\"summary\":\"Hole positions from a table\"}")));
  CHECK(asked.context.contains(QStringLiteral("The screenshot the user attaches to the report is attached.")));
  CHECK(asked.context.contains(QStringLiteral("[{\"title\":\"Import hole tables\",\"votes\":4}]")));
  CHECK(asked.context.contains(QStringLiteral("feedback_refine")));
  CHECK(asked.context.contains(QStringLiteral("Never send it yourself")));
  // No summary, no design, no screenshot, not to MitCad Cloud.
  state = FormState();
  asked = message(state);
  CHECK(asked.text == QStringLiteral("Help me make my wish clear before I send it."));
  CHECK(asked.context.contains(QStringLiteral("No design is open.")));
  CHECK(asked.context.contains(QStringLiteral("No screenshot goes with the report.")));
  CHECK(asked.context.contains(QStringLiteral("Similar reports are not looked up")));
  // To MitCad Cloud with none found.
  state.cloud = true;
  CHECK(message(state).context.contains(QStringLiteral("The form found no similar reports.")));
}

int feedbackRefineTests() {
  failures = 0;
  theDescriptionsShape();
  theUsersOwnText();
  refusals();
  theNotesLife();
  theMessage();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(feedbackRefineTests);
