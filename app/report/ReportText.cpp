// SPDX-License-Identifier: MIT
#include "ReportText.hpp"
#include "framework/TrialIdentity.hpp"
#include "mcp/LogRing.hpp"

#include <algorithm>
#include <cstdlib>
#include <memory>
#include <utility>

#include <QByteArray>
#include <QCoreApplication>
#include <QCryptographicHash>
#include <QDateTime>
#include <QDir>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonValue>
#include <QLocale>
#include <QRegularExpression>
#include <QSet>
#include <QSysInfo>
#include <QtGlobal>

#if __has_include(<cxxabi.h>)
#include <cxxabi.h>
#define MITCAD_HAS_CXXABI 1
#endif

namespace mitcad::report {
namespace {

// Characters that end a path in running text.
const QString kPathChars = QStringLiteral(R"([^\s"'<>|*?()\[\],;:])");
const QString kUnixPathChars = QStringLiteral(R"([^\s/"'<>|*?()\[\],;:])");

// Names that stay after <path>/: programs, libraries and source files.
const QRegularExpression kKeptName(
    QStringLiteral(R"(^(mitcad(-render|-cli|-updater)?(\.exe)?|[\w.+-]+\.(so(\.[\d.]+)?|dylib|dll|exe|cpp|cxx|cc|c|)"
                   R"(hpp|hxx|h|mm|rs|py|sh))$)"),
    QRegularExpression::CaseInsensitiveOption);
const QRegularExpression kExtension(QStringLiteral(R"(\.([A-Za-z0-9]{1,8})$)"));

QString maskedPath(const QString& path) {
  const QStringList parts = path.split(QRegularExpression(QStringLiteral(R"([\\/])")), Qt::SkipEmptyParts);
  const QString name = parts.isEmpty() ? QString() : parts.last();
  if (path.endsWith(QLatin1Char('/')) || path.endsWith(QLatin1Char('\\')) || parts.size() < 2 ||
      name == QStringLiteral("<home>")) {
    return QStringLiteral("<path>");
  }
  if (kKeptName.match(name).hasMatch()) {
    return QStringLiteral("<path>/") + name;
  }
  const QRegularExpressionMatch extension = kExtension.match(name);
  if (extension.hasMatch() && extension.capturedStart() > 0) {
    return QStringLiteral("<path>/<file>.") + extension.captured(1);
  }
  return QStringLiteral("<path>");
}

QRegularExpression wordPattern(const QString& word) {
  return QRegularExpression(QStringLiteral(R"((?<![\w-]))") + QRegularExpression::escape(word) +
                                QStringLiteral(R"((?![\w-]))"),
                            QRegularExpression::CaseInsensitiveOption);
}

bool maskableName(const QString& name) {
  static const QStringList kept{QStringLiteral("mitcad"), QStringLiteral("localhost"), QStringLiteral("user"),
                                QStringLiteral("home"), QStringLiteral("path"), QStringLiteral("file")};
  return name.size() >= 3 && !kept.contains(name, Qt::CaseInsensitive);
}

QString demangled(const QString& symbol) {
#ifdef MITCAD_HAS_CXXABI
  if (symbol.startsWith(QStringLiteral("_Z"))) {
    int status = 0;
    const QByteArray mangled = symbol.toUtf8();
    std::unique_ptr<char, void (*)(void*)> name(abi::__cxa_demangle(mangled.constData(), nullptr, nullptr, &status),
                                                std::free);
    if (status == 0 && name) {
      QString text = QString::fromUtf8(name.get());
      // Rust's legacy names end with a hash of the crate: not the same
      // from one build to the next.
      static const QRegularExpression rustHash(QStringLiteral(R"(::h[0-9a-f]{16}$)"));
      text.remove(rustHash);
      return text;
    }
  }
#endif
  return symbol;
}

QString baseName(const QString& path) {
  const qsizetype slash = std::max(path.lastIndexOf(QLatin1Char('/')), path.lastIndexOf(QLatin1Char('\\')));
  return path.mid(slash + 1).trimmed();
}

// The qualified name at the start of a mangled (Itanium C++ ABI) symbol,
// without its parameters: "_ZN6mitcad5crash6detail8onSignalEiP9siginfo_tPv"
// is "mitcad::crash::detail::onSignal", "_ZSt9terminatev" "std::terminate".
// The symbol itself when it does not start with one.
QString qualifiedName(const QString& symbol) {
  qsizetype at = 2; // after "_Z"
  const bool nested = symbol.mid(at, 1) == QStringLiteral("N");
  if (nested) {
    ++at;
    // A member function's qualifiers.
    while (at < symbol.size() && QStringLiteral("rVKRO").contains(symbol[at])) {
      ++at;
    }
  }
  QStringList parts;
  if (symbol.mid(at, 2) == QStringLiteral("St")) {
    parts << QStringLiteral("std");
    at += 2;
  }
  while (at < symbol.size() && symbol[at].isDigit()) {
    qsizetype end = at;
    while (end < symbol.size() && symbol[end].isDigit()) {
      ++end;
    }
    const qsizetype length = symbol.mid(at, end - at).toInt();
    if (length <= 0 || end + length > symbol.size()) {
      break;
    }
    parts << symbol.mid(end, length);
    at = end + length;
    if (!nested) {
      break;
    }
  }
  return parts.isEmpty() ? symbol : parts.join(QStringLiteral("::"));
}

// Frames of the crash's machinery at the top of a stack: the handlers,
// the signal's delivery, abort(), the exception and panic runtimes.
bool machinery(const Frame& frame) {
  static const QStringList names{
      QStringLiteral("raise"), QStringLiteral("gsignal"), QStringLiteral("abort"), QStringLiteral("pthread_kill"),
      QStringLiteral("__pthread_kill_implementation"), QStringLiteral("__pthread_kill_internal"),
      QStringLiteral("__restore_rt"), QStringLiteral("_sigtramp"), QStringLiteral("__cxa_throw"),
      QStringLiteral("__cxa_rethrow"), QStringLiteral("rust_panic"), QStringLiteral("KiUserExceptionDispatcher"),
      QStringLiteral("UnhandledExceptionFilter"), QStringLiteral("RtlCaptureStackBackTrace"),
      QStringLiteral("CaptureStackBackTrace"),
      // An unhandled C++ exception on Windows (mitcad#773): the throw.
      QStringLiteral("RaiseException"), QStringLiteral("_CxxThrowException"), QStringLiteral("CxxThrowException"),
      // The C runtime's way to a failure it reports (mitcad#7060).
      QStringLiteral("_invalid_parameter"), QStringLiteral("_invalid_parameter_internal"),
      QStringLiteral("_invalid_parameter_noinfo"), QStringLiteral("_invalid_parameter_noinfo_noreturn"),
      QStringLiteral("_invoke_watson"), QStringLiteral("_purecall")};
  static const QStringList prefixes{
      QStringLiteral("mitcad::crash::detail::"), QStringLiteral("mitcad::geometry::detail::dispatch_occt_signal"),
      QStringLiteral("mitcad::geometry::detail::call_signal_handler"), QStringLiteral("std::terminate"),
      QStringLiteral("__cxxabiv1::"), QStringLiteral("_Unwind_"), QStringLiteral("std::panicking::"),
      QStringLiteral("core::panicking::"), QStringLiteral("std::sys::"), QStringLiteral("std::process::abort"),
      QStringLiteral("std::rt::"), QStringLiteral("__rust_"), QStringLiteral("cxx::unwind::"),
      QStringLiteral("<cxx::unwind::"), QStringLiteral("panic_abort::")};
  // A name still mangled (without a demangler, as with MSVC for another
  // platform's stack): its qualified name, as the names and prefixes are.
  const QString symbol = frame.symbol.startsWith(QStringLiteral("_Z")) ? qualifiedName(frame.symbol) : frame.symbol;
  const QString name = symbol.section(QLatin1Char('('), 0, 0);
  if (names.contains(name)) {
    return true;
  }
  for (const QString& prefix : prefixes) {
    if (symbol.startsWith(prefix)) {
      return true;
    }
  }
  if (!frame.symbol.isEmpty()) {
    return false;
  }
  // Frames without a name in the system's libraries (the signal's
  // trampoline, the C library's insides) and, on Windows, its exception
  // dispatch.
  static const QRegularExpression system(
      QStringLiteral(R"(^(libc\.so.*|libpthread\.so.*|libsystem_.*\.dylib|ntdll\.dll|kernelbase\.dll|kernel32\.dll|)"
                     R"(ucrtbased?\.dll|vcruntime140d?\.dll|msvcp140d?\.dll)$)"),
      QRegularExpression::CaseInsensitiveOption);
  return system.match(frame.module).hasMatch();
}

QString shortKey(const QByteArray& text) {
  return QString::fromLatin1(QCryptographicHash::hash(text, QCryptographicHash::Sha256).toHex().left(12));
}

} // namespace

// ---------------------------------------------------------------------------
// Masking

MaskContext currentMaskContext() {
  MaskContext context;
  context.home = QDir::homePath();
  context.user = qEnvironmentVariable("USER");
  if (context.user.isEmpty()) {
    context.user = qEnvironmentVariable("USERNAME");
  }
  if (context.user.isEmpty()) {
    context.user = QDir(context.home).dirName();
  }
  context.host = QSysInfo::machineHostName();
  return context;
}

QString mask(const QString& text, const MaskContext& context) {
  QString result = text;
  // The home folder, with either kind of slash.
  const QStringList homeParts =
      context.home.split(QRegularExpression(QStringLiteral(R"([\\/])")), Qt::SkipEmptyParts);
  if (homeParts.size() >= 1 && context.home.size() >= 3) {
    QStringList escaped;
    for (const QString& part : homeParts) {
      escaped << QRegularExpression::escape(part);
    }
    const bool rooted = context.home.startsWith(QLatin1Char('/')) || context.home.startsWith(QLatin1Char('\\'));
    const QRegularExpression home((rooted ? QStringLiteral(R"([\\/])") : QString()) +
                                      escaped.join(QStringLiteral(R"([\\/])")) +
                                      QStringLiteral(R"((?=[\\/\s"'<>()\[\],;:]|$))"),
                                  QRegularExpression::CaseInsensitiveOption);
    result.replace(home, QStringLiteral("<home>"));
  }
  // Absolute paths.
  static const QRegularExpression paths(
      QStringLiteral(R"(<home>(?:[\\/]%1*)*)"
                     R"(|(?<![\w])[A-Za-z]:[\\/]%1*)"
                     R"(|\\\\%1+)"
                     R"(|(?<![\w.~:/\\<>-])~(?:/%2+)+/?)"
                     R"(|(?<![\w.~:/\\<>-])(?:/%2+){2,}/?)")
          .arg(kPathChars, kUnixPathChars));
  QString masked;
  qsizetype last = 0;
  for (QRegularExpressionMatchIterator it = paths.globalMatch(result); it.hasNext();) {
    const QRegularExpressionMatch match = it.next();
    masked += result.mid(last, match.capturedStart() - last);
    // A full stop after a path ends the sentence.
    QString path = match.captured();
    qsizetype end = match.capturedEnd();
    while (path.endsWith(QLatin1Char('.'))) {
      path.chop(1);
      --end;
    }
    // The home folder itself stays "<home>".
    masked += path == QStringLiteral("<home>") ? path : maskedPath(path);
    last = end;
  }
  masked += result.mid(last);
  result = masked;
  // The user's and the computer's names.
  if (maskableName(context.user)) {
    result.replace(wordPattern(context.user), QStringLiteral("<user>"));
  }
  if (maskableName(context.host)) {
    result.replace(wordPattern(context.host), QStringLiteral("<host>"));
  }
  const QString shortHost = context.host.section(QLatin1Char('.'), 0, 0);
  if (shortHost != context.host && maskableName(shortHost)) {
    result.replace(wordPattern(shortHost), QStringLiteral("<host>"));
  }
  return result;
}

namespace {

// Stands for a masked name while a line is read: no other rule matches it,
// and the log ring leaves no such character in a line.
constexpr QChar kHeld(logname::detail::kFirst);

// What a marked name becomes.
QString placeholder(logname::Kind kind, const QString& name) {
  switch (kind) {
  case logname::Kind::Project:
    return QStringLiteral("<project>");
  case logname::Kind::Component:
    return QStringLiteral("<component>");
  case logname::Kind::Text:
    return QStringLiteral("<redacted>");
  case logname::Kind::Design:
    // Its tab's name: what follows a full stop is the user's as well.
    return name.endsWith(QLatin1String(".mitcad"), Qt::CaseInsensitive) ? QStringLiteral("<file>.mitcad")
                                                                        : QStringLiteral("<file>");
  case logname::Kind::File:
    break;
  }
  const bool path = name.contains(QLatin1Char('/')) || name.contains(QLatin1Char('\\'));
  const QRegularExpressionMatch extension = kExtension.match(baseName(name));
  return (path ? QStringLiteral("<path>/<file>") : QStringLiteral("<file>")) +
         (extension.hasMatch() && extension.capturedStart() > 0 ? extension.captured() : QString());
}

// A name that is also an ordinary word of the log, or too short to look
// for: masked in running text it would take the log's own words away and
// say nothing about the user.
bool ordinaryWord(const QString& name) {
  static const QRegularExpression ordinary(
      QStringLiteral(
          R"(\A(?:.|\d{1,4}|(?:the |new |my )?(?:active|angle|annotations?|application|assembly|axis|bodies|body|box|)"
          R"(browser|button|card|circle|close[ds]?|cloud|colou?r|command|components?|copy|created?|cube|cut|cylinder|)"
          R"(default|delete[ds]?|designs?|dialog|dimension|document|done|drawings?|edges?|edit|editor|empty|error|)"
          R"(export(?:ed)?|extrude|faces?|features?|field|files?|fillet|folders?|form|frame|git|graphics|groups?|hidden|)"
          R"(hole|import(?:ed)?|insert(?:ed)?|item|joints?|library|line|link(?:ed)?|list|local|log|main|material|menu|)"
          R"(mesh|mitcad|mm|model|move[ds]?|names?|new|none|notes?|off|ok|on|open(?:ed|s)?|options?|origin|page|panels?|)"
          R"(parameters?|parts?|paste[ds]?|path|picked?|picks?|place[ds]?|plane|plate|point|preferences|preview|print|)"
          R"(profiles?|projects?|properties|ready|recent|render|report|root|row|save[ds]?|scale|search|section|select(?:ed)?|)"
          R"(settings|shapes?|sheet|show[ns]?|size|sketch(?:es)?|solid|start(?:ed)?|state|step|sync|tabs?|test|text|)"
          R"(thread|timeline|tools?|undo|unnamed|untitled|update[ds]?|user|value|version|view|warning|web|window|worker)"
          R"()[ _-]?\d{0,4})\z)"),
      QRegularExpression::CaseInsensitiveOption);
  return ordinary.match(name).hasMatch();
}

// The patterns' alternatives as one expression, the longest first; an empty
// one for none.
QRegularExpression anyOf(QStringList patterns, const QString& around,
                         QRegularExpression::PatternOptions options = QRegularExpression::NoPatternOption) {
  patterns.removeDuplicates();
  if (patterns.isEmpty()) {
    return QRegularExpression();
  }
  std::sort(patterns.begin(), patterns.end(),
            [](const QString& a, const QString& b) { return a.size() != b.size() ? a.size() > b.size() : a < b; });
  return QRegularExpression(QString(around).replace(QLatin1Char('@'), patterns.join(QLatin1Char('|'))),
                            options | QRegularExpression::UseUnicodePropertiesOption);
}

// A whole word, never inside a placeholder such as <path> or <file>; the
// same between quotes.
const QString kWholeWord = QStringLiteral(R"((?<![\w.<-])(?:@)(?![\w>-]))");
const QString kInQuotes = QStringLiteral("(?<=['\"\u2018\u201c])(?:@)(?=['\"\u2019\u201d])");

void replaceNames(QString& text, const QRegularExpression& names, const QString& with) {
  if (!names.pattern().isEmpty()) {
    text.replace(names, with);
  }
}

} // namespace

KnownNames rememberedNames() {
  return KnownNames{logname::rememberedNames(logname::Kind::File), logname::rememberedNames(logname::Kind::Design),
                    logname::rememberedNames(logname::Kind::Project),
                    logname::rememberedNames(logname::Kind::Component)};
}

LogMasker::LogMasker(KnownNames known, const std::vector<mcp::LogLine>& lines) {
  QString all;
  for (const mcp::LogLine& line : lines) {
    all += line.text + QLatin1Char('\n');
  }
  // A design is also named by its file's name.
  known.files << known.designs;
  // Only the names the lines hold, as a run can know thousands: those whose
  // first word is one of the lines' words are looked for.
  const auto wordFrom = [](const QString& in, qsizetype at) {
    qsizetype end = at;
    while (end < in.size() && (in.at(end).isLetterOrNumber() || in.at(end) == QLatin1Char('_'))) {
      ++end;
    }
    return in.mid(at, end - at).toCaseFolded();
  };
  QSet<QString> lineWords;
  for (qsizetype at = 0; at < all.size();) {
    const QString word = wordFrom(all, at);
    if (word.isEmpty()) {
      ++at;
      continue;
    }
    lineWords.insert(word);
    at += word.size();
  }
  const auto isHeld = [&all, &wordFrom, &lineWords](const QString& name, Qt::CaseSensitivity cs) {
    const QString word = wordFrom(name, 0);
    return !name.isEmpty() && (word.isEmpty() || lineWords.contains(word)) && all.contains(name, cs);
  };
  const auto held = [&isHeld](const QStringList& names, Qt::CaseSensitivity cs = Qt::CaseSensitive) {
    QStringList found;
    const QSet<QString> once(names.cbegin(), names.cend());
    for (const QString& given : once) {
      const QString name = given.trimmed();
      if (isHeld(name, cs)) {
        found << name;
      }
    }
    return found;
  };
  QStringList fileNames;
  for (const QString& path : std::as_const(known.files)) {
    fileNames << baseName(path);
  }
  fileNames.removeDuplicates();
  QStringList filePatterns;
  for (const QString& file : std::as_const(fileNames)) {
    const QRegularExpressionMatch extension = kExtension.match(file);
    if (!extension.hasMatch() || extension.capturedStart() <= 0) {
      continue;
    }
    const QString stem = file.left(extension.capturedStart());
    if (isHeld(file, Qt::CaseSensitive)) {
      filePatterns << QRegularExpression::escape(stem) +
                          QStringLiteral("(?=%1(?![\\w-]))").arg(QRegularExpression::escape(extension.captured()));
    }
    // A design's tab, card and messages name it without its extension.
    if (extension.captured(1).compare(QLatin1String("mitcad"), Qt::CaseInsensitive) == 0) {
      known.designs << stem;
    }
  }
  m_files = anyOf(filePatterns, QStringLiteral(R"((?<![\w.-])(?:@))"));
  const auto split = [&held](const QStringList& names, QRegularExpression& words, QRegularExpression& quoted) {
    QStringList unusual;
    QStringList every;
    for (const QString& name : held(names)) {
      const QString pattern = QRegularExpression::escape(name);
      every << pattern;
      if (!ordinaryWord(name)) {
        unusual << pattern;
      }
    }
    words = anyOf(unusual, kWholeWord);
    quoted = anyOf(every, kInQuotes);
  };
  split(known.designs, m_designs, m_quotedDesigns);
  split(known.components, m_components, m_quotedComponents);
  QStringList unusual;
  QStringList every;
  for (const QString& name : held(known.projects, Qt::CaseInsensitive)) {
    if (name.size() < 2) {
      continue;
    }
    const QString pattern = QRegularExpression::escape(name);
    every << pattern;
    if (!ordinaryWord(name)) {
      unusual << pattern;
    }
  }
  m_projects = anyOf(unusual, kWholeWord, QRegularExpression::CaseInsensitiveOption);
  m_projectsAfterLabel = anyOf(every, kWholeWord, QRegularExpression::CaseInsensitiveOption);
}

QString LogMasker::maskLine(const mcp::LogLine& line) const {
  // The marked names first, each held by one character until the end.
  QString text;
  QStringList placeholders;
  qsizetype last = 0;
  for (const logname::Span& name : line.names) {
    // The ring cut a long line: a name may reach past its end.
    if (name.from < last || name.from >= line.text.size()) {
      continue;
    }
    text += line.text.mid(last, name.from - last) + kHeld;
    placeholders << placeholder(name.kind, line.text.mid(name.from, name.length));
    last = std::min(name.from + name.length, line.text.size());
  }
  text += line.text.mid(last);

  // Unquoted log fields do not tell us where a path with spaces or
  // punctuation ends. Keep the words before it and an ending extension,
  // discarding the rest of the payload, including any later paths. A slash
  // between two marked names starts none.
  static const QRegularExpression pathStart(
      QStringLiteral(R"((?<![\w.~:/\\-])(?:[A-Za-z]:[\\/]|\\\\|//|file://|~/|/(?![\/\s\x{FDD0}])))"),
      QRegularExpression::CaseInsensitiveOption);
  const QRegularExpressionMatch path = pathStart.match(text);
  QString rest;
  if (path.hasMatch()) {
    qsizetype from = path.capturedStart();
    QString tail = text.mid(from).trimmed();
    const QChar quote = from > 0 ? text.at(from - 1) : QChar();
    if (quote == QLatin1Char('"') || quote == QLatin1Char('\'')) {
      --from;
      if (tail.endsWith(quote)) {
        tail.chop(1);
      }
    }
    text.truncate(from);
    rest = QStringLiteral("<path>");
    const QRegularExpressionMatch extension = kExtension.match(tail);
    if (extension.hasMatch()) {
      rest += QStringLiteral("/<file>.") + extension.captured(1);
    }
  }

  // The known names without a mark.
  replaceNames(text, m_files, QStringLiteral("<file>"));
  replaceNames(text, m_quotedDesigns, QStringLiteral("<file>"));
  replaceNames(text, m_designs, QStringLiteral("<file>"));
  replaceNames(text, m_quotedComponents, QStringLiteral("<component>"));
  replaceNames(text, m_components, QStringLiteral("<component>"));
  // A project's also after the line's label when it shares a word with the
  // log's (the label stays readable).
  const qsizetype label = text.indexOf(QLatin1String(": "));
  const qsizetype payload = label < 0 ? 0 : label + 2;
  QString words = text.mid(payload);
  replaceNames(words, m_projectsAfterLabel, QStringLiteral("<project>"));
  text = text.left(payload) + words;
  replaceNames(text, m_projects, QStringLiteral("<project>"));

  // The marked names' placeholders; those after a path went with it.
  QString masked;
  qsizetype next = 0;
  for (const QChar c : std::as_const(text)) {
    if (c != kHeld) {
      masked += c;
    } else if (next < placeholders.size()) {
      masked += placeholders.at(next++);
    }
  }
  return masked + rest;
}

QString maskedLog(const std::vector<mcp::LogLine>& lines, const KnownNames& known, const MaskContext& context) {
  const LogMasker masker(known, lines);
  QStringList texts;
  for (const mcp::LogLine& line : lines) {
    mcp::LogLine masked = line;
    masked.text = masker.maskLine(line);
    texts << mcp::formatLogLine(masked);
  }
  return mask(texts.join(QLatin1Char('\n')), context);
}

// ---------------------------------------------------------------------------
// Crash reports

CrashReport parseCrashReport(const QByteArray& text) {
  CrashReport report;
  const QStringList lines = QString::fromUtf8(text).split(QLatin1Char('\n'));
  // "MitCad crash report", or "Mitcad crash report" as releases before
  // mitcad#1043 wrote it: an earlier run's report is still read.
  if (lines.isEmpty() || (!lines.first().startsWith(QStringLiteral("MitCad crash report")) &&
                          !lines.first().startsWith(QStringLiteral("Mitcad crash report")))) {
    return report;
  }
  enum class Part { Header, Stack, Actions } part = Part::Header;
  bool ended = false;
  for (qsizetype i = 1; i < lines.size(); ++i) {
    const QString line = lines[i];
    if (line == QStringLiteral("stack:")) {
      part = Part::Stack;
      continue;
    }
    if (line == QStringLiteral("actions:")) {
      part = Part::Actions;
      continue;
    }
    if (line == QStringLiteral("end")) {
      ended = true;
      break;
    }
    if (part == Part::Stack) {
      if (!line.trimmed().isEmpty()) {
        report.stack << line.trimmed();
      }
      continue;
    }
    if (part == Part::Actions) {
      if (!line.isEmpty()) {
        report.actions << line;
      }
      continue;
    }
    const qsizetype colon = line.indexOf(QStringLiteral(": "));
    const QString key = colon < 0 ? line.chopped(line.endsWith(QLatin1Char(':')) ? 1 : 0) : line.left(colon);
    const QString value = colon < 0 ? QString() : line.mid(colon + 2);
    if (key == QStringLiteral("process")) {
      report.process = value;
    } else if (key == QStringLiteral("version")) {
      report.version = value;
    } else if (key == QStringLiteral("platform")) {
      report.platform = value;
    } else if (key == QStringLiteral("pid")) {
      report.pid = value.toLongLong();
    } else if (key == QStringLiteral("parent")) {
      report.parent = value.toLongLong();
    } else if (key == QStringLiteral("time")) {
      report.time = value.toLongLong();
    } else if (key == QStringLiteral("signal")) {
      report.signal = value;
    } else if (key == QStringLiteral("address")) {
      report.address = value;
    } else if (key == QStringLiteral("sent-by")) {
      report.sentFromOutside = value == QStringLiteral("another process");
    } else if (key == QStringLiteral("message")) {
      report.message = value;
    } else if (key == QStringLiteral("display")) {
      report.display = value;
    } else if (key == QStringLiteral("browser")) {
      report.browser = value;
    }
  }
  // A report the handler could not finish still says what crashed.
  Q_UNUSED(ended);
  report.valid = !report.signal.isEmpty() && !report.process.isEmpty();
  return report;
}

QStringList crashWhatHappened(const CrashReport& crash, const QString& process, int earlier) {
  QStringList what;
  if (crash.sentFromOutside) {
    what << QStringLiteral("MitCad %1 (%2, %3) was ended by another program while it was working (%4). "
                           "The stack shows what it was doing.")
                .arg(crash.version, process, crash.platform, crash.signal);
  } else {
    what << QStringLiteral("MitCad %1 (%2, %3) crashed: %4 at address %5.")
                .arg(crash.version, process, crash.platform, crash.signal, crash.address);
  }
  what << QStringLiteral("Time: %1").arg(QDateTime::fromSecsSinceEpoch(crash.time).toUTC().toString(Qt::ISODate));
  if (!crash.message.isEmpty()) {
    what << crash.message;
  }
  if (earlier > 0) {
    what << QStringLiteral("(%1 earlier crash(es) not reported)").arg(earlier);
  }
  return what;
}

Frame parseFrame(const QString& line) {
  Frame frame;
  static const QRegularExpression glibc(QStringLiteral(R"(^(.*)\(([^()]*)\)\s*\[(0x[0-9a-fA-F]+)\]$)"));
  static const QRegularExpression inner(QStringLiteral(R"(^([^+]*)\+(0x[0-9a-fA-F]+)$)"));
  static const QRegularExpression mac(
      QStringLiteral(R"(^\s*\d+\s+(\S+)\s+(0x[0-9a-fA-F]+)\s+(.+?)\s+\+\s+(\d+)$)"));
  static const QRegularExpression windows(QStringLiteral(R"(^(.*?)(?:!(.*))?\+(0x[0-9a-fA-F]+)$)"));
  if (const QRegularExpressionMatch match = glibc.match(line); match.hasMatch()) {
    frame.module = baseName(match.captured(1));
    const QRegularExpressionMatch symbol = inner.match(match.captured(2));
    if (symbol.hasMatch()) {
      frame.symbol = demangled(symbol.captured(1).trimmed());
      frame.offset = symbol.captured(2);
    } else {
      frame.symbol = demangled(match.captured(2).trimmed());
    }
    return frame;
  }
  if (const QRegularExpressionMatch match = mac.match(line); match.hasMatch()) {
    frame.module = match.captured(1);
    const QString symbol = match.captured(3);
    if (!symbol.startsWith(QStringLiteral("0x"))) {
      frame.symbol = demangled(symbol);
    }
    frame.offset = QStringLiteral("0x") + QString::number(match.captured(4).toULongLong(), 16);
    return frame;
  }
  if (const QRegularExpressionMatch match = windows.match(line); match.hasMatch()) {
    frame.module = baseName(match.captured(1));
    frame.symbol = match.captured(2);
    frame.offset = match.captured(3);
    return frame;
  }
  frame.module = line.trimmed();
  return frame;
}

QString describeFrame(const Frame& frame) {
  QString text = frame.module;
  if (!frame.symbol.isEmpty()) {
    text += QStringLiteral(": ") + frame.symbol;
  }
  if (!frame.offset.isEmpty()) {
    text += QStringLiteral(" + ") + frame.offset;
  }
  return text;
}

QStringList normalizedFrames(const QStringList& stack, int count) {
  QList<Frame> frames;
  for (const QString& line : stack) {
    frames << parseFrame(line);
  }
  qsizetype start = 0;
  while (start < frames.size() && machinery(frames[start])) {
    ++start;
  }
  QStringList keys;
  for (qsizetype i = start; i < frames.size() && keys.size() < count; ++i) {
    const Frame& frame = frames[i];
    keys << frame.module + QLatin1Char('!') +
                (frame.symbol.isEmpty() ? QStringLiteral("+") + frame.offset : frame.symbol);
  }
  return keys;
}

QStringList trimmedStack(const QStringList& stack) {
  qsizetype start = 0;
  while (start < stack.size() && machinery(parseFrame(stack[start]))) {
    ++start;
  }
  return stack.mid(start);
}

QString crashKey(const QString& signal, const QStringList& stack) {
  return shortKey((QStringLiteral("crash\n") + signal + QLatin1Char('\n') +
                   normalizedFrames(stack).join(QLatin1Char('\n')))
                      .toUtf8());
}

QString errorKey(const QString& context, const QString& message) {
  MaskContext none;
  QString normalized = mask(message, none);
  static const QRegularExpression hex(QStringLiteral(R"(0x[0-9a-fA-F]+)"));
  // OCCT's signal handler prints the fault address in hex without "0x"
  // ("SIGSEGV 'segmentation violation' detected. Address 3ea000dc3da."),
  // and a raised signal's "address" is its sender's ids: never part of the
  // key. Other hex words with digits and letters (ids, hashes) neither.
  static const QRegularExpression address(QStringLiteral(R"(\baddress\s+(0x)?[0-9a-fA-F]+\b)"),
                                          QRegularExpression::CaseInsensitiveOption);
  static const QRegularExpression mixedHex(
      QStringLiteral(R"(\b(?=[0-9a-fA-F]*\d)(?=[0-9a-fA-F]*[a-fA-F])[0-9a-fA-F]{6,}\b)"));
  static const QRegularExpression numbers(QStringLiteral(R"(\d+(\.\d+)?)"));
  normalized.replace(address, QStringLiteral("address #"));
  normalized.replace(hex, QStringLiteral("0x#"));
  normalized.replace(mixedHex, QStringLiteral("#"));
  normalized.replace(numbers, QStringLiteral("#"));
  return shortKey((QStringLiteral("error\n") + context + QLatin1Char('\n') + normalized.simplified()).toUtf8());
}

bool isKernelCrashMessage(const QString& message) {
  static const QRegularExpression crash(
      QStringLiteral(R"(SIG(SEGV|BUS|ILL|FPE|SYS) '[^']*' detected|SIGFPE Arithmetic exception|)"
                     R"(ACCESS VIOLATION at address|ILLEGAL INSTRUCTION|INTEGER DIVISION BY ZERO|STACK OVERFLOW|)"
                     R"(PRIVILEGED INSTRUCTION|IN_PAGE ERROR)"));
  return crash.match(message).hasMatch();
}

// ---------------------------------------------------------------------------
// The report and its delivery

QString reportBody(const Report& report, const QString& version) {
  QStringList parts;
  for (const Section& section : report.sections) {
    const QString text = section.text.trimmed();
    if (!section.included || text.isEmpty()) {
      continue;
    }
    QString part = QStringLiteral("### ") + section.title + QStringLiteral("\n\n");
    if (section.code) {
      // A fence the text does not contain.
      const QString fence = text.contains(QStringLiteral("```")) ? QStringLiteral("~~~~") : QStringLiteral("```");
      part += fence + QLatin1Char('\n') + text + QLatin1Char('\n') + fence;
    } else {
      part += text;
    }
    parts << part;
  }
  if (!report.designZip.isEmpty()) {
    // Its name only: the zip is attached by the user, or e-mailed.
    parts << QStringLiteral("### Design\n\nA zip of the design was made for this report: `%1`. It is attached "
                            "below, or sent to %2.")
                 .arg(report.designZip, QLatin1String(kTestFileAddress));
  }
  QString footer = QStringLiteral("<sub>Sent from MitCad %1").arg(version);
  if (trialIdentity()) {
    // Which trial, also when the diagnostics are left out (mitcad#5973).
    footer += QStringLiteral(" (trial channel %1, commit %2)").arg(trialIdentity()->channel, trialIdentity()->commit);
  }
  if (!report.key.isEmpty()) {
    footer += QStringLiteral(" · duplicate key `mitcad-%1`").arg(report.key);
  }
  footer += QStringLiteral("</sub>");
  parts << footer;
  return parts.join(QStringLiteral("\n\n")) + QLatin1Char('\n');
}

QString designZipName(const QString& title, const QDateTime& time) {
  QString slug;
  bool dash = false;
  for (const QChar c : title) {
    if (c.unicode() < 128 && c.isLetterOrNumber()) {
      if (dash && !slug.isEmpty()) {
        slug += QLatin1Char('-');
      }
      slug += c;
      dash = false;
    } else {
      dash = true;
    }
  }
  if (slug.size() > 60) {
    slug.truncate(60);
    while (slug.endsWith(QLatin1Char('-'))) {
      slug.chop(1);
    }
  }
  if (slug.isEmpty()) {
    slug = QStringLiteral("feedback");
  }
  return slug + QLatin1Char('-') + time.toString(QStringLiteral("yyyyMMdd-HHmmss")) + QStringLiteral(".zip");
}

qint64 attachmentLimit() {
  bool ok = false;
  const qint64 set = qEnvironmentVariable("MITCAD_TEST_ATTACHMENT_LIMIT").toLongLong(&ok);
  return ok && set > 0 ? set : kAttachmentLimit;
}

QString designZipSizeText(qint64 bytes) {
  return QLocale().formattedDataSize(bytes, 1, QLocale::DataSizeSIFormat);
}

namespace {

QUrl formUrl(const QString& tracker, const QString& title, const QString& body) {
  if (tracker.contains(QStringLiteral("{title}")) || tracker.contains(QStringLiteral("{body}"))) {
    QString address = tracker;
    address.replace(QStringLiteral("{title}"), QString::fromLatin1(QUrl::toPercentEncoding(title)));
    address.replace(QStringLiteral("{body}"), QString::fromLatin1(QUrl::toPercentEncoding(body)));
    return QUrl(address, QUrl::StrictMode);
  }
  QUrl url(tracker.trimmed());
  QString path = url.path();
  while (path.endsWith(QLatin1Char('/'))) {
    path.chop(1);
  }
  if (!path.endsWith(QStringLiteral("/new"))) {
    path += QStringLiteral("/new");
  }
  url.setPath(path);
  // Encoded here: spaces as %20, '+' and '&' too, which some trackers read
  // otherwise.
  QString query = QStringLiteral("title=") + QString::fromLatin1(QUrl::toPercentEncoding(title)) +
                  QStringLiteral("&body=") + QString::fromLatin1(QUrl::toPercentEncoding(body));
  if (url.hasQuery()) {
    query = url.query(QUrl::FullyEncoded) + QLatin1Char('&') + query;
  }
  url.setQuery(query, QUrl::StrictMode);
  return url;
}

int encodedLength(const QUrl& url) { return static_cast<int>(url.toEncoded().size()); }

} // namespace

IssueLink issueLink(const QString& tracker, const QString& title, const QString& body, int maxLength) {
  IssueLink link;
  link.url = formUrl(tracker, title, body);
  if (encodedLength(link.url) <= maxLength) {
    return link;
  }
  link.shortened = true;
  link.clipboard = body;
  const QString note = QStringLiteral(
      "> **The whole report is on the clipboard:** it was too long for the link. Select this text and paste "
      "the report over it.\n\n");
  const QString cut = QStringLiteral("\n\n[… cut: the rest is on the clipboard]\n");
  // The longest beginning of the body, at a line's end, that fits.
  QStringList lines = body.split(QLatin1Char('\n'));
  qsizetype low = 0;
  qsizetype high = lines.size();
  while (low < high) {
    const qsizetype middle = (low + high + 1) / 2;
    const QString text = note + QStringList(lines.mid(0, middle)).join(QLatin1Char('\n')) + cut;
    if (encodedLength(formUrl(tracker, title, text)) <= maxLength) {
      low = middle;
    } else {
      high = middle - 1;
    }
  }
  link.url = formUrl(tracker, title, note + QStringList(lines.mid(0, low)).join(QLatin1Char('\n')) + cut);
  return link;
}

// ---------------------------------------------------------------------------
// MitCad Cloud (mitcad#1961)

QString visibilityGroup(const QString& sectionId) {
  if (sectionId == QLatin1String("diagnostics")) {
    return QStringLiteral("diagnostics");
  }
  if (sectionId == QLatin1String("log")) {
    return QStringLiteral("logs");
  }
  if (sectionId == QLatin1String("contact")) {
    return QStringLiteral("contact");
  }
  return QStringLiteral("text");
}

QString reportKind(const Report& report) {
  // Send Feedback's Tweak and Feature (mitcad#2563) are the service's wish.
  const QString kind = cloudKind(report.kind);
  if (kind == QLatin1String("bug") || kind == QLatin1String("wish") || kind == QLatin1String("other") ||
      kind == QLatin1String("question")) {
    return kind;
  }
  return report.key.isEmpty() ? QStringLiteral("other") : QStringLiteral("bug");
}

CloudParts cloudParts(const Report& report) {
  CloudParts parts;
  QStringList text;
  for (const Section& section : report.sections) {
    const QString body = section.text.trimmed();
    if (!section.included || body.isEmpty()) {
      continue;
    }
    const QString group = visibilityGroup(section.id);
    if (group == QLatin1String("diagnostics")) {
      parts.diagnostics = body;
    } else if (group == QLatin1String("logs")) {
      parts.log = body;
    } else if (group == QLatin1String("contact")) {
      parts.contact = body;
    } else {
      QString part = QStringLiteral("### ") + section.title + QStringLiteral("\n\n");
      if (section.code) {
        const QString fence = body.contains(QStringLiteral("```")) ? QStringLiteral("~~~~") : QStringLiteral("```");
        part += fence + QLatin1Char('\n') + body + QLatin1Char('\n') + fence;
      } else {
        part += body;
      }
      text << part;
    }
  }
  parts.text = text.join(QStringLiteral("\n\n"));
  return parts;
}

QString cloudPlatform() {
  const QString product = QSysInfo::productType();
  if (product == QLatin1String("windows") || product == QLatin1String("macos")) {
    return product;
  }
  if (product == QLatin1String("osx")) {
    return QStringLiteral("macos");
  }
  return QSysInfo::kernelType() == QLatin1String("linux") ? QStringLiteral("linux") : product;
}

QString cloudStatusText(const QString& status, const QString& fixedIn) {
  if (status == QLatin1String("new")) {
    return QCoreApplication::translate("MyReports", "New");
  }
  if (status == QLatin1String("needs_info")) {
    return QCoreApplication::translate("MyReports", "Needs info");
  }
  if (status == QLatin1String("confirmed")) {
    return QCoreApplication::translate("MyReports", "Confirmed");
  }
  if (status == QLatin1String("planned")) {
    return QCoreApplication::translate("MyReports", "Planned");
  }
  if (status == QLatin1String("in_progress")) {
    return QCoreApplication::translate("MyReports", "In progress");
  }
  if (status == QLatin1String("fixed")) {
    return fixedIn.isEmpty() ? QCoreApplication::translate("MyReports", "Fixed") : QCoreApplication::translate("MyReports", "Fixed in %1").arg(fixedIn);
  }
  if (status == QLatin1String("wont_do")) {
    return QCoreApplication::translate("MyReports", "Won't do");
  }
  if (status == QLatin1String("duplicate")) {
    return QCoreApplication::translate("MyReports", "Duplicate");
  }
  // A question closed with its answer (mitcad-cloud#86), like Fixed.
  if (status == QLatin1String("answered")) {
    return QCoreApplication::translate("MyReports", "Answered");
  }
  return status;
}

QString cloudVisibilityText(const QString& visibility, const QString& organisation) {
  if (visibility == QLatin1String("public")) {
    return QCoreApplication::translate("MyReports", "Public");
  }
  return organisation.isEmpty() ? QCoreApplication::translate("MyReports", "Private")
                                : QCoreApplication::translate("MyReports", "Private to %1").arg(organisation);
}

QString cloudNoticeText(const QString& kind, const QString& title, const QString& detail) {
  if (kind == QLatin1String("feedback.reply")) {
    QString start = detail.simplified();
    if (start.size() > 120) {
      start = start.left(119) + QStringLiteral("…");
    }
    return start.isEmpty() ? QCoreApplication::translate("MyReports", "MitCad's team replied to “%1”.").arg(title)
                           : QCoreApplication::translate("MyReports", "MitCad's team replied to “%1”: %2")
                                 .arg(title, start);
  }
  if (kind == QLatin1String("feedback.status")) {
    return QCoreApplication::translate("MyReports", "“%1” is now %2.").arg(title, cloudStatusText(detail, QString()));
  }
  if (kind == QLatin1String("feedback.merged")) {
    return QCoreApplication::translate("MyReports", "“%1” was joined to another issue.").arg(title);
  }
  return title;
}

QString feedbackTitle(const QString& kind, const QString& summary) {
  if (kind == QLatin1String("bug")) {
    return QStringLiteral("Bug: ") + summary;
  }
  if (kind == QLatin1String("tweak")) {
    return QStringLiteral("Tweak: ") + summary;
  }
  if (kind == QLatin1String("feature")) {
    return QStringLiteral("Feature: ") + summary;
  }
  if (kind == QLatin1String("question")) {
    return QStringLiteral("Question: ") + summary;
  }
  return summary;
}

QString cloudKind(const QString& kind) {
  if (kind == QLatin1String("tweak") || kind == QLatin1String("feature")) {
    return QStringLiteral("wish");
  }
  return kind;
}

QString windowDiagnosticsLine(const QString& layout, int width, int height, double devicePixelRatio) {
  // Three decimals at most, trailing zeros dropped: 1.35, 1.5, 2, 1.333.
  QString ratio = QString::number(devicePixelRatio, 'f', 3);
  while (ratio.endsWith(QLatin1Char('0'))) {
    ratio.chop(1);
  }
  if (ratio.endsWith(QLatin1Char('.'))) {
    ratio.chop(1);
  }
  return QStringLiteral("Window: %1 layout, %2 x %3, device pixel ratio %4")
      .arg(layout)
      .arg(width)
      .arg(height)
      .arg(ratio);
}

QString displayPlatformDiagnosticsLine(const QString& current, bool crash, const QString& recorded) {
  if (crash && !recorded.isEmpty()) {
    return QStringLiteral("Display platform: %1").arg(recorded);
  }
  if (current.isEmpty()) {
    return QString();
  }
  if (crash) {
    return QStringLiteral("Display platform: not recorded by the run that crashed; this run: %1").arg(current);
  }
  return QStringLiteral("Display platform: %1").arg(current);
}

namespace {

// A design's report says it went wrong: it stopped early, or its verdict
// is an error.
bool designHadErrors(const QJsonObject& design) {
  if (design.value(QStringLiteral("stopped")).isObject()) {
    return true;
  }
  return design.value(QStringLiteral("verdict")).toObject().value(QStringLiteral("status")).toString() ==
         QLatin1String("error");
}

} // namespace

bool importHadErrors(const QJsonObject& result) {
  if (designHadErrors(result)) {
    return true;
  }
  const QJsonArray notices = result.value(QStringLiteral("notices")).toArray();
  for (const QJsonValue& notice : notices) {
    if (notice.toObject().value(QStringLiteral("level")).toString() == QLatin1String("error")) {
      return true;
    }
  }
  // An .f3d file's designs, or every other import's report itself.
  const QJsonObject report = result.value(QStringLiteral("report")).toObject();
  if (designHadErrors(report)) {
    return true;
  }
  const QJsonArray designs = report.value(QStringLiteral("designs")).toArray();
  return std::any_of(designs.begin(), designs.end(),
                     [](const QJsonValue& design) { return designHadErrors(design.toObject()); });
}

void setImportedFiles(ImportedFile& imported, const QJsonObject& result) {
  imported.files.clear();
  imported.missing = 0;
  const QJsonArray files =
      result.value(QStringLiteral("report")).toObject().value(QStringLiteral("files")).toArray();
  for (const QJsonValue& value : files) {
    // Other imports' reports list their files otherwise (names alone).
    const QJsonObject file = value.toObject();
    if (!file.contains(QStringLiteral("path"))) {
      continue;
    }
    const QString path = file.value(QStringLiteral("path")).toString();
    if (path.isEmpty()) {
      ++imported.missing;
    } else {
      imported.files.append(
          ImportedPart{QFileInfo(path).absoluteFilePath(), file.value(QStringLiteral("saved")).toString()});
    }
  }
}

ImportedFilesNow importedFilesNow(const ImportedFile& imported) {
  ImportedFilesNow now;
  now.leftOut = imported.missing;
  QSet<QString> seen;
  const auto count = [&](const QString& path) {
    const QString clean = QDir::cleanPath(path);
    if (seen.contains(clean)) {
      return;
    }
    seen.insert(clean);
    const QFileInfo info(clean);
    if (info.isFile()) {
      ++now.files;
      now.bytes += info.size();
    } else {
      ++now.leftOut;
    }
  };
  count(imported.path);
  for (const ImportedPart& part : imported.files) {
    count(part.path);
  }
  return now;
}

QString importedFilesText(const ImportedFilesNow& now) {
  QStringList parts{QCoreApplication::translate("ImportedFiles", "%n files", nullptr, now.files),
                    designZipSizeText(now.bytes)};
  if (now.leftOut > 0) {
    parts << QCoreApplication::translate("ImportedFiles", "%n missing", nullptr, now.leftOut);
  }
  return parts.join(QStringLiteral(", "));
}

QString importedFileZipName(const QString& path) {
  return QStringLiteral("mitcad-report/imported/") + QFileInfo(path).fileName();
}

// ---------------------------------------------------------------------------
// A crash inside the web browser component's runtime (mitcad#5139)

bool crashInBrowserRuntime(const QStringList& stack) {
  for (const QString& line : stack) {
    // macOS names the framework with spaces, which its frame's form does
    // not take as a module's name.
    if (line.contains(QLatin1String("Chromium Embedded Framework"))) {
      return true;
    }
    const QString module = parseFrame(line).module.toLower();
    if (module.startsWith(QLatin1String("libcef.")) || module == QLatin1String("libcef")) {
      return true;
    }
  }
  return false;
}

namespace {

constexpr int kBrowserLogLineLength = 200;

// A line of CEF's log for the report: Chromium's prefix
// ("[pid:tid:MMDD/HHMMSS.mmm:LEVEL:file.cc(123)] ") left out but its level
// kept, on one line, cut.
QString browserLogLine(const QString& line) {
  static const QRegularExpression prefix(
      QStringLiteral(R"(^\[[0-9]+:[0-9]+:[0-9/.]+:([A-Z_]+):([^\]]*)\]\s*)"));
  QString text = line.simplified();
  if (const QRegularExpressionMatch match = prefix.match(text); match.hasMatch()) {
    text = QStringLiteral("%1 %2: %3").arg(match.captured(1), match.captured(2), text.mid(match.capturedLength()));
  }
  if (text.size() > kBrowserLogLineLength) {
    text = text.left(kBrowserLogLineLength - 1) + QStringLiteral("…");
  }
  return text;
}

bool fatalBrowserLogLine(const QString& line) {
  return line.contains(QLatin1String(":FATAL:")) || line.contains(QLatin1String("Check failed"));
}

} // namespace

QStringList browserLogTail(const QByteArray& tail, int count) {
  QStringList lines;
  for (const QString& line : QString::fromUtf8(tail).split(QLatin1Char('\n'))) {
    if (!line.trimmed().isEmpty()) {
      lines << line;
    }
  }
  const qsizetype first = std::max<qsizetype>(0, lines.size() - std::max(0, count));
  QStringList kept;
  for (qsizetype i = first - 1; i >= 0; --i) {
    if (fatalBrowserLogLine(lines[i])) {
      kept << browserLogLine(lines[i]);
      break;
    }
  }
  for (qsizetype i = first; i < lines.size(); ++i) {
    kept << browserLogLine(lines[i]);
  }
  return kept;
}

QStringList crashBrowserDiagnostics(const CrashReport& crash, const QByteArray& logTail, qint64 logChanged) {
  QStringList lines;
  if (!crash.browser.isEmpty()) {
    lines << QStringLiteral("Web browser at the crash: %1").arg(crash.browser);
  }
  if (!crashInBrowserRuntime(crash.stack)) {
    return lines;
  }
  if (logChanged <= 0) {
    lines << QStringLiteral("Web browser's log at the crash: none");
  } else if (crash.time > 0 && logChanged > crash.time + 60) {
    lines << QStringLiteral("Web browser's log at the crash: changed by a later run");
  } else {
    const QStringList tail = browserLogTail(logTail);
    if (tail.isEmpty()) {
      lines << QStringLiteral("Web browser's log at the crash: empty");
    } else {
      lines << QStringLiteral("Web browser's log at the crash (its last lines):");
      for (const QString& line : tail) {
        lines << QStringLiteral("  ") + line;
      }
    }
  }
  return lines;
}

} // namespace mitcad::report
