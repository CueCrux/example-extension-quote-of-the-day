// Deterministic manifest-signing helper for the Phase A example extension.
//
// Reads `dev-keypair.json` (the public dev seed checked into this repo),
// derives the Ed25519 signing key, builds the canonical signing payload
// matching `crux-integrations::IntegrationManifest::signing_payload`, signs
// it, and writes the resulting manifest to `manifest.json`.
//
// Anyone forking this repo should change `signing_key_seed_hex` (or the
// label that produced it) before publishing — the seed in this file is
// public.

use std::path::Path;

use base64::Engine as _;
use ed25519_dalek::{Signer as _, SigningKey};
use serde::{Deserialize, Serialize};

const INTEGRATION_SCHEMA_V1: &str = "crux.integration.v1";

// ── Manifest schema (mirrors crux-integrations::IntegrationManifest) ─────

#[derive(Debug, Serialize, Deserialize)]
struct IntegrationEntry {
    kind: String,
    path: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct NetworkAccess {
    #[serde(default)]
    allowed_hosts: Vec<String>,
    #[serde(default)]
    requires_user_token: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct DataAccess {
    #[serde(default)]
    tenant_scopes: Vec<String>,
    #[serde(default)]
    content_preview: bool,
    #[serde(default)]
    private_facts: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct SafetyPolicy {
    sandbox: String,
    max_runtime_ms: u64,
    max_output_bytes: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct ManifestHashes {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    manifest: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    bundle: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SignatureEnvelope {
    alg: String,
    passport_fpr: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    public_key_hex: Option<String>,
    sig: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct ExternalToolDefinition {
    name: String,
    description: String,
    input_schema: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    auth_shared_secret_id: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct IntegrationManifest {
    schema: String,
    id: String,
    name: String,
    version: String,
    publisher_passport_fpr: String,
    summary: String,
    entry: IntegrationEntry,
    #[serde(default)]
    capabilities: Vec<String>,
    #[serde(default)]
    network: NetworkAccess,
    data_access: DataAccess,
    safety: SafetyPolicy,
    #[serde(default)]
    hashes: ManifestHashes,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    signature: Option<SignatureEnvelope>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    external_tool_endpoint: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tools: Vec<ExternalToolDefinition>,
}

// Field-order MUST match crux-integrations::ManifestSigningPayload exactly,
// since the daemon's verifier rebuilds the same struct and serialises it
// with serde_json::to_vec — declaration order is the wire order.
#[derive(Debug, Serialize)]
struct ManifestSigningPayload<'a> {
    schema: &'a str,
    id: &'a str,
    name: &'a str,
    version: &'a str,
    publisher_passport_fpr: &'a str,
    summary: &'a str,
    entry: &'a IntegrationEntry,
    capabilities: &'a [String],
    network: &'a NetworkAccess,
    data_access: &'a DataAccess,
    safety: &'a SafetyPolicy,
}

#[derive(Debug, Deserialize)]
struct DevKeypair {
    signing_key_seed_hex: String,
    passport_fpr_label: String,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let keypair_path = Path::new("dev-keypair.json");
    let keypair: DevKeypair = serde_json::from_slice(&std::fs::read(keypair_path)?)?;
    let seed: [u8; 32] = hex::decode(&keypair.signing_key_seed_hex)?
        .try_into()
        .map_err(|_| "signing_key_seed_hex must be 32 bytes hex")?;
    let signing_key = SigningKey::from_bytes(&seed);
    let verifying_key = signing_key.verifying_key();
    let public_key_hex = hex::encode(verifying_key.to_bytes());

    // Fingerprint is BLAKE3(public_key)[..16] hex, prefixed with `p_` —
    // matches `crux-integrations::signing::fingerprint_from_public_key`.
    let h = blake3::hash(&verifying_key.to_bytes());
    let fpr = format!("p_{}", hex::encode(&h.as_bytes()[..16]));

    println!("dev-key public:      {public_key_hex}");
    println!("dev-key fingerprint: {fpr}");
    println!("dev-key label:       {}", keypair.passport_fpr_label);

    let mut manifest = IntegrationManifest {
        schema: INTEGRATION_SCHEMA_V1.to_string(),
        id: "ext.quote".to_string(),
        name: "Quote of the day".to_string(),
        version: "0.1.0".to_string(),
        publisher_passport_fpr: fpr.clone(),
        summary: "Returns a programming-quote-of-the-day, optionally biased by a topic string.".to_string(),
        entry: IntegrationEntry {
            kind: "external_tool".to_string(),
            path: "external".to_string(),
        },
        capabilities: vec![],
        network: NetworkAccess::default(),
        data_access: DataAccess {
            tenant_scopes: vec!["selected".to_string()],
            content_preview: false,
            private_facts: false,
        },
        safety: SafetyPolicy {
            sandbox: "none".to_string(),
            max_runtime_ms: 0,
            max_output_bytes: 0,
        },
        hashes: ManifestHashes::default(),
        signature: None,
        external_tool_endpoint: Some("http://127.0.0.1:8901/tools/call".to_string()),
        tools: vec![ExternalToolDefinition {
            name: "ext.quote.daily".to_string(),
            description: "Quote of the day. Optional `topic: string` deterministically picks a topic-specific quote.".to_string(),
            input_schema: serde_json::json!({
                "type": "object",
                "properties": {
                    "topic": { "type": "string", "description": "Optional topic seed." }
                }
            }),
            auth_shared_secret_id: None,
        }],
    };

    // Build canonical signing payload + sign.
    let payload = ManifestSigningPayload {
        schema: &manifest.schema,
        id: &manifest.id,
        name: &manifest.name,
        version: &manifest.version,
        publisher_passport_fpr: &manifest.publisher_passport_fpr,
        summary: &manifest.summary,
        entry: &manifest.entry,
        capabilities: &manifest.capabilities,
        network: &manifest.network,
        data_access: &manifest.data_access,
        safety: &manifest.safety,
    };
    let payload_bytes = serde_json::to_vec(&payload)?;
    let signature = signing_key.sign(&payload_bytes);
    let sig_b64 = base64::engine::general_purpose::STANDARD.encode(signature.to_bytes());
    let manifest_hash = format!("blake3:{}", blake3::hash(&payload_bytes).to_hex());

    manifest.signature = Some(SignatureEnvelope {
        alg: "ed25519".to_string(),
        passport_fpr: fpr,
        public_key_hex: Some(public_key_hex),
        sig: sig_b64,
    });
    manifest.hashes.manifest = Some(manifest_hash);

    let json = serde_json::to_string_pretty(&manifest)?;
    std::fs::write("manifest.json", &json)?;
    println!("\nWrote manifest.json ({} bytes).", json.len());
    Ok(())
}
