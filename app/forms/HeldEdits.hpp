// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace mitcad::forms {

// The edits of a design's form held until they are applied together
// (mitcad#6708; Edit Parameters' Form tab with Update on each change off): the
// values its `configure` commands give, by parameter, null for a formula
// back. The design's own `form` query tries them (`values`), so that the
// form follows them without computing the design, and one `configure`
// applies them. Plain Qt Core, without the model (the unit test
// held_edits).
class HeldEdits {
public:
  bool isEmpty() const { return m_values.isEmpty(); }
  int count() const { return static_cast<int>(m_values.size()); }
  QStringList names() const { return m_values.keys(); }
  const QJsonObject& values() const { return m_values; }

  // Holds the values of a `configure` command an edit made, each in place
  // of the one held for its parameter.
  void hold(const QJsonObject& command);
  void clear();
  // The one `configure` with every value held.
  QJsonObject command() const;

  // Asks the form with `values` tried; `problem` says in words why the
  // model cannot try them (a text that is no value).
  using Try = std::function<QJsonObject(const QJsonObject& values, QString* problem)>;
  struct Answer {
    QJsonObject form; // the form to show: the design's own when nothing is held
    QString problem;  // why an edit is not held; empty when all are
  };
  // The form for the values held on the design whose own form is `design`:
  // - a parameter that is no longer on the form, or by formula there, is
  //   no longer held;
  // - an edit the model cannot try is not held, and the one held before for
  //   its parameter comes back;
  // - a value that is the design's own is no change and is not held, unless
  //   a rule moves or refuses something for the values (the value given is
  //   then what the rule may not move).
  // Values a rule refuses stay held: the answer's `refused` says why.
  Answer tryOn(const QJsonObject& design, const Try& tryValues);

private:
  QJsonObject m_values;
  QJsonObject m_tried; // as the last tryOn left them: the model could try these
};

} // namespace mitcad::forms
