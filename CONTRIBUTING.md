# Contributing

Thanks for looking. This is a small project with strong opinions, most of which are written down,
so the fastest way to make a change that lands is to read the reasoning first.

## Before you start

- **[docs/RUST.md](docs/RUST.md)** explains how the pieces fit and, more usefully,
  ends with a section called *Things that look wrong but are not*. Several of the odder decisions
  here are deliberate and already have a paragraph explaining why.
- For anything visual, the design language comes from the
  [`fate-brand`](https://github.com/VagueDustin/fate-brand) repository. See
  [Design rules](#design-rules).

For a change of any size, open an issue first. It is easier to agree on an approach than to unpick
a finished branch.

## Building

```bash
cargo run -p fate-app -- --demo      # an invented house, so nothing real is touched
cargo test --workspace
cargo clippy --workspace --all-targets --features fate-app/shots -- -D warnings
```

Full detail in [docs/BUILDING.md](docs/BUILDING.md).

## Code conventions

`cargo fmt` covers the mechanical parts, and clippy's warnings fail the build. The rest:

- **Comments explain why, not what.** A comment restating the code is worse than none. A comment
  explaining why the obvious approach was rejected is worth a paragraph.
- **British spelling** in prose and in our own identifiers (`Colour`), except where a library or
  protocol forces otherwise (`slint::Color`, `color_temp`).

## Design rules

These are the ones that come up:

- **No colour literals outside `crates/fate-theme/src/defaults.rs`.** Everything else consumes semantic
  roles, through `Theme` in the `.slint` files.
- **The accent means interactive or brand.** Never status. Status uses the `status*` roles, and
  "live" is red. That is industry convention, not a branding decision.
- **Stay in one ornament tier.** FATE is *charted*. Ceremonial devices in a utility build read as
  noise; utility restraint in a ceremonial build reads as unfinished.
- **Honour reduced motion.** Every animation here is decorative, so there is never a reason not to.
- **Contrast is checked.** Body text must clear WCAG AA against the surface it sits on. The
  validator enforces it, and there is a test named after the one time the house style got it wrong.

`cargo test` runs the validator against every shipped theme.

## Accessibility

Not optional, and cheap if you do it as you go:

- Every control gets an `accessible-label`.
- Everything reachable by mouse must be reachable by keyboard, and must show a focus state.
- Give the keyboard somewhere to go when something closes. Slint drops the focus along with an element
  that is hidden.

## Tests

Add tests for logic, and try anything visible in the demo.

What has actually caught bugs here:

- Anything with arithmetic: placement, easing, contrast, colour parsing.
- Anything that parses a file somebody might hand-edit.
- Anything with a rule that is easy to state and easy to break silently, like "the compiled
  defaults and the shipped JSON must agree".

A test name should say what the behaviour is, not what the method is called:
`a_file_locked_for_a_moment_is_read_once_it_is_free`, not `test_read_3`.

## Commits and pull requests

- Present tense, imperative: *Fix the flyout margin on an auto-hidden taskbar*.
- One concern per commit where you can manage it.
- In the pull request, say what changed and **why the obvious alternative was not it**. That is the
  part a reviewer cannot reconstruct.
- Screenshots for anything visual, before and after if you are changing something that existed.

## Licence

By contributing you agree your work is released under the
[GNU Affero General Public License v3 or later](LICENSE), the same terms as the project.
