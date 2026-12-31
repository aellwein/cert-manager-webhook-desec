# Development

This page is for people who want to change the webhook, run its tests, or build its image.

## Build and test

The webhook is a Go module. Use the Go version in `go.mod`:

```sh
go vet ./...     # static checks
go test ./...    # unit tests
go build ./...   # compile everything
```

The unit tests run against an in-memory fake of the deSEC API and need no network access or deSEC account.
The CI workflow in `.github/workflows/ci.yml` runs `go vet`, `go test -v`, and `go build` on every pull
request.

## Rust port

The webhook is being ported to Rust, on top of
[cert-manager-webhook](https://crates.io/crates/cert-manager-webhook). The sources are in `src`, and images
are built from them.

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

To run the challenge sequence against the live deSEC API, with the same variables as below:

```sh
DESEC_API_TOKEN=<api-token> DESEC_TEST_DOMAIN=example.com cargo test -- --ignored
```

## Fuzz tests

The decoding of deSEC responses is covered by fuzz tests in `desec_response_fuzz_test.go`. Each fuzz test
runs its seed inputs during a normal `go test`. To explore more inputs, run the fuzzer for a while:

```sh
go test -run='^$' -fuzz='^FuzzDesecRRsetResponse$' -fuzztime=60s ./...
```

If the fuzzer finds an input that makes the decoder panic, it stores the input under `testdata/`. Fix the
code, and keep the stored input as a regression test.

## Integration tests

`desec_integration_test.go` runs against the live deSEC API. The tests are skipped unless both variables
are set:

```sh
DESEC_API_TOKEN=<api-token> DESEC_TEST_DOMAIN=example.com go test -run Integration -v ./...
```

The tests create and remove TXT records under `_acme-challenge.cert-manager-itest.<domain>` and do not
touch other records. Keep the token in your shell environment, not in the repository.

## Build the image

The image holds the Rust webhook. The reusable workflow `.github/workflows/build_image_for_arch.yml`
tests and builds the binary for each platform, packs them with `util/Dockerfile` into one image and pushes
it. During a release, the same workflow writes the image digest into `image.hash` in `values.yaml` before
the chart is published. The `main` branch keeps `image.hash` empty, so a chart installed from the source
uses `image.tag`.

For a test image of `develop`, run one of the `Build Image (branch:develop - ...)` workflows from that
branch:

```sh
gh workflow run build_develop_arm64_and_amd64.yml --ref develop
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
3. Run `go vet ./...` and `go test ./...` before you push.
4. Open a pull request. The code owner (see `.github/CODEOWNERS`) reviews it, and the checks must pass.

## Releasing

A release is a Git tag, for example `0.1.3`. Pushing a tag starts `.github/workflows/release.yml`. Check the
workflow run and the published image after the release.
