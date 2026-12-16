# Getting started

This page installs the webhook into a cluster that already runs cert-manager, and configures one
Issuer that uses it. For every field, see [Configuration](configuration.md).

## Prerequisites

- A Kubernetes cluster with [cert-manager](https://cert-manager.io/docs/installation/) installed.
- Helm 3.
- A deSEC account with a token for the zone. Create the token in the deSEC web interface, or with the
  [token API](https://desec.readthedocs.io/en/latest/auth/tokens.html). A token that can only write the
  `_acme-challenge` RRsets of your zones is enough.

## 1. Create the secret

The webhook reads the token from a Kubernetes secret in the cert-manager namespace. The secret is read on
every challenge, so you do not need to restart anything after you change the token.

```sh
kubectl create secret generic desec-secret -n cert-manager \
  --from-literal=api-token=<api-token>
```

## 2. Install the webhook

```sh
helm install webhook-desec oci://ghcr.io/aellwein/cert-manager-webhook-desec/cert-manager-webhook-desec \
  --namespace cert-manager
```

The chart installs into the `cert-manager` namespace and uses the group name `com.desec.webhook` by
default. Check the rollout:

```sh
kubectl get pods -n cert-manager
```

## 3. Configure an Issuer

Create an `Issuer` or `ClusterIssuer` that uses the webhook solver. This example assumes the secret is
called `desec-secret` and lives in the `cert-manager` namespace:

```yaml
apiVersion: cert-manager.io/v1
kind: Issuer   # or ClusterIssuer
metadata:
  name: desec-issuer
  namespace: cert-manager
spec:
  acme:
    server: https://acme-v02.api.letsencrypt.org/directory
    email: you@example.com
    privateKeySecretRef:
      name: desec-issuer-account-key
    solvers:
      - dns01:
          webhook:
            groupName: com.desec.webhook
            solverName: desec
            config:
              secretRef: desec-secret
              secretNamespace: cert-manager
```

For the full DNS-01 setup, see the
[cert-manager DNS-01 documentation](https://cert-manager.io/docs/configuration/acme/dns01/).

## 4. Request a certificate

Request a certificate that uses the Issuer. Its challenge is answered by the webhook. The TXT records are
created under `_acme-challenge.<domain>` and removed after the check. If the certificate stays in
`Pending`, look at the cert-manager `Challenge` resource and the webhook logs:

```sh
kubectl describe challenges -A
kubectl get deploy -n cert-manager
kubectl logs -n cert-manager deploy/<webhook-deployment-name>
```

Use the deployment name from the `kubectl get deploy` output.
