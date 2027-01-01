# Changelog

All notable changes to cert-manager-webhook-desec are listed here, newest first. Each release is also
published on the [GitHub releases page](https://github.com/aellwein/cert-manager-webhook-desec/releases).

## 0.2.3

- **Fixed:** the API server no longer logs an error for the group of the webhook. The webhook answers
  `/openapi/v2`, and puts every authenticated user into `system:authenticated`. Update of `cert-manager-webhook`
  to 0.1.2.

## 0.2.2

- **Fixed:** namespaces of a cluster with this webhook can be deleted again. The webhook did not answer `/apis`,
  so the API server took its group for stale (`NamespaceDeletionDiscoveryFailure`). Update of
  `cert-manager-webhook` to 0.1.1.

## 0.2.1

- **Changed:** the images for amd64, arm64, arm/v7 and ppc64le are based on `distroless/static`, as their binaries
  are static. They no longer carry libraries that the webhook never used, which security scans reported.

## 0.2.0

- **Changed:** the webhook is rewritten in Rust, on top of the `cert-manager-webhook` library. The chart, the
  solver configuration and the images' platforms stay the same.
- **Changed:** the names of the solver config fields are case-sensitive.
- **Changed:** the images of all platforms are based on `distroless/cc`.
- **Fixed:** challenges for the same name that run at the same time no longer overwrite each other's value.

## 0.1.3

- **Changed:** the release chart is signed with GPG and attached to the GitHub release as a `.tgz` and `.tgz.asc` pair.
- **Added:** a contributing guide, documentation pages, and this changelog.
- **Added:** a codecov coverage job in CI, and more unit tests for the deSEC client and the solver's secret handling. Statement coverage is 92.3%.

## 0.1.2

- **Added:** optional `secretKey` in the solver config to choose the secret key that holds the deSEC token.
  The default is `api-token`, so existing setups are unchanged.
- **Changed:** Go toolchain updated to 1.27.5, along with dependencies and indirect dependencies.

## 0.1.1

- **Changed:** Kubernetes client and transitive dependencies updated.
- **Documentation:** the README lists the supported release platforms.

## 0.1.0

First release.

- **Added:** DNS-01 challenges via the deSEC RRset API. `Present` adds the `_acme-challenge` TXT value to
  the RRset, and `CleanUp` removes only its own value and deletes the RRset when it is empty.
- **Added:** the API token is read from the secret referenced by the solver config (key `api-token`).
- A deSEC API token with write access to the `_acme-challenge` RRsets of the zones it manages is required.
