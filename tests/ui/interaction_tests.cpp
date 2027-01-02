#include "test_helpers.h"

#include <QComboBox>
#include <QContextMenuEvent>
#include <QDialog>
#include <QBoxLayout>
#include <QLabel>
#include <QScrollArea>
#include <QScrollBar>
#include <QScreen>
#include <QFile>
#include <QFileDialog>
#include <QInputDialog>
#include <QJsonDocument>
#include <QLineEdit>
#include <QListWidget>
#include <QLocale>
#include <QMenu>
#include <QMessageBox>
#include <QPrinter>
#include <QPushButton>
#include <QTabWidget>
#include <QTemporaryDir>
#include <QTest>
#include <QTimer>
#include <QToolButton>
#include <QTreeWidget>
#include <QWheelEvent>

namespace {
void verifyShortcutGuide(Studio &studio, QDialog *guide) {
    QApplication::processEvents();
    auto *scroll = guide->findChild<QScrollArea *>("shortcutScroll");
    auto *close = guide->findChild<QPushButton *>("shortcutClose");
    auto *content = guide->findChild<QWidget *>("shortcutColumns");
    check(scroll && close && content && scroll->widget() == content, "Shortcut guide has no scrolling body or close footer");
    auto *columns = qobject_cast<QBoxLayout *>(content->layout());
    check(columns, "Shortcut guide columns do not use a responsive layout");
    const auto area = guide->screen()->availableGeometry();
    check(area.contains(guide->frameGeometry()) &&
          guide->maximumWidth() <= area.width() && guide->maximumHeight() <= area.height(),
          "Opening shortcuts extends beyond the available screen");

    // Every actual registered command binding (including alternate shortcuts,
    // grid and snap toggles) appears once; no empty decorative keycaps.
    QHash<QString, QStringList> displayed;
    for (auto *key : guide->findChildren<QLabel *>("keycap")) {
        check(!key->text().trimmed().isEmpty(), "Shortcut guide contains a fake empty binding");
        const auto id = key->property("shortcutAction").toString();
        if (!id.isEmpty()) {
            check(!displayed.contains(id), "Shortcut guide repeats a registered command");
            displayed.insert(id, key->text().split('\n'));
        }
    }
    int expected = 0;
    for (auto *command : studio.findChildren<QAction *>(QString(), Qt::FindDirectChildrenOnly)) {
        if (!command->isVisible() || command->shortcuts().isEmpty()) continue;
        ++expected;
        const auto id = command->objectName();
        check(!id.isEmpty() && displayed.contains(id), "Registered shortcut missing from guide");
        for (const auto &key : command->shortcuts())
            if (!key.isEmpty())
                check(displayed.value(id).contains(key.toString(QKeySequence::NativeText)),
                      "Shortcut alias missing from guide");
    }
    check(expected == displayed.size() && displayed.contains("gridVisible") && displayed.contains("snapEnabled"),
          "Shortcut guide does not match actual registered bindings");

    auto nonOverlapping = [&] {
        QApplication::processEvents();
        QList<QRect> boxes;
        for (const auto &role : {"shortcutHeading", "shortcutDescription", "keycap"}) {
            for (auto *label : content->findChildren<QLabel *>(role)) {
                const QRect box(label->mapTo(content, QPoint()), label->size());
                check(box.isValid() && content->rect().contains(box), "A shortcut row is clipped by its content layout");
                for (const auto &previous : boxes)
                    check(!box.intersects(previous), "Shortcut guide headings or rows overlap");
                boxes.append(box);
            }
        }
        check(boxes.size() > 40, "Shortcut guide lost its categorized rows");
        check(close->isVisible() && guide->rect().contains(QRect(close->mapTo(guide, QPoint()), close->size())),
              "Shortcut close footer is offscreen");
    };
    nonOverlapping();

    // Exercise the small-window path regardless of the test machine's screen.
    guide->resize(QSize(350, 270).boundedTo(guide->maximumSize()));
    QApplication::processEvents();
    check(columns->direction() == QBoxLayout::TopToBottom, "Narrow shortcut window did not switch to one column");
    nonOverlapping();
    check(scroll->verticalScrollBar()->maximum() > 0, "Small shortcut window cannot scroll to all rows");
    scroll->verticalScrollBar()->setValue(0);
    scroll->setFocus();
    QTest::keyClick(scroll, Qt::Key_PageDown);
    QApplication::processEvents();
    check(scroll->verticalScrollBar()->value() > 0, "Shortcut guide is not keyboard scrollable");

    if (guide->maximumWidth() >= 740) {
        guide->resize(QSize(780, 520).boundedTo(guide->maximumSize()));
        QApplication::processEvents();
        check(columns->direction() == QBoxLayout::LeftToRight, "Wide shortcut window did not restore its independent columns");
        nonOverlapping();
    }
    close->click();
}
}

void checkInteractions(Studio &studio, const QJsonObject &scene) {
    auto *canvas = studio.findChild<Canvas *>();
    auto *editor = studio.findChild<QPlainTextEdit *>();
    auto *objects = studio.findChild<QTreeWidget *>();
    auto *tabs = studio.findChild<QTabWidget *>();
    const auto handles = points(scene);
    const auto p = location(*canvas, handles["P"]);
    const auto q = location(*canvas, handles["Q"]);
    const auto original = editor->toPlainText();
    auto action = [&](const QString &name) {
        auto *command = studio.findChild<QAction *>(name);
        check(command, "Command not registered");
        return command;
    };
    auto *segment = studio.findChild<QToolButton *>("segment");
    check(segment->defaultAction() == action("segment") && segment->toolTip().contains("L"),
          "Tool must share its command and show its shortcut");
    canvas->setFocus();
    studio.activateWindow();
    waitFor([&] { return canvas->hasFocus(); }, "Canvas did not receive keyboard focus");
    QTest::keyClick(canvas, Qt::Key_L);
    check(segment->isChecked(), "L must select the segment tool on the canvas");
    mouse(canvas, QEvent::MouseButtonPress, p);
    mouse(canvas, QEvent::MouseButtonRelease, p);
    QTest::keyClick(canvas, Qt::Key_Escape);
    check(action("select")->isChecked() && editor->toPlainText() == original, "Escape must cancel construction");
    QTest::keyClick(canvas, Qt::Key_B, Qt::ControlModifier);
    check(!tabs->isVisible(), "Sidebar shortcut did not hide the panel");
    QTest::keyClick(canvas, Qt::Key_F4);
    check(tabs->isVisible() && tabs->currentIndex() == 1 && editor->textCursor().blockNumber() == 1,
          "F4 missed the selected point");
    editor->setFocus();
    QTest::keyClick(editor, Qt::Key_C);
    check(editor->toPlainText().contains("cP =") && action("select")->isChecked() && !action("rename")->isEnabled(),
          "Typing in Source must edit the draft and suspend object commands");
    QTest::keyClick(editor, Qt::Key_Z, Qt::ControlModifier);
    check(editor->toPlainText() == original && canvas->isEnabled(), "Text undo must restore the applied source");
    QTest::keySequence(editor, QKeySequence::Redo);
    check(editor->toPlainText().contains("cP ="), "Redo must recover the text undone at the draft boundary");
    const auto cursor = editor->cursorRect().center();
    QContextMenuEvent textMenu(QContextMenuEvent::Mouse, cursor, editor->viewport()->mapToGlobal(cursor));
    QApplication::sendEvent(editor->viewport(), &textMenu);
    auto *popup = qobject_cast<QMenu *>(QApplication::activePopupWidget());
    check(popup && popup->actions().contains(action("apply")) && popup->actions().contains(action("restore")),
          "Source menu must support applying and reverting the draft");
    popup->setActiveAction(action("restore"));
    QTest::keyClick(popup, Qt::Key_Return);
    check(editor->toPlainText() == original, "Source menu did not revert the draft");
    tabs->setCurrentIndex(0);
    canvas->setFocus();
    QApplication::processEvents();

    auto hover = [](QWidget *widget, QPoint position) {
        QMouseEvent move(QEvent::MouseMove, position, widget->mapToGlobal(position), Qt::NoButton,
                         Qt::NoButton, Qt::NoModifier);
        QApplication::sendEvent(widget, &move);
    };
    const auto image = canvas->grab().toImage();
    hover(canvas, q);
    const auto overPoint = canvas->grab().toImage();
    check(canvas->toolTip().contains("Q") && overPoint != image && objects->currentItem()->text(0) == "P",
          "Hover must preview a different point without selecting it");
    QEvent leave(QEvent::Leave);
    QApplication::sendEvent(canvas, &leave);
    check(canvas->toolTip().isEmpty() && canvas->grab().toImage() == image, "Hover survived pointer exit");
    auto *row = objectItem(objects, "Q");
    hover(objects->viewport(), objects->visualItemRect(row).center());
    check(canvas->grab().toImage() == overPoint, "List hover and canvas hover must agree");
    QApplication::sendEvent(objects->viewport(), &leave);

    auto menuAt = [&](QWidget *target, QPoint at) {
        QContextMenuEvent request(QContextMenuEvent::Mouse, at, target->mapToGlobal(at));
        QApplication::sendEvent(target, &request);
        auto *menu = qobject_cast<QMenu *>(QApplication::activePopupWidget());
        check(menu, "Expected a context menu");
        return menu;
    };
    auto *menu = menuAt(canvas, q);
    check(objects->currentItem()->text(0) == "Q" && menu->actions().contains(action("locate"))
              && menu->actions().contains(action("rename")) && menu->actions().contains(action("color"))
              && menu->actions().contains(action("addMeasurement")),
          "The context menu must target the object under the pointer");
    menu->setActiveAction(action("locate"));
    QTest::keyClick(menu, Qt::Key_Return);
    check(tabs->currentIndex() == 1 && editor->textCursor().blockNumber() == 2,
          "Context menu did not locate the right-clicked point");
    tabs->setCurrentIndex(0);
    QApplication::processEvents();
    menu = menuAt(objects->viewport(), objects->visualItemRect(objectItem(objects, "P")).center());
    check(objects->currentItem()->text(0) == "P" && menu->actions().contains(action("rename")),
          "List context menu targeted another object");
    menu->close();
    menu = menuAt(canvas, canvas->toWidget({40, 40}).toPoint());
    check(!objects->currentItem() && menu->actions().contains(action("circle")) && menu->actions().contains(action("fit")),
          "Blank canvas menu must offer tools and view commands");
    menu->close();
    action("shortcuts")->trigger();
    auto *guide = studio.findChild<QDialog *>("shortcutGuide");
    check(guide && guide->isVisible(), "Cannot open the shortcut guide");
    verifyShortcutGuide(studio, guide);
    tabs->setCurrentIndex(1);
    mouse(canvas, QEvent::MouseButtonPress, p);
    mouse(canvas, QEvent::MouseButtonRelease, p);
    waitIdle(studio);
    check(editor->toPlainText() == original && canvas->grab().toImage() == image,
          "Inspecting commands or hovering altered the drawing");
}

void checkWorkspace(Studio &studio) {
    auto *canvas = studio.findChild<Canvas *>();
    auto *editor = studio.findChild<QPlainTextEdit *>();
    auto action = [&](const QString &id) {
        auto *item = studio.findChild<QAction *>(id);
        check(item && item->isEnabled(), "Missing or disabled workspace command");
        return item;
    };
    auto choose = [&](const QString &dialog, const QString &id) {
        auto *picker = studio.findChild<QDialog *>(dialog);
        check(picker && picker->isVisible(), "Picker did not open");
        auto *search = picker->findChild<QLineEdit *>("search");
        auto *list = picker->findChild<QListWidget *>("results");
        search->setText(id);
        check(list->currentItem() && list->currentItem()->data(Qt::UserRole) == id,
              "Searching the picker did not select the intended action");
        QTest::keyClick(search, Qt::Key_Return);
        waitIdle(studio);
    };
    canvas->setFocus();
    studio.activateWindow();
    waitFor([&] { return canvas->hasFocus(); }, "Cannot focus canvas for palette");
    QTest::keyClick(canvas, Qt::Key_P, Qt::ControlModifier | Qt::ShiftModifier);
    choose("commandPalette", "examples");
    choose("exampleLibrary", "incline");
    check(editor->toPlainText().contains("formula(weight,") && !studio.isWindowModified()
              && !studio.findChild<QAction *>("undo")->isEnabled(), "Example did not start a fresh drawing");
    // Exercise every user-facing example entry, not merely the engine.
    action("examples")->trigger();
    auto *examplePicker = studio.findChild<QDialog *>("exampleLibrary");
    QStringList exampleIds;
    auto *exampleList = examplePicker->findChild<QListWidget *>("results");
    for(int i=0;i<exampleList->count();++i) exampleIds << exampleList->item(i)->data(Qt::UserRole).toString();
    examplePicker->reject();
    QCoreApplication::sendPostedEvents(nullptr,QEvent::DeferredDelete);
    for(const auto &id:exampleIds){
        QFile native(":/examples/"+id+".gtype");
        QFile text(":/examples/"+id+".txt");
        QString expected;
        if(native.exists()){
            check(native.open(QIODevice::ReadOnly),"Native example resource unreadable");
            expected=QJsonDocument::fromJson(native.readAll()).object().value("source").toString();
        }else{
            check(text.open(QIODevice::ReadOnly),"Text example resource unreadable");
            expected=QString::fromUtf8(text.readAll());
        }
        expected.replace("\r\n","\n");
        check(!expected.isEmpty(),"Example source empty");
        action("examples")->trigger();
        auto *picker=studio.findChild<QDialog *>("exampleLibrary");
        auto *list=picker->findChild<QListWidget *>("results");
        for(int i=0;i<list->count();++i) if(list->item(i)->data(Qt::UserRole).toString()==id){list->setCurrentRow(i);break;}
        check(list->currentItem()->data(Qt::UserRole).toString()==id,"Example ID missing");
        QTest::keyClick(picker->findChild<QLineEdit *>("search"),Qt::Key_Return);
        waitIdle(studio);
        if(editor->toPlainText().trimmed()!=expected.trimmed() || studio.isWindowModified()) qFatal("Example picker failed: %s",qPrintable(id));
        QCoreApplication::sendPostedEvents(nullptr,QEvent::DeferredDelete);
    }
    check(exampleIds.contains("paths") && exampleIds.contains("regions"),"New examples missing from picker");
    action("examples")->trigger();
    choose("exampleLibrary", "axes");
    check(editor->toPlainText().contains("axis(O, X") && editor->toPlainText().contains("legend(Y,")
              && canvas->isEnabled(), "The scientific chart did not open");
    check(action("print")->shortcut().matches(QKeySequence::Print) == QKeySequence::ExactMatch,
          "Missing platform print shortcut");
    QTemporaryDir output;
    QPrinter printer(QPrinter::HighResolution);
    printer.setOutputFormat(QPrinter::PdfFormat);
    printer.setOutputFileName(output.filePath("print.pdf"));
    printer.setPageOrientation(QPageLayout::Landscape);
    check(canvas->printPage(printer), "Could not render the chart to the print device");
    QFile printed(printer.outputFileName());
    check(printed.open(QIODevice::ReadOnly) && printed.read(5) == "%PDF-" && printed.size() > 2000,
          "The chart did not produce a printable page");

    editor->appendPlainText(R"(third = segment(A, D)
allSeries = legend(Y, constant, "I", rising, "II", third, "III"))");
    ctrlEnter(editor);
    waitIdle(studio);
    auto *objects = studio.findChild<QTreeWidget *>();
    const auto legends = objects->findItems("allSeries", Qt::MatchExactly | Qt::MatchRecursive);
    check(legends.size() == 1, "Could not add a three-series legend");
    objects->setCurrentItem(legends.first());
    auto *series = studio.findChild<QMenu *>("legendSeries");
    check(series && series->parentWidget()->isVisible(), "Missing legend series selector");
    series->popup(studio.mapToGlobal(QPoint(100, 100)));
    check(series->actions().size() == 3 && series->actions().last()->text() == "third",
          "The legend must expose every series in declaration order");
    series->setActiveAction(series->actions().last());
    QTest::keyClick(series, Qt::Key_Return);
    check(objects->currentItem() && objects->currentItem()->text(0) == "third",
          "The series selector did not navigate to the referenced object");
    action("undo")->trigger();
    waitIdle(studio);
    action("examples")->trigger();
    choose("exampleLibrary", "measurements");
    auto *first = objectItem(objects, "A");
    check(first && first->text(0) == "A", "Could not open the measurements example");
    objects->setCurrentItem(first);
    action("palette")->trigger();
    choose("commandPalette", "addMeasurement");
    check(editor->toPlainText().contains("m = measure(A)"), "The palette did not label the selected point");
    action("undo")->trigger();
    waitIdle(studio);
    checkMeasurements(studio);
    action("examples")->trigger();
    choose("exampleLibrary", "midline");
    const auto original = editor->toPlainText();
    check(original.contains("midline = segment(D, E)"), "Midline example not loaded");
    Session engine;
    const auto scene = request(engine, {{"op", "new"}, {"source", original}});
    const auto handles = points(scene);
    const QPointF pivot(320, 270);
    const auto cursor = canvas->toWidget(pivot);
    const auto corner = canvas->toWidget({});
    QWheelEvent wheel(cursor, canvas->mapToGlobal(cursor), {}, QPoint(0, 120), Qt::NoButton,
                      Qt::NoModifier, Qt::NoScrollPhase, false);
    QApplication::sendEvent(canvas, &wheel);
    check(QLineF(cursor, canvas->toWidget(pivot)).length() < 0.01 && corner != canvas->toWidget({}),
          "Wheel zoom did not keep the cursor's page coordinate");
    const QPointF pan(25, 33);
    QTest::keyPress(canvas, Qt::Key_Space);
    mouse(canvas, QEvent::MouseButtonPress, cursor);
    mouse(canvas, QEvent::MouseMove, cursor + pan);
    mouse(canvas, QEvent::MouseButtonRelease, cursor + pan);
    QTest::keyRelease(canvas, Qt::Key_Space);
    check(QLineF(cursor + pan, canvas->toWidget(pivot)).length() < 0.01, "Space drag did not pan");
    action("resetView")->trigger();
    check(canvas->toWidget({}) == corner && !studio.isWindowModified(), "Navigation changed the drawing");

    QPointF label;
    for (const auto entry : scene["upsert"].toArray()) {
        const auto part = entry.toObject();
        if (part["label"].toObject()["name"] == "D") {
            const auto box = part["bounds"].toArray();
            label = canvas->toWidget({(box[0].toDouble() + box[2].toDouble()) / 2,
                                      (box[1].toDouble() + box[3].toDouble()) / 2});
        }
    }
    check(!label.isNull(), "Missing midpoint label");
    auto tap = [&](QPointF at) {
        mouse(canvas, QEvent::MouseButtonPress, at);
        mouse(canvas, QEvent::MouseButtonRelease, at);
        waitIdle(studio);
    };
    tap(label);
    check(!studio.isWindowModified(), "Clicking a label committed a drag");
    mouse(canvas, QEvent::MouseButtonPress, label);
    mouse(canvas, QEvent::MouseMove, label + pan);
    mouse(canvas, QEvent::MouseButtonRelease, label + 2 * pan);
    waitIdle(studio);
    check(studio.isWindowModified() && editor->toPlainText() == original, "Label drag changed the construction");
    const auto at = (label + 2 * pan).toPoint();
    QContextMenuEvent context(QContextMenuEvent::Mouse, at, canvas->mapToGlobal(at));
    QApplication::sendEvent(canvas, &context);
    auto *menu = qobject_cast<QMenu *>(QApplication::activePopupWidget());
    check(menu && menu->actions().contains(action("resetLabel")), "No reset command on a moved label");
    menu->setActiveAction(action("resetLabel"));
    QTest::keyClick(menu, Qt::Key_Return);
    waitIdle(studio);
    check(!studio.isWindowModified(), "Resetting a label did not restore the automatic drawing");
    action("undo")->trigger();
    waitIdle(studio);
    QTemporaryDir folder;
    check(folder.isValid(), "Cannot create test folder");
    const auto path = folder.filePath("labels.gtype");
    studio.saveFile(path);
    waitIdle(studio);
    QFile file(path);
    check(file.open(QIODevice::ReadOnly), "Cannot read label drawing");
    const auto doc = QJsonDocument::fromJson(file.readAll()).object();
    check(doc["objects"].toObject()["D"].toObject()["offset"].isArray(), "Lost manual label in native save");
    studio.openFile(path);
    waitIdle(studio);
    tap(label + 2 * pan);
    action("resetLabel")->trigger();
    waitIdle(studio);
    action("arrow")->trigger();
    tap(location(*canvas, handles["B"]));
    tap(location(*canvas, handles["C"]));
    check(editor->toPlainText().contains("v = arrow(B, C)"), "Arrow tool did not use its two endpoints");
    action("formula")->trigger();
    tap((location(*canvas, handles["B"]) + location(*canvas, handles["C"])) / 2);
    auto *input = studio.findChild<QInputDialog *>("formulaInput");
    check(input && input->isVisible(), "Formula tool did not request LaTeX");
    input->setTextValue("\\vec{F}");
    input->accept();
    waitIdle(studio);
    check(editor->toPlainText().contains("formula(v, \"\\\\vec{F}\")") && canvas->isEnabled(),
          "Formula input did not create a valid arrow annotation");
    const auto applied = editor->toPlainText();
    tap(location(*canvas, handles["A"]));
    input = qobject_cast<QInputDialog *>(QApplication::activeModalWidget());
    check(input, "Cannot add another formula");
    input->setTextValue("\\frac{");
    input->accept();
    waitIdle(studio);
    waitFor([&]{
        auto *retry=qobject_cast<QInputDialog*>(QApplication::activeModalWidget());
        return retry&&retry->objectName()=="formulaInput"&&retry->textValue()=="\\frac{";
    },"Rejected formula input was not restored to its dialog");
    check(editor->toPlainText()==applied,"Rejected formula changed the confirmed source");
    QApplication::activeModalWidget()->close();
    waitIdle(studio);
    editor->appendPlainText("X=invalid"); // source draft policy is independent of modal drawing input
    action("palette")->trigger();
    auto *palette = QApplication::activeModalWidget();
    check(palette && palette->objectName() == "commandPalette", "Missing command palette for a draft");
    auto *search = palette->findChild<QLineEdit *>("search");
    search->setText("arrow");
    check(!palette->findChild<QListWidget *>("results")->currentItem(), "Draft allowed a drawing tool");
    search->setText("restore");
    QTest::keyClick(search, Qt::Key_Return);
    waitIdle(studio);
    check(canvas->isEnabled() && editor->toPlainText() == applied, "Palette did not revert the rejected draft");

    action("text")->trigger();
    tap(location(*canvas, handles["A"]));
    input = qobject_cast<QInputDialog *>(QApplication::activeModalWidget());
    check(input && input->testOption(QInputDialog::UsePlainTextEditForTextInput),
          "Text tool did not offer multiline input");
    input->setTextValue("Time $t$ / ms\nSeries A");
    input->accept();
    waitIdle(studio);
    check(editor->toPlainText().contains("text(A, \"Time $t$ / ms\\nSeries A\")") && canvas->isEnabled(),
          "Multiline text did not round-trip through the drawing source");

    auto exportAs = [&](int filter, const QString &name) {
        const auto target = folder.filePath(name);
        QTimer::singleShot(0, &studio, [&] {
            auto *region = qobject_cast<QDialog *>(QApplication::activeModalWidget());
            check(region && region->objectName() == "publicationRegion",
                  "Missing publication region dialog");
            auto *mode = region->findChild<QComboBox *>("publicationRegionMode");
            check(mode && mode->currentIndex() == 0 && mode->count() == 4,
                  "Automatic region is not the default");
            // The fixed-paper fixture must still publish at the original size.
            mode->setCurrentIndex(2);
            QTimer::singleShot(0, &studio, [&] {
                auto *dialog = qobject_cast<QFileDialog *>(QApplication::activeModalWidget());
                check(dialog && dialog->nameFilters().size() == 6, "Missing publication modes");
                dialog->selectNameFilter(dialog->nameFilters().at(filter));
                dialog->selectFile(target);
                static_cast<QDialog *>(dialog)->accept();
            });
            region->accept();
        });
        action("export")->trigger();
        waitIdle(studio);
        QFile result(target);
        check(result.open(QIODevice::ReadOnly), "Export dialog did not write the requested file");
        return result.readAll();
    };
    const auto fixed = exportAs(0, "outlined.svg");
    check(fixed.contains("<path ") && !fixed.contains("<text"), "Missing outlines in the fixed SVG");
    check(exportAs(1, "editable.svg").contains("<text"), "Editable SVG lost the note text");
    check(exportAs(3, "figure.tex").contains("\\begin{tikzpicture}"), "Missing TikZ picture");
    const auto pdf = exportAs(4, "figure.pdf");
    check(pdf.startsWith("%PDF-") && pdf.contains("/MediaBox [0 0 675 480]"), "Wrong PDF page");
    const auto emf = exportAs(5, "figure.emf");
    check(emf.mid(40, 4) == " EMF" && emf.size() > 88, "Missing EMF records");
#ifdef _WIN32
    checkEmfPlayback(folder.filePath("figure.emf"));
#endif

    const auto existing = folder.filePath("outlined.svg");
    std::optional<bool> wrongSuffix;
    studio.exportFile(existing, "tikz", [&](bool ok) { wrongSuffix = ok; });
    waitIdle(studio);
    QFile previous(existing);
    check(wrongSuffix == false && previous.open(QIODevice::ReadOnly) && previous.readAll() == fixed,
          "Exporting TikZ to an SVG file must preserve its contents");
    previous.close();

    auto driveEmbedding = [&](bool approve) {
        QTimer::singleShot(0, &studio, [&, approve] {
            auto *prompt = studio.findChild<QMessageBox *>("embedFontsConfirmation");
            const bool chinese = QLocale().language() == QLocale::Chinese;
            check(prompt && prompt->isVisible() && QApplication::activeModalWidget() == prompt,
                  "Missing modal font embedding confirmation");
            // On macOS QMessageBox intentionally ignores window titles.
            // The actual question, explanation and choice must be localized on every platform.
            check(prompt->text() == (chinese ? "在 SVG 中嵌入用到的字形吗？" : "Include the used glyphs in the SVG?"),
                  "Incorrect font embedding confirmation language");
            check(prompt->informativeText() == (chinese
                ? "SVG 将包含内置字体的子集。如果阅读器不支持嵌入字体，请选择文字转轮廓。"
                : "The SVG will contain a subset of the bundled font. Use outlines for readers that do not support embedded fonts."),
                  "Font embedding explanation is missing or untranslated");
            auto *cancel = prompt->defaultButton();
            check(cancel && prompt->buttonRole(cancel) == QMessageBox::RejectRole
                      && cancel->text() == (chinese ? "取消" : "Cancel"),
                  "Embedding requires an explicit choice");
            QAbstractButton *embed = nullptr;
            for (auto *button : prompt->buttons())
                if (prompt->buttonRole(button) == QMessageBox::AcceptRole)
                    embed = button;
            check(embed && embed->text() == (chinese ? "嵌入字体" : "Embed fonts"),
                  "Missing localized explicit embedding choice");
            (approve ? embed : cancel)->click();
        });
    };
    driveEmbedding(false);
    std::optional<bool> embedded;
    studio.exportFile(existing, "svg-embedded", [&](bool ok) { embedded = ok; });
    waitIdle(studio);
    QFile afterCancel(existing);
    check(embedded == false && afterCancel.open(QIODevice::ReadOnly) && afterCancel.readAll() == fixed,
          "Canceling font embedding must leave the output file unchanged");
    afterCancel.close();
    const auto allowed = folder.filePath("embedded-approved.svg");
    driveEmbedding(true);
    embedded.reset();
    studio.exportFile(allowed, "svg-embedded", [&](bool ok) { embedded = ok; });
    waitIdle(studio);
    QFile embeddedFile(allowed);
    check(embedded == true && embeddedFile.open(QIODevice::ReadOnly), "Explicit embedding approval did not export");
    const auto embeddedSvg = embeddedFile.readAll();
    check(embeddedSvg.contains("@font-face") && embeddedSvg.contains("<text"),
          "Approved embedded SVG did not contain the font subset and editable text");
    action("undo")->trigger();
    waitIdle(studio);
    check(editor->toPlainText() == applied, "One undo did not remove the inserted text");
}
