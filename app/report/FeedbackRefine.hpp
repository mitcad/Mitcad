// SPDX-License-Identifier: MIT
#pragma once

// Refine with AI in Help › Send Feedback (mitcad#2626), the parts in plain
// Qt Core: the chat message the button sends for a wish (its line in the
// chat, and the context the agent reads: the form's summary and
// description as typed so far, whether the screenshot goes with it, the
// open design's name, the similar reports the form found, and the task,
// which points at the app's own guide `feature-request` of
// core/mcp/guide), what the live MCP tool feedback_refine fills in the open
// form (the summary, and a description "What: … / Why: … / How it would be
// used: … / Existing features: …" with the user's own earlier text kept
// below it unless the agent's fields replace it), its refusals in words,
// and the note's life under the description. Nothing here sends a report.
//
// Logs for UI tests (the form writes them): "Feedback: Refine with AI
// shown" ("hidden"), "Feedback: Refine with AI pressed", "Feedback: AI
// filled the summary and the description (1 existing feature; the user's
// text kept)", "Feedback: AI refinement refused: <words>", "Feedback: AI
// note gone after an edit".

#include <optional>

#include <QJsonObject>
#include <QString>
#include <QVector>

namespace mitcad::feedback_refine {

// The form's own limits (core/mcp/src/catalog.rs keeps the same): the
// summary (the form's field takes no more), the description a fill makes,
// each of what, why and how, and the related features.
constexpr int kMaxSummary = 200;
constexpr int kMaxDescription = 8000;
constexpr int kMaxField = 2000;
constexpr int kMaxExisting = 5;

// A related feature MitCad already has, as the agent found it and asked
// the user about it.
struct Existing {
  QString name;
  QString where; // where it is in the UI
  bool tried = false;
  std::optional<bool> enough; // not known when left out
  QString missing;            // what is missing from it
};

// The wish as the agent gives it.
struct Fields {
  QString what;
  QString why;
  QString how;
  QVector<Existing> existing;
};

// "Hole (Design › Solid) — tried: yes; enough: no, because each hole is
// placed by hand".
QString existingText(const Existing& existing);
// The description's block: "What: …", "Why: …", "How it would be used:
// …" and "Existing features: …" ("none found"; several each on a line of
// their own, "- " first).
QString describe(const Fields& fields);
// The heading of the user's own earlier text kept below the block.
QString keptHeading();
// The user's own text in a form's description: all of it, unless it holds
// a fill's block ("What:", "Why:" and "How it would be used:" lines first),
// when only the text kept below the block is (none without one).
QString userText(const QString& description);

// A similar report the form found (MitCad Cloud), as the form shows it.
struct Similar {
  QString title;
  int votes = 0;
};

// The form as the agent is told it when Refine with AI is pressed.
struct FormState {
  QString summary;
  QString description;
  QString design;           // the open design's name ("" none)
  bool screenshot = false;  // the screenshot goes with the message
  bool cloud = false;       // the form looks for similar reports
  QVector<Similar> similar; // the ones it shows
};

// The chat message of Refine with AI: `text` the user's line in the chat,
// `context` what the agent reads with it.
struct Message {
  QString text;
  QString context;
};
Message message(const FormState& state);

// What a feedback_refine call fills: the summary and the description, or
// a refusal in words, which fills nothing.
struct Fill {
  QString error;
  QString summary;
  QString description;
  int existing = 0;
  bool userTextKept = false;

  // The tool's answer.
  QJsonObject result() const;
};

// `arguments` are the tool's ({summary, what, why, how, existing?,
// replaces_user_text?}); `kind` the form's kind as MitCad Cloud takes it
// ("bug", "wish": Tweak and Feature, "question"; report::cloudKind);
// `description` the form's description now, whose user's own text
// (userText) is kept below the block unless replaces_user_text is true.
Fill fill(const QJsonObject& arguments, const QString& kind, const QString& description);

// The note under the description after a fill ("Refined with the AI: check
// it before you send."): shown by a fill, gone with the user's first edit
// of the summary or the description after it. The fill's own changes of
// the fields are not edits.
class Note {
public:
  void fillStarted() { m_filling = true; }
  void fillDone() {
    m_filling = false;
    m_shown = true;
  }
  // A field changed: true when it was the user's first edit since a fill,
  // which takes the note away.
  bool changed() {
    if (m_filling || !m_shown) {
      return false;
    }
    m_shown = false;
    return true;
  }
  bool shown() const { return m_shown; }

private:
  bool m_shown = false;
  bool m_filling = false;
};

// The refusal when no Send Feedback form is open.
QString noFormText();
// The diagnostics' line of a report the AI refined, for the triage.
QString diagnosticsLine();
// The form's log line of a fill.
QString filledLine(const Fill& filled);

} // namespace mitcad::feedback_refine
