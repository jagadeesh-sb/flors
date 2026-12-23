# Releasing flors

flors is not released yet: nothing has been published to crates.io or PyPI. This page says
what a release publishes, what was checked on 24 Dec 2026, and the steps the owner takes.
The release workflow (`.github/workflows/release.yml`) and the wheels and sdist jobs of
`.github/workflows/ci.yml` have not run yet; they were checked with a YAML parser and with
actionlint 1.7.12 only.

## What a release publishes

| Where | What | From |
|---|---|---|
| crates.io | the crate `flors` | `crates/flors` |
| PyPI | the project `flors`: an sdist and four wheels (manylinux_2_28 x86_64, macOS arm64, macOS x86_64, Windows x86_64) | `crates/flors-py` |

`crates/flors-py` (the Rust side of the Python package) has `publish = false`: it goes to
PyPI inside the wheels, never to crates.io. On 24 Dec 2026 both names were free: the
crates.io API answered "crate `flors` does not exist" and `https://pypi.org/pypi/flors/json`
answered 404.

### The crate

The crate holds `build.rs`, the 42 source files under `src/`, the 130 definition files under
`dfn/`, `LICENSE`, `NOTICE`, `licenses/JTS-EDL-1.0.txt` and the repository's `README.md`. On
24 Dec 2026 `cargo package -p flors` printed
`Packaged 181 files, 1.1MiB (204.6KiB compressed)`; the `.crate` file was 209,478 bytes,
against the crates.io limit of 10 MB.

The tests and the three examples are left out. The tests need MODFLOW 6.8.2, its examples
folder and the FloPy references (`crates/flors/tests` is 3.4 MB), so they run from the
repository. cargo prints `ignoring test ...` and `ignoring example ...` warnings for them
when it packages the crate; they are expected.

`LICENSE`, `NOTICE` and `licenses/JTS-EDL-1.0.txt` are copies of the files at the
repository root, because cargo and maturin only package files inside the crate folder.
NOTICE points to the JTS text, and the Eclipse Distribution License asks that binaries
carry it, so the crate, the sdist and every wheel ship it (the wheel under
`flors-0.1.0.dist-info/licenses/`). `scripts/release_check.py` fails when a copy differs
from the root file or is left out of the crate's `include` list or the wheel's
`license-files`; CI runs it, with planted faults (`--self-test`).

### The Python package

One wheel per platform, tagged `cp310-abi3`, installs on CPython 3.10 and every newer
version; only 3.12 has been tested so far. The metadata says `requires-python = ">=3.10"`
and `numpy>=1.26`.

Why abi3 and not one wheel per Python version:

- PyO3 0.30.1 (in `Cargo.lock`) builds against the stable ABI from Python 3.9 up; its
  minimum supported version is 3.9.
- The `numpy` crate 0.30.0 (in `Cargo.lock`) compiles under `Py_LIMITED_API`; it only
  switches to opaque types for the free-threaded stable ABI (abi3t, Python 3.15t).
- With `abi3-py310` the wheel built, and the Python tests passed on it (below), so nothing
  in the bindings needs the full API.
- Four wheels are tagged for every CPython from 3.10, including versions not out yet;
  per-version wheels would need a new build for each Python release.

The floor is 3.10 and not 3.9 because Python 3.9 reached its end of life in October 2025;
numpy 2.5.5, the newest numpy on 24 Dec 2026, needs Python 3.12 or newer (its PyPI
metadata). Not built yet: wheels for free-threaded Python (3.13t, 3.14t), Linux arm64
and musllinux.

## What was checked on 24 Dec 2026

On Windows 11 with Rust 1.99.0 and 1.100.1, maturin 1.16.0 and Python 3.12.10:

- `cargo publish -p flors --dry-run`: packaged, verified (the crate built on its own) and
  stopped with `warning: aborting upload due to dry run`.
- `cargo doc -p flors --no-deps` with `RUSTDOCFLAGS="-D warnings"`: no warnings with both
  toolchains, and also when run inside the unpacked crate. docs.rs builds with a nightly
  toolchain, which was not tried.
- `maturin sdist` and `maturin build --release`: `flors-0.1.0.tar.gz` and
  `flors-0.1.0-cp310-abi3-win_amd64.whl`. `pip wheel` built a wheel from the sdist alone.
- The wheel installed into a fresh venv (pip took numpy 2.5.5 from PyPI), imported, and
  passed `scripts/smoke_wheel.py` and its five planted faults.
- The Python tests on the abi3 wheel: 212 passed under numpy 1.26.4 and 212 passed under
  numpy 2.5.5.

Not tried: the Linux and macOS wheels, any Python other than 3.12 (CI smoke-tests 3.10 and
3.15 once it runs), and the two workflows.

## What CI does with the wheels

On every pull request the `wheels` job builds the four wheels with PyO3/maturin-action
(pinned by commit, maturin 1.16.0, Rust 1.100.1) and the `sdist` job builds the sdist and a
wheel from it. Each wheel is installed on Python 3.10 and on Python 3.15 and smoke-tested:
`scripts/smoke_wheel.py` writes a small head file laid out as MODFLOW 6 writes it, reads
it with `flors.utils.HeadFile`, and requires the times, steps, shape and every bit written,
and `flors.__version__` equal to the installed version. Each of its five planted faults
must be reported. The wheels and the sdist are uploaded as artifacts of the run.

The required checks on `main` are still the two test jobs only; the wheel jobs can be made
required once they have passed.

## Steps for the owner

1. **PyPI trusted publisher.** Sign in at pypi.org, open Account settings, Publishing, and
   add a pending publisher (the project does not exist yet; the first upload creates it):
   PyPI project name `flors`, owner `jagadeesh-sb`, repository `flors`, workflow name
   `release.yml`, environment name `pypi`.
2. **GitHub environment.** In the repository settings, Environments, create `pypi`. Adding
   yourself as a required reviewer makes every PyPI upload wait for your approval, and a
   deployment rule for tags `v*` keeps other refs out.
3. **crates.io token.** Sign in at crates.io with GitHub, open Account Settings, API
   Tokens, and create a token with the scopes `publish-new` and `publish-update`, limited
   to the crate `flors`, with an expiry date. Add it in the repository settings, Secrets
   and variables, Actions, as `CARGO_REGISTRY_TOKEN`. To publish the crate by hand
   instead, run `cargo login` with the token and `cargo publish -p flors` from a clean
   checkout of the tag, and leave the secret unset (the `crates-io` job then fails with a
   message and changes nothing).
4. **Bump the version** in a pull request (0.1.0 is already set for the first release):
   `version` under `[workspace.package]` in `Cargo.toml` (the crate, the Python package
   and `flors.__version__` all take it from there), `version` in `CITATION.cff` (and a
   `date-released` line, which it does not have yet), the heading in `CHANGELOG.md`, and
   the version lines in `README.md`.
   Run `cargo check` so `Cargo.lock` follows. `python scripts/release_check.py --tag vX.Y.Z`
   must print `release files agree`.
5. **Merge** with CI green, including the wheels and sdist jobs.
6. **Tag** the merge commit on `main` and push the tag:

   ```sh
   git tag -a v0.1.0 -m "flors 0.1.0"
   git push origin v0.1.0
   ```

7. **Watch the Release run.** `check` compares the tag with the versions, `ci` runs the
   whole CI workflow (tests, wheels, sdist), `pypi` uploads the wheels and the sdist
   (after your approval, if step 2 asked for it), and `crates-io` publishes the crate.
   `crates-io` runs only after `pypi` has succeeded. If it fails after PyPI succeeded, fix
   the token and use "Re-run failed jobs". A version uploaded to PyPI or crates.io cannot be
   replaced, only yanked; the next fix gets a new version.

## Checklist before the first release

- [ ] The wheels and sdist jobs have passed on a pull request (they have not run yet).
- [ ] The PyPI pending publisher, the `pypi` environment and the `CARGO_REGISTRY_TOKEN`
      secret are set up (steps 1 to 3).
- [ ] `Cargo.lock` holds serde 1.0.229, which crates.io marks as yanked (`cargo package`
      warns about it). serde is used by the tests only, through `serde_json`; update it
      (`cargo update -p serde`) and rerun the tests.
- [ ] `docs/python.md` still names the wheel built before abi3
      (`flors-0.1.0-cp312-cp312-win_amd64.whl`); the abi3 wheel is
      `flors-0.1.0-cp310-abi3-win_amd64.whl`.
- [ ] `CHANGELOG.md`: replace "(unreleased)" with the date; `CITATION.cff`: add
      `date-released`; `README.md`: drop "Version 0.1.0 is not released yet" and the
      install-from-source steps once the packages are up.
- [ ] After publishing: `cargo add flors` and `pip install flors` work in an empty project,
      the crates.io page shows the README with working links and images (how crates.io
      resolves the README's relative links could not be confirmed before publishing), and
      docs.rs has built the documentation.
