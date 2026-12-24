<!--
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 12:21:44.588114
+ Revised: 	2026/12/24 12:21:44.588114
-->

# Contributing

Thank you for your interest in contributing.

---

## Table of Contents

- [Code of Conduct](#code-of-conduct)
- [Reporting Bugs](#reporting-bugs)
- [Suggesting Features](#suggesting-features)
- [Submitting Changes](#submitting-changes)
- [Code Style](#code-style)
- [Commit Style](#commit-style)
- [License](#license)

---

## Code of Conduct

Treat everyone with respect. Harassment, discrimination, personal attacks, and bad-faith participation are not acceptable.
Discuss ideas and technical decisions constructively, and respect people's privacy.
For conduct concerns or reports unsuitable for public discussion, contact the maintainer using the Founder's Email field in [CONTRIBUTORS](CONTRIBUTORS).

---

## Reporting Bugs

Open an issue on [GitHub](https://github.com/Ran-n/selkar-backend/issues) or [GitLab](https://gitlab.com/Ran-n/selkar-backend/-/issues)
containing:

- A clear, specific title
- Steps to reproduce the problem
- Expected behavior and actual behavior
- Your operating system and how you ran Selkar (commit and command)
- Relevant logs or screenshots, with credentials and private project information removed

Search existing reports first and link related issues across mirrors.

---

## Suggesting Features

Describe the problem, your proposed solution, and alternatives you considered.
Proposals that contradict an accepted [design decision](docs/design-decisions.md) should explain why that decision
should change.

---

## Submitting Changes

1. Fork the repository and clone your fork.
2. Create a focused branch from `main`.
3. Make the change, update the relevant documentation, and run the checks under [Code Style](#code-style).
4. Prepare the changelog when preparing the commit, then commit using the style below.
5. Open a pull request against `main`.
6. Describe why the change is needed, its behavior or documentation impact, and how you verified it.

Keep each pull request focused on one concern, and include tests with any code change.
Do not include credentials, private configuration, or unrelated generated files.

---

## Code Style

Run `bash packaging/ci.sh` before a pull request; it fails on any warning. Clippy enforces these limits (`clippy.toml`):

- A function has at most 40 code lines, at most 4 parameters, and no `bool` parameters.
- A struct has at most 3 bools; nesting is at most 3 blocks deep inside a method.
- A module with children is `foo.rs` beside a `foo/` folder, never `foo/mod.rs`.
- A source file over 200 lines is reviewed for a split.

When a limit truly doesn't fit, write the exception beside the code with its reason:
`#[expect(clippy::too_many_lines, reason = "…")]`. `#[allow]` is refused.

### Tests

Every change comes with tests. [docs/development.md](docs/development.md) says how to run them.

---

## Commit Style

Use a bracketed prefix in the title and a Conventional Commits body.

| Title prefix | Conventional Commits type | Purpose |
| --- | --- | --- |
| `[A]` | `feat` | Add a feature |
| `[R]` | `refactor` | Restructure existing code |
| `[F]` | `fix` | Fix a defect |
| `[D]` | `docs` | Change documentation |
| `[T]` | `test` | Add or change tests |
| `[C]` | `chore` | Maintain repository tooling or configuration |
| `[P]` | `perf` | Improve performance |
| `[B]` | `build` | Change builds or dependencies |
| `[S]` | `style` | Change formatting or code style |

Rules:

- Use the bracketed prefix in the title; do not replace it with a Conventional Commits prefix.
- Use a lowercase imperative verb in the Conventional Commits body; scope is optional.
- Identify breaking changes with `feat!` / `fix!` in the body or a `BREAKING CHANGE:` footer.
- Never add a `Co-Authored-By` line.
- Update [CHANGELOG.md](CHANGELOG.md) in the same commit ([Keep a Changelog](https://keepachangelog.com/en/1.1.0/)).

Example:

```text
[D] Document the health route

docs: describe the health answer in the api reference
```

---

## License

Contributions are governed by the [PayBack License (PBL) v2.1](LICENSE).
Personal and non-commercial use is free; commercial use is subject to its revenue-sharing terms.

Contributing does not transfer your copyright. Non-trivial contributions may entitle you to revenue sharing,
subject to listing in [CONTRIBUTORS](CONTRIBUTORS) and the license's quorum-vote process.
