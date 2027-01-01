# Changelog

What changes for the apps that use this crate, and for the people who use those apps.

## [Unreleased]

## [0.4.2] - 2027-01-01

### Fixed

- On macOS before 26 the traffic lights are in the middle of the header, no longer 1 point below it.
- Two quick presses on a button of a drawn header that opens an alert or a sheet no longer maximize the window.
- A menu of macOS that has no room below its button opens above it, or moves up, in place of being cut at the edge of the screen. Before macOS 26 it begins where that system has its own.
- A sidebar that a drag shut comes back as wide as it was before the drag: `Split::on_resize` gets that width once the sidebar is away.

## [0.4.1] - 2027-01-01

### Added

- `Split::by_room` takes a function for the contents, which gets the room and the measures of a card in each picture, also while the sidebar goes or comes.
- `Split::carded` for contents that are such a card: the line under the header comes and goes with the sidebar.

### Fixed

- On macOS 26 the contents, and native views in them, move in the same picture as the sidebar while it goes or comes, also where the app draws slowly. In a window that is not active and in Low Power Mode, GPUI draws every second picture only.
- On macOS 26 the sidebar gets a width that the app sets while it goes or comes, and leaves no gap then.
- On macOS 26 the contents of the sidebar no longer jump when it goes in a window that is too narrow for it.

## [0.4.0] - 2027-01-01

### Added

- `Header` has the buttons of the window on Windows and Linux, as Windows 10, Windows 11 and GNOME draw them, in place of the title bar of the system. On Linux a window needs `Header::decorations()` in the `window_decorations` of its options for that, and an app that asks before a window closes does it with `Header::on_should_close`.
- `Split::card`, `sidebar_room` and `header_room`, and `window_area`: the measures for an app that lays its contents out by numbers, so that it has no cases for each system.
- `Split::keys` for the tooltip of the button that hides the sidebar, and `usual_width`, which a double click on the edge gives back.
- `set_font` gives an app another font that the computer has, such as Segoe UI on a Korean Windows.
- The features `pretendard` and `pretendard-std` give an app that font on Windows and Linux. An app with one of them must ship its license.
- `Words`: `maximize` and `restore`.

### Changed

- `Split`: where GPUI draws it (Windows, Linux and macOS before 26), the header goes over the whole width of the window, and the sidebar is below it. Nothing in the header moves any more when the sidebar goes.
- `Header::title_bar` hides the title bar of Windows, so a window that has it needs a `Header`.
- On Linux the frame of a window has the corners of GNOME, and no line round a light window.

### Fixed

- On Linux panels, menus and alerts keep inside a window whose shadow the app draws.
- The second line of a `ListRow` is no longer cut at the bottom with the font of a Korean Windows.

## [0.3.1] - 2026-12-31

### Added

- `Table`: the app can give it the keyboard with `track_focus`, and name its rows for a screen reader with `row_label`.
- `table`: `row_bounds` and `rows_in_view` tell where the rows are, and `HEADER` how high the titles.
- `Column::spoken`: what a screen reader says for a title, for example with the order of the rows.
- `Selection`: `anchor` and `with_anchor`, the row where a range begins.
- `Split::line`: puts the line under the header on and off, for an app some of whose contents have an edge of their own.

### Fixed

- A screen reader follows the row that the arrow keys go to in a `Table`.
- A screen reader says the `tip` of a control, for example why a button is off, unless it is the same as the name.

## [0.3.0] - 2026-12-31

### Added

- `Split`: a window with a sidebar that the user can make wider, and hide. On macOS 26 it is the glass panel of the system.
- `HeaderSegments`: a choice or steps, such as back and forth, in the middle or at the end of a `Header`.
- `Table`: columns that sort, rows of which one or more can be chosen, and sums at the bottom. It draws only the rows that are seen. A cell can have an icon or any element, and the table stripes, a menu for the right button and an action for a double click. The user can also choose rows by a rectangle, drag them to another place, also in a list that changes meanwhile, and make a column wider.
- `Graph`, `GraphRow` and `Sparkline`: lines and stacked areas over time, with a moment that is pointed at or held.
- `Figure` for a number with its caption, `Share` for a part of a whole, and `Placeholder` for a view without contents.
- `ListRow::source` for the rows of a sidebar as on macOS, and `ListRow::value` for a number at the end.
- `Segmented::capsule` for round ends.
- `ProgressBar::tone` and `ProgressBar::height`, `Button::small`, `Choice::icon` for a `PopupButton`, and `ListRow::leading` for a badge before the name.
- Buttons, badges and texts on the accent colour of a chosen row are white. In the cells of a `Table` an app gets those colours from `palette`, too.

### Changed

- On macOS, a disabled button in a `Capsule` is fainter in a window that is not active, as in a toolbar of the system.

### Fixed

- On Linux and Windows, the title of a `Header` is no longer cut off at some widths of the window.

## [0.2.0] - 2026-12-29

### Added

- `Header`: a search field, tabs, buttons with a text or a pressed state, and a title in the middle.
- `SearchField`, small text fields, `Spinner`, and more options for choices and other form controls.
- `MenuHandle` opens a menu from code and changes it while it is open.
- `Sheet`: without an icon, with a control beside the title, and with a body that scrolls. `sheet::leave` lets one go with its motion.
- `WindowFrames` remembers where the windows of an app were.
- `set_words` lets the controls and the menu bar speak another language.
- `set_tab_stops` chooses the controls at which Tab stops.
- `blur_behind` and `sidebar_ground` for a sidebar that lets through what is behind the window.
- For UI tests: `draw_all`, and controls that can be found by their id with `test-support` of `gpui-kit`.

### Changed

- **Breaking:** `Choice` has private fields now. Make one with `Choice::new` in place of `Choice { .. }`.
- On macOS, a `Sheet` is one of the system. `LAMINA_SHEET=drawn` or `draw_all` keeps the drawn one.
- Return submits a sheet also after a press on one of its controls.
- On macOS, ⌘. cancels as Escape does.
- A switch turns into a lens while it is held, as on macOS 26.
- The header that GPUI draws has a `»` menu for the buttons without room, too.

### Fixed

- A title with a menu could crash the app from the `»` menu of the macOS toolbar.
- That menu could show old entries.
- The macOS toolbar stayed bright under a sheet.

## [0.1.1] - 2026-12-28

### Fixed

- Windows: the fonts are those of the system, and code has a font of equal widths.
- Windows: the title in the header was cut off at the bottom with a Korean system font.
- macOS: the panels of the header were dark in an inactive window of a light app.
- macOS: the panels of the header came and went at once, without the motion of the system.

## [0.1.0] - 2026-12-27

First release.

[Unreleased]: https://github.com/elementarystream/gpui-lamina/compare/v0.4.2...next
[0.4.2]: https://github.com/elementarystream/gpui-lamina/compare/v0.4.1...v0.4.2
[0.4.1]: https://github.com/elementarystream/gpui-lamina/compare/v0.4.0...v0.4.1
[0.4.0]: https://github.com/elementarystream/gpui-lamina/compare/v0.3.1...v0.4.0
[0.3.1]: https://github.com/elementarystream/gpui-lamina/compare/v0.3.0...v0.3.1
[0.3.0]: https://github.com/elementarystream/gpui-lamina/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/elementarystream/gpui-lamina/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/elementarystream/gpui-lamina/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/elementarystream/gpui-lamina/releases/tag/v0.1.0
