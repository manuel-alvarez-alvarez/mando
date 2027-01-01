# Contributing to mando

`mando` sends commands to a real monitor over the channel that also
carries its firmware and service commands. Read the rules in
[`AGENTS.md`](AGENTS.md) before anything else: they hold for people as
much as for agents. The short of it: never send a command you guessed,
never touch firmware, and ask the owner of the screen before changing what
it shows.

## Your setup

| You need | For | Notes |
| --- | --- | --- |
| Rust, stable (1.100 is what the project is built with) | everything | `rustup` or Homebrew |
| A C compiler | the HTTPS crates (`ring`) | Xcode command line tools; `build-essential` on Linux |
| `shellcheck` | `install.sh`, `uninstall.sh`, the hook | |
| `actionlint` | `.github/workflows/` | only if you change the workflow |
| Node.js | `node --check` on the page's script | no packages are installed |
| Chrome | testing the page headless | optional |
| The Windows target | checking that Windows still compiles | `rustup target add x86_64-pc-windows-gnu` |

Once per clone, turn on the commit hook:

```
git config core.hooksPath .githooks
```

A monitor is not needed to build or to run the tests. To try commands on
one, the computer must have a live picture link to it; without a
supported monitor every command answers that none was found. On Linux
the user needs access to `/dev/i2c-*` (`docs/platforms.md`).

## Build and check

Run all of these before you open a pull request:

```
cargo build --release
cargo test
PATH=$HOME/.cargo/bin:$PATH cargo check --target x86_64-pc-windows-gnu
shellcheck install.sh uninstall.sh .githooks/commit-msg
```

After a change to `src/page.html`, extract its last `<script>` and run
`node --check` on it. The code is not formatted with `rustfmt`; do not
reformat files you are not changing.

## Running without harming anything

- Reads are safe on a real monitor: `mando status`, `monitor`, `list`,
  `get`.
- A test server: `mando serve --http-port 7799`. Stop it by its process
  id when you are done.
- Keep tests out of your real configuration folder by pointing these at
  scratch paths:

  | Variable | Replaces |
  | --- | --- |
  | `MANDO_COMPUTERS` | `computers.json`, the list of computers |
  | `MANDO_DASHBOARD` | `dashboard.json`, the quick settings |
  | `MANDO_OUTPUT` | `output.json`, the chosen video output |
  | `MANDO_TLS` | the folder of the certificate authority (`serve --https`) |

- Do not run `install.sh` or `install.ps1` to test them: they create a
  service that stays. Test with a fake `HOME` and a stand-in `launchctl`
  or `systemctl`, as "Testing without touching the screen" in `AGENTS.md`
  describes.
- A write that changes what the screen shows or plays needs the yes of
  the person sitting at it, for that test.

## Branches and pull requests

Nothing is committed to `main` directly. Every change goes through a
branch and a pull request.

1. Branch from an up-to-date `main`. Name the branch `type/short-words`,
   with the same types as commits: `feat/sound-follows-computer`,
   `fix/split-to-full`, `docs/contributing`.
2. Commit in small steps; every message follows the convention below.
3. Push the branch and open a pull request against `main`. Its title is
   a Conventional Commit too, because it becomes the commit on `main`.
4. In the description say what changed and why, and **what was verified
   and how**: *run* on a real monitor (which model, which system),
   *read* from the maker's program, or *inferred*. Say what was not run.
5. The pull request is squash-merged once the checks above pass and it
   has been reviewed. Delete the branch after.

GitHub checks every pull request, and `main` again after the merge: the
tests on macOS, Linux and Windows, the scripts, and a build for all five
targets. It refuses a title that is not a Conventional Commit.

## Updates of dependencies

Dependabot opens pull requests on Mondays: one for the small updates of
the crates, one for the actions of the workflows, and one for each new
major version of a crate. They go through the same checks as any other.
Read what changed in the dependency before merging: a crate becomes part
of a program that talks to people's monitors, and an action runs with
the rights of its workflow.

## Releases

Nobody tags or uploads by hand. After each merge, release-please updates
a pull request named "chore(main): release X.Y.Z" with the next version
and the notes, both made from the commit messages; that is why the
messages matter. Merging it makes the release and its files. Do not edit
the version in `Cargo.toml` or `CHANGELOG.md` yourself. The whole of it
is in `docs/releases.md`.

One pull request does one thing. A new monitor, a new setting and a
page redesign are three pull requests.

## Commit messages

Commits follow [Conventional Commits 1.0](https://www.conventionalcommits.org/en/v1.0.0/).
The hook in `.githooks/commit-msg` refuses a message that does not.

```
type(scope): what the change does

Why it was needed, and what was verified (optional body).

BREAKING CHANGE: what stops working (optional footer)
```

- **First line**: at most 72 characters, lower-case start, imperative
  ("add", not "added"), no full stop.
- **Type**, one of:

  | Type | Use it for |
  | --- | --- |
  | `feat` | something the user can now do |
  | `fix` | a bug |
  | `docs` | `docs/`, `README.md`, `AGENTS.md`, this file |
  | `refactor` | a change of structure with the same behavior |
  | `perf` | faster, same behavior |
  | `test` | tests only |
  | `build` | `Cargo.toml`, dependencies, the installers' build step |
  | `ci` | automated checks |
  | `style` | whitespace and layout of code |
  | `chore` | anything else that changes no behavior |
  | `revert` | undoing an earlier commit |

- **Scope**, optional, says where: `page`, `cli`, `server`, `ddc`,
  `philips` (or another monitor's folder), `macos`, `linux`, `windows`,
  `install`, `tools`.
- **A breaking change** (an option, route or word of the command line
  that stops working) has `!` before the colon and a `BREAKING CHANGE:`
  footer.

```
feat(page): show the sound on the picture that plays it
fix(philips): send the layout whole when going from split to full
feat(install)!: replace --lan with --bind host|lan|all
docs: mark the sound write as never run
```

To check a branch's commits before pushing:

```
.githooks/commit-msg --range main..HEAD
```

## What a change must bring with it

- **A test** for any new sequence of writes, against the made-up monitor
  the unit tests use. `cargo test` must not need a real one.
- **The docs**: `docs/status.md` when something moves between *run*,
  *read* and *inferred*; `docs/architecture.md` for a new command, route
  or part of the page; the monitor's own page for a new setting.
- **The evidence** for a vendor command: where the monitor lists the code
  and where the maker's program names it, or that it was run on that
  exact model with its owner present. A command without one of those is
  not merged.
- **The platform truth**: Windows compiles and was never run; Linux ran
  on two boards. If your change is the first to run somewhere, say so and
  update `docs/platforms.md`.

## Where to start

- Another monitor: `docs/adding-a-monitor.md`.
- Anything else: the table "Where to go for a task" in `AGENTS.md`.

Never commit the configuration folder, certificate keys, or anything
copied out of a maker's program beyond the names and values the evidence
files already hold.
