<!--
+ Authors: 	Ran# <ran.hash@proton.me>
+ Created: 	2026/12/24 17:08:58.770294
+ Revised: 	2026/12/24 17:56:02.305742
-->

# Deploying the server

[README](../README.md) · [API](api.md) · [Development guide](development.md) · **Deployment** · [Design decisions](design-decisions.md)

The service runs as a systemd unit on a small Linux server, behind a tunnel, beside PostgreSQL 17, and serves the web app
too. This guide holds no host names or addresses: whoever deploys knows their own.

## Releases

A `v<version>` tag runs `.github/workflows/release.yml`: the deploy scripts' tests, then a static binary for `x86_64` and
one for `aarch64`, named `selkar-backend-<version>-linux-<arch>-portable`, each with a BLAKE3 `.b3`, in a draft release.
The maintainer checks each one (`b3sum --check`, `gh attestation verify`), signs it with Selkar's release key from the
app's repository (`selkar-sign`), and publishes the draft with the `.minisig` files, on GitHub and on GitLab.

`packaging/linux/release-key.pub` holds that key's public half. `bash packaging/ci.sh build` makes the same binary on a
Linux machine with `musl-tools` and `b3sum`.

## First set-up on the server

As root, once:

```sh
apt-get install --yes minisign b3sum curl python3
useradd --system --home-dir /nonexistent --shell /usr/sbin/nologin selkar_backend
install -d -o selkar_backend -g selkar_backend -m 0700 /var/backups/selkar-backend
install -d -m 0750 -g selkar_backend /etc/selkar-backend
sudo -u postgres createuser selkar_backend
sudo -u postgres createdb --owner selkar_backend selkar_backend
cat > /etc/selkar-backend/env <<'END'
SELKAR_DATABASE_URL=postgres:///selkar_backend?host=/var/run/postgresql
SELKAR_LISTEN=127.0.0.1:8093
SELKAR_SITE_DIR=/opt/selkar-site/current
END
chmod 0640 /etc/selkar-backend/env && chgrp selkar_backend /etc/selkar-backend/env
```

The service and its backups connect over the local socket as the system user `selkar_backend`, so no password is stored.
If port 8093 is taken, pick another and name it when deploying:
`SELKAR_DEPLOY_HEALTH='curl -fsS --max-time 3 -o /dev/null http://127.0.0.1:<port>/api/v1/health'`. Keep it a loopback
address: the client's address is taken from `CF-Connecting-IP`, which only the tunnel may set.

For pushes, put the Firebase service account file (development guide, "Pushes to phones") at
`/etc/selkar-backend/firebase.json`, owned by `root:selkar_backend` with mode 0640, and add
`SELKAR_FIREBASE_CREDENTIALS=/etc/selkar-backend/firebase.json` to the settings.

## Deploying

From your computer, with each file's `.b3` and `.minisig` beside it:

```sh
packaging/linux/deploy.sh --host <ssh host> --binary selkar-backend-<version>-linux-<arch>-portable
packaging/linux/deploy-site.sh --host <ssh host> --zip selkar-<version>-web.zip
```

Both check the BLAKE3 sum and the signature on the server first. `deploy.sh` installs the binary beside the old one with
its units and `backup.sh`, switches, restarts, and waits up to 30 s for `/api/v1/health`; if that doesn't answer it puts
the previous release back. `deploy-site.sh` unpacks the web app beside the old one and switches; the service reads it at
once. Both keep the release before and delete older ones.

The first time, then enable the units: `systemctl enable --now selkar-backend selkar-backend-backup.timer`.

## Migrations

The tables are brought up to date at start-up, and going back a release doesn't undo that. So a migration must leave
tables the release before it still works on: add tables, and columns that are nullable or have a default; remove or
rename in two releases.

## The first admin

Sign up in the app, then on the server:

```sh
systemd-run --quiet --pipe --wait --uid selkar_backend --property EnvironmentFile=/etc/selkar-backend/env \
    /opt/selkar-backend/current/selkar-backend grant-admin <email>
```

## Backups

`selkar-backend-backup.timer` runs `backup.sh` every night: a dump of the service's own database into
`/var/backups/selkar-backend`, mode 0600, the newest 14 kept. A failed dump fails the unit, so `systemctl --failed` shows
it. To look at one in a scratch database:

```sh
sudo -u postgres createdb selkar_restore
sudo -u postgres pg_restore --dbname selkar_restore /var/backups/selkar-backend/selkar-backend-<stamp>.dump
```

## Public names

- **`selkar.<domain>`** is the web app and its `/api`. It is one level deep, so Cloudflare's free certificate covers it:
  an ingress rule on the tunnel, above its catch-all, to `http://127.0.0.1:8093`.
- **`api.selkar.<domain>`** is what the desktop and Android apps ask. Two levels need a certificate of their own, which a
  Workers custom domain has at no charge: the Worker in `packaging/cloudflare/worker.js` forwards every request to the
  name in its variable `TUNNEL_HOST`, the one above. The client's address still arrives in `CF-Connecting-IP`.

Turn off caching for `/api/*` on both.
