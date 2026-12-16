# Configuration

This page lists everything you can configure: the secret key, the Issuer fields, and the Helm chart
values. For a first install, follow [Getting started](getting-started.md).

## Secret

The webhook reads the deSEC token from a Kubernetes secret. The secret is read on every challenge, so
changes take effect without a restart.

By default the token is read from the key `api-token`. To use another key, set `secretKey` in the
Issuer config (see below).

A token that can only write the `_acme-challenge` RRsets of your zones is enough for the webhook.

## Issuer solver fields

The solver is set in the `dns01.webhook` stanza of an `Issuer` or `ClusterIssuer`:

| Field                    | Required | Meaning                                                               |
| ------------------------ | -------- | --------------------------------------------------------------------- |
| `groupName`              | Yes      | Must match the chart value `groupName` (default `com.desec.webhook`). |
| `solverName`             | Yes      | Must be `desec`.                                                      |
| `config.secretRef`       | Yes      | Name of the secret that holds the token.                              |
| `config.secretNamespace` | No       | Secret namespace; defaults to the Certificate's namespace.            |
| `config.secretKey`       | No       | Key in the secret that holds the token (default `api-token`).         |

Example with a custom key:

```yaml
            config:
                secretRef: desec-secret
                secretNamespace: cert-manager
                secretKey: token
```

## Helm chart values

Set values with `--set key=value` or a values file. The chart lives in `charts/cert-manager-webhook-desec`.
The most common values:

| Value                            | Meaning (default)                                               |
| -------------------------------- | --------------------------------------------------------------- |
| `groupName`                      | API group name, must match solvers (`com.desec.webhook`)        |
| `certManager.namespace`          | Namespace of cert-manager (`cert-manager`)                      |
| `certManager.serviceAccountName` | Service account of cert-manager (`cert-manager`)                |
| `image.repository`               | Container image (`ghcr.io/aellwein/cert-manager-webhook-desec`) |
| `image.tag`                      | Image tag, used while `image.hash` is empty (`0.0.0`)           |
| `image.hash`                     | Image digest, set at release; overrides `tag` (empty)           |
| `image.pullPolicy`               | Image pull policy (`IfNotPresent`)                              |
| `service.port`                   | Port of the webhook service (`443`, type `ClusterIP`)           |
| `resources`                      | CPU and memory requests and limits (not set)                    |
| `nodeSelector`                   | Node selector for the pod (empty)                               |
| `tolerations`                    | Tolerations for the pod (empty)                                 |
| `affinity`                       | Affinity rules for the pod (empty)                              |
| `deploymentAnnotations`          | Annotations on the Deployment, not its pods (empty)             |

The chart sets a hardened pod and container security context: non-root user, a read-only root file
system, all capabilities dropped, and privilege escalation disabled. Change these only if you know why.

Example, with a memory limit:

```sh
helm upgrade webhook-desec oci://ghcr.io/aellwein/cert-manager-webhook-desec/cert-manager-webhook-desec \
  --namespace cert-manager \
  --set resources.limits.memory=128Mi
```

## Environment variables

The webhook reads one environment variable, `GROUP_NAME`. The chart sets it from `groupName`. You do not
need to set it yourself when you install with the chart.

