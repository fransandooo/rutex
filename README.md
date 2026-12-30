<div align="center">

<img src="data/dev.fran.Rutex.svg" width="96" alt="rutex icon"/>

# rutex

**A fast, native LaTeX editor for Linux, macOS and Windows, written in Rust.**

Open a project, type, and the PDF updates next to your code.<br/>
No subscription, no project limits, no Docker, nothing left running in the background.

![Rust](https://img.shields.io/badge/Rust-2024-B7410E?logo=rust&logoColor=white)
![GTK4](https://img.shields.io/badge/GTK4-libadwaita-4A86CF?logo=gnome&logoColor=white)
![Platforms](https://img.shields.io/badge/platforms-Linux%20%C2%B7%20macOS%20%C2%B7%20Windows-333)
[![Build](https://github.com/fransandooo/rutex/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/fransandooo/rutex/actions/workflows/build.yml)
![License](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)

[Features](#features) · [Install](#install) · [macOS and Windows](#macos-and-windows) · [Shortcuts](#keyboard-shortcuts) · [Development](#development)

<br/>

<img src="docs/screenshots/rutex-hero.png" alt="rutex with the files on the left, a chapter of TikZ and PGFPlots code in the middle and the compiled PDF on the right"/>

<sub>The built-in demo project with the <a href="https://omarchy.org">Omarchy</a> theme.</sub>

</div>

## Why rutex

rutex gives you the comfortable parts of Overleaf without the limits that get in the way of a
real thesis:

| | Overleaf (free plan) | rutex |
| --- | :---: | :---: |
| Live PDF next to your code | ✅ | ✅ |
| Compile time limit | 10 seconds | **None** |
| Works offline, files stay on your machine | ❌ | ✅ |
| Subscription or project limits | Yes | **No** |
| Collaboration | Real-time, in the browser | Through Git ([Sync](#features)) |

It is built with GTK4 + libadwaita and made with [Omarchy](https://omarchy.org) (Arch + Hyprland)
in mind, and it runs on any modern Linux desktop, on macOS and on Windows. The interface is in
English by default, and Spanish is available in Preferences.

## Quick start

Download one file from the [latest version](https://github.com/fransandooo/rutex/releases/latest) and open it:

| System | File |
| --- | --- |
| Windows 10 and 11 | `rutex-windows-setup.exe` |
| macOS 15 or newer, Apple silicon | `rutex-macos-arm64.dmg` |
| Linux, any distribution (x86_64) | `rutex-linux-x86_64.AppImage`, or the line below, which also adds it to your app menu |

```bash
curl -fsSL https://raw.githubusercontent.com/fransandooo/rutex/main/install.sh | bash
```

You don't need to install LaTeX: if there is none, rutex gets it the first time it opens (about 250 MB), without
administrator rights. It uses yours if you already have it.

Don't have a project at hand? Press **Try the demo** on the welcome screen.

## A closer look

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/screenshots/formula-preview.png" alt="Hovering a formula in the source shows it rendered"/>
      <p align="center"><b>Formula preview on hover</b><br/><sub>Rendered with your own preamble and macros.</sub></p>
    </td>
    <td width="50%" valign="top">
      <img src="docs/screenshots/error-explained.png" alt="Hovering an undefined command shows the error, its meaning and how to fix it"/>
      <p align="center"><b>Errors explained in plain words</b><br/><sub>What went wrong and how to fix it, offline.</sub></p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/screenshots/command-palette.png" alt="The command palette with the results for ref: actions and files"/>
      <p align="center"><b>Command palette</b> · <code>Ctrl+K</code><br/><sub>Every action, file and section, by name.</sub></p>
    </td>
    <td width="50%" valign="top">
      <img src="docs/screenshots/table-editor.png" alt="A LaTeX table being edited as a grid of cells"/>
      <p align="center"><b>Table editor</b> · <code>Ctrl+Shift+T</code><br/><sub>A grid for a new table or for one already in the text.</sub></p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/screenshots/changes-pdf.png" alt="A PDF with the new text in blue and the deleted text in red"/>
      <p align="center"><b>PDF with the changes</b><br/><sub>What is new since any version, for your supervisor.</sub></p>
    </td>
    <td width="50%" valign="top">
      <img src="docs/screenshots/pdf-dark-mode.png" alt="A page with two plots in dark mode, with their colors"/>
      <p align="center"><b>Dark mode for the PDF</b><br/><sub>In your theme's colors; plots keep theirs.</sub></p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/screenshots/phone.png" alt="The PDF and the text of the project on a phone"/>
      <p align="center"><b>On your phone</b><br/><sub>Read, fix a typo or add a photo over your own Wi-Fi.</sub></p>
    </td>
    <td width="50%" valign="top">
    </td>
  </tr>
</table>

## Features

### Editing

| Feature | What it does |
| --- | --- |
| **Live compilation** | Saves and compiles with `latexmk` when you stop typing. If you keep typing during a build, the next one is queued instead of killing it, so `.aux` files are never left corrupted. |
| **Autocompletion** | Commands with tab stops and whole environments after `\begin{`. It also completes your labels in `\ref{`, your `.bib` keys in `\cite{`, images in `\includegraphics{` and chapters in `\input{`. |
| **Formatting toolbar** | Headings, bold, lists, formulas, citations, images and tables one click away, for when you don't remember the command. On a narrow window what doesn't fit moves to a menu, and it can be hidden. |
| **Editing shortcuts** | Comment lines, bold and italic, duplicate and move lines, auto-closing `{ [ ( $`, and `\end{…}` added when you press Enter after `\begin{…}`. |
| **Symbols and snippets** | A searchable symbol palette (<kbd>Ctrl+Shift+M</kbd>). Inside a formula, `@a` becomes `\alpha`, `@8` becomes `\infty` and `@/` a fraction. `BEQ` + <kbd>Tab</kbd> gives an equation, and so do `BAL`, `BIT`, `BEN`, `BFI`, `BTA`, `BCAS`… |
| **Folding** | An arrow in the margin folds a chapter, section or environment (<kbd>Alt+-</kbd> / <kbd>Alt++</kbd>, or <kbd>Ctrl+Alt+-</kbd> for every section). Folded text is only hidden, and going to a line inside it opens it. |
| **Spell checking** | As you type, in the document's language (from `babel` or `polyglossia`). It skips commands, math, code, drawings, labels, citation keys, file names and acronyms. |
| **Focus mode** | <kbd>F8</kbd> leaves only the text, with the line you are writing in the center. |
| **Word count** | Words per chapter and an optional word goal, from the status bar. |
| **Vim mode** | Optional, from Preferences. |

### Finding your way

| Feature | What it does |
| --- | --- |
| **Files and tabs** | Real folders, with a right-click menu to create, rename, move or trash files, set the main file, copy the path or show it in the file manager. Images and PDFs open with the system's default app. |
| **Outline** | The chapters and sections of the whole document, following `\input`, one click away. |
| **Command palette** | <kbd>Ctrl+K</kbd> finds any action by name, with its shortcut. <kbd>Ctrl+P</kbd> goes to a file, <kbd>Ctrl+R</kbd> to a section and <kbd>Ctrl+G</kbd> to a line. |
| **Find and replace** | In the file (<kbd>Ctrl+F</kbd>, <kbd>Ctrl+H</kbd>) with regular expressions, or across the whole project (<kbd>Ctrl+Shift+F</kbd>). |
| **References** | The entries of your `.bib` files in the sidebar (<kbd>Ctrl+Shift+B</kbd>), to search and cite. |
| **Notes** | Every `% TODO` and `\todo{}` of the project in one list. |
| **References at a glance** | Hover a `\ref` or `\cite` to see what it points to (the caption, section title or entry), and <kbd>Ctrl</kbd>+click it to go to the `\label` or the `.bib` entry. |

### Figures, tables and references

| Feature | What it does |
| --- | --- |
| **Formula preview** | Hover a formula to see it rendered with your own preamble and macros. |
| **Images** | Drag one onto the editor to get a complete `figure`. The file is copied into the project. |
| **Tables** | <kbd>Ctrl+Shift+T</kbd> opens a grid to write a table, or to edit the one at the cursor without touching its rules and columns. You can also paste cells from a spreadsheet or use Insert → Table from CSV. |
| **Citations and references** | <kbd>Ctrl+Shift+C</kbd> and <kbd>Ctrl+Shift+L</kbd> search by author, title or caption and insert the `\cite` or `\ref`. |
| **DOI and arXiv** | Paste a DOI or arXiv id, and the entry is added to your `.bib` and cited. **Zotero** (with Better BibTeX) works too. |

### Errors and checks

| Feature | What it does |
| --- | --- |
| **Errors where they happen** | Lines with errors and warnings are marked in the editor. Hover one to read the message, or click its margin icon to open the problems list. |
| **Errors explained** | Hovering an error shows what it means and how to fix it, for the ~40 most common LaTeX errors and warnings, offline. The same help is behind the **?** next to each problem in the list. |
| **Check before submitting** | <kbd>Ctrl+Shift+R</kbd> lists undefined references and citations, labels never referenced, uncited entries, duplicate labels, text sticking into the margin (worst first) and to-do notes. Each one is clickable. |
| **Missing packages** | With the LaTeX that rutex installs, a package your document needs is added by itself and the build goes on. With your own TeX Live, rutex tells you which package it is and copies the command that installs it. |
| **No compile timeout** | Overleaf's free plan stops compiling after 10 seconds. A thesis with plots and a bibliography easily needs more. |

### PDF viewer

| Feature | What it does |
| --- | --- |
| **Smooth reloads** | Only the visible pages are rendered, on a separate thread. The viewer doesn't flicker and keeps your scroll position when it reloads. |
| **SyncTeX** | Double-click (or <kbd>Ctrl</kbd>+click) the PDF to jump to the source line, and press <kbd>Ctrl+J</kbd> to jump from the source to the PDF. |
| **Clickable links** | The table of contents, `\ref`, `\cite` and URLs work like in any PDF viewer, with a back button to return. |
| **Fullscreen reading** | <kbd>F11</kbd> or the button in the viewer shows only the PDF, and <kbd>Esc</kbd> goes back. |
| **Find and copy** | <kbd>Ctrl+Alt+F</kbd> searches the PDF, and text can be selected and copied. |
| **Dark mode** | The moon button repaints the pages with your theme's background and text. Colors keep their hue, so a plot still has its red line and its blue one. |

### Working with others and history

| Feature | What it does |
| --- | --- |
| **Sync through Git** | Works with GitHub, GitLab, Overleaf's Git access… In a repository with a remote, **Sync** commits your changes, brings in everyone else's and sends yours. If two people changed the same lines, rutex says so in plain words and takes you there. Keep the right text and Sync again. The network is only used when you press Sync. |
| **Export to Word** | ☰ → Export to Word, for supervisors who review in Word. Equations become real Word equations, references keep their numbers, and TikZ drawings, plots, Gantt charts and pseudocode become images. Needs `pandoc` (`sudo pacman -S pandoc-cli`). |
| **On the phone** | Project menu → Read on the phone shows a QR code. The phone gets the PDF (it updates when you compile), the outline and the problems. If you allow it, you can also edit the text and add photos. It is served by rutex on your own network: no account, no cloud, and it stops when you close it. See [the notes](#rutex-on-your-phone). |
| **PDF with the changes** | From the version history: your document with the new text in blue and the deleted text in red. Needs `latexdiff`, which comes with TeX Live. |
| **Project as .zip** | To submit it to arXiv or open it in Overleaf, without the build files. |
| **Version history** | <kbd>Ctrl+Shift+H</kbd> shows automatic versions saved while you work and named ones (<kbd>Ctrl+Shift+S</kbd>), with a readable diff and one-click restore. It is a private Git repository in `~/.local/share/rutex/history/`: nothing is written into your project and nothing leaves your machine. |

### Projects and looks

| Feature | What it does |
| --- | --- |
| **Showcase demo** | "Try the demo" on the welcome screen opens an 18-page project with TikZ, PGFPlots, circuits, trees, tables, algorithms, code listings, a Gantt chart and a bibliography. Its source is in [`demo/`](demo/). |
| **Templates** | Article, thesis (chapters, biblatex + biber), lecture notes, Beamer slides and empty. They follow the interface language, including `babel` and folder names. |
| **Automatic engine** | pdfLaTeX by default, and XeLaTeX for `fontspec`, `unicode-math` or `polyglossia`. The `% !TEX program` and `% !TEX root` magic comments and your `latexmkrc` are respected. |
| **Clean project folders** | Build files go to `~/.cache/rutex/` (`~/.cache/AppImage-Cache/rutex/` with the ready-made version). |
| **Themes** | Light and dark, following the system, plus Catppuccin, Rosé Pine, Nord, Tokyo Night, Gruvbox and Solarized. On Omarchy it follows your theme: change it with `omarchy-theme-set` and the interface and syntax colors update at once. |
| **Your font** | Any monospace font on your system, at the size you want. |
| **Fits any window** | At half a screen the sidebar floats over the text, and at a quarter you see the text or the PDF. |

## Requirements

Only for building it yourself on Linux. The [ready-made versions](#quick-start) need none of this.

| Component | Minimum version |
| --- | --- |
| GTK | 4.14 |
| libadwaita | 1.8 |
| GtkSourceView | 5.12 |
| Poppler (glib) | 0.82 |
| libspelling | 0.1 |
| TeX distribution (optional) | TeX Live with `latexmk` and `synctex`. Without it, rutex installs its own |
| Rust (to build) | 1.85 (edition 2024), via [rustup](https://rustup.rs) |

<details open>
<summary><b>Arch Linux / Omarchy</b></summary>

```bash
sudo pacman -S --needed gtk4 libadwaita gtksourceview5 poppler-glib libspelling \
  texlive-basic texlive-latex texlive-latexrecommended texlive-latexextra \
  texlive-fontsrecommended texlive-bibtexextra texlive-mathscience texlive-binextra \
  texlive-xetex texlive-luatex texlive-pictures biber
# Optional, for Spanish documents: texlive-langspanish
```

</details>

<details>
<summary><b>Fedora</b></summary>

```bash
sudo dnf install gtk4-devel libadwaita-devel gtksourceview5-devel poppler-glib-devel libspelling-devel \
  texlive-scheme-medium texlive-collection-latexextra texlive-collection-bibtexextra latexmk biber
```

</details>

<details>
<summary><b>Debian (testing) / Ubuntu (26.04 or newer)</b></summary>

```bash
sudo apt install build-essential libgtk-4-dev libadwaita-1-dev libgtksourceview-5-dev \
  libpoppler-glib-dev libspelling-1-dev texlive-latex-extra texlive-fonts-recommended texlive-xetex \
  texlive-luatex texlive-bibtex-extra latexmk biber
# Optional, for Spanish documents: texlive-lang-spanish
```

Debian 13 and Ubuntu 24.04 ship a libadwaita older than 1.8, so rutex doesn't build there: `./install.sh` downloads the ready-made one instead.

</details>

<details>
<summary><b>TinyTeX or another minimal TeX</b></summary>

A minimal TeX has `latexmk` but not every package the templates load. Add them with:

```bash
tlmgr update --self && tlmgr install babel-english csquotes biblatex biber enumitem booktabs \
  geometry hyperref beamer beamertheme-metropolis synctex && tlmgr path add
# Optional, for Spanish documents: tlmgr install babel-spanish
```

`./install.sh` tells you if any of them is still missing.

</details>

## Install

The [ready-made versions](#quick-start) are the easy way. To build it from the source on Linux:

```bash
git clone https://github.com/fransandooo/rutex.git
cd rutex
./install.sh
```

This builds rutex in release mode and installs it into `~/.local`, so `sudo` isn't needed:

- the binary goes to `~/.local/bin/rutex`;
- a desktop entry and icon are added, so rutex shows up in your app launcher (on Omarchy,
  `Super+Space`).

| To… | Run |
| --- | --- |
| Update | `git pull && ./install.sh`. The ready-made versions [update themselves](#updates) |
| Uninstall | `./install.sh --uninstall` |

### Usage

Open it from the launcher, or from a terminal:

```bash
rutex ~/thesis          # open a project folder
rutex chapter.tex       # open a file (its project is detected)
```

The welcome screen lets you open a folder or start a new project. A new project gets a
`main.tex` template.

### Updates

The ready-made versions update themselves: when rutex opens it looks for a new version on GitHub, downloads it in the
background, checks its SHA-256 and has it ready for the next time you open it. It never asks nor closes anything, and it
doesn't look on metered connections. If you built rutex from the source, it only tells you that there is a new version.
You can turn it off in Preferences → General.

Versions before 0.4 don't do this yet: install 0.4 by hand once.

### macOS and Windows

On Windows, run `rutex-windows-setup.exe`: it doesn't ask for an administrator, and it is removed like any other
program. On a Mac, open the `.dmg` and drag rutex to Applications.

They are not signed, because that needs a paid certificate, so the system warns you the first time:

- **macOS:** open it once, then allow it in System Settings → Privacy & Security → *Open Anyway*.
- **Windows:** *More info* → *Run anyway*.

Every change is built, tested and started on both systems by GitHub's machines, but I use rutex on Linux: if
something looks wrong on yours, please [open an issue](https://github.com/fransandooo/rutex/issues). To build
them yourself, run `cargo build --release` and then
[`packaging/macos/bundle.sh`](packaging/macos/bundle.sh) or
[`packaging/windows/bundle.sh`](packaging/windows/bundle.sh) (from MSYS2 UCRT64) and
[`rutex.iss`](packaging/windows/rutex.iss) (with Inno Setup).

### rutex on your phone

Open it from the project menu and scan the QR code with both devices on the same Wi-Fi. If the page doesn't load,
a firewall is probably blocking port 47110; the dialog shows the command that opens it for your network only.

The address has a random key and only devices on your private network are answered, but it is plain HTTP: use it at
home, not on a public Wi-Fi. Editing from the phone is off until you turn it on.

### Hyprland keybinding (optional)

Add this to `~/.config/hypr/bindings.conf`:

```
bindd = SUPER SHIFT, L, LaTeX, exec, omarchy-launch-or-focus dev.fran.Rutex "uwsm-app -- rutex"
```

## Keyboard shortcuts

Press `Ctrl+?` inside the app to see them all, or `Ctrl+K` to search an action by name. On a Mac, use
<kbd>⌘</kbd> instead of <kbd>Ctrl</kbd>. The ones you will use most:

| Shortcut | Action |
| --- | --- |
| `Ctrl+K` | Command palette |
| `Ctrl+P` / `Ctrl+R` | Go to a file / to a section |
| `Ctrl+S` / `Ctrl+Enter` | Save and compile now |
| `Ctrl+J` / `Ctrl+click` or double-click on PDF | Jump source → PDF / PDF → source |
| `Ctrl+F` / `Ctrl+Shift+F` | Find / find in project |
| `Ctrl+Shift+C` / `Ctrl+Shift+L` / `Ctrl+Shift+T` | Insert a citation / a cross-reference / a table |
| `Ctrl+Shift+R` | Check before submitting |
| `Ctrl+1` / `Ctrl+2` / `Ctrl+3` | Text and PDF / only text / only PDF |

<details>
<summary><b>All shortcuts</b></summary>

| Shortcut | Action |
| --- | --- |
| **Moving around** | |
| `Ctrl+K` or `Ctrl+Shift+P` | Command palette |
| `Ctrl+P` / `Ctrl+R` / `Ctrl+G` | Go to a file / a section / a line |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / previous tab |
| `Ctrl+click` on a `\ref` or `\cite` key | Go to its `\label` or `.bib` entry |
| `Ctrl+F` / `Ctrl+H` / `Ctrl+Shift+F` | Find / replace / find in project |
| **Writing** | |
| `Ctrl+Z` / `Ctrl+Shift+Z` | Undo / redo |
| `Ctrl+B` / `Ctrl+I` | `\textbf{}` / `\textit{}` |
| `Ctrl+M` / `Ctrl+Shift+J` | Formula in the text / numbered equation |
| `Ctrl+Shift+M` | Math symbols |
| `Ctrl+Shift+C` / `Ctrl+Shift+L` / `Ctrl+Shift+T` | Citation / cross-reference / table |
| `Ctrl+/` | Comment or uncomment lines |
| `Ctrl+D` / `Ctrl+Shift+K` / `Alt+↑↓` | Duplicate / delete / move lines |
| `Ctrl+Space` | Show suggestions |
| `Alt+-` / `Alt++` | Fold / unfold the section or environment at the cursor |
| `Ctrl+Alt+-` / `Ctrl+Alt++` | Fold every section / unfold everything |
| **Project** | |
| `Ctrl+S` / `Ctrl+Enter` | Save and compile now |
| `Ctrl+E` | Problems panel |
| `Ctrl+Shift+R` | Check before submitting |
| `Ctrl+Shift+H` / `Ctrl+Shift+S` | Version history / save a named version |
| `Ctrl+N` / `Ctrl+Shift+N` / `Ctrl+O` | New file / new project / open a project |
| `Ctrl+Alt+N` | New window (launching rutex again does the same) |
| **View** | |
| `Ctrl+1` / `Ctrl+2` / `Ctrl+3` | Text and PDF / only text / only PDF |
| `F9` | Sidebar |
| `Ctrl+Shift+E` / `Ctrl+Shift+O` / `Ctrl+Shift+B` | Files / outline / references |
| `F8` | Focus mode |
| `Ctrl+Alt+↑` / `Ctrl+Alt+↓` | Larger / smaller text |
| **PDF** | |
| `Ctrl+J` / `Ctrl+click` or double-click on PDF | Jump source → PDF / PDF → source |
| Click on a PDF link | Follow it (contents, references, citations, URLs); the back button returns |
| `Ctrl+Alt+F` | Find in the PDF |
| `Ctrl++` / `Ctrl+-` / `Ctrl+0` / `Ctrl+wheel` | Zoom |
| `F11` / `Esc` | Fullscreen / back |
| **Application** | |
| `Ctrl+,` / `Ctrl+?` | Preferences / keyboard shortcuts |
| `Ctrl+W` / `Ctrl+Shift+W` / `Ctrl+Q` | Close tab / close window / quit |

</details>

## Resource usage and lifecycle

- rutex is a single process with a single instance: launching it again focuses the existing
  window.
- It uses no CPU when idle, because everything is event-driven and nothing polls.
- Closing the last window ends the process.
- Nothing listens on the network unless you open the project on your phone.
- Every build runs in its own process group, and on Linux with `PR_SET_PDEATHSIG`. Closing a window kills its
  build, and if rutex crashes the Linux kernel kills `latexmk` with it. At worst, a `pdflatex` or
  `biber` run that was already in progress finishes on its own.
- The cache of rendered PDF pages is capped at 128 MB.

More details (in Spanish) are in [docs/DISENO.md](docs/DISENO.md).

## Development

```bash
cargo run -- path/to/project
cargo test                 # unit tests
cargo test -- --ignored    # also compiles every template (needs TeX Live)
RUTEX_DEV=1 cargo run      # separate instance that runs alongside the installed one
```

## License

GPL-3.0-or-later. rutex links against Poppler, which is GPL-licensed. The icons are from [Phosphor](https://phosphoricons.com) (MIT).
