// Runs against the real sibling engine. Usage: GraphTypeSmoke [screenshot.png].
#include "canvas.h"
#include "studio.h"
#include "theme.h"

#include <QFile>
#include <QKeyEvent>
#include <QTemporaryDir>
#include <QPlainTextEdit>
#include <QPushButton>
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
    Studio studio;
    studio.setAttribute(Qt::WA_DontShowOnScreen);
    studio.show();
    auto *editor = studio.findChild<QPlainTextEdit *>();
    auto *canvas = studio.findChild<Canvas *>();
    auto *objects = studio.findChild<QTreeWidget *>();
    auto click = [&](const QString &text) {
        for (auto *button : studio.findChildren<QPushButton *>()) {
            if (button->text() == text) {
                check(button->isEnabled(), "Button unavailable");
                button->click();
                return;
            }
        }
        qFatal("Missing button");
    };
    QApplication::processEvents();
    check(canvas->isEnabled() && editor->toPlainText().isEmpty(), "Expected a blank document");
    auto place = [&](QPointF page) {
        const auto position = canvas->toWidget(page);
        mouse(canvas, QEvent::MouseButtonPress, position);
        mouse(canvas, QEvent::MouseButtonRelease, position);
    };
    const QPointF a(250, 320), b(650, 320), m(450, 320);
    click("点");
    place(a);
    place(b);
    click("线段");
    place(a);
    place(b);
    click("中点");
    place(a);
    place(b);
    click("圆");
    place(m);
    place(a);
    check(objects->topLevelItemCount() == 5 && editor->toPlainText().contains("circle(M, A)"),
          "Cannot construct a circle from a derived center");
    click("适配画布");
    for (int i = 0; i < 6; ++i)
        click("撤销");
    check(!studio.isWindowModified() && editor->toPlainText().isEmpty(), "Undo to blank failed");
    click("新建");

    editor->setFocus();
    const QString valid = "# 中线与圆\nP = (0, 0)\nQ = (4, 0)\nR = (1, 3)\nM = midpoint(P, Q)\n\n"
                          "t = triangle(P, Q, R)\ns = segment(R, M)\n"
                          "inner = incircle(P, Q, R)\nouter = circumcircle(P, Q, R)";
    editor->setPlainText(valid);
    check(!canvas->isEnabled(), "Unapplied edits must lock the canvas");
    ctrlEnter(editor);
    check(canvas->isEnabled() && objects->topLevelItemCount() == 8, "Ctrl+Enter did not apply");
    if (app.arguments().size() == 2)
        check(studio.grab().save(app.arguments().at(1)), "Cannot save preview");
    const auto before = canvas->grab().toImage();
    editor->appendPlainText("X = (1,");
    const auto invalid = editor->toPlainText();
    ctrlEnter(editor);
    check(!canvas->isEnabled() && editor->toPlainText() == invalid && canvas->grab().toImage() == before,
          "Invalid source lost the draft or previous figure");
    click("还原源码");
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
    click("撤销");
    check(editor->toPlainText() == valid, "One undo did not revert the whole drag");
    click("重做");
    check(editor->toPlainText() == moved, "Redo failed");
    QTemporaryDir folder;
    check(folder.isValid(), "Missing temporary directory");
    const auto file = folder.filePath("图稿.json");
    const auto svg = folder.filePath("中线.svg");
    check(studio.saveFile(file) && !studio.isWindowModified(), "Native save failed");
    check(!studio.exportFile(file), "Export must protect the native document");
    check(studio.exportFile(svg), "SVG export failed");
    auto read = [](const QString &path) {
        QFile input(path);
        check(input.open(QIODevice::ReadOnly), "Cannot open saved file");
        return input.readAll();
    };
    const auto exported = read(svg);
    check(exported.startsWith("<svg ") && exported.contains("<path "), "Missing vector labels");
    click("新建");
    check(studio.openFile(file) && editor->toPlainText() == moved, "Reopening lost source");
    check(studio.exportFile(svg) && read(svg) == exported, "Reopening changed the SVG");
    check(!studio.openFile(svg) && editor->toPlainText() == moved, "Invalid input replaced the drawing");
    editor->appendPlainText("X=invalid");
    check(!studio.saveFile(file) && editor->toPlainText().endsWith("X=invalid"), "Invalid draft was lost");
    click("还原源码");
    check(studio.openFile(file) && editor->toPlainText() == moved, "Invalid draft overwrote the file");
    qInfo("GraphType UI smoke passed");
}
