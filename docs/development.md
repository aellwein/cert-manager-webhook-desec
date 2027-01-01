# Development

This page is for people who want to change the webhook, run its tests, or build its image.

## Build and test

The webhook is written in Rust, on top of
[cert-manager-webhook](https://crates.io/crates/cert-manager-webhook). Use the latest stable toolchain:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

The tests run against in-memory fakes of the deSEC and Kubernetes APIs and need no network access or
deSEC account. The CI workflow in `.github/workflows/ci.yml` runs the three commands on every pull
request. `.github/workflows/audit.yml` checks the dependencies for known vulnerabilities every week.

## Integration test

One test runs against the live deSEC API. It is skipped unless it is asked for, and needs both variables:

```sh
DESEC_API_TOKEN=<api-token> DESEC_TEST_DOMAIN=example.com cargo test -- --ignored
```

It creates and removes TXT records under `_acme-challenge.cert-manager-itest.<domain>` and does not touch
other records. Keep the token in your shell environment, not in the repository.

## Build the image

The image holds the webhook. The reusable workflow `.github/workflows/build_binaries.yml` tests and builds
the binary for each platform, and checks that its image, made with `util/Dockerfile`, starts. CI runs it for
all platforms on every pull request. `.github/workflows/build_image_for_arch.yml` runs it too, then packs
the binaries into one image and pushes it. During a release, the same workflow writes the image digest into `image.hash` in `values.yaml` before
the chart is published. The `main` branch keeps `image.hash` empty, so a chart installed from the source
uses `image.tag`.

For a test image of a branch, run one of the `build_develop_*.yml` workflows from it. It pushes the image
tag `develop` and the chart `0.0.0-dev`:

```sh
gh workflow run build_develop_arm64_and_amd64.yml --ref <branch>
```

## Helm chart

The chart is in `charts/cert-manager-webhook-desec`. To check it locally:

```sh
helm lint charts/cert-manager-webhook-desec
helm template webhook-desec charts/cert-manager-webhook-desec --namespace cert-manager
```

The values are described in [Configuration](configuration.md#helm-chart-values).

## Making a change

1. Create a branch from `main`.
2. Make the change, and add or update tests for it.
3. Run the commands under [Build and test](#build-and-test) before you push.
4. Open a pull request. The code owner (see `.github/CODEOWNERS`) reviews it, and the checks must pass.

## Fuzz tests

The decoding of deSEC's answers, in `src/desec/wire.rs`, is covered by the fuzz targets in `fuzz/`. They need
a nightly toolchain and [cargo-fuzz](https://github.com/rust-fuzz/cargo-fuzz). For example:

```sh
cargo +nightly fuzz run rrset_response -- -max_total_time=60
cargo +nightly fuzz run api_error -- -max_total_time=60
```

The fuzzer stores an input that makes a target fail under `fuzz/artifacts/`. Fix the decoder, and add the
input to its tests.

## Releasing

A release is a Git tag, for example `0.2.0`. Pushing a tag starts `.github/workflows/release.yml`. Check the
workflow run and the published image after the release.
