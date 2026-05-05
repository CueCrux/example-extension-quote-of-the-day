# example-extension-quote-of-the-day

Reference Phase A community extension for the **CueCrux Crux daemon**.
Exposes a single tool — `ext.quote.daily(topic?: string) -> { quote, author }` —
over the standard external-tool wire protocol. Use it as a starting
template for your own community extensions.

## What this demonstrates

- Manifest schema (`crux.integration.v1`, `kind: external_tool`).
- Ed25519 manifest signing using a deterministic dev keypair.
- The HTTP wire contract the daemon's outbound dispatcher expects:
  request `{ tool, args, calling_passport_id, request_id }`,
  response `{ result, fact_writes }`.
- The full operator install flow:
  add trusted key → install signed manifest → issue passport grant →
  test call.

## Layout

```
.
├── Cargo.toml
├── src/
│   ├── main.rs              # axum HTTP server (`quote-server`)
│   └── bin/
│       └── sign_manifest.rs # regenerates `manifest.json` (`sign-manifest`)
├── dev-keypair.json         # PUBLIC dev seed — safe to commit, unsafe in production
├── manifest.json            # the signed extension manifest the daemon installs
├── LICENSE                  # MIT
└── README.md
```

## Quick start

### 1. Build and run the extension

```bash
cargo run --bin quote-server
# → quote-of-the-day extension listening on http://127.0.0.1:8901
```

The server exposes:
- `POST /tools/call` — wire entry point the daemon dispatches to.
- `GET /healthz` — liveness.

### 2. (Optional) Re-sign the manifest

The repo ships `manifest.json` already signed by the dev keypair, so you
can skip this step. To regenerate it (e.g. after editing the manifest):

```bash
cargo run --bin sign-manifest
# → dev-key public:      …
# → dev-key fingerprint: p_…
# → Wrote manifest.json (~1.5 KB).
```

### 3. Install into your local Crux daemon

Open the Crux Console (default `http://127.0.0.1:14800/console`) and
navigate to **Extensions**.

**a. Add the dev key as a trusted signing key.**
Click **Trusted keys** and fill in:

| Field | Value |
| --- | --- |
| Passport fingerprint | `p_<from sign-manifest output>` |
| Trust tier | `LocallySigned` |
| Public key (hex) | `<from sign-manifest output>` |
| Added by | `quote-of-the-day-dev` |

**b. Install the manifest.**
Click **+ Install** and paste the contents of `manifest.json`.

> **Local HTTP shortcut.** The daemon blocks plain-HTTP outbound calls by
> default. The shipped manifest points at `http://127.0.0.1:8901/tools/call`
> for local development; set `CORECRUXD_EXTENSIONS_ALLOW_PLAIN_HTTP=1`
> when you start the daemon to allow it. In production, replace the
> endpoint with an `https://` URL.

**c. Issue a grant to a passport.**
Expand the installed extension row, click **+ Issue grant**, and fill in:

| Field | Value |
| --- | --- |
| Passport fpr | The fingerprint of the passport you want to grant access to (e.g. `personal-default` if you have an alias, or any `p_…` from the Passport panel). |
| Allowed tools | `ext.quote.daily` (or leave blank for all tools in the manifest). |
| Rate (per min) | `60` (or leave blank for default). |
| Read prefixes | leave blank. |
| Write prefixes | leave blank. |

**d. Test a call.**
In the same drawer, scroll to the **Tools** section, paste args
`{"topic":"refactor"}`, leave the passport fingerprint field blank
(falls back to the bound passport), and click **Test call**.

You should see a `{ result: { quote, author, … }, fact_writes: [] }` JSON
response inline.

## Without the console (raw curl)

If you'd rather drive everything through the API:

```bash
# Add the dev key (replace <admin-token> if your daemon uses bearer auth)
DAEMON=http://127.0.0.1:14800
curl -s -X POST $DAEMON/v1/extensions/keys \
  -H 'content-type: application/json' \
  -d "$(jq -n \
    --arg fpr "p_f99e2c4057e5b9c96d91c7dbafb78dbd" \
    --arg pub "651dff87282e5e5844a8f37db38669b2f9d5cdc377f7d72f92205fbb6351ca6e" \
    '{passport_fpr: $fpr, public_key_hex: $pub, trust_tier: "LocallySigned", added_by: "quote-of-the-day-dev"}')"

# Install the manifest
curl -s -X POST $DAEMON/v1/extensions/register \
  -H 'content-type: application/json' \
  -d "$(jq -n --slurpfile m manifest.json '{manifest: $m[0]}')"

# Issue a grant to the calling passport
curl -s -X POST $DAEMON/v1/extensions/ext.quote/grants \
  -H 'content-type: application/json' \
  -d '{"passport_fpr":"<your-passport-fpr>","allowed_tool_names":["ext.quote.daily"],"rate_limit_per_min":60}'

# Dispatch
curl -s -X POST $DAEMON/v1/extensions/ext.quote/tools/ext.quote.daily/invoke \
  -H 'content-type: application/json' \
  -d '{"args":{"topic":"refactor"},"passport_fpr":"<your-passport-fpr>"}'
```

## Wire contract recap

The daemon's outbound dispatcher POSTs to your `external_tool_endpoint`:

```http
POST /tools/call HTTP/1.1
Content-Type: application/json
[Authorization: Bearer <decrypted secret>]   # only if `auth_shared_secret_id` set

{
  "tool": "ext.quote.daily",
  "args": { "topic": "refactor" },
  "calling_passport_id": "p_…",
  "request_id": "req-…"
}
```

Your endpoint MUST respond `200 OK` with:

```json
{
  "result": <any JSON value>,
  "fact_writes": []
}
```

`fact_writes` is an OPTIONAL array of `{entity, key, value, confidence}`
entries the extension proposes the daemon persist. The daemon validates
each one against the calling passport's grant scopes before storing —
entries that fall outside the grant are dropped (and reported in the
dispatch outcome, but never reach the fact store).

## Forking this repo

If you want to publish your own extension based on this template:

1. Change `dev-keypair.json`'s `signing_key_seed_hex` to a new random
   32-byte hex string (e.g. `head -c 32 /dev/urandom | xxd -p -c 64`).
2. Update `manifest.json`'s `id`, `name`, `summary`, `external_tool_endpoint`,
   and the `tools[]` array — then rerun `cargo run --bin sign-manifest`.
3. Implement the new tool surface in `src/main.rs`.
4. Replace `LICENSE` if you're not using MIT.

## Licence

MIT — see [`LICENSE`](LICENSE). The dev keypair seed in `dev-keypair.json`
is **public** and reproducible from a label; do not use it to sign
production manifests.
