// SPDX-License-Identifier: MIT
#include "HeldEdits.hpp"

#include <QJsonArray>
#include <QJsonValue>

#include "FormData.hpp"

namespace mitcad::forms {

void HeldEdits::hold(const QJsonObject& command) {
  const QJsonObject values = command.value(QStringLiteral("values")).toObject();
  for (auto it = values.constBegin(); it != values.constEnd(); ++it) {
    m_values.insert(it.key(), it.value());
  }
}

void HeldEdits::clear() {
  m_values = QJsonObject();
  m_tried = QJsonObject();
}

QJsonObject HeldEdits::command() const {
  return QJsonObject{{QStringLiteral("cmd"), QStringLiteral("configure")}, {QStringLiteral("values"), m_values}};
}

HeldEdits::Answer HeldEdits::tryOn(const QJsonObject& design, const Try& tryValues) {
  Answer answer;
  answer.form = design;
  const Form own = readForm(design);
  const QStringList held = names();
  for (const QString& name : held) {
    const Field* field = own.field(name);
    if (field == nullptr || field->driven) {
      m_values.remove(name);
    }
  }
  if (m_values.isEmpty()) {
    clear();
    return answer;
  }
  QJsonObject form = tryValues(m_values, &answer.problem);
  if (!answer.problem.isEmpty()) {
    // One after the other: those that can be tried stay, and the one that
    // cannot goes back to what was held before it.
    QJsonObject kept;
    form = design;
    for (auto it = m_values.constBegin(); it != m_values.constEnd(); ++it) {
      const QJsonValue before = m_tried.value(it.key());
      for (const QJsonValue& value : {QJsonValue(it.value()), before}) {
        if (value.isUndefined()) {
          continue;
        }
        QJsonObject more = kept;
        more.insert(it.key(), value);
        QString problem;
        const QJsonObject tried = tryValues(more, &problem);
        if (problem.isEmpty()) {
          kept = more;
          form = tried;
          break;
        }
      }
    }
    m_values = kept;
  }
  const bool ruled = form.value(QStringLiteral("refused")).isObject() ||
                     !form.value(QStringLiteral("moves")).toArray().isEmpty();
  if (!ruled) {
    const Form shown = readForm(form);
    const QStringList left = names();
    for (const QString& name : left) {
      const Field* before = own.field(name);
      const Field* now = shown.field(name);
      if (before != nullptr && now != nullptr && before->expression == now->expression) {
        m_values.remove(name);
      }
    }
  }
  m_tried = m_values;
  if (!m_values.isEmpty()) {
    answer.form = form;
  }
  return answer;
}

} // namespace mitcad::forms
