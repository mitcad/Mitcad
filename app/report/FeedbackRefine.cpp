// SPDX-License-Identifier: MIT
#include "FeedbackRefine.hpp"

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonValue>
#include <QStringList>

namespace mitcad::feedback_refine {
namespace {

// The context lupdate gives tr() in this namespace, where the catalogue keeps these texts.
QString tr(const char* text) { return QCoreApplication::translate("mitcad::feedback_refine", text); }

const QString kWhat = QStringLiteral("What:");
const QString kWhy = QStringLiteral("Why:");
const QString kHow = QStringLiteral("How it would be used:");
const QString kExisting = QStringLiteral("Existing features:");

QString compact(const QJsonObject& value) {
  return QString::fromUtf8(QJsonDocument(value).toJson(QJsonDocument::Compact));
}

QString compact(const QJsonArray& value) {
  return QString::fromUtf8(QJsonDocument(value).toJson(QJsonDocument::Compact));
}

// A field's text on one line of the block: its line breaks as spaces.
QString oneLine(const QString& text) { return text.simplified(); }

// The kind as the form's tile names it.
QString kindName(const QString& kind) {
  if (kind == QLatin1String("bug")) {
    return QStringLiteral("Bug");
  }
  if (kind == QLatin1String("question")) {
    return QStringLiteral("Question");
  }
  if (kind == QLatin1String("other")) {
    return QStringLiteral("Other");
  }
  return kind;
}

} // namespace

QString existingText(const Existing& existing) {
  QString enough = QStringLiteral("not known");
  if (existing.enough) {
    if (*existing.enough) {
      enough = QStringLiteral("yes");
    } else {
      const QString missing = oneLine(existing.missing);
      enough = missing.isEmpty() ? QStringLiteral("no") : QStringLiteral("no, because ") + missing;
    }
  }
  return QStringLiteral("%1 (%2) — tried: %3; enough: %4")
      .arg(oneLine(existing.name), oneLine(existing.where),
           existing.tried ? QStringLiteral("yes") : QStringLiteral("no"), enough);
}

QString describe(const Fields& fields) {
  QStringList lines;
  lines << kWhat + QLatin1Char(' ') + oneLine(fields.what);
  lines << kWhy + QLatin1Char(' ') + oneLine(fields.why);
  lines << kHow + QLatin1Char(' ') + oneLine(fields.how);
  if (fields.existing.isEmpty()) {
    lines << kExisting + QStringLiteral(" none found");
  } else if (fields.existing.size() == 1) {
    lines << kExisting + QLatin1Char(' ') + existingText(fields.existing.first());
  } else {
    lines << kExisting;
    for (const Existing& existing : fields.existing) {
      lines << QStringLiteral("- ") + existingText(existing);
    }
  }
  return lines.join(QLatin1Char('\n'));
}

QString keptHeading() { return QStringLiteral("In my own words:"); }

QString userText(const QString& description) {
  const QString text = description.trimmed();
  const QStringList lines = text.split(QLatin1Char('\n'));
  // A fill's block: its first three lines are What, Why and How.
  const bool block = lines.size() >= 3 && lines.at(0).startsWith(kWhat) && lines.at(1).startsWith(kWhy) &&
                     lines.at(2).startsWith(kHow);
  if (!block) {
    return text;
  }
  const int heading = lines.indexOf(keptHeading());
  if (heading < 0) {
    return QString();
  }
  return lines.mid(heading + 1).join(QLatin1Char('\n')).trimmed();
}

Message message(const FormState& state) {
  Message out;
  const QString summary = state.summary.trimmed();
  out.text = summary.isEmpty() ? tr("Help me make my wish clear before I send it.")
                               : tr("Help me make my wish “%1” clear before I send it.").arg(summary);
  QStringList lines;
  lines << QStringLiteral("The user pressed Refine with AI in MitCad's Send Feedback form (Help › Send Feedback) "
                          "with the kind Tweak or Feature: help them make their wish (a change to a tool, or a new "
                          "feature) clear for MitCad's developers before they send it.");
  lines << QStringLiteral("First read the guide model_reference {\"guide\": \"feature-request\"} and follow it.");
  lines << (state.design.isEmpty()
                ? QStringLiteral("No design is open.")
                : QStringLiteral("The open design (only its name: the wish is about MitCad, not about this "
                                 "design): %1")
                      .arg(state.design));
  lines << QStringLiteral("The form now: %1")
               .arg(compact(QJsonObject{{QStringLiteral("summary"), summary},
                                        {QStringLiteral("description"), state.description.trimmed()}}));
  lines << (state.screenshot ? QStringLiteral("The screenshot the user attaches to the report is attached.")
                             : QStringLiteral("No screenshot goes with the report."));
  if (!state.cloud) {
    lines << QStringLiteral("Similar reports are not looked up: the form does not send to MitCad Cloud.");
  } else if (state.similar.isEmpty()) {
    lines << QStringLiteral("The form found no similar reports.");
  } else {
    QJsonArray similar;
    for (const Similar& report : state.similar) {
      similar.append(QJsonObject{{QStringLiteral("title"), report.title}, {QStringLiteral("votes"), report.votes}});
    }
    lines << QStringLiteral("Similar reports the form found (it shows each with Me Too): %1").arg(compact(similar));
  }
  lines << QStringLiteral("The task:");
  lines << QStringLiteral("1. Decide which of What, Why and How the wish is missing.");
  lines << QStringLiteral("2. Look for what MitCad already has (ui_command with search, model_reference with search); "
                          "name a related feature with where it is in the UI and ask whether the user tried it and "
                          "whether it is enough. A similar report that is the same wish: ask whether to add to it "
                          "with Me Too.");
  lines << QStringLiteral("3. Ask only what is missing: one or two short questions at a time, a few rounds at most; "
                          "no leading questions, no promises about whether or when it is made.");
  lines << QStringLiteral("4. Then call feedback_refine with summary, what, why, how and existing: it fills the form "
                          "only (summary at most %1 characters, what, why and how at most %2 each, at most %3 "
                          "existing features).")
               .arg(kMaxSummary)
               .arg(kMaxField)
               .arg(kMaxExisting);
  lines << QStringLiteral("5. Tell the user in one line that the form is filled and that they check it and send it, "
                          "or cancel. Never send it yourself, and change nothing in the design.");
  out.context = lines.join(QLatin1Char('\n'));
  return out;
}

QJsonObject Fill::result() const {
  return {{QStringLiteral("form"), QStringLiteral("send_feedback")},
          {QStringLiteral("filled"), QJsonArray{QStringLiteral("summary"), QStringLiteral("description")}},
          {QStringLiteral("summary"), summary},
          {QStringLiteral("description"), description},
          {QStringLiteral("existing"), existing},
          {QStringLiteral("user_text_kept"), userTextKept},
          {QStringLiteral("sent"), false},
          {QStringLiteral("note"), QStringLiteral("Only the form was filled: the user checks it and sends it, or "
                                                  "cancels; nothing was sent.")}};
}

Fill fill(const QJsonObject& arguments, const QString& kind, const QString& description) {
  const auto refuse = [](const QString& error) {
    Fill refused;
    refused.error = error + QStringLiteral(" Nothing was changed.");
    return refused;
  };
  if (kind != QLatin1String("wish")) {
    return refuse(QStringLiteral("The Send Feedback form's kind is %1, not Tweak or Feature: only a tweak or a "
                                 "feature is refined. The user chooses Tweak or Feature and presses Refine with AI "
                                 "again.")
                      .arg(kindName(kind)));
  }
  // The texts: given, not empty, within the form's limits.
  const auto text = [&arguments](const char* key) {
    return arguments.value(QLatin1String(key)).toString().trimmed();
  };
  const QString summary = text("summary");
  const struct {
    const char* key;
    const char* name;
    int limit;
  } texts[] = {{"summary", "The summary", kMaxSummary},
               {"what", "What", kMaxField},
               {"why", "Why", kMaxField},
               {"how", "How it would be used", kMaxField}};
  for (const auto& entry : texts) {
    const QString value = text(entry.key);
    if (value.isEmpty()) {
      return refuse(QStringLiteral("%1 is empty: give it in the user's terms.").arg(QLatin1String(entry.name)));
    }
    if (value.size() > entry.limit) {
      return refuse(QStringLiteral("%1 is longer than the form takes (at most %2 characters).")
                        .arg(QLatin1String(entry.name))
                        .arg(entry.limit));
    }
  }
  Fields fields;
  fields.what = text("what");
  fields.why = text("why");
  fields.how = text("how");
  const QJsonArray existing = arguments.value(QStringLiteral("existing")).toArray();
  if (existing.size() > kMaxExisting) {
    return refuse(QStringLiteral("The form takes at most %1 existing features.").arg(kMaxExisting));
  }
  for (const QJsonValue& value : existing) {
    const QJsonObject entry = value.toObject();
    Existing feature;
    feature.name = entry.value(QStringLiteral("name")).toString().trimmed();
    feature.where = entry.value(QStringLiteral("where")).toString().trimmed();
    if (feature.name.isEmpty() || feature.where.isEmpty()) {
      return refuse(QStringLiteral("An existing feature needs its name and where it is in the UI."));
    }
    feature.tried = entry.value(QStringLiteral("tried")).toBool();
    if (entry.value(QStringLiteral("enough")).isBool()) {
      feature.enough = entry.value(QStringLiteral("enough")).toBool();
    }
    feature.missing = entry.value(QStringLiteral("missing")).toString().trimmed();
    fields.existing.append(feature);
  }
  Fill out;
  out.summary = summary;
  out.existing = static_cast<int>(fields.existing.size());
  out.description = describe(fields);
  // The user's own earlier text below the block, unless the agent's
  // fields hold it with the user's answers.
  const QString user = userText(description);
  if (!arguments.value(QStringLiteral("replaces_user_text")).toBool() && !user.isEmpty()) {
    out.description += QStringLiteral("\n\n") + keptHeading() + QLatin1Char('\n') + user;
    out.userTextKept = true;
  }
  if (out.description.size() > kMaxDescription) {
    return refuse(QStringLiteral("The description would be longer than the form takes (at most %1 characters): "
                                 "shorten what, why and how.")
                      .arg(kMaxDescription));
  }
  return out;
}

QString noFormText() {
  return QStringLiteral("No Send Feedback form is open: the user opens Help › Send Feedback, chooses Tweak or "
                        "Feature and presses Refine with AI. Nothing was changed.");
}

QString diagnosticsLine() { return QStringLiteral("Pre-triaged by an AI agent"); }

QString filledLine(const Fill& filled) {
  QString existing;
  if (filled.existing == 0) {
    existing = QStringLiteral("no existing features");
  } else if (filled.existing == 1) {
    existing = QStringLiteral("1 existing feature");
  } else {
    existing = QStringLiteral("%1 existing features").arg(filled.existing);
  }
  return QStringLiteral("Feedback: AI filled the summary and the description (%1; the user's text %2)")
      .arg(existing, filled.userTextKept ? QStringLiteral("kept") : QStringLiteral("not kept"));
}

} // namespace mitcad::feedback_refine
