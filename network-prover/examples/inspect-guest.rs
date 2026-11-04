//! Offline release tooling: derive guest identity and optionally execute local input fixtures.

use std::{env, fs, path::PathBuf};

use anyhow::{ensure, Context, Result};
use sha2::{Digest as _, Sha256};
use sp1_core_executor::SP1CoreOpts;
use sp1_sdk::{
    network::NetworkClient, Elf, HashableKey as _, Prover as _, ProverClient, ProvingKey as _,
    SP1Stdin, SP1_CIRCUIT_VERSION,
};

#[tokio::main]
async fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let elf_path = PathBuf::from(args.next().context(
        "usage: inspect-guest <elf> [--gas] [hex-input-file ...] (local execution only)",
    )?);
    let mut calculate_gas = false;
    let mut inputs = Vec::new();
    for argument in args {
        if argument == "--gas" {
            calculate_gas = true;
        } else {
            let input = fs::read_to_string(&argument)
                .with_context(|| format!("reading local input fixture {argument}"))?;
            inputs.push(hex::decode(input.trim().trim_start_matches("0x"))?);
        }
    }
    ensure!(
        !calculate_gas || !inputs.is_empty(),
        "gas metering requires input fixtures"
    );
    let elf = fs::read(&elf_path).context("reading guest ELF")?;
    let prover = ProverClient::builder()
        .light()
        .core_opts(SP1CoreOpts {
            gas_trace_chunk_slots: 1,
            ..SP1CoreOpts::default()
        })
        .build()
        .await;
    let proving_key = prover.setup(Elf::from(elf.clone())).await?;
    let key = proving_key.verifying_key();
    let mut result = serde_json::json!({
        "sp1_sdk_version": "6.10.0",
        "sp1_circuit_version": SP1_CIRCUIT_VERSION,
        "elf_bytes": elf.len(),
        "elf_sha256": hex::encode(Sha256::digest(&elf)),
        "evm_program_vkey": key.bytes32(),
        "network_vk_hash": format!("{:#x}", NetworkClient::get_vk_hash(key)?),
    });
    if !inputs.is_empty() {
        let mut stdin = SP1Stdin::new();
        for input in inputs {
            stdin.write_vec(input);
        }
        let (public_values, report) = prover
            .execute(Elf::from(elf), stdin)
            .cycle_limit(8_000_000_000)
            .calculate_gas(calculate_gas)
            .await?;
        result["execution"] = serde_json::json!({
            "cycles": report.total_instruction_count(),
            "pgu": report.gas(),
            "public_values_hex": hex::encode(public_values.as_slice()),
        });
    }
    println!("{}", serde_json::to_string_pretty(&result)?);
    Ok(())
}
