// Runs against the real sibling engine. Usage: GraphTypeSmoke [screenshot.png] [--language locale].
#include "canvas.h"
#include "studio.h"
#include "theme.h"
#include "translations.h"

#include <QFile>
#include <QKeyEvent>
#include <QLabel>
#include <QLocale>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QTemporaryDir>
#include <QTreeWidget>

namespace {
void check(bool passed, const char *message) {
    if (!passed)
        qFatal("%s", message);
}

void ctrlEnter(QPlainTextEdit *editor) {
    for (auto type : {QEvent::KeyPress, QEvent::KeyRelease}) {
        QKeyEvent event(type, Qt::Key_Return, Qt::ControlModifier);
        QApplication::sendEvent(editor, &event);
    }
    QApplication::processEvents();
}

void mouse(Canvas *canvas, QEvent::Type type, QPointF position) {
    auto button = type == QEvent::MouseMove ? Qt::NoButton : Qt::LeftButton;
    auto buttons = type == QEvent::MouseButtonRelease ? Qt::NoButton : Qt::LeftButton;
    QMouseEvent event(type, position, canvas->mapToGlobal(position), button, buttons, Qt::NoModifier);
    QApplication::sendEvent(canvas, &event);
}
}

int main(int argc, char **argv) {
    QApplication app(argc, argv);
    configureApplication(app);
    Translations translations(app);
    Studio studio;
    studio.setAttribute(Qt::WA_DontShowOnScreen);
    studio.show();
    auto *editor = studio.findChild<QPlainTextEdit *>();
    auto *canvas = studio.findChild<Canvas *>();
    auto *objects = studio.findChild<QTreeWidget *>();
    auto click = [&](const QString &id) {
        auto *button = studio.findChild<QPushButton *>(id);
        check(button && button->isEnabled(), "Button unavailable");
        button->click();
    };
    QApplication::processEvents();
    const bool chinese = QLocale().language() == QLocale::Chinese;
    auto *blank = studio.findChild<QPushButton *>("new");
    check(blank && blank->text() == (chinese ? "新建" : "New"), "Incorrect button language");
    check(canvas->isEnabled() && editor->toPlainText().isEmpty(), "Expected a blank document");
    auto place = [&](QPointF page) {
        const auto position = canvas->toWidget(page);
        mouse(canvas, QEvent::MouseButtonPress, position);
        mouse(canvas, QEvent::MouseButtonRelease, position);
    };
    const QPointF a(250, 320), b(650, 320), m(450, 320);
    click("point");
    place(a);
    place(b);
    click("segment");
    place(a);
    place(b);
    click("midpoint");
    place(a);
    place(b);
    click("circle");
    place(m);
    place(a);
    check(objects->topLevelItemCount() == 5 && editor->toPlainText().contains("circle(M, A)"),
          "Cannot construct a circle from a derived center");
    click("fit");
    for (int i = 0; i < 6; ++i)
        click("undo");
    check(!studio.isWindowModified() && editor->toPlainText().isEmpty(), "Undo to blank failed");
    click("new");

    editor->setFocus();
    const QString valid = "# Median and circles\nP = (0, 0)\nQ = (4, 0)\nR = (1, 3)\nM = midpoint(P, Q)\n\n"
                          "t = triangle(P, Q, R)\ns = segment(R, M)\n"
                          "inner = incircle(P, Q, R)\nouter = circumcircle(P, Q, R)";
    editor->setPlainText(valid);
    check(!canvas->isEnabled(), "Unapplied edits must lock the canvas");
    ctrlEnter(editor);
    check(canvas->isEnabled() && objects->topLevelItemCount() == 8, "Ctrl+Enter did not apply");
    if (app.arguments().size() > 1 && !app.arguments().at(1).startsWith("--"))
        check(studio.grab().save(app.arguments().at(1)), "Cannot save preview");
    const auto before = canvas->grab().toImage();
    editor->appendPlainText("X = (1,");
    const auto invalid = editor->toPlainText();
    ctrlEnter(editor);
    auto *notice = studio.findChild<QLabel *>("notice");
    const auto line = QString(chinese ? "第 %1 行" : "Line %1").arg(editor->blockCount());
    check(notice && notice->text().startsWith(line),
          "Engine diagnostics must use the desktop language");
    check(!canvas->isEnabled() && editor->toPlainText() == invalid && canvas->grab().toImage() == before,
          "Invalid source lost the draft or previous figure");
    click("restore");
    check(canvas->isEnabled() && editor->toPlainText() == valid, "Restore failed");

    Session reference;
    const auto scene = reference.request({{"op", "apply"}, {"source", valid}});
    const auto points = scene["points"].toArray();
    check(points.size() == 4 && !points.last().toObject()["free"].toBool(), "Expected a midpoint");
    const auto point = points.first().toObject();
    const auto start = canvas->toWidget(QPointF(point["px"].toDouble(), point["py"].toDouble()));
    mouse(canvas, QEvent::MouseButtonPress, start);
    mouse(canvas, QEvent::MouseMove, start + QPointF(36, -44));
    check(canvas->grab().toImage() != before, "Drag preview did not change the canvas");
    mouse(canvas, QEvent::MouseMove, start + QPointF(60, -54));
    const auto preview = canvas->grab().toImage();
    mouse(canvas, QEvent::MouseButtonRelease, start + QPointF(60, -54));
    check(canvas->grab().toImage() == preview, "Release changed the drag framing");
    const auto moved = editor->toPlainText();
    check(moved != valid, "Drag did not update source");
    click("undo");
    check(editor->toPlainText() == valid, "One undo did not revert the whole drag");
    click("redo");
    check(editor->toPlainText() == moved, "Redo failed");
    QTemporaryDir folder;
    check(folder.isValid(), "Missing temporary directory");
    const auto file = folder.filePath("图稿.json");
    const auto svg = folder.filePath("中线.svg");
    editor->appendPlainText("# 中线与圆");
    const auto saved = editor->toPlainText();
    check(studio.saveFile(file) && !studio.isWindowModified(), "Native save failed");
    check(!studio.exportFile(file), "Export must protect the native document");
    const auto expected = chinese ? "请选择其他文件，以免覆盖图稿。"
                                  : "Choose a different file to avoid overwriting the drawing.";
    check(notice && notice->text() == expected, "Incorrect error language");
    check(studio.exportFile(svg), "SVG export failed");
    auto read = [](const QString &path) {
        QFile input(path);
        check(input.open(QIODevice::ReadOnly), "Cannot open saved file");
        return input.readAll();
    };
    const auto exported = read(svg);
    check(exported.startsWith("<svg ") && exported.contains("<path "), "Missing vector labels");
    click("new");
    check(studio.openFile(file) && editor->toPlainText() == saved, "Reopening lost source");
    check(studio.exportFile(svg) && read(svg) == exported, "Reopening changed the SVG");
    check(!studio.openFile(svg) && editor->toPlainText() == saved, "Invalid input replaced the drawing");
    editor->appendPlainText("X=invalid");
    check(!studio.saveFile(file) && editor->toPlainText().endsWith("X=invalid"), "Invalid draft was lost");
    click("restore");
    check(studio.openFile(file) && editor->toPlainText() == saved, "Invalid draft overwrote the file");
    qInfo("GraphType UI smoke passed");
}
