#include "test_helpers.h"

#include <QMenu>
#include <QSignalSpy>
#include <QTest>
#include <QToolButton>

void checkConstructionTools() {
    using Tool = Canvas::Tool;
    Session engine;
    Canvas canvas(nullptr);
    canvas.setAttribute(Qt::WA_DontShowOnScreen);
    canvas.resize(950, 680);
    canvas.show();
    const auto initial = request(engine, {{"op", "new"}, {"source",
        "A=(0,0)\nB=(4,0)\nC=(0,3)\nP=(5,3)\ns=segment(A,B)\nl=line(A,C)\nc=circle(A,B)"}});
    check(canvas.display(initial), "Missing construction frame");
    const auto pts = points(initial);
    const auto a = location(canvas, pts["A"]);
    const auto b = location(canvas, pts["B"]);
    const auto c = location(canvas, pts["C"]);
    const auto p = location(canvas, pts["P"]);
    const auto edge = (a + b) / 2;
    const auto line = (a + c) / 2;
    const auto circle = a - (b - a);
    QSignalSpy added(&canvas, &Canvas::add);
    auto click = [&](QPoint at, Qt::KeyboardModifiers modifiers = {}) {
        QTest::mouseClick(&canvas, Qt::LeftButton, modifiers, at);
    };
    auto construct = [&](Tool tool, QList<QPoint> choices, const QString &expected,
                         Qt::KeyboardModifiers last = {}) {
        canvas.setTool(tool);
        const auto end = choices.takeLast();
        for (const auto choice : choices) {
            click(choice);
            check(added.isEmpty(), "Committed an incomplete construction");
        }
        click(end, last);
        if (added.size() != 1 || added.first()[1].toString() != expected)
            qFatal("Expected %s, got %s", qPrintable(expected),
                   added.isEmpty() ? "no construction" : qPrintable(added.first()[1].toString()));
        added.clear();
    };
    construct(Tool::Line, {b, c}, "line(B, C)");
    construct(Tool::Intersect, {line, circle}, "intersect(l, c, 2)", Qt::ShiftModifier);
    construct(Tool::Foot, {p, edge}, "foot(P, s)");
    construct(Tool::Parallel, {c, edge}, "parallel(C, s)");
    construct(Tool::Perpendicular, {b, line}, "perpendicular(B, l)");
    construct(Tool::Bisector, {b, a, c}, "bisector(B, A, C)");
    construct(Tool::LineBisector, {edge, line}, "linebisector(s, l)");
    construct(Tool::LineBisector, {edge, line}, "linebisector(s, l, 2)", Qt::ShiftModifier);
    construct(Tool::Tangent, {p, circle}, "tangent(P, c, 2)", Qt::ShiftModifier);
    construct(Tool::Angle, {b, a, c}, "angle(B, A, C)");
    construct(Tool::RightAngle, {c, a, b}, "rightangle(C, A, B)");
    construct(Tool::Ticks, {edge}, "ticks(s, 2)", Qt::ShiftModifier);
    construct(Tool::ParallelMark, {edge}, "parallelmark(s, 3)", Qt::ControlModifier);
    canvas.setTool(Tool::Foot);
    click(p);
    click(circle);
    check(added.isEmpty(), "Foot tool accepted a circle");
    canvas.setTool(Tool::Select);
    construct(Tool::Foot, {c, edge}, "foot(C, s)");

    canvas.setTool(Tool::Select);
    QSignalSpy selected(&canvas, &Canvas::selected);
    const auto fill = request(engine, {{"op", "style"}, {"name", "c"}, {"fill", "#f0f3fb"}});
    check(canvas.display(fill), "Cannot display a filled circle");
    click((a + b + c) / 3);
    const auto circleId = fill["itemUpdates"].toObject()["c"].toObject()["id"].toInteger();
    check(selected.size() == 1 && selected.first().first().toLongLong() == circleId,
          "Clicking the interior did not select the filled circle");
    click(edge);
    check(selected.last().first() != selected.first().first(), "Fill intercepted a segment selection");

    Studio studio;
    studio.setAttribute(Qt::WA_DontShowOnScreen);
    studio.show();
    waitIdle(studio);
    for (const auto *group : {"constructions", "marks"}) {
        auto *button = studio.findChild<QToolButton *>(group);
        check(button && button->defaultAction()->menu(), "Missing drawing tool menu");
        for (auto *command : button->defaultAction()->menu()->actions()) {
            check(command->isEnabled() && !command->icon().isNull(), "Unavailable drawing tool");
            command->trigger();
            check(command->isChecked() && button->isChecked(), "Tool menu lost its active selection");
        }
    }
}
