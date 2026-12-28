cmake_minimum_required(VERSION 3.24)
project(GraphType LANGUAGES CXX)

find_package(Qt6 6.12...<6.13 REQUIRED COMPONENTS Widgets Svg LinguistTools)
message(STATUS "GraphType desktop Qt ${Qt6_VERSION}")
if(DEFINED GRAPHTYPE_CI_QT AND NOT Qt6_VERSION VERSION_EQUAL GRAPHTYPE_CI_QT)
    message(FATAL_ERROR "CI requires Qt ${GRAPHTYPE_CI_QT}, found ${Qt6_VERSION}")
endif()
find_program(CARGO cargo REQUIRED)
include(CTest)
set(CMAKE_AUTOMOC ON)
set(CMAKE_CXX_EXTENSIONS OFF)

# Put the CLI and the desktop executable side by side on every platform.
set(profile "$<IF:$<CONFIG:Debug>,debug,release>")
set(CMAKE_RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/rust/${profile}")
add_custom_target(GraphTypeEngine
    COMMAND "${CARGO}" build --locked --target-dir "${CMAKE_BINARY_DIR}/rust"
            "$<$<NOT:$<CONFIG:Debug>>:--release>"
    WORKING_DIRECTORY "${CMAKE_CURRENT_SOURCE_DIR}"
    COMMAND_EXPAND_LISTS VERBATIM
)

add_library(GraphTypeUi STATIC
    ui/layout.cpp ui/commands.cpp ui/palette.cpp ui/files.cpp ui/theme.h ui/translations.h
    ui/icons.cpp ui/icons.h ui/inspector.cpp ui/inspector.h
    ui/source_editor.cpp ui/source_editor.h
    ui/canvas.cpp ui/canvas.h
    ui/session.cpp ui/session.h
    ui/studio.cpp ui/studio.h
)
qt_add_lrelease(GraphTypeUi
    TS_FILES ui/i18n/graphtype_zh_CN.ts
    QM_FILES_OUTPUT_VARIABLE catalogs)
qt_add_resources(GraphTypeUi "graphtype_languages"
    PREFIX "/i18n" BASE "${CMAKE_CURRENT_BINARY_DIR}" FILES ${catalogs})

qt_add_resources(GraphTypeUi "graphtype_brand"
    PREFIX "/" BASE "ui" FILES ui/texbrains.svg ui/wordmark.svg ui/down.svg)

qt_add_resources(GraphTypeUi "graphtype_examples"
    PREFIX "/examples" BASE "examples" FILES
    examples/midline.txt examples/similar.txt examples/inscribed.txt
    examples/triangle.txt examples/circles.txt examples/incline.txt)

target_compile_features(GraphTypeUi PUBLIC cxx_std_23)
target_link_libraries(GraphTypeUi PUBLIC Qt6::Widgets Qt6::Svg)
if(MSVC)
    target_compile_options(GraphTypeUi PUBLIC /utf-8 /W4 /permissive-)
else()
    target_compile_options(GraphTypeUi PUBLIC -Wall -Wextra -Wpedantic)
endif()

add_executable(GraphTypeStudio WIN32 ui/main.cpp)
target_link_libraries(GraphTypeStudio PRIVATE GraphTypeUi)
add_dependencies(GraphTypeStudio GraphTypeEngine)

if(BUILD_TESTING)
    find_package(Qt6 REQUIRED COMPONENTS Test)
    add_executable(GraphTypeSmoke
        ui/smoke.cpp ui/interaction_tests.cpp ui/benchmark.cpp ui/benchmark.h ui/test_helpers.h)
    target_link_libraries(GraphTypeSmoke PRIVATE GraphTypeUi Qt6::Test)
    add_dependencies(GraphTypeSmoke GraphTypeEngine)
    add_test(NAME desktop COMMAND GraphTypeSmoke --language en)
    add_test(NAME desktop_zh COMMAND GraphTypeSmoke --language zh_CN)
    # Keep keyboard and popup focus inside the test process on unattended runners.
    set_tests_properties(desktop desktop_zh PROPERTIES ENVIRONMENT "QT_QPA_PLATFORM=offscreen")
    if(WIN32)
        set_tests_properties(desktop desktop_zh PROPERTIES ENVIRONMENT_MODIFICATION
            "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>;QT_QPA_FONTDIR=set:$ENV{WINDIR}/Fonts")
    endif()
endif()
