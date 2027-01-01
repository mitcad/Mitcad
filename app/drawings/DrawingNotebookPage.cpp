// SPDX-License-Identifier: MIT
// Pages of the Notebook on the sheet (mitcad#8137;
// app/command-notes/notebook-page.md, docs/user-guide/outputs.md "A page of
// the Notebook on a sheet"). What a page looks like in its frame and whether
// it fits is the model's (core/model-drawing/src/notebook_page.rs); here:
//
// - Notebook Page's choices: the page, and the whole of it or one section.
// - The panel of a page on the sheet: the same choices, its style, its
//   frame's size, what is wrong with it, and Open Page.
// - Its frame dragged by an edge or its lower right corner.
//
// A section's name is a heading of the page, so words of the user's: no log
// line has it, and its field is kept from agents.
#include "../agent/PrivateMark.hpp"
#include "../browser/DocumentHost.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/Theme.hpp"
#include "../mcp/LogNames.hpp"
#include "DrawingSheetView.hpp"
#include "DrawingTools.hpp"
#include "DrawingWorkspace.hpp"
#include "PaperUnits.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <optional>

#include <QComboBox>
#include <QDebug>
#include <QFormLayout>
#include <QHash>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>

namespace mitcad {
namespace drawings {

namespace {

const QString kPageTool = QStringLiteral("drawing.notebook_page");

// The combo box of `choices` with `current` chosen; one that is no longer
// there is listed too, so that the field says what the sheet asks for.
QComboBox* choiceBox(const QList<QPair<QString, QString>>& choices, const QString& current) {
  auto* box = new QComboBox;
  for (const QPair<QString, QString>& choice : choices) {
    box->addItem(choice.second, choice.first);
  }
  if (box->findData(current) < 0) {
    box->addItem(current, current);
  }
  box->setCurrentIndex(box->findData(current));
  return box;
}

} // namespace

QList<QPair<QString, QString>> DrawingWorkspace::notebookPageChoices() const {
  QJsonArray pages;
  try {
    pages = readModel()
                .queryObject({{QStringLiteral("query"), QStringLiteral("notebook")}})
                .value(QStringLiteral("pages"))
                .toArray();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Drawing Notebook pages not read: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
    return {};
  }
  const auto textOf = [](const QJsonValue& page, const char* key) {
    return page.toObject().value(QLatin1String(key)).toString();
  };
  QList<QPair<QString, QString>> out;
  for (const QJsonValue& page : std::as_const(pages)) {
    const QString name = textOf(page, "name");
    const QString folder = textOf(page, "folder");
    // The folder too where another page has the same name.
    const auto same = std::count_if(pages.cbegin(), pages.cend(),
                                    [&](const QJsonValue& other) { return textOf(other, "name") == name; });
    out.append({textOf(page, "id"),
                same > 1 && !folder.isEmpty() ? QStringLiteral("%1 (%2)").arg(name, folder) : name});
  }
  return out;
}

QList<QPair<QString, QString>> DrawingWorkspace::notebookSectionChoices(const QJsonArray& headings) const {
  QList<QPair<QString, QString>> out{{QString(), tr("Whole Page")}};
  QStringList names;
  for (const QJsonValue& heading : headings) {
    names << heading.toString();
  }
  for (const QString& name : std::as_const(names)) {
    // A heading that is there twice names no section.
    if (!name.isEmpty() && names.count(name) == 1) {
      out.append({name, name});
    }
  }
  return out;
}

QList<QPair<QString, QString>> DrawingWorkspace::notebookToolChoices(const QString& option) {
  QHash<QString, QString>& chosen = m_options[kPageTool];
  QList<QPair<QString, QString>> choices;
  if (option == QStringLiteral("page")) {
    choices = notebookPageChoices();
  } else {
    QJsonArray headings;
    if (const QString page = chosen.value(QStringLiteral("page")); !page.isEmpty()) {
      try {
        headings = readModel()
                       .queryObject({{QStringLiteral("query"), QStringLiteral("notebook_page")},
                                     {QStringLiteral("id"), page}})
                       .value(QStringLiteral("headings"))
                       .toArray();
      } catch (const std::exception& e) {
        qWarning().noquote() << QStringLiteral("Drawing Notebook page not read: %1")
                                    .arg(logname::text(QString::fromUtf8(e.what())));
      }
    }
    choices = notebookSectionChoices(headings);
  }
  // One no longer there: the first page, the whole page.
  const QString value = chosen.value(option);
  const bool listed = std::any_of(choices.cbegin(), choices.cend(),
                                  [&value](const QPair<QString, QString>& c) { return c.first == value; });
  if (!listed) {
    chosen.insert(option, choices.isEmpty() ? QString() : choices.first().first);
  }
  return choices;
}

void DrawingWorkspace::notebookToolChosen(const QString& option, const QString& value, int row) {
  m_options[kPageTool].insert(option, value);
  qDebug().noquote() << QStringLiteral("Drawing option %1: row %2").arg(option).arg(row);
  if (option == QStringLiteral("page")) {
    // Its sections are listed: after the choice, the panel is filled again.
    m_options[kPageTool].insert(QStringLiteral("section"), QString());
    afterEvent([this] {
      if (m_tool != nullptr && m_tool->id == kPageTool) {
        fillPanel();
      }
    });
  }
}

void DrawingWorkspace::openShownPage(int id) {
  const SheetAnnotation* shown = m_sheetView->annotation(id);
  if (shown == nullptr || shown->type != QStringLiteral("notebook_page")) {
    return;
  }
  m_host.runNotebookAction(
      QStringLiteral("open"),
      shown->json.value(QStringLiteral("notebook_page")).toObject().value(QStringLiteral("page")).toString(), QString());
}

void DrawingWorkspace::pageFrameDragged(int id, QSizeF size) {
  // To a tenth of a millimetre, within what a frame takes.
  const auto side = [](double value) {
    return std::clamp(std::round(value * 10.0) / 10.0, kPageFrameLeast, kPageFrameMost);
  };
  editAnnotation(notebookPageEdit(
      m_drawing, id, {{QStringLiteral("size"), QJsonArray{side(size.width()), side(size.height())}}}));
}

void DrawingWorkspace::fillNotebookPagePanel(int id, const QJsonObject& json) {
  const QJsonObject page = json.value(QStringLiteral("notebook_page")).toObject();
  const auto send = [this, id](const QJsonObject& edit) { editAnnotation(notebookPageEdit(m_drawing, id, edit)); };
  if (const QString warning = json.value(QStringLiteral("warning")).toString(); !warning.isEmpty()) {
    auto* why = new QLabel(mitcad::modelMessage(warning));
    why->setObjectName(QStringLiteral("drawingPageWarning"));
    why->setWordWrap(true);
    setWarningStyleSheet(why);
    agent::markPrivateFromAgents(why); // it may name a value or a picture of the page
    m_form->addRow(why);
  }
  const QString shownPage = page.value(QStringLiteral("page")).toString();
  QComboBox* pages = choiceBox(notebookPageChoices(), shownPage);
  pages->setObjectName(QStringLiteral("drawingPagePage"));
  connect(pages, &QComboBox::currentIndexChanged, this, [send, pages, shownPage] {
    const QString chosen = pages->currentData().toString();
    if (chosen != shownPage) {
      send({{QStringLiteral("page"), chosen}});
    }
  });
  m_form->addRow(tr("Page"), pages);
  const QString shownSection = page.value(QStringLiteral("section")).toString();
  QComboBox* sections =
      choiceBox(notebookSectionChoices(page.value(QStringLiteral("headings")).toArray()), shownSection);
  sections->setObjectName(QStringLiteral("drawingPageSection"));
  sections->setToolTip(tr("The whole page, or one heading with what is under it"));
  agent::markPrivateFromAgents(sections);
  connect(sections, &QComboBox::currentIndexChanged, this, [send, sections, shownSection] {
    const QString chosen = sections->currentData().toString();
    if (chosen != shownSection) {
      send({{QStringLiteral("section"), chosen.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(chosen)}});
    }
  });
  m_form->addRow(tr("Section"), sections);
  auto* open = new QPushButton(tr("Open Page"));
  open->setObjectName(QStringLiteral("drawingPageOpen"));
  open->setToolTip(tr("Opens the page in the Notebook, where its text is changed"));
  connect(open, &QPushButton::clicked, this, [this, id] { afterEvent([this, id] { openShownPage(id); }); });
  m_form->addRow(open);
  m_form->addRow(tr("Style"),
                 textStyleChecks(json.value(QStringLiteral("style")).toObject(), QStringLiteral("drawingAnnotationStyle"),
                                 [this, id](const QJsonValue& style) {
                                   editAnnotation({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                                                   {QStringLiteral("drawing"), m_drawing},
                                                   {QStringLiteral("annotation"), id},
                                                   {QStringLiteral("style"), style}});
                                 }));
  // Its frame, in the drawing's Paper Units.
  const QString paper = shownPaperUnit();
  const QJsonArray size = page.value(QStringLiteral("size")).toArray();
  for (int side = 0; side < 2; ++side) {
    const QString shown = paperLengthText(size.at(side).toDouble(), paper);
    auto* field = new QLineEdit(shown);
    field->setObjectName(side == 0 ? QStringLiteral("drawingPageWidth") : QStringLiteral("drawingPageHeight"));
    field->setToolTip(tr("Or drag the selected frame's right or lower edge, or its corner"));
    connect(field, &QLineEdit::editingFinished, this, [this, send, field, shown, paper, size, side] {
      const QString text = field->text().trimmed();
      if (text == shown) {
        return;
      }
      const std::optional<double> typed = paperLengthMillimetres(text, paper);
      const double length =
          typed ? paperLengthWithin(*typed, kPageFrameLeast, kPageFrameMost, paper) : 0.0;
      if (!(length >= kPageFrameLeast) || length > kPageFrameMost) {
        setStatus(tr("A frame's side is a length of %1 to %2.")
                      .arg(paperLengthCaption(kPageFrameLeast, paper), paperLengthCaption(kPageFrameMost, paper)),
                  true);
        field->setText(shown);
        return;
      }
      QJsonArray changed = size;
      changed.replace(side, length);
      send({{QStringLiteral("size"), changed}});
    });
    m_form->addRow((side == 0 ? tr("Frame Width (%1)") : tr("Frame Height (%1)")).arg(paper), field);
  }
  qDebug().noquote() << QStringLiteral("Drawing panel page: %1, frame %2 x %3 mm%4")
                            .arg(page.value(QStringLiteral("section")).isString() ? QStringLiteral("a section")
                                                                                  : QStringLiteral("whole"),
                                 QString::number(size.at(0).toDouble(), 'f', 1),
                                 QString::number(size.at(1).toDouble(), 'f', 1),
                                 json.value(QStringLiteral("warning")).toString().isEmpty()
                                     ? QString()
                                     : QStringLiteral(", with a warning"));
}

} // namespace drawings
} // namespace mitcad
