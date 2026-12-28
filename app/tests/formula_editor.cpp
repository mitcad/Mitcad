// SPDX-License-Identifier: MIT
#include "UnitTests.hpp"
#include <algorithm>
#include <cstdio>
#include <cstdlib>

#include <QApplication>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QElapsedTimer>
#include <QFont>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeyEvent>
#include <QLabel>
#include <QListWidget>
#include <QTextCursor>
#include <QLineEdit>
#include <QPalette>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QTextBlock>
#include <QTextCharFormat>
#include <QTextDocument>
#include <QTextLayout>
#include <QThread>
#include <QTreeWidget>

#include "framework/FormulaEditor.hpp"
#include "framework/Theme.hpp"

namespace {
int failures=0;
void check(bool value,const char* expression,int line) {
  if (!value) { std::fprintf(stderr,"formula_editor.cpp:%d: check failed: %s\n",line,expression); ++failures; }
}
#define CHECK(value) check((value),#value,__LINE__)

// A key as the keyboard gives it, then what the event loop does after it.
void press(QWidget* widget,int key,const QString& text=QString()) {
  QKeyEvent down(QEvent::KeyPress,key,Qt::NoModifier,text);
  QApplication::sendEvent(widget,&down);
  QKeyEvent up(QEvent::KeyRelease,key,Qt::NoModifier,text);
  QApplication::sendEvent(widget,&up);
  QApplication::processEvents();
}

void typeText(QWidget* widget,const QString& text) {
  for (const QChar c:text) press(widget,0,QString(c));
}

QJsonObject token(const char* kind,int start,int end) {
  return {{QStringLiteral("kind"),QString::fromLatin1(kind)},{QStringLiteral("start"),start},{QStringLiteral("end"),end}};
}

// How far apart two colours are: the largest of their channels' differences.
int colourDistance(const QColor& a,const QColor& b) {
  return std::max({std::abs(a.red()-b.red()),std::abs(a.green()-b.green()),std::abs(a.blue()-b.blue())});
}

// Edit Formula's completion rows as drawn (mitcad#5966,
// docs/ui-reference/lists.md, Lists and trees rule 7), the text without antialiasing: a linked
// parameter's row (not the selected one) has its name in the row's text
// colour, then right of the name its source in TextSecondary, then what it
// is in the text colour again; an ordinary parameter's row has no source
// text, nothing of it in TextSecondary.
void checkCompletionColours(QListWidget* list,QListWidgetItem* linked,QListWidgetItem* ordinary) {
  CHECK(linked!=nullptr && ordinary!=nullptr);
  if (!linked || !ordinary) return;
  CHECK(!linked->isSelected() && !ordinary->isSelected());
  CHECK(linked->data(Qt::UserRole+1).toString()==QStringLiteral("from Rør_Ydre_Diameter"));
  CHECK(ordinary->data(Qt::UserRole+1).toString().isEmpty());
  const QPalette palette=list->palette();
  const QColor secondary=mitcad::themeColor(mitcad::ColorRole::TextSecondary,palette);
  const QColor inks[]={palette.color(QPalette::Active,QPalette::Text),palette.color(QPalette::Inactive,QPalette::Text)};
  for (const QColor& ink:inks) CHECK(colourDistance(secondary,ink)>24);
  CHECK(colourDistance(secondary,palette.color(QPalette::Base))>24);
  QImage image(list->viewport()->size(),QImage::Format_ARGB32_Premultiplied);
  image.fill(palette.color(QPalette::Base));
  list->viewport()->render(&image);
  struct Found { int secondary=0; int ink=0; int firstSecondary=-1; int lastSecondary=-1; int firstInk=-1; int lastInk=-1; };
  const auto scan=[&](QListWidgetItem* item) {
    Found found;
    const QRect row=list->visualItemRect(item).intersected(image.rect());
    for (int x=row.left();x<=row.right();++x) {
      for (int y=row.top();y<=row.bottom();++y) {
        const QColor pixel=image.pixelColor(x,y);
        if (colourDistance(pixel,secondary)<=8) {
          ++found.secondary;
          if (found.firstSecondary<0) found.firstSecondary=x;
          found.lastSecondary=x;
        } else if (colourDistance(pixel,inks[0])<=8 || colourDistance(pixel,inks[1])<=8) {
          ++found.ink;
          if (found.firstInk<0) found.firstInk=x;
          found.lastInk=x;
        }
      }
    }
    return found;
  };
  const Found withSource=scan(linked);
  CHECK(withSource.secondary>0);
  CHECK(withSource.ink>0);
  // The name first in the text colour, the source after it, what it is last.
  CHECK(withSource.firstInk>=0 && withSource.firstInk<withSource.firstSecondary);
  CHECK(withSource.firstSecondary>=list->visualItemRect(linked).left()+list->fontMetrics().horizontalAdvance(QStringLiteral("d4")));
  CHECK(withSource.lastInk>withSource.lastSecondary);
  const Found without=scan(ordinary);
  CHECK(without.secondary==0);
  CHECK(without.ink>0);
}

// Linked parameters in the editor (mitcad#5898, cloud report #2286):
// Extrude2's distance d6 = `d1/2+3+d1`, where d1 and d4 measure projected
// circles of 25.7 mm both driven by the linked design's Rør_Ydre_Diameter,
// d7 one of the same value driven by Rod_Diameter, d8 one whose source the
// model does not name, and d2 a formula of d1. The completions show the
// source beside the local name and put the local name alone in; the
// inspected part names the source of each d1 by its reference; the
// formula stays as written.
void linkedCompletionTests() {
  using namespace mitcad;
  const auto row=[](const char* name,const char* expression,const char* text,const char* kind,const char* source) {
    QJsonObject p{{QStringLiteral("name"),QString::fromLatin1(name)},{QStringLiteral("expression"),QString::fromLatin1(expression)},
                  {QStringLiteral("text"),QString::fromLatin1(text)},{QStringLiteral("unit"),QStringLiteral("mm")},
                  {QStringLiteral("kind"),QString::fromLatin1(kind)}};
    if (source!=nullptr) {
      p.insert(QStringLiteral("source_parameter"),QString::fromUtf8(source));
      p.insert(QStringLiteral("source_component"),QStringLiteral("CommonThings"));
    }
    return p;
  };
  ParameterSource source;
  source.parameters=[row] {
    return QJsonArray{row("d1","25.7 mm","25.7 mm","reference","Rør_Ydre_Diameter"),
                      row("d2","d1+8","33.7 mm","model",nullptr),
                      row("d4","25.7 mm","25.7 mm","reference","Rør_Ydre_Diameter"),
                      row("d6","d1/2+3+d1","41.55 mm","model",nullptr),
                      row("d7","25.7 mm","25.7 mm","reference","Rod_Diameter"),
                      row("d8","25.7 mm","25.7 mm","reference",nullptr)};
  };
  source.addParameter=[](const QJsonObject&,QString*) { return false; };
  // The caret's place the editor's help last asked for.
  int askedAt=-1;
  source.query=[&askedAt](const QJsonObject& asked) {
    if (asked.contains(QStringLiteral("cursor"))) askedAt=asked.value(QStringLiteral("cursor")).toInt();
    QJsonObject answer{{QStringLiteral("functions"),QJsonArray()},
                       {QStringLiteral("result"),QJsonObject{{QStringLiteral("text"),QStringLiteral("41.55 mm")}}}};
    if (asked.value(QStringLiteral("expression")).toString()!=QStringLiteral("d1/2+3+d1")) return answer;
    answer.insert(QStringLiteral("tokens"),QJsonArray{token("name",0,2),token("operator",2,3),token("number",3,4),
        token("operator",4,5),token("number",5,6),token("operator",6,7),token("name",7,9)});
    const int cursor=asked.value(QStringLiteral("cursor")).toInt();
    const int start=cursor<=2 ? 0 : cursor>=7 ? 7 : 5;
    answer.insert(QStringLiteral("selection"),QJsonObject{{QStringLiteral("start"),start},{QStringLiteral("end"),start==5 ? 6 : start+2},
        {QStringLiteral("text"),start==5 ? QStringLiteral("3 mm") : QStringLiteral("25.7 mm")}});
    return answer;
  };
  ParameterFieldOptions options;
  options.own=QStringLiteral("d6");
  options.kind=ParameterKind::Length;
  FormulaEditor editor(source,options,QString());
  editor.show();
  auto* text=editor.findChild<QPlainTextEdit*>(QStringLiteral("formulaText"));
  auto* list=editor.findChild<QListWidget*>(QStringLiteral("formulaCompletions"));
  auto* part=editor.findChild<QLabel*>(QStringLiteral("formulaPartValue"));
  CHECK(text && list && part);
  if (!text || !list || !part) return;
  // The rows' text without antialiasing: each pixel of a letter is then its
  // pen's colour (checkCompletionColours).
  QFont plain=list->font();
  plain.setStyleStrategy(QFont::NoAntialias);
  list->setFont(plain);
  const auto rowOf=[list](const char* name) -> QListWidgetItem* {
    for (int i=0;i<list->count();++i) {
      if (list->item(i)->data(Qt::UserRole).toString()==QString::fromLatin1(name)) return list->item(i);
    }
    return nullptr;
  };
  const auto caretAt=[text](int position) {
    QTextCursor cursor=text->textCursor(); cursor.setPosition(position); text->setTextCursor(cursor);
    QApplication::processEvents();
  };
  text->setPlainText(QStringLiteral("d1/2+3+"));
  caretAt(7);
  typeText(text,QStringLiteral("d"));
  CHECK(list->isVisible());
  // d1 to d8 but the field's own d6, in order; both projections with
  // Rør_Ydre_Diameter beside their names, d7 with its other driver, d2 and
  // d8 without.
  CHECK(list->count()==5);
  for (const char* name:{"d1","d4"}) {
    QListWidgetItem* item=rowOf(name);
    CHECK(item!=nullptr);
    if (!item) continue;
    CHECK(item->text().startsWith(QStringLiteral("%1  from Rør_Ydre_Diameter    parameter, 25.7 mm").arg(name)));
    CHECK(item->toolTip()==QStringLiteral("%1 measures Rør_Ydre_Diameter of the linked component CommonThings").arg(name));
  }
  CHECK(rowOf("d7")!=nullptr && rowOf("d7")->text().startsWith(QStringLiteral("d7  from Rod_Diameter")));
  for (const char* name:{"d2","d8"}) {
    QListWidgetItem* item=rowOf(name);
    CHECK(item!=nullptr && !item->text().contains(QStringLiteral("from")) && item->toolTip().isEmpty());
  }
  CHECK(rowOf("d6")==nullptr);
  CHECK(list->width()>=320);
  checkCompletionColours(list,rowOf("d4"),rowOf("d2"));
  // The first row is d1: Enter puts exactly d1 in at the caret.
  CHECK(list->currentItem()==rowOf("d1"));
  press(text,Qt::Key_Return);
  CHECK(text->toPlainText()==QStringLiteral("d1/2+3+d1"));
  CHECK(!list->isVisible());
  // Each d1 inspected: its value and the source it measures, with the list
  // closed; the number between them its value only.
  const QString named=QStringLiteral("d1 → 25.7 mm\nd1 measures Rør_Ydre_Diameter of the linked component CommonThings");
  // The help follows the caret after a short pause: until it has asked for
  // the caret's place, at most 5 s.
  const auto helpAt=[&askedAt,&caretAt](int position) {
    askedAt=-1;
    caretAt(position);
    QElapsedTimer clock;
    clock.start();
    while (askedAt!=position && clock.elapsed()<5000) {
      QApplication::processEvents();
      QThread::msleep(1);
    }
    return askedAt==position;
  };
  CHECK(helpAt(1));
  CHECK(part->text()==named);
  CHECK(helpAt(8));
  CHECK(part->text()==named);
  CHECK(helpAt(5));
  CHECK(part->text()==QStringLiteral("3 → 3 mm"));
  // The formula as written.
  CHECK(editor.expression()==QStringLiteral("d1/2+3+d1"));
  editor.reject();
}

// Completion (mitcad#667): only typed text opens the list, a caret move
// closes it and leaves its keys to the text, `Screws.` goes on with the
// table's columns, and a `.` that follows already is not doubled.
void completionTests(mitcad::ParameterSource source,const mitcad::ParameterFieldOptions& options) {
  using namespace mitcad;
  source.query=[](const QJsonObject&) {
    return QJsonObject{{QStringLiteral("functions"),QJsonArray{
        QJsonObject{{QStringLiteral("name"),QStringLiteral("SIN")},{QStringLiteral("description"),QStringLiteral("Sine")},{QStringLiteral("example"),QStringLiteral("SIN(30 deg)")}}}},
        {QStringLiteral("tables"),QJsonArray{QJsonObject{{QStringLiteral("name"),QStringLiteral("Screws")},
            {QStringLiteral("columns"),QJsonArray{
                QJsonObject{{QStringLiteral("name"),QStringLiteral("Size")},{QStringLiteral("unit"),QStringLiteral("Text")}},
                QJsonObject{{QStringLiteral("name"),QStringLiteral("dk")},{QStringLiteral("unit"),QStringLiteral("mm")}}}}}}}};
  };
  FormulaEditor editor(source,options,QString());
  editor.show();
  auto* text=editor.findChild<QPlainTextEdit*>(QStringLiteral("formulaText"));
  auto* list=editor.findChild<QListWidget*>(QStringLiteral("formulaCompletions"));
  CHECK(text && list);
  if (!text || !list) return;
  const auto caretAt=[text](int position) {
    QTextCursor cursor=text->textCursor(); cursor.setPosition(position); text->setTextCursor(cursor);
    QApplication::processEvents();
  };
  // Text put in and a caret moved after a name: no list.
  text->setPlainText(QStringLiteral("SIN"));
  caretAt(3);
  CHECK(!list->isVisible());
  // Typed: the tables and functions that start with it; Enter takes the
  // first, Screws., and the list goes on with its columns.
  text->clear();
  typeText(text,QStringLiteral("S"));
  CHECK(list->isVisible() && list->count()==2);
  press(text,Qt::Key_Return);
  CHECK(text->toPlainText()==QStringLiteral("Screws."));
  CHECK(list->isVisible() && list->count()==2);
  typeText(text,QStringLiteral("d"));
  CHECK(list->isVisible() && list->count()==1);
  press(text,Qt::Key_Tab);
  CHECK(text->toPlainText()==QStringLiteral("Screws.dk"));
  CHECK(!list->isVisible());
  // A caret move closes an open list: Enter is a new line again.
  text->setPlainText(QStringLiteral("1 + "));
  caretAt(4);
  typeText(text,QStringLiteral("Sc"));
  CHECK(list->isVisible());
  press(text,Qt::Key_Left);
  CHECK(!list->isVisible());
  press(text,Qt::Key_Return);
  CHECK(text->toPlainText().contains(QLatin1Char('\n')));
  // A `.` that follows already: `Scr|.dk` gives `Screws.dk`.
  text->setPlainText(QStringLiteral("Sc.dk"));
  caretAt(2);
  typeText(text,QStringLiteral("r"));
  CHECK(list->isVisible());
  press(text,Qt::Key_Return);
  CHECK(text->toPlainText()==QStringLiteral("Screws.dk"));
  editor.reject();
  linkedCompletionTests();
}

// The code editor (mitcad#2179): the text coloured by the model's tokens
// (byte ranges, here after a two-byte character), an unknown name in the
// error's colour with its underline, the bracket at the caret and its match
// marked; completion with a parameter's value, a function's arguments and,
// after a number, the units, what is typed first.
void codeEditorTests() {
  using namespace mitcad;
  ParameterSource source;
  source.parameters=[] { return QJsonArray{QJsonObject{{QStringLiteral("name"),QStringLiteral("width")},
      {QStringLiteral("kind"),QStringLiteral("user")},{QStringLiteral("unit"),QStringLiteral("mm")},
      {QStringLiteral("text"),QStringLiteral("40 mm")}}}; };
  int tokenQueries=0;
  source.query=[&tokenQueries](const QJsonObject& query) {
    if (query.value(QStringLiteral("tokens_only")).toBool()) {
      ++tokenQueries;
      // "é + MAX(width; gap) * 2 m": é is two bytes in UTF-8.
      const auto token=[](const char* kind,int start,int end) {
        return QJsonObject{{QStringLiteral("kind"),QLatin1String(kind)},{QStringLiteral("start"),start},
                           {QStringLiteral("end"),end}};
      };
      if (query.value(QStringLiteral("expression")).toString()!=QStringLiteral("é + MAX(width; gap) * 2 m")) {
        return QJsonObject{{QStringLiteral("tokens"),QJsonArray{}}};
      }
      return QJsonObject{{QStringLiteral("tokens"),QJsonArray{
          token("unknown",0,2),token("operator",3,4),token("function",5,8),token("bracket",8,9),
          token("name",9,14),token("separator",14,15),token("unknown",16,19),token("bracket",19,20),
          token("operator",21,22),token("number",23,24),token("unit",25,26)}}};
    }
    return QJsonObject{{QStringLiteral("functions"),QJsonArray{
        QJsonObject{{QStringLiteral("name"),QStringLiteral("MAX")},{QStringLiteral("description"),QStringLiteral("Largest")},
                    {QStringLiteral("example"),QStringLiteral("MAX(1; 2)")},
                    {QStringLiteral("arguments"),QJsonArray{QStringLiteral("value"),QStringLiteral("...")}}}}},
        {QStringLiteral("units"),QJsonArray{QStringLiteral("micron"),QStringLiteral("mm"),QStringLiteral("m"),
                                            QStringLiteral("mi")}}};
  };
  ParameterFieldOptions options;
  FormulaEditor editor(source,options,QStringLiteral("é + MAX(width; gap) * 2 m"));
  editor.show();
  QApplication::processEvents();
  auto* text=editor.findChild<QPlainTextEdit*>(QStringLiteral("formulaText"));
  auto* list=editor.findChild<QListWidget*>(QStringLiteral("formulaCompletions"));
  CHECK(text && list);
  if (!text || !list) return;
  CHECK(tokenQueries>0);
  // UTF-16 positions: é is one character.
  CHECK(editor.tokenKindAt(0)==QStringLiteral("unknown"));
  CHECK(editor.tokenKindAt(1).isEmpty());
  CHECK(editor.tokenKindAt(4)==QStringLiteral("function"));
  CHECK(editor.tokenKindAt(8)==QStringLiteral("name"));
  CHECK(editor.tokenKindAt(15)==QStringLiteral("unknown"));
  CHECK(editor.tokenKindAt(24)==QStringLiteral("unit"));
  // The colours shown are the kinds' (light or dark by the palette).
  const QPalette palette=text->palette();
  const auto shown=[text](int position) {
    QTextCharFormat format;
    const QTextBlock block=text->document()->findBlock(position);
    for (const QTextLayout::FormatRange& range : block.layout()->formats()) {
      if (range.start<=position-block.position() && position-block.position()<range.start+range.length) format=range.format;
    }
    return format;
  };
  CHECK(shown(4).foreground().color()==formulaTokenColor(QStringLiteral("function"),palette));
  CHECK(shown(8).foreground().color()==themeColor(ColorRole::FormulaName,palette));
  CHECK(shown(22).foreground().color()==themeColor(ColorRole::FormulaNumber,palette));
  CHECK(shown(15).foreground().color()==themeColor(ColorRole::ErrorText,palette));
  CHECK(shown(15).underlineStyle()==QTextCharFormat::WaveUnderline);
  CHECK(shown(4).foreground().color()!=shown(8).foreground().color());
  CHECK(formulaTokenFormat(QStringLiteral("keyword"),palette).fontWeight()==QFont::Bold);
  CHECK(formulaTokenColor(QStringLiteral("unit"),palette)!=formulaTokenColor(QStringLiteral("number"),palette));
  // The caret before `(`: the line and the two brackets marked.
  QTextCursor cursor=text->textCursor();
  cursor.setPosition(7);
  text->setTextCursor(cursor);
  QApplication::processEvents();
  CHECK(text->extraSelections().size()==3);
  // Between the brackets: only the line.
  cursor.setPosition(10);
  text->setTextCursor(cursor);
  QApplication::processEvents();
  CHECK(text->extraSelections().size()==1);
  // Completion: a parameter with its value, a function with its arguments.
  text->clear();
  typeText(text,QStringLiteral("w"));
  CHECK(list->isVisible() && list->count()==1 && list->item(0)->text().contains(QStringLiteral("40 mm")));
  text->clear();
  typeText(text,QStringLiteral("MA"));
  CHECK(list->isVisible() && list->count()==1 && list->item(0)->text().contains(QStringLiteral("value; ...")));
  // After a number the units, as written; what is typed first.
  text->clear();
  typeText(text,QStringLiteral("5 m"));
  CHECK(list->isVisible() && list->count()==4);
  CHECK(list->isVisible() && list->item(0)->data(Qt::UserRole).toString()==QStringLiteral("m"));
  press(text,Qt::Key_Tab);
  CHECK(text->toPlainText()==QStringLiteral("5 m"));
  text->clear();
  typeText(text,QStringLiteral("5 mm"));
  CHECK(!list->isVisible());
  // Not where a value stands.
  text->clear();
  typeText(text,QStringLiteral("1 + mi"));
  CHECK(!list->isVisible());
  editor.reject();
}

// The formula of a curve copied from a design in millimetres (mitcad#6908):
// the value shown is the model's in the curve's own units; without them, or
// for a value that is no curve's formula, the query names none.
void ownUnitsTests() {
  using namespace mitcad;
  QJsonObject asked;
  ParameterSource source;
  source.query=[&asked](const QJsonObject& query) {
    if (query.contains(QStringLiteral("cursor"))) asked=query;
    return QJsonObject{};
  };
  const QJsonObject units{{QStringLiteral("length"),QStringLiteral("mm")},{QStringLiteral("angle"),QStringLiteral("deg")}};
  const auto query=[&](const QString& variable,const QJsonObject& own) {
    ParameterFieldOptions options;
    options.variable=variable;
    options.expressionUnits=own;
    asked=QJsonObject();
    FormulaEditor editor(source,options,QStringLiteral("x^2 / 20"));
    CHECK(asked.value(QStringLiteral("expression")).toString()==QStringLiteral("x^2 / 20"));
    return asked;
  };
  CHECK(query(QStringLiteral("x"),units).value(QStringLiteral("expression_units")).toObject()==units);
  CHECK(!query(QStringLiteral("x"),QJsonObject()).contains(QStringLiteral("expression_units")));
  CHECK(!query(QString(),units).contains(QStringLiteral("expression_units")));
}

// Assignment formulas return library identifiers as text. OK must validate
// the edited text with that kind before accepting the editor's result.
void textFormulaTests() {
  using namespace mitcad;
  const QString expression=QStringLiteral("if(Holes == 'Yes'; 'paint_red'; 'paint_black')");
  QString queriedExpression;
  QString queriedKind;
  ParameterSource source;
  source.query=[&](const QJsonObject& query) {
    if (!query.contains(QStringLiteral("expression"))) return QJsonObject{};
    queriedExpression=query.value(QStringLiteral("expression")).toString();
    queriedKind=query.value(QStringLiteral("kind")).toString();
    if (queriedKind!=QStringLiteral("text")) {
      return QJsonObject{{QStringLiteral("error"),QJsonObject{
          {QStringLiteral("message"),QStringLiteral("text where a number is expected")}}}};
    }
    return QJsonObject{{QStringLiteral("result"),QJsonObject{
        {QStringLiteral("text"),QStringLiteral("paint_red")}}}};
  };
  ParameterFieldOptions options;
  options.kind=ParameterKind::Text;
  options.anyKind=true;
  FormulaEditor editor(source,options,QStringLiteral("'paint_black'"));
  auto* text=editor.findChild<QPlainTextEdit*>(QStringLiteral("formulaText"));
  auto* buttons=editor.findChild<QDialogButtonBox*>();
  CHECK(text && buttons && buttons->button(QDialogButtonBox::Ok));
  if (!text || !buttons || !buttons->button(QDialogButtonBox::Ok)) return;
  text->selectAll();
  typeText(text,expression);
  buttons->button(QDialogButtonBox::Ok)->click();
  CHECK(queriedKind==QStringLiteral("text"));
  CHECK(queriedExpression==expression);
  CHECK(editor.result()==QDialog::Accepted);
  CHECK(editor.expression()==expression);
}
}

int formulaEditorTests() {
  using namespace mitcad;
  int mutations=0;
  ParameterSource source;
  source.parameters=[] { return QJsonArray{QJsonObject{{QStringLiteral("name"),QStringLiteral("count")},
      {QStringLiteral("kind"),QStringLiteral("user")}, {QStringLiteral("limits"),QJsonObject{{QStringLiteral("min"),QStringLiteral("2")}}}}}; };
  source.addParameter=[&mutations](const QJsonObject&,QString*) { ++mutations; return true; };
  source.query=[](const QJsonObject&) {
    return QJsonObject{{QStringLiteral("functions"),QJsonArray{
        QJsonObject{{QStringLiteral("name"),QStringLiteral("FLOOR")},{QStringLiteral("description"),QStringLiteral("Round down")},{QStringLiteral("example"),QStringLiteral("FLOOR(4.5)")}},
        QJsonObject{{QStringLiteral("name"),QStringLiteral("SIN")},{QStringLiteral("description"),QStringLiteral("Sine")},{QStringLiteral("example"),QStringLiteral("SIN(30 deg)")}}}}};
  };
  ParameterFieldOptions options;
  options.own=QStringLiteral("count");
  options.kind=ParameterKind::Unitless;
  FormulaEditor editor(source,options,QStringLiteral("count + 1"));
  auto* text=editor.findChild<QPlainTextEdit*>(QStringLiteral("formulaText"));
  auto* search=editor.findChild<QLineEdit*>(QStringLiteral("formulaFunctionSearch"));
  auto* functions=editor.findChild<QTreeWidget*>(QStringLiteral("formulaFunctions"));
  auto* templates=editor.findChild<QComboBox*>(QStringLiteral("formulaTemplates"));
  auto* minimum=editor.findChild<QLineEdit*>(QStringLiteral("formulaMin"));
  auto* maximum=editor.findChild<QLineEdit*>(QStringLiteral("formulaMax"));
  CHECK(text && search && functions && templates && minimum && maximum);
  if (!text || !search || !functions || !templates || !minimum || !maximum) return failures;
  CHECK(functions->topLevelItemCount()==2);
  search->setText(QStringLiteral("round down"));
  CHECK(functions->topLevelItemCount()==1);
  CHECK(functions->topLevelItem(0)->text(0)==QStringLiteral("FLOOR"));
  CHECK(functions->topLevelItem(0)->text(2)==QStringLiteral("FLOOR(4.5)"));
  CHECK(editor.expression()==QStringLiteral("count + 1"));
  text->selectAll();
  templates->setCurrentIndex(1);
  CHECK(editor.expression()==QStringLiteral("FLOOR(length / pitch)"));
  CHECK(minimum->isEnabled() && minimum->text()==QStringLiteral("2"));
  maximum->setText(QStringLiteral("20"));
  CHECK(editor.limitsChanged());
  const QJsonObject command=editor.parameterCommand();
  CHECK(command.value(QStringLiteral("name")).toString()==QStringLiteral("count"));
  CHECK(command.value(QStringLiteral("max")).toString()==QStringLiteral("20"));
  CHECK(command.value(QStringLiteral("step")).isNull());
  editor.reject();
  CHECK(mutations==0); // Opening and canceling only edit local formula text.
  source.limitProblem=[](const QJsonObject&) { return QStringLiteral("Held by the open feature editor"); };
  FormulaEditor held(source,options,QStringLiteral("5"));
  CHECK(!held.findChild<QLineEdit*>(QStringLiteral("formulaMin"))->isEnabled());
  CHECK(!held.findChild<QLineEdit*>(QStringLiteral("formulaMax"))->isEnabled());
  const QString signature=formulaSignatureHtml({{QStringLiteral("name"),QStringLiteral("FLOOR")},
      {QStringLiteral("arguments"),QJsonArray{QStringLiteral("value"),QStringLiteral("[step]")}},
      {QStringLiteral("argument"),1}});
  CHECK(signature==QStringLiteral("FLOOR(value; <b><u>[step]</u></b>)"));
  completionTests(source,options);
  codeEditorTests();
  textFormulaTests();
  ownUnitsTests();
  return failures;
}
MITCAD_UNIT_TEST(formulaEditorTests);
