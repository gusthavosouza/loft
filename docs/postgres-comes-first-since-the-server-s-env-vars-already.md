Postgres comes first, since the server's env vars already point at it. Then the two jobs, then the UI. The order:

1. **Postgres**, if you haven't made it yet (runbook step 3).
2. **Schema job** (step 6). After it runs, the server starts.
3. **Namespace job** (step 7).
4. **UI** (step 8).
5. **AppointmentAPI settings** (step 9).

## 1. Postgres
Azure Database for PostgreSQL flexible servers → Create:
- **Basics:**
  - Name `psql-dineout-temporal-qa`, resource group `rg-temporal-qa`, the same region.
  - Version **16**, workload type Development.
  - Configure server: **Burstable `Standard_B1ms`**, 32 GiB with autogrowth on, high availability **Disabled**, backups 7 days.
  - Authentication: **PostgreSQL authentication only**, admin `temporaladmin`, a random password of at least 32 characters with no `@ : / ?`.
- **Networking:** **Private access (VNet integration)** → `vnet-temporal-qa` / `snet-postgres`, and a new private DNS zone.
- **After it's created:**
  - In Key Vault `kv-dineout-temporal-qa` → Secrets → add `temporal-postgres-password` with that password.
  - Server parameters: check that `require_secure_transport` is **ON**, and tick **BTREE_GIN** in `azure.extensions`, then Save.

## 2. Schema job: `caj-temporal-schema`
Container Apps → **Jobs** → Create:
- **Basics:** environment `cae-temporal-qa`, trigger **Manual**, replica timeout **600**, retry limit **0**.
- **Container:**
  - Image `temporalio/admin-tools:1.32.2` (Docker Hub, public), development stack Generic, **0.5 CPU / 1 Gi**.
  - Command override `/bin/sh`.
  - Arguments `-c`, then this whole script as one argument:

```sh
set -eu
for db in temporal temporal_visibility; do
  temporal-sql-tool --tls --db "$db" create-database --defaultdb postgres \
    || echo "create-database $db: not created (it already exists on a re-run)"
done
temporal-sql-tool --tls --db temporal setup-schema -v 0.0
temporal-sql-tool --tls --db temporal update-schema --schema-name postgresql/v12/temporal
temporal-sql-tool --tls --db temporal_visibility setup-schema -v 0.0
temporal-sql-tool --tls --db temporal_visibility update-schema --schema-name postgresql/v12/visibility
echo "schema up to date"
```

- **After it's created:**
  - Identity: add `id-temporal-qa`.
  - Secrets: add `postgres-password` as the same Key Vault reference as on the server.
  - Env vars:
    - `SQL_PLUGIN=postgres12`
    - `SQL_HOST=psql-dineout-temporal-qa.postgres.database.azure.com`
    - `SQL_PORT=5432`
    - `SQL_USER=temporaladmin`
    - `SQL_PASSWORD` = secret ref `postgres-password`
- **Run now.** Check the console logs end with `schema up to date`. Then **restart `ca-temporal-server`**, and its revision should show Running.

## 3. Namespace job: `caj-temporal-namespace`
Jobs → Create:
- Environment `cae-temporal-qa`, manual trigger, timeout 300, retry limit 0.
- Image `temporalio/admin-tools:1.32.2`, **0.25 CPU / 0.5 Gi**.
- Env var `TEMPORAL_ADDRESS=<server-fqdn>:7233`. `<server-fqdn>` is the server's Application Url without `https://`.
- Command `/bin/sh`, arguments `-c` and:

```sh
set -eu
temporal operator cluster health
temporal operator namespace create --namespace multi-experience --retention 180d \
  || temporal operator namespace update --namespace multi-experience --retention 180d
temporal operator namespace describe --namespace multi-experience
```

- Run now. Check the logs show `SERVING` and a retention of `4320h0m0s`.

## 4. UI: `ca-temporal-ui`
Container Apps → Create:
- **Environment `cae-temporal-ui-qa`** (the external one, in `snet-cae-ui`). Create it here if needed: own VNet `vnet-temporal-qa` / `snet-cae-ui`, Virtual IP **External**.
- Image `temporalio/ui:2.58.1`, **0.25 CPU / 0.5 Gi**.
- Ingress **from anywhere**, transport Auto, port **8080**. Scale min 1, max 1.
- Env vars:
  - `TEMPORAL_ADDRESS=<server-fqdn>:7233`
  - `TEMPORAL_UI_PORT=8080`
  - `TEMPORAL_DEFAULT_NAMESPACE=multi-experience`
  - `TEMPORAL_CORS_ORIGINS=https://<ui-fqdn>`
  - `TEMPORAL_DISABLE_WRITE_ACTIONS=true`
- **Login:** Authentication → Add identity provider → **Microsoft** → existing app `Temporal UI (QA)` → **Require authentication**, unauthenticated requests get an HTTP 302 redirect.
- Check: in a private browser window, the UI sends you to the Microsoft login.

Send me any error from the schema job's logs. That's the step most likely to trip on TLS or the network.

---

_From Loft's Saved: [Postgres comes first, since the server's env vars already point at it. Then the…](https://gustavos-mac-mini.tail79b865.ts.net/saved/3)._
