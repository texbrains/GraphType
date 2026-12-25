#include "studio.h"

#include "theme.h"

int main(int argc, char **argv) {
    QApplication app(argc, argv);
    configureApplication(app);
    Studio studio;
    studio.show();
    return app.exec();
}
