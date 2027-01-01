// SPDX-License-Identifier: MIT
#pragma once

// Instructions for AI assistants and MitCad Cloud (mitcad#5776).
//
// Publishing a design: the project's and the design's instructions go only
// when the publisher checks them, each on its own (both unchecked at
// first), after seeing exactly what goes (PublishInstructionsChoice), and
// so does the design's Notebook (mitcad#8137); the
// copy has none of what was left out, the source stays as it is, and no
// approval is ever published (approvals live in the user's own store).
//
// Opening a MitCad Cloud project: instructions written on another computer
// or of an unknown origin are not trusted as the user's own; the user sees
// them first (askCloudOpen) and may open it without AI instructions, which
// disables them for the design that opens (for each design not open yet
// when a whole project opens, mitcad#6100) until the user enables them
// again in Review AI Assistant Content.

#include <QJsonObject>
#include <QList>
#include <QPair>
#include <QString>
#include <QStringList>
#include <QWidget>

class QCheckBox;
class QLabel;
class QPushButton;

namespace mitcad::agent {

// The instructions stored in a project folder and its designs.
struct FoundInstructions {
  QString project; // the project's (its marker's "instructions"); empty: none
  // Each design file with instructions of its own (its path, the text).
  QList<QPair<QString, QString>> designs;
  bool empty() const { return project.isEmpty() && designs.isEmpty(); }
};

// The project's instructions in the marker of folder `root` ("" none).
QString projectInstructionsAt(const QString& root);
// The design instructions stored in the design file `design` ("" none).
QString designInstructionsIn(const QString& design);
// The Notebook of a design file's fields as Markdown, to be seen before it is
// published (mitcad#8137): each page under its name, without the to-dos'
// markers, then the names of its Named Places and files; "" for none.
QString notebookPreview(const QJsonObject& design);
// What the project at `root` holds: its instructions, and those of
// `design` when given, else of the designs in the project (at most a few
// hundred files looked at).
FoundInstructions instructionsAt(const QString& root, const QString& design);
// The project folder of a design file: the nearest folder above it with a
// project marker; empty for a design in no project.
QString projectRootOf(const QString& design);

// Instructions written on this computer: the editors of Project and Design
// Instructions note each text the user saves (its digest only, in the
// application's settings). An agent's text (set_design_instructions) or a
// text that came with a synchronized version is not noted.
void noteAuthoredHere(const QString& text);
bool authoredHere(const QString& text);

// Whether every text in `found` was written on this computer or is approved
// for AI assistants already: then opening it shows no warning (the user
// wrote or saw this exact text).
bool knownHere(const QString& root, const FoundInstructions& found);

// What the user chose when a project with instructions opens.
enum class CloudOpenChoice { Open, OpenWithoutInstructions, Cancel };
// The warning before a MitCad Cloud project with instructions of another
// computer or of unknown origin opens: Preview Instructions, Open Without
// AI Instructions, Open, Cancel. Kept out of agents' pictures and input.
// `scope` says what Open Without AI Instructions disables (withoutScopeText).
CloudOpenChoice askCloudOpen(QWidget* parent, const QString& name, const QString& scope,
                             const FoundInstructions& found);

// The design files Open Without AI Instructions disables the instructions
// for (mitcad#6100): `design` alone when that design opens; when the whole
// project at `root` opens (`design` empty), each design of it that is not
// in `open` (the files open in MitCad now), which stay as they are.
QStringList designsWithoutInstructions(const QString& root, const QString& design, const QStringList& open);
// The same said to the user before they choose: `design` as above,
// `someOpen` whether a design of the project is open already.
QString withoutScopeText(const QString& design, bool someOpen);

// The Publish Design form's choice (StartAddCard): Include the project's
// instructions, Include the design's instructions and Include the design's
// Notebook, unchecked, each shown only when there is one, with Preview… showing exactly what goes.
class PublishInstructionsChoice : public QWidget {
  Q_OBJECT

public:
  explicit PublishInstructionsChoice(QWidget* parent = nullptr);
  // Reads the saved design file `design` and its project; hidden when they
  // hold no instructions and no Notebook. Every choice unchecked.
  void setDesign(const QString& design);
  void clear();
  // The create_project fields: "design_instructions" (bool), "notebook"
  // (bool) and "project_instructions" (the text shown), only those chosen.
  QJsonObject fields() const;

private:
  void preview();
  void updatePreview();

  QString m_project;
  QString m_design;
  QString m_designName; // the design file's name
  QString m_notebook;   // notebookPreview of the design
  QLabel* m_intro = nullptr;
  QCheckBox* m_includeProject = nullptr;
  QCheckBox* m_includeDesign = nullptr;
  QCheckBox* m_includeNotebook = nullptr;
  QPushButton* m_preview = nullptr;
};

} // namespace mitcad::agent
