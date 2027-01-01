# GraphType

GraphType is an independent scientific drawing editor. Read README.md and the relevant chapters under docs/ before changing behavior. Keep future designs separate from working features.

## Engineering

- Target Windows, macOS and Linux. Use Rust for document state, math and rendering, and C++23 with Qt Widgets from the Qt 6.12 LTS series for the desktop UI. Keep platform details at the boundary. Do not hard-code local paths.
- Write user-facing source strings in English. Use tr() for Qt text and the Rust message catalog for diagnostics. Keep identifiers, drawing syntax and serialized data independent of language. Update the translation catalogs and run both desktop language tests.
- Keep one editing implementation for the canvas, source editor and MCP. Store only editable inputs. Do not introduce schema files, file-format versions, migrations or backward-compatibility branches.
- Organize implementation by responsibility behind stable module facades; do not add a new crate, plugin protocol or abstract layer until an actual use justifies it. Math must not depend on Qt, files or transport. The document/edit layer is the source of truth; display lists, samples and inspector rows are derived outputs.
- Keep native-document transactions, scene dependency evaluation, coordinate mapping/sampling, publication, and request serialization separate. In Qt, keep the Core-only session target independent of Widgets; workspace controls consume the session rather than owning a second mathematical model.
- When moving or splitting code, preserve user-visible behavior and public interfaces, update source lists, links and tests, and compare actual baseline/candidate session and export outputs on the same host in addition to normal regression tests.
- Keep the implementation pragmatic. Add abstractions and dependencies only for a demonstrated use. Keep the math core independent of windows and files. Reuse TexType's typesetting library without requiring the TexType app.
- Use UTF-8 without BOM, LF line ends and strict text decoding. Check untrusted input at the boundary. Surface errors with enough context to correct them. Keep unfinished edits intact on failure.
- Keep Markdown documentation current in place, without dated editions or PDF copies. Do not add packaging or installers unless requested.

## Verification

- For Rust run cargo fmt --check, cargo clippy --locked --all-targets -- -D warnings and cargo test --locked. Build the Qt application and run CTest for desktop and integration changes. Report platforms and checks actually run.
- Test present behavior. Cover defects with a reproducer when possible. Do not add tombstone tests or weaken expectations to make tests pass.

## Git

- Work on main unless the user requests another branch. Direct pushes to GraphType main are permitted for authorized publication. Never force-push, overwrite a remote change, or rewrite published history.
- Use English commit messages. Keep unrelated changes out of commits. These rules apply only to GraphType.
