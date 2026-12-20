# Install shell completions

Use the **source candidate** for this guide. Published `0.1.11` lacks the
experimental `completions` and `reference` commands. Run `cargo-allow --version`
and `cargo-allow completions --help` to check the binary on your path.
You can also [generate files from a checkout](#source-checkouts-and-upgrades).

Use `--output` when upgrading. Shell redirection with `>` can empty a working
file before the command starts. With `--output`, an unsupported command or
misspelled shell leaves the old file intact. A successful run replaces the
destination, so choose a dedicated file. Load it only after the command succeeds.

The scripts complete `cargo-allow`. Cargo handles completion for `cargo allow`.
The scripts use the command definitions from the generating binary. They do
not scan your project, execute its code, contact the network or change policy.

## Bash

```bash
completion_dir="${XDG_DATA_HOME:-$HOME/.local/share}/bash-completion/completions"
mkdir -p "$completion_dir"
cargo-allow completions bash --output "$completion_dir/cargo-allow"
```

Load the script into your current Bash session with
`source "$completion_dir/cargo-allow"`. Try `cargo-allow check --mo` followed
by Tab. It should expand to `--mode`. After `cargo-allow hooks ve`, Tab should
complete `verify`.

To remove the file, run

```bash
rm -f "${XDG_DATA_HOME:-$HOME/.local/share}/bash-completion/completions/cargo-allow"
```

## Zsh

Create a completion directory, add it to `fpath` before `compinit`, and
generate the `_cargo-allow` file.

```zsh
mkdir -p ~/.zfunc
cargo-allow completions zsh --output ~/.zfunc/_cargo-allow
```

Add the `fpath` line to `~/.zshrc` before the first `compinit` call.
Include the second line if your shell does not already run `compinit`.

```zsh
fpath=(~/.zfunc $fpath)
autoload -U compinit && compinit
```

Restart Zsh, or run `exec zsh`. To remove the completion, delete
`~/.zfunc/_cargo-allow` and remove the corresponding `fpath` line if it is no
longer used by another completion.

## Fish

```fish
mkdir -p ~/.config/fish/completions
cargo-allow completions fish --output ~/.config/fish/completions/cargo-allow.fish
```

Fish loads the file in new shells. If you set `XDG_CONFIG_HOME`, substitute
its value for `~/.config` here and in the removal command below.

```fish
rm -f ~/.config/fish/completions/cargo-allow.fish
```

## PowerShell

Keep the generated script separate from the profile so it can be replaced or
removed without editing generated code. Run this in the PowerShell version
that owns the profile you use.

```powershell
$completionDir = Join-Path $HOME '.cargo-allow'
$completionPath = Join-Path $completionDir 'cargo-allow-completions.ps1'
New-Item -ItemType Directory -Force -Path $completionDir | Out-Null
cargo-allow completions powershell --output $completionPath
```

Add this one dot-source line to `$PROFILE`.

```powershell
. "$HOME\.cargo-allow\cargo-allow-completions.ps1"
```

Restart PowerShell, or dot-source the generated file once in the current
session. To remove the completion, remove the dot-source line from `$PROFILE`
and delete `$HOME\.cargo-allow\cargo-allow-completions.ps1`.

## Elvish

```elvish
mkdir -p ~/.config/elvish/lib
cargo-allow completions elvish --output ~/.config/elvish/lib/cargo-allow.elv
```

Add the following line once to the Elvish `rc.elv` file.

```elvish
use cargo-allow
```

Restart Elvish to load the module. To remove the completion, delete
`~/.config/elvish/lib/cargo-allow.elv` and remove the `use cargo-allow` line.

## Source checkouts and upgrades

From the workspace root, replace `cargo-allow` with `cargo run -p cargo-allow --`.
For Bash, use the same completion directory as above.

```bash
completion_dir="${XDG_DATA_HOME:-$HOME/.local/share}/bash-completion/completions"
mkdir -p "$completion_dir"
cargo run -p cargo-allow -- completions bash --output "$completion_dir/cargo-allow"
```

Generate the reference in your preferred format from that same binary.

```bash
cargo-allow reference --output cargo-allow-command-reference.md
cargo-allow reference --format json --output cargo-allow-command-reference.json
cargo-allow reference --format man --output cargo-allow.1
```

To run the checkout's own binary through Cargo, use

```bash
cargo run -p cargo-allow -- reference --output cargo-allow-command-reference.md
cargo run -p cargo-allow -- reference --format json --output cargo-allow-command-reference.json
cargo run -p cargo-allow -- reference --format man --output cargo-allow.1
```

The Markdown index links to each command. The manpage opens with the same
groups. In [JSON](../schemas/cargo-allow.cli-reference.v1.schema.json),
`command_groups` associates each purpose and maturity with names in `commands`.
Look under `arguments[].long_aliases` for equivalent flags, such as `--out`
for `migrate --output`. Check `takes_values` to distinguish a path option
like `propose --write <file>` from a switch like `prune --write`. Older v1
binaries can omit these fields. The built-in `help` command has no product
tier. Hidden development commands stay out of the public reference and
completion suggestions.

Use `support` for product-level channels and `commands` for the grammar of
the binary that generated the file. A command's presence in a candidate
reference does not establish availability in an earlier release. Regenerate
the references and completions together after each upgrade.

## Read the manpage on Unix

Preview the generated file with `man ./cargo-allow.1` or
`mandoc cargo-allow.1`. To keep a per-user copy, choose a directory on your
manual search path. For example, if your system searches `~/.local/share/man`,
first check for an existing page and install only if the path is free.

```bash
page="$HOME/.local/share/man/man1/cargo-allow.1"
mkdir -p "$(dirname "$page")"
if [ ! -e "$page" ] && [ ! -L "$page" ]; then
  install -m 644 cargo-allow.1 "$page"
fi
man -M "$HOME/.local/share/man" cargo-allow
```

To uninstall, remove the copy you installed at
`~/.local/share/man/man1/cargo-allow.1`. To upgrade, regenerate the page with
the new binary, review it and replace your old copy.
