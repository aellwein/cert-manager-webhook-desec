# Contributing

Thank you for your interest in cert-manager-webhook-desec. This page describes how to propose a
change.

## Reporting bugs and requesting features

Open an issue on GitHub. Include the webhook version (image tag or commit), the Kubernetes and
cert-manager versions, the chart version, and the smallest configuration that shows the problem.
Remove the deSEC API token before you post anything.

For security problems, do not open a public issue. Follow [SECURITY.md](SECURITY.md) instead.

## Building and testing

The webhook is a Go module. Use the Go version in `go.mod`:

```sh
go vet ./...     # static checks
go test ./...    # unit tests
go build ./...   # compile everything
```

The unit tests do not need network access or a deSEC account. The integration tests in
`desec_integration_test.go` run against the live deSEC API. They are skipped unless both
`DESEC_API_TOKEN` and `DESEC_TEST_DOMAIN` are set. Keep the token in your shell environment and out of
the repository.

## Requirements for a change

- **Vet the code.** CI runs `go vet ./...` and fails on vet findings.
- **Keep the tests passing.** Run `go test ./...` before you push. CI runs the same tests on every pull
  request.
- **Add tests for behavior changes.** A change to how the secret is read or how records are written needs
  a unit test with the fake deSEC server in `desec_fake_test.go`.
- **Add a fuzz test for a decoder change.** A change to how deSEC responses are decoded should extend the
  fuzz tests in `desec_response_fuzz_test.go`.
- **Keep the scope small.** One pull request should contain one logical change.
- **Describe the change.** Write a short commit message that says what changed and why.
- **Update the docs.** If a change affects the secret key, the Issuer configuration, or the chart values,
  update the README and the chart README in the same pull request.

## Pull requests

1. Create a branch from `main`.
2. Make the change, with tests and documentation where needed.
3. Open a pull request against `main`.
4. The code owner (see [CODEOWNERS](.github/CODEOWNERS)) reviews the pull request. All required checks
   must pass before it is merged.

## Licensing

By contributing, you agree that your contribution is released under the
[Apache 2.0 License](LICENSE).
