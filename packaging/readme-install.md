# The Install section of README.md from the release of 1.0 on

On release day it replaces the sentence "There are no downloads before 1.0." and what follows up to the notes on macOS and Windows.

macOS (arm64, x64) and Linux (x64, arm64):

```
curl -fsSL https://raw.githubusercontent.com/chromealex/fledge/main/install.sh | sh
```

Windows x64 (PowerShell):

```
irm https://raw.githubusercontent.com/chromealex/fledge/main/install.ps1 | iex
```

Homebrew: packaging/homebrew/fledge.rb (a formula for a tap). Or download an archive from
[GitHub releases](https://github.com/chromealex/fledge/releases) and put `fledge` on your PATH: it
carries the runtime and the standard modules. `fledge-interp`, beside it or in `../libexec`, is optional: `fledge run --interpret`
starts it by itself and takes less memory.

The installers put `fledge` in `~/.fledge/bin` (`%USERPROFILE%\.fledge\bin`), check the SHA-256 of the download and
say how to add it to PATH. `sh -s -- --prefix DIR --version 1.0.0` (or `FLEDGE_INSTALL`, `FLEDGE_VERSION`) picks
another folder or release. Check with `fledge --version`. `fledge build` needs a C compiler: clang or gcc
(`xcode-select --install` on macOS, `apt install clang` on Debian and Ubuntu), MinGW-w64 gcc on Windows (MSYS2 or
winlibs). `check`, `fix`, `test` and `run` need nothing else. Changes: CHANGELOG.md.
