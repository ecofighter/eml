## System libraries

A program that contains eml's native GUI support uses the platform's GUI
toolkit: the `eml` binary built with the feature `gui-native` (as `nix build`
builds it), and a program that `eml build --profile gui` links with a `gui`
variant of the runtime library. The toolkit is not one of the crates in this
notice, and the program does not include it.

- Linux: Qt 6 (Qt Core, Qt Gui and Qt Widgets), by The Qt Company Ltd. and
  other contributors, used under the GNU Lesser General Public License
  version 3 (LGPL-3.0-only). The program links to the Qt libraries
  dynamically (`libQt6Core.so.6`, `libQt6Gui.so.6` and `libQt6Widgets.so.6`),
  so you may replace them with a modified version of Qt 6 and run the program
  with it. The source code of Qt is available from <https://download.qt.io/>
  and <https://code.qt.io/>. The LGPL version 3 adds permissions to the GNU
  General Public License version 3, and the full texts of both licenses come
  with this notice: as `LGPL-3.0.txt` and `GPL-3.0.txt` next to the notice of
  the `eml` binary (in `share/doc/eml/` of the Nix package, and in `licenses/`
  of the source), and at the end of the notice of a runtime library variant.
- Windows: the Windows App SDK runtime is Microsoft's. The user installs it
  separately from Microsoft, and the program includes none of its files.
- macOS: AppKit and Foundation are part of macOS.
