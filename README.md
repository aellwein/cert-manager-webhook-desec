[![Artifact Hub](https://img.shields.io/endpoint?url=https://artifacthub.io/badge/repository/cert-manager-webhook-desec)](https://artifacthub.io/packages/helm/cert-manager-webhook-desec/cert-manager-webhook-desec)
[![License](https://img.shields.io/github/license/aellwein/cert-manager-webhook-desec)](https://github.com/aellwein/cert-manager-webhook-desec/blob/main/LICENSE)
[![codecov](https://codecov.io/gh/aellwein/cert-manager-webhook-desec/branch/main/graph/badge.svg?token=uJJym9VjEr)](https://codecov.io/gh/aellwein/cert-manager-webhook-desec)
[![OpenSSF Best Practices](https://www.bestpractices.dev/projects/18251/badge)](https://www.bestpractices.dev/projects/18251)
[![OpenSSF Scorecard](https://api.scorecard.dev/projects/github.com/aellwein/cert-manager-webhook-desec/badge)](https://scorecard.dev/viewer/?uri=github.com/aellwein/cert-manager-webhook-desec)
[![GitHub release (latest SemVer)](https://img.shields.io/github/v/release/aellwein/cert-manager-webhook-desec)](https://github.com/aellwein/cert-manager-webhook-desec/releases/latest)

# cert-manager-webhook-desec

A [cert-manager](https://cert-manager.io) webhook that solves [ACME DNS-01
challenges](https://cert-manager.io/docs/configuration/acme/dns01/) for domains hosted at
[deSEC](https://desec.io).

## Quick start

1. Create a token in the deSEC web interface, or with the
   [token API](https://desec.readthedocs.io/en/latest/auth/tokens.html). A token that can only write the
   `_acme-challenge` RRsets of your zones is enough. Then create a secret with it in the `cert-manager`
   namespace:

   ```sh
   kubectl create secret generic desec-secret -n cert-manager --from-literal=api-token=<api-token>
   ```

   See [Getting started](docs/getting-started.md).

2. Install the webhook with Helm:

   ```sh
   helm install webhook-desec oci://ghcr.io/aellwein/cert-manager-webhook-desec/cert-manager-webhook-desec \
     --namespace cert-manager
   ```

3. Configure an `Issuer` or `ClusterIssuer` that uses the `com.desec.webhook` group and the `desec`
   solver. See [Getting started](docs/getting-started.md#3-configure-an-issuer).

## Documentation

- [Getting started](docs/getting-started.md): install, first Issuer, first certificate.
- [Configuration](docs/configuration.md): secret key, Issuer fields, Helm chart values.
- [Development](docs/development.md): build, test, and release.
- [Release notes](CHANGELOG.md): what changed in each release.

All documentation is in [docs](docs/README.md). To contribute, see [CONTRIBUTING.md](CONTRIBUTING.md).
To report a vulnerability, see [SECURITY.md](SECURITY.md); do not open a public issue for it.

## Supported platforms

Release images are published as multi-architecture images for:

- linux/amd64
- linux/arm64
- linux/arm/v7
- linux/s390x
- linux/ppc64le
- linux/riscv64

## Disclaimer

I am in no way affiliated or associated with deSEC and this project is done in my spare time.

## License

[Apache 2.0 License](LICENSE)
